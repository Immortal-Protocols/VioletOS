//! The handset's temperature readings and the load meter's arithmetic, as
//! pure functions (host-tested in test_cpufreq.rs).
//!
//! The battery's thermistor: MT6357 AUXADC channel 3 (BAT_TEMP), 12 bits of
//! 1.8 V, read straight (the factory tree's resistance-ratio 1:1). The
//! thermistor goes to ground with RBAT_PULL_UP_R (16.9 kOhm) to
//! RBAT_PULL_UP_VOLT (1.8 V) above it (factory tree, mtk_gauge), which is
//! MediaTek's pairing for a 10 kOhm NTC (BAT_NTC_10). The table is that
//! NTC's (B 3380: 25 C 10 kOhm, 0 C 27.2 kOhm, 60 C 3.0 kOhm), extended to
//! -40 and 100 C with the B equation. Not calibrated on this battery: it
//! read about 29 C at a desk.

/// (degrees C, ohms), coldest first.
const NTC_10K: [(i32, u32); 29] = [
    (-40, 214503), (-35, 158215), (-30, 118168), (-25, 89301), (-20, 68237), (-15, 53650),
    (-10, 42506), (-5, 33892), (0, 27219), (5, 22021), (10, 17926), (15, 14674), (20, 12081),
    (25, 10000), (30, 8315), (35, 6948), (40, 5834), (45, 4917), (50, 4161), (55, 3535),
    (60, 3014), (65, 2594), (70, 2243), (75, 1947), (80, 1697), (85, 1484), (90, 1304),
    (95, 1149), (100, 1016),
];
pub const PULL_UP_OHMS: u32 = 16_900;
pub const PULL_UP_MV: u32 = 1_800;

/// The battery's temperature in milli-degrees C from a BAT_TEMP sample (the
/// ADC word, ready bit and all), or None for a sample that is not ready or
/// a thermistor that reads open or shorted (outside -40 to 100 C).
pub fn battery_mc(sample: u16) -> Option<i32> {
    if sample & 0x8000 == 0 {
        return None;
    }
    let mv = u32::from(sample & 0xfff) * PULL_UP_MV / 4096;
    if mv == 0 || mv >= PULL_UP_MV {
        return None;
    }
    let ohms = PULL_UP_OHMS as u64 * mv as u64 / (PULL_UP_MV - mv) as u64;
    let ohms = ohms as u32;
    let (cold, hot) = (NTC_10K[0], NTC_10K[NTC_10K.len() - 1]);
    if ohms > cold.1 || ohms < hot.1 {
        return None;
    }
    for w in NTC_10K.windows(2) {
        let ((t0, r0), (t1, r1)) = (w[0], w[1]);
        if ohms <= r0 && ohms >= r1 {
            // Linear in resistance between the table's points.
            let span = (r0 - r1) as i64;
            let into = (r0 - ohms) as i64;
            return Some(t0 * 1000 + ((t1 - t0) as i64 * 1000 * into / span) as i32);
        }
    }
    None
}

/// The MT6357's own die (AUXADC channel 4, CHIP_TEMP) as millivolts: shown,
/// not used. Converting it needs the PMIC's eFuse calibration, which nothing
/// here reads.
pub fn chip_temp_mv(sample: u16) -> u32 {
    u32::from(sample & 0xfff) * PULL_UP_MV / 4096
}

/// The supervisor's load meter (system/supervisor/loadmeter.h): cumulative
/// counts of its windows, their length and the time others took in them.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct MeterCount {
    pub runs: u32,
    pub window: u64,
    pub busy: u64,
}
/// One read of the meter's page: its sequence number before, the counts,
/// the sequence number after.
pub type MeterRead = (u32, MeterCount, u32);
/// A consistent read under the meter's sequence number (odd while it
/// writes, changed if it wrote meanwhile): up to five tries, then the last.
pub fn meter_snapshot(mut read: impl FnMut() -> MeterRead) -> MeterCount {
    let mut r = read();
    for _ in 0..4 {
        if r.0 & 1 == 0 && r.0 == r.2 {
            break;
        }
        r = read();
    }
    r.1
}
/// Where core n's meter is in Power's status page (loadmeter.h LM_OFFSET and
/// its 0x20 stride): seq, runs, then window and busy as 64-bit words.
pub const METER_OFFSET: usize = 0xf00;
pub const METER_STRIDE: usize = 0x20;
/// One read of core `core`'s meter from the page's 32-bit words (`word(i)`:
/// the word at byte METER_OFFSET + METER_STRIDE core + 4 i).
pub fn meter_read(core: usize, word: impl Fn(usize) -> u32) -> MeterRead {
    let w = |i: usize| word((METER_OFFSET + METER_STRIDE * core) / 4 + i);
    let seq = w(0);
    let count = MeterCount { runs: w(1), window: w(2) as u64 | (w(3) as u64) << 32, busy: w(4) as u64 | (w(5) as u64) << 32 };
    (seq, count, w(0))
}
/// The load the governor follows with a meter on each of two cores (core 0:
/// the Open Runtime and the services; core 1: the app in front): the busier
/// one, or the one there is.
pub fn busier(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, None) | (None, a) => a,
    }
}
/// The cores the supervisor meters (loadmeter.h LM_METERS at most): 0 the
/// Open Runtime and the services, 1 the app in front, 2 and 3 Storage and
/// Radio with the background apps there (service_core.h).
pub const METERS: usize = 4;
/// The load the governor follows: the busiest metered core's, None when no
/// meter has given a figure (a meter that never ran gives none).
pub fn busiest(loads: &[Option<u32>]) -> Option<u32> {
    loads.iter().fold(None, |a, &b| busier(a, b))
}
/// Kicks the meter gets a second (the supervisor's LM_KICK_MS).
pub const METER_KICK_MS: u64 = 100;
/// No new window for this long reads as full load: the meter runs below
/// every other thread, so a saturated CPU starves it.
pub const METER_STARVED_MS: u64 = 350;
/// The load from the meter's counts since the last look.
pub struct Meter {
    last: MeterCount,
    at: u64,
    load: Option<u32>,
}
impl Meter {
    pub const fn new() -> Self {
        Self { last: MeterCount { runs: 0, window: 0, busy: 0 }, at: 0, load: None }
    }
    /// The busy share of the windows since the last look, raised by the
    /// share of kicks missed (the meter misses them when the CPU is busy;
    /// one missing is only the kick's phase). No meter (no window ever): None.
    pub fn load(&mut self, now: u64, c: MeterCount) -> Option<u32> {
        if c.runs == 0 {
            return None;
        }
        if c.runs == self.last.runs {
            if now.saturating_sub(self.at) >= METER_STARVED_MS {
                self.load = Some(100);
            }
            return self.load;
        }
        let measured = (c.busy.wrapping_sub(self.last.busy) * 100 / c.window.wrapping_sub(self.last.window).max(1)).min(100) as u32;
        let expected = (now.saturating_sub(self.at) / METER_KICK_MS).max(1) as u32;
        let got = c.runs.wrapping_sub(self.last.runs);
        let missed = if self.at != 0 && expected > got + 1 { (expected - got - 1) * 100 / expected } else { 0 };
        self.last = c;
        self.at = now;
        self.load = Some(measured.max(missed).min(100));
        self.load
    }
    /// The last figure, for `power hw 5`.
    pub fn last(&self) -> Option<u32> {
        self.load
    }
}
