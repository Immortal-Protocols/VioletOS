//! The connection to the relay: a WebSocket client (ws:// or wss:// with
//! rustls) on its own thread that reconnects by itself, with waits growing
//! from 1 to 30 seconds, until the app drops its sender.
use crate::{
    handoff::{self, Heartbeat, Stability, Step},
    voice_path,
};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, SendError, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

// HTTP serializes uploads. Allow one ordinary one-second POST plus
// scheduling jitter, without lengthening the WebSocket queue.
const POLL_AUDIO: Duration = Duration::from_millis(1500);

struct QueueState {
    final_control: Option<Vec<u8>>,
    high: VecDeque<Vec<u8>>,
    audio: VecDeque<(Instant, Vec<u8>)>,
    audio_lifetime: Duration,
    low: VecDeque<Vec<u8>>,
    nudged: bool,
    tx_closed: bool,
    rx_closed: bool,
}

struct Queue {
    state: Mutex<QueueState>,
    cv: Condvar,
    queued: AtomicUsize,
    live: AtomicBool,
    mobile: AtomicBool,
    mic_enabled: AtomicBool,
    audio_epoch: AtomicUsize,
}

impl Queue {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(QueueState {
                final_control: None,
                high: VecDeque::new(),
                audio: VecDeque::new(),
                audio_lifetime: handoff::FRESH_AUDIO,
                low: VecDeque::new(),
                nudged: false,
                tx_closed: false,
                rx_closed: false,
            }),
            cv: Condvar::new(),
            queued: AtomicUsize::new(0),
            live: AtomicBool::new(false),
            mobile: AtomicBool::new(false),
            mic_enabled: AtomicBool::new(false),
            audio_epoch: AtomicUsize::new(0),
        })
    }

    fn voice(&self, live: bool, muted: bool) {
        let enabled = live && !muted;
        if self.mic_enabled.swap(enabled, Ordering::AcqRel) && !enabled {
            self.clear_audio();
        }
        self.live.store(live, Ordering::Release);
    }

    fn clear_audio(&self) {
        self.clear_audio_locked(&mut self.state.lock().unwrap());
    }

    fn clear_audio_locked(&self, s: &mut QueueState) {
        self.audio_epoch.fetch_add(1, Ordering::Release);
        dec_queued(&self.queued, s.audio.len());
        s.audio.clear();
    }

    fn push(&self, m: Vec<u8>, low_priority: bool) -> Result<(), SendError<Vec<u8>>> {
        let mut s = self.state.lock().unwrap();
        if s.rx_closed {
            return Err(SendError(m));
        }
        if m.is_empty() {
            s.nudged = true;
        } else {
            self.queued.fetch_add(1, Ordering::Relaxed);
            if low_priority {
                s.low.push_back(m);
            } else {
                s.high.push_back(m);
            }
        }
        self.cv.notify_one();
        Ok(())
    }
}

enum RecvItem {
    Msg(Vec<u8>),
    Audio(Vec<u8>),
    Nudge,
}

struct OutboxRx {
    queue: Arc<Queue>,
}

impl OutboxRx {
    fn live(&self) -> bool {
        self.queue.live.load(Ordering::Acquire)
    }

    // End can arrive during a busy relay's backoff, after we already
    // decided to retry on mobile. The ordinary route needs a fresh hello.
    fn begin_attempt(&self, mobile: bool, events: &Sender<Net>) -> bool {
        let pinned = mobile && self.live();
        self.queue.mobile.store(pinned, Ordering::Release);
        if mobile && !pinned {
            let _ = events.send(Net::Interrupted { route_changed: true });
        }
        pinned
    }

    fn pop_locked(&self, s: &mut QueueState) -> Option<RecvItem> {
        if let Some(control) = s.final_control.take() {
            return Some(RecvItem::Msg(control));
        }
        // After End only the final control is allowed on the pinned socket.
        if self.queue.mobile.load(Ordering::Acquire) && !self.live() {
            return None;
        }
        while s.audio.front().is_some_and(|(at, _)| !self.live() || at.elapsed() > s.audio_lifetime) {
            s.audio.pop_front();
            self.dec_queued(1);
        }
        if let Some(m) = s.high.pop_front() {
            Some(RecvItem::Msg(m))
        } else if let Some((_, m)) = s.audio.pop_front() {
            Some(RecvItem::Audio(m))
        } else if let Some(m) = s.low.pop_front() {
            Some(RecvItem::Msg(m))
        } else if s.nudged {
            s.nudged = false;
            Some(RecvItem::Nudge)
        } else {
            None
        }
    }

    fn try_recv(&self) -> Result<RecvItem, TryRecvError> {
        let mut s = self.queue.state.lock().unwrap();
        if let Some(item) = self.pop_locked(&mut s) {
            Ok(item)
        } else if s.tx_closed {
            Err(TryRecvError::Disconnected)
        } else {
            Err(TryRecvError::Empty)
        }
    }

    fn recv_timeout(&self, timeout: Duration) -> Result<RecvItem, RecvTimeoutError> {
        let mut s = self.queue.state.lock().unwrap();
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(item) = self.pop_locked(&mut s) {
                return Ok(item);
            }
            if s.tx_closed {
                return Err(RecvTimeoutError::Disconnected);
            }
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return Err(RecvTimeoutError::Timeout);
            }
            let (guard, _) = self.queue.cv.wait_timeout(s, rem).unwrap();
            s = guard;
        }
    }

    fn dec_queued(&self, n: usize) {
        dec_queued(&self.queue.queued, n);
    }
}

impl Drop for OutboxRx {
    fn drop(&mut self) {
        if let Ok(mut s) = self.queue.state.lock() {
            s.rx_closed = true;
            self.queue.cv.notify_all();
        }
    }
}

enum OutboxInner {
    Queue(Arc<Queue>),
    #[cfg(test)]
    Channel {
        tx: Sender<Vec<u8>>,
        queued: Arc<AtomicUsize>,
    },
}

/// Relay sender with priority queuing (`send` ahead of `send_low`) and an atomic
/// queued/in-flight counter so background telemetry (Shield) never starves
/// interactive control, voice, or VioletGlass requests behind a relay backlog.
pub struct Outbox {
    inner: OutboxInner,
}

impl Outbox {
    pub fn mobile(&self) -> bool {
        match &self.inner {
            OutboxInner::Queue(q) => q.mobile.load(Ordering::Acquire),
            #[cfg(test)]
            OutboxInner::Channel { .. } => false,
        }
    }

    pub fn voice(&self, live: bool, muted: bool) {
        match &self.inner {
            OutboxInner::Queue(q) => q.voice(live, muted),
            #[cfg(test)]
            OutboxInner::Channel { .. } => {}
        }
    }

    /// Publish the last sealed End or unpair before dropping the mobile path.
    /// It gets one bounded send, ahead of any other traffic.
    pub fn finish_voice(&self, control: Vec<u8>) {
        match &self.inner {
            OutboxInner::Queue(q) if self.mobile() => {
                let mut s = q.state.lock().unwrap();
                if s.rx_closed {
                    return;
                }
                q.mic_enabled.store(false, Ordering::Release);
                q.clear_audio_locked(&mut s);
                if s.final_control.replace(control).is_none() {
                    q.queued.fetch_add(1, Ordering::Relaxed);
                }
                q.live.store(false, Ordering::Release);
                q.cv.notify_one();
            }
            _ => {
                let _ = self.send(control);
            }
        }
    }

    pub fn send_audio(&self, m: Vec<u8>) {
        match &self.inner {
            OutboxInner::Queue(q) => {
                let mut s = q.state.lock().unwrap();
                if !s.rx_closed && q.mic_enabled.load(Ordering::Acquire) {
                    // One packet per 40 ms of microphone samples.
                    if s.audio.len() >= (s.audio_lifetime.as_millis() / 40) as usize {
                        s.audio.pop_front();
                        dec_queued(&q.queued, 1);
                    }
                    q.queued.fetch_add(1, Ordering::Relaxed);
                    s.audio.push_back((Instant::now(), m));
                    q.cv.notify_one();
                }
            }
            #[cfg(test)]
            OutboxInner::Channel { .. } => {
                let _ = self.send(m);
            }
        }
    }

    pub fn send(&self, m: Vec<u8>) -> Result<(), SendError<Vec<u8>>> {
        self.enqueue(m, false)
    }

    /// Low-priority send for background telemetry (e.g. Shield) so interactive
    /// messages always jump ahead in the next relay batch or WebSocket write.
    pub fn send_low(&self, m: Vec<u8>) -> Result<(), SendError<Vec<u8>>> {
        self.enqueue(m, true)
    }

    fn enqueue(&self, m: Vec<u8>, low_priority: bool) -> Result<(), SendError<Vec<u8>>> {
        match &self.inner {
            OutboxInner::Queue(q) => q.push(m, low_priority),
            #[cfg(test)]
            OutboxInner::Channel { tx, queued } => {
                let count = !m.is_empty();
                if count {
                    queued.fetch_add(1, Ordering::Relaxed);
                }
                match tx.send(m) {
                    Ok(()) => Ok(()),
                    Err(e) => {
                        if count {
                            queued.fetch_sub(1, Ordering::Relaxed);
                        }
                        Err(e)
                    }
                }
            }
        }
    }

    pub fn queued(&self) -> usize {
        match &self.inner {
            OutboxInner::Queue(q) => q.queued.load(Ordering::Relaxed),
            #[cfg(test)]
            OutboxInner::Channel { queued, .. } => queued.load(Ordering::Relaxed),
        }
    }

    #[cfg(test)]
    pub fn from_sender(tx: Sender<Vec<u8>>) -> Self {
        Self {
            inner: OutboxInner::Channel {
                tx,
                queued: Arc::new(AtomicUsize::new(0)),
            },
        }
    }
}

impl Drop for Outbox {
    fn drop(&mut self) {
        match &self.inner {
            OutboxInner::Queue(q) => {
                q.voice(false, true);
                if let Ok(mut s) = q.state.lock() {
                    s.tx_closed = true;
                    q.cv.notify_all();
                }
            }
            #[cfg(test)]
            OutboxInner::Channel { .. } => {}
        }
    }
}

fn dec_queued(queued: &AtomicUsize, n: usize) {
    let mut cur = queued.load(Ordering::Relaxed);
    loop {
        let next = cur.saturating_sub(n);
        match queued.compare_exchange_weak(cur, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return,
            Err(observed) => cur = observed,
        }
    }
}

pub enum Net {
    /// Connected to the relay (not yet to the peer).
    Connected,
    PeerUp,
    PeerDown,
    Message(Vec<u8>),
    /// Lost the relay; the text says why.
    Lost(String),
    /// Changing the bearer requires a new hello, even after End.
    Interrupted { route_changed: bool },
}

/// The socket under TLS, written with plain write(): rustls writes records
/// with writev, which Open Runtimes before November 2026 answered with EAGAIN
/// on a blocking socket whose send ring was full.
struct Sock {
    tcp: TcpStream,
    live: bool,
    blocked: Option<Instant>,
}

impl Read for Sock {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.tcp.read(b)
    }
}

// Open Runtime has a receive deadline but a blocking send on a full
// ring can wait indefinitely. Bound just the live TLS writer. Retain the
// deadline across retries if rustls buffered the record before flushing.
fn voice_write(w: &mut impl Write, b: &[u8], blocked: &mut Option<Instant>) -> io::Result<usize> {
    loop {
        match w.write(b) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if blocked.get_or_insert_with(Instant::now).elapsed() >= handoff::STALL {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "voice send stalled"));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            result => {
                *blocked = None;
                return result;
            }
        }
    }
}

impl Write for Sock {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if !self.live {
            return self.tcp.write(b);
        }
        self.tcp.set_nonblocking(true)?;
        let result = voice_write(&mut self.tcp, b, &mut self.blocked);
        self.tcp.set_nonblocking(false)?;
        result
    }

    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

enum Stream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, Sock>>),
}
impl Read for Stream {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.read(b),
            Stream::Tls(s) => s.read(b),
        }
    }
}
impl Write for Stream {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.write(b),
            Stream::Tls(s) => s.write(b),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Plain(s) => s.flush(),
            Stream::Tls(s) => s.flush(),
        }
    }
}

fn tls() -> Arc<rustls::ClientConfig> {
    static C: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    C.get_or_init(|| {
        let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let c = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        Arc::new(c)
    })
    .clone()
}

/// "https://host[:port][/base]" or "http://…" (ws/wss are accepted too).
fn split(url: &str) -> Option<(bool, String, u16, String)> {
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://").or_else(|| url.strip_prefix("wss://")) {
        (true, r)
    } else {
        (false, url.strip_prefix("http://").or_else(|| url.strip_prefix("ws://"))?)
    };
    let (authority, base) = rest.split_once('/').map_or((rest, ""), |(a, b)| (a, b));
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().ok()?),
        None => (authority.to_string(), if secure { 443 } else { 80 }),
    };
    let base = base.trim_end_matches('/');
    Some((secure, host, port, if base.is_empty() { String::new() } else { format!("/{base}") }))
}

fn bad() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "bad relay address")
}

#[derive(Clone)]
struct Relay {
    url: String,
    mobile: bool,
    return_default: Arc<AtomicBool>,
    polling_active: Arc<AtomicBool>,
}

impl Relay {
    fn new(url: String, mobile: bool) -> Self {
        Self {
            url,
            mobile,
            return_default: Arc::new(AtomicBool::new(false)),
            polling_active: Arc::new(AtomicBool::new(true)),
        }
    }

    fn watch(&self) {
        if !self.mobile {
            return;
        }
        let destination = Relay::new(self.url.clone(), false);
        let flag = Arc::downgrade(&self.return_default);
        // Validate only the same TLS endpoint. No room ID, request, message
        // or mic data is sent, and there is no second relay registration.
        std::thread::spawn(move || {
            let mut stability = Stability::default();
            loop {
                std::thread::sleep(handoff::PROBE_GAP);
                let Some(return_default) = flag.upgrade() else { return };
                let paths = voice_path::paths();
                let valid =
                    paths.wifi.filter(|&id| probe(&destination).is_ok() && voice_path::paths().wifi == Some(id));
                if !paths.cellular || stability.update(Instant::now(), valid) {
                    return_default.store(true, Ordering::Release);
                    return;
                }
            }
        });
    }

    fn leave(&self, outgoing: &OutboxRx) -> bool {
        if !self.mobile {
            return false;
        }
        if outgoing.live() {
            return self.return_default.load(Ordering::Acquire);
        }
        outgoing.queue.state.lock().unwrap().final_control.is_none()
    }
}

fn probe(relay: &Relay) -> io::Result<()> {
    let mut stream = open_stream(relay, Duration::from_secs(2))?;
    let Stream::Tls(t) = &mut stream else { return Err(bad()) };
    while t.conn.is_handshaking() {
        t.conn.complete_io(&mut t.sock)?;
    }
    Ok(())
}

/// A TCP (and, for https, TLS) connection to the relay.
fn open_stream(url: &Relay, timeout: Duration) -> io::Result<Stream> {
    let (secure, host, port, _) = split(&url.url).ok_or_else(bad)?;
    let sock = if url.mobile {
        voice_path::mobile(&host, port)?
    } else if timeout <= handoff::STALL {
        // The runtime returns a policy-checked stand-in for this hostname.
        let addr = (host.as_str(), port).to_socket_addrs()?.next().ok_or_else(bad)?;
        TcpStream::connect_timeout(&addr, timeout)?
    } else {
        TcpStream::connect((host.as_str(), port))?
    };
    let _ = sock.set_nodelay(true);
    sock.set_read_timeout(Some(timeout))?;
    let _ = sock.set_write_timeout(Some(timeout));
    Ok(if secure {
        let name = rustls::pki_types::ServerName::try_from(host.clone()).map_err(|_| bad())?;
        let conn = rustls::ClientConnection::new(tls(), name).map_err(io::Error::other)?;
        let tcp = Sock { tcp: sock, live: timeout <= handoff::STALL, blocked: None };
        Stream::Tls(Box::new(rustls::StreamOwned::new(conn, tcp)))
    } else {
        Stream::Plain(sock)
    })
}

/// A relay that refused the WebSocket upgrade (a proxy in front of it).
const REFUSED: &str = "relay refused";

/// Whether an answer to the upgrade says "not now" rather than "no WebSockets
/// here": Cloud Run's 429 while it has no instance to give, or a front end's
/// 5xx. Those retry the WebSocket; polling would last until the app restarts.
fn temporary(code: u16) -> bool {
    code == 429 || ((500..600).contains(&code) && code != 501)
}

// A busy relay replied, so changing interfaces will not help. Use the same
// policy for a WebSocket handshake and an HTTP registration or upload.
fn relay_error(code: u16, response: String) -> io::Error {
    if temporary(code) {
        io::Error::new(io::ErrorKind::ResourceBusy, response)
    } else {
        io::Error::other(response)
    }
}

// The relay signals a restart or lost Redis connection with WebSocket
// status 1012. As with 1013 (try again later), the route itself worked.
fn close_error(payload: &[u8]) -> io::Error {
    match payload {
        [hi, lo, ..] if matches!(u16::from_be_bytes([*hi, *lo]), 1012 | 1013) => {
            io::Error::new(io::ErrorKind::ResourceBusy, "relay temporarily unavailable")
        }
        _ => io::Error::other("relay closed the connection"),
    }
}

fn connect(url: &Relay, path: &str, live: bool) -> io::Result<Stream> {
    let (_, host, _, base) = split(&url.url).ok_or_else(bad)?;
    let timeout = if live { handoff::STALL } else { Duration::from_secs(15) };
    let mut s = open_stream(url, timeout)?;
    let key = crate::secure::b64url(&crate::secure::random::<16>()).replace('-', "+").replace('_', "/");
    let req = format!(
        "GET {base}{path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}==\r\nSec-WebSocket-Version: 13\r\nUser-Agent: VioletOS-Agent/1\r\n\r\n"
    );
    s.write_all(req.as_bytes())?;
    s.flush()?;
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if s.read(&mut b)? == 0 || head.len() > 8192 {
            return Err(io::Error::other("relay closed during upgrade"));
        }
        head.push(b[0]);
    }
    let status = String::from_utf8_lossy(&head);
    if !status.starts_with("HTTP/1.1 101") {
        let line = status.lines().next().unwrap_or("");
        let code = line.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        let why = if temporary(code) { "relay busy" } else { REFUSED };
        return Err(relay_error(code, format!("{why}: {line}")));
    }
    Ok(s)
}

fn frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mask = crate::secure::random::<4>();
    let mut f = vec![0x80 | opcode];
    match payload.len() {
        n if n < 126 => f.push(0x80 | n as u8),
        n if n < 65536 => {
            f.push(0x80 | 126);
            f.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            f.push(0x80 | 127);
            f.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    f.extend_from_slice(&mask);
    f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i & 3]));
    f
}

/// Incoming bytes cut into WebSocket messages.
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
    partial: Vec<u8>,
    kind: u8,
}
impl Frames {
    fn next(&mut self) -> Option<(u8, Vec<u8>)> {
        loop {
            let b = &self.buf;
            if b.len() < 2 {
                return None;
            }
            let (fin, opcode, masked) = (b[0] & 0x80 != 0, b[0] & 15, b[1] & 0x80 != 0);
            let (mut at, mut n) = (2usize, (b[1] & 127) as usize);
            if n == 126 {
                if b.len() < 4 {
                    return None;
                }
                n = u16::from_be_bytes([b[2], b[3]]) as usize;
                at = 4;
            } else if n == 127 {
                if b.len() < 10 {
                    return None;
                }
                n = u64::from_be_bytes(b[2..10].try_into().unwrap()) as usize;
                at = 10;
            }
            let mask = if masked { at += 4; Some([b[at - 4], b[at - 3], b[at - 2], b[at - 1]]) } else { None };
            if b.len() < at + n {
                return None;
            }
            let mut data: Vec<u8> = self.buf[at..at + n].to_vec();
            if let Some(m) = mask {
                data.iter_mut().enumerate().for_each(|(i, v)| *v ^= m[i & 3]);
            }
            self.buf.drain(..at + n);
            if opcode >= 8 {
                return Some((opcode, data));
            }
            if opcode != 0 {
                self.kind = opcode;
            }
            self.partial.extend_from_slice(&data);
            if fin {
                return Some((self.kind, std::mem::take(&mut self.partial)));
            }
        }
    }
}

/// A relay that says nothing, or takes nothing, for this long is gone.
const QUIET: Duration = Duration::from_secs(60);

/// One connection, until it fails or the app hangs up (Ok).
fn session(url: &Relay, path: &str, events: &Sender<Net>, outgoing: &OutboxRx) -> io::Result<()> {
    let mut s = connect(url, path, outgoing.live())?;
    // Poll for new messages frequently, but give ordinary writes the full
    // quiet interval. Live TLS writes have their own shorter stall deadline.
    set_timeouts(&s, Duration::from_millis(10), QUIET);
    if events.send(Net::Connected).is_err() {
        return Ok(());
    }
    let mut frames = Frames::default();
    let mut buf = vec![0u8; 32 << 10];
    // The relay can upgrade a socket while it waits for Redis. It cannot
    // answer regular pings until it joins the room. The call's original
    // recovery deadline still runs while we wait for the first room event.
    let mut joined = false;
    let mut heartbeat = Heartbeat::default();
    url.watch();
    let (mut pinged, mut heard) = (Instant::now(), Instant::now());
    loop {
        if let Stream::Tls(t) = &mut s {
            t.sock.live = url.mobile || outgoing.live();
        }
        match s.read(&mut buf) {
            Ok(0) => return Err(io::Error::other("relay closed the connection")),
            Ok(n) => {
                heard = Instant::now();
                frames.buf.extend_from_slice(&buf[..n]);
                while let Some((op, data)) = frames.next() {
                    let e = match op {
                        1 if data.windows(4).any(|w| w == b"\"up\"") => Net::PeerUp,
                        1 if data.windows(6).any(|w| w == b"\"down\"") => Net::PeerDown,
                        2 => Net::Message(data),
                        8 => return Err(close_error(&data)),
                        10 if data == b"voice" => {
                            heartbeat.pong();
                            continue;
                        }
                        9 => {
                            s.write_all(&frame(10, &data))?;
                            continue;
                        }
                        _ => continue,
                    };
                    joined = true;
                    if events.send(e).is_err() {
                        return Ok(());
                    }
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e),
        }
        if url.leave(outgoing) {
            return Err(io::Error::other("return to default route"));
        }
        let mut wrote = false;
        match heartbeat.poll(Instant::now(), joined && outgoing.live()) {
            Step::Ping => {
                s.write_all(&frame(9, b"voice"))?;
                wrote = true;
            }
            Step::Retry => return Err(io::Error::other("voice relay stalled")),
            Step::Wait => {}
        }
        let mut drained = 0usize;
        // Return to the read and heartbeat checks even with a busy outbox.
        while drained < 32 {
            match outgoing.try_recv() {
                Ok(RecvItem::Nudge) => continue,
                Ok(RecvItem::Msg(m) | RecvItem::Audio(m)) => {
                    drained += 1;
                    if let Err(e) = s.write_all(&frame(2, &m)) {
                        outgoing.dec_queued(drained);
                        return Err(e);
                    }
                    wrote = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    outgoing.dec_queued(drained);
                    let _ = s.write_all(&frame(8, &[])).and_then(|_| s.flush());
                    return Ok(());
                }
            }
        }
        if !outgoing.live() && pinged.elapsed() > Duration::from_secs(20) {
            s.write_all(&frame(9, b"violet"))?;
            pinged = Instant::now();
            wrote = true;
        }
        if wrote {
            let flush_res = s.flush();
            outgoing.dec_queued(drained);
            flush_res?;
        } else if drained > 0 {
            outgoing.dec_queued(drained);
        }
        if heard.elapsed() > QUIET {
            return Err(io::Error::other("relay went quiet"));
        }
    }
}

fn set_timeout(s: &Stream, d: Duration) {
    set_timeouts(s, d, d);
}

fn set_timeouts(s: &Stream, read: Duration, write: Duration) {
    let t = match s {
        Stream::Plain(t) => t,
        Stream::Tls(t) => &t.get_ref().tcp,
    };
    let _ = t.set_read_timeout(Some(read));
    let _ = t.set_write_timeout(Some(write));
}

/// Proactively drop kept-alive HTTP sockets after this idle gap so a proxy/NAT
/// silent drop cannot stall the next interactive request for a full read timeout.
const IDLE_KEEPALIVE: Duration = Duration::from_secs(25);

struct KeptConn {
    stream: Stream,
    last_used: Instant,
}

/// One HTTP request on a kept-alive connection (reopened when the server closes it).
fn http(
    conn: &mut Option<KeptConn>,
    url: &Relay,
    timeout: Duration,
    method: &str,
    path: &str,
    body: &[u8],
) -> io::Result<(u16, Vec<u8>)> {
    let started = Instant::now();
    if conn.as_ref().is_some_and(|c| c.last_used.elapsed() >= IDLE_KEEPALIVE) {
        *conn = None;
    }
    let fresh = conn.is_none();
    http_once(conn, url, timeout, method, path, body)
        .map_err(|e| io::Error::new(e.kind(), format!("{method} after {} ms ({}): {e}", started.elapsed().as_millis(), if fresh { "new" } else { "kept" })))
}

fn http_once(
    conn: &mut Option<KeptConn>,
    url: &Relay,
    timeout: Duration,
    method: &str,
    path: &str,
    body: &[u8],
) -> io::Result<(u16, Vec<u8>)> {
    let (_, host, _, base) = split(&url.url).ok_or_else(bad)?;
    let fresh = conn.is_none();
    // Only the download loop may retry a GET, after checking whether
    // this session is still current. A stale poll reclaims the room.
    let retry = !fresh && method != "GET" && timeout != handoff::STALL;
    let t0 = Instant::now();
    if fresh {
        let mut st = open_stream(url, timeout).map_err(|e| io::Error::new(e.kind(), format!("connect: {e}")))?;
        let t1 = t0.elapsed().as_millis();
        if let Stream::Tls(t) = &mut st {
            while t.conn.is_handshaking() {
                t.conn.complete_io(&mut t.sock).map_err(|e| io::Error::new(e.kind(), format!("TLS after connect {t1} ms, {} ms: {e}", t0.elapsed().as_millis())))?;
            }
        }
        *conn = Some(KeptConn { stream: st, last_used: Instant::now() });
    } else if let Some(c) = conn.as_ref() {
        // Always enforce the caller's timeout on reused sockets (e.g. a 6 s POST
        // reusing the connection opened by the initial 15 s registration POST).
        set_timeout(&c.stream, timeout);
    }
    let s = &mut conn.as_mut().unwrap().stream;
    if let Stream::Tls(t) = s {
        t.sock.live = timeout == handoff::STALL;
    }
    let head = format!(
        "{method} {base}{path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nUser-Agent: VioletOS-Agent/1\r\n\r\n",
        body.len()
    );
    // TCP or TLS may have taken longer than the upload side's timeout.
    // Registering the old poll ID now would evict the replacement phone.
    if method == "GET" && !url.polling_active.load(Ordering::Acquire) {
        *conn = None;
        return Err(io::ErrorKind::ConnectionAborted.into());
    }
    let sent = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body)).and_then(|_| s.flush());
    if let Err(e) = sent {
        *conn = None;
        // A kept-alive connection the server dropped: try once more on a new one.
        return if !retry { Err(e) } else { http_once(conn, url, timeout, method, path, body) };
    }
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match s.read(&mut b) {
            Ok(1) => head.push(b[0]),
            Ok(_) if head.is_empty() && retry => {
                *conn = None;
                return http_once(conn, url, timeout, method, path, body);
            }
            Ok(_) => {
                *conn = None;
                return Err(io::Error::other("relay closed the connection"));
            }
            Err(e) => {
                *conn = None;
                let e = io::Error::new(e.kind(), format!("reply, {} ms in: {e}", t0.elapsed().as_millis()));
                // A kept-alive connection a proxy dropped without a word: once more on a new one.
                return if !retry { Err(e) } else { http_once(conn, url, timeout, method, path, body) };
            }
        }
        if head.len() > 16384 {
            *conn = None;
            return Err(io::Error::other("bad reply from the relay"));
        }
    }
    let text = String::from_utf8_lossy(&head).to_ascii_lowercase();
    let status = text.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let len = text.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok()).unwrap_or(0usize);
    let mut data = vec![0u8; len];
    if let Err(e) = s.read_exact(&mut data) {
        *conn = None;
        return Err(e);
    }
    if text.contains("connection: close") {
        *conn = None;
    } else if let Some(c) = conn.as_mut() {
        c.last_used = Instant::now();
    }
    Ok((status, data))
}

fn poll_frames(data: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 5 <= data.len() {
        let n = u32::from_be_bytes(data[at + 1..at + 5].try_into().unwrap()) as usize;
        if at + 5 + n > data.len() {
            break;
        }
        out.push((data[at], data[at + 5..at + 5 + n].to_vec()));
        at += 5 + n;
    }
    out
}

/// How long an upload waits for more messages to send with the first.
const BATCH: Duration = Duration::from_millis(20);

/// The relay over plain HTTP, for proxies that refuse WebSockets (a Chariot's):
/// messages go up in POSTs, one at a time with what queued meanwhile, and come down in GETs the relay
/// holds for up to 8 seconds, on a thread of their own.
fn poll_session(url: &Relay, room: &str, role: &str, events: &Sender<Net>, outgoing: &OutboxRx) -> io::Result<()> {
    let id = crate::secure::hex(&crate::secure::random::<8>());
    let send_path = format!("/v1/send/{room}?role={role}&id={id}");
    let recv_path = format!("/v1/recv/{room}?role={role}&id={id}");
    let mut up: Option<KeptConn> = None;
    let timeout = if outgoing.live() { handoff::STALL } else { Duration::from_secs(15) };
    let (status, _) = http(&mut up, url, timeout, "POST", &send_path, &[])?;
    if status != 200 {
        return Err(relay_error(status, format!("relay answered {status}")));
    }
    if events.send(Net::Connected).is_err() {
        return Ok(());
    }
    url.watch();
    let alive = &url.polling_active;
    let failure = Arc::new(Mutex::new(None::<io::Error>));
    {
        let queue = Arc::clone(&outgoing.queue);
        let (url, events, alive, failure) = (url.clone(), events.clone(), alive.clone(), failure.clone());
        std::thread::spawn(move || {
            let mut down: Option<KeptConn> = None;
            let mut misses = 0;
            while alive.load(Ordering::Acquire) {
                // GET normally waits up to 8 s. A healthy upload alone cannot
                // detect a stalled download, even with voice heartbeats.
                let live = queue.live.load(Ordering::Acquire);
                let timeout = Duration::from_secs(if live { 10 } else { 15 });
                match http(&mut down, &url, timeout, "GET", &recv_path, &[]) {
                    Ok((200, data)) => {
                        if !alive.load(Ordering::Acquire) {
                            return;
                        }
                        misses = 0;
                        for (op, m) in poll_frames(&data) {
                            let e = match op {
                                1 if m.windows(4).any(|w| w == b"\"up\"") => Net::PeerUp,
                                1 if m.windows(6).any(|w| w == b"\"down\"") => Net::PeerDown,
                                2 if !m.is_empty() => Net::Message(m),
                                _ => continue,
                            };
                            if events.send(e).is_err() {
                                alive.store(false, Ordering::Release);
                                return;
                            }
                        }
                    }
                    // A proxy's own timeout or hiccup: ask again.
                    Ok((code, _)) if !live && temporary(code) => {
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    Ok((code, _)) => {
                        *failure.lock().unwrap() = Some(relay_error(code, format!("relay answered {code}")));
                        break;
                    }
                    // A blip: try again a few times before giving up on the relay.
                    Err(e) => {
                        println!("agent: relay: {e}");
                        misses += 1;
                        if queue.live.load(Ordering::Acquire) || misses >= 4 {
                            *failure.lock().unwrap() = Some(e);
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
            }
            alive.store(false, Ordering::Release);
        });
    }
    let mut posted = Instant::now();
    let result = loop {
        if url.leave(outgoing) {
            break Err(io::Error::other("return to default route"));
        }
        if !alive.load(Ordering::Acquire) {
            break Err(failure.lock().unwrap().take().unwrap_or_else(|| io::Error::other("relay lost")));
        }
        let epoch = outgoing.queue.audio_epoch.load(Ordering::Acquire);
        let mut audio = Vec::new();
        let first = match outgoing.recv_timeout(Duration::from_millis(200)) {
            Ok(RecvItem::Audio(m)) => {
                audio.push(0..5 + m.len());
                m
            }
            Err(RecvTimeoutError::Timeout) if outgoing.live() && posted.elapsed() >= handoff::HEARTBEAT => Vec::new(),
            Ok(RecvItem::Nudge) => continue,
            Ok(RecvItem::Msg(m)) => m,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break Ok(()),
        };
        let mut batch = Vec::new();
        let mut batch_msgs = 0usize;
        let add = |b: &mut Vec<u8>, count: &mut usize, m: &[u8]| {
            if m.is_empty() {
                return;
            }
            *count += 1;
            b.push(2);
            b.extend_from_slice(&(m.len() as u32).to_be_bytes());
            b.extend_from_slice(m);
        };
        add(&mut batch, &mut batch_msgs, &first);
        // Everything queued while the last POST was out, and what follows within
        // 20 ms (a play report after a microphone chunk). No longer: a Chariot
        // already costs about a second a request, and one POST is out at a time,
        // so requests batch themselves; waiting 200 ms more only delayed every
        // play report and the start of every turn.
        let until = Instant::now() + BATCH;
        while batch.len() < 256 << 10 {
            match outgoing.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(RecvItem::Msg(m)) => add(&mut batch, &mut batch_msgs, &m),
                Ok(RecvItem::Audio(m)) => {
                    let start = batch.len();
                    add(&mut batch, &mut batch_msgs, &m);
                    audio.push(start..batch.len());
                }
                Ok(RecvItem::Nudge) => continue,
                Err(_) => break,
            }
        }
        // A mute, End or route loss can race the 20 ms batch window.
        // Keep control frames, even when they share a batch with stale mic data.
        if epoch != outgoing.queue.audio_epoch.load(Ordering::Acquire) {
            for range in audio.drain(..).rev() {
                batch.drain(range);
            }
        }
        // Only a 200 delivered the batch: a Chariot's front end answers 503 now
        // and then, and a batch taken as sent then (an install's answer) is lost.
        let mut tries = 0;
        let sent = loop {
            let timeout = if url.mobile || !audio.is_empty() || outgoing.live() {
                handoff::STALL
            } else {
                Duration::from_secs(6)
            };
            let e = match http(&mut up, url, timeout, "POST", &send_path, &batch) {
                Ok((200, _)) => break Ok(()),
                Ok((code, _)) => relay_error(code, format!("relay answered {code}")),
                Err(e) => e,
            };
            if url.mobile || !audio.is_empty() || outgoing.live() || tries >= 5 {
                break Err(e);
            }
            tries += 1;
            up = None;
            println!("agent: relay: {e}; again");
            std::thread::sleep(Duration::from_millis(300 * tries));
        };
        posted = Instant::now();
        outgoing.dec_queued(batch_msgs);
        if let Err(e) = sent {
            break Err(e);
        }
    };
    alive.store(false, Ordering::Release);
    result
}

/// Keep a connection to `url` for `room` as `role` until the returned sender is dropped.
pub fn spawn(url: String, room: [u8; 16], role: &'static str, events: Sender<Net>) -> Outbox {
    let queue = Queue::new();
    let rx = OutboxRx { queue: Arc::clone(&queue) };
    std::thread::spawn(move || {
        let path = format!("/v1/pipe/{}?role={role}", crate::secure::hex(&room));
        let mut wait = Duration::from_secs(1);
        let mut polling = false;
        let mut mobile = false;
        loop {
            let started = Instant::now();
            mobile = rx.begin_attempt(mobile, &events);
            let destination = Relay::new(url.clone(), mobile);
            let r = if polling {
                poll_session(&destination, &crate::secure::hex(&room), role, &events, &rx)
            } else {
                session(&destination, &path, &events, &rx)
            };
            let (net_down, busy) = match r {
                Ok(()) => return,
                Err(e) if !polling && e.to_string().starts_with(REFUSED) => {
                    println!("agent: the relay refuses WebSockets; polling over HTTP");
                    polling = true;
                    rx.queue.state.lock().unwrap().audio_lifetime = POLL_AUDIO;
                    continue;
                }
                Err(e) => {
                    let down = e.raw_os_error() == Some(101) || e.kind() == io::ErrorKind::NetworkUnreachable;
                    let busy = e.kind() == io::ErrorKind::ResourceBusy;
                    let loss = if rx.live() {
                        rx.queue.mic_enabled.store(false, Ordering::Release);
                        rx.queue.clear_audio();
                        let tls = split(&url).is_some_and(|(tls, _, _, _)| tls);
                        mobile = voice_path::paths().retry_mobile(tls, mobile, e.kind());
                        Net::Interrupted { route_changed: destination.mobile != mobile }
                    } else if destination.mobile {
                        // End can clear live before the pinned socket exits.
                        // The Mac needs a normal hello before resuming downloads.
                        mobile = false;
                        Net::Interrupted { route_changed: true }
                    } else {
                        mobile = false;
                        Net::Lost(e.to_string())
                    };
                    // Keep automatic transfers deferred through a mobile retry.
                    rx.queue.mobile.store(mobile, Ordering::Release);
                    if events.send(loss).is_err() {
                        return;
                    }
                    (down, busy)
                }
            };
            if started.elapsed() > Duration::from_secs(30) {
                wait = Duration::from_secs(1);
            }
            if net_down {
                wait = wait.min(Duration::from_secs(2));
            }
            // Wait, but notice the app hanging up (or an empty nudge to retry right away).
            let delay = if !rx.live() {
                wait
            } else if busy {
                wait.min(Duration::from_secs(4))
            } else {
                Duration::from_millis(300)
            };
            let until = Instant::now() + delay;
            let mut nudged = false;
            while Instant::now() < until {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(RecvItem::Nudge) => {
                        nudged = true;
                        break;
                    }
                    Ok(RecvItem::Msg(_) | RecvItem::Audio(_)) => rx.dec_queued(1), // nothing to send to while offline
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            wait = if nudged {
                Duration::from_secs(1)
            } else if net_down {
                Duration::from_secs(2)
            } else {
                (wait * 2).min(Duration::from_secs(30))
            };
        }
    });
    Outbox { inner: OutboxInner::Queue(queue) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn urls() {
        assert_eq!(split("https://a.example.com").unwrap(), (true, "a.example.com".into(), 443, "".into()));
        assert_eq!(split("http://192.168.1.4:8787/").unwrap(), (false, "192.168.1.4".into(), 8787, "".into()));
        assert_eq!(split("ws://h:1/base/").unwrap(), (false, "h".into(), 1, "/base".into()));
    }
    /// The first two request paths a phone sends to a relay that answers the first with `status`.
    fn paths_after(status: &str) -> (Vec<String>, Vec<Net>) {
        let relay = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", relay.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let _out = spawn(url, [7u8; 16], "phone", tx);
        let mut paths = Vec::new();
        for _ in 0..2 {
            let (mut c, _) = relay.accept().unwrap();
            let mut head = Vec::new();
            let mut b = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                assert_eq!(c.read(&mut b).unwrap(), 1);
                head.push(b[0]);
            }
            let head = String::from_utf8(head).unwrap();
            paths.push(head.split(' ').nth(1).unwrap().split('/').nth(2).unwrap().to_string());
            c.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).unwrap();
        }
        (paths, rx.try_iter().collect())
    }
    #[test]
    fn ending_during_a_busy_mobile_retry_requires_an_ordinary_hello() {
        let rx = OutboxRx { queue: Queue::new() };
        let (events, received) = std::sync::mpsc::channel();
        rx.queue.voice(true, false);
        let paths = handoff::Paths { wifi: Some(1), cellular: true };
        let mobile = paths.retry_mobile(true, true, io::ErrorKind::ResourceBusy);
        assert!(rx.begin_attempt(mobile, &events));
        assert!(received.try_recv().is_err());
        rx.queue.voice(false, true);
        assert!(!rx.begin_attempt(mobile, &events));
        assert!(!rx.queue.mobile.load(Ordering::Acquire));
        assert!(matches!(received.try_recv(), Ok(Net::Interrupted { route_changed: true })));
        assert!(!rx.begin_attempt(false, &events));
        assert!(received.try_recv().is_err());
    }

    #[test]
    fn voice_handoff_keeps_a_working_route_when_the_relay_is_busy() {
        let paths = handoff::Paths { wifi: Some(1), cellular: true };
        for code in [429, 503] {
            let failure = relay_error(code, format!("relay answered {code}"));
            assert!(!paths.retry_mobile(true, false, failure.kind()));
            assert!(paths.retry_mobile(true, true, failure.kind()));
        }
        let mut restart = 1012u16.to_be_bytes().to_vec();
        restart.extend_from_slice(b"restarting");
        assert_eq!(close_error(&restart).kind(), io::ErrorKind::ResourceBusy);
        assert_eq!(close_error(&1013u16.to_be_bytes()).kind(), io::ErrorKind::ResourceBusy);
        assert!(paths.retry_mobile(true, false, close_error(&1000u16.to_be_bytes()).kind()));
        assert!(paths.retry_mobile(true, false, close_error(&[]).kind()));
    }

    #[test]
    fn a_busy_relay_is_asked_for_a_websocket_again() {
        for status in ["429 Too Many Requests", "503 Service Unavailable"] {
            let (paths, events) = paths_after(status);
            assert_eq!(paths, ["pipe", "pipe"], "{status}");
            assert!(matches!(&events[0], Net::Lost(why) if why.contains(status)));
        }
    }

    fn upgraded_socket() -> (Outbox, std::sync::mpsc::Receiver<Net>, TcpStream) {
        let relay = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let out = spawn(format!("http://{}", relay.local_addr().unwrap()), [7u8; 16], "phone", tx);
        let (mut c, _) = relay.accept().unwrap();
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            assert_eq!(c.read(&mut b).unwrap(), 1);
            head.push(b[0]);
        }
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        c.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n").unwrap();
        (out, rx, c)
    }

    #[test]
    fn voice_handoff_waits_for_room_registration_before_probing() {
        let (out, _rx, mut c) = upgraded_socket();
        out.voice(true, true);
        // Two control round trips force a pass through the heartbeat loop.
        // The relay may have upgraded this socket without admitting it yet.
        let mut header = [0; 6]; // opcode, masked length and four-byte mask
        for _ in 0..2 {
            c.write_all(b"\x89\x00").unwrap();
            c.read_exact(&mut header).unwrap();
            assert_eq!(&header[..2], &[0x8a, 0x80], "only the requested pong");
        }
        c.write_all(b"\x81\x0d{\"peer\":\"up\"}").unwrap();
        c.read_exact(&mut header).unwrap();
        assert_eq!(&header[..2], &[0x89, 0x85], "voice ping after joining");
    }

    #[test]
    fn a_burst_outlasts_a_relay_that_is_slow_to_read() {
        let (out, rx, mut c) = upgraded_socket();
        // More than the sockets' buffers hold, so a write waits for the relay.
        let (count, size) = (64u8, 256usize << 10);
        for i in 0..count {
            out.send(vec![i; size]).unwrap();
        }
        std::thread::sleep(Duration::from_millis(200));
        let (mut frames, mut buf) = (Frames::default(), vec![0u8; 256 << 10]);
        for i in 0..count {
            let (kind, data) = loop {
                if let Some(frame) = frames.next() {
                    break frame;
                }
                let n = c.read(&mut buf).unwrap();
                assert!(n > 0, "the phone hung up: {:?}", rx.try_iter().find_map(|e| if let Net::Lost(why) = e { Some(why) } else { None }));
                frames.buf.extend_from_slice(&buf[..n]);
            };
            assert!(kind == 2 && data.len() == size && data.iter().all(|&b| b == i), "message {i}");
        }
    }
    #[test]
    fn a_proxy_without_websockets_is_polled() {
        for status in ["403 Forbidden", "501 Not Implemented"] {
            assert_eq!(paths_after(status).0, ["pipe", "send"], "{status}");
        }
    }
    #[test]
    fn frames_parse() {
        let mut f = Frames::default();
        f.buf.extend_from_slice(&[0x82, 3, 1, 2, 3, 0x81, 2]);
        assert_eq!(f.next().unwrap(), (2, vec![1, 2, 3]));
        assert!(f.next().is_none());
        f.buf.extend_from_slice(b"hi");
        assert_eq!(f.next().unwrap(), (1, b"hi".to_vec()));
    }
    #[test]
    fn cancelled_download_does_not_register_an_old_poll_id() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let relay = Relay::new(format!("http://{}", listener.local_addr().unwrap()), false);
        relay.polling_active.store(false, Ordering::Release);
        let error = http(&mut None, &relay, Duration::from_secs(2), "GET", "/stale", &[]).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::ConnectionAborted);
        listener.set_nonblocking(true).unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        // macOS inherits the listener's nonblocking mode. Wait for EOF under the read timeout.
        peer.set_nonblocking(false).unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    }

    #[test]
    fn closed_long_poll_cannot_reopen_an_obsolete_session() {
        for seconds in [10, 15] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let relay = Relay::new(format!("http://{addr}"), false);
            let socket = TcpStream::connect(addr).unwrap();
            let (peer, _) = listener.accept().unwrap();
            peer.shutdown(std::net::Shutdown::Both).unwrap();
            let mut old = Some(KeptConn { stream: Stream::Plain(socket), last_used: Instant::now() });
            assert!(http(&mut old, &relay, Duration::from_secs(seconds), "GET", "/stale", &[]).is_err());
            assert!(old.is_none());
            listener.set_nonblocking(true).unwrap();
            assert_eq!(listener.accept().unwrap_err().kind(), io::ErrorKind::WouldBlock);
        }
    }

    #[test]
    fn voice_handoff_keeps_held_turns_out_of_the_live_audio_queue() {
        let (mut agent, _, mut mac, ..) = crate::tests::connected_agent();
        let queue = Queue::new();
        let rx = OutboxRx { queue: queue.clone() };
        agent.link = Some(Outbox { inner: OutboxInner::Queue(queue) });
        agent.mac_hold_input("power-1:down");
        agent.held_audio.as_mut().unwrap().resize(16_000, 17);
        agent.mac_hold_input("power-1:send");
        // The release mutes capture immediately. Its two packets and trailing
        // silence must be delivered in order between Talk and Mute.
        for kind in [0x10, 0x22, 0x22, 0x23, 0x10] {
            let RecvItem::Msg(m) = rx.try_recv().unwrap() else { panic!("expected reliable turn") };
            assert_eq!(mac.open(&m).unwrap()[0], kind);
            rx.dec_queued(1);
        }

        agent.mac_hold_input("power-2:down");
        agent.held_audio.as_mut().unwrap().resize(16_000, 17);
        agent.on_net(Net::Interrupted { route_changed: true });
        agent.mac_hold_input("power-2:send");
        assert!(agent.held_audio.is_none() && !agent.header_voice_active());
        assert!(agent.recovering_voice.is_none() && !agent.wakelock_held);
        assert_eq!(agent.link.as_ref().unwrap().queued(), 1); // only the initial Talk
    }

    #[test]
    fn pinned_hold_stops_capture_and_only_waits_for_one_bounded_send() {
        for action in ["sent", "stalled", "interrupted", "end"] {
            let (mut agent, _, mut mac, ..) = crate::tests::connected_agent();
            let queue = Queue::new();
            queue.mobile.store(true, Ordering::Release);
            let rx = OutboxRx { queue: queue.clone() };
            agent.link = Some(Outbox { inner: OutboxInner::Queue(queue) });
            agent.mac_hold_input("power:down");
            agent.held_audio.as_mut().unwrap().resize(16_000, 17);
            agent.mac_hold_input("power:send");
            assert!(!agent.listening.load(Ordering::Relaxed) && agent.muted && rx.live());
            let until = agent.held_send_until.unwrap();
            match action {
                "sent" => {
                    for kind in [0x10, 0x22, 0x22, 0x23, 0x10] {
                        let RecvItem::Msg(m) = rx.try_recv().unwrap() else { panic!("missing turn") };
                        assert_eq!(mac.open(&m).unwrap()[0], kind);
                        rx.dec_queued(1);
                    }
                    agent.check_pending_mic_timeout(Instant::now());
                }
                "stalled" => agent.check_pending_mic_timeout(until),
                "interrupted" => agent.on_net(Net::Interrupted { route_changed: true }),
                _ => agent.end_voice_session(true),
            }
            assert!(agent.muted && !agent.wakelock_held && !rx.live());
            assert!(agent.held_send_until.is_none() && agent.recovering_voice.is_none());
        }
    }

    #[test]
    fn pinned_end_is_one_control_that_also_interrupts_mac_playback() {
        let (mut agent, _, mut mac, ..) = crate::tests::connected_agent();
        let queue = Queue::new();
        queue.mobile.store(true, Ordering::Release);
        let rx = OutboxRx { queue: queue.clone() };
        agent.link = Some(Outbox { inner: OutboxInner::Queue(queue) });
        agent.handle_agent_cmd("talk");
        agent.say_hello();
        agent.ensure_python();
        let mut saw_hello = false;
        while let Ok(RecvItem::Msg(m)) = rx.try_recv() {
            let plain = mac.open(&m).unwrap();
            let msg: serde_json::Value = serde_json::from_slice(&plain[1..]).unwrap();
            assert_ne!(msg["t"], "ensure_python");
            if msg["t"] == "hello" {
                saw_hello = true;
                assert_eq!(msg["voice_mobile"], true);
                assert_eq!(msg["twin"], false);
            }
            rx.dec_queued(1);
        }
        assert!(saw_hello);
        agent.handle_agent_cmd("end");
        let RecvItem::Msg(m) = rx.try_recv().unwrap() else { panic!("missing End") };
        let plain = mac.open(&m).unwrap();
        let msg: serde_json::Value = serde_json::from_slice(&plain[1..]).unwrap();
        assert_eq!(msg, serde_json::json!({"t":"mic","listening":false,"end":true,"interrupt":true}));
        rx.dec_queued(1);
        assert_eq!(agent.link.as_ref().unwrap().queued(), 0);
    }

    #[test]
    fn pinned_end_precedes_return_to_default_and_drops_audio() {
        for polling in [false, true] {
            let queue = Queue::new();
            queue.mobile.store(true, Ordering::Release);
            let out = Outbox { inner: OutboxInner::Queue(queue.clone()) };
            let rx = OutboxRx { queue };
            let relay = Relay::new("wss://relay.example".into(), true);
            out.voice(true, false);
            out.send_audio(vec![1]);
            out.send_low(vec![2]).unwrap();
            out.finish_voice(b"end".to_vec());
            out.voice(false, true);
            assert!(!relay.leave(&rx));
            let frame = if polling { rx.recv_timeout(Duration::ZERO).unwrap() } else { rx.try_recv().unwrap() };
            assert!(matches!(frame, RecvItem::Msg(m) if m == b"end"));
            rx.dec_queued(1);
            assert!(relay.leave(&rx));
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            assert_eq!(out.queued(), 1, "only background traffic remains");
        }
    }

    #[test]
    fn voice_handoff_full_tls_send_ring_times_out_without_replaying() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::WouldBlock.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut blocked = Some(Instant::now() - handoff::STALL);
        for _ in 0..2 {
            let error = voice_write(&mut Full, b"old", &mut blocked).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        }
        let mut writer = Vec::new();
        assert_eq!(voice_write(&mut writer, b"fresh", &mut blocked).unwrap(), 5);
        assert_eq!(writer, b"fresh");
        assert!(blocked.is_none());
    }

    #[test]
    fn one_second_http_upload_keeps_the_next_batch_of_speech() {
        let q = Queue::new();
        let out = Outbox { inner: OutboxInner::Queue(q.clone()) };
        let rx = OutboxRx { queue: q.clone() };
        q.state.lock().unwrap().audio_lifetime = POLL_AUDIO;
        out.voice(true, false);
        for i in 0..25 {
            out.send_audio(vec![i]);
        }
        q.state.lock().unwrap().audio[0].0 -= Duration::from_secs(1);
        for i in 0..25 {
            assert!(matches!(rx.try_recv(), Ok(RecvItem::Audio(m)) if m == [i]));
            rx.dec_queued(1);
        }
        out.send_audio(vec![26]);
        q.state.lock().unwrap().audio[0].0 -= Duration::from_secs(2);
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        assert_eq!(out.queued(), 0);
    }

    #[test]
    fn voice_handoff_audio_expires_and_never_survives_a_mute_or_route_change() {
        let q = Queue::new();
        let out = Outbox { inner: OutboxInner::Queue(Arc::clone(&q)) };
        let rx = OutboxRx { queue: Arc::clone(&q) };
        out.voice(true, false);
        for i in 0..100 {
            out.send_audio(vec![i]);
        }
        assert_eq!(out.queued(), 12);
        assert!(matches!(rx.try_recv(), Ok(RecvItem::Audio(m)) if m == [88]));
        rx.dec_queued(1);
        q.clear_audio();
        out.send_audio(vec![1]);
        q.state.lock().unwrap().audio[0].0 -= Duration::from_secs(1);
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        out.send_audio(vec![2]);
        out.voice(true, true);
        out.send_audio(vec![99]);
        assert_eq!(out.queued(), 0);
        q.mobile.store(true, Ordering::Release);
        assert!(out.mobile());
        out.voice(true, false);
        out.send_audio(vec![3]);
        out.send(b"control".to_vec()).unwrap();
        q.clear_audio();
        assert!(matches!(rx.try_recv(), Ok(RecvItem::Msg(m)) if m == b"control"));
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        out.send_audio(vec![4]);
        assert!(matches!(rx.try_recv(), Ok(RecvItem::Audio(m)) if m == [4]));
        out.voice(false, true);
        out.send_audio(vec![5]);
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn outbox_tracks_queued_depth_and_ignores_nudges() {
        let (tx, rx) = std::sync::mpsc::channel();
        let out = Outbox::from_sender(tx);
        assert_eq!(out.queued(), 0);
        out.send(Vec::new()).unwrap();
        assert_eq!(out.queued(), 0);
        out.send(b"one".to_vec()).unwrap();
        out.send_low(b"two".to_vec()).unwrap();
        assert_eq!(out.queued(), 2);
        drop(rx);
        assert!(out.send(b"dropped".to_vec()).is_err());
        assert_eq!(out.queued(), 2);
    }

    #[test]
    fn prioritized_outbox_delivers_interactive_ahead_of_low_priority() {
        let q = Queue::new();
        let out = Outbox { inner: OutboxInner::Queue(Arc::clone(&q)) };
        let rx = OutboxRx { queue: q };
        out.send_low(b"shield-1".to_vec()).unwrap();
        out.send_low(b"shield-2".to_vec()).unwrap();
        out.send(b"glass-req".to_vec()).unwrap();
        out.send(Vec::new()).unwrap(); // nudge does not increment queued
        assert_eq!(out.queued(), 3);

        // Interactive high-priority message jumps ahead of already-queued low-priority packets.
        assert!(matches!(rx.try_recv(), Ok(RecvItem::Msg(m)) if m == b"glass-req"));
        assert!(matches!(rx.try_recv(), Ok(RecvItem::Msg(m)) if m == b"shield-1"));
        assert!(matches!(rx.try_recv(), Ok(RecvItem::Msg(m)) if m == b"shield-2"));
        assert!(matches!(rx.try_recv(), Ok(RecvItem::Nudge)));
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));

        rx.dec_queued(3);
        assert_eq!(out.queued(), 0);

        // Dropping Outbox disconnects OutboxRx cleanly.
        drop(out);
        assert!(matches!(rx.recv_timeout(Duration::from_millis(5)), Err(RecvTimeoutError::Disconnected)));
    }
}

#[cfg(test)]
mod live {
    /// VIOLET_RELAY_TEST=https://… cargo test -p agent live -- --ignored --nocapture
    #[test]
    #[ignore]
    fn poll_holds_up() {
        let Ok(url) = std::env::var("VIOLET_RELAY_TEST") else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        let out = super::spawn(url, [7u8; 16], "phone", tx);
        let start = std::time::Instant::now();
        let mut lost = 0;
        while start.elapsed() < std::time::Duration::from_secs(150) {
            let _ = out.send(vec![0x55; 700]);
            while let Ok(e) = rx.try_recv() {
                match e {
                    super::Net::Lost(why) => {
                        lost += 1;
                        println!("{:?} lost: {why}", start.elapsed());
                    }
                    super::Net::Connected => println!("{:?} connected", start.elapsed()),
                    _ => {}
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        assert_eq!(lost, 0);
    }
}
