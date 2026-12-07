//! Pairing-bound screen permission and transfer of one Display-owned frame.
use crate::protocol::*;
use alloc::{format, string::String, vec::Vec};

pub const PATH: &str = "/tmp/.agent-display";
const GRANT_FILE: &str = "/data/.screen-share";
const RELEASE_NS: u64 = 4_000_000_000;

fn request(action: u32, id: u32, requester: u32) -> Message {
    let mut m = Message::new(EXECUTE, SCREEN_SNAPSHOT, action).with_arg(id);
    m.data[..4].copy_from_slice(&requester.to_le_bytes());
    m
}

pub fn process_ended(requester: u32) -> Message {
    request(SNAPSHOT_CANCEL, 0, requester)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Pairing([u8; 96]);

fn pairing_record(bytes: &[u8]) -> Option<Pairing> {
    let text = core::str::from_utf8(bytes).ok()?;
    let peer = text.lines().find_map(|line| line.strip_prefix("peer "))?;
    let generation = text.lines().find_map(|line| line.strip_prefix("pairing "))?;
    if peer.len() != 64 || generation.len() != 32
        || !peer.bytes().chain(generation.bytes()).all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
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
    // A failed Off save still revokes access in this boot.
    blocked: bool,
    confirm: Option<Capture>,
    capture: Option<Capture>,
    release: Option<(Capture, u64)>,
}

impl super::Runtime {
    #[cfg(target_os = "none")]
    fn screen_file<R>(&self, path: &str, read: impl FnOnce(&[u8]) -> R) -> Option<R> {
        self.fs.with(path, read)
    }

    #[cfg(not(target_os = "none"))]
    fn screen_file<R>(&self, path: &str, read: impl FnOnce(&[u8]) -> R) -> Option<R> {
        self.fs.contents(path).map(read)
    }

    fn save_screen_grant(&mut self, bytes: &[u8]) -> bool {
        #[cfg(target_os = "none")]
        {
            let wrote = self.fs.replace(GRANT_FILE, bytes, 0);
            super::data::sync(&mut self.fs);
            wrote && self.fs.saved(GRANT_FILE, bytes)
        }
        #[cfg(not(target_os = "none"))]
        {
            self.fs.writable(GRANT_FILE, true, true, 0).is_some_and(|file| {
                *file = bytes.to_vec();
                true
            })
        }
    }

    fn screenshot_pairing(&self) -> Option<Pairing> {
        self.screen_file("/data/agent", pairing_record).flatten()
    }

    fn screen_granted(&self, pairing: Pairing) -> bool {
        !self.screen_access.blocked
            && self.screen_file(GRANT_FILE, |saved| saved == pairing.0) == Some(true)
    }

    fn capture_valid(&self, capture: Capture) -> bool {
        capture.pairing.is_none_or(|pairing| {
            self.screenshot_pairing() == Some(pairing)
                && (!capture.standing || self.screen_granted(pairing))
        })
    }

    pub(super) fn cancel_display_capture(&mut self) {
        for capture in [self.screen_access.confirm.take(), self.screen_access.capture.take()].into_iter().flatten() {
            capture.call(SNAPSHOT_CANCEL);
        }
        self.screen_access.release = None;
        let _ = self.fs.unlink(PATH, false);
    }

    pub(super) fn screen_access_command<'a>(
        &mut self, requester: u32, settings: bool, agent: bool, mut words: impl Iterator<Item = &'a str>,
    ) -> String {
        match words.next() {
            Some("status") if settings => self.screen_access_status(requester),
            Some("on") if settings => {
                let Some(pairing) = self.screenshot_pairing() else { return String::from("error pair first\n") };
                if self.screen_granted(pairing) {
                    return String::from("ok\n");
                }
                self.cancel_display_capture();
                let r = super::trusted_ui::call(request(SNAPSHOT_ASK_GRANT, 0, requester));
                if r.op != OK {
                    return String::from("error display_busy\n");
                }
                self.screen_access.confirm = Some(Capture { id: r.arg, requester, pairing: Some(pairing), standing: false });
                String::from("pending\n")
            }
            Some("off") if settings => self.revoke_screen_permission(),
            Some("forget") if agent => self.revoke_screen_permission(),
            Some("release") if agent => {
                let id = words.next().and_then(|id| id.parse().ok());
                if let Some((capture, until)) = self.screen_access.release.filter(|(c, _)| Some(c.id) == id && c.requester == requester) {
                    self.screen_access.release = None;
                    if super::sys::now_ns() < until && self.capture_valid(capture) {
                        return String::from("ok\n");
                    }
                }
                String::from("error revoked\n")
            }
            _ => String::from("error not allowed\n"),
        }
    }

    fn screen_access_status(&mut self, requester: u32) -> String {
        let pairing = self.screenshot_pairing();
        let mut save_failed = false;
        if let Some(confirm) = self.screen_access.confirm.filter(|c| c.requester == requester) {
            if confirm.pairing != pairing {
                self.cancel_display_capture();
            } else {
                let r = confirm.call(SNAPSHOT_STATUS);
                if r.op != BUSY {
                    self.screen_access.confirm = None;
                }
                if r.op == OK && confirm.call(SNAPSHOT_TAKE_GRANT).op == OK {
                    self.screen_access.blocked = !self.save_screen_grant(&pairing.unwrap().0);
                    save_failed = self.screen_access.blocked;
                }
            }
        }
        format!("paired={} on={} save_failed={}\n", pairing.is_some() as u8,
            pairing.is_some_and(|p| self.screen_granted(p)) as u8, save_failed as u8)
    }

    fn revoke_screen_permission(&mut self) -> String {
        self.screen_access.blocked = true;
        self.cancel_display_capture();
        if self.save_screen_grant(b"off") {
            String::from("ok\n")
        } else {
            String::from("error revocation not saved\n")
        }
    }

    fn begin_display_capture(&mut self, requester: u32, pairing: Option<Pairing>) -> String {
        let standing = pairing.is_some_and(|p| self.screen_granted(p));
        let operation = if standing { SNAPSHOT_BEGIN_GRANTED } else { SNAPSHOT_BEGIN };
        let r = super::trusted_ui::call(request(operation, 0, requester));
        match r.op {
            OK => {
                self.screen_access.capture = Some(Capture { id: r.arg, requester, pairing, standing });
                self.screen_access.release = None;
                let _ = self.fs.unlink(PATH, false);
                format!("pending {}\n", r.arg)
            }
            SNAPSHOT_PROTECTED => String::from("error credential_active\n"),
            DENIED => String::from("error display_capture_unavailable\n"),
            _ => String::from("error display_busy\n"),
        }
    }

    pub(super) fn screenshot_display<'a>(&mut self, requester: u32, mut words: impl Iterator<Item = &'a str>) -> String {
        let id = match words.next() {
            None => return self.begin_display_capture(requester, None),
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
