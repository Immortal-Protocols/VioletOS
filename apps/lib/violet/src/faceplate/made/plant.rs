//! What is seen while something is made: her dots for the phone and for what is only fetched (`Dust`), the flower for an app. Whoever uses it does not know which.
use super::*;
use crate::faceplate::flower;

#[derive(Clone)]
pub struct Made(Is);
#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
enum Is {
    Dust(Dust),
    Plant(Plant),
}

/// The flower and its clocks.
#[derive(Clone)]
struct Plant {
    form: Form,
    far: Growing,
    stands: Stands,
    /// Its clock, and when it began to stand as it does.
    t: f32,
    since: f32,
    /// How far the wind is, how strong it is now, and how much of the flower there is.
    wind: f32,
    strong: Motion,
    pale: Motion,
    hangs: Motion,
    /// How long it has been whole.
    whole: f32,
    /// Her ring that stood there: it falls together into the seed.
    from: Option<Box<Dust>>,
    becomes: Option<Thing>,
}

/// (s) Her ring falls together in this; only then something comes up.
const FALLS_IN: f32 = 0.62;
/// It stands whole for so long, one breath of wind in it, and then it is the app itself.
const STANDS_WHOLE: f32 = 1.05;
/// How strong the wind is: while it grows, while it waits, and in that last breath.
const WIND: (f32, f32, f32) = (1., 0.3, 1.8);
/// How much of it is there while it waits.
const WAITING: f32 = 0.5;
const TURNS: Spring = spring(0.6, 1.);
/// It hangs its head: softly, and swings a little.
const HANGS: Spring = spring(1.1, 0.62);
/// Done, it goes the rest of the way at least so fast: of the whole in a second.
const LAST: f32 = 0.36;
/// Slower than this (of the whole in a second) nobody sees that it is drawn less often.
const SLOW: f32 = 0.012;

impl Plant {
    fn new(form: Form, far: Growing) -> Plant {
        Plant { form, far, stands: Stands::Goes, t: 0., since: 0., wind: 0., strong: Motion::at(WIND.0), pale: Motion::at(1.), hangs: Motion::at(0.), whole: 0., from: None, becomes: None }
    }
    fn towards(&mut self) {
        (self.strong.target, self.pale.target, self.hangs.target) = match self.stands {
            Stands::Goes => (WIND.0, 1., 0.),
            Stands::Waits => (WIND.1, WAITING, 0.),
            Stands::Failed => (0., PALE, 1.),
            Stands::Done => (if self.whole > 0. && self.whole < 0.5 { WIND.2 } else { WIND.0 }, 1., 0.),
        };
    }
    fn step(&mut self, share: f32, stands: Stands, dt: f32) {
        if stands != self.stands {
            (self.stands, self.since) = (stands, self.t);
        }
        if dt > 1.5 || !moving() {
            return self.stand(match stands {
                Stands::Done => 1.,
                Stands::Failed => self.far.is(),
                _ => share.max(self.far.is()),
            });
        }
        if self.moves() == Moves::Still && self.t > self.since {
            return;
        }
        let dt = dt.max(0.);
        self.t += dt;
        self.towards();
        self.strong.step(dt, &TURNS, 1e-3);
        self.pale.step(dt, &TURNS, 1e-3);
        self.hangs.step(dt, &HANGS, 1e-3);
        self.wind += dt * self.strong.value.max(0.2).min(1.3);
        if self.from.as_ref().is_some_and(|_| self.t >= FALLS_IN) {
            self.from = None;
        }
        // (it comes up where her ring fell in, a little before the last of it is there)
        if self.t < FALLS_IN * 0.8 && self.from.is_some() {
            return;
        }
        match self.stands {
            Stands::Failed => {}
            // (it stays as far as it is until the work goes on)
            Stands::Waits => self.far = Growing::at(self.far.is()),
            Stands::Done => {
                let was = self.far.is();
                self.far.step(1., dt * 1.6);
                // (the last of a spring takes for ever, and a flower that lacks a hair is not whole)
                let least = (was + LAST * dt).min(1.);
                if self.far.is() < least || self.far.is() > 0.998 {
                    self.far = Growing::at(if self.far.is() > 0.998 { 1. } else { least });
                }
                if self.far.is() >= 1. {
                    self.whole += dt;
                }
            }
            _ => _ = self.far.step(share, dt),
        }
    }
    /// As far as `share`, and nothing of it on its way.
    fn stand(&mut self, share: f32) {
        (self.far, self.from, self.since) = (Growing::at(share), None, self.t - 99.);
        self.towards();
        for m in [&mut self.strong, &mut self.pale, &mut self.hangs] {
            m.set(m.target);
        }
        self.whole = if self.stands == Stands::Done { 99. } else { 0. };
    }
    fn is_it(&self) -> Option<f32> {
        (self.stands == Stands::Done && self.whole >= STANDS_WHOLE).then_some(self.whole - STANDS_WHOLE)
    }
    fn moves(&self) -> Moves {
        let settles = [&self.strong, &self.pale, &self.hangs].iter().any(|m| m.value != m.target);
        match self.stands {
            _ if !moving() => Moves::Still,
            Stands::Failed => if settles || self.t <= self.since { Moves::Flies } else { Moves::Still },
            Stands::Done => {
                let all = STANDS_WHOLE + if self.becomes.is_some() { thing::STANDS + 0.1 } else { 0. };
                if self.whole < all { Moves::Flies } else { Moves::Still }
            }
            _ => if self.from.is_some() || settles || self.far.fast() > SLOW { Moves::Flies } else { Moves::Lives },
        }
    }
    fn draw(&self, cv: &mut Canvas, (cx, cy): (f32, f32), side: f32, ink: Color, there: f32) {
        if let Some(ring) = &self.from {
            ring.falls_in(cv, (cx * SCALE, cy * SCALE), side, flower::foot(side, false), self.t / FALLS_IN, ink, there);
        }
        let is = if self.form == Form::Large { self.becomes.as_ref().zip(self.is_it()) } else { None };
        let left = is.map_or(1., |(_, t)| 1. - smooth(0., thing::COMES, t));
        if let Some((thing, t)) = is {
            thing.draw(cv, What::App, (cx, cy), stands_in(What::App, side), t, ink, there);
        }
        let wind = if moving() { flower::wind(f64::from(self.wind)) * self.strong.value } else { 0. };
        flower::draw(cv, (cx, cy), side, self.form == Form::Small, flower::Seen { far: self.far.is(), wind, hangs: self.hangs.value }, ink, self.pale.value * left * there);
    }
}

impl Made {
    /// It begins in front of somebody.
    pub fn begins(what: What, form: Form, side: f32) -> Made {
        Made(if what == What::App { Is::Plant(Plant::new(form, Growing::begins())) } else { Is::Dust(Dust::begins(what, form, side)) })
    }
    /// The same out of a ring that stands there already.
    pub fn begins_in(ring: &Ring, what: What, side: f32) -> Made {
        let dust = Dust::begins_in(ring, what, side);
        Made(if what == What::App { Is::Plant(Plant { from: moving().then(|| Box::new(dust)), ..Plant::new(Form::Large, Growing::begins()) }) } else { Is::Dust(dust) })
    }
    /// It stands there, as far as `share`.
    pub fn at(what: What, form: Form, side: f32, share: f32) -> Made {
        Made(if what == What::App { Is::Plant(Plant::new(form, Growing::at(share))) } else { Is::Dust(Dust::at(what, form, side, share)) })
    }
    pub fn what(&self) -> What {
        match &self.0 {
            Is::Dust(d) => d.what,
            Is::Plant(_) => What::App,
        }
    }
    pub fn form(&self) -> Form {
        match &self.0 {
            Is::Dust(d) => d.form,
            Is::Plant(p) => p.form,
        }
    }
    pub fn stands(&self) -> Stands {
        match &self.0 {
            Is::Dust(d) => d.stands,
            Is::Plant(p) => p.stands,
        }
    }
    /// How far it is seen to be.
    pub fn far(&self) -> f32 {
        match &self.0 {
            Is::Dust(d) => d.far(),
            Is::Plant(p) => p.far.is(),
        }
    }
    /// The work is done, and all of it is there.
    pub fn whole(&self) -> bool {
        match &self.0 {
            Is::Dust(d) => d.whole(),
            Is::Plant(p) => p.far.is() >= 1.,
        }
    }
    /// What it becomes in the end: told once, as soon as it is known.
    pub fn becomes(&mut self, thing: Thing) {
        match &mut self.0 {
            Is::Dust(d) => d.becomes(thing),
            Is::Plant(p) => p.becomes = Some(thing),
        }
    }
    /// So long ago (s) it began to be the thing itself. None: it has not yet.
    pub fn is_it(&self) -> Option<f32> {
        match &self.0 {
            Is::Dust(d) => d.is_it(),
            Is::Plant(p) => p.is_it(),
        }
    }
    /// `dt` seconds on. `share`: how far the work is by now.
    pub fn step(&mut self, share: f32, stands: Stands, dt: f32) {
        match &mut self.0 {
            Is::Dust(d) => d.step(share, stands, dt),
            Is::Plant(p) => p.step(share, stands, dt),
        }
    }
    /// When it wants to be drawn again.
    pub fn moves(&self) -> Moves {
        match &self.0 {
            Is::Dust(d) => d.moves(),
            Is::Plant(p) => p.moves(),
        }
    }
    /// It, its middle at (cx, cy) and `side` across, in points.
    pub fn draw(&self, cv: &mut Canvas, cx: f32, cy: f32, side: f32, ink: Color) {
        self.draw_faint(cv, cx, cy, side, ink, 1.);
    }
    /// The same of which only so much is there.
    pub fn draw_faint(&self, cv: &mut Canvas, cx: f32, cy: f32, side: f32, ink: Color, there: f32) {
        match &self.0 {
            Is::Dust(d) => d.draw_faint(cv, cx, cy, side, ink, there),
            Is::Plant(p) => p.draw(cv, (cx, cy), side, ink, there),
        }
    }
}

#[cfg(test)]
mod tests;
