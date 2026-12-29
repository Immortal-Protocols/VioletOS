use super::*;
use crate::{faceplate::SCALE, Color};
use std::time::Duration;

const FIRST: Color = 0xFFFF_FFFF;
const SECOND: Color = 0xFFFF_0000;
const THIRD: Color = 0xFF00_FF00;

fn paint(tone: Color) -> impl FnOnce(&mut Canvas) {
    move |c| c.fill(c.bounds(), tone)
}
fn flat(tone: Color) -> Canvas {
    let mut c = Canvas::new(crate::W, crate::H);
    c.px.fill(tone);
    c
}
/// The colours at the left and the right end of the glass.
fn ends(p: &Pages<u32>) -> (Color, Color) {
    let mut c = flat(0);
    p.draw(&mut c);
    (c.px[800 * crate::W] | 0x07_0707, c.px[800 * crate::W + crate::W - 1])
}
fn there(p: &mut Pages<u32>, mut now: Instant) -> (usize, bool) {
    for n in 1..90 {
        now += Duration::from_micros(16_667);
        if let Some(came) = p.step(now) {
            return (n, came);
        }
    }
    panic!("it never is")
}

#[test]
fn a_page_comes_and_is_swiped_back_and_nothing_is_drawn_for_it() {
    let now = Instant::now();
    let mut p: Pages<u32> = Pages::begin();
    p.opens(&flat(FIRST), now, paint(SECOND));
    assert_eq!((p.comes(), p.at()), (Some(true), crate::W as f32));
    assert_eq!(there(&mut p, now).1, true);
    // while it stands the one under it is drawn ahead
    assert_eq!((0..20).take_while(|_| p.ahead(1, paint(FIRST))).count(), 8);
    // a finger that scrolls is none, one that goes across is, and has the page from there on
    assert!(!p.down(200.0, 400.0, 0, true));
    assert_eq!((p.moved(203.0, 420.0, 16_000), p.moved(290.0, 420.0, 32_000), p.up(290.0, 420.0, 40_000)), (Swipe::Not, Swipe::Not, None));
    assert!(!p.down(200.0, 400.0, 0, true) && p.moved(210.0, 401.0, 16_000) == Swipe::Not);
    let Swipe::Begins(at) = p.moved(260.0, 402.0, 32_000) else { panic!("it goes across") };
    p.takes(Some(&flat(SECOND)), |c| c.set_clip(crate::Rect::new(0, 0, 9, 9)), 1, |_| panic!("it is there"), now);
    p.hold(at);
    // it lies where it lay, and goes from there with the finger: where that is by the next frame, the next frame says
    assert!(p.at() == 0.0 && !p.moving() && p.held());
    assert_eq!(p.moved(300.0, 402.0, 48_000), Swipe::Goes);
    assert_eq!(p.step(now + Duration::from_secs(2)), None);
    assert_eq!((p.at(), ends(&p).1), (100.0 * SCALE, SECOND));
    assert!(!p.wants(now + Duration::from_secs(2)), "it rests under the finger");
    let (goes, speed) = p.up(300.0, 402.0, 56_000).unwrap();
    assert!(goes && speed > 0.0);
    p.leaves(speed, now);
    assert!(p.down(200.0, 400.0, 0, false), "it is not gone yet");
    let (frames, came) = there(&mut p, now);
    assert!(!came && frames < 18, "{frames}");
    assert_eq!(ends(&p), (FIRST, FIRST), "it is gone, in this frame too");
    assert!(!p.down(200.0, 400.0, 0, false));
    // without a page to go back to, or on what goes sideways itself, it is never the swipe
    assert!(!p.down(200.0, 400.0, 0, false) && p.moved(300.0, 400.0, 16_000) == Swipe::Not);
}

/// Let go, whenever between two pictures that is, a page goes on in the same way: its next step is never shorter than the one before it, and the same whenever the finger lifted.
#[test]
fn let_go_the_next_step_is_no_shorter() {
    let step_after = |late: u64, speed: f64| {
        let (t0, us0) = (Instant::now(), crate::faceplate::back::touch_time(Instant::now()));
        let frame = |n: u64| t0 + Duration::from_micros(n * 16_667);
        let x = |us: u64| (20.0 + speed * us as f64 / 1e6) as f32;
        let mut p: Pages<u32> = Pages::begin();
        p.down(x(0), 400.0, us0, true);
        let (mut touch, mut at) = (0u64, Vec::new());
        for n in 1..=13u64 {
            while (touch + 1) * 8_333 + 2_000 < n * 16_667 {
                touch += 1;
                if let Swipe::Begins(so) = p.moved(x(touch * 8_333), 400.0, us0 + touch * 8_333) {
                    p.takes(Some(&flat(SECOND)), |_| {}, 1, paint(FIRST), frame(n));
                    p.hold(so);
                }
            }
            p.step(frame(n));
            at.push(p.at());
        }
        let lifts = 13 * 16_667 + late;
        let (goes, v) = p.up(x(lifts), 400.0, us0 + lifts).unwrap();
        assert!(goes);
        p.leaves(v, t0 + Duration::from_micros(lifts));
        p.step(frame(14));
        at.push(p.at());
        let steps: Vec<f32> = at.windows(2).map(|w| w[1] - w[0]).collect();
        let (before, after) = (steps[steps.len() - 2], steps[steps.len() - 1]);
        assert!(after > 0.95 * before, "lifted {late} us after a picture, {speed} a second: {before} and then {after}");
        after
    };
    for speed in [500.0, 1100.0] {
        let all = [500, 5_000, 10_000, 15_500].map(|late| step_after(late, speed));
        let (least, most) = (all.into_iter().fold(f32::MAX, f32::min), all.into_iter().fold(0.0, f32::max));
        assert!(most < 1.08 * least, "{speed} a second: {all:?}");
    }
}

#[test]
fn it_can_be_turned_round_wherever_it_is() {
    let now = Instant::now();
    let later = now + Duration::from_millis(90);
    let mut p: Pages<u32> = Pages::begin();
    p.opens(&flat(FIRST), now, paint(SECOND));
    p.step(later);
    let was = p.at();
    assert!(was > 40.0);
    // a page that still comes: a finger further in on it has it from where it is, and draws it no further in; a tap there is nobody's
    assert!(p.down(300.0, 400.0, 0, false) && p.down(300.0, 400.0, 0, true));
    let Swipe::Begins(at) = p.moved(316.0, 400.0, 16_000) else { panic!() };
    p.takes(Some(&flat(0)), |_| panic!("both are pictures"), 1, |_| panic!("both are pictures"), later);
    p.hold(at);
    assert_eq!((p.at(), ends(&p)), (was, (ends(&p).0, SECOND)));
    p.up(316.0, 400.0, 20_000).unwrap();
    p.leaves(900.0, later);
    // and while that goes another swipe takes the page it uncovers, over the one under that
    p.step(later + Duration::from_millis(33));
    p.takes(Some(&flat(0)), |_| panic!("its picture is there"), 2, paint(THIRD), later);
    p.hold(300.0);
    assert_eq!(ends(&p).1, FIRST);
    p.stays(0.0, later);
    assert!(there(&mut p, later).1);
    assert_eq!(ends(&p).1, FIRST, "it is there");
    // under a box that asks its picture is the one that lies there
    p.under.px.fill(SECOND);
    p.takes(None, |_| panic!("not from the glass"), 3, paint(FIRST), later);
    p.hold(200.0);
    assert_eq!(ends(&p).1, SECOND);
    // a page that opens from one that is not there yet lies over that
    p.stays(0.0, later);
    p.opens(&flat(0), later, paint(THIRD));
    assert_eq!(p.under.px[0], SECOND);
}
