//! Power's two writers on one page: neither may touch the other's word.
#[path = "telemetry.rs"]
mod telemetry;
use telemetry::*;

/// audio.rs: up, down.
fn heard(page: &[u32]) -> (bool, bool) { (page[KEYS] & 5 == 5, page[KEYS] & 6 == 6) }

#[test]
fn battery_readings_press_no_key_and_keys_count_no_reading() {
    let mut p = [0u32; 1024];
    for n in 0..100u32 {
        unsafe { keys(p.as_mut_ptr(), Some(1), Some(0)) };
        assert_eq!((heard(&p), p[SAMPLES]), ((false, false), n * 3));
        for _ in 0..3 { unsafe { battery(p.as_mut_ptr(), [1, 33_000, 2, 1]) }; assert_eq!(heard(&p), (false, false)); }
        for _ in 0..25 { unsafe { keys(p.as_mut_ptr(), Some(1), Some(0)) }; }
        assert_eq!(p[SAMPLES], n * 3 + 3);
    }
    unsafe { keys(p.as_mut_ptr(), Some(0), Some(0)); assert_eq!(heard(&p), (true, false)); }
    unsafe { keys(p.as_mut_ptr(), Some(1), Some(3)); assert_eq!(heard(&p), (false, true)); }
    unsafe { keys(p.as_mut_ptr(), None, Some(3)); assert_eq!(p[KEYS], 0); }
}
/// No other word of the page is either writer's, and the supervisor reads the
/// word the readings are counted in.
#[test]
fn the_words_are_who_they_are_said_to_be() {
    let mut p = [7u32; 64];
    unsafe { battery(p.as_mut_ptr(), [1, 2, 3, 4]); keys(p.as_mut_ptr(), Some(1), Some(0)); }
    for (i, v) in p.iter().enumerate() { assert_eq!(*v != 7, [0, 1, 2, 3, 4, SAMPLES].contains(&i), "word {i}"); }
    let c = include_str!("fogona_supervisor.h");
    for (name, word) in [("SAMPLES", SAMPLES), ("MAH", MAH), ("ON_BATTERY", ON_BATTERY), ("ON_BATTERY_LEFT", ON_BATTERY_LEFT)] {
        assert!(c.contains(&format!("#define FG_POWER_{name} {word}u\n")), "{name}");
    }
    assert!(c.contains(".battery_seq = fg_power_sample ? fg_power_sample[FG_POWER_SAMPLES]"));
    for used in 5..=16 { assert!(used != SAMPLES); }
    assert!(!c.contains(&format!("fg_power_sample[{SAMPLES}]")));
}
/// The phone rests with the screen off and no wake lock, and the supervisor
/// reads the word Power writes (cpu_rest.h).
#[test]
fn the_rest_word_follows_the_screen_and_the_locks() {
    assert!(rests(false, 0));
    assert!(!rests(true, 0), "the screen is on");
    assert!(!rests(false, 1), "something plays or downloads behind a wake lock");
    let mut p = [7u32; 64];
    unsafe { rest(p.as_mut_ptr(), true) };
    assert_eq!(p[REST], 1);
    unsafe { battery(p.as_mut_ptr(), [1, 2, 3, 4]); keys(p.as_mut_ptr(), Some(1), Some(0)); }
    assert_eq!(p[REST], 1, "the other writers leave it");
    unsafe { rest(p.as_mut_ptr(), false) };
    assert_eq!(p[REST], 0);
    for (i, v) in p.iter().enumerate() { assert_eq!(*v != 7, [0, 1, 2, 3, 4, SAMPLES, REST].contains(&i), "word {i}"); }
    assert!(include_str!("cpu_rest.h").contains(&format!("enum {{ FG_POWER_REST = {REST} }};")));
    let c = include_str!("fogona_supervisor.h");
    assert!(c.contains("fg_power_sample[FG_POWER_REST] == 1u"));
    assert!(!c.contains(&format!("fg_power_sample[{REST}]")), "no other use of the word");
}
