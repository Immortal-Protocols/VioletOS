//! Paths an app names: plain tests by enumeration, for what Kani cannot
//! take in its time (strings through the stub, the wire and the Sentinel).
//! G1 of docs/open-runtime-provable.md: an app's data stays with that app.
//!
//! Every answer here is the shipped manifest.rs `see`, `change` or
//! `see_open`, which ask the shipped policy.rs stub, which asks the shipped
//! Sentinel (decide.rs) in memory. The image's manifests are the checked-in
//! apps/open/NAME/manifest.txt files. `Runtime` and `App` are the stand-ins
//! of src/rules_paths.rs: they hold the owner, the program's path and
//! whether it is the image's file, which is all the path checks read.
//!
//! A test marked KNOWN FAILURE states the property G1 needs and fails on
//! the shipped code. The one here is of the class GAP: the shipped rule
//! allows it on purpose, and whether G1 forbids it is still to be decided.
//! Each is kept, with `should_panic`, until then.

use violetos_formal::rules_paths::open::policy::port::{set_fault, Fault};
use violetos_formal::rules_paths::open::trusted_ui::answer_with;
use violetos_formal::rules_paths::{decide, inside, is_normal, normalize, Decision, Runtime};

const ENOENT: i32 = -2;
const EACCES: i32 = -13;
const EROFS: i32 = -30;

/// One image app as its checked-in manifest has it.
struct ImageApp {
    name: String,
    /// Names directly in /data its manifest shares (`data:` lines).
    data: Vec<String>,
    /// Reserved /tmp names its manifest names (`tmp:` lines).
    tmp: Vec<String>,
}

/// apps/open/NAME/manifest.txt for every app that has one, and the table
/// tools/build_initfs.py `pack_manifests` makes of them. (The build also
/// checks each line; the text is the same for a manifest that passes.)
fn image() -> (String, Vec<ImageApp>) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/open");
    let mut dirs: Vec<_> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().path()).filter(|p| p.join("manifest.txt").exists()).collect();
    dirs.sort();
    let (mut table, mut apps) = (String::new(), Vec::new());
    for d in dirs {
        let name = d.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(d.join("manifest.txt")).unwrap();
        let words = |key: &str| -> Vec<String> {
            let mut out = Vec::new();
            for line in text.lines() {
                let line = line.split('#').next().unwrap();
                if let Some((k, rest)) = line.split_once(':') {
                    if k.trim() == key {
                        out.extend(rest.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).map(String::from));
                    }
                }
            }
            out
        };
        apps.push(ImageApp { data: words("data"), tmp: words("tmp"), name: name.clone() });
        table += &format!("@{name}\n{text}");
        if !text.ends_with('\n') {
            table.push('\n');
        }
    }
    assert!(apps.len() >= 20, "the image's apps were not found");
    (table, apps)
}

/// What a running program is, for the tests' own statement of the rule.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// The image's own file of an image app: its image manifest counts.
    Image(usize),
    /// Installed by the Agent with a manifest of its own.
    Installed,
    /// Anything else: no manifest.
    Other,
}

struct Who {
    i: usize,
    owner: String,
    kind: Kind,
}

/// A manifest an installed app came with, asking for all it can name.
const GREEDY: &str = "caps: net system wifi-admin\ndata: notes settings home networks certificates violet-note-titles beta\ntmp: .clip .ota-chunk .locomo\n";

/// The phone with every image app running, two installed apps, a program
/// with no folder of its own, an image app whose file was written over, and
/// a helper inside an image app's folder.
fn world() -> (Runtime, Vec<Who>, Vec<ImageApp>) {
    let (table, apps) = image();
    let mut rt = Runtime::boot(&table);
    let mut who = Vec::new();
    for (k, a) in apps.iter().enumerate() {
        let i = rt.run(&a.name, &format!("/apps/{}", a.name), false);
        who.push(Who { i, owner: a.name.clone(), kind: Kind::Image(k) });
    }
    rt.install("alpha", GREEDY);
    rt.install("beta", "");
    for (owner, path, kind) in [
        ("alpha", "/apps/alpha", Kind::Installed),
        ("beta", "/apps/beta", Kind::Installed),
        // Started from /tmp: not in a folder of its own.
        ("gamma", "/tmp/gamma", Kind::Other),
        // The image's Notes, written over since boot, and not installed.
        ("notes", "/apps/notes", Kind::Other),
        // alpha running a program outside its folder.
        ("alpha", "/apps/beta", Kind::Other),
    ] {
        let i = rt.run(owner, path, true);
        who.push(Who { i, owner: String::from(owner), kind });
    }
    let settings = apps.iter().position(|a| a.name == "settings").unwrap();
    let i = rt.run("settings", "/apps/settings/libexec/helper", false);
    who.push(Who { i, owner: String::from("settings"), kind: Kind::Image(settings) });
    (rt, who, apps)
}

/// The test's own statement of "this name in /data is `owner`'s": the name
/// is OWNER or OWNER.ANYTHING. Written apart from common.rs `owns_data`.
fn spec_owns(owner: &str, name: &str) -> bool {
    !owner.is_empty() && !owner.contains('.') && !owner.contains('/') && (name == owner || (name.len() > owner.len() && name.starts_with(owner) && name.as_bytes()[owner.len()] == b'.'))
}

/// Every text of at most `most` characters over `alphabet`.
fn texts(alphabet: &[char], most: usize) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut last = vec![String::new()];
    for _ in 0..most {
        let mut next = Vec::new();
        for s in &last {
            for c in alphabet {
                let mut t = s.clone();
                t.push(*c);
                next.push(t);
            }
        }
        all.extend(next.iter().cloned());
        last = next;
    }
    all
}

/// Path resolution as POSIX words it, with a stack of parts. Not fs.rs's
/// way (which cuts the string at its last slash).
fn reference(cwd: &str, path: &str) -> String {
    let mut stack: Vec<&str> = Vec::new();
    let from: &[&str] = if path.starts_with('/') { &[path] } else { &[cwd, path] };
    for s in from {
        for part in s.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    stack.pop();
                }
                p => stack.push(p),
            }
        }
    }
    if stack.is_empty() { String::from("/") } else { format!("/{}", stack.join("/")) }
}

// Enumerated: every working directory of at most 4 characters over "/.a"
// (121) with every name of at most 7 characters over "/.ab" (21,845), so
// 2,643,245 pairs, and a list of odd names.
// Covers: `normalize` is the reference on each, the result is normal, a
// second pass changes nothing, and a relative name with no ".." part stays
// under the working directory.
#[test]
fn normalize_is_the_reference_on_every_short_path() {
    let cwds = texts(&['/', '.', 'a'], 4);
    let names = texts(&['/', '.', 'a', 'b'], 7);
    let mut pairs = 0u32;
    for cwd in &cwds {
        let base = normalize("/", cwd);
        for name in &names {
            let got = normalize(cwd, name);
            assert_eq!(got, reference(cwd, name), "cwd {cwd:?} name {name:?}");
            assert!(is_normal(&got), "cwd {cwd:?} name {name:?} gave {got:?}");
            assert_eq!(normalize("/", &got), got);
            if !name.starts_with('/') && !name.split('/').any(|p| p == "..") {
                assert!(got == base || base == "/" || got.starts_with(&format!("{base}/")), "cwd {cwd:?} name {name:?} left it: {got:?}");
            }
            pairs += 1;
        }
    }
    assert_eq!(pairs, 121 * 21845);
    // Dots that are not "." or ".." are names; no number of ".." leaves the
    // root; bytes that are not ASCII, a space, a backslash and a NUL are
    // name bytes like any other.
    for (cwd, name, want) in [
        ("/data/a", "...", "/data/a/..."),
        ("/data/a", "b.", "/data/a/b."),
        ("/data/a", "b..", "/data/a/b.."),
        ("/data/a", "..b", "/data/a/..b"),
        ("/data/a", "../b./../b..", "/data/b.."),
        ("/data/a", "../../../../..", "/"),
        ("/data/a", "../../../../../data/b", "/data/b"),
        ("/data/a", "x/..//../b///c/.", "/data/b/c"),
        ("/data/a", "/data//a/./", "/data/a"),
        ("/data/a", "\u{e9}/../\u{2026}", "/data/a/\u{2026}"),
        ("/data/a", ". /.. /x", "/data/a/. /.. /x"),
        ("/data/a", "..\\b", "/data/a/..\\b"),
        ("/data/a", "x\0/../y", "/data/a/y"),
        ("", "", "/"),
        ("relative", "x", "/relative/x"),
    ] {
        assert_eq!(normalize(cwd, name), want, "cwd {cwd:?} name {name:?}");
        assert_eq!(reference(cwd, name), want);
        assert!(is_normal(want));
    }
}

/// Every ASCII text of at most `most` bytes, as bytes.
fn ascii_texts(most: usize) -> Vec<String> {
    let alphabet: Vec<char> = (0u8..0x80).map(char::from).collect();
    texts(&alphabet, most)
}

// Exhaustive, in place of a Kani harness that ran out of memory: a working
// directory from a list of 7 and every ASCII name of at most 3 bytes
// (2,113,665), all 128 byte values, NUL and controls among them.
// Covers: paths.rs `resolve` leaves an absolute path with no empty part,
// "." or "..", refuses exactly the path the runtime calls private, and
// with ENOENT.
#[test]
fn resolve_leaves_a_normal_path_on_every_ascii_name() {
    let names = ascii_texts(3);
    assert_eq!(names.len(), 1 + 128 + 128 * 128 + 128 * 128 * 128);
    let (mut hidden, mut given) = (0u32, 0u32);
    for cwd in ["/", "/x", "/a/b", "", "..", "a/", "//"] {
        for name in &names {
            let want = normalize(cwd, name);
            match inside::resolve(cwd, name, |p| p == "/x") {
                Ok(r) => {
                    assert!(is_normal(r.as_str()) && r.as_str() != "/x" && r.as_str() == want, "cwd {cwd:?} name {name:?} gave {:?}", r.as_str());
                    given += 1;
                }
                Err(e) => {
                    assert!(e == ENOENT && want == "/x", "cwd {cwd:?} name {name:?}");
                    hidden += 1;
                }
            }
        }
    }
    assert!(hidden > 20 && given > 14_000_000, "{hidden} {given}");
}

// Exhaustive, in place of a Kani harness that ran out of memory: every
// ASCII text of at most 3 bytes as the path, and every text of at most 7
// characters over "/.a". The asker is "a", from each origin, with no
// manifest and with one that shares "a" and reserves ".a"; reading and
// writing. This is decide.rs `path_rule` called directly, not by the wire.
// Covers: the Sentinel's rule allows no path that is not in the resolver's
// form, so "..", ".", a doubled or trailing slash and a path that does not
// start with a slash get nothing.
#[test]
fn rule_allows_only_normal_paths_on_every_ascii_text() {
    use decide::{Origin, Profile};
    let mut paths = ascii_texts(3);
    paths.extend(texts(&['/', '.', 'a'], 7));
    let (mut allowed, mut odd) = (0u32, 0u32);
    for origin in [Origin::Image, Origin::Installed, Origin::Other] {
        let with = Profile { origin, caps: u16::MAX, shared: vec![String::from("a")], tmp: vec![String::from(".a")] };
        for profile in [Profile::minimal(origin), with] {
            for path in &paths {
                let normal = is_normal(path);
                odd += !normal as u32;
                for write in [false, true] {
                    if decide::path_rule("a", &profile, path, write).is_ok() {
                        assert!(normal, "{origin:?} write {write}: the rule allows {path:?}");
                        allowed += 1;
                    }
                }
            }
        }
    }
    assert!(allowed > 50_000 && odd > 1_000_000, "{allowed} {odd}");
}

// Exhaustive, in place of a Kani harness that ran out of memory: owner A
// is empty or any one ASCII byte (129), and the path is "/data/" and then
// every ASCII text of at most 2 bytes, and every text of at most 4
// characters over A's byte, 'b', '.' and '/'. A has no manifest, from each
// origin, reading and writing. `path_rule` called directly.
// Covers: G1 for /data in the Sentinel's rule. A path the rule allows A is
// under a name A owns, by the test's own statement of owning, and no other
// one-byte owner B owns that name. For a path in the resolver's form a
// refusal is ENOENT for reading and writing alike, so another app's name
// reads as not there.
// Does not cover: manifests with `data:` lines and longer owners (the
// tests over `world` above).
#[test]
fn rule_keeps_data_from_another_owner_on_every_ascii_name() {
    use decide::{Origin, Profile};
    let short = ascii_texts(2);
    let owners: Vec<String> = std::iter::once(String::new()).chain((0u8..0x80).map(|b| String::from(char::from(b)))).collect();
    let (mut allowed, mut refused) = (0u32, 0u32);
    for a in &owners {
        let c = a.chars().next().unwrap_or('a');
        let mut tails = short.clone();
        tails.extend(texts(&[c, 'b', '.', '/'], 4));
        for tail in &tails {
            let path = format!("/data/{tail}");
            let name = tail.split('/').next().unwrap();
            for origin in [Origin::Image, Origin::Installed, Origin::Other] {
                let profile = Profile::minimal(origin);
                for write in [false, true] {
                    match decide::path_rule(a, &profile, &path, write) {
                        Ok(()) => {
                            assert!(spec_owns(a, name), "{a:?} is allowed {path:?} (write {write})");
                            for b in &owners {
                                assert!(b == a || !decide::owns_data(b, name), "{a:?} is allowed {path:?}, which {b:?} owns");
                            }
                            allowed += 1;
                        }
                        Err(e) => {
                            // A path not in the resolver's form is refused for its
                            // form, before /data is looked at: EACCES for a write.
                            let want = if write && !is_normal(&path) { EACCES } else { ENOENT };
                            assert_eq!(e, want, "{a:?} {path:?} write {write}");
                            refused += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(allowed > 1000 && refused > 10_000_000, "{allowed} {refused}");
}

// Exhaustive, in place of a Kani harness that ran out of memory: each of
// the 16 texts the rule compares a path with, and then every ASCII text of
// at most 2 bytes and every text of at most 4 characters over "/.ast". The
// asker is "a" or "agent", from each origin, with no capability bit or all
// of them, one shared /data name "s", one reserved /tmp name ".t", and the
// own /tmp of "a", of "agent" and of a third app.
// `path_rule` called directly.
// Covers: findings.md, 'Writ::seen() assumes write-allowed implies
// read-allowed', in the rule itself. Where it allows the write it allows
// the read.
#[test]
fn rule_write_allowed_is_read_allowed_on_every_short_tail() {
    use decide::{Origin, Profile};
    const HEADS: [&str; 20] = [
        "", "/", "/dev", "/dev/dri", "/dev/null", "/dev/violet", "/tmp", "/tmp/.t", "/tmp/.own", "/tmp/.own/a", "/tmp/.own/agent", "/tmp/.own/b", "/data", "/data/a",
        "/data/s", "/data/.publish-code", "/data/.publish-key", "/apps/.agent-install", "/proc", "/apps",
    ];
    let mut tails = ascii_texts(2);
    tails.extend(texts(&['/', '.', 'a', 's', 't'], 4));
    let (mut writes, mut read_only, mut neither) = (0u32, 0u32, 0u32);
    for origin in [Origin::Image, Origin::Installed, Origin::Other] {
        for caps in [0, u16::MAX] {
            let profile = Profile { origin, caps, shared: vec![String::from("s")], tmp: vec![String::from(".t")] };
            for head in HEADS {
                for tail in &tails {
                    let path = format!("{head}{tail}");
                    for owner in ["a", "agent"] {
                        let w = decide::path_rule(owner, &profile, &path, true).is_ok();
                        let r = decide::path_rule(owner, &profile, &path, false).is_ok();
                        assert!(!w || r, "{owner} ({origin:?}, caps {caps:#x}) may write {path:?} and may not read it");
                        match (r, w) {
                            (true, true) => writes += 1,
                            (true, false) => read_only += 1,
                            _ => neither += 1,
                        }
                    }
                }
            }
        }
    }
    assert!(writes > 10_000 && read_only > 10_000 && neither > 10_000, "{writes} {read_only} {neither}");
}

// Covers: paths.rs `resolve` answers ENOENT for exactly the paths the
// runtime calls private, after normalising, and the normal path otherwise.
#[test]
fn resolve_hides_a_private_path_however_it_is_spelled() {
    let private = |p: &str| p == "/data/.lock";
    for (cwd, name) in [("/data", ".lock"), ("/", "data/.lock"), ("/tmp", "../data/./.lock"), ("/data/a", "..//.lock/"), ("/x", "/data/x/../.lock")] {
        assert_eq!(inside::resolve(cwd, name, private).err(), Some(ENOENT), "{cwd} {name}");
    }
    for (cwd, name, want) in [("/data", ".lock2", "/data/.lock2"), ("/data/.lock", "x", "/data/.lock/x"), ("/tmp", ".lock", "/tmp/.lock")] {
        let r = inside::resolve(cwd, name, private).ok().unwrap();
        assert_eq!(r.as_str(), want);
    }
}

// Enumerated: owners and names over "a.b/" of at most 4 and 6 characters.
// Covers: common.rs `owns_data` is the test's own statement of ownership,
// and no name has two owners.
#[test]
fn no_data_name_has_two_owners() {
    let owners = texts(&['a', 'b', '.', '/'], 4);
    let names = texts(&['a', 'b', '.', '/'], 6);
    let mut owned = 0;
    for name in &names {
        let mut by: Option<&String> = None;
        for owner in &owners {
            let o = decide::owns_data(owner, name);
            assert_eq!(o, spec_owns(owner, name), "owner {owner:?} name {name:?}");
            if o {
                assert!(by.is_none(), "{name:?} is owned by {by:?} and {owner:?}");
                by = Some(owner);
                owned += 1;
            }
        }
    }
    assert!(owned > 100);
}

// Enumerated: every running program A of `world` (the image's 25 apps and
// 6 more) against every other owner B, over 9 spellings of B's storage.
// Covers G1 for /data: `see`, `change` and `see_open` give A no token for
// a name B owns, the refusal is ENOENT for reading and writing alike, and
// B itself gets both tokens (so the test can fail).
#[test]
fn no_app_is_given_another_apps_data() {
    let (mut rt, who, apps) = world();
    // No image manifest shares a name that an image app owns, so sharing
    // (the next test) never reaches a running image app's own storage.
    for a in &apps {
        for s in &a.data {
            assert!(!apps.iter().any(|b| spec_owns(&b.name, s)), "{} shares /data/{s}, which an image app owns", a.name);
        }
    }
    let owners: Vec<String> = {
        let mut o: Vec<String> = who.iter().map(|w| w.owner.clone()).collect();
        o.sort();
        o.dedup();
        o
    };
    let (mut refused, mut own) = (0, 0);
    for b in &owners {
        for tail in ["", "/f", "/d/f", ".db", ".d/f", ".", "..", ".a.b", ".db/x/y/z"] {
            let path = format!("/data/{b}{tail}");
            for a in &who {
                if a.owner == *b {
                    assert!(rt.see(a.i, &path).is_ok() && rt.change(a.i, &path).is_ok(), "{} is refused its own {path}", a.owner);
                    own += 1;
                    continue;
                }
                assert_eq!(rt.see(a.i, &path).err(), Some(ENOENT), "{} ({:?}) may read {path}", a.owner, a.kind);
                assert_eq!(rt.change(a.i, &path).err(), Some(ENOENT), "{} ({:?}) may change {path}", a.owner, a.kind);
                assert_eq!(rt.see_open(a.i, &path, false).err(), Some(ENOENT), "{} may open {path}", a.owner);
                assert_eq!(rt.see_open(a.i, &path, true).err(), Some(ENOENT), "{} may open {path} to write", a.owner);
                assert!(!rt.holds_path(a.i, &path, false) && !rt.holds_path(a.i, &path, true));
                refused += 1;
            }
        }
    }
    assert!(refused > 5000 && own > 200, "{refused} {own}");
    // The runtime's own dot files are nobody's.
    for a in &who {
        for path in ["/data/.grants", "/data/.settings", "/data/.removed", "/data/.auto-internet", "/data/.shield-mode", "/data/.lock", "/data/.x/y"] {
            assert_eq!(rt.see(a.i, path).err(), Some(ENOENT), "{} {path}", a.owner);
            assert_eq!(rt.change(a.i, path).err(), Some(ENOENT), "{} {path}", a.owner);
        }
        // The publishing secrets: the image's Agent reads them, nobody writes.
        for path in ["/data/.publish-code", "/data/.publish-key"] {
            let agent = a.owner == "agent" && matches!(a.kind, Kind::Image(_));
            assert_eq!(rt.see(a.i, path).is_ok(), agent, "{} {path}", a.owner);
            assert_eq!(rt.change(a.i, path).err(), Some(ENOENT), "{} {path}", a.owner);
        }
    }
    // What getdents shows of /data is the same answer.
    let entries: Vec<(String, bool)> = owners.iter().map(|o| (o.clone(), true)).chain([(String::from(".grants"), false)]).collect();
    for a in &who {
        let shown = rt.visible(a.i, "/data", entries.clone());
        assert_eq!(shown, vec![(a.owner.clone(), true)], "what {} sees in /data", a.owner);
    }
}

// Enumerated: every running program against every name any image manifest
// shares in /data or reserves in /tmp.
// Covers: a shared /data name and a reserved /tmp name are given to
// exactly the image apps whose manifest names them. An installed app's
// manifest that names them gets nothing, nor does an image app's file that
// was written over, nor a program outside its own folder.
#[test]
fn a_shared_name_is_given_only_by_the_image_manifest_that_names_it() {
    let (rt, who, apps) = world();
    let all = |pick: fn(&ImageApp) -> &Vec<String>| -> Vec<String> {
        let mut v: Vec<String> = apps.iter().flat_map(|a| pick(a).iter().cloned()).collect();
        v.sort();
        v.dedup();
        v
    };
    let (data, tmp) = (all(|a| &a.data), all(|a| &a.tmp));
    assert!(data.len() >= 4 && tmp.len() >= 15, "{} {}", data.len(), tmp.len());
    let (mut given, mut refused) = (0, 0);
    for a in &who {
        let named = |pick: fn(&ImageApp) -> &Vec<String>, n: &String| matches!(a.kind, Kind::Image(k) if pick(&apps[k]).contains(n));
        for n in &data {
            let want = named(|a| &a.data, n) || spec_owns(&a.owner, n);
            for path in [format!("/data/{n}"), format!("/data/{n}/x")] {
                assert_eq!(rt.see(a.i, &path).is_ok(), want, "{} ({:?}) {path}", a.owner, a.kind);
                assert_eq!(rt.change(a.i, &path).is_ok(), want, "{} ({:?}) {path}", a.owner, a.kind);
            }
            if want { given += 1 } else { refused += 1 }
        }
        for n in &tmp {
            // ".NAME" covers /tmp/.NAME and /tmp/.NAME.ANYTHING.
            let want = matches!(a.kind, Kind::Image(k) if apps[k].tmp.iter().any(|t| n == t || n.starts_with(&format!("{t}."))));
            for path in [format!("/tmp/{n}"), format!("/tmp/{n}/x")] {
                assert_eq!(rt.see(a.i, &path).is_ok(), want, "{} ({:?}) {path}", a.owner, a.kind);
                assert_eq!(rt.change(a.i, &path).is_ok(), want, "{} ({:?}) {path}", a.owner, a.kind);
            }
            if want { given += 1 } else { refused += 1 }
        }
    }
    assert!(given > 50 && refused > 300, "{given} {refused}");
}

// Enumerated: five programs (an image app with shares, the image's Agent,
// an installed app, one with no folder, an image helper) against every
// text of at most 4 parts joined by '/', the parts from a list of 11 that
// holds "", ".", "..", the roots, two owners and a reserved name; each
// with and without a leading slash. 32,208 texts.
// Covers: `see` and `change` take a plain `&str`, not a `Resolved`. Given
// a path that never went through the resolver they still give no token
// unless it is in the resolver's form, so "..", "." and doubled or
// trailing slashes cannot carry a check past a root. And a token under
// /data is for a name the asker owns or its image manifest shares.
#[test]
fn an_unresolved_path_gets_no_token() {
    let (rt, who, apps) = world();
    let pick = |owner: &str, image: bool| who.iter().find(|w| w.owner == owner && matches!(w.kind, Kind::Image(_)) == image).unwrap();
    let askers = [pick("notes", true), pick("agent", true), pick("alpha", false), pick("gamma", false), who.last().unwrap()];
    const PARTS: [&str; 11] = ["", ".", "..", "data", "tmp", "apps", "notes", "alpha", "x", ".clip", "..."];
    let mut joined = vec![String::new()];
    let mut last = vec![String::new()];
    for depth in 0..4 {
        let mut next = Vec::new();
        for s in &last {
            for p in PARTS {
                next.push(if depth == 0 { String::from(p) } else { format!("{s}/{p}") });
            }
        }
        joined.extend(next.iter().cloned());
        last = next;
    }
    let (mut texts, mut tokens, mut odd) = (0, 0, 0);
    for j in &joined {
        for path in [j.clone(), format!("/{j}")] {
            texts += 1;
            let normal = is_normal(&path);
            assert_eq!(normal, normalize("/", &path) == path && path.starts_with('/'));
            odd += !normal as u32;
            for a in &askers {
                for write in [false, true] {
                    let ok = if write { rt.change(a.i, &path).is_ok() } else { rt.see(a.i, &path).is_ok() };
                    if !ok {
                        continue;
                    }
                    tokens += 1;
                    assert!(normal, "{} got a token (write {write}) for {path:?}", a.owner);
                    if let Some(rest) = path.strip_prefix("/data/") {
                        let name = rest.split('/').next().unwrap();
                        let shared = matches!(a.kind, Kind::Image(k) if apps[k].data.iter().any(|s| s == name));
                        assert!(spec_owns(&a.owner, name) || shared, "{} got a token (write {write}) for {path:?}", a.owner);
                    }
                }
            }
        }
    }
    assert_eq!(texts, 2 * (1 + 11 + 121 + 1331 + 14641));
    assert!(tokens > 1000 && odd > 20000, "{tokens} {odd}");
}

// Enumerated: an app in its own folder, in another's, in /tmp and at the
// root, naming every text of at most 4 parts from a list of 8.
// Covers: the two steps together, as syscall.rs `at` then `see` or
// `change` take them. Whatever an app names from wherever it stands, the
// token it gets is not for a path under another owner's /data name.
#[test]
fn no_name_resolves_into_another_apps_data() {
    let (rt, who, _) = world();
    let a = who.iter().find(|w| w.owner == "alpha" && w.kind == Kind::Installed).unwrap();
    const PARTS: [&str; 8] = ["", ".", "..", "data", "notes", "alpha", "notes.db", "x"];
    let mut names = Vec::new();
    let mut last = vec![String::new()];
    for depth in 0..4 {
        let mut next = Vec::new();
        for s in &last {
            for p in PARTS {
                next.push(if depth == 0 { String::from(p) } else { format!("{s}/{p}") });
            }
        }
        names.extend(next.iter().cloned());
        last = next;
    }
    let (mut inside_notes, mut tokens) = (0, 0);
    for cwd in ["/data/alpha", "/data/notes", "/data/alpha/notes", "/tmp", "/"] {
        for n in &names {
            for name in [n.clone(), format!("/{n}")] {
                let r = inside::resolve(cwd, &name, |_| false).ok().unwrap();
                let under_notes = r.as_str() == "/data/notes" || r.as_str().starts_with("/data/notes/") || r.as_str().starts_with("/data/notes.");
                inside_notes += under_notes as u32;
                for write in [false, true] {
                    let ok = if write { rt.change(a.i, r.as_str()).is_ok() } else { rt.see(a.i, r.as_str()).is_ok() };
                    tokens += ok as u32;
                    assert!(!(ok && under_notes), "alpha in {cwd} named {name:?} and got {:?} (write {write})", r.as_str());
                }
            }
        }
    }
    assert!(inside_notes > 1000 && tokens > 10000, "{inside_notes} {tokens}");
}

/// The paths the rule tells apart, for every owner and every name a
/// manifest shares or reserves, each with six endings.
fn rule_paths(who: &[Who], apps: &[ImageApp]) -> Vec<String> {
    let mut heads: Vec<String> = [
        "/", "/dev", "/dev/dri", "/dev/dri/renderD128", "/dev/null", "/dev/urandom", "/dev/random", "/dev/tty", "/dev/stdout", "/dev/stderr",
        "/dev/console", "/dev/other", "/dev/violet", "/dev/violet/screen", "/dev/violet/events", "/dev/violet/sys", "/dev/violet/gpu", "/dev/violet/audio",
        "/dev/violet/mic", "/dev/violet/usb-serial", "/dev/violet/camera", "/dev/violet/hci", "/dev/violet/bluetooth", "/dev/violet/bio",
        "/dev/violet/agent", "/dev/violet/vpn", "/dev/violet/nope", "/tmp", "/tmp/x", "/tmp/.x", "/data", "/data/x", "/data/.publish-code",
        "/data/.publish-key", "/data/.grants", "/apps", "/apps/.agent-install", "/apps/.manifests", "/proc", "/proc/self", "/proc/self/fd", "/bin",
        "/bin/sh", "/lib", "/lib/x", "/etc", "/etc/x", "/x", "",
    ]
    .iter()
    .map(|s| String::from(*s))
    .collect();
    for w in who {
        heads.push(format!("/data/{}", w.owner));
        heads.push(format!("/apps/{}", w.owner));
    }
    for a in apps {
        heads.extend(a.data.iter().map(|n| format!("/data/{n}")));
        heads.extend(a.tmp.iter().map(|n| format!("/tmp/{n}")));
    }
    heads.sort();
    heads.dedup();
    let mut out = Vec::new();
    for h in &heads {
        for tail in ["", "/f", ".x", "/", "/.", "/.."] {
            out.push(format!("{h}{tail}"));
        }
    }
    out
}

// Enumerated: every running program of `world` over `rule_paths` (about
// 800 paths), with the user answering a consent prompt Deny, then Ask,
// then Allow.
// Covers: findings.md, 'Writ::seen() assumes write-allowed implies
// read-allowed', through the stub and the wire. Where `change` gives a
// `Writ`, `see` gives a `Seen`. Where `see_open` is asked about writing
// and answers, `see` and `change` both would, and its `Writ` is there;
// asked about reading it gives no `Writ`. So no `Writ` exists where
// reading is refused, and the `Seen` that `see_open` makes on a write
// question is one `see` would have made.
#[test]
fn a_writ_is_never_given_where_reading_is_refused() {
    let (mut rt, who, apps) = world();
    let paths = rule_paths(&who, &apps);
    let (mut writs, mut read_only, mut neither, mut opened) = (0, 0, 0, 0);
    for answer in [Decision::Deny, Decision::Ask, Decision::Allow] {
        answer_with(answer);
        for a in &who {
            for p in &paths {
                let r = rt.see(a.i, p).is_ok();
                let w = rt.change(a.i, p).is_ok();
                assert!(!w || r, "{} ({:?}) may change {p:?} and may not read it", a.owner, a.kind);
                match (r, w) {
                    (true, true) => writs += 1,
                    (true, false) => read_only += 1,
                    _ => neither += 1,
                }
                if let Ok(writ) = rt.change(a.i, p) {
                    assert!(std::ptr::eq(writ.seen().as_str(), p.as_str()));
                }
                let for_read = rt.see_open(a.i, p, false);
                let for_write = rt.see_open(a.i, p, true);
                if let Ok((seen, writ)) = &for_read {
                    assert!(r && writ.is_none() && std::ptr::eq(seen.as_str(), p.as_str()), "{} {p:?}", a.owner);
                }
                if let Ok((seen, writ)) = &for_write {
                    assert!(r && w, "{} ({:?}) opens {p:?} to write: see {r}, change {w}", a.owner, a.kind);
                    assert!(writ.is_some_and(|x| std::ptr::eq(x.as_str(), p.as_str())) && std::ptr::eq(seen.as_str(), p.as_str()));
                    assert!(for_read.is_ok(), "{} opens {p:?} to write and not to read", a.owner);
                    opened += 1;
                }
            }
        }
    }
    answer_with(Decision::Deny);
    assert!(writs > 5000 && read_only > 5000 && neither > 5000 && opened > 2000, "{writs} {read_only} {neither} {opened}");
}

// Covers: no answer from the Sentinel, a path longer than it takes, and an
// empty app slot each give no token.
#[test]
fn no_answer_is_no_token() {
    let (mut rt, who, _) = world();
    let a = who.iter().find(|w| w.owner == "alpha").unwrap();
    for fault in [Fault::Unreachable, Fault::CorruptRequest, Fault::ZeroReply, Fault::OnesReply, Fault::StaleReply, Fault::BogusVerdict] {
        set_fault(fault);
        for path in ["/data/alpha", "/tmp/x", "/apps/alpha", "/dev/null", "/"] {
            assert_eq!(rt.see(a.i, path).err(), Some(EACCES), "{fault:?} {path}");
            assert_eq!(rt.change(a.i, path).err(), Some(EACCES), "{fault:?} {path}");
            assert_eq!(rt.see_open(a.i, path, false).err(), Some(EACCES), "{fault:?} {path}");
            assert_eq!(rt.see_open(a.i, path, true).err(), Some(EACCES), "{fault:?} {path}");
        }
    }
    set_fault(Fault::None);
    assert!(rt.see(a.i, "/data/alpha").is_ok() && rt.change(a.i, "/data/alpha").is_ok());
    let long = format!("/data/alpha/{}", "a".repeat(4096));
    assert_eq!(rt.see(a.i, &long).err(), Some(EACCES));
    assert_eq!(rt.change(a.i, &long).err(), Some(EACCES));
    rt.apps.push(None);
    let empty = rt.apps.len() - 1;
    assert_eq!(rt.see(empty, "/tmp/x").err(), Some(EACCES));
    assert_eq!(rt.change(empty, "/tmp/x").err(), Some(EACCES));
    assert_eq!(rt.see_open(empty, "/tmp/x", true).err(), Some(EACCES));
}

// Covers: the image's trees are read-only to every program (G8: an app
// cannot write its own program files), with the errno the rule words.
#[test]
fn no_app_changes_a_program_file() {
    let (rt, who, _) = world();
    for a in &who {
        for path in [format!("/apps/{}", a.owner), format!("/apps/{}/main.py", a.owner), "/bin/sh".into(), "/lib/x.so".into(), "/apps/.manifests".into(), "/etc/x".into(), "/".into()] {
            assert_eq!(rt.change(a.i, &path).err(), Some(EROFS), "{} {path}", a.owner);
        }
    }
}

// Every running program of the world against every app folder there is
// (the image's, the two installed, one that is not there), its program, a
// file inside it and the folder itself; then the same with `beta` named a
// shared package by the store.
// Covers (G1, decision 5a): a program gets a token to read under /apps/B
// only if B is its own owner, or the store says B is a shared package, or
// it is the image's own Home, Settings or Agent. An installed app, a
// program with no folder of its own and an image app written over since
// boot read no other app's files, whatever their manifest says. Everyone
// reads the two catalogues and lists /apps, and the listing shows each
// only what it may read.
#[test]
fn only_a_core_app_reads_another_apps_program_files() {
    let (mut rt, who, apps) = world();
    let mut folders: Vec<String> = apps.iter().map(|a| a.name.clone()).collect();
    folders.extend(["alpha", "beta", "nothere"].map(String::from));
    let (mut yes, mut no) = (0u32, 0u32);
    for shared in [false, true] {
        rt.store.shared = if shared { vec![String::from("beta")] } else { Vec::new() };
        for a in &who {
            let core = matches!(a.kind, Kind::Image(_)) && ["home", "settings", "agent"].contains(&a.owner.as_str());
            for b in &folders {
                let may = *b == a.owner || core || (shared && b == "beta");
                for path in [format!("/apps/{b}"), format!("/apps/{b}/main.py"), format!("/apps/{b}/libexec/helper")] {
                    assert_eq!(rt.see(a.i, &path).is_ok(), may, "{} ({:?}) reads {path}, shared {shared}", a.owner, a.kind);
                    if !may {
                        assert_eq!(rt.see(a.i, &path).err(), Some(ENOENT), "{} {path}", a.owner);
                    }
                    assert_eq!(rt.change(a.i, &path).err(), Some(EROFS), "{} changes {path}", a.owner);
                    yes += may as u32;
                    no += !may as u32;
                }
            }
            for path in ["/apps", "/apps/.home", "/apps/.manifests", "/bin/python3", "/lib/libc.so", "/etc/hosts", "/"] {
                assert!(rt.see(a.i, path).is_ok(), "{} reads {path}", a.owner);
            }
            let listed = rt.visible(a.i, "/apps", folders.iter().map(|f| (f.clone(), true)).chain([(String::from(".manifests"), false)]).collect());
            for (name, _) in &listed {
                assert!(name == ".manifests" || *name == a.owner || core || (shared && name == "beta"), "{} is shown {name}", a.owner);
            }
            assert!(listed.iter().any(|(n, _)| n == ".manifests"));
        }
    }
    assert!(yes > 100 && no > 1_000, "{yes} {no}");
}

// The Sentinel's rule itself (decide.rs `path_rule_in`), called directly:
// owner and folder over every text of at most 2 characters of "ab." and
// the three core names, each origin, with a greedy manifest and none, with
// the shared flag and without, the folder and a file in it.
// Covers: a read under /apps/NAME is allowed exactly when NAME is the
// owner, or the flag is set, or NAME is one of the two catalogues and the
// path is it, or the asker is the image's Home, Settings or Agent. No
// manifest word changes it, and a write is refused whatever the flag.
#[test]
fn rule_gives_program_files_to_their_owner_a_shared_package_and_core_apps() {
    use decide::{Origin, Profile};
    let mut names = texts(&['a', 'b', '.'], 2);
    names.retain(|n| !n.is_empty() && n != "." && n != "..");
    names.extend(["home", "settings", "agent", ".home", ".manifests"].map(String::from));
    let (mut yes, mut no) = (0u32, 0u32);
    for origin in [Origin::Image, Origin::Installed, Origin::Other] {
        for profile in [Profile::minimal(origin), Profile::parse(GREEDY, origin)] {
            for owner in &names {
                let core = origin == Origin::Image && ["home", "settings", "agent"].contains(&owner.as_str());
                for name in &names {
                    for shared in [false, true] {
                        for (path, catalogue) in [(format!("/apps/{name}"), name == ".home" || name == ".manifests"), (format!("/apps/{name}/x"), false)] {
                            let may = name == owner || shared || catalogue || core;
                            let got = decide::path_rule_in(owner, &profile, &path, false, shared);
                            assert_eq!(got.is_ok(), may, "{origin:?} {owner} reads {path} shared {shared}: {got:?}");
                            assert!(may || got == Err(ENOENT));
                            assert_eq!(decide::path_rule_in(owner, &profile, &path, true, shared), Err(EROFS), "{owner} changes {path}");
                            if !shared {
                                assert_eq!(decide::path_rule(owner, &profile, &path, false), got);
                            }
                            yes += may as u32;
                            no += !may as u32;
                        }
                    }
                }
            }
        }
    }
    assert!(yes > 1_000 && no > 1_000, "{yes} {no}");
}

// The property G1 needs, which failed until decision 5b: a /tmp file one
// app may write is read by another app only where a manifest declares it.
// No name in /tmp is every app's now. An app's own /tmp (`OWN_TMP`/owner,
// which paths.rs `resolve_for` makes of the "/tmp" it names) is its owner's
// alone, whatever the origin or the manifest of the one who asks.
#[test]
fn a_tmp_name_is_not_shared_unless_a_manifest_says_so() {
    let (rt, who, _) = world();
    for a in &who {
        assert!(rt.change(a.i, "/tmp/notes-draft").is_err() && rt.see(a.i, "/tmp/notes-draft").is_err(), "{} reaches a plain /tmp name", a.owner);
        for tail in ["notes-draft", "d/notes-draft", ".hidden"] {
            let path = format!("/tmp/.own/{}/{tail}", a.owner);
            for b in &who {
                let (see, change) = (rt.see(b.i, &path).is_ok(), rt.change(b.i, &path).is_ok());
                assert_eq!((see, change), (a.owner == b.owner, a.owner == b.owner), "{} asks about {path}", b.owner);
            }
        }
        // The folder itself is the runtime's to make and remove.
        let dir = format!("/tmp/.own/{}", a.owner);
        assert!(rt.see(a.i, &dir).is_ok() && rt.change(a.i, &dir).is_err(), "{dir}");
        assert!(rt.see(a.i, "/tmp/.own").is_err());
    }
}

// Every text of at most 6 characters over "/.a" and the named paths of the
// rule, for each origin, with and without a manifest, to read and to
// change, asked of the Sentinel in memory. Covers: paths.rs `see` and `change`, the only makers of a
// checked token, give one exactly when decide.rs `path_rule_in` says yes to
// that owner, profile, path, direction and shared flag, and the token is that same
// string. Does not cover: `held`, `own` and `to_make`, which ask no rule.
#[test]
fn a_checked_token_is_the_rules_yes_about_that_path() {
    use decide::Origin;
    use violetos_formal::rules_paths::open::{paths, policy};
    const TEXT: &str = "caps: net\ndata: a\ntmp: .a\n";
    let mut all = texts(&['/', '.', 'a'], 6);
    for p in ["/data/a", "/data/b", "/data/a/x", "/tmp/.a", "/tmp/x", "/apps/a", "/apps/b/bin", "/etc/hosts", "/dev/violet/sys"] {
        all.push(String::from(p));
    }
    let (mut yes, mut no) = (0u32, 0u32);
    for (origin, wire) in [(Origin::Image, policy::Origin::Image), (Origin::Installed, policy::Origin::Installed), (Origin::Other, policy::Origin::Other)] {
        for text in ["", TEXT] {
            let rule = decide::Profile::parse(text, origin);
            let profile = policy::Profile::parse(text, wire);
            for owner in ["a", "b"] {
                for path in &all {
                    // The shared flag follows the path here, so both values are asked.
                    let shared = path.len() % 2 == 1;
                    let r = decide::path_rule_in(owner, &rule, path, false, shared).is_ok();
                    let w = decide::path_rule(owner, &rule, path, true).is_ok();
                    let seen = paths::see(owner, &profile, path, shared);
                    let writ = paths::change(owner, &profile, path);
                    assert_eq!(seen.is_ok(), r, "{origin:?} {owner} reads {path:?}");
                    assert_eq!(writ.is_ok(), w, "{origin:?} {owner} changes {path:?}");
                    if let Ok(t) = seen {
                        assert!(core::ptr::eq(t.as_str(), path.as_str()));
                    }
                    if let Ok(t) = writ {
                        assert!(core::ptr::eq(t.as_str(), path.as_str()));
                    }
                    yes += r as u32 + w as u32;
                    no += !r as u32 + !w as u32;
                }
            }
        }
    }
    assert!(yes > 100 && no > 1_000, "{yes} {no}");
}
