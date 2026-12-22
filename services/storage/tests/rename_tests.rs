//! What two apps do to their files under /data, at random, with the power cut
//! after every request to the volume: the runtime's fs.rs and writeback.rs
//! against the real server, as in fs_tests.rs. After a cut
//!   - every file is one version of one file, whole, under a name that file had,
//!     and no older version than it had when it was given that name;
//!   - what a sync said is stored is there, that version or a later one, under
//!     the name it had then or a later one, until its app removes it;
//!   - so is what an earlier cut would have left;
//!   - a name that was stored and never went away is there: a file saved by a
//!     rename over the old one is the old one or the new one.
//! And a sync fails for an app only when that app is over its share, and after
//! one that did not, `stored` says of no name what the volume does not have
//! there. In half of the runs files have the same few contents again and again
//! (`Model::alike`): then a file is any that has its bytes, and only a sync says
//! what is on the volume.
use crate::fs::Fs;
use crate::testdisk::*;
use crate::vfs_tests::{disk, Client};
use crate::writeback::proto::*;
use crate::writeback::*;
use crate::writeback_tests::{Late, Wire};
use std::collections::{BTreeMap, BTreeSet, HashMap};

type Tree = BTreeMap<String, Option<Vec<u8>>>;

/// `Fs` as the file bridge has it: a large file's bytes are on the volume
/// only, once they are stored (data.rs).
struct Bridge(Fs);
impl View for Bridge {
    fn changed(&self) -> &BTreeSet<String> {
        &self.0.changed
    }
    fn set_changed(&mut self, path: &str, on: bool) {
        self.0.set_changed(path, on);
    }
    fn contents(&self, path: &str) -> Option<&[u8]> {
        self.0.contents(path)
    }
    fn is_dir(&self, path: &str) -> bool {
        self.0.is_dir(path)
    }
    fn mtime(&self, path: &str) -> u32 {
        View::mtime(&self.0, path)
    }
    fn stored(&self, path: &str) -> Option<&[u8]> {
        View::stored(&self.0, path)
    }
    fn unlinked(&mut self) -> BTreeSet<String> {
        View::unlinked(&mut self.0)
    }
    fn may_rename(&self, from: &str, to: &str) -> Result<(), i32> {
        self.0.may_rename(from, to)
    }
    fn rename(&mut self, from: &str, to: &str) {
        self.0.rename_here(from, to).unwrap();
    }
    fn set_stored(&mut self, path: &str, data: Option<Vec<u8>>) {
        View::set_stored(&mut self.0, path, data);
    }
    fn loaded(&mut self, path: &str, file: Option<Vec<u8>>, mtime: u32) {
        View::loaded(&mut self.0, path, file, mtime);
    }
    fn loaded_remote(&mut self, path: &str, size: u64, mtime: u32) {
        self.0.loaded_remote(path, size, mtime);
    }
    fn away(&self, path: &str) -> bool {
        self.0.remote_size(path).is_some()
    }
    fn evict_clean(&mut self, path: &str) {
        self.0.evict_clean(path);
    }
}

/// The volume after each request that changes it: as it is (`live`), and as a
/// cut then leaves it (`left`: as at the last commit, which a flush ends).
struct Cuts {
    p: Late,
    dev: TestDisk,
    live: Tree,
    left: Tree,
    seen: Vec<(String, Option<Tree>, Option<Tree>)>,
}
impl Cuts {
    fn look(&mut self, r: &Req, path: &[u8], data: &[u8]) {
        if matches!(r.op, HELLO | LIST | READ | STAT | STATFS) {
            return;
        }
        let what = format!("op {} {} {}", r.op, String::from_utf8_lossy(path), String::from_utf8_lossy(second(r.op, data).0));
        let log = std::mem::take(&mut self.dev.0.borrow_mut().log);
        let flushed = log.iter().any(|op| matches!(op, Op::Flush));
        if flushed {
            self.left = Client::open(&TestDisk::from_image(self.dev.image())).unwrap().tree();
        }
        let shows = r.op != COMMIT && (r.op != PUT || r.flags & LAST != 0);
        if shows {
            self.live = self.p.w.tree();
        }
        self.seen.push((what, shows.then(|| self.live.clone()), flushed.then(|| self.left.clone())));
    }
}
impl Port for Cuts {
    fn call(&mut self, r: &Req, path: &[u8], data: &[u8]) -> Reply {
        let reply = self.p.call(r, path, data);
        self.look(r, path, data);
        reply
    }
    fn data(&self) -> &[u8] {
        self.p.data()
    }
    fn send(&mut self, r: &Req, path: &[u8], data: &[u8]) -> bool {
        let sent = self.p.send(r, path, data);
        self.look(r, path, data);
        sent
    }
    fn answer(&mut self) -> Option<Reply> {
        self.p.answer()
    }
    fn finish(&mut self) -> Reply {
        self.p.finish()
    }
}

/// Which version of a file is under which of its names, both counted from 0.
type At = (usize, usize);
#[derive(Default)]
struct File {
    names: Vec<String>,
    /// The version it had when it was given that name: no older one is to be
    /// seen there (its folder's rename may bring an older one along).
    first: Vec<usize>,
    /// Names it had, with their folder's later names: where the volume may
    /// have it once it is removed, or while it cannot be stored (its folder
    /// does not wait for it). A folder that takes the name of a removed file
    /// does not take the file along to its next one.
    passed: BTreeSet<String>,
    versions: Vec<Vec<u8>>,
    gone: bool,
    /// The latest seen on the volume, and after a cut.
    live: Option<At>,
    kept: Option<At>,
}
impl File {
    fn now(&self) -> At {
        (self.names.len() - 1, self.versions.len() - 1)
    }
}
/// What the apps did.
#[derive(Default)]
struct Model {
    files: Vec<File>,
    /// What is in every version of every file.
    known: HashMap<Vec<u8>, Vec<At>>,
    /// Files may have the same bytes.
    alike: bool,
    /// The names now (as the volume has them): a file, or a folder.
    now: BTreeMap<String, Option<usize>>,
    /// Names of files that were stored and never went away since.
    steady: BTreeSet<String>,
    /// Some saves of these apps' files failed.
    failing: [bool; 2],
}
fn inside(p: &str, scope: &str) -> bool {
    p == scope || p.strip_prefix(scope).is_some_and(|rest| rest.starts_with('/'))
}
impl Model {
    fn data(&self, path: &str) -> Option<&Vec<u8>> {
        self.files[(*self.now.get(path)?)?].versions.last()
    }
    fn write(&mut self, path: &str, data: Vec<u8>) {
        let f = match self.now.get(path) {
            Some(f) => f.unwrap(),
            None => {
                self.files.push(File { names: vec![path.into()], first: vec![0], ..File::default() });
                self.now.insert(path.into(), Some(self.files.len() - 1));
                self.files.len() - 1
            }
        };
        self.known.entry(data.clone()).or_default().push((f, self.files[f].versions.len()));
        self.files[f].versions.push(data);
    }
    fn remove(&mut self, path: &str) {
        if let Some(Some(f)) = self.now.remove(path) {
            self.files[f].gone = true;
        }
        self.steady.remove(path);
    }
    fn rename(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        let same = self.steady.contains(to) && matches!(self.now[from], Some(_));
        self.remove(to);
        if same {
            self.steady.insert(to.into());
        }
        let dir = self.now[from].is_none();
        for f in &mut self.files {
            let new = |p: &String| (inside(p, from) && !(dir && p == from)).then(|| format!("{to}{}", &p[from.len()..]));
            f.passed = f.names.iter().chain(&f.passed).filter_map(new).chain(f.passed.iter().cloned()).collect();
        }
        for old in self.now.keys().filter(|p| inside(p, from)).cloned().collect::<Vec<_>>() {
            let new = format!("{to}{}", &old[from.len()..]);
            let f = self.now.remove(&old).unwrap();
            if let Some(f) = f {
                let f = &mut self.files[f];
                // It may have had that name in the folder before, and been away since.
                let first = f.names.iter().zip(&f.first).filter(|n| *n.0 == old).map(|n| *n.1).min();
                f.names.push(new.clone());
                f.first.push(if old == from { f.versions.len() - 1 } else { first.unwrap() });
            }
            self.now.insert(new, f);
            self.steady.remove(&old);
        }
    }
    fn tree(&self, scope: Option<&str>) -> Tree {
        let mine = self.now.keys().filter(|p| scope.is_none_or(|s| inside(p, s)));
        mine.map(|p| (p.clone(), self.data(p).cloned())).collect()
    }
    /// Is what the volume holds what it may hold?
    fn check(&mut self, t: &Tree, cut: bool) -> Result<(), String> {
        let mut there: BTreeMap<usize, Vec<(&String, usize)>> = BTreeMap::new();
        for (p, data) in t {
            let Some(data) = data else { continue };
            let known = self.known.get(data).ok_or_else(|| format!("{p} holds {} bytes that were no file", data.len()))?;
            let failing = self.failing[p.starts_with(APPS[1]) as usize];
            let may = |&(f, version): &At| {
                let file = &self.files[f];
                let had = file.names.iter().zip(&file.first).any(|(n, first)| n == p && version >= *first);
                had || ((file.gone || failing) && file.passed.contains(p))
            };
            if !known.iter().any(may) {
                let (f, version) = known[0];
                return Err(format!("{p} holds version {version} of the file of {:?}, {:?}", self.files[f].names, self.files[f].first));
            }
            for &(f, version) in known.iter().filter(|at| may(at)) {
                there.entry(f).or_default().push((p, version));
            }
        }
        for (k, f) in self.files.iter_mut().enumerate().filter(|f| !f.1.gone) {
            let had = if cut { &mut f.kept } else { &mut f.live };
            let (n, v) = had.unwrap_or((0, 0));
            // The first name from that one on that fits: it may have had one twice.
            let all = there.get(&k).into_iter().flatten().filter(|p| p.1 >= v);
            let found = all.filter_map(|(p, version)| Some((*version, n + f.names[n..].iter().position(|n| n == *p).or(f.passed.contains(*p).then_some(0))?))).max();
            if had.is_some() && found.is_none() {
                return Err(format!("the file of {:?} was there as {had:?} and is {:?}", f.names, there.get(&k)));
            }
            if !self.alike {
                *had = found.map(|(version, name)| (name, version));
            }
        }
        if let Some(p) = self.steady.iter().find(|p| cut && !matches!(t.get(*p), Some(Some(_)))) {
            return Err(format!("{p} went away for a moment"));
        }
        Ok(())
    }
}

const APPS: [&str; 2] = ["notes", "weather"];
struct World {
    rng: Rng,
    s: Saver,
    fs: Bridge,
    p: Cuts,
    m: Model,
    /// The blocks each app may have.
    share: usize,
    /// The most app 0 had on the volume since a sync was asked for.
    most: usize,
    /// An app's fsync that is not answered yet, and its scope now.
    want: Option<(u32, Option<String>)>,
    done: Vec<String>,
    /// Bytes no file had before.
    serial: usize,
}
fn blocks(t: &Tree, app: usize) -> usize {
    let mine = t.iter().filter(|(p, _)| p.starts_with(APPS[app]));
    mine.map(|(_, d)| d.as_ref().map_or(1, |d| d.len().div_ceil(4096) + (d.len() > 40_000) as usize)).sum()
}
impl World {
    fn new(seed: u64, alike: bool) -> World {
        let dev = disk(512);
        let (mut s, mut fs, w) = (Saver::new(), Bridge(Fs::new(&[])), Wire::new(&dev));
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        dev.0.borrow_mut().recording = true;
        let mut p = Cuts { p: Late::new(w, rng.below(3) as usize), live: Tree::new(), left: Tree::new(), dev, seen: vec![] };
        s.load_lazy(&mut fs, &mut p).unwrap();
        let share = p.p.w.c.call(STATFS, 0, 0, 0, "", "", APPS[0], &[]).unwrap().1;
        let share = le32(&share, 20) as usize;
        World { rng, s, fs, p, m: Model { alike, ..Model::default() }, share, most: 0, want: None, done: vec![], serial: 0 }
    }
    fn fail(&self, why: &str) -> ! {
        panic!("{why}\n{}", self.done.join("\n"));
    }
    /// Every state the volume was in since the last look.
    fn look(&mut self) {
        for (what, live, left) in std::mem::take(&mut self.p.seen) {
            self.done.push(format!("        {what}"));
            self.most = self.most.max(live.as_ref().map_or(0, |t| blocks(t, 0)));
            for (t, cut) in [(live.as_ref(), false), (left.as_ref(), true)] {
                if let Some(Err(e)) = t.map(|t| self.m.check(t, cut)) {
                    let show = |t: &Tree| t.iter().map(|(p, d)| (p.clone(), d.as_ref().map(|d| (self.m.known.get(d).and_then(|k| k.last()), d.len())))).collect::<Vec<_>>();
                    self.fail(&format!("{} {e}\nvolume {:?}\nfiles {:?}", if cut { "after a cut:" } else { "on the volume:" }, show(t.unwrap()), show(&self.m.tree(None))));
                }
            }
        }
    }
    /// A sync of `scope` said `r`.
    fn synced(&mut self, scope: Option<&str>, r: Result<(), Why>) {
        self.look();
        self.done.push(format!("    sync {scope:?} {r:?}"));
        if r.is_err() {
            // Room for all there is, and beside it for all there was. (A smaller
            // file in the place of a larger one makes room for the next sync.)
            let app = scope.map_or(0, |s| s.starts_with(APPS[1]) as usize);
            let need = blocks(&self.m.tree(None), 0) + self.most + 4;
            if r == Err(Why::Later) || (self.m.failing[app] && r == Err(Why::Io)) || (r == Err(Why::Quota) && need > self.share && (app == 0)) {
                return;
            }
            self.fail(&format!("{r:?} with {need} of {} blocks in use", self.share));
        }
        let mut left = self.p.left.clone();
        left.retain(|p, _| scope.is_none_or(|s| inside(p, s)));
        let now = self.m.tree(scope);
        if left != now {
            let names = |t: &Tree| t.iter().map(|(p, d)| format!("{p} {:?}", d.as_ref().map(Vec::len))).collect::<Vec<_>>();
            self.fail(&format!("synced {scope:?}: a cut leaves {:?} of {:?}", names(&left), names(&now)));
        }
        let known = |(p, d): (&String, &Vec<u8>)| left.get(&p[6..]) == Some(&Some(d.clone()));
        if let Some((p, _)) = self.fs.0.stored.iter().find(|s| scope.is_none() && !known(*s)) {
            self.fail(&format!("{p} is said to be stored as it is not"));
        }
        for (p, f) in self.m.now.iter().filter(|(p, _)| scope.is_none_or(|s| inside(p, s))) {
            if let Some(f) = *f {
                let f = &mut self.m.files[f];
                (f.kept, f.live) = (Some(f.now()), Some(f.now()));
                self.m.steady.insert(p.clone());
            }
        }
    }
    fn answered(&mut self) {
        let Some((id, scope)) = self.want.take() else { return };
        match self.s.take_answer(id) {
            Some((r, _)) => self.synced(scope.as_deref(), r),
            None => self.want = Some((id, scope)),
        }
    }
    fn pass(&mut self) {
        self.s.pass(&mut self.fs, &mut self.p);
        self.look();
        self.answered();
    }
    fn path(&mut self, app: usize) -> String {
        let base = APPS[app];
        let part = |r: &mut Rng| ["a", "b", "c"][r.below(3) as usize];
        match self.rng.below(8) {
            0 | 1 => format!("{base}.{}", part(&mut self.rng)),
            2..=5 => format!("{base}/{}", part(&mut self.rng)),
            6 => format!("{base}/{}/{}", part(&mut self.rng), part(&mut self.rng)),
            _ => format!("{base}/{}/{}/{}", part(&mut self.rng), part(&mut self.rng), part(&mut self.rng)),
        }
    }
    /// A name that is there (any but the app's own folder), or none.
    fn some(&mut self, app: usize) -> Option<String> {
        let all: Vec<_> = self.m.now.keys().filter(|p| p.starts_with(APPS[app]) && *p != APPS[app]).cloned().collect();
        (!all.is_empty()).then(|| all[self.rng.below(all.len() as u64) as usize].clone())
    }
    /// `size` bytes that are in no other file, and in no other place of one; or
    /// one of a few contents.
    fn fresh(&mut self, size: usize) -> Vec<u8> {
        if self.m.alike {
            let of = [&[40, 3000][..], &[70_000]][(size > 40_000) as usize];
            return vec![b'A' + self.rng.below(2) as u8; if size > 80_000 { size } else { of[self.rng.below(of.len() as u64) as usize] }];
        }
        self.serial += 1;
        let mut out = Vec::with_capacity(size + 16);
        while out.len() < size {
            out.extend_from_slice(format!("{}:{};", self.serial, out.len()).as_bytes());
        }
        out
    }
    fn write(&mut self, path: &str, size: usize, append: bool) {
        let data = self.fresh(size);
        self.put(path, data, append);
    }
    fn put(&mut self, path: &str, mut data: Vec<u8>, append: bool) {
        let full = format!("/data/{path}");
        if append {
            // As data.rs `materialize`: what is on the volume only comes in first.
            if let Some(size) = self.fs.0.remote_size(&full) {
                let bytes = self.read(path, size as usize);
                self.fs.0.set_resident(&full, bytes);
            }
            data = [&self.m.data(path).unwrap()[..], &data].concat();
        }
        self.done.push(format!("write {path} {} {append}", data.len()));
        let may = self.may_write(path);
        let file = self.fs.0.writable(&full, true, !append, 7);
        assert_eq!(file.is_some(), may, "{path}");
        let Some(file) = file else { return };
        *file = data.clone();
        self.m.write(path, data);
        self.m.failing[0] |= blocks(&self.m.tree(None), 0) + blocks(&self.p.live, 0) + 4 > self.share;
    }
    fn may_write(&self, path: &str) -> bool {
        let above = path.rsplit_once('/').map_or(true, |(dir, _)| self.m.now.get(dir) == Some(&None));
        above && self.m.now.get(path) != Some(&None)
    }
    fn read(&mut self, path: &str, size: usize) -> Vec<u8> {
        let mut data = Vec::new();
        while data.len() < size {
            match self.s.read_chunk(&mut self.fs, &mut self.p, &format!("/data/{path}"), data.len() as u64, DATA_MAX) {
                Ok(part) if !part.is_empty() => data.extend_from_slice(&part),
                r => self.fail(&format!("{path} cannot be read at {}: {:?}", data.len(), r.map(|_| ()))),
            }
        }
        self.look();
        self.answered(); // it may have been heard on the way
        if Some(&data) != self.m.data(path) {
            self.fail(&format!("{path} is read as another file"));
        }
        data
    }
    fn mkdir(&mut self, path: &str) {
        self.done.push(format!("mkdir {path}"));
        if self.fs.0.mkdir(&format!("/data/{path}")).is_ok() {
            self.m.now.insert(path.into(), None);
        }
    }
    fn rename(&mut self, from: &str, to: &str) {
        let r = self.s.rename(&mut self.fs, &mut self.p, &format!("/data/{from}"), &format!("/data/{to}"));
        self.look();
        self.answered();
        self.done.push(format!("mv {from} {to} {r:?}"));
        if r.is_ok() {
            self.m.rename(from, to);
            if let Some((_, Some(scope))) = &mut self.want {
                if inside(scope, from) {
                    *scope = format!("{to}{}", &scope[from.len()..]);
                }
            }
        }
    }
    fn remove(&mut self, path: &str) {
        for p in self.m.now.keys().rev().filter(|p| inside(p, path)).cloned().collect::<Vec<_>>() {
            self.done.push(format!("rm {p}"));
            self.fs.0.unlink(&format!("/data/{p}"), self.m.now[&p].is_none()).unwrap();
            self.m.remove(&p);
        }
    }
    /// What was there, removed since, is made again: the same names, and
    /// the same bytes if files may have those.
    fn again(&mut self, was: Tree) {
        for (p, data) in was {
            match data {
                None => self.mkdir(&p),
                Some(d) if self.m.alike => self.put(&p, d, false),
                Some(d) => self.write(&p, d.len(), false),
            }
        }
    }
    /// Nothing, some passes, or a sync.
    fn meanwhile(&mut self, scope: &str) {
        match self.rng.below(4) {
            0 => {}
            1 => self.sync(None),
            2 => self.sync(Some(scope.into())),
            _ => (0..1 + self.rng.below(4)).for_each(|_| self.pass()),
        }
    }
    fn sync(&mut self, scope: Option<String>) {
        let full = scope.as_ref().map(|p| format!("/data/{p}"));
        if self.want.is_none() {
            self.most = blocks(&self.p.live, 0);
        }
        if self.want.is_none() && self.rng.below(2) == 0 {
            self.serial += 1;
            let id = self.serial as u32;
            self.done.push(format!("want {scope:?}"));
            match self.s.want(&mut self.fs, id, full.as_deref()) {
                Some((r, _)) => self.synced(scope.as_deref(), r),
                None => self.want = Some((id, scope)),
            }
        } else {
            let r = self.s.sync(&mut self.fs, &mut self.p, full.as_deref()).0;
            self.synced(scope.as_deref(), r);
        }
        self.answered();
    }
    /// One thing an app does. App 0 is over its share at times, app 1 never.
    fn step(&mut self) {
        let app = self.rng.below(2) as usize;
        let (a, b) = (self.path(app), self.path(app));
        let one = self.some(app);
        match (self.rng.below(28), one) {
            (0..=1, _) => self.mkdir(&a),
            (2..=6, _) => {
                let size = match self.rng.below(12) {
                    0..=8 => 1 + self.rng.below(5000) as usize,
                    9 | 10 => 50_000 + self.rng.below(30_000) as usize,
                    _ if app == 0 => self.share * 4096 * 2 / 5,
                    _ => 30_000,
                };
                if blocks(&self.m.tree(None), 1) < self.share / 3 || app == 0 {
                    self.write(&a, size, false);
                }
            }
            (7, Some(p)) if self.may_write(&p) && blocks(&self.m.tree(None), app) < self.share / 3 => {
                let size = 1 + self.rng.below(3000) as usize;
                self.write(&p, size, true);
            }
            (8..=12, Some(p)) => self.rename(&p, &a),
            // Two names swap by a third, or a chain.
            (13, Some(p)) if !self.m.now.contains_key(&a) => {
                for (from, to) in [(&p, &a), (&b, &p), (&a, &b)] {
                    self.rename(from, to);
                }
            }
            (14, Some(p)) => {
                self.rename(&p, &a);
                self.rename(&a, &b);
            }
            // A file under the name of what just moved, and stored.
            (15, Some(p)) => {
                self.rename(&p, &a);
                self.write(&p, 40, false);
                self.sync(Some(p));
            }
            (16, Some(p)) => self.remove(&p),
            (17, Some(p)) => {
                if let Some(size) = self.fs.0.remote_size(&format!("/data/{p}")) {
                    self.read(&p, size as usize);
                }
            }
            // Moved, removed, and made again.
            (20..=21, Some(p)) => {
                self.rename(&p, &a);
                if self.rng.below(2) == 0 {
                    self.meanwhile(&a);
                }
                let was = self.m.tree(Some(&a));
                self.remove(&a);
                self.again(was);
                self.sync(Some(a).filter(|a| self.m.now.contains_key(a)));
            }
            // A folder in the place of a file or the other way round, and back.
            (22..=23, Some(p)) => {
                let was = self.m.tree(Some(&p));
                self.remove(&p);
                if was[&p].is_some() {
                    self.mkdir(&p);
                    let inside = format!("{p}/a");
                    match self.rng.below(3) {
                        0 => self.mkdir(&inside),
                        1 => self.write(&inside, 30, false),
                        _ => {}
                    }
                    if self.rng.below(3) == 0 {
                        self.rename(&p, &a);
                    }
                    self.meanwhile(&inside);
                } else {
                    self.write(&p, 40, false);
                    self.meanwhile(&p);
                }
                if self.rng.below(3) > 0 {
                    self.remove(&p);
                    self.again(was);
                    self.sync(Some(p));
                }
            }
            (18, scope) => self.sync(scope),
            (19, _) if self.rng.below(3) == 0 => self.sync(None),
            (_, _) => {
                for _ in 0..1 + self.rng.below(6) {
                    self.pass();
                }
            }
        }
        self.look();
    }
    fn run(mut self, steps: usize, faults: bool) -> usize {
        for app in APPS {
            self.mkdir(app);
        }
        self.sync(None);
        for _ in 0..steps {
            if faults && self.rng.below(12) == 0 {
                let op = [PUT, RENAME, REMOVE, MKDIR, COMMIT, STAT][self.rng.below(6) as usize];
                self.p.p.w.fail = Some((op, 1 + self.rng.below(2) as usize, self.rng.below(2) == 0));
                self.m.failing = [true; 2];
                self.done.push(format!("Storage fails {:?}", self.p.p.w.fail));
            }
            self.step();
        }
        // Storage is well and there is room: the volume comes to hold all of it.
        self.p.p.w.fail = None;
        for p in self.m.now.keys().cloned().collect::<Vec<_>>() {
            if self.m.data(&p).is_some_and(|d| d.len() > 60_000) {
                self.remove(&p);
            }
        }
        for _ in 0..5000 {
            if self.fs.changed().is_empty() && !self.s.busy() {
                break;
            }
            self.pass();
        }
        let r = self.s.sync(&mut self.fs, &mut self.p, None).0;
        self.synced(None, r);
        if r.is_err() || self.p.p.w.tree() != self.m.tree(None) {
            self.fail(&format!("not all is stored at last: {r:?}"));
        }
        self.p.p.w.c.fsck();
        self.done.len()
    }
}

/// Seeds: few by default, more with STORAGE_RENAME_SEEDS.
#[test]
fn whatever_two_apps_do_a_cut_leaves_each_stored_file_whole_under_a_name_it_had() {
    let seeds: u64 = std::env::var("STORAGE_RENAME_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
    let next = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|t| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(4) {
            t.spawn(|| loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if seed >= seeds {
                    return;
                }
                let r = std::panic::catch_unwind(|| World::new(seed + 1, seed % 2 == 1).run(if seed % 8 > 5 { 300 } else { 50 }, seed % 3 == 2));
                assert!(r.is_ok(), "seed {seed}");
            });
        }
    });
}

/// A large file written to again while its last version waits for a commit: the
/// commit another file's fsync asks for lets go of no bytes that are being sent.
#[test]
fn a_commit_keeps_the_bytes_of_a_file_that_is_being_sent() {
    let dev = disk(512);
    let (mut s, mut fs, mut p) = (Saver::new(), Bridge(Fs::new(&[])), Late::new(Wire::new(&dev), 0));
    s.load_lazy(&mut fs, &mut p).unwrap();
    let data = |k: u8| vec![k; KEEP + 5000];
    for (name, data) in [("n.a", b"small".to_vec()), ("n.big", data(1)), ("n.z", b"last".to_vec())] {
        *fs.0.writable(&format!("/data/{name}"), true, true, 1).unwrap() = data;
    }
    while p.w.tree().get("n.big").is_none() {
        s.pass(&mut fs, &mut p);
    }
    *fs.0.writable("/data/n.big", true, true, 1).unwrap() = data(2);
    s.pass(&mut fs, &mut p); // the first of its two pieces
    assert_eq!(s.sync(&mut fs, &mut p, Some("/data/n.a")).0, Ok(()));
    assert_eq!(s.sync(&mut fs, &mut p, None).0, Ok(()));
    assert_eq!(fs.0.remote_size("/data/n.big"), Some(data(2).len() as u64), "only now");
    let left = || Client::open(&TestDisk::from_image(dev.image())).unwrap().tree();
    let kept = left();
    assert!(kept["n.big"] == Some(data(2)) && kept.len() == 3);
    // Renamed, and only the answer lost: it is read where it is now.
    p.w.fail = Some((RENAME, 1, true));
    s.rename(&mut fs, &mut p, "/data/n.big", "/data/n.b").unwrap();
    s.pass(&mut fs, &mut p);
    s.pass(&mut fs, &mut p);
    assert!(p.w.tree().contains_key("n.b"));
    assert_eq!(s.read_chunk(&mut fs, &mut p, "/data/n.b", 7, 3), Ok(vec![2; 3]));
    // Neither that rename nor a removal whose answer is lost is said to be
    // stored before it is committed.
    assert_eq!(s.sync(&mut fs, &mut p, None).0, Ok(()));
    assert_eq!(left().keys().collect::<Vec<_>>(), ["n.a", "n.b", "n.z"]);
    fs.0.unlink("/data/n.a", false).unwrap();
    p.w.fail = Some((REMOVE, 1, true));
    assert_eq!(s.sync(&mut fs, &mut p, None).0, Err(Why::Io));
    assert_eq!(s.sync(&mut fs, &mut p, None).0, Ok(()));
    assert_eq!(left().keys().collect::<Vec<_>>(), ["n.b", "n.z"]);
}
