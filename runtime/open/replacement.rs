//! A paired Agent update may refresh the exact visible app in place.
//! Only Display's last scanout survives; no old buffers or input are reused.
use alloc::string::String;

#[derive(Clone, Copy, Default)]
pub struct Eligibility {
    pub paired_agent: bool,
    pub exact_front: bool,
    pub framed: bool,
    pub focused: bool,
    pub awake: bool,
    pub uncovered: bool,
    pub stable: bool,
    pub released: bool,
}
impl Eligibility {
    pub fn allowed(self) -> bool {
        self.paired_agent && self.exact_front && self.framed && self.focused
            && self.awake && self.uncovered && self.stable && self.released
    }
}

pub struct Replacement { pid: u32, until: u64 }
impl Replacement {
    pub fn launched(pid: u32, now: u64) -> Self {
        Self { pid, until: now.saturating_add(3_000_000_000) }
    }
    pub fn first_frame(&self, pid: u32) -> bool { self.pid == pid }
    pub fn deadline(&self) -> u64 { self.until }
    pub fn expired(&self, now: u64, available: bool) -> bool { !available || now >= self.until }
    /// Never turn a contact on old controls into a press on new controls.
    /// The system edges remain an immediate escape to Home.
    pub fn home_contact(x: i32, y: i32, down: bool) -> bool {
        use super::app_motion::{W, H, EDGE, MARGIN};
        down && (0..W).contains(&x) && ((0..super::sysui::BAND_H as i32).contains(&y)
            || (H - EDGE - MARGIN..H).contains(&y))
    }
}

/// Consume one legacy explicit open after automatic refresh, even if the
/// user has since gone Home. Never resurrect the app on a delayed duplicate.
pub struct Receipt { path: String, agent: u32, until: u64 }
impl Receipt {
    pub fn new(path: String, agent: u32, now: u64) -> Self {
        Self { path, agent, until: now.saturating_add(5_000_000_000) }
    }
    pub fn matches(&self, path: &str, agent: u32, now: u64, explicit: bool) -> bool {
        // An explicit reopen must neither be swallowed nor consume the pending automatic launch.
        !explicit && self.path == path && self.agent == agent && now < self.until
    }
}
