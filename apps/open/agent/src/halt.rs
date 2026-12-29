//! Stop. What belongs to an answer that was stopped is not seen, heard or done any more, however late it arrives.
//!
//! Every answer has a number, `turn`, which the Mac sends with all that is of it: its state, its words, what it does on this
//! phone, and which pieces of speech are its own (`voice`). A stop goes to the Mac with the newest number this phone knows; from
//! that moment nothing of an answer is taken, until the Mac says how far the stop reaches (`stopped`). After that the numbers
//! tell: up to there nothing counts, what is later is new. A stop the Mac does not answer to goes out again.
//!
//! To be quiet is less than to stop: only what is said aloud ends, and an answer that is being written goes on.
//!
//! A Mac from before the numbers says of nothing whose it is, and sends speech up to four seconds ahead. There the gate stays shut
//! until something comes that can only be new: for the sound the Mac's own "stop" for the player (what was sent before it is
//! older), for the words something the owner said or sent since, and for both that nothing has come for a while.
use serde_json::Value;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Nothing of the stopped answer has come for this long: it has ended.
const QUIET: Duration = Duration::from_secs(3);
/// The Mac did not say that it stopped: it is told once more after this long.
const AGAIN: Duration = Duration::from_secs(1);
/// So many pieces of speech are remembered: an answer rarely has more.
const PIECES: usize = 64;

#[derive(Default)]
pub struct Halt {
    /// The newest answer the Mac told of, up to which one they are stopped, and up to which one nothing is said aloud.
    turn: u64,
    stopped: u64,
    hushed: u64,
    /// Whose a piece of speech is, the newest last.
    pieces: VecDeque<(u32, u64)>,
    /// The gate for sound and the one for words are shut; since when, or since something was turned away.
    sound: Option<Instant>,
    words: Option<Instant>,
    /// When the Mac was last told to stop, while it has not answered.
    told: Option<Instant>,
    /// This Mac numbers its answers.
    numbered: bool,
}

impl Halt {
    /// Everything up to now ends. The number of the newest answer, for the Mac (0: it told of none).
    pub fn stop(&mut self, now: Instant) -> u64 {
        (self.stopped, self.hushed) = (self.turn, self.turn);
        (self.sound, self.words, self.told) = (Some(now), Some(now), Some(now));
        self.turn
    }
    /// Only what is said aloud ends.
    pub fn hush(&mut self, now: Instant) {
        self.hushed = self.turn;
        self.sound = Some(now);
    }

    /// The Mac's hello: it numbers its answers.
    pub fn numbers(&mut self) {
        self.numbered = true;
    }
    /// The Mac: nothing up to the answer `turn` goes on, and nothing up to `voice` is said any more.
    pub fn confirmed(&mut self, turn: Option<u64>, voice: Option<u64>) {
        self.numbered = true;
        if let Some(turn) = turn {
            self.stopped = self.stopped.max(turn);
            (self.words, self.told) = (None, None);
        }
        if let Some(voice) = voice.max(turn) {
            self.hushed = self.hushed.max(voice);
            self.turn = self.turn.max(voice);
            self.sound = None;
        }
    }

    /// Something of an answer came: its state, its words, or something it wants done here. False: it is of one that was stopped.
    pub fn takes(&mut self, v: &Value, now: Instant) -> bool {
        if let Some(shut) = &mut self.words {
            *shut = now;
            return false;
        }
        let Some(turn) = v["turn"].as_u64() else { return true };
        self.numbered = true;
        if turn <= self.stopped {
            return false;
        }
        self.turn = self.turn.max(turn);
        true
    }

    /// The owner's own words have the number of the answer to them.
    pub fn saw(&mut self, v: &Value) {
        if let Some(turn) = v["turn"].as_u64() {
            self.numbered = true;
            self.turn = self.turn.max(turn);
        }
    }

    /// The Mac: this piece of speech is of that answer. False when nobody is to hear it.
    pub fn voice(&mut self, seg: u32, turn: u64) -> bool {
        self.numbered = true;
        self.pieces.retain(|p| p.0 != seg);
        if self.pieces.len() >= PIECES {
            self.pieces.pop_front();
        }
        self.pieces.push_back((seg, turn));
        if turn > self.stopped && self.words.is_none() {
            self.turn = self.turn.max(turn);
        }
        turn > self.hushed
    }

    /// Sound came for a piece of speech. False: nobody is to hear it.
    pub fn sounds(&mut self, seg: u32, now: Instant) -> bool {
        if let Some(shut) = &mut self.sound {
            *shut = now;
            return false;
        }
        self.pieces.iter().rev().find(|p| p.0 == seg).is_none_or(|p| p.1 > self.hushed)
    }

    /// The Mac stopped its player, or is asked to read something out: what it sends from here on is not of the answer that was
    /// stopped. (One that numbers says so itself.)
    pub fn new_sound(&mut self) {
        if !self.numbered {
            self.sound = None;
        }
    }

    /// The owner said or sent something: what comes now answers that.
    pub fn asked(&mut self) {
        if !self.numbered {
            self.words = None;
        }
    }

    /// Once a pass: a gate nothing came to for a while opens again (an old Mac may have had nothing to stop). Some: the Mac has
    /// not answered to the stop of this answer, and is told of it once more.
    pub fn step(&mut self, now: Instant) -> Option<u64> {
        for gate in [&mut self.sound, &mut self.words] {
            if gate.is_some_and(|at| now.saturating_duration_since(at) >= QUIET) {
                *gate = None;
            }
        }
        self.told = self.told.filter(|_| self.numbered && self.words.is_some());
        let again = self.told.is_some_and(|at| now.saturating_duration_since(at) >= AGAIN);
        if again {
            self.told = Some(now);
        }
        again.then_some(self.stopped)
    }

    /// This Mac numbers its answers, and knows quiet from stopped.
    pub fn tells(&self) -> bool {
        self.numbered
    }
    /// The gate is shut: a stop is on its way.
    pub fn shut(&self) -> bool {
        self.words.is_some()
    }
    /// The same for the sound.
    pub fn silent(&self) -> bool {
        self.sound.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(t: Instant, ms: u64) -> Instant {
        t + Duration::from_millis(ms)
    }

    #[test]
    fn nothing_of_a_stopped_answer_comes_through_however_late() {
        let (mut h, t) = (Halt::default(), Instant::now());
        assert!(h.takes(&json!({"t": "state", "state": "thinking", "turn": 7}), t));
        assert!(h.voice(20, 7) && h.sounds(20, t));
        assert_eq!(h.stop(at(t, 10)), 7);
        // before the Mac has heard of it: nothing at all is taken, whatever number it has
        for turn in [7, 8] {
            assert!(!h.takes(&json!({"turn": turn}), at(t, 20)));
        }
        assert!(!h.sounds(20, at(t, 30)) && !h.sounds(21, at(t, 30)));
        // it had begun another one meanwhile: that is stopped, too
        h.confirmed(Some(8), None);
        assert!(!h.voice(22, 8), "its next piece is announced and is not to be heard");
        for ms in [100, 2_000, 60_000] {
            assert!(!h.sounds(20, at(t, ms)) && !h.sounds(22, at(t, ms)) && !h.takes(&json!({"turn": 8}), at(t, ms)), "{ms} ms later");
        }
        // what comes next is new
        assert!(h.takes(&json!({"t": "state", "state": "thinking", "turn": 9}), at(t, 300)));
        assert!(h.voice(23, 9) && h.sounds(23, at(t, 400)));
        assert_eq!(h.stop(at(t, 500)), 9);
    }

    #[test]
    fn an_older_mac_is_told_apart_by_what_can_only_be_new() {
        let (mut h, t) = (Halt::default(), Instant::now());
        assert!(h.takes(&json!({"t": "state", "state": "speaking"}), t) && h.sounds(5, t));
        assert_eq!(h.stop(t), 0);
        // four seconds of speech were on their way
        for ms in (0..2_000).step_by(80) {
            assert!(!h.sounds(5, at(t, ms)), "{ms}");
        }
        assert!(!h.takes(&json!({"t": "transcript", "who": "agent", "final": true}), at(t, 1_000)), "nor the whole text of what was not said");
        // its player's stop: what is sent after that is of something else
        h.new_sound();
        assert!(h.sounds(9, at(t, 2_100)));
        // its words only once the owner said something
        assert!(!h.takes(&json!({"t": "state", "state": "thinking"}), at(t, 2_200)));
        h.asked();
        assert!(h.takes(&json!({"t": "state", "state": "thinking"}), at(t, 2_300)));
    }

    #[test]
    fn quiet_is_less_than_stopped() {
        let (mut h, t) = (Halt::default(), Instant::now());
        assert!(h.takes(&json!({"turn": 3}), t) && h.voice(30, 3) && h.sounds(30, t));
        h.hush(t);
        assert!(!h.sounds(30, t) && h.takes(&json!({"t": "transcript", "turn": 3}), t), "its words go on, unheard");
        h.confirmed(None, Some(3));
        assert!(!h.voice(31, 3) && !h.sounds(31, t) && !h.sounds(30, t), "also what is only said now");
        assert!(h.takes(&json!({"turn": 3}), t));
        assert!(h.voice(32, 4) && h.sounds(32, t), "what is read out next is heard");
    }

    #[test]
    fn a_stop_nobody_answers_to_goes_out_again() {
        let (mut h, t) = (Halt::default(), Instant::now());
        h.takes(&json!({"turn": 5}), t);
        h.stop(t);
        assert_eq!((h.step(at(t, 900)), h.step(at(t, 1_010)), h.step(at(t, 1_500)), h.step(at(t, 2_020))), (None, Some(5), None, Some(5)));
        h.confirmed(Some(5), None);
        assert_eq!(h.step(at(t, 9_000)), None);
        // (a Mac from before the numbers would stop what is new by then)
        let mut h = Halt::default();
        h.stop(t);
        assert_eq!(h.step(at(t, 1_500)), None);
    }

    #[test]
    fn a_gate_nothing_comes_to_opens_again() {
        let (mut h, t) = (Halt::default(), Instant::now());
        h.stop(t);
        assert!(!h.takes(&json!({}), at(t, 2_500)));
        h.step(at(t, 4_000));
        assert!(h.shut(), "something came a moment ago");
        h.step(at(t, 5_600));
        assert!(!h.shut() && h.takes(&json!({}), at(t, 5_700)) && h.sounds(1, at(t, 5_700)));
    }
}
