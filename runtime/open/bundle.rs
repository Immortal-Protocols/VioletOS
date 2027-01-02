//! Immutable, 4 KiB-aligned read-only app bundles (`VBDL1\0\0\0`).
//!
//! Large multi-file apps (e.g., a dynamically linked browser with helper
//! executables, shared libraries, fonts, and ICU data) are stored as a single
//! contiguous read-only image in the app store extent (`userdata`).
//!
//! Layout (all integers little-endian):
//! - Header (64 bytes at offset 0): magic, version, flags, entry_count,
//!   index_offset/len, manifest_offset/len, entry_path_offset/len, total_size.
//! - Metadata region (`64..metadata_end`): entrypoint path, manifest text, and
//!   file index table (each record: 16-byte header + UTF-8 relative path + pad
//!   to 4 bytes). Reading only `0..metadata_end` mounts the full directory
//!   tree at `/apps/<name>/...` without loading payloads into RAM.
//! - Payload region: every non-empty regular file starts at a 4096-byte
//!   aligned offset so Open Runtime can demand-page clean RO pages directly
//!   from Storage.
use alloc::string::String;
use alloc::vec::Vec;

pub const MAGIC: &[u8; 8] = b"VBDL1\0\0\0";
pub const VERSION: u32 = 1;
pub const PAGE_ALIGN: u32 = 4096;
/// Maximum bundle size (512 MiB; fits within the 1 GiB userdata app extent).
pub const MAX_BUNDLE: u32 = 512 << 20;
/// Maximum metadata prefix read into RAM at boot to mount a bundle (4 MiB).
pub const MAX_METADATA: u32 = 4 << 20;
pub const MAX_ENTRIES: u32 = 16_384;
pub const HEADER_SIZE: usize = 64;

/// Header flag: the metadata ends with a SHA-256 for every chunk of the
/// payload (tools/vbundle.py HDR_CHUNKED). The payload starts at the end of
/// the metadata rounded up to a chunk, every file starts on a chunk, and the
/// sealed directory holds the hash of the metadata alone: a chunk is checked
/// against its table entry when it is first read (`check_chunk`).
pub const HDR_CHUNKED: u32 = 1;
/// The only chunk size this runtime reads (64 KiB: one Storage window).
pub const CHUNK_SHIFT: u32 = 16;

pub const FLAG_REG: u16 = 0;
pub const FLAG_EXEC: u16 = 1;
pub const FLAG_SYMLINK: u16 = 2;

const S_IFREG: u32 = 0o100000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub version: u32,
    pub flags: u32,
    pub entry_count: u32,
    pub index_offset: u32,
    pub index_len: u32,
    pub manifest_offset: u32,
    pub manifest_len: u32,
    pub entry_path_offset: u32,
    pub entry_path_len: u32,
    pub total_size: u32,
    /// HDR_CHUNKED: the chunk table's place in the metadata (else 0, 0).
    pub chunk_table_offset: u32,
    pub chunk_table_len: u32,
}

impl Header {
    pub fn chunked(&self) -> bool {
        self.flags & HDR_CHUNKED != 0
    }
    /// Where the chunked payload starts (the metadata's end on a chunk).
    pub fn payload_start(&self) -> Option<u32> {
        let chunk = 1u32 << CHUNK_SHIFT;
        self.metadata_end()?.checked_add(chunk - 1).map(|e| e & !(chunk - 1))
    }
    /// End of the metadata prefix that must be read to mount the bundle.
    pub fn metadata_end(&self) -> Option<u32> {
        let mut end = HEADER_SIZE as u32;
        for (off, len) in [
            (self.index_offset, self.index_len),
            (self.manifest_offset, self.manifest_len),
            (self.entry_path_offset, self.entry_path_len),
            (self.chunk_table_offset, self.chunk_table_len),
        ] {
            if len > 0 {
                end = end.max(off.checked_add(len)?);
            }
        }
        Some(end)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub path: String,
    pub flags: u16,
    pub mode: u32,
    pub offset: u32,
    pub len: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleMeta {
    pub header: Header,
    pub entrypoint: String,
    pub manifest: String,
    pub files: Vec<FileEntry>,
}

fn u16_le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
}

fn u32_le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

pub fn is_bundle(data: &[u8]) -> bool {
    data.len() >= HEADER_SIZE && &data[..8] == MAGIC
}

/// Validate a relative path inside a bundle: no leading/trailing '/', no empty
/// segments, no '.' or '..', no NUL, at most 512 bytes.
pub fn valid_rel_path(path: &str) -> bool {
    if path.is_empty() || path.len() > 512 || path.starts_with('/') || path.ends_with('/') || path.contains('\0') {
        return false;
    }
    path.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// Parse and validate the 64-byte bundle header.
pub fn parse_header(data: &[u8]) -> Result<Header, &'static str> {
    if data.len() < HEADER_SIZE || &data[..8] != MAGIC {
        return Err("not a VBDL1 bundle");
    }
    let version = u32_le(data, 8);
    if version != VERSION {
        return Err("unsupported bundle version");
    }
    let flags = u32_le(data, 12);
    let entry_count = u32_le(data, 16);
    if entry_count == 0 || entry_count > MAX_ENTRIES {
        return Err("bad bundle entry count");
    }
    let index_offset = u32_le(data, 20);
    let index_len = u32_le(data, 24);
    let manifest_offset = u32_le(data, 28);
    let manifest_len = u32_le(data, 32);
    let entry_path_offset = u32_le(data, 36);
    let entry_path_len = u32_le(data, 40);
    let total_size = u32_le(data, 44);
    if total_size < HEADER_SIZE as u32 || total_size > MAX_BUNDLE {
        return Err("bad bundle total size");
    }
    if index_offset < HEADER_SIZE as u32 || index_len == 0 {
        return Err("bad bundle index bounds");
    }
    if entry_path_offset < HEADER_SIZE as u32 || entry_path_len == 0 || entry_path_len > 512 {
        return Err("bad bundle entrypoint bounds");
    }
    if manifest_len > 0 && manifest_offset < HEADER_SIZE as u32 {
        return Err("bad bundle manifest bounds");
    }
    if flags & !HDR_CHUNKED != 0 {
        return Err("unknown bundle flags");
    }
    let (chunk_table_offset, chunk_table_len) = if flags & HDR_CHUNKED != 0 {
        if u32_le(data, 56) != CHUNK_SHIFT {
            return Err("unsupported bundle chunk size");
        }
        (u32_le(data, 48), u32_le(data, 52))
    } else {
        (0, 0)
    };
    let h = Header {
        version,
        flags,
        entry_count,
        index_offset,
        index_len,
        manifest_offset,
        manifest_len,
        entry_path_offset,
        entry_path_len,
        total_size,
        chunk_table_offset,
        chunk_table_len,
    };
    let meta_end = h.metadata_end().ok_or("bundle metadata overflow")?;
    if meta_end > MAX_METADATA || meta_end > total_size {
        return Err("bundle metadata exceeds limit");
    }
    if h.chunked() {
        // One 32-byte entry for every chunk from the payload's start to the end.
        let start = h.payload_start().ok_or("bundle metadata overflow")?;
        if chunk_table_offset < HEADER_SIZE as u32 || start > total_size || (total_size - start) % (1 << CHUNK_SHIFT) != 0
            || chunk_table_len != 32 * ((total_size - start) >> CHUNK_SHIFT)
        {
            return Err("bad bundle chunk table");
        }
    }
    Ok(h)
}

/// Parse the metadata prefix (`0..header.metadata_end()`) of a bundle.
pub fn parse_metadata(data: &[u8]) -> Result<BundleMeta, &'static str> {
    let header = parse_header(data)?;
    let meta_end = header.metadata_end().ok_or("bundle metadata overflow")? as usize;
    if data.len() < meta_end {
        return Err("bundle metadata truncated");
    }
    let ep_start = header.entry_path_offset as usize;
    let ep_end = ep_start + header.entry_path_len as usize;
    let entrypoint = core::str::from_utf8(&data[ep_start..ep_end]).map_err(|_| "bundle entrypoint not UTF-8")?;
    if !valid_rel_path(entrypoint) {
        return Err("bad bundle entrypoint path");
    }
    let manifest = if header.manifest_len > 0 {
        let m_start = header.manifest_offset as usize;
        let m_end = m_start + header.manifest_len as usize;
        let text = core::str::from_utf8(&data[m_start..m_end]).map_err(|_| "bundle manifest not UTF-8")?;
        String::from(text)
    } else {
        String::new()
    };

    let idx_start = header.index_offset as usize;
    let idx_end = idx_start + header.index_len as usize;
    let idx = &data[idx_start..idx_end];
    let mut pos = 0usize;
    let mut files = Vec::with_capacity(header.entry_count as usize);
    let mut has_entrypoint = false;
    for _ in 0..header.entry_count {
        if pos + 16 > idx.len() {
            return Err("bundle index truncated");
        }
        let path_len = u16_le(idx, pos) as usize;
        let flags = u16_le(idx, pos + 2);
        let mode = u32_le(idx, pos + 4);
        let offset = u32_le(idx, pos + 8);
        let len = u32_le(idx, pos + 12);
        pos += 16;
        if path_len == 0 || pos + path_len > idx.len() {
            return Err("bundle index path truncated");
        }
        let path = core::str::from_utf8(&idx[pos..pos + path_len]).map_err(|_| "bundle path not UTF-8")?;
        if !valid_rel_path(path) {
            return Err("bad bundle file path");
        }
        pos += (path_len + 3) & !3;
        if len > 0 {
            if offset < meta_end as u32 {
                return Err("bundle file overlaps metadata");
            }
            if flags != FLAG_SYMLINK && offset % PAGE_ALIGN != 0 {
                return Err("bundle file not 4 KiB aligned");
            }
            if header.chunked() && offset % (1 << CHUNK_SHIFT) != 0 {
                return Err("bundle file not on a chunk");
            }
            let end = offset.checked_add(len).ok_or("bundle file offset overflow")?;
            if end > header.total_size {
                return Err("bundle file out of bounds");
            }
        }
        if path == entrypoint {
            has_entrypoint = true;
        }
        let mode = S_IFREG | (mode & 0o777);
        files.push(FileEntry { path: String::from(path), flags, mode, offset, len });
    }
    if pos != idx.len() {
        return Err("trailing bytes in bundle index");
    }
    if !has_entrypoint {
        return Err("bundle entrypoint missing from index");
    }
    Ok(BundleMeta { header, entrypoint: String::from(entrypoint), manifest, files })
}

/// The chunk holding bundle byte `offset` of a chunked bundle (None: in the
/// metadata, or past the end).
pub fn chunk_of(h: &Header, offset: u32) -> Option<u32> {
    let start = h.payload_start()?;
    (offset >= start && offset < h.total_size).then(|| (offset - start) >> CHUNK_SHIFT)
}

/// Whether `data`, the whole of chunk `k`, matches its entry in the chunk
/// table (`meta`: the bundle's metadata prefix, already checked against the
/// sealed directory).
pub fn check_chunk(h: &Header, meta: &[u8], k: u32, data: &[u8]) -> bool {
    let at = h.chunk_table_offset as usize + 32 * k as usize;
    if !h.chunked() || data.len() != 1 << CHUNK_SHIFT || 32 * k as usize >= h.chunk_table_len as usize || meta.len() < at + 32 {
        return false;
    }
    chunk_digest(data) == meta[at..at + 32]
}

/// SHA-256 of a chunk. Every read of an installed bundle's files hashes
/// whole 64 KiB chunks (Ladybird's cold start: about 140 MiB), so where the
/// CPU has the ARMv8 SHA-256 instructions they do it (`sha2`), several
/// times faster than BearSSL's portable code; elsewhere BearSSL (`Sha256`).
pub fn chunk_digest(data: &[u8]) -> [u8; 32] {
    #[cfg(sha2_instructions)]
    {
        return sha2::digest(data);
    }
    #[allow(unreachable_code)]
    {
        let mut sha = Sha256::new();
        sha.update(data);
        sha.finish()
    }
}

/// SHA-256 by the ARMv8 Cryptographic Extension (SHA256H, SHA256H2,
/// SHA256SU0, SHA256SU1). Built only where every CPU that runs it has them
/// (`sha2_instructions`): the Moto G Play's SM6225 (Cortex-A73 and A53
/// cores with the Cryptographic Extension, as Android reports `sha2`), and
/// AArch64 hosts for the tests (Apple silicon has them).
#[cfg(any(sha2_instructions, all(target_arch = "aarch64", not(target_os = "none"), not(target_arch = "x86_64"))))]
#[path = "bundle_sha2.rs"]
pub mod sha2;

/// The chunked bundles mounted now (HDR_CHUNKED): each one's name, first
/// sector, header and metadata (with its chunk table), which every read of
/// its files is checked against (`widen`, `check`). appstore.rs registers a
/// bundle when it mounts it, its metadata already matched to the sealed
/// directory, and forgets it when it is installed over or removed.
#[path = "bundle_sealed.rs"]
pub mod sealed;

/// Encode a deterministic 4 KiB-aligned VBDL1 bundle (used by host tests and tools).
#[cfg(any(test, not(target_os = "none")))]
pub fn encode(entrypoint: &str, manifest: &str, inputs: &[(&str, u32, &[u8])]) -> Result<Vec<u8>, &'static str> {
    encode_with(entrypoint, manifest, inputs, false)
}

/// `encode`, optionally chunked (HDR_CHUNKED) as tools/vbundle.py packs it.
#[cfg(any(test, not(target_os = "none")))]
pub fn encode_with(entrypoint: &str, manifest: &str, inputs: &[(&str, u32, &[u8])], chunked: bool) -> Result<Vec<u8>, &'static str> {
    if !valid_rel_path(entrypoint) || inputs.is_empty() || inputs.len() > MAX_ENTRIES as usize {
        return Err("invalid bundle inputs");
    }
    let mut sorted: Vec<(&str, u32, &[u8])> = inputs.to_vec();
    sorted.sort_by_key(|e| e.0);

    let entry_path_offset = HEADER_SIZE as u32;
    let entry_path_len = entrypoint.len() as u32;
    let manifest_offset = (entry_path_offset + entry_path_len + 3) & !3;
    let manifest_len = manifest.len() as u32;
    let index_offset = (manifest_offset + manifest_len + 3) & !3;

    let mut index_len = 0u32;
    for (path, _, _) in &sorted {
        if !valid_rel_path(path) {
            return Err("bad bundle file path");
        }
        index_len += 16 + ((path.len() as u32 + 3) & !3);
    }
    let align = if chunked { 1u32 << CHUNK_SHIFT } else { PAGE_ALIGN };
    let layout = |table_len: u32| -> Result<(u32, Vec<u32>, u32), &'static str> {
        let meta_end = index_offset + index_len + table_len;
        let start = (meta_end + align - 1) & !(align - 1);
        let mut cursor = start;
        let mut offsets = Vec::with_capacity(sorted.len());
        for (_, _, data) in &sorted {
            if data.is_empty() {
                offsets.push(0u32);
            } else {
                offsets.push(cursor);
                let end = cursor.checked_add(data.len() as u32).ok_or("bundle too large")?;
                cursor = (end + align - 1) & !(align - 1);
            }
        }
        Ok((start, offsets, cursor))
    };
    let mut table_len = 0u32;
    if chunked {
        loop {
            let (start, _, total) = layout(table_len)?;
            let need = 32 * ((total - start) >> CHUNK_SHIFT);
            if need == table_len {
                break;
            }
            table_len = need;
        }
    }
    let (payload_start, offsets, cursor) = layout(table_len)?;
    let table_offset = index_offset + index_len;
    let total_size = cursor;
    let mut out = alloc::vec![0u8; total_size as usize];
    out[0..8].copy_from_slice(MAGIC);
    out[8..12].copy_from_slice(&VERSION.to_le_bytes());
    out[12..16].copy_from_slice(&0u32.to_le_bytes());
    out[16..20].copy_from_slice(&(sorted.len() as u32).to_le_bytes());
    out[20..24].copy_from_slice(&index_offset.to_le_bytes());
    out[24..28].copy_from_slice(&index_len.to_le_bytes());
    out[28..32].copy_from_slice(&manifest_offset.to_le_bytes());
    out[32..36].copy_from_slice(&manifest_len.to_le_bytes());
    out[36..40].copy_from_slice(&entry_path_offset.to_le_bytes());
    out[40..44].copy_from_slice(&entry_path_len.to_le_bytes());
    out[44..48].copy_from_slice(&total_size.to_le_bytes());
    if chunked {
        out[12..16].copy_from_slice(&HDR_CHUNKED.to_le_bytes());
        out[48..52].copy_from_slice(&table_offset.to_le_bytes());
        out[52..56].copy_from_slice(&table_len.to_le_bytes());
        out[56..60].copy_from_slice(&CHUNK_SHIFT.to_le_bytes());
    }

    out[entry_path_offset as usize..entry_path_offset as usize + entrypoint.len()].copy_from_slice(entrypoint.as_bytes());
    if !manifest.is_empty() {
        out[manifest_offset as usize..manifest_offset as usize + manifest.len()].copy_from_slice(manifest.as_bytes());
    }

    let mut pos = index_offset as usize;
    for ((path, mode, data), &off) in sorted.iter().zip(offsets.iter()) {
        let flags = if mode & 0o111 != 0 { FLAG_EXEC } else { FLAG_REG };
        out[pos..pos + 2].copy_from_slice(&(path.len() as u16).to_le_bytes());
        out[pos + 2..pos + 4].copy_from_slice(&flags.to_le_bytes());
        out[pos + 4..pos + 8].copy_from_slice(&mode.to_le_bytes());
        out[pos + 8..pos + 12].copy_from_slice(&off.to_le_bytes());
        out[pos + 12..pos + 16].copy_from_slice(&(data.len() as u32).to_le_bytes());
        pos += 16;
        out[pos..pos + path.len()].copy_from_slice(path.as_bytes());
        pos += (path.len() + 3) & !3;
        if !data.is_empty() {
            out[off as usize..off as usize + data.len()].copy_from_slice(data);
        }
    }
    if chunked {
        for k in 0..(table_len / 32) as usize {
            let at = payload_start as usize + (k << CHUNK_SHIFT);
            let mut sha = Sha256::new();
            sha.update(&out[at..at + (1 << CHUNK_SHIFT)]);
            let t = table_offset as usize + 32 * k;
            out[t..t + 32].copy_from_slice(&sha.finish());
        }
    }
    Ok(out)
}

// The streaming hasher (BearSSL on the phone, plain Rust on a host).
#[path = "bundle_hash.rs"]
mod hash;
pub use hash::Sha256;

#[cfg(test)]
mod tests {
    use super::*;

    /// The SHA-256 instructions give the portable code's digest at every
    /// length around the block and padding edges, and for a whole chunk.
    #[cfg(all(target_arch = "aarch64", not(target_os = "none"), not(target_arch = "x86_64")))]
    #[test]
    fn sha2_instructions_match_the_portable_hash() {
        let data: Vec<u8> = (0..(1u32 << CHUNK_SHIFT) + 200).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
        let mut lengths: Vec<usize> = (0..=200).collect();
        lengths.extend([1 << CHUNK_SHIFT, (1 << CHUNK_SHIFT) + 55, (1 << CHUNK_SHIFT) + 56, (1 << CHUNK_SHIFT) + 200]);
        for n in lengths {
            let mut sha = Sha256::new();
            sha.update(&data[..n]);
            assert_eq!(sha2::digest(&data[..n]), sha.finish(), "length {n}");
        }
        // FIPS 180-2's "abc".
        assert_eq!(sha2::digest(b"abc")[..4], [0xba, 0x78, 0x16, 0xbf]);
    }

    #[test]
    fn round_trip_4k_aligned() {
        let raw = encode(
            "bin/browser",
            "net\naudio\n",
            &[
                ("bin/browser", 0o755, b"\x7fELFbrowser"),
                ("lib/libweb.so", 0o644, b"\x7fELFweb"),
                ("res/empty.txt", 0o644, b""),
            ],
        )
        .unwrap();
        assert!(is_bundle(&raw));
        let meta = parse_metadata(&raw).unwrap();
        assert_eq!(meta.entrypoint, "bin/browser");
        assert_eq!(meta.manifest, "net\naudio\n");
        assert_eq!(meta.files.len(), 3);
        for f in &meta.files {
            if f.len > 0 {
                assert_eq!(f.offset % PAGE_ALIGN, 0);
            }
        }
        let b = meta.files.iter().find(|f| f.path == "bin/browser").unwrap();
        assert_eq!(&raw[b.offset as usize..b.offset as usize + b.len as usize], b"\x7fELFbrowser");
    }

    #[test]
    fn rejects_traversal_and_unaligned() {
        assert!(!valid_rel_path("../etc/passwd"));
        assert!(!valid_rel_path("/bin/a"));
        assert!(!valid_rel_path("a//b"));
        let mut raw = encode("bin/a", "", &[("bin/a", 0o755, b"hi")]).unwrap();
        let meta = parse_header(&raw).unwrap();
        // Corrupt file offset to be unaligned (+1).
        let idx = meta.index_offset as usize;
        let off = u32_le(&raw, idx + 8) + 1;
        raw[idx + 8..idx + 12].copy_from_slice(&off.to_le_bytes());
        assert!(parse_metadata(&raw).is_err());
    }

    #[test]
    fn streaming_sha256_matches_nist() {
        let mut h = Sha256::new();
        h.update(b"ab");
        h.update(b"c");
        assert_eq!(
            h.finish(),
            [
                0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea,
                0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23,
                0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c,
                0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad,
            ]
        );
    }
}
