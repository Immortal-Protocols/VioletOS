//! One foreground session owns one reader. A slow service cannot queue
//! more requests or deliver a fix into a new session.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender, TryRecvError},
    Arc,
};
use violet::location::Location;

pub(super) struct Reader {
    request: SyncSender<()>,
    reply: Receiver<Location>,
    active: Arc<AtomicBool>,
    pending: bool,
}

impl Reader {
    pub fn start(read: impl Fn() -> Location + Send + 'static) -> Option<Self> {
        let (request, jobs) = mpsc::sync_channel(1);
        let (send, reply) = mpsc::sync_channel(1);
        let active = Arc::new(AtomicBool::new(true));
        let current = active.clone();
        std::thread::Builder::new()
            .name("map location".into())
            .spawn(move || {
                for () in jobs {
                    if !current.load(Ordering::Acquire) {
                        break;
                    }
                    let fix = measure!(READ_FIX, read());
                    if send.send(fix).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            request,
            reply,
            active,
            pending: false,
        })
    }

    pub fn request(&mut self) -> bool {
        if !self.pending {
            self.pending = self.request.try_send(()).is_ok();
        }
        self.pending
    }

    pub fn pending(&self) -> bool {
        self.pending
    }

    pub fn take(&mut self) -> Option<Location> {
        if !self.pending {
            return None;
        }
        let fix = match self.reply.try_recv() {
            Ok(fix) => fix,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Location::Unavailable,
        };
        self.pending = false;
        Some(fix)
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

#[test]
fn a_blocked_read_never_blocks_the_ui_or_stacks_requests() {
    use std::time::Duration;
    let (release, gate) = mpsc::channel();
    let (started, calls) = mpsc::channel();
    let mut reader = Reader::start(move || {
        started.send(()).unwrap();
        gate.recv().unwrap()
    })
    .unwrap();
    assert!(reader.request());
    calls.recv_timeout(Duration::from_secs(2)).unwrap();
    for _ in 0..10 {
        assert!(reader.request());
        assert_eq!(reader.take(), None);
    }
    release.send(Location::Denied).unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(2);
    while reader.pending() {
        if let Some(result) = reader.take() {
            assert_eq!(result, Location::Denied);
        }
        assert!(std::time::Instant::now() < until);
        std::thread::yield_now();
    }
    drop(reader);
    assert_eq!(
        calls.recv_timeout(Duration::from_secs(2)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
}
