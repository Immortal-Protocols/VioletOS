//! Qualcomm GENI SE2 I²C. The loader and Power use separate address mappings.
pub struct Bus {
    pub sda: usize,
    pub scl: usize,
    pub branch: usize,
    pub vote: usize,
    pub engine: usize,
}
const ERRORS: u32 = 0x3e | 0x3e00;
fn read(addr: usize) -> u32 {
    unsafe { (addr as *const u32).read_volatile() }
}
fn write(addr: usize, val: u32) {
    unsafe {
        (addr as *mut u32).write_volatile(val);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
}
fn ticks() -> u64 {
    let t;
    unsafe {
        core::arch::asm!("mrs {}, cntvct_el0",out(reg)t,options(nostack,preserves_flags));
    }
    t
}
fn wait(reg: usize, mask: u32, value: u32) -> bool {
    let start = ticks();
    while ticks().wrapping_sub(start) < 192_000 {
        if read(reg) & mask == value {
            return true;
        }
    }
    false
}
impl Bus {
    pub fn configure(&self) -> bool {
        write(self.vote, read(self.vote) | 0x13c0);
        if !wait(self.branch, 1 << 31, 0) || (read(self.engine + 0x68) >> 8) & 255 != 3 {
            return false;
        }
        // If a prior transaction left GENI SE2 busy, issue M_GENI_CMD_CANCEL (bit 2 = 4)
        // then M_GENI_CMD_ABORT (bit 1 = 2) and clear pending IRQs.
        if read(self.engine + 0x40) & 1 != 0 {
            write(self.engine + 0x604, 4); // M_GENI_CMD_CANCEL
            if !wait(self.engine + 0x40, 1, 0) {
                write(self.engine + 0x604, 2); // M_GENI_CMD_ABORT
                let _ = wait(self.engine + 0x40, 1, 0);
            }
            write(self.engine + 0x618, u32::MAX);
            if read(self.engine + 0x40) & 1 != 0 {
                return false;
            }
        }
        // GPIOs 6 and 7 are SE2 SDA/SCL. Preserve drive strength and pull configuration.
        for gpio in [self.sda, self.scl] {
            write(gpio, (read(gpio) & !0x3c) | 4);
        }
        write(self.branch + 8, 0);
        write(self.branch + 4, 1);
        if !wait(self.branch + 4, 1, 0) {
            return false;
        }
        write(self.engine + 0x28, read(self.engine + 0x28) | 0x7f);
        for (reg, val) in [
            (0x24, 0x7f),
            (0x20, 1),
            (0x258, 0),
            (0x7c, 0),
            (0x48, 0x71),
            (0x278, 10 << 20 | 11 << 10 | 26),
            (0x254, 0),
            (0x260, 0xfe | 0x1fe << 10),
            (0x264, 0x2fe | 0x3ff << 10),
            (0x284, 0xfe | 0x1fe << 10),
            (0x288, 0x2fe | 0x3ff << 10),
        ] {
            write(self.engine + reg, val);
        }
        true
    }
    #[cfg(fogona_speaker)]
    pub fn write_be_word(&self, address: u8, register: u8, value: u16) -> bool {
        let [hi, lo] = value.to_be_bytes();
        write(self.engine + 0x618, u32::MAX);
        write(self.engine + 0x26c, 3);
        write(self.engine + 0x600, 1 << 27 | u32::from(address) << 9);
        write(
            self.engine + 0x700,
            u32::from_le_bytes([register, hi, lo, 0]),
        );
        let start = ticks();
        while ticks().wrapping_sub(start) < 960_000 {
            let irq = read(self.engine + 0x610);
            if irq & ERRORS != 0 {
                break;
            }
            if irq & 1 != 0 {
                return true;
            }
        }
        write(self.engine + 0x604, 4); // M_GENI_CMD_CANCEL
        if !wait(self.engine + 0x40, 1, 0) {
            write(self.engine + 0x604, 2); // M_GENI_CMD_ABORT
            let _ = wait(self.engine + 0x40, 1, 0);
        }
        write(self.engine + 0x618, u32::MAX);
        false
    }
    pub fn word(&self, address: u8, reg: u8) -> Option<u16> {
        write(self.engine + 0x618, u32::MAX);
        write(self.engine + 0x26c, 1);
        write(self.engine + 0x270, 2);
        write(self.engine + 0x600, 3 << 27 | u32::from(address) << 9); // register pointer, repeated START, two-byte read
        write(self.engine + 0x700, u32::from(reg));
        let start = ticks();
        while ticks().wrapping_sub(start) < 960_000 {
            let irq = read(self.engine + 0x610);
            if irq & ERRORS != 0 {
                break;
            }
            if irq & 1 != 0 && read(self.engine + 0x804) & 0x1ff_ffff == 1 {
                return Some(read(self.engine + 0x780) as u16);
            }
        }
        write(self.engine + 0x604, 4); // M_GENI_CMD_CANCEL
        if !wait(self.engine + 0x40, 1, 0) {
            write(self.engine + 0x604, 2); // M_GENI_CMD_ABORT
            let _ = wait(self.engine + 0x40, 1, 0);
        }
        write(self.engine + 0x618, u32::MAX);
        None
    }
}
