//! `bundle::sealed`: the chunked bundles mounted now and the chunks kept (bundle.rs declares it).
use super::{Header, CHUNK_SHIFT};
use alloc::string::String;
use alloc::vec::Vec;

struct Mounted {
    name: String,
    first: u32,
    header: Header,
    meta: Vec<u8>,
}
// The serve loop is the only thread on the phone; each host test its own.
#[cfg(target_os = "none")]
static mut MOUNTED: Vec<Mounted> = Vec::new();
#[cfg(target_os = "none")]
fn mounted() -> &'static mut Vec<Mounted> {
    unsafe { &mut *core::ptr::addr_of_mut!(MOUNTED) }
}
#[cfg(not(target_os = "none"))]
std::thread_local!(static MOUNTED: core::cell::UnsafeCell<Vec<Mounted>> = const { core::cell::UnsafeCell::new(Vec::new()) });
#[cfg(not(target_os = "none"))]
fn mounted() -> &'static mut Vec<Mounted> {
    MOUNTED.with(|m| unsafe { &mut *m.get() })
}

// First sectors of chunked bundles unmounted since (installed over,
// removed): an app still running from one reads nothing more from that
// extent, rather than reading it unchecked. A new mount there clears it.
#[cfg(target_os = "none")]
static mut GONE: Vec<u32> = Vec::new();
#[cfg(target_os = "none")]
fn gone_list() -> &'static mut Vec<u32> {
    unsafe { &mut *core::ptr::addr_of_mut!(GONE) }
}
#[cfg(not(target_os = "none"))]
std::thread_local!(static GONE: core::cell::UnsafeCell<Vec<u32>> = const { core::cell::UnsafeCell::new(Vec::new()) });
#[cfg(not(target_os = "none"))]
fn gone_list() -> &'static mut Vec<u32> {
    GONE.with(|m| unsafe { &mut *m.get() })
}
/// The bundle at sector `first` was mounted as chunked and is no longer.
pub fn gone(first: u32) -> bool {
    gone_list().contains(&first)
}
/// Whether reads of the bundle at sector `first` must pass `check`: it is
/// mounted as chunked, or was (and then every check fails).
pub fn checked(first: u32) -> bool {
    mounted().iter().any(|m| m.first == first) || gone(first)
}

/// Private code identity for a lazy executable. Use only this file's verified
/// 64 KiB chunk hashes and its precise length, never bundle or path metadata.
/// tools/violet_symbols.py computes the same ID on the final stripped bytes.
pub fn program_id(first: u32, offset: u32, len: u32) -> Option<[u8; 32]> {
    let m = mounted().iter().find(|m| m.first == first)?;
    let size = 1u32 << CHUNK_SHIFT;
    if len == 0 || offset % size != 0 || offset.checked_add(len)? > m.header.total_size {
        return None;
    }
    let begin = super::chunk_of(&m.header, offset)?.checked_mul(32)?;
    let end = begin.checked_add(len.div_ceil(size).checked_mul(32)?)?;
    if end > m.header.chunk_table_len {
        return None;
    }
    let at = m.header.chunk_table_offset;
    let hashes = m.meta.get(at.checked_add(begin)? as usize..at.checked_add(end)? as usize)?;
    let mut sha = super::Sha256::new();
    sha.update(&len.to_le_bytes());
    sha.update(hashes);
    Some(sha.finish())
}

/// Return `(metadata_len, payload_start)` for a mounted chunked bundle at `first`.
pub fn meta_info(first: u32) -> Option<(usize, u32)> {
    let m = mounted().iter().find(|m| m.first == first)?;
    Some((m.meta.len(), m.header.payload_start()?))
}

/// Read verified metadata bytes `[offset, offset + len)` (and canonical zero
/// alignment padding up to `payload_start`) of a mounted chunked bundle.
pub fn read_meta_slice(first: u32, offset: u64, len: usize) -> Option<Vec<u8>> {
    let m = mounted().iter().find(|m| m.first == first)?;
    let payload_start = u64::from(m.header.payload_start()?);
    if offset >= payload_start || len == 0 {
        return Some(Vec::new());
    }
    let want = (payload_start - offset).min(len as u64) as usize;
    let mut out = Vec::with_capacity(want);
    let meta_len = m.meta.len() as u64;
    if offset < meta_len {
        let take = (meta_len - offset).min(want as u64) as usize;
        out.extend_from_slice(&m.meta[offset as usize..offset as usize + take]);
    }
    out.resize(want, 0);
    Some(out)
}

/// Bundle `name` at sector `first` is mounted with metadata `meta` (its
/// prefix up to metadata_end): checked reads from now on if it is chunked.
pub fn register(name: &str, first: u32, meta: &[u8]) {
    forget(name);
    kept().retain(|k| k.0 != first);
    gone_list().retain(|&g| g != first);
    let Ok(header) = super::parse_header(meta) else { return };
    let Some(end) = header.metadata_end().map(|e| e as usize) else { return };
    if header.chunked() && meta.len() >= end {
        mounted().push(Mounted { name: String::from(name), first, header, meta: meta[..end].to_vec() });
    }
}
/// Bundle `name` is unmounted (installed over, removed).
pub fn forget(name: &str) {
    if let Some(m) = mounted().iter().find(|m| m.name == name) {
        let first = m.first;
        kept().retain(|k| k.0 != first);
        let g = gone_list();
        if !g.contains(&first) {
            g.push(first);
        }
    }
    mounted().retain(|m| m.name != name);
}

/// Chunks already read and checked: (bundle's first sector, the chunk's
/// bundle byte, its bytes), the latest last. A program reading a file a
/// few KiB at a time reads each chunk once, not once a call.
pub const KEPT: usize = 32;
#[cfg(target_os = "none")]
static mut KEPT_CHUNKS: Vec<(u32, u64, Vec<u8>)> = Vec::new();
#[cfg(target_os = "none")]
fn kept() -> &'static mut Vec<(u32, u64, Vec<u8>)> {
    unsafe { &mut *core::ptr::addr_of_mut!(KEPT_CHUNKS) }
}
#[cfg(not(target_os = "none"))]
std::thread_local!(static KEPT_CHUNKS: core::cell::UnsafeCell<Vec<(u32, u64, Vec<u8>)>> = const { core::cell::UnsafeCell::new(Vec::new()) });
#[cfg(not(target_os = "none"))]
fn kept() -> &'static mut Vec<(u32, u64, Vec<u8>)> {
    KEPT_CHUNKS.with(|m| unsafe { &mut *m.get() })
}
/// The checked chunk at bundle byte `abs` of the bundle at sector
/// `first`, if it is still kept (and now the latest).
pub fn kept_chunk(first: u32, abs: u64) -> Option<&'static [u8]> {
    let k = kept();
    let i = k.iter().position(|c| c.0 == first && c.1 == abs)?;
    let c = k.remove(i);
    k.push(c);
    k.last().map(|c| c.2.as_slice())
}
/// Keep a chunk that just passed `check`, dropping the oldest past KEPT.
pub fn keep(first: u32, abs: u64, bytes: Vec<u8>) {
    let k = kept();
    k.retain(|c| !(c.0 == first && c.1 == abs));
    if k.len() >= KEPT {
        k.remove(0);
    }
    k.push((first, abs, bytes));
}
/// The bytes [abs, abs + len) of the bundle at sector `first` as whole
/// chunks to read: (start, end) in bundle bytes, both on a chunk. None:
/// not a chunked bundle, so read as asked (no checks). A place past the
/// bundle's end gives one chunk that is not in it, which `check` refuses;
/// no place or length makes a sum here overflow.
pub fn widen(first: u32, abs: u64, len: u64) -> Option<(u64, u64)> {
    let m = mounted().iter().find(|m| m.first == first)?;
    let chunk = 1u64 << CHUNK_SHIFT;
    let start = u64::from(m.header.payload_start()?);
    // A bundle's size is 32 bits, so a place in the last chunk of the
    // 64-bit space is past every bundle, as the place one chunk lower is.
    let abs = abs.min(u64::MAX - chunk);
    let a = abs.max(start) & !(chunk - 1);
    let z = abs.saturating_add(len.max(1)).min(u64::from(m.header.total_size)).div_ceil(chunk) * chunk;
    Some((a, z.max(a + chunk)))
}
/// Whether `bytes`, read from bundle byte `abs` (on a chunk) of the
/// bundle at sector `first`, are whole chunks that match its table. A
/// chunked bundle since unmounted (`gone`) has no table left: false. One
/// never mounted as chunked has nothing to check against: true.
pub fn check(first: u32, abs: u64, bytes: &[u8]) -> bool {
    let Some(m) = mounted().iter().find(|m| m.first == first) else { return !gone(first) };
    let chunk = 1usize << CHUNK_SHIFT;
    let Some(start) = m.header.payload_start() else { return false };
    if abs < u64::from(start) || (abs - u64::from(start)) % chunk as u64 != 0 || bytes.is_empty() || bytes.len() % chunk != 0 {
        return false;
    }
    // A chunk number past 32 bits is past every table: not cut to one inside.
    let Ok(k0) = u32::try_from((abs - u64::from(start)) >> CHUNK_SHIFT) else { return false };
    #[cfg(target_os = "none")]
    let began = super::super::sys::now_ns();
    let ok = bytes.chunks(chunk).enumerate().all(|(i, c)| k0.checked_add(i as u32).is_some_and(|k| super::check_chunk(&m.header, &m.meta, k, c)));
    #[cfg(target_os = "none")]
    {
        use core::sync::atomic::Ordering::Relaxed;
        CHECKED_BYTES.fetch_add(bytes.len() as u64, Relaxed);
        CHECKED_NS.fetch_add(super::super::sys::now_ns().saturating_sub(began), Relaxed);
    }
    ok
}

/// What the chunk checks have hashed since start and how long they
/// took, for the runtime's storage line (volume.rs `log_rate`).
static CHECKED_BYTES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static CHECKED_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub fn hashed() -> (u64, u64) {
    use core::sync::atomic::Ordering::Relaxed;
    (CHECKED_BYTES.load(Relaxed), CHECKED_NS.load(Relaxed))
}
