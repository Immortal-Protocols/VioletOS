//! The Violet Agent relay (docs/agent-protocol.md): pairs a phone and a Mac in
//! a room and forwards their messages. It never sees keys or plaintext; the two
//! ends encrypt end to end.
//!
//! An instance holds only its own sockets. The rooms are in Redis (rooms.rs),
//! so the two ends of a room may be on different instances and any instance
//! may go at any time: its clients connect again, to another one.
//!
//!     REDIS_URL=redis://127.0.0.1:6379 PORT=8787 chariot-relay
//!
//! Without Redis, for one Mac or a test, use relay.py: the same protocol with
//! its rooms in memory.
//!
//! Rooms under /v1 are fixed names anyone who knows one may join (pairing, and
//! clients from before signed rooms). Rooms under /v2 are signed (signed.rs).
mod rooms;
mod signed;

use axum::body::{to_bytes, Body};
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::ws::{close_code, CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State as Shared};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::serve::ListenerExt;
use axum::Router;
use futures_util::stream::{Peekable, SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use rooms::{Event, Forwarded, Rooms, Seat, State, Who};
use std::collections::HashMap;
use std::future::IntoFuture;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{timeout, Instant};
use tokio_util::sync::CancellationToken;

/// How long a new WebSocket waits for Redis to come back.
const AWAIT_REDIS: Duration = Duration::from_secs(10);
const MAX_MESSAGE: usize = 1 << 20;
/// A recv is held this long: some proxies end a request after about 12 s.
const WAIT: Duration = Duration::from_secs(8);
/// A WebSocket silent for this long, or a write stuck for it, is dead. Clients ping every 20 s.
const IDLE: Duration = Duration::from_secs(60);
const REFRESH: Duration = Duration::from_secs(10);
/// A sender stops being read while its peer has more than this to take, so a slow
/// phone slows the Mac down instead of filling Redis.
const HIGH: i64 = 1 << 20;
/// Uploads cannot be left unread, only refused (503: the client sends the same again).
const INBOX: i64 = 16 << 20;
const MAX_UPLOAD: usize = 2 << 20;
/// How long an upload may take to arrive.
const UPLOAD: Duration = Duration::from_secs(30);
const UPLOAD_WAIT: Duration = Duration::from_secs(3);
/// Delivered bytes are taken off the backlog in steps of this.
const STEP: usize = 64 << 10;
/// A signed room's challenge must be answered within this.
const AUTH: Duration = Duration::from_secs(10);

pub fn log(line: &str) {
    println!("{line}");
}

struct App {
    rooms: Arc<Rooms>,
    stopping: CancellationToken,
    sockets: AtomicUsize,
}
type Relay = Shared<Arc<App>>;

fn hex(s: &str, lengths: std::ops::RangeInclusive<usize>) -> bool {
    lengths.contains(&s.len()) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The room and the role in it. The connection's name comes later.
fn place(room: &str, query: &HashMap<String, String>) -> Option<Who> {
    let role = match query.get("role")?.as_str() {
        "phone" => "phone",
        "mac" => "mac",
        _ => return None,
    };
    hex(room, 32..=32).then(|| Who { room: room.into(), role, conn: String::new() })
}

/// The same place in a signed room: its name in Redis starts with "2", apart from the fixed room of that name.
fn signed(mut who: Who) -> Who {
    who.room.insert(0, '2');
    who
}

/// A polling client: its id names the connection.
fn poller(room: &str, query: &HashMap<String, String>) -> Option<Who> {
    let mut who = place(room, query)?;
    let id = query.get("id").filter(|id| hex(id, 8..=32))?;
    who.conn = format!("p{}{id}", &who.role[..1]);
    Some(who)
}

fn note(who: &Who, what: &str) {
    log(&format!("{} {} {what}", &who.room[..8], who.role));
}

async fn health(Shared(app): Relay) -> Response {
    let (ok, stats) = (app.rooms.ready(), &app.rooms.stats);
    let body = format!(
        r#"{{"ok": {ok}, "instance": "{}", "sockets": {}, "connections": {}, "legacy": {}, "signed": {}, "refused": {}, "forwarded": {}, "bytes": {}}}"#,
        app.rooms.instance,
        app.sockets.load(Relaxed),
        stats.connections.load(Relaxed),
        stats.legacy.load(Relaxed),
        stats.signed.load(Relaxed),
        stats.refused.load(Relaxed),
        stats.forwarded.load(Relaxed),
        stats.bytes.load(Relaxed),
    );
    let status = if ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

// ---- WebSockets

async fn pipe(
    Shared(app): Relay,
    Path(room): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    let Some(who) = place(&room, &query) else { return StatusCode::NOT_FOUND.into_response() };
    upgraded(app, who, false, upgrade)
}

/// A WebSocket for a signed room: it answers a challenge before it takes its place.
async fn signed_pipe(
    Shared(app): Relay,
    Path(room): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    let Some(who) = place(&room, &query).map(signed) else { return StatusCode::NOT_FOUND.into_response() };
    upgraded(app, who, true, upgrade)
}

fn upgraded(app: Arc<App>, who: Who, challenge: bool, upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>) -> Response {
    match upgrade {
        // Accepted even while Redis is away: older clients take an HTTP error here
        // for a proxy that refuses WebSockets, and poll from then on.
        // Small buffers: most sockets idle, and the default takes 128 KiB each.
        Ok(up) => up.read_buffer_size(8 << 10).max_message_size(MAX_MESSAGE).max_frame_size(MAX_MESSAGE).on_upgrade(move |socket| async move {
            app.sockets.fetch_add(1, Relaxed);
            serve_socket(&app, socket, who, challenge).await;
            app.sockets.fetch_sub(1, Relaxed);
        }),
        Err(e) => e.into_response(),
    }
}

async fn serve_socket(app: &Arc<App>, socket: WebSocket, mut who: Who, challenge: bool) {
    let (mut sink, stream) = socket.split();
    let mut stream = stream.peekable();
    let accepted = Instant::now();
    if challenge && !answered(&mut sink, &mut stream, &who).await {
        app.rooms.stats.refused.fetch_add(1, Relaxed);
        note(&who, "refused: no valid answer to the challenge");
        return close(&mut sink, close_code::POLICY).await;
    }
    // Redis is often back in seconds; the client keeps its socket meanwhile.
    let back = async {
        while !app.rooms.ready() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    // A client that leaves meanwhile must not join and replace its next connection.
    let left = async {
        if matches!(Pin::new(&mut stream).peek().await, Some(Ok(message)) if !matches!(message, Message::Close(_))) {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        biased;
        _ = timeout(AWAIT_REDIS, back) => {}
        _ = app.stopping.cancelled() => {}
        _ = left => return,
    }
    let seat = match app.rooms.seat('w') {
        Some(seat) if !app.stopping.is_cancelled() => seat,
        _ => return turn_away(&mut sink, accepted).await,
    };
    who.conn = seat.name.clone();
    match app.rooms.join(&who).await {
        Ok((_, old)) => {
            note(&who, if old.is_some() { "connected (replacing)" } else { "connected" });
            if challenge && sink.send(Message::Text(r#"{"auth":"ok"}"#.into())).await.is_err() {
                let _ = app.rooms.leave(&who).await;
                return;
            }
        }
        Err(e) => {
            note(&who, &format!("cannot join: {e}"));
            // It may have joined all the same.
            let _ = app.rooms.leave(&who).await;
            return turn_away(&mut sink, accepted).await;
        }
    }
    let lost = seat.lost.clone();
    let (local, from_reader) = tokio::sync::mpsc::unbounded_channel();
    let code = tokio::select! {
        code = write(app, &who, seat, from_reader, &mut sink) => code,
        _ = read(app, &who, stream, local) => close_code::NORMAL,
        _ = lost.cancelled() => close_code::RESTART,
        _ = app.stopping.cancelled() => close_code::RESTART,
    };
    let left = app.rooms.leave(&who).await;
    note(&who, if left.is_ok() { "gone" } else { "gone (Redis is away)" });
    close(&mut sink, code).await;
}

/// Sends a signed room's challenge and checks the answer: the first text message, within `AUTH`.
async fn answered(sink: &mut SplitSink<WebSocket, Message>, stream: &mut Peekable<SplitStream<WebSocket>>, who: &Who) -> bool {
    let mut nonce = [0u8; 32];
    getrandom::fill(&mut nonce).expect("the system's random numbers");
    let challenge = format!(r#"{{"challenge":"{}"}}"#, signed::hex(&nonce));
    if sink.send(Message::Text(challenge.into())).await.is_err() {
        return false;
    }
    let until = Instant::now() + AUTH;
    loop {
        match tokio::time::timeout_at(until, stream.next()).await {
            Ok(Some(Ok(Message::Text(reply)))) => return signed::proof_ok(&who.room[1..], who.role, &nonce, &reply),
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => {}
            _ => return false,
        }
    }
}

/// Closes a socket that never joined, but not right after its upgrade: Google's
/// front end then answers the client 502 in place of the 101.
async fn turn_away(sink: &mut SplitSink<WebSocket, Message>, accepted: Instant) {
    tokio::time::sleep_until(accepted + Duration::from_secs(1)).await;
    close(sink, close_code::RESTART).await;
}

async fn close(sink: &mut SplitSink<WebSocket, Message>, code: u16) {
    let _ = timeout(Duration::from_secs(1), sink.send(Message::Close(Some(CloseFrame { code, reason: "".into() })))).await;
}

/// The client's messages to its peer, until the client goes.
async fn read(app: &App, who: &Who, mut stream: Peekable<SplitStream<WebSocket>>, lost: tokio::sync::mpsc::UnboundedSender<Event>) {
    while let Ok(Some(Ok(message))) = timeout(IDLE, stream.next()).await {
        let data = match message {
            Message::Binary(data) => data,
            Message::Close(_) => return,
            _ => continue, // pings are answered below us
        };
        match app.rooms.forward(who, &data).await {
            Ok(Forwarded::To(peer, waiting)) if waiting > HIGH => {
                // Wait for that peer, not for one that took its place.
                loop {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                    match app.rooms.load(who).await {
                        Ok((now, left)) if now == peer && left > HIGH / 2 => {}
                        Ok(_) => break,
                        Err(_) => return,
                    }
                }
            }
            Ok(Forwarded::To(..)) => {}
            Ok(Forwarded::PeerLost(peer)) => {
                let _ = lost.send(Event::Down(peer));
            }
            Ok(Forwarded::Out) => return,
            Err(e) => return note(who, &format!("cannot forward: {e}")),
        }
    }
}

/// What the room has for the client, until it is over: the close code.
async fn write(
    app: &App,
    who: &Who,
    mut seat: Seat,
    mut from_reader: tokio::sync::mpsc::UnboundedReceiver<Event>,
    sink: &mut SplitSink<WebSocket, Message>,
) -> u16 {
    // The peer the client knows of, and one Redis named that it does not.
    let (mut peer, mut doubt) = (String::new(), None::<String>);
    let mut unacked = 0;
    let mut refresh = tokio::time::interval_at(Instant::now() + REFRESH, REFRESH);
    refresh.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let event = tokio::select! {
            Some(event) = seat.events.recv() => event,
            Some(event) = from_reader.recv() => event,
            _ = refresh.tick() => match app.rooms.touch(who, std::mem::take(&mut unacked)).await {
                // A peer that went without a word (its instance died and its name
                // expired). Only when seen twice: news of it may be on its way.
                Ok((State::Held, now)) => {
                    let again = doubt.as_ref() == Some(&now);
                    doubt = (now != peer).then(|| now.clone());
                    match (again && doubt.is_some(), now.is_empty()) {
                        (true, true) => Event::Down(peer.clone()),
                        (true, false) => Event::Up(now),
                        _ => continue,
                    }
                }
                _ => return close_code::RESTART,
            },
        };
        let message = match event {
            Event::Message(data) => {
                unacked += data.len();
                Message::Binary(data.into())
            }
            Event::Up(name) if name != peer => {
                peer = name;
                Message::Text(r#"{"peer":"up"}"#.into())
            }
            Event::Down(name) if name == peer && !peer.is_empty() => {
                peer.clear();
                Message::Text(r#"{"peer":"down"}"#.into())
            }
            Event::Replaced => return close_code::NORMAL,
            _ => continue,
        };
        if !matches!(timeout(IDLE, sink.send(message)).await, Ok(Ok(()))) {
            return close_code::NORMAL;
        }
        if unacked >= STEP && !matches!(app.rooms.touch(who, std::mem::take(&mut unacked)).await, Ok((State::Held, _))) {
            return close_code::RESTART;
        }
    }
}

// ---- Polling, for proxies that refuse WebSockets

const AWAY: StatusCode = StatusCode::SERVICE_UNAVAILABLE;

/// In the room, joining it if need be, or the answer to give instead.
async fn enter(app: &App, who: &Who) -> Result<(), StatusCode> {
    let state = match app.rooms.touch(who, 0).await.map_err(|_| AWAY)? {
        (State::Absent, _) => {
            let (state, old) = app.rooms.join(who).await.map_err(|_| AWAY)?;
            if state == State::Held {
                note(who, if old.is_some() { "polling (replacing)" } else { "polling" });
            }
            state
        }
        (state, _) => state,
    };
    if state == State::Held { Ok(()) } else { Err(StatusCode::GONE) }
}

/// The messages in an upload: a kind byte, a big-endian length and the bytes, each.
fn frames(mut body: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    while let Some((head, rest)) = body.split_first_chunk::<5>() {
        let n = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
        let Some((message, rest)) = rest.split_at_checked(n) else { break };
        if head[0] == 2 {
            out.push(message);
        }
        body = rest;
    }
    out
}

async fn send(
    Shared(app): Relay,
    Path(room): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let Some(who) = poller(&room, &query) else { return StatusCode::NOT_FOUND.into_response() };
    send_as(&app, &who, &headers, body).await
}

async fn signed_send(
    Shared(app): Relay,
    Path(room): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let Some(who) = poller(&room, &query).map(signed) else { return StatusCode::NOT_FOUND.into_response() };
    if let Err(status) = signed_poll(&app, &who).await {
        return status.into_response();
    }
    send_as(&app, &who, &headers, body).await
}

/// A polling client of a signed room must have signed in, with its id.
async fn signed_poll(app: &App, who: &Who) -> Result<(), StatusCode> {
    match app.rooms.signed_in(who).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(StatusCode::UNAUTHORIZED),
        Err(_) => Err(AWAY),
    }
}

/// A challenge for a polling client of a signed room, to sign and bring to `join`.
async fn challenge(Shared(app): Relay) -> Response {
    match app.rooms.challenge().await {
        Ok(nonce) => ([(header::CONTENT_TYPE, "text/plain"), (header::CACHE_CONTROL, "no-store")], signed::hex(&nonce)).into_response(),
        Err(_) => AWAY.into_response(),
    }
}

/// A polling client of a signed room answers its challenge (`{"nonce", "key", "sig"}`): its id may poll there.
async fn join(Shared(app): Relay, Path(room): Path<String>, Query(query): Query<HashMap<String, String>>, body: Body) -> Response {
    let Some(who) = poller(&room, &query).map(signed) else { return StatusCode::NOT_FOUND.into_response() };
    let Ok(Ok(body)) = timeout(UPLOAD, to_bytes(body, 4096)).await else { return StatusCode::BAD_REQUEST.into_response() };
    let reply = String::from_utf8_lossy(&body);
    let Some(nonce) = signed::field(&reply, "nonce").and_then(signed::unhex::<32>) else { return StatusCode::UNAUTHORIZED.into_response() };
    // Spent before it is checked: a wrong answer costs the challenge too.
    match app.rooms.spend(&nonce).await {
        Ok(true) if signed::proof_ok(&room, who.role, &nonce, &reply) => match app.rooms.sign_in(&who).await {
            Ok(()) => octets(Vec::new()),
            Err(_) => AWAY.into_response(),
        },
        Ok(_) => {
            app.rooms.stats.refused.fetch_add(1, Relaxed);
            note(&who, "refused: no valid answer to the challenge");
            StatusCode::UNAUTHORIZED.into_response()
        }
        Err(_) => AWAY.into_response(),
    }
}

async fn send_as(app: &App, who: &Who, headers: &HeaderMap, body: Body) -> Response {
    let length = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    if length.is_some_and(|n: usize| n > MAX_UPLOAD) {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let body = match timeout(UPLOAD, to_bytes(body, MAX_UPLOAD)).await {
        Ok(Ok(body)) => body,
        Ok(Err(_)) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
        Err(_) => return StatusCode::REQUEST_TIMEOUT.into_response(),
    };
    match upload(app, who, &body).await {
        Ok(()) => octets(Vec::new()),
        Err(status) => status.into_response(),
    }
}

async fn upload(app: &App, who: &Who, body: &[u8]) -> Result<(), StatusCode> {
    enter(app, who).await?;
    let messages = frames(body);
    if messages.iter().any(|m| m.len() > MAX_MESSAGE) {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let until = Instant::now() + UPLOAD_WAIT;
    while !messages.is_empty() && app.rooms.load(who).await.map_err(|_| AWAY)?.1 > INBOX {
        if Instant::now() > until {
            return Err(AWAY);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    for message in messages {
        if let Forwarded::Out = app.rooms.forward(who, message).await.map_err(|_| AWAY)? {
            return Err(StatusCode::GONE);
        }
    }
    Ok(())
}

async fn recv(Shared(app): Relay, Path(room): Path<String>, Query(query): Query<HashMap<String, String>>) -> Response {
    let Some(who) = poller(&room, &query) else { return StatusCode::NOT_FOUND.into_response() };
    recv_as(&app, &who).await
}

async fn signed_recv(Shared(app): Relay, Path(room): Path<String>, Query(query): Query<HashMap<String, String>>) -> Response {
    let Some(who) = poller(&room, &query).map(signed) else { return StatusCode::NOT_FOUND.into_response() };
    if let Err(status) = signed_poll(&app, &who).await {
        return status.into_response();
    }
    recv_as(&app, &who).await
}

async fn recv_as(app: &App, who: &Who) -> Response {
    match download(app, who).await {
        Ok(data) => octets(data),
        Err(status) => status.into_response(),
    }
}

async fn download(app: &App, who: &Who) -> Result<Vec<u8>, StatusCode> {
    enter(app, who).await?;
    let mut seat = app.rooms.seat('r').ok_or(AWAY)?;
    let until = Instant::now() + WAIT;
    loop {
        let last = Instant::now() >= until || app.stopping.is_cancelled();
        let (state, data) = app.rooms.take(who, MAX_MESSAGE, if last { "" } else { &seat.name }).await.map_err(|_| AWAY)?;
        match state {
            State::Replaced => return Err(StatusCode::GONE),
            State::Absent => return Err(AWAY), // expired just now: the next request joins again
            State::Held if last || !data.is_empty() => return Ok(data),
            State::Held => {}
        }
        tokio::select! {
            _ = seat.events.recv() => {}
            _ = tokio::time::sleep_until(until) => {}
            _ = seat.lost.cancelled() => return Err(AWAY),
            _ = app.stopping.cancelled() => {}
        }
    }
}

fn octets(data: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "no-store")], data).into_response()
}

// ----

async fn stop_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM");
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("REDIS_URL").map_err(|_| "REDIS_URL is not set: the rooms are kept there (relay.py needs no Redis)")?;
    let port: u16 = std::env::var("PORT").ok().map_or(Ok(8787), |p| p.parse())?;
    let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".into());
    let app = Arc::new(App { rooms: Rooms::open(url.trim()).await?, stopping: CancellationToken::new(), sockets: AtomicUsize::new(0) });
    let router = Router::new()
        .route("/", get(health))
        .route("/health", get(health))
        .route("/v1/pipe/{room}", any(pipe))
        .route("/v1/send/{room}", post(send))
        .route("/v1/recv/{room}", get(recv))
        .route("/v2/pipe/{room}", any(signed_pipe))
        .route("/v2/challenge", get(challenge))
        .route("/v2/join/{room}", post(join))
        .route("/v2/send/{room}", post(signed_send))
        .route("/v2/recv/{room}", get(signed_recv))
        .with_state(app.clone());
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    log(&format!("Violet Agent relay {} on {}", app.rooms.instance, listener.local_addr()?));
    let listener = listener.tap_io(|s| {
        let _ = s.set_nodelay(true);
    });
    let stopping = app.stopping.clone();
    let serve = axum::serve(listener, router).with_graceful_shutdown(async move {
        stop_signal().await;
        log("stopping: the clients connect again elsewhere");
        stopping.cancel();
    });
    let mut serve = std::pin::pin!(serve.into_future());
    tokio::select! {
        done = &mut serve => done?,
        // Cloud Run gives an instance 10 s to stop.
        _ = async { app.stopping.cancelled().await; tokio::time::sleep(Duration::from_secs(8)).await } => return Ok(()),
    }
    let until = Instant::now() + Duration::from_secs(5);
    while app.sockets.load(Relaxed) > 0 && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upload_is_cut_into_its_binary_messages() {
        let body = [&[2, 0, 0, 0, 2, 7, 8][..], &[1, 0, 0, 0, 1, 9], &[2, 0, 0, 0, 0], &[2, 0, 0, 0, 9, 1]].concat();
        assert_eq!(frames(&body), [&[7u8, 8][..], &[]]);
        assert!(frames(&[2, 255, 255, 255, 255, 1]).is_empty());
    }

    #[test]
    fn only_well_formed_places_are_served() {
        let q = |s: &str| s.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect::<HashMap<String, String>>();
        let room = "0123456789abcdef0123456789abcdef";
        assert_eq!(poller(room, &q("role=phone&id=0011aabb")).unwrap().conn, "pp0011aabb");
        assert_eq!(place(room, &q("role=mac")).unwrap().role, "mac");
        assert!(place(room, &q("role=cat")).is_none() && place(&room[1..], &q("role=mac")).is_none());
        assert!(place(&room.to_uppercase(), &q("role=mac")).is_none());
        assert!(poller(room, &q("role=mac&id=../../etc")).is_none() && poller(room, &q("role=mac")).is_none());
    }
}
