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
    moved: BTreeSet<String>,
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
    }
    fn rename(&mut self, from: &str, to: &str) {
        let data = self.now.remove(from).unwrap();
        self.now.insert(to.into(), data);
        self.changed.insert(from.into());
        self.changed.insert(to.into());
        self.moved.insert(from.into());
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
    fn renamed(&self, path: &str) -> bool {
        self.moved.contains(path)
    }
    fn removed(&mut self, path: &str) {
        self.moved.remove(path);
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
    fail: Option<(u32, usize, bool)>,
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
        assert_eq!(encode(&mut same, r, path, b"", b"", data), Some(n));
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

#[test]
fn a_rename_keeps_one_of_the_names_at_every_request() {
    let dev = disk(512);
    let (mut s, mut f, mut w) = start(&dev);
    f.write("/data/notes.draft", &bytes(1, 5000));
    settle(&mut s, &mut f, &mut w);
    f.rename("/data/notes.draft", "/data/notes.final");
    let mut seen = BTreeSet::new();
    while !f.changed.is_empty() || s.busy() {
        s.pass(&mut f, &mut w);
        let names: Vec<String> = w.tree().into_keys().collect();
        assert!(!names.is_empty(), "neither name is stored");
        seen.insert(names);
    }
    assert_eq!(seen.len(), 2, "both names for a moment, then the new one: {seen:?}");
    assert_eq!(w.tree(), f.kept());
}

#[test]
fn a_failed_save_holds_the_removal_back_and_is_tried_again() {
    for lost in [false, true] {
        let dev = disk(512);
        let (mut s, mut f, mut w) = start(&dev);
        let data = bytes(4, 2000);
        f.write("/data/old", &data);
        settle(&mut s, &mut f, &mut w);
        w.sent.clear();
        f.rename("/data/old", "/data/new");
        w.fail = Some((PUT, 3, lost));
        for _ in 0..20 {
            s.pass(&mut f, &mut w);
        }
        assert_eq!(w.count(REMOVE), 0, "the old name stays while the new one is not known to be stored");
        assert_eq!(s.failure("/data/new"), Some(Why::Io));
        assert_eq!(s.sync(&mut f, &mut w, Some("/data/new")).0, Err(Why::Io), "sync tries at once and says it failed");
        let passes = settle(&mut s, &mut f, &mut w);
        assert!(passes > 32 && passes < 400, "tried again after a wait: {passes}");
        assert_eq!(w.tree(), f.kept(), "lost reply: {lost}");
        assert_eq!(s.failure("/data/new"), None);
    }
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
/// under its name before the removals were sent: the folder's names go
/// first, but only once what they held is on the volume elsewhere.
#[test]
fn a_file_takes_the_place_of_a_folder_whose_files_were_moved() {
    for (files, scope) in [(1, None), (1, Some("/data/d")), (100, None), (100, Some("/data/d"))] {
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
            f.rename(&format!("/data/d/{k}"), &format!("/data/e/{k}"));
        }
        f.unlink("/data/d");
        f.write("/data/d", b"now a file");
        if scope.is_none() {
            // While the moved files cannot be stored their old names stay.
            w.fail = Some((PUT, usize::MAX, false));
            for _ in 0..300 {
                s.pass(&mut f, &mut w);
            }
            assert_eq!(w.count(REMOVE), 0, "{files}");
            w.fail = None;
        }
        // One sync sends only so much (as fsync's EINTR says).
        let r = (0..10).map(|_| s.sync(&mut f, &mut w, scope).0).find(|r| *r != Err(Why::Later));
        assert_eq!((r, s.failure("/data/d")), (Some(Ok(())), None), "{files} {scope:?}");
        assert_eq!(w.tree()["d"], Some(b"now a file".to_vec()));
        settle(&mut s, &mut f, &mut w);
        assert_eq!(w.tree(), f.kept(), "{files} {scope:?}");
        assert!(f.moved.is_empty());
        // A folder the volume never had there, only the file before it.
        f.unlink("/data/d");
        f.mkdir("/data/d");
        f.write("/data/d/x", b"x");
        f.rename("/data/d/x", "/data/e/x");
        f.unlink("/data/d");
        f.write("/data/d", b"a file again");
        assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()));
        assert_eq!(w.tree(), f.kept(), "{files} {scope:?}");
        w.c.fsck();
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
    f.rename("/data/b.old", "/data/b.new");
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
fn a_rename_s_old_name_stays_while_the_new_one_fails_for_any_reason() {
    for code in [EDQUOT, ENOSPC, EIO] {
        let dev = disk(512);
        let (mut s, mut f, mut w) = start(&dev);
        f.write("/data/notes.tmp", &bytes(4, 3 * PIECE));
        f.write("/data/other", b"to delete");
        settle(&mut s, &mut f, &mut w);
        w.sent.clear();
        f.rename("/data/notes.tmp", "/data/notes");
        w.fail = Some((PUT, usize::MAX, false));
        w.code = code;
        for _ in 0..3000 {
            s.pass(&mut f, &mut w);
        }
        assert_eq!(w.count(REMOVE), 0, "{code}: the old name stays while the new one is not stored");
        assert_eq!(w.tree().get("notes.tmp"), Some(&Some(bytes(4, 3 * PIECE))), "{code}");
        // Deleting something else to make room is not held back by it.
        f.unlink("/data/other");
        for _ in 0..3 {
            s.pass(&mut f, &mut w);
        }
        assert_eq!(w.tree().get("other"), None, "{code}: a plain removal goes");
        assert!(w.tree().contains_key("notes.tmp"), "{code}");
        // Once the new name is stored the old one goes.
        w.fail = None;
        assert_eq!(s.sync(&mut f, &mut w, None).0, Ok(()), "{code}");
        assert_eq!(w.tree(), f.kept(), "{code}");
        assert!(f.moved.is_empty(), "{code}");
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
struct Late {
    w: Wire,
    delay: usize,
    held: Option<(Reply, usize)>,
    sends: usize,
    polls: usize,
    /// Requests the client waited for (`call`).
    calls: usize,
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
    (s, f, Late { w, delay, held: None, sends: 0, polls: 0, calls: 0 })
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
