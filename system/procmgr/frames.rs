//! The frame ledger: which app address space holds each page of the pool.
//!
//! The process manager (procmgr.rs) is the only code that maps pool pages
//! into apps, and it asks here first. The rules, checked on every mapping
//! whatever the caller passed:
//!
//! - a page is held by at most one address space at a time, so no page is
//!   ever mapped in two apps (a page index that is stale, or simply wrong,
//!   is refused instead of quietly joining two apps' memory). The one
//!   exception is a page of a shared memory object (memfd_create, which
//!   procmgr.rs keeps for the Open Runtime): its owner is SHARED, never an
//!   address space, so `claim` refuses it, and only `map_shared` maps it,
//!   counting its mappings in every space. Such a page goes back to the pool
//!   once its object is gone (ORPHAN) and its last mapping is removed. A
//!   page of a sealed file object (the read-only page cache of `/lib` and
//!   sealed bundle files) is the same, owned by SEALED (SEALED_ORPHAN once
//!   its object is gone), and counted apart (`sealed`);
//! - only the apps' pages can be mapped: never the runtime's heap below them
//!   or the unpacked system image above them;
//! - a page leaves its space only when its last mapping there is removed.
//!
//! The pool's own bitmap (lifecycle.rs `PageMap`) knows free from taken but
//! not who took a page; this is the owner it lacks. Plain data, no kernel
//! calls: runtime/open/tests/tcb_host.rs, and memprot_host.rs beside it for the
//! ledger inside the process manager.
use alloc::vec::Vec;

/// Bits of an entry that count the owner's mappings of the page.
const COUNT_BITS: u32 = 12;
const COUNT: u32 = (1 << COUNT_BITS) - 1;
/// Owners are capability slots of page directories, nonzero and below this.
pub const OWNERS: u32 = 1 << (32 - COUNT_BITS);
/// The owner of a live shared memory object's pages (not an address space:
/// `claim` refuses it); the count is the page's mappings in all spaces.
pub const SHARED: u32 = OWNERS - 1;
/// A shared page whose object is gone: free with its last mapping.
pub const ORPHAN: u32 = OWNERS - 2;
/// SHARED and ORPHAN for a sealed file object's pages (immutable once
/// filled: procmgr.rs never maps them writable).
pub const SEALED: u32 = OWNERS - 3;
pub const SEALED_ORPHAN: u32 = OWNERS - 4;

fn is_shared(owner: u32) -> bool {
    matches!(owner, SHARED | ORPHAN | SEALED | SEALED_ORPHAN)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// Not one of the apps' pages (the heap, the system image, past the pool).
    Range,
    /// Another address space holds it.
    Held,
    /// Not an owner, or it has mapped the page too many times to count.
    Count,
}

pub struct Frames {
    /// Per page: owner << COUNT_BITS | mappings (0: nobody holds it).
    held: Vec<u32>,
    /// The apps' pages: [lo, hi). Empty until `limit` says what they are.
    lo: u32,
    hi: u32,
    /// Mappings refused because another space held the page.
    pub refused: u32,
    /// Pages of shared memory objects (any of the four shared owners) out
    /// of the pool, and of those the sealed file objects' (SEALED or
    /// SEALED_ORPHAN).
    pub shared: u32,
    pub sealed: u32,
    /// Per page, a bit: a sealed page whose bytes reached the point where
    /// instruction fetches see them (procmgr.rs `set`, `page_unify`). Its
    /// bytes never change once filled, and the instruction cache is tagged
    /// by physical address, so every later mapping as code skips the
    /// cleaning. Cleared when the page is filled again (`share_as`).
    code_ready: Vec<u64>,
}

impl Frames {
    /// A ledger for the apps' pages [lo, hi). The runtime's starts empty
    /// (0, 0): until boot has called `limit`, nothing can be mapped.
    pub const fn new(lo: u32, hi: u32) -> Frames {
        Frames { held: Vec::new(), lo, hi, refused: 0, shared: 0, sealed: 0, code_ready: Vec::new() }
    }
    /// The apps' pages are [lo, hi): the pool less the heap below and the
    /// system image above.
    /// The ledger takes its whole length now, at boot: it never grows
    /// later, when a reallocation (old and new at once) could find no room
    /// in the process manager's heap.
    pub fn limit(&mut self, lo: u32, hi: u32) {
        (self.lo, self.hi) = (lo, hi);
        self.held.reserve_exact((hi as usize).saturating_sub(self.held.len()));
        self.code_ready.resize((hi as usize).div_ceil(64), 0);
    }
    /// The space that holds page `index` (0: none).
    pub fn owner(&self, index: u32) -> u32 {
        self.held.get(index as usize).map_or(0, |e| e >> COUNT_BITS)
    }
    /// Space `owner` is about to map page `index`. Refused if it is not one
    /// of the apps' pages, or another space holds it.
    pub fn claim(&mut self, owner: u32, index: u32) -> Result<(), Refused> {
        if index < self.lo || index >= self.hi {
            return Err(Refused::Range);
        }
        if owner == 0 || owner >= SEALED_ORPHAN {
            return Err(Refused::Count);
        }
        let i = index as usize;
        if self.held.len() <= i {
            self.held.resize(i + 1, 0);
        }
        let e = self.held[i];
        if e != 0 && e >> COUNT_BITS != owner {
            self.refused += 1;
            return Err(Refused::Held);
        }
        if e & COUNT == COUNT {
            return Err(Refused::Count);
        }
        self.held[i] = (owner << COUNT_BITS) | ((e & COUNT) + 1);
        Ok(())
    }
    /// One of `owner`'s mappings of page `index` is gone. False (and nothing
    /// changes) if `owner` does not hold the page.
    pub fn release(&mut self, owner: u32, index: u32) -> bool {
        if owner == 0 || owner >= SEALED_ORPHAN {
            return false;
        }
        match self.held.get_mut(index as usize) {
            Some(e) if *e != 0 && *e >> COUNT_BITS == owner => {
                *e = if *e & COUNT == 1 { 0 } else { *e - 1 };
                true
            }
            _ => false,
        }
    }
    /// Page `index` (one of the apps' that nobody holds) joins a shared
    /// memory object, with no mapping yet.
    pub fn share(&mut self, index: u32) -> Result<(), Refused> {
        self.share_as(index, false)
    }
    /// `share`, for a sealed file object's page if `sealed`.
    pub fn share_as(&mut self, index: u32, sealed: bool) -> Result<(), Refused> {
        if index < self.lo || index >= self.hi {
            return Err(Refused::Range);
        }
        let i = index as usize;
        if self.held.len() <= i {
            self.held.resize(i + 1, 0);
        }
        if self.held[i] != 0 {
            self.refused += 1;
            return Err(Refused::Held);
        }
        self.held[i] = (if sealed { SEALED } else { SHARED }) << COUNT_BITS;
        if let Some(w) = self.code_ready.get_mut(i / 64) {
            *w &= !(1 << (i % 64));
        }
        self.shared += 1;
        self.sealed += sealed as u32;
        Ok(())
    }
    /// Whether sealed page `index` was made ready for instruction fetches
    /// since it was filled (`code_ready`).
    pub fn code_ready(&self, index: u32) -> bool {
        self.is_sealed(index) && self.code_ready.get(index as usize / 64).is_some_and(|w| w >> (index % 64) & 1 != 0)
    }
    /// Sealed page `index` is ready for instruction fetches (nothing for
    /// any other page, or past the ledger's length).
    pub fn mark_code_ready(&mut self, index: u32) {
        if self.is_sealed(index) {
            if let Some(w) = self.code_ready.get_mut(index as usize / 64) {
                *w |= 1 << (index % 64);
            }
        }
    }
    /// Whether page `index` is a sealed file object's (live or orphaned).
    pub fn is_sealed(&self, index: u32) -> bool {
        matches!(self.owner(index), SEALED | SEALED_ORPHAN)
    }
    /// One more mapping of shared page `index` (in any space). Refused for
    /// any page that is not a shared object's.
    pub fn map_shared(&mut self, index: u32) -> Result<(), Refused> {
        match self.held.get_mut(index as usize) {
            Some(e) if is_shared(*e >> COUNT_BITS) => {
                if *e & COUNT == COUNT {
                    return Err(Refused::Count);
                }
                *e += 1;
                Ok(())
            }
            _ => Err(Refused::Held),
        }
    }
    /// A mapping of shared page `index` is gone. True if the page is free
    /// now (its object was gone and this was its last mapping): the caller
    /// gives it back to the pool.
    pub fn unmap_shared(&mut self, index: u32) -> bool {
        match self.held.get_mut(index as usize) {
            Some(e) if is_shared(*e >> COUNT_BITS) && *e & COUNT != 0 => {
                *e -= 1;
                let owner = *e >> COUNT_BITS;
                if *e & COUNT == 0 && matches!(owner, ORPHAN | SEALED_ORPHAN) {
                    *e = 0;
                    self.shared -= 1;
                    self.sealed -= (owner == SEALED_ORPHAN) as u32;
                    return true;
                }
                false
            }
            _ => false,
        }
    }
    /// Shared page `index` leaves its object. True if no space maps it, so
    /// the caller gives it back now; otherwise its last unmapping does.
    pub fn orphan(&mut self, index: u32) -> bool {
        match self.held.get_mut(index as usize) {
            Some(e) if matches!(*e >> COUNT_BITS, SHARED | SEALED) => {
                let sealed = *e >> COUNT_BITS == SEALED;
                if *e & COUNT == 0 {
                    *e = 0;
                    self.shared -= 1;
                    self.sealed -= sealed as u32;
                    return true;
                }
                *e = ((if sealed { SEALED_ORPHAN } else { ORPHAN }) << COUNT_BITS) | (*e & COUNT);
                false
            }
            _ => false,
        }
    }
    /// Pages held by `owner` (for tests and reports).
    pub fn held_by(&self, owner: u32) -> usize {
        self.held.iter().filter(|&&e| e != 0 && e >> COUNT_BITS == owner).count()
    }
}
