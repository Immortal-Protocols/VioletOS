//! Storage on the dedicated violetdata logical partition. The GPT and Android
//! LP metadata determine every accessible sector anew on each boot.
use crate::journal::Sector;
#[path = "../../services/storage/extent.rs"]
pub mod extent;
#[path = "storage_layout.rs"]
mod layout;
#[path = "ufs.rs"]
mod ufs;
#[path = "slot_health.rs"]
mod slot_health;

impl slot_health::Media for ufs::Host {
    fn get(&mut self, s: u64) -> Result<Sector, ()> { self.sector(s) }
    fn save(&mut self, s: u64, b: &Sector) -> Result<(), ()> { self.save_verified(s, b) }
}

use layout::{APP_FIRST, DATA_FIRST};

pub struct Disk {
    pub sectors: usize,
    host: ufs::Host,
    map: layout::Allocation,
    data: extent::Place,
}

impl Disk {
    pub fn open_checked() -> Result<Self, &'static [u8]> {
        let mut host = ufs::Host::open()?;
        let capacity = host.capacity();
        let map = layout::find(|s| host.sector(s), capacity)?;
        Ok(Self {
            sectors: APP_FIRST,
            host,
            map,
            data: extent::NOWHERE,
        })
    }
    // The card-info ABI reports eMMC EXT_CSD fields. This handset uses UFS.
    pub fn card_info(&self) -> [u8; 16] {
        [0; 16]
    }
    // The transfer-rate fields in DISK_INFO are collected by the eMMC driver.
    pub fn rate(&self) -> [u8; 16] {
        [0; 16]
    }
    fn read_at(&mut self, index: usize) -> Result<Sector, ()> {
        self.host.sector(self.map.address(index).ok_or(())?)
    }
    fn write_at(&mut self, index: usize, data: &Sector) -> Result<(), ()> {
        self.host
            .put_sector(self.map.address(index).ok_or(())?, data)
    }
    pub fn read(&mut self, index: usize) -> Result<Sector, ()> {
        if index >= self.sectors {
            return Err(());
        }
        self.read_at(index)
    }
    pub fn write(&mut self, index: usize, bytes: &mut Sector) -> Result<(), ()> {
        if index >= self.sectors {
            return Err(());
        }
        self.write_at(index, bytes)
    }
    pub fn commit(&mut self, index: usize, bytes: &mut Sector) -> Result<(), ()> {
        self.write(index, bytes)?;
        self.flush()
    }
    pub fn flush(&mut self) -> Result<(), ()> {
        self.host.flush()
    }
    pub fn app_sectors(&self) -> usize {
        DATA_FIRST - APP_FIRST
    }
    pub fn app_read(&mut self, index: usize) -> Result<Sector, ()> {
        if index >= self.app_sectors() {
            return Err(());
        }
        self.read_at(APP_FIRST + index)
    }
    pub fn app_write(&mut self, index: usize, data: &mut Sector) -> Result<(), ()> {
        if index >= self.app_sectors() {
            return Err(());
        }
        self.write_at(APP_FIRST + index, data)
    }
    pub fn data_offer(&self) -> extent::Place {
        extent::Place {
            first: DATA_FIRST as u32,
            count: layout::SECTORS as u32 - DATA_FIRST as u32,
            raw: false,
        }
    }
    pub fn use_data(&mut self, p: extent::Place) {
        self.data = if p == self.data_offer() {
            p
        } else {
            extent::NOWHERE
        };
    }
    pub fn data_sectors(&self) -> usize {
        self.data.count as usize
    }
    pub fn data_read(&mut self, index: usize) -> Result<Sector, ()> {
        if index >= self.data_sectors() {
            return Err(());
        }
        self.read_at(self.data.first as usize + index)
    }
    pub fn data_write(&mut self, index: usize, data: &mut Sector) -> Result<(), ()> {
        if index >= self.data_sectors() {
            return Err(());
        }
        self.write_at(self.data.first as usize + index, data)
    }
    // Validate the entire run before translating or writing its first sector.
    fn run_start(first: usize, count: usize, index: usize, bytes: usize) -> Result<usize, ()> {
        if bytes % 512 != 0 || index.checked_add(bytes / 512).ok_or(())? > count {
            return Err(());
        }
        first.checked_add(index).ok_or(())
    }
    fn read_run(&mut self, start: usize, buf: &mut [u8]) -> Result<(), ()> {
        for (offset, sector) in buf.chunks_exact_mut(512).enumerate() {
            sector.copy_from_slice(&self.read_at(start + offset)?);
        }
        Ok(())
    }
    fn write_run(&mut self, start: usize, buf: &[u8]) -> Result<(), ()> {
        for (offset, sector) in buf.chunks_exact(512).enumerate() {
            self.write_at(start + offset, sector.try_into().map_err(|_| ())?)?;
        }
        Ok(())
    }
    pub fn data_read_run(&mut self, index: usize, buf: &mut [u8]) -> Result<(), ()> {
        let start = Self::run_start(self.data.first as usize, self.data_sectors(), index, buf.len())?;
        self.read_run(start, buf)
    }
    pub fn data_write_run(&mut self, index: usize, buf: &[u8]) -> Result<(), ()> {
        let start = Self::run_start(self.data.first as usize, self.data_sectors(), index, buf.len())?;
        self.write_run(start, buf)
    }
    pub fn app_read_run(&mut self, index: usize, buf: &mut [u8]) -> Result<(), ()> {
        let start = Self::run_start(APP_FIRST, self.app_sectors(), index, buf.len())?;
        self.read_run(start, buf)
    }
    pub fn app_write_run(&mut self, index: usize, buf: &[u8]) -> Result<(), ()> {
        let start = Self::run_start(APP_FIRST, self.app_sectors(), index, buf.len())?;
        self.write_run(start, buf)
    }
    pub fn adopt_userdata(&mut self) -> &'static [u8] {
        b"NO USERDATA"
    }
    pub fn mark_healthy_b(&mut self) -> Result<bool, ()> {
        let stamp = unsafe { &*(0x0b004080 as *const [u8;40]) };
        self.host.on_boot_lun(|host| slot_health::mark(host, host.capacity(), stamp))
    }
    pub fn slot_geometry(&self) -> Option<(u32, [u32; 2], u32)> {
        None
    }
    pub fn slot_read(&mut self, _: u32) -> Result<Sector, ()> {
        Err(())
    }
    pub fn slot_write(&mut self, _: u32, _: &mut Sector) -> Result<(), ()> {
        Err(())
    }
}
