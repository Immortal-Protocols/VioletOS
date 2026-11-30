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
//!   once its object is gone (ORPHAN) and its last mapping is removed;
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
    /// Pages of shared memory objects (SHARED or ORPHAN) out of the pool.
    pub shared: u32,
}

impl Frames {
    /// A ledger for the apps' pages [lo, hi). The runtime's starts empty
    /// (0, 0): until boot has called `limit`, nothing can be mapped.
    pub const fn new(lo: u32, hi: u32) -> Frames {
        Frames { held: Vec::new(), lo, hi, refused: 0, shared: 0 }
    }
    /// The apps' pages are [lo, hi): the pool less the heap below and the
    /// system image above.
    pub fn limit(&mut self, lo: u32, hi: u32) {
        (self.lo, self.hi) = (lo, hi);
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
        if owner == 0 || owner >= ORPHAN {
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
        self.held[i] = SHARED << COUNT_BITS;
        self.shared += 1;
        Ok(())
    }
    /// One more mapping of shared page `index` (in any space). Refused for
    /// any page that is not a shared object's.
    pub fn map_shared(&mut self, index: u32) -> Result<(), Refused> {
        match self.held.get_mut(index as usize) {
            Some(e) if matches!(*e >> COUNT_BITS, SHARED | ORPHAN) => {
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
            Some(e) if matches!(*e >> COUNT_BITS, SHARED | ORPHAN) && *e & COUNT != 0 => {
                *e -= 1;
                if *e == ORPHAN << COUNT_BITS {
                    *e = 0;
                    self.shared -= 1;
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
            Some(e) if *e >> COUNT_BITS == SHARED => {
                if *e & COUNT == 0 {
                    *e = 0;
                    self.shared -= 1;
                    return true;
                }
                *e = (ORPHAN << COUNT_BITS) | (*e & COUNT);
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
