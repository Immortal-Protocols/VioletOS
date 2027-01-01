//! Kani harnesses for runtime/open/elf.rs (guarantee G4 of
//! docs/open-runtime-provable.md): the loader's reading of a program's ELF
//! headers. The bytes come from an app or a package.
//!
//! What every harness here checks without saying so: Kani fails a harness on
//! any panic, any arithmetic overflow, any index or slice out of bounds, and
//! any loop that runs past the unwind bound (so termination within the bound).
//!
//! What Kani does not cover here, and where it is covered instead:
//! - Kani runs the code for the host, where usize is 64 bits and vma::WIDE is
//!   false. So `plan`, `plan_head` and `check` take the ELF32 path here, and
//!   `plan64` is called by name. The AArch32 runtime's 32-bit usize is not
//!   modelled: the usize sums there are bounded by `headers_end`, which is
//!   made with checked arithmetic (read by hand, not proved).
//! - Whole images are bounded to 64 to 202 bytes with one program header
//!   that can become a segment (the harnesses say why). Two and more
//!   segments, the 16-segment limit and whole images run through `check`,
//!   with and without a loader, are in tests/formal/tests/open_elf.rs, as
//!   plain tests over the same shipped functions.

use crate::elf::{self, Plan, Seg};
use crate::vma::{Layout, Va, Vma, PROT_EXEC, PROT_READ, PROT_WRITE};
use alloc::vec::Vec;

fn rd16(b: &[u8], at: usize) -> u32 {
    u32::from(u16::from_le_bytes([b[at], b[at + 1]]))
}
fn rd32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn rd64(b: &[u8], at: usize) -> u64 {
    u64::from(rd32(b, at)) | u64::from(rd32(b, at + 4)) << 32
}

// ---- images Kani can run ----

/// An image in parts of at most 64 bytes each, laid out one after another
/// with no padding (all bytes). Kani keeps a byte it was given apart from
/// the free ones only in arrays of up to 64 elements, so this is how a
/// longer image can have a header count Kani knows.
#[repr(C)]
struct Parts<const A: usize, const B: usize, const C: usize, const D: usize> {
    a: [u8; A],
    b: [u8; B],
    c: [u8; C],
    d: [u8; D],
}
impl<const A: usize, const B: usize, const C: usize, const D: usize> Parts<A, B, C, D> {
    fn bytes(&self) -> &[u8] {
        // The struct is A + B + C + D bytes with alignment 1 and no padding.
        unsafe { core::slice::from_raw_parts(self as *const Self as *const u8, A + B + C + D) }
    }
}

// ---- ELF32 ----

// Bound: any image of exactly 64 or 84 bytes, every byte free but
// e_phnum, which each harness below fixes, and any file length `len`
// (u64). The table may lie anywhere, the ELF header included. Kani must
// know the count to know how often the parser's loop runs: with a free
// count it unwinds the loop to the bound (26, for the path comparison),
// and from the second round on the segment list may or may not have grown,
// which the solver does not survive (over 4 GiB within seconds). For the
// same reason no harness here has two PT_LOAD headers.
// Not covered here: other lengths (but see the short images below), two
// or more segments, the 16-segment limit. The plain tests in
// tests/open_elf.rs cover those on the same shipped functions.
//
// Property: an image is accepted only if everything the plan holds was
// checked. The header table lies in the image; each segment is the next
// PT_LOAD header with memory, field for field (round trip), lies inside
// the file, has no more file bytes than memory, does not wrap the 32-bit
// address space and is never writable and executable. A refusal returns
// nothing but the reason (the Plan is dropped).
fn plan32_accepts_only_checked(a: &[u8], phnum: u16) {
    let n = a.len();
    let len: u64 = kani::any();
    let r = elf::plan_head(a, len);
    if phnum == 0 {
        assert!(r.is_err());
    }
    if let Ok(p) = r {
        assert!(n >= 52 && a[0] == 0x7f && a[1] == b'E' && a[2] == b'L' && a[3] == b'F' && a[4] == 1 && a[5] == 1);
        assert!(rd16(&a, 18) == 40);
        assert!(p.pie == (rd16(&a, 16) == 3));
        assert!(p.pie || rd16(&a, 16) == 2);
        assert!(p.entry == Va::from(rd32(&a, 24)));
        assert!(p.phoff == Va::from(rd32(&a, 28)) && p.phentsize == rd16(&a, 42) && p.phnum == u32::from(phnum));
        // The table the plan names lies inside the image it was read from.
        assert!(p.phentsize >= 32);
        assert!(p.phoff + u64::from(p.phentsize) * u64::from(p.phnum) <= n as u64);
        assert!(!p.segs.is_empty() && p.segs.len() <= 16);
        // The segments are the PT_LOAD headers with memory, in order.
        let mut j = 0;
        let mut interps = 0;
        let mut phdr = None;
        for i in 0..phnum as usize {
            let h = p.phoff as usize + i * p.phentsize as usize;
            let (ptype, offset, vaddr, filesz, memsz, flags) =
                (rd32(&a, h), rd32(&a, h + 4), rd32(&a, h + 8), rd32(&a, h + 16), rd32(&a, h + 20), rd32(&a, h + 24));
            if ptype == 1 && memsz != 0 {
                assert!(j < p.segs.len());
                let s = p.segs[j];
                assert!(s == Seg { vaddr: vaddr.into(), offset: offset.into(), filesz: filesz.into(), memsz: memsz.into(), flags });
                assert!(s.offset + s.filesz <= len);
                assert!(s.filesz <= s.memsz && s.memsz != 0);
                assert!(s.vaddr + s.memsz <= u64::from(u32::MAX));
                assert!(s.flags & 3 != 3);
                j += 1;
            }
            if ptype == 3 {
                interps += 1;
                // The path the plan accepted lies inside the image.
                assert!(filesz as usize == elf::LOADER32.len() + 1 && offset as usize + filesz as usize <= n);
            }
            if ptype == 6 {
                phdr = Some(Va::from(vaddr));
            }
        }
        assert!(j == p.segs.len());
        assert!(p.interp == (interps == 1) && interps <= 1);
        assert!(p.phdr == phdr);
        // Some image is accepted (not with e_phnum 0, where this is not reached).
        kani::cover!(true);
    }
}

/// 64 free bytes with e_phnum set.
fn image32_64(phnum: u8) -> [u8; 64] {
    let mut a: [u8; 64] = kani::any();
    a[44] = phnum;
    a[45] = 0;
    a
}

// 64 bytes, no program headers: every refusal of the ELF header, and no
// image without a header table is accepted.
#[kani::proof]
#[kani::unwind(26)]
fn kani_elf_plan32_no_headers_is_refused() {
    plan32_accepts_only_checked(&image32_64(0), 0);
}

// 64 bytes, one program header anywhere, so it overlaps the ELF header.
#[kani::proof]
#[kani::unwind(26)]
fn kani_elf_plan32_one_overlapping_header_accepts_only_checked() {
    plan32_accepts_only_checked(&image32_64(1), 1);
}

// 84 bytes (the header and one program header), one program header
// anywhere: after the ELF header or over it.
#[kani::proof]
#[kani::unwind(26)]
fn kani_elf_plan32_one_header_accepts_only_checked() {
    let mut im: Parts<52, 32, 0, 0> = Parts { a: kani::any(), b: kani::any(), c: [], d: [] };
    im.a[44] = 1;
    im.a[45] = 0;
    plan32_accepts_only_checked(im.bytes(), 1);
}

// Bound: a 140-byte image: the header, two program headers at offset 52
// (e_phoff, e_phentsize and e_phnum fixed), the first one PT_INTERP, and
// 24 more bytes. Every other byte is free: where the path is, how long it
// is, its bytes, and the whole second header. The first header's type is
// fixed so that Kani knows the segment list is empty when the second
// header is read (see above).
//
// Property: a program with PT_INTERP is accepted only if the path in the
// image is exactly LOADER32 and its NUL, inside the image, and only once.
#[kani::proof]
#[kani::unwind(26)]
fn kani_elf_plan32_interp_names_only_the_loader() {
    let mut im: Parts<52, 32, 32, 24> = Parts { a: kani::any(), b: kani::any(), c: kani::any(), d: kani::any() };
    (im.a[28], im.a[29], im.a[30], im.a[31]) = (52, 0, 0, 0);
    (im.a[42], im.a[43], im.a[44], im.a[45]) = (32, 0, 2, 0);
    (im.b[0], im.b[1], im.b[2], im.b[3]) = (3, 0, 0, 0);
    let a = im.bytes();
    let n = a.len();
    if let Ok(p) = elf::plan32(a) {
        assert!(p.interp && p.segs.len() == 1);
        let (offset, filesz) = (rd32(a, 56) as usize, rd32(a, 68) as usize);
        let want = elf::LOADER32.as_bytes();
        assert!(filesz == want.len() + 1 && offset <= n - filesz);
        let mut i = 0;
        while i < want.len() {
            assert!(a[offset + i] == want[i]);
            i += 1;
        }
        assert!(a[offset + want.len()] == 0);
        // The second header is the segment, not another PT_INTERP.
        assert!(rd32(a, 84) == 1);
        kani::cover!(true);
    }
}

// Bound: a 116-byte image: the header and two program headers at offset
// 52 (e_phoff, e_phentsize and e_phnum fixed). The first is PT_LOAD with a
// memory size of 4 KiB: type and size are fixed so that Kani knows the
// first segment is in the list (or the image refused) when the second
// header is read. Every other byte is free: the rest of the first header
// and the whole second one.
//
// Property: two segments come out in file order, each field for field and
// each checked, and the second header adds a segment exactly when it is a
// PT_LOAD with memory.
#[kani::proof]
#[kani::unwind(26)]
fn kani_elf_plan32_two_segments_in_order() {
    let mut im: Parts<52, 32, 32, 0> = Parts { a: kani::any(), b: kani::any(), c: kani::any(), d: [] };
    (im.a[28], im.a[29], im.a[30], im.a[31]) = (52, 0, 0, 0);
    (im.a[42], im.a[43], im.a[44], im.a[45]) = (32, 0, 2, 0);
    (im.b[0], im.b[1], im.b[2], im.b[3]) = (1, 0, 0, 0);
    (im.b[20], im.b[21], im.b[22], im.b[23]) = (0, 0x10, 0, 0);
    let a = im.bytes();
    let len: u64 = kani::any();
    if let Ok(p) = elf::plan_head(a, len) {
        let mut j = 0;
        for h in [52usize, 84] {
            let (ptype, offset, vaddr, filesz, memsz, flags) =
                (rd32(a, h), rd32(a, h + 4), rd32(a, h + 8), rd32(a, h + 16), rd32(a, h + 20), rd32(a, h + 24));
            if ptype == 1 && memsz != 0 {
                assert!(j < p.segs.len());
                let s = p.segs[j];
                assert!(s == Seg { vaddr: vaddr.into(), offset: offset.into(), filesz: filesz.into(), memsz: memsz.into(), flags });
                assert!(s.offset + s.filesz <= len);
                assert!(s.filesz <= s.memsz);
                assert!(s.vaddr + s.memsz <= u64::from(u32::MAX));
                assert!(s.flags & 3 != 3);
                j += 1;
            }
        }
        assert!(j == p.segs.len() && j >= 1);
        // PT_INTERP needs a path of 24 bytes in the image, checked above.
        assert!(p.phdr.is_some() == (rd32(a, 84) == 6));
        // No path of 24 bytes fits beside what is fixed here.
        assert!(!p.interp);
        kani::cover!(p.segs.len() == 2);
        kani::cover!(p.segs.len() == 1);
    }
}

// Bound: every image of 0 to 51 bytes for ELF32 and 0 to 63 for ELF64,
// every byte free, one length at a time (a length Kani knows).
//
// Property: an image too short for the ELF header is refused.
#[kani::proof]
#[kani::unwind(66)]
fn kani_elf_plan_short_image_is_refused() {
    let a: [u8; 63] = kani::any();
    let mut n = 0;
    while n <= 63 {
        if n < 52 {
            assert!(elf::plan_head(&a[..n], kani::any()).is_err());
            assert!(elf::plan32(&a[..n]).is_err());
            assert!(elf::check(&a[..n], None, &Layout::fixed()).is_err());
        }
        assert!(elf::plan64(&a[..n], kani::any()).is_err());
        n += 1;
    }
}

// ---- ELF64 ----

// Bound: any image of exactly 120 bytes (the header and one program
// header) with e_phnum fixed at 1, every other byte free, any `user_top`.
// The header may lie anywhere. One header, so one segment at most: two
// are out of Kani's reach here (see the ELF32 harnesses) and are in the
// plain tests.
//
// Property: `plan64` accepts an image only if everything the plan holds
// was checked: 64-bit fields whole (round trip), the table inside the
// image, the segment inside the file, no more file bytes than memory, no
// end that wraps u64, a fixed-address program's segment at or below
// `user_top`, and not writable and executable.
#[kani::proof]
#[kani::unwind(28)]
fn kani_elf_plan64_one_header_accepts_only_checked() {
    let mut im: Parts<64, 56, 0, 0> = Parts { a: kani::any(), b: kani::any(), c: [], d: [] };
    im.a[56] = 1;
    im.a[57] = 0;
    let a = im.bytes();
    let n = a.len();
    let user_top: Va = kani::any();
    if let Ok(p) = elf::plan64(a, user_top) {
        assert!(a[0] == 0x7f && a[1] == b'E' && a[2] == b'L' && a[3] == b'F' && a[4] == 2 && a[5] == 1);
        assert!(rd16(a, 18) == elf::EM_AARCH64);
        assert!(p.pie == (rd16(a, 16) == 3));
        assert!(p.pie || rd16(a, 16) == 2);
        assert!(p.entry == rd64(a, 24));
        assert!(p.phoff == rd64(a, 32) && p.phentsize == rd16(a, 54) && p.phnum == 1);
        assert!(p.phentsize >= 56);
        assert!(p.phoff <= n as u64 && p.phoff + u64::from(p.phentsize) <= n as u64);
        assert!(!p.interp && p.phdr.is_none());
        let h = p.phoff as usize;
        let (ptype, flags, offset, vaddr, filesz, memsz) =
            (rd32(a, h), rd32(a, h + 4), rd64(a, h + 8), rd64(a, h + 16), rd64(a, h + 32), rd64(a, h + 40));
        assert!(ptype == 1 && memsz != 0);
        assert!(p.segs.len() == 1);
        let s = p.segs[0];
        assert!(s == Seg { vaddr, offset, filesz, memsz, flags });
        assert!(s.offset.checked_add(s.filesz).is_some_and(|e| e <= n as u64));
        assert!(s.filesz <= s.memsz);
        let end = s.vaddr.checked_add(s.memsz);
        assert!(end.is_some());
        assert!(p.pie || end.is_some_and(|e| e <= user_top));
        assert!(s.flags & 3 != 3);
        kani::cover!(!p.pie);
        kani::cover!(p.phoff == 64);
    }
}

// Bound: any image of exactly 64 bytes with e_phnum fixed at 1, every
// other byte free: one program header that overlaps the ELF header. Here
// Kani knows the loop count, so the bound is 28 and nothing is assumed
// about PT_INTERP: the path lookup and comparison run on any offset and
// size.
//
// Property: no 64-byte image is accepted (the one header overlaps the ELF
// header, and no bytes are both). So this is the refusal half: every
// reason is reached without a panic, an overflow or a read outside.
#[kani::proof]
#[kani::unwind(28)]
fn kani_elf_plan64_one_overlapping_header_is_refused() {
    let mut a: [u8; 64] = kani::any();
    a[56] = 1;
    a[57] = 0;
    let r = elf::plan64(&a, kani::any());
    assert!(r.is_err());
    kani::cover!(r == Err("bad segment"));
    kani::cover!(r == Err("no loadable segments"));
}

// Bound: a 176-byte image: the header and two program headers at offset
// 64, the first one PT_LOAD with a memory size of 4 KiB (see the ELF32
// twin for why), every other byte free, any `user_top`.
//
// Property: as kani_elf_plan32_two_segments_in_order, with 64-bit fields.
#[kani::proof]
#[kani::unwind(28)]
fn kani_elf_plan64_two_segments_in_order() {
    let mut im: Parts<64, 56, 56, 0> = Parts { a: kani::any(), b: kani::any(), c: kani::any(), d: [] };
    let mut i = 0;
    while i < 8 {
        im.a[32 + i] = if i == 0 { 64 } else { 0 };
        im.b[40 + i] = if i == 1 { 0x10 } else { 0 };
        i += 1;
    }
    (im.a[54], im.a[55], im.a[56], im.a[57]) = (56, 0, 2, 0);
    (im.b[0], im.b[1], im.b[2], im.b[3]) = (1, 0, 0, 0);
    let a = im.bytes();
    let user_top: Va = kani::any();
    if let Ok(p) = elf::plan64(a, user_top) {
        let mut j = 0;
        for h in [64usize, 120] {
            let (ptype, flags, offset, vaddr, filesz, memsz) =
                (rd32(a, h), rd32(a, h + 4), rd64(a, h + 8), rd64(a, h + 16), rd64(a, h + 32), rd64(a, h + 40));
            if ptype == 1 && memsz != 0 {
                assert!(j < p.segs.len());
                let s = p.segs[j];
                assert!(s == Seg { vaddr, offset, filesz, memsz, flags });
                assert!(s.offset.checked_add(s.filesz).is_some_and(|e| e <= a.len() as u64));
                assert!(s.filesz <= s.memsz);
                let end = s.vaddr.checked_add(s.memsz);
                assert!(end.is_some());
                assert!(p.pie || end.is_some_and(|e| e <= user_top));
                assert!(s.flags & 3 != 3);
                j += 1;
            }
        }
        assert!(j == p.segs.len() && j >= 1);
        assert!(p.phdr.is_some() == (rd32(a, 120) == 6));
        kani::cover!(p.segs.len() == 2);
        kani::cover!(p.segs.len() == 1);
    }
}

// Bound: a 202-byte image: the header, two program headers at offset 64
// (e_phoff, e_phentsize and e_phnum fixed), the first one PT_INTERP, and
// 26 more bytes; every other byte free (see the ELF32 twin).
//
// Property: accepted only if the path is exactly LOADER64 and its NUL.
#[kani::proof]
#[kani::unwind(28)]
fn kani_elf_plan64_interp_names_only_the_loader() {
    let mut im: Parts<64, 56, 56, 26> = Parts { a: kani::any(), b: kani::any(), c: kani::any(), d: kani::any() };
    let mut i = 32;
    while i < 40 {
        im.a[i] = if i == 32 { 64 } else { 0 };
        i += 1;
    }
    (im.a[54], im.a[55], im.a[56], im.a[57]) = (56, 0, 2, 0);
    (im.b[0], im.b[1], im.b[2], im.b[3]) = (3, 0, 0, 0);
    let a = im.bytes();
    let n = a.len() as u64;
    if let Ok(p) = elf::plan64(a, kani::any()) {
        assert!(p.interp && p.segs.len() == 1);
        let (offset, filesz) = (rd64(a, 72), rd64(a, 96));
        let want = elf::LOADER64.as_bytes();
        assert!(filesz == want.len() as u64 + 1 && offset <= n - filesz);
        let offset = offset as usize;
        let mut i = 0;
        while i < want.len() {
            assert!(a[offset + i] == want[i]);
            i += 1;
        }
        assert!(a[offset + want.len()] == 0);
        assert!(rd32(a, 120) == 1);
        kani::cover!(true);
    }
}

// ---- what a Plan answers ----

fn any_seg() -> Seg {
    Seg { vaddr: kani::any(), offset: kani::any(), filesz: kani::any(), memsz: kani::any(), flags: kani::any() }
}

/// A plan with 0 to 3 segments, every field free: more than `plan` lets
/// through (segments that wrap, empty ones, no segments at all).
fn any_plan() -> Plan {
    let n: usize = kani::any();
    kani::assume(n <= 3);
    let mut segs = Vec::new();
    for _ in 0..n {
        segs.push(any_seg());
    }
    Plan { pie: kani::any(), entry: kani::any(), phoff: kani::any(), phentsize: kani::any(), phnum: kani::any(), phdr: kani::any(), segs, interp: kani::any() }
}

// Bound: 0 to 3 segments, all fields free u64 (no assumption that `plan`
// made them). Does not cover 4 to 16 segments; the methods fold over the
// list one segment at a time, so the fourth adds no new arithmetic.
//
// Property: `span` never panics and returns lo <= hi, both 4 KiB aligned,
// with every segment's start at or above lo and, where its end does not
// saturate, its end at or below hi. `check` relies on lo <= hi for hi - lo.
#[kani::proof]
#[kani::unwind(5)]
fn kani_elf_span_bounds_every_segment() {
    let p = any_plan();
    let (lo, hi) = p.span();
    assert!(lo <= hi);
    assert!(lo & 0xfff == 0 && hi & 0xfff == 0);
    let i: usize = kani::any();
    if i < p.segs.len() {
        let s = p.segs[i];
        assert!(lo <= s.vaddr);
        if let Some(end) = s.vaddr.checked_add(s.memsz).and_then(|e| e.checked_add(0xfff)) {
            assert!(end - 0xfff <= hi);
        }
    }
    if p.segs.is_empty() {
        assert!(lo == 0 && hi == 0);
    }
}

// Bound: as above (0 to 3 free segments), any base.
//
// Property: `phdr_at` never panics (its subtraction is guarded). With
// PT_PHDR it is base + that address. Without, it is 0 unless a segment's
// file bytes hold e_phoff, and then it is that segment's address plus the
// distance into it.
#[kani::proof]
#[kani::unwind(5)]
fn kani_elf_phdr_at_is_in_the_segment_that_holds_the_table() {
    let p = any_plan();
    let base: Va = kani::any();
    let at = p.phdr_at(base);
    if let Some(v) = p.phdr {
        assert!(at == base.wrapping_add(v));
    } else {
        let mut first = None;
        for s in &p.segs {
            if first.is_none() && s.offset <= p.phoff && p.phoff - s.offset < s.filesz {
                first = Some(*s);
            }
        }
        match first {
            None => assert!(at == 0),
            Some(s) => assert!(at == base.wrapping_add(s.vaddr).wrapping_add(p.phoff - s.offset)),
        }
    }
}

/// Whether a byte of segment `i` and a byte of segment `j` lie on one 4 KiB
/// page though one segment has code and the other does not. Stated over two
/// free addresses `x` and `y`, not over the method's own page arithmetic.
/// `top` is the highest end a segment may have to be looked at.
fn shares_a_page(p: &Plan, i: usize, j: usize, x: Va, y: Va, top: Va) -> bool {
    if i >= p.segs.len() || j >= p.segs.len() || i == j {
        return false;
    }
    let (a, b) = (p.segs[i], p.segs[j]);
    match (a.vaddr.checked_add(a.memsz), b.vaddr.checked_add(b.memsz)) {
        (Some(ae), Some(be)) => {
            ae <= top && be <= top && x >= a.vaddr && x < ae && y >= b.vaddr && y < be && x >> 12 == y >> 12 && (a.flags ^ b.flags) & 1 != 0
        }
        _ => false,
    }
}

// Bound: 0 to 3 free segments whose ends lie at or below the start of the
// last 4 KiB page of the 64-bit space (so far above any address an app can
// have: user space ends at 2^47). The last page is the harness below.
//
// Property: if `mixed_pages` says no, then no byte of a segment with code
// lies on the same 4 KiB page as a byte of a segment without.
#[kani::proof]
#[kani::unwind(5)]
fn kani_elf_mixed_pages_finds_every_shared_page() {
    let p = any_plan();
    let mixed = p.mixed_pages();
    if shares_a_page(&p, kani::any(), kani::any(), kani::any(), kani::any(), u64::MAX - 0xfff) {
        assert!(mixed);
    }
    if p.segs.len() < 2 {
        assert!(!mixed);
    }
}

// Bound: exactly 2 free segments, the first ending in the last 4 KiB page of
// the 64-bit space. The end is rounded up in pages, so it does not saturate
// there. (It did, and code and data on that page were missed.) With 0 to 3
// segments and no such constraint the solver passed 4 GiB; the harness above
// covers three segments everywhere below the last page.
#[kani::proof]
#[kani::unwind(5)]
fn kani_elf_mixed_pages_finds_a_shared_last_page() {
    let (a, b) = (any_seg(), any_seg());
    kani::assume(matches!(a.vaddr.checked_add(a.memsz), Some(e) if e > u64::MAX - 0xfff));
    let p = Plan { pie: kani::any(), entry: kani::any(), phoff: kani::any(), phentsize: kani::any(), phnum: kani::any(), phdr: kani::any(), segs: vec![a, b], interp: kani::any() };
    let mixed = p.mixed_pages();
    let (x, y): (Va, Va) = (kani::any(), kani::any());
    if shares_a_page(&p, kani::any(), kani::any(), x, y, u64::MAX) {
        assert!(mixed);
        kani::cover!(x >> 12 == u64::MAX >> 12); // a shared byte on the last page
    }
}

// ---- where the segments go ----

/// Whether the regions are what the process manager keeps: each not empty,
/// sorted, none overlapping.
fn well_formed(v: &[Vma]) -> bool {
    let mut i = 0;
    while i < v.len() {
        if v[i].start >= v[i].end || (i + 1 < v.len() && v[i].end > v[i + 1].start) {
            return false;
        }
        i += 1;
    }
    true
}

// Bound: an empty region list (a fresh address space), any segment, any
// base and limit: every u64 value of the arithmetic. Lists with
// regions in them are not covered here (the Vec code of vma::insert and
// carve is too big for Kani, see the note on `check` below):
// `regions_stay_sound_on_a_small_grid` in tests/formal/tests/open_elf.rs
// enumerates every list of up to three regions over a grid of pages and
// checks `region` byte by byte, refusals included.
//
// Property of `region`:
// - refused: the region list is as it was (no partial state);
// - accepted: the answer is base + vaddr, its end is at or below `limit`,
//   the rounded range holds it, is 4 KiB aligned and is less than a page
//   larger at each side; the list is exactly that one range with the
//   segment's protection, which is writable and executable only if the
//   segment is.
#[kani::proof]
#[kani::unwind(4)]
fn kani_elf_region_places_or_leaves_untouched() {
    let mut vmas: Vec<Vma> = Vec::new();
    let s = any_seg();
    let (base, limit): (Va, Va) = (kani::any(), kani::any());
    match elf::region(&mut vmas, &s, base, limit) {
        Err(_) => {
            assert!(vmas.is_empty());
            // Refused only for a place that is out of bounds.
            let end = base.checked_add(s.vaddr).and_then(|v| v.checked_add(s.memsz));
            assert!(end.map_or(true, |e| e > limit || e > u64::MAX - 0xfff));
        }
        Ok((va, end, start, stop)) => {
            assert!(base.checked_add(s.vaddr) == Some(va));
            assert!(va.checked_add(s.memsz) == Some(end) && end <= limit);
            assert!(start <= va && end <= stop && start & 0xfff == 0 && stop & 0xfff == 0);
            assert!(va - start < 0x1000 && stop - end < 0x1000);
            let mut prot = PROT_READ;
            if s.flags & 2 != 0 {
                prot |= PROT_WRITE;
            }
            if s.flags & 1 != 0 {
                prot |= PROT_EXEC;
            }
            assert!(vmas.len() == 1 && vmas[0] == Vma { start, end: stop, prot });
            assert!(s.memsz == 0 || well_formed(&vmas));
            assert!(s.flags & 3 == 3 || prot & (PROT_WRITE | PROT_EXEC) != PROT_WRITE | PROT_EXEC);
            kani::cover!(s.memsz != 0 && va != start);
        }
    }
}

// Bound: 0 to 3 regions (free addresses, well formed), any mmap area and
// any length. Does not cover longer lists; the loop treats each region the
// same way, top down.
//
// Property of `free_in`: a range it returns starts at or above `mmap_base`,
// ends at or below `top`, is at least `len` bytes rounded up to 64 KiB, and
// touches no region. With no regions it answers exactly when the area is
// large enough.
#[kani::proof]
#[kani::unwind(5)]
fn kani_elf_free_in_is_free_and_inside() {
    let a: [Vma; 3] = [
        Vma { start: kani::any(), end: kani::any(), prot: kani::any() },
        Vma { start: kani::any(), end: kani::any(), prot: kani::any() },
        Vma { start: kani::any(), end: kani::any(), prot: kani::any() },
    ];
    let n: usize = kani::any();
    kani::assume(n <= 3);
    let vmas = &a[..n];
    kani::assume(well_formed(vmas));
    let (mmap_base, top, len): (Va, Va, Va) = (kani::any(), kani::any(), kani::any());
    let got = elf::free_in(vmas, mmap_base, top, len);
    let rounded = len.checked_add(0xffff).map(|l| l & !0xffff);
    if let Some(at) = got {
        let size = rounded.unwrap();
        assert!(size >= len && size - len < 0x1_0000);
        assert!(at >= mmap_base);
        assert!(at.checked_add(size).is_some_and(|e| e <= top));
        let i: usize = kani::any();
        if i < n {
            assert!(vmas[i].end <= at || vmas[i].start >= at + size);
        }
        kani::cover!(n == 3 && at + size < top);
    }
    if n == 0 {
        let fits = rounded.and_then(|l| mmap_base.checked_add(l)).is_some_and(|e| e <= top);
        assert!(got.is_some() == fits);
        if let Some(at) = got {
            assert!(at == top - rounded.unwrap());
        }
    }
}

// `check`, the dry run execve makes before it destroys the caller, has no
// harness of its own beyond the short images
// (kani_elf_plan_short_image_is_refused). Tried and too big: an 84-byte
// image with one PT_LOAD header of a fixed memory size, so that Kani knows
// the plan has exactly one segment. The Vec code of `region`, vma::insert
// and vma::mixed ran the solver out of memory at bound 6 and gave no
// answer in three minutes at bound 26. Its parts are proved above (`plan`,
// `region`, `free_in`, `span`), and `check_accepts_only_what_fits_on_a_grid`
// in tests/open_elf.rs compares the whole of it with the rule on every
// program of one and two segments from a grid of edge addresses.
