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
mod tests {
    use crate::{tests::connected_agent, voice, Agent};
    use serde_json::{json, Value};
    use std::sync::mpsc::Receiver;
    use std::time::{Duration, Instant};

    struct Seg {
        id: u32,
        text: &'static str,
        /// Samples it has when all of it is made, that were sent, and that were played as the phone says.
        all: usize,
        sent: usize,
        base: usize,
        played: usize,
    }
    /// Violet Agent 31 as far as it matters here: what it does with a written question (AgentModel.swift, speaker.py).
    struct Mac31 {
        a: Agent,
        heard: Receiver<voice::Speech>,
        now: Instant,
        /// The question that is being answered, and since when.
        asks: Option<(Value, Instant)>,
        segs: Vec<Seg>,
        first: u32,
        /// The first so many reports of the phone get lost on the way.
        loses: usize,
        reports: usize,
        interrupted: bool,
        /// What the phone's player still has to play.
        playing: Vec<(u32, usize)>,
        /// Something was heard.
        sounded: bool,
    }
    const ANSWER: [&str; 3] = ["You have dinner with Mara at eight.", "It is at Quay 12, ten minutes on foot.", "Nothing else is on today."];
    const AHEAD: usize = 4 * 24_000;

    impl Mac31 {
        fn new() -> Mac31 {
            let (mut a, ..) = connected_agent();
            let (tx, heard) = std::sync::mpsc::channel();
            a.speech = tx;
            a.focused = true;
            a.on_json(json!({"t": "hello", "name": "MacBook Pro", "typed_status": true}));
            a.told.clear();
            Mac31 { a, heard, now: Instant::now(), asks: None, segs: Vec::new(), first: 1, loses: 0, reports: 0, interrupted: false, playing: Vec::new(), sounded: false }
        }
        fn says(&mut self, mut v: Value) {
            if let (Some((ask, _)), true) = (&self.asks, v["t"] != "typed_status") {
                (v["message_id"], v["conversation_id"]) = (ask["message_id"].clone(), ask["conversation_id"].clone());
            }
            self.a.on_json(v);
        }
        fn ends(&mut self, error: &str) {
            let (ask, _) = self.asks.take().unwrap();
            self.segs.clear();
            self.a.on_json(json!({"t": "typed_status", "message_id": ask["message_id"], "conversation_id": ask["conversation_id"], "status": "error", "error": error}));
        }
        fn hears(&mut self, v: Value) {
            match v["t"].as_str().unwrap_or("") {
                "typed" if self.asks.is_none() => {
                    self.a.on_json(json!({"t": "typed_status", "message_id": v["message_id"], "conversation_id": v["conversation_id"], "status": "accepted"}));
                    self.asks = Some((v, self.now));
                    self.says(json!({"t": "state", "state": "thinking"}));
                    self.says(json!({"t": "transcript", "who": "user", "text": "", "final": true}));
                    for n in 1..=ANSWER.len() {
                        self.says(json!({"t": "transcript", "who": "agent", "text": ANSWER[..n].join(" "), "final": false}));
                    }
                    self.says(json!({"t": "state", "state": "speaking", "origin": "phone_text"}));
                    self.segs = ANSWER.iter().enumerate().map(|(n, t)| Seg { id: self.first + n as u32, text: t, all: 24_000 * (2 + n), sent: 0, base: 0, played: 0 }).collect();
                    self.first += ANSWER.len() as u32;
                }
                "audio_report" if v["msg"]["type"] == "played" => {
                    self.reports += 1;
                    if self.reports <= self.loses {
                        return;
                    }
                    let (seg, n, done) = (v["msg"]["seg"].as_u64().unwrap_or(0) as u32, v["msg"]["samples"].as_u64().unwrap_or(0) as usize, v["msg"]["done"] == true);
                    if let Some(s) = self.segs.iter_mut().find(|s| s.id == seg) {
                        s.base += if done { n } else { 0 };
                        s.played = (s.base + if done { 0 } else { n }).min(s.sent);
                    }
                }
                // (whatever is stopped, this Mac ends the answer)
                _ if v["t"] == "stop" || v["msg"]["type"] == "stopped" => {
                    self.interrupted = true;
                    if self.asks.is_some() {
                        self.ends("Reply interrupted. Please send again.");
                    }
                }
                _ => {}
            }
        }
        /// A tenth of a second goes by at both ends.
        fn goes_on(&mut self) {
            self.now += Duration::from_millis(100);
            for v in std::mem::take(&mut self.a.told) {
                self.hears(v);
            }
            // half a second of speech in a tenth, never more than four seconds ahead of what was played
            for _ in 0..4 {
                let ahead: usize = self.segs.iter().map(|s| s.sent - s.played).sum();
                let Some(s) = self.segs.iter_mut().find(|s| s.sent < s.all).filter(|_| ahead < AHEAD) else { break };
                let n = 3_000.min(s.all - s.sent);
                s.sent += n;
                let record = [&[0x24][..], &s.id.to_le_bytes(), &vec![0x55; n]].concat();
                self.a.on_record(&record);
            }
            if self.asks.is_some() && !self.segs.is_empty() && self.segs.iter().all(|s| s.sent == s.all && s.played >= s.sent) {
                let text = self.segs.iter().map(|s| s.text).collect::<Vec<_>>().join(" ");
                self.says(json!({"t": "transcript", "who": "agent", "text": text, "final": true}));
                self.says(json!({"t": "state", "state": "listening"}));
                self.asks = None;
                self.segs.clear();
            } else if self.asks.as_ref().is_some_and(|(_, at)| self.now.duration_since(*at) >= Duration::from_secs(180)) {
                self.ends("Reply timed out. Please send again.");
            }
            // the phone's player: it plays what it has, and stops when it is told to
            for said in self.heard.try_iter().collect::<Vec<_>>() {
                match said {
                    voice::Speech::Pcm(seg, pcm) => {
                        self.sounded = true;
                        self.playing.push((seg, pcm.len() / 2));
                    }
                    voice::Speech::Control(kind, _) if kind == "stop" => {
                        let seg = self.playing.first().map_or(-1, |p| i64::from(p.0));
                        self.playing.clear();
                        self.a.player_says(&format!("{{\"type\":\"stopped\",\"seg\":{seg},\"samples\":0}}"));
                    }
                    voice::Speech::Control(..) => {}
                }
            }
            if !self.playing.is_empty() {
                let (seg, n) = self.playing.remove(0);
                self.a.player_says(&format!("{{\"type\":\"played\",\"seg\":{seg},\"samples\":{n},\"done\":true}}"));
            }
            self.a.speech_unheard(self.now);
        }
        /// So many tenths of a second until the question has its answer, or an error.
        fn until_answered(&mut self) -> usize {
            (1..2_000).find(|_| {
                self.goes_on();
                !self.a.answering()
            }).expect("it ends")
        }
        fn last(&self) -> (bool, String) {
            self.a.lines.last().cloned().unwrap()
        }
    }

    /// The answer to a written question is there as soon as it is made, though its Mac waits for it to be played; and it is not played.
    #[test]
    fn a_written_question_is_answered_by_the_mac_people_have() {
        let _look = crate::faceplate::studio();
        let mut m = Mac31::new();
        m.a.submit_handoff("What is on today?".into());
        let took = m.until_answered();
        assert_eq!((m.last(), m.a.chat.error.as_str()), ((false, ANSWER.join(" ")), ""));
        assert!(took < 30, "{took} tenths of a second for nine seconds of speech");
        assert!(!m.sounded, "nothing of it is heard");
        // and so is the next one: the Mac did not have to begin anew
        m.a.submit_handoff("And tomorrow?".into());
        assert!(m.until_answered() < 30 && m.a.lines.len() == 4 && !m.interrupted);
    }

    /// One word of it that got lost keeps nobody waiting for three minutes.
    #[test]
    fn a_word_lost_on_the_way_is_said_again() {
        let _look = crate::faceplate::studio();
        for loses in [1, 7, 40] {
            let mut m = Mac31::new();
            m.loses = loses;
            m.a.submit_handoff("What is on today?".into());
            let took = m.until_answered();
            assert_eq!(m.last(), (false, ANSWER.join(" ")), "{loses} lost");
            assert!(took < 150, "{loses} lost: {took} tenths of a second");
        }
        // once it is there nothing more is said of it
        let mut m = Mac31::new();
        m.a.submit_handoff("What is on today?".into());
        m.until_answered();
        let said = m.reports;
        for _ in 0..100 {
            m.goes_on();
        }
        assert_eq!(m.reports, said);
    }

    /// Being quiet is not stopping, and this Mac does not know the difference: it is not asked to be quiet while it answers something
    /// that was written.
    #[test]
    fn writing_while_one_talks_does_not_take_the_answer_away() {
        let _look = crate::faceplate::studio();
        let mut m = Mac31::new();
        m.a.submit_handoff("What is on today?".into());
        for _ in 0..3 {
            m.goes_on();
        }
        // one talks for a moment, and goes back to the keyboard
        m.a.handle_agent_cmd("talk");
        for _ in 0..4 {
            m.goes_on();
        }
        assert!(m.sounded && m.a.answering());
        m.a.type_here();
        m.until_answered();
        assert_eq!((m.last(), m.interrupted, m.a.chat.error.as_str()), ((false, ANSWER.join(" ")), false, ""));
        // stopped, it is stopped
        m.a.submit_handoff("And tomorrow?".into());
        m.goes_on();
        m.a.stop_all();
        m.goes_on();
        assert!(m.interrupted && !m.a.answering() && m.a.chat.error.is_empty(), "{:?}", m.a.chat.error);
    }

    /// Who talks hears it, and the phone's player says how far it is: nothing is said for it here.
    #[test]
    fn what_is_heard_is_told_by_the_player() {
        let _look = crate::faceplate::studio();
        let mut m = Mac31::new();
        m.a.handle_agent_cmd("talk");
        m.a.told.clear();
        m.a.on_record(&[&[0x24][..], &9u32.to_le_bytes(), &[0x55; 480]].concat());
        assert!(matches!(m.heard.try_recv(), Ok(voice::Speech::Pcm(9, pcm)) if pcm.len() == 960));
        m.a.speech_unheard(Instant::now() + Duration::from_secs(9));
        assert!(m.a.told.iter().all(|v| v["t"] != "audio_report"), "{:?}", m.a.told);
    }
}
