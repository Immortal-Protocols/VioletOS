//! Which words of an answer have been heard: they are shown as the voice says them, and after a stop they are what stays.
//!
//! The Mac sends an answer's speech in pieces of a sentence or less, each with its words (`voice`: the text, and how long each word
//! is when it is said), and the sound of a piece in many parts, up to four seconds ahead. How much of a piece has been played is
//! known to the sample (voice.rs `Timeline`); how long all of it is only when the last part is there, so until then it is taken
//! from how fast this voice has spoken so far.
//!
//! A Mac from before `voice` sends the text of the whole answer ahead of its sound. Then the words go by that speed alone.
use super::voice::Timeline;
use std::time::{Duration, Instant};

const RATE: f32 = 24_000.;
/// A word is seen this much before it is heard: read and heard are then one.
const AHEAD: f32 = 0.07;
/// What a letter takes to be said, in seconds, before this voice was heard, and what it can be.
const LETTER: f32 = 0.055;
const LETTERS: std::ops::Range<f32> = 0.03..0.11;

struct Piece {
    seg: u32,
    text: String,
    /// Where each word ends in the text, and how much is said by then (in letters).
    words: Vec<(usize, f32)>,
    /// Samples that came, whether that is all of them, and how many were played.
    got: usize,
    whole: bool,
    played: usize,
}

pub struct Said {
    turn: u64,
    pieces: Vec<Piece>,
    letter: f32,
    /// The answer's text from a Mac that does not say which sound is which word; the sound that was played for it.
    text: String,
    loose: std::collections::BTreeMap<u32, usize>,
}
impl Default for Said {
    fn default() -> Said {
        Said { turn: 0, pieces: Vec::new(), letter: LETTER, text: String::new(), loose: Default::default() }
    }
}

/// How long a word is when it is said, in letters: a figure is a word of its own.
fn length(word: &str) -> f32 {
    1. + word.chars().map(|c| if c.is_ascii_digit() { 4. } else if c.is_alphanumeric() { 1. } else { 0.4 }).sum::<f32>()
}
/// The words of a text: where each ends, and how much is said by then.
fn words(text: &str, lengths: &[f32]) -> Vec<(usize, f32)> {
    let (mut out, mut said) = (Vec::new(), 0.);
    for word in text.split_whitespace() {
        said += lengths.get(out.len()).copied().unwrap_or_else(|| length(word));
        let end = word.as_ptr() as usize - text.as_ptr() as usize + word.len();
        out.push((end, said));
    }
    out
}
/// How many of the words have begun (`half`: were heard for more than their half) after `by` of it.
fn begun(all: &[(usize, f32)], by: f32, half: bool) -> usize {
    let mut last = 0.;
    all.iter().take_while(|(_, said)| {
        let from = std::mem::replace(&mut last, *said);
        by > if half { (from + *said) / 2. } else { from }
    }).count()
}
/// Words as they are said: no marks of a page.
fn plain(text: &str) -> String {
    text.replace("**", "").replace('`', "").trim().to_string()
}

impl Said {
    /// Another answer, or none.
    pub fn clear(&mut self) {
        let letter = self.letter;
        *self = Said { letter, ..Said::default() };
    }

    /// A piece of speech is announced: its words, and how long each of them is (none: as long as it is written).
    pub fn piece(&mut self, turn: u64, seg: u32, text: &str, lengths: &[f32]) {
        if turn != self.turn {
            self.clear();
            self.turn = turn;
        }
        if self.pieces.iter().any(|p| p.seg == seg) {
            return;
        }
        // (the one before is all there now)
        if let Some(last) = self.pieces.last_mut() {
            last.whole = true;
        }
        let text = plain(text);
        let words = words(&text, lengths);
        self.pieces.push(Piece { seg, text, words, got: 0, whole: false, played: 0 });
    }
    /// The text so far, from a Mac that does not say which sound is which word.
    pub fn text(&mut self, text: &str) {
        if self.pieces.is_empty() {
            self.text = plain(text);
        }
    }
    /// Sound came for a piece.
    pub fn sound(&mut self, seg: u32, samples: usize) {
        match self.pieces.iter_mut().find(|p| p.seg == seg) {
            Some(p) => p.got += samples,
            None => {
                self.loose.entry(seg).or_insert(0);
            }
        }
    }
    /// The Mac: `seg` was the last piece of this answer.
    pub fn end(&mut self, seg: u32) {
        if let Some(p) = self.pieces.iter_mut().find(|p| p.seg == seg) {
            p.whole = true;
        }
    }

    /// Follow the sound.
    pub fn step(&mut self, sound: &Timeline, now: Instant) {
        let ahead = now + Duration::from_secs_f32(AHEAD);
        for p in &mut self.pieces {
            p.played = p.played.max(sound.played(p.seg, ahead));
            let all = p.words.last().map_or(0., |w| w.1);
            if p.whole && p.played >= p.got && p.got > 0 && all >= 12. {
                // (heard to its end: that is how fast this voice speaks)
                let letter = p.got as f32 / RATE / all;
                self.letter += (letter.clamp(LETTERS.start, LETTERS.end) - self.letter) * 0.25;
                p.got = p.got.max(1);
                p.played = usize::MAX / 2;
            }
        }
        for (seg, played) in &mut self.loose {
            *played = (*played).max(sound.played(*seg, ahead));
        }
    }

    /// All that is known of the answer, and how many of its words have been said, the one that is being said among them.
    pub fn told(&self) -> (String, usize) {
        self.part(false)
    }
    /// What stays after a stop: the words that were heard for more than their half. None: nothing was.
    pub fn heard(&self) -> Option<String> {
        let (text, n) = self.part(true);
        (n > 0).then(|| text.split_whitespace().take(n).collect::<Vec<_>>().join(" "))
    }
    fn part(&self, half: bool) -> (String, usize) {
        if self.pieces.is_empty() {
            let secs = self.loose.values().sum::<usize>() as f32 / RATE;
            let n = if secs > 0. { begun(&words(&self.text, &[]), secs / self.letter, half) } else { 0 };
            return (self.text.clone(), n);
        }
        let (mut n, mut on) = (0, true);
        for p in self.pieces.iter().take_while(|p| p.played > 0) {
            let all = p.words.last().map_or(0., |w| w.1);
            let long = if p.whole { p.got as f32 } else { (p.got as f32).max(all * self.letter * RATE) };
            let by = if p.played >= p.got && p.whole { f32::MAX } else { p.played as f32 / long.max(1.) * all };
            let here = if on { begun(&p.words, by, half) } else { 0 };
            (n, on) = (n + here, here == p.words.len());
        }
        (self.pieces.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" "), n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: Instant, ms: u64) -> Instant {
        t + Duration::from_millis(ms)
    }

    #[test]
    fn the_words_come_with_the_sound() {
        let (mut s, mut line, t) = (Said::default(), Timeline::default(), Instant::now());
        s.piece(3, 40, "Maps was open for two hours.", &[]);
        assert_eq!(s.told(), ("Maps was open for two hours.".into(), 0), "nothing was heard yet, though the text is there");
        // two seconds of sound, there long before they are played
        s.sound(40, 48_000);
        s.piece(3, 41, "I can dim it.", &[]);
        s.sound(41, 24_000);
        line.push(40, 0, 48_000, t, at(t, 2_000));
        line.push(41, 0, 24_000, at(t, 2_000), at(t, 3_000));
        let mut shown: Vec<usize> = Vec::new();
        for ms in (0..3_200).step_by(20) {
            s.step(&line, at(t, ms));
            shown.push(s.told().1);
        }
        assert!(shown.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1), "one word at a time and none goes again: {shown:?}");
        assert_eq!((shown[0], *shown.last().unwrap()), (1, 10));
        // "two" is said in the middle of the first two seconds, not when the text came
        let two = shown.iter().position(|n| *n == 5).unwrap() * 20;
        assert!((1_000..1_500).contains(&two), "{two} ms");
        assert_eq!(s.told().0, "Maps was open for two hours. I can dim it.");
    }

    #[test]
    fn what_stays_after_a_stop_is_what_was_heard() {
        let (mut s, mut line, t) = (Said::default(), Timeline::default(), Instant::now());
        s.piece(1, 7, "One two three four five six", &[4., 4., 6., 5., 5., 4.]);
        s.sound(7, 24_000);
        s.end(7);
        line.push(7, 0, 24_000, t, at(t, 1_000));
        s.step(&line, at(t, 400));
        // (40 % of 28, and a little ahead: "three" has begun and is half said)
        assert_eq!((s.told().1, s.heard().as_deref()), (3, Some("One two three")));
        let mut s = Said::default();
        s.piece(1, 7, "One two three four five six", &[4., 4., 6., 5., 5., 4.]);
        s.sound(7, 24_000);
        s.end(7);
        s.step(&line, at(t, 240));
        assert_eq!((s.told().1, s.heard().as_deref()), (3, Some("One two")), "a word that only began was not heard");
        // another answer begins with nothing
        s.piece(2, 8, "New", &[]);
        assert_eq!((s.told().1, s.heard()), (0, None));
    }

    #[test]
    fn an_older_macs_words_go_by_the_speed_of_the_voice() {
        let (mut s, mut line, t) = (Said::default(), Timeline::default(), Instant::now());
        s.text("Maps was open for two hours with the screen on.");
        assert_eq!(s.told().1, 0);
        s.sound(3, 100);
        line.push(3, 0, 48_000, t, at(t, 2_000));
        s.step(&line, at(t, 1_000));
        let n = s.told().1;
        assert!((3..=6).contains(&n), "{n} words in a second");
    }
}
