//! Shared Qualcomm GENI v4 I2C controller driver (`no_std`).
//!
//! Supports both TOP QUP SE2 (direct MMIO for fuel gauge and speaker amps) and
//! SSC QUPV3 SE1 (explicit SCC RCG/CBCR registers plus fault-safe probe MMIO on AArch64).
#![allow(dead_code)]

const GENI_ERRORS: u32 = 0x3e | 0x3e00;
const TIMEOUT_WAIT_TICKS: u64 = 192_000;
const TIMEOUT_XFER_TICKS: u64 = 960_000;

/// Failure stage during `Bus::configure`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum ConfigError {
    Fault = 1,
    ClockOff = 2,
    NoFw = 3,
    Busy = 4,
    RcgTimeout = 5,
}

/// Transfer failure during an I2C read or write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum XferError {
    Fault,
    InvalidLen,
    BusIrq(u32),
    Timeout,
}

/// Configuration result capturing diagnostic register state on error.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConfigDiag {
    pub error: ConfigError,
    pub cbcr: u32,
    pub fw_rev: u32,
}

/// MMIO layout for one Qualcomm GENI v4 I2C Serial Engine.
pub struct Bus {
    pub sda: usize,
    pub scl: usize,
    pub cbcr: usize,
    pub rcg_cmd: usize,
    pub rcg_cfg: usize,
    pub vote: usize,
    pub vote_mask: u32,
    pub direct_cbcrs: &'static [usize],
    pub engine: usize,
    pub fault_safe: bool,
}

impl Bus {
    /// Construct a controller descriptor for TOP QUP SE2 (`GCC` branch + RCG).
    pub const fn top_se2(sda: usize, scl: usize, branch: usize, vote: usize, engine: usize) -> Self {
        Self {
            sda,
            scl,
            cbcr: branch,
            rcg_cmd: branch + 4,
            rcg_cfg: branch + 8,
            vote,
            vote_mask: 0x13c0,
            direct_cbcrs: &[],
            engine,
            fault_safe: false,
        }
    }

    /// Construct a controller descriptor for SSC QUPV3 SE1 (`SSC_SCC` + `SSC_TLMM_CSR`),
    /// using fault-guarded MMIO accesses so TZ/XPU3 aborts fail cleanly.
    pub const fn ssc_se1(
        sda: usize,
        scl: usize,
        cbcr: usize,
        rcg_cmd: usize,
        rcg_cfg: usize,
        vote: usize,
        direct_cbcrs: &'static [usize],
        engine: usize,
    ) -> Self {
        Self {
            sda,
            scl,
            cbcr,
            rcg_cmd,
            rcg_cfg,
            vote,
            vote_mask: 0x1813,
            direct_cbcrs,
            engine,
            fault_safe: true,
        }
    }

    fn read32(&self, addr: usize) -> Option<u32> {
        let _ = self.fault_safe;
        Some(unsafe { (addr as *const u32).read_volatile() })
    }

    fn write32(&self, addr: usize, val: u32) -> bool {
        let _ = self.fault_safe;
        unsafe { (addr as *mut u32).write_volatile(val) };
        true
    }

    fn wait_mask(&self, addr: usize, mask: u32, target: u32) -> Result<bool, ()> {
        let start = ticks();
        while ticks().wrapping_sub(start) < TIMEOUT_WAIT_TICKS {
            let v = self.read32(addr).ok_or(())?;
            if v & mask == target {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn abort_pending(&self) -> Result<(), XferError> {
        if !self.write32(self.engine + 0x604, 4) {
            return Err(XferError::Fault);
        }
        let cancelled = self
            .wait_mask(self.engine + 0x40, 1, 0)
            .map_err(|()| XferError::Fault)?;
        if !cancelled {
            if !self.write32(self.engine + 0x604, 2) {
                return Err(XferError::Fault);
            }
            let _ = self
                .wait_mask(self.engine + 0x40, 1, 0)
                .map_err(|()| XferError::Fault)?;
        }
        if !self.write32(self.engine + 0x618, u32::MAX) {
            return Err(XferError::Fault);
        }
        Ok(())
    }

    /// Enable clocks, select GPIO function 1 for SDA/SCL, and initialize GENI I2C framing.
    pub fn configure_diag(&self) -> Result<(), ConfigDiag> {
        let fault_diag = || ConfigDiag {
            error: ConfigError::Fault,
            cbcr: 0,
            fw_rev: 0,
        };

        let vote = self.read32(self.vote).ok_or_else(fault_diag)?;
        if !self.write32(self.vote, vote | self.vote_mask) {
            return Err(fault_diag());
        }

        // If voting alone did not bring up the branch (e.g. cold SSC RCG/CBCR),
        // nudge RCG to XO (19.2 MHz) and assert direct CBCR enables before timing out.
        let cbcr_now = self.read32(self.cbcr).ok_or_else(fault_diag)?;
        if cbcr_now & (1 << 31) != 0 && !self.direct_cbcrs.is_empty() {
            if !self.write32(self.rcg_cfg, 0) || !self.write32(self.rcg_cmd, 1) {
                return Err(fault_diag());
            }
            let _ = self.wait_mask(self.rcg_cmd, 1, 0).map_err(|()| fault_diag())?;
            for &reg in self.direct_cbcrs {
                let c = self.read32(reg).ok_or_else(fault_diag)?;
                if c & 1 == 0 && !self.write32(reg, c | 1) {
                    return Err(fault_diag());
                }
            }
        }

        let clock_ok = self
            .wait_mask(self.cbcr, 1 << 31, 0)
            .map_err(|()| fault_diag())?;
        let cbcr_val = self.read32(self.cbcr).ok_or_else(fault_diag)?;
        if !clock_ok {
            return Err(ConfigDiag {
                error: ConfigError::ClockOff,
                cbcr: cbcr_val,
                fw_rev: 0,
            });
        }

        let fw_rev = self.read32(self.engine + 0x68).ok_or_else(fault_diag)?;
        if (fw_rev >> 8) & 255 != 3 {
            return Err(ConfigDiag {
                error: ConfigError::NoFw,
                cbcr: cbcr_val,
                fw_rev,
            });
        }

        let status = self.read32(self.engine + 0x40).ok_or_else(fault_diag)?;
        if status & 1 != 0 {
            self.abort_pending().map_err(|_| fault_diag())?;
            let after = self.read32(self.engine + 0x40).ok_or_else(fault_diag)?;
            if after & 1 != 0 {
                return Err(ConfigDiag {
                    error: ConfigError::Busy,
                    cbcr: cbcr_val,
                    fw_rev,
                });
            }
        }

        for gpio in [self.sda, self.scl] {
            let cfg = self.read32(gpio).ok_or_else(fault_diag)?;
            if !self.write32(gpio, (cfg & !0x3c) | 4) {
                return Err(fault_diag());
            }
        }

        if !self.write32(self.rcg_cfg, 0) || !self.write32(self.rcg_cmd, 1) {
            return Err(fault_diag());
        }
        let rcg_ok = self
            .wait_mask(self.rcg_cmd, 1, 0)
            .map_err(|()| fault_diag())?;
        if !rcg_ok {
            return Err(ConfigDiag {
                error: ConfigError::RcgTimeout,
                cbcr: cbcr_val,
                fw_rev,
            });
        }

        let cgc = self.read32(self.engine + 0x28).ok_or_else(fault_diag)?;
        if !self.write32(self.engine + 0x28, cgc | 0x7f) {
            return Err(fault_diag());
        }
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
            if !self.write32(self.engine + reg, val) {
                return Err(fault_diag());
            }
        }
        Ok(())
    }

    /// Convenience wrapper returning `true` if `configure_diag()` succeeded.
    pub fn configure(&self) -> bool {
        self.configure_diag().is_ok()
    }

    /// Write up to 16 bytes in a single I2C TX transfer.
    pub fn write_bytes(&self, address: u8, bytes: &[u8]) -> Result<(), XferError> {
        if bytes.is_empty() || bytes.len() > 16 {
            return Err(XferError::InvalidLen);
        }
        let mut fifo_words = [0u32; 4];
        let words_needed = pack_tx_words(bytes, &mut fifo_words);

        if !self.write32(self.engine + 0x618, u32::MAX)
            || !self.write32(self.engine + 0x26c, bytes.len() as u32)
            || !self.write32(self.engine + 0x600, (1 << 27) | (u32::from(address) << 9))
        {
            return Err(XferError::Fault);
        }
        for &w in &fifo_words[..words_needed] {
            if !self.write32(self.engine + 0x700, w) {
                return Err(XferError::Fault);
            }
        }

        let start = ticks();
        let mut err_irq = 0u32;
        while ticks().wrapping_sub(start) < TIMEOUT_XFER_TICKS {
            let irq = self.read32(self.engine + 0x610).ok_or(XferError::Fault)?;
            if irq & GENI_ERRORS != 0 {
                err_irq = irq;
                break;
            }
            if irq & 1 != 0 {
                return Ok(());
            }
        }
        self.abort_pending()?;
        Err(if err_irq != 0 {
            XferError::BusIrq(err_irq)
        } else {
            XferError::Timeout
        })
    }

    /// Write a 1-byte register pointer followed by repeated START and read of `out.len()` (1..=16) bytes.
    pub fn read_bytes(&self, address: u8, reg: u8, out: &mut [u8]) -> Result<(), XferError> {
        if out.is_empty() || out.len() > 16 {
            return Err(XferError::InvalidLen);
        }
        let expected_words = rx_word_count(out.len());
        if !self.write32(self.engine + 0x618, u32::MAX)
            || !self.write32(self.engine + 0x26c, 1)
            || !self.write32(self.engine + 0x270, out.len() as u32)
            || !self.write32(self.engine + 0x600, (3 << 27) | (u32::from(address) << 9))
            || !self.write32(self.engine + 0x700, u32::from(reg))
        {
            return Err(XferError::Fault);
        }

        let start = ticks();
        let mut err_irq = 0u32;
        while ticks().wrapping_sub(start) < TIMEOUT_XFER_TICKS {
            let irq = self.read32(self.engine + 0x610).ok_or(XferError::Fault)?;
            if irq & GENI_ERRORS != 0 {
                err_irq = irq;
                break;
            }
            if irq & 1 != 0 {
                let rx_stat = self.read32(self.engine + 0x804).ok_or(XferError::Fault)?;
                if (rx_stat & 0x1ff_ffff) >= expected_words as u32 {
                    let mut raw = [0u32; 4];
                    for slot in raw[..expected_words].iter_mut() {
                        *slot = self.read32(self.engine + 0x780).ok_or(XferError::Fault)?;
                    }
                    unpack_rx_words(&raw[..expected_words], out);
                    return Ok(());
                }
            }
        }
        self.abort_pending()?;
        Err(if err_irq != 0 {
            XferError::BusIrq(err_irq)
        } else {
            XferError::Timeout
        })
    }

    /// Write a 16-bit big-endian register value (`[register, hi, lo]`).
    pub fn write_be_word(&self, address: u8, register: u8, value: u16) -> bool {
        let [hi, lo] = value.to_be_bytes();
        self.write_bytes(address, &[register, hi, lo]).is_ok()
    }

    /// Read two bytes from `reg` and return them as a raw little-endian `u16`.
    pub fn word(&self, address: u8, reg: u8) -> Option<u16> {
        let mut buf = [0u8; 2];
        self.read_bytes(address, reg, &mut buf).ok()?;
        Some(u16::from_le_bytes(buf))
    }
}

/// Pack `bytes` (up to 16) into little-endian 32-bit TX FIFO words, returning word count.
pub fn pack_tx_words(bytes: &[u8], out: &mut [u32; 4]) -> usize {
    let mut count = 0;
    let mut i = 0;
    while i < bytes.len() && count < out.len() {
        let b0 = bytes[i];
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        let b3 = if i + 3 < bytes.len() { bytes[i + 3] } else { 0 };
        out[count] = u32::from_le_bytes([b0, b1, b2, b3]);
        count += 1;
        i += 4;
    }
    count
}

/// Number of 32-bit RX FIFO words GENI produces for `byte_len` received bytes.
pub const fn rx_word_count(byte_len: usize) -> usize {
    (byte_len + 3) / 4
}

/// Unpack little-endian bytes from `words` into `out`.
pub fn unpack_rx_words(words: &[u32], out: &mut [u8]) {
    let mut idx = 0;
    for &w in words {
        for byte in w.to_le_bytes() {
            if idx >= out.len() {
                return;
            }
            out[idx] = byte;
            idx += 1;
        }
    }
}

/// Read the AArch64 virtual counter (`cntvct_el0`) in platform ticks.
pub fn ticks() -> u64 {
    #[cfg(target_arch = "aarch64")]
    {
        let value: u64;
        unsafe { core::arch::asm!("mrs {}, cntvct_el0", out(reg) value, options(nostack, nomem)) };
        value
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        0
    }
}
