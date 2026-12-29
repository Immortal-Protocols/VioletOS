//! The phone is switched off, or starts again (28 December 2026, the owner: "on the right side I want to add a power off sign. Exactly like apple").
//!
//! The sign in the control center's upper right corner is held, not tapped: it grows under the finger, and then the black goes on down over all of the glass, as it does for Violet, what stood in it goes, and this stands in it. One thing is
//! pulled from its bed's left end to its right one, by the law of every slider of the phone (faceplate/slider.rs): it goes with the finger, one to one, gets longer and slimmer past its end, and let go before that it goes back as if pushed.
//! What it leaves behind it is white, and the word goes as it comes. Only pulled to its end, and let go of there, it does what it says.
//!
//! At the foot, where a thumb is, two keys: the cross, and Restart, which starts nothing: it makes of the same slider the one that starts the phone again ("Slide to restart"), and is Power off meanwhile. So neither happens by a touch.
//!
//! Who does nothing for half a minute has the phone back. The system does it (`power off`, `power reboot`: runtime/open/power.rs, which writes down what is not yet, and says who may); if it is still there some seconds later, so is this.
use crate::{
    draw::{Hit, Tones, BLACK, T17, WHITE},
    signs,
};
use violet::{
    faceplate::{
        branch::{Liquid, Part},
        dark, glint,
        slider::{Slider, OFF},
        spring::{spring, Motion},
        tokens::Spring,
        touch::Touch,
        Typography, SCALE,
    },
    Canvas, Color, Rect,
};

/// The bed: its left, its top and how wide it is (as wide as what stands in the control center); so far down that a hand that comes from the sign has it before it.
const BED: (f32, f32, f32) = (26.0, 118.0, 308.0);
/// The keys at the foot: their top, how high they are, and what is between them.
const KEYS: (f32, f32, f32) = (680.0, 52.0, 8.0);
const SIGN: f32 = 28.0;
/// It gets its light once there is black under all of it, and loses it before that goes; and one word goes for the other.
const COMES: Spring = spring(0.42, 1.0);
const GOES: Spring = spring(0.20, 1.0);
const TURNS: Spring = spring(0.44, 1.0);
/// So near to its end it is there.
const AT_END: f32 = 0.985;
/// What it does is done once all of it has gone, and if the phone is still there after so long, it comes back (s).
const DOES: f64 = 0.36;
const STILL_HERE: f64 = 9.0;
/// Nobody wants it.
const LEFT_ALONE: f64 = 30.0;
/// So often a picture for the light in its word (s).
const BEAT: f64 = 0.033;

pub struct Power {
    slider: Slider,
    there: Motion,
    /// 0: off, 1: again; and how far it is from the one to the other.
    again: bool,
    turn: Motion,
    on: Option<f32>,
    /// When it was last touched; since when it does what it says, and that it was told.
    since: f64,
    does: Option<(f64, bool)>,
    leaves: bool,
    /// Its word came up then.
    said: f64,
}

impl Power {
    pub fn new(now: f64) -> Power {
        Power { slider: Slider::new(OFF, BED.2, 0, 0.0), there: Motion::at(0.0), again: false, turn: Motion::at(0.0), on: None, since: now, does: None, leaves: false, said: now }
    }
    /// All of the glass is black.
    pub fn covered(&mut self, still: bool) {
        if !self.leaves && self.does.is_none() && self.there.target == 0.0 {
            if still { self.there.set(1.0) } else { self.there.aim(1.0) }
        }
    }
    /// It is not wanted.
    pub fn leaves(&mut self) {
        (self.leaves, self.on) = (true, None);
        self.there.aim(0.0);
    }
    pub fn over(&self) -> bool {
        self.leaves && !self.there.moving()
    }
    pub fn moving(&self) -> bool {
        self.there.moving() || self.turn.moving() || self.slider.moving()
    }
    pub fn due(&self) -> f64 {
        self.said.max(self.since) + BEAT
    }
    fn keys(&self, f: &Typography) -> [(f32, f32); 2] {
        // (as wide as the longer of its two words, so that it does not change under the finger)
        let wide = ["Restart", "Power off"].map(|w| crate::draw::cap_width(f, w, KEYS.1)).into_iter().fold(0.0, f32::max);
        let left = ((360.0 - wide - KEYS.2 - KEYS.1) / 2.0).round();
        [(left, wide), (left + wide + KEYS.2, KEYS.1)]
    }

    /// A finger. What of it is a key.
    pub fn down(&mut self, f: &Typography, x: f32, y: f32, now: f64) -> Option<Hit> {
        self.since = now;
        if self.leaves || self.does.is_some() || self.there.value < 0.5 {
            return None;
        }
        // (the thing itself, wherever it is by now, and a little round it)
        let at = BED.0 + self.slider.reaches().max(0.0) + OFF.h / 2.0;
        if (y - BED.1 - OFF.h / 2.0).abs() < OFF.h / 2.0 + 10.0 && (x - at).abs() < OFF.h / 2.0 + 12.0 {
            self.on = Some(x);
            self.slider.down(x - BED.0);
            return None;
        }
        self.key_at(f, x, y)
    }
    /// The key there, if there is one.
    pub fn key_at(&self, f: &Typography, x: f32, y: f32) -> Option<Hit> {
        self.keys(f).iter().position(|(left, w)| (left - 5.0..=left + w + 5.0).contains(&x) && (KEYS.0 - 8.0..=KEYS.0 + KEYS.1 + 8.0).contains(&y)).map(Hit::Off)
    }
    /// What is felt of it.
    pub fn moved(&mut self, x: f32, now: f64) -> Option<&'static str> {
        self.since = now;
        self.on?;
        self.slider.pull(x - BED.0)
    }
    /// Lifted (or `lost`: taken away by something else, which ends nothing). True: it was pulled to its end, and does what it says from now on.
    pub fn up(&mut self, now: f64, lost: bool) -> bool {
        self.since = now;
        if self.on.take().is_none() {
            return false;
        }
        let ends = !lost && self.slider.level() >= AT_END;
        self.slider.up(0.0);
        if ends {
            self.does = Some((now, false));
            self.there.aim(0.0);
        } else {
            self.slider.set(0.0);
        }
        ends
    }
    /// Restart, or off again.
    pub fn turns(&mut self, still: bool) {
        self.again = !self.again;
        let to = if self.again { 1.0 } else { 0.0 };
        if still { self.turn.set(to) } else { self.turn.aim(to) }
    }

    /// What the system is to do now, once; and whether nobody wants it any more.
    pub fn step(&mut self, dt: f32, now: f64, still: bool) -> (Option<&'static str>, bool) {
        self.there.step(dt, if self.there.target > 0.0 { &COMES } else { &GOES }, 0.003);
        self.turn.step(dt, &TURNS, 0.003);
        self.slider.step(dt, still);
        if still && self.there.moving() {
            let to = self.there.target;
            self.there.set(to);
        }
        let line = match &mut self.does {
            Some((since, told)) if !*told && now - *since >= DOES => {
                *told = true;
                Some(if self.again { "power reboot" } else { "power off" })
            }
            _ => None,
        };
        if self.does.is_some_and(|(since, _)| now - since > STILL_HERE) {
            // (it was refused: the phone is there, and so is this)
            (self.does, self.since) = (None, now);
            self.slider.put(0.0);
        }
        (line, !self.leaves && self.does.is_none() && self.on.is_none() && now - self.since > LEFT_ALONE)
    }
}

/// Its picture: the rows of the bed, and those of the keys.
pub struct Page {
    bed: (Canvas, i32),
    keys: (Canvas, i32),
    much: u32,
    drawn: bool,
}
/// (a little more than what is seen, for what gives)
const ROUND: f32 = 6.0;
impl Page {
    pub fn new() -> Page {
        let of = |top: f32, h: f32| (Canvas::new(720, ((h + 2.0 * ROUND) * SCALE) as usize), ((top - ROUND) * SCALE) as i32);
        Page { bed: of(BED.1, OFF.h), keys: of(KEYS.0, KEYS.1), much: 0, drawn: false }
    }
    /// Draw it as it is now; what of the glass is another by that.
    pub fn draw(&mut self, f: &Typography, t: &Tones, p: &Power, touch: &Touch<Hit>, now: f64) -> [Rect; 2] {
        // (as a rule only the light in its word moves)
        let keys = p.there.moving() || p.turn.moving() || touch.alive().next().is_some() || !std::mem::replace(&mut self.drawn, true);
        self.much = (256.0 * p.there.value.clamp(0.0, 1.0)).round() as u32;
        let turn = p.turn.value.clamp(0.0, 1.0);
        // (one word is gone before the other is there)
        let [off, again] = [(1.0 - 2.0 * turn).max(0.0), (2.0 * turn - 1.0).max(0.0)].map(|v| v * (2.0 - v));
        {
            let (cv, top) = (&mut self.bed.0, self.bed.1 as f32 / SCALE);
            cv.fill(cv.bounds(), BLACK);
            let [l, r] = p.slider.stretch();
            // (longer it is slimmer: there is never more of it)
            let (w, end) = (BED.2 + l + r, p.slider.reaches().clamp(0.0, BED.2 - OFF.h));
            let (x, h, mid) = (BED.0 - l, OFF.h * BED.2 / w, BED.1 + OFF.h / 2.0 - top);
            let pill = |cv: &mut Canvas, w: f32, ink: Color| Liquid::new(Part::pill_bent(x + w / 2.0, mid, w, h, h / 2.0, 2.0), 1.0).draw(cv, ink, 0, 0);
            pill(cv, w, dark::KEY);
            // (the word is in the middle of what is free, and goes as the white comes: by the time that is at it there is nothing of it)
            let far = end / (BED.2 - OFF.h);
            let seen = (1.0 - 1.7 * far).max(0.0).powi(2);
            for (word, there) in [("Slide to power off", off * seen), ("Slide to restart", again * seen)] {
                if there > 0.01 {
                    let left = BED.0 + OFF.h + (BED.2 - OFF.h - 14.0 - f.width(T17, word)) / 2.0;
                    glint::draw(cv, f, T17, word, violet::faceplate::snap(left), mid - 11.0, violet::mix(dark::KEY, dark::SECOND, there), violet::mix(dark::KEY, WHITE, there), now - p.said);
                }
            }
            // (and it is one white thing from its place to where it is now)
            let white = (OFF.h + end) * w / BED.2;
            pill(cv, white.max(h), WHITE);
            let at = x + white - h / 2.0;
            for (sign, there) in [("power", off), ("again", again)] {
                if there > 0.01 {
                    signs::draw(cv, sign, at - SIGN / 2.0, mid - SIGN / 2.0, SIGN, 2.1, violet::mix(WHITE, BLACK, there), 0.0);
                }
            }
        }
        if !keys {
            return [self.on()[0], Rect::new(0, 0, 0, 0)];
        }
        let (cv, top) = (&mut self.keys.0, self.keys.1 as f32 / SCALE);
        cv.fill(cv.bounds(), BLACK);
        let [(rx, rw), (cx, cw)] = p.keys(f);
        let y = KEYS.0 - top;
        // (its word goes over as the slider's does)
        let k = touch.of(&Hit::Off(0));
        let (x, ky, w, h) = k.rect(rx, y, rw, KEYS.1);
        cv.round_rect(violet::faceplate::bounds(x, ky, w, h), h / 2.0 * SCALE, violet::mix(t.key, t.key_down, k.tone));
        let ground = violet::mix(t.key, t.key_down, k.tone);
        for (word, there) in [("Restart", off), ("Power off", again)] {
            if there > 0.01 {
                f.label_mid(cv, crate::draw::T14, word, x, x + w, violet::faceplate::snap(ky + h / 2.0 - 10.0), violet::mix(ground, WHITE, there));
            }
        }
        let k = touch.of(&Hit::Off(1));
        let (mx, my, r) = k.circle(cx + cw / 2.0, y + KEYS.1 / 2.0, KEYS.1 / 2.0);
        cv.circle(mx * SCALE, my * SCALE, r * SCALE, violet::mix(t.key, t.key_down, k.tone));
        let side = 24.0 * k.scale(KEYS.1, KEYS.1);
        signs::draw(cv, "cross", mx - side / 2.0, my - side / 2.0, side, 1.9, WHITE, 0.0);
        self.on()
    }
    /// It was drawn once.
    pub fn is(&self) -> bool {
        self.drawn
    }
    /// Where it is on the glass (device pixels).
    pub fn on(&self) -> [Rect; 2] {
        [&self.bed, &self.keys].map(|(cv, top)| Rect::new(0, *top, 720, *top + cv.h as i32))
    }
    /// It lies on the black, where all of a pixel is that.
    pub fn lay(&self, out: &mut [Color], r: Rect) {
        if self.much == 0 {
            return;
        }
        for (cv, top) in [&self.bed, &self.keys] {
            for y in r.y0.max(*top)..r.y1.min(*top + cv.h as i32) {
                let from = &cv.px[(y - top) as usize * 720..][..720];
                let to = &mut out[y as usize * 720..][..720];
                for (d, &s) in to.iter_mut().zip(from).take(r.x1 as usize).skip(r.x0 as usize).filter(|(d, s)| **s != BLACK && **d >> 24 == 255) {
                    *d = if self.much == 256 { s } else { violet::canvas::mix_w(BLACK, s, self.much) };
                }
            }
        }
    }
}
