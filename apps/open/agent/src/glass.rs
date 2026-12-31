//! Local loopback HTTP/1.1 proxy for Ladybird's VioletGlass (`• Live`) mode.
//!
//! Listens on `127.0.0.1:7842`. Only Ladybird can connect: `agent`'s manifest
//! declares `serve: ladybird`, and the Open Runtime, which makes every loopback
//! connection, checks that the caller is the image's Ladybird or the App Store's
//! (runtime/open/loopback.rs `ladybird`). To any other app the port looks closed.
//! Forwards HTTP/1.1 requests from Ladybird
//! over the paired Mac's E2E-encrypted `PhoneLink` session (`glass_req`), and
//! streams the Mac's `glass_resp` / `glass_chunk` + `glass_end` responses back
//! to Ladybird as standard HTTP/1.1 responses.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

pub const PORT: u16 = 7842;
const MAX_REQ_BODY: usize = 512 << 10;
const MAX_RESP_BODY: usize = 2 << 20;
// Stay under Ladybird's 25 s read timeout so timeouts surface as HTTP 504
// rather than raw EAGAIN (os error 11).
const TIMEOUT: Duration = Duration::from_secs(24);
// Close/health requests must never linger in `pending` for 24 s or keep
// `in_flight()` stuck > 0 behind a slow page open.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(4);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(5);

fn request_timeout(method: &str, path: &str) -> Duration {
    if method == "POST" && (path == "/v1/close" || path.starts_with("/v1/close?")) {
        CLOSE_TIMEOUT
    } else if path == "/health" {
        HEALTH_TIMEOUT
    } else {
        TIMEOUT
    }
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub struct Request {
    pub id: String,
    pub method: String,
    pub path: String,
    pub content_type: Option<String>,
    pub accept_encoding: Option<String>,
    pub body: Vec<u8>,
    pub reply: Sender<Response>,
}

pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub content_encoding: Option<String>,
    pub body: Vec<u8>,
}

struct Pending {
    reply: Sender<Response>,
    chunks: Vec<u8>,
    started: Instant,
    timeout: Duration,
}

#[derive(Default)]
pub struct Broker {
    pending: HashMap<String, Pending>,
    last_activity: Option<Instant>,
}

impl Broker {
    /// Drop any timed-out pending requests so `pending` and `in_flight()` stay accurate.
    pub fn evict_expired(&mut self) {
        self.pending.retain(|_, p| p.started.elapsed() < p.timeout);
    }

    /// Number of non-expired VioletGlass requests currently awaiting a response from the Mac.
    pub fn in_flight(&self) -> usize {
        self.pending.values().filter(|p| p.started.elapsed() < p.timeout).count()
    }

    /// True if a VioletGlass request or response was processed within `window`.
    pub fn recently_active(&self, window: Duration) -> bool {
        self.last_activity.is_some_and(|at| at.elapsed() < window)
    }

    /// Remove a pending request (e.g. after its local HTTP handler timed out).
    pub fn cancel(&mut self, id: &str) -> bool {
        self.pending.remove(id).is_some()
    }

    /// Immediately fail all in-flight requests with HTTP 503 when the Mac session drops,
    /// instead of letting clients hang until their 24 s timeout.
    pub fn fail_all_offline(&mut self) {
        for (_, p) in self.pending.drain() {
            let _ = p.reply.send(Response {
                status: 503,
                content_type: "application/json".into(),
                content_encoding: None,
                body: br#"{"error":"Mac companion not connected"}"#.to_vec(),
            });
        }
    }

    pub fn start(&mut self, r: Request, connected: bool) -> Option<Value> {
        self.evict_expired();
        if !connected {
            let _ = r.reply.send(Response {
                status: 503,
                content_type: "application/json".into(),
                content_encoding: None,
                body: br#"{"error":"Mac companion not connected"}"#.to_vec(),
            });
            return None;
        }
        let timeout = request_timeout(&r.method, &r.path);
        let now = Instant::now();
        self.last_activity = Some(now);
        let mut msg = json!({
            "t": "glass_req",
            "id": r.id,
            "method": r.method,
            "path": r.path,
        });
        if let Some(ct) = &r.content_type {
            msg["content_type"] = Value::String(ct.clone());
        }
        if let Some(ae) = &r.accept_encoding {
            msg["accept_encoding"] = Value::String(ae.clone());
        }
        if !r.body.is_empty() {
            msg["body_b64"] = Value::String(b64_encode(&r.body));
        }
        self.pending.insert(
            r.id,
            Pending {
                reply: r.reply,
                chunks: Vec::new(),
                started: now,
                timeout,
            },
        );
        Some(msg)
    }

    pub fn answer(&mut self, v: &Value) {
        let Some(id) = v["id"].as_str() else { return };
        match v["t"].as_str() {
            Some("glass_chunk") => {
                if let Some(p) = self.pending.get_mut(id) {
                    self.last_activity = Some(Instant::now());
                    if let Some(bytes) = v["data"].as_str().and_then(b64_decode) {
                        if p.chunks.len() + bytes.len() <= MAX_RESP_BODY {
                            p.chunks.extend_from_slice(&bytes);
                        }
                    }
                }
            }
            Some("glass_end") => {
                if let Some(p) = self.pending.remove(id) {
                    self.last_activity = Some(Instant::now());
                    let status = v["status"].as_u64().unwrap_or(200) as u16;
                    let content_type = v["content_type"]
                        .as_str()
                        .unwrap_or("application/octet-stream")
                        .to_string();
                    let content_encoding = v["content_encoding"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(String::from);
                    let _ = p.reply.send(Response {
                        status,
                        content_type,
                        content_encoding,
                        body: p.chunks,
                    });
                }
            }
            Some("glass_resp") => {
                if let Some(p) = self.pending.remove(id) {
                    self.last_activity = Some(Instant::now());
                    let status = v["status"].as_u64().unwrap_or(200) as u16;
                    let content_type = v["content_type"]
                        .as_str()
                        .unwrap_or("application/json")
                        .to_string();
                    let content_encoding = v["content_encoding"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(String::from);
                    let body = v["body_b64"]
                        .as_str()
                        .and_then(b64_decode)
                        .unwrap_or_default();
                    let _ = p.reply.send(Response {
                        status,
                        content_type,
                        content_encoding,
                        body,
                    });
                }
            }
            _ => {}
        }
    }
}

pub fn serve<F, C>(submit: F, cancel: C)
where
    F: Fn(Request) -> bool + Send + Sync + 'static,
    C: Fn(String) + Send + Sync + 'static,
{
    let submit = std::sync::Arc::new(submit);
    let cancel = std::sync::Arc::new(cancel);
    std::thread::spawn(move || {
        let Ok(listener) = TcpListener::bind(("127.0.0.1", PORT)) else {
            eprintln!("agent: glass proxy could not bind 127.0.0.1:{PORT}");
            return;
        };
        for conn in listener.incoming().flatten() {
            let submit = std::sync::Arc::clone(&submit);
            let cancel = std::sync::Arc::clone(&cancel);
            std::thread::spawn(move || handle_client(conn, &*submit, &*cancel));
        }
    });
}

fn handle_client<F: Fn(Request) -> bool, C: Fn(String)>(mut stream: TcpStream, submit: &F, cancel: &C) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Ok(cloned) = stream.try_clone() else { return };
    let mut reader = BufReader::new(cloned);

    let mut req_line = String::new();
    if reader.read_line(&mut req_line).ok().filter(|&n| n > 0).is_none() {
        return;
    }
    let parts: Vec<&str> = req_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        write_http(&mut stream, 400, "application/json", None, br#"{"error":"bad request"}"#);
        return;
    }
    let method = parts[0].to_ascii_uppercase();
    let path = parts[1].to_string();
    if (method != "GET" && method != "POST") || (!path.starts_with("/v1/") && path != "/health") {
        write_http(&mut stream, 404, "application/json", None, br#"{"error":"not found"}"#);
        return;
    }

    let mut content_len: usize = 0;
    let mut content_type: Option<String> = None;
    let mut accept_encoding: Option<String> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok().filter(|&n| n > 0).is_none() {
            return;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            match kl.as_str() {
                "content-length" => content_len = val.parse().unwrap_or(0),
                "content-type" => content_type = Some(val),
                "accept-encoding" => accept_encoding = Some(val),
                _ => {}
            }
        }
    }
    if content_len > MAX_REQ_BODY {
        write_http(&mut stream, 413, "application/json", None, br#"{"error":"payload too large"}"#);
        return;
    }
    let mut body = vec![0u8; content_len];
    if content_len > 0 && reader.read_exact(&mut body).is_err() {
        return;
    }

    let started = Instant::now();
    let req_timeout = request_timeout(&method, &path);
    let req_label = format!("{method} {path}");
    let id = format!("g{}", NEXT_ID.fetch_add(1, Ordering::Relaxed));
    let cancel_id = id.clone();
    let (tx, rx) = mpsc::channel();
    let req = Request {
        id,
        method,
        path,
        content_type,
        accept_encoding,
        body,
        reply: tx,
    };
    if !submit(req) {
        write_http(&mut stream, 503, "application/json", None, br#"{"error":"agent unavailable"}"#);
        return;
    }
    match rx.recv_timeout(req_timeout) {
        Ok(resp) => {
            if resp.status >= 400 || started.elapsed() >= Duration::from_secs(5) {
                println!(
                    "agent: glass {req_label} -> {} ({} ms, {} B)",
                    resp.status,
                    started.elapsed().as_millis(),
                    resp.body.len()
                );
            }
            write_http(
                &mut stream,
                resp.status,
                &resp.content_type,
                resp.content_encoding.as_deref(),
                &resp.body,
            );
        }
        Err(_) => {
            cancel(cancel_id);
            println!("agent: glass {req_label} -> 504 timeout ({} ms)", started.elapsed().as_millis());
            write_http(&mut stream, 504, "application/json", None, br#"{"error":"glass timeout"}"#);
        }
    }
}

fn write_http(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    content_encoding: Option<&str>,
    body: &[u8],
) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    if let Some(ce) = content_encoding {
        head.push_str(&format!("Content-Encoding: {ce}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

const B64_ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ENC[((n >> 18) & 63) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { B64_ENC[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64_ENC[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn b64_decode(input: &str) -> Option<Vec<u8>> {
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks_exact(4) {
        let mut vals = [0u32; 4];
        let mut pad = 0;
        for (i, &b) in chunk.iter().enumerate() {
            vals[i] = match b {
                b'A'..=b'Z' => (b - b'A') as u32,
                b'a'..=b'z' => (b - b'a' + 26) as u32,
                b'0'..=b'9' => (b - b'0' + 52) as u32,
                b'+' => 62,
                b'/' => 63,
                b'=' if i >= 2 => { pad += 1; 0 }
                _ => return None,
            };
        }
        let n = (vals[0] << 18) | (vals[1] << 12) | (vals[2] << 6) | vals[3];
        out.push(((n >> 16) & 0xff) as u8);
        if pad < 2 { out.push(((n >> 8) & 0xff) as u8); }
        if pad < 1 { out.push((n & 0xff) as u8); }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b64_roundtrip() {
        for data in [&b""[..], b"a", b"ab", b"abc", b"{\"ok\":true}", &[0u8, 1, 2, 254, 255]] {
            let enc = b64_encode(data);
            assert_eq!(b64_decode(&enc).as_deref(), Some(data));
        }
    }

    #[test]
    fn chunked_broker_roundtrip() {
        let mut broker = Broker::default();
        let (tx, rx) = mpsc::channel();
        let msg = broker.start(
            Request {
                id: "g1".into(),
                method: "GET".into(),
                path: "/v1/tile?x=0".into(),
                content_type: None,
                accept_encoding: Some("gzip".into()),
                body: Vec::new(),
                reply: tx,
            },
            true,
        ).expect("glass_req");
        assert_eq!(msg["t"], "glass_req");
        broker.answer(&json!({"t": "glass_chunk", "id": "g1", "data": b64_encode(b"hello ")}));
        broker.answer(&json!({"t": "glass_chunk", "id": "g1", "data": b64_encode(b"world")}));
        broker.answer(&json!({"t": "glass_end", "id": "g1", "status": 200, "content_type": "image/jpeg"}));
        let resp = rx.recv_timeout(Duration::from_secs(1)).expect("response");
        assert_eq!(resp.status, 200);
        assert_eq!(resp.content_type, "image/jpeg");
        assert_eq!(resp.body, b"hello world");
        assert_eq!(broker.in_flight(), 0);
        assert!(broker.recently_active(Duration::from_secs(5)));
    }

    #[test]
    fn in_flight_eviction_cancel_and_close_timeout() {
        assert_eq!(request_timeout("POST", "/v1/close"), CLOSE_TIMEOUT);
        assert_eq!(request_timeout("POST", "/v1/close?session=s1"), CLOSE_TIMEOUT);
        assert_eq!(request_timeout("GET", "/health"), HEALTH_TIMEOUT);
        assert_eq!(request_timeout("POST", "/v1/open"), TIMEOUT);

        let mut broker = Broker::default();
        assert_eq!(broker.in_flight(), 0);
        assert!(!broker.recently_active(Duration::from_secs(5)));

        // Offline request does not mark active or leave pending.
        let (tx0, rx0) = mpsc::channel();
        assert!(broker.start(
            Request {
                id: "g0".into(),
                method: "POST".into(),
                path: "/v1/open".into(),
                content_type: None,
                accept_encoding: None,
                body: Vec::new(),
                reply: tx0,
            },
            false,
        ).is_none());
        assert_eq!(rx0.recv_timeout(Duration::from_secs(1)).unwrap().status, 503);
        assert_eq!(broker.in_flight(), 0);
        assert!(!broker.recently_active(Duration::from_secs(5)));

        // Cancel immediately clears in_flight.
        let (tx1, _rx1) = mpsc::channel();
        assert!(broker.start(
            Request {
                id: "g1".into(),
                method: "POST".into(),
                path: "/v1/close".into(),
                content_type: None,
                accept_encoding: None,
                body: Vec::new(),
                reply: tx1,
            },
            true,
        ).is_some());
        assert_eq!(broker.in_flight(), 1);
        assert!(broker.recently_active(Duration::from_secs(5)));
        assert!(broker.cancel("g1"));
        assert_eq!(broker.in_flight(), 0);

        // Expired entries are ignored by in_flight() and purged by evict_expired().
        let (tx2, _rx2) = mpsc::channel();
        broker.pending.insert(
            "stale".into(),
            Pending {
                reply: tx2,
                chunks: Vec::new(),
                started: Instant::now() - Duration::from_secs(30),
                timeout: CLOSE_TIMEOUT,
            },
        );
        assert_eq!(broker.in_flight(), 0);
        broker.evict_expired();
        assert!(broker.pending.is_empty());
    }

    #[test]
    fn fail_all_offline_unblocks_pending_with_503() {
        let mut broker = Broker::default();
        let (tx, rx) = mpsc::channel();
        assert!(broker.start(
            Request {
                id: "g9".into(),
                method: "GET".into(),
                path: "/v1/tile?idx=0".into(),
                content_type: None,
                accept_encoding: None,
                body: Vec::new(),
                reply: tx,
            },
            true,
        ).is_some());
        assert_eq!(broker.in_flight(), 1);
        broker.fail_all_offline();
        assert_eq!(broker.in_flight(), 0);
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap().status, 503);
    }
}
