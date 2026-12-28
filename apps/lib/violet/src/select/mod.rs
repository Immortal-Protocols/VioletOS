//! Text one can take hold of, the same in every application (the canvas, version 23, 780 to 783; what an iPhone does was measured, and
//! what is ours stands beside it: docs/design/os-store/text-selection.md).
//!
//! Two taps take a word, three its paragraph, and a finger that stays takes one and grows it. What is taken lies under a thin film with a
//! handle at each end, and over it stands one black line of words: Copy, Cut, Paste, Select all, and Violet's ring. In what one writes a tap
//! puts the caret to an end of the word, a finger that stays leads it from letter to letter, and so does the held space bar. A finger that
//! moves has a lens over it. A light runs through what was copied, once; what is put in is there. A password can be put in and is never
//! taken out.
//!
//! An application keeps drawing its text itself. It says where its lines are, hands on its touches, and has this laid over its page:
//!
//! ```no_run
//! use std::time::Instant;
//! use violet::{device::*, faceplate::{Style, Typography}, select::{self, Did, Ground, Line, Take, Text}, Canvas};
//!
//! /// A page with something to read on it.
//! struct Page { said: String, lines: Vec<Line>, take: Take }
//! const BODY: Style = Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: -0.006, uppercase: false };
//! const SEEN: [f32; 4] = [0.0, 0.0, 360.0, 800.0]; // left, top, right, bottom, in points
//!
//! impl Page {
//!     fn new(f: &Typography, said: String) -> Page {
//!         // (one that sets its lines itself says where they are)
//!         Page { lines: select::set(f, BODY, &said, 24.0, 120.0, 312.0), said, take: Take::default() }
//!     }
//!     fn draw(&mut self, c: &mut Canvas, f: &Typography) {
//!         c.fill(c.bounds(), 0xFFFF_FFFF);
//!         for l in &self.lines {
//!             f.label(c, BODY, &self.said[l.from..l.to], l.x, l.y, 0xFF00_0000);
//!         }
//!         let texts = [Text::read(1, &self.said, &self.lines, BODY, SEEN)];
//!         self.take.draw(c, f, &texts, Ground::Light);
//!     }
//!     /// Once a turn of the loop. True: it is to be drawn again.
//!     fn step(&mut self, f: &Typography) -> bool {
//!         let texts = [Text::read(1, &self.said, &self.lines, BODY, SEEN)];
//!         let step = self.take.step(f, &texts, violet::frame::time());
//!         step.moves || step.took // (took: a finger that stayed has it now, what it pressed on the page lets go)
//!     }
//!     /// True: the touch was the text's, not the page's.
//!     fn touch(&mut self, f: &Typography, kind: u16, x: f32, y: f32) -> bool {
//!         let (texts, now) = ([Text::read(1, &self.said, &self.lines, BODY, SEEN)], Instant::now());
//!         match kind {
//!             TOUCH_DOWN => self.take.down(f, &texts, x, y, now),
//!             TOUCH_UP => match self.take.up(f, &texts, now) {
//!                 Did::Not | Did::Gone => false,
//!                 did => { did.told(); true }
//!             },
//!             _ => self.take.moved(f, &texts, x, y, now),
//!         }
//!     }
//! }
//! ```
//!
//! For what one writes (a search, a name, a password, a few lines) `Field` does all of that, and the page only says where its words stand
//! (field.rs). A page with several texts that are written and read has them all in one `Take`, as the agent's has: what is written is a
//! `Text::write`, its keys go through `Take::press`, and `Did::put` puts in what was pasted.
//!
//! The application wakes up for it after `due`, draws again while `moving`, and one that draws only what changes finds that in `boxes` and `lives`.
//! Nothing here sets a text anew: a finger measures the one line it is in, once.
mod caret;
mod draw;
mod field;
mod letter;
pub mod letters;
mod lines;
mod take;
#[cfg(test)]
mod tests;
pub use caret::{behind, behind_turns, breath, caret, caret_box, clear, Caret, BEFORE, WIDE};
pub use draw::Ground;
pub use field::{here, here_in_lines, hint, hinted, lines, parts, words, wrap, Field};
pub use lines::{set, Kind, Line, Rule, Text};
pub use take::{Did, Step, Take, Word};
