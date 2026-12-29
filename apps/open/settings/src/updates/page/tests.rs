use super::*;
use crate::faceplate::rooms::tests::{shot, studio};
use violet::faceplate::look;

fn drawn(app: &App) -> Canvas {
    let mut c = Canvas::new(violet::W, violet::H);
    app.draw(&mut c, &Fonts::faceplate());
    c
}
fn app(phase: Phase) -> App {
    let mut a = App::new();
    *a.phase.lock().unwrap() = phase;
    (a.system, a.target) = (Some(20), Some(21));
    a
}
/// The words of its boxes and keys, top to bottom.
fn words(app: &App) -> Vec<String> {
    app.pieces()
        .into_iter()
        .filter_map(|p| match p {
            Piece::Row(r) if r.value.is_empty() => Some(r.name),
            Piece::Row(r) => Some(format!("{}: {}", r.name, r.value)),
            Piece::Key { word, .. } => Some(format!("[{word}]")),
            Piece::Figure { value, line, .. } | Piece::Scene { name: value, line, .. } => Some(format!("{value}: {line}")),
            _ => None,
        })
        .collect()
}

#[test]
fn the_page_says_where_the_phone_stands() {
    let _held = look::hold_worn();
    let server = URL.is_some();
    for dark in [false, true] {
        studio(dark);
        let name = |n: &str| format!("up-{n}{}", if dark { "-dark" } else { "" });
        let check = if server { vec!["[Look for a newer one]".to_string()] } else { vec![] };
        let with = |first: &str| [vec![first.to_string()], check.clone()].concat();
        let idle = app(Phase::Idle);
        let says = if server { "Violet 20: It runs on this phone" } else { "Violet 20: New versions come from your Mac" };
        assert_eq!(words(&idle), with(says));
        shot(&drawn(&idle), &name("idle"));
        assert_eq!(words(&app(Phase::UpToDate(20))), with("Violet 20: There is no newer one"));
        let found = app(Phase::Found(21, 48_100_000));
        assert_eq!(words(&found), ["Violet 21: 48 MB, and it restarts once", "[Install and restart]"]);
        shot(&drawn(&found), &name("found"));
        // Home was told of a newer one: it stands there without a look
        assert_eq!(words(&App { newest: Some(21), ..app(Phase::Idle) }), ["Violet 21: It restarts once", "[Install and restart]"]);
        assert_eq!(words(&App { newest: Some(20), ..app(Phase::Idle) }), with(says));
        let busy = app(Phase::Downloading { done: 1, total: 2 });
        assert_eq!(words(&busy), ["Installing Violet 21: 40%\nYou can use the phone meanwhile."]);
        shot(&drawn(&busy), &name("installing"));
        assert_eq!(words(&app(Phase::Ready(21))), ["Violet 21: It is in place, and begins with a restart", "[Restart]"]);
        shot(&drawn(&app(Phase::Ready(21))), &name("ready"));
        let failed = app(Phase::Failed(INTERRUPTED_MSG.into()));
        assert_eq!(words(&failed), with(says));
        shot(&drawn(&failed), &name("failed"));
        // the Mac's: one that is being installed, and one that runs
        let mut mac = app(Phase::Idle);
        mac.offer = Offer::read("os|building|62|Yellow~Music~Card");
        assert!(words(&mac)[0].starts_with("Building Yellow Music Card: 62%"));
        shot(&drawn(&mac), &name("building"));
        let mut mine = app(Phase::Idle);
        mine.custom_build = CustomBuild::parse_setting("Studio~Mac|My~system|b");
        mine.can_back = true;
        assert!(words(&mine).ends_with(&["My system: Studio Mac".to_string(), "Go back to the version from before".into()]) || server);
        shot(&drawn(&mine), &name("mine"));
        for (runs_well, name_of) in [(false, "starting"), (true, "trial")] {
            let trial = App { trying: Some(runs_well), ..app(Phase::Idle) };
            assert_eq!(words(&trial).len(), if runs_well { 3 } else { 1 }, "kept or left once it is known to run well");
            shot(&drawn(&trial), &name(name_of));
        }
    }
    look::wear(look::Settings::default());
}

/// While a system is installed Violet's dots put the phone together. All that moves is where the page says so; it has every picture of the panel only while something flies, and it is
/// gone with the work.
#[test]
fn the_phone_is_put_together_while_it_is_installed() {
    let _held = look::hold_worn();
    studio(false);
    let mut busy = app(Phase::Downloading { done: 5, total: 100 });
    busy.tick_studio();
    assert!(busy.flies(), "her ring comes, in front of somebody");
    let mut was = drawn(&busy);
    let far = |a: &App| a.made.get().map(|m| m.borrow().far());
    let (mut flew, mut lived) = (0, 0);
    for n in 0..1500 {
        let share = if n < 120 { 0.04 } else { 0.72 };
        busy.made(share).borrow_mut().step(share, Stands::Goes, 1.0 / 60.0);
        if busy.flies() { flew += 1 } else { lived += 1 }
        if n % 20 == 0 {
            let (parts, is) = (busy.lively(), drawn(&busy));
            assert_eq!(parts.len(), 1);
            for (i, _) in was.px.iter().zip(is.px.iter()).enumerate().filter(|(_, (a, b))| a != b) {
                assert!(parts[0].contains((i % violet::W) as i32, (i / violet::W) as i32), "{n}: what moved there is not drawn again");
            }
            was = is;
        }
    }
    assert!(flew > 300 && lived > 200 && !busy.flies(), "{flew} pictures of something that flies, and {lived} of what only lives");
    assert!(far(&busy).is_some_and(|f| (f - 0.72).abs() < 0.01));
    shot(&was, "up-made");
    // it is in its place: it closes, and is the phone; what one can do stands under it, and nothing moves any more
    *busy.phase.lock().unwrap() = Phase::Ready(21);
    // The preceding animation uses simulated 1/60 s steps. Do not consume
    // its machine-dependent rendering time as one extra completion frame.
    busy.grew = std::time::Instant::now();
    busy.tick_studio();
    let made = || busy.made.get().unwrap().borrow_mut();
    let mut n = 0;
    while made().moves() != Moves::Still {
        is_done(&mut made(), 1.0 / 60.0);
        n += 1;
        assert!(n < 300, "it comes to rest");
        if n % 20 == 0 {
            shot(&drawn(&busy), &format!("up-done-{:02}", n / 20));
        }
    }
    let assembled = made().is_it().is_some();
    let regions = busy.lively();
    let flies = busy.flies();
    assert!(n > 100 && assembled && regions.is_empty() && !flies,
            "frames={n}, assembled={assembled}, regions={regions:?}, flies={flies}");
    assert_eq!(words(&busy), ["Violet 21: It is in place, and begins with a restart", "[Restart]"]);
    // and with the page left or another thing to say it is gone
    *busy.phase.lock().unwrap() = Phase::UpToDate(21);
    busy.tick_studio();
    assert!(far(&busy).is_none());
    look::wear(look::Settings::default());
}

/// What the Mac's agent says is read as far as it is about a whole system on its way.
#[test]
fn a_system_from_the_mac_is_told_from_everything_else() {
    for (raw, is) in [("os|installing|45|Night", true), ("os|building|0|Night", true), ("os|verifying|101|Night", true), ("app|installing|45|Night", false), ("os|ready|0|Night", false), ("os|installing|45|-", false), ("-", false), ("", false)] {
        assert_eq!(Offer::read(raw).is_some(), is, "{raw}");
    }
    assert_eq!(Offer::read("os|verifying|101|Night"), None.or(Offer::read("os|installing|100|Night")));
}

/// Restarting is what was asked for, installing asks first, and nothing happens on Cancel.
#[test]
fn installing_asks_first() {
    let _held = look::hold_worn();
    studio(false);
    let mut a = app(Phase::Found(21, 48_100_000));
    let _ = drawn(&a);
    let sheet = a.sheet();
    let q = sheet.put.iter().find(|q| matches!(q.piece, Piece::Key { .. })).unwrap();
    let at = (360, ((q.y + q.h / 2.0) * violet::faceplate::SCALE) as i32);
    a.touch(TOUCH_DOWN, at.0, at.1, 0);
    a.touch(TOUCH_UP, at.0, at.1, 0);
    std::thread::sleep(violet::faceplate::scroll::FLASH + std::time::Duration::from_millis(5));
    a.tick_studio();
    assert!(a.pages.asks() && a.asked == Some(Act::AskInstall) && !a.installs);
    look::wear(look::Settings::default());
}

#[test]
fn a_look_at_the_feed_finds_what_is_newer() {
    let feed = |version| Feed { board: "play".into(), version, bundle_url: "https://x/y.vota".into(), bundle_size: 48_000_512, manifest: [0; 512] };
    assert_eq!(judge(&feed(21), Some(20), false), Phase::Found(21, 48_000_512));
    assert_eq!(judge(&feed(20), Some(20), false), Phase::UpToDate(20));
    assert_eq!(judge(&feed(20), Some(20), true), Phase::Found(20, 48_000_512), "the official one over the Mac's");
    assert_eq!(judge(&feed(19), Some(20), true), Phase::UpToDate(20), "never an older one");
    assert_eq!(judge(&feed(21), None, false), Phase::Found(21, 48_000_512));
}
