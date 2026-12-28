//! What the Mac does for this phone, step by step, in its own words, and how long each step took. The Mac tells the steps of
//! a build with its times (`builds`, docs/agent-protocol.md) and what it does for a message as it goes (`state` with a
//! `detail`); an older Mac tells stages only, and then those are the steps, timed here.
use serde_json::Value;
use std::time::{Duration, Instant};

/// As many are kept as one can want to read.
const MOST: usize = 24;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Steps {
    /// The last one goes on while `since` is there.
    list: Vec<One>,
    since: Option<Instant>,
    /// How long those took that are not in the list any more: the Mac tells the last twelve only.
    earlier: Duration,
}
/// A step: its words as they came, and as somebody reads them who does not write code (`plainly`); how long it took, and a few lines it changed.
#[derive(Clone, Debug, Default, PartialEq)]
struct One {
    text: String,
    said: String,
    took: Duration,
    lines: Vec<String>,
}
impl One {
    fn new(text: String, took: Duration, lines: Vec<String>) -> One {
        One { said: plainly(&text), text, took, lines }
    }
}

/// What a step says without the names of files and of the Mac's tools: "Writing main.rs and lib.rs" is "Writing the code", "Using emulator screenshot" is "Trying it on a test phone". Only
/// the list of all steps, where somebody looks for more, has them.
pub fn plainly(step: &str) -> String {
    if let Some(tool) = step.strip_prefix("Using ").filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == ' ')) {
        let (what, rest) = tool.split_once(' ').unwrap_or((tool, ""));
        return match what {
            "emulator" => "Trying it on a test phone".into(),
            "get" | "fetch" | "read" | "load" if !rest.is_empty() => format!("Getting {rest}"),
            "search" | "find" if !rest.is_empty() => format!("Looking for {rest}"),
            _ => "Working on it".into(),
        };
    }
    const CODE: &[&str] = &[
        "rs", "swift", "py", "js", "mjs", "cjs", "ts", "tsx", "jsx", "html", "htm", "css", "scss", "c", "h", "cc", "cpp", "hpp", "m", "mm", "go", "kt", "java", "rb", "lua", "php", "sh", "zsh", "bash", "zig", "toml", "yaml", "yml", "json", "jsonc",
        "xml", "plist", "lock", "sql", "wasm", "vue", "svelte", "make", "mk", "cmake", "ron", "glsl", "wgsl", "metal", "cfg", "conf", "ini", "patch", "diff",
    ];
    const OTHERS: [(&[&str], &str, &str); 5] = [
        (&["png", "jpg", "jpeg", "webp", "gif", "svg", "ico", "icns", "ppm", "bmp"], "the picture", "the pictures"),
        (&["wav", "mp3", "ogg", "m4a", "flac", "aac", "opus"], "the sound", "the sounds"),
        (&["md", "txt", "rtf", "log"], "the text", "the texts"),
        (&["csv", "xls", "xlsx", "numbers"], "the table", "the tables"),
        (&["pdf", "doc", "docx", "pages"], "the document", "the documents"),
    ];
    // what a word names, if it is a file or a folder: code, or one of the others
    let names = |word: &str| -> Option<usize> {
        let word = word.trim_matches(|c: char| !(c.is_alphanumeric() || matches!(c, '/' | '~' | '_'))).trim_end_matches('.');
        let (first, last) = (word.split('/').next()?, word.rsplit('/').next()?);
        if word.contains("://") || word.contains('/') && first.contains('.') {
            return None; // (an address)
        }
        if let Some((_, end)) = last.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()) {
            let end = end.to_lowercase();
            if CODE.contains(&end.as_str()) {
                return Some(0);
            } else if let Some(i) = OTHERS.iter().position(|o| o.0.contains(&end.as_str())) {
                return Some(i + 1);
            }
        }
        let folder = word.len() > 1 && (word.starts_with(['/', '~']) || word.ends_with('/') || word.matches('/').count() >= 2);
        (folder || matches!(last, "Makefile" | "Dockerfile" | "Gemfile" | "Podfile")).then_some(0)
    };
    let number = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_digit());
    let words: Vec<&str> = step.split_whitespace().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let word = |n: usize| words.get(n).copied().unwrap_or("");
        let files = |n: usize| matches!(word(n).trim_end_matches([',', '.', ':']), "file" | "files");
        let Some(kind) = names(words[i]).or((number(words[i]) && files(i + 1)).then_some(0)) else {
            out.push(words[i].into());
            i += 1;
            continue;
        };
        // (several beside each other are one thing: "a.rs, b.rs and 3 others")
        let (mut end, mut several) = (i + 1, false);
        loop {
            let more = match word(end) {
                w if names(w).is_some() => 1,
                "and" | "&" | "or" if names(word(end + 1)).is_some() => 2,
                "and" if number(word(end + 1)) && matches!(word(end + 2), "others" | "other" | "more") => 3,
                _ => break,
            };
            (end, several) = (end + more, true);
        }
        end += usize::from(files(end));
        if out.last().is_some_and(|w| matches!(w.as_str(), "the" | "a" | "an" | "its" | "my" | "your" | "this" | "file" | "files")) {
            out.pop();
        }
        let what = match kind.checked_sub(1).map(|k| OTHERS[k]) {
            None => "the code",
            Some((_, one, all)) => if several { all } else { one },
        };
        let stop = words[end - 1].chars().last().filter(|c| matches!(c, ',' | ':' | ';') && end < words.len());
        out.push(format!("{what}{}", stop.map_or(String::new(), String::from)));
        i = end;
    }
    out.join(" ")
}

/// What a step says of the work (563 of the canvas; the owner, 26 December: what is seen of it "should happen when it's already in the building process, not just from the start, only when the
/// app is basically being built").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does {
    /// It waits, reads, looks something up or thinks about it: nothing is made by that.
    Looks,
    /// It is at work, and does not say at what.
    Works,
    Makes,
}
/// So long it may be at work without saying at what before that is taken for making it. (An older Mac says nothing more of a build than that it goes on.)
const LATE: Duration = Duration::from_secs(20);

/// Whoever works on it says what they do in a line of their own, or the Mac says it for them ("Reading the code", "Writing main.rs", companion/mac/VioletAgent/MissionBuilds.swift
/// `BuildStep.plain`): the first word that says something is the one that counts. Lines that were changed say it best.
fn does(step: &str, changed: bool) -> Does {
    const NOTHING: [&str; 26] = ["i", "i'm", "i'll", "i've", "am", "will", "we", "we're", "let", "let's", "me", "now", "first", "next", "then", "going", "to", "also", "just", "still", "need", "have", "begin", "beginning", "by", "and"];
    const LOOKS: [&str; 47] = [
        "start", "wait", "queu", "think", "thought", "read", "look", "fetch", "open", "search", "find", "found", "check", "explor", "study", "learn", "understand", "understood", "plan", "review", "inspect", "compar",
        "gather", "consider", "decid", "analys", "analyz", "examin", "investigat", "scan", "brows", "list", "load", "download", "clon", "prepar", "figur", "ask", "confirm", "research", "trac", "verify", "familiari", "locat", "identify", "collect", "consult",
    ];
    // (the Mac says "Building it" of whatever has that word in it, also of a look at how it is built: a real build of 26 December began with it before a line was written)
    const WORKS: [&str; 10] = ["work", "us", "continu", "proceed", "mak", "build", "test", "try", "run", "compil"];
    const ENDS: [&str; 11] = ["", "e", "s", "es", "d", "ed", "ing", "ning", "ned", "ses", "zing"];
    if changed {
        return Does::Makes;
    }
    let low = step.to_lowercase().replace('’', "'");
    let mut words = low.split(|c: char| !(c.is_alphanumeric() || c == '\'')).filter(|w| !w.is_empty()).skip_while(|w| NOTHING.contains(w));
    let Some(first) = words.next() else { return Does::Works };
    let is = |stems: &[&str]| stems.iter().any(|s| first.strip_prefix(s).is_some_and(|end| ENDS.contains(&end)));
    // ("Making it" is what this phone says for a Mac that says nothing; "Making the drops larger" and "Building the page" say what)
    let whats = matches!(first, "making" | "make" | "building" | "build") && words.next().is_some_and(|w| !matches!(w, "it" | "on" | "this" | "that" | "and" | "again"));
    match () {
        _ if is(&LOOKS) => Does::Looks,
        _ if is(&WORKS) && !whats => Does::Works,
        _ => Does::Makes,
    }
}

/// As many lines of a change as a step shows.
const LINES: usize = 8;

/// One line of words, as short as a row has room for.
fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect()
}

impl Steps {
    /// `steps` of a build: `text` and `s`, the seconds it took, or has taken so far when it is the last one of a build that
    /// goes on. None from a Mac that does not send them.
    pub fn read(v: &Value, live: bool, now: Instant) -> Option<Steps> {
        let changed = |s: &Value| s["diff"].as_array().map_or(Vec::new(), |d| d.iter().filter_map(Value::as_str).take(LINES).map(|l| l.chars().filter(|c| !c.is_control()).take(64).collect()).collect());
        let list: Vec<One> = v
            .as_array()?
            .iter()
            .filter_map(|s| Some(One::new(plain(s["text"].as_str()?), Duration::from_secs_f64(s["s"].as_f64().unwrap_or(0.).clamp(0., 864_000.)), changed(s))))
            .filter(|s| !s.text.is_empty())
            .take(MOST)
            .collect();
        let since = list.last().filter(|_| live).map(|l| now.checked_sub(l.took).unwrap_or(now));
        Some(Steps { list, since, earlier: Duration::ZERO })
    }

    /// The same work as it was told before: what has gone from the front of the list since then took its time all the same.
    pub fn follow(&mut self, was: &Steps) {
        let all = &was.list;
        let gone = (0..=all.len()).find(|&k| all.len() - k <= self.list.len() && all[k..].iter().zip(&self.list).all(|(a, b)| a.text == b.text)).unwrap_or(0);
        self.earlier = was.earlier + all[..gone].iter().map(|s| s.took).sum::<Duration>();
    }

    /// It does this now: what it did before is done. The same words again are the same step.
    pub fn now(&mut self, text: &str, now: Instant) {
        let text = plain(text);
        if text.is_empty() || (self.since.is_some() && self.list.last().is_some_and(|l| l.text == text)) {
            return;
        }
        self.end(now);
        self.list.push(One::new(text, Duration::ZERO, Vec::new()));
        if self.list.len() > MOST {
            self.earlier += self.list.remove(0).took;
        }
        self.since = Some(now);
    }

    /// Nothing goes on any more.
    pub fn end(&mut self, now: Instant) {
        if let (Some(at), Some(last)) = (self.since.take(), self.list.last_mut()) {
            last.took = now.saturating_duration_since(at);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
    pub fn len(&self) -> usize {
        self.list.len()
    }
    /// What it does now, in plain words.
    pub fn doing(&self) -> Option<&str> {
        self.since.and(self.list.last()).map(|l| l.said.as_str())
    }
    /// Every step in plain words, and whether it is done.
    pub fn said(&self) -> impl Iterator<Item = (&str, bool)> {
        let going = self.since.and(self.list.len().checked_sub(1));
        self.list.iter().enumerate().map(move |(i, l)| (l.said.as_str(), going != Some(i)))
    }
    /// Every step with its own words, how long it took (or has taken so far), and whether it is done: for the list of them.
    pub fn rows(&self, now: Instant) -> impl Iterator<Item = (&str, Duration, bool)> {
        let last = self.list.len().saturating_sub(1);
        self.list.iter().enumerate().map(move |(i, l)| match self.since.filter(|_| i == last) {
            Some(at) => (l.text.as_str(), now.saturating_duration_since(at), false),
            None => (l.text.as_str(), l.took, true),
        })
    }
    /// The lines step `i` changed.
    pub fn lines(&self, i: usize) -> &[String] {
        self.list.get(i).map_or(&[], |s| &s.lines)
    }
    pub fn total(&self, now: Instant) -> Duration {
        self.earlier + self.rows(now).map(|r| r.1).sum::<Duration>()
    }
    /// From which step on something is being made. None: not yet, as far as anybody can tell.
    pub fn makes_from(&self, now: Instant) -> Option<usize> {
        let mut at_work = Duration::ZERO;
        for (i, (text, took, _)) in self.rows(now).enumerate() {
            match does(text, !self.lines(i).is_empty()) {
                Does::Makes => return Some(i),
                Does::Works => {
                    at_work += took;
                    if at_work >= LATE {
                        return Some(i);
                    }
                }
                Does::Looks => {}
            }
        }
        None
    }
}

/// How long a step took, as its row says it: "9 s", "1:20"; `going` counts: "0:12".
pub fn took(d: Duration, going: bool) -> String {
    let s = d.as_secs();
    if s < 60 && !going {
        format!("{} s", s.max(1))
    } else if s < 3600 {
        format!("{}:{:02}", s / 60, s % 60)
    } else {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}

/// How long all of it took, in words: "3 minutes".
pub fn long(d: Duration) -> String {
    let s = d.as_secs();
    let (n, one) = match s {
        0..=59 => (s.max(1), "second"),
        60..=5399 => ((s + 30) / 60, "minute"),
        _ => ((s + 1800) / 3600, "hour"),
    };
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// How long it will take, as one says it: "About three minutes."
pub fn about(minutes: u64) -> String {
    const WORDS: [&str; 12] = ["a", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
    let n = WORDS.get(minutes as usize - 1).map_or(minutes.to_string(), |w| w.to_string());
    format!("About {n} minute{}.", if minutes == 1 { "" } else { "s" })
}

/// How far work is whose steps are known, or only the time it has taken: between two steps it goes on, slower and slower towards
/// the next one, and a Mac that tells no steps has the clock for them. (What stands still looks as if it had failed.)
/// What was read and thought before anything was made does not count.
pub fn far(steps: &Steps, now: Instant) -> f32 {
    let from = steps.makes_from(now).unwrap_or(steps.len().saturating_sub(1));
    let since = steps.rows(now).last().filter(|r| !r.2).map_or(0., |r| r.1.as_secs_f32());
    let known = steps.len().saturating_sub(1 + from) as f32 + 0.9 * (1. - (-since / 40.).exp());
    let by_time = steps.rows(now).skip(from).map(|r| r.1.as_secs_f32()).sum::<f32>() / 45.;
    0.06 + 0.8 * 0.82 * (1. - 0.78f32.powf(known.max(by_time)))
}

#[cfg(test)]
mod tests;
