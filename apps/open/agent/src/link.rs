//! The connection to the relay: a WebSocket client (ws:// or wss:// with
//! rustls) on its own thread that reconnects by itself, with waits growing
//! from 1 to 30 seconds, until the app drops its sender.
//!
//! A pair with a room key meets in a signed room (docs/agent-protocol.md#signed-rooms):
//! the link answers the relay's challenge before it counts as connected, and
//! while alone it moves between the places `place` names. A relay without
//! signed rooms (404) gets the fixed room until the link next loses it.
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, SendError, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

struct QueueState {
    high: VecDeque<Vec<u8>>,
    low: VecDeque<Vec<u8>>,
    nudged: bool,
    tx_closed: bool,
    rx_closed: bool,
}

struct Queue {
    state: Mutex<QueueState>,
    cv: Condvar,
    queued: AtomicUsize,
}

impl Queue {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(QueueState {
                high: VecDeque::new(),
                low: VecDeque::new(),
                nudged: false,
                tx_closed: false,
                rx_closed: false,
            }),
            cv: Condvar::new(),
            queued: AtomicUsize::new(0),
        })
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
    Nudge,
}

struct OutboxRx {
    queue: Arc<Queue>,
}

impl OutboxRx {
    fn pop_locked(s: &mut QueueState) -> Option<RecvItem> {
        if let Some(m) = s.high.pop_front() {
            Some(RecvItem::Msg(m))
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
        if let Some(item) = Self::pop_locked(&mut s) {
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
            if let Some(item) = Self::pop_locked(&mut s) {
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

// ---- Signed rooms (RelayRooms in companion/mac/VioletAgent/Secure.swift, which must agree)

pub const DAY: u64 = 86_400;
/// Near midnight (UTC) both days are tried, for clocks that differ by up to this.
const SKEW: u64 = 120;
/// Alone in one of several places to try, the link moves on after this (plus up to 10 s at random).
const DWELL: Duration = Duration::from_secs(15);
/// A signed room's challenge is answered, and the relay's word that we are in comes, within this.
const AUTH_WAIT: Duration = Duration::from_secs(10);

/// Where the link may meet its peer.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A fixed room (pairing, or a pair without a room key): anyone who knows its name may join it.
    Fixed([u8; 16]),
    /// A signed room, with the seed that signs the challenge to join it.
    Signed { seed: [u8; 32], room: [u8; 16] },
}
impl Place {
    fn room(&self) -> &[u8; 16] {
        match self {
            Place::Fixed(r) | Place::Signed { room: r, .. } => r,
        }
    }
    fn signed(&self) -> bool {
        matches!(self, Place::Signed { .. })
    }
    fn version(&self) -> &'static str {
        if self.signed() { "v2" } else { "v1" }
    }
}

/// The pair's room key, once both hold it, and whether they have met in a signed room.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoomKey {
    pub key: Option<[u8; 32]>,
    pub verified: bool,
}

/// The places to try now, in turn: today's signed room, the neighbouring day's near midnight,
/// and the fixed room until the pair has met in a signed one (it would show the pair's lasting
/// name to the relay whenever the other is away). A relay without signed rooms, or a pair
/// without a key, gets the fixed room alone.
pub fn candidates(legacy: &[u8; 16], k: RoomKey, now: u64, signed_ok: bool) -> Vec<Place> {
    let Some(key) = k.key.filter(|_| signed_ok) else { return vec![Place::Fixed(*legacy)] };
    let (epoch, off) = (now / DAY, now % DAY);
    let mut days = vec![epoch];
    if off < SKEW && epoch > 0 {
        days.push(epoch - 1);
    }
    if off >= DAY - SKEW {
        days.push(epoch + 1);
    }
    let mut out: Vec<Place> = days
        .into_iter()
        .map(|e| {
            let seed = crate::secure::relay_seed(&key, e);
            Place::Signed { seed, room: crate::secure::signed_room(&seed) }
        })
        .collect();
    if !k.verified {
        out.push(Place::Fixed(*legacy));
    }
    out
}

/// The place for attempt `turn`, and how long to wait there alone before the next (None: stay).
pub fn place(legacy: &[u8; 16], k: RoomKey, now: u64, turn: usize, jitter: Duration, signed_ok: bool) -> (Place, Option<Duration>) {
    let c = candidates(legacy, k, now, signed_ok);
    let p = c[turn % c.len()].clone();
    if c.len() > 1 {
        return (p, Some(DWELL + jitter));
    }
    // Alone in today's room: until the neighbouring day is worth a try.
    let stay = p.signed().then(|| Duration::from_secs(DAY - SKEW - now % DAY));
    (p, stay)
}

/// What the link and the app share about where the pair meets.
#[derive(Clone)]
pub struct Rooms {
    legacy: [u8; 16],
    key: Arc<Mutex<RoomKey>>,
    /// The present connection is in a signed room (and signed in).
    signed_now: Arc<AtomicBool>,
}
impl Rooms {
    pub fn fixed(room: [u8; 16]) -> Rooms {
        Rooms::new(room, RoomKey::default())
    }
    pub fn new(legacy: [u8; 16], key: RoomKey) -> Rooms {
        Rooms { legacy, key: Arc::new(Mutex::new(key)), signed_now: Arc::new(AtomicBool::new(false)) }
    }
    /// Used from the next connection on.
    pub fn set(&self, key: RoomKey) {
        *self.key.lock().unwrap() = key;
    }
    pub fn key(&self) -> RoomKey {
        *self.key.lock().unwrap()
    }
    pub fn in_signed_room(&self) -> bool {
        self.signed_now.load(Ordering::Relaxed)
    }
    #[cfg(test)]
    pub fn set_in_signed_room(&self, yes: bool) {
        self.signed_now.store(yes, Ordering::Relaxed);
    }
    fn candidates(&self, signed_ok: bool) -> Vec<Place> {
        candidates(&self.legacy, self.key(), unix_now(), signed_ok)
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Which place, and which attempt: what one connection is for.
struct Attempt<'a> {
    place: Place,
    turn: usize,
    signed_ok: bool,
    rooms: &'a Rooms,
}
impl Attempt<'_> {
    /// When a connection left alone here moves on (None: it stays).
    fn alone_until(&self) -> Option<Instant> {
        let jitter = Duration::from_millis(u64::from(u16::from_le_bytes(crate::secure::random::<2>())) % 10_000);
        let (_, dwell) = place(&self.rooms.legacy, self.rooms.key(), unix_now(), self.turn, jitter, self.signed_ok);
        dwell.map(|d| Instant::now() + d)
    }
    /// Whether the place is still one to be in (the day changes, the key arrives).
    fn still_here(&self) -> bool {
        self.rooms.candidates(self.signed_ok).contains(&self.place)
    }
}

/// Leaving for the next place, not a lost relay: no backoff and no word to the app.
const MOVING: &str = "moving on";
/// The relay answered 404 to a signed room: it is from before them.
const NO_SIGNED: &str = "the relay has no signed rooms";

fn moving() -> io::Error {
    io::Error::other(MOVING)
}

/// The nonce in a relay's `{"challenge":HEX}`.
fn challenge(text: &[u8]) -> Option<[u8; 32]> {
    let t = std::str::from_utf8(text).ok()?;
    let at = t.find("\"challenge\"")? + 11;
    let hex = t[at..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    crate::secure::unhex(hex.get(..64)?)?.try_into().ok()
}

pub enum Net {
    /// Connected to the relay (not yet to the peer).
    Connected,
    PeerUp,
    PeerDown,
    Message(Vec<u8>),
    /// Lost the relay; the text says why.
    Lost(String),
}

/// The socket under TLS, written with plain write(): rustls writes records
/// with writev, which Open Runtimes before November 2026 answered with EAGAIN
/// on a blocking socket whose send ring was full.
struct Sock(TcpStream);
impl Read for Sock {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.0.read(b)
    }
}
impl Write for Sock {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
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

/// A TCP (and, for https, TLS) connection to the relay.
fn open_stream(url: &str, timeout: Duration) -> io::Result<Stream> {
    let (secure, host, port, _) = split(url).ok_or_else(bad)?;
    let sock = TcpStream::connect((host.as_str(), port))?;
    let _ = sock.set_nodelay(true);
    sock.set_read_timeout(Some(timeout))?;
    let _ = sock.set_write_timeout(Some(timeout));
    Ok(if secure {
        let name = rustls::pki_types::ServerName::try_from(host.clone()).map_err(|_| bad())?;
        let conn = rustls::ClientConnection::new(tls(), name).map_err(io::Error::other)?;
        Stream::Tls(Box::new(rustls::StreamOwned::new(conn, Sock(sock))))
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

fn connect(url: &str, path: &str) -> io::Result<Stream> {
    let (_, host, _, base) = split(url).ok_or_else(bad)?;
    let mut s = open_stream(url, Duration::from_secs(15))?;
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
        return Err(io::Error::other(format!("{why}: {line}")));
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

/// One connection, until it fails, moves on (`MOVING`) or the app hangs up (Ok).
fn session(url: &str, at: &Attempt, role: &str, events: &Sender<Net>, outgoing: &OutboxRx) -> io::Result<()> {
    let path = format!("/{}/pipe/{}?role={role}", at.place.version(), crate::secure::hex(at.place.room()));
    let mut s = match connect(url, &path) {
        Err(e) if at.place.signed() && e.to_string().starts_with(REFUSED) && e.to_string().contains(" 404") => {
            return Err(io::Error::other(NO_SIGNED));
        }
        r => r?,
    };
    // Reads give up at once to look at the outbox; a write waits for a slow relay. (VioletOS
    // ignores write timeouts and always waits; other hosts would drop the link at 10 ms.)
    set_timeouts(&s, Duration::from_millis(10), QUIET);
    // A signed room counts once the relay has checked our answer to its challenge.
    let mut joined = !at.place.signed();
    let sign_in_by = Instant::now() + AUTH_WAIT;
    at.rooms.signed_now.store(false, Ordering::Relaxed);
    let mut alone = None;
    if joined {
        if events.send(Net::Connected).is_err() {
            return Ok(());
        }
        alone = at.alone_until();
    }
    let mut peer_here = false;
    let mut frames = Frames::default();
    let mut buf = vec![0u8; 32 << 10];
    let (mut pinged, mut heard) = (Instant::now(), Instant::now());
    loop {
        match s.read(&mut buf) {
            Ok(0) => return Err(io::Error::other("relay closed the connection")),
            Ok(n) => {
                heard = Instant::now();
                frames.buf.extend_from_slice(&buf[..n]);
                while let Some((op, data)) = frames.next() {
                    if !joined {
                        match (op, &at.place) {
                            (1, Place::Signed { seed, room }) => {
                                if let Some(nonce) = challenge(&data) {
                                    let answer = format!("{{{}}}", crate::secure::join_answer(seed, &nonce, room, role));
                                    s.write_all(&frame(1, answer.as_bytes()))?;
                                    s.flush()?;
                                } else if data.windows(6).any(|w| w == b"\"auth\"") {
                                    joined = true;
                                    at.rooms.signed_now.store(true, Ordering::Relaxed);
                                    if events.send(Net::Connected).is_err() {
                                        return Ok(());
                                    }
                                    alone = at.alone_until();
                                }
                            }
                            (8, _) => return Err(io::Error::other("the relay refused to sign us in")),
                            (9, _) => s.write_all(&frame(10, &data))?,
                            _ => {}
                        }
                        continue;
                    }
                    let e = match op {
                        1 if data.windows(4).any(|w| w == b"\"up\"") => {
                            peer_here = true;
                            alone = None;
                            Net::PeerUp
                        }
                        1 if data.windows(6).any(|w| w == b"\"down\"") => {
                            peer_here = false;
                            if events.send(Net::PeerDown).is_err() {
                                return Ok(());
                            }
                            // A day gone by, or the key learned meanwhile: the peer comes back elsewhere.
                            if !at.still_here() {
                                let _ = s.write_all(&frame(8, &[]));
                                return Err(moving());
                            }
                            alone = at.alone_until();
                            continue;
                        }
                        2 => Net::Message(data),
                        8 => return Err(io::Error::other("relay closed the connection")),
                        9 => {
                            s.write_all(&frame(10, &data))?;
                            continue;
                        }
                        _ => continue,
                    };
                    if events.send(e).is_err() {
                        return Ok(());
                    }
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e),
        }
        if !joined {
            // Nothing else goes up before the answer: the relay takes the first message for it.
            if Instant::now() > sign_in_by {
                return Err(io::Error::other("the relay did not sign us in"));
            }
            continue;
        }
        if !peer_here && alone.is_some_and(|t| Instant::now() >= t) {
            let _ = s.write_all(&frame(8, &[]));
            let _ = s.flush();
            return Err(moving());
        }
        let mut wrote = false;
        let mut drained = 0usize;
        loop {
            match outgoing.try_recv() {
                Ok(RecvItem::Nudge) => continue,
                Ok(RecvItem::Msg(m)) => {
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
                    let _ = s.write_all(&frame(8, &[]));
                    return Ok(());
                }
            }
        }
        if pinged.elapsed() > Duration::from_secs(20) {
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
        Stream::Tls(t) => &t.get_ref().0,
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
fn http(conn: &mut Option<KeptConn>, url: &str, timeout: Duration, method: &str, path: &str, body: &[u8]) -> io::Result<(u16, Vec<u8>)> {
    let started = Instant::now();
    if conn.as_ref().is_some_and(|c| c.last_used.elapsed() >= IDLE_KEEPALIVE) {
        *conn = None;
    }
    let fresh = conn.is_none();
    http_once(conn, url, timeout, method, path, body)
        .map_err(|e| io::Error::new(e.kind(), format!("{method} after {} ms ({}): {e}", started.elapsed().as_millis(), if fresh { "new" } else { "kept" })))
}

fn http_once(conn: &mut Option<KeptConn>, url: &str, timeout: Duration, method: &str, path: &str, body: &[u8]) -> io::Result<(u16, Vec<u8>)> {
    let (_, host, _, base) = split(url).ok_or_else(bad)?;
    let fresh = conn.is_none();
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
    let head = format!(
        "{method} {base}{path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nUser-Agent: VioletOS-Agent/1\r\n\r\n",
        body.len()
    );
    let sent = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body)).and_then(|_| s.flush());
    if let Err(e) = sent {
        *conn = None;
        // A kept-alive connection the server dropped: try once more on a new one.
        return if fresh { Err(e) } else { http_once(conn, url, timeout, method, path, body) };
    }
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match s.read(&mut b) {
            Ok(1) => head.push(b[0]),
            Ok(_) if head.is_empty() && !fresh => {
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
                return if fresh { Err(e) } else { http_once(conn, url, timeout, method, path, body) };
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
fn poll_session(url: &str, at: &Attempt, role: &str, events: &Sender<Net>, outgoing: &OutboxRx) -> io::Result<()> {
    let id = crate::secure::hex(&crate::secure::random::<8>());
    let (version, room) = (at.place.version(), crate::secure::hex(at.place.room()));
    let send_path = format!("/{version}/send/{room}?role={role}&id={id}");
    let recv_path = format!("/{version}/recv/{room}?role={role}&id={id}");
    let mut up: Option<KeptConn> = None;
    at.rooms.signed_now.store(false, Ordering::Relaxed);
    if let Place::Signed { seed, room: raw } = &at.place {
        // A challenge, signed and brought back with this connection's id.
        let nonce = match http(&mut up, url, Duration::from_secs(15), "GET", "/v2/challenge", &[])? {
            (404, _) => return Err(io::Error::other(NO_SIGNED)),
            (200, body) => std::str::from_utf8(&body).ok().and_then(|t| crate::secure::unhex(t.trim())).and_then(|n| <[u8; 32]>::try_from(n).ok()),
            _ => None,
        }
        .ok_or_else(|| io::Error::other("no challenge from the relay"))?;
        let answer = format!(r#"{{"nonce":"{}",{}}}"#, crate::secure::hex(&nonce), crate::secure::join_answer(seed, &nonce, raw, role));
        match http(&mut up, url, Duration::from_secs(15), "POST", &format!("/v2/join/{room}?role={role}&id={id}"), answer.as_bytes())? {
            (200, _) => at.rooms.signed_now.store(true, Ordering::Relaxed),
            (code, _) => return Err(io::Error::other(format!("the relay refused to sign us in ({code})"))),
        }
    }
    http(&mut up, url, Duration::from_secs(15), "POST", &send_path, &[])?;
    if events.send(Net::Connected).is_err() {
        return Ok(());
    }
    let alive = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let failure = Arc::new(std::sync::Mutex::new(None::<String>));
    // The peer is here; it left (to see whether this place is still the one).
    let (peer_here, left) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let mut alone = at.alone_until();
    {
        let (url, events, alive, failure) = (url.to_string(), events.clone(), alive.clone(), failure.clone());
        let (peer_here, left) = (peer_here.clone(), left.clone());
        std::thread::spawn(move || {
            let mut down: Option<KeptConn> = None;
            let mut misses = 0;
            while alive.load(std::sync::atomic::Ordering::Relaxed) {
                match http(&mut down, &url, Duration::from_secs(15), "GET", &recv_path, &[]) {
                    Ok((200, data)) => {
                        misses = 0;
                        for (op, m) in poll_frames(&data) {
                            let e = match op {
                                1 if m.windows(4).any(|w| w == b"\"up\"") => {
                                    peer_here.store(true, Ordering::Relaxed);
                                    Net::PeerUp
                                }
                                1 if m.windows(6).any(|w| w == b"\"down\"") => {
                                    peer_here.store(false, Ordering::Relaxed);
                                    left.store(true, Ordering::Relaxed);
                                    Net::PeerDown
                                }
                                2 if !m.is_empty() => Net::Message(m),
                                _ => continue,
                            };
                            // Moved on meanwhile: what this place says is no longer news.
                            if !alive.load(Ordering::Relaxed) || events.send(e).is_err() {
                                alive.store(false, std::sync::atomic::Ordering::Relaxed);
                                return;
                            }
                        }
                    }
                    // A proxy's own timeout or hiccup: ask again.
                    Ok((code, _)) if (500..600).contains(&code) && code != 501 => {
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    Ok((code, _)) => {
                        *failure.lock().unwrap() = Some(format!("relay answered {code}"));
                        break;
                    }
                    // A blip: try again a few times before giving up on the relay.
                    Err(e) => {
                        println!("agent: relay: {e}");
                        misses += 1;
                        if misses >= 4 {
                            *failure.lock().unwrap() = Some(e.to_string());
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
            }
            alive.store(false, std::sync::atomic::Ordering::Relaxed);
        });
    }
    let result = loop {
        if !alive.load(std::sync::atomic::Ordering::Relaxed) {
            let why = failure.lock().unwrap().take().unwrap_or_else(|| "relay lost".into());
            break Err(io::Error::other(why));
        }
        if peer_here.load(Ordering::Relaxed) {
            alone = None;
        } else if left.swap(false, Ordering::Relaxed) {
            if !at.still_here() {
                break Err(moving());
            }
            alone = at.alone_until();
        }
        if !peer_here.load(Ordering::Relaxed) && alone.is_some_and(|t| Instant::now() >= t) {
            break Err(moving());
        }
        let first = match outgoing.recv_timeout(Duration::from_millis(200)) {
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
                Ok(RecvItem::Nudge) => continue,
                Err(_) => break,
            }
        }
        // Only a 200 delivered the batch: a Chariot's front end answers 503 now
        // and then, and a batch taken as sent then (an install's answer) is lost.
        let mut tries = 0;
        let sent = loop {
            let e = match http(&mut up, url, Duration::from_secs(6), "POST", &send_path, &batch) {
                Ok((200, _)) => break Ok(()),
                Ok((code, _)) => io::Error::other(format!("relay answered {code}")),
                Err(e) => e,
            };
            if tries >= 5 {
                break Err(e);
            }
            tries += 1;
            up = None;
            println!("agent: relay: {e}; again");
            std::thread::sleep(Duration::from_millis(300 * tries));
        };
        outgoing.dec_queued(batch_msgs);
        if let Err(e) = sent {
            break Err(e);
        }
    };
    alive.store(false, std::sync::atomic::Ordering::Relaxed);
    result
}

/// Keep a connection to `url` for `rooms` as `role` until the returned sender is dropped.
pub fn spawn(url: String, rooms: Rooms, role: &'static str, events: Sender<Net>) -> Outbox {
    let queue = Queue::new();
    let rx = OutboxRx { queue: Arc::clone(&queue) };
    std::thread::spawn(move || {
        let mut wait = Duration::from_secs(1);
        let mut polling = false;
        let (mut turn, mut signed_ok) = (0usize, true);
        loop {
            let started = Instant::now();
            let (place, _) = place(&rooms.legacy, rooms.key(), unix_now(), turn, Duration::ZERO, signed_ok);
            let at = Attempt { place, turn, signed_ok, rooms: &rooms };
            let r = if polling {
                poll_session(&url, &at, role, &events, &rx)
            } else {
                session(&url, &at, role, &events, &rx)
            };
            let net_down = match r {
                Ok(()) => return,
                Err(e) if e.to_string() == MOVING => {
                    turn += 1;
                    continue;
                }
                Err(e) if e.to_string() == NO_SIGNED => {
                    println!("agent: {NO_SIGNED}; using the pair's fixed room");
                    (turn, signed_ok) = (0, false);
                    continue;
                }
                Err(e) if !polling && e.to_string().starts_with(REFUSED) => {
                    println!("agent: the relay refuses WebSockets; polling over HTTP");
                    polling = true;
                    continue;
                }
                Err(e) => {
                    // Try signed rooms again: the relay may have been updated meanwhile.
                    (turn, signed_ok) = (0, true);
                    let down = e.raw_os_error() == Some(101) || e.kind() == io::ErrorKind::NetworkUnreachable;
                    if events.send(Net::Lost(e.to_string())).is_err() {
                        return;
                    }
                    down
                }
            };
            if started.elapsed() > Duration::from_secs(30) {
                wait = Duration::from_secs(1);
            }
            if net_down {
                wait = wait.min(Duration::from_secs(2));
            }
            // Wait, but notice the app hanging up (or an empty nudge to retry right away).
            let until = Instant::now() + wait;
            let mut nudged = false;
            while Instant::now() < until {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(RecvItem::Nudge) => {
                        nudged = true;
                        break;
                    }
                    Ok(RecvItem::Msg(_)) => rx.dec_queued(1), // nothing to send to while offline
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
        let _out = spawn(url, Rooms::fixed([7u8; 16]), "phone", tx);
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
    fn a_busy_relay_is_asked_for_a_websocket_again() {
        for status in ["429 Too Many Requests", "503 Service Unavailable"] {
            let (paths, events) = paths_after(status);
            assert_eq!(paths, ["pipe", "pipe"], "{status}");
            assert!(matches!(&events[0], Net::Lost(why) if why.contains(status)));
        }
    }
    #[test]
    fn a_burst_outlasts_a_relay_that_is_slow_to_read() {
        let relay = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let out = spawn(format!("http://{}", relay.local_addr().unwrap()), Rooms::fixed([7u8; 16]), "phone", tx);
        let (mut c, _) = relay.accept().unwrap();
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            assert_eq!(c.read(&mut b).unwrap(), 1);
            head.push(b[0]);
        }
        c.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n").unwrap();
        // More than the sockets' buffers hold, so a write waits for the relay.
        let (count, size) = (64u8, 256usize << 10);
        for i in 0..count {
            out.send(vec![i; size]).unwrap();
        }
        std::thread::sleep(Duration::from_millis(200));
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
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
        let out = super::spawn(url, super::Rooms::fixed([7u8; 16]), "phone", tx);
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

#[cfg(test)]
mod signed_rooms {
    use super::*;

    const MIDDAY: u64 = 20454 * DAY + 43_200;
    const LEGACY: [u8; 16] = [1; 16];
    const KEY: [u8; 32] = [0x5a; 32];

    fn today(e: u64) -> Place {
        let seed = crate::secure::relay_seed(&KEY, e);
        Place::Signed { seed, room: crate::secure::signed_room(&seed) }
    }

    /// The same schedule as SignedRoomsHost.swift checks on the Mac.
    #[test]
    fn where_a_link_looks_and_when_it_moves_on() {
        let none = RoomKey::default();
        assert_eq!(candidates(&LEGACY, none, MIDDAY, true), [Place::Fixed(LEGACY)]);
        assert_eq!(place(&LEGACY, none, MIDDAY, 3, Duration::ZERO, true).1, None, "no key: stays, as before signed rooms");
        let fresh = RoomKey { key: Some(KEY), verified: false };
        assert_eq!(candidates(&LEGACY, fresh, MIDDAY, true), [today(20454), Place::Fixed(LEGACY)]);
        assert_eq!(place(&LEGACY, fresh, MIDDAY, 1, Duration::ZERO, true).0, Place::Fixed(LEGACY));
        assert_eq!(place(&LEGACY, fresh, MIDDAY, 0, Duration::from_secs(4), true).1, Some(Duration::from_secs(19)));
        let met = RoomKey { key: Some(KEY), verified: true };
        assert_eq!(candidates(&LEGACY, met, MIDDAY, true), [today(20454)]);
        assert_eq!(place(&LEGACY, met, MIDDAY, 5, Duration::ZERO, true).1, Some(Duration::from_secs(43_200 - 120)));
        assert_eq!(candidates(&LEGACY, met, 20455 * DAY - 60, true), [today(20454), today(20455)]);
        assert_eq!(candidates(&LEGACY, met, 20455 * DAY + 60, true), [today(20455), today(20454)]);
        assert_eq!(candidates(&LEGACY, met, MIDDAY, false), [Place::Fixed(LEGACY)], "a relay from before signed rooms");
    }

    #[test]
    fn challenges_parse() {
        let n = format!(r#"{{"challenge": "{}"}}"#, "ab".repeat(32));
        assert_eq!(challenge(n.as_bytes()), Some([0xab; 32]));
        assert_eq!(challenge(br#"{"challenge":"ab"}"#), None);
        assert_eq!(challenge(br#"{"peer":"up"}"#), None);
    }

    /// tools/chariot-relay/relay.py on a port of its choosing.
    struct PyRelay(std::process::Child, u16);
    impl PyRelay {
        fn start(args: &[&str]) -> Option<PyRelay> {
            use std::io::BufRead;
            let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tools/chariot-relay/relay.py");
            let mut child = std::process::Command::new("python3")
                .args([script, "--host", "127.0.0.1", "--port", "0"])
                .args(args)
                .stdout(std::process::Stdio::piped())
                .spawn()
                .ok()?;
            let mut lines = std::io::BufReader::new(child.stdout.take()?).lines();
            let port = lines.find_map(|l| l.ok()?.split("relay on 127.0.0.1:").nth(1)?.trim().parse().ok())?;
            std::thread::spawn(move || lines.for_each(drop));
            Some(PyRelay(child, port))
        }
    }
    impl Drop for PyRelay {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn until(rx: &std::sync::mpsc::Receiver<Net>, what: &str, want: impl Fn(&Net) -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        while Instant::now() < end {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(e) if want(&e) => return,
                Ok(Net::Lost(why)) => println!("lost: {why}"),
                _ => {}
            }
        }
        panic!("no {what} within 15 s");
    }

    /// The real link against relay.py, by WebSocket and by polling: both ends sign in and meet.
    #[test]
    fn a_pair_meets_in_a_signed_room() {
        for args in [&[][..], &["--poll-only"]] {
            let Some(relay) = PyRelay::start(args) else {
                println!("SKIPPED: no python3");
                return;
            };
            let url = format!("http://127.0.0.1:{}", relay.1);
            let rooms = Rooms::new(LEGACY, RoomKey { key: Some(crate::secure::random()), verified: true });
            let (ptx, prx) = std::sync::mpsc::channel();
            let (mtx, mrx) = std::sync::mpsc::channel();
            let phone = spawn(url.clone(), rooms.clone(), "phone", ptx);
            let mac_rooms = Rooms::new(LEGACY, rooms.key());
            let _mac = spawn(url, mac_rooms.clone(), "mac", mtx);
            until(&prx, "peer up (phone)", |e| matches!(e, Net::PeerUp));
            until(&mrx, "peer up (Mac)", |e| matches!(e, Net::PeerUp));
            assert!(rooms.in_signed_room() && mac_rooms.in_signed_room(), "{args:?}");
            phone.send(b"sealed".to_vec()).unwrap();
            until(&mrx, "the message", |e| matches!(e, Net::Message(m) if m == b"sealed"));
        }
    }

    /// A relay from before signed rooms answers 404: the link goes to the fixed room.
    #[test]
    fn an_old_relay_gets_the_fixed_room() {
        let relay = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", relay.local_addr().unwrap());
        let (tx, _rx) = std::sync::mpsc::channel();
        let _out = spawn(url, Rooms::new(LEGACY, RoomKey { key: Some(KEY), verified: true }), "phone", tx);
        let mut paths = Vec::new();
        for _ in 0..2 {
            let (mut c, _) = relay.accept().unwrap();
            let mut head = Vec::new();
            let mut b = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                assert_eq!(c.read(&mut b).unwrap(), 1);
                head.push(b[0]);
            }
            paths.push(String::from_utf8(head).unwrap().split(' ').nth(1).unwrap().to_string());
            c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        }
        assert!(paths[0].starts_with("/v2/pipe/"), "{paths:?}");
        assert_eq!(paths[1], format!("/v1/pipe/{}?role=phone", crate::secure::hex(&LEGACY)));
    }
}
