#[path = "../../../services/display/flip_meter.rs"]
mod meter;
use meter::FlipMeter;

#[test]
fn retirement_counts_panel_gaps_and_arm_delay_separately() {
    let mut meter = FlipMeter::default();
    for n in [0xffff_ffff, 0, 1, 3, 7, 7, 40, 39] {
        meter.observe(n, 0, 28_800, 19_200, n != 3);
    }
    assert_eq!(meter.words[..10], [39, 8, 7, 2, 1, 1, 3, 4, 12_000, 8]);
}
#[test]
fn bad_timer_samples_do_not_change_delay_denominator() {
    let mut meter = FlipMeter::default();
    meter.words[1] = u32::MAX;
    meter.observe(1, 0, 0, 0, false);
    meter.observe(2, 0, 1_920_000, 19_200, false);
    assert_eq!(meter.words[..10], [2, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn retirement_time_is_independent_of_panel_count_and_handles_wrap() {
    let mut m = FlipMeter::default();
    let mut t = u32::MAX - 5000;
    for micros in [0, 16667, 16650, 33000, 200, 50000] {
        t = t.wrapping_add(micros);
        m.observe(42, t, 0, 1000, true);
    }
    assert_eq!(m.words[6], 5);
    assert_eq!(m.words[10..], [1, 2, 1, 1]);
}
