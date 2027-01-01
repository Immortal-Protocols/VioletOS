//! Two instances of the relay on one Redis, with the phone and the Mac on
//! different ones. Each test starts its own Redis and relays, so they run in
//! parallel. Redis is `REDIS_SERVER`, build/redis or on PATH; without one the
//! tests say so and pass, unless RELAY_TESTS_NEED_REDIS is set.
use futures_util::{SinkExt, StreamExt};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const ROOM: &str = "00112233445566778899aabbccddeeff";
const UP: &str = r#"{"peer":"up"}"#;
const DOWN: &str = r#"{"peer":"down"}"#;

fn redis_server() -> Option<PathBuf> {
    let built = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/redis/src/src/redis-server");
    let on_path = std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).map(|d| d.join("redis-server")).collect::<Vec<_>>());
    let found = std::env::var_os("REDIS_SERVER").map(PathBuf::from).into_iter().chain([built]).chain(on_path).find(|p| p.is_file());
    if found.is_none() {
        assert!(std::env::var_os("RELAY_TESTS_NEED_REDIS").is_none(), "no redis-server");
        eprintln!("SKIPPED: no redis-server (set REDIS_SERVER)");
    }
    found
}

/// Redis on a socket file and relays on ports they choose, so parallel tests cannot collide.
fn socket_file() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    PathBuf::from(format!("/tmp/relay-test-{}-{}.sock", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)))
}

struct Process(Child, u16);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Process {
    fn redis(server: &PathBuf, socket: &PathBuf) -> Process {
        let child = Command::new(server)
            .args(["--port", "0", "--unixsocket", socket.to_str().unwrap(), "--save", "", "--appendonly", "no"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        Process(child, 0)
    }
    async fn relay(redis: &PathBuf) -> Process {
        let mut child = Command::new(env!("CARGO_BIN_EXE_chariot-relay"))
            .env("REDIS_URL", format!("redis+unix://{}", redis.display()))
            .env("HOST", "127.0.0.1")
            .env("PORT", "0")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut p = Process(child, 0);
        let line = out.find_map(|l| l.ok().filter(|l| l.starts_with("Violet Agent relay"))).unwrap();
        p.1 = line.rsplit(':').next().unwrap().parse().unwrap();
        std::thread::spawn(move || out.for_each(drop));
        p.healthy(200).await;
        p
    }
    async fn healthy(&self, want: u16) {
        for _ in 0..400 {
            if TcpStream::connect(("127.0.0.1", self.1)).await.is_ok() && http(self.1, "GET", "/health", b"").await.0 == want {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("/health never answered {want}");
    }
    fn signal(&self, name: &str) {
        assert!(Command::new("kill").args([name, &self.0.id().to_string()]).status().unwrap().success());
    }
}

struct World {
    redis: Process,
    socket: PathBuf,
    a: Process,
    b: Process,
}
async fn world() -> Option<World> {
    let socket = socket_file();
    let redis = Process::redis(&redis_server()?, &socket);
    let (a, b) = tokio::join!(Process::relay(&socket), Process::relay(&socket));
    Some(World { redis, socket, a, b })
}
impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket);
    }
}

async fn http(port: u16, method: &str, path: &str, body: &[u8]) -> (u16, Vec<u8>) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let head = format!("{method} {path} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = s.write_all(&[head.as_bytes(), body].concat()).await;
    let mut all = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(12), s.read_to_end(&mut all)).await.expect("no reply for 12 s");
    let end = all.windows(4).position(|w| w == b"\r\n\r\n").expect("a whole HTTP reply") + 4;
    let status = std::str::from_utf8(&all[9..12]).unwrap().parse().unwrap();
    (status, all[end..].to_vec())
}

struct Socket(WebSocketStream<MaybeTlsStream<TcpStream>>);
impl Socket {
    async fn open(port: u16, role: &str) -> Socket {
        let (s, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/v1/pipe/{ROOM}?role={role}")).await.unwrap();
        Socket(s)
    }
    async fn send(&mut self, data: impl Into<Vec<u8>>) {
        self.0.send(Message::Binary(data.into().into())).await.unwrap();
    }
    /// The next text or binary message; None when the relay closed.
    async fn next(&mut self) -> Option<Message> {
        loop {
            match tokio::time::timeout(Duration::from_secs(10), self.0.next()).await.expect("nothing came for 10 s") {
                Some(Ok(m @ (Message::Text(_) | Message::Binary(_)))) => return Some(m),
                Some(Ok(Message::Close(_)) | Err(_)) | None => return None,
                _ => {}
            }
        }
    }
    async fn text(&mut self, want: &str) {
        assert_eq!(self.next().await.unwrap().into_text().unwrap().as_str(), want);
    }
    async fn data(&mut self) -> Vec<u8> {
        match self.next().await {
            Some(Message::Binary(b)) => b.to_vec(),
            other => panic!("{other:?} instead of a message"),
        }
    }
    async fn quiet(&mut self) {
        let got = tokio::time::timeout(Duration::from_millis(300), self.0.next()).await;
        assert!(got.is_err(), "{got:?} instead of silence");
    }
}

fn packed(messages: &[&[u8]]) -> Vec<u8> {
    messages.iter().flat_map(|m| [&[2u8][..], &(m.len() as u32).to_be_bytes(), m].concat()).collect()
}
fn unpacked(mut b: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let n = u32::from_be_bytes(b[1..5].try_into().unwrap()) as usize;
        out.push(b[5..5 + n].to_vec());
        b = &b[5 + n..];
    }
    out
}
async fn post(port: u16, role: &str, id: &str, messages: &[&[u8]]) -> u16 {
    http(port, "POST", &format!("/v1/send/{ROOM}?role={role}&id={id}"), &packed(messages)).await.0
}
async fn recv(port: u16, role: &str, id: &str) -> (u16, Vec<Vec<u8>>) {
    let (status, body) = http(port, "GET", &format!("/v1/recv/{ROOM}?role={role}&id={id}"), b"").await;
    (status, if status == 200 { unpacked(&body) } else { Vec::new() })
}

async fn pair(phone: u16, mac: u16) -> (Socket, Socket) {
    let mut p = Socket::open(phone, "phone").await;
    // Joined for certain before the Mac comes.
    p.quiet().await;
    let mut m = Socket::open(mac, "mac").await;
    p.text(UP).await;
    m.text(UP).await;
    (p, m)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pair_meets_across_instances_and_messages_keep_their_order() {
    let Some(w) = world().await else { return };
    let (mut p, mut m) = pair(w.a.1, w.b.1).await;
    for i in 0..500u32 {
        p.send(i.to_be_bytes()).await;
        m.send((i + 1000).to_be_bytes()).await;
    }
    for i in 0..500u32 {
        assert_eq!(m.data().await, i.to_be_bytes());
        assert_eq!(p.data().await, (i + 1000).to_be_bytes());
    }
    let big: Vec<u8> = (0..1 << 20).map(|i| (i * 7 >> 3) as u8).collect();
    m.send(big.clone()).await;
    assert!(p.data().await == big, "a whole 1 MiB message");
    p.0.close(None).await.unwrap();
    m.text(DOWN).await;
    m.quiet().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_connection_replaces_the_older_on_another_instance() {
    let Some(w) = world().await else { return };
    let (mut old, mut m) = pair(w.a.1, w.b.1).await;
    let mut new = Socket::open(w.b.1, "phone").await;
    new.text(UP).await;
    m.text(UP).await;
    assert!(old.next().await.is_none(), "the older one is closed");
    m.quiet().await; // and is not reported as the phone leaving
    m.send(*b"hello").await;
    assert_eq!(new.data().await, b"hello");
}

#[tokio::test(flavor = "multi_thread")]
async fn polls_may_land_on_any_instance() {
    let Some(w) = world().await else { return };
    let ports = [w.a.1, w.b.1];
    assert_eq!(post(w.a.1, "phone", "00000001", &[]).await, 200);
    let mut m = Socket::open(w.b.1, "mac").await;
    m.text(UP).await;
    assert_eq!(recv(w.b.1, "phone", "00000001").await, (200, vec![UP.into()]));
    // A recv held by one instance is answered by what comes in on the other.
    let held = tokio::spawn(recv(w.a.1, "phone", "00000001"));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let t = Instant::now();
    m.send(*b"now").await;
    assert_eq!(held.await.unwrap(), (200, vec![b"now".to_vec()]));
    assert!(t.elapsed() < Duration::from_millis(500), "woken, not timed out");
    let mut got = Vec::new();
    for i in 0..200u8 {
        m.send([i]).await;
        if i % 20 == 0 {
            got.extend(recv(ports[i as usize / 20 % 2], "phone", "00000001").await.1);
        }
        assert_eq!(post(ports[i as usize % 2], "phone", "00000001", &[&[i], &[i, i]]).await, 200);
        assert_eq!((m.data().await, m.data().await), (vec![i], vec![i, i]));
    }
    let t = Instant::now();
    while got.len() < 200 {
        assert!(t.elapsed() < Duration::from_secs(10), "only {} messages came", got.len());
        got.extend(recv(w.b.1, "phone", "00000001").await.1);
    }
    assert_eq!(got, (0..200u8).map(|i| vec![i]).collect::<Vec<_>>());
    // Replaced by a new id: the old one is told, also while it waits, and stays out.
    let held = tokio::spawn(recv(w.a.1, "phone", "00000001"));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(post(w.b.1, "phone", "00000002", &[]).await, 200);
    m.text(UP).await;
    assert_eq!(held.await.unwrap().0, 410);
    assert_eq!(post(w.a.1, "phone", "00000001", &[b"late"]).await, 410);
    m.quiet().await;
    assert_eq!(recv(w.a.1, "phone", "00000002").await.1, [UP.as_bytes()]);
    m.0.close(None).await.unwrap();
    assert_eq!(recv(w.b.1, "phone", "00000002").await.1, [DOWN.as_bytes()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_killed_instance_costs_its_clients_one_reconnect() {
    let Some(w) = world().await else { return };
    let (mut p, mut m) = pair(w.a.1, w.b.1).await;
    m.send(vec![1; 200_000]).await;
    assert_eq!(p.data().await.len(), 200_000);
    w.a.signal("-KILL");
    assert!(p.next().await.is_none());
    tokio::time::sleep(Duration::from_millis(100)).await;
    // The Mac hears of it with the first message that finds nobody.
    m.send(*b"anyone?").await;
    m.text(DOWN).await;
    let mut p = Socket::open(w.b.1, "phone").await;
    p.text(UP).await;
    m.text(UP).await;
    m.send(*b"again").await;
    assert_eq!(p.data().await, b"again");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopping_instance_hands_its_clients_over() {
    let Some(mut w) = world().await else { return };
    let (mut p, mut m) = pair(w.a.1, w.b.1).await;
    let t = Instant::now();
    w.a.signal("-TERM");
    assert!(p.next().await.is_none());
    m.text(DOWN).await;
    while w.a.0.try_wait().unwrap().is_none() {
        assert!(t.elapsed() < Duration::from_secs(4), "still running");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut p = Socket::open(w.b.1, "phone").await;
    p.text(UP).await;
    m.text(UP).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn losing_redis_closes_connections_and_they_come_back_with_it() {
    let Some(mut w) = world().await else { return };
    let (mut p, mut m) = pair(w.a.1, w.b.1).await;
    w.redis.signal("-KILL");
    assert!(p.next().await.is_none() && m.next().await.is_none());
    w.a.healthy(503).await;
    // Still a WebSocket, held until Redis is back: an HTTP error would make older clients
    // poll for good, and Google's front end makes one of a socket closed at once.
    let gone = Socket::open(w.a.1, "phone").await;
    let mut p = Socket::open(w.a.1, "phone").await;
    p.quiet().await;
    drop(gone);
    assert_eq!(recv(w.a.1, "phone", "00000001").await.0, 503);
    w.redis = Process::redis(&redis_server().unwrap(), &w.socket);
    tokio::join!(w.a.healthy(200), w.b.healthy(200));
    let mut m = Socket::open(w.b.1, "mac").await;
    p.text(r#"{"peer":"up"}"#).await;
    m.text(r#"{"peer":"up"}"#).await;
    p.send(*b"back").await;
    assert_eq!(m.data().await, b"back");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_phone_slows_the_mac_down_and_loses_nothing() {
    let Some(w) = world().await else { return };
    let (mut p, m) = pair(w.a.1, w.b.1).await;
    let sent = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = sent.clone();
    const N: usize = 1200; // 60 MB
    let mac = tokio::spawn(async move {
        let mut m = m;
        for i in 0..N {
            m.send(vec![i as u8; 50_000]).await;
            count.store(i + 1, std::sync::atomic::Ordering::Relaxed);
        }
        m
    });
    tokio::time::sleep(Duration::from_secs(2)).await;
    let ahead = sent.load(std::sync::atomic::Ordering::Relaxed) * 50_000;
    assert!(ahead < 30_000_000, "the Mac got {ahead} bytes ahead of a phone that reads nothing");
    for i in 0..N {
        let d = p.data().await;
        assert!(d.len() == 50_000 && d[0] == i as u8, "message {i}");
    }
    mac.await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn every_bad_request_gets_an_http_answer() {
    let Some(w) = world().await else { return };
    let upgrade = |path: &str| format!("GET {path} HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\n\r\n");
    let good = format!("/v1/pipe/{ROOM}?role=mac");
    for (request, want) in [
        (upgrade("/v1/pipe/nope?role=mac"), "404"),
        (upgrade(&format!("/v1/pipe/{ROOM}?role=cat")), "404"),
        (upgrade(&format!("/v1/pipe/{ROOM}")), "404"),
        (upgrade("/.env"), "404"),
        (upgrade(&good).replace("Sec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\n", ""), "400"),
        (format!("GET {good} HTTP/1.1\r\nHost: x\r\n\r\n"), "400"),
        ("nonsense\r\n\r\n".into(), "400"),
        (format!("POST /v1/send/{ROOM}?role=mac&id=00000001 HTTP/1.1\r\nHost: x\r\nContent-Length: 3000000\r\n\r\n"), "413"),
        (format!("GET /v1/recv/{ROOM}?role=mac&id=zz HTTP/1.1\r\nHost: x\r\n\r\n"), "404"),
    ] {
        let mut s = TcpStream::connect(("127.0.0.1", w.a.1)).await.unwrap();
        s.write_all(request.as_bytes()).await.unwrap();
        let mut head = [0; 12];
        tokio::time::timeout(Duration::from_secs(5), s.read_exact(&mut head)).await.unwrap_or_else(|_| panic!("no answer to {request:?}")).unwrap_or_else(|e| panic!("no answer to {request:?}: {e}"));
        assert_eq!(std::str::from_utf8(&head[9..]).unwrap(), want, "{request:?}");
    }
}
