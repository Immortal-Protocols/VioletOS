//! The one mesh draw the GPU service may have on the GPU for this runtime:
//! who may call the service meanwhile, and when to ask for the result.
//! Plain data, no IPC (gpu.rs, mod.rs `gpu_tick`); the tests below run it.
//!
//! - A draw is told from every other by its token, which is never used
//!   again: a thread waits for its own draw, whatever became of its slot.
//! - `held`: something else wants the GPU (Home's motion, a parked call).
//!   The game's next draw then parks too, until the pass that finds the GPU
//!   free has run motion and then the parked calls (mod.rs `gpu_turns`), or
//!   the thread just woken would take it back every time.
//! - Parked calls have an order: other calls before draws, then the oldest
//!   first. The runtime makes them itself: a thread sent back to make its
//!   own call again would come behind the next draw, which is already queued.
use super::gpu_lifetime::Stamp;

/// The service signals when a draw retires. These find it if that is lost.
const POLL_BUSY_NS: u64 = 1_000_000;
const POLL_IDLE_NS: u64 = 4_000_000;
/// The service gives a draw up after 350 ms: past this the runtime lets the
/// thread go (the draw's memory stays the service's).
pub const GIVE_UP_NS: u64 = 2_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flight {
    pub token: u64,
    pub client: u32,
    pub seq: u32,
    /// The service's lifetime the draw was made in.
    pub stamp: Option<Stamp>,
    /// When the submit was answered: right after the kick.
    pub since: u64,
    next_poll: u64,
}

/// Where the last picture of a target is, when that is not the target: a mesh
/// draw put it straight into a screen surface (gpu.rs `ioctl_play`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    pub client: u32,
    pub target: u32,
    pub surface: usize,
    /// Its first row there. It has all from that on.
    pub top: u32,
    pub seq: u32,
    pub stage: Stage,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The GPU may be writing it. The back surface is held for it.
    Drawing,
    /// Whole, not shown. The back surface is held for it.
    Drawn,
    /// Handed to Display; whole until the surface is drawn into again.
    Shown,
}

/// flip.rs `SURFACES` (gpu.rs compares).
pub const SURFACES: usize = 3;

pub struct Lane {
    flight: Option<Flight>,
    pub picture: Option<Picture>,
    /// The (client, target) whose picture, new or old, fills the app's rows of
    /// each screen surface, and nothing else does.
    pub filled: [(u32, u32); SURFACES],
    /// The app (its pid) of that picture. It outlives the client: a question
    /// ends the client, and the picture stays on the screen.
    pub whose: [u32; SURFACES],
    /// The pixel of the draw on the GPU, if `settle` had to look at it first.
    pub pixel: Option<u32>,
    next_token: u64,
    held: bool,
    /// Draws asked for so far (`alternate`).
    #[cfg(any(gpu_submit_ab, test))]
    draws: u32,
}

impl Lane {
    pub const fn new() -> Lane {
        Lane {
            flight: None,
            picture: None,
            filled: [(0, 0); SURFACES],
            whose: [0; SURFACES],
            pixel: None,
            next_token: 1,
            held: false,
            #[cfg(any(gpu_submit_ab, test))]
            draws: 0,
        }
    }
    /// Surface `s` gets nothing but a picture of `from`, app `pid`'s.
    pub fn fill(&mut self, s: usize, from: (u32, u32), pid: u32) {
        (self.filled[s], self.whose[s]) = (from, pid);
    }
    /// It may hold anything.
    pub fn spoil(&mut self, s: usize) {
        self.fill(s, (0, 0), 0);
    }
    pub fn busy(&self) -> bool {
        self.flight.is_some()
    }
    /// A draw is on the GPU: the token its thread waits for.
    pub fn submitted(&mut self, now: u64, client: u32, seq: u32, stamp: Option<Stamp>) -> u64 {
        let token = self.next_token;
        self.next_token += 1;
        self.flight = Some(Flight { token, client, seq, stamp, since: now, next_poll: now + POLL_BUSY_NS });
        token
    }
    pub fn flight(&self) -> Option<Flight> {
        self.flight
    }
    /// The service signalled: ask at once.
    pub fn signal(&mut self) {
        if let Some(f) = self.flight.as_mut() {
            f.next_poll = 0;
        }
    }
    /// The draw, if it is time to ask for it.
    pub fn due(&self, now: u64) -> Option<Flight> {
        self.flight.filter(|f| now >= f.next_poll)
    }
    /// Also at once while calls are left parked with the GPU free.
    pub fn next_poll(&self) -> Option<u64> {
        match self.flight {
            Some(f) => Some(f.next_poll),
            None => self.held.then_some(0),
        }
    }
    /// It still runs: ask again later, sooner while the loop is `serving`
    /// calls. False once it has run for too long.
    pub fn running(&mut self, now: u64, serving: bool) -> bool {
        let Some(f) = self.flight.as_mut() else { return false };
        f.next_poll = now + if serving { POLL_BUSY_NS } else { POLL_IDLE_NS };
        now.saturating_sub(f.since) < GIVE_UP_NS
    }
    pub fn finished(&mut self) {
        self.flight = None;
        self.pixel = None;
    }
    pub fn hold(&mut self) {
        self.held = true;
    }
    /// Whether a call may run as it comes.
    pub fn open(&self, draw: bool) -> bool {
        !self.busy() && !(draw && self.held)
    }
    /// A call has to wait: its place among the parked ones.
    pub fn park(&mut self, draw: bool) -> u64 {
        self.held = true;
        self.next_token += 1;
        u64::from(draw) << 63 | self.next_token
    }
    /// Whether to look for a parked call to run. The hold ends with it:
    /// whoever leaves others waiting takes it again.
    pub fn turns(&mut self) -> bool {
        !self.busy() && core::mem::replace(&mut self.held, false)
    }
    /// VIOLET_GPU_SUBMIT=ab: asynchronous and synchronous draws, 120 of each in turn.
    #[cfg(any(gpu_submit_ab, test))]
    pub fn alternate(&mut self) -> bool {
        let first = self.draws / 120 % 2 == 0;
        self.draws = self.draws.wrapping_add(1);
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MS: u64 = 1_000_000;

    #[test]
    fn one_flight_and_tokens_are_never_used_again() {
        let mut l = Lane::new();
        assert!(!l.busy() && l.due(u64::MAX).is_none() && l.next_poll().is_none());
        let mut last = 0;
        for n in 0..1000 {
            let token = l.submitted(n, 7, n as u32, None);
            assert!(token > last && l.busy());
            assert_eq!(l.due(u64::MAX).map(|f| (f.token, f.client, f.seq)), Some((token, 7, n as u32)));
            l.finished();
            assert!(!l.busy());
            last = token;
        }
    }

    #[test]
    fn polls_are_spaced_and_a_signal_asks_at_once() {
        let mut l = Lane::new();
        l.signal(); // a late badge of a draw already collected: nothing to ask
        let t = 50 * MS;
        l.submitted(t, 1, 1, None);
        assert!(l.due(t).is_none(), "not in the pass that submitted it");
        assert_eq!(l.next_poll(), Some(t + MS));
        assert!(l.due(t + MS).is_some());
        assert!(l.running(t + MS, true));
        assert!(l.due(t + 2 * MS - 1).is_none() && l.due(t + 2 * MS).is_some());
        assert!(l.running(t + 2 * MS, false));
        assert!(l.due(t + 6 * MS - 1).is_none() && l.due(t + 6 * MS).is_some());
        l.signal();
        assert!(l.due(t + 2 * MS).is_some());
        // One question per signal: the answer BUSY spaces the next one again.
        assert!(l.running(t + 2 * MS, true));
        assert!(l.due(t + 2 * MS).is_none());
    }

    #[test]
    fn a_draw_that_never_ends_is_given_up_after_two_seconds() {
        let mut l = Lane::new();
        l.submitted(MS, 1, 1, None);
        assert!(l.running(MS + GIVE_UP_NS - 1, false));
        assert!(l.busy());
        assert!(!l.running(MS + GIVE_UP_NS, false));
    }

    #[test]
    fn the_modes_alternate_every_120_draws() {
        let mut l = Lane::new();
        let modes: Vec<bool> = (0..480).map(|_| l.alternate()).collect();
        assert!(modes.chunks(120).enumerate().all(|(k, c)| c.iter().all(|&m| m == (k % 2 == 0))));
    }

    #[test]
    fn a_hold_lasts_until_a_pass_with_the_gpu_free() {
        let mut l = Lane::new();
        assert!(!l.turns(), "nobody waits");
        l.submitted(0, 1, 1, None);
        l.hold();
        assert!(!l.turns(), "the draw still runs: nobody had a turn");
        assert!(!l.open(false) && !l.open(true));
        l.finished();
        assert!(l.open(false) && !l.open(true), "the next draw waits for the pass");
        assert_eq!(l.next_poll(), Some(0), "and the loop does not sleep on it");
        assert!(l.turns() && !l.turns());
        assert!(l.open(true) && l.next_poll().is_none());
    }

    #[test]
    fn other_calls_go_before_draws_and_then_the_oldest() {
        let mut l = Lane::new();
        l.submitted(0, 1, 1, None);
        let places = [true, false, true, false].map(|draw| l.park(draw));
        let mut order = places;
        order.sort();
        assert_eq!(order, [1, 3, 0, 2].map(|k| places[k]));
    }
}
