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
//! Not done here: DMA (Storage is given no physical address for a buffer of
//! its own, so the controller cannot be pointed at one); no TRIM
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
    command(
        if write { 25 } else { 18 },
        lba,
        (512 << 16) | (2 << 11) | (1 << 7) | ((write as u32) << 13),
    )?;
    pio(data, 500 + n as u32 * 4)?;
    if write {
        ready()?;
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
    pub fn card_info(&self) -> [u8; 16] {
        self.card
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
