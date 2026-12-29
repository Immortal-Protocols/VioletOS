//! Stop stops: from the touch on there is no sound, no word and no work of the answer, whatever is still on its way, and what
//! comes next is heard and seen again. Each case with a Mac that numbers its answers and with one from before that.
use super::*;
use crate::tests::{connected_agent, drain_json};
use crate::voice::Speech;
use serde_json::{json, Value};
use std::sync::mpsc::Receiver;

struct Talk {
    a: Agent,
    sent: Receiver<Vec<u8>>,
    mac: crate::secure::Session,
    speaker: Receiver<Speech>,
    numbers: bool,
}

/// What the player was given: samples, or a word.
#[derive(Debug, PartialEq)]
enum Gave {
    Sound(u32),
    Word(String),
}

impl Talk {
    fn new(numbers: bool) -> Talk {
        let (mut a, sent, mac, ..) = connected_agent();
        let (speech, speaker) = std::sync::mpsc::channel();
        a.speech = speech;
        a.focused = true;
        a.on_json(json!({"t": "hello", "name": "MacBook Air", "typed_status": true, "work": u8::from(numbers), "turns": u8::from(numbers)}));
        a.handle_agent_cmd("talk");
        let mut t = Talk { a, sent, mac, speaker, numbers };
        t.gave();
        t.sent("");
        t
    }
    fn both() -> [Talk; 2] {
        [Talk::new(true), Talk::new(false)]
    }
    /// The Mac says something of the answer `turn`; one that does not number says it without.
    fn says(&mut self, turn: u64, mut v: Value) {
        if self.numbers {
            v["turn"] = turn.into();
        }
        self.a.on_json(v);
    }
    /// It speaks: the words of a piece, then its sound (a second of it).
    fn speaks(&mut self, turn: u64, seg: u32, text: &str) {
        if self.numbers {
            self.a.on_json(json!({"t": "voice", "turn": turn, "seg": seg, "text": text}));
        }
        self.sound(seg);
    }
    fn sound(&mut self, seg: u32) {
        let body: Vec<u8> = [0x24u8].into_iter().chain(seg.to_le_bytes()).chain(std::iter::repeat_n(0x5a, 24_000)).collect();
        self.a.on_record(&body);
    }
    /// An answer that is being said: the question, the text of it, and the first of its sound, heard for `ms`.
    fn answer(&mut self, turn: u64, seg: u32, ms: u64) {
        self.says(turn, json!({"t": "transcript", "who": "user", "text": "Why is my battery low?", "final": true}));
        self.says(turn, json!({"t": "state", "state": "thinking"}));
        self.says(turn, json!({"t": "transcript", "who": "agent", "text": "Maps was open for two hours. I can dim it.", "final": false}));
        self.says(turn, json!({"t": "state", "state": "speaking", "origin": "phone"}));
        self.speaks(turn, seg, "Maps was open for two hours.");
        let now = Instant::now();
        let start = now.checked_sub(Duration::from_millis(ms)).unwrap();
        self.a.line.lock().unwrap().push(seg, 0, 24_000, start, start + Duration::from_secs(1));
        self.a.follow_voice(now);
        self.a.speaking = true;
    }
    fn gave(&mut self) -> Vec<Gave> {
        self.speaker.try_iter().map(|s| match s {
            Speech::Pcm(seg, _) => Gave::Sound(seg),
            Speech::Control(word, _) => Gave::Word(word),
        }).collect()
    }
    fn sent(&mut self, kind: &str) -> Vec<Value> {
        drain_json(&self.sent, &mut self.mac).into_iter().filter(|m| m["t"] == kind).collect()
    }
    fn quiet(&self) -> bool {
        let a = &self.a;
        !a.speaking && a.partial.is_none() && a.activity == Activity::Listening && !a.answers()
    }
    /// The Mac has heard of the stop: it says how far it reached, or its player stops.
    fn stops(&mut self, turn: u64) {
        if self.numbers {
            self.a.on_json(json!({"t": "stopped", "turn": turn}));
        }
        self.a.on_json(json!({"t": "audio", "ctl": {"type": "stop"}}));
        self.gave();
    }
}

#[test]
fn what_she_says_ends_with_the_touch_and_does_not_come_back() {
    let _look = crate::faceplate::studio();
    for mut t in Talk::both() {
        t.answer(4, 30, 600);
        assert!(t.gave().contains(&Gave::Sound(30)) && t.a.answers());
        t.a.stop_all();
        assert_eq!(t.gave(), [Gave::Word("stop".into())], "the player is stopped, before anything else");
        assert!(t.quiet());
        let stop = t.sent("stop");
        assert_eq!((stop.len(), stop[0]["answer"].as_bool(), stop[0]["turn"].as_u64()), (1, Some(true), t.numbers.then_some(4)));
        // what was heard stays in the talk, and only that
        let last = t.a.lines.last().unwrap().clone();
        assert!(!last.0 && "Maps was open for two hours.".starts_with(&last.1) && last.1.starts_with("Maps was"), "{last:?}");
        // four seconds of speech were on their way, and the text of all of it
        for _ in 0..4 {
            t.sound(30);
            t.speaks(4, 31, "I can dim it.");
            t.says(4, json!({"t": "state", "state": "speaking", "origin": "phone"}));
            t.says(4, json!({"t": "transcript", "who": "agent", "text": "Maps was open for two hours. I can dim it. Shall", "final": false}));
            assert!(t.gave().is_empty() && t.quiet(), "nothing of it is heard or seen again");
        }
        t.says(4, json!({"t": "transcript", "who": "agent", "text": "Maps was open for two hours. I can dim it. Shall I?", "final": true}));
        assert_eq!(t.a.lines.last(), Some(&last), "nor written down");
        // it still listens
        assert!(t.a.home_session && !t.a.muted);
        // and the next answer is said
        t.stops(4);
        t.says(5, json!({"t": "transcript", "who": "user", "text": "Then dim it", "final": true}));
        t.says(5, json!({"t": "state", "state": "speaking", "origin": "phone"}));
        t.speaks(5, 40, "It is dimmer now.");
        assert_eq!(t.gave(), [Gave::Sound(40)], "numbers: {}", t.numbers);
        assert!(t.a.activity == Activity::Speaking);
    }
}

#[test]
fn an_answer_that_is_only_thought_about_ends_too() {
    let _look = crate::faceplate::studio();
    for mut t in Talk::both() {
        t.says(8, json!({"t": "transcript", "who": "user", "text": "Plan my week", "final": true}));
        t.says(8, json!({"t": "state", "state": "thinking"}));
        assert!(t.a.answers());
        let lines = t.a.lines.len();
        t.a.stop_all();
        assert!(t.quiet() && t.a.lines.len() == lines, "nothing was said, so nothing is written down");
        // it reports what it does, and then has the answer all the same
        t.says(8, json!({"t": "state", "state": "thinking", "detail": "Reading your calendar"}));
        t.says(8, json!({"t": "transcript", "who": "agent", "text": "On Monday", "final": false}));
        t.speaks(8, 50, "On Monday you have two calls.");
        t.says(8, json!({"t": "transcript", "who": "agent", "text": "On Monday you have two calls.", "final": true}));
        assert!(t.quiet() && t.a.lines.len() == lines && t.gave() == [Gave::Word("stop".into())], "numbers: {}", t.numbers);
        assert!(t.a.home_session, "the talk goes on: only the answer ended");
    }
}

#[test]
fn what_she_does_on_the_phone_ends_and_nothing_more_is_done() {
    let _look = crate::faceplate::studio();
    for mut t in Talk::both() {
        t.says(2, json!({"t": "state", "state": "thinking"}));
        // she is in the middle of something: whoever does it asks whether it still counts
        let asked = t.a.phone_epoch.load(std::sync::atomic::Ordering::Relaxed);
        t.a.stop_all();
        assert!(t.a.phone_epoch.load(std::sync::atomic::Ordering::Relaxed) != asked && asked >= t.a.phone_since, "it is told that it does not");
        t.sent("");
        // and the next thing she wants to do is not done
        t.says(2, json!({"t": "phone", "id": 9, "action": "gesture", "args": {"points": [[10, 10]]}}));
        assert_eq!(t.sent("phone_result"), [json!({"t": "phone_result", "id": 9, "result": {"status": "stopped_by_owner"}})], "numbers: {}", t.numbers);
    }
}

#[test]
fn a_written_answer_stops_where_it_is() {
    let _look = crate::faceplate::studio();
    for mut t in Talk::both() {
        t.a.end_voice_session(false);
        t.a.lines.clear();
        let id = t.a.chat.enqueue("Why is my battery low?".into()).unwrap();
        t.a.say_line(true, "Why is my battery low?".into());
        let scope = t.a.chat.conversation.clone();
        let of = |v: Value| {
            let mut v = v;
            (v["conversation_id"], v["message_id"]) = (scope.as_str().into(), id.as_str().into());
            v
        };
        t.says(3, of(json!({"t": "typed_status", "status": "accepted"})));
        t.says(3, of(json!({"t": "state", "state": "thinking"})));
        t.says(3, of(json!({"t": "transcript", "who": "agent", "text": "Maps was open for", "final": false})));
        assert_eq!(t.a.partial.as_deref(), Some("Maps was open for"));
        t.a.stop_work();
        let lines = t.a.lines.clone();
        assert_eq!(lines[1..], [(false, "Maps was open for".to_string()), (false, "Stopped.".to_string())]);
        for more in ["Maps was open for two", "Maps was open for two hours"] {
            t.says(3, of(json!({"t": "transcript", "who": "agent", "text": more, "final": false})));
            t.says(3, of(json!({"t": "state", "state": "thinking", "detail": "Looking further"})));
        }
        t.says(3, of(json!({"t": "transcript", "who": "agent", "text": "Maps was open for two hours.", "final": true})));
        assert!(t.a.lines == lines && t.quiet(), "numbers: {}", t.numbers);
        // the next message has its answer
        t.stops(3);
        t.a.halt.asked();
        t.says(4, json!({"t": "transcript", "who": "agent", "text": "It is dimmer now.", "final": true}));
        assert_eq!(t.a.lines.last().unwrap().1, "It is dimmer now.");
    }
}

#[test]
fn a_stop_the_mac_did_not_hear_of_goes_out_again() {
    let _look = crate::faceplate::studio();
    let mut t = Talk::new(true);
    t.answer(6, 60, 300);
    t.a.stop_all();
    assert!(t.a.halt.shut());
    t.sent("");
    // the line broke at that moment, and is there again
    let again = std::mem::take(&mut t.a.halt).shut();
    assert!(again);
    t.a.tell_stop();
    assert_eq!(t.sent("stop").len(), 1);
    t.stops(9);
    t.says(9, json!({"t": "state", "state": "speaking", "origin": "phone"}));
    assert!(t.quiet(), "what it had begun until then is stopped, too");
}

/// Reading aloud is turned off, or on for another answer: what is being written meanwhile goes on.
#[test]
fn to_be_quiet_does_not_end_what_is_being_written() {
    let _look = crate::faceplate::studio();
    for mut t in Talk::both() {
        t.a.end_voice_session(false);
        t.a.saying = Some("It is dimmer now.".into());
        let reading = 5;
        if t.numbers {
            t.a.on_json(json!({"t": "voice", "turn": 5, "seg": reading}));
        }
        t.sound(reading);
        // (a message is sent while she reads)
        t.a.chat.enqueue("Why is my battery low?".into()).unwrap();
        t.gave();
        t.sent("");
        t.a.chosen(Hit::Say("It is dimmer now.".into()));
        assert_eq!(t.gave(), [Gave::Word("stop".into())]);
        let stop = t.sent("stop");
        // (one that knows no difference would end what it writes: it is not asked)
        assert!(if t.numbers { stop.len() == 1 && stop[0]["voice"] == true && stop[0]["answer"].is_null() } else { stop.is_empty() }, "only the voice: {stop:?}");
        t.sound(reading);
        assert!(t.gave().is_empty(), "what was on its way is not heard");
        t.says(6, json!({"t": "transcript", "who": "agent", "text": "Maps was open", "final": false}));
        assert_eq!(t.a.partial.as_deref(), Some("Maps was open"), "and the answer comes: {}", t.numbers);
        // another one is read out: that is heard
        t.a.chosen(Hit::Say("Maps was open for two hours.".into()));
        assert_eq!(t.sent("say").len(), 1);
        if t.numbers {
            t.a.on_json(json!({"t": "stopped", "voice": 5}));
            t.a.on_json(json!({"t": "voice", "turn": 7, "seg": 9}));
        }
        t.sound(9);
        assert_eq!(t.gave(), [Gave::Sound(9)], "numbers: {}", t.numbers);
    }
}

/// Twice in a row, and with a new answer in between: each stop is for what goes on then.
#[test]
fn a_second_stop_is_for_the_second_answer() {
    let _look = crate::faceplate::studio();
    for mut t in Talk::both() {
        t.answer(1, 10, 500);
        t.a.stop_all();
        t.a.stop_all();
        assert_eq!(t.sent("stop").len(), 1, "there was nothing left to stop");
        t.stops(1);
        t.answer(2, 20, 500);
        assert!(t.a.answers());
        t.a.stop_all();
        assert!(t.quiet());
        assert_eq!(t.gave(), [Gave::Sound(20), Gave::Word("stop".into())], "it was heard until the stop");
        t.sound(20);
        t.speaks(2, 21, "I can dim it.");
        assert_eq!(t.gave(), [], "numbers: {}", t.numbers);
    }
}
