//! What the next step needs for the first time is worked out before anybody goes there: the signs of all apps are films that have to be unpacked, the letters of the
//! keyboard have to be drawn once. All of that at once took a frame of 65 ms on the phone, as "Mod an app" was opened first (26 December). So the pages one can go to from
//! the talk are drawn once ahead, each in bands, a band after a frame while nothing changes its place, or while another app is in front. Nobody sees them: they are drawn on the canvas a page leaves on, which
//! is there from then on, too.
use super::*;

/// How far that is.
#[derive(Default)]
pub struct Ahead {
    /// The apps are those the phone has now: they were looked up since one came.
    apps: bool,
    /// Bands of the pages that were drawn, and how many apps that was with.
    done: Cell<usize>,
    of: Cell<usize>,
}

/// A page is drawn in so many bands: in one of them are three signs at the most.
const BANDS: usize = 12;
/// The keyboard's letters, a few at a time: all of them would be in one band.
const LETTERS: [&str; 5] = ["qwertyuiop", "asdfghjkl", "zxcvbnm", "123send", "😊"];

/// The canvas `to` is as large as `like`.
pub fn fits(to: &mut Canvas, like: &Canvas) {
    if (to.w, to.h) != (like.w, like.h) {
        *to = Canvas::new(like.w, like.h);
    }
}

impl View {
    /// One came to these pages, or an app came or went: the apps are looked up anew.
    pub fn apps_are_old(&mut self) {
        self.ahead.apps = false;
    }
    pub fn has_apps(&self) -> bool {
        self.ahead.apps
    }
}

impl Agent {
    /// The apps of this phone, if nobody has looked since one came.
    pub(super) fn look_up_apps(&mut self) {
        if !self.composer.view.has_apps() {
            let apps = self.phone_apps();
            let v = &mut self.composer.view;
            v.apps = apps;
            v.ahead.apps = true;
        }
    }

    /// An app came: what is known of them is not true any more, and the page that shows it is seen now.
    pub(crate) fn apps_changed(&mut self) {
        self.composer.view.apps_are_old();
        self.look_up_apps();
    }

    /// One thing more is worked out ahead, right after a frame or while nothing is drawn. False: all of it is there, or something is on its way.
    pub fn ready_ahead(&mut self, f: &Typography) -> bool {
        let v = &self.composer.view;
        let rests = pages_rest(self) && !v.over() && !v.pulled() && !v.on_its_way() && v.settled.get() && !v.leaves_page.get();
        // (this phone's own code is a step away from here: to work out which dots it has, and to get the canvas a page leaves on, took the first picture of its page too long)
        if rests && self.secret.is_some() && matches!(scene(self), Scene::First | Scene::Scan) {
            let new = v.under.borrow().w != violet::W;
            if new {
                *v.under.borrow_mut() = Canvas::new(violet::W, violet::H);
            }
            return new || self.composer.pair.ready(&self.pairing_url());
        }
        if !self.paired() || !rests || !matches!(scene(self), Scene::Talk | Scene::Old(_)) {
            return false;
        }
        if !v.has_apps() {
            self.look_up_apps();
            return true;
        }
        let v = &self.composer.view;
        if v.ahead.of.replace(v.apps.len()) != v.apps.len() {
            v.ahead.done.set(0);
        }
        let piece = v.ahead.done.get();
        v.ahead.done.set(piece + 1);
        // the page of the apps, the letters, and then the step that asks, with the keyboard up
        match piece {
            _ if piece < BANDS => self.band(f, &Scene::Apps, piece),
            _ if piece < BANDS + LETTERS.len() => {
                use violet::keyboard::{LETTER, WORD as FN_LETTER};
                let letters = LETTERS[piece - BANDS];
                let size = if letters.starts_with(char::is_alphabetic) { LETTER } else { FN_LETTER };
                let style = fp::Style { mono: false, size, line: 24., weight: 400, tracking_em: 0., uppercase: false };
                f.label(&mut v.under.borrow_mut(), style, letters, 0., 0., WHITE);
            }
            _ if piece < 2 * BANDS + LETTERS.len() => {
                let about = self.composer.view.about.replace(crate::wish::About::new_one(false));
                self.band(f, &Scene::Wish, piece - BANDS - LETTERS.len());
                self.composer.view.about = about;
            }
            _ => {
                v.ahead.done.set(piece);
                return false;
            }
        }
        true
    }

    /// A band of a page that is not the one that is seen; that one stays as it is.
    fn band(&self, f: &Typography, scene: &Scene, band: usize) {
        let v = &self.composer.view;
        let mut to = v.under.borrow_mut();
        if to.w != violet::W {
            *to = Canvas::new(violet::W, violet::H);
        }
        let high = violet::H.div_ceil(BANDS);
        to.set_clip(Rect::new(0, (band * high) as i32, violet::W as i32, ((band + 1) * high) as i32));
        v.apart(self, Some((*scene == Scene::Wish, true)), || page(&mut Pen::new(&mut to, f, v, Instant::now(), true), self, scene));
        to.reset_clip();
    }
}
/// Nothing on the page changes its place (its ring may turn).
fn pages_rest(a: &Agent) -> bool {
    !moves(a) && !a.dirty
}
