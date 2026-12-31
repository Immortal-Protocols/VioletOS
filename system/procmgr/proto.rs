//! The process manager's requests (system/procmgr/server.rs answers them,
//! runtime/open/memory.rs asks). One `Message` per request on the process
//! manager's endpoint, which only the Open Runtime holds; bulk data goes
//! through one window both map (WINDOW bytes). Plain constants and
//! encoders, no kernel calls: the host tests build both sides with it.
//!
//! A request: `op` the request, `key` the app slot (0..SLOTS), `value` and
//! `arg` small arguments, `data` up to four 64-bit words (`words`). A reply:
//! `op` 0 (OK) or a negative errno as u32, `value`, `arg`, `data` words.
//! The module that includes it names `Message`, `Layout` and `Vma`.
use super::{Layout, Message, Vma};
use alloc::string::String;
use alloc::vec::Vec;

/// The shared window: requests' and replies' bulk data.
pub const WINDOW: usize = 0x1_0000;
/// App slots (processes) the process manager keeps (runtime/open/mod.rs
/// MAX_APPS). Up to 32 on the Moto G Play: 32 x 4 MiB slices carved from
/// PM_SLOT_KERNEL (64 MiB) + PM_SLOT_KERNEL2..4 (32 + 16 + 16 MiB), with pool
/// and view page tables isolated in PM_SLOT_TABLES (8 MiB).
pub const SLOTS: usize = if cfg!(any(fogona_board, measure_play, measure_slots32)) { 32 } else { 12 };

// ---- boot ----
/// The runtime's heap: answered with `value` = app slots made (kernel
/// memory slices), words [heap pages mapped at the runtime's POOL_VA,
/// pages apps may hold, pages in the pool].
pub const BOOT: u32 = 1;
/// `value` pages of the pool's top for the runtime's unpacked /apps image,
/// mapped in the runtime at their pool addresses: answered with words
/// [address]. Only before SEAL.
pub const IMAGE: u32 = 2;
/// Boot is over: no IMAGE after this.
pub const SEAL: u32 = 3;

// ---- address spaces ----
/// A new, empty address space (with its CNode) in slot `key`.
pub const NEW: u32 = 4;
/// Slot `key` is free again: its kernel memory revoked (every thread and
/// table goes), its pages and screen surface back to the pool.
pub const DROP: u32 = 5;
/// Slot `key`'s pages back to the pool (its kernel objects stay until DROP).
pub const DESTROY: u32 = 6;
/// A thread in slot `key`: thread number `value`, its fault endpoint badge
/// `arg`; words [the Open Runtime's slot for the TCB, and for the
/// scheduling context (MCS; 0 none)]. The process manager makes them from
/// the slot's kernel memory and copies them into the Open Runtime's CSpace.
pub const THREAD: u32 = 7;
/// The badge of thread `thread`'s fault endpoint in app slot `slot`: the
/// only badge THREAD mints there (another is EINVAL).
pub fn fault_badge(slot: usize, thread: usize) -> u32 {
    ((slot as u32) << 12) | (thread as u32 + 1)
}
/// The app slot and thread a fault endpoint badge names; None for a badge
/// no app thread has (0, the notification bits).
pub fn fault_sender(badge: u32) -> Option<(usize, usize)> {
    let (slot, thread) = ((badge >> 12) as usize, (badge & 0xfff) as usize);
    (slot < SLOTS && thread != 0).then(|| (slot, thread - 1))
}
/// The rights of an app thread's fault endpoint (the word of
/// seL4_CapRights_t: write 1, read 2, grant 4, grant-reply 8). The kernel
/// delivers a fault only through a capability that may send and
/// grant-reply, and the thread holds it in its app's CNode, so the app can
/// send messages of its own there (runtime/open/sender.rs says what the
/// Open Runtime does with them). It may not receive on it, which would
/// take other apps' faults and calls off the Open Runtime's endpoint and
/// answer them, and may not grant, which would hand the Open Runtime
/// capabilities.
pub const FAULT_EP_RIGHTS: u32 = 1 | 8;
/// Thread `value`'s trampoline to words[0]: answered with words [address].
pub const STUB: u32 = 8;
/// A page fault: `value` the access (0 read, 1 write, 2 execute), words
/// [address]. Answered `value` 1 if the page is mapped to serve it.
pub const FAULT: u32 = 9;
/// Whether a page is mapped at words[0] (`value` 1).
pub const HOLDS: u32 = 10;
/// Copies for system calls, words [start of the whole range, its length,
/// this piece's offset in it, the piece's length]. The whole range is
/// checked against the app's regions on every piece.
pub const READ: u32 = 11;
pub const WRITE: u32 = 12;
/// mmap's file contents, with the loader's rules (procmgr.rs `poke`).
pub const POKE: u32 = 13;
/// A NUL-terminated string from words[0], at most words[1] bytes into the
/// window: `value` its length, `arg` 1 if the NUL was found.
pub const READ_STRING: u32 = 14;
/// Regions: `value` prot, words [start, end].
pub const ADD: u32 = 15;
pub const REMOVE: u32 = 16;
pub const PROTECT: u32 = 17;
/// brk: words [wanted], answered with words [the break].
pub const BRK: u32 = 18;
/// Instructions written: words [start, end].
pub const SYNC_CODE: u32 = 19;
/// fork: slot `key`'s memory copied into slot `value` (made by NEW).
pub const FORK: u32 = 20;
/// execve: slot `key`'s new space counts with slot `value`'s family (the
/// same slot: the family of the space that last ended there).
pub const JOIN: u32 = 21;
/// Loading a program, in steps (`value`): see LOAD_*.
pub const LOAD: u32 = 22;
/// The AArch64 signal gate written into the trampoline page, with the vDSO
/// and its clock data (runtime/arch/vdso64.rs): words [counter frequency,
/// wall-clock base in ns].
pub const GATE64: u32 = 23;
/// A page for words[0] inside a region (procmgr.rs `resolve`).
pub const RESOLVE: u32 = 24;
/// The screen surface: `value` pages for slot `key`, mapped in the Open
/// Runtime at their pool addresses; their pool indexes go to the window
/// (u32 each).
pub const SURFACE: u32 = 25;
/// Map surface page `value` (one of slot `key`'s) at words[0].
pub const MAP: u32 = 26;
/// Batch-map surface pages `[words[1], words[1] + words[2])` (slot `key`'s
/// own screen surface) from `words[0]` on.
pub const SURFACE_MAP: u32 = 42;
/// Drain all prepared surfaces from `surface_pool` back to the pool
/// (`runtime_hide` + `give_back`). Non-slot-bound (`key` ignored).
pub const SURFACE_TRIM: u32 = 43;
/// Pre-warm 1 prepared surface of `value` pages into `surface_pool` if empty
/// and `pool.available() >= value + words[0]`. Non-slot-bound (`key` ignored).
pub const SURFACE_PREWARM: u32 = 44;
/// Slot `key`'s regions, break and layout into the window (`encode_regions`).
pub const REGIONS: u32 = 27;
/// Add a read+exec (never writable) code region for a verified immutable `.so`
/// (from `/lib` or a sealed VBDL1 bundle): words [start, end].
pub const ADD_CODE: u32 = 28;
/// Write immutable `.so` code bytes into a `PROT_READ | PROT_EXEC` region.
pub const POKE_CODE: u32 = 29;
/// New clock data for slot `key`'s vDSO (the wall clock was set): words
/// [counter frequency, wall-clock base in ns], written under its sequence
/// word (vdso64.rs `publish`) while the app may be reading it.
pub const CLOCK64: u32 = 40;

// ---- shared memory objects (memfd_create) ----
// Pages the process manager keeps for no address space, which any number of
// apps may map at once (MAP_SHARED): the Open Runtime's memfd descriptors,
// passed between processes by fork, posix_spawn and SCM_RIGHTS. These name
// no slot (`key` is ignored except by SHM_MAP).
/// A new, empty object: answered `value` its id, words [the page size].
pub const SHM_NEW: u32 = 30;
/// Object `value` is words[0] pages long now (pages past it leave it).
pub const SHM_SIZE: u32 = 31;
/// Bytes of object `value` at offset words[0], words[1] long (at most the
/// window), into or out of the window. A page never written reads as zeros.
pub const SHM_READ: u32 = 32;
pub const SHM_WRITE: u32 = 33;
/// Pages [words[1], words[1] + words[2]) of object `value` mapped into slot
/// `key` from words[0] on, inside its regions, with their rights.
pub const SHM_MAP: u32 = 34;
/// The Open Runtime let go of object `value`: its pages go back to the pool
/// as soon as no app maps them.
pub const SHM_FREE: u32 = 35;

// ---- sealed file objects: the page cache of /lib and sealed bundle files ----
// Objects like the ones above, which the Open Runtime makes for one
// immutable file (runtime/open/memory.rs FileObj) and fills page by page as apps
// first touch their mappings of it. A page is written once, and mapped only
// read-only or read-execute: a writable private mapping (a library's data)
// gets a copy of its own, and so does a later write to a page shared so far.
// They count in no family; all together hold at most a quarter of the apps'
// pages, apart from the memfd objects'. SHM_FREE lets one go.
/// A new object of words[0] pages, none filled: answered as SHM_NEW.
pub const FILE_NEW: u32 = 36;
/// Pages [words[0], words[0] + words[1]) of object `value` from the window
/// (whole pages, at most the window): pages already filled are left as they
/// are. Answered `value` the pages written.
pub const FILE_FILL: u32 = 37;
/// Pages [words[0], words[0] + words[1]) of object `value` mapped into slot
/// `key` from address words[2] on, where its regions are and no page is
/// yet, then the fault at page words[3] (its address | its access: 0 read,
/// 1 write, 2 execute) served from them: `value` 1 if it is.
pub const FILE_MAP: u32 = 38;
/// Pages [words[0], words[0] + words[1]) of file object `value` into the
/// window (whole pages, at most the window), all of them filled already:
/// a read(2) of a sealed file served from the page cache. ENOENT if one is
/// not filled (the runtime reads the file then).
pub const FILE_READ: u32 = 41;
/// madvise(MADV_DONTNEED, MADV_FREE): slot `key`'s own pages in [words[0],
/// words[1]) back to the pool, the regions kept; a later touch gets zeros
/// (or, file-backed, the file's bytes again). Shared memory and the screen
/// keep their pages, as on Linux; the trampoline keeps its own.
pub const DISCARD: u32 = 39;
/// FAULT's `value` | this: bring in only the page asked for (file-backed
/// pages may follow, which only FILE_MAP fills).
pub const FAULT_ALONE: u32 = 4;
/// Measurement images only (cfg measure_rt, docs/open-runtime-instances.md):
/// several Open Runtimes share this process, each its own client (badge).
/// CLAIM: a free app slot for the asking runtime, answered in `value`
/// (ENOMEM when every slot is some runtime's). CLIENT_END: from the
/// supervisor, runtime `key` has stopped: its slots, heap and surfaces go
/// back to the pool; answered `value` pages returned, `arg` page tables
/// kept (a table is never given back). CLIENT_INFO: `value` the pool pages
/// runtime `key` holds outside app slots (heap and surfaces), words
/// [its heap pages, its surface pages, tables made for its view, pool free].
pub const CLAIM: u32 = 45;
pub const CLIENT_END: u32 = 46;
pub const CLIENT_INFO: u32 = 47;
/// The badges: runtime 0 is OPEN_RUNTIME (9); runtime c > 0 is CLIENT_BADGE + c;
/// the supervisor's own requests CLIENT_BADGE + 0xff.
pub const CLIENT_BADGE: u32 = 0x100;
pub const CLIENTS: usize = 16;
/// Shared memory objects at once, and errors only they answer.
pub const SHM_OBJECTS: usize = 4096;
pub const EFBIG: i32 = -27;

/// LOAD steps. HEAD: the first bytes of image `arg` (0 the program, 1 its
/// loader) in the window, words [the file's length, the bytes sent].
/// BEGIN: the layout in the window (`encode_layout`): every region is
/// planned, nothing placed. DATA: bytes of image `arg` from file offset
/// words[0], words[1] long. ARGS: a piece of `encode_args` at words[0],
/// words[1] long. FINISH: the stack; answered words [entry, stack pointer].
pub const LOAD_HEAD: u32 = 1;
pub const LOAD_BEGIN: u32 = 2;
pub const LOAD_DATA: u32 = 3;
pub const LOAD_ARGS: u32 = 4;
pub const LOAD_FINISH: u32 = 5;

/// Why a load failed (`value` of a refused LOAD), for the log.
pub const LOAD_ERRORS: [&str; 4] = [
    "the process manager refused the program",
    "out of memory loading the program",
    "out of memory building the stack",
    "the process manager refused its dynamic loader",
];

pub const EINVAL: i32 = -22;
pub const EFAULT: i32 = -14;
pub const ENOMEM: i32 = -12;
pub const EBUSY: i32 = -16;
pub const EPERM: i32 = -1;

/// The status page: the process manager writes it, the Open Runtime reads
/// it (no request for what the lifecycle polls). u32 words.
pub const STATUS_MAGIC: u32 = 0x4d47_5250;
pub const ST_MAGIC: usize = 0;
pub const ST_AVAILABLE: usize = 1;
pub const ST_TOTAL: usize = 2;
pub const ST_APP_PAGES: usize = 3;
pub const ST_REFUSED: usize = 4;
pub const ST_CAP: usize = 5;
/// Requests answered and requests refused since boot.
pub const ST_SERVED: usize = 6;
pub const ST_DENIED: usize = 7;
/// The process manager's free heap, KiB (its page records: sys.rs `heap_low`).
pub const ST_HEAP_FREE: usize = 8;
/// A panic of the process manager (process.rs `panicked`): PANIC_MAGIC, then
/// four words of the return addresses on its stack, two to a word (the low
/// half first), each as (address - 0x100000) / 4. The supervisor keeps the
/// four as the last fault's message words (supervisor.c last_fault).
pub const ST_PANIC: usize = 9;
pub const PANIC_MAGIC: u32 = 0x434e_4150; // "PANC"
/// Per slot, four words from ST_SLOTS: pool pages owned, page tables, its
/// family's pages, and 1 while an address space is there.
pub const ST_SLOTS: usize = 16;
pub const ST_WORDS: usize = ST_SLOTS + 4 * SLOTS;

pub fn words(m: &Message) -> [u64; 4] {
    let mut w = [0u64; 4];
    for (i, word) in w.iter_mut().enumerate() {
        let mut b = [0u8; 8];
        b.copy_from_slice(&m.data[8 * i..8 * i + 8]);
        *word = u64::from_le_bytes(b);
    }
    w
}
pub fn with_words(mut m: Message, w: &[u64]) -> Message {
    for (i, word) in w.iter().take(4).enumerate() {
        m.data[8 * i..8 * i + 8].copy_from_slice(&word.to_le_bytes());
    }
    m
}
pub fn request(op: u32, slot: usize, value: u32, arg: u32, w: &[u64]) -> Message {
    with_words(Message::new(op, slot as u32, value).with_arg(arg), w)
}
/// An answer: OK, or a negative errno.
pub fn status(m: &Message) -> Result<(), i32> {
    if m.op == 0 { Ok(()) } else { Err(m.op as i32) }
}
pub fn answer(r: Result<(), i32>) -> Message {
    Message::new(match r { Ok(()) => 0, Err(e) => e as u32 }, 0, 0)
}

/// A layout: eight 64-bit words in vma::Layout's field order.
pub const LAYOUT_BYTES: usize = 64;
pub fn encode_layout(l: &Layout, out: &mut [u8]) {
    let w = [l.pie_base, l.brk_gap, l.mmap_top, l.stack_top, l.stack_pad, l.stubs, l.mmap_base, l.user_top];
    for (i, v) in w.iter().enumerate() {
        out[8 * i..8 * i + 8].copy_from_slice(&(*v as u64).to_le_bytes());
    }
}
fn word_at(b: &[u8], at: usize) -> Option<u64> {
    let s = b.get(at..at.checked_add(8)?)?;
    let mut w = [0u8; 8];
    w.copy_from_slice(s);
    Some(u64::from_le_bytes(w))
}
pub fn decode_layout(b: &[u8]) -> Option<Layout> {
    let w = |i: usize| word_at(b, 8 * i);
    Some(Layout {
        pie_base: w(0)?,
        brk_gap: w(1)?,
        mmap_top: w(2)?,
        stack_top: w(3)?,
        stack_pad: w(4)?,
        stubs: w(5)?,
        mmap_base: w(6)?,
        user_top: w(7)?,
    })
}

/// Regions: the break's start and the break, the layout, how many regions
/// there are, then as many of them from `from` on as the window holds, each
/// as start, end and prot (u64 each). An app may have more than one window
/// holds (up to vma.rs MAX_REGIONS): REGIONS is asked again from where the
/// last answer ended (memory.rs `refresh`).
pub const fn max_regions() -> usize {
    (WINDOW - 16 - LAYOUT_BYTES - 8) / 24
}
/// Returns how many regions went into `out`.
pub fn encode_regions(brk_start: u64, brk: u64, layout: &Layout, vmas: &[Vma], from: usize, out: &mut [u8]) -> usize {
    out[..8].copy_from_slice(&brk_start.to_le_bytes());
    out[8..16].copy_from_slice(&brk.to_le_bytes());
    encode_layout(layout, &mut out[16..16 + LAYOUT_BYTES]);
    let mut at = 16 + LAYOUT_BYTES;
    out[at..at + 8].copy_from_slice(&(vmas.len() as u64).to_le_bytes());
    at += 8;
    let page = vmas.get(from..).unwrap_or(&[]);
    let page = &page[..page.len().min(max_regions()).min((out.len() - at) / 24)];
    for v in page {
        out[at..at + 8].copy_from_slice(&v.start.to_le_bytes());
        out[at + 8..at + 16].copy_from_slice(&v.end.to_le_bytes());
        out[at + 16..at + 24].copy_from_slice(&u64::from(v.prot).to_le_bytes());
        at += 24;
    }
    page.len()
}
/// One answer to REGIONS holding `n` regions: the break's start, the
/// break, the layout, the app's whole count, and those `n`.
pub fn decode_regions(b: &[u8], n: usize) -> Option<(u64, u64, Layout, usize, Vec<Vma>)> {
    let layout = decode_layout(b.get(16..16 + LAYOUT_BYTES)?)?;
    let mut at = 16 + LAYOUT_BYTES;
    let total = word_at(b, at)? as usize;
    at += 8;
    if n > max_regions() || total > super::vma::MAX_REGIONS + 64 {
        return None;
    }
    let mut vmas = Vec::with_capacity(n);
    for _ in 0..n {
        vmas.push(Vma { start: word_at(b, at)?, end: word_at(b, at + 8)?, prot: word_at(b, at + 16)? as u32 });
        at += 24;
    }
    Some((word_at(b, 0)?, word_at(b, 8)?, layout, total, vmas))
}

/// argv and envp for LOAD_ARGS: the 16 random bytes, a u32 count of argv
/// and of envp, then each string with its NUL.
pub fn encode_args(argv: &[String], envp: &[String], random: &[u8; 16]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(random);
    out.extend_from_slice(&(argv.len() as u32).to_le_bytes());
    out.extend_from_slice(&(envp.len() as u32).to_le_bytes());
    for s in argv.iter().chain(envp) {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    }
    out
}
pub fn decode_args(b: &[u8]) -> Option<(Vec<String>, Vec<String>, [u8; 16])> {
    let mut random = [0u8; 16];
    random.copy_from_slice(b.get(..16)?);
    let count = |at: usize| -> Option<usize> {
        let mut w = [0u8; 4];
        w.copy_from_slice(b.get(at..at + 4)?);
        Some(u32::from_le_bytes(w) as usize)
    };
    let (na, ne) = (count(16)?, count(20)?);
    let mut strings = b.get(24..)?.split(|&c| c == 0);
    let mut take = |n: usize| -> Option<Vec<String>> {
        let mut v = Vec::with_capacity(n.min(4096));
        for _ in 0..n {
            v.push(String::from(core::str::from_utf8(strings.next()?).ok()?));
        }
        Some(v)
    };
    let argv = take(na)?;
    let envp = take(ne)?;
    Some((argv, envp, random))
}
