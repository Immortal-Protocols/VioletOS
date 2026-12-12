//! Phone-side Phone Twin boundary snapshot, chunked binary fetch (`0x41`), and
//! unsolicited `phone_state_changed` event engine over the paired PhoneLink session.
//!
//! Zero schema coupling: mirrors only opaque `/apps/` entries (user apps & active
//! signed overlays) and an optional opaque non-secret prefs blob, identified by
//! `base_commit`, monotonic `state_generation`, and SHA-256 content hashes.
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::time::{Duration, Instant};

use ring::digest::{Context, SHA256};
use serde_json::{json, Value};

/// PhoneLink record kind for Phone -> Mac `twin_fetch` binary chunks.
/// Body layout: `req_id (u32 LE) || offset (u32 LE) || bytes (<= CHUNK_BYTES)`.
pub const CHUNK_KIND: u8 = 0x41;
/// Maximum payload bytes per `0x41` record (matches `0x40` ceiling and PhoneLink's 16 KiB bound).
pub const CHUNK_BYTES: usize = 12 * 1024;
/// Maximum single artifact size served over `twin_fetch` (16 MiB, matching `MAX_OVERLAY_BYTES`).
pub const MAX_FETCH_BYTES: u64 = 16 * 1024 * 1024;
/// Poll cadence for detecting out-of-band OS generation bumps (e.g. prefs or external installs).
pub const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Narrow OS boundary so host unit tests and benchmarks run without `/dev/violet/sys`.
pub trait TwinBackend {
    fn state(&self) -> (u64, String);
    fn app_paths(&self) -> Vec<String>;
    fn prefs_bytes(&self) -> Vec<u8>;
    fn app_size(&self, path: &str) -> io::Result<u64>;
    fn open_app(&self, path: &str) -> io::Result<Box<dyn Read>>;
}

/// Maximum response read from `/dev/violet/sys` for Phone Twin commands (`twin-apps`, `twin-prefs`).
const MAX_SYS_READ_BYTES: usize = 256 * 1024;

fn sys_read_all(cmd: &str) -> String {
    use std::io::Write;
    let Ok(mut f) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/violet/sys") else {
        return String::new();
    };
    if f.write_all(format!("{cmd}\n").as_bytes()).is_err() {
        return String::new();
    }
    read_to_end_bounded(&mut f, MAX_SYS_READ_BYTES)
}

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
        Ok(std::fs::metadata(path)?.len())
    }

    fn open_app(&self, path: &str) -> io::Result<Box<dyn Read>> {
        Ok(Box::new(std::fs::File::open(path)?))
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
            let Ok(size) = backend.app_size(&path) else { continue };
            if size > MAX_FETCH_BYTES {
                continue;
            }
            let sha256 = if let Some(cached) = self.hash_cache.get(&(path.clone(), size, gen)) {
                cached.clone()
            } else {
                let Ok((actual_size, digest)) = hash_reader(backend, &path) else { continue };
                if actual_size > MAX_FETCH_BYTES {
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

        let size = match backend.app_size(path) {
            Ok(s) if s <= MAX_FETCH_BYTES => s,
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
            match hash_reader(backend, path) {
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
                    if offset + n as u64 > MAX_FETCH_BYTES || offset > u32::MAX as u64 {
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

fn hash_reader(backend: &dyn TwinBackend, path: &str) -> io::Result<(u64, String)> {
    let mut reader = backend.open_app(path)?;
    let mut ctx = Context::new(&SHA256);
    let mut buf = [0u8; 16 * 1024];
    let mut total = 0u64;
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                total += n as u64;
                if total > MAX_FETCH_BYTES {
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
}
