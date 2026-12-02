//! The AArch64 vDSO (../vdso64.rs): its image parsed the way musl's
//! src/internal/vdso.c and ldso/dynlink.c parse it, the arithmetic against
//! the runtime's, and, on an AArch64 Mac, the code words themselves run
//! against this machine's counter.
use super::arch::signal64;
use super::arch::vdso64::*;

/// musl's `__vdsosym` (src/internal/vdso.c), step for step over the image's
/// bytes: the symbol's offset from the ELF header, or None.
fn vdsosym(image: &[u8], vername: &str, name: &str) -> Option<u64> {
    let u16_at = |at: usize| u16::from_le_bytes(image[at..at + 2].try_into().unwrap()) as usize;
    let u32_at = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap()) as usize;
    let u64_at = |at: usize| u64::from_le_bytes(image[at..at + 8].try_into().unwrap()) as usize;
    let cstr = |at: usize| {
        let end = image[at..].iter().position(|&b| b == 0).unwrap();
        std::str::from_utf8(&image[at..at + end]).unwrap()
    };
    // e_phoff, e_phentsize, e_phnum.
    let (phoff, phentsize, phnum) = (u64_at(32), u16_at(54), u16_at(56));
    let (mut dynv, mut base) = (None, None);
    for i in 0..phnum {
        let ph = phoff + i * phentsize;
        match u32_at(ph) {
            1 => base = Some(u64_at(ph + 8) - u64_at(ph + 16)), // PT_LOAD: p_offset - p_vaddr
            2 => dynv = Some(u64_at(ph + 8)),                   // PT_DYNAMIC
            _ => {}
        }
    }
    let (dynv, base) = (dynv?, base?);
    let (mut strings, mut syms, mut hashtab, mut versym, mut verdef) = (None, None, None, None, None);
    let mut i = dynv;
    while u64_at(i) != 0 {
        let p = base + u64_at(i + 8);
        match u64_at(i) {
            5 => strings = Some(p),
            6 => syms = Some(p),
            4 => hashtab = Some(p),
            0x6fff_fff0 => versym = Some(p),
            0x6fff_fffc => verdef = Some(p),
            _ => {}
        }
        i += 16;
    }
    let (strings, syms, hashtab) = (strings?, syms?, hashtab?);
    let versym = verdef.and(versym);
    let checkver = |mut def: usize, vsym: usize| -> bool {
        let vsym = vsym & 0x7fff;
        loop {
            if u16_at(def + 2) & 1 == 0 && u16_at(def + 4) & 0x7fff == vsym {
                break;
            }
            if u32_at(def + 16) == 0 {
                return false;
            }
            def += u32_at(def + 16);
        }
        let aux = def + u32_at(def + 12);
        cstr(strings + u32_at(aux)) == vername
    };
    for i in 0..u32_at(hashtab + 4) {
        let sym = syms + 24 * i;
        let info = image[sym + 4] as u32;
        // OK_TYPES (NOTYPE, OBJECT, FUNC, COMMON), OK_BINDS (GLOBAL, WEAK, GNU_UNIQUE), defined.
        if (1 << (info & 0xf)) & (1 | 2 | 4 | 32) == 0 || (1 << (info >> 4)) & (2 | 4 | 1024) == 0 || u16_at(sym + 6) == 0 {
            continue;
        }
        if cstr(strings + u32_at(sym)) != name {
            continue;
        }
        if let Some(v) = versym {
            if !checkver(verdef.unwrap(), u16_at(v + 2 * i)) {
                continue;
            }
        }
        return Some((base + u64_at(sym + 8)) as u64);
    }
    None
}

/// musl's dynamic loader attaches the vDSO as a library and looks every
/// symbol up in it through its SysV hash table (ldso/dynlink.c `sysv_lookup`).
fn sysv_lookup(image: &[u8], name: &str) -> Option<u64> {
    let u32_at = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap()) as usize;
    let u64_at = |at: usize| u64::from_le_bytes(image[at..at + 8].try_into().unwrap()) as usize;
    // The second program header is PT_DYNAMIC; its p_offset.
    assert_eq!(u32_at(64 + 56), 2);
    let dynv = u64_at(64 + 56 + 8);
    let find = |tag: u64| (0..).map(|i| dynv + 16 * i).take_while(|&e| u64_at(e) != 0).find(|&e| u64_at(e) as u64 == tag).map(|e| u64_at(e + 8));
    let (hash, syms, strings, versym) = (find(4)?, find(6)?, find(5)?, find(0x6fff_fff0)?);
    let h = elf_hash(name.as_bytes()) as usize;
    let nbucket = u32_at(hash);
    let mut i = u32_at(hash + 4 * (2 + h % nbucket));
    while i != 0 {
        let hidden = i16::from_le_bytes(image[versym + 2 * i..versym + 2 * i + 2].try_into().unwrap()) < 0;
        let at = strings + u32_at(syms + 24 * i);
        let end = image[at..].iter().position(|&b| b == 0).unwrap();
        if !hidden && &image[at..at + end] == name.as_bytes() {
            return Some(u64_at(syms + 24 * i + 8) as u64);
        }
        i = u32_at(hash + 4 * (2 + nbucket + i));
    }
    None
}

#[test]
fn vdso_image_is_found_as_musl_finds_it() {
    let image = &IMAGE[..];
    assert_eq!(&image[..7], b"\x7fELF\x02\x01\x01", "ELF64, little-endian");
    assert_eq!(u16::from_le_bytes([image[16], image[17]]), 3, "ET_DYN");
    assert_eq!(u16::from_le_bytes([image[18], image[19]]), 183, "EM_AARCH64");
    assert_eq!(vdsosym(image, "LINUX_2.6.39", "__kernel_clock_gettime"), Some(CODE_AT as u64), "musl's clock_gettime finds it");
    assert_eq!(sysv_lookup(image, "__kernel_clock_gettime"), Some(CODE_AT as u64), "and so does its loader");
    assert_eq!(vdsosym(image, "LINUX_2.6", "__kernel_clock_gettime"), None, "another version is not it");
    assert_eq!(vdsosym(image, "LINUX_2.6.39", "__kernel_gettimeofday"), None, "nothing else is there");
    assert_eq!(vdsosym(image, "LINUX_2.6.39", "linux-vdso.so.1"), None, "the base version is no symbol");
    for name in ["malloc", "", "LINUX_2.6.39", "__kernel_clock_gettim"] {
        assert_eq!(sysv_lookup(image, name), None, "{name:?}");
    }
    assert_eq!(elf_hash(b"printf"), 0x077905a6, "the SysV hash");
    let code: Vec<u32> = image[CODE_AT..].chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
    assert_eq!(code, CODE, "the code ends the image");
    // The image and its data sit before the signal gate, in its page.
    assert!(OFFSET + IMAGE.len() as u64 <= signal64::GATE_OFFSET && VVAR >> 12 == signal64::GATE_OFFSET >> 12);
    assert_eq!(VVAR % 64, 0);
    // `adr` as an assembler encodes it, and the code's finds the clock data.
    assert_eq!(adr(10, -64), 0x10fffe0a);
    assert_eq!(adr(0, 4), 0x10000020);
    let word = CODE[5];
    let imm = ((((word >> 5) & 0x7ffff) << 2 | (word >> 29) & 3) << 11) as i32 >> 11;
    assert_eq!(OFFSET as i64 + CODE_AT as i64 + 20 + imm as i64, VVAR as i64, "adr x10 is the clock data");
    assert_eq!((CODE[SVC - 1], CODE[SVC]), (0xd2800e28, 0xd4000001), "mov x8, #113; svc #0");
    assert_eq!((CODE[2] >> 5) & 0xffff, SERVED, "the served clocks' mask");
    assert_eq!((CODE[27] >> 5) & 0xffff, WALL, "the wall clocks' mask");
    // Cortex-A73 Erratum 858921 dual-read guard immediately follows mrs x14, cntvct_el0.
    assert_eq!(&CODE[9..14], &[0xd53be04e, 0xd53be04f, 0xca0f01d0, 0xf260021f, 0x9a8f11ce]);
}

#[test]
fn vdso_arithmetic_is_the_runtimes() {
    // sys.rs `now_ns` as it was before it called `ns`.
    let old = |c: u64, hz: u64| (c / hz) * 1_000_000_000 + (c % hz) * 1_000_000_000 / hz;
    for hz in [1, 13_000_000, 19_200_000, 24_000_000, 62_500_000, 1_000_000_000, 0xffff_ffff] {
        for c in [0, 1, hz - 1, hz, hz + 1, 12_345_678_901, 1 << 40, (1 << 50) + 7, u64::MAX / 2000] {
            assert_eq!(ns(c, hz), old(c, hz), "counter {c} at {hz} Hz");
        }
    }
    // Which clock reads what (syscall.rs `clock`: 0, 5, 8 and 11 are the wall clock).
    let (hz, wall) = (19_200_000, 1_795_000_000 * 1_000_000_000);
    let c = hz * 5 + 3;
    let mono = ns(c, hz);
    for id in [1, 4, 6, 7] {
        assert_eq!(time(id, c, hz, wall), Some(mono), "clock {id}");
    }
    for id in [0, 5] {
        assert_eq!(time(id, c, hz, wall), Some(wall + mono), "clock {id}");
    }
    for id in [2, 3, 8, 9, 10, 11, 12, -1, -6, i32::MIN, 31, 32, i32::MAX] {
        assert_eq!(time(id, c, hz, wall), None, "clock {id}: the system call");
    }
    assert_eq!(time(1, c, 0, wall), None, "no data: the system call");
    assert_eq!(time(0, c, hz, u64::MAX - 5), Some(u64::MAX), "saturating, as sntp.rs `Wall::now_ns`");
    // The writer: the sequence even when done, two steps a write.
    let mut page = [0u64; VVAR_BYTES / 8];
    let at = page.as_mut_ptr() as *mut u8;
    unsafe { publish(at, hz, wall) };
    let bytes: Vec<u8> = page.iter().flat_map(|w| w.to_le_bytes()).collect();
    assert_eq!(bytes[..], vvar(2, hz, wall)[..]);
    unsafe { publish(at, hz, wall + 7) };
    let bytes: Vec<u8> = page.iter().flat_map(|w| w.to_le_bytes()).collect();
    assert_eq!(bytes[..], vvar(4, hz, wall + 7)[..]);
}

/// The code itself, run on this AArch64 Mac against its own counter: it
/// answers within what `time` computes from the counter read just before
/// and just after the call, and takes the system call path exactly where
/// `time` says None (its `svc #0` is replaced by `mov x0, x8` here, so that
/// path answers the number it would call, 113, and leaves `ts` alone).
#[cfg(all(target_arch = "aarch64", target_os = "macos"))]
#[test]
fn vdso_code_runs_as_the_model_says() {
    extern "C" {
        fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
        fn munmap(addr: *mut u8, len: usize) -> i32;
        fn pthread_jit_write_protect_np(enabled: i32);
        fn sys_icache_invalidate(start: *mut u8, len: usize);
    }
    fn counter() -> u64 {
        let t: u64;
        unsafe { core::arch::asm!("isb", "mrs {t}, cntvct_el0", t = out(reg) t) };
        t
    }
    let hz: u64 = {
        let f: u64;
        unsafe { core::arch::asm!("mrs {f}, cntfrq_el0", f = out(reg) f) };
        f & 0xffff_ffff
    };
    assert!(hz > 0);
    const LEN: usize = 0x4000;
    // Read-write-execute, MAP_PRIVATE | MAP_ANON | MAP_JIT: writes switched on per thread.
    let page = unsafe { mmap(core::ptr::null_mut(), LEN, 7, 0x2 | 0x1000 | 0x800, -1, 0) };
    assert!(!page.is_null() && page as isize != -1);
    let image = unsafe { page.add((OFFSET - VVAR) as usize) };
    let mut code = IMAGE;
    code[CODE_AT + 4 * SVC..CODE_AT + 4 * SVC + 4].copy_from_slice(&0xaa0803e0u32.to_le_bytes()); // mov x0, x8
    let write = |data: &[u8; VVAR_BYTES]| unsafe {
        pthread_jit_write_protect_np(0);
        core::ptr::copy_nonoverlapping(data.as_ptr(), page, VVAR_BYTES);
        pthread_jit_write_protect_np(1);
    };
    unsafe {
        pthread_jit_write_protect_np(0);
        core::ptr::copy_nonoverlapping(code.as_ptr(), image, code.len());
        pthread_jit_write_protect_np(1);
        sys_icache_invalidate(image, code.len());
    }
    let f: extern "C" fn(i32, *mut [u64; 2]) -> i64 = unsafe { core::mem::transmute(image.add(CODE_AT)) };
    let call = |id: i32| {
        let mut ts = [0xaaaa_aaaa_u64; 2];
        let before = counter();
        let r = f(id, &mut ts);
        let after = counter();
        (r, ts, before, after)
    };
    let check = |wall: u64| {
        for id in [-7, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 31, 1000] {
            let (r, ts, before, after) = call(id);
            match (time(id, before, hz, wall), time(id, after, hz, wall)) {
                (Some(lo), Some(hi)) => {
                    assert_eq!(r, 0, "clock {id}");
                    assert!(ts[1] < 1_000_000_000, "clock {id}: nanoseconds");
                    let t = (ts[0] as u128 * 1_000_000_000 + ts[1] as u128) as u64;
                    assert!(lo <= t && t <= hi, "clock {id}: {t} not in [{lo}, {hi}]");
                }
                (None, None) => assert_eq!((r, ts), (NR_CLOCK_GETTIME as i64, [0xaaaa_aaaa; 2]), "clock {id}: the system call"),
                _ => unreachable!(),
            }
        }
    };
    // Never written (frequency 0): every clock is the system call.
    write(&[0; VVAR_BYTES]);
    for id in [0, 1, 4, 5, 6, 7] {
        assert_eq!(call(id).0, NR_CLOCK_GETTIME as i64, "clock {id} with no data");
    }
    // The build-time base, a synced one, one that saturates.
    for wall in [1_795_000_000 * 1_000_000_000, 1_796_123_456 * 1_000_000_000 + 789, u64::MAX - 1000] {
        write(&vvar(2, hz, wall));
        check(wall);
    }
    // While the writer is at work (an odd sequence): the system call.
    write(&vvar(5, hz, 1));
    for id in [0, 1, 4, 5, 6, 7] {
        assert_eq!(call(id).0, NR_CLOCK_GETTIME as i64, "clock {id} during an update");
    }
    unsafe { munmap(page, LEN) };
}
