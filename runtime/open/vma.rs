//! Memory-protection rules for open apps, as plain functions over a sorted
//! region list (no kernel calls, so the host tests in tests/memprot_host.rs
//! and tests/memres_host.rs run them directly): what the hardware gives a
//! page, the W^X policy, which accesses a region allows, the one check every
//! copy between the runtime and app memory passes, and the randomized
//! address-space layout.
//!
//! The rules (see README.md, "Memory protection"):
//! - A hardware page gets the OR of the protections of the regions in it:
//!   read-only, read-write or read-execute. It is never writable and
//!   executable, and everything not executable is Execute-Never. The rules
//!   hold for any page size that regions are multiples of: `hardware` and
//!   `union` take the page's range from the caller (procmgr.rs). With 4 KiB
//!   pages a page holds one region, so it has exactly that region's rights.
//! - Executable memory comes only from the program loader (and the runtime's
//!   trampoline page). mmap and mprotect cannot create it and cannot make a
//!   region writable and executable.
//! - A 64 KiB window (WINDOW, the largest hardware page the runtime has
//!   used) that holds code holds nothing else. The loader refuses a program
//!   that breaks this, and mmap, brk and mprotect cannot put any other region
//!   (whatever its protection) in such a window, so nothing but the loader
//!   ever fills one, whatever the page size.
//! - The runtime copies to or from app memory only after `permits` (or
//!   `buffer`, which also makes the copy's buffer) has checked the whole
//!   range against the regions. A file write or ftruncate grows the file's
//!   contents only through `resize_file` (bounded, fallible).
//! - mprotect may drop write from a program's PT_GNU_RELRO (it is never near
//!   code): every static PIE does so before main (tools/relro_seal.rs).
use alloc::vec::Vec;

/// The runtime serves AArch64 programs (built for aarch64-unknown-none, the
/// 64-bit Open Runtime): every app is then an ELF64 AArch64 program placed by
/// `Layout64`, the 47-bit layout below, above 4 GiB. False on the host and for
/// the AArch32 runtime.
pub const WIDE: bool = cfg!(all(target_arch = "aarch64", target_os = "none"));

/// An address in an app, of either ABI: 64 bits wide everywhere in the
/// runtime (regions, pages, copies, the loader), so an AArch64 address is
/// never cut to 32 and an AArch32 one is the same number. Every rule here
/// works on whole addresses: a range that would wrap is refused, not cut.
pub type Va = u64;

pub const PROT_READ: u32 = 1;
pub const PROT_WRITE: u32 = 2;
pub const PROT_EXEC: u32 = 4;
/// A JIT region (beside the protection, in a region's `prot`): anonymous
/// memory an app holding the `jit` permission (policy.rs) maps for code it
/// writes itself, as LibJS's optimizing JIT does. Its pages may change
/// between read+execute and read+write as often as the app likes, a page
/// at a time, but are never writable and executable at once; the process
/// manager unifies the caches whenever a page becomes executable
/// (procmgr.rs `set`). Only the Open Runtime sets it (syscall.rs `mmap`).
pub const PROT_JIT: u32 = 0x10;

/// App address-space layout: the fixed bounds the random layout stays within.
pub const MMAP_BASE: Va = 0x4000_0000;
pub const MMAP_TOP: Va = 0xb000_0000;
pub const STACK_TOP: Va = 0xbf00_0000;
pub const STACK_SIZE: Va = 8 << 20;
/// The trampoline page (thread i starts at stubs + 8 * i) is one of these pages.
pub const STUBS_BASE: Va = 0xbf10_0000;
pub const STUBS_PAGES: Va = 224;
/// Highest address an app may use; the kernel starts at 0xe0000000.
pub const USER_TOP: Va = 0xc000_0000;
const PIE_BASE: Va = 0x0040_0000;
/// The W^X policy's unit, and the layout's: 64 KiB.
const WINDOW: Va = 0x1_0000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Vma {
    pub start: Va,
    pub end: Va,
    pub prot: u32,
}

/// How the app's mapping of one hardware page is set up.
pub const HW_NONE: u8 = 0;
pub const HW_R: u8 = 1;
pub const HW_RW: u8 = 3;
pub const HW_RX: u8 = 5;

/// The mapping for a page whose regions' protections OR to `prot`. ARMv7
/// short descriptors have no write-only or execute-only pages, so both imply
/// read. Write wins over execute: a page is never both (the policy below
/// keeps the two out of one page; this is the backstop).
pub fn hardware(prot: u32) -> u8 {
    if prot & 7 == 0 {
        HW_NONE
    } else if prot & PROT_WRITE != 0 {
        HW_RW
    } else if prot & PROT_EXEC != 0 {
        HW_RX
    } else {
        HW_R
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    Read,
    Write,
    Exec,
}

/// The access behind a seL4 VM fault: message register 2 is nonzero for an
/// instruction fetch, register 3 is the fault status register (the kernel is
/// not built as a hypervisor, so it is the raw DFSR, whose bit 11 is set for a write).
/// On AArch64 (`WIDE`) it is ESR_EL1, whose WnR is bit 6.
pub fn access(prefetch: u32, fsr: u32) -> Access {
    let wnr = if WIDE { 1 << 6 } else { 1 << 11 };
    if prefetch != 0 {
        Access::Exec
    } else if fsr & wnr != 0 {
        Access::Write
    } else {
        Access::Read
    }
}

impl Access {
    /// Whether a region with `prot` allows it.
    pub fn allowed(self, prot: u32) -> bool {
        match self {
            Access::Read => prot & 7 != 0,
            Access::Write => prot & PROT_WRITE != 0,
            Access::Exec => prot & PROT_EXEC != 0,
        }
    }
    /// Whether a page mapped as `hw` lets it through.
    pub fn served(self, hw: u8) -> bool {
        match self {
            Access::Read => hw != HW_NONE,
            Access::Write => hw == HW_RW,
            Access::Exec => hw == HW_RX,
        }
    }
}

/// Index of the first region ending above `va` (regions are sorted and disjoint).
fn first(vmas: &[Vma], va: Va) -> usize {
    vmas.partition_point(|v| v.end <= va)
}

pub fn find(vmas: &[Vma], va: Va) -> Option<&Vma> {
    vmas.get(first(vmas, va)).filter(|v| v.start <= va)
}

/// Marks a `union` that found at least one region, even one with no access.
pub const ANY: u32 = 8;

/// The OR of the protections of the regions touching [start, end), with ANY
/// set if there is one; 0 if there is none.
pub fn union(vmas: &[Vma], start: Va, end: Va) -> u32 {
    let mut prot = 0;
    if start < end {
        for v in &vmas[first(vmas, start)..] {
            if v.start >= end {
                break;
            }
            prot |= v.prot | ANY;
        }
    }
    prot
}

/// Whether every byte of [start, start + len) lies in a region whose
/// protection has a bit of `mask` (mask ANY: in any region at all).
pub fn permits(vmas: &[Vma], start: Va, len: usize, mask: u32) -> bool {
    if len == 0 {
        return true;
    }
    let Some(end) = Va::try_from(len).ok().and_then(|l| start.checked_add(l)) else { return false };
    let mut at = start;
    for v in &vmas[first(vmas, start)..] {
        if v.start > at || (v.prot | ANY) & mask == 0 {
            return false;
        }
        if v.end >= end {
            return true;
        }
        at = v.end;
    }
    false
}

/// The buffer for a system call that copies `len` bytes in from app memory
/// at `va`: zeroed, and made only once all of [va, va + len) is known to be
/// the app's to read. The length is the app's word, so it is never trusted
/// with the runtime's heap: None if the range is not readable (nothing is
/// allocated), and None if the heap cannot hold it (the call fails; the
/// runtime does not).
pub fn buffer(vmas: &[Vma], va: Va, len: usize) -> Option<Vec<u8>> {
    if !permits(vmas, va, len, 7) || len > isize::MAX as usize {
        return None;
    }
    if len == 0 {
        return Some(Vec::new());
    }
    // As `vec![0; len]`, but a heap too small for it is None, not the end of
    // the runtime. The layout is valid: align 1, and 0 < len <= isize::MAX.
    unsafe {
        let p = alloc::alloc::alloc_zeroed(core::alloc::Layout::from_size_align_unchecked(len, 1));
        (!p.is_null()).then(|| Vec::from_raw_parts(p, len, len))
    }
}

/// The largest in-memory file (/tmp, /data) a write or ftruncate may make.
pub const FILE_MAX: u64 = 16 << 20;
pub const EFBIG: i32 = -27;
pub const ENOSPC: i32 = -28;

/// Sizes a file's contents to `end` bytes, zero-filled: for a write ending
/// there (`shrink` false: a file only grows) or an ftruncate (`shrink`
/// true). `end` comes from the app's offset and length, so it is never
/// trusted with the runtime's heap: EFBIG past FILE_MAX (no wrap, no cut to
/// 32 bits), ENOSPC when the heap cannot hold it (the call fails; the runtime
/// does not). On Ok, [0, end) is in `content`.
pub fn resize_file(content: &mut Vec<u8>, end: u64, shrink: bool) -> Result<(), i32> {
    if end > FILE_MAX {
        return Err(EFBIG);
    }
    let end = end as usize;
    if end > content.len() {
        if end > content.capacity() {
            let add = grown(content.len(), content.capacity(), end) - content.len();
            content.try_reserve_exact(add).map_err(|_| ENOSPC)?;
        }
        content.resize(end, 0);
    } else if shrink {
        content.truncate(end);
    }
    Ok(())
}

/// The buffer `resize_file` leaves a file with when it makes it `end` bytes
/// long: the file is `len` long in a buffer of `held`. Large files (past
/// 64 KiB) grow in 1 MiB steps instead of doubling (which asks the 32 MiB
/// files heap for 8 + 16 = 24 MiB on a 9 MiB file). The /tmp quota counts
/// this (tmpquota.rs `grow`), so the two cannot differ.
pub fn grown(len: usize, held: usize, end: usize) -> usize {
    if end <= held {
        held
    } else if end > 65536 {
        end.max(len + (1 << 20))
    } else {
        end
    }
}

pub fn page_down(v: Va) -> Va {
    v & !(WINDOW - 1)
}
pub fn page_up(v: Va) -> Va {
    v.saturating_add(WINDOW - 1) & !(WINDOW - 1)
}

/// The W^X policy for an app changing its own memory: whether giving
/// [start, end) the protection `prot` is refused. `fresh` is a new mapping
/// (mmap, brk); otherwise a change to regions that exist (mprotect).
pub fn refuses(vmas: &[Vma], start: Va, end: Va, prot: u32, fresh: bool) -> bool {
    // A JIT region (fresh, or one whose 64 KiB windows hold nothing else):
    // any protection but writable and executable at once.
    if prot & PROT_JIT != 0 {
        if prot & (PROT_WRITE | PROT_EXEC) == PROT_WRITE | PROT_EXEC {
            return true;
        }
        return if fresh { foreign_neighbours(vmas, start, end) } else { !jit_only(vmas, start, end) };
    }
    if prot & PROT_EXEC != 0 {
        // Never writable and executable; and code comes only from the loader,
        // so a change may keep execute where every part has it, never add it.
        if prot & PROT_WRITE != 0 || fresh {
            return true;
        }
        for v in &vmas[first(vmas, start)..] {
            if v.start >= end {
                break;
            }
            if v.prot & PROT_EXEC == 0 || v.prot & PROT_JIT != 0 {
                return true;
            }
        }
    }
    // Nothing that is not code goes into a 64 KiB window that keeps code after
    // the change: the hardware runs the whole page, so a read-only or even
    // inaccessible region there (filled from a file, say) would be code.
    // A JIT region counts as code here: its pages may be executable later.
    prot & PROT_EXEC == 0
        && (union(vmas, page_down(start), start) | union(vmas, end, page_up(end))) & (PROT_EXEC | PROT_JIT) != 0
}

/// Whether a region that is not JIT shares a 64 KiB window with [start, end)
/// outside it: a fresh JIT region keeps its windows to itself.
fn foreign_neighbours(vmas: &[Vma], start: Va, end: Va) -> bool {
    let (lo, hi) = (page_down(start), page_up(end));
    vmas[first(vmas, lo)..]
        .iter()
        .take_while(|v| v.start < hi)
        .any(|v| v.prot & PROT_JIT == 0 && (v.start < start || v.end > end) && !(v.start >= start && v.end <= end))
}

/// Whether every byte of [start, end), and of the 64 KiB windows it
/// touches, lies in JIT regions: `protect` keeps the JIT mark there, and the
/// window rule (code alone in a window) does not apply between JIT pages.
pub fn jit_only(vmas: &[Vma], start: Va, end: Va) -> bool {
    let (lo, hi) = (page_down(start), page_up(end));
    let mut at = lo;
    for v in &vmas[first(vmas, lo)..] {
        if v.start >= hi || v.start > at || v.prot & PROT_JIT == 0 {
            break;
        }
        at = v.end;
    }
    at >= hi
}

/// Whether a 64 KiB window touched by [start, end) holds code.
pub fn near_code(vmas: &[Vma], start: Va, end: Va) -> bool {
    union(vmas, page_down(start), page_up(end)) & PROT_EXEC != 0
}

/// Whether some 64 KiB window holds code and anything else: a region that is
/// writable and executable, or an executable region sharing its pages with
/// one that is not. The loader refuses such a program; `refuses` keeps an
/// app from getting there.
pub fn mixed(vmas: &[Vma]) -> bool {
    // (JIT regions keep their own rule, `refuses`.)
    vmas.iter().any(|v| {
        v.prot & PROT_EXEC != 0
            && v.prot & PROT_JIT == 0
            && (v.prot & PROT_WRITE != 0
                || vmas[first(vmas, page_down(v.start))..]
                    .iter()
                    .take_while(|u| u.start < page_up(v.end))
                    .any(|u| u.prot & PROT_EXEC == 0))
    })
}

/// Mark [start, end) with `prot`, replacing whatever was there.
pub fn insert(vmas: &mut Vec<Vma>, start: Va, end: Va, prot: u32) {
    carve(vmas, start, end);
    let at = vmas.partition_point(|v| v.start < start);
    vmas.insert(at, Vma { start, end, prot });
}

/// The most regions one app may have (as Linux's vm.max_map_count, which
/// is 65530 there): the process manager keeps every app's regions in its
/// own 8 MiB heap (system/procmgr/README.md), and twelve apps at this
/// bound take about 2.4 MiB of it. A call that would go past it is ENOMEM.
pub const MAX_REGIONS: usize = 8192;

/// Whether [start, end) may change with `adds` new regions (mmap: 1;
/// munmap, mprotect: 0) and the regions it splits at its ends, and stay
/// within MAX_REGIONS.
pub fn room(vmas: &[Vma], start: Va, end: Va, adds: usize) -> bool {
    let splits = vmas.iter().filter(|v| (v.start < start && v.end > start) || (v.start < end && v.end > end)).count();
    vmas.len() + adds + splits <= MAX_REGIONS
}

/// Join neighbouring regions with the same protection (procmgr.rs, after
/// mprotect and brk; the Open Runtime's copy of an app's regions does the
/// same, runtime/open/memory.rs).
pub fn merge(vmas: &mut Vec<Vma>) {
    let mut out: Vec<Vma> = Vec::with_capacity(vmas.len());
    for v in vmas.drain(..) {
        if let Some(last) = out.last_mut() {
            if last.end == v.start && last.prot == v.prot {
                last.end = v.end;
                continue;
            }
        }
        out.push(v);
    }
    *vmas = out;
}

/// Remove [start, end) from the regions, splitting any that straddle it.
pub fn carve(vmas: &mut Vec<Vma>, start: Va, end: Va) {
    let mut out = Vec::with_capacity(vmas.len() + 1);
    for v in vmas.drain(..) {
        if v.end <= start || v.start >= end {
            out.push(v);
            continue;
        }
        if v.start < start {
            out.push(Vma { start: v.start, end: start, prot: v.prot });
        }
        if v.end > end {
            out.push(Vma { start: end, end: v.end, prot: v.prot });
        }
    }
    *vmas = out;
}

/// Where a program's parts go. Everything is a multiple of 64 KiB (the
/// policy's window) except the stack pointer's padding. The bounds of the
/// ABI's address space come with it: the AArch32 one below 3 GiB, or
/// `Layout64`'s (`From<Layout64>`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layout {
    /// Load address of a position-independent executable (ET_DYN).
    pub pie_base: Va,
    /// Distance from the end of the program to the start of the heap (brk).
    pub brk_gap: Va,
    /// mmap hands out addresses downward from here.
    pub mmap_top: Va,
    pub stack_top: Va,
    /// Bytes left unused at the top of the stack.
    pub stack_pad: Va,
    /// The trampoline page.
    pub stubs: Va,
    /// The program and its heap stay below here; mmap's area starts here.
    pub mmap_base: Va,
    /// Highest address the app may use.
    pub user_top: Va,
}

impl Layout {
    /// The layout before randomization, for tests that need known addresses.
    pub const fn fixed() -> Layout {
        Layout { pie_base: PIE_BASE, brk_gap: 0, mmap_top: MMAP_TOP, stack_top: STACK_TOP, stack_pad: 0, stubs: STUBS_BASE,
                 mmap_base: MMAP_BASE, user_top: USER_TOP }
    }
    /// The layout of the ABI this runtime serves, before randomization.
    pub fn native() -> Layout {
        if WIDE { Layout64::fixed().into() } else { Layout::fixed() }
    }
    /// A random layout for the ABI this runtime serves: `Layout64` for an
    /// AArch64 runtime (`WIDE`), `random` otherwise.
    pub fn native_random(bytes: &[u8]) -> Layout {
        if WIDE { Layout64::random(bytes).into() } else { Layout::random(bytes) }
    }

    /// A layout from 24 random bytes: 12 bits of 64 KiB steps for the PIE
    /// base and for mmap, 11 for the stack (plus 8 bits of 16-byte padding),
    /// 8 for the heap gap, and one of 224 trampoline pages.
    pub fn random(bytes: &[u8]) -> Layout {
        // Six little-endian words; a short slice leaves the rest zero.
        let mut r = [0 as Va; 6];
        for (word, b) in r.iter_mut().zip(bytes.chunks_exact(4)) {
            *word = Va::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        }
        Layout {
            pie_base: PIE_BASE + (r[0] & 0xfff) * WINDOW,
            brk_gap: (r[1] & 0xff) * WINDOW,
            mmap_top: MMAP_TOP - (r[2] & 0xfff) * WINDOW,
            stack_top: STACK_TOP - (r[3] & 0x7ff) * WINDOW,
            stack_pad: (r[4] & 0xff) * 16,
            stubs: STUBS_BASE + (r[5] % STUBS_PAGES) * WINDOW,
            mmap_base: MMAP_BASE,
            user_top: USER_TOP,
        }
    }
}

// ---- the AArch64 layout ----

/// An AArch64 app's address space (the kernel gives user space 47 bits,
/// runtime/arch AARCH64.user_top). Sparse and wide: the PIE, its heap, mmap,
/// the stack and the trampoline page each move within their own band, every
/// band lies above 4 GiB (so an address cut to 32 bits anywhere in the
/// runtime faults instead of reaching other memory), and the mmap band leaves
/// tens of TiB for the PROT_NONE reservations a JavaScript engine makes
/// (LibJS reserves 64 GiB and more). Units are WINDOW (64 KiB), as above, so
/// the W^X window rule holds unchanged.
pub const USER_TOP64: u64 = 0x8000_0000_0000;
pub const PIE_BASE64: u64 = 0x1000_0000_0000;
pub const MMAP_BASE64: u64 = 0x2000_0000_0000;
pub const MMAP_TOP64: u64 = 0x7000_0000_0000;
pub const STACK_TOP64: u64 = 0x7ff0_0000_0000;
pub const STUBS_BASE64: u64 = 0x7ff8_0000_0000;
pub const STUBS_PAGES64: u64 = 4096;
/// Random bits of each band, in WINDOW steps.
pub const PIE_BITS64: u32 = 24;
pub const BRK_BITS64: u32 = 12;
pub const MMAP_BITS64: u32 = 28;
pub const STACK_BITS64: u32 = 22;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layout64 {
    pub pie_base: u64,
    pub brk_gap: u64,
    pub mmap_top: u64,
    pub stack_top: u64,
    pub stack_pad: u64,
    pub stubs: u64,
}

impl Layout64 {
    pub const fn fixed() -> Layout64 {
        Layout64 { pie_base: PIE_BASE64, brk_gap: 0, mmap_top: MMAP_TOP64, stack_top: STACK_TOP64, stack_pad: 0, stubs: STUBS_BASE64 }
    }
    /// A layout from 24 random bytes, as `Layout::random`: 24 bits for the
    /// PIE base, 12 for the heap gap, 28 for mmap, 22 for the stack (plus 8
    /// bits of 16-byte padding), and one of 4096 trampoline pages.
    pub fn random(bytes: &[u8]) -> Layout64 {
        let mut r = [0u64; 6];
        for (word, b) in r.iter_mut().zip(bytes.chunks_exact(4)) {
            *word = u64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        }
        let w = WINDOW;
        let bits = |v: u64, n: u32| v & ((1u64 << n) - 1);
        Layout64 {
            pie_base: PIE_BASE64 + bits(r[0], PIE_BITS64) * w,
            brk_gap: bits(r[1], BRK_BITS64) * w,
            mmap_top: MMAP_TOP64 - bits(r[2], MMAP_BITS64) * w,
            stack_top: STACK_TOP64 - bits(r[3], STACK_BITS64) * w,
            stack_pad: (r[4] & 0xff) * 16,
            stubs: STUBS_BASE64 + (r[5] % STUBS_PAGES64) * w,
        }
    }
}

/// An AArch64 app's layout, with its bounds: the program and heap below the
/// mmap band, mmap from MMAP_BASE64, everything below USER_TOP64.
impl From<Layout64> for Layout {
    fn from(l: Layout64) -> Layout {
        Layout { pie_base: l.pie_base, brk_gap: l.brk_gap, mmap_top: l.mmap_top, stack_top: l.stack_top, stack_pad: l.stack_pad,
                 stubs: l.stubs, mmap_base: MMAP_BASE64, user_top: USER_TOP64 }
    }
}
