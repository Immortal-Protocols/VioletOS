//! Radio's DNS over TLS (targets/moto-g-pure/ip/dot.c, the file both
//! handsets ship) against BearSSL's server engine in this process
//! (radio/eap_server.c) with the test PKI (tools/run_unit_tests.py
//! `ensure_wifi_pki`: a server certificate for radius.violet.test):
//! questions framed and answered over the session, answers cut anywhere,
//! and every way the server must be refused (its name, its authority, its
//! dates, no clock). And which questions may go out in plain text
//! (dot_policy.c), with its time servers the ones the runtime's SNTP asks.
//! The lwIP side (connecting, moving between resolvers, failing closed) is
//! targets/moto-g-pure/ip/test/test_dot.c.
use std::ffi::CString;
use std::os::raw::c_char;

extern "C" {
    fn dot_size() -> usize;
    fn dot_open(mem: *mut u8, size: usize, host: *const c_char, tas: *const u8, tas_num: usize, seed: *const u8, unix_s: u32) -> i32;
    fn dot_records(mem: *mut u8, len: *mut usize) -> *const u8;
    fn dot_records_sent(mem: *mut u8, n: usize);
    fn dot_input(mem: *mut u8, data: *const u8, len: usize) -> usize;
    fn dot_ask(mem: *mut u8, q: *const u8, n: usize) -> i32;
    fn dot_answer(mem: *mut u8, out: *mut u8, cap: usize) -> usize;
    fn dot_state(mem: *mut u8) -> i32;
    fn dot_error(mem: *mut u8) -> i32;
    fn dot_plain(q: *const u8, n: usize, flags: u32) -> i32;
    fn dot_test_anchor_size() -> usize;
    fn dot_test_anchor(der: *const u8, len: usize, mem: *mut u8, cap: usize) -> *const u8;
    fn eap_srv_size() -> usize;
    fn eap_srv_open(mem: *mut u8, cert: *const u8, cert_len: usize, key: *const u8, key_len: usize, ca: *const u8, ca_len: usize, entropy: *const u8, entropy_len: usize) -> i32;
    fn eap_srv_input(mem: *mut u8, data: *const u8, len: usize) -> i32;
    fn eap_srv_output(mem: *mut u8, out: *mut u8, max: usize) -> usize;
    fn eap_srv_established(mem: *mut u8) -> i32;
    fn eap_srv_write(mem: *mut u8, data: *const u8, len: usize) -> i32;
    fn eap_srv_read(mem: *mut u8, out: *mut u8, max: usize) -> usize;
}

const FLAG_PLAIN: u32 = 1;
const FLAG_SYNCED: u32 = 2;
const FLAG_TUNNEL: u32 = 4;
// BearSSL's errors (bearssl_x509.h).
const EXPIRED: i32 = 54;
const BAD_SERVER_NAME: i32 = 56;
const NOT_TRUSTED: i32 = 62;

fn pki(name: &str) -> Vec<u8> {
    let dir = std::env::var("WIFI_PKI").expect("tests/integration/run.sh sets WIFI_PKI");
    std::fs::read(format!("{dir}/{name}")).unwrap_or_else(|e| panic!("{dir}/{name}: {e}"))
}
fn now() -> u32 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as u32
}

/// A DNS question for an A record, as lwIP's dns_send builds one.
fn question(id: u16, name: &str) -> Vec<u8> {
    let mut q = vec![(id >> 8) as u8, id as u8, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in name.split('.') {
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 1, 0, 1]);
    q
}
fn framed(m: &[u8]) -> Vec<u8> {
    let mut f = vec![(m.len() >> 8) as u8, m.len() as u8];
    f.extend_from_slice(m);
    f
}

/// One client session and the server it talks to, bytes moved by hand.
struct Pair {
    client: Vec<u64>,
    server: Vec<u64>,
    _anchor: Vec<u64>,
    /// The server's certificate, which its engine reads in place.
    _cert: Vec<u8>,
    /// Records from the server the client has not taken yet.
    wire: Vec<u8>,
}
impl Pair {
    fn c(&mut self) -> *mut u8 {
        self.client.as_mut_ptr() as *mut u8
    }
    fn s(&mut self) -> *mut u8 {
        self.server.as_mut_ptr() as *mut u8
    }
    /// A session for `host` trusting `ca`, at `unix_s`; None if it would not start.
    fn open(host: &str, ca: &str, unix_s: u32) -> Option<Pair> {
        let words = |n: usize| vec![0u64; n / 8 + 1];
        let mut p = Pair { client: words(unsafe { dot_size() }), server: words(unsafe { eap_srv_size() }), _anchor: words(unsafe { dot_test_anchor_size() }), _cert: pki("server.der"), wire: Vec::new() };
        let ca = pki(ca);
        let anchor = unsafe { dot_test_anchor(ca.as_ptr(), ca.len(), p._anchor.as_mut_ptr() as *mut u8, p._anchor.len() * 8) };
        assert!(!anchor.is_null());
        let key = pki("server.key.der");
        let entropy = [9u8; 32];
        let (cert, cert_len) = (p._cert.as_ptr(), p._cert.len());
        assert_eq!(unsafe { eap_srv_open(p.s(), cert, cert_len, key.as_ptr(), key.len(), std::ptr::null(), 0, entropy.as_ptr(), 32) }, 0);
        let host = CString::new(host).unwrap();
        let seed = [3u8; 32];
        let size = p.client.len() * 8;
        let client = p.c();
        (unsafe { dot_open(client, size, host.as_ptr(), anchor, 1, seed.as_ptr(), unix_s) } == 1).then_some(p)
    }
    /// Move records both ways until neither side has any.
    fn shuttle(&mut self) {
        loop {
            let mut moved = false;
            let mut n = 0;
            let client = self.c();
            let r = unsafe { dot_records(client, &mut n) };
            if n > 0 {
                let bytes = unsafe { std::slice::from_raw_parts(r, n) }.to_vec();
                unsafe { dot_records_sent(client, n) };
                assert_eq!(unsafe { eap_srv_input(self.s(), bytes.as_ptr(), bytes.len()) }, 1, "server refused the client's records");
                moved = true;
            }
            let mut buf = vec![0u8; 20000];
            let k = unsafe { eap_srv_output(self.s(), buf.as_mut_ptr(), buf.len()) };
            self.wire.extend_from_slice(&buf[..k]);
            moved |= k > 0;
            if !self.wire.is_empty() {
                let took = unsafe { dot_input(client, self.wire.as_ptr(), self.wire.len()) };
                self.wire.drain(..took);
                moved |= took > 0;
            }
            if !moved {
                return;
            }
        }
    }
    fn state(&mut self) -> i32 {
        unsafe { dot_state(self.c()) }
    }
    fn error(&mut self) -> i32 {
        unsafe { dot_error(self.c()) }
    }
    fn ask(&mut self, q: &[u8]) {
        assert_eq!(unsafe { dot_ask(self.c(), q.as_ptr(), q.len()) }, 1);
    }
    /// The answers the client has whole, once the server's records are in.
    fn answers(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        loop {
            self.shuttle();
            let mut buf = [0u8; 1500];
            match unsafe { dot_answer(self.c(), buf.as_mut_ptr(), buf.len()) } {
                0 => return out,
                n => out.push(buf[..n].to_vec()),
            }
        }
    }
    /// What the server has read: whole framed questions.
    fn server_read(&mut self) -> Vec<u8> {
        let mut buf = vec![0u8; 4096];
        let n = unsafe { eap_srv_read(self.s(), buf.as_mut_ptr(), buf.len()) };
        buf.truncate(n);
        buf
    }
    fn server_write(&mut self, bytes: &[u8]) {
        assert_eq!(unsafe { eap_srv_write(self.s(), bytes.as_ptr(), bytes.len()) }, 1);
    }
}

fn answer(q: &[u8], extra: usize) -> Vec<u8> {
    let mut a = q.to_vec();
    a[2] |= 0x80;
    a.extend(std::iter::repeat(0xa5).take(extra));
    a
}

#[test]
fn questions_and_answers_over_tls() {
    let mut p = Pair::open("radius.violet.test", "ca.der", now()).expect("session starts");
    // A question asked before the handshake waits for it.
    let q1 = question(0x0101, "example.com");
    p.ask(&q1);
    assert_eq!(p.state(), 0);
    p.shuttle();
    assert_eq!(p.state(), 1, "handshake done, error {}", p.error());
    assert!(unsafe { eap_srv_established(p.s()) } == 1);
    let q2 = question(0x0202, "violet.example.org");
    p.ask(&q2);
    p.shuttle();
    let mut want = framed(&q1);
    want.extend(framed(&q2));
    assert_eq!(p.server_read(), want, "both questions, each with its length");
    // Two answers in one record, out of order, then one a byte a record.
    let (a1, a2) = (answer(&q1, 16), answer(&q2, 100));
    let mut both = framed(&a2);
    both.extend(framed(&a1));
    p.server_write(&both);
    assert_eq!(p.answers(), vec![a2.clone(), a1.clone()]);
    for b in framed(&a1) {
        p.server_write(&[b]);
    }
    assert_eq!(p.answers(), vec![a1.clone()]);
    // An answer too long to keep is skipped; the next one still comes.
    let long = answer(&q1, 5000);
    p.server_write(&framed(&long)[..3000]);
    p.server_write(&framed(&long)[3000..]);
    p.server_write(&framed(&a2));
    assert_eq!(p.answers(), vec![a2]);
    assert_eq!(p.state(), 1);
    // Too long to be lwIP's question, and no room: refused, not cut.
    assert_eq!(unsafe { dot_ask(p.c(), [0u8; 272].as_ptr(), 272) }, 0);
    assert_eq!(unsafe { dot_ask(p.c(), q1.as_ptr(), 0) }, 0);
}

#[test]
fn a_server_with_another_name_is_refused() {
    let mut p = Pair::open("dns.quad9.net", "ca.der", now()).unwrap();
    p.ask(&question(1, "example.com"));
    p.shuttle();
    assert_eq!((p.state(), p.error()), (-1, BAD_SERVER_NAME));
    assert!(p.server_read().is_empty(), "no question left the phone");
}

#[test]
fn a_server_from_another_authority_is_refused() {
    let mut p = Pair::open("radius.violet.test", "other-ca.der", now()).unwrap();
    p.ask(&question(1, "example.com"));
    p.shuttle();
    assert_eq!((p.state(), p.error()), (-1, NOT_TRUSTED));
    assert!(p.server_read().is_empty());
}

#[test]
fn certificate_dates_are_checked() {
    // The test PKI is at most 30 days old and lasts 30 days.
    for unix_s in [now() + 61 * 86_400, now() - 40 * 86_400] {
        let mut p = Pair::open("radius.violet.test", "ca.der", unix_s).unwrap();
        p.shuttle();
        assert_eq!((p.state(), p.error()), (-1, EXPIRED));
    }
    // With no clock at all there is no session.
    assert!(Pair::open("radius.violet.test", "ca.der", 0).is_none());
}

#[test]
fn which_questions_go_out_in_plain_text() {
    let plain = |name: &str, flags| {
        let q = question(7, name);
        unsafe { dot_plain(q.as_ptr(), q.len(), flags) == 1 }
    };
    // The runtime's SNTP servers, and only those, while the clock is not set.
    let sntp = std::fs::read_to_string("runtime/open/sntp.rs").unwrap();
    let line = sntp.lines().find(|l| l.starts_with("pub const SERVERS")).unwrap();
    let servers: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
    assert_eq!(servers.len(), 3);
    for s in &servers {
        assert!(plain(s, 0), "{s} before the clock is set");
        assert!(plain(&s.to_uppercase(), 0));
        assert!(!plain(s, FLAG_SYNCED), "{s} once it is");
    }
    for name in ["example.com", "time.cloudflare.com.example", "xpool.ntp.org", "ntp.org"] {
        assert!(!plain(name, 0), "{name}");
        assert!(!plain(name, FLAG_SYNCED), "{name}");
    }
    // Settings' choice, or a VPN tunnel, sends everything to the network's resolver.
    assert!(plain("example.com", FLAG_PLAIN | FLAG_SYNCED));
    assert!(plain("example.com", FLAG_TUNNEL));
    // Nothing that is not one plain question is let through on a name.
    let mut two = question(7, "pool.ntp.org");
    two[5] = 2;
    assert!(unsafe { dot_plain(two.as_ptr(), two.len(), 0) } == 0);
    let q = question(7, "pool.ntp.org");
    assert!(unsafe { dot_plain(q.as_ptr(), q.len() - 5, 0) } == 0, "cut before its end");
    let mut label = q.clone();
    label[12] = 64;
    assert!(unsafe { dot_plain(label.as_ptr(), label.len(), 0) } == 0);
}
