//! Runtime-side ownership state, independent of IPC and device registers.
//! IDs are allocated by the runtime's non-wrapping allocator. A retired ID
//! never becomes live again; only a new open can acquire a new Vulkan lease.
extern crate alloc;
use super::proto::{APP_LIVES, APP_REGAIN_MS};
use alloc::{string::String, vec::Vec};
const REGAIN_NS: u64 = APP_REGAIN_MS * 1_000_000;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Live,
    Paused,
    Retiring,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub client: u32,
    pub generation: u64,
}
#[derive(Clone, Copy, Debug)]
struct Session {
    owner: usize,
    /// Whose failures these are: an index of `accounts`.
    account: Option<usize>,
    id: u32,
    generation: u64,
    vulkan: bool,
    developer_game: bool,
    /// The service made something for it: only then is there anything to destroy.
    used: bool,
    phase: Phase,
    /// Its app is gone: what still fails of it is not its successor's.
    closed: bool,
}
pub struct Registry {
    sessions: Vec<Session>,
    last_id: u32,
    retry_after: u32,
    paused: Vec<usize>,
    /// The owner of each draw that ended a GPU generation. Gone with the owner.
    failures: Vec<usize>,
    /// The same by app, for all its processes. Kept across fork, exec and exit.
    accounts: Vec<Account>,
    /// By app, over all its runs: when its failures will all be regained. No
    /// start of it, by whomever, changes this. Gone when that time has come.
    spent: Vec<(String, u64)>,
}
struct Account {
    app: String,
    /// Of an earlier run (`forgive`), until its last session is gone.
    past: bool,
    failures: usize,
}
/// After so many an app gets no GPU until it starts again. And after
/// `APP_LIVES`, however often it starts, none for a while: the service brings the
/// GPU back a limited number of times (proto.rs `GPU_LIVES`), and those are
/// everybody's.
const FAILURES: usize = 2;
impl Registry {
    pub const fn new() -> Self {
        Self {
            sessions: Vec::new(),
            last_id: 0,
            retry_after: 0,
            paused: Vec::new(),
            failures: Vec::new(),
            accounts: Vec::new(),
            spent: Vec::new(),
        }
    }
    /// `register`, for a process of the app `account`.
    pub fn register_as(&mut self, owner: usize, id: u32, account: &str) -> bool {
        if !self.register(owner, id) {
            return false;
        }
        let at = self.accounts.iter().position(|a| !a.past && a.app == account).unwrap_or_else(|| {
            let free = (0..self.accounts.len()).find(|&n| self.accounts[n].past && self.sessions.iter().all(|s| s.account != Some(n)));
            let new = Account { app: account.into(), past: false, failures: 0 };
            match free {
                Some(at) => self.accounts[at] = new,
                None => self.accounts.push(new),
            }
            free.unwrap_or(self.accounts.len() - 1)
        });
        self.sessions.last_mut().unwrap().account = Some(at);
        true
    }
    pub fn barred_app(&self, account: &str, now: u64) -> bool {
        self.accounts.iter().any(|a| !a.past && a.app == account && a.failures >= FAILURES) || self.used_up(account, now)
    }
    /// One more failure of the app would be more than it has.
    fn used_up(&self, account: &str, now: u64) -> bool {
        self.spent.iter().any(|s| s.0 == account && s.1.saturating_sub(now) > (APP_LIVES - 1) * REGAIN_NS)
    }
    /// A draw of the app failed since it last had a clean slate.
    pub fn has_failed(&self, account: &str) -> bool {
        self.accounts.iter().any(|a| !a.past && a.app == account && a.failures > 0)
    }
    /// The app's last process ended, or a person started it again: a clean
    /// slate for what it opens from now on. Sessions it has keep the old count,
    /// and the app what it has `spent`.
    pub fn forgive(&mut self, account: &str) {
        if let Some(a) = self.accounts.iter_mut().find(|a| !a.past && a.app == account) {
            a.past = true;
        }
    }
    pub fn register(&mut self, owner: usize, id: u32) -> bool {
        if id <= self.last_id {
            return false;
        }
        self.last_id = id;
        // Nothing is destroyed while a draw runs. Descriptors opened and closed
        // meanwhile must not pile up: those the service never heard of just go.
        // It has room for a few clients (proto.rs MAX_3D_CLIENTS), which bounds the rest.
        self.sessions.retain(|s| s.used || s.phase != Phase::Retiring);
        self.sessions.push(Session {
            owner,
            account: None,
            id,
            generation: 1,
            vulkan: false,
            developer_game: false,
            used: false,
            phase: if self.paused.contains(&owner) {
                Phase::Paused
            } else {
                Phase::Live
            },
            closed: false,
        });
        true
    }
    /// A draw of `id` failed.
    pub fn failed(&mut self, id: u32, now: u64) {
        if let Some(at) = self.sessions.iter().find(|s| s.id == id).and_then(|s| s.account) {
            self.accounts[at].failures += 1;
            let app = self.accounts[at].app.clone();
            self.spent.retain(|s| s.1 > now);
            match self.spent.iter_mut().find(|s| s.0 == app) {
                Some(s) => s.1 = s.1.saturating_add(REGAIN_NS),
                None => self.spent.push((app.clone(), now.saturating_add(REGAIN_NS))),
            }
            // Descriptors it opened before are not asked again: they go too,
            // and those of its other runs if the app has no more to spend.
            let (run, all) = (self.accounts[at].failures >= FAILURES, self.used_up(&app, now));
            for s in self.sessions.iter_mut().filter(|s| s.phase != Phase::Retiring) {
                if s.account.is_some_and(|n| run && n == at || all && self.accounts[n].app == app) {
                    Self::invalidate(s, Phase::Retiring);
                }
            }
        }
        if let Some(s) = self.sessions.iter().find(|s| s.id == id && !s.closed) {
            self.failures.push(s.owner);
        }
    }
    pub fn barred(&self, owner: usize) -> bool {
        self.failures.iter().filter(|&&o| o == owner).count() >= FAILURES
    }
    pub fn phase(&self, id: u32) -> Option<Phase> {
        self.sessions.iter().find(|s| s.id == id).map(|s| s.phase)
    }
    pub fn ticket(&self, id: u32) -> Option<Ticket> {
        self.sessions
            .iter()
            .find(|s| s.id == id && s.phase == Phase::Live)
            .map(|s| Ticket {
                client: id,
                generation: s.generation,
            })
    }
    pub fn accepts(&self, t: Ticket) -> bool {
        self.ticket(t.client) == Some(t)
    }
    pub fn mark_used(&mut self, id: u32) {
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
            s.used = true;
        }
    }
    #[cfg(test)]
    pub fn mark_vulkan(&mut self, id: u32) -> bool {
        self.mark_program(id, false)
    }
    pub fn mark_program(&mut self, id: u32, developer: bool) -> bool {
        let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == id && s.phase == Phase::Live)
        else {
            return false;
        };
        (s.vulkan, s.used) = (true, true);
        s.developer_game |= developer;
        true
    }
    fn invalidate(s: &mut Session, next: Phase) {
        s.phase = next;
        match s.generation.checked_add(1) {
            Some(n) => s.generation = n,
            None => s.phase = Phase::Retiring,
        }
    }
    pub fn retire_developer_games(&mut self) {
        for s in self.sessions.iter_mut().filter(|s| s.developer_game && s.phase == Phase::Live) {
            Self::invalidate(s, Phase::Retiring);
        }
    }
    pub fn suspend(&mut self, owner: usize) {
        if !self.paused.contains(&owner) {
            self.paused.push(owner);
        }
        for s in self
            .sessions
            .iter_mut()
            .filter(|s| s.owner == owner && s.phase != Phase::Retiring)
        {
            if s.phase == Phase::Live {
                Self::invalidate(
                    s,
                    if s.vulkan {
                        Phase::Retiring
                    } else {
                        Phase::Paused
                    },
                );
            }
        }
    }
    pub fn resume(&mut self, owner: usize) {
        self.paused.retain(|&o| o != owner);
        for s in self
            .sessions
            .iter_mut()
            .filter(|s| s.owner == owner && s.phase == Phase::Paused)
        {
            Self::invalidate(s, Phase::Live);
        }
    }
    pub fn retire(&mut self, id: u32) {
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == id && s.phase != Phase::Retiring)
        {
            Self::invalidate(s, Phase::Retiring);
        }
    }
    pub fn close_owner(&mut self, owner: usize) {
        // The slot may be reused before client destruction is acknowledged.
        // Its successor must not inherit focus loss. Old IDs stay retired.
        self.paused.retain(|&o| o != owner);
        self.failures.retain(|&o| o != owner);
        self.sessions.iter_mut().filter(|s| s.owner == owner).for_each(|s| s.closed = true);
        for s in self
            .sessions
            .iter_mut()
            .filter(|s| s.owner == owner && s.phase != Phase::Retiring)
        {
            Self::invalidate(s, Phase::Retiring);
        }
    }
    /// Whoever had something at the service has lost it. A client it never heard
    /// of has not: the next game may have opened the GPU while the old one's
    /// draw was failing.
    pub fn backend_lost(&mut self) {
        for s in &mut self.sessions {
            if s.used && s.phase != Phase::Retiring {
                Self::invalidate(s, Phase::Retiring);
            }
        }
    }
    /// Return at most two clients per runtime tick. IDs are always inserted
    /// in increasing order. Use a cursor rather than allocating, sorting or
    /// retaining a borrow while making the destroy IPC. A busy client cannot
    /// starve later requests, even when its neighbour has already retired.
    /// A Vulkan client goes first: it may have the one mesh lease, which the
    /// next game waits for. It takes one place of the two, never both.
    pub fn retry_batch(&mut self) -> [u32; 2] {
        let first = self.sessions.iter().find(|s| s.vulkan && s.phase == Phase::Retiring).map_or(0, |s| s.id);
        let mut ids = [first, 0];
        let mut count = usize::from(first != 0);
        let split = self.sessions.partition_point(|s| s.id <= self.retry_after);
        for session in self.sessions[split..].iter().chain(&self.sessions[..split]) {
            if session.phase != Phase::Retiring || session.id == first {
                continue;
            }
            ids[count] = session.id;
            self.retry_after = session.id;
            count += 1;
            if count == 2 {
                break;
            }
        }
        ids
    }
    #[cfg(test)]
    pub fn pending(&self) -> Vec<u32> {
        self.sessions
            .iter()
            .filter(|s| s.phase == Phase::Retiring)
            .map(|s| s.id)
            .collect()
    }
    /// Only a successful trusted DESTROY_CLIENT reply proves its resources retired.
    pub fn acknowledge(&mut self, id: u32, success: bool) {
        if success {
            self.sessions
                .retain(|s| !(s.id == id && s.phase == Phase::Retiring));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_new_process_can_use_the_same_slot_while_old_clients_retire() {
        for lost_focus in [false, true] {
            let mut r = Registry::new();
            assert!(r.register(2, 1));
            let ticket = r.ticket(1).unwrap();
            assert!(r.mark_vulkan(1));
            r.suspend(3);
            if lost_focus {
                r.suspend(2);
                r.suspend(2);
                assert!(r.register(2, 2));
                assert!(r.ticket(2).is_none());
            }
            r.close_owner(2);
            r.acknowledge(1, false);
            assert!(r.register(2, 3));
            assert!(r.ticket(3).is_some());
            assert!(!r.accepts(ticket));
            assert_eq!(r.phase(1), Some(Phase::Retiring));
            assert!(r.register(3, 4));
            assert!(r.ticket(4).is_none());
            r.acknowledge(1, true);
            assert_eq!(r.phase(1), None);
            assert!(r.ticket(3).is_some());
        }
    }
    #[test]
    fn busy_sessions_do_not_starve_later_owners() {
        let mut r = Registry::new();
        assert_eq!(r.retry_batch(), [0, 0]);
        for id in 1..=5 {
            assert!(r.register(1, id));
            r.mark_used(id);
            r.retire(id);
        }
        assert_eq!(r.retry_batch(), [1, 2]);
        r.acknowledge(2, true);
        assert_eq!(r.retry_batch(), [3, 4]);
        r.acknowledge(4, false);
        assert_eq!(r.retry_batch(), [5, 1]);
        r.acknowledge(1, true);
        r.acknowledge(4, true);
        r.acknowledge(5, true);
        assert_eq!(r.retry_batch(), [3, 0]);
    }
    #[test]
    fn closed_clients_the_service_never_heard_of_do_not_pile_up() {
        let mut r = Registry::new();
        r.register(1, 1);
        r.mark_vulkan(1);
        r.register(1, 2);
        r.mark_used(2);
        for id in 3..10_000 {
            assert!(r.register(2, id));
            r.retire(id);
        }
        assert_eq!(r.pending(), [9_999]);
        // One still open is kept, whatever is opened after it.
        r.register(2, 10_000);
        r.register(2, 10_001);
        assert_eq!((r.phase(10_000), r.phase(1), r.phase(2)), (Some(Phase::Live), Some(Phase::Live), Some(Phase::Live)));
        r.backend_lost();
        r.register(2, 10_002);
        assert_eq!(r.pending(), [1, 2], "what the service made is destroyed by it alone");
    }
    #[test]
    fn only_developer_leases_are_retired_on_revocation() {
        let mut r = Registry::new();
        assert!(r.register(1, 1) && r.register(2, 2));
        assert!(r.mark_program(1, true) && r.mark_program(2, false));
        r.retire_developer_games();
        assert_eq!(r.phase(1), Some(Phase::Retiring));
        assert_eq!(r.phase(2), Some(Phase::Live));
    }
    #[test]
    fn a_vulkan_client_is_destroyed_first_and_starves_nobody() {
        let mut r = Registry::new();
        for id in 1..=6 {
            r.register(1, id);
            r.mark_used(id);
        }
        r.mark_vulkan(5);
        r.close_owner(1);
        // It stays busy: the others are still each asked for in turn.
        assert_eq!([r.retry_batch(), r.retry_batch(), r.retry_batch()], [[5, 1], [5, 2], [5, 3]]);
        assert_eq!([r.retry_batch(), r.retry_batch(), r.retry_batch()], [[5, 4], [5, 6], [5, 1]]);
        r.acknowledge(5, true);
        assert_eq!(r.retry_batch(), [2, 3]);
    }
    #[test]
    fn retained_legacy_descriptor_resumes_but_old_completion_does_not() {
        let mut r = Registry::new();
        assert!(r.register(2, 17));
        let old = r.ticket(17).unwrap();
        r.suspend(2);
        assert_eq!(r.phase(17), Some(Phase::Paused));
        assert!(!r.accepts(old));
        r.resume(2);
        assert!(r.ticket(17).is_some());
        assert!(!r.accepts(old));
    }
    #[test]
    fn vulkan_target_never_revives_even_after_cleanup_failure() {
        let mut r = Registry::new();
        r.register(2, 17);
        r.mark_vulkan(17);
        let old = r.ticket(17).unwrap();
        r.suspend(2);
        r.acknowledge(17, false);
        r.resume(2);
        assert!(!r.accepts(old));
        assert_eq!(r.pending(), [17]);
        r.acknowledge(17, true);
        assert_eq!(r.phase(17), None);
        assert!(!r.register(2, 17));
        r.register(2, 18);
        assert!(r.ticket(18).is_some());
        assert!(!r.accepts(old));
    }
    #[test]
    fn reset_retires_all_and_app_slot_reuse_cannot_accept_old_ticket() {
        let mut r = Registry::new();
        r.register(1, 4);
        r.mark_used(4);
        let old = r.ticket(4).unwrap();
        r.backend_lost();
        r.resume(1);
        assert!(!r.accepts(old));
        r.acknowledge(4, true);
        r.register(1, 5);
        assert!(!r.accepts(old));
    }
    #[test]
    fn a_lost_gpu_leaves_a_client_alone_that_has_nothing_there() {
        let mut r = Registry::new();
        r.register(1, 1);
        r.mark_vulkan(1);
        r.register(2, 2);
        r.register(3, 3);
        r.suspend(3);
        r.backend_lost();
        assert_eq!([1, 2, 3].map(|id| r.phase(id)), [Some(Phase::Retiring), Some(Phase::Live), Some(Phase::Paused)]);
    }
    #[test]
    fn an_app_whose_draws_keep_failing_gets_no_gpu_until_it_starts_again() {
        let mut r = Registry::new();
        for id in 1..=2 {
            assert!(!r.barred(1));
            r.register(1, id);
            r.mark_vulkan(id);
            r.backend_lost();
            r.failed(id, 0);
            r.acknowledge(id, true);
        }
        assert!(r.barred(1) && !r.barred(2));
        r.failed(1, 0); // (long gone)
        r.close_owner(2);
        assert!(r.barred(1));
        r.close_owner(1);
        assert!(!r.barred(1));
    }
    #[test]
    fn a_draw_that_fails_after_its_app_ended_is_not_the_next_apps() {
        for already in [false, true] {
            let mut r = Registry::new();
            r.register(1, 1);
            r.mark_vulkan(1);
            if already {
                r.retire(1);
            }
            r.close_owner(1);
            r.backend_lost();
            r.failed(1, 0);
            r.register(1, 2);
            r.failed(2, 0);
            assert!(!r.barred(1));
            r.failed(2, 0);
            assert!(r.barred(1));
        }
    }
    #[test]
    fn a_forgiven_app_starts_over_and_its_old_sessions_do_not() {
        let mut r = Registry::new();
        for id in 1..=4 {
            assert!(r.register_as(1, id, "game"));
        }
        assert!(!r.has_failed("game"));
        r.failed(1, 0);
        assert!(r.has_failed("game") && !r.has_failed("other"));
        r.forgive("game");
        assert!(!r.has_failed("game"));
        // In another process of the app, with one of the last run still there.
        assert!(r.register_as(2, 5, "game") && r.register_as(3, 6, "other"));
        r.failed(2, 0);
        assert_eq!([3, 4, 5, 6].map(|id| r.phase(id)), [Some(Phase::Retiring), Some(Phase::Retiring), Some(Phase::Live), Some(Phase::Live)]);
        r.failed(5, REGAIN_NS);
        assert!(!r.barred_app("game", REGAIN_NS));
        r.failed(5, REGAIN_NS);
        assert!(r.barred_app("game", REGAIN_NS) && !r.barred_app("other", REGAIN_NS));
        assert_eq!(r.phase(6), Some(Phase::Live));
    }
    #[test]
    fn starting_an_app_again_and_again_does_not_pile_up_counts() {
        let mut r = Registry::new();
        assert!(r.register_as(1, 1, "game")); // (never closed)
        for id in 2..1_000 {
            r.forgive("game");
            assert!(r.register_as(2, id, "game"));
            r.retire(id);
        }
        assert!(r.accounts.len() <= 3, "{}", r.accounts.len());
    }
    /// However often it is started again, and in whichever run it fails.
    #[test]
    fn what_an_app_has_spent_outlives_its_starts_and_comes_back_with_time() {
        let mut r = Registry::new();
        let mut id = 0;
        let mut open = |r: &mut Registry, app: &str| {
            id += 1;
            assert!(r.register_as(1, id, app));
            r.mark_used(id);
            id
        };
        let old = open(&mut r, "game");
        for n in 0..APP_LIVES {
            assert!(!r.barred_app("game", 5), "{n}");
            let s = open(&mut r, "game");
            r.failed(s, 5);
            r.forgive("game");
        }
        let (new, other) = (open(&mut r, "game"), open(&mut r, "other"));
        assert!(r.barred_app("game", 5) && !r.barred_app("other", 5));
        r.failed(other, 5);
        assert_eq!([new, other].map(|id| r.phase(id)), [Some(Phase::Live); 2], "opened since, and another app's");
        // One each time, never more for having waited longer than for all.
        let full = 5 + REGAIN_NS;
        assert!(r.barred_app("game", full - 1) && !r.barred_app("game", full));
        r.failed(old, full);
        assert_eq!([old, new, other].map(|id| r.phase(id)), [Some(Phase::Retiring), Some(Phase::Retiring), Some(Phase::Live)]);
        assert!(r.barred_app("game", full) && r.barred_app("game", full + REGAIN_NS - 1));
        let late = 1_000 * REGAIN_NS;
        for n in 0..APP_LIVES {
            assert!(!r.barred_app("game", late), "{n}");
            let s = open(&mut r, "game");
            r.failed(s, late);
            r.forgive("game");
        }
        assert!(r.barred_app("game", late));
        assert_eq!(r.spent.len(), 1, "what is regained is forgotten");
    }
    #[test]
    fn duplicate_id_and_generation_overflow_fail_closed() {
        let mut r = Registry::new();
        assert!(!r.register(0, 0));
        assert!(r.register(0, 1));
        assert!(!r.register(1, 1));
        r.sessions[0].generation = u64::MAX;
        r.suspend(0);
        r.resume(0);
        assert_eq!(r.phase(1), Some(Phase::Retiring));
    }
}
