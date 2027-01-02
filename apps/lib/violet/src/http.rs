//! HTTPS requests with rustls and the Mozilla roots (webpki-roots): `get`,
//! and `post`/`request` with a body (a full-stack app's backend on Chariot).
//! Connections are kept alive per host and reopened when they fail.
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

// The fake replies would let whoever sets an app's environment answer for the
// servers it trusts, so no program for the phone (musl) can be built with them.
#[cfg(all(feature = "fake-http", target_env = "musl"))]
compile_error!("the `fake-http` feature is for tests on the host, never for the phone");

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// One transfer only. Dropping an unfinished exchange closes its socket.
#[derive(Clone, Default)]
pub struct Transfer(Arc<Progress>);

#[derive(Default)]
struct Progress {
    stopped: AtomicBool,
    received: AtomicUsize,
}

impl Transfer {
    pub fn cancel(&self) { self.0.stopped.store(true, Ordering::Release); }
    pub fn cancelled(&self) -> bool { self.0.stopped.load(Ordering::Acquire) }
    pub fn received(&self) -> usize { self.0.received.load(Ordering::Relaxed) }
    fn check(&self) -> io::Result<()> {
        // Interrupted is retried by read_exact and rustls.
        if self.cancelled() { Err(io::Error::other("transfer cancelled")) } else { Ok(()) }
    }
}

// Violet's shutdown only closes the send direction. For cancellable requests
// check the token below TLS, including when a peer stalls mid-record.
struct Socket(TcpStream, Option<Transfer>);
impl Socket {
    fn run(&mut self, timeout: Duration, mut op: impl FnMut(&mut TcpStream) -> io::Result<usize>) -> io::Result<usize> {
        let Some(token) = &self.1 else { return op(&mut self.0) };
        let start = Instant::now();
        loop {
            token.check()?;
            match op(&mut self.0) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if start.elapsed() >= timeout { return Err(io::ErrorKind::TimedOut.into()); }
                    std::thread::sleep(Duration::from_millis(5));
                }
                result => return result,
            }
        }
    }
}
impl Read for Socket {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.run(READ_TIMEOUT, |s| s.read(buf))?;
        if let Some(t) = &self.1 { t.0.received.fetch_add(n, Ordering::Relaxed); }
        Ok(n)
    }
}
impl Write for Socket {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> { self.run(WRITE_TIMEOUT, |s| s.write(buf)) }
    fn flush(&mut self) -> io::Result<()> { self.0.flush() }
}
type Tls = rustls::StreamOwned<rustls::ClientConnection, Socket>;

/// The largest response body read into memory by default.
const MAX_BODY: usize = 32 << 20;
const MAX_HEADERS: usize = 128;
const MAX_HEADER_LINE: usize = 16 << 10;
const MAX_HEADER_BYTES: usize = 64 << 10;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(15);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn config() -> Arc<rustls::ClientConfig> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
            let c = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .expect("TLS versions")
                .with_root_certificates(roots)
                .with_no_client_auth();
            Arc::new(c)
        })
        .clone()
}

const MAX_POOL_TOTAL: usize = 6;
const MAX_POOL_PER_HOST: usize = 3;
const POOL_IDLE_TTL: Duration = Duration::from_secs(30);

struct PooledTls {
    host: String,
    conn: BufReader<Tls>,
    stored_at: Instant,
}

fn pool() -> &'static Mutex<Vec<PooledTls>> {
    static POOL: OnceLock<Mutex<Vec<PooledTls>>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(Vec::new()))
}

fn take_pooled(host: &str) -> Option<BufReader<Tls>> {
    let mut p = pool().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    p.retain(|e| now.duration_since(e.stored_at) < POOL_IDLE_TTL);
    let idx = p.iter().rposition(|e| e.host == host)?;
    Some(p.remove(idx).conn)
}

fn put_pooled(host: String, conn: BufReader<Tls>) {
    let mut p = pool().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    p.retain(|e| now.duration_since(e.stored_at) < POOL_IDLE_TTL);
    let host_count = p.iter().filter(|e| e.host == host).count();
    if host_count >= MAX_POOL_PER_HOST {
        if let Some(idx) = p.iter().position(|e| e.host == host) {
            p.remove(idx);
        }
    }
    while p.len() >= MAX_POOL_TOTAL {
        p.remove(0);
    }
    p.push(PooledTls { host, conn, stored_at: now });
}

fn split_authority(authority: &str) -> io::Result<(&str, u16)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, after) = rest
            .split_once(']')
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad ipv6 authority"))?;
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad port"))?
        } else if after.is_empty() {
            443
        } else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad authority"));
        };
        return Ok((host, port));
    }
    match authority.rsplit_once(':') {
        Some((h, p)) => Ok((
            h,
            p.parse::<u16>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad port"))?,
        )),
        None => Ok((authority, 443)),
    }
}

/// A caller may bound a request and retain a socket handle for cancellation.
/// The hook runs before TLS or HTTP bytes are written.
pub trait RequestControl {
    fn remaining(&self) -> io::Result<Duration>;
    fn connected(&self, socket: &TcpStream) -> io::Result<()>;
    /// Whether the server may be at this address. Asked before connecting to it.
    fn allows(&self, _: IpAddr) -> bool { true }
}
struct Uncontrolled;
impl RequestControl for Uncontrolled {
    fn remaining(&self) -> io::Result<Duration> { Ok(Duration::MAX) }
    fn connected(&self, _: &TcpStream) -> io::Result<()> { Ok(()) }
}
/// Only servers at addresses the caller accepts (`request_vetted`).
struct Vetted<'a>(&'a dyn Fn(IpAddr) -> bool);
impl RequestControl for Vetted<'_> {
    fn remaining(&self) -> io::Result<Duration> { Ok(Duration::MAX) }
    fn connected(&self, _: &TcpStream) -> io::Result<()> { Ok(()) }
    fn allows(&self, ip: IpAddr) -> bool { (self.0)(ip) }
}
fn connect_controlled(authority: &str, control: &dyn RequestControl) -> io::Result<BufReader<Tls>> {
    control.remaining()?;
    let (host, port) = split_authority(authority)?;
    let mut addrs = (host, port).to_socket_addrs()?;
    let mut last_err = None;
    let mut sock = None;
    for addr in addrs.by_ref() {
        if !control.allows(addr.ip()) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("{host} is at {}, an address this request may not use", addr.ip())));
        }
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT.min(control.remaining()?)) {
            Ok(s) => {
                sock = Some(s);
                break;
            }
            Err(e) => last_err = Some(e),
        }
    }
    let sock = match sock {
        Some(s) => s,
        None => return Err(last_err.unwrap_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "no addresses"))),
    };
    control.connected(&sock)?;
    control.remaining()?;
    // Not every system call is supported; a missing timeout is not fatal.
    let _ = sock.set_read_timeout(Some(READ_TIMEOUT));
    let _ = sock.set_write_timeout(Some(WRITE_TIMEOUT));
    let _ = sock.set_nodelay(true);
    let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let conn = rustls::ClientConnection::new(config(), name).map_err(io::Error::other)?;
    Ok(BufReader::with_capacity(32 << 10, rustls::StreamOwned::new(conn, Socket(sock, None))))
}

fn split(url: &str) -> io::Result<(&str, &str)> {
    let rest = url.strip_prefix("https://").ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "https only"))?;
    Ok(match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    })
}

fn has_ctrl(s: &str) -> bool {
    s.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
}

/// GET a URL with extra headers. The whole body is read.
pub fn get(url: &str, headers: &[(&str, &str)]) -> io::Result<Response> {
    request("GET", url, headers, &[])
}

/// Stream an HTTPS GET response body directly (for large payloads like signed OTA bundles).
/// Returns `(status, content_length, reader)`.
pub fn get_stream(url: &str, headers: &[(&str, &str)]) -> io::Result<(u16, Option<u64>, Box<dyn Read + Send>)> {
    let (status, content_length, _location, reader) = open_stream_once(url, headers, None)?;
    Ok((status, content_length, reader))
}

/// Stream an HTTPS GET response body while following HTTPS redirects and decoding
/// `Transfer-Encoding: chunked` or `Content-Length` framing.
pub fn get_stream_follow(
    url: &str,
    initial_headers: &[(&str, &str)],
    redirect_headers: &[(&str, &str)],
    max_redirects: usize,
) -> io::Result<(u16, Option<u64>, Box<dyn Read + Send>)> {
    stream_follow(url, initial_headers, redirect_headers, max_redirects, None)
}

/// As get_stream_follow, with cooperative cancellation below TLS across
/// redirects and while reading the response body. DNS/connect may finish first.
pub fn get_stream_follow_cancellable(
    url: &str,
    initial_headers: &[(&str, &str)],
    redirect_headers: &[(&str, &str)],
    max_redirects: usize,
    token: &Transfer,
) -> io::Result<(u16, Option<u64>, Box<dyn Read + Send>)> {
    stream_follow(url, initial_headers, redirect_headers, max_redirects, Some(token))
}

fn stream_follow(
    url: &str,
    initial_headers: &[(&str, &str)],
    redirect_headers: &[(&str, &str)],
    max_redirects: usize,
    token: Option<&Transfer>,
) -> io::Result<(u16, Option<u64>, Box<dyn Read + Send>)> {
    let mut cur = url.to_string();
    for hop in 0..=max_redirects {
        let headers = if hop == 0 { initial_headers } else { redirect_headers };
        let (status, content_length, location, reader) = open_stream_controlled(&cur, headers, None, &Uncontrolled, token)?;
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if let Some(loc) = location {
                if hop == max_redirects {
                    return Err(io::Error::other("too many HTTP redirects"));
                }
                if loc.starts_with("https://") {
                    cur = loc;
                    continue;
                }
                if loc.starts_with('/') && !loc.starts_with("//") {
                    let (host, _) = split(&cur)?;
                    cur = format!("https://{host}{loc}");
                    continue;
                }
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsafe HTTP redirect"));
            }
        }
        return Ok((status, content_length, reader));
    }
    Err(io::Error::other("too many HTTP redirects"))
}

/// A single streaming POST. Never follow a redirect or resend the body on a failed connection.
pub fn post_stream(url: &str, headers: &[(&str, &str)], body: &[u8]) -> io::Result<(u16, Box<dyn Read + Send>)> {
    let (status, _, _, reader) = open_stream_once(url, headers, Some(body))?;
    Ok((status, reader))
}

/// A single controlled GET or POST, with no redirect or automatic resend.
pub fn stream_controlled(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8], control: &dyn RequestControl) -> io::Result<(u16, Box<dyn Read + Send>)> {
    let body = match method {
        "GET" if body.is_empty() => None,
        "POST" => Some(body),
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsupported streaming method")),
    };
    let (status, _, _, reader) = open_stream_controlled(url, headers, body, control, None)?;
    Ok((status, reader))
}
fn open_stream_once(url: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> io::Result<(u16, Option<u64>, Option<String>, Box<dyn Read + Send>)> {
    open_stream_controlled(url, headers, body, &Uncontrolled, None)
}
fn open_stream_controlled(url: &str, headers: &[(&str, &str)], body: Option<&[u8]>, control: &dyn RequestControl, token: Option<&Transfer>) -> io::Result<(u16, Option<u64>, Option<String>, Box<dyn Read + Send>)> {
    if has_ctrl(url) || headers.iter().any(|(k, v)| has_ctrl(k) || has_ctrl(v)) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "control character in request"));
    }
    let (host, path) = split(url)?;
    if let Some(t) = token { t.check()?; }
    let mut conn = connect_controlled(host, control)?;
    if let Some(t) = token {
        t.check()?;
        conn.get_mut().sock.0.set_nonblocking(true)?;
        conn.get_mut().sock.1 = Some(t.clone());
    }
    let method = if body.is_some() { "POST" } else { "GET" };
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nAccept-Encoding: identity\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(body) = body {
        let _ = conn.get_mut().sock.0.set_read_timeout(Some(Duration::from_secs(90).min(control.remaining()?)));
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    req.push_str("\r\n");
    conn.get_mut().write_all(req.as_bytes())?;
    if let Some(body) = body {
        conn.get_mut().write_all(body)?;
    }
    conn.get_mut().flush()?;

    let mut line = String::new();
    if read_line_bounded(&mut conn, &mut line, MAX_HEADER_LINE)? == 0 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"));
    }
    let status = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::other(format!("bad status line {line:?}")))?;
    let mut content_length: Option<u64> = None;
    let mut location: Option<String> = None;
    let mut chunked = false;
    let mut total_header_bytes = line.len();
    loop {
        let read = read_line_bounded(&mut conn, &mut line, MAX_HEADER_LINE)?;
        if read == 0 {
            break;
        }
        total_header_bytes += read;
        if total_header_bytes > MAX_HEADER_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "response headers too large"));
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            let key = k.trim();
            if key.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().ok();
            } else if key.eq_ignore_ascii_case("location") {
                location = Some(v.trim().to_string());
            } else if key.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
        }
    }
    let reader: Box<dyn Read + Send> = if chunked {
        Box::new(ChunkedReader { inner: conn, remaining: 0, done: false })
    } else if let Some(len) = content_length {
        Box::new(conn.take(len))
    } else {
        Box::new(conn)
    };
    Ok((status, content_length, location, reader))
}

struct ChunkedReader<R: BufRead> {
    inner: R,
    remaining: usize,
    done: bool,
}

impl<R: BufRead> Read for ChunkedReader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.done || out.is_empty() {
            return Ok(0);
        }
        while self.remaining == 0 {
            let mut line = String::new();
            if read_line_bounded(&mut self.inner, &mut line, MAX_HEADER_LINE)? == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated chunk header"));
            }
            let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or(""), 16).map_err(io::Error::other)?;
            if size == 0 {
                for _ in 0..MAX_HEADERS {
                    if read_line_bounded(&mut self.inner, &mut line, MAX_HEADER_LINE)? == 0 || line.trim_end().is_empty() {
                        break;
                    }
                }
                self.done = true;
                return Ok(0);
            }
            self.remaining = size;
        }
        let want = out.len().min(self.remaining);
        let n = self.inner.read(&mut out[..want])?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated chunk body"));
        }
        self.remaining -= n;
        if self.remaining == 0 {
            let mut crlf = String::new();
            read_line_bounded(&mut self.inner, &mut crlf, 128)?;
        }
        Ok(n)
    }
}

/// POST a body (e.g. JSON with `("Content-Type", "application/json")`).
pub fn post(url: &str, headers: &[(&str, &str)], body: &[u8]) -> io::Result<Response> {
    request("POST", url, headers, body)
}

/// Any method with an optional body. The whole response body is read.
pub fn request(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8]) -> io::Result<Response> {
    request_with_limit(method, url, headers, body, MAX_BODY)
}

/// Any method with an optional body and a caller-specified response body byte limit
/// (enforced on both compressed transfer and gzip-decompressed output).
/// A successful response exceeding this limit returns FileTooLarge.
pub fn request_with_limit(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8], max_body: usize) -> io::Result<Response> {
    request_inner(method, url, headers, body, max_body, matches!(method, "GET" | "HEAD"), None, None)
}

/// Same as `request_with_limit`, for a request that may only go to some addresses:
/// `allow` is asked about each address `url`'s name leads to before anything connects
/// to it, and about the far end of a kept connection before it is used again.
/// A refusal is a `PermissionDenied` error.
pub fn request_vetted(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8], max_body: usize, allow: &dyn Fn(IpAddr) -> bool) -> io::Result<Response> {
    request_inner(method, url, headers, body, max_body, matches!(method, "GET" | "HEAD"), None, Some(allow))
}

/// Same as `request_with_limit`, allowing keep-alive socket reuse & one retry for
/// idempotent POST RPCs (e.g. VioletGlass `/v1/scroll-frame` over HTTPS Tailscale Funnel).
pub fn request_idempotent_with_limit(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8], max_body: usize) -> io::Result<Response> {
    request_inner(method, url, headers, body, max_body, true, None, None)
}

/// The reply `VIOLET_FAKE_HTTP` asks for ("ERR": no network). Only this crate's
/// own tests and host builds with the `fake-http` feature hold it.
#[cfg(any(test, feature = "fake-http"))]
fn fake_reply(fixture: String, max_body: usize) -> io::Result<Response> {
    if fixture == "ERR" {
        return Err(io::Error::new(io::ErrorKind::NotConnected, "offline"));
    }
    let body = fixture.into_bytes();
    if body.len() > max_body {
        return Err(io::Error::new(io::ErrorKind::FileTooLarge, "response is too large"));
    }
    Ok(Response { status: 200, headers: Vec::new(), body })
}

pub fn get_cancellable(url: &str, headers: &[(&str, &str)], limit: usize, token: &Transfer) -> io::Result<Response> {
    token.check()?;
    request_inner("GET", url, headers, &[], limit, true, Some(token), None)
}

fn request_inner(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8], max_body: usize, allow_pool_reuse: bool, token: Option<&Transfer>, allow: Option<&dyn Fn(IpAddr) -> bool>) -> io::Result<Response> {
    if has_ctrl(method) || has_ctrl(url) || headers.iter().any(|(k, v)| has_ctrl(k) || has_ctrl(v)) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "control character in request"));
    }
    #[cfg(any(test, feature = "fake-http"))]
    if let Ok(fixture) = std::env::var("VIOLET_FAKE_HTTP") {
        return fake_reply(fixture, max_body);
    }
    let (host, path) = split(url)?;
    // A kept connection may have been closed by the server: retry once fresh.
    for attempt in 0..2 {
        if let Some(t) = token { t.check()?; }
        let kept = if attempt == 0 && allow_pool_reuse {
            // One whose far end is refused or unknown is dropped: the fresh connection decides.
            take_pooled(host).filter(|c| allow.is_none_or(|ok| c.get_ref().sock.0.peer_addr().is_ok_and(|a| ok(a.ip()))))
        } else {
            None
        };
        let fresh = kept.is_none();
        let mut conn = match kept {
            Some(c) => c,
            None => match allow {
                Some(ok) => connect_controlled(host, &Vetted(ok))?,
                None => connect_controlled(host, &Uncontrolled)?,
            },
        };
        if let Some(t) = token {
            t.check()?;
            conn.get_mut().sock.0.set_nonblocking(true)?;
            conn.get_mut().sock.1 = Some(t.clone());
        }
        let result = exchange(&mut conn, method, host, path, headers, body, max_body);
        if let Some(t) = token {
            t.check()?;
            conn.get_mut().sock.1 = None;
            if result.is_ok() { conn.get_mut().sock.0.set_nonblocking(false)?; }
        }
        match result {
            Ok((response, reusable)) => {
                if reusable {
                    put_pooled(host.to_string(), conn);
                }
                return Ok(response);
            }
            // A new connection cannot make the same response fit.
            Err(e) if fresh || e.kind() == io::ErrorKind::FileTooLarge => return Err(e),
            Err(_) => continue,
        }
    }
    Err(io::Error::other("unreachable"))
}

fn read_line_bounded<R: BufRead>(reader: &mut R, out: &mut String, limit: usize) -> io::Result<usize> {
    out.clear();
    let mut raw = Vec::new();
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if raw.len() + take > limit {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "header line too long"));
            }
            raw.extend_from_slice(&buf[..take]);
            reader.consume(take);
            break;
        }
        let take = buf.len();
        if raw.len() + take > limit {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "header line too long"));
        }
        raw.extend_from_slice(buf);
        reader.consume(take);
    }
    let n = raw.len();
    *out = String::from_utf8_lossy(&raw).into_owned();
    Ok(n)
}

fn exchange<S: Read + Write>(conn: &mut BufReader<S>, method: &str, host: &str, path: &str, headers: &[(&str, &str)], body: &[u8], max_body: usize) -> io::Result<(Response, bool)> {
    let req = request_head(method, host, path, headers, body.len());
    // One write: the runtime's writev on a full send ring is the slow path.
    let mut out = req.into_bytes();
    out.extend_from_slice(body);
    conn.get_mut().write_all(&out)?;
    conn.get_mut().flush()?;

    let mut line = String::new();
    if read_line_bounded(conn, &mut line, MAX_HEADER_LINE)? == 0 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"));
    }
    let status = line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or_else(|| io::Error::other(format!("bad status line {line:?}")))?;
    let mut headers = Vec::new();
    let mut total_header_bytes = line.len();
    loop {
        let read = read_line_bounded(conn, &mut line, MAX_HEADER_LINE)?;
        if read == 0 {
            break;
        }
        total_header_bytes += read;
        if total_header_bytes > MAX_HEADER_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "response headers too large"));
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if headers.len() >= MAX_HEADERS {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "too many response headers"));
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let find = |name: &str| headers.iter().find(|(k, _): &&(String, String)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone());
    let close = find("connection").is_some_and(|v| v.eq_ignore_ascii_case("close"));
    let mut body = Vec::new();
    let reusable;
    // A large error page says nothing about the size of the requested data.
    let too_large = || {
        if (200..300).contains(&status) {
            io::Error::new(io::ErrorKind::FileTooLarge, "response is too large")
        } else {
            io::Error::other("response is too large")
        }
    };
    // A HEAD response, or 204/304, has no body whatever its headers say.
    if method == "HEAD" || status == 204 || status == 304 {
        return Ok((Response { status, headers, body }, !close));
    }
    if find("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
        loop {
            if read_line_bounded(conn, &mut line, MAX_HEADER_LINE)? == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated chunk header"));
            }
            let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or(""), 16).map_err(io::Error::other)?;
            if size == 0 {
                // Trailer fields, if any, end with an empty line.
                for _ in 0..MAX_HEADERS {
                    if read_line_bounded(conn, &mut line, MAX_HEADER_LINE)? == 0 || line.trim_end().is_empty() {
                        break;
                    }
                }
                break;
            }
            if size > max_body.saturating_sub(body.len()) {
                return Err(too_large());
            }
            let at = body.len();
            body.resize(at + size, 0);
            conn.read_exact(&mut body[at..])?;
            read_line_bounded(conn, &mut line, 128)?;
        }
        reusable = !close;
    } else if let Some(raw_len) = find("content-length") {
        let n = raw_len
            .trim()
            .parse::<usize>()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid content-length"))?;
        if n > max_body {
            return Err(too_large());
        }
        body.resize(n, 0);
        conn.read_exact(&mut body)?;
        reusable = !close;
    } else {
        // Until the server closes the connection. Only TLS's own close
        // (close_notify) says the body is whole: anyone on the way can end the
        // TCP connection. Servers that skip it do state a length or use chunks.
        conn.take(max_body as u64 + 1).read_to_end(&mut body).map_err(|e| match e.kind() {
            io::ErrorKind::UnexpectedEof => io::Error::new(e.kind(), "the reply was cut off: the connection ended without a TLS close"),
            _ => e,
        })?;
        if body.len() > max_body {
            return Err(too_large());
        }
        reusable = false;
    }
    if !body.is_empty() && find("content-encoding").as_deref().is_some_and(is_gzip_encoding) {
        body = gunzip_with_limit(&body, max_body).map_err(|e| {
            if e.kind() == io::ErrorKind::FileTooLarge { too_large() } else { e }
        })?;
    }
    Ok((Response { status, headers, body }, reusable))
}

fn is_gzip_encoding(value: &str) -> bool {
    value.split(',').any(|part| matches!(part.trim().to_ascii_lowercase().as_str(), "gzip" | "x-gzip"))
}

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc = CRC32_TABLE[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    !crc
}

/// Decompress an RFC 1952 gzip stream, enforcing `limit` and trailer CRC32/ISIZE.
pub fn gunzip_with_limit(src: &[u8], limit: usize) -> io::Result<Vec<u8>> {
    if src.len() < 18 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "gzip response too short"));
    }
    if src[0] != 0x1f || src[1] != 0x8b || src[2] != 0x08 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid gzip header"));
    }
    let flags = src[3];
    if flags & 0xe0 != 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported gzip flags"));
    }
    let mut pos = 10usize;
    let end = src.len() - 8;
    if flags & 0x04 != 0 {
        if pos + 2 > end {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "truncated gzip extra field"));
        }
        let xlen = u16::from_le_bytes([src[pos], src[pos + 1]]) as usize;
        pos += 2;
        if pos + xlen > end {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "truncated gzip extra data"));
        }
        pos += xlen;
    }
    if flags & 0x08 != 0 {
        let nul = src[pos..end]
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "unterminated gzip filename"))?;
        pos += nul + 1;
    }
    if flags & 0x10 != 0 {
        let nul = src[pos..end]
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "unterminated gzip comment"))?;
        pos += nul + 1;
    }
    if flags & 0x02 != 0 {
        if pos + 2 > end {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "truncated gzip header crc"));
        }
        let expected_hcrc = u16::from_le_bytes([src[pos], src[pos + 1]]);
        if (crc32(&src[..pos]) as u16) != expected_hcrc {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "gzip header crc mismatch"));
        }
        pos += 2;
    }
    let out = miniz_oxide::inflate::decompress_to_vec_with_limit(&src[pos..end], limit).map_err(|e| {
        if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput {
            io::Error::new(io::ErrorKind::FileTooLarge, format!("gzip response exceeds {limit} byte limit"))
        } else {
            io::Error::new(io::ErrorKind::InvalidData, format!("gzip inflate failed: {:?}", e.status))
        }
    })?;
    let expected_crc = u32::from_le_bytes([src[end], src[end + 1], src[end + 2], src[end + 3]]);
    let expected_isize = u32::from_le_bytes([src[end + 4], src[end + 5], src[end + 6], src[end + 7]]);
    if crc32(&out) != expected_crc {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "gzip crc32 mismatch"));
    }
    if (out.len() as u32) != expected_isize {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "gzip isize mismatch"));
    }
    Ok(out)
}

/// Decompress a zlib-wrapped DEFLATE stream (RFC 1950, e.g. PNG IDAT) enforcing `limit`.
pub fn inflate_zlib_with_limit(src: &[u8], limit: usize) -> io::Result<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(src, limit).map_err(|e| {
        let msg = if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput {
            format!("zlib payload exceeds {limit} byte limit")
        } else {
            format!("zlib inflate failed: {:?}", e.status)
        };
        io::Error::new(io::ErrorKind::InvalidData, msg)
    })
}

/// The same a part at a time, `each` between two of them: for whoever unpacks beside something that moves (shop/pics.rs `gives_way`). All of it has to be exactly `size` long.
pub fn inflate_zlib_in_parts(src: &[u8], size: usize, mut each: impl FnMut()) -> io::Result<Vec<u8>> {
    use miniz_oxide::inflate::{core::{decompress, inflate_flags as flags, DecompressorOxide}, TINFLStatus as Is};
    const PART: usize = 48 * 1024;
    let (mut out, mut state) = (vec![0u8; size], Box::<DecompressorOxide>::default());
    let (mut read, mut made) = (0, 0);
    loop {
        let to = (made + PART).min(size);
        let (is, took, gave) = decompress(&mut state, &src[read..], &mut out[..to], made, flags::TINFL_FLAG_PARSE_ZLIB_HEADER | flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF);
        (read, made) = (read + took, made + gave);
        match is {
            Is::Done if made == size => return Ok(out),
            Is::HasMoreOutput if to < size => each(),
            is => return Err(io::Error::new(io::ErrorKind::InvalidData, format!("zlib inflate failed: {is:?}"))),
        }
    }
}

#[cfg(test)]
fn gunzip(src: &[u8]) -> io::Result<Vec<u8>> {
    gunzip_with_limit(src, MAX_BODY)
}

fn request_head(method: &str, host: &str, path: &str, headers: &[(&str, &str)], body_len: usize) -> String {
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\n");
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("user-agent")) {
        req.push_str("User-Agent: VioletOS\r\n");
    }
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("accept")) {
        req.push_str("Accept: */*\r\n");
    }
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("accept-encoding")) {
        req.push_str("Accept-Encoding: gzip\r\n");
    }
    if body_len > 0 || !matches!(method, "GET" | "HEAD" | "DELETE") {
        req.push_str(&format!("Content-Length: {body_len}\r\n"));
    }
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopped_control_refuses_request_before_resolving_or_connecting() {
        struct Stopped;
        impl RequestControl for Stopped {
            fn remaining(&self) -> io::Result<Duration> { Err(io::Error::new(io::ErrorKind::Interrupted, "stopped")) }
            fn connected(&self, _: &TcpStream) -> io::Result<()> { panic!("must not connect") }
        }
        let error = connect_controlled("unused.invalid", &Stopped).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn cancellation_closes_a_stalled_tls_exchange() {
        check_cancel(|url, token| get_cancellable(&url, &[], 1024, &token).map(|_| ()));
    }

    #[test]
    fn cancellation_closes_a_stalled_streaming_get() {
        check_cancel(|url, token| get_stream_follow_cancellable(&url, &[], &[], 5, &token).map(|_| ()));
    }

    fn check_cancel(get: impl FnOnce(String, Transfer) -> io::Result<()> + Send + 'static) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("https://{}/tile", listener.local_addr().unwrap());
        let token = Transfer::default();
        let request = token.clone();
        let task = std::thread::spawn(move || get(url, request));
        let (mut peer, _) = listener.accept().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut buf = [0; 4096];
        assert!(peer.read(&mut buf).unwrap() > 0);
        token.cancel();
        while peer.read(&mut buf).unwrap() > 0 {}
        assert_eq!(task.join().unwrap().err().unwrap().to_string(), "transfer cancelled");
    }

    #[test]
    fn fake_replies_answer_tests_within_the_limit() {
        let r = fake_reply("{\"ok\":true}".into(), 64).unwrap();
        assert_eq!((r.status, r.text().as_str()), (200, "{\"ok\":true}"));
        assert_eq!(fake_reply("ERR".into(), 64).err().unwrap().kind(), io::ErrorKind::NotConnected);
        assert_eq!(fake_reply("too long".into(), 4).err().unwrap().kind(), io::ErrorKind::FileTooLarge);
    }

    #[test]
    fn post_carries_its_length() {
        let h = request_head("POST", "x.apps.chariots.sh", "/posts", &[("Content-Type", "application/json")], 11);
        assert!(h.starts_with("POST /posts HTTP/1.1\r\nHost: x.apps.chariots.sh\r\n"));
        assert!(h.contains("Content-Length: 11\r\nContent-Type: application/json\r\n\r\n"));
    }

    #[test]
    fn get_has_no_length() {
        assert!(!request_head("GET", "h", "/", &[], 0).contains("Content-Length"));
        assert!(request_head("POST", "h", "/", &[], 0).contains("Content-Length: 0"));
    }

    #[test]
    fn request_head_adds_accept_encoding_gzip_unless_overridden() {
        let default_req = request_head("GET", "en.m.wikipedia.org", "/", &[], 0);
        assert!(default_req.contains("Accept-Encoding: gzip\r\n"));

        let custom_req = request_head("GET", "en.m.wikipedia.org", "/", &[("accept-encoding", "identity")], 0);
        assert!(!custom_req.contains("Accept-Encoding: gzip"));
        assert!(custom_req.contains("accept-encoding: identity\r\n"));
    }

    fn make_gzip(payload: &[u8], extra: Option<&[u8]>, name: Option<&[u8]>, comment: Option<&[u8]>, hcrc: bool) -> Vec<u8> {
        let mut flags = 0u8;
        if extra.is_some() {
            flags |= 0x04;
        }
        if name.is_some() {
            flags |= 0x08;
        }
        if comment.is_some() {
            flags |= 0x10;
        }
        if hcrc {
            flags |= 0x02;
        }
        let mut out = vec![0x1f, 0x8b, 0x08, flags, 0, 0, 0, 0, 0, 0xff];
        if let Some(ex) = extra {
            out.extend_from_slice(&(ex.len() as u16).to_le_bytes());
            out.extend_from_slice(ex);
        }
        if let Some(n) = name {
            out.extend_from_slice(n);
            out.push(0);
        }
        if let Some(c) = comment {
            out.extend_from_slice(c);
            out.push(0);
        }
        if hcrc {
            let hc = crc32(&out) as u16;
            out.extend_from_slice(&hc.to_le_bytes());
        }
        out.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(payload, 6));
        out.extend_from_slice(&crc32(payload).to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out
    }

    #[test]
    fn gunzip_decodes_minimal_and_optional_header_fields() {
        let sample = b"<!doctype html><html><body>Ladybird on VioletOS!</body></html>".repeat(12);
        let minimal = make_gzip(&sample, None, None, None, false);
        assert_eq!(gunzip(&minimal).unwrap(), sample);

        let full = make_gzip(&sample, Some(b"EX"), Some(b"page.html"), Some(b"ok"), true);
        assert_eq!(gunzip(&full).unwrap(), sample);

        let empty = make_gzip(&[], None, None, None, false);
        assert_eq!(gunzip(&empty).unwrap(), b"");
    }

    #[test]
    fn gunzip_rejects_corrupt_streams() {
        assert!(gunzip(b"not gzip").is_err());
        let mut bad_magic = make_gzip(b"hello", None, None, None, false);
        bad_magic[0] = 0x00;
        assert!(gunzip(&bad_magic).is_err());

        let mut bad_crc = make_gzip(b"hello", None, None, None, false);
        let len = bad_crc.len();
        bad_crc[len - 8] ^= 0xff;
        assert_eq!(gunzip(&bad_crc).unwrap_err().kind(), io::ErrorKind::InvalidData);

        let mut bad_isize = make_gzip(b"hello", None, None, None, false);
        let len = bad_isize.len();
        bad_isize[len - 1] ^= 0x01;
        assert!(gunzip(&bad_isize).is_err());
    }

    #[test]
    fn gunzip_and_zlib_enforce_output_limit() {
        let bomb = vec![0u8; 64 * 1024];
        let gz = make_gzip(&bomb, None, None, None, false);
        assert!(gz.len() < 1024);
        let gz_err = gunzip_with_limit(&gz, 4096).unwrap_err();
        assert_eq!(gz_err.kind(), io::ErrorKind::FileTooLarge);
        assert!(gz_err.to_string().len() < 128, "error string must stay short, got {} bytes", gz_err.to_string().len());
        assert!(gz_err.to_string().contains("exceeds 4096 byte limit"));
        assert_eq!(gunzip_with_limit(&gz, 64 * 1024).unwrap().len(), 64 * 1024);

        let zl = miniz_oxide::deflate::compress_to_vec_zlib(&bomb, 6);
        let zl_err = inflate_zlib_with_limit(&zl, 4096).unwrap_err();
        assert!(zl_err.to_string().len() < 128, "error string must stay short, got {} bytes", zl_err.to_string().len());
        assert!(zl_err.to_string().contains("exceeds 4096 byte limit"));
        assert_eq!(inflate_zlib_with_limit(&zl, 64 * 1024).unwrap().len(), 64 * 1024);
    }

    #[test]
    fn request_head_does_not_duplicate_caller_ua_or_accept() {
        let req = request_head(
            "GET",
            "example.com",
            "/",
            &[("User-Agent", "Ladybird"), ("Accept", "text/html")],
            0,
        );
        assert_eq!(req.matches("User-Agent:").count(), 1);
        assert_eq!(req.matches("Accept:").count(), 1);
        assert!(req.contains("User-Agent: Ladybird\r\n"));
        assert!(req.contains("Accept: text/html\r\n"));
        assert!(req.contains("Accept-Encoding: gzip\r\n"));
    }

    /// A connection that answers `reply`, then ends as rustls reports it: a
    /// proper TLS close reads as the end, a bare TCP close as `UnexpectedEof`.
    struct Server {
        reply: io::Cursor<Vec<u8>>,
        closes: bool,
    }
    impl Read for Server {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            match self.reply.read(out)? {
                0 if !self.closes && !out.is_empty() => Err(io::ErrorKind::UnexpectedEof.into()),
                n => Ok(n),
            }
        }
    }
    impl Write for Server {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn answer(reply: &[u8], closes: bool, limit: usize) -> io::Result<Vec<u8>> {
        let mut conn = BufReader::new(Server { reply: io::Cursor::new(reply.to_vec()), closes });
        exchange(&mut conn, "GET", "h", "/", &[], &[], limit).map(|(r, _)| r.body)
    }

    #[test]
    fn a_reply_without_a_length_needs_a_proper_tls_close() {
        let page = b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n<p>Pay 100";
        assert_eq!(answer(page, true, 64).unwrap(), b"<p>Pay 100");
        let cut = answer(page, false, 64).unwrap_err();
        assert_eq!(cut.kind(), io::ErrorKind::UnexpectedEof);
        assert!(cut.to_string().contains("cut off"), "{cut}");
        assert!(answer(page, true, 4).is_err(), "still held to the limit");
        // Nor does the end of the headers alone pass for an empty page.
        assert!(answer(b"HTTP/1.1 200 OK\r\n\r\n", false, 64).is_err());
        assert_eq!(answer(b"HTTP/1.1 200 OK\r\n\r\n", true, 64).unwrap(), b"");
    }

    #[test]
    fn body_limits_are_distinct_from_broken_transfers() {
        for reply in [
            &b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello"[..],
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nhel\r\n2\r\nlo\r\n0\r\n\r\n",
            b"HTTP/1.1 200 OK\r\n\r\nhello",
        ] {
            assert_eq!(answer(reply, true, 4).unwrap_err().kind(), io::ErrorKind::FileTooLarge);
            assert_eq!(answer(reply, true, 5).unwrap(), b"hello");
        }
        let gz = make_gzip(&[0; 4096], None, None, None, false);
        let mut reply = format!("HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n", gz.len()).into_bytes();
        reply.extend(gz);
        assert!(reply.len() < 1024);
        assert_eq!(answer(&reply, true, 1024).unwrap_err().kind(), io::ErrorKind::FileTooLarge);
        let busy = b"HTTP/1.1 503 Busy\r\nContent-Length: 5\r\n\r\nlater";
        assert_ne!(answer(busy, true, 4).unwrap_err().kind(), io::ErrorKind::FileTooLarge);
        let cut = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhel";
        assert_eq!(answer(cut, true, 5).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn a_reply_that_says_where_it_ends_needs_no_tls_close() {
        // Google, YouTube, Instagram, sqlite.org and others close this way.
        for closes in [true, false] {
            assert_eq!(answer(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello", closes, 64).unwrap(), b"hello");
            assert_eq!(answer(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n", closes, 64).unwrap(), b"hello");
            assert!(answer(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhello", closes, 64).is_err());
            assert!(answer(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n", closes, 64).is_err());
        }
    }

    #[test]
    fn a_vetted_request_never_connects_to_a_refused_address() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let url = format!("https://localhost:{}/", server.local_addr().unwrap().port());
        let asked = std::cell::Cell::new(0);
        let refuse = |ip: IpAddr| {
            asked.set(asked.get() + 1);
            !ip.is_loopback()
        };
        let err = request_vetted("GET", &url, &[], &[], 64, &refuse).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(asked.get(), 1);
        assert_eq!(server.accept().unwrap_err().kind(), io::ErrorKind::WouldBlock, "nothing connected");
    }

    #[test]
    fn chunked_reader_decodes_multi_chunk_body() {
        let raw = b"5\r\nhello\r\n6;ext=1\r\n world\r\n0\r\nX-Trailer: ok\r\n\r\n";
        let mut r = ChunkedReader { inner: std::io::Cursor::new(&raw[..]), remaining: 0, done: false };
        let mut out = Vec::new();
        r.read_to_end(&mut out).unwrap();
        assert_eq!(out, b"hello world");
    }
}
