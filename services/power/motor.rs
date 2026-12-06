//! The vibration motor's decisions: which PMIC peripheral may be driven, and
//! when a pattern's steps begin and end. Nothing here touches hardware: the
//! board (targets/moto-g-play-2024/power.rs) reads and writes the registers
//! and Power's loop (process.rs) asks for the next deadline. Host-tested:
//! `rustc --edition=2021 --test -O services/power/motor.rs`.
//!
//! The handset's motor (stock device tree: `ldo_vib`, "moto,vibrator-ldo",
//! `moto,vib-ldo-gpio = <&pm6125_gpios 9 0>`, pin function "normal",
//! input disabled) is a plain on/off motor whose supply is switched by
//! PM6125 GPIO9. GPIO1 is APID 0x94 (the camera drives it) and GPIO5 APID
//! 0x98 (volume up), so GPIO9 should be APID 0x9c. That is not known from
//! the arbiter's APID-to-PPID table (not mapped into Power), so before the
//! first write, every boot, the nine APIDs 0x94..=0x9c are read through the
//! observer and must all be GPIO peripherals of the LV/MV kind (TYPE 0x10,
//! SUBTYPE 0x10..=0x13): nine GPIOs in a row from GPIO1, as the PM6125 has
//! nine. Anything else, and the motor is never written.

/// A pattern has at most this many steps: ms on, off, on ... (the design's
/// longest, `error`, has five).
pub const MAX_STEPS: usize = 8;
/// No step lasts longer than this (a pattern from Runtime is clamped).
pub const MAX_STEP_MS: u16 = 500;
/// The shortest time the motor is on. An eccentric-mass motor takes time to
/// spin up: the design's `tick` is 4 ms, which may not be felt on this motor.
/// The design's values stand (4 ms changes nothing); if a tick cannot be
/// felt on the phone, 15 ms is the value to try (Android's own click on
/// such motors is 10-20 ms). Raising it lengthens every short pulse alike.
pub const MIN_ON_MS: u16 = 4;
/// Where no timekeeper wakes Power (an older supervisor), a pattern is
/// played at once with busy waits, and cut to this many ms (ending off) so
/// Power, and the Open Runtime's next request on its lane, is not held
/// longer than a frame (16.7 ms). Only `tick`, `press` and `commit` fit
/// whole; the others are shortened to their first pulse (at most 16 ms).
pub const SYNC_MAX_MS: u32 = 16;

// The PMIC peripherals (SPMI APIDs) and GPIO registers.
/// GPIO1, the first of the PM6125's nine GPIOs.
pub const FIRST_GPIO: u8 = 0x94;
/// GPIO9, the motor's supply.
pub const MOTOR: u8 = 0x9c;
/// The APIDs read: one either side of the nine, for the record only.
pub const SURVEY_FIRST: u8 = 0x93;
pub const SURVEY_LAST: u8 = 0x9d;
const SURVEYED: usize = (SURVEY_LAST - SURVEY_FIRST) as usize + 1;
pub const REG_TYPE: u8 = 0x04;
pub const REG_SUBTYPE: u8 = 0x05;
pub const REG_MODE: u8 = 0x40;
pub const REG_VIN: u8 = 0x41;
/// DIG_PULL_CTL and DIG_OUT_CTL (output buffer and drive strength): read
/// for the report only. A strength of 0 drives nothing, whatever the level.
pub const REG_PULL: u8 = 0x42;
pub const REG_SOURCE: u8 = 0x44;
pub const REG_OUT: u8 = 0x45;
pub const REG_ENABLE: u8 = 0x46;
pub const TYPE_GPIO: u8 = 0x10;
/// MODE_CTL: digital output, low (0x10) and high (0x90, as the camera drives
/// GPIO1, targets/moto-g-play-2024/camera.rs `pmic_gpio1_set`).
pub const MODE_OFF: u8 = 0x10;
pub const MODE_ON: u8 = 0x90;
/// DIG_OUT_SOURCE_CTL of an LV/MV GPIO: source 0 ("normal"), bit 7 inverts
/// it. Linux's pinctrl-spmi-gpio sets an LV/MV output's level here (its
/// MODE_CTL only says output), so the motor is switched in both registers.
pub const SOURCE_OFF: u8 = 0x00;
pub const SOURCE_ON: u8 = 0x80;
/// EN_CTL: the peripheral enabled.
pub const ENABLE: u8 = 0x80;

/// An LV/MV GPIO (GPIO_LV, GPIO_MV, GPIO_LV_VIN2, GPIO_MV_VIN3): the
/// register layout above. Other GPIO subtypes keep the level elsewhere.
pub fn lv_mv(subtype: u8) -> bool {
    (0x10..=0x13).contains(&subtype)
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

/// The writes that switch the motor, in order, on APID 0x9c's channel.
/// On: MODE_CTL output high, then the LV/MV source inverted (high). Off: the
/// other way round, so the pin never goes high on the way off.
pub fn level_writes(on: bool) -> [(u8, u8); 2] {
    if on {
        [(REG_MODE, MODE_ON), (REG_SOURCE, SOURCE_ON)]
    } else {
        [(REG_SOURCE, SOURCE_OFF), (REG_MODE, MODE_OFF)]
    }
}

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

/// Every boot: the reads, the gate, and only once it passed the motor set
/// off and enabled, each register read back. `read(apid, register)` is the
/// observer; `write(register, byte)` is APID 0x9c's write channel and is
/// never called unless the gate passed. A write or read-back that fails
/// leaves the motor not driven (state 3), with the off writes tried again.
pub fn bring_up(mut read: impl FnMut(u8, u8) -> Option<u8>, mut write: impl FnMut(u8, u8) -> u8) -> Start {
    let survey = Survey::take(&mut read);
    if let Err(refusal) = survey.check() {
        return Start { survey, state: STATE_NO_MOTOR, refusal: Some(refusal) };
    }
    let off = level_writes(false);
    let mut done = apply(&off, &mut write).and_then(|()| apply(&[(REG_ENABLE, ENABLE)], &mut write));
    if done.is_ok() {
        for (reg, byte) in [off[0], off[1], (REG_ENABLE, ENABLE)] {
            let got = read(MOTOR, reg);
            if got != Some(byte) {
                done = Err(Refusal { why: WHY_READBACK, apid: reg, value: got.unwrap_or(0xff) });
                break;
            }
        }
    }
    match done {
        Ok(()) => Start { survey, state: STATE_READY, refusal: None },
        Err(refusal) => {
            let _ = apply(&off, &mut write);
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

    /// The gate: all nine of 0x94..=0x9c LV/MV GPIOs, and GPIO9's own
    /// registers readable. Ok means APID 0x9c may be written.
    pub fn check(&self) -> Result<(), Refusal> {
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
    /// 0x8e (TYPE 0x01) beyond, GPIO9 output low and enabled.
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

    #[test]
    fn the_gate_passes_nine_lv_mv_gpios_in_a_row() {
        let s = Survey::take(pm6125);
        assert_eq!(s.check(), Ok(()));
        // The neighbours are only recorded: a GPIO beside the nine is no reason to refuse.
        let s = Survey::take(|a, r| if a == SURVEY_LAST { pm6125(MOTOR, r) } else { pm6125(a, r) });
        assert_eq!(s.check(), Ok(()));
    }

    #[test]
    fn the_gate_refuses_anything_else() {
        let with = |apid: u8, reg: u8, v: Option<u8>| Survey::take(move |a, r| if (a, r) == (apid, reg) { v } else { pm6125(a, r) }).check();
        // A gap in the run: 0x9a is not a GPIO, so 0x9c cannot be GPIO9.
        assert_eq!(with(0x9a, REG_TYPE, Some(0x21)), Err(Refusal { why: WHY_NOT_GPIO, apid: 0x9a, value: 0x21 }));
        // The motor's own APID something else.
        assert_eq!(with(MOTOR, REG_TYPE, Some(0x01)), Err(Refusal { why: WHY_NOT_GPIO, apid: MOTOR, value: 0x01 }));
        // GPIO1 (the camera's) not a GPIO: the count is off.
        assert_eq!(with(FIRST_GPIO, REG_TYPE, Some(0x01)), Err(Refusal { why: WHY_NOT_GPIO, apid: FIRST_GPIO, value: 0x01 }));
        // A GPIO of another layout: its level is not where these writes put it.
        assert_eq!(with(MOTOR, REG_SUBTYPE, Some(0x09)), Err(Refusal { why: WHY_SUBTYPE, apid: MOTOR, value: 0x09 }));
        // The observer silent for any of them.
        assert_eq!(with(0x97, REG_TYPE, None), Err(Refusal { why: WHY_UNREAD, apid: 0x97, value: REG_TYPE }));
        assert_eq!(with(0x97, REG_SUBTYPE, None), Err(Refusal { why: WHY_UNREAD, apid: 0x97, value: REG_SUBTYPE }));
        assert_eq!(with(MOTOR, REG_ENABLE, None), Err(Refusal { why: WHY_UNREAD, apid: MOTOR, value: REG_ENABLE }));
        // Nothing answers at all (another board, a dead bus).
        assert_eq!(Survey::take(|_, _| None).check(), Err(Refusal { why: WHY_UNREAD, apid: FIRST_GPIO, value: REG_TYPE }));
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
    }

    impl Pmic {
        fn new() -> Self {
            Pmic { regs: [(REG_MODE, 0x01), (REG_SOURCE, 0x80), (REG_ENABLE, 0x00)].into(), writes: Vec::new(), refuse: None, sticky: None }
        }
        fn start(&mut self, survey: impl Fn(u8, u8) -> Option<u8>) -> Start {
            let regs = std::cell::RefCell::new(&mut *self);
            bring_up(
                |a, r| if a == MOTOR && matches!(r, REG_MODE | REG_SOURCE | REG_ENABLE) { regs.borrow().regs.get(&r).copied() } else { survey(a, r) },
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
            Survey::take(|_, _| None),
            Survey::take(|a, r| if (a, r) == (0x9a, REG_TYPE) { Some(0x21) } else { pm6125(a, r) }),
            Survey::take(|a, r| if (a, r) == (MOTOR, REG_SUBTYPE) { Some(0x09) } else { pm6125(a, r) }),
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
    }

    #[test]
    fn bring_up_sets_off_then_enables_and_reads_back() {
        let mut p = Pmic::new();
        let s = p.start(pm6125);
        assert_eq!((s.state, s.refusal), (STATE_READY, None));
        assert_eq!(p.writes, [(REG_SOURCE, SOURCE_OFF), (REG_MODE, MODE_OFF), (REG_ENABLE, ENABLE)], "the level low before the mode is output");
        // The report keeps what was found before the writes.
        assert_eq!((s.survey.mode, s.survey.source, s.survey.enable), (Some(0x01), Some(0x80), Some(0x00)));
    }

    #[test]
    fn a_failed_write_or_read_back_leaves_it_not_driven_and_off() {
        // The arbiter denies EE0 this channel (status 4): no enable, off tried again.
        let mut p = Pmic::new();
        p.refuse = Some((REG_SOURCE, 4));
        let s = p.start(pm6125);
        assert_eq!((s.state, s.refusal), (STATE_WRITE_FAILED, Some(Refusal { why: WHY_WRITE, apid: REG_SOURCE, value: 4 })));
        assert_eq!(p.writes, [(REG_SOURCE, 0), (REG_MODE, MODE_OFF), (REG_SOURCE, 0), (REG_MODE, MODE_OFF)]);
        assert!(!p.writes.iter().any(|&w| w == (REG_MODE, MODE_ON) || w == (REG_SOURCE, SOURCE_ON)), "never on");
        // MODE_CTL does not keep 0x10 (another layout than assumed): not driven.
        let mut p = Pmic::new();
        p.sticky = Some(REG_MODE);
        let s = p.start(pm6125);
        assert_eq!((s.state, s.refusal), (STATE_WRITE_FAILED, Some(Refusal { why: WHY_READBACK, apid: REG_MODE, value: 0x01 })));
        assert_eq!(&p.writes[3..], [(REG_SOURCE, SOURCE_OFF), (REG_MODE, MODE_OFF)], "off tried again");
        // No answer from the arbiter at all (status 0).
        let mut p = Pmic::new();
        p.refuse = Some((REG_ENABLE, 0));
        assert_eq!(p.start(pm6125).refusal, Some(Refusal { why: WHY_WRITE, apid: REG_ENABLE, value: 0 }));
    }

    #[test]
    fn level_writes_never_pass_through_high_on_the_way_off() {
        assert_eq!(level_writes(true), [(REG_MODE, MODE_ON), (REG_SOURCE, SOURCE_ON)]);
        assert_eq!(level_writes(false), [(REG_SOURCE, SOURCE_OFF), (REG_MODE, MODE_OFF)]);
        // apply tries every write and names the first refused.
        let mut seen = Vec::new();
        let r = apply(&level_writes(false), &mut |r, b| {
            seen.push((r, b));
            if r == REG_SOURCE { 2 } else { 1 }
        });
        assert_eq!(r, Err(Refusal { why: WHY_WRITE, apid: REG_SOURCE, value: 2 }));
        assert_eq!(seen.len(), 2, "MODE_CTL off tried even so");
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
        let none = Survey::take(|_, _| None);
        let r = none.report(STATE_NO_MOTOR, none.check().err());
        assert_eq!(&r[4..8], &[STATE_NO_MOTOR, WHY_UNREAD, FIRST_GPIO, REG_TYPE]);
        assert!(r[8..36].iter().all(|&b| b == 0xff));
    }
}
