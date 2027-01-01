//! Two independent preparations, one APPSTORE writer. Never reclaim the
//! writer on a timer: only its owner knows when abort/commit and cleanup end.
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

pub(super) static INSTALLS: Queue = Queue::new();
pub(super) const WAIT: Duration = Duration::from_secs(120);

struct State {
    packages: Vec<String>,
    writing: bool,
}

pub(super) struct Queue {
    state: Mutex<State>,
    changed: Condvar,
}

pub(super) struct Job<'a> {
    queue: &'a Queue,
    package: String,
    writing: bool,
}

impl Queue {
    pub(super) const fn new() -> Self {
        Self {
            state: Mutex::new(State { packages: Vec::new(), writing: false }),
            changed: Condvar::new(),
        }
    }

    fn wait(&self, timeout: Duration, busy: impl Fn(&State) -> bool) -> Result<MutexGuard<'_, State>, String> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let state = if !timeout.is_zero() && busy(&state) {
            self.changed.wait_timeout_while(state, timeout, |s| busy(s))
                .unwrap_or_else(|e| e.into_inner()).0
        } else {
            state
        };
        if busy(&state) {
            return Err("Another install is still in progress. Try again.".into());
        }
        Ok(state)
    }

    // Reserve the package (not its listing key) before reading the installed
    // baseline. A listing, version picker and GitHub link can name the same app.
    pub(super) fn start(&self, pkg: &str, timeout: Duration) -> Result<Job<'_>, String> {
        let mut state = self.wait(timeout, |s| s.packages.len() >= 2 || s.packages.iter().any(|p| p == pkg))?;
        state.packages.push(pkg.into());
        Ok(Job { queue: self, package: pkg.into(), writing: false })
    }
}

impl Job<'_> {
    pub(super) fn begin_write(&mut self, timeout: Duration) -> Result<(), String> {
        if !self.writing {
            self.queue.wait(timeout, |s| s.writing)?.writing = true;
            self.writing = true;
        }
        Ok(())
    }

    pub(super) fn writing(&self) -> bool {
        self.writing
    }
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        let mut state = self.queue.state.lock().unwrap_or_else(|e| e.into_inner());
        state.packages.retain(|pkg| pkg != &self.package);
        if self.writing {
            state.writing = false;
        }
        self.queue.changed.notify_all();
    }
}
