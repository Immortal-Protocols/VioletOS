//! Qualcomm GENI I²C (SE2 fuel gauge/amps, SE1 charger). The loader and Power use separate mappings.
#[allow(dead_code)]
pub struct Bus {
    pub sda: usize,
    pub scl: usize,
    pub branch: usize,
    pub vote: usize,
    pub engine: usize,
}
const ERRORS: u32 = 0x3e | 0x3e00;
const M_IRQ_MASK: u32 = 0x3300_7e3f;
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
#[allow(dead_code)]
impl Bus {
    pub fn configure(&self) -> bool {
        self.configure_with(0x13c0)
    }
    pub fn configure_with(&self, vote_mask: u32) -> bool {
        write(self.vote, read(self.vote) | vote_mask);
        // If DFS mode (branch + 0x18 bit 0) is not driving the root clock, select 19.2 MHz XO
        // BEFORE waiting on the branch CBCR so a cold RCG can un-halt cleanly.
        let dfs = read(self.branch + 0x18) & 1 != 0;
        if !dfs {
            write(self.branch + 8, 0);
            write(self.branch + 4, 1);
            if !wait(self.branch + 4, 1, 0) {
                return false;
            }
        }
        if !wait(self.branch, 1 << 31, 0) || (read(self.engine + 0x68) >> 8) & 255 != 3 {
            return false;
        }
        // Enable M_IRQ status reporting bits so polling 0x610 observes DONE/ERRORS/CANCEL/ABORT.
        write(self.engine + 0x614, read(self.engine + 0x614) | M_IRQ_MASK);
        // Clear any leftover active command or non-empty FIFOs from a prior NACK/boot state.
        if (read(self.engine + 0x40) & 1) != 0
            || (read(self.engine + 0x800) & 0x0fff_ffff) != 0
            || (read(self.engine + 0x804) & 0x01ff_ffff) != 0
        {
            self.cancel();
            if read(self.engine + 0x40) & 1 != 0 {
                return false;
            }
        }
        // Preserve drive strength and pull configuration; select QUP function 1 (bits 5:2).
        for gpio in [self.sda, self.scl] {
            write(gpio, (read(gpio) & !0x3c) | 4);
        }
        write(self.engine + 0x28, read(self.engine + 0x28) | 0x7f);
        let keep_clk = dfs && read(self.engine + 0x48) != 0 && read(self.engine + 0x278) != 0;
        for (reg, val) in [
            (0x24, 0x7f),
            (0x20, 1),
            (0x258, 0),
            (0x7c, 0),
            (0x254, 0),
            (0x260, 0xfe | 0x1fe << 10),
            (0x264, 0x2fe | 0x3ff << 10),
            (0x284, 0xfe | 0x1fe << 10),
            (0x288, 0x2fe | 0x3ff << 10),
        ] {
            write(self.engine + reg, val);
        }
        if !keep_clk {
            write(self.engine + 0x48, 0x71);
            write(self.engine + 0x278, 10 << 20 | 11 << 10 | 26);
        }
        true
    }
    pub fn raw_reg(&self, off: usize) -> u32 {
        read(self.engine + off)
    }
    pub fn raw_branch(&self) -> u32 {
        read(self.branch)
    }
    pub fn raw_gpio(&self) -> u32 {
        (read(self.sda) & 0xffff) | ((read(self.scl) & 0xffff) << 16)
    }
    fn cancel(&self) {
        write(self.engine + 0x618, (1 << 4) | (1 << 5));
        write(self.engine + 0x604, 4); // M_GENI_CMD_CANCEL
        let _ = wait(self.engine + 0x610, 1 << 4, 1 << 4);
        if (read(self.engine + 0x40) & 1) != 0
            || (read(self.engine + 0x800) & 0x0fff_ffff) != 0
            || (read(self.engine + 0x804) & 0x01ff_ffff) != 0
        {
            write(self.engine + 0x604, 2); // M_GENI_CMD_ABORT (flushes TX FIFO too)
            let _ = wait(self.engine + 0x610, 1 << 5, 1 << 5);
            let _ = wait(self.engine + 0x40, 1, 0);
        }
        // Drain any leftover RX FIFO words.
        for _ in 0..16 {
            if read(self.engine + 0x804) & 0x01ff_ffff == 0 {
                break;
            }
            let _ = read(self.engine + 0x780);
        }
        write(self.engine + 0x618, u32::MAX);
    }
    pub fn write_byte(&self, address: u8, register: u8, value: u8) -> bool {
        if (read(self.engine + 0x40) & 1) != 0 || (read(self.engine + 0x800) & 0x0fff_ffff) != 0 {
            self.cancel();
        }
        write(self.engine + 0x618, u32::MAX);
        write(self.engine + 0x26c, 2);
        write(self.engine + 0x600, 1 << 27 | u32::from(address) << 9);
        write(
            self.engine + 0x700,
            u32::from_le_bytes([register, value, 0, 0]),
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
        self.cancel();
        false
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
        self.cancel();
        false
    }
    pub fn byte_with_irq(&self, address: u8, reg: u8) -> (Option<u8>, u32) {
        if (read(self.engine + 0x40) & 1) != 0
            || (read(self.engine + 0x800) & 0x0fff_ffff) != 0
            || (read(self.engine + 0x804) & 0x01ff_ffff) != 0
        {
            self.cancel();
        }
        write(self.engine + 0x618, u32::MAX);
        write(self.engine + 0x26c, 1);
        write(self.engine + 0x270, 1);
        write(self.engine + 0x600, 3 << 27 | u32::from(address) << 9);
        write(self.engine + 0x700, u32::from(reg));
        let mut last_irq = 0u32;
        let start = ticks();
        while ticks().wrapping_sub(start) < 960_000 {
            let irq = read(self.engine + 0x610);
            last_irq = irq;
            if irq & ERRORS != 0 {
                break;
            }
            if irq & 1 != 0 && read(self.engine + 0x804) & 0x1ff_ffff == 1 {
                return (Some(read(self.engine + 0x780) as u8), irq);
            }
        }
        self.cancel();
        (None, last_irq)
    }
    pub fn byte(&self, address: u8, reg: u8) -> Option<u8> {
        self.byte_with_irq(address, reg).0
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
        self.cancel();
        None
    }
    pub fn be_word(&self, address: u8, reg: u8) -> Option<u16> {
        self.word(address, reg).map(u16::swap_bytes)
    }
}
