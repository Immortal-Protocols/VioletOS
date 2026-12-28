//! The OS Store's errands to the Mac (docs/os-store.md "Between the phone and the Mac").
//!
//! The store (apps/open/osstore) writes what it wants to /tmp/.osstore.ask and rings `agent.cmd …:store`;
//! only an app whose manifest names `.osstore` can write that file. It goes to the paired Mac as `store`.
//! What the Mac says of it (`store_job`, `store_mine`, pictures) is put where the store reads it, and
//! `agent.store` counts up. The job is kept in /data, so that it is still told after the restart it ends with.
//!
//! In the emulator the Mac puts a finished system under the virtual phone itself. A real phone takes one only
//! by the way every system of its owner's goes (os_install.rs): Display asks for the passcode, the image goes
//! into the other boot slot, is read back and checked. A tap on Install in the store counts as the tap on
//! Home's card, and no more than that: the question stays Display's.
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::os_install::Stand;
use crate::{secure, StagedOffer};

/// A Mac that does not know the store never answers.
const ANSWER: Duration = Duration::from_secs(25);
const OLD_MAC: &str = "Violet Agent on your Mac is too old for the OS Store. Update it first.";
const NOT_STARTED: &str = "It did not start, so your phone went back by itself.";
/// Pictures of what was made: whole phones, a few hundred KB at most.
const MOST: usize = 4 << 20;

pub struct Files {
    pub ask: String,
    pub job: String,
    pub mine: String,
    /// A picture is `<this><its name>`.
    pub picture: String,
    /// The job, across a restart.
    pub kept: String,
    /// What the running system is made of (tools/os_store.py).
    pub system: String,
}

impl Files {
    pub fn phone() -> Files {
        let tmp = |what| format!("/tmp/.osstore.{what}");
        Files { ask: tmp("ask"), job: tmp("job"), mine: tmp("mine"), picture: tmp("p."), kept: "/data/agent.store.json".into(), system: "/etc/violet-changes.json".into() }
    }
    #[cfg(test)]
    pub fn test() -> Files {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("agent-store-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let _ = std::fs::create_dir_all(&dir);
        let file = |what: &str| dir.join(what).display().to_string();
        Files { ask: file("ask"), job: file("job"), mine: file("mine"), picture: file("p."), kept: file("kept"), system: file("system") }
    }
}

pub struct Shop {
    pub files: Files,
    count: u64,
    /// What is on its way, or came of it; Null when nothing is.
    job: Value,
    /// Since when it waits for the Mac's first word.
    asked: Option<Instant>,
    /// Asked for while the Mac was away.
    unsent: Option<Value>,
    /// A picture on its way: its name, its bytes, how many have come.
    picture: Option<(String, Vec<u8>, usize)>,
}

impl Shop {
    pub fn new(files: Files) -> Shop {
        Shop { files, count: 0, job: Value::Null, asked: None, unsent: None, picture: None }
    }
    fn id(&self) -> &str {
        self.job["id"].as_str().unwrap_or("")
    }
    fn state(&self) -> &str {
        self.job["state"].as_str().unwrap_or("")
    }
    fn going(&self) -> bool {
        matches!(self.state(), "asked" | "working" | "allow")
    }
    /// The system that runs now, by the name of its list ("" for one that was not made from a list).
    fn running(&self) -> String {
        std::fs::read_to_string(&self.files.system).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["id"].as_str().map(String::from)).unwrap_or_default()
    }
}

fn put(path: &str, text: &str) {
    let next = format!("{path}.next");
    if let Err(e) = std::fs::write(&next, text).and_then(|_| std::fs::rename(&next, path)) {
        println!("agent: {path}: {e}");
    }
}

impl crate::Agent {
    /// The store shows what changed: `agent.store` counts.
    fn shop_ring(&mut self) {
        self.shop.count += 1;
        let _ = (self.sys_hook)(&format!("set agent.store {}", self.shop.count));
    }

    fn shop_tell(&mut self) {
        if self.shop.job.is_null() {
            let _ = std::fs::remove_file(&self.shop.files.job);
            let _ = std::fs::remove_file(&self.shop.files.kept);
        } else {
            let text = self.shop.job.to_string();
            put(&self.shop.files.job, &text);
            put(&self.shop.files.kept, &text);
        }
        self.shop_ring();
    }

    fn shop_failed(&mut self, why: &str) {
        self.shop.job["state"] = json!("failed");
        self.shop.job["message"] = json!(why);
        self.shop.asked = None;
        self.shop.unsent = None;
        self.shop_tell();
    }

    /// `agent.cmd …:store`: the store wrote what it wants.
    pub(crate) fn shop_errand(&mut self) {
        let Ok(raw) = std::fs::read_to_string(&self.shop.files.ask) else { return };
        let _ = std::fs::remove_file(&self.shop.files.ask);
        let Ok(mut v) = serde_json::from_str::<Value>(&raw) else { return };
        let ask = v["ask"].as_str().unwrap_or("").to_string();
        v["t"] = json!("store");
        match ask.as_str() {
            // (a star is given by who is signed in to GitHub, and that is the Mac)
            "mine" | "star" => self.send_json(v),
            "build" | "prepare" => {
                if self.shop.going() {
                    return;
                }
                let id = secure::hex(&secure::random::<8>());
                let (how, about) = if ask == "build" { (v["how"].clone(), v["about"].clone()) } else { (json!("publish"), v["id"].clone()) };
                println!("agent: store {ask} {id} ({how}, {about})");
                self.shop.job = json!({"id": id, "state": "asked", "how": how, "about": about, "title": v["title"], "pct": 0, "step": 0, "message": "", "list": v["list"]});
                v["job"] = json!(id);
                self.shop_offer(&ask);
                self.shop_send(v);
            }
            // what is somebody's own on the page of what they made, one more picture for it, and into the store with it
            "words" | "picture" | "publish" => {
                v["job"] = json!(self.shop.id());
                if ask != "words" {
                    self.shop.job["state"] = json!("asked");
                    self.shop.job["pct"] = json!(0);
                }
                self.shop_send(v);
            }
            "cancel" => {
                v["job"] = json!(self.shop.id());
                self.send_json(v);
                self.shop.job = Value::Null;
                self.shop.unsent = None;
                self.shop_tell();
            }
            // the emulator is the Mac's to start again; a phone does it itself
            "restart" if self.emulator => {
                v["job"] = json!(self.shop.id());
                self.send_json(v);
            }
            "restart" => {
                let _ = (self.sys_hook)("power reboot");
            }
            // (a phone goes back by Display's own question, and Home asks it: home/src/changed.rs)
            "undo" if self.emulator => self.send_json(v),
            _ => {}
        }
    }

    /// To the Mac now, or when it is back.
    fn shop_send(&mut self, v: Value) {
        if self.session.is_some() {
            self.shop.asked = Some(Instant::now());
            self.send_json_sure(v);
        } else {
            self.shop.job["message"] = json!("Waiting for your Mac");
            self.shop.unsent = Some(v);
        }
        self.shop_tell();
    }

    /// On a real phone the system comes the way of every system from the Mac: as an offer, which the tap in the
    /// store accepted.
    fn shop_offer(&mut self, ask: &str) {
        if self.emulator || ask != "build" {
            return;
        }
        if self.os_install.is_some() || self.os_restart_waits() {
            return;
        }
        let job = &self.shop.job;
        let offer = StagedOffer::from_json(&json!({"offer_id": job["id"], "kind": "os_full", "title": job["title"], "summary": "Your Mac is building it", "state": "building", "accepted": true}), &self.mac_name());
        if let Some(offer) = offer {
            offer.persist();
            self.offer_pub = Some(offer.compact_setting());
            self.staged_offer = Some(offer);
        }
    }

    /// What the Mac says of the job.
    pub(crate) fn receive_store_job(&mut self, v: &Value) {
        let id = v["id"].as_str().unwrap_or("");
        if id.is_empty() || id != self.shop.id() {
            return;
        }
        self.shop.asked = None;
        let state = v["state"].as_str().unwrap_or("");
        // (once the phone has the system it says itself how far it is: `shop_os`)
        if state == "working" && self.os_install.as_ref().is_some_and(|i| i.offer_id == id) {
            return;
        }
        for (k, value) in v.as_object().into_iter().flatten().filter(|(k, _)| !matches!(k.as_str(), "t" | "id" | "list")) {
            self.shop.job[k] = value.clone();
        }
        let told = matches!(state, "restart" | "page" | "published" | "failed");
        if told {
            violet::faceplate::feel::haptic(if state == "failed" { "error" } else { "success" });
        }
        if matches!(state, "failed" | "none") && self.staged_offer.as_ref().is_some_and(|o| o.offer_id == id) {
            self.cancel_os_install(false);
            self.clear_staged_offer();
        }
        if state == "none" {
            self.shop.job = Value::Null;
        }
        if state == "restart" {
            self.shop_next();
        }
        self.shop_note(state);
        self.shop_tell();
    }

    /// What the next start is for, so that Home can say it once it runs (home/src/changed.rs): "ID|HOW|TITLE" in
    /// one word of a setting's length.
    fn shop_next(&mut self) {
        let part = |k: &str| self.shop.job[k].as_str().unwrap_or("").to_string();
        let (system, how) = (part("system"), part("how"));
        if system.is_empty() || how == "publish" {
            return;
        }
        let mut word: String = format!("{system}|{how}|{}", part("title").replace(['|', '\n', '\t'], " ").trim().replace(' ', "~"));
        while word.len() > 64 {
            word.pop();
        }
        let _ = (self.sys_hook)(&format!("set osstore.next {word}"));
    }

    /// "Violet tells you when it's done": a notification when what one waits for is there and the store is not in front.
    fn shop_note(&mut self, state: &str) {
        let title = self.shop.job["title"].as_str().unwrap_or("").to_string();
        let words = match state {
            "restart" => format!("{title} is ready. Restart when you like"),
            "page" => format!("{title} is ready for the store"),
            "published" => format!("{title} is in the store"),
            "failed" => format!("{title}: open the OS Store to see what happened"),
            _ => return,
        };
        if title.is_empty() || (self.sys_hook)("front").trim() == "/apps/osstore" {
            return;
        }
        let _ = (self.sys_hook)(&format!("notify {words}"));
    }

    pub(crate) fn receive_store_mine(&mut self, v: &Value) {
        let mut mine = json!({"made": v["made"]});
        // (how the star stands on GitHub that was tapped last: lib/violet/src/shop/stars.rs)
        if v["star"].is_object() {
            mine["star"] = v["star"].clone();
        }
        put(&self.shop.files.mine, &mine.to_string());
        self.shop_ring();
    }

    /// A piece of a picture (record 0x35): its name's length and the name, where the piece belongs, how long the
    /// picture is, the bytes.
    pub(crate) fn store_picture(&mut self, body: &[u8]) {
        let Some((&n, rest)) = body.split_first() else { return };
        let n = n as usize;
        if rest.len() < n + 8 || n == 0 || n > 60 {
            return;
        }
        let Ok(name) = std::str::from_utf8(&rest[..n]) else { return };
        if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return;
        }
        let word = |i: usize| u32::from_le_bytes(rest[n + i..n + i + 4].try_into().unwrap()) as usize;
        let (at, of, piece) = (word(0), word(4), &rest[n + 8..]);
        if of == 0 || of > MOST || at + piece.len() > of {
            return;
        }
        if at == 0 || self.shop.picture.as_ref().is_none_or(|p| p.0 != name || p.1.len() != of) {
            self.shop.picture = Some((name.into(), vec![0; of], 0));
        }
        let Some(p) = self.shop.picture.as_mut() else { return };
        p.1[at..at + piece.len()].copy_from_slice(piece);
        p.2 += piece.len();
        if p.2 >= of {
            let (name, data, _) = self.shop.picture.take().unwrap();
            let path = format!("{}{name}", self.shop.files.picture);
            let next = format!("{path}.next");
            if std::fs::write(&next, data).and_then(|_| std::fs::rename(&next, &path)).is_ok() {
                self.shop_ring();
            }
        }
    }

    /// A session with the Mac is up: what runs here, what this phone still waits for, and what it asked meanwhile.
    pub(crate) fn shop_session(&mut self) {
        let hello = json!({"t": "store", "ask": "hello", "system": self.shop.running(), "job": self.shop.id(), "state": self.shop.state()});
        self.send_json(hello);
        if let Some(v) = self.shop.unsent.take() {
            self.shop_send(v);
        }
    }

    /// At start: the job from before, and whether a restart brought what it was for.
    pub(crate) fn shop_start(&mut self) {
        let kept = std::fs::read_to_string(&self.shop.files.kept).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_default();
        if kept["id"].as_str().is_none_or(str::is_empty) {
            return;
        }
        self.shop.job = kept;
        let wants = self.shop.job["system"].as_str().unwrap_or("").to_string();
        match self.shop.state() {
            "restart" if !wants.is_empty() && self.shop.running() == wants => {
                println!("agent: store {}: it runs", self.shop.id());
                self.shop.job = Value::Null;
            }
            "restart" if (self.sys_hook)("get agent.os_restart").trim() != "1" && !self.os_restart_waits() => return self.shop_failed(NOT_STARTED),
            // (its message to the Mac went with the restart)
            "asked" => return self.shop_failed("Stopped by a restart. Try again."),
            _ => {}
        }
        self.shop_tell();
    }

    /// Where a system of the store's is on this phone (os_install.rs): the same, as the store shows it.
    pub(crate) fn shop_os(&mut self, offer_id: &str, stand: &Stand) {
        if offer_id != self.shop.id() || offer_id.is_empty() {
            return;
        }
        let mac = self.mac_name();
        let (state, pct, message) = match stand.state {
            "approving" => ("allow", 80, format!("A system from {mac}")),
            "installing" => ("working", 80 + u64::from(stand.pct) * 15 / 100, "Installing it on your phone".into()),
            "verifying" => ("working", 95 + u64::from(stand.pct) * 5 / 100, "Checking it".into()),
            "restart_ready" => ("restart", 100, String::new()),
            "rolled_back" => ("failed", 0, NOT_STARTED.into()),
            "failed" => ("failed", 0, format!("{}.", stand.message.trim_end_matches('.'))),
            _ => return,
        };
        let turned = self.shop.state() != state;
        if !turned && self.shop.job["pct"] == json!(pct) {
            return;
        }
        self.shop.job["state"] = json!(state);
        self.shop.job["pct"] = json!(pct);
        self.shop.job["message"] = json!(message);
        if turned {
            if state == "restart" {
                self.shop_next();
            }
            self.shop_note(state);
        }
        self.shop_tell();
    }

    /// On every pass of the loop.
    pub(crate) fn poll_shop(&mut self, now: Instant) {
        if self.shop.asked.is_some_and(|at| now.saturating_duration_since(at) >= ANSWER) && self.shop.state() == "asked" {
            self.shop_failed(OLD_MAC);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    struct Bench {
        a: crate::Agent,
        rx: std::sync::mpsc::Receiver<Vec<u8>>,
        mac: secure::Session,
        sys: Arc<Mutex<Vec<String>>>,
    }

    impl Bench {
        fn new(emulator: bool) -> Bench {
            let (mut a, rx, mac, ..) = crate::tests::connected_agent();
            a.emulator = emulator;
            let sys = Arc::new(Mutex::new(Vec::new()));
            let log = sys.clone();
            a.sys_hook = Box::new(move |line| {
                log.lock().unwrap().push(line.to_string());
                "ok".into()
            });
            Bench { a, rx, mac, sys }
        }
        fn said(&mut self) -> Vec<Value> {
            crate::tests::drain_json(&self.rx, &mut self.mac)
        }
        fn ask(&mut self, v: Value) -> Vec<Value> {
            std::fs::write(&self.a.shop.files.ask, v.to_string()).unwrap();
            assert!(!self.a.handle_agent_cmd("store"));
            self.said()
        }
        fn job(&self) -> Value {
            std::fs::read_to_string(&self.a.shop.files.job).map_or(Value::Null, |t| serde_json::from_str(&t).unwrap())
        }
        fn install(&mut self) -> String {
            let said = self.ask(json!({"ask": "build", "how": "install", "about": "ann/snow", "title": "Snowfall", "list": [{"repo": "ann/snow", "commit": "c"}]}));
            assert_eq!((said[0]["t"].as_str(), said[0]["ask"].as_str(), &said[0]["list"][0]["repo"]), (Some("store"), Some("build"), &json!("ann/snow")));
            assert_eq!((&self.job()["state"], &self.job()["title"]), (&json!("asked"), &json!("Snowfall")));
            said[0]["job"].as_str().unwrap().to_string()
        }
        fn mac(&mut self, v: Value) {
            self.a.on_json(v);
        }
    }

    #[test]
    fn a_change_goes_to_the_mac_and_its_progress_to_the_store() {
        let mut b = Bench::new(true);
        let id = b.install();
        assert!(b.a.staged_offer.is_none(), "the Mac puts it under the emulator itself");
        b.mac(json!({"t": "store_job", "id": id, "state": "working", "pct": 42, "step": 1, "message": "Building the apps"}));
        assert_eq!((&b.job()["pct"], &b.job()["about"]), (&json!(42), &json!("ann/snow")));
        // one at a time; and what is said of another job changes nothing
        assert!(b.ask(json!({"ask": "build", "how": "remove", "about": "x/y", "title": "Other", "list": []})).is_empty());
        b.mac(json!({"t": "store_job", "id": "another", "state": "failed"}));
        assert_eq!(b.job()["state"], json!("working"));
        b.mac(json!({"t": "store_job", "id": id, "state": "restart", "pct": 100, "system": "list-1", "message": ""}));
        assert_eq!(b.job()["state"], json!("restart"));
        assert!(b.sys.lock().unwrap().iter().any(|l| l.starts_with("notify Snowfall is ready")));
        assert!(b.sys.lock().unwrap().iter().any(|l| l == "set osstore.next list-1|install|Snowfall"), "for Home, after the restart");
        assert_eq!(b.ask(json!({"ask": "restart"}))[0]["ask"], json!("restart"));
        assert!(b.sys.lock().unwrap().iter().filter(|l| l.starts_with("set agent.store ")).count() >= 3);
    }

    #[test]
    fn after_the_restart_it_is_told_whether_it_runs() {
        for (runs, left) in [("list-1", None), ("list-0", Some(NOT_STARTED))] {
            let mut b = Bench::new(true);
            let id = b.install();
            b.mac(json!({"t": "store_job", "id": id, "state": "restart", "system": "list-1"}));
            // the Agent starts again, in one system or the other
            let mut c = Bench::new(true);
            std::mem::swap(&mut c.a.shop.files, &mut b.a.shop.files);
            std::fs::write(&c.a.shop.files.system, format!("{{\"violet\":1,\"id\":\"{runs}\",\"changes\":[]}}")).unwrap();
            c.a.shop_start();
            assert_eq!(c.job()["message"].as_str(), left);
            c.a.shop_session();
            let hello = c.said();
            assert_eq!((&hello[0]["ask"], &hello[0]["system"]), (&json!("hello"), &json!(runs)));
        }
    }

    #[test]
    fn asked_while_the_mac_is_away_it_is_said_when_it_is_back() {
        let mut b = Bench::new(true);
        let session = b.a.session.take();
        std::fs::write(&b.a.shop.files.ask, json!({"ask": "prepare", "id": "loupe", "title": "Text loupe"}).to_string()).unwrap();
        b.a.handle_agent_cmd("store");
        assert_eq!((&b.job()["message"], &b.job()["how"]), (&json!("Waiting for your Mac"), &json!("publish")));
        b.a.session = session;
        b.a.shop_session();
        let said = b.said();
        assert_eq!(said.iter().map(|m| m["ask"].as_str().unwrap()).collect::<Vec<_>>(), ["hello", "prepare"]);
        // a Mac that never answers does not know the store
        b.a.poll_shop(Instant::now() + ANSWER);
        assert_eq!(b.job()["message"], json!(OLD_MAC));
    }

    #[test]
    fn a_real_phone_takes_it_as_its_owners_system() {
        let mut b = Bench::new(false);
        let id = b.install();
        let offer = b.a.staged_offer.clone().expect("an offer the tap in the store accepted");
        assert_eq!((offer.offer_id.as_str(), offer.accepted, offer.raw_kind.as_str(), offer.state.as_str()), (id.as_str(), true, "os_full", "building"));
        let stand = |state, pct| Stand { state, pct, message: "Why".into() };
        b.a.shop_os(&id, &stand("approving", 0));
        assert_eq!(b.job()["state"], json!("allow"));
        b.a.shop_os(&id, &stand("installing", 100));
        assert_eq!((&b.job()["state"], &b.job()["pct"]), (&json!("working"), &json!(95)));
        b.a.shop_os(&id, &stand("restart_ready", 100));
        assert_eq!(b.job()["state"], json!("restart"));
        assert!(b.ask(json!({"ask": "restart"})).is_empty());
        assert!(b.sys.lock().unwrap().iter().any(|l| l == "power reboot"), "it restarts itself");
        // a failure on the Mac takes the offer away with it
        let mut b = Bench::new(false);
        let id = b.install();
        b.mac(json!({"t": "store_job", "id": id, "state": "failed", "message": "They do not fit.", "conflict": ["Snowfall", "Rain"]}));
        assert!(b.a.staged_offer.is_none());
        assert_eq!(b.job()["conflict"], json!(["Snowfall", "Rain"]));
    }

    #[test]
    fn a_star_goes_to_the_mac_with_its_wish_and_what_is_yours_with_its_category() {
        let mut b = Bench::new(true);
        let said = b.ask(json!({"ask": "star", "repo": "ann/snow", "on": false, "as": "7-s1"}));
        assert_eq!((&said[0]["t"], &said[0]["repo"], &said[0]["on"], &said[0]["as"]), (&json!("store"), &json!("ann/snow"), &json!(false), &json!("7-s1")));
        b.mac(json!({"t": "store_mine", "made": [], "star": {"repo": "ann/snow", "on": true, "ok": false, "as": "7-s1"}}));
        let mine = |b: &Bench| serde_json::from_str::<Value>(&std::fs::read_to_string(&b.a.shop.files.mine).unwrap()).unwrap();
        assert_eq!(mine(&b)["star"]["on"], json!(true), "it could not be taken back");
        b.mac(json!({"t": "store_mine", "made": []}));
        assert!(mine(&b)["star"].is_null());
        // your page: another picture is work the Mac answers for, what is written is not
        let id = b.ask(json!({"ask": "prepare", "id": "snow", "title": "Snow"}))[0]["job"].as_str().unwrap().to_string();
        b.mac(json!({"t": "store_job", "id": id, "state": "page", "pct": 100, "page": {"name": "Snow"}}));
        let said = b.ask(json!({"ask": "words", "id": "snow", "name": "Snow", "category": "Looks", "pictures": ["phone.png"]}));
        assert_eq!((&said[0]["category"], &said[0]["pictures"], &said[0]["job"]), (&json!("Looks"), &json!(["phone.png"]), &json!(id)));
        assert_eq!(b.job()["state"], json!("page"));
        let said = b.ask(json!({"ask": "picture", "id": "snow", "open": "music"}));
        assert_eq!((&said[0]["ask"], &said[0]["open"], &b.job()["state"]), (&json!("picture"), &json!("music"), &json!("asked")));
        b.a.poll_shop(Instant::now() + ANSWER);
        assert_eq!((&b.job()["message"], &b.job()["page"]["name"]), (&json!(OLD_MAC), &json!("Snow")), "a Mac that takes only one picture says nothing");
    }

    #[test]
    fn a_picture_comes_in_pieces_and_only_under_a_plain_name() {
        let mut b = Bench::new(true);
        let whole: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
        let piece = |name: &str, at: usize, of: usize, data: &[u8]| [&[0x35, name.len() as u8][..], name.as_bytes(), &(at as u32).to_le_bytes(), &(of as u32).to_le_bytes(), data].concat();
        for (i, p) in whole.chunks(14_000).enumerate() {
            b.a.on_record(&piece("text-loupe", i * 14_000, whole.len(), p));
        }
        let path = format!("{}text-loupe", b.a.shop.files.picture);
        assert_eq!(std::fs::read(path).unwrap(), whole);
        b.a.on_record(&piece("../x", 0, 1, b"a"));
        b.a.on_record(&piece("loupe", 4, 3, b"a"));
        b.a.on_record(&[0x35]);
        assert!(b.a.shop.picture.is_none());
        b.mac(json!({"t": "store_mine", "made": [{"id": "text-loupe", "name": "Text loupe"}]}));
        assert!(std::fs::read_to_string(&b.a.shop.files.mine).unwrap().contains("Text loupe"));
    }
}
