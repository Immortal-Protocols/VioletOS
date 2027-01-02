//! Paths an app names (`runtime/open/paths.rs`) and the checks that make
//! the tokens (`runtime/open/manifest.rs` `see`, `change`, `see_open`).
//! G1 of docs/open-runtime-provable.md: an app's data stays with that app.
//!
//! What is the shipped source here, included by path and not copied:
//!
//! - paths.rs (`Resolved`, `Seen`, `Writ`, `resolve`) and fs.rs
//!   (`normalize`), with fileops.rs for the calls manifest.rs makes.
//! - manifest.rs, whole: `path_allowed`, `open_allowed`, `see`, `change`,
//!   `see_open`, `visible`, `profile`.
//! - policy.rs, the stub that asks the Sentinel, and through it the
//!   Sentinel itself in memory (system/sentinel/hostlink.rs, engine.rs,
//!   decide.rs, common.rs). A plain test here asks the shipped rule over
//!   the shipped wire format.
//! - channels.rs (the gate `file`), with loopback.rs and signal.rs that it
//!   names, and shield.rs for `open_mode`, `Subject` and `ROLE_CORE`.
//! - sysui.rs, abi.rs and errno.rs, which manifest.rs and fs.rs name.
//!
//! What is NOT shipped source: manifest.rs is `impl Runtime`, and the
//! shipped `Runtime` (state.rs) cannot be built on a host. `Runtime`, `App`,
//! `Store`, `trusted_ui` and `data` in `open` below are stand-ins with only
//! the fields and calls manifest.rs uses. The path checks read three things
//! of them: `App::owner`, `App::path` and `App::new_hash`, the image's
//! manifest table, and the installed apps' manifests. A proof here is about
//! manifest.rs given those values, not about how the phone sets them.
//!
//! Kani takes little of this. The wire format (a checksum over a two page
//! window) is more than it takes in three minutes, and so are
//! `fs::normalize` and the Sentinel's `path_rule` on a text of 2 or 3
//! bytes (see `proofs` at the end). Two harnesses remain: the tokens are
//! the string they were made from, and no /data name has two owners. The
//! four that were removed for time left their properties to plain tests
//! only, in tests/open_paths.rs, by enumeration over the shipped
//! functions. The comment in `proofs` names each.

extern crate std;

/// The Open Runtime's `log!` (runtime/open/mod.rs). manifest.rs names it as
/// `crate::log`. Here a line is put together and dropped.
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {{
        let _ = alloc::format!($($arg)*);
    }};
}

// A `#[path]` on an inline module sets the folder its children are read
// from. `open` stands where runtime/open/mod.rs stands on the phone.
#[path = "../../../runtime/open"]
pub mod open {
    use alloc::string::String;
    use alloc::vec::Vec;

    #[path = "errno.rs"]
    pub mod errno;
    /// fs.rs names its error numbers as `super::syscall::E..`; syscall.rs
    /// has them from errno.rs by `pub use super::errno::*`, as here.
    pub mod syscall {
        pub use super::errno::*;
    }
    pub use crate::vma;
    #[path = "fs.rs"]
    pub mod fs;
    #[path = "fileops.rs"]
    pub mod fileops;
    #[path = "loopback.rs"]
    pub mod loopback;
    #[path = "signal.rs"]
    pub mod signal;
    #[path = "channels.rs"]
    pub mod channels;
    #[path = "policy.rs"]
    pub mod policy;
    #[path = "abi.rs"]
    pub mod abi;
    #[path = "sysui.rs"]
    pub mod sysui;
    #[path = "shield.rs"]
    pub mod shield;
    #[path = "paths.rs"]
    pub mod paths;
    #[path = "manifest.rs"]
    pub mod manifest;

    // ---- stand-ins from here to the end of `open` ----

    /// runtime/open/vfs.rs `Files`, in its 32-bit form: the file system
    /// in memory.
    pub type Files = fs::Fs;

    /// The Storage call manifest.rs makes after it removes an app's data.
    pub mod data {
        pub fn sync(_: &mut super::Files) -> bool {
            true
        }
    }

    /// The consent prompt. A test sets the answer the user gives.
    pub mod trusted_ui {
        use super::policy::{Cap, Decision};
        use core::cell::Cell;
        std::thread_local! {
            static ANSWER: Cell<Decision> = const { Cell::new(Decision::Deny) };
        }
        pub fn answer_with(d: Decision) {
            ANSWER.with(|a| a.set(d));
        }
        pub fn request_consent(_pid: u32, _owner: &str, _cap: Cap) -> Decision {
            ANSWER.with(|a| a.get())
        }
        pub fn forget_consent(_name: &str) {}
    }

    /// appstore.rs `Entry`: the fields manifest.rs reads.
    #[derive(Clone, Default)]
    pub struct Entry {
        pub name: String,
        pub package: bool,
        pub bundle: bool,
        pub manifest: String,
    }
    /// appstore.rs's answers of these names.
    #[derive(Default)]
    pub struct Store {
        pub entries: Vec<Entry>,
        /// The packages this image pins and shares with every app
        /// (appstore.rs `shared_package`: there the image's pins say).
        pub shared: Vec<String>,
    }
    impl Store {
        pub fn shared_package(&self, name: &str) -> bool {
            self.shared.iter().any(|s| s == name)
        }
        pub fn entry_for_owner(&self, owner: &str) -> Option<&Entry> {
            self.entries.iter().find(|e| e.name == owner && !e.package)
        }
        pub fn keep(&mut self, _name: &str) -> Option<u32> {
            None
        }
        pub fn let_go(&mut self) {}
        pub fn went(&self, name: &str, _generation: u32) -> Option<bool> {
            Some(!self.entries.iter().any(|e| e.name == name))
        }
    }

    /// state.rs `App`: the fields manifest.rs reads.
    pub struct App {
        pub pid: u32,
        /// The NAME of /apps/NAME that Violet Shield derived for it.
        pub owner: String,
        /// The program it runs.
        pub path: String,
        /// Not the boot image's file (written or pushed since boot).
        pub new_hash: bool,
    }

    /// state.rs `Runtime`: the fields manifest.rs reads.
    pub struct Runtime {
        pub fs: Files,
        pub store: Store,
        pub apps: Vec<Option<App>>,
        pub book: manifest::Book,
    }

    impl Runtime {
        /// A runtime whose boot image holds `manifests` as /apps/.manifests
        /// ("@NAME" on a line, then that app's manifest) and nothing else.
        pub fn boot(manifests: &str) -> Runtime {
            let mut fs = fs::Fs::new(cpio(manifests));
            let book = manifest::Book::load(&mut fs);
            Runtime { fs, store: Store::default(), apps: Vec::new(), book }
        }
        /// A running program. Returns its index.
        pub fn run(&mut self, owner: &str, path: &str, new_hash: bool) -> usize {
            let pid = 100 + self.apps.len() as u32;
            self.apps.push(Some(App { pid, owner: String::from(owner), path: String::from(path), new_hash }));
            self.apps.len() - 1
        }
        /// An app the Agent installed, with the manifest that came with it.
        pub fn install(&mut self, name: &str, manifest: &str) {
            self.store.entries.push(Entry { name: String::from(name), package: false, bundle: false, manifest: String::from(manifest) });
        }
        // What manifest.rs calls on the runtime beside its own methods.
        fn cancel_location(&mut self) {}
        fn revoke_mic(&mut self, _owner: &str) {}
        fn diary_forget(&mut self, _name: &str) {}
        /// guard.rs `subject`, never in front.
        pub fn subject(&self, i: usize) -> shield::Subject {
            let app = self.apps[i].as_ref().unwrap();
            shield::Subject::derive(app.pid, &app.path, &app.owner, [0; 4], !app.new_hash, false)
        }
    }

    /// A cpio "newc" archive with the one file apps/.manifests, as
    /// fs.rs `add_archive` reads the boot image.
    fn cpio(manifests: &str) -> &'static [u8] {
        let mut out = Vec::new();
        for (name, data) in [("apps/.manifests", manifests.as_bytes()), ("TRAILER!!!", &[][..])] {
            let mut fields = [0u32; 13];
            fields[1] = 0o100644;
            fields[6] = data.len() as u32;
            fields[11] = name.len() as u32 + 1;
            out.extend_from_slice(b"070701");
            for f in fields {
                out.extend_from_slice(alloc::format!("{f:08x}").as_bytes());
            }
            out.extend_from_slice(name.as_bytes());
            out.push(0);
            while out.len() % 4 != 0 {
                out.push(0);
            }
            out.extend_from_slice(data);
            while out.len() % 4 != 0 {
                out.push(0);
            }
        }
        // The file system borrows the image for the life of the boot.
        std::boxed::Box::leak(out.into_boxed_slice())
    }

    /// What only a file of runtime/open can call. paths.rs `resolve` is
    /// `pub(super)`: every file under runtime/open can call it, and no file
    /// outside can. This module is such a file, so tests/open_paths.rs
    /// reaches the shipped `resolve` through it.
    ///
    /// The token constructors of paths.rs are `pub(super)` too. So any
    /// file of runtime/open can make a `Seen` or a `Writ` with no question
    /// asked, and only a source scan (tests/integration/scenarios/paths.rs)
    /// stops it. That is a fact about visibility, which the compiler
    /// decides. No test here can pass or fail on it, so none is written.
    ///
    /// Not tested here either: syscall.rs `open` with O_CREAT and no
    /// O_TRUNC hands `create_as` a token asked about for reading only
    /// (`Seen::to_make`) when the runtime sees a file that the app's own
    /// look does not find. syscall.rs cannot be built on a host, and a
    /// test on a hand copy of its lines shows nothing about the shipped
    /// lines. Whether that state can be reached on a phone is not shown.
    pub mod inside {
        use super::paths::{self, Resolved};

        /// paths.rs `resolve`, which is `pub(super)`.
        pub fn resolve(base: &str, named: &str, private: impl FnOnce(&str) -> bool) -> Result<Resolved, i32> {
            paths::resolve(base, named, private)
        }
    }
    /// A harness on the constructors has to be a file of runtime/open too:
    /// written in `proofs` below, outside `open`, it does not compile
    /// (E0624, seen).
    #[cfg(kani)]
    mod token_proof {
        use super::paths::{Seen, Writ};

        // Bound: any ASCII text of at most 4 bytes.
        // Covers: a token is the very string it was made from (same address and
        // length), by `held` and `own` and by `Writ::seen` and `to_make`. So
        // the path a file operation gets is the path that was named.
        // A checked token has no constructor: only paths.rs `see` and
        // `change` make one, after the rule's yes (tests/open_paths.rs
        // `a_checked_token_is_the_rules_yes_about_that_path`).
        // Does not cover: who calls `held`, `own` and `to_make`. They are
        // `pub(super)`, which the compiler holds to runtime/open and no
        // narrower.
        #[kani::proof]
        #[kani::unwind(6)]
        fn kani_paths_token_is_the_string_it_was_made_from() {
            let mut b = [0u8; 4];
            let p = crate::rules_paths::ascii(&mut b);
            let same = |q: &str| core::ptr::eq(q, p);
            assert!(same(Seen::held(p).as_str()) && same(Seen::own(p).as_str()));
            assert!(same(Writ::held(p).as_str()) && same(Writ::own(p).as_str()));
            assert!(same(Writ::held(p).seen().as_str()) && same(Seen::held(p).to_make().as_str()));
        }
    }
}

pub use open::fs::normalize;
pub use open::inside;
pub use open::paths::{Resolved, Seen, Writ};
pub use open::policy::{self, Cap, Decision};
pub use open::Runtime;
/// The Sentinel's own rule and vocabulary (system/sentinel/decide.rs).
pub use open::policy::port::engine::decide;

/// Is `p` a path as the resolver leaves one: absolute, with no empty part,
/// no "." and no ".." part, and no slash at its end (the root alone is
/// "/")? Written over bytes and apart from fs.rs, as the statement the
/// proofs hold `normalize` and `path_rule` to.
pub fn is_normal(p: &str) -> bool {
    let b = p.as_bytes();
    if b.is_empty() || b[0] != b'/' {
        return false;
    }
    if b.len() == 1 {
        return true;
    }
    // The part being read: its length, and whether it is all dots.
    let (mut len, mut dots) = (0usize, true);
    let mut i = 1;
    while i < b.len() {
        if b[i] == b'/' {
            if len == 0 || (dots && len <= 2) {
                return false;
            }
            (len, dots) = (0, true);
        } else {
            len += 1;
            dots &= b[i] == b'.';
        }
        i += 1;
    }
    !(len == 0 || (dots && len <= 2))
}

/// `buf` filled with any bytes below 0x80 and cut to any length: any
/// ASCII text of at most `buf.len()` bytes. Text beyond ASCII is left
/// to the plain tests.
#[cfg(kani)]
pub(crate) fn ascii(buf: &mut [u8]) -> &str {
    let len: usize = kani::any();
    kani::assume(len <= buf.len());
    for b in buf.iter_mut() {
        *b = kani::any();
        kani::assume(*b < 0x80);
    }
    // Safe: every byte is ASCII.
    unsafe { core::str::from_utf8_unchecked(&buf[..len]) }
}

#[cfg(kani)]
mod proofs {
    use super::ascii;
    use super::decide::owns_data;

    // What is NOT here, and why. Four harnesses were written and run, on
    // `fs::normalize` (through paths.rs `resolve`) and on the Sentinel's
    // `path_rule`, and none finished: the solver passed 4 GiB or the 3
    // minutes with a working directory of 1 byte and a name of 2, and with
    // a path of 2 bytes (1.3 million steps for `path_rule` alone: `split`,
    // `strip_prefix` and `starts_with` of the standard library on a text
    // the solver does not know). Fixed lengths walked one by one did not
    // help. They were removed.
    //
    // So these four properties are proved for no input. Each is covered
    // only by a plain test in tests/open_paths.rs that walks every ASCII
    // text up to the length it states, over the same shipped function:
    // - `resolve` leaves an absolute path with no empty part, "." or "..",
    //   and refuses only the private path, with ENOENT:
    //   `resolve_leaves_a_normal_path_on_every_ascii_name` (names of at
    //   most 3 bytes, 7 working directories), with
    //   `normalize_is_the_reference_on_every_short_path`.
    // - `path_rule` allows no path that is not in the resolver's form:
    //   `rule_allows_only_normal_paths_on_every_ascii_text`.
    // - `path_rule` gives one owner no path under a /data name another
    //   owner owns: `rule_keeps_data_from_another_owner_on_every_ascii_name`
    //   (owners of at most 1 byte).
    // - where `path_rule` allows a write it allows the read:
    //   `rule_write_allowed_is_read_allowed_on_every_short_tail`.
    // Covered by nothing: the same four for longer texts than those tests
    // walk, and for text beyond ASCII (a few listed cases in the normalize
    // test apart).

    // Bound: two owners of at most 2 ASCII bytes each and a name of at most
    // 4 ASCII bytes. Nothing else is assumed: an owner may be empty or hold
    // a dot or a slash.
    // Covers: no name directly in /data is owned by two different owners.
    // Does not cover: longer owners and names (plain test
    // `no_data_name_has_two_owners`).
    #[kani::proof]
    #[kani::unwind(7)]
    fn kani_paths_data_name_has_one_owner() {
        let (mut x, mut y, mut z) = ([0u8; 2], [0u8; 2], [0u8; 4]);
        let a = ascii(&mut x);
        let b = ascii(&mut y);
        let name = ascii(&mut z);
        if owns_data(a, name) && owns_data(b, name) {
            assert!(a == b);
            // Some name has an owner, so the assert is reached.
            kani::cover!(true);
        }
    }
}
