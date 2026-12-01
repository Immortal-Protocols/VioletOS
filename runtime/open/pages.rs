//! The page size and the sizes the Open Runtime's capability space is cut
//! to, in one file that sys.rs and the host paging tests both include
//! (tests/paging_host.rs), so the tests check the shipped numbers, not a copy.
//! Plain constants: no code of its own lands in the runtime.
use super::Object;

/// The page apps' memory is handed out and mapped in: 4 KiB (12), the unit
/// Linux programs expect. `--cfg page64` selects 64 KiB large pages (16),
/// the earlier setting; the host tests are built both ways
/// (`make test-unit`). PAGE_OBJECT follows it; nothing else changes.
pub const PAGE_BITS: u32 = if cfg!(page64) { 16 } else { 12 };
pub const PAGE: usize = 1 << PAGE_BITS;
pub const PAGE_OBJECT: Object = if PAGE_BITS == 12 { Object::SmallPage } else { Object::LargePage };
/// For reports: KiB in a page, and pages in a MiB.
pub const PAGE_KIB: usize = PAGE >> 10;
pub const MIB_PAGES: usize = (1 << 20) / PAGE;

/// Per board, [emulator, 32-bit handset, 64-bit handset]: the size of the
/// process manager's CSpace (system/procmgr, which holds the pool;
/// supervisor.c PROCMGR_BITS, the two must agree) and the sizes, as bit
/// counts, of the pool untypeds the supervisor places at SLOT_POOL onwards
/// (384 MiB, 256 MiB and 2 GiB). The 64-bit handset's are the pieces of
/// platform/sel4/board/moto_pool.h, in its order; one the loader found
/// reserved on a unit arrives as an empty slot, and its pages are left out.
pub const BOARD_CNODE_BITS: [u32; 3] = [18, 17, 20];
pub const BOARD_POOL_BITS_MOTO64: &[u32] =
    &[27, 27, 28, 28, 25, 28, 27, 26, 25, 24, 23, 24, 25, 26, 27, 27, 26, 25, 24, 23, 28];
pub const BOARD_POOL_BITS: [&[u32]; 3] = [&[27, 28], &[28], BOARD_POOL_BITS_MOTO64];
const BOARD: usize = if !cfg!(moto_board) {
    0
} else if cfg!(target_arch = "aarch64") {
    2
} else {
    1
};
pub const POOL_CNODE_BITS: u32 = BOARD_CNODE_BITS[BOARD];
/// The Open Runtime's own CSpace (supervisor.c OPEN_BITS): its endpoints,
/// saved replies and its copies of the app threads, no pool page.
pub const RUNTIME_CNODE_BITS: u32 = 14;
/// This process's CSpace: the Open Runtime's (built with `--cfg
/// open_runtime`), or the process manager's (and the host tests').
pub const CNODE_BITS: u32 = if cfg!(open_runtime) { RUNTIME_CNODE_BITS } else { POOL_CNODE_BITS };
pub const SLOTS: u32 = 1 << CNODE_BITS;
pub const POOL_BITS: &[u32] = BOARD_POOL_BITS[BOARD];
/// First slot handed out dynamically.
pub const SLOT_DYNAMIC: u32 = 64;
/// The runtime's heap: the first pool pages (the runtime, pushed apps and
/// installed programs, and on AArch32 /data's files: 48 MiB there; 36 MiB
/// on AArch64, where /data is the file bridge's). Never mapped into an app.
pub const HEAP_PAGES: usize = if cfg!(fogona_board) {
    64
} else if cfg!(target_arch = "aarch64") {
    36
} else {
    48
} * MIB_PAGES;
/// The process manager's own heap: the pool pages after the runtime's (its
/// page records, the frame ledger, a program's headers while it loads).
/// Never mapped into an app or the runtime.
pub const MANAGER_HEAP_PAGES: usize = 8 * MIB_PAGES;
/// The file bridge's heap (services/files, component 29, AArch64 only):
/// the pool pages after the process manager's, mapped into the bridge at
/// FILES_HEAP_VA. Because large `/data` files (>64 KiB) are demand-paged
/// directly from VioletFS on eMMC and evicted after commit, 20 MiB easily
/// holds all metadata, small files, and active write buffers while giving
/// apps ~192 MiB of RAM.
pub const FILES_HEAP_PAGES: usize = if cfg!(target_arch = "aarch64") {
    (if cfg!(fogona_board) { 64 } else if cfg!(moto_board) { 32 } else { 12 }) * MIB_PAGES
} else {
    0
};
/// Pool pages that are no app's: the three heaps.
pub const KEPT_PAGES: usize = HEAP_PAGES + MANAGER_HEAP_PAGES + FILES_HEAP_PAGES;
/// Where the bridge sees its heap (the pool's address of its first page).
pub const FILES_HEAP_VA: usize = 0x2000_0000 + (HEAP_PAGES + MANAGER_HEAP_PAGES) * PAGE;
/// Slots kept for kernel objects (the apps' page tables, threads and
/// scheduling contexts, saved replies, the pool's own page tables). The
/// apps' are bounded by their kernel memory and thread limits, not by this
/// count: past it, the call or fault that finds no slot fails, and a fault
/// closes its app as out of memory (mod.rs).
pub const OBJECT_SLOTS: usize = 8192;

pub const fn pool_pages(bits: &[u32]) -> usize {
    let mut total = 0;
    let mut i = 0;
    while i < bits.len() {
        total += 1 << (bits[i] - PAGE_BITS);
        i += 1;
    }
    total
}
pub const POOL_PAGES: usize = pool_pages(POOL_BITS);

/// Slots a CSpace needs: one for each pool page (pool.rs), one more for
/// each app mapping, which is at most one per page an app may hold (a page
/// is held by one address space, frames.rs, and mapped once there,
/// procmgr.rs `map`), and the kernel objects.
pub const fn slots_needed(pool_pages: usize, heap_pages: usize) -> usize {
    SLOT_DYNAMIC as usize + pool_pages + (pool_pages - heap_pages) + OBJECT_SLOTS
}
