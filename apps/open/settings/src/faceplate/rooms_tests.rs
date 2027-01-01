use super::*;
use crate::pages;

/// The phone as the owner wears it.
pub fn studio(dark: bool) {
    look::wear(look::settings_from(&[
        ("form", "studio"),
        ("look", "Studio"),
        ("theme", "studio"),
        ("seam", "4"),
        ("appearance", if dark { "dark" } else { "light" }),
    ]));
}

/// The same with nothing that moves by itself or on its way: what a test asks of it is there at once.
pub fn calm(dark: bool) {
    studio(dark);
    look::set("reduce", "on");
}

/// A phone that has everything, as the canvas draws it.
pub fn full() -> Status {
    let mut st = Status {
        wifi: "VIOLET LAB".into(),
        wifi_up: true,
        vpn: "off".into(),
        bt_on: true,
        shield_known: true,
        shield_on: true,
        shield_linked: true,
        shield_rules: 3,
        shield_mode: Some(0),
        tongues: vec!["en", "de"],
        boards: violet::keyboard::boards::KEYS.into_iter().chain(violet::keyboard::boards::MORE).collect(),
        battery: 62,
        charge: "not-charging".into(),
        source: "none".into(),
        warm: Some(29),
        drain: Some((10, 2 * 3600)),
        volume: 6,
        audio: pages::Audio::parse("input=0 output=0 mic=1 speaker=1"),
        brightness: 72,
        clock_set: true,
        // 14:02 in San Francisco on Thursday 24 December 2026
        minute: 29_969_402,
        all_day: true,
        installed: pages::parse_installed("tide\t421888\tTide Table\nrounds\t1204224\tRounds\n"),
        built_in: [("arcade", 852_000), ("calculator", 687_000), ("chess", 824_000), ("compass", 769_000), ("maps", 1_020_000), ("music", 1_600_000), ("notes", 910_000), ("recorder", 740_000)]
            .map(|(n, b)| pages::Installed { name: n.into(), title: pages::app_title(n, &[]), bytes: b })
            .to_vec(),
        passcode: true,
        fp_ready: true,
        fp_enrolled: 2,
        fp_unlock: true,
        agent_paired: true,
        screen_pair_ready: true,
        model: "GPT-6.2 Sol".into(),
        relay_at: "relay.violet".into(),
        usb_here: true,
        version: Some(20),
        newest: Some(20),
        night: pages::Night::of("on=0 warm=45 from=963 to=492 sunset=963 sunrise=492 engine=1", "0", "sun", "", Some(842), true),
        room: Some(pages::Room { apps: 10_000_000_000, apps_free: 9_980_700_000, files: 52_800_000_000, files_free: 28_000_000_000, system: 1_200_000_000 }),
        ..Status::default()
    };
    pages::cellular_status_parse(
        &mut st,
        "available=1 enabled=1 probe=0 default=1 state=online sim=ready reg=home ps=1 rat=lte bars=3 rsrp=-84 rssi=-70 plmn=310-260 carrier=56696f6c6574204d6f62696c65 apn= ip=v6 wds=2 clat=1 mtu=1420 v4=192.0.0.4 wds_err=0 iccid=89012600001234\n",
    );
    st.readings = crate::battery::Readings::parse(&violet::fields("battery_mv=3910 battery_ma=-382"), &violet::fields("sensor=1 temp_mc=28700"));
    st.history = went(&[70, 70, 69, 68, 68, 68, 67, 66, 66, 65, 64, 64, 64, 63, 62, 62]);
    st.powers = pages::parse_powers("compass location=allow\nmaps location=allow\nrecorder mic=allow\nagent mic=allow camera=allow net=allow\nstore net=allow\nmusic net=allow\nrounds net=allow location=ask\n", &st.installed);
    st.on_home = pages::parse_home("/apps/music 8 48 170 170\n/apps/calculator 182 48 170 170\n/apps/compass 8 222 170 170\n/apps/arcade 182 222 170 170\n/apps/recorder 8 396 170 170\n/apps/tide 1 1 1 1\n/apps/rounds 1 1 1 1\n", "");
    st.models = pages::parse_models(r#"{"groups":[{"label":"On your Mac","rows":[{"id":"local","name":"Violet","can":true}]},{"label":"ChatGPT","rows":[{"id":"sol","name":"GPT-6.2 Sol","on":true,"can":true},{"id":"terra","name":"GPT-6.1 Terra","can":true}]},{"label":"Thinking","rows":[{"id":"sol/low","name":"Low","can":true},{"id":"sol/medium","name":"Medium","on":true,"can":true},{"id":"sol/high","name":"High","can":true}]},{"label":"Bro","rows":[{"id":"bro","name":"Bro","line":"Not paired","can":false}]}]}"#);
    st
}
/// A phone on which there is nothing, and that says nothing.
pub fn bare() -> Status {
    Status { battery: -1, volume: -1, brightness: 100, relay_at: "relay.chariots.sh".into(), powers: Some(Vec::new()), ..Status::default() }
}

/// A reading of the charge a minute; -1: it could not be read then.
fn went(levels: &[i32]) -> crate::battery::History {
    let (mut history, now) = (crate::battery::History::default(), Instant::now());
    levels.iter().enumerate().for_each(|(n, level)| history.record(now + Duration::from_secs(60 * n as u64), *level));
    history
}

fn still_frame(rooms: &Rooms, st: &Status) -> Canvas {
    let mut cv = Canvas::new(violet::W, violet::H);
    rooms.draw(&mut cv, st, &Fonts::faceplate());
    cv
}

/// Names that no row has room for, as the tests give them: they are cut. Settings' own words never are.
const LONG: [&str; 5] = [
    "whose name goes on for longer than a row",
    "whose name does not end where it should",
    "with a name that is as long as one can be",
    "on the third floor by the window",
    // (all of what an application uses: as much of it as there is room for)
    "Location, microphone, camera",
];
/// What was cut since this was asked last and is not one of those.
pub fn cut() -> Vec<String> {
    crate::sheet::CUT.take().into_iter().filter(|c| !LONG.iter().any(|long| c.contains(long))).collect()
}

/// Write a picture for the eye, where SETTINGS_SHOTS names a folder; and nothing in it that Settings says itself was cut.
pub fn shot(cv: &Canvas, name: &str) {
    assert_eq!(cut(), Vec::<String>::new(), "cut on {name}");
    let Ok(dir) = std::env::var("SETTINGS_SHOTS") else { return };
    let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
    out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    std::fs::write(format!("{dir}/{name}.ppm"), out).expect("a picture");
}

/// The page of this name, as another application asks for it; or one that is about something ("app rounds"), or lies behind another.
fn at(name: &str, st: &Status) -> Rooms {
    let mut rooms = Rooms::new();
    let (first, about) = name.split_once(' ').unwrap_or((name, ""));
    if let Some((page, light)) = places::by_name(name) {
        rooms.show(page, st, light);
    } else if let Some(page) = [("app", Page::App), ("may", Page::May), ("mac", Page::Mac), ("sizes", Page::Sizes)].into_iter().find(|p| p.0 == first).map(|p| p.1) {
        rooms.push_about(page, about.into());
        rooms.slide = None;
    }
    rooms
}
/// All of them.
const EVERY: [&str; 25] = ["root", "keyboard", "languages", "mobile", "display", "night", "home", "sound", "audio", "agent", "mac", "model", "apps", "app rounds", "app maps", "may location", "shield", "battery", "battery-details", "storage", "sizes", "about", "time", "developers", "no-bluetooth"];

/// Every page, light and dark, with everything there is and with nothing: drawn without a word that runs into another or out of its box
/// (which is looked at in the pictures it writes).
#[test]
fn every_page_can_be_drawn() {
    let _held = look::hold_worn();
    for dark in [false, true] {
        studio(dark);
        for (st, there) in [(full(), "full"), (bare(), "bare"), (busy(), "busy")] {
            for name in EVERY {
                let rooms = at(name, &st);
                let cv = still_frame(&rooms, &st);
                shot(&cv, &format!("{}-{there}{}", name.replace(' ', "-"), if dark { "-dark" } else { "" }));
            }
        }
    }
    look::wear(look::Settings::default());
}
/// A phone on which something is the matter, with long names and large numbers.
pub fn busy() -> Status {
    let mut st = full();
    st.wifi = "A network with a name that is as long as one can be".into();
    st.model = "GPT-6.2 Sol extra long".into();
    st.frozen = vec!["rounds".into()];
    st.newest = Some(23);
    st.vpn = "routing".into();
    st.battery = 100;
    st.charge = "full".into();
    st.audio = pages::Audio::parse("input=2 output=2 mic=1 speaker=1 bluetooth=1");
    st.night.on = true;
    st.shield_mode = Some(1);
    st.cell_sim = "pin".into();
    st.room = Some(pages::Room { apps: 10_000_000_000, apps_free: 2_000_000_000, files: 118_000_000_000, files_free: 300_000_000, system: 1_200_000_000 });
    st.installed.push(pages::Installed { name: "long".into(), title: "An app whose name does not end where it should".into(), bytes: 1_123_000_000 });
    st.powers = pages::parse_powers("long location=allow mic=allow camera=allow net=allow bluetooth=allow\nagent mic=allow camera=deny net=allow location=ask\nrounds net=deny jit=allow\nstore install-apps=allow net=allow\n", &st.installed);
    st.dev = vec![("System", vec![("Version".into(), "22".into()), ("Kernel".into(), "seL4".into())]), ("Wi-Fi", vec![("Access point".into(), "F0:9F:C2:01:02:03".into()), ("Link".into(), "Wi-Fi 5, 1 stream, 80 MHz".into())])];
    st
}

/// Whatever the phone is like, what Settings says itself fits its row, all the way down each page.
#[test]
fn none_of_its_own_words_is_cut() {
    let _held = look::hold_worn();
    studio(false);
    let cell = |line: &str, meter: Option<bool>| {
        let mut st = full();
        pages::cellular_status_parse(&mut st, line);
        st.meter_allowed = meter;
        st
    };
    let cellular = |rest: &str| format!("available=1 probe=0 ps=1 rat=lte bars=2 rsrp=-84 rssi=-70 plmn=310-260 carrier=56696f6c6574204d6f62696c65 ip=v6 {rest}\n");
    let mut all = vec![full(), bare(), busy()];
    for rest in ["enabled=1 default=0 state=online sim=ready reg=home", "enabled=1 default=1 state=online sim=ready reg=roaming", "enabled=1 default=0 state=error sim=ready reg=denied", "enabled=0 default=0 state=off sim=ready reg=home", "enabled=1 default=0 state=off sim=absent reg=none", "enabled=1 default=0 state=off sim=puk reg=none", "enabled=1 default=0 state=off sim=error reg=none", "enabled=1 default=0 state=starting sim=ready reg=searching"] {
        all.push(cell(&cellular(rest), Some(true)));
    }
    for change in [
        |s: &mut Status| (s.wifi_off, s.wifi_up, s.offline, s.wifi) = (true, false, true, String::new()),
        |s: &mut Status| (s.vpn, s.offline) = ("locked".into(), true),
        |s: &mut Status| (s.frozen, s.update) = (vec!["rounds".into(), "tide".into()], "dl|21|40".into()),
        |s: &mut Status| (s.update, s.on_home) = ("ready|21".into(), None),
        |s: &mut Status| (s.update_ready, s.agent_paired, s.shield_on) = (true, false, false),
        |s: &mut Status| (s.shield_linked, s.shield_mode, s.passcode) = (false, Some(2), false),
        |s: &mut Status| (s.charge, s.charge_ma, s.source) = ("charging".into(), 1_100, "usb".into()),
        |s: &mut Status| (s.models, s.model, s.powers) = (Vec::new(), String::new(), None),
        |s: &mut Status| (s.installed, s.all_day, s.night) = (Vec::new(), false, pages::Night::of("on=1 warm=80 sunset=963 sunrise=492", "1", "22:15-10:45", "", Some(1290), false)),
        |s: &mut Status| (s.night, s.clock_set) = (pages::Night::of("on=0 warm=45", "0", "", "", None, false), false),
    ] {
        let mut st = full();
        change(&mut st);
        all.push(st);
    }
    cut();
    for st in &all {
        for name in EVERY {
            let mut rooms = at(name, st);
            let max = rooms.sheet(st).max();
            for step in 0..=(max / 500.0).ceil() as usize {
                rooms.stack.last_mut().unwrap().leaf.put((500.0 * step as f32).min(max));
                still_frame(&rooms, st);
            }
            assert_eq!(cut(), Vec::<String>::new(), "cut on {name}: {:?}", places::page(rooms.top().page, st, &rooms.top().seen).len());
        }
    }
    look::wear(look::Settings::default());
}

/// The night light with hours of one's own: an end is pulled along the day, and what is set then is the quarter it stands at.
#[test]
fn the_ends_of_the_night_are_pulled() {
    let _held = look::hold_worn();
    studio(false);
    let mut st = full();
    st.night = pages::Night::of("on=1 warm=80 sunset=963 sunrise=492", "1", "22:00-07:00", "", Some(1290), true);
    let mut rooms = at("night", &st);
    let cv = still_frame(&rooms, &st);
    shot(&cv, "night-hours");
    let sheet = rooms.sheet(&st);
    let top = sheet.put.iter().find(|q| matches!(q.piece, Piece::Sky(_))).expect("it is on its page").y;
    let x = |minute: f32| s::X + ((minute + 720.0) % 1440.0) / 1440.0 * s::W;
    let touch = |rooms: &mut Rooms, kind: u16, x: f32, y: f32| rooms.touch(&st, kind, (x * fp::SCALE) as i32, (y * fp::SCALE) as i32);
    let y = top + 49.0;
    assert_eq!(touch(&mut rooms, TOUCH_DOWN, x(1320.0) + 4.0, y), None);
    for n in 1..=12 {
        assert_eq!(touch(&mut rooms, TOUCH_MOVE, x(1320.0) + 4.0 - 3.0 * n as f32, y + n as f32), None);
    }
    // (36 points to the left are two and a half hours)
    assert_eq!(touch(&mut rooms, TOUCH_UP, x(1320.0) - 32.0, y + 12.0), Some(Action::NightSetting("nightHours", "19:30-07:00".into())));
    assert_eq!(rooms.top().leaf.night(), Some((19 * 60 + 30, 7 * 60)));
    // up and down it is the page's
    assert_eq!(touch(&mut rooms, TOUCH_DOWN, x(420.0), y), None);
    touch(&mut rooms, TOUCH_MOVE, x(420.0) + 2.0, y - 40.0);
    assert_eq!(touch(&mut rooms, TOUCH_UP, x(420.0) + 2.0, y - 60.0), None);
    assert_eq!(rooms.top().leaf.night(), Some((19 * 60 + 30, 7 * 60)));
    look::wear(look::Settings::default());
}

/// A tap on the piece `want` of what is in view: a row or a key of the page, or of what was found.
fn tap(rooms: &mut Rooms, st: &Status, want: impl Fn(&Act) -> bool) -> Option<Action> {
    // (what the page has now is on the glass)
    rooms.tick(st);
    let _ = still_frame(rooms, st);
    let found = if rooms.find.on { rooms.results(st) } else { None };
    let (sheet, off) = match found {
        Some(found) => (found, rooms.find.leaf.off()),
        None => (rooms.sheet(st), rooms.top().leaf.off()),
    };
    let part = |n: usize| (0..14).find(|i| sheet.act(n, *i).is_some_and(&want));
    let (n, i) = (0..sheet.put.len()).find_map(|n| part(n).map(|i| (n, i))).expect("such a thing stands there");
    let q = &sheet.put[n];
    let [px, py, w, h] = q.piece.spots(q.h)[i].at;
    // (where only that part of it is: a box is touched left of its switch)
    let (x, at) = (px + (w / 2.0).min(110.0), q.y + py + h / 2.0);
    let mut y = at - off;
    // (further down than one sees: the page is scrolled to it)
    if !(100.0..700.0).contains(&y) && !rooms.find.on {
        let to = (at - 400.0).clamp(0.0, sheet.max());
        rooms.stack.last_mut().unwrap().leaf.put(to);
        y = at - to;
    }
    press(rooms, st, x, y)
}
fn press(rooms: &mut Rooms, st: &Status, x: f32, y: f32) -> Option<Action> {
    let at = (fp::px(x), fp::px(y));
    rooms.touch(st, TOUCH_DOWN, at.0, at.1).or(rooms.touch(st, TOUCH_UP, at.0, at.1))
}
/// Until nothing moves any more (the keyboard alone does, where nothing else may); what was answered with on the way.
fn rest(rooms: &mut Rooms, st: &Status) -> Option<Action> {
    let mut did = None;
    let _ = still_frame(rooms, st);
    for _ in 0..200 {
        rooms.tick(st);
        did = did.or(rooms.answered());
        if !rooms.moving() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        let _ = still_frame(rooms, st);
    }
    did
}
/// One of the two keys of the question that is up.
fn answer(rooms: &mut Rooms, st: &Status, yes: bool) -> Option<Action> {
    // (it answers once it has risen and was there to be read)
    for _ in 0..90 {
        let _ = still_frame(rooms, st);
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = press(rooms, st, if yes { 264.0 } else { 96.0 }, 752.0);
    rest(rooms, st)
}

/// (#421 of the main project: "Show battery diagnostics and charge history in Settings".) Home's search and every link lead to the battery's page; behind Details stand what is measured now and how the charge went in the last half hour, with
/// everything their page says, light and dark: also while it charges, with the first reading alone, across what was missed, in the emulator, and where nothing can be read.
#[test]
fn what_of_the_battery_is_measured_stands_behind_details() {
    use crate::battery::Readings;
    let _held = look::hold_worn();
    let read = |status: &str, power: &str| Readings::parse(&violet::fields(status), &violet::fields(power));
    for dark in [false, true] {
        calm(dark);
        let mut st = full();
        let mut rooms = at("battery", &st);
        assert_eq!(rooms.page(), Page::Battery);
        shot(&still_frame(&rooms, &st), &format!("battery-{dark}"));
        assert_eq!(tap(&mut rooms, &st, |a| *a == Act::Open(Page::Measured)), Some(Action::App), "it is read anew as one comes there");
        rest(&mut rooms, &st);
        assert_eq!(rooms.page(), Page::Measured);
        let facts = |st: &Status| places::page(Page::Measured, st, &Default::default()).into_iter().find_map(|p| if let Piece::Facts(all) = p { Some(all) } else { None }).unwrap();
        let of = |all: &[(&str, &str)]| all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        assert_eq!(facts(&st), of(&[("Voltage", "3.910 V"), ("Current out", "382 mA"), ("Temperature", "28.7 °C")]));
        let ink = |cv: &Canvas, y: std::ops::Range<f32>| {
            let ground = cv.get(40, fp::px(y.start)) & 255;
            (fp::px(y.start)..fp::px(y.end)).flat_map(|y| (60..660).map(move |x| (x, y))).filter(|(x, y)| (cv.get(*x, *y) & 255).abs_diff(ground) > 120).count()
        };
        let mut sees = |st: &Status, name: &str, line: bool| {
            let sheet = rooms.sheet(st);
            assert!(sheet.max() == 0.0, "{name}: all of it is seen at once");
            let cv = still_frame(&rooms, st);
            if let Some(q) = sheet.put.iter().find(|q| matches!(q.piece, Piece::Course(_))) {
                assert!(ink(&cv, q.y + 58.0..q.y + 126.0) > if line { 1200 } else { 60 }, "{name}, dark {dark}: the line is seen");
            } else {
                assert!(!line, "{name}");
            }
            shot(&cv, &format!("battery-details-{name}-{dark}"));
        };
        sees(&st, "out", true);
        st.charge = "charging".into();
        st.readings = read("battery_mv=4241 battery_ma=1080", "source=usb sensor=1 temp_mc=32200");
        st.history = went(&[85, 86, 86, 88, 89, 89, 90, 91, 92, 93, 93, 94]);
        assert_eq!(facts(&st)[1..], of(&[("Current in", "1080 mA"), ("Temperature", "32.2 °C"), ("Charged from", "USB")]));
        sees(&st, "in", true);
        st.history = went(&[70, 70, 69, -1, 66, -1, 61, 60, 60]);
        sees(&st, "missed", true);
        st.history = went(&[62]);
        sees(&st, "first", false);
        st.readings = read("emulator=1", "sensor=0 temp_mc=0");
        assert!(facts(&st).iter().all(|f| f.1 == "Unavailable") && facts(&st).len() == 3);
        sees(&st, "emulator", false);
        st.history = went(&[62, 62, -1]);
        st.readings = Readings::default();
        sees(&st, "none", false);
    }
    look::wear(look::Settings::default());
}

/// A row answers the finger at once and does what it does when that is lifted; not when it went off it, but when it came back. The row
/// that led to a page stays lit under it, and lets go when one is back.
#[test]
fn a_row_answers_the_finger() {
    let _held = look::hold_worn();
    studio(false);
    let st = full();
    let mut rooms = Rooms::new();
    let row = |rooms: &Rooms| {
        let sheet = rooms.sheet(&st);
        let q = sheet.put.iter().find(|q| matches!(&q.piece, Piece::Row(r) if r.act == Some(Act::Open(Page::Sound)))).expect("it stands there");
        q.y + q.h / 2.0
    };
    let y = row(&rooms);
    let ground = |rooms: &Rooms| still_frame(rooms, &st).px[((y + 26.0) * fp::SCALE) as usize * violet::W + 600] & 0xFF_FFFF;
    let wait = |rooms: &mut Rooms, ms: u64| {
        for _ in 0..ms / 8 {
            std::thread::sleep(Duration::from_millis(8));
            rooms.tick(&st);
        }
    };
    let go = |rooms: &mut Rooms, kind: u16, x: f32, dy: f32| rooms.touch(&st, kind, (x * fp::SCALE) as i32, ((y + dy) * fp::SCALE) as i32);
    assert_eq!(ground(&rooms), 0xF0_F0F0);
    go(&mut rooms, TOUCH_DOWN, 200.0, 0.0);
    wait(&mut rooms, 120);
    assert_eq!(ground(&rooms), 0xE4_E4E4, "it is dark under the finger");
    // off it, to the side of the glass and beyond: nothing is meant; back on it: it is
    go(&mut rooms, TOUCH_MOVE, 380.0, 0.0);
    wait(&mut rooms, 200);
    assert_eq!(ground(&rooms), 0xF0_F0F0);
    assert!(go(&mut rooms, TOUCH_UP, 380.0, 0.0).is_none() && rooms.root());
    go(&mut rooms, TOUCH_DOWN, 200.0, 0.0);
    // a page that is pulled presses nothing
    go(&mut rooms, TOUCH_MOVE, 201.0, -30.0);
    assert!(go(&mut rooms, TOUCH_UP, 201.0, -30.0).is_none() && rooms.root());
    rooms.stack[0].leaf.put(0.0);
    go(&mut rooms, TOUCH_DOWN, 200.0, 0.0);
    assert!(matches!(go(&mut rooms, TOUCH_UP, 200.0, 0.0), Some(Action::App)) && rooms.page() == Page::Sound, "a short tap does it at once");
    wait(&mut rooms, 400);
    let mut under = Canvas::new(violet::W, violet::H);
    rooms.draw_under(&mut under, &st, &Fonts::faceplate());
    assert_eq!(under.px[((y + 26.0) * fp::SCALE) as usize * violet::W + 600] & 0xFF_FFFF, 0xE4_E4E4, "the row that led here is lit");
    rooms.back();
    rest(&mut rooms, &st);
    assert_eq!(ground(&rooms), 0xF0_F0F0, "back again nothing is lit");
    look::wear(look::Settings::default());
}

/// The round key opens the field, what is typed is found over it, a tap leads there and lights it, and the cross ends it.
#[test]
fn one_searches_and_gets_there() {
    let _held = look::hold_worn();
    calm(false);
    let st = full();
    let mut rooms = Rooms::new();
    let search = (s::FLOAT + 20.0, s::FOOT_Y + 20.0);
    press(&mut rooms, &st, search.0, search.1);
    rest(&mut rooms, &st);
    assert!(rooms.typing() && rooms.find.keys_seen() && rooms.field_y() < s::FOOT_Y - 150.0, "the field stands over the keyboard");
    shot(&still_frame(&rooms, &st), "search-open");
    for c in "twelve".chars() {
        rooms.key(Key::Typed(c));
    }
    rest(&mut rooms, &st);
    assert!(rooms.results(&st).is_some_and(|f| matches!(&f.put[0].piece, Piece::Row(r) if r.name == "24-hour time")), "by a word it has not");
    for _ in 0..6 {
        rooms.key(Key::Back);
    }
    for c in "who may".chars() {
        rooms.key(if c == ' ' { Key::Space } else { Key::Typed(c) });
    }
    rest(&mut rooms, &st);
    shot(&still_frame(&rooms, &st), "search-found");
    tap(&mut rooms, &st, |a| matches!(a, Act::Goto(Page::Apps, _)));
    assert_eq!((rooms.page(), rooms.typing(), rooms.take_slide()), (Page::Apps, false, Some(true)));
    let _ = still_frame(&rooms, &st);
    shot(&still_frame(&rooms, &st), "search-lit");
    assert!(rooms.back() && rooms.page() == Page::Root);
    // a control among what was found is used there, and the search stays
    press(&mut rooms, &st, search.0, search.1);
    for c in "vibr".chars() {
        rooms.key(Key::Typed(c));
    }
    rest(&mut rooms, &st);
    tap(&mut rooms, &st, |a| matches!(a, Act::Switch { key: "haptics", .. }));
    assert!(fp::look().is("haptics", "off") && rooms.typing());
    // nothing found: Violet can add it
    for c in "zzz".chars() {
        rooms.key(Key::Typed(c));
    }
    assert!(matches!(&rooms.results(&st).unwrap().put[0].piece, Piece::Nothing { name, .. } if name.contains("vibrzzz")));
    // the cross
    rest(&mut rooms, &st);
    let y = rooms.field_y() + 20.0;
    press(&mut rooms, &st, s::FLOAT + OPEN_W - 20.0, y);
    rest(&mut rooms, &st);
    assert!(!rooms.typing() && !rooms.find.keys_seen() && rooms.field_y() == s::FOOT_Y);
    look::wear(look::Settings::default());
}

/// What cannot be taken back is asked first: nothing on Cancel, and on yes once the question has gone.
#[test]
fn what_cannot_be_taken_back_asks_first() {
    let _held = look::hold_worn();
    calm(false);
    let st = Status { vpn: "routing".into(), ..full() };
    type Case = (&'static str, fn(&Act) -> bool, Action);
    let cases: [Case; 6] = [
        ("keyboard", |a| *a == Act::AskForgetWords, Action::ForgetWords),
        ("about", |a| *a == Act::AskRestart, Action::Restart),
        ("about", |a| *a == Act::AskPowerOff, Action::PowerOff),
        ("mac", |a| *a == Act::AskUnpairAgent, Action::UnpairAgent),
        ("root", |a| *a == Act::VpnStop, Action::VpnStop),
        ("app rounds", |a| matches!(a, Act::AskDelete(_)), Action::Uninstall(vec!["rounds".into()])),
    ];
    for (n, (page, want, does)) in cases.into_iter().enumerate() {
        for yes in [false, true] {
            let mut rooms = at(page, &st);
            assert_eq!(tap(&mut rooms, &st, want), None, "{page:?}: it asks");
            rest(&mut rooms, &st);
            assert!(rooms.dialog.is_some() && !rooms.deep(), "{page:?}: and cannot be drawn away from under the question");
            if yes {
                shot(&still_frame(&rooms, &st), &format!("ask-{n}"));
            }
            assert_eq!(answer(&mut rooms, &st, yes), yes.then(|| does.clone()), "{page:?}");
            assert!(rooms.dialog.is_none() && rooms.closing.is_none());
        }
    }
    look::wear(look::Settings::default());
}

/// A model of somebody else has the chat from then on: that is asked first, as the agent asks it. The others are chosen at once.
#[test]
fn a_model_that_takes_the_chat_elsewhere_asks_first() {
    let _held = look::hold_worn();
    calm(false);
    let mut st = full();
    st.models = pages::parse_models(
        r#"{"groups":[{"label":"On your Mac","rows":[{"id":"local","name":"Violet","line":"","on":false,"can":true}]},
        {"label":"ChatGPT","rows":[{"id":"codex/gpt-6.2-sol","name":"GPT-6.2 Sol","line":"","on":false,"can":true,"title":"Switch to ChatGPT?","ask":"This chat goes to ChatGPT, through your Mac."}]},
        {"label":"Bro","rows":[{"id":"bro","name":"Not paired","line":"","on":false,"can":false}]}]}"#,
    );
    let mut rooms = at("model", &st);
    shot(&still_frame(&rooms, &st), "model-agent");
    assert_eq!(tap(&mut rooms, &st, |a| *a == Act::Model("local".into())), Some(Action::Model("local".into())));
    for yes in [false, true] {
        assert_eq!(tap(&mut rooms, &st, |a| *a == Act::Model("codex/gpt-6.2-sol".into())), None);
        rest(&mut rooms, &st);
        shot(&still_frame(&rooms, &st), "model-asks");
        assert_eq!(rooms.dialog.as_ref().map(|d| d.0.heading.as_str()), Some("Switch to ChatGPT?"));
        assert_eq!(answer(&mut rooms, &st, yes), yes.then(|| Action::Model("codex/gpt-6.2-sol".into())));
    }
    // one that cannot be had is not there
    assert!(!rooms.sheet(&st).put.iter().any(|q| matches!(&q.piece, Piece::Row(r) if r.name == "Not paired")));
    look::wear(look::Settings::default());
}

/// A row that has a switch and a page behind it: every place on it left of the switch opens the page, and only the switch switches. Each of the two is more than a finger wide and high.
#[test]
fn all_of_a_row_beside_its_switch_is_the_way_to_its_page() {
    let _held = look::hold_worn();
    studio(false);
    let st = full();
    let rooms = at("display", &st);
    let sheet = rooms.sheet(&st);
    let row = sheet.put.iter().find(|q| matches!(&q.piece, Piece::Row(r) if r.name == "Night light")).expect("it is there");
    let mut wide = [0.0f32; 2];
    for y in 0..row.h as i32 {
        let act = |x: i32| sheet.at(x as f32, row.y + y as f32, 0.0).and_then(|(n, i)| sheet.act(n, i)).cloned();
        let all: Vec<Option<Act>> = (s::X as i32..(s::X + s::W) as i32).map(act).collect();
        let page = all.iter().take_while(|a| matches!(a, Some(Act::Open(Page::Night)))).count();
        assert!(all[page..].iter().all(|a| a.is_some() && !matches!(a, Some(Act::Open(_)))), "{y}: {:?}", &all[page..page + 3]);
        wide = [page as f32, (all.len() - page) as f32];
    }
    assert!(row.h >= 52.0 && wide[0] > 240.0 && wide[1] >= 52.0, "{} high, {wide:?}", row.h);
    look::wear(look::Settings::default());
}

/// How long she thinks is a slider with a stop for each level the model has, and the level's own word at its end: it changes in its place, and what it is let go at is said once.
#[test]
fn how_long_she_thinks_is_a_slider() {
    let _held = look::hold_worn();
    studio(false);
    for many in [2usize, 3, 5] {
        let words = &["Low", "Medium", "High", "Higher", "All"][..many];
        let mut st = full();
        let thinks = st.models.iter_mut().find(|g| g.label == "Thinking").unwrap();
        thinks.rows = words.iter().enumerate().map(|(n, w)| pages::Model { id: format!("sol/{w}"), name: w.to_string(), line: String::new(), on: n == 1, can: true, title: String::new(), ask: String::new() }).collect();
        let mut rooms = at("model", &st);
        let mut cv = still_frame(&rooms, &st);
        let slide = |rooms: &Rooms| rooms.sheet(&st).put.into_iter().find_map(|q| if let Piece::Slider(s) = q.piece { Some((s, q.y)) } else { None }).expect("it is there");
        let (s, y) = slide(&rooms);
        assert_eq!((s.steps as usize, s.written(s.level).as_str()), (many - 1, "Medium"));
        assert_eq!((0..many).map(|n| s.written(n as f32 / (many - 1) as f32)).collect::<Vec<_>>(), words);
        // pulled to its other end by hand: nothing is said on the way
        let x = |level: f32| s::X + 12.0 + (s::W - 20.0) * level;
        let mut touch = |rooms: &mut Rooms, kind: u16, x: f32| {
            let did = rooms.touch(&st, kind, fp::px(x), fp::px(y + 32.0));
            std::thread::sleep(Duration::from_millis(12));
            rooms.tick(&st);
            rooms.draw(&mut cv, &st, &Fonts::faceplate());
            did
        };
        assert_eq!(touch(&mut rooms, TOUCH_DOWN, x(s.level)), None);
        for n in 1..=12 {
            assert_eq!(touch(&mut rooms, TOUCH_MOVE, x(s.level) - (x(s.level) - x(0.0)) * n as f32 / 10.0), None);
        }
        (0..4).for_each(|_| assert_eq!(touch(&mut rooms, TOUCH_MOVE, x(-0.05)), None));
        assert_eq!(touch(&mut rooms, TOUCH_UP, x(-0.05)), Some(Action::Model("sol/Low".into())));
        // let go where it was, it says nothing at all
        let mut rooms = at("model", &st);
        rooms.draw(&mut cv, &st, &Fonts::faceplate());
        assert_eq!(press(&mut rooms, &st, x(s.level) + 6.0, y + 32.0), None);
    }
    // what was chosen here is so at once, also while her list says what was before
    let mut models = full().models;
    let on = |models: &[pages::Models]| models.iter().flat_map(|g| &g.rows).filter(|m| m.on).map(|m| m.id.clone()).collect::<Vec<_>>();
    assert_eq!(on(&models), ["sol", "sol/medium"]);
    pages::choose(&mut models, "sol/high");
    pages::choose(&mut models, "terra");
    pages::choose(&mut models, "nobody");
    assert_eq!(on(&models), ["terra", "sol/high"]);
    look::wear(look::Settings::default());
}

/// The way of the night that comes again stands there with the hours it has now: it does not go to them from those it had when it went.
#[test]
fn a_night_that_comes_again_is_at_its_hours() {
    let _held = look::hold_worn();
    studio(false);
    let mut st = full();
    (st.night.when, st.night.hours, st.night.sun) = (pages::When::Hours, (22 * 60, 7 * 60), Some((16 * 60 + 3, 8 * 60 + 12)));
    let rooms = at("night", &st);
    let mut cv = Canvas::new(violet::W, violet::H);
    let start = Instant::now();
    let mut n = 0u64;
    let mut picture = |st: &Status, cv: &mut Canvas| {
        n += 1;
        violet::frame::stands_at(Some(start + Duration::from_micros(16_667 * n)));
        rooms.draw(cv, st, &Fonts::faceplate());
    };
    picture(&st, &mut cv);
    st.night.when = pages::When::Never;
    (0..40).for_each(|_| picture(&st, &mut cv));
    st.night.when = pages::When::Sun;
    (0..10).for_each(|_| picture(&st, &mut cv));
    // (where its light is under the horizon, in one line of it: from here to there)
    let y = rooms.sheet(&st).put.iter().find(|q| matches!(q.piece, Piece::Sky(_))).expect("it is there again").y;
    let lit = |cv: &Canvas| { let row = fp::px(y + 64.0) as usize * violet::W; let l: Vec<usize> = (0..violet::W).filter(|x| { let p = cv.px[row + x]; (p >> 16 & 255) as i32 - (p & 255) as i32 > 12 }).collect(); (l[0], l[l.len() - 1]) };
    let soon = lit(&cv);
    (0..60).for_each(|_| picture(&st, &mut cv));
    assert_eq!(soon, lit(&cv));
    violet::frame::stands_at(None);
    look::wear(look::Settings::default());
}

/// A slider follows a finger that goes along it, and what it is let go at is what is asked for.
#[test]
fn a_finger_sets_the_brightness() {
    let _held = look::hold_worn();
    studio(false);
    let st = full();
    let mut rooms = at("display", &st);
    let _ = still_frame(&rooms, &st);
    let sheet = rooms.sheet(&st);
    let q = sheet.put.iter().find(|q| matches!(&q.piece, Piece::Slider(s) if s.key == "brightness")).unwrap();
    let y = fp::px(q.y + 30.0);
    let mut did = rooms.touch(&st, TOUCH_DOWN, fp::px(s::X + s::W * 0.72), y);
    // (it rests before it is let go: one that is thrown goes to the end)
    for x in [0.65f32, 0.5, 0.4, 0.3, 0.3, 0.3, 0.3] {
        std::thread::sleep(Duration::from_millis(25));
        did = rooms.touch(&st, TOUCH_MOVE, fp::px(s::X + s::W * x), y).or(did);
        rooms.tick(&st);
        let _ = still_frame(&rooms, &st);
    }
    did = rooms.touch(&st, TOUCH_UP, fp::px(s::X + s::W * 0.3), y).or(did);
    let Some(Action::Brightness(pct)) = did else { panic!("{did:?}") };
    assert!((24..=36).contains(&pct), "{pct}");
    look::wear(look::Settings::default());
}

/// While only signs move, those parts alone are drawn anew: the picture is the one a whole frame gives.
#[test]
fn a_frame_of_the_signs_alone_is_the_whole_frame() {
    let _held = look::hold_worn();
    for dark in [false, true] {
        studio(dark);
        let st = full();
        for page in ["root", "no-bluetooth"] {
            let mut rooms = self::at(page, &st);
            rest(&mut rooms, &st);
            // (a picture so many milliseconds after it opened: the ring never stands still, and a Mac that is busy takes its time from one to the next)
            let at = |rooms: &mut Rooms, ms: u64| rooms.stands = Some(ms as f64 / 1000.0);
            let far = |a: u32, b: u32| (0..3).any(|c| (a >> (8 * c) & 255).abs_diff(b >> (8 * c) & 255) > 3);
            at(&mut rooms, 100);
            let mut cv = still_frame(&rooms, &st);
            at(&mut rooms, 700);
            let whole = still_frame(&rooms, &st);
            let off = |cv: &Canvas| cv.px.iter().zip(whole.px.iter()).filter(|(a, b)| far(**a, **b)).count();
            let parts = rooms.lively(&st);
            assert!(!parts.is_empty() && off(&cv) > 0, "{page}: something moves");
            for r in parts {
                let clip = cv.clip();
                cv.set_clip(r);
                at(&mut rooms, 700);
                rooms.draw(&mut cv, &st, &Fonts::faceplate());
                cv.set_clip(clip);
            }
            assert_eq!(off(&cv), 0, "{page}, dark {dark}: pixels that a whole frame has otherwise");
        }
    }
    look::wear(look::Settings::default());
}

/// The owner, 28 December: "for closing the keyboard the animation is feeling rigid and not smooth" (canvas 907). The search and the keyboard are one thing: it sets off from its place at the foot with the first of the keys, keeps its distance to
/// them in every picture of coming, going and turning round, and is back with the last. The field for a city comes up from under the glass with them in the same way.
#[test]
fn the_search_and_its_keyboard_are_one_thing_all_the_way() {
    let _held = look::hold_worn();
    studio(false);
    let (st, fonts) = (Status::default(), Fonts::faceplate());
    let mut now = violet::frame::time();
    for city in [false, true] {
        let mut rooms = Rooms::new();
        rooms.find.city = city;
        let mut cv = Canvas::new(violet::W, violet::H);
        // (a city's field is not there at all once its keys have gone)
        let rests = if city { 800.0 + RIDES } else { s::FOOT_Y };
        let place = |rooms: &Rooms| if rooms.find.keys_seen() || !city { rooms.field_y() } else { rests };
        let (mut was, mut went) = (rests, 0.0f32);
        violet::frame::stands_at(Some(now));
        for (up, pictures) in [(true, 9), (false, 6), (true, 40), (false, 40)] {
            rooms.search(up);
            for k in 0..pictures {
                now += Duration::from_micros(16_667);
                violet::frame::stands_at(Some(now));
                rooms.tick(&st);
                rooms.draw(&mut cv, &st, &fonts);
                let y = place(&rooms);
                assert!(!rooms.find.keys_seen() || rooms.find.keys.top() - y == RIDES + s::FOOT_H, "{city} {up} {k}: {y}");
                // (from rest it sets off by a small step, it does not wait for the keys and jump to them; and sent the other way it goes on, slower, and turns: no picture goes by much more or less than the one before)
                assert!((y - was - went).abs() <= 16.0, "{city} {up} {k}: by {went}, and then from {was} to {y}");
                (was, went) = (y, y - was);
            }
            let there = if up { 800.0 - violet::keyboard::HEIGHT - RIDES - s::FOOT_H } else { rests };
            assert!(pictures < 40 || !rooms.find.keys.moving() && (was - there).abs() < 0.01, "{city} {up}: {was} {there}");
        }
    }
    violet::frame::stands_at(None);
    look::wear(look::Settings::default());
}

/// The words one looks for are taken as any others: two taps, typed over, put in; and the space bar leads the caret.
#[test]
fn what_one_looks_for_can_be_taken_and_typed_over() {
    use violet::select::Word;
    let _held = look::hold_worn();
    violet::clip::own("night");
    for dark in [false, true] {
        studio(dark);
        let (st, fonts) = (Status::default(), Fonts::faceplate());
        let mut rooms = Rooms::new();
        rooms.search(true);
        let goes = |rooms: &mut Rooms, ms: u64| {
            let end = Instant::now() + Duration::from_millis(ms);
            let mut cv = Canvas::new(violet::W, violet::H);
            while Instant::now() < end {
                rooms.tick(&st);
                rooms.draw(&mut cv, &st, &fonts);
                std::thread::sleep(Duration::from_millis(8));
            }
            cv
        };
        goes(&mut rooms, 700);
        for c in "dark pages".chars() {
            rooms.key(if c == ' ' { Key::Space } else { Key::Char(c) });
        }
        goes(&mut rooms, 60);
        let tap = |rooms: &mut Rooms, x: f32, y: f32| {
            let at = |v: f32| (v * fp::SCALE) as i32;
            rooms.touch(&st, TOUCH_DOWN, at(x), at(y));
            rooms.touch(&st, TOUCH_UP, at(x), at(y));
        };
        let line = rooms.field_y() + 28.0;
        for _ in 0..2 {
            tap(&mut rooms, s::FLOAT + 48.0 + 50.0, line);
            goes(&mut rooms, 40);
        }
        let cv = goes(&mut rooms, 400);
        assert_eq!(rooms.find.field.taken(&rooms.find.text), "pages");
        shot(&cv, if dark { "search-taken-dark" } else { "search-taken" });
        let (x, y) = rooms.find.field.word_at(Word::Paste).expect("it can be put in");
        tap(&mut rooms, x, y);
        assert_eq!(rooms.find.text, "dark night");
        rooms.key(Key::Back);
        assert_eq!(rooms.find.text, "dark nigh");
        assert!(rooms.typing() && rooms.find.anew, "what is found is looked for anew");
        // its cross is still its own
        tap(&mut rooms, s::FLOAT + OPEN_W - 20.0, line);
        assert!(!rooms.typing());
    }
    look::wear(look::Settings::default());
}

/// An application that somebody took off Home stands first on Apps, is put back with one touch, and has a switch for it like all the others.
#[test]
fn an_app_that_is_not_on_home_is_put_back() {
    let _held = look::hold_worn();
    calm(false);
    let mut st = full();
    let mut rooms = at("apps", &st);
    shot(&still_frame(&rooms, &st), "apps-not-on-home");
    let words = |rooms: &Rooms, st: &Status| -> Vec<String> {
        rooms.sheet(st).put.iter().filter_map(|q| match &q.piece {
            Piece::Label { text, .. } => Some(format!("[{text}]")),
            Piece::Row(r) => Some(r.name.clone()),
            _ => None,
        }).collect()
    };
    assert_eq!(words(&rooms, &st)[..4], ["[Not on Home]", "Maps", "Notes", "[What they may use]"], "Chess is not missed there: it is in the Arcade");
    assert_eq!(tap(&mut rooms, &st, |a| *a == Act::OnHome("notes".into(), true)), Some(Action::OnHome("notes".into(), true)));
    // (as Home answers, and what was switched since)
    st.on_home.as_mut().unwrap().insert("notes".into());
    assert_eq!(words(&rooms, &st)[..3], ["[Not on Home]", "Maps", "[What they may use]"]);
    // it is among the others now, and can be taken off again there
    assert_eq!(tap(&mut rooms, &st, |a| *a == Act::About(Page::App, "notes".into())), Some(Action::App));
    assert_eq!((rooms.page(), rooms.sheet(&st).name.as_str()), (Page::App, "Notes"));
    assert_eq!(tap(&mut rooms, &st, |a| *a == Act::OnHome("notes".into(), false)), Some(Action::OnHome("notes".into(), false)));
    // what one cannot do without has no switch for it
    rooms.back();
    tap(&mut rooms, &st, |a| *a == Act::About(Page::App, "recorder".into()));
    assert!((0..rooms.sheet(&st).put.len()).all(|n| (0..14).all(|i| !matches!(rooms.sheet(&st).act(n, i), Some(Act::OnHome(name, _)) if name == "recorder"))));
    // and one who looks for its name finds it, with the same word
    let found = places::found("notes", &Status { on_home: full().on_home, ..full() });
    assert!(matches!(found.last(), Some(Piece::Row(r)) if r.act == Some(Act::OnHome("notes".into(), true)) && r.line == places::NOT_ON_HOME), "in the search too");
    look::wear(look::Settings::default());
}

/// The city of the clock is typed: what begins so stands over the field, one touch sets it, and the field goes.
#[test]
fn a_city_is_typed_and_chosen() {
    let _held = look::hold_worn();
    calm(false);
    let st = full();
    let mut rooms = at("time", &st);
    shot(&still_frame(&rooms, &st), "city");
    assert_eq!(tap(&mut rooms, &st, |a| *a == Act::AskCity), None);
    rest(&mut rooms, &st);
    assert!(rooms.typing() && rooms.field_y() < s::FOOT_Y - 150.0 && !rooms.root());
    for c in "ber".chars() {
        rooms.key(Key::Typed(c));
    }
    rest(&mut rooms, &st);
    shot(&still_frame(&rooms, &st), "city-found");
    let names: Vec<String> = rooms.results(&st).unwrap().put.iter().filter_map(|q| if let Piece::Row(r) = &q.piece { Some(format!("{}, {}", r.name, r.line)) } else { None }).collect();
    assert_eq!(names, ["Bergen, Norway", "Bern, Switzerland", "Berkeley, California", "Berlin, Germany"], "the best known nearest to the field");
    let berlin = violet::CITIES.iter().position(|c| *c == "Berlin").unwrap();
    assert_eq!(tap(&mut rooms, &st, |a| *a == Act::City(berlin)), Some(Action::City(berlin)));
    rest(&mut rooms, &st);
    assert!(!rooms.typing() && !rooms.finds() && rooms.page() == Page::Time, "the field is gone with the keyboard");
    look::wear(look::Settings::default());
}

/// The SIM card's PIN is typed on figures, and what is typed is seen as dots alone; four are enough, and eight are the most.
#[test]
fn a_sim_card_is_opened_with_its_pin() {
    let _held = look::hold_worn();
    calm(false);
    let st = Status { cell_sim: "pin".into(), ..full() };
    let mut rooms = at("mobile", &st);
    let dots = |rooms: &Rooms| rooms.sheet(&st).put.iter().find_map(|q| if let Piece::Field { text, .. } = &q.piece { Some(text.chars().count()) } else { None });
    for (n, key) in [0usize, 1, 10].into_iter().enumerate() {
        assert_eq!(tap(&mut rooms, &st, |a| *a == Act::Pin(key)), None);
        assert_eq!(dots(&rooms), Some(n + 1));
    }
    assert!((0..12).all(|i| rooms.sheet(&st).act(3, i).is_some() == (i < 11)), "three are not enough");
    tap(&mut rooms, &st, |a| *a == Act::Pin(9));
    tap(&mut rooms, &st, |a| *a == Act::Pin(8));
    tap(&mut rooms, &st, |a| *a == Act::Pin(8));
    shot(&still_frame(&rooms, &st), "pin");
    assert_eq!(tap(&mut rooms, &st, |a| *a == Act::Pin(11)), Some(Action::Pin("1299".into())));
    assert_eq!(dots(&rooms), Some(0), "and it is not kept");
    look::wear(look::Settings::default());
}

/// What is only for somebody who repairs the phone lies behind the version: held, not touched.
#[test]
fn the_version_is_held_for_what_only_a_developer_needs() {
    let _held = look::hold_worn();
    studio(false);
    let st = busy();
    let mut rooms = at("about", &st);
    shot(&still_frame(&rooms, &st), "system");
    let q = rooms.sheet(&st).put.iter().find(|q| matches!(q.piece, Piece::Figure { .. })).map(|q| (fp::px(180.0), fp::px(q.y + 40.0))).unwrap();
    assert_eq!(rooms.touch(&st, TOUCH_DOWN, q.0, q.1).or(rooms.touch(&st, TOUCH_UP, q.0, q.1)), None);
    assert_eq!(rooms.page(), Page::About, "a touch is nothing");
    rooms.touch(&st, TOUCH_DOWN, q.0, q.1);
    let due = rooms.wait().expect("it is waited for");
    assert!(due < Duration::from_secs(1));
    std::thread::sleep(due);
    rooms.tick(&st);
    assert_eq!((rooms.page(), rooms.answered()), (Page::Dev, Some(Action::App)));
    rest(&mut rooms, &st);
    shot(&still_frame(&rooms, &st), "developers");
    look::wear(look::Settings::default());
}

/// The words in the search, and what could stand there, ride with it to the pixel: down with the keyboard, and up again.
#[test]
fn what_stands_in_the_search_rides_with_it() {
    let _held = look::hold_worn();
    studio(false);
    let (st, fonts) = (Status::default(), Fonts::faceplate());
    for text in ["", "dark pages"] {
        let mut rooms = Rooms::new();
        rooms.search(true);
        rooms.find.text = text.into();
        let mut cv = Canvas::new(violet::W, violet::H);
        while rooms.moving() {
            rooms.tick(&st);
            rooms.draw(&mut cv, &st, &fonts);
            std::thread::sleep(Duration::from_millis(4));
        }
        let mut rests = Canvas::new(violet::W, violet::H);
        rooms.draw(&mut rests, &st, &fonts);
        let (left, top) = (s::FLOAT + 48.0, fp::snap(rooms.field_y()));
        // (as wide as the words: behind them stands the caret, which goes with the keyboard)
        let wide = rooms.f.width(s::body(), if text.is_empty() { "Search settings" } else { text }) - 1.0;
        let words = fp::bounds(left, top + 2.0, wide, s::FOOT_H - 4.0);
        let mut seen = 0;
        for up in [false, true] {
            if up { rooms.find.keys.show() } else { rooms.find.keys.hide() }
            while rooms.find.keys.moving() {
                rooms.tick(&st);
                rooms.draw(&mut cv, &st, &fonts);
                let by = fp::px(fp::snap(rooms.field_y())) - fp::px(top);
                assert_eq!(violet::still::differs(&rests, words, &cv, (0, by)), None, "{text:?}, {by} pixels further down");
                seen += by % 2;
                std::thread::sleep(Duration::from_millis(4));
            }
        }
        assert!(seen > 6, "it stood on half points on the way: {seen}");
    }
    look::wear(look::Settings::default());
}

/// What a picture costs, in milliseconds on this machine: the page at rest and in the middle of its way, one of the loop's turns, a box that opens, and the page while it gets dark.
/// `cargo test --release -p settings -- --ignored what_a_picture_costs --nocapture`
#[test]
#[ignore]
fn what_a_picture_costs() {
    let _held = look::hold_worn();
    let fonts = Fonts::faceplate();
    for dark in [false, true] {
        studio(dark);
        let st = full();
        for name in ["root", "display", "home", "agent", "apps", "storage", "battery", "about", "time", "mobile"] {
            let mut rooms = at(name, &st);
            let mut cv = Canvas::new(violet::W, violet::H);
            let mut ms = |rooms: &mut Rooms, n: u32, each: &mut dyn FnMut(&mut Rooms, &mut Canvas)| {
                (0..5).for_each(|_| each(rooms, &mut cv));
                let t = Instant::now();
                (0..n).for_each(|_| each(rooms, &mut cv));
                t.elapsed().as_secs_f64() * 1000.0 / f64::from(n)
            };
            let rests = ms(&mut rooms, 60, &mut |r, cv| r.draw(cv, &st, &fonts));
            let turn = ms(&mut rooms, 60, &mut |r, _| {
                r.tick(&st);
            });
            let max = rooms.sheet(&st).max();
            rooms.stack.last_mut().unwrap().leaf.put(max / 2.0);
            let half = ms(&mut rooms, 60, &mut |r, cv| r.draw(cv, &st, &fonts));
            rooms.stack.last_mut().unwrap().leaf.put(0.0);
            // (something at its head comes and goes for ever: all under it is always on its way)
            let (mut n, other) = (0, Status { offline: true, wifi_off: true, passcode: false, frozen: vec!["tide".into()], cell_enabled: false, ..full() });
            let goes = if matches!(name, "root" | "apps" | "mobile") {
                ms(&mut rooms, 600, &mut |r, cv| {
                    n += 1;
                    let st = if n / 15 % 2 == 0 { &st } else { &other };
                    r.tick(st);
                    r.draw(cv, st, &fonts);
                })
            } else {
                0.0
            };
            println!("{name:>10}{}: at rest {rests:.2}, half way down {half:.2}, a turn of the loop {turn:.3}, while all of it is on its way {goes:.2}", if dark { " dark" } else { "     " });
        }
    }
    look::wear(look::Settings::default());
}

/// Settings › Display, and Dark is touched, as the glass has it with the runtime's own source (runtime/open/turn.rs): while Settings draws its page anew into what is shown nothing of that is seen; then the whole page goes from
/// light to dark, every pixel of it only one way and by a little each time, and at the end it is the page itself. And back to light. (SETTINGS_SHOTS=dir writes every picture.)
#[test]
fn light_turns_into_dark_in_one_movement() {
    use crate::{motion_draw::{Flat, Rect as Part}, turn::{Step, Turn}};
    let _held = look::hold_worn();
    calm(false);
    look::set("reduce", "off");
    violet::device::answers(Some(Box::new(|_| "ok".into())));
    let (st, fonts) = (full(), Fonts::faceplate());
    let mut rooms = at("display", &st);
    let (w, h) = (violet::W, violet::H);
    let mut page = Canvas::new(w, h);
    rooms.draw(&mut page, &st, &fonts);
    let mut glass = page.px.to_vec();
    for dark in [true, false] {
        let (was, mut now) = (page.px.to_vec(), 9_000_000_000u64);
        let mut turn = Turn::of(7, &Flat { px: &page.px, w }, true, false, now).unwrap();
        tap(&mut rooms, &st, |a| *a == Act::Set("appearance", if dark { "dark" } else { "light" }.into()));
        assert_eq!(look::look().settings.dark_appearance(), dark);
        let laid = |turn: &Turn, page: &Canvas, glass: &mut Vec<u32>| glass.chunks_exact_mut(w).enumerate().for_each(|(y, row)| turn.row(y, 0, &Flat { px: &page.px, w }, row));
        // (the check goes from the one to the other in its own time: here it is there)
        let mut own = Canvas::new(w, h);
        for _ in 0..80 {
            rooms.tick(&st);
            rooms.draw(&mut own, &st, &fonts);
            std::thread::sleep(Duration::from_millis(8));
        }
        // (drawn from the top on, and something that lies over it has the glass composed again meanwhile)
        let began = Instant::now();
        for y in [500, 1100, 1600] {
            page.set_clip(Rect::new(0, 0, w as i32, y));
            rooms.draw(&mut page, &st, &fonts);
            page.reset_clip();
            (now += 9_000_000, laid(&turn, &page, &mut glass));
            assert!(turn.step(now) == Step::Nothing && glass == was, "half drawn, and not seen");
        }
        println!("the page anew: {:.1} ms (three times a part of it)", began.elapsed().as_secs_f64() * 1000.0);
        turn.handed(Part { x: 0, y: 0, w: w as i32, h: h as i32 });
        let mut n = 0;
        loop {
            match turn.step(now) {
                Step::Over => break,
                Step::Softens => turn.softened(),
                Step::Nothing => now += 1_000_000,
                Step::Frame { .. } => {
                    let before = glass.clone();
                    laid(&turn, &page, &mut glass);
                    for (i, ((a, b), end)) in before.iter().zip(&glass).zip(page.px.iter()).enumerate() {
                        let [a, b, end] = [*a, *b, *end].map(|c| (c >> 8 & 255) as i32);
                        assert!((b - a).abs() <= 28 && (end - b).abs() <= (end - a).abs() + 1, "picture {n}, {} {}: {a} {b}, on the way to {end}", i % w, i / w);
                    }
                    let mut cv = Canvas::new(w, h);
                    cv.px.copy_from_slice(&glass);
                    shot(&cv, &format!("turn-{}-{n:02}", if dark { "dark" } else { "light" }));
                    n += 1;
                }
            }
        }
        assert!((16..=20).contains(&n), "{n} pictures");
        assert!(glass.iter().zip(page.px.iter()).all(|(a, b)| (0..3).all(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255) <= 8)), "the last step is none");
        glass.copy_from_slice(&page.px);
        rooms.tick(&st);
    }
    violet::device::answers(None);
    look::wear(look::Settings::default());
}

/// For the canvas (1013): KEYBOARD_PAGES=DIR writes the page of the keyboard and the one of its languages, as the phone comes and with French switched on, by day and in the dark.
#[test]
fn pictures_of_the_keyboards_pages() {
    let Ok(dir) = std::env::var("KEYBOARD_PAGES") else { return };
    let _held = look::hold_worn();
    for dark in [false, true] {
        calm(dark);
        for (name, page, tongues) in [("keyboard", "keyboard", vec!["en", "de"]), ("languages", "languages", vec!["en", "de"]), ("french", "languages", vec!["en", "de", "fr"])] {
            let st = Status { tongues, ..full() };
            let cv = still_frame(&at(page, &st), &st);
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/{name}-{}.ppm", if dark { "dark" } else { "light" }), out).expect("a picture");
        }
    }
    look::wear(look::Settings::default());
}

#[test]
fn report_on_system_is_local_details_are_separate_and_clear_asks_first() {
    let _held = look::hold_worn();
    calm(false);
    let details = pages::problem_details(&format!(
        "kind=app sha={} value=65540 commit={} arch=aarch64 log=PASSWORD", "ab".repeat(32), "cd".repeat(20)));
    assert_eq!(details.len(), 10);
    assert!(details.iter().all(|(_, v)| !v.contains("PASSWORD")));
    assert!(pages::problem_details("kind=app sha=private value=99 commit=secret arch=password").is_empty());
    assert_eq!(pages::problem_details("previous=1 arch=aarch64"), [("Earlier session", "Code only".into())]);
    let st = Status { incident: Some("V1-A11".into()), repeats: 2, details, ..full() };
    let mut rooms = at("about", &st);
    tap(&mut rooms, &st, |a| *a == Act::Open(Page::Problems));
    rest(&mut rooms, &st);
    assert_eq!(rooms.page(), Page::Problems);
    shot(&still_frame(&rooms, &st), "report");
    tap(&mut rooms, &st, |a| *a == Act::Open(Page::ProblemDetails));
    rest(&mut rooms, &st);
    assert_eq!(rooms.page(), Page::ProblemDetails);
    shot(&still_frame(&rooms, &st), "report-details");
    let memory = Status { incident: Some("V1-M01".into()), ..st.clone() };
    let mut check = at("problems", &memory);
    tap(&mut check, &memory, |a| *a == Act::Open(Page::Memory));
    rest(&mut check, &memory);
    assert_eq!(check.page(), Page::Memory);
    for yes in [false, true] {
        let mut rooms = at("problems", &st);
        assert_eq!(tap(&mut rooms, &st, |a| *a == Act::AskClearIncident), None);
        rest(&mut rooms, &st);
        assert_eq!(answer(&mut rooms, &st, yes), yes.then_some(Action::ClearIncident));
    }
    look::wear(look::Settings::default());
}

#[test]
fn audio_from_sound_keeps_the_other_picker() {
    let _held = look::hold_worn();
    for dark in [false, true] {
        calm(dark);
        let mut st = full();
        st.audio = pages::Audio::parse("input=1 output=2 mic=1 speaker=1 bluetooth=1");
        assert!(st.audio.unwrap().output_note.contains("Bluetooth"));
        let mut rooms = Rooms::new();
        for page in [Page::Sound, Page::Audio] {
            assert_eq!(tap(&mut rooms, &st, |a| *a == Act::Open(page)), Some(Action::App));
            rest(&mut rooms, &st);
            assert_eq!(rooms.page(), page);
        }
        for (key, i, expected) in [("audioInput", 2, Action::Audio(2, 2)), ("audioOutput", 1, Action::Audio(1, 1))] {
            assert_eq!(tap(&mut rooms, &st, |a| *a == Act::Choose(key, i)), Some(expected));
            rest(&mut rooms, &st);
        }
    }
    look::wear(look::Settings::default());
}

#[test]
fn night_light_from_display() {
    let _held = look::hold_worn();
    for dark in [false, true] {
        calm(dark);
        let mut st = full();
        st.night.on = false;
        let mut rooms = Rooms::new();
        for page in [Page::Display, Page::Night] {
            assert_eq!(tap(&mut rooms, &st, |a| *a == Act::Open(page)), Some(Action::App));
            rest(&mut rooms, &st);
            assert_eq!(rooms.page(), page);
        }
        for (act, key) in [(Act::Night(true), "nightLight"), (Act::NightPause(true), "nightPause"), (Act::NightAdaptive(true), "nightAdaptive")] {
            assert_eq!(tap(&mut rooms, &st, |a| *a == act), Some(Action::NightSetting(key, "1".into())));
            rest(&mut rooms, &st);
        }
    }
    look::wear(look::Settings::default());
}

#[test]
fn developer_games_ask_before_enabling_and_revoke_immediately() {
    let _held = look::hold_worn();
    calm(false);
    let token = "ab".repeat(32);
    let mut st = Status { game_trust: format!("offer {token}"), ..full() };
    let row = |a: &Act| matches!(a, Act::GameTrust(_));
    for yes in [false, true] {
        let mut rooms = at("mac", &st);
        assert_eq!(tap(&mut rooms, &st, row), None);
        rest(&mut rooms, &st);
        assert!(rooms.dialog.is_some());
        assert_eq!(answer(&mut rooms, &st, yes), yes.then(|| Action::GameTrust(Some(token.clone()))));
    }
    st.game_trust = "on".into();
    let mut rooms = at("mac", &st);
    assert_eq!(tap(&mut rooms, &st, row), Some(Action::GameTrust(None)));
    look::wear(look::Settings::default());
}
