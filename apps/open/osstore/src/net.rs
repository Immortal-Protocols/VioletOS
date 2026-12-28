//! The store's list, its pictures and what is told to it, on a thread of its own. The list comes from GitHub, which every
//! phone reads itself (hub.rs), or from a service that has read it already (tools/os-store/worker.mjs), where there is one.
//! What came last is kept in /data, so the store opens at once and without a network.
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc::{channel, Receiver, Sender}, Arc, Mutex};
use violet::shop::pics::{self, Picture};

/// A service of the store's, unless the shared setting `osstore.url` names another (a store of one's own, tests).
const URL: Option<&str> = option_env!("VIOLET_OS_STORE_URL");
const LIST: &str = "/data/osstore";
const MOST: usize = 4 << 20;

pub enum Got {
    /// The list, read; or why there is none.
    List(Result<crate::data::Index, String>),
    Picture(String, Picture),
    NoPicture,
    Board(String),
    /// What the releases of a change say (hub.rs).
    About(String, crate::hub::About),
}

enum Want {
    List,
    Picture(String),
    Tell(String, String),
    Board,
    About(String),
    Installed(String),
}

/// The pictures the store brings itself, waiting to be read: one after the other, on one thread. The small ones of a list come before the large ones that only a page shows. (Each had a thread of its own: with twenty things that come with the
/// phone the first page asked for a dozen at once, and on the one core the store has they all came late together, those one looks at too.)
#[derive(Default)]
struct Waits {
    small: std::collections::VecDeque<String>,
    large: std::collections::VecDeque<String>,
    /// What nobody sees yet but may soon: read only while nothing moves, as each takes that one core for as long as five pictures of a movement. (With a first letter in the search one was read in the middle of it: 80 ms, the owner's
    /// phone, 28 December.)
    later: std::collections::VecDeque<String>,
    reads: bool,
}
impl Waits {
    fn put(&mut self, path: String) {
        if path.ends_with(crate::ships::LARGE) { self.large.push_back(path) } else { self.small.push_back(path) }
    }
    /// The next one; Some(None): one waits until nothing moves.
    fn next(&mut self) -> Option<Option<String>> {
        let next = self.small.pop_front().or_else(|| self.large.pop_front()).or_else(|| if pics::something_moves() { None } else { self.later.pop_front() });
        self.reads = next.is_some() || !self.later.is_empty();
        self.reads.then_some(next)
    }
}

pub struct Net {
    ask: Sender<Want>,
    tell: Sender<Got>,
    pub got: Receiver<Got>,
    asked: HashSet<String>,
    own: Arc<Mutex<Waits>>,
    pub busy: bool,
}

pub fn base() -> String {
    let own = violet::sys("get osstore.url");
    let own = own.trim();
    if own.starts_with("http") {
        return own.trim_end_matches('/').to_string();
    }
    match URL.map(|u| u.trim_end_matches('/')).filter(|u| !u.is_empty()) {
        Some(url) => url.to_string(),
        // (an emulator without one asks its own Mac: tools/os-store/host.mjs)
        None if violet::fields(&violet::sys("status")).get("emulator").is_some_and(|v| v == "1") => "http://store.violet".into(),
        None => String::new(),
    }
}

/// GET over HTTPS, or in plain text from this very emulator's Mac (`.violet` names end there and nowhere else).
fn get(url: &str) -> Result<Vec<u8>, String> {
    if let Some(rest) = url.strip_prefix("http://") {
        return plain("GET", rest, b"");
    }
    let r = violet::http::request_with_limit("GET", url, &[("Accept", "*/*")], b"", MOST).map_err(|e| e.to_string())?;
    if r.status == 200 { Ok(r.body) } else { Err(format!("The store answered {}.", r.status)) }
}

fn plain(method: &str, rest: &str, body: &[u8]) -> Result<Vec<u8>, String> {
    use std::io::{Read, Write};
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let name = host.split(':').next().unwrap_or("");
    if !name.ends_with(".violet") {
        return Err("Only an https address can be the store.".into());
    }
    let port = host.split_once(':').and_then(|(_, p)| p.parse().ok()).unwrap_or(80u16);
    let mut s = std::net::TcpStream::connect((name, port)).map_err(|e| e.to_string())?;
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(12)));
    // (1.0: the answer then comes whole, not in chunks)
    let head = format!("{method} /{path} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len());
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(body)).map_err(|e| e.to_string())?;
    let mut all = Vec::new();
    s.take(MOST as u64).read_to_end(&mut all).map_err(|e| e.to_string())?;
    let end = all.windows(4).position(|w| w == b"\r\n\r\n").ok_or("The store's answer was cut off.")?;
    if all.get(9..12) != Some(b"200") {
        return Err(format!("The store answered {}.", String::from_utf8_lossy(all.get(9..12).unwrap_or(b"nothing"))));
    }
    Ok(all[end + 4..].to_vec())
}

impl Net {
    pub fn start() -> Net {
        let (ask, wants) = channel::<Want>();
        let (tell, got) = channel();
        let mine = tell.clone();
        std::thread::spawn(move || {
            pics::gives_way();
            for w in wants {
                let base = base();
                let answer = match w {
                    Want::List => {
                        let served = if base.is_empty() { None } else { get(&format!("{base}/index.json")).ok().and_then(|b| String::from_utf8(b).ok()) };
                        let raw = served.map_or_else(|| crate::hub::list(kept().as_deref(), &crate::board::me()), Ok);
                        // (read and kept here: the pages do not wait for either)
                        Got::List(raw.and_then(|raw| {
                            let list = crate::data::Index::parse(&raw).ok_or("The store’s list cannot be read.")?;
                            if kept().as_deref() != Some(raw.as_str()) {
                                keep(&raw);
                            }
                            Ok(list)
                        }))
                    }
                    // (these too on a way of their own)
                    Want::About(repo) => {
                        let tell = tell.clone();
                        std::thread::spawn(move || {
                            if let Some(a) = crate::hub::about(&repo) {
                                let _ = tell.send(Got::About(repo, a));
                            }
                        });
                        continue;
                    }
                    Want::Installed(repo) => {
                        std::thread::spawn(move || crate::hub::installed(&repo));
                        continue;
                    }
                    Want::Picture(p) => {
                        // (what was made on the Mac comes over the Agent's link, into a file)
                        let (from, size) = crate::ships::sized(&p);
                        let raw = if from.starts_with("/tmp/.osstore.p.") {
                            std::fs::read(from).map_err(|e| e.to_string())
                        } else {
                            get(&if from.starts_with("https://") { from.to_string() } else { format!("{base}{from}") })
                        };
                        let pic = |b: Vec<u8>| crate::ships::made(&b, size);
                        match raw.and_then(|b| pic(b).ok_or("it is no picture this phone reads".into())) {
                            Ok(pic) => Got::Picture(p, pic),
                            Err(why) => {
                                println!("osstore: {p}: {why}");
                                Got::NoPicture
                            }
                        }
                    }
                    // (from GitHub, on its own way: nothing of the store waits for it)
                    Want::Board => {
                        let tell = tell.clone();
                        std::thread::spawn(move || {
                            if let Ok(Ok(raw)) = get(crate::board::URL).map(String::from_utf8) {
                                let _ = tell.send(Got::Board(raw));
                            }
                        });
                        continue;
                    }
                    Want::Tell(..) if base.is_empty() => continue,
                    Want::Tell(path, body) => {
                        let url = format!("{base}{path}");
                        let _ = match url.strip_prefix("http://") {
                            Some(rest) => plain("POST", rest, body.as_bytes()).map(drop),
                            None => violet::http::post(&url, &[("Content-Type", "application/json")], body.as_bytes()).map(drop).map_err(|e| e.to_string()),
                        };
                        continue;
                    }
                };
                if tell.send(answer).is_err() {
                    return;
                }
            }
        });
        Net { ask, tell: mine, got, asked: HashSet::new(), own: Arc::default(), busy: false }
    }

    pub fn list(&mut self) {
        self.busy = true;
        let _ = self.ask.send(Want::List);
    }

    pub fn board(&self) {
        let _ = self.ask.send(Want::Board);
    }

    /// Ask for a picture once; the page draws it when it is there.
    pub fn picture(&mut self, path: &str) {
        self.wants(path, false);
    }
    /// The same for one that may be seen soon.
    pub fn soon(&mut self, path: &str) {
        self.wants(path, true);
    }
    fn wants(&mut self, path: &str, soon: bool) {
        if path.is_empty() || path == "home" {
            return;
        }
        if !self.asked.insert(path.to_string()) {
            // (it is seen now, and still waits among those that may be)
            if !soon {
                let mut waits = self.own.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(at) = waits.later.iter().position(|p| p == path) {
                    let path = waits.later.remove(at).unwrap_or_default();
                    waits.put(path);
                }
            }
            return;
        }
        if crate::ships::brings(path) {
            // (it came with the store, and waits for no network)
            let (tell, own) = (self.tell.clone(), self.own.clone());
            let mut waits = own.lock().unwrap_or_else(|e| e.into_inner());
            if soon { waits.later.push_back(path.to_string()) } else { waits.put(path.to_string()) }
            if !std::mem::replace(&mut waits.reads, true) {
                drop(waits);
                std::thread::spawn(move || {
                    pics::gives_way();
                    while let Some(next) = { let next = own.lock().unwrap_or_else(|e| e.into_inner()).next(); next } {
                        let Some(path) = next else {
                            std::thread::sleep(std::time::Duration::from_millis(16));
                            continue;
                        };
                        let _ = tell.send(crate::ships::picture(&path).map_or(Got::NoPicture, |pic| Got::Picture(path, pic)));
                    }
                });
            }
        } else {
            let _ = self.ask.send(Want::Picture(path.to_string()));
        }
    }

    /// Of the large ones that still wait only these are wanted: whoever types goes past what the letters before brought.
    pub fn only(&mut self, paths: &[String]) {
        let asked = &mut self.asked;
        self.own.lock().unwrap_or_else(|e| e.into_inner()).large.retain(|p| paths.contains(p) || !asked.remove(p));
    }

    /// Pictures the store let go of: they are asked for again when their phones come by.
    pub fn gone(&mut self, paths: &[String]) {
        for p in paths {
            self.asked.remove(p);
        }
    }

    /// Ask again for those that did not come (the store was opened anew).
    pub fn again(&mut self, there: &HashMap<String, Picture>) {
        self.asked.retain(|p| there.contains_key(p));
    }

    /// A change's page was opened: what its releases say, asked once.
    pub fn about(&mut self, repo: &str) {
        if self.asked.insert(format!("{repo}?")) {
            let _ = self.ask.send(Want::About(repo.to_string()));
        }
    }

    /// This phone runs it: GitHub counts that by its release being fetched.
    pub fn installed(&self, repo: &str) {
        let _ = self.ask.send(Want::Installed(repo.to_string()));
    }

    pub fn tell(&self, path: &str, body: String) {
        let _ = self.ask.send(Want::Tell(path.to_string(), body));
    }
}

pub fn kept() -> Option<String> {
    std::fs::read_to_string(LIST).ok()
}

pub fn keep(list: &str) {
    let part = format!("{LIST}.new");
    if std::fs::write(&part, list).is_ok() {
        let _ = std::fs::rename(part, LIST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What comes with the phone is read one after the other: what the list shows first, in the order it was asked for, and then what only a page shows; each once, and something asked for later still comes.
    #[test]
    fn the_pictures_of_the_list_are_read_first() {
        let mut net = Net::start();
        let small: Vec<String> = crate::ships::items().into_iter().map(|i| i.picture).collect();
        let large: Vec<String> = small.iter().take(4).map(|p| crate::ships::large(p)).collect();
        {
            // (nothing is read until all of them wait: as when the first page asks)
            let own = net.own.clone();
            let mut waits = own.lock().unwrap();
            waits.reads = true;
            drop(waits);
            large.iter().chain(&small).chain(&small).for_each(|p| net.picture(p));
            own.lock().unwrap().reads = false;
        }
        net.picture(&crate::ships::large("own.control/hill.png"));
        let wait = std::time::Duration::from_secs(60);
        let mut came = |n: usize| (0..n).map(|_| if let Ok(Got::Picture(path, _)) = net.got.recv_timeout(wait) { path } else { panic!("a picture did not come") }).collect::<Vec<_>>();
        assert_eq!(came(small.len()), small);
        assert_eq!(came(4), large);
        assert_eq!(came(1), ["own.control/hill.png+"]);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(!net.own.lock().unwrap().reads);
        net.asked.clear();
        net.picture(&small[3]);
        assert!(matches!(net.got.recv_timeout(wait), Ok(Got::Picture(path, _)) if path == small[3]));
    }

    /// Pictures are unpacked while nothing moves: those that are seen first, then what may be; one that is seen now goes before the others.
    #[test]
    fn what_may_be_seen_soon_is_read_while_nothing_moves() {
        let mut net = Net::start();
        let all: Vec<String> = crate::ships::items().into_iter().map(|i| i.picture).take(5).collect();
        let wait = std::time::Duration::from_secs(60);
        let come = |net: &Net, long: std::time::Duration| if let Ok(Got::Picture(path, _)) = net.got.recv_timeout(long) { Some(path) } else { None };
        pics::moves(true, false);
        all[..3].iter().for_each(|p| net.soon(p));
        net.picture(&all[3]);
        assert_eq!(come(&net, std::time::Duration::from_millis(200)), None, "nothing is unpacked beside a movement, not even what is seen");
        net.picture(&all[1]);
        pics::moves(false, false);
        assert_eq!([0; 4].map(|_| come(&net, wait).unwrap()), [3, 1, 0, 2].map(|n| all[n].clone()), "what is seen comes first, and one that is seen now");
        assert_eq!(come(&net, std::time::Duration::from_millis(80)), None);
        // (a finger that rests on what moves is not waited for)
        pics::moves(true, false);
        net.picture(&crate::ships::large(&all[0]));
        let begin = std::time::Instant::now();
        assert!(come(&net, wait).is_some() && begin.elapsed() > std::time::Duration::from_millis(500));
        pics::moves(false, false);
        net.soon(&all[4]);
        assert_eq!(come(&net, wait).as_ref(), Some(&all[4]));
        // (large ones that were wanted for what is not in sight any more are not read, and may be asked for again)
        let large: Vec<String> = all[1..4].iter().map(|p| crate::ships::large(p)).collect();
        pics::moves(true, false);
        while net.own.lock().unwrap().reads {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        // (as if one were being read)
        net.own.lock().unwrap().reads = true;
        large.iter().for_each(|p| net.picture(p));
        net.only(&large[2..]);
        assert!(net.own.lock().unwrap().large.iter().eq(&large[2..]) && !net.asked.contains(&large[0]) && net.asked.contains(&large[2]));
        pics::moves(false, false);
    }

    /// How long one takes: `cargo test --release -p osstore -- --ignored how_long_a_picture_takes --nocapture`.
    #[test]
    #[ignore]
    fn how_long_a_picture_takes() {
        for (what, name) in [("in the list", |p: &str| p.to_string()), ("on the wall", |p: &str| format!("{p}{}", crate::ships::THREE)), ("on its page", |p: &str| crate::ships::large(p))] as [(&str, fn(&str) -> String); 3] {
            let all = crate::ships::items();
            let begin = std::time::Instant::now();
            all.iter().for_each(|i| drop(crate::ships::picture(&name(&i.picture)).unwrap()));
            println!("{what}: {:.1} ms each, of {}", begin.elapsed().as_secs_f64() * 1000.0 / all.len() as f64, all.len());
        }
    }
}
