//! Kani harnesses for runtime/open/bundle.rs.
//!
//! The shipped file is included by `#[path]`, with the three files it pulls
//! itself (bundle_sha2.rs, bundle_sealed.rs, bundle_hash.rs). Nothing is
//! copied.
//!
//! Guarantee G4 of docs/open-runtime-provable.md: for any bytes a package
//! supplies, the parser does not panic, overflow, or read out of bounds, and
//! it ends. Kani checks those in every harness below (they are its default
//! checks), within the bound each harness states.
//!
//! What is not proved here: SHA-256. A chunk is 64 KiB and one SHA-256 block
//! is 112 loop turns, which Kani cannot unwind in the time allowed. So no
//! harness reaches `chunk_digest` or `Sha256`: `check_chunk` is proved up to
//! its guard (every input that is not exactly one chunk long), and
//! `sealed::program_id` is left out. The paths behind the hash are covered
//! by plain tests over the real functions in tests/formal/tests/open_bundle.rs.
//!
//! Kani runs on this Mac, where `usize` is 64 bits. The 32-bit system is
//! not covered by these proofs.

#[path = "../../../runtime/open/bundle.rs"]
pub mod bundle;

use bundle::{
    check_chunk, chunk_of, parse_header, Header, CHUNK_SHIFT, HDR_CHUNKED, HEADER_SIZE, MAGIC, MAX_BUNDLE,
    MAX_ENTRIES, MAX_METADATA, VERSION,
};

const CHUNK: u32 = 1 << CHUNK_SHIFT;

fn any_header() -> Header {
    Header {
        version: kani::any(),
        flags: kani::any(),
        entry_count: kani::any(),
        index_offset: kani::any(),
        index_len: kani::any(),
        manifest_offset: kani::any(),
        manifest_len: kani::any(),
        entry_path_offset: kani::any(),
        entry_path_len: kani::any(),
        total_size: kani::any(),
        chunk_table_offset: kani::any(),
        chunk_table_len: kani::any(),
    }
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// What every accepted header promises. Each harness that parses a header
/// asserts this.
fn assert_header_in_bounds(h: &Header) {
    let end = h.metadata_end();
    assert!(end.is_some());
    let end = end.unwrap();
    assert!(end >= HEADER_SIZE as u32);
    assert!(end <= MAX_METADATA);
    assert!(end <= h.total_size);
    assert!(h.total_size <= MAX_BUNDLE);
    assert!(h.entry_count >= 1 && h.entry_count <= MAX_ENTRIES);
    // The index and the entrypoint are never empty and lie in the metadata.
    assert!(h.index_len > 0 && h.index_offset >= HEADER_SIZE as u32);
    assert!(h.index_offset as u64 + h.index_len as u64 <= end as u64);
    assert!(h.entry_path_len > 0 && h.entry_path_len <= 512 && h.entry_path_offset >= HEADER_SIZE as u32);
    assert!(h.entry_path_offset as u64 + h.entry_path_len as u64 <= end as u64);
    if h.manifest_len > 0 {
        assert!(h.manifest_offset >= HEADER_SIZE as u32);
        assert!(h.manifest_offset as u64 + h.manifest_len as u64 <= end as u64);
    }
    if h.chunked() {
        // The payload is a whole number of chunks, and the table has one
        // 32-byte entry for each, inside the metadata.
        let start = h.payload_start();
        assert!(start.is_some());
        let start = start.unwrap();
        assert!(start >= end && start <= h.total_size);
        assert!(start % CHUNK == 0 && (h.total_size - start) % CHUNK == 0);
        assert!(h.chunk_table_len as u64 == 32 * ((h.total_size - start) as u64 / CHUNK as u64));
        assert!(h.chunk_table_offset >= HEADER_SIZE as u32);
        if h.chunk_table_len > 0 {
            assert!(h.chunk_table_offset as u64 + h.chunk_table_len as u64 <= end as u64);
        }
    } else {
        assert!(h.chunk_table_offset == 0 && h.chunk_table_len == 0);
    }
}

// Bound: none on the values. All 2^512 headers, and every slice length from
// 0 to 64 (a longer slice reads the same 64 bytes). Covers the whole of
// `parse_header`.
#[kani::proof]
fn kani_bundle_header_accepted_is_in_bounds() {
    let bytes: [u8; HEADER_SIZE] = kani::any();
    let n: usize = kani::any();
    kani::assume(n <= HEADER_SIZE);
    let r = parse_header(&bytes[..n]);
    if n < HEADER_SIZE {
        assert!(r.is_err());
    }
    if let Ok(h) = &r {
        assert_header_in_bounds(h);
        // The fields are the bytes of the input, not something else.
        assert!(bytes[..8] == MAGIC[..]);
        assert!(h.version == VERSION && le32(&bytes, 8) == VERSION);
        assert!(h.flags == le32(&bytes, 12) && h.flags & !HDR_CHUNKED == 0);
        assert!(h.entry_count == le32(&bytes, 16));
        assert!(h.index_offset == le32(&bytes, 20) && h.index_len == le32(&bytes, 24));
        assert!(h.manifest_offset == le32(&bytes, 28) && h.manifest_len == le32(&bytes, 32));
        assert!(h.entry_path_offset == le32(&bytes, 36) && h.entry_path_len == le32(&bytes, 40));
        assert!(h.total_size == le32(&bytes, 44));
        if h.chunked() {
            assert!(h.chunk_table_offset == le32(&bytes, 48) && h.chunk_table_len == le32(&bytes, 52));
            assert!(le32(&bytes, 56) == CHUNK_SHIFT);
        }
        assert!(bundle::is_bundle(&bytes[..n]));
    }
    kani::cover!(matches!(&r, Ok(h) if h.chunked() && h.chunk_table_len > 0));
    kani::cover!(matches!(&r, Ok(h) if !h.chunked()));
    kani::cover!(r.is_err());
}

// Bound: none. Any Header value at all, parsed or not (the fields are
// public, so a caller can build one).
#[kani::proof]
fn kani_bundle_metadata_end_is_the_largest_end() {
    let h = any_header();
    let regions = [
        (h.index_offset, h.index_len),
        (h.manifest_offset, h.manifest_len),
        (h.entry_path_offset, h.entry_path_len),
        (h.chunk_table_offset, h.chunk_table_len),
    ];
    match h.metadata_end() {
        Some(end) => {
            assert!(end >= HEADER_SIZE as u32);
            let mut reached = end == HEADER_SIZE as u32;
            for (off, len) in regions {
                if len > 0 {
                    assert!(off as u64 + len as u64 <= end as u64);
                    reached |= off as u64 + len as u64 == end as u64;
                }
            }
            assert!(reached);
            match h.payload_start() {
                Some(start) => assert!(start >= end && start - end < CHUNK && start % CHUNK == 0),
                None => assert!(end > u32::MAX - (CHUNK - 1)),
            }
        }
        None => {
            // Only a region that passes the end of u32 gives None.
            let mut over = false;
            for (off, len) in regions {
                over |= len > 0 && off as u64 + len as u64 > u32::MAX as u64;
            }
            assert!(over);
            assert!(h.payload_start().is_none());
        }
    }
    kani::cover!(h.metadata_end().is_none());
    kani::cover!(h.metadata_end().is_some() && h.payload_start().is_none());
}

// Bound: none. Any 64 header bytes and any offset. For an accepted chunked
// header, the chunk a byte lies in has its 32-byte hash inside the table and
// inside the metadata, and the chunk holds the byte.
#[kani::proof]
fn kani_bundle_chunk_of_has_a_table_entry() {
    let bytes: [u8; HEADER_SIZE] = kani::any();
    let offset: u32 = kani::any();
    let Ok(h) = parse_header(&bytes) else { return };
    kani::assume(h.chunked());
    let start = h.payload_start().unwrap();
    match chunk_of(&h, offset) {
        Some(k) => {
            assert!(offset >= start && offset < h.total_size);
            let first = start as u64 + ((k as u64) << CHUNK_SHIFT);
            assert!(first <= offset as u64 && (offset as u64) < first + CHUNK as u64);
            assert!(first + CHUNK as u64 <= h.total_size as u64);
            assert!(32 * k as u64 + 32 <= h.chunk_table_len as u64);
            assert!(h.chunk_table_offset as u64 + 32 * k as u64 + 32 <= h.metadata_end().unwrap() as u64);
        }
        None => assert!(offset < start || offset >= h.total_size),
    }
    kani::cover!(chunk_of(&h, offset).is_some());
    kani::cover!(chunk_of(&h, offset).is_none());
}

// Bound: none on the header or the offset. Any Header value, parsed or not:
// `chunk_of` does not overflow and names a chunk only for a byte from the
// payload's start to the end.
#[kani::proof]
fn kani_bundle_chunk_of_any_header() {
    let h = any_header();
    let offset: u32 = kani::any();
    if let Some(k) = chunk_of(&h, offset) {
        let start = h.payload_start().unwrap();
        assert!(offset >= start && offset < h.total_size);
        assert!(k == (offset - start) >> CHUNK_SHIFT);
    }
}

// Bound: `meta` up to 128 bytes, `data` up to 8 bytes; any Header value
// (parsed or not) and any `k`. Covers the arithmetic and the guard of
// `check_chunk`: data that is not one whole chunk is never accepted. Does
// not cover data of exactly 64 KiB, where the SHA-256 runs (see the top of
// this file and the plain tests). Unwind 2: the SHA-256 loops cannot be
// reached with these lengths, and the bound keeps Kani from unrolling them
// (without it the solver passed 4 GiB). The unwinding checks stay on, so
// reaching a loop would fail the proof.
#[kani::proof]
#[kani::unwind(2)]
fn kani_bundle_check_chunk_refuses_a_short_chunk() {
    let h = any_header();
    let k: u32 = kani::any();
    let meta: [u8; 128] = kani::any();
    let m: usize = kani::any();
    kani::assume(m <= meta.len());
    let data: [u8; 8] = kani::any();
    let d: usize = kani::any();
    kani::assume(d <= data.len());
    assert!(!check_chunk(&h, &meta[..m], k, &data[..d]));
}

// `parse_metadata` has no harness here. One was written
// (kani_bundle_metadata_accepted_is_in_bounds) and removed. Its property:
// every metadata `parse_metadata` accepts keeps its entrypoint, manifest,
// index, chunk table and files inside the input and inside the bundle's
// stated size. That property is proved for no input. It is covered only
// by plain tests (named below). Kani could not finish it in the time and
// memory allowed, at any bound tried:
// - every byte of an 88-byte input free but an entrypoint of at most 2
//   bytes and no manifest (unwind 8);
// - the places of the entrypoint and the index fixed, one record, a path
//   of up to 4 bytes (unwind 6);
// - the same with the entry count, the path length and the input length
//   fixed too, with and without an unwind bound.
// Each of those four runs passed 4 GiB while unrolling the string code it calls for the
// entrypoint and every path (`core::str::from_utf8`, and `str::contains`
// and `str::split` in `valid_rel_path`): Kani does not see the lengths of
// those slices as constants, so it unrolls each loop to the bound inside
// the others. The header half of `parse_metadata` is `parse_header`, which
// is proved above for every input. The rest (the entrypoint, the manifest,
// the index walk and the path rule) is covered only by plain tests over
// the real function in tests/formal/tests/open_bundle.rs, each of which
// holds every accepted metadata to `assert_meta_in_bounds`:
// `every_one_byte_and_one_word_change_keeps_the_promises`,
// `every_pair_of_header_words_keeps_the_promises`,
// `every_pair_of_record_words_keeps_the_promises`,
// `every_short_path_is_accepted_exactly_when_valid` and
// `fixed_sequence_of_hostile_metadata` (the test profile checks arithmetic
// overflow and slice bounds). Those walk changes to honest inputs and a
// fixed sequence of hostile ones. An input none of them makes is covered
// by nothing. To prove the property with Kani, the record decoding needs
// to be a function over bytes that does not go through `str`.

// `bundle::sealed` (bundle_sealed.rs) has no harness here. Its three lists
// are `std::thread_local!` values that hold a `Vec` on a host, and Kani
// 0.68.0 stops with an internal compiler error on any thread-local that has
// a destructor (kani-compiler/src/intrinsics.rs:243). Every function of the
// module reads one of the lists, so none can be reached. The plain tests in
// tests/formal/tests/open_bundle.rs run the real functions instead.
