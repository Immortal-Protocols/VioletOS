//! The vibration motor's decisions: which PMIC peripheral may be driven, how
//! it is switched, and when a pattern's steps begin and end. Nothing here
//! touches hardware: the board (targets/moto-g-play-2024/power.rs) reads and
//! writes the registers and Power's loop (process.rs) asks for the next
//! deadline. Host-tested: `rustc --edition=2021 --test -O services/power/motor.rs`.
//!
//! The handset's motor (stock device tree, dtbo of U1TFS34.100-35-14-1-21:
//! `ldo_vib`, "moto,vibrator-ldo", `moto,vib-ldo-gpio = <&pm6125_gpios 9 0>`,
//! pinctrl `vib_ldo_en_default`: gpio9, function "normal", input-disable) is
//! an eccentric-mass motor whose LDO is enabled by PM6125 GPIO9, active high.
//! Motorola's driver for it (drivers/misc/ldo_vibrator_mmi/moto_ldo_vibrator.c)
//! does nothing but `gpio_direction_output(gpio, 1)` and `(gpio, 0)`, and
//! never plays less than 50 ms (MOTO_VIB_MIN_PLAY_MS). No voltage, current or
//! drive setting is declared for the pin, so none is written here: only the
//! three registers Linux's pinctrl-spmi-gpio writes to make an LV/MV GPIO a
//! push-pull output at a level (below), with the values it writes.
//!
//! Which pin a write reaches is the SPMI arbiter's business: a write on APID
//! 0x9c's channel goes to the peripheral (PPID) its APID-to-PPID table names
//! for 0x9c. So before the first write, every boot, Power reads that table in
//! the arbiter's core (mapped read-only, fogona_supervisor.h) and requires
//! APID 0x9c to name PM6125 GPIO9 (PPID 0x0c8: SID 0, peripheral 0xc8),
//! the arbiter to be a v5 (the table's place and layout) and to have that
//! many APIDs (`Arbiter`). It also reads, through the observer, that the nine
//! APIDs 0x94..=0x9c are GPIO peripherals of the LV/MV kind (TYPE 0x10,
//! SUBTYPE 0x10..=0x15), so that GPIO9's registers are where these writes
//! put them. Anything else, and the motor is never written; the table's
//! entries are in Power's second report (`Arbiter::report`) for the log.

/// A pattern has at most this many steps: ms on, off, on ... (the design's
/// longest, `error`, has five).
pub const MAX_STEPS: usize = 8;
/// No step lasts longer than this (a pattern from Runtime is clamped, and
/// so is a step as the motor plays it, `Render`).
pub const MAX_STEP_MS: u16 = 500;
/// The shortest on-step accepted from Runtime (a step of 0 ms would not be
/// a step). What the motor needs to be felt is `Render`'s.
pub const MIN_ON_MS: u16 = 4;
/// Where no timekeeper wakes Power (an older supervisor), a pattern is
/// played at once with busy waits, and cut to this many ms (ending off) so
/// Power, and the Open Runtime's next request on its lane, is not held
/// longer than a frame (16.7 ms). Every pattern is then its first pulse,
/// at most 16 ms; with the timekeeper (the handset) it plays whole.
pub const SYNC_MAX_MS: u32 = 16;

/// How a motor plays the design's steps. The design's patterns
/// (tokens::haptic) are written for a motor that starts and stops at once:
/// a 4 ms tick. An eccentric-mass motor on a switched supply has neither a
/// drive level nor a brake: it takes tens of milliseconds to spin up, and
/// coasts on after the supply is cut. So each on-step is played
/// `kick + scale * ms` (a start-up the motor spends before it can be felt,
/// and the design's differences between tick, press and commit made large
/// enough to feel), each off-step `coast + ms` (the motor running down, so
/// two pulses stay two). Every step at most MAX_STEP_MS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Render {
    pub kick: u16,
    pub scale: u16,
    pub coast: u16,
}

/// The Moto G Play 2024's motor. Played: tick 26, press 34, commit 42 ms;
/// success 38 · 80 · 38; warning 58 · 100 · 58; error 78 · 80 · 78 · 80 · 78.
/// The stock system never runs it under 50 ms (Motorola's floor), so commit
/// is just under what Android's lightest touch feels like on this phone and
/// tick a little more than half of it. Too faint on the phone: raise `kick`
/// (every pulse alike); too heavy or buzzy: lower it or `scale`.
pub const ERM: Render = Render { kick: 18, scale: 2, coast: 40 };

impl Render {
    /// Played as given (a motor that starts and stops at once).
    pub const EXACT: Render = Render { kick: 0, scale: 1, coast: 0 };

    pub fn on(&self, ms: u16) -> u16 {
        self.kick.saturating_add(self.scale.saturating_mul(ms)).min(MAX_STEP_MS)
    }
    pub fn off(&self, ms: u16) -> u16 {
        self.coast.saturating_add(ms).min(MAX_STEP_MS)
    }
}

// The PMIC peripherals (SPMI APIDs) and GPIO registers.
/// GPIO1, the first of the PM6125's nine GPIOs.
pub const FIRST_GPIO: u8 = 0x94;
/// GPIO9, the motor's supply.
pub const MOTOR: u8 = 0x9c;
/// The APIDs read: one either side of the nine, for the record only.
pub const SURVEY_FIRST: u8 = 0x93;
pub const SURVEY_LAST: u8 = 0x9d;
const SURVEYED: usize = (SURVEY_LAST - SURVEY_FIRST) as usize + 1;
// The registers, as Linux names them (drivers/pinctrl/qcom/pinctrl-spmi-gpio.c,
// PMIC_GPIO_REG_*); U-Boot's drivers/gpio/qcom_pmic_gpio.c agrees.
pub const REG_TYPE: u8 = 0x04;
pub const REG_SUBTYPE: u8 = 0x05;
pub const REG_MODE: u8 = 0x40;
pub const REG_VIN: u8 = 0x41;
/// DIG_PULL_CTL and DIG_OUT_CTL (output buffer and drive strength): read
/// for the report only, never written (the stock pinctrl declares neither,
/// and Linux writes back what it found). A strength of 0 drives nothing.
pub const REG_PULL: u8 = 0x42;
pub const REG_SOURCE: u8 = 0x44;
pub const REG_OUT: u8 = 0x45;
pub const REG_ENABLE: u8 = 0x46;
pub const TYPE_GPIO: u8 = 0x10;
/// MODE_CTL of an LV/MV GPIO: bits 1:0 are the direction (0 input, 1
/// output, 2 both, 3 analog pass-through; PMIC_GPIO_REG_LV_MV_MODE_DIR_MASK).
/// The stock pin ("input-disable", then `gpio_direction_output`) is a
/// digital output: 0x01, as Linux writes it. Nothing else is in this
/// register for LV/MV, and it is never written otherwise.
///
/// (Until 9 December this wrote 0x10 and 0x90, the older GPIO layout's
/// "output" in bits 6:4 with a level guessed in bit 7: on an LV/MV GPIO
/// both are direction 0, an INPUT, so the pin never drove the motor.)
pub const MODE_OUTPUT: u8 = 0x01;
pub const MODE_MASK: u8 = 0x03;
/// DIG_OUT_SOURCE_CTL of an LV/MV GPIO: bit 7 inverts the source, bits 3:0
/// select it (0, "normal": a constant low). The level of an output in
/// function "normal" is therefore bit 7: 0x80 high (the motor on), 0x00 low.
/// Linux writes `out_value << 7 | function` here and nothing else.
pub const SOURCE_OFF: u8 = 0x00;
pub const SOURCE_ON: u8 = 0x80;
pub const SOURCE_MASK: u8 = 0x8f;
/// EN_CTL: bit 7, the peripheral enabled (Linux: `is_enabled << 7`).
pub const ENABLE: u8 = 0x80;

/// An LV/MV GPIO (GPIO_LV, GPIO_MV, GPIO_LV_VIN2, GPIO_MV_VIN3 and their
/// _CLK kinds, 0x10..=0x15, as Linux's `lv_mv_type`): the register layout
/// above. The older subtypes keep the direction and level in MODE_CTL.
pub fn lv_mv(subtype: u8) -> bool {
    (0x10..=0x15).contains(&subtype)
}

// The motor's state, as Power reports it (protocol.rs POWER_HAPTIC).
/// Not looked at (a board without a motor).
pub const STATE_UNKNOWN: u8 = 0;
/// Verified and set off: patterns are played.
pub const STATE_READY: u8 = 1;
/// The reads did not match: never written.
pub const STATE_NO_MOTOR: u8 = 2;
/// Verified, but a write to it failed or did not read back: not driven.
pub const STATE_WRITE_FAILED: u8 = 3;

/// Why the reads did not match (the report's `why` byte, with the APID and
/// the value read).
pub const WHY_NONE: u8 = 0;
/// A register could not be read (`value` is the register).
pub const WHY_UNREAD: u8 = 1;
/// Not a GPIO (`value` is its TYPE).
pub const WHY_NOT_GPIO: u8 = 2;
/// A GPIO, but not an LV/MV one (`value` is its SUBTYPE).
pub const WHY_SUBTYPE: u8 = 3;
/// State 3: the arbiter did not complete a write to APID 0x9c (`apid` holds
/// the register, `value` the arbiter's status: 0 no answer, 2 failed, 4
/// denied, 8 dropped).
pub const WHY_WRITE: u8 = 4;
/// State 3: a register read back otherwise than written (`apid` holds the
/// register, `value` the byte read, 0xff unread).
pub const WHY_READBACK: u8 = 5;
/// State 2: the arbiter is not one whose table this reads (`apid` 0: its
/// version, `value` the version's top byte, 0xff unread), or its table is
/// shorter than APID 0x9c (`apid` 1, `value` the count, at most 0xff).
pub const WHY_ARBITER: u8 = 6;
/// State 2: APID 0x9c's table entry names another peripheral, or none
/// (`apid` and `value` the PPID's high and low byte; 0xff 0xff unread).
pub const WHY_PPID: u8 = 7;

// The SPMI arbiter's core (v5; stock dt "core", 0x1c40000 + 0x1100), as
// Linux reads it at probe (drivers/spmi/spmi-pmic-arb.c): PMIC_ARB_VERSION,
// PMIC_ARB_FEATURES (its APID count in bits 10:0) and the APID-to-PPID table
// (pmic_arb_apid_map_offset_v5: 0x900 + 4 n; the PPID in bits 19:8, 0 an
// unused APID). Offsets in the core page.
pub const ARB_VERSION: u16 = 0x000;
pub const ARB_FEATURES: u16 = 0x004;
pub const ARB_APID_MAP: u16 = 0x900;
/// Versions 5 and 6 keep the table there (PMIC_ARB_VERSION_V5_MIN; from
/// PMIC_ARB_VERSION_V7_MIN it moves).
pub const ARB_V5_MIN: u32 = 0x5000_0000;
pub const ARB_V7_MIN: u32 = 0x7000_0000;
pub const ARB_APIDS: u32 = 0x7ff;
/// PM6125 GPIO9's PPID: SID 0 (pm6125@0), peripheral 0xc8 (pinctrl@c000, a
/// GPIO every 0x100 from GPIO1; GPIO5 is 0xc4, the volume-up key).
pub const PPID_GPIO9: u16 = 0x0c8;
/// The APIDs whose entries Power keeps and reports: one below the nine GPIOs
/// and the nine (ten words, one report).
pub const TABLE_FIRST: u8 = 0x93;
pub const TABLE_LAST: u8 = MOTOR;
const TABLED: usize = (TABLE_LAST - TABLE_FIRST) as usize + 1;

/// The PPID in an APID's table entry.
pub fn ppid(entry: u32) -> u16 {
    ((entry >> 8) & 0xfff) as u16
}

/// What the arbiter's core says. `None`: not read (no core page).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Arbiter {
    pub version: Option<u32>,
    pub features: Option<u32>,
    /// The table's entries for APIDs 0x93..=0x9c.
    pub map: [Option<u32>; TABLED],
}

impl Arbiter {
    /// Reads only: `read(offset)` of a 32-bit word in the core page.
    pub fn take(mut read: impl FnMut(u16) -> Option<u32>) -> Self {
        let mut a = Arbiter { version: read(ARB_VERSION), features: read(ARB_FEATURES), ..Arbiter::default() };
        for (i, apid) in (TABLE_FIRST..=TABLE_LAST).enumerate() {
            a.map[i] = read(ARB_APID_MAP + 4 * u16::from(apid));
        }
        a
    }

    /// Ok only when APID 0x9c's channel reaches PM6125 GPIO9.
    pub fn check(&self) -> Result<(), Refusal> {
        let version = self.version.ok_or(Refusal { why: WHY_ARBITER, apid: 0, value: 0xff })?;
        if !(ARB_V5_MIN..ARB_V7_MIN).contains(&version) {
            return Err(Refusal { why: WHY_ARBITER, apid: 0, value: (version >> 24) as u8 });
        }
        let apids = self.features.ok_or(Refusal { why: WHY_ARBITER, apid: 1, value: 0xff })? & ARB_APIDS;
        if apids <= u32::from(MOTOR) {
            return Err(Refusal { why: WHY_ARBITER, apid: 1, value: apids.min(0xff) as u8 });
        }
        let entry = self.map[usize::from(MOTOR - TABLE_FIRST)];
        match entry {
            Some(e) if e != 0 && ppid(e) == PPID_GPIO9 => Ok(()),
            Some(e) => Err(Refusal { why: WHY_PPID, apid: (ppid(e) >> 8) as u8, value: ppid(e) as u8 }),
            None => Err(Refusal { why: WHY_PPID, apid: 0xff, value: 0xff }),
        }
    }

    /// Power's second report (protocol.rs GET POWER_HAPTIC|1): the version
    /// and the features word (value and arg), and the ten entries of APIDs
    /// 0x93..=0x9c as little-endian words (data then tail). 0xffffffff
    /// stands for a word not read.
    pub fn report(&self) -> (u32, u32, [u8; 40]) {
        let mut r = [0xffu8; 40];
        for (i, e) in self.map.iter().enumerate() {
            r[4 * i..4 * i + 4].copy_from_slice(&e.unwrap_or(u32::MAX).to_le_bytes());
        }
        (self.version.unwrap_or(u32::MAX), self.features.unwrap_or(u32::MAX), r)
    }
}

/// The one write that switches the motor once it is set up: the output's
/// level (on APID 0x9c's channel). The pin's direction stays an output.
pub fn level_writes(on: bool) -> [(u8, u8); 1] {
    [(REG_SOURCE, if on { SOURCE_ON } else { SOURCE_OFF })]
}

/// The set-up, in order, each with the bits read back: the level low first,
/// then the pin an output, then the peripheral enabled. So the pin is never
/// an output at a level it had before (Linux writes MODE_CTL before the
/// level: a pin found high would be driven high for a moment).
pub const SET_UP: [(u8, u8, u8); 3] = [
    (REG_SOURCE, SOURCE_OFF, SOURCE_MASK),
    (REG_MODE, MODE_OUTPUT, MODE_MASK),
    (REG_ENABLE, ENABLE, ENABLE),
];

/// Make every write (each is tried whatever the others did): the first one
/// the arbiter did not complete, if any. `write(register, byte)` returns
/// the arbiter's status (1 done).
pub fn apply(writes: &[(u8, u8)], write: &mut impl FnMut(u8, u8) -> u8) -> Result<(), Refusal> {
    let mut first = Ok(());
    for &(reg, byte) in writes {
        let status = write(reg, byte);
        if status != 1 && first.is_ok() {
            first = Err(Refusal { why: WHY_WRITE, apid: reg, value: status });
        }
    }
    first
}

/// What a boot found and did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub survey: Survey,
    pub state: u8,
    /// Why the motor is not driven (state 2 or 3).
    pub refusal: Option<Refusal>,
}

/// Every boot: the reads, the gate, and only once it passed the set-up
/// (SET_UP), one register at a time, each read back before the next is
/// written. `read(apid, register)` is the observer; `table(offset)` a word
/// of the arbiter's core; `write(register, byte)` is APID 0x9c's write
/// channel and is never called unless the gate passed.
/// A write or read-back that fails stops the set-up there (the pin is not
/// made an output unless its level reads back low) and leaves the motor not
/// driven (state 3), with the level set low again.
pub fn bring_up(
    mut read: impl FnMut(u8, u8) -> Option<u8>,
    table: impl FnMut(u16) -> Option<u32>,
    mut write: impl FnMut(u8, u8) -> u8,
) -> Start {
    let mut survey = Survey::take(&mut read);
    survey.arbiter = Arbiter::take(table);
    if let Err(refusal) = survey.check() {
        return Start { survey, state: STATE_NO_MOTOR, refusal: Some(refusal) };
    }
    let mut failed = None;
    for (reg, byte, mask) in SET_UP {
        let status = write(reg, byte);
        if status != 1 {
            failed = Some(Refusal { why: WHY_WRITE, apid: reg, value: status });
            break;
        }
        let got = read(MOTOR, reg);
        if got.map(|g| g & mask) != Some(byte & mask) {
            failed = Some(Refusal { why: WHY_READBACK, apid: reg, value: got.unwrap_or(0xff) });
            break;
        }
    }
    match failed {
        None => Start { survey, state: STATE_READY, refusal: None },
        Some(refusal) => {
            let _ = apply(&level_writes(false), &mut write);
            Start { survey, state: STATE_WRITE_FAILED, refusal: Some(refusal) }
        }
    }
}

/// What the reads found. `None`: the observer did not answer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Survey {
    /// TYPE and SUBTYPE of APIDs 0x93..=0x9d.
    pub types: [Option<u8>; SURVEYED],
    pub subtypes: [Option<u8>; SURVEYED],
    /// GPIO9's MODE_CTL, DIG_VIN_CTL, DIG_OUT_SOURCE_CTL and EN_CTL as found.
    pub mode: Option<u8>,
    pub vin: Option<u8>,
    pub source: Option<u8>,
    pub enable: Option<u8>,
    /// GPIO9's DIG_OUT_CTL and DIG_PULL_CTL as found (the report only).
    pub out: Option<u8>,
    pub pull: Option<u8>,
    /// GPIO1's MODE_CTL, DIG_OUT_SOURCE_CTL, DIG_OUT_CTL and EN_CTL (the
    /// camera's supply), to compare how a GPIO driven on this phone looks.
    pub camera_mode: Option<u8>,
    pub camera_source: Option<u8>,
    pub camera_out: Option<u8>,
    pub camera_enable: Option<u8>,
    /// The arbiter's table (`bring_up` reads it; `take` leaves it unread).
    pub arbiter: Arbiter,
}

/// A failed check: why, which APID, the value read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Refusal {
    pub why: u8,
    pub apid: u8,
    pub value: u8,
}

impl Survey {
    /// Read everything the check needs, reads only: `read(apid, register)`.
    pub fn take(mut read: impl FnMut(u8, u8) -> Option<u8>) -> Self {
        let mut s = Survey::default();
        for (i, apid) in (SURVEY_FIRST..=SURVEY_LAST).enumerate() {
            s.types[i] = read(apid, REG_TYPE);
            s.subtypes[i] = read(apid, REG_SUBTYPE);
        }
        s.mode = read(MOTOR, REG_MODE);
        s.vin = read(MOTOR, REG_VIN);
        s.source = read(MOTOR, REG_SOURCE);
        s.enable = read(MOTOR, REG_ENABLE);
        s.out = read(MOTOR, REG_OUT);
        s.pull = read(MOTOR, REG_PULL);
        s.camera_mode = read(FIRST_GPIO, REG_MODE);
        s.camera_source = read(FIRST_GPIO, REG_SOURCE);
        s.camera_out = read(FIRST_GPIO, REG_OUT);
        s.camera_enable = read(FIRST_GPIO, REG_ENABLE);
        s
    }

    fn at(&self, apid: u8) -> (Option<u8>, Option<u8>) {
        let i = usize::from(apid - SURVEY_FIRST);
        (self.types[i], self.subtypes[i])
    }

    /// The gate: the arbiter's table says APID 0x9c is PM6125 GPIO9, all
    /// nine of 0x94..=0x9c are LV/MV GPIOs, and GPIO9's own registers are
    /// readable. Ok means APID 0x9c may be written.
    pub fn check(&self) -> Result<(), Refusal> {
        self.arbiter.check()?;
        for apid in FIRST_GPIO..=MOTOR {
            let (t, s) = self.at(apid);
            let t = t.ok_or(Refusal { why: WHY_UNREAD, apid, value: REG_TYPE })?;
            if t != TYPE_GPIO {
                return Err(Refusal { why: WHY_NOT_GPIO, apid, value: t });
            }
            let s = s.ok_or(Refusal { why: WHY_UNREAD, apid, value: REG_SUBTYPE })?;
            if !lv_mv(s) {
                return Err(Refusal { why: WHY_SUBTYPE, apid, value: s });
            }
        }
        for (reg, v) in [(REG_MODE, self.mode), (REG_SOURCE, self.source), (REG_ENABLE, self.enable)] {
            if v.is_none() {
                return Err(Refusal { why: WHY_UNREAD, apid: MOTOR, value: reg });
            }
        }
        Ok(())
    }

    /// The report Power sends (protocol.rs POWER_HAPTIC): 40 bytes, data
    /// then tail. 0xff stands for a byte that could not be read.
    ///   0..4   magic b"VIB1"     4 state   5 why   6 why's APID   7 why's value
    ///   8..19  TYPE of APIDs 0x93..=0x9d    19..30 their SUBTYPE
    ///   30 GPIO9 MODE_CTL   31 its DIG_OUT_SOURCE_CTL   32 its EN_CTL
    ///   33 its DIG_VIN_CTL  34 GPIO1 MODE_CTL   35 GPIO1 DIG_OUT_SOURCE_CTL
    ///   36 GPIO9 DIG_OUT_CTL  37 GPIO9 DIG_PULL_CTL  38 GPIO1 DIG_OUT_CTL
    ///   39 GPIO1 EN_CTL
    /// All as found at boot, before any write. For state 3, `why` is
    /// WHY_WRITE or WHY_READBACK with the register in 6 and the arbiter's
    /// status or the byte read back in 7.
    pub fn report(&self, state: u8, refusal: Option<Refusal>) -> [u8; 40] {
        let b = |v: Option<u8>| v.unwrap_or(0xff);
        let mut r = [0xffu8; 40];
        r[..4].copy_from_slice(&REPORT_MAGIC);
        r[4] = state;
        let f = refusal.unwrap_or(Refusal { why: WHY_NONE, apid: 0, value: 0 });
        r[5] = f.why;
        r[6] = f.apid;
        r[7] = f.value;
        for i in 0..SURVEYED {
            r[8 + i] = b(self.types[i]);
            r[8 + SURVEYED + i] = b(self.subtypes[i]);
        }
        r[30] = b(self.mode);
        r[31] = b(self.source);
        r[32] = b(self.enable);
        r[33] = b(self.vin);
        r[34] = b(self.camera_mode);
        r[35] = b(self.camera_source);
        r[36] = b(self.out);
        r[37] = b(self.pull);
        r[38] = b(self.camera_out);
        r[39] = b(self.camera_enable);
        r
    }
}

pub const REPORT_MAGIC: [u8; 4] = *b"VIB1";

/// A pattern: ms on, off, on ..., always starting on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pattern {
    steps: [u16; MAX_STEPS],
    len: u8,
}

impl Pattern {
    /// From a request: `count` steps as little-endian u16 ms in `data`.
    /// Steps are clamped to MAX_STEP_MS, on-steps raised to MIN_ON_MS, and
    /// a trailing off-step (which only waits) dropped. None for no steps,
    /// too many, or a first step of 0 ms.
    pub fn decode(count: u32, data: &[u8]) -> Option<Self> {
        let n = count as usize;
        if n == 0 || n > MAX_STEPS || data.len() < 2 * n {
            return None;
        }
        let mut p = Pattern::default();
        for i in 0..n {
            let ms = u16::from_le_bytes([data[2 * i], data[2 * i + 1]]).min(MAX_STEP_MS);
            if i == 0 && ms == 0 {
                return None;
            }
            p.steps[i] = if i % 2 == 0 { ms.max(MIN_ON_MS) } else { ms };
        }
        p.len = if n % 2 == 0 { n as u8 - 1 } else { n as u8 };
        Some(p)
    }

    pub fn steps(&self) -> &[u16] {
        &self.steps[..usize::from(self.len)]
    }

    /// The pattern as motor `r` plays it: on-steps (even) and off-steps
    /// (odd) each lengthened by its rule. The number of steps is kept.
    pub fn rendered(&self, r: Render) -> Self {
        let mut p = *self;
        let len = usize::from(p.len);
        for (i, ms) in p.steps[..len].iter_mut().enumerate() {
            *ms = if i % 2 == 0 { r.on(*ms) } else { r.off(*ms) };
        }
        p
    }

    /// The first steps that fit in `max_ms`, ending on an on-step (the
    /// motor goes off after it): for playing without the timekeeper.
    pub fn cut(&self, max_ms: u32) -> Self {
        let mut p = Pattern::default();
        let mut total = 0u32;
        for (i, &ms) in self.steps().iter().enumerate() {
            let take = (u32::from(ms)).min(max_ms.saturating_sub(total));
            if take == 0 {
                break;
            }
            p.steps[i] = take as u16;
            p.len = i as u8 + 1;
            total += take;
        }
        if p.len % 2 == 0 && p.len > 0 {
            p.len -= 1;
        }
        p
    }
}

/// Plays one pattern at a time; a new one replaces the one playing. Time in
/// microseconds. Each step lasts its full length from when it began: if
/// Power comes late to a step's end, the step it ends ran long, and the next
/// still gets its own length (a pulse is never cut short or skipped).
#[derive(Clone, Copy, Debug, Default)]
pub struct Player {
    pattern: Pattern,
    /// The step running, while `playing`.
    index: u8,
    end_us: u64,
    playing: bool,
}

impl Player {
    pub const fn new() -> Self {
        Player { pattern: Pattern { steps: [0; MAX_STEPS], len: 0 }, index: 0, end_us: 0, playing: false }
    }

    /// Begin `p` now: the motor goes on (true is returned: the level to set).
    pub fn start(&mut self, p: Pattern, now_us: u64) -> bool {
        self.pattern = p;
        self.index = 0;
        self.playing = p.len > 0;
        self.end_us = now_us + 1000 * u64::from(p.steps.first().copied().unwrap_or(0));
        self.playing
    }

    /// Whether a pattern is playing (the motor may be on).
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// The level the motor must change to now, if any. At the end of the
    /// last step: Some(false), once.
    pub fn advance(&mut self, now_us: u64) -> Option<bool> {
        if !self.playing || now_us < self.end_us {
            return None;
        }
        self.index += 1;
        if self.index >= self.pattern.len {
            self.playing = false;
            return Some(false);
        }
        self.end_us = now_us + 1000 * u64::from(self.pattern.steps[usize::from(self.index)]);
        Some(self.index % 2 == 0)
    }

    /// Milliseconds until the current step ends (at least 1), while playing.
    pub fn wake_in_ms(&self, now_us: u64) -> Option<u64> {
        self.playing.then(|| self.end_us.saturating_sub(now_us).div_ceil(1000).max(1))
    }

    /// Stop: Some(false) if the motor may be on.
    pub fn stop(&mut self) -> Option<bool> {
        core::mem::replace(&mut self.playing, false).then_some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le(steps: &[u16]) -> Vec<u8> {
        steps.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    /// The design's six (tokens/motion.json › haptic), as Runtime sends them.
    const DESIGN: [(&str, &[u16]); 6] = [
        ("tick", &[4]),
        ("press", &[8]),
        ("commit", &[12]),
        ("success", &[10, 40, 10]),
        ("warning", &[20, 60, 20]),
        ("error", &[30, 40, 30, 40, 30]),
    ];

    #[test]
    fn the_design_patterns_decode_unchanged() {
        for (name, steps) in DESIGN {
            let p = Pattern::decode(steps.len() as u32, &le(steps)).unwrap();
            assert_eq!(p.steps(), steps, "{name}");
        }
    }

    #[test]
    fn the_handset_plays_them_long_enough_to_feel() {
        let played: Vec<Vec<u16>> = DESIGN
            .iter()
            .map(|(_, s)| Pattern::decode(s.len() as u32, &le(s)).unwrap().rendered(ERM).steps().to_vec())
            .collect();
        assert_eq!(
            played,
            [vec![26], vec![34], vec![42], vec![38, 80, 38], vec![58, 100, 58], vec![78, 80, 78, 80, 78]]
        );
        // Three strengths, each clearly more than the last, commit near Motorola's 50 ms
        // floor and not over it; every pause long enough for the motor to run down; the
        // longest (error) under 400 ms.
        assert!(played[0][0] < played[1][0] && played[1][0] < played[2][0]);
        assert!(played[2][0] <= 50 && played[2][0] >= 40);
        for p in &played {
            assert!(p.iter().skip(1).step_by(2).all(|&off| off >= 80), "{p:?}");
            assert!(p.iter().map(|&m| u32::from(m)).sum::<u32>() < 400, "{p:?}");
        }
        // Played exactly where the motor needs nothing (EXACT), and never past a step's limit.
        let e = Pattern::decode(5, &le(&[30, 40, 30, 40, 30])).unwrap();
        assert_eq!(e.rendered(Render::EXACT), e);
        let long = Pattern::decode(3, &le(&[400, 490, 400])).unwrap().rendered(ERM);
        assert_eq!(long.steps(), [MAX_STEP_MS; 3]);
    }

    #[test]
    fn decode_refuses_and_clamps() {
        assert_eq!(Pattern::decode(0, &[]), None, "no steps: a status question, not a pattern");
        assert_eq!(Pattern::decode(9, &le(&[1; 9])), None, "more than eight steps");
        assert_eq!(Pattern::decode(2, &le(&[4])), None, "fewer bytes than steps");
        assert_eq!(Pattern::decode(1, &le(&[0])), None, "a first step of nothing");
        let p = Pattern::decode(3, &le(&[60_000, 1, 1])).unwrap();
        assert_eq!(p.steps(), [MAX_STEP_MS, 1, MIN_ON_MS.max(1)]);
        // A trailing off-step only waits: dropped, so the pattern ends on.
        assert_eq!(Pattern::decode(2, &le(&[8, 100])).unwrap().steps(), [8]);
    }

    fn run(p: Pattern) -> Vec<(u64, bool)> {
        // The loop wakes exactly when asked: the motor's level over time (ms).
        let mut player = Player::new();
        let mut t = 0u64;
        let mut changes = vec![(0, player.start(p, 0))];
        while let Some(ms) = player.wake_in_ms(t * 1000) {
            t += ms;
            if let Some(level) = player.advance(t * 1000) {
                changes.push((t, level));
            }
        }
        changes
    }

    #[test]
    fn steps_alternate_and_always_end_off() {
        let p = |s: &[u16]| Pattern::decode(s.len() as u32, &le(s)).unwrap();
        assert_eq!(run(p(&[4])), [(0, true), (4, false)]);
        assert_eq!(run(p(&[10, 40, 10])), [(0, true), (10, false), (50, true), (60, false)]);
        assert_eq!(run(p(&[30, 40, 30, 40, 30])), [(0, true), (30, false), (70, true), (100, false), (140, true), (170, false)]);
    }

    #[test]
    fn a_late_wake_lengthens_that_step_only() {
        let p = Pattern::decode(3, &le(&[10, 40, 10])).unwrap();
        let mut player = Player::new();
        assert!(player.start(p, 0));
        assert_eq!(player.advance(9_999), None, "not yet");
        // Power comes 3 ms late: the pulse ran 13 ms; the gap still gets its 40.
        assert_eq!(player.advance(13_000), Some(false));
        assert_eq!(player.wake_in_ms(13_000), Some(40));
        assert_eq!(player.advance(52_999), None);
        assert_eq!(player.advance(53_000), Some(true));
        assert_eq!(player.advance(63_000), Some(false));
        assert!(!player.playing());
        assert_eq!(player.advance(100_000), None, "off once");
        assert_eq!(player.wake_in_ms(100_000), None);
    }

    #[test]
    fn a_new_pattern_replaces_the_one_playing() {
        let mut player = Player::new();
        player.start(Pattern::decode(5, &le(&[30, 40, 30, 40, 30])).unwrap(), 0);
        assert_eq!(player.advance(30_000), Some(false));
        // A press 5 ms into the gap: on at once, for its own 8 ms, then done.
        assert!(player.start(Pattern::decode(1, &le(&[8])).unwrap(), 35_000));
        assert_eq!(player.wake_in_ms(35_000), Some(8));
        assert_eq!(player.advance(43_000), Some(false));
        assert!(!player.playing());
        assert_eq!(player.stop(), None, "already off");
        player.start(Pattern::decode(1, &le(&[8])).unwrap(), 50_000);
        assert_eq!(player.stop(), Some(false));
    }

    #[test]
    fn wake_rounds_up_to_whole_milliseconds() {
        let mut player = Player::new();
        player.start(Pattern::decode(1, &le(&[4])).unwrap(), 0);
        assert_eq!(player.wake_in_ms(0), Some(4));
        assert_eq!(player.wake_in_ms(3_100), Some(1));
        assert_eq!(player.wake_in_ms(4_000), Some(1), "due: soon, never 0 (no timer)");
    }

    #[test]
    fn cut_keeps_whole_pulses_and_ends_off() {
        let p = |s: &[u16]| Pattern::decode(s.len() as u32, &le(s)).unwrap();
        assert_eq!(p(&[8]).cut(SYNC_MAX_MS).steps(), [8]);
        assert_eq!(p(&[12]).cut(SYNC_MAX_MS).steps(), [12], "commit whole");
        assert_eq!(p(&[10, 40, 10]).cut(SYNC_MAX_MS).steps(), [10], "the gap would end the time: one pulse");
        assert_eq!(p(&[4, 4, 4]).cut(SYNC_MAX_MS).steps(), [4, 4, 4]);
        assert_eq!(p(&[30, 40, 30, 40, 30]).cut(SYNC_MAX_MS).steps(), [16]);
        assert_eq!(p(&[100]).cut(40).steps(), [40]);
        // Never longer than a frame: Power, and the lane behind it, held 16 ms at most.
        for s in [&[4][..], &[8], &[12], &[10, 40, 10], &[20, 60, 20], &[30, 40, 30, 40, 30]] {
            let total: u32 = p(s).cut(SYNC_MAX_MS).steps().iter().map(|&m| u32::from(m)).sum();
            assert!(total <= 16 && p(s).cut(SYNC_MAX_MS).steps().len() % 2 == 1, "{s:?}");
        }
    }

    /// A PMIC as the reads find it: APIDs 0x94..=0x9c GPIO_LV, the PON at
    /// 0x8e (TYPE 0x01) beyond, GPIO9 enabled at a low level with MODE_CTL
    /// 0x10 (as the build before 9 December left it: an input).
    fn pm6125(apid: u8, reg: u8) -> Option<u8> {
        match (apid, reg) {
            (FIRST_GPIO..=MOTOR, REG_TYPE) => Some(TYPE_GPIO),
            (FIRST_GPIO..=MOTOR, REG_SUBTYPE) => Some(0x10),
            (MOTOR, REG_MODE) => Some(0x10),
            (MOTOR, REG_VIN) => Some(0x01),
            (MOTOR, REG_SOURCE) => Some(0x00),
            (MOTOR, REG_ENABLE) => Some(0x80),
            (MOTOR, REG_OUT) => Some(0x01),
            (MOTOR, REG_PULL) => Some(0x05),
            (FIRST_GPIO, REG_MODE) => Some(0x90),
            (FIRST_GPIO, REG_SOURCE) => Some(0x00),
            (FIRST_GPIO, REG_OUT) => Some(0x02),
            (FIRST_GPIO, REG_ENABLE) => Some(0x80),
            (_, REG_TYPE) => Some(0x01),
            (_, REG_SUBTYPE) => Some(0x08),
            _ => None,
        }
    }

    /// The arbiter's core as Linux finds it on khaje: a v5, 0x100 APIDs, the
    /// PMIC's GPIOs 1..9 (PPIDs 0x0c0..=0x0c8) at APIDs 0x94..=0x9c, each
    /// with this EE as its interrupt owner (bit 24), and 0x93 the PMIC's
    /// temperature alarm (PPID 0x024).
    fn khaje(offset: u16) -> Option<u32> {
        let entry = |ppid: u32| Some(1 << 24 | ppid << 8);
        match offset {
            ARB_VERSION => Some(0x5002_0000),
            ARB_FEATURES => Some(0x0000_0100),
            o if o >= ARB_APID_MAP && o < ARB_APID_MAP + 0x800 && o % 4 == 0 => match (o - ARB_APID_MAP) / 4 {
                0x93 => entry(0x024),
                n @ 0x94..=0x9c => entry(0x0c0 + u32::from(n - 0x94)),
                _ => Some(0),
            },
            _ => None,
        }
    }

    /// The reads `bring_up` makes: the observer's, and the arbiter's table.
    fn surveyed(read: impl FnMut(u8, u8) -> Option<u8>) -> Survey {
        let mut s = Survey::take(read);
        s.arbiter = Arbiter::take(khaje);
        s
    }

    #[test]
    fn the_gate_passes_nine_lv_mv_gpios_in_a_row() {
        let s = surveyed(pm6125);
        assert_eq!(s.check(), Ok(()));
        // The neighbours are only recorded: a GPIO beside the nine is no reason to refuse.
        let s = surveyed(|a, r| if a == SURVEY_LAST { pm6125(MOTOR, r) } else { pm6125(a, r) });
        assert_eq!(s.check(), Ok(()));
        // Without the arbiter's table read, never.
        assert_eq!(Survey::take(pm6125).check(), Err(Refusal { why: WHY_ARBITER, apid: 0, value: 0xff }));
    }

    #[test]
    fn the_table_must_say_0x9c_is_gpio9() {
        let with = |offset: u16, v: Option<u32>| {
            let mut s = Survey::take(pm6125);
            s.arbiter = Arbiter::take(|o| if o == offset { v } else { khaje(o) });
            s.check()
        };
        let motor = ARB_APID_MAP + 4 * u16::from(MOTOR);
        assert_eq!(with(motor, khaje(motor)), Ok(()));
        // Another GPIO of the PM6125 (GPIO1, the camera's LDO; GPIO2, the panel's bias).
        assert_eq!(with(motor, Some(0x0100_c000)), Err(Refusal { why: WHY_PPID, apid: 0x00, value: 0xc0 }));
        assert_eq!(with(motor, Some(0x0100_c100)), Err(Refusal { why: WHY_PPID, apid: 0x00, value: 0xc1 }));
        // Peripheral 0xc8 of another SID is not this pin.
        assert_eq!(with(motor, Some(0x0101_c800)), Err(Refusal { why: WHY_PPID, apid: 0x01, value: 0xc8 }));
        // An unused APID, or an entry not read.
        assert_eq!(with(motor, Some(0)), Err(Refusal { why: WHY_PPID, apid: 0, value: 0 }));
        assert_eq!(with(motor, None), Err(Refusal { why: WHY_PPID, apid: 0xff, value: 0xff }));
        // Only the PPID's bits count (the interrupt owner, bit 24, is not ours to judge).
        assert_eq!(with(motor, Some(0x0000_c800)), Ok(()));
        // An arbiter whose table is elsewhere or laid out otherwise (v1-v3, v7, v8).
        assert_eq!(with(ARB_VERSION, Some(0x3000_0000)), Err(Refusal { why: WHY_ARBITER, apid: 0, value: 0x30 }));
        assert_eq!(with(ARB_VERSION, Some(0x7000_0000)), Err(Refusal { why: WHY_ARBITER, apid: 0, value: 0x70 }));
        assert_eq!(with(ARB_VERSION, Some(0x6fff_ffff)), Ok(()));
        assert_eq!(with(ARB_VERSION, None), Err(Refusal { why: WHY_ARBITER, apid: 0, value: 0xff }));
        // A table that does not reach APID 0x9c.
        assert_eq!(with(ARB_FEATURES, Some(0x9c)), Err(Refusal { why: WHY_ARBITER, apid: 1, value: 0x9c }));
        assert_eq!(with(ARB_FEATURES, Some(0xffff_f89d)), Ok(()), "only bits 10:0 count");
        assert_eq!(with(ARB_FEATURES, None), Err(Refusal { why: WHY_ARBITER, apid: 1, value: 0xff }));
        // Checked before the observer's reads: a wrong table is the reason given.
        let mut s = Survey::take(|_, _| None);
        s.arbiter = Arbiter::take(|o| if o == motor { Some(0x0100_c100) } else { khaje(o) });
        assert_eq!(s.check(), Err(Refusal { why: WHY_PPID, apid: 0x00, value: 0xc1 }));
    }

    #[test]
    fn the_table_reads_stay_in_the_core_page() {
        let mut seen = Vec::new();
        let a = Arbiter::take(|o| {
            seen.push(o);
            khaje(o)
        });
        let mut want = vec![ARB_VERSION, ARB_FEATURES];
        want.extend((TABLE_FIRST..=TABLE_LAST).map(|apid| 0x900 + 4 * u16::from(apid)));
        assert_eq!(seen, want);
        assert!(seen.iter().all(|&o| o < 0x1000 && o % 4 == 0), "one page, whole words");
        assert_eq!(*seen.last().unwrap(), 0xb70, "APID 0x9c's entry");
        assert_eq!(a.check(), Ok(()));
        assert_eq!(ppid(0x0100_c800), PPID_GPIO9);
    }

    #[test]
    fn the_table_report() {
        let (version, features, r) = Arbiter::take(khaje).report();
        assert_eq!((version, features), (0x5002_0000, 0x100));
        assert_eq!(&r[..4], &0x0100_2400u32.to_le_bytes(), "0x93");
        assert_eq!(&r[4..8], &0x0100_c000u32.to_le_bytes(), "0x94: GPIO1");
        assert_eq!(&r[36..40], &0x0100_c800u32.to_le_bytes(), "0x9c: GPIO9");
        let (version, features, r) = Arbiter::default().report();
        assert_eq!((version, features), (u32::MAX, u32::MAX));
        assert!(r.iter().all(|&b| b == 0xff));
    }

    #[test]
    fn the_gate_refuses_anything_else() {
        let with = |apid: u8, reg: u8, v: Option<u8>| surveyed(move |a, r| if (a, r) == (apid, reg) { v } else { pm6125(a, r) }).check();
        // A gap in the run: 0x9a is not a GPIO, so 0x9c cannot be GPIO9.
        assert_eq!(with(0x9a, REG_TYPE, Some(0x21)), Err(Refusal { why: WHY_NOT_GPIO, apid: 0x9a, value: 0x21 }));
        // The motor's own APID something else.
        assert_eq!(with(MOTOR, REG_TYPE, Some(0x01)), Err(Refusal { why: WHY_NOT_GPIO, apid: MOTOR, value: 0x01 }));
        // GPIO1 (the camera's) not a GPIO: the count is off.
        assert_eq!(with(FIRST_GPIO, REG_TYPE, Some(0x01)), Err(Refusal { why: WHY_NOT_GPIO, apid: FIRST_GPIO, value: 0x01 }));
        // A GPIO of another layout: its level is not where these writes put it.
        assert_eq!(with(MOTOR, REG_SUBTYPE, Some(0x09)), Err(Refusal { why: WHY_SUBTYPE, apid: MOTOR, value: 0x09 }));
        assert_eq!(with(MOTOR, REG_SUBTYPE, Some(0x16)), Err(Refusal { why: WHY_SUBTYPE, apid: MOTOR, value: 0x16 }));
        // Every LV/MV kind Linux knows passes (the _CLK ones too).
        for sub in 0x10..=0x15 {
            assert_eq!(with(MOTOR, REG_SUBTYPE, Some(sub)), Ok(()), "{sub:#x}");
        }
        // The observer silent for any of them.
        assert_eq!(with(0x97, REG_TYPE, None), Err(Refusal { why: WHY_UNREAD, apid: 0x97, value: REG_TYPE }));
        assert_eq!(with(0x97, REG_SUBTYPE, None), Err(Refusal { why: WHY_UNREAD, apid: 0x97, value: REG_SUBTYPE }));
        assert_eq!(with(MOTOR, REG_ENABLE, None), Err(Refusal { why: WHY_UNREAD, apid: MOTOR, value: REG_ENABLE }));
        // Nothing answers at all (another board, a dead bus).
        assert_eq!(surveyed(|_, _| None).check(), Err(Refusal { why: WHY_UNREAD, apid: FIRST_GPIO, value: REG_TYPE }));
    }

    #[test]
    fn the_survey_reads_only_and_in_range() {
        let mut seen = Vec::new();
        Survey::take(|a, r| {
            seen.push((a, r));
            pm6125(a, r)
        });
        assert!(seen.iter().all(|&(a, _)| (SURVEY_FIRST..=SURVEY_LAST).contains(&a)));
        assert_eq!(seen.len(), 2 * 11 + 10);
    }

    /// A PMIC with GPIO9's three registers behind a write channel: what was
    /// written, in order, and what the observer reads back.
    struct Pmic {
        regs: std::collections::BTreeMap<u8, u8>,
        writes: Vec<(u8, u8)>,
        /// The arbiter's status for a write to this register (else 1).
        refuse: Option<(u8, u8)>,
        /// A register that does not keep what is written to it.
        sticky: Option<u8>,
        /// Bits a register reads with beyond those written (reserved bits).
        extra: Option<(u8, u8)>,
        /// The arbiter's core.
        table: fn(u16) -> Option<u32>,
    }

    impl Pmic {
        /// GPIO9 as it might be found: an output at a high level, disabled.
        fn new() -> Self {
            Pmic { regs: [(REG_MODE, 0x01), (REG_SOURCE, 0x80), (REG_ENABLE, 0x00)].into(), writes: Vec::new(), refuse: None, sticky: None, extra: None, table: khaje }
        }
        fn start(&mut self, survey: impl Fn(u8, u8) -> Option<u8>) -> Start {
            let table = self.table;
            let regs = std::cell::RefCell::new(&mut *self);
            bring_up(
                |a, r| {
                    if a == MOTOR && matches!(r, REG_MODE | REG_SOURCE | REG_ENABLE) {
                        let p = regs.borrow();
                        let extra = p.extra.filter(|&(reg, _)| reg == r).map_or(0, |(_, bits)| bits);
                        p.regs.get(&r).map(|v| v | extra)
                    } else {
                        survey(a, r)
                    }
                },
                table,
                |r, b| {
                    let mut p = regs.borrow_mut();
                    p.writes.push((r, b));
                    match p.refuse {
                        Some((reg, status)) if reg == r => status,
                        _ => {
                            if p.sticky != Some(r) {
                                p.regs.insert(r, b);
                            }
                            1
                        }
                    }
                },
            )
        }
    }

    #[test]
    fn nothing_is_written_unless_the_gate_passed() {
        for refused in [
            surveyed(|_, _| None),
            surveyed(|a, r| if (a, r) == (0x9a, REG_TYPE) { Some(0x21) } else { pm6125(a, r) }),
            surveyed(|a, r| if (a, r) == (MOTOR, REG_SUBTYPE) { Some(0x09) } else { pm6125(a, r) }),
        ] {
            let mut p = Pmic::new();
            let s = p.start(|a, r| {
                let i = (SURVEY_FIRST..=SURVEY_LAST).position(|x| x == a);
                match (i, r) {
                    (Some(i), REG_TYPE) => refused.types[i],
                    (Some(i), REG_SUBTYPE) => refused.subtypes[i],
                    _ => pm6125(a, r),
                }
            });
            assert_eq!(s.state, STATE_NO_MOTOR);
            assert_eq!(s.refusal, refused.check().err());
            assert!(p.writes.is_empty(), "written without the gate: {:?}", p.writes);
        }
        // The table naming another pin for 0x9c (GPIO2, the panel's bias), or not read at all.
        for table in [
            (|o| if o == 0xb70 { Some(0x0100_c100) } else { khaje(o) }) as fn(u16) -> Option<u32>,
            |_| None,
            |o| if o == ARB_VERSION { Some(0x7000_0000) } else { khaje(o) },
        ] {
            let mut p = Pmic::new();
            p.table = table;
            let s = p.start(pm6125);
            assert_eq!(s.state, STATE_NO_MOTOR);
            assert!(matches!(s.refusal, Some(Refusal { why: WHY_PPID | WHY_ARBITER, .. })), "{:?}", s.refusal);
            assert!(p.writes.is_empty(), "written with the table refusing: {:?}", p.writes);
            assert_eq!(s.survey.arbiter, Arbiter::take(table), "what was read is kept for the report");
        }
    }

    #[test]
    fn bring_up_is_what_linux_writes_for_the_stock_pin() {
        let mut p = Pmic::new();
        let s = p.start(pm6125);
        assert_eq!((s.state, s.refusal), (STATE_READY, None));
        // pinctrl-spmi-gpio for `gpio_direction_output(gpio, 0)` on an LV/MV pin in function
        // "normal": DIG_OUT_SOURCE_CTL 0 << 7 | 0, MODE_CTL DIGITAL_OUTPUT (1), EN_CTL 1 << 7.
        // The level low before the pin is an output.
        assert_eq!(p.writes, [(REG_SOURCE, 0x00), (REG_MODE, 0x01), (REG_ENABLE, 0x80)]);
        assert_eq!(p.regs, [(REG_MODE, 0x01), (REG_SOURCE, 0x00), (REG_ENABLE, 0x80)].into());
        // The report keeps what was found before the writes.
        assert_eq!((s.survey.mode, s.survey.source, s.survey.enable), (Some(0x01), Some(0x80), Some(0x00)));
        // Never anything but these three registers, and never MODE_CTL's other bits.
        for (r, b) in &p.writes {
            assert!(matches!(*r, REG_SOURCE | REG_MODE | REG_ENABLE));
            if *r == REG_MODE {
                assert_eq!(b & !MODE_MASK, 0);
            }
        }
        // Reserved bits that read back set are not a failure: only the bits Linux reads count.
        let mut p = Pmic::new();
        p.extra = Some((REG_MODE, 0x30));
        assert_eq!(p.start(pm6125).state, STATE_READY);
    }

    #[test]
    fn the_old_mode_values_were_an_input() {
        // 0x10 and 0x90 (written until 9 December) on an LV/MV GPIO: direction 0, an input.
        assert_eq!(0x10 & MODE_MASK, 0);
        assert_eq!(0x90 & MODE_MASK, 0);
        assert_eq!(MODE_OUTPUT & MODE_MASK, 1);
    }

    #[test]
    fn a_failed_write_or_read_back_stops_there_and_leaves_it_off() {
        // The arbiter denies EE0 this channel (status 4): nothing more, the level tried low again.
        let mut p = Pmic::new();
        p.refuse = Some((REG_SOURCE, 4));
        let s = p.start(pm6125);
        assert_eq!((s.state, s.refusal), (STATE_WRITE_FAILED, Some(Refusal { why: WHY_WRITE, apid: REG_SOURCE, value: 4 })));
        assert_eq!(p.writes, [(REG_SOURCE, SOURCE_OFF), (REG_SOURCE, SOURCE_OFF)]);
        // The level does not read back low (found high): the pin is never made an output.
        let mut p = Pmic::new();
        p.sticky = Some(REG_SOURCE);
        let s = p.start(pm6125);
        assert_eq!((s.state, s.refusal), (STATE_WRITE_FAILED, Some(Refusal { why: WHY_READBACK, apid: REG_SOURCE, value: 0x80 })));
        assert!(!p.writes.iter().any(|&(r, _)| r == REG_MODE), "never an output at a level that is not low: {:?}", p.writes);
        // MODE_CTL does not keep the output (found an input): not driven, not enabled.
        let mut p = Pmic::new();
        p.regs.insert(REG_MODE, 0x00);
        p.sticky = Some(REG_MODE);
        let s = p.start(pm6125);
        assert_eq!((s.state, s.refusal), (STATE_WRITE_FAILED, Some(Refusal { why: WHY_READBACK, apid: REG_MODE, value: 0x00 })));
        assert_eq!(p.writes, [(REG_SOURCE, SOURCE_OFF), (REG_MODE, MODE_OUTPUT), (REG_SOURCE, SOURCE_OFF)]);
        // No answer from the arbiter at all (status 0) for the enable.
        let mut p = Pmic::new();
        p.refuse = Some((REG_ENABLE, 0));
        assert_eq!(p.start(pm6125).refusal, Some(Refusal { why: WHY_WRITE, apid: REG_ENABLE, value: 0 }));
        // In none of them is the motor ever switched on.
        for refuse in [None, Some((REG_SOURCE, 2)), Some((REG_MODE, 8)), Some((REG_ENABLE, 4))] {
            let mut p = Pmic::new();
            p.refuse = refuse;
            p.start(pm6125);
            assert!(!p.writes.contains(&(REG_SOURCE, SOURCE_ON)), "on at bring-up: {:?}", p.writes);
        }
    }

    #[test]
    fn the_motor_is_switched_by_its_level_alone() {
        assert_eq!(level_writes(true), [(REG_SOURCE, 0x80)]);
        assert_eq!(level_writes(false), [(REG_SOURCE, 0x00)]);
        // apply names the first write refused.
        let mut seen = Vec::new();
        let r = apply(&[(REG_SOURCE, 0), (REG_MODE, 1)], &mut |r, b| {
            seen.push((r, b));
            if r == REG_SOURCE { 2 } else { 1 }
        });
        assert_eq!(r, Err(Refusal { why: WHY_WRITE, apid: REG_SOURCE, value: 2 }));
        assert_eq!(seen.len(), 2, "the others tried even so");
    }

    #[test]
    fn the_report_carries_every_byte_read() {
        let s = Survey::take(pm6125);
        let r = s.report(STATE_READY, None);
        assert_eq!(&r[..8], b"VIB1\x01\x00\x00\x00");
        assert_eq!(r[8], 0x01, "0x93's TYPE (the neighbour)");
        assert_eq!(&r[9..18], &[TYPE_GPIO; 9]);
        assert_eq!(r[18], 0x01, "0x9d's TYPE");
        assert_eq!(&r[20..29], &[0x10; 9]);
        assert_eq!(&r[30..40], &[0x10, 0x00, 0x80, 0x01, 0x90, 0x00, 0x01, 0x05, 0x02, 0x80]);
        let r = s.report(STATE_WRITE_FAILED, Some(Refusal { why: WHY_READBACK, apid: REG_MODE, value: 0x01 }));
        assert_eq!(&r[4..8], &[STATE_WRITE_FAILED, WHY_READBACK, REG_MODE, 0x01]);
        let none = surveyed(|_, _| None);
        let r = none.report(STATE_NO_MOTOR, none.check().err());
        assert_eq!(&r[4..8], &[STATE_NO_MOTOR, WHY_UNREAD, FIRST_GPIO, REG_TYPE]);
        assert!(r[8..36].iter().all(|&b| b == 0xff));
    }
}
