//! Settings › Display › Night light, the box that says when it is on (854 of the canvas; first drawn as 329): the day from noon to noon as the way of the sun. The night is the bowl under the
//! horizon, and so much of it as the light is on for is filled with that light. Where somebody sets the hours themselves, the two ends of the stretch are pulled along the day, a quarter of an
//! hour at a time. (It stood on Display itself, with its name and its switch in it, until version 23: a drawing nobody needs who came for the brightness.)
use crate::{
    pages::{Night, When},
    studio as s,
};
use violet::{
    faceplate::{spring::{spring, Motion}, tokens::Spring, Typography, SCALE},
    mix,
    shop::parts as p,
    Canvas, Color, Rect,
};

/// The box, and in it the way of the sun: a cosine that begins so far down at noon and is so high to both sides of its middle. The
/// horizon lies where it sets, near its top in winter, low in summer.
pub const H: f32 = 176.0;
const NOON: f32 = 28.0;
const HIGH: f32 = 44.0;
/// The times under it: their top, and how near to the box's sides the middle of each may come.
const TIMES: f32 = H - s::OVER - 20.0;
/// An end of the stretch goes in quarters of an hour; it is a third larger under a finger, which finds it so far off.
const STEP: u16 = 15;
const GROWS: f32 = 0.34;
const REACH: f32 = 30.0;
/// The two ends stay so far apart (points: two hours).
const APART: f32 = s::W / 12.0;
/// The stretch goes to other hours; an end settles on its quarter; what comes and goes; an end under a finger.
const TURNS: Spring = spring(0.46, 0.82);
const SNAPS: Spring = spring(0.18, 0.8);
const COMES: Spring = spring(0.30, 1.0);
const DOWN: Spring = spring(0.12, 1.0);
const UP: Spring = spring(0.32, 0.55);

/// White through the light, at its least, in its middle and at its warmest (runtime/open/night.rs `WARMS`).
const WARMS: [[f32; 3]; 3] = [[1.0, 0.935, 0.885], [1.0, 0.822, 0.655], [1.0, 0.632, 0.282]];
pub fn light(warm: u8) -> Color {
    let w = f32::from(warm.min(100)) / 50.0;
    let (from, k) = if w < 1.0 { (0, w) } else { (1, w - 1.0) };
    (0..3).fold(0xFF00_0000, |out, i| out | (((WARMS[from][i] + (WARMS[from + 1][i] - WARMS[from][i]) * k) * 255.0).round() as u32) << (16 - 8 * i))
}

/// A minute of the day as a place in the box: noon at both its sides.
fn place(minute: u16) -> f32 {
    f32::from((minute + 720) % 1440) / 1440.0 * s::W
}
/// The same as the end of a stretch: noon is the right side.
fn end(minute: u16) -> f32 {
    if minute % 1440 == 720 { s::W } else { place(minute) }
}
fn minute(x: f32) -> u16 {
    let quarter = (x / s::W * 1440.0 / f32::from(STEP)).round() as u16 * STEP;
    (quarter + 720) % 1440
}
/// "22:00", or "10:00 pm" on a phone that counts to twelve.
pub fn clock(minute: u16, all_day: bool) -> String {
    let (h, m) = (minute / 60 % 24, minute % 60);
    if all_day { format!("{h}:{m:02}") } else { format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" }) }
}

/// The way of the sun through the day, from the box's top. While nobody has told the phone the time it is that of a
/// day as long as its night: a drawing, and no time is said by it.
struct Sun {
    noon: f32,
    /// The horizon.
    sky: f32,
}
impl Sun {
    fn of(sun: Option<(u16, u16)>) -> Sun {
        let (set, rise) = sun.map_or((18.0, 6.0), |(a, b)| (f32::from(a) / 60.0, f32::from(b) / 60.0));
        let long = (set - rise).rem_euclid(24.0);
        Sun { noon: rise + long / 2.0, sky: NOON + HIGH * (1.0 - (long / 24.0 * std::f32::consts::PI).cos()) }
    }
    fn at(&self, x: f32) -> f32 {
        let hour = x / s::W * 24.0 + 12.0;
        NOON + HIGH * (1.0 - ((hour - self.noon) / 12.0 * std::f32::consts::PI).cos())
    }
}

/// How the box stands now: where the stretch begins and ends, how much of it is there, and the ends one can pull.
pub struct Sky {
    ends: [Motion; 2],
    there: Motion,
    own: Motion,
    big: [Motion; 2],
    /// The end a finger has, and how far from it the finger is.
    held: Option<(usize, f32)>,
    hours: (u16, u16),
    /// The horizon, where the ends stand.
    line: f32,
}

impl Sky {
    pub fn new(night: &Night) -> Sky {
        let still = Motion::at(0.0);
        let mut sky = Sky { ends: [still; 2], there: still, own: still, big: [still; 2], held: None, hours: (0, 0), line: 0.0 };
        sky.meet(night, true);
        sky
    }
    /// It goes to what is set now.
    pub fn meet(&mut self, night: &Night, at_once: bool) {
        if self.held.is_some() {
            return;
        }
        self.line = Sun::of(night.sun).sky;
        let go = |m: &mut Motion, to: f32| if at_once { m.set(to) } else if m.target != to { m.aim(to) };
        if let Some((from, to)) = night.stretch() {
            self.hours = (from, to);
            go(&mut self.ends[0], place(from));
            go(&mut self.ends[1], end(to));
        }
        go(&mut self.there, f32::from(u8::from(night.stretch().is_some())));
        go(&mut self.own, f32::from(u8::from(night.when == When::Hours)));
    }
    pub fn moving(&self) -> bool {
        self.ends.iter().chain([&self.there, &self.own]).chain(&self.big).any(Motion::moving)
    }
    pub fn step(&mut self, dt: f32) {
        let go = |m: &mut Motion, by: &Spring, near: f32| if m.moving() { m.step(dt, by, near) };
        // (an end that a finger just left is near its quarter; other hours are far)
        for m in &mut self.ends {
            let by = if (m.value - m.target).abs() < 6.0 { &SNAPS } else { &TURNS };
            go(m, by, 0.05);
        }
        go(&mut self.there, &COMES, 0.004);
        go(&mut self.own, &COMES, 0.004);
        for m in &mut self.big {
            let by = if m.target > 0.5 { &DOWN } else { &UP };
            go(m, by, 0.004);
        }
    }

    // ------------------------------------------------------------ a finger, in the box's own points

    /// The end of the stretch that is under a finger, if they can be pulled.
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        let off = |n: usize| (x - self.ends[n].target).abs();
        let n = usize::from(off(1) < off(0));
        (self.own.target > 0.5 && (y - self.line).abs() < REACH && off(n) < REACH).then_some(n)
    }
    pub fn down(&mut self, n: usize, x: f32) {
        self.held = Some((n, self.ends[n].value - x));
        self.big[n].aim(1.0);
    }
    /// It goes with the finger; true when it is another quarter of an hour.
    pub fn pull(&mut self, x: f32) -> bool {
        let Some((n, off)) = self.held else { return false };
        let other = self.ends[1 - n].target;
        let (least, most) = if n == 0 { (0.0, other - APART) } else { (other + APART, s::W) };
        let to = (x + off).clamp(least, most);
        // (past the last it still gives a little)
        let over = x + off - to;
        self.ends[n].set(to + over * 4.4 / (8.0 + 0.55 * over.abs()));
        let was = self.hours;
        if n == 0 { self.hours.0 = minute(to) } else { self.hours.1 = minute(to) }
        self.hours != was
    }
    /// Let go: it settles on its quarter. From when to when it is now.
    pub fn up(&mut self) -> (u16, u16) {
        if let Some((n, _)) = self.held.take() {
            self.big[n].aim(0.0);
            self.ends[n].aim(if n == 0 { place(self.hours.0) } else { end(self.hours.1) });
        }
        self.hours
    }
    #[cfg(test)]
    pub fn hours(&self) -> (u16, u16) {
        self.hours
    }

    // ------------------------------------------------------------ how it looks

    /// The box, its top at `y`; `tile`: its ground.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, y: f32, night: &Night, warm: u8, tile: Color) {
        let t = s::t();
        s::tile(cv, y, H, tile);
        // (its line goes through noon and on: it is cut where the box is)
        let all = cv.clip();
        let clip = all.intersect(Rect::new((s::X * SCALE) as i32, all.y0, ((s::X + s::W) * SCALE) as i32, all.y1));
        cv.set_clip(clip);
        let sun = Sun::of(night.sun);
        let sky = sun.sky;
        let (from, to, there) = (self.ends[0].value, self.ends[1].value, self.there.value.clamp(0.0, 1.0));
        // what is on: the part of the bowl between its two ends, a column of pixels at a time
        if there > 0.0 {
            let fill = mix(tile, light(warm), there);
            let (left, right) = ((from.max(0.0) * SCALE).round() as i32, (to.min(s::W) * SCALE).round() as i32);
            for col in left..right {
                let foot = sun.at((col as f32 + 0.5) / SCALE);
                if foot > sky {
                    let x = col + (s::X * SCALE) as i32;
                    cv.fill(Rect::new(x, ((y + sky) * SCALE) as i32, x + 1, ((y + foot) * SCALE) as i32).intersect(clip), fill);
                }
            }
        }
        let at = |x: f32, dy: f32| ((s::X + x) * SCALE, (y + dy) * SCALE);
        let ((x0, line), (x1, _)) = (at(0.0, sky), at(s::W, sky));
        cv.fill(Rect::new(x0 as i32, line as i32 - 1, x1 as i32, line as i32 + 2).intersect(clip), t.line);
        let steps = 120;
        for n in 0..steps {
            let x = |n: i32| s::W * n as f32 / steps as f32;
            let (a, b) = (at(x(n), sun.at(x(n))), at(x(n + 1), sun.at(x(n + 1))));
            cv.line(a.0, a.1, b.0, b.1, 2.0 * SCALE, t.full);
        }
        // the sun as it stands, when the phone knows the time
        if let (Some(_), Some(now)) = (night.sun, night.now) {
            let (cx, cy) = at(place(now), sun.at(place(now)));
            cv.circle(cx, cy, 10.0 * SCALE, tile);
            cv.circle(cx, cy, 6.0 * SCALE, t.full);
        }
        let own = self.own.value.clamp(0.0, 1.0);
        for (n, x) in [from, to].into_iter().enumerate().filter(|_| own > 0.0) {
            let k = (1.0 + GROWS * self.big[n].value) * own;
            let (cx, cy) = at(x, sky);
            cv.round_rect(Rect::new((cx - 2.0 * SCALE * k) as i32, (cy - 15.0 * SCALE * k) as i32, (cx + 2.0 * SCALE * k) as i32, (cy + 15.0 * SCALE * k) as i32), 2.0 * SCALE * k, t.full);
        }
        // when it begins and ends, under its ends (the hours of the sun only when they are known)
        if there > 0.0 && (night.when != When::Sun || night.sun.is_some()) {
            let ink = mix(tile, t.ink, there);
            for (minute, x, least, most) in [(self.hours.0, from, 40.0, s::W - 96.0), (self.hours.1, to, 94.0, s::W - 40.0)] {
                p::mid(cv, f, s::body(), &clock(minute, night.all_day), s::X + x.clamp(least, most), y + TIMES, ink);
            }
        }
        cv.set_clip(all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn night(when: When) -> Night {
        Night { when, hours: (22 * 60, 7 * 60), sun: Some((963, 492)), now: Some(842), all_day: true, warm: 45, on: false, ..Night::default() }
    }

    #[test]
    fn the_day_goes_from_noon_to_noon() {
        assert_eq!(([place(720), place(0), end(720)], [minute(0.0), minute(s::W / 2.0)]), ([0.0, s::W / 2.0, s::W], [720, 0]));
        for m in (0..1440).step_by(15) {
            assert_eq!(minute(place(m)), m);
        }
        assert_eq!([clock(1320, true), clock(0, true), clock(1320, false), clock(0, false), clock(725, false)], ["22:00", "0:00", "10:00 pm", "12:00 am", "12:05 pm"]);
        // the sun is on the horizon where it sets and rises, over it by day and deep under it at night
        let sun = Sun::of(Some((963, 492)));
        assert!((sun.at(place(963)) - sun.sky).abs() < 0.1 && (sun.at(place(492)) - sun.sky).abs() < 0.1);
        assert!((sun.sky - 49.3).abs() < 1.0, "the canvas's day in December: {}", sun.sky);
        assert!(sun.at(place(842)) < sun.sky && sun.at(place(30)) > sun.sky + 38.0);
        // a day in June: the night is short and flat, over it a long day; all of it stays over the times
        let june = Sun::of(Some((21 * 60 + 33, 4 * 60 + 43)));
        assert!(june.sky > sun.sky + 30.0 && june.at(place(68)) > june.sky + 11.0);
        assert!([&sun, &june].iter().all(|s| (0..344).all(|x| (NOON - 0.1..TIMES - 20.0).contains(&s.at(x as f32)))));
    }

    #[test]
    fn its_ends_are_pulled_a_quarter_at_a_time() {
        let mut sky = Sky::new(&night(When::Hours));
        assert_eq!(sky.hours(), (1320, 420));
        assert_eq!((sky.at(place(1320) + 9.0, 61.0), sky.at(place(420), 49.0), sky.at(place(60), 49.0), sky.at(place(1320), 109.0)), (Some(0), Some(1), None, None));
        sky.down(0, place(1320) + 9.0);
        assert!(!sky.pull(place(1320) + 9.0) && !sky.pull(place(1320) + 8.0), "it does not jump to the finger");
        assert!(sky.pull(place(1290) + 9.0));
        assert_eq!(sky.hours(), (1290, 420));
        // never past noon, nor nearer to the other end than two hours
        sky.pull(-400.0);
        assert_eq!(sky.hours().0, 720);
        sky.pull(400.0);
        assert_eq!(sky.hours().0, 300);
        sky.pull(place(1305) + 9.0);
        assert_eq!(sky.up(), (1305, 420));
        for _ in 0..200 {
            sky.step(0.016);
        }
        assert!(!sky.moving() && (sky.ends[0].value - place(1305)).abs() < 0.01);
        assert_eq!(Sky::new(&night(When::Sun)).at(place(963), 49.0), None, "the sun's hours are nobody's to pull");
    }

    /// Nothing of it is beside its box: the way of the sun goes on past noon, and is cut there.
    #[test]
    fn it_stays_in_its_box() {
        let _held = violet::faceplate::look::hold_worn();
        let mut cv = Canvas::new(violet::W, violet::H);
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        let all = cv.clip();
        let night = night(When::Sun);
        Sky::new(&night).draw(&mut cv, &Typography::load(), 200.0, &night, 45, 0xFFF0_F0F0);
        let (left, right) = ((s::X * SCALE) as usize, ((s::X + s::W) * SCALE) as usize);
        assert!((0..violet::H).all(|y| (0..left).chain(right..violet::W).all(|x| cv.px[y * violet::W + x] == 0xFFFF_FFFF)));
        assert_eq!(cv.clip(), all);
    }

    #[test]
    fn the_light_is_the_one_the_screen_gets() {
        assert_eq!([light(0), light(50), light(100)], [0xFFFF_EEE2, 0xFFFF_D2A7, 0xFFFF_A148]);
    }
}
