//! Pairing-bound screen permission and transfer of one Display-owned frame.
use crate::protocol::*;
use alloc::{format, string::String, vec::Vec};

pub const PATH: &str = "/tmp/.agent-display";
const GRANT_FILE: &str = "/data/.screen-share";
const RELEASE_NS: u64 = 4_000_000_000;

fn request(action: u32, id: u32, requester: u32) -> super::services::Call {
    let mut m = super::services::display::EXECUTE_SCREEN_SNAPSHOT.of(action).with_arg(id);
    m.data_mut()[..4].copy_from_slice(&requester.to_le_bytes());
    m
}

pub fn process_ended(requester: u32) -> super::services::Call {
    request(SNAPSHOT_CANCEL, 0, requester)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Pairing(pub(super) [u8; 96]);

fn off_record(pairing: Pairing) -> [u8; 100] {
    let mut out = [0u8; 100];
    out[..4].copy_from_slice(b"off ");
    out[4..].copy_from_slice(&pairing.0);
    out
}

fn lower_hex(bytes: &[u8]) -> bool {
    bytes.iter().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn pairing_record(bytes: &[u8]) -> Option<Pairing> {
    let text = core::str::from_utf8(bytes).ok()?;
    let peer = text.lines().find_map(|line| line.strip_prefix("peer "))?;
    let generation = text.lines().find_map(|line| line.strip_prefix("pairing "))?;
    if peer.len() != 64 || generation.len() != 32
        || !lower_hex(peer.as_bytes()) || !lower_hex(generation.as_bytes())
    {
        return None;
    }
    let mut key = [0; 96];
    key[..64].copy_from_slice(peer.as_bytes());
    key[64..].copy_from_slice(generation.as_bytes());
    Some(Pairing(key))
}

#[derive(Clone, Copy)]
struct Capture {
    id: u32,
    requester: u32,
    pairing: Option<Pairing>,
    standing: bool,
}

impl Capture {
    fn call(self, action: u32) -> Message {
        super::trusted_ui::call(request(action, self.id, self.requester))
    }
}

#[derive(Default)]
pub struct ScreenAccess {
    // A failed Off save still revokes access for that pairing in this boot.
    blocked: Option<Pairing>,
    unpaired_blocked: bool,
    confirm: Option<Capture>,
    capture: Option<Capture>,
    release: Option<(Capture, u64)>,
    /// Last observed `/data/agent` pairing record (outer None: never read) so `screen-access status` polls
    /// during an in-flight Storage commit do not block the serve loop on `data::settle()`.
    pairing: core::cell::Cell<Option<Option<Pairing>>>,
}

impl super::Runtime {
    pub(super) fn screen_record(&self, path: &str, limit: u64) -> Result<Option<Vec<u8>>, ()> {
        #[cfg(all(target_os = "none", target_arch = "aarch64"))]
        {
            super::data::read_record(path, limit)
        }
        #[cfg(not(all(target_os = "none", target_arch = "aarch64")))]
        {
            #[cfg(target_os = "none")]
            if !super::data::kept() { return Err(()); }
            let Some(stat) = self.fs.stat(path) else { return Ok(None) };
            if stat.size > limit { return Err(()); }
            let bytes = self.fs.contents(path).ok_or(())?;
            if bytes.len() as u64 != stat.size { return Err(()); }
            Ok(Some(bytes.to_vec()))
        }
    }

    fn save_screen_grant(&mut self, bytes: &[u8]) -> bool {
        self.save_pairing_record(GRANT_FILE, bytes)
    }

    pub(super) fn save_pairing_record(&mut self, path: &str, bytes: &[u8]) -> bool {
        #[cfg(target_os = "none")]
        {
            let wrote = self.fs.replace(path, bytes, 0);
            super::data::sync(&mut self.fs);
            wrote && self.fs.saved(path, bytes)
        }
        #[cfg(not(target_os = "none"))]
        {
            self.fs.writable(path, true, true, 0).is_some_and(|file| {
                *file = bytes.to_vec();
                true
            })
        }
    }

    pub(super) fn screenshot_pairing(&self) -> Option<Pairing> {
        let p = self.screen_record("/data/agent", super::vma::FILE_MAX)
            .ok().flatten().as_deref().and_then(pairing_record);
        self.screen_access.pairing.set(Some(p));
        p
    }

    /// Read all the same while this app's question is open: its answer is
    /// kept for the pairing there is now.
    fn screenshot_pairing_for_status(&self, requester: u32) -> Option<Pairing> {
        let asking = self.screen_access.confirm.is_some_and(|c| c.requester == requester);
        let known = self.screen_access.pairing.get().filter(|_| !asking && (super::data::waiting() || super::data::wanted()));
        known.unwrap_or_else(|| self.screenshot_pairing())
    }

    fn screen_granted(&self, pairing: Pairing) -> bool {
        // The record says whom the person's approval was for: this very pairing. A new one,
        // no record, and one that does not read are all no.
        self.screen_access.blocked != Some(pairing)
            && matches!(self.screen_record(GRANT_FILE, 100), Ok(Some(v)) if v == pairing.0)
    }

    // One Settings switch, which only the person's yes on Display's own sheet turns on. Display
    // holds that and refuses without it; the record here binds it to who was paired then.
    // A Mac cannot use the unpaired capture route.
    fn allowed_for(&self, pairing: Option<Pairing>) -> bool {
        super::trusted_ui::screen_allowed() && match pairing {
            Some(p) => self.screen_granted(p),
            None => !self.screen_access.unpaired_blocked
                && matches!(self.screen_record(GRANT_FILE, 100), Ok(Some(v)) if v == b"phone"),
        }
    }

    pub(super) fn phone_screen_allowed(&self) -> bool {
        self.allowed_for(self.screenshot_pairing())
    }

    fn capture_valid(&self, capture: Capture) -> bool {
        self.screenshot_pairing() == capture.pairing && (!capture.standing || self.allowed_for(capture.pairing))
    }

    pub(super) fn cancel_display_capture(&mut self) {
        for capture in [self.screen_access.confirm.take(), self.screen_access.capture.take()].into_iter().flatten() {
            capture.call(SNAPSHOT_CANCEL);
        }
        self.screen_access.release = None;
        let _ = self.fs.unlink(PATH, false);
    }

    /// `settings`, `hub`, `agent`: who asks. Settings changes it; My Violet only says how it stands.
    pub(super) fn screen_access_command<'a>(
        &mut self, requester: u32, [settings, hub, agent]: [bool; 3], mut words: impl Iterator<Item = &'a str>,
    ) -> String {
        match words.next() {
            Some("status") if settings || hub => self.screen_access_status(requester),
            Some("on") if settings => {
                let pairing = self.screenshot_pairing();
                if self.allowed_for(pairing) {
                    return String::from("ok\n");
                }
                self.cancel_display_capture();
                let r = super::trusted_ui::call(request(SNAPSHOT_ASK_GRANT, 0, requester));
                if r.op != OK {
                    return String::from("error display_busy\n");
                }
                self.screen_access.confirm = Some(Capture { id: r.arg, requester, pairing, standing: false });
                String::from("pending\n")
            }
            Some("off") if settings => self.revoke_screen_permission(requester),
            Some("forget") if agent => self.forget_screen_permission(requester),
            Some("release") if agent => {
                let id = words.next().and_then(|id| id.parse().ok());
                if let Some((capture, until)) = self.screen_access.release.filter(|(c, _)| Some(c.id) == id && c.requester == requester) {
                    self.screen_access.release = None;
                    if super::sys::now_ns() < until && self.capture_valid(capture) {
                        return String::from("ok\n");
                    }
                    let _ = self.fs.unlink(PATH, false);
                }
                String::from("error revoked\n")
            }
            _ => String::from("error not allowed\n"),
        }
    }

    fn screen_access_status(&mut self, requester: u32) -> String {
        let pairing = self.screenshot_pairing_for_status(requester);
        let mut save_failed = false;
        if let Some(confirm) = self.screen_access.confirm.filter(|c| c.requester == requester) {
            if confirm.pairing != pairing {
                self.cancel_display_capture();
            } else {
                let r = confirm.call(SNAPSHOT_STATUS);
                if r.op != BUSY {
                    self.screen_access.confirm = None;
                }
                if r.op == OK {
                    let grant = pairing.as_ref().map_or(&b"phone"[..], |p| &p.0[..]);
                    if confirm.call(SNAPSHOT_TAKE_GRANT).op == OK && self.save_screen_grant(grant) {
                        self.screen_access.unpaired_blocked = false;
                        self.screen_access.blocked = None;
                    } else {
                        self.screen_access.blocked = pairing;
                        self.screen_access.unpaired_blocked = pairing.is_none();
                        self.revoke_display_grant(requester);
                        save_failed = true;
                    }
                }
            }
        }
        format!("paired={} on={} save_failed={}\n", pairing.is_some() as u8,
            self.allowed_for(pairing) as u8, save_failed as u8)
    }

    /// Display's own approval goes: whether it is certain to be gone after a restart too.
    fn revoke_display_grant(&self, requester: u32) -> bool {
        super::trusted_ui::call(request(SNAPSHOT_REVOKE_GRANT, 0, requester)).op == OK
    }

    fn revoke_screen_permission(&mut self, requester: u32) -> String {
        let pairing = self.screenshot_pairing();
        self.screen_access.blocked = pairing;
        self.screen_access.unpaired_blocked = true;
        self.cancel_display_capture();
        let gone = self.revoke_display_grant(requester);
        let saved = match pairing {
            Some(p) => {
                let rec = off_record(p);
                self.save_screen_grant(&rec)
            }
            None => self.save_screen_grant(b"off"),
        };
        // (either one kept is enough: both have to say yes)
        if saved || gone {
            String::from("ok\n")
        } else {
            String::from("error revocation not saved\n")
        }
    }

    fn forget_screen_permission(&mut self, requester: u32) -> String {
        self.cancel_display_capture();
        self.revoke_display_grant(requester);
        // The Agent writes the unpaired record before asking us to forget.
        // A failed read must never clear a saved Off.
        let Ok(Some(record)) = self.screen_record("/data/agent", super::vma::FILE_MAX) else {
            return String::from("error pairing unavailable\n");
        };
        let pairing = pairing_record(&record);
        self.screen_access.pairing.set(Some(pairing));
        if let Some(p) = pairing {
            self.screen_access.blocked = Some(p);
            if !self.save_screen_grant(&off_record(p)) {
                return String::from("error revocation not saved\n");
            }
        } else {
            // Only the seed/name record written by Agent confirms an unpair.
            let mut lines = record.split(|&b| b == b'\n');
            let seed = lines.next().and_then(|s| s.strip_prefix(b"seed "));
            if !seed.is_some_and(|s| s.len() == 64 && lower_hex(s))
                || !lines.next().is_some_and(|s| s.starts_with(b"name "))
                || lines.next() != Some(&[][..]) || lines.next().is_some()
            {
                return String::from("error pairing unavailable\n");
            }
            // Do not use an empty preference as a reset marker: it could be a short write.
            if !matches!(self.fs.unlink(GRANT_FILE, false), Ok(()) | Err(super::syscall::ENOENT))
                || !super::data::sync(&mut self.fs)
            {
                return String::from("error revocation not saved\n");
            }
            self.screen_access.blocked = None;
        }
        String::from("ok\n")
    }

    fn begin_display_capture(&mut self, requester: u32, pairing: Option<Pairing>) -> String {
        let _ = self.fs.unlink(PATH, false);
        let standing = self.allowed_for(pairing);
        if !standing {
            return String::from("error denied\n");
        }
        let r = super::trusted_ui::call(request(SNAPSHOT_BEGIN_GRANTED, 0, requester));
        match r.op {
            OK => {
                self.screen_access.capture = Some(Capture { id: r.arg, requester, pairing, standing: true });
                self.screen_access.release = None;
                format!("pending {}\n", r.arg)
            }
            SNAPSHOT_PROTECTED => String::from("error credential_active\n"),
            DENIED => String::from("error display_capture_unavailable\n"),
            _ => String::from("error display_busy\n"),
        }
    }

    pub(super) fn screenshot_display<'a>(&mut self, requester: u32, mut words: impl Iterator<Item = &'a str>) -> String {
        let id = match words.next() {
            None => return String::from("error denied\n"),
            Some("phone") if words.next().is_none() => {
                let current = self.screenshot_pairing();
                return self.begin_display_capture(requester, current);
            }
            Some("paired") => {
                let current = self.screenshot_pairing();
                let supplied = words.next();
                let Some(pairing) = current.filter(|p| supplied.is_some_and(|arg| arg.as_bytes() == p.0)) else {
                    return String::from("error revoked\n");
                };
                if words.next().is_some() {
                    return String::from("error invalid capture request\n");
                }
                return self.begin_display_capture(requester, Some(pairing));
            }
            Some(token) => match token.parse::<u32>() {
                Ok(id) => id,
                Err(_) => return String::from("error invalid capture ID\n"),
            },
        };
        let cancelled = match (words.next(), words.next()) {
            (None, None) => false,
            (Some("cancel"), None) => true,
            _ => return String::from("error usage: screenshot display [ID [cancel]]\n"),
        };
        let Some(capture) = self.screen_access.capture.filter(|c| c.id == id && c.requester == requester) else {
            return String::from("error revoked\n");
        };
        if cancelled || !self.capture_valid(capture) {
            capture.call(SNAPSHOT_CANCEL);
            self.screen_access.capture = None;
            return String::from("error revoked\n");
        }
        let status = capture.call(SNAPSHOT_STATUS);
        if status.op == BUSY {
            return format!("pending {id}\n");
        }
        self.screen_access.capture = None;
        match status.op {
            SNAPSHOT_DECLINED => return String::from("error denied\n"),
            OK => (),
            _ => return String::from("error revoked\n"),
        }

        let mut rgb = Vec::new();
        if rgb.try_reserve_exact(SNAPSHOT_BYTES).is_err() {
            capture.call(SNAPSHOT_CANCEL);
            return String::from("error no_memory\n");
        }
        while rgb.len() < SNAPSHOT_BYTES {
            let r = capture.call(SNAPSHOT_READ);
            let count = (SNAPSHOT_BYTES - rgb.len()).min(40);
            if r.op != OK || r.arg as usize != count {
                rgb.fill(0);
                capture.call(SNAPSHOT_CANCEL);
                return String::from("error revoked\n");
            }
            rgb.extend_from_slice(&r.text()[..count]);
        }
        let Some(file) = self.fs.writable(PATH, true, true, 0) else {
            return String::from("error no screen image\n");
        };
        *file = rgb;
        self.screen_access.release = Some((capture, super::sys::now_ns() + RELEASE_NS));
        format!("ok {SNAPSHOT_W} {SNAPSHOT_H} 720 1600 display\n")
    }
}
