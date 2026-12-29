//! The chats this phone keeps: the last twenty, each with its first words as its name, when something was last said in it and
//! the lines it had. The one going on is chat.rs's; it comes here when another begins. They belong to the pairing, as that
//! one does: unpaired, they are gone.
//!
//! An old chat cannot be taken up again on the Mac (a retired identifier stays retired: docs/agent-protocol.md). Writing in
//! one begins a new conversation there, and the Mac is told what was said before with the first message (`told`).
use serde_json::{json, Value};
use std::io::Write;

pub const PATH: &str = "/data/agent.chats.json";
pub const MOST: usize = 20;
/// The file may hold so many more: those that were thrown away and can be had back still.
const MORE: usize = 8;
/// The Mac takes messages of at most this many bytes.
const MESSAGE: usize = 4096;
/// A chat is some lines of talk; the file stays small enough to be written at once.
const FILE: usize = 3 << 20;

pub type Lines = Vec<(bool, String)>;

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub id: String,
    /// The identifiers it had before it was taken up again, the oldest first: the Mac knows what was said then by those.
    pub was: Vec<String>,
    pub title: String,
    /// When something was last said in it, seconds since 1970.
    pub at: i64,
    pub lines: Lines,
}

#[derive(Default)]
pub struct Chats {
    /// The newest first.
    pub list: Vec<Kept>,
    /// Those that were thrown away and can be had back, the last one at the end, and where each stood as it went. The edge of the glass keeps it for some seconds (pages/slip.rs), and as long as it does the file has it too: whoever closes the
    /// agent in the middle of it has not lost it.
    pub thrown: Vec<(usize, Kept)>,
    pub path: Option<String>,
}

/// Identifiers as a file holds them; of a chat that was taken up again and again the last ones.
pub fn ids(v: &Value) -> Vec<String> {
    let all: Vec<String> = v.as_array().map_or(Vec::new(), |a| a.iter().filter_map(Value::as_str).filter(|id| crate::chat::valid_id(id)).map(String::from).collect());
    all[all.len().saturating_sub(MOST)..].to_vec()
}

/// A chat's name: the first words that were written in it, as many as a head has room for. A mission is named by its title,
/// an address by its last part.
pub fn title(lines: &[(bool, String)]) -> String {
    let Some((_, text)) = lines.iter().find(|l| l.0) else { return String::new() };
    let first = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if let Some((_, name)) = first.strip_prefix("VioletOS Mission #").and_then(|r| r.split_once(": ")) {
        return name.trim().into();
    }
    let mut out = String::new();
    for word in first.split_whitespace() {
        let word = if word.contains("://") || word.starts_with("github.com/") { word.trim_end_matches('/').rsplit('/').next().unwrap_or(word) } else { word };
        let more = out.chars().count() + 1 + word.chars().count();
        if !out.is_empty() && more > 26 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        if word.ends_with(['.', '?', '!', ':']) && out.chars().count() > 8 {
            break;
        }
    }
    let out: String = out.trim_end_matches(['.', ',', ':', ';']).chars().take(40).collect();
    let mut letters = out.chars();
    letters.next().map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
}

/// The first message of a chat that goes on from an old one: what was said there, as much of its end as there is room for,
/// then the new words. On the phone only the new words are shown.
pub fn told(old: &[(bool, String)], text: &str) -> String {
    let head = "This goes on from an earlier chat of ours.\n";
    let room = (MESSAGE * 3 / 4).min(MESSAGE.saturating_sub(text.len() + head.len() + 32));
    let mut said = Vec::new();
    let mut used = 0;
    for (you, line) in old.iter().rev() {
        let line = format!("{}: {}\n", if *you { "I" } else { "You" }, line.split_whitespace().collect::<Vec<_>>().join(" "));
        let line = if line.chars().count() > 700 { line.chars().take(699).chain(['\n']).collect() } else { line };
        if used + line.len() > room {
            break;
        }
        used += line.len();
        said.push(line);
    }
    if said.is_empty() {
        return text.into();
    }
    said.reverse();
    format!("{head}{}\nNow: {text}", said.concat())
}

impl Chats {
    pub fn load(path: &str, pairing: &str) -> Chats {
        let read = || -> Option<Vec<Kept>> {
            let raw = std::fs::read(path).ok().filter(|r| r.len() <= FILE)?;
            let v: Value = serde_json::from_slice(&raw).ok()?;
            if v["pairing"].as_str() != Some(pairing) || pairing.is_empty() {
                return None;
            }
            Some(v["chats"].as_array()?.iter().filter_map(Self::read).take(MOST + MORE).collect())
        };
        Chats { list: read().unwrap_or_default(), thrown: Vec::new(), path: Some(path.into()) }
    }

    fn read(v: &Value) -> Option<Kept> {
        let lines: Lines = v["lines"].as_array()?.iter().filter_map(|l| Some((l[0].as_bool()?, l[1].as_str()?.to_string()))).collect();
        let id = v["id"].as_str().filter(|id| crate::chat::valid_id(id))?;
        (!lines.is_empty()).then(|| Kept { id: id.into(), was: ids(&v["was"]), title: v["title"].as_str().unwrap_or("").chars().take(60).collect(), at: v["at"].as_i64().unwrap_or(0), lines })
    }

    pub fn save(&self, pairing: &str) -> std::io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let mut all: Vec<&Kept> = self.list.iter().collect();
        // (as they would come back: the last one first)
        for (at, kept) in self.thrown.iter().rev() {
            all.insert((*at).min(all.len()), kept);
        }
        let mut keep = all.len();
        loop {
            let chats: Vec<Value> = all[..keep].iter().map(|c| json!({"id": c.id, "was": c.was, "title": c.title, "at": c.at, "lines": c.lines})).collect();
            let body = json!({"version": 1, "pairing": pairing, "chats": chats}).to_string();
            if body.len() > FILE && keep > 1 {
                // (some very long ones: the oldest go)
                keep -= 1;
                continue;
            }
            let next = format!("{path}.next");
            let mut file = std::fs::File::create(&next)?;
            file.write_all(body.as_bytes())?;
            drop(file);
            return std::fs::rename(next, path);
        }
    }

    /// Keep a chat that ends, if anything was written in it. The same one again takes its own place.
    pub fn keep(&mut self, id: &str, title_: &str, at: i64, lines: &[(bool, String)]) {
        if !lines.iter().any(|l| l.0) {
            return;
        }
        self.list.retain(|c| c.id != id);
        let name = if title_.is_empty() { title(lines) } else { title_.into() };
        self.list.insert(0, Kept { id: id.into(), was: Vec::new(), title: name, at, lines: lines.to_vec() });
        self.list.truncate(MOST);
    }
    /// The one that was just kept had these identifiers before.
    pub fn had(&mut self, id: &str, was: &[String]) {
        if let Some(c) = self.list.iter_mut().find(|c| c.id == id) {
            c.was = was.to_vec();
        }
    }

    pub fn find(&self, id: &str) -> Option<&Kept> {
        self.list.iter().find(|c| c.id == id)
    }
    pub fn take(&mut self, id: &str) -> Option<Kept> {
        let i = self.list.iter().position(|c| c.id == id)?;
        Some(self.list.remove(i))
    }

    /// Those that were thrown away for good are not among them. (The phone went off before one was out of the file.) True: there was one.
    pub fn without(&mut self, gone: &Gone) -> bool {
        let all = self.list.len();
        self.list.retain(|c| !gone.ids.contains(&c.id));
        self.list.len() < all
    }

    /// The one that stands at `at` is thrown away: it can be had back.
    pub fn throw(&mut self, at: usize) {
        self.thrown.push((at, self.list.remove(at)));
    }
    pub fn bring(&mut self) {
        if let Some((at, kept)) = self.thrown.pop() {
            self.list.insert(at.min(self.list.len()), kept);
        }
    }

    pub fn forget(&mut self) {
        self.list.clear();
        self.thrown.clear();
        if let Some(path) = &self.path {
            let _ = std::fs::remove_file(path);
            let _ = std::fs::remove_file(format!("{path}.next"));
        }
    }
}

/// The chats that were thrown away on this phone for good, as long as the Mac does not know it: by their identifiers, the oldest first. The list of chats is this phone's own; but the Mac
/// has what was said in them among its own, and lets go of that when it is told (docs/agent-protocol.md, `forget_chats`). They belong to the pairing. What is written here is decided: a
/// chat that is still in the other file as well (the phone was switched off between the two) is not one any more.
#[derive(Default)]
pub struct Gone {
    pub ids: Vec<String>,
    pub path: Option<String>,
}
pub const GONE: &str = "/data/agent.gone";
impl Gone {
    pub fn load(path: &str) -> Gone {
        let ids = std::fs::read_to_string(path).unwrap_or_default().lines().map(str::trim).filter(|id| crate::chat::valid_id(id)).take(MOST * 4).map(String::from).collect();
        Gone { ids, path: Some(path.into()) }
    }
    /// It is gone, by every identifier it had.
    pub fn add(&mut self, chat: &Kept) {
        for id in chat.was.iter().chain([&chat.id]) {
            self.ids.retain(|i| i != id);
            self.ids.push(id.clone());
        }
        let over = self.ids.len().saturating_sub(MOST * 4);
        self.ids.drain(..over);
        self.save();
    }
    /// The Mac has let go of these.
    pub fn done(&mut self, ids: &[&str]) {
        self.ids.retain(|i| !ids.contains(&i.as_str()));
        self.save();
    }
    pub fn forget(&mut self) {
        self.ids.clear();
        self.save();
    }
    fn save(&self) {
        let Some(path) = &self.path else { return };
        let done = if self.ids.is_empty() { std::fs::remove_file(path).or(Ok(())) } else { std::fs::write(path, self.ids.join("\n")) };
        if let Err(e) = done {
            println!("agent: could not keep which chats are gone: {e}");
        }
    }
}

/// Whether `text` holds every word that is looked for, in any order.
pub fn found(sought: &str, title: &str, lines: &[(bool, String)]) -> bool {
    let all = std::iter::once(title).chain(lines.iter().map(|l| l.1.as_str())).map(str::to_lowercase).collect::<Vec<_>>();
    sought.to_lowercase().split_whitespace().all(|w| all.iter().any(|l| l.contains(w)))
}

/// When it was, as a list says it: the time today, then "Yesterday", then the day.
pub fn when(at: i64, now: i64, city: usize) -> String {
    use violet::time::{days_from_civil, local, zone};
    let (Some(then), Some(today)) = (local(zone(city), at), local(zone(city), now)) else { return String::new() };
    let day = |l: &violet::time::Local| days_from_civil(l.year, l.month, l.day);
    match day(&today) - day(&then) {
        0 => format!("{}:{:02}", then.hour, then.minute),
        1 => "Yesterday".into(),
        _ => {
            let date = then.date();
            let (month, rest) = date.split_once(' ').unwrap_or((&date, ""));
            format!("{} {month}", rest.trim_end_matches(|c: char| !c.is_ascii_digit()))
        }
    }
}

/// The day alone, where a list says no more of it: "Today", "Yesterday", "Monday" within a week, "2 December" before; nothing when nobody knows. (As My Violet says it.)
pub fn day(at: i64, now: i64, city: usize) -> String {
    use violet::time::{days_from_civil, local, zone};
    const DAYS: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let (true, Some(then), Some(today)) = (at > 0, local(zone(city), at), local(zone(city), now)) else { return String::new() };
    let day = |l: &violet::time::Local| days_from_civil(l.year, l.month, l.day);
    match day(&today) - day(&then) {
        // (a clock that was set back knows of tomorrow)
        ..=0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => DAYS[day(&then).rem_euclid(7) as usize].into(),
        _ => format!("{} {}", then.day, MONTHS[(then.month as usize + 11) % 12]),
    }
}

#[cfg(test)]
mod tests;
