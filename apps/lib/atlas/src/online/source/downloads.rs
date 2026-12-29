//! A bounded set of transfers. The decoder owns the session budget,
//! including bytes reserved for responses it has yet to consume.
use super::{Tile, BODY, CAP};
use std::{
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
use violet::http;

const LANES: usize = 4;
#[derive(Default)]
pub(in crate::online) struct Interest {
    pub(in crate::online) tiles: Vec<Tile>,
    pub(super) running: Vec<(Tile, http::Transfer)>,
}
impl Interest {
    pub(in crate::online) fn set(&mut self, tiles: Vec<Tile>) {
        for (tile, token) in &self.running {
            if !tiles.contains(tile) {
                count!(CANCEL, 1);
                token.cancel();
            }
        }
        self.tiles = tiles;
    }
}
pub(super) struct Work {
    pub(super) tile: Tile,
    pub(super) rev: String,
    pub(super) limit: usize,
    pub(super) token: http::Transfer,
}
type Reply = (Work, std::io::Result<http::Response>);
pub(super) struct Downloads {
    send: mpsc::SyncSender<Work>,
    replies: mpsc::Receiver<Reply>,
    interest: Arc<Mutex<Interest>>,
}
impl Downloads {
    pub(super) fn start(
        interest: Arc<Mutex<Interest>>,
        fetch: fn(&Work) -> std::io::Result<http::Response>,
    ) -> Option<Self> {
        let (send, jobs) = mpsc::sync_channel::<Work>(LANES);
        let jobs = Arc::new(Mutex::new(jobs));
        let (done, replies) = mpsc::sync_channel(LANES);
        for i in 0..LANES {
            let jobs = jobs.clone();
            let done = done.clone();
            std::thread::Builder::new()
                .name(format!("atlas fetch {i}"))
                .spawn(move || loop {
                    let work = jobs.lock().unwrap().recv();
                    let Ok(work) = work else { break };
                    let response = fetch(&work);
                    if done.send((work, response)).is_err() {
                        break;
                    }
                })
                .ok()?;
        }
        Some(Self {
            send,
            replies,
            interest,
        })
    }

    // Reserve the worst case before dispatch, including replies awaiting
    // decode. At most four bodies can be outstanding, even across pans.
    pub(super) fn next(
        &self,
        tiles: &[Tile],
        rev: &str,
        used: &mut usize,
        current: &dyn Fn() -> bool,
    ) -> Option<Reply> {
        while current() {
            {
                let mut interest = self.interest.lock().unwrap();
                for &tile in tiles {
                    if interest.running.len() == LANES || *used == CAP {
                        break;
                    }
                    if !interest.tiles.contains(&tile)
                        || interest.running.iter().any(|(t, _)| *t == tile)
                    {
                        continue;
                    }
                    let limit = BODY.min(CAP - *used);
                    let token = http::Transfer::default();
                    // The running set includes queued jobs and pending replies.
                    // Never wait on a worker while holding the interest lock.
                    self.send
                        .try_send(Work {
                            tile,
                            rev: rev.into(),
                            limit,
                            token: token.clone(),
                        })
                        .ok()?;
                    interest.running.push((tile, token));
                    *used += limit;
                }
                if interest.running.is_empty() {
                    return None;
                }
            }
            let (work, result) = match self.replies.recv_timeout(Duration::from_millis(12)) {
                Ok(pair) => pair,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return None,
            };
            self.interest
                .lock()
                .unwrap()
                .running
                .retain(|(t, _)| *t != work.tile);
            let bytes = result.as_ref().map_or(work.token.received(), |r| {
                r.body.len().max(work.token.received())
            });
            *used -= work.limit - bytes.min(work.limit);
            if work.token.cancelled() || work.rev != rev || !tiles.contains(&work.tile) {
                continue;
            }
            return Some((work, result));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicUsize, Ordering::SeqCst},
        time::Instant,
    };
    #[test]
    fn last_bytes_can_only_be_reserved_once_and_unused_bytes_return() {
        let interest = Arc::new(Mutex::new(Interest::default()));
        let tiles = [Tile(14, 1, 1), Tile(14, 2, 1)];
        interest.lock().unwrap().set(tiles.to_vec());
        let pool = Downloads::start(interest.clone(), |work| {
            Ok(http::Response {
                status: 200,
                headers: vec![],
                body: vec![0; work.limit.min(6)],
            })
        })
        .unwrap();
        let mut used = CAP - 10;
        let (first, _) = pool.next(&tiles, "v1", &mut used, &|| true).unwrap();
        assert_eq!((first.tile, first.limit, used), (tiles[0], 10, CAP - 4));
        assert!(interest.lock().unwrap().running.is_empty());
        let (last, _) = pool.next(&tiles[1..], "v1", &mut used, &|| true).unwrap();
        assert_eq!((last.limit, used), (4, CAP));
        assert!(pool.next(&tiles, "v1", &mut used, &|| true).is_none());
    }

    #[test]
    fn four_in_flight_keep_overlap_and_cancel_obsolete() {
        static STARTED: AtomicUsize = AtomicUsize::new(0);
        static STOPPED: AtomicUsize = AtomicUsize::new(0);
        let interest = Arc::new(Mutex::new(Interest::default()));
        let tiles: Vec<_> = (0..5).map(|x| Tile(14, x, 1)).collect();
        interest.lock().unwrap().set(tiles.clone());
        let pool = Downloads::start(interest.clone(), |work| {
            STARTED.fetch_add(1, SeqCst);
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until {
                if work.token.cancelled() {
                    STOPPED.fetch_add(1, SeqCst);
                    return Err(std::io::Error::other("cancelled"));
                }
                if work.tile.1 == 3 && STOPPED.load(SeqCst) == 3 {
                    return Ok(http::Response {
                        status: 200,
                        headers: vec![],
                        body: vec![],
                    });
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(std::io::ErrorKind::TimedOut.into())
        })
        .unwrap();
        let mut used = 0;
        let until = Instant::now() + Duration::from_secs(4);
        let first = pool.next(&tiles, "version", &mut used, &|| {
            STARTED.load(SeqCst) < 4 && Instant::now() < until
        });
        assert!(first.is_none());
        assert_eq!(STARTED.load(SeqCst), 4);
        assert_eq!(used, 4 * BODY);
        interest.lock().unwrap().set(vec![tiles[3]]);
        let (kept, reply) = pool
            .next(&tiles[3..4], "version", &mut used, &|| {
                Instant::now() < until
            })
            .unwrap();
        assert_eq!(kept.tile, tiles[3]);
        assert!(reply.is_ok());
        assert_eq!(STARTED.load(SeqCst), 4);
        assert_eq!(STOPPED.load(SeqCst), 3);
    }
}
