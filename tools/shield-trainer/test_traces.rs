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
fn handset() -> Vec<(String, String)> {
    let dir = "targets/qemu/shield-traces/handset/benign";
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

/// What the attack demo does, done by that streaming app halfway through a
/// real session: read another app's keys, then upload a megabyte to its own
/// relay from the background. Contained, as photosync is.
#[test]
fn the_streaming_app_is_still_contained_when_it_exfiltrates() {
    let traces = handset();
    let relay_tx = |t: &str| t.lines().filter(|l| l.contains("\tSOCK_TX\t") && l.ends_with(":443")).count();
    let (name, text) = traces.iter().filter(|(n, _)| n.contains("-agent-")).max_by_key(|(_, t)| relay_tx(t)).unwrap();
    let lines: Vec<&str> = text.lines().filter(|l| !l.contains(shield::STAGED_INSTALL)).collect();
    let half = lines.len() / 2;
    let relay = lines.iter().filter_map(|l| l.split('\t').nth(8)).find(|t| t.ends_with(":443")).expect("a relay connection");
    let at = |l: &str| l.split('\t').next().unwrap().parse::<u64>().unwrap();
    let t = at(lines[half]);
    let mut run: Vec<String> = lines[..half].iter().map(|l| as_voicechat(l)).collect();
    let (pid, sha) = { let f: Vec<&str> = run[0].split('\t').collect(); (f[1].to_string(), f[3].to_string()) };
    run.push(std::format!("{}\t{}\tvoicechat\t{}\tOPEN_R\t1\t600\t/data/notes/keys.txt\t", t, pid, sha));
    for n in 1..=16 {
        run.push(std::format!("{}\t{}\tvoicechat\t{}\tSOCK_TX\t1\t600\t65536B\t{}", t + 100 * n, pid, sha, relay));
    }
    let r = replay(run.iter().map(String::as_str), Mode::Enforce, Origin::Added);
    let a = &r.apps[0];
    // Both the exfiltration limit and the scorer see it.
    assert!(a.quarantined && a.contained_at_ms.unwrap() >= t && a.warned > 0, "{}: {:?}", name, a);
    // Without the read of another app's data the same upload is the stream it always was.
    let clean: Vec<&String> = run.iter().filter(|l| !l.contains("/data/notes/")).collect();
    let r = replay(clean.iter().map(|s| s.as_str()), Mode::Enforce, Origin::Added);
    assert!(!r.apps[0].contained(), "{:?}", r.apps[0]);
}
