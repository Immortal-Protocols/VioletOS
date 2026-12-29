//! Night-light tests run by both existing compositor host suites.
use super::*;
use crate::display::night_light::{clock, Ambient, Settings, Tone};

fn schedule() -> Settings { "scheduled,20:00,07:00,100,run".parse().unwrap() }
fn adaptive() -> Settings { "adaptive,20:00,07:00,100,run".parse().unwrap() }
fn at(config: Settings, second: u32) -> Tone { Ambient::default().sample(config, second, 0, None) }

const WHITE: u32 = 0xffff_ffff;
const WARM: u32 = 0xffff_d7a5;

#[test]
fn settings_round_trip_as_one_value_and_reject_invalid_ranges() {
    for text in ["off,19:00,08:00,0,run", "scheduled,21:15,06:45,60,pause", "adaptive,20:00,07:00,100,run", "adaptive,20:00,07:00,80,warm"] {
        assert_eq!(text.parse::<Settings>().unwrap().to_string(), text);
    }
    for text in [
        "", "on,20:00,07:00,70,run", "off,00:00,00:00,50,run", "adaptive,24:00,07:00,70,run",
        "scheduled,20:00,07:60,70,run", "scheduled,20:00,07:00,101,run", "scheduled,20:00,07:00,70",
        "off,20:00,07:00,70,warm", "adaptive,20:00,07:00,70,later", "adaptive,20:00,07:00,70,run,extra",
    ] {
        assert!(text.parse::<Settings>().is_err(), "{text}");
    }
}

#[test]
fn overnight_fades_are_monotone_symmetric_and_neutral_outside_the_interval() {
    let cfg = schedule();
    let white = |second| at(cfg, second).pixel(WHITE);
    let start = clock("20:00").unwrap();
    let end = clock("07:00").unwrap();
    assert_eq!(white(start - 1), WHITE);
    assert_eq!(white(start), WHITE);
    assert_eq!(white(start + 1800), WARM);
    assert_eq!(white(86399), WARM);
    assert_eq!(white(0), WARM);
    assert_eq!(white(end), WHITE);
    assert_eq!(white(end + 1), WHITE);
    assert_eq!(white(86400), WHITE);
    for sec in 1..=1800 {
        assert_eq!(white(start + sec), white(end - sec));
        let prev = white(start + sec - 1).to_be_bytes();
        let curr = white(start + sec).to_be_bytes();
        for c in [2, 3] {
            assert!(curr[c] <= prev[c] && prev[c] - curr[c] <= 1);
        }
    }
}

#[test]
fn short_same_day_intervals_fit_both_fades_and_obey_strength() {
    let cfg = "scheduled,19:00,19:10,50,run".parse().unwrap();
    let white = |time| at(cfg, clock(time).unwrap()).pixel(WHITE);
    assert_eq!(white("00:00"), WHITE);
    assert_eq!(white("19:00"), WHITE);
    assert_eq!(white("19:05"), at(schedule(), clock("20:15").unwrap()).pixel(WHITE));
    assert!(white("19:05") < white("19:07") && white("19:07") < WHITE);
    assert_eq!(white("19:10"), WHITE);
}

#[test]
fn unavailable_or_invalid_lux_falls_back_to_the_schedule() {
    let mut ambient = Ambient::default();
    let baseline = at(schedule(), 0);
    for lux in [None, Some(f32::NAN), Some(f32::INFINITY), Some(-1.0), Some(999_999.0)] {
        assert_eq!(ambient.sample(adaptive(), 0, 1000, lux), baseline);
    }
    for _ in 0..180 { ambient.sample(adaptive(), 0, 1000, Some(400.0)); }
    assert_ne!(ambient.sample(adaptive(), 0, 1000, None), baseline);
    for _ in 0..180 { ambient.sample(adaptive(), 0, 1000, None); }
    assert_eq!(ambient.sample(adaptive(), 0, 0, None), baseline);
}

#[test]
fn an_outlier_after_sleep_and_noisy_indoor_light_cannot_flash_the_screen() {
    let mut ambient = Ambient::default();
    let mut blue = |ms, lux| ambient.sample(adaptive(), 0, ms, Some(lux)).pixel(WHITE) as u8;
    let dark = blue(1000, 5.0);
    assert!(blue(u32::MAX, 5000.0).abs_diff(dark) <= 7);
    for _ in 0..180 { blue(1000, 100.0); }
    let steady = blue(1000, 100.0);
    assert!(steady > dark);
    for _ in 0..60 {
        for lux in [98.0, 102.0] {
            assert!(blue(1000, lux).abs_diff(steady) <= 1);
        }
    }
}

#[test]
fn off_pause_and_zero_strength_restore_identity_and_reset_adaptation() {
    for cfg in [
        Settings::default(), "adaptive,20:00,07:00,100,pause".parse().unwrap(),
        "scheduled,20:00,07:00,100,pause".parse().unwrap(), "adaptive,20:00,07:00,0,run".parse().unwrap(),
    ] {
        let mut ambient = Ambient::default();
        ambient.sample(adaptive(), 0, 1000, Some(400.0));
        let tone = ambient.sample(cfg, 0, 1000, Some(0.0));
        for px in [0, WHITE, 0x7f12_3456, 0xff00_0000] { assert_eq!(tone.pixel(px), px); }
        assert_eq!(ambient.sample(adaptive(), 0, 0, None), at(schedule(), 0));
    }
}

#[test]
fn output_warms_app_and_system_rows_without_rewriting_either_surface() {
    let mut hw = Fake::new();
    let mut c = Compositor::new();
    let band = 32;
    c.scene.set_band(band);
    c.scene.set_front(9, 1, 1).unwrap();
    c.scene.damage.take();
    c.system_fill(&mut hw, Rect::new(0, 0, W, band), WHITE);
    let app = vec![0xff48_aaff; PIXELS];
    present(&mut c, &mut hw, 9, &app, Rect::new(0, 0, W, H)).unwrap();
    let before = hw.screen.clone();
    let tone = at(schedule(), 0);
    let output: Vec<_> = hw.screen[..PIXELS].iter().map(|&p| tone.pixel(p)).collect();
    let split = (W * band) as usize;
    assert!(output[..split].iter().all(|&p| p == WARM));
    assert!(output[split..].iter().all(|&p| p == tone.pixel(app[0]) && p != app[0]));
    assert_eq!(tone.pixel(0x7fff_ffff), 0x7fff_d7a5);
    assert_eq!(tone.pixel(0xff00_0000), 0xff00_0000);
    assert!(hw.screen == before && hw.open == app);
}

#[test]
fn manual_warm_ignores_time_and_light_until_resumed() {
    let cfg: Settings = "adaptive,20:00,07:00,100,warm".parse().unwrap();
    let mut ambient = Ambient::default();
    for second in [0, 7 * 3600, 12 * 3600, 20 * 3600] {
        assert!(!cfg.needs_ambient(second));
        assert_eq!(ambient.sample(cfg, second, 1000, Some(20_000.0)).pixel(WHITE), WARM);
    }
    assert!(adaptive().needs_ambient(0));
    assert!(!adaptive().needs_ambient(12 * 3600));
    assert_eq!(ambient.sample(adaptive(), 12 * 3600, 1000, None).pixel(WHITE), WHITE);
}

#[test]
fn every_fade_step_survives_ipc_and_bulk_conversion_matches_individual_pixels() {
    let pixels: Vec<_> = (0..300_u32).map(|n| n.wrapping_mul(0x9e37_79b9)).collect();
    let mut result = vec![0; pixels.len()];
    let mut previous = None;
    for step in 0..=1800 {
        let tone = at(schedule(), 20 * 3600 + step);
        assert_eq!(Tone::decode(tone.encode()), Some(tone));
        if previous == Some(tone) { continue; }
        previous = Some(tone);
        for offset in 0..4 {
            tone.render(&mut result[offset..], &pixels);
            assert!(result[offset..].iter().zip(&pixels).all(|(&dst, &src)| dst == tone.pixel(src)));
        }
    }
}

#[path = "../../../targets/moto-g-play-2024/pcc.rs"]
mod pcc;

#[test]
fn fogona_pcc_programs_only_the_diagonal_before_enabling_and_bypasses_on_off() {
    let mut writes = Vec::new();
    let warm = Tone::decode(0x285a).unwrap();
    pcc::program(warm.gains(), |address, value| writes.push((address, value)));
    let mode = pcc::PAGE + 0x700;
    assert_eq!(writes.pop(), Some((mode, 1)));
    assert_eq!(writes.len(), 33);
    for (index, &(address, value)) in writes.iter().enumerate() {
        assert_eq!(address, mode + 4 * (index + 1));
        assert_eq!(value, match index { 3 => 32768, 7 => 27648, 11 => 21248, _ => 0 });
    }
    writes.clear();
    pcc::program(Tone::NEUTRAL.gains(), |address, value| writes.push((address, value)));
    assert_eq!(writes, [(mode, 0)]);
}
