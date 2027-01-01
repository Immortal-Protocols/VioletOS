//! Plain tests for the shipped `runtime/open/inflate.rs` (G4 of
//! docs/open-runtime-provable.md), the part Kani cannot reach in its time
//! limit: Huffman blocks. See tests/formal/src/kani_inflate.rs for the header,
//! trailer and stored blocks under Kani.
//!
//! The tests are built with overflow and bounds checks on, so a panic of any
//! kind in the shipped file fails them.
//!
//! Techniques:
//! 1. Exhaustive: every DEFLATE body of 0 to 3 bytes.
//! 2. Differential: a second, strict decoder written here from RFC 1951 in a
//!    different style (explicit code words, a bit position, no shared code).
//!    Where the strict decoder accepts, the shipped one must give the same
//!    bytes. Where it finds an error every inflater refuses, the shipped one
//!    must refuse. Where a Huffman table asks for more code words than a
//!    prefix code has (over-subscribed), the shipped one must refuse, as
//!    zlib does. Where a table leaves code words unused, or a block names
//!    more symbols than RFC 1951 defines, the stream is invalid and the
//!    shipped answer is only held to the safety properties.
//!    `gunzip_checked` also checks the CRC-32 of the trailer. A stream
//!    the strict decoder accepts is accepted by it when the file records
//!    the CRC-32 of its bytes, and is otherwise refused as a CRC mismatch
//!    with those same bytes decoded.
//!    `gunzip` reads no CRC-32. Every call here runs both (`run`): `gunzip`
//!    accepts what `gunzip_checked` accepts and what it refuses for the
//!    CRC-32 alone, with the same bytes, and refuses the rest as it does.
//! 3. Enumerated: every single bit flip, byte value and truncation of two
//!    real streams (one fixed, one dynamic, made by zlib level 9), every
//!    length code against every distance code through an encoder written
//!    here, and every FLAGS byte of the gzip header.
//!
//! Safety properties checked on every call, of both functions: an accepted
//! input returns the size of the trailer, that size fits the buffer, and no
//! byte past it is written. Of `gunzip_checked` also: the accepted bytes
//! have the CRC-32 of the trailer.

use std::sync::OnceLock;
use violetos_formal::inflate::{gunzip, gunzip_checked, gzip_size};

const MARK: u8 = 0xa5;

/// Run the shipped decoders on `file` with a buffer of `cap` bytes and check
/// the safety properties. Returns the answer of `gunzip_checked` and the
/// buffer as it left it (a refusal leaves what was decoded before it).
/// `gunzip`, which reads no CRC-32, is run beside it on a buffer of its own
/// and held to the same answer and the same bytes, except that it accepts
/// what `gunzip_checked` refuses for the CRC-32 alone.
fn run(file: &[u8], cap: usize) -> (Result<usize, &'static str>, Vec<u8>) {
    // Four spare marked bytes follow the buffer handed over.
    let mut dest = vec![MARK; cap + 4];
    let r = gunzip_checked(file, &mut dest[..cap]);
    assert!(dest[cap..].iter().all(|&b| b == MARK), "nothing is written past the buffer");
    if let Ok(n) = r {
        assert_eq!(Some(n), gzip_size(file), "accepted size is the trailer's");
        assert!(n <= cap, "accepted size fits the buffer");
        assert!(dest[n..].iter().all(|&b| b == MARK), "nothing is written past the size");
        assert_eq!(crc32(&dest[..n]), crc_field(file), "accepted bytes have the trailer's CRC-32");
    }
    let mut plain = vec![MARK; cap + 4];
    let unchecked = gunzip(file, &mut plain[..cap]);
    assert_eq!(plain, dest, "gunzip and gunzip_checked leave the same bytes, file {:02x?}", file);
    if r == Err("gzip CRC mismatch") {
        // The only difference: the size is the trailer's and the CRC-32 is not, and gunzip takes the file.
        let n = unchecked.expect("gunzip reads no CRC-32");
        assert_eq!(Some(n), gzip_size(file), "accepted size is the trailer's");
        assert!(n <= cap, "accepted size fits the buffer");
        assert!(plain[n..].iter().all(|&b| b == MARK), "nothing is written past the size");
        assert_ne!(crc32(&plain[..n]), crc_field(file), "refused for the CRC-32 with the CRC-32 right");
    } else {
        assert_eq!(unchecked, r, "gunzip answers as gunzip_checked, file {:02x?}", file);
    }
    (r, dest)
}

/// The same, as the decoded bytes of an accepted file.
fn shipped(file: &[u8], cap: usize) -> Result<Vec<u8>, &'static str> {
    let (r, mut dest) = run(file, cap);
    dest.truncate(r?);
    Ok(dest)
}

/// CRC-32 of RFC 1952, a bit at a time. The shipped one goes four bits at a
/// time through a table.
fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// The CRC-32 a file of 18 bytes or more records.
fn crc_field(file: &[u8]) -> u32 {
    u32::from_le_bytes(file[file.len() - 8..file.len() - 4].try_into().unwrap())
}

/// A gzip file with no optional fields around a DEFLATE body, with a CRC
/// field of zero. Few bodies decode to bytes whose CRC-32 is zero (no bytes
/// do), so this is for bodies tried blind: `compare` knows what to expect.
fn gz(body: &[u8], size: u32) -> Vec<u8> {
    let mut f = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    f.extend_from_slice(body);
    f.extend_from_slice(&[0; 4]);
    f.extend_from_slice(&size.to_le_bytes());
    f
}

/// A gzip file with no optional fields around a DEFLATE body that decodes to
/// `plain`, with the CRC-32 and the size of `plain`.
fn gz_of(body: &[u8], plain: &[u8]) -> Vec<u8> {
    let mut f = gz(body, plain.len() as u32);
    let at = f.len() - 8;
    f[at..at + 4].copy_from_slice(&crc32(plain).to_le_bytes());
    f
}

// ---------------------------------------------------------------------------
// The strict reference decoder.
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Clone, Copy)]
enum Bad {
    /// An error every inflater reports.
    Hard,
    /// A Huffman table with code words left unused, or more symbols than
    /// RFC 1951 defines. The stream is invalid. zlib refuses it.
    Loose,
    /// A Huffman table that asks for more code words than there are, so it
    /// is not a prefix code. zlib refuses it, and so must the shipped file.
    Over,
}

const LEN_BASE: [usize; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [usize; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA: [u32; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}
impl Reader<'_> {
    fn bit(&mut self) -> Result<u32, Bad> {
        let byte = *self.data.get(self.pos >> 3).ok_or(Bad::Hard)?;
        let b = (byte >> (self.pos & 7)) & 1;
        self.pos += 1;
        Ok(u32::from(b))
    }
    fn bits(&mut self, n: u32) -> Result<u32, Bad> {
        let mut v = 0;
        for i in 0..n {
            v |= self.bit()? << i;
        }
        Ok(v)
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Shape {
    Complete,
    Under,
    Over,
}

/// Explicit code words: (length, code, symbol), sorted.
struct Code {
    words: Vec<(u8, u32, u16)>,
    shape: Shape,
}
impl Code {
    fn new(lengths: &[u8]) -> Code {
        let mut count = [0u32; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        count[0] = 0;
        // Kraft sum in units of 2^-15.
        let kraft: u32 = (1..16).map(|l| count[l] << (15 - l)).sum();
        let shape = match kraft.cmp(&(1 << 15)) {
            std::cmp::Ordering::Equal => Shape::Complete,
            std::cmp::Ordering::Less => Shape::Under,
            std::cmp::Ordering::Greater => Shape::Over,
        };
        let mut next = [0u32; 16];
        let mut code = 0u32;
        for l in 1..16 {
            code = (code + count[l - 1]) << 1;
            next[l] = code;
        }
        let mut words = Vec::new();
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                words.push((l, next[l as usize], sym as u16));
                next[l as usize] += 1;
            }
        }
        words.sort();
        Code { words, shape }
    }
    fn decode(&self, r: &mut Reader) -> Result<u16, Bad> {
        let mut code = 0u32;
        for len in 1..16u8 {
            code = code << 1 | r.bit()?;
            if let Ok(i) = self.words.binary_search_by_key(&(len, code), |w| (w.0, w.1)) {
                return Ok(self.words[i].2);
            }
        }
        Err(Bad::Hard)
    }
    /// A distance table may also be empty or hold one code of one bit.
    fn dist_ok(&self) -> bool {
        self.shape == Shape::Complete || self.words.is_empty() || (self.words.len() == 1 && self.words[0].0 == 1)
    }
}

fn fixed_codes() -> &'static (Code, Code) {
    static FIXED: OnceLock<(Code, Code)> = OnceLock::new();
    FIXED.get_or_init(|| {
        let mut l = [8u8; 288];
        l[144..256].fill(9);
        l[256..280].fill(7);
        (Code::new(&l), Code::new(&[5u8; 32]))
    })
}

fn ref_block(r: &mut Reader, out: &mut Vec<u8>, cap: usize, lit: &Code, dist: &Code) -> Result<(), Bad> {
    loop {
        let sym = lit.decode(r)? as usize;
        if sym < 256 {
            if out.len() == cap {
                return Err(Bad::Hard);
            }
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let i = sym - 257;
            if i >= 29 {
                return Err(Bad::Hard);
            }
            let len = LEN_BASE[i] + r.bits(LEN_EXTRA[i])? as usize;
            let d = dist.decode(r)? as usize;
            if d >= 30 {
                return Err(Bad::Hard);
            }
            let back = DIST_BASE[d] + r.bits(DIST_EXTRA[d])? as usize;
            if back > out.len() {
                return Err(Bad::Hard);
            }
            for _ in 0..len {
                if out.len() == cap {
                    return Err(Bad::Hard);
                }
                out.push(out[out.len() - back]);
            }
        }
    }
}

/// Decode a raw DEFLATE stream of at most `cap` output bytes.
fn reference(data: &[u8], cap: usize) -> Result<Vec<u8>, Bad> {
    let mut r = Reader { data, pos: 0 };
    let mut out = Vec::new();
    loop {
        let last = r.bit()?;
        match r.bits(2)? {
            0 => {
                r.pos = (r.pos + 7) & !7;
                let at = r.pos >> 3;
                let h = data.get(at..at + 4).ok_or(Bad::Hard)?;
                let len = usize::from(h[0]) | usize::from(h[1]) << 8;
                let nlen = usize::from(h[2]) | usize::from(h[3]) << 8;
                if len ^ nlen != 0xffff {
                    return Err(Bad::Hard);
                }
                let payload = data.get(at + 4..at + 4 + len).ok_or(Bad::Hard)?;
                if out.len() + len > cap {
                    return Err(Bad::Hard);
                }
                out.extend_from_slice(payload);
                r.pos = (at + 4 + len) << 3;
            }
            1 => {
                let (lit, dist) = fixed_codes();
                ref_block(&mut r, &mut out, cap, lit, dist)?;
            }
            2 => {
                let hlit = r.bits(5)? as usize + 257;
                let hdist = r.bits(5)? as usize + 1;
                let hclen = r.bits(4)? as usize + 4;
                if hlit > 286 || hdist > 30 {
                    return Err(Bad::Loose);
                }
                const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut cl = [0u8; 19];
                for &o in &ORDER[..hclen] {
                    cl[o] = r.bits(3)? as u8;
                }
                let cl = Code::new(&cl);
                if cl.shape != Shape::Complete {
                    return Err(if cl.shape == Shape::Over { Bad::Over } else { Bad::Loose });
                }
                let mut lengths: Vec<u8> = Vec::new();
                while lengths.len() < hlit + hdist {
                    let (value, repeat) = match cl.decode(&mut r)? {
                        s @ 0..=15 => (s as u8, 1),
                        16 => (*lengths.last().ok_or(Bad::Hard)?, 3 + r.bits(2)? as usize),
                        17 => (0, 3 + r.bits(3)? as usize),
                        _ => (0, 11 + r.bits(7)? as usize),
                    };
                    if lengths.len() + repeat > hlit + hdist {
                        return Err(Bad::Hard);
                    }
                    lengths.resize(lengths.len() + repeat, value);
                }
                let lit = Code::new(&lengths[..hlit]);
                let dist = Code::new(&lengths[hlit..]);
                if lit.shape == Shape::Over || dist.shape == Shape::Over {
                    return Err(Bad::Over);
                }
                if lit.shape != Shape::Complete || !dist.dist_ok() {
                    return Err(Bad::Loose);
                }
                ref_block(&mut r, &mut out, cap, &lit, &dist)?;
            }
            _ => return Err(Bad::Hard),
        }
        if last == 1 {
            return Ok(out);
        }
    }
}

#[derive(Default, Debug, Clone, Copy)]
struct Tally {
    runs: u64,
    accepted: u64,
    refused: u64,
    /// Decoded as the reference does, and refused for the CRC-32 alone.
    wrong_crc: u64,
    /// Refused for an over-subscribed table.
    over: u64,
    loose: u64,
    loose_accepted: u64,
}
impl Tally {
    fn add(&mut self, o: Tally) {
        self.runs += o.runs;
        self.accepted += o.accepted;
        self.refused += o.refused;
        self.wrong_crc += o.wrong_crc;
        self.over += o.over;
        self.loose += o.loose;
        self.loose_accepted += o.loose_accepted;
    }
}

/// Run both decoders on a gzip file whose body starts at byte 10 and hold the
/// shipped one to the strict one.
fn compare(file: &[u8], cap: usize, t: &mut Tally) {
    let size = gzip_size(file).unwrap();
    let (answer, dest) = run(file, cap);
    let got = answer.map(|n| &dest[..n]);
    t.runs += 1;
    match reference(&file[10..], cap) {
        Ok(out) if out.len() == size && crc32(&out) == crc_field(file) => {
            assert_eq!(got, Ok(&out[..]), "valid stream, file {:02x?}", file);
            t.accepted += 1;
        }
        Ok(out) if out.len() == size => {
            // Decoded whole and alike (a refusal leaves the bytes), then
            // refused because the file records another CRC-32.
            assert_eq!(got, Err("gzip CRC mismatch"), "wrong CRC, file {:02x?}", file);
            assert_eq!(&dest[..size], &out[..], "wrong CRC, file {:02x?}", file);
            t.wrong_crc += 1;
        }
        Ok(out) => {
            assert!(got.is_err(), "decodes to {} bytes, trailer says {}, file {:02x?}", out.len(), size, file);
            t.refused += 1;
        }
        Err(Bad::Hard) => {
            assert!(got.is_err(), "invalid stream accepted, file {:02x?}", file);
            t.refused += 1;
        }
        Err(Bad::Over) => {
            assert!(got.is_err(), "over-subscribed table accepted, file {:02x?}", file);
            t.over += 1;
        }
        Err(Bad::Loose) => {
            t.loose += 1;
            if got.is_ok() {
                t.loose_accepted += 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 1. Exhaustive short bodies.
// ---------------------------------------------------------------------------

/// Every body of `n` bytes, each with the trailer sizes given, split over
/// threads by the first byte.
fn all_bodies(n: usize, sizes: &[u32]) -> Tally {
    let threads = std::thread::available_parallelism().map_or(4, |p| p.get()).min(8);
    let mut total = Tally::default();
    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for w in 0..threads {
            handles.push(s.spawn(move || {
                let mut t = Tally::default();
                let count: u64 = 1 << (8 * n);
                for v in 0..count {
                    if n > 0 && (v & 0xff) as usize % threads != w || n == 0 && w != 0 {
                        continue;
                    }
                    let body = &v.to_le_bytes()[..n];
                    for &size in sizes {
                        compare(&gz(body, size), 8, &mut t);
                    }
                }
                t
            }));
        }
        for h in handles {
            total.add(h.join().unwrap());
        }
    });
    total
}

/// Every body of 0, 1 and 2 bytes with trailer sizes 0 to 4. The zero CRC
/// field after the body reads as more DEFLATE bits, so short bodies do reach
/// complete blocks. Zero is the CRC-32 of no bytes, so a body that decodes
/// to nothing is accepted, and one that decodes to bytes is refused for its
/// CRC-32 once it has decoded as the reference says.
#[test]
fn inflate_every_body_up_to_two_bytes_agrees_with_the_reference() {
    let mut t = Tally::default();
    for n in 0..=2 {
        t.add(all_bodies(n, &[0, 1, 2, 3, 4]));
    }
    println!("bodies of 0..=2 bytes: {:?}", t);
    assert_eq!(t.runs, (1 + 256 + 65536) * 5);
    assert!(t.accepted > 0 && t.refused > 0 && t.wrong_crc > 0);
}

/// Every body of 3 bytes (16,777,216) with trailer sizes 0, 1 and 2.
#[test]
fn inflate_every_three_byte_body_agrees_with_the_reference() {
    let t = all_bodies(3, &[0, 1, 2]);
    println!("bodies of 3 bytes: {:?}", t);
    assert_eq!(t.runs, (1 << 24) * 3);
    assert!(t.accepted > 0 && t.refused > 0 && t.wrong_crc > 0);
}

// ---------------------------------------------------------------------------
// 2. Two real streams and every small change to them.
// ---------------------------------------------------------------------------

fn xorshift(x: &mut u32) -> u32 {
    *x ^= *x << 13;
    *x ^= *x >> 17;
    *x ^= *x << 5;
    *x
}

/// 1380 bytes: 40 lines of text, then 60 random bytes.
fn text_sample() -> Vec<u8> {
    let mut d = Vec::new();
    for i in 0..40 {
        d.extend_from_slice(format!("line {} of the violet file system\n", i % 7).as_bytes());
    }
    let mut x = 12345;
    for _ in 0..60 {
        d.push(xorshift(&mut x) as u8);
    }
    d
}

/// text_sample() as zlib level 9 packs it: one fixed block.
const TEXT_FIXED: [u8; 132] = [
    0xcb, 0xc9, 0xcc, 0x4b, 0x55, 0x30, 0x50, 0xc8, 0x4f, 0x53, 0x28, 0xc9, 0x48, 0x55, 0x28, 0xcb, 0xcc, 0xcf, 0x49, 0x2d, 0x51, 0x48, 0xcb, 0xcc,
    0x49, 0x55, 0x28, 0xae, 0x2c, 0x2e, 0x49, 0xcd, 0xe5, 0xca, 0x01, 0x29, 0x30, 0x24, 0xa4, 0xc0, 0x88, 0x90, 0x02, 0x63, 0x42, 0x0a, 0x4c, 0x08,
    0x29, 0x30, 0x25, 0xa4, 0xc0, 0x8c, 0x90, 0x82, 0x51, 0x6f, 0x8e, 0x7a, 0x73, 0xd4, 0x9b, 0xa3, 0xde, 0x24, 0xc7, 0x9b, 0x55, 0xeb, 0x17, 0xbc,
    0xba, 0x9c, 0x34, 0xc3, 0xa2, 0xc2, 0x67, 0xdf, 0x7d, 0xa7, 0x74, 0xee, 0x3f, 0xb1, 0x45, 0x5e, 0x4d, 0xef, 0x1d, 0xcf, 0xe4, 0x5e, 0x55, 0x9d,
    0xe9, 0xa8, 0x70, 0x38, 0xd3, 0xdd, 0x57, 0x69, 0x29, 0xdb, 0x25, 0xe1, 0xb3, 0xed, 0xfb, 0x04, 0x64, 0xeb, 0x84, 0xd7, 0x3c, 0xbc, 0x73, 0x4b,
    0xd9, 0xc6, 0xf4, 0xa1, 0x8b, 0xc2, 0x63, 0x89, 0xc3, 0x0d, 0x4f, 0x00,
];

/// 300 bytes over a skewed alphabet with a few repeats.
fn skewed_sample() -> Vec<u8> {
    let mut d: Vec<u8> = Vec::new();
    let mut x = 12345;
    while d.len() < 300 {
        let v = xorshift(&mut x);
        d.push(b"aaaaaaaabbbbccde"[(v & 15) as usize]);
        if v >> 28 == 0 {
            let tail = d[d.len().saturating_sub(7)..].to_vec();
            d.extend(tail);
        }
    }
    d.truncate(300);
    d
}

/// skewed_sample() as zlib level 9 packs it: one dynamic block.
const SKEWED_DYNAMIC: [u8; 104] = [
    0x4d, 0x8f, 0x89, 0x11, 0x44, 0x21, 0x08, 0x43, 0x6b, 0x4d, 0x42, 0xfa, 0x6f, 0x61, 0xc3, 0xe1, 0x9f, 0x75, 0xd0, 0x27, 0x08, 0x01, 0x69, 0x10,
    0x20, 0xa9, 0x72, 0x73, 0xa1, 0x87, 0x3c, 0x1a, 0x41, 0x27, 0x65, 0xe7, 0x92, 0x25, 0x14, 0x14, 0x83, 0x5e, 0x84, 0xf8, 0x20, 0x19, 0x1f, 0x3c,
    0x36, 0xfb, 0xc0, 0x53, 0x2a, 0x3b, 0x2a, 0x57, 0x0e, 0xfa, 0xc0, 0x0e, 0x1a, 0xbe, 0x5e, 0x69, 0x00, 0x9b, 0x87, 0xc9, 0x52, 0xc9, 0x3d, 0x56,
    0xcd, 0x3c, 0x29, 0x98, 0xa4, 0xa7, 0x44, 0xee, 0xb1, 0xa1, 0x4e, 0x18, 0xf7, 0x80, 0x96, 0xd0, 0x74, 0xe3, 0xce, 0xc3, 0xbf, 0xb9, 0x6a, 0xbd,
    0xfc, 0xb8, 0x15, 0x17, 0x1a, 0x5d, 0x2f, 0x7e,
];

fn samples() -> [(&'static str, Vec<u8>, Vec<u8>); 2] {
    [("fixed", TEXT_FIXED.to_vec(), text_sample()), ("dynamic", SKEWED_DYNAMIC.to_vec(), skewed_sample())]
}

/// The two real streams decode to their sources, in an exact buffer and in a
/// larger one, and a buffer one byte or more too small is an error.
#[test]
fn inflate_real_streams_round_trip() {
    for (name, stream, plain) in samples() {
        assert_eq!(stream[0] & 7, if name == "fixed" { 3 } else { 5 }, "{} block type", name);
        let file = gz_of(&stream, &plain);
        assert_eq!(shipped(&file, plain.len()).as_deref(), Ok(&plain[..]), "{}", name);
        assert_eq!(shipped(&file, plain.len() + 9).as_deref(), Ok(&plain[..]), "{}", name);
        assert_eq!(reference(&file[10..], plain.len()).as_deref(), Ok(&plain[..]), "{}", name);
        for cap in 0..plain.len() {
            assert_eq!(shipped(&file, cap), Err("output larger than expected"), "{} cap {}", name, cap);
        }
    }
}

/// Every single bit flip and every other value of every byte of the body and
/// trailer of the two real streams. A changed file is accepted only if it
/// still decodes to the same bytes (a change to a bit the stream does not
/// use): the CRC-32 refuses every change that alters what is decoded.
#[test]
fn inflate_every_small_change_to_real_streams_agrees_with_the_reference() {
    for (name, stream, plain) in samples() {
        let file = gz_of(&stream, &plain);
        let cap = plain.len() + 64;
        let mut t = Tally::default();
        for at in 10..file.len() {
            for v in 1..=255u8 {
                let mut f = file.clone();
                f[at] ^= v;
                compare(&f, cap, &mut t);
                if let Ok(out) = shipped(&f, cap) {
                    assert_eq!(out, plain, "{} stream, byte {} changed by {:#x}: other bytes accepted", name, at, v);
                }
            }
        }
        println!("{} stream, byte changes: {:?}", name, t);
        assert_eq!(t.runs, (file.len() as u64 - 10) * 255);
        assert!(t.refused > 0 && t.wrong_crc > 0);
        // Each change to the recorded CRC-32 is one of them.
        assert!(t.wrong_crc >= 4 * 255);
    }
}

/// Every truncation of the two real files. A file cut anywhere is refused.
#[test]
fn inflate_every_truncation_of_real_streams_is_refused() {
    for (name, stream, plain) in samples() {
        let file = gz_of(&stream, &plain);
        let mut t = Tally::default();
        for cut in 0..file.len() {
            let f = &file[..cut];
            if cut < 18 {
                assert_eq!(shipped(f, plain.len()), Err("not gzip"), "{} cut {}", name, cut);
            } else {
                compare(f, plain.len(), &mut t);
                assert!(shipped(f, plain.len()).is_err(), "{} cut {}", name, cut);
            }
        }
        println!("{} stream, truncations: {:?}", name, t);
    }
}

/// 400,000 random bodies of 1 to 48 bytes, half of them forced to start a
/// dynamic block, where random bytes most often reach the table code.
#[test]
fn inflate_random_bodies_agree_with_the_reference() {
    let mut x = 0x9e3779b9u32;
    let mut t = Tally::default();
    for i in 0..400_000u32 {
        let len = 1 + (xorshift(&mut x) % 48) as usize;
        let mut body: Vec<u8> = (0..len).map(|_| xorshift(&mut x) as u8).collect();
        if i % 2 == 0 {
            body[0] = body[0] & !6 | 4;
        }
        let size = xorshift(&mut x) % 6;
        compare(&gz(&body, size), 64, &mut t);
    }
    println!("random bodies: {:?}", t);
    assert_eq!(t.runs, 400_000);
}

// ---------------------------------------------------------------------------
// 3. Round trips through an encoder written here.
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Writer {
    out: Vec<u8>,
    n: usize,
}
impl Writer {
    fn bit(&mut self, b: u32) {
        if self.n % 8 == 0 {
            self.out.push(0);
        }
        *self.out.last_mut().unwrap() |= (b as u8 & 1) << (self.n % 8);
        self.n += 1;
    }
    /// A plain field, low bit first.
    fn bits(&mut self, v: u32, n: u32) {
        for i in 0..n {
            self.bit(v >> i);
        }
    }
    /// A Huffman code word, high bit first.
    fn code(&mut self, v: u32, n: u32) {
        for i in (0..n).rev() {
            self.bit(v >> i);
        }
    }
    fn fixed_symbol(&mut self, s: u32) {
        match s {
            0..=143 => self.code(0x30 + s, 8),
            144..=255 => self.code(0x190 + s - 144, 9),
            256..=279 => self.code(s - 256, 7),
            _ => self.code(0xc0 + s - 280, 8),
        }
    }
    /// A match by length symbol index, distance symbol and their extra bits.
    fn fixed_match(&mut self, li: usize, lextra: u32, di: usize, dextra: u32) {
        self.fixed_symbol(257 + li as u32);
        self.bits(lextra, LEN_EXTRA[li]);
        self.code(di as u32, 5);
        self.bits(dextra, DIST_EXTRA[di]);
    }
    fn align(&mut self) {
        self.n = self.out.len() * 8;
    }
    fn stored(&mut self, last: bool, payload: &[u8]) {
        self.bits(last as u32, 1);
        self.bits(0, 2);
        self.align();
        let len = payload.len() as u16;
        self.out.extend_from_slice(&len.to_le_bytes());
        self.out.extend_from_slice(&(!len).to_le_bytes());
        self.out.extend_from_slice(payload);
        self.n = self.out.len() * 8;
    }
}

/// Every string of 0 to 5 literals over six byte values that sit on the
/// edges of the fixed code's 8 and 9 bit ranges, as one fixed block.
#[test]
fn inflate_fixed_literals_round_trip() {
    const ALPHABET: [u8; 6] = [0, 1, 143, 144, 254, 255];
    let mut runs = 0;
    for len in 0..=5usize {
        for v in 0..6usize.pow(len as u32) {
            let plain: Vec<u8> = (0..len).map(|i| ALPHABET[v / 6usize.pow(i as u32) % 6]).collect();
            let mut w = Writer::default();
            w.bits(1, 1);
            w.bits(1, 2);
            for &b in &plain {
                w.fixed_symbol(u32::from(b));
            }
            w.fixed_symbol(256);
            let file = gz_of(&w.out, &plain);
            assert_eq!(shipped(&file, len).as_deref(), Ok(&plain[..]));
            runs += 1;
        }
    }
    assert_eq!(runs, 1 + 6 + 36 + 216 + 1296 + 7776);
}

/// Every one of the 256 byte values as a literal in a fixed block.
#[test]
fn inflate_fixed_every_literal_round_trips() {
    let plain: Vec<u8> = (0..=255).collect();
    let mut w = Writer::default();
    w.bits(1, 1);
    w.bits(1, 2);
    for &b in &plain {
        w.fixed_symbol(u32::from(b));
    }
    w.fixed_symbol(256);
    assert_eq!(shipped(&gz_of(&w.out, &plain), 256).as_deref(), Ok(&plain[..]));
}

/// Every length code (lowest and highest extra bits) against every distance
/// code (lowest and highest extra bits): 58 x 60 matches. The history is
/// 32768 bytes in stored blocks, so the farthest distance is reachable, then
/// a fixed block holds the match. Matches that overlap their own output
/// (distance below length) are among them. A distance one past the history
/// is refused.
#[test]
fn inflate_fixed_every_length_and_distance_code_round_trips() {
    let mut x = 77u32;
    let history: Vec<u8> = (0..32768).map(|_| xorshift(&mut x) as u8).collect();
    let mut prefix = Writer::default();
    prefix.stored(false, &history[..20000]);
    prefix.stored(false, &[]);
    prefix.stored(false, &history[20000..]);
    let mut runs = 0;
    for li in 0..29 {
        for lextra in [0, (1 << LEN_EXTRA[li]) - 1] {
            for di in 0..30 {
                for dextra in [0, (1 << DIST_EXTRA[di]) - 1] {
                    let len = LEN_BASE[li] + lextra as usize;
                    let back = DIST_BASE[di] + dextra as usize;
                    let mut w = Writer { out: prefix.out.clone(), n: prefix.n };
                    w.bits(1, 1);
                    w.bits(1, 2);
                    w.fixed_match(li, lextra, di, dextra);
                    w.fixed_symbol(256);
                    let mut plain = history.clone();
                    for _ in 0..len {
                        plain.push(plain[plain.len() - back]);
                    }
                    let file = gz_of(&w.out, &plain);
                    assert_eq!(shipped(&file, plain.len()).as_deref(), Ok(&plain[..]), "len {} back {}", len, back);
                    assert!(shipped(&file, plain.len() - 1).is_err(), "len {} back {}", len, back);
                    runs += 1;
                }
            }
        }
    }
    assert_eq!(runs, 58 * 60);

    // One byte of history, distance 2.
    let mut w = Writer::default();
    w.stored(false, &[7]);
    w.bits(1, 1);
    w.bits(1, 2);
    w.fixed_match(0, 0, 1, 0);
    w.fixed_symbol(256);
    assert_eq!(shipped(&gz(&w.out, 4), 16), Err("distance before start of output"));
    // The length symbols 286 and 287 and the distance symbols 30 and 31 exist
    // in the fixed code and are refused.
    for s in [286, 287] {
        let mut w = Writer::default();
        w.stored(false, &[7; 8]);
        w.bits(1, 1);
        w.bits(1, 2);
        w.fixed_symbol(s);
        w.bits(0, 32);
        assert_eq!(shipped(&gz(&w.out, 11), 300), Err("bad length symbol"));
    }
    for d in [30, 31] {
        let mut w = Writer::default();
        w.stored(false, &[7; 8]);
        w.bits(1, 1);
        w.bits(1, 2);
        w.fixed_symbol(257);
        w.code(d, 5);
        w.bits(0, 32);
        assert!(shipped(&gz(&w.out, 11), 300).is_err());
    }
}

// ---------------------------------------------------------------------------
// 4. The gzip header.
// ---------------------------------------------------------------------------

/// A file with the optional fields its FLAGS byte asks for, around one
/// stored block. Returns the file and the offset of the body.
fn with_flags(flags: u8, extra: &[u8], payload: &[u8]) -> (Vec<u8>, usize) {
    let mut f = vec![0x1f, 0x8b, 8, flags, 1, 2, 3, 4, 0, 3];
    if flags & 4 != 0 {
        f.extend_from_slice(&(extra.len() as u16).to_le_bytes());
        f.extend_from_slice(extra);
    }
    if flags & 8 != 0 {
        f.extend_from_slice(b"name\0");
    }
    if flags & 16 != 0 {
        f.extend_from_slice(b"\0");
    }
    if flags & 2 != 0 {
        f.extend_from_slice(&[0x12, 0x34]);
    }
    let at = f.len();
    let mut w = Writer::default();
    w.stored(true, payload);
    f.extend_from_slice(&w.out);
    f.extend_from_slice(&crc32(payload).to_le_bytes());
    f.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    (f, at)
}

/// Every FLAGS byte, with extra fields of several lengths (zero bytes
/// inside them included): the body is found and the payload comes back.
#[test]
fn inflate_gzip_every_flags_byte_round_trips() {
    let payload = [9u8, 0, 8, 0xff, 7];
    for flags in 0..=255u8 {
        for extra in [&[][..], &[0][..], &[1, 0, 0, 2, 0][..], &[0x55; 300][..]] {
            let (file, _) = with_flags(flags, extra, &payload);
            assert_eq!(shipped(&file, payload.len()).as_deref(), Ok(&payload[..]), "flags {:#x}", flags);
        }
    }
}

/// Every FLAGS byte and every truncation of the file: no panic, and the
/// safety properties hold. A cut inside the header or the block is refused.
#[test]
fn inflate_gzip_every_truncation_of_every_header_is_safe() {
    let payload = [9u8, 0, 8, 0xff, 7];
    for flags in 0..=255u8 {
        let (file, at) = with_flags(flags, &[1, 0, 0, 2, 0], &payload);
        for cut in 0..file.len() {
            let r = shipped(&file[..cut], payload.len());
            if cut < 18 {
                assert_eq!(r, Err("not gzip"));
            }
            // The stored block needs its 5 header bytes and its payload.
            if cut < at + 5 + payload.len() {
                assert!(r.is_err(), "flags {:#x} cut {}", flags, cut);
            }
        }
    }
}

/// The first three bytes decide "not gzip": every value of each of them.
#[test]
fn inflate_gzip_wrong_magic_or_method_is_refused() {
    let (good, _) = with_flags(0, &[], &[1, 2, 3]);
    for at in 0..3 {
        for v in 0..=255u8 {
            let mut f = good.clone();
            f[at] = v;
            let r = shipped(&f, 3);
            if v == good[at] {
                assert_eq!(r.as_deref(), Ok(&[1u8, 2, 3][..]));
            } else {
                assert_eq!(r, Err("not gzip"));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 5. What a damaged or malformed file gets: a refusal.
// ---------------------------------------------------------------------------

/// A dynamic block whose literal table gives a one bit code to three symbols
/// (0, 256 and 257). No prefix code has three words of one bit, so the stream
/// is invalid, and zlib refuses it ("invalid literal/lengths set"). So does
/// the shipped decoder, when it builds the table. Before it checked, it read
/// 0 as the literal 0 and 1 as the end of the block, and accepted two bytes.
/// The 12 byte body is 0d c0 81 00 00 00 00 00 10 ff d5 20. The file records
/// the CRC-32 of those two bytes, so the table is the only thing wrong.
/// Tables with unused code words, and HLIT above 286 or HDIST above 30, are
/// still not refused; the differential tests above count those as "loose".
#[test]
fn inflate_dynamic_over_subscribed_table_is_refused() {
    let mut w = Writer::default();
    w.bits(1, 1); // BFINAL
    w.bits(2, 2); // dynamic
    w.bits(1, 5); // HLIT = 258
    w.bits(0, 5); // HDIST = 1
    w.bits(14, 4); // HCLEN = 18
    // Code length code: symbols 1 and 18 get one bit each, a complete code.
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    for &o in &ORDER[..18] {
        w.bits((o == 1 || o == 18) as u32, 3);
    }
    // Word 0 is "length 1", word 1 is "11 to 138 zeros".
    w.code(0, 1); // literal 0: length 1
    w.code(1, 1);
    w.bits(138 - 11, 7); // literals 1 to 138: unused
    w.code(1, 1);
    w.bits(117 - 11, 7); // literals 139 to 255: unused
    w.code(0, 1); // 256: length 1
    w.code(0, 1); // 257: length 1
    w.code(0, 1); // distance 0: length 1
    // The data: two literals 0, then the end of the block.
    w.code(0, 1);
    w.code(0, 1);
    w.code(1, 1);
    let file = gz_of(&w.out, &[0, 0]);
    assert_eq!(w.out, [0x0d, 0xc0, 0x81, 0, 0, 0, 0, 0, 0x10, 0xff, 0xd5, 0x20]);
    assert_eq!(reference(&file[10..], 2), Err(Bad::Over));
    assert_eq!(shipped(&file, 2), Err("bad Huffman code"), "over-subscribed table accepted");
}

/// Every table of code lengths 0 to 3 for 2 to 6 symbols, as the distance
/// table of a dynamic block whose other two tables are complete and which
/// holds no data: refused exactly when the lengths ask for more code words
/// than there are (Kraft's sum above one), where the reference says the
/// same. The literal table and the table of code lengths are built by the
/// same shipped function, and the differential tests reach those.
#[test]
fn inflate_every_small_over_subscribed_table_is_refused() {
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let (mut over, mut sound) = (0, 0);
    for n in 2..=6usize {
        for v in 0..4usize.pow(n as u32) {
            let lens: Vec<u8> = (0..n).map(|i| (v / 4usize.pow(i as u32) % 4) as u8).collect();
            let kraft: u32 = lens.iter().filter(|&&l| l != 0).map(|&l| 8 >> l).sum();
            // The code lengths 0 to 6 and 18 (a run of zeros) get three bits
            // each: a complete code, whose words are 0 to 6, then 7 for 18.
            let mut w = Writer::default();
            w.bits(1, 1);
            w.bits(2, 2);
            w.bits(0, 5); // HLIT = 257
            w.bits(n as u32 - 1, 5); // HDIST = n
            w.bits(15, 4); // HCLEN = 19
            for &o in &ORDER {
                w.bits(if o <= 6 || o == 18 { 3 } else { 0 }, 3);
            }
            w.code(1, 3); // literal 0: length 1
            w.code(7, 3);
            w.bits(138 - 11, 7);
            w.code(7, 3);
            w.bits(117 - 11, 7); // literals 1 to 255: unused
            w.code(1, 3); // 256: length 1
            for &l in &lens {
                w.code(u32::from(l), 3); // the distance table under test
            }
            w.code(1, 1); // the end of the block
            let file = gz_of(&w.out, &[]);
            let r = shipped(&file, 0);
            if kraft > 8 {
                assert_eq!(reference(&file[10..], 0), Err(Bad::Over), "lengths {:?}", lens);
                assert_eq!(r, Err("bad Huffman code"), "distance lengths {:?}", lens);
                over += 1;
            } else {
                assert_eq!(r, Ok(vec![]), "distance lengths {:?}", lens);
                sound += 1;
            }
        }
    }
    println!("distance tables: {} over-subscribed, {} not", over, sound);
    assert!(over > 0 && sound > 0);
}

/// A gzip file records the CRC-32 of its decoded bytes (RFC 1952, 2.3.1) so a
/// reader can tell a damaged file. `gunzip_checked` compares it, and `gunzip`
/// does not: it is for bytes compared with something else before, and it
/// takes each damaged file here as it is. The file is one stored block of
/// "violet" with the right CRC, then the same file with 'v' made 'w', then
/// with each bit of the recorded CRC changed. The byte change test above
/// shows the size of it: `gunzip` accepts 16,026 of 35,700 single byte
/// changes to a real fixed stream, and `gunzip_checked` only those that
/// decode to the same bytes.
#[test]
fn inflate_gunzip_checked_refuses_a_wrong_crc_and_gunzip_reads_none() {
    let plain = b"violet";
    let mut w = Writer::default();
    w.stored(true, plain);
    let mut file = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    file.extend_from_slice(&w.out);
    file.extend_from_slice(&crc32(plain).to_le_bytes());
    file.extend_from_slice(&(plain.len() as u32).to_le_bytes());
    assert_eq!(crc32(b"123456789"), 0xcbf4_3926, "the test's CRC is the standard one");
    assert_eq!(shipped(&file, 6).as_deref(), Ok(&plain[..]));
    let good = file.clone();
    file[15] = b'w';
    assert_eq!(shipped(&file, 6), Err("gzip CRC mismatch"), "damaged file accepted");
    let mut out = [0u8; 6];
    assert_eq!((gunzip(&file, &mut out), &out), (Ok(6), b"wiolet"), "gunzip reads no CRC-32");
    for bit in 0..32 {
        let mut f = good.clone();
        f[21 + bit / 8] ^= 1 << (bit % 8);
        assert_eq!(shipped(&f, 6), Err("gzip CRC mismatch"), "CRC bit {}", bit);
        assert_eq!((gunzip(&f, &mut out), &out), (Ok(6), plain), "CRC bit {}", bit);
    }
    // The shipped CRC-32 is the standard one, on every length up to 300.
    let bytes: Vec<u8> = (0..300u32).map(|i| (i * 167 + 13) as u8).collect();
    for n in 0..=bytes.len() {
        assert_eq!(violetos_formal::inflate::crc32(&bytes[..n]), crc32(&bytes[..n]), "length {}", n);
    }
}

/// What a refusal leaves behind. gunzip (and so gunzip_checked, which calls
/// it: `run` holds the two to the same bytes) decodes straight into the caller's
/// buffer, so a file refused part-way (here: a good stored block of 3 bytes,
/// then a reserved block type) leaves the bytes decoded so far in the
/// buffer. A file refused as "not gzip" leaves it untouched (proved under
/// Kani). This test pins the fact: a caller must not read the buffer after an
/// error. Both callers (mod.rs, appstore.rs) drop it.
#[test]
fn inflate_refusal_after_a_block_leaves_that_block_in_the_buffer() {
    let mut w = Writer::default();
    w.stored(false, &[1, 2, 3]);
    w.bits(1, 1);
    w.bits(3, 2);
    let file = gz(&w.out, 3);
    let mut dest = [MARK; 8];
    assert_eq!(gunzip(&file, &mut dest[..6]), Err("bad block type"));
    assert_eq!(dest, [1, 2, 3, MARK, MARK, MARK, MARK, MARK]);
}
