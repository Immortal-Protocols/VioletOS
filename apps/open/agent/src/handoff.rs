//! Live voice's link policy. Inputs describe the existing paths, never an
//! instruction to turn a radio on. No RSSI threshold implies connectivity.
use std::time::{Duration,Instant};

pub const HEARTBEAT: Duration = Duration::from_secs(1);
pub const STALL: Duration = Duration::from_secs(3);
pub const PROBE_GAP: Duration = Duration::from_secs(5);
pub const FRESH_AUDIO: Duration = Duration::from_millis(500);

#[derive(Default,Clone,Copy,Debug,PartialEq,Eq)]
pub struct Paths {
    pub wifi: bool,
    pub cellular: bool,
}

impl Paths {
    pub fn from_status(wifi: &str, cell: &str) -> Self {
        let has = |s:&str, word:&str| s.split_ascii_whitespace().any(|v| v == word);
        let associated = wifi.split_ascii_whitespace().find_map(|field|
            field.strip_prefix("connected=")?.parse::<u32>().ok()).unwrap_or(0) != 0;
        // WDS is a bitmask (IPv4 = 1, IPv6 = 2). Radio can also carry
        // this IPv4 socket over IPv6 once CLAT is active.
        let usable = match cell.split_ascii_whitespace().find_map(|f| f.strip_prefix("wds=")) {
            Some("1" | "3") => true,
            Some("2") => has(cell, "clat=1"),
            _ => false,
        };
        Self {
            wifi: associated && has(wifi,"hosting=0") && has(cell,"default=0"),
            cellular: has(wifi,"hosting=0") && (associated || has(cell,"default=1"))
                && usable && ["available=1","enabled=1","probe=0","state=online"]
                    .iter().all(|field| has(cell,field)),
        }
    }

    // A pin on an already-default cellular bearer also keeps a brief
    // re-association from taking the call back to Wi-Fi prematurely.
    pub fn try_mobile(self, active: bool, tls: bool, was_mobile: bool) -> bool {
        active && tls && self.cellular && !was_mobile
    }
}

#[derive(Default)]
pub struct Stability {
    first: Option<Instant>,
}

impl Stability {
    // Probes run at least five seconds apart. A failed handshake or a
    // changed route invalidates the entire run of successes.
    pub fn update(&mut self, now: Instant, valid: bool) -> bool {
        if !valid { self.first = None; return false; }
        now.saturating_duration_since(*self.first.get_or_insert(now)) >= 2*PROBE_GAP
    }
}

#[derive(Default)]
pub struct Heartbeat {
    pending: Option<Instant>,
    last: Option<Instant>,
}

#[derive(Debug,PartialEq,Eq)]
pub enum Step { Wait, Ping, Retry }

impl Heartbeat {
    pub fn poll(&mut self, now: Instant, active: bool) -> Step {
        if !active { *self = Self::default(); return Step::Wait; }
        if self.pending.is_some_and(|at| now.saturating_duration_since(at)>=STALL) {
            return Step::Retry;
        }
        if self.last.is_none_or(|at| now.saturating_duration_since(at)>=HEARTBEAT) {
            self.pending.get_or_insert(now);
            self.last = Some(now);
            Step::Ping
        } else { Step::Wait }
    }
    pub fn pong(&mut self) { self.pending = None; }
}
