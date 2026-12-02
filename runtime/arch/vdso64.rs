//! The AArch64 apps' vDSO: `clock_gettime` without a system call.
//!
//! musl (src/time/clock_gettime.c, src/internal/vdso.c) calls the vDSO's
//! `__kernel_clock_gettime`, version `LINUX_2.6.39`, when the auxiliary
//! vector has AT_SYSINFO_EHDR. `IMAGE` is that vDSO: a small ELF64 shared
//! object (ELF header, PT_LOAD and PT_DYNAMIC, a SysV hash table, one
//! dynamic symbol, its version and the version definitions), built here at
//! compile time, with the code as fixed A64 words. It is position
//! independent: it finds its data with `adr`.
//!
//! Where it lives: in the app's trampoline window (vma.rs; read-execute,
//! pinned: the app cannot unmap, remap or change it), in the page that also
//! holds the signal gate (signal64::GATE_OFFSET):
//!
//! | Window offset | What |
//! | --- | --- |
//! | `VVAR` (0xf000) | the clock data, `VVAR_BYTES`: sequence, counter frequency, wall-clock base |
//! | `OFFSET` (0xf040) | `IMAGE` (AT_SYSINFO_EHDR points here) |
//! | 0xff00 | the signal gate and fork helper (signal64.rs) |
//!
//! The process manager writes all of it (system/procmgr/server.rs `gate64`
//! and `clock64`); the Open Runtime gives it the counter frequency and the
//! wall-clock base (runtime/open/abi64.rs). fork copies the page with the
//! rest of the window; execve and every start write it afresh.
//!
//! What `__kernel_clock_gettime(clock, ts)` does, exactly as the runtime's
//! own clock_gettime (syscall.rs `clock`, sys.rs `now_ns`, sntp.rs
//! `Wall::now_ns`) computes it, so a value never depends on which path
//! answered:
//! - CLOCK_MONOTONIC (1), CLOCK_MONOTONIC_RAW (4), CLOCK_MONOTONIC_COARSE
//!   (6) and CLOCK_BOOTTIME (7): `ns(CNTVCT_EL0, hz)`.
//! - CLOCK_REALTIME (0) and CLOCK_REALTIME_COARSE (5): the wall-clock base
//!   plus that, saturating.
//! - any other clock, a data page never written (frequency 0), or an update
//!   under way (odd sequence, or it changed during the read): the real
//!   system call, `svc #0` with x8 = 113, whose answer it returns.
//!
//! The data is read under a sequence word: the writer (`publish`) makes it
//! odd, writes, then makes it even; the reader takes it with acquire, reads
//! the data, and after a `dmb ishld` checks it is the same even number, or
//! makes the system call instead (it never spins).
//!
//! The counter (CNTVCT_EL0) is readable at EL0 on both AArch64 kernels:
//! kernel/sel4/aarch64/build.py and targets/moto-g-play-2024/build.py set
//! KernelArmExportVCNTUser, and the Open Runtime reads it the same way
//! (arch/mod.rs `counter`).
//!
//! Pure code: no kernel access, so the host tests parse `IMAGE` the way
//! musl's vdso.c and dynamic loader do and run the code words natively on an
//! AArch64 host (tests/host.rs).

/// Where the clock data is in the trampoline window, and how much of it.
pub const VVAR: u64 = 0xf000;
pub const VVAR_BYTES: usize = 0x40;
/// Where `IMAGE` is in the trampoline window: AT_SYSINFO_EHDR is the
/// window's address plus this.
pub const OFFSET: u64 = VVAR + VVAR_BYTES as u64;

/// Offsets in the clock data.
pub const VVAR_SEQ: usize = 0;
pub const VVAR_HZ: usize = 8;
pub const VVAR_WALL: usize = 16;

/// The Linux system call the vDSO falls back to (AArch64 clock_gettime).
pub const NR_CLOCK_GETTIME: u64 = 113;
/// The clocks the vDSO answers itself (bit n: clock n) and those of them
/// that read the wall clock.
pub const SERVED: u32 = 1 << 0 | 1 << 1 | 1 << 4 | 1 << 5 | 1 << 6 | 1 << 7;
pub const WALL: u32 = 1 << 0 | 1 << 5;

pub const SYMBOL: &str = "__kernel_clock_gettime";
pub const VERSION: &str = "LINUX_2.6.39";
pub const SONAME: &str = "linux-vdso.so.1";

const NS: u64 = 1_000_000_000;

/// Nanoseconds since the counter started: the runtime's `now_ns`, and what
/// the vDSO computes with udiv, msub and madd (exact, no scaling).
pub fn ns(counter: u64, hz: u64) -> u64 {
    (counter / hz).wrapping_mul(NS).wrapping_add((counter % hz) * NS / hz)
}

/// What the vDSO answers for `clock` at `counter` with this data, in
/// nanoseconds; None where it makes the system call instead.
pub fn time(clock: i32, counter: u64, hz: u64, wall: u64) -> Option<u64> {
    if !(0..32).contains(&clock) || SERVED & 1 << clock == 0 || hz == 0 {
        return None;
    }
    let mono = ns(counter, hz);
    Some(if WALL & 1 << clock != 0 { wall.saturating_add(mono) } else { mono })
}

/// The clock data with sequence `seq`.
pub fn vvar(seq: u32, hz: u64, wall: u64) -> [u8; VVAR_BYTES] {
    let mut b = [0u8; VVAR_BYTES];
    b[VVAR_SEQ..VVAR_SEQ + 4].copy_from_slice(&seq.to_le_bytes());
    b[VVAR_HZ..VVAR_HZ + 8].copy_from_slice(&hz.to_le_bytes());
    b[VVAR_WALL..VVAR_WALL + 8].copy_from_slice(&wall.to_le_bytes());
    b
}

/// Write new clock data at `at` (the writer's own mapping of the app's
/// page, 8-byte aligned) while the app may be reading it on another core:
/// the sequence odd, the data, the sequence even, with barriers between.
///
/// # Safety
/// `at` must point to VVAR_BYTES writable bytes, 8-byte aligned, that only
/// this writer writes.
pub unsafe fn publish(at: *mut u8, hz: u64, wall: u64) {
    use core::sync::atomic::{fence, AtomicU32, AtomicU64, Ordering};
    let seq = AtomicU32::from_ptr(at.add(VVAR_SEQ) as *mut u32);
    let s = seq.load(Ordering::Relaxed);
    let s = s.wrapping_add(1) | 1;
    seq.store(s, Ordering::Relaxed);
    fence(Ordering::Release);
    AtomicU64::from_ptr(at.add(VVAR_HZ) as *mut u64).store(hz, Ordering::Relaxed);
    AtomicU64::from_ptr(at.add(VVAR_WALL) as *mut u64).store(wall, Ordering::Relaxed);
    seq.store(s.wrapping_add(1), Ordering::Release);
}

// ---- the code ----

/// `adr xd, #offset` (offset in bytes from the instruction, within 1 MiB).
pub const fn adr(rd: u32, offset: i32) -> u32 {
    let imm = (offset as u32) & 0x1f_ffff;
    0x1000_0000 | (imm & 3) << 29 | (imm >> 2) << 5 | rd
}

/// Where the code is in `IMAGE`, and where its `adr` is in the code.
pub const CODE_AT: usize = 528;
const ADR_AT: usize = 5;
/// `adr x10, VVAR`: back over the code before it, the image's start and the data.
const ADR: u32 = adr(10, -((CODE_AT + 4 * ADR_AT + VVAR_BYTES) as i32));

/// `__kernel_clock_gettime(w0 clock, x1 ts)`. Scratch registers only
/// (x8-x17, the flags). Index SVC is the system call. Includes the 4-instruction
/// Cortex-A73 Erratum 858921 dual-read guard on `cntvct_el0`.
pub const CODE: [u32; 40] = [
    0x71001c1f, // cmp   w0, #7
    0x54000488, // b.hi  syscall            (negative clocks too)
    0x52801e69, // mov   w9, #SERVED (0xf3)
    0x1ac02529, // lsr   w9, w9, w0
    0x36000429, // tbz   w9, #0, syscall
    ADR,        // adr   x10, VVAR
    0x88dffd4b, // ldar  w11, [x10]         (sequence)
    0xa940b54c, // ldp   x12, x13, [x10, #8] (hz, wall base)
    0xd5033fdf, // isb
    0xd53be04e, // mrs   x14, cntvct_el0
    0xd53be04f, // mrs   x15, cntvct_el0    (Cortex-A73 Erratum 858921)
    0xca0f01d0, // eor   x16, x14, x15
    0xf260021f, // tst   x16, #(1 << 32)
    0x9a8f11ce, // csel  x14, x14, x15, ne
    0xd50339bf, // dmb   ishld
    0xb940014f, // ldr   w15, [x10]
    0x6b0f017f, // cmp   w11, w15
    0x54000281, // b.ne  syscall            (updated meanwhile)
    0x3700026b, // tbnz  w11, #0, syscall   (being updated)
    0xb400024c, // cbz   x12, syscall       (never written)
    0x9acc09cf, // udiv  x15, x14, x12      (q = counter / hz)
    0x9b0cb9f0, // msub  x16, x15, x12, x14 (r = counter % hz)
    0xd2994011, // mov   x17, #0xca00
    0xf2a77351, // movk  x17, #0x3b9a, lsl #16 (1e9)
    0x9b117e10, // mul   x16, x16, x17
    0x9acc0a10, // udiv  x16, x16, x12      (r * 1e9 / hz)
    0x9b1141ee, // madd  x14, x15, x17, x16 (q * 1e9 + that)
    0x52800429, // mov   w9, #WALL (0x21)
    0x1ac02529, // lsr   w9, w9, w0
    0x36000069, // tbz   w9, #0, 1f
    0xab0d01ce, // adds  x14, x14, x13      (+ wall base,
    0xda9f31ce, // csinv x14, x14, xzr, lo   saturating)
    0x9ad109cf, // 1: udiv x15, x14, x17    (seconds)
    0x9b11b9f0, // msub  x16, x15, x17, x14 (nanoseconds)
    0xa900402f, // stp   x15, x16, [x1]
    0x52800000, // mov   w0, #0
    0xd65f03c0, // ret
    0xd2800e28, // syscall: mov x8, #113
    0xd4000001, // svc   #0
    0xd65f03c0, // ret
];
pub const SVC: usize = 38;

// ---- the image ----

const EHDR: usize = 64;
const PHDR: usize = 56;
const DYN_AT: usize = EHDR + 2 * PHDR; // 176
const DYN_COUNT: usize = 10;
const SYM_AT: usize = DYN_AT + 16 * DYN_COUNT; // 336
const HASH_AT: usize = SYM_AT + 2 * 24; // 384
const VERSYM_AT: usize = HASH_AT + 5 * 4; // 404
const VERDEF_AT: usize = VERSYM_AT + 2 * 2; // 408
const STR_AT: usize = VERDEF_AT + 2 * 28; // 464
/// The string table: "", the soname, the version, the symbol.
const STR_SONAME: usize = 1;
const STR_VERSION: usize = STR_SONAME + SONAME.len() + 1;
const STR_SYMBOL: usize = STR_VERSION + VERSION.len() + 1;
const STR_SIZE: usize = STR_SYMBOL + SYMBOL.len() + 1;
pub const LEN: usize = CODE_AT + 4 * CODE.len();

const DT_NULL: u64 = 0;
const DT_HASH: u64 = 4;
const DT_STRTAB: u64 = 5;
const DT_SYMTAB: u64 = 6;
const DT_STRSZ: u64 = 10;
const DT_SYMENT: u64 = 11;
const DT_SONAME: u64 = 14;
const DT_VERSYM: u64 = 0x6fff_fff0;
const DT_VERDEF: u64 = 0x6fff_fffc;
const DT_VERDEFNUM: u64 = 0x6fff_fffd;

/// The SysV ELF hash (vd_hash).
pub const fn elf_hash(s: &[u8]) -> u32 {
    let mut h: u32 = 0;
    let mut i = 0;
    while i < s.len() {
        h = (h << 4).wrapping_add(s[i] as u32);
        let g = h & 0xf000_0000;
        h ^= g >> 24;
        h &= !g;
        i += 1;
    }
    h
}

const fn put(b: &mut [u8; LEN], at: usize, v: u64, n: usize) {
    let mut i = 0;
    while i < n {
        b[at + i] = (v >> (8 * i)) as u8;
        i += 1;
    }
}
const fn put_str(b: &mut [u8; LEN], at: usize, s: &[u8]) {
    let mut i = 0;
    while i < s.len() {
        b[at + i] = s[i];
        i += 1;
    }
}

const fn build() -> [u8; LEN] {
    assert!(STR_AT + STR_SIZE <= CODE_AT && CODE_AT % 16 == 0);
    let mut b = [0u8; LEN];
    // ELF header: ELF64, little-endian, ET_DYN, EM_AARCH64.
    put_str(&mut b, 0, b"\x7fELF\x02\x01\x01");
    put(&mut b, 16, 3, 2); // e_type ET_DYN
    put(&mut b, 18, 183, 2); // e_machine EM_AARCH64
    put(&mut b, 20, 1, 4); // e_version
    put(&mut b, 24, CODE_AT as u64, 8); // e_entry (the one function)
    put(&mut b, 32, EHDR as u64, 8); // e_phoff
    put(&mut b, 40, 0, 8); // e_shoff: no sections (as stripped)
    put(&mut b, 52, EHDR as u64, 2); // e_ehsize
    put(&mut b, 54, PHDR as u64, 2); // e_phentsize
    put(&mut b, 56, 2, 2); // e_phnum
    put(&mut b, 58, 64, 2); // e_shentsize
    // PT_LOAD: the whole image at 0, read-execute.
    let p = EHDR;
    put(&mut b, p, 1, 4);
    put(&mut b, p + 4, 4 | 1, 4); // PF_R | PF_X
    put(&mut b, p + 32, LEN as u64, 8); // p_filesz
    put(&mut b, p + 40, LEN as u64, 8); // p_memsz
    put(&mut b, p + 48, 0x1000, 8);
    // PT_DYNAMIC.
    let p = EHDR + PHDR;
    put(&mut b, p, 2, 4);
    put(&mut b, p + 4, 4, 4); // PF_R
    put(&mut b, p + 8, DYN_AT as u64, 8);
    put(&mut b, p + 16, DYN_AT as u64, 8);
    put(&mut b, p + 24, DYN_AT as u64, 8);
    put(&mut b, p + 32, (16 * DYN_COUNT) as u64, 8);
    put(&mut b, p + 40, (16 * DYN_COUNT) as u64, 8);
    put(&mut b, p + 48, 8, 8);
    // The dynamic section (addresses relative to the image).
    let dynamic: [(u64, u64); DYN_COUNT] = [
        (DT_HASH, HASH_AT as u64),
        (DT_STRTAB, STR_AT as u64),
        (DT_SYMTAB, SYM_AT as u64),
        (DT_STRSZ, STR_SIZE as u64),
        (DT_SYMENT, 24),
        (DT_SONAME, STR_SONAME as u64),
        (DT_VERSYM, VERSYM_AT as u64),
        (DT_VERDEF, VERDEF_AT as u64),
        (DT_VERDEFNUM, 2),
        (DT_NULL, 0),
    ];
    let mut i = 0;
    while i < DYN_COUNT {
        put(&mut b, DYN_AT + 16 * i, dynamic[i].0, 8);
        put(&mut b, DYN_AT + 16 * i + 8, dynamic[i].1, 8);
        i += 1;
    }
    // Symbol 1 (0 is the null symbol): the function, global, in section 1.
    let s = SYM_AT + 24;
    put(&mut b, s, STR_SYMBOL as u64, 4);
    b[s + 4] = 1 << 4 | 2; // STB_GLOBAL, STT_FUNC
    put(&mut b, s + 6, 1, 2); // st_shndx: defined
    put(&mut b, s + 8, CODE_AT as u64, 8);
    put(&mut b, s + 16, (4 * CODE.len()) as u64, 8);
    // SysV hash: one bucket holding symbol 1, two chain entries.
    put(&mut b, HASH_AT, 1, 4); // nbucket
    put(&mut b, HASH_AT + 4, 2, 4); // nchain (= the symbols)
    put(&mut b, HASH_AT + 8, 1, 4); // bucket[0]
    // Version indexes: symbol 0 local, symbol 1 LINUX_2.6.39 (2).
    put(&mut b, VERSYM_AT + 2, 2, 2);
    // Version definitions: the base (the soname, index 1), then LINUX_2.6.39 (2).
    let names = [(STR_SONAME, SONAME.as_bytes(), 1u64), (STR_VERSION, VERSION.as_bytes(), 0)];
    let mut i = 0;
    while i < 2 {
        let d = VERDEF_AT + 28 * i;
        put(&mut b, d, 1, 2); // vd_version
        put(&mut b, d + 2, names[i].2, 2); // vd_flags: VER_FLG_BASE for the base
        put(&mut b, d + 4, (i + 1) as u64, 2); // vd_ndx
        put(&mut b, d + 6, 1, 2); // vd_cnt
        put(&mut b, d + 8, elf_hash(names[i].1) as u64, 4);
        put(&mut b, d + 12, 20, 4); // vd_aux: right after
        put(&mut b, d + 16, if i == 0 { 28 } else { 0 }, 4); // vd_next
        put(&mut b, d + 20, names[i].0 as u64, 4); // vda_name
        i += 1;
    }
    put_str(&mut b, STR_AT + STR_SONAME, SONAME.as_bytes());
    put_str(&mut b, STR_AT + STR_VERSION, VERSION.as_bytes());
    put_str(&mut b, STR_AT + STR_SYMBOL, SYMBOL.as_bytes());
    let mut i = 0;
    while i < CODE.len() {
        put(&mut b, CODE_AT + 4 * i, CODE[i] as u64, 4);
        i += 1;
    }
    b
}

/// The vDSO, as the app sees it at AT_SYSINFO_EHDR.
pub const IMAGE: [u8; LEN] = build();
