//! Live voice's link policy. Inputs describe the existing paths, never an
//! instruction to turn a radio on. No RSSI threshold implies connectivity.
use std::time::{Duration, Instant};

pub const HEARTBEAT: Duration = Duration::from_secs(1);
pub const STALL: Duration = Duration::from_secs(3);
pub const PROBE_GAP: Duration = Duration::from_secs(5);
pub const FRESH_AUDIO: Duration = Duration::from_millis(500);

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paths {
    /// The selected Wi-Fi network ID, only while it is the default.
    pub wifi: Option<u32>,
    pub cellular: bool,
}

impl Paths {
    pub fn from_status(wifi: &str, cell: &str) -> Self {
        let has = |s: &str, word: &str| s.split_ascii_whitespace().any(|v| v == word);
        let associated = wifi
            .split_ascii_whitespace()
            .find_map(|field| field.strip_prefix("connected=")?.parse::<u32>().ok())
            .filter(|&id| id != 0);
        // WDS is a bitmask (IPv4 = 1, IPv6 = 2). Radio can also carry
        // this IPv4 socket over IPv6 once CLAT is active.
        let usable = match cell.split_ascii_whitespace().find_map(|f| f.strip_prefix("wds=")) {
            Some("1" | "3") => true,
            Some("2") => has(cell, "clat=1"),
            _ => false,
        };
        Self {
            wifi: associated.filter(|_| has(wifi, "hosting=0") && has(cell, "default=0")),
            cellular: has(wifi, "hosting=0")
                && (associated.is_some() || has(cell, "default=1"))
                && usable
                && ["available=1", "enabled=1", "probe=0", "state=online"].iter().all(|field| has(cell, field)),
        }
    }

    // An HTTP busy response proves the relay is reachable, so keep that
    // route. Otherwise try the other path. Even if mobile is the default,
    // binding it prevents a brief Wi-Fi association from moving the call.
    pub fn retry_mobile(self, tls: bool, was_mobile: bool, error: std::io::ErrorKind) -> bool {
        if !self.cellular || !tls {
            return false;
        }
        if error == std::io::ErrorKind::ResourceBusy {
            was_mobile
        } else {
            !was_mobile
        }
    }
}

#[derive(Default)]
pub struct Stability {
    first: Option<(u32, Instant)>,
}

impl Stability {
    // Probes run at least five seconds apart. A failed handshake or a
    // changed route invalidates the entire run of successes.
    pub fn update(&mut self, now: Instant, validated: Option<u32>) -> bool {
        if let Some((id, since)) = self.first {
            if validated == Some(id) {
                return now.saturating_duration_since(since) >= 2 * PROBE_GAP;
            }
        }
        self.first = validated.map(|id| (id, now));
        false
    }
}

#[derive(Default)]
pub struct Heartbeat {
    pending: Option<Instant>,
    last: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    Ping,
    Retry,
}

impl Heartbeat {
    pub fn poll(&mut self, now: Instant, active: bool) -> Step {
        if !active {
            *self = Self::default();
            return Step::Wait;
        }
        if self.pending.is_some_and(|at| now.saturating_duration_since(at) >= STALL) {
            return Step::Retry;
        }
        if self.last.is_none_or(|at| now.saturating_duration_since(at) >= HEARTBEAT) {
            self.pending.get_or_insert(now);
            self.last = Some(now);
            Step::Ping
        } else {
            Step::Wait
        }
    }
    pub fn pong(&mut self) {
        self.pending = None;
    }
}
