use super::*;
use crate::facts::{tests::sources, Sources};

/// What stands on a page, a part or a row each, with where it begins.
fn rows(p: &Page) -> Vec<String> {
    let one = |q: &Put| {
        let what = match &q.el {
            El::Label(name) => name.to_string(),
            El::Row { name, value, .. } => format!("{name}: {value}"),
            _ => return None,
        };
        Some(format!("{} {what}", q.at[1]))
    };
    p.put.iter().filter_map(one).chain(p.shop.iter().flat_map(|s| parts(&s.page))).collect()
}
/// The same of a page of the App Store's kind.
fn parts(p: &page::Page<Act, ()>) -> Vec<String> {
    use page::El;
    let one = |q: &page::Put<Act, ()>| {
        let what = match &q.el {
            El::Title(s) | El::Sub(s) | El::Centre(s, _) => s.clone(),
            El::Phone { pic, sign, .. } => if sign.is_empty() { format!("looks {pic}") } else { format!("sign {sign}") },
            El::Figure(n, word) => format!("{n} {word}"),
            El::Arrival(key, _) => format!("({})", key.says().word),
            El::Key { says, .. } => format!("({})", says.word),
            El::Text(lines, _) => lines.join(" "),
            El::Line { name, value, leads } => format!("{name}: {value}{}", if *leads { " >" } else { "" }),
            El::Big(n, _) => n.clone(),
            El::Version(r) => format!("{}{}, {}, {}{}", r.name, if r.here { " *" } else { "" }, r.day, r.got, if r.there > 0.0 { format!(", {}", r.news.join(" ")) } else { String::new() }),
            El::Bring(key) => format!("({})", key.word),
            _ => "?".into(),
        };
        format!("{} {what}", q.y)
    };
    p.put.iter().map(one).collect()
}
/// The same without where it begins.
fn says(p: &Page) -> Vec<String> {
    rows(p).into_iter().map(|r| r.split_once(' ').unwrap().1.to_string()).collect()
}
/// How wide a word is depends on what the phone wears, and the tests beside these change that.
fn held() -> std::sync::MutexGuard<'static, ()> {
    crate::tests::held(crate::tests::Worn::Light)
}
fn app(f: &Facts, id: &str) -> Page {
    super::app(&Typography::load(), f, id, false, false)
}
/// The versions of an app on their page, as one comes to it.
fn past(f: &Facts, id: &str) -> Vec<String> {
    says(&versions_of(&Typography::load(), f, id, &Opens::default()))
}

/// Her ring in the middle, and three groups of rows (381).
#[test]
fn the_first_page_stands_as_the_canvas_has_it() {
    let f = Facts::of(&sources());
    let p = first(&f);
    assert_eq!((p.name.as_str(), p.put[0].at, does(&f)), ("My Violet", [8.0, 88.0, 344.0, 212.0], ("Making Tide Table".into(), "64%".into())));
    assert_eq!(
        rows(&p)[..11],
        ["332 Mine", "364 Made by me: 3 apps", "432 Changed: 3 things", "500 Time Machine: Today, 13:02", "596 Phone", "628 Name: Moto G", "696 Battery: 62%, about 9 hours", "764 Storage: 26 GB used", "832 Software: ", "928 Violet", "960 MacBook Pro: Connected"]
    );
    assert_eq!((rows(&p)[11].as_str(), p.height), ("1028 Model: GPT-6.2 Sol", 1132.0));
    // three things lead to the page about her and her Mac, and are told apart
    let leads = |y: f32| p.at(100.0, y, 0.0).map(|h| h.0);
    assert_eq!([leads(160.0), leads(990.0), leads(1050.0)], [Some(Hit::From("ring", Scr::Mac)), Some(Hit::Open(Scr::Mac)), Some(Hit::From("model", Scr::Mac))]);
    assert_eq!(p.at(100.0, 850.0, 200.0), Some((Hit::From("model", Scr::Mac), true)));
    // the name of the phone has a page of its own
    assert_eq!((leads(650.0), rows(&naming(&f)), naming(&f).name), (Some(Hit::Open(Scr::Phone)), vec!["112 Name: Moto G".to_string()], "This phone".into()));
}

#[test]
fn a_page_shows_only_what_is_known() {
    let _held = held();
    let f = Facts::of(&Sources { ui: "0|unpaired|0".into(), storage: sources().storage, ..Sources::default() });
    assert_eq!(rows(&first(&f)), ["332 Mine", "364 Made by me: None", "432 Changed: None", "500 Time Machine: ", "596 Phone", "628 Name: None yet", "696 Storage: 26 GB used", "764 Software: ", "860 Violet", "892 Mac: Not connected"]);
    assert_eq!(does(&f), ("No Mac".into(), "Violet builds on your Mac".into()));
    assert!(matches!(&apps(&f).put[..], [Put { el: El::Nothing("Nothing made yet", _), .. }]));
    let key = |p: &Page| p.foot.as_ref().map(|k| (k.word, k.hers, k.hit.clone()));
    assert_eq!([key(&apps(&f)), key(&mac(&f)), key(&app(&f, "gone")), key(&first(&f))], [Some(("Make something", true, Hit::Violet)), Some(("Connect your Mac", false, Hit::Pair)), None, None]);
    assert!(mac(&f).find(&Hit::Unpair).is_none() && app(&f, "gone").put.is_empty() && app(&f, "gone").shop.is_none());
    let says = |power: &str| charge(&phone::Charge::parse(power));
    assert_eq!([says("battery=80 charge=charging charge_ma=1000"), says("battery=80 charge=charging"), says("battery=100 charge=full"), says("battery=62"), says("error")], [Some("80%, full in 2 hours".into()), Some("80%, charging".into()), Some("100%, full".into()), Some("62%".into()), None]);
    // her Mac is away
    assert_eq!(does(&Facts::of(&Sources { mac: "MacBook~Pro|0".into(), build: "-".into(), ..sources() })).0, "Not in reach");
}

/// The same rows for what was made, what is being made first, and under it what was changed (410).
#[test]
fn what_was_made_and_what_was_changed_stand_on_one_page() {
    let f = Facts::of(&sources());
    let p = apps(&f);
    assert_eq!(rows(&p), ["112 Made by me", "144 Tide Table: 64%", "212 Dead West: Today", "280 Sunslip: Today", "348 The Score: 2 December", "444 Changed", "476 Wider gaps: Today", "544 Quieter keys: Wednesday", "612 Mulholland: Tuesday"]);
    assert!(p.put.iter().all(|q| matches!(q.el, El::Label(_)) || q.at[3] == ROW));
    assert_eq!((apps_at(&p, 0), apps_at(&p, 1)), (0.0, 0.0), "all of it is seen at once");
    // only what is there has a name over it, and a long page begins with what was asked for
    let mut f = f;
    (f.made, f.does) = (Vec::new(), Does::Idle);
    assert_eq!(rows(&apps(&f))[0], "112 Changed");
    f.made = vec![f.changed[2].clone(); 12];
    assert_eq!((apps_at(&apps(&f), 1), apps(&f).max()), (460.0, 460.0), "as far as it goes");
}

/// The owner's phone knows no day of the nine apps on it: something is known of each all the same. And the version that is here has the number it
/// has in the store, where anybody knows it.
#[test]
fn no_row_is_empty_and_no_version_is_called_the_first_that_is_not() {
    let _held = held();
    let told = |more: &str| {
        Facts::of(&Sources {
            diary: "today 20812 1798203720\nd 20812 crier:900\n".into(),
            installed: "scanner\t21000000\tScanner\npluck\t300000\tPluck\ncrier\t5000000\tCrier\nlone\t412000\tLone\n".into(),
            mine: format!("fp.mine.scanner=scan\nfp.mine.scanner.out=23|1|0\nfp.mine.scanner.by=1.0.0:17,2.0.0:6\nfp.mine.pluck=pluck\nfp.mine.pluck.out=1|0|0\nfp.mine.pluck.by=1.0:1\nfp.mine.crier=x\nfp.mine.lone=x\n{more}"),
            ..Sources::default()
        })
    };
    assert_eq!(rows(&apps(&told(""))), ["112 Made by me", "144 Crier: Today", "212 Lone: 412 KB", "280 Pluck: 1 download", "348 Scanner: 23 downloads"]);
    // on their page each has its row; which one is here, and whether there is a newer one, only where somebody knows
    let versions = |more: &str, id: &str| past(&told(more), id)[2..].to_vec();
    assert_eq!(versions("fp.mine.scanner.is=2.0.0\n", "scanner"), ["23", "downloads", "Version 2.0.0 *, , 6", "Version 1.0.0, , 17"]);
    assert_eq!(versions("fp.mine.scanner.is=2.0.0+\n", "scanner")[2], "On this phone *, Newer than 2.0.0, ");
    assert_eq!((versions("", "scanner")[2].as_str(), versions("", "pluck")), ("On this phone *, , ", vec!["1".to_string(), "download".into(), "Version 1.0 *, , 1".into()]), "one of two, and nobody knows which");
    assert_eq!(says(&app(&told("fp.mine.scanner.is=2.0.0+\n"), "scanner"))[9..11], ["Version: Newer than 2.0.0 >", "Saved data: "]);
    // one alone of which nothing is known says nothing
    assert_eq!(says(&app(&told(""), "lone")), ["Lone", "Made by me", "sign app:lone:letter/L", "(Open)", "Information", "Size: 412 KB", "Saved data: ", "(Mod with Violet)"]);
}

/// (The owner, 27 December, late: "I want that one to look like the App Store's detail page of an app".) The same parts at the same places as there: its name and one line, the phone, the figures, the one black key,
/// what is said of it, and in rows what else is known. The rest is behind the round key.
#[test]
fn an_app_has_the_page_it_has_in_the_app_store() {
    let _held = held();
    let known = sources().known.replace("app\tmoonlander\t2026-12-20", "app\tmoonlander\t2026-12-20\tSteer through red canyons\ntext\tFly low and fast over the red sand.\nlate\t20812\t98 in the last 7 days");
    let f = Facts::of(&Sources { known, keeps: std::collections::HashMap::from([("moonlander".to_string(), 1_234_567)]), ..sources() });
    let p = super::app(&Typography::load(), &f, "moonlander", true, false);
    assert_eq!(rows(&p), [
        "55 Sunslip", "77 Steer through red canyons", "110 looks 0.5", "534 12 stars", "534 1,204 downloads", "534 3 versions", "604 (Open)", "687 Fly low and fast over the red sand.",
        "739 Information", "771 Size: 11.2 MB", "839 Version: 0.5 >", "907 Saved data: 1.2 MB", "1003 (Mod with Violet)",
    ]);
    // what each does: the round keys stay where they are, everything else goes with the page
    let id = || "moonlander".to_string();
    let on = |x: f32, y: f32, off: f32| p.at(x, y, off);
    assert_eq!([on(34.0, 66.0, 90.0), on(326.0, 66.0, 90.0)], [Some((Hit::Back, false)), Some((Hit::Rest(id()), false))]);
    assert_eq!([on(180.0, 300.0, 0.0), on(180.0, 640.0, 0.0), on(60.0, 560.0, 0.0), on(180.0, 560.0, 0.0), on(300.0, 560.0, 0.0)], [Some((Hit::Phone(id()), true)), Some((Hit::Start(id()), true)), None, Some((Hit::From("downloads", Scr::Versions(id())), true)), Some((Hit::From("versions", Scr::Versions(id())), true))]);
    assert_eq!([on(60.0, 500.0, 300.0), on(60.0, 570.0, 300.0), on(60.0, 650.0, 300.0), on(60.0, 730.0, 300.0)], [None, Some((Hit::Open(Scr::Versions(id())), true)), None, Some((Hit::Mod(id()), true))]);
    // its name is written at its head: nothing else stands there meanwhile
    assert_eq!(rows(&super::app(&Typography::load(), &f, "moonlander", true, true))[..2], ["55 ", "77 Steer through red canyons"]);
    // its versions: all downloads, and what came lately, as long as that is true
    assert_eq!(past(&f, "moonlander"), ["Versions", "Sunslip", "1,204", "downloads, 98 in the last 7 days", "Version 0.5 *, Monday, 803, The glider leans into its turns, and its shadow runs along under it.", "Version 0.4, Monday, 221", "Version 0.3, Sunday, 180"]);
    let late = Facts::of(&Sources { known: sources().known.replace("\t2026-12-20\n", "\t2026-12-20\t\nlate\t20811\t98 in the last 7 days\n"), ..sources() });
    assert_eq!(past(&late, "moonlander")[3], "downloads");
}

/// There is a newer one in the store: the black key says Update, in the place of Open, and the page says it nowhere else. And so it is of an app that somebody else made.
#[test]
fn an_update_takes_the_place_of_open() {
    let _held = held();
    let old = Facts::of(&Sources { mine: sources().mine.replace("is=0.5", "is=0.4"), ..sources() });
    let (now, p) = (app(&Facts::of(&sources()), "moonlander"), app(&old, "moonlander"));
    let put = |p: &Page| rows(p).into_iter().filter(|r| !r.contains("Version: ")).map(|r| r.replace("(Update)", "(Open)")).collect::<Vec<_>>();
    assert_eq!((put(&p), says(&p).iter().filter(|w| w.contains("pdate")).count()), (put(&now), 1));
    assert_eq!(p.at(180.0, 640.0, 0.0), Some((Hit::Take("moonlander".into(), "Version 0.5".into()), true)));
    let theirs = Sources { known: sources().known + "app\tlake\t2026-12-09\tRipples\nis\t2.0\nrelease\t2.1\t1798117320\t40\t1\tIt is deeper.\nrelease\t2.0\t1797426120\t9\t1\t\n", ..sources() };
    let p = app(&Facts::of(&theirs), "lake");
    assert_eq!(says(&p)[..6], ["Lake", "Ripples", "sign app:lake:letter/L", "49 downloads", "2 versions", "(Update)"]);
    assert_eq!(p.at(180.0, 640.0, 0.0), Some((Hit::Take("lake".into(), "Version 2.1".into()), true)));
}

/// Each version that can be had has the key that brings it in its row, which is there once the row is open.
#[test]
fn a_version_has_its_way_back_in_its_row() {
    let _held = held();
    let t = Typography::load();
    let opened = |s: Sources, id: &str, n: usize| {
        let f = Facts::of(&s);
        let mut open = Opens::default();
        open.touch(&t, &super::past(&f, id), n, [0.0, 800.0], violet::frame::time(), true);
        let p = versions_of(&t, &f, id, &open);
        let key = p.shop.as_ref().unwrap().page.put.iter().find(|q| matches!(q.el, page::El::Bring(_))).map(|q| (q.x + 20.0, q.y + 20.0));
        (says(&p).into_iter().find(|w| w.starts_with('(')).unwrap_or_default(), key.and_then(|(x, y)| p.at(x, y, 0.0)).map(|h| h.0))
    };
    let take = |id: &str, name: &str| Some(Hit::Take(id.into(), name.into()));
    assert_eq!(past(&Facts::of(&sources()), "scorekeeper"), ["Versions", "The Score", "Version 3 *, 2 December, ", "Version 2, 1 December, ", "Version 1, 1 December, "], "nobody has fetched it anywhere");
    assert_eq!(opened(sources(), "scorekeeper", 1), ("(Go back to this)".into(), take("scorekeeper", "Version 2")));
    assert_eq!(opened(sources(), "moonlander", 1), ("(Go back to this)".into(), take("moonlander", "Version 0.4")));
    let old = Sources { mine: sources().mine.replace("is=0.5", "is=0.4"), ..sources() };
    assert_eq!([opened(old.clone(), "moonlander", 2), opened(old, "moonlander", 1)], [("(Go back to this)".into(), take("moonlander", "Version 0.3")), (String::new(), None)]);
    // nobody brings back what somebody else made and the store does not have
    assert_eq!(opened(sources(), "lake", 0), (String::new(), None));
    // of a long row of builds the phone knows the last ones, and how many there were
    let e: String = (0..12).map(|k| format!("e {} {} v tide\n", 1_797_000_000i64 + k * 86_400, if k == 0 { '+' } else { '*' })).collect();
    let many = Facts::of(&Sources { diary: format!("today 20812 1798203720\na tide v v 14 1797000000 {}\n{e}m 5\n", 1_797_000_000i64 + 11 * 86_400), installed: "tide\t1000\tTide\n".into(), ..Sources::default() });
    assert_eq!((past(&many, "tide").len(), says(&app(&many, "tide"))[3].as_str()), (14, "14 versions"));
}

/// One that was here before anybody looked, and one from the store: what is not known does not stand there.
#[test]
fn of_an_app_only_what_is_known_is_said() {
    let _held = held();
    let of = |s: &Sources, id: &str| says(&app(&Facts::of(s), id));
    let before = Sources { installed: "drive30\t21000000\tDrive 30\n".into(), diary: "today 20812 1798203720\n".into(), mine: "fp.mine.drive30=arcade\n".into(), ..Sources::default() };
    let bare = ["Drive 30", "Made by me", "sign app:drive30:letter/D", "(Open)", "Information", "Size: 21 MB", "Saved data: ", "(Mod with Violet)"];
    assert_eq!(of(&before, "drive30"), bare);
    // (nor how long somebody was at it, however long that is)
    let used = Sources { diary: "today 20812 1798203720\nd 20812 drive30:7200\nd 20803 drive30:600\n".into(), ..before.clone() };
    assert_eq!(of(&used, "drive30"), bare);
    // how much it keeps comes into its row as soon as the phone has said: nothing moves for it
    let keeps = |n: u64| rows(&app(&Facts::of(&Sources { keeps: std::collections::HashMap::from([("drive30".to_string(), n)]), ..before.clone() }), "drive30"));
    let none = rows(&app(&Facts::of(&before), "drive30"));
    assert_eq!((keeps(0)[6].as_str(), keeps(52_000)[6].as_str(), keeps(0)[7..].to_vec()), ("729 Saved data: Nothing yet", "729 Saved data: 52 KB", none[7..].to_vec()));
    assert_eq!(of(&sources(), "lake"), ["Lake", "From the App Store", "sign app:lake:letter/L", "(Open)", "Information", "Size: 900 KB", "Saved data: ", "(Mod with Violet)"]);
    // when it was made is said where nobody has said what it is
    assert_eq!([on("Today"), on("Saturday"), on("1 December")], ["Made today", "Made on Saturday", "Made on 1 December"]);
    let f = Facts::of(&sources());
    assert_eq!([whose(&f, "hypernova"), whose(&f, "lake"), whose(&f, "gone")], ["Changed by me", "From the App Store", "Not on this phone"]);
}

/// (386)
#[test]
fn violet_and_her_mac_stand_as_the_canvas_has_them() {
    let p = mac(&Facts::of(&sources()));
    assert_eq!(rows(&p), ["454 Model", "486 GPT-6.2 Sol: Change", "582 Violet may", "614 See the screen: Always", "682 Use the microphone: ", "778 Unpair: "]);
    assert_eq!((p.height, &p.put[1].el, p.put[1].at[1]), (858.0, &El::Head("MacBook Pro".into(), "Connected since Tuesday".into()), 290.0));
    assert_eq!(figures(&p), ["364 1 made at 65.33", "364 5 changed at 180.00", "364 1 h this week at 294.67"], "one in the middle, the others as far from it");
}

/// The figures of a page, each with where it begins and where its middle is.
fn figures(p: &Page) -> Vec<String> {
    p.put.iter().filter_map(|q| if let El::Figure(n, word) = &q.el { Some(format!("{} {n} {word} at {:.2}", q.at[1], q.at[0] + q.at[2] / 2.0)) } else { None }).collect()
}
/// The solid shape, and what is said under it.
fn solid(p: &Page) -> (El, f32, String, String) {
    let El::Head(name, line) = &p.put[1].el else { panic!("{:?}", p.put[1]) };
    assert_eq!((p.put[0].at, p.put[1].at[1]), ([78.0, 146.0, 204.0, 96.0], 268.0));
    (p.put[0].el.clone(), p.put[1].at[3], name.clone(), line.clone())
}

/// (411)
#[test]
fn the_battery_stands_as_the_canvas_has_it() {
    let p = battery(&Facts::of(&sources()));
    assert_eq!(solid(&p), (El::Level { full: 118.0 }, 50.0, "62%".into(), "About 9 hours left".into()));
    assert_eq!(figures(&p), ["342 9 h left at 65.33", "342 2 h used today at 180.00", "342 38% since morning at 294.67"]);
    assert_eq!(rows(&p), ["432 Used today", "464 Sunslip: 42 min", "532 Music: 31 min", "600 Violet: 20 min", "668 Messages: 18 min", "736 Notes: 9 min"], "a minute at least");
    assert_eq!((p.height, p.at(100.0, 546.0, 0.0).map(|h| h.0)), (840.0, Some(Hit::Start("music".into()))));
    // what is not known is left out, and the others share the width
    let of = |power: &str, diary: String| battery(&Facts::of(&Sources { power: power.into(), diary, ..sources() }));
    let cable = of("battery=80 charge=charging charge_ma=1000", sources().diary);
    assert_eq!((solid(&cable).3, figures(&cable)[0].as_str(), cable.full()), ("Charging".into(), "342 2 h until full at 65.33", Some(152.0)));
    let cable = of("battery=80 charge=charging", sources().diary);
    assert_eq!(figures(&cable), ["342 2 h used today at 94.00", "342 36% since morning at 266.00"]);
    let full = of("battery=100 charge=full", String::new());
    assert_eq!((solid(&full), full.put.len()), ((El::Level { full: 190.0 }, 50.0, "100%".into(), "Full".into()), 2));
    let bare = of("battery=5", "today 0 0\nd 0 music:1860 notes:30\n".into());
    assert_eq!((solid(&bare), figures(&bare).len()), ((El::Level { full: 9.5 }, 30.0, "5%".into(), String::new()), 0));
    assert_eq!(rows(&bare), ["330 Used since it started", "362 Music: 31 min"]);
    assert!(of("error", sources().diary).put.is_empty());
}

/// What is used, of how much, what is free; and under it what it is made of, the largest first (573).
#[test]
fn the_storage_says_what_is_used() {
    let p = storage(&Facts::of(&sources()));
    assert_eq!(p.put[..2].iter().map(|q| (q.at[1], q.el.clone())).collect::<Vec<_>>(), [(112.0, El::Big("26 GB".into())), (180.0, El::Say("used of 64 GB, 38 GB free".into()))]);
    assert_eq!(rows(&p), ["232 Files: 24.8 GB", "300 System: 1.2 GB", "368 Sunslip: 11.2 MB", "436 Dead West: 4.1 MB", "504 Mulholland: 2.3 MB", "572 Lake: 900 KB", "640 The Score: 412 KB", "708 Python: 400 KB"]);
    assert_eq!(p.at(100.0, 450.0, 0.0).map(|h| h.0), Some(Hit::Open(Scr::App("violetcity".into()))));
    // nothing is there but what the phone was made with, and a phone that does not say
    let bare = |storage: &str| super::storage(&Facts::of(&Sources { storage: storage.into(), installed: String::new(), ..sources() }));
    assert_eq!(rows(&bare("apps=10000000000 apps_free=10000000000 files=52000000000 files_free=51200000000")), ["232 Files: 800 MB"]);
    assert!(bare("error").put.is_empty());
}

/// Whatever is on the phone: the rows add up to the figure over them, as somebody would add them up.
#[test]
fn the_rows_of_the_storage_add_up_to_the_figure() {
    // (the owner's phone on 26 December, and one with more apps than have rows, and one where something else takes room)
    let phone = "apps=10000003072 apps_free=9915900000 files=45495857152 files_free=45494357152 system=201326592";
    let apps = "drive\t21300000\tMulholland Drive\nsmooth\t21100000\tMulholland Smooth\nhd\t20900000\tDrive HD\nwest\t12000000\tWest Fast\nscanner\t5400000\tScanner\nsynth\t900000\tSynth\nsketch\t800000\tSketch\ncrier\t800000\tCrier\npluck\t800000\tPluck\n";
    let of = |storage: &str, installed: &str| super::storage(&Facts::of(&Sources { storage: storage.into(), installed: installed.into(), ..sources() }));
    let p = of(phone, apps);
    assert_eq!((&p.put[0].el, &p.put[1].el), (&El::Big("287 MB".into()), &El::Say("used of 56 GB, 55 GB free".into())));
    assert_eq!(rows(&p).iter().map(|r| r.split_once(' ').unwrap().1).collect::<Vec<_>>(), ["System: 201.3 MB", "Mulholland Drive: 21.3 MB", "Mulholland Smooth: 21.1 MB", "Drive HD: 20.9 MB", "West Fast: 12 MB", "Scanner: 5.4 MB", "3 more apps: 2.4 MB", "Files: 1.5 MB", "Synth: 900 KB"]);
    for (storage, installed) in [(phone, apps), (phone, "drive\t21300000\tDrive\npython\t30000000\tPython\tpackage\n"), (phone, ""), (&sources().storage[..], &sources().installed[..])] {
        let p = of(storage, installed);
        let read = |text: &str| {
            let (n, unit) = text.split_once(' ').unwrap();
            n.parse::<f64>().unwrap() * match unit { "KB" => 1e3, "MB" => 1e6, _ => 1e9 }
        };
        let sum: f64 = p.put.iter().filter_map(|q| if let El::Row { value, .. } = &q.el { Some(read(value)) } else { None }).sum();
        let El::Big(figure) = &p.put[0].el else { panic!() };
        assert_eq!(&phone::size(sum.round() as u64), figure, "{:?}", rows(&p));
        let values: Vec<f64> = p.put.iter().filter_map(|q| if let El::Row { value, .. } = &q.el { Some(read(value)) } else { None }).collect();
        assert!(values.windows(2).all(|w| w[0] >= w[1]), "the largest first");
    }
}
