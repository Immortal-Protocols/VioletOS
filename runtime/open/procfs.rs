//! What /proc says, and the book of processor time behind it, as plain data
//! and functions with no kernel calls, so tests/abi_host.rs runs them on the
//! host. proc.rs finds the numbers and decides which process a caller sees.
//!
//! The kernel does not measure how long a thread runs, so the runtime keeps
//! a book of what it does know. It hears of every system call and page fault,
//! and it lets the thread go on after it: between the two the thread wants to
//! run, and the threads that want to run on one core get an equal share of
//! it. On the core this process runs on, apps run only while it sleeps: that
//! time alone is shared there. The time it takes to serve a thread's calls is
//! the thread's system time. What services take from an app on its core is not
//! known, and is in the app's time.
use super::signal::{Process, Time};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Cores in the book (cores.rs `MAX`).
pub const CORES: usize = 8;
/// A tick, the unit of times in /proc: 100 a second.
pub const TICK: u64 = 10_000_000;
const LOAD_EVERY: u64 = 5_000_000_000;
/// /proc counts memory in pages of 4 KiB, as AT_PAGESZ says.
const PAGE: u64 = 4096;

// ---- processor time ----

#[derive(Default, Clone, Copy)]
struct Core {
    /// Threads that want to run.
    ready: u32,
    /// Its clock (`Cores::clock`) when it was last looked at.
    seen: u64,
    /// What a thread that wanted to run since the start would have got.
    share: u64,
    /// Time with at least one thread that wanted to run.
    busy: u64,
}
impl Core {
    fn to(&mut self, clock: u64) {
        let passed = clock.saturating_sub(self.seen);
        self.seen = self.seen.max(clock);
        if self.ready > 0 {
            self.busy += passed;
            self.share += passed / u64::from(self.ready);
        }
    }
}

/// The book: a thread is in it (`Time::since`) while it wants to run.
#[derive(Default)]
pub struct Cores {
    each: [Core; CORES],
    /// The core this process runs on, and how long it has slept there (ns).
    pub own: usize,
    pub slept: u64,
    /// The load over 1, 5 and 15 minutes, in 2048ths, and when it was counted.
    pub load: [u32; 3],
    counted: u64,
    /// The time each thread wanted to run or was served since then, added up,
    /// and until when it is.
    wanted: u64,
    until: u64,
}
impl Cores {
    fn clock(&self, core: usize, now: u64) -> u64 {
        if core == self.own { self.slept } else { now }
    }
    fn want(&mut self, now: u64) {
        let ready: u32 = self.each.iter().map(|c| c.ready).sum();
        self.wanted += now.saturating_sub(self.until) * u64::from(ready);
        self.until = now;
    }
    /// The thread of `t` wants to run from now on.
    pub fn start(&mut self, t: &mut Time, now: u64) {
        self.want(now);
        let clock = self.clock(t.core, now);
        let core = &mut self.each[t.core % CORES];
        core.to(clock);
        if t.since.is_none() {
            core.ready += 1;
        }
        t.since = Some(core.share);
    }
    /// It wants to run no longer: it made a call.
    pub fn stop(&mut self, t: &mut Time, now: u64) {
        self.want(now);
        let clock = self.clock(t.core, now);
        let core = &mut self.each[t.core % CORES];
        core.to(clock);
        if let Some(since) = t.since.take() {
            core.ready = core.ready.saturating_sub(1);
            t.ran[0] += core.share.saturating_sub(since);
        }
    }
    /// Its call took that long to serve.
    pub fn serve(&mut self, t: &mut Time, took: u64) {
        t.ran[1] += took;
        self.wanted += took;
    }
    /// Every core up to `now`, with no thread in the book: `anew` for each
    /// thread then puts back those that want to run. For what is not a call:
    /// threads made, stopped, ended or moved to another core.
    pub fn close(&mut self, now: u64) {
        self.want(now);
        for c in 0..CORES {
            let clock = self.clock(c, now);
            self.each[c].to(clock);
            self.each[c].ready = 0;
        }
    }
    pub fn anew(&mut self, t: &mut Time, core: usize, runs: bool) {
        if let Some(since) = t.since.take() {
            t.ran[0] += self.each[t.core % CORES].share.saturating_sub(since);
        }
        t.core = core % CORES;
        if runs {
            let core = &mut self.each[t.core];
            core.ready += 1;
            t.since = Some(core.share);
        }
    }
    /// A core's time for programs, for the system (this process, on its own core) and with nothing to do.
    pub fn times(&self, core: usize, now: u64) -> [u64; 3] {
        let (busy, system) = (self.each[core % CORES].busy, now.saturating_sub(self.clock(core, now)));
        [busy, system, now.saturating_sub(busy + system)]
    }
    /// The load, every 5 seconds as on Linux: threads that want to run, and those of before less and less.
    /// Linux counts them at that moment. Here it is the mean of the 5 seconds: this is asked when a call was
    /// answered, so at that moment there is nearly always one.
    pub fn count_load(&mut self, now: u64) {
        let took = now.saturating_sub(self.counted);
        if took < LOAD_EVERY {
            return;
        }
        self.want(now);
        let running = (self.wanted / (took / 2048)) as u32;
        (self.wanted, self.counted) = (0, now);
        // (More than once if nothing woke the loop for so long.)
        for _ in 0..(took / LOAD_EVERY).min(1000) {
            for (load, keep) in self.load.iter_mut().zip([1884, 2014, 2037]) {
                *load = next_load(*load, keep, running);
            }
        }
    }
}
/// Both loads in 2048ths; `keep`: how many 2048ths of the old one stay after 5 seconds.
pub fn next_load(load: u32, keep: u64, running: u32) -> u32 {
    let (load, now) = (u64::from(load), u64::from(running));
    ((load * keep + now * (2048 - keep) + if now >= load { 2047 } else { 0 }) / 2048) as u32
}

// ---- paths ----

/// What a path below /proc names: the process (None: the caller, as `self`), a
/// thread of it, and the file there ("": the folder itself).
pub fn split(path: &str) -> Option<(Option<u32>, Option<u32>, &str)> {
    let cut = |p: &'_ str| p.split_once('/').map_or(p.len(), |(head, _)| head.len());
    let path = path.strip_prefix("/proc/")?;
    let (who, rest) = path.split_at(cut(path));
    let who = if who == "self" { None } else { Some(who.parse().ok()?) };
    let rest = rest.strip_prefix('/').unwrap_or("");
    let Some(task) = rest.strip_prefix("task/") else { return Some((who, None, rest)) };
    let (tid, rest) = task.split_at(cut(task));
    Some((who, Some(tid.parse().ok()?), rest.strip_prefix('/').unwrap_or("")))
}
/// The files a process, or a thread of it, has (name, whether it is a folder).
/// `own`: it is of the caller's own tree. Of others a caller with the
/// capability `system` sees what a list of processes needs, and no more.
pub fn files(own: bool, thread: bool) -> &'static [(&'static str, bool)] {
    match (own, thread) {
        (true, false) => &[("cgroup", false), ("cmdline", false), ("comm", false), ("cwd", false), ("exe", false), ("fd", true), ("stat", false), ("statm", false), ("status", false), ("task", true)],
        (false, false) => &[("cmdline", false), ("comm", false), ("stat", false), ("statm", false), ("status", false), ("task", true)],
        (true, true) => &[("children", false), ("comm", false), ("stat", false), ("status", false)],
        (false, true) => &[("comm", false), ("stat", false), ("status", false)],
    }
}

// ---- texts ----

/// /proc/stat. `cores`: each core's `Cores::times`; `boot`: when it started
/// (seconds of the wall clock). No interrupts or switches: nobody counts them.
pub fn stat(cores: &[[u64; 3]], boot: u64, started: u32, running: usize) -> String {
    let line = |name: &str, t: [u64; 3]| format!("cpu{name} {} 0 {} {} 0 0 0 0 0 0\n", t[0] / TICK, t[1] / TICK, t[2] / TICK);
    let mut out = line(" ", cores.iter().fold([0; 3], |a, c| [a[0] + c[0], a[1] + c[1], a[2] + c[2]]));
    for (n, &c) in cores.iter().enumerate() {
        out += &line(&format!("{n}"), c);
    }
    out + &format!("intr 0\nctxt 0\nbtime {boot}\nprocesses {started}\nprocs_running {running}\nprocs_blocked 0\n")
}
/// /proc/uptime: since the start, and the time every core had nothing to do.
pub fn uptime(now: u64, cores: &[[u64; 3]]) -> String {
    let idle: u64 = cores.iter().map(|c| c[2]).sum();
    let s = |ns: u64| format!("{}.{:02}", ns / 1_000_000_000, ns / TICK % 100);
    format!("{} {}\n", s(now), s(idle))
}
/// /proc/loadavg. `last`: the youngest process.
pub fn loadavg(load: [u32; 3], running: usize, threads: usize, last: u32) -> String {
    let mut out = String::new();
    for l in load {
        let l = l + 10; // rounded, as Linux does
        out += &format!("{}.{:02} ", l >> 11, (l & 2047) * 100 >> 11);
    }
    out + &format!("{running}/{threads} {last}\n")
}
/// /proc/meminfo, in KiB: the pages apps can have. `cached`: pages of files
/// kept in memory; `spare`: those of them no app maps, which go when memory is short.
pub fn meminfo(total: u64, free: u64, cached: u64, spare: u64) -> String {
    let mut out = String::new();
    for (name, kib) in [("MemTotal", total), ("MemFree", free), ("MemAvailable", free + spare), ("Buffers", 0), ("Cached", cached), ("SwapCached", 0), ("SwapTotal", 0), ("SwapFree", 0)] {
        out += &format!("{name}:{kib:>w$} kB\n", w = 23 - name.len());
    }
    out
}
/// Arguments as /proc/PID/cmdline has them: a zero byte after each, 4 KiB at most.
pub fn cmdline(args: &[String]) -> String {
    let mut out = String::new();
    for a in args {
        out += a;
        out.push('\0');
        if out.len() > 4096 {
            let end = (0..=4096).rev().find(|&n| out.is_char_boundary(n)).unwrap_or(0);
            out.truncate(end);
            break;
        }
    }
    out
}

/// A process, or a thread of one, as /proc shows it.
pub struct Task<'a> {
    pub process: &'a Process,
    /// The thread's own number, or the process's.
    pub id: u32,
    pub name: &'a str,
    pub state: char,
    pub threads: usize,
    /// Its terminal's device number and the group in front there (0, -1: none).
    pub tty: (u32, i32),
    /// Its processor time (`Time::ran`), and that of the children it waited for.
    pub ran: [u64; 2],
    pub children: [u64; 2],
    /// Its address space, and the memory it holds in it (bytes).
    pub space: u64,
    pub held: u64,
    pub core: usize,
}
impl Task<'_> {
    /// /proc/PID/stat. What is not known is 0: page faults, addresses and signal sets.
    pub fn stat(&self) -> String {
        let (p, [user, system], [cu, cs]) = (self.process, self.ran, self.children);
        format!(
            "{} ({:.15}) {} {} {} {} {} {} 0 0 0 0 0 {} {} {} {} 20 0 {} 0 {} {} {} 0 0 0 0 0 0 0 0 0 0 0 0 0 17 {} 0 0 0 0 0 0 0 0 0 0 0 0 0\n",
            self.id, self.name, self.state,
            p.ppid.max(1), p.kin.group, p.kin.session, self.tty.0, self.tty.1,
            user / TICK, system / TICK, cu / TICK, cs / TICK,
            self.threads, p.kin.born / TICK, self.space, self.held / PAGE, self.core,
        )
    }
    /// /proc/PID/statm. Which pages are shared, code or data is not kept.
    pub fn statm(&self) -> String {
        format!("{} {} 0 0 0 0 0\n", self.space / PAGE, self.held / PAGE)
    }
    /// /proc/PID/status. `fds`: room for descriptors.
    pub fn status(&self, fds: usize, cores: usize) -> String {
        let state = match self.state {
            'R' => "R (running)",
            'T' => "T (stopped)",
            _ => "S (sleeping)",
        };
        format!(
            "Name:\t{:.15}\nUmask:\t{:04o}\nState:\t{state}\nTgid:\t{}\nNgid:\t0\nPid:\t{}\nPPid:\t{}\nTracerPid:\t0\nUid:\t0\t0\t0\t0\nGid:\t0\t0\t0\t0\nFDSize:\t{}\nGroups:\t\nVmSize:\t{:>8} kB\nVmRSS:\t{:>8} kB\nThreads:\t{}\nSigQ:\t0/0\nCpus_allowed_list:\t0-{}\n",
            self.name, self.process.kin.umask.0, self.process.pid, self.id, self.process.ppid.max(1), fds.max(64),
            self.space / 1024, self.held / 1024, self.threads, cores.max(1) - 1,
        )
    }
}

/// /sys/devices/system/cpu, where programs count the cores: the folders above
/// it and one for each core, and the texts that name them all.
pub fn sys(path: &str, cores: usize) -> Option<Result<Vec<(String, bool)>, String>> {
    let one = |name: &str| Some(Ok(alloc::vec![(String::from(name), true)]));
    match path {
        "/sys" => one("devices"),
        "/sys/devices" => one("system"),
        "/sys/devices/system" => one("cpu"),
        "/sys/devices/system/cpu" => {
            let texts = ["online", "possible", "present"].iter().map(|n| (String::from(*n), false));
            Some(Ok((0..cores).map(|n| (format!("cpu{n}"), true)).chain(texts).collect()))
        }
        _ => match path.strip_prefix("/sys/devices/system/cpu/")? {
            "online" | "possible" | "present" if cores > 1 => Some(Err(format!("0-{}\n", cores - 1))),
            "online" | "possible" | "present" => Some(Err(String::from("0\n"))),
            name => (0..cores).any(|n| name == format!("cpu{n}")).then(|| Ok(Vec::new())),
        },
    }
}
