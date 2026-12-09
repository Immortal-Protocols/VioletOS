//! Streaming HTTPS download of a system update feed or bundle, read piece by
//! piece so a bundle of tens of megabytes never sits in memory whole.
//!
//! Trust: the Mozilla roots (webpki-roots), plus, only in an image built with
//! VIOLET_UPDATE_TEST_ROOT (the DER of a test CA, in hex), that one extra
//! root, for local/QEMU test servers. TLS protects the download; what
//! decides whether the phone boots it is the bundle's own signature, which
//! the supervisor checks (system/package-manager/ota.rs).
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

type Tls = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

/// The largest bundle accepted: up to 128 MiB (Fogona daily boot.img is ~76 MiB
/// inside a 96 MiB UFS boot partition; QEMU slots are 64 MiB; Ellis slots are 16 MiB).
pub const MAX_BUNDLE: u64 = 128 << 20;
/// Maximum size of a signed feed JSON document.
pub const MAX_FEED: u64 = 64 << 10;
const MAX_REDIRECTS: usize = 3;

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

pub fn client_config_with_extra_root(extra_der: Option<&[u8]>) -> io::Result<Arc<rustls::ClientConfig>> {
    let mut roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    if let Some(der) = extra_der {
        roots.add(rustls::pki_types::CertificateDer::from(der.to_vec())).map_err(io::Error::other)?;
    }
    let c = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(c))
}

fn config() -> io::Result<Arc<rustls::ClientConfig>> {
    let extra = match option_env!("VIOLET_UPDATE_TEST_ROOT") {
        Some(hex) => Some(unhex(hex).ok_or_else(|| io::Error::other("VIOLET_UPDATE_TEST_ROOT is not hex"))?),
        None => None,
    };
    client_config_with_extra_root(extra.as_deref())
}

/// True when `err` looks like a TLS certificate time validity failure (e.g.
/// phone wall clock still at build time before SNTP sync).
pub fn is_tls_time_error(err: &io::Error) -> bool {
    let msg = err.to_string().to_ascii_lowercase();
    msg.contains("notvalidyet")
        || msg.contains("not valid yet")
        || msg.contains("expired")
        || (msg.contains("certificate") && msg.contains("time"))
}

/// "https://host[:port][/path[?query]]" as (host, port, path).
/// Supports bracketed IPv6 literals (returning unbracketed host) and query strings.
pub fn split(url: &str) -> io::Result<(&str, u16, &str)> {
    let rest = url.strip_prefix("https://").ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "https only"))?;
    if rest.contains(['\r', '\n', ' ', '\t']) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad URL"));
    }
    let split_at = rest.find(['/', '?']);
    let (authority, path) = match split_at {
        Some(i) if rest.as_bytes()[i] == b'/' => (&rest[..i], &rest[i..]),
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = if let Some(after_open) = authority.strip_prefix('[') {
        let close = after_open.find(']').ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad IPv6 host"))?;
        let h = &after_open[..close];
        if h.is_empty() || !h.contains(':') {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad IPv6 host"));
        }
        let tail = &after_open[close + 1..];
        let p = if tail.is_empty() {
            443
        } else if let Some(ps) = tail.strip_prefix(':') {
            ps.parse().map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad port"))?
        } else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad URL"));
        };
        (h, p)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad port"))?),
            None => (authority, 443),
        }
    };
    if host.is_empty() || host.contains(['[', ']']) || (host.contains(':') && !authority.starts_with('[')) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad URL"));
    }
    Ok((host, port, path))
}

fn format_host_header(host: &str, port: u16) -> String {
    let h = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    if port == 443 { h } else { format!("{h}:{port}") }
}

fn resolve_redirect(base_host: &str, base_port: u16, location: &str) -> io::Result<String> {
    let loc = location.trim();
    if loc.starts_with("https://") {
        let _ = split(loc)?;
        Ok(loc.to_string())
    } else if loc.starts_with('/') && !loc.starts_with("//") {
        let url = format!("https://{}{loc}", format_host_header(base_host, base_port));
        let _ = split(&url)?;
        Ok(url)
    } else {
        Err(io::Error::new(io::ErrorKind::InvalidInput, "redirect must use https"))
    }
}

enum Head {
    Ok { body: BufReader<Tls>, length: Option<u64> },
    Redirect(String),
}

fn exchange_head(sock: TcpStream, host: &str, port: u16, path: &str, cfg: Arc<rustls::ClientConfig>) -> io::Result<Head> {
    let _ = sock.set_read_timeout(Some(Duration::from_secs(30)));
    let name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let conn = rustls::ClientConnection::new(cfg, name).map_err(io::Error::other)?;
    let mut body = BufReader::with_capacity(32 << 10, rustls::StreamOwned::new(conn, sock));
    let req_path = if path.starts_with('?') { format!("/{path}") } else { path.to_string() };
    let host_hdr = format_host_header(host, port);
    let request = format!(
        "GET {req_path} HTTP/1.1\r\nHost: {host_hdr}\r\nUser-Agent: VioletOS\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    body.get_mut().write_all(request.as_bytes())?;
    body.get_mut().flush()?;
    let mut line = String::new();
    body.read_line(&mut line)?;
    let status: u16 = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::other("bad status line"))?;
    let mut length = None;
    let mut location = None;
    loop {
        line.clear();
        if body.read_line(&mut line)? == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "headers cut off"));
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            let k = k.trim();
            if k.eq_ignore_ascii_case("content-length") {
                length = v.trim().parse::<u64>().ok();
            } else if k.eq_ignore_ascii_case("location") {
                location = Some(v.trim().to_string());
            }
        }
    }
    if matches!(status, 301 | 302 | 307 | 308) {
        let loc = location.ok_or_else(|| io::Error::other("redirect without location"))?;
        return Ok(Head::Redirect(resolve_redirect(host, port, &loc)?));
    }
    if status != 200 {
        return Err(io::Error::other(format!("the server answered {status}")));
    }
    Ok(Head::Ok { body, length })
}

pub struct Download {
    body: BufReader<Tls>,
    pub length: u64,
    pub done: u64,
}

impl Download {
    /// GET `url` (following up to 3 HTTPS-only redirects) and read the status and headers.
    pub fn open(url: &str) -> io::Result<Download> {
        Download::open_with_config(url, config()?, MAX_BUNDLE)
    }

    pub fn open_with_config(url: &str, cfg: Arc<rustls::ClientConfig>, max_bytes: u64) -> io::Result<Download> {
        let mut current = url.to_string();
        for _ in 0..=MAX_REDIRECTS {
            let (host, port, path) = split(&current)?;
            let sock = TcpStream::connect((host, port))?;
            match exchange_head(sock, host, port, path, cfg.clone())? {
                Head::Ok { body, length } => {
                    let length = length.ok_or_else(|| io::Error::other("no content length"))?;
                    if length > max_bytes {
                        return Err(io::Error::other("the bundle is too large"));
                    }
                    return Ok(Download { body, length, done: 0 });
                }
                Head::Redirect(next) => {
                    current = next;
                }
            }
        }
        Err(io::Error::other("too many redirects"))
    }

    /// The same over a connection already made (tests reach a local server; Settings' connection
    /// test, nettest.rs, times the connection itself before the page is asked for).
    pub fn over(sock: TcpStream, host: &str, path: &str) -> io::Result<Download> {
        Download::over_with_config(sock, host, path, config()?, MAX_BUNDLE)
    }

    pub fn over_with_config(
        sock: TcpStream,
        host: &str,
        path: &str,
        cfg: Arc<rustls::ClientConfig>,
        max_bytes: u64,
    ) -> io::Result<Download> {
        match exchange_head(sock, host, 443, path, cfg)? {
            Head::Ok { body, length } => {
                let length = length.ok_or_else(|| io::Error::other("no content length"))?;
                if length > max_bytes {
                    return Err(io::Error::other("the bundle is too large"));
                }
                Ok(Download { body, length, done: 0 })
            }
            Head::Redirect(_) => Err(io::Error::other("unexpected redirect")),
        }
    }

    /// Fill `buf` from the body, or less at its end. Ok(0) once it is all read.
    pub fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let want = buf.len().min((self.length - self.done) as usize);
        let mut got = 0;
        while got < want {
            let n = self.body.read(&mut buf[got..want])?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "download cut off"));
            }
            got += n;
        }
        self.done += got as u64;
        Ok(got)
    }
}

/// Fetch a small HTTPS document (such as a signed update feed JSON) into memory,
/// capped at `MAX_FEED`.
pub fn fetch_small(url: &str) -> io::Result<Vec<u8>> {
    fetch_small_with_config(url, config()?, MAX_FEED)
}

pub fn fetch_small_with_config(url: &str, cfg: Arc<rustls::ClientConfig>, max_bytes: u64) -> io::Result<Vec<u8>> {
    let mut current = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let (host, port, path) = split(&current)?;
        let sock = TcpStream::connect((host, port))?;
        match exchange_head(sock, host, port, path, cfg.clone())? {
            Head::Ok { mut body, length } => {
                if let Some(len) = length {
                    if len > max_bytes {
                        return Err(io::Error::other("the feed is too large"));
                    }
                    let mut out = vec![0u8; len as usize];
                    body.read_exact(&mut out)?;
                    return Ok(out);
                }
                let mut out = Vec::new();
                let mut limited = body.take(max_bytes + 1);
                limited.read_to_end(&mut out)?;
                if out.len() as u64 > max_bytes {
                    return Err(io::Error::other("the feed is too large"));
                }
                return Ok(out);
            }
            Head::Redirect(next) => {
                current = next;
            }
        }
    }
    Err(io::Error::other("too many redirects"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::path::Path;
    use std::process::Command;

    #[test]
    fn urls() {
        assert_eq!(split("https://updates.violet.test/latest.vota").unwrap(), ("updates.violet.test", 443, "/latest.vota"));
        assert_eq!(split("https://h:8443").unwrap(), ("h", 8443, "/"));
        assert_eq!(split("https://h:8443/feed.json?board=fogona&v=3").unwrap(), ("h", 8443, "/feed.json?board=fogona&v=3"));
        assert_eq!(split("https://[::1]:8443/feed.json").unwrap(), ("::1", 8443, "/feed.json"));
        assert_eq!(split("https://[2001:db8::1]/latest.vota").unwrap(), ("2001:db8::1", 443, "/latest.vota"));
        assert!(split("http://h/x").is_err());
        assert!(split("https://h/a b").is_err());
        assert!(split("https://:1/").is_err());
        assert!(split("https://[::1/x").is_err());
        assert!(split("https://[]/x").is_err());
        assert!(split("https://::1/x").is_err());
    }

    /// OTA_FETCH_ADDR=127.0.0.1:PORT OTA_FETCH_URL=https://name/path with an
    /// image built with VIOLET_UPDATE_TEST_ROOT: download through TLS from
    /// targets/qemu/test_system.py's server and print the digest.
    #[test]
    fn fetch_from_a_test_server() {
        let (Ok(addr), Ok(url)) = (std::env::var("OTA_FETCH_ADDR"), std::env::var("OTA_FETCH_URL")) else { return };
        let (host, _, path) = split(&url).unwrap();
        let mut d = Download::over(TcpStream::connect(addr.as_str()).unwrap(), host, path).unwrap();
        let mut all = vec![];
        let mut buf = vec![0u8; 64 << 10];
        loop {
            let n = d.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            all.extend_from_slice(&buf[..n]);
        }
        assert_eq!(all.len() as u64, d.length);
        println!("fetched {} bytes, first {:02x?}", all.len(), &all[..8]);
    }

    // ---- In-process loopback rustls test harness (using openssl CLI for P-256 test certs) ----

    fn openssl(args: &[&str]) {
        let out = Command::new("openssl").args(args).output().expect("openssl must be available for TLS tests");
        assert!(out.status.success(), "openssl {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
    }

    fn try_server_config(cert_der: Vec<u8>, key_der: Vec<u8>) -> Option<Arc<rustls::ServerConfig>> {
        let cert = rustls::pki_types::CertificateDer::from(cert_der);
        let key = rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(key_der));
        rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .ok()?
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .ok()
            .map(Arc::new)
    }

    fn server_config(cert_der: Vec<u8>, key_der: Vec<u8>) -> Arc<rustls::ServerConfig> {
        try_server_config(cert_der, key_der).expect("valid test server cert/key")
    }

    fn mint_ca_and_leaf(dir: &Path, san: &str) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let ca_key = dir.join("ca-key.pem");
        let ca_pem = dir.join("ca.pem");
        let ca_der = dir.join("ca.der");
        let srv_key = dir.join("srv-key.pem");
        let srv_key_der = dir.join("srv-key.der");
        let srv_csr = dir.join("srv.csr");
        let srv_ext = dir.join("srv.ext");
        let srv_pem = dir.join("srv.pem");
        let srv_der = dir.join("srv.der");

        openssl(&["ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", ca_key.to_str().unwrap()]);
        openssl(&[
            "req", "-x509", "-new", "-sha256", "-key", ca_key.to_str().unwrap(), "-days", "365",
            "-subj", "/CN=VioletOS Test CA",
            "-addext", "basicConstraints=critical,CA:TRUE",
            "-addext", "keyUsage=critical,keyCertSign,cRLSign",
            "-out", ca_pem.to_str().unwrap(),
        ]);
        openssl(&["x509", "-in", ca_pem.to_str().unwrap(), "-outform", "DER", "-out", ca_der.to_str().unwrap()]);
        std::fs::write(&srv_ext, format!("subjectAltName={san}\nbasicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\n")).unwrap();

        // LibreSSL 3.3.6 omits leading 0x00 in ~1/256 P-256 PKCS#8 keys, which ring rejects; retry until valid.
        for attempt in 0..8 {
            openssl(&["ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", srv_key.to_str().unwrap()]);
            openssl(&["pkcs8", "-topk8", "-nocrypt", "-in", srv_key.to_str().unwrap(), "-outform", "DER", "-out", srv_key_der.to_str().unwrap()]);
            openssl(&["req", "-new", "-key", srv_key.to_str().unwrap(), "-subj", "/CN=127.0.0.1", "-out", srv_csr.to_str().unwrap()]);
            openssl(&[
                "x509", "-req", "-sha256", "-in", srv_csr.to_str().unwrap(),
                "-CA", ca_pem.to_str().unwrap(), "-CAkey", ca_key.to_str().unwrap(), "-CAcreateserial",
                "-days", "365", "-extfile", srv_ext.to_str().unwrap(), "-out", srv_pem.to_str().unwrap(),
            ]);
            openssl(&["x509", "-in", srv_pem.to_str().unwrap(), "-outform", "DER", "-out", srv_der.to_str().unwrap()]);
            let cert_bytes = std::fs::read(&srv_der).unwrap();
            let key_bytes = std::fs::read(&srv_key_der).unwrap();
            if try_server_config(cert_bytes.clone(), key_bytes.clone()).is_some() {
                return (std::fs::read(&ca_der).unwrap(), cert_bytes, key_bytes);
            }
            assert!(attempt < 7, "failed to mint ring-compatible P-256 test key after retries");
        }
        unreachable!()
    }

    struct CachedTestCerts {
        ip: (Vec<u8>, Vec<u8>, Vec<u8>),
        other_ca_der: Vec<u8>,
        wrong_san: (Vec<u8>, Vec<u8>, Vec<u8>),
    }

    fn test_certs() -> &'static CachedTestCerts {
        static CERTS: std::sync::OnceLock<CachedTestCerts> = std::sync::OnceLock::new();
        CERTS.get_or_init(|| {
            let tmp = TempDir::new("cached-certs");
            let d1 = tmp.0.join("ip");
            let d2 = tmp.0.join("other");
            let d3 = tmp.0.join("san");
            std::fs::create_dir_all(&d1).unwrap();
            std::fs::create_dir_all(&d2).unwrap();
            std::fs::create_dir_all(&d3).unwrap();
            let ip = mint_ca_and_leaf(&d1, "IP:127.0.0.1");
            let (other_ca_der, _, _) = mint_ca_and_leaf(&d2, "IP:127.0.0.1");
            let wrong_san = mint_ca_and_leaf(&d3, "DNS:other.example");
            CachedTestCerts { ip, other_ca_der, wrong_san }
        })
    }

    fn spawn_tls_server<F>(srv_cfg: Arc<rustls::ServerConfig>, accepts: usize, handler: F) -> (u16, std::thread::JoinHandle<()>)
    where
        F: Fn(&str, &mut rustls::StreamOwned<rustls::ServerConnection, TcpStream>) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            for _ in 0..accepts {
                let Ok((sock, _)) = listener.accept() else { break };
                let conn = rustls::ServerConnection::new(srv_cfg.clone()).unwrap();
                let mut stream = rustls::StreamOwned::new(conn, sock);
                let mut req_buf = [0u8; 2048];
                let mut got = 0;
                while got < req_buf.len() {
                    match stream.read(&mut req_buf[got..]) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            got += n;
                            if req_buf[..got].windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                if got == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&req_buf[..got]);
                let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
                handler(path, &mut stream);
                let _ = stream.flush();
            }
        });
        (port, handle)
    }

    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("violet-fetch-{}-{n}-{tag}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn loopback_tls_download_and_negative_cases() {
        let (ca_der, srv_der, srv_key) = test_certs().ip.clone();
        let srv_cfg = server_config(srv_der, srv_key);
        let cli_cfg = client_config_with_extra_root(Some(&ca_der)).unwrap();

        let payload: Vec<u8> = (0..(192 * 1024)).map(|i| (i * 31 % 251) as u8).collect();
        let payload_srv = payload.clone();

        // 1. Valid multi-chunk TLS download, 404, 500, missing Content-Length, oversized, mid-body EOF, feed fetch
        let (port, th) = spawn_tls_server(srv_cfg.clone(), 7, move |path, s| match path {
            "/good.vota" => {
                let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", payload_srv.len());
                let _ = s.write_all(hdr.as_bytes());
                for chunk in payload_srv.chunks(11_111) {
                    let _ = s.write_all(chunk);
                }
            }
            "/404" => {
                let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
            }
            "/500" => {
                let _ = s.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n");
            }
            "/nolen" => {
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nabcd");
            }
            "/huge" => {
                let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", MAX_BUNDLE + 1);
                let _ = s.write_all(hdr.as_bytes());
            }
            "/drop" => {
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10000\r\n\r\nshort");
            }
            "/feed.json" => {
                let body = br#"{"schema":1,"board":"fogona"}"#;
                let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                let _ = s.write_all(hdr.as_bytes());
                let _ = s.write_all(body);
            }
            _ => {}
        });

        let mut d = Download::open_with_config(&format!("https://127.0.0.1:{port}/good.vota"), cli_cfg.clone(), MAX_BUNDLE).unwrap();
        assert_eq!(d.length, payload.len() as u64);
        let mut got = Vec::new();
        let mut buf = vec![0u8; 64 << 10];
        loop {
            let n = d.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        assert_eq!(got, payload);

        let err404 = Download::open_with_config(&format!("https://127.0.0.1:{port}/404"), cli_cfg.clone(), MAX_BUNDLE).err().unwrap();
        assert!(err404.to_string().contains("404"));

        let err500 = Download::open_with_config(&format!("https://127.0.0.1:{port}/500"), cli_cfg.clone(), MAX_BUNDLE).err().unwrap();
        assert!(err500.to_string().contains("500"));

        let err_nolen = Download::open_with_config(&format!("https://127.0.0.1:{port}/nolen"), cli_cfg.clone(), MAX_BUNDLE).err().unwrap();
        assert!(err_nolen.to_string().contains("content length"));

        let err_huge = Download::open_with_config(&format!("https://127.0.0.1:{port}/huge"), cli_cfg.clone(), MAX_BUNDLE).err().unwrap();
        assert!(err_huge.to_string().contains("too large"));

        let mut drop_d = Download::open_with_config(&format!("https://127.0.0.1:{port}/drop"), cli_cfg.clone(), MAX_BUNDLE).unwrap();
        let mut tmp_buf = vec![0u8; 4096];
        let drop_err = drop_d.read(&mut tmp_buf).unwrap_err();
        assert_eq!(drop_err.kind(), io::ErrorKind::UnexpectedEof);

        let feed = fetch_small_with_config(&format!("https://127.0.0.1:{port}/feed.json"), cli_cfg.clone(), MAX_FEED).unwrap();
        assert_eq!(feed, br#"{"schema":1,"board":"fogona"}"#);

        // Plain http:// refused before touching the network.
        assert!(Download::open_with_config(&format!("http://127.0.0.1:{port}/good.vota"), cli_cfg.clone(), MAX_BUNDLE).is_err());

        th.join().unwrap();
    }

    #[test]
    fn loopback_tls_rejects_untrusted_ca_and_wrong_san() {
        let certs = test_certs();
        let (ca1_der, srv1_der, srv1_key) = certs.ip.clone();
        let ca2_der = certs.other_ca_der.clone();

        // Untrusted CA: server uses ca1, client trusts only ca2.
        let (port, th) = spawn_tls_server(server_config(srv1_der, srv1_key), 1, |_, s| {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        });
        let wrong_ca_cfg = client_config_with_extra_root(Some(&ca2_der)).unwrap();
        assert!(Download::open_with_config(&format!("https://127.0.0.1:{port}/x"), wrong_ca_cfg, MAX_BUNDLE).is_err());
        let _ = th.join();

        // Wrong SAN: server cert only has DNS:other.example, client connects to 127.0.0.1.
        let (ca_san_der, srv_san_der, srv_san_key) = certs.wrong_san.clone();
        let (port2, th2) = spawn_tls_server(server_config(srv_san_der, srv_san_key), 1, |_, s| {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        });
        let san_cfg = client_config_with_extra_root(Some(&ca_san_der)).unwrap();
        assert!(Download::open_with_config(&format!("https://127.0.0.1:{port2}/x"), san_cfg, MAX_BUNDLE).is_err());
        let _ = th2.join();
        let _ = ca1_der;
    }

    #[test]
    fn loopback_tls_redirects_follow_https_and_refuse_http_or_loops() {
        let (ca_der, srv_der, srv_key) = test_certs().ip.clone();
        let srv_cfg = server_config(srv_der, srv_key);
        let cli_cfg = client_config_with_extra_root(Some(&ca_der)).unwrap();

        let (port, th) = spawn_tls_server(srv_cfg, 7, |path, s| match path {
            "/redir" => {
                let _ = s.write_all(b"HTTP/1.1 302 Found\r\nLocation: /final\r\nContent-Length: 0\r\n\r\n");
            }
            "/final" => {
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nDONE");
            }
            "/downgrade" => {
                let _ = s.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1/final\r\nContent-Length: 0\r\n\r\n");
            }
            "/loop" => {
                let _ = s.write_all(b"HTTP/1.1 302 Found\r\nLocation: /loop\r\nContent-Length: 0\r\n\r\n");
            }
            _ => {}
        });

        let mut d = Download::open_with_config(&format!("https://127.0.0.1:{port}/redir"), cli_cfg.clone(), MAX_BUNDLE).unwrap();
        let mut buf = [0u8; 8];
        assert_eq!(d.read(&mut buf).unwrap(), 4);
        assert_eq!(&buf[..4], b"DONE");

        let err_http = Download::open_with_config(&format!("https://127.0.0.1:{port}/downgrade"), cli_cfg.clone(), MAX_BUNDLE).err().unwrap();
        assert!(err_http.to_string().contains("https"));

        let err_loop = Download::open_with_config(&format!("https://127.0.0.1:{port}/loop"), cli_cfg, MAX_BUNDLE).err().unwrap();
        assert!(err_loop.to_string().contains("redirects"));

        th.join().unwrap();
    }
}
