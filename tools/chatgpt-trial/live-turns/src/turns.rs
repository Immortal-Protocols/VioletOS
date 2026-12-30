//! Sample-clock turn assembly. Model inference may finish asynchronously.
//! A pause probe is invalidated as soon as speech resumes. Nothing listens
//! until a session is explicitly enabled. Speaker audio is gated until echo
//! cancellation and barge-in are qualified on the phone.
pub const FRAME: usize = 512;
const PREROLL: usize = 10; // 320 ms
const PAUSE: usize = 7; // 224 ms before Smart Turn judges the pause
const FALLBACK: usize = 38; // 1.216 s of uninterrupted quiet if a probe is uncertain/late
const MAX: usize = 16_000 * 20;
#[derive(Debug, PartialEq)]
pub enum Event {
    Started,
    Probe { generation: u64, audio: Vec<f32> },
    Committed(Vec<f32>),
    Discarded,
}
#[derive(Default)]
pub struct Turns {
    enabled: bool,
    audible: bool,
    tail: usize,
    pre: std::collections::VecDeque<[f32; FRAME]>,
    audio: Vec<f32>,
    starts: usize,
    voiced: usize,
    quiet: usize,
    generation: u64,
    probe: Option<u64>,
}
impl Turns {
    pub(crate) fn quiet_frames(&self) -> usize {
        self.quiet
    }
    pub(crate) fn accepts_audio(&self) -> bool {
        self.enabled && !self.audible && self.tail == 0
    }
    pub fn enable(&mut self, on: bool) {
        self.enabled = on;
        self.reset();
    }
    pub fn audible(&mut self, on: bool) {
        if on != self.audible {
            self.reset();
            self.tail = if on { 0 } else { 5 };
        }
        self.audible = on;
    }
    fn reset(&mut self) {
        self.pre.clear();
        self.audio.clear();
        self.starts = 0;
        self.voiced = 0;
        self.quiet = 0;
        self.generation = self.generation.wrapping_add(1);
        self.probe = None;
    }
    pub fn ingest(&mut self, frame: &[f32; FRAME], p: f32) -> Vec<Event> {
        let mut out = Vec::new();
        if !self.enabled || self.audible {
            return out;
        }
        if self.tail > 0 {
            self.tail -= 1;
            return out;
        }
        if !p.is_finite() || frame.iter().any(|x| !x.is_finite()) {
            self.reset();
            out.push(Event::Discarded);
            return out;
        }
        if self.audio.is_empty() {
            self.pre.push_back(*frame);
            if self.pre.len() > PREROLL {
                self.pre.pop_front();
            }
            self.starts = if p >= 0.5 { self.starts + 1 } else { 0 };
            if self.starts < 2 {
                return out;
            }
            self.audio = self.pre.drain(..).flatten().collect();
            self.voiced = self.starts;
            out.push(Event::Started);
        } else {
            self.audio.extend_from_slice(frame);
            if p >= 0.35 {
                self.voiced += 1;
                self.quiet = 0;
                if self.probe.take().is_some() {
                    self.generation = self.generation.wrapping_add(1);
                }
            } else {
                self.quiet += 1;
            }
        }
        if self.audio.len() >= MAX || self.quiet >= FALLBACK {
            if self.voiced >= 8 {
                out.push(Event::Committed(std::mem::take(&mut self.audio)));
            } else {
                out.push(Event::Discarded);
            }
            self.reset();
        } else if self.quiet == PAUSE && self.voiced >= 8 {
            self.generation = self.generation.wrapping_add(1);
            self.probe = Some(self.generation);
            out.push(Event::Probe {
                generation: self.generation,
                audio: self.audio[self.audio.len().saturating_sub(128_000)..].to_vec(),
            });
        }
        out
    }
    pub fn decision(&mut self, generation: u64, p: f32) -> Option<Event> {
        if !self.enabled
            || self.audible
            || self.probe != Some(generation)
            || self.quiet < PAUSE
            || !p.is_finite()
        {
            return None;
        }
        self.probe = None;
        if p < 0.5 {
            return None;
        }
        let audio = std::mem::take(&mut self.audio);
        self.reset();
        Some(Event::Committed(audio))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn feed(t: &mut Turns, n: usize, p: f32) -> Vec<Event> {
        (0..n).flat_map(|_| t.ingest(&[0.1; FRAME], p)).collect()
    }
    fn probe(t: &mut Turns) -> u64 {
        let e = feed(t, 7, 0.);
        e.into_iter()
            .find_map(|e| match e {
                Event::Probe { generation, .. } => Some(generation),
                _ => None,
            })
            .unwrap()
    }
    #[test]
    fn explicit_start_is_required_and_silence_never_creates_a_turn() {
        let mut t = Turns::default();
        assert!(feed(&mut t, 20, 1.).is_empty());
        t.enable(true);
        assert!(feed(&mut t, 50, 0.).is_empty());
    }
    #[test]
    fn a_short_pause_is_only_committed_when_the_model_agrees() {
        let mut t = Turns::default();
        t.enable(true);
        feed(&mut t, 10, 0.9);
        let g = probe(&mut t);
        assert_eq!(t.quiet_frames(), PAUSE);
        assert!(t.decision(g, 0.2).is_none());
        let events = feed(&mut t, 31, 0.);
        assert!(events.iter().any(|e| matches!(e, Event::Committed(_))));
    }
    #[test]
    fn resumed_speech_invalidates_a_late_model_result() {
        let mut t = Turns::default();
        t.enable(true);
        feed(&mut t, 10, 0.9);
        let g = probe(&mut t);
        feed(&mut t, 3, 0.9);
        assert!(t.decision(g, 0.99).is_none());
        let next = probe(&mut t);
        assert_ne!(g, next);
        assert!(matches!(t.decision(next, 0.99), Some(Event::Committed(_))));
    }
    #[test]
    fn own_speech_and_stop_discard_capture_and_old_decisions() {
        let mut t = Turns::default();
        t.enable(true);
        feed(&mut t, 10, 0.9);
        let g = probe(&mut t);
        t.audible(true);
        assert!(feed(&mut t, 50, 1.).is_empty());
        assert!(t.decision(g, 1.).is_none());
        t.audible(false);
        assert!(feed(&mut t, 5, 1.).is_empty());
        feed(&mut t, 10, 1.);
        let g = probe(&mut t);
        t.enable(false);
        assert!(t.decision(g, 1.).is_none());
    }
    #[test]
    fn a_click_is_discarded_and_nan_is_never_sent() {
        let mut t = Turns::default();
        t.enable(true);
        feed(&mut t, 2, 0.9);
        assert!(feed(&mut t, 38, 0.)
            .iter()
            .all(|e| !matches!(e, Event::Committed(_))));
        assert_eq!(t.ingest(&[f32::NAN; FRAME], 0.5), vec![Event::Discarded]);
    }
}
