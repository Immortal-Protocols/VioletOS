//! MT6765 MSDC0. Reuse the bootloader's selected, tuned, sector-addressed eMMC
//! and move data by programmed I/O: one sector at a time for the driver's
//! own records (GPT, markers, the slot record), and runs of sectors for the
//! data volume and the installed apps (`*_run`): SET_BLOCK_COUNT (CMD23,
//! the eMMC's pre-defined transfer, so no CMD12 is needed when it ends),
//! then one READ_MULTIPLE_BLOCK (CMD18) or WRITE_MULTIPLE_BLOCK (CMD25) of
//! up to `RUN` sectors, the FIFO filled and drained as far as it has room.
//! A run that fails is stopped (CMD12), and done again sector by sector
//! once before the disk is retired. `rate` counts what the runs moved and
//! how long they took, for the Open Runtime's log (DISK_INFO).
//!
//! On the AArch64 handset (`--cfg emmc_dma`) the runs go by the controller's
//! descriptor DMA instead, through a 64 KiB window the supervisor maps
//! (`dma`); the FIFO path stays for single sectors, for the other builds and
//! for a window that is missing or failed its check.
//!
//! Not done here: no TRIM
//! (`BlockDev::discard` is not passed on, so the card's wear levelling is
//! not told which blocks are free); no reliable write and no health report
//! (EXT_CSD life-time estimates are only logged); any error that the
//! sector-by-sector retry does not get past retires the disk until the
//! restart. Each of these needs the handset to get right: a wrong erase
//! range or transfer length destroys data that is not VioletOS's, and none
//! can be tried in QEMU, which has no MSDC.
use crate::journal::Sector;
#[path = "storage_volume.rs"]
mod volume;
#[allow(dead_code)]
#[path = "../../services/storage/extent.rs"]
pub mod extent;
use core::ptr::{read_volatile, write_volatile};
#[cfg(not(loader_trace))]
const BASE: usize = 0x0a000000;
#[cfg(loader_trace)]
const BASE: usize = 0x11230000;
const IRQ: usize = 0x0c;
const FIFO: usize = 0x14;
const READY: u32 = 1 << 8;
const COMPLETE: u32 = 1 << 12;
const ERRORS: u32 = (1 << 9) | (1 << 10) | (1 << 14) | (1 << 15);
const RCA: u32 = 1 << 16;
extern "C" {
    fn ticks() -> u32;
    static ticks_per_ms: u32;
}
fn reg(off: usize) -> u32 {
    unsafe { read_volatile((BASE + off) as *const u32) }
}
fn set(off: usize, value: u32) {
    unsafe {
        write_volatile((BASE + off) as *mut u32, value);
        core::arch::asm!("dmb sy", options(nostack));
    }
}
fn wait(ms: u32, mut done: impl FnMut() -> bool) -> Result<(), ()> {
    let start = unsafe { ticks() };
    while !done() {
        if unsafe { ticks().wrapping_sub(start) >= ms * ticks_per_ms } {
            return Err(());
        }
    }
    Ok(())
}
fn command(op: u32, arg: u32, flags: u32) -> Result<u32, ()> {
    wait(500, || reg(0x3c) & if op == 13 { 2 } else { 3 } == 0)?;
    set(IRQ, READY | COMPLETE | ERRORS);
    set(0x38, arg);
    set(0x34, op | flags);
    wait(500, || reg(IRQ) & (READY | ERRORS) != 0)?;
    if reg(IRQ) & ERRORS != 0 {
        return Err(());
    }
    let response = reg(0x40);
    if response & 0xfdf9_a080 != 0 {
        return Err(());
    }
    Ok(response)
}
fn status() -> Result<u32, ()> {
    command(13, RCA, 1 << 7)
}
fn ready() -> Result<(), ()> {
    let start = unsafe { ticks() };
    loop {
        let r = status()?;
        if (r >> 9) & 15 == 4 && r & (1 << 8) != 0 {
            return Ok(());
        }
        if unsafe { ticks().wrapping_sub(start) > 2000 * ticks_per_ms } {
            return Err(());
        }
    }
}
/// Where a transfer's bytes come from or go to.
enum Data<'a> {
    Read(&'a mut [u8]),
    Write(&'a [u8]),
}
/// Move `data` (a whole number of sectors) through the FIFO once the data
/// command has been sent: as many words as the FIFO holds (reads) or has
/// room for (writes), until all are moved and the controller says the
/// transfer is complete.
fn pio(data: &mut Data, timeout_ms: u32) -> Result<(), ()> {
    let total = match data {
        Data::Read(b) => b.len(),
        Data::Write(b) => b.len(),
    };
    let mut pos = 0;
    let start = unsafe { ticks() };
    loop {
        let irq = reg(IRQ);
        if irq & ERRORS != 0 || unsafe { ticks().wrapping_sub(start) > timeout_ms * ticks_per_ms } {
            return Err(());
        }
        let fifo = reg(FIFO);
        match data {
            Data::Write(b) => {
                // MSDC_FIFOCS: TX count in bits 23:16 of a 128-byte FIFO.
                let room = 128usize.saturating_sub(((fifo >> 16) & 255) as usize) / 4;
                for _ in 0..room.min((total - pos) / 4) {
                    set(0x18, u32::from_le_bytes(b[pos..pos + 4].try_into().unwrap()));
                    pos += 4;
                }
            }
            Data::Read(b) => {
                // RX count in bits 7:0.
                for _ in 0..((fifo & 255) as usize / 4).min((total - pos) / 4) {
                    b[pos..pos + 4].copy_from_slice(&reg(0x1c).to_le_bytes());
                    pos += 4;
                }
            }
        }
        if pos == total && irq & COMPLETE != 0 {
            return Ok(());
        }
    }
}
fn transfer(op: u32, addr: u32, sector: &mut Sector) -> Result<(), ()> {
    ready()?;
    set(FIFO, 1 << 31);
    wait(100, || reg(FIFO) & (1 << 31) == 0)?;
    set(0x50, 1);
    let write = op == 24;
    command(
        op,
        addr,
        (512 << 16) | (1 << 11) | (1 << 7) | ((write as u32) << 13),
    )?;
    if write {
        pio(&mut Data::Write(sector), 500)?;
        ready()?;
    } else {
        pio(&mut Data::Read(sector), 500)?;
    }
    Ok(())
}
/// Sectors in one multi-block command (64 KiB).
const RUN: usize = 128;
/// One multi-block command over `data` (2..=RUN sectors) at `lba`:
/// SET_BLOCK_COUNT, then CMD18 or CMD25 with the controller's block count
/// set to match. The card leaves the data state by itself after the last
/// block (pre-defined transfer), so nothing stops a run that went well.
fn multi(lba: u32, data: &mut Data) -> Result<(), ()> {
    multi_by(lba, data, true)
}
fn multi_by(lba: u32, data: &mut Data, may_dma: bool) -> Result<(), ()> {
    let (write, n) = match data {
        Data::Read(b) => (false, b.len() / 512),
        Data::Write(b) => (true, b.len() / 512),
    };
    ready()?;
    // CMD23, R1: bits 15:0 the block count, bit 31 (reliable write) clear.
    command(23, n as u32, 1 << 7)?;
    set(FIFO, 1 << 31);
    wait(100, || reg(FIFO) & (1 << 31) == 0)?;
    set(0x50, n as u32);
    // SDC_CMD: DTYPE 2 (multiple blocks) in bits 12:11, RW in bit 13.
    let op = if write { 25 } else { 18 };
    let flags = (512 << 16) | (2 << 11) | (1 << 7) | ((write as u32) << 13);
    let timeout = 500 + n as u32 * 4;
    #[cfg(emmc_dma)]
    let by_dma = match dma::active().filter(|_| may_dma) {
        Some(pa) => {
            dma::transfer(pa, op, lba, flags, data, timeout)?;
            true
        }
        None => false,
    };
    #[cfg(not(emmc_dma))]
    let by_dma = !may_dma && false;
    if !by_dma {
        command(op, lba, flags)?;
        pio(data, timeout)?;
    }
    if write {
        ready()?;
    }
    #[cfg(emmc_dma)]
    if let (true, Data::Write(b)) = (by_dma && dma::checking_writes(), &*data) {
        // The first DMA writes are read back through the FIFO: a mismatch
        // turns DMA off and fails the run, which `run` writes again sector
        // by sector.
        let mut piece = [0u8; 4096];
        for (k, want) in b.chunks(4096).enumerate() {
            let got = &mut piece[..want.len()];
            multi_by(lba + (k * 8) as u32, &mut Data::Read(got), false)?;
            if got != want {
                dma::write_mismatch();
                return Err(());
            }
        }
    }
    Ok(())
}
/// After a run failed: STOP_TRANSMISSION (CMD12, R1b, the STOP bit of
/// SDC_CMD), the FIFO cleared, the card back in the transfer state. The
/// answers are not checked: the retry that follows checks the card.
fn stop() {
    let _ = command(12, 0, (7 << 7) | (1 << 14));
    set(FIFO, 1 << 31);
    let _ = wait(100, || reg(FIFO) & (1 << 31) == 0);
    set(IRQ, READY | COMPLETE | ERRORS);
    let _ = ready();
}
/// The controller's descriptor DMA for multi-block runs (the AArch64
/// handset's Storage, `--cfg emmc_dma`), as Linux's mtk-sd.c drives it: one
/// general-purpose descriptor (GPD) pointing at buffer descriptors (BD), the
/// controller's PIO bit cleared for the transfer, DMA started once the data
/// command is answered, then XFER_COMPL, the DMA stopped and seen idle.
///
/// The window is the supervisor's (supervisor.c `storage_dma`): 68 KiB of
/// DRAM at a physical address the loader found free of reservations, mapped
/// cacheable at DESC, the descriptors in its first page and the run's 64 KiB
/// after it. The controller is not coherent with the caches, so every line
/// the controller reads is cleaned first and every line it wrote is
/// invalidated before the CPU reads it (`dc civac`: the CPU only writes the
/// window between transfers and cleans what it wrote, so the lines are clean
/// whenever the controller owns them). Without the window (INFO says nothing:
/// the 32-bit image, a reservation in the way) the FIFO path does it all.
#[cfg(emmc_dma)]
mod dma {
    use super::{reg, set, wait, COMPLETE, ERRORS, IRQ};
    use core::ptr::{read_volatile, write_volatile};
    /// The supervisor's page: "SDMA", the window's physical address, its pages.
    const INFO: usize = 0x0a00f000;
    const DESC: usize = 0x0a010000;
    const BUF: usize = DESC + 0x1000;
    pub const BYTES: usize = 0x10000;
    /// Bytes one BD moves: its length field has 16 bits on every MSDC.
    const PIECE: usize = 0x8000;
    /// The A53's data cache line.
    const LINE: usize = 64;
    const DMA_SA_H4: usize = 0x8c;
    const DMA_SA: usize = 0x90;
    const DMA_CTRL: usize = 0x98;
    const DMA_CFG: usize = 0x9c;
    /// MSDC_INT: the descriptor checksum errors and the protection fault.
    const DMA_ERRORS: u32 = (1 << 17) | (1 << 18) | (1 << 19);
    /// What `state` reports (card_info byte 14): no window, on, the start
    /// check read something else than the FIFO, the start check failed,
    /// turned off after FAILURES failed runs.
    pub const NONE: u8 = 0;
    pub const ON: u8 = 1;
    pub const MISMATCH: u8 = 2;
    pub const CHECK_FAILED: u8 = 3;
    pub const OFF: u8 = 4;
    const FAILURES: u8 = 3;
    static mut STATE: u8 = NONE;
    static mut FAILED: u8 = 0;
    static mut PA: u32 = 0;
    pub fn state() -> u8 {
        unsafe { STATE }
    }
    /// DMA write runs still to be read back (`multi_by`).
    static mut CHECK_WRITES: u8 = 16;
    pub fn checking_writes() -> bool {
        unsafe {
            if CHECK_WRITES == 0 {
                return false;
            }
            CHECK_WRITES -= 1;
            true
        }
    }
    pub fn write_mismatch() {
        unsafe { STATE = MISMATCH };
    }
    /// The window's physical address while DMA is on.
    pub fn active() -> Option<u32> {
        unsafe { (STATE == ON).then_some(PA) }
    }
    /// Whether the CPU has the AES instructions: the loader's
    /// ID_AA64ISAR0_EL1, passed on in INFO words 3 ("ISAR") and 4.
    pub fn cpu_has_aes() -> bool {
        let w = |k: usize| unsafe { read_volatile((INFO + 4 * k) as *const u32) };
        w(3) == 0x52415349 && (w(4) >> 4) & 0xf >= 1
    }
    fn window() -> Option<u32> {
        let w = |k: usize| unsafe { read_volatile((INFO + 4 * k) as *const u32) };
        (w(0) == 0x414d4453 && w(2) == 17 && w(1) != 0 && w(1) & 0xfff == 0).then(|| w(1))
    }
    /// Clean and invalidate the lines of `len` bytes at `va`.
    fn civac(va: usize, len: usize) {
        let mut a = va & !(LINE - 1);
        while a < va + len {
            unsafe { core::arch::asm!("dc civac, {}", in(reg) a, options(nostack, preserves_flags)) };
            a += LINE;
        }
        unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) };
    }
    /// mtk-sd.c msdc_dma_calcs: 0xff less the byte sum of a descriptor's
    /// first 16 bytes (its checksum field clear).
    fn checksum(words: [u32; 4]) -> u32 {
        let sum = words.iter().flat_map(|w| w.to_le_bytes()).fold(0u8, |a, b| a.wrapping_add(b));
        (0xff - sum) as u32
    }
    fn put(va: usize, words: &[u32]) {
        for (k, w) in words.iter().enumerate() {
            unsafe { write_volatile((va + 4 * k) as *mut u32, *w) };
        }
    }
    /// The GPD at DESC (the zeroed GPD it links to at +0x40) and one BD per
    /// PIECE at +0x80, covering `len` bytes of BUF at `pa + 0x1000`.
    fn descriptors(pa: u32, len: usize) {
        put(DESC, &[0; 32]);
        let bds = (len + PIECE - 1) / PIECE;
        for j in 0..bds {
            let at = 0x80 + 16 * j as u32;
            let last = j + 1 == bds;
            let size = (len - j * PIECE).min(PIECE) as u32;
            let mut bd = [last as u32, if last { 0 } else { pa + at + 16 }, pa + 0x1000 + (j * PIECE) as u32, size];
            bd[0] |= checksum(bd) << 8;
            put(DESC + at as usize, &bd);
        }
        // HWO (the controller owns it) and BDP (it points at BDs).
        let mut gpd = [3, pa + 0x40, pa + 0x80, 0];
        gpd[0] |= checksum(gpd) << 8;
        put(DESC, &gpd);
        civac(DESC, 0x100);
    }
    /// The data command `op` at `lba` with `flags`, its data through the
    /// window. The controller is left in PIO mode, whatever happens.
    pub fn transfer(pa: u32, op: u32, lba: u32, flags: u32, data: &mut super::Data, timeout_ms: u32) -> Result<(), ()> {
        let len = match data {
            super::Data::Read(b) => b.len(),
            super::Data::Write(b) => b.len(),
        };
        if len == 0 || len > BYTES || len % 512 != 0 {
            return Err(());
        }
        match data {
            super::Data::Write(b) => {
                unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), BUF as *mut u8, len) };
                civac(BUF, len);
            }
            super::Data::Read(_) => civac(BUF, len),
        }
        descriptors(pa, len);
        let moved = run(pa, op, lba, flags, timeout_ms);
        if moved.is_err() {
            unsafe {
                FAILED += 1;
                if FAILED >= FAILURES {
                    STATE = OFF;
                }
            }
            return Err(());
        }
        if let super::Data::Read(b) = data {
            civac(BUF, len);
            unsafe { core::ptr::copy_nonoverlapping(BUF as *const u8, b.as_mut_ptr(), len) };
        }
        Ok(())
    }
    fn run(pa: u32, op: u32, lba: u32, flags: u32, timeout_ms: u32) -> Result<(), ()> {
        // DECSEN off: the controller does not check descriptor checksums
        // (which it can be told to sum over 12 or 16 bytes); they are
        // filled in all the same.
        set(DMA_CFG, reg(DMA_CFG) & !(1 << 1));
        // Descriptor mode (bit 8), 64-byte bursts (6 in bits 14:12).
        set(DMA_CTRL, (reg(DMA_CTRL) & !(0x7000 | 0x100 | 3)) | (6 << 12) | 0x100);
        if reg(DMA_SA_H4) & 0xf != 0 {
            set(DMA_SA_H4, reg(DMA_SA_H4) & !0xf);
        }
        set(DMA_SA, pa);
        set(IRQ, DMA_ERRORS);
        set(0, reg(0) & !8);
        let result = super::command(op, lba, flags).and_then(|_| {
            set(DMA_CTRL, reg(DMA_CTRL) | 1);
            wait(timeout_ms, || reg(IRQ) & (COMPLETE | ERRORS | DMA_ERRORS) != 0)?;
            if reg(IRQ) & (ERRORS | DMA_ERRORS) != 0 {
                return Err(());
            }
            Ok(())
        });
        set(DMA_CTRL, reg(DMA_CTRL) | 2);
        let stopped = wait(20, || reg(DMA_CTRL) & 2 == 0).and_then(|_| wait(20, || reg(DMA_CFG) & 1 == 0));
        set(0, reg(0) | 8);
        result.and(stopped)
    }
    /// At open: DMA goes on only if the window is there and the first 64
    /// KiB of the card read through it equal the same read through the
    /// FIFO, 4 KiB at a time (the window filled with a pattern first, so a
    /// transfer that moved nothing does not pass on a zeroed stretch).
    pub fn start() {
        let Some(pa) = window() else { return };
        unsafe { PA = pa };
        let sectors = (BYTES / 512) as u32;
        unsafe { core::ptr::write_bytes(BUF as *mut u8, 0xa5, BYTES) };
        civac(BUF, BYTES);
        descriptors(pa, BYTES);
        let ok = super::ready()
            .and_then(|_| super::command(23, sectors, 1 << 7))
            .and_then(|_| {
                set(super::FIFO, 1 << 31);
                wait(100, || reg(super::FIFO) & (1 << 31) == 0)?;
                set(0x50, sectors);
                run(pa, 18, 0, (512 << 16) | (2 << 11) | (1 << 7), 1000)
            });
        if ok.is_err() {
            super::stop();
            unsafe { STATE = CHECK_FAILED };
            return;
        }
        civac(BUF, BYTES);
        let mut piece = [0u8; 4096];
        for k in 0..BYTES / 4096 {
            if super::multi((k * 8) as u32, &mut super::Data::Read(&mut piece)).is_err() {
                super::stop();
                unsafe { STATE = CHECK_FAILED };
                return;
            }
            let same = piece.iter().enumerate().all(|(i, b)| unsafe { read_volatile((BUF + k * 4096 + i) as *const u8) } == *b);
            if !same {
                unsafe { STATE = MISMATCH };
                return;
            }
        }
        unsafe { STATE = ON };
    }
}
/// What the runs moved since start, and in how long (ms), for the log.
#[derive(Clone, Copy, Default)]
pub struct Rate {
    pub read_sectors: u32,
    pub read_ms: u32,
    pub write_sectors: u32,
    pub write_ms: u32,
}
static mut RATE: Rate = Rate { read_sectors: 0, read_ms: 0, write_sectors: 0, write_ms: 0 };
static mut RATE_TICKS: [u64; 2] = [0; 2];
/// Sectors `lba..` of `data`, in runs of at most RUN sectors, each a
/// multi-block command (a single sector the plain one). A run that fails is
/// stopped and done again sector by sector, once; an error there is the
/// disk's error.
fn run(lba: u32, mut data: Data) -> Result<(), ()> {
    let write = matches!(data, Data::Write(_));
    let start = unsafe { ticks() };
    let mut done = 0usize;
    let total = match &data {
        Data::Read(b) => b.len(),
        Data::Write(b) => b.len(),
    };
    if total % 512 != 0 {
        return Err(());
    }
    while done < total {
        let len = (total - done).min(RUN * 512);
        let at = lba + (done / 512) as u32;
        let mut piece = match &mut data {
            Data::Read(b) => Data::Read(&mut b[done..done + len]),
            Data::Write(b) => Data::Write(&b[done..done + len]),
        };
        let ok = if len == 512 {
            one(at, &mut piece)
        } else if multi(at, &mut piece).is_ok() {
            Ok(())
        } else {
            stop();
            (0..len / 512).try_for_each(|k| {
                let mut s = match &mut piece {
                    Data::Read(b) => Data::Read(&mut b[k * 512..k * 512 + 512]),
                    Data::Write(b) => Data::Write(&b[k * 512..k * 512 + 512]),
                };
                one(at + k as u32, &mut s)
            })
        };
        ok?;
        done += len;
    }
    unsafe {
        let r = &mut *core::ptr::addr_of_mut!(RATE);
        let t = &mut *core::ptr::addr_of_mut!(RATE_TICKS);
        let k = write as usize;
        t[k] += ticks().wrapping_sub(start) as u64;
        let ms = (t[k] / ticks_per_ms.max(1) as u64) as u32;
        if write {
            r.write_sectors = r.write_sectors.wrapping_add((total / 512) as u32);
            r.write_ms = ms;
        } else {
            r.read_sectors = r.read_sectors.wrapping_add((total / 512) as u32);
            r.read_ms = ms;
        }
    }
    Ok(())
}
/// One sector with the single-block commands.
fn one(lba: u32, data: &mut Data) -> Result<(), ()> {
    let mut s = [0u8; 512];
    match data {
        Data::Read(b) => {
            transfer(17, lba, &mut s)?;
            b.copy_from_slice(&s);
        }
        Data::Write(b) => {
            s.copy_from_slice(b);
            transfer(24, lba, &mut s)?;
        }
    }
    Ok(())
}
fn read_card(op: u32, lba: u32) -> Result<Sector, ()> {
    let mut s = [0; 512];
    transfer(op, lba, &mut s)?;
    Ok(s)
}
pub struct Disk {
    pub sectors: usize,
    cached: bool,
    retired: bool,
    /// Android's userdata partition (first and last sector), from the live GPT.
    userdata: Option<(u32, u32)>,
    /// The installed apps' extent: the end of boot_b, or userdata once claimed.
    apps_first: u32,
    apps_count: usize,
    /// Where a data volume would go this boot (services/storage/extent.rs):
    /// sectors of the storage volume in boot_b, or of userdata (`raw`) once
    /// claimed and read. Storage holds it to the recorded place (mount.rs)
    /// and sets `data`, the extent served, which is nothing until then.
    offer: extent::Place,
    data: extent::Place,
    /// EXT_CSD fields about RPMB and the boot partitions, from the one read
    /// `open_checked` makes anyway (`card_info`).
    card: [u8; 16],
    /// The slot geometry once looked up (slot_geometry), for `slot_ota` builds.
    #[cfg(slot_ota)]
    slots: Option<Option<(u32, [u32; 2], u32)>>,
}
/// EXT_CSD bytes (JEDEC JESD84-B51 numbering), all read-only facts or the
/// card's current settings, in this order: EXT_CSD_REV [192],
/// RPMB_SIZE_MULT [168] (RPMB is that many 128 KiB), REL_WR_SEC_C [222],
/// WR_REL_PARAM [166], PARTITION_SUPPORT [160], PARTITION_CONFIG [179],
/// BOOT_SIZE_MULT [226], BOOT_WP [173], BOOT_WP_STATUS [174],
/// PARTITION_SETTING_COMPLETED [155], USER_WP [171], PRE_EOL_INFO [267],
/// DEVICE_LIFE_TIME_EST_TYP_A [268] and _B [269], 0, 0. Whether RPMB's
/// authentication key is programmed is not among them: only an RPMB read
/// request answers that, and this driver makes none (it would switch the
/// card's partition access first, a write to PARTITION_CONFIG, the byte that
/// also selects the boot partition): docs/hardware-root-of-trust.md.
fn card_fields(ext: &[u8]) -> [u8; 16] {
    let mut c = [0u8; 16];
    for (k, at) in [192, 168, 222, 166, 160, 179, 226, 173, 174, 155, 171, 267, 268, 269].into_iter().enumerate() {
        c[k] = ext[at];
    }
    c
}
impl Disk {
    pub fn open_checked() -> Result<Self, &'static [u8]> {
        if reg(0) & 0x81 != 0x81 || reg(0x9c) & 1 != 0 {
            return Err(b"EMMC HOST STATE");
        }
        set(0x10, 0);
        set(0, reg(0) | 8);
        let response = status().map_err(|_| b"EMMC CMD13" as &[u8])?;
        if (response >> 9) & 15 == 3 {
            command(7, RCA, 1 << 7).map_err(|_| b"EMMC SELECT" as &[u8])?;
        }
        let ext = read_card(8, 0).map_err(|_| b"EMMC EXT CSD" as &[u8])?;
        let capacity = u32::from_le_bytes(ext[212..216].try_into().unwrap());
        if capacity <= 4 * 1024 * 1024 || ext[179] & 7 != 0 || ext[61] != 0 || ext[15] & 1 != 0 {
            return Err(b"EMMC ACCESS MODE");
        }
        let userdata = volume::verify(|lba| read_card(17, lba), capacity)?;
        #[cfg(emmc_dma)]
        dma::start();
        Ok(Self {
            sectors: volume::SECTORS,
            cached: ext[33] & 1 != 0,
            retired: false,
            userdata,
            apps_first: volume::APPS,
            apps_count: volume::APP_SECTORS,
            // Until userdata is claimed: the end of the storage volume that
            // the flat files never used (extent.rs).
            offer: extent::small(volume::SECTORS),
            data: extent::NOWHERE,
            card: card_fields(&ext),
            #[cfg(slot_ota)]
            slots: None,
        })
    }
    /// What the card's EXT_CSD says about RPMB and the boot partitions
    /// (`card_fields`), for the Open Runtime's log. Nothing is asked of the
    /// card for it: these bytes are from the EXT_CSD read at open.
    /// Byte 14 says how the runs move their data (`dma::state`: 0 by the
    /// FIFO, 1 by DMA, 2-4 by the FIFO because the DMA window failed).
    /// Whether the CPU has the AES instructions (`dma::cpu_has_aes`).
    #[cfg(emmc_dma)]
    pub fn cpu_has_aes(&self) -> bool {
        dma::cpu_has_aes()
    }
    pub fn card_info(&self) -> [u8; 16] {
        #[allow(unused_mut)]
        let mut c = self.card;
        #[cfg(emmc_dma)]
        {
            c[14] = dma::state();
            c[15] = dma::cpu_has_aes() as u8;
        }
        c
    }
    fn finish<T>(&mut self, r: Result<T, ()>) -> Result<T, ()> {
        if r.is_err() {
            self.retired = true;
        }
        r
    }
    pub fn read(&mut self, i: usize) -> Result<Sector, ()> {
        if self.retired {
            return Err(());
        }
        let lba = volume::sector(i)?;
        self.finish(read_card(17, lba))
    }
    pub fn write(&mut self, i: usize, s: &mut Sector) -> Result<(), ()> {
        if self.retired {
            return Err(());
        }
        let lba = volume::sector(i)?;
        self.finish(transfer(24, lba, s))
    }
    pub fn flush(&mut self) -> Result<(), ()> {
        if self.retired {
            return Err(());
        }
        if self.cached {
            // EXT_CSD FLUSH_CACHE, MMC SWITCH byte-write with R1b.
            let result = command(6, (3 << 24) | (32 << 16) | (1 << 8), 7 << 7);
            self.finish(result)?;
        }
        self.finish(ready())
    }
    pub fn commit(&mut self, i: usize, s: &mut Sector) -> Result<(), ()> {
        self.write(i, s)?;
        self.flush()
    }
    /// Use Android's userdata partition for the installed apps when VioletOS has
    /// claimed it (its tag in the first sector). The first time, the apps kept at
    /// the end of boot_b are copied over, then the move is recorded. Returns
    /// what happened, for the storage diagnostic.
    #[allow(dead_code)]
    pub fn adopt_userdata(&mut self) -> &'static [u8] {
        let Some((first, last)) = self.userdata else { return b"NO USERDATA" };
        let Ok(claim) = read_card(17, first) else { return b"USERDATA READ" };
        if &claim[..volume::USERDATA_TAG.len()] != volume::USERDATA_TAG || claim[volume::USERDATA_TAG.len()..].iter().any(|&b| b != 0) {
            return b"USERDATA NOT CLAIMED";
        }
        let start = first + volume::USERDATA_HEADER;
        let Ok(state) = read_card(17, first + 1) else { return b"USERDATA READ" };
        if &state[..volume::MOVED_TAG.len()] != volume::MOVED_TAG {
            // Copy the old extent whole (a partial copy is simply redone next boot).
            let mut buf = [0u8; 8 * 512];
            let mut i = 0usize;
            while i < volume::APP_SECTORS {
                let n = (volume::APP_SECTORS - i).min(8);
                let b = &mut buf[..n * 512];
                if run(volume::APPS + i as u32, Data::Read(b)).is_err() {
                    return b"APPS MOVE READ";
                }
                if run(start + i as u32, Data::Write(b)).is_err() {
                    return b"APPS MOVE WRITE";
                }
                i += n;
            }
            if self.flush().is_err() {
                return b"APPS MOVE FLUSH";
            }
            let mut moved = [0u8; 512];
            moved[..volume::MOVED_TAG.len()].copy_from_slice(volume::MOVED_TAG);
            if transfer(24, first + 1, &mut moved).is_err() || self.flush().is_err() {
                return b"APPS MOVE RECORD";
            }
        }
        self.apps_first = start;
        self.apps_count = (last + 1 - start) as usize;
        // The installed apps keep the first gibibyte, which is more than the
        // app store can ever reach; the data volume takes the next one
        // (extent.rs has the arithmetic and why).
        if let Some((apps, first, count)) = extent::userdata(start, last) {
            self.apps_count = apps as usize;
            self.offer = extent::Place { first, count, raw: true };
        }
        b"APPS IN USERDATA"
    }
    #[allow(dead_code)]
    pub fn data_offer(&self) -> extent::Place {
        self.offer
    }
    #[allow(dead_code)]
    pub fn use_data(&mut self, p: extent::Place) {
        self.data = p;
    }
    /// The data volume's extent, and nothing outside it.
    #[allow(dead_code)]
    pub fn data_sectors(&self) -> usize {
        self.data.count as usize
    }
    fn data_lba(&self, i: usize) -> Result<u32, ()> {
        if self.retired || i >= self.data.count as usize {
            return Err(());
        }
        if self.data.raw {
            Ok(self.data.first + i as u32)
        } else {
            volume::sector(self.data.first as usize + i)
        }
    }
    #[allow(dead_code)]
    pub fn data_read(&mut self, i: usize) -> Result<Sector, ()> {
        let lba = self.data_lba(i)?;
        self.finish(read_card(17, lba))
    }
    #[allow(dead_code)]
    pub fn data_write(&mut self, i: usize, s: &mut Sector) -> Result<(), ()> {
        let lba = self.data_lba(i)?;
        self.finish(transfer(24, lba, s))
    }
    /// The first sector of `n` at `i` of the data extent, if all of them
    /// lie in it (the extent is contiguous on the card either way).
    fn data_span(&self, i: usize, n: usize) -> Result<u32, ()> {
        let end = i.checked_add(n).ok_or(())?;
        if n == 0 || end > self.data.count as usize {
            return Err(());
        }
        let last = self.data_lba(end - 1)?;
        let first = self.data_lba(i)?;
        if last - first != n as u32 - 1 {
            return Err(());
        }
        Ok(first)
    }
    /// `buf.len() / 512` sectors of the data extent from `i`, in multi-block runs.
    #[allow(dead_code)]
    pub fn data_read_run(&mut self, i: usize, buf: &mut [u8]) -> Result<(), ()> {
        let lba = self.data_span(i, buf.len() / 512)?;
        self.finish(run(lba, Data::Read(buf)))
    }
    #[allow(dead_code)]
    pub fn data_write_run(&mut self, i: usize, buf: &[u8]) -> Result<(), ()> {
        let lba = self.data_span(i, buf.len() / 512)?;
        self.finish(run(lba, Data::Write(buf)))
    }
    /// What the runs moved and how long they took (`Rate`), as DISK_INFO's
    /// second 16 bytes: read sectors, read ms, written sectors, write ms.
    pub fn rate(&self) -> [u8; 16] {
        let r = unsafe { *core::ptr::addr_of!(RATE) };
        let mut b = [0u8; 16];
        for (k, v) in [r.read_sectors, r.read_ms, r.write_sectors, r.write_ms].into_iter().enumerate() {
            b[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        b
    }
    /// The installed apps' extent: the end of boot_b, or userdata once claimed.
    #[allow(dead_code)]
    pub fn app_sectors(&self) -> usize {
        self.apps_count
    }
    fn app_lba(&self, i: usize) -> Result<u32, ()> {
        if i >= self.apps_count {
            return Err(());
        }
        Ok(self.apps_first + i as u32)
    }
    #[allow(dead_code)]
    pub fn app_read(&mut self, i: usize) -> Result<Sector, ()> {
        if self.retired {
            return Err(());
        }
        let lba = self.app_lba(i)?;
        self.finish(read_card(17, lba))
    }
    #[allow(dead_code)]
    pub fn app_write(&mut self, i: usize, s: &mut Sector) -> Result<(), ()> {
        if self.retired {
            return Err(());
        }
        let lba = self.app_lba(i)?;
        self.finish(transfer(24, lba, s))
    }
    fn app_span(&self, i: usize, n: usize) -> Result<u32, ()> {
        let end = i.checked_add(n).ok_or(())?;
        if self.retired || n == 0 || end > self.apps_count {
            return Err(());
        }
        self.app_lba(i)
    }
    /// `buf.len() / 512` sectors of the installed apps' extent from `i`.
    #[allow(dead_code)]
    pub fn app_read_run(&mut self, i: usize, buf: &mut [u8]) -> Result<(), ()> {
        let lba = self.app_span(i, buf.len() / 512)?;
        self.finish(run(lba, Data::Read(buf)))
    }
    #[allow(dead_code)]
    pub fn app_write_run(&mut self, i: usize, buf: &[u8]) -> Result<(), ()> {
        let lba = self.app_span(i, buf.len() / 512)?;
        self.finish(run(lba, Data::Write(buf)))
    }
}

// Full-system updates into boot_a / boot_b and the A/B metadata in misc
// (services/storage/slotwrite.rs, slot.rs). NOT ENABLED: no build sets
// `slot_ota`, because what Motorola's bootloader does with the record has
// not been seen on a handset and the running slot is not passed by the
// loader yet (slot.rs lists what is unknown). When enabled, every address
// comes from the live CRC-checked GPT and only these sectors can be reached:
// misc + 4 and the first 16 MiB of boot_a and boot_b (in boot_b that ends
// exactly at the storage marker). Nothing is offered while Android may still
// be on slot A: only once `moto-flash --take-userdata` has claimed userdata.
#[cfg(any(slot_ota, slot_mark))]
#[path = "slot.rs"]
pub mod slot;
#[cfg(slot_ota)]
impl Disk {
    pub const SLOT_SECTORS: u32 = 16 * 1024 * 1024 / 512;
    /// (bootloader_control sector, first sector of boot_a and boot_b, sectors per slot).
    pub fn slot_geometry(&mut self) -> Option<(u32, [u32; 2], u32)> {
        if self.retired || self.apps_first == volume::APPS {
            return None;
        }
        if let Some(known) = self.slots {
            return known;
        }
        let found = self.find_slots();
        self.slots = Some(found);
        found
    }
    fn find_slots(&mut self) -> Option<(u32, [u32; 2], u32)> {
        let ext = read_card(8, 0).ok()?;
        let capacity = u32::from_le_bytes(ext[212..216].try_into().ok()?);
        let mut found = [None; 3];
        slot::gpt_find(|lba| read_card(17, lba), capacity, &[b"misc", b"boot_a", b"boot_b"], &mut found).ok()?;
        let (misc, a, b) = (found[0]?, found[1]?, found[2]?);
        if b.0 != volume::BOOT_B || volume::MARKER != b.0 + Self::SLOT_SECTORS
            || a.1 - a.0 + 1 < Self::SLOT_SECTORS || misc.1 - misc.0 < slot::MISC_SECTOR
        {
            return None;
        }
        Some((misc.0 + slot::MISC_SECTOR, [a.0, b.0], Self::SLOT_SECTORS))
    }
    fn slot_lba(&mut self, lba: u32) -> Result<u32, ()> {
        let (control, first, sectors) = self.slot_geometry().ok_or(())?;
        if lba == control || first.iter().any(|&f| (f..f + sectors).contains(&lba)) {
            Ok(lba)
        } else {
            Err(())
        }
    }
    pub fn slot_read(&mut self, lba: u32) -> Result<Sector, ()> {
        let at = self.slot_lba(lba)?;
        self.finish(read_card(17, at))
    }
    pub fn slot_write(&mut self, lba: u32, s: &mut Sector) -> Result<(), ()> {
        let at = self.slot_lba(lba)?;
        self.finish(transfer(24, at, s))
    }
}

// Marking the running boot slot successful, as the stock boot HAL's
// MarkBootSuccessful does (slot.rs), so LK stops spending its tries on a
// healthy VioletOS. Built with `--cfg slot_mark` (the AArch64 handset build,
// image/packages/build.py). It reaches one sector: misc + 4, found by name in
// the live CRC-checked GPT (whose boot_b must be where this volume is),
// holding the 32-byte bootloader_control record at byte 0x800 of misc. The
// record is read and must decode (magic, version, two slots, CRC) before
// anything is written; the sector is written back with only that record
// changed (successful, tries 1 for `running`; nothing when it is already
// marked), flushed and read back. `before` and `after` are the record as read
// and as it stands afterwards, for USB Diagnostics.
#[cfg(slot_mark)]
impl Disk {
    fn control_sector(&mut self) -> Result<u32, slot::Error> {
        let ext = read_card(8, 0).map_err(|_| slot::Error::Io)?;
        let capacity = u32::from_le_bytes([ext[212], ext[213], ext[214], ext[215]]);
        let mut found = [None; 2];
        slot::gpt_find(|lba| read_card(17, lba), capacity, &[b"misc", b"boot_b"], &mut found)?;
        let (misc, b) = (found[0].ok_or(slot::Error::Slot)?, found[1].ok_or(slot::Error::Slot)?);
        if b.0 != volume::BOOT_B || misc.1 - misc.0 < slot::MISC_SECTOR {
            return Err(slot::Error::Slot);
        }
        Ok(misc.0 + slot::MISC_SECTOR)
    }
    pub fn mark_running_slot(&mut self, running: usize, before: &mut [u8; 32], after: &mut [u8; 32])
        -> Result<bool, slot::Error> {
        if self.retired {
            return Err(slot::Error::Io);
        }
        let lba = self.control_sector()?;
        let first = read_card(17, lba).map_err(|_| slot::Error::Io)?;
        before.copy_from_slice(&first[..32]);
        let changed = slot::update(|| read_card(17, lba), |s| transfer(24, lba, s), |c| c.mark_successful(running))?;
        if changed {
            self.flush().map_err(|_| slot::Error::Io)?;
        }
        let last = read_card(17, lba).map_err(|_| slot::Error::Io)?;
        after.copy_from_slice(&last[..32]);
        Ok(changed)
    }
}

// These two records sit beyond the filesystem and require their own provisioned
// marker. Only loader/supervisor code is built with this interface.
#[cfg(boot_trace)]
impl Disk {
    pub fn boot_record(&mut self, stage: u8) -> Result<u8, ()> {
        let header = volume::MARKER + volume::SECTORS as u32 + 1;
        boot_history::update(stage, |i| read_card(17, header + i), |slot, bytes| {
            transfer(24, header + slot, bytes)?;
            self.flush()
        })
    }
}

#[cfg(boot_trace)]
#[path = "boot_history.rs"]
mod boot_history;

// Package catalogs occupy their own marked extent after the history sectors.
// No package-sector index can address stopwatch files, history or another slot.
#[cfg(package_catalog)]
pub struct PackageDisk { disk: Disk, pub sectors: usize }
#[cfg(package_catalog)]
impl PackageDisk {
    const HEADER: u32 = volume::MARKER + volume::SECTORS as u32 + 4;
    /// Two banks of system/package-manager/catalog_volume.rs BANK (1 + 2944) sectors.
    const COUNT: usize = 2 * (1 + 0x170000 / 512);
    pub fn open() -> Option<Self> {
        let disk = Disk::open_checked().ok()?;
        let h = read_card(17, Self::HEADER).ok()?;
        let tag = b"VioletOS catalog banks v1\n";
        if &h[..tag.len()] != tag || h[tag.len()..].iter().any(|&v|v!=0) { return None; }
        Some(Self {disk, sectors: Self::COUNT})
    }
    fn lba(i: usize) -> Result<u32, ()> {
        if i >= Self::COUNT { return Err(()); }
        Ok(Self::HEADER + 1 + i as u32)
    }
    pub fn read(&mut self,i:usize)->Result<Sector,()> {read_card(17,Self::lba(i)?)}
    pub fn write(&mut self,i:usize,b:&mut Sector)->Result<(),()> {transfer(24,Self::lba(i)?,b)}
    pub fn flush(&mut self)->Result<(),()> {self.disk.flush()}
    pub fn commit(&mut self,i:usize,b:&mut Sector)->Result<(),()> {self.write(i,b)?;self.flush()}
}
