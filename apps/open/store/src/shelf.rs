//! What stands on the App Store's shelves, and in which words: the applications of the phone and those makers put on
//! GitHub under the topic `violetos` (catalogue.rs, github.rs), each with a name, one line and a text made from what its
//! maker wrote about it. Nothing here draws or asks the network, so all of it can be checked.
use crate::catalogue::Entry;
use crate::github::RemoteRepo;
use violet::shop::find;

/// The four categories, each with the sign that stands for an application of it that has no picture.
pub const KINDS: [(&str, &str); 4] = [("Games", "arcade"), ("Tools", "calculator"), ("Media", "music"), ("Other", "myviolet")];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// What the store knows it by (catalogue.rs `Entry::key`), and its name on the phone.
    pub key: String,
    pub id: String,
    pub name: String,
    /// Its maker on GitHub; empty for what is part of Violet.
    pub by: String,
    pub line: String,
    pub text: String,
    /// Its category's place in `KINDS`.
    pub kind: u8,
    /// Where its code is, "owner/name"; empty: nowhere to be seen.
    pub repo: String,
    /// Its marker drawing, where it has one.
    pub sign: String,
    /// When it came into the store, YYYY-MM-DD, and when its code changed last (seconds since 1970).
    pub indexed: bool,
    pub reviewed: bool,
    pub since: String,
    pub pushed: i64,
    pub stars: u32,
    pub forks: u32,
    pub here: bool,
    /// Came through the store or the Agent: it can be taken off again.
    pub removable: bool,
    /// The Agent made it here: it is on this phone and nowhere else.
    pub own: bool,
    pub size: Option<u64>,
    pub uses: Vec<String>,
}

/// The one line of an application the phone's own words are better known for.
const LINES: &[(&str, &str)] = &[
    ("moonlander", "Land softly on the pad"),
    ("hypernova", "Outlast a dying star"),
    ("orbit", "One touch turns you"),
    ("stack", "Set each block squarely"),
    ("bastion", "One tower against all of them"),
    ("skybreak", "Fly low, fly fast"),
    ("violetcity", "A city, block by block"),
    ("meld", "Two become one"),
    ("chess", "You against the phone"),
    ("ladybird", "The web, drawn by Ladybird"),
    ("camera", "Stills and film from both lenses"),
    ("weather", "The sky over where you are"),
    ("music", "Your tapes, and what is on them"),
    ("recorder", "Speak, and it is kept"),
    ("notes", "What you want to remember"),
    ("calculator", "Sums, quickly"),
    ("compass", "Which way is north"),
    ("health", "How you are doing"),
    ("maps", "Where things are"),
    ("pixels", "Draw, dot by dot"),
    ("missions", "What Violet needs next"),
    ("arcade", "Your games in one place"),
    ("agent", "Ask, and it is made"),
    ("settings", "How your phone behaves"),
    ("osstore", "Changes to Violet itself"),
    ("myviolet", "What you made with Violet"),
    ("messages", "Letters without a network"),
    ("community", "The people who build Violet"),
    ("wireguard", "Your own way through the net"),
    ("kino", "Films and live channels"),
    ("afterglow", "Films, streamed"),
    ("locomo", "Music, streamed"),
];

/// The first letter large.
fn upper(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// A name as people write one: every word begins large, but the small ones between.
fn is_name(s: &str) -> bool {
    const SMALL: [&str; 9] = ["and", "of", "the", "for", "in", "on", "a", "to", "&"];
    let words: Vec<&str> = s.split_whitespace().collect();
    (1..=4).contains(&words.len()) && s.chars().count() <= 24 && words.iter().enumerate().all(|(i, w)| i > 0 && SMALL.contains(w) || w.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit()))
}

/// What a sentence says beyond that it runs here.
fn plain(sentence: &str) -> String {
    let mut s = sentence.trim().trim_end_matches(['.', ' ']).to_string();
    for (what, to) in [(" for VioletOS on ", " on "), (" on VioletOS", ""), (" for VioletOS", ""), ("Native VioletOS ", ""), ("VioletOS ", ""), (" for AArch64", ""), (" AArch64", "")] {
        s = s.replace(what, to);
    }
    // (a mission's number says nothing to who reads it)
    if let Some(i) = s.find(" for Mission #") {
        s.truncate(i);
    }
    upper(s.trim())
}

/// A maker's description as a name (where it begins with one), one line and a text.
pub fn tidy(name: &str, description: &str) -> (String, String, String) {
    let d = description.trim();
    // (a repository called sumdoku-violetos holds Sumdoku)
    let mut name = [" Violetos", " VioletOS", " Violet"].iter().find_map(|end| name.strip_suffix(end)).filter(|n| !n.is_empty()).unwrap_or(name).to_string();
    let mut rest = d;
    // "Night Shift · Native VioletOS game …", "Capta for VioletOS: capture …", "Little, a Python app for VioletOS"
    let cut = [" · ", " \u{2014} ", " - ", ": ", " for VioletOS", ", a Python app", ", a Rust app"].iter().filter_map(|m| d.find(m).map(|i| (i, *m))).min_by_key(|(i, _)| *i);
    if let Some((i, mark)) = cut {
        let dot = !mark.contains("VioletOS") && !mark.contains(" app");
        if is_name(&d[..i]) {
            name = d[..i].to_string();
            rest = &d[i + if dot { mark.len() } else { 0 }..];
        } else if dot && mark != ": " && d[..i].to_lowercase().contains("test app") {
            rest = &d[i + mark.len()..];
        }
    }
    for lead in [", a Python app", ", a Rust app", " for VioletOS"] {
        rest = rest.strip_prefix(lead).unwrap_or(rest);
    }
    let rest = rest.trim_start_matches([':', '.', ',', ' ']);
    let said: Vec<String> = rest
        .split(". ")
        .map(plain)
        .filter(|s| s.len() > 3 && !matches!(s.as_str(), "Game" | "App") && !s.starts_with("Mission #") && !s.starts_with("Crossfire"))
        .collect();
    let text = said.iter().map(|s| format!("{s}.")).collect::<Vec<_>>().join(" ");
    let line = said.first().map_or(String::new(), |s| short(s));
    (name, line, text)
}

/// As many letters as the line under a name holds.
const LINE: usize = 36;

/// The sentence, or what of it stands before a break; empty when neither fits the line.
fn short(s: &str) -> String {
    let fits = |t: &str| t.chars().count() <= LINE;
    if fits(s) {
        return s.into();
    }
    let breaks = [", ", ": ", "; ", " with ", " as ", " through ", " (", " and "];
    let mut at: Vec<usize> = breaks.iter().flat_map(|b| s.match_indices(b).map(|(i, _)| i)).filter(|&i| s[..i].chars().count() >= 12 && fits(&s[..i])).collect();
    at.sort();
    at.last().map_or(String::new(), |&i| s[..i].to_string())
}

/// Which category an application is in, by what its maker says of it.
fn kind_of(words: &str) -> u8 {
    let has = |keys: &[&str]| keys.iter().any(|k| words.contains(k));
    if has(&["collection", "launcher", "app-store"]) {
        3
    } else if has(&["hypernova", "moonlander", "skybreak", "violetcity", "orbit", "bastion", "meld", "chess", "game", "arcade", "shooter", "lander", "puzzle", "marble", "dead-west", "dead west", "chase", "bounce"]) {
        0
    } else if has(&["afterglow", "kino", "locomo", "obskura", "camera", "video", "movie", "music", "audio", "stream", "photo", "sketch", "paint", "draw", "watercolor", "ukulele", "synth", "metronome", "pixel", "ink and water"]) {
        2
    } else if has(&["timer", "clock", "convert", "pdf", "browser", "scan", "typewriter", "plan", "capture", "morse", "speed", "calendar", "weather", "notes", "calculator", "ladybird"]) {
        1
    } else {
        3
    }
}

/// The emulator's system carries two programs that its tests run (targets/qemu64/test-apps): nobody's applications.
const TESTS: [&str; 2] = ["abi64", "c64"];

/// Whether `repo` is where the Agent puts an application of `me` that goes by `id` on the phone: under that name, or with the
/// phone's own mark behind it ("tally-61a6815cf084", companion/mac/scripts/share.py).
fn put_by_the_agent(repo: &RemoteRepo, id: &str, me: &str) -> bool {
    let marked = repo.name.rsplit_once('-').filter(|(_, m)| (12..=64).contains(&m.len()) && m.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    !me.is_empty() && repo.owner.eq_ignore_ascii_case(me) && (repo.name.eq_ignore_ascii_case(id) || marked.is_some_and(|(name, _)| name.eq_ignore_ascii_case(id)))
}

/// Everything there is, once: what is on the phone and what is on GitHub. `me`: the owner's name there; `came`: the repository
/// the store itself got an application from ("" when it does not know any more which; None: it did not come through the store).
pub fn all(entries: &[Entry], remote: &[RemoteRepo], me: &str, came: &dyn Fn(&str) -> Option<String>) -> Vec<App> {
    let mut out: Vec<App> = Vec::new();
    for e in entries.iter().filter(|e| !e.mine() && !TESTS.contains(&e.id.as_str())) {
        let mut repo = e.from.as_deref().and_then(crate::github::normalize_repo).unwrap_or_default();
        let mut own = false;
        if e.removable && repo.is_empty() {
            // (its name is not one of the store's: it came by its address, or the Agent made it)
            match (came(&e.id), remote.iter().find(|r| put_by_the_agent(r, &e.id, me))) {
                (Some(from), _) => repo = from,
                (None, Some(r)) => repo = r.full_name.clone(),
                (None, None) => own = true,
            }
        }
        let far = remote.iter().find(|r| r.full_name.eq_ignore_ascii_case(&repo));
        // (what is neither here nor anywhere to get it from is not in the store; a companion for a computer is no
        // application of the phone's)
        if !e.installed && far.is_none() || far.is_some_and(|r| !e.installed && r.topics.iter().any(|t| t == "windows")) {
            continue;
        }
        let said = far.map(|r| r.description.as_str()).unwrap_or("");
        let (name, line, text) = tidy(&e.title, said);
        let line = LINES.iter().find(|(k, _)| *k == e.key || *k == e.id).map_or(line, |(_, l)| l.to_string());
        let line = e.status().unwrap_or(line);
        let words = far.map_or(format!("{} {}", e.id, e.title), |r| format!("{} {} {} {}", r.name, r.pkg_id, r.description, r.topics.join(" "))).to_lowercase();
        let app = App {
            key: e.key.clone(),
            id: e.id.clone(),
            name: if far.is_some() { name } else { e.title.clone() },
            by: far.map(|r| r.owner.clone()).or_else(|| repo.split_once('/').filter(|_| e.removable).map(|(o, _)| o.to_string())).unwrap_or_default(),
            line,
            // (the phone's own words, unless its maker's say no more than its name)
            text: if text.is_empty() && said.is_empty() { e.line.clone().unwrap_or_default() } else { text },
            kind: kind_of(&words),
            repo: far.map(|r| r.full_name.clone()).unwrap_or(if e.removable { repo } else { String::new() }),
            sign: e.picture.clone(),
            indexed: e.preview.is_some(),
            reviewed: e.reviewed(),
            since: far.map(|r| r.created.clone()).unwrap_or_default(),
            pushed: far.map_or(0, |r| r.pushed),
            stars: far.map_or(0, |r| r.stars),
            forks: far.map_or(0, |r| r.forks),
            here: e.installed,
            removable: e.removable,
            own,
            size: e.installed_bytes,
            uses: e.uses.clone(),
        };
        // the same thing by the same maker, put there twice: prefer installed, then reviewed, then newest
        match out.iter_mut().find(|a| a.name.eq_ignore_ascii_case(&app.name) && a.by.eq_ignore_ascii_case(&app.by)) {
            Some(had) if had.here || !app.here && (had.reviewed, &had.since) >= (app.reviewed, &app.since) => {}
            Some(had) => *had = app,
            None => out.push(app),
        }
    }
    out
}

/// What is in the store: Reviewed releases first, then recency and name within each group.
pub fn newest(apps: &[App]) -> Vec<&App> {
    let mut v: Vec<&App> = apps.iter().filter(|a| !a.repo.is_empty() && (a.indexed || !a.since.is_empty())).collect();
    v.sort_by_key(|a| (!a.reviewed, std::cmp::Reverse(&a.since), &a.name));
    v
}

/// A category in the same order as the full shelf.
pub fn of(apps: &[App], kind: u8) -> Vec<&App> {
    newest(apps).into_iter().filter(|a| a.kind == kind).collect()
}

pub fn by<'a>(apps: &'a [App], who: &str) -> Vec<&'a App> {
    newest(apps).into_iter().filter(|a| a.by.eq_ignore_ascii_case(who)).collect()
}

/// What somebody put on the phone and can take off again, by name. (What is part of Violet is no more installed than its clock.)
pub fn here(apps: &[App]) -> Vec<&App> {
    let mut v: Vec<&App> = apps.iter().filter(|a| a.here && a.removable).collect();
    v.sort_by_key(|a| (!a.reviewed, a.name.to_lowercase()));
    v
}

/// Reviewed releases, then local projects and the remaining published apps.
pub fn made<'a>(apps: &'a [App], me: &str) -> Vec<&'a App> {
    let mut v: Vec<&App> = apps.iter().filter(|a| a.own).collect();
    v.sort_by_key(|a| a.name.to_lowercase());
    if !me.is_empty() {
        v.extend(by(apps, me));
    }
    v.sort_by_key(|a| !a.reviewed);
    v
}

/// The applications a search finds, the best first (violet's shop/find.rs): by their names, what is said of them in a line and who made them; and from three letters on by the words of what is said at length.
pub fn search<'a>(apps: &'a [App], words: &str) -> Vec<&'a App> {
    let long = words.trim().chars().count() > 2;
    let begins = |text: &str| words.split_whitespace().all(|w| text.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(&w.to_lowercase())));
    let rank = |a: &App| find::fits(words, &a.name, &[&a.line, &a.by, &a.repo, &a.id], KINDS[a.kind as usize].0).or_else(|| (long && begins(&a.text)).then_some(5));
    let mut v: Vec<(usize, &App)> = apps.iter().filter_map(|a| Some((rank(a)?, a))).collect();
    v.sort_by_key(|(at, app)| (!app.reviewed, *at));
    v.into_iter().map(|(_, a)| a).collect()
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// "2026-12-20" as "20 December".
pub fn day(date: &str) -> String {
    let part = |r: std::ops::Range<usize>| date.get(r).and_then(|s| s.parse::<usize>().ok());
    match (part(5..7), part(8..10)) {
        (Some(m @ 1..=12), Some(d)) => format!("{d} {}", MONTHS[m - 1]),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests;
