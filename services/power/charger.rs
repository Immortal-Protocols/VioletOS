//! The battery charger: a TI BQ25601 or one of the register-compatible
//! parts Motorola fits in its place (SGM41511, SGM41513, SGM41542, ETA6953,
//! SY6974), on I2C. The decisions and the register encodings are here and
//! touch no hardware: the board gives a `Bus` (one register read or write)
//! and the battery's temperature, and is told what to show. Tested on the
//! host (`make test-unit`, and tests/integration/scenarios/power.rs against
//! a model of the chip's registers).
//!
//! What it does each tick (Power's housekeeping second):
//! - keeps the charger's settings where they should be, rewriting any that
//!   differ (after the chip's watchdog has reset them, or anything else);
//! - kicks the chip's watchdog (40 s), so if Power stops the chip goes back
//!   to its own defaults (4.208 V, charging on) instead of holding whatever
//!   was last written;
//! - picks the input current limit by the source: 500 mA until a USB host is
//!   known, the host's 500 mA (USB 2.0) once one has configured the phone,
//!   and 2 A for a source that has not enumerated ten seconds after it
//!   appeared (a wall charger: a DCP has D+ and D- shorted and never
//!   enumerates); the chip's input voltage regulation (4.6 V) holds back the
//!   current from a source that cannot give it;
//! - picks the charge current and voltage by the battery's temperature, as
//!   Motorola's charger does (zones below), and stops charging below 0 °C,
//!   above 50 °C, or with no temperature reading;
//! - leaves termination (60 mA) and recharge (100 mV below the voltage) to the
//!   chip, and reports a finished charge as `FULL`.

/// One register of the charger: the I2C edge the board provides.
pub trait Bus {
    fn read(&mut self, reg: u8) -> Option<u8>;
    fn write(&mut self, reg: u8, value: u8) -> Option<()>;
}

/// Which part answered (REG0B's part number, and REG0C for the SGM41511).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chip {
    /// Part number 2: TI's BQ25601 and the ETA6953, which copies it.
    Bq25601 = 1,
    Sgm41511 = 2,
    Sgm41513 = 3,
    Sgm41542 = 4,
    Sy6974 = 5,
}

impl Chip {
    /// REG0B's part number (bits 6:3) and REG0C, as Motorola's
    /// bq2560x_charger.c tells them apart. None: a part it does not name,
    /// which is not driven.
    pub fn from_id(reg0b: u8, reg0c: Option<u8>) -> Option<Chip> {
        match (reg0b >> 3) & 0xf {
            0x2 if reg0c == Some(0xff) => Some(Chip::Sgm41511),
            0x2 => Some(Chip::Bq25601),
            0x0 => Some(Chip::Sgm41513),
            0xd => Some(Chip::Sgm41542),
            0x9 => Some(Chip::Sy6974),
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
        }
    }
    /// The fast-charge current code (REG02 bits 5:0) for at most `ma`, and
    /// what it gives. The SGM41513's steps grow with the current; the
    /// others step 60 mA.
    pub fn ichg(self, ma: u32) -> (u8, u32) {
        if self == Chip::Sgm41513 {
            // (first code, its mA, step) per range, from the SGM41513's table.
            const RANGES: [(u8, u32, u32); 6] = [(0, 0, 5), (8, 40, 10), (15, 110, 20), (23, 270, 30), (32, 540, 60), (48, 1500, 120)];
            let ma = ma.min(2940);
            let &(code, base, step) = RANGES.iter().rev().find(|r| ma >= r.1).unwrap_or(&RANGES[0]);
            let n = (ma - base) / step;
            return (code + n as u8, base + n * step);
        }
        let n = ma.min(3000) / 60;
        (n as u8, n * 60)
    }
    /// The pre-charge or termination current code (a REG03 nibble) for at
    /// most `ma` (60 mA at least).
    pub fn small_current(self, ma: u32) -> u8 {
        if self == Chip::Sgm41513 {
            const TABLE: [u32; 16] = [5, 10, 15, 20, 30, 40, 50, 60, 80, 100, 120, 140, 160, 180, 200, 240];
            return TABLE.iter().rposition(|&t| t <= ma).unwrap_or(0) as u8;
        }
        (ma.clamp(60, 960) / 60 - 1) as u8
    }
}

// The registers (the BQ25601's map; Motorola's bq2560x_reg.h).
pub const REG_INPUT: u8 = 0x00; // EN_HIZ 7, STAT pin 6:5, IINDPM 4:0 (100 mA + 100 mA a step)
pub const REG_CONTROL: u8 = 0x01; // WD_RST 6, OTG 5, CHG_CONFIG 4
pub const REG_ICHG: u8 = 0x02; // 5:0
pub const REG_SMALL: u8 = 0x03; // IPRECHG 7:4, ITERM 3:0
pub const REG_VREG: u8 = 0x04; // VREG 7:3 (3856 mV + 32 mV a step), top-off 2:1, VRECHG 0
pub const REG_TIMER: u8 = 0x05; // EN_TERM 7, WATCHDOG 5:4, EN_TIMER 3
pub const REG_VINDPM: u8 = 0x06; // OVP 7:6, BOOSTV 5:4, VINDPM 3:0 (3900 mV + 100 mV a step)
pub const REG_STATUS: u8 = 0x08; // VBUS_STAT 7:5, CHRG_STAT 4:3, PG 2, THERM 1, VSYS 0
pub const REG_FAULT: u8 = 0x09; // WATCHDOG 7, BOOST 6, CHRG 5:4, BAT 3, NTC 2:0
pub const REG_STATUS2: u8 = 0x0a; // VBUS_GD 7, VINDPM 6, IINDPM 5
pub const REG_ID: u8 = 0x0b;
pub const REG_VENDOR: u8 = 0x0c;

/// Pre-charge and termination currents, input voltage regulation and the
/// input over-voltage limit: Motorola's device tree for this phone
/// (mt6765-ellis-common-overlay.dtsi, `ti,bq2560x,*`).
pub const PRECHARGE_MA: u32 = 240;
pub const TERMINATION_MA: u32 = 60;
pub const VINDPM_MV: u32 = 4600;
/// OVP code 1: 6.5 V.
pub const OVP_6V5: u8 = 1;
/// The charge voltage: 4.35 V (VREG code 15, the BQ25601's and SGM4151x's
/// special 4.352 V value; Motorola charges this 4.4 V cell to 4.4 V).
pub const VREG_CODE: u8 = 15;
pub const VREG_MV: u32 = 4352;
/// Between 45 and 50 °C: 4.208 V (code 11), as Motorola's charger stops at
/// 4.2 V there.
pub const VREG_WARM_CODE: u8 = 11;
pub const VREG_WARM_MV: u32 = 4208;
/// Input current limits.
pub const USB_MA: u32 = 500;
pub const ADAPTER_MA: u32 = 2000;
/// How long a source may take to enumerate before it is taken for a charger.
pub const ENUMERATE_MS: u64 = 10_000;
/// The watchdog code: 40 s.
pub const WATCHDOG_40S: u8 = 1;

/// Where the battery's temperature puts the charge: Motorola's zones for
/// this phone (`mmi,mmi-temp-zones`, `max_charge_temperature`), simplified:
/// below 0 °C off; 0 to 15 °C 800 mA; 15 to 45 °C 2 A; 45 to 50 °C 1 A to
/// 4.208 V; above 50 °C off. A zone is left for a warmer or colder one at
/// once, and for one closer to the middle only `HYSTERESIS_MC` past the edge.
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
    /// The zone at `mc`, coming from `from`.
    pub fn next(from: Option<TempZone>, mc: i32) -> TempZone {
        let raw = TempZone::raw(mc);
        let Some(from) = from else { return raw };
        // Closer to the middle (not past it) only past the edge by the hysteresis.
        let toward_middle = (from < TempZone::Normal && raw > from && raw <= TempZone::Normal)
            || (from > TempZone::Normal && raw < from && raw >= TempZone::Normal);
        if !toward_middle {
            return raw;
        }
        let shifted = if from < TempZone::Normal { mc - HYSTERESIS_MC } else { mc + HYSTERESIS_MC };
        let r = TempZone::raw(shifted);
        // Never further from the middle than where it was.
        if from < TempZone::Normal { r.max(from) } else { r.min(from) }
    }
    /// The charge current (mA) and voltage code here; None: no charging.
    pub fn limits(self) -> Option<(u32, u8)> {
        match self {
            TempZone::Cold | TempZone::Hot => None,
            TempZone::Cool => Some((800, VREG_CODE)),
            TempZone::Normal => Some((2000, VREG_CODE)),
            TempZone::Warm => Some((1000, VREG_WARM_CODE)),
        }
    }
}

/// What the input is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source {
    #[default]
    None = 0,
    /// A USB host has configured the phone.
    Usb = 1,
    /// Nothing enumerated in `ENUMERATE_MS`: a wall charger.
    Adapter = 2,
    /// Power is present and has not enumerated yet.
    Pending = 3,
}

/// The charge state shown to the user (POWER_CHARGE_* in runtime/protocol.rs).
pub const STATE_NONE: u32 = 0; // no charger is driven (none found, or not this board)
pub const STATE_UNPLUGGED: u32 = 1;
pub const STATE_CHARGING: u32 = 2;
pub const STATE_FULL: u32 = 3;
pub const STATE_HOT: u32 = 4;
pub const STATE_COLD: u32 = 5;
pub const STATE_NO_TEMPERATURE: u32 = 6;
pub const STATE_FAULT: u32 = 7;
/// Plugged in and allowed to charge, but the chip is not charging (the
/// source cannot carry the phone, or the chip is between charges).
pub const STATE_IDLE: u32 = 8;

/// What the charger did and saw on the last tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Report {
    pub state: u32,
    pub source: Source,
    pub chip: Option<Chip>,
    pub input_ma: u32,
    pub charge_ma: u32,
    pub vreg_mv: u32,
    /// Raw REG08, REG09 (the faults since the last read), REG0A.
    pub status: u8,
    pub fault: u8,
    pub status2: u8,
    /// Registers rewritten because they read back different, ever.
    pub rewrites: u32,
}

impl Report {
    /// The two words of POWER_INFO's tail: state 3:0, source 7:4, chip
    /// 11:8, input limit / 100 mA 19:12, charge current / 20 mA 27:20; then
    /// the voltage in mV 15:0, REG08 23:16, REG09 31:24.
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

/// The values a tick wants in the registers it manages: (register, mask, value).
fn wanted(chip: Chip, enable: bool, input_ma: u32, ichg: u8, vreg: u8) -> [(u8, u8, u8); 6] {
    let iindpm = ((input_ma.clamp(100, 3200) - 100) / 100) as u8;
    [
        // Out of high impedance; the input limit.
        (REG_INPUT, 0x80 | 0x1f, iindpm),
        // OTG off, charging on or off (WD_RST is written separately).
        (REG_CONTROL, 0x20 | 0x10, if enable { 0x10 } else { 0 }),
        (REG_ICHG, 0x3f, ichg),
        (REG_SMALL, 0xff, chip.small_current(PRECHARGE_MA) << 4 | chip.small_current(TERMINATION_MA)),
        // The voltage; recharge 100 mV below it (VRECHG 0).
        (REG_VREG, 0xf8 | 0x01, vreg << 3),
        // Termination on, watchdog 40 s, safety timer off (as Motorola's
        // driver: Power watches the charge instead).
        (REG_TIMER, 0x80 | 0x30 | 0x08, 0x80 | WATCHDOG_40S << 4),
    ]
}
const VINDPM_FIELD: (u8, u8) = (0xc0 | 0x0f, OVP_6V5 << 6 | ((VINDPM_MV - 3900) / 100) as u8);

pub struct Charger {
    pub chip: Option<Chip>,
    /// The last REG0B read, for `power hw`, and whether the probe has run.
    pub id: Option<u8>,
    probed_at: Option<u64>,
    zone: Option<TempZone>,
    /// When the input appeared, and whether a USB host has configured the
    /// phone since.
    plugged_since: Option<u64>,
    host: bool,
    pub last: Report,
    /// Registers 0x00-0x07 as the chip was found, before Power wrote any
    /// (what the bootloader left), for `power hw 19`.
    pub found: [u8; 8],
}

/// A failed probe is tried again this often (the chip may be in reset).
pub const PROBE_RETRY_MS: u64 = 10_000;

impl Charger {
    pub const fn new() -> Self {
        Self { chip: None, id: None, probed_at: None, zone: None, plugged_since: None, host: false, found: [0; 8], last: Report {
            state: STATE_NONE, source: Source::None, chip: None, input_ma: 0, charge_ma: 0, vreg_mv: 0, status: 0, fault: 0, status2: 0, rewrites: 0,
        } }
    }

    /// A USB host configured the phone (true) or the bus was reset (false).
    pub fn usb_host(&mut self, configured: bool) {
        self.host = configured;
    }

    fn probe(&mut self, bus: &mut impl Bus, now: u64) -> Option<Chip> {
        if self.chip.is_some() {
            return self.chip;
        }
        if self.probed_at.is_some_and(|t| now.saturating_sub(t) < PROBE_RETRY_MS) {
            return None;
        }
        self.probed_at = Some(now);
        let id = bus.read(REG_ID)?;
        self.id = Some(id);
        let vendor = if (id >> 3) & 0xf == 2 { bus.read(REG_VENDOR) } else { None };
        self.chip = Chip::from_id(id, vendor);
        if self.chip.is_some() {
            for (reg, v) in self.found.iter_mut().enumerate() {
                *v = bus.read(reg as u8).unwrap_or(0);
            }
        }
        self.chip
    }

    /// Read-modify-write: true if the field already held `value` or now does.
    fn keep(&mut self, bus: &mut impl Bus, reg: u8, mask: u8, value: u8) -> bool {
        let Some(old) = bus.read(reg) else { return false };
        if old & mask == value & mask {
            return true;
        }
        self.last.rewrites = self.last.rewrites.wrapping_add(1);
        bus.write(reg, (old & !mask) | (value & mask)).is_some() && bus.read(reg).is_some_and(|v| v & mask == value & mask)
    }

    /// One housekeeping pass. `battery_mc`: the battery's temperature, None
    /// when Power has no good reading.
    pub fn tick(&mut self, bus: &mut impl Bus, battery_mc: Option<i32>, now: u64) -> Report {
        let rewrites = self.last.rewrites;
        let Some(chip) = self.probe(bus, now) else {
            self.last = Report { rewrites, ..Report::default() };
            return self.last;
        };
        let mut r = Report { chip: Some(chip), rewrites, ..Report::default() };
        // The fault register latches: the first read gives what happened since
        // the last one.
        let (Some(status), Some(fault), Some(status2)) = (bus.read(REG_STATUS), bus.read(REG_FAULT), bus.read(REG_STATUS2)) else {
            r.state = STATE_FAULT;
            self.last = r;
            return r;
        };
        r.status = status;
        r.fault = fault;
        r.status2 = status2;
        let plugged = status & 0x04 != 0 || status2 & 0x80 != 0;
        if !plugged {
            self.plugged_since = None;
            self.host = false;
        } else if self.plugged_since.is_none() {
            self.plugged_since = Some(now);
        }
        r.source = match self.plugged_since {
            None => Source::None,
            Some(_) if self.host => Source::Usb,
            Some(t) if now.saturating_sub(t) < ENUMERATE_MS => Source::Pending,
            Some(_) => Source::Adapter,
        };
        r.input_ma = if r.source == Source::Adapter { ADAPTER_MA } else { USB_MA };
        self.zone = battery_mc.map(|mc| TempZone::next(self.zone, mc));
        let limits = self.zone.and_then(TempZone::limits);
        let (ichg_ma, vreg) = limits.unwrap_or((0, VREG_CODE));
        let (ichg, charge_ma) = chip.ichg(ichg_ma);
        r.charge_ma = if limits.is_some() { charge_ma } else { 0 };
        r.vreg_mv = if vreg == VREG_WARM_CODE { VREG_WARM_MV } else { VREG_MV };
        let mut ok = true;
        for (reg, mask, value) in wanted(chip, limits.is_some(), r.input_ma, ichg, vreg) {
            ok &= self.keep(bus, reg, mask, value);
        }
        ok &= self.keep(bus, REG_VINDPM, VINDPM_FIELD.0, VINDPM_FIELD.1);
        // The watchdog kick, with charging as decided: WD_RST reads back 0.
        ok &= bus.read(REG_CONTROL).is_some_and(|v| bus.write(REG_CONTROL, v | 0x40).is_some());
        r.rewrites = self.last.rewrites;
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

/// The words of `Report::words`, read back (for `power` in /dev/violet/sys).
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

    /// The chip's registers. Bits a host cannot set are kept by `write`;
    /// `watchdog` resets the chip's defaults as the real one does when it
    /// is not kicked.
    struct Model {
        regs: [u8; 16],
        writes: Vec<(u8, u8)>,
        kicks: u32,
        fail: bool,
    }
    impl Model {
        fn bq25601() -> Self {
            // The BQ25601's defaults: 2.4 A input, charging on, 2.04 A,
            // 180/180 mA, 4.208 V, termination on, watchdog 40 s, timer on.
            let mut regs = [0u8; 16];
            regs[0] = 0x17;
            regs[1] = 0x1a;
            regs[2] = 0xa2;
            regs[3] = 0x22;
            regs[4] = 0x58;
            regs[5] = 0x9f;
            regs[6] = 0x66;
            regs[0x0b] = 0x02 << 3;
            Model { regs, writes: vec![], kicks: 0, fail: false }
        }
        fn plug(&mut self, charging: u8) {
            self.regs[8] = 0x04 | charging << 3;
            self.regs[0x0a] = 0x80;
        }
        fn unplug(&mut self) {
            self.regs[8] = 0;
            self.regs[0x0a] = 0;
        }
    }
    impl Bus for Model {
        fn read(&mut self, reg: u8) -> Option<u8> {
            if self.fail {
                return None;
            }
            let v = self.regs[reg as usize];
            if reg == REG_FAULT {
                self.regs[9] = 0;
            }
            Some(v)
        }
        fn write(&mut self, reg: u8, value: u8) -> Option<()> {
            if self.fail {
                return None;
            }
            self.writes.push((reg, value));
            if reg == REG_CONTROL && value & 0x40 != 0 {
                self.kicks += 1;
            }
            // WD_RST and REG_RESET read back 0.
            self.regs[reg as usize] = if reg == REG_CONTROL { value & !0x40 } else { value };
            Some(())
        }
    }

    #[test]
    fn identifies_the_parts_motorola_fits() {
        assert_eq!(Chip::from_id(0x02 << 3 | 1, Some(0)), Some(Chip::Bq25601));
        assert_eq!(Chip::from_id(0x02 << 3, Some(0xff)), Some(Chip::Sgm41511));
        assert_eq!(Chip::from_id(0, None), Some(Chip::Sgm41513));
        assert_eq!(Chip::from_id(0x0d << 3, None), Some(Chip::Sgm41542));
        assert_eq!(Chip::from_id(0x09 << 3, None), Some(Chip::Sy6974));
        assert_eq!(Chip::from_id(0x05 << 3, None), None);
        assert_eq!(Chip::from_id(0x80 | 0x02 << 3, None), Some(Chip::Bq25601));
    }

    #[test]
    fn current_codes() {
        assert_eq!(Chip::Bq25601.ichg(2000), (33, 1980));
        assert_eq!(Chip::Bq25601.ichg(800), (13, 780));
        assert_eq!(Chip::Bq25601.ichg(5000), (50, 3000));
        // SGM41513: bq2560x_set_chargecurrent's table.
        assert_eq!(Chip::Sgm41513.ichg(2000), (0x30 + 4, 1980));
        assert_eq!(Chip::Sgm41513.ichg(800), (0x20 + 4, 780));
        assert_eq!(Chip::Sgm41513.ichg(1000), (0x20 + 7, 960));
        assert_eq!(Chip::Sgm41513.ichg(40), (8, 40));
        assert_eq!(Chip::Sgm41513.ichg(9999), (0x30 + 12, 2940));
        assert_eq!(Chip::Bq25601.small_current(240), 3);
        assert_eq!(Chip::Bq25601.small_current(60), 0);
        assert_eq!(Chip::Sgm41513.small_current(240), 15);
        assert_eq!(Chip::Sgm41513.small_current(60), 7);
    }

    #[test]
    fn zones_follow_the_temperature_with_hysteresis() {
        let at = |from, c: i32| TempZone::next(from, c * 1000);
        assert_eq!(at(None, -1), TempZone::Cold);
        assert_eq!(at(None, 25), TempZone::Normal);
        assert_eq!(at(None, 46), TempZone::Warm);
        assert_eq!(at(None, 50), TempZone::Hot);
        // Away from the middle at once, back only 3 °C past the edge.
        assert_eq!(at(Some(TempZone::Normal), 45), TempZone::Warm);
        assert_eq!(at(Some(TempZone::Warm), 43), TempZone::Warm);
        assert_eq!(at(Some(TempZone::Warm), 41), TempZone::Normal);
        assert_eq!(at(Some(TempZone::Hot), 48), TempZone::Hot);
        assert_eq!(at(Some(TempZone::Hot), 46), TempZone::Warm);
        assert_eq!(at(Some(TempZone::Hot), 30), TempZone::Normal);
        assert_eq!(at(Some(TempZone::Cold), 2), TempZone::Cold);
        assert_eq!(at(Some(TempZone::Cold), 3), TempZone::Cool);
        assert_eq!(at(Some(TempZone::Cool), 16), TempZone::Cool);
        assert_eq!(at(Some(TempZone::Cool), 18), TempZone::Normal);
        // Straight from hot to cold (a bad reading) is not held back.
        assert_eq!(at(Some(TempZone::Hot), -5), TempZone::Cold);
        assert_eq!(TempZone::Hot.limits(), None);
        assert_eq!(TempZone::Warm.limits(), Some((1000, VREG_WARM_CODE)));
    }

    #[test]
    fn programs_the_chip_and_kicks_its_watchdog() {
        let mut m = Model::bq25601();
        m.plug(2);
        let mut c = Charger::new();
        let r = c.tick(&mut m, Some(25_000), 0);
        assert_eq!(c.found[..7], [0x17, 0x1a, 0xa2, 0x22, 0x58, 0x9f, 0x66], "what the chip held before");
        assert_eq!(r.chip, Some(Chip::Bq25601));
        assert_eq!(r.state, STATE_CHARGING);
        assert_eq!(r.source, Source::Pending);
        assert_eq!((r.input_ma, r.charge_ma, r.vreg_mv), (500, 1980, 4352));
        assert_eq!(m.regs[0] & 0x9f, 4, "500 mA, not high impedance");
        assert_eq!(m.regs[1] & 0x30, 0x10, "charging on, OTG off");
        assert_eq!(m.regs[2] & 0x3f, 33);
        assert_eq!(m.regs[3], 0x30);
        assert_eq!(m.regs[4] & 0xf9, 15 << 3);
        assert_eq!(m.regs[5] & 0xb8, 0x80 | 0x10, "termination, 40 s watchdog, no safety timer");
        assert_eq!(m.regs[6] & 0xcf, 0x40 | 7, "6.5 V OVP, 4.6 V VINDPM");
        assert_eq!(m.kicks, 1);
        // Settled: a second tick only reads and kicks.
        let before = m.writes.len();
        c.tick(&mut m, Some(25_000), 1000);
        assert_eq!(m.writes.len(), before + 1);
        assert_eq!(m.kicks, 2);
    }

    #[test]
    fn input_limit_by_source() {
        let mut m = Model::bq25601();
        m.plug(2);
        let mut c = Charger::new();
        assert_eq!(c.tick(&mut m, Some(25_000), 0).input_ma, 500);
        assert_eq!(c.tick(&mut m, Some(25_000), ENUMERATE_MS - 1).source, Source::Pending);
        let r = c.tick(&mut m, Some(25_000), ENUMERATE_MS);
        assert_eq!((r.source, r.input_ma), (Source::Adapter, 2000));
        assert_eq!(m.regs[0] & 0x1f, 19);
        // A host configures the phone: back to 500 mA, and it stays a host
        // until the cable comes out.
        c.usb_host(true);
        let r = c.tick(&mut m, Some(25_000), 20_000);
        assert_eq!((r.source, r.input_ma), (Source::Usb, 500));
        m.unplug();
        assert_eq!(c.tick(&mut m, Some(25_000), 21_000).state, STATE_UNPLUGGED);
        m.plug(2);
        assert_eq!(c.tick(&mut m, Some(25_000), 22_000).source, Source::Pending);
        assert_eq!(c.tick(&mut m, Some(25_000), 32_000).source, Source::Adapter);
    }

    #[test]
    fn stops_when_too_hot_too_cold_or_unknown() {
        let mut m = Model::bq25601();
        m.plug(2);
        let mut c = Charger::new();
        c.tick(&mut m, Some(30_000), 0);
        let r = c.tick(&mut m, Some(51_000), 1000);
        assert_eq!((r.state, r.charge_ma), (STATE_HOT, 0));
        assert_eq!(m.regs[1] & 0x10, 0, "charging off");
        // Cooling to 48 °C is not enough; 46 °C is the warm zone, 1 A to 4.208 V.
        assert_eq!(c.tick(&mut m, Some(48_000), 2000).state, STATE_HOT);
        let r = c.tick(&mut m, Some(46_000), 3000);
        assert_eq!((r.state, r.charge_ma, r.vreg_mv), (STATE_CHARGING, 960, 4208));
        assert_eq!(m.regs[1] & 0x10, 0x10);
        assert_eq!(m.regs[4] >> 3, VREG_WARM_CODE);
        let r = c.tick(&mut m, Some(-2_000), 4000);
        assert_eq!(r.state, STATE_COLD);
        assert_eq!(m.regs[1] & 0x10, 0);
        let r = c.tick(&mut m, None, 5000);
        assert_eq!(r.state, STATE_NO_TEMPERATURE);
        assert_eq!(m.regs[1] & 0x10, 0);
        let r = c.tick(&mut m, Some(10_000), 6000);
        assert_eq!((r.state, r.charge_ma), (STATE_CHARGING, 780));
    }

    #[test]
    fn a_reset_chip_is_put_back_and_a_full_charge_reported() {
        let mut m = Model::bq25601();
        m.plug(2);
        let mut c = Charger::new();
        c.tick(&mut m, Some(25_000), 0);
        // The watchdog expired (Power was stopped): the chip went back to its defaults.
        let plugged = (m.regs[8], m.regs[10]);
        m = Model::bq25601();
        (m.regs[8], m.regs[10]) = plugged;
        m.regs[9] = 0x80;
        let r = c.tick(&mut m, Some(25_000), 1000);
        assert_eq!(r.state, STATE_CHARGING);
        assert!(r.rewrites >= 5);
        assert_eq!(m.regs[4] >> 3, VREG_CODE);
        assert_eq!(m.regs[5] & 0x08, 0);
        m.plug(3);
        assert_eq!(c.tick(&mut m, Some(25_000), 2000).state, STATE_FULL);
        m.plug(0);
        assert_eq!(c.tick(&mut m, Some(25_000), 3000).state, STATE_IDLE);
    }

    #[test]
    fn no_chip_no_driving() {
        let mut m = Model::bq25601();
        m.regs[0x0b] = 0x05 << 3;
        let mut c = Charger::new();
        assert_eq!(c.tick(&mut m, Some(25_000), 0).state, STATE_NONE);
        assert!(m.writes.is_empty());
        // A bus that does not answer: tried again every ten seconds.
        let mut dead = Model::bq25601();
        dead.fail = true;
        let mut c = Charger::new();
        assert_eq!(c.tick(&mut dead, Some(25_000), 0).state, STATE_NONE);
        dead.fail = false;
        assert_eq!(c.tick(&mut dead, Some(25_000), 5000).state, STATE_NONE);
        dead.plug(2);
        assert_eq!(c.tick(&mut dead, Some(25_000), PROBE_RETRY_MS).state, STATE_CHARGING);
    }

    #[test]
    fn the_words_on_the_wire() {
        let r = Report { state: STATE_CHARGING, source: Source::Adapter, chip: Some(Chip::Sgm41513), input_ma: 2000, charge_ma: 1980, vreg_mv: 4352, status: 0x54, fault: 0, status2: 0x80, rewrites: 0 };
        let [a, b] = r.words();
        assert_eq!(a & 0xf, STATE_CHARGING);
        assert_eq!((a >> 4) & 0xf, 2);
        assert_eq!((a >> 8) & 0xf, 3);
        assert_eq!((a >> 12) & 0xff, 20);
        assert_eq!((a >> 20) & 0xff, 99);
        assert_eq!(b & 0xffff, 4352);
        assert_eq!((b >> 16) & 0xff, 0x54);
    }
}
