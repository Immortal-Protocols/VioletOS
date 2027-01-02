//! Phone-side Phone Twin boundary snapshot, chunked binary fetch (`0x41`), and
//! unsolicited `phone_state_changed` event engine over the paired PhoneLink session.
//!
//! Zero schema coupling: mirrors only opaque `/apps/` entries (user apps & active
//! signed overlays) and an optional opaque non-secret prefs blob, identified by
//! `base_commit`, monotonic `state_generation`, and SHA-256 content hashes.
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use ring::digest::{Context, SHA256};
use serde_json::{json, Value};

/// PhoneLink record kind for Phone -> Mac `twin_fetch` binary chunks.
/// Body layout: `req_id (u32 LE) || offset (u32 LE) || bytes (<= CHUNK_BYTES)`.
pub const CHUNK_KIND: u8 = 0x41;
/// Maximum payload bytes per `0x41` record (matches `0x40` ceiling and PhoneLink's 16 KiB bound).
pub const CHUNK_BYTES: usize = 12 * 1024;
/// Maximum single regular artifact size served over `twin_fetch` (16 MiB, matching `MAX_OVERLAY_BYTES`).
pub const MAX_FETCH_BYTES: u64 = 16 * 1024 * 1024;
/// Maximum single VBDL1 app bundle size served over `twin_fetch` (32 MiB; covers
/// 17,104,896-byte v22 game bundles while staying below Mac `maxAppBytes` = 64 MiB).
pub const MAX_BUNDLE_FETCH_BYTES: u64 = 32 * 1024 * 1024;
/// Poll cadence for detecting out-of-band OS generation bumps (e.g. prefs or external installs).
pub const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Narrow OS boundary so host unit tests and benchmarks run without `/dev/violet/sys`.
pub trait TwinBackend {
    fn state(&self) -> (u64, String);
    fn app_paths(&self) -> Vec<String>;
    fn prefs_bytes(&self) -> Vec<u8>;
    fn app_size(&self, path: &str) -> io::Result<u64>;
    fn open_app(&self, path: &str) -> io::Result<Box<dyn Read>>;
    /// Per-path upper bound: `MAX_FETCH_BYTES` for regular files/overlays,
    /// `MAX_BUNDLE_FETCH_BYTES` for mounted VBDL1 bundles.
    fn max_app_bytes(&self, _path: &str) -> u64 {
        MAX_FETCH_BYTES
    }
}

/// Maximum response read from `/dev/violet/sys` for Phone Twin commands (`twin-apps`, `twin-prefs`).
const MAX_SYS_READ_BYTES: usize = 256 * 1024;
/// Maximum raw VBDL1 chunk requested per `twin-apps read` IPC (matches runtime 64 KiB cap).
const BUNDLE_READ_CHUNK: usize = 64 * 1024;

fn open_sys() -> io::Result<std::fs::File> {
    std::fs::OpenOptions::new().read(true).write(true).open("/dev/violet/sys")
}

fn sys_read_bytes(cmd: &str, max_bytes: usize) -> io::Result<Vec<u8>> {
    let mut f = open_sys()?;
    f.write_all(format!("{cmd}\n").as_bytes())?;
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while out.len() < max_bytes {
        let room = (max_bytes - out.len()).min(buf.len());
        match f.read(&mut buf[..room]) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(out)
}

pub(crate) fn sys_read_all(cmd: &str) -> String {
    let Ok(bytes) = sys_read_bytes(cmd, MAX_SYS_READ_BYTES) else {
        return String::new();
    };
    String::from_utf8_lossy(&bytes).trim().to_string()
}

#[cfg(test)]
fn read_to_end_bounded(r: &mut impl Read, max_bytes: usize) -> String {
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while out.len() < max_bytes {
        let room = (max_bytes - out.len()).min(buf.len());
        match r.read(&mut buf[..room]) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&out).trim().to_string()
}

fn bundle_name_from_app_path(path: &str) -> Option<&str> {
    if !validate_app_path(path) || matches!(path, "/apps/.home" | "/apps/.manifests") {
        return None;
    }
    let name = path.strip_prefix("/apps/")?;
    (!name.is_empty() && !name.contains('/')).then_some(name)
}

fn parse_bundle_stat(raw: &str) -> io::Result<u64> {
    let mut parts = raw.split_whitespace();
    if parts.next() != Some("ok") {
        return Err(io::Error::new(io::ErrorKind::NotFound, "bundle stat refused"));
    }
    let size = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid bundle size"))?;
    if size == 0 || size > MAX_BUNDLE_FETCH_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bundle size out of bounds"));
    }
    Ok(size)
}

fn decode_bundle_read_frame(frame: &[u8], max_expected: usize) -> io::Result<&[u8]> {
    if frame.len() < 8 || &frame[..4] != b"OK\0\0" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bundle read refused"));
    }
    let len = u32::from_le_bytes(frame[4..8].try_into().unwrap()) as usize;
    if len > max_expected || frame.len() != 8 + len {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "truncated or oversized bundle frame"));
    }
    Ok(&frame[8..8 + len])
}

struct SysBundleReader<S> {
    sys: S,
    name: String,
    total: u64,
    offset: u64,
    buf: Vec<u8>,
    pos: usize,
}

impl<S> SysBundleReader<S> {
    fn new(sys: S, name: &str, total: u64) -> Self {
        Self { sys, name: name.to_string(), total, offset: 0, buf: Vec::new(), pos: 0 }
    }
}

impl<S: Read + Write> Read for SysBundleReader<S> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if self.pos >= self.buf.len() {
            if self.offset >= self.total {
                return Ok(0);
            }
            let want = ((self.total - self.offset).min(BUNDLE_READ_CHUNK as u64)) as usize;
            // /dev/violet/sys queues a complete reply per write and drains its Vec
            // from the front. Read the whole frame (including its 8-byte header)
            // before reusing this descriptor. Small reads shift the tail each time.
            let cmd = format!("twin-apps read {} {} {}\n", self.name, self.offset, want);
            self.sys.write_all(cmd.as_bytes())?;
            self.buf.resize(8 + want, 0);
            self.pos = self.buf.len(); // never expose a failed or truncated frame
            self.sys.read_exact(&mut self.buf)?;
            let payload = decode_bundle_read_frame(&self.buf, want)?;
            self.offset += payload.len() as u64;
            self.pos = 8;
        }
        let take = (self.buf.len() - self.pos).min(out.len());
        out[..take].copy_from_slice(&self.buf[self.pos..self.pos + take]);
        self.pos += take;
        Ok(take)
    }
}

/// Production backend backed by `/dev/violet/sys` (`twin-state`, `twin-apps`, `twin-prefs`)
/// and read-only `/apps/*` files.
pub struct SysTwinBackend;

impl TwinBackend for SysTwinBackend {
    fn state(&self) -> (u64, String) {
        let raw = sys_read_all("twin-state");
        let line = raw.trim();
        if !line.is_empty() && !line.starts_with("error") {
            if let Some((gen_s, commit)) = line.split_once('\t') {
                if let Ok(gen) = gen_s.parse::<u64>() {
                    let c = commit.trim();
                    if !c.is_empty() {
                        return (gen.max(1), c.to_string());
                    }
                }
            }
        }
        // Fallback for older runtimes: read baked commit file or overlay base digest.
        let commit = std::fs::read_to_string("/etc/violet-commit")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| (7..=64).contains(&s.len()) && s != "unknown")
            .unwrap_or_else(|| {
                let raw = violet::sys("overlay status");
                raw.split_whitespace()
                    .find_map(|tok| tok.strip_prefix("base="))
                    .filter(|s| s.len() == 64)
                    .unwrap_or("unknown")
                    .to_string()
            });
        (1, commit)
    }

    fn app_paths(&self) -> Vec<String> {
        let raw = sys_read_all("twin-apps");
        if raw.trim_start().starts_with("error") {
            return Vec::new();
        }
        let mut out: Vec<String> = raw
            .lines()
            .map(str::trim)
            .filter(|p| validate_app_path(p))
            .map(String::from)
            .collect();
        out.sort();
        out.dedup();
        out
    }

    fn prefs_bytes(&self) -> Vec<u8> {
        let raw = sys_read_all("twin-prefs");
        if raw.trim_start().starts_with("error") || raw.is_empty() {
            return Vec::new();
        }
        raw.into_bytes()
    }

    fn app_size(&self, path: &str) -> io::Result<u64> {
        let md = std::fs::metadata(path)?;
        if md.is_dir() {
            let name = bundle_name_from_app_path(path)
                .ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, "disallowed bundle path"))?;
            return parse_bundle_stat(&sys_read_all(&format!("twin-apps stat {name}")));
        }
        Ok(md.len())
    }

    fn open_app(&self, path: &str) -> io::Result<Box<dyn Read>> {
        let md = std::fs::metadata(path)?;
        if md.is_dir() {
            let name = bundle_name_from_app_path(path)
                .ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, "disallowed bundle path"))?;
            let size = parse_bundle_stat(&sys_read_all(&format!("twin-apps stat {name}")))?;
            return Ok(Box::new(SysBundleReader::new(open_sys()?, name, size)));
        }
        Ok(Box::new(std::fs::File::open(path)?))
    }

    fn max_app_bytes(&self, path: &str) -> u64 {
        if std::fs::metadata(path).is_ok_and(|md| md.is_dir()) {
            MAX_BUNDLE_FETCH_BYTES
        } else {
            MAX_FETCH_BYTES
        }
    }
}

/// Defense-in-depth `/apps/` path validator (mirrors `runtime/open/twin.rs`).
pub fn validate_app_path(path: &str) -> bool {
    let Some(rel) = path.strip_prefix("/apps/") else {
        return false;
    };
    if rel.is_empty() || rel.len() > 128 || path == "/apps/agent" {
        return false;
    }
    if rel.bytes().any(|b| b == 0 || b == b'\\' || b < 0x20 || b == 0x7f) {
        return false;
    }
    if matches!(path, "/apps/.home" | "/apps/.manifests") {
        return true;
    }
    let mut last_seg = "";
    for seg in rel.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.starts_with('.') {
            return false;
        }
        last_seg = seg;
    }
    let lower = last_seg.to_ascii_lowercase();
    const EXCLUDED_SUFFIXES: &[&str] = &[
        ".tmp", ".temp", ".part", ".partial", ".staging", ".stage",
        ".bak", ".old", ".new", ".swp", ".swo", ".lock",
        ".key", ".pem", ".p8", ".p12", ".pfx", ".jks", ".keystore",
        ".sec", ".secret", ".token", ".cred", ".creds", ".env", ".private",
    ];
    !EXCLUDED_SUFFIXES.iter().any(|s| lower.ends_with(s))
}

#[derive(Default)]
pub struct TwinEngine {
    /// Generation-scoped SHA-256 cache: `(path, size, state_generation) -> hex64`.
    hash_cache: BTreeMap<(String, u64, u64), String>,
    cache_gen: u64,
    last_notified_gen: Option<u64>,
    last_poll: Option<Instant>,
}

impl TwinEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record baseline generation when a paired session comes online (sent in `hello`).
    pub fn on_connected(&mut self, backend: &dyn TwinBackend) -> (u64, String) {
        let (gen, commit) = backend.state();
        self.last_notified_gen = Some(gen);
        self.last_poll = Some(Instant::now());
        (gen, commit)
    }

    pub fn on_disconnected(&mut self) {
        self.last_notified_gen = None;
        self.last_poll = None;
    }

    /// Build `twin_manifest` JSON response for a paired Mac request.
    pub fn build_manifest(&mut self, backend: &dyn TwinBackend, id: Option<&Value>) -> Value {
        let (gen, base_commit) = backend.state();
        if self.cache_gen != gen {
            self.hash_cache.clear();
            self.cache_gen = gen;
        }
        let mut paths = backend.app_paths();
        paths.retain(|p| validate_app_path(p));
        paths.sort();
        paths.dedup();

        let mut apps = Vec::with_capacity(paths.len());
        for path in paths {
            let limit = backend.max_app_bytes(&path);
            let Ok(size) = backend.app_size(&path) else { continue };
            if size > limit {
                continue;
            }
            let sha256 = if let Some(cached) = self.hash_cache.get(&(path.clone(), size, gen)) {
                cached.clone()
            } else {
                let Ok((actual_size, digest)) = hash_reader(backend, &path, limit) else { continue };
                if actual_size > limit {
                    continue;
                }
                self.hash_cache.insert((path.clone(), actual_size, gen), digest.clone());
                apps.push(json!({ "path": path, "size": actual_size, "sha256": digest }));
                continue;
            };
            apps.push(json!({ "path": path, "size": size, "sha256": sha256 }));
        }

        let prefs = backend.prefs_bytes();
        let prefs_sha256: Value = if prefs.is_empty() {
            Value::Null
        } else {
            Value::String(sha256_hex(&prefs))
        };

        let mut msg = json!({
            "t": "twin_manifest",
            "base_commit": base_commit,
            "state_generation": gen,
            "apps": apps,
            "prefs_sha256": prefs_sha256,
        });
        if let Some(req_id) = id.filter(|v| !v.is_null()) {
            msg["id"] = req_id.clone();
        }
        msg
    }

    /// Handle Mac -> Phone `twin_fetch` (`{ id, path }` or `{ id, kind: "prefs" }`),
    /// streaming `twin_fetch_start` (`0x10`), `0x41` chunks, and `twin_fetch_end` (`0x10`).
    pub fn handle_fetch(
        &mut self,
        backend: &dyn TwinBackend,
        req: &Value,
        mut emit_record: impl FnMut(u8, &[u8]),
    ) {
        let mut emit_json = |v: Value| {
            let s = v.to_string();
            emit_record(0x10, s.as_bytes());
        };
        let Some(req_id) = req["id"].as_u64().and_then(|n| u32::try_from(n).ok()) else {
            emit_json(json!({
                "t": "twin_fetch_end",
                "id": req["id"].clone(),
                "ok": false,
                "error": "missing or invalid request id",
            }));
            return;
        };

        let (gen, _) = backend.state();
        let is_prefs = req["kind"].as_str() == Some("prefs");
        if is_prefs {
            let bytes = backend.prefs_bytes();
            let sha = sha256_hex(&bytes);
            let size = bytes.len() as u64;
            emit_json(json!({
                "t": "twin_fetch_start",
                "id": req_id,
                "kind": "prefs",
                "size": size,
                "sha256": sha,
                "state_generation": gen,
            }));
            drop(emit_json);
            stream_slice(req_id, &bytes, &mut emit_record);
            let end = json!({
                "t": "twin_fetch_end",
                "id": req_id,
                "ok": true,
                "size": size,
                "sha256": sha,
                "state_generation": gen,
            })
            .to_string();
            emit_record(0x10, end.as_bytes());
            return;
        }

        let path = req["path"].as_str().unwrap_or("");
        if !validate_app_path(path) {
            emit_json(json!({
                "t": "twin_fetch_end",
                "id": req_id,
                "ok": false,
                "error": "invalid or disallowed path",
            }));
            return;
        }

        // Enforce strict allowlist: only serve paths currently in the authorized `/apps/` boundary.
        let allowed = backend.app_paths();
        if !allowed.iter().any(|p| p == path) {
            emit_json(json!({
                "t": "twin_fetch_end",
                "id": req_id,
                "ok": false,
                "error": "path not in twin manifest",
            }));
            return;
        }

        let limit = backend.max_app_bytes(path);
        let size = match backend.app_size(path) {
            Ok(s) if s <= limit => s,
            Ok(_) => {
                emit_json(json!({
                    "t": "twin_fetch_end",
                    "id": req_id,
                    "ok": false,
                    "error": "file exceeds max twin fetch size",
                }));
                return;
            }
            Err(_) => {
                emit_json(json!({
                    "t": "twin_fetch_end",
                    "id": req_id,
                    "ok": false,
                    "error": "file not found",
                }));
                return;
            }
        };

        // Ensure we have the expected SHA-256 before starting (using cache when warm).
        if self.cache_gen != gen {
            self.hash_cache.clear();
            self.cache_gen = gen;
        }
        let expected_sha = if let Some(cached) = self.hash_cache.get(&(path.to_string(), size, gen)) {
            cached.clone()
        } else {
            match hash_reader(backend, path, limit) {
                Ok((actual_size, digest)) if actual_size == size => {
                    self.hash_cache.insert((path.to_string(), size, gen), digest.clone());
                    digest
                }
                Ok(_) => {
                    emit_json(json!({
                        "t": "twin_fetch_end",
                        "id": req_id,
                        "ok": false,
                        "error": "file changed during fetch",
                    }));
                    return;
                }
                Err(_) => {
                    emit_json(json!({
                        "t": "twin_fetch_end",
                        "id": req_id,
                        "ok": false,
                        "error": "failed to read file",
                    }));
                    return;
                }
            }
        };

        let mut reader = match backend.open_app(path) {
            Ok(r) => r,
            Err(_) => {
                emit_json(json!({
                    "t": "twin_fetch_end",
                    "id": req_id,
                    "ok": false,
                    "error": "failed to open file",
                }));
                return;
            }
        };

        emit_json(json!({
            "t": "twin_fetch_start",
            "id": req_id,
            "kind": "app",
            "path": path,
            "size": size,
            "sha256": expected_sha,
            "state_generation": gen,
        }));
        drop(emit_json);

        let mut ctx = Context::new(&SHA256);
        let mut record = vec![0u8; 8 + CHUNK_BYTES];
        record[0..4].copy_from_slice(&req_id.to_le_bytes());
        let mut offset: u64 = 0;
        loop {
            match reader.read(&mut record[8..]) {
                Ok(0) => break,
                Ok(n) => {
                    if offset + n as u64 > limit || offset > u32::MAX as u64 {
                        let end = json!({
                            "t": "twin_fetch_end",
                            "id": req_id,
                            "ok": false,
                            "error": "file grew beyond limit during fetch",
                        })
                        .to_string();
                        emit_record(0x10, end.as_bytes());
                        return;
                    }
                    record[4..8].copy_from_slice(&(offset as u32).to_le_bytes());
                    ctx.update(&record[8..8 + n]);
                    emit_record(CHUNK_KIND, &record[..8 + n]);
                    offset += n as u64;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    let end = json!({
                        "t": "twin_fetch_end",
                        "id": req_id,
                        "ok": false,
                        "error": "read error during fetch",
                    })
                    .to_string();
                    emit_record(0x10, end.as_bytes());
                    return;
                }
            }
        }

        let streamed_sha = crate::secure::hex(ctx.finish().as_ref());
        if offset != size || streamed_sha != expected_sha {
            let end = json!({
                "t": "twin_fetch_end",
                "id": req_id,
                "ok": false,
                "error": "file changed during fetch",
            })
            .to_string();
            emit_record(0x10, end.as_bytes());
            return;
        }

        let end = json!({
            "t": "twin_fetch_end",
            "id": req_id,
            "ok": true,
            "size": offset,
            "sha256": streamed_sha,
            "state_generation": gen,
        })
        .to_string();
        emit_record(0x10, end.as_bytes());
    }

    /// Check for a `state_generation` bump and return an unsolicited
    /// `phone_state_changed` event if the generation advanced.
    pub fn poll_change(&mut self, backend: &dyn TwinBackend, force: bool, now: Instant) -> Option<Value> {
        if !force && self.last_poll.is_some_and(|at| now.saturating_duration_since(at) < POLL_INTERVAL) {
            return None;
        }
        self.last_poll = Some(now);
        let (gen, base_commit) = backend.state();
        let prev = self.last_notified_gen.unwrap_or(0);
        if gen > prev {
            self.last_notified_gen = Some(gen);
            return Some(json!({
                "t": "phone_state_changed",
                "generation": gen,
                "base_commit": base_commit,
            }));
        }
        None
    }
}

/// Hashing and bundle reads must never run on the Agent's voice/UI loop.
/// Both queues are bounded; only that loop seals records for its current session.
pub struct TwinWorker {
    requests: std::sync::mpsc::SyncSender<(u32, Value)>,
    records: std::sync::mpsc::Receiver<(u32, u8, Vec<u8>)>,
}

impl TwinWorker {
    pub fn new(epoch: std::sync::Arc<std::sync::atomic::AtomicU32>) -> Self {
        Self::with_backend(SysTwinBackend, epoch)
    }

    fn with_backend(backend: impl TwinBackend + Send + 'static,
                    epoch: std::sync::Arc<std::sync::atomic::AtomicU32>) -> Self {
        use std::sync::atomic::Ordering;
        use std::sync::mpsc::{sync_channel, TrySendError};
        let (requests, jobs) = sync_channel::<(u32, Value)>(4);
        let (output, records) = sync_channel(2);
        std::thread::spawn(move || {
            let mut engine = TwinEngine::new();
            while let Ok((expected, request)) = jobs.recv() {
                if epoch.load(Ordering::Relaxed) != expected { continue; }
                let guarded = SessionBackend { inner: &backend, epoch: epoch.clone(), expected };
                let emit = |kind, body: &[u8]| {
                    let mut record = (expected, kind, body.to_vec());
                    loop {
                        if epoch.load(Ordering::Relaxed) != expected { return; }
                        match output.try_send(record) {
                            Ok(()) => return,
                            Err(TrySendError::Disconnected(_)) => return,
                            Err(TrySendError::Full(value)) => {
                                record = value;
                                std::thread::sleep(Duration::from_millis(2));
                            }
                        }
                    }
                };
                match request["t"].as_str() {
                    Some("twin_manifest") => emit(0x10, engine.build_manifest(&guarded, request.get("id")).to_string().as_bytes()),
                    Some("twin_fetch") => engine.handle_fetch(&guarded, &request, emit),
                    _ => {}
                }
            }
        });
        Self { requests, records }
    }

    /// Refuse overload without blocking voice behind an unbounded sync backlog.
    pub fn submit(&self, epoch: u32, request: Value) -> bool {
        self.requests.try_send((epoch, request)).is_ok()
    }

    pub fn record(&self) -> Option<(u32, u8, Vec<u8>)> {
        self.records.try_recv().ok()
    }
}

struct SessionBackend<'a, B> {
    inner: &'a B,
    epoch: std::sync::Arc<std::sync::atomic::AtomicU32>,
    expected: u32,
}
impl<B: TwinBackend> SessionBackend<'_, B> {
    fn current(&self) -> bool { self.epoch.load(std::sync::atomic::Ordering::Relaxed) == self.expected }
}
impl<B: TwinBackend> TwinBackend for SessionBackend<'_, B> {
    fn state(&self) -> (u64, String) { self.inner.state() }
    fn app_paths(&self) -> Vec<String> { if self.current() { self.inner.app_paths() } else { Vec::new() } }
    fn prefs_bytes(&self) -> Vec<u8> { if self.current() { self.inner.prefs_bytes() } else { Vec::new() } }
    fn app_size(&self, path: &str) -> io::Result<u64> {
        if !self.current() { return Err(io::Error::other("session ended")); }
        self.inner.app_size(path)
    }
    fn max_app_bytes(&self, path: &str) -> u64 { self.inner.max_app_bytes(path) }
    fn open_app(&self, path: &str) -> io::Result<Box<dyn Read>> {
        if !self.current() { return Err(io::Error::other("session ended")); }
        Ok(Box::new(SessionReader { inner: self.inner.open_app(path)?, epoch: self.epoch.clone(), expected: self.expected }))
    }
}
struct SessionReader {
    inner: Box<dyn Read>,
    epoch: std::sync::Arc<std::sync::atomic::AtomicU32>,
    expected: u32,
}
impl Read for SessionReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.epoch.load(std::sync::atomic::Ordering::Relaxed) != self.expected {
            return Err(io::Error::other("session ended"));
        }
        self.inner.read(out)
    }
}

fn stream_slice(req_id: u32, bytes: &[u8], emit_chunk: &mut impl FnMut(u8, &[u8])) {
    let mut record = Vec::with_capacity(8 + CHUNK_BYTES.min(bytes.len()));
    let mut offset: usize = 0;
    while offset < bytes.len() {
        let end = (offset + CHUNK_BYTES).min(bytes.len());
        record.clear();
        record.extend_from_slice(&req_id.to_le_bytes());
        record.extend_from_slice(&(offset as u32).to_le_bytes());
        record.extend_from_slice(&bytes[offset..end]);
        emit_chunk(CHUNK_KIND, &record);
        offset = end;
    }
}

fn hash_reader(backend: &dyn TwinBackend, path: &str, max_bytes: u64) -> io::Result<(u64, String)> {
    let mut reader = backend.open_app(path)?;
    let mut ctx = Context::new(&SHA256);
    let mut buf = [0u8; 16 * 1024];
    let mut total = 0u64;
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                total += n as u64;
                if total > max_bytes {
                    return Err(io::Error::other("too large"));
                }
                ctx.update(&buf[..n]);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok((total, crate::secure::hex(ctx.finish().as_ref())))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut ctx = Context::new(&SHA256);
    ctx.update(bytes);
    crate::secure::hex(ctx.finish().as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::io::Cursor;

    struct FakeBackend {
        gen: Cell<u64>,
        commit: RefCell<String>,
        files: RefCell<BTreeMap<String, Vec<u8>>>,
        prefs: RefCell<Vec<u8>>,
        open_count: Cell<usize>,
        mutate_on_second_open: RefCell<Option<(String, Vec<u8>)>>,
    }

    impl FakeBackend {
        fn new(gen: u64, commit: &str) -> Self {
            Self {
                gen: Cell::new(gen),
                commit: RefCell::new(commit.to_string()),
                files: RefCell::new(BTreeMap::new()),
                prefs: RefCell::new(Vec::new()),
                open_count: Cell::new(0),
                mutate_on_second_open: RefCell::new(None),
            }
        }
        fn put_app(&self, path: &str, data: Vec<u8>) {
            self.files.borrow_mut().insert(path.to_string(), data);
        }
    }

    impl TwinBackend for FakeBackend {
        fn state(&self) -> (u64, String) {
            (self.gen.get(), self.commit.borrow().clone())
        }
        fn app_paths(&self) -> Vec<String> {
            self.files.borrow().keys().cloned().collect()
        }
        fn prefs_bytes(&self) -> Vec<u8> {
            self.prefs.borrow().clone()
        }
        fn app_size(&self, path: &str) -> io::Result<u64> {
            self.files
                .borrow()
                .get(path)
                .map(|v| v.len() as u64)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing"))
        }
        fn open_app(&self, path: &str) -> io::Result<Box<dyn Read>> {
            let n = self.open_count.get() + 1;
            self.open_count.set(n);
            if n >= 2 {
                if let Some((target, replacement)) = self.mutate_on_second_open.borrow_mut().take() {
                    if target == path {
                        return Ok(Box::new(Cursor::new(replacement)));
                    }
                }
            }
            let data = self
                .files
                .borrow()
                .get(path)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing"))?;
            Ok(Box::new(Cursor::new(data)))
        }
    }

    #[test]
    fn manifest_sorting_caching_and_prefs_hash() {
        let b = FakeBackend::new(7, "94e87cde1234567890abcdef1234567890abcdef");
        b.put_app("/apps/zeta", b"zeta-bytes".to_vec());
        b.put_app("/apps/alpha", b"alpha-bytes".to_vec());
        b.put_app("/apps/.home", b"zeta\tZeta App\nalpha\tAlpha App\n".to_vec());
        b.put_app("/apps/.manifests", b"@home\ncaps: system\n".to_vec());
        b.put_app("/apps/.agent-install", b"staging".to_vec());
        b.put_app("/apps/.home.part", b"partial".to_vec());
        b.put_app("/apps/bad.tmp", b"temp".to_vec());
        b.put_app("/apps/secret.key", b"priv".to_vec());
        b.put_app("/apps/agent", b"agent-bin".to_vec());
        *b.prefs.borrow_mut() = b"time.24h=1\n".to_vec();

        let mut eng = TwinEngine::new();
        let m1 = eng.build_manifest(&b, Some(&json!(11)));
        assert_eq!(m1["t"], "twin_manifest");
        assert_eq!(m1["id"], 11);
        assert_eq!(m1["state_generation"], 7);
        assert_eq!(m1["base_commit"], "94e87cde1234567890abcdef1234567890abcdef");
        assert_eq!(m1["prefs_sha256"], sha256_hex(b"time.24h=1\n"));
        let apps = m1["apps"].as_array().unwrap();
        assert_eq!(apps.len(), 4);
        assert_eq!(apps[0]["path"], "/apps/.home");
        assert_eq!(apps[1]["path"], "/apps/.manifests");
        assert_eq!(apps[2]["path"], "/apps/alpha");
        assert_eq!(apps[2]["size"], 11);
        assert_eq!(apps[2]["sha256"], sha256_hex(b"alpha-bytes"));
        assert_eq!(apps[3]["path"], "/apps/zeta");
        assert_eq!(b.open_count.get(), 4);

        // Second call at same generation must hit SHA-256 cache with 0 disk opens.
        let m2 = eng.build_manifest(&b, Some(&json!(12)));
        assert_eq!(m2["apps"], m1["apps"]);
        assert_eq!(b.open_count.get(), 4);

        // Generation bump invalidates cache.
        b.gen.set(8);
        let _ = eng.build_manifest(&b, None);
        assert_eq!(b.open_count.get(), 8);
    }

    #[test]
    fn chunked_fetch_app_and_prefs_reassembly() {
        let b = FakeBackend::new(3, "abcdef1234567890");
        // Multi-chunk payload spanning 3 chunks (2 * 12288 + 321 bytes).
        let payload: Vec<u8> = (0..(2 * CHUNK_BYTES + 321)).map(|i| ((i * 31) & 0xff) as u8).collect();
        b.put_app("/apps/sample", payload.clone());
        *b.prefs.borrow_mut() = b"a=1\nb=2\n".to_vec();

        let mut eng = TwinEngine::new();
        let mut jsons: Vec<Value> = Vec::new();
        let mut chunks: Vec<(u8, Vec<u8>)> = Vec::new();
        eng.handle_fetch(
            &b,
            &json!({"t": "twin_fetch", "id": 42, "path": "/apps/sample"}),
            |k, d| {
                if k == 0x10 {
                    jsons.push(serde_json::from_slice(d).unwrap());
                } else {
                    chunks.push((k, d.to_vec()));
                }
            },
        );
        assert_eq!(jsons.len(), 2);
        assert_eq!(jsons[0]["t"], "twin_fetch_start");
        assert_eq!(jsons[0]["id"], 42);
        assert_eq!(jsons[0]["size"], payload.len());
        assert_eq!(jsons[0]["sha256"], sha256_hex(&payload));
        assert_eq!(jsons[1]["t"], "twin_fetch_end");
        assert_eq!(jsons[1]["ok"], true);
        assert_eq!(chunks.len(), 3);

        let mut reassembled = vec![0u8; payload.len()];
        for (kind, rec) in &chunks {
            assert_eq!(*kind, CHUNK_KIND);
            assert!(rec.len() > 8 && rec.len() <= 8 + CHUNK_BYTES);
            let id = u32::from_le_bytes(rec[0..4].try_into().unwrap());
            let off = u32::from_le_bytes(rec[4..8].try_into().unwrap()) as usize;
            assert_eq!(id, 42);
            let data = &rec[8..];
            reassembled[off..off + data.len()].copy_from_slice(data);
        }
        assert_eq!(reassembled, payload);

        // Fetch prefs blob.
        jsons.clear();
        chunks.clear();
        eng.handle_fetch(
            &b,
            &json!({"t": "twin_fetch", "id": 99, "kind": "prefs"}),
            |k, d| {
                if k == 0x10 {
                    jsons.push(serde_json::from_slice(d).unwrap());
                } else {
                    chunks.push((k, d.to_vec()));
                }
            },
        );
        assert_eq!(jsons[0]["kind"], "prefs");
        assert_eq!(jsons[1]["ok"], true);
        assert_eq!(chunks.len(), 1);
        assert_eq!(&chunks[0].1[8..], b"a=1\nb=2\n");
    }

    #[test]
    fn red_team_fetch_blocks_traversal_secrets_unlisted_and_mid_fetch_mutation() {
        let b = FakeBackend::new(5, "abcdef1234567890");
        b.put_app("/apps/good", b"hello-world".to_vec());
        let mut eng = TwinEngine::new();

        for bad_path in [
            "/data/agent",
            "/data/.publish-key",
            "/data/networks",
            "/apps/../data/agent",
            "/apps/./good",
            "/apps//good",
            "/apps/.agent-install",
            "/apps/.home.part",
            "/apps/.homex",
            "/apps/.home/x",
            "/apps/.manifests.tmp",
            "/apps/agent",
            "/apps/foo.tmp",
            "/apps/foo.staging",
            "/apps/foo.key",
            "/apps/foo.pem",
            "/apps/foo.secret",
            "/apps/not_in_manifest",
            "apps/good",
            "",
        ] {
            let mut jsons: Vec<Value> = Vec::new();
            let mut chunk_count = 0usize;
            eng.handle_fetch(
                &b,
                &json!({"t": "twin_fetch", "id": 7, "path": bad_path}),
                |k, d| {
                    if k == 0x10 {
                        jsons.push(serde_json::from_slice(d).unwrap());
                    } else {
                        chunk_count += 1;
                    }
                },
            );
            assert_eq!(chunk_count, 0, "must emit zero chunks for {bad_path:?}");
            assert_eq!(jsons.len(), 1);
            assert_eq!(jsons[0]["t"], "twin_fetch_end");
            assert_eq!(jsons[0]["ok"], false, "must reject {bad_path:?}");
        }

        // Mid-fetch file mutation must fail atomically at twin_fetch_end.
        *b.mutate_on_second_open.borrow_mut() = Some(("/apps/good".to_string(), b"TAMPERED!!!".to_vec()));
        let mut jsons: Vec<Value> = Vec::new();
        eng.handle_fetch(
            &b,
            &json!({"t": "twin_fetch", "id": 8, "path": "/apps/good"}),
            |k, d| {
                if k == 0x10 {
                    jsons.push(serde_json::from_slice(d).unwrap());
                }
            },
        );
        assert_eq!(jsons.last().unwrap()["t"], "twin_fetch_end");
        assert_eq!(jsons.last().unwrap()["ok"], false);
        assert_eq!(jsons.last().unwrap()["error"], "file changed during fetch");
    }

    #[test]
    fn unsolicited_phone_state_changed_and_dedup() {
        let b = FakeBackend::new(10, "deadbeef1234");
        let mut eng = TwinEngine::new();
        let (g, c) = eng.on_connected(&b);
        assert_eq!((g, c.as_str()), (10, "deadbeef1234"));

        let t0 = Instant::now();
        // Same generation -> no event.
        assert!(eng.poll_change(&b, true, t0).is_none());

        // Bump generation -> emits phone_state_changed once.
        b.gen.set(11);
        let ev = eng.poll_change(&b, true, t0).expect("must emit phone_state_changed");
        assert_eq!(ev["t"], "phone_state_changed");
        assert_eq!(ev["generation"], 11);
        assert_eq!(ev["base_commit"], "deadbeef1234");

        // No duplicate at generation 11.
        assert!(eng.poll_change(&b, true, t0 + POLL_INTERVAL).is_none());

        // Throttled when force == false inside POLL_INTERVAL, fires after interval.
        b.gen.set(12);
        assert!(eng.poll_change(&b, false, t0 + POLL_INTERVAL + Duration::from_millis(100)).is_none());
        let ev2 = eng
            .poll_change(&b, false, t0 + POLL_INTERVAL + POLL_INTERVAL)
            .expect("must emit after interval");
        assert_eq!(ev2["generation"], 12);
    }

    #[test]
    fn e2e_encrypted_phonelink_session_roundtrip_and_benchmark() {
        use crate::secure::{self, Identity};

        let phone_id = Identity::from_seed([11; 32]);
        let mac_id = Identity::from_seed([22; 32]);
        let (pk, mk) = (phone_id.public(), mac_id.public());
        let room = secure::session_room(&pk, &mk);
        let phone_offer = secure::offer(&phone_id, secure::PHONE, secure::SESSION, &room, None);
        let phone_hello = secure::parse_hello(&phone_offer.message, &room).unwrap();
        let mac_offer = secure::answer(&mac_id, secure::MAC, secure::SESSION, &room, None, &phone_hello.x);
        let mac_hello = secure::parse_hello(&mac_offer.message, &room).unwrap();
        let mut phone_sess = secure::complete(phone_offer, &mac_hello, secure::PHONE, &room, &pk, &mk).unwrap();
        let mut mac_sess = secure::complete(mac_offer, &phone_hello, secure::MAC, &room, &pk, &mk).unwrap();

        let b = FakeBackend::new(1, "94e87cde");
        let one_mib = vec![0x5au8; 1024 * 1024];
        b.put_app("/apps/benchapp", one_mib.clone());
        let mut eng = TwinEngine::new();

        // Benchmark cold vs cached manifest.
        let t_cold = Instant::now();
        let m_cold = eng.build_manifest(&b, Some(&json!(1)));
        let cold_us = t_cold.elapsed().as_micros();

        let t_warm = Instant::now();
        let m_warm = eng.build_manifest(&b, Some(&json!(2)));
        let warm_us = t_warm.elapsed().as_micros();
        assert_eq!(m_cold["apps"], m_warm["apps"]);

        // Seal + unseal full 1 MiB chunked transfer over ChaCha20-Poly1305.
        let t_xfer = Instant::now();
        let mut sealed_records = Vec::new();
        eng.handle_fetch(
            &b,
            &json!({"t": "twin_fetch", "id": 77, "path": "/apps/benchapp"}),
            |k, body| {
                let mut plain = Vec::with_capacity(1 + body.len());
                plain.push(k);
                plain.extend_from_slice(body);
                sealed_records.push(phone_sess.seal(&plain));
            },
        );

        let mut received = vec![0u8; one_mib.len()];
        let mut got_end_ok = false;
        let mut chunk_records = 0usize;
        for rec in &sealed_records {
            let plain = mac_sess.open(rec).expect("ChaCha20-Poly1305 open");
            match plain[0] {
                0x10 => {
                    let v: Value = serde_json::from_slice(&plain[1..]).unwrap();
                    if v["t"] == "twin_fetch_end" {
                        got_end_ok = v["ok"] == true;
                    }
                }
                CHUNK_KIND => {
                    chunk_records += 1;
                    let off = u32::from_le_bytes(plain[5..9].try_into().unwrap()) as usize;
                    let data = &plain[9..];
                    received[off..off + data.len()].copy_from_slice(data);
                }
                other => panic!("unexpected record kind {other:#x}"),
            }
        }
        let xfer_ms = t_xfer.elapsed().as_secs_f64() * 1000.0;
        assert!(got_end_ok);
        assert_eq!(received, one_mib);
        assert_eq!(chunk_records, one_mib.len().div_ceil(CHUNK_BYTES));
        eprintln!(
            "[bench] twin_manifest cold={cold_us}us warm={warm_us}us | 1MiB encrypted twin_fetch ({chunk_records} chunks)={xfer_ms:.2}ms ({:.1} MiB/s)",
            1000.0 / xfer_ms.max(0.001)
        );
    }

    #[test]
    fn read_to_end_bounded_reads_past_4096_bytes_with_eintr() {
        struct ChunkedSysReader {
            data: Vec<u8>,
            pos: usize,
            calls: usize,
        }
        impl Read for ChunkedSysReader {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.calls += 1;
                if self.calls == 2 {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "retry"));
                }
                let rem = self.data.len().saturating_sub(self.pos);
                let take = rem.min(buf.len()).min(700);
                buf[..take].copy_from_slice(&self.data[self.pos..self.pos + take]);
                self.pos += take;
                Ok(take)
            }
        }

        let mut payload = String::from("fp.rev=9\nfp.form=studio\n");
        for i in 0..160 {
            payload.push_str(&format!("fp.names.app{i:03}=Tile+{i:03}\n"));
        }
        payload.push_str("twin.home_layout={\"order\":[\"missions\"");
        for i in 0..400 {
            payload.push_str(&format!(",\"app{i:03}\""));
        }
        payload.push_str("]}\n");
        assert!(payload.len() > 7500, "test payload must exceed legacy 4096-byte violet::sys cap");

        let mut reader = ChunkedSysReader {
            data: payload.as_bytes().to_vec(),
            pos: 0,
            calls: 0,
        };
        let got = read_to_end_bounded(&mut reader, MAX_SYS_READ_BYTES);
        assert_eq!(got, payload.trim());
    }

    #[test]
    fn manifest_and_fetch_preserve_large_home_layout_past_4096_bytes() {
        let mut large_prefs = String::from("fp.rev=3\nfp.form=studio\n");
        for i in 0..160 {
            large_prefs.push_str(&format!("fp.names.app{i:03}=Named+{i:03}\n"));
        }
        large_prefs.push_str("twin.home_layout={\"order\":[\"missions\"");
        for i in 0..420 {
            large_prefs.push_str(&format!(",\"tile{i:03}\""));
        }
        large_prefs.push_str("],\"sizes\":{\"missions\":\"Full\"}}\n");
        assert!(large_prefs.len() > 7500);

        let b = FakeBackend::new(1, "abcdef1");
        *b.prefs.borrow_mut() = large_prefs.as_bytes().to_vec();
        let mut eng = TwinEngine::new();
        let manifest = eng.build_manifest(&b, Some(&json!(1)));
        assert_eq!(manifest["prefs_sha256"], sha256_hex(large_prefs.as_bytes()));

        let mut raw = Vec::new();
        let mut jsons = Vec::new();
        eng.handle_fetch(
            &b,
            &json!({"t": "twin_fetch", "id": 51, "kind": "prefs"}),
            |kind, body| match kind {
                0x10 => jsons.push(serde_json::from_slice::<Value>(body).unwrap()),
                CHUNK_KIND => raw.extend_from_slice(&body[8..]),
                _ => panic!("unexpected record kind"),
            },
        );
        assert_eq!(raw, large_prefs.as_bytes());
        assert_eq!(jsons[1]["t"], "twin_fetch_end");
        assert_eq!(jsons[1]["ok"], true);
    }

    #[test]
    fn bundle_reader_drains_one_frame_per_request_and_rejects_bad_replies() {
        // Mirror /dev/violet/sys: a write queues a reply, reads drain its front.
        // Small consumers (including the manifest hasher) must not split IPC reads.
        struct Sys {
            replies: std::vec::IntoIter<Vec<u8>>,
            pending: Vec<u8>,
            requests: Vec<String>,
            reads: usize,
        }
        impl Write for Sys {
            fn write(&mut self, cmd: &[u8]) -> io::Result<usize> {
                assert!(self.pending.is_empty());
                self.requests.push(std::str::from_utf8(cmd).unwrap().to_owned());
                self.pending = self.replies.next().unwrap();
                Ok(cmd.len())
            }
            fn flush(&mut self) -> io::Result<()> { Ok(()) }
        }
        impl Read for Sys {
            fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
                self.reads += 1;
                let n = out.len().min(self.pending.len());
                out[..n].copy_from_slice(&self.pending[..n]);
                self.pending.drain(..n);
                Ok(n)
            }
        }
        let data: Vec<u8> = (0..2 * BUNDLE_READ_CHUNK + 17).map(|i| (i % 251) as u8).collect();
        let make_reader = |bad_tail: Option<Vec<u8>>| {
            let mut replies: Vec<Vec<u8>> = data.chunks(BUNDLE_READ_CHUNK).map(|chunk| {
                let mut reply = b"OK\0\0".to_vec();
                reply.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
                reply.extend_from_slice(chunk);
                reply
            }).collect();
            if let Some(bad) = bad_tail { *replies.last_mut().unwrap() = bad; }
            let sys = Sys { replies: replies.into_iter(), pending: vec![], requests: vec![], reads: 0 };
            SysBundleReader::new(sys, "stack", data.len() as u64)
        };
        let mut reader = make_reader(None);
        let mut got = Vec::new();
        let mut buf = [0; 16 * 1024];
        loop {
            let n = reader.read(&mut buf).unwrap();
            if n == 0 { break; }
            got.extend_from_slice(&buf[..n]);
        }
        assert_eq!(reader.sys.reads, 3);
        assert_eq!(reader.sys.requests, [
            "twin-apps read stack 0 65536\n",
            "twin-apps read stack 65536 65536\n",
            "twin-apps read stack 131072 17\n",
        ]);
        assert_eq!(sha256_hex(&got), sha256_hex(&data));
        for bad in [b"ERR\n".to_vec(), b"OK\0\0\x11\0\0\0short".to_vec(), vec![0; 25]] {
            let mut partial = Vec::new();
            assert!(make_reader(Some(bad)).read_to_end(&mut partial).is_err());
            assert_eq!(partial, &data[..2 * BUNDLE_READ_CHUNK]);
        }
    }

    #[test]
    fn vbdl1_bundle_streaming_covers_dead_west_size_without_raising_regular_cap() {
        const DEAD_WEST_BYTES: u64 = 17_104_896; // actual shipped v22 dead-west.vbdl size

        assert_eq!(bundle_name_from_app_path("/apps/dead-west"), Some("dead-west"));
        assert_eq!(bundle_name_from_app_path("/apps/.home"), None);
        assert_eq!(bundle_name_from_app_path("/apps/.manifests"), None);
        assert_eq!(bundle_name_from_app_path("/apps/agent"), None);
        assert_eq!(bundle_name_from_app_path("/apps/dead-west/bin/game"), None);
        assert_eq!(bundle_name_from_app_path("/data/agent"), None);

        assert_eq!(parse_bundle_stat(&format!("ok {DEAD_WEST_BYTES} 123\n")).unwrap(), DEAD_WEST_BYTES);
        assert!(parse_bundle_stat("ok 0 123\n").is_err());
        assert!(parse_bundle_stat(&format!("ok {} 0\n", MAX_BUNDLE_FETCH_BYTES + 1)).is_err());
        assert!(parse_bundle_stat("error not found\n").is_err());

        let mut frame = Vec::new();
        frame.extend_from_slice(b"OK\0\0");
        frame.extend_from_slice(&8u32.to_le_bytes());
        frame.extend_from_slice(b"VBDL1\0\0\0");
        assert_eq!(decode_bundle_read_frame(&frame, 64).unwrap(), b"VBDL1\0\0\0");
        assert!(decode_bundle_read_frame(b"ERR\n", 64).is_err());
        assert!(decode_bundle_read_frame(&frame[..10], 64).is_err());
        assert!(decode_bundle_read_frame(&frame, 4).is_err());

        // Synthetic streaming reader (zero 17 MiB RAM allocation) matching dead-west.vbdl size.
        struct SynthVbdlReader {
            total: u64,
            pos: u64,
        }
        impl Read for SynthVbdlReader {
            fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
                if self.pos >= self.total {
                    return Ok(0);
                }
                let take = ((self.total - self.pos).min(out.len() as u64)) as usize;
                for (i, b) in out[..take].iter_mut().enumerate() {
                    let at = self.pos + i as u64;
                    *b = if at < 8 { b"VBDL1\0\0\0"[at as usize] } else { ((at >> 12) as u8).wrapping_mul(31) ^ (at as u8) };
                }
                self.pos += take as u64;
                Ok(take)
            }
        }
        struct BundleCapBackend;
        impl TwinBackend for BundleCapBackend {
            fn state(&self) -> (u64, String) { (9, "2c5b9a52".into()) }
            fn app_paths(&self) -> Vec<String> {
                vec!["/apps/dead-west".into(), "/apps/huge-regular".into(), "/apps/too-big-bundle".into()]
            }
            fn prefs_bytes(&self) -> Vec<u8> { Vec::new() }
            fn app_size(&self, path: &str) -> io::Result<u64> {
                match path {
                    "/apps/dead-west" => Ok(DEAD_WEST_BYTES),
                    "/apps/huge-regular" => Ok(DEAD_WEST_BYTES),
                    "/apps/too-big-bundle" => Ok(MAX_BUNDLE_FETCH_BYTES + 4096),
                    _ => Err(io::Error::new(io::ErrorKind::NotFound, "missing")),
                }
            }
            fn open_app(&self, path: &str) -> io::Result<Box<dyn Read>> {
                let total = self.app_size(path)?;
                Ok(Box::new(SynthVbdlReader { total, pos: 0 }))
            }
            fn max_app_bytes(&self, path: &str) -> u64 {
                if matches!(path, "/apps/dead-west" | "/apps/too-big-bundle") {
                    MAX_BUNDLE_FETCH_BYTES
                } else {
                    MAX_FETCH_BYTES
                }
            }
        }

        let b = BundleCapBackend;
        let mut eng = TwinEngine::new();
        let manifest = eng.build_manifest(&b, Some(&json!(1)));
        let apps = manifest["apps"].as_array().unwrap();
        // Only dead-west is listed: huge-regular stays blocked at 16 MiB, too-big-bundle blocked at 32 MiB.
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0]["path"], "/apps/dead-west");
        assert_eq!(apps[0]["size"], DEAD_WEST_BYTES);
        let expected_sha = apps[0]["sha256"].as_str().unwrap().to_string();

        // Stream full 17,104,896-byte VBDL1 bundle in <= 12 KiB chunks and verify SHA-256 + magic.
        let mut streamed_bytes = 0u64;
        let mut magic = [0u8; 8];
        let mut ctx = Context::new(&SHA256);
        let mut end_ok = false;
        eng.handle_fetch(&b, &json!({"t": "twin_fetch", "id": 12, "path": "/apps/dead-west"}), |kind, body| {
            if kind == CHUNK_KIND {
                let off = u32::from_le_bytes(body[4..8].try_into().unwrap()) as u64;
                let data = &body[8..];
                assert_eq!(off, streamed_bytes);
                assert!(data.len() <= CHUNK_BYTES);
                if off == 0 {
                    magic.copy_from_slice(&data[..8]);
                }
                ctx.update(data);
                streamed_bytes += data.len() as u64;
            } else if kind == 0x10 {
                let v: Value = serde_json::from_slice(body).unwrap();
                if v["t"] == "twin_fetch_end" {
                    end_ok = v["ok"] == true;
                }
            }
        });
        assert!(end_ok);
        assert_eq!(streamed_bytes, DEAD_WEST_BYTES);
        assert_eq!(&magic, b"VBDL1\0\0\0");
        assert_eq!(crate::secure::hex(ctx.finish().as_ref()), expected_sha);

        // Regular non-bundle file of the same 17.1 MiB size is still rejected at 16 MiB.
        let mut reg_err = String::new();
        eng.handle_fetch(&b, &json!({"t": "twin_fetch", "id": 13, "path": "/apps/huge-regular"}), |kind, body| {
            if kind == 0x10 {
                let v: Value = serde_json::from_slice(body).unwrap();
                if v["t"] == "twin_fetch_end" && v["ok"] == false {
                    reg_err = v["error"].as_str().unwrap_or("").to_string();
                }
            }
        });
        assert!(reg_err.contains("exceeds max"), "unexpected error: {reg_err}");
    }
}

#[cfg(test)]
mod responsiveness_tests {
    use super::*;
    use std::sync::{Arc, Mutex, Condvar, atomic::{AtomicU32, AtomicU64, Ordering}, mpsc};

    struct SlowBackend {
        gate: Arc<(Mutex<bool>, Condvar)>,
        entered: mpsc::Sender<()>,
        clock: Arc<AtomicU64>,
    }
    struct SlowReader {
        gate: Arc<(Mutex<bool>, Condvar)>,
        entered: mpsc::Sender<()>,
        clock: Arc<AtomicU64>,
        data: io::Cursor<Vec<u8>>,
        began: bool,
    }
    impl Read for SlowReader {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if !self.began {
                self.began = true;
                let _ = self.entered.send(());
                let (lock, ready) = &*self.gate;
                let mut open = lock.lock().unwrap();
                while !*open { open = ready.wait(open).unwrap(); }
                self.clock.fetch_add(16_000_000_000, Ordering::Relaxed);
            }
            self.data.read(out)
        }
    }
    impl TwinBackend for SlowBackend {
        fn state(&self) -> (u64, String) { (1, "fixture".into()) }
        fn app_paths(&self) -> Vec<String> { vec!["/apps/game".into()] }
        fn prefs_bytes(&self) -> Vec<u8> { vec![] }
        fn app_size(&self, _: &str) -> io::Result<u64> { Ok(2 * CHUNK_BYTES as u64 + 1) }
        fn open_app(&self, _: &str) -> io::Result<Box<dyn Read>> {
            Ok(Box::new(SlowReader { gate:self.gate.clone(), entered:self.entered.clone(), clock:self.clock.clone(),
                data:io::Cursor::new(vec![42; 2 * CHUNK_BYTES + 1]), began:false }))
        }
    }
    fn backend(open: bool) -> (SlowBackend, mpsc::Receiver<()>) {
        let (entered, rx) = mpsc::channel();
        (SlowBackend { gate:Arc::new((Mutex::new(open),Condvar::new())), entered, clock:Arc::new(AtomicU64::new(0)) }, rx)
    }
    fn release(gate: &Arc<(Mutex<bool>,Condvar)>) { *gate.0.lock().unwrap() = true; gate.1.notify_all(); }

    #[test]
    fn synchronous_twin_read_loses_original_voice_command_after_connect_lease() {
        let (backend, _) = backend(true);
        let mut ui = crate::voice_header_test::VoiceUi::default();
        assert!(ui.command("power1", "talk", 0));
        TwinEngine::new().build_manifest(&backend, None);
        let after_io = backend.clock.load(Ordering::Relaxed);
        assert!(after_io > crate::voice_header_test::CONNECT_TIMEOUT_NS);
        ui.expire(after_io, false);
        assert!(!ui.active);
        // trusted_ui's unchanged expiry path replaces agent.cmd with a new End token.
        assert!(ui.command("expired1", "end", after_io));
        assert!(!ui.report(true,false,0,0,Some("power1"),false,after_io));
    }

    #[test]
    fn worker_keeps_actual_agent_talk_and_end_responsive_during_manifest_and_fetch() {
        for kind in ["twin_manifest", "twin_fetch"] {
            let (mut agent, rx, mut mac, _, _, _) = crate::tests::connected_agent();
            let (backend, entered) = backend(false);
            let gate = backend.gate.clone();
            agent.twin_worker = Some(TwinWorker::with_backend(backend, agent.phone_epoch.clone()));
            let request = json!({"t":kind,"id":7,"path":"/apps/game"});
            let started = Instant::now();
            agent.on_json(request);
            assert!(started.elapsed() < Duration::from_millis(200));
            entered.recv_timeout(Duration::from_secs(1)).unwrap();
            assert!(!agent.handle_agent_cmd("talk"));
            assert!(agent.listening.load(Ordering::Relaxed));
            assert!(crate::tests::drain_json(&rx, &mut mac).iter().any(|v| v["t"] == "mic" && v["listening"] == true));
            let mut ui = crate::voice_header_test::VoiceUi::default();
            ui.command("power1", "talk", 0);
            // Virtual time: keep the unchanged real VoiceUi lease alive while I/O is paused.
            for tick in 1..=170 {
                let now = tick * 100_000_000;
                assert!(ui.report(true,false,0,0,Some("power1"),false,now));
                ui.expire(now,false);
                assert!(ui.active);
            }
            assert!(agent.handle_agent_cmd("end"));
            assert!(!agent.listening.load(Ordering::Relaxed));
            assert!(crate::tests::drain_json(&rx, &mut mac).iter().any(|v| v["t"] == "mic" && v["end"] == true));
            release(&gate);
            let deadline = Instant::now()+Duration::from_secs(2);
            loop {
                agent.flush_twin_records();
                let records = crate::tests::drain_json(&rx,&mut mac);
                if records.iter().any(|v| v["id"] == 7 && v["t"] == if kind == "twin_manifest" {"twin_manifest"} else {"twin_fetch_end"}) { break; }
                assert!(Instant::now()<deadline,"worker did not finish {kind}");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    #[test]
    fn worker_and_bundle_stream_keep_voice_responsive_and_abort_together_on_disconnect() {
        let (mut agent, rx, mut mac, _, _, _) = crate::tests::connected_agent();
        let (backend, entered) = backend(false);
        let gate = backend.gate.clone();
        agent.twin_worker = Some(TwinWorker::with_backend(backend, agent.phone_epoch.clone()));
        agent.on_json(json!({"t":"twin_manifest", "id":77}));
        entered.recv_timeout(Duration::from_secs(1)).unwrap();
        agent.bundle_stage_path = std::env::temp_dir().join(format!("combined-bundle-{}.stage", std::process::id())).display().to_string();
        // Apps install without a question here (Settings), so the bundle streams at once.
        agent.sys_hook = Box::new(|line| if line == "get fp.agentAutoApps" { "on\n" } else { "ok\n" }.into());
        let raw = crate::bundle_install::format::encode_with("bin/game", "", &[("bin/game",0o755,b"game")],true).unwrap();
        let digest = crate::secure::hex(&crate::secure::sha256(&[&raw]));
        agent.on_json(json!({"t":"install", "encoding":"vbdl1", "name":"game", "title":"Game", "request":"combined",
            "size":raw.len(), "bytes":raw.len(), "sha256":digest}));
        assert!(crate::tests::drain_json(&rx,&mut mac).iter().any(|v|v["t"]=="install_progress"&&v["offset"]==0));
        let mut record = vec![0x30]; record.extend_from_slice(&0u32.to_le_bytes()); record.extend_from_slice(&raw[..14336]);
        agent.on_record(&record);
        assert!(crate::tests::drain_json(&rx,&mut mac).iter().any(|v|v["t"]=="install_progress"&&v["offset"]==14336));
        let began = Instant::now(); agent.flush_twin_records();
        assert!(!agent.handle_agent_cmd("talk"));
        assert!(began.elapsed()<Duration::from_millis(200));
        assert!(agent.listening.load(Ordering::Relaxed));
        assert!(crate::tests::drain_json(&rx,&mut mac).iter().any(|v|v["t"]=="mic"&&v["listening"]==true));
        agent.on_net(crate::link::Net::PeerDown);
        assert!(agent.bundle_install.is_none());
        assert!(!std::path::Path::new(&agent.bundle_stage_path).exists());
        release(&gate);
        for _ in 0..20 {
            agent.flush_twin_records();
            assert!(crate::tests::drain_json(&rx,&mut mac).is_empty(), "old worker output escaped after disconnect");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn worker_requests_are_bounded_and_old_session_output_is_never_sent() {
        let (mut agent, rx, mut mac, _, _, _) = crate::tests::connected_agent();
        let (backend, entered) = backend(false);
        let gate = backend.gate.clone();
        let epoch = agent.phone_epoch.clone();
        agent.twin_worker=Some(TwinWorker::with_backend(backend,epoch.clone()));
        let worker=agent.twin_worker.as_ref().unwrap();
        assert!(worker.submit(0,json!({"t":"twin_manifest","id":1})));
        entered.recv_timeout(Duration::from_secs(1)).unwrap();
        for id in 2..=5 { assert!(worker.submit(0,json!({"t":"twin_manifest","id":id}))); }
        assert!(!worker.submit(0,json!({"t":"twin_manifest","id":6})));
        epoch.store(1,Ordering::Relaxed);
        release(&gate);
        let deadline=Instant::now()+Duration::from_secs(2);
        loop {
            agent.flush_twin_records();
            assert!(crate::tests::drain_json(&rx,&mut mac).is_empty(),"old session result was sent");
            if agent.twin_worker.as_ref().unwrap().submit(1,json!({"t":"twin_manifest","id":99})) { break; }
            assert!(Instant::now()<deadline); std::thread::sleep(Duration::from_millis(2));
        }
        loop {
            agent.flush_twin_records();
            let records=crate::tests::drain_json(&rx,&mut mac);
            if records.iter().any(|v|v["id"]==99) { break; }
            assert!(records.is_empty(),"old session output escaped after new request");
            assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(2));
        }
    }
}
