//! One synchronous UFSHCI 3.0 transfer slot. Firmware leaves the link active.
//! Only Storage maps the controller and its uncached DMA pages: the
//! descriptors, one 4 KiB block for single sectors (kept as a one-block
//! cache), and 64 KiB for runs of whole blocks (`read_blocks`,
//! `write_blocks`: one READ(10)/WRITE(10) of up to RUN_BLOCKS blocks).
use crate::journal::Sector;
use core::ptr::{read_volatile, write_volatile};

#[cfg(not(fogona_backup))]
const HCI: usize = 0x0a004000;
#[cfg(fogona_backup)]
const HCI: usize = 0x04804000;
#[cfg(not(fogona_backup))]
const DMA: usize = 0x0a008000;
#[cfg(fogona_backup)]
const DMA: usize = DMA_PA as usize;
const DMA_PA: u32 = 0xc5008000;
const BLOCK: usize = 4096;
const UCD: usize = DMA + 1024;
const RESPONSE: usize = UCD + 512;
const PRDT: usize = UCD + 1024;
const BUF: usize = DMA + BLOCK;
/// The run buffer: 64 KiB at RUN_PA (fogona_supervisor.h), uncached.
#[cfg(not(fogona_backup))]
const RUN: usize = 0x0a010000;
#[cfg(fogona_backup)]
const RUN: usize = RUN_PA as usize;
const RUN_PA: u32 = 0xc5100000;
pub const RUN_BLOCKS: usize = 16;

fn read(address: usize) -> u32 {
    unsafe { read_volatile(address as *const u32) }
}
fn write(address: usize, value: u32) {
    unsafe { write_volatile(address as *mut u32, value) }
}
fn barrier() {
    unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) }
}
fn counter() -> u64 {
    // Cortex-A73 Erratum 858921 (SM6225 BIG core 2): dual-read guard against
    // ±2^32 tick glitch on 32-bit rollover (every 223.7s at 19.2 MHz).
    let (a, b): (u64, u64);
    unsafe {
        core::arch::asm!(
            "mrs {a}, cntvct_el0",
            "mrs {b}, cntvct_el0",
            a = out(reg) a,
            b = out(reg) b,
            options(nostack, preserves_flags)
        )
    }
    if ((a ^ b) >> 32) & 1 != 0 { a } else { b }
}

pub struct Host {
    lun: u8,
    usable: bool,
    cached: Option<u32>,
    capacity: u32,
}

impl Host {
    pub fn open() -> Result<Self, &'static [u8]> {
        if read(HCI + 8) != 0x300
            || read(HCI + 0x34) & 1 == 0
            || read(HCI + 0x30) & 3 != 3
            || read(HCI + 0x58) != 0
        {
            return Err(b"UFS HOST STATE");
        }
        write(HCI + 0x60, 0);
        barrier();
        if read(HCI + 0x60) & 1 != 0 {
            return Err(b"UFS BUSY");
        }
        write(HCI + 0x50, DMA_PA);
        write(HCI + 0x54, 0);
        barrier();
        write(HCI + 0x60, 1);
        let mut host = Self {
            lun: 4,
            usable: true,
            cached: None,
            capacity: 0,
        };
        let mut inquiry = [0u8; 16];
        inquiry[0] = 0x12;
        inquiry[4] = 36;
        host.command(&inquiry, 36, false)
            .map_err(|_| b"UFS INQUIRY" as &[u8])?;
        host.capacity = host.read_capacity().map_err(|_| b"UFS CAPACITY" as &[u8])?;
        Ok(host)
    }

    fn read_capacity(&mut self) -> Result<u32, ()> {
        let mut cdb = [0u8; 16];
        cdb[0] = 0x25; // READ CAPACITY(10)
        self.command(&cdb, 8, false)?;
        if read(BUF + 4).swap_bytes() != BLOCK as u32 {
            return Err(());
        }
        read(BUF)
            .swap_bytes()
            .checked_add(1)
            .ok_or(())
    }

    pub fn on_boot_lun<T>(&mut self, lun: u8, operation: impl FnOnce(&mut Self) -> Result<T, ()>) -> Result<T, ()> {
        let capacity = self.capacity;
        self.cached = None;
        self.lun = lun;
        let result = self.read_capacity().and_then(|n| {
            self.capacity = n;
            operation(self)
        });
        self.lun = 4;
        self.capacity = capacity;
        self.cached = None;
        result
    }

    pub fn save_verified(&mut self, index: u64, sector: &Sector) -> Result<(), ()> {
        self.put_sector(index, sector)?;
        self.flush()?;
        self.cached = None;
        if self.sector(index)? != *sector { return Err(()); }
        Ok(())
    }

    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    fn command(&mut self, cdb: &[u8; 16], bytes: usize, to_device: bool) -> Result<(), ()> {
        self.command_at(cdb, bytes, to_device, DMA_PA + BLOCK as u32, BLOCK)
    }

    /// `cdb` with `bytes` of data at `buf_pa` (at most `limit`), one PRDT entry.
    fn command_at(&mut self, cdb: &[u8; 16], bytes: usize, to_device: bool, buf_pa: u32, limit: usize) -> Result<(), ()> {
        if !self.usable || bytes > limit || read(HCI + 0x58) != 0 {
            return Err(());
        }
        let direction = if bytes == 0 {
            0
        } else if to_device {
            1
        } else {
            2
        };
        let flags = [0, 0x20, 0x40][direction as usize];
        let req = UCD as *mut u8;
        for off in (0..32).step_by(4) {
            write(DMA + off, 0);
            write(UCD + off, 0);
        }
        write(RESPONSE, 0);
        write(RESPONSE + 4, 0);
        write(RESPONSE + 12, 0);
        write(DMA, (1 << 28) | (direction << 25) | (1 << 24));
        write(DMA + 8, 15);
        write(DMA + 16, DMA_PA + 1024);
        write(DMA + 24, (128 << 16) | 128);
        write(DMA + 28, (256 << 16) | u32::from(bytes != 0));
        unsafe {
            req.write_volatile(1); // COMMAND UPIU
            req.add(1).write_volatile(flags);
            req.add(2).write_volatile(self.lun);
            for (i, byte) in cdb.iter().enumerate() {
                req.add(16 + i).write_volatile(*byte);
            }
        }
        write(UCD + 12, (bytes as u32).to_be());
        if bytes != 0 {
            write(PRDT, buf_pa);
            write(PRDT + 4, 0);
            write(PRDT + 8, 0);
            write(PRDT + 12, bytes as u32 - 1);
        }
        barrier();
        write(HCI + 0x58, 1);
        let start = counter();
        while read(HCI + 0x58) & 1 != 0 {
            if counter().wrapping_sub(start) > 2 * 19_200_000 {
                self.usable = false; // The controller can still own the descriptors.
                self.cached = None;
                return Err(());
            }
        }
        barrier();
        if (read(DMA + 8) & 15) != 0
            || read(RESPONSE) & 0xff != 0x21
            || read(RESPONSE + 4) & 0xffff0000 != 0
            || read(RESPONSE + 12) != 0 // residual byte count
        {
            self.cached = None;
            return Err(());
        }
        Ok(())
    }

    fn transfer(&mut self, lba: u32, write_block: bool) -> Result<(), ()> {
        if lba >= self.capacity {
            return Err(());
        }
        let mut cdb = [0; 16];
        cdb[0] = if write_block { 0x2a } else { 0x28 };
        cdb[2..6].copy_from_slice(&lba.to_be_bytes());
        cdb[8] = 1;
        self.command(&cdb, BLOCK, write_block)?;
        self.cached = Some(lba);
        Ok(())
    }

    fn load(&mut self, lba: u32) -> Result<(), ()> {
        if !self.usable {
            return Err(());
        }
        if self.cached != Some(lba) {
            self.transfer(lba, false)?;
        }
        Ok(())
    }

    pub fn sector(&mut self, index: u64) -> Result<Sector, ()> {
        self.load(u32::try_from(index / 8).map_err(|_| ())?)?;
        let offset = BUF + (index % 8) as usize * 512;
        let mut sector = [0; 512];
        for (i, word) in sector.chunks_exact_mut(4).enumerate() {
            word.copy_from_slice(&read(offset + i * 4).to_le_bytes());
        }
        Ok(sector)
    }

    pub fn put_sector(&mut self, index: u64, sector: &Sector) -> Result<(), ()> {
        let lba = u32::try_from(index / 8).map_err(|_| ())?;
        self.load(lba)?;
        self.cached = None; // A failed write must force a fresh read.
        let offset = BUF + (index % 8) as usize * 512;
        for (i, word) in sector.chunks_exact(4).enumerate() {
            write(offset + i * 4, u32::from_le_bytes(word.try_into().unwrap()));
        }
        self.transfer(lba, true)
    }

    /// `out.len() / 4096` blocks (1..=RUN_BLOCKS) from block `lba`, in one command.
    pub fn read_blocks(&mut self, lba: u32, out: &mut [u8]) -> Result<(), ()> {
        let n = self.run_check(lba, out.len())?;
        self.run_command(lba, n, false)?;
        copy_from_device(RUN, out);
        Ok(())
    }

    /// `data.len() / 4096` whole blocks (1..=RUN_BLOCKS) to block `lba`, in
    /// one command: no block is read first.
    pub fn write_blocks(&mut self, lba: u32, data: &[u8]) -> Result<(), ()> {
        let n = self.run_check(lba, data.len())?;
        if let Some(c) = self.cached {
            if c >= lba && c < lba + n {
                self.cached = None;
            }
        }
        copy_to_device(data, RUN);
        self.run_command(lba, n, true)
    }

    fn run_check(&self, lba: u32, bytes: usize) -> Result<u32, ()> {
        let n = bytes / BLOCK;
        if !self.usable || bytes % BLOCK != 0 || n == 0 || n > RUN_BLOCKS
            || lba.checked_add(n as u32).map_or(true, |end| end > self.capacity)
        {
            return Err(());
        }
        Ok(n as u32)
    }

    fn run_command(&mut self, lba: u32, n: u32, write_blocks: bool) -> Result<(), ()> {
        let mut cdb = [0; 16];
        cdb[0] = if write_blocks { 0x2a } else { 0x28 };
        cdb[2..6].copy_from_slice(&lba.to_be_bytes());
        cdb[7..9].copy_from_slice(&(n as u16).to_be_bytes());
        self.command_at(&cdb, n as usize * BLOCK, write_blocks, RUN_PA, RUN_BLOCKS * BLOCK)
    }

    pub fn flush(&mut self) -> Result<(), ()> {
        let mut cdb = [0; 16];
        cdb[0] = 0x35; // SYNCHRONIZE CACHE(10)
        self.command(&cdb, 0, false)
    }
}

/// Copies to and from the uncached run buffer in aligned 8-byte accesses
/// (device memory: no unaligned access, no gathering by memcpy).
fn copy_from_device(from: usize, out: &mut [u8]) {
    for (k, chunk) in out.chunks_exact_mut(8).enumerate() {
        let v = unsafe { read_volatile((from + 8 * k) as *const u64) };
        chunk.copy_from_slice(&v.to_le_bytes());
    }
    barrier();
}
fn copy_to_device(data: &[u8], to: usize) {
    for (k, chunk) in data.chunks_exact(8).enumerate() {
        let v = u64::from_le_bytes(chunk.try_into().unwrap());
        unsafe { write_volatile((to + 8 * k) as *mut u64, v) };
    }
    barrier();
}
