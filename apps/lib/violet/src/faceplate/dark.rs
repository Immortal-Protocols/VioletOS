//! The one scale of dark. Everything of the system that is dark is made of these five steps and three inks: the liquid at the
//! top, the agent, Home, Settings, pop-ups, the keyboard.
//!
//! 25 December, the owner, with the phone in the hand: "the dark grey is much lighter on the phone for these in the agent and
//! liquid design, make sure they look more alike". There were six greys (#1c1c1c, #2b2b2b, #2c2c2c, #383838, #474747, #5c5c5c), each
//! part had its own, and a phone's glass, lit from behind, shows dark greys lighter than a Mac does. So each step is a little
//! darker than it was drawn, and there is one of each.
use crate::Color;

/// The liquid at the top on every page, the control center, the agent's page.
pub const BLACK: Color = 0xFF00_0000;
/// Boxes, the field, tiles, sheets and pop-ups that stand on black.
pub const BOX: Color = 0xFF17_1717;
/// Keys and chips, on black and on a box.
pub const KEY: Color = 0xFF23_2323;
/// A key under a finger; an empty slot.
pub const DOWN: Color = 0xFF30_3030;
/// The white key, and under a finger.
pub const WHITE: Color = 0xFFFF_FFFF;
pub const WHITE_DOWN: Color = 0xFFD9_D9D9;

/// What is written: names and words, what stands behind them, a hint.
pub const WORDS: Color = 0xFFEC_ECEC;
pub const SECOND: Color = 0xFF9A_9A9A;
pub const HINT: Color = 0xFF73_7373;

/// The line along the edge of something black that lies on a dark page: white, so much of it, one device pixel wide.
pub const EDGE: f32 = 0.09;
