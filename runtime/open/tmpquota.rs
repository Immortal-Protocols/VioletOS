//! What each app may keep in /tmp. Its files are held whole in the Open
//! Runtime's own heap (fs.rs), which every app shares: without a limit one app
//! writing there takes the memory the others are served from.
//!
//! A file or folder is charged to the app that made it, or that grew it last
//! (another app may write a file its manifest shares). What counts is the
//! buffer the file holds, not its length: cutting a file short does not hand
//! its room back, emptying or deleting it does. The runtime's own files in
//! /tmp (a screenshot, a picture for Home) are charged to nobody.
//!
//! Each app has its own /tmp (paths.rs `resolve_for`), and it is deleted,
//! with its charge, when the app's last process ends (`ended`).
use super::fs::Fs;
use alloc::{string::String, vec::Vec};

/// One file of the largest size there is (vma.rs `FILE_MAX`), and what an app
/// keeps beside it.
pub const BYTES: usize = 18 << 20;
/// Files and folders. An empty one takes memory too, and time on every call
/// that lists or counts them.
pub const ENTRIES: usize = 256;
pub const EDQUOT: i32 = -122;

pub struct Quota {
    /// Each path and who pays for it (App::owner). At most `ENTRIES` an app, so a list will do.
    owners: Vec<(String, String)>,
}

impl Quota {
    pub const fn new() -> Quota {
        Quota { owners: Vec::new() }
    }

    /// App `owner` is about to make `path` (in /tmp), or to make it `end` bytes long.
    /// EDQUOT if that is more than it may keep in /tmp. Ok charges the path to it.
    pub fn grow(&mut self, fs: &Fs, owner: &str, path: &str, end: u64) -> Result<(), i32> {
        // (longer than a file may be: the call itself answers EFBIG)
        if end > super::vma::FILE_MAX {
            return Ok(());
        }
        let end = end as usize;
        let held = fs.held(path);
        let len = fs.stat(path).map(|s| s.size as usize);
        if end <= held && len.is_some() {
            return Ok(());
        }
        // The buffer the file will hold, which past 64 KiB is more than `end`.
        self.charge(fs, owner, path, super::vma::grown(len.unwrap_or(0), held, end))
    }

    /// App `owner` is about to move `from`, a file of `size` bytes that is
    /// not in /tmp, to `to`, which is. It is charged the file's buffer, as
    /// for a file it wrote there.
    pub fn moved_in(&mut self, fs: &Fs, owner: &str, from: &str, to: &str, size: u64) -> Result<(), i32> {
        self.charge(fs, owner, to, (size as usize).max(fs.held(from)))
    }

    /// EDQUOT if `path` with a buffer of `bytes` is more than `owner` may
    /// keep in /tmp. Ok charges the path to it.
    fn charge(&mut self, fs: &Fs, owner: &str, path: &str, mut bytes: usize) -> Result<(), i32> {
        // What is gone (deleted, or moved out of /tmp) is charged to nobody.
        self.keep(&|p| fs.stat(p).is_some());
        let mut entries = 1;
        for (p, o) in &self.owners {
            if o == owner && p != path {
                bytes += fs.held(p);
                entries += 1;
            }
        }
        if bytes > BYTES || entries > ENTRIES {
            return Err(EDQUOT);
        }
        self.keep(&|p| p != path);
        self.owners.push((String::from(path), String::from(owner)));
        Ok(())
    }

    /// `from` is called `to` now. Within /tmp whoever paid for it still
    /// does. Moved out of /tmp it is charged to nobody. Moved in, `moved_in`
    /// has charged `to` already.
    pub fn renamed(&mut self, from: &str, to: &str) {
        if from != to && from.starts_with("/tmp/") {
            self.keep(&|p| p != to);
            if let Some(k) = self.owners.iter().position(|e| e.0 == from) {
                if to.starts_with("/tmp/") {
                    self.owners[k].0 = String::from(to);
                } else {
                    self.owners.swap_remove(k);
                }
            }
        }
    }

    /// App `owner` has ended and its own /tmp is gone (fs.rs
    /// `remove_tmp_tree`): it is charged for nothing that is not there. A
    /// reserved name it wrote stays, and stays charged to it.
    pub fn ended(&mut self, fs: &Fs, owner: &str) {
        self.owners.retain(|(p, o)| o != owner || fs.stat(p).is_some());
    }

    /// (One copy of the code for all: the Open Runtime's package window is nearly full.)
    #[inline(never)]
    fn keep(&mut self, which: &dyn Fn(&str) -> bool) {
        self.owners.retain(|e| which(&e.0));
    }
}
