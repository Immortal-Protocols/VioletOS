//! A tile carried in edit mode (os/shell.js › carry; os.css `.os-lift`, `.os-land`).
//!
//! Picked up, the tile grows to 1.04 of its size over `duration-quick` on the standard curve
//! (os.css: `.os-cell` moves its `scale` on that transition) and follows the finger one to
//! one; the others go on trembling under it. Let go anywhere but the bin, it comes down where
//! it belongs on the `move` spring (0.35 s, damping 1), from the speed the finger let it go
//! with, as `back[0/1].to(0, { velocity })`, and goes back to its size on the same curve it
//! grew on. A finger that takes it again on its way catches it where it is.
//!
//! What it costs: the tile is drawn once on its own (or taken from edit mode's still picture);
//! each frame its pixels are set where it is, at its size of the moment, over the trembling
//! picture. Nothing of Home is drawn anew while it moves (a whole drawing, 53 to 85 ms on the
//! phone, was made on every move of the finger).
//!
//! Also here: `Trail`, the finger's samples by the touch's own time, for the speed it lets go
//! with; and the speed Home scrolls at while a tile is held at its top or foot.
use std::collections::VecDeque;
use std::time::Instant;

use crate::foot::{Curve, Tween};
use violet::faceplate::{
    self as fp,
    spring::Motion,
    tokens::{self, duration, gesture},
};
use violet::{Canvas, Rect};

/// The carried tile's size (os.css `.os-lift { scale: 1.04 }`).
pub const LIFT: f32 = 1.04;
/// A carried tile's way back rests within a quarter of a device pixel.
const REST_PX: f32 = 0.25;

/// Samples older than this (µs) do not count for the speed (`gesture.velocityWindow`).
const WINDOW_US: u64 = gesture::VELOCITY_WINDOW as u64 * 1000;
/// A finger still this long before it lifted lets go with no speed (as `scroll.rs`).
const STALE_US: u64 = 40_000;

/// The finger's last samples, (µs, x, y) in device px, by the touch's own time
/// (`scroll::stamp`): the times the events were handled lag in bunches behind a drawn frame.
#[derive(Clone, Debug)]
pub struct Trail {
    samples: VecDeque<(u64, i32, i32)>,
}

impl Trail {
    pub fn new(x: i32, y: i32, t_us: u64) -> Self {
        Trail { samples: [(t_us, x, y)].into_iter().collect() }
    }

    /// A sample of the finger.
    pub fn push(&mut self, x: i32, y: i32, t_us: u64) {
        if self.samples.back().is_some_and(|&(t, _, _)| t_us < t) {
            return;
        }
        self.samples.push_back((t_us, x, y));
        while self.samples.len() > 2 && self.samples.front().is_some_and(|&(t, _, _)| t_us - t > WINDOW_US) {
            self.samples.pop_front();
        }
    }

    /// The finger's speed over the window (logical px a second, down and right positive).
    pub fn velocity(&self) -> (f32, f32) {
        let (Some(&(t0, x0, y0)), Some(&(t1, x1, y1))) = (self.samples.front(), self.samples.back()) else { return (0.0, 0.0) };
        if t1 <= t0 {
            return (0.0, 0.0);
        }
        let dt = (t1 - t0) as f32 / 1e6;
        ((x1 - x0) as f32 / fp::SCALE / dt, (y1 - y0) as f32 / fp::SCALE / dt)
    }

    /// The finger lifted at (`x`, `y`) at `t_us`: the speed it let go with, none if it had
    /// been still for a while before.
    pub fn release(&mut self, x: i32, y: i32, t_us: u64) -> (f32, f32) {
        if self.samples.back().is_some_and(|&(t, _, _)| t_us.saturating_sub(t) > STALE_US) {
            return (0.0, 0.0);
        }
        self.push(x, y, t_us);
        self.velocity()
    }
}

/// The tile carried, or coming down where it belongs.
pub struct Carry {
    pub name: String,
    /// the tile at its own size, its box filling it
    sprite: Canvas,
    /// the sprite at `LIFT`, made once the tile has grown
    lifted: Option<Canvas>,
    /// a canvas of the lifted sprite's size to make it in (`lifted_size`), given at the pick
    room: Option<Canvas>,
    /// its top left while the finger holds it (device px)
    at: (f32, f32),
    /// where the finger holds it, from its top left
    pub grab: (i32, i32),
    /// its size: 1 to `LIFT` and back
    scale: Tween,
    /// on its way back: how far it still is from its place, x and y (device px)
    back: Option<(Motion, Motion)>,
    /// the speed Home scrolls at while the tile is held at the top or the foot (logical px a
    /// second, down positive)
    scrolling: Motion,
    /// the box it was drawn in last
    pub drawn: Option<Rect>,
}

impl Carry {
    /// Picked up at `at` (its top left), held at `grab` from there.
    pub fn pick(name: String, sprite: Canvas, at: (i32, i32), grab: (i32, i32), now: Instant) -> Carry {
        let mut scale = Tween::at(1.0);
        scale.aim(LIFT, now, 0.0, duration::QUICK / 1000.0, Curve::Standard);
        Carry { name, sprite, lifted: None, room: None, at: (at.0 as f32, at.1 as f32), grab, scale, back: None, scrolling: Motion::at(0.0), drawn: None }
    }

    /// A canvas of `lifted_size` to make the grown tile in (one kept from before: a new one is
    /// fresh memory, found page by page as the tile is first drawn grown).
    pub fn give_room(&mut self, room: Canvas) {
        self.room = Some(room);
    }

    /// The finger moved: the tile's top left follows it.
    pub fn follow(&mut self, x: i32, y: i32) {
        self.at = ((x - self.grab.0) as f32, (y - self.grab.1) as f32);
    }

    /// Its top left now (device px), held or on its way back to `cell`.
    pub fn top_left(&self, cell: Rect) -> (f32, f32) {
        match &self.back {
            Some((x, y)) => (cell.x0 as f32 + x.value, cell.y0 as f32 + y.value),
            None => self.at,
        }
    }

    /// Is it on its way back to its place.
    pub fn landing(&self) -> bool {
        self.back.is_some()
    }

    /// Let go at its top left of now, with the finger's speed (logical px a second): it comes
    /// down at `cell`, its place, on the move spring, and back to its size.
    pub fn land(&mut self, cell: Rect, velocity: (f32, f32), now: Instant) {
        let (mut x, mut y) = (Motion::at(self.at.0 - cell.x0 as f32), Motion::at(self.at.1 - cell.y0 as f32));
        x.to(0.0, velocity.0 * fp::SCALE);
        y.to(0.0, velocity.1 * fp::SCALE);
        self.back = Some((x, y));
        self.scale.aim(1.0, now, 0.0, duration::QUICK / 1000.0, Curve::Standard);
    }

    /// Taken again on its way back: held where it is now, and lifted again.
    pub fn catch(&mut self, cell: Rect, grab: (i32, i32), now: Instant) {
        self.at = self.top_left(cell);
        self.back = None;
        self.grab = grab;
        self.scale.aim(LIFT, now, 0.0, duration::QUICK / 1000.0, Curve::Standard);
    }

    /// One frame of its way back. True once it is in its place, at its size.
    pub fn step(&mut self, now: Instant) -> bool {
        if let Some((x, y)) = self.back.as_mut() {
            x.advance(now, &tokens::spring::MOVE, REST_PX);
            y.advance(now, &tokens::spring::MOVE, REST_PX);
            return !x.moving() && !y.moving() && !self.scale.moving(now);
        }
        false
    }

    /// Its size now.
    pub fn size(&self, now: Instant) -> f32 {
        self.scale.value(now)
    }

    /// Where its pixels are (for tests).
    #[cfg(test)]
    pub fn sprite_at(&self) -> *const u32 {
        self.sprite.px[..].as_ptr()
    }

    /// The tile at its own size, and the canvas it was drawn grown in (to be kept for the next).
    pub fn into_canvases(self) -> (Canvas, Option<Canvas>) {
        (self.sprite, self.lifted.or(self.room))
    }

    /// The box it stands in now (device px), at its size of the moment about its middle.
    pub fn rect(&self, cell: Rect, now: Instant) -> Rect {
        let (x, y) = self.top_left(cell);
        let k = self.size(now);
        let (w, h) = (self.sprite.w as f32, self.sprite.h as f32);
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        Rect::new((cx - w * k / 2.0).floor() as i32, (cy - h * k / 2.0).floor() as i32, (cx + w * k / 2.0).ceil() as i32, (cy + h * k / 2.0).ceil() as i32)
    }

    /// Draw it into `out` within `area`, over what is there (the ground in its corners is not
    /// part of it).
    pub fn draw(&mut self, out: &mut Canvas, cell: Rect, area: Rect, ground: u32, now: Instant) {
        let (x, y) = self.top_left(cell);
        let k = self.size(now);
        let (w, h) = (self.sprite.w as f32, self.sprite.h as f32);
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        self.drawn = Some(self.rect(cell, now));
        if k == 1.0 {
            put(out, &self.sprite, x.round() as i32, y.round() as i32, area, ground);
        } else if k == LIFT && !self.scale.moving(now) {
            // grown, it stays that size while it is carried: scaled once
            let (sprite, room) = (&self.sprite, &mut self.room);
            let lifted = self.lifted.get_or_insert_with(|| scale_sprite(room.take(), sprite, LIFT, ground));
            let (lw, lh) = (lifted.w as f32, lifted.h as f32);
            put(out, lifted, (cx - lw / 2.0).round() as i32, (cy - lh / 2.0).round() as i32, area, ground);
        } else {
            scaled_over(out, &self.sprite, (cx, cy), k, area, ground);
        }
    }

    /// While it is held at the top or the foot of the glass Home scrolls under it: `depth` is
    /// how far into that edge the finger is (−1 the very top, 1 the very foot, 0 neither).
    /// The speed follows on a critically damped spring (the move spring), so it neither jumps
    /// in nor stops dead; this frame's move in logical px for `dt` seconds.
    pub fn scroll_by(&mut self, depth: f32, dt: f32, now: Instant) -> f32 {
        self.scrolling.advance(now, &tokens::spring::MOVE, 1.0);
        let to = depth.clamp(-1.0, 1.0) * SCROLL_MOST;
        if self.scrolling.target != to {
            self.scrolling.aim(to);
        }
        self.scrolling.value * dt
    }

    /// Home has met its top or foot: the speed is spent.
    pub fn stop_scrolling(&mut self) {
        self.scrolling.set(0.0);
    }
}

/// The fastest Home scrolls under a carried tile (logical px a second): the twelve a move of
/// the finger it took before, at sixty moves a second.
pub const SCROLL_MOST: f32 = 720.0;
/// The edges that scroll Home under a carried tile (logical px): the top down to 16 under the
/// field's line, and the last 48 of the glass.
pub fn scroll_depth(y: i32) -> f32 {
    let y = y as f32 / fp::SCALE;
    let top = crate::bento::FIELD_Y + 16.0;
    let foot = tokens::device::HANDSET.height - 48.0;
    if y < top {
        -((top - y) / top).clamp(0.0, 1.0)
    } else if y > foot {
        ((y - foot) / 48.0).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// `sprite` with its top left at (`x`, `y`) into `out` within `area`, its ground left out.
fn put(out: &mut Canvas, sprite: &Canvas, x: i32, y: i32, area: Rect, ground: u32) {
    let dst = Rect::new(x, y, x + sprite.w as i32, y + sprite.h as i32).intersect(area).intersect(out.bounds());
    if dst.is_empty() {
        return;
    }
    for yy in dst.y0..dst.y1 {
        let s = (yy - y) as usize * sprite.w;
        let d = yy as usize * out.w;
        for xx in dst.x0..dst.x1 {
            let p = sprite.px[s + (xx - x) as usize];
            if p != ground {
                out.px[d + xx as usize] = p;
            }
        }
    }
}

/// The size of a `w` × `h` tile drawn at `LIFT` in a canvas of its own.
pub fn lifted_size(w: usize, h: usize) -> (usize, usize) {
    ((w as f32 * LIFT).ceil() as usize, (h as f32 * LIFT).ceil() as usize)
}

/// `sprite` drawn `k` times its size into a canvas of its own (its ground round it): `room`
/// if it is that size.
fn scale_sprite(room: Option<Canvas>, sprite: &Canvas, k: f32, ground: u32) -> Canvas {
    let (w, h) = ((sprite.w as f32 * k).ceil() as usize, (sprite.h as f32 * k).ceil() as usize);
    let mut out = room.filter(|c| (c.w, c.h) == (w, h)).unwrap_or_else(|| Canvas::new(w, h));
    out.reset_clip();
    out.fill(out.bounds(), ground);
    let area = out.bounds();
    scaled_over(&mut out, sprite, (w as f32 / 2.0, h as f32 / 2.0), k, area, ground);
    out
}

/// `sprite`, `k` times its size about the point (`cx`, `cy`) of `out`, sampled between pixels,
/// within `area`; where all four samples are its ground, what is under it stays. (Where the
/// four pixels a sample falls between are one colour, so is the sample: along a row a run of
/// such pixels, most of a tile being its plate, is laid at once, as far as the two rows of the
/// sprite under it stay that colour; the pixels laid are the ones a sample each would give.)
fn scaled_over(out: &mut Canvas, sprite: &Canvas, (cx, cy): (f32, f32), k: f32, area: Rect, ground: u32) {
    let (w, h) = (sprite.w as f32, sprite.h as f32);
    let (x0, y0) = (cx - w * k / 2.0, cy - h * k / 2.0);
    let dst = Rect::new(x0.floor() as i32, y0.floor() as i32, (x0 + w * k).ceil() as i32, (y0 + h * k).ceil() as i32).intersect(area).intersect(out.bounds());
    if dst.is_empty() || sprite.w == 0 || sprite.h == 0 {
        return;
    }
    let (sw, sh) = (sprite.w as i32, sprite.h as i32);
    let px = |sx: i32, sy: i32| -> u32 {
        if sx < 0 || sy < 0 || sx >= sw || sy >= sh { ground } else { sprite.px[(sy * sw + sx) as usize] }
    };
    // where a pixel's middle falls in the sprite, in 1/256 of a pixel
    let at = |d: f32, o: f32| -> i32 { (((d + 0.5 - o) / k - 0.5) * 256.0).round() as i32 };
    let cols: Vec<i32> = (dst.x0..dst.x1).map(|x| at(x as f32, x0)).collect();
    let len = cols.len();
    let row_of = |sy: i32| (sy >= 0 && sy < sh).then(|| &sprite.px[(sy * sw) as usize..((sy + 1) * sw) as usize]);
    for y in dst.y0..dst.y1 {
        let fy = at(y as f32, y0);
        let (sy, wy) = (fy >> 8, (fy & 255) as u32);
        let row = y as usize * out.w + dst.x0 as usize;
        let rows = row_of(sy).zip(row_of(sy + 1));
        let mut n = 0;
        while n < len {
            let fx = cols[n];
            let (sx, wx) = (fx >> 8, (fx & 255) as u32);
            if let Some((top, bottom)) = rows.filter(|_| sx >= 0 && sx + 1 < sw) {
                let (sx, c) = (sx as usize, top[sx as usize]);
                if top[sx + 1] == c && bottom[sx] == c && bottom[sx + 1] == c {
                    // the columns on from it that are this colour in both rows, and the pixels
                    // whose samples fall within them (their columns only go on, a step or none
                    // a pixel)
                    let last = sx + 1 + crate::tremble::same_run(&top[sx + 2..], &bottom[sx + 2..], c);
                    let mut m = n + 1;
                    while m < len && (cols[m] >> 8) as usize + 1 <= last {
                        m += 1;
                    }
                    if c != ground {
                        out.px[row + n..row + m].fill(0xff00_0000 | c);
                    }
                    n = m;
                    continue;
                }
            }
            let (p00, p10, p01, p11) = (px(sx, sy), px(sx + 1, sy), px(sx, sy + 1), px(sx + 1, sy + 1));
            if !(p00 == ground && p10 == ground && p01 == ground && p11 == ground) {
                let top = violet::canvas::mix_w(p00, p10, wx);
                let bottom = violet::canvas::mix_w(p01, p11, wx);
                out.px[row + n] = violet::canvas::mix_w(top, bottom, wy);
            }
            n += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// The speed is the touch's own: samples handled late in a bunch (as after a drawn frame)
    /// do not change it; a finger still before it lifts lets go with none (home-12).
    #[test]
    fn the_speed_is_read_from_the_touchs_own_times() {
        // 6 device px (3 logical) every 8 ms downward = 375 logical px a second
        let mut t = Trail::new(100, 200, 1_000_000);
        for k in 1..=10u64 {
            t.push(100, 200 + 6 * k as i32, 1_000_000 + 8_000 * k);
        }
        let (vx, vy) = t.release(100, 266, 1_088_000);
        assert!(vx.abs() < 1e-3 && (vy - 375.0).abs() < 1.0, "{vx} {vy}");
        // the window: only the last 100 ms count
        let mut t = Trail::new(0, 0, 0);
        t.push(0, 400, 50_000);
        for k in 1..=20u64 {
            t.push(0, 400 + 2 * k as i32, 50_000 + 10_000 * k);
        }
        let (_, vy) = t.velocity();
        assert!((vy - 100.0).abs() < 1.0, "{vy}");
        // still 60 ms before the lift: no throw
        let mut t = Trail::new(0, 0, 1_000_000);
        t.push(0, 100, 1_016_000);
        assert_eq!(t.release(0, 100, 1_076_000), (0.0, 0.0));
        // a sample older than the last is left out
        let mut t = Trail::new(0, 0, 1_000_000);
        t.push(0, 20, 1_016_000);
        t.push(0, 999, 1_010_000);
        assert!((t.velocity().1 - 20.0 / fp::SCALE / 0.016).abs() < 1.0);
    }

    fn sprite() -> Canvas {
        let mut c = Canvas::new(60, 40);
        c.fill(c.bounds(), 0xffff_ffff);
        c
    }

    /// Picked up it grows to 1.04 on the standard curve over `quick`; let go it comes down
    /// where it belongs on the move spring from the finger's speed, without passing its place
    /// the way it was thrown, and is back at its size (home-2, home-22).
    #[test]
    fn let_go_it_comes_down_where_it_belongs_with_the_fingers_speed() {
        let t0 = Instant::now();
        let mut c = Carry::pick("notes".into(), sprite(), (300, 500), (10, 10), t0);
        let q = Duration::from_secs_f32(duration::QUICK / 1000.0);
        assert_eq!(c.size(t0), 1.0);
        let half = c.size(t0 + q / 2);
        assert!(half > 1.02 && half < LIFT, "{half}");
        assert_eq!(c.size(t0 + q), LIFT);
        c.follow(410, 710);
        let cell = Rect::new(100, 300, 160, 340);
        assert_eq!(c.top_left(cell), (400.0, 700.0));
        // let go moving down and right at 500 logical px a second
        c.land(cell, (500.0, 500.0), t0 + q);
        let (mut x, mut y) = c.back.unwrap();
        assert_eq!((x.value, y.value), (300.0, 400.0));
        assert_eq!((x.velocity, y.velocity), (500.0 * fp::SCALE, 500.0 * fp::SCALE));
        // the hand's speed carries it on a little first: further than where it was let go
        x.step(1.0 / 60.0, &tokens::spring::MOVE, REST_PX);
        assert!(x.value > 300.0, "{}", x.value);
        let mut least = f32::MAX;
        for _ in 0..90 {
            x.step(1.0 / 60.0, &tokens::spring::MOVE, REST_PX);
            y.step(1.0 / 60.0, &tokens::spring::MOVE, REST_PX);
            least = least.min(x.value.min(y.value));
        }
        assert!(least > -0.5, "critically damped: it does not pass its place ({least})");
        assert!(!x.moving() && !y.moving() && x.value == 0.0 && y.value == 0.0);
        assert_eq!(c.size(t0 + q * 3), 1.0, "back to its size");
    }

    /// A tile taken again on its way back is caught where it is, not where it was going.
    #[test]
    fn taken_again_on_its_way_it_is_caught_where_it_is() {
        let t0 = Instant::now();
        let cell = Rect::new(100, 300, 160, 340);
        let mut c = Carry::pick("notes".into(), sprite(), (300, 500), (10, 10), t0);
        c.land(cell, (0.0, 0.0), t0);
        if let Some((x, y)) = c.back.as_mut() {
            x.step(0.05, &tokens::spring::MOVE, REST_PX);
            y.step(0.05, &tokens::spring::MOVE, REST_PX);
        }
        let now = c.top_left(cell);
        assert!(now.0 < 300.0 && now.0 > 100.0);
        c.catch(cell, (5, 5), t0);
        assert_eq!(c.top_left(cell), now);
        assert!(!c.landing());
    }

    /// Drawn at its size it is its own pixels, its ground left out; grown it covers 1.04 of
    /// its box about its middle.
    #[test]
    fn it_is_drawn_over_what_is_under_it() {
        let ground = 0xff10_1010;
        let t0 = Instant::now();
        let mut s = Canvas::new(50, 50);
        s.fill(s.bounds(), ground);
        s.fill(Rect::new(1, 1, 49, 49), 0xffff_ffff);
        let mut out = Canvas::new(200, 200);
        out.fill(out.bounds(), 0xff00_00ff);
        let area = out.bounds();
        let cell = Rect::new(0, 0, 50, 50);
        let mut c = Carry::pick("a".into(), s, (20, 20), (0, 0), t0);
        c.draw(&mut out, cell, area, ground, t0);
        assert_eq!(out.get(20, 20), 0xff00_00ff, "its ground corner is not drawn");
        assert_eq!(out.get(45, 45), 0xffff_ffff);
        assert_eq!(out.get(69, 45), 0xff00_00ff);
        out.fill(out.bounds(), 0xff00_00ff);
        let later = t0 + Duration::from_secs(1);
        c.draw(&mut out, cell, area, ground, later);
        let r = c.rect(cell, later);
        assert!(r.width() >= 52 && r.width() <= 53, "{r:?}");
        // its white reached column 68 at its size; grown, 69 is (all but) white too
        assert!((out.get(69, 45) >> 16) & 0xff > 0xe0, "grown past its box: {:x}", out.get(69, 45));
    }

    /// The tile scaled as it was before runs of one colour were laid at once (a sample a
    /// pixel): what it draws now has to be this, pixel for pixel.
    fn scaled_a_sample_a_pixel(out: &mut Canvas, sprite: &Canvas, (cx, cy): (f32, f32), k: f32, area: Rect, ground: u32) {
        let (w, h) = (sprite.w as f32, sprite.h as f32);
        let (x0, y0) = (cx - w * k / 2.0, cy - h * k / 2.0);
        let dst = Rect::new(x0.floor() as i32, y0.floor() as i32, (x0 + w * k).ceil() as i32, (y0 + h * k).ceil() as i32).intersect(area).intersect(out.bounds());
        if dst.is_empty() {
            return;
        }
        let (sw, sh) = (sprite.w as i32, sprite.h as i32);
        let px = |sx: i32, sy: i32| -> u32 { if sx < 0 || sy < 0 || sx >= sw || sy >= sh { ground } else { sprite.px[(sy * sw + sx) as usize] } };
        let at = |d: f32, o: f32| -> i32 { (((d + 0.5 - o) / k - 0.5) * 256.0).round() as i32 };
        for y in dst.y0..dst.y1 {
            let fy = at(y as f32, y0);
            let (sy, wy) = (fy >> 8, (fy & 255) as u32);
            for x in dst.x0..dst.x1 {
                let fx = at(x as f32, x0);
                let (sx, wx) = (fx >> 8, (fx & 255) as u32);
                let (p00, p10, p01, p11) = (px(sx, sy), px(sx + 1, sy), px(sx, sy + 1), px(sx + 1, sy + 1));
                if p00 == ground && p10 == ground && p01 == ground && p11 == ground {
                    continue;
                }
                let top = violet::canvas::mix_w(p00, p10, wx);
                let bottom = violet::canvas::mix_w(p01, p11, wx);
                out.px[y as usize * out.w + x as usize] = violet::canvas::mix_w(top, bottom, wy);
            }
        }
    }

    /// Runs of one colour laid at once give the very pixels a sample a pixel gave, at every
    /// size it is drawn at on its way up and down, its ground (in its corners and inside it)
    /// leaving what is under it, cut off by the area's edges.
    #[test]
    fn a_grown_tile_is_the_samples_it_stands_for() {
        let ground = 0xff10_1010;
        let mut s = Canvas::new(333, 170);
        s.fill(s.bounds(), ground);
        s.round_rect(Rect::new(0, 0, 333, 170), 24.0, 0xffe8_e4dc);
        s.fill(Rect::new(30, 30, 90, 34), 0xff20_2020);
        s.fill(Rect::new(200, 20, 240, 60), ground);
        for i in 0..400u32 {
            let (x, y) = ((i * 37 % 333) as i32, (i * 91 % 170) as i32);
            s.px[(y * 333 + x) as usize] = 0xff00_0000 | i.wrapping_mul(2_654_435_761);
        }
        let mut under = Canvas::new(720, 600);
        for (i, p) in under.px.iter_mut().enumerate() {
            *p = 0xff00_0000 | (i as u32).wrapping_mul(40503);
        }
        for (k, (cx, cy), area) in [
            (1.0f32, (360.0f32, 300.0f32), under.bounds()),
            (1.013, (360.3, 300.7), under.bounds()),
            (1.027, (200.5, 120.25), under.bounds()),
            (LIFT, (360.0, 300.0), under.bounds()),
            (LIFT, (150.0, 90.0), Rect::new(0, 100, 720, 400)),
            (1.035, (600.0, 500.0), Rect::new(20, 0, 700, 560)),
        ] {
            let (mut a, mut b) = (Canvas::new(720, 600), Canvas::new(720, 600));
            a.px.copy_from_slice(&under.px);
            b.px.copy_from_slice(&under.px);
            scaled_over(&mut a, &s, (cx, cy), k, area, ground);
            scaled_a_sample_a_pixel(&mut b, &s, (cx, cy), k, area, ground);
            assert!(a.px[..] == b.px[..], "at {k}, about ({cx}, {cy})");
        }
    }

    /// Held at the top or the foot Home scrolls at a speed that grows with how far into the
    /// edge the finger is, reached on a spring, not a step per move (home-20).
    #[test]
    fn held_at_an_edge_home_scrolls_at_a_speed_it_comes_to() {
        let _look = violet::faceplate::look::hold_worn();
        let foot = fp::px(tokens::device::HANDSET.height);
        assert_eq!(scroll_depth(foot / 2), 0.0);
        assert!(scroll_depth(foot - 2) > 0.9);
        assert!(scroll_depth(foot - fp::px(24.0)) > 0.45 && scroll_depth(foot - fp::px(24.0)) < 0.55);
        assert!(scroll_depth(0) < -0.99);
        let mut m = Motion::at(0.0);
        m.to(SCROLL_MOST, 0.0);
        let mut last = 0.0;
        for k in 0..30 {
            m.step(1.0 / 60.0, &tokens::spring::MOVE, 1.0);
            assert!(m.value >= last && m.value <= SCROLL_MOST);
            if k == 0 {
                assert!(m.value < SCROLL_MOST * 0.2, "it comes in, not at once: {}", m.value);
            }
            last = m.value;
        }
        assert!(last > SCROLL_MOST * 0.95);
    }
}
