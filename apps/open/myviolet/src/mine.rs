//! Your applications (faceplate os/mine.js, 8 Dec): what Violet has built for you, as draft
//! content until the phone keeps a record of it. Each one: its id, its name as it was made, its
//! picture (one of the marker drawings), when it was made, what it is for, whether its source is
//! open (a repository on GitHub under your name) and how large it is.
//!
//! What changes is kept in the shared settings, so My Violet and the Store say the same:
//! `fp.names.<id>` (a new name: spaces as `+`, since a setting is one word; `-` is no new name),
//! `fp.openSource` and `fp.closedSource` (ids, comma separated: opened, or made private, here)
//! and `fp.mineHome` (the ids put on Home). The Store reads this file too (`#[path]`).

pub struct Mine {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub made: &'static str,
    pub line: &'static str,
    pub open: bool,
    pub repo: &'static str,
    pub size: &'static str,
    pub uses: usize,
}

pub const MINE: [Mine; 5] = [
    Mine { id: "mine-rounds", name: "Rounds", icon: "clock", made: "6 Dec", line: "Work in rounds of 25 minutes, today\u{2019}s counted under the clock.", open: false, repo: "", size: "0.3 MB", uses: 0 },
    Mine { id: "mine-tides", name: "Tide Table", icon: "weather", made: "5 Dec", line: "High and low water for the harbour, for the week.", open: true, repo: "Leanderlorenzo/tide-table", size: "0.4 MB", uses: 2 },
    Mine { id: "mine-plants", name: "Plant Diary", icon: "calendar", made: "4 Dec", line: "When each plant was watered, and which one is thirsty.", open: false, repo: "", size: "0.2 MB", uses: 1 },
    Mine { id: "mine-dice", name: "Dice for Two", icon: "dice", made: "3 Dec", line: "Two dice, thrown by shaking the phone; the score of both players.", open: true, repo: "Leanderlorenzo/dice-for-two", size: "0.1 MB", uses: 0 },
    Mine { id: "mine-sky", name: "Night Sky", icon: "orbit", made: "1 Dec", line: "The planets above you tonight, and when each one rises.", open: false, repo: "", size: "0.6 MB", uses: 1 },
];

/// The file the Store leaves for My Violet: the id of the application whose page to show.
pub const ASKED: &str = "/tmp/.faceplate-mine";

pub fn index(id: &str) -> Option<usize> {
    MINE.iter().position(|a| a.id == id)
}

fn get(key: &str) -> String {
    let v = violet::sys(&format!("get {key}"));
    let v = v.trim();
    if v.starts_with("error") { String::new() } else { v.to_string() }
}

fn set(key: &str, value: &str) {
    violet::sys(&format!("set {key} {}", if value.is_empty() { "-" } else { value }));
}

fn list(key: &str) -> Vec<String> {
    get(key).split(',').filter(|s| !s.is_empty() && *s != "-").map(String::from).collect()
}

fn set_list(key: &str, ids: &[String]) {
    set(key, &ids.join(","));
}

/// A name as one word for a setting, and back.
fn encode(name: &str) -> String {
    name.replace('%', "%25").replace('+', "%2B").replace(' ', "+")
}

fn decode(word: &str) -> String {
    word.replace('+', " ").replace("%2B", "+").replace("%25", "%")
}

/// How your applications stand now (read once per change, not per frame).
#[derive(Clone, Default)]
pub struct State {
    names: Vec<Option<String>>,
    open: Vec<bool>,
    home: Vec<bool>,
}

impl State {
    pub fn read() -> Self {
        let opened = list("fp.openSource");
        let closed = list("fp.closedSource");
        let home = list("fp.mineHome");
        State {
            names: MINE
                .iter()
                .map(|a| Some(get(&format!("fp.names.{}", a.id))).filter(|v| !v.is_empty() && v != "-").map(|v| decode(&v)))
                .collect(),
            open: MINE.iter().map(|a| opened.iter().any(|x| x == a.id) || (a.open && !closed.iter().any(|x| x == a.id))).collect(),
            home: MINE.iter().map(|a| home.iter().any(|x| x == a.id)).collect(),
        }
    }

    /// As made, nothing changed since (no settings read).
    pub fn default_for_tests() -> Self {
        State { names: vec![None; MINE.len()], open: MINE.iter().map(|a| a.open).collect(), home: vec![false; MINE.len()] }
    }

    /// The name it goes by now.
    pub fn name(&self, i: usize) -> &str {
        self.names.get(i).and_then(|n| n.as_deref()).unwrap_or(MINE[i].name)
    }

    pub fn open(&self, i: usize) -> bool {
        self.open.get(i).copied().unwrap_or(MINE[i].open)
    }

    pub fn on_home(&self, i: usize) -> bool {
        self.home.get(i).copied().unwrap_or(false)
    }

    pub fn open_count(&self) -> usize {
        (0..MINE.len()).filter(|&i| self.open(i)).count()
    }

    /// Its repository: the one it has, or github.com/<you>/<its name as a slug>.
    pub fn repo(&self, i: usize) -> String {
        if !MINE[i].repo.is_empty() {
            return MINE[i].repo.to_string();
        }
        let who = Some(get("fp.missionsGithub")).filter(|v| !v.is_empty() && v != "-").unwrap_or_else(|| "Leanderlorenzo".into());
        format!("{}/{}", who.trim_start_matches('@'), slug(self.name(i)))
    }

    pub fn rename(&mut self, i: usize, to: &str) {
        let to = to.trim();
        if to.is_empty() {
            return;
        }
        let keep = (to != MINE[i].name).then(|| to.to_string());
        set(&format!("fp.names.{}", MINE[i].id), &keep.as_deref().map(encode).unwrap_or_default());
        self.names[i] = keep;
    }

    pub fn set_open(&mut self, i: usize, to: bool) {
        let id = MINE[i].id.to_string();
        let mut opened: Vec<String> = list("fp.openSource").into_iter().filter(|x| *x != id).collect();
        let mut closed: Vec<String> = list("fp.closedSource").into_iter().filter(|x| *x != id).collect();
        if to { opened.push(id) } else { closed.push(id) }
        set_list("fp.openSource", &opened);
        set_list("fp.closedSource", &closed);
        self.open[i] = to;
    }

    pub fn set_home(&mut self, i: usize, to: bool) {
        let id = MINE[i].id.to_string();
        let mut home: Vec<String> = list("fp.mineHome").into_iter().filter(|x| *x != id).collect();
        if to {
            home.push(id);
        }
        set_list("fp.mineHome", &home);
        self.home[i] = to;
    }
}

/// A name as a repository's: lower case, runs of anything else one dash.
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_go_through_a_setting_as_one_word() {
        for n in ["Tide Table", "A+B 100%", "Rounds"] {
            let w = encode(n);
            assert!(!w.contains(' '));
            assert_eq!(decode(&w), n);
        }
        assert_eq!(slug("Dice for Two"), "dice-for-two");
        assert_eq!(slug("Rounds"), "rounds");
    }
}
