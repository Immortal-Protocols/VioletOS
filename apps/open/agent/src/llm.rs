//! Apps' requests to the paired Mac's model (docs/agent-protocol.md, "Apps
//! and the model"). An app opens /dev/violet/agent (capability `llm`); the
//! Open Runtime turns that into a connection to this port that starts with
//! the caller's name (runtime/open/loopback.rs `agent_hello`), so an app
//! cannot speak for another. Here each connection is read on its own thread:
//! one request (a JSON frame, then a frame for each image), handed to the
//! main loop as `Msg::Llm`, which sends it to the Mac in the session; the
//! answers come back as JSON frames on the same connection, ending with
//! `done` or `error`. Closing the connection cancels the request.
//!
//! Frames both ways are a 4-byte little-endian length and that many bytes.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
#[path = "llm_owner.rs"]
mod owner;
pub(crate) use owner::{writer_guard, Owner, StartupRecovery, WriterGuard};
#[cfg(test)]
pub(crate) use owner::{test_owner, startup_fixture};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// runtime/open/loopback.rs AGENT_PORT.
pub const PORT: u16 = 1000;
/// The JSON frame of a request, at most.
pub const MAX_HEADER: usize = 64 << 10;
/// Images in one request, and their bytes as the app sends them.
pub const MAX_IMAGES: usize = 4;
pub const MAX_IMAGE: usize = 4 << 20;
/// Bytes of images that go to the Mac for one request: the relay's uplink
/// carries a few KB/s, so apps should send small JPEGs (raw frames are
/// scaled down here first).
pub const MAX_UPLOAD: usize = 1536 << 10;
/// The longest side of a raw image after it is scaled down.
pub const RAW_SIDE: usize = 768;
/// Each piece of an image in a 0x40 record.
pub const CHUNK: usize = 12 << 10;
/// Requests one app may have open at once.
pub const PER_APP: usize = 2;
/// How long a request may take before the app hears `timeout`.
pub const TIMEOUT: Duration = Duration::from_secs(180);

/// An image as it goes to the Mac.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// "jpeg", "png", or "rgb" (8-bit RGB, `width` x `height`).
    pub kind: String,
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

/// One app's request, read whole.
pub struct Request {
    pub app: String,
    pub header: Value,
    pub images: Vec<Image>,
    /// Frames to send back to the app.
    pub reply: Sender<Value>,
    /// Set by the main loop: the id it gave the request.
    pub id: Sender<u32>,
}

pub fn error(code: &str, message: &str) -> Value {
    json!({"t": "error", "code": code, "message": message})
}

/// The caller's name from the runtime's first line, "violet-agent 1 NAME\n".
pub fn parse_hello(line: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(line).ok()?.strip_suffix('\n')?;
    let name = s.strip_prefix("violet-agent 1 ")?;
    (!name.is_empty() && name.len() <= 64 && !name.contains(' ')).then(|| name.to_string())
}

pub fn read_frame(r: &mut impl Read, max: usize) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let n = u32::from_le_bytes(len) as usize;
    if n > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut data = vec![0; n];
    r.read_exact(&mut data)?;
    Ok(data)
}

pub fn frame(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 4);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    out
}

/// The request's JSON, checked: what the Mac is told, and the images it
/// says follow (kind, width, height, bytes). Err: the error frame for the app.
pub fn parse_request(header: &[u8]) -> Result<(Value, Vec<(String, usize, usize, usize)>), Value> {
    let v: Value = serde_json::from_slice(header).map_err(|_| error("invalid", "The request is not JSON."))?;
    let prompt = v["prompt"].as_str().unwrap_or("");
    let images = v["images"].as_array().cloned().unwrap_or_default();
    if prompt.trim().is_empty() && images.is_empty() {
        return Err(error("invalid", "The request has no prompt."));
    }
    if images.len() > MAX_IMAGES {
        return Err(error("too_large", "At most 4 images in one request."));
    }
    if !v["schema"].is_null() && !v["schema"].is_object() {
        return Err(error("invalid", "The schema must be a JSON object."));
    }
    let mut list = Vec::new();
    for i in &images {
        let kind = i["type"].as_str().unwrap_or("");
        let bytes = i["bytes"].as_u64().unwrap_or(0) as usize;
        let (w, h) = (i["width"].as_u64().unwrap_or(0) as usize, i["height"].as_u64().unwrap_or(0) as usize);
        match kind {
            "jpeg" | "png" if bytes > 0 => {}
            "rgb" if w > 0 && h > 0 && w.checked_mul(h).and_then(|p| p.checked_mul(3)) == Some(bytes) => {}
            _ => return Err(error("invalid", "Each image needs a type (jpeg, png or rgb) and its size.")),
        }
        if bytes > MAX_IMAGE {
            return Err(error("too_large", "An image is larger than 4 MB."));
        }
        list.push((kind.to_string(), w, h, bytes));
    }
    let mut out = json!({"prompt": prompt});
    for key in ["system", "schema", "max_tokens", "stream"] {
        if !v[key].is_null() {
            out[key] = v[key].clone();
        }
    }
    Ok((out, list))
}

/// A raw RGB image no larger than `side` on its longer side (box average).
pub fn shrink_rgb(data: &[u8], w: usize, h: usize, side: usize) -> (Vec<u8>, usize, usize) {
    let longer = w.max(h);
    if longer <= side {
        return (data.to_vec(), w, h);
    }
    let (nw, nh) = ((w * side / longer).max(1), (h * side / longer).max(1));
    let mut out = Vec::with_capacity(nw * nh * 3);
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            let mut sum = [0u32; 3];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = (sy * w + sx) * 3;
                    for c in 0..3 {
                        sum[c] += data[p + c] as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            out.extend(sum.iter().map(|s| (s / n) as u8));
        }
    }
    (out, nw, nh)
}

/// The 0x40 records' bodies for image `index` of request `id`: the id
/// (u32 LE), the index (u8), the offset (u32 LE), then up to CHUNK bytes.
pub fn chunks(id: u32, index: u8, data: &[u8]) -> Vec<Vec<u8>> {
    data.chunks(CHUNK)
        .enumerate()
        .map(|(k, part)| {
            let mut b = Vec::with_capacity(part.len() + 9);
            b.extend_from_slice(&id.to_le_bytes());
            b.push(index);
            b.extend_from_slice(&((k * CHUNK) as u32).to_le_bytes());
            b.extend_from_slice(part);
            b
        })
        .collect()
}

/// Read one app's request from its connection (after the runtime's line).
struct RequestReader<'a> { stream: &'a mut TcpStream, until: Instant }
impl Read for RequestReader<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() { return Err(io::Error::new(io::ErrorKind::TimedOut, "app request timed out")); }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(out)
    }
}
fn read_request(s: &mut TcpStream) -> Result<(String, Value, Vec<Image>), Value> {
    let until = Instant::now() + TIMEOUT;
    let result = read_request_from(&mut RequestReader { stream: s, until });
    if result.is_err() && Instant::now() >= until { Err(error("timeout", "The app request timed out.")) } else { result }
}
fn read_request_from(s: &mut impl Read) -> Result<(String, Value, Vec<Image>), Value> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    while line.last() != Some(&b'\n') {
        if line.len() > 96 || s.read_exact(&mut byte).is_err() {
            return Err(error("invalid", "Not a connection from /dev/violet/agent."));
        }
        line.push(byte[0]);
    }
    let app = parse_hello(&line).ok_or_else(|| error("invalid", "Not a connection from /dev/violet/agent."))?;
    let header = read_frame(s, MAX_HEADER).map_err(|_| error("invalid", "The request ended early."))?;
    let (header, list) = parse_request(&header)?;
    let mut images = Vec::new();
    let mut upload = 0;
    for (kind, w, h, bytes) in list {
        let data = read_frame(s, MAX_IMAGE).map_err(|_| error("invalid", "An image ended early."))?;
        if data.len() != bytes {
            return Err(error("invalid", "An image's size does not match the request."));
        }
        let image = if kind == "rgb" {
            let (data, width, height) = shrink_rgb(&data, w, h, RAW_SIDE);
            Image { kind, width, height, data }
        } else {
            Image { kind, width: w, height: h, data }
        };
        upload += image.data.len();
        images.push(image);
    }
    if upload > MAX_UPLOAD {
        return Err(error("too_large", "The images are too large to send to the Mac; send smaller JPEGs."));
    }
    Ok((app, header, images))
}

fn send(s: &mut TcpStream, v: &Value) -> bool {
    s.write_all(&frame(v.to_string().as_bytes())).is_ok()
}

/// Has the app closed its end? (A read that finds nothing waiting says no.)
fn closed(s: &mut TcpStream) -> bool {
    let mut b = [0u8; 64];
    if s.set_nonblocking(true).is_err() {
        return false;
    }
    let r = s.read(&mut b);
    let _ = s.set_nonblocking(false);
    matches!(r, Ok(0)) || matches!(r, Err(ref e) if e.kind() != io::ErrorKind::WouldBlock && e.kind() != io::ErrorKind::Interrupted)
}

/// Serve one connection: read the request, hand it over, relay the answers.
fn connection(mut s: TcpStream, submit: impl Fn(Request) -> bool, cancel: impl Fn(u32)) {
    let (app, header, images) = match read_request(&mut s) {
        Ok(r) => r,
        Err(e) => {
            send(&mut s, &e);
            return;
        }
    };
    let (reply, answers) = mpsc::channel();
    let (id_tx, id_rx) = mpsc::channel();
    if !submit(Request { app, header, images, reply, id: id_tx }) {
        return;
    }
    relay_answers(&mut s, &answers, &id_rx, &cancel);
}

fn relay_answers(s: &mut TcpStream, answers: &Receiver<Value>, id: &Receiver<u32>, cancel: &impl Fn(u32)) {
    let started = Instant::now();
    let mut known = None;
    loop {
        if known.is_none() {
            known = id.try_recv().ok();
        }
        match answers.recv_timeout(Duration::from_millis(500)) {
            Ok(v) => {
                let last = matches!(v["t"].as_str(), Some("done") | Some("error"));
                if !send(s, &v) {
                    if let Some(id) = known.or_else(|| id.try_recv().ok()) {
                        cancel(id);
                    }
                    return;
                }
                if last {
                    return;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                send(s, &error("offline", "The Agent stopped."));
                return;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let gave_up = started.elapsed() > TIMEOUT;
                if gave_up || closed(s) {
                    if let Some(id) = known.or_else(|| id.try_recv().ok()) {
                        cancel(id);
                    }
                    if gave_up {
                        send(s, &error("timeout", "The model did not answer in time."));
                    }
                    return;
                }
            }
        }
    }
}

/// One mode's accept loop. The Owner stays bound across UI modes; accepted
/// workers retain its lease until they finish, and stopping wakes their reads.
pub struct Server {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    clients: Arc<Mutex<HashMap<u64, TcpStream>>>,
    owner: WriterGuard,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() { let _ = thread.join(); }
        if let Ok(mut clients) = self.clients.lock() {
            for (_, stream) in clients.drain() { let _ = stream.shutdown(Shutdown::Both); }
        }
        self.owner.lease.serving.store(false, Ordering::Release);
    }
}
struct Client {
    id: u64,
    clients: Arc<Mutex<HashMap<u64, TcpStream>>>,
    _owner: WriterGuard,
}
impl Drop for Client {
    fn drop(&mut self) {
        if let Ok(mut clients) = self.clients.lock() { clients.remove(&self.id); }
    }
}
/// Serve one mode using the already acquired process listener. A second mode
/// cannot accept until the previous Server has stopped and joined its loop.
pub fn serve(
    owner: &Owner,
    submit: impl Fn(Request) -> bool + Send + Sync + Clone + 'static,
    cancel: impl Fn(u32) + Send + Sync + Clone + 'static,
) -> io::Result<Server> {
    if owner.lease.serving.swap(true, Ordering::AcqRel) {
        return Err(io::Error::new(io::ErrorKind::AddrInUse, "The Agent model listener is already serving."));
    }
    let setup = (|| {
        let listener = owner.lease.listener.try_clone()?;
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let clients = Arc::new(Mutex::new(HashMap::new()));
        let (stopped, active, worker) = (stop.clone(), clients.clone(), owner.worker());
        let thread = std::thread::Builder::new().name("agent-model-listener".into()).spawn(move || {
            let mut next = 0u64;
            while !stopped.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if stopped.load(Ordering::Acquire) { let _ = stream.shutdown(Shutdown::Both); break; }
                        // Some hosts inherit the listener's nonblocking flag.
                        // Request reads use their own lifetime and are woken on stop.
                        if stream.set_nonblocking(false).is_err() || stream.set_write_timeout(Some(TIMEOUT)).is_err() { continue; }
                        let Ok(held) = stream.try_clone() else { continue };
                        next = next.wrapping_add(1);
                        let id = next;
                        if let Ok(mut clients) = active.lock() { clients.insert(id, held); } else { break; }
                        let registered = Client { id, clients: active.clone(), _owner: worker.clone() };
                        let (submit, cancel) = (submit.clone(), cancel.clone());
                        let _ = std::thread::Builder::new().name("agent-model-request".into()).spawn(move || {
                            let _registered = registered;
                            connection(stream, submit, cancel);
                        });
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        })?;
        Ok(Server { stop, thread: Some(thread), clients, owner: owner.worker() })
    })();
    if setup.is_err() { owner.lease.serving.store(false, Ordering::Release); }
    setup
}

/// The main loop's side: requests in flight, by the id the Mac knows them by.
#[derive(Default)]
pub struct Broker {
    /// The Mac's hello said it answers apps (`llm: true`).
    pub available: bool,
    next: u32,
    open: HashMap<u32, (String, Sender<Value>)>,
}

impl Broker {
    /// A new request: its id and the messages for the Mac (the JSON, then the
    /// image records), or the error for the app.
    pub fn start(&mut self, r: &Request, online: bool) -> Result<(u32, Value, Vec<Vec<u8>>), Value> {
        if !online {
            return Err(error("offline", "The phone is not connected to the Mac."));
        }
        if !self.available {
            return Err(error("unavailable", "Violet Agent on the Mac has no model for apps."));
        }
        if self.open.values().filter(|(app, _)| *app == r.app).count() >= PER_APP {
            return Err(error("busy", "This app already has requests waiting for the Mac."));
        }
        self.next = self.next.wrapping_add(1).max(1);
        let id = self.next;
        let mut msg = r.header.clone();
        msg["t"] = json!("llm");
        msg["id"] = json!(id);
        msg["app"] = json!(r.app);
        msg["images"] = json!(r.images.iter().map(|i| json!({"type": i.kind, "width": i.width, "height": i.height, "bytes": i.data.len()})).collect::<Vec<_>>());
        let mut parts = Vec::new();
        for (k, image) in r.images.iter().enumerate() {
            parts.extend(chunks(id, k as u8, &image.data));
        }
        self.open.insert(id, (r.app.clone(), r.reply.clone()));
        let _ = r.id.send(id);
        Ok((id, msg, parts))
    }

    /// A message from the Mac about request `id`: `llm_delta`, `llm_status` or `llm_result`.
    pub fn answer(&mut self, v: &Value) {
        let Some(id) = v["id"].as_u64().map(|i| i as u32) else { return };
        let out = match v["t"].as_str() {
            Some("llm_delta") => json!({"t": "delta", "text": v["text"]}),
            Some("llm_status") => json!({"t": "status", "message": v["message"]}),
            Some("llm_result") if v["ok"] == true => {
                let mut d = json!({"t": "done", "text": v["text"], "model": v["model"]});
                if !v["json"].is_null() {
                    d["json"] = v["json"].clone();
                }
                d
            }
            Some("llm_result") => error(v["code"].as_str().unwrap_or("failed"), v["error"].as_str().unwrap_or("The Mac could not answer.")),
            _ => return,
        };
        let last = matches!(out["t"].as_str(), Some("done") | Some("error"));
        let gone = match self.open.get(&id) {
            Some((_, reply)) => reply.send(out).is_err(),
            None => return,
        };
        if last || gone {
            self.open.remove(&id);
        }
    }

    /// The app went away: true if the Mac should be told.
    pub fn cancel(&mut self, id: u32) -> bool {
        self.open.remove(&id).is_some()
    }

    /// The session ended: every request in flight fails.
    pub fn fail_all(&mut self, code: &str, message: &str) {
        for (_, (_, reply)) in self.open.drain() {
            let _ = reply.send(error(code, message));
        }
    }

    pub fn busy(&self) -> bool {
        !self.open.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_callers_name_comes_from_the_runtime() {
        assert_eq!(parse_hello(b"violet-agent 1 meals\n").as_deref(), Some("meals"));
        assert_eq!(parse_hello(b"violet-agent 1 meals"), None);
        assert_eq!(parse_hello(b"violet-agent 2 meals\n"), None);
        assert_eq!(parse_hello(b"violet-agent 1 \n"), None);
    }

    #[test]
    fn requests_are_checked() {
        let (v, images) = parse_request(br#"{"prompt":"2 eggs","schema":{"type":"object"},"extra":1}"#).unwrap();
        assert_eq!(v, json!({"prompt": "2 eggs", "schema": {"type": "object"}}));
        assert!(images.is_empty());
        let (_, images) = parse_request(br#"{"images":[{"type":"rgb","width":2,"height":2,"bytes":12},{"type":"jpeg","bytes":9}]}"#).unwrap();
        assert_eq!(images, vec![("rgb".into(), 2, 2, 12), ("jpeg".into(), 0, 0, 9)]);
        for bad in [&b"nope"[..], br#"{"prompt":" "}"#, br#"{"prompt":"x","schema":"y"}"#,
                    br#"{"images":[{"type":"rgb","width":2,"height":2,"bytes":11}]}"#, br#"{"images":[{"type":"gif","bytes":9}]}"#] {
            assert!(parse_request(bad).is_err(), "{}", String::from_utf8_lossy(bad));
        }
        let many = json!({"prompt": "x", "images": vec![json!({"type": "png", "bytes": 1}); 5]}).to_string();
        assert_eq!(parse_request(many.as_bytes()).unwrap_err()["code"], "too_large");
    }

    #[test]
    fn frames_round_trip_and_are_bounded() {
        let mut r = io::Cursor::new([frame(b"hello"), frame(&[7; 100])].concat());
        assert_eq!(read_frame(&mut r, 10).unwrap(), b"hello");
        assert!(read_frame(&mut r, 10).is_err());
    }

    #[test]
    fn raw_images_shrink_to_the_longest_side() {
        let (w, h) = (1600, 720);
        let data: Vec<u8> = (0..w * h).flat_map(|p| { let v = if (p % w) < w / 2 { 0 } else { 200 }; [v, v, v] }).collect();
        let (out, nw, nh) = shrink_rgb(&data, w, h, 768);
        assert_eq!((nw, nh), (768, 345));
        assert_eq!(out.len(), nw * nh * 3);
        assert_eq!((out[0], out[out.len() - 1]), (0, 200));
        let (same, sw, sh) = shrink_rgb(&[1, 2, 3], 1, 1, 768);
        assert_eq!((same, sw, sh), (vec![1, 2, 3], 1, 1));
    }

    #[test]
    fn images_go_in_numbered_pieces() {
        let data = vec![5u8; CHUNK * 2 + 3];
        let parts = chunks(9, 1, &data);
        assert_eq!(parts.len(), 3);
        assert_eq!(&parts[2][..9], &[9, 0, 0, 0, 1, 0, 0x60, 0, 0]);
        assert_eq!(parts[2].len(), 9 + 3);
    }

    #[test]
    fn the_broker_routes_answers_and_limits_each_app() {
        let mut b = Broker::default();
        let request = |app: &str| {
            let (reply, rx) = mpsc::channel();
            let (id, _) = mpsc::channel();
            (Request { app: app.into(), header: json!({"prompt": "hi"}), images: vec![], reply, id }, rx)
        };
        let (r, _) = request("meals");
        assert_eq!(b.start(&r, true).unwrap_err()["code"], "unavailable");
        b.available = true;
        assert_eq!(b.start(&r, false).unwrap_err()["code"], "offline");
        let (r1, rx1) = request("meals");
        let (id1, msg, parts) = b.start(&r1, true).unwrap();
        assert_eq!((msg["t"].as_str(), msg["app"].as_str(), parts.len()), (Some("llm"), Some("meals"), 0));
        let (r2, _rx2) = request("meals");
        b.start(&r2, true).unwrap();
        let (r3, _) = request("meals");
        assert_eq!(b.start(&r3, true).unwrap_err()["code"], "busy");
        let (r4, _) = request("notes");
        assert!(b.start(&r4, true).is_ok(), "another app is not held to meals' share");
        b.answer(&json!({"t": "llm_delta", "id": id1, "text": "4"}));
        b.answer(&json!({"t": "llm_result", "id": id1, "ok": true, "text": "{}", "json": {"kcal": 4}}));
        assert_eq!(rx1.try_recv().unwrap(), json!({"t": "delta", "text": "4"}));
        assert_eq!(rx1.try_recv().unwrap()["json"]["kcal"], 4);
        assert!(!b.cancel(id1), "done requests are gone");
        b.fail_all("offline", "gone");
        assert!(!b.busy());
    }
    #[test]
    fn one_listener_is_retained_across_mode_servers_and_closes_waiting_reads() {
        let owner = owner::local_test_owner();
        let address = owner.lease.listener.local_addr().unwrap();
        let server = serve(&owner, |_| false, |_| {}).unwrap();
        assert!(serve(&owner, |_| false, |_| {}).is_err(), "two modes cannot accept concurrently");
        let mut waiting = TcpStream::connect(address).unwrap();
        waiting.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let until = Instant::now() + Duration::from_secs(1);
        while server.clients.lock().unwrap().is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(server.clients.lock().unwrap().len(), 1);
        drop(server);
        assert_eq!(waiting.read(&mut [0; 1]).unwrap(), 0, "mode exit wakes a waiting connection");
        assert!(std::net::TcpListener::bind(address).is_err(), "the owner remains bound between modes");
        let next = serve(&owner, |_| false, |_| {}).unwrap();
        drop(next);
        drop(owner);
        let until = Instant::now() + Duration::from_secs(1);
        loop {
            if std::net::TcpListener::bind(address).is_ok() { break; }
            assert!(Instant::now() < until, "a stopped server retained its owner");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

}
