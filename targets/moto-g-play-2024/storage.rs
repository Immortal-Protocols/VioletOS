//! Storage on the dedicated violetdata logical partition. The GPT and Android
//! LP metadata determine every accessible sector anew on each boot.
use crate::journal::Sector;
#[path = "../../services/storage/extent.rs"]
pub mod extent;
#[path = "storage_layout.rs"]
mod layout;
#[path = "ufs.rs"]
mod ufs;

const APP_FIRST: usize = 2048; // first MiB for checkpoints and private files
const DATA_FIRST: usize = APP_FIRST + 128 * 2048; // installed apps get 128 MiB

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
    pub fn adopt_userdata(&mut self) -> &'static [u8] {
        b"NO USERDATA"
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
