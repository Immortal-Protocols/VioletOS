//! What is seen while something is made: her dots for the phone and for what is only fetched (`Dust`); for an app her ring (`Closes`), or for whoever put that on the flower (`Plant`) or her dots as well. Whoever uses it does not know which.
use super::{closes::Closes, *};
use crate::faceplate::flower::{self, Film, Moment, DRAWINGS, DRAWN, SWAYS};

#[derive(Clone)]
pub struct Made(Is);
#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
enum Is {
    Dust(Dust),
    Closes(Closes),
    Plant(Plant),
}

/// The seed's film where it is known how far the work is. It acts, so it is never made slower or faster to fit that: it plays on at its own pace to the next of its rests, waits there for the work, and has something to do meanwhile (it looks round;
/// it sways); and it bursts open when the work is done.
#[derive(Clone, Copy, Debug, Default)]
struct Plays {
    /// Which drawing that is, how many went by while it rested (that changes the sheets), how long it has rested (s), and how far it is in what it does meanwhile (drawings; 0: nothing).
    f: f32,
    stood: f32,
    rests: f32,
    does: f32,
}
/// From so much of the work on it goes on to this drawing: it has peeped out; it has jumped up; its bud is larger; it holds its breath; it is open.
const RESTS: [(f32, f32); 5] = [(0., 9.), (0.22, 34.), (0.45, 37.), (0.70, 46.), (1., SWAYS.1)];
/// It is open by this one.
const OPEN: f32 = 57.;
/// As a seedling it looks round until this one, and is where it was. In bloom it sways all the time.
const LOOKED: f32 = 21.;
/// It rests so long (s) before it does something, and then does so much of what it does in bloom.
const RESTS_FOR: f32 = 1.9;
const A_LITTLE: f32 = 0.75;
/// The work is done: what is left goes so much faster, and not from before it crouches to jump.
const HURRIES: f32 = 1.7;
const CROUCHES: f32 = 23.;
impl Plays {
    fn rest(share: f32) -> f32 {
        RESTS.iter().rev().find(|r| share >= r.0).map_or(RESTS[0].1, |r| r.1)
    }
    /// It stands there.
    fn at(share: f32) -> Plays {
        Plays { f: Plays::rest(share), ..Plays::default() }
    }
    /// So many drawings on. (Whoever comes for each of them comes a little early or late: none is left out for that, and none stands twice.)
    fn on(f: f32, by: f32) -> f32 {
        let to = f + by;
        if (to - to.round()).abs() < 0.06 { to.round() } else { to }
    }
    fn step(&mut self, share: f32, hurries: bool, dt: f32) {
        let by = dt * DRAWN;
        let to = Plays::rest(share);
        let open = to >= OPEN;
        if hurries && self.f < CROUCHES {
            self.f = CROUCHES;
        }
        let looks = to == RESTS[0].1;
        if self.f < to {
            self.f = Plays::on(self.f, by * if hurries && self.f < OPEN { HURRIES } else { 1. }).min(to);
            // (just come out it looks round at once)
            self.rests = if looks { RESTS_FOR } else { 0. };
        } else if looks && self.f > to {
            self.f = Plays::on(self.f, by);
            if self.f >= LOOKED {
                (self.f, self.rests) = (to, 0.);
            }
        } else {
            (self.stood, self.rests) = (Plays::on(self.stood, by).rem_euclid(6.), self.rests + dt);
            if looks && self.rests > RESTS_FOR {
                self.f = Plays::on(self.f, by);
            }
        }
        if self.does > 0. || !looks && self.f >= to && (open || self.rests > RESTS_FOR) {
            self.does = Plays::on(self.does, by);
            if self.does >= SWAYS.1 - SWAYS.0 {
                (self.does, self.rests) = (0., 0.);
            }
        }
    }
    /// It is where it rests, and does nothing.
    fn stands(&self, share: f32) -> bool {
        let to = Plays::rest(share);
        self.does == 0. && (self.f == to || self.f > to && to != RESTS[0].1)
    }
    fn moment(&self) -> Moment {
        Moment { t: self.f / DRAWN, lives: self.stood / DRAWN, sways: self.does, much: if self.f >= OPEN { 1. } else { A_LITTLE } }
    }
}

/// The flower and its clocks. The film goes as far as the work is, up to the bloom, and there it stays, and breathes, until that is done.
#[derive(Clone)]
struct Plant {
    form: Form,
    film: Film,
    far: Growing,
    stands: Stands,
    /// The seed's film; the other one goes evenly with the work.
    plays: Plays,
    /// Its clock, when it began to stand as it does, and when it comes.
    t: f32,
    since: f32,
    comes: f32,
    /// By how much its swaying is ahead of the film (s): that goes on while the film stands, and no faster while it hurries.
    lives: f32,
    /// How much of the flower there is.
    pale: Motion,
    /// How long it has been whole.
    whole: f32,
    /// Her ring that stood there: it falls together into where it begins.
    from: Option<Box<Dust>>,
    becomes: Option<Thing>,
}

/// (s) Her ring falls together in this; it comes in the last of that.
const FALLS_IN: f32 = 0.62;
const COMES: f32 = 0.35;
/// In full bloom it stands for so long, and then it is the app itself.
const STANDS_WHOLE: f32 = 1.05;
/// How much of it is there while it waits, and how much slower it sways.
const WAITING: f32 = 0.5;
const TURNS: Spring = spring(0.6, 1.);
/// Done, it goes the rest of the way at least so fast: of the whole in a second.
const LAST: f32 = 0.36;
/// Slower than this (of the whole in a second) nobody sees that it is drawn less often.
const SLOW: f32 = 0.004;

impl Plant {
    fn new(form: Form, far: Growing) -> Plant {
        Plant { form, film: film(), far, plays: Plays::at(far.is()), stands: Stands::Goes, t: 0., since: 0., comes: -COMES, lives: 0., pale: Motion::at(1.), whole: 0., from: None, becomes: None }
    }
    /// It begins in front of somebody.
    fn begins(form: Form) -> Plant {
        Plant { comes: 0., plays: Plays::default(), ..Plant::new(form, Growing::begins()) }
    }
    fn towards(&mut self) {
        self.pale.target = match self.stands {
            Stands::Goes | Stands::Done => 1.,
            Stands::Waits => WAITING,
            Stands::Failed => PALE,
        };
    }
    fn at(&self) -> f32 {
        self.far.is() * self.film.bloom()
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
        self.pale.step(dt, &TURNS, 1e-3);
        if self.t >= FALLS_IN {
            self.from = None;
        }
        // (it goes on once one sees it)
        if self.t < self.comes + 0.1 {
            return;
        }
        let was = self.at();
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
                if self.is_whole() {
                    self.whole += dt;
                }
            }
            _ => _ = self.far.step(share, dt),
        }
        let pace = match self.stands {
            Stands::Failed => 0.,
            Stands::Waits => CALM,
            _ => 1.,
        };
        self.lives += dt * pace - (self.at() - was);
        let share = if self.stands == Stands::Done { 1. } else { self.far.is().min(0.999) };
        match self.stands {
            Stands::Goes | Stands::Done => self.plays.step(share, self.stands == Stands::Done, dt),
            // (nobody is left in the middle of a jump)
            _ if !self.plays.stands(share) => self.plays.step(share, false, dt),
            // (it only is there, and calmly)
            Stands::Waits => self.plays.stood = (self.plays.stood + dt * DRAWN * CALM).rem_euclid(6.),
            Stands::Failed => {}
        }
    }
    /// The work is done, and it is open.
    fn is_whole(&self) -> bool {
        self.far.is() >= 1. && (self.film != Film::Seed || self.plays.f >= OPEN)
    }
    /// As far as `share`, and nothing of it on its way.
    fn stand(&mut self, share: f32) {
        (self.far, self.from, self.since, self.comes) = (Growing::at(share), None, self.t - 99., self.t - COMES);
        self.towards();
        self.pale.set(self.pale.target);
        self.whole = if self.stands == Stands::Done { 99. } else { 0. };
        self.plays = Plays::at(self.far.is());
    }
    fn is_it(&self) -> Option<f32> {
        (self.stands == Stands::Done && self.whole >= STANDS_WHOLE).then_some(self.whole - STANDS_WHOLE)
    }
    fn moves(&self) -> Moves {
        let settles = self.pale.value != self.pale.target;
        match self.stands {
            _ if !moving() => Moves::Still,
            _ if self.film == Film::Seed && !settles && self.from.is_none() && self.t >= self.comes + COMES && matches!(self.stands, Stands::Goes | Stands::Waits) => Moves::Drawn,
            Stands::Failed => if settles || self.t <= self.since || self.film == Film::Seed && !self.plays.stands(self.far.is().min(0.999)) { Moves::Grows } else { Moves::Still },
            Stands::Done => {
                let all = STANDS_WHOLE + if self.becomes.is_some() { thing::STANDS + 0.1 } else { 0. };
                match self.whole {
                    w if w >= all => Moves::Still,
                    w if w >= STANDS_WHOLE - 0.1 => Moves::Flies,
                    // (in a hurry it is more than twelve a second)
                    _ if self.film == Film::Seed && !settles && self.plays.f >= OPEN => Moves::Drawn,
                    _ => Moves::Grows,
                }
            }
            _ if self.from.is_some() => Moves::Flies,
            _ => if settles || self.t < self.comes + COMES || self.far.fast() > SLOW { Moves::Grows } else { Moves::Lives },
        }
    }
    fn draw(&self, cv: &mut Canvas, (cx, cy): (f32, f32), side: f32, ink: Color, there: f32) {
        if let Some(ring) = &self.from {
            ring.falls_in(cv, (cx * SCALE, cy * SCALE), side, (0., flower::begins(self.film, side)), self.t / FALLS_IN, ink, there);
        }
        let is = if self.form == Form::Large { self.becomes.as_ref().zip(self.is_it()) } else { None };
        let left = is.map_or(1., |(_, t)| 1. - smooth(0., thing::COMES, t));
        if let Some((thing, t)) = is {
            thing.draw(cv, What::App, (cx, cy), stands_in(What::App, side), t, ink, there);
        }
        let comes = smooth(self.comes, self.comes + COMES, self.t);
        let at = if self.film == Film::Seed { self.plays.moment() } else { Moment { t: self.at(), lives: if moving() { self.lives } else { 0. }, ..Moment::default() } };
        flower::draw(cv, self.film, at, (cx, cy), side, ink, self.pale.value * left * comes * there);
    }
}

/// The flower beside a word, where nobody keeps a `Made`: with a share it goes as far as that is, and without one it is the whole film, again and again, until it is `built`. (28 December 2026, the owner: "the drawing of the flower can just loop
/// until it's done building".)
#[derive(Clone, Copy, Debug)]
pub struct Blooms {
    /// How far the film is, and by how much its swaying is ahead of that (s); how much of it is there.
    t: f32,
    lives: f32,
    light: f32,
    /// It goes to its bloom.
    ends: Option<Motion>,
    /// The seed's, where it is known how far the work is.
    plays: Option<Plays>,
}
/// It is built: from where it is it goes on to its bloom at the speed it has, and then faster; where it was over that already it goes out and is there again, each in this.
const FINISHES: Spring = spring(1.1, 1.);
const TURNS_BACK: f32 = 0.16;
impl Default for Blooms {
    fn default() -> Self {
        Blooms { t: 0., lives: 0., light: 1., ends: None, plays: None }
    }
}
impl Blooms {
    /// How far its film is (s), and how much of it is there.
    pub fn at(&self) -> (f32, f32) {
        (self.t, self.light)
    }
    pub fn step(&mut self, share: Option<f32>, built: bool, dt: f32) {
        let (film, was) = (film(), self.t);
        if !moving() {
            let share = share.unwrap_or(1.).clamp(0., 1.);
            *self = Blooms { t: if film == Film::Seed { Plays::at(share).f / DRAWN } else { share * film.bloom() }, ..Blooms::default() };
            return;
        }
        if film == Film::Seed {
            return self.plays_on(share, built, dt);
        }
        if let Some(share) = share {
            // (whoever has the share brings it on softly)
            (self.t, self.light, self.ends) = (share.clamp(0., 1.) * film.bloom(), (self.light + dt / TURNS_BACK).min(1.), None);
        } else if !built {
            (self.t, self.ends) = ((self.t + dt) % film.long(), None);
        } else if self.t > film.stands() {
            self.light -= dt / TURNS_BACK;
            if self.light <= 0. {
                (self.t, self.light) = (film.bloom(), 0.);
            }
            return;
        } else {
            self.light = (self.light + dt / TURNS_BACK).min(1.);
            if self.t < film.bloom() {
                let ends = self.ends.get_or_insert_with(|| {
                    let mut ends = Motion::at(was);
                    ends.to(film.bloom(), 1.);
                    ends
                });
                ends.step(dt, &FINISHES, 0.03);
                self.t = ends.value.clamp(was, film.bloom());
            }
        }
        // (its swaying goes on at its own pace; begun again it is the film's own)
        self.lives = if self.t < was - 1. && share.is_none() { 0. } else { self.lives + dt - (self.t - was) };
    }
    /// The seed's: it plays on, twelve drawings a second; built, it hurries to its bloom, and stays and sways there.
    fn plays_on(&mut self, share: Option<f32>, built: bool, dt: f32) {
        self.light = (self.light + dt / TURNS_BACK).min(1.);
        if share.is_none() && !built {
            (self.t, self.lives, self.plays) = ((Plays::on(self.t * DRAWN, dt * DRAWN) / DRAWN).rem_euclid(DRAWINGS as f32 / DRAWN), 0., None);
            return;
        }
        let plays = self.plays.get_or_insert(Plays { f: self.t * DRAWN, ..Plays::default() });
        if plays.f > SWAYS.1 {
            // (it was over its bloom already: it goes out, and is there again)
            self.light -= 2. * dt / TURNS_BACK;
            if self.light <= 0. {
                (*plays, self.light) = (Plays::at(share.filter(|_| !built).unwrap_or(1.)), 0.);
            }
        } else {
            plays.step(if built { 1. } else { share.unwrap_or(0.).min(0.999) }, built, dt);
        }
        self.t = plays.f / DRAWN;
    }
    fn moment(&self) -> Moment {
        self.plays.map_or(Moment { t: self.t, lives: self.lives, ..Moment::default() }, |p| p.moment())
    }
    /// It is in full bloom, and all of it is there.
    pub fn whole(&self) -> bool {
        let from = if film() == Film::Seed { OPEN / DRAWN } else { film().bloom() - 0.15 };
        self.light >= 1. && (from..=film().stands()).contains(&self.t)
    }
    /// It, its middle at `mid` and `side` across, in points.
    pub fn draw(&self, cv: &mut Canvas, mid: (f32, f32), side: f32, ink: Color, there: f32) {
        flower::draw(cv, film(), self.moment(), mid, side, ink, self.light.clamp(0., 1.) * there);
    }
}
/// So much of the work before one of its rests it begins to go there, for whoever only knows that.
const LEADS: f32 = 0.05;
/// The flower of whoever knows how far it is, and has a clock (s).
#[allow(clippy::too_many_arguments)]
pub(super) fn stands_so_far(cv: &mut Canvas, mid: (f32, f32), side: f32, share: f32, now: f64, ink: Color) {
    let (film, all) = (film(), 288.);
    if film == Film::Seed {
        // (from one of its rests to the next it acts, in the last of the work before that; and it sways by the clock)
        let i = RESTS.iter().rposition(|r| share >= r.0).unwrap_or(0);
        let far = RESTS.get(i + 1).map_or(0., |next| ((share - next.0 + LEADS) / LEADS).clamp(0., 1.) * (next.1 - RESTS[i].1));
        let now = if moving() { (now * f64::from(DRAWN)).floor() } else { 0. };
        let at = Moment { t: (RESTS[i].1 + far.floor()) / DRAWN, lives: now.rem_euclid(6.) as f32 / DRAWN, sways: now.rem_euclid(f64::from(SWAYS.1 - SWAYS.0)) as f32, much: if i == 0 || !moving() { 0. } else { A_LITTLE } };
        return flower::draw(cv, film, at, mid, side, ink, 1.);
    }
    // (each of its waves goes into that a whole number of times)
    let lives = if moving() { now.rem_euclid(all) as f32 } else { 0. };
    flower::draw(cv, film, Moment { t: share.clamp(0., 1.) * film.bloom(), lives, ..Moment::default() }, mid, side, ink, 1.);
}

impl Made {
    /// It begins in front of somebody.
    pub fn begins(what: What, form: Form, side: f32) -> Made {
        Made(match what {
            What::App if flower() => Is::Plant(Plant::begins(form)),
            What::App if !dots() => Is::Closes(Closes::begins(form)),
            _ => Is::Dust(Dust::begins(what, form, side)),
        })
    }
    /// The same out of a ring that stands there already.
    pub fn begins_in(ring: &Ring, what: What, side: f32) -> Made {
        let dust = || Dust::begins_in(ring, what, side);
        Made(match what {
            What::App if flower() => Is::Plant(Plant { from: moving().then(|| Box::new(dust())), comes: if moving() { FALLS_IN - COMES } else { 0. }, ..Plant::begins(Form::Large) }),
            What::App if !dots() => Is::Closes(Closes::begins_in(ring)),
            _ => Is::Dust(dust()),
        })
    }
    /// It stands there, as far as `share`.
    pub fn at(what: What, form: Form, side: f32, share: f32) -> Made {
        Made(match what {
            What::App if flower() => Is::Plant(Plant::new(form, Growing::at(share))),
            What::App if !dots() => Is::Closes(Closes::at(form, share)),
            _ => Is::Dust(Dust::at(what, form, side, share)),
        })
    }
    pub fn what(&self) -> What {
        match &self.0 {
            Is::Dust(d) => d.what,
            Is::Closes(_) | Is::Plant(_) => What::App,
        }
    }
    pub fn form(&self) -> Form {
        match &self.0 {
            Is::Dust(d) => d.form,
            Is::Closes(c) => c.form,
            Is::Plant(p) => p.form,
        }
    }
    pub fn stands(&self) -> Stands {
        match &self.0 {
            Is::Dust(d) => d.stands,
            Is::Closes(c) => c.stands,
            Is::Plant(p) => p.stands,
        }
    }
    /// How far it is seen to be.
    pub fn far(&self) -> f32 {
        match &self.0 {
            Is::Dust(d) => d.far(),
            Is::Closes(c) => c.far.is(),
            Is::Plant(p) => p.far.is(),
        }
    }
    /// The work is done, and all of it is there.
    pub fn whole(&self) -> bool {
        match &self.0 {
            Is::Dust(d) => d.whole(),
            Is::Closes(c) => c.far.is() >= 1.,
            Is::Plant(p) => p.is_whole(),
        }
    }
    /// What it becomes in the end: told once, as soon as it is known.
    pub fn becomes(&mut self, thing: Thing) {
        match &mut self.0 {
            Is::Dust(d) => d.becomes(thing),
            Is::Closes(c) => c.becomes = Some(thing),
            Is::Plant(p) => p.becomes = Some(thing),
        }
    }
    /// So long ago (s) it began to be the thing itself. None: it has not yet.
    pub fn is_it(&self) -> Option<f32> {
        match &self.0 {
            Is::Dust(d) => d.is_it(),
            Is::Closes(c) => c.is_it(),
            Is::Plant(p) => p.is_it(),
        }
    }
    /// Another of them was put on, or taken off, while an app is made: it goes on as that.
    fn as_worn(&mut self) {
        let (form, far, becomes) = match &mut self.0 {
            Is::Closes(c) if flower() || dots() => (c.form, c.far.is(), c.becomes.take()),
            Is::Plant(p) if !flower() || p.film != film() => (p.form, p.far.is(), p.becomes.take()),
            Is::Dust(d) if d.what == What::App && !dots() => (d.form, d.far(), d.becomes.take()),
            _ => return,
        };
        // (how large it is seen nobody has said here: the dots are as thick as in a picture of this many points)
        *self = Made::at(What::App, form, 132., far);
        becomes.into_iter().for_each(|b| self.becomes(b));
    }
    /// `dt` seconds on. `share`: how far the work is by now.
    pub fn step(&mut self, share: f32, stands: Stands, dt: f32) {
        self.as_worn();
        match &mut self.0 {
            Is::Dust(d) => d.step(share, stands, dt),
            Is::Closes(c) => c.step(share, stands, dt),
            Is::Plant(p) => p.step(share, stands, dt),
        }
    }
    /// When it wants to be drawn again.
    pub fn moves(&self) -> Moves {
        match &self.0 {
            Is::Dust(d) => d.moves(),
            Is::Closes(c) => c.moves(),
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
            Is::Closes(c) => c.draw(cv, (cx, cy), side, ink, there),
            Is::Plant(p) => p.draw(cv, (cx, cy), side, ink, there),
        }
    }
}

#[cfg(test)]
mod tests;
