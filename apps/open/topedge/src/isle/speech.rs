//! What Violet says while one talks with her and is somewhere else (edge/talk.rs): it stands in the island under her word, as she says it, up to three lines in the middle and then the next, as on her own page (violet's faceplate/words/block.rs).
//! The black is as deep as what she says needs, from the first word on; it gets deeper with more, and no less deep before she is done.
use super::*;
use crate::draw::T17;
use std::time::Instant;
use violet::{faceplate::words::Words, top::Says};

const LINES: usize = 3;
/// Where the first line begins, and how wide they may be: as far in as everything in a card.
pub const TOP: f32 = 50.0;
const WIDE: f32 = 2.0 * (CARD.w - INSET);
/// The word's own row ends there, and its picture lies over this one down to that.
pub const WORD_ENDS: f32 = 40.0;
/// A word that comes is out of focus so far over its line.
const SOFT: f32 = 12.0;

pub struct Speech {
    words: Words,
    /// All that is known of it, how many words that is, and how many there were before them.
    text: String,
    have: usize,
    from: usize,
    is: Says,
    /// The lines it needs at the most, and which picture of it this is.
    lines: usize,
    picture: u32,
}
impl Default for Speech {
    fn default() -> Speech {
        let mut words = Words::new(T17, WIDE);
        words.set_centred(LINES);
        Speech { words, text: String::new(), have: 0, from: 0, is: Says::default(), lines: 1, picture: 0 }
    }
}

/// Where the `n`th word begins (after the last one: the end).
fn at(text: &str, n: usize) -> usize {
    text.split_whitespace().nth(n).map_or(text.len(), |w| w.as_ptr() as usize - text.as_ptr() as usize)
}

impl Speech {
    /// She has said so much by now. Every piece of it has some words of the one before; one that does not go on from there is something else, and what stood there goes for it.
    pub fn says(&mut self, s: &Says, f: &Typography, now: Instant) {
        if self.is == *s {
            return;
        }
        let from = usize::from(s.from);
        let known = from.checked_sub(self.from).filter(|n| self.have > 0 && *n <= self.have);
        let known = known.filter(|n| self.text[at(&self.text, *n)..].split_whitespace().zip(s.words.split_whitespace()).all(|(a, b)| a == b));
        let count = s.words.split_whitespace().count();
        match known {
            Some(n) if n + count > self.have => {
                // (with what stood between the two: a line may end there)
                let new = at(&s.words, self.have - n);
                let before = s.words[..new].trim_end().len();
                self.text.push_str(if new == before { " " } else { &s.words[before..new] });
                self.text.push_str(&s.words[new..]);
                self.have = n + count;
            }
            Some(_) => {}
            None => {
                self.words.leave(now);
                (self.text, self.have, self.from) = (s.words.clone(), count, from);
            }
        }
        self.is = s.clone();
        self.words.say(f, &self.text, now);
        self.words.until(usize::from(s.said).saturating_sub(self.from));
        self.lines = self.lines.max(self.words.lines());
    }
    #[cfg(test)]
    pub fn text(&self) -> &str {
        &self.text
    }
    /// How far down its last line goes.
    pub fn low(&self) -> f32 {
        TOP + T17.line * self.lines as f32
    }
    pub fn step(&mut self, now: Instant, still: bool) {
        let moves = self.words.step(now);
        if still {
            self.words.still();
        }
        self.picture = self.picture.wrapping_add(u32::from(moves || still));
    }
    pub fn moving(&self) -> bool {
        self.words.moving()
    }
    pub fn picture(&self) -> u32 {
        self.picture
    }
    /// In black that reaches so far down as its last line does by now.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, low: f32) {
        self.words.draw(cv, f, HALF_W - WIDE / 2.0, (TOP + low) / 2.0, WHITE, 1.0);
    }
}
/// The first row of its picture in which anything of it is (device pixels).
pub fn first_row() -> i32 {
    ((TOP - SOFT) * SCALE) as i32
}
