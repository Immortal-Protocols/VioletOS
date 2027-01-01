//! The end-to-end layer of docs/agent-protocol.md: identities, the HELLO
//! handshake and ChaCha20-Poly1305 records. Pure computation over byte
//! slices, so `cargo test` checks it on the Mac.
use ring::{aead, agreement, digest, hkdf, hmac, rand, signature};
use ring::signature::KeyPair;

pub const HELLO: u8 = 0x01;
pub const RECORD: u8 = 0x02;
pub const PHONE: u8 = b'p';
pub const MAC: u8 = b'm';
pub const SESSION: u8 = 0;
pub const PAIRING: u8 = 1;

pub fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut c = digest::Context::new(&digest::SHA256);
    for p in parts {
        c.update(p);
    }
    c.finish().as_ref().try_into().unwrap()
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    rand::SecureRandom::fill(&rand::SystemRandom::new(), &mut b).expect("no randomness");
    b
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

pub fn unb64url(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => continue,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// A pairing code: `violet-agent:1?r=RELAY&k=KEY&s=SECRET&n=NAME`, shown by
/// the phone (no `o`) or by a Mac (`o=m`; then `k` is the Mac's key).
#[derive(Clone, Debug, PartialEq)]
pub struct Invitation {
    pub relay: String,
    pub key: [u8; 32],
    pub secret: [u8; 32],
    pub name: String,
    pub from_mac: bool,
}

pub(crate) fn unpercent(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                match std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()).ok_or(()) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_invitation(text: &str) -> Option<Invitation> {
    let q = text.trim().strip_prefix("violet-agent:1?")?;
    let item = |k: &str| q.split('&').find_map(|p| p.strip_prefix(k).and_then(|v| v.strip_prefix('='))).map(unpercent);
    let key: [u8; 32] = unb64url(&item("k")?)?.try_into().ok()?;
    let secret: [u8; 32] = unb64url(&item("s")?)?.try_into().ok()?;
    let relay = item("r")?;
    if !relay.contains("://") {
        return None;
    }
    let from_mac = item("o").as_deref() == Some("m");
    Some(Invitation { relay, key, secret, name: item("n").unwrap_or_else(|| "Mac".into()), from_mac })
}

pub fn b64url(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for chunk in b.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &v)| n | (v as u32) << (16 - 8 * i));
        for i in 0..chunk.len() + 1 {
            s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    s
}

/// The 16-byte room a pairing secret opens.
pub fn pairing_room(secret: &[u8; 32]) -> [u8; 16] {
    sha256(&[b"violet-agent pair", secret])[..16].try_into().unwrap()
}

/// The 16-byte room a paired phone and Mac meet in.
pub fn session_room(phone: &[u8; 32], mac: &[u8; 32]) -> [u8; 16] {
    sha256(&[b"violet-agent room", phone, mac])[..16].try_into().unwrap()
}

/// The day's signing seed of a pair's room key (docs/agent-protocol.md#signed-rooms).
pub fn relay_seed(key: &[u8; 32], epoch: u64) -> [u8; 32] {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key);
    hmac::sign(&k, &[b"chariot relay seed v2" as &[u8], &epoch.to_be_bytes()].concat()).as_ref().try_into().unwrap()
}

/// The signed room a day's seed opens: the hash of its Ed25519 public key.
pub fn signed_room(seed: &[u8; 32]) -> [u8; 16] {
    sha256(&[b"chariot room v2", &Identity::from_seed(*seed).public()])[..16].try_into().unwrap()
}

/// The answer to a relay's challenge for a signed room: `"key":HEX,"sig":HEX` (inside a JSON object).
pub fn join_answer(seed: &[u8; 32], nonce: &[u8; 32], room: &[u8; 16], role: &str) -> String {
    let id = Identity::from_seed(*seed);
    let sig = id.sign(&[b"chariot join v2" as &[u8], nonce, room, &role.as_bytes()[..1]].concat());
    format!(r#""key":"{}","sig":"{}""#, hex(&id.public()), hex(&sig))
}

pub struct Identity {
    pair: signature::Ed25519KeyPair,
}

impl Identity {
    pub fn from_seed(seed: [u8; 32]) -> Identity {
        let pair = signature::Ed25519KeyPair::from_seed_unchecked(&seed).expect("bad seed");
        Identity { pair }
    }
    pub fn public(&self) -> [u8; 32] {
        self.pair.public_key().as_ref().try_into().unwrap()
    }
    pub fn sign(&self, m: &[u8]) -> [u8; 64] {
        self.pair.sign(m).as_ref().try_into().unwrap()
    }
}

fn signed(role: u8, mode: u8, room: &[u8; 16], ed: &[u8; 32], x: &[u8; 32], answer: &[u8; 32]) -> Vec<u8> {
    [b"violet-agent hello v1" as &[u8], &[role, mode], room, ed, x, answer].concat()
}

fn pair_proof(secret: &[u8; 32], ed: &[u8; 32], x: &[u8; 32]) -> [u8; 32] {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    hmac::sign(&key, &[b"violet-agent pair" as &[u8], ed, x].concat()).as_ref().try_into().unwrap()
}

/// A parsed, signature-checked HELLO.
pub struct Hello {
    pub role: u8,
    pub mode: u8,
    pub ed: [u8; 32],
    pub x: [u8; 32],
    /// The phone's X25519 key a Mac's HELLO answers (zero in the phone's own).
    pub answer: [u8; 32],
    pub proof: Option<[u8; 32]>,
}

pub fn parse_hello(m: &[u8], room: &[u8; 16]) -> Option<Hello> {
    if m.len() < 163 || m[0] != HELLO {
        return None;
    }
    let (role, mode) = (m[1], m[2]);
    let ed: [u8; 32] = m[3..35].try_into().ok()?;
    let x: [u8; 32] = m[35..67].try_into().ok()?;
    let sig = &m[67..131];
    let answer: [u8; 32] = m[131..163].try_into().ok()?;
    signature::UnparsedPublicKey::new(&signature::ED25519, &ed).verify(&signed(role, mode, room, &ed, &x, &answer), sig).ok()?;
    let proof = (m.len() >= 195).then(|| m[163..195].try_into().unwrap());
    Some(Hello { role, mode, ed, x, answer, proof })
}

/// Our half of a handshake: the ephemeral key and the HELLO that carries it.
pub struct Offer {
    key: agreement::EphemeralPrivateKey,
    pub x: [u8; 32],
    pub message: Vec<u8>,
}

pub fn offer(me: &Identity, role: u8, mode: u8, room: &[u8; 16], secret: Option<&[u8; 32]>) -> Offer {
    answer(me, role, mode, room, secret, &[0; 32])
}

/// A HELLO that answers the peer's (the Mac's half of a handshake).
pub fn answer(me: &Identity, role: u8, mode: u8, room: &[u8; 16], secret: Option<&[u8; 32]>, to: &[u8; 32]) -> Offer {
    let rng = rand::SystemRandom::new();
    let key = agreement::EphemeralPrivateKey::generate(&agreement::X25519, &rng).expect("x25519");
    let x: [u8; 32] = key.compute_public_key().expect("x25519").as_ref().try_into().unwrap();
    let ed = me.public();
    let mut message = vec![HELLO, role, mode];
    message.extend_from_slice(&ed);
    message.extend_from_slice(&x);
    message.extend_from_slice(&me.sign(&signed(role, mode, room, &ed, &x, to)));
    message.extend_from_slice(to);
    if let Some(s) = secret {
        message.extend_from_slice(&pair_proof(s, &ed, &x));
    }
    Offer { key, x, message }
}

/// Check a pairing Mac's proof that it read the secret from our QR code.
pub fn proof_ok(secret: &[u8; 32], h: &Hello) -> bool {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    h.proof.is_some_and(|p| hmac::verify(&key, &[b"violet-agent pair" as &[u8], &h.ed, &h.x].concat(), &p).is_ok())
}

struct Len(usize);
impl hkdf::KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

/// An established session: one key per direction and the counters. It outlives a connection to
/// the relay: what was sent is kept until the peer says it has it, so that after a cut each side
/// can ask for exactly what it missed (docs/agent-protocol.md, Resuming).
pub struct Session {
    send: aead::LessSafeKey,
    recv: aead::LessSafeKey,
    sent: u64,
    window: Window,
    /// Sealed records the peer has not confirmed, oldest first, and their size.
    kept: std::collections::VecDeque<(u64, Vec<u8>)>,
    kept_bytes: usize,
    keep: bool,
    /// What the peer was last told arrived, and the bytes since.
    told: u64,
    untold: usize,
}

/// At most this much is kept. More than that unconfirmed cannot be resumed after a cut.
const KEEP_BYTES: usize = 2 << 20;
/// Confirm at least every this many records or bytes.
const TELL_RECORDS: u64 = 64;
const TELL_BYTES: usize = 128 << 10;

/// Which counters arrived. Each is accepted once: one higher than any seen, or one of the
/// WINDOW below the highest that has not come yet (records cross when the path changes
/// between the relay and the direct path, and those missed in a cut come after newer ones).
struct Window {
    top: u64,
    /// All up to here arrived (or are too old to be accepted).
    low: u64,
    bits: [u64; (WINDOW / 64) as usize],
}
const WINDOW: u64 = 4096;

impl Window {
    fn new() -> Window {
        Window { top: 0, low: 0, bits: [0; (WINDOW / 64) as usize] }
    }
    fn at(counter: u64) -> (usize, u64) {
        ((counter % WINDOW / 64) as usize, 1 << (counter % 64))
    }
    fn has(&self, counter: u64) -> bool {
        let (i, bit) = Window::at(counter);
        self.bits[i] & bit != 0
    }
    fn ok(&self, counter: u64) -> bool {
        counter > self.top || (counter > self.low && self.top - counter < WINDOW && !self.has(counter))
    }
    fn mark(&mut self, counter: u64) {
        if counter > self.top {
            if counter - self.top >= WINDOW {
                self.bits = [0; (WINDOW / 64) as usize];
            } else {
                for c in self.top + 1..counter {
                    let (i, bit) = Window::at(c);
                    self.bits[i] &= !bit;
                }
            }
            self.top = counter;
        }
        let (i, bit) = Window::at(counter);
        self.bits[i] |= bit;
        self.low = self.low.max(self.top.saturating_sub(WINDOW));
        while self.low < self.top && self.has(self.low + 1) {
            self.low += 1;
        }
    }
}

/// Finish a handshake. `phone` and `mac` are the two Ed25519 keys.
pub fn complete(ours: Offer, theirs: &Hello, role: u8, room: &[u8; 16], phone: &[u8; 32], mac: &[u8; 32]) -> Option<Session> {
    let (px, mx) = if role == PHONE { (ours.x, theirs.x) } else { (theirs.x, ours.x) };
    let peer = agreement::UnparsedPublicKey::new(&agreement::X25519, theirs.x);
    let info = [b"violet-agent v1" as &[u8], phone, mac, &px, &mx].concat();
    let okm = agreement::agree_ephemeral(ours.key, &peer, |shared| {
        let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, room).extract(shared);
        let mut out = [0u8; 64];
        prk.expand(&[&info], Len(64)).ok()?.fill(&mut out).ok()?;
        Some(out)
    })
    .ok()??;
    let key = |k: &[u8]| aead::LessSafeKey::new(aead::UnboundKey::new(&aead::CHACHA20_POLY1305, k).unwrap());
    let (to_mac, to_phone) = (key(&okm[..32]), key(&okm[32..]));
    let (send, recv) = if role == PHONE { (to_mac, to_phone) } else { (to_phone, to_mac) };
    Some(Session { send, recv, sent: 0, window: Window::new(), kept: Default::default(), kept_bytes: 0, keep: true, told: 0, untold: 0 })
}

fn nonce(counter: u64) -> aead::Nonce {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&counter.to_be_bytes());
    aead::Nonce::assume_unique_for_key(n)
}

impl Session {
    pub fn seal(&mut self, plain: &[u8]) -> Vec<u8> {
        self.sent += 1;
        let mut out = Vec::with_capacity(plain.len() + 25);
        out.push(RECORD);
        out.extend_from_slice(&self.sent.to_be_bytes());
        let mut body = plain.to_vec();
        self.send.seal_in_place_append_tag(nonce(self.sent), aead::Aad::empty(), &mut body).expect("seal");
        out.extend_from_slice(&body);
        if self.keep {
            self.kept_bytes += out.len();
            self.kept.push_back((self.sent, out.clone()));
            while self.kept_bytes > KEEP_BYTES || self.kept.len() as u64 >= WINDOW {
                self.forget_oldest();
            }
        }
        out
    }
    fn forget_oldest(&mut self) {
        if let Some((_, m)) = self.kept.pop_front() {
            self.kept_bytes -= m.len();
        }
    }
    /// The peer cannot resume: keep nothing for it.
    pub fn keep_nothing(&mut self) {
        self.keep = false;
        self.kept.clear();
        self.kept_bytes = 0;
    }
    /// Everything up to this record arrived here.
    pub fn got(&self) -> u64 {
        self.window.low
    }
    /// The same, when it is time to tell the peer.
    pub fn tell(&mut self) -> Option<u64> {
        if self.window.low <= self.told || (self.window.low - self.told < TELL_RECORDS && self.untold < TELL_BYTES) {
            return None;
        }
        self.told = self.window.low;
        self.untold = 0;
        Some(self.told)
    }
    /// The peer has everything up to `counter`.
    pub fn confirmed(&mut self, counter: u64) {
        while self.kept.front().is_some_and(|k| k.0 <= counter) {
            self.forget_oldest();
        }
    }
    /// What the peer, which has everything up to `counter`, may have missed, as it was sealed;
    /// None when some of it is no longer kept.
    pub fn missed(&mut self, counter: u64) -> Option<Vec<Vec<u8>>> {
        if !self.keep || counter > self.sent {
            return None;
        }
        self.confirmed(counter);
        (self.kept.len() as u64 == self.sent - counter).then(|| self.kept.iter().map(|k| k.1.clone()).collect())
    }
    pub fn open(&mut self, m: &[u8]) -> Option<Vec<u8>> {
        if m.len() < 25 || m[0] != RECORD {
            return None;
        }
        let counter = u64::from_be_bytes(m[1..9].try_into().unwrap());
        if !self.window.ok(counter) {
            return None;
        }
        let mut body = m[9..].to_vec();
        let n = self.recv.open_in_place(nonce(counter), aead::Aad::empty(), &mut body).ok()?.len();
        body.truncate(n);
        self.window.mark(counter);
        self.untold += m.len();
        Some(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_then_records() {
        let phone = Identity::from_seed([1; 32]);
        let mac = Identity::from_seed([2; 32]);
        let secret = [7u8; 32];
        let room = pairing_room(&secret);
        let p = offer(&phone, PHONE, PAIRING, &room, None);
        let hp = parse_hello(&p.message, &room).unwrap();
        let m = answer(&mac, MAC, PAIRING, &room, Some(&secret), &hp.x);
        let hm = parse_hello(&m.message, &room).unwrap();
        assert_eq!(hm.answer, p.x);
        assert!(proof_ok(&secret, &hm));
        assert!(!proof_ok(&[8; 32], &hm));
        assert!(!proof_ok(&secret, &hp));
        let (pk, mk) = (phone.public(), mac.public());
        let mut a = complete(p, &hm, PHONE, &room, &pk, &mk).unwrap();
        let mut b = complete(m, &hp, MAC, &room, &pk, &mk).unwrap();
        let r = a.seal(b"hello mac");
        assert_eq!(b.open(&r).unwrap(), b"hello mac");
        assert!(b.open(&r).is_none(), "replay is dropped");
        let r2 = b.seal(b"hi phone");
        assert_eq!(a.open(&r2).unwrap(), b"hi phone");
        let mut bad = a.seal(b"x");
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert!(b.open(&bad).is_none());
    }

    /// The vectors every client derives (tools/chariot-relay/test_relay.py, SignedRoomsHost.swift, signed.rs).
    #[test]
    fn signed_rooms_match_the_shared_vectors() {
        let key: [u8; 32] = core::array::from_fn(|i| i as u8);
        for (epoch, seed, public, room) in [
            (20454, "4d058df8016a8d7699a87369d0199edfb303649553d54722b131cc0a509fa378", "912e70b8ceb24cd62e2bc121a81ab40bd09bf66f45395c31775e4ac8fd046385", "c4931f1f8f9163ca3c1e314acc015166"),
            (20455, "21bea4dedacbc4955bc017348f6226de9dbafce4f21554d65bc18fa144ee8168", "6935922ae427c5ced1a8582f58cbf82eb5cad6365ef6b6f0ac1e9fa697b7195e", "3d5b335f27038f1136b747146de1b2b3"),
        ] {
            let s = relay_seed(&key, epoch);
            assert_eq!(hex(&s), seed);
            assert_eq!(hex(&Identity::from_seed(s).public()), public);
            assert_eq!(hex(&signed_room(&s)), room);
        }
        let s = relay_seed(&key, 20454);
        let (nonce, room) = ([9u8; 32], signed_room(&s));
        let answer = join_answer(&s, &nonce, &room, "phone");
        let sig = unhex(answer.rsplit('"').nth(1).unwrap()).unwrap();
        let m = [b"chariot join v2" as &[u8], &nonce, &room, b"p"].concat();
        signature::UnparsedPublicKey::new(&signature::ED25519, Identity::from_seed(s).public()).verify(&m, &sig).unwrap();
        assert!(answer.contains(&hex(&Identity::from_seed(s).public())));
    }

    #[test]
    fn hello_bound_to_room() {
        let phone = Identity::from_seed([1; 32]);
        let room = [3u8; 16];
        let p = offer(&phone, PHONE, SESSION, &room, None);
        assert!(parse_hello(&p.message, &room).is_some());
        assert!(parse_hello(&p.message, &[4u8; 16]).is_none());
    }

    #[test]
    fn out_of_order_once() {
        let phone = Identity::from_seed([1; 32]);
        let mac = Identity::from_seed([2; 32]);
        let room = [5u8; 16];
        let p = offer(&phone, PHONE, SESSION, &room, None);
        let hp = parse_hello(&p.message, &room).unwrap();
        let m = answer(&mac, MAC, SESSION, &room, None, &hp.x);
        let hm = parse_hello(&m.message, &room).unwrap();
        let (pk, mk) = (phone.public(), mac.public());
        let mut a = complete(p, &hm, PHONE, &room, &pk, &mk).unwrap();
        let mut b = complete(m, &hp, MAC, &room, &pk, &mk).unwrap();
        let r: Vec<_> = (0..5).map(|i| a.seal(&[i])).collect();
        assert_eq!(b.open(&r[2]).unwrap(), [2]);
        assert_eq!(b.open(&r[0]).unwrap(), [0]);
        assert!(b.open(&r[0]).is_none());
        assert_eq!(b.open(&r[1]).unwrap(), [1]);
        assert!(b.open(&r[2]).is_none());
        assert_eq!(b.open(&r[4]).unwrap(), [4]);
        assert_eq!(b.open(&r[3]).unwrap(), [3]);
        for r in &r {
            assert!(b.open(r).is_none(), "each record once");
        }
        let far: Vec<_> = (0..WINDOW as usize + 6).map(|_| a.seal(b"x")).collect();
        assert!(b.open(far.last().unwrap()).is_some());
        assert!(b.open(&far[0]).is_none(), "too old");
        assert!(b.open(&far[10]).is_some());
        assert!(b.open(&far[10]).is_none());
        // far beyond the window: nothing older is left acceptable
        for _ in 0..2 * WINDOW {
            a.seal(b"lost");
        }
        assert!(b.open(&a.seal(b"new")).is_some());
        assert!(b.open(&far[11]).is_none());
    }

    fn two() -> (Session, Session) {
        let (phone, mac, room) = (Identity::from_seed([1; 32]), Identity::from_seed([2; 32]), [5u8; 16]);
        let p = offer(&phone, PHONE, SESSION, &room, None);
        let hp = parse_hello(&p.message, &room).unwrap();
        let m = answer(&mac, MAC, SESSION, &room, None, &hp.x);
        let hm = parse_hello(&m.message, &room).unwrap();
        let (pk, mk) = (phone.public(), mac.public());
        (complete(p, &hm, PHONE, &room, &pk, &mk).unwrap(), complete(m, &hp, MAC, &room, &pk, &mk).unwrap())
    }

    #[test]
    fn what_a_cut_lost_is_sent_again_once_and_in_order() {
        let (mut a, mut b) = two();
        let r: Vec<_> = (0..200u8).map(|i| a.seal(&[i])).collect();
        for m in &r[..100] {
            b.open(m).unwrap();
        }
        // one crossed over before the cut; a newer record comes first after it
        b.open(&r[150]).unwrap();
        let first = a.seal(b"resume");
        b.open(&first).unwrap();
        assert_eq!(b.got(), 100);
        let again: Vec<_> = a.missed(b.got()).unwrap().iter().filter_map(|m| b.open(m)).collect();
        assert_eq!(again, (100..200u8).filter(|i| *i != 150).map(|i| vec![i]).collect::<Vec<_>>());
        assert_eq!(b.got(), 201);
        assert!(a.missed(201).unwrap().is_empty());
        assert!(a.missed(500).is_none(), "records never sent");
    }

    #[test]
    fn confirmed_records_are_forgotten_and_too_many_cannot_be_resumed() {
        let (mut a, mut b) = two();
        for i in 0..TELL_RECORDS {
            assert!(b.tell().is_none(), "{i}");
            b.open(&a.seal(b"x")).unwrap();
        }
        let got = b.tell().unwrap();
        assert!(got == TELL_RECORDS && b.tell().is_none());
        a.confirmed(got);
        assert!(a.kept.is_empty() && a.kept_bytes == 0);
        b.open(&a.seal(&vec![0; TELL_BYTES])).unwrap();
        assert!(b.tell().is_some(), "a big one is confirmed at once");
        for _ in 0..5 {
            a.seal(&vec![0; KEEP_BYTES / 4]);
        }
        assert!(a.kept_bytes <= KEEP_BYTES);
        assert!(a.missed(b.got()).is_none());
        a.keep_nothing();
        a.seal(b"x");
        assert!(a.kept.is_empty() && a.missed(0).is_none());
    }

    #[test]
    fn mac_shows_the_code() {
        let mac = Identity::from_seed([2; 32]);
        let phone = Identity::from_seed([1; 32]);
        let secret = [9u8; 32];
        let code = format!("violet-agent:1?r=https%3A%2F%2Fexample.apps.chariots.sh&k={}&s={}&n=Rose%27s%20Mac&o=m", b64url(&mac.public()), b64url(&secret));
        let inv = parse_invitation(&code).unwrap();
        assert!(inv.from_mac);
        assert_eq!(inv.relay, "https://example.apps.chariots.sh");
        assert_eq!(inv.name, "Rose's Mac");
        assert_eq!(inv.key, mac.public());
        let phone_code = format!("violet-agent:1?r=http://h:1&k={}&s={}&n=Moto", b64url(&phone.public()), b64url(&secret));
        assert!(!parse_invitation(&phone_code).unwrap().from_mac);
        assert!(parse_invitation("violet-agent:1?r=x&k=AA&s=BB").is_none());
        // Roles reversed: the phone, which read the code, proves it knows the secret.
        let room = pairing_room(&inv.secret);
        let p = offer(&phone, PHONE, PAIRING, &room, Some(&inv.secret));
        let hp = parse_hello(&p.message, &room).unwrap();
        assert!(proof_ok(&secret, &hp));
        let m = answer(&mac, MAC, PAIRING, &room, None, &hp.x);
        let hm = parse_hello(&m.message, &room).unwrap();
        assert_eq!(hm.ed, inv.key);
        let (pk, mk) = (phone.public(), mac.public());
        let mut a = complete(p, &hm, PHONE, &room, &pk, &mk).unwrap();
        let mut b = complete(m, &hp, MAC, &room, &pk, &mk).unwrap();
        assert_eq!(b.open(&a.seal(b"paired")).unwrap(), b"paired");
    }

    #[test]
    fn encodings() {
        assert_eq!(unb64url(&b64url(&[1, 2, 3, 250, 251])).unwrap(), vec![1, 2, 3, 250, 251]);
        assert_eq!(b64url(b"\xfb\xff"), "-_8");
        assert_eq!(unhex(&hex(&[0, 255, 16])).unwrap(), vec![0, 255, 16]);
    }
}
