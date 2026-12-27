//! Home search only sees the visible launcher catalog and the pages Settings
//! accepts for navigation. Notes stores private documents, not public filenames.
use crate::ui::{self, App};
use std::collections::HashMap;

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

pub fn label(apps: &[App], id: usize, studio: bool) -> (String, &str) {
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
    let text = fold(label);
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

pub fn rank(apps: &[App], names: &HashMap<String, String>, query: &str, limit: usize) -> Vec<usize> {
    if query.chars().any(char::is_control) { return vec![]; }
    let q = fold(query.trim());
    if q.is_empty() { return vec![]; }

    // Only keep as many hits as fit above the keyboard. The original launcher
    // index breaks ties, so hits do not jump as a HashMap changes order.
    let mut hits = Vec::with_capacity(limit + 1);
    let mut add = |id, best| {
        if let Some(score) = best {
            let at = hits.partition_point(|&hit| hit < (score, id));
            if at < limit {
                hits.insert(at, (score, id));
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
        if app.name == "settings" {
            for (j, p) in PAGES.iter().enumerate() {
                let best = p.aliases.iter().copied().chain([p.title]).filter_map(|s| score(s, &q)).min();
                add(ui::FIXED + j, best);
            }
        }
    }
    hits.into_iter().map(|(_, id)| id).collect()
}

/// Freeze the chosen destination across the drawer's dismissal animation.
/// Only catalog IDs and fixed commands ever reach the launcher.
pub struct Target {
    pub name: String,
    page: Option<&'static Page>,
}

impl Target {
    pub fn resolve(apps: &[App], id: usize) -> Option<Self> {
        let page = page(id);
        let app = if page.is_some() {
            apps.iter().find(|a| a.name == "settings")?
        } else {
            apps.get(id).filter(|a| installed(a))?
        };
        Some(Self { name: app.name.clone(), page })
    }

    pub fn open(&self, origin: Option<violet::Rect>, mut sys: impl FnMut(&str) -> String) -> String {
        if let Some(page) = self.page {
            let reply = sys(page.command);
            if reply != "ok" { return reply; }
        }
        let path = format!("/apps/{}", self.name);
        let command = origin.map_or_else(|| format!("open {path}"), |r|
            format!("open {path} {} {} {} {}", r.x0, r.y0, r.width(), r.height()));
        let reply = sys(&command);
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
        assert_eq!(rank(&apps, &names, " nOt ", 8), [4, 2, 3, 1, 0]);
        assert_eq!(rank(&apps, &names, "not", 3), [4, 2, 3]);
        assert_eq!(rank(&apps, &names, "ntbk", 8), [2]);
        assert!(rank(&apps, &names, "kbnt", 8).is_empty());
    }

    #[test]
    fn renames_unicode_and_punctuation_are_literal_and_empty_queries_match_nothing() {
        let apps = [app("editor", "Text"), app("tools", "C++ [a.*]")];
        let names = HashMap::from([("editor".into(), "Études".into())]);
        assert_eq!(rank(&apps, &names, "ÉTU", 8), [0]);
        assert_eq!(rank(&apps, &names, "editor", 8), [0]);
        assert_eq!(rank(&apps, &names, "C++ [a.*]", 8), [1]);
        for q in ["", "   ", "-_", "\0", "e\nd", ".*?", "../", "🍃", &"é".repeat(256)] {
            assert!(rank(&apps, &names, q, 8).is_empty(), "{q:?}");
        }
    }

    #[test]
    fn only_visible_app_ids_and_fixed_settings_pages_reach_the_launcher() {
        let apps = [
            app("notes", "Notes"), app("settings", "Settings"),
            app("suggest-demo", "Demo"), app("../hidden", "Hidden"), app("bad id", "Demo"),
        ];
        let names = HashMap::new();
        for q in ["demo", "hidden", "updates-start", "wifi\nopen /apps/other"] {
            assert!(rank(&apps, &names, q, 8).is_empty());
        }
        for id in [2, 3, 4, 5, ui::WIFI, usize::MAX] {
            assert!(Target::resolve(&apps, id).is_none());
        }
        for (q, expected) in [
            ("nts", vec!["open /apps/notes"]),
            ("wi‑fi", vec!["set ui.settings wifi", "open /apps/settings"]),
            ("fngprt", vec!["set ui.settings fingerprint", "open /apps/settings"]),
            ("software update", vec!["set ui.settings updates", "open /apps/settings"]),
            ("battery", vec!["set ui.settings battery", "open /apps/settings"]),
            ("charging", vec!["set ui.settings battery", "open /apps/settings"]),
        ] {
            let id = rank(&apps, &names, q, 8)[0];
            let target = Target::resolve(&apps, id).unwrap();
            let mut calls = vec![];
            assert_eq!(target.open(None, |cmd| { calls.push(cmd.to_string()); "ok".into() }), "ok");
            assert_eq!(calls, expected);
        }
        assert!(rank(&apps[..1], &names, "wifi", 8).is_empty());
        assert!(Target::resolve(&apps[..1], ui::FIXED).is_none());
    }

    #[test]
    fn failed_navigation_stops_and_failed_launch_clears_the_page_hint() {
        let target = Target::resolve(&[app("settings", "Settings")], ui::FIXED).unwrap();
        let mut calls = vec![];
        let reply = target.open(None, |cmd| { calls.push(cmd.to_string()); "error".into() });
        assert_eq!(reply, "error");
        assert_eq!(calls, ["set ui.settings wifi"]);
        calls.clear();
        let reply = target.open(Some(violet::Rect::new(1, 2, 11, 22)), |cmd| {
            calls.push(cmd.to_string());
            if cmd.starts_with("open ") { "error".into() } else { "ok".into() }
        });
        assert_eq!(reply, "error");
        assert_eq!(calls, ["set ui.settings wifi", "open /apps/settings 1 2 10 20", "set ui.settings -"]);
    }

    #[test]
    fn large_catalog_keeps_a_bounded_result_set_per_keystroke() {
        let mut apps: Vec<_> = (0..1024).map(|i| app(&format!("app-{i}"), &format!("Application {i}"))).collect();
        apps.push(app("settings", "Settings"));
        let names = HashMap::new();
        let keys = ["a", "ap", "appl", "appl4", "app102", "apn", "wifi", "no match"];
        let mut times = vec![];
        for q in keys {
            let start = std::time::Instant::now();
            let hits = rank(&apps, &names, q, 8);
            times.push(start.elapsed());
            assert!(hits.len() <= 8);
            if q == "app102" { assert_eq!(hits[0], 102); }
        }
        // Report the timing without imposing a wall-clock assertion on shared CI.
        let mean = times.iter().sum::<std::time::Duration>() / keys.len() as u32;
        println!("{} apps: {mean:?} mean per query, {:?} worst", apps.len(), times.iter().max().unwrap());
    }
}
