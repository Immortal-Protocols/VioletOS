//! The keyboards that are on this phone: the one it comes with, and each look of a keyboard that was got in the OS Store. The keyboard sign under the keys lists them (choose.rs), and Settings.
//!
//! A look is only a setting, so what the store lists as on the phone is what is worn. That is not enough here: whoever got one and goes back to the plain keys has it still. So it is kept beside the look which ones were got (`fp.boards`), from
//! when the store puts one on until the store takes it off.
use crate::faceplate::look;

/// One form of the keyboard: the setting, its value, and what it is called in the OS Store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub key: &'static str,
    pub value: &'static str,
    pub name: &'static str,
}
const fn keys(value: &'static str, name: &'static str) -> Board {
    Board { key: "keyboard", value, name }
}
/// How the keys stand and look: one of them at a time. The first is the phone's own.
pub const KEYS: [Board; 5] = [keys("own", "Plain keys"), keys("round", "Round keys"), keys("close", "Close keys"), keys("open", "Open letters"), keys("black", "Black keys")];
/// What is there on top of any of them, on or off.
pub const MORE: [Board; 1] = [Board { key: "words", value: "liquid", name: "Liquid words" }];

const GOT: &str = "boards";

fn known(key: &str, value: &str) -> bool {
    KEYS[1..].iter().chain(&MORE).any(|b| b.key == key && b.value == value)
}
impl Board {
    /// It is worn.
    pub fn on(&self) -> bool {
        look::look().is(self.key, self.value)
    }
    /// It is put on. One of `MORE` that is on is put off again.
    pub fn turns(&self) {
        // (what is worn was got, if that was before anybody wrote it down)
        let worn: Vec<Board> = KEYS[1..].iter().chain(&MORE).copied().filter(|b| b.on() && !tried(b)).collect();
        worn.iter().for_each(|b| got(b.key, b.value));
        let off = look::OPTIONS.iter().find(|o| o.0 == self.key).map_or(self.value, |o| o.1[0]);
        look::put_on(self.key, if self.on() && self.key != KEYS[0].key { off } else { self.value });
    }
}
/// It is only there until the phone is locked.
fn tried(b: &Board) -> bool {
    #[cfg(feature = "net")]
    return crate::shop::worn::tried().is_some_and(|t| t.form.key == b.key && t.form.value == b.value);
    // (an application without a network has nothing of the stores: what is worn there is there)
    #[cfg(not(feature = "net"))]
    {
        let _ = b;
        false
    }
}
fn kept() -> Vec<String> {
    look::kept(GOT).split('_').filter(|v| !v.is_empty() && *v != "-").map(String::from).collect()
}
/// The store has put one on: it is on this phone from now on. (Anything else that the store has is nothing to the keyboard.)
pub fn got(key: &str, value: &str) {
    let mut all = kept();
    if known(key, value) && !all.iter().any(|v| v == value) {
        all.push(value.into());
        look::keep(GOT, &all.join("_"));
    }
}
/// The store has taken it off, or it was only looked at.
pub fn lost(key: &str, value: &str) {
    let mut all = kept();
    if known(key, value) && all.iter().any(|v| v == value) {
        all.retain(|v| v != value);
        look::keep(GOT, if all.is_empty() { "-".into() } else { all.join("_") }.as_str());
    }
}
/// It was got, and is not in use now.
pub fn rests(key: &str, value: &str) -> bool {
    known(key, value) && !look::look().is(key, value) && kept().iter().any(|v| v == value)
}
/// Those of `all` that are on this phone: its own, what was got, and what is worn.
pub fn here(all: &[Board]) -> Vec<Board> {
    let got = kept();
    all.iter().copied().filter(|b| *b == KEYS[0] || b.on() || got.iter().any(|v| v == b.value)).collect()
}

#[cfg(test)]
mod tests;
