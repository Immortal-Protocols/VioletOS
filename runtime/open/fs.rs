//! The file system open apps see: a read-only image (a cpio "newc" archive
//! built on the Mac, holding /apps, /bin and /lib) under a writable in-memory
//! layer. Writing to an image file copies it up; deleting one hides it.
//!
//! /data is the part of the layer that is kept: data.rs loads it from the
//! Storage service's filesystem at start and writes back every path noted in
//! `changed` (files, folders and removals, at any depth). The rest of the
//! layer (/tmp, copies of image files) lasts until the restart.
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

pub const S_IFMT: u32 = 0o170000;
pub const S_IFDIR: u32 = 0o040000;
pub const S_IFREG: u32 = 0o100000;
pub const S_IFCHR: u32 = 0o020000;
pub const S_IFLNK: u32 = 0o120000;

pub struct ImageEntry {
    pub mode: u32,
    pub data: &'static [u8],
    pub mtime: u32,
}

pub struct Layer {
    pub data: Vec<u8>,
    pub mode: u32,
    pub mtime: u32,
    /// When `Some(n)`, the file's `n` bytes live on Storage (VioletFS) and are
    /// not resident in `data`; `stat` reports `n` and reads stream from Storage.
    pub remote_size: Option<u64>,
    /// Its mode and time are not on the volume (writeback.rs `View::touched`).
    pub touched: bool,
}

/// The permission bits of a file or folder nobody gave any: the runtime's own.
/// The policy shows a name below /data to its owner alone, and programs that
/// keep keys refuse a folder that others could read.
fn usual(path: &str, dir: bool) -> u32 {
    let bits = if dir { 0o755 } else { 0o644 };
    if path.starts_with("/data/") { bits & !0o077 } else { bits }
}

#[derive(Clone, Copy)]
pub struct BundleBacking {
    /// First 512-byte sector of the bundle inside the app store extent.
    pub first_sector: u32,
    /// Byte offset of this file from the start of the bundle (4 KiB aligned for non-empty files).
    pub offset: u32,
    /// Exact byte length of this file.
    pub len: u32,
    pub mode: u32,
}

pub struct Fs {
    image: BTreeMap<String, ImageEntry>,
    layer: BTreeMap<String, Layer>,
    /// Demand-paged read-only files from installed VBDL1 app bundles (`/apps/<name>/...`),
    /// kept sorted by path for binary search without extra BTreeMap monomorphizations.
    bundles: Vec<(String, BundleBacking)>,
    /// Maps `/apps/<name>` to `/apps/<name>/<entrypoint>` for installed bundles.
    bundle_entries: Vec<(String, String)>,
    hidden: BTreeSet<String>,
    /// Paths under /data written, made or removed since the last save.
    pub changed: BTreeSet<String>,
    /// What Storage holds for each small file in /data (once the renames so
    /// far are sent), to write only what differs.
    pub stored: BTreeMap<String, Vec<u8>>,
    /// Names under /data whose file or folder was removed since the write-back
    /// last asked: what it was to store for them is not wanted any more.
    pub unlinked: BTreeSet<String>,
    /// Every directory, from the image, the layer and the parents of files,
    /// with its permission bits.
    dirs: BTreeMap<String, u32>,
}

#[derive(Clone, Copy)]
pub struct Stat {
    pub mode: u32,
    pub size: u64,
    pub mtime: u32,
    pub inode: u64,
    /// The numbers programs know a device by (st_rdev); 0: none.
    pub rdev: u32,
}

fn hex(b: &[u8]) -> Option<u32> {
    let mut v = 0u32;
    for &c in b {
        v = v << 4 | (c as char).to_digit(16)?;
    }
    Some(v)
}
const ENAMETOOLONG: i32 = -36;
const EXDEV: i32 = -18;
const EINVAL: i32 = -22;
const ENOSPC: i32 = -28;
/// A copy of `data`; None if the heap has no room for it.
pub fn copied(data: &[u8]) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    v.try_reserve_exact(data.len()).ok()?;
    v.extend_from_slice(data);
    Some(v)
}
const EROFS: i32 = -30;
/// In a mode on the volume: the file or folder was given it (no bit of
/// Linux's that has a meaning there: nobody is anybody else on the phone).
const KEPT: u32 = 0o1000;
/// Can Storage's filesystem hold the name? Under /data a part of a path is
/// at most 255 bytes and the path below /data at most 1024; a new name that
/// is not is refused when it is made, so that every file in /data is kept.
fn keepable(path: &str) -> bool {
    match path.strip_prefix("/data/") {
        Some(rest) => rest.len() <= 1024 && rest.split('/').all(|part| part.len() <= 255),
        None => true,
    }
}
/// Put a path under /data (one that is kept) into `set`.
#[inline(never)]
fn note(set: &mut BTreeSet<String>, path: &str) {
    if path.starts_with("/data/") {
        set.insert(String::from(path));
    }
}
fn parent(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}
/// The device number of a node that is always there: Linux's, or 0 for the phone's own. None: no such node.
fn device(path: &str) -> Option<u32> {
    let (major, minor) = match path {
        "/dev/null" => (1, 3),
        "/dev/random" => (1, 8),
        "/dev/urandom" => (1, 9),
        "/dev/tty" => (5, 0),
        "/dev/ptmx" => (5, 2),
        _ => return path.starts_with("/dev/violet/").then_some(0),
    };
    Some(major << 8 | minor)
}
pub fn inode(path: &str) -> u64 {
    // FNV-1a: stable, so tools that compare inodes see one file per path.
    let mut h = 0xcbf29ce484222325u64;
    for b in path.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    h | 1
}

/// Make `path` absolute and drop ".", ".." and repeated slashes.
pub fn normalize(cwd: &str, path: &str) -> String {
    let mut out = String::new();
    // A relative path goes on from the current directory.
    let before = if path.starts_with('/') { "" } else { cwd };
    for part in before.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => out.truncate(out.rfind('/').unwrap_or(0)),
            p => {
                out.push('/');
                out.push_str(p);
            }
        }
    }
    if out.is_empty() {
        out.push('/');
    }
    out
}

impl Fs {
    pub fn new(image: &'static [u8]) -> Fs {
        let mut fs = Fs {
            image: BTreeMap::new(),
            layer: BTreeMap::new(),
            bundles: Vec::new(),
            bundle_entries: Vec::new(),
            hidden: BTreeSet::new(),
            changed: BTreeSet::new(),
            stored: BTreeMap::new(),
            unlinked: BTreeSet::new(),
            dirs: BTreeMap::new(),
        };
        for d in ["/", "/apps", "/bin", "/lib", "/tmp", "/data", "/dev", "/dev/dri", "/dev/pts", "/dev/violet", "/proc", "/proc/self", "/proc/self/fd", "/proc/self/task"] {
            fs.dirs.insert(String::from(d), if d == "/tmp" { 0o1777 } else { 0o755 });
        }
        fs.add_archive(image, |_| true);
        fs
    }
    /// Add the files of a cpio "newc" archive to the image layer, those whose
    /// path `keep` accepts (an installed package may only add to /bin and /lib).
    /// Returns how many files were added.
    pub fn add_archive(&mut self, image: &'static [u8], keep: impl Fn(&str) -> bool) -> usize {
        let mut added = 0;
        let mut at = 0usize;
        while at + 110 <= image.len() && &image[at..at + 6] == b"070701" {
            let field = |i: usize| hex(&image[at + 6 + i * 8..at + 14 + i * 8]);
            let (Some(mode), Some(mtime), Some(size), Some(namesize)) =
                (field(1), field(5), field(6), field(11))
            else {
                break;
            };
            let name_start = at + 110;
            let name_end = name_start + namesize as usize;
            if name_end > image.len() || namesize == 0 {
                break;
            }
            let name = core::str::from_utf8(&image[name_start..name_end - 1]).unwrap_or("");
            let data_start = (name_end + 3) & !3;
            let data_end = data_start + size as usize;
            if data_end > image.len() {
                break;
            }
            at = (data_end + 3) & !3;
            if name == "TRAILER!!!" {
                break;
            }
            let path = normalize("/", name);
            if !keep(&path) {
                continue;
            }
            if mode & S_IFMT == S_IFDIR {
                self.add_dir(&path);
            } else {
                self.add_dir(parent(&path));
                self.hidden.remove(&path);
                self.layer.remove(&path);
                self.image.insert(path, ImageEntry { mode, data: &image[data_start..data_end], mtime });
                added += 1;
            }
        }
        added
    }
    fn add_dir(&mut self, path: &str) {
        let mut p = path;
        while !self.dirs.contains_key(p) {
            self.dirs.insert(String::from(p), usual(p, true));
            p = parent(p);
        }
    }
    pub fn files(&self) -> usize {
        self.image.len()
    }
    /// The file was written since boot rather than shipped in the image.
    pub fn from_layer(&self, path: &str) -> bool {
        self.layer.contains_key(path)
    }
    /// A file as the boot image (or a package) has it, whatever was written
    /// over it since: for what only the image may say (/apps/.manifests).
    pub fn image_contents(&self, path: &str) -> Option<&'static [u8]> {
        self.image.get(path).map(|e| e.data)
    }
    /// True when app `name` is built into the boot `initfs` image (`/apps/<name>`).
    pub fn has_image_app(&self, name: &str) -> bool {
        self.image.keys().any(|k| {
            k.strip_prefix("/apps/")
                .and_then(|rest| rest.strip_prefix(name))
                .is_some_and(|tail| tail.is_empty() || tail.starts_with('/'))
        })
    }
    /// True when `path` exists in the boot `initfs` image and is currently
    /// shadowed by a writable overlay entry in `self.layer`.
    pub fn is_shadowed_image(&self, path: &str) -> bool {
        self.image.contains_key(path) && self.layer.contains_key(path) && !self.hidden.contains(path)
    }
    /// Drop any writable overlay/tombstone for `path` so a built-in `self.image`
    /// entry underneath becomes directly visible again.
    pub fn unshadow(&mut self, path: &str) {
        self.layer.remove(path);
        self.hidden.remove(path);
    }

    /// Take an existing resident writable overlay buffer for `path` without copying.
    pub fn take_layer(&mut self, path: &str) -> Option<Vec<u8>> {
        let l = self.layer.get(path)?;
        if l.mode & S_IFMT == S_IFDIR || l.remote_size.is_some() {
            return None;
        }
        self.layer.remove(path).map(|entry| entry.data)
    }

    /// Replace or create a non-directory writable overlay entry for `path` in O(1) ownership transfer.
    pub fn replace_layer_vec(&mut self, path: &str, data: Vec<u8>) -> bool {
        if !self.dirs.contains_key(parent(path)) || !keepable(path) {
            return false;
        }
        let existing_layer_mode = self.layer.get(path).map(|l| l.mode);
        if let Some(m) = existing_layer_mode {
            if m & S_IFMT == S_IFDIR {
                return false;
            }
        }
        let mode = existing_layer_mode
            .or_else(|| self.image.get(path).map(|e| e.mode))
            .unwrap_or(S_IFREG | 0o755);
        self.hidden.remove(path);
        self.layer.insert(
            String::from(path),
            Layer { data, mode, mtime: 0, remote_size: None, touched: true },
        );
        true
    }

    pub fn stat(&self, path: &str) -> Option<Stat> {
        if let Some(rdev) = device(path) {
            return Some(Stat { mode: S_IFCHR | 0o666, size: 0, mtime: 0, inode: inode(path), rdev });
        }
        if self.hidden.contains(path) {
            return None;
        }
        if let Some(l) = self.layer.get(path) {
            let size = l.remote_size.unwrap_or(l.data.len() as u64);
            return Some(Stat { mode: l.mode, size, mtime: l.mtime, inode: inode(path), rdev: 0 });
        }
        if let Some(e) = self.image.get(path) {
            return Some(Stat { mode: e.mode, size: e.data.len() as u64, mtime: e.mtime, inode: inode(path), rdev: 0 });
        }
        if let Some(b) = self.bundle_backing(path) {
            return Some(Stat { mode: b.mode, size: u64::from(b.len), mtime: 0, inode: inode(path), rdev: 0 });
        }
        if let Some(bits) = self.dirs.get(path) {
            return Some(Stat { mode: S_IFDIR | bits, size: 4096, mtime: 0, inode: inode(path), rdev: 0 });
        }
        None
    }
    /// The bytes of a regular file.
    pub fn contents(&self, path: &str) -> Option<&[u8]> {
        if self.hidden.contains(path) {
            return None;
        }
        if let Some(l) = self.layer.get(path) {
            return Some(&l.data);
        }
        self.image.get(path).map(|e| e.data)
    }
    /// A writable copy of a file, created empty (or copied up from the image).
    pub fn writable(&mut self, path: &str, create: bool, truncate: bool, now: u32) -> Option<&mut Vec<u8>> {
        if !self.layer.contains_key(path) {
            let existing = if self.hidden.contains(path) { None } else { self.image.get(path) };
            let (data, mode) = match existing {
                Some(e) => (if truncate { Vec::new() } else { copied(e.data)? }, e.mode),
                None if create && self.dirs.contains_key(parent(path)) && !self.is_dir(path) && keepable(path) => (Vec::new(), S_IFREG | usual(path, false)),
                None => return None,
            };
            self.hidden.remove(path);
            self.layer.insert(String::from(path), Layer { data, mode, mtime: now, remote_size: None, touched: true });
        }
        let l = self.layer.get_mut(path)?;
        if l.mode & S_IFMT == S_IFDIR {
            return None;
        }
        // A file whose bytes are on the volume only (`loaded_remote`,
        // `evict_clean`) has no bytes here to change: they are brought in
        // first (data.rs `materialize`). Its empty buffer must never be
        // taken for its contents, or the write-back replaces it with nothing.
        if l.remote_size.is_some() && !truncate {
            return None;
        }
        if truncate {
            l.data.clear();
            l.remote_size = None;
        }
        l.mtime = now;
        // To be saved (only a file that is there: a name that was refused
        // is nothing to save or to remove).
        note(&mut self.changed, path);
        Some(&mut l.data)
    }
    pub fn mkdir(&mut self, path: &str) -> Result<(), i32> {
        if self.stat(path).is_some() {
            return Err(super::syscall::EEXIST);
        }
        if !keepable(path) {
            return Err(ENAMETOOLONG);
        }
        if !self.dirs.contains_key(parent(path)) {
            return Err(super::syscall::ENOENT);
        }
        self.hidden.remove(path);
        self.dirs.insert(String::from(path), usual(path, true));
        note(&mut self.changed, path);
        Ok(())
    }
    /// chmod() of a file or a folder, and the time of its last change if one
    /// is given (a folder's is not kept). What the image holds has its own.
    pub fn set_attr(&mut self, path: &str, bits: Option<u32>, mtime: Option<u32>) -> Result<(), i32> {
        let st = self.stat(path).ok_or(super::syscall::ENOENT)?;
        let bits = bits.unwrap_or(st.mode) & 0o7777;
        if let Some(l) = self.layer.get_mut(path) {
            (l.mode, l.mtime, l.touched) = (l.mode & S_IFMT | bits, mtime.unwrap_or(l.mtime), true);
        } else if st.mode & S_IFMT == S_IFDIR {
            self.dirs.insert(String::from(path), bits);
        } else {
            return Err(EROFS);
        }
        note(&mut self.changed, path);
        Ok(())
    }
    /// Is the path a directory (one not removed)?
    pub fn is_dir(&self, path: &str) -> bool {
        self.dirs.contains_key(path) && !self.hidden.contains(path)
    }
    pub fn unlink(&mut self, path: &str, dir: bool) -> Result<(), i32> {
        let st = self.stat(path).ok_or(super::syscall::ENOENT)?;
        let is_dir = st.mode & S_IFMT == S_IFDIR;
        if is_dir != dir {
            return Err(if dir { super::syscall::ENOTDIR } else { super::syscall::EISDIR });
        }
        if dir && !self.list(path).is_empty() {
            return Err(super::syscall::ENOTEMPTY);
        }
        self.layer.remove(path);
        note(&mut self.changed, path);
        note(&mut self.unlinked, path);
        if dir {
            self.dirs.remove(path);
        }
        self.hide(path);
        Ok(())
    }
    /// `path` is removed. Only a name that the image or a bundle still has is
    /// kept: a program that makes and removes files would fill the heap with
    /// the others.
    fn hide(&mut self, path: &str) {
        if self.stat(path).is_some() {
            self.hidden.insert(String::from(path));
        }
    }
    /// Where an open file named `path` is after `from` was renamed to `to`:
    /// the new name for `from` itself or anything under it (a directory),
    /// None for anything else.
    pub fn renamed_path(path: &str, from: &str, to: &str) -> Option<String> {
        if path == from {
            return Some(String::from(to));
        }
        path.strip_prefix(from).filter(|r| r.starts_with('/')).map(|rest| {
            let mut s = String::with_capacity(to.len() + rest.len());
            s.push_str(to);
            s.push_str(rest);
            s
        })
    }

    /// `path`, an open file's or a working directory, after that rename.
    pub fn follow(path: &mut String, from: &str, to: &str) {
        if let Some(p) = Self::renamed_path(path, from, to) {
            *path = p;
        }
    }

    /// renameat2's flags, `taken` saying whether both names are there:
    /// RENAME_NOREPLACE leaves a name that is taken alone. Any other is
    /// refused, and programs then do without it.
    pub fn rename_flags(flags: u32, taken: impl FnOnce() -> bool) -> Result<(), i32> {
        match flags {
            0 => Ok(()),
            1 if taken() => Err(super::syscall::EEXIST),
            1 => Ok(()),
            _ => Err(EINVAL),
        }
    }
    /// Can `from` take the name `to`? The errors of rename(), with nothing changed.
    pub fn may_rename(&self, from: &str, to: &str) -> Result<(), i32> {
        if self.is_dir(from) {
            return if from == to { Ok(()) } else { self.may_move(from, to) };
        }
        if self.contents(from).is_none() {
            return Err(super::syscall::ENOENT);
        }
        if !self.dirs.contains_key(parent(to)) {
            return Err(super::syscall::ENOENT);
        }
        if self.is_dir(to) {
            return Err(super::syscall::EISDIR);
        }
        if !keepable(to) {
            return Err(ENAMETOOLONG);
        }
        Ok(())
    }
    /// The same for a folder: `to` is a name that is free or an empty folder's.
    fn may_move(&self, from: &str, to: &str) -> Result<(), i32> {
        if Self::renamed_path(to, from, to).is_some() {
            return Err(EINVAL); // into itself
        }
        if !self.is_dir(parent(to)) {
            return Err(super::syscall::ENOENT);
        }
        match self.stat(to) {
            Some(st) if st.mode & S_IFMT != S_IFDIR => return Err(super::syscall::ENOTDIR),
            Some(_) if !self.list(to).is_empty() => return Err(super::syscall::ENOTEMPTY),
            _ => {}
        }
        for old in self.below(from).iter().map(String::as_str).chain([from]) {
            // What the image or a bundle holds stays where it is: a program
            // copies the folder then, as between two file systems.
            if !self.layer.contains_key(old) && !self.dirs.contains_key(old) {
                return Err(EXDEV);
            }
            if !Self::renamed_path(old, from, to).is_some_and(|new| keepable(&new)) {
                return Err(ENAMETOOLONG);
            }
        }
        Ok(())
    }
    /// rename() on these files alone: /data's go through data.rs `rename`,
    /// which the write-back hears of (this has only to tell it of a name that
    /// comes to /data or leaves it).
    pub fn rename_here(&mut self, from: &str, to: &str) -> Result<(), i32> {
        self.may_rename(from, to)?;
        if from == to {
            return Ok(());
        }
        if [from, to].iter().all(|p| p.starts_with("/data/")) {
            // What Storage holds moves along; under `to` it will hold only that.
            let inside = |p: &String, of: &str| Self::renamed_path(p, of, "").is_some();
            self.stored.retain(|p, _| !inside(p, to));
            let old: Vec<String> = self.stored.keys().filter(|p| inside(p, from)).cloned().collect();
            for p in old {
                if let (Some(new), Some(data)) = (Self::renamed_path(&p, from, to), self.stored.remove(&p)) {
                    self.stored.insert(new, data);
                }
            }
        } else {
            note(&mut self.unlinked, to);
        }
        if !self.is_dir(from) {
            // Move a file from the layer without copying it (installs are
            // megabytes), with its mode and time.
            let l = match self.layer.remove(from) {
                Some(l) => l,
                None => match self.image.get(from) {
                    Some(e) => Layer { data: copied(e.data).ok_or(ENOSPC)?, mode: e.mode, mtime: e.mtime, remote_size: None, touched: true },
                    None => return Err(super::syscall::ENOENT),
                },
            };
            self.layer.insert(String::from(to), l);
            self.renamed(from, to);
            return Ok(());
        }
        let mut names = self.below(from);
        names.push(String::from(from));
        for old in names {
            let Some(new) = Self::renamed_path(&old, from, to) else { continue };
            if let Some(l) = self.layer.remove(&old) {
                self.layer.insert(new.clone(), l);
            }
            if let Some(bits) = self.dirs.remove(&old) {
                self.dirs.insert(new.clone(), bits);
            }
            self.renamed(&old, &new);
        }
        Ok(())
    }
    /// `old` is `new` now: what is seen, and what the write-back has to know.
    fn renamed(&mut self, old: &str, new: &str) {
        self.hidden.remove(new);
        self.hide(old);
        if !(old.starts_with("/data/") && new.starts_with("/data/")) {
            note(&mut self.changed, old);
            note(&mut self.changed, new);
            note(&mut self.unlinked, old);
        }
    }
    /// Every file and folder in a folder, at any depth.
    pub fn below(&self, dir: &str) -> Vec<String> {
        let bundled = self.bundles.iter().map(|(p, _)| p);
        let all = self.dirs.keys().chain(self.layer.keys()).chain(self.image.keys()).chain(bundled);
        let inside = |p: &&String| p.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/')) && !self.hidden.contains(*p);
        all.filter(inside).cloned().collect::<BTreeSet<_>>().into_iter().collect()
    }
    /// Names directly inside a directory, with whether each is a directory.
    pub fn list(&self, dir: &str) -> Vec<(String, bool)> {
        let mut prefix = String::from(dir);
        if dir != "/" {
            prefix.push('/');
        }
        let mut out: BTreeMap<String, bool> = BTreeMap::new();
        let mut consider = |path: &String, is_dir: bool| {
            if let Some(rest) = path.strip_prefix(prefix.as_str()) {
                if !rest.is_empty() && !rest.contains('/') && !self.hidden.contains(path) {
                    out.insert(String::from(rest), is_dir);
                }
            }
        };
        for p in self.dirs.keys() {
            consider(p, true);
        }
        for p in self.image.keys() {
            consider(p, false);
        }
        for (p, _) in &self.bundles {
            consider(p, false);
        }
        for (p, l) in self.layer.iter() {
            consider(p, l.mode & S_IFMT == S_IFDIR);
        }
        out.into_iter().collect()
    }
    /// If `path` is a disk-backed file whose bytes live on Storage, its byte size.
    pub fn remote_size(&self, path: &str) -> Option<u64> {
        if self.hidden.contains(path) {
            return None;
        }
        self.layer.get(path).and_then(|l| l.remote_size)
    }
    /// Record a disk-backed file at boot without loading its bytes into RAM.
    pub fn loaded_remote(&mut self, path: &str, size: u64, mtime: u32) {
        self.add_dir(parent(path));
        self.hidden.remove(path);
        self.layer.insert(
            String::from(path),
            Layer { data: Vec::new(), mode: S_IFREG | usual(path, false), mtime, remote_size: Some(size), touched: false },
        );
    }
    /// What the volume says of the mode of a file or a folder just loaded. One
    /// of before modes were kept says nothing: it can be run, as it always could.
    pub fn loaded_mode(&mut self, path: &str, kept: u32) {
        let bits = if kept & KEPT != 0 { kept & 0o777 } else { 0o700 };
        if let Some(l) = self.layer.get_mut(path) {
            (l.mode, l.touched) = (l.mode & S_IFMT | bits, false);
        } else if let Some(d) = self.dirs.get_mut(path) {
            *d = bits;
        }
    }
    /// The mode the volume is to keep for it.
    pub fn kept_mode(&self, path: &str) -> u32 {
        KEPT | self.stat(path).map_or(0, |s| s.mode & 0o777)
    }
    /// Are a file's mode and time not on the volume?
    pub fn touched(&self, path: &str) -> bool {
        self.layer.get(path).is_some_and(|l| l.touched)
    }
    pub fn set_touched(&mut self, path: &str, on: bool) {
        if let Some(l) = self.layer.get_mut(path) {
            l.touched = on;
        }
    }
    /// Materialize a disk-backed file's bytes into RAM (for in-place writes/resize).
    pub fn set_resident(&mut self, path: &str, data: Vec<u8>) {
        if let Some(l) = self.layer.get_mut(path) {
            l.data = data;
            l.remote_size = None;
        }
    }
    /// Free a cleanly committed large file's RAM buffer, keeping its metadata disk-backed.
    pub fn evict_clean(&mut self, path: &str) {
        if !self.changed.contains(path) {
            if let Some(l) = self.layer.get_mut(path) {
                if l.remote_size.is_none() && l.data.len() > 65536 {
                    l.remote_size = Some(l.data.len() as u64);
                    l.data = Vec::new();
                }
            }
        }
    }
    fn bundle_backing(&self, path: &str) -> Option<&BundleBacking> {
        self.bundles
            .binary_search_by(|(k, _)| k.as_str().cmp(path))
            .ok()
            .map(|i| &self.bundles[i].1)
    }
    fn clear_override(&mut self, path: &str) {
        self.hidden.remove(path);
        self.layer.remove(path);
    }
    /// Mount a validated VBDL1 bundle read-only under `/apps/<name>/...`.
    /// Each entry is `(relative_path, offset, len, mode)`.
    pub fn mount_bundle(&mut self, name: &str, first_sector: u32, entrypoint: &str, files: &[(&str, u32, u32, u32)]) {
        self.unmount_bundle(name);
        let root = slash_join("/apps", name);
        self.clear_override(&root);
        self.add_dir(&root);
        for &(rel, offset, len, mode) in files {
            let full = slash_join(&root, rel);
            self.add_dir(parent(&full));
            self.clear_override(&full);
            let backing = BundleBacking { first_sector, offset, len, mode };
            match self.bundles.binary_search_by(|(k, _)| k.as_str().cmp(&full)) {
                Ok(i) => self.bundles[i].1 = backing,
                Err(i) => self.bundles.insert(i, (full, backing)),
            }
        }
        let ep = slash_join(&root, entrypoint);
        self.bundle_entries.retain(|(k, _)| k != &root);
        self.bundle_entries.push((root, ep));
    }
    /// Unmount a previously mounted VBDL1 bundle under `/apps/<name>/...`.
    pub fn unmount_bundle(&mut self, name: &str) {
        let root = slash_join("/apps", name);
        let prefix = slash_join(&root, "");
        self.bundle_entries.retain(|(k, _)| k != &root);
        self.bundles.retain(|(k, _)| !k.starts_with(&prefix));
        let drop_dirs: Vec<String> = self.dirs.keys().filter(|d| *d == &root || d.starts_with(&prefix)).cloned().collect();
        for d in drop_dirs {
            self.dirs.remove(&d);
        }
    }
    /// True if `path` is backed by an immutable boot-image/package file or a
    /// sealed VBDL1 bundle (never `/tmp`, `/data`, or a writable layer copy).
    pub fn is_immutable_code(&self, path: &str) -> bool {
        if self.hidden.contains(path) || self.layer.contains_key(path) {
            return false;
        }
        self.image.contains_key(path) || self.bundle_backing(path).is_some()
    }
    /// The bytes of an immutable file of the system image (never a writable
    /// layer copy), which live as long as this process: what a demand-paged
    /// mapping of it reads (memory.rs `Source`).
    pub fn image_bytes(&self, path: &str) -> Option<&'static [u8]> {
        if self.hidden.contains(path) || self.layer.contains_key(path) {
            return None;
        }
        self.image.get(path).map(|e| e.data)
    }
    /// If `path` is backed by a mounted VBDL1 bundle on Storage, return its sector/offset/len.
    pub fn bundle_file(&self, path: &str) -> Option<&BundleBacking> {
        if self.hidden.contains(path) || self.layer.contains_key(path) {
            return None;
        }
        self.bundle_backing(path)
    }
    /// If `path` is a mounted bundle root (`/apps/<name>`), return its entrypoint path
    /// (`/apps/<name>/<entrypoint>`).
    pub fn resolve_app_entry(&self, path: &str) -> Option<&str> {
        self.bundle_entries.iter().find(|(k, _)| k == path).map(|(_, s)| s.as_str())
    }
    /// Is a program running as `app_path` (App::path) the one started from
    /// `path` (the /apps/NAME a tap or "open" names)? A bundle's app runs as
    /// its entrypoint (mod.rs `launch`).
    pub fn started_from(&self, app_path: &str, path: &str) -> bool {
        app_path == path || self.resolve_app_entry(path) == Some(app_path)
    }
    /// The /apps/NAME that a program running as `app_path` was started
    /// from: a bundle's entrypoint is its folder (what Home lists), any other
    /// program itself.
    pub fn started_as<'a>(&self, app_path: &'a str) -> &'a str {
        match app_path.strip_prefix("/apps/").and_then(|r| r.find('/')).map(|n| &app_path[..6 + n]) {
            Some(root) if self.resolve_app_entry(root) == Some(app_path) => root,
            _ => app_path,
        }
    }
}

fn slash_join(a: &str, b: &str) -> String {
    let mut s = String::with_capacity(a.len() + 1 + b.len());
    s.push_str(a);
    s.push('/');
    s.push_str(b);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_name_is_kept_only_if_the_image_or_a_bundle_has_it() {
        let mut fs = Fs::new(&[]);
        fs.mount_bundle("x", 0, "main", &[("main", 0, 4, S_IFREG | 0o755)]);
        for n in 0..100 {
            let (a, b) = (alloc::format!("/tmp/{n}"), alloc::format!("/tmp/{n}b"));
            fs.writable(&a, true, false, 0).unwrap().push(1);
            fs.rename_here(&a, &b).unwrap();
            fs.unlink(&b, false).unwrap();
            fs.mkdir(&a).unwrap();
            fs.unlink(&a, true).unwrap();
            assert!(fs.stat(&a).is_none() && fs.stat(&b).is_none());
        }
        assert_eq!(fs.hidden.len(), 0);
        assert!(fs.stat("/apps/x/main").is_some());
        fs.unlink("/apps/x/main", false).unwrap();
        assert!(fs.stat("/apps/x/main").is_none() && fs.hidden.len() == 1);
    }

    #[test]
    fn canonical_vault_entry_is_only_the_exact_bundle_program() {
        let mut fs=Fs::new(&[]);
        fs.mount_bundle("signal",100,"bin/signal",&[("bin/signal",0,4096,S_IFREG|0o755),("libexec/helper",4096,4096,S_IFREG|0o755)]);
        assert_eq!(fs.started_as("/apps/signal/bin/signal"),"/apps/signal");
        assert_eq!(fs.started_as("/apps/signal/libexec/helper"),"/apps/signal/libexec/helper");
        assert_eq!(fs.started_as("/apps/other/bin/signal"),"/apps/other/bin/signal");
        assert_eq!(fs.started_as("/apps/rawapp"),"/apps/rawapp");
        assert!(fs.bundle_file("/apps/signal/bin/signal").is_some());
        fs.unmount_bundle("signal");
        assert_eq!(fs.started_as("/apps/signal/bin/signal"),"/apps/signal/bin/signal");
    }
}
