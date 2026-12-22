//! Compact system volume control. Time is monotonic nanoseconds. The only input to
//! the meter is a level confirmed by Audio. A spring can move ink past an end,
//! but cannot send an out-of-range level to the speaker.
extern crate alloc;
use alloc::vec::Vec;
use crate::protocol::{volume_repeat_ms, VOLUME_DELAY_MS, VOLUME_MAX};
use super::app_motion::{math, spring_at, tokens};
use tokens::spring::{PRESS, SNAP};

// The generated Studio constants also refer to the app library's spring
// constructor. Supply its no_std equivalent here, without std::time::Instant.
mod spring {
    use super::tokens::Spring;
    pub const fn spring(response: f32, damping_ratio: f32) -> Spring {
        Spring { response, damping_ratio, stiffness: 0., damping: 0. }
    }
}
#[path = "../../apps/lib/violet/src/faceplate/interactions.rs"]
mod interactions;
use interactions::studio_slider as studio;
use spring::spring as preset;

const MS: u64 = 1_000_000;
const MAX: f32 = VOLUME_MAX as f32;
const DWELL: u64 = 1450 * MS;
const PULL: f32 = 34.;
const THIN: f32 = 4.5;
const LOADING: tokens::Spring = preset(0.40, 0.87);
const RELEASE: tokens::Spring = preset(0.36, 0.70);
const HIDE: tokens::Spring = preset(0.25, 0.93);
const DETACH: tokens::Spring = preset(0.277, 0.765);
const RETURN: tokens::Spring = preset(0.220, 0.905);
const STEPS: usize = VOLUME_MAX as usize;
const STAGGER: u64 = 20_500_000; // 20.5 ms between droplets on the first reveal
const FOLLOW: tokens::Spring = preset(0.192, 0.84);
// Estimated centres of the two Moto G Play 2024 keys, in 720 × 1600
// display pixels. Their midpoint is about 257 px above the power key.
const UP_KEY: f32 = 282.;
const DOWN_KEY: f32 = 394.;
const MID: f32 = (UP_KEY + DOWN_KEY) * 0.5;
const BAR_HEIGHT: f32 = 246.;
const INSET: f32 = 17.;
const BAR_WIDTH: f32 = 14.;
const RADIUS: f32 = 6.28;
const WIDTH: u32 = 720;
const ROOM: u32 = 173;
pub const METER: [u32; 4] = [WIDTH - 52, MID as u32 - ROOM, WIDTH, MID as u32 + ROOM];

// The side Agent's upper shoulder can reach row 438. Fit the rail
// around the same hardware midpoint, including both elastic end stops.
#[derive(Default, Clone, Copy, PartialEq)]
struct Rail {
    compact: bool,
}
impl Rail {
    fn scale(self) -> f32 { if self.compact { 0.64 } else { 1. } }
    fn height(self) -> f32 { BAR_HEIGHT * self.scale() }
    fn bottom(self) -> f32 { MID + self.height() * 0.5 }
    fn room(self) -> f32 { if self.compact { 92. } else { ROOM as f32 } }
    fn stretch(self) -> f32 { if self.compact { 0.24 } else { 1. } }
}

#[derive(Default, Copy, Clone, Debug, PartialEq)]
struct Spring {
    x: f32,
    v: f32,
}
impl Spring {
    // Evaluate the same analytic solution as the system's gestures. The
    // current speed survives re-grabs, key reversals and uneven frame times.
    fn advance(&mut self, target: f32, dt: u64, spring: &tokens::Spring) {
        if self.x == target && self.v == 0. { return; }
        if dt < 500 * MS {
            let (d, v) = spring_at(spring, self.x - target, self.v, dt as f32 * 1e-9);
            if d.abs() > 0.0003 || v.abs() > 0.01 {
                self.x = target + d;
                self.v = v;
                return;
            }
        }
        *self = Spring { x: target, v: 0. };
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Frame {
    rail: Rail,
    reveal: f32,
    drops: [f32; STEPS],
    pull: [f32; 2],
    travel: [f32; 2],
    follow_y: Option<f32>,
    up: f32,
    down: f32,
}
impl Frame {
    pub fn visible(&self) -> bool { self.reveal > 0. || self.up > 0. || self.down > 0. }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Step(i8),
    Set(u32),
}
#[derive(Clone, Copy)]
enum Contact {
    Button(i32),
    Grab(i32, u64),
    Slider,
}

#[derive(Default)]
pub struct Hud {
    level: Option<u32>,
    serial: u32,
    physical: u8,
    virtual_dir: i8,
    repeat: u64,
    watchdog: u64,
    contact: Option<Contact>,
    pressure: f32,
    held_since: u64,
    press_from: u32,
    repeats: u8,
    hide_at: u64,
    pulse_until: [u64; 2],
    last: u64,
    pub next_poll: u64,
    pub next_frame: u64,
    pub reduce: bool,
    pub at_keys: bool,
    position: Spring,
    reveal: Spring,
    drops: [Spring; STEPS],
    shown_at: u64,
    pull: [Spring; 2],
    edges: [Spring; 2],
    travel: [Spring; 2],
    pub frame: Frame,
}

impl Hud {
    // Keep the chosen size through dismissal so the last Agent frames
    // can drain without the meter springing back under the finger.
    pub fn side_agent(&mut self, active: bool) {
        if active || !self.frame.visible() {
            self.frame.rail.compact = active;
        }
    }

    pub fn captured(&self) -> bool { self.contact.is_some() }
    pub fn level(&self) -> Option<u32> { self.level }

    pub fn poll_interval(&self) -> u64 {
        if self.physical != 0 { 6 * MS } else { 16 * MS }
    }
    fn held(&self) -> bool { self.physical != 0 || self.virtual_dir != 0 || self.captured() }
    fn pulse(&mut self, dir: i8, now: u64) {
        self.pulse_until[usize::from(dir < 0)] = now + 92 * MS;
        if !self.frame.visible() { self.next_frame = 0; }
    }
    fn release(&mut self, now: u64) {
        self.virtual_dir = 0;
        self.pressure = 0.;
        self.hide_at = now + DWELL;
    }
    pub fn key(&mut self, dir: i8, action: u32, now: u64) -> Option<Action> {
        match action {
            0 if self.virtual_dir == dir => self.release(now),
            1 | 2 => {
                if action == 1 && self.virtual_dir == dir { return None; }
                self.held_since = now;
                self.press_from = self.level.unwrap_or(0);
                self.repeats = 0;
                self.virtual_dir = if action == 1 { dir } else { 0 };
                self.repeat = now + VOLUME_DELAY_MS as u64 * MS;
                self.watchdog = now + 10_000 * MS;
                self.pulse(dir, now);
                return Some(Action::Step(dir));
            }
            _ => {}
        }
        None
    }
    pub fn repeating(&mut self, now: u64) -> Option<Action> {
        if let Some(Contact::Grab(y, began)) = self.contact {
            if now < began + 170 * MS { return None; }
            self.contact = Some(Contact::Button(y));
            return self.key(if y < MID as i32 { 1 } else { -1 }, 1, began);
        }
        if self.virtual_dir != 0 && !self.captured() && now >= self.watchdog {
            self.release(now);
        }
        if self.virtual_dir == 0 || now < self.repeat { return None; }
        let interval = volume_repeat_ms(self.repeats) as u64 * MS;
        self.repeats = self.repeats.saturating_add(1);
        self.repeat = now + interval - (now - self.repeat).min(4 * MS);
        let dir = self.virtual_dir;
        if self.level == Some(if dir > 0 { VOLUME_MAX } else { 0 }) { return None; }
        Some(Action::Step(dir))
    }

    /// The bezel simulates hardware on QEMU. Once visible, a stationary
    /// press on the bar itself also repeats. A vertical pull takes over
    /// that same contact without another button press.
    pub fn touch(&mut self, x: i32, y: i32, down: bool, emulated: bool, now: u64) -> (bool, Option<Action>) {
        if !down {
            let Some(contact) = self.contact.take() else { return (false, None); };
            self.release(now);
            if let Contact::Grab(y, _) = contact {
                return (true, self.key(if y < MID as i32 { 1 } else { -1 }, 2, now));
            }
            return (true, None);
        }
        let x = (WIDTH as i32 - 1).saturating_sub(x);
        let rail = self.frame.rail;
        let height = rail.height();
        let bottom = rail.bottom();
        let top = bottom - height;
        if self.contact.is_none() && (y as f32 - MID).abs() >= rail.room() {
            return (false, None);
        }
        let near_key = (top as i32 - 16..bottom as i32 + 8).contains(&y);
        let seam = bottom - height * self.level.unwrap_or(0) as f32 / MAX;
        match self.contact {
            // A grab on the fill boundary may become a drag. Wait for
            // intent so picking up a quiet slider never briefly mutes it.
            None if self.frame.reveal > 0.15 && (12..34).contains(&x)
                && (seam - y as f32).abs() <= 20. && (y - MID as i32).abs() > 25 => {
                self.contact = Some(Contact::Grab(y, now));
                return (true, None);
            }
            None if (emulated && (0..20).contains(&x) && near_key)
                || (self.frame.reveal > 0.15 && (0..34).contains(&x)
                    && near_key && (y - MID as i32).abs() > 25) => {
                self.contact = Some(Contact::Button(y));
                return (true, self.key(if y < MID as i32 { 1 } else { -1 }, 1, now));
            }
            None if self.frame.reveal > 0.15 && (0..78).contains(&x)
                && (top as i32 - 24..bottom as i32 + 24).contains(&y) => {}
            None => return (false, None),
            Some(Contact::Button(start) | Contact::Grab(start, _)) if y.abs_diff(start) < 12 => return (true, None),
            _ => {}
        }
        self.virtual_dir = 0;
        self.contact = Some(Contact::Slider);
        let raw = (bottom - y as f32) / height;
        let value = raw.clamp(0., 1.);
        let excess = raw - value;
        let over = excess * height;
        self.pressure = over.signum() * PULL
            * (1. - math::expf(-over.abs() / studio::stretch::REACH));
        let level = (value * MAX + 0.5) as u32;
        (true, (self.level != Some(level)).then_some(Action::Set(level)))
    }
    /// Observe an Audio snapshot or an acknowledged write. The first sample
    /// seeds the meter silently. A physical press still registers at 0 or 15.
    pub fn observe(&mut self, level: u32, tail: [u8; 8], local: Option<Action>, now: u64) -> Option<&'static str> {
        let level = level.min(VOLUME_MAX);
        let serial = u32::from_le_bytes(tail[..4].try_into().unwrap());
        let old = self.level.replace(level);
        let step = self.serial != serial;
        self.serial = serial;
        let held = tail[4] & 3;
        let first = self.physical != held;
        if first {
            if held != 0 { self.press_from = old.unwrap_or(level); }
            self.physical = held;
            self.held_since = now;
            if held == 0 { self.hide_at = now + DWELL; }
            if !self.frame.visible() { self.next_frame = 0; }
        }
        if old.is_none() && local.is_none() && held == 0 {
            return None;
        }
        let changed = old != Some(level);
        if !changed && !step && local.is_none() { return None; }
        let dir = match local {
            Some(Action::Step(d)) => d,
            _ if step => if tail[5] == 1 { 1 } else { -1 },
            _ => 0,
        };
        if step && (first || held == 0) { self.pulse(dir, now); }
        if !self.frame.visible() && now >= self.hide_at {
            self.shown_at = now;
            // Start a fresh press at the previous confirmed step, never
            // at the opposite end or a stale position from the last drag.
            self.position = Spring { x: old.unwrap_or(level) as f32, v: 0. };
        }
        self.hide_at = now + DWELL;
        // Every confirmed step gets a cue, including consecutive repeats.
        // Continued pressure on an end stop changes the shape, never the motor.
        if !changed && step && !first && held != 0 { return None; }
        if dir == 0 && !matches!(local, Some(Action::Set(_))) { return None; }
        Some(if level == 0 || level == VOLUME_MAX { "commit" } else { "tick" })
    }

    pub fn deadline(&self, now: u64) -> Option<u64> {
        if !self.frame.visible() && !self.starting(now) { return None; }
        let mut date = self.next_frame;
        if self.virtual_dir != 0 { date = date.min(self.repeat); }
        if self.physical != 0 { date = date.min(self.next_poll); }
        Some(date)
    }

    pub fn starting(&self, now: u64) -> bool {
        self.held() || now < self.hide_at
    }

    #[cfg(test)]
    pub fn advance(&mut self, now: u64) -> Frame {
        self.advance_panel(now, 16_666_667)
    }

    pub fn advance_panel(&mut self, now: u64, period: u64) -> Frame {
        let dt = now.saturating_sub(self.last);
        self.last = now;
        // Keep a regular frame clock across audio acknowledgements. Never
        // manufacture multiple catch-up frames when a scanout was missed.
        self.next_frame = if self.next_frame != 0 && now >= self.next_frame && now - self.next_frame < period / 2 {
            self.next_frame + period
        } else {
            now + period
        };
        let show = self.held() || now < self.hide_at;
        let target = if show { 1. } else { 0. };
        // A press after an idle display can be many seconds after the last paint.
        // Limit the entrance to time since the first confirmed step, with at
        // least one fresh frame for a press sampled during this exact poll.
        let dt = if show && !self.frame.visible() {
            dt.min(now.saturating_sub(self.shown_at).max(period))
        } else { dt };
        let level = self.level.unwrap_or(0) as usize;
        let sliding = matches!(self.contact, Some(Contact::Slider));
        // The first reveal ripples from the bottom. Repeats already have a
        // cadence from Audio. Don't queue another cascade during a reversal.
        for (i, drop) in self.drops.iter_mut().enumerate() {
            let active = show && i < level;
            if self.reduce {
                *drop = Spring { x: if active { 1. } else { 0. }, v: 0. };
            } else if active {
                let at = self.shown_at + STAGGER * i as u64;
                let elapsed = if sliding { dt } else { dt.min(now.saturating_sub(at)) };
                drop.advance(1., elapsed, &DETACH);
            } else {
                drop.advance(0., dt, &RETURN);
            }
        }
        let buttons = [
            self.physical == 1 || self.virtual_dir > 0 || now < self.pulse_until[0],
            self.physical == 2 || self.virtual_dir < 0 || now < self.pulse_until[1],
        ];
        if self.reduce {
            self.reveal = Spring { x: target, v: 0. };
            self.pull = [Spring::default(); 2];
            self.travel = [Spring::default(); 2];
        } else {
            self.reveal.advance(target, dt, if show { &SNAP } else { &HIDE });
            let long = now.saturating_sub(self.held_since) >= VOLUME_DELAY_MS as u64 * MS;
            // The two caps have independent displacement and velocity. A
            // rebound through zero compresses the same cap, never the other.
            for (end, s) in self.pull.iter_mut().enumerate() {
                let held = if end == 0 { self.physical == 1 || self.virtual_dir > 0 }
                           else { self.physical == 2 || self.virtual_dir < 0 };
                let at_limit = level == if end == 0 { STEPS } else { 0 };
                let goal = if sliding {
                    (if end == 0 { self.pressure } else { -self.pressure }).max(0.)
                } else if held && long && at_limit {
                    PULL
                } else if buttons[end] && at_limit {
                    5.
                } else {
                    0.
                };
                let response = if goal == 0. { &RELEASE }
                    else if sliding || goal < PULL { &PRESS }
                    else { &LOADING };
                s.advance(goal, dt, response);

                // The rim leans into a tap, travels with confirmed repeats,
                // then follows the last stretch. Audio still owns the level.
                let shift = if buttons[end] && self.at_keys {
                    let steps = if held { level.abs_diff(self.press_from as usize) } else { 1 };
                    let repeat = steps.saturating_sub(1).min(10) as f32;
                    14. + 1.6 * repeat + 9. * (s.x / PULL).clamp(0., 1.)
                } else { 0. };
                self.travel[end].advance(shift, dt, &SNAP);
            }
        }
        let tracking = !self.at_keys && !self.reduce;
        if tracking {
            self.position.advance(level as f32, dt, &FOLLOW);
        }
        for (s, active) in self.edges.iter_mut().zip(buttons) {
            let active = active || (tracking && sliding);
            if self.reduce { *s = Spring::default(); }
            else { s.advance(if active { 1. } else { 0. }, dt, if active { &PRESS } else { &SNAP }); }
        }
        let reveal = self.reveal.x.max(0.);
        let rail = self.frame.rail;
        let pull = self.pull.map(|s| s.x.clamp(-5., PULL + 2.));
        self.frame = Frame {
            rail,
            reveal: if reveal < 0.003 { 0. } else { reveal },
            drops: self.drops.map(|d| d.x),
            pull,
            travel: self.travel.map(|s| s.x.clamp(0., 40.)),
            // Follow every step. At a limit the dots stretch farther than
            // the finger pad so its shoulder can round off before the Agent.
            follow_y: if tracking {
                let half = rail.height() * if rail.compact { 0.42 } else { 0.5 };
                let top = MID - half - 0.35 * pull[0] * rail.stretch();
                let bottom = MID + half + 0.35 * pull[1] * rail.stretch();
                let cy = (self.edges[1].x - self.edges[0].x) * 7. * rail.stretch();
                Some(bottom + cy - (bottom - top) * (self.position.x / MAX).clamp(0., 1.))
            } else { None },
            up: self.edges[0].x.max(0.),
            down: self.edges[1].x.max(0.),
        };
        self.frame
    }
}

// Alpha over opaque BGRA. The backing pixels are always freshly copied
// from the app, never last frame's volume control.
#[inline]
fn over(dst: u32, src: u32, coverage: f32) -> u32 {
    let a = (coverage.clamp(0., 1.) * 256. + 0.5) as u32;
    let mix = |mask: u32| ((src & mask) * a + (dst & mask) * (256 - a)) >> 8 & mask;
    0xff000000u32 | mix(0xff00ff) | mix(0xff00)
}

fn bulge(offset: f32, flat: f32) -> f32 {
    let u = (1. - (offset.abs() - flat) / 40.).clamp(0., 1.);
    8.5 * u * u * (3. - 2. * u)
}

// A smooth union of signed distances. The intersection rounds off as
// ink stretches between the glass and a moving bead.
#[inline]
fn join(a: f32, b: f32, radius: f32) -> f32 {
    let overlap = (radius - (a - b).abs()).max(0.);
    a.min(b) - overlap * overlap / (4. * radius)
}

#[inline]
fn distance(x: f32, y: f32) -> f32 {
    math::sqrtf(x * x + y * y)
}

// A narrow outside keyline keeps black drops legible on black content.
// The app never supplies the fill color, even under a moving drop.
#[inline]
fn drop_pixel(bg: u32, coverage: f32, opacity: f32) -> u32 {
    let fill = coverage.clamp(0., 1.);
    if fill == 1. && opacity == 1. { return 0xff000000; }
    let rim = (coverage + 1.).clamp(0., 1.) * 0.62 * opacity;
    over(over(bg, 0xffffff, rim), 0, fill * opacity)
}

impl Frame {
    // Both the droplet necks and the bezel use this contour. Shortening
    // the flat part keeps the original rocker close to the physical key.
    fn rocker(&self, y: f32) -> f32 {
        let scale = self.rail.scale();
        let room = self.rail.room() - (y - MID).abs();
        let t = (room / (16. * scale)).clamp(0., 1.);
        let extent = if let Some(center) = self.follow_y {
            bulge((y - center) / scale, 15.) * (self.up + self.down).min(1.)
        } else {
            let [up, down] = self.travel.map(|d| d * self.rail.stretch());
            let pad = |d: f32| if self.rail.compact { 12. } else { 40. - 0.375 * d };
            (bulge((y - UP_KEY + up) / scale, pad(up)) * self.up)
                .max(bulge((y - DOWN_KEY - down) / scale, pad(down)) * self.down)
        };
        extent * t * t * (3. - 2. * t)
    }

    /// Clip to just the freshly presented columns. No scratch surface or
    /// allocation, and no read outside the damage rectangle.
    pub fn paint(&self, row: &mut [u32], x0: u32, y: u32) {
        let y = y as f32 + 0.5;
        let x1 = x0 + row.len() as u32;
        if self.reveal > 0. && x1 > METER[0] {
            self.paint_meter(row, x0, x1, y);
        }
        // The compressed bezel occludes the meter as it slides into view.
        // This keeps the outer contour continuous even on a fast reversal.
        let extent = self.rocker(y);
        if extent > 0. {
            for x in x0.max(WIDTH - 14)..x1.min(WIDTH) {
                let px = &mut row[(x - x0) as usize];
                *px = over(*px, 0, extent - (WIDTH - 1 - x) as f32);
            }
        }
    }

    fn paint_meter(&self, row: &mut [u32], x0: u32, x1: u32, y: f32) {
        let p = self.reveal;
        let opacity = (p * 1.7).min(1.);
        let nudge = self.up.max(self.down);
        let scale = self.rail.scale();
        let stretch = self.rail.stretch();
        let cy = (self.down - self.up) * 7. * stretch;
        let tension = ((self.pull[0] + self.pull[1]) / PULL).clamp(-0.10, 1.);
        let cap = 0.5 * (BAR_WIDTH - THIN * tension) * scale;
        let half = self.rail.height() * 0.5 - (1. - p) * 48. * scale - cap;
        let top = MID + cy - half - self.pull[0] * stretch;
        let bottom = MID + cy + half + self.pull[1] * stretch;
        let pitch = (bottom - top) / (MAX - 1.);
        let radius = (RADIUS - 1.5 * tension) * scale;
        let inset = INSET + nudge * 9.;
        let guide = INSET + nudge * 8.5 - (1. - p) * 24.;
        // Only visit droplets that can touch this scanline. In the steady
        // state a row crosses at most one. All x values run in from the right.
        if y < top - 10. || y > bottom + 10. { return; }
        let first = ((bottom - y - 10.) / pitch) as usize;
        for i in first..STEPS {
            let center = bottom - pitch * i as f32;
            let dy = y - center;
            if dy > 10. { break; }
            if dy < -10. { continue; }
            let travel = self.drops[i];
            let t = travel.clamp(0., 1.);
            if t < 1. && dy.abs() < 2. {
                for x in x0.max(WIDTH - 30)..x1.min(WIDTH) {
                    let u = (WIDTH - x) as f32 - 0.5;
                    if (u - guide).abs() >= 2. { continue; }
                    let a = (0.5 + 1.32 * opacity - distance(u - guide, dy)).clamp(0., 1.);
                    let px = &mut row[(x - x0) as usize];
                    *px = over(*px, 0, a * 0.27 * opacity * (1. - t));
                }
            }
            if travel <= 0.008 { continue; }
            let edge = self.rocker(center);
            let cx = edge + (inset - edge) * travel;
            // Handle the frequent, detached circle without evaluating any
            // liquid geometry or touching the surrounding app pixels.
            if t >= 0.958 {
                if dy.abs() >= radius + 1.5 { continue; }
                let left = (WIDTH as f32 - cx - radius - 1.5) as u32;
                let right = (WIDTH as f32 - cx + radius + 1.5) as u32;
                for x in x0.max(left)..x1.min(right).min(WIDTH) {
                    let dx = (WIDTH - x) as f32 - 0.5 - cx;
                    let a = 0.5 + radius - distance(dx, dy);
                    let px = &mut row[(x - x0) as usize];
                    *px = drop_pixel(*px, a, opacity);
                }
                continue;
            }
            // The rim rises first. A rounded head then pulls a progressively
            // thinner neck behind it until surface tension snaps it free.
            let stretch = math::sinf(core::f32::consts::PI * t).max(0.);
            let s = (t / 0.71).min(1.);
            let size = radius * (0.26 + 0.74 * s * s * (3. - 2. * s));
            let rx = size * (1. + 0.16 * stretch);
            let ry = size * (1. - 0.085 * stretch);
            let lip = 3.4 * stretch;
            let neck = ((0.86 - t) / 0.4).clamp(0., 1.) * stretch;
            let tail = dy - 2. * stretch;
            for x in x0.max(WIDTH - 38)..x1.min(WIDTH) {
                let u = (WIDTH - x) as f32 - 0.5;
                let head = distance(u - cx, dy * rx / ry) - rx;
                let wall = distance(u - edge + 2.7, tail * (lip + 1.5) / (lip * 1.24 + 1.2)) - lip - 1.5;
                let mut d = join(head, wall, 3.2);
                if neck > 0.04 && u >= edge - 1. && u < cx {
                    let part = ((u - edge) / (cx - edge)).clamp(0., 1.);
                    let k = 2. * part - 1.;
                    let r = neck * (2.35 + 4.7 * k * k);
                    let bridge = ((dy - 2. * stretch * (1. - part)).abs() - r).max(u - cx + 0.45 * rx);
                    d = join(d, bridge, 1.6 * neck);
                }
                let px = &mut row[(x - x0) as usize];
                *px = drop_pixel(*px, 0.5 - d, opacity);
            }
        }
    }
}

const fn pixels(r: [u32; 4]) -> usize {
    ((r[2] - r[0]) * (r[3] - r[1])) as usize
}

/// The narrow strip beneath the volume control. Keep a single copy
/// of the latest scene across flips, including GPU-only apps and Home motion
/// where there may be no app buffer to copy back from on release.
pub struct Layer {
    current: Option<Frame>,
    scene: Vec<u32>,
}

impl Layer {
    pub const fn new() -> Self {
        Self { current: None, scene: Vec::new() }
    }

    pub fn visible(&self) -> bool { self.current.is_some() }

    pub fn changed(&self, next: Frame) -> bool {
        self.current != next.visible().then_some(next)
    }

    /// A fresh scene write replaces only the corresponding saved pixels.
    /// A control animation restores the scene before blending, so repeated
    /// frames never accumulate alpha and the final frame erases the ink.
    pub fn compose(&mut self, screen: &mut [u32], fresh: [u32; 4], change: Option<Frame>,
                   mut written: impl FnMut([u32; 4])) {
        // Allocate once on first use. The strip stays out of the boot
        // package and never grows while a gesture is in progress.
        if self.scene.is_empty() {
            self.scene.resize(pixels(METER), 0);
        }
        let was_visible = self.visible();
        if let Some(frame) = change {
            self.current = frame.visible().then_some(frame);
        }
        if !was_visible && !self.visible() { return; }
        let [x0, y0, x1, y1] = fresh;
        let [l, t, r, b] = METER;
        let (left, top, right, bottom) = (x0.max(l), y0.max(t), x1.min(r), y1.min(b));
        if left >= right || top >= bottom { return; }
        for y in top..bottom {
            let len = (right - left) as usize;
            let at = (y * WIDTH + left) as usize;
            let row = &mut screen[at..at + len];
            let offset = ((y - t) * (r - l) + left - l) as usize;
            let saved = &mut self.scene[offset..offset + len];
            if change.is_some() && was_visible {
                row.copy_from_slice(saved);
            } else {
                saved.copy_from_slice(row);
            }
            if let Some(frame) = &self.current { frame.paint(row, left, y); }
        }
        written([left, top, right, bottom]);
    }
}
