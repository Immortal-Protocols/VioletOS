//! Pure `no_std` accelerometer driver for fogona (`stk83xx`, `lis2doc`, `bma2x2`).
//!
//! All I2C transfers go through the [`I2cBus`] trait so the exact probe, init,
//! decoding, scaling, and board orientation logic runs unmodified under host unit tests.
#![allow(dead_code)]

/// Accelerometer probe/sample state published in shared memory and IPC.
pub const STATE_UNPROBED: u32 = 0;
pub const STATE_OK: u32 = 1;
pub const STATE_FAULT: u32 = 2;
pub const STATE_NO_FW: u32 = 3;
pub const STATE_ABSENT: u32 = 4;
pub const STATE_READ_ERR: u32 = 5;

/// Standard gravity in micrometres per second squared (`9.806650 m/s^2`).
pub const GRAVITY_UM_S2: i64 = 9_806_650;
/// Signed 16-bit full-scale count per 1g at +-4g (`32768 / 4`).
pub const COUNTS_PER_G_AT_4G: i64 = 8_192;

/// Second-source accelerometer variants populated on fogona (`SSC_QUPV3_SE1`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum ChipKind {
    None = 0,
    Stk83xx = 1,
    Lis2doc = 2,
    Bma2x2 = 3,
}

impl ChipKind {
    pub const fn name(self) -> &'static str {
        match self {
            ChipKind::None => "none",
            ChipKind::Stk83xx => "stk83xx",
            ChipKind::Lis2doc => "lis2doc",
            ChipKind::Bma2x2 => "bma2x2",
        }
    }

    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => ChipKind::Stk83xx,
            2 => ChipKind::Lis2doc,
            3 => ChipKind::Bma2x2,
            _ => ChipKind::None,
        }
    }

    pub const fn i2c_addr(self) -> u8 {
        match self {
            ChipKind::None => 0,
            ChipKind::Stk83xx => 0x0f,
            ChipKind::Lis2doc | ChipKind::Bma2x2 => 0x18,
        }
    }

    pub const fn data_reg(self) -> u8 {
        match self {
            ChipKind::None => 0,
            ChipKind::Stk83xx | ChipKind::Bma2x2 => 0x02,
            ChipKind::Lis2doc => 0x28,
        }
    }
}

/// Abstract 7-bit I2C register access implemented by GENI on device and mocks on host.
pub trait I2cBus {
    fn read_bytes(&mut self, addr: u8, reg: u8, out: &mut [u8]) -> bool;
    fn write_byte(&mut self, addr: u8, reg: u8, val: u8) -> bool;
}

/// Identified accelerometer device descriptor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chip {
    pub kind: ChipKind,
    pub id: u8,
}

/// Decoded accelerometer sample in both sensor-raw and phone-oriented frames.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Reading {
    pub chip: u8,
    pub id: u8,
    pub raw_x: i16,
    pub raw_y: i16,
    pub raw_z: i16,
    pub x_um_s2: i32,
    pub y_um_s2: i32,
    pub z_um_s2: i32,
}

/// Probe `SSC_QUPV3_SE1` addresses in deterministic order: `stk83xx` (0x0F),
/// `lis2doc` (0x18 WHO_AM_I=0x44), then `bma2x2` (0x18 BGW_CHIPID).
pub fn probe<B: I2cBus>(bus: &mut B) -> Option<Chip> {
    let mut id = [0u8; 1];

    if bus.read_bytes(0x0f, 0x00, &mut id)
        && matches!(id[0], 0x23 | 0x25 | 0x26 | 0x86 | 0x87)
    {
        return Some(Chip {
            kind: ChipKind::Stk83xx,
            id: id[0],
        });
    }

    if bus.read_bytes(0x18, 0x0f, &mut id) && id[0] == 0x44 {
        return Some(Chip {
            kind: ChipKind::Lis2doc,
            id: id[0],
        });
    }

    if bus.read_bytes(0x18, 0x00, &mut id)
        && matches!(id[0], 0xf8 | 0xf9 | 0xfa | 0xfb)
    {
        return Some(Chip {
            kind: ChipKind::Bma2x2,
            id: id[0],
        });
    }

    None
}

/// Initialize the detected chip for +-4g full scale and continuous sampling.
pub fn init<B: I2cBus>(bus: &mut B, chip: Chip) -> bool {
    let addr = chip.kind.i2c_addr();
    let seq: &[(u8, u8)] = match chip.kind {
        ChipKind::None => return false,
        ChipKind::Stk83xx => &[
            (0x0f, 0x05), // RANGESEL: +-4g
            (0x10, 0x0a), // BWSEL: 62.5 Hz BW / 125 Hz ODR
            (0x11, 0x00), // POWMODE: normal active
        ],
        ChipKind::Lis2doc => &[
            (0x21, 0x0c), // CTRL2: BDU | IF_ADD_INC
            (0x25, 0x10), // CTRL6: FS = 01 (+-4g)
            (0x20, 0x54), // CTRL1: 100 Hz, High-Performance 14-bit mode
        ],
        ChipKind::Bma2x2 => &[
            (0x0f, 0x05), // PMU_RANGE: +-4g
            (0x10, 0x0b), // PMU_BW: 62.5 Hz
            (0x11, 0x00), // PMU_LPW: normal mode
        ],
    };

    for &(reg, val) in seq {
        if !bus.write_byte(addr, reg, val) {
            return false;
        }
    }
    true
}

/// Low-bit mask applied to raw left-aligned 16-bit axis samples to strip status/new_data flags.
pub const fn raw_sample_mask(chip: Chip) -> i16 {
    match chip.kind {
        ChipKind::None => 0,
        ChipKind::Stk83xx => match chip.id {
            0x86 | 0x87 => !0,
            _ => !0x0f,
        },
        ChipKind::Lis2doc => !0x03,
        ChipKind::Bma2x2 => match chip.id {
            0xf8 => !0x03, // BMA280: 14-bit
            0xfb => !0x0f, // BMA255: 12-bit
            0xfa => !0x3f, // BMA250: 10-bit
            0xf9 => !0xff, // BMA222E: 8-bit
            _ => !0x0f,
        },
    }
}

/// Scale a left-aligned masked signed 16-bit reading at +-4g to micrometres/s^2.
pub const fn scale_4g_um_s2(raw: i16) -> i32 {
    ((raw as i64 * GRAVITY_UM_S2) / COUNTS_PER_G_AT_4G) as i32
}

/// Transform sensor axes into phone body coordinates using fogona's stock orientation matrix.
pub const fn orient(kind: ChipKind, sx: i32, sy: i32, sz: i32) -> (i32, i32, i32) {
    match kind {
        ChipKind::Stk83xx => (sy, sx.saturating_neg(), sz),
        ChipKind::Lis2doc | ChipKind::Bma2x2 => (sy.saturating_neg(), sx, sz),
        ChipKind::None => (sx, sy, sz),
    }
}

/// Decode a 6-byte axis burst (`OUT_X_L .. OUT_Z_H`) for `chip`.
pub fn decode_burst(chip: Chip, buf: &[u8; 6]) -> Reading {
    let mask = raw_sample_mask(chip);
    let raw_x = i16::from_le_bytes([buf[0], buf[1]]) & mask;
    let raw_y = i16::from_le_bytes([buf[2], buf[3]]) & mask;
    let raw_z = i16::from_le_bytes([buf[4], buf[5]]) & mask;

    let sx = scale_4g_um_s2(raw_x);
    let sy = scale_4g_um_s2(raw_y);
    let sz = scale_4g_um_s2(raw_z);
    let (x_um_s2, y_um_s2, z_um_s2) = orient(chip.kind, sx, sy, sz);

    Reading {
        chip: chip.kind as u8,
        id: chip.id,
        raw_x,
        raw_y,
        raw_z,
        x_um_s2,
        y_um_s2,
        z_um_s2,
    }
}

/// Perform a 6-byte burst read of X/Y/Z acceleration registers and decode into phone frame.
pub fn sample<B: I2cBus>(bus: &mut B, chip: Chip) -> Option<Reading> {
    if chip.kind == ChipKind::None {
        return None;
    }
    let mut buf = [0u8; 6];
    if !bus.read_bytes(chip.kind.i2c_addr(), chip.kind.data_reg(), &mut buf) {
        return None;
    }
    Some(decode_burst(chip, &buf))
}

/// Pack telemetry words `[word[2]..=word[10]]` for `fg_power_sample` (`0x0901_5008..`).
pub const fn pack_telemetry_words(
    state: u32,
    seq: u32,
    reading: &Reading,
    diag: u32,
) -> [u32; 9] {
    let chip_id = ((reading.chip as u32) << 8) | (reading.id as u32);
    let raw_xy = ((reading.raw_x as u16) as u32) | (((reading.raw_y as u16) as u32) << 16);
    let raw_z = (reading.raw_z as u16) as u32;
    [
        state,
        chip_id,
        seq,
        reading.x_um_s2 as u32,
        reading.y_um_s2 as u32,
        reading.z_um_s2 as u32,
        raw_xy,
        raw_z,
        diag,
    ]
}
