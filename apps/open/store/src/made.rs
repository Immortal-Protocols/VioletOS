//! What its owner made, in figures (the page of one of "Made by me"). There is one source: GitHub counts how often each release's
//! program is fetched. (Of what somebody else made it is asked and kept in the same way as long as that is on this phone: there may be a newer one of it.) What it said last is kept in
//! /data with the time it is from, so the figures are there at once, without a
//! network, and while GitHub answers no more questions (without an account it takes 60 an hour from one place). One count a day
//! is kept too: what came since yesterday and in the last 7 days is worked out from that, and said only once there is something
//! to compare with. Nothing here draws or asks the network, so all of it can be checked.
use crate::github::{json, pick_release_asset, versions, TargetArch};
use std::collections::BTreeMap;

/// Older than this, GitHub is asked again when the list of them is looked at; and when the page of one is.
pub const LIST_OLD: i64 = 6 * 3600;
pub const PAGE_OLD: i64 = 5 * 60;
/// And wherever one is in the store, of what is on this phone: My Violet shows these figures too, and has no network to ask by itself.
pub const AT_ALL_OLD: i64 = 24 * 3600;
/// As many days as are kept.
const DAYS: usize = 35;
/// So few questions left this hour: they are kept for getting applications (one takes two or three).
pub const LEFT: u32 = 12;

/// One version of an application on GitHub.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub tag: String,
    /// When it came out, seconds since 1970.
    pub at: i64,
    /// How often its programs were fetched.
    pub downloads: u64,
    /// There is a build of it for this phone, and it can still be had from here.
    pub fits: bool,
    /// What its maker says is new in it (`news`).
    pub news: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures {
    /// The newest first.
    pub releases: Vec<Release>,
    /// Of the program this phone would get; 0: there is none for it.
    pub size: u64,
    /// When GitHub said so, seconds since 1970.
    pub at: i64,
    /// All downloads as counted last on a day (days since 1970 in the phone's own city), the oldest first.
    pub days: Vec<(i64, u64)>,
}

/// Why the figures are not today's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// Nobody answered.
    Offline,
    /// GitHub answers nothing more from here before then (seconds since 1970; 0: it did not say when).
    Limit(i64),
    /// It answered this instead.
    Answer(u16),
}

/// Whether an asset of a release is an application a phone installs, by its name.
fn program(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".elf") || name.ends_with(".vbdl")
}

/// How often the programs of a release were fetched. (Not every file of it: a phone that installs one may fetch the small policy
/// beside it too, and that is one download, not two.)
pub fn fetched(release: &json::Val) -> u64 {
    let assets = release.get("assets").and_then(|a| a.as_arr()).unwrap_or(&[]);
    assets.iter().filter(|a| a.get("name").and_then(|n| n.as_str()).is_some_and(program)).filter_map(|a| a.get("download_count").and_then(|n| n.as_u64())).sum()
}

/// GitHub's list of a repository's releases; None when it is none.
pub fn releases(raw: &[u8], id: &str) -> Option<Figures> {
    let Ok(json::Val::Arr(all)) = json::parse(raw) else { return None };
    let text = |r: &json::Val, k: &str| r.get(k).and_then(|t| t.as_str()).unwrap_or("").to_string();
    let live = all.iter().enumerate().filter(|(_, r)| !matches!(r.get("draft"), Some(json::Val::Bool(true))));
    let release = |(n, r): (usize, &json::Val)| Release {
        tag: text(r, "tag_name").split_whitespace().collect(),
        at: seconds(&text(r, "published_at")),
        downloads: fetched(r),
        fits: n < versions::VERSION_LIMIT && versions::fits(r, id),
        news: news(&text(r, "body")),
    };
    // (what came out twice under one number, once for each kind of phone, is one version: fetched as often as both, and known by the one that fits this phone)
    let mut all: Vec<Release> = Vec::new();
    for r in live.map(release).filter(|r| !r.tag.is_empty()) {
        match all.iter_mut().find(|a| crate::front::version(&a.tag) == crate::front::version(&r.tag)) {
            Some(a) => {
                if r.fits && !a.fits {
                    (a.tag, a.fits) = (r.tag, true);
                }
                a.downloads += r.downloads;
                if a.news.is_empty() {
                    a.news = r.news;
                }
            }
            None => all.push(r),
        }
    }
    Some(Figures {
        releases: all,
        size: pick_release_asset(raw, id, TargetArch::current()).ok().flatten().map_or(0, |a| a.size),
        ..Figures::default()
    })
}

/// What a maker wrote about a release (Markdown) as plain sentences, as many of the first ones as a page has room for. Headings, pictures and
/// code are left out, and what GitHub writes there by itself: who changed what, and where to read all of it.
pub fn news(notes: &str) -> String {
    const MOST: usize = 240;
    let (mut said, mut code): (Vec<String>, bool) = (Vec::new(), false);
    // (a line goes on with the sentence before it, as long as nothing stands between them)
    let mut goes_on = false;
    for line in notes.lines().map(str::trim) {
        if line.starts_with("```") {
            code = !code;
        }
        let bullet = ["- ", "* ", "+ ", "\u{2022} "].iter().find_map(|b| line.strip_prefix(b));
        let text = plain(bullet.unwrap_or(line));
        if code || line.starts_with(['`', '#', '|', '<', '>', '!']) || text.starts_with("Full Changelog") || !text.contains(char::is_alphabetic) {
            goes_on = false;
            continue;
        }
        match said.last_mut().filter(|_| goes_on && bullet.is_none()) {
            Some(before) => *before = format!("{before} {text}"),
            None => said.push(text),
        }
        goes_on = true;
    }
    let mut out = String::new();
    for sentence in said.iter().flat_map(|s| s.split_inclusive(". ")).map(str::trim).filter(|s| !s.is_empty()) {
        let end = if sentence.ends_with(|c: char| c.is_alphanumeric() || c == ')') { "." } else { "" };
        if out.chars().count() + sentence.chars().count() + 2 > MOST {
            break;
        }
        out = format!("{out}{}{sentence}{end}", if out.is_empty() { "" } else { " " });
    }
    // (one long sentence: as much of it as fits, to the end of a word)
    if let (true, Some(first)) = (out.is_empty(), said.first()) {
        let part: String = first.chars().take(MOST).collect();
        out = format!("{}\u{2026}", part.rsplit_once(' ').map_or(part.as_str(), |p| p.0).trim_end_matches([',', ';', ':']));
    }
    out
}
/// A line of Markdown as one reads it.
fn plain(line: &str) -> String {
    // ("Title by @somebody in https://…" is how GitHub lists a change)
    let mut rest = line.split_once(" by @").map_or(line, |(title, _)| title);
    let mut out = String::new();
    // [words](where they lead) are the words
    while let Some((before, words, after)) = rest.split_once('[').and_then(|(before, r)| r.split_once("](").and_then(|(words, r)| Some((before, words, r.split_once(')')?.1)))) {
        out += before.strip_suffix('!').unwrap_or(before);
        out += if before.ends_with('!') { "" } else { words };
        rest = after;
    }
    out += rest;
    let out = out.replace(['*', '`'], "").replace("__", "");
    out.split_whitespace().filter(|w| !w.trim_start_matches('(').starts_with("https://") && !w.starts_with("http://")).collect::<Vec<_>>().join(" ")
}

/// One of the apps on this phone that are in the store, for My Violet: since when it is there, what it is in a line, and all that is said of it.
pub struct Told<'a> {
    pub id: &'a str,
    pub since: &'a str,
    pub line: &'a str,
    pub text: &'a str,
    /// Of one that somebody else made: which version the phone has, empty if nobody knows. (Of one's own the shared settings say that: `fp.mine.ID.is`.)
    pub is: Option<&'a str>,
    pub figures: &'a Figures,
}
/// What My Violet is told of those (`looks::shared`; apps/open/myviolet/src/facts.rs reads it), what came lately as of `today`, and after each its versions, the newest first. The shared
/// settings have no room for that.
pub fn known(mine: &[Told], today: i64) -> String {
    let mut out = String::new();
    // (what somebody wrote of it is one line, whatever stands in it)
    let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    for Told { id, since, line, text, is, figures } in mine {
        out += &format!("app\t{id}\t{since}\t{}\n", one_line(line));
        if let Some(is) = is {
            out += &format!("is\t{is}\n");
        }
        if !text.trim().is_empty() {
            out += &format!("text\t{}\n", one_line(text));
        }
        if let Some(recent) = figures.recent(today) {
            out += &format!("late\t{today}\t{recent}\n");
        }
        for r in figures.releases.iter().take(30) {
            out += &format!("release\t{}\t{}\t{}\t{}\t{}\n", crate::front::version(&r.tag), r.at, r.downloads, u8::from(r.fits), r.news);
        }
    }
    out
}

/// Seconds since 1970 of a time as GitHub writes it, "2026-12-23T10:00:00Z"; 0 for anything else.
pub fn seconds(time: &str) -> i64 {
    let part = |a: usize, b: usize| time.get(a..b).and_then(|s| s.parse::<i64>().ok());
    match (part(0, 4), part(5, 7), part(8, 10)) {
        (Some(y), Some(m @ 1..=12), Some(d @ 1..=31)) if y >= 1970 => {
            violet::time::days_from_civil(y, m as u32, d as u32) * 86_400 + part(11, 13).unwrap_or(0) * 3600 + part(14, 16).unwrap_or(0) * 60 + part(17, 19).unwrap_or(0)
        }
        _ => 0,
    }
}

impl Figures {
    pub fn total(&self) -> u64 {
        self.releases.iter().map(|r| r.downloads).sum()
    }

    /// What My Violet is told of it (`fp.mine.ID.out`, `.by`: apps/open/myviolet/src/facts.rs reads it): how often it was fetched, its stars
    /// and forks; and how often each of its last versions was, the oldest first, as many as a shared setting has room for. None: there is
    /// no release to fetch.
    pub fn told(&self, stars: u32, forks: u32) -> Option<[String; 2]> {
        const ROOM: usize = 64;
        if self.releases.is_empty() {
            return None;
        }
        let mut by = String::new();
        for r in self.releases.iter().take(7) {
            let version = crate::front::version(&r.tag);
            let one = format!("{version}:{}", r.downloads);
            // (a tag that would be read as two says nothing)
            if version.contains([',', ':']) || by.len() + 1 + one.len() > ROOM {
                break;
            }
            by = if by.is_empty() { one } else { format!("{one},{by}") };
        }
        Some([format!("{}|{stars}|{forks}", self.total()), by])
    }

    /// What came since the day it was counted on before today, and in the last week: (how many days that is, how many came).
    /// Nothing to compare with: nothing. A week is counted from the last count that is as old; as long as there is none, from the
    /// oldest there is, under its own day.
    pub fn lately(&self, today: i64) -> Vec<(i64, u64)> {
        let before: Vec<&(i64, u64)> = self.days.iter().filter(|d| d.0 < today).collect();
        let (Some(last), Some(first)) = (before.last(), before.first()) else { return Vec::new() };
        let since = |d: &(i64, u64)| (today - d.0, self.total().saturating_sub(d.1));
        let week = before.iter().rev().find(|d| today - d.0 >= 7).unwrap_or(first);
        let mut out = vec![since(last)];
        if week.0 != last.0 {
            out.push(since(week));
        }
        out
    }
    /// How many came in the last week, or as long as somebody has counted: "98 in the last 7 days", after the word they are counted in. None: nothing did, or nobody can say.
    pub fn recent(&self, today: i64) -> Option<String> {
        let (ago, n) = self.lately(today).pop().filter(|l| l.1 > 0)?;
        Some(format!("{} {}", crate::front::count(n), since(ago, today)))
    }
}

/// "since yesterday", "in the last 7 days", or since which day; `today` as in `Figures::days`.
pub fn since(ago: i64, today: i64) -> String {
    match ago {
        1 => "since yesterday".into(),
        7 => "in the last 7 days".into(),
        2..=6 => format!("since {}", weekday(today - ago)),
        _ => format!("since {}", date(today - ago)),
    }
}
/// The 1st of January 1970 was a Thursday.
fn weekday(day: i64) -> &'static str {
    ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"][day.rem_euclid(7) as usize]
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// A day (days since 1970) as "20 December".
pub fn date(day: i64) -> String {
    let (_, m, d) = violet::time::civil(day);
    format!("{d} {}", MONTHS[(m as usize + 11) % 12])
}

/// How the phone's own clock says a moment, and which day it is there.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub zone: &'static str,
    pub all_24: bool,
}

impl Clock {
    /// As Settings has it.
    pub fn read() -> Clock {
        Clock { zone: violet::time::zone(violet::sys("get time.city").trim().parse().unwrap_or(0)), all_24: violet::sys("get time.24h").trim() == "1" }
    }
    fn here(&self, utc: i64) -> i64 {
        utc + violet::time::offset(self.zone, utc).map_or(0, |o| o.seconds)
    }
    /// Days since 1970 where the phone is.
    pub fn day(&self, utc: i64) -> i64 {
        self.here(utc).div_euclid(86_400)
    }
    pub fn time(&self, utc: i64) -> String {
        let s = self.here(utc).rem_euclid(86_400);
        let (h, m) = (s / 3600, s / 60 % 60);
        if self.all_24 { format!("{h:02}:{m:02}") } else { format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" }) }
    }
    /// The day a version came: "Today", "Monday", "20 December", as My Violet says it; empty when nobody knows.
    pub fn when(&self, utc: i64, now: i64) -> String {
        let day = self.day(utc);
        match self.day(now) - day {
            _ if utc <= 0 => String::new(),
            0 => "Today".into(),
            1 => "Yesterday".into(),
            2..=6 => weekday(day).into(),
            _ => date(day),
        }
    }
    /// Inside a sentence: "14:02", "yesterday, 14:02", "20 December".
    pub fn moment(&self, utc: i64, now: i64) -> String {
        match self.day(now) - self.day(utc) {
            0 => self.time(utc),
            1 => format!("yesterday, {}", self.time(utc)),
            _ => date(self.day(utc)),
        }
    }
}

/// What stands under the figures when they are not of this moment: why there are none newer, and from when they are. `at` 0:
/// there are none at all.
pub fn note(at: i64, why: Option<Why>, now: i64, clock: &Clock) -> Vec<String> {
    let from = (at > 0).then(|| format!("Updated {}", clock.moment(at, now)));
    let why = why.map(|w| match w {
        Why::Offline => "No connection".to_string(),
        Why::Limit(until) if until > now => format!("GitHub limit reached until {}", clock.time(until)),
        Why::Limit(_) => "GitHub limit reached".into(),
        Why::Answer(404) => "Not on GitHub any more".into(),
        Why::Answer(_) => "GitHub does not answer".into(),
    });
    // (an hour old is as good as new)
    let from = from.filter(|_| why.is_some() || now - at >= 3600);
    why.into_iter().chain(from).collect()
}

/// All that is kept between two openings: the figures by repository, and since when the phone has the build it has of an
/// application its owner made.
#[derive(Debug, Default)]
pub struct Kept {
    file: Option<String>,
    all: BTreeMap<String, Figures>,
    builds: BTreeMap<String, (u64, i64)>,
}

impl Kept {
    pub fn load(file: Option<String>) -> Kept {
        let raw = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        Kept { file, ..Kept::read(&raw) }
    }

    /// One thing a line, its parts apart by a tab. What cannot be read is left out: it is asked for again.
    fn read(raw: &str) -> Kept {
        let mut kept = Kept::default();
        let mut of = String::new();
        for line in raw.lines() {
            let p: Vec<&str> = line.split('\t').collect();
            let number = |i: usize| p.get(i).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            match p.as_slice() {
                ["app", repo, _, _] => {
                    of = repo.to_string();
                    kept.all.insert(of.clone(), Figures { at: number(2), size: number(3).max(0) as u64, ..Figures::default() });
                }
                ["release", tag, _, _, more @ ..] => {
                    if let Some(f) = kept.all.get_mut(&of) {
                        // (one that was kept before there was more to keep knows less: it is asked for again)
                        if more.is_empty() {
                            f.at = 0;
                        }
                        f.releases.push(Release { tag: tag.to_string(), at: number(2), downloads: number(3).max(0) as u64, fits: more.first() == Some(&"1"), news: more.get(1).map_or(String::new(), |n| n.to_string()) });
                    }
                }
                ["day", _, _] => {
                    if let Some(f) = kept.all.get_mut(&of) {
                        f.days.push((number(1), number(2).max(0) as u64));
                    }
                }
                ["build", id, _, _] => {
                    kept.builds.insert(id.to_string(), (number(2).max(0) as u64, number(3)));
                }
                _ => {}
            }
        }
        kept
    }

    fn text(&self) -> String {
        let mut out = String::new();
        for (repo, f) in &self.all {
            out.push_str(&format!("app\t{repo}\t{}\t{}\n", f.at, f.size));
            f.releases.iter().for_each(|r| out.push_str(&format!("release\t{}\t{}\t{}\t{}\t{}\n", r.tag, r.at, r.downloads, u8::from(r.fits), r.news)));
            f.days.iter().for_each(|(day, n)| out.push_str(&format!("day\t{day}\t{n}\n")));
        }
        self.builds.iter().for_each(|(id, (bytes, at))| out.push_str(&format!("build\t{id}\t{bytes}\t{at}\n")));
        out
    }

    fn save(&self) {
        if let Some(file) = &self.file {
            violet::shop::apart::write(file.clone(), self.text());
        }
    }

    pub fn get(&self, repo: &str) -> Option<&Figures> {
        self.all.get(&repo.to_lowercase())
    }

    /// GitHub said this of `repo` now, on day `today` of the phone's own: the last count of a day is the one that stays.
    pub fn learn(&mut self, repo: &str, new: Figures, now: i64, today: i64) {
        let mut days = self.all.remove(&repo.to_lowercase()).map(|f| f.days).unwrap_or_default();
        // (a clock that was set back: what lies ahead of it is no day before today)
        days.retain(|d| d.0 < today);
        days.push((today, new.total()));
        let from = days.len().saturating_sub(DAYS);
        self.all.insert(repo.to_lowercase(), Figures { at: now, days: days.split_off(from), ..new });
        self.save();
    }

    /// What is kept of applications that are not its owner's any more goes: after a month, for a list that came without one of them
    /// may have it again the next time, and a count a day cannot be had again.
    pub fn only(&mut self, repos: &[String], ids: &[String], now: i64) {
        let was = (self.all.len(), self.builds.len());
        self.all.retain(|k, f| repos.iter().any(|r| r.eq_ignore_ascii_case(k)) || (now - f.at).abs() < 30 * 86_400);
        self.builds.retain(|k, _| ids.contains(k));
        if was != (self.all.len(), self.builds.len()) {
            self.save();
        }
    }

    /// Since when the phone has this build of `id` (seconds since 1970), which is `bytes` long; 0: nobody knows, it was there
    /// when the store first looked. The phone does not say when something was installed, but another build has another length.
    pub fn build(&mut self, id: &str, bytes: u64, now: i64) -> i64 {
        match self.builds.get(id) {
            Some((had, at)) if *had == bytes => *at,
            had => {
                let at = if had.is_some() { now } else { 0 };
                self.builds.insert(id.into(), (bytes, at));
                self.save();
                at
            }
        }
    }
}

/// Where the phone's copy of an application one made is from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copy {
    /// How long it is, and since when it is here (`Kept::build`).
    pub bytes: u64,
    pub since: i64,
    /// What the store installed last under this name, and how long that was (its receipt).
    pub receipt: Option<(String, u64)>,
}

/// Which version the phone has of an application one made: the number of that release, or "2.0.0+" for a build that came after the newest of
/// them. None: nobody knows. My Violet is told it (`fp.mine.ID.is`).
pub fn which(copy: &Copy, figures: Option<&Figures>, pushed: i64) -> Option<String> {
    let number = |tag: &str| Some(crate::front::version(tag)).filter(|n| !n.is_empty() && n.len() < 40);
    if let Some((tag, _)) = copy.receipt.as_ref().filter(|r| r.1 == copy.bytes) {
        return number(tag);
    }
    // (it came over the cable, or from the agent. Another build has another length, so one as long as the newest release is that)
    let (all, newest) = figures.and_then(|f| Some((f, f.releases.first()?)))?;
    if all.size > 0 && all.size == copy.bytes {
        return number(&newest.tag);
    }
    number(&newest.tag).filter(|_| newer(copy, figures, pushed)).map(|n| n + "+")
}

/// Whether the phone has a newer build than everybody else gets: one the store did not install, that came after the newest release
/// (`pushed`: when the repository changed last, for one that has none).
pub fn newer(copy: &Copy, figures: Option<&Figures>, pushed: i64) -> bool {
    let newest = figures.and_then(|f| f.releases.first());
    match &copy.receipt {
        // as the store installed it
        Some((_, bytes)) if *bytes == copy.bytes => false,
        // changed since the newest release was installed here
        Some((tag, _)) if newest.is_some_and(|r| r.tag == *tag) => true,
        _ => copy.since > newest.map_or(pushed, |r| r.at.max(1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BERLIN: Clock = Clock { zone: "CET-1CEST,M3.5.0,M10.5.0/3", all_24: true };
    const NOON: i64 = 1_798_196_400; // 25 December 2026, 11:00 UTC

    fn raw() -> Vec<u8> {
        let asset = |name: &str, n: u32| format!("{{\"name\":\"{name}\",\"download_count\":{n},\"size\":900,\"digest\":\"sha256:{}\",\"browser_download_url\":\"https://github.com/a/b/{name}\"}}", "a1".repeat(32));
        format!(
            "[{{\"tag_name\":\"v1.2\",\"draft\":true,\"assets\":[{}]}},{{\"tag_name\":\"v1.1\",\"body\":\"## New\\n\\nIt begins **slower**.\",\"published_at\":\"2026-12-21T08:00:00Z\",\"assets\":[{},{},{}]}},{{\"tag_name\":\"v1.0\",\"published_at\":\"2026-12-20T08:00:00Z\",\"assets\":[]}}]",
            asset("x.elf", 99),
            asset("x-aarch64.elf", 7),
            asset("x-armv7.ELF", 2),
            asset("violet-install.json", 9)
        )
        .into_bytes()
    }

    #[test]
    fn a_download_is_a_program_that_was_fetched() {
        let f = releases(&raw(), "x").unwrap();
        let first = Release { tag: "v1.1".into(), at: 1_797_840_000, downloads: 9, fits: true, news: "It begins slower.".into() };
        assert_eq!(f.releases, [first, Release { tag: "v1.0".into(), at: 1_797_753_600, ..Release::default() }], "both builds, not the policy beside them, and no draft; the first one had no build");
        assert_eq!((f.total(), f.size), (9, 900));
        assert_eq!(releases(b"[]", "x"), Some(Figures::default()), "none yet");
        assert_eq!(releases(b"{\"message\":\"API rate limit exceeded\"}", "x"), None);
        assert_eq!((seconds("1970-01-02T00:00:01Z"), seconds("2026-12-25T11:00:00Z"), seconds("soon"), seconds("")), (86_401, NOON, 0, 0));
    }

    #[test]
    fn what_came_out_for_two_kinds_of_phone_is_one_version() {
        let asset = |name: &str, n: u32| format!("{{\"name\":\"{name}\",\"download_count\":{n},\"size\":900,\"digest\":\"sha256:{}\",\"browser_download_url\":\"https://github.com/a/b/{name}\"}}", "a1".repeat(32));
        let one = |tag: &str, day: u32, asset: String, says: &str| format!("{{\"tag_name\":\"{tag}\",\"body\":\"{says}\",\"published_at\":\"2026-12-{day}T08:00:00Z\",\"assets\":[{asset}]}}");
        let raw = format!("[{},{},{}]", one("violetos-armv7-v0.2.0", 21, asset("x-armv7.elf", 3), ""), one("violetos-aarch64-v0.2.0", 21, asset("x-aarch64.elf", 4), "A bell"), one("violetos-aarch64-v0.1.0", 20, asset("x-aarch64.elf", 5), ""));
        let f = releases(raw.as_bytes(), "x").unwrap();
        assert_eq!(f.releases.iter().map(|r| (r.tag.as_str(), r.downloads, r.fits, r.news.as_str())).collect::<Vec<_>>(), [("violetos-aarch64-v0.2.0", 7, true, "A bell."), ("violetos-aarch64-v0.1.0", 5, true, "")]);
        assert_eq!(f.total(), 12);
    }

    /// What makers write of their releases, as one reads it on the page of a version.
    #[test]
    fn what_is_new_is_said_in_plain_words() {
        for (notes, says) in [
            ("", ""),
            ("First release", "First release."),
            ("## What's Changed\n* Slower start by @somebody in https://github.com/a/b/pull/3\n* **Redder** sand by @somebody in https://github.com/a/b/pull/4\n\n**Full Changelog**: https://github.com/a/b/compare/v1...v2", "Slower start. Redder sand."),
            ("The glider leans into its turns,\r\nand its shadow runs along under it.\r\n\r\nBuilt with `make moto`.", "The glider leans into its turns, and its shadow runs along under it. Built with make moto."),
            ("![shot](https://x.y/z.png)\n<!-- note -->\n| a | b |\n```\ncargo build\n```\n---\nSee [the guide](https://x.y) first", "See the guide first."),
            ("1.2.0", ""),
            ("https://github.com/a/b", ""),
        ] {
            assert_eq!(news(notes), says, "{notes:?}");
        }
        // as much as a page has room for: whole sentences, or one to the end of a word
        let many = news(&"This is one more sentence of them. ".repeat(20));
        assert!(many.len() <= 240 && many.ends_with("of them.") && many.len() > 180, "{many}");
        let long = news(&"word ".repeat(100));
        assert!(long.chars().count() <= 241 && long.ends_with("word\u{2026}"), "{long}");
    }

    /// My Violet reads it line by line (apps/open/myviolet/src/facts.rs `known`): nothing in it may break a line.
    #[test]
    fn my_violet_is_told_what_came_out() {
        let f = releases(&raw(), "x").unwrap();
        let (none, was) = (Figures::default(), Figures { days: vec![(20_800, 2), (20_811, 5)], ..f.clone() });
        let one = |figures| Told { id: "synth", since: "2026-12-20", line: "Keys\tand knobs\n", text: "Two waves.\nOne filter.", is: None, figures };
        assert_eq!(known(&[one(&f), Told { id: "none", since: "", line: "", text: "", is: Some("1.0+"), figures: &none }], 20_812), "app\tsynth\t2026-12-20\tKeys and knobs\ntext\tTwo waves. One filter.\nrelease\t1.1\t1797840000\t9\t1\tIt begins slower.\nrelease\t1.0\t1797753600\t0\t0\t\napp\tnone\t\t\nis\t1.0+\n");
        assert!(known(&[one(&was)], 20_812).contains("One filter.\nlate\t20812\t7 since 13 December\nrelease\t1.1"));
        assert!(!news("a\tb\nc\u{b}d").contains(['\t', '\n', '\u{b}']));
    }

    fn counted(days: &[(i64, u64)], now: u64) -> Figures {
        Figures { releases: vec![Release { tag: "v1".into(), at: 1, downloads: now, ..Release::default() }], days: days.to_vec(), ..Figures::default() }
    }

    #[test]
    fn what_came_lately_is_said_once_there_is_something_to_compare() {
        assert!(counted(&[], 5).lately(100).is_empty());
        assert!(counted(&[(100, 5)], 9).lately(100).is_empty(), "the first day");
        assert_eq!(counted(&[(99, 40), (100, 50)], 52).lately(100), [(1, 12)]);
        // looked at on some days only: each figure says since when
        assert_eq!(counted(&[(95, 10), (98, 40)], 52).lately(100), [(2, 12), (5, 42)]);
        assert_eq!(counted(&[(88, 1), (91, 4), (93, 10), (99, 40)], 52).lately(100), [(1, 12), (7, 42)], "a week");
        assert_eq!(counted(&[(88, 1), (91, 4), (99, 40)], 52).lately(100), [(1, 12), (9, 48)], "nobody looked a week ago");
        assert_eq!(counted(&[(90, 80)], 52).lately(100), [(10, 0)], "a release that was taken back is no download less than none");
        let day = BERLIN.day(NOON);
        assert_eq!([1, 2, 7, 12].map(|n| since(n, day)), ["since yesterday", "since Wednesday", "in the last 7 days", "since 13 December"]);
    }

    #[test]
    fn the_last_figures_stay_with_the_time_they_are_from() {
        let file = std::env::temp_dir().join(format!("violet-made-{}", std::process::id())).display().to_string();
        let _ = std::fs::remove_file(&file);
        let mut k = Kept::load(Some(file.clone()));
        let f = releases(&raw(), "x").unwrap();
        for (now, today) in [(1_000, 7), (2_000, 7), (90_000, 8)] {
            k.learn("Ann/X", f.clone(), now, today);
        }
        assert_eq!((k.build("x", 400, 5), k.build("x", 400, 6), k.build("x", 410, 7), k.build("x", 410, 8)), (0, 0, 7, 7), "one that was there already has no date, a new one has");
        let mut k = Kept::load(Some(file.clone()));
        let was = k.get("ann/x").unwrap();
        assert_eq!((was.at, was.days.clone(), was.releases.clone(), was.size), (90_000, vec![(7, 9), (8, 9)], f.releases.clone(), 900), "one count a day");
        assert_eq!(k.build("x", 410, 99), 7);
        // the clock was set back
        k.learn("ann/x", f.clone(), 3, 5);
        assert_eq!(k.get("ann/x").unwrap().days, [(5, 9)]);
        for day in 6..100 {
            k.learn("ann/x", f.clone(), 3, day);
        }
        assert_eq!(k.get("ann/x").unwrap().days.len(), DAYS);
        k.only(&["bo/y".into()], &[], 86_400);
        assert!(k.get("ann/x").is_some(), "not with the first list it is missing in");
        k.only(&["bo/y".into()], &[], 40 * 86_400);
        assert!(k.get("ann/x").is_none() && Kept::load(Some(file.clone())).get("ann/x").is_none());
        assert_eq!(Kept::read("app\tx\nrelease\tv1\t1\t1\nnonsense\nday\t1\t2\n").all.len(), 0, "what is broken is asked for again");
        // (as it was kept before there was more to keep)
        let was = &Kept::read("app\tx/y\t70\t1\nrelease\tv1\t2\t3\n").all["x/y"];
        assert_eq!((was.at, &was.releases[..]), (0, &[Release { tag: "v1".into(), at: 2, downloads: 3, ..Release::default() }][..]), "and is asked for again");
        assert_eq!(Kept::read("app\tx/y\t70\t1\nrelease\tv1\t2\t3\t0\t\n").all["x/y"].at, 70);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_line_says_from_when_they_are_and_why_there_are_none_newer() {
        let say = |at: i64, why: Option<Why>| note(at, why, NOON, &BERLIN);
        assert!(say(NOON - 600, None).is_empty(), "as good as new");
        assert_eq!(say(NOON - 7200, None), ["Updated 10:00"]);
        assert_eq!(say(NOON - 86_400, Some(Why::Offline)), ["No connection", "Updated yesterday, 12:00"]);
        assert_eq!(say(NOON - 600, Some(Why::Limit(NOON + 1800))), ["GitHub limit reached until 12:30", "Updated 11:50"]);
        assert_eq!(say(0, Some(Why::Limit(0))), ["GitHub limit reached"]);
        assert_eq!((say(0, Some(Why::Offline)), say(0, None)), (vec!["No connection".to_string()], vec![]));
        assert_eq!(say(NOON - 5 * 86_400, Some(Why::Answer(404))), ["Not on GitHub any more", "Updated 20 December"]);
        assert_eq!(Clock { all_24: false, ..BERLIN }.time(NOON), "12:00 pm");
    }

    #[test]
    fn a_newer_build_is_one_the_store_did_not_install_and_that_came_later() {
        let f = |at: i64| Figures { releases: vec![Release { tag: "v2".into(), at, ..Release::default() }], ..Figures::default() };
        let copy = |bytes: u64, since: i64, receipt: Option<(&str, u64)>| Copy { bytes, since, receipt: receipt.map(|(t, b)| (t.into(), b)) };
        assert!(!newer(&copy(400, 0, Some(("v2", 400))), Some(&f(100)), 0), "the release itself");
        assert!(!newer(&copy(400, 0, Some(("v1", 400))), Some(&f(100)), 0), "an older one: the store updates the phone, not the other way");
        assert!(newer(&copy(410, 0, Some(("v2", 400))), Some(&f(100)), 0), "the agent changed it since");
        assert!(newer(&copy(410, 200, None), Some(&f(100)), 0) && !newer(&copy(410, 90, None), Some(&f(100)), 0));
        assert!(!newer(&copy(410, 0, None), Some(&f(100)), 0), "nobody knows since when it is here: nothing is claimed");
        // and which one it is, for My Violet
        let f = |at: i64, size: u64| Figures { releases: vec![Release { tag: "v2.0.0".into(), at, ..Release::default() }, Release { tag: "v1.0.0".into(), at: 50, ..Release::default() }], size, ..Figures::default() };
        for (of, is) in [
            (copy(400, 0, Some(("v1.0.0", 400))), Some("1.0.0")),
            (copy(410, 0, Some(("v2.0.0", 400))), Some("2.0.0+")),
            (copy(500, 0, None), Some("2.0.0")),
            (copy(510, 200, None), Some("2.0.0+")),
            (copy(510, 0, None), None),
        ] {
            assert_eq!(which(&of, Some(&f(100, 500)), 0).as_deref(), is, "{of:?}");
        }
        assert_eq!(which(&copy(410, 200, None), None, 150), None);
        // put there without a release: by when its repository changed
        assert!(newer(&copy(410, 200, None), None, 150) && !newer(&copy(410, 200, None), Some(&Figures::default()), 300));
    }
}
