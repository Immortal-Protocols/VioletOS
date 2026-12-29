//! The bar at the foot of the talking page (version 13 of the canvas, 367: `bar13` in v13/control.js, whose numbers these are): the
//! microphone, the ring's dots in a line, and one white key. The white key ends the talk; while Violet thinks, speaks or works it stops
//! her instead: its sign goes and the other one comes on the spot (lines.rs), and the key itself stays as it is.
//!
//! **It is the field one writes in, grown another shape** (`foot`). There is one box at the foot of the glass, and it is the one, or the other, or on its way between them: its edges and
//! its white key go from where they are to where they will be, on the movement everything opens and closes on. What stood in it goes first, and then what stands in it from then on comes
//! where it will be. (They were two boxes at one place, each drawn paler by as much as the other was there. But something paler is drawn in a colour of its own, not as glass: the field
//! that left was a black box over the bar, which was cut off under it for 26 frames and then there at once. 27 December, the owner: "the bottom button there is glitching, it's cut off for
//! first seconds".)
use super::menus::{between, blend, part, shaped};
use super::pen::FLOOR;
use super::*;
use fp::ring::Mode;
use std::f32::consts::TAU;

/// Where it is, round at its ends; and the two round keys in it, one at each end.
const BAR: Box4 = (24., 682., 312., 72.);
const SIDE: f32 = 56.;
const IN: f32 = (BAR.3 - SIDE) / 2.;
pub const TOP: f32 = BAR.1;

/// What the white key says: the talk ends, or she stops.
pub const ENDS: &str = "x";
pub const STOPS: &str = "stop";
/// How large either of them is, and how thick its lines are.
pub fn look(sign: &str) -> (f32, f32) {
    if sign == ENDS { (24., 1.8) } else { (26., 1.95) }
}
/// So long (seconds) the cross is there before a finger ends the talk with it: one that was on its way to Stop, or taps it twice, does not.
pub const STANDS: f32 = 0.5;

/// The dots: how many, and where the first and the last one stand; one at rest: its radius, and how much of its white is there.
const MANY: usize = 26;
const FROM: f32 = 102.;
const TO: f32 = 258.;
const REST: (f32, f32) = (1.35, 0.34);
/// What a voice does: it lifts a dot so far at most, each up and down once in so long (seconds), and makes it so much larger; and so many
/// steps of so long it is on its way from the middle to the ends.
const LIFTS: f32 = 13.;
const SWAYS: f64 = std::f64::consts::TAU / 5.;
const SWELLS: f32 = 1.1;
const STEPS: usize = 12;
const STEP: f32 = 0.034;
/// A thought is once along the line in so long (seconds), and so narrow.
const THOUGHT: (f64, f32) = (5. / 3., 10.5);
/// The dots follow a voice as the ring does, up and down, and as fast a thought comes and goes (1 / s: ring.rs).
const FOLLOWS: (f32, f32) = (14., 4.5);
const BLENDS: f32 = 5.;

/// A voice as it is seen: it comes from the middle and is on its way outwards.
#[derive(Clone, Copy, Default)]
pub struct Voice {
    /// The loudest since it last fell back, and what is seen of it.
    loud: f32,
    heard: f32,
    /// The same as it was one step ago, two, …, and how long ago the last step was.
    past: [f32; STEPS + 2],
    since: f32,
}
impl Voice {
    /// `dt` seconds further. True while there is something of one.
    pub fn step(&mut self, level: f32, dt: f32) -> bool {
        // (the hiss of a quiet room is none)
        self.loud = self.loud.max(if level < 0.02 { 0. } else { level });
        let follows = if self.loud > self.heard { FOLLOWS.0 } else { FOLLOWS.1 };
        nears(&mut self.heard, self.loud, follows, dt);
        nears(&mut self.loud, 0., BLENDS, dt);
        self.since += dt.min(1.);
        while self.since >= STEP {
            self.past.rotate_right(1);
            self.past[0] = self.heard;
            self.since -= STEP;
        }
        let there = self.heard > 0.004 || self.past.iter().any(|p| *p > 0.004);
        if !there {
            *self = Voice::default();
        }
        there
    }
    /// How loud it is so far out from the middle (0 to 1): as loud as it was when it set out for there.
    pub fn at(&self, out: f32) -> f32 {
        let (ago, since) = (out * STEPS as f32, self.since / STEP);
        let between = |a: f32, b: f32, k: f32| a + (b - a) * k;
        if ago < since {
            return between(self.heard, self.past[0], ago / since);
        }
        let i = (ago - since) as usize;
        between(self.past[i], self.past[i + 1], (ago - since).fract())
    }
}
/// `v` goes on to `to`, `by` of the way that is left in a second.
fn nears(v: &mut f32, to: f32, by: f32, dt: f32) {
    *v += (to - *v) * (1. - (-dt * by).exp());
}

/// The dots between the keys: the ring, opened. At rest they are a pale even line; a voice lifts them from the middle outwards, as loud as
/// it is, and a thought runs along them.
#[derive(Clone, Copy, Default)]
pub struct Dots {
    voice: Voice,
    thinks: f32,
}
impl Dots {
    /// `dt` seconds further. True while they are not the line they are at rest.
    pub fn step(&mut self, (mode, level): (Mode, f32), dt: f32) -> bool {
        nears(&mut self.thinks, f32::from(u8::from(mode == Mode::Think)), BLENDS, dt);
        if self.thinks < 0.004 && mode != Mode::Think {
            self.thinks = 0.;
        }
        self.voice.step(level, dt) | (self.thinks > 0.)
    }
    /// Where the dot `i` stands, how large it is (its radius) and how much of its white is there, `t` seconds on the pages' clock.
    fn dot(&self, i: usize, t: f64) -> (f32, f32, f32, f32) {
        let turn = |period: f64| (t / period).fract() as f32;
        let along = i as f32 / (MANY - 1) as f32;
        let out = (2. * along - 1.).abs();
        let voice = self.voice.at(out);
        // (where a thought leaves the line at one end it comes in at the other: they are one place of the ring)
        let far = (along - turn(THOUGHT.0) + 0.5).rem_euclid(1.) - 0.5;
        let thought = self.thinks * (-(far * THOUGHT.1).powi(2)).exp();
        let sways = (i as f32 * 1.9 + turn(SWAYS) * TAU).sin();
        (
            FROM + (TO - FROM) * along,
            BAR.1 + BAR.3 / 2. + sways * voice * LIFTS * (1. - 0.55 * out),
            REST.0 + SWELLS * (voice + thought),
            REST.1 + (1. - REST.1) * voice.max(thought) * (1. - 0.3 * out),
        )
    }
    /// The line of them at `middle`.
    fn draw(&self, p: &mut Pen, middle: f32) {
        let (t, down) = (seconds(p.now), middle - BAR.1 - BAR.3 / 2.);
        for (x, y, r, light) in (0..MANY).map(|i| self.dot(i, t)) {
            p.blob((x - r, y + down - r, 2. * r, 2. * r), r, violet::mix(BOX, WHITE, light) | 0xff00_0000);
        }
    }
}

/// Up to this share of the way the chat is seen, and from there on the page one talks on.
const HALF: f32 = 0.45;
/// How much there is of the chat and how much of the page one talks on, `k` of the way from the one to the other: never something of both, as from page to page (562 of the canvas).
pub fn shares(k: f32) -> (f32, f32) {
    (1. - part(k, 0., HALF), part(k, HALF, 1.))
}

/// The foot of the glass that the box stands on: `floor` as long as it is the field, which goes with the keyboard; from there to the bar's own place, or back to where the field will
/// be, it goes by itself. (With the keyboard, whose way is longer, it would lie over the keys.)
fn stands_on(p: &Pen, a: &Agent, floor: f32) -> f32 {
    let (mut at, way) = (p.view.foot_at.get(), p.view.voice.get());
    let to = if way.opens() { BAR.1 + BAR.3 } else { compose::floor(f32::from(u8::from(a.composer.typing))) };
    if !way.moving() {
        at.set(if way.value() > 0. { to } else { floor });
    } else if at.target != to {
        at.to(to, way.opens(), 0., p.now);
    }
    let y = at.advance(p.now);
    p.view.foot_at.set(at);
    y
}

/// The box at the foot: what one writes in, its foot at `floor` (0), or the bar one talks with (1), or `k` of the way from the one to the other.
pub fn foot(p: &mut Pen, a: &Agent, floor: f32, what: &compose::Field, k: f32) {
    let foot = stands_on(p, a, floor);
    if k <= 0. {
        compose::field(p, a, floor, what);
        return;
    }
    if k >= 1. {
        return draw(p);
    }
    // (where the field would be now. What is written there, or the hint, stays with that; its keys go with the foot of the box, by whole pixels)
    let up = (FLOOR - BAR.1 - BAR.3) * k;
    let field = compose::boxed(p, a, fp::snap(foot + up), what);
    let high = between(field.3, BAR.3, k);
    let at = (between(field.0, BAR.0, k), foot - high, between(field.2, BAR.2, k), high);
    let (chat, talks) = shares(k);
    let (left, right, top) = (BAR.0 + IN, BAR.0 + BAR.2 - IN - SIDE, foot - BAR.3 + IN);
    let says = compose::go_says(p, a, what);
    // (one that comes back to the field finds its sign there, and not the one from before on its way out)
    p.view.field.borrow_mut().go = lines::Turning::of(says, compose::SIGN);
    shaped(p, at, between(compose::CORNER, BAR.3 / 2., k), between(violet::corner::CURVE, 2., k), BOX, |p| {
        p.faded(chat, |p| {
            p.hit(Hit::Field, at.0, at.1, at.2, at.3);
            p.view.keys_up.set(fp::snap(up));
            compose::inside(p, a, field.1 + field.3, what);
            p.view.keys_up.set(0.);
        });
        p.faded(talks, |p| {
            mic_key(p, left, top);
            p.hit(Hit::Mute, at.0, at.1, BAR.3, BAR.3);
            p.view.dots.get().draw(p, top + SIDE / 2.);
        });
        white_on_its_way(p, blend(compose::go_at(foot), (right, top, SIDE, SIDE), k), says, k);
    });
}

/// The white key is one, in the field and in the bar: it goes from the one place to the other, and only the sign in it is another one then.
fn white_on_its_way(p: &mut Pen, (x, y, w, h): Box4, says: &'static str, k: f32) {
    let go = p.feels(&Hit::Go, (x, y, w, h));
    let how = if go.rests() { p.feels(&Hit::Stop, (x, y, w, h)) } else { go };
    let at = how.rect(x, y, w, h);
    p.blob(at, at.3 / 2., lit(WHITE, how.tone));
    let white = p.view.white.get();
    lines::draw_between(p, (says, compose::SIGN), &white, part(k, 0.08, 0.85), at, how.scale(w, h), BLACK);
    let is = white.is();
    p.hit(if k < 0.5 { Hit::Go } else if is == ENDS { Hit::End } else { Hit::Stop }, x - 6., y - 6., w + 12., h + 12.);
}

/// All of it, as it stands.
fn draw(p: &mut Pen) {
    let (x, y, w, h) = BAR;
    let (left, right, top) = (x + IN, x + w - IN - SIDE, y + IN);
    p.blob(BAR, h / 2., BOX);
    // (while the dots move, only they are worked out)
    if !p.away(x, y, h, h) {
        mic_key(p, left, top);
        p.hit(Hit::Mute, x, y, h, h);
    }
    let v = p.view;
    v.dots.get().draw(p, y + h / 2.);
    if v.stirs.get() & DOTS != 0 {
        p.lives(FROM - 4., top + 8., TO - FROM + 8., SIDE - 16., 0);
    }
    if !p.away(x + w - h, y, h, h) {
        let does = white_key(p, right, top);
        p.hit(does, x + w - h, y, h, h);
    }
    if v.stirs.get() & FOOT != 0 {
        p.lives(left, top, SIDE, SIDE, 0);
        p.lives(right, top, SIDE, SIDE, 0);
    }
}

fn mic_key(p: &mut Pen, x: f32, y: f32) {
    let how = p.feels(&Hit::Mute, (x, y, SIDE, SIDE));
    let (at, fill) = (how.rect(x, y, SIDE, SIDE), lit(KEY, how.tone));
    p.blob(at, at.3 / 2., fill);
    microphone(p, at, 25. * how.scale(SIDE, SIDE), fill, p.view.mic_off.get());
}

/// The white key, and what it does.
fn white_key(p: &mut Pen, x: f32, y: f32) -> Hit {
    let how = p.feels(&Hit::Stop, (x, y, SIDE, SIDE));
    let at = how.rect(x, y, SIDE, SIDE);
    p.blob(at, at.3 / 2., lit(WHITE, how.tone));
    let sign = p.view.white.get();
    lines::draw(p, &sign, at, how.scale(SIDE, SIDE), BLACK);
    if sign.is() == ENDS && sign.stood(p.now) >= STANDS { Hit::End } else { Hit::Stop }
}

/// The microphone, `side` across in the middle of `at`: off, a stroke goes through it, `off` of its way.
fn microphone(p: &mut Pen, at: Box4, side: f32, ground: u32, off: f32) {
    p.sign_in("mic", at, side, side / 24. * 1.8, INK);
    if off > 0. {
        let (s, k) = (fp::SCALE, side / 24.);
        let (x, y) = (at.0 + (at.2 - side) / 2., at.1 + p.down + (at.3 - side) / 2.);
        let (from, to) = ((4.7, 4.3), (4.7 + 14.8 * off, 4.3 + 14.8 * off));
        // (the sign has a gap where the stroke passes)
        for (w, c) in [(3., p.ink(ground)), (1.8, p.ink(INK))] {
            p.cv.line((x + from.0 * k) * s, (y + from.1 * k) * s, (x + to.0 * k) * s, (y + to.1 * k) * s, w * k * s, c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of 16 ms with a voice this loud, or a thought; every dot as it stands then, on the clock of those frames.
    struct Line(Dots, f64);
    impl Line {
        fn go(&mut self, ms: u64, mode: Mode, level: f32) -> bool {
            let mut moves = false;
            for _ in 0..ms / 16 {
                self.1 += 0.016;
                moves = self.0.step((mode, level), 0.016);
            }
            moves
        }
        fn dots(&self) -> Vec<(f32, f32, f32, f32)> {
            (0..MANY).map(|i| self.0.dot(i, self.1)).collect()
        }
        fn rests(&self) -> bool {
            self.dots().iter().all(|d| (d.1, d.2, d.3) == (718., REST.0, REST.1))
        }
    }

    #[test]
    fn a_voice_goes_from_the_middle_to_the_ends_and_leaves_an_even_line() {
        let mut l = Line(Dots::default(), 100.);
        assert!(!l.go(160, Mode::Listen, 0.) && l.rests(), "nobody says anything");
        // (an even line: the same way from each to the next, and as far from one key as from the other)
        let x: Vec<f32> = l.dots().iter().map(|d| d.0).collect();
        assert!(x.windows(2).all(|w| (w[1] - w[0] - x[1] + x[0]).abs() < 0.01) && (x[0] + x[MANY - 1] - 360.).abs() < 0.01);
        // (dot 7 is not half way out)
        for (ms, there) in [(96, false), (144, true)] {
            assert!(l.go(ms, Mode::Listen, 0.9));
            let size: Vec<f32> = l.dots().iter().map(|d| d.2).collect();
            assert!(size[13] > REST.0 + 0.5 && (size[7] > REST.0) == there && size[0] == REST.0 && size[MANY - 1] == REST.0, "{size:?}");
            assert!((0..13).all(|i| (size[i] - size[MANY - 1 - i]).abs() < 1e-3 && size[i] <= size[i + 1]), "to both sides alike: {size:?}");
        }
        l.go(1_600, Mode::Listen, 0.9);
        assert!(l.dots().iter().all(|d| d.2 > REST.0 + 0.8 && (d.1 - 718.).abs() < LIFTS), "then it is in all of them");
        assert!(l.dots().iter().any(|d| d.1 < 710.) && l.dots().iter().any(|d| d.1 > 726.));
        assert!(!l.go(2_600, Mode::Listen, 0.) && l.rests(), "and at the end nothing moves");
    }

    #[test]
    fn a_thought_runs_along_the_line_and_no_dot_jumps() {
        let mut l = Line(Dots::default(), 40.);
        let brightest = |l: &Line| l.dots().iter().enumerate().max_by(|a, b| a.1.3.total_cmp(&b.1.3)).unwrap().0;
        let mut was = l.dots();
        let mut far = [0.0f32; 3];
        // (a voice as a microphone has it, up and down from one word to the next; she thinks; she speaks)
        for (n, mode) in [Mode::Listen, Mode::Think, Mode::Speak].iter().flat_map(|m| (0..150).map(move |n| (n, *m))) {
            let level = if mode == Mode::Think || n / 5 % 3 == 0 { 0. } else { 0.95 };
            l.go(16, mode, level);
            let is = l.dots();
            for (a, b) in was.iter().zip(&is) {
                far = [far[0].max((a.1 - b.1).abs()), far[1].max((a.2 - b.2).abs()), far[2].max((a.3 - b.3).abs())];
            }
            was = is;
            if mode == Mode::Think && n > 120 {
                assert!(l.dots().iter().all(|d| (d.1 - 718.).abs() < 0.1), "a thought lifts none");
            }
        }
        assert!(far[0] < 4. && far[1] < 0.35 && far[2] < 0.25, "from one frame to the next: {far:?}");
        l.go(1_600, Mode::Think, 0.);
        let (a, _) = (brightest(&l), l.go(160, Mode::Think, 0.));
        let (b, _) = (brightest(&l), l.go(160, Mode::Think, 0.));
        let c = brightest(&l);
        let on = |a: usize, b: usize| (b + MANY - a) % MANY;
        assert!((1..5).contains(&on(a, b)) && (1..5).contains(&on(b, c)), "to the right: {a} {b} {c}");
    }
}
