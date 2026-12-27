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

/// Requests this process makes to the process manager while it serves
/// (memory.rs): how many, and the time they took.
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
    /// `pm`: (calls, ns) of the requests to the process manager in the same time.
    #[cfg(not(loop_meter))]
    pub fn report(&self, _now: u64, _pm: (u64, u64)) -> String {
        String::from("loop meter off: build with VIOLET_LOOP_METER=1\n")
    }
    #[cfg(loop_meter)]
    pub fn report(&self, now: u64, pm: (u64, u64)) -> String {
        let elapsed = now.saturating_sub(self.since).max(1);
        let busy = elapsed.saturating_sub(self.slept_ns);
        let per = |a: u64, b: u64| if b == 0 { 0 } else { a / b };
        format!(
            "loop secs={} passes/s={} events/s={} busy_pct={} serve_us_per_event={} other_us_per_event={} wait_us_per_pass={} rechecks_per_pass={} rechecks_per_event={} woken/s={} slowest_pass_us={} slowest_event_us={} slowest_event_nr={} slowest_poll_us={} reliefs/s={} relief_us_each={} rest_us_per_pass={} pm_per_event_x10={} pm_us_each={} top={}\n",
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
            self.top(elapsed),
        )
    }
}

/// What mesh draws cost the loop (gpu.rs), since the last report. Only in
/// images built with VIOLET_GPU_RATE_DIAG=1 (`--cfg gpu_async_meter`): a line
/// in the log every 30 s and when a GPU client closes. Times in us.
///
/// `hold` is how long the loop went from one receive to the next: what bounds
/// the wait it adds to a caller that arrives meanwhile, not an app's latency.
#[cfg(any(gpu_async_meter, test))]
pub mod draws {
    use alloc::string::String;
    use core::fmt::Write;

    pub const DRAWS: usize = 0;
    /// Sum, longest: the kick to the service's first sight of the fence. That
    /// includes its wait for the CPU, which it shares with this loop: a busy
    /// loop makes this longer, not the drawing. Async less sync in an `ab`
    /// image is that wait.
    const SEEN: usize = 1;
    /// Sum, longest: from that sight to the result here (a synchronous draw:
    /// to its retirement, less the reply). No submit time in either.
    const LAG: usize = 3;
    /// Calls and faults served while a draw was on the GPU.
    pub const CALLS: usize = 5;
    pub const POLLS: usize = 6;
    /// GPU ioctls that had to wait for a draw.
    pub const TURNS: usize = 7;
    /// Display's blits the service refused for a draw.
    const REFUSED: usize = 8;
    /// Then two rows of holds: with a draw on the GPU, and without.
    const HOLD: usize = 9;
    const EDGES: [u64; 9] = [50, 100, 250, 500, 1000, 2000, 4000, 8000, 16000];
    const ROW: usize = EDGES.len() + 1;
    /// Pictures drawn straight into a screen surface, and those of them that
    /// had to be copied back to their target.
    pub const DIRECT: usize = HOLD + 2 * ROW;
    pub const RECALLED: usize = DIRECT + 1;
    const WORDS: usize = RECALLED + 1;

    pub struct Meter {
        /// Asynchronous draws, synchronous draws (VIOLET_GPU_SUBMIT).
        mode: [[u32; WORDS]; 2],
        sync: usize,
        refused: u32,
        received: u64,
        drew: bool,
    }
    impl Meter {
        pub const fn new() -> Meter {
            Meter { mode: [[0; WORDS]; 2], sync: 0, refused: 0, received: 0, drew: false }
        }
        pub fn count(&mut self, what: usize) {
            self.mode[self.sync][what] += 1;
        }
        /// A draw went to the GPU.
        pub fn submitted(&mut self, sync: bool) {
            self.sync = sync as usize;
            self.drew = true;
            self.count(DRAWS);
        }
        /// It ended: collected `after` us past the kick, or answered at its
        /// retirement. `words`: the service's answer to OP_VK_POLL (kick to
        /// fence seen, that to retirement, blits refused since boot).
        pub fn ended(&mut self, after: Option<u64>, words: &[u8]) {
            let word = |k: usize| u32::from_le_bytes([words[k], words[k + 1], words[k + 2], words[k + 3]]);
            let (seen, refused) = (word(0), word(8));
            let lag = after.map_or(word(4), |a| (a as u32).saturating_sub(seen));
            let m = &mut self.mode[self.sync];
            for (at, us) in [(SEEN, seen), (LAG, lag)] {
                m[at] = m[at].wrapping_add(us);
                m[at + 1] = m[at + 1].max(us);
            }
            m[REFUSED] += refused.wrapping_sub(self.refused);
            self.refused = refused;
        }
        /// The loop has a message, or knows there is none; `busy`: a draw is on the GPU.
        pub fn received(&mut self, now: u64, busy: bool) {
            (self.received, self.drew) = (now, busy);
        }
        /// The loop asks for the next one.
        pub fn receiving(&mut self, now: u64) {
            let us = now.saturating_sub(self.received) / 1000;
            if self.received != 0 {
                let k = EDGES.iter().position(|&e| us < e).unwrap_or(EDGES.len());
                self.count(HOLD + if self.drew { 0 } else { ROW } + k);
            }
        }
        /// One line per mode that drew, and start again. Numbers only, in the
        /// order above (the sums as averages): the runtime's last code page is full.
        pub fn report(&mut self) -> String {
            let mut out = String::new();
            for (sync, m) in self.mode.iter_mut().enumerate() {
                let n = m[DRAWS];
                if n == 0 {
                    continue;
                }
                m[SEEN] /= n;
                m[LAG] /= n;
                out += "gpu draws ";
                out += if sync == 0 { "async" } else { "sync" };
                for (k, v) in m.iter().enumerate() {
                    out += if k == HOLD || k == HOLD + ROW || k == DIRECT { " | " } else { " " };
                    let _ = write!(out, "{}", v);
                }
                out.push('\n');
            }
            self.mode = [[0; WORDS]; 2];
            out
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn answer(gpu: u32, refused: u32) -> [u8; 12] {
            let mut b = [0; 12];
            b[..4].copy_from_slice(&gpu.to_le_bytes());
            b[4..8].copy_from_slice(&90u32.to_le_bytes());
            b[8..].copy_from_slice(&refused.to_le_bytes());
            b
        }

        #[test]
        fn a_report_keeps_the_modes_and_the_rows_apart() {
            let mut m = Meter::new();
            assert_eq!(m.report(), "");
            m.receiving(5_000); // before the first receive: no hold
            // Submitted while serving a call: that hold had a draw.
            m.received(10_000, false);
            m.submitted(false);
            m.receiving(70_000);
            m.received(80_000, true);
            m.count(CALLS);
            m.count(DIRECT);
            m.receiving(90_000);
            m.ended(Some(15_300), &answer(15_000, 2));
            m.received(100_000, false);
            m.receiving(100_100_000);
            m.submitted(true);
            m.ended(None, &answer(21_000, 5));
            let r = m.report();
            assert_eq!(r, "gpu draws async 1 15000 15000 300 300 1 0 0 2 | 1 1 0 0 0 0 0 0 0 0 | 0 0 0 0 0 0 0 0 0 1 | 1 0\n\
                gpu draws sync 1 21000 21000 90 90 0 0 0 3 | 0 0 0 0 0 0 0 0 0 0 | 0 0 0 0 0 0 0 0 0 0 | 0 0\n");
            assert_eq!(m.report(), "", "counted once");
        }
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
        let r = m.report(1_000_000_000, (4000, 40_000_000));
        assert!(r.contains("passes/s=1000 events/s=2000 busy_pct=50"), "{}", r);
        assert!(r.contains("serve_us_per_event=100 other_us_per_event=150"), "{}", r);
        assert!(r.contains("wait_us_per_pass=100 rechecks_per_pass=50 rechecks_per_event=25"), "{}", r);
        assert!(r.contains("slowest_pass_us=3000 slowest_event_us=150 slowest_event_nr=3"), "{}", r);
        assert!(r.contains("pm_per_event_x10=20 pm_us_each=10"), "{}", r);
        assert!(r.contains("top=3:1000:150:30,fault:1000:50:0"), "{}", r);
    }

    #[test]
    fn an_idle_report_divides_by_nothing() {
        let r = Meter::default().report(0, (0, 0));
        assert!(r.contains("events/s=0 busy_pct=100 serve_us_per_event=0"), "{}", r);
    }
}
