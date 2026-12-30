//! Private GPU page-map preparation for the Fogona client pool.
//!
//! This pure module does not program an SMMU, enable submissions, or advertise
//! Vulkan support. A trusted GPU scheduler must retire all work and invalidate
//! translations before activating/replacing these descriptors. The compositor
//! must retain a separate address space. Never map these tables into the GPU.

pub const PAGE_BYTES: u32 = 4096;
pub const POOL_START: u32 = 0xf2c0_0000;
pub const POOL_END: u32 = 0xf400_0000;
pub const POOL_PAGES: usize = ((POOL_END - POOL_START) / PAGE_BYTES) as usize;
const NEVER_EXECUTE: u64 = 3 << 53;
const PAGE_RW: u64 = 0x743;
const PAGE_RO: u64 = 0x7c3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access { Read, Write, Execute }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant {
    owner: u32,
    start: u32,
    end: u32,
    access: Access,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { InvalidOwner, Alignment, OutsidePool, Overlap, Full, OutputSize }

/// Trusted allocation ledger. Grants must come from the allocator, never from
/// an application's claimed physical addresses. Each allocation has one owner.
pub struct Ledger<const N: usize> { grants: [Option<Grant>; N] }
impl<const N: usize> Ledger<N> {
    pub const fn new() -> Self { Self { grants: [None; N] } }

    pub fn grant(&mut self, owner: u32, start: u32, bytes: u32, access: Access) -> Result<(), Error> {
        if owner == 0 { return Err(Error::InvalidOwner); }
        if start % PAGE_BYTES != 0 || bytes == 0 || bytes % PAGE_BYTES != 0 { return Err(Error::Alignment); }
        let end = start.checked_add(bytes).ok_or(Error::OutsidePool)?;
        if start < POOL_START || end > POOL_END { return Err(Error::OutsidePool); }
        if self.grants.iter().flatten().any(|g| start < g.end && g.start < end) { return Err(Error::Overlap); }
        let slot = self.grants.iter_mut().find(|g| g.is_none()).ok_or(Error::Full)?;
        *slot = Some(Grant { owner, start, end, access });
        Ok(())
    }

    /// Fill pool-indexed L3 entries. No service, framebuffer, firmware, page
    /// table or other app's page can appear. Holes remain invalid descriptors.
    /// Error also clears the supplied destination, preventing stale reuse.
    /// Copy entries into trusted table storage only after the GPU is quiescent.
    pub fn describe(&self, owner: u32, entries: &mut [u64]) -> Result<(), Error> {
        entries.fill(0);
        if entries.len() != POOL_PAGES { return Err(Error::OutputSize); }
        if owner == 0 { return Err(Error::InvalidOwner); }
        for g in self.grants.iter().flatten().filter(|g| g.owner == owner) {
            let attr = match g.access {
                Access::Read => PAGE_RO | NEVER_EXECUTE,
                Access::Write => PAGE_RW | NEVER_EXECUTE,
                Access::Execute => PAGE_RO,
            };
            for pa in (g.start..g.end).step_by(PAGE_BYTES as usize) {
                entries[((pa - POOL_START) / PAGE_BYTES) as usize] = u64::from(pa) | attr;
            }
        }
        Ok(())
    }
}

/// The ABI compares completion counters as ordinary unsigned integers.
/// Never reuse a fence within this device lifetime. Otherwise a completed
/// timestamp near MAX could make the first submission after wrap look done.
/// A new epoch needs an explicit quiesced restart and handle invalidation.
pub fn reserve_fence(last: &mut u32) -> Option<u32> {
    let seq = last.checked_add(1)?;
    *last = seq;
    Some(seq)
}

/// True only after the resource's last submission has retired. Timeout keeps
/// the allocation owned, so another app cannot reuse memory under active DMA.
/// The current board submits monotonically increasing non-wrapping fences.
pub fn retired(last_fence: u32, completed: u32, wait: impl FnOnce() -> bool) -> bool {
    last_fence == 0 || completed >= last_fence || wait()
}

// The loader already excludes 0xf1000000..0xf100ffff from GPU mappings.
// Its current tables use the first 16 KiB; reserve the remaining 48 KiB for
// a single inactive private table set. The whole set must stay GPU-inaccessible.
pub const PRIVATE_ROOT_PA: u64 = 0xf100_4000;
pub const PRIVATE_TABLE_WORDS: usize = 12 * 512;
const PRIVATE_L2_PA: u64 = PRIVATE_ROOT_PA + 4096;
const PRIVATE_L3_PA: u64 = PRIVATE_ROOT_PA + 8192;

impl<const N: usize> Ledger<N> {
    /// Build complete Stage-1 4 KiB tables for T0SZ=32, matching Fogona's
    /// loader format. The only valid leaf mappings are the owner's pool pages.
    /// No ring, firmware, compositor, scanout or table memory is included.
    /// This is an inactive image, not sufficient to run the command processor.
    pub fn tables(&self, owner: u32, words: &mut [u64]) -> Result<(), Error> {
        words.fill(0);
        if words.len() != PRIVATE_TABLE_WORDS { return Err(Error::OutputSize); }
        if owner == 0 { return Err(Error::InvalidOwner); }
        words[3] = PRIVATE_L2_PA | 3;
        let first_l2 = ((POOL_START >> 21) & 511) as usize;
        for n in 0..10 {
            words[512 + first_l2 + n] = (PRIVATE_L3_PA + (n as u64)*4096) | 3;
        }
        self.describe(owner, &mut words[1024..])
    }
}

/// Only the GPU service implements physical access. Indices on the write
/// side are relative to PRIVATE_ROOT_PA. No interface for changing CB0.
pub trait InactiveStore {
    fn read(&self, index: usize) -> u64;
    fn write(&mut self, index: usize, value: u64);
    fn sync(&mut self);
}

const ROOT_INDEX: usize = (POOL_START >> 30) as usize;
const LOADER_ROOT: u64 = 0xf100_0000;
const _: () = assert!(PRIVATE_ROOT_PA + PRIVATE_TABLE_WORDS as u64 * 8 == 0xf101_0000);

/// Require the original loader root and its exact table topology. Even a
/// second mapping of the staging area through an unrelated block is unsafe.
/// Reject unexpected descriptors instead of following untrusted pointers.
pub fn loader_matches(ttbr: u64, read: impl Fn(usize) -> u64) -> bool {
    if ttbr != (0x100 << 48) | LOADER_ROOT { return false; }
    for i in 0..512 {
        let l1 = match i { 1 => 0xf100_1003, 3 => 0xf100_2003, _ => 0 };
        let fb = match i {
            224..=229 => 0x4000_0000 + ((i as u64) << 21) | NEVER_EXECUTE | 0x741,
            _ => 0,
        };
        let gpu = match i {
            392 => 0xf100_3003,
            176..=183 | 406..=415 => 0xc000_0000 + ((i as u64) << 21) | NEVER_EXECUTE | 0x741,
            393..=399 => 0xc000_0000 + ((i as u64) << 21) | 0x741,
            _ => 0,
        };
        let l3 = match i {
            0..=15 => 0,
            32..=63 => LOADER_ROOT + ((i as u64) << 12) | PAGE_RW,
            _ => LOADER_ROOT + ((i as u64) << 12) | PAGE_RO,
        };
        #[cfg(fogona_vulkan)]
        let (fb, gpu, l3) = (
            if fb == 0 { 0 } else { fb | 0x800 },
            if (406..410).contains(&i) { 0 } else if gpu & 3 == 1 { gpu | 0x800 } else { gpu },
            if l3 == 0 { 0 } else { l3 | 0x800 },
        );
        if read(i) != l1 || read(512+i) != fb || read(1024+i) != gpu || read(1536+i) != l3 {
            return false;
        }
    }
    true
}

/// Stage a data-only mapping without a 48 KiB stack buffer. The caller holds
/// exclusive submission authority, has retired the queue and verified CB0.
/// Clear the root before use and on every exit. No table survives this test
/// as a usable root. The hardware never switches to these tables.
pub fn check_staging<const N: usize>(
    store: &mut impl InactiveStore, ledger: &Ledger<N>, owner: u32,
) -> bool {
    if owner == 0 { return false; }
    store.write(ROOT_INDEX, 0);
    store.sync();
    if store.read(ROOT_INDEX) != 0 { return false; }
    for i in 0..PRIVATE_TABLE_WORDS {
        if i != ROOT_INDEX { store.write(i, 0); }
    }
    let first = 512 + ((POOL_START >> 21) & 511) as usize;
    for n in 0..POOL_PAGES / 512 {
        store.write(first + n, (PRIVATE_L3_PA + n as u64 * 4096) | 3);
    }
    for g in ledger.grants.iter().flatten().filter(|g| g.owner == owner) {
        for pa in (g.start..g.end).step_by(PAGE_BYTES as usize) {
            let i = 1024 + ((pa - POOL_START) / PAGE_BYTES) as usize;
            store.write(i, u64::from(pa) | PAGE_RW | NEVER_EXECUTE);
        }
    }
    store.sync();
    // Independently verify all holes and addresses before linking the root.
    let valid = (0..PRIVATE_TABLE_WORDS).all(|i| {
        let expected = if (first..first+POOL_PAGES/512).contains(&i) {
            (PRIVATE_L3_PA + (i-first) as u64 * 4096) | 3
        } else if i >= 1024 {
            let pa = POOL_START + (i-1024) as u32 * PAGE_BYTES;
            if ledger.grants.iter().flatten().any(|g|
                g.owner == owner && pa >= g.start && pa < g.end && g.access == Access::Write
            ) { u64::from(pa) | PAGE_RW | NEVER_EXECUTE } else { 0 }
        } else { 0 };
        store.read(i) == expected
    });
    if !valid { return false; }
    store.write(ROOT_INDEX, PRIVATE_L2_PA | 3);
    store.sync();
    let linked = store.read(ROOT_INDEX) == (PRIVATE_L2_PA | 3);
    store.write(ROOT_INDEX, 0);
    store.sync();
    linked && store.read(ROOT_INDEX) == 0
}
