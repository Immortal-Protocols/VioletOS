//! A finger that swipes a page back, as the glass tells of it, for the tests of the applications: what is asked of every page on the phone that goes off another
//! under a finger (27 December, the owner: "still not butter") is asked here, once for all of them.
//!
//! Its touches come some 140 times a second, not in step with the pictures, a little early or late and in whole pixels, and each is handed over two milliseconds after it was made. Between them the
//! pictures are drawn, sixty a second and none in between, as the application's own loop draws them. An application says how it takes a touch and how it draws a picture
//! (`Page`); `goes_back` and `comes_back` are the two ways a swipe ends. Each is gone through three times, for the pictures fall between the touches as it happens.
//! `from_anywhere` and `but_not_from` ask where on a page it may begin.
//!
//! `SWIPES=DIR` writes what was on the glass half way, DIR/NAME.ppm; `SAYS=1` says how each went.
use super::{back, SCALE};
use crate::{
    device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    Canvas,
};
use std::time::{Duration, Instant};

/// An application with a page in front that can go back, run by hand.
pub trait Page {
    /// A touch at (x, y) device px, made at `t_us` by the touches' own clock, as the loop takes it at `now`.
    fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, now: Instant);
    /// A picture is due, for `now`: what the loop does then. Where the left edge of the page that goes stands in it (device px); None: none is on its way.
    fn picture(&mut self, now: Instant) -> Option<f32>;
    /// The loop does not sleep until the next touch: the next picture would be another.
    fn wants(&self) -> bool;
    /// What the glass shows.
    fn glass(&self) -> &Canvas;
    /// The page that is in front now, drawn whole and at rest.
    fn whole(&mut self) -> Canvas;
    /// So many pixels of a page may be others from one picture to the next, for what lives on it (Violet's ring).
    fn lives(&self) -> usize {
        0
    }
}

/// How a swipe went, for whoever says so.
#[derive(Clone, Copy, Debug, Default)]
pub struct Went {
    /// How unlike two steps were that the page made one after the other, beyond what the finger's own were (points, the mean); and how unlike they were if it were where the
    /// last touch was, as it used to be.
    pub uneven: f32,
    pub before: f32,
    /// So many pictures after the finger lifted the page was where it went.
    pub pictures: usize,
}

const PICTURE: f64 = 1.0 / 60.0;
const TOUCH: f64 = 0.007_1;
/// So far to the right a finger goes before it rests (points), and in so long; and when it goes on.
const FAR: f64 = 150.0;
const LONG: f64 = 0.38;
const AGAIN: f64 = 0.95;

/// A finger, and how it goes on at the end: by so much, in so long.
struct Hand {
    began: Instant,
    us: u64,
    from: (f32, f32),
    more: f64,
    quick: f64,
    /// Its next touch, and how far across the last one was.
    n: u64,
    seed: u32,
    told: f32,
}
impl Hand {
    /// How far across it is so long after it came down: it stays a moment, speeds up, slows down and rests; a while later it goes on, and lifts on its way.
    fn way(&self, t: f64) -> f64 {
        let u = ((t - 0.04) / LONG).clamp(0.0, 1.0);
        FAR * u * u * (3.0 - 2.0 * u) + self.more * ((t - AGAIN) / self.quick).clamp(0.0, 1.0)
    }
    fn lifts(&self) -> f64 {
        AGAIN + self.quick * 0.8
    }
    fn px(&self, t: f64) -> i32 {
        ((f64::from(self.from.0) + self.way(t)) * f64::from(SCALE)).round() as i32
    }
    fn at(&self, t: f64) -> Instant {
        self.began + Duration::from_secs_f64(t)
    }
    fn some(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        f64::from(self.seed % 1400) / 1e6 - 0.0007
    }
    /// The application is told of every touch that is there by `t`. False: it has lifted.
    fn tells(&mut self, app: &mut impl Page, t: f64) -> bool {
        loop {
            let seed = self.seed;
            let due = self.n as f64 * TOUCH;
            let (made, told) = ((due + 0.3 * self.some()).max(0.0), due + 0.002 + self.some());
            if told > t {
                self.seed = seed;
                return true;
            }
            let kind = if self.n == 0 { TOUCH_DOWN } else if made >= self.lifts() { TOUCH_UP } else { TOUCH_MOVE };
            self.n += 1;
            let x = self.px(made);
            // (one that rests says nothing)
            if kind == TOUCH_MOVE && x == self.px((made - TOUCH).max(0.0)) {
                continue;
            }
            let now = self.at(told);
            self.told = x as f32 / SCALE - self.from.0;
            crate::frame::stands_at(Some(now));
            app.touch(kind, x, (self.from.1 * SCALE) as i32, self.us + (made * 1e6) as u64, now);
            if kind == TOUCH_UP {
                return false;
            }
        }
    }
}
/// (the clock is everybody's again)
struct Stands;
impl Drop for Stands {
    fn drop(&mut self) {
        crate::frame::stands_at(None);
    }
}

/// One swipe, whose first picture is `phase` seconds after the finger came down. How it went, and where the page was in each picture after that lifted (points).
fn swipe(app: &mut impl Page, name: &str, from: (f32, f32), (more, quick): (f64, f64), phase: f64) -> (Went, Vec<f32>) {
    let _stands = Stands;
    let began = Instant::now();
    let mut hand = Hand { began, us: back::touch_time(began), from, more, quick, n: 0, seed: 0x2545_f491, told: 0.0 };
    // where the page was in each picture, where the finger was then, and where its last touch (points)
    let (mut at, mut finger, mut last, mut slept, mut t) = (Vec::<f32>::new(), Vec::<f32>::new(), Vec::<f32>::new(), 0, phase);
    while hand.tells(app, t) {
        if !app.wants() {
            // (while it stays, nothing is drawn)
            slept += 1;
        } else {
            crate::frame::stands_at(Some(hand.at(t)));
            let (x, goes) = (app.picture(hand.at(t)).unwrap_or(0.0) / SCALE, hand.way(t) as f32);
            if let (Some(was), Some(had)) = (at.last(), finger.last()) {
                let (by, went) = (x - was, goes - had);
                assert!(by < went.max(0.0) + 5.0, "{name}: it jumps by {by} to {x}, and the finger went {went}");
                assert!(by > went.min(0.0) - if went < 0.0 { 2.0 } else { 0.6 }, "{name}: it goes back by {by} to {x}, and the finger went {went}");
            }
            assert!(x < goes + 4.5, "{name}: at {x} it is ahead of the finger, which is at {goes}");
            at.push(x);
            finger.push(goes);
            last.push(hand.told);
        }
        if (LONG + 0.3..AGAIN).contains(&t) {
            let (x, there) = (at.last().copied().unwrap_or(0.0), back::along(FAR as f32));
            assert!((x - there).abs() < 0.51, "{name}: the finger rests at {there}, and the page at {x}");
        }
        t += PICTURE;
    }
    assert!(slept > 5, "{name}: it is drawn on and on under a finger that rests");
    let step = |v: &[f32], i: usize| v[i + 1] - v[i];
    // (from where it is with the finger: until then it is to go a little faster)
    let sets_off = (3..at.len() - 1).find(|&i| at[i] > 0.0 && finger[i] - at[i] < 0.35 * step(&finger, i - 1) + 1.0).unwrap_or(at.len() - 2);
    let unlike = |at: &[f32]| {
        let all: Vec<f32> = (sets_off..at.len() - 2)
            .filter(|&i| step(&finger, i) > 0.5 && step(&finger, i + 1) > 0.5)
            .map(|i| (step(at, i + 1) - step(at, i) - step(&finger, i + 1) + step(&finger, i)).abs())
            .collect();
        all.iter().sum::<f32>() / all.len().max(1) as f32
    };
    let (uneven, before) = (unlike(&at), unlike(&last));
    if let Ok(dir) = std::env::var("SWIPES") {
        let c = app.glass();
        let mut out = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
        out.extend(c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        let _ = std::fs::write(format!("{dir}/{name}.ppm"), out);
    }
    // and by itself
    let mut own = vec![at[at.len() - 1]];
    loop {
        assert!(app.wants(), "{name}: the loop sleeps while the page is on its way");
        crate::frame::stands_at(Some(hand.at(t)));
        let x = app.picture(hand.at(t));
        t += PICTURE;
        let Some(x) = x else { break };
        own.push(x / SCALE);
        assert!(own.len() < 90, "{name}: it never is where it goes: {own:?}");
    }
    // what is in front now is all there is, in that picture and in the ones after it
    let whole = app.whole();
    for more in 0..3 {
        let other = app.glass().px.iter().zip(whole.px.iter()).filter(|(a, b)| a != b).count();
        assert!(other <= app.lives(), "{name}: {other} pixels of something else are seen {more} pictures after it was where it went");
        crate::frame::stands_at(Some(hand.at(t)));
        app.picture(hand.at(t));
        t += PICTURE;
    }
    (Went { uneven, before, pictures: own.len() }, own)
}

fn thrice<P: Page>(app: &impl Fn() -> P, name: &str, from: (f32, f32), ends: (f64, f64), of: impl Fn(&[f32])) -> Went {
    let mut worst = Went::default();
    for phase in [0.003, 0.008, 0.014] {
        let (went, own) = swipe(&mut app(), name, from, ends, phase);
        of(&own);
        worst = Went { uneven: worst.uneven.max(went.uneven), before: worst.before.max(went.before), pictures: worst.pictures.max(went.pictures) };
    }
    if std::env::var("SAYS").is_ok() {
        println!("{name}: steps differ by {:.2} points (where the last touch was: {:.2}); let go, it is there after {} pictures", worst.uneven, worst.before, worst.pictures);
    }
    assert!(worst.uneven < 1.0, "{name}: its steps differ by {} points", worst.uneven);
    worst
}

/// A finger that comes down at (`x`, `y`) points swipes the page in front away, once at a pace and once slowly. The page goes with it, evenly, and rests where it rests; let go
/// it goes on as it went, is gone in 18 pictures at the most, and nothing of it is seen after that.
pub fn goes_back<P: Page>(app: impl Fn() -> P, name: &str, x: f32, y: f32) -> Went {
    let mut worst = Went::default();
    // (the finger's 583 and 117 points a second are 9.7 and 1.9 from one picture to the next)
    for (ends, least) in [((70.0, 0.6), 1.0), ((70.0, 0.12), 6.0)] {
        let went = thrice(&app, name, (x, y), ends, |own| {
            assert!(own.windows(2).all(|w| w[1] > w[0] - 0.01), "{name}: let go, it only goes on: {own:?}");
            assert!(own.len() < 3 || (least..20.0).contains(&(own[1] - own[0])), "{name}: let go it goes on as it went: {own:?}");
        });
        assert!(went.pictures <= 18, "{name}: {} pictures until it was gone", went.pictures);
        worst = Went { uneven: worst.uneven.max(went.uneven), before: worst.before.max(went.before), pictures: worst.pictures.max(went.pictures) };
    }
    worst
}

/// It thinks better of it, goes back and lets go: the page comes back to its place, and never past it.
pub fn comes_back<P: Page>(app: impl Fn() -> P, name: &str, x: f32, y: f32) -> Went {
    thrice(&app, name, (x, y), (-90.0, 0.25), |own| {
        assert!(own.iter().all(|x| *x >= 0.0) && own.windows(2).all(|w| w[1] < w[0] + 0.01), "{name}: it comes back: {own:?}");
    })
}

/// A short, quick stroke from (`x`, `y`) by (`dx`, `dy`) points: how far the page went with the finger at the most, and where it was seen last once that had lifted (points).
fn stroke(app: &mut impl Page, (x, y): (f32, f32), (dx, dy): (f32, f32)) -> (f32, f32) {
    let _stands = Stands;
    let (began, n) = (Instant::now(), 14u64);
    let us = back::touch_time(began);
    let (mut furthest, mut last) = (0.0f32, 0.0);
    for i in 0..=n + 60 {
        let now = began + Duration::from_micros(i * 8_333);
        crate::frame::stands_at(Some(now));
        if i <= n {
            let k = i as f32 / n as f32;
            let kind = if i == 0 { TOUCH_DOWN } else if i == n { TOUCH_UP } else { TOUCH_MOVE };
            app.touch(kind, ((x + dx * k) * SCALE) as i32, ((y + dy * k) * SCALE) as i32, us + i * 8_333, now);
        }
        if i % 2 == 1 && app.wants() {
            match app.picture(now) {
                Some(x) if i < n => furthest = furthest.max(x / SCALE),
                Some(x) => last = x / SCALE,
                None if i > n => break,
                None => {}
            }
        }
    }
    (furthest, last)
}

/// From each of these places on the page in front (points) a finger that goes across swipes that back; one that goes up or down does not.
pub fn from_anywhere<P: Page>(app: impl Fn() -> P, name: &str, places: &[(f32, f32)]) {
    for &from in places {
        let (furthest, last) = stroke(&mut app(), from, (130.0, 6.0));
        assert!(furthest > 60.0 && last > 0.6 * crate::W as f32 / SCALE, "{name}: from {from:?} the page goes {furthest} with the finger, and is seen last at {last}");
        let (furthest, last) = stroke(&mut app(), from, (6.0, if from.1 > 300.0 { -110.0 } else { 110.0 }));
        assert!(furthest == 0.0 && last == 0.0, "{name}: from {from:?} up or down it went {furthest}");
    }
}

/// In these places is what is pushed sideways itself, or written into: the page stays where it is.
pub fn but_not_from<P: Page>(app: impl Fn() -> P, name: &str, places: &[(f32, f32)]) {
    for &from in places {
        let (furthest, last) = stroke(&mut app(), from, (130.0, 6.0));
        assert!(furthest == 0.0 && last == 0.0, "{name}: from {from:?} the page goes {furthest}, and is seen last at {last}");
    }
}
