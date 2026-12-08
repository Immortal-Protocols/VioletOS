//! HTTPS requests with rustls and the Mozilla roots (webpki-roots): `get`,
//! and `post`/`request` with a body (a full-stack app's backend on Chariot).
//! Connections are kept alive per host and reopened when they fail.
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

type Tls = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

/// The largest response body read into memory.
const MAX_BODY: usize = 32 << 20;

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

fn pool() -> &'static Mutex<HashMap<String, BufReader<Tls>>> {
    static POOL: OnceLock<Mutex<HashMap<String, BufReader<Tls>>>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(HashMap::new()))
}

fn connect(authority: &str) -> io::Result<BufReader<Tls>> {
    // "host" or "host:port".
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad port"))?),
        None => (authority, 443),
    };
    let sock = TcpStream::connect((host, port))?;
    // Not every system call is supported; a missing timeout is not fatal.
    let _ = sock.set_read_timeout(Some(Duration::from_secs(30)));
    let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let conn = rustls::ClientConnection::new(config(), name).map_err(io::Error::other)?;
    Ok(BufReader::with_capacity(32 << 10, rustls::StreamOwned::new(conn, sock)))
}

fn split(url: &str) -> io::Result<(&str, &str)> {
    let rest = url.strip_prefix("https://").ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "https only"))?;
    Ok(match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    })
}

/// GET a URL with extra headers. The whole body is read.
pub fn get(url: &str, headers: &[(&str, &str)]) -> io::Result<Response> {
    request("GET", url, headers, &[])
}

/// POST a body (e.g. JSON with `("Content-Type", "application/json")`).
pub fn post(url: &str, headers: &[(&str, &str)], body: &[u8]) -> io::Result<Response> {
    request("POST", url, headers, body)
}

/// Any method with an optional body. The whole response body is read.
pub fn request(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8]) -> io::Result<Response> {
    if let Ok(fixture) = std::env::var("VIOLET_FAKE_HTTP") {
        if fixture == "ERR" {
            return Err(io::Error::new(io::ErrorKind::NotConnected, "offline"));
        }
        return Ok(Response { status: 200, headers: Vec::new(), body: fixture.into_bytes() });
    }
    let (host, path) = split(url)?;
    // A kept connection may have been closed by the server: retry once fresh.
    for attempt in 0..2 {
        // Only replay read-only requests. A lost reply to a POST may
        // follow a committed write, so give writes a fresh connection.
        let kept = if attempt == 0 && matches!(method, "GET" | "HEAD") {
            pool().lock().unwrap().remove(host)
        } else {
            None
        };
        let fresh = kept.is_none();
        let mut conn = match kept {
            Some(c) => c,
            None => connect(host)?,
        };
        match exchange(&mut conn, method, host, path, headers, body) {
            Ok((response, reusable)) => {
                if reusable {
                    pool().lock().unwrap().insert(host.to_string(), conn);
                }
                return Ok(response);
            }
            Err(e) if fresh => return Err(e),
            Err(_) => continue,
        }
    }
    Err(io::Error::other("unreachable"))
}

fn exchange(conn: &mut BufReader<Tls>, method: &str, host: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> io::Result<(Response, bool)> {
    let req = request_head(method, host, path, headers, body.len());
    // One write: the runtime's writev on a full send ring is the slow path.
    let mut out = req.into_bytes();
    out.extend_from_slice(body);
    conn.get_mut().write_all(&out)?;
    conn.get_mut().flush()?;

    let mut line = String::new();
    if conn.read_line(&mut line)? == 0 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"));
    }
    let status = line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or_else(|| io::Error::other(format!("bad status line {line:?}")))?;
    let mut headers = Vec::new();
    loop {
        line.clear();
        conn.read_line(&mut line)?;
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let find = |name: &str| headers.iter().find(|(k, _): &&(String, String)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone());
    let close = find("connection").is_some_and(|v| v.eq_ignore_ascii_case("close"));
    let mut body = Vec::new();
    let reusable;
    // A HEAD response, or 204/304, has no body whatever its headers say.
    if method == "HEAD" || status == 204 || status == 304 {
        return Ok((Response { status, headers, body }, !close));
    }
    if let Some(n) = find("content-length").and_then(|v| v.parse::<usize>().ok()) {
        if n > MAX_BODY {
            return Err(io::Error::other(format!("response of {n} bytes is too large")));
        }
        body.resize(n, 0);
        conn.read_exact(&mut body)?;
        reusable = !close;
    } else if find("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
        loop {
            line.clear();
            conn.read_line(&mut line)?;
            let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or("0"), 16).map_err(io::Error::other)?;
            if size == 0 {
                // Trailer fields, if any, end with an empty line.
                loop {
                    line.clear();
                    if conn.read_line(&mut line)? == 0 || line.trim_end().is_empty() {
                        break;
                    }
                }
                break;
            }
            if size > MAX_BODY - body.len() {
                return Err(io::Error::other("response is too large"));
            }
            let at = body.len();
            body.resize(at + size, 0);
            conn.read_exact(&mut body[at..])?;
            line.clear();
            conn.read_line(&mut line)?;
        }
        reusable = !close;
    } else {
        // Until the server closes the connection; TLS close_notify may be missing.
        match conn.take(MAX_BODY as u64 + 1).read_to_end(&mut body) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof && !body.is_empty() => {}
            Err(e) => return Err(e),
        }
        if body.len() > MAX_BODY {
            return Err(io::Error::other("response is too large"));
        }
        reusable = false;
    }
    if !body.is_empty() && find("content-encoding").as_deref().is_some_and(is_gzip_encoding) {
        body = gunzip(&body)?;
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

/// Decompress an RFC 1952 gzip stream, enforcing `MAX_BODY` and trailer CRC32/ISIZE.
fn gunzip(src: &[u8]) -> io::Result<Vec<u8>> {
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
    let out = miniz_oxide::inflate::decompress_to_vec_with_limit(&src[pos..end], MAX_BODY)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("gzip inflate failed: {e:?}")))?;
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

fn request_head(method: &str, host: &str, path: &str, headers: &[(&str, &str)], body_len: usize) -> String {
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: VioletOS\r\nAccept: */*\r\n");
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
        assert!(gunzip(&bad_crc).is_err());

        let mut bad_isize = make_gzip(b"hello", None, None, None, false);
        let len = bad_isize.len();
        bad_isize[len - 1] ^= 0x01;
        assert!(gunzip(&bad_isize).is_err());
    }
}
