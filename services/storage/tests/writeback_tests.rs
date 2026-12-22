//! The Open Runtime's side of /data (writeback.rs, the code data.rs runs)
//! against the real server (vfs.rs on VioletFS) on the disk that can lose
//! power: the two ends of the window, joined in one process.
use crate::files_tests::bytes;
use crate::testdisk::*;
use crate::vfs_tests::{disk, Client};
use crate::writeback::proto::*;
use crate::writeback::*;
use std::collections::{BTreeMap, BTreeSet};

/// The runtime's files, as far as saving goes (what runtime/open/fs.rs does).
/// A folder is `None`.
#[derive(Default)]
struct Files {
    now: BTreeMap<String, Option<Vec<u8>>>,
    changed: BTreeSet<String>,
    stored: BTreeMap<String, Vec<u8>>,
    unlinked: BTreeSet<String>,
}
impl Files {
    fn write(&mut self, path: &str, data: &[u8]) {
        self.now.insert(path.into(), Some(data.to_vec()));
        self.changed.insert(path.into());
    }
    fn mkdir(&mut self, path: &str) {
        self.now.insert(path.into(), None);
        self.changed.insert(path.into());
    }
    fn unlink(&mut self, path: &str) {
        self.now.remove(path).unwrap();
        self.changed.insert(path.into());
        self.unlinked.insert(path.into());
    }
    /// The files as a restart should find them (paths as the volume has them).
    fn kept(&self) -> BTreeMap<String, Option<Vec<u8>>> {
        self.now.iter().map(|(p, d)| (p[6..].to_string(), d.clone())).collect()
    }
}
impl View for Files {
    fn changed(&self) -> &BTreeSet<String> {
        &self.changed
    }
    fn set_changed(&mut self, path: &str, on: bool) {
        if on {
            self.changed.insert(path.into());
        } else {
            self.changed.remove(path);
        }
    }
    fn contents(&self, path: &str) -> Option<&[u8]> {
        self.now.get(path)?.as_deref()
    }
    fn is_dir(&self, path: &str) -> bool {
        matches!(self.now.get(path), Some(None))
    }
    fn mtime(&self, _path: &str) -> u32 {
        77
    }
    fn stored(&self, path: &str) -> Option<&[u8]> {
        self.stored.get(path).map(|d| &d[..])
    }
    fn unlinked(&mut self) -> BTreeSet<String> {
        std::mem::take(&mut self.unlinked)
    }
    fn may_rename(&self, from: &str, _to: &str) -> Result<(), i32> {
        self.now.get(from).map(|_| ()).ok_or(ENOENT)
    }
    fn rename(&mut self, from: &str, to: &str) {
        fn all<T>(of: &mut BTreeMap<String, T>, from: &str, to: &str) {
            for (p, v) in std::mem::take(of) {
                match p.strip_prefix(from).filter(|rest| rest.is_empty() || rest.starts_with('/')) {
                    Some(rest) => drop(of.insert(format!("{to}{rest}"), v)),
                    None if p != to => drop(of.insert(p, v)),
                    None => {}
                }
            }
        }
        all(&mut self.now, from, to);
        all(&mut self.stored, from, to);
    }
    fn set_stored(&mut self, path: &str, data: Option<Vec<u8>>) {
        match data {
            Some(d) => self.stored.insert(path.into(), d),
            None => self.stored.remove(path),
        };
    }
    fn loaded(&mut self, path: &str, file: Option<Vec<u8>>, _mtime: u32) {
        self.now.insert(path.into(), file);
    }
}

/// Storage at the other end of the window, with faults to order.
pub struct Wire {
    pub c: Client,
    /// Every request sent: (op, path).
    sent: Vec<(u32, String)>,
    /// Synced the next `n` requests with this op with EIO; `lost`: after
    /// Storage has done them (only the reply is lost).
    pub fail: Option<(u32, usize, bool)>,
    /// The status those failures answer.
    code: i32,
    len: usize,
}
impl Wire {
    pub fn new(dev: &TestDisk) -> Self {
        Wire { c: Client::open(dev).unwrap(), sent: vec![], fail: None, code: EIO, len: 0 }
    }
    fn count(&self, op: u32) -> usize {
        self.sent.iter().filter(|m| m.0 == op).count()
    }
    pub fn tree(&mut self) -> BTreeMap<String, Option<Vec<u8>>> {
        self.c.hello();
        self.c.tree()
    }
}
impl Port for Wire {
    fn call(&mut self, r: &Req, path: &[u8], data: &[u8]) -> Reply {
        self.sent.push((r.op, String::from_utf8(path.to_vec()).unwrap()));
        let mut lost = false;
        if let Some((op, n, after)) = &mut self.fail {
            if *op == r.op && *n > 0 {
                *n -= 1;
                if !*after {
                    return Reply { status: self.code, epoch: 0, value: 0, more: false };
                }
                lost = true;
            }
        }
        // As data.rs writes and reads the window, checked against the other way.
        let n = unsafe { encode_raw(self.c.win.as_mut_ptr(), r, path, data) };
        let mut same = vec![0u8; n];
        let (path2, rest) = second(r.op, data);
        assert_eq!(encode(&mut same, r, path, path2, b"", rest), Some(n));
        assert_eq!(self.c.win[..n], same[..]);
        self.c.v.serve(&mut self.c.win, n);
        let (a, b) = (answer(&self.c.win), unsafe { answer_raw(self.c.win.as_ptr()) });
        assert_eq!((a.status, a.epoch, a.value, a.len, a.more), (b.status, b.epoch, b.value, b.len, b.more));
        self.len = a.len;
        if lost {
            return Reply { status: EIO, epoch: 0, value: 0, more: false };
        }
        Reply { status: a.status, epoch: a.epoch, value: a.value, more: a.more }
    }
    fn data(&self) -> &[u8] {
        &self.c.win[REPLY..REPLY + self.len]
    }
}

/// Passes of the runtime's loop until everything is saved and committed, or
/// 3000 of them (a save that keeps failing is tried again for ever, ever
/// more rarely).
fn settle(s: &mut Saver, f: &mut Files, w: &mut Wire) -> usize {
    let mut passes = 0;
    while passes < 3000 && (!f.changed.is_empty() || s.busy()) {
        s.pass(f, w);
        passes += 1;
    }
    passes
}
/// A runtime that has loaded /data from `dev`.
fn start(dev: &TestDisk) -> (Saver, Files, Wire) {
    let (mut s, mut f, mut w) = (Saver::new(), Files::default(), Wire::new(dev));
    s.load(&mut f, &mut w).unwrap();
    f.changed.clear();
    w.sent.clear();
    (s, f, w)
}

#[test]
fn every_folder_and_file_comes_back_after_a_restart() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    let long = format!("/data/notes/{}", "n".repeat(255));
    f.write("/data/.settings", b"city=Oslo\n");
    f.mkdir("/data/notes");
    f.mkdir("/data/notes/deep");
    f.write("/data/notes/deep/a.txt", b"hello");
    f.write(&long, b"a name of 255 bytes");
    f.write("/data/.big", &bytes(5, 300_000));
    f.write("/data/empty", b"");
    assert!(settle(&mut s, &mut f, &mut w) < 100);
    // What a power cut now would leave is all of it.
    let cut = TestDisk::from_image(dev.image());
    let (_, f2, _) = start(&cut);
    assert_eq!(f2.kept(), f.kept());
    assert_eq!(f2.stored.len(), 4, "small files are remembered as stored; the big one is not");
    // Saved once: a file opened for writing and not changed is not sent again.
    w.sent.clear();
    f.changed.insert("/data/.settings".into());
    f.changed.insert("/data/notes/deep/a.txt".into());
    settle(&mut s, &mut f, &mut w);
    assert_eq!(w.sent, [], "nothing changed, nothing sent");
}

#[test]
fn a_save_is_a_request_a_pass_and_shows_nothing_until_it_is_whole() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    let (v1, v2) = (bytes(1, 3 * PIECE + 5), bytes(2, 2 * PIECE));
    f.write("/data/.a", &v1);
    settle(&mut s, &mut f, &mut w);
    w.sent.clear();
    f.write("/data/.a", &v2);
    for pass in 0..2 {
        let used = s.pass(&mut f, &mut w);
        assert_eq!(used, if pass == 0 { 1 } else { 2 }, "one piece, and the commit after the last");
        assert_eq!(w.tree()[".a"], Some(if pass == 0 { v1.clone() } else { v2.clone() }));
    }
    assert!(!s.busy() && f.changed.is_empty());
    assert_eq!((w.count(PUT), w.count(COMMIT)), (2, 1));
}

/// What is on the volume after every request until nothing is left to save.
fn states(s: &mut Saver, f: &mut Files, w: &mut Wire) -> Vec<BTreeMap<String, Option<Vec<u8>>>> {
    let mut seen = vec![w.tree()];
    while !f.changed.is_empty() || s.busy() {
        s.pass(f, w);
        let t = w.tree();
        if seen.last() != Some(&t) {
            seen.push(t);
        }
        assert!(seen.len() < 1000);
    }
    assert_eq!(seen.last(), Some(&f.kept()));
    seen
}
fn tree(files: &[(&str, &[u8])]) -> BTreeMap<String, Option<Vec<u8>>> {
    files.iter().map(|(p, d)| (p.to_string(), Some(d.to_vec()))).collect()
}

#[test]
fn a_rename_is_one_request_and_a_file_written_since_is_stored_first() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    f.write("/data/n.draft", b"one");
    f.write("/data/n", b"published");
    settle(&mut s, &mut f, &mut w);
    w.sent.clear();
    s.rename(&mut f, &mut w, "/data/n.draft", "/data/n").unwrap();
    assert_eq!(states(&mut s, &mut f, &mut w), [tree(&[("n", b"published"), ("n.draft", b"one")]), tree(&[("n", b"one")])]);
    assert_eq!(w.sent, [(RENAME, "n.draft".to_string()), (COMMIT, "".to_string())]);
    // Written to: the new version is stored in the place of the old one, and moves.
    f.write("/data/n", b"two");
    s.rename(&mut f, &mut w, "/data/n", "/data/n.last").unwrap();
    assert_eq!(states(&mut s, &mut f, &mut w), [tree(&[("n", b"one")]), tree(&[("n", b"two")]), tree(&[("n.last", b"two")])]);
    // Never stored (a file written beside the real one and renamed over it):
    // nothing of it was there to move, and it is sent once.
    w.sent.clear();
    f.write("/data/n.tmp", b"three");
    s.rename(&mut f, &mut w, "/data/n.tmp", "/data/n.last").unwrap();
    assert_eq!(states(&mut s, &mut f, &mut w), [tree(&[("n.last", b"two")]), tree(&[("n.last", b"three")])]);
    assert_eq!(w.sent, [(STAT, "n.tmp".to_string()), (PUT, "n.last".to_string()), (COMMIT, "".to_string())]);
}

#[test]
fn a_failed_save_holds_the_rename_back_and_is_tried_again() {
    for lost in [false, true] {
        let dev = disk(512);
        let (mut s, mut f, mut w) = start(&dev);
        f.write("/data/old", &bytes(4, 2000));
        settle(&mut s, &mut f, &mut w);
        w.sent.clear();
        f.write("/data/old", &bytes(5, 3000));
        s.rename(&mut f, &mut w, "/data/old", "/data/new").unwrap();
        w.fail = Some((PUT, 3, lost));
        for _ in 0..20 {
            s.pass(&mut f, &mut w);
        }
        assert_eq!(w.count(REMOVE) + w.count(RENAME), 0, "the old name stays while the file is not known to be stored");
        assert_eq!(s.failure("/data/new"), Some(Why::Io));
        assert_eq!(s.sync(&mut f, &mut w, Some("/data/new")).0, Err(Why::Io), "sync tries at once and says it failed");
        let passes = settle(&mut s, &mut f, &mut w);
        assert!(passes > 32 && passes < 400, "tried again after a wait: {passes}");
        assert_eq!(w.tree(), f.kept(), "lost reply: {lost}");
        assert_eq!(s.failure("/data/new"), None);
    }
}

#[test]
fn a_rename_that_storage_fails_is_tried_again_and_then_what_follows_it() {
    for lost in [false, true] {
        let dev = disk(512);
        let (mut s, mut f, mut w) = start(&dev);
        for (p, d) in [("/data/n.a", b"A"), ("/data/n.b", b"B")] {
            f.write(p, d);
        }
        f.mkdir("/data/n.d");
        f.write("/data/n.d/x", b"X");
        settle(&mut s, &mut f, &mut w);
        w.fail = Some((RENAME, 2, lost));
        // The names used again meanwhile, by files, by the folder and by a new one.
        s.rename(&mut f, &mut w, "/data/n.a", "/data/n.c").unwrap();
        s.pass(&mut f, &mut w);
        assert_eq!(s.failure("/data/n.c"), Some(Why::Io));
        s.rename(&mut f, &mut w, "/data/n.c", "/data/n.d/a").unwrap();
        s.rename(&mut f, &mut w, "/data/n.b", "/data/n.c").unwrap();
        s.rename(&mut f, &mut w, "/data/n.d", "/data/n.a").unwrap();
        f.write("/data/n.b", b"new");
        assert_eq!(s.sync(&mut f, &mut w, Some("/data/n.a/a")).0, Err(Why::Io), "{lost}");
        for t in states(&mut s, &mut f, &mut w) {
            for data in [b"A", b"B", b"X"] {
                assert_eq!(t.values().filter(|d| d.as_deref() == Some(data)).count(), 1, "{lost}: {t:?}");
            }
        }
        assert_eq!(f.kept(), w.tree());
    }
}

/// Two files, or two folders, that swap names: by the name the program used
/// in passing, with nothing on no name and no name of ours, whether or not
/// one of them was written to since it was stored.
#[test]
fn names_that_swap_keep_both_contents_at_every_request() {
    for dirty in [&[][..], &["a"], &["b"], &["a", "b"]] {
        for folder in [false, true] {
            let dev = disk(512);
            let (mut s, mut f, mut w) = start(&dev);
            let name = |n: &str| format!("/data/n.{n}{}", if folder { "/in" } else { "" });
            for n in ["a", "b"] {
                if folder {
                    f.mkdir(&format!("/data/n.{n}"));
                }
                f.write(&name(n), n.as_bytes());
            }
            settle(&mut s, &mut f, &mut w);
            for n in dirty {
                f.write(&name(n), format!("{n}2").as_bytes());
            }
            for (from, to) in [("/data/n.a", "/data/n.t"), ("/data/n.b", "/data/n.a"), ("/data/n.t", "/data/n.b")] {
                s.rename(&mut f, &mut w, from, to).unwrap();
            }
            w.sent.clear();
            let seen = states(&mut s, &mut f, &mut w);
            for t in &seen {
                for n in ["a", "b"] {
                    let held = t.values().flatten().filter(|d| d.starts_with(n.as_bytes())).count();
                    assert_eq!(held, 1, "{dirty:?} {folder} {t:?}");
                }
            }
            assert_eq!(w.count(RENAME), 3, "{dirty:?} {folder}");
            // Back again before the volume saw any of it: nothing to do.
            w.sent.clear();
            for (from, to) in [("/data/n.a", "/data/n.t"), ("/data/n.t", "/data/n.a")] {
                s.rename(&mut f, &mut w, from, to).unwrap();
            }
            settle(&mut s, &mut f, &mut w);
            assert_eq!((w.count(RENAME), w.count(PUT)), (0, 0));
            assert_eq!(w.tree(), f.kept());
            w.c.fsck();
        }
    }
}

/// Two files that each wait for a folder's old names to go; a name written
/// again after what it held was renamed.
#[test]
fn what_was_renamed_is_on_the_volume_before_anything_takes_its_place() {
    // mv live prev; mv in live; echo marker > in; fsync in
    let dev = disk(2048);
    let (mut s, mut f, mut w) = start(&dev);
    f.mkdir("/data/n.in");
    f.write("/data/n.in/x", b"precious");
    f.mkdir("/data/n.live");
    f.mkdir("/data/n.live/x");
    for k in 0..100 {
        f.write(&format!("/data/n.live/x/{k:03}"), b"old version");
    }
    settle(&mut s, &mut f, &mut w);
    s.rename(&mut f, &mut w, "/data/n.live", "/data/n.prev").unwrap();
    s.rename(&mut f, &mut w, "/data/n.in", "/data/n.live").unwrap();
    f.write("/data/n.in", b"marker");
    let precious = |t: &BTreeMap<String, Option<Vec<u8>>>| t.values().flatten().filter(|d| *d == b"precious").count();
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/n.in")).0, Ok(()));
    let (_, cut, _) = start(&TestDisk::from_image(dev.image()));
    assert_eq!((precious(&cut.kept()), cut.contents("/data/n.in"), cut.contents("/data/n.live/x")), (1, Some(&b"marker"[..]), Some(&b"precious"[..])));
    assert_eq!(cut.kept(), f.kept(), "a folder of any size is one request");
    // cp f f~ by renaming: mv f f~; echo new > f; fsync f
    f.write("/data/f", b"old");
    settle(&mut s, &mut f, &mut w);
    s.rename(&mut f, &mut w, "/data/f", "/data/f~").unwrap();
    f.write("/data/f", b"new");
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/f")).0, Ok(()));
    let (_, cut, _) = start(&TestDisk::from_image(dev.image()));
    assert_eq!((cut.contents("/data/f"), cut.contents("/data/f~")), (Some(&b"new"[..]), Some(&b"old"[..])));
    // The version swap: mv live old; mv new live.
    f.mkdir("/data/n.new");
    f.write("/data/n.new/x", b"precious too");
    settle(&mut s, &mut f, &mut w);
    s.rename(&mut f, &mut w, "/data/n.live", "/data/n.old").unwrap();
    s.rename(&mut f, &mut w, "/data/n.new", "/data/n.live").unwrap();
    assert!(states(&mut s, &mut f, &mut w).iter().all(|t| precious(t) == 1 && t.values().flatten().any(|d| *d == b"precious too")));
}

/// The old names of a removed folder go before the first file that is to have
/// its name, also when the one that had it first has moved on.
#[test]
fn what_is_left_of_a_folder_goes_before_the_next_file_with_its_name() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    f.mkdir("/data/n.b");
    for n in ["n.b/x", "n.b/y", "n.a", "n.c"] {
        f.write(&format!("/data/{n}"), n.as_bytes());
    }
    settle(&mut s, &mut f, &mut w);
    for n in ["n.b/y", "n.b/x", "n.b"] {
        f.unlink(&format!("/data/{n}"));
    }
    for (from, to) in [("c", "b"), ("a", "c"), ("b", "a"), ("c", "b"), ("a", "d")] {
        s.rename(&mut f, &mut w, &format!("/data/n.{from}"), &format!("/data/n.{to}")).unwrap();
    }
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/n.b")).0, Ok(()));
    assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
    assert_eq!(w.tree(), tree(&[("n.b", b"n.a"), ("n.d", b"n.c")]));
    assert_eq!(w.tree(), f.kept());
}

/// A save that fails holds back its own old name and who wants it,
/// nothing else: not another file, and not the folder it is in.
#[test]
fn a_failing_save_holds_back_nothing_but_its_own_old_name() {
    let dev = disk(1024);
    let (mut s, mut f, mut w) = start(&dev);
    let share = w.c.call(STATFS, 0, 0, 0, "", "", "app", &[]).map(|r| le32(&r.1, 20)).unwrap() as usize * 4096;
    f.mkdir("/data/app");
    for (p, d) in [("/data/app/log", "l1"), ("/data/app/other", "o"), ("/data/n", "n"), ("/data/n.b", "b")] {
        f.write(p, d.as_bytes());
    }
    f.mkdir("/data/d");
    f.write("/data/d/a", b"a");
    settle(&mut s, &mut f, &mut w);
    // log is over the app's share when it is renamed, and a new one is made.
    f.write("/data/app/log", &bytes(1, share + 4096));
    s.rename(&mut f, &mut w, "/data/app/log", "/data/app/log.1").unwrap();
    f.write("/data/app/log", b"l2");
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/app/log.1")).0, Err(Why::Quota));
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/app/log")).0, Err(Why::Quota), "the volume has l1 there, and nowhere else");
    // Another app: a folder moved, a file under its name; one file over another.
    s.rename(&mut f, &mut w, "/data/d", "/data/d.e").unwrap();
    f.write("/data/d", b"new");
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/d")).0, Ok(()));
    s.rename(&mut f, &mut w, "/data/n.b", "/data/n").unwrap();
    for _ in 0..50 {
        s.pass(&mut f, &mut w);
    }
    let mut t = w.tree();
    assert_eq!((t["d"].as_deref(), t["d.e/a"].as_deref(), t["n"].as_deref(), t.get("n.b")), (Some(&b"new"[..]), Some(&b"a"[..]), Some(&b"b"[..]), None));
    // The folder it is in, with what else is in there.
    s.rename(&mut f, &mut w, "/data/app", "/data/app.2").unwrap();
    f.mkdir("/data/app");
    f.write("/data/app/log", b"l3");
    f.write("/data/app.2/more", b"m");
    for p in ["/data/app/log", "/data/app.2/other", "/data/app.2/more"] {
        assert_eq!(s.sync(&mut f, &mut w, Some(p)).0, Ok(()), "{p}");
    }
    t = w.tree();
    assert_eq!((t["app.2/log"].as_deref(), t.get("app.2/log.1"), t["app/log"].as_deref()), (Some(&b"l1"[..]), None, Some(&b"l3"[..])));
    // Removed, nobody wants l1 any more, and its name is free.
    f.unlink("/data/app.2/log.1");
    assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
    assert_eq!(w.tree(), f.kept());
    assert_eq!(w.tree()["app.2/log"], Some(b"l2".to_vec()));
    w.c.fsck();
}

/// A rename takes no room, in the quota or anywhere.
#[test]
fn a_rename_needs_no_room() {
    let dev = disk(1024);
    let (mut s, mut f, mut w) = start(&dev);
    let share = w.c.call(STATFS, 0, 0, 0, "", "", "app", &[]).map(|r| le32(&r.1, 20)).unwrap() as usize * 4096;
    f.mkdir("/data/app");
    f.write("/data/app/big", &bytes(1, share * 3 / 4));
    settle(&mut s, &mut f, &mut w);
    // Renamed, and the rest of the share written to before that is stored.
    s.rename(&mut f, &mut w, "/data/app", "/data/app.e").unwrap();
    f.write("/data/app.z", &bytes(2, share / 6));
    assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
    // Rewritten and renamed: the new version goes in the place of the old one.
    f.write("/data/app.e/big", &bytes(3, share * 3 / 4));
    s.rename(&mut f, &mut w, "/data/app.e/big", "/data/app.e/big.2").unwrap();
    assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
    // A small one stored beside it grows to its size and replaces it: there
    // is only room for it in the place of the one it replaces.
    f.write("/data/app.tmp", b"half");
    settle(&mut s, &mut f, &mut w);
    f.write("/data/app.tmp", &bytes(4, share * 3 / 4));
    assert_eq!(s.sync(&mut f, &mut w, None).0, Err(Why::Quota), "both do not fit");
    s.rename(&mut f, &mut w, "/data/app.tmp", "/data/app.e/big.2").unwrap();
    assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
    assert_eq!(w.tree(), f.kept());
    w.c.fsck();
}

#[test]
fn renames_that_cannot_be_stored_are_refused_at_last_for_that_app_only() {
    let dev = disk(1024);
    let (mut s, mut f, mut w) = start(&dev);
    let name = |k: usize, c: &str| format!("/data/{}.{c}{k}", ["n", "m"][k % 2]);
    for k in 0..4 * MOVES {
        f.write(&name(k, "f"), &[k as u8; 9]);
    }
    settle(&mut s, &mut f, &mut w);
    // With Storage well, any number: the one too many waits for a request.
    for k in 0..4 * MOVES {
        s.rename(&mut f, &mut w, &name(k, "f"), &name(k, "g")).unwrap_or_else(|e| panic!("{k}: {e}"));
    }
    settle(&mut s, &mut f, &mut w);
    assert_eq!(w.tree(), f.kept());
    // Each written to and over the app's share: none can be stored.
    w.fail = Some((PUT, usize::MAX, false));
    w.code = EDQUOT;
    for k in (0..2 * MOVES).step_by(2) {
        f.write(&name(k, "g"), b"longer than before");
        s.rename(&mut f, &mut w, &name(k, "g"), &name(k, "h")).unwrap();
    }
    let next = 2 * MOVES;
    assert_eq!(s.rename(&mut f, &mut w, &name(next, "g"), &name(next, "h")), Err(EDQUOT));
    assert!(f.now.contains_key(&name(next, "g")) && !f.now.contains_key(&name(next, "h")), "and nothing changed");
    // Another app's renames go on.
    for k in (1..4 * MOVES).step_by(2) {
        s.rename(&mut f, &mut w, &name(k, "g"), &name(k, "h")).unwrap();
        assert_eq!(s.sync(&mut f, &mut w, Some(&name(k, "h"))).0, Ok(()));
    }
    w.fail = None;
    assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
    s.rename(&mut f, &mut w, &name(next, "g"), &name(next, "h")).unwrap();
    settle(&mut s, &mut f, &mut w);
    assert_eq!(w.tree(), f.kept());
}

/// With `MOVES` renames waiting the next one sends a request first, which may be
/// for a file that the app has just removed.
#[test]
fn a_file_removed_while_its_rename_waits_does_not_come_back() {
    let dev = disk(1024);
    let (mut s, mut f, mut w) = start(&dev);
    let name = |c: &str, k: usize| format!("/data/n.{c}{k}");
    for k in 0..=MOVES {
        f.write(&name("f", k), b"old");
    }
    settle(&mut s, &mut f, &mut w);
    f.write(&name("f", MOVES - 1), b"new");
    for k in 0..MOVES {
        s.rename(&mut f, &mut w, &name("f", k), &name("g", k)).unwrap();
    }
    f.unlink(&name("g", MOVES - 1));
    s.rename(&mut f, &mut w, &name("f", MOVES), &name("g", MOVES)).unwrap();
    assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
    assert_eq!(w.tree(), f.kept());
}

#[test]
fn sync_says_what_is_not_on_the_volume() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    let share = w.c.call(STATFS, 0, 0, 0, "", "", "app", &[]).map(|r| le32(&r.1, 20)).unwrap() as usize * 4096;
    // An app's file beyond its share: EDQUOT at the sync, the rest is saved.
    f.write("/data/app", &bytes(1, share + 4096));
    f.write("/data/app.small", b"fits");
    f.write("/data/other", b"another owner");
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/app")).0, Err(Why::Quota));
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/app.small")).0, Ok(()));
    assert_eq!(s.sync(&mut f, &mut w, None).0, Err(Why::Quota), "asked about everything, a file over quota counts");
    assert_eq!(w.tree().keys().collect::<Vec<_>>(), ["app.small", "other"]);
    // Smaller, it fits; and a removal makes room for what did not.
    f.write("/data/app", &bytes(2, share / 2));
    assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
    f.unlink("/data/app");
    f.write("/data/app.next", &bytes(3, share / 2 + 8192));
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/app.next")).0, Ok(()), "the removal went first to make room");
    assert_eq!(w.tree(), f.kept());
    // Only what is in scope is sent; the commit covers it.
    f.write("/data/one", b"1");
    f.write("/data/two", b"2");
    w.sent.clear();
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/one")), (Ok(()), 2));
    assert_eq!(w.sent, [(PUT, "one".to_string()), (COMMIT, "".to_string())]);
    assert!(f.changed.contains("/data/two"));
}

#[test]
fn one_sync_sends_a_bounded_number_of_requests() {
    // SYNC pieces of PIECE bytes and more: about 7 MiB since the 56 KiB
    // pieces (d172138), so a 16 MiB volume (4 KiB blocks).
    let dev = disk(4096);
    let (mut s, mut f, mut w) = start(&dev);
    let big = bytes(9, SYNC as usize * PIECE + 100_000);
    f.write("/data/.big", &big);
    let (r, used) = s.sync(&mut f, &mut w, None);
    assert_eq!((r, used), (Err(Why::Later), SYNC));
    assert!(w.tree().is_empty(), "nothing of it shows yet");
    assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
    assert_eq!(w.tree()[".big"], Some(big));

    let mut l = Limiter::new();
    let mut now = 1_000_000_000;
    assert!(l.ready(3, now));
    assert_eq!(l.charge(3, 100), 0);
    assert_eq!(l.charge(3, BURST as u32 - 100), 0);
    assert!(!l.ready(3, now), "the burst is used up");
    assert!(l.ready(4, now), "another app has its own");
    assert_eq!(l.charge(3, 100), 100 * REFILL_NS);
    now += 100 * REFILL_NS;
    assert!(!l.ready(3, now));
    now += REFILL_NS;
    assert!(l.ready(3, now));
    assert_eq!(l.charge(3, 0), 0);
    now += 3600 * 1_000_000_000;
    assert!(l.ready(3, now));
    assert_eq!(l.charge(3, BURST as u32), 0, "it does not save up past the burst");
    assert_eq!(l.charge(3, 1), REFILL_NS);
}

/// More names that cannot be saved than one sync may send requests: it says
/// why, not `Later`. Who asks again on that (data.rs `sync`) would never be done.
#[test]
fn a_sync_says_what_failed_when_that_took_all_its_requests() {
    let dev = disk(4096);
    let (mut s, mut f, mut w) = start(&dev);
    let names = SYNC as usize + 1;
    for k in 0..names {
        f.write(&format!("/data/{}.{k:03}", ["a", "b", "c"][k % 3]), &[k as u8]);
    }
    let both = |s: &mut Saver, f: &mut Files, w: &mut Wire| {
        let now = s.sync(f, w, None).0;
        assert!(s.want(f, 1, None).is_none());
        let later = (0..2 * SYNC).find_map(|_| {
            s.pass(f, w);
            s.take_answer(1)
        });
        (now, later.map(|a| a.0))
    };
    for (code, why) in [(EDQUOT, Why::Quota), (ENOSPC, Why::Full), (EIO, Why::Io)] {
        (w.fail, w.code) = (Some((PUT, usize::MAX, false)), code);
        assert_eq!(both(&mut s, &mut f, &mut w), (Err(why), Some(Err(why))));
    }
    // Storage is well again: it is only a matter of asking on.
    w.fail = None;
    assert_eq!([(); 2].map(|_| s.sync(&mut f, &mut w, None).0), [Err(Why::Later), Ok(())]);
    // Renames that fail, of three apps that each may have so many waiting.
    for k in 0..names {
        let old = format!("/data/{}.{k:03}", ["a", "b", "c"][k % 3]);
        s.rename(&mut f, &mut w, &old, &format!("{old}.old")).unwrap();
    }
    w.fail = Some((RENAME, usize::MAX, false));
    assert_eq!(both(&mut s, &mut f, &mut w), (Err(Why::Io), Some(Err(Why::Io))));
    w.fail = None;
    assert_eq!([(); 2].map(|_| s.sync(&mut f, &mut w, None).0), [Err(Why::Later), Ok(())]);
    // What failed before, and only takes more than one sync now, has not failed.
    f.write("/data/.big", &bytes(9, SYNC as usize * PIECE + 1));
    w.fail = Some((PUT, 1, false));
    assert_eq!([(); 3].map(|_| s.sync(&mut f, &mut w, Some("/data/.big")).0), [Err(Why::Io), Err(Why::Later), Ok(())]);
    assert_eq!(w.tree(), f.kept());
}

#[test]
fn folders_and_files_take_each_other_s_place() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    f.mkdir("/data/a");
    f.mkdir("/data/a/b");
    f.write("/data/a/b/c", b"deep");
    f.write("/data/d", b"file");
    settle(&mut s, &mut f, &mut w);
    assert_eq!(w.tree(), f.kept());
    // The folder goes, a file takes its name; the file goes, a folder does.
    f.unlink("/data/a/b/c");
    f.unlink("/data/a/b");
    f.unlink("/data/a");
    f.write("/data/a", b"now a file");
    f.unlink("/data/d");
    f.mkdir("/data/d");
    f.write("/data/d/e", b"inside");
    assert!(settle(&mut s, &mut f, &mut w) < 200);
    assert_eq!(w.tree(), f.kept());
    assert_eq!(s.failure("/data/a"), None);
    // fsync of a file whose folders are not on the volume yet makes them.
    f.mkdir("/data/x");
    f.mkdir("/data/x/y");
    f.write("/data/x/y/z", b"z");
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/x/y/z")).0, Ok(()));
    assert_eq!(w.tree()["x/y/z"], Some(b"z".to_vec()));
    settle(&mut s, &mut f, &mut w);
    assert_eq!(w.tree(), f.kept());
    w.c.fsck();
}

/// A folder's files moved out of it (one by one, or with it) and a file made
/// under its name before that was sent: the folder's names go first, each
/// once the file it held is stored and has its new name.
#[test]
fn a_file_takes_the_place_of_a_folder_whose_files_were_moved() {
    for (files, scope) in [(1, None), (1, Some("/data/d")), (60, None), (100, Some("/data/d"))] {
        let dev = disk(2048);
        let (mut s, mut f, mut w) = start(&dev);
        f.mkdir("/data/d");
        f.mkdir("/data/e");
        for k in 0..files {
            f.write(&format!("/data/d/{k}"), &bytes(k, 5000));
        }
        settle(&mut s, &mut f, &mut w);
        w.sent.clear();
        for k in 0..files {
            if scope.is_none() {
                f.write(&format!("/data/d/{k}"), &bytes(k + 200, 6000));
            }
            s.rename(&mut f, &mut w, &format!("/data/d/{k}"), &format!("/data/e/{k}")).unwrap();
        }
        f.unlink("/data/d");
        f.write("/data/d", b"now a file");
        if scope.is_none() {
            // While the moved files cannot be stored their old names stay.
            w.fail = Some((PUT, usize::MAX, false));
            for _ in 0..300 {
                s.pass(&mut f, &mut w);
            }
            assert!((0..files).all(|k| w.tree()[&format!("d/{k}")] == Some(bytes(k, 5000))), "{files}");
            w.fail = None;
        }
        // One sync sends only so much (as fsync's EINTR says).
        let r = (0..10).map(|_| s.sync(&mut f, &mut w, scope).0).find(|r| *r != Err(Why::Later));
        assert_eq!((r, s.failure("/data/d")), (Some(Ok(())), None), "{files} {scope:?}");
        assert_eq!(w.tree()["d"], Some(b"now a file".to_vec()));
        settle(&mut s, &mut f, &mut w);
        assert_eq!(w.tree(), f.kept(), "{files} {scope:?}");
        // A folder the volume never had there, only the file before it.
        f.unlink("/data/d");
        f.mkdir("/data/d");
        f.write("/data/d/x", b"x");
        s.rename(&mut f, &mut w, "/data/d/x", "/data/e/x").unwrap();
        f.unlink("/data/d");
        f.write("/data/d", b"a file again");
        assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
        assert_eq!(w.tree(), f.kept(), "{files} {scope:?}");
        w.c.fsck();
    }
}

/// A folder made in the place of a removed file and renamed before the volume
/// saw any of it does not take that file along: it never had the folder's new name.
#[test]
fn a_new_folder_does_not_take_a_removed_file_to_its_next_name() {
    for (what, size) in [("", 7), ("a large file", KEEP + 1), ("a file replaced in passing", 7), ("a stored file moves in", 7), ("moved twice", 7), ("its parent goes", 7)] {
        let dev = disk(512);
        let (mut s, mut f, mut w) = start(&dev);
        let removed = bytes(1, size);
        f.mkdir("/data/n");
        f.write("/data/n/d", &removed);
        f.write("/data/n.x", b"X");
        settle(&mut s, &mut f, &mut w);
        if what == "a file replaced in passing" {
            s.rename(&mut f, &mut w, "/data/n.x", "/data/n/d").unwrap();
        }
        f.unlink("/data/n/d");
        f.mkdir("/data/n/d");
        f.write("/data/n/d/a", b"A");
        if what == "a stored file moves in" {
            s.rename(&mut f, &mut w, "/data/n.x", "/data/n/d/x").unwrap();
        }
        if what == "moved twice" {
            s.rename(&mut f, &mut w, "/data/n/d", "/data/n.s").unwrap();
            s.rename(&mut f, &mut w, "/data/n.s", "/data/n.t").unwrap();
        } else {
            s.rename(&mut f, &mut w, "/data/n/d", "/data/n.t").unwrap();
        }
        if what == "its parent goes" {
            s.rename(&mut f, &mut w, "/data/n", "/data/n.gone").unwrap();
            f.unlink("/data/n.gone");
        }
        for t in states(&mut s, &mut f, &mut w) {
            assert!(!matches!(t.get("n.t"), Some(Some(_))), "{what}: {:?}", t.keys());
        }
        // The old name is free, for the same bytes too.
        f.mkdir("/data/n");
        f.write("/data/n/d", &removed);
        assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()), "{what}");
        assert_eq!(w.tree(), f.kept(), "{what}");
        w.c.fsck();
    }
}

/// The same for a file made in the place of a removed one, moved on by several
/// renames and then removed or replaced itself: with nothing of it to be
/// stored, those renames move nothing of what the volume has under its first name.
#[test]
fn a_removed_file_does_not_take_another_removed_one_along() {
    for last in ["removed", "removed and made again", "replaced"] {
        for fail in [None, Some((RENAME, 2, false)), Some((REMOVE, 2, true))] {
            let dev = disk(512);
            let (mut s, mut f, mut w) = start(&dev);
            for n in ["a", "b", "o"] {
                f.write(&format!("/data/n.{n}"), n.as_bytes());
            }
            settle(&mut s, &mut f, &mut w);
            f.unlink("/data/n.a");
            f.write("/data/n.a", b"new");
            for (from, to) in [("/data/n.a", "/data/n.t"), ("/data/n.b", "/data/n.a"), ("/data/n.t", "/data/n.b")] {
                s.rename(&mut f, &mut w, from, to).unwrap();
            }
            if last == "replaced" {
                s.rename(&mut f, &mut w, "/data/n.o", "/data/n.b").unwrap();
            } else {
                f.unlink("/data/n.b");
            }
            if last == "removed and made again" {
                f.write("/data/n.b", b"a");
            }
            w.fail = fail;
            for _ in 0..200 {
                s.pass(&mut f, &mut w);
                for (p, _) in w.tree().iter().filter(|t| t.1.as_deref() == Some(b"a")) {
                    assert!(p == "n.a" || (p == "n.b" && last == "removed and made again"), "{last}, {fail:?}: the file removed as n.a is {p}");
                }
            }
            assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
            assert_eq!(w.tree(), f.kept(), "{last}, {fail:?}");
        }
    }
}

#[test]
fn after_storage_lost_what_was_sent_nothing_more_is_written() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    f.write("/data/kept", b"committed");
    f.write("/data/gone", b"to be removed");
    settle(&mut s, &mut f, &mut w);
    // Sent, not committed: the device fails at the commit.
    f.write("/data/kept", b"changed");
    f.unlink("/data/gone");
    dev.fail_at(Some(3));
    let r = (0..40).map(|_| s.sync(&mut f, &mut w, None).0).last().unwrap();
    assert_eq!(r, Err(Why::Io));
    dev.fail_at(None);
    // Storage mounts again: the volume is as it was committed. The client
    // is told (ESTALE) and from then on writes nothing: what it believes
    // stored may not be, and sync says so until the restart.
    let durable = BTreeMap::from([("kept".to_string(), Some(b"committed".to_vec())), ("gone".to_string(), Some(b"to be removed".to_vec()))]);
    assert_eq!(w.tree(), durable);
    f.write("/data/more", b"x");
    w.sent.clear();
    assert_eq!(s.sync(&mut f, &mut w, None).0, Err(Why::Io));
    assert!(!s.ready() && w.sent.len() == 1, "the one request that was answered ESTALE: {:?}", w.sent);
    for _ in 0..100 {
        s.pass(&mut f, &mut w);
    }
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/more")), (Err(Why::Io), 0));
    assert_eq!(w.sent.len(), 1);
    assert_eq!(w.tree(), durable);
    // The restart loads that state and goes on from it.
    let (mut s, mut f, mut w) = start(&dev);
    assert_eq!(f.kept(), durable);
    f.unlink("/data/gone");
    assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
    assert_eq!(w.tree(), f.kept());
    w.c.fsck();
}

#[test]
fn a_volume_that_was_not_read_whole_is_never_written() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    f.mkdir("/data/d");
    for k in 0..5 {
        f.write(&format!("/data/d/{k}"), &bytes(k, 9000));
    }
    f.write("/data/.lock", b"passcode record");
    settle(&mut s, &mut f, &mut w);
    let before = w.tree();
    for op in [HELLO, LIST, READ] {
        let (mut s, mut f, mut w) = (Saver::new(), Files::default(), Wire::new(&dev));
        w.fail = Some((op, 1, false));
        assert_eq!(s.load(&mut f, &mut w), Err(EIO));
        assert!(!s.ready());
        // The runtime goes on with what it has, in memory only.
        f.write("/data/.lock", b"");
        f.write("/data/new", b"x");
        w.sent.clear();
        for _ in 0..50 {
            s.pass(&mut f, &mut w);
        }
        assert_eq!(s.sync(&mut f, &mut w, None), (Err(Why::Io), 0));
        assert_eq!(w.sent, [], "nothing is sent");
    }
    assert!(w.tree() == before && before.len() == 7, "and the volume is as it was");
    // No volume at all is another matter: nothing was kept, nothing can be.
    struct Absent;
    impl Port for Absent {
        fn call(&mut self, _: &Req, _: &[u8], _: &[u8]) -> Reply {
            Reply { status: ENXIO, epoch: 0, value: 0, more: false }
        }
        fn data(&self) -> &[u8] {
            &[]
        }
    }
    let (mut s, mut f) = (Saver::new(), Files::default());
    assert_eq!(s.load(&mut f, &mut Absent), Err(ENXIO));
    f.write("/data/x", b"x");
    assert_eq!(s.sync(&mut f, &mut Absent, None), (Err(Why::Io), 0));
}

/// The runtime's saves, renames, removals and new folders with the power cut
/// at every write and flush of the disk: each file reads back as one of its
/// whole versions, the renamed file is there under one of its names, and a
/// file is never there without its folder.
#[test]
fn power_cut_during_the_runtime_s_saves_and_renames() {
    let dev = disk(256);
    let (mut s, mut f, mut w) = start(&dev);
    let (v1, v2) = (bytes(1, 20_000), bytes(2, 13_000));
    f.write("/data/.a", &v1);
    f.write("/data/keep", &bytes(3, 100));
    f.write("/data/b.old", &bytes(4, 5000));
    f.write("/data/doomed", &bytes(5, 3000));
    settle(&mut s, &mut f, &mut w);
    dev.record();
    f.write("/data/.a", &v2);
    s.rename(&mut f, &mut w, "/data/b.old", "/data/b.new").unwrap();
    f.unlink("/data/doomed");
    f.mkdir("/data/dir");
    f.write("/data/dir/in", &bytes(6, 4097));
    settle(&mut s, &mut f, &mut w);
    assert_eq!(w.tree(), f.kept());
    let state = dev.0.borrow();
    let ends = std::sync::Mutex::new(BTreeSet::new());
    let images = sweep_par(&state.base, &state.log, |cut, image| {
        let mut c = Client::open(&TestDisk::from_image(image)).unwrap_or_else(|e| panic!("cut {cut}: {e}"));
        let t = c.tree();
        let a = t[".a"].as_ref().unwrap();
        assert!(*a == v1 || *a == v2, "cut {cut}: .a is neither version");
        assert_eq!(t["keep"], Some(bytes(3, 100)), "cut {cut}");
        let b: Vec<_> = ["b.old", "b.new"].into_iter().filter_map(|n| t.get(n)).collect();
        assert!(!b.is_empty() && b.iter().all(|d| **d == Some(bytes(4, 5000))), "cut {cut}: the renamed file");
        if let Some(d) = t.get("doomed") {
            assert_eq!(*d, Some(bytes(5, 3000)), "cut {cut}");
        }
        if let Some(d) = t.get("dir/in") {
            assert_eq!((d, &t["dir"]), (&Some(bytes(6, 4097)), &None), "cut {cut}");
        }
        ends.lock().unwrap().insert(t.keys().cloned().collect::<Vec<_>>());
        c.fsck();
        // A runtime starting on it loads it whole and can go on saving.
        drop(c);
    });
    let ends = ends.into_inner().unwrap();
    assert!(images > 100 && ends.len() > 1, "{images} images, {} outcomes", ends.len());
}

#[test]
fn update_pieces_are_never_sent_to_the_volume() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    f.write("/data/settings.ota-staging", &bytes(9, 65536));
    f.write("/data/settings.note", b"kept");
    assert!(settle(&mut s, &mut f, &mut w) < 100);
    assert!(w.sent.iter().all(|m| !m.1.contains("ota-staging")), "{:?}", w.sent);
    assert_eq!(s.sync(&mut f, &mut w, Some("/data/settings.ota-staging")).0, Ok(()));
    f.unlink("/data/settings.ota-staging");
    settle(&mut s, &mut f, &mut w);
    assert!(w.sent.iter().all(|m| !m.1.contains("ota-staging")), "{:?}", w.sent);
    let cut = TestDisk::from_image(dev.image());
    let (_, f2, _) = start(&cut);
    assert_eq!(f2.kept().keys().collect::<Vec<_>>(), ["settings.note"]);
}

#[test]
fn a_rename_s_old_name_stays_while_the_file_cannot_be_stored_for_any_reason() {
    for code in [EDQUOT, ENOSPC, EIO] {
        let dev = disk(512);
        let (mut s, mut f, mut w) = start(&dev);
        f.write("/data/notes.tmp", &bytes(4, 3 * PIECE));
        f.write("/data/other", b"to delete");
        settle(&mut s, &mut f, &mut w);
        w.sent.clear();
        f.write("/data/notes.tmp", &bytes(5, 3 * PIECE));
        s.rename(&mut f, &mut w, "/data/notes.tmp", "/data/notes").unwrap();
        w.fail = Some((PUT, usize::MAX, false));
        w.code = code;
        for _ in 0..3000 {
            s.pass(&mut f, &mut w);
        }
        assert_eq!(w.count(REMOVE) + w.count(RENAME), 0, "{code}: the old name stays while the file is not stored");
        assert_eq!(w.tree().get("notes.tmp"), Some(&Some(bytes(4, 3 * PIECE))), "{code}");
        // Deleting something else to make room is not held back by it.
        f.unlink("/data/other");
        for _ in 0..3 {
            s.pass(&mut f, &mut w);
        }
        assert_eq!(w.tree().get("other"), None, "{code}: a plain removal goes");
        assert!(w.tree().contains_key("notes.tmp"), "{code}");
        // Once it can be stored the old name goes.
        w.fail = None;
        assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()), "{code}");
        assert_eq!(w.tree(), f.kept(), "{code}");
    }
}

#[test]
fn a_save_that_found_no_room_is_not_sent_again_until_something_changes() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    f.write("/data/big", &bytes(1, 2 * PIECE));
    w.fail = Some((PUT, usize::MAX, false));
    w.code = EDQUOT;
    for _ in 0..3000 {
        s.pass(&mut f, &mut w);
    }
    assert_eq!(w.count(PUT), 1, "not re-sent on a timer");
    assert_eq!(s.failure("/data/big"), Some(Why::Quota));
    // The app makes it smaller: tried again.
    w.fail = None;
    f.write("/data/big", &bytes(1, PIECE));
    settle(&mut s, &mut f, &mut w);
    assert_eq!(w.tree(), f.kept());
    assert_eq!(s.failure("/data/big"), None);
}

/// A rename makes no room and is about its own names: it is no reason to try
/// another file again, neither one without room nor one whose wait is not over.
#[test]
fn a_rename_lets_no_other_file_s_failed_save_go_early() {
    for code in [EDQUOT, EIO] {
        let dev = disk(512);
        let (mut s, mut f, mut w) = start(&dev);
        f.write("/data/w.a", b"a");
        settle(&mut s, &mut f, &mut w);
        f.write("/data/n.x", b"x");
        (w.fail, w.code) = (Some((PUT, usize::MAX, false)), code);
        for _ in 0..3000 {
            s.pass(&mut f, &mut w);
        }
        w.sent.clear();
        for k in 0..20 {
            let (from, to) = if k % 2 == 0 { ("/data/w.a", "/data/w.b") } else { ("/data/w.b", "/data/w.a") };
            s.rename(&mut f, &mut w, from, to).unwrap();
            for _ in 0..4 {
                s.pass(&mut f, &mut w);
            }
        }
        assert_eq!(w.count(RENAME), 20);
        assert!(w.count(PUT) <= (code == EIO) as usize, "{code}: sent {} times", w.count(PUT));
        // Its own rename is one: it is another request now.
        w.sent.clear();
        s.rename(&mut f, &mut w, "/data/n.x", "/data/n.y").unwrap();
        for _ in 0..2 {
            s.pass(&mut f, &mut w);
        }
        assert_eq!(w.sent, [(STAT, "n.x".to_string()), (PUT, "n.y".to_string())]);
        w.fail = None;
        assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
        // What is still to go of a folder is not in the file that has its name now.
        f.mkdir("/data/n.d");
        f.write("/data/n.d/a", b"a");
        settle(&mut s, &mut f, &mut w);
        f.unlink("/data/n.d/a");
        f.unlink("/data/n.d");
        f.write("/data/n.d", b"file");
        w.fail = Some((REMOVE, 1, false));
        s.pass(&mut f, &mut w);
        s.rename(&mut f, &mut w, "/data/n.d", "/data/n.e").unwrap();
        assert!(s.failure("/data/n.d/a").is_some() && s.failure("/data/n.e/a").is_none());
        assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
        assert_eq!(w.tree(), f.kept());
    }
}

#[test]
fn a_file_written_to_while_it_is_being_sent_starts_over() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    f.write("/data/.a", &bytes(1, 3 * PIECE));
    s.pass(&mut f, &mut w);
    assert_eq!(w.count(PUT), 1);
    f.write("/data/.a", &bytes(2, 3 * PIECE + 9));
    let passes = settle(&mut s, &mut f, &mut w);
    assert!(passes < 10);
    assert_eq!(w.tree(), f.kept(), "the new version whole, nothing of the old");
    assert_eq!(w.count(PUT), 5, "one piece of the old, all four of the new");
}

/// Storage with a volume listing one file of `size` bytes: what `load`
/// does when the runtime has no memory for it.
struct Huge(&'static str, Vec<u8>);
impl Port for Huge {
    fn call(&mut self, r: &Req, _: &[u8], _: &[u8]) -> Reply {
        self.1.clear();
        if r.op == LIST {
            let name = self.0.as_bytes();
            let mut e = vec![0u8; ENTRY + ((name.len() + 3) & !3)];
            e[4..8].copy_from_slice(&(0x8000u32 | (name.len() as u32) << 16).to_le_bytes());
            e[8..16].copy_from_slice(&(1u64 << 62).to_le_bytes());
            e[ENTRY..ENTRY + name.len()].copy_from_slice(name);
            self.1 = e;
        }
        Reply { status: if r.op == READ { EIO } else { 0 }, epoch: 1, value: 0, more: false }
    }
    fn data(&self) -> &[u8] {
        &self.1
    }
}

#[test]
fn a_file_too_large_for_memory_is_left_unseen_or_fails_the_load() {
    let mut f = Files::default();
    assert_eq!(Saver::new().load(&mut f, &mut Huge("game.save", vec![])), Ok(0), "an app's: skipped, not an abort");
    assert!(f.now.is_empty());
    assert_eq!(Saver::new().load(&mut f, &mut Huge(".lock", vec![])), Err(ENOMEM), "the system's: fails closed");
}

/// Storage reached the way runtime/open/data.rs reaches it from the
/// background pass: a request is handed over at once (`send`) and its answer
/// heard `delay` polls later (`answer`); meanwhile the runtime's loop goes on.
/// Storage does the work when it gets the request, as the real one does.
pub struct Late {
    pub w: Wire,
    pub delay: usize,
    held: Option<(Reply, usize)>,
    sends: usize,
    polls: usize,
    /// Requests the client waited for (`call`).
    calls: usize,
}
impl Late {
    pub fn new(w: Wire, delay: usize) -> Late {
        Late { w, delay, held: None, sends: 0, polls: 0, calls: 0 }
    }
}
impl Port for Late {
    fn call(&mut self, r: &Req, path: &[u8], data: &[u8]) -> Reply {
        assert!(self.held.is_none(), "a request while another is on its way");
        self.calls += 1;
        self.w.call(r, path, data)
    }
    fn data(&self) -> &[u8] {
        self.w.data()
    }
    fn send(&mut self, r: &Req, path: &[u8], data: &[u8]) -> bool {
        assert!(self.held.is_none(), "two requests on their way");
        self.sends += 1;
        let reply = self.w.call(r, path, data);
        self.held = Some((reply, self.delay));
        true
    }
    fn answer(&mut self) -> Option<Reply> {
        self.polls += 1;
        let (reply, left) = self.held.take().expect("an answer asked for with nothing on its way");
        if left > 0 {
            self.held = Some((reply, left - 1));
            return None;
        }
        Some(reply)
    }
    fn finish(&mut self) -> Reply {
        self.held.take().expect("nothing on its way").0
    }
}
fn late(dev: &TestDisk, delay: usize) -> (Saver, Files, Late) {
    let (s, f, w) = start(dev);
    (s, f, Late::new(w, delay))
}

#[test]
fn the_background_pass_never_waits_for_storage() {
    let dev = disk(512);
    let (mut s, mut f, mut p) = late(&dev, 3);
    let v1 = bytes(7, 3 * PIECE + 5);
    f.write("/data/.a", &v1);
    let mut passes = 0;
    while (!f.changed.is_empty() || s.busy()) && passes < 100 {
        // Whether Storage's answer is still not there for this pass.
        let unanswered = p.held.as_ref().is_some_and(|h| h.1 > 0);
        let used = s.pass(&mut f, &mut p);
        // A pass sends one request or none: none while the answer is not
        // there yet, and the pass that hears it may send the next.
        assert!(used <= 1, "pass {passes} sent {used}");
        if unanswered {
            assert_eq!(used, 0, "pass {passes} sent while a request was on its way");
            assert!(s.waiting());
        }
        passes += 1;
    }
    // Four pieces and the commit, each heard on the fourth pass after it went.
    assert_eq!(p.sends, 5);
    assert_eq!(passes, 5 * 4 + 1);
    assert_eq!(p.polls, 5 * 4);
    assert_eq!(p.w.tree()[".a"], Some(v1.clone()));
    assert!(!s.busy());
}

#[test]
fn a_file_written_while_its_piece_is_on_its_way_is_sent_again() {
    let dev = disk(512);
    let (mut s, mut f, mut p) = late(&dev, 2);
    f.write("/data/.a", b"one");
    assert_eq!(s.pass(&mut f, &mut p), 1);
    assert!(s.waiting());
    // The app writes again before Storage's answer is heard.
    f.write("/data/.a", b"two");
    for _ in 0..40 {
        s.pass(&mut f, &mut p);
    }
    assert!(f.changed.is_empty() && !s.busy());
    assert_eq!(p.w.tree()[".a"], Some(b"two".to_vec()), "the second write is on the volume");
    assert_eq!(f.stored.get("/data/.a").map(Vec::as_slice), Some(&b"two"[..]));
}

#[test]
fn sync_takes_the_answer_on_its_way_first() {
    let dev = disk(512);
    let (mut s, mut f, mut p) = late(&dev, 50);
    f.write("/data/.a", &bytes(3, 2 * PIECE));
    f.write("/data/.b", b"b");
    assert_eq!(s.pass(&mut f, &mut p), 1);
    assert!(s.waiting());
    // fsync of .b: the piece of .a on its way is finished before anything else is sent.
    let (r, _) = s.sync(&mut f, &mut p, Some("/data/.b"));
    assert_eq!(r, Ok(()));
    assert!(!s.waiting());
    assert_eq!(p.w.tree()[".b"], Some(b"b".to_vec()));
    let (r, _) = s.sync(&mut f, &mut p, None);
    assert_eq!(r, Ok(()));
    assert_eq!(p.w.tree()[".a"], Some(bytes(3, 2 * PIECE)));
}

/// An app's fsync (Saver::want, data.rs `fsync`): the runtime's loop goes on
/// between its requests, and the answer comes in the pass that hears the
/// commit. Runs `passes` passes at most; returns the answer and the pass.
fn wait_for(s: &mut Saver, f: &mut Files, p: &mut Late, id: u32, passes: usize) -> Option<(Synced, usize)> {
    for n in 0..passes {
        let unanswered = p.held.as_ref().is_some_and(|h| h.1 > 0);
        let used = s.pass(f, p);
        assert!(used <= 1, "pass {n} sent {used}");
        if unanswered {
            assert_eq!(used, 0, "pass {n} sent while a request was on its way");
        }
        if let Some(a) = s.take_answer(id) {
            return Some((a, n));
        }
        assert!(s.wanted() && s.busy());
    }
    None
}

#[test]
fn an_apps_sync_never_holds_the_loop() {
    let dev = disk(512);
    let (mut s, mut f, mut p) = late(&dev, 3);
    let a = bytes(5, 3 * PIECE + 9);
    f.write("/data/.a", &a);
    f.write("/data/.b", b"not asked for");
    assert!(s.want(&mut f, 1, Some("/data/.a")).is_none(), "the call waits");
    let ((r, used), n) = wait_for(&mut s, &mut f, &mut p, 1, 200).expect("answered");
    assert_eq!(r, Ok(()));
    // Four pieces and the commit, each heard four passes after it went: no
    // pass waited for Storage, so every other call was served meanwhile.
    // (The pass that heard the commit went on to the background's next piece.)
    assert_eq!((used, p.calls), (5, 0));
    assert_eq!(n + 1, 5 * 4 + 1);
    let sent: Vec<(u32, &str)> = p.w.sent.iter().map(|m| (m.0, m.1.as_str())).collect();
    assert_eq!(sent[..5], [(PUT, ".a"), (PUT, ".a"), (PUT, ".a"), (PUT, ".a"), (COMMIT, "")], "its scope first, then the commit");
    assert!(sent[5..].iter().all(|m| m.1 == ".b"));
    assert_eq!(p.w.tree()[".a"], Some(a));
    for _ in 0..40 {
        s.pass(&mut f, &mut p);
    }
    assert!(!s.busy() && f.changed.is_empty() && p.calls == 0);
}

#[test]
fn an_apps_sync_says_what_a_sync_would() {
    let dev = disk(512);
    let (mut s, mut f, mut p) = late(&dev, 1);
    // Nothing to do: answered at once.
    assert_eq!(s.want(&mut f, 1, Some("/data/none")), Some((Ok(()), 0)));
    // Storage fails the piece: EIO, and the save is tried again later.
    f.write("/data/x", b"x");
    p.w.fail = Some((PUT, 1, false));
    assert!(s.want(&mut f, 2, Some("/data/x")).is_none());
    assert_eq!(wait_for(&mut s, &mut f, &mut p, 2, 50).map(|a| a.0 .0), Some(Err(Why::Io)));
    assert!(f.changed.contains("/data/x"));
    // The next sync tries it at once, and it goes.
    assert!(s.want(&mut f, 3, Some("/data/x")).is_none());
    assert_eq!(wait_for(&mut s, &mut f, &mut p, 3, 50).map(|a| a.0 .0), Some(Ok(())));
    assert_eq!(p.w.tree()["x"], Some(b"x".to_vec()));
    // Over the owner's quota: EDQUOT, as sync says.
    let share = p.w.c.call(STATFS, 0, 0, 0, "", "", "app", &[]).map(|r| le32(&r.1, 20)).unwrap() as usize * 4096;
    f.write("/data/app", &bytes(1, share + 4096));
    assert!(s.want(&mut f, 4, Some("/data/app")).is_none());
    assert_eq!(wait_for(&mut s, &mut f, &mut p, 4, 400).map(|a| a.0 .0), Some(Err(Why::Quota)));
    // Asked again with nothing changed: not sent again for nothing.
    assert_eq!(s.want(&mut f, 5, Some("/data/app")).map(|a| a.0).or_else(|| wait_for(&mut s, &mut f, &mut p, 5, 400).map(|a| a.0 .0)), Some(Err(Why::Quota)));
    assert_eq!(p.calls, 0);
    // A /data that was not loaded whole is never written: EIO at once.
    assert_eq!(Saver::new().want(&mut f, 6, None).map(|a| a.0), Some(Err(Why::Io)));
}

#[test]
fn syncs_of_several_apps_are_all_answered() {
    let dev = disk(512);
    let (mut s, mut f, mut p) = late(&dev, 2);
    f.write("/data/one", &bytes(1, 2 * PIECE));
    f.write("/data/two", b"2");
    assert!(s.want(&mut f, 1, Some("/data/one")).is_none());
    assert!(s.want(&mut f, 2, Some("/data/two")).is_none());
    let (mut one, mut two) = (None, None);
    for _ in 0..100 {
        s.pass(&mut f, &mut p);
        one = one.or_else(|| s.take_answer(1));
        two = two.or_else(|| s.take_answer(2));
    }
    assert_eq!((one.map(|a| a.0), two.map(|a| a.0)), (Some(Ok(())), Some(Ok(()))));
    assert!(!s.wanted() && p.calls == 0);
    assert_eq!(p.w.tree(), f.kept());
}

/// An app with more names that cannot be saved than there are passes in the
/// longest wait, so that one of them is always due again, and an app that goes
/// on renaming: the sync of the one is answered, and the next in line too.
#[test]
fn an_apps_sync_is_answered_whatever_fails_and_whoever_renames() {
    for (code, why) in [(EDQUOT, Why::Quota), (EIO, Why::Io)] {
        let dev = disk(4096);
        let (mut s, mut f, mut p) = late(&dev, 0);
        f.write("/data/w.a", b"a");
        assert_eq!(s.sync(&mut f, &mut p, None).0, Ok(()));
        for k in 0..600 {
            f.write(&format!("/data/n.{k}"), b"n");
        }
        (p.w.fail, p.w.code) = (Some((PUT, usize::MAX, false)), code);
        assert!(s.want(&mut f, 1, None).is_none());
        s.rename(&mut f, &mut p, "/data/w.a", "/data/w.b").unwrap();
        assert!(s.want(&mut f, 2, Some("/data/w.b")).is_none());
        let mut answers = vec![];
        for k in 1..2 * SYNC {
            s.pass(&mut f, &mut p);
            answers.extend([1, 2].into_iter().filter_map(|id| Some((id, s.take_answer(id)?.0))));
            if k % 20 == 0 {
                let (from, to) = if k % 40 == 0 { ("/data/w.a", "/data/w.b") } else { ("/data/w.b", "/data/w.a") };
                s.rename(&mut f, &mut p, from, to).unwrap();
            }
        }
        assert_eq!(answers, [(1, Err(why)), (2, Ok(()))]);
    }
}

/// An app at its quota that removes old files for a large one: its sync does not
/// say that there is no room while some of them are still to go.
#[test]
fn an_apps_sync_waits_for_the_room_that_removals_make() {
    let dev = disk(4096);
    let (mut s, mut f, mut p) = late(&dev, 0);
    let share = p.w.c.call(STATFS, 0, 0, 0, "", "", "app", &[]).map(|r| le32(&r.1, 20)).unwrap() as usize * 4096;
    for k in 0..16 {
        f.write(&format!("/data/app.{k}"), &vec![k; share / 16 - 8192]);
    }
    assert_eq!(s.sync(&mut f, &mut p, None).0, Ok(()));
    for k in 0..16 {
        f.unlink(&format!("/data/app.{k}"));
    }
    f.write("/data/app.new", &vec![b'n'; share * 9 / 10]);
    let answers = [1, 2].map(|id| {
        assert!(s.want(&mut f, id, Some("/data/app.new")).is_none());
        wait_for(&mut s, &mut f, &mut p, id, 2000).map(|a| a.0 .0)
    });
    assert_eq!(answers, [Some(Err(Why::Later)), Some(Ok(()))], "more requests than one call may send");
    assert_eq!(p.w.tree(), f.kept());
}

/// The same bytes under a name again, when the volume no longer has them
/// there: they are sent. (A file is skipped only while what `stored` says of
/// its name is so.)
#[test]
fn the_same_bytes_are_stored_again_once_the_volume_has_them_no_more() {
    type Do = fn(&mut Saver, &mut Files, &mut Wire);
    // Each leaves "same" under a name of which the volume had "same" once.
    let ways: [(&str, Do); 11] = [
        ("mv f g; rm g; echo same > g", |s, f, w| {
            s.rename(f, w, "/data/n.f", "/data/n.g").unwrap();
            f.unlink("/data/n.g");
            f.write("/data/n.g", b"same");
        }),
        ("mv f g; mv g h; rm h; echo same > h", |s, f, w| {
            s.rename(f, w, "/data/n.f", "/data/n.g").unwrap();
            s.rename(f, w, "/data/n.g", "/data/n.h").unwrap();
            f.unlink("/data/n.h");
            f.write("/data/n.h", b"same");
        }),
        ("mv d e; rm -r e; mkdir e; echo same > e/f", |s, f, w| {
            s.rename(f, w, "/data/n.d", "/data/n.e").unwrap();
            f.unlink("/data/n.e/f");
            f.unlink("/data/n.e");
            f.mkdir("/data/n.e");
            f.write("/data/n.e/f", b"same");
        }),
        ("rm f; mkdir f; sync; rmdir f; echo same > f", |s, f, w| {
            f.unlink("/data/n.f");
            f.mkdir("/data/n.f");
            assert_eq!(s.sync(f, w, None).0, Ok(()));
            f.unlink("/data/n.f");
            f.write("/data/n.f", b"same");
        }),
        // The folder is made by a request for what is in it.
        ("rm f; mkdir f; echo > f/x; fsync f/x; rm -r f; echo same > f", |s, f, w| {
            f.unlink("/data/n.f");
            f.mkdir("/data/n.f");
            f.write("/data/n.f/x", b"x");
            assert_eq!(s.sync(f, w, Some("/data/n.f/x")).0, Ok(()));
            f.unlink("/data/n.f/x");
            f.unlink("/data/n.f");
            f.write("/data/n.f", b"same");
        }),
        ("rm f; mkdir f f/x; fsync f/x; rm -r f; echo same > f", |s, f, w| {
            f.unlink("/data/n.f");
            f.mkdir("/data/n.f");
            f.mkdir("/data/n.f/x");
            assert_eq!(s.sync(f, w, Some("/data/n.f/x")).0, Ok(()));
            f.unlink("/data/n.f/x");
            f.unlink("/data/n.f");
            f.write("/data/n.f", b"same");
        }),
        ("rm f; mkdir f; mv o f/o; fsync f/o; rm -r f; echo same > f", |s, f, w| {
            f.unlink("/data/n.f");
            f.mkdir("/data/n.f");
            s.rename(f, w, "/data/n.o", "/data/n.f/o").unwrap();
            assert_eq!(s.sync(f, w, Some("/data/n.f/o")).0, Ok(()));
            f.unlink("/data/n.f/o");
            f.unlink("/data/n.f");
            f.write("/data/n.f", b"same");
        }),
        // The volume has just said that it has no folder f.
        ("rm f; mkdir f; echo > f/x; mv f g; mv g/x h; rm -r g; echo same > g", |s, f, w| {
            f.unlink("/data/n.f");
            f.mkdir("/data/n.f");
            f.write("/data/n.f/x", b"x");
            s.rename(f, w, "/data/n.f", "/data/n.g").unwrap();
            s.rename(f, w, "/data/n.g/x", "/data/n.h").unwrap();
            s.pass(f, w);
            f.unlink("/data/n.g");
            f.write("/data/n.g", b"same");
        }),
        ("rm -r d; echo > d; mv d g; rm g; mkdir g; echo same > g/f", |s, f, w| {
            f.unlink("/data/n.d/f");
            f.unlink("/data/n.d");
            f.write("/data/n.d", b"file");
            s.rename(f, w, "/data/n.d", "/data/n.g").unwrap();
            f.unlink("/data/n.g");
            f.mkdir("/data/n.g");
            f.write("/data/n.g/f", b"same");
        }),
        // Storage took the file away, and then had no room for the folder.
        ("rm f; mkdir f: no room; rmdir f; echo same > f", |s, f, w| {
            f.unlink("/data/n.f");
            f.mkdir("/data/n.f");
            assert_eq!(w.c.call(REMOVE, 0, 0, 0, "n.f", "", "", &[]).map(|_| ()), Ok(()));
            w.c.commit().unwrap();
            (w.fail, w.code) = (Some((MKDIR, 1, false)), EDQUOT);
            s.pass(f, w);
            f.unlink("/data/n.f");
            f.write("/data/n.f", b"same");
        }),
        // Storage set the file aside, damaged, before its rename.
        ("mv f g, with no f on the volume", |s, f, w| {
            assert_eq!(w.c.call(REMOVE, 0, 0, 0, "n.f", "", "", &[]).map(|_| ()), Ok(()));
            w.c.commit().unwrap();
            s.rename(f, w, "/data/n.f", "/data/n.g").unwrap();
        }),
    ];
    let mut lost = vec![];
    for (what, act) in ways {
        for sync in [true, false] {
            let dev = disk(512);
            let (mut s, mut f, mut w) = start(&dev);
            f.write("/data/n.f", b"same");
            f.write("/data/n.o", b"other");
            f.mkdir("/data/n.d");
            f.write("/data/n.d/f", b"same");
            settle(&mut s, &mut f, &mut w);
            act(&mut s, &mut f, &mut w);
            if sync {
                assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()), "{what}");
            } else {
                settle(&mut s, &mut f, &mut w);
            }
            let t = Client::open(&TestDisk::from_image(dev.image())).unwrap().tree();
            if t != f.kept() || f.stored.iter().any(|(p, d)| t.get(&p[6..]) != Some(&Some(d.clone()))) {
                lost.push(format!("{what}: a cut leaves {:?}, {:?} said to be stored", t.keys(), f.stored.keys()));
            }
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}
