//! Plain tests over the shipped runtime/open/bundle.rs (included by
//! `#[path]`, with bundle_sealed.rs, bundle_hash.rs and bundle_sha2.rs).
//!
//! They cover what the Kani harnesses in tests/formal/src/kani_bundle.rs
//! could not: `parse_metadata` (string code Kani cannot unroll in time),
//! `check_chunk` on a whole chunk (SHA-256), and `bundle::sealed` (its lists
//! are thread-locals Kani cannot compile). The inputs are enumerated or come
//! from a fixed pseudo-random sequence, so every run is the same. The test
//! profile checks arithmetic overflow and slice bounds, so a test that ends
//! also shows no panic, overflow or out-of-bounds read on its inputs. That
//! is a test of the listed inputs, not a proof for all inputs.
//!
//! `usize` is 64 bits here. The 32-bit runtime is not covered.

extern crate alloc;

#[allow(dead_code, unexpected_cfgs)]
#[path = "../../../runtime/open/bundle.rs"]
mod bundle;

use bundle::{
    check_chunk, chunk_of, encode_with, parse_header, parse_metadata, sealed, valid_rel_path, BundleMeta, CHUNK_SHIFT,
    FLAG_EXEC, FLAG_REG, FLAG_SYMLINK, HDR_CHUNKED, HEADER_SIZE, MAX_BUNDLE, MAX_ENTRIES, MAX_METADATA, PAGE_ALIGN,
};

const CHUNK: u32 = 1 << CHUNK_SHIFT;

/// xorshift64*: a fixed sequence, the same on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }
}

/// Values at the edges of every check the parser makes.
const EDGES: &[u32] = &[
    0,
    1,
    2,
    3,
    4,
    15,
    16,
    20,
    31,
    32,
    63,
    64,
    65,
    68,
    84,
    88,
    100,
    511,
    512,
    513,
    4095,
    4096,
    4097,
    8192,
    65535,
    65536,
    65537,
    131072,
    196608,
    MAX_ENTRIES - 1,
    MAX_ENTRIES,
    MAX_ENTRIES + 1,
    MAX_METADATA - 1,
    MAX_METADATA,
    MAX_METADATA + 1,
    MAX_BUNDLE - 1,
    MAX_BUNDLE,
    MAX_BUNDLE + 1,
    0x7fff_ffff,
    0x8000_0000,
    u32::MAX - 65536,
    u32::MAX - 4096,
    u32::MAX - 64,
    u32::MAX - 1,
    u32::MAX,
];

/// Written apart from `valid_rel_path`, over bytes: what a path may be.
fn oracle_path(p: &[u8]) -> bool {
    std::str::from_utf8(p).is_ok()
        && !p.is_empty()
        && p.len() <= 512
        && !p.contains(&0)
        && p.split(|&b| b == b'/').all(|seg| !seg.is_empty() && seg != b"." && seg != b"..")
}

#[derive(Clone)]
struct Rec {
    path: Vec<u8>,
    flags: u16,
    mode: u32,
    len: u32,
}

/// An honest metadata prefix built by hand (not by `encode`, so it can hold
/// paths `encode` refuses, and symlinks). Returns the bytes up to the end of
/// the metadata. The chunk table is zeros: `parse_metadata` does not hash.
fn build(entry: &[u8], manifest: &[u8], recs: &[Rec], chunked: bool) -> Vec<u8> {
    let entry_off = HEADER_SIZE as u32;
    let manifest_off = (entry_off + entry.len() as u32 + 3) & !3;
    let index_off = (manifest_off + manifest.len() as u32 + 3) & !3;
    let index_len: u32 = recs.iter().map(|r| 16 + ((r.path.len() as u32 + 3) & !3)).sum();
    let align = if chunked { CHUNK } else { PAGE_ALIGN };
    let payload: u32 = recs.iter().map(|r| (r.len + align - 1) & !(align - 1)).sum();
    let table_len = if chunked { 32 * (payload >> CHUNK_SHIFT) } else { 0 };
    let table_off = index_off + index_len;
    let meta_end = table_off + table_len;
    let start = (meta_end + align - 1) & !(align - 1);
    let mut out = vec![0u8; meta_end as usize];
    out[..8].copy_from_slice(bundle::MAGIC);
    let put = |out: &mut Vec<u8>, at: usize, v: u32| out[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut out, 8, bundle::VERSION);
    put(&mut out, 12, if chunked { HDR_CHUNKED } else { 0 });
    put(&mut out, 16, recs.len() as u32);
    put(&mut out, 20, index_off);
    put(&mut out, 24, index_len);
    put(&mut out, 28, manifest_off);
    put(&mut out, 32, manifest.len() as u32);
    put(&mut out, 36, entry_off);
    put(&mut out, 40, entry.len() as u32);
    put(&mut out, 44, start + payload);
    if chunked {
        put(&mut out, 48, table_off);
        put(&mut out, 52, table_len);
        put(&mut out, 56, CHUNK_SHIFT);
    }
    out[entry_off as usize..entry_off as usize + entry.len()].copy_from_slice(entry);
    out[manifest_off as usize..manifest_off as usize + manifest.len()].copy_from_slice(manifest);
    let mut pos = index_off as usize;
    let mut cursor = start;
    for r in recs {
        out[pos..pos + 2].copy_from_slice(&(r.path.len() as u16).to_le_bytes());
        out[pos + 2..pos + 4].copy_from_slice(&r.flags.to_le_bytes());
        put(&mut out, pos + 4, r.mode);
        put(&mut out, pos + 8, if r.len > 0 { cursor } else { 0 });
        put(&mut out, pos + 12, r.len);
        pos += 16;
        out[pos..pos + r.path.len()].copy_from_slice(&r.path);
        pos += (r.path.len() + 3) & !3;
        cursor += (r.len + align - 1) & !(align - 1);
    }
    out
}

/// What every accepted metadata promises about the input it came from.
fn assert_meta_in_bounds(meta: &BundleMeta, data: &[u8]) {
    let h = &meta.header;
    assert_eq!(parse_header(data).as_ref(), Ok(h));
    let end = h.metadata_end().expect("accepted header has an end");
    assert!(end >= HEADER_SIZE as u32 && end <= MAX_METADATA && end <= h.total_size && h.total_size <= MAX_BUNDLE);
    assert!(data.len() >= end as usize);
    assert!(h.entry_count >= 1 && h.entry_count <= MAX_ENTRIES);
    assert_eq!(meta.files.len(), h.entry_count as usize);
    // The entrypoint and the manifest are the input's bytes.
    let ep = h.entry_path_offset as usize;
    assert_eq!(meta.entrypoint.as_bytes(), &data[ep..ep + h.entry_path_len as usize]);
    assert!(oracle_path(meta.entrypoint.as_bytes()));
    let m = h.manifest_offset as usize;
    if h.manifest_len > 0 {
        assert_eq!(meta.manifest.as_bytes(), &data[m..m + h.manifest_len as usize]);
    } else {
        assert!(meta.manifest.is_empty());
    }
    assert!(meta.files.iter().any(|f| f.path == meta.entrypoint));
    let mut index_bytes = 0u64;
    for f in &meta.files {
        assert!(oracle_path(f.path.as_bytes()), "path {:?}", f.path);
        assert_eq!(f.mode & !0o777, 0o100000);
        index_bytes += 16 + ((f.path.len() as u64 + 3) & !3);
        if f.len > 0 {
            assert!(f.offset >= end);
            assert!(f.offset as u64 + f.len as u64 <= h.total_size as u64);
            if f.flags != FLAG_SYMLINK {
                assert_eq!(f.offset % PAGE_ALIGN, 0);
            }
            if h.chunked() {
                // Both ends of the file lie in chunks that have a table entry.
                assert_eq!(f.offset % CHUNK, 0);
                let first = chunk_of(h, f.offset).expect("first byte in a chunk");
                let last = chunk_of(h, f.offset + (f.len - 1)).expect("last byte in a chunk");
                assert!(first <= last && 32 * last as u64 + 32 <= h.chunk_table_len as u64);
                assert!(h.chunk_table_offset as u64 + 32 * last as u64 + 32 <= end as u64);
            }
        }
    }
    // The records fill the index exactly.
    assert_eq!(index_bytes, h.index_len as u64);
}

fn sample_recs() -> Vec<Rec> {
    vec![
        Rec { path: b"bin/app".to_vec(), flags: FLAG_EXEC, mode: 0o755, len: 70_000 },
        Rec { path: b"lib/libweb.so".to_vec(), flags: FLAG_REG, mode: 0o644, len: 5_000 },
        Rec { path: b"lib/link".to_vec(), flags: FLAG_SYMLINK, mode: 0o777, len: 9 },
        Rec { path: b"res/empty".to_vec(), flags: FLAG_REG, mode: 0o644, len: 0 },
    ]
}

/// The hand builder's honest output is accepted and read back field by field.
#[test]
fn honest_metadata_is_accepted_and_read_back() {
    for chunked in [false, true] {
        let recs = sample_recs();
        let data = build(b"bin/app", b"net\naudio\n", &recs, chunked);
        let meta = parse_metadata(&data).expect("honest metadata");
        assert_meta_in_bounds(&meta, &data);
        assert_eq!(meta.entrypoint, "bin/app");
        assert_eq!(meta.manifest, "net\naudio\n");
        assert_eq!(meta.header.chunked(), chunked);
        for (f, r) in meta.files.iter().zip(&recs) {
            assert_eq!((f.path.as_bytes(), f.flags, f.len), (&r.path[..], r.flags, r.len));
            assert_eq!(f.mode, 0o100000 | r.mode);
        }
        // Files do not overlap each other.
        let mut spans: Vec<(u32, u32)> = meta.files.iter().filter(|f| f.len > 0).map(|f| (f.offset, f.offset + f.len)).collect();
        spans.sort();
        assert!(spans.windows(2).all(|w| w[0].1 <= w[1].0));
    }
}

/// Every length of input: short of the metadata's end is refused, and the
/// bytes after the end do not change the answer.
#[test]
fn every_truncation_is_refused_and_the_tail_is_not_read() {
    for chunked in [false, true] {
        let data = build(b"bin/app", b"net\n", &sample_recs(), chunked);
        let whole = parse_metadata(&data).expect("honest metadata");
        for n in 0..data.len() {
            assert!(parse_metadata(&data[..n]).is_err(), "accepted {n} of {} bytes", data.len());
        }
        for extra in [1usize, 3, 64, 5000] {
            for fill in [0u8, 0xff] {
                let mut longer = data.clone();
                longer.resize(data.len() + extra, fill);
                assert_eq!(parse_metadata(&longer).as_ref(), Ok(&whole));
            }
        }
    }
}

/// Every single byte of real metadata set to each of nine values, and every
/// 4-byte word on a 4-byte boundary set to each edge value: no panic, and
/// whatever is still accepted keeps every promise.
#[test]
fn every_one_byte_and_one_word_change_keeps_the_promises() {
    let (mut accepted, mut refused) = (0u32, 0u32);
    for chunked in [false, true] {
        let data = build(b"bin/app", b"net\n", &sample_recs(), chunked);
        for at in 0..data.len() {
            let was = data[at];
            for v in [0, 1, b'/', b'.', 0x7f, 0x80, 0xff, was ^ 1, was ^ 0x80, was.wrapping_add(1), was.wrapping_sub(1)] {
                let mut d = data.clone();
                d[at] = v;
                match parse_metadata(&d) {
                    Ok(meta) => {
                        assert_meta_in_bounds(&meta, &d);
                        accepted += 1;
                    }
                    Err(_) => refused += 1,
                }
            }
        }
        for at in (0..data.len() - 3).step_by(2) {
            for &v in EDGES {
                let mut d = data.clone();
                d[at..at + 4].copy_from_slice(&v.to_le_bytes());
                match parse_metadata(&d) {
                    Ok(meta) => {
                        assert_meta_in_bounds(&meta, &d);
                        accepted += 1;
                    }
                    Err(_) => refused += 1,
                }
            }
        }
    }
    // Both answers were seen, so the checks above ran.
    assert!(accepted > 500 && refused > 5000, "accepted {accepted}, refused {refused}");
}

/// Every pair of header words set to every pair of edge values (12 words,
/// 45 values each: about 134,000 headers for each of the two bundles), on
/// metadata that is otherwise real.
#[test]
fn every_pair_of_header_words_keeps_the_promises() {
    let (mut accepted, mut refused) = (0u32, 0u32);
    for chunked in [false, true] {
        let data = build(b"bin/app", b"net\n", &sample_recs(), chunked);
        let words: Vec<usize> = (12..60).step_by(4).collect();
        for (i, &a) in words.iter().enumerate() {
            for &b in &words[i + 1..] {
                for &va in EDGES {
                    for &vb in EDGES {
                        let mut d = data.clone();
                        d[a..a + 4].copy_from_slice(&va.to_le_bytes());
                        d[b..b + 4].copy_from_slice(&vb.to_le_bytes());
                        match parse_metadata(&d) {
                            Ok(meta) => {
                                assert_meta_in_bounds(&meta, &d);
                                accepted += 1;
                            }
                            Err(_) => refused += 1,
                        }
                    }
                }
            }
        }
    }
    assert!(accepted > 0 && refused > 100_000, "accepted {accepted}, refused {refused}");
}

/// Every pair of words of one index record (path length and flags, mode,
/// offset, length) set to every pair of edge values.
#[test]
fn every_pair_of_record_words_keeps_the_promises() {
    let (mut accepted, mut refused) = (0u32, 0u32);
    for chunked in [false, true] {
        let data = build(b"bin/app", b"", &sample_recs(), chunked);
        let index = parse_header(&data).unwrap().index_offset as usize;
        // The first record is 16 + 8 bytes; the second starts after it.
        for rec in [index, index + 24] {
            for a in [0usize, 4, 8, 12] {
                for b in [0usize, 4, 8, 12] {
                    if a >= b {
                        continue;
                    }
                    for &va in EDGES {
                        for &vb in EDGES {
                            let mut d = data.clone();
                            d[rec + a..rec + a + 4].copy_from_slice(&va.to_le_bytes());
                            d[rec + b..rec + b + 4].copy_from_slice(&vb.to_le_bytes());
                            match parse_metadata(&d) {
                                Ok(meta) => {
                                    assert_meta_in_bounds(&meta, &d);
                                    accepted += 1;
                                }
                                Err(_) => refused += 1,
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(accepted > 0 && refused > 10_000, "accepted {accepted}, refused {refused}");
}

/// Every path of 1 to 3 bytes over an alphabet that holds each thing the
/// path rule looks at ('/', '.', NUL, a letter, and the bytes of valid and
/// broken UTF-8), as the entrypoint and as the one file's path: 399 * 399
/// inputs. Accepted exactly when both are valid paths and are equal.
#[test]
fn every_short_path_is_accepted_exactly_when_valid() {
    let alphabet = [b'a', b'/', b'.', 0u8, 0x80, 0xc3, 0xa9];
    let mut paths: Vec<Vec<u8>> = Vec::new();
    for &a in &alphabet {
        paths.push(vec![a]);
        for &b in &alphabet {
            paths.push(vec![a, b]);
            for &c in &alphabet {
                paths.push(vec![a, b, c]);
            }
        }
    }
    assert_eq!(paths.len(), 399);
    let mut accepted = 0;
    for entry in &paths {
        // The rule itself, against the oracle written apart from it.
        if let Ok(text) = std::str::from_utf8(entry) {
            assert_eq!(valid_rel_path(text), oracle_path(entry), "path {entry:?}");
        }
        for path in &paths {
            let rec = Rec { path: path.clone(), flags: FLAG_REG, mode: 0o644, len: 1 };
            let data = build(entry, b"", &[rec], false);
            let want = oracle_path(entry) && entry == path;
            match parse_metadata(&data) {
                Ok(meta) => {
                    assert!(want, "accepted entry {entry:?} path {path:?}");
                    assert_meta_in_bounds(&meta, &data);
                    accepted += 1;
                }
                Err(_) => assert!(!want, "refused entry {entry:?} path {path:?}"),
            }
        }
    }
    assert!(accepted > 10);
}

/// The longest path is 512 bytes; 513 is refused, as an entrypoint and as a
/// file. A path length that says more than the index holds is refused.
#[test]
fn path_length_edges() {
    for (n, ok) in [(1usize, true), (511, true), (512, true), (513, false), (600, false)] {
        let path = vec![b'p'; n];
        let rec = Rec { path: path.clone(), flags: FLAG_REG, mode: 0o644, len: 0 };
        let data = build(&path, b"", &[rec.clone()], false);
        assert_eq!(parse_metadata(&data).is_ok(), ok, "entrypoint and file of {n} bytes");
        // A short entrypoint beside a long file path.
        let short = Rec { path: b"a".to_vec(), flags: FLAG_REG, mode: 0o644, len: 0 };
        let data = build(b"a", b"", &[short, rec], false);
        assert_eq!(parse_metadata(&data).is_ok(), ok, "file of {n} bytes");
    }
    // The last record's path length says 0xffff.
    let data = build(b"a", b"", &[Rec { path: b"a".to_vec(), flags: 0, mode: 0, len: 0 }], false);
    let index = parse_header(&data).unwrap().index_offset as usize;
    let mut d = data.clone();
    d[index..index + 2].copy_from_slice(&0xffffu16.to_le_bytes());
    assert!(parse_metadata(&d).is_err());
}

/// 400,000 inputs from a fixed sequence: honest metadata with one to four
/// records and paths from a list of valid and invalid ones, then none, one,
/// two or three changes (a word set to an edge value, a byte set, the input
/// cut short, two regions made to overlap). An unchanged input is accepted
/// exactly when the oracle says so; a changed one keeps every promise if it
/// is still accepted.
#[test]
fn fixed_sequence_of_hostile_metadata() {
    let names: &[&[u8]] = &[
        b"a",
        b"bin/a",
        b"lib/x.so",
        b"a/b/c/d",
        "caf\u{e9}".as_bytes(),
        b"...",
        b"a.",
        b"a/",
        b"/a",
        b"..",
        b".",
        b"a//b",
        b"a/./b",
        b"a/../b",
        b"\xff",
        b"a\0",
        b"\xc3",
    ];
    let lens = [0u32, 0, 1, 9, 4096, 4097, 65536, 70_000, 131_072];
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut accepted, mut accepted_changed, mut refused) = (0u32, 0u32, 0u32);
    for _ in 0..400_000 {
        let n = 1 + rng.below(4);
        let mut recs = Vec::new();
        for _ in 0..n {
            // Mostly valid names, so that many inputs are accepted.
            let path = if rng.below(8) == 0 { rng.pick(names) } else { names[rng.below(5)] }.to_vec();
            recs.push(Rec { path, flags: rng.pick(&[0u16, 1, 2, 2, 3, 0xffff]), mode: rng.next() as u32, len: rng.pick(&lens) });
        }
        let entry = if rng.below(8) == 0 { rng.pick(names).to_vec() } else { recs[rng.below(n)].path.clone() };
        let manifest: &[u8] = rng.pick(&[&b""[..], b"net\n", b"\xff\xfe", b"a"]);
        let chunked = rng.below(3) == 0;
        let mut data = build(&entry, manifest, &recs, chunked);
        let honest_ok = oracle_path(&entry)
            && recs.iter().all(|r| oracle_path(&r.path))
            && recs.iter().any(|r| r.path == entry)
            && std::str::from_utf8(manifest).is_ok();
        let changes = rng.below(4);
        for _ in 0..changes {
            match rng.below(8) {
                0..=3 => {
                    let at = rng.below(data.len() - 3);
                    let v = rng.pick(EDGES);
                    data[at..at + 4].copy_from_slice(&v.to_le_bytes());
                }
                4 | 5 => {
                    let at = rng.below(data.len());
                    let any = rng.next() as u8;
                    data[at] = rng.pick(&[0u8, 1, b'/', b'.', 0x80, 0xff, any]);
                }
                6 => {
                    let n = rng.below(data.len() + 1);
                    data.truncate(n.max(4));
                }
                _ => {
                    // Point one region's offset at another region's.
                    let from = rng.pick(&[20usize, 28, 36, 48]);
                    let to = rng.pick(&[20usize, 28, 36, 48]);
                    if data.len() >= 64 {
                        let word = [data[from], data[from + 1], data[from + 2], data[from + 3]];
                        data[to..to + 4].copy_from_slice(&word);
                    }
                }
            }
        }
        match parse_metadata(&data) {
            Ok(meta) => {
                assert_meta_in_bounds(&meta, &data);
                if changes == 0 {
                    assert!(honest_ok);
                    accepted += 1;
                } else {
                    accepted_changed += 1;
                }
            }
            Err(_) => {
                assert!(changes > 0 || !honest_ok, "honest metadata refused");
                refused += 1;
            }
        }
    }
    assert!(accepted > 20_000 && accepted_changed > 5_000 && refused > 100_000, "{accepted} {accepted_changed} {refused}");
}

fn pattern(len: usize, seed: u32) -> Vec<u8> {
    (0..len as u32).map(|i| (i.wrapping_mul(2654435761).wrapping_add(seed) >> 11) as u8).collect()
}

fn sample_files() -> Vec<(&'static str, u32, Vec<u8>)> {
    vec![
        ("bin/app", 0o755, pattern(70_000, 1)),
        ("lib/libweb.so", 0o644, pattern(5_000, 2)),
        ("res/big.dat", 0o600, pattern(200_000, 3)),
        ("res/empty", 0o644, Vec::new()),
    ]
}

fn encoded(chunked: bool) -> Vec<u8> {
    let files = sample_files();
    let inputs: Vec<(&str, u32, &[u8])> = files.iter().map(|(p, m, d)| (*p, *m, &d[..])).collect();
    encode_with("bin/app", "net\naudio\n", &inputs, chunked).expect("encode")
}

/// What `encode` writes, `parse_metadata` reads back, and encoding what was
/// read back gives the same bytes again.
#[test]
fn an_encoded_bundle_round_trips() {
    for chunked in [false, true] {
        let raw = encoded(chunked);
        let meta = parse_metadata(&raw).expect("encoded bundle");
        assert_meta_in_bounds(&meta, &raw);
        assert_eq!(meta.header.total_size as usize, raw.len());
        assert_eq!(meta.entrypoint, "bin/app");
        assert_eq!(meta.manifest, "net\naudio\n");
        let files = sample_files();
        assert_eq!(meta.files.len(), files.len());
        for (f, (path, mode, bytes)) in meta.files.iter().zip(&files) {
            assert_eq!(&f.path, path);
            assert_eq!(f.mode, 0o100000 | mode);
            assert_eq!(f.flags, if mode & 0o111 != 0 { FLAG_EXEC } else { FLAG_REG });
            assert_eq!(&raw[f.offset as usize..f.offset as usize + f.len as usize], &bytes[..]);
        }
        // Only the metadata prefix is needed.
        let end = meta.header.metadata_end().unwrap() as usize;
        assert_eq!(parse_metadata(&raw[..end]).as_ref(), Ok(&meta));
        // Back to the same bytes.
        let again: Vec<(&str, u32, &[u8])> = meta
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.mode & 0o777, &raw[f.offset as usize..f.offset as usize + f.len as usize]))
            .collect();
        assert_eq!(encode_with(&meta.entrypoint, &meta.manifest, &again, chunked).expect("encode again"), raw);
    }
}

/// `check_chunk` on whole chunks, where the SHA-256 runs: every chunk of an
/// encoded bundle matches its own table entry and no other, and a chunk with
/// any one of 64 sampled bytes changed does not match.
#[test]
fn a_chunk_matches_only_its_own_table_entry() {
    let raw = encoded(true);
    let h = parse_header(&raw).unwrap();
    let meta = &raw[..h.metadata_end().unwrap() as usize];
    let start = h.payload_start().unwrap() as usize;
    let chunks = (raw.len() - start) >> CHUNK_SHIFT;
    assert_eq!(chunks as u32 * 32, h.chunk_table_len);
    assert!(chunks >= 6);
    let chunk = |k: usize| &raw[start + (k << CHUNK_SHIFT)..start + ((k + 1) << CHUNK_SHIFT)];
    for k in 0..chunks {
        assert_eq!(chunk_of(&h, (start + (k << CHUNK_SHIFT)) as u32), Some(k as u32));
        assert_eq!(chunk_of(&h, (start + ((k + 1) << CHUNK_SHIFT) - 1) as u32), Some(k as u32));
        for other in 0..chunks {
            // Two chunks of the same bytes (zero padding) share a hash.
            let same = chunk(k) == chunk(other);
            assert_eq!(check_chunk(&h, meta, other as u32, chunk(k)), same, "chunk {k} against entry {other}");
        }
        let mut bad = chunk(k).to_vec();
        for i in 0..64 {
            let at = (i * 1031 + k * 7) % bad.len();
            bad[at] ^= 1 << (i % 8);
            assert!(!check_chunk(&h, meta, k as u32, &bad), "chunk {k} with byte {at} changed");
            bad[at] ^= 1 << (i % 8);
        }
        // Not one whole chunk.
        assert!(!check_chunk(&h, meta, k as u32, &chunk(k)[..65535]));
        let mut long = chunk(k).to_vec();
        long.push(0);
        assert!(!check_chunk(&h, meta, k as u32, &long));
    }
    // No entry for a chunk past the table, for any k, and no overflow.
    for k in [chunks as u32, chunks as u32 + 1, 1 << 16, 1 << 27, u32::MAX - 1, u32::MAX] {
        assert!(!check_chunk(&h, meta, k, chunk(0)), "chunk number {k}");
    }
    // The table cut short: the entry is not all there.
    let table = h.chunk_table_offset as usize;
    for cut in [0, 63, table, table + 31, meta.len() - 1] {
        assert!(!check_chunk(&h, &meta[..cut], (chunks - 1) as u32, chunk(chunks - 1)), "metadata of {cut} bytes");
    }
    // A bundle that is not chunked has nothing to match.
    let plain = encoded(false);
    let ph = parse_header(&plain).unwrap();
    assert!(!check_chunk(&ph, &plain, 0, chunk(0)));
    assert_eq!(chunk_of(&ph, 0), None);
}

/// Every bit of one table entry: the chunk no longer matches.
#[test]
fn a_changed_table_entry_does_not_match() {
    let raw = encoded(true);
    let h = parse_header(&raw).unwrap();
    let mut meta = raw[..h.metadata_end().unwrap() as usize].to_vec();
    let start = h.payload_start().unwrap() as usize;
    let data = &raw[start..start + (1 << CHUNK_SHIFT)];
    let table = h.chunk_table_offset as usize;
    for bit in 0..256 {
        meta[table + bit / 8] ^= 1 << (bit % 8);
        assert!(!check_chunk(&h, &meta, 0, data), "bit {bit}");
        meta[table + bit / 8] ^= 1 << (bit % 8);
    }
    assert!(check_chunk(&h, &meta, 0, data));
}

const FIRST: u32 = 4096;

/// `sealed`: a mounted chunked bundle. `widen` gives whole chunks inside
/// the payload that hold the bytes asked for; `check` accepts exactly the
/// bundle's own chunks at their own place.
#[test]
fn sealed_widen_and_check_follow_the_table() {
    let raw = encoded(true);
    let h = parse_header(&raw).unwrap();
    let start = u64::from(h.payload_start().unwrap());
    let total = raw.len() as u64;
    let chunk = u64::from(CHUNK);
    assert!(!sealed::checked(FIRST));
    // Nothing mounted: nothing to check against.
    assert!(sealed::check(FIRST, start, &raw[start as usize..(start + chunk) as usize]));
    assert_eq!(sealed::widen(FIRST, start, 1), None);
    sealed::register("sample", FIRST, &raw);
    assert!(sealed::checked(FIRST) && !sealed::gone(FIRST));
    assert_eq!(sealed::meta_info(FIRST), Some((h.metadata_end().unwrap() as usize, start as u32)));

    let places = [0, 1, 64, start - 1, start, start + 1, start + chunk - 1, start + chunk, start + 3 * chunk + 17, total - chunk, total - 1];
    let lens = [0u64, 1, 2, 4096, chunk - 1, chunk, chunk + 1, 3 * chunk, total];
    for &abs in &places {
        for &len in &lens {
            let (a, z) = sealed::widen(FIRST, abs, len).expect("mounted");
            assert!(a % chunk == 0 && z % chunk == 0 && a < z, "widen({abs}, {len}) = ({a}, {z})");
            assert!(a >= start && z <= total, "widen({abs}, {len}) = ({a}, {z}) leaves the payload");
            // Every payload byte asked for is inside.
            let (lo, hi) = (abs.max(start), (abs + len.max(1)).min(total));
            if lo < hi {
                assert!(a <= lo && hi <= z, "widen({abs}, {len}) = ({a}, {z})");
            }
            let bytes = &raw[a as usize..z as usize];
            assert!(sealed::check(FIRST, a, bytes));
            // The same bytes one chunk along are not that chunk's bytes,
            // unless the two chunks are equal.
            if z + chunk <= total && bytes != &raw[(a + chunk) as usize..(z + chunk) as usize] {
                assert!(!sealed::check(FIRST, a + chunk, bytes));
            }
            let mut bad = bytes.to_vec();
            let at = (abs as usize * 31 + len as usize) % bad.len();
            bad[at] ^= 0x40;
            assert!(!sealed::check(FIRST, a, &bad));
        }
    }
    // Not on a chunk, in the metadata, empty, part of a chunk, past the end.
    let one = &raw[start as usize..(start + chunk) as usize];
    assert!(!sealed::check(FIRST, start + 1, one));
    assert!(!sealed::check(FIRST, start - chunk.min(start), one));
    assert!(!sealed::check(FIRST, 0, one));
    assert!(!sealed::check(FIRST, start, &[]));
    assert!(!sealed::check(FIRST, start, &one[..4096]));
    assert!(!sealed::check(FIRST, total, one));
    assert!(!sealed::check(FIRST, total - chunk, &raw[(total - 2 * chunk) as usize..]));
    assert!(!sealed::check(FIRST, u64::MAX, one));
    assert!(!sealed::check(FIRST, u64::MAX & !(chunk - 1), one));

    // Unmounted: every check fails from now on, and nothing is widened.
    sealed::forget("sample");
    assert!(sealed::gone(FIRST) && sealed::checked(FIRST));
    assert!(!sealed::check(FIRST, start, one));
    assert_eq!(sealed::widen(FIRST, start, 1), None);
    assert_eq!(sealed::meta_info(FIRST), None);
    // Mounted again at the same place: checked against the new table.
    sealed::register("sample", FIRST, &raw);
    assert!(!sealed::gone(FIRST) && sealed::check(FIRST, start, one));
    sealed::forget("sample");
}

/// `sealed::widen` past the end of the bundle. The span it gives is one
/// chunk that is not in the bundle; `check` refuses whatever is read there.
#[test]
fn sealed_widen_past_the_end_is_refused_by_check() {
    let raw = encoded(true);
    let total = raw.len() as u64;
    let chunk = u64::from(CHUNK);
    sealed::register("sample", FIRST, &raw);
    for abs in [total, total + 1, total + chunk, 1 << 32, 1 << 40] {
        let (a, z) = sealed::widen(FIRST, abs, 1).expect("mounted");
        assert!(a >= total && z == a + chunk);
        assert!(!sealed::check(FIRST, a, &raw[raw.len() - chunk as usize..]), "check at {a}");
    }
    sealed::forget("sample");
}

/// `sealed::widen` adds a place and a length, and a chunk to the place it
/// starts at. No place or length makes a sum overflow (the tests are built
/// with overflow checks, so a sum that did would fail here): a place past the
/// bundle gives one chunk that is not in it, which `check` refuses.
#[test]
fn sealed_widen_does_not_overflow() {
    let raw = encoded(true);
    let h = parse_header(&raw).unwrap();
    let start = u64::from(h.payload_start().unwrap());
    let total = raw.len() as u64;
    let chunk = u64::from(CHUNK);
    sealed::register("sample", FIRST, &raw);
    let one = &raw[start as usize..(start + chunk) as usize];
    let lens = [0, 1, chunk, total, u64::MAX - 1, u64::MAX];
    for abs in [total, 1 << 32, 1 << 63, u64::MAX - 2 * chunk, u64::MAX - chunk - 1, u64::MAX - chunk, u64::MAX - chunk + 1, u64::MAX - 1, u64::MAX] {
        for len in lens {
            let (a, z) = sealed::widen(FIRST, abs, len).expect("mounted");
            assert!(a >= total && a % chunk == 0 && z == a + chunk, "widen({abs}, {len}) = ({a}, {z})");
            assert!(!sealed::check(FIRST, a, one), "check at {a}");
        }
    }
    // A length that does not fit, from a place inside: up to the end.
    for abs in [0, start, start + 1, total - 1] {
        for len in [u64::MAX - abs - 1, u64::MAX - abs, u64::MAX] {
            let (a, z) = sealed::widen(FIRST, abs, len).expect("mounted");
            assert_eq!((a, z), ((abs.max(start)) & !(chunk - 1), total), "widen({abs}, {len})");
        }
    }
    sealed::forget("sample");
}

/// `sealed::check` takes the chunk number whole. It once cut it to 32 bits,
/// so a place 2^48 bytes past chunk 0 was checked as chunk 0.
#[test]
fn sealed_check_refuses_a_place_past_the_table() {
    let raw = encoded(true);
    let h = parse_header(&raw).unwrap();
    let start = u64::from(h.payload_start().unwrap());
    let total = raw.len() as u64;
    let chunk = 1u64 << CHUNK_SHIFT;
    sealed::register("sample", FIRST, &raw);
    let one = &raw[start as usize..(start + chunk) as usize];
    assert!(sealed::check(FIRST, start, one));
    // Chunk number 2^32 is far past the table, but its low 32 bits are 0.
    let far = start + (1u64 << (32 + CHUNK_SHIFT));
    assert!(!sealed::check(FIRST, far, one), "byte {far} checked as chunk 0");
    // Every chunk's own bytes, offered any number of times 2^32 chunks on.
    let mut k = 0;
    while start + (k + 1) * chunk <= total {
        let bytes = &raw[(start + k * chunk) as usize..(start + (k + 1) * chunk) as usize];
        assert!(sealed::check(FIRST, start + k * chunk, bytes));
        for turn in [1u64, 2, 255, (1 << (32 - CHUNK_SHIFT)) - 1] {
            assert!(!sealed::check(FIRST, start + k * chunk + (turn << (32 + CHUNK_SHIFT)), bytes), "chunk {k}, turn {turn}");
        }
        k += 1;
    }
    assert!(k > 1);
    // Two chunks offered at the last chunk number of 32 bits: the second
    // has no number, and the sum of the two is not left to wrap.
    let two = &raw[start as usize..(start + 2 * chunk) as usize];
    assert!(!sealed::check(FIRST, start + (u64::from(u32::MAX) << CHUNK_SHIFT), two));
    sealed::forget("sample");
}

/// A bundle that is not chunked, and bytes that are not a bundle, are not
/// mounted: nothing is checked and nothing is widened.
#[test]
fn sealed_does_not_mount_what_is_not_chunked() {
    let plain = encoded(false);
    sealed::register("plain", FIRST, &plain);
    assert!(!sealed::checked(FIRST));
    assert_eq!(sealed::widen(FIRST, 0, 1), None);
    sealed::register("junk", FIRST + 1, b"not a bundle");
    assert!(!sealed::checked(FIRST + 1));
    // Chunked, but cut short of its metadata's end.
    let raw = encoded(true);
    let end = parse_header(&raw).unwrap().metadata_end().unwrap() as usize;
    sealed::register("short", FIRST + 2, &raw[..end - 1]);
    assert!(!sealed::checked(FIRST + 2));
    // Exactly the metadata is enough.
    sealed::register("short", FIRST + 2, &raw[..end]);
    assert!(sealed::checked(FIRST + 2));
    sealed::forget("short");
}

/// `sealed::read_meta_slice` for every offset and a set of lengths: the
/// bundle's own bytes up to the payload (metadata, then zeros), never more
/// than asked and never past the payload's start.
#[test]
fn sealed_read_meta_slice_stays_before_the_payload() {
    let raw = encoded(true);
    let start = u64::from(parse_header(&raw).unwrap().payload_start().unwrap());
    sealed::register("sample", FIRST, &raw);
    let lens = [0usize, 1, 2, 63, 64, 65, 4096, start as usize - 1, start as usize, start as usize + 1, usize::MAX];
    for offset in (0..start + 3).chain([start + (1 << 20), u64::MAX - 1, u64::MAX]) {
        for &len in &lens {
            let got = sealed::read_meta_slice(FIRST, offset, len).expect("mounted");
            let want = if offset >= start { 0 } else { ((start - offset) as usize).min(len) };
            assert_eq!(got.len(), want, "offset {offset} len {len}");
            if want > 0 {
                assert_eq!(got, &raw[offset as usize..offset as usize + want], "offset {offset} len {len}");
            }
        }
    }
    sealed::forget("sample");
    assert_eq!(sealed::read_meta_slice(FIRST, 0, 1), None);
}

/// `sealed::program_id`: only for a span of whole table entries inside the
/// bundle, and it changes with the length and with the place.
#[test]
fn sealed_program_id_names_only_spans_inside_the_table() {
    let raw = encoded(true);
    let meta = parse_metadata(&raw).unwrap();
    let start = meta.header.payload_start().unwrap();
    let total = meta.header.total_size;
    sealed::register("sample", FIRST, &raw);
    let mut ids = Vec::new();
    for f in meta.files.iter().filter(|f| f.len > 0) {
        let id = sealed::program_id(FIRST, f.offset, f.len).expect("a file of the bundle");
        assert_ne!(sealed::program_id(FIRST, f.offset, f.len - 1), Some(id));
        ids.push(id);
    }
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 3);
    for &offset in EDGES.iter().chain(&[start, start - CHUNK, start + CHUNK, total - CHUNK, total]) {
        for &len in EDGES.iter().chain(&[CHUNK, total - start, total]) {
            let inside = len > 0 && offset % CHUNK == 0 && offset >= start && offset as u64 + len as u64 <= total as u64;
            assert_eq!(sealed::program_id(FIRST, offset, len).is_some(), inside, "offset {offset} len {len}");
        }
    }
    assert_eq!(sealed::program_id(FIRST + 1, start, 1), None);
    sealed::forget("sample");
    assert_eq!(sealed::program_id(FIRST, start, 1), None);
}

/// The kept chunks: at most `KEPT`, the oldest dropped first, a chunk asked
/// for again becomes the latest, and unmounting a bundle drops its chunks.
#[test]
fn sealed_keeps_at_most_kept_chunks() {
    let raw = encoded(true);
    sealed::register("sample", FIRST, &raw);
    let n = sealed::KEPT as u64;
    for i in 0..n {
        sealed::keep(FIRST, i << CHUNK_SHIFT, vec![i as u8; 8]);
    }
    // Chunk 0 is asked for, so chunk 1 is now the oldest.
    assert_eq!(sealed::kept_chunk(FIRST, 0), Some(&[0u8; 8][..]));
    for i in n..n + 5 {
        sealed::keep(FIRST, i << CHUNK_SHIFT, vec![i as u8; 8]);
    }
    assert!(sealed::kept_chunk(FIRST, 0).is_some());
    for i in 1..=5 {
        assert!(sealed::kept_chunk(FIRST, i << CHUNK_SHIFT).is_none(), "chunk {i} still kept");
    }
    let mut kept = 0;
    for i in 0..n + 5 {
        if let Some(bytes) = sealed::kept_chunk(FIRST, i << CHUNK_SHIFT) {
            assert_eq!(bytes, &[i as u8; 8][..]);
            kept += 1;
        }
    }
    assert_eq!(kept, sealed::KEPT);
    // Another bundle's chunk at the same byte is another chunk.
    assert!(sealed::kept_chunk(FIRST + 1, 0).is_none());
    // Kept again with new bytes: the new bytes, once.
    sealed::keep(FIRST, 0, vec![0xee; 4]);
    assert_eq!(sealed::kept_chunk(FIRST, 0), Some(&[0xeeu8; 4][..]));
    sealed::forget("sample");
    for i in 0..n + 5 {
        assert!(sealed::kept_chunk(FIRST, i << CHUNK_SHIFT).is_none());
    }
}
