//! What the runtime keeps: its apps, their threads and what each waits for.
//!
//! Only the types and what can be asked of them without hardware. Boot, the
//! serve loop, the log page and every `impl Runtime` stay in mod.rs, which
//! re-exports all of this, so the names are where they were.
use alloc::string::String;
use alloc::vec::Vec;

/// `wake`'s result for a thread in Wait::Page: an empty answer to its
/// fault (no system call result is this).
pub const PAGE_RESUME: i32 = i32::MIN;
/// The Home app: started at boot and shown whenever no other app is in front.
pub const HOME_APP: &str = "/apps/home";
/// The built-in Store app, allowed to update/uninstall Store-installed apps.
pub const STORE_APP: &str = "/apps/store";

/// The outcome of the Shield check at the choke point.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Allow,
    Deny,
    /// The app was frozen; the calling thread waits until it thaws.
    Frozen,
    /// The app was ended.
    Killed,
}

pub struct Frozen {
    pub until_ns: u64,
    pub shield_id: u32,
    /// Threads this freeze suspended (the rest were already blocked in a call).
    pub suspended: Vec<usize>,
}

/// Bytes an app has sent on a connection, reported as SOCK_TX.
pub struct TxStat {
    pub pid: u32,
    pub index: usize,
    pub host: String,
    pub port: u16,
    pub pending: u32,
    pub reported: u64,
    pub last_ns: u64,
}

#[derive(Default)]
pub struct Stats {
    pub(super) since: u64,
    /// When the `loop` command last read the meter (device.rs).
    pub(super) meter_asked: u64,
    /// The slowest step of a Runtime poll: its ticks (Wi-Fi, Bluetooth,
    /// network time, USB requests: a program USB starts is loaded here),
    /// focus, touch; and the slowest write-back pass (data.rs `flush`).
    pub(super) slowest_step: [u64; 4],
    pub(super) slowest_poll: u64,
    pub(super) pass_start: u64,
}

impl Stats {
    pub(super) fn step(&mut self, i: usize, ns: u64) {
        self.slowest_step[i] = self.slowest_step[i].max(ns);
    }
}
