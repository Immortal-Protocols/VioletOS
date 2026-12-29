//! The pages of the App Store under a finger, and as pictures: STORE_PREVIEW=DIR cargo test -p store preview draws every page into
//! DIR/out, and every movement frame by frame into DIR/film (DIR/search.json as GitHub answers the topic, DIR/p/KEY.png the
//! pictures there are). ONLY=my,40 draws those whose names begin so; CLOCK=1 says how long the slowest frames of each took.
use crate::catalogue;
use crate::front::{version, Ask, Front, Hit, Own, Page, Scr, HIDES};
use crate::github::InstallStage;
use crate::looks::{self, About, Fork};
use crate::made::{Copy, Figures, Release, Why};
use crate::shelf::{App, KINDS};
use crate::show::Show;
use crate::Store;
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use violet::{
    device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{look::{hold_worn, settings_from, wear}, spring::Motion, studio as st, Typography},
    keyboard::Key,
    shop::{
        arrival::{Arrival, Goal},
        page::{self, El, Trail, TWO},
        parts::Says,
        pics::{self, Picture},
        product::From,
    },
    Canvas, Fonts,
};

const ME: &str = "Leanderlorenzo";

/// A store as small as one can be that has everything: its owner's own in it and beside it, others', and what is part of Violet.
fn world() -> Store {
    let item = |full: &str, said: &str, day: u32, topics: &str| {
        let (owner, name) = full.split_once('/').unwrap();
        format!("{{\"full_name\":\"{full}\",\"name\":\"{name}\",\"owner\":{{\"login\":\"{owner}\"}},\"description\":\"{said}\",\"stargazers_count\":3,\"forks_count\":1,\"created_at\":\"2026-12-{day:02}T10:00:00Z\",\"pushed_at\":\"2026-12-{day:02}T10:00:00Z\",\"default_branch\":\"main\",\"topics\":[{topics}]}}")
    };
    let mut all = vec![
        item("Leanderlorenzo/violetos-dead-west", "Dead West · Native VioletOS game. Fight through waves in the West.", 20, "\"game\""),
        item("Leanderlorenzo/violetos-dead-air", "Dead Air · Native VioletOS game. One torch, one way down.", 21, "\"game\""),
        item("wonderdawg/violetos-dunes", "Dunes for VioletOS. A game in the sand.", 19, "\"game\""),
        item("klarus/violetos-capta", "Capta for VioletOS: capture everything, next actions by context.", 18, ""),
        item("Leanderlorenzo/violetos-typewriter", "Typewriter for VioletOS. Paper, ribbon and a bell.", 12, ""),
        item("nskpaun/violetos-synth", "Synth for VioletOS. Two waves and a filter.", 11, ""),
        item("nskpaun/violetos-atlas", "Atlas for VioletOS. Where things are in the world.", 10, ""),
    ];
    all.extend((1..9).map(|n| item(&format!("wonderdawg/violetos-puzzle-{n}"), &format!("Puzzle {n} for VioletOS. A puzzle."), n, "\"game\"")));
    let mut store = Store::new();
    store.remote = crate::github::parse_search_json(format!("{{\"items\":[{}]}}", all.join(",")).as_bytes()).unwrap();
    store.entries = catalogue::build_with_state(
        "chess\tChess\ndead-west\tDead West\ncapta\tCapta\nrounds\tRounds\n",
        "@chess\ncaps:\n",
        ".free\t9000000\t\ndead-west\t900000\tDead West\ncapta\t700000\tCapta\nrounds\t300000\tRounds\n",
        &store.remote,
    );
    store
}

/// It with nothing moving by itself, on the page it begins with.
fn front<'a>(store: &'a mut Store, f: &Typography) -> Front<'a> {
    let mut app = Front::new(store);
    app.me = ME.into();
    app.still = true;
    app.fit(f);
    app
}
fn key_of(app: &Front, name: &str) -> String {
    app.apps.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("no {name}")).key.clone()
}
fn no(app: &Front, name: &str) -> u16 {
    app.no(app.apps.iter().find(|a| a.name == name).unwrap())
}
/// A finger goes down at the first place, over the others, each a frame after the one before, and lifts at the last.
fn finger(app: &mut Front, f: &Typography, path: &[(f32, f32)]) -> Option<Ask> {
    let at = |i: usize| i as u64 * 16_667 + 1_000;
    let (x, y) = path[0];
    assert_eq!(app.touch(f, TOUCH_DOWN, x, y, at(0)), None);
    for (i, (x, y)) in path.iter().enumerate().skip(1) {
        assert_eq!(app.touch(f, TOUCH_MOVE, *x, *y, at(i)), None);
    }
    let (x, y) = path[path.len() - 1];
    app.touch(f, TOUCH_UP, x, y, at(path.len()))
}
fn tap(app: &mut Front, f: &Typography, x: f32, y: f32) -> Option<Ask> {
    finger(app, f, &[(x, y)])
}
/// The words of a page, a row or a line each; figures that stand beside each other are one line.
fn words(page: &Page) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut beside = false;
    for put in &page.put {
        if let El::Figure(n, w) = &put.el {
            match out.last_mut().filter(|_| beside) {
                Some(line) => *line += &format!(", {n} {w}"),
                None => out.push(format!("{n} {w}")),
            }
            beside = true;
            continue;
        }
        beside = false;
        match &put.el {
            El::Title(t) | El::Sub(t) | El::Centre(t, _) => out.push(t.clone()),
            El::Big(n, unit) => out.push(format!("{n}{unit}")),
            El::Phone { first, second, .. } if !first.is_empty() => out.push(format!("{first} {second}")),
            El::Row { first, second, trail, .. } => out.push(format!("{first} | {second}{}", if let Trail::Pill(word, _) = trail { format!(" | {word}") } else { String::new() })),
            El::Key { says, .. } => out.push(format!("[{}]", says.word)),
            El::Arrival(arrival, _) => out.push(format!("[{}]", arrival.says().word)),
            El::Text(lines, _) => out.push(lines.join(" ")),
            El::Figures(all) => out.push(all.iter().map(|(n, w)| format!("{n} {w}")).collect::<Vec<_>>().join(", ")),
            El::Own(Own::Mine(it)) => out.push(format!("{} | {}{}", it.name, it.line, if it.got.is_empty() { String::new() } else { format!(" | {}", it.got) })),
            El::Own(Own::Signed { sign, name, .. }) => out.push(format!("({sign}) {name}")),
            El::Line { name, value, leads } => out.push(format!("{name}: {value}{}", if *leads { " >" } else { "" })),
            El::Version(row) => out.push(format!("{}{} | {} | {}{}", row.name, if row.here { " *" } else { "" }, row.day, row.got, if row.there > 0.0 { format!(" | {}", row.news.join(" ")) } else { String::new() })),
            El::Bring(key) => out.push(format!("({})", key.word)),
            El::Own(Own::Pill(word)) => out.push(format!("({word})")),
            El::Own(Own::Black(word)) => out.push(format!("({word}, black)")),
            El::Own(Own::Write { .. }) => out.push("the field".into()),
            El::Own(Own::Under(_, what)) => out.push(match &**what {
                Own::Found(it) => format!("{} | {}", it.name, it.second),
                Own::Pill(word) => format!("({word})"),
                Own::Black(word) => format!("({word}, black)"),
                Own::Share(share) => format!("{:.0}%", share * 100.0),
                Own::Says(why) => (*why).into(),
                _ => String::new(),
            }),
            _ => {}
        }
    }
    // (what stands at the foot of the glass, whatever scrolls)
    if let Some((El::Key { says, .. }, _)) = &page.foot {
        out.push(format!("[{}] at the foot", says.word));
    }
    out
}
fn said(app: &Front, f: &Typography) -> Vec<String> {
    words(&app.page(f, app.scr()))
}
fn phones(page: &Page) -> Vec<(f32, f32, String)> {
    page.put.iter().filter_map(|p| if let El::Phone { first, .. } = &p.el { Some((p.x, p.y, first.clone())) } else { None }).collect()
}
fn figures(downloads: &[u64], days: &[(i64, u64)]) -> Figures {
    let releases = downloads.iter().enumerate().map(|(i, n)| Release { tag: format!("v1.{}", downloads.len() - 1 - i), at: 1_797_753_600 - i as i64 * 86_400, downloads: *n, ..Release::default() }).collect();
    Figures { releases, size: if downloads.is_empty() { 0 } else { 1_400_000 }, days: days.to_vec(), ..Figures::default() }
}

#[test]
fn the_first_page_is_whole_phones_two_in_a_row_and_a_category_each() {
    let (mut store, f) = (world(), Typography::load());
    let app = front(&mut store, &f);
    assert_eq!((app.first(), app.shop.goal()), (Scr::Kind(0), 0), "Games the first time");
    let all: Vec<Vec<String>> = (0..KINDS.len()).map(|k| phones(&app.page(&f, Scr::Kind(k as u8))).into_iter().map(|p| p.2).collect()).collect();
    assert_eq!(all[0][..4], ["Dead Air", "Dead West", "Dunes", "Puzzle 8"], "the newest first");
    assert_eq!((all[1].clone(), all[2].clone(), all[3].clone()), (vec!["Capta".to_string(), "Typewriter".into()], vec!["Synth".into()], vec!["Atlas".into()]));
    let page = app.page(&f, Scr::Kind(0));
    let at = phones(&page);
    for row in at.chunks(2) {
        assert!(row.iter().all(|p| p.1 == row[0].1) && row.iter().enumerate().all(|(i, p)| p.0 == 16.0 + 174.0 * i as f32), "{row:?}");
    }
    assert!(page.put.iter().filter(|p| matches!(p.el, El::Phone { .. })).all(|p| p.w == TWO));
    assert!(at.windows(3).all(|w| w[0].1 != w[2].1), "never three beside each other");
    assert!(words(&page).contains(&"Dead Air @Leanderlorenzo".to_string()), "a name, and who made it");
}

#[test]
fn a_finger_pushes_the_page_to_the_next_category() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    app.shop.lists[0].set(120.0);
    // one to one, from where it was known that it goes to the side; the white tile stands where the page does
    assert_eq!(app.touch(&f, TOUCH_DOWN, 300.0, 400.0, 1_000), None);
    app.touch(&f, TOUCH_MOVE, 294.0, 401.0, 17_000);
    assert_eq!(app.shop.at(), 0.0);
    app.touch(&f, TOUCH_MOVE, 280.0, 402.0, 33_000);
    let from = app.shop.at();
    app.touch(&f, TOUCH_MOVE, 208.0, 430.0, 50_000);
    assert!((app.shop.at() - from - 0.2).abs() < 1e-4 && app.shop.held());
    assert!((app.bar(0.0, 0.0).kind.mid - violet::shop::selector::place(&app.words[0].places, app.shop.at()).0).abs() < 0.01);
    assert_eq!(app.shop.lists[0].offset(), 120.0, "it does not scroll meanwhile");
    app.touch(&f, TOUCH_MOVE, 90.0, 430.0, 66_000);
    app.touch(&f, TOUCH_UP, 90.0, 430.0, 200_000);
    assert_eq!((app.scr(), app.shop.goal()), (Scr::Kind(1), 1));
    // back again: each is where it was left
    finger(&mut app, &f, &[(60.0, 400.0), (120.0, 400.0), (200.0, 400.0), (290.0, 400.0)]);
    assert_eq!((app.scr(), app.list_ref().offset()), (Scr::Kind(0), 120.0));
    // before the first there is nothing
    finger(&mut app, &f, &[(60.0, 400.0), (120.0, 400.0), (330.0, 400.0)]);
    assert_eq!(app.scr(), Scr::Kind(0));
    // what begins at the sides of the screen is Back's and Violet's, and what goes down scrolls
    for path in [[(12.0, 400.0), (120.0, 400.0), (300.0, 400.0)], [(348.0, 400.0), (200.0, 400.0), (60.0, 400.0)], [(180.0, 500.0), (184.0, 440.0), (60.0, 430.0)]] {
        finger(&mut app, &f, &path);
        assert_eq!((app.scr(), app.shop.at()), (Scr::Kind(0), 0.0), "{path:?}");
    }
}

/// Where the words of the bar at the foot stand, wherever the page over it is; and its glass, as far from its end as the cross is from the other.
const WORDS: [f32; 4] = [102.0, 173.0, 240.0, 308.0];
const LINE: f32 = 756.0;
const GLASS: f32 = 44.0;
const CROSS: f32 = 316.0;

#[test]
fn a_word_in_the_bar_leads_there_and_its_white_tile_can_be_held() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    for kind in [3, 1, 0, 2] {
        assert_eq!(tap(&mut app, &f, WORDS[kind], LINE), None);
        assert_eq!((app.scr(), app.shop.at()), (Scr::Kind(kind as u8), kind as f32));
    }
    // the one that is open leads to its top
    tap(&mut app, &f, WORDS[0], LINE);
    app.shop.list().set(200.0);
    assert_eq!(tap(&mut app, &f, WORDS[0], LINE), Some(Ask::Glide(0.0)));
    app.shop.list().set(0.0);
    // held, the page goes with it
    app.touch(&f, TOUCH_DOWN, WORDS[0] + 5.0, LINE, 1_000);
    // (six points behind it, as many as it took to know that it goes to the side; it is stepped with every picture)
    app.touch(&f, TOUCH_MOVE, (WORDS[1] + WORDS[2]) / 2.0 + 5.0 + 6.0, LINE, 17_000);
    app.whites_go_on(Instant::now());
    assert!((app.shop.at() - 1.5).abs() < 0.03, "{}", app.shop.at());
    app.touch(&f, TOUCH_MOVE, WORDS[2] + 20.0, LINE, 33_000);
    app.touch(&f, TOUCH_UP, WORDS[2] + 20.0, LINE, 50_000);
    assert_eq!(app.scr(), Scr::Kind(2));
}

/// (The owner, 28 December: "the selector should also have some animation and feedback".) A finger in the bar has the white shape: it comes from where it is, goes one to one with the finger, no larger than it was, and only the bar is drawn for
/// that, which is what all of it would be. The page of the word it is let go on comes then. Taken by a finger that came down on it, it takes the pages along. Off the bar nothing is chosen.
#[test]
fn a_finger_takes_the_white_shape_along_the_bar() {
    let _held = hold_worn();
    let (mut store, f, fonts) = (world(), Typography::load(), Fonts::faceplate());
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.stand();
    let mid = |s: &Stage| s.app.bar(0.0, 0.0).kind;
    s.touch(TOUCH_DOWN, WORDS[2], LINE);
    let mut high = 0;
    for k in 0..30 {
        high = high.max(s.go(16));
        assert!(is_whole(&mut s), "{k}: a part is what all of it is");
    }
    assert!((mid(&s).mid - WORDS[2]).abs() < 0.5 && mid(&s).pressed > 0.98 && s.app.shop.at() == 0.0, "{:?}", mid(&s));
    assert!((1..=180).contains(&high), "only the bar is drawn: {high} rows");
    for k in 1..=17 {
        s.touch(TOUCH_MOVE, WORDS[2] + 4.0 * k as f32, LINE - 1.0);
        s.go(16);
        assert!((mid(&s).mid - WORDS[2] - 4.0 * k as f32).abs() < 1.0, "one to one: {k} {:?}", mid(&s));
        assert!(is_whole(&mut s), "{k}");
    }
    s.touch(TOUCH_UP, WORDS[3], LINE);
    assert_eq!(s.app.shop.goal(), 3);
    s.settles();
    assert!((mid(&s).mid - WORDS[3]).abs() < 0.6 && mid(&s).pressed == 0.0 && s.app.shop.at() == 3.0 && is_whole(&mut s));
    // off the bar it goes home, and comes back; let go there, nothing was chosen
    s.touch(TOUCH_DOWN, WORDS[1], LINE);
    s.go(16);
    s.touch(TOUCH_MOVE, WORDS[1], LINE - 90.0);
    (0..40).for_each(|_| drop(s.go(16)));
    assert!((mid(&s).mid - WORDS[3]).abs() < 0.6);
    s.touch(TOUCH_UP, WORDS[1], LINE - 90.0);
    s.settles();
    assert_eq!((s.app.shop.goal(), s.app.shop.at()), (3, 3.0));
    // held itself, the pages go with it, and nothing leaps as they begin to
    s.touch(TOUCH_DOWN, WORDS[3], LINE);
    s.go(16);
    let mut was = s.app.shop.at();
    for k in 1..=34 {
        s.touch(TOUCH_MOVE, WORDS[3] - 2.0 * k as f32, LINE);
        s.go(16);
        let now = s.app.shop.at();
        assert!((was - now).abs() < 0.05, "{k}: {was} {now}");
        was = now;
    }
    assert!((was - 2.09).abs() < 0.06, "{was}");
    s.touch(TOUCH_UP, WORDS[3] - 68.0, LINE);
    s.settles();
    assert_eq!((s.app.shop.goal(), s.app.shop.at()), (2, 2.0));
    // pushed by its page it goes with that
    s.goes(300.0, 400.0, -120.0, 2.0);
    let at = s.app.shop.at();
    assert!(at > 2.1 && (mid(&s).mid - violet::shop::selector::place(&s.app.words[0].places, at).0).abs() < 0.5, "{at} {:?}", mid(&s));
    s.touch(TOUCH_UP, 180.0, 402.0);
    s.settles();
    assert!((mid(&s).mid - WORDS[3]).abs() < 0.6 && is_whole(&mut s));
}

/// The pictures of its bar that the OS Store brings, one for each way it is dressed (tools/osstore_pictures.py): STORE_BARS=DIR writes DIR/bargrey.ppm, barink.ppm, barbare.ppm, 720 by 1600.
#[test]
fn what_the_os_store_shows() {
    let Ok(dir) = std::env::var("STORE_BARS") else { return };
    let _held = hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::faceplate());
    // (light and dark ones, and none of them full of small things: they are pictures in a picture)
    let of = |(n, (id, name, line, by)): (usize, &(&str, &str, &str, &str))| {
        format!("{{\"full_name\":\"{by}/violetos-{id}\",\"name\":\"violetos-{id}\",\"owner\":{{\"login\":\"{by}\"}},\"description\":\"{name} for VioletOS. {line}\",\"stargazers_count\":3,\"forks_count\":0,\"created_at\":\"2026-12-{:02}T10:00:00Z\",\"pushed_at\":\"2026-12-20T10:00:00Z\",\"default_branch\":\"main\",\"topics\":[\"game\"]}}", 20 - n)
    };
    let all = [("moonlander", "Moon Lander", "Land softly.", "wonderdawg"), ("orbit", "Orbit", "One touch turns you.", "wonderdawg"), ("hypernova", "Hypernova", "Outlast a star.", "wonderdawg"), ("meld", "Meld", "Two become one.", "Leanderlorenzo")].iter().enumerate().map(of).collect::<Vec<_>>().join(",");
    for dress in ["grey", "ink", "bare"] {
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), (violet::shop::bar::KEY, dress)]));
        let mut store = world();
        store.remote = crate::github::parse_search_json(format!("{{\"items\":[{all}]}}").as_bytes()).unwrap();
        store.entries = catalogue::build_with_state("", "", ".free\t9000000\t\n", &store.remote);
        let mut s = Stage::new(&mut store, &f, &fonts);
        for (key, id) in s.app.apps.iter().map(|a| (a.key.clone(), a.id.clone())).collect::<Vec<_>>() {
            if let Some(px) = looks::picture(&id) {
                s.app.pics.insert(key, violet::shop::pics::Picture::ready(px));
            }
        }
        s.app.since -= Duration::from_secs(9);
        s.stand();
        let mut out = format!("P6 {} {} 255\n", s.c.w, s.c.h).into_bytes();
        out.extend(s.c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/bar{dress}.ppm"), out).unwrap();
    }
}

/// The round keys at the head are the page's: that can be taken along from them, and nothing was pressed then. The bar is not: a finger that goes up or down on it moves nothing.
#[test]
fn the_page_can_be_pulled_by_what_stands_at_its_head() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    for (x, y, goes) in [(34.0, 66.0, true), (326.0, 66.0, true), (180.0, 66.0, true), (WORDS[3], LINE, false), (WORDS[0], LINE, false), (GLASS, LINE, false)] {
        app.shop.list().set(0.0);
        finger(&mut app, &f, &[(x, y), (x, y - 20.0), (x, y - 80.0)]);
        assert_eq!(app.shop.list_ref().offset() > 30.0, goes, "{x}: {}", app.shop.list_ref().offset());
        assert_eq!((app.scr(), app.find.open, app.pressed), (Scr::Kind(0), false, None), "{x}");
        app.shop.list().cancel(Instant::now());
    }
    // a thumb goes up in a bow: that is up, and not the category beside this one; and a finger that stops a page that runs has that page
    app.shop.list().set(0.0);
    finger(&mut app, &f, &[(250.0, 600.0), (238.0, 592.0), (214.0, 570.0), (190.0, 530.0)]);
    assert!(app.shop.list_ref().offset() > 40.0 && app.shop.at() == 0.0, "{} {}", app.shop.list_ref().offset(), app.shop.at());
}

/// (The owner, 28 December: "First of all I dont like the category switches and everyhtign beign sticky like thaht".) The name and the round keys go with what scrolls, dot for dot as it does, and are there again at the top; the bar at
/// the foot stands where it is. And each category is where it was left: nothing of one goes over into the next.
#[test]
fn nothing_sticks_at_the_head_and_each_category_keeps_its_place() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.since -= Duration::from_secs(5);
    let first = |app: &Front| phones(&app.page(&f, app.scr()))[0].1 - 4.0 - app.list_ref().offset();
    assert_eq!(first(&s.app), 112.0, "24 under the round keys");
    let at = |s: &mut Stage, off: f32| {
        s.app.shop.list().set(off);
        s.show.dirty = true;
        s.go(16);
        let mut c = Canvas::new(violet::W, violet::H);
        c.copy_rows(&s.c, 0, violet::H as i32);
        c
    };
    let top = at(&mut s, 0.0);
    // (clear of both soft edges, and of the bar)
    let (low, foot) = (2 * 62, 2 * 676);
    for off in [0.5, 6.0, 30.0, 61.0, 88.0, 200.5, 433.0, 61.0, 6.0] {
        let (now, up) = (at(&mut s, off), (off * 2.0) as usize);
        for y in (low..foot - up).step_by(5) {
            assert!(now.px[y * violet::W..(y + 1) * violet::W] == top.px[(y + up) * violet::W..(y + up + 1) * violet::W], "{off} down, row {y}: one piece with the page");
        }
        let bar = |c: &Canvas| violet::still::cut(c, st::rect(40.0, 726.0, 280.0, 60.0));
        assert!(bar(&now) == bar(&top), "{off}: the bar stands");
    }
    at(&mut s, 700.0);
    s.app.shop.lists[1].set(0.0);
    s.app.turn_to(&f, 1);
    s.settles();
    assert_eq!((s.app.shop.lists[0].offset(), s.app.list_ref().offset(), first(&s.app)), (700.0, 0.0, 112.0));
    s.app.turn_to(&f, 0);
    s.settles();
    assert_eq!(s.app.list_ref().offset(), 700.0);
}

/// Between two pages that have the head it is there once, and stands. (Where it has gone from one of them it comes and goes with the other: `a_category_goes_softly_out_of_sight…` holds every row to that.)
#[test]
fn the_head_stands_between_two_pages_that_have_it() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.since -= Duration::from_secs(5);
    s.show.dirty = true;
    s.go(16);
    let head = |s: &Stage| violet::still::cut(&s.c, st::rect(0.0, 40.0, 360.0, 56.0));
    let there = head(&s);
    s.app.turn_to(&f, 1);
    let mut n = 0;
    while s.app.shop.moving() {
        s.go(16);
        assert!(head(&s) == there, "{}", s.app.shop.at());
        n += 1;
    }
    assert!(n > 8);
}

/// The large figure of the leaderboard stands whole under the head, with as much room over it as the phones have on the first page; and in the same place when one comes to it from My apps far down.
#[test]
fn the_leaderboards_figure_stands_whole_under_the_head() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.since -= Duration::from_secs(5);
    made_here(&mut s.app, 9);
    // (the first row under the head with something dark in it, points)
    let begins = |s: &Stage| (190..violet::H).find(|y| (24..700).any(|x| s.c.px[y * violet::W + x] & 255 < 64)).unwrap() as f32 / 2.0;
    assert_eq!(begins(&s), 112.0, "the phones of the first page");
    s.app.go_behind(&f, true);
    s.app.phone.put(0);
    s.stands();
    s.app.fit(&f);
    s.app.list().set(300.0);
    assert_eq!(s.app.list_ref().offset(), 300.0, "My apps can be scrolled so far");
    s.show.dirty = true;
    s.go(16);
    s.app.turn_to(&f, 1);
    s.settles();
    let came = begins(&s);
    assert!((came - 112.0).abs() <= 0.5 && s.app.list_ref().offset() == 0.0, "{came}");
    let cut = violet::still::cut(&s.c, st::rect(20.0, 104.0, 320.0, 120.0));
    s.app.phone.put(0);
    s.app.list().set(0.0);
    s.app.phone.put(1);
    s.stands();
    assert!(cut == violet::still::cut(&s.c, st::rect(20.0, 104.0, 320.0, 120.0)), "from the top of My apps it is the same picture");
}

/// (The owner, 27 December, late: "when switching between categories the blur disappears at the top edge for a few secs, weird".) From one that is scrolled to another that is, by a word or
/// under a finger: in every picture of the way each of the two pages is, column for column, what it is at rest, moved to the side; so under the time it is as softly out of sight as at
/// rest, all the way, in the picture in which it has come, and in those after it.
#[test]
fn a_category_goes_softly_out_of_sight_under_the_head_all_the_way_to_the_next() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.since -= Duration::from_secs(5);
    let keys: Vec<String> = s.app.order[..2].concat();
    keys.into_iter().for_each(|key| drop(s.app.pics.insert(key, harsh())));
    // (two more rows for the second one: it has to have something to scroll)
    let more = s.app.order[0][..6].to_vec();
    s.app.order[1].extend(more);
    let rest = |s: &mut Stage, kind: usize, off: f32| {
        s.app.shop.put(kind);
        s.app.shop.list().set(off);
        s.show.dirty = true;
        s.go(16);
        let mut c = Canvas::new(violet::W, violet::H);
        c.copy_rows(&s.c, 0, violet::H as i32);
        c
    };
    // where nothing stands over the page: at the head if all of that has gone from both, and under it
    let free = |y: usize| y < 460;
    // (so far down the edge reaches)
    let low = 124;
    for (from, to) in [(300.0, 210.0), (300.0, 0.0), (37.0, 500.0)] {
        let two = [rest(&mut s, 0, from), rest(&mut s, 1, to)];
        // (what is to be seen of a phone that goes under the time is paler there than it is a little lower)
        let pale = |c: &Canvas, y: usize| (24..700).map(|x| 255 - (c.px[y * violet::W + x] & 255) as u64).sum::<u64>();
        assert!(to == 0.0 || pale(&two[1], 60) < pale(&two[1], 180) * 19 / 20, "there is an edge: {} {}", pale(&two[1], 60), pale(&two[1], 180));
        for finger in [false, true] {
            s.app.shop.put(0);
            s.show.dirty = true;
            s.go(16);
            s.show.ready(&mut s.app, &f);
            if finger {
                s.goes(300.0, 500.0, -150.0, 4.0);
                s.touch(TOUCH_UP, 150.0, 504.0);
            } else {
                s.app.turn_to(&f, 1);
            }
            let mut seen = 0;
            for n in 0..90 {
                s.go(16);
                let x = (s.app.shop.at() * violet::W as f32).round() as usize;
                let same = |y: usize, on: std::ops::Range<usize>, page: &Canvas, of: usize| s.c.px[y * violet::W + on.start..y * violet::W + on.end] == page.px[y * violet::W + of..y * violet::W + of + on.len()];
                // (where the page goes out of focus it does so over both of them, and what is beside their border has something of each)
                for y in (0..violet::H).filter(|y| free(*y) && (to > 0.0 || *y >= low)) {
                    let (a, b) = if y < low { ((violet::W - x).saturating_sub(32), (violet::W - x + 32).min(violet::W)) } else { (violet::W - x, violet::W - x) };
                    // (and it is worked out in cells of four pixels, so these pictures of hard edges are not the same in it dot for dot, but they are as pale)
                    let near = |on: std::ops::Range<usize>, page: &Canvas, of: usize| {
                        let far: u32 = on.clone().map(|i| (s.c.px[y * violet::W + i] & 255).abs_diff(page.px[y * violet::W + of + i - on.start] & 255)).sum();
                        on.len() < 60 || far <= 10 * on.len() as u32
                    };
                    let two_ = [(0..a, &two[0], x), (b..violet::W, &two[1], b + x - violet::W)];
                    assert!(two_.into_iter().all(|(on, page, of)| if y < low { near(on, page, of) } else { same(y, on, page, of) }), "{from} to {to}, finger {finger}, picture {n}: row {y}, {x} to the side");
                }
                seen += usize::from(x > 0 && x < violet::W);
            }
            assert!(seen > 8 && !s.app.shop.moving(), "{seen}");
        }
    }
}

#[test]
fn the_search_finds_while_one_types_and_leaves_everything_as_it_was() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    app.shop.list().set(140.0);
    assert_eq!((tap(&mut app, &f, GLASS, LINE), app.find.open, app.typing(), app.scr()), (None, true, true, Scr::Kind(0)), "nothing typed: the category stays");
    let found = |app: &Front| phones(&app.page(&f, app.scr())).into_iter().map(|p| p.2).collect::<Vec<_>>();
    app.key(&f, Key::Typed('d'));
    // (what begins with it is the first; 28 December, the owner's phone: with a letter nearly nothing was found, though most have it in them)
    assert_eq!((app.scr(), found(&app)[..3].to_vec()), (Scr::Found, vec!["Dead Air".to_string(), "Dead West".into(), "Dunes".into()]));
    assert!(found(&app).len() > 3 && found(&app).contains(&"Rounds".to_string()));
    // a letter nothing has in it: nobody is told so before the third, and what stood there stays
    app.key(&f, Key::Back);
    let here = app.order[0].len();
    app.key(&f, Key::Typed('ß'));
    app.key(&f, Key::Typed('ß'));
    assert_eq!((app.scr(), found(&app).len()), (Scr::Found, here));
    app.key(&f, Key::Typed('ß'));
    assert_eq!(found(&app).len(), 0);
    (0..3).for_each(|_| app.key(&f, Key::Back));
    app.key(&f, Key::Typed('d'));
    "ead a".chars().for_each(|c| app.key(&f, Key::Typed(c)));
    assert_eq!(found(&app)[0], "Dead Air", "the best is the first");
    "bcdef".chars().for_each(|c| app.key(&f, Key::Typed(c)));
    assert!(said(&app, &f).contains(&"No results for “dead abcdef”".to_string()) && said(&app, &f).contains(&"[Make it with Violet]".to_string()));
    for _ in 0..7 {
        app.key(&f, Key::Back);
    }
    // the key on the keyboard, or a finger that goes through what was found: it makes room
    app.key(&f, Key::Go);
    assert_eq!((app.find.up, app.typing(), app.find.open), (false, false, true));
    tap(&mut app, &f, 200.0, LINE);
    assert!(app.typing(), "the field brings it back");
    finger(&mut app, &f, &[(180.0, 400.0), (180.0, 380.0), (180.0, 330.0)]);
    assert!(!app.typing() && app.find.open);
    // the cross ends it: the category is where it was, and the field keeps its words until it is gone
    tap(&mut app, &f, CROSS, LINE);
    assert_eq!((app.find.open, app.scr(), app.list_ref().offset(), app.bar(0.5, 0.0).typed), (false, Scr::Kind(0), 140.0, "dead"));
    tap(&mut app, &f, GLASS, LINE);
    assert_eq!(app.bar(1.0, 0.0).typed, "", "the next one begins with nothing");
}

/// As one types, what fits and was there goes to its new place, over the page as it is; what does not fit goes. Nothing is seen twice, and nothing jumps, with any letter and with the cross in the middle of it.
#[test]
fn only_what_does_not_fit_goes_while_one_types() {
    let _held = hold_worn();
    let (mut store, f, fonts) = (world(), Typography::load(), Fonts::faceplate());
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.stand();
    s.app.search(&f, true);
    s.stand();
    // (every phone that is seen: whose, where, and how much of it)
    let seen = |s: &Stage| -> Vec<(String, [f32; 2], f32)> {
        let (scr, off) = (s.app.scr(), s.app.list_ref().shown());
        let page = s.app.page(&f, scr);
        let of = |q: &violet::shop::page::Put<Hit, Own>| if let El::Phone { first, .. } = &q.el { Some(first.clone()) } else { None };
        let mut all: Vec<_> = s.app.sift.out().filter_map(|(q, y, there)| Some((of(q)?, [q.x, y], there))).collect();
        all.extend(page.put.iter().filter_map(|q| Some((of(q)?, q, s.app.sift.of(q)))).map(|(n, q, (by, there))| (n, [q.x + by[0], q.y - off + by[1]], there)));
        all.retain(|a| a.2 > 0.0 && a.1[1] < 700.0 && a.1[1] > -380.0);
        all
    };
    let mut was = seen(&s);
    let here = was.iter().find(|a| a.0 == "Dead Air").unwrap().1;
    let first = phones(&s.app.page(&f, Scr::Kind(0)))[0].clone();
    assert_eq!((here, first.2.as_str()), ([first.0, first.1], "Dead Air"), "the page stays as the search opens");
    let mut goes = |s: &mut Stage, n: usize| {
        for _ in 0..n {
            s.go(16);
            let now = seen(s);
            for (n, a) in now.iter().enumerate() {
                assert!(!now[..n].iter().any(|b| b.0 == a.0), "{} is seen twice: {now:?}", a.0);
                // (one that stood under the field and the keyboard was seen by nobody, and is simply there: `look_for`)
                if let Some(b) = was.iter().find(|b| b.0 == a.0 && b.1[1] < s.app.bar_top() + HIDES) {
                    assert!((a.1[0] - b.1[0]).hypot(a.1[1] - b.1[1]) < 60.0 && (a.2 - b.2).abs() < 0.35, "{} jumps: {b:?} {a:?}", a.0);
                }
            }
            was = now;
        }
        was.clone()
    };
    s.app.key(&f, Key::Typed('d'));
    let all = goes(&mut s, 80);
    assert_eq!(all.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), phones(&s.app.page(&f, Scr::Found)).iter().filter(|p| p.1 < 700.0).map(|p| p.2.as_str()).collect::<Vec<_>>());
    assert!(!s.app.sift.moving() && all.iter().all(|a| a.2 == 1.0));
    // (only the first row is seen over the keyboard.) With "dead w" both still fit, for a word may have the letter anywhere: the better one is the first now, and they change places; with "dead wes" "Dead Air" does not fit any more, and is
    // seen going
    let found = |s: &Stage| phones(&s.app.page(&f, Scr::Found)).into_iter().map(|p| p.2).collect::<Vec<_>>();
    "ead".chars().for_each(|c| {
        s.app.key(&f, Key::Typed(c));
        goes(&mut s, 3);
    });
    goes(&mut s, 80);
    assert_eq!(found(&s)[..2], ["Dead Air", "Dead West"]);
    " w".chars().for_each(|c| s.app.key(&f, Key::Typed(c)));
    assert_eq!((found(&s)[..2].to_vec(), goes(&mut s, 8).iter().filter(|a| a.0.starts_with("Dead")).all(|a| a.2 == 1.0)), (vec!["Dead West".to_string(), "Dead Air".into()], true));
    goes(&mut s, 80);
    "es".chars().for_each(|c| s.app.key(&f, Key::Typed(c)));
    assert_eq!(found(&s), ["Dead West"]);
    let air = goes(&mut s, 3).into_iter().find(|a| a.0 == "Dead Air").expect("it is still seen");
    assert!(air.1[1] < s.app.bar_top() && air.2 > 0.0 && air.2 < 1.0, "what does not fit is on its way out, where one sees it: {air:?}");
    // the cross in the middle of it, and the page is what it was
    s.app.search(&f, false);
    let all = goes(&mut s, 120);
    assert_eq!((s.app.scr(), all.iter().find(|a| a.0 == "Dead Air").unwrap().1, s.app.sift.moving()), (Scr::Kind(0), here, false));
}

/// (28 December, the owner's phone: with a letter each picture of the movement took 20 to 38 ms, twice what there is.) Only what is over the keyboard is drawn as phones come and go, that is to the pixel what all of it would be, and each picture is made of
/// less than two and a half times the pixels there are to be seen. (All of the glass once is 1.15 million; it was four to seven million.)
#[test]
fn a_letter_is_no_more_than_the_phone_can_do() {
    let _held = hold_worn();
    let (mut store, f, fonts) = (world(), Typography::load(), Fonts::faceplate());
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.since -= Duration::from_secs(9);
    s.app.search(&f, true);
    s.stands();
    let (seen, meter) = (violet::W * violet::keyboard::TOP as usize, violet::shop::meter::since);
    let (mut most, mut parts) = (0, 0);
    for (key, wait) in [(Key::Typed('d'), 40), (Key::Back, 40), (Key::Typed('d'), 3), (Key::Typed('e'), 3), (Key::Back, 5), (Key::Back, 40), (Key::Typed('p'), 6), (Key::Typed('u'), 40)] {
        s.app.key(&f, key);
        s.show.dirty = true;
        for _ in 0..wait {
            meter();
            let (high, made) = (s.go(16), meter());
            if high == 0 {
                continue;
            }
            if high < violet::H as i32 && s.app.sift.moving() {
                (most, parts) = (most.max(made), parts + 1);
            }
            let mut part = Canvas::new(violet::W, violet::H);
            part.copy_rows(&s.c, 0, violet::H as i32);
            s.show.dirty = true;
            s.go(0);
            assert!(part.px[..] == s.c.px[..], "{key:?}: a part is what all of it is");
        }
    }
    println!("clock: at the most {:.2} of what is seen, in {parts} pictures", most as f32 / seen as f32);
    assert!(parts > 60 && most < seen * 5 / 2, "{parts}: {:.2}", most as f32 / seen as f32);
}

#[test]
fn behind_the_phone_key_is_what_is_installed_and_what_one_made() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    assert_eq!(tap(&mut app, &f, 34.0, 66.0), Some(Ask::Behind(true)));
    app.go_behind(&f, true);
    assert_eq!(app.scr(), Scr::My);
    let repo = |name: &str| format!("Leanderlorenzo/violetos-{name}");
    app.told(repo("dead-west"), Ok((figures(&[412, 792], &[]), Some(50))));
    app.told(repo("typewriter"), Ok((figures(&[], &[]), Some(49))));
    assert_eq!(
        said(&app, &f),
        ["Installed", "Capta | Capture everything | Open", "Dead West | Fight through waves… | Open", "Rounds | Made by me | Open", "Made by me", "Rounds | Only on this phone", "(Add)", "Dead Air | In the store", "Dead West | 1.1, 20 December | 1,204", "Typewriter | No release yet"]
    );
    // each is its sign, the one Home has, and no phone stands anywhere on that page
    let page = app.page(&f, Scr::My);
    assert!(!page.put.iter().any(|q| matches!(q.el, El::Phone { .. })));
    let signs: Vec<(&str, f32)> = page.put.iter().filter_map(|q| match &q.el { El::Own(Own::Mine(it)) => Some((it.sign.as_str(), q.h)), El::Row { sign, .. } => Some((sign.as_str(), q.h)), _ => None }).collect();
    assert_eq!(signs, [("app:capta:letter/C", 80.0), ("app:dead-west:letter/D", 80.0), ("app:rounds:letter/R", 80.0), ("app:rounds:letter/R", 80.0), ("app:dead-air:letter/D", 80.0), ("app:dead-west:letter/D", 80.0), ("app:typewriter:letter/T", 80.0)]);
    // the two pages behind it, by their words and by a finger
    tap(&mut app, &f, 270.0, LINE);
    assert_eq!(app.scr(), Scr::Board);
    finger(&mut app, &f, &[(60.0, 400.0), (120.0, 400.0), (290.0, 400.0)]);
    assert_eq!(app.scr(), Scr::My);
    assert_eq!(tap(&mut app, &f, 34.0, 66.0), Some(Ask::Behind(false)));
    // (and by the way back in the bar, wherever the page is)
    app.list().set(200.0);
    assert_eq!(tap(&mut app, &f, GLASS, LINE), Some(Ask::Behind(false)));
}

/// Where the two keys of the box are that asks (violet::faceplate::ask): the one that keeps it, and the one that deletes it.
const KEEP: (f32, f32) = (96.0, 752.0);
const DELETE: (f32, f32) = (264.0, 752.0);

/// What is on this phone is opened from its row in My apps, or brought up to date there; to delete it is behind the round key of its page, and it is asked before it goes.
#[test]
fn it_is_asked_before_an_application_goes() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    let n = no(&app, "Capta");
    app.open(&f, Scr::App(n), None);
    assert_eq!(app.hit(&f, 326.0, 66.0), Some((Hit::Rest, false)), "in the corner, wherever the page is");
    let asks = |app: &mut Front| {
        app.act(&f, Hit::Rest);
        assert_eq!(app.question.as_ref().map(|(k, q)| (k.clone(), q.falls())), Some((key_of(app, "Capta"), false)));
        // (its second row; the first copies the link)
        app.chose(&f, 1);
        let mut t = violet::frame::time();
        app.question.as_mut().unwrap().1.step(t);
        for _ in 0..12 {
            t += Duration::from_millis(16);
            app.question.as_mut().unwrap().1.step(t);
        }
    };
    asks(&mut app);
    // kept: nothing goes, and meanwhile nothing of the page under it can be touched
    tap(&mut app, &f, KEEP.0, KEEP.1);
    assert!(app.question.as_ref().is_some_and(|(_, q)| q.falls()) && app.store.removing.is_empty() && app.scr() == Scr::App(n));
    app.question = None;
    asks(&mut app);
    // (whoever taps twice has not said yes: the key takes nothing before it can be read)
    tap(&mut app, &f, DELETE.0, DELETE.1);
    assert!(app.store.removing.is_empty());
    std::thread::sleep(Duration::from_millis(360));
    let mut t = violet::frame::time();
    for _ in 0..60 {
        t += Duration::from_millis(16);
        app.question.as_mut().unwrap().1.step(t);
    }
    // (`tap` says when it was, long ago: a finger from before the box stood there)
    tap(&mut app, &f, DELETE.0, DELETE.1);
    assert!(app.store.removing.is_empty());
    assert!([TOUCH_DOWN, TOUCH_UP].iter().all(|kind| app.touch(&f, *kind, DELETE.0, DELETE.1, 0).is_none()));
    let key = key_of(&app, "Capta");
    app.flow(violet::frame::time());
    assert!(app.store.removing.contains(&key) && said(&app, &f).contains(&"[Deleting]".to_string()));
    // its row says so too, and leads to its page as those of the others do
    app.question = None;
    app.stack.clear();
    app.go_behind(&f, true);
    assert!(said(&app, &f).contains(&"Capta | Deleting".to_string()));
    let y = app.page(&f, Scr::My).put.iter().find(|p| matches!(&p.el, El::Row { first, .. } if first == "Dead West")).map(|p| p.y + 30.0).unwrap();
    assert_eq!(tap(&mut app, &f, 120.0, y), Some(Ask::Open(Scr::App(no(&app, "Dead West")), Hit::App(no(&app, "Dead West")))));
    // the word at its end opens the app: the store is left as it is
    assert_eq!((tap(&mut app, &f, 310.0, y), app.question.is_none(), app.scr()), (None, true, Scr::My));
}

/// What GitHub said of an application: its versions with the number of downloads of each, all of them such that this phone can run them.
fn fits(mut f: Figures) -> Figures {
    f.releases.iter_mut().for_each(|r| r.fits = true);
    f
}
/// The phone has version `tag` of it, as the store put it there.
fn has(app: &mut Front, id: &str, tag: &str) {
    app.copies.insert(id.into(), Copy { bytes: 5, since: 0, receipt: Some((tag.into(), 5)) });
    app.changed();
}

/// (The owner, 27 December, late: "this updating button when a new update is available … should simply be replacing the open button then".) One key says it all, in one place and of one size:
/// Open; Update as soon as there is a newer one; Updating, and how much of it is there; Open. There is no other key for it, no row and no note; in My apps the word at the end of its row does
/// the same.
#[test]
fn an_update_takes_the_place_of_open() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    let (n, key) = (no(&app, "Capta"), key_of(&app, "Capta"));
    let repo = app.app(n).unwrap().repo.clone();
    app.kept.learn(&repo, fits(figures(&[412, 792], &[])), violet::time::now_utc(), 1);
    app.open(&f, Scr::App(n), None);
    let stands = |app: &Front| app.page(&f, Scr::App(n)).put.iter().map(|q| ([q.x, q.y, q.w, q.h], std::mem::discriminant(&q.el))).collect::<Vec<_>>();
    let one = |app: &mut Front| {
        app.flow(violet::frame::time());
        app.page(&f, Scr::App(n)).put.iter().find_map(|q| if let El::Arrival(a, _) = &q.el { Some((a.says().word.clone(), q.hit)) } else { None }).unwrap()
    };
    let row = |app: &Front| app.page(&f, Scr::My).put.iter().find_map(|q| if let El::Row { first, second, trail, .. } = &q.el { (first == "Capta").then(|| (second.clone(), match trail { Trail::Pill(word, hit) => format!("{word} {hit:?}"), Trail::Share(share) => format!("{:.0}%", share * 100.0), _ => String::new() })) } else { None }).unwrap();
    // nobody knows which version is here: nobody says that there is a newer one
    assert_eq!((one(&mut app).0.as_str(), row(&app).1), ("Open", format!("Open Start({n})")));
    has(&mut app, "capta", "v1.1");
    let was = stands(&app);
    assert_eq!((one(&mut app), row(&app).1), (("Open".into(), Some(Hit::Do)), format!("Open Start({n})")));
    has(&mut app, "capta", "v1.0");
    assert_eq!((one(&mut app), row(&app).1), (("Update".into(), Some(Hit::Update)), format!("Update Renew({n})")));
    assert!(stands(&app) == was && said(&app, &f).iter().filter(|w| w.contains("Update")).count() == 1, "in its place, and nowhere else");
    app.store.fetching.insert(key.clone(), Instant::now());
    for (stage, share) in [(InstallStage::Checking, "0%"), (InstallStage::Downloading(43), "43%"), (InstallStage::Installing, "100%")] {
        app.store.downloading.insert(key.clone(), stage);
        app.changed();
        assert_eq!((one(&mut app), row(&app), stands(&app) == was), (("Updating".into(), None), ("Updating".into(), share.into()), true));
    }
    // no connection: the key says so for a moment, and the row under its name
    (app.store.fetching.clear(), app.store.downloading.clear());
    app.store.message = "Network error: timed out".into();
    app.wrong_for_test(&key);
    assert_eq!((one(&mut app).0.as_str(), row(&app)), ("No connection", ("No connection".into(), format!("Update Renew({n})"))));
    app.wrong_for_test("");
    has(&mut app, "capta", "v1.1");
    assert_eq!((one(&mut app), stands(&app) == was), (("Open".into(), Some(Hit::Do)), true));
    // an update this phone cannot run is none
    has(&mut app, "capta", "v1.0");
    app.kept.learn(&repo, figures(&[412, 792], &[]), violet::time::now_utc(), 1);
    assert_eq!(one(&mut app).0, "Open");
}

#[test]
fn the_row_of_what_was_deleted_closes_and_the_others_come_up() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    app.go_behind(&f, true);
    let tops = |app: &Front| app.page(&f, Scr::My).put.iter().filter_map(|p| if let El::Row { first, .. } = &p.el { Some((first.clone(), p.y)) } else { None }).collect::<Vec<_>>();
    let was = tops(&app);
    assert_eq!(was.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["Capta", "Dead West", "Rounds"]);
    let row = |at: usize, gone: f32| crate::front::Closes { at, sign: "look".into(), first: was[at].0.clone(), second: String::new(), gone: Motion::at(gone) };
    for at in 0..3 {
        let all = std::mem::take(&mut app.apps);
        app.apps = all.iter().filter(|a| a.name != was[at].0).cloned().collect();
        // at first it stands where it stood; half gone the ones under it have come half the way; then it is not there
        app.closes = Some(row(at, 0.0));
        let mut now = tops(&app);
        now.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(now, was, "{at}");
        app.closes = Some(row(at, 0.5));
        let half = tops(&app);
        app.closes = None;
        let end = tops(&app);
        assert_eq!(end.len(), 2);
        for (name, y) in &end {
            let (from, on) = (was.iter().find(|r| r.0 == *name).unwrap().1, half.iter().find(|r| r.0 == *name).unwrap().1);
            assert!((on - (from + y) / 2.0).abs() < 0.51, "{at} {name}: {from} {on} {y}");
        }
        app.apps = all;
    }
}

/// (the owner, 25 December: "it just should just be downloading" and "we don't need this remove button")
#[test]
fn while_it_downloads_nothing_on_the_page_moves_and_nothing_comes_up_under_its_key() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    let (n, key) = (no(&app, "Dunes"), key_of(&app, "Dunes"));
    app.about.insert(key.clone(), About { figures: Some(fits(figures(&[9], &[]))), ..About::default() });
    app.open(&f, Scr::App(n), None);
    // (what stands where; the words of the one key and of the facts at the foot are another matter)
    let stands = |app: &Front| app.page(&f, app.scr()).put.iter().map(|q| ([q.x, q.y, q.w, q.h], std::mem::discriminant(&q.el))).collect::<Vec<_>>();
    let one = |app: &mut Front| {
        app.flow(violet::frame::time());
        app.page(&f, app.scr()).put.iter().find_map(|q| if let El::Arrival(a, _) = &q.el { Some((a.says().word.clone(), q.hit)) } else { None }).unwrap()
    };
    let was = stands(&app);
    assert_eq!(one(&mut app), ("Install".into(), Some(Hit::Do)));
    app.store.fetching.insert(key.clone(), Instant::now());
    for stage in [InstallStage::Checking, InstallStage::Downloading(0), InstallStage::Downloading(1), InstallStage::Downloading(64), InstallStage::Downloading(100), InstallStage::Installing] {
        app.store.downloading.insert(key.clone(), stage);
        app.changed();
        assert_eq!(one(&mut app), ("Installing".into(), None));
        assert_eq!(stands(&app), was);
    }
    // no connection: said on the key, for a moment
    app.store.fetching.clear();
    app.store.downloading.clear();
    app.store.message = "Network error: timed out".into();
    app.wrong_for_test(&key);
    assert_eq!((one(&mut app), stands(&app) == was), (("No connection".into(), None), true));
    app.wrong_for_test("");
    // it is there: the same page, and no Delete on it
    app.apps.iter_mut().filter(|a| a.key == key).for_each(|a| (a.here, a.removable, a.size) = (true, true, Some(1_400_000)));
    assert_eq!((one(&mut app), stands(&app) == was), (("Open".into(), Some(Hit::Do)), true));
    assert!(!said(&app, &f).iter().any(|w| w.contains("Delete") || w.contains("Remove")), "{:?}", said(&app, &f));
}

/// My Violet's "Go back to this": the store opens on the application's page, whose key says at once that it is on its way, and fetches that version. When it
/// is here it is opened with that key, though there is a newer one.
#[test]
fn a_version_that_is_asked_for_comes_by_itself() {
    use crate::github::{versions::Version, AssetKind, ReleaseAsset, WorkerMsg};
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    let (key, repo) = (key_of(&app, "Dead West"), "Leanderlorenzo/violetos-dead-west".to_string());
    app.kept.learn(&repo, fits(figures(&[4, 5], &[])), violet::time::now_utc(), 1);
    let of = |tag: &str| Version { repo: repo.clone(), tag: tag.into(), commit: "a".repeat(40), asset: ReleaseAsset { name: "x-aarch64.elf".into(), url: "https://github.com/a/b/x-aarch64.elf".into(), size: 9, kind: AssetKind::Elf, tag: Some(tag.into()), digest: Some("b".repeat(64)), policy: None } };
    let says = |app: &mut Front| {
        app.flow(violet::frame::time());
        app.page(&f, app.scr()).put.iter().find_map(|q| if let El::Arrival(a, _) = &q.el { Some(a.says().word.clone()) } else { None }).unwrap()
    };
    app.leads(&f, "dead-west@1.0");
    assert_eq!((app.scr(), says(&mut app), app.store.fetching.len()), (Scr::App(no(&app, "Dead West")), "Installing".into(), 0), "its versions are asked for first");
    let _ = app.store.worker_tx.send(WorkerMsg::Versions { key: key.clone(), result: Ok(vec![of("v1.1"), of("v1.0")]) });
    app.poll(&f);
    assert!(app.store.fetching.contains_key(&key) && says(&mut app) == "Installing");
    // it is here
    app.store.fetching.clear();
    app.store.downloading.clear();
    has(&mut app, "dead-west", "v1.0");
    assert_eq!(says(&mut app), "Open");
    // somebody comes to its page another time: there is a newer one
    let n = no(&app, "Dead West");
    app.close(&f);
    app.open(&f, Scr::App(n), None);
    has(&mut app, "dead-west", "v1.0");
    assert_eq!(says(&mut app), "Update");
    // the newer one is asked for, and does not come: it is still to be had
    app.leads(&f, "dead-west@1.1");
    let _ = app.store.worker_tx.send(WorkerMsg::Versions { key: key.clone(), result: Ok(vec![of("v1.1"), of("v1.0")]) });
    app.poll(&f);
    let _ = app.store.worker_tx.send(WorkerMsg::InstallDone(crate::github::InstallOutcome::Error { key: key.clone(), message: "Network error: timed out".into() }));
    app.poll(&f);
    assert_eq!(says(&mut app), "No connection");
    app.wrong_for_test("");
    has(&mut app, "dead-west", "v1.0");
    assert_eq!(says(&mut app), "Update");
    // one that is not there any more, and no answer: the key says why
    for (result, why) in [(Ok(vec![of("v1.1")]), "Not on GitHub any more"), (Err("Network error: timed out".to_string()), "No connection")] {
        app.leads(&f, "dead-west@0.9");
        let _ = app.store.worker_tx.send(WorkerMsg::Versions { key: key.clone(), result });
        app.poll(&f);
        assert_eq!((says(&mut app), app.store.fetching.len()), (why.into(), 0));
        app.wrong_for_test("");
    }
    // a page that is left wants nothing any more; and without a number it is the page alone
    app.leads(&f, "dead-west@1.0");
    app.close(&f);
    let _ = app.store.worker_tx.send(WorkerMsg::Versions { key: key.clone(), result: Ok(vec![of("v1.0")]) });
    app.poll(&f);
    assert!(app.store.fetching.is_empty());
    app.leads(&f, "dead-west");
    has(&mut app, "dead-west", "v1.0");
    assert_eq!(says(&mut app), "Update");
}

#[test]
fn why_it_did_not_come_fits_on_its_key() {
    let f = Typography::load();
    for (why, says) in [
        ("Network error: failed to lookup address", "No connection"),
        ("Bundle download truncated", "No connection"),
        ("Install permission denied", "Not allowed"),
        ("GitHub rate limit reached", "Too many downloads, try later"),
        ("no app storage", "No room on the phone"),
        ("No release binary yet", "No build for this phone yet"),
        ("Repository not found on GitHub", "Not on GitHub any more"),
        ("Bundle size does not match header", "Could not install it"),
    ] {
        assert_eq!(crate::front::in_short(why), says);
        assert!(f.width(violet::shop::parts::key_style(), says) < 264.0 - 40.0, "{says}");
    }
}

#[test]
fn nothing_installed_and_nothing_made_leads_to_both() {
    let (mut store, f) = (world(), Typography::load());
    store.entries.retain(|e| !e.removable);
    let mut app = front(&mut store, &f);
    app.me = "somebody".into();
    app.apps.iter_mut().for_each(|a| (a.here, a.own) = (a.here && !a.removable, false));
    app.go_behind(&f, true);
    assert_eq!(said(&app, &f), ["Installed", "No apps yet: Get one", "Made by me", "[Make a new app]"]);
    let page = app.page(&f, Scr::My);
    let at = |n: usize| page.put.iter().filter(|p| matches!(p.el, El::Line { .. } | El::Key { .. })).nth(n).map(|p| (p.y + p.h / 2.0, p.hit)).unwrap();
    assert_eq!((at(0).1, at(1).1), (Some(Hit::Shop), Some(Hit::Make)));
    assert_eq!(tap(&mut app, &f, 180.0, at(0).0), Some(Ask::Behind(false)));
}

/// So many of one's own that are only on this phone.
fn made_here(app: &mut Front, n: usize) {
    let one = app.apps.iter().find(|a| a.own).unwrap().clone();
    app.apps.extend((0..n).map(|k| App { key: format!("own{k}"), id: format!("own{k}"), name: format!("One of mine {k}"), ..one.clone() }));
    app.changed();
}

/// The owner, 26 December: "this 'make a new app' button should be sticky to the bottom and also be black and more present".
#[test]
fn the_key_for_a_new_app_is_always_at_the_foot() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    // (more than the glass holds)
    made_here(&mut app, 14);
    app.open(&f, Scr::Add, Some(Hit::Plus));
    let page = app.page(&f, Scr::Add);
    assert!(page.max() > 400.0 && matches!(&page.foot, Some((El::Key { says, look }, Some(Hit::Make))) if says.ring && look.rest == st::KEY));
    // wherever the list is: there it is touched, and the list does not go with the finger
    for off in [0.0, 170.0, page.max()] {
        app.list().set(off);
        assert_eq!(app.hit(&f, 180.0, page::FOOT_KEY + 30.0), Some((Hit::Make, false)), "{off}");
        assert_eq!(app.key_of(&f, Hit::Make).unwrap()[1], page::FOOT_KEY);
    }
    // at the end of the list its last row stands free over it
    let last = page.put.iter().map(|q| q.y + q.h).fold(0.0, f32::max) - page.max();
    assert_eq!(page::FOOT_KEY - last, 28.0);
}

/// The page of an application one made is that of any other (the owner, 27 December, late: "I want that one to look like the App Store's detail page of an app"): the same parts at the same places,
/// with what one wants to know of one's own among them. What nobody knows is not there.
#[test]
fn ones_own_has_the_page_every_application_has() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    let (n, repo) = (no(&app, "Dead West"), "Leanderlorenzo/violetos-dead-west".to_string());
    app.kept.learn(&repo, fits(figures(&[412, 792], &[])), violet::time::now_utc(), 1);
    app.open(&f, Scr::App(n), None);
    let all = said(&app, &f);
    assert_eq!(all, ["Dead West", "Fight through waves in the…", "3 stars, 1,204 downloads, 2 versions", "[Open]", "Fight through waves in the West.", "Made by", "@Leanderlorenzo | 3 apps in the store", "Forks", "[Mod with Violet]", "Information", "Category: Games", "Size: 879 KB", "Version: 2 versions >", "Code: GitHub"], "(nobody knows which build is here)");
    has(&mut app, "dead-west", "v1.1");
    assert!(said(&app, &f).contains(&"Version: 1.1 >".to_string()));
    // where the phone, the figures and the key stand is the same for somebody else's
    let places = |app: &Front, n: u16| app.page(&f, Scr::App(n)).put.iter().filter(|q| matches!(q.el, El::Phone { .. } | El::Figure(..) | El::Arrival(..))).map(|q| [q.y, q.h]).collect::<Vec<_>>();
    let other = no(&app, "Dunes");
    assert_eq!(places(&app, n), places(&app, other));
    app.open(&f, Scr::App(other), None);
    let all = said(&app, &f);
    assert_eq!(all[2..4], ["3 stars, \u{2013} downloads, 1 fork", "[Install]"], "what GitHub has not said yet has its place: {all:?}");
    app.close(&f);
    // the figures that lead somewhere lead to its versions, and so does the row
    let at = |app: &Front, x: f32, y: f32| app.hit(&f, x, y).map(|h| h.0);
    assert_eq!([65.0, 180.0, 295.0].map(|x| at(&app, x, 560.0)), [None, Some(Hit::Versions(From::Downloads)), Some(Hit::Versions(From::Count))]);
    assert_eq!(tap(&mut app, &f, 180.0, 560.0), Some(Ask::Open(Scr::Versions(n), Hit::Versions(From::Downloads))));
    // nothing was ever released, and nothing was ever heard: nothing is made up
    for heard in [true, false] {
        app.kept = Default::default();
        app.copies.clear();
        if heard {
            app.kept.learn(&repo, figures(&[], &[]), violet::time::now_utc(), 1);
        }
        let all = said(&app, &f);
        assert!(all[2] == "3 stars" && !all.iter().any(|w| w.contains("ownload") || w.contains("ersion")), "{all:?}");
    }
}

/// The page of its versions says what GitHub says and nothing more: all downloads as the one figure, then each version with its day and how often it was fetched, the newest open, for it says
/// what is new.
#[test]
fn its_versions_say_what_github_says_and_nothing_more() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    let (n, repo) = (no(&app, "Dead West"), "Leanderlorenzo/violetos-dead-west".to_string());
    let today = app.clock.day(violet::time::now_utc());
    app.kept.learn(&repo, figures(&[300, 700], &[]), 1, today - 7);
    app.kept.learn(&repo, figures(&[380, 712], &[]), 1, today - 1);
    app.open(&f, Scr::App(n), None);
    assert_eq!(app.asking.as_deref(), Some(repo.as_str()), "what is old is asked for");
    let mut now = fits(figures(&[412, 792], &[]));
    now.releases[0].news = "It begins slower.".into();
    app.told(repo.clone(), Ok((now.clone(), Some(40))));
    app.open(&f, Scr::Versions(n), None);
    let day = |app: &Front, n: i64| app.clock.when(1_797_753_600 - n * 86_400, violet::time::now_utc());
    let (newest, first) = (format!("Version 1.1 | {} | 412 | It begins slower.", day(&app, 0)), format!("Version 1.0 | {} | 792", day(&app, 1)));
    let mut all: Vec<String> = ["Versions", "Dead West", "1,204", "downloads, 204 in the last 7 days"].map(String::from).to_vec();
    all.extend([newest.clone(), first.clone()]);
    // (nobody knows which build is here: the last one may well be newer)
    all.insert(5, "(Update)".into());
    assert_eq!(said(&app, &f), all);
    has(&mut app, "dead-west", "v1.1");
    let here = newest.replace("1.1 |", "1.1 * |");
    assert_eq!(said(&app, &f)[4..], [here.clone(), first.clone()], "the one that is here has a check and no key");

    // no connection, and GitHub's questions of the hour used up: what was known last stays, with the time it is from
    app.told(repo.clone(), Err(Why::Offline));
    let says = |app: &Front, what: &str| said(app, &f).iter().any(|w| w.starts_with(what));
    assert!(says(&app, "No connection. Updated ") && says(&app, &here), "{:?}", said(&app, &f));
    let soon = violet::time::now_utc() + 1800;
    app.told(repo.clone(), Err(Why::Limit(soon)));
    assert!(says(&app, "GitHub limit reached until ") && says(&app, &first), "{:?}", said(&app, &f));
    // it is gone from there: that is said of this one alone
    app.told(repo.clone(), Ok((now.clone(), Some(39))));
    app.told(repo.clone(), Err(Why::Answer(404)));
    assert!(says(&app, "Not on GitHub any more"));

    // the phone has a newer build than the newest release: it stands over that, with the key in it that puts it into the store
    assert!(!says(&app, "On this phone"));
    app.told(repo.clone(), Ok((now, Some(38))));
    app.copies.insert("dead-west".into(), Copy { bytes: 5, since: violet::time::now_utc(), receipt: None });
    app.act(&f, Hit::Row(0));
    let all = said(&app, &f);
    assert_eq!(all[4..], ["On this phone * | Newer than 1.1 |  | ".to_string(), "(Publish)".into(), newest.replace(" | It begins slower.", ""), first]);
}

/// A version of before, or a newer one, comes by the key in its row, which is there once the row is open. That page has done its work then: it goes, and the black key of the application says
/// how much of it is there.
#[test]
fn a_version_comes_by_the_key_in_its_row() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    let (n, repo) = (no(&app, "Dead West"), "Leanderlorenzo/violetos-dead-west".to_string());
    let key = key_of(&app, "Dead West");
    app.kept.learn(&repo, fits(figures(&[412, 792, 3], &[])), violet::time::now_utc(), 1);
    has(&mut app, "dead-west", "v1.1");
    app.open(&f, Scr::App(n), None);
    let opened = |app: &mut Front, row: u8| {
        app.open(&f, Scr::Versions(n), None);
        app.act(&f, Hit::Row(row));
        app.page(&f, app.scr()).put.iter().find_map(|q| if let El::Bring(k) = &q.el { Some((k.word, q.hit)) } else { None })
    };
    assert_eq!(opened(&mut app, 0), Some(("Update", Some(Hit::Take(0)))));
    app.close(&f);
    assert_eq!(opened(&mut app, 1), None, "it is the one that is here, and says nothing: there is nothing to open");
    app.close(&f);
    assert_eq!(opened(&mut app, 2), Some(("Go back to this", Some(Hit::Take(2)))));
    // its key stands on the column of the words; a finger may be a little beside it; and beside that the row closes
    let at = app.key_of(&f, Hit::Take(2)).unwrap();
    for (x, y, hit) in [(at[0] + 4.0, at[1] + 4.0, Hit::Take(2)), (at[0] - 5.0, at[1] - 5.0, Hit::Take(2)), (at[0] + at[2] + 5.0, at[1] + at[3] + 5.0, Hit::Take(2)), (320.0, at[1] + 20.0, Hit::Row(2))] {
        assert_eq!(app.hit(&f, x, y), Some((hit, true)), "{x} {y}");
    }
    assert_eq!((at[0], tap(&mut app, &f, at[0] + 40.0, at[1] + 20.0)), (32.0, Some(Ask::Close)));
    assert_eq!(app.wants, Some((key.clone(), "1.0".to_string())));
    app.close(&f);
    let says = |app: &mut Front| {
        app.flow(violet::frame::time());
        app.page(&f, Scr::App(n)).put.iter().find_map(|q| if let El::Arrival(a, _) = &q.el { Some((a.says().word.clone(), q.hit)) } else { None }).unwrap()
    };
    assert_eq!((app.scr(), says(&mut app)), (Scr::App(n), ("Installing".into(), None)));
    // while it comes no other one can be asked for
    assert_eq!(opened(&mut app, 0), None);
    app.close(&f);
    // a newer one is an update, there as well
    app.wants = None;
    opened(&mut app, 0);
    app.act(&f, Hit::Take(0));
    app.close(&f);
    assert_eq!(says(&mut app).0, "Updating");
    // it is there
    app.wants = None;
    has(&mut app, "dead-west", "v1.2");
    assert_eq!((says(&mut app).0.as_str(), said(&app, &f).contains(&"Version: 1.2 >".to_string())), ("Open", true));
    // of one that is not on the phone each can be had
    app.apps.iter_mut().filter(|a| a.key == key).for_each(|a| a.here = false);
    app.copies.clear();
    assert_eq!((says(&mut app).0.as_str(), opened(&mut app, 2)), ("Install", Some(("Install", Some(Hit::Take(2))))));
}

/// A row of the versions opens in place: the page goes with it, so that all of it is to be seen, and stays where a finger takes it.
#[test]
fn a_row_far_down_opens_in_sight() {
    let (mut store, f, fonts) = (world(), Typography::load(), Fonts::load());
    let mut s = Stage::new(&mut store, &f, &fonts);
    let (n, repo) = (no(&s.app, "Dead West"), "Leanderlorenzo/violetos-dead-west".to_string());
    s.app.kept.learn(&repo, fits(figures(&[9; 14], &[])), violet::time::now_utc(), 1);
    has(&mut s.app, "dead-west", "v1.13");
    s.app.open(&f, Scr::App(n), None);
    s.app.open(&f, Scr::Versions(n), None);
    s.stands();
    let row = |s: &Stage, k: u8| s.app.page(&f, s.app.scr()).put.iter().find(|q| q.hit == Some(Hit::Row(k))).map(|q| (q.y - s.app.list_ref().shown(), q.h)).unwrap();
    let (y, _) = row(&s, 6);
    assert!(y + 80.0 > 740.0 && y < 780.0, "at the foot of the glass: {y}");
    let mut was = (y, 80.0);
    s.app.act(&f, Hit::Row(6));
    let mut last;
    loop {
        s.go(16);
        let now = row(&s, 6);
        assert!(now.0 <= was.0 && now.1 >= was.1, "it goes up and gets higher: {was:?} {now:?}");
        last = was.0 - now.0;
        was = now;
        if !s.app.opens.moving() {
            break;
        }
    }
    assert!(last <= 1.0 && was.0 + was.1 == 772.0, "{last} {was:?}");
    assert!(is_whole(&mut s), "what was drawn on the way is what stands there");
    // it closes: the page stays where it is, as far as it goes
    s.app.act(&f, Hit::Row(6));
    s.settles();
    assert_eq!(row(&s, 6).1, 80.0);
    assert!(is_whole(&mut s));
    // a finger that comes meanwhile has the page
    s.app.list().set(0.0);
    s.app.act(&f, Hit::Row(6));
    s.go(16);
    s.touch(TOUCH_DOWN, 180.0, 400.0);
    let off = s.app.list_ref().offset();
    (0..40).for_each(|_| drop(s.go(16)));
    assert_eq!(s.app.list_ref().offset(), off);
}

/// The rest of what one does with it is behind the round key: it is done once the box is away; Delete becomes the question in the same box.
#[test]
fn the_rest_of_ones_own_is_behind_the_round_key() {
    let (mut store, f, fonts) = (world(), Typography::load(), Fonts::load());
    let mut s = Stage::new(&mut store, &f, &fonts);
    let n = no(&s.app, "Dead West");
    violet::clip::own("");
    s.app.open(&f, Scr::App(n), None);
    let tap_row = |s: &mut Stage, n: usize| {
        s.app.act(&f, Hit::Rest);
        (0..60).for_each(|_| { s.go(16); });
        let (_, y, _, h) = s.app.question.as_ref().expect("the box").1.row(n);
        [TOUCH_DOWN, TOUCH_UP].iter().for_each(|kind| { s.app.touch(&f, *kind, 120.0, y + h / 2.0, 0); });
    };
    tap_row(&mut s, 0);
    assert_eq!(violet::clip::paste(), None, "not before the box is away");
    (0..60).for_each(|_| { s.go(16); });
    assert_eq!((violet::clip::paste().as_deref(), s.app.question.is_none(), s.app.scr()), (Some("https://github.com/Leanderlorenzo/violetos-dead-west"), true, Scr::App(n)));
    tap_row(&mut s, 1);
    (0..60).for_each(|_| { s.go(16); });
    assert!(s.app.question.as_ref().is_some_and(|(_, q)| !q.falls()) && s.app.store.removing.is_empty(), "it asks");
    // what there is to do with each: only what can be done
    let rows = |app: &mut Front, name: &str| {
        app.question = None;
        let n = no(app, name);
        app.stack.clear();
        app.open(&f, Scr::App(n), None);
        let there = app.hit(&f, 326.0, 66.0) == Some((Hit::Rest, false));
        if there {
            app.act(&f, Hit::Rest);
        }
        app.question.as_ref().map_or(Vec::new(), |(_, q)| q.words_of_rows().map(String::from).collect())
    };
    assert_eq!(["Dead West", "Capta", "Dunes", "Rounds", "Chess"].map(|name| rows(&mut s.app, name).join(", ")), ["Copy link, Delete", "Copy link, Delete", "Copy link", "Add to the App Store, Delete", ""]);
}

/// A box that asks comes at once: the page under it is taken from the glass, with the key that was pressed, and drawn as it is at rest once all of it stands. So when it goes, nothing there springs back.
#[test]
fn the_page_under_a_box_is_there_at_once_and_then_as_it_is_at_rest() {
    let (mut store, f, fonts) = (world(), Typography::load(), Fonts::faceplate());
    let mut s = Stage::new(&mut store, &f, &fonts);
    let n = no(&s.app, "Capta");
    s.app.open(&f, Scr::App(n), None);
    s.stand();
    s.go(16);
    s.touch(TOUCH_DOWN, 326.0, 66.0);
    (0..8).for_each(|_| drop(s.go(16)));
    let pressed = s.c.px.to_vec();
    s.touch(TOUCH_UP, 326.0, 66.0);
    assert!(s.app.question.is_some());
    s.go(16);
    let same = |a: &[u32], b: &[u32]| a.iter().zip(b).filter(|(a, b)| a != b).count();
    assert_eq!(same(&s.show.under_it().px, &pressed), 0, "what was on the glass");
    (0..90).for_each(|_| drop(s.go(16)));
    assert!(s.show.rehearse(&s.app, &f, &fonts) && !s.show.rehearse(&s.app, &f, &fonts), "once");
    let mut rest = Canvas::new(violet::W, violet::H);
    super::show::still(&s.app, &mut rest, &f, &fonts, s.app.scr(), 0.0, false, None);
    let (left, moved) = (same(&s.show.under_it().px, &rest.px), same(&pressed, &rest.px));
    assert!(left == 0 && moved > 200, "{left} {moved}");
}

#[test]
fn one_that_is_only_on_this_phone_can_be_put_into_the_store() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    let n = no(&app, "Rounds");
    app.open(&f, Scr::App(n), None);
    assert_eq!(said(&app, &f), ["Rounds", "Only on this phone", "[Open]", "Information", "Category: Other", "Size: 293 KB", "Open source: Add to the App Store >", "[Mod with Violet]"]);
    assert_ne!(app.asking.as_deref(), Some("Leanderlorenzo/rounds"), "GitHub knows nothing of it");
    // (Home leads here with "Open source": the row does what the dots' "Add to the App Store" does; what is in the store has its code there, and no such row)
    let row = |app: &Front| app.page(&f, app.scr()).put.iter().find(|p| matches!(&p.el, El::Line { name, .. } if name == "Open source")).map(|p| p.hit);
    assert_eq!(row(&app), Some(Some(Hit::Add(n))));
    for name in ["Dead West", "Capta"] {
        app.stack.clear();
        app.open(&f, Scr::App(no(&app, name)), None);
        assert_eq!(row(&app), None, "{name}");
    }
    app.stack.clear();
    app.open(&f, Scr::Add, Some(Hit::Plus));
    app.pasted = None;
    assert_eq!(said(&app, &f), ["Add an app", "From GitHub", "the field", "On this phone", "(app:rounds:letter/R) Rounds", "(Add, black)", "[Make a new app] at the foot"]);
    // it was taken off somewhere else: it has no page any more
    app.stack.clear();
    app.open(&f, Scr::App(n), None);
    app.open(&f, Scr::Versions(n), None);
    app.store.entries.retain(|e| e.id != "rounds");
    app.learn();
    assert!(app.stack.is_empty() && app.scr() == Scr::Kind(0));
}

#[test]
fn github_is_asked_one_after_the_other_and_left_alone_when_it_has_had_enough() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    assert_eq!(app.asking, None);
    // on the first page: only what is on this phone too, for My Violet, which cannot ask
    app.ask_github();
    let here = app.asking.clone().unwrap();
    assert!(here.ends_with("dead-west"), "{here}");
    app.told(here.clone(), Ok((figures(&[1], &[]), Some(50))));
    // (and what somebody else made that is on this phone: there may be a newer one of it)
    assert_eq!(app.asking.as_deref(), Some("klarus/violetos-capta"));
    app.told("klarus/violetos-capta".into(), Ok((figures(&[1], &[]), Some(50))));
    assert_eq!(app.asking, None, "nobody looks at the others");
    // (once a day; or when its code changed since, but not again and again)
    let now = violet::time::now_utc();
    for (at, pushed, asks) in [(now - 3600, now - 9000, false), (now - 3600, now - 60, true), (now - 60, now - 30, false), (now - 25 * 3600, 0, true)] {
        app.tried.clear();
        app.asking = None;
        app.apps.iter_mut().filter(|a| a.repo == here).for_each(|a| a.pushed = pushed);
        app.kept.learn(&here, figures(&[1], &[]), at, 1);
        app.ask_github();
        assert_eq!(app.asking.is_some(), asks, "{at} {pushed}");
    }
    app.asking = None;
    app.tried.clear();
    app.kept = Default::default();
    app.go_behind(&f, true);
    let mut order = Vec::new();
    while let Some(repo) = app.asking.clone() {
        order.push(repo.rsplit('-').next().unwrap().to_string());
        app.told(repo, Ok((figures(&[1], &[]), Some(50))));
    }
    assert_eq!(order, ["air", "west", "typewriter", "capta"], "each of its owner's own once, one at a time, then what is on this phone");
    // as good as new: nobody is asked. Then they are old
    app.tried.clear();
    app.ask_github();
    assert_eq!(app.asking, None);
    let old = |app: &mut Front| {
        app.tried.clear();
        app.kept = Default::default();
        app.ask_github();
        app.asking.clone()
    };
    let first = old(&mut app).unwrap();
    app.told(first, Err(Why::Offline));
    assert_eq!(app.asking, None, "without a connection the others are not asked");
    app.why = None;
    let first = old(&mut app).unwrap();
    app.told(first, Err(Why::Limit(violet::time::now_utc() + 900)));
    assert_eq!(app.asking, None);
    let n = no(&app, "Dead West");
    app.open(&f, Scr::App(n), None);
    assert_eq!(app.asking, None, "not before it answers again");
    app.why = Some(Why::Limit(violet::time::now_utc() - 1));
    app.ask_github();
    assert!(app.asking.is_some());
    // the last questions of the hour are kept for getting applications: only the page that is open asks
    let repo = app.asking.clone().unwrap();
    app.told(repo, Ok((figures(&[1], &[]), Some(5))));
    assert_eq!(app.asking, None);
}

#[test]
fn whatever_can_be_pressed_is_found_where_it_stands_and_does_something() {
    let f = Typography::load();
    // (a link is copied by one of them)
    violet::clip::own("");
    type Set<'a> = (&'a str, &'a dyn Fn(&mut Front));
    let app = |name: &'static str| {
        let f = &f;
        move |a: &mut Front| {
            let n = no(a, name);
            a.open(f, Scr::App(n), None);
            let key = key_of(a, name);
            a.about.insert(key, About { figures: Some(fits(figures(&[4, 5], &[]))), forks: vec![Fork { repo: "a/b".into(), name: "Other".into(), by: "a".into(), stars: 1 }] });
        }
    };
    let pages: [Set; 14] = [
        ("a category", &|_| {}),
        ("nothing in it", &|a| a.order[0].clear()),
        ("no connection", &|a| {
            a.store.remote.clear();
            a.order[0].clear();
        }),
        ("found", &|a| {
            a.search(&f, true);
            a.key(&f, Key::Typed('d'));
        }),
        ("not found", &|a| {
            a.search(&f, true);
            "zzz".chars().for_each(|c| a.key(&f, Key::Typed(c)));
        }),
        ("my apps", &|a| a.go_behind(&f, true)),
        ("the leaderboard", &|a| {
            a.phone.put(1);
            a.go_behind(&f, true);
        }),
        ("its versions", &|a| {
            a.told("Leanderlorenzo/violetos-dead-west".into(), Ok((fits(figures(&[9, 8, 7, 6, 5, 4, 3, 2], &[])), None)));
            a.copies.insert("dead-west".into(), Copy { bytes: 5, since: i64::MAX, receipt: None });
            app("Dead West")(a);
            let n = no(a, "Dead West");
            a.open(&f, Scr::Versions(n), None);
            a.act(&f, Hit::Row(3));
        }),
        ("only here", &app("Rounds")),
        ("an application", &app("Dead West")),
        ("somebody else's", &app("Dunes")),
        ("adding one", &|a| a.open(&f, Scr::Add, None)),
        ("adding one by its link", &|a| {
            a.open(&f, Scr::Add, None);
            a.link = "ann/tide".into();
            a.store.sheet_no_release = Some("ann/tide".into());
        }),
        ("a person", &|a| {
            let n = a.who("wonderdawg");
            a.open(&f, Scr::Person(n), None);
        }),
    ];
    for (name, set) in pages {
        let put = |store: &mut Store, then: &mut dyn FnMut(&mut Front)| {
            let mut a = front(store, &f);
            set(&mut a);
            a.fit(&f);
            then(&mut a);
        };
        let mut hits: Vec<Hit> = Vec::new();
        put(&mut world(), &mut |a| {
            let page = a.page(&f, a.scr());
            for q in page.put.iter().filter(|q| q.hit.is_some()) {
                // (at the left of its middle, and scrolled to where it is in sight)
                let off = (q.y - 300.0).clamp(0.0, page.max());
                a.list().set(off);
                let at = if matches!(q.el, El::Figures(_)) { q.x + q.w - 30.0 } else { q.x + q.w * 0.4 };
                assert_eq!(a.hit(&f, at, q.y - off + q.h / 2.0).map(|h| h.0), q.hit, "{name}: something lies over it");
                hits.extend(q.hit);
            }
            assert!(!hits.is_empty(), "{name}: there is nothing to press");
        });
        hits.dedup();
        for hit in hits {
            put(&mut world(), &mut |a| {
                let state = |a: &Front| (said(a, &f), a.store.message.clone(), a.store.fetching.len(), a.store.refreshing, a.find.open, a.typing(), a.question.is_some());
                let was = state(a);
                let asked = a.act(&f, hit);
                // (a star without a Mac leads to the agent, and Open to the application: the test sees neither)
                assert!(asked.is_some() || state(a) != was || matches!(hit, Hit::Star | Hit::Start(_)), "{name}: {hit:?} does nothing");
                if let Some(Ask::Open(scr, _)) = asked {
                    a.open(&f, scr, Some(hit));
                    assert!(!said(a, &f).is_empty() || scr == Scr::Full, "{name}: {hit:?} leads to an empty page");
                }
            });
        }
    }
}

#[test]
fn a_version_is_its_number() {
    for (tag, says) in [("v1.2", "1.2"), ("1.2.3", "1.2.3"), ("violetos-aarch64-v0.23.0-beta", "0.23.0-beta"), ("release-2.0", "2.0"), ("V3", "3"), ("aarch64", "aarch64"), ("nightly", "nightly"), ("build-7", "build-7"), ("dev2.1", "dev2.1"), ("", "")] {
        assert_eq!(version(tag), says, "{tag}");
    }
}

/// How far two pictures are from each other: the mean step a colour makes, of 255.
fn apart(a: &Canvas, b: &Canvas) -> f64 {
    let step = |a: u32, b: u32| [0, 8, 16].iter().map(|s| (a >> s & 255).abs_diff(b >> s & 255) as u64).sum::<u64>();
    a.px.iter().zip(&b.px).map(|(a, b)| step(*a, *b)).sum::<u64>() as f64 / (a.px.len() * 3) as f64
}

/// The real clock again, once this is gone.
struct Real;
impl Drop for Real {
    fn drop(&mut self) {
        violet::frame::stands_at(None);
    }
}

/// A store under a show, with a clock of its own, on which its movements begin too: it runs as fast as the frames are drawn, and is set back to the
/// real one, which other things go by (what fades, what came), whenever all stands.
struct Stage<'a> {
    _real: Real,
    app: Front<'a>,
    show: Show,
    c: Canvas,
    at: Instant,
    /// The finger's own clock (µs).
    t: u64,
    f: &'a Typography,
    fonts: &'a Fonts,
}
impl<'a> Stage<'a> {
    fn new(store: &'a mut Store, f: &'a Typography, fonts: &'a Fonts) -> Stage<'a> {
        let mut app = front(store, f);
        app.still = false;
        let mut stage = Stage { _real: Real, app, show: Show::new(), c: Canvas::new(violet::W, violet::H), at: violet::frame::time(), t: 1_000_000, f, fonts };
        stage.stand();
        stage
    }
    /// Everything stands, and is drawn.
    fn stand(&mut self) {
        self.show.settle(&mut self.app);
        self.go(0);
        self.set_back();
    }
    fn set_back(&mut self) {
        violet::frame::stands_at(None);
        self.at = violet::frame::time();
        self.app.now = self.at;
        violet::frame::stands_at(Some(self.at));
    }
    /// One frame, so much later: how high what was drawn again is, in pixels.
    fn go(&mut self, ms: u64) -> i32 {
        self.at += Duration::from_millis(ms);
        self.t += 1000 * ms;
        violet::frame::stands_at(Some(self.at));
        self.show.after(&mut self.app, self.f, self.fonts);
        self.show.frame(&mut self.app, &mut self.c, self.f, self.fonts, self.at).map_or(0, |r| r.y1 - r.y0)
    }
    /// A finger, as the loop hears of it.
    fn touch(&mut self, kind: u16, x: f32, y: f32) -> Option<Ask> {
        if self.show.touched(&mut self.app, self.f, self.fonts, &self.c, kind, x, y, self.t) {
            return None;
        }
        let ask = self.app.touch(self.f, kind, x, y, self.t);
        if self.app.quiet { self.show.touched = true } else { self.show.dirty = true }
        ask
    }
    /// It goes from (x, y) by (dx, dy) in twelve frames, and stays there.
    fn goes(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        self.touch(TOUCH_DOWN, x, y);
        for k in 1..=12 {
            self.go(16);
            self.touch(TOUCH_MOVE, x + dx * k as f32 / 12.0, y + dy * k as f32 / 12.0);
        }
        self.go(16);
    }
    /// Nothing moves any more, on the frames' own clock, which only goes forward here; and all of it stands, at once.
    fn settles(&mut self) {
        let n = (0..600).take_while(|_| {
            // (a row that was pressed gets lighter again on the real clock)
            let fades = self.app.fading.moving();
            if fades { std::thread::sleep(Duration::from_millis(4)) }
            self.show.moving(&self.app) && { self.go(16); true }
        });
        assert!(n.count() < 600, "it comes to rest");
    }
    fn stands(&mut self) {
        self.show.settle(&mut self.app);
        self.go(16);
        self.settles();
    }
    /// Nothing moves: in how many turns what lies under this page is drawn.
    fn rests(&mut self) -> usize {
        (0..40).take_while(|_| self.show.ahead(&mut self.app, self.f, self.fonts)).count()
    }
    /// Where the left edge of what is in front stands (points); None: nothing is on its way.
    fn left(&self) -> Option<f32> {
        self.show.progress().map(|p| (1.0 - p.0) * 360.0)
    }
    /// It runs to its end: how large the last step was, into what stands there, and the largest of the five before it.
    fn end(&mut self) -> (f64, f64) {
        for _ in 0..8 {
            self.go(40);
        }
        let mut steps = vec![0.0; 6];
        for _ in 0..90 {
            let mut was = Canvas::new(violet::W, violet::H);
            was.copy_rows(&self.c, 0, violet::H as i32);
            if self.go(16) == 0 {
                break;
            }
            steps.push(apart(&was, &self.c));
        }
        assert!(!self.show.moving(&self.app), "it comes to rest");
        self.set_back();
        let last = steps.pop().unwrap_or_default();
        (last, steps.iter().rev().take(5).fold(0.0, |a, b| b.max(a)))
    }
}

/// Each movement, run to its end: the last step into what stands there is as small as the ones before it. (A phone that lands under
/// the head, a page that is drawn a little otherwise while it moves, a sign that begins again: all of that is a jump here.)
#[test]
fn no_movement_ends_with_a_jump() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    type Do<'a> = &'a dyn Fn(&mut Stage);
    let open = |name: &'static str| {
        move |s: &mut Stage| {
            let n = no(&s.app, name);
            s.show.opens(&mut s.app, s.f, s.fonts, Scr::App(n), Hit::App(n));
        }
    };
    // (the page of its versions comes out of the figure, and its row opens)
    let versions = |s: &mut Stage| {
        let n = no(&s.app, "Dead West");
        let repo = s.app.app(n).unwrap().repo.clone();
        s.app.kept.learn(&repo, fits(figures(&[412, 792, 3], &[])), violet::time::now_utc(), 1);
        has(&mut s.app, "dead-west", "v1.2");
        s.app.open(s.f, Scr::App(n), Some(Hit::App(n)));
        s.stand();
        s.show.opens(&mut s.app, s.f, s.fonts, Scr::Versions(n), Hit::Versions(From::Downloads));
    };
    let behind = |s: &mut Stage| {
        s.app.go_behind(s.f, true);
        s.stand();
    };
    let close = |s: &mut Stage| s.show.closes(&mut s.app, s.f, s.fonts);
    let all: [(&str, Do, Do); 14] = [
        ("the search opens", &|_| {}, &|s| s.app.search(s.f, true)),
        ("it closes with something found", &|s| {
            s.app.search(s.f, true);
            s.app.key(s.f, Key::Typed('d'));
            s.stand();
        }, &|s| s.app.search(s.f, false)),
        ("something is found", &|s| {
            s.app.search(s.f, true);
            s.stand();
        }, &|s| s.app.key(s.f, Key::Typed('d'))),
        ("another category", &|s| s.app.shop.list().set(70.0), &|s| s.app.turn_to(s.f, 1)),
        ("the phone key", &|_| {}, &|s| s.show.turns(&mut s.app, s.f, true)),
        ("back from there", &behind, &|s| s.show.turns(&mut s.app, s.f, false)),
        ("an application opens", &|_| {}, &open("Dead West")),
        ("it goes back to the second row", &|s| {
            open("Dunes")(s);
            s.stand();
        }, &close),
        ("one opens out of its row", &behind, &open("Dead West")),
        ("and closes", &|s| {
            behind(s);
            open("Dead West")(s);
            s.stand();
        }, &close),
        ("its versions", &|_| {}, &versions),
        ("a row of them", &|s| {
            versions(s);
            s.stand();
        }, &|s| drop(s.app.act(s.f, Hit::Row(1)))),
        ("a question", &behind, &|s| {
            let n = no(&s.app, "Capta");
            s.app.act(s.f, Hit::Delete(n));
        }),
        ("and no", &|s| {
            behind(s);
            let n = no(&s.app, "Capta");
            s.app.act(s.f, Hit::Delete(n));
            (0..60).for_each(|_| drop(s.go(16)));
            s.set_back();
        }, &|s| {
            s.app.touch(s.f, TOUCH_DOWN, KEEP.0, KEEP.1, 1_000);
            s.app.touch(s.f, TOUCH_UP, KEEP.0, KEEP.1, 60_000);
            s.show.touched = true;
        }),
    ];
    for (name, set, begin) in all {
        let mut store = world();
        let mut stage = Stage::new(&mut store, &f, &fonts);
        // (what boils by itself is no part of it)
        stage.app.since -= Duration::from_secs(5);
        set(&mut stage);
        if stage.app.question.is_none() {
            stage.stand();
        }
        // (as the program does while nothing moves: it must not touch what is still needed)
        stage.show.ready(&mut stage.app, &f);
        begin(&mut stage);
        let (last, before) = stage.end();
        // (what boils and what goes the last third of a pixel is not to be seen: a phone that is suddenly under the head makes more than 1)
        assert!(last < 1.2 * before + 0.3, "{name}: the last step is {last:.2} of 255 a pixel, those before it {before:.2}");
    }
}

#[test]
fn what_is_on_its_way_can_be_turned_round_and_scrolled() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    let n = no(&s.app, "Dead West");
    s.show.opens(&mut s.app, &f, &fonts, Scr::App(n), Hit::App(n));
    s.show.sets_out(&s.app, &f, &fonts);
    s.go(60);
    let half = s.show.progress().unwrap().0;
    assert!(half > 0.1 && half < 0.95, "{half}");
    // back before it is there: from where it is
    s.show.closes(&mut s.app, &f, &fonts);
    assert_eq!((s.show.progress().unwrap().0, s.app.scr()), (half, Scr::Kind(0)));
    s.end();
    assert!(!s.show.on_its_way() && s.app.stack.is_empty());

    // a finger scrolls it while it opens: it is there as far down as the finger has it
    s.show.opens(&mut s.app, &f, &fonts, Scr::App(n), Hit::App(n));
    s.show.sets_out(&s.app, &f, &fonts);
    s.go(40);
    s.app.touch(&f, TOUCH_DOWN, 180.0, 600.0, 1_000);
    s.app.touch(&f, TOUCH_MOVE, 180.0, 580.0, 17_000);
    s.app.touch(&f, TOUCH_MOVE, 180.0, 540.0, 33_000);
    s.go(16);
    let down = s.app.list_ref().shown();
    assert!(s.show.on_its_way() && down > 20.0 && s.show.progress().unwrap().1[0] == down, "{down}");
    s.app.touch(&f, TOUCH_UP, 180.0, 540.0, 300_000);
    s.end();
    assert!(!s.show.on_its_way());
}

#[test]
fn a_finger_from_the_left_edge_draws_back_whatever_is_in_front() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    assert!(!s.show.may_go_back(&s.app), "there is nothing behind the first page");
    let pull = |s: &mut Stage, far: f32, leave: bool| {
        assert!(s.show.may_go_back(&s.app));
        for i in 0..=4 {
            s.show.drawn_to(&mut s.app, &f, &fonts, &s.c, far * i as f32 / 4.0);
            s.go(16);
        }
        s.show.let_go(&mut s.app, &f, leave, 0.0);
        s.end();
    };
    let n = no(&s.app, "Dead West");
    s.app.go_behind(&f, true);
    s.stand();
    // what is behind the phone key: it comes back, it goes, and what opens after that opens
    pull(&mut s, 200.0, false);
    assert!(s.app.behind);
    s.show.opens(&mut s.app, &f, &fonts, Scr::App(n), Hit::App(n));
    s.end();
    assert_eq!(s.app.scr(), Scr::App(n));
    pull(&mut s, 150.0, false);
    assert_eq!(s.app.scr(), Scr::App(n));
    pull(&mut s, 400.0, true);
    assert_eq!(s.app.scr(), Scr::My);
    pull(&mut s, 400.0, true);
    assert_eq!(s.app.scr(), Scr::Kind(0));
    // the search ends
    s.app.search(&f, true);
    s.end();
    pull(&mut s, 300.0, false);
    assert!(s.app.find.open);
    pull(&mut s, 300.0, true);
    assert!(!s.app.find.open);
}

/// The owner, 26 December: the way back is the same everywhere. Whatever is in front goes to the right with a finger, from anywhere on it, one to one:
/// a page, also one that came out of a phone; what is behind the phone key; the search; a picture as large as the glass. What lies under it
/// was drawn before anybody touched it, and is what stands there in the end.
#[test]
fn whatever_is_in_front_is_swiped_back_from_anywhere() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    type Set<'a> = &'a dyn Fn(&mut Stage);
    let open = |s: &mut Stage, scr: Scr, by: Hit| {
        s.show.opens(&mut s.app, s.f, s.fonts, scr, by);
        s.settles();
    };
    let all: [(&str, Set, Scr); 6] = [
        ("an application", &|s| {
            let n = no(&s.app, "Dead West");
            open(s, Scr::App(n), Hit::App(n));
        }, Scr::Kind(0)),
        ("a picture on that", &|s| {
            let n = no(&s.app, "Dead West");
            open(s, Scr::App(n), Hit::App(n));
            open(s, Scr::Full, Hit::Full);
        }, Scr::App(0)),
        ("behind the phone key", &|s| {
            s.app.go_behind(s.f, true);
            s.stands();
        }, Scr::Kind(0)),
        ("its versions", &|s| {
            let n = no(&s.app, "Dead West");
            open(s, Scr::App(n), Hit::App(n));
            open(s, Scr::Versions(n), Hit::Versions(From::Downloads));
        }, Scr::App(0)),
        ("the search with something found", &|s| {
            s.app.search(s.f, true);
            s.app.key(s.f, Key::Typed('d'));
            s.stands();
        }, Scr::Kind(0)),
        ("a page from the search", &|s| {
            s.app.search(s.f, true);
            s.app.key(s.f, Key::Typed('d'));
            s.stands();
            let n = no(&s.app, "Dead West");
            open(s, Scr::App(n), Hit::App(n));
        }, Scr::Found),
    ];
    for (name, set, under) in all {
        let mut store = world();
        let mut s = Stage::new(&mut store, &f, &fonts);
        // (the signs have drawn themselves)
        s.app.since -= Duration::from_secs(5);
        set(&mut s);
        s.app.since -= Duration::from_secs(5);
        s.stands();
        assert_eq!(s.rests(), 8, "{name}: drawn ahead in eight parts");
        let ahead = s.show.pictures()[2].px.to_vec();
        s.goes(170.0, 330.0, 120.0, 9.0);
        let left = s.left().unwrap_or_else(|| panic!("{name}: it goes with the finger"));
        assert!((left - violet::faceplate::back::along(120.0)).abs() < 0.51, "{name}: {left}");
        assert!(s.show.pictures()[1].px[..] == ahead[..], "{name}: what lies under it was there");
        // it comes back, slowly; then it is thrown
        for k in 1..=12 {
            s.touch(TOUCH_MOVE, 290.0 - 9.5 * k as f32, 339.0);
            s.go(16);
        }
        s.touch(TOUCH_UP, 176.0, 339.0);
        s.settles();
        assert!(s.left().is_none() && s.app.scr() != under, "{name}: it stays");
        s.goes(170.0, 330.0, 120.0, 9.0);
        s.touch(TOUCH_UP, 290.0, 339.0);
        let is = |scr: Scr| if let (Scr::App(_), Scr::App(_)) = (scr, under) { true } else { scr == under };
        assert!(is(s.app.scr()), "{name}: {:?}", s.app.scr());
        let frames = (0..60).take_while(|_| s.left().is_some() && { s.go(16); true }).count();
        assert!((4..=18).contains(&frames), "{name}: gone after {frames} frames");
        s.settles();
        let (stood, _) = (std::mem::replace(&mut s.c, Canvas::new(violet::W, violet::H)), s.show.dirty = true);
        s.go(0);
        assert!(apart(&stood, &s.c) == 0.0, "{name}: it is the page as it stands: {:?}", violet::still::differs(&stood, violet::Rect::new(0, 0, 720, 1600), &s.c, (0, 0)));
    }
}

/// What scrolls there scrolls, what is touched is touched, and for neither anything is drawn that a swipe would need. What is pushed sideways is.
#[test]
fn a_finger_that_scrolls_taps_or_pushes_swipes_nothing() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    // the first page has none to go back to: it is pushed to the next category
    s.goes(300.0, 400.0, -200.0, 6.0);
    assert!(s.left().is_none() && s.app.shop.at() > 0.4);
    s.touch(TOUCH_UP, 100.0, 406.0);
    s.settles();
    s.app.shop.put(0);
    let n = no(&s.app, "Dead West");
    s.app.open(&f, Scr::App(n), None);
    s.stands();
    assert_eq!(s.rests(), 8);
    s.show.pictures()[0].px.fill(0xFF12_3456);
    let under = s.show.pictures()[2].px.to_vec();
    s.goes(180.0, 500.0, 10.0, -180.0);
    assert!(s.left().is_none() && s.app.list_ref().offset() > 150.0, "{}", s.app.list_ref().offset());
    s.touch(TOUCH_UP, 190.0, 320.0);
    s.settles();
    s.app.list().set(0.0);
    // the phone on it is touched by a finger that rolls: its picture opens
    s.app.pics.insert(key_of(&s.app, "Dead West"), Picture::of(vec![0xFF33_6699; 360 * 800]));
    s.stands();
    let ask = (s.touch(TOUCH_DOWN, 180.0, 260.0), s.touch(TOUCH_MOVE, 187.0, 262.0), s.touch(TOUCH_UP, 189.0, 262.0)).2;
    assert_eq!(ask, Some(Ask::Open(Scr::Full, Hit::Full)));
    assert!(s.show.pictures()[0].px.iter().all(|c| *c == 0xFF12_3456) && s.show.pictures()[2].px[..] == under[..], "for neither anything was drawn");
    // the leaderboard is pushed back to My apps, and that forth to it; the other way My apps is swiped back. From the edge both are
    s.app.stack.clear();
    s.app.go_behind(&f, true);
    s.app.phone.put(1);
    s.stands();
    s.goes(120.0, 400.0, 150.0, 5.0);
    assert!(s.left().is_none() && s.app.phone.at() < 0.8, "{}", s.app.phone.at());
    s.touch(TOUCH_UP, 270.0, 405.0);
    s.settles();
    s.app.phone.put(0);
    s.stands();
    s.goes(300.0, 400.0, -150.0, 5.0);
    assert!(s.left().is_none() && s.app.phone.at() > 0.2);
    s.app.cancel_touch();
    s.app.phone.put(1);
    s.stands();
    s.goes(6.0, 400.0, 150.0, 5.0);
    assert!(s.left().is_some_and(|x| (x - 150.0).abs() < 1.0));
    s.touch(TOUCH_UP, 156.0, 405.0);
    s.settles();
    assert!(!s.app.behind);
    // on the white tile in the bar, and on the keyboard, a finger is theirs
    s.app.go_behind(&f, true);
    s.app.phone.put(0);
    s.stands();
    s.goes(120.0, LINE, 150.0, 2.0);
    assert!(s.left().is_none() && s.app.phone.at() > 0.5, "{}", s.app.phone.at());
    s.app.cancel_touch();
    s.app.go_behind(&f, false);
    s.app.search(&f, true);
    s.settles();
    s.goes(100.0, 640.0, 150.0, 2.0);
    assert!(s.left().is_none() && s.app.find.open);
}

/// Two swipes one after the other are two pages, as fast as one likes; and a page that is still on its way in from the right goes back from there.
#[test]
fn one_swipe_may_follow_another_at_once() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    let n = no(&s.app, "Dead West");
    s.app.go_behind(&f, true);
    s.app.open(&f, Scr::App(n), None);
    s.stands();
    s.goes(170.0, 330.0, 120.0, 4.0);
    s.touch(TOUCH_UP, 290.0, 334.0);
    (0..3).for_each(|_| drop(s.go(16)));
    assert!(s.left().is_some() && s.app.scr() == Scr::My);
    s.goes(170.0, 330.0, 120.0, 4.0);
    assert!(s.left().is_some_and(|x| (x - 120.0).abs() < 1.0), "{:?}", s.left());
    s.touch(TOUCH_UP, 290.0, 334.0);
    s.settles();
    assert!(!s.app.behind && s.app.stack.is_empty());
    s.show.opens(&mut s.app, &f, &fonts, Scr::Add, Hit::Go);
    (0..3).for_each(|_| drop(s.go(16)));
    let was = s.left().unwrap();
    assert!(was > 60.0, "{was}");
    // (a tap on what is not there yet is nobody's)
    s.touch(TOUCH_DOWN, 180.0, 756.0);
    assert_eq!(s.touch(TOUCH_UP, 180.0, 756.0), None);
    s.goes(170.0, 330.0, 150.0, 4.0);
    s.touch(TOUCH_UP, 320.0, 334.0);
    s.settles();
    assert!(s.app.stack.is_empty());
}

/// Two pages were drawn in the turn in which a finger lifted. What lies under the one that comes is drawn from the touch on, a part a turn, the other one before it sets out; what is on the glass stands meanwhile, and both are dot for dot
/// what they are drawn at once.
#[test]
fn a_page_that_opens_is_drawn_a_part_a_turn() {
    let _held = hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut both: Vec<[Vec<u32>; 2]> = Vec::new();
    for touched in [false, true] {
        let mut store = world();
        let mut s = Stage::new(&mut store, &f, &fonts);
        let n = no(&s.app, "Dead West");
        let [x, y, w] = s.app.origin(&f, s.app.scr(), 0.0, Hit::App(n)).unwrap().1.unwrap().at;
        let glass = s.c.px.to_vec();
        let mut turns = 0;
        if touched {
            s.touch(TOUCH_DOWN, x + w / 2.0, y + w);
            assert_eq!(s.app.pressed, Some(Hit::App(n)));
            while s.show.prepares(&s.app, &f, &fonts) { turns += 1 }
            assert_eq!(turns, 8, "what will lie under it");
            assert!(s.touch(TOUCH_UP, x + w / 2.0, y + w) == Some(Ask::Open(Scr::App(n), Hit::App(n))));
        }
        s.show.opens(&mut s.app, &f, &fonts, Scr::App(n), Hit::App(n));
        assert!(s.show.opening() && s.show.on_its_way() && s.show.progress().is_none() && s.c.px[..] == glass[..], "nothing moves yet");
        let mut more = 0;
        while s.show.opens_on(&s.app, &f, &fonts) { more += 1 }
        assert_eq!(more, 16 - turns, "and what is there is not drawn again");
        assert!(!s.show.opening() && s.show.progress().is_some_and(|p| p.0 == 0.0));
        let [a, b, _] = s.show.pictures();
        both.push([a.px.to_vec(), b.px.to_vec()]);
    }
    assert!(both[0] == both[1]);
    // drawn at once they are the same
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    let n = no(&s.app, "Dead West");
    s.show.opens(&mut s.app, &f, &fonts, Scr::App(n), Hit::App(n));
    s.show.sets_out(&s.app, &f, &fonts);
    s.show.settle(&mut s.app);
    let key = s.app.app(n).unwrap().key.clone();
    let [a, ..] = s.show.pictures();
    a.px.fill(0);
    crate::show::still(&s.app, a, &f, &fonts, Scr::App(n), 0.0, false, Some(&key));
    assert!(a.px[..] == both[0][0][..]);
}

#[test]
fn only_what_moved_is_drawn_again() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    assert_eq!(s.go(16), 0, "nothing moves");
    // a page that is there while its phone still goes on: the phone's own place and its key
    let n = no(&s.app, "Dead West");
    s.show.opens(&mut s.app, &f, &fonts, Scr::App(n), Hit::App(n));
    s.show.sets_out(&s.app, &f, &fonts);
    s.go(220);
    s.go(16);
    let late = s.go(16);
    assert!(s.show.on_its_way() && late > 0 && late < 1000, "{late}");
}

/// A key under a finger is drawn again by itself, and the picture is dot for dot what the whole page drawn anew is.
#[test]
fn a_key_answers_by_itself_and_leaves_nothing_behind() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.since -= Duration::from_secs(5);
    let whole = |s: &mut Stage| {
        let (was, rooms) = (s.show.dirty, s.go(0));
        let mut kept = Canvas::new(violet::W, violet::H);
        kept.copy_rows(&s.c, 0, violet::H as i32);
        s.show.dirty = true;
        s.go(0);
        assert!(!was && rooms >= 0);
        apart(&kept, &s.c)
    };
    let n = no(&s.app, "Dunes");
    type Place<'a> = (&'a str, Option<Scr>, (f32, f32), bool);
    let places: [Place; 6] = [
        ("the plus", None, (326.0, 66.0), true),
        ("the search", None, (GLASS, LINE), true),
        ("a phone", None, (100.0, 300.0), false),
        ("install", Some(Scr::App(n)), (240.0, 0.0), true),
        ("the star", Some(Scr::App(n)), (40.0, 0.0), true),
        ("the way back", Some(Scr::App(n)), (34.0, 66.0), true),
    ];
    for (name, scr, (x, mut y), key) in places {
        s.app.stack.clear();
        if let Some(scr) = scr {
            s.app.open(&f, scr, None);
        }
        if y == 0.0 {
            y = s.app.page(&f, s.app.scr()).put.iter().find(|q| matches!(q.el, El::Arrival(..))).unwrap().y + 30.0;
        }
        s.app.since -= Duration::from_secs(5);
        s.stand();
        s.go(16);
        assert_eq!(s.app.touch(&f, TOUCH_DOWN, x, y, 1_000), None);
        assert!(s.app.quiet, "{name}: nothing but that");
        s.show.touched = true;
        let high = s.go(16);
        assert!(high > 0 && high < if key { 200 } else { 1000 }, "{name}: only it is drawn again: {high}");
        (0..8).for_each(|_| drop(s.go(16)));
        let pressed = s.app.press.of(&s.app.pressed.unwrap());
        assert_eq!(pressed.grow > 0.95, key, "{name}: {pressed:?}");
        assert!(whole(&mut s) == 0.0, "{name}: down");
        // the finger moves on it: it stays where it is, and stays down
        for (i, dx) in [4.0f32, 9.0, 15.0].into_iter().enumerate() {
            s.app.touch(&f, TOUCH_MOVE, x + dx, y, 20_000 + 16_000 * i as u64);
            s.show.touched |= s.app.quiet;
            s.go(16);
        }
        if key {
            (0..12).for_each(|_| drop(s.go(16)));
            let hit = s.app.pressed.expect(name);
            assert!(s.app.press.of(&hit).grow > 0.95, "{name}: {:?}", s.app.press.of(&hit));
            assert!(whole(&mut s) == 0.0, "{name}: held");
        }
        s.app.cancel_touch();
        s.show.touched = true;
        s.go(16);
        if !key {
            // (a row fades by the real clock)
            std::thread::sleep(Duration::from_millis(260));
        }
        (0..90).for_each(|_| drop(s.go(16)));
        assert!(!s.show.moving(&s.app), "{name}: it comes to rest: {} {} {}", s.show.touched, s.app.flows(), s.app.stars.moving());
        assert!(whole(&mut s) == 0.0, "{name}: at rest");
        s.set_back();
    }
}

/// A picture of hard edges, for a phone that is to go out of focus.
fn harsh() -> Picture {
    Picture::of((0..pics::W * pics::H).map(|i| if (i % pics::W / 8 + i / pics::W / 8) % 2 == 0 { 0xFFF0_C040 } else { 0xFF10_2060 }).collect())
}
/// The page of `name` as an application of which there is a picture, or none.
fn stage_of<'a>(store: &'a mut Store, f: &'a Typography, fonts: &'a Fonts, name: &str, picture: bool) -> (Stage<'a>, String) {
    let mut s = Stage::new(store, f, fonts);
    let (n, key) = (no(&s.app, name), key_of(&s.app, name));
    if picture { drop(s.app.pics.insert(key.clone(), harsh())) } else { drop(s.app.none.insert(key.clone())) }
    s.app.open(f, Scr::App(n), None);
    s.app.since -= Duration::from_secs(5);
    s.stand();
    s.go(16);
    (s, key)
}
/// How far out of focus the picture on the page in front is.
fn blur(app: &Front, f: &Typography) -> f32 {
    app.page(f, app.scr()).put.iter().find_map(|q| if let El::Phone { focus, .. } = &q.el { Some(focus.blur) } else { None }).unwrap()
}
/// (The owner's phone, 28 December: from 0.9 s after the first letter on pictures were unpacked in the middle of quick typing.) A letter after a letter is a movement of its own, and while phones go to their places for one nothing is asked for and
/// nothing let go of, however fast letters come; once they stand, all that the page needs is asked for.
#[test]
fn nothing_is_asked_for_while_phones_make_room_for_a_letter() {
    let _held = hold_worn();
    let (mut store, f, fonts) = (world(), Typography::load(), Fonts::faceplate());
    let mut s = Stage::new(&mut store, &f, &fonts);
    let loops = |s: &mut Stage, frames: usize| {
        for _ in 0..frames {
            s.go(16);
            s.app.pictures(s.f);
        }
    };
    loops(&mut s, 4);
    s.app.search(&f, true);
    loops(&mut s, 90);
    // (none of them is there yet, so whatever is looked for wants its own)
    let has = |s: &Stage| (s.app.looks.asks().len(), s.app.pics.len());
    let mut moved = 0;
    for (key, wait) in [('d', 38), ('e', 12), ('a', 12), ('d', 38), ('<', 9), ('<', 9), ('<', 20), ('<', 38), ('m', 38)] {
        violet::shop::pics::moves(false, false);
        s.app.key(&f, if key == '<' { Key::Back } else { Key::Typed(key) });
        assert!(violet::shop::pics::something_moves(), "{key}: from the letter on, not from the first picture after it");
        let before = has(&s);
        for _ in 0..wait {
            loops(&mut s, 1);
            if s.app.sift.moving() {
                moved += 1;
                assert_eq!(has(&s), before, "{key}");
            }
        }
    }
    assert!(moved > 100, "{moved}");
    s.app.pics.clear();
    s.app.looks.again(&|_| false);
    s.app.key(&f, Key::Back);
    s.app.key(&f, Key::Typed('d'));
    loops(&mut s, 1);
    assert_eq!((has(&s), s.app.sift.moving()), ((0, 0), true));
    loops(&mut s, 80);
    assert!(s.app.find.found.iter().take(4).all(|k| s.app.looks.asks().contains(k)) && has(&s).0 > 4, "{:?}", has(&s));
    violet::shop::pics::moves(false, false);
}

/// What is on the screen is what the page drawn anew would be.
fn is_whole(s: &mut Stage) -> bool {
    let mut kept = Canvas::new(violet::W, violet::H);
    kept.copy_rows(&s.c, 0, violet::H as i32);
    let was = std::mem::replace(&mut s.show.dirty, true);
    s.go(0);
    s.show.dirty = was;
    kept.px[..] == s.c.px[..]
}

/// (The owner, 25 December: "all this wave going is ugly, not subtle and nice really, all bad. New ones please", and "really soft blur,
/// sexy, satisfying".) Touched, the picture goes out of focus, or the sign where there is none; it comes back with what comes; and in the
/// end it is, dot for dot, what stood there. Nothing else on the page is touched, and nothing is drawn that is no other than before.
#[test]
fn what_comes_comes_into_focus_on_its_page() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    for picture in [true, false] {
        let mut store = world();
        let (mut s, key) = stage_of(&mut store, &f, &fonts, "Dunes", picture);
        let mut before = Canvas::new(violet::W, violet::H);
        before.copy_rows(&s.c, 0, violet::H as i32);
        assert!((0..30).all(|_| s.go(16) == 0), "nothing moves");
        // where the phone's screen and the key are: all that may be another
        let screen = |x: i32, y: i32| (180..540).contains(&x) && (220..1020).contains(&y);
        let line = s.app.page(&f, s.app.scr()).put.iter().find(|q| matches!(q.el, El::Arrival(..))).map(|q| (q.x * 2.0, q.y * 2.0, (q.x + q.w) * 2.0, (q.y + q.h) * 2.0)).unwrap();
        let on_key = |x: i32, y: i32| (line.0..line.2).contains(&(x as f32)) && (line.1..line.3).contains(&(y as f32));
        let beside = |c: &Canvas| (0..c.px.len()).filter(|n| c.px[*n] != before.px[*n]).map(|n| ((n % violet::W) as i32, (n / violet::W) as i32)).find(|(x, y)| !screen(*x, *y) && !on_key(*x, *y));
        s.app.store.fetching.insert(key.clone(), Instant::now());
        s.app.store.downloading.insert(key.clone(), InstallStage::Checking);
        s.show.touched = true;
        let mut last = 0.0;
        for n in 0..28 {
            s.go(16);
            assert!(blur(&s.app, &f) >= last && beside(&s.c).is_none(), "{n}: {:?}", beside(&s.c));
            last = blur(&s.app, &f);
        }
        assert!(last > 14.5 && is_whole(&mut s), "out of focus within half a second: {last}");
        for pct in [0, 8, 30, 31, 77, 100] {
            s.app.store.downloading.insert(key.clone(), InstallStage::Downloading(pct));
            for _ in 0..45 {
                s.go(16);
                assert!(beside(&s.c).is_none(), "{pct}: {:?}", beside(&s.c));
            }
            assert!(blur(&s.app, &f) < last && is_whole(&mut s), "{pct}: {last} -> {}", blur(&s.app, &f));
            last = blur(&s.app, &f);
        }
        // it goes into its place, and if that takes a while the key says so
        s.app.store.downloading.insert(key.clone(), InstallStage::Installing);
        s.app.landing(Instant::now() - Duration::from_secs(1));
        for _ in 0..45 {
            s.go(16);
            assert!(beside(&s.c).is_none());
        }
        assert!(said(&s.app, &f).contains(&"[Installing]".to_string()) && is_whole(&mut s));
        last = blur(&s.app, &f);
        assert!((0.4..1.2).contains(&last), "one still sees that it is not in its place: {last}");
        // it is there: the picture itself, and Open
        s.app.store.fetching.clear();
        s.app.store.downloading.clear();
        s.app.apps.iter_mut().filter(|a| a.key == key).for_each(|a| a.here = true);
        for _ in 0..70 {
            s.go(16);
        }
        assert!(blur(&s.app, &f) == 0.0 && !s.show.moving(&s.app) && said(&s.app, &f).contains(&"[Open]".to_string()));
        assert!((220..1020).all(|y| (180..540).all(|x| s.c.get(x, y) == before.get(x, y))), "{picture}: the picture itself");
        assert!(is_whole(&mut s));
    }
}

/// A page that is opened, or left, while its download runs: its picture gets out of focus on its way there, and into it on its way back.
/// Neither where it lands nor where it sets off is there a jump: it moves as it does when nothing comes.
#[test]
fn a_page_is_opened_and_left_while_it_comes_without_a_jump() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    // every frame of a movement: how far it is from the one before, and whether the page was still on its way
    let film = |s: &mut Stage, frames: usize| -> Vec<(f64, bool)> {
        (0..frames).map(|_| {
            let mut was = Canvas::new(violet::W, violet::H);
            was.copy_rows(&s.c, 0, violet::H as i32);
            s.go(16);
            (apart(&was, &s.c), s.show.on_its_way())
        }).collect()
    };
    let (mut quiet, mut store) = (world(), world());
    let begin = |s: &mut Stage| {
        let (n, key) = (no(&s.app, "Dead West"), key_of(&s.app, "Dead West"));
        s.app.pics.insert(key.clone(), harsh());
        s.app.apps.iter_mut().filter(|a| a.key == key).for_each(|a| a.here = false);
        s.app.since -= Duration::from_secs(5);
        s.stand();
        (n, key)
    };
    let [mut q, mut s] = [&mut quiet, &mut store].map(|store| Stage::new(store, &f, &fonts));
    let ((n, key), _) = (begin(&mut s), begin(&mut q));
    let on_its_way = |s: &mut Stage, pct: u8| drop(s.app.store.downloading.insert(key.clone(), InstallStage::Downloading(pct)));
    on_its_way(&mut s, 25);
    let landing = |film: &[(f64, bool)]| film[film.iter().position(|w| !w.1).unwrap()].0;
    let [plain, opens] = [&mut q, &mut s].map(|s| {
        s.set_back();
        s.show.opens(&mut s.app, &f, &fonts, Scr::App(n), Hit::App(n));
        film(s, 60)
    });
    let lands = opens.iter().position(|w| !w.1).unwrap();
    assert!(landing(&opens) < landing(&plain) + 0.1 && opens[lands + 1..lands + 10].iter().all(|w| w.0 < 0.3), "{:?}, and when nothing comes {}", &opens[lands - 5..lands + 10], landing(&plain));
    let there = blur(&s.app, &f);
    assert!((4.0..11.0).contains(&there), "as far as it is: {there}");
    // it goes back, and the picture is sharp in the row it stood in
    let [plain, closes] = [&mut q, &mut s].map(|s| {
        s.set_back();
        s.show.closes(&mut s.app, &f, &fonts);
        film(s, 60)
    });
    assert!((0..6).all(|n| closes[n].0 < plain[n].0 + 0.5), "it sets off as it stood: {:?}, and when nothing comes {:?}", &closes[..6], &plain[..6]);
    assert!(landing(&closes) < landing(&plain) + 0.1, "{} and when nothing comes {}", landing(&closes), landing(&plain));
    // opened again after a while it shows what has come since, in the first frame it is seen in, and never less than before
    s.set_back();
    on_its_way(&mut s, 70);
    s.show.opens(&mut s.app, &f, &fonts, Scr::App(n), Hit::App(n));
    let again = blur(&s.app, &f);
    assert!(again < there && said(&s.app, &f).contains(&"[Installing]".to_string()), "{there} then {again}");
    film(&mut s, 60);
    // its picture as large as the glass is sharp whatever comes: that is what one touched it for
    s.set_back();
    s.show.opens(&mut s.app, &f, &fonts, Scr::Full, Hit::Full);
    film(&mut s, 50);
    let mut sharp = Canvas::new(violet::W, violet::H);
    pics::flying(&mut sharp, s.app.pics.get(&key), 0.0, 0.0, 360.0, 0.0);
    assert!((300..1500).step_by(7).all(|y| (40..700).step_by(7).all(|x| s.c.get(x, y) == sharp.get(x, y))));
}

/// What is on its way stands first in My apps, and a light runs through how much of it is there. Only that small key is drawn again, and while
/// the light rests nothing is.
#[test]
fn in_my_apps_a_light_runs_through_what_comes() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    let key = key_of(&s.app, "Dunes");
    s.app.since -= Duration::from_secs(5);
    s.app.go_behind(&f, true);
    s.app.store.downloading.insert(key.clone(), InstallStage::Downloading(47));
    s.stand();
    let row = |a: &Front| a.page(&f, Scr::My).put.iter().find_map(|q| if let El::Row { first, second, trail: Trail::Share(share), .. } = &q.el { Some((first.clone(), second.clone(), *share)) } else { None });
    assert_eq!(row(&s.app), Some(("Dunes".into(), "Installing".into(), 0.47)));
    let highs: Vec<i32> = (0..240).map(|_| s.go(16)).collect();
    assert!(highs.iter().all(|h| *h == 0 || *h == 80), "{highs:?}");
    let lit = highs.iter().filter(|h| **h > 0).count();
    assert!((195..225).contains(&lit), "it runs through it and rests: {lit} of 240");
    assert!(is_whole(&mut s));
    // it is put into its place
    s.app.store.downloading.insert(key, InstallStage::Installing);
    assert_eq!(row(&s.app), Some(("Dunes".into(), "Installing".into(), 1.0)));
    s.app.store.downloading.clear();
    assert!(row(&s.app).is_none() && !s.app.flows());
}

#[test]
fn a_finger_that_leaves_a_key_has_not_pressed_it_and_may_come_back() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    // the glass in the bar: off by more than 24 it is at rest, near it again it is pressed again
    app.touch(&f, TOUCH_DOWN, GLASS, LINE, 1_000);
    app.touch(&f, TOUCH_MOVE, GLASS, 690.0, 20_000);
    assert_eq!(app.pressed, None);
    app.touch(&f, TOUCH_MOVE, GLASS - 6.0, 716.0, 40_000);
    assert_eq!(app.pressed, Some(Hit::Glass));
    app.touch(&f, TOUCH_UP, GLASS - 6.0, 690.0, 60_000);
    assert!(app.find.open, "as it stood when the finger lifted");
    app.search(&f, false);
    finger(&mut app, &f, &[(GLASS, LINE), (GLASS, 690.0)]);
    assert!(!app.find.open);
    // a thumb that rolls on the plus has pressed it; one that goes up from there has the page
    assert_eq!(finger(&mut app, &f, &[(326.0, 66.0), (314.0, 70.0)]), Some(Ask::Open(Scr::Add, Hit::Plus)));
    assert_eq!(finger(&mut app, &f, &[(326.0, 66.0), (326.0, 30.0)]), None);
    app.list().set(0.0);
    // the one on a page that scrolls: to the side it stays pressed, up it is the list's
    let n = no(&app, "Dunes");
    app.open(&f, Scr::App(n), None);
    let y = app.page(&f, app.scr()).put.iter().find(|q| matches!(q.el, El::Star(_))).unwrap().y + 30.0;
    app.touch(&f, TOUCH_DOWN, 40.0, y, 1_000);
    app.touch(&f, TOUCH_MOVE, 60.0, y + 3.0, 20_000);
    assert_eq!((app.pressed, app.list_ref().offset()), (Some(Hit::Star), 0.0));
    app.touch(&f, TOUCH_MOVE, 60.0, y - 40.0, 40_000);
    assert_eq!(app.pressed, None);
    app.touch(&f, TOUCH_MOVE, 60.0, y - 60.0, 60_000);
    assert!(app.list_ref().offset() > 10.0, "{}", app.list_ref().offset());
    assert_eq!(app.touch(&f, TOUCH_UP, 60.0, y, 80_000), None);
}

mod preview {
    use super::*;

    const HOME: &str = "agent\tAgent\narcade\tArcade\ncalculator\tCalculator\nchess\tChess\ncompass\tCompass\nmusic\tMusic\nnotes\tNotes\nsettings\tSettings\nmoonlander\tMoon Lander\nhypernova\tHypernova\nmeld\tMeld\norbit\tOrbit\nplaniko\tPlaniko\npebbles\tPebbles\nrounds\tRounds\nsunslip\tSunslip\n";
    const INSTALLED: &str = ".free\t9000000\t\nmoonlander\t900000\tMoon Lander\nhypernova\t700000\tHypernova\nmeld\t400000\tMeld\norbit\t300000\tOrbit\nplaniko\t1500000\tPlaniko\nrounds\t300000\tRounds\nsunslip\t410000\tSunslip\n";
    const NOW: i64 = 1_798_196_400;

    fn store(dir: &str) -> Store {
        let mut store = Store::new();
        store.remote = crate::github::parse_search_json(&std::fs::read(format!("{dir}/search.json")).unwrap()).unwrap();
        store.entries = catalogue::build_with_state(HOME, "@agent\ncaps: net\n@music\ncaps: net audio-out\n@chess\ncaps:\n", INSTALLED, &store.remote);
        store
    }

    /// Every picture there is, read once.
    fn pictures(app: &mut Front, dir: &str) {
        static READ: Mutex<BTreeMap<String, Option<Vec<u32>>>> = Mutex::new(BTreeMap::new());
        let all: Vec<(String, String)> = app.apps.iter().map(|a| (a.key.clone(), a.id.clone())).collect();
        for (key, id) in all {
            let mut read = READ.lock().unwrap();
            let px = read.entry(key.clone()).or_insert_with(|| std::fs::read(format!("{dir}/p/{key}.png")).ok().and_then(|raw| pics::phone_in(&raw)).or_else(|| looks::picture(&id)));
            match px {
                Some(px) => drop(app.pics.insert(key, Picture::ready_at(px.clone(), &[150.0]))),
                None => drop(app.none.insert(key)),
            }
        }
    }

    /// What GitHub said of what its owner made.
    fn figures(app: &mut Front) {
        let now = violet::time::now_utc();
        let today = app.clock.day(now);
        let all: Vec<(String, u64)> = app.apps.iter().filter(|a| a.by == "Leanderlorenzo").map(|a| (a.repo.clone(), a.name.len() as u64)).collect();
        for (n, (repo, len)) in all.into_iter().enumerate() {
            let releases = (0..(n % 5 + 1).min(4)).map(|v| Release { tag: format!("v1.{}", (n % 5).min(3) - v), at: NOW - 86_400 * (5 + 9 * v as i64), downloads: [412, 531, 188, 73][v] * len / 7, fits: true, news: ["The glider leans into its turns, and its shadow runs along under it.", "It begins slower, so that one has learned it after one flight.", "", "First release."][v].into() }).collect();
            let f = Figures { releases, size: 1_400_000, ..Figures::default() };
            for (ago, less) in [(9, 98), (3, 40), (1, 12), (0, 0)] {
                let mut then = f.clone();
                then.releases[0].downloads = then.releases[0].downloads.saturating_sub(less);
                app.kept.learn(&repo, then, now - 60, today - ago);
            }
        }
    }

    fn ready(app: &mut Front, dir: &str) {
        app.still = true;
        app.me = "Leanderlorenzo".into();
        app.apps = crate::shelf::all(&app.store.entries, &app.store.remote, "Leanderlorenzo", &|_| None);
        app.stock_all();
        pictures(app, dir);
        figures(app);
        // (what one made and has here is the newest there is, as the store put it here)
        let newest = |a: &App| app.kept.get(&a.repo).and_then(|f| f.releases.first()).map(|r| (a.id.clone(), Copy { bytes: 1, since: 1, receipt: Some((r.tag.clone(), 1)) }));
        app.copies = app.apps.iter().filter(|a| a.by == app.me && a.here).filter_map(newest).collect();
    }

    fn save(cv: &Canvas, file: &str) {
        let mut out = format!("P6 {} {} 255\n", violet::W, violet::H).into_bytes();
        out.extend(cv.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
        std::fs::create_dir_all(std::path::Path::new(file).parent().unwrap()).unwrap();
        std::fs::write(file, out).unwrap();
    }

    struct Bench<'a> {
        dir: String,
        only: String,
        f: &'a Typography,
        fonts: &'a Fonts,
        /// What is on the glass of a film.
        glass: std::cell::RefCell<Canvas>,
    }

    impl Bench<'_> {
        fn wanted(&self, name: &str) -> bool {
            self.only.is_empty() || self.only.split(',').any(|o| name.starts_with(o))
        }
        /// One page as it stands.
        fn go(&self, name: &str, set: &dyn Fn(&mut Front)) {
            if !self.wanted(name) {
                return;
            }
            let mut store = store(&self.dir);
            let mut app = Front::new(&mut store);
            ready(&mut app, &self.dir);
            set(&mut app);
            app.still = true;
            app.fit(self.f);
            let mut show = Show::new();
            show.settle(&mut app);
            let mut cv = Canvas::new(violet::W, violet::H);
            let begin = violet::frame::time();
            show.frame(&mut app, &mut cv, self.f, self.fonts, begin);
            for i in 1..if app.question.is_some() { 80 } else { 1 } {
                show.frame(&mut app, &mut cv, self.f, self.fonts, begin + Duration::from_millis(16 * i));
            }
            save(&cv, &format!("{}/out/{name}.ppm", self.dir));
        }
        /// A movement: from `set`, `begins` starts it and every `each`th frame of `n` is kept (EVERY=1: all of them). `on` may do something at a frame.
        fn film(&self, name: &str, n: usize, each: usize, set: &dyn Fn(&mut Front), begins: &dyn Fn(&mut Show, &mut Front), on: &dyn Fn(usize, &mut Show, &mut Front)) {
            if !self.wanted(name) {
                return;
            }
            let each = if std::env::var_os("EVERY").is_some() { 1 } else { each };
            let mut store = store(&self.dir);
            let mut app = Front::new(&mut store);
            ready(&mut app, &self.dir);
            set(&mut app);
            app.still = false;
            app.fit(self.f);
            let mut show = Show::new();
            show.settle(&mut app);
            let mut cv = Canvas::new(violet::W, violet::H);
            show.frame(&mut app, &mut cv, self.f, self.fonts, violet::frame::time());
            show.ready(&mut app, self.f);
            while show.ahead(&mut app, self.f, self.fonts) {}
            self.glass.borrow_mut().copy_rows(&cv, 0, violet::H as i32);
            begins(&mut show, &mut app);
            let begin = Instant::now();
            let mut took: Vec<(f64, usize)> = Vec::new();
            for i in 0..n {
                // (in its own time: a movement begins on the real clock)
                let now = begin + Duration::from_micros(16_667 * i as u64);
                std::thread::sleep(now.saturating_duration_since(Instant::now()));
                on(i, &mut show, &mut app);
                let t = Instant::now();
                show.frame(&mut app, &mut cv, self.f, self.fonts, now);
                took.push((t.elapsed().as_secs_f64() * 1000.0, i));
                self.glass.borrow_mut().copy_rows(&cv, 0, violet::H as i32);
                if i % each == 0 {
                    save(&cv, &format!("{}/film/{name}-{i:03}.ppm", self.dir));
                }
            }
            if std::env::var_os("CLOCK").is_some() {
                took.sort_by(|a, b| b.0.total_cmp(&a.0));
                println!("{name}: middle {:.2} ms, slowest {}", took[n / 2].0, took[..4].iter().map(|(ms, i)| format!("{ms:.2} (frame {i})")).collect::<Vec<_>>().join(", "));
            }
        }
    }

    fn no(app: &Front, key: &str) -> u16 {
        app.no(app.apps.iter().find(|a| a.key == key).unwrap_or_else(|| panic!("no {key}")))
    }

    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("STORE_PREVIEW") else { return };
        let _look = hold_worn();
        // (STOREBAR=ink or bare: its bar dressed otherwise)
        let bar = std::env::var("STOREBAR").unwrap_or_default();
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("seam", "4"), (violet::shop::bar::KEY, if bar.is_empty() { "grey" } else { &bar })]));
        violet::faceplate::look::exchange(std::env::var_os("DARK").is_some());
        let (f, fonts) = (Typography::load(), Fonts::load());
        let b = Bench { dir, only: std::env::var("ONLY").unwrap_or_default(), f: &f, fonts: &fonts, glass: Canvas::new(violet::W, violet::H).into() };
        let foot = |a: &mut Front| {
            a.fit(&f);
            let end = a.page(&f, a.scr()).max();
            a.list().set(end);
        };
        let word = |a: &mut Front, w: &str| {
            a.search(&f, true);
            w.chars().for_each(|c| a.key(&f, Key::Typed(c)));
        };
        let app = |k: &'static str| {
            let f = &f;
            move |a: &mut Front| {
                let n = no(a, k);
                a.open(f, Scr::App(n), None);
            }
        };
        // (its versions, and a row of them touched)
        let versions = |k: &'static str, row: Option<u8>| {
            let f = &f;
            move |a: &mut Front| {
                let n = no(a, k);
                a.open(f, Scr::App(n), None);
                a.open(f, Scr::Versions(n), Some(Hit::Versions(From::Downloads)));
                a.fit(f);
                if let Some(row) = row {
                    a.act(f, Hit::Row(row));
                }
            }
        };
        let version = |a: &mut Front, id: &str, tag: &str| drop(a.copies.insert(id.into(), Copy { bytes: 5, since: 0, receipt: Some((tag.into(), 5)) }));
        let nobody = |a: &mut Front| {
            a.me = "somebody".into();
            a.apps.retain(|x| !x.own);
        };

        b.go("01-games", &|_| {});
        b.go("01b-games-half", &|a| a.shop.lists[0].set(254.0));
        b.go("01c-games-foot", &foot);
        for (name, up) in [("01d-games-up-10", 10.0), ("01e-games-up-24", 24.0), ("01f-games-up-60", 60.0)] {
            b.go(name, &|a| {
                a.fit(&f);
                a.shop.lists[0].set(up);
            });
        }
        for (n, name) in ["02-tools", "03-media", "04-other"].into_iter().enumerate() {
            b.go(name, &|a| a.shop.put(n + 1));
        }
        b.go("05-loading", &|a| {
            a.store.remote.clear();
            a.apps.clear();
            a.stock_all();
            a.store.refreshing = true;
        });
        b.go("05b-no-connection", &|a| {
            a.store.remote.clear();
            a.apps.clear();
            a.stock_all();
        });
        b.go("05c-empty-category", &|a| a.order[0].clear());
        b.go("06-search", &|a| word(a, "dead"));
        b.go("06b-search-open", &|a| word(a, ""));
        b.go("06c-search-maker", &|a| word(a, "klar"));
        b.go("06d-search-one", &|a| word(a, "sunsl"));
        b.go("06e-search-none", &|a| word(a, "rain radar"));
        b.go("06f-search-down", &|a| {
            word(a, "a");
            a.key(&f, Key::Go);
        });
        b.go("06g-search-long", &|a| word(a, "a rather long search for something nobody"));
        b.go("10-my", &|a| a.go_behind(&f, true));
        b.go("10b-my-half", &|a| {
            a.go_behind(&f, true);
            a.fit(&f);
            a.list().set(330.0);
        });
        b.go("10c-my-foot", &|a| {
            a.go_behind(&f, true);
            foot(a);
        });
        // (three that one made, and as many as there are)
        for few in [true, false] {
            b.go(if few { "10x-made-3" } else { "10x-made-17" }, &|a| {
                if few {
                    let keep: Vec<String> = crate::shelf::made(&a.apps, &a.me).iter().take(3).map(|x| x.key.clone()).collect();
                    let me = a.me.clone();
                    a.apps.retain(|x| x.by != me && !x.own || keep.contains(&x.key));
                }
                a.apps.iter_mut().for_each(|x| x.here &= x.own || x.key == "meld");
                a.go_behind(&f, true);
                a.fit(&f);
                a.list().set(if few { 0.0 } else { 150.0 });
            });
        }
        b.go("10d-my-nothing", &|a| {
            a.apps.iter_mut().for_each(|x| x.here = false);
            nobody(a);
            a.go_behind(&f, true);
        });
        b.go("10e-my-one", &|a| {
            nobody(a);
            a.apps.retain(|x| !x.removable || x.key == "planiko");
            a.go_behind(&f, true);
        });
        b.go("10f-my-long", &|a| {
            let n = a.apps.iter().position(|x| x.key == "planiko").unwrap();
            (a.apps[n].name, a.apps[n].line) = ("Extraordinarily long name".into(), "And a line that is longer than its row".into());
            let n = a.apps.iter().position(|x| x.own).unwrap();
            a.apps[n].name = "Another extraordinarily long name".into();
            a.go_behind(&f, true);
        });
        b.go("10g-my-busy", &|a| {
            a.store.fetching.insert("capta".into(), Instant::now());
            a.store.downloading.insert("capta".into(), InstallStage::Downloading(60));
            a.store.fetching.insert("meld".into(), Instant::now());
            a.store.removing.insert("meld".into());
            a.go_behind(&f, true);
        });
        b.go("11-remove", &|a| {
            a.go_behind(&f, true);
            let n = no(a, "hypernova");
            a.act(&f, Hit::Delete(n));
        });
        b.go("11b-remove-own", &|a| {
            a.go_behind(&f, true);
            let n = no(a, "rounds");
            a.act(&f, Hit::Delete(n));
        });
        b.go("12-board", &|a| {
            a.phone.put(1);
            a.go_behind(&f, true);
        });
        b.go("20-mine", &|a| {
            version(a, "sunslip", "v1.1");
            app("sunslip")(a);
        });
        b.go("20b-mine-half", &|a| {
            app("sunslip")(a);
            a.fit(&f);
            a.list().set(420.0);
        });
        b.go("20c-mine-foot", &|a| {
            version(a, "sunslip", "v1.1");
            app("sunslip")(a);
            foot(a);
        });
        b.go("20d-mine-rest", &|a| {
            app("sunslip")(a);
            a.act(&f, Hit::Rest);
        });
        b.go("21-versions", &|a| {
            version(a, "sunslip", "v1.1");
            versions("sunslip", None)(a);
        });
        b.go("21b-versions-other", &|a| {
            version(a, "sunslip", "v1.1");
            versions("sunslip", Some(1))(a);
        });
        b.go("21c-versions-newer", &|a| {
            a.copies.insert("sunslip".into(), Copy { bytes: 1, since: NOW * 2, receipt: None });
            versions("sunslip", Some(0))(a);
        });
        b.go("22-versions-offline", &|a| {
            a.why = Some(Why::Offline);
            versions("sunslip", None)(a);
        });
        b.go("22b-versions-limit", &|a| {
            a.why = Some(Why::Limit(violet::time::now_utc() + 1800));
            versions("sunslip", None)(a);
        });
        b.go("23-mine-no-release", &|a| {
            app("sunslip")(a);
            let repo = a.apps.iter().find(|x| x.key == "sunslip").unwrap().repo.clone();
            a.kept = Default::default();
            a.told(repo, Ok((Figures::default(), None)));
        });
        b.go("24-versions-many", &|a| {
            let repo = a.apps.iter().find(|x| x.key == "sunslip").unwrap().repo.clone();
            let releases = (0..23).map(|v| Release { tag: format!("violetos-aarch64-v0.{}.0-beta", 23 - v), at: NOW - 86_400 * v, downloads: (v * v * 7) as u64, fits: true, ..Release::default() }).collect();
            a.told(repo, Ok((Figures { releases, size: 1, ..Figures::default() }, None)));
            version(a, "sunslip", "violetos-aarch64-v0.23.0-beta");
            versions("sunslip", Some(4))(a);
        });
        b.go("25-own", &app("rounds"));
        b.go("25b-own-foot", &|a| {
            app("rounds")(a);
            foot(a);
        });
        b.go("25c-own-rest", &|a| {
            app("rounds")(a);
            a.act(&f, Hit::Rest);
        });
        b.go("30-app", &app("arrakis"));
        b.go("30b-app-here", &|a| {
            app("planiko")(a);
            a.about.insert("planiko".into(), About { figures: Some(super::fits(super::figures(&[412, 792], &[]))), ..About::default() });
            version(a, "planiko", "v1.1");
        });
        for (name, stage) in [("30b2-app-update", None), ("30b3-app-updating", Some(InstallStage::Downloading(43)))] {
            b.go(name, &|a| {
                a.about.insert("planiko".into(), About { figures: Some(super::fits(super::figures(&[412, 792], &[]))), ..About::default() });
                version(a, "planiko", "v1.0");
                if let Some(stage) = stage.clone() {
                    a.store.downloading.insert("planiko".into(), stage);
                }
                app("planiko")(a);
            });
        }
        b.go("30c-app-forks", &|a| {
            app("sunslip")(a);
            let fork = |name: &str, by: &str, stars| Fork { repo: format!("{by}/x"), name: name.into(), by: by.into(), stars };
            a.about.insert("sunslip".into(), About { figures: None, forks: vec![fork("Night flight", "kaito-n", 12), fork("Two at once", "jonas-b", 0)] });
            a.fit(&f);
            a.list().set(560.0);
        });
        b.go("30d-app-foot", &|a| {
            app("arrakis")(a);
            foot(a);
        });
        for (name, key) in [("30e-app-getting", "arrakis"), ("30i-app-getting-sign", "capta")] {
            b.go(name, &|a| {
                a.store.fetching.insert(key.into(), Instant::now());
                a.store.downloading.insert(key.into(), InstallStage::Downloading(60));
                app(key)(a);
            });
        }
        b.go("30f-app-build", &|a| {
            a.store.no_release.insert("inkwater".into());
            app("inkwater")(a);
        });
        b.go("30g-app-violet", &app("chess"));
        b.go("30h-app-own", &app("rounds"));
        b.go("32-picture", &|a| {
            app("arrakis")(a);
            a.open(&f, Scr::Full, Some(Hit::Full));
        });
        b.go("31-remove-page", &|a| {
            app("planiko")(a);
            let n = no(a, "planiko");
            a.act(&f, Hit::Delete(n));
        });
        b.go("40-add", &|a| a.open(&f, Scr::Add, None));
        b.go("40a-add-many", &|a| {
            made_here(a, 9);
            a.open(&f, Scr::Add, None);
            a.fit(&f);
            a.list().set(130.0);
        });
        b.go("40a-add-many-end", &|a| {
            made_here(a, 9);
            a.open(&f, Scr::Add, None);
            foot(a);
        });
        b.go("40b-add-none", &|a| {
            nobody(a);
            a.open(&f, Scr::Add, None);
        });
        for (name, copied, link, writes) in [("41a-link-copied", true, "", false), ("41b-link-touched", true, "", true), ("41c-link-missing", false, "https://github.com/ann", true), ("41d-link-known", false, "github.com/klarus/violetos-capta", true),
            ("41e-link-new", false, "https://github.com/ann/violetos-tide-table", false), ("41f-link-comes", false, "ann/tide-table", false), ("41g-link-no-build", false, "ann/tide-table", false)] {
            b.go(name, &|a| {
                a.open(&f, Scr::Add, None);
                a.pasted = copied.then(|| "ann/tide-table".into());
                if writes { drop(a.act(&f, Hit::Address)) }
                a.link = link.into();
                match &name[2..3] {
                    "f" => drop(a.store.downloading.insert(crate::SHEET_KEY.into(), InstallStage::Downloading(35))),
                    "g" => (a.store.message, a.store.sheet_no_release) = ("No release binary yet".into(), Some("ann/tide-table".into())),
                    _ => {}
                }
                a.fit(&f);
            });
        }
        b.go("50-person", &|a| {
            let n = a.who("nskpaun");
            a.open(&f, Scr::Person(n), None);
        });
        b.go("50b-person-one", &|a| {
            let n = a.who("klarus");
            a.open(&f, Scr::Person(n), None);
        });

        // ---------------------------------------------------------------- what moves
        let nothing = |_: usize, _: &mut Show, _: &mut Front| {};
        let ms = |i: usize| i as u64 * 16_667 + 1_000;
        // (943 and 946 of the canvas: a finger on the first page, and on the plus. Each touch, when it comes, from where to where, and how long it goes)
        let hand = |way: &'static [(usize, [f32; 4], usize)]| {
            let (f, fonts) = (&f, &fonts);
            let glass = &b.glass;
            move |i: usize, s: &mut Show, a: &mut Front| {
                let us = violet::faceplate::scroll::stamp(0, Instant::now());
                for (at, [x0, y0, x1, y1], n) in way.iter().filter(|(at, _, n)| (*at..=at + n).contains(&i)) {
                    let k = (i - at) as f32 / (*n).max(1) as f32;
                    let k = k * k * (3.0 - 2.0 * k);
                    let (x, y) = (x0 + (x1 - x0) * k, y0 + (y1 - y0) * k);
                    let kind = if i == *at { TOUCH_DOWN } else if i == at + n { TOUCH_UP } else { TOUCH_MOVE };
                    if s.touched(a, f, fonts, &glass.borrow(), kind, x, y, us) {
                        continue;
                    }
                    let asked = a.touch(f, kind, x, y, us);
                    if a.quiet { s.touched = true } else { s.dirty = true }
                    s.leads(a, f, fonts, asked);
                }
            }
        };
        let shown = |a: &mut Front| {
            let there: HashSet<String> = a.pics.keys().cloned().collect();
            a.apps.retain(|x| there.contains(&x.key));
            a.stock_all();
        };
        // (and what is typed at which picture, the caret with it)
        let types = |what: &'static str, from: usize, each: usize, i: usize, s: &mut Show, a: &mut Front| {
            if let Some(c) = i.checked_sub(from).filter(|k| k % each == 0).and_then(|k| what.chars().nth(k / each)) {
                a.key(&f, Key::Typed(c));
                s.dirty = true;
            }
            if let Some((field, text, keys)) = a.written() {
                s.touched |= field.step(text, keys);
            }
        };
        let shop = hand(&[
            (30, [200.0, 620.0, 190.0, 250.0], 22), (96, [180.0, 240.0, 186.0, 640.0], 18), (170, [173.0, 756.0, 173.0, 756.0], 5), (230, [300.0, 420.0, 90.0, 426.0], 16), (290, [178.0, 756.0, 304.0, 756.0], 40),
            (350, [34.0, 66.0, 34.0, 66.0], 6), (410, [272.0, 756.0, 272.0, 756.0], 5), (470, [44.0, 756.0, 44.0, 756.0], 6), (540, [44.0, 756.0, 44.0, 756.0], 5), (680, [316.0, 486.0, 316.0, 486.0], 5),
        ]);
        b.film("canvas-store", 750, 1, &shown, &|_, _| {}, &|i, s, a| {
            shop(i, s, a);
            types("dead", 590, 12, i, s, a);
        });
        let plus = hand(&[(30, [326.0, 66.0, 326.0, 66.0], 6), (100, [120.0, 180.0, 120.0, 180.0], 5), (400, [324.0, 180.0, 324.0, 180.0], 5), (460, [120.0, 420.0, 330.0, 430.0], 20)]);
        b.film("canvas-plus", 530, 1, &shown, &|_, _| {}, &|i, s, a| {
            plus(i, s, a);
            types("github.com/ann/tide-table", 160, 5, i, s, a);
            if i == 320 {
                a.key(&f, Key::Go);
                s.dirty = true;
            }
        });
        b.film("a-search-opens", 42, 5, &|_| {}, &|_, a| a.search(&f, true), &nothing);
        b.film("b-search-closes", 42, 5, &|a| word(a, "dead"), &|_, a| a.search(&f, false), &nothing);
        b.film("c-search-types", 60, 6, &|a| word(a, ""), &|_, _| {}, &|i, s, a| {
            if let Some(c) = [(0, 'd'), (8, 'e'), (16, 'a'), (24, 'd')].iter().find(|(n, _)| *n == i) {
                a.key(&f, Key::Typed(c.1));
                s.dirty = true;
            }
        });
        // a finger takes the page up by 130 points and lets it go: the search and the kinds become one line
        let letters = &f;
        let up = |far: f32, over: usize| move |i: usize, _: &mut Show, a: &mut Front| {
            // (a list goes with the finger by the clock of the glass)
            let (y, f, us) = (600.0 - far * (i.min(over) as f32 / over as f32), letters, violet::faceplate::scroll::stamp(0, Instant::now()));
            drop(match i { 0 => a.touch(f, TOUCH_DOWN, 180.0, y, us), n if n < over => a.touch(f, TOUCH_MOVE, 180.0, y, us), n if n == over => a.touch(f, TOUCH_UP, 180.0, y, us), _ => None });
        };
        b.film("za-head-up", 60, 4, &|_| {}, &|_, _| {}, &up(140.0, 40));
        b.film("zc-head-down", 50, 3, &|a| {
            a.fit(&f);
            a.shop.list().set(150.0);
        }, &|_, _| {}, &up(-120.0, 24));
        b.film("zd-search-scrolled", 42, 3, &|a| {
            a.fit(&f);
            a.shop.list().set(300.0);
        }, &|_, a| a.search(&f, true), &nothing);
        b.film("ze-push-half", 42, 3, &|a| {
            a.fit(&f);
            a.shop.list().set(300.0);
            a.shop.lists[1].resize(800.0, 900.0);
            a.shop.lists[1].set(180.0);
        }, &|_, a| a.turn_to(&f, 1), &nothing);
        // a finger pushes the page 200 points to the left in 14 frames and lets it go
        let push = |i: usize, s: &mut Show, a: &mut Front| {
            let x = |i: usize| 300.0 - 200.0 * i as f32 / 14.0;
            match i {
                0 => drop(a.touch(&f, TOUCH_DOWN, x(0), 400.0, ms(0))),
                1..=14 => drop(a.touch(&f, TOUCH_MOVE, x(i), 400.0 + i as f32, ms(i))),
                15 => drop(a.touch(&f, TOUCH_UP, x(14), 414.0, ms(15))),
                _ => {}
            }
            s.dirty = true;
        };
        b.film("d-push", 42, 5, &|a| a.shop.lists[0].set(150.0), &|_, _| {}, &push);
        b.film("e-tap-other", 36, 4, &|_| {}, &|_, a| a.turn_to(&f, 3), &nothing);
        b.film("f-phone-key", 42, 5, &|_| {}, &|s, a| s.turns(a, &f, true), &nothing);
        b.film("g-phone-back", 42, 5, &|a| a.go_behind(&f, true), &|s, a| s.turns(a, &f, false), &nothing);
        b.film("h-phone-finger", 40, 5, &|a| a.go_behind(&f, true), &|_, _| {}, &|i, s, a| match i {
            0..=16 => s.drawn_to(a, &f, &fonts, &b.glass.borrow(), i as f32 * 26.0),
            17 => s.let_go(a, &f, true, 700.0),
            _ => {}
        });
        b.film("i-app-opens", 40, 5, &|_| {}, &|s, a| {
            let n = no(a, &a.order[0][1].clone());
            s.opens(a, &f, &fonts, Scr::App(n), Hit::App(n));
        }, &nothing);
        b.film("j-app-closes", 40, 5, &|a| {
            let n = no(a, &a.order[0][2].clone());
            a.open(&f, Scr::App(n), Some(Hit::App(n)));
            a.fit(&f);
            a.list().set(60.0);
        }, &|s, a| s.closes(a, &f, &fonts), &nothing);
        b.film("k-mine-opens", 40, 2, &|a| {
            a.go_behind(&f, true);
            a.fit(&f);
            a.list().set(520.0);
        }, &|s, a| {
            let n = no(a, "pebbles");
            s.opens(a, &f, &fonts, Scr::App(n), Hit::App(n));
        }, &nothing);
        b.film("r-mine-closes", 40, 2, &|a| {
            a.go_behind(&f, true);
            a.fit(&f);
            a.list().set(520.0);
            let n = no(a, "pebbles");
            a.open(&f, Scr::App(n), Some(Hit::App(n)));
        }, &|s, a| s.closes(a, &f, &fonts), &nothing);
        b.film("t-versions-open", 40, 2, &|a| {
            version(a, "sunslip", "v1.1");
            app("sunslip")(a);
        }, &|s, a| {
            let n = no(a, "sunslip");
            s.opens(a, &f, &fonts, Scr::Versions(n), Hit::Versions(From::Downloads));
        }, &nothing);
        b.film("u-version-row", 40, 2, &|a| {
            version(a, "sunslip", "v1.1");
            versions("sunslip", None)(a);
        }, &|_, a| drop(a.act(&f, Hit::Row(1))), &nothing);
        // (open, then a newer one is known, then it comes, then it is here)
        b.film("v-update", 200, 5, &|a| {
            version(a, "planiko", "v1.1");
            a.about.insert("planiko".into(), About { figures: Some(super::fits(super::figures(&[412, 792], &[]))), ..About::default() });
            app("planiko")(a);
        }, &|_, _| {}, &|i, _, a| {
            match i {
                5 => version(a, "planiko", "v1.0"),
                50..=150 => drop(a.store.downloading.insert("planiko".into(), InstallStage::Downloading((i - 50) as u8))),
                160 => {
                    a.store.downloading.clear();
                    version(a, "planiko", "v1.1");
                }
                _ => return,
            }
            a.changed();
        });
        b.film("s-app-from-the-foot", 40, 5, &|a| {
            a.fit(&f);
            a.list().set(112.0);
        }, &|s, a| {
            let n = no(a, &a.order[0][2].clone());
            s.opens(a, &f, &fonts, Scr::App(n), Hit::App(n));
        }, &nothing);
        b.film("l-person-opens", 40, 5, &|a| {
            a.phone.put(1);
            a.go_behind(&f, true);
        }, &|s, a| {
            let n = a.who("nskpaun");
            s.opens(a, &f, &fonts, Scr::Person(n), Hit::Person(n));
        }, &nothing);
        b.film("x-add-opens", 40, 5, &|_| {}, &|s, a| s.opens(a, &f, &fonts, Scr::Add, Hit::Plus), &nothing);
        b.film("y-add-closes", 48, 5, &|a| a.open(&f, Scr::Add, Some(Hit::Plus)), &|s, a| s.closes(a, &f, &fonts), &nothing);
        b.film("m-question", 34, 4, &|a| a.go_behind(&f, true), &|_, a| {
            let n = no(a, "hypernova");
            a.act(&f, Hit::Delete(n));
        }, &nothing);
        b.film("n-question-no", 90, 5, &|a| {
            a.go_behind(&f, true);
            let n = no(a, "hypernova");
            a.act(&f, Hit::Delete(n));
        }, &|_, _| {}, &|i, _, a| match i {
            40 => drop(a.touch(&f, TOUCH_DOWN, KEEP.0, KEEP.1, ms(i))),
            44 => drop(a.touch(&f, TOUCH_UP, KEEP.0, KEEP.1, ms(i))),
            _ => {}
        });
        b.film("w-delete", 130, 1, &|a| {
            a.go_behind(&f, true);
            let n = no(a, "hypernova");
            a.act(&f, Hit::Delete(n));
        }, &|_, _| {}, &|i, s, a| match i {
            // (the installer is not asked: its answer is put there)
            40 | 44 => {
                if let Some((_, ask)) = &mut a.question {
                    ask.touch(if i == 40 { TOUCH_DOWN } else { TOUCH_UP }, DELETE.0, DELETE.1, ms(i));
                    if i == 44 {
                        ask.busy();
                        a.store.removing.insert("hypernova".into());
                        a.changed();
                    }
                }
                s.touched = true;
            }
            80 => {
                a.store.removing.clear();
                let all = a.apps.clone();
                let mut here = crate::shelf::here(&all);
                let at = here.iter().position(|x| x.key == "hypernova").unwrap();
                let gone = here.remove(at);
                a.closes = Some(crate::front::Closes { at, sign: a.sign(gone), first: gone.name.clone(), second: gone.line.clone(), gone: Motion::at(0.0) });
                a.apps.iter_mut().filter(|x| x.key == "hypernova").for_each(|x| x.here = false);
                a.changed();
                if let Some((_, ask)) = &mut a.question {
                    ask.done();
                }
            }
            _ => {}
        });
        b.film("o-picture", 40, 5, &app("sunslip"), &|s, a| s.opens(a, &f, &fonts, Scr::Full, Hit::Full), &nothing);
        b.film("p-back-finger", 40, 5, &|a| {
            let n = no(a, &a.order[0][0].clone());
            a.open(&f, Scr::App(n), Some(Hit::App(n)));
        }, &|_, _| {}, &|i, s, a| match i {
            0..=16 => s.drawn_to(a, &f, &fonts, &b.glass.borrow(), i as f32 * 20.0),
            17 => s.let_go(a, &f, false, 0.0),
            _ => {}
        });
        // one key from Install over what comes to Open, told in steps as GitHub's bytes come: they stand still once
        let key_at = |a: &Front| a.page(&f, a.scr()).put.iter().find(|q| matches!(q.el, El::Arrival(..))).map(|q| (q.x + q.w * 0.7, q.y + 34.0)).unwrap();
        let comes = |name: &'static str, ends: usize, fails: bool| {
            let key_at = &key_at;
            let f = &f;
            move |i: usize, s: &mut Show, a: &mut Front| {
                let key = name.to_string();
                let pct = |i: usize| match i { 0..=36 => 0, 37..=156 => (i - 36) / 2, 157..=192 => 60, _ => (60 + (i - 192) / 4).min(100) } as u8;
                let (x, y) = if a.scr() == Scr::Full { (0.0, 0.0) } else { key_at(a) };
                match i {
                    4 => drop(a.touch(f, TOUCH_DOWN, x, y, ms(i))),
                    12 => {
                        // (not lifted: that would ask GitHub)
                        a.cancel_touch();
                        a.store.fetching.insert(key.clone(), Instant::now());
                        a.store.downloading.insert(key, InstallStage::Checking);
                    }
                    i if i > 12 && i < ends => {
                        a.store.downloading.insert(key, if pct(i) >= 100 { InstallStage::Installing } else { InstallStage::Downloading(pct(i)) });
                        a.landing(Instant::now());
                    }
                    i if i == ends => {
                        a.store.fetching.clear();
                        a.store.downloading.clear();
                        if fails {
                            a.store.message = "Network error: timed out".into();
                            a.wrong_for_test(&key);
                        } else {
                            a.apps.iter_mut().filter(|x| x.key == key).for_each(|x| x.here = true);
                        }
                    }
                    _ => {}
                }
                s.touched = true;
            }
        };
        b.film("t-install", 540, 4, &app("arrakis"), &|_, _| {}, &comes("arrakis", 460, false));
        // (one that has no picture: its sign does the same)
        b.film("ta-install-sign", 540, 4, &app("inkwater"), &|_, _| {}, &comes("inkwater", 460, false));
        b.film("u-no-connection", 340, 4, &app("arrakis"), &|_, _| {}, &|i, s, a| {
            comes("arrakis", 124, true)(i, s, a);
            if i == 280 {
                a.wrong_for_test("");
            }
        });
        // its page is opened while it comes, left again, and opened again
        let on_its_way = |a: &mut Front, pct: u8| {
            a.store.fetching.insert("arrakis".into(), Instant::now());
            a.store.downloading.insert("arrakis".into(), InstallStage::Downloading(pct));
        };
        b.film("tb-open-and-close", 180, 2, &|a| {
            on_its_way(a, 30);
            let at = a.order[0].iter().position(|k| k == "arrakis").unwrap_or(0);
            a.shop.lists[0].set((at / 2) as f32 * 434.0);
        }, &|s, a| {
            let n = no(a, "arrakis");
            s.opens(a, &f, &fonts, Scr::App(n), Hit::App(n));
        }, &|i, s, a| {
            on_its_way(a, 30 + (i / 6) as u8);
            match i {
                60 => s.closes(a, &f, &fonts),
                110 => {
                    let n = no(a, "arrakis");
                    s.opens(a, &f, &fonts, Scr::App(n), Hit::App(n));
                }
                _ => {}
            }
        });
        // what comes in the list of what is on the phone
        b.film("tc-row", 132, 4, &|a| {
            on_its_way(a, 0);
            a.go_behind(&f, true);
        }, &|_, _| {}, &|i, s, a| {
            if i % 6 == 0 {
                on_its_way(a, (i * 3 / 4) as u8);
                a.changed();
                s.dirty = true;
            }
        });
        b.film("v-star", 100, 1, &app("inkwater"), &|_, _| {}, &|i, s, a| {
            let y = a.page(&f, a.scr()).put.iter().find(|q| matches!(q.el, El::Star(_))).unwrap().y + 30.0;
            match i {
                4 | 60 => drop(a.touch(&f, TOUCH_DOWN, 44.0, y, ms(i))),
                10 | 66 => {
                    // (not lifted: that would ask the Mac)
                    a.cancel_touch();
                    a.stars.turn("wonderdawg/violetos-inkwater", 3);
                }
                _ => {}
            }
            s.touched = true;
        });
        b.film("q-sides", 36, 4, &|a| a.go_behind(&f, true), &|_, a| a.turn_to(&f, 1), &nothing);
        if std::env::var_os("STORE_WORDS").is_some() {
            let store = store(&b.dir);
            for a in crate::shelf::newest(&crate::shelf::all(&store.entries, &store.remote, "", &|_| None)) {
                println!("{} | {} | {} | {} | {}", crate::shelf::KINDS[a.kind as usize].0, a.name, a.by, a.line, a.text);
            }
        }
    }
}

/// STORE_PREVIEW=DIR CLOCK=1: what the loop pays for when something came, with the whole list of GitHub.
#[test]
fn what_learning_costs() {
    let (Ok(dir), Some(_)) = (std::env::var("STORE_PREVIEW"), std::env::var_os("CLOCK")) else { return };
    let raw = std::fs::read(format!("{dir}/search.json")).unwrap();
    let mut store = Store::new();
    store.remote = crate::github::parse_search_json(&raw).unwrap();
    let clock = |name: &str, what: &mut dyn FnMut()| {
        what();
        let t = Instant::now();
        (0..20).for_each(|_| what());
        println!("{name}: {:.2} ms", t.elapsed().as_secs_f64() * 50.0);
    };
    clock("things", &mut || store.rebuild_catalog());
    println!("{} repositories, {} entries", store.remote.len(), store.entries.len());
    let f = Typography::load();
    let mut app = Front::new(&mut store);
    clock("learn", &mut || app.learn());
    let apps = app.apps.clone();
    clock("  shelf", &mut || drop(crate::shelf::all(&app.store.entries, &app.store.remote, "ann", &|_| None)));
    let mut names: Vec<&str> = apps.iter().map(|a| a.by.as_str()).collect();
    names.sort();
    names.dedup();
    clock(&format!("  faces of {}", names.len()), &mut || drop(crate::pic::Faces::new(names.iter().copied())));
    let n = app.no(&app.apps.iter().find(|a| !a.here && !a.line.is_empty()).unwrap().clone());
    clock("  one page", &mut || drop(app.page(&f, Scr::App(n))));
    // the key while its words change, frame by frame, the first time and later
    let mut cv = Canvas::new(violet::W, violet::H);
    let begin = violet::frame::time();
    for round in 0..3 {
        let mut key = Arrival::new(&Goal::Key(Says::icon("Install", "get")));
        let mut took = Vec::new();
        for ms in (0..700).step_by(17) {
            key.go(&Goal::Comes(Says::word("Installing"), 0.4), begin + Duration::from_millis(ms), false);
            let t = Instant::now();
            key.draw(&mut cv, &f, [84.0, 400.0, 268.0], Default::default(), 0.0);
            took.push(format!("{:.1}", t.elapsed().as_secs_f64() * 1000.0));
        }
        println!("round {round} ms: {}", took.join(" "));
    }
}

/// CLOCK=1 cargo test -p store --release while_it_comes -- --nocapture: what a frame takes while something comes. (A phone takes about ten times
/// as long as a Mac.)
#[test]
fn what_a_frame_takes_while_it_comes() {
    if std::env::var_os("CLOCK").is_none() {
        return;
    }
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    let (n, key) = (no(&s.app, "Dunes"), key_of(&s.app, "Dunes"));
    s.app.pics.insert(key.clone(), Picture::of((0..pics::W * pics::H).map(|i| 0xFF00_0000 | (i as u32).wrapping_mul(2_654_435_761) >> 8).collect()));
    s.app.open(&f, Scr::App(n), None);
    s.stand();
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    for (name, pct) in [("at the start", 0), ("at a third", 33), ("near the end", 90)] {
        s.app.store.downloading.insert(key.clone(), InstallStage::Downloading(pct));
        (0..60).for_each(|_| drop(s.go(16)));
        let (mut took, mut drawn) = (Vec::new(), 0);
        for _ in 0..240 {
            let t = Instant::now();
            drawn += usize::from(s.go(16) > 0);
            took.push(ms(t));
        }
        took.sort_by(f64::total_cmp);
        println!("{name}: middle {:.3} ms, nine in ten under {:.3}, the longest {:.3}; {drawn} of 240 drew something", took[120], took[216], took[239]);
    }
    let t = Instant::now();
    (0..200).for_each(|_| drop(s.app.page(&f, s.app.scr())));
    println!("the page laid out: {:.3} ms", ms(t) / 200.0);
    let t = Instant::now();
    for i in 0..200 {
        s.show.dirty = true;
        s.go(i % 2);
    }
    println!("all of it drawn: {:.3} ms", ms(t) / 200.0);
    let mut cv = Canvas::new(violet::W, violet::H);
    let mut clock = |what: &str, draw: &mut dyn FnMut(&mut Canvas)| {
        let t = Instant::now();
        (0..200).for_each(|_| draw(&mut cv));
        println!("  {what}: {:.3} ms", ms(t) / 200.0);
    };
    let pic = &s.app.pics[&key];
    for blur in [0.0, 0.5, 2.0, 7.0, 14.0] {
        clock(&format!("a phone {blur} out of focus"), &mut |cv| pics::soft(cv, Some(pic), 90.0, 110.0, 180.0, blur));
    }
    let key = Arrival::new(&Goal::Comes(Says::word("Installing"), 0.4));
    clock("the key", &mut |cv| key.draw(cv, &f, [84.0, 604.0, 268.0], Default::default(), 0.0));
    clock("the ground of both", &mut |cv| cv.fill(violet::Rect::new(156, 196, 564, 1300), 0xFFFF_FFFF));
}

/// CLOCK=1 cargo test -p store --release what_scrolling_costs -- --nocapture: a frame of the first page as it goes up, and what of it is what.
#[test]
fn what_scrolling_costs() {
    if std::env::var_os("CLOCK").is_none() {
        return;
    }
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    let keys: Vec<String> = s.app.order[0].clone();
    for key in keys {
        s.app.pics.insert(key, Picture::of((0..pics::W * pics::H).map(|i| 0xFF00_0000 | (i as u32).wrapping_mul(2_654_435_761) >> 8).collect()));
    }
    s.app.since -= Duration::from_secs(9);
    s.stand();
    let mut clock = |name: &str, s: &mut Stage, set: &dyn Fn(&mut Stage, usize)| {
        let mut took: Vec<f64> = (0..200)
            .map(|i| {
                set(s, i);
                s.show.dirty = true;
                let t = Instant::now();
                s.go(0);
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        took.sort_by(f64::total_cmp);
        println!("{name}: {:.3} ms, nine in ten under {:.3}", took[100], took[180]);
    };
    for up in [0.0f32, 40.0, 200.0, 420.0] {
        clock(&format!("up {up}"), &mut s, &|s, i| s.app.shop.list().set(up + (i % 2) as f32 * 0.5));
    }
    let mut cv = Canvas::new(violet::W, violet::H);
    let t = Instant::now();
    (0..400).for_each(|_| s.app.bar(0.0, 0.0).draw(&mut cv, &f, None));
    println!("  the bar: {:.3} ms", t.elapsed().as_secs_f64() * 2.5);
    let t = Instant::now();
    (0..400).for_each(|_| violet::faceplate::edges::head(&mut cv, violet::faceplate::edges::TIME, 100.0));
    println!("  the edge at the head: {:.3} ms", t.elapsed().as_secs_f64() * 2.5);
    let t = Instant::now();
    (0..400).for_each(|_| drop(s.app.page(&f, Scr::Kind(0))));
    println!("  the page laid out: {:.3} ms", t.elapsed().as_secs_f64() * 2.5);
}

/// Fresh memory is dear on a phone (shop/lens.rs, faceplate/focus.rs): each 4 KB of it is a fault that the runtime answers. MEMORY=1
/// STORE_PREVIEW=DIR says how much of it, in pieces of 32 KB and more, each step of the store asks for.
mod memory {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    pub static PAGES: AtomicUsize = AtomicUsize::new(0);
    pub static PIECES: AtomicUsize = AtomicUsize::new(0);
    pub struct Counts;
    fn count(n: usize) {
        if n >= 32 << 10 {
            PAGES.fetch_add(n.div_ceil(4096), Relaxed);
            PIECES.fetch_add(1, Relaxed);
        }
    }
    unsafe impl GlobalAlloc for Counts {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            count(l.size());
            System.alloc(l)
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            count(l.size());
            System.alloc_zeroed(l)
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            count(n);
            System.realloc(p, l, n)
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            System.dealloc(p, l)
        }
    }
    #[global_allocator]
    static ALL: Counts = Counts;
}
#[test]
fn what_each_step_asks_of_the_memory() {
    use std::sync::atomic::Ordering::Relaxed;
    let (Ok(dir), Some(_)) = (std::env::var("STORE_PREVIEW"), std::env::var_os("MEMORY")) else { return };
    let _look = hold_worn();
    wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
    fn step<R>(name: &str, what: impl FnOnce() -> R) -> R {
        let (a, b, t) = (memory::PAGES.load(Relaxed), memory::PIECES.load(Relaxed), Instant::now());
        let out = what();
        println!("{name}: {} KB in {} pieces, {:.1} ms here", (memory::PAGES.load(Relaxed) - a) * 4, memory::PIECES.load(Relaxed) - b, t.elapsed().as_secs_f64() * 1000.0);
        out
    }
    let (f, fonts) = step("fonts", || (Typography::load(), Fonts::load()));
    let mut store = Store::new();
    store.remote = crate::github::parse_search_json(&std::fs::read(format!("{dir}/search.json")).unwrap()).unwrap();
    step("things", || store.rebuild_catalog());
    let mut app = step("front", || Front::new(&mut store));
    let mut show = step("show", Show::new);
    let mut c = Canvas::new(violet::W, violet::H);
    show.settle(&mut app);
    let mut t = violet::frame::time();
    let mut frames = |app: &mut Front, show: &mut Show, name: &str, n: usize| {
        step(name, || {
            for _ in 0..n {
                t += Duration::from_micros(16_667);
                show.frame(app, &mut c, &f, &fonts, t);
            }
        });
    };
    frames(&mut app, &mut show, "first frame", 1);
    show.dirty = true;
    frames(&mut app, &mut show, "the same again", 1);
    let n = app.no(&app.apps.iter().find(|a| !a.here && !a.repo.is_empty()).unwrap().clone());
    step("a page opens", || show.opens(&mut app, &f, &fonts, Scr::App(n), Hit::App(n)));
    frames(&mut app, &mut show, "its first frame", 1);
    frames(&mut app, &mut show, "its way (60 frames)", 60);
    step("rehearsal", || while show.rehearse(&app, &f, &fonts) {});
    let key = app.apps[n as usize % app.apps.len()].key.clone();
    app.store.fetching.insert(key.clone(), Instant::now());
    app.store.downloading.insert(key, InstallStage::Downloading(20));
    frames(&mut app, &mut show, "the key begins (30 frames)", 30);
    frames(&mut app, &mut show, "it goes on (60 frames)", 60);
    step("back", || show.closes(&mut app, &f, &fonts));
    frames(&mut app, &mut show, "its way back (60 frames)", 60);
    wear(violet::faceplate::look::Settings::default());
}

/// My Violet hears from here which apps somebody made: each once, and no more when it is gone.
#[test]
fn the_phone_is_told_whose_its_apps_are() {
    let mine = [("drive30", "arcade"), ("rounds", "clock")].map(|(a, b)| (a.to_string(), b.to_string()));
    assert_eq!(crate::front::told_whose("error\n", &mine), ["set fp.mine.drive30 arcade", "set fp.mine.rounds clock"]);
    assert_eq!(crate::front::told_whose("fp.mine.drive30=store\nfp.mine.old=clock\nfp.mine.rounds=clock\nfp.mine.gone=-\n", &mine), ["set fp.mine.drive30 arcade", "set fp.mine.old -"]);
    assert!(crate::front::told_whose("fp.mine.drive30=arcade\nfp.mine.rounds=clock\n", &mine).is_empty());
    // with what GitHub says of one, which changes; one that is not there any more takes its figures along
    let mine = [("rounds", "clock"), ("rounds.out", "12|1|0"), ("rounds.by", "1.0:4,1.1:8")].map(|(a, b)| (a.to_string(), b.to_string()));
    assert_eq!(crate::front::told_whose("fp.mine.drive30=arcade\nfp.mine.drive30.out=3|0|0\nfp.mine.rounds=clock\nfp.mine.rounds.out=11|1|0\nfp.mine.rounds.by=1.0:4,1.1:8\n", &mine), ["set fp.mine.rounds.out 12|1|0", "set fp.mine.drive30 -", "set fp.mine.drive30.out -"]);
}

/// And Home hears which of those are open to everybody already, so that it offers that only for one that is nowhere but here (home/src/hold.rs).
#[test]
fn the_phone_is_told_which_are_open_already() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    app.store.me = ME.into();
    app.learn();
    let told: Vec<(String, String)> = app.whose().into_iter().filter(|(k, _)| !k.contains('.') || k.ends_with(".open")).collect();
    let keys: Vec<&str> = told.iter().map(|t| t.0.as_str()).collect();
    assert_eq!(keys, ["rounds", "dead-west", "dead-west.open"], "Rounds is only on this phone; Dead West is in the store");
}

/// What My Violet is told of an app that is on GitHub fits a shared setting, and the newest versions come first in that.
#[test]
fn what_github_says_fits_a_setting() {
    use crate::made::{Figures, Release};
    let of = |all: &[(&str, u64)]| Figures { releases: all.iter().map(|(tag, n)| Release { tag: tag.to_string(), at: 1, downloads: *n, ..Release::default() }).collect(), ..Figures::default() };
    assert_eq!(of(&[("v0.5", 803), ("v0.4", 221), ("v0.3", 180)]).told(12, 3), Some(["1204|12|3".to_string(), "0.3:180,0.4:221,0.5:803".into()]));
    assert_eq!(of(&[]).told(4, 1), None, "nothing to fetch");
    let long: Vec<(String, u64)> = (0..9).map(|n| (format!("violetos-aarch64-v0.{}.0-beta", 30 - n), 100_000 + n)).collect();
    let [out, by] = of(&long.iter().map(|(t, n)| (t.as_str(), *n)).collect::<Vec<_>>()).told(1, 0).unwrap();
    assert!(out.len() <= 64 && by.len() <= 64 && by.ends_with("0.30.0-beta:100000") && by.split(',').count() == 3, "{by}");
    assert_eq!(of(&[("v2,1", 5), ("v1", 2)]).told(0, 0).unwrap()[1], "");
}

/// What a phone does the first time it does while nothing moves, and nothing of that is ever to be seen.
#[test]
fn what_is_rehearsed_is_over_soon_and_leaves_nothing_behind() {
    let (mut store, f, fonts) = (world(), Typography::load(), Fonts::load());
    let mut app = front(&mut store, &f);
    app.still = false;
    let (mut show, mut other) = (Show::new(), Show::new());
    let mut t = violet::frame::time();
    violet::frame::stands_at(Some(t));
    let _real = Real;
    let mut frame = |app: &mut Front, show: &mut Show| {
        let mut cv = Canvas::new(violet::W, violet::H);
        for _ in 0..40 {
            t += Duration::from_micros(16_667);
            violet::frame::stands_at(Some(t));
            app.signs_stand();
            show.dirty = true;
            show.frame(app, &mut cv, &f, &fonts, t);
        }
        cv
    };
    show.settle(&mut app);
    let first = frame(&mut app, &mut show);
    show.dirty = false;
    let mut turns = 0;
    while show.rehearse(&app, &f, &fonts) {
        turns += 1;
        assert!(turns < 32, "it ends");
    }
    assert!(turns >= 8, "an application's page in parts: {turns}");
    assert!(frame(&mut app, &mut show).px[..] == first.px[..], "nothing of it is on the first page");
    // a page opened after it is what it is without it
    let n = app.first_in_sight().unwrap();
    show.opens(&mut app, &f, &fonts, Scr::App(n), Hit::App(n));
    let with = frame(&mut app, &mut show);
    app.close(&f);
    other.settle(&mut app);
    other.opens(&mut app, &f, &fonts, Scr::App(n), Hit::App(n));
    let without = frame(&mut app, &mut other);
    // (all but the star on its key, whose line is drawn anew six times a second on the real clock)
    let star = |i: usize| (60..120).contains(&(i % with.w)) && (1240..1300).contains(&(i / with.w));
    let other = (0..with.px.len()).filter(|i| with.px[*i] != without.px[*i] && !star(*i)).count();
    assert_eq!(other, 0, "pixels of the page are not what they are without it");
}

/// The words one looks for are taken as any others: two taps take one, it is typed over or put in, what is found goes with it, and nothing
/// of the page under it is touched. (SELECT_SHOTS=DIR writes what it looks like.)
#[test]
fn what_one_looks_for_can_be_taken_and_typed_over() {
    use violet::select::Word;
    let _held = hold_worn();
    let (f, fonts, mut store) = (Typography::load(), Fonts::load(), world());
    violet::clip::own("air");
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.search(&f, true);
    "dead west".chars().for_each(|c| s.app.key(&f, Key::Typed(c)));
    s.end();
    let runs = |s: &mut Stage, ms: u64| {
        for _ in 0..ms.div_ceil(8) {
            s.show.touched |= s.app.find.field.step(&s.app.find.typed, &s.app.find.keyboard);
            s.go(8);
        }
    };
    // (the bar stands on the keyboard)
    let line = s.app.bar_top() + 32.0;
    assert_eq!(line, 800.0 - violet::keyboard::HEIGHT - 12.0 - 32.0, "12 over the keyboard");
    for _ in 0..2 {
        assert_eq!(tap(&mut s.app, &f, 62.0 + 40.0, line), None);
        runs(&mut s, 40);
    }
    runs(&mut s, 400);
    assert_eq!((s.app.find.field.taken(&s.app.find.typed), s.app.typing()), ("west", true));
    if let Ok(dir) = std::env::var("SELECT_SHOTS") {
        let mut out = format!("P6 {} {} 255\n", s.c.w, s.c.h).into_bytes();
        out.extend(s.c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/store-taken.ppm"), out).unwrap();
    }
    // an end in the hand: what is drawn again for it is the field and what stands over it, not the page with its phones; and that is all
    // (left, top, right, bottom of what differs)
    let differs = |a: &Canvas, b: &Canvas| (0..a.px.len()).filter(|i| a.px[*i] != b.px[*i]).map(|i| (i % a.w, i / a.w)).fold(None, |r: Option<[usize; 4]>, (x, y)| Some(r.map_or([x, y, x, y], |r| [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)])));
    let end = (62.0 + f.width(violet::shop::parts::body(), "dead west") + 2.0, line + 16.0);
    assert_eq!(s.app.touch(&f, TOUCH_DOWN, end.0, end.1, 5_000), None);
    for n in 1..40u16 {
        s.app.touch(&f, TOUCH_MOVE, end.0 - f32::from(n) * 0.4, end.1, 5_000 + u64::from(n) * 8_000);
        s.show.touched |= s.app.find.field.step(&s.app.find.typed, &s.app.find.keyboard);
        let high = s.go(8);
        assert!((1..360).contains(&high) || !s.app.find.field.moving(), "{high} rows for one step of a finger");
    }
    // (what follows the finger has a moment to arrive)
    runs(&mut s, 400);
    let mut parts = Canvas::new(violet::W, violet::H);
    parts.copy_rows(&s.c, 0, violet::H as i32);
    s.show.dirty = true;
    s.go(0);
    assert_eq!(differs(&parts, &s.c), None, "drawn whole it is the same picture");
    s.app.touch(&f, TOUCH_UP, end.0 - 15.6, end.1, 900_000);
    assert_eq!(s.app.find.field.taken(&s.app.find.typed), "we");
    runs(&mut s, 400);
    let paste = s.app.find.field.word_at(Word::Paste).expect("it can be put in");
    assert_eq!(tap(&mut s.app, &f, paste.0, paste.1), None);
    assert_eq!((s.app.find.typed.as_str(), s.app.stack.len()), ("dead air st", 0), "a word keeps its space");
    // a finger beside it is the page's again, and the cross is still the cross
    runs(&mut s, 300);
    tap(&mut s.app, &f, CROSS, line);
    assert!(!s.app.find.open);
}

#[test]
fn a_link_can_be_taken_and_typed_over() {
    use violet::select::Word;
    let _held = hold_worn();
    let (f, fonts, mut store) = (Typography::load(), Fonts::faceplate(), world());
    violet::clip::own("tide-table");
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.open(&f, Scr::Add, None);
    assert_eq!((s.app.pasted.as_deref(), s.app.typing()), (None, false), "what was copied is no link");
    s.app.act(&f, Hit::Address);
    assert!(s.app.typing());
    "klarus/violetos-capta".chars().for_each(|c| s.app.key(&f, Key::Typed(c)));
    s.stand();
    let runs = |s: &mut Stage, ms: u64| {
        for _ in 0..ms.div_ceil(8) {
            let (field, text, keys) = s.app.written().expect("a link is typed");
            s.show.touched |= field.step(text, keys);
            s.go(8);
        }
    };
    runs(&mut s, 60);
    let put = s.app.page(&f, Scr::Add).put.iter().find_map(|q| matches!(q.el, El::Own(Own::Write { .. })).then_some((q.x, q.y))).unwrap();
    // a hyphen ends a word
    let at = (put.0 + 24.0 + f.width(violet::shop::parts::body(), "klarus/violetos-") + 8.0, put.1 + 32.0);
    for _ in 0..2 {
        assert_eq!(tap(&mut s.app, &f, at.0, at.1), None);
        runs(&mut s, 40);
    }
    runs(&mut s, 400);
    assert_eq!(s.app.link_field.taken(&s.app.link), "capta");
    if let Ok(dir) = std::env::var("SELECT_SHOTS") {
        let mut out = format!("P6 {} {} 255\n", s.c.w, s.c.h).into_bytes();
        out.extend(s.c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/store-link.ppm"), out).unwrap();
    }
    let paste = s.app.link_field.word_at(Word::Paste).unwrap();
    assert_eq!(tap(&mut s.app, &f, paste.0, paste.1), None);
    assert_eq!(s.app.link, "klarus/violetos-tide-table");
}

/// (The owner, 28 December: "tapping at the top on the link, instead of it saying link, make it more accessible and intuitive, and let people when they click already type it in there".) The first touch on the field has
/// the caret in it and brings the keyboard, on the page it is on. With every letter it says what is missing until it leads to an app, whose name, maker and key come out from under the field; and nothing on the page jumps for that.
#[test]
fn a_link_is_typed_where_it_is_touched_and_what_it_leads_to_comes_out_under_it() {
    let _held = hold_worn();
    let (f, fonts, mut store) = (Typography::load(), Fonts::faceplate(), world());
    violet::clip::own("");
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.open(&f, Scr::Add, None);
    s.stand();
    (0..4).for_each(|_| drop(s.go(16)));
    let field = |a: &Front| a.page(&f, Scr::Add).put.iter().find(|q| matches!(q.el, El::Own(Own::Write { .. }))).map(|q| (q.y, q.hit)).unwrap();
    let below = |a: &Front| a.page(&f, Scr::Add).put.iter().filter(|q| matches!(&q.el, El::Sub(t) if t == "On this phone")).map(|q| q.y).next().unwrap();
    let (y, free) = (field(&s.app).0, below(&s.app));
    assert!((s.app.typing(), y + 64.0 < 300.0) == (false, true), "{y}: over the keyboard");
    assert_eq!(tap(&mut s.app, &f, 120.0, y + 32.0), None, "no other page comes");
    assert!(s.app.typing() && s.app.scr() == Scr::Add && s.app.link_keys.moving());
    let mut up = vec![s.app.link_keys.up()];
    (0..60).for_each(|_| {
        s.go(16);
        up.push(s.app.link_keys.up());
    });
    assert!(up[1] < 0.3 && up.windows(2).all(|w| w[1] >= w[0]) && *up.last().unwrap() == 1.0, "it comes up from the foot: {up:?}");
    let (mut last, mut seen) = (below(&s.app), Vec::new());
    assert_eq!(last, free);
    for c in "https://github.com/ann/violetos-tide-table".chars() {
        s.app.key(&f, Key::Typed(c));
        for _ in 0..4 {
            s.go(16);
            let now = below(&s.app);
            assert!((now - last).abs() < 24.0 && now >= last, "{c}: what is under it goes from {last} to {now}");
            last = now;
        }
        seen.push(said(&s.app, &f)[3].clone());
    }
    seen.dedup();
    assert_eq!(seen[..3], ["On this phone", "The maker and the app are missing.", "The name of the app is missing."], "{seen:?}");
    (0..60).for_each(|_| drop(s.go(16)));
    assert_eq!((seen.last().unwrap().as_str(), below(&s.app)), ("Tide Table | @ann", free + 84.0));
    assert_eq!(field(&s.app).0, y, "the field stands");
    // done: the keyboard goes, and what it leads to stands there with its key
    s.app.key(&f, Key::Go);
    assert!(!s.app.typing() && s.app.scr() == Scr::Add && !s.app.store.sheet_busy, "nothing is got yet");
    (0..60).for_each(|_| drop(s.go(16)));
    assert!(!s.app.link_keys.in_view());
    // the sign at its end empties it, and what came out goes back
    assert_eq!(s.app.hit(&f, 330.0, y + 32.0).map(|h| h.0), Some(Hit::Empty));
    tap(&mut s.app, &f, 330.0, y + 32.0);
    assert_eq!((s.app.link.as_str(), s.app.typing()), ("", false));
    s.go(16);
    assert!(said(&s.app, &f)[3] == "Tide Table | @ann" && !s.app.page(&f, Scr::Add).put.iter().any(|q| q.hit == Some(Hit::Go)), "it goes back behind the field, and is nobody's any more");
    (0..60).for_each(|_| drop(s.go(16)));
    assert_eq!(below(&s.app), free);
    // a finger that goes on with the page, or touches nothing, puts the keyboard away
    for (dx, dy) in [(0.0, 0.0), (2.0, -40.0)] {
        tap(&mut s.app, &f, 120.0, y + 32.0);
        (0..60).for_each(|_| drop(s.go(16)));
        assert!(s.app.typing());
        s.app.touch(&f, TOUCH_DOWN, 180.0, y - 24.0, 5_000_000);
        s.app.touch(&f, TOUCH_MOVE, 180.0 + dx, y - 24.0 + dy, 5_050_000);
        s.app.touch(&f, TOUCH_UP, 180.0 + dx, y - 24.0 + dy, 5_100_000);
        assert!(!s.app.typing(), "{dy}");
        (0..90).for_each(|_| drop(s.go(16)));
    }
}

/// One that was copied is put in by one touch, with no keyboard. An app of the store's list is called what it is called there and leads to its page; what comes says how much of it is there; and what GitHub says of it stands
/// in its row: with no build for the phone it can be made with Violet.
#[test]
fn a_copied_link_needs_one_touch_and_its_row_says_how_it_stands() {
    let _held = hold_worn();
    let (f, mut store) = (Typography::load(), world());
    violet::clip::own(" https://github.com/klarus/violetos-capta?tab=readme ");
    let mut app = front(&mut store, &f);
    app.open(&f, Scr::Add, Some(Hit::Plus));
    assert_eq!(said(&app, &f)[1..4], ["From GitHub", "the field", "(Paste)"]);
    assert_eq!((app.act(&f, Hit::Paste), app.typing()), (None, false));
    app.link_room.set(app.link_room.target);
    let capta = no(&app, "Capta");
    let row = |app: &Front| said(app, &f)[3..5].to_vec();
    assert_eq!(row(&app)[0], "Capta | @klarus");
    let page = app.page(&f, Scr::Add);
    assert!(page.put.iter().any(|q| q.hit == Some(Hit::App(capta)) && matches!(&q.el, El::Own(Own::Under(d, _)) if *d < 0.0)), "all of it is out");
    app.apps.iter_mut().find(|a| a.name == "Capta").unwrap().here = false;
    assert_eq!(row(&app)[1], "(Add, black)");
    app.apps.iter_mut().find(|a| a.name == "Capta").unwrap().here = true;
    assert_eq!(row(&app)[1], "(Open)");
    app.link = "ann/tide".into();
    assert_eq!(row(&app), ["Tide | @ann", "(Add, black)"]);
    app.store.downloading.insert(crate::SHEET_KEY.into(), InstallStage::Downloading(40));
    app.store.sheet_busy = true;
    assert_eq!(row(&app), ["Tide | Installing", "40%"]);
    assert!(!app.page(&f, Scr::Add).put.iter().any(|q| matches!(q.hit, Some(Hit::Address | Hit::Empty | Hit::Paste | Hit::Go))), "it stands as long as it comes");
    app.store.downloading.clear();
    (app.store.sheet_busy, app.store.sheet_no_release, app.store.message) = (false, Some("ann/tide".into()), "No release binary yet".into());
    assert_eq!(row(&app), ["Tide | No build yet", "(Build, black)"]);
    // (another link: nothing of that holds for it)
    app.act(&f, Hit::Address);
    app.key(&f, Key::Typed('s'));
    assert_eq!(row(&app), ["Tides | @ann", "(Add, black)"]);
}

/// Adding one: each app there is only on this phone in a row of its own, by the sign it has everywhere, and no phone on it.
#[test]
fn what_is_only_on_this_phone_is_told_apart_by_its_sign() {
    let (mut store, f) = (world(), Typography::load());
    let mut app = front(&mut store, &f);
    app.apps.iter_mut().filter(|a| a.name == "Rounds").for_each(|a| a.sign = "clock".into());
    app.open(&f, Scr::Add, Some(Hit::Plus));
    let (page, n) = (app.page(&f, Scr::Add), no(&app, "Rounds"));
    let row = page.put.iter().find(|q| q.hit == Some(Hit::App(n))).unwrap();
    assert!(matches!(&row.el, El::Own(Own::Signed { sign, name, .. }) if sign == "app:rounds:letter/R" && name == "Rounds"));
    assert_eq!((row.h, page.put.iter().any(|q| matches!(q.el, El::Phone { .. } | El::Own(Own::Mine(_))))), (64.0, false));
    // the row leads to its page, the word at its end to Violet
    assert_eq!([page.hit(100.0, row.y + 30.0, 0.0, Hit::Back), page.hit(310.0, row.y + 30.0, 0.0, Hit::Back)].map(|h| h.map(|h| h.0)), [Some(Hit::App(n)), Some(Hit::Add(n))]);
    // its page comes out of the row, with no phone that flies from there
    let (from, small) = app.origin(&f, Scr::Add, 0.0, Hit::App(n)).unwrap();
    assert_eq!((from.at, small.is_none()), ([row.x, row.y, row.w, row.h], true));
}

/// (The owner, 28 December: "i dotn really liek hwo the screne opens when you click plus icon on the app store". It grew out of that key as a white sheet over a white page, and what is on it came when that was nearly as large as the
/// glass.) The page behind the plus comes from the right as every other page does, with all that is on it, evenly and never back; and goes back there, by its key and under a finger alike. At its end nothing jumps.
#[test]
fn the_page_behind_the_plus_comes_from_the_right_whole() {
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.since -= Duration::from_secs(5);
    s.stand();
    s.go(16);
    let copy = |c: &Canvas| { let mut o = Canvas::new(violet::W, violet::H); o.copy_rows(c, 0, violet::H as i32); o };
    let rest = copy(&s.c);
    assert_eq!(s.touch(TOUCH_DOWN, 326.0, 66.0), None);
    (0..8).for_each(|_| drop(s.go(16)));
    let Some(Ask::Open(scr, hit)) = s.touch(TOUCH_UP, 326.0, 66.0) else { panic!("the plus leads to the page") };
    assert_eq!((scr, hit), (Scr::Add, Hit::Plus));
    s.show.opens(&mut s.app, &f, &fonts, scr, hit);
    let mut way = Vec::new();
    let mut films = Vec::new();
    while s.show.on_its_way() {
        s.go(16);
        way.push(s.left());
        films.push(copy(&s.c));
        assert!(way.len() < 60);
    }
    let end = films.pop().unwrap();
    let at: Vec<f32> = way.into_iter().flatten().collect();
    assert!(at.len() > 8 && at.windows(2).all(|w| w[1] <= w[0]) && at[0] > 200.0, "{at:?}");
    // in every picture what is seen of it is the page as it will stand, so far to the right: the row for the link, in the middle of it
    for (x, c) in at.iter().zip(&films).filter(|(x, _)| **x < 330.0) {
        let px = (x * 2.0).round() as usize;
        let row = 2 * 180 * violet::W;
        let near = |k: usize| (0..720 - px - 60).step_by(7).all(|i| (c.px[row + px + 50 + i - k] & 255).abs_diff(end.px[row + 50 + i] & 255) < 40);
        assert!(near(0) || near(1), "{x}: all of it is there");
    }
    s.show.closes(&mut s.app, &f, &fonts);
    s.settles();
    s.stands();
    assert!(s.c.px[..] == rest.px[..], "and the key is as it was: {:?}", violet::still::differs(&rest, violet::Rect::new(0, 0, 720, 1600), &s.c, (0, 0)));
}

/// The owner, 28 December: "for closing the keyboard the animation is feeling rigid and not smooth" (canvas 907). What was found stands further up than it can without the keyboard, and that goes: it comes down with it, as far on its way as that
/// in every picture.
#[test]
fn what_was_found_has_its_place_again_with_the_keyboard() {
    let _look = hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::faceplate());
    let mut store = world();
    let mut s = Stage::new(&mut store, &f, &fonts);
    s.app.search(&f, true);
    (0..60).for_each(|_| drop(s.go(16)));
    "puzzle".chars().for_each(|c| s.app.key(&f, Key::Typed(c)));
    (0..90).for_each(|_| drop(s.go(16)));
    assert!(s.app.find.up && !s.app.find.keyboard.moving() && s.app.find.found.len() >= 4);
    let from = s.app.page(&f, Scr::Found).max();
    s.app.list().set(from);
    s.go(16);
    s.app.key(&f, Key::Go);
    let to = s.app.page(&f, Scr::Found).max();
    assert!(!s.app.find.up && from - to > 100.0, "{from} {to}");
    for n in 0..60 {
        s.go(16);
        let (up, off) = (s.app.find.keyboard.up(), s.app.list_ref().offset());
        assert!((off - (to + (from - to) * up)).abs() < 0.2, "picture {n}: {off} of {from} to {to} at {up}");
    }
    assert!(!s.app.find.keyboard.moving() && s.app.list_ref().offset() == to);
}
