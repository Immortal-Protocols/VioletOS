//! Speech that came and that nobody is to hear: the Mac is told that it is over all the same.
//!
//! A message that was written is answered in writing (`allow_incoming_speech`), but the Mac may not know that. Violet Agent 31, the
//! one people have, says every answer aloud whoever asked for it, and there an answer is over when the phone has said that it played
//! all of it (companion/mac/voice/violet_voice/speaker.py): it makes four seconds of speech ahead, waits for word of them, and only
//! after the last one sends the answer itself. So a written question was answered after two seconds, nothing of it ever came, after
//! three minutes it said "Reply timed out", and the Mac forgot what had been said (26 December, the owner: "the agent doesn't really
//! work"). What is thrown away here counts as played at once, so the answer is there as soon as it is written.
//!
//! A word of that can get lost on the way, and then the answer would hang on it. While it is still waited for, everything is said
//! again after a while, as more than there can be: the Mac takes no more of it than it sent.
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Said again when nothing came for so long, and so often at the most: that is two minutes, and the Mac gives up after three.
const AGAIN: Duration = Duration::from_secs(2);
const OFTEN: u32 = 60;
/// More samples than a piece of speech can have: ten minutes of them.
pub const ALL: usize = 24_000 * 600;
/// An answer has more pieces than this only when it is very long, and then the first ones are over.
const PIECES: usize = 24;

#[derive(Default)]
pub struct Unheard {
    /// The pieces of speech that were thrown away since the last answer was there, and when that was last said.
    pieces: Vec<u32>,
    said: Option<Instant>,
    times: u32,
}

fn played(seg: u32, samples: usize) -> Value {
    json!({"t": "audio_report", "msg": {"type": "played", "seg": seg, "samples": samples, "done": true}})
}

impl Unheard {
    /// `samples` of the piece `seg` came and are not played: what the Mac is told.
    pub fn came(&mut self, seg: u32, samples: usize, now: Instant) -> Value {
        if !self.pieces.contains(&seg) {
            self.pieces.push(seg);
            let over = self.pieces.len().saturating_sub(PIECES);
            self.pieces.drain(..over);
        }
        (self.said, self.times) = (Some(now), 0);
        played(seg, samples)
    }
    /// Once a pass. `waits`: a written question has no answer yet.
    pub fn step(&mut self, waits: bool, now: Instant) -> Vec<Value> {
        if !waits {
            *self = Unheard::default();
        }
        if self.times >= OFTEN || self.said.is_none_or(|at| now.saturating_duration_since(at) < AGAIN) {
            return Vec::new();
        }
        (self.said, self.times) = (Some(now), self.times + 1);
        self.pieces.iter().map(|seg| played(*seg, ALL)).collect()
    }
}

#[cfg(test)]
mod tests;
