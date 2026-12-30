//! An app that is made, as her ring: the ring itself (../ring.rs), which closes to a line from its top, clockwise, as far as the work is, and whose light goes round in what is still open. It stays a circle, whatever happens to it.
//! Done, the light runs round it once more, and it becomes the app. While it asks, one soft light comes and goes at its top; failed, its dust falls apart by a few points and stands.
use super::*;

/// Closed, it stands for so long (s), and then it is the app itself.
const STANDS_CLOSED: f32 = 0.62;
/// Done, it goes the rest of the way at least so fast: of the whole in a second.
const LAST: f32 = 0.55;
/// It comes in this long where nothing stood.
const COMES: f32 = 0.35;
/// Among signs her ring is drawn in a box so much larger than theirs: so what one sees of it is as large as they are.
pub(super) const AS_A_SIGN: f32 = 1.12;

#[derive(Clone)]
pub(super) struct Closes {
    pub form: Form,
    pub far: Growing,
    pub stands: Stands,
    ring: Ring,
    /// How long it has been there, where it came in front of somebody; how long it has been closed.
    there: f32,
    closed: f32,
    pub becomes: Option<Thing>,
}

impl Closes {
    fn new(form: Form, far: Growing, ring: Ring) -> Closes {
        let mut is = Closes { form, far, stands: Stands::Goes, ring, there: COMES, closed: 0., becomes: None };
        is.does();
        is
    }
    fn own_ring(form: Form) -> Ring {
        Ring::settled(if form == Form::Small { ring::POINTS } else { ring::TALK_POINTS }, Mode::Fetch, 0.)
    }
    pub fn begins(form: Form) -> Closes {
        Closes { there: 0., ..Closes::new(form, Growing::begins(), Closes::own_ring(form)) }
    }
    /// It is the ring that stands there already.
    pub fn begins_in(ring: &Ring) -> Closes {
        Closes::new(Form::Large, Growing::begins(), ring.clone())
    }
    pub fn at(form: Form, share: f32) -> Closes {
        Closes::new(form, Growing::at(share), Closes::own_ring(form))
    }
    /// What she does is told to her ring.
    fn does(&mut self) {
        self.ring.set(match self.stands {
            Stands::Goes | Stands::Done => Mode::Fetch,
            Stands::Waits => Mode::Ask,
            Stands::Failed => Mode::Stopped,
        });
        self.ring.closes(self.far.is());
    }
    pub fn step(&mut self, share: f32, stands: Stands, dt: f32) {
        self.stands = stands;
        let dt = dt.max(0.);
        if dt > 1.5 || !moving() {
            // (one that nobody saw for a while stands as it is by now)
            self.far = Growing::at(match stands {
                Stands::Done => 1.,
                Stands::Failed => self.far.is(),
                _ => share.max(self.far.is()),
            });
            (self.there, self.closed) = (COMES, if stands == Stands::Done { 99. } else { 0. });
            self.does();
            return self.ring.step(dt.max(1.5));
        }
        if self.moves() == Moves::Still {
            return self.does();
        }
        self.there += dt;
        match stands {
            Stands::Goes => _ = self.far.step(share, dt),
            // (it stays as far as it is)
            Stands::Waits | Stands::Failed => {}
            Stands::Done => {
                let least = (self.far.is() + LAST * dt).min(1.);
                _ = self.far.step(1., dt * 1.6);
                if self.far.is() < least || self.far.is() > 0.998 {
                    self.far = Growing::at(if self.far.is() > 0.998 { 1. } else { least });
                }
                self.closed = if self.far.is() >= 1. { self.closed + dt } else { 0. };
            }
        }
        self.does();
        self.ring.step(dt);
    }
    pub fn is_it(&self) -> Option<f32> {
        (self.stands == Stands::Done && self.closed >= STANDS_CLOSED).then_some(self.closed - STANDS_CLOSED)
    }
    pub fn moves(&self) -> Moves {
        match self.stands {
            _ if !moving() => Moves::Still,
            Stands::Done if self.closed >= STANDS_CLOSED + if self.becomes.is_some() { thing::STANDS + 0.1 } else { 0. } => Moves::Still,
            Stands::Failed if !self.ring.lively() => Moves::Still,
            Stands::Done | Stands::Failed => Moves::Flies,
            _ if self.there < COMES || self.ring.goes_over() || self.far.fast() > 0.012 => Moves::Flies,
            _ => Moves::Lives,
        }
    }
    pub fn draw(&self, cv: &mut Canvas, (cx, cy): (f32, f32), side: f32, ink: Color, there: f32) {
        let is = if self.form == Form::Large { self.becomes.as_ref().zip(self.is_it()) } else { None };
        let left = is.map_or(1., |(_, t)| 1. - smooth(0., thing::COMES, t));
        if let Some((thing, t)) = is {
            thing.draw(cv, What::App, (cx, cy), stands_in(What::App, side), t, ink, there);
        }
        let seen = left * there * smooth(0., COMES, self.there);
        if seen > 0.002 {
            self.ring.draw_faint(cv, cx, cy, if self.form == Form::Small { side * AS_A_SIGN } else { side }, ink, seen);
        }
    }
}

#[cfg(test)]
mod tests;
