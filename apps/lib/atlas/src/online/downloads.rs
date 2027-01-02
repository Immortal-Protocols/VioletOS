//! Four bounded download slots shared by successive views. Only the source
//! worker dispatches and accounts for replies. The UI can withdraw interest.
use super::{Tile, BASE, BODY, SESSION};
use std::{
    io,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
use violet::http;

const LANES: usize = 4;

#[derive(Clone, Default)]
pub(super) struct Interest(Arc<Mutex<Vec<(Tile, http::Transfer)>>>);

impl Interest {
    pub(super) fn retain(&self, visible: &[Tile]) {
        for (tile, token) in self.0.lock().unwrap().iter() {
            if !visible.contains(tile) {
                token.cancel();
            }
        }
    }
}

struct Work {
    tile: Tile,
    limit: usize,
    token: http::Transfer,
}

pub(super) struct Downloads {
    send: mpsc::SyncSender<Work>,
    replies: mpsc::Receiver<(Work, io::Result<Vec<u8>>)>,
    interest: Interest,
    reserved: usize,
    // The revision is pinned and the budget can only shrink. Remember the
    // last oversized tile so a small pan cannot immediately request it again.
    rejected: Option<(Tile, usize)>,
}

impl Downloads {
    // The source pins one provider revision for the lifetime of this pool.
    pub(super) fn start(
        interest: Interest,
        revision: &str,
        fetch: impl Fn(&str, usize, &http::Transfer) -> io::Result<Vec<u8>> + Send + Sync + 'static,
    ) -> Option<Self> {
        let (send, jobs) = mpsc::sync_channel::<Work>(LANES);
        let jobs = Arc::new(Mutex::new(jobs));
        let (done, replies) = mpsc::sync_channel(LANES);
        let fetch = Arc::new(fetch);
        for i in 0..LANES {
            let jobs = jobs.clone();
            let done = done.clone();
            let fetch = fetch.clone();
            let root = format!("{BASE}/{revision}");
            std::thread::Builder::new()
                .name(format!("atlas fetch {i}"))
                .spawn(move || loop {
                    let job = jobs.lock().unwrap().recv();
                    let Ok(work) = job else { break };
                    let Tile(z, x, y) = work.tile;
                    let url = format!("{root}/{z}/{x}/{y}.pbf");
                    let bytes = if work.token.cancelled() {
                        Err(io::ErrorKind::Interrupted.into())
                    } else {
                        fetch(&url, work.limit, &work.token)
                    };
                    if done.send((work, bytes)).is_err() {
                        break;
                    }
                })
                .ok()?;
        }
        Some(Self {
            send,
            replies,
            interest,
            reserved: 0,
            rejected: None,
        })
    }

    pub(super) fn reserved(&self) -> usize {
        self.reserved
    }

    pub(super) fn rejected_limit(&self, tiles: &[Tile]) -> Option<usize> {
        let (tile, limit) = self.rejected?;
        tiles.contains(&tile).then_some(limit)
    }

    /// Keep a slot and its byte reservation until the response is consumed,
    /// even if the request has been cancelled or the reply is already queued.
    pub(super) fn next(
        &mut self,
        missing: &[Tile],
        used: &mut usize,
        current: &impl Fn() -> bool,
    ) -> Option<(Tile, Vec<u8>)> {
        if self.rejected_limit(missing).is_some() {
            return None;
        }
        loop {
            {
                let mut running = self.interest.0.lock().unwrap();
                // Check under the same lock as retain so a pan cannot race
                // with dispatch and miss a newly registered transfer.
                if !current() {
                    return None;
                }
                // Only spent bytes can lower a request's limit. If other
                // transfers hold the space, wait for their actual sizes.
                let remaining = SESSION - *used;
                let limit = BODY.min(remaining);
                for &tile in missing {
                    if running.len() == LANES || limit == 0 || self.reserved + limit > remaining {
                        break;
                    }
                    if running.iter().any(|(t, _)| *t == tile) {
                        continue;
                    }
                    let token = http::Transfer::default();
                    self.send
                        .try_send(Work {
                            tile,
                            limit,
                            token: token.clone(),
                        })
                        .ok()?;
                    running.push((tile, token));
                    self.reserved += limit;
                }
                if running.is_empty() {
                    return None;
                }
            }
            let (work, bytes) = match self.replies.recv_timeout(Duration::from_millis(12)) {
                Ok(pair) => pair,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            };
            self.interest
                .0
                .lock()
                .unwrap()
                .retain(|(t, _)| *t != work.tile);
            self.reserved -= work.limit;
            let size = bytes.as_ref().map_or(0, Vec::len);
            *used += size.max(work.token.received()).min(work.limit);
            if work.token.cancelled() || !missing.contains(&work.tile) {
                continue;
            }
            match bytes {
                Ok(body) if body.len() <= work.limit => return Some((work.tile, body)),
                Err(e) if e.kind() != io::ErrorKind::FileTooLarge => return None,
                _ => {
                    self.rejected = Some((work.tile, work.limit));
                    return None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    const TIMEOUT: Duration = Duration::from_secs(3);

    #[test]
    fn pan_keeps_the_shared_transfer_and_retires_the_other_three() {
        let interest = Interest::default();
        let (sent, started) = mpsc::channel();
        let mut pool = Downloads::start(interest.clone(), "v1", move |url, _, token| {
            let (send, release) = mpsc::channel();
            sent.send((url.to_owned(), token.clone(), send)).unwrap();
            release.recv_timeout(TIMEOUT).unwrap()
        })
        .unwrap();
        let active = AtomicBool::new(true);
        let mut used = 0;
        // Deliberately give the fifth tile a lower XYZ key. The source's
        // centre-first order determines admission, not network completion.
        let tiles = [4, 3, 2, 1, 0].map(|x| Tile(14, x, 1));
        std::thread::scope(|scope| {
            let old =
                scope.spawn(|| pool.next(&tiles, &mut used, &|| active.load(Ordering::Acquire)));
            let mut flights: Vec<_> = (0..4)
                .map(|_| started.recv_timeout(TIMEOUT).unwrap())
                .collect();
            flights.sort_by(|a, b| a.0.cmp(&b.0));
            let (url, shared, finish) = flights.pop().unwrap();
            assert!(url.ends_with("/14/4/1.pbf"));
            assert!(flights[0].0.ends_with("/14/1/1.pbf"));
            active.store(false, Ordering::Release);
            interest.retain(&tiles[..1]);
            assert!(!shared.cancelled());
            for (_, token, release) in flights {
                assert!(token.cancelled());
                release
                    .send(Err(io::ErrorKind::Interrupted.into()))
                    .unwrap();
            }
            assert!(old.join().unwrap().is_none());
            finish.send(Ok(vec![7])).unwrap();
        });
        assert_eq!(
            pool.next(&tiles[..1], &mut used, &|| true),
            Some((tiles[0], vec![7]))
        );
        assert!(
            started.try_recv().is_err(),
            "shared tile was requested twice"
        );
        assert_eq!(used, 1);
    }

    #[test]
    fn defer_the_third_tile_until_the_first_two_reservations_settle() {
        // After 45 tiles the session can fit the whole next column, but
        // reserving 2 MiB twice leaves only 322 KiB for the third request.
        const TILE_BYTES: usize = 630 * 1024;
        let mut used = 45 * TILE_BYTES;
        let mut missing: Vec<_> = (0..3).map(|y| Tile(14, 15, y)).collect();
        let mut pool = Downloads::start(Interest::default(), "v1", |_, limit, _| {
            (limit >= TILE_BYTES)
                .then(|| vec![0; TILE_BYTES])
                .ok_or_else(|| io::ErrorKind::FileTooLarge.into())
        })
        .unwrap();

        // Both full reservations fit initially. Even after the first
        // reply, the third tile must wait for the other reservation.
        for reserved in [BODY, 0, 0] {
            let (tile, body) = pool
                .next(&missing, &mut used, &|| true)
                .expect("all three fixed-size tiles fit the session budget");
            assert_eq!(body.len(), TILE_BYTES);
            assert_eq!(pool.reserved(), reserved);
            missing.retain(|t| *t != tile);
        }
        assert_eq!(used, 48 * TILE_BYTES);
        assert!(missing.is_empty());
    }

    #[test]
    fn a_rejected_tile_does_not_spend_the_balance_or_block_a_smaller_tile() {
        let large = Tile(14, 1, 1);
        let small = Tile(14, 2, 1);
        let mut used = SESSION - 10;
        let mut pool = Downloads::start(Interest::default(), "v1", |url, limit, _| {
            assert_eq!(limit, 10);
            if url.ends_with("/1/1.pbf") {
                Err(io::ErrorKind::FileTooLarge.into())
            } else {
                Ok(vec![0; 6])
            }
        })
        .unwrap();
        assert!(pool.next(&[large], &mut used, &|| true).is_none());
        assert_eq!(pool.reserved(), 0);
        assert!(pool.next(&[small, large], &mut used, &|| true).is_none());
        assert_eq!(used, SESSION - 10);
        assert_eq!(pool.next(&[small], &mut used, &|| true).unwrap().0, small);
        assert_eq!(used, SESSION - 4);
    }

    #[test]
    fn final_bytes_are_reserved_only_once_and_unused_capacity_returns() {
        let tiles = [Tile(14, 1, 1), Tile(14, 2, 1)];
        let mut pool = Downloads::start(Interest::default(), "v1", |_, limit, _| {
            Ok(vec![0; limit.min(6)])
        })
        .unwrap();
        let mut used = SESSION - 10;
        let (first, body) = pool.next(&tiles, &mut used, &|| true).unwrap();
        assert_eq!((first, body.len(), used), (tiles[0], 6, SESSION - 4));
        assert_eq!(pool.reserved(), 0);
        let (last, body) = pool.next(&tiles[1..], &mut used, &|| true).unwrap();
        assert_eq!((last, body.len(), used), (tiles[1], 4, SESSION));
        assert!(pool.next(&tiles, &mut used, &|| true).is_none());
    }
}
