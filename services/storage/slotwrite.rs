//! Writing a full-system update into the inactive boot slot.
//!
//! Who may do what (storage.rs routes the requests):
//!
//! - The Open Runtime (badge 3, for Settings or the Agent; runtime/open/
//!   update.rs) writes and reads sectors of the INACTIVE slot only, through
//!   the 64 KiB app window, and asks Storage to hash what is on the disk, in
//!   order from sector 0. It can never address the running slot, the slot
//!   metadata or anything else on the disk, and it cannot make a slot
//!   bootable.
//! - The supervisor (badge 0) reads the manifest the update put in the
//!   inactive slot's last sector, takes the digest of what Storage read
//!   back, checks the signature itself (system/package-manager/ota.rs) and
//!   only then asks Storage to switch. Storage switches only if the digest it
//!   holds covers exactly the sectors named and equals the one the
//!   supervisor checked; any write since the hash cancels it. Once the
//!   system has run healthy the supervisor asks Storage to mark the running
//!   slot successful, so the bootloader stops spending its tries.
//!
//! The first write of a boot marks the inactive slot unbootable (and flushes)
//! before any image byte changes, so a torn or half-written slot is never
//! booted even if it was bootable before. The slot metadata is Android's
//! bootloader_control (targets/moto-g-pure/slot.rs).
//!
//! Three rules keep a fallback slot (as AOSP's update_engine does):
//!
//! - Nothing is written and nothing switched while the running slot is still
//!   a trial (not marked successful): during a trial the inactive slot is the
//!   only known-good system, and making it unbootable could leave none.
//! - The manifest is held in memory until the switch, so a bundle the
//!   supervisor refuses (`update check`) has changed nothing on the disk,
//!   the inactive slot's metadata included.
//! - A switch always makes the slot unbootable first and then active, so the
//!   activated slot is a counted trial even if it was proven before.
#![allow(dead_code)]

#[path = "sha256.rs"]
pub mod sha256;
#[path = "../../targets/moto-g-pure/slot.rs"]
pub mod slot;

use sha256::Sha256;

pub type Sector = [u8; 512];

/// Raw access to the sectors this module computes; the backend may refuse
/// anything outside the geometry it reported.
pub trait Medium {
    fn read(&mut self, lba: u32) -> Result<Sector, ()>;
    fn write(&mut self, lba: u32, sector: &mut Sector) -> Result<(), ()>;
    fn flush(&mut self) -> Result<(), ()>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    /// The sector holding bootloader_control (misc + 4 on the handset).
    pub control: u32,
    /// First sector of slot A and slot B.
    pub first: [u32; 2],
    /// Sectors of each slot that an update may use; the last holds the manifest.
    pub sectors: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No slot geometry, no valid metadata or no known running slot.
    Unavailable,
    Bounds,
    Io,
    Metadata(slot::Error),
    /// A hash step that does not continue where the last one stopped.
    Order,
    /// The supervisor's digest is not what Storage read back, or nothing was hashed.
    Digest,
    /// The running slot is still a trial: it must be marked successful first.
    Trial,
}

/// Most sectors hashed by one request, so Storage keeps answering others.
pub const HASH_STEP: u32 = 2048;

pub struct Updater {
    geo: Option<Geometry>,
    running: usize,
    /// The inactive slot was made unbootable since the last switch (or boot).
    guarded: bool,
    sha: Sha256,
    hashed: u32,
    /// The manifest sent for this update, written to the disk only by `switch`.
    pending: Option<Sector>,
}

impl Updater {
    /// `running` is the slot the bootloader started; without it nothing is allowed.
    pub fn new(geo: Option<Geometry>, running: Option<usize>) -> Updater {
        let ok = running.is_some_and(|r| r < 2) && geo.is_some_and(|g| g.sectors >= 2);
        Updater { geo: if ok { geo } else { None }, running: running.unwrap_or(0), guarded: false, sha: Sha256::new(), hashed: 0, pending: None }
    }
    /// The QEMU model: the slot the bootloader recorded in slot_suffix.
    pub fn from_control(geo: Option<Geometry>, m: &mut impl Medium) -> Updater {
        let running = geo.and_then(|g| m.read(g.control).ok()).and_then(|s| slot::Control::decode(&s).ok()).and_then(|c| c.suffix());
        Updater::new(geo, running)
    }
    pub fn running(&self) -> Option<usize> {
        self.geo.map(|_| self.running)
    }
    fn inactive(&self) -> usize {
        1 - self.running
    }
    /// Sectors of the inactive slot, 0 when updates are unavailable.
    pub fn capacity(&self) -> u32 {
        self.geo.map_or(0, |g| g.sectors)
    }
    fn lba(&self, first: u32, count: u32) -> Result<u32, Error> {
        let g = self.geo.ok_or(Error::Unavailable)?;
        if count == 0 || first.checked_add(count).map_or(true, |end| end > g.sectors) {
            return Err(Error::Bounds);
        }
        Ok(g.first[self.inactive()] + first)
    }
    fn metadata(&self, m: &mut impl Medium, change: impl FnOnce(&mut slot::Control) -> Result<bool, slot::Error>) -> Result<bool, Error> {
        let g = self.geo.ok_or(Error::Unavailable)?;
        let cell = core::cell::RefCell::new(&mut *m);
        let changed = slot::update(|| cell.borrow_mut().read(g.control), |s| cell.borrow_mut().write(g.control, s), change)
            .map_err(Error::Metadata)?;
        if changed {
            m.flush().map_err(|_| Error::Io)?;
        }
        Ok(changed)
    }
    /// Whether the running slot is marked successful, read from the disk now.
    pub fn proven(&self, m: &mut impl Medium) -> Result<bool, Error> {
        let g = self.geo.ok_or(Error::Unavailable)?;
        let s = m.read(g.control).map_err(|_| Error::Io)?;
        let c = slot::Control::decode(&s).map_err(Error::Metadata)?;
        Ok(c.slot(self.running).successful)
    }
    /// Make the inactive slot unbootable (once per update) after checking that
    /// the running slot is proven.
    fn guard(&mut self, m: &mut impl Medium) -> Result<(), Error> {
        if !self.proven(m)? {
            return Err(Error::Trial);
        }
        if !self.guarded {
            let inactive = self.inactive();
            self.metadata(m, |c| c.set_unbootable(inactive))?;
            self.guarded = true;
        }
        Ok(())
    }
    /// Write sectors of the inactive slot from `first`. A single sector at
    /// the manifest's place is the manifest: it is kept in memory (the disk
    /// is not touched) until `switch`. Image writes never cover that sector.
    pub fn write(&mut self, m: &mut impl Medium, first: u32, sectors: &mut [Sector]) -> Result<(), Error> {
        let at = self.lba(first, sectors.len() as u32)?;
        let last = self.capacity() - 1;
        // Whatever was hashed no longer describes the slot.
        self.sha = Sha256::new();
        self.hashed = 0;
        if first == last && sectors.len() == 1 {
            self.pending = Some(sectors[0]);
            return Ok(());
        }
        if first + sectors.len() as u32 > last {
            return Err(Error::Bounds);
        }
        if !self.guarded {
            self.guard(m)?;
        }
        for (k, s) in sectors.iter_mut().enumerate() {
            m.write(at + k as u32, s).map_err(|_| Error::Io)?;
        }
        Ok(())
    }
    pub fn read(&self, m: &mut impl Medium, first: u32, out: &mut [Sector]) -> Result<(), Error> {
        let at = self.lba(first, out.len() as u32)?;
        for (k, s) in out.iter_mut().enumerate() {
            *s = m.read(at + k as u32).map_err(|_| Error::Io)?;
        }
        Ok(())
    }
    /// Hash `count` sectors from `first` as they read back from the disk.
    /// Steps go in order from sector 0 and never cover the manifest sector.
    /// Returns the sectors hashed so far.
    pub fn hash(&mut self, m: &mut impl Medium, first: u32, count: u32) -> Result<u32, Error> {
        let cap = self.capacity();
        if first != self.hashed {
            return Err(Error::Order);
        }
        if count > HASH_STEP || cap == 0 || first.saturating_add(count) > cap - 1 {
            return Err(Error::Bounds);
        }
        let at = self.lba(first, count)?;
        // Data written must be on the medium before it counts as read back.
        m.flush().map_err(|_| Error::Io)?;
        for k in 0..count {
            match m.read(at + k) {
                Ok(s) => self.sha.update(&s),
                Err(()) => {
                    self.sha = Sha256::new();
                    self.hashed = 0;
                    return Err(Error::Io);
                }
            }
        }
        self.hashed += count;
        Ok(self.hashed)
    }
    /// The manifest sector: the last sector of the inactive slot.
    /// The one sent in this boot if there is one, else what the disk holds.
    pub fn manifest(&self, m: &mut impl Medium) -> Result<Sector, Error> {
        if let Some(p) = self.pending.filter(|_| self.geo.is_some()) {
            return Ok(p);
        }
        let mut out = [[0u8; 512]; 1];
        self.read(m, self.capacity().saturating_sub(1), &mut out)?;
        Ok(out[0])
    }
    /// The digest of exactly `sectors` sectors read back from sector 0.
    pub fn digest(&self, sectors: u32) -> Result<[u8; 32], Error> {
        if sectors == 0 || self.hashed != sectors {
            return Err(Error::Digest);
        }
        Ok(self.sha.clone().finish())
    }
    /// Make the inactive slot the one the bootloader tries next (the
    /// supervisor has checked the manifest's signature and `expect`).
    /// The slot is made unbootable first (if no write did so), so it is
    /// activated as a counted trial whatever its successful bit said, and
    /// never while the running slot is itself a trial.
    pub fn switch(&mut self, m: &mut impl Medium, sectors: u32, expect: &[u8; 32]) -> Result<(), Error> {
        if &self.digest(sectors)? != expect {
            return Err(Error::Digest);
        }
        self.guard(m)?;
        if let Some(mut p) = self.pending {
            let at = self.lba(self.capacity() - 1, 1)?;
            m.write(at, &mut p).map_err(|_| Error::Io)?;
        }
        m.flush().map_err(|_| Error::Io)?;
        let (inactive, running) = (self.inactive(), self.running);
        self.metadata(m, |c| c.set_active(inactive, running).map(|_| true))?;
        // A later write must make the slot unbootable again first.
        self.guarded = false;
        self.pending = None;
        self.sha = Sha256::new();
        self.hashed = 0;
        Ok(())
    }
    /// The running system is healthy: stop the bootloader spending tries on it.
    /// Ok(false) when it was already marked (nothing written).
    pub fn mark_successful(&mut self, m: &mut impl Medium) -> Result<bool, Error> {
        let running = self.running;
        self.metadata(m, |c| c.mark_successful(running))
    }
}

/// Backend for Fogona A<->B inactive-slot GPT OTA across UFS LUN 3 (`boot_a`)
/// and LUN 5 (`boot_b`). The running slot is never touched during staging or
/// read-back hashing; only `switch_to_target()` demotes it to proven fallback.
pub trait FogonaSlotMedium {
    /// Whether the currently running slot is active and marked successful (read live from its GPT).
    fn running_proven(&mut self) -> Result<bool, ()>;
    /// Mark the INACTIVE target slot unbootable (`0x80`, backup GPT then primary GPT)
    /// before writing any image sector. Must never touch the running slot.
    fn guard_target_unbootable(&mut self) -> Result<(), ()>;
    /// Commit the A<->B switch after manifest write + flush:
    /// re-verify staged v4/`ARM\x64`/`FGIMAGE1` head on target, arm target as active
    /// counted trial (`0x37`), demote proven running slot to rollback fallback
    /// (`priority=2`, `active=0`, `successful=1` preserved), swap Qualcomm Type GUIDs
    /// if applicable, and switch UFS `bBootLunEn` to the target XBL LUN.
    fn switch_to_target(&mut self) -> Result<(), ()>;
    /// Write whole 512-byte sectors to the INACTIVE target slot from offset `first` (64 KiB DMA runs).
    fn write_target_run(&mut self, first: u32, buf: &[u8]) -> Result<(), ()>;
    /// Read whole 512-byte sectors from the INACTIVE target slot from offset `first` (64 KiB DMA runs).
    fn read_target_run(&mut self, first: u32, buf: &mut [u8]) -> Result<(), ()>;
    /// Flush the INACTIVE target slot's UFS LUN (`SYNCHRONIZE CACHE(10)`).
    fn flush_target(&mut self) -> Result<(), ()>;
    /// Validate Android boot v4 + `ARM\x64` + `FGIMAGE1` image head before touching flash.
    fn validate_head(&self, sector0: &Sector, kernel_head: &Sector) -> Result<(), ()>;
}

/// Fogona A<->B inactive-slot ping-pong OTA state machine:
/// - Unavailable (`capacity == 0`) on RAM `fastboot boot` trials, ambiguous GPTs,
///   or unpopulated inactive-slot bootloader firmware (`slot == None`).
/// - Refuses writes and switches while the running slot is still an unproven trial
///   (`Error::Trial`), keeping the inactive slot intact as rollback.
/// - Validates the Android boot v4 + `ARM\x64` + `FGIMAGE1` header before touching flash.
/// - Marks the INACTIVE target slot unbootable (`0x80`) before the first image write,
///   never touching the running slot during download, retry, or read-back SHA-256.
/// - Holds the manifest sector in memory until `switch()`, reads back and hashes
///   with multi-block UFS DMA runs, then writes manifest + flushes + switches active
///   slot to the target as a counted trial while keeping the running slot proven.
pub struct FogonaAbUpdater {
    slot: Option<(usize, u32)>,
    guarded: bool,
    sha: Sha256,
    hashed: u32,
    pending: Option<Sector>,
}

impl FogonaAbUpdater {
    /// `slot` is `Some((running_slot_index, target_sectors))` (`0` = A, `1` = B).
    pub fn new(slot: Option<(usize, u32)>) -> Self {
        Self {
            slot: slot.filter(|&(r, n)| r < 2 && n >= 16),
            guarded: false,
            sha: Sha256::new(),
            hashed: 0,
            pending: None,
        }
    }
    pub fn running(&self) -> Option<usize> {
        self.slot.map(|(r, _)| r)
    }
    pub fn target(&self) -> Option<usize> {
        self.slot.map(|(r, _)| 1 - r)
    }
    pub fn capacity(&self) -> u32 {
        self.slot.map_or(0, |(_, n)| n)
    }
    pub fn proven(&self, m: &mut impl FogonaSlotMedium) -> Result<bool, Error> {
        self.slot.ok_or(Error::Unavailable)?;
        m.running_proven().map_err(|_| Error::Io)
    }
    const BOOT_V4_MAX_BYTES: u64 = (96 * 1024 * 1024) - 4096;

    fn v4_total_bytes(sector0: &[u8]) -> Option<u64> {
        if sector0.len() < 512 || &sector0[..8] != b"ANDROID!" {
            return None;
        }
        let u32le = |off: usize| u32::from_le_bytes(sector0[off..off + 4].try_into().unwrap());
        let kernel_size = u32le(8);
        let ramdisk_size = u32le(12);
        let header_size = u32le(20);
        let header_version = u32le(40);
        if header_version != 4 || header_size != 1584 || kernel_size < 104 {
            return None;
        }
        let page = 4096u64;
        let align = |n: u32| u64::from(n).checked_add(page - 1).map(|v| (v / page) * page);
        let total = page
            .checked_add(align(kernel_size)?)?
            .checked_add(align(ramdisk_size)?)?;
        (total <= Self::BOOT_V4_MAX_BYTES).then_some(total)
    }

    fn check_v4_sector0(sector0: &[u8], cap: u32) -> bool {
        let Some(total) = Self::v4_total_bytes(sector0) else {
            return false;
        };
        let Some(slot_bytes) = cap.checked_sub(1).map(|s| u64::from(s) * 512) else {
            return false;
        };
        total <= slot_bytes
    }

    fn validate_incoming_head(m: &impl FogonaSlotMedium, data: &[u8], cap: u32) -> Result<(), Error> {
        if !Self::check_v4_sector0(&data[..512], cap) {
            return Err(Error::Metadata(slot::Error::Magic));
        }
        if data.len() >= 9 * 512 {
            let s0: &Sector = data[..512].try_into().unwrap();
            let s8: &Sector = data[8 * 512..9 * 512].try_into().unwrap();
            m.validate_head(s0, s8).map_err(|_| Error::Metadata(slot::Error::Magic))
        } else {
            Ok(())
        }
    }
    pub fn write_bytes(&mut self, m: &mut impl FogonaSlotMedium, first: u32, data: &[u8]) -> Result<(), Error> {
        let (_, cap) = self.slot.ok_or(Error::Unavailable)?;
        if data.is_empty() || data.len() % 512 != 0 {
            return Err(Error::Bounds);
        }
        let count = (data.len() / 512) as u32;
        if first.checked_add(count).map_or(true, |end| end > cap) {
            return Err(Error::Bounds);
        }
        let last = cap - 1;
        self.sha = Sha256::new();
        self.hashed = 0;
        if first == last && count == 1 {
            let mut s = [0u8; 512];
            s.copy_from_slice(data);
            self.pending = Some(s);
            return Ok(());
        }
        if first + count > last {
            return Err(Error::Bounds);
        }
        if !self.guarded {
            if !self.proven(m)? {
                return Err(Error::Trial);
            }
            if first != 0 {
                return Err(Error::Order);
            }
            Self::validate_incoming_head(m, data, cap)?;
            m.guard_target_unbootable().map_err(|_| Error::Io)?;
            self.guarded = true;
        } else if first == 0 {
            Self::validate_incoming_head(m, data, cap)?;
        }
        m.write_target_run(first, data).map_err(|_| Error::Io)
    }
    pub fn read_bytes(&self, m: &mut impl FogonaSlotMedium, first: u32, out: &mut [u8]) -> Result<(), Error> {
        let (_, cap) = self.slot.ok_or(Error::Unavailable)?;
        if out.is_empty() || out.len() % 512 != 0 {
            return Err(Error::Bounds);
        }
        let count = (out.len() / 512) as u32;
        if first.checked_add(count).map_or(true, |end| end > cap) {
            return Err(Error::Bounds);
        }
        m.read_target_run(first, out).map_err(|_| Error::Io)
    }
    pub fn hash(&mut self, m: &mut impl FogonaSlotMedium, first: u32, count: u32) -> Result<u32, Error> {
        let cap = self.capacity();
        if first != self.hashed {
            return Err(Error::Order);
        }
        if count == 0 || count > HASH_STEP || cap < 16 || first.saturating_add(count) > cap - 1 {
            return Err(Error::Bounds);
        }
        m.flush_target().map_err(|_| Error::Io)?;
        let mut buf = [0u8; 32 * 512];
        let mut done = 0u32;
        while done < count {
            let n = (count - done).min(32);
            let bytes = n as usize * 512;
            if m.read_target_run(first + done, &mut buf[..bytes]).is_err() {
                self.sha = Sha256::new();
                self.hashed = 0;
                return Err(Error::Io);
            }
            self.sha.update(&buf[..bytes]);
            done += n;
        }
        self.hashed += count;
        Ok(self.hashed)
    }
    pub fn manifest(&self, m: &mut impl FogonaSlotMedium) -> Result<Sector, Error> {
        let (_, cap) = self.slot.ok_or(Error::Unavailable)?;
        if let Some(p) = self.pending {
            return Ok(p);
        }
        let mut out = [0u8; 512];
        m.read_target_run(cap - 1, &mut out).map_err(|_| Error::Io)?;
        Ok(out)
    }
    pub fn digest(&self, sectors: u32) -> Result<[u8; 32], Error> {
        if sectors == 0 || self.hashed != sectors {
            return Err(Error::Digest);
        }
        Ok(self.sha.clone().finish())
    }
    pub fn switch(&mut self, m: &mut impl FogonaSlotMedium, sectors: u32, expect: &[u8; 32]) -> Result<(), Error> {
        let (_, cap) = self.slot.ok_or(Error::Unavailable)?;
        if &self.digest(sectors)? != expect {
            return Err(Error::Digest);
        }
        if !self.proven(m)? {
            return Err(Error::Trial);
        }
        if !self.guarded {
            m.guard_target_unbootable().map_err(|_| Error::Io)?;
            self.guarded = true;
        }
        if let Some(p) = self.pending {
            m.write_target_run(cap - 1, &p).map_err(|_| Error::Io)?;
        }
        m.flush_target().map_err(|_| Error::Io)?;
        m.switch_to_target().map_err(|_| Error::Io)?;
        self.guarded = false;
        self.pending = None;
        self.sha = Sha256::new();
        self.hashed = 0;
        Ok(())
    }
}
