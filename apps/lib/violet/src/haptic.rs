//! Haptic feedback: the design's six signals (`tokens::haptic`, interactions.haptics in
//! os/interactions.js): `tick` a step that is one of many, `press` a key that does something
//! at once, `commit` a state that is now different, `success`, `warning`, `error`. An
//! application names the signal at the moment it happens; the runtime plays its pattern on the
//! phone's motor (runtime/open/haptic.rs). Nothing waits on it, and nothing happens where there
//! is no motor (the Mac, the emulator) or when the owner has turned touch signals off
//! (Settings › Sound and touch, `fp.haptics`).

use std::sync::{Arc, Condvar, Mutex, OnceLock};

mod waveform;
pub use waveform::{waveform, Waveform};

/// The signals by name, as the design writes them.
pub const KINDS: [&str; 6] = ["tick", "press", "commit", "success", "warning", "error"];

/// Are touch signals on in the look in use (Settings › Sound and touch › Touch signals). The
/// look is already read by every application that draws, and is read again only when a
/// setting has changed, so this costs nothing per signal.
pub fn allowed() -> bool {
    !crate::faceplate::look::look().is("haptics", "off")
}

struct Pending {
    kind: Option<&'static str>,
    closed: bool,
}

/// Single background worker that delivers the latest requested haptic signal so the UI thread
/// never waits on `/dev/violet/sys`.
struct Worker {
    shared: Arc<(Mutex<Pending>, Condvar)>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    fn spawn(mut sink: impl FnMut(&'static str) + Send + 'static) -> Option<Self> {
        let shared = Arc::new((Mutex::new(Pending { kind: None, closed: false }), Condvar::new()));
        let bg = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("violet-haptic".into())
            .spawn(move || {
                let (lock, cv) = &*bg;
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    while guard.kind.is_none() && !guard.closed {
                        guard = cv.wait(guard).unwrap_or_else(|e| e.into_inner());
                    }
                    if let Some(kind) = guard.kind.take() {
                        drop(guard);
                        sink(kind);
                        guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    } else if guard.closed {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { shared, thread: Some(thread) })
    }

    fn post(&self, kind: &'static str) {
        let (lock, cv) = &*self.shared;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        guard.kind = Some(kind);
        cv.notify_one();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        {
            let (lock, cv) = &*self.shared;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            guard.closed = true;
            cv.notify_one();
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

static WORKER: OnceLock<Option<Worker>> = OnceLock::new();

fn command(kind: &str) -> String {
    format!("haptic {kind}")
}

/// Feel `kind` now (one of `KINDS`, or snap/confirm for press/commit).
pub fn haptic(kind: &str) {
    let Some(signal) = waveform(kind) else {
        return;
    };
    if cfg!(not(target_env = "musl")) {
        return;
    }
    if !allowed() {
        return;
    }
    if let Some(worker) = WORKER.get_or_init(|| {
        Worker::spawn(|k| {
            let _ = crate::sys(&command(k));
        })
    }) {
        worker.post(signal.kind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::look;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn waveforms_use_the_existing_wire_commands() {
        use crate::faceplate::tokens::haptic as tokens;
        for (name, wire, steps) in [
            ("tick", "haptic tick", tokens::TICK),
            ("snap", "haptic press", tokens::PRESS),
            ("confirm", "haptic commit", tokens::COMMIT),
            ("error", "haptic error", &[30, 40, 30][..]),
        ] {
            let signal = waveform(name).unwrap();
            assert_eq!(command(signal.kind), wire);
            assert_eq!(signal.steps, steps);
        }
        for kind in KINDS {
            assert_eq!(waveform(kind).unwrap().kind, kind);
        }
        assert_eq!(waveform("buzz"), None);
    }

    /// Settings › Sound and touch › Touch signals: on unless the owner turned it off.
    #[test]
    fn touch_signals_are_on_unless_turned_off() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[]));
        assert!(allowed(), "on by default (os/shell.js haptics: true)");
        look::wear(look::settings_from(&[("haptics", "off")]));
        assert!(!allowed());
        look::wear(look::settings_from(&[("haptics", "on")]));
        assert!(allowed());
        look::wear(look::settings_from(&[]));
    }

    /// Fire-and-forget coalescing: a slow sink never blocks the caller, and bursts while busy
    /// coalesce to the latest signal on the single worker thread.
    #[test]
    fn worker_is_nonblocking_and_coalesces_latest_wins() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (seen_tx, seen_rx) = mpsc::channel();
        let mut first = true;
        let worker = Worker::spawn(move |kind| {
            let tid = std::thread::current().id();
            if first {
                first = false;
                let _ = started_tx.send(());
                let _ = release_rx.recv_timeout(Duration::from_secs(2));
            }
            let _ = seen_tx.send((kind, tid));
        })
        .expect("spawn worker");

        worker.post("tick");
        started_rx.recv_timeout(Duration::from_secs(2)).expect("first started");

        // While the worker is blocked in the first call, posting a burst must return immediately
        // and coalesce to the latest signal ("commit").
        let t0 = Instant::now();
        worker.post("press");
        worker.post("warning");
        worker.post("commit");
        assert!(t0.elapsed() < Duration::from_millis(50), "post must not block");

        release_tx.send(()).unwrap();
        let (k1, tid1) = seen_rx.recv_timeout(Duration::from_secs(2)).expect("first result");
        let (k2, tid2) = seen_rx.recv_timeout(Duration::from_secs(2)).expect("coalesced result");
        assert_eq!(k1, "tick");
        assert_eq!(k2, "commit");
        assert_eq!(tid1, tid2, "must reuse the same single worker thread");
        assert!(seen_rx.recv_timeout(Duration::from_millis(30)).is_err(), "intermediate signals must be coalesced");
    }
}
