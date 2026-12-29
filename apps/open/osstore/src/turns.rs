//! How one page of the store follows another: from the right, and back there by its key or with a finger that swipes it, from anywhere on it
//! (violet's shop/pages.rs, the same in every application of Violet's). What takes a finger sideways itself keeps it: the pictures of a change where
//! there are several, the line between the phone as it is and with a change, a field that is written into, the keyboard. A question keeps every
//! finger. Time Machine comes through the black and goes back through it by its key (time/view.rs); under a finger it slides like every other.
use crate::app::{App, Hit, Scr};
use std::time::Instant;
use violet::{
    device::{TOUCH_DOWN, TOUCH_MOVE},
    faceplate::{self as fp, Typography, SCALE},
    keyboard,
    shop::{pages::{Pages, Swipe}, ready::Ready},
    Canvas, Fonts,
};

/// All that says how the page under the one in front looks: which it is, how far down, as of when, in which light.
type Under = (usize, i32, u32, bool);
/// And one that is opened, as it comes in: which, as of when, in which light, and how many of its pictures are there.
type Comes = (Scr, u32, bool, usize);
/// It is drawn in so many bands, a part of the glass each.
const BANDS: i32 = 16;

pub struct Turns {
    pub pages: Pages<Under>,
    /// How often something on the pages became another: a picture of one is as of then.
    pub asof: u32,
    /// How far down the page that will be there in the end is on its picture; and where the one on its way was shown last.
    off: f32,
    shown: Option<f32>,
    /// What of a page that is opened is on `pages.top` already: from the touch on, a part whenever there is time (`prepares`).
    made: Ready<Comes>,
    /// Which one is to come in as soon as all of it is there, and whether what is on the glass is kept as the page under it.
    coming: Option<(Scr, bool)>,
    /// The one that came in last, as of when it was drawn: it need not be drawn again where it stands, as long as nothing is another.
    came: Option<u32>,
}

/// What a finger does.
#[derive(Clone, Copy)]
pub struct Touched {
    pub kind: u16,
    pub x: f32,
    pub y: f32,
    pub t_us: u64,
}

impl Turns {
    pub fn begin() -> Turns {
        Turns { pages: Pages::begin(), asof: 0, off: 0.0, shown: None, made: Ready::in_bands(BANDS), coming: None, came: None }
    }

    // ------------------------------------------------------------ a page that opens

    /// (Drawn all at once as the finger lifted, with the glass copied beside it, a page held the loop for 70 ms between the first and the second picture of its way, each time. The owner's phone, 28 December.)
    ///
    /// A part more of `to`, as it comes in. False: all of it is there.
    pub fn prepares(&mut self, app: &mut App, f: &Typography, fonts: &Fonts, to: Scr) -> bool {
        let what = (to, self.asof, fp::look::exchanged(), app.has_of(to));
        if self.made.has(&what) {
            return false;
        }
        self.pages.have();
        if !self.made.is(&what) {
            // (two of the first pages may have been drawn there, for a finger that pushes them)
            app.front.spoilt();
        }
        self.made.more(&mut self.pages.top, what, |c| app.draw_coming(c, f, fonts, to))
    }
    /// Somebody else draws on `pages.top`.
    pub fn spoilt(&mut self) {
        self.made.gone();
    }
    /// That one is to come in: soon, if not at once.
    pub fn asks_for(&mut self, to: Scr) {
        self.coming = Some((to, false));
    }
    pub fn coming(&self) -> Option<Scr> {
        self.coming.map(|c| c.0)
    }
    /// One thing more for the one that is to come in: a part of it, or the glass as it is now. True: it may set out in the next turn.
    pub fn goes_on(&mut self, app: &mut App, f: &Typography, fonts: &Fonts, glass: &Canvas) -> bool {
        let Some((to, kept)) = self.coming else { return false };
        if !self.prepares(app, f, fonts, to) && !kept {
            self.pages.from_glass(glass);
            self.coming = Some((to, true));
        }
        self.may_set_out()
    }
    pub fn may_set_out(&self) -> bool {
        self.coming.is_some_and(|c| c.1)
    }
    /// The page in front was opened just now, and all of it is there already.
    pub fn sets_out(&mut self, app: &App, now: Instant) {
        self.coming = None;
        self.pages.comes_in(now);
        (self.off, self.shown, self.came) = (app.list_ref().shown(), None, Some(self.asof));
        self.made.gone();
    }
    /// It stands there, as it was drawn before: nothing has to be drawn for that.
    pub fn stands_as_it_came(&mut self) -> bool {
        self.came.take() == Some(self.asof)
    }

    /// Whether a finger that comes down at (x, y) may swipe the page back.
    fn may(app: &App, f: &Typography, x: f32, y: f32) -> bool {
        !app.stack.is_empty() && (app.scr() != Scr::Time || app.time.is_in()) && !app.asks() && (x < fp::back::edge() || !takes_sideways(app, f, x, y))
    }

    /// The page in front has been opened just now; `glass` shows the one it opened from.
    pub fn opens(&mut self, app: &App, f: &Typography, fonts: &Fonts, glass: &Canvas, now: Instant) {
        self.pages.opens(glass, now, |c| app.draw(c, f, fonts));
        self.made.gone();
        (self.off, self.shown, self.came, self.coming) = (app.list_ref().shown(), None, None, None);
    }
    /// The page in front is about to go off the one under it.
    pub fn takes(&mut self, app: &mut App, f: &Typography, fonts: &Fonts, glass: &Canvas, now: Instant) {
        let pressed = app.rooms(f);
        app.rests();
        let Some((scr, off)) = app.below() else { return };
        app.stands(scr);
        self.made.gone();
        (self.off, self.shown, self.came) = (app.list_ref().shown(), None, None);
        let app = &*app;
        let rest = |c: &mut Canvas| {
            for part in pressed.unwrap_or_else(|| vec![c.bounds()]) {
                c.set_clip(part);
                app.draw_at_rest(c, f, fonts);
            }
        };
        self.pages.takes(Some(glass), rest, self.what(app, off), |c| app.draw_under(c, f, fonts), now);
    }
    /// It goes, and is none any more; `speed`: the finger's.
    pub fn leaves(&mut self, app: &mut App, f: &Typography, speed: f32, now: Instant) {
        crate::put_away(app);
        if app.stack.pop().is_some_and(|o| o.scr == Scr::Time) {
            app.time.start(0);
        }
        app.stands(app.scr());
        app.fit(f);
        self.off = app.list_ref().shown();
        self.pages.leaves(speed, now);
    }
    /// The first page stands another way, or is kept so: whoever is on the page that did it is led there (wall.rs).
    pub fn shows_the_front(&mut self, app: &mut App, f: &Typography, fonts: &Fonts, glass: &Canvas, now: Instant) {
        if app.shows_the_front() {
            self.takes(app, f, fonts, glass, now);
            self.leaves(app, f, 0.0, now);
        }
    }
    fn what(&self, app: &App, off: f32) -> Under {
        (app.stack.len(), fp::px(off), self.asof, fp::look::exchanged())
    }

    /// Time Machine is opened out of what is on the `glass`.
    pub fn enters(&mut self, glass: &Canvas) {
        self.pages.from_glass(glass);
    }
    /// The page Time Machine was opened from is wanted, all of it, before another frame: it was drawn ahead, mostly.
    pub fn under(&mut self, app: &mut App, f: &Typography, fonts: &Fonts) {
        let Some((scr, off)) = app.below() else { return };
        app.stands(scr);
        let (what, app) = (self.what(app, off), &*app);
        self.pages.whole(what, |c| app.draw_under(c, f, fonts));
    }

    /// While nothing moves: a part of the page under the one in front. True: there may be more of it.
    pub fn ahead(&mut self, app: &mut App, f: &Typography, fonts: &Fonts) -> bool {
        let Some((scr, off)) = app.below().filter(|_| !app.asks()) else { return false };
        let what = self.what(app, off);
        if self.pages.has(&what) {
            return false;
        }
        app.stands(scr);
        let app = &*app;
        self.pages.ahead(what, |c| app.draw_under(c, f, fonts))
    }

    /// True: it was a swipe, or nobody's, and the page has nothing to do with it. (`glass`: what is seen now.)
    pub fn touched(&mut self, app: &mut App, f: &Typography, fonts: &Fonts, glass: &Canvas, Touched { kind, x, y, t_us }: Touched, now: Instant) -> bool {
        match kind {
            TOUCH_DOWN => self.pages.down(x, y, t_us, Turns::may(app, f, x, y)),
            TOUCH_MOVE => match self.pages.moved(x, y, t_us) {
                Swipe::Not => false,
                Swipe::Begins(at) => {
                    self.takes(app, f, fonts, glass, now);
                    self.pages.hold(at);
                    true
                }
                Swipe::Goes => true,
            },
            _ => {
                let Some((leaves, speed)) = self.pages.up(x, y, t_us) else { return false };
                if leaves {
                    self.leaves(app, f, speed, now);
                } else {
                    self.pages.stays(speed, now);
                }
                true
            }
        }
    }

    /// A page is on its way: its frame, on `c`. False: it is as it was (a finger that has it rests).
    pub fn frame(&mut self, app: &App, f: &Typography, fonts: &Fonts, c: &mut Canvas, now: Instant) -> bool {
        self.pages.step(now);
        // (a finger scrolls the page already that will be there in the end)
        let off = app.list_ref().shown();
        if fp::px(off) != fp::px(self.off) {
            app.draw(self.pages.last(), f, fonts);
            (self.off, self.shown, self.came) = (off, None, None);
        }
        let at = self.pages.at();
        if self.shown.replace(at) == Some(at) && self.pages.on_its_way() {
            return false;
        }
        self.pages.draw(c);
        true
    }
}

fn takes_sideways(app: &App, f: &Typography, x: f32, y: f32) -> bool {
    let on_keys = y * SCALE >= keyboard::TOP as f32;
    // (what is taken of the words, and what stands over them)
    if app.written().is_some_and(|(field, text, _)| field.over(text, x, y)) {
        return true;
    }
    match app.scr() {
        Scr::Edit if app.edit.typing() && on_keys => true,
        Scr::Item(_) if app.on_seam(f, x, y) => true,
        scr => match app.hit(f, x, y) {
            Some((Hit::Full, _)) => app.all_pictures().len() > 1,
            Some((Hit::Field(n), _)) => scr == Scr::Edit && app.edit.on == Some(n),
            _ => false,
        },
    }
}

#[cfg(test)]
mod tests;
