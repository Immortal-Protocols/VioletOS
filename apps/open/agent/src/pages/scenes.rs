//! The pages as the design shows them (companion/mac/taste/os-store/v8/agent.js), with its example words, for pictures:
//! `AGENT_SCENE=NAME` with the app on the Mac (tools/violet_dev.py mac agent --scene NAME) and `AGENT_SCREEN_OUT` with the
//! tests. A phone has none of this.
use super::*;
use serde_json::json;

pub const ALL: [&str; 58] = [
    "first", "scan", "show", "show-soon", "show-offline", "show-silent", "show-read", "show-left", "joining", "joining-offline", "mac-offline", "paired", "mac", "who", "home", "type", "plus", "apps", "dictate", "voice", "speak", "chats", "think", "plan", "more", "build", "steps", "add", "stopped",
    "need", "broke", "ready", "talk", "asleep", "chat-build", "done", "asked", "photo", "speak-plan", "waits", "model", "level", "change", "change-said", "changes", "new", "found", "work", "work-add", "notices", "error", "talked-work", "joining-silent", "long", "long-talk", "long-talk-up", "chats-down", "apps-down",
];

const MOD: &str = "Mod github.com/Leanderlorenzo/violet-droplet-volume for me and change this: bigger drops, on the left";

/// A Mac that is there: a session of its own with nobody at the other end.
fn mac(a: &mut Agent) {
    let (phone, mac) = (crate::secure::Identity::from_seed([7; 32]), crate::secure::Identity::from_seed([22; 32]));
    let (pk, mk) = (phone.public(), mac.public());
    let room = crate::secure::session_room(&pk, &mk);
    let offer = crate::secure::offer(&phone, crate::secure::PHONE, crate::secure::SESSION, &room, None);
    let Some(hp) = crate::secure::parse_hello(&offer.message, &room) else { return };
    let answer = crate::secure::answer(&mac, crate::secure::MAC, crate::secure::SESSION, &room, None, &hp.x);
    let Some(hm) = crate::secure::parse_hello(&answer.message, &room) else { return };
    a.session = crate::secure::complete(offer, &hm, crate::secure::PHONE, &room, &pk, &mk);
    a.saved.peer = Some(mk);
    a.saved.peer_name = "MacBook Air".into();
    a.relay_up = true;
    a.direct_up = Some("192.168.1.20:4242".into());
    a.mac_tells = true;
    a.mac_said_hello = true;
    a.typed_status_supported = true;
    can_choose(a, "codex");
}

/// ChatGPT's models, as a Mac tells them.
pub(super) fn models() -> serde_json::Value {
    json!([{"id": "gpt-6.2-sol", "name": "GPT-6.2 Sol", "levels": ["low", "medium", "high"], "usable": true}, {"id": "gpt-6.1-terra", "name": "GPT-6.1 Terra", "levels": ["low", "medium", "high"], "usable": true}, {"id": "gpt-6-astra", "name": "GPT-6 Astra", "levels": [], "usable": true}])
}
fn can_choose(a: &mut Agent, selected: &str) {
    a.on_json(json!({"t": "chat_models", "selected": selected, "revision": "1", "options": [
        {"id": "local", "label": "Violet", "available": true},
        {"id": "codex", "label": "ChatGPT", "available": true, "models": models(), "model": "gpt-6.2-sol", "level": "medium"},
        {"id": "bro", "label": "Bro", "available": false, "reason": "Set up on your Mac"}]}));
}

fn talk(a: &mut Agent, name: &str, lines: &[(bool, &str)]) {
    a.lines = lines.iter().map(|(you, t)| (*you, t.to_string())).collect();
    a.chat.name = name.into();
    a.chat.at = violet::time::now_utc();
}

/// A talk that is longer than the page, with everything in it that people and she say.
pub(super) const LONG_TALK: [(bool, &str); 11] = [
    (true, "Why is my battery low?"),
    (false, "Maps was open for two hours with the screen on. That took 38 of the 60 per cent you used today.\n\nThree things help:\n\n1. Dim the screen while Maps leads you\n2. Let Maps rest when the phone lies still, so that it does not ask where you are every second\n3. Load the map of your city once\n\nI can do the first two for you now. They change nothing else."),
    (true, "Do the first two"),
    (true, "And tell me when it is done, please"),
    (false, "Both are on. Maps dims after ten seconds and rests while the phone lies still."),
    (true, "Change Sunslip: Make it slower"),
    (false, "The glider falls more slowly now, and turns wider."),
    (true, "What do people say about the weather at Zandvoort tomorrow? I would like to go there with the bikes, and be back before it gets dark."),
    (false, "Dry until four, then rain from the west. The wind is weak in the morning.\n\nIt gets dark at 16:32. If you leave at ten you have five hours there."),
    (true, "Great"),
    (false, "Shall I wake you at eight?"),
];

/// What a camera would see: a Mac on a desk that shows its code.
fn desk() -> (usize, usize, Vec<u8>) {
    let (w, h) = (480usize, 360usize);
    let code = qrcodegen::QrCode::encode_text("violet-agent:1?example", qrcodegen::QrCodeEcc::Medium).ok();
    let upright = |x: usize, y: usize| -> u8 {
        // (the picture fills the screen's height: of its width the middle is seen)
        let (u, v) = ((x as f32 - 180.) * 800. / 480. + 180., y as f32 / 480. * 800.);
        let screen = (60. ..316.).contains(&u) && (218. ..400.).contains(&v);
        if let (true, Some(q)) = ((140. ..236.).contains(&u) && (262. ..358.).contains(&v), &code) {
            let n = q.size() as f32;
            return if q.get_module(((u - 140.) / 96. * n) as i32, ((v - 262.) / 96. * n) as i32) { 20 } else { 236 };
        }
        if screen { 236 } else { (118. - 40. * (v / 800.) + 12. * (u / 90.).sin()) as u8 }
    };
    let mut grey = vec![0; w * h];
    for y in 0..w {
        for x in 0..h {
            grey[(h - 1 - x) * w + y] = upright(x, y);
        }
    }
    (w, h, grey)
}

/// The apps of a phone on which somebody made four.
pub(super) fn apps() -> Vec<crate::wish::App> {
    let installed = [("tides", "Tide Table"), ("sunslip", "Sunslip"), ("west", "Dead West"), ("score", "Score")].map(|(n, t)| format!("{n}\t9000\t{t}\n")).concat();
    let home = ["music\tMusic", "notes\tNotes", "recorder\tRecorder", "calculator\tCalculator", "compass\tCompass", "maps\tMaps", "chess\tChess", "meld\tMeld", "health\tHealth", "bitchat\tbitchat", "arcade\tArcade", "store\tStore", "settings\tSettings", "myviolet\tMy Violet", "agent\tAgent"].join("\n");
    let mine = "fp.mine.tides=weather\nfp.mine.sunslip=orbit\nfp.mine.west=moon\nfp.mine.score=scorekeeper\n".to_string();
    let ago = |days: i64| violet::time::now_utc() - days * 86_400;
    let made = [("tides", 0), ("sunslip", 4), ("west", 5), ("score", 24)].map(|(n, days)| (n.to_string(), String::new(), ago(days)));
    crate::wish::apps(&crate::wish::Sources { installed, home, mine, ..Default::default() }, &made)
}

/// Put the agent into the state of a scene. False: there is none of that name.
pub fn set(a: &mut Agent, name: &str) -> bool {
    let now = Instant::now();
    a.saved.name = "Violet Phone".into();
    a.relay = "https://relay.violetphone.com".into();
    a.secret = Some([9; 32]);
    a.relay_up = true;
    a.emulator = false;
    if !matches!(name, "first" | "scan") && !name.starts_with("show") && !name.starts_with("joining") {
        mac(a);
    }
    let took = |parts: &[(&str, u64)]| json!(parts.iter().map(|(t, s)| json!({"text": t, "s": s})).collect::<Vec<_>>());
    let mut steps = took(&[("Read how it is drawn", 9), ("Made the drops larger", 41), ("Putting the drops on the left", 12)]);
    steps[1]["diff"] = json!(["- const DROP: f32 = 5.0;", "+ const DROP: f32 = 10.0;", "  // they run in from here", "- let edge = W - drop.x;", "+ let edge = drop.x;"]);
    let brief = "VioletOS Mission #7: Bigger drops\nCategory: Apps | Tier: Small\nIssue: https://github.com/Immortal-Protocols/VioletOS/issues/7";
    match name {
        "first" | "home" => {}
        "scan" => {
            a.composer.view.page = Page::Scan;
            a.preview = Some(desk());
        }
        "show" | "show-soon" | "show-offline" | "show-silent" | "show-read" | "show-left" => {
            a.composer.view.page = Page::Show;
            a.relay_up = matches!(name, "show" | "show-read" | "show-left");
            a.no_way = match name {
                "show-offline" => Some(crate::NoWay::Offline),
                "show-silent" => Some(crate::NoWay::Silent),
                _ => None,
            };
            a.came = match name {
                "show-read" => Some(true),
                "show-left" => Some(false),
                _ => None,
            };
        }
        "joining" | "joining-offline" | "joining-silent" => {
            if name == "joining-silent" {
                a.composer.view.waits.pairs = Some(now - Duration::from_secs(30));
            }
            if name == "joining-offline" {
                (a.relay_up, a.no_way) = (false, Some(crate::NoWay::Offline));
            }
            a.invitation = Some(crate::secure::Invitation { relay: a.relay.clone(), key: [0; 32], secret: [0; 32], name: "MacBook Air".into(), from_mac: true });
        }
        "mac-offline" => {
            a.composer.view.go(Page::Mac);
            (a.session, a.relay_up, a.no_way) = (None, false, Some(crate::NoWay::Offline));
        }
        "paired" => a.composer.view.paired_at = Some(now - Duration::from_secs(6)),
        "mac" | "who" => {
            a.mac_settings = Some((true, true));
            a.composer.view.go(Page::Mac);
            if name == "who" {
                a.composer.view.go(Page::Who);
            }
        }
        "type" => a.write("A tea timer that rings twice"),
        // (as much as can be written at once)
        "long" => {
            let words = "Every row of the timer shows how long the tea has been in the pot. ".repeat(80);
            a.write(&words[..crate::chat::MOST_WRITTEN]);
        }
        "plus" => {
            (a.composer.view.pictures_go, a.composer.view.came_from) = (true, "maps".into());
            a.composer.view.menu = Menu::Plus;
        }
        // (the talk at its end, and in the middle of it: there something is on its way out of sight at both ends)
        "long-talk" | "long-talk-up" => {
            a.composer.view.apps = apps();
            talk(a, "Battery", &LONG_TALK);
            if name == "long-talk-up" {
                let mut log = a.composer.log.borrow_mut();
                log.scroll.set(282.);
                log.at_end = false;
            }
        }
        "chats-down" => {
            let hours = |n: i64| violet::time::now_utc() - n * 3600;
            for (n, title) in ["Rounds", "A list for the market", "The wind tomorrow", "Larger words in Notes", "Why is my battery low?", "A tea timer", "Darker at night", "Sunslip, but slower", "What is a tide?", "A map without streets", "Two alarms", "Wake me at eight"].into_iter().enumerate() {
                a.chats.keep(&format!("{n:032x}"), title, hours(200 - 9 * n as i64), &[(true, title.to_string()), (false, "Done.".to_string())]);
            }
            a.composer.view.go(Page::Chats);
            a.composer.view.list.borrow_mut().set(186.);
        }
        "apps" | "found" | "apps-down" => {
            a.composer.view.apps = apps();
            a.composer.view.go(Page::Apps);
            if name == "apps-down" {
                a.composer.view.list.borrow_mut().set(214.);
            }
            if name == "found" {
                (a.composer.view.search, a.composer.view.seeking) = ("m".into(), true);
            }
        }
        "new" => a.wish_for(crate::wish::About::new_one(false), ""),
        "model" => a.composer.view.menu = Menu::Models,
        // (one that has the most levels a Mac names)
        "level" => {
            a.on_json(json!({"t": "chat_models", "selected": "claude", "revision": "2", "options": [
                {"id": "local", "available": true},
                {"id": "codex", "available": true, "models": models(), "model": "gpt-6.2-sol", "level": "medium"},
                {"id": "claude", "available": true, "models": [{"id": "opus-5.6", "name": "Opus 5.6", "levels": ["low", "medium", "high", "xhigh", "max"], "usable": true}], "model": "opus-5.6", "level": "high"},
                {"id": "bro", "available": false, "reason": "Set up on your Mac"}]}));
            a.composer.view.menu = Menu::Models;
        }
        "changes" => {
            a.composer.view.apps = apps();
            talk(a, "Change Sunslip", &[(true, "Change Sunslip: Make it slower"), (false, "The glider falls more slowly now, and turns wider.")]);
            a.activity = Activity::Building;
            a.making.now("Making it", now);
        }
        "change" | "change-said" => {
            a.composer.view.apps = apps();
            a.composer.view.go(Page::Apps);
            let about = a.composer.view.apps.iter().find(|app| app.name == "sunslip").map(crate::wish::About::app);
            if let Some(about) = about {
                a.wish_for(about, if name == "change" { "" } else { "The glider slower, please" });
            }
        }
        "dictate" => {
            a.composer.draft = "Make a tea timer".into();
            a.composer.dictation = Some(Dictation::under_way(0, "That rings twice and runs down in the top", now));
            a.level = 0.6;
        }
        "voice" => {
            a.home_session = true;
            a.muted = false;
            a.hearing = "Make the drops bigger, and put them on the left".into();
            a.level = 0.5;
        }
        "speak-plan" => {
            a.home_session = true;
            a.muted = false;
            a.lines = vec![(true, "bigger drops".into())];
            a.on_json(json!({"t": "transcript", "who": "agent", "final": true, "text": "Twice as large, on the left edge. Shall I build it?", "plan": {"id": 7, "title": "Bigger drops", "steps": ["Make each drop twice as large", "Bring them in from the left"], "minutes": 3}}));
            a.composer.view.speaks.replace(super::talk::Speaks::since(1));
        }
        "waits" => {
            a.mac_settings = Some((true, false));
            a.on_json(json!({"t": "builds", "sequence": 1, "builds": [{"id": 9, "title": "Tide Table", "stage": "ready", "waits": true, "steps": took(&[("Built it", 190)])}]}));
            a.composer.view.go(Page::Build(9));
        }
        "speak" => {
            a.home_session = true;
            a.muted = false;
            a.speaking = true;
            a.activity = Activity::Speaking;
            a.out_level = 0.5;
            // (half of it has been heard: as it is played its words come)
            a.composer.view.speaks.replace(super::talk::Speaks::since(0));
            a.said.piece(1, 1, "Twice as large, on the left edge. Shall I build it?", &[]);
            a.said.sound(1, 72_000);
            let begun = now.checked_sub(std::time::Duration::from_millis(1_800)).unwrap_or(now);
            if let Ok(mut line) = a.line.lock() {
                line.push(1, 0, 72_000, begun, begun + std::time::Duration::from_secs(3));
            }
            a.follow_voice(now);
        }
        "chats" => {
            a.on_json(json!({"t": "staged_offer", "offer_id": "tides", "kind": "app", "target_name": "tides", "title": "Tide Table"}));
            a.on_json(json!({"t": "builds", "sequence": 1, "builds": [{"id": 7, "title": "Bigger drops", "stage": "building", "steps": took(&[("Putting them on the left", 12)])}]}));
            let hours = |n: i64| violet::time::now_utc() - n * 3600;
            for (n, (title, line, at)) in [("Rounds", "In the store", 120), ("Why is my battery low?", "The maps were open", 26), ("A tea timer", "On your phone", 25), ("Darker at night", "On your phone", 1)].into_iter().enumerate() {
                a.chats.keep(&format!("{n:032x}"), title, hours(at), &[(true, title.to_string()), (false, line.to_string())]);
            }
            a.composer.view.go(Page::Chats);
        }
        "think" => {
            talk(a, "Bigger drops", &[(true, MOD)]);
            a.activity = Activity::Thinking;
            a.work.now("Looking at how the drops are drawn", now);
        }
        "plan" | "more" => {
            talk(a, "Bigger drops", &[(true, MOD)]);
            let steps = ["Make each drop twice as large", "Bring them in from the left", "Try it on a test phone"];
            let minutes = if name == "plan" { json!(3) } else { json!(null) };
            a.on_json(json!({"t": "transcript", "who": "agent", "final": true, "text": "I would do this:", "plan": {"id": 7, "title": "Bigger drops", "steps": steps, "minutes": minutes}}));
            if name == "more" {
                a.write("Not twice, only a little larger");
            }
        }
        "build" | "steps" | "add" | "work" | "work-add" => {
            talk(a, "Bigger drops", &[(true, brief)]);
            a.on_json(json!({"t": "builds", "sequence": 1, "builds": [{"id": 7, "title": "Bigger drops", "stage": "building", "steps": steps}]}));
            match name {
                "steps" => a.composer.view.float = Some(Float::Steps(Did::Build(7))),
                "add" => a.write("And a little slower, please"),
                "work" => a.composer.view.go(Page::Build(7)),
                "work-add" => {
                    a.composer.view.go(Page::Build(7));
                    a.write("And a little slower, please")
                }
                _ => {}
            }
        }
        // (chats in which the owner said nothing: only a notice of the Mac's, only what went wrong, only what is being built)
        "notices" => {
            a.say_line(false, "Voice couldn\u{2019}t start. Check Violet on your Mac.".into());
            a.say_line(false, "Voice couldn\u{2019}t start. Check Violet on your Mac.".into());
        }
        "error" => a.chat.error = "Your Mac could not read that".into(),
        "talked-work" => {
            a.activity = Activity::Building;
            a.making.now("Drawing the timer", now);
        }
        "stopped" => {
            talk(a, "Bigger drops", &[(true, MOD), (false, "Stopped. Nothing on your phone has changed.")]);
            a.stopped = true;
        }
        "need" | "done" => {
            a.mac_settings = Some((true, true));
            talk(a, "Bigger drops", &[(true, MOD), (true, "Build it")]);
            a.chat.plan = Some(crate::chat::Plan { id: 7, title: "Bigger drops".into(), text: String::new(), built: true });
            for (n, which) in ["after", "before"].into_iter().enumerate() {
                let rgb: Vec<u8> = (0..360 * 800usize).flat_map(|i| {
                    let (x, y) = (i % 360, i / 360);
                    // (a phone's page with drops at one edge: small ones at the right before, large ones at the left after)
                    let (cx, r) = if n == 0 { (30., 17.) } else { (345., 9.) };
                    let drop = (0..5).any(|d| (x as f32 - cx).hypot(y as f32 - 450. - 46. * d as f32) < r);
                    if drop { [0, 0, 0] } else if y > 90 && (y / 74) % 2 == 0 && (24..336).contains(&x) { [240, 240, 240] } else { [255, 255, 255] }
                }).collect();
                let _ = std::fs::write(format!("{}build-7-{which}", a.shop.files.picture), crate::control::png(360, 800, &rgb));
            }
            let done = took(&[("Read how it is drawn", 100), ("Made the drops larger", 90)]);
            a.on_json(json!({"t": "builds", "sequence": 1, "builds": [{"id": 7, "title": "Bigger drops", "stage": "ready", "waits": true, "steps": done, "pictures": {"after": "build-7-after", "before": "build-7-before"}}]}));
            if name == "done" {
                a.composer.view.go(Page::Look(7));
                let mut pour = show::Pour::new();
                (pour.began, pour.way) = (Some(now), motion::Slide::at(1.));
                a.composer.view.pour.set(pour);
                a.composer.view.poured.set(true);
            }
        }
        "photo" => {
            a.composer.view.page = Page::Photo;
            // (a green leaf on a table, as a lens would have it)
            let (w, h) = (300usize, 400usize);
            let px = (0..w * h).map(|i| {
                let (x, y) = ((i % w) as f32 / w as f32 - 0.5, (i / w) as f32 / h as f32 - 0.45);
                let leaf = (x / 0.2).powi(2) + (y / 0.24).powi(2) < 1. - 0.5 * (y * 4.).abs() + 0.2 * (x * 9.).cos();
                let light = 1. - 0.5 * (x * x + y * y);
                let c = if leaf { if x.abs() < 0.006 { [150., 190., 130.] } else { [62., 126., 70.] } } else { [150., 116., 84.] };
                c.iter().fold(0xffu32, |all, v| all << 8 | (v * light) as u32)
            }).collect();
            a.photo_view = Some((w, h, px));
        }
        "asked" => {
            a.write("What is this plant?");
            a.composer.view.picture = Some(crate::look::Held { path: String::new(), thumb: (0..112 * 112).map(|i| if ((i % 112) as f32 - 56.).hypot((i / 112) as f32 - 56.) < 34. { 0xff3a_7d44 } else { 0xffd9_e4c8 }).collect(), what: "a photo" });
        }
        "broke" | "ready" => {
            talk(a, "Bigger drops", &[(true, brief)]);
            let row = |stage: &str| json!({"id": 7, "title": "Bigger drops", "stage": stage, "steps": steps, "app": "drops", "detail": if stage == "failed" { "On the left the larger drops cover the Back swipe." } else { "" }});
            a.on_json(json!({"t": "builds", "sequence": 1, "builds": [row("building")]}));
            a.on_json(json!({"t": "builds", "sequence": 2, "builds": [row(if name == "broke" { "failed" } else { "installed" })]}));
            a.composer.view.apps = vec![crate::wish::App { name: "drops".into(), title: "Bigger drops".into(), sign: "drops".into(), whose: crate::wish::Whose::Mine, at: 0 }];
        }
        "talk" => talk(a, "Battery", &[(true, "Why is my battery low?"), (false, "Maps was open for two hours with the screen on. That took 38 of the 60 per cent you used today.\n\nI can make Maps dim the screen while it leads you.")]),
        "chat-build" => {
            talk(a, "Bigger drops", &[(true, brief), (true, "And a little slower, please"), (false, "It goes into this build.")]);
            a.on_json(json!({"t": "builds", "sequence": 1, "builds": [{"id": 7, "title": "Bigger drops", "stage": "building", "steps": steps}]}));
        }
        "asleep" => {
            a.session = None;
            a.direct_up = None;
            talk(a, "Bigger drops", &[(true, "Make them a bit slower")]);
            let _ = a.chat.enqueue("Make them a bit slower".into());
        }
        _ => return false,
    }
    a.dirty = true;
    true
}
