use super::*;
use std::time::Duration;

const BAR: [Place; 4] = [(103.0, 82.0), (174.0, 72.0), (243.0, 76.0), (312.0, 72.0)];

struct Hand {
    s: Selector,
    now: Instant,
}
impl Hand {
    fn new(n: usize) -> Hand {
        let mut s = Selector::default();
        s.stands(&BAR, n);
        Hand { s, now: Instant::now() }
    }
    fn go(&mut self) -> Seen {
        self.now += Duration::from_micros(16_667);
        crate::frame::stands_at(Some(self.now));
        self.s.step(self.now, &BAR, None);
        self.s.seen(&BAR, None)
    }
    /// A finger, one picture later.
    fn to(&mut self, x: f32) -> (bool, Seen) {
        crate::frame::stands_at(Some(self.now));
        let ticks = self.s.goes(&BAR, x);
        (ticks, self.go())
    }
}
impl Drop for Hand {
    fn drop(&mut self) {
        crate::frame::stands_at(None);
    }
}

/// (The owner, 28 December: "I don't want them to have this lens effect that the one that I'm hovering over basically is larger".) A finger that comes has it within a few pictures, a shade darker and not a dot larger; then it goes with
/// that one to one.
#[test]
fn a_finger_has_it_at_once_one_to_one_and_no_larger() {
    let mut h = Hand::new(0);
    let was = h.s.seen(&BAR, None);
    assert_eq!((was.along(), was.across(56.0), was.tone(0xFFFF_FFFF, 0xFF0F_0F0F)), ((62.0, 144.0), 56.0, 0xFFFF_FFFF));
    (0..40).for_each(|_| assert!(h.to(103.0).1.across(56.0) <= 56.0));
    let held = h.s.seen(&BAR, None);
    assert_eq!((held.along(), held.across(56.0)), ((62.0, 144.0), 56.0), "it is as large as its place");
    let shade = 0xFF - (held.tone(0xFFFF_FFFF, 0xFF0F_0F0F) & 255);
    assert!((8..=16).contains(&shade), "one sees that it is held, and it is still white: {shade}");
    let mut h = Hand::new(0);
    let sizes: Vec<f32> = (0..7).map(|_| h.to(110.0).1.across(56.0)).collect();
    assert!(sizes.iter().all(|s| *s <= 56.0), "{sizes:?}");
    (0..30).for_each(|_| drop(h.to(110.0)));
    assert!((h.s.seen(&BAR, None).mid - 110.0).abs() < 0.05);
    let mut x = 110.0;
    for _ in 0..40 {
        x += 3.0;
        let now = h.to(x).1;
        assert!((now.mid - x).abs() < 0.05, "{x}: {now:?}");
    }
}

/// The tick is in the picture in which it is over the next one, once for each, there and back.
#[test]
fn it_ticks_as_it_passes_from_one_to_the_next() {
    let mut h = Hand::new(0);
    h.to(BAR[0].0);
    let mut ticks = Vec::new();
    for x in (0..57).map(|k| 103 + 4 * k).chain((0..57).rev().map(|k| 103 + 4 * k)) {
        let was = h.s.near();
        let ticked = h.to(x as f32).0;
        assert_eq!(ticked, h.s.near() != was);
        assert_eq!(h.s.near(), nearest(&BAR, (x as f32).min(312.0)));
        if ticked {
            ticks.push(h.s.near());
        }
    }
    assert_eq!(ticks, [1, 2, 3, 2, 1, 0]);
}

/// Fast it is drawn out, by a quarter at the most, and as much slimmer; as the finger gets slower that goes.
#[test]
fn fast_it_is_drawn_out_and_slimmer() {
    let mut h = Hand::new(0);
    (0..30).for_each(|_| drop(h.to(103.0)));
    let (mut most, mut slim) = (0.0f32, f32::MAX);
    for k in 1..=12 {
        let now = h.to(103.0 + 17.0 * k as f32).1;
        let (a, b) = now.along();
        (most, slim) = (most.max((b - a) / now.long), slim.min(now.across(56.0)));
    }
    assert!((1.15..=1.25).contains(&most) && (44.7..=50.0).contains(&slim), "{most} {slim}");
    (0..40).for_each(|_| drop(h.to(307.0)));
    assert!(h.s.seen(&BAR, None).drawn < 0.02);
    // (one that is as wide as a card loses no more than twenty of that)
    assert_eq!(Seen { drawn: 1.0, ..Seen::on((0.0, 50.0)) }.across(316.0), 296.0);
}

/// Let go of it falls into the nearest place, or the one it is thrown at, is past it once by a little, and rests in it within half a second as it lay there before.
#[test]
fn let_go_it_falls_into_its_place_and_past_it_once() {
    for (x, speed, to) in [(150.0, 0.0, 1), (128.0, 0.0, 0), (132.0, 700.0, 1), (132.0, 9000.0, 1), (110.0, 9000.0, 0), (330.0, 0.0, 3), (90.0, 0.0, 0)] {
        let mut h = Hand::new(0);
        (0..30).for_each(|_| drop(h.to(x)));
        assert_eq!(h.s.lets_go(&BAR, speed), to, "{x} at {speed}");
        let mid = BAR[to].0;
        let side = (mid - x).signum();
        let way: Vec<f32> = (0..60).map(|_| (h.go().mid - mid) * side).collect();
        let past = way.iter().fold(f32::MIN, |a, b| a.max(*b));
        assert!((0.0..6.0).contains(&past), "{x} at {speed}: {past}");
        let turns = way.windows(3).filter(|w| (w[1] - w[0]) * (w[2] - w[1]) < 0.0 && (w[1]).abs() > 0.25).count();
        assert!(turns <= 1, "{x}: {way:?}");
        assert!(way[28..].iter().all(|w| w.abs() < 0.3), "{x}: {way:?}");
        assert!(!h.s.moving() && h.s.seen(&BAR, None) == Seen::on(BAR[to]), "{:?}", h.s);
    }
}

/// Tapped it flies: it sets off from where it is, is drawn out in the middle of its way and never before or after that, and caught on its way it goes on from there.
#[test]
fn tapped_it_flies_and_can_be_caught() {
    let mut h = Hand::new(0);
    h.s.flies(&BAR, 3);
    let way: Vec<Seen> = (0..60).map(|_| h.go()).collect();
    let most = (0..60).max_by(|a, b| way[*a].drawn.total_cmp(&way[*b].drawn)).unwrap();
    assert!(way[most].drawn > 0.6 && (103.0 + 40.0..312.0 - 20.0).contains(&way[most].mid), "{most}: {:?}", way[most]);
    assert!(way[0].mid < 112.0 && way.windows(2).all(|w| (w[1].mid - w[0].mid).abs() < 26.0));
    assert_eq!(h.s.seen(&BAR, None), Seen::on(BAR[3]));
    // sent back half way, and caught by a finger
    let mut h = Hand::new(0);
    h.s.flies(&BAR, 3);
    let mut was = h.s.seen(&BAR, None).mid;
    let mut pace = 0.0;
    for k in 0..70 {
        if k == 8 { h.s.flies(&BAR, 1) }
        if k == 14 { h.s.goes(&BAR, 300.0); }
        let now = h.go().mid;
        let step = now - was;
        assert!((step - pace).abs() < 12.0, "{k}: no corner in its way: {pace} {step}");
        (was, pace) = (now, step);
    }
    assert!((was - 300.0).abs() < 0.1);
}

/// It goes with its pages wherever those are between two of them, and is as long as the place there; touched itself it goes its own way, and is theirs again when both are there. A finger that pushes the pages meanwhile has it without a leap.
#[test]
fn it_goes_with_its_pages() {
    let mut h = Hand::new(1);
    h.s = Selector::of_pages();
    let go = |h: &mut Hand, pages: f32, stand: bool| {
        h.now += Duration::from_micros(16_667);
        crate::frame::stands_at(Some(h.now));
        h.s.step(h.now, &BAR, Some((pages, stand)));
        h.s.seen(&BAR, Some(pages))
    };
    for k in 0..=20 {
        let t = k as f32 / 20.0;
        let now = go(&mut h, 1.0 + t, false);
        assert!((now.mid - (174.0 + 69.0 * t)).abs() < 0.01 && (now.long - (72.0 + 4.0 * t)).abs() < 0.01 && now.pressed == 0.0, "{t}: {now:?}");
    }
    assert_eq!((h.s.near(), between(&BAR, 208.5), place(&BAR, 1.5)), (2, 1.5, (208.5, 74.0)));
    // (what was not stepped yet is where the pages are all the same)
    assert_eq!(h.s.seen(&BAR, Some(0.0)).mid, BAR[0].0);
    (0..30).for_each(|_| drop(go(&mut h, 2.0, true)));
    h.s.flies(&BAR, 0);
    let mut was = go(&mut h, 1.9, false).mid;
    for k in 0..12 {
        if k == 6 { h.s.goes_with_pages(&BAR, 1.2) }
        let now = go(&mut h, 1.2, false).mid;
        assert!((now - was).abs() < 24.0, "{k}: {was} {now}");
        was = now;
    }
    (0..40).for_each(|_| drop(go(&mut h, 0.0, true)));
    assert_eq!(h.s.seen(&BAR, Some(0.0)), Seen::on(BAR[0]));
    h.s.flies(&BAR, 3);
    (0..60).for_each(|_| drop(go(&mut h, 3.0, true)));
    assert_eq!((h.s.by, h.s.moving()), (By::Pages, false));
}
