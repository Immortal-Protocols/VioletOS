use super::*;
use std::time::Duration;
use violet::device::TOUCH_UP;

const W: f32 = 234.0;
const AT: [f32; 2] = [63.0, 108.0];
fn pictures() -> HashMap<String, Picture> {
    [("yours", 0xFF20_6040u32), ("theirs", 0xFFE0_B060)].map(|(n, c)| (n.to_string(), Picture::of(vec![c; pics::W * pics::H]))).into_iter().collect()
}
fn drawn(s: &Seam) -> Canvas {
    let mut cv = Canvas::new(violet::W, violet::H);
    cv.fill(cv.bounds(), 0xFFFF_FFFF);
    s.draw(&mut cv, &pictures(), "theirs", AT, 0.0);
    cv
}
fn seam() -> Seam {
    Seam::new("yours".into(), W, false, [0.5; 2])
}
/// The colour at a point of the phone's screen.
fn px(cv: &Canvas, x: f32, y: f32) -> u32 {
    cv.get(fp::px(AT[0] + x), fp::px(AT[1] + y)) & 0xFF_FFFF
}

#[test]
fn a_straight_line_stands_between_yours_and_theirs() {
    let mut s = seam();
    for x in [117.0, 60.0, 175.0] {
        s.at.set(x);
        let cv = drawn(&s);
        // left of it one picture, right of it the other, at every height; the line is black and as wide everywhere but at its drop
        for y in [40.0, 120.0, 180.0, 340.0, 480.0] {
            assert_eq!([px(&cv, x - 8.0, y), px(&cv, x, y), px(&cv, x + 8.0, y)], [0x20_6040, 0, 0xE0_B060], "{x} {y}");
            let dark = (0..(W * SCALE) as i32).filter(|c| cv.get(fp::px(AT[0]) + c, fp::px(AT[1] + y)) & 0xFF_FFFF == 0).count();
            assert!((10..=11).contains(&dark), "{x} {y}: {dark}");
        }
        // its drop is round: as wide as it is high beside the line
        assert_eq!([px(&cv, x - 21.0, 260.0), px(&cv, x + 21.0, 260.0), px(&cv, x - 23.0, 260.0)], [0, 0, 0x20_6040]);
        // and it runs into the body at its head and its foot
        assert_eq!([px(&cv, x - 9.0, 0.5), px(&cv, x + 9.0, 519.0), px(&cv, x - 9.0, 20.0)], [0, 0, 0x20_6040]);
    }
}

#[test]
fn at_both_ends_it_sinks_into_the_body_and_only_the_drop_looks_out() {
    let mut s = seam();
    for (at, all) in [(-OUT, 0xE0_B060), (W + OUT, 0x20_6040)] {
        s.at.set(at);
        let cv = drawn(&s);
        let side = |d: f32| if at < 0.0 { d } else { W - d };
        for y in [40.0, 120.0, 400.0] {
            assert_eq!([px(&cv, side(1.0), y), px(&cv, 117.0, y)], [all; 2], "no line is left at {y}");
        }
        // (above the small sign in it)
        assert_eq!([px(&cv, side(10.0), 246.0), px(&cv, side(26.0), 260.0)], [0, all], "half of the drop");
    }
    // gone out for good there is nothing left of it: the phone is the picture alone. It is so in the last frame of its way already
    let mut alone = Canvas::new(violet::W, violet::H);
    alone.fill(alone.bounds(), 0xFFFF_FFFF);
    pics::phone(&mut alone, pictures().get("theirs"), AT[0], AT[1], W);
    s.at.set(Seam::gone() + 0.1);
    assert!(s.there() && drawn(&s).px[..] == alone.px[..]);
    s.goes(true, true);
    assert!(!s.there());
}

/// At its left end it waits, and comes back there: taken by a finger that is lost to it, or when what was put on is taken back.
#[test]
fn it_waits_at_the_left_end_where_it_would_hide_something() {
    let mut s = Seam::new("yours".into(), W, true, [0.0, 0.5]);
    assert!(s.there() && s.at.value == -OUT && s.near(63.0 + 20.0, 300.0, AT) && !s.near(180.0, 300.0, AT));
    s.goes(true, true);
    assert!(!s.there());
    s.goes(false, true);
    assert_eq!(s.at.value, -OUT);
    s.touch(TOUCH_DOWN, 60.0, 1_000, true);
    s.touch(TOUCH_MOVE, 70.0, 20_000, true);
    s.cancel();
    assert_eq!(s.at.target, -OUT);
}

#[test]
fn a_finger_has_it_only_near_the_line_and_it_follows_one_to_one() {
    let mut s = seam();
    assert!(s.near(180.0, 300.0, AT) && s.near(152.5, 120.0, AT) && s.near(207.5, 620.0, AT));
    assert!(!s.near(151.0, 300.0, AT) && !s.near(209.0, 300.0, AT) && !s.near(180.0, 100.0, AT) && !s.near(180.0, 660.0, AT));
    s.touch(TOUCH_DOWN, 190.0, 1_000, false);
    for k in 1..=10 {
        s.touch(TOUCH_MOVE, 190.0 - 6.0 * k as f32, 1_000 + 40_000 * k, false);
        assert!((s.at.value - (117.0 - 6.0 * k as f32)).abs() < 1e-3);
    }
    // let go slowly it stays about there; near an end it goes on into it; thrown it goes as well
    s.touch(TOUCH_UP, 130.0, 900_000, false);
    assert!((s.at.target - 57.0).abs() < 1.0, "{}", s.at.target);
    for (to, ms, end) in [(100.0, 400, -OUT), (280.0, 400, W + OUT)] {
        let mut s = seam();
        s.touch(TOUCH_DOWN, 180.0, 1_000, false);
        for k in 1..=10 {
            s.touch(TOUCH_MOVE, 180.0 + (to - 180.0) * k as f32 / 10.0, 1_000 + ms * 100 * k, false);
        }
        s.touch(TOUCH_UP, to, 1_000 + ms * 1000, false);
        assert_eq!(s.at.target, end, "{to}");
        // it arrives without passing its place
        let (mut t, mut last) = (violet::frame::time(), s.at.value);
        for _ in 0..90 {
            t += Duration::from_micros(16_667);
            violet::frame::stands_at(Some(t));
            s.step(t);
            assert!((s.at.value - end) * (last - end) >= 0.0, "past its end: {} {end}", s.at.value);
            last = s.at.value;
        }
        assert_eq!((s.at.value, s.step(t)), (end, false));
        // and from there it can be taken again
        assert!(s.near(63.0 + end.clamp(0.0, W), 300.0, AT));
    }
    violet::frame::stands_at(None);
}

/// A frame of it is drawn only where something is another than in the one before, and is then what the whole would be.
#[test]
fn only_the_strip_it_went_over_is_drawn_again() {
    for dark in [false, true] {
        let mut s = Seam { dark, ..seam() };
        let mut cv = drawn(&s);
        // (a clock of its own from the first line on, however busy the computer is)
        let mut t = Instant::now();
        violet::frame::stands_at(Some(t));
        for (n, to) in [300.0, 60.0, 180.0, 40.0].into_iter().enumerate() {
            s.at.to(to - 60.0, 0.0);
            for k in 0..60 {
                t += Duration::from_micros(16_667);
                violet::frame::stands_at(Some(t));
                s.step(t);
                let rooms = s.rooms(AT[0], AT[1]);
                assert!(rooms.len() <= 1 && rooms.first().is_none_or(|r| r.width() < 220), "{n} {k}: {rooms:?}");
                for r in rooms {
                    cv.set_clip(r);
                    cv.fill(r, 0xFFFF_FFFF);
                    s.draw(&mut cv, &pictures(), "theirs", AT, 0.0);
                }
                cv.reset_clip();
                let whole = drawn(&s);
                let first = (0..cv.px.len()).find(|i| cv.px[*i] != whole.px[*i]).map(|i| (i % violet::W, i / violet::W));
                assert_eq!(first, None, "{dark} {n} {k} at {}", s.at.value);
            }
            assert!(s.rooms(AT[0], AT[1]).is_empty(), "at rest nothing is drawn");
        }
    }
    violet::frame::stands_at(None);
}

/// How long a frame takes: `cargo test --release -p osstore how_long_the_line -- --ignored --nocapture`.
#[test]
#[ignore = "a clock"]
fn how_long_the_line_takes() {
    let (all, mut s) = (pictures(), seam());
    let mut cv = Canvas::new(violet::W, violet::H);
    s.draw(&mut cv, &all, "theirs", AT, 0.0);
    let begin = Instant::now();
    for k in 0..200 {
        s.at.set(40.0 + k as f32 * 0.8);
        s.step(begin);
        for r in s.rooms(AT[0], AT[1]) {
            cv.set_clip(r);
            s.draw(&mut cv, &all, "theirs", AT, 0.0);
        }
    }
    println!("{:.3} ms", begin.elapsed().as_secs_f64() * 5.0);
}
