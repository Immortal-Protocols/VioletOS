//! Stands in for the Storage service's disk driver (block.rs, or emmc.rs on
//! the handset) with the same calls, over the test disk.
use crate::blockdev::BlockDev;
use crate::journal::Sector;
use crate::testdisk::TestDisk;
pub(crate) use crate::extent;
use extent::Place;

pub struct Disk {
    dev: TestDisk,
    pub sectors: usize,
    /// What the driver offers for the data volume this boot: block.rs's
    /// (extent.rs `qemu`) unless a test plays the handset's userdata.
    pub offer: Place,
    data: Place,
    /// Sectors read so far.
    pub reads: usize,
    /// The length in sectors of each run asked of the driver (`*_run`).
    pub runs: Vec<usize>,
}
impl Disk {
    pub fn new(dev: TestDisk) -> Self {
        let sectors = dev.sectors() as usize;
        let (first, count) = extent::qemu(sectors);
        Disk { dev, sectors, offer: Place { first: first as u32, count: count as u32, raw: false }, data: extent::NOWHERE, reads: 0, runs: Vec::new() }
    }
    /// The eMMC's EXT_CSD facts (emmc.rs); none on a test disk.
    pub fn card_info(&self) -> [u8; 16] {
        [0; 16]
    }
    pub fn read(&mut self, index: usize) -> Result<Sector, ()> {
        let mut s = [0; 512];
        self.reads += 1;
        self.dev.read(index as u64, &mut s)?;
        Ok(s)
    }
    pub fn write(&mut self, index: usize, bytes: &mut Sector) -> Result<(), ()> {
        self.dev.write(index as u64, bytes)
    }
    pub fn flush(&mut self) -> Result<(), ()> {
        self.dev.flush()
    }
    pub fn commit(&mut self, index: usize, bytes: &mut Sector) -> Result<(), ()> {
        self.write(index, bytes)?;
        self.flush()
    }
    // The data extent, as block.rs has it.
    pub fn data_offer(&self) -> Place {
        self.offer
    }
    pub fn use_data(&mut self, p: Place) {
        self.data = p;
    }
    pub fn data_sectors(&self) -> usize {
        self.data.count as usize
    }
    pub fn data_read(&mut self, index: usize) -> Result<Sector, ()> {
        if index >= self.data_sectors() {
            return Err(());
        }
        self.read(self.data.first as usize + index)
    }
    pub fn data_write(&mut self, index: usize, bytes: &mut Sector) -> Result<(), ()> {
        if index >= self.data_sectors() {
            return Err(());
        }
        self.write(self.data.first as usize + index, bytes)
    }
    // The installed apps' extent, as block.rs has it.
    pub fn app_sectors(&self) -> usize {
        self.sectors.saturating_sub(extent::QEMU_APPS).min(extent::QEMU_APP_SECTORS)
    }
    pub fn app_read(&mut self, index: usize) -> Result<Sector, ()> {
        if index >= self.app_sectors() {
            return Err(());
        }
        self.read(extent::QEMU_APPS + index)
    }
    pub fn app_write(&mut self, index: usize, bytes: &mut Sector) -> Result<(), ()> {
        if index >= self.app_sectors() {
            return Err(());
        }
        self.write(extent::QEMU_APPS + index, bytes)
    }    /// `buf.len() / 512` sectors of the data extent from `index` (counted in `runs`, for the tests of batching).
    #[allow(dead_code)]
    pub fn data_read_run(&mut self, index: usize, buf: &mut [u8]) -> Result<(), ()> {
        if buf.len() % 512 != 0 { return Err(()); }
        self.runs.push(buf.len() / 512);
        for (k, s) in buf.chunks_exact_mut(512).enumerate() {
            s.copy_from_slice(&self.data_read(index + k)?);
        }
        Ok(())
    }
    #[allow(dead_code)]
    pub fn data_write_run(&mut self, index: usize, buf: &[u8]) -> Result<(), ()> {
        if buf.len() % 512 != 0 { return Err(()); }
        self.runs.push(buf.len() / 512);
        for (k, s) in buf.chunks_exact(512).enumerate() {
            self.data_write(index + k, &mut s.try_into().unwrap())?;
        }
        Ok(())
    }
    #[allow(dead_code)]
    pub fn app_read_run(&mut self, index: usize, buf: &mut [u8]) -> Result<(), ()> {
        if buf.len() % 512 != 0 { return Err(()); }
        self.runs.push(buf.len() / 512);
        for (k, s) in buf.chunks_exact_mut(512).enumerate() {
            s.copy_from_slice(&self.app_read(index + k)?);
        }
        Ok(())
    }
    #[allow(dead_code)]
    pub fn app_write_run(&mut self, index: usize, buf: &[u8]) -> Result<(), ()> {
        if buf.len() % 512 != 0 { return Err(()); }
        self.runs.push(buf.len() / 512);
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
