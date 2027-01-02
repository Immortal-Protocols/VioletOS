//! Paths an app named, by how far they have been checked.
//!
//! A system call that takes a path goes through three steps, and each
//! leaves a value of its own type, so a later step cannot be reached with a
//! string that skipped an earlier one:
//!
//!   - `Resolved`: the absolute path the app's words came to, and not one
//!     of the runtime's own files. syscall.rs `at` makes it for every call,
//!     and execve for the interpreter a "#!" line names.
//!   - `Seen`: a path the app may read (`see` below).
//!   - `Writ`: a path the app may change (`change` below).
//!
//! `see` and `change` ask the rule (the Sentinel's, policy.rs `path_rule`)
//! and are the only place a checked `Seen` or `Writ` is made: the types'
//! fields are private to this file, so no other file can hand one out for
//! a path the rule was not asked about, or for a write when it was asked
//! about a read. manifest.rs says for whom it asks (the app's owner and
//! the profile it runs under).
//!
//! The file operations made for an app (vfs.rs `stat_as`, `mkdir_as` and
//! the rest) take `Seen` or `Writ` and nothing else. Both are a borrowed
//! string and no more: nothing is copied and nothing is kept.
//!
//! Two more ways make a `Seen` or a `Writ`, each named where it is used:
//! `held`, for the path an open file or directory was opened by (checked
//! then, and not asked again by read, write, fstat and the like), and
//! `own`, for a path the runtime itself reads or writes for nobody
//! (`Who::RUNTIME`).
use super::policy::{self, Profile};
use alloc::string::String;
use core::ops::Deref;

const ENOENT: i32 = -2;

/// An absolute path an app named, with "." and ".." taken out, that is not
/// one of the runtime's own files. Not yet checked against the policy.
pub struct Resolved(String);

impl Deref for Resolved {
    type Target = str;
    #[inline]
    fn deref(&self) -> &str {
        &self.0
    }
}
impl PartialEq for Resolved {
    #[inline]
    fn eq(&self, other: &Resolved) -> bool {
        self.0 == other.0
    }
}
impl PartialEq<&str> for Resolved {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}
impl Resolved {
    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// The path to keep (an open file's, the working directory's).
    #[inline]
    pub fn into_string(self) -> String {
        self.0
    }
}

/// `named`, as an app in the directory `base` gave it, made absolute.
/// `private` says whether the result is a file of the runtime's own
/// (trusted_ui.rs `private_path`): such a path is not there (ENOENT).
#[inline]
pub(super) fn resolve(base: &str, named: &str, private: impl FnOnce(&str) -> bool) -> Result<Resolved, i32> {
    let path = super::fs::normalize(base, named);
    if private(&path) {
        return Err(ENOENT);
    }
    Ok(Resolved(path))
}

/// A path the app may read.
#[derive(Clone, Copy)]
pub struct Seen<'a>(&'a str);

/// `path` to read, if the rule lets `owner`, running under `profile`, read
/// it. Err is the errno to answer with. The answer goes by way of the list
/// of channels (channels.rs `file`).
#[inline]
pub fn see<'a>(owner: &str, profile: &Profile, path: &'a str, shared: bool) -> Result<Seen<'a>, i32> {
    super::channels::file(policy::path_rule_in(owner, profile, path, false, shared)).map(|_| Seen(path))
}

/// `path` to change, if the rule lets `owner`, running under `profile`,
/// change it.
#[inline]
pub fn change<'a>(owner: &str, profile: &Profile, path: &'a str) -> Result<Writ<'a>, i32> {
    super::channels::file(policy::path_rule(owner, profile, path, true)).map(|_| Writ(path))
}

/// A path the app may change: make, write, resize, rename or remove.
#[derive(Clone, Copy)]
pub struct Writ<'a>(&'a str);

impl<'a> Seen<'a> {
    #[inline]
    pub fn as_str(self) -> &'a str {
        self.0
    }
    /// The path of an open file or directory: checked when it was opened.
    #[inline]
    pub(super) fn held(path: &'a str) -> Seen<'a> {
        Seen(path)
    }
    /// A path the runtime reads for itself.
    #[inline]
    pub(super) fn own(path: &'a str) -> Seen<'a> {
        Seen(path)
    }
    /// For syscall.rs `open` alone, where it makes a file. An open with
    /// O_CREAT is asked about for writing when the runtime finds no file
    /// (shield.rs `open_mode`), and makes one when the app's own look
    /// finds none. Under /data the two can differ, and then the path was
    /// asked about for reading only. The file bridge asks the rule again
    /// before it makes anything.
    #[inline]
    pub(super) fn to_make(self) -> Writ<'a> {
        Writ(self.0)
    }
}

impl<'a> Writ<'a> {
    #[inline]
    pub fn as_str(self) -> &'a str {
        self.0
    }
    /// The path of a file open for writing: checked when it was opened.
    #[inline]
    pub(super) fn held(path: &'a str) -> Writ<'a> {
        Writ(path)
    }
    /// A path the runtime writes for itself.
    #[inline]
    pub(super) fn own(path: &'a str) -> Writ<'a> {
        Writ(path)
    }
    /// The same path to read (its size before a rename): not asked again.
    #[inline]
    pub fn seen(self) -> Seen<'a> {
        Seen(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_path_is_made_absolute_and_a_private_one_is_not_there() {
        let private = |p: &str| p == "/data/.lock";
        assert!(resolve("/data", "notes/../x", private).unwrap() == "/data/x");
        assert!(resolve("/data", "/tmp/./y", private).unwrap() == "/tmp/y");
        assert_eq!(resolve("/data", ".lock", private).err(), Some(ENOENT));
        assert_eq!(resolve("/", "tmp/../data/.lock", private).err(), Some(ENOENT));
        let p = resolve("/tmp", "a", private).unwrap();
        assert_eq!((&*p, p.len()), ("/tmp/a", 6));
        assert_eq!(p.into_string(), "/tmp/a");
    }

    #[test]
    fn a_checked_path_is_the_string_it_was_made_from_and_no_larger() {
        let path = "/data/notes";
        assert!(core::ptr::eq(Seen::held(path).as_str(), path));
        assert!(core::ptr::eq(Writ::held(path).seen().as_str(), path));
        assert!(core::ptr::eq(Writ::held(path).as_str(), path) && core::ptr::eq(Seen::own(path).as_str(), path));
        assert_eq!(core::mem::size_of::<Seen>(), core::mem::size_of::<&str>());
        assert_eq!(core::mem::size_of::<Writ>(), core::mem::size_of::<&str>());
    }
}
