//! Battery charger state machine (no hardware, host-tested).
//!
//! Supports the two charger register families Motorola fits on Moto G Play 2024
//! (`fogona`, GENI SE1) and Moto G Pure (`ellis`, I2C5):
//!
//! - **BQ25601 / SGM4151x / SGM4154x** (`0x3B` on fogona, `0x6B` on ellis):
//!   REG00 input, REG01 control/WDT_RST, REG02 ICHG, REG03 IPRECHG/ITERM,
//!   REG04 VREG, REG05 EN_TERM/WDT/TIMER, REG06 OVP/VINDPM, REG08 status,
//!   REG09 fault, REG0A VBUS_GD, REG0B PN.
//! - **BQ2589x / SC89890H** (`0x6A` on fogona):
//!   REG00 input (50 mA step, EN_ILIM), REG03 control/WDT_RST, REG04 ICHG
//!   (64 mA on BQ2589x, 60 mA on SC89890H), REG05 IPRECHG/ITERM, REG06 VREG
//!   (3840 + 16 mV step), REG07 EN_TERM/WDT/TIMER, REG0B status, REG0C fault,
//!   REG0D FORCE_VINDPM/VINDPM, REG11 VBUS_GD, REG14 PN.
//!
//! Safety rules:
//! - Charging is disabled below 0 °C, above 50 °C, or when no trusted battery
//!   temperature reading is available (`battery_mc == None`).
//! - Input limit stays at 500 mA while a USB host is enumerated or pending
//!   enumeration, and rises to 2000 mA only if no USB host enumerates within
//!   `ENUMERATE_MS` (dedicated wall adapter).
//! - Every managed register write is verified by read-back; a 40 s hardware
//!   watchdog is kicked on every 1 s housekeeping pass so a hung Power service
//!   falls back to hardware defaults automatically.

/// One-byte I²C register access to a 7-bit address.
pub trait Bus {
    fn read(&mut self, addr: u8, reg: u8) -> Option<u8>;
    fn write(&mut self, addr: u8, reg: u8, value: u8) -> Option<()>;
}

/// Identified charger silicon (4-bit code packed in `Report::words()[0]` bits 11:8).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chip {
    Bq25601 = 1,
    Sgm41511 = 2,
    Sgm41513 = 3,
    Sgm41542 = 4,
    Sy6974 = 5,
    Bq25890 = 6,
    Bq25892 = 7,
    Bq25895 = 8,
    Sc89890h = 9,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Family {
    /// BQ25601 / SGM4151x / SGM4154x / SY6974 register map.
    Sgm25601,
    /// TI BQ2589x / Southchip SC89890H register map.
    Bq2589x,
}

impl Chip {
    fn family(self) -> Family {
        match self {
            Chip::Bq25601 | Chip::Sgm41511 | Chip::Sgm41513 | Chip::Sgm41542 | Chip::Sy6974 => Family::Sgm25601,
            Chip::Bq25890 | Chip::Bq25892 | Chip::Bq25895 | Chip::Sc89890h => Family::Bq2589x,
        }
    }

    /// Identify a BQ25601 / SGM4154x-family part from REG0B (bits 6:3) and optional REG0C.
    pub fn from_sgm_id(reg0b: u8, reg0c: Option<u8>) -> Option<Chip> {
        match (reg0b >> 3) & 0xf {
            0x2 if reg0c == Some(0xff) => Some(Chip::Sgm41511),
            0x2 => Some(Chip::Bq25601),
            0x0 => Some(Chip::Sgm41513),
            0xd => Some(Chip::Sgm41542),
            0x9 => Some(Chip::Sy6974), // SGM41543D / SY6974
            _ => None,
        }
    }

    /// Identify a BQ2589x / SC89890H-family part from REG14 (bits 5:3).
    pub fn from_bq2589x_id(reg14: u8) -> Option<Chip> {
        match (reg14 >> 3) & 0x7 {
            0x0 => Some(Chip::Bq25892),
            0x3 => Some(Chip::Bq25890),
            0x4 => Some(Chip::Sc89890h),
            0x7 => Some(Chip::Bq25895),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Chip::Bq25601 => "bq25601",
            Chip::Sgm41511 => "sgm41511",
            Chip::Sgm41513 => "sgm41513",
            Chip::Sgm41542 => "sgm41542",
            Chip::Sy6974 => "sy6974",
            Chip::Bq25890 => "bq25890",
            Chip::Bq25892 => "bq25892",
            Chip::Bq25895 => "bq25895",
            Chip::Sc89890h => "sc89890h",
        }
    }

    /// Fast-charge current register code and resulting mA (<= `ma`).
    pub fn ichg(self, ma: u32) -> (u8, u32) {
        match self {
            Chip::Sgm41513 => {
                const RANGES: [(u8, u32, u32); 6] = [
                    (0, 0, 5),
                    (8, 40, 10),
                    (15, 110, 20),
                    (23, 270, 30),
                    (32, 540, 60),
                    (48, 1500, 120),
                ];
                let ma = ma.min(2940);
                let &(code, base, step) = RANGES.iter().rev().find(|r| ma >= r.1).unwrap_or(&RANGES[0]);
                let n = (ma - base) / step;
                (code + n as u8, base + n * step)
            }
            Chip::Bq25890 | Chip::Bq25892 | Chip::Bq25895 => {
                let n = ma.min(3008) / 64;
                (n as u8, n * 64)
            }
            Chip::Sc89890h => {
                let n = ma.min(3000) / 60;
                (n as u8, n * 60)
            }
            Chip::Bq25601 | Chip::Sgm41511 | Chip::Sgm41542 | Chip::Sy6974 => {
                let n = ma.min(3000) / 60;
                (n as u8, n * 60)
            }
        }
    }

    fn small_reg(self) -> u8 {
        match self {
            Chip::Sgm41513 => {
                const TABLE: [u32; 16] = [5, 10, 15, 20, 30, 40, 50, 60, 80, 100, 120, 140, 160, 180, 200, 240];
                let pre = TABLE.iter().rposition(|&t| t <= PRECHARGE_MA).unwrap_or(0) as u8;
                let term = TABLE.iter().rposition(|&t| t <= TERMINATION_MA).unwrap_or(0) as u8;
                (pre << 4) | term
            }
            Chip::Bq25890 | Chip::Bq25892 | Chip::Bq25895 => {
                // 64 mA + code * 64 mA for both IPRECHG (7:4) and ITERM (3:0).
                let pre = ((PRECHARGE_MA.clamp(64, 1024) / 64) - 1) as u8; // 240 -> code 2 (192 mA)
                let term = ((TERMINATION_MA.clamp(64, 1024) / 64) - 1) as u8; // 128 mA -> code 1 (or 64 -> 0)
                (pre << 4) | term
            }
            Chip::Sc89890h => {
                // IPRECHG: 60 + code*60; ITERM: 30 + code*60.
                let pre = ((PRECHARGE_MA.clamp(60, 960) / 60) - 1) as u8; // 240 -> code 3
                let term = (TERMINATION_MA.saturating_sub(30) / 60).min(15) as u8; // 120 -> code 1 (90 mA)
                (pre << 4) | term
            }
            Chip::Bq25601 | Chip::Sgm41511 | Chip::Sgm41542 | Chip::Sy6974 => {
                let pre = ((PRECHARGE_MA.clamp(60, 960) / 60) - 1) as u8; // 240 -> code 3
                let term = ((TERMINATION_MA.clamp(60, 960) / 60) - 1) as u8; // 120 -> code 1
                (pre << 4) | term
            }
        }
    }
}

// Family A: BQ25601 / SGM4154x register map.
pub const SGM_REG_INPUT: u8 = 0x00;
pub const SGM_REG_CONTROL: u8 = 0x01;
pub const SGM_REG_ICHG: u8 = 0x02;
pub const SGM_REG_SMALL: u8 = 0x03;
pub const SGM_REG_VREG: u8 = 0x04;
pub const SGM_REG_TIMER: u8 = 0x05;
pub const SGM_REG_VINDPM: u8 = 0x06;
pub const SGM_REG_STATUS: u8 = 0x08;
pub const SGM_REG_FAULT: u8 = 0x09;
pub const SGM_REG_STATUS2: u8 = 0x0a;
pub const SGM_REG_ID: u8 = 0x0b;
pub const SGM_REG_VENDOR: u8 = 0x0c;

// Family B: BQ2589x / SC89890H register map.
pub const BQ_REG_INPUT: u8 = 0x00;
pub const BQ_REG_CONTROL: u8 = 0x03;
pub const BQ_REG_ICHG: u8 = 0x04;
pub const BQ_REG_SMALL: u8 = 0x05;
pub const BQ_REG_VREG: u8 = 0x06;
pub const BQ_REG_TIMER: u8 = 0x07;
pub const BQ_REG_STATUS: u8 = 0x0b;
pub const BQ_REG_FAULT: u8 = 0x0c;
pub const BQ_REG_VINDPM: u8 = 0x0d;
pub const BQ_REG_VBUS: u8 = 0x11;
pub const BQ_REG_ID: u8 = 0x14;

/// Charging limits matching Motorola's fogona DT (`overlay-00.dts`,
/// `max_voltage_uv = 4.45 V`, `charge-current = 3.0 A`, `term-current = 243 mA`).
pub const PRECHARGE_MA: u32 = 240;
pub const TERMINATION_MA: u32 = 180;
pub const VINDPM_MV: u32 = 4500;
/// SGM/BQ25601 OVP code 1 = 6.5 V.
pub const OVP_6V5: u8 = 1;
/// Normal charge voltage for the 4.45 V cell:
/// - BQ2589x / SC89890H: code 38 = 3840 + 38*16 = 4448 mV (never exceeds 4.45 V)
/// - SGM4154x / BQ25601: code 18 = 3856 + 18*32 = 4432 mV (never exceeds 4.45 V)
pub const VREG_BQ_MV: u32 = 4448;
pub const BQ_VREG_CODE: u8 = 38;
pub const VREG_SGM_MV: u32 = 4432;
pub const SGM_VREG_CODE: u8 = 18;
/// Warm-zone (45..50 °C) charge voltage: 4.208 V (SGM code 11; BQ2589x code 23 = 3840 + 23*16).
pub const VREG_WARM_MV: u32 = 4208;
pub const SGM_VREG_WARM_CODE: u8 = 11;
pub const BQ_VREG_WARM_CODE: u8 = 23;
/// Input current limits.
pub const USB_MA: u32 = 500;
pub const CDP_MA: u32 = 1500;
pub const ADAPTER_MA: u32 = 2000;
pub const MAX_INPUT_MA: u32 = 3000;
/// Type-C CC controllers on fogona SE1 (read-only status registers only; never touch clear-on-read INT regs).
pub const AW35616_ADDR: u8 = 0x60;
pub const AW35616_REG_DEV_ID: u8 = 0x01;
pub const AW35616_REG_STATUS: u8 = 0x04;
pub const SGM7220_ADDR: u8 = 0x47;
pub const SGM7220_REG_MOD: u8 = 0x08;
pub const SGM7220_REG_REV: u8 = 0xa0;
/// Wait before classifying an unenumerated VBUS source as a wall adapter.
pub const ENUMERATE_MS: u64 = 10_000;
/// Hardware watchdog timeout code (1 = 40 s on both SGM4154x and BQ2589x).
pub const WATCHDOG_40S: u8 = 1;
/// Minimum interval between absent-chip re-probes.
pub const PROBE_RETRY_MS: u64 = 10_000;

/// Battery temperature charge zones with 3 °C inward hysteresis:
/// `< 0 °C`: off; `0..15 °C`: 900 mA; `15..45 °C`: 3000 mA (0.6C); `45..50 °C`: 1200 mA @ 4.208 V; `>= 50 °C`: off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum TempZone {
    Cold = 0,
    Cool = 1,
    Normal = 2,
    Warm = 3,
    Hot = 4,
}

pub const EDGES_MC: [i32; 4] = [0, 15_000, 45_000, 50_000];
pub const HYSTERESIS_MC: i32 = 3_000;

impl TempZone {
    fn raw(mc: i32) -> TempZone {
        match EDGES_MC.iter().position(|&e| mc < e) {
            Some(0) => TempZone::Cold,
            Some(1) => TempZone::Cool,
            Some(2) => TempZone::Normal,
            Some(3) => TempZone::Warm,
            _ => TempZone::Hot,
        }
    }

    pub fn next(from: Option<TempZone>, mc: i32) -> TempZone {
        let raw = TempZone::raw(mc);
        let Some(from) = from else { return raw };
        let toward_middle = (from < TempZone::Normal && raw > from && raw <= TempZone::Normal)
            || (from > TempZone::Normal && raw < from && raw >= TempZone::Normal);
        if !toward_middle {
            return raw;
        }
        let shifted = if from < TempZone::Normal { mc - HYSTERESIS_MC } else { mc + HYSTERESIS_MC };
        let r = TempZone::raw(shifted);
        if from < TempZone::Normal { r.max(from) } else { r.min(from) }
    }

    /// `(max_charge_ma, warm_voltage)`. None means charging must stay disabled.
    pub fn limits(self) -> Option<(u32, bool)> {
        match self {
            TempZone::Cold | TempZone::Hot => None,
            TempZone::Cool => Some((900, false)),
            TempZone::Normal => Some((3000, false)),
            TempZone::Warm => Some((1200, true)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TypecChip {
    Unknown,
    Absent,
    Aw35616,
    Sgm7220,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source {
    #[default]
    None = 0,
    Usb = 1,
    Adapter = 2,
    Pending = 3,
}

/// Charge state codes matching `runtime/protocol.rs` `POWER_CHARGE_*`.
pub const STATE_NONE: u32 = 0;
pub const STATE_UNPLUGGED: u32 = 1;
pub const STATE_CHARGING: u32 = 2;
pub const STATE_FULL: u32 = 3;
pub const STATE_HOT: u32 = 4;
pub const STATE_COLD: u32 = 5;
pub const STATE_NO_TEMPERATURE: u32 = 6;
pub const STATE_FAULT: u32 = 7;
pub const STATE_IDLE: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Report {
    pub state: u32,
    pub source: Source,
    pub chip: Option<Chip>,
    pub addr: u8,
    pub input_ma: u32,
    pub charge_ma: u32,
    pub vreg_mv: u32,
    pub status: u8,
    pub fault: u8,
    pub status2: u8,
    pub rewrites: u32,
}

impl Report {
    /// Two 32-bit words packed into `POWER_INFO` tail.
    pub fn words(&self) -> [u32; 2] {
        [
            self.state & 0xf
                | (self.source as u32) << 4
                | self.chip.map_or(0, |c| c as u32) << 8
                | (self.input_ma / 100).min(0xff) << 12
                | (self.charge_ma / 20).min(0xff) << 20,
            self.vreg_mv & 0xffff | u32::from(self.status) << 16 | u32::from(self.fault) << 24,
        ]
    }
}

/// The phone runs from its battery with the cable in (the charger's input at
/// high impedance), so that its draw can be measured over that cable: for a
/// bounded time, never on a low battery, and ended by the charger's own 40 s
/// watchdog should Power stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OnBattery {
    seen: u32,
    until: u64,
}

/// The longest one request lasts, and the charge (percent) below which none does.
pub const ON_BATTERY_MAX_S: u32 = 7200;
pub const ON_BATTERY_MIN_PERCENT: i32 = 20;

impl OnBattery {
    pub const fn new() -> Self {
        Self { seen: 0, until: 0 }
    }
    /// `ask`: a count in the high half that is new for each request, and the
    /// seconds asked for (0 ends one). The seconds left, 0 when there is none.
    pub fn left(&mut self, ask: u32, percent: i32, now: u64) -> u32 {
        if ask != self.seen {
            self.seen = ask;
            let s = (ask & 0xffff).min(ON_BATTERY_MAX_S);
            self.until = if s == 0 { 0 } else { now + u64::from(s) * 1000 };
        }
        if percent < ON_BATTERY_MIN_PERCENT {
            self.until = 0;
        }
        (self.until.saturating_sub(now)).div_ceil(1000) as u32
    }
}

/// Managed registers `(reg, mask, value)` for a tick.
fn wanted(chip: Chip, enable: bool, input_ma: u32, ichg: u8, warm_v: bool, hiz: bool) -> [(u8, u8, u8); 7] {
    // EN_HIZ, bit 7 of the input register on both families.
    let hiz = u8::from(hiz) << 7;
    match chip.family() {
        Family::Sgm25601 => {
            let iindpm = ((input_ma.clamp(100, 3200) - 100) / 100) as u8;
            let vreg = if warm_v { SGM_VREG_WARM_CODE } else { SGM_VREG_CODE };
            let vindpm = (OVP_6V5 << 6) | (((VINDPM_MV - 3900) / 100) as u8);
            [
                // EN_HIZ, IINDPM 4:0
                (SGM_REG_INPUT, 0x80 | 0x1f, hiz | iindpm),
                // OTG=0, CHG_CONFIG=enable
                (SGM_REG_CONTROL, 0x20 | 0x10, if enable { 0x10 } else { 0 }),
                // ICHG 5:0
                (SGM_REG_ICHG, 0x3f, ichg),
                // IPRECHG 7:4 | ITERM 3:0
                (SGM_REG_SMALL, 0xff, chip.small_reg()),
                // VREG 7:3, VRECHG=0 (100 mV)
                (SGM_REG_VREG, 0xf8 | 0x01, vreg << 3),
                // EN_TERM=1, WATCHDOG=40s (01), EN_TIMER=0
                (SGM_REG_TIMER, 0x80 | 0x30 | 0x08, 0x80 | (WATCHDOG_40S << 4)),
                // OVP=6.5V, VINDPM=4.6V
                (SGM_REG_VINDPM, 0xc0 | 0x0f, vindpm),
            ]
        }
        Family::Bq2589x => {
            let iinlim = ((input_ma.clamp(100, 3000) - 100) / 50) as u8;
            let vreg = if warm_v { BQ_VREG_WARM_CODE } else { BQ_VREG_CODE };
            let vindpm = 0x80 | (((VINDPM_MV - 2600) / 100) as u8);
            [
                // EN_HIZ, EN_ILIM=0 (use I2C IINLIM), IINLIM 5:0
                (BQ_REG_INPUT, 0xff, hiz | iinlim),
                // OTG_CONFIG=0, CHG_CONFIG=enable
                (BQ_REG_CONTROL, 0x20 | 0x10, if enable { 0x10 } else { 0 }),
                // ICHG 6:0
                (BQ_REG_ICHG, 0x7f, ichg),
                // IPRECHG 7:4 | ITERM 3:0
                (BQ_REG_SMALL, 0xff, chip.small_reg()),
                // VREG 7:2, VRECHG=0 (100 mV)
                (BQ_REG_VREG, 0xfc | 0x01, vreg << 2),
                // EN_TERM=1, WATCHDOG=40s (01), EN_TIMER=0
                (BQ_REG_TIMER, 0x80 | 0x30 | 0x08, 0x80 | (WATCHDOG_40S << 4)),
                // FORCE_VINDPM=1 (absolute), VINDPM=4.6V
                (BQ_REG_VINDPM, 0xff, vindpm),
            ]
        }
    }
}

/// Candidate probe table entry: `(i2c_addr, is_bq2589x)`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Candidate {
    pub addr: u8,
    pub bq2589x: bool,
}

pub const FOGONA_CANDIDATES: [Candidate; 2] = [
    Candidate { addr: 0x3b, bq2589x: false }, // SGM41542 / SGM41543D
    Candidate { addr: 0x6a, bq2589x: true },  // BQ25890 / SC89890H
];

pub struct Charger {
    chip: Option<(Chip, u8)>,
    probed_at: Option<u64>,
    raw_id: u32,
    typec: TypecChip,
    raw_typec_id: u32,
    typec_ma: u32,
    plugged_since: Option<u64>,
    host: bool,
    hiz: bool,
    zone: Option<TempZone>,
    last: Report,
}

impl Charger {
    pub const fn new() -> Self {
        Self {
            chip: None,
            probed_at: None,
            raw_id: 0,
            typec: TypecChip::Unknown,
            raw_typec_id: 0,
            typec_ma: 0,
            plugged_since: None,
            host: false,
            hiz: false,
            zone: None,
            last: Report {
                state: STATE_NONE,
                source: Source::None,
                chip: None,
                addr: 0,
                input_ma: 0,
                charge_ma: 0,
                vreg_mv: 0,
                status: 0,
                fault: 0,
                status2: 0,
                rewrites: 0,
            },
        }
    }

    pub fn usb_host(&mut self, configured: bool) {
        self.host = configured;
    }

    /// The input at high impedance: the phone runs from its battery (`OnBattery`).
    pub fn on_battery(&mut self, on: bool) {
        self.hiz = on;
    }

    /// Raw `(addr << 8) | id_reg` of the detected charger, or 0 if none found.
    pub fn raw_id(&self) -> u32 {
        self.raw_id
    }

    /// Raw `(addr << 8) | id_reg` of the detected Type-C CC controller, or 0 if absent.
    pub fn raw_typec_id(&self) -> u32 {
        self.raw_typec_id
    }

    /// Last Type-C CC advertised sink current in mA (500 / 1500 / 3000), or 0 if unavailable.
    pub fn typec_ma(&self) -> u32 {
        self.typec_ma
    }

    pub fn last(&self) -> Report {
        self.last
    }

    /// Read Type-C CC `Rp` advertised sink current from AW35616 @ 0x60 or SGM7220 @ 0x47.
    /// Reads only pure status registers (never touches clear-on-read INT registers).
    fn read_typec_ma(&mut self, bus: &mut impl Bus) -> u32 {
        if self.typec == TypecChip::Unknown {
            if let Some(id) = bus.read(AW35616_ADDR, AW35616_REG_DEV_ID).filter(|&v| (v & 0x07) == 0x06) {
                self.typec = TypecChip::Aw35616;
                self.raw_typec_id = (u32::from(AW35616_ADDR) << 8) | u32::from(id);
            } else if let Some(rev) = bus.read(SGM7220_ADDR, SGM7220_REG_REV) {
                self.typec = TypecChip::Sgm7220;
                self.raw_typec_id = (u32::from(SGM7220_ADDR) << 8) | u32::from(rev);
            } else {
                self.typec = TypecChip::Absent;
            }
        }
        let ma = match self.typec {
            TypecChip::Aw35616 => match bus.read(AW35616_ADDR, AW35616_REG_STATUS) {
                Some(st) if (st >> 2) & 0x07 == 1 => match (st >> 5) & 0x03 {
                    3 => MAX_INPUT_MA,
                    2 => CDP_MA,
                    1 => USB_MA,
                    _ => 0,
                },
                _ => 0,
            },
            TypecChip::Sgm7220 => match bus.read(SGM7220_ADDR, SGM7220_REG_MOD) {
                Some(m) => match (m >> 4) & 0x03 {
                    3 => MAX_INPUT_MA,
                    1 => CDP_MA,
                    _ => USB_MA,
                },
                None => 0,
            },
            TypecChip::Unknown | TypecChip::Absent => 0,
        };
        self.typec_ma = ma;
        ma
    }

    fn probe(&mut self, bus: &mut impl Bus, candidates: &[Candidate], now: u64) -> Option<(Chip, u8)> {
        if self.chip.is_some() {
            return self.chip;
        }
        if self.probed_at.is_some_and(|t| now.saturating_sub(t) < PROBE_RETRY_MS) {
            return None;
        }
        self.probed_at = Some(now);
        for &c in candidates {
            if c.bq2589x {
                if let Some(id) = bus.read(c.addr, BQ_REG_ID) {
                    if let Some(chip) = Chip::from_bq2589x_id(id) {
                        self.raw_id = (u32::from(c.addr) << 8) | u32::from(id);
                        self.chip = Some((chip, c.addr));
                        return self.chip;
                    }
                }
            } else if let Some(id) = bus.read(c.addr, SGM_REG_ID) {
                let vendor = if (id >> 3) & 0xf == 2 {
                    bus.read(c.addr, SGM_REG_VENDOR)
                } else {
                    None
                };
                if let Some(chip) = Chip::from_sgm_id(id, vendor) {
                    self.raw_id = (u32::from(c.addr) << 8) | u32::from(id);
                    self.chip = Some((chip, c.addr));
                    return self.chip;
                }
            }
        }
        None
    }

    fn keep(&mut self, bus: &mut impl Bus, addr: u8, reg: u8, mask: u8, value: u8) -> bool {
        let Some(old) = bus.read(addr, reg) else { return false };
        if old & mask == value & mask {
            return true;
        }
        self.last.rewrites = self.last.rewrites.wrapping_add(1);
        bus.write(addr, reg, (old & !mask) | (value & mask)).is_some()
            && bus.read(addr, reg).is_some_and(|v| v & mask == value & mask)
    }

    /// Run one 1 s housekeeping pass against `candidates`.
    pub fn tick(
        &mut self,
        bus: &mut impl Bus,
        candidates: &[Candidate],
        battery_mc: Option<i32>,
        now: u64,
    ) -> Report {
        let rewrites = self.last.rewrites;
        let Some((chip, addr)) = self.probe(bus, candidates, now) else {
            self.last = Report { rewrites, ..Report::default() };
            return self.last;
        };
        let mut r = Report { chip: Some(chip), addr, rewrites, ..Report::default() };

        let (r_status, r_fault, r_vbus, r_ctrl) = match chip.family() {
            Family::Sgm25601 => (SGM_REG_STATUS, SGM_REG_FAULT, SGM_REG_STATUS2, SGM_REG_CONTROL),
            Family::Bq2589x => (BQ_REG_STATUS, BQ_REG_FAULT, BQ_REG_VBUS, BQ_REG_CONTROL),
        };
        let (Some(status), Some(fault), Some(status2)) = (
            bus.read(addr, r_status),
            bus.read(addr, r_fault),
            bus.read(addr, r_vbus),
        ) else {
            r.state = STATE_FAULT;
            self.last = r;
            return r;
        };
        r.status = status;
        r.fault = fault;
        r.status2 = status2;

        // PG_STAT (bit 2) or VBUS_GD (bit 7) — identical bit positions on both families.
        let plugged = (status & 0x04 != 0) || (status2 & 0x80 != 0);
        if !plugged {
            self.plugged_since = None;
            self.host = false;
            self.typec_ma = 0;
        } else if self.plugged_since.is_none() {
            self.plugged_since = Some(now);
        }
        r.source = match self.plugged_since {
            None => Source::None,
            Some(_) if self.host => Source::Usb,
            Some(t) if now.saturating_sub(t) < ENUMERATE_MS => Source::Pending,
            Some(_) => Source::Adapter,
        };
        let typec_ma = if plugged { self.read_typec_ma(bus) } else { 0 };
        let bc12_ma = if !plugged {
            0
        } else {
            let vbus_stat = (status >> 5) & 0x07;
            match chip.family() {
                // BQ2589x / SC89890H REG0B[7:5]: 2=CDP (1.5A), 3=DCP (2A), 4=HVDCP (2A).
                Family::Bq2589x => match vbus_stat {
                    2 => CDP_MA,
                    3 | 4 => ADAPTER_MA,
                    _ => 0,
                },
                // SGM4154x / BQ25601 REG08[7:5]: 2=CDP (1.5A), 3=Adapter/DCP (2A).
                Family::Sgm25601 => match vbus_stat {
                    2 => CDP_MA,
                    3 => ADAPTER_MA,
                    _ => 0,
                },
            }
        };
        let fallback_ma = if r.source == Source::Adapter { ADAPTER_MA } else { USB_MA };
        r.input_ma = typec_ma.max(bc12_ma).max(fallback_ma).min(MAX_INPUT_MA);

        self.zone = battery_mc.map(|mc| TempZone::next(self.zone, mc));
        let limits = self.zone.and_then(TempZone::limits);
        let (ichg_ma, warm_v) = limits.unwrap_or((0, false));
        let (ichg_code, charge_ma) = chip.ichg(ichg_ma);
        r.charge_ma = if limits.is_some() { charge_ma } else { 0 };
        r.vreg_mv = if warm_v {
            VREG_WARM_MV
        } else if chip.family() == Family::Bq2589x {
            VREG_BQ_MV
        } else {
            VREG_SGM_MV
        };

        let mut ok = true;
        for (reg, mask, value) in wanted(chip, limits.is_some(), r.input_ma, ichg_code, warm_v, self.hiz) {
            ok &= self.keep(bus, addr, reg, mask, value);
        }
        // Kick the 40 s hardware watchdog (WD_RST bit 6 on both families; self-clears to 0).
        ok &= bus
            .read(addr, r_ctrl)
            .is_some_and(|v| bus.write(addr, r_ctrl, v | 0x40).is_some());
        r.rewrites = self.last.rewrites;

        // Critical fault bits (CHRG_FAULT 5:4, BAT_FAULT 3) share the exact mask 0x38 on both families.
        r.state = if !ok || fault & 0x38 != 0 {
            STATE_FAULT
        } else if !plugged {
            STATE_UNPLUGGED
        } else if battery_mc.is_none() {
            STATE_NO_TEMPERATURE
        } else if self.zone == Some(TempZone::Hot) {
            STATE_HOT
        } else if self.zone == Some(TempZone::Cold) {
            STATE_COLD
        } else {
            // CHRG_STAT bits 4:3 share identical encoding (1=pre, 2=fast, 3=done) on both families.
            match (status >> 3) & 3 {
                1 | 2 => STATE_CHARGING,
                3 => STATE_FULL,
                _ => STATE_IDLE,
            }
        };
        self.last = r;
        r
    }
}

impl Default for Charger {
    fn default() -> Self {
        Self::new()
    }
}

pub fn state_name(state: u32) -> &'static str {
    match state {
        STATE_UNPLUGGED => "unplugged",
        STATE_CHARGING => "charging",
        STATE_FULL => "full",
        STATE_HOT => "too-hot",
        STATE_COLD => "too-cold",
        STATE_NO_TEMPERATURE => "no-temperature",
        STATE_FAULT => "fault",
        STATE_IDLE => "not-charging",
        _ => "none",
    }
}

pub fn source_name(source: u32) -> &'static str {
    match source {
        1 => "usb",
        2 => "adapter",
        3 => "detecting",
        _ => "none",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The input goes to high impedance for as long as asked, on either family, and comes
    /// back by itself, on a low battery, or when told.
    #[test]
    fn on_battery_is_bounded_and_ends_by_itself() {
        let mut o = OnBattery::new();
        assert_eq!(o.left(0, 80, 5_000), 0, "nothing asked");
        assert_eq!(o.left(1 << 16 | 60, 80, 5_000), 60);
        assert_eq!(o.left(1 << 16 | 60, 80, 64_500), 1);
        assert_eq!(o.left(1 << 16 | 60, 80, 65_000), 0);
        assert_eq!(o.left(1 << 16 | 60, 80, 99_000), 0, "the same ask is not a new one");
        assert_eq!(o.left(2 << 16 | 0xffff, 80, 100_000), ON_BATTERY_MAX_S);
        assert_eq!(o.left(2 << 16 | 0xffff, 19, 101_000), 0, "a low battery");
        assert_eq!(o.left(2 << 16 | 0xffff, 80, 102_000), 0, "and not again when it reads higher");
        assert_eq!((o.left(3 << 16 | 60, 80, 0), o.left(4 << 16, 80, 1)), (60, 0), "told to end");
        for (mut b, reg) in [(FakeBus::sgm41542(), SGM_REG_INPUT), (FakeBus::bq25890(), BQ_REG_INPUT)] {
            let mut c = Charger::new();
            for (n, on) in [false, true, true, false].into_iter().enumerate() {
                c.on_battery(on);
                c.tick(&mut b, &FOGONA_CANDIDATES, Some(25_000), n as u64 * 1000);
                assert_eq!(b.regs[reg as usize] >> 7 == 1, on, "{n}");
            }
        }
    }

    struct FakeBus {
        addr: u8,
        regs: [u8; 32],
        typec: Option<(u8, u8, u8, u8)>, // (addr, id_reg, id_val, status_val)
        wdt_kicks: u32,
        fail_writes: bool,
    }

    impl FakeBus {
        fn sgm41542() -> Self {
            let mut b = Self { addr: 0x3b, regs: [0; 32], typec: None, wdt_kicks: 0, fail_writes: false };
            b.regs[SGM_REG_ID as usize] = 0x68; // PN = 0xD (SGM41542)
            b.regs[SGM_REG_STATUS as usize] = 0x14; // PG=1, CHRG_STAT=2 (fast charge)
            b.regs[SGM_REG_STATUS2 as usize] = 0x80; // VBUS_GD=1
            b
        }
        fn bq25890() -> Self {
            let mut b = Self { addr: 0x6a, regs: [0; 32], typec: None, wdt_kicks: 0, fail_writes: false };
            b.regs[BQ_REG_ID as usize] = (3 << 3) | 1; // PN = 3 (BQ25890)
            b.regs[BQ_REG_STATUS as usize] = 0x14; // PG=1, CHRG_STAT=2 (fast charge)
            b.regs[BQ_REG_VBUS as usize] = 0x80; // VBUS_GD=1
            b
        }
        fn sc89890h() -> Self {
            let mut b = Self { addr: 0x6a, regs: [0; 32], typec: None, wdt_kicks: 0, fail_writes: false };
            b.regs[BQ_REG_ID as usize] = 4 << 3; // PN = 4 (SC89890H)
            b.regs[BQ_REG_STATUS as usize] = 0x14;
            b.regs[BQ_REG_VBUS as usize] = 0x80;
            b
        }
    }

    impl Bus for FakeBus {
        fn read(&mut self, addr: u8, reg: u8) -> Option<u8> {
            if let Some((ta, id_reg, id_val, st_val)) = self.typec {
                if addr == ta {
                    if reg == id_reg {
                        return Some(id_val);
                    }
                    if (ta == AW35616_ADDR && reg == AW35616_REG_STATUS)
                        || (ta == SGM7220_ADDR && reg == SGM7220_REG_MOD)
                    {
                        return Some(st_val);
                    }
                    return None;
                }
            }
            (addr == self.addr && (reg as usize) < self.regs.len()).then(|| self.regs[reg as usize])
        }
        fn write(&mut self, addr: u8, reg: u8, value: u8) -> Option<()> {
            if self.fail_writes || addr != self.addr || (reg as usize) >= self.regs.len() {
                return None;
            }
            let ctrl = if addr == 0x6a { BQ_REG_CONTROL } else { SGM_REG_CONTROL };
            if reg == ctrl && value & 0x40 != 0 {
                self.wdt_kicks += 1;
                self.regs[reg as usize] = value & !0x40;
            } else {
                self.regs[reg as usize] = value;
            }
            Some(())
        }
    }

    #[test]
    fn probes_sgm41542_and_drives_usb_then_adapter() {
        let mut bus = FakeBus::sgm41542();
        let mut c = Charger::new();
        let r0 = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(28_000), 1_000);
        assert_eq!(r0.chip, Some(Chip::Sgm41542));
        assert_eq!(r0.addr, 0x3b);
        assert_eq!(r0.state, STATE_CHARGING);
        assert_eq!(r0.source, Source::Pending);
        assert_eq!(r0.input_ma, 500);
        assert_eq!(r0.charge_ma, 3000);
        assert_eq!(r0.vreg_mv, 4432);
        assert_eq!(bus.regs[SGM_REG_INPUT as usize] & 0x1f, 4); // 500 mA
        assert_eq!(bus.regs[SGM_REG_CONTROL as usize] & 0x10, 0x10);
        assert_eq!(bus.wdt_kicks, 1);

        // No USB host after 10s -> rises to 2 A wall adapter.
        let r1 = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(28_000), 12_000);
        assert_eq!(r1.source, Source::Adapter);
        assert_eq!(r1.input_ma, 2000);
        assert_eq!(bus.regs[SGM_REG_INPUT as usize] & 0x1f, 19); // 2000 mA

        // USB host enumerates -> drops back to 500 mA.
        c.usb_host(true);
        let r2 = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(28_000), 13_000);
        assert_eq!(r2.source, Source::Usb);
        assert_eq!(r2.input_ma, 500);
        assert_eq!(bus.regs[SGM_REG_INPUT as usize] & 0x1f, 4);
    }

    #[test]
    fn probes_bq25890_and_sc89890h_at_0x6a() {
        for (mut bus, expected_chip, expected_ichg) in [
            (FakeBus::bq25890(), Chip::Bq25890, 2944u32),
            (FakeBus::sc89890h(), Chip::Sc89890h, 3000u32),
        ] {
            let mut c = Charger::new();
            c.usb_host(true);
            let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(25_000), 1_000);
            assert_eq!(r.chip, Some(expected_chip));
            assert_eq!(r.addr, 0x6a);
            assert_eq!(r.state, STATE_CHARGING);
            assert_eq!(r.source, Source::Usb);
            assert_eq!(r.input_ma, 500);
            assert_eq!(r.charge_ma, expected_ichg);
            assert_eq!(r.vreg_mv, 4448);
            assert_eq!(bus.regs[BQ_REG_INPUT as usize], 8); // EN_HIZ=0, EN_ILIM=0, 500 mA
            assert_eq!(bus.regs[BQ_REG_CONTROL as usize] & 0x10, 0x10);
            assert_eq!(bus.regs[BQ_REG_VREG as usize] >> 2, 38); // 4448 mV
            assert_eq!(bus.regs[BQ_REG_VINDPM as usize], 0x93); // FORCE_VINDPM + 4.5V
            assert_eq!(bus.wdt_kicks, 1);
        }
    }

    #[test]
    fn typec_cc_rp_and_bc12_scale_input_current() {
        // AW35616 Sink with Rp=1.5A (plug_st=1 << 2, snk_cur_md=2 << 5 -> 0x44) on USB host.
        let mut bus = FakeBus::sc89890h();
        bus.typec = Some((AW35616_ADDR, AW35616_REG_DEV_ID, 0x06, 0x80 | (2 << 5) | (1 << 2) | 1));
        let mut c = Charger::new();
        c.usb_host(true);
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(28_000), 1_000);
        assert_eq!(r.input_ma, 1500);
        assert_eq!(c.typec_ma(), 1500);
        assert_eq!(bus.regs[BQ_REG_INPUT as usize], 28); // 100 + 28*50 = 1500 mA

        // AW35616 Sink with Rp=3.0A (snk_cur_md=3 << 5) -> full 3000 mA (15 W)!
        bus.typec = Some((AW35616_ADDR, AW35616_REG_DEV_ID, 0x06, 0x80 | (3 << 5) | (1 << 2) | 1));
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(28_000), 2_000);
        assert_eq!(r.input_ma, 3000);
        assert_eq!(bus.regs[BQ_REG_INPUT as usize], 58); // 100 + 58*50 = 3000 mA

        // SGM7220 with Rp=3.0A (REG_MOD bits 5:4 = 3) -> full 3000 mA!
        let mut bus2 = FakeBus::sc89890h();
        bus2.typec = Some((SGM7220_ADDR, SGM7220_REG_REV, 0x01, 3 << 4));
        let mut c2 = Charger::new();
        c2.usb_host(true);
        let r2 = c2.tick(&mut bus2, &FOGONA_CANDIDATES, Some(28_000), 1_000);
        assert_eq!(r2.input_ma, 3000);
        assert_eq!(c2.typec_ma(), 3000);

        // Legacy USB-A cable (no Type-C Rp > 500) on BC1.2 CDP (VBUS_STAT=2) -> 1500 mA.
        let mut bus3 = FakeBus::sc89890h();
        bus3.regs[BQ_REG_STATUS as usize] = (2 << 5) | 0x14;
        let mut c3 = Charger::new();
        c3.usb_host(true);
        let r3 = c3.tick(&mut bus3, &FOGONA_CANDIDATES, Some(28_000), 1_000);
        assert_eq!(r3.input_ma, 1500);
    }

    #[test]
    fn thermal_zones_and_missing_temp_disable_charging() {
        let mut bus = FakeBus::sgm41542();
        let mut c = Charger::new();

        // Missing temperature must disable CHG_CONFIG.
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, None, 1_000);
        assert_eq!(r.state, STATE_NO_TEMPERATURE);
        assert_eq!(bus.regs[SGM_REG_CONTROL as usize] & 0x10, 0);

        // Warm zone (46 C): 4.208 V, 1200 mA.
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(46_000), 2_000);
        assert_eq!(r.state, STATE_CHARGING);
        assert_eq!(r.vreg_mv, 4208);
        assert_eq!(r.charge_ma, 1200);

        // Hot zone (51 C): charging off.
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(51_000), 3_000);
        assert_eq!(r.state, STATE_HOT);
        assert_eq!(bus.regs[SGM_REG_CONTROL as usize] & 0x10, 0);

        // Hysteresis: 48 C stays hot (needs <= 47 C = 50 - 3 C).
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(48_000), 4_000);
        assert_eq!(r.state, STATE_HOT);

        // 46.5 C resumes warm charging.
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(46_500), 5_000);
        assert_eq!(r.state, STATE_CHARGING);
        assert_eq!(r.vreg_mv, 4208);

        // Cold zone (-1 C): charging off.
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(-1_000), 6_000);
        assert_eq!(r.state, STATE_COLD);
        assert_eq!(bus.regs[SGM_REG_CONTROL as usize] & 0x10, 0);
    }

    #[test]
    fn fault_and_unplugged_states_and_word_packing() {
        let mut bus = FakeBus::bq25890();
        let mut c = Charger::new();
        bus.regs[BQ_REG_STATUS as usize] = 0x1c; // PG=1, CHRG_STAT=3 (full)
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(26_000), 1_000);
        assert_eq!(r.state, STATE_FULL);
        let words = r.words();
        assert_eq!(words[0] & 0xf, STATE_FULL);
        assert_eq!((words[0] >> 8) & 0xf, Chip::Bq25890 as u32);
        assert_eq!(words[1] & 0xffff, 4448);

        // Unplug clears PG and VBUS_GD.
        bus.regs[BQ_REG_STATUS as usize] = 0;
        bus.regs[BQ_REG_VBUS as usize] = 0;
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(26_000), 2_000);
        assert_eq!(r.state, STATE_UNPLUGGED);
        assert_eq!(r.source, Source::None);

        // Critical fault bit triggers STATE_FAULT.
        bus.regs[BQ_REG_FAULT as usize] = 0x10; // CHRG_FAULT input
        let r = c.tick(&mut bus, &FOGONA_CANDIDATES, Some(26_000), 3_000);
        assert_eq!(r.state, STATE_FAULT);
    }
}
