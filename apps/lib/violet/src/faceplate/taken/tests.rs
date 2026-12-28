use super::*;
use crate::faceplate::{feel, kit, look, studio as st, Typography};
use crate::shop::parts;

/// On the test's own clock.
fn on<T>(now: Instant, f: impl FnOnce() -> T) -> T {
    crate::frame::stands_at(Some(now));
    let out = f();
    crate::frame::stands_at(None);
    out
}
fn dressed() -> std::sync::MutexGuard<'static, ()> {
    let lock = look::hold_worn();
    look::wear(look::settings_from(&look::PHONE_BASE));
    lock
}

const PICTURE: Duration = Duration::from_micros(16_667);
const PITCH: f32 = st::GRID_ROW_H + st::GAP;
const TOP: f32 = 180.0;
const WORDS: [[&str; 3]; 8] = [
    ["Water", "Pump behind the school works again", "Today"],
    ["Radio", "News on 102.4 at seven and at nineteen", "Yesterday"],
    ["Tape for Sunday", "Side A, Grey room, Line out", "21 December"],
    ["Shopping", "Milk, bread, two lemons", "20 December"],
    ["Ideas", "A clock that shows the tide", "18 December"],
    ["Letter", "Dear all, it was a long summer", "11 December"],
    ["Packing", "Boots, rope, the small stove", "3 December"],
    ["Songs", "Two for the road", "1 December"],
];

/// A list on a phone in a hand: what an application does with this.
struct List {
    taken: Taken,
    f: Typography,
    rows: Vec<usize>,
    /// What can be had back: where it stood, and which it was.
    gone: Vec<(usize, usize)>,
    said: Vec<Did>,
    off: f32,
    now: Instant,
    cv: Canvas,
    y: f32,
    shots: Option<(String, usize)>,
}
impl List {
    fn new() -> List {
        List::with(Taken::default(), false)
    }
    fn with(taken: Taken, night: bool) -> List {
        let mut l = List { taken, f: Typography::load(), rows: (0..8).collect(), gone: Vec::new(), said: Vec::new(), off: 0.0, now: Instant::now(), cv: Canvas::new(crate::W, crate::H), y: 0.0, shots: None };
        l.cv.in_the_dark(night);
        l.draw();
        l
    }
    fn place(&self, id: usize) -> Rect {
        let n = self.rows.iter().position(|r| *r == id).unwrap() as f32;
        kit::place([st::EDGE, TOP + n * PITCH - self.off, kit::W, st::GRID_ROW_H])
    }
    fn row(cv: &mut Canvas, f: &Typography, id: usize, y: f32) {
        let [name, line, day] = WORDS[id];
        kit::tile(cv, [st::EDGE, y, kit::W, st::GRID_ROW_H], st::TILE);
        kit::lines(cv, f, [y, st::GRID_ROW_H], st::COLUMN, 270.0, &[(name, st::INK), (line, parts::SOFT_TILE)]);
        f.label_end(cv, parts::body(), day, kit::LINE_END, y + 20.0, parts::SOFT_TILE);
    }
    fn draw(&mut self) {
        let (cv, taken, off) = (&mut self.cv, &self.taken, snap(self.off));
        st::page(cv);
        taken.scrolled(off);
        cv.shifted(-px(off), |cv| {
            kit::name(cv, &self.f, "Notes", 0.0, st::NAME_TOP - off);
            let mut y = TOP - off;
            for &id in &self.rows {
                let (there, up) = taken.row(id, kit::place([st::EDGE, y, kit::W, st::GRID_ROW_H]), PITCH);
                if there {
                    List::row(cv, &self.f, id, y);
                }
                y += PITCH - up;
                cv.shift_by(-px(up));
            }
        });
        taken.draw(cv);
        taken.edge(cv);
        if let Some((dir, n)) = &mut self.shots {
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/{n:03}.ppm"), out).unwrap();
            *n += 1;
        }
    }
    /// The next picture.
    fn frame(&mut self) -> Did {
        self.now += PICTURE;
        let did = on(self.now, || self.taken.advance());
        match did {
            Did::Takes(id) => {
                let at = self.rows.iter().position(|r| *r == id).unwrap();
                self.gone.push((at, self.rows.remove(at)));
            }
            Did::Brings => {
                let (at, id) = self.gone.pop().unwrap();
                self.rows.insert(at, id);
            }
            Did::Gone => drop(self.gone.remove(0)),
            Did::Nothing => {}
        }
        if did != Did::Nothing {
            self.said.push(did);
        }
        self.draw();
        did
    }
    fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| {
            self.frame();
        });
    }
    fn heard(&mut self) -> Vec<Did> {
        std::mem::take(&mut self.said)
    }
    /// A finger comes down at `x` on the middle of a row.
    fn down(&mut self, id: usize, x: f32) {
        let r = self.place(id);
        self.y = middle(r);
        on(self.now, || self.taken.begin(Some((id, r)), px(x), px(self.y), touch_time(self.now)));
    }
    fn grabs(&mut self, x: f32, y: f32) -> bool {
        self.y = y;
        on(self.now, || self.taken.grabs(px(x), px(y), touch_time(self.now)))
    }
    /// It goes from x to x in so many pictures, twice as many touches as pictures (one that rests says nothing); `look`: at each picture, with where the finger is by then.
    fn drag(&mut self, from: f32, to: f32, pictures: usize, mut look: impl FnMut(&List, f32)) {
        for i in 0..pictures {
            for (part, ms) in [(0.45, 7.5), (1.0, 16.0)] {
                let x = from + (to - from) * (i as f32 + part) / pictures as f32;
                let at = self.now + Duration::from_secs_f32(ms / 1000.0);
                if from != to {
                    on(at, || self.taken.follow(px(x), px(self.y), touch_time(at)));
                }
            }
            self.frame();
            look(self, from + (to - from) * (i as f32 + 1.0) / pictures as f32);
        }
    }
    fn lift(&mut self, x: f32) -> bool {
        let at = self.now + Duration::from_millis(3);
        on(at, || self.taken.release(px(x), px(self.y), touch_time(at)))
    }
    /// A push from the right to so far to the left, and let go.
    fn throws(&mut self, id: usize, by: f32, pictures: usize) {
        self.down(id, 320.0);
        self.drag(320.0, 320.0 - by, pictures, |_, _| {});
        self.lift(320.0 - by);
    }
    fn x(&self, id: usize) -> f32 {
        self.taken.things.iter().find(|t| t.id == id).map_or(0.0, |t| t.x.v())
    }
}

/// Where the row begins in the canvas's rows, and a strip of it over its words, where there is nothing but its own ground.
fn strip(r: Rect) -> std::ops::Range<i32> {
    r.y0 + 8..r.y0 + 30
}
fn is(c: &Canvas, x: i32, y: i32) -> u32 {
    c.get(x, y) & 0xff
}

/// Pushed a little and let go, the row is where it was, dot for dot, and nobody hears of it.
#[test]
fn a_row_pushed_a_little_comes_back() {
    let _look = dressed();
    let mut l = List::new();
    let was = l.cv.px.to_vec();
    l.down(2, 320.0);
    l.drag(320.0, 240.0, 14, |_, _| {});
    l.drag(240.0, 240.0, 8, |_, _| {});
    assert!(l.taken.engaged() && (l.x(2) - 80.0).abs() < 0.02 && !l.taken.animating(), "it is with the finger, and rests as that does: {}", l.x(2));
    assert!(l.lift(240.0) && l.taken.animating());
    let mut at = vec![l.x(2)];
    while l.taken.animating() {
        l.frame();
        at.push(l.x(2));
    }
    assert!(at.windows(2).all(|w| w[1] <= w[0]) && at.iter().all(|x| *x >= 0.0), "one way, and never past its place: {at:?}");
    assert!(l.cv.px[..] == was[..] && l.heard().is_empty() && !l.taken.engaged() && l.taken.due().is_none() && l.rows.len() == 8);
}

/// The row is under the finger, to the pixel, and stays as light as it is: what can be seen of it is what it was, only farther to the left. (Black ran along it before.)
#[test]
fn a_row_goes_with_the_finger_and_never_changes_its_colour() {
    let _look = dressed();
    let mut l = List::new();
    let (was, r) = (l.cv.px.to_vec(), l.place(2));
    l.down(2, 330.0);
    let mut n = 0;
    l.drag(330.0, 130.0, 40, |l, finger| {
        n += 1;
        let x = px(l.x(2));
        // (what the finger was ahead of it is taken up by now)
        assert!(n < 14 || (330.0 - finger - l.x(2)).abs() < 2.5, "picture {n}: the finger at {}, the row at {}", 330.0 - finger, l.x(2));
        let hill = px(MEETS + DEEPER.0) + 2;
        for y in (r.y0..r.y1).step_by(3) {
            for x1 in hill.max(r.x0 - x)..crate::W as i32 - x {
                assert_eq!(l.cv.get(x1, y), was[y as usize * crate::W + (x1 + x) as usize], "picture {n}: at {x1} {y}");
            }
        }
    });
    // by itself it goes between the pixels as well, and is still nothing but itself
    l.lift(130.0);
    for _ in 0..12 {
        l.frame();
        let end = px(352.0 - l.x(2) - WAITS * l.taken.things[0].closed.v()) - 40;
        for y in strip(r).filter(|y| *y < r.y0 + l.taken.things[0].room() - 40) {
            for x in px(MEETS + DEEPER.0) + 2..end {
                assert_eq!(is(&l.cv, x, y), st::TILE & 0xff, "{x} {y}");
            }
        }
    }
}

/// With a finger that goes evenly it goes evenly; let go it goes on at that finger's speed, never stops and never turns until it is out of sight.
#[test]
fn let_go_it_goes_on_as_it_went() {
    let _look = dressed();
    for (by, pictures) in [(150.0, 30), (150.0, 12), (80.0, 5)] {
        let mut l = List::new();
        let mut at = Vec::new();
        l.down(2, 330.0);
        l.drag(330.0, 330.0 - by, pictures, |l, _| at.push(l.x(2)));
        let own = by / pictures as f32;
        let steps: Vec<f32> = at.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(steps.iter().skip(10).all(|s| (s - own).abs() < 0.8), "{own} a picture: {steps:?}");
        l.lift(330.0 - by);
        let held = at.len();
        while l.x(2) < 330.0 && at.len() < held + 60 {
            l.frame();
            at.push(l.x(2));
        }
        let steps: Vec<f32> = at.windows(2).map(|w| w[1] - w[0]).collect();
        let first = steps[held - 1];
        assert!(first > 0.7 * own && first < own + 12.0, "it sets off as it went, {own} a picture: {:?}", &steps[held - 3..held + 6]);
        assert!(steps[held - 1..].iter().all(|s| *s > 0.0) && steps[held..].windows(2).all(|w| (w[1] - w[0]).abs() < 13.0), "{:?}", &steps[held - 1..]);
        assert!(at.len() - held < 30, "half a second at the most: {}", at.len() - held);
    }
}

/// Pushed far enough it goes under the edge and the others close up, as one and in one movement; the edge keeps it for seven seconds, and then it is as if it had never been there.
#[test]
fn it_goes_under_the_edge_and_the_others_close_up() {
    let _look = dressed();
    feel::record(true);
    let mut l = List::new();
    let r = l.place(2);
    l.throws(2, 150.0, 18);
    assert_eq!(feel::take(), ["commit"], "it is felt where letting go sends it on");
    feel::record(false);
    let (mut up, mut n) = (vec![0.0], 0);
    while l.rows.len() == 8 {
        l.frame();
        n += 1;
        up.push(l.taken.things[0].up());
        assert!(n < 60);
    }
    assert!(l.heard() == [Did::Takes(2)] && (24..46).contains(&n), "{n} pictures");
    let steps: Vec<f32> = up.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(steps.iter().all(|s| (0.0..9.0).contains(s) && (s * SCALE).fract() == 0.0) && *up.last().unwrap() == PITCH, "one way, calmly, by whole pixels: {steps:?}");
    l.frames(20);
    assert!(l.taken.due().is_some() && !l.taken.animating() && !l.taken.engaged());
    // what the edge keeps: black at the glass, so far in, and flat into it over and under it; the sign in it is white
    let (x, y) = (px(KEEPS.0), (r.y0 + r.y1) / 2);
    assert!(is(&l.cv, x - 3, y) < 8 && is(&l.cv, x + 3, y) == st::TILE & 0xff, "{:x} {:x}", l.cv.get(x - 3, y), l.cv.get(x + 3, y));
    let long = (0..crate::H as i32).filter(|y| is(&l.cv, 0, *y) < 100).count() as f32 / SCALE;
    assert!((112.0..119.0).contains(&long), "so long one sees it: {long}");
    // (the owner, 28 December: "the undo icon has too little right side padding") what is white in it has as much black on every side, 14 at the least: to the glass, to its own edge beside it, over it and under it, and aslant
    let white: Vec<(i32, i32)> = (y - 60..y + 60).flat_map(|y| (0..90).map(move |x| (x, y))).filter(|(x, y)| is(&l.cv, *x, *y) > 128 && *x < px(l.taken.things[0].hill(&l.taken.edge.get(), 0.0).unwrap().at(*y as f32 / SCALE)) - 4).collect();
    let out: Vec<(i32, i32)> = (y - 130..y + 130).flat_map(|y| (-1..110).map(move |x| (x, y))).filter(|(x, y)| *x < 0 || *x as f32 > l.taken.things[0].hill(&l.taken.edge.get(), 0.0).unwrap().at(*y as f32 / SCALE) * SCALE).collect();
    let free = white.iter().map(|w| out.iter().map(|o| ((w.0 - o.0) as f32).hypot((w.1 - o.1) as f32)).fold(f32::MAX, f32::min)).fold(f32::MAX, f32::min) / SCALE;
    let ends = |f: fn(&(i32, i32)) -> i32| (white.iter().map(f).min().unwrap(), white.iter().map(f).max().unwrap() + 1);
    let ((x0, x1), (y0, y1)) = (ends(|p| p.0), ends(|p| p.1));
    assert!(white.len() > 150 && free >= 14.0, "{free} free round it");
    assert!((x0 - (px(KEEPS.0) - x1)).abs() <= 2 && (y - y0 - (y1 - y)).abs() <= 2 && (28..34).contains(&(x1 - x0)), "in its middle: {x0} to {x1} of {}, {y0} to {y1} round {y}", px(KEEPS.0));
    // it is so for seven seconds
    l.frames(330);
    assert!(l.taken.due().is_some() && l.heard().is_empty());
    l.frames(110);
    assert!(l.taken.due().is_none() && !l.taken.animating() && l.heard() == [Did::Gone] && l.taken.things.is_empty());
    let mut never = List::new();
    never.rows.remove(2);
    never.draw();
    assert!(l.cv.px[..] == never.cv.px[..], "as if it had never been there");
}

/// Touched, or pulled out: the others make room, and the row is in its place again, dot for dot.
#[test]
fn what_the_edge_keeps_can_be_had_back() {
    let _look = dressed();
    for pull in [None, Some(12), Some(30)] {
        let mut l = List::new();
        let (was, y) = (l.cv.px.to_vec(), middle(l.place(3)));
        l.throws(3, 150.0, 14);
        l.frames(60);
        assert_eq!(l.heard(), [Did::Takes(3)]);
        assert!(!l.grabs(70.0, y) && !l.grabs(20.0, y + 48.0) && l.grabs(58.0, y + 41.0) && l.taken.has_finger(), "a finger has it 62 in and 88 high");
        if let Some(pictures) = pull {
            let mut at = Vec::new();
            l.drag(20.0, 210.0, pictures, |l, _| at.push(l.x(3)));
            let steps: Vec<f32> = at.windows(2).map(|w| w[0] - w[1]).collect();
            let own = 190.0 / pictures as f32;
            assert!(steps.iter().skip(8).all(|s| (s - own).abs() < 0.6), "one to one, {own} a picture: {steps:?}");
        }
        assert!(l.lift(if pull.is_some() { 210.0 } else { 20.0 }));
        let mut n = 0;
        while l.taken.animating() {
            l.frame();
            n += 1;
        }
        assert!(l.heard() == [Did::Brings] && n < 75, "{pull:?}: {n} pictures");
        assert!(l.rows == (0..8).collect::<Vec<_>>() && !l.taken.engaged() && l.taken.due().is_none() && !l.taken.has_finger());
        assert!(l.cv.px[..] == was[..], "it is where it was ({pull:?})");
    }
}

/// Pulled out a little and let go of, it goes back under the edge, and can be had for another seven seconds.
#[test]
fn pulled_a_little_it_stays_under_the_edge() {
    let _look = dressed();
    let mut l = List::new();
    let y = middle(l.place(1));
    l.throws(1, 150.0, 14);
    l.frames(300);
    assert!(l.grabs(16.0, y));
    l.drag(16.0, 70.0, 12, |_, _| {});
    l.drag(70.0, 70.0, 8, |_, _| {});
    assert!(l.rows.len() == 8 && l.lift(70.0));
    l.frames(60);
    assert!(l.heard() == [Did::Takes(1), Did::Brings, Did::Takes(1)] && l.rows.len() == 7);
    l.frames(300);
    assert!(l.taken.due().is_some());
    // and let go of with a throw it is enough
    assert!(l.grabs(16.0, y));
    l.drag(16.0, 76.0, 4, |_, _| {});
    l.lift(76.0);
    l.frames(80);
    assert!(l.heard() == [Did::Brings] && l.rows.len() == 8 && !l.taken.engaged());
}

/// A short, quick push is enough; one that ends with the hand going back is not; one to the right, or up and down, is somebody else's.
#[test]
fn a_throw_is_enough_and_other_ways_are_not_its_own() {
    let _look = dressed();
    let mut l = List::new();
    l.throws(4, 58.0, 4);
    l.frames(60);
    assert_eq!(l.heard(), [Did::Takes(4)]);
    let mut l = List::new();
    l.down(4, 320.0);
    l.drag(320.0, 150.0, 14, |_, _| {});
    l.drag(150.0, 190.0, 5, |_, _| {});
    l.lift(190.0);
    l.frames(60);
    assert!(l.heard().is_empty() && l.rows.len() == 8 && !l.taken.engaged(), "it thought better of it");
    for (dx, dy) in [(60, 0), (0, 60), (30, -50), (-30, 40)] {
        let mut l = List::new();
        l.down(2, 200.0);
        let y = px(l.y);
        assert!(!l.taken.follow(400 + dx, y + dy, touch_time(l.now)) && !l.taken.engaged(), "{dx} {dy}");
        assert!(!l.taken.release(400 + dx, y + dy, touch_time(l.now)));
        // (a tap is no push)
        l.down(2, 200.0);
        l.frame();
        assert!(!l.lift(203.0) && l.taken.things.is_empty());
    }
    // one that is still a hair from its place leaves a finger to the right to the page as well, and goes there
    let mut l = List::new();
    let was = l.cv.px.to_vec();
    l.throws(4, 60.0, 12);
    while l.x(4) > 5.0 {
        l.frame();
    }
    assert!(l.x(4) > 0.5, "{}", l.x(4));
    l.down(4, 100.0);
    assert!(!on(l.now, || l.taken.follow(px(130.0), px(l.y), touch_time(l.now))) && !l.lift(130.0));
    l.frames(60);
    assert!(l.heard().is_empty() && l.cv.px[..] == was[..] && !l.taken.animating());
}

/// What cannot go gives a little under the finger, the edge does not come to meet it, and it comes back.
#[test]
fn what_cannot_go_gives_and_comes_back() {
    let _look = dressed();
    let mut l = List::new();
    let (was, r) = (l.cv.px.to_vec(), l.place(2));
    l.down(2, 330.0);
    l.taken.stays();
    l.drag(330.0, 60.0, 16, |_, _| {});
    assert!((20.0..GIVES).contains(&l.x(2)), "{}", l.x(2));
    assert_eq!(is(&l.cv, 0, (r.y0 + r.y1) / 2), st::TILE & 0xff, "no hill");
    l.lift(60.0);
    l.frames(50);
    assert!(l.cv.px[..] == was[..] && l.heard().is_empty());
}

/// Several in a row, each before the one before it is out of the way: the edge keeps the last one, at the height where they all went in; those before it are gone for good, and each is heard of.
#[test]
fn several_go_one_after_the_other() {
    let _look = dressed();
    let mut l = List::new();
    let y = middle(l.place(2));
    l.throws(2, 110.0, 6);
    l.frames(7);
    l.throws(3, 110.0, 6);
    l.frames(7);
    l.throws(4, 110.0, 6);
    l.frames(80);
    assert_eq!(l.heard(), [Did::Takes(2), Did::Gone, Did::Takes(3), Did::Gone, Did::Takes(4)]);
    assert!(l.rows == [0, 1, 5, 6, 7] && l.gone == [(2, 4)]);
    let hills: Vec<Hill> = l.taken.things.iter().filter_map(|t| t.hill(&l.taken.edge.get(), 0.0)).collect();
    assert_eq!(hills, [Hill { y, deep: KEEPS.0, long: KEEPS.1 }]);
    assert!(l.grabs(16.0, y) && l.lift(16.0));
    l.frames(80);
    assert!(l.heard() == [Did::Brings] && l.rows == [0, 1, 4, 5, 6, 7]);
    // one that is let go of early goes back in peace while the next one is pushed
    let mut l = List::new();
    l.throws(1, 60.0, 12);
    l.frames(3);
    let at = l.x(1);
    l.down(5, 320.0);
    assert!(at > 5.0 && l.x(1) == at);
    l.drag(320.0, 150.0, 10, |_, _| {});
    l.lift(150.0);
    l.frames(60);
    assert!(l.heard() == [Did::Takes(5)] && l.x(1) == 0.0);
}

/// What can be had back is always what the edge keeps, whichever of them a finger had first, and if there is no picture for a second just as both of them go.
#[test]
fn the_last_one_is_the_one_that_can_be_had_back() {
    let _look = dressed();
    let mut l = List::new();
    // (4 is pushed a little and let go of, 2 is thrown, and 4 is caught again and thrown as well)
    l.throws(4, 60.0, 8);
    l.throws(2, 150.0, 4);
    l.throws(4, 150.0, 4);
    l.now += Duration::from_millis(1500);
    l.frames(60);
    assert_eq!(l.heard(), [Did::Takes(2), Did::Gone, Did::Takes(4)]);
    let y = middle(l.taken.things.iter().find(|t| t.last).unwrap().place.get());
    assert!(l.grabs(16.0, y) && l.lift(16.0));
    l.frames(60);
    assert!(l.heard() == [Did::Brings] && l.rows == [0, 1, 3, 4, 5, 6, 7]);
}

/// Caught again, wherever it is, it goes on from there: on its way back, on its way under the edge, on its way to its place.
#[test]
fn it_can_be_caught_on_its_way() {
    let _look = dressed();
    // let go of early, and caught
    let mut l = List::new();
    let was = l.cv.px.to_vec();
    l.throws(2, 90.0, 14);
    l.frames(4);
    let at = l.x(2);
    l.down(2, 220.0);
    l.frame();
    assert!((10.0..90.0).contains(&at) && l.x(2) == at, "{at}");
    l.drag(220.0, 100.0, 20, |_, _| {});
    assert!((l.x(2) - at - 120.0).abs() < 2.0);
    // let go, and caught by its end as it goes under the edge
    l.lift(100.0);
    l.frames(4);
    let (at, y) = (l.x(2), middle(l.place(2)));
    let seen = 352.0 - at;
    assert!(seen > 40.0 && !l.grabs(seen + 20.0, y) && l.grabs(seen - 10.0, y));
    l.frame();
    assert!((l.x(2) - at).abs() < 0.5, "it stops in the hand: {at}, {}", l.x(2));
    l.drag(seen - 10.0, 300.0, 16, |_, _| {});
    l.lift(300.0);
    l.frames(80);
    assert!(l.heard().is_empty() && l.cv.px[..] == was[..], "the application has not lost it, and hears of nothing");
}

/// The hill is where the row is, so it goes along with the list; out of sight it is not there, and scrolled back it is; the row comes into its own room.
#[test]
fn it_goes_along_with_the_list() {
    let _look = dressed();
    let mut l = List::new();
    l.taken.between(90.0, 700.0);
    let y = middle(l.place(2));
    l.throws(2, 150.0, 10);
    l.frames(60);
    let hill = |l: &List| l.taken.things[0].hill(&l.taken.edge.get(), 0.0);
    for (off, want) in [(0.0, Some(y)), (77.5, Some(y - 77.5)), (300.0, Some(152.0)), (400.0, None), (120.0, Some(y - 120.0)), (-300.0, Some(638.0))] {
        l.off = off;
        l.frame();
        let is = hill(&l);
        assert!(is.map(|h| h.y) == want && is.is_none_or(|h| h.deep == KEEPS.0), "scrolled by {off}: {is:?}");
        assert_eq!(l.grabs(10.0, want.unwrap_or(y - off)), want.is_some());
        l.taken.close();
    }
    l.taken.clear();
    // (from its own place, in the list as it is by then)
    let mut l = List::new();
    l.throws(2, 150.0, 10);
    l.frames(60);
    l.off = 100.0;
    l.frame();
    assert!(l.grabs(16.0, y - 100.0) && l.lift(16.0));
    l.frames(80);
    let mut never = List::new();
    never.off = 100.0;
    never.draw();
    assert!(l.cv.px[..] == never.cv.px[..]);
}

/// The application leaves the glass in the middle of it: what goes is gone, what comes back is there, and what the edge keeps stays there.
#[test]
fn whoever_leaves_is_told_what_is_gone() {
    let _look = dressed();
    let mut l = List::new();
    l.throws(1, 150.0, 14);
    l.frames(4);
    l.throws(2, 150.0, 5);
    l.frames(2);
    assert_eq!(on(l.now, || l.taken.leaves()), [1, 2]);
    l.rows.remove(1);
    l.gone.push((1, l.rows.remove(1)));
    l.frames(20);
    assert!(l.heard().is_empty() && l.taken.due().is_some() && !l.taken.animating() && l.taken.leaves().is_empty() && l.taken.due().is_some());
    let y = middle(l.place(3));
    assert!(l.grabs(16.0, y) && l.lift(8.0));
    l.frames(10);
    assert!(l.heard() == [Did::Brings] && on(l.now, || l.taken.leaves()).is_empty() && l.taken.due().is_none());
    l.frame();
    assert!(l.rows == [0, 2, 3, 4, 5, 6, 7] && l.taken.things.is_empty());
    // the list is another one: what is kept is gone for good, and its hill sinks
    l.throws(2, 150.0, 14);
    l.frames(60);
    l.taken.forgets();
    l.frames(50);
    assert!(l.heard() == [Did::Takes(2), Did::Gone] && l.taken.things.is_empty());
}

/// For somebody who wants nothing to move by itself (Settings, `reduce`) it goes with the finger as ever, and is then where it goes to at once; it can be had back as by everybody.
#[test]
fn with_less_motion_it_is_simply_there() {
    let _look = look::hold_worn();
    look::wear(look::settings_from(&[&look::PHONE_BASE[..], &[("reduce", "on")]].concat()));
    // (how many different pictures there are of it)
    let changes = |l: &mut List, n: usize| {
        let mut last = l.cv.px.to_vec();
        (0..n).filter(|_| { l.frame(); let new = l.cv.px[..] != last[..]; last = l.cv.px.to_vec(); new }).count()
    };
    let mut l = List::new();
    let was = l.cv.px.to_vec();
    l.down(2, 320.0);
    l.drag(320.0, 170.0, 14, |_, _| {});
    // (where the finger was five milliseconds ago)
    assert!((l.x(2) - 147.0).abs() < 2.0, "the finger has it: {}", l.x(2));
    l.lift(170.0);
    assert!((1..=3).contains(&changes(&mut l, 30)) && l.taken.due().is_some() && !l.taken.animating());
    let y = middle(l.place(3));
    assert!(l.grabs(16.0, y) && l.lift(16.0));
    assert!((1..=3).contains(&changes(&mut l, 30)) && l.cv.px[..] == was[..]);
    l.throws(2, 150.0, 14);
    l.frames(30);
    l.now += STAYS;
    assert!(changes(&mut l, 5) == 1 && l.taken.things.is_empty());
    assert_eq!(l.heard(), [Did::Takes(2), Did::Brings, Did::Takes(2), Did::Gone]);
}

/// **No pixel shift.** Every movement is gone through picture by picture: its steps only get smaller as it comes to rest, the last of them is a small part of a pixel, and what is seen then is
/// what is seen at rest. What goes by whole pixels, the others as they close up and make room, goes on by at least one in every picture until it is there: it never stands and then goes on.
#[test]
fn nothing_jumps_as_it_comes_to_rest() {
    let _look = dressed();
    // where the middle of what is dark lies in a box
    let ink = |c: &Canvas, r: Rect| {
        let (mut all, mut at) = (0.0f64, 0.0f64);
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                let d = f64::from(0xf0u32.saturating_sub(is(c, x, y)));
                (all, at) = (all + d, at + d * f64::from(x));
            }
        }
        at / all
    };
    for (what, id) in [("let go of early", 2), ("pulled out again", 3)] {
        let mut l = List::new();
        let r = l.place(id);
        if id == 2 {
            l.throws(2, 90.0, 16);
        } else {
            l.throws(3, 150.0, 14);
            l.frames(60);
            assert!(l.grabs(16.0, middle(r)) && l.lift(16.0));
            l.frames(12);
        }
        let words = Rect::new(px(10.0), r.y0, px(215.0), r.y1);
        let mut at = Vec::new();
        while l.taken.animating() {
            l.frame();
            if l.x(id) < 20.0 {
                at.push(ink(&l.cv, words));
            }
        }
        let end = at.len();
        at.push({ l.draw(); ink(&l.cv, words) });
        let steps: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(end > 10 && steps[steps.len() - 1].abs() < 0.12 && steps.iter().rev().take(12).all(|s| *s > -0.05), "{what}: {steps:?}");
        assert!(steps[2..].windows(2).all(|w| w[1] < w[0] + 0.12), "{what}: each is no more than the one before it: {steps:?}");
    }
    // the others close up: whole pixels, box and words together, so that every picture is the last one, moved
    let mut l = List::new();
    l.throws(2, 150.0, 14);
    let mut last = List::new();
    last.rows.remove(2);
    last.draw();
    let (mut seen, mut ways) = (0, vec![px(PITCH)]);
    while l.rows.len() == 8 {
        l.frame();
        let Some(up) = l.taken.things.first().map(|t| px(PITCH - t.up())).filter(|_| l.rows.len() == 8) else { break };
        ways.push(up);
        for y in (px(TOP + 2.0 * PITCH)..crate::H as i32 - up).step_by(7) {
            let row = |c: &Canvas, y: i32| c.px[y as usize * c.w + 102..(y as usize + 1) * c.w].to_vec();
            assert!(row(&l.cv, y + up) == row(&last.cv, y), "{up} over the end of it, row {y}");
        }
        seen += 1;
    }
    assert!(seen > 20);
    // (and then they stand there as the application's own)
    ways.push(0);
    let y = middle(l.place(3));
    assert!(l.grabs(16.0, y) && l.lift(16.0));
    let mut back = vec![0];
    while l.taken.animating() {
        l.frame();
        back.push(l.taken.things.first().map_or(back[back.len() - 1], |t| px(PITCH - t.up())));
    }
    for (what, ways, to) in [("they close up", ways, 0), ("they make room", back, px(PITCH))] {
        // (it slows down for its last pixels, and never stands for two pictures before it is there)
        let mut steps: Vec<i32> = ways.windows(2).map(|w| (w[1] - w[0]).abs()).skip_while(|s| *s == 0).collect();
        while steps.pop_if(|s| *s == 0).is_some() {}
        assert!(steps.windows(2).all(|w| w[0] + w[1] > 0) && steps.iter().sum::<i32>() == px(PITCH) && ways[ways.len() - 1] == to && steps[steps.len() - 1] <= 2, "{what}: {ways:?}");
    }
}

/// The hill is one curve: it has no corner anywhere, not where it runs out into the edge either, whatever is pushed and however many there are.
#[test]
fn a_hill_is_one_curve_and_runs_out_flat() {
    let bends = |f: &dyn Fn(f32) -> f32, from: f32, to: f32| -> (f32, f32) {
        let at: Vec<f32> = (0..=((to - from) * 4.0) as usize).map(|i| f(from + i as f32 / 4.0)).collect();
        let slope: Vec<f32> = at.windows(2).map(|w| (w[1] - w[0]) * 4.0).collect();
        (slope.iter().fold(0.0, |a: f32, s| a.max(s.abs())), slope.windows(2).fold(0.0, |a: f32, w| a.max((w[1] - w[0]).abs() * 4.0)))
    };
    for h in [Hill { y: 100.0, deep: MEETS + DEEPER.0, long: KEEPS.1 }, Hill { y: 100.0, deep: KEEPS.0, long: KEEPS.1 }] {
        let (steep, bent) = bends(&|y| h.at(y), 0.0, 200.0);
        // (nowhere steeper than 55 degrees, and no bend tighter than one 14 across)
        assert!(steep < 1.45 && bent < 0.14, "{h:?}: {steep}, {bent}");
        assert!(h.at(h.y - h.long / 2.0 + 2.0) < 0.2 && (h.at(h.y) - h.deep).abs() < 1e-3 && h.at(h.y + h.long / 2.0) < 1e-3);
    }
    for apart in [0.0, 13.0, 40.0, 84.0] {
        let two = [Hill { y: 100.0, deep: 22.0, long: 88.0 }, Hill { y: 100.0 + apart, deep: 17.0, long: 120.0 }];
        let (steep, bent) = bends(&|y| deep(&two, y), 0.0, 300.0);
        assert!(steep < 1.0 && bent < 0.6, "{apart} apart: {steep}, {bent}");
    }
}

/// (The owner, 28 December: "a small trash icon that smoothly appears as the liquid thing on the side grows, and then turns into the undo icon when it got sucked into the edge".) The bin stands in the middle of the black and is as
/// large as that has room for, all by where the row is: the same way back it is the same again. Where letting go sends the row on its lid lifts. Then it is drawn over into the arrow back in about 0.3 s, one line that hardly moves
/// from one picture to the next. What goes back takes the bin with it; what is pulled out again keeps the arrow.
#[test]
fn a_bin_grows_with_the_black_and_becomes_the_way_back() {
    let _look = dressed();
    let mut l = List::new();
    let seen = |l: &List| {
        let (hills, signs) = l.taken.blacks();
        let one = signs.first()?;
        let high = deep(&hills, one.y);
        let (x, side, there) = one.stands(high);
        Some((x, side, there, high, one.lid, one.back))
    };
    l.down(2, 330.0);
    let mut ways: Vec<(f32, Option<(f32, f32, f32, f32, f32, f32)>)> = Vec::new();
    l.drag(330.0, 180.0, 40, |l, _| ways.push((l.x(2), seen(l))));
    l.drag(180.0, 330.0, 40, |l, _| ways.push((l.x(2), seen(l))));
    for (x, is) in ways.iter().filter_map(|(x, is)| Some((*x, (*is)?))) {
        let (at, side, there, deep, lid, back) = is;
        // (what is white of it is less than three quarters as wide as its field)
        assert!((at - deep / 2.0).abs() < 1e-3 && side * 0.75 + 0.55 * deep < deep + 0.1 && (there == 0.0 || deep > SEEN.0) && back == 0.0, "pushed {x}: {is:?}");
        assert!(x < TAKES && lid < 0.999 || x > TAKES && (lid > 0.0 || x < TAKES + 4.0), "pushed {x}: {is:?}");
        // (the same place, the same picture, whichever way it went by)
        for (_, other) in ways.iter().filter(|o| (o.0 - x).abs() < 0.05).filter_map(|o| Some((o.0, o.1?))) {
            assert!((other.1 - side).abs() < 0.1 && (other.2 - there).abs() < 0.02);
        }
    }
    assert!(ways.iter().any(|w| w.1.is_some_and(|i| i.4 == 1.0)) && ways[79].1.is_none_or(|i| i.2 == 0.0));
    l.lift(330.0);
    l.frames(40);
    // thrown: the arrow is there soon after the row is not, and nothing of the line jumps on the way
    l.throws(3, 150.0, 12);
    let at = |lid: f32, back: f32| { let mut all = Vec::new(); sign::lines(lid, back, |line, _| if line.len() > 9 { all.extend_from_slice(line) }); all };
    let (mut last, mut n, mut from, mut done) = (at(1.0, 0.0), 0, None, None);
    while l.taken.animating() {
        l.frame();
        n += 1;
        let is = seen(&l).unwrap();
        if is.5 > 0.0 && from.is_none() { from = Some(n) }
        if is.5 > 0.95 && done.is_none() { done = Some(n) }
        let now = at(is.4, is.5);
        let far = now.iter().zip(&last).map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1)).fold(0.0, f32::max) * SIGN / 24.0;
        assert!(far < 0.95, "picture {n}: a point of it goes {far} points");
        last = now;
    }
    let takes = (done.unwrap() - from.unwrap()) as f32 / 60.0;
    assert!((0.2..0.4).contains(&takes) && seen(&l).unwrap().5 == 1.0, "{takes} s");
    let y = middle(l.taken.things[0].place.get());
    assert!(l.grabs(16.0, y));
    l.drag(16.0, 230.0, 20, |l, _| assert!(seen(l).is_none_or(|i| i.5 == 1.0), "pulled out it is the way back"));
    l.lift(230.0);
    l.frames(80);
    assert_eq!(l.heard(), [Did::Takes(3), Did::Brings]);
    // at rest the one is the bin of our keys, and the other their arrow
    for (back, name) in [(0.0, "bin"), (1.0, "undo")] {
        let (mut own, mut key) = (Canvas::new(80, 80), Canvas::new(80, 80));
        sign::draw(&mut own, (20.0, 20.0), 20.0, 0.0, back, 1.0, WHITE);
        let lower = px(20.0 / 24.0 * if back == 0.0 { 0.25 } else { 1.3 }) as f32 / SCALE;
        parts::icon(&mut key, name, 10.0, 10.0 - lower, 20.0, 1.55, WHITE);
        let (mut both, mut one) = (0, 0);
        for (a, b) in own.px.iter().zip(key.px.iter()) {
            let (a, b) = (a & 0xff, b & 0xff);
            both += usize::from(a.min(b) > 90);
            one += usize::from(a.abs_diff(b) > 150);
        }
        assert!(both > 150 && one < both / 25, "{name}: {both} alike, {one} not");
    }
}

/// (The owner, 28 December: "once you have swiped one and it shows the return icon, when you then continue swiping more into it, it overlays the two icons".) One black has one sign: another row is pulled into it slowly and let go of, pulled
/// back, thrown while the first one is still on its way, three of them one after the other, the same place or the row beside it. In no picture are there two signs in one body, the one there is never jumps, and what is seen in the end is the
/// arrow. Pulled back all of it is what it was, to the bit.
#[test]
fn one_black_has_one_sign() {
    let _look = dressed();
    // (in every picture: the signs that are seen, and how deep their black is)
    let looks = |l: &List, last: &mut Option<Vec<One>>, what: &str| {
        let (hills, all) = l.taken.blacks();
        let seen: Vec<One> = all.into_iter().filter(|s| s.stands(deep(&hills, s.y)).2 > 0.02).collect();
        for (i, a) in seen.iter().enumerate() {
            for b in &seen[..i] {
                assert!((a.y - b.y).abs() >= NEAR.0, "{what}: two signs in one black: {seen:?}");
            }
        }
        if let Some(was) = last.as_ref().filter(|w| w.len() == 1 && seen.len() == 1) {
            let (a, b) = (was[0], seen[0]);
            // (as fast as the finger goes, and that is up to 15 points in a picture)
            assert!((a.back - b.back).abs() * a.there.min(b.there) < if what.starts_with("pulled") { 0.12 } else { 0.55 } && ((a.y - b.y).abs() < 20.0 || a.there.min(b.there) < 0.6), "{what}: it jumps from {a:?} to {b:?}");
        }
        *last = Some(seen);
    };
    for stacks in [false, true] {
        let new = || if stacks { List::with(Taken::default().stacks(), false) } else { List::new() };
        // pulled into it, held, and pulled back: the can comes out of the arrow by the way of the finger, and goes the same way
        let mut l = new();
        let mut last = None;
        l.throws(2, 150.0, 14);
        l.frames(60);
        let was = l.cv.px.to_vec();
        l.down(3, 320.0);
        let mut ways = Vec::new();
        for (from, to) in [(320.0, 200.0), (200.0, 320.0)] {
            l.drag(from, to, 40, |l, _| {
                looks(l, &mut last, "pulled");
                let (hills, signs) = l.taken.blacks();
                ways.push((l.x(3), signs[0], deep(&hills, signs[0].y)));
            });
        }
        assert!(ways[39].1.back == 0.0 && ways[39].2 > KEEPS.0 + 3.0 && ways[39].1.lid > 0.8, "the can, with its lid up, in a black that has grown: {:?}", ways[39]);
        for (x, sign, high) in &ways {
            // (its lid is a time of its own)
            assert!(ways.iter().filter(|o| (o.0 - x).abs() < 0.05).all(|o| (o.1.back - sign.back).abs() < 0.02 && (o.2 - high).abs() < 0.1), "at {x} it is what it was there");
        }
        l.lift(320.0);
        while l.taken.animating() {
            l.frame();
            looks(&l, &mut last, "pulled back");
        }
        assert!(l.cv.px[..] == was[..] && l.heard() == [Did::Takes(2)], "the arrow is there again");
        // and let go of: it becomes the arrow once more
        l.down(3, 320.0);
        l.drag(320.0, 180.0, 14, |l, _| looks(l, &mut last, "let go"));
        l.lift(180.0);
        for _ in 0..70 {
            l.frame();
            looks(&l, &mut last, "let go");
        }
        assert!(last.as_ref().unwrap().len() == 1 && last.as_ref().unwrap()[0].back == 1.0 && last.as_ref().unwrap()[0].there == 1.0);
        // three in quick order, so many pictures after each other, from above and from below, thrown and pulled
        for apart in [0, 2, 4, 7, 10, 14, 20, 30] {
            for order in [[2, 3, 4], [4, 3, 2], [3, 2, 4], [2, 5, 3]] {
                for (by, pictures) in [(60.0, 4), (110.0, 8), (150.0, 16)] {
                    let (mut l, mut last, what) = (new(), None, format!("{order:?} {apart} pictures apart, {by} in {pictures}, stacks {stacks}"));
                    for id in order {
                        l.down(id, 320.0);
                        l.drag(320.0, 320.0 - by, pictures, |l, _| looks(l, &mut last, &what));
                        l.lift(320.0 - by);
                        for _ in 0..apart {
                            l.frame();
                            looks(&l, &mut last, &what);
                        }
                    }
                    for _ in 0..80 {
                        l.frame();
                        looks(&l, &mut last, &what);
                    }
                    let end = last.unwrap();
                    assert!(l.rows.len() == 5 && end.len() == 1 && (end[0].back, end[0].there) == (1.0, 1.0), "{what}: {end:?}");
                }
            }
        }
    }
}

/// Whoever keeps all of them has them back one after the other, the last one first, each in its own place, in whatever order they went; between two of them the arrow is there again. Seven seconds after the last one nobody has any of them, and
/// the oldest is gone first. One that is pulled out a little and let go of is still the last one.
#[test]
fn those_before_the_last_can_be_had_back_too() {
    let _look = dressed();
    for order in [[2, 3, 4], [4, 3, 2], [3, 1, 5], [5, 1, 3], [1, 2, 0]] {
        for quick in [0, 6, 60] {
            let mut l = List::with(Taken::default().stacks(), false);
            let was = l.cv.px.to_vec();
            for id in order {
                l.throws(id, 110.0, 6);
                l.frames(quick);
            }
            l.frames(80);
            assert_eq!(l.heard(), order.map(Did::Takes), "nobody is gone yet");
            for n in 0..3 {
                let y = l.taken.things.iter().find(|t| t.last).map(|t| middle(t.place.get())).unwrap();
                if n == 0 {
                    assert!(l.grabs(16.0, y));
                    l.drag(16.0, 60.0, 8, |_, _| {});
                    l.lift(40.0);
                    l.frames(60);
                    l.heard();
                }
                let y = l.taken.things.iter().find(|t| t.last).map(|t| middle(t.place.get())).unwrap_or(y);
                assert!(l.grabs(16.0, y) && l.lift(16.0), "{order:?}, {n}");
                // (at once again, or once it stands)
                l.frames(if quick == 6 { 24 } else { 80 });
                let there: Vec<usize> = order[..2 - n].to_vec();
                assert!(l.heard() == [Did::Brings] && (0..8).all(|id| l.rows.contains(&id) != there.contains(&id)), "{order:?}, {n}: {:?}", l.rows);
                let (hills, signs) = l.taken.blacks();
                assert!(quick == 6 || there.is_empty() == hills.is_empty() && signs.iter().all(|s| s.back == 1.0 && s.there == 1.0), "{order:?}, {n}: {signs:?}");
            }
            l.frames(90);
            assert!(l.rows == (0..8).collect::<Vec<_>>() && l.cv.px[..] == was[..] && l.taken.things.is_empty(), "{order:?}: all of it is as it was");
        }
    }
    let mut l = List::with(Taken::default().stacks(), false);
    l.throws(2, 150.0, 10);
    l.frames(300);
    l.throws(3, 150.0, 10);
    l.frames(300);
    assert_eq!(l.heard(), [Did::Takes(2), Did::Takes(3)], "both have seven seconds from the last one on");
    l.frames(200);
    assert!(l.heard() == [Did::Gone, Did::Gone] && l.taken.things.is_empty() && l.gone.is_empty());
    // (the application goes from the page: both are kept)
    l.throws(4, 150.0, 10);
    l.frames(60);
    l.throws(5, 150.0, 10);
    l.frames(3);
    assert_eq!(on(l.now, || l.taken.leaves()), [5]);
    let at = l.rows.iter().position(|r| *r == 5).unwrap();
    l.gone.push((at, l.rows.remove(at)));
    l.taken.forgets();
    l.frames(60);
    assert!(l.taken.things.is_empty());
}

/// On a dark page the edge is black too, with a fine line along it by which it is seen, and its sign is white. On hers as well, whatever the look.
#[test]
fn on_a_dark_page_the_edge_can_be_seen() {
    let _look = dressed();
    for night in [true, false] {
        let mut l = if night { List::with(Taken::default(), true) } else { List::with(Taken::on_black(), false) };
        let r = l.place(2);
        l.throws(2, 150.0, 14);
        l.frames(60);
        let y = (r.y0 + r.y1) / 2;
        // (under the sign; the rows of the test itself are light on the second page)
        let line = (6..if night { 100 } else { 60 }).flat_map(|x| (44..70).map(move |by| (x, by))).map(|(x, by)| is(&l.cv, x, y + by)).max().unwrap();
        assert!(is(&l.cv, 3, y + 48) == 0 && (!night || (0x38..=0x40).contains(&line)), "the edge, and the line along it: {line:x}");
        assert!((20..72).any(|x| is(&l.cv, x, y) > 0xF0), "the sign is white");
    }
}

/// Under an edge that is not the glass's, and to the other side: the same, mirrored, and nothing is seen beyond that edge.
#[test]
fn it_goes_to_either_side_under_any_edge() {
    let _look = dressed();
    let play = |mut taken: Taken, side: Side, at: f32, look: &mut dyn FnMut(&Canvas)| {
        let (mut c, to, now) = (Canvas::new(crate::W, crate::H), if side == Side::Left { -1.0 } else { 1.0 }, Instant::now());
        let r = kit::place([if side == Side::Left { at + 8.0 } else { at - 8.0 - 160.0 }, 300.0, 160.0, 72.0]);
        for i in 0..70 {
            let (picture, touch) = (now + PICTURE * i, now + PICTURE * i - Duration::from_millis(2));
            let x = px(180.0 + to * 9.0 * i as f32);
            on(touch, || match i {
                0 => taken.begin(Some((1, r)), x, px(336.0), touch_time(touch)),
                1..=14 => { taken.follow(x, px(336.0), touch_time(touch)); }
                15 => { taken.release(x, px(336.0), touch_time(touch)); }
                _ => {}
            });
            on(picture, || taken.advance());
            c.fill(c.bounds(), WHITE);
            let (there, _) = taken.row(1, r, 80.0);
            if there {
                c.soft_rect(r, 46.0, st::TILE);
                let word = if side == Side::Left { Rect::new(r.x0 + 40, r.y0 + 40, r.x0 + 120, r.y0 + 60) } else { Rect::new(r.x1 - 120, r.y0 + 40, r.x1 - 40, r.y0 + 60) };
                c.fill(word, st::INK);
            }
            taken.draw(&mut c);
            taken.edge(&mut c);
            look(&c);
        }
    };
    let mut left = Vec::new();
    play(Taken::at(Side::Left, 20.0), Side::Left, 20.0, &mut |c| {
        assert!((0..crate::H as i32).step_by(5).all(|y| (0..px(20.0)).all(|x| is(c, x, y) == 255)), "nothing is seen beyond it");
        left.push(c.px.to_vec());
    });
    let (mut n, mut most) = (0, 0);
    play(Taken::at(Side::Right, 340.0), Side::Right, 340.0, &mut |c| {
        assert!((0..crate::H as i32).step_by(5).all(|y| (px(340.0)..720).all(|x| is(c, x, y) == 255)));
        // (the sign is not mirrored)
        for y in (560..780).filter(|y| !(650..694).contains(y)) {
            for x in 0..720usize {
                most = most.max((left[n][y * 720 + x] & 0xff).abs_diff(c.px[y * 720 + 719 - x] & 0xff));
            }
        }
        n += 1;
    });
    assert!(n == 70 && most <= 3, "mirrored it is the same: {most}");
}

/// Not a test of anything but time: `cargo test --release -p violet taken_time -- --ignored --nocapture`.
#[test]
#[ignore]
fn taken_time() {
    let _look = dressed();
    let mut l = List::new();
    l.down(2, 330.0);
    l.drag(330.0, 200.0, 10, |_, _| {});
    let mut time = |l: &mut List, what: &str| {
        let (mut page, mut own) = (Duration::ZERO, Duration::ZERO);
        for _ in 0..200 {
            let at = Instant::now();
            l.draw();
            page += at.elapsed();
            let at = Instant::now();
            l.taken.draw(&mut l.cv);
            l.taken.edge(&mut l.cv);
            own += at.elapsed();
        }
        println!("{what}: {:?} a picture, of which {:?} what is taken", page / 200, own / 200);
    };
    time(&mut l, "under a finger");
    l.lift(200.0);
    l.frames(11);
    time(&mut l, "the others close up");
    l.frames(60);
    time(&mut l, "kept");
}

/// All of it for the eye: TAKEN_SHOTS=DIR, ONLY_SHOT=light (or dark, thrown …): every picture of that, as DIR/light/000.ppm. (Without ONLY_SHOT all of them: that is three gigabytes.)
#[test]
fn preview() {
    let Ok(dir) = std::env::var("TAKEN_SHOTS") else { return };
    let _look = dressed();
    let on = |name: &str, night: bool, play: &dyn Fn(&mut List)| {
        if std::env::var("ONLY_SHOT").is_ok_and(|w| !w.is_empty() && w != name) {
            return;
        }
        let dir = format!("{dir}/{name}");
        std::fs::create_dir_all(&dir).unwrap();
        let mut l = List::with(Taken::default(), night);
        l.shots = Some((dir, 0));
        play(&mut l);
    };
    let all = |l: &mut List| {
        let y = middle(l.place(2));
        l.down(2, 320.0);
        l.drag(320.0, 184.0, 24, |_, _| {});
        l.lift(184.0);
        l.frames(46);
        assert!(l.grabs(16.0, y));
        l.drag(16.0, 220.0, 24, |_, _| {});
        l.lift(220.0);
        l.frames(50);
    };
    on("light", false, &all);
    on("dark", true, &all);
    on("thrown", false, &|l| { l.throws(2, 60.0, 4); l.frames(60) });
    on("touched", false, &|l| { let y = middle(l.place(2)); l.throws(2, 150.0, 10); l.frames(60); l.grabs(20.0, y); l.frames(4); l.lift(20.0); l.frames(50) });
    on("back", false, &|l| { l.down(2, 320.0); l.drag(320.0, 240.0, 16, |_, _| {}); l.drag(240.0, 240.0, 6, |_, _| {}); l.lift(240.0); l.frames(40) });
    on("several", false, &|l| { l.throws(2, 90.0, 6); l.frames(12); l.throws(3, 90.0, 6); l.frames(30); l.throws(1, 90.0, 6); l.frames(60) });
    // (another one where the arrow stands already; the one beside it at once; and all of them back)
    for (name, night) in [("into", false), ("into-dark", true)] {
        on(name, night, &|l| {
            l.taken = std::mem::take(&mut l.taken).stacks();
            l.throws(2, 150.0, 10);
            l.frames(60);
            l.down(3, 320.0);
            l.drag(320.0, 180.0, 30, |_, _| {});
            l.lift(180.0);
            l.frames(60);
            let y = middle(l.place(4));
            for _ in 0..2 {
                l.grabs(16.0, y);
                l.lift(16.0);
                l.frames(50);
            }
        });
    }
    on("scrolled", false, &|l| {
        l.taken.between(90.0, 700.0);
        let y = middle(l.place(2));
        l.throws(2, 150.0, 10);
        l.frames(40);
        let mut to = |l: &mut List, off: f32| { let from = l.off; for i in 1..=20 { l.off = from + (off - from) * i as f32 / 20.0; l.frame(); } };
        to(l, 120.0);
        to(l, 380.0);
        to(l, 120.0);
        assert!(l.grabs(16.0, y - 120.0));
        l.drag(16.0, 220.0, 24, |_, _| {});
        l.lift(220.0);
        l.frames(50);
    });
    on("sinks", false, &|l| { l.throws(2, 150.0, 10); l.frames(400); l.shots.as_mut().unwrap().1 = 900; l.frames(60) });
}
