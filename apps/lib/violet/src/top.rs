//! What stands in the phone's top edge (apps/open/topedge draws it, runtime/open/topedge.rs carries it).
//!
//! One of the phone's own applications says something there under a key of its own and takes it back again; what a person
//! answers comes back as an event (`device::TOP`), and then from `answers`. Any other application notifies as always, and
//! the edge makes a message of that.
//!
//! ```ignore
//! top::say("agent", &Say::word("Thinking", With::Dots));
//! top::say("built", &Say::note("Tide Table is ready", "Built in 3 minutes").sign("ring").key("Open"));
//! for (key, what) in top::answers() { … }   // ("built", "key"): Open was tapped; "away": it was pushed up
//! top::hush("agent");
//! ```
use crate::agent::{quote, Json};
use std::io::{Read, Write};

/// What moves, or stands, at the right of a word.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum With {
    #[default]
    Nothing,
    /// Three dots, one after the other: it thinks.
    Dots,
    /// Bars that move as a voice does.
    Voice,
    Check,
    /// Violet looks at the screen: as the word comes a very soft blur runs once over the page.
    Eye,
    /// How far it is, in per cent.
    Share(u8),
}

/// Where a step of a work is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Done,
    Now,
    Next,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Very small, beside the camera, for as long as something goes on.
    Word { word: String, with: With },
    /// A message: a title, a line under it, a sign before them, a key behind them.
    /// `runs`: something went and can be taken back for as long as the message stands. `steps`: of a work
    /// that goes on, listed under it.
    Note { title: String, line: String, key: String, light: bool, share: Option<u8>, then: String, runs: bool, steps: Vec<(String, Step)> },
    /// A question with two answers. It stays until one was given.
    Ask { title: String, line: String, no: String, yes: String },
    /// Something is worn for a while, to see how it is: its name beside the camera for as long as it is on, and Keep, which is a key. A touch on the name asks: it goes back, or it stays. (531 of the canvas. It said
    /// "Trying", with a sign: "the icon there makes no sense, and also just saying Trying makes no sense, don't understand that", 27 December.)
    Try { title: String, no: String, yes: String },
    /// Counts down to `end_ms` (`now_ms`), `of_s` long in all.
    Timer { end_ms: u64, of_s: u32 },
    Music { title: String, line: String, playing: bool },
    /// An application's live session through the Agent (docs/app-sessions.md): the app's title, how it stands ("Live",
    /// "Muted"), and its two keys, Mute or Unmute ("key") and End ("end"). Only the phone says it, under the key `session`
    /// (runtime/open/topedge.rs); no application may show one of its own (`tamed`).
    Call { title: String, line: String, muted: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Say {
    pub what: What,
    /// "ring" and what it does ("ring:build"), a sign of the marker ("drops"), an application ("app:music"), a person
    /// ("face:Mara"), a line icon ("icon:mac").
    pub sign: String,
    /// How long a message stays, in seconds (0: as long as messages do).
    pub stay_s: u8,
    /// What a touch on it opens ("/apps/agent"); without one it only answers "tap". Its key opens nothing by itself: whoever
    /// said it hears "key" and does what the key says.
    pub open: String,
    /// Where Violet touches the screen for somebody, in points: a soft round mark lies there for a moment.
    pub taps: Option<(u16, u16)>,
    /// Somebody talks with Violet and she hears: a word of hers. As long as that is so it is to be seen, and a touch on it ends the talk (apps/open/topedge/src/talk.rs).
    pub talk: bool,
    /// What she says in it at this moment.
    pub says: Option<Says>,
}
/// What Violet says, as she says it: some of its words, those she is at among them, how many there were before them, and how many of all she has said by now. (All of a long answer is more than one line of the system's has room for.)
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Says {
    pub words: String,
    pub from: u16,
    pub said: u16,
}
/// So many words are passed over at once.
const PASSED: usize = 16;

/// As long as what is said may be, all of it (bytes): 600 with its key.
const LINE: usize = 560;
impl Say {
    fn of(what: What) -> Self {
        Say { what, sign: String::new(), stay_s: 0, open: String::new(), taps: None, talk: false, says: None }
    }
    /// Violet looks at the screen.
    pub fn looks(word: &str) -> Self {
        Self::word(word, With::Eye)
    }
    /// She touches it at (x, y), points; `word` says what ("Tapping Send").
    pub fn taps(word: &str, x: u16, y: u16) -> Self {
        Say { taps: Some((x, y)), ..Self::word(word, With::Nothing) }
    }
    /// How far the work it tells of is, 0 to 1.
    pub fn share_of(&self) -> Option<f32> {
        match self.what {
            What::Note { share: Some(p), .. } | What::Word { with: With::Share(p), .. } => Some(p as f32 / 100.0),
            _ => None,
        }
    }
    pub fn word(word: &str, with: With) -> Self {
        Self::of(What::Word { word: word.into(), with })
    }
    pub fn note(title: &str, line: &str) -> Self {
        Self::of(What::Note { title: title.into(), line: line.into(), key: String::new(), light: false, share: None, then: String::new(), runs: false, steps: Vec::new() })
    }
    pub fn ask(title: &str, line: &str, no: &str, yes: &str) -> Self {
        Self::of(What::Ask { title: title.into(), line: line.into(), no: no.into(), yes: yes.into() })
    }
    /// `title` is tried: it stands there until somebody says "no" (Go back) or "yes" (Keep), or whoever said it takes it back. `sign`: what it is ("pill", a control center): the edge knows by that how it shows itself, and
    /// draws none.
    pub fn tries(title: &str, sign: &str) -> Self {
        Self::of(What::Try { title: title.into(), no: "Go back".into(), yes: "Keep".into() }).sign(sign)
    }
    pub fn timer(seconds: u32) -> Self {
        Self::of(What::Timer { end_ms: now_ms() + u64::from(seconds) * 1000, of_s: seconds })
    }
    pub fn music(title: &str, line: &str, playing: bool) -> Self {
        Self::of(What::Music { title: title.into(), line: line.into(), playing })
    }
    pub fn call(title: &str, muted: bool) -> Self {
        Self::of(What::Call { title: title.into(), line: (if muted { "Muted" } else { "Live" }).into(), muted })
    }
    pub fn sign(mut self, name: &str) -> Self {
        self.sign = name.into();
        self
    }
    pub fn opens(mut self, path: &str) -> Self {
        self.open = path.into();
        self
    }
    pub fn talks(mut self, on: bool) -> Self {
        self.talk = on;
        self
    }
    /// She has said the first `said` words of this by now.
    pub fn says(mut self, text: &str, said: usize) -> Self {
        let words: Vec<(usize, usize)> = text.split_whitespace().map(|w| (w.as_ptr() as usize - text.as_ptr() as usize, w.len())).map(|(at, n)| (at, at + n)).collect();
        let said = said.min(words.len());
        if said == 0 {
            return self;
        }
        let from = (said - 1) / PASSED * PASSED;
        // (and as many more as there is room for)
        let room = LINE.saturating_sub(self.wire().len() + 40);
        let some = |to: usize| &text[words[from].0..words[to].1];
        let to = (from..words.len()).take_while(|to| quote(some(*to)).len() <= room).last().unwrap_or(from);
        let n = |v: usize| v.min(u16::MAX as usize) as u16;
        self.says = Some(Says { words: some(to).into(), from: n(from), said: n(said) });
        self
    }
    pub fn stays(mut self, seconds: u8) -> Self {
        self.stay_s = seconds;
        self
    }
    /// A message's key ("Undo"). It answers "key".
    pub fn key(self, word: &str) -> Self {
        self.with_key(word, false)
    }
    /// The one thing to do next: the key is white ("Open").
    pub fn main_key(self, word: &str) -> Self {
        self.with_key(word, true)
    }
    fn with_key(mut self, word: &str, white: bool) -> Self {
        if let What::Note { key, light, .. } = &mut self.what {
            (*key, *light) = (word.into(), white);
        }
        self
    }
    /// How far a message's work is; once the message had its time, `word` and the share stay beside the camera.
    pub fn share(mut self, percent: u8, word: &str) -> Self {
        if let What::Note { share, then, .. } = &mut self.what {
            (*share, *then) = (Some(percent.min(100)), word.into());
        }
        self
    }

    /// Something went that can be taken back for as long as the message stands: its key does that. (Nothing shows how long: 25 December,
    /// the owner: "I don't really like the undo progression bar".)
    pub fn undo(self, word: &str, seconds: u8) -> Self {
        let mut s = self.with_key(word, false).stays(seconds);
        if let What::Note { runs, .. } = &mut s.what {
            *runs = true;
        }
        s
    }
    /// The steps of a message's work, at most four.
    pub fn steps(mut self, list: &[(&str, Step)]) -> Self {
        if let What::Note { steps, .. } = &mut self.what {
            *steps = list.iter().take(4).map(|(w, s)| (w.replace('|', " "), *s)).collect();
        }
        self
    }

    pub fn wire(&self) -> String {
        let mut out = String::from("{");
        let mut put = |k: &str, v: String| {
            if out.len() > 1 {
                out.push(',');
            }
            out.push_str(&format!("\"{k}\":{v}"));
        };
        // (one line of the system's: at most 600 bytes with its key, so what is long is cut here)
        let q = |s: &str| quote(&s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(80).collect::<String>());
        match &self.what {
            What::Word { word, with } => {
                put("w", q(word));
                match with {
                    With::Nothing => {}
                    With::Dots => put("m", "\"dots\"".into()),
                    With::Voice => put("m", "\"voice\"".into()),
                    With::Check => put("m", "\"check\"".into()),
                    With::Eye => put("m", "\"eye\"".into()),
                    With::Share(p) => put("p", p.to_string()),
                }
            }
            What::Note { title, line, key, light, share, then, runs, .. } => {
                put("t", q(title));
                put("l", q(line));
                if !key.is_empty() {
                    put(if *light { "K" } else { "k" }, q(key));
                }
                if let Some(p) = share {
                    put("p", p.to_string());
                    put("w", q(then));
                }
                if *runs {
                    put("r", "true".into());
                }
            }
            What::Ask { title, line, no, yes } => {
                put("q", q(title));
                put("l", q(line));
                put("no", q(no));
                put("yes", q(yes));
            }
            What::Try { title, no, yes } => {
                put("try", q(title));
                put("no", q(no));
                put("yes", q(yes));
            }
            What::Timer { end_ms, of_s } => {
                put("e", end_ms.to_string());
                put("of", of_s.to_string());
            }
            What::Music { title, line, playing } => {
                put("n", q(title));
                put("l", q(line));
                put("on", playing.to_string());
            }
            What::Call { title, line, muted } => {
                put("c", q(title));
                put("l", q(line));
                put("mu", muted.to_string());
            }
        }
        if !self.sign.is_empty() {
            put("s", q(&self.sign));
        }
        if self.stay_s > 0 {
            put("stay", self.stay_s.to_string());
        }
        if !self.open.is_empty() {
            put("open", q(&self.open));
        }
        if self.talk {
            put("talk", "true".into());
        }
        if let Some(says) = &self.says {
            put("v", quote(&says.words));
            put("vf", says.from.to_string());
            put("vs", says.said.to_string());
        }
        if let Some((x, y)) = self.taps {
            put("x", x.to_string());
            put("y", y.to_string());
        }
        // ("x Reading|> Writing|. Trying": last, and all of them as long as there is room for. The top edge has two lines for one; at 36 letters no second line ever came there)
        if let What::Note { steps, .. } = &self.what {
            let all = |most: usize| {
                let each = steps.iter().map(|(w, s)| {
                    let mark = match s {
                        Step::Done => 'x',
                        Step::Now => '>',
                        Step::Next => '.',
                    };
                    let word: String = w.chars().take(most).collect();
                    if word.len() < w.len() { format!("{mark} {}…", word.trim_end()) } else { format!("{mark} {word}") }
                });
                quote(&each.collect::<Vec<_>>().join("|"))
            };
            let room = LINE.saturating_sub(out.len());
            if let Some(all) = (12..=80).rev().map(all).find(|all| all.len() <= room).filter(|_| !steps.is_empty()) {
                out.push_str(&format!(",\"st\":{all}"));
            }
        }
        out + "}"
    }

    /// What an application that is not the phone's own may show of it, `path` being its own: not a question, which only the phone asks, not
    /// Violet's eye or her drop, and never under another name or sign.
    pub fn tamed(mut self, path: &str) -> Option<Say> {
        let name = path.rsplit('/').next()?;
        let honest = |s: &mut String| {
            if s.to_lowercase().contains("violet") {
                *s = name.into();
            }
        };
        match &mut self.what {
            What::Word { word, with } => {
                honest(word);
                if matches!(with, With::Eye | With::Voice) {
                    *with = With::Nothing;
                }
            }
            What::Note { title, then, key, light, .. } => {
                honest(title);
                honest(then);
                (*key, *light) = (key.chars().take(12).collect(), false);
            }
            What::Timer { .. } => {}
            What::Ask { .. } | What::Try { .. } | What::Music { .. } | What::Call { .. } => return None,
        }
        Some(Say { sign: format!("app:{name}"), open: path.into(), taps: None, talk: false, says: None, stay_s: self.stay_s.min(12), what: self.what })
    }

    pub fn read(text: &str) -> Option<Say> {
        let j = Json::parse(text)?;
        let s = |k: &str| j.get(k).and_then(Json::as_str).unwrap_or("").to_string();
        let n = |k: &str| j.get(k).and_then(Json::as_f64);
        let share = n("p").map(|p| p.clamp(0.0, 100.0) as u8);
        let what = if j.get("q").is_some() {
            What::Ask { title: s("q"), line: s("l"), no: s("no"), yes: s("yes") }
        } else if j.get("try").is_some() {
            What::Try { title: s("try"), no: s("no"), yes: s("yes") }
        } else if let Some(e) = n("e") {
            What::Timer { end_ms: e.max(0.0) as u64, of_s: n("of").unwrap_or(0.0).max(0.0) as u32 }
        } else if j.get("c").is_some() {
            What::Call { title: s("c"), line: s("l"), muted: j.get("mu").and_then(Json::as_bool).unwrap_or(false) }
        } else if j.get("n").is_some() {
            What::Music { title: s("n"), line: s("l"), playing: j.get("on").and_then(Json::as_bool).unwrap_or(false) }
        } else if j.get("t").is_some() {
            let light = j.get("K").is_some();
            let steps = s("st").split('|').filter_map(|l| {
                let (mark, word) = l.split_once(' ')?;
                let step = match mark {
                    "x" => Step::Done,
                    ">" => Step::Now,
                    _ => Step::Next,
                };
                Some((word.to_string(), step))
            }).take(4).collect();
            What::Note { title: s("t"), line: s("l"), key: s(if light { "K" } else { "k" }), light, share, then: s("w"), runs: j.get("r").and_then(Json::as_bool).unwrap_or(false), steps }
        } else {
            let with = match (share, s("m").as_str()) {
                (Some(p), _) => With::Share(p),
                (_, "dots") => With::Dots,
                (_, "voice") => With::Voice,
                (_, "check") => With::Check,
                (_, "eye") => With::Eye,
                _ => With::Nothing,
            };
            What::Word { word: j.get("w")?.as_str()?.into(), with }
        };
        let taps = n("x").zip(n("y")).map(|(x, y)| (x.clamp(0.0, 360.0) as u16, y.clamp(0.0, 800.0) as u16));
        let says = j.get("v").map(|_| Says { words: s("v"), from: n("vf").unwrap_or(0.0) as u16, said: n("vs").unwrap_or(0.0) as u16 });
        Some(Say { says, what, sign: s("s"), stay_s: n("stay").unwrap_or(0.0).clamp(0.0, 255.0) as u8, open: s("open"), taps, talk: j.get("talk").and_then(Json::as_bool).unwrap_or(false) })
    }
}

/// The clock a timer counts by: since the phone started, the same in every application.
pub fn now_ms() -> u64 {
    crate::device::monotonic_us() / 1000
}

/// Say it, or say it anew: under one key there is one thing. False when this phone has no top edge that speaks.
/// Something was copied: the edge says so, for a moment. It is one word of the phone's own, the same for every application, so any that is in front
/// may say it, not only those that speak there; none can put a word of its own beside it. (`clip::copy` does it by itself; what is copied from the menu of a
/// text is seen to be, and nothing is said. Twice in half a second is once.)
pub fn copied() -> bool {
    crate::sys("top copied") == "ok"
}
pub fn say(key: &str, what: &Say) -> bool {
    crate::sys(&format!("top say {key} {}", what.wire())) == "ok"
}
/// What this application plays, for the edge and what is pulled down; None: nothing any more. "key" answers it (pause, or
/// go on) and "next". Any application that may be heard can say it, under its own name.
pub fn playing(what: Option<(&str, &str, bool)>) -> bool {
    let line = what.map_or_else(String::new, |(title, line, on)| {
        let clean = |s: &str| s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(70).collect::<String>();
        format!(" {} {}\t{}", u8::from(on), clean(title), clean(line))
    });
    crate::sys(&format!("top playing{line}")) == "ok"
}
/// Any application says how far something of its own is (a download, a delivery, a game that is on): a word with a share, a message with
/// steps or an "Undo", a timer; None: it is over. One thing for each application. It stands there with the application's own sign, and
/// a touch leads to it: `sign` and `opens` are not asked for. Answers come as for everybody (`answers`).
pub fn live(what: Option<&Say>) -> bool {
    crate::sys(&what.map_or_else(|| "top live".to_string(), |s| format!("top live {}", s.wire()))) == "ok"
}
/// Take it back.
pub fn hush(key: &str) {
    let _ = crate::sys(&format!("top say {key}"));
}
/// What was answered since: the key it was said under, and "key", "yes", "no", "tap", "away" (pushed up), "end" (a timer).
pub fn answers() -> Vec<(String, String)> {
    all("top answers").lines().filter_map(|l| l.split_once(' ')).map(|(k, v)| (k.into(), v.trim().into())).collect()
}

/// What somebody typed or said, when the phone can do it itself, without the Mac: a timer of so many seconds, or an end to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Timer(u32),
    StopTimer,
}

fn number(word: &str) -> Option<f32> {
    const SMALL: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    if let Ok(n) = word.parse::<f32>() {
        return (n.is_finite() && n >= 0.0).then_some(n);
    }
    let one = |w: &str| SMALL.iter().position(|s| *s == w).or_else(|| TENS.iter().position(|s| !s.is_empty() && *s == w).map(|t| t * 10));
    if let Some((tens, ones)) = word.split_once('-') {
        return Some((one(tens)? + one(ones)?) as f32);
    }
    match word {
        "a" | "an" => Some(1.0),
        "half" => Some(0.5),
        _ => one(word).map(|n| n as f32),
    }
}
fn unit(word: &str) -> Option<f32> {
    Some(match word {
        "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
        "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
        _ => return None,
    })
}

/// "timer 5", "set a timer for a minute and a half", "timer 1:30", "stop the timer", and nothing longer than that: "make a
/// timer app" is somebody else's to do. With `bare` "5 min" is enough. Home's search and the agent both ask here.
pub fn wish(text: &str, bare: bool) -> Option<Wish> {
    let text = text.to_lowercase();
    // "5min" and "10:30" are read as people write them
    let mut words: Vec<String> = Vec::new();
    for w in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '!' | '?')) {
        let mut w = w.trim_matches(|c: char| matches!(c, '.' | '"' | '\''));
        // "1h15m": a number and its unit, again and again
        while let Some(i) = w.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ':')).filter(|&i| i > 0) {
            let end = w[i..].find(|c: char| c.is_ascii_digit()).map_or(w.len(), |n| i + n);
            if unit(&w[i..end]).is_none() {
                break;
            }
            words.extend([w[..i].to_string(), w[i..end].to_string()]);
            w = &w[end..];
        }
        if !w.is_empty() {
            words.push(w.to_string());
        }
    }
    let asked = words.iter().any(|w| w == "timer" || w == "countdown");
    if !asked && !bare {
        return None;
    }
    const PLAIN: [&str; 27] = ["timer", "countdown", "set", "a", "an", "the", "for", "please", "start", "violet", "hey", "me", "my", "of", "to", "can", "you", "and", "now", "make", "put", "on", "could", "ok", "okay", "new", "another"];
    const STOP: [&str; 7] = ["stop", "cancel", "end", "remove", "delete", "off", "clear"];
    let word = |i: usize| words.get(i).map_or("", String::as_str);
    if words.iter().any(|w| STOP.contains(&w.as_str())) {
        let rest = words.iter().all(|w| STOP.contains(&w.as_str()) || matches!(w.as_str(), "turn" | "switch") || PLAIN.contains(&w.as_str()));
        return (asked && rest).then_some(Wish::StopTimer);
    }
    let (mut total, mut last, mut some, mut i) = (0f32, 0f32, false, 0);
    while i < words.len() {
        let w = word(i);
        if w.contains(':') {
            let parts = w.split(':').map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<u32>>>()?;
            total += match parts[..] {
                [m, s] => (m * 60 + s) as f32,
                [h, m, s] => (h * 3600 + m * 60 + s) as f32,
                _ => return None,
            };
            (some, i) = (true, i + 1);
            continue;
        }
        // "half an hour", "a minute and a half", "twenty five minutes"
        if let Some(u) = unit(word(i + 2)).filter(|_| w == "half" && matches!(word(i + 1), "a" | "an")) {
            (total, last, some, i) = (total + u / 2.0, u, true, i + 3);
            continue;
        }
        if some && w == "and" && word(i + 1) == "a" && word(i + 2) == "half" && unit(word(i + 3)).is_none() {
            (total, i) = (total + last / 2.0, i + 3);
            continue;
        }
        if let Some(mut n) = number(w) {
            let mut used = 1;
            let spelled = !w.starts_with(|c: char| c.is_ascii_digit());
            if let Some(ones) = number(word(i + 1)).filter(|o| spelled && n >= 20.0 && n % 10.0 == 0.0 && (1.0..10.0).contains(o)) {
                (n, used) = (n + ones, 2);
            }
            if word(i + used) == "and" && word(i + used + 1) == "a" && word(i + used + 2) == "half" && unit(word(i + used + 3)).is_some() {
                (n, used) = (n + 0.5, used + 3);
            }
            if let Some(u) = unit(word(i + used)) {
                (total, last, some, i) = (total + n * u, u, true, i + used + 1);
                continue;
            }
            // a number alone at the end: "timer 5" is minutes, "1 minute 30" the next smaller thing
            if !matches!(w, "a" | "an" | "half") && words[i + used..].iter().all(|w| PLAIN.contains(&w.as_str())) {
                let u = match last as u32 {
                    0 if asked && !some => 60.0,
                    3600 => 60.0,
                    60 => 1.0,
                    _ => return None,
                };
                (total, some) = (total + n * u, true);
                break;
            }
        }
        if !PLAIN.contains(&w) {
            return None;
        }
        i += 1;
    }
    (some && (1.0..=86_400.0).contains(&total)).then_some(Wish::Timer(total.round() as u32))
}
/// "5 minutes", "1 minute 30 seconds".
pub fn in_words(seconds: u32) -> String {
    let one = |n: u32, what: &str| if n == 0 { String::new() } else { format!("{n} {what}{} ", if n == 1 { "" } else { "s" }) };
    (one(seconds / 3600, "hour") + &one(seconds / 60 % 60, "minute") + &one(seconds % 60, "second")).trim_end().into()
}

/// A command whose answer may be longer than one read.
pub fn all(line: &str) -> String {
    #[cfg(all(target_os = "macos", violet_mac_host))]
    return crate::sys(line);
    #[cfg(not(all(target_os = "macos", violet_mac_host)))]
    {
        if let Some(said) = crate::device::answered(line) {
            return said;
        }
        let Ok(mut f) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/violet/sys") else { return String::new() };
        if f.write_all(format!("{line}\n").as_bytes()).is_err() {
            return String::new();
        }
        let (mut out, mut buf) = (Vec::new(), [0u8; 4096]);
        while let Ok(n) = f.read(&mut buf) {
            out.extend_from_slice(&buf[..n]);
            if n < buf.len() || out.len() > 1 << 16 {
                break;
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The runtime says this word for every application (runtime/open/toplayer.rs `COPIED`, whose test has the same line); the agent says it itself.
    #[test]
    fn copied_is_one_word() {
        assert_eq!(Say::word("Copied", With::Check).stays(2).wire(), r#"{"w":"Copied","m":"check","stay":2}"#);
    }

    #[test]
    fn what_is_said_arrives_as_it_was_said() {
        for s in [
            Say::word("Thinking", With::Dots),
            Say::word("Listening", With::Voice).opens("/apps/agent"),
            Say::word("Installing", With::Share(34)),
            Say::word("Copied", With::Check).stays(2),
            Say::note("Droplet volume is on", "Press a volume key").sign("drops").key("Undo"),
            Say::note("Tide Table is ready", "").sign("ring").main_key("Open").stays(9),
            Say::note("Installing Night", "Building the apps").sign("made").share(34, "Installing"),
            Say::tries("Warm paper", "look"),
            Say::ask("Install \"Bigger\" drops?", "Your phone restarts once.", "Not now", "Install").sign("ring:hand"),
            Say::of(What::Timer { end_ms: 123_456_789, of_s: 300 }),
            Say::music("Tin roof", "Side A", true).sign("app:music"),
            Say::call("Trainer", true).sign("app:trainer").opens("/apps/trainer"),
        ] {
            let wire = s.wire();
            assert_eq!(Say::read(&wire), Some(s), "{wire}");
            assert!(!wire.contains('\n') && wire.len() < 560, "{wire}");
        }
        assert_eq!(Say::read("Thinking"), None);
        assert_eq!(Say::read("{\"s\":\"ring\"}"), None);
        // a step has room for two lines of the top edge; where four long ones have not, each is as long as the others, and says that there was more
        let step = "Choose one die or two, and keep that for the next time somebody throws";
        assert!(Say::note("Dice", "Violet makes it").share(4, "Building").steps(&[(step, Step::Now); 4]).wire().contains(&format!("> {step}|> {step}")));
        let long = Say::note(&"t".repeat(80), "Violet makes it").sign("made").opens("/apps/agent").share(4, "Building").steps(&[(&"\"ü".repeat(60), Step::Now), ("Short", Step::Next), (&"b".repeat(200), Step::Next), (&"c".repeat(200), Step::Next)]).wire();
        let Some(Say { what: What::Note { steps, .. }, .. }) = Say::read(&long) else { panic!("{long}") };
        assert!(long.len() < 580 && long.len() > 500 && steps.len() == 4 && steps[1].0 == "Short" && [0, 2, 3].iter().all(|i| steps[*i].0.ends_with('…')), "{} {long}", long.len());
        let long = Say::note(&"ä\n".repeat(400), &"\"".repeat(400)).sign("ring").key("Open").wire();
        assert!(!long.contains('\n') && long.len() < 560, "{}", long.len());
    }

    /// The live session's tile is the phone's: an application's own live item cannot be one, nor pass for the Agent's.
    #[test]
    fn an_app_cannot_show_a_call_or_the_agent_s_sign() {
        assert_eq!(Say::call("Trainer", false).tamed("/apps/trainer"), None);
        let timer = Say::timer(60).sign("ring:listen").opens("/apps/agent").talks(true).tamed("/apps/trainer").unwrap();
        assert_eq!((timer.sign.as_str(), timer.open.as_str(), timer.talk), ("app:trainer", "/apps/trainer", false));
        let word = Say::word("Violet is listening", With::Voice).tamed("/apps/trainer").unwrap();
        assert_eq!(word.what, What::Word { word: "trainer".into(), with: With::Nothing });
        // (what the runtime says for it: runtime/open/topedge.rs `session_say`, whose test has the same line)
        let said = r#"{"c":"Trainer","l":"Muted","mu":true,"s":"app:trainer","open":"/apps/trainer"}"#;
        assert_eq!(Say::read(said), Some(Say::call("Trainer", true).sign("app:trainer").opens("/apps/trainer")));
    }

    #[test]
    fn a_timer_is_understood_as_people_say_it() {
        for (text, bare, seconds) in [
            ("timer 5", false, 300), ("Timer 5 min", false, 300), ("set a timer for 5 minutes", false, 300), ("Set a timer for five minutes.", false, 300),
            ("timer 1:30", false, 90), ("timer 90 seconds", false, 90), ("start a timer of 1 minute 30", false, 90), ("timer 1h 15m", false, 4500),
            ("timer for an hour", false, 3600), ("timer half an hour", false, 1800), ("timer 1 hour 5", false, 3900), ("set a timer for a minute", false, 60),
            ("Hey Violet, set a timer for five minutes please", false, 300), ("set a timer for 1 hour and 20 minutes", false, 4800), ("a timer for twenty five minutes", false, 1500),
            ("set a timer for a minute and a half", false, 90), ("set a timer for two and a half minutes", false, 150), ("timer 2.5 minutes", false, 150), ("timer 10:30", false, 630),
            ("Can you set a timer for one minute?", false, 60), ("set a timer for five", false, 300), ("timer 1h15m", false, 4500), ("half an hour", true, 1800),
            ("5 min", true, 300), ("90s", true, 90), ("1:30:00", true, 5400), ("twenty-five minutes", true, 1500),
        ] {
            assert_eq!(wish(text, bare), Some(Wish::Timer(seconds)), "{text}");
        }
        for text in ["stop timer", "Stop the timer", "Cancel my timer.", "timer off", "turn the timer off"] {
            assert_eq!(wish(text, false), Some(Wish::StopTimer), "{text}");
        }
        for text in ["timer", "a timer", "focus timer", "timer app", "make a timer app", "build a timer that counts 5 laps", "5", "5 min", "stop", "timer 0", "remind me in 5 minutes to call", "",
            "make a tea timer that rings twice", "set a timer", "how long is 5 minutes", "stop the timer app from ringing", "a timer for 3 days", "make the timer 5 minutes longer"] {
            assert_eq!(wish(text, false), None, "{text}");
        }
        assert_eq!((wish("5", true), wish("min", true), wish("5 apples", true), wish("chess", true)), (None, None, None, None));
        assert_eq!((in_words(300).as_str(), in_words(90).as_str(), in_words(3661).as_str()), ("5 minutes", "1 minute 30 seconds", "1 hour 1 minute 1 second"));
    }
}
