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

/// Per board, [emulator, 32-bit handset, 64-bit Moto G Pure, Fogona]: the size
/// of the process manager's CSpace (system/procmgr, which holds the pool;
/// supervisor.c PROCMGR_BITS, the two must agree) and the sizes, as bit
/// counts, of the pool untypeds the supervisor places at SLOT_POOL onwards
/// (384 MiB, 256 MiB, 2 GiB and 2 GiB). The 64-bit Moto G Pure's are the
/// pieces of platform/sel4/board/moto_pool.h, in its order; one the loader
/// found reserved on a unit arrives as an empty slot, and its pages are left
/// out. Fogona's are the 6 pieces of targets/moto-g-play-2024/fogona_supervisor.h
/// (`fg_pool`).
/// Runtime-overhead measurement images (docs/open-runtime-instances.md,
/// `VIOLET_MEASURE_PROFILE`): the emulator with a phone's 2 GiB pool, its
/// CSpace and file-bridge heap. 1 the Moto G Pure, 2 the Moto G Play.
pub const MEASURE_PROFILE: usize = if cfg!(measure_play) { 2 } else if cfg!(measure_pure) { 1 } else { 0 };
pub const BOARD_CNODE_BITS: [u32; 4] = [if MEASURE_PROFILE != 0 { 20 } else { 18 }, 17, 20, 20];
pub const BOARD_POOL_BITS_MOTO64: &[u32] =
    &[27, 27, 28, 28, 25, 28, 27, 26, 25, 24, 23, 24, 25, 26, 27, 27, 26, 25, 24, 23, 28];
pub const BOARD_POOL_BITS_FOGONA: &[u32] = &[28, 29, 27, 27, 29, 29];
/// A Vulkan image lends 160 MiB of them to the GPU service: 1888 MiB stay.
pub const BOARD_POOL_BITS_FOGONA_VULKAN: &[u32] = &[28, 29, 26, 25, 29, 29];
pub const BOARD_POOL_BITS: [&[u32]; 4] = [if MEASURE_PROFILE != 0 { &[31] } else { &[27, 28] }, &[28], BOARD_POOL_BITS_MOTO64, BOARD_POOL_BITS_FOGONA];
const BOARD: usize = if cfg!(fogona_board) {
    3
} else if !cfg!(moto_board) {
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
pub const POOL_BITS: &[u32] = if cfg!(all(fogona_board, fogona_vulkan)) { BOARD_POOL_BITS_FOGONA_VULKAN } else { BOARD_POOL_BITS[BOARD] };
/// First slot handed out dynamically.
/// (128 in measurement images: the process manager keeps each extra
/// runtime's CSpace, VSpace and fault endpoint in slots 64-127.)
pub const SLOT_DYNAMIC: u32 = if cfg!(measure_rt) { 128 } else { 64 };
/// The runtime's heap: the first pool pages (the runtime, pushed apps and
/// installed programs, and on AArch32 /data's files: 48 MiB there; 64 MiB
/// on AArch64 so QEMU Preview matches Fogona's installed-app capacity when
/// mirroring a phone with 15+ apps via Phone Twin). Never mapped into an app.
pub const HEAP_PAGES: usize = if cfg!(target_arch = "aarch64") {
    64
} else {
    48
} * MIB_PAGES;
/// The process manager's own heap: the pool pages after the runtime's (its
/// page records, the frame ledger, a program's headers while it loads).
/// Never mapped into an app or the runtime. Sized for the most it can need
/// (`manager_heap_bytes`), at least 8 MiB.
pub const MANAGER_HEAP_PAGES: usize = {
    let bytes = manager_heap_bytes(POOL_CNODE_BITS, POOL_PAGES);
    let mib = (bytes + (1 << 20) - 1) >> 20;
    (if mib > 8 { mib } else { 8 }) * MIB_PAGES
};
/// Heap bytes one app mapping costs the process manager at most: its page
/// record (procmgr.rs `Page` in a space's BTreeMap, a node's share included,
/// measured by tests/integration/scenarios/procmgr.rs) and its capability
/// slot on the free list once it is let go (pool.rs `Kernel::release`).
pub const MAPPING_BYTES: usize = if core::mem::size_of::<usize>() == 8 { 56 } else { 48 } + 4;
/// The process manager's heap at its fullest. Every app mapping takes a
/// capability slot (procmgr.rs `map`, `map_shared`), so the slots its CSpace
/// has past the pool's own pages bound the mappings, however many apps map
/// the same shared page (a library's page in the page cache is mapped once
/// in every process that runs it, Ladybird's six included). Then the pool's
/// free list and the frame ledger (a word per page each, reserved at boot so
/// they never grow), its bitmap and the ledger's (frames.rs `code_ready`),
/// and a sixteenth more: the margin below which
/// a new mapping is refused (sys.rs `heap_low`) and the loader's buffers.
/// With 8 MiB and the page cache, Ladybird's restart ran the 64-bit
/// handset's process manager out of heap (an allocation failure is a fault
/// there, which resets the phone).
pub const fn manager_heap_bytes(cnode_bits: u32, pool_pages: usize) -> usize {
    let mappings = (1usize << cnode_bits) - SLOT_DYNAMIC as usize - pool_pages;
    let bytes = mappings * MAPPING_BYTES + pool_pages * 8 + pool_pages / 8 * 2;
    bytes + bytes / 16
}
/// The file bridge's heap (services/files, component 29, AArch64 only):
/// the pool pages after the process manager's, mapped into the bridge at
/// FILES_HEAP_VA. Because large `/data` files (>64 KiB) are demand-paged
/// directly from VioletFS on eMMC and evicted after commit, 20 MiB easily
/// holds all metadata, small files, and active write buffers while giving
/// apps ~192 MiB of RAM.
pub const FILES_HEAP_PAGES: usize = if cfg!(target_arch = "aarch64") {
    (if cfg!(fogona_board) || MEASURE_PROFILE == 2 { 64 } else if cfg!(moto_board) || MEASURE_PROFILE == 1 { 32 } else { 12 }) * MIB_PAGES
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
