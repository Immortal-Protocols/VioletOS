//! The M4U, the IOMMU between the display engine's memory port (SMI larb0)
//! and memory, as the supervisor sets it up on the handset before Display
//! starts (supervisor.c `display_iommu`).
//!
//! The bootloader leaves the M4U as it comes out of reset (no table:
//! PT_BASE 0) and larb0's display ports (DISP_OVL0, OVL0_2L, RDMA0, WDMA0)
//! on physical addresses (`moto-package display-status`, November 28,
//! 2026). So a layer of DISP_OVL0 pointed anywhere reads any memory.
//! Here the M4U gets a table that maps, each page to itself, only what the
//! display engine has to read: the bootloader's framebuffer (scanout and its
//! second buffer) and the Open Runtime's two surfaces. The display ports
//! are then switched to translate through it, so the addresses in DISP_OVL0
//! are the same as before and any other address is a translation fault
//! (the read goes to a zeroed page instead). Only the supervisor maps the
//! M4U and larb0 writable: Display, which programs DISP_OVL0, reads both.
//!
//! The table is ARM's short-descriptor format, as MediaTek's M4U reads it
//! (Linux's io-pgtable-arm-v7s with the M4U's quirks: non-secure tables, no
//! permission bits): 4096 first-level entries of 1 MiB, each pointing at a
//! second-level table of 256 entries of 4 KiB pages. The registers are those
//! of the MT8183's M4U (Linux's mtk_iommu.c), the same generation as this
//! MT6765's; as read on the phone they are at their reset values.
//!
//! No hardware here but `enable`'s writes through `Regs`: the host tests
//! (tests/integration, scenarios/swap.rs) build tables and walk them.
#![cfg_attr(not(test), no_std)]

pub const PAGE: u32 = 4096;
/// The table's memory: the first-level table (16 KiB) and up to 48
/// second-level tables (1 KiB each), 64 KiB at a 64 KiB-aligned address.
pub const TABLE_BYTES: usize = 0x1_0000;
const L1: usize = 4096;
const L2: usize = 256;
pub const L2_TABLES: usize = (TABLE_BYTES / 4 - L1) / L2;
/// A first-level entry pointing at a second-level table (non-secure).
pub const L1_TABLE: u32 = 0x1 | 1 << 3;
/// A second-level 4 KiB page: TEX 1 (normal, uncached), shareable, not
/// global, no permission bits (the M4U has none).
pub const L2_PAGE: u32 = 0x2 | 1 << 6 | 1 << 10 | 1 << 11;

/// The M4U's registers (0x10205000).
pub mod reg {
    pub const PT_BASE: usize = 0x000;
    pub const INVALIDATE: usize = 0x020;
    /// Invalidate every entry of both TLB levels.
    pub const INVALIDATE_ALL: u32 = 2;
    pub const INV_SEL: usize = 0x038;
    pub const CTRL: usize = 0x110;
    /// CTRL: a translation fault reads (or writes) the protect page at IVRP
    /// instead; and never stall the bus waiting for the fault to be handled.
    pub const CTRL_PROTECT: u32 = 2 << 4;
    pub const CTRL_PROTECT_MASK: u32 = 3 << 4;
    pub const CTRL_INT_HANG: u32 = 1 << 6;
    pub const IVRP: usize = 0x114;
    pub const INT_MAIN: usize = 0x124;
    /// INT_MAIN: record translation, multi-hit, invalid-PA, replacement, miss
    /// and FIFO faults (nobody takes the M4U's interrupt; the fault
    /// registers below keep the first).
    pub const INT_MAIN_FAULTS: u32 = 0x7f;
    pub const FAULT_ST1: usize = 0x134;
    pub const FAULT_VA: usize = 0x13c;
    pub const FAULT_PA: usize = 0x140;
    pub const INT_ID: usize = 0x150;
}

/// SMI larb0's ports: NON_SEC_CON of port n, bit 0 translates it through the M4U.
pub const fn larb_port(n: usize) -> usize {
    0x380 + 4 * n
}
pub const PORT_MMU: u32 = 1;
/// The display's ports on larb0: DISP_OVL0, DISP_OVL0_2L, DISP_RDMA0, DISP_WDMA0.
pub const DISPLAY_PORTS: core::ops::Range<usize> = 0..4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The table is not 64 KiB at a 64 KiB-aligned address, or a range does
    /// not start on a page.
    Unaligned,
    /// A range runs past 4 GiB.
    Range,
    /// More megabytes are touched than there are second-level tables.
    Full,
}

/// Fill `t` (TABLE_BYTES of words at physical `pa`) with a table that maps
/// each page of `ranges` (physical start, bytes) to itself and nothing else.
/// The value for PT_BASE.
pub fn build(t: &mut [u32], pa: u32, ranges: &[(u32, u32)]) -> Result<u32, Refused> {
    if t.len() < TABLE_BYTES / 4 || pa & (TABLE_BYTES as u32 - 1) != 0 {
        return Err(Refused::Unaligned);
    }
    for w in t[..TABLE_BYTES / 4].iter_mut() {
        *w = 0;
    }
    let mut tables = 0;
    for &(start, bytes) in ranges {
        if start & (PAGE - 1) != 0 {
            return Err(Refused::Unaligned);
        }
        let end = start.checked_add(bytes.checked_add(PAGE - 1).ok_or(Refused::Range)? & !(PAGE - 1)).ok_or(Refused::Range)?;
        let mut page = start;
        while page < end {
            let l1 = (page >> 20) as usize;
            if t[l1] & 3 == 0 {
                if tables == L2_TABLES {
                    return Err(Refused::Full);
                }
                t[l1] = (pa + ((L1 + tables * L2) * 4) as u32) | L1_TABLE;
                tables += 1;
            }
            let at = ((t[l1] & !0x3ff) - pa) as usize / 4 + ((page >> 12) & 0xff) as usize;
            t[at] = page | L2_PAGE;
            page += PAGE;
        }
    }
    Ok(pa)
}

/// What the M4U makes of `iova` with the table at `pa` (`t`): the physical
/// address it reads, or None, a translation fault. Every descriptor form is
/// walked, including those `build` never writes (sections, large pages).
pub fn translate(t: &[u32], pa: u32, iova: u32) -> Option<u32> {
    let d = *t.get((iova >> 20) as usize)?;
    match d & 3 {
        1 => {
            let l2 = ((d & !0x3ff).checked_sub(pa)? / 4) as usize;
            let e = *t.get(l2 + ((iova >> 12) & 0xff) as usize)?;
            match e & 3 {
                0 => None,
                1 => Some(e & 0xffff_0000 | iova & 0xffff),
                _ => Some(e & !0xfff | iova & 0xfff),
            }
        }
        2 if d & 1 << 18 != 0 => Some(d & 0xff00_0000 | iova & 0x00ff_ffff),
        2 => Some(d & 0xfff0_0000 | iova & 0x000f_ffff),
        _ => None,
    }
}

/// A block of registers.
pub trait Regs {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
}

/// Turn the M4U on with the table at `pt_base` (built, and cleaned to
/// memory) and the zeroed page at `protect`, then switch larb0's display
/// ports to it. The protect page and the fault handling first, the table,
/// a full TLB invalidate (the reset TLB may hold walks of a table at 0),
/// the ports last. Returns the display ports now translated (a mask).
pub fn enable(m4u: &mut impl Regs, larb: &mut impl Regs, pt_base: u32, protect: u32) -> u32 {
    use reg::*;
    m4u.write(IVRP, protect);
    let ctrl = m4u.read(CTRL);
    m4u.write(CTRL, ctrl & !(CTRL_PROTECT_MASK | CTRL_INT_HANG) | CTRL_PROTECT);
    m4u.write(INT_MAIN, INT_MAIN_FAULTS);
    m4u.write(PT_BASE, pt_base);
    m4u.write(INV_SEL, 3);
    m4u.write(INVALIDATE, INVALIDATE_ALL);
    let mut on = 0;
    for n in DISPLAY_PORTS {
        let v = larb.read(larb_port(n));
        larb.write(larb_port(n), v | PORT_MMU);
        on |= ((larb.read(larb_port(n)) & PORT_MMU) as u32) << n;
    }
    on
}

/// Put larb0's display ports back on physical addresses and the M4U's
/// PT_BASE back to 0, as the bootloader leaves them: before the supervisor
/// frees the table's memory to rebuild the system (supervisor.c
/// `display_engine_release`), so the M4U never walks freed memory. The
/// ports first, then the table, then a full TLB invalidate. Returns the
/// display ports still translated (a mask, 0 when it worked).
pub fn disable(m4u: &mut impl Regs, larb: &mut impl Regs) -> u32 {
    use reg::*;
    let mut on = 0;
    for n in DISPLAY_PORTS {
        let v = larb.read(larb_port(n));
        larb.write(larb_port(n), v & !PORT_MMU);
        on |= ((larb.read(larb_port(n)) & PORT_MMU) as u32) << n;
    }
    m4u.write(PT_BASE, 0);
    m4u.write(INV_SEL, 3);
    m4u.write(INVALIDATE, INVALIDATE_ALL);
    on
}

/// The supervisor's entries (supervisor.c `display_iommu`).
#[cfg(not(test))]
mod root {
    use super::*;
    struct Mmio(*mut u32);
    impl Regs for Mmio {
        fn read(&mut self, offset: usize) -> u32 {
            unsafe { self.0.add(offset / 4).read_volatile() }
        }
        fn write(&mut self, offset: usize, value: u32) {
            unsafe { self.0.add(offset / 4).write_volatile(value) }
        }
    }
    /// `ranges`: `n` pairs of (physical start, bytes). PT_BASE, or 0.
    #[no_mangle]
    pub extern "C" fn m4u_build(table: *mut u32, pa: u32, ranges: *const u32, n: u32) -> u32 {
        let t = unsafe { core::slice::from_raw_parts_mut(table, TABLE_BYTES / 4) };
        let mut list = [(0u32, 0u32); 4];
        let n = (n as usize).min(list.len());
        for (i, r) in list[..n].iter_mut().enumerate() {
            *r = unsafe { (ranges.add(2 * i).read(), ranges.add(2 * i + 1).read()) };
        }
        build(t, pa, &list[..n]).unwrap_or(0)
    }
    #[no_mangle]
    pub extern "C" fn m4u_enable(m4u: *mut u32, larb: *mut u32, pt_base: u32, protect: u32) -> u32 {
        enable(&mut Mmio(m4u), &mut Mmio(larb), pt_base, protect)
    }
    #[no_mangle]
    pub extern "C" fn m4u_disable(m4u: *mut u32, larb: *mut u32) -> u32 {
        disable(&mut Mmio(m4u), &mut Mmio(larb))
    }
    // The panic handler is root-history.a's (boot_trace.rs), as for verify.rs.
}
