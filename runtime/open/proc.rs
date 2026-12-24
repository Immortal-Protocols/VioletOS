//! /proc for the apps, and the number of cores in /sys: which process a path
//! names, whether the caller may look at it, and the numbers that go into the
//! texts of procfs.rs, whose book of processor time is kept from here too.
use super::device::Kind;
use super::fs;
use super::policy::Cap;
use super::procfs::{self, Task};
use super::syscall::{EACCES, EISDIR, ENOTDIR, O_ACCMODE, O_DIRECTORY};
use super::{lifecycle, memory, signal, sys, App, Runtime, MAX_APPS};
use alloc::string::String;
use alloc::vec::Vec;

/// What a path under /proc or /sys is.
pub enum Node {
    Dir(Vec<(String, bool)>),
    Text(String),
    Link(String),
}

/// Whether thread `s` of `app` wants to run: it is in no call, and nothing holds it.
fn runs(app: &App, s: usize) -> bool {
    let t = &app.threads[s];
    t.alive && t.reply.is_none() && !lifecycle::held(app.frozen.is_some(), &app.life) && app.stop_of(Some(s)).is_none()
}
/// The threads of the process of `app` that `s` says (None: its own, else the vfork child in thread `s`).
fn threads_of(app: &App, s: Option<usize>) -> impl Iterator<Item = (usize, &super::Thread)> {
    app.threads.iter().enumerate().filter(move |(n, t)| t.sig.vfork.is_none() == s.is_none() && s.is_none_or(|s| s == *n))
}
/// The processor time that process had, or its thread `tid`.
pub fn ran(app: &App, s: Option<usize>, tid: Option<u32>) -> [u64; 2] {
    let mut ran = if s.is_none() && tid.is_none() { app.sig.ended } else { [0; 2] };
    for (_, t) in threads_of(app, s).filter(|(_, t)| tid.is_none_or(|id| t.alive && t.tid == id)) {
        signal::add(&mut ran, t.sig.time.ran);
    }
    ran
}
/// The same with that of the children it waited for.
pub fn ran_with_children(app: &App, s: Option<usize>) -> [u64; 2] {
    let mut all = ran(app, s, None);
    if s.is_none() {
        signal::add(&mut all, app.sig.children_ran);
    }
    all
}
/// The bytes of memory `app` holds, its screen with them.
fn held(app: &App) -> u64 {
    ((app.space.usage().0 + app.surface.as_ref().map_or(0, |s| s.pages.len())) * sys::PAGE) as u64
}

impl Runtime {
    // ---- the book of processor time (procfs.rs) ----

    /// Thread `at` made a call or a fault, which is served now.
    pub(super) fn called(&mut self, at: Option<(usize, usize)>, now: u64) {
        let Some((i, s)) = at else { return };
        if let Some(t) = self.apps.get_mut(i).and_then(|a| a.as_mut()?.threads.get_mut(s)) {
            self.cores.stop(&mut t.sig.time, now);
        }
    }
    /// That took until `now`, from `since` on. It runs again, unless its call waits.
    pub(super) fn served(&mut self, at: Option<(usize, usize)>, since: u64, now: u64) {
        let Some((i, s)) = at else { return };
        if let Some(t) = self.apps.get_mut(i).and_then(|a| a.as_mut()?.threads.get_mut(s)) {
            self.cores.serve(&mut t.sig.time, now.saturating_sub(since));
            self.runs_again(i, s, now);
        }
    }
    pub(super) fn runs_again(&mut self, i: usize, s: usize, now: u64) {
        if let Some(app) = self.apps[i].as_mut().filter(|a| s < a.threads.len() && runs(a, s)) {
            self.cores.start(&mut app.threads[s].sig.time, now);
        }
    }
    /// The book made anew from what the threads do now.
    pub(super) fn recount(&mut self, now: u64) {
        self.cores.close(now);
        for i in 0..MAX_APPS {
            let tier = self.tier_of(i);
            let Some(app) = self.apps[i].as_mut() else { continue };
            for s in 0..app.threads.len() {
                let (core, runs) = (sys::tier_thread(tier, s).core % sys::cores(), runs(app, s));
                self.cores.anew(&mut app.threads[s].sig.time, core as usize, runs);
            }
        }
    }
    /// The same once a pass, if a thread was started, stopped or moved by anything but an answer to its call.
    pub(super) fn book_tick(&mut self, now: u64) {
        if sys::threads_changed() {
            self.recount(now);
        }
        self.cores.count_load(now);
    }

    // ---- who sees what ----

    /// Whether process k is of app i's own tree.
    fn kindred(&self, i: usize, k: usize) -> bool {
        self.root_of(k) == self.root_of(i)
    }
    /// The processes app `i` sees: its own tree, or every one with the capability `system`, as `memory`
    /// in /dev/violet/sys tells it of every app. It can signal no more of them for that.
    fn seen(&self, i: usize) -> Vec<(usize, Option<usize>)> {
        let all = self.holds(i, Cap::System);
        self.processes().into_iter().filter(|&(k, _)| all || self.kindred(i, k)).collect()
    }
    /// The threads app `i` sees: how many want to run, and how many there are.
    pub(super) fn threads_seen(&self, i: usize) -> (usize, usize) {
        let all = self.holds(i, Cap::System);
        let mut n = (0, 0);
        for (k, app) in self.apps.iter().enumerate() {
            let Some(app) = app.as_ref().filter(|_| all || self.kindred(i, k)) else { continue };
            for s in (0..app.threads.len()).filter(|&s| app.threads[s].alive) {
                n = (n.0 + runs(app, s) as usize, n.1 + 1);
            }
        }
        n
    }
    /// The load app `i` sees: what other apps do is for `system`.
    pub(super) fn load_seen(&self, i: usize) -> [u32; 3] {
        if self.holds(i, Cap::System) { self.cores.load } else { [0; 3] }
    }
    /// Each core's time, as app `i` sees it: with `system` whole, else what its own tree had of it.
    fn times_seen(&self, i: usize, now: u64) -> Vec<[u64; 3]> {
        let cores = 0..sys::cores() as usize;
        if self.holds(i, Cap::System) {
            return cores.map(|c| self.cores.times(c, now)).collect();
        }
        let mut all: Vec<[u64; 3]> = cores.map(|_| [0, 0, now]).collect();
        for (k, s) in self.seen(i) {
            let Some(app) = self.apps[k].as_ref() else { continue };
            let [user, system] = ran_with_children(app, s);
            let core = app.threads.get(s.unwrap_or(0)).map_or(0, |t| t.sig.time.core);
            if let Some(c) = all.get_mut(core) {
                *c = [c[0] + user, c[1] + system, c[2].saturating_sub(user + system)];
            }
        }
        all
    }

    // ---- paths ----

    /// The process a /proc path names, whether it is of the caller's own tree, its thread if one is named, and
    /// the file there. None for a process the caller does not see.
    fn proc_path<'a>(&self, i: usize, path: &'a str) -> Option<((usize, Option<usize>), bool, Option<u32>, &'a str)> {
        let (pid, tid, file) = procfs::split(path)?;
        let at = match pid {
            Some(pid) => self.find_pid(pid)?,
            None => (i, self.swapped_slot(i)),
        };
        let own = self.kindred(i, at.0);
        (own || self.holds(i, Cap::System)).then_some((at, own, tid, file))
    }
    /// Where a link of a process of the caller's own tree leads: its program, or its folder.
    pub(super) fn proc_link(&self, i: usize, path: &str) -> Option<String> {
        if path == "/proc/self" {
            return Some(alloc::format!("{}", self.apps[i].as_ref()?.pid));
        }
        let ((k, s), true, None, file) = self.proc_path(i, path)? else { return None };
        let app = self.apps[k].as_ref()?;
        match file {
            "exe" => Some(app.exe.clone()),
            // A vfork child's own folder, or its parent's while the child's is in place (`ident`).
            "cwd" => {
                let child = |s: usize| app.threads.get(s).and_then(|t| t.sig.vfork.as_deref());
                let aside = match s.and_then(child) {
                    Some(v) => Some(v).filter(|v| !v.swapped),
                    None => self.swapped_slot(k).and_then(child),
                };
                Some(aside.map_or(&app.cwd, |v| &v.cwd).clone())
            }
            _ => None,
        }
    }
    /// The path of a /proc text or folder for its reads, which another process may make: with the caller's number for `self`.
    fn proc_name(&self, i: usize, path: String) -> String {
        match path.strip_prefix("/proc/self").filter(|rest| rest.is_empty() || rest.starts_with('/')) {
            Some(rest) => alloc::format!("/proc/{}{rest}", self.apps[i].as_ref().map_or(0, |a| a.pid)),
            None => path,
        }
    }

    /// What `path` is for app `i`, if it is one of /proc's or /sys's. A text is as of now.
    pub(super) fn proc_node(&mut self, i: usize, path: &str) -> Option<Node> {
        if path.starts_with("/sys") {
            return procfs::sys(path, sys::cores() as usize).map(|n| n.map_or_else(Node::Text, Node::Dir));
        }
        if !path.starts_with("/proc") {
            return None;
        }
        let now = sys::now_ns();
        let text = match path {
            "/proc" => {
                let mut pids: Vec<u32> = self.seen(i).into_iter().map(|(k, s)| self.ident(k, s).0).collect();
                super::sort::small(&mut pids);
                let pids = pids.into_iter().map(|p| (alloc::format!("{p}"), true));
                let files = ["cpuinfo", "loadavg", "meminfo", "stat", "uptime", "version"].iter().map(|n| (String::from(*n), false));
                return Some(Node::Dir(pids.chain([(String::from("self"), true)]).chain(files).collect()));
            }
            "/proc/stat" => {
                self.recount(now);
                let boot = self.clock(0).saturating_sub(now) / 1_000_000_000;
                procfs::stat(&self.times_seen(i, now), boot, self.next_pid - super::FIRST_PID, self.threads_seen(i).0)
            }
            "/proc/uptime" => {
                self.recount(now);
                procfs::uptime(now, &self.times_seen(i, now))
            }
            "/proc/loadavg" => {
                let (running, threads) = self.threads_seen(i);
                procfs::loadavg(self.load_seen(i), running, threads, self.next_pid - 1)
            }
            "/proc/meminfo" => {
                let (cached, spare) = memory::pagein::held();
                let kib = |pages: u64| pages * sys::PAGE_KIB as u64;
                procfs::meminfo(kib(self.pool.total as u64), kib(self.pool.available() as u64), kib(cached), kib(spare))
            }
            "/proc/version" => alloc::format!("{} version {} {}\n", super::syscall::UNAME[0], super::syscall::UNAME[2], super::syscall::UNAME[3]),
            "/proc/cpuinfo" => (0..sys::cores()).map(|n| alloc::format!("processor\t: {n}\n\n")).collect(),
            "/proc/sys/vm/overcommit_memory" => String::from("0\n"),
            "/proc/sys/kernel/random/boot_id" => self.boot_name()?,
            _ => return self.process_node(i, path, now),
        };
        Some(Node::Text(text))
    }
    fn process_node(&mut self, i: usize, path: &str, now: u64) -> Option<Node> {
        let ((k, s), own, tid, file) = self.proc_path(i, path)?;
        let tasks = self.tasks(k, s);
        if tid.is_some_and(|t| !tasks.contains(&t)) {
            return None;
        }
        let files = procfs::files(own, tid.is_some());
        if file.is_empty() {
            return Some(Node::Dir(files.iter().map(|&(n, dir)| (String::from(n), dir)).collect()));
        }
        if !files.iter().any(|&(n, _)| n == file) {
            return None;
        }
        if let Some(to) = self.proc_link(i, path) {
            return Some(Node::Link(to));
        }
        if file == "stat" {
            self.recount(now);
        }
        let process = self.process(k, s);
        let app = self.apps[k].as_ref()?;
        let running = threads_of(app, s).any(|(n, t)| runs(app, n) && tid.is_none_or(|id| t.tid == id));
        let first = threads_of(app, s).find(|(_, t)| t.alive && tid.is_none_or(|id| t.tid == id));
        let task = Task {
            process: &process,
            id: tid.unwrap_or(process.pid),
            name: app.path.rsplit('/').next().unwrap_or(""),
            state: if app.stop_of(s).is_some() { 'T' } else if running { 'R' } else { 'S' },
            threads: tasks.len(),
            tty: self.ptys.stat(&self.tty_caller(k, s)),
            ran: ran(app, s, tid),
            children: if s.is_none() && tid.is_none() { app.sig.children_ran } else { [0; 2] },
            space: app.space.vmas.iter().map(|v| (v.end - v.start) as u64).sum(),
            held: held(app),
            core: first.map_or(0, |(_, t)| t.sig.time.core),
        };
        Some(Node::Text(match file {
            "stat" => task.stat(),
            "statm" => task.statm(),
            "status" => task.status(app.fds.len(), sys::cores() as usize),
            "comm" => alloc::format!("{:.15}\n", task.name),
            "cmdline" => app.args.clone(),
            "cgroup" => String::from("0::/\n"),
            "task" => return Some(Node::Dir(tasks.into_iter().map(|t| (alloc::format!("{t}"), true)).collect())),
            // The caller's own descriptors only, with the one that this folder is open as.
            "fd" => {
                let free = app.fds.iter().position(|f| f.is_none()).unwrap_or(app.fds.len());
                let fds = (0..=app.fds.len()).filter(|&n| k == i && (n == free || app.fds.get(n).is_some_and(|f| f.is_some())));
                return Some(Node::Dir(fds.map(|n| (alloc::format!("{n}"), false)).collect()));
            }
            // All of them under the first thread: whose thread began which is not kept.
            "children" => {
                let mine = self.process_table().into_iter().filter(|p| task.id == process.pid && p.ppid == process.pid);
                mine.map(|p| alloc::format!("{} ", p.pid)).collect()
            }
            _ => return None,
        }))
    }

    /// Open `path`, if it is one of /proc's or /sys's: they are read, never written.
    pub(super) fn proc_open(&mut self, i: usize, path: &str, flags: u32) -> Option<Result<Kind, i32>> {
        let node = self.proc_node(i, path)?;
        let write = flags & O_ACCMODE != 0;
        Some(match node {
            Node::Dir(_) if write => Err(EISDIR),
            Node::Dir(_) => Ok(Kind::Dir { path: self.proc_name(i, String::from(path)), entries: Vec::new() }),
            _ if flags & O_DIRECTORY != 0 => Err(ENOTDIR),
            Node::Text(_) if !write => Ok(Kind::Text { path: self.proc_name(i, String::from(path)), data: Vec::new() }),
            _ => Err(EACCES),
        })
    }
    pub(super) fn proc_stat(&mut self, i: usize, path: &str) -> Option<fs::Stat> {
        let mode = match self.proc_node(i, path)? {
            Node::Dir(_) if path.ends_with("/fd") => fs::S_IFDIR | 0o500,
            Node::Dir(_) => fs::S_IFDIR | 0o555,
            Node::Text(_) => fs::S_IFREG | 0o444,
            Node::Link(_) => 0o120777,
        };
        Some(node_stat(path, mode))
    }
}
/// The stat of such a node: root's, as every process here, and of no size, as Linux says.
pub fn node_stat(path: &str, mode: u32) -> fs::Stat {
    fs::Stat { mode, size: 0, mtime: 0, inode: fs::inode(path), rdev: 0 }
}
