//! Yours and theirs: the phone on the page of a change shows two pictures, on the left the phone as it is now, on the right with the change,
//! and between them one straight line with a full round drop in it that a finger pushes sideways (companion/mac/taste/os-store, version 20,
//! 581 to 583; 596 and 597). (The owner, 26 December: "Yours and theirs is good, but not the wiggle line, without the wiggle line it's good.")
//!
//! Nothing says which is which: one pushes the line and sees it. (Two words stood under the phone. 27 December: "in the OS Store we don't need the yours, theirs text".) And it never
//! stands on what matters: where that is in the middle of the glass it waits at the left end, with its drop looking out of the phone's body, at a height where nothing is.
//!
//! The line stands upright from the head to the foot of the glass and moves as one with its drop. It is the same black as the phone's body and
//! runs into it as a liquid does: with a soft root at its head and its foot, and at the left and right ends of its way all of it sinks into
//! the body, so only the drop still looks out. All of that is one field of distances, as the liquid at the phone's top edge is; it is asked only
//! where an edge is near. A frame is the two pictures, copied from where they are kept, the line and the drop, and only the strip between where
//! they were and where they are.
use std::collections::HashMap;
use std::time::Instant;
use violet::{
    corner::{stretch, Cut, CURVE},
    device::{TOUCH_DOWN, TOUCH_MOVE},
    dusk,
    faceplate::{self as fp, spring::{spring, Motion, Tracker}, studio as st, tokens::Spring, SCALE},
    shop::{parts as p, pics::{self, Picture}},
    Canvas, Color, Rect,
};

/// The drop, half the line's width, and how softly the line runs into the drop and both into the phone's body.
const DROP: f32 = 22.0;
const LINE: f32 = 2.6;
const NECK: f32 = 26.0;
const ROOT: f32 = 30.0;
/// So far on both sides of the line a finger is the line's. Anywhere else a finger to the right is the way back.
const NEAR: f32 = 28.0;
/// At the ends of its way the middle of the drop is so far outside of the glass; let go anywhere else it stays this far from there, or goes on
/// to the end when that is nearer than this share of the glass.
const OUT: f32 = 4.0;
const REST: f32 = 30.0;
const ENDS: f32 = 0.16;
/// So far before a side the line begins to go ahead of its drop, and so far ahead it is in the end: all of it has sunk into the body then.
const SINKS: f32 = 14.0;
const AHEAD: f32 = 34.0;
const GO: Spring = spring(0.46, 1.0);
const END: Spring = spring(0.42, 1.0);
const STAYS: Spring = spring(0.40, 1.0);
/// On black the line has a fine edge, or nobody would see it there.
const EDGE: Color = 0xFF3A_3A3A;

/// From nothing to all of it between `a` and `b`, soft at both ends.
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// The smaller of two, with a soft bend where they meet, `k` wide.
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = k - (a - b).abs();
    a.min(b) - if h > 0.0 { h * h * h / (6.0 * k * k) } else { 0.0 }
}

/// A finger that has it: how far beside the middle of the drop it took hold, and its way.
struct Held {
    by: f32,
    trail: Tracker,
}

pub struct Seam {
    /// The picture of the phone as it is now; how wide the screen is that shows both.
    pub yours: String,
    w: f32,
    /// There is black on them beside the line.
    dark: bool,
    /// Where the drop is, from the left of the glass; where it is in the frame that is drawn now, and where it was in the one before. (Between two
    /// of them a finger may have pushed it.)
    at: Motion,
    runs: &'static Spring,
    now: f32,
    was: f32,
    held: Option<Held>,
    /// Where it stands at first, and comes back to; and how far down its drop is.
    home: f32,
    down: f32,
    /// What was theirs is yours: it goes out at the left, or has gone.
    out: bool,
}

impl Seam {
    /// `cut`: where it stands at first, of the width (0: at the left end), and where its drop is, of the height.
    pub fn new(yours: String, w: f32, dark: bool, cut: [f32; 2]) -> Seam {
        let home = if cut[0] > 0.0 { w * cut[0] } else { -OUT };
        Seam { yours, w, dark, at: Motion::at(home), runs: &GO, now: home, was: home, held: None, home, down: pics::tall(w) * cut[1], out: false }
    }
    /// Whether there is anything of it to be seen; else the phone shows theirs alone.
    pub fn there(&self) -> bool {
        !self.out || self.at.moving() || self.at.value > Self::gone()
    }
    /// So far outside of the glass the body does not feel the drop any more, and stands as straight as without it.
    fn gone() -> f32 {
        -DROP - ROOT - 2.0
    }
    #[cfg(test)]
    pub fn stands(&mut self, x: f32) {
        self.at.set(x);
        (self.now, self.was) = (x, x);
    }

    /// `out`: the change is on the phone (or on its way), so there is nothing to compare any more; else there is.
    pub fn goes(&mut self, out: bool, still: bool) {
        if self.out == out {
            return;
        }
        self.out = out;
        self.held = None;
        (self.runs, self.at.velocity) = (if out { &END } else { &GO }, 0.0);
        self.at.aim(if out { Self::gone() } else { self.home });
        if still {
            self.at.set(self.at.target);
        }
    }
    /// One frame further. True while something of it moves, or did in the last frame.
    pub fn step(&mut self, now: Instant) -> bool {
        self.was = self.now;
        self.at.advance(now, self.runs, 0.02);
        self.now = self.at.value;
        self.at.moving() || self.was != self.now
    }

    /// Whether a finger that comes down at (x, y) of a page may take it; the phone's screen begins at (left, top).
    pub fn near(&self, x: f32, y: f32, [left, top]: [f32; 2]) -> bool {
        !self.out && (x - left - self.at.value).abs() <= NEAR && (top..top + pics::tall(self.w)).contains(&y)
    }
    /// Whether that is on the side of yours.
    pub fn on_yours(&self, x: f32, left: f32) -> bool {
        self.there() && x - left < self.at.value
    }
    /// A finger has it, from where it came down on; `still`: nothing moves by itself.
    pub fn touch(&mut self, kind: u16, x: f32, t_us: u64, still: bool) {
        let (low, high) = (-OUT, self.w + OUT);
        match kind {
            TOUCH_DOWN => {
                let mut held = Held { by: self.at.value - x, trail: Tracker::default() };
                held.trail.start(t_us, x, 0.0);
                self.held = Some(held);
                self.keep(self.at.value);
            }
            TOUCH_MOVE => {
                let Some(held) = &mut self.held else { return };
                held.trail.add(t_us, x, 0.0);
                let to = (x + held.by).clamp(low, high);
                self.keep(to);
            }
            _ => {
                let Some(mut held) = self.held.take() else { return };
                held.trail.add(t_us, x, 0.0);
                let speed = held.trail.velocity().0;
                let to = self.at.value + speed * 0.16;
                let (to, runs) = if to < self.w * ENDS { (low, &END) } else if to > self.w * (1.0 - ENDS) { (high, &END) } else { (to.clamp(REST, self.w - REST), &STAYS) };
                if (to == low || to == high) && self.at.value != to {
                    fp::feel::haptic("tick");
                }
                self.runs = runs;
                self.at.to(to, speed.clamp(-3000.0, 3000.0));
                if still {
                    self.at.set(to);
                }
            }
        }
    }
    /// It stands there now, wherever it was on its way to.
    fn keep(&mut self, x: f32) {
        self.at.set(x);
    }
    pub fn cancel(&mut self) {
        if self.held.take().is_some() {
            self.runs = &STAYS;
            self.at.to(if self.at.value < REST && self.home < 0.0 { self.home } else { self.at.value.clamp(REST, self.w - REST) }, 0.0);
        }
    }

    /// Where of the phone something is another than in the frame before, as it stands at (x, y) of the screen.
    pub fn rooms(&self, x: f32, y: f32) -> Vec<Rect> {
        let mut out = Vec::new();
        if self.was != self.now {
            // (as far as the line reaches at its head and foot; and near a side, where the body bends towards the drop, all the way to it)
            let (near, reach) = (DROP + ROOT + 2.0, DROP + NECK / 2.0);
            let (a, b) = (self.was.min(self.now), self.was.max(self.now));
            let (a, b) = (if a < near { -1.0 } else { a - reach }, if b > self.w - near { self.w + 1.0 } else { b + reach });
            if a < b {
                out.push(st::rect((x + a).floor(), y - 1.0, (b - a).ceil() + 1.0, pics::tall(self.w) + 2.0));
            }
        }
        out
    }

    /// The phone, its screen at (x, y), with yours, the line and `theirs`, that `blur` points out of focus.
    pub fn draw(&self, cv: &mut Canvas, all: &HashMap<String, Picture>, theirs: &str, [x, y]: [f32; 2], blur: f32) {
        let at = self.at.value.clamp(0.0, self.w);
        let (clip, mid) = (cv.clip(), fp::px(x + at));
        for (from, to, name, blur) in [(clip.x0, mid, self.yours.as_str(), 0.0), (mid, clip.x1, theirs, blur)] {
            cv.set_clip(clip.intersect(Rect::new(from, clip.y0, to, clip.y1)));
            if !cv.clip().is_empty() {
                pics::soft(cv, all.get(name), x, y, self.w, blur);
            }
        }
        cv.set_clip(clip);
        if self.at.value > Self::gone() && self.at.value < self.w - Self::gone() {
            self.line(cv, fp::px(x), fp::px(y));
        }
    }

    /// The line and its drop, on a screen that begins at (left, top) (device pixels).
    fn line(&self, cv: &mut Canvas, left: i32, top: i32) {
        let (w, h) = (self.w, pics::tall(self.w));
        let (wide, high) = ((w * SCALE).round() as i32, (h * SCALE).round() as i32);
        let shape = Shape::of([self.at.value, self.down], w, h);
        // (on a dark page the body is grey, and so is the line; its colours are its own there, they are not exchanged for those of the dark)
        let night = cv.is_dark();
        let ink = |c: Color| if night { dusk::own(c & 0xFF_FFFF) } else { c };
        let body = if night { 0xFF3A_3A3A } else { 0xFF00_0000 };
        let (black, edge) = (ink(body), self.dark && !night);
        let screen = Rect::new(left, top, left + wide, top + high);
        let cut = Cut::new(screen, pics::round(w) * SCALE, CURVE);
        let seen = screen.intersect(cv.clip());
        // (how far the fine edge reaches to both sides of the outline: half a point)
        let rim = if edge { 0.5 } else { 0.0 };
        for cy in seen.y0..seen.y1 {
            let y = ((cy - top) as f32 + 0.5) / SCALE;
            let (whole0, whole1) = cut.whole(cy);
            let mut cx = seen.x0;
            while cx < seen.x1 {
                let x = ((cx - left) as f32 + 0.5) / SCALE;
                let d = shape.far(x, y);
                // (nothing of the outline is nearer than that: all of these are black, or none)
                let clear = ((d.abs() - rim) * SCALE - 0.75).floor() as i32;
                if clear > 0 {
                    let end = (cx + clear).min(seen.x1);
                    if d < 0.0 {
                        let (a, b) = (cx.max(whole0), end.min(whole1));
                        if a < b {
                            cv.fill(Rect::new(a, cy, b, cy + 1), black);
                        }
                        for x in (cx..end).filter(|x| *x < whole0 || *x >= whole1) {
                            cv.blend8(x, cy, black, cut.at(x, cy));
                        }
                    }
                    cx = end;
                    continue;
                }
                let g = shape.steep(x, y, d);
                let share = |d: f32| (0.5 - d * SCALE / g).clamp(0.0, 1.0);
                let there = f32::from(cut.at(cx, cy)) / 255.0;
                if edge {
                    cv.blend(cx, cy, EDGE, share(d - rim) * there);
                }
                cv.blend(cx, cy, black, share(d + rim) * there);
                cx += 1;
            }
        }
        // the two small signs in the drop, each there as long as there is a side to go to, and only on the screen
        let clip = cv.clip();
        cv.set_clip(seen);
        let (x, there) = (self.at.value.clamp(2.0, w - 2.0), smooth(4.0 - DROP, -OUT - 2.0, self.at.value) * smooth(4.0 - DROP, -OUT - 2.0, w - self.at.value));
        for (name, by, side) in [("left", -14.5, self.at.value), ("right", -2.5, w - self.at.value)] {
            let share = there * smooth(6.0, 26.0, side);
            if share > 0.02 {
                p::icon(cv, name, left as f32 / SCALE + x + by, top as f32 / SCALE + self.down - 8.5, 17.0, 1.42, ink(violet::mix(body, 0xFFFF_FFFF, share)));
            }
        }
        cv.set_clip(clip);
    }
}

/// The line, its drop and the body round the screen as one shape.
struct Shape {
    line: f32,
    drop: [f32; 2],
    w: f32,
    h: f32,
    /// How long the bend of the screen's corners is.
    bend: f32,
}
impl Shape {
    fn of([at, down]: [f32; 2], w: f32, h: f32) -> Shape {
        let ahead = |x: f32| AHEAD * smooth(SINKS, -OUT, x);
        Shape { line: at - ahead(at) + ahead(w - at), drop: [at, down], w, h, bend: pics::round(w) * stretch(CURVE) }
    }
    /// How far a point of the screen is from its outline (points); under 0 it is inside.
    fn far(&self, x: f32, y: f32) -> f32 {
        let line = (x - self.line).abs() - LINE;
        let (dx, dy) = (x - self.drop[0], y - self.drop[1]);
        // (away from the drop there is only the line)
        let own = if dy.abs() > DROP + NECK + 1.0 { line } else { smin(line, (dx * dx + dy * dy).sqrt() - DROP, NECK) };
        smin(own, self.wall(x, y).max(0.0) + 1.2, ROOT)
    }
    /// How far inside the screen it is.
    fn wall(&self, x: f32, y: f32) -> f32 {
        let (a, b) = (x.min(self.w - x), y.min(self.h - y));
        let (qx, qy) = (self.bend - a, self.bend - b);
        if qx > 0.0 && qy > 0.0 { self.bend - (qx.powf(CURVE) + qy.powf(CURVE)).powf(1.0 / CURVE) } else { a.min(b) }
    }
    /// How fast that changes there: where shapes run into each other it is flatter than a distance.
    fn steep(&self, x: f32, y: f32, d: f32) -> f32 {
        const E: f32 = 0.25;
        let (gx, gy) = ((self.far(x + E, y) - d) / E, (self.far(x, y + E) - d) / E);
        (gx * gx + gy * gy).sqrt().max(0.35)
    }
}

#[cfg(test)]
mod tests {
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
}
