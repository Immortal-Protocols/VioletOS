//! Applies the capability policy (policy.rs, whose decisions the host tests
//! run) to running apps: which manifest an app runs under, the checks the
//! system calls make, and the runtime-owned file of the user's answers.
//!
//! An app is the owner Violet Shield derives for it (shield.rs `owner_of`,
//! `App::owner`): the NAME of /apps/NAME. Its manifest is
//!   - the image's (/apps/.manifests, read from the image itself) when its
//!     program is that app's file from the boot image, unchanged;
//!   - the one installed with it (appstore.rs `Entry::manifest`) when it is
//!     the Agent-installed /apps/NAME, or any file of the read-only bundle
//!     installed as /apps/NAME (its entrypoint and the helpers it starts);
//!   - none otherwise: its own /data, the screen and touch.
use super::Files;
use super::paths::{Seen, Writ};
use super::policy::{self, Cap, Decision, Grants, Origin, Profile};
use super::Runtime;
use alloc::string::String;
use alloc::vec::Vec;
use crate::log;

/// The image's manifests (tools/build_initfs.py), "@NAME" then its lines.
pub const MANIFESTS: &str = "/apps/.manifests";
/// The user's answers to consent prompts (policy.rs `Grants`). No app can
/// reach a /data name that starts with '.' (policy.rs `path_rule`).
pub const GRANTS: &str = "/data/.grants";
// Settings owns this device preference. Never record automatic access as a user grant.
const INTERNET_PREF: &str = "/data/.auto-internet";
/// Shared settings ("get" and "set" in /dev/violet/sys). They used to be
/// /data/settings, which is the Settings app's own name now.
pub const SETTINGS: &str = "/data/.settings";
const OLD_SETTINGS: &str = "/data/settings";
/// The app that was deleted last while it may still come back, and the number
/// of the installed apps' directory that is the first without it: "NAME N".
/// It is on the disk before that directory is written (`note_removed`), so a
/// start after a power cut knows whose data is left over (`drop_removed`).
pub const REMOVED: &str = "/data/.removed";
/// How long it may.
pub const COMES_BACK_NS: u64 = 120_000_000_000;
/// So many files and folders of an app are looked at to say how much it keeps.
const COUNTED: usize = 600;
struct Removed {
    name: String,
    generation: u32,
    /// (0: noted before this start, so it does not)
    until: u64,
}

#[derive(Default)]
pub struct Book {
    table: &'static str,
    pub grants: Grants,
    ask_internet: bool,
    /// (pid, capability bit) already logged as refused, so a retrying app
    /// does not fill the log.
    told: Vec<(u32, u16)>,
    removed: Option<Removed>,
}

impl Book {
    /// At start, after /data and the installed apps are loaded.
    pub fn load(fs: &mut Files) -> Book {
        let table = fs.image_contents(MANIFESTS).and_then(|d| core::str::from_utf8(d).ok()).unwrap_or("");
        let grants = fs.with(GRANTS, |d| core::str::from_utf8(d).ok().map(Grants::parse)).flatten().unwrap_or_default();
        // Once, on the first start with per-app /data: the shared settings
        // move out of Settings' namespace (a rename is kept as two commits,
        // the new name first, so a power cut leaves at least one).
        if fs.stat(SETTINGS).is_none() && fs.with(OLD_SETTINGS, |_| ()).is_some() {
            match fs.rename(OLD_SETTINGS, SETTINGS) {
                Ok(()) => log!("policy: shared settings moved to {}", SETTINGS),
                Err(e) => log!("policy: could not move the shared settings ({})", e),
            }
        }
        log!("policy: {} app manifests in the image, {} apps with answers", table.matches("\n@").count() + table.starts_with('@') as usize, grants.rows.len());
        let removed = fs.with(REMOVED, |d| {
            let (name, generation) = core::str::from_utf8(d).ok()?.trim_end().split_once(' ')?;
            Some(Removed { name: String::from(name), generation: generation.parse().ok()?, until: 0 })
        });
        // (nothing chosen in Settings yet, or a file that says neither: ask)
        let ask_internet = fs.with(INTERNET_PREF, |bytes| bytes != b"on").unwrap_or(true);
        Book { table, grants, ask_internet, told: Vec::new(), removed: removed.flatten() }
    }
    /// A built-in app shares /data that an app of this name would own.
    pub fn reserved(&self, name: &str) -> bool {
        policy::shared_by_image(self.table, name)
    }
    /// The names of the image's apps that have a manifest.
    fn image_names(&self) -> impl Iterator<Item = &'static str> {
        self.table.lines().filter_map(|l| l.trim_end().strip_prefix('@'))
    }
}

/// Does a manifest's text declare `cap`? Its "caps:" lines, read as the Sentinel reads them
/// (system/sentinel/decide.rs `Profile::parse`). Only to tell the person which powers an app
/// was asked about (Settings › Privacy): what an app may do is still the Sentinel's answer.
fn declares(text: &str, cap: Cap) -> bool {
    policy::declared_caps(text) & cap.bit() != 0
}

/// An answer as `consents` writes it.
fn answer_word(d: Decision) -> &'static str {
    match d {
        Decision::Allow => "allow",
        Decision::Deny => "deny",
        Decision::Ask => "ask",
    }
}

/// The folder NAME of /apps/NAME or /apps/NAME/..., when it is not `owner`'s own.
fn other_folder<'a>(owner: &str, path: &'a str) -> Option<&'a str> {
    path.strip_prefix("/apps/")?.split('/').next().filter(|n| !n.is_empty() && *n != owner)
}

impl Runtime {
    /// The manifest app `i` runs under.
    pub fn profile(&self, i: usize) -> Profile {
        let Some(app) = self.apps[i].as_ref() else { return Profile::minimal(Origin::Other) };
        let own = alloc::format!("/apps/{}", app.owner);
        let in_folder = app.path == own || app.path.strip_prefix(own.as_str()).is_some_and(|r| r.starts_with('/'));
        if !in_folder {
            return Profile::minimal(Origin::Other);
        }
        if !app.new_hash {
            return match policy::image_manifest(self.book.table, &app.owner) {
                Some(m) => Profile::parse(m, Origin::Image),
                None => Profile::minimal(Origin::Image),
            };
        }
        // An installed program: /apps/NAME itself, or a file of NAME's sealed
        // VBDL1 bundle (its entrypoint, and the helpers it starts from its
        // own /apps/NAME/libexec): the bundle is one app with one manifest.
        // Anything else under that name (a file written over a bundle path,
        // another app's copy) keeps the minimal profile.
        match self.store.entry_for_owner(&app.owner) {
            Some(e) if app.path == own || (e.bundle && self.fs.bundle_file(&app.path).is_some()) => Profile::parse(&e.manifest, Origin::Installed),
            _ => Profile::minimal(Origin::Other),
        }
    }

    /// Refuses the app at `path` (/apps/NAME or a file of it) when its
    /// manifest asks for a higher API level ("min-api:") than this system
    /// has: such an app is not started (`launch`), so it never runs against
    /// calls and devices that are not there. The manifest is the one
    /// installed with the app, else the image's.
    pub fn fits_api_level(&self, path: &str) -> Result<(), String> {
        let Some(name) = path.strip_prefix("/apps/").and_then(|rest| rest.split('/').next()) else { return Ok(()) };
        let text = match self.store.entry_for_owner(name) {
            Some(e) => e.manifest.as_str(),
            None => policy::image_manifest(self.book.table, name).unwrap_or(""),
        };
        match super::sysui::manifest_min_api(text) {
            need if need > super::abi::API_LEVEL => Err(alloc::format!("{} needs API level {}; this system has {}", path, need, super::abi::API_LEVEL)),
            _ => Ok(()),
        }
    }

    pub fn auto_internet(&mut self, i: usize, choice: Option<&str>) -> String {
        if !self.apps[i].as_ref().is_some_and(|a| a.path == "/apps/settings") || !self.holds(i, Cap::System) {
            return String::from("error not allowed\n");
        }
        match choice {
            None => String::from(if self.book.ask_internet { "off\n" } else { "on\n" }),
            Some(value @ ("on" | "off")) if self.fs.replace(INTERNET_PREF, value.as_bytes(), 0) => {
                self.book.ask_internet = value == "off";
                String::from("ok\n")
            }
            _ => String::from("error\n"),
        }
    }

    // The policy still checks the manifest and any explicit denial first.
    // Only an unanswered network request is affected by the global default.
    fn app_decision(&self, i: usize, owner: &str, cap: Cap) -> Decision {
        let decision = policy::ask(&self.profile(i), &self.book.grants, owner, cap);
        if cap == Cap::Net && decision == Decision::Ask && !self.book.ask_internet {
            Decision::Allow
        } else {
            decision
        }
    }

    /// Does app `i` hold `cap` now, without asking anyone?
    pub fn holds(&self, i: usize, cap: Cap) -> bool {
        self.apps[i].as_ref().is_some_and(|a| self.app_decision(i, &a.owner, cap) == Decision::Allow)
    }

    /// May app `i` use `cap`? Asks the user (the trusted UI) when only the
    /// user can say; anything but a plain yes is a no.
    pub fn may(&mut self, i: usize, cap: Cap) -> bool {
        let Some((pid, owner)) = self.apps[i].as_ref().map(|a| (a.pid, a.owner.clone())) else { return false };
        let d = match self.app_decision(i, &owner, cap) {
            // An Allow from the prompt is always the user's, and is kept. A
            // Deny may only mean "not now" (the app is not in front, the
            // phone is locked): the prompt keeps a user's no with
            // `record_consent`.
            Decision::Ask => match consent(pid, &owner, cap) {
                Decision::Allow => {
                    self.record_consent(&owner, cap, true);
                    Decision::Allow
                }
                d => d,
            },
            d => d,
        };
        if d != Decision::Allow && !self.book.told.contains(&(pid, cap.bit())) {
            if self.book.told.len() >= 32 {
                self.book.told.remove(0);
            }
            self.book.told.push((pid, cap.bit()));
            log!("policy: {} (pid {}) may not use {}{}", owner, pid, cap.name(), if d == Decision::Ask { " (asking)" } else { "" });
        }
        d == Decision::Allow
    }

    /// May app `i` reach `path` (as the resolver returned it)? Err is the
    /// errno to answer with. Asked through `see`, `change`, `see_open`,
    /// `holds_path` and `visible` below, and by nothing outside this file.
    fn path_allowed(&self, i: usize, path: &str, write: bool) -> Result<(), i32> {
        if write {
            self.change(i, path).map(|_| ())
        } else {
            self.see(i, path).map(|_| ())
        }
    }

    /// For whom app `i` asks about `path`: its owner, and the profile the
    /// rule is to read.
    fn asker(&self, i: usize, path: &str) -> Result<(&str, Profile), i32> {
        let Some(app) = self.apps[i].as_ref() else { return Err(policy::EACCES) };
        // Only /data's shared files, /tmp's reserved names (an app's own
        // /tmp, `OWN_TMP`, is not one), the staging file
        // and another app's program files (which the image's Home, Settings
        // and Agent read) depend on the manifest.
        let needs = path.starts_with("/data/") || path.starts_with("/tmp/.") && !path.starts_with("/tmp/.own/") || path == policy::STAGED || other_folder(&app.owner, path).is_some();
        Ok((&app.owner, if needs { self.profile(i) } else { Profile::minimal(Origin::Other) }))
    }

    /// Is `path`, asked about by `owner`, inside a package this image pins
    /// by hash and shares with every app? The store says, never a manifest.
    fn shared(&self, owner: &str, path: &str) -> bool {
        other_folder(owner, path).is_some_and(|name| self.store.shared_package(name))
    }

    /// open(), after the path's own answer: a device node by its capability.
    fn device_allowed(&mut self, i: usize, path: &str) -> Result<(), i32> {
        match policy::device_cap(path) {
            Err(()) => Err(policy::ENOENT),
            Ok(Some(cap)) if !self.may(i, cap) => Err(policy::EACCES),
            _ => Ok(()),
        }
    }

    /// `path` to read, if app `i` may: the rule's answer (paths.rs `see`),
    /// asked once.
    #[inline]
    pub fn see<'a>(&self, i: usize, path: &'a str) -> Result<Seen<'a>, i32> {
        let (owner, profile) = self.asker(i, path)?;
        super::paths::see(owner, &profile, path, self.shared(owner, path))
    }

    /// `path` to change, if app `i` may: the rule's answer (paths.rs
    /// `change`), asked once.
    #[inline]
    pub fn change<'a>(&self, i: usize, path: &'a str) -> Result<Writ<'a>, i32> {
        let (owner, profile) = self.asker(i, path)?;
        super::paths::change(owner, &profile, path)
    }

    /// `path` to open, if app `i` may (`open_allowed`), and to change as
    /// well when it was asked about for writing.
    #[inline]
    pub fn see_open<'a>(&mut self, i: usize, path: &'a str, write: bool) -> Result<(Seen<'a>, Option<Writ<'a>>), i32> {
        // Asked once: about a change when it is to write, and a path an app
        // may change it may read.
        let (seen, writ) = if write {
            let writ = self.change(i, path)?;
            (writ.seen(), Some(writ))
        } else {
            (self.see(i, path)?, None)
        };
        self.device_allowed(i, path)?;
        Ok((seen, writ))
    }

    /// Does the policy give app `i` the name `path`? For a /dev/violet/sys
    /// command that stands on one of /tmp's reserved names: a question
    /// about the app, with no file of its own read or changed after it.
    pub fn holds_path(&self, i: usize, path: &str, write: bool) -> bool {
        self.path_allowed(i, path, write).is_ok()
    }

    /// A directory's entries as app `i` may see them (getdents).
    pub fn visible(&self, i: usize, dir: &str, entries: Vec<(String, bool)>) -> Vec<(String, bool)> {
        if dir != "/data" && dir != "/apps" && dir != "/tmp" {
            return entries;
        }
        entries.into_iter().filter(|(n, _)| self.path_allowed(i, &alloc::format!("{}/{}", dir, n), false).is_ok()).collect()
    }

    /// A /dev/violet/sys command app `i` may not give, answered (Err). Ok says whether the command needs `system`
    /// and the app holds it: sysui.rs `may` goes by that for the commands the Sentinel keeps for `system`, so the
    /// Sentinel is asked once.
    pub fn sys_refused(&mut self, i: usize, cmd: &super::sysui::Command) -> Result<bool, String> {
        let Some(cap) = policy::sys_cap_of(cmd.verb, cmd.arg) else { return Ok(false) };
        // Whoever may join a network (Settings) may see which there are, without the location.
        if cap == Cap::Location && cmd.verb == "wifi" && self.holds(i, Cap::WifiAdmin) {
            return Ok(false);
        }
        if self.may(i, cap) { Ok(cap == Cap::System) } else { Err(alloc::format!("error not allowed (needs {})\n", cap.name())) }
    }

    /// The user answered a consent prompt for app `owner` (the trusted UI
    /// calls this): kept in /data/.grants for the next time.
    pub fn record_consent(&mut self, owner: &str, cap: Cap, allow: bool) {
        if cap == Cap::Location && !allow { self.cancel_location(); }
        if cap == Cap::Mic && !allow { self.revoke_mic(owner); }
        self.book.grants.record(owner, cap, allow);
        self.book.told.retain(|t| t.1 != cap.bit());
        self.save_grants();
    }

    /// "consent CAP" in /dev/violet/sys: the app asks ahead. Only a power
    /// its manifest declares and the user has yet to answer raises a prompt;
    /// anything else is the policy's answer as it stands.
    pub fn consent_verb(&mut self, i: usize, cap: Cap) -> Decision {
        let Some((pid, owner)) = self.apps[i].as_ref().map(|a| (a.pid, a.owner.clone())) else { return Decision::Deny };
        match self.app_decision(i, &owner, cap) {
            Decision::Ask => consent(pid, &owner, cap),
            d => d,
        }
    }

    /// The manifest app `name` runs under when it is started as /apps/NAME: the installed
    /// one's, else the image's.
    fn named_profile(&self, name: &str) -> Option<Profile> {
        if let Some(e) = self.store.entry_for_owner(name) {
            return Some(Profile::parse(&e.manifest, Origin::Installed));
        }
        policy::image_manifest(self.book.table, name).map(|m| Profile::parse(m, Origin::Image))
    }

    /// The powers of app `name` that only the person grants (the system's prompt asks for
    /// each: trusted.rs `cap_words`), each with the answer that stands: an installed app's
    /// every consent power its manifest declares, a built-in app's sensitive capabilities.
    fn answers(&self, name: &str) -> Vec<(Cap, Decision)> {
        let Some(p) = self.named_profile(name) else { return Vec::new() };
        policy::CAPS
            .iter()
            .map(|(c, _)| *c)
            .filter(|c| c.bit() & policy::CONSENT != 0 && declares(p.text(), *c))
            .filter(|c| match p.origin {
                Origin::Installed => true,
                Origin::Image => policy::wire::image_consent(*c, declares(p.text(), Cap::Location)),
                Origin::Other => false,
            })
            .map(|c| (c, policy::ask(&p, &self.book.grants, name, c)))
            .collect()
    }

    /// "consents": a line for every app that was asked for a power, "NAME CAP=allow|deny|ask
    /// …" ("none" when no app was); "consents NAME": that app's "CAP=… …" alone.
    pub fn consents(&self, only: Option<&str>) -> String {
        let words = |a: &[(Cap, Decision)]| a.iter().map(|(c, d)| alloc::format!("{}={}", c.name(), answer_word(*d))).collect::<Vec<_>>().join(" ");
        if let Some(name) = only {
            return match self.named_profile(name) {
                Some(_) => alloc::format!("{}\n", words(&self.answers(name))),
                None => String::from("error no such app\n"),
            };
        }
        let mut names: Vec<&str> = self.store.entries.iter().filter(|e| !e.package).map(|e| e.name.as_str()).collect();
        for n in self.book.image_names() {
            if !names.contains(&n) {
                names.push(n);
            }
        }
        let mut out = String::new();
        for name in names {
            let a = self.answers(name);
            if !a.is_empty() {
                out.push_str(&alloc::format!("{} {}\n", name, words(&a)));
            }
        }
        if out.is_empty() { String::from("none\n") } else { out }
    }

    /// "consent-set NAME CAP deny": an answer taken back (Settings › Privacy); "… ask": the app
    /// asks again the next time it needs it. Only the person allows, in the system's prompt:
    /// "allow" is refused here.
    pub fn consent_set(&mut self, name: &str, cap: Cap, to: &str) -> String {
        let answers = self.answers(name);
        if !answers.iter().any(|(c, _)| *c == cap) {
            return String::from("error it was not asked for that\n");
        }
        match to {
            "deny" => self.record_consent(name, cap, false),
            "ask" => {
                // the Sentinel forgets an app's answers together: the others are kept again
                super::trusted_ui::forget_consent(name);
                self.book.grants.forget(name);
                for (c, d) in answers {
                    if c != cap && d != Decision::Ask {
                        self.book.grants.record(name, c, d == Decision::Allow);
                    }
                }
                if cap == Cap::Location {
                    self.cancel_location();
                }
                self.save_grants();
            }
            _ => return String::from("error only the system's prompt allows\n"),
        }
        String::from("ok\n")
    }

    /// A program was installed as app `name` (a new one, or over the old):
    /// it starts with none of the answers given to whatever had that name,
    /// neither those kept in /data/.grants nor this boot's in the trusted UI.
    pub fn forget_consent(&mut self, name: &str) {
        self.cancel_location();
        self.revoke_mic(name);
        super::trusted_ui::forget_consent(name);
        self.book.grants.forget(name);
        self.save_grants();
    }

    /// An execve by app `i` of `path`, which Violet Shield gave `owner`
    /// (shield.rs `owner_of`) and `new_hash` (written since boot): the
    /// identity the new program runs under. Another app's program started
    /// by a non-core app keeps the caller's owner and counts as written
    /// since boot, so it gets the minimal profile (`profile`: not in its
    /// own folder), no image role in the Shield and not Settings' or the
    /// Agent's path checks (policy.rs `exec_crosses`).
    pub fn exec_identity(&self, i: usize, path: &str, owner: String, new_hash: bool) -> (String, bool) {
        let Some(app) = self.apps[i].as_ref() else { return (owner, true) };
        let core = self.subject(i).role & super::shield::ROLE_CORE != 0;
        if policy::exec_crosses(&app.owner, core, path) {
            (app.owner.clone(), true)
        } else {
            (owner, new_hash)
        }
    }

    /// App `name` was uninstalled: the next app of that name starts with
    /// none of its answers and none of its /data.
    pub fn forget_app(&mut self, name: &str) {
        self.forget_consent(name);
        self.wipe(name);
    }
    fn wipe(&mut self, name: &str) {
        self.wipe_data(name);
        self.diary_forget(name);
    }
    fn wipe_data(&mut self, name: &str) {
        for (n, dir) in self.fs.list("/data") {
            if policy::owns_data(name, &n) {
                self.remove_tree(&alloc::format!("/data/{}", n), dir);
            }
        }
    }

    /// How much app `name` keeps in its files, in bytes ("storage NAME"). None:
    /// they are more than are counted while everything else on the phone waits.
    pub fn keeps(&self, name: &str) -> Option<u64> {
        let under = |dir: &str, own: &dyn Fn(&str) -> bool| -> Vec<(String, bool)> {
            self.fs.list(dir).into_iter().filter(|(n, _)| own(n)).map(|(n, d)| (alloc::format!("{}/{}", dir, n), d)).collect()
        };
        let mut work = under("/data", &|n| policy::owns_data(name, n));
        let (mut bytes, mut left) = (0, COUNTED);
        while let Some((path, dir)) = work.pop() {
            left = left.checked_sub(1)?;
            if dir {
                work.extend(under(&path, &|_| true));
            } else {
                bytes += self.fs.stat(&path).map_or(0, |s| s.size as u64);
            }
        }
        Some(bytes)
    }
    /// What app `name` keeps goes, and it stays with what it was allowed
    /// ("install-app .clear NAME"). Whoever asks for that has closed it first:
    /// an app that is open would write all of it again.
    pub fn clear_data(&mut self, name: &str) -> bool {
        self.wipe_data(name);
        super::data::sync(&mut self.fs)
    }

    /// App `name` was installed, replaced or uninstalled (`wipe`: its data
    /// goes too): whatever has that name next starts with none of the answers
    /// given to it. An app of that name that was deleted and might have come
    /// back does not any more, and what it left is not the new one's.
    pub fn settle_app(&mut self, name: &str, wipe: bool) {
        if self.book.removed.as_ref().is_some_and(|r| r.name == name) {
            self.drop_removed();
        }
        if wipe { self.forget_app(name) } else { self.forget_consent(name) }
    }

    // ---- an app that was deleted and may come back (`uninstall NAME undo`) ----

    /// App `name` is about to be deleted: for COMES_BACK_NS its program keeps
    /// its place on the disk and its data stays. What was deleted before it
    /// goes now. False: it cannot come back, or that could not be noted.
    pub fn note_removed(&mut self, name: &str, now: u64) -> bool {
        self.drop_removed();
        let Some(generation) = self.store.keep(name) else { return false };
        let note = alloc::format!("{} {}\n", name, generation);
        if !self.fs.replace(REMOVED, note.as_bytes(), 0) || !super::data::sync(&mut self.fs) {
            self.unnote_removed();
            return false;
        }
        self.book.removed = Some(Removed { name: String::from(name), generation, until: now + COMES_BACK_NS });
        true
    }
    /// It is there again, or it never went: its data is its own.
    pub fn unnote_removed(&mut self) {
        self.store.let_go();
        self.book.removed = None;
        let _ = self.fs.unlink(REMOVED, false);
    }
    /// It does not come back: its data goes, unless the directory still has
    /// it (the power went before it was written without it).
    fn drop_removed(&mut self) {
        let Some(r) = self.book.removed.take() else { return };
        self.store.let_go();
        match self.store.went(&r.name, r.generation) {
            // (nobody can say: at the next start)
            None => return,
            Some(true) => self.wipe(&r.name),
            Some(false) => {}
        }
        let _ = self.fs.unlink(REMOVED, false);
    }
    /// Its time is over (looked at once a second).
    pub fn removed_tick(&mut self, now: u64) {
        if self.book.removed.as_ref().is_some_and(|r| now >= r.until) {
            self.drop_removed();
        }
    }
    /// May app `name` still be taken back?
    pub fn comes_back(&self, name: &str, now: u64) -> bool {
        self.book.removed.as_ref().is_some_and(|r| r.name == name && now < r.until)
    }

    /// Protected removal must establish durable account erasure before the
    /// APPSTORE provenance record can be removed. A bridge failure leaves the
    /// old release guard in force and removal may be retried.
    pub(super) fn erase_protected_data(&mut self, name: &str) -> bool {
        let Some(entries) = self.erase_list("/data") else { return false; };
        for (entry, dir) in entries {
            if policy::owns_data(name, &entry) && !self.erase_tree(&alloc::format!("/data/{entry}"), dir) {
                return false;
            }
        }
        if !super::data::sync(&mut self.fs) { return false; }
        self.erase_list("/data").is_some_and(|entries| {
            entries.into_iter().all(|(entry, _)| !policy::owns_data(name, &entry))
        })
    }

    fn erase_list(&self, path: &str) -> Option<Vec<(String, bool)>> {
        #[cfg(all(target_os = "none", target_arch = "aarch64"))]
        { super::data::list_checked(&super::vfs::Who::RUNTIME, path) }
        #[cfg(not(all(target_os = "none", target_arch = "aarch64")))]
        { self.fs.is_dir(path).then(|| self.fs.list(path)) }
    }

    fn erase_tree(&mut self, path: &str, dir: bool) -> bool {
        let mut work = alloc::vec![(String::from(path), dir, false)];
        while let Some((path, dir, visited)) = work.pop() {
            if dir && !visited {
                let Some(entries) = self.erase_list(&path) else { return false; };
                let index = work.len();
                for (name, child_dir) in entries {
                    work.push((alloc::format!("{path}/{name}"), child_dir, false));
                }
                // Postorder without using Runtime's call stack for untrusted paths.
                work.insert(index, (path, true, true));
            } else if self.fs.unlink(&path, dir).is_err() {
                return false;
            }
        }
        true
    }

    fn remove_tree(&mut self, path: &str, dir: bool) {
        if dir {
            for (n, d) in self.fs.list(path) {
                self.remove_tree(&alloc::format!("{}/{}", path, n), d);
            }
        }
        let _ = self.fs.unlink(path, dir);
    }
    fn save_grants(&mut self) {
        let text = self.book.grants.format();
        let _ = self.fs.replace(GRANTS, text.as_bytes(), 0);
    }
}

/// The trusted UI's consent prompt (trusted_ui.rs). It answers Allow or Deny
/// for this call, or Ask while the prompt waits for the user.
fn consent(pid: u32, owner: &str, cap: Cap) -> Decision {
    super::trusted_ui::request_consent(pid, owner, cap)
}
