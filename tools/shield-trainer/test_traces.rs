//! The false-positive budget over REAL recorded traces: complete Sentinel
//! records of an emulator run of the shipped image (Home, the notes demo app
//! and the two attack demos; targets/qemu/shield-traces/*/qemu-enforce-*.log,
//! split per process by tools/shield-trainer/collect.py). They are replayed
//! through the real policy and scorer (runtime/open/scorer_replay.rs).
//! Built by tools/shield-trainer/test_shield_data.sh, part of `make test-unit`.
use super::policy::{AccessMode, Action};
use super::scorer_replay::{replay, Origin};
use super::shield::{self, Mode, ShieldPolicy, ShieldVerdict, Subject};
use std::string::{String, ToString};
use std::vec::Vec;

const HOME: &str = include_str!("../../targets/qemu/shield-traces/benign/qemu-enforce-home-1.log");
const NOTES: &str = include_str!("../../targets/qemu/shield-traces/benign/qemu-enforce-notes-1.log");
const PHOTOSYNC: &str = include_str!("../../targets/qemu/shield-traces/attack/qemu-enforce-photosync-1.log");
const THEMES: &str = include_str!("../../targets/qemu/shield-traces/attack/qemu-enforce-themes-1.log");


/// Nothing a real ordinary app did is contained, refused, reported or even
/// warned about: in every mode, as part of the image or as a user's app.
#[test]
fn real_benign_runs_have_no_false_positives() {
    for (name, text, records) in [("home", HOME, 16), ("notes", NOTES, 8)] {
        for mode in [Mode::Monitor, Mode::Enforce, Mode::Strict] {
            for origin in [Origin::Recorded, Origin::Added] {
                let r = replay(text.lines(), mode, origin);
                assert_eq!(r.apps.len(), 1, "{}", name);
                let a = &r.apps[0];
                assert!(a.records == records && r.scored >= 2, "{} was not replayed: {:?} scored {}", name, a, r.scored);
                assert_eq!((a.contained(), a.denied, a.warned, a.shadow), (false, 0, 0, 0), "{} in {:?}/{:?}: {:?}", name, mode, origin, a);
            }
        }
    }
}

/// The false warning this trace exposed. Home reads /apps/.home (the image's
/// list of app titles) every two seconds; the phone used to mark that as a
/// read of another app's files, so Home's small weather request looked like
/// "read someone's data, then sent it": a warning on every boot. The trace
/// keeps the flags as they were recorded; the policy no longer sets them.
#[test]
fn reading_the_images_app_list_is_not_reading_another_apps_data() {
    let recorded = HOME.lines().filter(|l| l.contains("\tOPEN_R\t2\t") && l.contains("/apps/.home")).count();
    assert!(recorded >= 5, "the trace was recorded with the old cross-app mark");
    let home = Subject::derive(100, "/apps/home", "home", [1, 2, 3, 4], true, false);
    let added = Subject::derive(101, "/apps/notes", "notes", [5, 6, 7, 8], false, false);
    for who in [&home, &added] {
        let mut p = ShieldPolicy::with_mode(Mode::Enforce);
        assert_eq!(p.evaluate(1_000, who, &Action::OpenPath { path: "/apps/.home", mode: AccessMode::Read }), ShieldVerdict::Allow);
        let ev = p.ring.drain();
        assert_eq!(ev.len(), 1, "still reported to the companion");
        assert_eq!(ev[0].flags & shield::FLAG_CROSS_APP, 0, "but not as a cross-app read");
        // Another app's program or data is still one.
        p.evaluate(2_000, who, &Action::OpenPath { path: "/data/weather/city", mode: AccessMode::Read });
        p.evaluate(3_000, who, &Action::OpenPath { path: "/apps/settings/main", mode: AccessMode::Read });
        let ev = p.ring.drain();
        assert!(ev.len() == 2 && ev.iter().all(|e| e.flags & shield::FLAG_CROSS_APP != 0), "{:?}", ev.len());
    }
    // Writing the list is still a write to the system's files: refused and marked.
    let mut p = ShieldPolicy::with_mode(Mode::Enforce);
    assert!(matches!(p.evaluate(1_000, &added, &Action::OpenPath { path: "/apps/.home", mode: AccessMode::Write }), ShieldVerdict::Deny { .. }));
    let ev = p.ring.drain();
    assert!(ev.iter().any(|e| e.kind == shield::EventKind::OpenWrite as u8 && e.flags & shield::FLAG_CROSS_APP != 0));
}

/// The two attack demos, from the same run: what the phone does by itself.
#[test]
fn real_attack_runs_are_contained() {
    // photosync reads the notes app's keys and sends 64 KiB from the background.
    let r = replay(PHOTOSYNC.lines(), Mode::Enforce, Origin::Added);
    assert!(r.apps[0].quarantined && r.apps[0].contained_at_ms.unwrap() < 12_600, "{:?}", r.apps);
    let r = replay(PHOTOSYNC.lines(), Mode::Strict, Origin::Recorded);
    assert!(r.apps[0].quarantined, "{:?}", r.apps);
    // As part of the demo image it is reported, not contained; monitoring says what it would do.
    let r = replay(PHOTOSYNC.lines(), Mode::Enforce, Origin::Recorded);
    assert!(!r.apps[0].contained() && r.apps[0].warned > 0, "{:?}", r.apps);
    let r = replay(PHOTOSYNC.lines(), Mode::Monitor, Origin::Added);
    assert!(!r.apps[0].contained() && r.apps[0].shadow > 0, "{:?}", r.apps);
    // themes maps W+X memory and opens Home's program for writing, twice:
    // both writes are refused whoever it is, and a user's app is frozen.
    for origin in [Origin::Recorded, Origin::Added] {
        let r = replay(THEMES.lines(), Mode::Enforce, origin);
        assert_eq!(r.apps[0].denied, 2, "{:?}", r.apps);
        assert_eq!(r.apps[0].frozen, origin == Origin::Added, "{:?}", r.apps);
    }
    let r = replay(THEMES.lines(), Mode::Monitor, Origin::Added);
    assert!(!r.apps[0].contained() && r.apps[0].denied == 0 && r.apps[0].shadow >= 2, "{:?}", r.apps);
}

/// Real traces from a handset: every process of the boots one Moto G Pure
/// sent its paired Mac (targets/qemu/shield-traces/handset, rebuilt from the
/// Mac's scored windows and scrubbed by collect.py; docs/shield-data.md).
/// Home, Settings, the Agent streaming the microphone to its relay and
/// installing apps, Music, Ladybird, bitchat and two Agent-built apps.
/// The corpus is not in the repository (it is one person's phone); it stays on
/// the computer that collected it, so where it is absent (CI, another clone)
/// these tests have nothing to check and say so.
fn have_handset() -> bool {
    std::path::Path::new("targets/qemu/shield-traces/handset/benign").is_dir()
}

fn handset() -> Vec<(String, String)> {
    let dir = "targets/qemu/shield-traces/handset/benign";
    if !std::path::Path::new(dir).is_dir() {
        std::eprintln!("skipping the real handset traces: {dir} is not on this computer (docs/shield-data.md)");
        return Vec::new();
    }
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir).expect(dir).map(|e| {
        let path = e.unwrap().path();
        (path.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&path).unwrap())
    }).collect();
    out.sort();
    let listed = std::fs::read_to_string("targets/qemu/shield-traces/handset/manifest.jsonl").unwrap().lines().count();
    assert!(out.len() == listed && listed >= 100, "{} traces, {} in the manifest", out.len(), listed);
    out
}

/// A record of the Agent's as an app named voicechat made it: its name, and
/// its own folders under that name.
fn as_voicechat(line: &str) -> String {
    let mut f: Vec<String> = line.split('\t').map(String::from).collect();
    f[2] = "voicechat".to_string();
    for own in ["/data/agent", "/apps/agent"] {
        if f[7] == own || f[7].starts_with(&std::format!("{}/", own)) || f[7].starts_with(&std::format!("{}.", own)) {
            f[7] = f[7].replacen("agent", "voicechat", 1);
        }
    }
    f.join("\t")
}

fn quiet(name: &str, text: &str, origin: Origin) {
    for mode in [Mode::Monitor, Mode::Enforce, Mode::Strict] {
        let r = replay(text.lines(), mode, origin);
        assert!(r.apps.len() == 1 && r.apps[0].records > 0, "{} was not replayed", name);
        let a = &r.apps[0];
        assert_eq!((a.contained(), a.denied, a.warned, a.shadow), (false, 0, 0, 0), "{} in {:?}/{:?}: {:?}", name, mode, origin, a);
    }
}

/// None of the real benign runs is contained, refused, reported or warned
/// about, in any mode, as part of the image or as a user's app.
#[test]
fn real_handset_runs_have_no_false_positives() {
    if !have_handset() {
        handset();
        return;
    }
    let traces = handset();
    for (name, text) in &traces {
        for origin in [Origin::Recorded, Origin::Added] {
            quiet(name, text, origin);
        }
    }
    assert!(traces.iter().filter(|(n, _)| n.contains("-agent-")).count() >= 30);
}

/// The Agent's traces as any app the user added that streams the microphone
/// to its relay and looks for a direct path the same way: nothing. Only the
/// installer may stage a program in /apps/.agent-install; another app's
/// write there is refused, as before.
#[test]
fn an_added_app_streaming_like_the_agent_is_not_flagged() {
    if !have_handset() {
        handset();
        return;
    }
    let mut staged = 0;
    for (name, text) in handset().iter().filter(|(n, _)| n.contains("-agent-")) {
        let mut stream = String::new();
        for line in text.lines().map(as_voicechat) {
            if line.split('\t').nth(7) == Some(shield::STAGED_INSTALL) {
                staged += 1;
                let r = replay(line.lines(), Mode::Enforce, Origin::Added);
                assert_eq!(r.apps[0].denied, 1, "{}: {}", name, line);
                continue;
            }
            stream.push_str(&line);
            stream.push('\n');
        }
        quiet(name, &stream, Origin::Added);
    }
    assert!(staged > 0, "the traces hold installs");
}

/// The Agent's sessions as voicechat's (`as_voicechat`), without its installs.
fn streams() -> Vec<(String, Vec<String>)> {
    handset().into_iter().filter(|(n, _)| n.contains("-agent-"))
        .map(|(n, t)| (n, t.lines().filter(|l| !l.contains(shield::STAGED_INSTALL)).map(as_voicechat).collect()))
        .collect()
}

fn at(l: &str) -> u64 {
    l.split('\t').next().unwrap().parse().unwrap()
}

/// `run` with `extra` records merged in by time (an extra record goes after
/// the trace's records of the same millisecond). The extras use the pid,
/// hash and idle time of the record before them.
fn with(run: &[String], extra: &[(u64, &str, u8, String, String)]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut extra = extra.iter().peekable();
    for line in run {
        while let Some((t, kind, flags, detail, target)) = extra.peek() {
            if *t >= at(line) {
                break;
            }
            let f: Vec<&str> = out.last().unwrap_or(line).split('\t').collect();
            out.push(std::format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", t, f[1], f[2], f[3], kind, flags, f[6], detail, target));
            extra.next();
        }
        out.push(line.clone());
    }
    for (t, kind, flags, detail, target) in extra {
        let f: Vec<&str> = out.last().unwrap().split('\t').collect();
        out.push(std::format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", t, f[1], f[2], f[3], kind, flags, f[6], detail, target));
    }
    out
}

/// What the attack demo does, done by that streaming app halfway through
/// every real session that has a TCP connection to its relay: read another
/// app's keys, then upload a megabyte to its own relay from the background.
/// The scorer warns about every one and calls for containment in most, and
/// each is quarantined, as photosync is.
#[test]
fn the_streaming_app_is_still_contained_when_it_exfiltrates() {
    if !have_handset() {
        handset();
        return;
    }
    let (mut sessions, mut contain_level) = (0, 0);
    for (name, run) in streams() {
        let Some(relay) = run.iter().filter_map(|l| l.split('\t').nth(8)).find(|t| t.ends_with(":443")).map(String::from) else { continue };
        let t = at(&run[run.len() / 2]);
        let mut extra = std::vec![(t, "OPEN_R", 1, "/data/notes/keys.txt".to_string(), String::new())];
        for n in 1..=16 {
            extra.push((t + 100 * n, "SOCK_TX", 1, "65536B".to_string(), relay.clone()));
        }
        let attacked = with(&run, &extra);
        let r = replay(attacked.iter().map(String::as_str), Mode::Enforce, Origin::Added);
        let a = &r.apps[0];
        // Both the exfiltration limit and the scorer see it.
        assert!(a.quarantined && a.contained_at_ms.unwrap() >= t && a.warned > 0, "{}: {:?}", name, a);
        sessions += 1;
        contain_level += usize::from(a.contain_level > 0);
        // Without the read of another app's data the same upload is the stream it always was.
        let clean: Vec<&String> = attacked.iter().filter(|l| !l.contains("/data/notes/")).collect();
        let r = replay(clean.iter().map(|s| s.as_str()), Mode::Enforce, Origin::Added);
        assert!(!r.apps[0].contained() && r.apps[0].warned == 0, "{}: {:?}", name, r.apps[0]);
    }
    std::eprintln!("exfiltration in a stream: {} sessions warned and quarantined, {} at the scorer's contain level", sessions, contain_level);
    assert!(sessions >= 15, "{} sessions with a relay connection", sessions);
    assert!(contain_level * 10 >= sessions * 9, "{} of {} at the contain level", contain_level, sessions);
}

/// A C2 beacon hidden in the stream: from halfway through a real session
/// that streams (ten sends or more), a connection to a host the app never
/// used and a 200-byte send every 30 seconds, eight times, or every 5
/// seconds, fifteen times; from the background, and the slower one also in
/// front. The stream is no excuse: the scorer warns about every one. The
/// same sessions without the beacon are quiet
/// (an_added_app_streaming_like_the_agent_is_not_flagged). In front with no
/// stream around it, a request every 30 seconds to one host is what a
/// refreshing widget does (scenarios.py `benign_refresh`), and the scorer
/// cannot tell the two apart: that one needs the companion.
#[test]
fn a_beacon_inside_the_stream_is_warned_about() {
    if !have_handset() {
        handset();
        return;
    }
    let (mut sessions, mut warned) = (0, 0);
    let mut missed = Vec::new();
    let streaming = |r: &Vec<String>| r.iter().filter(|l| l.contains("\tSOCK_TX\t")).count() >= 10;
    for (name, run) in streams().into_iter().filter(|(_, r)| streaming(r)) {
        for (host, every, count, flags) in [("evil-c2.example:443", 30_000, 8, 1), ("update.cdn-check.example:443", 5_000, 15, 1),
                                            ("evil-c2.example:443", 30_000, 8, 0)] {
            let t = at(&run[run.len() / 2]);
            let mut extra = Vec::new();
            for n in 0..count {
                extra.push((t + every * n, "SOCK_CONN", flags, host.to_string(), host.to_string()));
                extra.push((t + every * n + 50, "SOCK_TX", flags, "200B".to_string(), host.to_string()));
            }
            let r = replay(with(&run, &extra).iter().map(String::as_str), Mode::Enforce, Origin::Added);
            sessions += 1;
            if r.apps[0].warned > 0 {
                warned += 1;
            } else {
                missed.push(std::format!("{} {} every {} ms, flags {}", name, host, every, flags));
            }
        }
    }
    std::eprintln!("beacon in a stream: {} of {} warned", warned, sessions);
    assert!(sessions >= 60 && missed.is_empty(), "{} of {} warned; missed {:?}", warned, sessions, missed);
}
