//! Fuel gauges (CW2217B, RT9426A, SM5602) and speakers on GENI SE2, plus
//! charger I²C bus helper on GENI SE1.
#[path = "se2.rs"]
pub mod se2;
#[path = "telemetry.rs"]
pub mod telemetry;

/// GENI SE2: fuel gauges (0x64 CW2217B, 0x55 RT9426A, 0x71 SM5602) and AW88261 amps (0x34/0x35).
const BUS: se2::Bus = se2::Bus {
    sda: 0x0901_0000,
    scl: 0x0901_1000,
    branch: 0x0901_23a4,
    vote: 0x0901_300c,
    engine: 0x0901_4000,
};

/// GENI SE1: battery chargers (0x3B SGM41542, 0x6A BQ25890/SC89890H).
pub const CHARGER_BUS: se2::Bus = se2::Bus {
    sda: 0x0901_7000,
    scl: 0x0901_8000,
    branch: 0x0901_2274,
    vote: 0x0901_300c,
    engine: 0x0901_9000,
};

/// Power -> Bootstrap/USB shared telemetry page (mapped RW in Power at 0x0901_5000).
pub const TELEMETRY_BASE: usize = 0x0901_5000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GaugeReading {
    pub soc: u16,
    pub mv: u16,
    pub temp_mc: Option<i32>,
    /// Battery net current in mA (positive = charging into the cell).
    pub ma: Option<i32>,
    /// The charge left in the cell in mAh, where the gauge counts it.
    pub mah: Option<u16>,
    /// 1 = CW2217B, 2 = RT9426A, 3 = SM5602.
    pub vendor: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Vendor {
    Unknown,
    Absent,
    Cw2217,
    Rt9426a,
    Sm5602,
}

static mut DETECTED: Vendor = Vendor::Unknown;

pub fn sample() -> Option<GaugeReading> {
    let reading = measure();
    let packed = reading.map_or(u32::MAX, |r| (u32::from(r.soc) << 16) | u32::from(r.mv));
    let temp = reading.and_then(|r| r.temp_mc).unwrap_or(i32::MIN) as u32;
    // Keep the USB telemetry format. Settings must distinguish a missing
    // current sensor from a measured zero, so retain the option in the reply.
    let ma = reading.and_then(|r| r.ma).unwrap_or(0) as u32;
    let vendor = reading.map_or(0, |r| u32::from(r.vendor));
    let mah = reading.and_then(|r| r.mah).map_or(0, u32::from);
    unsafe {
        telemetry::charge_left(TELEMETRY_BASE as *mut u32, mah);
        telemetry::battery(TELEMETRY_BASE as *mut u32, [packed, temp, ma, vendor]);
    }
    reading
}

fn measure() -> Option<GaugeReading> {
    let mut vendor = unsafe { DETECTED };
    if vendor == Vendor::Absent {
        return None;
    }
    if !BUS.configure() {
        return None;
    }
    if vendor == Vendor::Unknown {
        // Probe all three stock fogona second-source gauges on SE2.
        vendor = if BUS.byte(0x64, 0x00) == Some(0xa0) {
            Vendor::Cw2217
        } else if BUS.word(0x55, 0x0e) == Some(0x426a) {
            Vendor::Rt9426a
        } else if BUS.word(0x71, 0x00).is_some_and(|id| (id & 0x00f0) >> 4 == 0x01) {
            Vendor::Sm5602
        } else {
            Vendor::Absent
        };
        unsafe { DETECTED = vendor };
    }
    match vendor {
        Vendor::Cw2217 => read_cw2217(),
        Vendor::Rt9426a => read_rt9426a(),
        Vendor::Sm5602 => read_sm5602(),
        Vendor::Unknown | Vendor::Absent => None,
    }
}

/// CellWise CW2217B at 0x64 (Motorola `cw2217B_fuel_gauge_base.c`, 5 mOhm sense resistor, ui_full = 99).
fn read_cw2217() -> Option<GaugeReading> {
    let vcell_raw = BUS.be_word(0x64, 0x02)?;
    let mv = ((u32::from(vcell_raw) * 5) / 16) as u16;
    let soc_raw = BUS.be_word(0x64, 0x04)?;
    if !(2500..=5000).contains(&mv) || soc_raw > 25_600 {
        return None;
    }
    let soc = ((u32::from(soc_raw) * 100) / (99 * 256)).min(100) as u16;
    let temp_mc = BUS
        .byte(0x64, 0x06)
        .map(|reg| (i32::from(reg) * 5 - 400) * 100)
        .filter(|&mc| (-20_000..=85_000).contains(&mc));
    let ma = BUS
        .be_word(0x64, 0x0e)
        .filter(|&raw| !matches!(raw, 0x7fff | 0x8000 | 0x8001))
        .map(|raw| (i32::from(raw as i16) * 320) / 1000);
    Some(GaugeReading { soc, mv, temp_mc, ma, mah: None, vendor: 1 })
}

/// Richtek RT9426A at 0x55.
fn read_rt9426a() -> Option<GaugeReading> {
    let mv = BUS.word(0x55, 0x08)?;
    let soc = BUS.word(0x55, 0x2c)?;
    if soc > 100 || !(2500..=5000).contains(&mv) {
        return None;
    }
    let temp_mc = BUS
        .word(0x55, 0x06)
        .map(|raw| (i32::from(raw) - 2732) * 100)
        .filter(|&mc| (-20_000..=85_000).contains(&mc));
    // CURR (0x04), signed mA, positive into the cell, and RM (0x10), the mAh
    // left. The factory overlay names CURR as the source (rt,curr_source 1)
    // and the same sense resistor for the chip and the board
    // (rt,rs_ic_setting = rt,rs_schematic), so neither is scaled.
    let ma = BUS.word(0x55, 0x04).map(|raw| i32::from(raw as i16));
    let mah = BUS.word(0x55, 0x10);
    Some(GaugeReading { soc, mv, temp_mc, ma, mah, vendor: 2 })
}

/// Silicon Mitus SM5602 at 0x71 (Motorola `sm5602_fg.c`).
fn read_sm5602() -> Option<GaugeReading> {
    let v_raw = BUS.word(0x71, 0x07)?;
    let v_mag = ((1800i32 * i32::from(v_raw & 0x7fff)) / 19622) * if v_raw & 0x8000 != 0 { -1 } else { 1 };
    let mv = (v_mag + 2700).clamp(0, 6000) as u16;
    let s_raw = BUS.word(0x71, 0x05)?;
    let soc = if s_raw & 0x8000 != 0 {
        0
    } else {
        ((s_raw & 0x7f00) >> 8).min(100)
    };
    if !(2500..=5000).contains(&mv) {
        return None;
    }
    let temp_mc = BUS
        .word(0x71, 0x09)
        .map(|raw| {
            let deg = i32::from(raw & 0x00ff) * if raw & 0x8000 != 0 { -1 } else { 1 };
            deg * 1000
        })
        .filter(|&mc| (-20_000..=85_000).contains(&mc));
    Some(GaugeReading { soc, mv, temp_mc, ma: None, mah: None, vendor: 3 })
}

#[cfg(daily_audio)]
#[path = "amplifier.rs"]
mod amplifier;

#[cfg(daily_audio)]
pub fn speakers(enable: bool) -> bool {
    if !BUS.configure() {
        return false;
    }
    if enable && amplifier::start_output(0x35) && amplifier::start_output(0x34) {
        return true;
    }
    let mut ok = true;
    for address in [0x34, 0x35] {
        ok &= amplifier::change(address, 4, 0x4103, 0x4103);
        ok &= amplifier::change(address, 8, 1 << 6, 0);
    }
    !enable && ok
}
