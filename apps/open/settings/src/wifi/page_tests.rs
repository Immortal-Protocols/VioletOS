use super::*;
use violet::faceplate as fp;
use crate::faceplate::rooms::tests::{shot, studio};
use violet::faceplate::look;

fn at(id: u32, name: &str, rssi: i8, security: Security) -> Network {
    Network { id, channel: 6, rssi: Some(rssi), security, ssid: name.as_bytes().to_vec() }
}
/// A phone that has joined VIOLET LAB and sees three others, as the canvas draws it.
fn lab() -> App {
    let state = wifi::State {
        connected: 7, ssid: b"VIOLET LAB".to_vec(), channel: 149, rssi: Some(-52), ip: "192.168.1.24".into(), router: "192.168.1.1".into(), dns: "192.168.1.1".into(),
        mac: "02:1a:2b:3c:4d:5e".into(), ap: "f0:9f:c2:01:02:03".into(), keys: 2, generation: 4, streams: 1, width: 20, ..Default::default()
    };
    let nets = vec![at(7, "VIOLET LAB", -52, Security::Wpa2), at(8, "VIOLET HOME", -58, Security::Wpa2), at(9, "GUEST WIFI", -66, Security::Open), at(10, "STUDIO 4", -72, Security::Wpa3)];
    let mut app = App { nets, state, off: false, ..App::new() };
    app.saved.0.push((b"VIOLET LAB".to_vec(), Secret::Psk([1; 32])));
    app
}
fn drawn(app: &App) -> Canvas {
    let mut c = Canvas::new(violet::W, violet::H);
    app.draw(&mut c, &Fonts::faceplate());
    c
}
/// Where the middle of the part is that a touch does `want` with.
fn spot(app: &App, want: impl Fn(&Act) -> bool) -> (i32, i32) {
    let (sheet, off) = (app.sheet(false), app.pages.off());
    let (n, i) = (0..sheet.put.len()).flat_map(|n| (0..8).map(move |i| (n, i))).find(|&(n, i)| sheet.act(n, i).is_some_and(&want)).expect("such a part");
    let q = &sheet.put[n];
    let [x, y, w, h] = q.piece.spots(q.h)[i].at;
    (((x + (w / 2.0).min(110.0)) * fp::SCALE) as i32, ((q.y + y + h / 2.0 - off) * fp::SCALE) as i32)
}
/// Until nothing moves any more.
fn rest(app: &mut App) -> Canvas {
    let mut c = drawn(app);
    for _ in 0..90 {
        std::thread::sleep(Duration::from_millis(10));
        app.tick_studio();
        app.draw(&mut c, &Fonts::faceplate());
        if !app.moving() {
            break;
        }
    }
    c
}
/// The words of the page, top to bottom.
fn words(app: &App) -> Vec<String> {
    app.sheet(false)
        .put
        .iter()
        .filter_map(|q| {
            Some(match &q.piece {
                Piece::Label { text, going, .. } => format!("[{text}{}]", if *going { ", going" } else { "" }),
                Piece::Row(r) => {
                    let end = match r.end {
                        End::Switch(on) => format!(" ({})", if on { "on" } else { "off" }),
                        End::Going => " ...".into(),
                        End::Pill(word) => format!(" ({word})"),
                        _ => String::new(),
                    };
                    let says = if r.value.is_empty() && r.line.is_empty() { String::new() } else { format!(": {}{}", r.value, r.line) };
                    format!("{}{says}{end}{}", r.name, if r.leads { " >" } else { "" })
                }
                Piece::Code { code, line, .. } => format!("{code}: {line}"),
                Piece::Note(text) | Piece::Fault(text) => text.clone(),
                _ => return None,
            })
        })
        .collect()
}
fn tap(app: &mut App, (x, y): (i32, i32)) {
    app.touch(TOUCH_DOWN, x, y, 0);
    app.touch(TOUCH_UP, x, y, 0);
    std::thread::sleep(fp::scroll::FLASH + Duration::from_millis(5));
    app.tick_studio();
}

fn touch(app: &mut App, want: impl Fn(&Act) -> bool) {
    let at = spot(app, want);
    tap(app, at);
}

/// Its switch, the network one is in, the others, the other ways: rows, and nothing else. What there is to know and to do about the one the phone is in is on its own page: every value can be
/// taken along, the connection is tested there, and it is forgotten only when one says so twice.
#[test]
fn the_network_one_is_in_has_a_page_of_its_own() {
    let _held = look::hold_worn();
    violet::clip::own("");
    for dark in [false, true] {
        studio(dark);
        let name = |n: &str| format!("{n}{}", if dark { "-dark" } else { "" });
        let mut app = lab();
        app.sees = Sees { relay: "off".into(), vpn: "off".into(), code: "3FA94C0B17DEHJKMNPQR".into(), ..Sees::default() };
        app.saved.0.push((b"VIOLET HOME".to_vec(), Secret::Psk([1; 32])));
        shot(&drawn(&app), &name("wifi-full"));
        assert_eq!(words(&app), ["Wi-Fi (on)", "[Connected]", "VIOLET LAB >", "[Networks]", "VIOLET HOME: Saved", "GUEST WIFI", "STUDIO 4", "[Other ways to be online]", "Your iPhone\u{2019}s internet: Off >", "VPN: Off >"]);
        touch(&mut app, |a| matches!(a, Act::Choose(n) if n.name() == "VIOLET LAB"));
        assert!(app.pages.over() && app.pages.take_slide() == Some(true));
        shot(&rest(&mut app), &name("wifi-network"));
        let facts = ["Signal: Strong", "IP address: 192.168.1.24", "Router: 192.168.1.1", "DNS: 192.168.1.1", "Wi-Fi address: 02:1A:2B:3C:4D:5E"];
        let all = |test: &str| facts.into_iter().chain([test, "Forget this network"]).map(String::from).collect::<Vec<_>>();
        assert_eq!((app.sheet(false).name.as_str(), words(&app)), ("VIOLET LAB", all("Test the connection")));
        touch(&mut app, |a| matches!(a, Act::Copy(v) if v.starts_with("02")));
        assert_eq!(violet::clip::paste().as_deref(), Some("02:1A:2B:3C:4D:5E"));
        rest(&mut app);
        // the test is the menu's; what it finds is said at the end of its row
        app.sees.net = nettest::Outcome { started: true, down: Some(900), ..Default::default() };
        assert_eq!(words(&app), all("Test the connection"), "what was found elsewhere is not said of this one");
        touch(&mut app, |a| matches!(a, Act::Test));
        assert_eq!(app.wants.take(), Some(Action::NetTest));
        app.sees.net = nettest::Outcome { running: true, started: true, ..Default::default() };
        assert_eq!(words(&app), all("Test the connection ..."));
        app.sees.net = nettest::Outcome { started: true, down: Some(482), trip: nettest::Step::Took(22), ..Default::default() };
        assert_eq!(words(&app), all("Test the connection: 48 Mbps, 22 ms"));
        shot(&rest(&mut app), &name("wifi-tested"));
        // forgetting asks first; Cancel forgets nothing
        touch(&mut app, |a| matches!(a, Act::AskForget(_)));
        assert!(app.pages.asks() && !app.at_top());
        for _ in 0..90 {
            let _ = drawn(&app);
            std::thread::sleep(Duration::from_millis(5));
        }
        shot(&drawn(&app), &name("wifi-forget"));
        tap(&mut app, (192, 1504));
        assert!(app.saved.contains(b"VIOLET LAB"));
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(12));
            let _ = drawn(&app);
            app.tick_studio();
        }
        assert!(!app.pages.asks() && matches!(app.page, Page::Details { .. }));
        touch(&mut app, |a| matches!(a, Act::AskForget(_)));
        app.follow(Did::Yes);
        assert!(!app.saved.contains(b"VIOLET LAB") && matches!(app.page, Page::List), "and its page goes with it");
    }
    look::wear(look::Settings::default());
}

/// One that is touched goes up to the head of the page at once, with a ring while it is joined, and the one the phone was in stands among the others; joined, it has its page.
#[test]
fn a_network_that_is_joined_goes_up_to_its_place() {
    let _held = look::hold_worn();
    studio(false);
    let mut app = lab();
    app.saved.0.push((b"VIOLET HOME".to_vec(), Secret::Psk([1; 32])));
    let home = app.nets[1].clone();
    let tag = |app: &App, name: &str| app.sheet(false).put.iter().find(|q| matches!(&q.piece, Piece::Row(r) if r.name == name)).expect("it stands there").tag;
    let was = [tag(&app, "VIOLET HOME"), tag(&app, "VIOLET LAB")];
    // (there is no radio here to answer)
    app.joining = Some(Joining { net: home.clone(), key: Secret::Psk([1; 32]), typed: None, form: None });
    assert_eq!(words(&app), ["Wi-Fi (on)", "[Connecting]", "VIOLET HOME ...", "[Networks]", "VIOLET LAB: Saved", "GUEST WIFI", "STUDIO 4"]);
    assert_eq!([tag(&app, "VIOLET HOME"), tag(&app, "VIOLET LAB")], was, "they are the same rows: they go there");
    (app.joining, app.state.connected, app.state.ssid) = (None, home.id, home.ssid.clone());
    assert_eq!(words(&app)[1..3], ["[Connected]", "VIOLET HOME >"]);
    look::wear(look::Settings::default());
}

/// It looks for what is near by itself, and the radio does one thing at a time: what is asked for meanwhile is not lost. It is seen at once and done as soon as the radio is free. (Until version 23 a
/// touch did nothing in those two seconds.)
#[test]
fn what_is_asked_for_while_it_looks_around_is_done_after() {
    let _held = look::hold_worn();
    studio(false);
    let looks = || {
        let mut app = lab();
        app.saved.0.push((b"VIOLET HOME".to_vec(), Secret::Psk([1; 32])));
        (app.scanning, app.state.busy) = (true, Some("scanning".into()));
        app
    };
    let mut app = looks();
    touch(&mut app, |a| matches!(a, Act::Choose(n) if n.name() == "VIOLET HOME"));
    assert!(app.joining.is_some() && matches!(app.own.next, Some(Next::Join)));
    assert_eq!(words(&app)[1..3], ["[Connecting]", "VIOLET HOME ..."]);
    // (the look around is over; without a radio the join is refused, and the row goes back)
    app.refresh();
    assert!(app.own.next.is_none() && app.joining.is_none() && !app.scanning);
    let mut app = looks();
    touch(&mut app, |a| matches!(a, Act::Power(false)));
    assert!(app.off && matches!(app.own.next, Some(Next::Leave)));
    assert_eq!(words(&app), ["Wi-Fi (off)"]);
    let mut app = looks();
    touch(&mut app, |a| matches!(a, Act::Choose(n) if n.name() == "VIOLET LAB"));
    assert!(matches!(app.page, Page::Details { .. }), "its page opens all the same");
    touch(&mut app, |a| matches!(a, Act::AskForget(_)));
    app.follow(Did::Yes);
    assert!(!app.saved.contains(b"VIOLET LAB") && matches!(&app.own.next, Some(Next::Forget(n)) if n.name() == "VIOLET LAB"));
    look::wear(look::Settings::default());
}

/// One that asks for a password has a page for it, on which the keyboard's own key joins; a company's has its form.
#[test]
fn a_network_that_asks_for_a_password_gets_it() {
    let _held = look::hold_worn();
    for dark in [false, true] {
        studio(dark);
        let name = |n: &str| format!("{n}{}", if dark { "-dark" } else { "" });
        let mut app = lab();
        touch(&mut app, |a| matches!(a, Act::Choose(n) if n.name() == "VIOLET HOME"));
        assert!(matches!(&app.page, Page::Password { net, .. } if net.name() == "VIOLET HOME") && app.pages.take_slide() == Some(true));
        shot(&drawn(&app), &name("wifi-join"));
        assert_eq!(words(&app), ["[Password]", "At least 8 characters."]);
        for c in "violet12".chars() {
            app.type_key(Key::Char(c));
        }
        assert_eq!(words(&app), ["[Password]"], "it can be right now");
        shot(&rest(&mut app), &name("wifi-join-typed"));
        let field = |app: &App| match &app.sheet(false).put[1].piece {
            Piece::Field { text, .. } => text.clone(),
            _ => panic!("the field"),
        };
        assert_eq!(field(&app), "\u{2022}".repeat(8));
        touch(&mut app, |a| matches!(a, Act::Show));
        assert_eq!(field(&app), "violet12");
        // refused: said under the field
        if let Page::Password { error, .. } = &mut app.page {
            *error = Some(wifi::reason(52).into());
        }
        shot(&rest(&mut app), &name("wifi-join-wrong"));
        tap(&mut app, (60, 110));
        assert!(matches!(app.page, Page::List) && app.pages.take_slide() == Some(false));
        // a company's
        app.ask_sign_in(at(11, "OFFICE", -60, Security::Enterprise), None, None);
        shot(&drawn(&app), &name("wifi-office"));
        for c in "mira".chars() {
            app.type_key(Key::Char(c));
        }
        touch(&mut app, |a| matches!(a, Act::Focus(Field::Server)));
        assert!(matches!(&app.page, Page::Enterprise { form, .. } if form.focus == Some(Field::Server) && form.identity == "mira"));
        touch(&mut app, |a| matches!(a, Act::Method(true)));
        assert!(matches!(&app.page, Page::Enterprise { form, .. } if form.tls));
        app.left();
    }
    look::wear(look::Settings::default());
}

/// The iPhone's internet has a page over the networks; the VPN is turned off where it stands, and that asks first.
#[test]
fn the_other_ways_to_be_online_stand_under_the_networks() {
    let _held = look::hold_worn();
    for dark in [false, true] {
        studio(dark);
        let name = |n: &str| format!("{n}{}", if dark { "-dark" } else { "" });
        let mut app = lab();
        app.sees = Sees { relay: "off".into(), vpn: "routing".into(), code: "3FA94C0B17DEHJKMNPQR".into(), ..Sees::default() };
        touch(&mut app, |a| matches!(a, Act::OpenRelay));
        assert!(app.pages.over() && app.pages.take_slide() == Some(true));
        shot(&drawn(&app), &name("relay"));
        assert_eq!(words(&app), ["Go online through my iPhone (off)", "3FA9 4C0B 17DE\nHJKM NPQR: Open Violet Relay on your iPhone and type this code there.", "New code"]);
        touch(&mut app, |a| matches!(a, Act::NewCode));
        assert_eq!(app.wants.take(), Some(Action::NewCode));
        touch(&mut app, |a| matches!(a, Act::Relay(true)));
        assert_eq!(app.wants.take(), Some(Action::Relay(true)));
        (app.sees.relay, app.sees.relay_on) = ("waiting".into(), true);
        shot(&rest(&mut app), &name("relay-on"));
        assert_eq!(words(&app)[1], "3FA9 4C0B 17DE\nHJKM NPQR: Waiting for your iPhone");
        // An older Violet Relay joined: the page says what to do, not that it works.
        (app.sees.relay, app.sees.relay_failed, app.sees.relay_problem) = ("joined".into(), true, crate::pages::relay_problem(0x101));
        assert!(words(&app)[1].contains("Update Violet Relay on your iPhone"));
        (app.sees.relay_failed, app.sees.relay_problem) = (false, None);
        app.left();
        assert!(!app.pages.over() && matches!(app.page, Page::List));
        shot(&drawn(&app), &name("wifi-vpn"));
        touch(&mut app, |a| matches!(a, Act::AskVpnOff));
        assert!(app.pages.asks() && app.wants.is_none(), "asked first");
        app.follow(Did::Yes);
        assert_eq!(app.wants.take(), Some(Action::VpnStop));
    }
    look::wear(look::Settings::default());
}

/// With nothing near, off, or with names that do not end, the page is still the page.
#[test]
fn wifi_says_what_it_is_when_there_is_nothing_or_too_much() {
    let _held = look::hold_worn();
    for dark in [false, true] {
        studio(dark);
        let name = |n: &str| format!("{n}{}", if dark { "-dark" } else { "" });
        let nothing = App { nets: Vec::new(), state: wifi::State::default(), off: false, ..App::new() };
        shot(&drawn(&nothing), &name("wifi-bare"));
        assert_eq!(words(&nothing), ["Wi-Fi (on)", "[Networks]", "None near."]);
        let mut long = lab();
        long.nets[1].ssid = "A network whose name goes on for longer than a row is wide".into();
        long.nets[0].ssid = "Another network whose name goes on for longer than a row".into();
        long.state.ssid.clone_from(&long.nets[0].ssid);
        long.joining = Some(Joining { net: long.nets[1].clone(), key: Secret::Open, typed: None, form: None });
        shot(&drawn(&long), &name("wifi-long"));
        let mut off = App { off: true, ..lab() };
        off.sees = Sees { relay: "off".into(), vpn: "off".into(), ..Sees::default() };
        shot(&drawn(&off), &name("wifi-off"));
        assert_eq!(words(&off), ["Wi-Fi (off)"], "off: its switch alone");
        off.sees.vpn = "routing".into();
        assert_eq!(words(&off), ["Wi-Fi (off)", "[Other ways to be online]", "VPN (Turn off)"], "but for what is on all the same");
        let mut hosts = lab();
        (hosts.state.hosting, hosts.state.connected) = (true, 0);
        hosts.sees = Sees { relay: "online".into(), relay_on: true, ..Sees::default() };
        assert_eq!(words(&hosts), ["Wi-Fi (on)", "[Connected]", "Your iPhone\u{2019}s internet: Connected >"], "its radio is the iPhone's then");
        shot(&drawn(&hosts), &name("wifi-iphone"));
    }
    look::wear(look::Settings::default());
}

/// The list is put in order again, or scanned anew, while a finger rests on a row: the lift chooses the network that row was for, or none.
#[test]
fn a_tap_never_chooses_the_network_that_took_a_rows_place() {
    let _held = look::hold_worn();
    studio(false);
    let mut app = lab();
    let _ = drawn(&app);
    let on = spot(&app, |a| matches!(a, Act::Choose(n) if n.name() == "VIOLET HOME"));
    app.touch(TOUCH_DOWN, on.0, on.1, 0);
    app.nets.swap(1, 3);
    app.touch(TOUCH_UP, on.0, on.1, 0);
    std::thread::sleep(fp::scroll::FLASH + Duration::from_millis(5));
    app.tick_studio();
    assert!(matches!(&app.page, Page::Password { net, .. } if net.name() == "VIOLET HOME"), "the one that was touched, wherever it stands now");
    let mut app = lab();
    let _ = drawn(&app);
    app.touch(TOUCH_DOWN, on.0, on.1, 0);
    app.nets.retain(|n| n.name() != "VIOLET HOME");
    app.touch(TOUCH_UP, on.0, on.1, 0);
    std::thread::sleep(fp::scroll::FLASH + Duration::from_millis(5));
    app.tick_studio();
    assert!(matches!(app.page, Page::List), "it is gone: nothing is chosen");
    look::wear(look::Settings::default());
}

/// A password can be taken and put in, never copied: two taps take all of its dots, and there is one word for them.
#[test]
fn a_password_is_pasted_and_never_copied() {
    use violet::select::Word;
    let _held = look::hold_worn();
    violet::clip::own("blue lamp 12");
    for dark in [false, true] {
        studio(dark);
        let mut app = lab();
        app.ask_password(at(8, "VIOLET HOME", -58, Security::Wpa2), String::new(), None);
        for c in "violet12".chars() {
            app.type_key(Key::Char(c));
        }
        let text = |app: &App| if let Page::Password { text, .. } = &app.page { text.clone() } else { panic!("the password page") };
        let goes = |app: &mut App, ms: u64| {
            let end = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < end {
                app.tick_studio();
                let _ = drawn(app);
                std::thread::sleep(Duration::from_millis(8));
            }
        };
        let quick = |app: &mut App, (x, y): (f32, f32)| {
            let (x, y) = ((x * fp::SCALE) as i32, (y * fp::SCALE) as i32);
            app.touch(TOUCH_DOWN, x, y, 0);
            app.tick_studio();
            app.touch(TOUCH_UP, x, y, 0);
            app.tick_studio();
            let _ = drawn(app);
        };
        let _ = drawn(&app);
        let field = app.sheet(false).put[1].y + 30.0;
        quick(&mut app, (40.0, field));
        quick(&mut app, (40.0, field));
        goes(&mut app, 400);
        assert_eq!(app.field.taken(&text(&app)), "violet12");
        shot(&drawn(&app), if dark { "wifi-taken-dark" } else { "wifi-taken" });
        assert!([Word::Copy, Word::Cut, Word::Violet].iter().all(|w| app.field.word_at(*w).is_none()));
        let paste = app.field.word_at(Word::Paste).expect("it can be put in");
        quick(&mut app, paste);
        goes(&mut app, 300);
        assert_eq!(text(&app), "blue lamp 12");
        assert_eq!(violet::clip::paste().as_deref(), Some("blue lamp 12"), "and what was copied before is what it was");
        // typed on, it goes on behind what was put in; "Show" is still a key
        app.type_key(Key::Char('3'));
        touch(&mut app, |a| matches!(a, Act::Show));
        assert!(matches!(&app.page, Page::Password { text, show: true, .. } if text == "blue lamp 123"));
        goes(&mut app, 300);
        shot(&drawn(&app), if dark { "wifi-shown-dark" } else { "wifi-shown" });
    }
    look::wear(look::Settings::default());
}

/// SETTINGS_FILM=DIR: what moves on Wi-Fi's page, picture by picture, sixty a second (DIR/NAME-NNN.ppm).
#[test]
fn films() {
    let Ok(dir) = std::env::var("SETTINGS_FILM") else { return };
    let _held = look::hold_worn();
    for dark in [false, true] {
        studio(dark);
        type Step = fn(&mut App);
        let joins: Step = |a| {
            let net = a.nets[3].clone();
            a.joining = Some(Joining { net, key: Secret::Psk([1; 32]), typed: None, form: None });
        };
        let joined: Step = |a| {
            let net = a.joining.take().unwrap().net;
            (a.state.connected, a.state.ssid, a.state.rssi) = (net.id, net.ssid, Some(-55));
        };
        let from_none: Step = |a| (a.state.connected, a.state.ssid) = (0, Vec::new());
        let nothing: Step = |_| ();
        let films: [(&str, Step, Vec<(usize, Step)>); 5] = [
            ("join", nothing, vec![(4, joins), (70, joined), (110, nothing)]),
            ("join-first", from_none, vec![(4, joins), (70, joined), (110, nothing)]),
            ("off", nothing, vec![(4, |a| a.off = true), (45, nothing)]),
            ("on", |a| a.off = true, vec![(4, |a| a.off = false), (55, nothing)]),
            ("found", nothing, vec![(4, |a| a.nets.insert(2, at(12, "Harbour House", -60, Security::Wpa2))), (50, |a| a.nets.retain(|n| n.name() != "GUEST WIFI")), (90, nothing)]),
        ];
        for (name, begins, steps) in films {
            let mut app = lab();
            app.saved.0.push((b"STUDIO 4".to_vec(), Secret::Psk([1; 32])));
            app.sees = Sees { relay: "off".into(), vpn: "off".into(), ..Sees::default() };
            begins(&mut app);
            let start = Instant::now();
            let (mut c, last) = (Canvas::new(violet::W, violet::H), steps.last().unwrap().0);
            for n in 0..=last {
                violet::frame::stands_at(Some(start + Duration::from_micros(16_667 * n as u64)));
                steps.iter().filter(|(at, _)| *at == n).for_each(|(_, step)| step(&mut app));
                app.pages.tick(&app.sheet(false));
                app.draw(&mut c, &Fonts::faceplate());
                let mut out = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
                out.extend(c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(format!("{dir}/{name}{}-{n:03}.ppm", if dark { "-dark" } else { "" }), out).unwrap();
            }
            violet::frame::stands_at(None);
        }
    }
    look::wear(look::Settings::default());
}

/// The keyboard has its fingers itself here too: letters are written as they lift, the key at the foot joins, its menu comes and goes, and a held space bar leads the caret.
#[test]
fn the_keyboard_of_a_password_is_the_one_of_every_page() {
    let _look = look::hold_worn();
    look::wear(look::settings_from(look::PHONE_BASE));
    let mut app = lab();
    let net = at(7, "VIOLET HOME", -50, Security::Wpa2);
    app.ask_password(net, "blue lamp".into(), None);
    rest(&mut app);
    let text = |app: &App| if let Page::Password { text, .. } = &app.page { text.clone() } else { panic!("the password page") };
    let mut poll = Instant::now() + Duration::from_secs(60);
    let mut goes = |app: &mut App, ms: u64| { let end = Instant::now() + Duration::from_millis(ms); while Instant::now() < end { app.tick(&mut poll); std::thread::sleep(Duration::from_millis(8)); } };
    let px = |v: f32| (v * fp::SCALE) as i32;
    let top = keyboard::TOP as f32 / fp::SCALE;
    app.touch(TOUCH_DOWN, px(22.0), px(top + 65.0), 0);
    app.touch(TOUCH_UP, px(22.0), px(top + 65.0), 0);
    assert_eq!(text(&app), "blue lampq");
    app.touch(TOUCH_DOWN, px(322.0), px(764.0), 0);
    app.touch(TOUCH_UP, px(322.0), px(764.0), 0);
    goes(&mut app, 700);
    assert!(app.keyboard.reaches_over());
    app.touch(TOUCH_DOWN, px(60.0), px(200.0 + keyboard::BELOW), 0);
    app.touch(TOUCH_UP, px(60.0), px(200.0 + keyboard::BELOW), 0);
    goes(&mut app, 700);
    drawn(&app);
    assert!(!app.keyboard.reaches_over());
    app.touch(TOUCH_DOWN, px(180.0), px(top + 211.0), 0);
    goes(&mut app, 650);
    app.touch(TOUCH_MOVE, px(130.0), px(top + 211.0), 0);
    goes(&mut app, 60);
    app.touch(TOUCH_UP, px(130.0), px(top + 211.0), 0);
    goes(&mut app, 300);
    assert!(app.field.at(&text(&app)) < 8 && text(&app) == "blue lampq", "{}", app.field.at(&text(&app)));
    look::wear(look::Settings::default());
}
