//! What the serve loop spends its time on, since the last `loop` command in
//! /dev/violet/sys (tools/loop_bench.py reads it). Plain arithmetic: the
//! host tests below run it (`make test-unit`).
//!
//! Only images built with VIOLET_LOOP_METER=1 (`--cfg loop_meter`,
//! image/packages/build.py; tools/loop_bench.py --build sets it) keep the
//! per-call table, the hop timing and the report: the others keep plain
//! counters and answer `loop` with a line saying so, which leaves the
//! runtime's code as small as its package window needs.
//!
//! An *event* is one message the loop served: an app's system call or page
//! fault. A *recheck* is one look at a waiting thread to see whether its
//! wait is over (mod.rs `check_waiters`). The loop is *busy* whenever it is
//! not asleep on its timer.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Requests this process makes to another one while it serves: how many,
/// and the time they took (memory.rs to the process manager, policy.rs to
/// the Sentinel).
pub struct Hop {
    calls: AtomicU64,
    ns: AtomicU64,
}
impl Hop {
    pub const fn new() -> Hop {
        Hop { calls: AtomicU64::new(0), ns: AtomicU64::new(0) }
    }
    pub fn add(&self, ns: u64) {
        if cfg!(loop_meter) {
            self.calls.fetch_add(1, Relaxed);
            self.ns.fetch_add(ns, Relaxed);
        }
    }
    /// Calls so far (for the hops one event made).
    pub fn count(&self) -> u64 {
        self.calls.load(Relaxed)
    }
    /// (calls, ns) since the last take.
    pub fn take(&self) -> (u64, u64) {
        (self.calls.swap(0, Relaxed), self.ns.swap(0, Relaxed))
    }
}
pub static PROCMGR: Hop = Hop::new();
pub static SENTINEL: Hop = Hop::new();

/// What the loop was serving: a system call's number, or OTHER (a page fault).
pub const OTHER: u32 = u32::MAX;
const CALLS: usize = 32;

#[derive(Default, Clone)]
pub struct Meter {
    /// The event being served now (OTHER until syscall.rs names it).
    pub current: u32,
    /// Per system call: (number, events, ns, process manager calls).
    pub calls: alloc::vec::Vec<(u32, u64, u64, u64)>,
    pub since: u64,
    pub passes: u64,
    pub events: u64,
    /// Time in serving events (mod.rs `handle_fault`).
    pub serve_ns: u64,
    /// Time in finishing waits (mod.rs `check_waiters`).
    pub wait_ns: u64,
    pub rechecks: u64,
    pub woken: u64,
    pub slept_ns: u64,
    pub slowest_pass_ns: u64,
    /// The longest single event and what it was.
    pub slowest_event: (u64, u32),
    /// The longest housekeeping poll (mod.rs `poll_runtime`).
    pub slowest_poll_ns: u64,
    /// Times the loop stepped down for the services on its core (cores.rs
    /// RELIEF_NS), and the time that took.
    pub reliefs: u64,
    pub relief_ns: u64,
    /// Time in the rest of a pass: polls, ticks, presents, the lifecycle.
    pub rest_ns: u64,
}

impl Meter {
    /// One event served, `ns` long, which made `hops` calls to the process manager.
    pub fn served(&mut self, ns: u64, hops: u64) {
        self.events += 1;
        self.serve_ns += ns;
        if !cfg!(loop_meter) {
            return;
        }
        let n = core::mem::replace(&mut self.current, OTHER);
        if ns > self.slowest_event.0 {
            self.slowest_event = (ns, n);
        }
        if let Some(c) = self.calls.iter_mut().find(|c| c.0 == n) {
            c.1 += 1;
            c.2 += ns;
            c.3 += hops;
        } else if self.calls.len() < CALLS {
            self.calls.push((n, 1, ns, hops));
        }
    }

    /// The costliest calls, by time: `NR:per second:us each:process manager calls each x10`.
    #[cfg(loop_meter)]
    fn top(&self, elapsed: u64) -> String {
        let mut v = self.calls.clone();
        v.sort_unstable_by(|a, b| b.2.cmp(&a.2));
        let mut out = String::new();
        for (n, count, ns, hops) in v.iter().take(8) {
            let name = if *n == OTHER { alloc::string::String::from("fault") } else { format!("{}", n) };
            out += &format!("{}{}:{}:{}:{}", if out.is_empty() { "" } else { "," }, name, count * 1_000_000_000 / elapsed, ns / 1000 / (*count).max(1), hops * 10 / (*count).max(1));
        }
        out
    }

    /// The report since `since`, as one line of `key=value` words.
    /// `pm` and `sentinel`: (calls, ns) of the hops in the same time.
    #[cfg(not(loop_meter))]
    pub fn report(&self, _now: u64, _pm: (u64, u64), _sentinel: (u64, u64)) -> String {
        String::from("loop meter off: build with VIOLET_LOOP_METER=1\n")
    }
    #[cfg(loop_meter)]
    pub fn report(&self, now: u64, pm: (u64, u64), sentinel: (u64, u64)) -> String {
        let elapsed = now.saturating_sub(self.since).max(1);
        let busy = elapsed.saturating_sub(self.slept_ns);
        let per = |a: u64, b: u64| if b == 0 { 0 } else { a / b };
        format!(
            "loop secs={} passes/s={} events/s={} busy_pct={} serve_us_per_event={} other_us_per_event={} wait_us_per_pass={} rechecks_per_pass={} rechecks_per_event={} woken/s={} slowest_pass_us={} slowest_event_us={} slowest_event_nr={} slowest_poll_us={} reliefs/s={} relief_us_each={} rest_us_per_pass={} pm_per_event_x10={} pm_us_each={} sentinel_per_event_x10={} sentinel_us_each={} top={}\n",
            elapsed / 1_000_000_000,
            per(self.passes * 1_000_000_000, elapsed),
            per(self.events * 1_000_000_000, elapsed),
            busy * 100 / elapsed,
            per(self.serve_ns / 1000, self.events),
            per(busy.saturating_sub(self.serve_ns) / 1000, self.events),
            per(self.wait_ns / 1000, self.passes),
            per(self.rechecks, self.passes),
            per(self.rechecks, self.events),
            per(self.woken * 1_000_000_000, elapsed),
            self.slowest_pass_ns / 1000,
            self.slowest_event.0 / 1000,
            self.slowest_event.1 as i64,
            self.slowest_poll_ns / 1000,
            per(self.reliefs * 1_000_000_000, elapsed),
            per(self.relief_ns / 1000, self.reliefs),
            per(self.rest_ns / 1000, self.passes),
            per(pm.0 * 10, self.events),
            per(pm.1 / 1000, pm.0),
            per(sentinel.0 * 10, self.events),
            per(sentinel.1 / 1000, sentinel.0),
            self.top(elapsed),
        )
    }
}

#[cfg(all(test, loop_meter))]
mod tests {
    use super::*;

    #[test]
    fn a_report_divides_by_what_it_measured() {
        let mut m = Meter { passes: 1000, rechecks: 50_000, woken: 1000, wait_ns: 100_000_000, slept_ns: 500_000_000, slowest_pass_ns: 3_000_000, ..Default::default() };
        for k in 0..2000 {
            m.current = if k % 2 == 0 { 3 } else { OTHER };
            m.served(if k % 2 == 0 { 150_000 } else { 50_000 }, if k % 2 == 0 { 3 } else { 0 });
        }
        let r = m.report(1_000_000_000, (4000, 40_000_000), (0, 0));
        assert!(r.contains("passes/s=1000 events/s=2000 busy_pct=50"), "{}", r);
        assert!(r.contains("serve_us_per_event=100 other_us_per_event=150"), "{}", r);
        assert!(r.contains("wait_us_per_pass=100 rechecks_per_pass=50 rechecks_per_event=25"), "{}", r);
        assert!(r.contains("slowest_pass_us=3000 slowest_event_us=150 slowest_event_nr=3"), "{}", r);
        assert!(r.contains("pm_per_event_x10=20 pm_us_each=10"), "{}", r);
        assert!(r.contains("top=3:1000:150:30,fault:1000:50:0"), "{}", r);
    }

    #[test]
    fn an_idle_report_divides_by_nothing() {
        let r = Meter::default().report(0, (0, 0), (0, 0));
        assert!(r.contains("events/s=0 busy_pct=100 serve_us_per_event=0"), "{}", r);
    }
}
