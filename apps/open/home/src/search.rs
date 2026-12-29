//! Home sees visible apps, fixed Settings destinations and the title list
//! published by Notes. Only Notes reads the private snapshots.
use crate::note_search;
use crate::ui::{self, App};
use std::collections::HashMap;
use std::path::Path;

struct Page {
    title: &'static str,
    aliases: &'static [&'static str],
    command: &'static str,
}

// Keep this in step with Settings' requested_section. Never request updates-start.
const PAGES: &[Page] = &[
    Page { title: "Wi-Fi", aliases: &["wireless", "network", "settings wifi"], command: "set ui.settings wifi" },
    Page { title: "Fingerprint", aliases: &["biometrics", "settings fingerprint"], command: "set ui.settings fingerprint" },
    Page { title: "Updates", aliases: &["software update", "system update", "settings updates"], command: "set ui.settings updates" },
    Page { title: "Battery", aliases: &["charge", "charging", "settings battery"], command: "set ui.settings battery" },
];

#[cfg(test)]
pub const PAGE_COUNT: usize = PAGES.len();

// These hit indices occupy the low end of the fixed (non-tile) range.
fn page(id: usize) -> Option<&'static Page> {
    PAGES.get(id.checked_sub(ui::FIXED)?)
}

pub fn installed(app: &App) -> bool {
    !app.name.is_empty() && app.name != "home" && !app.name.starts_with(crate::edit::SUGGEST)
        && app.name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

struct Title {
    slot: usize,
    text: String,
    folded: String,
}

// Pre-fold once when the drawer opens, never read the disk while typing.
#[derive(Default)]
pub struct NoteIndex {
    revision: u64,
    titles: Vec<Title>,
}

const FIRST_NOTE: usize = ui::FIXED + PAGES.len();

impl NoteIndex {
    pub fn load(apps: &[App]) -> Self {
        if !apps.iter().any(|a| a.name == "notes") || !crate::edit::read_image_apps().contains("notes") {
            return Self::default();
        }
        note_search::read_index(&Path::new("/data").join(note_search::TITLES_FILE)).map(Self::from).unwrap_or_default()
    }

    fn get(&self, id: usize) -> Option<&Title> {
        self.titles.get(id.checked_sub(FIRST_NOTE)?)
    }
}

impl From<note_search::Index> for NoteIndex {
    fn from((revision, rows): note_search::Index) -> Self {
        let titles = rows.into_iter().map(|(slot, text)| Title { slot, folded: fold(&text), text }).collect();
        Self { revision, titles }
    }
}

pub fn label<'a>(apps: &'a [App], notes: &NoteIndex, id: usize, studio: bool) -> (String, &'a str) {
    if let Some(note) = notes.get(id) {
        let title = if studio { format!("{} · Notes", note.text) } else { note.text.clone() };
        return (title, "notes");
    }
    if let Some(p) = page(id) {
        let title = if studio { format!("{} · Settings", p.title) } else { p.title.to_string() };
        return (title, "settings");
    }
    let app = &apps[id];
    (crate::edit::renamed(&app.name).unwrap_or_else(|| ui::display_label(app).to_owned()), &app.name)
}

fn fold(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, ' ' | '-' | '_' | '‑')).flat_map(char::to_lowercase).collect()
}

// Exact, prefix, substring, then an ordered subsequence. Prefer early matches
// and short gaps. Punctuation is always literal, with no pattern syntax.
fn score(label: &str, query: &str) -> Option<(u8, usize)> {
    score_folded(&fold(label), query)
}

fn score_folded(text: &str, query: &str) -> Option<(u8, usize)> {
    if text == query { return Some((0, 0)); }
    if let Some(at) = text.find(query) {
        return Some((if at == 0 { 1 } else { 2 }, at));
    }
    let mut chars = text.chars();
    let mut gaps = 0;
    for c in query.chars() {
        gaps += chars.position(|ch| ch == c)?;
    }
    Some((3, gaps))
}

/// Where a hit stands among the others. In Studio what one opens by its name comes first: an app or a page of Settings that has the word before
/// every note that has it, and before both of what only has its letters somewhere. (Return opens the first one: with a note called "Map" it
/// would not be Maps any more. Before Studio all of them are in one row, by how well they fit.)
fn order(id: usize, score: (u8, usize), studio: bool) -> (u8, (u8, usize), usize) {
    (if studio { u8::from(id >= FIRST_NOTE) + if score.0 == 3 { 2 } else { 0 } } else { 0 }, score, id)
}
/// What it is of, if it is no app: a word beside its name.
pub fn of(notes: &NoteIndex, id: usize) -> Option<&'static str> {
    if notes.get(id).is_some() { Some("Notes") } else { page(id).map(|_| "Settings") }
}

pub fn rank(apps: &[App], names: &HashMap<String, String>, notes: &NoteIndex, query: &str, limit: usize) -> Vec<usize> {
    if query.chars().any(char::is_control) { return vec![]; }
    let q = fold(query.trim());
    if q.is_empty() { return vec![]; }

    // Only keep as many hits as fit above the keyboard. The original launcher
    // index breaks ties, so hits do not jump as a HashMap changes order.
    let studio = violet::faceplate::studio::on();
    let mut hits = Vec::with_capacity(limit + 1);
    let mut add = |id, best: Option<(u8, usize)>| {
        if let Some(own) = best.map(|score| order(id, score, studio)) {
            let at = hits.partition_point(|&hit| hit < own);
            if at < limit {
                hits.insert(at, own);
                hits.truncate(limit);
            }
        }
    };
    for (i, app) in apps.iter().enumerate().filter(|(_, a)| installed(a)) {
        let label = names.get(&app.name).map_or_else(|| ui::display_label(app), String::as_str);
        let mut best = score(label, &q);
        if !label.eq_ignore_ascii_case(&app.name) {
            best = best.into_iter().chain(score(&app.name, &q)).min();
        }
        add(i, best);
        if app.name == "notes" {
            for (j, note) in notes.titles.iter().enumerate() {
                add(FIRST_NOTE + j, score_folded(&note.folded, &q));
            }
        }
        if app.name == "settings" {
            for (j, p) in PAGES.iter().enumerate() {
                let best = p.aliases.iter().copied().chain([p.title]).filter_map(|s| score(s, &q)).min();
                add(ui::FIXED + j, best);
            }
        }
    }
    hits.into_iter().map(|(_, _, id)| id).collect()
}

/// Freeze the chosen destination across the drawer's dismissal animation.
/// Only catalog IDs and fixed commands ever reach the launcher.
pub struct Target {
    pub name: String,
    page: Option<&'static Page>,
    note: Option<note_search::Request>,
}

impl Target {
    pub fn resolve(apps: &[App], notes: &NoteIndex, id: usize) -> Option<Self> {
        let page = page(id);
        let note = notes.get(id).map(|entry| (notes.revision, entry.slot));
        let app = if note.is_some() {
            apps.iter().find(|a| a.name == "notes")?
        } else if page.is_some() {
            apps.iter().find(|a| a.name == "settings")?
        } else {
            apps.get(id).filter(|a| installed(a))?
        };
        Some(Self { name: app.name.clone(), page, note })
    }

    pub fn open(&self, apps: &[App], origin: Option<violet::Rect>, sys: impl FnMut(&str) -> String) -> String {
        self.open_at(Path::new(note_search::REQUEST), apps, origin, sys)
    }

    fn open_at(&self, request: &Path, apps: &[App], origin: Option<violet::Rect>, mut sys: impl FnMut(&str) -> String) -> String {
        if let Some(note) = self.note {
            // Notes can leave the visible catalog while the drawer closes.
            if !apps.iter().any(|a| a.name == self.name) { return "error Notes unavailable".into(); }
            let bytes = serde_json::to_vec(&note).unwrap();
            if note_search::replace(request, &request.with_extension("new"), &bytes).is_err() {
                let _ = std::fs::remove_file(request);
                return "error opening note".into();
            }
        }
        if let Some(page) = self.page {
            let reply = sys(page.command);
            if reply != "ok" { return reply; }
        }
        let path = format!("/apps/{}", self.name);
        let command = origin.map_or_else(|| format!("open {path}"), |r|
            format!("open {path} {} {} {} {}", r.x0, r.y0, r.width(), r.height()));
        let reply = sys(&command);
        if self.note.is_some() && reply != "ok" {
            let _ = std::fs::remove_file(request);
        }
        if self.page.is_some() && reply != "ok" {
            sys("set ui.settings -");
        }
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, title: &str) -> App {
        App { name: name.into(), title: title.into() }
    }

    #[test]
    fn exact_prefix_substring_and_fuzzy_matches_keep_stable_ties() {
        let apps = [
            app("one", "Night Orders Today"), app("two", "My Notes"),
            app("three", "Notebook"), app("four", "Notice"), app("five", "Not"),
        ];
        let names = HashMap::new();
        let notes = NoteIndex::default();
        assert_eq!(rank(&apps, &names, &notes, " nOt ", 8), [4, 2, 3, 1, 0]);
        assert_eq!(rank(&apps, &names, &notes, "not", 3), [4, 2, 3]);
        assert_eq!(rank(&apps, &names, &notes, "ntbk", 8), [2]);
        assert!(rank(&apps, &names, &notes, "kbnt", 8).is_empty());
    }

    #[test]
    fn renames_unicode_and_punctuation_are_literal_and_empty_queries_match_nothing() {
        let apps = [app("editor", "Text"), app("tools", "C++ [a.*]")];
        let names = HashMap::from([("editor".into(), "Études".into())]);
        let notes = NoteIndex::default();
        assert_eq!(rank(&apps, &names, &notes, "ÉTU", 8), [0]);
        assert_eq!(rank(&apps, &names, &notes, "editor", 8), [0]);
        assert_eq!(rank(&apps, &names, &notes, "C++ [a.*]", 8), [1]);
        for q in ["", "   ", "-_", "\0", "e\nd", ".*?", "../", "🍃", &"é".repeat(256)] {
            assert!(rank(&apps, &names, &notes, q, 8).is_empty(), "{q:?}");
        }
    }

    #[test]
    fn only_visible_app_ids_and_fixed_settings_pages_reach_the_launcher() {
        let apps = [
            app("notes", "Notes"), app("settings", "Settings"),
            app("suggest-demo", "Demo"), app("../hidden", "Hidden"), app("bad id", "Demo"),
        ];
        let names = HashMap::new();
        let notes = NoteIndex::default();
        for q in ["demo", "hidden", "updates-start", "wifi\nopen /apps/other"] {
            assert!(rank(&apps, &names, &notes, q, 8).is_empty());
        }
        for id in [2, 3, 4, 5, ui::WIFI, usize::MAX] {
            assert!(Target::resolve(&apps, &notes, id).is_none());
        }
        for (q, expected) in [
            ("nts", vec!["open /apps/notes"]),
            ("wi‑fi", vec!["set ui.settings wifi", "open /apps/settings"]),
            ("fngprt", vec!["set ui.settings fingerprint", "open /apps/settings"]),
            ("software update", vec!["set ui.settings updates", "open /apps/settings"]),
            ("battery", vec!["set ui.settings battery", "open /apps/settings"]),
            ("charging", vec!["set ui.settings battery", "open /apps/settings"]),
        ] {
            let id = rank(&apps, &names, &notes, q, 8)[0];
            let target = Target::resolve(&apps, &notes, id).unwrap();
            let mut calls = vec![];
            assert_eq!(target.open(&apps, None, |cmd| { calls.push(cmd.to_string()); "ok".into() }), "ok");
            assert_eq!(calls, expected);
        }
        assert!(rank(&apps[..1], &names, &notes, "wifi", 8).is_empty());
        assert!(Target::resolve(&apps[..1], &notes, ui::FIXED).is_none());
    }

    #[test]
    fn failed_navigation_stops_and_failed_launch_clears_the_page_hint() {
        let apps = [app("settings", "Settings")];
        let target = Target::resolve(&apps, &NoteIndex::default(), ui::FIXED).unwrap();
        let mut calls = vec![];
        let reply = target.open(&apps, None, |cmd| { calls.push(cmd.to_string()); "error".into() });
        assert_eq!(reply, "error");
        assert_eq!(calls, ["set ui.settings wifi"]);
        calls.clear();
        let reply = target.open(&apps, Some(violet::Rect::new(1, 2, 11, 22)), |cmd| {
            calls.push(cmd.to_string());
            if cmd.starts_with("open ") { "error".into() } else { "ok".into() }
        });
        assert_eq!(reply, "error");
        assert_eq!(calls, ["set ui.settings wifi", "open /apps/settings 1 2 10 20", "set ui.settings -"]);
    }

    #[test]
    fn titles_compete_with_apps_and_pages_only_when_notes_is_visible() {
        // (before Studio they do: `order`)
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let apps = [app("settings", "Settings"), app("maps", "Maps"), app("notes", "Notes")];
        let notes = NoteIndex::from((8, vec![
            (5, "Map".into()), (11, "A map".into()), (2, "Wi-Fi backup".into()), (6, "C++ [a.*]".into()),
        ]));
        let names = HashMap::new();
        assert_eq!(rank(&apps, &names, &notes, "map", 8), [FIRST_NOTE, 1, FIRST_NOTE + 1]);
        assert_eq!(rank(&apps, &names, &notes, "wif", 8), [ui::FIXED, FIRST_NOTE + 2]);
        assert_eq!(rank(&apps, &names, &notes, "wfbc", 8), [FIRST_NOTE + 2]);
        assert_eq!(rank(&apps, &names, &notes, "C++ [a.*]", 8), [FIRST_NOTE + 3]);
        for query in ["", " ", "\n", ".*?", "\0"] {
            assert!(rank(&apps, &names, &notes, query, 8).is_empty());
        }
        assert_eq!(rank(&apps[..2], &names, &notes, "map", 8), [1]);
        assert!(Target::resolve(&apps[..2], &notes, FIRST_NOTE).is_none());
        assert!(Target::resolve(&apps, &notes, FIRST_NOTE + 4).is_none());
        assert_eq!(label(&apps, &notes, FIRST_NOTE, true), ("Map · Notes".into(), "notes"));
    }

    /// In Studio what is opened by its name stands before the notes that have the word, and those before what only has its letters somewhere: nothing that fits is pushed out by that.
    #[test]
    fn in_studio_a_note_comes_after_the_apps_and_before_a_guess() {
        use violet::faceplate::look;
        let _look = look::hold_worn();
        look::wear(look::settings_from(look::PHONE_BASE));
        let apps = [app("settings", "Settings"), app("maps", "Maps"), app("notes", "Notes"), app("m", "Moving air pump"), app("n", "My app"), app("o", "Music, a playlist"), app("p", "Meta app")];
        let notes = NoteIndex::from((8, vec![(5, "Map".into()), (11, "A map".into()), (2, "Wi-Fi backup".into()), (6, "Milk, apples".into())]));
        let (names, note) = (HashMap::new(), |n: usize| FIRST_NOTE + n);
        let found = rank(&apps, &names, &notes, "map", 8);
        assert_eq!(found[..3], [1, note(0), note(1)], "{found:?}");
        assert!(found[3..].iter().take(4).all(|id| *id < apps.len()) && found.last() == Some(&note(3)), "{found:?}");
        assert_eq!(rank(&apps, &names, &notes, "map", 5)[..3], [1, note(0), note(1)]);
        assert_eq!(rank(&apps, &names, &notes, "wif", 8), [ui::FIXED, note(2)]);
        assert_eq!([1, ui::FIXED, note(0)].map(|id| of(&notes, id)), [None, Some("Settings"), Some("Notes")]);
        look::wear(look::Settings::default());
    }

    #[test]
    fn open_note_freezes_only_the_revision_and_slot_and_cleans_up_on_failure() {
        let apps = [app("notes", "Notes")];
        let notes = NoteIndex::from((55, vec![(9, "../open /apps/other".into())]));
        let target = Target::resolve(&apps, &notes, FIRST_NOTE).unwrap();
        drop(notes);
        let request = std::env::temp_dir().join(format!(".notes-open-{}", std::process::id()));
        let refreshed = [app("maps", "Maps"), app("notes", "Notes")];
        for reply in ["ok", "error unavailable"] {
            let mut calls = vec![];
            let answer = target.open_at(&request, &refreshed, None, |cmd| {
                calls.push(cmd.to_owned());
                assert_eq!(std::fs::read(&request).unwrap(), b"[55,9]");
                reply.into()
            });
            assert_eq!(answer, reply);
            assert_eq!(calls, ["open /apps/notes"]);
            assert_eq!(request.exists(), reply == "ok");
        }
        assert_ne!(target.open_at(&request, &refreshed[..1], None, |_| panic!("Notes disappeared during dismissal")), "ok");
        assert!(!request.exists());
        let missing = request.join("absent");
        assert_ne!(target.open_at(&missing, &apps, None, |_| panic!("unpublished selection")), "ok");
    }

    #[test]
    fn malformed_or_excessive_title_lists_are_ignored() {
        let path = std::env::temp_dir().join(format!("note-titles-{}", std::process::id()));
        assert!(note_search::read_index(&path).is_none());
        for bad in ["[", "[4,[[0,\"line\\nbreak\"]]]", "[4,[[0,\" \"]]]",
            &format!("[4,[[0,\"{}\"]]]", "x".repeat(note_search::MAX_TITLE_BYTES + 1)),
            &format!("[4,[{}[2,\"last\"]]]", "[0,\"a\"],".repeat(note_search::MAX_TITLES)),
            &" ".repeat(600_000)] {
            std::fs::write(&path, bad).unwrap();
            assert!(note_search::read_index(&path).is_none());
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn large_catalog_keeps_a_bounded_result_set_per_keystroke() {
        let mut apps: Vec<_> = (0..1024).map(|i| app(&format!("app-{i}"), &format!("Application {i}"))).collect();
        apps.push(app("settings", "Settings"));
        apps.push(app("notes", "Notes"));
        let names = HashMap::new();
        let rows = (0..note_search::MAX_TITLES).map(|i| (i, format!("Journal {i:04} {}", "x".repeat(240)))).collect();
        let notes = NoteIndex::from((5, rows));
        let keys = ["a", "ap", "appl", "appl4", "app102", "apn", "wifi", "journal", "jnl1023", "no match"];
        let mut times = vec![];
        for q in keys {
            let start = std::time::Instant::now();
            let hits = rank(&apps, &names, &notes, q, 8);
            times.push(start.elapsed());
            assert!(hits.len() <= 8);
            if q == "app102" { assert_eq!(hits[0], 102); }
            if q == "jnl1023" { assert_eq!(hits, [FIRST_NOTE + 1023]); }
        }
        // Report the timing without imposing a wall-clock assertion on shared CI.
        let mean = times.iter().sum::<std::time::Duration>() / keys.len() as u32;
        println!("{} apps, {} notes: {mean:?} mean per query, {:?} worst", apps.len(), notes.titles.len(), times.iter().max().unwrap());
    }
}
