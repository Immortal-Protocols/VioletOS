//! One decoder owns the source and its caches. The UI replaces pending
//! work instead of queueing intermediate views during a gesture.
use super::{
    download, https, layers, supporting, Downloads, Interest, Job, Memory, Source, Store, Task,
    Update,
};
use std::sync::{
    atomic::{AtomicUsize, Ordering::SeqCst},
    mpsc, Arc, Mutex,
};
use std::time::Instant;

#[derive(Default)]
struct Pending {
    clear: bool,
    next: Option<(usize, Job, mpsc::SyncSender<Update>)>,
}
impl Pending {
    // Each view owns its reply channel. Dropping the previous receiver
    // discards queued results and unblocks a sender even if Maps never
    // polls again (focus loss, or a switch to an installed archive).
    fn replace(&mut self, id: usize, task: Task) -> Option<mpsc::Receiver<Update>> {
        match task {
            Task::Cancel => {
                self.clear = true;
                self.next = None;
                None
            }
            Task::Load(job) => {
                let (send, receive) = mpsc::sync_channel(1);
                self.next = Some((id, job, send));
                Some(receive)
            }
        }
    }
}

pub(super) struct Worker {
    idle: Arc<layers::Idle>,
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
            idle: Arc::default(),
        };
        (worker, jobs)
    }

    pub(super) fn start() -> Option<Self> {
        let (worker, jobs) = Self::channels();
        let slot = worker.pending.clone();
        let seq = worker.generation.clone();
        let gate = worker.idle.clone();
        let latest = worker.wanted.clone();
        std::thread::Builder::new()
            .name("atlas source".into())
            .spawn(move || {
                let mut source = Source {
                    downloads: Downloads::start(latest.clone(), download),
                    fetch: https,
                    store: Store::open("/data".into()),
                    revision: None,
                    retry: Instant::now(),
                    used: 0,
                    detail: "",
                };
                let mut mem = Memory::default();
                for () in jobs {
                    let pending = std::mem::take(&mut *slot.lock().unwrap());
                    if pending.clear {
                        mem = Memory::default();
                    }
                    let Some((id, job, done)) = pending.next else {
                        continue;
                    };
                    let current = || seq.load(SeqCst) == id;
                    if current() {
                        let view = job.view.clone();
                        let result = mem.stream(
                            &mut source,
                            job,
                            &current,
                            &|tile| latest.lock().unwrap().tiles.contains(&tile),
                            &mut |frame| {
                                if current() {
                                    // Never drop the first cache. Later previews are cumulative.
                                    if frame.cache.is_some() {
                                        let _ = done.send(Update::Base(frame));
                                    } else {
                                        let _ = done.try_send(Update::Base(frame));
                                    }
                                }
                            },
                        );
                        if let Some(frame) = result.filter(|_| current()) {
                            if done.send(Update::Base(frame)).is_err() {
                                continue;
                            }
                            mem.annotations(
                                &view,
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

    pub(super) fn poll(&mut self, idle: bool) -> Result<Update, mpsc::TryRecvError> {
        let receive = self.receive.as_ref().ok_or(mpsc::TryRecvError::Empty)?;
        self.idle.set(idle);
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
        let tiles = match &task {
            Task::Load(job) if job.view.net => {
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
        self.idle.set(false);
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
        self.idle.set(false);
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
        Task::Load(Job {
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
    fn cancellation_survives_coalescing_and_only_the_latest_view_can_reply() {
        let _lock = crate::worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let mut slot = Pending::default();
        let _first = slot.replace(1, task());
        assert!(slot.replace(2, Task::Cancel).is_none());
        let third = slot.replace(3, task()).unwrap();
        let fourth = slot.replace(4, task()).unwrap();
        assert!(slot.clear);
        assert!(matches!(
            third.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        let (id, _, reply) = slot.next.take().unwrap();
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
        let (_, _, sender) = worker.pending.lock().unwrap().next.take().unwrap();
        assert!(sender.send(Update::Streets(Default::default())).is_ok());
        let (finished, result) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let closed = sender.send(Update::Pins(vec![])).is_err();
            finished.send(closed).unwrap();
        });
        worker.submit(Task::Cancel);
        assert!(worker.receive.is_none());
        assert!(result
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap());
        thread.join().unwrap();
    }
}
