//! How an application looks: a whole phone with it open. Violet's own are in the image (looks/, taken on the emulator by
//! tools/app_looks.py); another's is `phone.png` at the root of its repository, else the first picture in its README that
//! shows a phone. What was found once is kept in /data, so the store opens with its pictures. Also what GitHub says of
//! an application's releases, asked when its page is opened.
use crate::github::json;
use crate::made::{self, Figures, Why};
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use violet::shop::{
    page::TWO,
    pics::{self, Picture},
};

macro_rules! looks {
    ($($id:literal $file:literal)*) => { &[$(($id, include_bytes!(concat!("../looks/", $file, ".png")) as &[u8])),*] };
}
/// By the application's name on the phone, the file its picture is in.
const OWN: &[(&str, &[u8])] = looks![
    "agent" "agent"
    "arcade" "arcade"
    "arrakis" "arrakis"
    "bastion" "bastion"
    "bitchat" "bitchat"
    "calculator" "calculator"
    "chess" "chess"
    "community" "community"
    "compass" "compass"
    "dead-air" "dead-air"
    "dead-west" "dead-west"
    "dead-west-vi" "dead-west"
    "focus-timer" "focus-timer"
    "health" "health"
    "hypernova" "hypernova"
    "ladybird" "ladybird"
    "locomo" "locomo"
    "maps" "maps"
    "marble-run" "marble-run"
    "meld" "meld"
    "missions" "missions"
    "moonlander" "moonlander"
    "mulholland-d" "mulholland"
    "music" "music"
    "myviolet" "myviolet"
    "night-shift" "night-shift"
    "notes" "notes"
    "orbit" "orbit"
    "osstore" "osstore"
    "pdfreader" "pdfreader"
    "pebbles" "pebbles"
    "pixels" "pixels"
    "pixelstudio" "pixelstudio"
    "pluck" "pluck"
    "recorder" "recorder"
    "sandwake" "sandwake"
    "settings" "settings"
    "share-clock" "share-clock"
    "stack" "stack"
    "sunslip" "sunslip"
    "typewriter" "typewriter"
    "violetcity" "violetcity"
    "wifispeed" "wifispeed"
];

const MOST: usize = 2 << 20;
const RAW: &str = "https://raw.githubusercontent.com";

/// What GitHub says of an application whose page is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    /// What came out of it. None: that was not asked for here, the store follows it anyway (made.rs `Kept`).
    pub figures: Option<Figures>,
    /// What others made of it, the most starred first.
    pub forks: Vec<Fork>,
}

/// A repository somebody made from this one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fork {
    pub repo: String,
    pub name: String,
    pub by: String,
    pub stars: u32,
}

pub enum Got {
    /// The picture of the application `0`, or that it has none.
    Look(String, Option<Picture>),
    About(String, About),
    /// The figures of the repository `0`, one of its owner's own, and how many questions GitHub still answers this hour (where
    /// it said so); or why there are none.
    Made(String, Result<(Figures, Option<u32>), Why>),
    /// The project's leaderboard, as Missions reads it.
    Board(String),
}

enum Want {
    Look { key: String, id: String, repo: String, anew: bool },
    About { key: String, id: String, repo: String, figures: bool, forks: bool },
    Made { id: String, repo: String },
    Board,
}

pub struct Looks {
    ask: Sender<Want>,
    pub got: Receiver<Got>,
    asked: HashSet<String>,
}

pub fn own(id: &str) -> bool {
    OWN.iter().any(|(n, _)| *n == id)
}

/// The picture the image has of it.
pub fn picture(id: &str) -> Option<Vec<u32>> {
    OWN.iter().find(|(n, _)| *n == id).and_then(|(_, raw)| pics::png(raw))
}

/// Where the store keeps `what`: a file of its own beside its list. None on a Mac that has no place for it (every test).
pub fn kept(what: &str) -> Option<String> {
    match std::env::var("VIOLET_FAKE_DATA") {
        Ok(dir) => Some(format!("{dir}/store.{what}")),
        Err(_) => (!cfg!(not(target_env = "musl"))).then(|| format!("/data/store.{what}")),
    }
}

/// Where My Violet finds what came out of the apps somebody made (made.rs `known`). None on a Mac, as above.
pub fn shared() -> Option<String> {
    kept("known").map(|own| if cfg!(not(target_env = "musl")) { own } else { "/tmp/.faceplate-mine.known".into() })
}

/// Where the picture of an application is kept: one file each, by the name it has on a phone.
fn file(id: &str) -> Option<String> {
    let sound = !id.is_empty() && id.len() <= 12 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'));
    sound.then(|| kept(&format!("look-{id}"))).flatten()
}

fn get(url: &str) -> Option<Vec<u8>> {
    let r = violet::http::request_with_limit("GET", url, &[("User-Agent", "VioletOS"), ("Accept", "*/*")], b"", MOST).ok()?;
    (r.status == 200).then_some(r.body)
}

/// GitHub's answer to a question about a repository, or why there is none. (Who has no account gets 60 of them an hour, and is
/// told with each how many are left and when there are new ones.)
fn github(repo: &str, what: &str) -> Result<violet::http::Response, Why> {
    let headers = [("User-Agent", "VioletOS"), ("Accept", "application/vnd.github+json")];
    let r = violet::http::request_with_limit("GET", &format!("https://api.github.com/repos/{repo}/{what}"), &headers, b"", MOST).map_err(|_| Why::Offline)?;
    match r.status {
        200 => Ok(r),
        403 | 429 => Err(Why::Limit(number(&r, "x-ratelimit-reset").unwrap_or(0))),
        status => Err(Why::Answer(status)),
    }
}
fn number(r: &violet::http::Response, header: &str) -> Option<i64> {
    r.header(header)?.trim().parse().ok()
}

/// The pictures a README shows, as addresses in its own repository; one kept anywhere else is not asked for.
fn shown(repo: &str, readme: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let marks = readme.match_indices("](").map(|(i, _)| i + 2).chain(readme.match_indices("src=\"").map(|(i, _)| i + 5));
    let mut at: Vec<usize> = marks.collect();
    at.sort();
    for i in at {
        let path = readme[i..].split([')', '"', ' ', '\n', '?', '#']).next().unwrap_or("");
        let here = [format!("{RAW}/{repo}/"), format!("https://github.com/{repo}/blob/"), format!("https://github.com/{repo}/raw/")];
        let path = match here.iter().find_map(|h| path.strip_prefix(h.as_str())) {
            Some(rest) => rest.split_once('/').map_or("", |(_, p)| p),
            None => path.trim_start_matches("./"),
        };
        let sound = path.to_ascii_lowercase().ends_with(".png") && !path.contains("://") && !path.starts_with('/') && !path.contains("..") && path.bytes().all(|b| b.is_ascii_graphic() && b != b'\\');
        let url = format!("{RAW}/{repo}/HEAD/{path}");
        if sound && !out.contains(&url) {
            out.push(url);
        }
    }
    out
}

/// The picture of an application from its repository.
fn far(repo: &str) -> Option<(Vec<u8>, Vec<u32>)> {
    let one = |url: &str| get(url).and_then(|raw| one_at_a_time(|| pics::phone_in(&raw)).map(|px| (raw, px)));
    one(&format!("{RAW}/{repo}/HEAD/phone.png")).or_else(|| {
        let readme = String::from_utf8(get(&format!("{RAW}/{repo}/HEAD/README.md"))?).ok()?;
        shown(repo, &readme).iter().take(4).find_map(|u| one(u))
    })
}

/// Pictures are read one at a time, however many are asked for: a phone has one core for all of this and the page that scrolls, and three that were read at once left it a quarter of that.
fn one_at_a_time<R>(reads: impl FnOnce() -> R) -> R {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    reads()
}

fn look(id: &str, repo: &str, anew: bool) -> Option<Vec<u32>> {
    if own(id) {
        return one_at_a_time(|| picture(id));
    }
    let kept = file(id);
    if !anew {
        if let Some(px) = kept.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|raw| one_at_a_time(|| pics::phone_in(&raw))) {
            return Some(px);
        }
    }
    if repo.is_empty() {
        return None;
    }
    let (raw, px) = far(repo)?;
    if let Some(path) = kept {
        let _ = std::fs::write(path, raw);
    }
    Some(px)
}

/// All releases, as far as one answer goes. (Eight of them were asked for here until 25 December, and an application with more had
/// fewer downloads on its page than it has.)
const RELEASES: &str = "releases?per_page=100";

/// As many forks as the page's tree shows.
const FORKS: usize = 6;

/// GitHub's list of a repository's forks, each under the name its maker gave it.
pub fn forks(raw: &[u8]) -> Vec<Fork> {
    let Ok(json::Val::Arr(all)) = json::parse(raw) else { return Vec::new() };
    let one = |r: &json::Val| {
        let text = |v: &json::Val, k: &str| v.get(k).and_then(|t| t.as_str()).unwrap_or("").to_string();
        let repo = crate::github::normalize_repo(&text(r, "full_name"))?;
        let (by, name) = repo.split_once('/').map(|(a, b)| (a.to_string(), b.to_string()))?;
        let id = crate::github::derive_pkg_id(&repo, &name).unwrap_or_default();
        let (name, ..) = crate::shelf::tidy(&crate::github::derive_title(&name, &id), &text(r, "description"));
        Some(Fork { name, by, stars: r.get("stargazers_count").and_then(|n| n.as_u64()).unwrap_or(0) as u32, repo })
    };
    all.iter().filter_map(one).take(FORKS).collect()
}

/// So many are asked for at a time: each picture is an address of its own to be connected to. (In a test nobody asks the network.)
const AT_ONCE: usize = if cfg!(test) { 0 } else { 3 };

impl Looks {
    pub fn start() -> Looks {
        let (ask, wants) = channel::<Want>();
        let (tell, got) = channel();
        let wants = Arc::new(Mutex::new(wants));
        for _ in 0..AT_ONCE {
            let (wants, tell) = (wants.clone(), tell.clone());
            std::thread::spawn(move || {
                pics::gives_way();
                loop {
                    let Ok(want) = wants.lock().unwrap_or_else(|e| e.into_inner()).recv() else { return };
                    let answer = match want {
                        Want::Look { key, id, repo, anew } => {
                            let px = look(&id, &repo, anew);
                            // (looked for again and not found: the one that is shown stays)
                            if anew && px.is_none() {
                                continue;
                            }
                            Got::Look(key, px.map(|px| one_at_a_time(|| Picture::ready_at(px, &[TWO]))))
                        }
                        Want::About { key, id, repo, figures, forks: asked } => {
                            let figures = match figures.then(|| github(&repo, RELEASES)) {
                                Some(Ok(r)) => made::releases(&r.body, &id),
                                Some(Err(_)) => continue,
                                None => None,
                            };
                            let forks = if asked { github(&repo, &format!("forks?sort=stargazers&per_page={FORKS}")).map_or(Vec::new(), |r| forks(&r.body)) } else { Vec::new() };
                            Got::About(key, About { figures, forks })
                        }
                        Want::Made { id, repo } => {
                            let said = github(&repo, RELEASES).and_then(|r| Ok((made::releases(&r.body, &id).ok_or(Why::Answer(0))?, number(&r, "x-ratelimit-remaining").map(|n| n.max(0) as u32))));
                            Got::Made(repo, said)
                        }
                        Want::Board => match get(crate::board::URL).and_then(|b| String::from_utf8(b).ok()) {
                            Some(raw) => Got::Board(raw),
                            None => continue,
                        },
                    };
                    if tell.send(answer).is_err() {
                        return;
                    }
                }
            });
        }
        Looks { ask, got, asked: HashSet::new() }
    }

    /// Ask for the picture of an application once; its page draws it when it is there.
    pub fn want(&mut self, app: &crate::shelf::App) {
        if self.asked.insert(app.key.clone()) {
            let _ = self.ask.send(Want::Look { key: app.key.clone(), id: app.id.clone(), repo: app.repo.clone(), anew: false });
        }
    }

    /// Its page was opened: what came out of it, unless the store `follows` it, its forks, and its picture as it is today.
    pub fn open(&mut self, app: &crate::shelf::App, follows: bool) {
        if app.repo.is_empty() || !self.asked.insert(format!("{}?", app.key)) {
            return;
        }
        // (a question only where there is something to hear)
        let (figures, forks) = (!app.indexed && !follows, app.forks > 0);
        if figures || forks {
            let _ = self.ask.send(Want::About { key: app.key.clone(), id: app.id.clone(), repo: app.repo.clone(), figures, forks });
        }
        if !own(&app.id) {
            let _ = self.ask.send(Want::Look { key: app.key.clone(), id: app.id.clone(), repo: app.repo.clone(), anew: true });
        }
    }

    /// The figures of one of its owner's own; it is answered in every case (`Got::Made`).
    pub fn made(&self, app: &crate::shelf::App) {
        let _ = self.ask.send(Want::Made { id: app.id.clone(), repo: app.repo.clone() });
    }

    /// The leaderboard as it is today. No answer: the one that is there stays.
    pub fn board(&self) {
        let _ = self.ask.send(Want::Board);
    }

    #[cfg(test)]
    pub fn asks(&self) -> &HashSet<String> {
        &self.asked
    }

    /// Pictures the store let go of: they are asked for again when their phones come by.
    pub fn gone(&mut self, keys: &[String]) {
        for k in keys {
            self.asked.remove(k);
        }
    }

    /// The store is opened anew: what was not found is looked for again.
    pub fn again(&mut self, there: &dyn Fn(&str) -> bool) {
        self.asked.retain(|k| there(k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_readmes_own_pictures_are_found_and_no_others() {
        let md = "# Capta\n![Next](evidence/next.png) [![ci](https://img.shields.io/x.png)](x)\n<img src=\"./shots/a.PNG\" width=2>\n![b](https://github.com/k/capta/blob/main/b.png?raw=true) ![c](../c.png) ![d](https://raw.githubusercontent.com/k/capta/main/d.png) ![j](j.jpg)";
        let at = |p: &str| format!("{RAW}/k/capta/HEAD/{p}");
        assert_eq!(shown("k/capta", md), [at("evidence/next.png"), at("shots/a.PNG"), at("b.png"), at("d.png")]);
    }

    #[test]
    fn its_forks_have_the_names_their_makers_gave_them() {
        let raw = br#"[{"full_name":"bo/violetos-capta","description":"Capta Night for VioletOS. In black.","stargazers_count":3},{"full_name":"../x","description":""},{"full_name":"cy/violetos-capta","stargazers_count":0}]"#;
        let all = forks(raw);
        assert_eq!(all.iter().map(|f| (f.name.as_str(), f.by.as_str(), f.stars)).collect::<Vec<_>>(), [("Capta Night", "bo", 3), ("Capta", "cy", 0)]);
        assert!(forks(b"{}").is_empty());
        assert!(file("../x").is_none());
    }
}

#[test]
fn opening_an_indexed_page_never_asks_for_release_counts() {
    let (ask, requests) = channel();
    let (_, got) = channel();
    let mut looks = Looks { ask, got, asked: HashSet::new() };
    let mut app = crate::shelf::App { id: "moonlander".into(), key: "indexed".into(), repo: "a/b".into(), indexed: true, ..Default::default() };
    looks.open(&app, false);
    assert!(requests.try_recv().is_err());
    app.key = "direct".into();
    app.indexed = false;
    looks.open(&app, false);
    assert!(matches!(requests.try_recv(), Ok(Want::About { figures: true, .. })));
}
