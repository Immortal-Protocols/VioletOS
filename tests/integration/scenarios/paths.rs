//! Checked paths (runtime/open/paths.rs): how often a call that changes a
//! file asks the Sentinel and Violet Shield, and where the shipped sources
//! may make a checked path without asking.
//!
//! The counts are taken through the shipped manifest.rs (`see`, `change`,
//! `see_open`), policy.rs and shield.rs, under front.rs, the stand-in for
//! syscall.rs's dispatch: targets/qemu/test_system.py runs the real one.
use crate::open::policy;
use crate::world::*;

/// Requests the Sentinel has answered on this thread.
fn asked() -> u32 {
    policy::port::with(|link, _| link.served)
}

/// What one call by app `i` answered, how many questions it put to the
/// Sentinel, and how many of its attempts Violet Shield recorded.
fn counted(w: &mut World, i: usize, call: impl FnOnce(&mut AppHandle<'_>) -> Result<i32, i32>) -> (Result<i32, i32>, u32, usize) {
    let (sentinel, shield) = (asked(), w.rt.shield.ring.len());
    let r = call(&mut w.app(i));
    (r, asked() - sentinel, w.rt.shield.ring.len() - shield)
}

#[test]
fn a_changing_call_asks_each_question_once_and_in_its_place() {
    const EEXIST: i32 = -17;
    let mut w = World::boot(Image::new().app("victim", "").app("probe", ""));
    let victim = w.open_app("victim");
    assert_eq!(w.app(victim).write_file("/data/victim", b"secret\n"), Ok(()));
    let i = w.open_app("probe");
    w.app(i).write_file("/tmp/scratch", b"x").unwrap();
    w.app(i).write_file("/data/probe", b"abc").unwrap();
    assert_eq!(counted(&mut w, i, |_| Ok(0)), (Ok(0), 0, 0), "nothing asks between calls");

    // mkdir: a new folder is the Shield's to judge and one question to
    // write; one that is there is one question to read and no more; one
    // that is there and hidden is asked about for reading, then writing.
    assert_eq!(counted(&mut w, i, |p| p.mkdir("/tmp/dir")), (Ok(0), 1, 1));
    assert_eq!(counted(&mut w, i, |p| p.mkdir("/tmp/dir")), (Err(EEXIST), 1, 0));
    assert_eq!(counted(&mut w, i, |p| p.mkdir("/data/victim")), (Err(ENOENT), 2, 0));

    // rename: both names are asked about, whichever is refused, and the
    // size read for a move into /tmp asks nothing more.
    assert_eq!(counted(&mut w, i, |p| p.rename("/tmp/.ota-chunk", "/tmp/y")), (Err(ENOENT), 2, 2), "the old name refused");
    assert_eq!(counted(&mut w, i, |p| p.rename("/tmp/scratch", "/tmp/.ota-chunk")), (Err(ENOENT), 2, 2), "the new name refused");
    assert_eq!(counted(&mut w, i, |p| p.rename("/tmp/scratch", "/tmp/scratch2")), (Ok(0), 2, 2));
    assert_eq!(counted(&mut w, i, |p| p.rename("/data/probe", "/tmp/in")), (Ok(0), 2, 2));

    // open: one question, after the Shield has seen the attempt (an
    // O_RDWR open of another app's file as a read and as a write).
    assert_eq!(counted(&mut w, i, |p| p.open("/data/victim", O_RDWR)), (Err(ENOENT), 1, 2));
    let (opened, sentinel, shield) = counted(&mut w, i, |p| p.open("/tmp/scratch2", O_RDWR));
    assert!(opened.is_ok() && (sentinel, shield) == (1, 1), "{opened:?} {sentinel} {shield}");

    // truncate by path and unlink: the Shield, then one question to write.
    assert_eq!(counted(&mut w, i, |p| p.truncate("/tmp/scratch2", 0)), (Ok(0), 1, 1));
    assert_eq!(counted(&mut w, i, |p| p.unlink("/tmp/scratch2")), (Ok(0), 1, 1));
}

/// The files of the Open Runtime itself in which one of `what` is written.
fn written_in(what: &[&str]) -> Vec<String> {
    let mut names = Vec::new();
    let mut files = 0;
    for entry in std::fs::read_dir("runtime/open").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            files += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            // (Not the comments, which name these freely.)
            if text.lines().any(|l| !l.trim_start().starts_with("//") && what.iter().any(|w| l.contains(w))) {
                names.push(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    assert!(files > 100, "run from the repository's root");
    names.sort();
    names
}

#[test]
fn a_checked_path_is_made_only_where_the_question_is_asked() {
    // The policy's answer about a path leaves manifest.rs only as a Seen or
    // a Writ (or as a yes or no about one of /tmp's reserved names).
    assert_eq!(written_in(&["path_allowed("]), ["manifest.rs"]);
    // A checked one is made where the rule is asked, in paths.rs, and no
    // constructor for one is left for another file to call.
    assert_eq!(written_in(&["paths::see(", "paths::change("]), ["manifest.rs"]);
    assert_eq!(written_in(&["path_rule("]), ["paths.rs", "policy.rs"]);
    assert_eq!(written_in(&["Seen::checked(", "Writ::checked("]), Vec::<String>::new());
    // A path nobody asked about: an open file's own, and the runtime's.
    assert_eq!(written_in(&["Seen::held(", "Writ::held("]), ["device.rs", "paths.rs", "syscall.rs"]);
    assert_eq!(written_in(&["Seen::own(", "Writ::own("]), ["mod.rs", "paths.rs", "shm.rs", "vfs.rs"]);
    // The one open() that makes a file by a path asked about for reading.
    assert_eq!(written_in(&["to_make("]), ["paths.rs", "syscall.rs"]);
    let syscall = std::fs::read_to_string("runtime/open/syscall.rs").unwrap();
    assert_eq!(syscall.matches("to_make(").count(), 1);
    // Only paths.rs can write the types' own fields.
    assert_eq!(written_in(&["Resolved(", "Seen(", "Writ("]), ["paths.rs"]);
}
