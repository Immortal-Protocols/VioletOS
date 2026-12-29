//! One decoder owns the source and its caches. The UI replaces pending
//! work instead of queueing intermediate views during a gesture.
use super::{
    layers::{Budget, Gate},
    plan::supporting,
    source::{Interest, Memory, Source},
    Job, Update,
};
use std::sync::{
    atomic::{AtomicUsize, Ordering::SeqCst},
    mpsc, Arc, Mutex,
};

pub(super) enum Task {
    View(Job),
    Prefetch(Job, mpsc::SyncSender<Arc<super::Ground>>),
    StopPrefetch,
    Clear,
}

enum Reply {
    Visible(mpsc::SyncSender<Update>),
    Margin(mpsc::SyncSender<Arc<super::Ground>>),
}

struct Work {
    id: usize,
    job: Job,
    reply: Reply,
}

#[derive(Default)]
struct Pending {
    clear: bool,
    next: Option<Work>,
}
impl Pending {
    // Each view owns its reply channel. Dropping the previous receiver
    // discards queued results and unblocks a sender even if Maps never
    // polls again (focus loss, or a switch to an installed archive).
    fn replace(&mut self, id: usize, task: Task) -> Option<mpsc::Receiver<Update>> {
        let (job, reply, receive) = match task {
            Task::Clear | Task::StopPrefetch => {
                self.clear |= matches!(task, Task::Clear);
                self.next = None;
                return None;
            }
            Task::View(job) => {
                let (send, receive) = mpsc::sync_channel(1);
                (job, Reply::Visible(send), Some(receive))
            }
            Task::Prefetch(job, send) => (job, Reply::Margin(send), None),
        };
        self.next = Some(Work { id, job, reply });
        receive
    }
}

pub(super) struct Worker {
    gate: Arc<Gate>,
    send: mpsc::SyncSender<()>,
    pending: Arc<Mutex<Pending>>,
    receive: Option<mpsc::Receiver<Update>>,
    generation: Arc<AtomicUsize>,
    wanted: Arc<Mutex<Interest>>,
}
impl Worker {
    fn channels() -> (Self, mpsc::Receiver<()>) {
        let (send, jobs) = mpsc::sync_channel(1);
        let worker = Self {
            send,
            receive: None,
            pending: Arc::default(),
            generation: Arc::default(),
            wanted: Arc::default(),
            gate: Arc::default(),
        };
        (worker, jobs)
    }

    pub(super) fn start() -> Option<Self> {
        let (worker, jobs) = Self::channels();
        let slot = worker.pending.clone();
        let seq = worker.generation.clone();
        let gate = worker.gate.clone();
        let latest = worker.wanted.clone();
        std::thread::Builder::new()
            .name("atlas source".into())
            .spawn(move || {
                let mut source = Source::open(latest.clone());
                let mut mem = Memory::default();
                for () in jobs {
                    let pending = std::mem::take(&mut *slot.lock().unwrap());
                    if pending.clear {
                        mem = Memory::default();
                    }
                    let Some(Work { id, job, reply }) = pending.next else {
                        continue;
                    };
                    let current = || seq.load(SeqCst) == id;
                    if current() {
                        let wanted = |tile| latest.lock().unwrap().tiles.contains(&tile);
                        let done = match reply {
                            Reply::Visible(done) => done,
                            Reply::Margin(send) => {
                                // Only the final geometry can extend a raster margin.
                                // Never send speculative frames, pins or search results.
                                if let Some(frame) =
                                    mem.stream(&mut source, job, &current, &wanted, &mut |_| {})
                                {
                                    if current() {
                                        let _ = send.try_send(frame.ground);
                                    }
                                }
                                continue;
                            }
                        };
                        let view = job.view.clone();
                        let result =
                            mem.stream(&mut source, job, &current, &wanted, &mut |frame| {
                                if current() {
                                    // Never drop the first cache. Later previews are cumulative.
                                    if frame.cache.is_some() {
                                        let _ = done.send(Update::Base(frame));
                                    } else {
                                        let _ = done.try_send(Update::Base(frame));
                                    }
                                }
                            });
                        if let Some(frame) = result.filter(|_| current()) {
                            if done.send(Update::Base(frame)).is_err() {
                                continue;
                            }
                            mem.annotations(
                                &view,
                                current,
                                || gate.wait(current),
                                |update| {
                                    let _ = done.send(update);
                                },
                            );
                        }
                    }
                }
            })
            .ok()?;
        Some(worker)
    }

    pub(super) fn poll(&mut self, budget: Budget) -> Result<Update, mpsc::TryRecvError> {
        let receive = self.receive.as_ref().ok_or(mpsc::TryRecvError::Empty)?;
        self.gate.set(budget);
        let result = receive.try_recv();
        if matches!(
            result,
            Ok(Update::Pins(_)) | Err(mpsc::TryRecvError::Disconnected)
        ) {
            self.receive = None;
        }
        result
    }

    pub(super) fn submit(&mut self, task: Task) {
        debug_assert!(
            self.receive.is_none() || !matches!(task, Task::Prefetch(..) | Task::StopPrefetch)
        );
        let tiles = match &task {
            Task::View(job) | Task::Prefetch(job, _) if job.view.net => {
                let mut v = job.view.tiles.clone();
                v.extend(supporting(
                    &v,
                    job.cam.z,
                    job.view.corridor,
                    job.view.origin,
                ));
                v
            }
            _ => vec![],
        };
        self.wanted.lock().unwrap().set(tiles);
        let id = self.generation.fetch_add(1, SeqCst) + 1;
        self.gate.set(Budget::Paused);
        let receive = self.pending.lock().unwrap().replace(id, task);
        // Release the slot lock before dropping a queued frame.
        self.receive = receive;
        // A queued wake already covers the latest position.
        let _ = self.send.try_send(());
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.wanted.lock().unwrap().set(vec![]);
        self.generation.fetch_add(1, SeqCst);
        self.gate.set(Budget::Paused);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        camera::Camera,
        ground::Tones,
        online::{View, DAM},
    };

    fn task() -> Task {
        Task::View(Job {
            reuse: false,
            view: View {
                corridor: None,
                origin: DAM,
                tiles: vec![],
                net: false,
                style: 0,
            },
            cam: Camera {
                x: 0.,
                y: 0.,
                z: 0.24,
            },
            tones: Tones::drawn(None),
        })
    }

    #[test]
    fn prefetch_cannot_publish_pins_and_stopping_preserves_decoded_tiles() {
        let _lock = crate::worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let (mut worker, _jobs) = Worker::channels();
        let Task::View(mut job) = task() else {
            unreachable!()
        };
        job.view.net = true;
        job.view.tiles = vec![crate::vector::Tile(14, 8416, 5384)];
        let (send, receive) = mpsc::sync_channel(1);
        worker.submit(Task::Prefetch(job, send));
        assert!(worker.receive.is_none());
        assert!(!worker.wanted.lock().unwrap().tiles.is_empty());
        worker.submit(Task::StopPrefetch);
        assert!(matches!(
            receive.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        assert!(worker.wanted.lock().unwrap().tiles.is_empty());
        let slot = worker.pending.lock().unwrap();
        assert!(!slot.clear && slot.next.is_none());
    }

    #[test]
    fn cancellation_survives_coalescing_and_only_the_latest_view_can_reply() {
        let _lock = crate::worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let mut slot = Pending::default();
        let _first = slot.replace(1, task());
        assert!(slot.replace(2, Task::Clear).is_none());
        let third = slot.replace(3, task()).unwrap();
        let fourth = slot.replace(4, task()).unwrap();
        assert!(slot.clear);
        assert!(matches!(
            third.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        let Work { id, reply, .. } = slot.next.take().unwrap();
        let Reply::Visible(reply) = reply else {
            unreachable!()
        };
        assert_eq!(id, 4);
        assert!(reply.send(Update::Pins(vec![])).is_ok());
        assert!(matches!(fourth.try_recv(), Ok(Update::Pins(_))));
    }

    #[test]
    fn leaving_with_a_full_reply_slot_releases_the_decoder_without_a_ui_poll() {
        let _lock = crate::worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let (mut worker, jobs) = Worker::channels();
        worker.submit(task());
        jobs.try_recv().unwrap();
        let work = worker.pending.lock().unwrap().next.take().unwrap();
        let Reply::Visible(sender) = work.reply else {
            unreachable!()
        };
        assert!(sender.send(Update::Streets(Default::default())).is_ok());
        let (finished, result) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let closed = sender.send(Update::Pins(vec![])).is_err();
            finished.send(closed).unwrap();
        });
        worker.submit(Task::Clear);
        assert!(worker.receive.is_none());
        assert!(result
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap());
        thread.join().unwrap();
    }
}
