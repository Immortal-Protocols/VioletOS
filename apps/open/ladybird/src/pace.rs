//! How fast Ladybird opens connections while another app is in front.
//!
//! Violet Shield quarantines an app that opens too many connections from the
//! background (runtime/open/shield.rs: 30 at once, then 30 a minute), and a
//! quarantine also cuts it off once it is back in front. A page still loading
//! when the user leaves, in several tabs say, could reach that. So behind
//! another app Ladybird stays well under the limit, and the rest of the page
//! waits. In front nothing waits: the Shield does not count there either.
//!
//! No clock and no thread here, so the Shield's integration test runs this
//! same code against the real limit (tests/integration/scenarios/shield.rs).

pub const BURST: u64 = 20;
pub const PER_MIN: u64 = 20;
const COST_MS: u64 = 60_000 / PER_MIN;

pub struct Pace {
    behind: bool,
    /// Milliseconds of refill saved up; a connection takes `COST_MS`.
    saved_ms: u64,
    at_ms: u64,
}

impl Pace {
    pub const fn new() -> Pace {
        Pace { behind: false, saved_ms: BURST * COST_MS, at_ms: 0 }
    }
    pub fn set_behind(&mut self, behind: bool) {
        self.behind = behind;
    }
    /// A connection is wanted. None: open it now. Otherwise ask again after
    /// this many milliseconds, or once the app is in front.
    pub fn take(&mut self, now_ms: u64) -> Option<u64> {
        if !self.behind {
            return None;
        }
        self.saved_ms = (self.saved_ms + now_ms.saturating_sub(self.at_ms)).min(BURST * COST_MS);
        self.at_ms = now_ms;
        if self.saved_ms < COST_MS {
            return Some(COST_MS - self.saved_ms);
        }
        self.saved_ms -= COST_MS;
        None
    }
}
