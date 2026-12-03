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
    /// Sectors the runs read and wrote, and the counter ticks they took.
    moved: [u32; 2],
    spent: [u64; 2],
}

fn counter() -> u64 {
    // Cortex-A73 Erratum 858921 (SM6225 BIG core 2).
    let (a, b): (u64, u64);
    unsafe {
        core::arch::asm!(
            "mrs {a}, cntvct_el0",
            "mrs {b}, cntvct_el0",
            a = out(reg) a,
            b = out(reg) b,
            options(nostack, preserves_flags)
        )
    };
    if ((a ^ b) >> 32) & 1 != 0 { a } else { b }
}

impl Disk {
    pub fn open_checked() -> Result<Self, &'static [u8]> {
        let mut host = ufs::Host::open()?;
        let capacity = host.capacity();
        let map = layout::find_daily(|s| host.sector(s), capacity)?;
        Ok(Self {
            sectors: APP_FIRST,
            host,
            map,
            data: extent::NOWHERE,
            moved: [0; 2],
            spent: [0; 2],
        })
    }
    /// Bytes 0-7: the UFS link and one read's cost (ufs.rs `link`, shown in
    /// the runtime's EXT_CSD fields); 14: the runs move by DMA (1); 15: XTS
    /// uses the AES instructions (1) or the bitsliced code (0).
    pub fn card_info(&self) -> [u8; 16] {
        let mut c = [0u8; 16];
        c[..8].copy_from_slice(&self.host.link());
        c[14] = 1;
        c[15] = self.cpu_has_aes() as u8;
        c
    }
    /// What the runs moved and how long they took, as DISK_INFO's second
    /// 16 bytes (as the eMMC driver reports them): read sectors, read ms,
    /// written sectors, write ms.
    pub fn rate(&self) -> [u8; 16] {
        let ms = |t: u64| (t / 19_200) as u32; // CNTVCT runs at 19.2 MHz
        let mut b = [0u8; 16];
        for (k, v) in [self.moved[0], ms(self.spent[0]), self.moved[1], ms(self.spent[1])].into_iter().enumerate() {
            b[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        b
    }
    /// Whether the CPU has the AES instructions: the loader leaves "ISAR"
    /// and ID_AA64ISAR0_EL1's low word (which EL0 cannot read) at +0x200 of
    /// the root key page Storage maps read-only.
    pub fn cpu_has_aes(&self) -> bool {
        let w = |k: usize| unsafe { core::ptr::read_volatile((0x0b004200 + 4 * k) as *const u32) };
        w(0) == 0x52415349 && (w(1) >> 4) & 0xf >= 1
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
        self.map.data_offset() - APP_FIRST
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
        if let Some((first, count)) = self.map.userdata() {
            return extent::Place { first, count, raw: true };
        }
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
        self.read_at(self.map.data_offset() + index)
    }
    pub fn data_write(&mut self, index: usize, data: &mut Sector) -> Result<(), ()> {
        if index >= self.data_sectors() {
            return Err(());
        }
        self.write_at(self.map.data_offset() + index, data)
    }
    // Validate the entire run before translating or writing its first sector.
    fn run_start(first: usize, count: usize, index: usize, bytes: usize) -> Result<usize, ()> {
        if bytes % 512 != 0 || index.checked_add(bytes / 512).ok_or(())? > count {
            return Err(());
        }
        first.checked_add(index).ok_or(())
    }
    /// From `index`, how many sectors (a multiple of 8, at most `left`
    /// and RUN_BLOCKS blocks) map to whole, consecutive 4 KiB blocks of the
    /// LUN; 0 if the first is not the start of a block.
    fn whole_blocks(&self, index: usize, left: usize) -> usize {
        let Some(first) = self.map.address(index) else { return 0 };
        if first % 8 != 0 {
            return 0;
        }
        let mut n = 0;
        while n + 8 <= left && n < ufs::RUN_BLOCKS * 8 {
            // Every sector of the block where it must be: the extents are
            // in sectors, so a block can straddle two of them.
            if (n..n + 8).any(|k| self.map.address(index + k) != Some(first + k as u64)) {
                break;
            }
            n += 8;
        }
        n
    }
    /// A run: whole blocks in one command each (up to 64 KiB), the sectors
    /// around them one at a time.
    fn read_run(&mut self, start: usize, buf: &mut [u8]) -> Result<(), ()> {
        let began = counter();
        let mut done = 0;
        let total = buf.len() / 512;
        while done < total {
            let n = self.whole_blocks(start + done, total - done);
            if n == 0 {
                buf[done * 512..done * 512 + 512].copy_from_slice(&self.read_at(start + done)?);
                done += 1;
                continue;
            }
            let lba = (self.map.address(start + done).ok_or(())? / 8) as u32;
            self.host.read_blocks(lba, &mut buf[done * 512..(done + n) * 512])?;
            done += n;
        }
        self.moved[0] = self.moved[0].wrapping_add(total as u32);
        self.spent[0] += counter().wrapping_sub(began);
        Ok(())
    }
    fn write_run(&mut self, start: usize, buf: &[u8]) -> Result<(), ()> {
        let began = counter();
        let mut done = 0;
        let total = buf.len() / 512;
        while done < total {
            let n = self.whole_blocks(start + done, total - done);
            if n == 0 {
                self.write_at(start + done, buf[done * 512..done * 512 + 512].try_into().map_err(|_| ())?)?;
                done += 1;
                continue;
            }
            let lba = (self.map.address(start + done).ok_or(())? / 8) as u32;
            self.host.write_blocks(lba, &buf[done * 512..(done + n) * 512])?;
            done += n;
        }
        self.moved[1] = self.moved[1].wrapping_add(total as u32);
        self.spent[1] += counter().wrapping_sub(began);
        Ok(())
    }
    pub fn data_read_run(&mut self, index: usize, buf: &mut [u8]) -> Result<(), ()> {
        let start = Self::run_start(self.map.data_offset(), self.data_sectors(), index, buf.len())?;
        self.read_run(start, buf)
    }
    pub fn data_write_run(&mut self, index: usize, buf: &[u8]) -> Result<(), ()> {
        let start = Self::run_start(self.map.data_offset(), self.data_sectors(), index, buf.len())?;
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
        // RETUS places boot_b on LUN 5 and boot_a on LUN 3. mark checks
        // the active flag and installed image stamp before changing either GPT.
        for lun in [5, 3] {
            if let Ok(changed) = self.host.on_boot_lun(lun, |host| {
                slot_health::mark(host, host.capacity(), stamp)
            }) {
                return Ok(changed);
            }
        }
        Err(())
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
    #[cfg(fogona_fp_rpmb)]
    pub fn rpmb_init(&mut self) -> Result<(u32, u32), ()> {
        self.host.rpmb_init()
    }
    #[cfg(fogona_fp_rpmb)]
    pub fn rpmb_read(&mut self, blk_cnt: usize, req: &[u8], rsp: &mut [u8]) -> Result<usize, ()> {
        self.host.rpmb_read(blk_cnt, req, rsp)
    }
    #[cfg(fogona_fp_rpmb)]
    pub fn rpmb_write(
        &mut self,
        blk_cnt: usize,
        frames_per_op: usize,
        req: &[u8],
        rsp: &mut [u8; 512],
    ) -> Result<usize, ()> {
        self.host.rpmb_write(blk_cnt, frames_per_op, req, rsp)
    }
}
