//! The search of a store's first pages, in the bar at their foot (bar.rs), one for both. The owner, 28 December, of the OS Store's until then: "I don't like the search bar interaction in the OS store when clicking there". There a second page
//! came from the right, with a field of its own further up, a keyboard glued to it, and nothing else on it; and what was found stood there in rows.
//!
//! Now nothing comes and nothing is left: the bar is the field, with the keyboard under it as one with it, and the page stays. With the first letter only what does not fit goes (sift.rs). The cross ends it, and all of it goes back the way it
//! came, from wherever it is.
use crate::{
    faceplate::scroll::Scroller,
    keyboard::{self, Key, Keyboard},
    select::Field,
};
use std::time::Instant;

/// How well something called `name` fits what is typed, 0 the best; None: it does not. First what is called so from its beginning on, then what has a word that begins with it, then what has it anywhere. `rest`: what else is said of it, a line
/// or its maker; `kind`: a word that counts only from its beginning. Of several words each has to fit. (Until 28 December only beginnings counted, and with one letter there was nothing of most things: the owner's phone, "e", "Nobody has
/// made that yet".)
pub fn fits(typed: &str, name: &str, rest: &[&str], kind: &str) -> Option<usize> {
    let small = |t: &str| t.trim().to_lowercase();
    let (typed, name) = (small(typed), small(name));
    if typed.is_empty() {
        return None;
    }
    if name.starts_with(&typed) {
        return Some(0);
    }
    let begins = |text: &str, word: &str| text.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(word));
    let rest: Vec<String> = rest.iter().map(|r| small(r)).collect();
    let kind = small(kind);
    let one = |word: &str| {
        let ways = [begins(&name, word), begins(&kind, word) || rest.iter().any(|r| begins(r, word)), name.contains(word), rest.iter().any(|r| r.contains(word))];
        ways.iter().position(|fits| *fits).map(|n| n + 1)
    };
    typed.split_whitespace().map(one).try_fold(0, |most, fits| Some(most.max(fits?)))
}
/// With fewer letters than this nobody is told that there is nothing: what stood there stays.
pub const SAYS_NONE: usize = 3;

/// It is open or not, what is typed, and what was found with `said`, the last thing that was typed.
pub struct Find {
    pub open: bool,
    pub typed: String,
    /// What stood in the field when it was closed: it is to be seen until the field has gone.
    left: String,
    pub said: String,
    /// What was found, by what each is called in its store.
    pub found: Vec<String>,
    /// How far down that is.
    pub list: Scroller,
    pub keyboard: Keyboard,
    /// The keyboard was asked up.
    pub up: bool,
    /// What was found has its place again with the keyboard that goes.
    pub room: keyboard::Rides,
    /// The caret of what is typed, and what is taken of it.
    pub field: Field,
}

impl Find {
    pub fn new(view: f32) -> Find {
        Find {
            open: false,
            typed: String::new(),
            left: String::new(),
            said: String::new(),
            found: Vec::new(),
            list: Scroller::new(view, 0.0),
            keyboard: Keyboard::with_action("search").without_emoji().leading().travels(keyboard::FOOT_WAY),
            up: false,
            room: keyboard::Rides::default(),
            field: Field::new(40),
        }
    }
    /// Something was found, or nothing was: other phones stand on the page.
    pub fn finding(&self) -> bool {
        self.open && !self.typed.trim().is_empty()
    }
    /// The keyboard stands there as it was drawn last: what is over it can be drawn alone.
    pub fn keys_rest(&self) -> bool {
        self.up && !self.keyboard.moving() && self.keyboard.is_drawn()
    }
    /// What stands in the field.
    pub fn shows(&self) -> &str {
        if self.open { &self.typed } else { &self.left }
    }
    pub fn opens(&mut self, open: bool) {
        if open == self.open {
            return;
        }
        self.open = open;
        self.keys(open);
        self.field.clear();
        if !open {
            self.left = std::mem::take(&mut self.typed);
        }
    }
    /// It is over, at once: nothing is typed, nothing found, and the keyboard is not there.
    pub fn over(&mut self) {
        self.opens(false);
        self.keyboard.gone();
        self.room.stops();
        self.left.clear();
        self.said.clear();
        self.finds(Vec::new());
    }
    /// The keyboard comes up, or goes.
    pub fn keys(&mut self, up: bool) {
        self.up = up;
        let keys = &mut self.keyboard;
        if up {
            (keys.page, keys.shift) = (keyboard::Page::Letters, keyboard::Shift::Off);
            keys.show()
        } else {
            keys.cancel();
            keys.hide()
        }
    }
    pub fn press(&mut self, key: Key) {
        self.field.press(&mut self.keyboard, key, &mut self.typed, 40);
    }
    /// What fits was looked for: whether that is something else than before.
    pub fn finds(&mut self, found: Vec<String>) -> bool {
        let new = self.found != found;
        if new {
            self.found = found;
            self.list.set(0.0);
        }
        new
    }

    /// The page in front knows how far it scrolls. (The keyboard goes, and what was found stood further up than it can without it: it comes down with it.)
    pub fn fit(&mut self, view: f32, max: f32) {
        let at = self.list.offset();
        if !self.up && self.keyboard.moving() {
            if at > max && !self.room.goes() && !self.list.moving() && !self.list.tracking() {
                self.room.sends(at, max, &self.keyboard);
            }
            return self.list.resize(view, max.max(at));
        }
        self.list.resize(view, max);
    }
    /// One picture further. True: the keyboard has come to rest (and the page is to be fitted anew).
    pub fn step(&mut self, now: Instant) -> bool {
        if !self.keyboard.moving() {
            return false;
        }
        self.keyboard.advance(now);
        if self.list.tracking() || self.up {
            self.room.stops();
        }
        if let Some(at) = self.room.now(&self.keyboard) {
            self.list.set(at);
        }
        !self.keyboard.moving()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_begins_so_comes_first_and_what_has_it_anywhere_last() {
        let of = |typed: &str, name: &str| fits(typed, name, &["A flower while Violet works", "Leanderlorenzo"], "Looks");
        for (typed, name, how) in [("e", "Ember", Some(0)), ("e", "An ember", Some(1)), ("vi", "Dots", Some(2)), ("look", "Dots", Some(2)), ("ooks", "Dots", None), ("e", "Slate", Some(3)), ("lorenz", "Dots", Some(4)), ("OW", "Dots", Some(4)),
            ("an em", "An ember", Some(0)), ("em an", "An ember", Some(1)), ("dots vio", "Dots", Some(2)), ("dots xyz", "Dots", None), (" ", "Dots", None), ("", "Dots", None)] {
            assert_eq!(of(typed, name), how, "{typed} in {name}");
        }
    }
}
