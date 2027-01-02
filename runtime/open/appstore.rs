//! Installed apps: programs added to /apps after the image was built (by the
//! agent, from the paired Mac) that survive a restart. The Storage service
//! keeps a disk extent for them (the last 12 MiB of boot_b on the handset, or
//! the first gibibyte of a claimed userdata; sectors 4096 onward in QEMU) and
//! moves its sectors through a 64 KiB window shared with this process
//! (data.rs `AppWindow`, behind `Medium`, so the host tests run this file).
//!
//! Layout, in 512-byte sectors: two copies of the directory (sectors 0-3 and
//! 4-7), then the programs. A directory is 2048 bytes: "VAPPS1\0\0", its
//! generation, the CRC-32 of the rest, then 31 entries of 64 bytes (name,
//! title, first sector, length, CRC-32 of the program, time). An install
//! writes the program into free sectors and flushes, then writes the newer
//! directory over the older copy and flushes again, so a power cut leaves
//! either the old set of apps or the new one, never a torn program.
//!
//! Integrity. The directory also holds, where earlier builds left zeros (so
//! they still read it), the place of a hash table (bytes 16-28: 2, its first
//! sector, its length) with the SHA-256 of every program as stored, and at
//! bytes 2016-2048 a tag Storage makes over the generation and the SHA-256 of
//! the directory and the table (vfsproto.rs APPS_SEAL), under the volume's
//! integrity key, which never leaves Storage. Storage keeps the generation in
//! /data's integrity record (violetfs/seal.rs). At start each copy is judged
//! by Storage (APPS_CHECK): one older than the record (put back from an
//! older state), one whose tag does not verify, and every program whose
//! SHA-256 is not the table's are refused before anything is put in /apps;
//! nothing is run that was not installed by this system under this
//! generation. A directory an earlier build wrote (no tag) is taken once if
//! it is newer than the record, or if the record has no generation yet (the
//! first boot of this build), and sealed at once. The hash table and a new
//! program never go over a program the current directory names, so a cut
//! before the new directory is durable leaves the apps as they were. Not
//! covered: putting back an older /data record from a saved image of the
//! disk with the app store of then (docs/encryption-at-rest.md, "Integrity").
//!
//! A package is an entry whose data is "VGZ1", the gzip length and the gzip of
//! a cpio archive (Python: /bin/python3 and /lib). It is unpacked into /bin
//! and /lib instead of becoming /apps/NAME, and gets no Home icon.
//!
//! A program may also be kept compressed: "VZ1\0", its length (u32 LE), then
//! raw DEFLATE (the form the agent receives it in). /apps/NAME gets the program
//! itself; the store keeps the compressed bytes, about half the size.
use crate::log;
use alloc::string::String;
use alloc::vec::Vec;

use super::fs::Fs;
#[path = "credential_release.rs"]
mod credential_release;
pub use credential_release::{Provenance, Release};
#[path = "install_review.rs"]
mod install_review;
#[path = "install_compatibility.rs"]
mod install_compatibility;
#[path = "../../store/verdict.rs"]
mod verdict;
use verdict::Verdicts;
pub const MAX_VERDICTS: usize = verdict::MAX;
pub use install_review::{developer_key, developer_message, Origin, Review, REVIEW_PENDING};

pub const WINDOW_SECTORS: u32 = 128;
const DIR_SECTORS: u32 = 4;
const FIRST_DATA: u32 = 2 * DIR_SECTORS;
const ENTRIES: usize = 31;
const MAGIC: &[u8; 8] = b"VAPPS1\0\0";
/// Bytes 16-20 of a directory that has a hash table and a tag.
const SEALED: u32 = 2;
const TAG_AT: usize = 2016;
/// A legacy package entry with an invalid ordinary app name. Older supported
/// Runtimes preserve its hashed extent when editing the VAPPS1 directory.
const PROTECTION_ENTRY: &str = ".protected-releases";
// Deterministic gzip of a newc archive containing one inert /lib marker.
// The legacy VGZ1 reader uses the recorded gzip length and ignores the
// authenticated extension. It loads the package as a reserved extent.
const PROTECTION_MARKER: &[u8] = &[
    0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0x33, 0x30,
    0x37, 0x30, 0x37, 0x30, 0x34, 0x80, 0x00, 0x30, 0x6d, 0x61, 0x68, 0x64,
    0x62, 0x80, 0x1d, 0x18, 0xa2, 0x72, 0x8d, 0x0c, 0xb1, 0x2b, 0xc3, 0xd0,
    0x96, 0x06, 0x63, 0xe5, 0x64, 0x26, 0xe9, 0xeb, 0x95, 0x65, 0xe6, 0xe7,
    0xa4, 0x96, 0xe8, 0x16, 0x14, 0xe5, 0x97, 0xa4, 0x26, 0x97, 0xa4, 0xa6,
    0xe8, 0x16, 0xa5, 0xe6, 0xa4, 0x26, 0x16, 0xa7, 0x16, 0x33, 0x00, 0x41,
    0x18, 0x58, 0x52, 0x01, 0x2e, 0xa9, 0x00, 0x95, 0x04, 0xd2, 0xc9, 0xf9,
    0x45, 0x29, 0xc5, 0x5c, 0x40, 0x35, 0x06, 0xc8, 0x6e, 0x36, 0x22, 0x64,
    0x39, 0x71, 0x6e, 0xc4, 0x00, 0x49, 0x30, 0x46, 0x48, 0x90, 0xa3, 0xa7,
    0x8f, 0x6b, 0x90, 0xa2, 0xa2, 0x22, 0xc8, 0x7d, 0x00, 0x52, 0x2d, 0xd8,
    0x20, 0x30, 0x01, 0x00, 0x00,
];
const PROTECTION_MAGIC: &[u8; 4] = b"VPR1";
const PROTECTION_RECORD: usize = 24 + 32 + Release::size();
use super::policy::STAGED;
/// Programs larger than this are refused (the extent is 12 MiB).
pub const MAX_PROGRAM: usize = 8 << 20;
pub const TITLES: &str = "/apps/.home";
/// The built-in Agent's path, also used for its device-control operations.
pub const INSTALLER: &str = "/apps/agent";

/// Storage's answers to APPS_CHECK (services/storage/vfsproto.rs APPS_*).
pub const CHECK_OK: u64 = 0;
pub const CHECK_STALE: u64 = 1;
pub const CHECK_BAD: u64 = 2;
pub const CHECK_NEWER: u64 = 3;
pub const CHECK_FIRST: u64 = 4;

/// The app extent and Storage's tag, as this file reaches them.
pub trait Medium {
    /// Sectors in the extent; 0 when there is none.
    fn sectors(&mut self) -> u32;
    fn read(&mut self, first: u32, count: u32, out: &mut Vec<u8>) -> bool;
    fn write(&mut self, first: u32, data: &[u8]) -> bool;
    fn flush(&mut self) -> bool;
    /// APPS_SEAL: the tag for a directory of `generation` and `digest`.
    fn seal(&mut self, generation: u32, digest: &[u8; 32]) -> Option<[u8; 32]>;
    /// APPS_CHECK: Storage's verdict (CHECK_*), and the record's generation
    /// and whether it has one. None: Storage could not answer.
    fn check(&mut self, generation: u32, digest: &[u8; 32], tag: Option<&[u8; 32]>) -> Option<(u64, u32, bool)>;
}

#[derive(Clone, Default)]
pub struct Entry {
    pub origin: Origin,
    pub artifact: [u8; 32],
    pub name: String,
    pub title: String,
    first: u32,
    len: u32,
    crc: u32,
    pub time: u32,
    /// SHA-256 of the program as stored (the hash table's).
    hash: [u8; 32],
    /// Unpacked into /bin and /lib (not stored in the directory: read from the data).
    pub package: bool,
    /// Immutable VBDL1 read-only app bundle mounted at `/apps/<name>/...`.
    pub bundle: bool,
    /// Relative entrypoint inside a VBDL1 bundle (e.g. `bin/ladybird`); empty otherwise.
    pub entrypoint: String,
    /// The app's manifest (policy.rs `envelope` or bundle manifest); empty if none.
    pub manifest: String,
    pub protected: Option<Release>,
    /// SHA-256 of the developer's P-256 release key, recorded by the first
    /// signed install (zeros: unsigned). GitHub origins only.
    pub developer: [u8; 32],
}

// Store and USB send chunks before the final origin is known. Only Preview
// declares its size up front and owns its upload from the first chunk.
enum BundleSource {
    Local,
    Preview { len: u32 },
    Github { owner: u64, repo: u64, artifact: [u8; 32], developer: [u8; 32] },
}

/// In-flight incremental upload of a VBDL1 bundle (64 KiB chunks from USB/IPC).
struct BundleUpload {
    preview: bool,
    name: String,
    title: String,
    first: u32,
    total_len: u32,
    written: u32,
    meta_end: usize,
    meta_prefix: Vec<u8>,
    sha: super::bundle::Sha256,
    crc: u32,
}

/// The next directory must fit *alongside* the current directory and its data.
struct DirectoryPlan {
    generation: u32,
    protection: Option<(u32, Vec<u8>)>,
    table: (u32, u32),
}

#[derive(Debug, PartialEq, Eq)]
pub enum InstallError {
    Invalid(&'static str),
    Unavailable(&'static str),
    Busy,
    Protected,
    Slots,
    /// All sizes in sectors. For metadata these are the gaps remaining
    /// after placing the bundle and any earlier metadata.
    Space { part: &'static str, needed: u32, largest: u32, free: u32 },
}

impl InstallError {
    fn reason(&self) -> &'static str {
        match self {
            Self::Invalid(msg) | Self::Unavailable(msg) => msg,
            Self::Busy => "bundle transfer in progress",
            Self::Protected => "protected update requires approval",
            Self::Slots => "too many installed apps",
            Self::Space { needed, free, .. } if needed <= free => "app storage is fragmented",
            Self::Space { .. } => "insufficient app storage",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Slots => alloc::format!("all {} app directory slots are in use", ENTRIES),
            Self::Space { part, needed, largest, free } => alloc::format!(
                "{}: {} needs {} contiguous bytes, largest gap {} of {} available",
                self.reason(), part, u64::from(*needed) * 512, u64::from(*largest) * 512, u64::from(*free) * 512,
            ),
            _ => String::from(self.reason()),
        }
    }
}

/// Runtime holds an immutable candidate while Display asks about the exact
/// previous and next release. No package is replaced while approval is pending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedRelease {
    name: String,
    generation: u32,
    first: u32,
    total_len: u32,
    predecessor: Option<Release>,
    next: Release,
    developer: [u8; 32],
    pub additions: String,
}

impl PreparedRelease {
    pub fn name(&self) -> &str { &self.name }
    pub fn requires_migration_approval(&self) -> bool { self.predecessor.is_some() }
}

/// Read-only handle to a mounted, verified, bounded VBDL1 bundle for Phone Twin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TwinBundleRef {
    pub first_sector: u32,
    pub len: u32,
    pub time: u32,
    pub hash: [u8; 32],
}

#[derive(Default)]
pub struct Store {
    pub camera_mapped: bool,
    /// Sectors in the extent; 0 when there is none (no Storage, or a small disk).
    sectors: u32,
    generation: u32,
    /// Which directory copy holds `generation` (0 or 1).
    copy: u32,
    /// The current directory's hash table: first sector and sectors.
    table: (u32, u32),
    pub entries: Vec<Entry>,
    /// A read or unrecognized directory must never be interpreted as free space.
    write_blocked: bool,
    /// The app that was deleted last and may come back (`keep`): its place is
    /// given to another one only when there is no other room (`place`).
    kept: Option<Entry>,
    upload: Option<BundleUpload>,
    pub review: Option<Review>,
    // The authenticated directory, not the Store's cache, owns this floor.
    verdicts: Vec<u8>,
    verdicts_dirty: bool,
    /// Large sealed bundles found at start whose bytes are still being hashed
    /// (`verify_step`): in `entries`, so nothing is placed over them, but not
    /// mounted until their SHA-256 matches the sealed directory.
    pending: Vec<PendingBundle>,
}

/// A bundle above this size is hashed in the background after start instead
/// of in `load`: reading 238 MB at the handset's ~8 MB/s would hold the
/// runtime's loop past the 30 s the SoC watchdog allows (supervisor README).
pub const EAGER_BUNDLE: u32 = 8 << 20;

struct PendingBundle {
    name: String,
    done: u32,
    sha: super::bundle::Sha256,
    /// The window asked for (`verify_next`) and not yet fed: its byte offset.
    asked: Option<u32>,
}

#[inline(never)]
fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    crc
}

pub fn crc32(data: &[u8]) -> u32 {
    !crc32_update(!0u32, data)
}

#[inline(never)]
pub(crate) fn push_u64(s: &mut String, mut n: u64) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    s.push_str(core::str::from_utf8(&buf[i..]).unwrap_or("0"));
}

#[allow(dead_code)]
#[inline(never)]
pub(crate) fn push_i64(s: &mut String, n: i64) {
    if n < 0 {
        s.push('-');
        push_u64(s, n.unsigned_abs());
    } else {
        push_u64(s, n as u64);
    }
}

#[allow(dead_code)]
#[inline(never)]
pub(crate) fn push_hex(s: &mut String, mut n: u32) {
    s.push_str("0x");
    let mut buf = [0u8; 8];
    let mut i = buf.len();
    loop {
        i -= 1;
        let d = (n & 0xf) as u8;
        buf[i] = if d < 10 { b'0' + d } else { b'a' + (d - 10) };
        n >>= 4;
        if n == 0 {
            break;
        }
    }
    s.push_str(core::str::from_utf8(&buf[i..]).unwrap_or("0"));
}

#[inline(never)]
fn clean_title(title: &str) -> String {
    title.chars().filter(|c| *c != '\t' && *c != '\n').take(23).collect()
}

fn text(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}
fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// A new install's name is at most this long: Storage keeps /data names of
/// up to 16 characters, and the app's files are /data/NAME and /data/NAME.KEY
/// (violet.py `_file`), so a key gets at least three.
pub const NEW_NAME: usize = 12;

/// A program name /apps can hold: 1-23 of a-z 0-9 _ -, not starting with '.'.
pub fn valid_name(name: &str) -> bool {
    (1..=23).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
}

/// One directory copy as read.
struct Dir {
    generation: u32,
    entries: Vec<Entry>,
    /// The hash table (first sector, bytes) and the tag, if it has them.
    table: Option<(u32, u32)>,
    tag: Option<[u8; 32]>,
    raw: Vec<u8>,
}

fn decode(raw: &[u8]) -> Option<Dir> {
    if raw.len() < 2048 || &raw[..8] != MAGIC || crc32(&raw[16..2048]) != word(raw, 12) {
        return None;
    }
    let mut entries = Vec::new();
    // The previously unused, authenticated word at 28 is a per-slot
    // local-origin bitmap. Old directories have zero here (unbound).
    for (i, e) in raw[32..32 + ENTRIES * 64].chunks_exact(64).enumerate() {
        let name = text(&e[..24]);
        if name.is_empty() {
            continue;
        }
        let origin = if word(raw, 16) == SEALED && word(raw, 28) & (1 << i) != 0 { Origin::Local } else { Origin::Legacy };
        entries.push(Entry { origin, name, title: text(&e[24..48]), first: word(e, 48), len: word(e, 52), crc: word(e, 56), time: word(e, 60), ..Entry::default() });
    }
    let sealed = word(raw, 16) == SEALED;
    let table = sealed.then(|| (word(raw, 20), word(raw, 24)));
    let tag = sealed.then(|| raw[TAG_AT..TAG_AT + 32].try_into().unwrap());
    Some(Dir { generation: word(raw, 8), entries, table, tag, raw: raw[..2048].to_vec() })
}

/// A directory without its tag and CRC (`finish` adds them).
fn encode(generation: u32, entries: &[Entry], table: (u32, u32)) -> Vec<u8> {
    let mut raw = alloc::vec![0u8; 2048];
    raw[..8].copy_from_slice(MAGIC);
    raw[8..12].copy_from_slice(&generation.to_le_bytes());
    for (k, v) in [SEALED, table.0, table.1].iter().enumerate() {
        raw[16 + 4 * k..20 + 4 * k].copy_from_slice(&v.to_le_bytes());
    }
    let local = entries.iter().enumerate().fold(0u32, |bits, (i,e)| bits | (u32::from(e.origin == Origin::Local) << i));
    raw[28..32].copy_from_slice(&local.to_le_bytes());
    for (e, slot) in entries.iter().zip(raw[32..32 + ENTRIES * 64].chunks_exact_mut(64)) {
        let n = e.name.len().min(23);
        slot[..n].copy_from_slice(&e.name.as_bytes()[..n]);
        let mut t = e.title.len().min(23);
        while !e.title.is_char_boundary(t) {
            t -= 1;
        }
        slot[24..24 + t].copy_from_slice(&e.title.as_bytes()[..t]);
        for (k, v) in [e.first, e.len, e.crc, e.time].iter().enumerate() {
            slot[48 + 4 * k..52 + 4 * k].copy_from_slice(&v.to_le_bytes());
        }
    }
    raw
}
fn finish(raw: &mut [u8], tag: &[u8; 32]) {
    raw[TAG_AT..TAG_AT + 32].copy_from_slice(tag);
    let crc = crc32(&raw[16..2048]);
    raw[12..16].copy_from_slice(&crc.to_le_bytes());
}
/// What the tag covers: the directory but its CRC and tag, then the table.
fn digest(raw: &[u8], table: &[u8]) -> [u8; 32] {
    let mut all = Vec::with_capacity(2048 + table.len());
    all.extend_from_slice(&raw[..12]);
    all.extend_from_slice(&raw[16..TAG_AT]);
    all.extend_from_slice(table);
    super::sha256(&all)
}
fn hashes(entries: &[Entry]) -> Vec<u8> {
    let mut t = Vec::with_capacity(entries.len() * 32);
    for e in entries { t.extend_from_slice(&e.hash); }
    t
}

fn decode_hashes(entries: &mut [Entry], table: &[u8]) -> bool {
    if table.len() != entries.len() * 32 { return false; }
    for (e, h) in entries.iter_mut().zip(table.chunks_exact(32)) { e.hash.copy_from_slice(h); }
    true
}

/// The directory and hash table stay byte-compatible with rollback readers.
/// Protected records live in a separately allocated package whose complete
/// bytes are covered by the existing sealed hash table.
fn protection_data(entries: &[Entry], verdicts: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"VGZ1");
    out.extend_from_slice(&(PROTECTION_MARKER.len() as u32).to_le_bytes());
    out.extend_from_slice(PROTECTION_MARKER);
    // VPR3 adds developer key fingerprints. It is written only once an app
    // is signed, so an earlier Runtime then refuses writes, never drops a key.
    let signed = || entries.iter().filter(|e| e.developer != [0; 32] && matches!(e.origin, Origin::Github { .. }));
    let keys = signed().count();
    if verdicts.is_empty() && keys == 0 {
        out.extend_from_slice(PROTECTION_MAGIC);
    } else {
        out.extend_from_slice(if keys == 0 { b"VPR2" } else { b"VPR3" });
        out.extend_from_slice(&(verdicts.len() as u32).to_le_bytes());
        out.extend_from_slice(verdicts);
        if keys != 0 {
            out.extend_from_slice(&(keys as u32).to_le_bytes());
            for e in signed() {
                let at = out.len();
                out.resize(at + 24, 0);
                out[at..at + e.name.len()].copy_from_slice(e.name.as_bytes());
                out.extend_from_slice(&e.developer);
            }
        }
    }
    for e in entries {
        if let Origin::Github { owner, repo } = e.origin {
            let at = out.len();
            out.resize(at + 24, 0);
            out[at..at + e.name.len()].copy_from_slice(e.name.as_bytes());
            out.extend_from_slice(&e.hash);
            if let Some(release) = &e.protected {
                release.encode(&mut out);
            } else {
                // A distinct record magic is invalid in a credential release. Older
                // readers therefore refuse writes instead of losing identity.
                let at = out.len();
                out.resize(at + Release::size(), 0);
                out[at..at+8].copy_from_slice(b"VGITHUB1");
                out[at+8..at+16].copy_from_slice(&owner.to_le_bytes());
                out[at+16..at+24].copy_from_slice(&repo.to_le_bytes());
                out[at+24..at+56].copy_from_slice(&e.artifact);
            }
        }
    }
    out
}

fn restore_protection(m: &mut dyn Medium, entries: &mut [Entry], tagged: bool, size: u32, verdicts: &mut Vec<u8>) -> bool {
    let Some(meta) = entries.iter().find(|e| e.name == PROTECTION_ENTRY) else { return true; };
    let start = 8 + PROTECTION_MARKER.len() + PROTECTION_MAGIC.len();
    let sectors = meta.len.div_ceil(512);
    let mut data = Vec::new();
    if !tagged || meta.first < FIRST_DATA || meta.first.saturating_add(sectors) > size
        || (meta.len as usize) < start || (meta.len as usize) > start + ENTRIES * (PROTECTION_RECORD + 56) + 8 + verdict::MAX
        || !m.read(meta.first, sectors, &mut data) || data.len() < meta.len as usize { return false; }
    data.truncate(meta.len as usize);
    if super::sha256(&data) != meta.hash || &data[..4] != b"VGZ1"
        || word(&data, 4) as usize != PROTECTION_MARKER.len()
        || &data[8..start - 4] != PROTECTION_MARKER { return false; }
    let mut keys: &[u8] = &[];
    let magic = &data[start - 4..start];
    let records = if (magic == b"VPR2" || magic == b"VPR3") && data.len() >= start + 4 {
        let len = word(&data, start) as usize;
        if len > verdict::MAX || data.len() < start + 4 + len { return false; }
        let bytes = &data[start+4..start+4+len];
        if (magic == b"VPR2" || len != 0) && Verdicts::parse(bytes).is_none() { return false; }
        verdicts.extend_from_slice(bytes);
        let mut rest = &data[start+4+len..];
        if magic == b"VPR3" {
            let count = if rest.len() >= 4 { word(rest, 0) as usize } else { 0 };
            if count == 0 || count > ENTRIES || rest.len() < 4 + count * 56 { return false; }
            keys = &rest[4..4 + count * 56];
            rest = &rest[4 + count * 56..];
        }
        rest
    } else if &data[start - 4..start] == PROTECTION_MAGIC && data.len() > start {
        &data[start..]
    } else { return false };
    if records.len() % PROTECTION_RECORD != 0 { return false; }
    for record in records.chunks_exact(PROTECTION_RECORD) {
        let name = text(&record[..24]);
        let Some(e) = entries.iter_mut().find(|e| e.name == name && e.name != PROTECTION_ENTRY) else { return false; };
        if e.origin != Origin::Legacy || e.hash != record[24..56] { return false; }
        let payload = &record[56..];
        if &payload[..8] == b"VGITHUB1" {
            let owner = u64::from_le_bytes(payload[8..16].try_into().unwrap());
            let repo = u64::from_le_bytes(payload[16..24].try_into().unwrap());
            if owner == 0 || repo == 0 || payload[56..].iter().any(|&b| b != 0) { return false; }
            e.artifact.copy_from_slice(&payload[24..56]);
            e.origin = Origin::Github { owner, repo };
        } else {
            let Some(release) = Release::decode(payload) else { return false; };
            e.origin = Origin::from_release(&release);
            e.artifact = release.provenance.artifact;
            e.protected = Some(release);
        }
    }
    for row in keys.chunks_exact(56) {
        let name = text(&row[..24]);
        let Some(e) = entries.iter_mut().find(|e| e.name == name && matches!(e.origin, Origin::Github { .. })) else { return false; };
        if e.developer != [0; 32] || row[24..] == [0; 32] { return false; }
        e.developer.copy_from_slice(&row[24..]);
    }
    true
}

/// The support packages whose files every app may read (the Sentinel's
/// `path_rule_in`): the SDK a native build links against. The others
/// (native-tools, agent-zoey, os-inputs, violet-auth) are read by
/// themselves and the Agent only.
pub const SHARED_PACKAGES: &[&str] = &["violet-sdk"];

pub type SupportRow = (&'static str, &'static str, [u8;32], &'static [[u8;32]]);
fn image_support() -> &'static [SupportRow] {
    #[cfg(agent_support)] { crate::agent_support::ROWS }
    #[cfg(not(agent_support))] { &[] }
}

impl Store {
    /// The signed OS selects one immutable version while older slots retain theirs.
    #[inline(never)]
    fn selected_support<'a>(&'a self, row: &SupportRow) -> Option<&'a Entry> {
        self.entries.iter().find(|e| e.bundle && e.name == row.1 && e.hash == row.2 && !self.revoked(e))
            .or_else(|| self.entries.iter().find(|e| e.bundle && e.name == row.0
                && (e.hash == row.2 || row.3.contains(&e.hash)) && !self.revoked(e)))
    }
    /// Capabilities and API requirements follow the same image-selected entry
    /// as the canonical mount. An arbitrary similar package name grants no alias.
    pub fn entry_for_owner(&self, owner: &str) -> Option<&Entry> {
        self.entry_for_owner_with(owner, image_support())
    }
    /// Is /apps/`name` a package every app may read: one of `SHARED_PACKAGES`
    /// that this image pins, with the pinned version installed? An app of
    /// that name from anywhere else is not.
    pub fn shared_package(&self, name: &str) -> bool {
        SHARED_PACKAGES.contains(&name) && image_support().iter().find(|r| r.0 == name).is_some_and(|row| self.selected_support(row).is_some())
    }
    /// Is `owner` a support package of this image: one whose entry
    /// (`entry_for_owner`) is chosen by the image's pin of its hash, never
    /// by its name alone?
    pub fn pinned_support(&self, owner: &str) -> bool {
        image_support().iter().any(|r| r.0 == owner)
    }
    pub(crate) fn entry_for_owner_with(&self, owner: &str, rows: &[SupportRow]) -> Option<&Entry> {
        if let Some(row) = rows.iter().find(|r| r.0 == owner) {
            self.selected_support(row)
        } else {
            self.entries.iter().find(|e| e.name == owner && !e.package)
        }
    }
    pub fn trusted_auth_browser(&self) -> bool {
        let Some(pin) = option_env!("VIOLET_AUTH_BROWSER_SHA256").and_then(parse_hex32) else { return false };
        let entry = image_support().iter().find(|r| r.0 == "violet-auth")
            .and_then(|r| self.selected_support(r))
            .or_else(|| self.entries.iter().find(|e| e.bundle && e.name == "violet-auth"));
        entry.is_some_and(|e| e.hash == pin && !self.revoked(e))
    }
    #[inline(never)]
    fn digest_reply(entry: Option<&Entry>) -> String {
        let Some(entry) = entry else { return String::from("error bundle not installed") };
        let mut out = String::from("ok ");
        const HEX: &[u8] = b"0123456789abcdef";
        for b in entry.hash { out.push(HEX[(b >> 4) as usize] as char); out.push(HEX[(b & 15) as usize] as char); }
        out
    }
    pub fn bundle_digest(&self, name: &str) -> String {
        Self::digest_reply(self.entries.iter().find(|e| e.bundle && e.name == name && !self.revoked(e)))
    }
    pub fn support_package(&self, name: &str) -> String {
        if let Some(row) = image_support().iter().find(|r| r.0 == name) {
            Self::digest_reply(self.selected_support(row))
        } else if matches!(name,"violet-auth"|"agent-zoey"|"native-tools"|"os-inputs"|"violet-sdk") {
            self.bundle_digest(name)
        } else { String::from("error unknown support package") }
    }
    /// Mount aliases from the image's pins, never from a mutable user setting.
    #[inline(never)]
    pub fn mount_support(&self, fs: &mut Fs, m: &mut dyn Medium, rows: &[SupportRow]) {
        for row in rows {
            let Some(entry) = self.selected_support(row) else { unmount_bundle(fs,row.0); continue };
            if entry.name == row.0 { continue; }
            let alias_entry=alloc::format!("/apps/{}/{}",row.0,entry.entrypoint);
            if fs.bundle_file(&alias_entry).is_some_and(|b|b.first_sector==entry.first) { continue; }
            let mut head=Vec::new();
            if !m.read(entry.first,1,&mut head) { continue; }
            let Ok(header)=super::bundle::parse_header(&head) else { continue };
            if !header.chunked() || header.total_size != entry.len { continue; }
            let Some(end)=header.metadata_end() else { continue };
            if let Ok((bytes,meta))=read_bundle_meta(m,entry.first,end,Some(&entry.hash)) {
                mount_bundle(fs,row.0,entry.first,&meta,&bytes);
            }
        }
    }

    /// Verify before advancing. A failed write retains the stricter decision
    /// in RAM and a retry must actually persist it, even for the same bytes.
    pub fn accept_verdicts(&mut self, m: &mut dyn Medium, bytes: &[u8], signature: &[u8],
        verify: impl FnOnce(&[u8], &[u8]) -> bool) -> Result<(), &'static str> {
        let next = Verdicts::parse(bytes).ok_or("invalid verdicts")?;
        if !verify(bytes, signature) { return Err("invalid verdict signature"); }
        if Verdicts::parse(&self.verdicts).is_some_and(|old| !next.follows(old)) {
            return Err("verdict rollback");
        }
        if !self.verdicts_dirty && self.verdicts == bytes { return Ok(()) }
        self.verdicts = bytes.to_vec();
        self.verdicts_dirty = true;
        if !self.commit(m, self.entries.clone()) { return Err("cannot persist verdicts") }
        Ok(())
    }

    pub fn revoked(&self, e: &Entry) -> bool {
        let repo = match e.origin { Origin::Github { repo, .. } => Some(repo), _ => None };
        Verdicts::parse(&self.verdicts).is_some_and(|v| v.blocks(repo, &e.artifact) || v.blocks(repo, &e.hash))
    }

    /// Read the directory, have Storage judge it, and put every intact
    /// program into /apps.
    pub fn load(fs: &mut Fs, m: &mut dyn Medium) -> Store {
        let size = m.sectors();
        let mut store = Store::default();
        if size <= FIRST_DATA {
            log!("installed apps: no app extent");
            return store;
        }
        store.sectors = size;
        // (generation, copy, directory, tagged) of the copy to use.
        let mut best: Option<(u32, u32, Dir, bool)> = None;
        let mut refused: Option<(u32, u64)> = None;
        let mut record = None;
        for copy in 0..2 {
            let mut raw = Vec::new();
            if !m.read(copy * DIR_SECTORS, DIR_SECTORS, &mut raw) || raw.len() < 2048 {
                store.write_blocked = true;
                continue;
            }
            if raw.starts_with(b"VAPPS") && (!raw.starts_with(MAGIC) || !matches!(word(&raw, 16), 0 | SEALED)) {
                store.write_blocked = true;
                continue;
            }
            let Some(mut dir) = decode(&raw) else { continue };
            let table = match dir.table {
                Some((first, bytes)) => {
                    let mut t = Vec::new();
                    let sectors = bytes.div_ceil(512);
                    if bytes as usize != dir.entries.len() * 32 || first < FIRST_DATA || first.saturating_add(sectors) > size || !m.read(first, sectors, &mut t) || t.len() < bytes as usize {
                        store.write_blocked = true;
                        refused = Some((dir.generation, CHECK_BAD));
                        continue;
                    }
                    t.truncate(bytes as usize);
                    if !decode_hashes(&mut dir.entries, &t) {
                        store.write_blocked = true;
                        refused = Some((dir.generation, CHECK_BAD));
                        continue;
                    }
                    t
                }
                None => Vec::new(),
            };
            let d = digest(&dir.raw, &table);
            let Some((verdict, gen, on)) = m.check(dir.generation, &d, dir.tag.as_ref()) else {
                log!("installed apps: Storage could not check the directory; none loaded");
                store.write_blocked = true;
                return store;
            };
            record = Some((gen, on));
            match verdict {
                CHECK_OK | CHECK_NEWER | CHECK_FIRST => {
                    if best.as_ref().map_or(true, |b| dir.generation.wrapping_sub(b.0) as i32 > 0) {
                        best = Some((dir.generation, copy, dir, verdict == CHECK_OK));
                    }
                }
                v => refused = Some((dir.generation, v)),
            }
        }
        let Some((generation, copy, mut dir, tagged)) = best else {
            // Even if both copies were unreadable, an existing Storage
            // generation means this is not a fresh volume.
            if refused.is_some() || m.check(0, &[0; 32], None).is_none_or(|(_, _, present)| present) {
                store.write_blocked = true;
            }
            match (refused, record) {
                (Some((g, v)), Some((want, true))) => {
                    log!("installed apps: the directory was {} (generation {}, the record has {}); no app is loaded", if v == CHECK_STALE { "put back from an older state" } else { "changed outside VioletOS" }, g, want);
                    store.write_blocked = true;
                    store.generation = want;
                    store.copy = 1;
                }
                (Some((g, _)), _) => log!("installed apps: the directory (generation {}) does not verify; no app is loaded", g),
                _ => log!("installed apps: none yet ({} KiB free)", (store.sectors - FIRST_DATA) / 2),
            }
            return store;
        };
        store.generation = generation;
        store.copy = copy;
        if let Some((first, bytes)) = dir.table {
            store.table = (first, bytes.div_ceil(512));
        }
        if !restore_protection(m, &mut dir.entries, tagged, size, &mut store.verdicts) {
            log!("installed apps: protected release directory unavailable or incompatible; no apps loaded, writes refused");
            store.write_blocked = true;
            store.entries = dir.entries;
            return store;
        }
        // A damaged app or failed read must not turn a sealed name into a
        // fresh install over the owner's data. Only reserve authenticated extents.
        let reserved = if tagged { dir.entries.clone() } else { Vec::new() };
        let start = super::sys::now_ns();
        // What stays in the directory when it is sealed again: every entry
        // whose stored bytes were read whole and not superseded by /apps in
        // the boot image.
        let mut kept = Vec::new();
        let mut reclaimed = false;
        // Peek every entry's first sector: VBDL1 bundles are verified in 64
        // KiB streaming chunks and mounted from their metadata prefix without
        // loading multi-megabyte payloads into RAM, and packages come first.
        // Unpacking one takes a single block the size of every file in it
        // (Python's is 14 MB), which this heap (first fit, 36 MiB on AArch64)
        // still has in one piece only before the other programs are read in.
        // packages first, each group in the order read (two vectors instead of
        // sort/partition generics: core's sort is kilobytes of the Open Runtime).
        let (mut order, mut rest) = (Vec::new(), Vec::new());
        for e in dir.entries {
            if e.name == PROTECTION_ENTRY { continue; }
            let sectors = (e.len + 511) / 512;
            let mut head = Vec::new();
            if e.len == 0
                || e.first < FIRST_DATA
                || e.first.saturating_add(sectors) > store.sectors
                || !m.read(e.first, 1, &mut head)
            {
                log!("installed apps: cannot read {}", e.name);
                continue;
            }
            if is_package(&head) {
                order.push((e, head));
            } else {
                rest.push((e, head));
            }
        }
        order.extend(rest);
        for (e, head) in order {
            let sectors = (e.len + 511) / 512;
            if !is_package(&head) && fs.has_image_app(&e.name) {
                if matches!(e.origin, Origin::Github { .. }) {
                    // Keep the registered release and its guard authenticated
                    // even if an OTA image temporarily occupies its name. The
                    // image app keeps its distinct credential origin; neither
                    // a colliding installer nor an OTA can erase the guard.
                    let mut e = e;
                    kept.push(e.clone());
                    e.bundle = true;
                    store.entries.push(e);
                } else {
                    reclaimed = true;
                }
                continue;
            }
            if super::bundle::is_bundle(&head) {
                let mut e = e;
                let Ok(hdr) = super::bundle::parse_header(&head) else {
                    log!("installed apps: bundle {} has invalid header", e.name);
                    continue;
                };
                if hdr.total_size != e.len {
                    log!("installed apps: bundle {} length mismatch", e.name);
                    continue;
                }
                // A chunked bundle checks only its metadata hash at boot (chunks are checked
                // on first read); non-chunked large bundles verify in the background, and
                // smaller ones verify synchronously before mounting.
                let chunked = tagged && hdr.chunked();
                if !chunked && tagged && e.len > EAGER_BUNDLE {
                    kept.push(e.clone());
                    e.bundle = true;
                    log!("installed apps: bundle {} ({} KiB) is checked in the background before it is mounted", e.name, e.len / 1024);
                    store.pending.push(PendingBundle { name: e.name.clone(), done: 0, sha: super::bundle::Sha256::new(), asked: None });
                    store.entries.push(e);
                    continue;
                }
                if !chunked {
                    let Some((got_hash, got_crc)) = hash_extent(m, e.first, e.len) else {
                        log!("installed apps: cannot verify bundle {}", e.name);
                        continue;
                    };
                    if tagged {
                        if got_hash != e.hash {
                            log_refused(&e.name);
                            continue;
                        }
                    } else {
                        if got_crc != e.crc {
                            log_damaged(&e.name);
                            continue;
                        }
                        e.hash = got_hash;
                    }
                }
                let Some(meta_end) = hdr.metadata_end() else { continue };
                let (meta_bytes, meta) = match read_bundle_meta(m, e.first, meta_end, chunked.then_some(&e.hash)) {
                    Ok(v) => v,
                    Err("refused") => {
                        log_refused(&e.name);
                        continue;
                    }
                    Err(why) => {
                        log_bundle_err(&e.name, why);
                        continue;
                    }
                };
                kept.push(e.clone());
                e.bundle = true;
                e.entrypoint = meta.entrypoint.clone();
                e.manifest = meta.manifest.clone();
                mount_bundle(fs, &e.name, e.first, &meta, &meta_bytes);
                log!("installed apps: bundle {} ({} files, entry {}{})", e.name, meta.files.len(), meta.entrypoint, if chunked { ", checked by chunk" } else { "" });
                store.entries.push(e);
                continue;
            }
            // Reserve old app extents so Settings can remove them or a bundle
            // can replace them. Never mount a legacy executable or inflate it.
            if !is_package(&head) {
                let mut e = e;
                if !tagged {
                    let Some((digest, crc)) = hash_extent(m, e.first, e.len) else { continue };
                    if crc != e.crc { continue; }
                    e.hash = digest;
                }
                kept.push(e.clone());
                log!("installed apps: {} needs reinstall as a bundle", e.name);
                store.entries.push(e);
                continue;
            }
            // System packages (e.g. the Python runtime) are not apps.
            let mut data = Vec::new();
            if data.try_reserve_exact(sectors as usize * 512).is_err() {
                log!("installed apps: not enough memory to read {}", e.name);
                continue;
            }
            if !m.read(e.first, sectors, &mut data) {
                log!("installed apps: cannot read {}", e.name);
                continue;
            }
            data.truncate(e.len as usize);
            let mut e = e;
            if tagged {
                if super::sha256(&data) != e.hash {
                    log_refused(&e.name);
                    continue;
                }
            } else {
                if crc32(&data) != e.crc {
                    log_damaged(&e.name);
                    continue;
                }
                e.hash = super::sha256(&data);
            }
            kept.push(e.clone());
            // Compared with its directory entry just above: the gzip CRC-32 is not read again.
            match unpack(fs, &data, false) {
                Ok(n) => log!("installed apps: package {} ({} files)", e.name, n),
                Err(why) => {
                    log!("installed apps: package {}: {}", e.name, why);
                    continue;
                }
            }
            e.package = true;
            store.entries.push(e);
        }
        for mut e in reserved {
            if fs.has_image_app(&e.name) && !matches!(e.origin, Origin::Github { .. }) { continue; }
            if !kept.iter().any(|known| known.name == e.name) { kept.push(e.clone()); }
            if !store.entries.iter().any(|known| known.name == e.name) {
                e.package = e.name == PROTECTION_ENTRY;
                e.bundle = e.protected.is_some();
                store.entries.push(e);
            }
        }
        if (!tagged || reclaimed) && !store.write_blocked {
            // Either an earlier untagged build or an entry superseded by an
            // OTA system image: re-seal now with only `kept` entries.
            let mut loaded = store.entries.clone();
            if store.commit(m, kept) {
                loaded.retain(|e| e.name != PROTECTION_ENTRY);
                if let Some(meta) = store.entries.iter().find(|e| e.name == PROTECTION_ENTRY) { loaded.push(meta.clone()); }
                log!("installed apps: directory sealed (generation {})", store.generation);
            } else {
                log!("installed apps: could not seal the directory (generation {})", generation);
            }
            store.entries = loaded;
        }
        store.mount_support(fs,m,image_support());
        store.titles(fs, None);
        if tagged && !reclaimed {
            log!("installed apps: directory generation {} checked", generation);
        }
        log!("installed apps: {} loaded in {} ms", store.entries.len(), (super::sys::now_ns() - start) / 1_000_000);
        store
    }

    /// Keep /apps/.home's titles for installed apps in step with the directory.
    // System support bundles are launched by the OS, never as Home apps.
    // Include versions retained for rollback, even when absent from this image.
    fn support_bundle_name(name: &str) -> bool {
        matches!(name, "violet-auth" | "agent-zoey" | "native-tools" | "violet-sdk" | "os-inputs")
            || matches!(name.as_bytes(), [b'v', b'a', b'u', ..] | [b'v', b'v', b'o', ..]
                | [b'v', b'n', b't', ..] | [b'v', b's', b'k', ..] | [b'v', b'o', b's', ..])
                && name.len() == 12 && name.bytes().skip(3).all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    fn titles(&self, fs: &mut Fs, dropped: Option<&str>) {
        let old = fs.contents(TITLES).map(|d| String::from_utf8_lossy(d).into_owned()).unwrap_or_default();
        let mut text = String::new();
        let is_listed = |name: &str| self.entries.iter().any(|e| e.name == name);
        let push_from = |src: &str, buf: &mut String, dedup: bool| {
            for l in src.lines() {
                let name = l.split('\t').next().unwrap_or("");
                if !name.is_empty()
                    && !Self::support_bundle_name(name)
                    && !is_listed(name)
                    && Some(name) != dropped
                    && (!dedup || !buf.lines().any(|existing| existing.split('\t').next() == Some(name)))
                {
                    if !buf.is_empty() {
                        buf.push('\n');
                    }
                    buf.push_str(l);
                }
            }
        };
        push_from(&old, &mut text, false);
        if let Some(img) = fs.image_contents(TITLES).and_then(|d| core::str::from_utf8(d).ok()) {
            push_from(img, &mut text, true);
        }
        for e in self.entries.iter().filter(|e| e.bundle && !e.package && !Self::support_bundle_name(&e.name)) {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&e.name);
            text.push('\t');
            text.push_str(if e.title.is_empty() { &e.name } else { &e.title });
        }
        text.push('\n');
        if let Some(f) = fs.writable(TITLES, true, true, 0) {
            *f = text.into_bytes();
        }
    }

    /// Plan all metadata before any writes. A dry run supplies just the new
    /// app's extent, without cloning manifests or discarding the old version.
    /// A protected release is still checked and planned in full at commit.
    fn plan_directory(&self, entries: &[Entry], staged: Option<(&str, u32, u32)>) -> Result<DirectoryPlan, InstallError> {
        let generation = self.generation.checked_add(1).ok_or(InstallError::Unavailable("app directory generation exhausted"))?;
        let mut next: Vec<_> = entries.iter()
            .filter(|e| e.name != PROTECTION_ENTRY && staged.is_none_or(|(name, _, _)| e.name != name))
            .map(|e| (e.first, e.len.div_ceil(512))).collect();
        if let Some((_, first, sectors)) = staged { next.push((first, sectors)); }
        let has_protected = !self.verdicts.is_empty() || entries.iter().any(|e| matches!(e.origin, Origin::Github { .. }));
        let count = next.len() + usize::from(has_protected);
        if count > ENTRIES { return Err(InstallError::Slots); }
        next.push(self.table);
        let protection = if has_protected {
            let data = protection_data(entries, &self.verdicts);
            let sectors = (data.len() as u32).div_ceil(512);
            let first = self.place(&next, sectors, "protected release metadata")?;
            next.push((first, sectors));
            Some((first, data))
        } else {
            None
        };
        let sectors = ((count * 32) as u32).div_ceil(512).max(1);
        let first = self.place(&next, sectors, "directory hash table")?;
        Ok(DirectoryPlan { generation, protection, table: (first, sectors) })
    }

    /// Write `entries` as the next directory: its hash table into free
    /// sectors, then the directory, tagged by Storage, over the older copy,
    /// flushed, and Storage told (the record moves up to it).
    fn commit(&mut self, m: &mut dyn Medium, mut entries: Vec<Entry>) -> bool {
        if self.write_blocked { return false; }
        entries.retain(|entry| entry.name != PROTECTION_ENTRY);
        let Ok(plan) = self.plan_directory(&entries, None) else { return false };
        let generation = plan.generation;
        let target = 1 - self.copy;
        if let Some((first, data)) = plan.protection {
            if !m.write(first, &data) || !m.flush() { return false; }
            entries.push(Entry { name: PROTECTION_ENTRY.into(), title: "Protected release records".into(),
                first, len: data.len() as u32, crc: crc32(&data), hash: super::sha256(&data), package: true, ..Entry::default() });
        }
        let table = hashes(&entries);
        let (first, sectors) = plan.table;
        let mut raw = encode(generation, &entries, (first, table.len() as u32));
        let d = digest(&raw, &table);
        let Some(tag) = m.seal(generation, &d) else { return false };
        finish(&mut raw, &tag);
        if !m.write(first, &table) || !m.flush() || !m.write(target * DIR_SECTORS, &raw) || !m.flush() {
            return false;
        }
        let _ = m.check(generation, &d, Some(&tag));
        self.generation = generation;
        self.copy = target;
        self.table = (first, sectors);
        self.entries = entries;
        self.verdicts_dirty = false;
        true
    }

    /// First fit outside both the live directory and all proposed runs.
    /// On failure, distinguish fragmentation from an aggregate shortfall.
    fn place(&self, other: &[(u32, u32)], sectors: u32, part: &'static str) -> Result<u32, InstallError> {
        if self.write_blocked { return Err(InstallError::Unavailable("app directory unavailable")); }
        let mut used: Vec<_> = self.entries.iter().map(|e| (e.first, e.first + e.len.div_ceil(512))).collect();
        used.extend(other.iter().filter(|r| r.1 != 0).map(|r| (r.0, r.0 + r.1)));
        // A USB bundle spans multiple requests. Its data must remain reserved
        // while an app or a new directory is committed between chunks.
        if let Some(upload) = &self.upload {
            used.push((upload.first, upload.first + upload.total_len.div_ceil(512)));
        }
        // The app that was deleted last keeps its place as long as there is another.
        if let Some(e) = &self.kept {
            let mut reserved = used.clone();
            reserved.push((e.first, e.first + e.len.div_ceil(512)));
            if let Ok(first) = self.free_run(reserved, sectors, part) { return Ok(first); }
        }
        self.free_run(used, sectors, part)
    }

    fn free_run(&self, mut used: Vec<(u32, u32)>, sectors: u32, part: &'static str) -> Result<u32, InstallError> {
        super::sort::small(&mut used);
        let (mut at, mut largest, mut free) = (FIRST_DATA, 0, 0);
        for (a, b) in used.into_iter().chain(core::iter::once((self.sectors, self.sectors))) {
            let gap = a.min(self.sectors).saturating_sub(at);
            if gap >= sectors { return Ok(at); }
            free += gap;
            largest = largest.max(gap);
            at = at.max(b);
        }
        Err(InstallError::Space { part, needed: sectors, largest, free })
    }

    /// Check an ordinary Preview upload without changing a pending transfer,
    /// the mounted app or the disk. This is advice, never a reservation.
    pub fn preflight_bundle(&self, fs: &Fs, name: &str, total_len: u32) -> Result<(), InstallError> {
        self.check_slot(fs, name).map_err(|why| {
            if self.write_blocked || self.sectors == 0 { InstallError::Unavailable(why) }
            else { InstallError::Invalid(why) }
        })?;
        if self.upload.is_some() { return Err(InstallError::Busy); }
        self.check_preview_target(name)?;
        self.plan_bundle(name, total_len).map(|_| ())
    }

    fn check_preview_target(&self, name: &str) -> Result<(), InstallError> {
        if let Some(old) = self.entries.iter().find(|e| e.name == name) {
            if old.protected.is_some() { return Err(InstallError::Protected); }
            old.origin.check_update(Origin::Local).map_err(InstallError::Invalid)?;
        }
        Ok(())
    }

    fn plan_bundle(&self, name: &str, total_len: u32) -> Result<u32, InstallError> {
        if total_len < super::bundle::HEADER_SIZE as u32 || total_len > super::bundle::MAX_BUNDLE {
            return Err(InstallError::Invalid("invalid bundle length"));
        }
        let existing = self.entries.iter().find(|e| e.name == name);
        if existing.is_some_and(|e| e.package) { return Err(InstallError::Invalid("cannot replace package")); }
        if existing.is_none() && self.entries.len() >= ENTRIES { return Err(InstallError::Slots); }
        let sectors = total_len.div_ceil(512);
        let first = self.place(&[self.table], sectors, "bundle")?;
        self.plan_directory(&self.entries, Some((name, first, sectors)))?;
        Ok(first)
    }

    /// Before app `name` is removed: it may come back (`bring_back`) until
    /// `let_go`. The number of the directory that will be the first without
    /// it; None: it cannot come back (a package, whose files stay unpacked;
    /// an app with credentials, whose data has to be erased first; none).
    pub fn keep(&mut self, name: &str) -> Option<u32> {
        self.kept = self.entries.iter().find(|e| e.name == name && !e.package && e.protected.is_none() && name != PROTECTION_ENTRY).cloned();
        self.kept.as_ref().and_then(|_| self.generation.checked_add(1))
    }
    /// The app that might have come back does not: its place is free.
    pub fn let_go(&mut self) {
        self.kept = None;
    }
    /// Did app `name` go, with directory `generation` as the first without
    /// it? False: the power went before that directory was written, or the
    /// app is there again. None: no directory could be read, so nobody knows.
    pub fn went(&self, name: &str, generation: u32) -> Option<bool> {
        (!self.write_blocked && self.table.0 != 0).then(|| self.generation >= generation && !self.has(name))
    }
    pub fn has(&self, name: &str) -> bool {
        self.entries.iter().any(|e| e.name == name)
    }

    /// Put the app `keep` and `remove` took away back, as it was: its bytes
    /// are read and checked before the directory names it again, since its
    /// place may have been needed.
    #[inline(never)]
    pub fn bring_back(&mut self, fs: &mut Fs, m: &mut dyn Medium, name: &str) -> Result<(), &'static str> {
        const GONE: &str = "it cannot be taken back any more";
        let entry = self.kept.as_ref().filter(|e| e.name == name).cloned().ok_or(GONE)?;
        if self.write_blocked { return Err("app directory unavailable or incompatible; retry after restart"); }
        if self.has(name) || fs.has_image_app(name) || fs.stat(&app_path(name)).is_some() || self.upload.as_ref().is_some_and(|u| u.name == name) {
            return Err("name already in use");
        }
        if self.entries.len() >= ENTRIES {
            return Err("too many installed apps");
        }
        let kept_end = entry.first + entry.len.div_ceil(512);
        let overlaps = |a: u32, sectors: u32| sectors != 0 && entry.first < a + sectors && a < kept_end;
        if overlaps(self.table.0, self.table.1)
            || self.entries.iter().any(|e| overlaps(e.first, e.len.div_ceil(512)))
            || self.upload.as_ref().is_some_and(|u| overlaps(u.first, u.total_len.div_ceil(512)))
        {
            self.kept = None;
            return Err(GONE);
        }
        let back = if entry.bundle {
            let mut head = Vec::new();
            if !m.read(entry.first, 1, &mut head) { return Err(GONE); }
            let header = super::bundle::parse_header(&head).ok().filter(|h| h.total_size == entry.len).ok_or(GONE)?;
            // (a chunked one is held to its metadata's hash, and its chunks as they are read)
            if !header.chunked() && hash_extent(m, entry.first, entry.len).map(|h| h.0) != Some(entry.hash) {
                return Err(GONE);
            }
            let end = header.metadata_end().ok_or(GONE)?;
            let (bytes, meta) = read_bundle_meta(m, entry.first, end, header.chunked().then_some(&entry.hash)).map_err(|_| GONE)?;
            Some((meta, bytes))
        } else {
            // One of before the bundles is in the list to be removed, and nothing of it is run or read into memory (`load`).
            if hash_extent(m, entry.first, entry.len).map(|h| h.0) != Some(entry.hash) { return Err(GONE); }
            None
        };
        let whole = hash_extent(m, entry.first, entry.len).ok_or(GONE)?.0;
        self.upsert_entry(m, entry.clone(), whole)?;
        self.kept = None;
        if let Some((meta, bytes)) = back {
            mount_bundle(fs, name, entry.first, &meta, &bytes);
        }
        self.mount_support(fs,m,image_support());
        self.titles(fs, None);
        Ok(())
    }

    /// Commit the agent's staged program, then publish it at /apps/NAME. The
    /// flag is set when a package replacing an installed one is stored but its
    /// files come only after a restart: the heap could not hold it unpacked
    /// next to the package it replaces, whose files stay until then.
    pub fn install(&mut self, fs: &mut Fs, m: &mut dyn Medium, name: &str, title: &str, time: u32) -> Result<(usize, bool), &'static str> {
        self.check_target(fs, name)?;
        // Taken from the staged file, not copied: a package is megabytes, and
        // unpacking it needs most of the heap that is left (the agent removes the file).
        let mut data = fs.writable(STAGED, false, false, time).map(core::mem::take).ok_or("no staged program")?;
        self.commit_program(fs, m, name, title, time, &mut data, None)
    }

    /// Persist a bundle or system package directly from a staged byte buffer
    /// into the app store on `userdata` and mount it at `/apps/<name>`.
    pub fn install_bytes(
        &mut self,
        fs: &mut Fs,
        m: &mut dyn Medium,
        name: &str,
        title: &str,
        time: u32,
        data: &mut Vec<u8>,
    ) -> Result<(usize, bool), &'static str> {
        self.check_target(fs, name)?;
        self.commit_program(fs, m, name, title, time, data, None)
    }

    #[inline(never)]
    fn check_slot(&self, fs: &Fs, name: &str) -> Result<(), &'static str> {
        if self.write_blocked { return Err("app directory unavailable or incompatible; retry after restart"); }
        if self.sectors == 0 {
            return Err("no app storage");
        }
        if !valid_name(name) || name.len() > NEW_NAME {
            return Err("bad name");
        }
        if fs.has_image_app(name) {
            return Err("name already in use");
        }
        Ok(())
    }

    fn check_target(&self, fs: &Fs, name: &str) -> Result<(), &'static str> {
        self.check_slot(fs, name)?;
        if self.upload.as_ref().is_some_and(|upload| upload.name == name) {
            return Err("bundle transfer in progress");
        }
        let path = app_path(name);
        let existing = self.entries.iter().position(|e| e.name == name);
        let replacing_bundle = existing.is_some_and(|i| self.entries[i].bundle);
        if !replacing_bundle && fs.stat(&path).is_some_and(|stat| stat.mode & super::fs::S_IFMT != super::fs::S_IFREG) {
            return Err("app path is not a file");
        }
        Ok(())
    }

    #[inline(never)]
    fn commit_staged_app(
        &mut self,
        fs: &mut Fs,
        m: &mut dyn Medium,
        name: &str,
        title: &str,
        digest: &str,
        tmp: &str,
        time: u32,
        allow_replace: bool,
    ) -> Result<bool, &'static str> {
        self.check_target(fs, name)?;
        let hash = parse_hex32(digest).ok_or("bad download digest")?;
        let existing_bundle = match self.entries.iter().find(|e| e.name == name) {
            Some(entry) if entry.package => return Err("cannot replace package"),
            Some(entry)
                if entry.origin == Origin::Local
                    && entry.bundle
                    && entry.hash == hash
                    && bundle_intact_on_disk(m, entry.first, entry.len, hash) =>
            {
                return Ok(false);
            }
            Some(entry) if entry.origin == Origin::Local && entry.bundle => Some((entry.first, entry.len, entry.hash)),
            Some(_) if !allow_replace => return Err("remove existing version first"),
            Some(_) => None,
            None if fs.stat(&app_path(name)).is_some() => return Err("name already in use"),
            None => None,
        };
        // The download, in the /tmp of the app that asks (`tmp`, its folder).
        let mut path = String::from(tmp);
        path.push_str("/get-");
        path.push_str(digest);
        let Some(data) = fs.contents(&path) else {
            return Err(if existing_bundle.is_some() && !allow_replace {
                "remove existing version first"
            } else {
                "download missing"
            });
        };
        let limit = if super::bundle::is_bundle(data) { super::bundle::MAX_BUNDLE as usize } else { MAX_PROGRAM };
        if data.is_empty() || data.len() > limit || is_package(data) {
            return Err("expected an app program or bundle");
        }
        if super::sha256(data) != hash {
            return Err("download changed");
        }
        if let Some((entry_first, entry_len, entry_hash)) = existing_bundle {
            if entry_len as usize == data.len()
                && entry_hash == sealed_hash(data, hash)
                && bundle_intact_on_disk(m, entry_first, entry_len, hash)
            {
                return Ok(false);
            }
            if !allow_replace {
                return Err("remove existing version first");
            }
        }
        // Hand the staged allocation to the installer. A failed commit returns
        // the same bytes to staging so the caller can retry a storage failure.
        let mut data = core::mem::take(fs.writable(&path, false, false, time).ok_or("download missing")?);
        let result = self.commit_program(fs, m, name, title, time, &mut data, Some(hash));
        if result.is_err() {
            if let Some(stage) = fs.writable(&path, false, false, time) {
                *stage = data;
            }
        }
        result.map(|_| true)
    }

    /// Installers can add ordinary apps. They cannot replace a program, unpack a
    /// runtime package or touch a transfer in progress in the Agent's staging file.
    /// Returns true for a new installation and false for an identical retry.
    pub fn add_app(&mut self, fs: &mut Fs, m: &mut dyn Medium, name: &str, title: &str, digest: &str, tmp: &str, time: u32) -> Result<bool, &'static str> {
        self.commit_staged_app(fs, m, name, title, digest, tmp, time, false)
    }

    /// Trusted Store/system path: install or replace an existing non-built-in
    /// app in place while leaving its `/data` state untouched.
    pub fn update_app(&mut self, fs: &mut Fs, m: &mut dyn Medium, name: &str, title: &str, digest: &str, tmp: &str, time: u32) -> Result<bool, &'static str> {
        self.commit_staged_app(fs, m, name, title, digest, tmp, time, true)
    }

    fn commit_program(&mut self, fs: &mut Fs, m: &mut dyn Medium, name: &str, title: &str, time: u32, data: &mut Vec<u8>, verified_hash: Option<[u8; 32]>) -> Result<(usize, bool), &'static str> {
        if self.entries.iter().any(|e| e.name == name && e.protected.is_some()) {
            return Err("protected update requires approval");
        }
        let path = app_path(name);
        let existing = self.entries.iter().position(|e| e.name == name);
        let replacing_bundle = existing.is_some_and(|i| self.entries[i].bundle);
        let bundle = super::bundle::is_bundle(data);
        let max_size = if bundle { super::bundle::MAX_BUNDLE as usize } else { MAX_PROGRAM };
        if data.is_empty() || data.len() > max_size {
            return Err("program too large or empty");
        }
        if existing.is_none() && self.entries.len() >= ENTRIES {
            return Err("too many installed apps");
        }
        let sectors = ((data.len() + 511) / 512) as u32;
        // The previous directory still references the old program and table until commit.
        let first = self.place(&[self.table], sectors, "program").map_err(|_| "no room to stage the program")?;
        let package = !bundle && is_package(data);
        if package && Verdicts::parse(&self.verdicts).is_some_and(|v| v.blocks(None, &super::sha256(data))) {
            return Err("release revoked");
        }
        let replaces_package = existing.is_some_and(|i| self.entries[i].package);
        if existing.is_some() && replaces_package != package { return Err("cannot change package type"); }
        let mut after_restart = false;
        let bundle_meta = if bundle {
            let meta = super::bundle::parse_metadata(data)?;
            if meta.header.total_size as usize != data.len() {
                return Err("bundle length mismatch");
            }
            Some(meta)
        } else {
            None
        };
        let (manifest, entrypoint) = if let Some(meta) = &bundle_meta {
            let file = meta.files.iter().find(|f| f.path == meta.entrypoint).ok_or("missing entrypoint")?;
            if !Self::support_bundle_name(name) {
                let head = data.get(file.offset as usize..).and_then(|b| b.get(..file.len.min(65536) as usize))
                    .ok_or("bad executable bounds")?;
                self.check_program(fs, meta, head)?;
            }
            (meta.manifest.clone(), meta.entrypoint.clone())
        } else if package {
            // Unpacked first: a package that does not unpack is never stored. One
            // that replaces a package but finds no room to unpack is stored if its
            // gzip is whole; the restart unpacks it into a fresh heap.
            // With no hash checked before, the gzip CRC-32 is all that is compared with these bytes.
            match unpack(fs, data, verified_hash.is_none()) {
                Ok(_) => {}
                Err(NO_MEMORY) if replaces_package && package_whole(data) => after_restart = true,
                Err(why) => return Err(why),
            }
            (String::new(), String::new())
        } else {
            return Err("app bundle required");
        };
        if !m.write(first, data) || !m.flush() {
            return Err("write failed");
        }
        let title = clean_title(title);
        let (bytes, crc) = (data.len(), crc32(data));
        let whole = verified_hash.unwrap_or_else(|| super::sha256(data));
        let seal_end = bundle_meta.as_ref().and_then(|m| m.header.metadata_end()).unwrap_or(0) as usize;
        let hash = match bundle_meta.as_ref().filter(|m| m.header.chunked()) {
            Some(_) if data.len() >= seal_end => super::sha256(&data[..seal_end]),
            _ => whole,
        };
        let entry = Entry { name: String::from(name), title, first, len: bytes as u32, crc, time, hash, package, bundle, entrypoint, manifest, protected: None, origin: Origin::Local, artifact: whole, developer: [0; 32] };
        self.upsert_entry(m, entry, whole)?;
        self.drop_pending(name);
        if let Some(meta) = bundle_meta {
            let _ = fs.unlink(&path, false);
            mount_bundle(fs, name, first, &meta, data.get(..seal_end).unwrap_or(&[]));
        } else if replacing_bundle {
            unmount_bundle(fs, name);
        }
        self.mount_support(fs,m,image_support());
        self.titles(fs, None);
        Ok((bytes, after_restart))
    }

    /// Stream-install a large VBDL1 bundle directly into the app extent in
    /// bounded chunks (never holding the entire bundle in RAM).
    #[cfg(any(test, not(target_os = "none")))]
    pub fn install_bundle_stream<F>(
        &mut self,
        fs: &mut Fs,
        m: &mut dyn Medium,
        name: &str,
        title: &str,
        time: u32,
        total_len: u32,
        mut next_chunk: F,
    ) -> Result<usize, &'static str>
    where
        F: FnMut(&mut [u8]) -> Result<usize, &'static str>,
    {
        self.check_slot(fs, name)?;
        let first = self.plan_bundle(name, total_len).map_err(|e| e.reason())?;

        let chunk_bytes = (WINDOW_SECTORS as usize) * 512;
        let mut buf = alloc::vec![0u8; chunk_bytes];
        let mut written: u32 = 0;
        let mut sha = super::bundle::Sha256::new();
        let mut crc = !0u32;
        let mut meta_prefix = Vec::new();
        let mut meta_end: Option<usize> = None;

        while written < total_len {
            let want = ((total_len - written) as usize).min(chunk_bytes);
            let mut got = 0usize;
            while got < want {
                let n = next_chunk(&mut buf[got..want])?;
                if n == 0 {
                    return Err("bundle stream truncated");
                }
                got += n;
            }
            let slice = &buf[..got];
            if meta_end.is_none() {
                let hdr = super::bundle::parse_header(slice)?;
                if hdr.total_size != total_len {
                    return Err("bundle length mismatch");
                }
                meta_end = Some(hdr.metadata_end().ok_or("bundle metadata overflow")? as usize);
            }
            if let Some(end) = meta_end {
                if meta_prefix.len() < end {
                    let take = (end - meta_prefix.len()).min(slice.len());
                    meta_prefix.extend_from_slice(&slice[..take]);
                }
            }
            sha.update(slice);
            crc = crc32_update(crc, slice);
            let sec = first + (written / 512);
            if !m.write(sec, slice) {
                return Err("write failed");
            }
            written += got as u32;
        }
        if !m.flush() {
            return Err("write failed");
        }
        self.finish_bundle_install(fs, m, name, clean_title(title), first, total_len, !crc, time, sha.clone().finish(), &meta_prefix, None, Origin::Local, sha.finish(), [0; 32])?;
        Ok(total_len as usize)
    }

    /// Incremental streaming install of a VBDL1 bundle (e.g. 64 KiB blocks from
    /// USB `bundle-push` or Store `.bundle-chunk`). Call with `offset == 0` for the
    /// first chunk, sequential 512-byte-aligned offsets for subsequent chunks, and
    /// `data.is_empty()` with `offset == total_len` to verify, seal, commit, and mount.
    /// Returns `Ok(true)` on final commit, `Ok(false)` on intermediate chunks.
    pub fn push_bundle_chunk(
        &mut self,
        fs: &mut Fs,
        m: &mut dyn Medium,
        name: &str,
        title: &str,
        offset: u32,
        data: &[u8],
        time: u32,
    ) -> Result<bool, &'static str> {
        self.push_bundle_chunk_inner(fs, m, name, title, offset, data, time, None, BundleSource::Local)
    }

    /// Finish an active chunked bundle upload after verifying its full-payload SHA-256.
    pub fn push_bundle_finish_verified(
        &mut self,
        fs: &mut Fs,
        m: &mut dyn Medium,
        name: &str,
        total_len: u32,
        expected_sha256: [u8; 32],
        time: u32,
    ) -> Result<(), &'static str> {
        self.push_bundle_chunk_inner(fs, m, name, name, total_len, &[], time, Some(expected_sha256), BundleSource::Local)
            .map(|_| ())
    }

    /// Verify the complete staged native bundle and canonical executable before
    /// presenting the protected-release prompt. The uploader's claimed program
    /// digest is never trusted. The caller supplies only audited provenance.
    pub fn prepare_release(&self, fs: &Fs, m: &mut dyn Medium, name: &str, total_len: u32,
                           provenance: Provenance, developer: [u8; 32]) -> Result<PreparedRelease, &'static str> {
        if self.write_blocked { return Err("app directory unavailable or incompatible; retry after restart"); }
        let u = self.upload.as_ref().ok_or("no active bundle upload")?;
        if u.preview || !provenance.valid() || u.name != name || u.written != u.total_len
            || total_len != u.total_len || u.sha.clone().finish() != provenance.artifact {
            return Err("protected release download changed");
        }
        let meta = super::bundle::parse_metadata(&u.meta_prefix)?;
        self.check_manifest(fs, &meta.manifest)?;
        if !meta.header.chunked() { return Err("protected release requires chunk integrity"); }
        let executable = meta.files.iter().find(|file| file.path == meta.entrypoint)
            .filter(|file| file.flags == super::bundle::FLAG_EXEC && file.offset % 512 == 0 && file.len != 0)
            .ok_or("protected release requires a native executable")?;
        if !m.flush() { return Err("write failed"); }
        if hash_extent(m, u.first, total_len).map(|(digest, _)| digest) != Some(provenance.artifact) {
            return Err("protected release readback mismatch");
        }
        let start = u.first.checked_add(executable.offset / 512).ok_or("invalid executable")?;
        #[cfg(target_os = "none")]
        {
            // Use the native loader's header validator before approving an
            // update. Its credential identity must be the actual file digest,
            // so protected releases require a static ELF entrypoint.
            let mut head = Vec::new();
            let count = executable.len.div_ceil(512).min(WINDOW_SECTORS);
            if !m.read(start, count, &mut head) { return Err("cannot read executable headers"); }
            head.truncate(executable.len as usize);
            let plan = super::procmgr::elf::plan_head(&head, u64::from(executable.len))?;
            if plan.interp { return Err("protected release requires a static executable"); }
        }
        let (digest, _) = hash_extent(m, start, executable.len).ok_or("cannot measure executable")?;
        let predecessor = match self.entries.iter().find(|e| e.name == name) {
            Some(entry) => {
                install_review::check_developer(entry.developer, developer)?;
                Some(entry.protected.clone().ok_or("existing install lacks protected provenance")?)
            }
            None => None,
        };
        let next = match &predecessor {
            Some(previous) => previous.successor(provenance, digest),
            None => Release::initial(provenance, digest),
        }.ok_or("protected release did not advance")?;
        Ok(PreparedRelease { name: name.into(), generation: self.generation, first: u.first,
                             total_len, predecessor, next, developer, additions: self.additions(name, &meta.manifest) })
    }

    /// Called only by the trusted-provenance installer after the bound user
    /// approval. Check that neither the staged bytes nor the installed release
    /// changed while the prompt was open. All state is committed together.
    pub fn commit_release(&mut self, fs: &mut Fs, m: &mut dyn Medium,
                          prepared: PreparedRelease, time: u32) -> Result<(), &'static str> {
        let current = self.prepare_release(fs, m, &prepared.name, prepared.total_len, prepared.next.provenance.clone(), prepared.developer)?;
        if current != prepared { return Err("protected release changed"); }
        let u = self.upload.take().ok_or("no active bundle upload")?;
        self.finish_bundle_install(fs, m, &u.name, u.title, u.first, u.total_len,
            !u.crc, time, u.sha.finish(), &u.meta_prefix, Some(prepared.next.clone()), Origin::from_release(&prepared.next), prepared.next.provenance.artifact,
            prepared.developer)
    }

    pub fn permits_credential(&self, owner: &str, executable: &[u8; 32], slot: &str) -> bool {
        !self.write_blocked && self.entries.iter().find(|e| e.name == owner).and_then(|e| e.protected.as_ref())
            .is_none_or(|release| &release.executable == executable && release.provenance.slots.iter().any(|s| s == slot))
    }

    pub fn previous_credential(&self, owner: &str, executable: &[u8; 32], slot: &str) -> Option<[u8; 32]> {
        if self.write_blocked { return None; }
        let release = self.entries.iter().find(|e| e.name == owner && e.bundle)?.protected.as_ref()?;
        release.previous(executable, slot)
    }

    /// Persist acknowledgement under the same authenticated directory tag. An
    /// interrupted write leaves the old pending bit and permits a safe retry.
    pub fn acknowledge_credential(&mut self, m: &mut dyn Medium, owner: &str,
                                  executable: &[u8; 32], slot: &str) -> bool {
        if self.write_blocked { return false; }
        let mut entries = self.entries.clone();
        let Some(release) = entries.iter_mut().find(|e| e.name == owner && e.bundle).and_then(|e| e.protected.as_mut()) else { return false; };
        if release.previous(executable, slot).is_none() {
            return release.acknowledge(executable, slot); // already acknowledged
        }
        if !release.acknowledge(executable, slot) { return false; }
        self.commit(m, entries)
    }

    /// Discard an aborted chunked bundle upload.
    pub fn abort_bundle_upload(&mut self, name: &str) {
        if self.upload.as_ref().is_some_and(|u| !u.preview && u.name == name) {
            self.upload = None;
        }
    }

    pub fn abort_preview_upload(&mut self) {
        if self.upload.as_ref().is_some_and(|u| u.preview) {
            self.upload = None;
        }
    }

    /// Only the shared-memory installer owns a Preview upload.
    pub(super) fn push_preview_bundle(
        &mut self, fs: &mut Fs, m: &mut dyn Medium, name: &str, title: &str,
        offset: u32, data: &[u8], time: u32, expected_sha256: Option<[u8; 32]>, len: u32,
    ) -> Result<bool, &'static str> {
        self.push_bundle_chunk_inner(fs, m, name, title, offset, data, time, expected_sha256, BundleSource::Preview { len })
    }

    #[inline(never)]
    fn push_bundle_chunk_inner(
        &mut self,
        fs: &mut Fs,
        m: &mut dyn Medium,
        name: &str,
        title: &str,
        offset: u32,
        data: &[u8],
        time: u32,
        expected_sha256: Option<[u8; 32]>,
        source: BundleSource,
    ) -> Result<bool, &'static str> {
        self.check_slot(fs, name)?;
        let preview = matches!(source, BundleSource::Preview { .. });
        if self.upload.as_ref().is_some_and(|u| u.preview != preview || (preview && offset == 0)) {
            return Err("bundle transfer in progress");
        }
        // Keep background verification of the old app alive on rejection
        // or cancellation. finish_bundle_install drops it after commit.
        if data.is_empty() {
            if self.entries.iter().any(|e| e.name == name && e.protected.is_some()) {
                return Err("protected update requires approval");
            }
            let u = self.upload.as_ref().ok_or("no active bundle upload")?;
            if u.name != name || u.written != u.total_len || offset != u.total_len {
                return Err("bundle length mismatch");
            }
            if !m.flush() {
                return Err("write failed");
            }
            let whole = u.sha.clone().finish();
            if expected_sha256.is_some_and(|expected| whole != expected) {
                return Err("download changed");
            }
            let u = self.upload.take().unwrap();
            let (origin, artifact, developer) = match source {
                BundleSource::Github { owner, repo, artifact, developer } => (Origin::Github { owner, repo }, artifact, developer),
                BundleSource::Local | BundleSource::Preview { .. } => (Origin::Local, whole, [0; 32]),
            };
            let result = self.finish_bundle_install(fs, m, &u.name, u.title.clone(), u.first, u.total_len, !u.crc,
                time, whole, &u.meta_prefix, None, origin, artifact, developer);
            if result == Err(REVIEW_PENDING) { self.upload = Some(u); }
            result?;
            return Ok(true);
        }
        if offset == 0 {
            self.upload = None;
            let hdr = super::bundle::parse_header(data)?;
            if let BundleSource::Preview { len } = source {
                if len != hdr.total_size { return Err("bundle length mismatch"); }
                self.check_preview_target(name).map_err(|e| e.reason())?;
            }
            // Re-evaluate with the validated header, even after a host preflight.
            let first = self.plan_bundle(name, hdr.total_size).map_err(|e| e.reason())?;
            let meta_end = hdr.metadata_end().ok_or("bundle metadata overflow")? as usize;
            let clean_title = clean_title(title);
            self.upload = Some(BundleUpload {
                preview,
                name: String::from(name),
                title: clean_title,
                first,
                total_len: hdr.total_size,
                written: 0,
                meta_end,
                meta_prefix: Vec::new(),
                sha: super::bundle::Sha256::new(),
                crc: !0u32,
            });
        }
        let mut u = self.upload.take().ok_or("no active bundle upload")?;
        if u.name != name || u.written != offset || offset % 512 != 0 {
            return Err("bundle chunk out of order");
        }
        if offset.saturating_add(data.len() as u32) > u.total_len {
            return Err("bundle chunk past end");
        }
        let next = offset + data.len() as u32;
        if data.len() % 512 != 0 && next != u.total_len {
            return Err("bundle chunk unaligned");
        }
        if !m.write(u.first + offset / 512, data) {
            return Err("write failed");
        }
        if u.meta_prefix.len() < u.meta_end {
            let take = (u.meta_end - u.meta_prefix.len()).min(data.len());
            u.meta_prefix.extend_from_slice(&data[..take]);
        }
        u.sha.update(data);
        u.crc = crc32_update(u.crc, data);
        u.written = next;
        self.upload = Some(u);
        Ok(false)
    }

    /// Whether a bundle found at start is still being checked.
    pub fn verifying(&self) -> bool {
        !self.pending.is_empty()
    }

    /// How far the background check of bundle `name` has got (percent), if
    /// it is still being checked.
    pub fn checking(&self, name: &str) -> Option<u32> {
        let p = self.pending.iter().find(|p| p.name == name)?;
        let len = self.entries.iter().find(|e| e.name == name)?.len.max(1);
        Some((u64::from(p.done) * 100 / u64::from(len)) as u32)
    }

    /// Hash up to `chunks` windows (64 KiB each) of the first bundle still
    /// being checked, read now; once all its bytes are hashed, mount it if
    /// the hash is the sealed directory's, or drop it (`verify_feed`). The
    /// runtime's loop does not wait for them: it asks for one window at a
    /// time (`verify_next`) and Storage reads it while the loop serves on
    /// (memory.rs pagein.rs `raw_send`).
    pub fn verify_step(&mut self, fs: &mut Fs, m: &mut dyn Medium, chunks: usize) {
        for _ in 0..chunks {
            let Some((first, count)) = self.verify_next() else { return };
            let mut buf = Vec::new();
            let ok = m.read(first, count, &mut buf);
            self.verify_feed(fs, m, ok.then_some(&buf[..]));
        }
    }

    /// The next window of the bundle being checked: its sectors (first,
    /// count), or None when no bundle is being checked or a window asked for
    /// is not fed yet.
    pub fn verify_next(&mut self) -> Option<(u32, u32)> {
        let p = self.pending.first_mut()?;
        let Some(e) = self.entries.iter().find(|e| e.name == p.name && e.bundle) else {
            self.pending.remove(0);
            return None;
        };
        if p.asked.is_some() || p.done >= e.len {
            return None;
        }
        p.asked = Some(p.done);
        Some((e.first + p.done / 512, (e.len - p.done).div_ceil(512).min(WINDOW_SECTORS)))
    }

    /// The window `verify_next` asked for, read (None: the read failed):
    /// hashed, and once all the bundle's bytes are, it is mounted if the
    /// hash is the sealed directory's, or dropped. Bytes for a bundle no
    /// longer being checked (installed over or removed since) are passed over.
    pub fn verify_feed(&mut self, fs: &mut Fs, m: &mut dyn Medium, bytes: Option<&[u8]>) {
        let Some(p) = self.pending.first_mut() else { return };
        let Some(i) = self.entries.iter().position(|e| e.name == p.name && e.bundle) else {
            self.pending.remove(0);
            return;
        };
        if p.asked.take() != Some(p.done) {
            return;
        }
        let (first, len) = (self.entries[i].first, self.entries[i].len);
        let Some(buf) = bytes else {
            log!("installed apps: cannot verify bundle {}", p.name);
            self.pending.remove(0);
            return;
        };
        let take = ((len - p.done) as usize).min(buf.len());
        p.sha.update(&buf[..take]);
        p.done += take as u32;
        if p.done < len {
            return;
        }
        let p = self.pending.remove(0);
        if p.sha.finish() != self.entries[i].hash {
            log_refused(&p.name);
            return;
        }
        let mut head = Vec::new();
        let meta = if !m.read(first, 1, &mut head) {
            Err("cannot read its header")
        } else {
            super::bundle::parse_header(&head).and_then(|hdr| {
                let end = hdr.metadata_end().ok_or("bundle metadata overflow")?;
                read_bundle_meta(m, first, end, None).map(|(_, meta)| meta)
            })
        };
        match meta {
            Ok(meta) => {
                let e = &mut self.entries[i];
                e.entrypoint = meta.entrypoint.clone();
                e.manifest = meta.manifest.clone();
                mount_bundle(fs, &e.name, e.first, &meta, &[]);
                log!("installed apps: bundle {} ({} files, entry {}) checked and mounted", e.name, meta.files.len(), meta.entrypoint);
                self.mount_support(fs,m,image_support());
                self.titles(fs, None);
            }
            Err(why) => {
                log_bundle_err(&p.name, why);
            }
        }
    }

    /// Forget an installed program and remove it from /apps.
    #[inline(never)]
    pub fn remove(&mut self, fs: &mut Fs, m: &mut dyn Medium, name: &str) -> Result<(), &'static str> {
        self.remove_inner(fs, m, name, false)
    }

    pub fn writable(&self) -> bool { !self.write_blocked }

    pub fn is_protected(&self, name: &str) -> bool {
        self.entries.iter().any(|e| e.name == name && e.protected.is_some())
    }

    /// Runtime may call this only after reaping all processes and checking
    /// authenticated Storage's durable erasure of the app's complete namespace.
    pub fn remove_erased_protected(&mut self, fs: &mut Fs, m: &mut dyn Medium, name: &str) -> Result<(), &'static str> {
        if !self.is_protected(name) || fs.has_image_app(name) { return Err("invalid protected removal"); }
        self.remove_inner(fs, m, name, true)
    }

    fn remove_inner(&mut self, fs: &mut Fs, m: &mut dyn Medium, name: &str, erased: bool) -> Result<(), &'static str> {
        if self.write_blocked || name == PROTECTION_ENTRY { return Err("app directory unavailable or protected"); }
        self.drop_pending(name);
        let Some(pos) = self.entries.iter().position(|e| e.name == name) else {
            return Err("not installed");
        };
        if self.entries[pos].protected.is_some() && !erased { return Err("protected app removal requires durable data erasure"); }
        let was_bundle = self.entries[pos].bundle;
        let keep: Vec<Entry> = self.entries.iter().filter(|e| e.name != name).cloned().collect();
        if !self.commit(m, keep) {
            return Err("directory write failed");
        }
        let path = app_path(name);
        let restored_builtin = fs.has_image_app(name);
        if was_bundle {
            unmount_bundle(fs, name);
        }
        if restored_builtin {
            fs.unshadow(&path);
            self.mount_support(fs,m,image_support());
            self.titles(fs, None);
        } else {
            if !was_bundle {
                // A removed package's files stay until the next restart.
                let _ = fs.unlink(&path, false);
            }
            self.mount_support(fs,m,image_support());
            self.titles(fs, Some(name));
        }
        Ok(())
    }

    #[inline(never)]
    fn drop_pending(&mut self, name: &str) {
        self.pending.retain(|p| p.name != name);
    }

    #[inline(never)]
    fn upsert_entry(&mut self, m: &mut dyn Medium, entry: Entry, whole: [u8;32]) -> Result<(), &'static str> {
        if self.revoked(&entry) || Verdicts::parse(&self.verdicts).is_some_and(|v| v.blocks(None, &whole)) {
            return Err("release revoked");
        }
        if matches!(entry.origin, Origin::Github { .. }) && self.verdicts.is_empty()
            && !include_str!("../../store/verdict.pub").trim().is_empty() {
            return Err("refresh Store verdicts first");
        }
        self.authorize(&entry, whole)?;
        let mut entries = self.entries.clone();
        if let Some(index) = entries.iter().position(|e| e.name == entry.name) {
            if entries[index].protected.is_some() && entry.protected.is_none() { return Err("protected update requires approval"); }
            entries[index] = entry;
        } else {
            entries.push(entry);
        }
        if !self.commit(m, entries) {
            return Err("directory write failed");
        }
        Ok(())
    }

    #[inline(never)]
    fn finish_bundle_install(
        &mut self,
        fs: &mut Fs,
        m: &mut dyn Medium,
        name: &str,
        title: String,
        first: u32,
        len: u32,
        crc: u32,
        time: u32,
        whole: [u8; 32],
        meta_prefix: &[u8],
        protected: Option<Release>,
        origin: Origin,
        artifact: [u8; 32],
        developer: [u8; 32],
    ) -> Result<(), &'static str> {
        let meta = super::bundle::parse_metadata(meta_prefix)?;
        if origin != Origin::Local && Self::support_bundle_name(name) { return Err("reserved system name"); }
        // Versioned support packages can be staged for an upcoming OS image.
        if !Self::support_bundle_name(name) {
            let file = meta.files.iter().find(|f| f.path == meta.entrypoint).ok_or("missing entrypoint")?;
            let mut head = Vec::new();
            if file.len == 0 || file.offset % 512 != 0 ||
                !m.read(first + file.offset / 512, file.len.div_ceil(512).min(WINDOW_SECTORS), &mut head) {
                return Err("cannot read executable header");
            }
            head.truncate(file.len as usize);
            self.check_program(fs, &meta, &head)?;
        }
        if artifact != whole && !install_review::matches_wrapped(m, first, &meta, artifact) {
            return Err("original asset digest mismatch");
        }
        let hash = sealed_hash(meta_prefix, whole);
        let entry = Entry {
            name: String::from(name),
            title,
            first,
            len,
            crc,
            time,
            hash,
            package: false,
            bundle: true,
            entrypoint: meta.entrypoint.clone(),
            manifest: meta.manifest.clone(),
            protected, origin, artifact, developer,
        };
        self.upsert_entry(m, entry, whole)?;
        self.drop_pending(name);
        let _ = fs.unlink(&app_path(name), false);
        mount_bundle(fs, name, first, &meta, meta_prefix);
        self.mount_support(fs,m,image_support());
        self.titles(fs, None);
        Ok(())
    }

    /// "name<TAB>bytes<TAB>title" lines (bytes as stored), then ".free<TAB>bytes<TAB>"
    /// with the room left for programs.
    /// Look up a mounted, verified, bounded VBDL1 app bundle eligible for Phone Twin.
    /// Excludes system packages, pending/unmounted bundles, oversized bundles (> 16 MiB),
    /// unmounted/replaced chunked extents, and non-mirrorable paths.
    pub fn twin_bundle(&self, name: &str, fs: &Fs) -> Option<TwinBundleRef> {
        if !super::twin::is_mirrorable_bundle_name(name) {
            return None;
        }
        if self.pending.iter().any(|p| p.name == name) {
            return None;
        }
        let e = self.entries.iter().find(|e| e.name == name)?;
        if e.package || !e.bundle || e.len == 0 || e.len > super::twin::MAX_TWIN_BUNDLE_BYTES {
            return None;
        }
        if super::bundle::sealed::gone(e.first) {
            return None;
        }
        let path = app_path(name);
        if !fs.stat(&path).is_some_and(|st| st.mode & super::fs::S_IFMT == super::fs::S_IFDIR) {
            return None;
        }
        Some(TwinBundleRef { first_sector: e.first, len: e.len, time: e.time, hash: e.hash })
    }

    /// Read a verified slice of the original VBDL1 archive bytes for a mounted bundle.
    /// For chunked bundles, metadata comes from the SHA-256-verified in-memory prefix and
    /// every 64 KiB payload chunk is verified against the sealed chunk table on read.
    pub fn read_bundle_archive_slice(
        m: &mut dyn Medium,
        first_sector: u32,
        total_len: u32,
        offset: u64,
        len: usize,
    ) -> Option<Vec<u8>> {
        if total_len == 0 || total_len > super::twin::MAX_TWIN_BUNDLE_BYTES {
            return None;
        }
        let total = u64::from(total_len);
        if offset > total {
            return None;
        }
        if offset == total || len == 0 {
            return Some(Vec::new());
        }
        if super::bundle::sealed::gone(first_sector) {
            return None;
        }
        let want = (total - offset).min(len as u64).min(super::twin::MAX_TWIN_BUNDLE_READ_BYTES as u64) as usize;
        if let Some((_meta_len, payload_start)) = super::bundle::sealed::meta_info(first_sector) {
            let ps = u64::from(payload_start);
            if offset < ps {
                let meta_want = want.min((ps - offset) as usize);
                let mut out = super::bundle::sealed::read_meta_slice(first_sector, offset, meta_want)?;
                let rem = want - out.len();
                if rem > 0 {
                    let backing = super::fs::BundleBacking { first_sector, offset: 0, len: total_len, mode: super::fs::S_IFREG | 0o444 };
                    let tail = read_bundle_slice(m, &backing, ps, rem)?;
                    out.extend_from_slice(&tail);
                }
                return Some(out);
            }
        }
        let backing = super::fs::BundleBacking { first_sector, offset: 0, len: total_len, mode: super::fs::S_IFREG | 0o444 };
        read_bundle_slice(m, &backing, offset, want)
    }

    pub fn list(&self) -> String {
        let mut s = String::new();
        for e in &self.entries {
            if e.name == PROTECTION_ENTRY { continue; }
            // A package (Python) is marked, so Settings does not offer it as an app.
            s.push_str(&e.name);
            s.push('\t');
            push_u64(&mut s, u64::from(e.len));
            s.push('\t');
            s.push_str(&e.title);
            if e.package {
                s.push_str("\tpackage");
            }
            s.push('\n');
        }
        s.push_str(".free\t");
        push_u64(&mut s, self.room().1);
        s.push_str("\t\n");
        s
    }

    /// The place for programs and what of it is left, in bytes.
    pub fn room(&self) -> (u64, u64) {
        let used: u32 = self.entries.iter().map(|e| (e.len + 511) / 512).sum::<u32>() + self.table.1;
        let all = self.sectors.saturating_sub(FIRST_DATA);
        (u64::from(all) * 512, u64::from(all.saturating_sub(used)) * 512)
    }
}

#[inline(never)]
fn log_refused(name: &str) {
    log!("installed apps: {} does not match the sealed directory and was refused", name);
}

#[inline(never)]
fn log_damaged(name: &str) {
    log!("installed apps: {} is damaged and was skipped", name);
}

#[inline(never)]
fn log_bundle_err(name: &str, why: &str) {
    log!("installed apps: bundle {}: {}", name, why);
}

#[inline(never)]
fn read_bundle_meta(
    m: &mut dyn Medium,
    first: u32,
    meta_end: u32,
    verify_sha: Option<&[u8; 32]>,
) -> Result<(Vec<u8>, super::bundle::BundleMeta), &'static str> {
    let mut bytes = Vec::new();
    if !m.read(first, meta_end.div_ceil(512), &mut bytes) || bytes.len() < meta_end as usize {
        return Err("cannot read metadata");
    }
    bytes.truncate(meta_end as usize);
    if let Some(expected) = verify_sha {
        if &super::sha256(&bytes) != expected {
            return Err("refused");
        }
    }
    let meta = super::bundle::parse_metadata(&bytes)?;
    Ok((bytes, meta))
}

fn mount_list(meta: &super::bundle::BundleMeta) -> Vec<(&str, u32, u32, u32)> {
    meta.files.iter().map(|f| (f.path.as_str(), f.offset, f.len, f.mode)).collect()
}

/// Bundle `name` mounted at /apps/NAME (installed, or installed over), or
/// unmounted (removed): the page cache kept for its files is forgotten
/// first (memory.rs pagein.rs `forget`), so no mapping made from now on
/// maps pages of what was there before.
/// Mount bundle `name` at sector `first`; `meta` (its metadata) and `seal`
/// (metadata prefix bytes, or empty) register a chunked one so every read is checked.
#[inline(never)]
fn mount_bundle(fs: &mut Fs, name: &str, first: u32, meta: &super::bundle::BundleMeta, seal: &[u8]) {
    forget_pages(name);
    super::bundle::sealed::register(name, first, seal);
    let files = mount_list(meta);
    fs.mount_bundle(name, first, &meta.entrypoint, &files);
}
/// What the sealed directory keeps for a bundle: for a chunked one the hash
/// of its metadata (whose chunk table covers the rest, checked as read),
/// else `whole`, the hash of all of it.
fn sealed_hash(meta: &[u8], whole: [u8; 32]) -> [u8; 32] {
    match super::bundle::parse_header(meta).ok().filter(|h| h.chunked()).and_then(|h| h.metadata_end()) {
        Some(end) if meta.len() >= end as usize => super::sha256(&meta[..end as usize]),
        _ => whole,
    }
}

fn bundle_intact_on_disk(m: &mut dyn Medium, first: u32, len: u32, expected: [u8; 32]) -> bool {
    let mut hasher = super::bundle::Sha256::new();
    let mut buf = Vec::new();
    let mut done = 0usize;
    let total = len as usize;
    let mut sec = first;
    while done < total {
        let want = (total - done).div_ceil(512).min(WINDOW_SECTORS as usize) as u32;
        buf.clear();
        if !m.read(sec, want, &mut buf) || buf.len() < (want as usize) * 512 {
            return false;
        }
        let take = (total - done).min((want as usize) * 512);
        hasher.update(&buf[..take]);
        done += take;
        let Some(next) = sec.checked_add(want) else {
            return false;
        };
        sec = next;
    }
    hasher.finish() == expected
}

fn unmount_bundle(fs: &mut Fs, name: &str) {
    forget_pages(name);
    super::bundle::sealed::forget(name);
    fs.unmount_bundle(name);
}
fn forget_pages(name: &str) {
    let mut prefix = app_path(name);
    prefix.push('/');
    super::memory::pagein::forget(&prefix);
}

#[inline(never)]
pub(crate) fn app_path(name: &str) -> String {
    let mut s = String::with_capacity(6 + name.len());
    s.push_str("/apps/");
    s.push_str(name);
    s
}

#[inline(never)]
pub fn parse_hex32(digest: &str) -> Option<[u8; 32]> {
    let b = digest.as_bytes();
    if b.len() != 64 {
        return None;
    }
    let hex = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    };
    let mut hash = [0u8; 32];
    for i in 0..32 {
        hash[i] = (hex(b[2 * i])? << 4) | hex(b[2 * i + 1])?;
    }
    Some(hash)
}

/// Hash `len` bytes starting at `first` sector in 64 KiB streaming chunks.
fn hash_extent(m: &mut dyn Medium, first: u32, len: u32) -> Option<([u8; 32], u32)> {
    hash_prefix(m, first, len).map(|(sha, crc)| (sha.finish(), crc))
}

fn hash_prefix(m: &mut dyn Medium, first: u32, len: u32) -> Option<(super::bundle::Sha256, u32)> {
    let mut sha = super::bundle::Sha256::new();
    let mut crc = !0u32;
    let mut done: u32 = 0;
    let mut buf = Vec::new();
    while done < len {
        let rem = len - done;
        let secs = rem.div_ceil(512).min(WINDOW_SECTORS);
        buf.clear();
        if !m.read(first + done / 512, secs, &mut buf) {
            return None;
        }
        let take = (rem as usize).min(buf.len());
        if take == 0 { return None; }
        let slice = &buf[..take];
        sha.update(slice);
        crc = crc32_update(crc, slice);
        done += take as u32;
    }
    Some((sha, !crc))
}

/// Demand-read up to `len` bytes from a mounted VBDL1 bundle file at `offset`.
pub fn read_bundle_slice(
    m: &mut dyn Medium,
    backing: &super::fs::BundleBacking,
    offset: u64,
    len: usize,
) -> Option<Vec<u8>> {
    let file_len = u64::from(backing.len);
    if offset >= file_len || len == 0 {
        return Some(Vec::new());
    }
    let want = (file_len - offset).min(len as u64) as usize;
    let abs_start = u64::from(backing.offset) + offset;
    // A chunked bundle since installed over or removed: nothing to check
    // against, so nothing more is read from it (bundle.rs `sealed::gone`).
    if super::bundle::sealed::gone(backing.first_sector) {
        return None;
    }
    // A chunked bundle: whole chunks, each checked against its table.
    if let Some((a, z)) = super::bundle::sealed::widen(backing.first_sector, abs_start, want as u64) {
        use super::bundle::{sealed, CHUNK_SHIFT};
        let size = 1u64 << CHUNK_SHIFT;
        let mut out = Vec::with_capacity(want);
        let mut chunk = Vec::new();
        let mut c = a;
        while c < z {
            // Each chunk read and checked once while it is kept (sealed::KEPT).
            if sealed::kept_chunk(backing.first_sector, c).is_none() {
                let mut bytes = Vec::with_capacity(size as usize);
                let (first, count) = (backing.first_sector + (c / 512) as u32, (size / 512) as u32);
                let mut at = 0;
                while at < count {
                    let n = (count - at).min(WINDOW_SECTORS);
                    chunk.clear();
                    if !m.read(first + at, n, &mut chunk) {
                        return None;
                    }
                    bytes.extend_from_slice(&chunk);
                    at += n;
                }
                if !sealed::check(backing.first_sector, c, &bytes) {
                    log!("installed apps: a chunk at byte {} of the bundle at sector {} does not match its table", c, backing.first_sector);
                    return None;
                }
                sealed::keep(backing.first_sector, c, bytes);
            }
            let bytes = sealed::kept_chunk(backing.first_sector, c)?;
            let from = abs_start.max(c) - c;
            let to = (abs_start + want as u64).min(c + size) - c;
            out.extend_from_slice(bytes.get(from as usize..to as usize)?);
            c += size;
        }
        return Some(out);
    }
    let first_sec = backing.first_sector + (abs_start / 512) as u32;
    let skip = (abs_start % 512) as usize;
    let total_read = skip + want;
    let total_secs = total_read.div_ceil(512) as u32;
    let mut out = Vec::with_capacity(want);
    let mut sec_done = 0u32;
    let mut skip_rem = skip;
    let mut chunk = Vec::new();
    while sec_done < total_secs && out.len() < want {
        let n = (total_secs - sec_done).min(WINDOW_SECTORS);
        chunk.clear();
        if !m.read(first_sec + sec_done, n, &mut chunk) {
            return None;
        }
        let start = skip_rem.min(chunk.len());
        skip_rem = skip_rem.saturating_sub(chunk.len());
        let need = want - out.len();
        let take = (chunk.len() - start).min(need);
        out.extend_from_slice(&chunk[start..start + take]);
        sec_done += n;
    }
    Some(out)
}

pub fn is_package(data: &[u8]) -> bool {
    data.len() > 8 && &data[..4] == b"VGZ1"
}

/// Where a package may put files: /bin and /lib, never /apps or /data.
pub fn package_path(path: &str) -> bool {
    (path.starts_with("/bin/") || path.starts_with("/lib/") || path == "/bin" || path == "/lib") && !path.contains("/../")
}

/// Unpack a package's archive into the file system. The unpacked bytes stay
/// for the rest of the boot (the file system refers to them in place).
const NO_MEMORY: &str = "not enough memory to unpack the package";

/// A package's gzip as far as can be checked without unpacking it: its header,
/// and a recorded size the boot will take.
fn package_whole(data: &[u8]) -> bool {
    let len = word(data, 4) as usize;
    data.get(8..8 + len).is_some_and(|p| {
        p.len() >= 18 && p[..3] == [0x1f, 0x8b, 8] && super::inflate::gzip_size(p).is_some_and(|n| n > 0 && n <= 64 << 20)
    })
}

/// `checked`: nothing was compared with `data` before, so the CRC-32 of its gzip is (inflate.rs `gunzip_checked`).
fn unpack(fs: &mut Fs, data: &[u8], checked: bool) -> Result<usize, &'static str> {
    let len = word(data, 4) as usize;
    let packed = data.get(8..8 + len).ok_or("package truncated")?;
    let size = super::inflate::gzip_size(packed).ok_or("package truncated")?;
    if size > 64 << 20 {
        return Err("package too large");
    }
    // The unpacked archive is one block the size of every file in it (Python's
    // is 14 MB): asked for, so a heap without that much room in one piece is an
    // answer to the agent, not the runtime aborting.
    let mut dest = Vec::new();
    dest.try_reserve_exact(size).map_err(|_| NO_MEMORY)?;
    dest.resize(size, 0);
    let n = if checked { super::inflate::gunzip_checked(packed, &mut dest)? } else { super::inflate::gunzip(packed, &mut dest)? };
    dest.truncate(n);
    let image: &'static [u8] = alloc::boxed::Box::leak(dest.into_boxed_slice());
    match fs.add_archive(image, package_path) {
        0 => Err("package holds no files for /bin or /lib"),
        n => Ok(n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn support_identity_comes_from_the_sealed_entry_and_requires_a_bundle() {
        let store = Store {
            entries: alloc::vec![
                Entry { name: "agent-zoey".into(), bundle: true, hash: [0xab;32], ..Entry::default() },
                Entry { name: "violet-auth".into(), bundle: false, hash: [0xab;32], ..Entry::default() },
            ], ..Store::default()
        };
        assert_eq!(store.support_package("agent-zoey"), alloc::format!("ok {}", "ab".repeat(32)));
        assert_eq!(store.support_package("violet-auth"), "error bundle not installed");
        assert_eq!(store.support_package("notes"), "error unknown support package");
    }
    #[test]
    fn preflight_counts_contiguous_space_and_keeps_the_old_version() {
        let fs = Fs::new(&[]);
        // Free runs [8,20), [21,26), [28,38). Even an update must keep
        // the current two-sector app and the old table at sector 20.
        let store = Store {
            sectors: 38, table: (20, 1),
            entries: alloc::vec![Entry { name: "atlas".into(), first: 26, len: 513, ..Entry::default() }],
            ..Store::default()
        };
        assert_eq!(store.preflight_bundle(&fs, "atlas", 12 * 512), Ok(()));
        let err = store.preflight_bundle(&fs, "atlas", 12 * 512 + 1).unwrap_err();
        assert_eq!(err, InstallError::Space { part: "bundle", needed: 13, largest: 12, free: 27 });
        assert_eq!(err.message(), "app storage is fragmented: bundle needs 6656 contiguous bytes, largest gap 6144 of 13824 available");
        let err = store.preflight_bundle(&fs, "atlas", 28 * 512).unwrap_err();
        assert_eq!(err.reason(), "insufficient app storage");
    }

    #[test]
    fn large_update_depends_on_other_installed_apps() {
        // Model a 512 MiB extent without allocating a disk image.
        let fs = Fs::new(&[]);
        let len = 252 << 20;
        let end = FIRST_DATA + len / 512;
        let mut store = Store {
            sectors: 512 * 2048, table: (end, 1),
            entries: alloc::vec![Entry { name: "atlas".into(), first: FIRST_DATA, len, ..Entry::default() }],
            ..Store::default()
        };
        assert_eq!(store.preflight_bundle(&fs, "atlas", len), Ok(()));
        store.entries.push(Entry { name: "extra".into(), first: end + 1, len: 8 << 20, ..Entry::default() });
        assert_eq!(store.preflight_bundle(&fs, "atlas", len).unwrap_err().reason(), "insufficient app storage");
    }

    #[test]
    fn preflight_reserves_a_larger_hash_table_at_the_sixteenth_entry_boundary() {
        let fs = Fs::new(&[]);
        let mut store = Store {
            sectors: 42, table: (24, 1),
            entries: (0..16).map(|i| Entry {
                name: alloc::format!("app{}", i), first: 8 + i, len: 512, ..Entry::default()
            }).collect(),
            ..Store::default()
        };
        // Seventeen sectors remain. Updating uses a one-sector table, adding
        // the seventeenth app requires two consecutive sectors.
        assert_eq!(store.preflight_bundle(&fs, "app1", 16 * 512), Ok(()));
        assert_eq!(store.preflight_bundle(&fs, "new", 16 * 512),
                   Err(InstallError::Space { part: "directory hash table", needed: 2, largest: 1, free: 1 }));
        store.entries[0].package = true;
        assert_eq!(store.preflight_bundle(&fs, "app0", 512), Err(InstallError::Invalid("cannot replace package")));
    }

    #[test]
    fn protection_marker_is_an_ordinary_legacy_package() {
        let bytes = protection_data(&[], &[]);
        let mut fs = Fs::new(&[]);
        assert!(package_whole(&bytes));
        assert_eq!(unpack(&mut fs, &bytes, true), Ok(1));
        assert!(fs.contents("/lib/.violet-protected-releases").is_some());
    }

    #[test]
    fn directory_round_trip() {
        let e = Entry { name: "scorekeeper".into(), title: "Scorekeeper".into(), first: 8, len: 1000, crc: 7, time: 9, ..Entry::default() };
        let mut raw = encode(3, &[e], (20, 32));
        finish(&mut raw, &[7; 32]);
        let d = decode(&raw).unwrap();
        assert_eq!(d.generation, 3);
        assert_eq!(d.entries[0].name, "scorekeeper");
        assert_eq!(d.entries[0].title, "Scorekeeper");
        assert_eq!(d.entries[0].len, 1000);
        assert_eq!((d.table, d.tag), (Some((20, 32)), Some([7; 32])));
        let mut bad = raw.clone();
        bad[100] ^= 1;
        assert!(decode(&bad).is_none());
        // An earlier build's directory: no table, no tag, still read.
        raw[16..32].fill(0);
        raw[TAG_AT..].fill(0);
        let crc = crc32(&raw[16..2048]);
        raw[12..16].copy_from_slice(&crc.to_le_bytes());
        let d = decode(&raw).unwrap();
        assert_eq!((d.table, d.tag, d.entries.len()), (None, None, 1));
    }
    #[test]
    fn packages_stay_in_bin_and_lib() {
        assert!(package_path("/bin/python3"));
        assert!(package_path("/lib/python312.zip"));
        assert!(!package_path("/apps/agent"));
        assert!(!package_path("/data/agent"));
        assert!(!package_path("/binx"));
    }
    #[test]
    fn crc_matches_zlib() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }
}
