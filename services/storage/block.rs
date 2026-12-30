//! Modern virtio-mmio, queue zero, one outstanding request, eight slots.
//! Bootstrap maps one dedicated uncached DMA page and the device into this task.
//! Layout within the page: descriptors at 0, available at 128, used at 160,
//! request header at 256, status at 272 and up to RUN sectors at 512.
use crate::journal::Sector;
use core::ptr::{read_volatile, write_volatile};
#[allow(dead_code)]
#[path = "extent.rs"]
pub mod extent;
#[cfg(package_volume)]
const MMIO: usize = 0x0a003000;
#[cfg(not(package_volume))]
const MMIO: usize = 0x0a000000;
#[cfg(package_volume)]
const DMA: usize = 0x0b003000;
#[cfg(not(package_volume))]
const DMA: usize = 0x0b000000;
#[cfg(package_volume)]
const PHYS: u32 = 0x49203000;
#[cfg(not(package_volume))]
const PHYS: u32 = 0x49200000;
/// The sectors one request carries: what is left of the DMA page.
const RUN: usize = (4096 - 512) / 512;
fn reg(offset: usize) -> u32 {
    unsafe { read_volatile((MMIO + offset) as *const u32) }
}
fn set(offset: usize, v: u32) {
    unsafe { write_volatile((MMIO + offset) as *mut u32, v) }
}
fn fence() {
    unsafe { core::arch::asm!("dmb sy", options(nostack, preserves_flags)) }
}
extern "C" {
    fn ticks() -> u32;
    static ticks_per_ms: u32;
}

pub struct Disk {
    index: u16,
    retired: bool,
    pub sectors: usize,
    /// The data volume's extent once Storage has placed it (`use_data`).
    data: extent::Place,
}
impl Disk {
    /// The eMMC's EXT_CSD facts (targets/moto-g-pure/emmc.rs); none here.
    #[allow(dead_code)]
    pub fn card_info(&self) -> [u8; 16] {
        [0; 16]
    }
    #[cfg(not(package_volume))]
    pub fn open_checked() -> Result<Self, &'static [u8]> {
        Self::open().ok_or(b"")
    }
    pub fn open() -> Option<Self> {
        if reg(0) != 0x74726976 || reg(4) != 2 || reg(8) != 2 {
            return None;
        }
        set(0x70, 0);
        if reg(0x70) != 0 {
            return None;
        }
        set(0x70, 1);
        set(0x70, 3);
        // Require VERSION_1, FLUSH and a writable device.
        set(0x14, 1);
        if reg(0x10) & 1 == 0 {
            return None;
        }
        set(0x14, 0);
        let features = reg(0x10);
        if features & (1 << 9) == 0 || features & (1 << 5) != 0 {
            return None;
        }
        set(0x24, 1);
        set(0x20, 1);
        set(0x24, 0);
        set(0x20, 1 << 9);
        set(0x70, 11);
        if reg(0x70) & 8 == 0 || (reg(0x104) == 0 && reg(0x100) < 2) {
            return None;
        }
        set(0x30, 0);
        if reg(0x34) < 8 || reg(0x44) != 0 {
            return None;
        }
        // At boot the queue is idle, so the service owns the full DMA page.
        unsafe {
            core::ptr::write_bytes(DMA as *mut u8, 0, 4096);
        }
        set(0x38, 8);
        for (register, offset) in [(0x80, 0), (0x90, 128), (0xa0, 160)] {
            set(register, PHYS + offset);
            set(register + 4, 0);
        }
        fence();
        set(0x44, 1);
        set(0x70, 15);
        Some(Self {
            index: 0,
            retired: false,
            data: extent::NOWHERE,
            sectors: if reg(0x104) != 0 {
                usize::MAX
            } else {
                reg(0x100) as usize
            },
        })
    }
    fn descriptor(slot: usize, offset: u32, len: u32, flags: u16, next: u16) {
        let p = (DMA + 16 * slot) as *mut u32;
        unsafe {
            write_volatile(p, PHYS + offset);
            write_volatile(p.add(1), 0);
            write_volatile(p.add(2), len);
            write_volatile(p.add(3), u32::from(flags) | (u32::from(next) << 16));
        }
    }
    /// `data`: 1 to RUN whole sectors from `sector` on.
    fn request(&mut self, kind: u32, sector: usize, data: &mut [u8]) -> Result<(), ()> {
        let bytes = data.len();
        // Bound the queue to the app journals.
        if self.retired || bytes == 0 || bytes % 512 != 0 || bytes > RUN * 512
            || sector >= self.sectors || bytes / 512 > self.sectors - sector {
            return Err(());
        }
        let flush = kind == 4;
        unsafe {
            let header = (DMA + 256) as *mut u32;
            write_volatile(header, kind);
            write_volatile(header.add(1), 0);
            write_volatile(header.add(2), sector as u32);
            write_volatile(header.add(3), 0);
            write_volatile((DMA + 272) as *mut u8, 0xff);
            if kind == 1 {
                core::ptr::copy_nonoverlapping(data.as_ptr(), (DMA + 512) as *mut u8, bytes);
            }
        }
        Self::descriptor(0, 256, 16, 1, if flush { 2 } else { 1 });
        Self::descriptor(1, 512, bytes as u32, if kind == 0 { 3 } else { 1 }, 2);
        Self::descriptor(2, 272, 1, 2, 0);
        let slot = usize::from(self.index % 8);
        unsafe {
            write_volatile((DMA + 132 + slot * 2) as *mut u16, 0);
        }
        fence();
        self.index = self.index.wrapping_add(1);
        unsafe {
            write_volatile((DMA + 130) as *mut u16, self.index);
        }
        fence();
        set(0x50, 0);
        let start = unsafe { ticks() };
        while unsafe { read_volatile((DMA + 162) as *const u16) } != self.index {
            if unsafe { ticks() }.wrapping_sub(start) > unsafe { ticks_per_ms } * 500 {
                self.retired = true;
                return Err(());
            }
        }
        fence();
        if unsafe { read_volatile((DMA + 164 + slot * 8) as *const u32) } != 0
            || unsafe { read_volatile((DMA + 272) as *const u8) } != 0
        {
            return Err(());
        }
        if kind == 0 {
            unsafe {
                core::ptr::copy_nonoverlapping((DMA + 512) as *const u8, data.as_mut_ptr(), bytes);
            }
        }
        set(0x64, reg(0x60));
        Ok(())
    }
    pub fn read(&mut self, index: usize) -> Result<Sector, ()> {
        let mut bytes = [0; 512];
        self.request(0, index, &mut bytes)?;
        Ok(bytes)
    }
    /// Whole sectors from `first` on, RUN to a request, once all of them are
    /// inside an extent of `count` sectors at `base`. (Writes stay a sector a
    /// request, so a power cut tears no more than one.)
    fn read_run(&mut self, base: usize, count: usize, first: usize, buf: &mut [u8]) -> Result<(), ()> {
        if buf.len() % 512 != 0 || first.checked_add(buf.len() / 512).map_or(true, |end| end > count) {
            return Err(());
        }
        for (k, run) in buf.chunks_mut(RUN * 512).enumerate() {
            self.request(0, base + first + k * RUN, run)?;
        }
        Ok(())
    }
    pub fn write(&mut self, index: usize, bytes: &mut Sector) -> Result<(), ()> {
        self.request(1, index, bytes)
    }
    pub fn flush(&mut self) -> Result<(), ()> {
        self.request(4, 0, &mut [0; 512])
    }
    pub fn commit(&mut self, index: usize, bytes: &mut Sector) -> Result<(), ()> {
        self.request(1, index, bytes)?;
        self.request(4, 0, bytes)
    }
    /// The emulator has no Android userdata partition to claim.
    #[allow(dead_code)]
    pub fn adopt_userdata(&mut self) -> &'static [u8] {
        b"NO USERDATA"
    }
    /// The installed apps' extent (extent.rs `qemu_apps`): sectors 4096
    /// onward of a disk large enough (tools/run.py makes it 16 MiB), up to
    /// 12 MiB; on a gibibyte disk, 512 MiB past the boot slots.
    #[allow(dead_code)]
    pub fn app_sectors(&self) -> usize {
        extent::qemu_apps(self.sectors).1
    }
    #[allow(dead_code)]
    pub fn app_read(&mut self, index: usize) -> Result<Sector, ()> {
        if index >= self.app_sectors() {
            return Err(());
        }
        self.read(extent::qemu_apps(self.sectors).0 + index)
    }
    #[allow(dead_code)]
    pub fn app_write(&mut self, index: usize, bytes: &mut Sector) -> Result<(), ()> {
        if index >= self.app_sectors() {
            return Err(());
        }
        self.write(extent::qemu_apps(self.sectors).0 + index, bytes)
    }
    /// Where extent.rs would put a data volume on this disk.
    #[allow(dead_code)]
    pub fn data_offer(&self) -> extent::Place {
        let (first, count) = extent::qemu(self.sectors);
        extent::Place { first: first as u32, count: count as u32, raw: false }
    }
    /// Serve the data volume from `p` (services/storage/mount.rs decides).
    #[allow(dead_code)]
    pub fn use_data(&mut self, p: extent::Place) {
        self.data = p;
    }
    /// The data volume's extent (volume.rs holds VioletFS in it), and
    /// nothing outside it: none until it is placed.
    #[allow(dead_code)]
    pub fn data_sectors(&self) -> usize {
        self.data.count as usize
    }
    #[allow(dead_code)]
    pub fn data_read(&mut self, index: usize) -> Result<Sector, ()> {
        if index >= self.data_sectors() {
            return Err(());
        }
        self.read(self.data.first as usize + index)
    }
    #[allow(dead_code)]
    pub fn data_write(&mut self, index: usize, bytes: &mut Sector) -> Result<(), ()> {
        if index >= self.data_sectors() {
            return Err(());
        }
        self.write(self.data.first as usize + index, bytes)
    }
    /// `buf.len() / 512` sectors of the data extent from `index`.
    #[allow(dead_code)]
    pub fn data_read_run(&mut self, index: usize, buf: &mut [u8]) -> Result<(), ()> {
        self.read_run(self.data.first as usize, self.data_sectors(), index, buf)
    }
    #[allow(dead_code)]
    pub fn data_write_run(&mut self, index: usize, buf: &[u8]) -> Result<(), ()> {
        if buf.len() % 512 != 0 { return Err(()); }
        for (k, s) in buf.chunks_exact(512).enumerate() {
            self.data_write(index + k, &mut s.try_into().unwrap())?;
        }
        Ok(())
    }
    #[allow(dead_code)]
    pub fn app_read_run(&mut self, index: usize, buf: &mut [u8]) -> Result<(), ()> {
        self.read_run(extent::qemu_apps(self.sectors).0, self.app_sectors(), index, buf)
    }
    #[allow(dead_code)]
    pub fn app_write_run(&mut self, index: usize, buf: &[u8]) -> Result<(), ()> {
        if buf.len() % 512 != 0 { return Err(()); }
        for (k, s) in buf.chunks_exact(512).enumerate() {
            self.app_write(index + k, &mut s.try_into().unwrap())?;
        }
        Ok(())
    }
    /// What the eMMC driver's runs moved (emmc.rs `rate`); none here.
    #[allow(dead_code)]
    pub fn rate(&self) -> [u8; 16] {
        [0; 16]
    }
}
/// Full-system updates (services/storage/slotwrite.rs, tools/ota_boot.py):
/// on a data disk large enough (make test-ota makes one), misc at 16 MiB
/// with bootloader_control in its fifth sector, then two 64 MiB boot slots.
/// A smaller disk has no slots and updates are unavailable.
#[allow(dead_code)]
const OTA_MISC: usize = extent::QEMU_OTA_MISC;
#[allow(dead_code)]
const OTA_SLOT: [usize; 2] = [34816, 34816 + 131072];
#[allow(dead_code)]
const OTA_SLOT_SECTORS: usize = 131072;
impl Disk {
    /// (bootloader_control sector, first sector of slot A and B, sectors per slot).
    #[allow(dead_code)]
    pub fn slot_geometry(&self) -> Option<(u32, [u32; 2], u32)> {
        if self.sectors < OTA_SLOT[1] + OTA_SLOT_SECTORS {
            return None;
        }
        Some(((OTA_MISC + 4) as u32, [OTA_SLOT[0] as u32, OTA_SLOT[1] as u32], OTA_SLOT_SECTORS as u32))
    }
    /// Only the metadata sector and the two slots, never the volume or apps.
    #[allow(dead_code)]
    fn slot_sector(&self, lba: u32) -> Result<usize, ()> {
        let lba = lba as usize;
        match self.slot_geometry() {
            Some(_) if lba == OTA_MISC + 4 || (OTA_SLOT[0]..OTA_SLOT[1] + OTA_SLOT_SECTORS).contains(&lba) => Ok(lba),
            _ => Err(()),
        }
    }
    #[allow(dead_code)]
    pub fn slot_read(&mut self, lba: u32) -> Result<Sector, ()> {
        let at = self.slot_sector(lba)?;
        self.read(at)
    }
    #[allow(dead_code)]
    pub fn slot_write(&mut self, lba: u32, bytes: &mut Sector) -> Result<(), ()> {
        let at = self.slot_sector(lba)?;
        self.write(at, bytes)
    }
}
