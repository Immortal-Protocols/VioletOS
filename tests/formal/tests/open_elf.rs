//! Plain tests of the shipped runtime/open/elf.rs (guarantee G4 of
//! docs/open-runtime-provable.md), for what the Kani harnesses in
//! src/kani_elf.rs bound away: images with more than two program headers,
//! the 16-segment limit, and whole programs through `check`, with and
//! without a loader.
//!
//! They run the real functions with overflow checks on (the test profile),
//! so a panic or an overflow anywhere fails the test. The enumerations are
//! complete where the comment says "every"; the rest is a fixed sample.
//!
//! The host is not the AArch64 runtime, so vma::WIDE is false: `plan`,
//! `plan_head` and `check` take the ELF32 path and `plan64` is called by name.

use violetos_formal::elf::{self, Plan, Seg};
use violetos_formal::vma::{self, Layout, Va, Vma, PROT_EXEC, PROT_WRITE};

/// A program header: type, offset, address, file size, memory size, flags.
type Ph = (u32, u64, u64, u64, u64, u32);

const R: u32 = 4;
const RW: u32 = 6;
const RX: u32 = 5;

/// An ELF32 ARM image: header, the table at 52, `tail` after it, then
/// zeroes up to `size` bytes.
fn elf32(etype: u16, phs: &[Ph], tail: &[u8], size: usize) -> Vec<u8> {
    let mut b = vec![0u8; 52];
    b[..6].copy_from_slice(b"\x7fELF\x01\x01");
    b[16..18].copy_from_slice(&etype.to_le_bytes());
    b[18..20].copy_from_slice(&40u16.to_le_bytes());
    b[24..28].copy_from_slice(&0x8000u32.to_le_bytes());
    b[28..32].copy_from_slice(&52u32.to_le_bytes());
    b[42..44].copy_from_slice(&32u16.to_le_bytes());
    b[44..46].copy_from_slice(&(phs.len() as u16).to_le_bytes());
    for &(t, off, va, fs, ms, fl) in phs {
        for w in [t, off as u32, va as u32, va as u32, fs as u32, ms as u32, fl, 0x1000] {
            b.extend_from_slice(&w.to_le_bytes());
        }
    }
    b.extend_from_slice(tail);
    if b.len() < size {
        b.resize(size, 0);
    }
    b
}

/// An ELF64 AArch64 image, laid out the same way (the table at 64).
fn elf64(etype: u16, phs: &[Ph], tail: &[u8], size: usize) -> Vec<u8> {
    let mut b = vec![0u8; 64];
    b[..6].copy_from_slice(b"\x7fELF\x02\x01");
    b[16..18].copy_from_slice(&etype.to_le_bytes());
    b[18..20].copy_from_slice(&183u16.to_le_bytes());
    b[24..32].copy_from_slice(&0x8000u64.to_le_bytes());
    b[32..40].copy_from_slice(&64u64.to_le_bytes());
    b[54..56].copy_from_slice(&56u16.to_le_bytes());
    b[56..58].copy_from_slice(&(phs.len() as u16).to_le_bytes());
    for &(t, off, va, fs, ms, fl) in phs {
        b.extend_from_slice(&t.to_le_bytes());
        b.extend_from_slice(&fl.to_le_bytes());
        for w in [off, va, va, fs, ms, 0x1000] {
            b.extend_from_slice(&w.to_le_bytes());
        }
    }
    b.extend_from_slice(tail);
    if b.len() < size {
        b.resize(size, 0);
    }
    b
}

fn nul(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    v
}

/// What every accepted plan promises, whatever the bytes were. `top` is the
/// highest end a segment may have: 4 GiB for ELF32, `user_top` for a
/// fixed-address ELF64 program.
fn promised(p: &Plan, image_len: usize, file_len: u64, min_ent: u32, fixed_top: Option<Va>) {
    assert!(p.phentsize >= min_ent);
    let table_end = p.phoff.checked_add(u64::from(p.phentsize) * u64::from(p.phnum)).expect("table end");
    assert!(table_end <= image_len as u64, "the table lies in the image");
    assert!(!p.segs.is_empty() && p.segs.len() <= 16);
    for s in &p.segs {
        let file_end = s.offset.checked_add(s.filesz).expect("file end");
        assert!(file_end <= file_len, "a segment lies in the file");
        assert!(s.memsz != 0 && s.filesz <= s.memsz);
        let end = s.vaddr.checked_add(s.memsz).expect("segment end");
        if let Some(top) = fixed_top {
            assert!(end <= top);
        }
        assert!(s.flags & 3 != 3, "never writable and executable");
    }
    // The answers a plan gives never panic either.
    let (lo, hi) = p.span();
    assert!(lo <= hi && lo & 0xfff == 0 && hi & 0xfff == 0);
    let _ = (p.phdr_at(0), p.phdr_at(u64::MAX), p.mixed_pages(), p.loader_ok());
}

fn promised32(p: &Plan, image_len: usize, file_len: u64) {
    promised(p, image_len, file_len, 32, Some(1 << 32));
}

const TOP64: Va = vma::USER_TOP64;

fn promised64(p: &Plan, image_len: usize) {
    promised(p, image_len, image_len as u64, 56, if p.pie { None } else { Some(TOP64) });
}

/// A static program: code, read-only data and data, each in its own 64 KiB.
fn static_phs() -> Vec<Ph> {
    vec![(6, 52, 0x1_0034, 96, 96, R), (1, 0, 0x1_0000, 0x200, 0x200, RX), (1, 0x200, 0x2_0200, 0x100, 0x100, R), (1, 0x300, 0x3_0300, 0x80, 0x4000, RW)]
}

// ---- round trip ----

#[test]
fn accepted_image_round_trips_elf32() {
    for etype in [2u16, 3] {
        let phs = static_phs();
        let img = elf32(etype, &phs, &[], 0x400);
        let p = elf::plan32(&img).expect("a valid program");
        assert_eq!(elf::plan(&img).as_ref(), Ok(&p));
        assert_eq!((p.pie, p.entry, p.phoff, p.phentsize, p.phnum, p.interp), (etype == 3, 0x8000, 52, 32, 4, false));
        assert_eq!(p.phdr, Some(0x1_0034));
        let want: Vec<Seg> = phs.iter().filter(|h| h.0 == 1).map(|&(_, offset, vaddr, filesz, memsz, flags)| Seg { vaddr, offset, filesz, memsz, flags }).collect();
        assert_eq!(p.segs, want);
        promised32(&p, img.len(), img.len() as u64);
        // AT_PHDR: by PT_PHDR, and without it by the segment that holds the table.
        assert_eq!(p.phdr_at(0x40_0000), 0x41_0034);
        let no_phdr = elf::plan32(&elf32(etype, &phs[1..], &[], 0x400)).unwrap();
        assert_eq!(no_phdr.phdr_at(0x40_0000), 0x41_0034);
    }
}

#[test]
fn accepted_image_round_trips_elf64() {
    for etype in [2u16, 3] {
        let phs: Vec<Ph> = vec![
            (6, 64, 0x10_0000_0040, 168, 168, R),
            (1, 0, 0x10_0000_0000, 0x200, 0x200, RX),
            (1, 0x200, 0x10_0001_0200, 0x100, 0x1_0000_0000, RW),
        ];
        let img = elf64(etype, &phs, &[], 0x400);
        let p = elf::plan64(&img, TOP64).expect("a valid program");
        assert_eq!((p.pie, p.entry, p.phoff, p.phentsize, p.phnum, p.interp), (etype == 3, 0x8000, 64, 56, 3, false));
        assert_eq!(p.phdr, Some(0x10_0000_0040));
        let want: Vec<Seg> = phs.iter().filter(|h| h.0 == 1).map(|&(_, offset, vaddr, filesz, memsz, flags)| Seg { vaddr, offset, filesz, memsz, flags }).collect();
        assert_eq!(p.segs, want, "64-bit fields are kept whole");
        promised64(&p, img.len());
    }
    // A fixed-address program must end at or below user_top; a PIE need not.
    let high: Vec<Ph> = vec![(1, 0, TOP64 - 0x1000, 0x100, 0x1001, RX)];
    assert_eq!(elf::plan64(&elf64(2, &high, &[], 0x200), TOP64), Err("segment too high"));
    assert!(elf::plan64(&elf64(3, &high, &[], 0x200), TOP64).is_ok());
    let fits: Vec<Ph> = vec![(1, 0, TOP64 - 0x1000, 0x100, 0x1000, RX)];
    assert!(elf::plan64(&elf64(2, &fits, &[], 0x200), TOP64).is_ok());
    let wraps: Vec<Ph> = vec![(1, 0, u64::MAX - 0xfff, 0x100, 0x1000, RX)];
    assert_eq!(elf::plan64(&elf64(3, &wraps, &[], 0x200), TOP64), Err("segment too high"));
}

// ---- every truncation and every one-byte change ----

/// The images the enumerations below start from: static and dynamic, of
/// both classes.
fn seeds() -> Vec<(bool, Vec<u8>)> {
    let mut dynamic = static_phs();
    dynamic.push((3, 52 + 5 * 32, 0, 24, 24, R));
    let mut dynamic64 = static_phs();
    dynamic64.push((3, 64 + 5 * 56, 0, 26, 26, R));
    vec![
        (false, elf32(2, &static_phs(), &[], 0x400)),
        (false, elf32(3, &dynamic, &nul(elf::LOADER32), 0x400)),
        (true, elf64(2, &static_phs(), &[], 0x400)),
        (true, elf64(3, &dynamic64, &nul(elf::LOADER64), 0x400)),
    ]
}

fn run(wide: bool, image: &[u8]) -> Result<Plan, &'static str> {
    let r = if wide { elf::plan64(image, TOP64) } else { elf::plan32(image) };
    if let Ok(p) = &r {
        if wide {
            promised64(p, image.len());
        } else {
            promised32(p, image.len(), image.len() as u64);
        }
    }
    r
}

#[test]
fn every_truncation_is_answered() {
    for (wide, img) in seeds() {
        assert!(run(wide, &img).is_ok());
        for k in 0..img.len() {
            // The last segment ends at 0x380: nothing shorter is a whole file.
            let r = run(wide, &img[..k]);
            assert_eq!(r.is_ok(), k >= 0x380, "cut at {k}");
        }
    }
}

#[test]
fn every_one_byte_change_is_answered_and_keeps_the_promises() {
    for (wide, img) in seeds() {
        // The header, the table and the loader's path: every byte, every value.
        let span = if wide { 64 + 5 * 56 + 26 } else { 52 + 5 * 32 + 24 };
        let mut accepted = 0;
        let mut b = img.clone();
        for at in 0..span {
            for v in 0..=255u8 {
                b[at] = v;
                accepted += usize::from(run(wide, &b).is_ok());
            }
            b[at] = img[at];
        }
        assert!(accepted > span, "some changes are harmless");
        assert!(accepted < span * 256, "some are refused");
    }
}

#[test]
fn every_one_byte_change_of_the_loader_path_is_refused() {
    for (wide, img) in seeds() {
        let (at, name) = if wide { (64 + 5 * 56, elf::LOADER64) } else { (52 + 5 * 32, elf::LOADER32) };
        if img[at] != b'/' {
            continue;
        }
        assert!(run(wide, &img).unwrap().interp);
        let mut b = img.clone();
        for i in 0..=name.len() {
            for v in 0..=255u8 {
                b[at + i] = v;
                assert_eq!(run(wide, &b).is_ok(), v == img[at + i], "path byte {i} as {v}");
            }
            b[at + i] = img[at + i];
        }
    }
}

// ---- the loader a program may name ----

#[test]
fn only_the_one_loader_once_and_inside_the_image() {
    let seg: Ph = (1, 0, 0x1_0000, 0x100, 0x100, RX);
    let at = 52 + 2 * 32;
    let good = nul(elf::LOADER32);
    let dynamic = |path: &[u8], off: u64, len: u64| elf32(3, &[seg, (3, off, 0, len, len, R)], path, 0x200);
    assert!(elf::plan32(&dynamic(&good, at as u64, 24)).unwrap().interp);
    let refused = |img: Vec<u8>| assert!(elf::plan32(&img).unwrap_err().starts_with("dynamically linked against an unsupported loader"));
    // The other ABI's loader, a prefix, a longer path, no NUL, an empty path.
    refused(dynamic(&nul(elf::LOADER64), at as u64, 26));
    refused(dynamic(&good, at as u64, 23));
    refused(dynamic(&good, at as u64, 25));
    refused(dynamic(&nul("/lib/ld-musl-armhf.so.1/"), at as u64, 25));
    refused(dynamic(&good, at as u64, 0));
    // A path that runs past the image, or whose end wraps.
    refused(dynamic(&good, 0x200 - 23, 24));
    refused(dynamic(&good, 0xffff_fff0, 24));
    refused(dynamic(&good, at as u64, 0xffff_ffff));
    // Named twice.
    let twice = elf32(3, &[seg, (3, 52 + 3 * 32, 0, 24, 24, R), (3, 52 + 3 * 32, 0, 24, 24, R)], &good, 0x200);
    refused(twice);
    // ELF64: the same, and the 32-bit loader is not its loader.
    let at64 = 64 + 2 * 56;
    let dyn64 = |path: &[u8], off: u64, len: u64| elf64(3, &[seg, (3, off, 0, len, len, R)], path, 0x200);
    assert!(elf::plan64(&dyn64(&nul(elf::LOADER64), at64 as u64, 26), TOP64).unwrap().interp);
    for img in [dyn64(&nul(elf::LOADER32), at64 as u64, 24), dyn64(&nul(elf::LOADER64), u64::MAX - 8, 26), dyn64(&nul(elf::LOADER64), at64 as u64, u64::MAX), dyn64(&nul(elf::LOADER64), 0x200 - 25, 26)] {
        assert!(elf::plan64(&img, TOP64).unwrap_err().starts_with("dynamically linked against an unsupported loader"));
    }
}

// ---- the 16-segment limit (beyond the Kani bound) ----

#[test]
fn sixteen_segments_and_no_more() {
    let seg = |i: u64| -> Ph { (1, 0, 0x10_0000 * (i + 1), 0x10, 0x1000, R) };
    for wide in [false, true] {
        let build = |phs: &[Ph]| if wide { elf64(3, phs, &[], 0x1000) } else { elf32(3, phs, &[], 0x1000) };
        for n in 1..=16u64 {
            let phs: Vec<Ph> = (0..n).map(seg).collect();
            assert_eq!(run(wide, &build(&phs)).unwrap().segs.len(), n as usize);
        }
        for n in 17..=40u64 {
            let phs: Vec<Ph> = (0..n).map(seg).collect();
            assert_eq!(run(wide, &build(&phs)), Err("too many segments"));
        }
        // A PT_LOAD with no memory is not a segment and does not count.
        let mut phs: Vec<Ph> = (0..16).map(seg).collect();
        phs.insert(3, (1, 0, 0, 0, 0, R));
        phs.push((4, 0, 0, 0, 0, R));
        assert_eq!(run(wide, &build(&phs)).unwrap().segs.len(), 16);
        assert_eq!(run(wide, &build(&[])), Err("no loadable segments"));
        assert_eq!(run(wide, &build(&[(1, 0, 0, 0, 0, R)])), Err("no loadable segments"));
    }
}

// ---- planning from the first window of a streamed file ----

#[test]
fn plan_head_from_any_window_that_holds_the_headers_equals_plan() {
    let mut phs = static_phs();
    phs.push((3, 52 + 5 * 32, 0, 24, 24, R));
    let img = elf32(3, &phs, &nul(elf::LOADER32), 0x400);
    let whole = elf::plan(&img).unwrap();
    let headers = 52 + 5 * 32 + 24;
    for k in 0..=img.len() {
        let r = elf::plan_head(&img[..k], img.len() as u64);
        if k >= headers {
            assert_eq!(r.as_ref(), Ok(&whole), "window of {k}");
            promised32(&whole, k, img.len() as u64);
        } else {
            assert!(r.is_err(), "window of {k} lacks a header or the path");
        }
    }
    // The file's length, not the window's, bounds the segments: every length.
    for len in 0..=0x400u64 {
        assert_eq!(elf::plan_head(&img[..headers], len).is_ok(), len >= 0x380, "file of {len}");
    }
}

// ---- a fixed sample of hostile header tables ----

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// A value near an edge more often than not.
    fn edge(&mut self, wide: bool) -> u64 {
        const E: [u64; 20] = [
            0, 1, 0x1f, 0x20, 0x34, 0x38, 0x40, 0xfff, 0x1000, 0xffff, 0x1_0000, 0x7fff_ffff, 0x8000_0000, 0xffff_f000, 0xffff_ffff, 0x1_0000_0000,
            0x7fff_ffff_ffff, 0x8000_0000_0000, 0xffff_ffff_ffff_f000, u64::MAX,
        ];
        let r = self.next();
        let e = E[(r % if wide { 20 } else { 15 }) as usize];
        match (r >> 8) % 4 {
            0 => e,
            1 => e.wrapping_add((r >> 16) % 64),
            2 => e.wrapping_sub((r >> 16) % 64),
            _ => r >> 16 >> ((r >> 10) % 48),
        }
    }
}

/// The regions `check` would make, for a program it accepted: replayed with
/// the same shipped `region`, so the result can be looked at.
fn regions_of(p: &Plan, base: Va, limit: Va, vmas: &mut Vec<Vma>) {
    for s in &p.segs {
        let (va, end, start, stop) = elf::region(vmas, s, base, limit).expect("check accepted it");
        assert!(start <= va && va < end && end <= stop && end <= limit);
    }
    for (i, v) in vmas.iter().enumerate() {
        assert!(v.start < v.end && vmas.get(i + 1).map_or(true, |n| v.end <= n.start), "regions stay sorted and apart");
        assert!(v.prot & PROT_WRITE == 0 || v.prot & PROT_EXEC == 0, "no region is writable and executable");
    }
}

#[test]
fn hostile_tables_sample_never_panics_and_keeps_the_promises() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let layout = Layout::fixed();
    let ld = elf32(3, &[(1, 0, 0, 0x200, 0x200, RX), (1, 0x200, 0x1_0200, 0x100, 0x2000, RW)], &[], 0x400);
    let (mut ok32, mut ok64, mut checked) = (0, 0, 0);
    for round in 0..300_000u32 {
        let wide = round % 3 == 2;
        let n = (rng.next() % 19) as usize;
        let mut phs: Vec<Ph> = Vec::new();
        for i in 0..n {
            let t = match rng.next() % 8 {
                0..=3 => 1,
                4 => 3,
                5 => 6,
                _ => rng.next() as u32,
            };
            let sane = rng.next() % 4 != 0;
            let ph = if sane {
                // Mostly a placeable segment, so later headers are reached.
                let fl = [R, RW, RX, 7][(rng.next() % 4) as usize % if rng.next() % 16 == 0 { 4 } else { 3 }];
                (t, rng.next() % 0x300, (i as u64 + 1) * 0x1_0000 + rng.next() % 0x2_0000, rng.next() % 0x100, 0x100 + rng.next() % 0x3000, fl)
            } else {
                (t, rng.edge(wide), rng.edge(wide), rng.edge(wide), rng.edge(wide), rng.next() as u32)
            };
            phs.push(ph);
        }
        let name = if wide { elf::LOADER64 } else { elf::LOADER32 };
        let ent = if wide { 56 } else { 32 };
        let at = (if wide { 64 } else { 52 }) + n * ent;
        if let Some(h) = phs.iter_mut().find(|h| h.0 == 3) {
            if rng.next() % 4 != 0 {
                (h.1, h.3) = (at as u64, name.len() as u64 + 1);
            }
        }
        let etype = [2u16, 3, 3, 1][(rng.next() % 4) as usize];
        let mut img = if wide { elf64(etype, &phs, &nul(name), 0x400) } else { elf32(etype, &phs, &nul(name), 0x400) };
        // One round in four: a free value in a header field or a free byte.
        if rng.next() % 4 == 0 {
            let fields: &[usize] = if wide { &[16, 18, 24, 32, 54, 56] } else { &[16, 18, 24, 28, 42, 44] };
            let f = fields[(rng.next() % 6) as usize];
            let v = rng.edge(wide).to_le_bytes();
            let width = if f == 24 || f == 28 || f == 32 { if wide { 8 } else { 4 } } else { 2 };
            img[f..f + width].copy_from_slice(&v[..width]);
        }
        if rng.next() % 8 == 0 {
            let i = (rng.next() % at as u64) as usize;
            img[i] = rng.next() as u8;
        }
        if rng.next() % 16 == 0 {
            img.truncate((rng.next() % 0x400) as usize);
        }
        if wide {
            ok64 += usize::from(run(true, &img).is_ok());
            // The host's `check` reads ELF32: an ELF64 image is refused whole.
            assert!(elf::check(&img, Some(&ld), &layout).is_err());
            continue;
        }
        let planned = run(false, &img);
        ok32 += usize::from(planned.is_ok());
        for loader in [None, Some(&ld[..]), Some(&img[..])] {
            let r = elf::check(&img, loader, &layout);
            let Ok(()) = r else { continue };
            checked += 1;
            let p = planned.as_ref().expect("check accepts only what plan accepts");
            let mut vmas = Vec::new();
            regions_of(p, if p.pie { layout.pie_base } else { 0 }, layout.mmap_base, &mut vmas);
            if p.interp {
                let l = elf::plan(loader.expect("a dynamic program needs its loader")).unwrap();
                assert!(l.loader_ok());
                let (lo, hi) = l.span();
                let lo = lo & !0xffff;
                let at = elf::free_in(&vmas, layout.mmap_base, layout.mmap_top, hi - lo).unwrap();
                assert!(at >= layout.mmap_base && at + (hi - lo) <= layout.mmap_top);
                regions_of(&l, at.wrapping_sub(lo), layout.mmap_top, &mut vmas);
            }
            assert!(!vma::mixed(&vmas), "code keeps its 64 KiB windows");
        }
    }
    // The sample reaches both answers, often.
    assert!(ok32 > 5_000 && ok64 > 2_000 && checked > 2_000, "{ok32} {ok64} {checked}");
}

// ---- check: the dry run before execve destroys the caller ----

#[test]
fn check_accepts_and_refuses_what_load_would() {
    let layout = Layout::fixed();
    let seg: Ph = (1, 0, 0x1_0000, 0x100, 0x100, RX);
    let data: Ph = (1, 0x100, 0x2_0000, 0x100, 0x4000, RW);
    let interp: Ph = (3, 52 + 3 * 32, 0, 24, 24, R);
    let path = nul(elf::LOADER32);
    let ld = elf32(3, &[(1, 0, 0, 0x200, 0x200, RX), (1, 0x200, 0x1_0200, 0x100, 0x2000, RW)], &[], 0x400);
    let stat = elf32(2, &[seg, data], &[], 0x400);
    let dynamic = elf32(3, &[seg, data, interp], &path, 0x400);
    assert_eq!(elf::check(&stat, None, &layout), Ok(()));
    assert_eq!(elf::check(&dynamic, Some(&ld), &layout), Ok(()));
    assert_eq!(elf::check(&dynamic, None, &layout), Err(elf::NO_LOADER));
    // The loader must be position independent and have no loader of its own.
    assert_eq!(elf::check(&dynamic, Some(&stat), &layout), Err(elf::NOT_LOADER));
    assert_eq!(elf::check(&dynamic, Some(&dynamic), &layout), Err(elf::NOT_LOADER));
    assert!(elf::check(&dynamic, Some(&ld[..40]), &layout).is_err());
    // Writable and executable, in one segment or by two on one page.
    assert_eq!(elf::check(&elf32(2, &[(1, 0, 0x1_0000, 0x100, 0x100, 7)], &[], 0x400), None, &layout), Err("a segment is writable and executable"));
    let same_page = elf32(2, &[seg, (1, 0x100, 0x1_0800, 0x100, 0x100, RW)], &[], 0x400);
    assert_eq!(elf::check(&same_page, None, &layout), Err("code shares a 64 KiB page with data"));
    // Code and data on different 4 KiB pages of one 64 KiB window.
    let same_window = elf32(2, &[seg, (1, 0x100, 0x1_8000, 0x100, 0x100, RW)], &[], 0x400);
    assert_eq!(elf::check(&same_window, None, &layout), Err("code shares a 64 KiB page with data"));
    // A fixed-address program in the mmap area, and a PIE that reaches it.
    let high = elf32(2, &[(1, 0, vma::MMAP_BASE - 0x1000, 0x100, 0x1001, RX)], &[], 0x400);
    assert_eq!(elf::check(&high, None, &layout), Err("segment too high"));
    let fits = elf32(2, &[(1, 0, vma::MMAP_BASE - 0x1000, 0x100, 0x1000, RX)], &[], 0x400);
    assert_eq!(elf::check(&fits, None, &layout), Ok(()));
    let tall = elf32(3, &[(1, 0, 0, 0x100, vma::MMAP_BASE as u64, RW)], &[], 0x400);
    assert_eq!(elf::check(&tall, None, &layout), Err("segment too high"));
    // A loader too large for the mmap area.
    let huge = elf32(3, &[(1, 0, 0, 0x100, 0x8000_0000, RW)], &[], 0x400);
    assert_eq!(elf::check(&dynamic, Some(&huge), &layout), Err("no room for the dynamic loader"));
}

// A loader linked high (its lowest address above where it is placed) is
// refused: `check` and procmgr.rs `load_begin` form the base with
// wrapping_sub and `region` then adds the address with checked_add. The
// loader comes from the system image, not from an app, and musl's is linked
// at 0, so this is an answer ("bad segment address"), not a fault. The test
// only pins that it is an answer for every such address.
#[test]
fn a_loader_linked_high_is_answered() {
    let layout = Layout::fixed();
    let seg: Ph = (1, 0, 0x1_0000, 0x100, 0x100, RX);
    let dynamic = elf32(3, &[seg, (3, 52 + 2 * 32, 0, 24, 24, R)], &nul(elf::LOADER32), 0x400);
    let mut refused = 0;
    for page in 0..0x1_0000u64 {
        let ld = elf32(3, &[(1, 0, page << 16, 0x100, 0x1000, RX)], &[], 0x400);
        match elf::check(&dynamic, Some(&ld), &layout) {
            Ok(()) => assert!(page << 16 <= layout.mmap_top - 0x1_0000),
            Err(e) => {
                assert_eq!(e, "bad segment address");
                refused += 1;
            }
        }
    }
    assert!(refused > 0);
}

// ---- region: every list of up to three regions on a small grid ----

/// The protection of the region holding `x`, if one does.
fn prot_at(vmas: &[Vma], x: Va) -> Option<u32> {
    let mut hit = vmas.iter().filter(|v| v.start <= x && x < v.end);
    let first = hit.next().map(|v| v.prot);
    assert!(hit.next().is_none(), "one region at most holds a byte");
    first
}

// The Kani harness kani_elf_region_places_or_leaves_untouched has one
// region at most. This is every sorted list of up to three regions with
// ends on 4 KiB pages below 0x6000 (read-only, data or code), with every
// segment on a half-page grid, two bases and two limits. `region` is
// checked against its meaning byte by byte: a refusal changes nothing and
// happens exactly when the place is out of bounds or code would share a
// page with something that is not code; otherwise every byte of the rounded
// range has the segment's protection added and every other byte is as it
// was.
#[test]
fn regions_stay_sound_on_a_small_grid() {
    const PAGE: Va = 0x1000;
    let prots = [1u32, 3, 5];
    let mut lists: Vec<Vec<Vma>> = vec![Vec::new()];
    let mut at = 0;
    while at < lists.len() {
        let from = lists[at].last().map_or(0, |v| v.end);
        if lists[at].len() < 3 {
            for start in (from..6 * PAGE).step_by(PAGE as usize) {
                for end in (start + PAGE..=6 * PAGE).step_by(PAGE as usize) {
                    for prot in prots {
                        let mut l = lists[at].clone();
                        l.push(Vma { start, end, prot });
                        lists.push(l);
                    }
                }
            }
        }
        at += 1;
    }
    assert!(lists.len() > 2_000);
    let (mut placed, mut refused) = (0u32, 0u32);
    for list in &lists {
        for vaddr in (0..6 * PAGE).step_by(0x800) {
            for memsz in [1, 0x800, 0x1000, 0x1801, 0x3000] {
                for flags in [4u32, 5, 6] {
                    for (base, limit) in [(0, 8 * PAGE), (PAGE, 8 * PAGE), (0, 3 * PAGE)] {
                        let s = Seg { vaddr, offset: 0, filesz: 0, memsz, flags };
                        let prot = 1 | (flags & 2) | (flags & 1) << 2;
                        let (va, end) = (base + vaddr, base + vaddr + memsz);
                        let (start, stop) = (va & !0xfff, (end + 0xfff) & !0xfff);
                        let clash = list.iter().any(|v| v.end > start && v.start < stop && (v.prot ^ prot) & PROT_EXEC != 0);
                        let mut vmas = list.clone();
                        match elf::region(&mut vmas, &s, base, limit) {
                            Err(_) => {
                                assert!(end > limit || clash, "refused for a reason");
                                assert_eq!(&vmas, list, "a refusal changes nothing");
                                refused += 1;
                            }
                            Ok(got) => {
                                assert!(end <= limit && !clash);
                                assert_eq!(got, (va, end, start, stop));
                                for (i, v) in vmas.iter().enumerate() {
                                    assert!(v.start < v.end && vmas.get(i + 1).map_or(true, |n| v.end <= n.start));
                                    assert!(v.prot & PROT_WRITE == 0 || v.prot & PROT_EXEC == 0);
                                }
                                for x in (0..9 * PAGE).step_by(0x800) {
                                    let was = prot_at(list, x);
                                    let want = if x >= start && x < stop { Some(was.unwrap_or(0) | prot) } else { was };
                                    assert_eq!(prot_at(&vmas, x), want, "byte {x:#x}");
                                }
                                placed += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(placed > 100_000 && refused > 100_000, "{placed} {refused}");
}

// ---- check: every program on a grid of one and two segments ----

// The Kani harnesses stop short of `check` (see the note at the end of
// src/kani_elf.rs). This runs the whole of it, with no loader, on every
// fixed-address and position-independent program of one or two segments
// whose addresses, sizes and protections come from the lists below (the
// edges of 4 KiB and 64 KiB pages, of the mmap area and of 4 GiB), and
// compares the answer with the rule stated on its own: accepted exactly
// when every segment ends inside 4 GiB and at or below the mmap area once
// placed, and no 64 KiB page holds code and anything else.
#[test]
fn check_accepts_only_what_fits_on_a_grid() {
    let layout = Layout::fixed();
    let top = layout.mmap_base;
    let addrs: [u64; 15] =
        [0, 0x1000, 0x8000, 0xffff, 0x1_0000, 0x1_0800, 0x1_8000, 0x2_0000, 0x2_ffff, 0x3_0000, top - 0x2_0000, top - 0x1000, top - 1, top, 0xffff_f000];
    let sizes: [u64; 7] = [1, 0x800, 0x1000, 0x1001, 0x1_0000, 0x1_0001, 0x2_0000];
    let mut one: Vec<Ph> = Vec::new();
    for va in addrs {
        for ms in sizes {
            for fl in [R, RW, RX] {
                one.push((1, 0, va, ms.min(0x100), ms, fl));
            }
        }
    }
    let (mut accepted, mut refused) = (0u32, 0u32);
    let mut run = |etype: u16, phs: &[Ph]| {
        let base = if etype == 3 { layout.pie_base } else { 0 };
        let fits = phs.iter().all(|&(_, _, va, _, ms, _)| va + ms <= 0xffff_ffff && base + va + ms <= top);
        // The 64 KiB pages a placed segment touches.
        let pages = |&(_, _, va, _, ms, _): &Ph| ((base + va) >> 16, (base + va + ms + 0xffff) >> 16);
        let shared = phs.iter().any(|a| {
            phs.iter().any(|b| {
                let ((a0, a1), (b0, b1)) = (pages(a), pages(b));
                a.5 & 1 != 0 && b.5 & 1 == 0 && a0 < b1 && b0 < a1
            })
        });
        let got = elf::check(&elf32(etype, phs, &[], 0x400), None, &layout);
        assert_eq!(got.is_ok(), fits && !shared, "{etype} {phs:x?} {got:?}");
        if got.is_ok() {
            accepted += 1;
        } else {
            refused += 1;
        }
    };
    for etype in [2u16, 3] {
        for a in &one {
            run(etype, &[*a]);
            for b in &one {
                run(etype, &[*a, *b]);
            }
        }
    }
    assert!(accepted > 10_000 && refused > 10_000, "{accepted} {refused}");
}

// ---- mixed_pages on the last page of the 64-bit space ----

// The plain form of the Kani harness
// kani_elf_mixed_pages_finds_a_shared_last_page: code and data on the last
// 4 KiB page of the 64-bit space. The end of each was rounded up in bytes,
// which saturates there, so each page range came out empty and the two were
// not seen to meet. It is rounded up in pages now. Nothing shipped calls
// `mixed_pages` (the loader's rule is `region` and vma::mixed, which refuse
// such a segment as too high), so it was a wrong answer from a helper.
#[test]
fn mixed_pages_finds_a_shared_last_page() {
    let plan = |segs: Vec<Seg>| Plan { pie: true, entry: 0, phoff: 64, phentsize: 56, phnum: 2, phdr: None, segs, interp: false };
    let code = Seg { vaddr: 0xffff_ffff_ffff_f000, offset: 0, filesz: 1, memsz: 1, flags: RX };
    let data = Seg { vaddr: 0xffff_ffff_ffff_f800, offset: 0, filesz: 1, memsz: 1, flags: RW };
    assert!(plan(vec![code, data]).mixed_pages(), "code and data share the last page");
    // To the very last byte, and a length that runs past it.
    let data = Seg { vaddr: u64::MAX, offset: 0, filesz: 1, memsz: 1, flags: RW };
    assert!(plan(vec![code, data]).mixed_pages());
    let data = Seg { vaddr: 0xffff_ffff_ffff_f800, offset: 0, filesz: 1, memsz: u64::MAX, flags: RW };
    assert!(plan(vec![code, data]).mixed_pages());
    // Code on the page below the last, data on the last: not shared.
    let code = Seg { vaddr: 0xffff_ffff_ffff_e000, offset: 0, filesz: 1, memsz: 0x1000, flags: RX };
    let data = Seg { vaddr: 0xffff_ffff_ffff_f000, offset: 0, filesz: 1, memsz: 0xfff, flags: RW };
    assert!(!plan(vec![code, data]).mixed_pages());
    // Two segments of code there: one protection, so not mixed.
    let more = Seg { vaddr: 0xffff_ffff_ffff_e800, offset: 0, filesz: 1, memsz: 1, flags: RX };
    assert!(!plan(vec![code, more]).mixed_pages());
}

// The same two segments one page lower.
#[test]
fn mixed_pages_finds_a_shared_page_below_the_last() {
    let code = Seg { vaddr: 0xffff_ffff_ffff_e000, offset: 0, filesz: 1, memsz: 1, flags: RX };
    let data = Seg { vaddr: 0xffff_ffff_ffff_e800, offset: 0, filesz: 1, memsz: 1, flags: RW };
    let p = Plan { pie: true, entry: 0, phoff: 64, phentsize: 56, phnum: 2, phdr: None, segs: vec![code, data], interp: false };
    assert!(p.mixed_pages());
}
