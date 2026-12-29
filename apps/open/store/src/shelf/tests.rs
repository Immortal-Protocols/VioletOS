use super::*;
use crate::catalogue;
use crate::github::{derive_title, parse_search_json};

fn said(repo: &str, d: &str) -> (String, String, String) {
    let id = crate::github::derive_pkg_id(repo, repo.split('/').nth(1).unwrap()).unwrap_or_default();
    tidy(&derive_title(repo.split('/').nth(1).unwrap(), &id), d)
}

#[test]
fn makers_words_become_a_name_a_line_and_a_text() {
    for (repo, d, name, line) in [
        ("Leanderlorenzo/violetos-night-shift", "Night Shift · Native VioletOS game for AArch64. Play the Ink edition of Night Shift.", "Night Shift", "Play the Ink edition of Night Shift"),
        ("Leanderlorenzo/violetos-arrakis", "Arrakis · Native VioletOS game for AArch64. Hunt in the dunes as the desert moves from daylight to amber dusk.", "Arrakis", "Hunt in the dunes"),
        ("klarus/violetos-capta", "Capta for VioletOS: capture everything, next actions by context, waiting for, review. Offline, no permissions.", "Capta", "Capture everything"),
        ("wonderdawg/violetos-inkwater", "Ink and Water for VioletOS", "Ink and Water", ""),
        ("wonderdawg/share-clock-61a6815cf084", "Share Clock, a Rust app for VioletOS", "Share Clock", ""),
        ("wonderdawg/violetos-hypernova", "Hypernova — native Rust neon-violet bullet-hell arcade shooter for VioletOS", "Hypernova", ""),
        ("Leanderlorenzo/violetos-pebbles", "VioletOS Store test app · A tap counter with undo and private local storage", "Pebbles", "A tap counter with undo"),
        ("n9e6y/violetos-morse", "Send, read and learn Morse code on VioletOS. Mission #194.", "Morse", "Send, read and learn Morse code"),
        ("ConProgramming/violet-pdfreader", "Minimal native offline PDF reader for VioletOS", "PDF Reader", "Minimal native offline PDF reader"),
        ("ConProgramming/violet-converter", "Native VioletOS unit and currency converter for Mission #179", "Converter", "Unit and currency converter"),
        ("Immortal-Protocols/violetos-ladybird", "Ladybird web browser for VioletOS (Live-First VioletGlass + NEON FFmpeg video)", "Ladybird", "Ladybird web browser"),
        ("nivi/marble-run", "Marble Circuit for VioletOS. Six isometric touch-controlled marble races.", "Marble Circuit", ""),
        ("mattijsf/sumdoku-violetos", "A number puzzle", "Sumdoku", "A number puzzle"),
        ("Leanderlorenzo/violetos-mad-max", "MAD MAX for VioletOS. Runs the original browser game through the Violet Apps Mac companion on the same Wi-Fi.", "MAD MAX", "Runs the original browser game"),
    ] {
        let (n, l, t) = said(repo, d);
        assert_eq!((n.as_str(), l.as_str()), (name, line), "{repo}: {t}");
        assert!(!t.contains("VioletOS") && !t.contains(".."), "{t}");
    }
    assert_eq!(said("klarus/violetos-capta", "Capta for VioletOS: capture everything, next actions by context, waiting for, review. Offline, no permissions.").2, "Capture everything, next actions by context, waiting for, review. Offline, no permissions.");
}

fn some() -> Vec<App> {
    let item = |full: &str, d: &str, at: &str, topics: &str| {
        let (owner, name) = full.split_once('/').unwrap();
        format!("{{\"full_name\":\"{full}\",\"name\":\"{name}\",\"owner\":{{\"login\":\"{owner}\"}},\"description\":\"{d}\",\"stargazers_count\":0,\"forks_count\":2,\"created_at\":\"{at}T10:00:00Z\",\"default_branch\":\"main\",\"topics\":[{topics}]}}")
    };
    let raw = format!(
        "{{\"items\":[{}]}}",
        [
            item("Leanderlorenzo/violetos-dead-west", "Dead West · Native VioletOS game for AArch64. Fight through waves in the West.", "2026-12-20", "\"game\",\"violetos\""),
            item("Leanderlorenzo/Dead-West-Violet-OS", "Dead West for VioletOS. A native, offline AArch64 game.", "2026-12-21", "\"game\""),
            item("klarus/violetos-planiko", "Planiko for VioletOS: plan the day, check in and out.", "2026-12-23", ""),
            item("jeremywilles/violet-win", "Open-source Rust and Tauri v2 companion for VioletOS on Windows", "2026-12-22", "\"windows\""),
            item("wonderdawg/violetos-metro", "Metronome for VioletOS", "2026-12-20", ""),
        ]
        .join(",")
    );
    let remote = parse_search_json(raw.as_bytes()).unwrap();
    all(&catalogue::build_with_remote("abi64\tABI 64\nc64\tABI C64\nchess\tChess\nmusic\tMusic\n", "@chess\ncaps:\n@music\ncaps: net\n", &remote), &remote, "", &|_| None)
}

#[test]
fn the_shelves_hold_what_is_real_and_each_thing_once() {
    let apps = some();
    let names = |v: Vec<&App>| v.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(newest(&apps)), ["Planiko", "Dead West", "Metronome"], "the newest first, twice the same once, no companion for a computer, nothing that is nowhere to be had");
    assert_eq!(apps.iter().find(|a| a.name == "Dead West").map(|a| (a.repo.as_str(), a.forks)), Some(("Leanderlorenzo/Dead-West-Violet-OS", 2)));
    assert_eq!((names(of(&apps, 0)), names(of(&apps, 1)), names(of(&apps, 2))), (vec!["Dead West".to_string()], vec!["Planiko".into()], vec!["Metronome".into()]));
    assert!(here(&apps).is_empty(), "part of Violet, both");
    assert_eq!(names(search(&apps, "wes")), ["Dead West"]);
    // what begins with it, then what has a word that does, then what has it anywhere; and from three letters on what is said of it at length
    assert_eq!((names(search(&apps, "M"))[..2].to_vec(), names(search(&apps, "w"))[0].as_str(), names(search(&apps, "e")).len()), (vec!["Metronome".to_string(), "Music".into()], "Dead West", 5));
    assert_eq!((names(search(&apps, "leander")), names(search(&apps, "offline")), names(search(&apps, " ")), names(search(&apps, "wx"))), (vec!["Dead West".to_string()], vec!["Dead West".into()], vec![], vec![]));
    assert_eq!((names(by(&apps, "leanderlorenzo")), day("2026-12-20").as_str(), day("x").as_str()), (vec!["Dead West".to_string()], "20 December", ""));
}

#[test]
fn what_the_agent_made_is_its_owners_and_nothing_else_is() {
    let item = |full: &str, d: &str| {
        let (owner, name) = full.split_once('/').unwrap();
        format!("{{\"full_name\":\"{full}\",\"name\":\"{name}\",\"owner\":{{\"login\":\"{owner}\"}},\"description\":\"{d}\",\"stargazers_count\":4,\"forks_count\":0,\"created_at\":\"2026-12-20T10:00:00Z\",\"pushed_at\":\"2026-12-21T10:00:00Z\",\"default_branch\":\"main\",\"topics\":[]}}")
    };
    let raw = format!("{{\"items\":[{}]}}", [item("Ann/tally-61a6815cf084", "Tally, a Python app for VioletOS"), item("ann/violetos-dunes", "Dunes for VioletOS"), item("bo/pond-61a6815cf084", "Pond, a Python app for VioletOS")].join(","));
    let remote = parse_search_json(raw.as_bytes()).unwrap();
    // on the phone: one the agent put into the store, one of its own, one of the same name as somebody else's, one that came by
    // its address, one of which the store lost the receipt, and Violet's own
    let home = "tally\tTally\negg\tEgg Timer\npond\tPond\nfar\tFar\nlost\tLost\nchess\tChess\n";
    let installed = ".free\t9\t\ntally\t100\tTally\negg\t200\tEgg Timer\npond\t300\tPond\nfar\t400\tFar\nlost\t500\tLost\n";
    let came = |id: &str| match id {
        "far" => Some("cy/far-away".to_string()),
        "lost" => Some(String::new()),
        _ => None,
    };
    let entries = catalogue::build_with_state(home, "@chess\ncaps:\n", installed, &remote);
    let apps = all(&entries, &remote, "ann", &came);
    let names = |v: Vec<&App>| v.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
    let one = |name: &str| apps.iter().find(|a| a.name == name && a.here).unwrap();
    assert_eq!(names(made(&apps, "Ann")), ["Egg Timer", "Pond", "Dunes", "Tally"], "what is only here first");
    assert_eq!((one("Tally").repo.as_str(), one("Tally").own, one("Tally").pushed), ("Ann/tally-61a6815cf084", false, 1_797_847_200), "one application, not two");
    assert_eq!(apps.iter().filter(|a| a.name == "Tally").count(), 1);
    assert_eq!((one("Pond").own, one("Pond").repo.as_str()), (true, ""), "not the one bo has in the store");
    assert_eq!((one("Far").repo.as_str(), one("Far").by.as_str(), one("Far").own), ("cy/far-away", "cy", false));
    assert_eq!((one("Lost").own, one("Lost").by.as_str()), (false, ""), "it is nobody's any more, but not made here");
    assert_eq!(names(here(&apps)), ["Egg Timer", "Far", "Lost", "Pond", "Tally"], "Chess is part of Violet");
    // nobody is known to be the owner: only what is on the phone alone is theirs
    assert_eq!(names(made(&all(&entries, &remote, "", &came), "")), ["Egg Timer", "Pond", "Tally"]);
}
