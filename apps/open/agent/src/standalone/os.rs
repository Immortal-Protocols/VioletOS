//! Local owner OS artifacts. No model-chosen paths, keys, commands or slots.
//! The immutable input kit is host/factory provisioned and anchored by a built-in hash. This first operation
//! changes only Home's release note; it assembles an image, not source code.
use super::Result;
use crate::{
    os_install::{self, Link, Phone},
    secure,
};
use ring::{
    rand::SystemRandom,
    signature::{self, KeyPair},
};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
const INPUTS: &str = "/apps/os-inputs";
const ANCHOR: &str = "/etc/violet-os-inputs.sha256";
const ANCHOR_ENTRY: &str = "etc/violet-os-inputs.sha256";
const OUTPUTS: &str = "/data/agent.os-build";
const KEY: &str = "/data/agent.os-owner-key";
const NOTE: &str = "etc/whats-new.json";
const PART: usize = 8 * 1024 * 1024;
const MAX_RAW: usize = 64 * 1024 * 1024;
const MAX_IMAGE: usize = 96 * 1024 * 1024 - 4096;
const BAD: &str = "OS build inputs are missing or invalid.";
const CHANGED: &str = "The prepared OS image changed. Build it again.";
pub const API: &str = "The OS trial builder only replaces Home's release-note message in a pinned Fogona base image. It assembles a genuine boot image on this phone, preserves kernel/services/keys/security version and every other base archive entry, signs with a private phone-owned key, and shows an exact diff and fingerprint. It does not compile OS source. Call prepare_os_note with the harmless visible message (1–240 characters). No install occurs during preparation. Try requires a separate tap and the existing trusted owner-key approval. The updater may refuse RAM boots, unhealthy fallback or unavailable storage. Never claim Try, Go Back or Keep succeeded without a local result. OS rollback does not undo shared app data.";
pub fn info() -> Value {
    let raw = violet::sys("update info");
    let fields = violet::fields(&raw);
    let overlay = violet::sys("overlay status");
    let overlay_fields = violet::fields(&overlay);
    let note = read_bound(Path::new("/etc/whats-new.json"), 8192)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    json!({"slot_sectors":fields.get("slot").and_then(|v|v.parse::<u32>().ok()),"running_slot":fields.get("running"),"trial":fields.get("trial"),"try":fields.get("try"),"base_files_sha256":overlay_fields.get("base"),"source":std::fs::read_to_string("/etc/violet-commit").ok().map(|s|s.trim().to_owned()),"note":note,"assembly_only":true})
}
fn sha(b: &[u8]) -> String {
    secure::hex(&secure::sha256(&[b]))
}
fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(at..at + 4).ok_or(BAD)?.try_into().map_err(|_| BAD)?,
    ))
}
fn align(n: usize, a: usize) -> Result<usize> {
    n.checked_add(a - 1).map(|n| n / a * a).ok_or(BAD)
}
fn read_bound(path: &Path, max: usize) -> Result<Vec<u8>> {
    if fs::symlink_metadata(path)
        .map_err(|_| BAD)?
        .file_type()
        .is_symlink()
    {
        return Err(BAD);
    }
    let f = fs::File::open(path).map_err(|_| BAD)?;
    if !f.metadata().map_err(|_| BAD)?.is_file() {
        return Err(BAD);
    }
    let mut out = Vec::new();
    f.take((max + 1) as u64)
        .read_to_end(&mut out)
        .map_err(|_| BAD)?;
    if out.len() > max {
        return Err(BAD);
    }
    Ok(out)
}
fn version(kernel: &[u8]) -> Result<u32> {
    let mut found = None;
    for (at, bytes) in kernel.windows(12).enumerate() {
        if bytes != b"VIOLETSYSVER" {
            continue;
        }
        if let (Ok(v), Ok(inv)) = (u32_at(kernel, at + 12), u32_at(kernel, at + 16)) {
            if v != 0 && inv == !v {
                if found.is_some_and(|old| old != v) {
                    return Err(BAD);
                }
                found = Some(v);
            }
        }
    }
    found.ok_or(BAD)
}
struct Entry<'a> {
    name: &'a str,
    data: &'a [u8],
    blob: &'a [u8],
}
fn archive(raw: &[u8]) -> Result<Vec<Entry<'_>>> {
    let mut at = 0;
    let mut entries = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    loop {
        if entries.len() >= 4096 || raw.get(at..at + 6) != Some(b"070701".as_slice()) {
            return Err(BAD);
        }
        let hex = |i: usize| {
            usize::from_str_radix(
                std::str::from_utf8(raw.get(at + 6 + i * 8..at + 14 + i * 8).ok_or(BAD)?)
                    .map_err(|_| BAD)?,
                16,
            )
            .map_err(|_| BAD)
        };
        let (size, n) = (hex(6)?, hex(11)?);
        if n < 1 || n > 256 {
            return Err(BAD);
        }
        let name_bytes = raw.get(at + 110..at + 110 + n).ok_or(BAD)?;
        if name_bytes[n - 1] != 0 {
            return Err(BAD);
        }
        let name = std::str::from_utf8(&name_bytes[..n - 1]).map_err(|_| BAD)?;
        if name.is_empty()
            || name.starts_with('/')
            || name.split('/').any(|p| p == "..")
            || !names.insert(name)
        {
            return Err(BAD);
        }
        let start = align(at + 110 + n, 4)?;
        let end = align(start.checked_add(size).ok_or(BAD)?, 4)?;
        entries.push(Entry {
            name,
            data: raw.get(start..start + size).ok_or(BAD)?,
            blob: raw.get(at..end).ok_or(BAD)?,
        });
        at = end;
        if name == "TRAILER!!!" {
            if size != 0 || raw[at..].iter().any(|&b| b != 0) {
                return Err(BAD);
            }
            return Ok(entries);
        }
    }
}
fn entry(name: &str, data: &[u8]) -> Vec<u8> {
    let fields = [
        0,
        0o100444,
        0,
        0,
        1,
        0,
        data.len(),
        0,
        0,
        0,
        0,
        name.len() + 1,
        0,
    ];
    let mut b = b"070701".to_vec();
    for v in fields {
        b.extend_from_slice(format!("{v:08x}").as_bytes());
    }
    b.extend_from_slice(name.as_bytes());
    b.push(0);
    while b.len() % 4 != 0 {
        b.push(0)
    }
    b.extend_from_slice(data);
    while b.len() % 4 != 0 {
        b.push(0)
    }
    b
}
fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ (0xedb88320u32.wrapping_mul(c & 1));
        }
    }
    !c
}
fn gzip(raw: &[u8]) -> Vec<u8> {
    let mut b = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
    b.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(raw, 4));
    b.extend_from_slice(&crc32(raw).to_le_bytes());
    b.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    b
}
struct Image {
    bytes: Vec<u8>,
    before: Option<Value>,
    version: u32,
    source: String,
    base: String,
    files_sha: String,
    kernel_stamp: String,
}
fn assemble(dir: &Path, expected_pins: &str, message: &str) -> Result<Image> {
    if message.trim().is_empty()
        || message.chars().count() > 240
        || message.chars().any(|c| c.is_control())
    {
        return Err("Use a visible OS note of 1–240 characters.");
    }
    let pins_bytes = read_bound(&dir.join("pins.json"), 4096)?;
    if expected_pins.len() != 64
        || !expected_pins.bytes().all(|c| c.is_ascii_hexdigit())
        || sha(&pins_bytes) != expected_pins
    {
        return Err("OS input kit does not match this system's trusted manifest.");
    }
    let pins: Value = serde_json::from_slice(&pins_bytes).map_err(|_| BAD)?;
    let mut k = read_bound(&dir.join("template.bin"), 32 * 1024 * 1024)?;
    let original = read_bound(&dir.join("initfs.vgz"), 32 * 1024 * 1024)?;
    let source = pins["source"]
        .as_str()
        .filter(|s| s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or(BAD)?
        .to_owned();
    if pins["schema"] != 1
        || pins["target"] != "fogona"
        || pins["kernel"] != sha(&k)
        || pins["initfs"] != sha(&original)
        || k.get(56..60) != Some(b"ARM\x64".as_slice())
        || k.get(64..72) != Some(b"FGIMAGE1".as_slice())
        || k.get(72..104) != Some([0u8; 32].as_slice())
        || k.get(104..112) != Some(b"FGINITFS".as_slice())
        || original.get(..4) != Some(b"VGZ1".as_slice())
        || (u32_at(&original, 4)? as usize)
            .checked_add(8)
            .is_none_or(|end| end > original.len())
    {
        return Err(BAD);
    }
    let packed_end = 8 + u32_at(&original, 4)? as usize;
    if original[packed_end..].iter().any(|&b| b != 0) {
        return Err(BAD);
    }
    let embedded = match pins["layout"].as_str() {
        Some("embedded") => {
            let offset = pins["embedded_offset"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or(BAD)?;
            if offset < 152
                || k.get(offset..offset.checked_add(original.len()).ok_or(BAD)?)
                    != Some(original.as_slice())
                || k[112..152].iter().any(|&b| b != 0)
            {
                return Err(BAD);
            }
            Some(offset)
        }
        None | Some("ramdisk") => None,
        _ => return Err(BAD),
    };
    let code = if let Some(offset) = embedded {
        let mut code = k[..offset].to_vec();
        code.extend_from_slice(&k[offset + original.len()..]);
        code
    } else {
        k.clone()
    };
    // Hardware's marker belongs to loader code, never to ordinary archived
    // app strings (including this validator) or zero-filled reserved space.
    if code.windows(18).any(|b| b == b"VIOLETUSBTESTIMAGE") {
        return Err("Build OS inputs without USB test prompts first.");
    }
    let raw =
        violet::http::gunzip_with_limit(&original[8..packed_end], MAX_RAW).map_err(|_| BAD)?;
    let v = version(&code)?;
    let entries = archive(&raw)?;
    let before = entries
        .iter()
        .find(|e| e.name == NOTE)
        .map(|e| {
            if e.data.len() > 8192 {
                Err(BAD)
            } else {
                serde_json::from_slice(e.data).map_err(|_| BAD)
            }
        })
        .transpose()?;
    let note=serde_json::to_vec(&json!({"version":v.to_string(),"date":"Built on Violet","features":[{"title":"Built on Violet","line":message,"mark":"notes"}]})).map_err(|_|BAD)?;
    let mut changed = Vec::new();
    for e in &entries {
        if e.name == ANCHOR_ENTRY {
            return Err(BAD);
        }
        if e.name == NOTE {
            continue;
        }
        if e.name == "TRAILER!!!" {
            changed.extend_from_slice(&entry(NOTE, &note));
            changed.extend_from_slice(&entry(ANCHOR_ENTRY, expected_pins.as_bytes()));
        }
        changed.extend_from_slice(e.blob);
    }
    if changed.len() > MAX_RAW {
        return Err("OS input kit exceeds the supported image memory bound.");
    }
    let packed = gzip(&changed);
    let mut initfs = b"VGZ1".to_vec();
    initfs.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    initfs.extend_from_slice(&packed);
    if let Some(offset) = embedded {
        if initfs.len() > original.len() {
            return Err(
                "OS note exceeds the reserved embedded image span. Use a larger qualified base.",
            );
        }
        k[offset..offset + original.len()].fill(0);
        k[offset..offset + initfs.len()].copy_from_slice(&initfs);
    } else {
        k[112..120].copy_from_slice(&(initfs.len() as u64).to_le_bytes());
        k[120..152].copy_from_slice(&secure::sha256(&[&initfs]));
    }
    let stamp = secure::sha256(&[&k]);
    k[72..104].copy_from_slice(&stamp);
    let mut image = vec![0u8; 4096];
    image[..8].copy_from_slice(b"ANDROID!");
    image[8..12].copy_from_slice(&(k.len() as u32).to_le_bytes());
    image[12..16].copy_from_slice(
        &(if embedded.is_some() {
            0u32
        } else {
            initfs.len() as u32
        })
        .to_le_bytes(),
    );
    image[20..24].copy_from_slice(&1584u32.to_le_bytes());
    image[40..44].copy_from_slice(&4u32.to_le_bytes());
    image.extend_from_slice(&k);
    image.resize(align(image.len(), 4096)?, 0);
    if embedded.is_none() {
        image.extend_from_slice(&initfs);
        image.resize(align(image.len(), 4096)?, 0);
    }
    if image.len() > MAX_IMAGE {
        return Err("OS image does not fit this board.");
    }
    Ok(Image {
        bytes: image,
        before,
        version: v,
        source,
        base: pins["initfs"].as_str().ok_or(BAD)?.to_owned(),
        files_sha: sha(&changed),
        kernel_stamp: secure::hex(&stamp),
    })
}
fn key(path: &Path) -> Result<signature::EcdsaKeyPair> {
    let rng = SystemRandom::new();
    if !path.exists() {
        let doc = signature::EcdsaKeyPair::generate_pkcs8(
            &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
            &rng,
        )
        .map_err(|_| "Could not create the phone's owner key.")?;
        use std::os::unix::fs::OpenOptionsExt;
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
        {
            Ok(mut f) => {
                f.write_all(doc.as_ref())
                    .and_then(|_| f.sync_all())
                    .map_err(|_| "Could not save the phone's owner key.")?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err("Could not save the phone's owner key."),
        }
    }
    let pkcs = read_bound(path, 4096)?;
    signature::EcdsaKeyPair::from_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, &pkcs, &rng)
        .map_err(|_| "The phone's existing owner key is invalid; it was not replaced.")
}
fn manifest(image: &[u8], v: u32, key: &signature::EcdsaKeyPair) -> Result<Vec<u8>> {
    let mut b = vec![0u8; 512];
    b[..4].copy_from_slice(b"VOT1");
    b[4..8].copy_from_slice(&3u32.to_le_bytes());
    b[8..12].copy_from_slice(&v.to_le_bytes());
    b[12..16].copy_from_slice(b"FOGO");
    b[16..20].copy_from_slice(&3u32.to_le_bytes());
    b[20..24].copy_from_slice(&(image.len() as u32).to_le_bytes());
    b[32..64].copy_from_slice(&secure::sha256(&[image]));
    let sig = key
        .sign(&SystemRandom::new(), &b[..64])
        .map_err(|_| "Could not sign the OS image.")?;
    b[64..128].copy_from_slice(sig.as_ref());
    b[128..132].copy_from_slice(b"OWN1");
    b[132..197].copy_from_slice(key.public_key().as_ref());
    b[197] = 11;
    b[198..209].copy_from_slice(b"This Violet");
    Ok(b)
}
pub struct Plan {
    root: PathBuf,
    parts: Vec<(usize, String)>,
    pub summary: String,
    manifest: Vec<u8>,
    image_sha: String,
    files_sha: String,
    kernel_stamp: String,
    pub id: String,
    size: usize,
    retained: bool,
}
impl Drop for Plan {
    fn drop(&mut self) {
        if !self.retained {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}
impl Plan {
    fn read(&self, offset: usize, len: usize) -> Result<Vec<u8>> {
        if offset.checked_add(len).is_none_or(|end| end > self.size) {
            return Err(CHANGED);
        }
        let mut out = Vec::with_capacity(len);
        let mut at = offset;
        while out.len() < len {
            let idx = at / PART;
            let inner = at % PART;
            let (size, _) = self.parts.get(idx).ok_or(CHANGED)?;
            let n = (len - out.len()).min(size.checked_sub(inner).ok_or(CHANGED)?);
            if n == 0 {
                return Err(CHANGED);
            }
            let mut f = fs::File::open(self.root.join(format!("boot.part{idx:02}")))
                .map_err(|_| CHANGED)?;
            f.seek(SeekFrom::Start(inner as u64)).map_err(|_| CHANGED)?;
            let start = out.len();
            out.resize(start + n, 0);
            f.read_exact(&mut out[start..]).map_err(|_| CHANGED)?;
            at += n;
        }
        Ok(out)
    }
    fn verify(&self) -> Result<()> {
        let mut h = ring::digest::Context::new(&ring::digest::SHA256);
        let mut total = 0;
        for (i, (len, want)) in self.parts.iter().enumerate() {
            let b = read_bound(&self.root.join(format!("boot.part{i:02}")), PART)
                .map_err(|_| CHANGED)?;
            if b.len() != *len || sha(&b) != *want {
                return Err(CHANGED);
            }
            h.update(&b);
            total += b.len();
        }
        if total != self.size
            || secure::hex(h.finish().as_ref()) != self.image_sha
            || secure::unhex(&self.image_sha).as_deref() != Some(&self.manifest[32..64])
        {
            return Err(CHANGED);
        }
        signature::UnparsedPublicKey::new(
            &signature::ECDSA_P256_SHA256_FIXED,
            &self.manifest[132..197],
        )
        .verify(&self.manifest[..64], &self.manifest[64..128])
        .map_err(|_| CHANGED)
    }
    fn offer(&self) -> Value {
        json!({"offer_id":self.id,"title":"Built on Violet","mac_name":"This Violet","manifest":secure::hex(&self.manifest[..224]),"size":self.size})
    }
}
pub fn prepare(message: &str) -> Result<Plan> {
    let _wake = CpuWake::new();
    let anchor = read_bound(Path::new(ANCHOR), 65)?;
    let expected = std::str::from_utf8(&anchor).map_err(|_| BAD)?.trim();
    prepare_at(
        Path::new(INPUTS),
        expected,
        Path::new(OUTPUTS),
        Path::new(KEY),
        message,
    )
}
fn prepare_at(
    inputs: &Path,
    expected_pins: &str,
    outputs: &Path,
    keyfile: &Path,
    message: &str,
) -> Result<Plan> {
    let image = assemble(inputs, expected_pins, message)?;
    let signing = key(keyfile)?;
    let sector = manifest(&image.bytes, image.version, &signing)?;
    fs::create_dir_all(outputs).map_err(|_| "Could not save the OS artifact.")?;
    let id = secure::hex(&secure::random::<16>());
    let root = outputs.join(&id);
    fs::create_dir(&root).map_err(|_| "Could not save the OS artifact.")?;
    let result = (|| {
        let mut parts = Vec::new();
        for (i, b) in image.bytes.chunks(PART).enumerate() {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(root.join(format!("boot.part{i:02}")))
                .map_err(|_| BAD)?;
            f.write_all(b).and_then(|_| f.sync_all()).map_err(|_| BAD)?;
            parts.push((b.len(), sha(b)));
        }
        let digest = sha(&image.bytes);
        let fp = sha(signing.public_key().as_ref()).to_uppercase();
        let summary=format!("OS diff: {NOTE}\nBefore: {}\nAfter: {message}\nPinned source: {}\n{} bytes; SHA256 {digest}\nOwner key {}-{}\nKernel, services, keys and security version {} stay unchanged. Shared app data is not rolled back. Try needs the phone's trusted approval; Keep and Go Back remain in Settings. Ask to show the OS note after restart.",image.before.map(|v|v.to_string()).unwrap_or_else(||"absent".into()),image.source,image.bytes.len(),&fp[..4],&fp[4..8],image.version);
        let p = Plan {
            root: root.clone(),
            parts,
            summary,
            manifest: sector,
            image_sha: digest,
            files_sha: image.files_sha.clone(),
            kernel_stamp: image.kernel_stamp.clone(),
            id,
            size: image.bytes.len(),
            retained: false,
        };
        p.verify()?;
        let receipt = json!({"schema":1,"target":"fogona","assembly_only":true,"source":image.source,"base_initfs":image.base,"version":image.version,"length":p.size,"sha256":p.image_sha,"base_files_sha256":p.files_sha,"kernel_stamp":p.kernel_stamp,"manifest":secure::hex(&p.manifest),"changed_file":NOTE,"note":message,"applied":false});
        let mut record = fs::File::create(root.join("receipt.json")).map_err(|_| BAD)?;
        record
            .write_all(receipt.to_string().as_bytes())
            .and_then(|_| record.sync_all())
            .map_err(|_| BAD)?;
        Ok(p)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(root);
    }
    result
}
struct CpuWake;
impl CpuWake {
    fn new() -> Self {
        let _ = violet::sys("wakelock 1");
        Self
    }
}
impl Drop for CpuWake {
    fn drop(&mut self) {
        let _ = violet::sys("wakelock 0");
    }
}
struct LocalPhone;
impl Drop for LocalPhone {
    fn drop(&mut self) {
        let _ = fs::remove_file(os_install::Files::phone().stage);
    }
}
fn save_record(record: os_install::Record, path: &Path) -> std::io::Result<()> {
    let text = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "[]".into(),
        Err(e) => return Err(e),
    };
    let raw: Vec<Value> = serde_json::from_str(&text)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let mut records = os_install::Record::read(&text);
    if records.len() != raw.len() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "existing OS records are malformed",
        ));
    }
    records.retain(|r| r.slot != record.slot);
    records.push(record);
    let temporary = path.with_extension("tmp");
    let mut f = fs::File::create(&temporary)?;
    f.write_all(os_install::Record::write(&records).as_bytes())?;
    f.sync_all()?;
    fs::rename(temporary, path)
}

impl Phone for LocalPhone {
    fn sys(&mut self, line: &str) -> String {
        violet::sys(line)
    }
    fn stage(&mut self, piece: &[u8]) -> std::io::Result<()> {
        fs::write(os_install::Files::phone().stage, piece)
    }
    fn send(&mut self, _message: Value) {}
}
/// Only the Try card calls this. The existing updater owns physical approval,
/// inactive-slot writing, readback, signature/version checks and activation.
/// This function never reboots, keeps a trial or chooses a slot itself.
pub fn try_image(plan: &mut Plan) -> std::result::Result<String, String> {
    if violet::sys("get agent.os_restart").trim() == "1"
        || matches!(
            violet::sys("get ui.update").split('|').next(),
            Some("start" | "dl" | "ver" | "ready")
        )
    {
        return Err("Finish or restart the current system update first.".into());
    }
    plan.verify().map_err(String::from)?;
    plan.retained = true;
    let _wake = CpuWake::new();
    let mut phone = LocalPhone;
    let record = transfer(
        plan,
        &mut phone,
        || Instant::now(),
        || std::thread::sleep(Duration::from_millis(50)),
    )?;
    let recorded = save_record(record, Path::new(&os_install::Files::phone().record)).is_ok();
    let _ = phone.sys("set agent.os_restart 1");
    let version = u32_at(&plan.manifest, 8).map_err(String::from)?;
    let _ = phone.sys(&format!("set ui.update ready|{version}"));
    Ok(if recorded {"OS change is staged as a trial. Restart from Settings to try it. Keep or Go Back uses the existing system controls."}else{"OS change is staged as a trial, but its local attribution record could not be saved. Use Settings to restart; the system still enforces Try and rollback."}.into())
}
fn transfer(
    plan: &Plan,
    phone: &mut dyn Phone,
    mut now: impl FnMut() -> Instant,
    mut wait: impl FnMut(),
) -> std::result::Result<os_install::Record, String> {
    plan.verify().map_err(String::from)?;
    let mut i = os_install::OsInstall::begin(&plan.offer(), true, now(), phone)?;
    // The local adapter still passes through the exact Mac transfer protocol:
    // collect os_need offsets, read our private verified bytes, then data().
    // Phone::send messages are collected by a wrapper, never sent to a Mac.
    struct Capture<'a> {
        inner: &'a mut dyn Phone,
        wants: Vec<Value>,
    }
    impl Phone for Capture<'_> {
        fn sys(&mut self, s: &str) -> String {
            self.inner.sys(s)
        }
        fn stage(&mut self, b: &[u8]) -> std::io::Result<()> {
            self.inner.stage(b)
        }
        fn send(&mut self, v: Value) {
            self.wants.push(v)
        }
    }
    let mut p = Capture {
        inner: phone,
        wants: Vec::new(),
    };
    let mut renewed = now();
    let result = (|| loop {
        let at = now();
        if at.saturating_duration_since(renewed) >= Duration::from_secs(120) {
            p.sys("wakelock 1");
            renewed = at;
        }
        i.step(now(), Link::Direct, &mut p);
        for v in p.wants.drain(..) {
            if v["t"] != "os_need" || v["offer_id"] != plan.id {
                return Err("Unexpected local OS transfer request.".into());
            }
            let offset = v["offset"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or(CHANGED)?;
            let len = v["len"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|&n| n <= 65536)
                .ok_or(CHANGED)?;
            let data = plan.read(offset, len).map_err(String::from)?;
            let mut body = (offset as u32).to_le_bytes().to_vec();
            body.extend_from_slice(&data);
            i.data(&body, now());
        }
        if i.applied() {
            return Ok(os_install::Record::of(&i));
        }
        if i.failed() {
            return Err(i.stand().message);
        }
        wait();
    })();
    if result.is_err() {
        i.cancel(p.inner);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture {
        dir: PathBuf,
        inputs: PathBuf,
        out: PathBuf,
        key: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "violet-os-{}",
                secure::hex(&secure::random::<12>())
            ));
            fs::create_dir_all(&dir).unwrap();
            let inputs = dir.join("inputs");
            fs::create_dir(&inputs).unwrap();
            let mut kernel = vec![0u8; 4096];
            kernel[56..60].copy_from_slice(b"ARM\x64");
            kernel[64..72].copy_from_slice(b"FGIMAGE1");
            kernel[104..112].copy_from_slice(b"FGINITFS");
            kernel[256..268].copy_from_slice(b"VIOLETSYSVER");
            kernel[268..272].copy_from_slice(&1u32.to_le_bytes());
            kernel[272..276].copy_from_slice(&(!1u32).to_le_bytes());
            let mut raw = entry("etc/kept", b"unchanged exact file");
            raw.extend_from_slice(&entry(NOTE, br#"{"version":"1","features":[]}"#));
            raw.extend_from_slice(&entry("TRAILER!!!", &[]));
            let zipped = gzip(&raw);
            let mut initfs = b"VGZ1".to_vec();
            initfs.extend_from_slice(&(zipped.len() as u32).to_le_bytes());
            initfs.extend_from_slice(&zipped);
            fs::write(inputs.join("template.bin"), &kernel).unwrap();
            fs::write(inputs.join("initfs.vgz"), &initfs).unwrap();
            fs::write(inputs.join("pins.json"),json!({"schema":1,"target":"fogona","source":"1".repeat(40),"kernel":sha(&kernel),"initfs":sha(&initfs)}).to_string()).unwrap();
            Self {
                inputs,
                out: dir.join("outputs"),
                key: dir.join("owner-key"),
                dir,
            }
        }
        fn anchor(&self) -> String {
            sha(&fs::read(self.inputs.join("pins.json")).unwrap())
        }
        fn prepare(&self) -> Plan {
            prepare_at(
                &self.inputs,
                &self.anchor(),
                &self.out,
                &self.key,
                "Violet OS QA marker",
            )
            .unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
    #[test]
    #[ignore = "manual pinned public input-kit fixture, no device or account"]
    fn real_pinned_input_kit_assembles_and_signs() {
        let dir = PathBuf::from(
            std::env::var("VIOLET_OS_REAL_INPUTS").expect("input kit package directory"),
        );
        let out = PathBuf::from(
            std::env::var("VIOLET_OS_REAL_OUTPUT").expect("new public evidence directory"),
        );
        fs::create_dir(&out).unwrap();
        let fixture = Fixture::new();
        let anchor = sha(&fs::read(dir.join("pins.json")).unwrap());
        let start = Instant::now();
        let p = prepare_at(
            &dir,
            &anchor,
            &fixture.out,
            &fixture.key,
            "Violet OS QA marker",
        )
        .unwrap();
        fs::write(out.join("boot.img"), p.read(0, p.size).unwrap()).unwrap();
        fs::write(out.join("manifest.bin"), &p.manifest).unwrap();
        fs::write(out.join("summary.txt"), &p.summary).unwrap();
        fs::write(out.join("receipt.json"),json!({"bytes":p.size,"sha256":p.image_sha,"base_files_sha256":p.files_sha,"kernel_stamp":p.kernel_stamp,"elapsed_ms":start.elapsed().as_millis(),"input_pins_sha256":anchor,"assembly_only":true,"applied":false}).to_string()).unwrap();
        p.verify().unwrap();
    }
    #[test]
    fn pinned_image_diff_hash_signature_and_private_owner_key() {
        let f = Fixture::new();
        let p = f.prepare();
        p.verify().unwrap();
        let bytes = p.read(0, p.size).unwrap();
        if let Ok(dir) = std::env::var("VIOLET_OS_PUBLIC_FIXTURE") {
            let dir = PathBuf::from(dir);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("boot.img"), &bytes).unwrap();
            fs::write(dir.join("manifest.bin"), &p.manifest).unwrap();
        }
        assert_eq!(&bytes[..8], b"ANDROID!");
        assert_eq!(u32_at(&bytes, 40).unwrap(), 4);
        let n = u32_at(&bytes, 8).unwrap() as usize;
        let k = &bytes[4096..4096 + n];
        let a = align(4096 + n, 4096).unwrap();
        let gz = &bytes[a..a + u32_at(&bytes, 12).unwrap() as usize];
        assert_eq!(&k[120..152], secure::sha256(&[gz]));
        let mut unstamped = k.to_vec();
        unstamped[72..104].fill(0);
        assert_eq!(&k[72..104], secure::sha256(&[&unstamped]));
        let raw = violet::http::gunzip_with_limit(&gz[8..], MAX_RAW).unwrap();
        assert_eq!(p.files_sha, sha(&raw));
        let entries = archive(&raw).unwrap();
        assert_eq!(
            entries.iter().find(|e| e.name == "etc/kept").unwrap().data,
            b"unchanged exact file"
        );
        assert_eq!(entries.len(), 4);
        let note: Value =
            serde_json::from_slice(entries.iter().find(|e| e.name == NOTE).unwrap().data).unwrap();
        assert_eq!(note["features"][0]["line"], "Violet OS QA marker");
        assert_eq!(&p.manifest[..4], b"VOT1");
        assert_eq!(u32_at(&p.manifest, 4).unwrap(), 3);
        assert_eq!(&p.manifest[12..16], b"FOGO");
        assert_eq!(&p.manifest[128..132], b"OWN1");
        let second = f.prepare();
        assert_eq!(&p.manifest[132..197], &second.manifest[132..197]);
        assert!(p.summary.contains("etc/whats-new.json"));
        assert!(p.summary.contains("Kernel, services, keys"));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&f.key).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    #[test]
    fn invalid_inputs_key_note_and_tampered_parts_fail_closed() {
        let f = Fixture::new();
        assert!(prepare_at(&f.inputs, &"0".repeat(64), &f.out, &f.key, "Valid note").is_err());
        assert!(!f.key.exists());
        assert!(prepare_at(&f.inputs, &f.anchor(), &f.out, &f.key, "").is_err());
        assert!(!f.key.exists());
        let mut p = f.prepare();
        fs::write(p.root.join("boot.part00"), b"tampered").unwrap();
        assert!(p.verify().is_err());
        p.manifest[64] ^= 1;
        assert!(p.verify().is_err());
        fs::write(&f.key, b"invalid existing key").unwrap();
        assert!(prepare_at(&f.inputs, &f.anchor(), &f.out, &f.key, "Valid note").is_err());
        assert_eq!(fs::read(&f.key).unwrap(), b"invalid existing key");
        fs::write(f.inputs.join("initfs.vgz"), b"corrupt").unwrap();
        assert!(assemble(&f.inputs, &f.anchor(), "Valid note").is_err());
        let mut raw = entry("same", b"a");
        raw.extend_from_slice(&entry("same", b"b"));
        raw.extend_from_slice(&entry("TRAILER!!!", &[]));
        assert!(archive(&raw).is_err());
    }
    #[test]
    fn hardware_test_marker_is_checked_in_loader_not_archived_app_strings() {
        let f = Fixture::new();
        let old = fs::read(f.inputs.join("initfs.vgz")).unwrap();
        let raw = violet::http::gunzip_with_limit(&old[8..], MAX_RAW).unwrap();
        let mut changed = Vec::new();
        for e in archive(&raw).unwrap() {
            if e.name == "TRAILER!!!" {
                changed.extend_from_slice(&entry("apps/validator", b"VIOLETUSBTESTIMAGE"));
            }
            changed.extend_from_slice(e.blob);
        }
        let zipped = gzip(&changed);
        let mut archive = b"VGZ1".to_vec();
        archive.extend_from_slice(&(zipped.len() as u32).to_le_bytes());
        archive.extend_from_slice(&zipped);
        fs::write(f.inputs.join("initfs.vgz"), &archive).unwrap();
        let mut pins: Value =
            serde_json::from_slice(&fs::read(f.inputs.join("pins.json")).unwrap()).unwrap();
        pins["initfs"] = json!(sha(&archive));
        fs::write(f.inputs.join("pins.json"), pins.to_string()).unwrap();
        assert!(assemble(&f.inputs, &f.anchor(), "safe note").is_ok());
        let mut kernel = fs::read(f.inputs.join("template.bin")).unwrap();
        kernel[300..318].copy_from_slice(b"VIOLETUSBTESTIMAGE");
        pins["kernel"] = json!(sha(&kernel));
        fs::write(f.inputs.join("template.bin"), kernel).unwrap();
        fs::write(f.inputs.join("pins.json"), pins.to_string()).unwrap();
        assert!(matches!(
            assemble(&f.inputs, &f.anchor(), "safe note"),
            Err("Build OS inputs without USB test prompts first.")
        ));
    }
    #[test]
    fn embedded_span_preserves_code_and_rejects_bad_offset_or_capacity() {
        let f = Fixture::new();
        let mut k = fs::read(f.inputs.join("template.bin")).unwrap();
        let mut gz = fs::read(f.inputs.join("initfs.vgz")).unwrap();
        gz.resize(4096, 0);
        let offset = k.len();
        k.extend_from_slice(&gz);
        let mut pins: Value =
            serde_json::from_slice(&fs::read(f.inputs.join("pins.json")).unwrap()).unwrap();
        pins["kernel"] = json!(sha(&k));
        pins["initfs"] = json!(sha(&gz));
        pins["layout"] = json!("embedded");
        pins["embedded_offset"] = json!(offset);
        fs::write(f.inputs.join("template.bin"), &k).unwrap();
        fs::write(f.inputs.join("initfs.vgz"), &gz).unwrap();
        fs::write(f.inputs.join("pins.json"), pins.to_string()).unwrap();
        let p = f.prepare();
        let bytes = p.read(0, p.size).unwrap();
        assert_eq!(u32_at(&bytes, 12).unwrap(), 0);
        let updated = &bytes[4096..4096 + k.len()];
        assert_eq!(&updated[..72], &k[..72]);
        assert_eq!(&updated[104..offset], &k[104..offset]);
        let inner = &updated[offset..offset + gz.len()];
        let end = 8 + u32_at(inner, 4).unwrap() as usize;
        assert!(inner[end..].iter().all(|&b| b == 0));
        let raw = violet::http::gunzip_with_limit(&inner[8..end], MAX_RAW).unwrap();
        assert!(archive(&raw).unwrap().iter().any(|e| e.name == NOTE));
        pins["embedded_offset"] = json!(offset + 1);
        fs::write(f.inputs.join("pins.json"), pins.to_string()).unwrap();
        assert!(assemble(&f.inputs, &f.anchor(), "note").is_err());
    }
    #[test]
    fn canceled_review_discards_only_its_private_artifact() {
        let f = Fixture::new();
        let p = f.prepare();
        let dir = p.root.clone();
        assert!(dir.exists());
        drop(p);
        assert!(!dir.exists());
        assert!(f.key.exists());
    }
    struct Fake {
        commands: Vec<String>,
        stage: Vec<u8>,
        written: Vec<u8>,
        allow: bool,
        no_slot: bool,
        sector: Vec<u8>,
    }
    impl Fake {
        fn new(allow: bool) -> Self {
            Self {
                commands: vec![],
                stage: vec![],
                written: vec![],
                allow,
                no_slot: false,
                sector: vec![],
            }
        }
    }
    impl Phone for Fake {
        fn stage(&mut self, b: &[u8]) -> std::io::Result<()> {
            self.stage = b.to_vec();
            Ok(())
        }
        fn send(&mut self, _: Value) {}
        fn sys(&mut self, s: &str) -> String {
            self.commands.push(s.into());
            match s {
                "update info" => if self.no_slot {
                    "slot=0"
                } else {
                    "slot=196608 running=a trial=0 try=can"
                }
                .into(),
                "update manifest" => {
                    self.sector = self.stage.clone();
                    "ok".into()
                }
                "update check" => "error refused=10 system=1".into(),
                "update ask try" => "ok pending".into(),
                "update answer" => if self.allow { "allowed" } else { "denied" }.into(),
                "update apply" => if secure::sha256(&[&self.written]) == self.sector[32..64] {
                    "ok version=1"
                } else {
                    "error refused=7"
                }
                .into(),
                _ if s.starts_with("update write ") => {
                    let first: usize = s[13..].parse().unwrap();
                    assert_eq!(first * 512, self.written.len());
                    self.written.extend_from_slice(&self.stage);
                    "ok".into()
                }
                _ if s.starts_with("update hash ") => {
                    let w: Vec<u32> = s[12..]
                        .split_whitespace()
                        .map(|v| v.parse().unwrap())
                        .collect();
                    format!("ok {}", w[0] + w[1])
                }
                _ => panic!("unexpected command {s}"),
            }
        }
    }
    fn clock() -> impl FnMut() -> Instant {
        let mut at = Instant::now();
        move || {
            at += Duration::from_millis(300);
            at
        }
    }
    #[test]
    fn local_success_record_reuses_slot_schema_and_preserves_other_slot() {
        let f = Fixture::new();
        let p = f.prepare();
        let mut phone = Fake::new(true);
        let record = transfer(&p, &mut phone, clock(), || {}).unwrap();
        let path = f.dir.join("records");
        let mut other = record.clone();
        other.slot = 'a';
        other.offer_id = "previous".into();
        fs::write(&path, os_install::Record::write(&[other.clone()])).unwrap();
        save_record(record.clone(), &path).unwrap();
        let records = os_install::Record::read(&fs::read_to_string(&path).unwrap());
        assert_eq!(records.len(), 2);
        assert_eq!(records[0], other);
        assert_eq!(records[1], record);
        assert!(save_record(records[1].clone(), &f.dir.join("absent/record")).is_err());
        fs::write(&path, "corrupt record").unwrap();
        assert!(save_record(records[1].clone(), &path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "corrupt record");
    }
    #[test]
    fn local_exact_transfer_requires_trusted_approval_and_never_reboots_or_keeps() {
        let f = Fixture::new();
        let p = f.prepare();
        let mut deny = Fake::new(false);
        assert!(transfer(&p, &mut deny, clock(), || {}).is_err());
        assert!(deny.written.is_empty());
        assert!(deny.commands.contains(&"update ask try".into()));
        let mut allow = Fake::new(true);
        transfer(&p, &mut allow, clock(), || {}).unwrap();
        assert_eq!(allow.written, p.read(0, p.size).unwrap());
        assert!(!allow
            .commands
            .iter()
            .any(|c| c.contains("reboot") || c.contains("keep") || c.contains("back")));
        let mut no_slot = Fake::new(true);
        no_slot.no_slot = true;
        assert!(transfer(&p, &mut no_slot, clock(), || {}).is_err());
        assert_eq!(no_slot.commands, ["update info"]);
        assert!(no_slot.written.is_empty());
        fs::write(p.root.join("boot.part00"), b"changed").unwrap();
        let mut changed = Fake::new(true);
        assert!(transfer(&p, &mut changed, clock(), || {}).is_err());
        assert!(changed.commands.is_empty());
    }
}
