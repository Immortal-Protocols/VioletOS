//! G2 of docs/open-runtime-provable.md for /dev/violet/sys commands, by
//! enumeration over the shipped rules (runtime/open/sysui.rs `may`,
//! runtime/open/policy.rs `sys_cap_of`, which on a host asks the shipped
//! Sentinel engine). Kani is weak on string matching, so what it cannot
//! take in its time is listed out here: every verb in the tables, every
//! kind of caller, representative words after the verb, and lines made of
//! arbitrary bytes.
//!
//! What a test here cannot reach: device.rs, trusted_ui.rs, manifest.rs and
//! power.rs do not build on a host without the whole runtime. Where a test
//! needs something they decide, it says which lines it mirrors.
//!
//! Run:
//! cargo test --manifest-path tests/formal/Cargo.toml --test open_commands

use std::collections::{BTreeMap, BTreeSet};
use violetos_formal::rules_commands::policy::{self, Cap};
use violetos_formal::rules_commands::sysui::{self, direct_usb_blocked, may, Caller, Command, NO_WORD, UNLISTED};

/// The shipped rules as text. Every word in a string between the tables and
/// the end of `may` is tried as a verb and as the word after one, so a
/// command added to a table and not to the lists below fails a test.
const SOURCE: &str = include_str!("../../../runtime/open/sysui.rs");

/// Every command `may` lists, by reading: ANYONE, RULES and the arms of `may`.
/// `listed_is_exactly_what_the_tables_say` holds this list to the code.
const LISTED: &[&str] = &[
    // ANYONE
    "api", "consent", "device", "get", "get-prefix", "haptic", "log", "memory", "multitouch", "notify", "python-fault", "running", "status",
    "time", "wakelock", "app-api",
    // RULES
    "power", "installed", "meter", "loop", "audio", "audio-route", "storage", "store-status", "store-target", "store-fit", "store-artifacts",
    "store-verdicts", "screen-access", "diary", "vpn", "frames", "wakelocks", "voice", "bluetooth", "relay", "cellular", "wifi",
    "auto-internet", "consents", "consent-set", "shield", "shield-agent", "shield-local", "shield-mode", "shield-release", "update",
    "overlay", "install", "uninstall", "bundle-digest", "support-package", "ui-tree", "twin-state", "twin-apps", "twin-prefs",
    "brightness", "night", "warm", "bench", "bt", "open", "launch", "open-here", "picture", "home", "apps", "install-app", "volume",
    "sound", "lock", "mic", "notifications", "screenshot", "front", "gesture",
    // arms of `may` alone
    "set", "location", "radios", "top", "incident", "agent-unpair", "screen-share", "usb", "passcode", "shield-link",
];

/// The answers `may` gives when it refuses.
const REFUSALS: &[&str] = &["error not allowed\n", "error locked\n", "error busy\n"];

// `Caller::own` bits (sysui.rs; the private ones by their values there).
const ANY: u16 = 1;
const MYVIOLET: u16 = 64;
const MISSIONS: u16 = 128;
const PIXELS: u16 = 256;
const MAPS: u16 = 512;

/// Words in the string literals of sysui.rs from `const ANYONE` to the end
/// of `may`: table rows, setting keys and the words in match arms.
fn scraped() -> BTreeSet<String> {
    let from = SOURCE.find("const ANYONE").expect("sysui.rs: ANYONE");
    let to = SOURCE.find("// ---- theme").expect("sysui.rs: end of may");
    let mut out = BTreeSet::new();
    let mut inside = false;
    let mut word = String::new();
    let mut chars = SOURCE[from..to].chars().peekable();
    while let Some(c) = chars.next() {
        if !inside {
            inside = c == '"';
            continue;
        }
        match c {
            '\\' => {
                // An escape (\n, or a line continued): it ends a word.
                chars.next();
                if !word.is_empty() {
                    out.insert(core::mem::take(&mut word));
                }
            }
            '"' => {
                inside = false;
                if !word.is_empty() {
                    out.insert(core::mem::take(&mut word));
                }
            }
            c if c.is_whitespace() => {
                if !word.is_empty() {
                    out.insert(core::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    out
}

/// Words tried after a verb: everything scraped, and keys and words of our
/// own that fall between the rules (a key under each guarded prefix, one
/// under none, the words device.rs reads after `install-app`, `wifi`,
/// `twin-apps`, `meter`, `update` and `power`).
fn args() -> Vec<Option<String>> {
    let mut out: BTreeSet<String> = scraped();
    for extra in [
        "x", "0", "/apps/x", "/apps/home", "fp.x", "ui.x", "agent.x", "x.y", "fp.mine.x", "fp.names.x", "fp.iconX", "fp.nightX", "fp.night",
        "fp.missionsGithubX", ".remove", ".undo", ".clear", "undo", "read", "join", "leave", "resume", "forget", "status", "allow",
        "revoke", "hand", "manifest", "ask", "keep", "back", "on", "off", "reboot", "sheet", "set", "phone", "once", "app", "OFF", "off2",
        "é", "\u{1F600}",
    ] {
        out.insert(String::from(extra));
    }
    core::iter::once(None).chain(out.into_iter().map(Some)).collect()
}

fn line_of(verb: &str, arg: Option<&str>, third: Option<&str>) -> String {
    let mut s = String::from(verb);
    for w in [arg, third].into_iter().flatten() {
        s.push(' ');
        s.push_str(w);
    }
    s
}

/// `may` on a line as an app writes it: parsed by the shipped `parse`.
fn permit(line: &str, c: &Caller) -> Result<(), &'static str> {
    let cmd = Command::parse(line).expect("a line with a word");
    may(&cmd, c).map(|_| ())
}

/// A caller with each flag from a bit of `bits`: every combination, also
/// those trusted_ui.rs never builds.
fn any_caller(bits: u16, own: u16) -> Caller {
    let b = |k: u16| bits >> k & 1 != 0;
    Caller { front: b(0), system: b(1), opener: b(2), settings: b(3), home: b(4), store: b(5), edge: b(6), usb: b(7), locked: b(8), covered: b(9), own }
}
const FLAG_SETS: u16 = 1 << 10;
const OWNS: &[u16] = &[0, 1, 3, 5, 9, 17, 33, 65, 129, 257, 513, 0xffff];

/// A caller as trusted_ui.rs `caller` builds one (lines 1448 to 1473 there,
/// mirrored: that file does not build on a host). `own` is 0 for an app that
/// is not the image's, or sysui::own(NAME) for the image's /apps/NAME; the
/// other identity flags follow from it.
fn real_caller(own: u16, front: bool, usb: bool, locked: bool, covered: bool) -> Caller {
    let is = |app: u16| own & app != 0;
    let (home, settings, agent, edge) = (is(sysui::HOME_), is(sysui::SETTINGS), is(sysui::AGENT), is(sysui::EDGE));
    Caller {
        front: front && !covered,
        system: home || settings || agent || edge,
        opener: home || agent || edge,
        settings,
        home,
        store: is(sysui::STORE),
        edge,
        usb,
        own,
        locked,
        covered,
    }
}

/// An app somebody installed (Agent-built apps included), writing its own
/// line: no identity, and not the cable (trusted_ui.rs `set_usb` is on only
/// while the runtime runs the cable's own command, mod.rs). All 8 of front,
/// locked and covered, also front under a cover, which the phone never has.
fn installed_callers() -> Vec<(String, Caller)> {
    let mut out = Vec::new();
    for bits in 0..8u16 {
        let (front, locked, covered) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        let name = format!("{}{}{}", if front { "front" } else { "behind" }, if locked { " locked" } else { "" }, if covered { " covered" } else { "" });
        out.push((name, Caller { front, locked, covered, ..Caller::default() }));
    }
    out
}

/// A plain app of the boot image (the Calculator, say), writing its own
/// line: `own` is 1, so none of Home, Settings, the Agent, the top edge or
/// the App Store. It is public too: it holds no `system`. As trusted_ui.rs
/// builds it, so never in front under a cover.
fn plain_image_callers() -> Vec<(String, Caller)> {
    installed_callers().into_iter().map(|(name, c)| (name, real_caller(ANY, c.front, false, c.locked, c.covered))).collect()
}

/// When a public app is permitted, in words, from which of the 8 callers were.
fn when(mask: u8) -> String {
    // bit k: caller k of `installed_callers` (1 front, 2 locked, 4 covered).
    let all = |f: &dyn Fn(u8) -> bool| (0..8u8).fold(0u8, |m, k| m | (f(k) as u8) << k);
    let named: [(&str, u8); 7] = [
        ("always", 0xff),
        ("unlocked", all(&|k| k & 2 == 0)),
        ("front", all(&|k| k & 1 != 0)),
        ("front, unlocked", all(&|k| k & 1 != 0 && k & 2 == 0)),
        ("front, uncovered", all(&|k| k & 1 != 0 && k & 4 == 0)),
        ("front, unlocked, uncovered", all(&|k| k & 3 == 1 && k & 4 == 0)),
        ("never", 0),
    ];
    named.iter().find(|(_, m)| *m == mask).map_or(format!("mask {mask:#04x}"), |(n, _)| String::from(*n))
}

/// What `may` alone permits the given kind of caller, as lines "VERB ARG:
/// WHEN". ARG is "-" for no word after the verb, "*" for any word that has
/// no rule of its own, or the word that has one.
fn permitted(make: &dyn Fn(bool, bool, bool) -> Caller) -> Vec<String> {
    let args = args();
    let mut out = Vec::new();
    for verb in LISTED {
        let mask = |arg: Option<&str>| -> u8 {
            (0..8u8).fold(0u8, |m, k| {
                let c = make(k & 1 != 0, k & 2 != 0, k & 4 != 0);
                // The third word never changes `may`: checked here for each.
                let got = permit(&line_of(verb, arg, None), &c).is_ok();
                if arg.is_some() {
                    assert_eq!(got, permit(&line_of(verb, arg, Some("x")), &c).is_ok(), "{verb} {arg:?}: a third word changed the answer");
                }
                m | (got as u8) << k
            })
        };
        let bare = mask(None);
        let generic = mask(Some("x"));
        if bare != 0 {
            out.push(format!("{verb} -: {}", when(bare)));
        }
        if generic != 0 {
            out.push(format!("{verb} *: {}", when(generic)));
        }
        for arg in args.iter().flatten() {
            let m = mask(Some(arg));
            if m != generic {
                out.push(format!("{verb} {arg}: {}", when(m)));
            }
        }
    }
    out
}

// ---- parse ----

/// `parse` is `split_whitespace`: None exactly for a line with no word, and
/// otherwise the first three words and the line as it came. Every line of up
/// to 6 letters from an alphabet of two letters and five kinds of blank
/// (space, tab, newline, carriage return, no-break space): 137256 lines.
#[test]
fn parse_is_the_first_three_words_and_none_only_without_a_word() {
    let alphabet = ['a', 'b', ' ', '\t', '\n', '\r', '\u{a0}'];
    let mut count = 0u32;
    for len in 0..=6usize {
        let mut at = vec![0usize; len];
        loop {
            let line: String = at.iter().map(|&k| alphabet[k]).collect();
            let mut words = line.split_whitespace();
            match Command::parse(&line) {
                None => assert!(words.next().is_none(), "{line:?}: a word, and no command"),
                Some(cmd) => {
                    assert_eq!(Some(cmd.verb), words.next(), "{line:?}");
                    assert_eq!(cmd.arg, words.next(), "{line:?}");
                    assert_eq!(cmd.third, words.next(), "{line:?}");
                    assert_eq!(cmd.line, line);
                    assert!(cmd.words().eq(line.split_whitespace().skip(1)), "{line:?}");
                    assert!(!cmd.verb.is_empty() && !cmd.verb.contains(char::is_whitespace));
                }
            }
            count += 1;
            let Some(k) = at.iter().position(|&k| k + 1 < alphabet.len()) else { break };
            at[k] += 1;
            at[..k].fill(0);
        }
    }
    assert_eq!(count, (0..=6u32).map(|n| 7u32.pow(n)).sum::<u32>());
    assert_eq!(NO_WORD, "error unknown command\n");
}

// ---- may never panics, and answers one of four things ----

/// A small generator of our own, so the lines are the same on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn answer_is_known(line: &str, c: &Caller) {
    let Some(cmd) = Command::parse(line) else {
        assert!(line.split_whitespace().next().is_none());
        return;
    };
    let _ = direct_usb_blocked(&cmd, c.usb);
    if let Err(why) = may(&cmd, c) {
        assert!(REFUSALS.contains(&why), "{line:?}: answered {why:?}");
    }
}

/// `may` returns for every line: a permit or one of three refusals. Lines:
/// every 1 and 2 byte string that is text (16512 + 1920 of them), and
/// 300000 made of up to 5 pieces, each a word from the rules, random bytes
/// read as text, or a letter of more than one byte, between blanks of every
/// kind. Callers: 16 for the short lines, a random one of all 12288 for each
/// of the others.
#[test]
fn may_answers_every_line_without_a_panic() {
    assert_eq!(UNLISTED, "error not allowed\n");
    let callers: Vec<Caller> = (0..16u16).map(|k| any_caller(k.wrapping_mul(0x0131) & (FLAG_SETS - 1), OWNS[k as usize % OWNS.len()])).collect();
    let mut short = 0u32;
    for a in 0..=0xffu8 {
        for b in 0..=0x100u16 {
            let bytes: Vec<u8> = if b == 0x100 { vec![a] } else { vec![a, b as u8] };
            let Ok(line) = core::str::from_utf8(&bytes) else { continue };
            short += 1;
            for c in &callers {
                answer_is_known(line, c);
            }
        }
    }
    assert_eq!(short, 128 + 128 * 128 + 1920);

    let words: Vec<String> = scraped().into_iter().chain(LISTED.iter().map(|v| String::from(*v))).collect();
    let blanks = [" ", "\t", "\n", "\r\n", "  ", "\u{a0}", "\u{3000}", "", "\0", "\u{85}"];
    let odd = ["é", "\u{1F600}", "\u{0301}", "ß", "\u{feff}", "A", "-", ".", "*", "|", "\u{7f}"];
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..300_000 {
        let mut line = String::new();
        for _ in 0..rng.below(6) {
            line.push_str(blanks[rng.below(blanks.len())]);
            match rng.below(8) {
                0 => {
                    let raw: Vec<u8> = (0..rng.below(9)).map(|_| rng.next() as u8).collect();
                    line.push_str(&String::from_utf8_lossy(&raw));
                }
                1 => line.push_str(odd[rng.below(odd.len())]),
                2 => {
                    // A word of the rules with one letter changed, cut or added.
                    let w = &words[rng.below(words.len())];
                    let cut = w.char_indices().nth(rng.below(w.chars().count())).map_or(0, |(k, _)| k);
                    line.push_str(&w[..cut]);
                    line.push_str(odd[rng.below(odd.len())]);
                    line.push_str(&w[cut..]);
                }
                _ => line.push_str(&words[rng.below(words.len())]),
            }
        }
        line.push_str(blanks[rng.below(blanks.len())]);
        let c = any_caller(rng.below(FLAG_SETS as usize) as u16, OWNS[rng.below(OWNS.len())]);
        answer_is_known(&line, &c);
    }
    // Long words: nothing in `may` cuts or indexes a word.
    let long = "open".repeat(5000);
    for c in &callers {
        answer_is_known(&long, c);
        answer_is_known(&format!("set {long} {long}"), c);
        answer_is_known(&format!("{long}\u{a0}{long}"), c);
    }
}

// ---- an unlisted verb ----

/// LISTED is exactly what the tables say, both ways. Every word scraped from
/// the rules, tried as a verb: if it is not in LISTED, every one of the
/// 12288 callers is refused with UNLISTED, with no word after it and with
/// one. If it is in LISTED, some caller is permitted. And every listed verb
/// is a word of the rules.
#[test]
fn listed_is_exactly_what_the_tables_say() {
    let scraped = scraped();
    assert!(scraped.len() > 150, "the scan of sysui.rs found only {} words", scraped.len());
    for verb in LISTED {
        assert!(scraped.contains(*verb), "{verb} is in LISTED and not a word of sysui.rs");
        let some = (0..FLAG_SETS).any(|bits| OWNS.iter().any(|&own| [None, Some("x")].iter().any(|a| permit(&line_of(verb, *a, None), &any_caller(bits, own)).is_ok())));
        assert!(some, "{verb} is in LISTED and nobody may give it");
    }
    assert_eq!(LISTED.iter().collect::<BTreeSet<_>>().len(), LISTED.len(), "a verb is in LISTED twice");
    for verb in scraped.iter().filter(|w| !LISTED.contains(&w.as_str())) {
        for bits in 0..FLAG_SETS {
            for &own in OWNS {
                let c = any_caller(bits, own);
                for arg in [None, Some("x")] {
                    assert_eq!(permit(&line_of(verb, arg, None), &c), Err(UNLISTED), "{verb} {arg:?} is in no list, {bits:#x} own {own:#x}");
                }
            }
        }
    }
}

/// An unlisted verb is refused for every caller. Verbs: each listed verb
/// with a letter added in front or behind, cut by one, in capitals, with a
/// dot, a colon or a NUL behind, and words of no table at all. Words after
/// the verb: none, and every word of the rules (so no arm of `may` catches
/// an unlisted verb by its second word). Callers: all 1024 sets of flags with
/// `own` 0 and with every bit, for no word after the verb; the caller with
/// every power and the one with none, for each word after it.
#[test]
fn unlisted_verb_is_refused_for_every_caller() {
    let mut verbs: BTreeSet<String> = BTreeSet::new();
    for v in LISTED {
        verbs.insert(format!("{v}x"));
        verbs.insert(format!("x{v}"));
        verbs.insert(format!("{v}s"));
        verbs.insert(v.to_uppercase());
        verbs.insert(format!("{v}."));
        verbs.insert(format!("{v}:"));
        verbs.insert(format!("{v}\0"));
        verbs.insert(format!("-{v}"));
        verbs.insert(v.replace('-', "_"));
        verbs.insert(String::from(&v[..v.len() - 1]));
        verbs.insert(String::from(&v[1..]));
    }
    for v in ["confine", "sudo", "root", "system", "agent", "settings", "*", "fp.*", "é", "\u{1F600}", "0", "relay2", "exec", "fork", "debug", "shell", "reboot", "off"] {
        verbs.insert(String::from(v));
    }
    verbs.retain(|v| !v.is_empty() && !LISTED.contains(&v.as_str()) && !v.contains(char::is_whitespace));
    assert!(verbs.len() > 800);
    let args = args();
    let powers = [any_caller(0x0ff, 0xffff), any_caller(0x07f, 0xffff), any_caller(0, 0), any_caller(1, 0), any_caller(0x80, 0)];
    for verb in &verbs {
        for bits in 0..FLAG_SETS {
            for own in [0, 0xffff] {
                assert_eq!(permit(verb, &any_caller(bits, own)), Err(UNLISTED), "{verb:?} {bits:#x}");
            }
        }
        for arg in &args {
            for c in &powers {
                assert_eq!(permit(&line_of(verb, arg.as_deref(), None), c), Err(UNLISTED), "{verb:?} {arg:?}");
            }
        }
    }
}

// ---- G2: a public app ----

/// The commands the Sentinel says need the `system` capability (policy.rs
/// `sys_cap_of`, which asks the shipped decide.rs `sys_cap`): a public app
/// never holds it. Cached, a question costs a seal.
fn needs_system(cache: &mut BTreeMap<(String, Option<String>), bool>, verb: &str, arg: Option<&str>) -> bool {
    *cache.entry((String::from(verb), arg.map(String::from))).or_insert_with(|| policy::sys_cap_of(verb, arg) == Some(Cap::System))
}

/// Every (verb, word after it) that `may` permits one of `callers` and
/// that the Sentinel keeps for `system`.
fn system_commands_may_permits(callers: &[(String, Caller)]) -> BTreeSet<String> {
    let mut cache = BTreeMap::new();
    let mut out = BTreeSet::new();
    let args = args();
    for verb in LISTED {
        let mut mask = |arg: Option<&str>| -> u8 {
            let line = line_of(verb, arg, None);
            callers.iter().enumerate().fold(0u8, |m, (k, (_, c))| m | ((permit(&line, c).is_ok() && needs_system(&mut cache, verb, arg)) as u8) << k)
        };
        let (bare, generic) = (mask(None), mask(Some("x")));
        if bare != 0 {
            out.insert(format!("{verb} -: {}", when(bare)));
        }
        if generic != 0 {
            out.insert(format!("{verb} *: {}", when(generic)));
        }
        // A word with a rule of its own, where it is treated otherwise.
        for arg in args.iter().flatten() {
            let m = mask(Some(arg));
            if m != generic && m != 0 {
                out.insert(format!("{verb} {arg}: {}", when(m)));
            }
        }
    }
    out
}

/// G2 as it should hold over `may` alone: an installed app gets a Permit
/// for no command the Sentinel keeps for `system`, whatever it writes.
// KNOWN FAILURE: GLUE: may() permits an installed app in front `open PATH` and `launch PATH`, and any installed app `shield-link`; only manifest.rs sys_refused (the Sentinel) refuses them.
#[test]
#[should_panic(expected = "may() alone permits an installed app")]
fn public_app_gets_no_permit_for_a_system_command() {
    let found = system_commands_may_permits(&installed_callers());
    assert!(found.is_empty(), "may() alone permits an installed app {} commands the Sentinel keeps for `system`: {found:#?}", found.len());
}

/// The same, as it stands today: exactly which `system` commands `may`
/// alone would let an installed app give. Anything new here is a new hole
/// in `may`; anything gone is a fix (then drop the KNOWN FAILURE above).
#[test]
fn public_app_system_commands_may_alone_permits_are_exactly_these() {
    let found: Vec<String> = system_commands_may_permits(&installed_callers()).into_iter().collect();
    let expected = [
        "launch *: front, unlocked, uncovered",
        "launch -: front, unlocked, uncovered",
        "open *: front, unlocked, uncovered",
        "open -: front, unlocked, uncovered",
        "shield-link -: always",
    ];
    assert_eq!(found, expected, "found: {found:#?}");
}

/// Commands whose arm asks who the caller is after `may` has permitted it
/// (findings.md, step 5: "per-arm conditions"). Mirrored from the shipped
/// arms by reading, since they do not build on a host:
/// (verb, words after it or [] for any, who the arm lets through).
const ARM_ASKS_WHO: &[(&str, &[&str], &str)] = &[
    ("power", &["off", "reboot"], "Home, Settings or the top edge (power.rs power_command)"),
    ("install-app", &[".remove", ".undo", ".clear"], "My Violet or a trusted installer (device.rs sys_remove_app)"),
    ("front", &[], "the image's Agent (device.rs is_image_installer)"),
    ("ui-tree", &[], "the image's Agent"),
    ("screenshot", &[], "the image's Agent"),
    ("gesture", &[], "the image's Agent"),
    ("bundle-digest", &[], "the image's Agent"),
    ("support-package", &[], "the image's Agent"),
    ("twin-state", &[], "the image's Agent"),
    ("twin-apps", &[], "the image's Agent"),
    ("twin-prefs", &[], "the image's Agent"),
    ("app-api", &["discover", "call", "result", "cancel", "disconnect"], "the image's Agent (device.rs app_api_command)"),
    ("overlay", &[], "a trusted installer (device.rs is_trusted_installer)"),
    ("store-target", &[], "a trusted installer"),
    ("store-fit", &[], "the image's App Store (device.rs image_store)"),
    ("store-status", &[], "the image's App Store"),
    ("store-artifacts", &[], "the image's App Store"),
    ("store-verdicts", &[], "the image's App Store"),
    ("vpn", &[], "Settings or the VPN service (device.rs)"),
    ("storage", &[], "holds system or phone-data (device.rs)"),
];

fn arm_commands_may_permits(callers: &[(String, Caller)]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (verb, words, _) in ARM_ASKS_WHO {
        let tried: Vec<Option<&str>> = if words.is_empty() { vec![None, Some("x")] } else { words.iter().map(|w| Some(*w)).collect() };
        for arg in tried {
            let mask = callers.iter().enumerate().fold(0u8, |m, (k, (_, c))| m | (permit(&line_of(verb, arg, None), c).is_ok() as u8) << k);
            if mask != 0 {
                out.insert(format!("{verb} {}: {}", arg.map_or("-", |a| if a == "x" { "*" } else { a }), when(mask)));
            }
        }
    }
    out
}

/// G2 over `may` alone for the commands only one of the phone's own apps
/// may give: an installed app gets a Permit for none of them.
// KNOWN FAILURE: GLUE: may() permits an installed app in front `power off` (unlocked), and any installed app `install-app .undo` (unlocked) and in front `.remove`/`.clear`; only the arms in power.rs and device.rs refuse them.
#[test]
#[should_panic(expected = "may() alone permits an installed app")]
fn public_app_gets_no_permit_for_a_command_its_arm_keeps_for_the_phone() {
    let found = arm_commands_may_permits(&installed_callers());
    assert!(found.is_empty(), "may() alone permits an installed app {} commands whose arm asks who it is: {found:#?}", found.len());
}

/// The same, as it stands: exactly those.
#[test]
fn public_app_arm_commands_may_alone_permits_are_exactly_these() {
    let found: Vec<String> = arm_commands_may_permits(&installed_callers()).into_iter().collect();
    let expected = [
        "install-app .clear: front, unlocked, uncovered",
        "install-app .remove: front, unlocked, uncovered",
        "install-app .undo: unlocked",
        "power off: front, unlocked",
    ];
    assert_eq!(found, expected, "found: {found:#?}");
}

/// G2 over `may` alone for a plain app of the boot image: no command the
/// Sentinel keeps for `system`, and none whose arm asks who it is.
// KNOWN FAILURE: GLUE: beside what an installed app gets, may() permits any plain image app `power reboot`, `vpn`, `storage` and the five `store-*` commands by the IMAGE row, in front or not, locked or not; only the Sentinel and the arms in power.rs and device.rs refuse them.
#[test]
#[should_panic(expected = "may() alone permits a plain image app")]
fn public_image_app_gets_no_permit_for_a_system_or_arm_command() {
    let callers = plain_image_callers();
    let (system, arm) = (system_commands_may_permits(&callers), arm_commands_may_permits(&callers));
    assert!(system.is_empty() && arm.is_empty(), "may() alone permits a plain image app: for `system` {system:#?}, by its arm {arm:#?}");
}

/// The same, as it stands: exactly those.
#[test]
fn public_image_app_system_and_arm_commands_may_alone_permits_are_exactly_these() {
    let callers = plain_image_callers();
    let system: Vec<String> = system_commands_may_permits(&callers).into_iter().collect();
    let arm: Vec<String> = arm_commands_may_permits(&callers).into_iter().collect();
    let expected_system = [
        "launch *: front, unlocked, uncovered",
        "launch -: front, unlocked, uncovered",
        "open *: front, unlocked, uncovered",
        "open -: front, unlocked, uncovered",
        "shield-link -: always",
        "vpn *: always",
        "vpn -: always",
    ];
    let expected_arm = [
        "install-app .clear: front, unlocked, uncovered",
        "install-app .remove: front, unlocked, uncovered",
        "install-app .undo: unlocked",
        "power off: front, unlocked, uncovered",
        "power reboot: always",
        "storage *: always",
        "storage -: always",
        "store-artifacts *: always",
        "store-artifacts -: always",
        "store-fit *: always",
        "store-fit -: always",
        "store-status *: always",
        "store-status -: always",
        "store-target *: always",
        "store-target -: always",
        "store-verdicts *: always",
        "store-verdicts -: always",
        "vpn *: always",
        "vpn -: always",
    ];
    assert_eq!(system, expected_system, "found: {system:#?}");
    assert_eq!(arm, expected_arm, "found: {arm:#?}");
}

/// Everything `may` alone permits an installed app, whatever line it
/// writes: the whole list, pinned. Any command not here is refused it by
/// `may` for all 8 of front, locked and covered and every word after the
/// verb that the rules know. A change to the rules that gives a public app
/// one more command fails here.
#[test]
fn public_app_permits_are_exactly_this_list() {
    let found = permitted(&|front, locked, covered| Caller { front, locked, covered, ..Caller::default() });
    let expected = INSTALLED;
    let text = found.join("\n") + "\n";
    assert_eq!(text, expected, "what may() permits an installed app changed. Now:\n{text}");
}

/// The same for an app of the boot image that is none of Home, Settings,
/// the Agent, the top edge, the App Store or the four with keys of their
/// own (`own` is 1: the Calculator, say).
#[test]
fn image_app_without_a_name_permits_are_exactly_this_list() {
    let found = permitted(&|front, locked, covered| real_caller(ANY, front, false, locked, covered));
    let expected = IMAGE_PLAIN;
    let text = found.join("\n") + "\n";
    assert_eq!(text, expected, "what may() permits a plain image app changed. Now:\n{text}");
}

/// No identity flag in `Caller` is needed for a public app's refusals: an
/// installed app is refused every command of the SYSTEM, USB and IMAGE rows
/// and every guarded setting key, for every word after it. (The pinned list
/// above says the same by its absence of them; this names the rows.)
#[test]
fn public_app_is_refused_the_system_cable_and_image_rows() {
    let rows = "power installed meter loop audio storage store-status store-target store-fit store-artifacts store-verdicts screen-access \
        diary vpn frames wakelocks voice bluetooth relay cellular auto-internet consents consent-set shield shield-agent shield-local \
        shield-mode shield-release update overlay install uninstall bundle-digest support-package ui-tree twin-state twin-apps twin-prefs \
        brightness night warm bench bt notifications screenshot front gesture radios incident agent-unpair";
    let args = args();
    for verb in rows.split_whitespace() {
        for arg in &args {
            let arg = arg.as_deref();
            // `power off` and `power sheet` are the app in front's (see the KNOWN FAILURE for `off`).
            if verb == "power" && matches!(arg, Some("off" | "sheet")) {
                continue;
            }
            for (name, c) in installed_callers() {
                assert!(permit(&line_of(verb, arg, None), &c).is_err(), "{verb} {arg:?} permitted to an installed app, {name}");
            }
        }
    }
    for key in ["relay", "stun", "agent.prefs", "agent.offer", "agent.cmd", "agent.hold", "agent.custom_os", "agent.voice", "agent.x", "fp.lang", "fp.rev",
        "ui.settings", "ui.agent", "ui.store", "ui.update", "ui.whatsnew", "ui.x", "fp.agentAutoApps", "fp.names.x", "fp.phoneName", "fp.openSource",
        "fp.mine.x", "fp.mineHome", "fp.missionsGithubX", "fp.iconX", "fp.mapStyle", "fp.x", "fp.nightLight", "fp.nightWarm", "fp.nightX", "fp.unlock"] {
        for (name, c) in installed_callers() {
            assert!(permit(&format!("set {key} 1"), &c).is_err(), "set {key} permitted to an installed app, {name}");
        }
    }
}

// ---- locked, covered ----

/// Nothing is permitted because the phone is locked or covered: for every
/// caller the phone can build (12 kinds of app, front or not, cable or
/// not), every listed verb and every word after it, a permit on a locked
/// phone is a permit on an unlocked one, and the same for a cover.
#[test]
fn locking_or_covering_permits_nothing_more() {
    let args = args();
    for verb in LISTED {
        for arg in &args {
            let line = line_of(verb, arg.as_deref(), None);
            for &own in OWNS.iter().filter(|o| **o != 0xffff) {
                for bits in 0..4u8 {
                    let (front, usb) = (bits & 1 != 0, bits & 2 != 0);
                    let at = |locked, covered| permit(&line, &Caller { front, ..real_caller(own, front, usb, locked, covered) }).is_ok();
                    let open = at(false, false);
                    for (locked, covered) in [(true, false), (false, true), (true, true)] {
                        assert!(!at(locked, covered) || open, "{line:?} own {own:#x}: permitted locked={locked} covered={covered}, refused otherwise");
                    }
                }
            }
        }
    }
}

// ---- exec and fork ----

/// What these modules can say of exec and fork.
///
/// fork: the child is the same app (same path, same `new_hash`), so
/// trusted_ui.rs builds it the same `Caller`. `may` reads nothing but its
/// two arguments, so the answer is the same: asked twice with other
/// questions between, it answers alike.
///
/// exec of another app's program (manifest.rs `exec_identity`): the new
/// program is `new_hash`, so its `own` is 0 and every identity flag is off.
/// Dropping to that never gains a permit: for each kind of image app, in
/// front or not, cable or not, locked or not, covered or not, whatever the
/// app with no identity is permitted, the app it was is permitted too.
///
/// Not expressible here: that exec and fork do build the `Caller` that way.
/// That is trusted_ui.rs `caller` and manifest.rs `exec_identity`, which do
/// not build on a host.
#[test]
fn exec_and_fork_do_not_widen_what_may_permits() {
    let args = args();
    for verb in LISTED {
        for arg in &args {
            let line = line_of(verb, arg.as_deref(), None);
            for &own in OWNS.iter().filter(|o| **o != 0 && **o != 0xffff) {
                for bits in 0..8u8 {
                    // The app's own line, so not the cable: `usb` is on only while the runtime runs the cable's own command.
                    let (front, usb, locked, covered) = (bits & 1 != 0, false, bits & 2 != 0, bits & 4 != 0);
                    let was = real_caller(own, front, usb, locked, covered);
                    let now = real_caller(0, front, usb, locked, covered);
                    let before = permit(&line, &was);
                    let after = permit(&line, &now);
                    assert!(after.is_err() || before.is_ok(), "{line:?}: refused to own {own:#x} and permitted once it execs another's program (front={front} usb={usb} locked={locked} covered={covered})");
                    // fork: the same question, the same answer.
                    assert_eq!(permit(&line, &was), before);
                }
            }
        }
    }
}

// ---- twin-apps read ----

/// findings.md, step 5: device.rs `system_bytes` answers `twin-apps read`
/// without asking `ui_may`, after sys_refused and is_image_installer alone.
/// Whoever passes is_image_installer is the image's /apps/agent, whose
/// `Caller` has `system` (trusted_ui.rs `caller`, mirrored in
/// `real_caller`). For that caller `ui_may` would say yes: `may` permits
/// `twin-apps read` in front or not, locked or not, covered or not, from the
/// cable or not, and the direct USB check does not block it. So the skipped
/// question would not have refused anybody the arm lets through.
#[test]
fn twin_apps_read_skips_a_question_that_would_say_yes() {
    let agent = sysui::own("agent");
    assert_eq!(agent, ANY | sysui::AGENT);
    for bits in 0..16u8 {
        let c = real_caller(agent, bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
        assert!(c.system);
        for line in ["twin-apps read x 0 1", "twin-apps read", "twin-apps  read\tx 0 4096"] {
            let cmd = Command::parse(line).unwrap();
            assert!(may(&cmd, &c).is_ok(), "{line:?} refused to the Agent, {bits:#x}");
            assert!(!direct_usb_blocked(&cmd, true) && !direct_usb_blocked(&cmd, false));
        }
    }
    // And nobody without `system` or the cable has a permit for it.
    for bits in 0..FLAG_SETS {
        for &own in OWNS {
            let c = any_caller(bits, own);
            let ok = permit("twin-apps read x 0 1", &c).is_ok();
            assert_eq!(ok, c.system, "twin-apps read: {bits:#x}");
        }
    }
}

// ---- the Sentinel's half (policy.rs sys_cap_of) ----

/// `sys_cap_of` fails closed and does not panic: a verb in no table needs
/// `system`, also when it is long, cut in the middle of a letter (the 64
/// byte clip). And cutting cannot turn a refused verb into a free
/// one: a free verb with anything added needs `system`.
#[test]
fn sys_cap_of_needs_system_for_what_it_does_not_know() {
    for verb in ["x", "sudo", "OPEN", "getx", "xget", "get\0", "é", "\u{1F600}"] {
        assert_eq!(policy::sys_cap_of(verb, None), Some(Cap::System), "{verb:?}");
        assert_eq!(policy::sys_cap_of(verb, Some("x")), Some(Cap::System), "{verb:?}");
    }
    for n in [63usize, 64, 65, 66, 200, 5000] {
        let long = "a".repeat(n);
        assert_eq!(policy::sys_cap_of(&long, None), Some(Cap::System));
        assert_eq!(policy::sys_cap_of(&long, Some(&long)), Some(Cap::System));
        // A two byte letter across the 64th byte.
        let cut = "a".repeat(63) + "é" + &long;
        assert_eq!(policy::sys_cap_of(&cut, Some(&cut)), Some(Cap::System));
        // A known verb's answer does not change with a long word after it.
        assert_eq!(policy::sys_cap_of("get", Some(&cut)), None);
        assert_eq!(policy::sys_cap_of("open", Some(&cut)), Some(Cap::System));
        // A free verb with more behind it is another verb.
        assert_eq!(policy::sys_cap_of(&(String::from("get") + &long), None), Some(Cap::System));
    }
    // Too long to send at all: refused without a question.
    let huge = "a".repeat(1 << 20);
    assert_eq!(policy::sys_cap_of(&huge, Some(&huge)), Some(Cap::System));
}

/// The two halves agree on what is nobody's: a verb `may` lists in no table
/// needs `system` at the Sentinel too, so it is refused twice. Every word
/// scraped from the rules and not in LISTED.
#[test]
fn unlisted_verb_needs_system_at_the_sentinel_too() {
    for verb in scraped().iter().filter(|w| !LISTED.contains(&w.as_str())) {
        assert_eq!(policy::sys_cap_of(verb, None), Some(Cap::System), "{verb:?}");
    }
}

/// The same for a verb of no letters. `parse` never gives one (a verb is a
/// word), so no line an app writes gets here: a fault in the function alone.
// KNOWN FAILURE: LATENT: sys_cap_of("", None) is None (no capability needed), because decide.rs sys_cap answers None for a line with no word; unreachable through Command::parse.
#[test]
#[should_panic(expected = "an empty verb")]
fn sys_cap_of_needs_system_for_an_empty_verb() {
    assert_eq!(policy::sys_cap_of("", None), Some(Cap::System), "an empty verb");
}

/// What `may` alone permits an installed app: "VERB ARG: WHEN", ARG "-" for no word after the verb, "*" for any
/// word with no rule of its own. A word listed with `never` is one the rules single out and refuse.
const INSTALLED: &str = "\
api -: always\n\
api *: always\n\
consent -: always\n\
consent *: always\n\
device -: always\n\
device *: always\n\
get -: always\n\
get *: always\n\
get-prefix -: always\n\
get-prefix *: always\n\
haptic -: always\n\
haptic *: always\n\
log -: always\n\
log *: always\n\
memory -: always\n\
memory *: always\n\
multitouch -: always\n\
multitouch *: always\n\
notify -: always\n\
notify *: always\n\
python-fault -: always\n\
python-fault *: always\n\
running -: always\n\
running *: always\n\
status -: always\n\
status *: always\n\
time -: always\n\
time *: always\n\
wakelock -: always\n\
wakelock *: always\n\
app-api -: always\n\
app-api *: always\n\
app-api call: never\n\
app-api cancel: never\n\
app-api disconnect: never\n\
app-api discover: never\n\
app-api result: never\n\
power off: front, unlocked\n\
power sheet: front, unlocked\n\
wifi -: always\n\
wifi list: front, unlocked, uncovered\n\
wifi scan: front, unlocked, uncovered\n\
open -: front, unlocked, uncovered\n\
open *: front, unlocked, uncovered\n\
launch -: front, unlocked, uncovered\n\
launch *: front, unlocked, uncovered\n\
open-here -: front, unlocked, uncovered\n\
open-here *: front, unlocked, uncovered\n\
picture -: front, unlocked, uncovered\n\
picture *: front, unlocked, uncovered\n\
home -: front, unlocked, uncovered\n\
home *: front, unlocked, uncovered\n\
apps -: front, unlocked, uncovered\n\
apps *: front, unlocked, uncovered\n\
install-app -: front, unlocked, uncovered\n\
install-app *: front, unlocked, uncovered\n\
install-app .undo: unlocked\n\
volume -: front\n\
volume *: front\n\
sound -: front\n\
sound *: front\n\
lock -: front\n\
lock *: front\n\
mic -: front, unlocked\n\
mic *: front, unlocked\n\
set -: front\n\
set *: front\n\
set agent.*: never\n\
set agent.cmd: never\n\
set agent.custom_os: never\n\
set agent.hold: never\n\
set agent.offer: never\n\
set agent.prefs: never\n\
set agent.voice: never\n\
set agent.x: never\n\
set fp.*: never\n\
set fp.agentAutoApps: never\n\
set fp.closedSource: never\n\
set fp.icon*: never\n\
set fp.iconX: never\n\
set fp.lang: never\n\
set fp.mapStyle: never\n\
set fp.mine*: never\n\
set fp.mine.: never\n\
set fp.mine.x: never\n\
set fp.mineHome: never\n\
set fp.missionsGithub*: never\n\
set fp.missionsGithubX: never\n\
set fp.names.*: never\n\
set fp.names.x: never\n\
set fp.night: never\n\
set fp.nightLight: never\n\
set fp.nightWarm: never\n\
set fp.nightX: never\n\
set fp.openSource: never\n\
set fp.phoneName: never\n\
set fp.rev: never\n\
set fp.unlock: never\n\
set fp.x: never\n\
set relay: never\n\
set stun: never\n\
set ui.*: never\n\
set ui.agent: never\n\
set ui.settings: never\n\
set ui.store: never\n\
set ui.update: never\n\
set ui.whatsnew: never\n\
set ui.x: never\n\
location -: front, unlocked, uncovered\n\
location *: front, unlocked, uncovered\n\
top answers: always\n\
top copied: front, unlocked, uncovered\n\
top live: always\n\
top playing: always\n\
screen-share stop: front\n\
usb -: always\n\
passcode -: always\n\
shield-link -: always\n\
";

/// The same for a plain app of the boot image. Its `front` is never under a cover (trusted_ui.rs `caller`), so
/// `front` reads `front, uncovered` here.
const IMAGE_PLAIN: &str = "\
api -: always\n\
api *: always\n\
consent -: always\n\
consent *: always\n\
device -: always\n\
device *: always\n\
get -: always\n\
get *: always\n\
get-prefix -: always\n\
get-prefix *: always\n\
haptic -: always\n\
haptic *: always\n\
log -: always\n\
log *: always\n\
memory -: always\n\
memory *: always\n\
multitouch -: always\n\
multitouch *: always\n\
notify -: always\n\
notify *: always\n\
python-fault -: always\n\
python-fault *: always\n\
running -: always\n\
running *: always\n\
status -: always\n\
status *: always\n\
time -: always\n\
time *: always\n\
wakelock -: always\n\
wakelock *: always\n\
app-api -: always\n\
app-api *: always\n\
app-api call: never\n\
app-api cancel: never\n\
app-api disconnect: never\n\
app-api discover: never\n\
app-api result: never\n\
power -: always\n\
power *: always\n\
power dvfs: never\n\
power hw: never\n\
power off: front, unlocked, uncovered\n\
power sheet: front, unlocked, uncovered\n\
power spm: never\n\
power spm-firmware: never\n\
power spm-mcdi: never\n\
power spm-park: never\n\
power spm-start: never\n\
power suspend: never\n\
power watch: never\n\
installed -: always\n\
installed *: always\n\
meter -: always\n\
meter *: always\n\
loop -: always\n\
loop *: always\n\
audio -: always\n\
audio *: always\n\
storage -: always\n\
storage *: always\n\
store-status -: always\n\
store-status *: always\n\
store-target -: always\n\
store-target *: always\n\
store-fit -: always\n\
store-fit *: always\n\
store-artifacts -: always\n\
store-artifacts *: always\n\
store-verdicts -: always\n\
store-verdicts *: always\n\
screen-access -: always\n\
screen-access *: always\n\
screen-access off: never\n\
screen-access on: never\n\
diary -: always\n\
diary *: always\n\
vpn -: always\n\
vpn *: always\n\
wifi -: always\n\
wifi list: front, unlocked, uncovered\n\
wifi scan: front, unlocked, uncovered\n\
open -: front, unlocked, uncovered\n\
open *: front, unlocked, uncovered\n\
launch -: front, unlocked, uncovered\n\
launch *: front, unlocked, uncovered\n\
open-here -: front, unlocked, uncovered\n\
open-here *: front, unlocked, uncovered\n\
picture -: front, unlocked, uncovered\n\
picture *: front, unlocked, uncovered\n\
home -: front, unlocked, uncovered\n\
home *: front, unlocked, uncovered\n\
apps -: front, unlocked, uncovered\n\
apps *: front, unlocked, uncovered\n\
install-app -: front, unlocked, uncovered\n\
install-app *: front, unlocked, uncovered\n\
install-app .undo: unlocked\n\
volume -: front, uncovered\n\
volume *: front, uncovered\n\
sound -: front, uncovered\n\
sound *: front, uncovered\n\
lock -: front, uncovered\n\
lock *: front, uncovered\n\
mic -: front, unlocked, uncovered\n\
mic *: front, unlocked, uncovered\n\
set -: front, uncovered\n\
set *: front, uncovered\n\
set agent.*: never\n\
set agent.cmd: never\n\
set agent.custom_os: never\n\
set agent.hold: never\n\
set agent.offer: never\n\
set agent.prefs: never\n\
set agent.voice: never\n\
set agent.x: never\n\
set fp.*: never\n\
set fp.agentAutoApps: never\n\
set fp.closedSource: never\n\
set fp.icon*: never\n\
set fp.iconX: never\n\
set fp.mapStyle: never\n\
set fp.mine*: never\n\
set fp.mine.: never\n\
set fp.mine.x: never\n\
set fp.mineHome: never\n\
set fp.missionsGithub*: never\n\
set fp.missionsGithubX: never\n\
set fp.names.*: never\n\
set fp.names.x: never\n\
set fp.night: never\n\
set fp.nightLight: never\n\
set fp.nightWarm: never\n\
set fp.nightX: never\n\
set fp.openSource: never\n\
set fp.phoneName: never\n\
set fp.unlock: never\n\
set fp.x: never\n\
set relay: never\n\
set stun: never\n\
set ui.*: never\n\
set ui.agent: never\n\
set ui.store: never\n\
set ui.update: never\n\
set ui.whatsnew: never\n\
set ui.x: never\n\
location -: front, unlocked, uncovered\n\
location *: front, unlocked, uncovered\n\
top answers: always\n\
top copied: front, unlocked, uncovered\n\
top live: always\n\
top playing: always\n\
screen-share stop: front, uncovered\n\
usb -: always\n\
passcode -: always\n\
shield-link -: always\n\
";
