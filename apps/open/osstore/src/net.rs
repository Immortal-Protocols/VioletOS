//! The store's list, its pictures and what is told to it, on a thread of its own. The list comes from GitHub, which every
//! phone reads itself (hub.rs), or from a service that has read it already (tools/os-store/worker.mjs), where there is one.
//! What came last is kept in /data, so the store opens at once and without a network.
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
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

pub struct Net {
    ask: Sender<Want>,
    tell: Sender<Got>,
    pub got: Receiver<Got>,
    asked: HashSet<String>,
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
                        let raw = if p.starts_with("/tmp/.osstore.p.") {
                            std::fs::read(&p).map_err(|e| e.to_string())
                        } else {
                            get(&if p.starts_with("https://") { p.clone() } else { format!("{base}{p}") })
                        };
                        match raw.and_then(|b| pics::png(&b).ok_or("it is no picture this phone reads".into())) {
                            Ok(px) => Got::Picture(p, Picture::ready(px)),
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
        Net { ask, tell: mine, got, asked: HashSet::new(), busy: false }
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
        if path.is_empty() || path == "home" || !self.asked.insert(path.to_string()) {
            return;
        }
        if crate::ships::brings(path) {
            // (it came with the store, and waits for no network)
            let (tell, path) = (self.tell.clone(), path.to_string());
            std::thread::spawn(move || tell.send(crate::ships::picture(&path).map_or(Got::NoPicture, |pic| Got::Picture(path, pic))));
        } else {
            let _ = self.ask.send(Want::Picture(path.to_string()));
        }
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
