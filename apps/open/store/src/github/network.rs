//! Only the HTTP reader runs apart. It never owns the installer job, sends
//! progress to the UI, writes a receipt, or issues an APPSTORE command.
use std::io::{self, Cursor, Read};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use violet::http::{self, Transfer};

pub(super) const TIMEOUT: &str = "Install timed out. Try again.";

pub(super) fn error(e: io::Error) -> String {
    match e.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => TIMEOUT.into(),
        _ => format!("Network error: {e}"),
    }
}

// A lookup timeout must not turn into "no release" or silently select a
// fallback when the requested metadata would otherwise be optional.
pub(super) fn optional<T>(result: Result<T, String>) -> Result<Option<T>, String> {
    match result {
        Err(e) if e == TIMEOUT => Err(e),
        other => Ok(other.ok()),
    }
}

pub(super) const REQUEST: Duration = Duration::from_secs(45);
const IDLE: Duration = Duration::from_secs(30);
const TOTAL: Duration = Duration::from_secs(30 * 60);
type Headers = &'static [(&'static str, &'static str)];

fn receive<T>(rx: &Receiver<io::Result<T>>, wait: Duration) -> io::Result<T> {
    match rx.recv_timeout(wait) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err(io::ErrorKind::TimedOut.into()),
        Err(RecvTimeoutError::Disconnected) => Err(io::Error::other("download stopped")),
    }
}

// Bound DNS, connection, redirects and response headers even on platforms
// where a socket timeout alone doesn't wake the caller. Late replies are
// discarded with the private channel, never delivered to a retry.
fn request<T: Send + 'static>(
    wait: Duration,
    work: impl FnOnce(Transfer, Sender<io::Result<T>>) + Send + 'static,
) -> io::Result<T> {
    let token = Transfer::default();
    let reader = token.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().spawn(move || work(reader, tx))?;
    let result = receive(&rx, wait);
    if result.is_err() {
        token.cancel();
    }
    result
}

pub(super) fn get(url: &str, headers: Headers, remaining: Duration) -> io::Result<http::Response> {
    let url = url.to_owned();
    if remaining.is_zero() {
        return Err(io::ErrorKind::TimedOut.into());
    }
    request(remaining, move |token, tx| {
        let _ = tx.send(http::get_cancellable(&url, headers, 32 << 20, &token));
    })
}

pub(super) fn stream(url: &str, headers: Headers) -> io::Result<(u16, Option<u64>, Body)> {
    let url = url.to_owned();
    request(REQUEST, move |token, tx| {
        let opened = http::get_stream_follow_cancellable(
            &url,
            headers,
            &[("User-Agent", "VioletOS")],
            super::MAX_REDIRECTS,
            &token,
        );
        let (status, length, reader) = match opened {
            Ok(parts) => parts,
            Err(e) => {
                let _ = tx.send(Err(e));
                return;
            }
        };
        send_body(token, tx, status, length, reader, IDLE);
    })
}

type Open = (u16, Option<u64>, Body);

fn send_body(
    token: Transfer,
    tx: Sender<io::Result<Open>>,
    status: u16,
    length: Option<u64>,
    mut reader: impl Read,
    idle: Duration,
) {
    // Rendezvous provides backpressure while the installer waits for the
    // writer. Time only waits for bytes, never the approval or commit itself.
    let (send, chunks) = mpsc::sync_channel(0);
    let body = Body {
        chunks,
        token: token.clone(),
        part: Cursor::default(),
        idle,
        started: Instant::now(),
        eof: false,
    };
    if tx.send(Ok((status, length, body))).is_err() {
        return;
    }
    while !token.cancelled() {
        let mut bytes = vec![0; 16 * 1024];
        let n = match reader.read(&mut bytes) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                let _ = send.send(Err(e));
                return;
            }
        };
        bytes.truncate(n);
        if send.send(Ok(bytes)).is_err() || n == 0 {
            return;
        }
    }
}

pub(super) struct Body {
    chunks: Receiver<io::Result<Vec<u8>>>,
    token: Transfer,
    part: Cursor<Vec<u8>>,
    idle: Duration,
    started: Instant,
    eof: bool,
}

impl Read for Body {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.eof || out.is_empty() {
            return Ok(0);
        }
        if self.part.position() == self.part.get_ref().len() as u64 {
            let left = TOTAL.saturating_sub(self.started.elapsed());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let bytes = receive(&self.chunks, self.idle.min(left))?;
            self.eof = bytes.is_empty();
            self.part = Cursor::new(bytes);
        }
        self.part.read(out)
    }
}

impl Drop for Body {
    fn drop(&mut self) {
        self.token.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_timeout_discards_late_reply_even_after_retry() {
        let (resume, paused) = mpsc::channel();
        let (ack, done) = mpsc::channel();
        let result = request(Duration::ZERO, move |token, tx| {
            paused.recv().unwrap();
            ack.send((token.cancelled(), tx.send(Ok(1)).is_err())).unwrap();
        });
        assert_eq!(error(result.unwrap_err()), TIMEOUT);
        assert!(optional::<()>(Err(TIMEOUT.into())).is_err());
        let retry = request(REQUEST, |_, tx| {
            tx.send(Ok(2)).unwrap();
        })
        .unwrap();
        assert_eq!(retry, 2);
        resume.send(()).unwrap();
        assert_eq!(done.recv_timeout(Duration::from_secs(2)).unwrap(), (true, true));
    }

    #[test]
    fn install_timeout_stops_a_stalled_body_and_allows_a_fresh_stream() {
        let (send, chunks) = mpsc::sync_channel(1);
        let token = Transfer::default();
        let mut stalled = Body {
            chunks,
            token: token.clone(),
            part: Cursor::default(),
            idle: Duration::ZERO,
            started: Instant::now(),
            eof: false,
        };
        send.send(Ok(b"part".to_vec())).unwrap();
        let mut bytes = Vec::new();
        assert_eq!(
            stalled.read_to_end(&mut bytes).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        assert_eq!(bytes, b"part");
        drop(stalled);
        assert!(token.cancelled());
        assert!(send.send(Ok(Vec::new())).is_err());

        let (_, _, mut retry) = request(REQUEST, |token, tx| {
            send_body(token, tx, 200, Some(6), &b"second"[..], IDLE);
        })
        .unwrap();
        bytes.clear();
        retry.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"second");
    }
}
