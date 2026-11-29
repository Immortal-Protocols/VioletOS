//! The handset's temperature readings, as pure conversions (host-tested in
//! test_cpufreq.rs).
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
