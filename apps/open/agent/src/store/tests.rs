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
