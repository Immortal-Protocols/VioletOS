use super::super::rooms::tests::{bare, busy, full, studio};
use super::*;
use violet::faceplate::look;

/// What a search finds, by its names, the best first.
fn names(asked: &str, st: &Status) -> Vec<String> {
    let mut all: Vec<String> = found(asked, st)
        .into_iter()
        .map(|p| match p {
            Piece::Row(r) => r.name,
            Piece::Slider(s) => s.name.into(),
            _ => panic!("{asked}: a search finds things"),
        })
        .collect();
    all.reverse();
    all
}
fn first_page(st: &Status) -> Vec<String> {
    groups(st).into_iter().flat_map(|g| g.1).map(|r| r.name).collect()
}
/// The words of a page, top to bottom: its groups in brackets, and what stands in each.
fn words(list: &[P]) -> Vec<String> {
    list.iter()
        .filter_map(|p| {
            Some(match p {
                Piece::Label { text, .. } => format!("[{text}]"),
                Piece::Row(r) if r.value.is_empty() => r.name.clone(),
                Piece::Row(r) => format!("{}: {}", r.name, r.value),
                Piece::Slider(s) => s.name.into(),
                Piece::Figure { value, line, .. } | Piece::Say { name: value, line } => format!("{value}, {line}"),
                Piece::Used { used, of, free } => format!("{used} {of}, {free}"),
                Piece::Key { word, .. } => format!("({word})"),
                Piece::Keys(keys) => format!("({}) ({})", keys[0].0, keys[1].0),
                Piece::Note(text) | Piece::Fault(text) => text.clone(),
                _ => return None,
            })
        })
        .collect()
}

/// The first page has five groups and twelve rows, and over them what matters now: two things at the most, the most urgent first, each with what settles it.
#[test]
fn what_matters_now_stands_first_and_goes_when_it_is_settled() {
    let _held = look::hold_worn();
    studio(false);
    let st = full();
    assert_eq!(first_page(&st), ["Wi-Fi", "Bluetooth", "Mobile data", "Display", "Sound", "Home screen", "Violet", "Lock", "Apps", "Battery", "Storage", "System"]);
    let told = |st: &Status| now(st).into_iter().map(|r| (r.name, r.act.expect("it is settled from there"))).collect::<Vec<_>>();
    assert_eq!(told(&st), [], "nothing is the matter");
    let new = Status { newest: Some(21), ..full() };
    assert_eq!(told(&new), [("Violet 21 is ready".into(), Act::Install)]);
    assert_eq!(told(&Status { update: "dl|21|40".into(), ..new.clone() }), [("A new Violet comes".into(), Act::System(Section::Updates))]);
    assert_eq!(told(&Status { update_ready: true, ..new.clone() }), [("A new Violet is in place".into(), Act::AskRestart)]);
    // (not that it has no passcode: that is somebody's choice, and Lock says it)
    let all = Status { frozen: vec!["rounds".into()], offline: true, wifi_off: true, passcode: false, ..new };
    assert_eq!(told(&all), [("Rounds was stopped".into(), Act::Goto(Page::Apps, "Rounds".into())), ("Not online".into(), Act::Online)]);
    assert_eq!(told(&Status { offline: true, wifi_off: false, ..full() }), [("Not online".into(), Act::System(Section::Wifi))]);
    let room = |free: u64| Status { room: Some(pages::Room { apps: 0, apps_free: 0, files: 64_000_000_000, files_free: free, system: 0 }), ..full() };
    assert_eq!((told(&room(2_100_000_000)).len(), told(&room(1_200_000_000))[0].0.as_str()), (0, "Only 1.2 GB left"));
    assert_eq!(page(Page::Root, &full(), &Seen::default()).len(), 17, "five names and twelve rows");
    look::wear(look::Settings::default());
}

/// Every row there is, on every page, is found by the name it has.
#[test]
fn everything_is_found_by_its_name() {
    let _held = look::hold_worn();
    studio(false);
    let st = full();
    for name in first_page(&st) {
        assert_eq!(names(&name, &st).first(), Some(&name));
    }
    for p in PAGES.into_iter().filter(|p| here(*p, &st) && *p != Page::Dev) {
        for piece in page(p, &st, &Seen::default()) {
            let name = match piece {
                // (who answers is one thing, whoever that can be; and what is so now is none)
                Piece::Row(r) if matches!(r.end, End::Check(_)) || r.key == "carrier" => continue,
                // (which of the files and of the applications it is that takes room is found under its own name)
                Piece::Row(_) if p == Page::Storage => continue,
                Piece::Row(r) if matches!(r.act, Some(Act::About(Page::May, _))) => continue,
                Piece::Row(r) if r.act.is_some() => r.name,
                Piece::Slider(s) => s.name.to_string(),
                Piece::Choice { key, .. } | Piece::Tiles { key, .. } if called(key).is_some() => called(key).unwrap().to_string(),
                _ => continue,
            };
            assert!(names(&name, &st).contains(&name), "{p:?}: {name} is not among {:?}", names(&name, &st));
        }
    }
    look::wear(look::Settings::default());
}

/// Who learned a name of the Settings before this one finds the thing by it (left: as it was called).
#[test]
fn everything_is_found_by_the_words_it_had_before() {
    let _held = look::hold_worn();
    studio(false);
    let st = Status { frozen: vec!["Rounds".into()], vpn: "routing".into(), meter_allowed: Some(true), ..full() };
    let mut lost = Vec::new();
    for (was, is) in [
        ("connections", "Mobile data"), ("cellular", "Mobile data"), ("wireguard", "VPN"), ("phone link", "Your iPhone\u{2019}s internet"), ("phone link", WATCHES),
        ("phone internet", "Your iPhone\u{2019}s internet"), ("pairing code", "Your iPhone\u{2019}s internet"), ("applications", "Apps"),
        ("dark appearance", "Dark"), ("theme", "Dark"), ("touch signals", "Vibration"), ("sound and touch", "Sound"),
        ("gap between tiles everywhere", "Spacing in apps"), ("layout", "Tiles or a list"), ("search bar", "Search field"),
        ("privacy", MAY_USE), ("app permissions", MAY_USE), ("position", MAY_USE), ("violet shield", WATCHES), ("strict", BREAKS), ("agent", "Violet"),
        ("screen access", "See the screen"), ("summon", "Use the side button"), ("power key", "Use the side button"), ("agent's button", "Violet\u{2019}s key"), ("model", "Model"), ("who answers", "Model"), ("how long she thinks", THINKING),
        ("update", "Software update"), ("power", "Power off"), ("reboot", "Restart"), ("device", "System"), ("about", "System"), ("version", "Software update"),
        ("round trip", "Test the connection"), ("meter", "Stop at 100 MB a day"), ("carrier", "Mobile data"), ("ip version", "IP version"), ("access point", "Access point"),
        ("usb access", "A computer may use this phone"), ("time zone", "Date and time"), ("turn off", "Passcode"), ("fingerprint", "Fingers"), ("kernel", "For developers"), ("temperature", "For developers"),
        ("bluetooth", "Bluetooth"), ("hotspot", "Hotspot"), ("flight mode", "Flight mode"), ("missing", "Apps on Home"),
    ] {
        let finds = names(was, &st);
        if !finds.iter().any(|n| n == is) {
            lost.push((was, is, finds));
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
    look::wear(look::Settings::default());
}

/// The control itself stands among what was found, where it is one: it can be used there.
#[test]
fn a_search_brings_the_control_itself() {
    let _held = look::hold_worn();
    studio(false);
    let st = full();
    let best = |asked: &str| found(asked, &st).pop().unwrap_or_else(|| panic!("{asked}: nothing"));
    let row = |asked: &str| if let Piece::Row(r) = best(asked) { r } else { panic!("{asked}: a row") };
    assert!(matches!(best("bright"), Piece::Slider(s) if s.key == "brightness"));
    assert!(matches!(best("vol"), Piece::Slider(s) if s.key == "volume"));
    let dark = row("dark");
    assert_eq!((dark.end, dark.act, dark.line.as_str()), (End::Switch(false), Some(Act::Set("appearance", "dark".into())), "Display"));
    let taps = row("vibr");
    assert!(matches!((taps.end, taps.act), (End::Switch(true), Some(Act::Switch { key: "haptics", .. }))));
    let night = row("night light");
    assert_eq!((night.end, night.act, night.line.as_str()), (End::Switch(false), Some(Act::Night(true)), "From 16:03 to 8:12"));
    // the same on the pages that hold a device of their own
    let code = row("passcode");
    assert_eq!((code.end, code.act), (End::Switch(true), Some(Act::Passcode("off"))));
    assert_eq!(row("your iphone").act, Some(Act::GotoIn(Section::Wifi, "Your iPhone\u{2019}s internet".into())));
    // a choice goes by what it is about
    let layout = row("tiles or");
    assert_eq!((layout.act, layout.line.as_str()), (Some(Act::Goto(Page::Home, "home".into())), "Home screen"));
    // never more than stand over the keyboard, and nothing for nothing
    assert!(found("a", &st).len() <= MOST && found("  ", &st).is_empty() && found("zebra", &st).is_empty());
    look::wear(look::Settings::default());
}

/// A row stands only where the phone has the thing.
#[test]
fn a_phone_shows_what_it_has() {
    let _held = look::hold_worn();
    studio(false);
    let (all, few) = (first_page(&full()), first_page(&bare()));
    let missing: Vec<&str> = all.iter().filter(|n| !few.contains(n)).map(String::as_str).collect();
    assert_eq!(missing, ["Mobile data", "Storage"]);
    for name in missing.into_iter().chain(["Fingers", "VPN", "Your iPhone\u{2019}s internet", "A computer may use this phone", WATCHES, "Violet Shield", "Unpair this Mac", MAY_USE]) {
        assert!(names(name, &full()).iter().any(|n| n == name), "{name} is found where it is");
        assert!(!names(name, &bare()).iter().any(|n| n == name), "{name} is not found where it is not");
    }
    // The phone's driver decides whether the panel opens, even without Bitchat.
    let bluetooth = |st: &Status| groups(st).into_iter().flat_map(|g| g.1).find(|r| r.name == "Bluetooth").unwrap();
    assert_eq!(bluetooth(&bare()).act, Some(Act::System(Section::Bluetooth)));
    let row = bluetooth(&Status { bt_missing: true, ..full() });
    assert_eq!((row.line.as_str(), row.act), ("Not built yet", Some(Act::Open(Page::NoBluetooth))));
    look::wear(look::Settings::default());
}

/// The rules for words: no dot between two things, no old name, a sentence ends with its stop and a name with none, and every group has something in it.
#[test]
fn the_words_are_plain() {
    let _held = look::hold_worn();
    for dark in [false, true] {
        studio(dark);
        for st in [full(), bare(), busy()] {
            for (p, about) in PAGES.into_iter().chain([Page::Root, Page::NoBluetooth, Page::Hotspot, Page::Flight, Page::Shield, Page::Sizes]).map(|p| (p, "")).chain([(Page::App, "rounds"), (Page::App, "maps"), (Page::App, "gone"), (Page::May, "location")]) {
                let list = page(p, &st, &Seen { about: about.into(), ..Seen::default() });
                let blacks = list.iter().filter(|q| matches!(q, Piece::Key { fill: Fill::Full, .. })).count();
                assert!(blacks <= 1, "{p:?}: one black key at the most");
                for (n, piece) in list.iter().enumerate() {
                    if let Piece::Label { text, .. } = piece {
                        assert!(!matches!(list.get(n + 1), None | Some(Piece::Label { .. })), "{p:?}: nothing stands under {text}");
                    }
                    if let Piece::Note(text) | Piece::Fault(text) = piece {
                        assert!(text.ends_with('.'), "{p:?}: {text}");
                    }
                    if let Piece::Row(r) = piece {
                        assert!(!r.name.ends_with('.') && !r.line.ends_with('.'), "{p:?}: {} / {}", r.name, r.line);
                    }
                }
                for w in words(&list) {
                    for not in ["\u{b7}", "\u{2014}", "Violet OS", "VioletOS", "Trying", "!", "application"] {
                        assert!(!w.contains(not), "{p:?}: {w}");
                    }
                }
            }
        }
    }
    look::wear(look::Settings::default());
}

/// The slider of the spacing has a step for every value the phone keeps, and says that value.
#[test]
fn a_spacing_keeps_what_its_slider_says() {
    let _held = look::hold_worn();
    studio(false);
    let st = full();
    let slide = slide("seam", &st);
    for n in 0..=slide.steps {
        let level = n as f32 / slide.steps as f32;
        let kept = spacing_at("seam", level);
        assert!(super::super::options("seam").contains(&kept));
        assert_eq!(slide.written(level), kept);
        look::set("seam", kept);
        assert!((super::slide("seam", &st).level - level).abs() < 0.001, "at {kept}");
    }
    look::wear(look::Settings::default());
}

/// Figures are what the system said, or nothing.
#[test]
fn storage_and_battery_say_what_is_known() {
    let _held = look::hold_worn();
    studio(false);
    // as runtime/open/device.rs `storage` answers
    let of = |text: &str| Status { room: pages::Room::parse(text), ..full() };
    let see = |st: &Status| words(&page(Page::Storage, st, &Seen::default()));
    let st = of("apps=10000003072 apps_free=9980000000 files=45495857152 files_free=43000000000 system=201326592\n");
    assert_eq!(see(&st)[..4], ["2.7 GB used of 56 GB, 53 GB free", "Files: 2.5 GB", "Apps: 20 MB", "System: 201 MB"]);
    // (the owner's phone on 26 December: what is used is less than a gigabyte)
    let st = of("apps=10000003072 apps_free=9916000000 files=45495857152 files_free=45494357152 system=201326592\n");
    assert_eq!(see(&st)[0], "287 MB used of 56 GB, 55 GB free");
    // behind the applications, which of them take how much, the largest first: those that can go, and those that came with the phone
    let sizes = words(&page(Page::Sizes, &full(), &Seen::default()));
    assert_eq!(sizes[..5], ["[Yours]", "Rounds: 1.2 MB", "Tide Table: 422 KB", "[Came with the phone]", "Music: 1.6 MB"]);
    for nothing in ["", "error unavailable\n", "error not allowed (needs system)\n", "apps=1 files=2\n"] {
        assert_eq!(pages::Room::parse(nothing), None, "{nothing}");
    }
    // the time left follows from how the last percents went (runtime/open/powerctl.rs `Drain`), or is not said
    let tells = |st: &Status| words(&page(Page::Battery, st, &Seen::default()))[0].clone();
    let left = |power: &str| tells(&Status { drain: pages::parse_drain(&violet::fields(power)), ..full() });
    assert_eq!(left("battery=62 drain=10 drain_s=7200"), "About 12 hours left, Until about 6:30");
    for nothing in ["battery=62", "battery=62 drain=0 drain_s=0", "battery=62 drain=1 drain_s=3600", "battery=62 drain=2 drain_s=300"] {
        assert_eq!(left(nothing), "On battery, How long it lasts is known in a while", "{nothing}");
    }
    assert_eq!(tells(&Status { charge: "too-hot".into(), ..full() }), "Too warm to charge, It goes on when it has cooled down");
    assert_eq!(tells(&bare()), "The battery does not answer, ");
    look::wear(look::Settings::default());
}

/// A thing that is asked for is a switch on both sides of it: on the page of what it is, and on that of the application; what will be asked for says so.
#[test]
fn who_may_do_what_is_said_from_both_sides() {
    let _held = look::hold_worn();
    studio(false);
    let st = full();
    let on = |p: Page, about: &str| page(p, &st, &Seen { about: about.into(), ..Seen::default() });
    let list = words(&on(Page::Apps, ""));
    let from = list.iter().position(|w| *w == format!("[{MAY_USE}]")).unwrap();
    assert_eq!(list[from + 1..from + 5], ["Location: 2 apps", "Microphone: 2 apps", "Camera: 1 app", "Internet: 4 apps"]);
    let switches = |list: Vec<P>| -> Vec<(String, bool, Act)> {
        list.into_iter().filter_map(|p| if let Piece::Row(Row { name, line, end: End::Switch(on), act: Some(act), .. }) = p { Some((format!("{name} {line}").trim().to_string(), on, act)) } else { None }).collect()
    };
    let grant = |app: &str, cap, on| Act::Grant(app.into(), cap, on);
    assert_eq!(switches(on(Page::May, "location")), [("Compass".into(), true, grant("compass", "location", false)), ("Maps".into(), true, grant("maps", "location", false)), ("Rounds Asks first".into(), true, grant("rounds", "location", false))]);
    assert_eq!(switches(on(Page::App, "rounds")), [("On Home".into(), true, Act::OnHome("rounds".into(), false)), ("Know where you are Asks first".into(), true, grant("rounds", "location", false)), ("Go online".into(), true, grant("rounds", "net", false))]);
    // its page is called by its name, and says the rest of it: one that came with the phone cannot be deleted
    assert_eq!([heading(Page::App, &st, &Seen { about: "rounds".into(), ..Seen::default() }), heading(Page::May, &st, &Seen { about: "mic".into(), ..Seen::default() })], ["Rounds", "Microphone"]);
    assert_eq!(words(&on(Page::App, "rounds")), ["On Home", "Open", "[It may]", "Know where you are", "Go online", "Size: 1.2 MB", "Delete this app"]);
    assert_eq!(words(&on(Page::App, "calculator")), ["On Home", "Open", "Size: 687 KB"]);
    look::wear(look::Settings::default());
}

/// No page has a box with a large name, a sign and keys in it: it is rows, one line each where one line says it, and what there is to do about one thing is on its page.
#[test]
fn a_page_is_rows() {
    let _held = look::hold_worn();
    studio(false);
    let st = full();
    let on = |p: Page| words(&page(p, &st, &Seen::default()));
    assert_eq!(on(Page::Agent), ["Your Mac: Paired", "[Brain]", "Model: GPT-6.2 Sol", "[Talk to Violet]", "Use the side button", "Swipe in from the right edge", "[Permissions]", "See the screen", "Use the microphone", "Use the camera", "[Apps and replies]", "Install apps when ready", "Speak replies to Mac messages"]);
    assert_eq!((heading(Page::Mac, &st, &Seen::default()).as_str(), on(Page::Mac)), ("Your Mac", vec!["Unpair this Mac".to_string()]));
    assert_eq!(on(Page::Model), ["Violet", "GPT-6.2 Sol", "GPT-6.1 Terra", "Thinking"]);
    assert_eq!(on(Page::Cellular), ["Mobile data", "[Connected]", "Violet Mobile", "Test the connection", CALLS]);
    assert_eq!(on(Page::Display), ["Brightness", "Night light", "Reduce motion", "[Text size]"]);
    assert_eq!(on(Page::Night), ["Night light", "Pause", "Warmth", "[When]", "Adaptive", super::super::ADAPTIVE_NOTE]);
    assert_eq!(on(Page::Time), ["18:02, Thursday 24 December", "24-hour time", "City: San Francisco"]);
    // (off, a carrier is nothing one is connected with)
    let off = Status { cell_enabled: false, ..full() };
    assert_eq!(words(&page(Page::Cellular, &off, &Seen::default())), ["Mobile data", CALLS]);
    for (sim, says) in [("absent", "SIM card: None"), ("puk", "SIM card: Blocked"), ("error", "SIM card: Cannot be read"), ("pin", "SIM card: Locked")] {
        assert_eq!(words(&page(Page::Cellular, &Status { cell_sim: sim.into(), ..full() }, &Seen::default()))[0], says);
    }
    // two lines only where the second says something one needs to know
    for st in [full(), bare(), busy()] {
        for p in PAGES {
            for r in page(p, &st, &Seen::default()).into_iter().filter_map(|q| if let Piece::Row(r) = q { Some(r) } else { None }).filter(|r| !r.line.is_empty()) {
                assert!(r.key == "night" || r.name == WATCHES, "{p:?}: {} / {}", r.name, r.line);
            }
        }
    }
    look::wear(look::Settings::default());
}

/// The night light says what it does next, and reads what is set as the runtime does.
#[test]
fn the_night_light_as_it_is_set() {
    let of = |light: &str, when: &str, hours: &str, all_day: bool| pages::Night::of("on=1 warm=45 sunset=963 sunrise=492 engine=1", light, when, hours, Some(842), all_day);
    let says = |n: pages::Night| n.says();
    assert_eq!([says(of("1", "-", "", true)), says(of("0", "empty", "", true))], ["On", "By hand"]);
    assert_eq!([says(of("0", "sun", "", true)), says(of("1", "sun", "", true)), says(of("1", "sun", "", false))], ["From 16:03 to 8:12", "On until 8:12", "On until 8:12 am"]);
    assert_eq!(says(of("0", "22:30-06:45", "", true)), "From 22:30 to 6:45");
    // the hours somebody set are kept while it goes by the sun, and until then they are the usual ones
    assert_eq!((of("0", "sun", "21:15-06:00", true).hours, of("0", "sun", "-", true).hours), ((1275, 360), (1320, 420)));
    assert_eq!(pages::Night::setting((1275, 360)), "21:15-06:00");
    // a phone nobody has told the time does not say when the sun sets
    let lost = pages::Night::of("on=0 warm=50 engine=0", "0", "sun", "", None, true);
    assert_eq!((says(lost.clone()), lost.sun, lost.stretch()), ("When the sun sets".into(), None, Some((1320, 420))));
}

#[path = "../../../../tests/live_appearance.rs"]
mod live_appearance;

/// The page the text's size is chosen on wears it at once, in both forms, and is as it was when it is chosen back.
#[test]
fn live_appearance_settings_look() {
    let _held = look::hold_worn();
    let (st, fonts) = (full(), violet::Fonts::faceplate());
    let mut classic = crate::faceplate::Menu::new();
    look::wear(look::settings_from(&[("form", "faceplate")]));
    classic.open("look");
    let mut there = crate::faceplate::Menu::new();
    studio(false);
    there.open("display");
    live_appearance::verify("settings", |cv| {
        let menu = if violet::faceplate::studio::on() { &mut there } else { &mut classic };
        menu.draw(cv, &st, &fonts);
    });
}

/// (The owner, 28 December: "the language selector, and have an option for selecting languages".) The keyboard has a page of its own: those that are on this phone, the way to more of them, its languages, and what it has learned. The languages are
/// switched on and off one by one; the last one stays; and which of them have words is said once, not in every row. The two signs under the keys lead right here (violet::keyboard `choose`).
#[test]
fn the_keyboard_and_its_languages_have_their_pages() {
    let _held = look::hold_worn();
    studio(false);
    let st = full();
    assert_eq!((by_name("keyboard"), by_name("languages")), (Some((Page::Keyboard, "")), Some((Page::Languages, ""))));
    let has = words(&page(Page::Keyboard, &st, &Seen::default()));
    assert_eq!(has[..2], ["Plain keys", "Round keys"]);
    assert_eq!(has[has.len() - 3..], ["Liquid words", "Languages: English and Deutsch", "Forget learned words"]);
    assert!(words(&page(Page::About, &st, &Seen::default())).contains(&"Keyboard: English and Deutsch".to_string()));
    let rows = |st: &Status| page(Page::Languages, st, &Seen::default()).into_iter().filter_map(|p| if let Piece::Row(r) = p { Some(r) } else { None }).map(|r| (r.name.clone(), r.end == End::Switch(true), r.off)).collect::<Vec<_>>();
    let all = rows(&st);
    assert_eq!((all.len(), &all[0], &all[1], &all[2]), (tongue::ALL.len() - 1, &("English".into(), true, false), &("Deutsch".into(), true, false), &("Français".into(), false, false)));
    // only one is left: it cannot be switched off
    let one = Status { tongues: vec!["de"], ..full() };
    assert_eq!(rows(&one).into_iter().filter(|r| r.1 || r.2).collect::<Vec<_>>(), [("Deutsch".to_string(), true, true)]);
    // and a search finds them, by what they are called in English too
    for (asked, first) in [("keyboard", "Keyboard"), ("languages", "Languages"), ("german", "Deutsch"), ("french", "Français"), ("qwertz", "Deutsch")] {
        assert!(names(asked, &st).iter().any(|n| n == first), "{asked}: {:?}", names(asked, &st));
    }
    look::wear(look::Settings::default());
}

#[test]
fn phone_account_and_mac_pairing_are_independent() {
    let _held = look::hold_worn();
    studio(false);
    for phone in [false, true] {
        for mac in [false, true] {
            for local in [false, true] {
                let st = Status { phone_available: true, phone_signed_in: phone,
                    phone_selected: local, agent_paired: mac, mac_name: "Mac Studio".into(), ..full() };
                let screen = agent(&st);
                assert!(screen.iter().any(|piece| matches!(piece, Piece::Choice { key: "agentVoice", words, chosen: 0, acts }
                    if words == &["Bryony", "Zoey", "Spencer", "Easton"] && acts.len() == 4)));
                let lines = words(&screen);
                let has = |s: &str| lines.iter().any(|line| line == s);
                assert_eq!(has("ChatGPT: Signed in"), phone);
                assert_eq!(has("(Sign in with ChatGPT)"), !phone);
                assert_eq!(has("Mac Studio: Paired"), mac);
                assert_eq!(has("(Pair a Mac)"), !mac);
                assert_eq!(has("[Brain]"), mac || phone);
                assert!(has("See the screen"));
                let route = screen.iter().find_map(|p| match p {
                    Piece::Choice { key: "violetRoute", chosen, acts, .. } => {
                        assert_eq!(acts, &[Act::AgentAt("phone"), Act::AgentAt("mac")]);
                        Some(*chosen)
                    }
                    _ => None,
                });
                assert_eq!(route, (phone && mac).then_some(usize::from(!local)));
                let manage = words(&page(Page::Mac, &st, &Seen::default()));
                assert_eq!(manage, [if mac { "Unpair this Mac" } else { "Pair a Mac" }]);
            }
        }
    }
    look::wear(look::Settings::default());
}
