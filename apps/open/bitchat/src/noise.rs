//! Private messages: Noise_XX_25519_ChaChaPoly_SHA256, as the bitchat apps
//! run it (iOS `Noise/NoiseProtocol.swift`, Android `noise/NoiseSession.kt`,
//! read on January 1, 2027; docs/bitchat-protocol.md "Private messages").
//!
//! - **The handshake** is plain XX with an empty prologue and empty payloads:
//!   `-> e`, `<- e, ee, s, es`, `-> s, se`. Each message is the whole payload
//!   of a type 0x10 packet addressed to the peer, unsigned. The static key is
//!   the X25519 "Noise" key the announce carries, so a peer's handshake must
//!   prove the key its peer ID is the hash of (`Sessions::handshake`).
//! - **Transport messages** are the payload of type 0x11 packets: the sender's
//!   nonce as 4 big-endian bytes, then ChaCha20-Poly1305 under the key for that
//!   direction, with the Noise nonce (4 zero bytes, then the counter as 8
//!   little-endian bytes) and no associated data. The receiver takes the nonce
//!   from the message and refuses one it has seen or one more than 1024 behind
//!   the newest (the apps' window), so packets may arrive out of order.
//! - **The plaintext** is a one-byte type, then its data (`PRIVATE_MESSAGE`:
//!   TLVs of a message ID and the text; `DELIVERED`, `READ`: the message ID).
//!
//! When both sides start a handshake at once, the one with the lower peer ID
//! keeps its own and ignores the other's first message; the other gives its
//! own up and answers (iOS `NoiseSessionManager`, the "deterministic
//! initiator role").
//!
//! golden vectors: tools/bitchat-noise-vectors runs iOS's own NoiseProtocol.swift
//! over fixed keys, and the tests below reproduce its messages byte for byte.
use ring::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::{digest, hmac};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const PROTOCOL: &[u8; 32] = b"Noise_XX_25519_ChaChaPoly_SHA256";
pub const PRIVATE_MESSAGE: u8 = 0x01;
pub const READ: u8 = 0x02;
pub const DELIVERED: u8 = 0x03;
/// The first handshake message is an ephemeral key alone.
pub const FIRST_LEN: usize = 32;
/// A handshake that has not finished by then is given up (iOS: 10 s).
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Text the legacy one-byte TLV carries (iOS and Android refuse more over Bluetooth).
pub const MAX_PRIVATE_TEXT: usize = 255;
const TAG: usize = 16;
const WINDOW: u64 = 1024;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Error {
    /// Too short, a bad key or a tag that does not verify.
    Invalid,
    /// A transport nonce seen already, or too old.
    Replay,
    /// The peer's static key is not the one its ID is the hash of.
    Identity,
}

fn wipe(b: &mut [u8]) {
    for x in b.iter_mut() {
        unsafe { core::ptr::write_volatile(x, 0) };
    }
}

fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut c = digest::Context::new(&digest::SHA256);
    for p in parts {
        c.update(p);
    }
    c.finish().as_ref().try_into().unwrap()
}

fn hmac256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key);
    let mut c = hmac::Context::with_key(&k);
    for p in parts {
        c.update(p);
    }
    c.sign().as_ref().try_into().unwrap()
}

/// Noise's HKDF: two or three 32-byte outputs.
fn hkdf(ck: &[u8; 32], ikm: &[u8], n: usize) -> [[u8; 32]; 3] {
    let mut temp = hmac256(ck, &[ikm]);
    let mut out = [[0u8; 32]; 3];
    out[0] = hmac256(&temp, &[&[1]]);
    out[1] = hmac256(&temp, &[&out[0], &[2]]);
    if n == 3 {
        out[2] = hmac256(&temp, &[&out[1], &[3]]);
    }
    wipe(&mut temp);
    out
}

fn chacha_nonce(n: u64) -> Nonce {
    let mut b = [0u8; 12];
    b[4..].copy_from_slice(&n.to_le_bytes());
    Nonce::assume_unique_for_key(b)
}

fn seal(key: &[u8; 32], n: u64, ad: &[u8], plaintext: &[u8]) -> Vec<u8> {
    let k = LessSafeKey::new(UnboundKey::new(&aead::CHACHA20_POLY1305, key).unwrap());
    let mut out = plaintext.to_vec();
    k.seal_in_place_append_tag(chacha_nonce(n), Aad::from(ad), &mut out).unwrap();
    out
}

fn open(key: &[u8; 32], n: u64, ad: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, Error> {
    if ciphertext.len() < TAG {
        return Err(Error::Invalid);
    }
    let k = LessSafeKey::new(UnboundKey::new(&aead::CHACHA20_POLY1305, key).unwrap());
    let mut buf = ciphertext.to_vec();
    let plain = k.open_in_place(chacha_nonce(n), Aad::from(ad), &mut buf).map_err(|_| Error::Invalid)?;
    Ok(plain.to_vec())
}

/// X25519 public keys of small order (the list iOS refuses): a DH with one
/// gives a value anyone can compute.
const LOW_ORDER: [[u8; 32]; 7] = [
    [0; 32],
    {
        let mut k = [0; 32];
        k[0] = 1;
        k
    },
    [0xe0, 0xeb, 0x7a, 0x7c, 0x3b, 0x41, 0xb8, 0xae, 0x16, 0x56, 0xe3, 0xfa, 0xf1, 0x9f, 0xc4, 0x6a, 0xda, 0x09, 0x8d, 0xeb, 0x9c, 0x32, 0xb1, 0xfd, 0x86, 0x62, 0x05, 0x16, 0x5f, 0x49, 0xb8, 0x00],
    [0x5f, 0x9c, 0x95, 0xbc, 0xa3, 0x50, 0x8c, 0x24, 0xb1, 0xd0, 0xb1, 0x55, 0x9c, 0x83, 0xef, 0x5b, 0x04, 0x44, 0x5c, 0xc4, 0x58, 0x1c, 0x8e, 0x86, 0xd8, 0x22, 0x4e, 0xdd, 0xd0, 0x9f, 0x11, 0x57],
    [0xec, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f],
    [0xed, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f],
    [0xee, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f],
];

fn public_key(b: &[u8]) -> Result<[u8; 32], Error> {
    let k: [u8; 32] = b.try_into().map_err(|_| Error::Invalid)?;
    if LOW_ORDER.contains(&k) {
        return Err(Error::Invalid);
    }
    Ok(k)
}

fn dh(secret: &[u8; 32], public: &[u8; 32]) -> Result<[u8; 32], Error> {
    let s = x25519_dalek::StaticSecret::from(*secret);
    let shared = s.diffie_hellman(&x25519_dalek::PublicKey::from(*public)).to_bytes();
    // All zero: a small-order point the list above missed.
    if shared.iter().all(|&b| b == 0) {
        return Err(Error::Invalid);
    }
    Ok(shared)
}

pub fn public_of(secret: &[u8; 32]) -> [u8; 32] {
    x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(*secret)).to_bytes()
}

/// Noise's SymmetricState with its CipherState.
struct Symmetric {
    ck: [u8; 32],
    h: [u8; 32],
    k: Option<[u8; 32]>,
    n: u64,
}
impl Symmetric {
    fn new() -> Symmetric {
        // The name is exactly 32 bytes: it is h as it is. The prologue is empty.
        let mut s = Symmetric { ck: *PROTOCOL, h: *PROTOCOL, k: None, n: 0 };
        s.mix_hash(&[]);
        s
    }
    fn mix_hash(&mut self, data: &[u8]) {
        self.h = sha256(&[&self.h, data]);
    }
    fn mix_key(&mut self, ikm: &[u8; 32]) {
        let mut o = hkdf(&self.ck, ikm, 2);
        self.ck = o[0];
        self.k = Some(o[1]);
        self.n = 0;
        for x in o.iter_mut() {
            wipe(x);
        }
    }
    fn encrypt_and_hash(&mut self, plaintext: &[u8]) -> Vec<u8> {
        let out = match &self.k {
            Some(k) => {
                let c = seal(k, self.n, &self.h, plaintext);
                self.n += 1;
                c
            }
            None => plaintext.to_vec(),
        };
        self.mix_hash(&out);
        out
    }
    fn decrypt_and_hash(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>, Error> {
        let out = match &self.k {
            Some(k) => {
                let p = open(k, self.n, &self.h, ciphertext)?;
                self.n += 1;
                p
            }
            None => ciphertext.to_vec(),
        };
        self.mix_hash(ciphertext);
        Ok(out)
    }
    /// The two transport keys: initiator to responder, then back.
    fn split(&self) -> ([u8; 32], [u8; 32]) {
        let o = hkdf(&self.ck, &[], 2);
        (o[0], o[1])
    }
}
impl Drop for Symmetric {
    fn drop(&mut self) {
        wipe(&mut self.ck);
        if let Some(k) = self.k.as_mut() {
            wipe(k);
        }
    }
}

/// One side of an XX handshake in progress.
pub struct Handshake {
    initiator: bool,
    sym: Symmetric,
    s: [u8; 32],
    e: [u8; 32],
    re: Option<[u8; 32]>,
    rs: Option<[u8; 32]>,
    /// Handshake messages done so far (0 to 3).
    step: u8,
}

impl Handshake {
    /// `s`: this phone's static (Noise) secret; `e`: 32 fresh random bytes.
    pub fn new(initiator: bool, s: &[u8; 32], e: &[u8; 32]) -> Handshake {
        Handshake { initiator, sym: Symmetric::new(), s: *s, e: *e, re: None, rs: None, step: 0 }
    }

    /// The next message this side sends, if it is this side's turn.
    pub fn write(&mut self) -> Option<Vec<u8>> {
        let mine = matches!((self.initiator, self.step), (true, 0) | (false, 1) | (true, 2));
        if !mine {
            return None;
        }
        let mut out = Vec::new();
        match self.step {
            0 => {
                let e = public_of(&self.e);
                self.sym.mix_hash(&e);
                out.extend_from_slice(&e);
            }
            1 => {
                let e = public_of(&self.e);
                self.sym.mix_hash(&e);
                out.extend_from_slice(&e);
                let re = self.re?;
                self.sym.mix_key(&dh(&self.e, &re).ok()?); // ee
                let s = public_of(&self.s);
                out.extend(self.sym.encrypt_and_hash(&s));
                self.sym.mix_key(&dh(&self.s, &re).ok()?); // es
            }
            _ => {
                let s = public_of(&self.s);
                out.extend(self.sym.encrypt_and_hash(&s));
                let re = self.re?;
                self.sym.mix_key(&dh(&self.s, &re).ok()?); // se
            }
        }
        out.extend(self.sym.encrypt_and_hash(&[])); // the empty payload
        self.step += 1;
        Some(out)
    }

    /// The peer's next message. A message that does not verify leaves the
    /// handshake as it was.
    pub fn read(&mut self, m: &[u8]) -> Result<(), Error> {
        let theirs = matches!((self.initiator, self.step), (false, 0) | (true, 1) | (false, 2));
        if !theirs {
            return Err(Error::Invalid);
        }
        let saved = (self.sym.ck, self.sym.h, self.sym.k, self.sym.n, self.re, self.rs);
        let r = self.read_advancing(m);
        if r.is_err() {
            (self.sym.ck, self.sym.h, self.sym.k, self.sym.n, self.re, self.rs) = saved;
        }
        r
    }
    fn read_advancing(&mut self, m: &[u8]) -> Result<(), Error> {
        let mut at = 0;
        let mut take = |n: usize| -> Result<&[u8], Error> {
            let s = m.get(at..at + n).ok_or(Error::Invalid)?;
            at += n;
            Ok(s)
        };
        match self.step {
            0 => {
                let re = public_key(take(32)?)?;
                self.sym.mix_hash(&re);
                self.re = Some(re);
            }
            1 => {
                let re = public_key(take(32)?)?;
                self.sym.mix_hash(&re);
                self.re = Some(re);
                self.sym.mix_key(&dh(&self.e, &re)?); // ee
                let rs = public_key(&self.sym.decrypt_and_hash(take(32 + TAG)?)?)?;
                self.rs = Some(rs);
                self.sym.mix_key(&dh(&self.e, &rs)?); // es
            }
            _ => {
                let rs = public_key(&self.sym.decrypt_and_hash(take(32 + TAG)?)?)?;
                self.rs = Some(rs);
                self.sym.mix_key(&dh(&self.e, &rs)?); // se
            }
        }
        let rest = &m[at..];
        self.sym.decrypt_and_hash(rest)?; // the payload, empty or not
        self.step += 1;
        Ok(())
    }

    pub fn done(&self) -> bool {
        self.step == 3
    }
    pub fn remote_static(&self) -> Option<[u8; 32]> {
        self.rs
    }
    pub fn hash(&self) -> [u8; 32] {
        self.sym.h
    }
    /// The transport, once all three messages are done.
    pub fn transport(&self) -> Option<Transport> {
        if !self.done() {
            return None;
        }
        let (a, b) = self.sym.split();
        let (send, recv) = if self.initiator { (a, b) } else { (b, a) };
        Some(Transport { send, recv, next: 0, newest: None, seen: [0; (WINDOW / 64) as usize] })
    }
}
impl Drop for Handshake {
    fn drop(&mut self) {
        wipe(&mut self.e);
        wipe(&mut self.s);
    }
}

/// The keys of an established session, with the apps' wire format.
pub struct Transport {
    send: [u8; 32],
    recv: [u8; 32],
    next: u64,
    /// The newest nonce received, and which of the WINDOW before it were seen.
    newest: Option<u64>,
    seen: [u64; (WINDOW / 64) as usize],
}
impl Transport {
    /// The 4-byte nonce, then the sealed plaintext.
    pub fn encrypt(&mut self, plaintext: &[u8]) -> Option<Vec<u8>> {
        // The nonce on the wire is four bytes: past that, a new handshake.
        if self.next >= u32::MAX as u64 {
            return None;
        }
        let n = self.next;
        self.next += 1;
        let mut out = (n as u32).to_be_bytes().to_vec();
        out.extend(seal(&self.send, n, &[], plaintext));
        Some(out)
    }

    pub fn decrypt(&mut self, m: &[u8]) -> Result<Vec<u8>, Error> {
        if m.len() < 4 + TAG {
            return Err(Error::Invalid);
        }
        let n = u32::from_be_bytes(m[..4].try_into().unwrap()) as u64;
        if !self.fresh(n) {
            return Err(Error::Replay);
        }
        let plain = open(&self.recv, n, &[], &m[4..])?;
        // Only a message that verified moves the window.
        self.mark(n);
        Ok(plain)
    }
    fn bit(n: u64) -> (usize, u64) {
        (((n / 64) % (WINDOW / 64)) as usize, 1 << (n % 64))
    }
    fn fresh(&self, n: u64) -> bool {
        match self.newest {
            None => true,
            Some(top) if n > top => true,
            Some(top) if top - n >= WINDOW => false,
            Some(_) => {
                let (w, b) = Self::bit(n);
                self.seen[w] & b == 0
            }
        }
    }
    fn mark(&mut self, n: u64) {
        let top = self.newest.unwrap_or(0);
        if self.newest.is_none() || n > top {
            // Clear the words the window moves past.
            let from = if self.newest.is_none() { 0 } else { top / 64 + 1 };
            let to = n / 64;
            if to.saturating_sub(from) >= WINDOW / 64 {
                self.seen = [0; (WINDOW / 64) as usize];
            } else {
                for w in from..=to {
                    self.seen[(w % (WINDOW / 64)) as usize] = 0;
                }
            }
            self.newest = Some(n);
        }
        let (w, b) = Self::bit(n);
        self.seen[w] |= b;
    }
}
impl Drop for Transport {
    fn drop(&mut self) {
        wipe(&mut self.send);
        wipe(&mut self.recv);
    }
}

// ---- the payloads ----

/// A private message: TLV 0x00 the message ID, 0x01 the text (one-byte lengths).
pub fn private_message(id: &str, text: &str) -> Option<Vec<u8>> {
    let (id, text) = (id.as_bytes(), text.as_bytes());
    if id.len() > 255 || text.len() > MAX_PRIVATE_TEXT {
        return None;
    }
    let mut out = vec![PRIVATE_MESSAGE, 0x00, id.len() as u8];
    out.extend_from_slice(id);
    out.extend_from_slice(&[0x01, text.len() as u8]);
    out.extend_from_slice(text);
    Some(out)
}

/// What a decrypted plaintext says.
#[derive(Debug, PartialEq, Eq)]
pub enum Payload {
    Message { id: String, text: String },
    Delivered(String),
    Read(String),
    /// A type this app does not handle (files, groups, voice ...).
    Other(u8),
}

pub fn payload(plain: &[u8]) -> Option<Payload> {
    let (&kind, data) = plain.split_first()?;
    let utf8 = |b: &[u8]| String::from_utf8(b.to_vec()).ok();
    Some(match kind {
        PRIVATE_MESSAGE => {
            let (mut id, mut text) = (None, None);
            let mut at = 0;
            while at + 2 <= data.len() {
                let (t, n) = (data[at], data[at + 1] as usize);
                let v = data.get(at + 2..at + 2 + n)?;
                match t {
                    0x00 => id = utf8(v),
                    0x01 => text = utf8(v),
                    // 0x02: extended content, a two-byte length (Nostr only); not on Bluetooth.
                    _ => return None,
                }
                at += 2 + n;
            }
            Payload::Message { id: id?, text: text? }
        }
        DELIVERED => Payload::Delivered(utf8(data)?),
        READ => Payload::Read(utf8(data)?),
        k => Payload::Other(k),
    })
}

/// A receipt for a message: its type, then the ID.
pub fn receipt(kind: u8, id: &str) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend_from_slice(id.as_bytes());
    out
}

// ---- the sessions, one per peer ----

enum State {
    Handshaking { hs: Handshake, since: Instant },
    Open(Transport),
}

/// What the caller sends or shows after a step.
#[derive(Debug, PartialEq)]
pub enum Out {
    /// A handshake message for the peer (a type 0x10 packet).
    Handshake([u8; 8], Vec<u8>),
    /// An encrypted payload for the peer (a type 0x11 packet).
    Encrypted([u8; 8], Vec<u8>),
    /// A session is open: queued plaintexts have been sent.
    Opened([u8; 8]),
    /// What a peer sent, decrypted.
    Received([u8; 8], Payload),
    /// A handshake failed or timed out; what was queued for the peer is dropped.
    Failed([u8; 8], Vec<Vec<u8>>),
}

/// This phone's Noise sessions: its static secret, its ID, and per peer a
/// handshake or an open transport and what waits to be sent on it.
pub struct Sessions {
    s: [u8; 32],
    me: [u8; 8],
    peers: HashMap<[u8; 8], State>,
    queued: HashMap<[u8; 8], Vec<Vec<u8>>>,
}

impl Sessions {
    pub fn new(static_secret: &[u8; 32], me: [u8; 8]) -> Sessions {
        Sessions { s: *static_secret, me, peers: HashMap::new(), queued: HashMap::new() }
    }

    pub fn is_open(&self, peer: &[u8; 8]) -> bool {
        matches!(self.peers.get(peer), Some(State::Open(_)))
    }

    /// Send `plain` to `peer`: at once on an open session, else once one is
    /// open (this side starts the handshake; `fresh` is 32 random bytes for
    /// its ephemeral key).
    pub fn send(&mut self, peer: [u8; 8], plain: Vec<u8>, fresh: &[u8; 32], now: Instant) -> Vec<Out> {
        if let Some(State::Open(t)) = self.peers.get_mut(&peer) {
            return match t.encrypt(&plain) {
                Some(c) => vec![Out::Encrypted(peer, c)],
                None => {
                    // The nonce ran out: a new session.
                    self.peers.remove(&peer);
                    self.send(peer, plain, fresh, now)
                }
            };
        }
        self.queued.entry(peer).or_default().push(plain);
        if self.peers.contains_key(&peer) {
            return Vec::new(); // a handshake is under way
        }
        let mut hs = Handshake::new(true, &self.s, fresh);
        let m = hs.write().unwrap();
        self.peers.insert(peer, State::Handshaking { hs, since: now });
        vec![Out::Handshake(peer, m)]
    }

    /// Start a handshake with `peer` with nothing to send yet (a packet came
    /// for a session this side does not have). Nothing if one is under way.
    pub fn start(&mut self, peer: [u8; 8], fresh: &[u8; 32], now: Instant) -> Vec<Out> {
        if self.peers.contains_key(&peer) {
            return Vec::new();
        }
        let mut hs = Handshake::new(true, &self.s, fresh);
        let m = hs.write().unwrap();
        self.peers.insert(peer, State::Handshaking { hs, since: now });
        vec![Out::Handshake(peer, m)]
    }

    /// A handshake message from `peer`, whose Noise key hashes to its ID
    /// (proto::peer_id). `fresh`: 32 random bytes, used if this side answers.
    pub fn handshake(&mut self, peer: [u8; 8], m: &[u8], fresh: &[u8; 32], now: Instant) -> Vec<Out> {
        let first = m.len() == FIRST_LEN;
        let initiating = matches!(self.peers.get(&peer), Some(State::Handshaking { hs, .. }) if hs.initiator && hs.step == 1);
        if first {
            if initiating && self.me < peer {
                // Both started: the lower ID keeps its own.
                return Vec::new();
            }
            // A new session (or the peer started again): answer it.
            let mut hs = Handshake::new(false, &self.s, fresh);
            if hs.read(m).is_err() {
                return Vec::new();
            }
            let Some(reply) = hs.write() else { return Vec::new() };
            self.peers.insert(peer, State::Handshaking { hs, since: now });
            return vec![Out::Handshake(peer, reply)];
        }
        let Some(State::Handshaking { hs, .. }) = self.peers.get_mut(&peer) else {
            // An open session is not torn down by handshake bytes no one verified.
            return Vec::new();
        };
        if hs.read(m).is_err() {
            return Vec::new();
        }
        // The key it proved must be the one its ID names.
        let proved = hs.remote_static().map(|k| crate::proto::peer_id(&k) == peer).unwrap_or(false);
        if !proved {
            self.peers.remove(&peer);
            return vec![Out::Failed(peer, self.queued.remove(&peer).unwrap_or_default())];
        }
        let mut out = Vec::new();
        if let Some(m3) = hs.write() {
            out.push(Out::Handshake(peer, m3));
        }
        let Some(mut t) = hs.transport() else { return out };
        out.push(Out::Opened(peer));
        for plain in self.queued.remove(&peer).unwrap_or_default() {
            if let Some(c) = t.encrypt(&plain) {
                out.push(Out::Encrypted(peer, c));
            }
        }
        self.peers.insert(peer, State::Open(t));
        out
    }

    /// An encrypted payload from `peer`. One that does not verify is dropped
    /// and leaves the session as it is; with no session, None (the caller may
    /// start one).
    pub fn decrypt(&mut self, peer: [u8; 8], m: &[u8]) -> Option<Result<Payload, Error>> {
        let Some(State::Open(t)) = self.peers.get_mut(&peer) else { return None };
        Some(t.decrypt(m).and_then(|p| payload(&p).ok_or(Error::Invalid)))
    }

    /// Handshakes that took too long.
    pub fn expire(&mut self, now: Instant) -> Vec<Out> {
        let late: Vec<[u8; 8]> = self
            .peers
            .iter()
            .filter(|(_, s)| matches!(s, State::Handshaking { since, .. } if now.duration_since(*since) >= HANDSHAKE_TIMEOUT))
            .map(|(p, _)| *p)
            .collect();
        late.into_iter()
            .map(|p| {
                self.peers.remove(&p);
                Out::Failed(p, self.queued.remove(&p).unwrap_or_default())
            })
            .collect()
    }

    /// A peer went away (it left, or was not heard from): its session goes.
    pub fn forget(&mut self, peer: &[u8; 8]) {
        self.peers.remove(peer);
        self.queued.remove(peer);
    }
}
impl Drop for Sessions {
    fn drop(&mut self) {
        wipe(&mut self.s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::peer_id;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }
    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    // bitchat iOS's NoiseProtocol.swift (0de3a36, December 30, 2026) over fixed keys:
    // tools/bitchat-noise-vectors. Static keys 0x11.. and 0x33.., ephemeral 0x22.. and 0x44..
    const MSG1: &str = "0faa684ed28867b97f4a6a2dee5df8ce974e76b7018e3f22a1c4cf2678570f20";
    const MSG2: &str = "ff2ee45601ec1b67310c7790404585ae697331eee1c1f8cf2419731c1fff3e6b5cda1c2d8029877d73fad62823946ccd0c5da35c129100f43d33a59cf19ea8fcdcc0e3e57a6099ef8d8c471633442810a99edb7da3ca516b038ed0156b450aa1";
    const MSG3: &str = "f4e4988e97bdcbf0f799d02dd2242624bda72d200e97e322c4f723213896a31eb29e17e6915bc06de3d67746da5395fe08bd7194f8e61f2eca7b0de2e0dfa87d";
    const HASH: &str = "0e8437c2e82def6ded29eb65663dc6e025716aca43a16a2a8a8a8f1d421c64d4";
    const I_TO_R_0: &str = "000000002646b4cdf21cfce12180f287ec123f0384c1def03845980d70b53e5dff93c0f3b753964615ec70ce92b937a7906dc7d3ee3606";
    const I_TO_R_1: &str = "00000001f8a07b93159481817516f58be2ea49e1802c86351493";
    const R_TO_I_0: &str = "000000007bf37f2f879049f99d6179a70b1f5f7ffe02ab7a4cb63665460711a465";
    /// bitchat's wire-format vectors (docs/wire-format-test-vectors.json, privateMessagePacket).
    const PM_VECTOR: &str = "01000c6d73672d7665632d30303031011268656c6c6f2066726f6d2062697463686174";

    #[test]
    fn the_handshake_is_ios_noise_byte_for_byte() {
        assert_eq!(hex(&public_of(&[0x11; 32])), "7b4e909bbe7ffe44c465a220037d608ee35897d31ef972f07f74892cb0f73f13");
        let mut i = Handshake::new(true, &[0x11; 32], &[0x22; 32]);
        let mut r = Handshake::new(false, &[0x33; 32], &[0x44; 32]);
        let m1 = i.write().unwrap();
        assert_eq!(hex(&m1), MSG1);
        r.read(&m1).unwrap();
        let m2 = r.write().unwrap();
        assert_eq!(hex(&m2), MSG2);
        i.read(&m2).unwrap();
        let m3 = i.write().unwrap();
        assert_eq!(hex(&m3), MSG3);
        r.read(&m3).unwrap();
        assert_eq!(hex(&i.hash()), HASH);
        assert_eq!(i.hash(), r.hash());
        assert_eq!(i.remote_static(), Some(public_of(&[0x33; 32])));
        assert_eq!(r.remote_static(), Some(public_of(&[0x11; 32])));
        // Transport: what iOS sent decrypts, and what we send is what iOS sends.
        let (mut ti, mut tr) = (i.transport().unwrap(), r.transport().unwrap());
        assert_eq!(hex(&ti.encrypt(&unhex(PM_VECTOR)).unwrap()), I_TO_R_0);
        assert_eq!(hex(&ti.encrypt(b"second").unwrap()), I_TO_R_1);
        assert_eq!(hex(&tr.encrypt(&receipt(DELIVERED, "msg-vec-0001")).unwrap()), R_TO_I_0);
        // Out of order, as iOS checked too; a replay is refused.
        assert_eq!(tr.decrypt(&unhex(I_TO_R_1)).unwrap(), b"second");
        let pm = tr.decrypt(&unhex(I_TO_R_0)).unwrap();
        assert_eq!(payload(&pm), Some(Payload::Message { id: "msg-vec-0001".into(), text: "hello from bitchat".into() }));
        assert_eq!(tr.decrypt(&unhex(I_TO_R_0)), Err(Error::Replay));
        assert_eq!(payload(&ti.decrypt(&unhex(R_TO_I_0)).unwrap()), Some(Payload::Delivered("msg-vec-0001".into())));
    }

    #[test]
    fn payloads_match_bitchats_wire_vectors() {
        assert_eq!(hex(&private_message("msg-vec-0001", "hello from bitchat").unwrap()), PM_VECTOR);
        assert_eq!(hex(&receipt(READ, "msg-vec-0001")), "026d73672d7665632d30303031");
        assert_eq!(hex(&receipt(DELIVERED, "msg-vec-0001")), "036d73672d7665632d30303031");
        assert_eq!(payload(&unhex("026d73672d7665632d30303031")), Some(Payload::Read("msg-vec-0001".into())));
        assert_eq!(payload(&[0x20, 1, 2]), Some(Payload::Other(0x20)));
        assert!(private_message("x", &"a".repeat(256)).is_none(), "the one-byte TLV holds 255");
        assert_eq!(payload(&[PRIVATE_MESSAGE, 0x00, 2, b'i', b'd']), None, "no text");
    }

    #[test]
    fn tampering_and_bad_keys_are_refused_and_leave_the_handshake_as_it_was() {
        let mut i = Handshake::new(true, &[0x11; 32], &[0x22; 32]);
        let mut r = Handshake::new(false, &[0x33; 32], &[0x44; 32]);
        r.read(&i.write().unwrap()).unwrap();
        let m2 = r.write().unwrap();
        let mut bad = m2.clone();
        bad[40] ^= 1; // inside the encrypted static key
        assert_eq!(i.read(&bad), Err(Error::Invalid));
        assert_eq!(i.read(&m2[..60]), Err(Error::Invalid), "short");
        i.read(&m2).unwrap(); // the real one still goes through
        // A small-order ephemeral key is refused.
        let mut r2 = Handshake::new(false, &[0x33; 32], &[0x44; 32]);
        assert_eq!(r2.read(&[0u8; 32]), Err(Error::Invalid));
        assert_eq!(r2.read(&LOW_ORDER[4]), Err(Error::Invalid));
        // Transport: a flipped bit, a short message.
        let m3 = i.write().unwrap();
        r.read(&m3).unwrap();
        let (mut ti, mut tr) = (i.transport().unwrap(), r.transport().unwrap());
        let mut c = ti.encrypt(b"hi").unwrap();
        c[6] ^= 1;
        assert_eq!(tr.decrypt(&c), Err(Error::Invalid));
        assert_eq!(tr.decrypt(&[0, 0, 0, 0, 1]), Err(Error::Invalid));
        let c = ti.encrypt(b"hi").unwrap();
        assert_eq!(tr.decrypt(&c).unwrap(), b"hi", "a failed message does not spend the window");
    }

    #[test]
    fn the_replay_window_takes_late_packets_and_refuses_old_and_repeated_ones() {
        let mut i = Handshake::new(true, &[1; 32], &[2; 32]);
        let mut r = Handshake::new(false, &[3; 32], &[4; 32]);
        r.read(&i.write().unwrap()).unwrap();
        i.read(&r.write().unwrap()).unwrap();
        r.read(&i.write().unwrap()).unwrap();
        let (mut ti, mut tr) = (i.transport().unwrap(), r.transport().unwrap());
        let sent: Vec<Vec<u8>> = (0..1100).map(|k| ti.encrypt(format!("{k}").as_bytes()).unwrap()).collect();
        assert!(tr.decrypt(&sent[1099]).is_ok());
        assert!(tr.decrypt(&sent[100]).is_ok(), "999 behind: inside the window");
        assert_eq!(tr.decrypt(&sent[100]), Err(Error::Replay));
        assert_eq!(tr.decrypt(&sent[50]), Err(Error::Replay), "1049 behind: too old");
        for k in 101..1099 {
            assert!(tr.decrypt(&sent[k]).is_ok(), "{k}");
        }
        assert_eq!(tr.decrypt(&sent[1098]), Err(Error::Replay));
    }

    fn pair() -> (Sessions, [u8; 8], Sessions, [u8; 8]) {
        let (sa, sb) = ([0x11; 32], [0x33; 32]);
        let (a, b) = (peer_id(&public_of(&sa)), peer_id(&public_of(&sb)));
        (Sessions::new(&sa, a), a, Sessions::new(&sb, b), b)
    }
    /// Carries one side's outputs to the other; returns what the other showed.
    fn carry(out: Vec<Out>, from: [u8; 8], to: &mut Sessions, now: Instant) -> (Vec<Out>, Vec<Payload>) {
        let (mut back, mut shown) = (Vec::new(), Vec::new());
        for o in out {
            match o {
                Out::Handshake(_, m) => back.extend(to.handshake(from, &m, &[0x55; 32], now)),
                Out::Encrypted(_, c) => shown.push(to.decrypt(from, &c).unwrap().unwrap()),
                _ => {}
            }
        }
        (back, shown)
    }

    #[test]
    fn a_message_waits_for_the_handshake_and_both_ways_then_work() {
        let (mut a, ida, mut b, idb) = pair();
        let now = Instant::now();
        let out = a.send(idb, private_message("1", "hello").unwrap(), &[0x22; 32], now);
        assert!(matches!(&out[..], [Out::Handshake(p, m)] if *p == idb && m.len() == FIRST_LEN));
        let (to_a, _) = carry(out, ida, &mut b, now); // b answers
        let (to_b, _) = carry(to_a, idb, &mut a, now); // a finishes and sends what was queued
        assert!(a.is_open(&idb));
        let (_, shown) = carry(to_b, ida, &mut b, now);
        assert!(b.is_open(&ida));
        assert_eq!(shown, vec![Payload::Message { id: "1".into(), text: "hello".into() }]);
        let back = b.send(ida, receipt(DELIVERED, "1"), &[0; 32], now);
        let (_, shown) = carry(back, idb, &mut a, now);
        assert_eq!(shown, vec![Payload::Delivered("1".into())]);
    }

    #[test]
    fn crossed_handshakes_settle_on_the_lower_ids() {
        let (mut a, ida, mut b, idb) = pair();
        let now = Instant::now();
        let from_a = a.send(idb, private_message("1", "from a").unwrap(), &[0x22; 32], now);
        let from_b = b.send(ida, private_message("2", "from b").unwrap(), &[0x44; 32], now);
        // Both first messages cross; the higher ID yields and answers.
        let (low, high) = if ida < idb { (ida, idb) } else { (idb, ida) };
        let (at_b, at_a) = (carry(from_a, ida, &mut b, now).0, carry(from_b, idb, &mut a, now).0);
        let (lows_answer, highs_answer) = if low == ida { (at_a, at_b) } else { (at_b, at_a) };
        assert!(lows_answer.is_empty(), "the lower ID ignores the other's first message");
        assert_eq!(highs_answer.len(), 1);
        let _ = high;
        // Carry on until both are open; both queued messages arrive.
        let mut shown = Vec::new();
        let (mut to_low, mut to_high) = (highs_answer, Vec::new());
        for _ in 0..4 {
            let (lo, hi) = if low == ida { (&mut a, &mut b) } else { (&mut b, &mut a) };
            let (h, s1) = carry(std::mem::take(&mut to_low), if low == ida { idb } else { ida }, lo, now);
            to_high.extend(h);
            shown.extend(s1);
            let (l, s2) = carry(std::mem::take(&mut to_high), low, hi, now);
            to_low.extend(l);
            shown.extend(s2);
        }
        assert!(a.is_open(&idb) && b.is_open(&ida));
        assert_eq!(shown.len(), 2, "{shown:?}");
    }

    #[test]
    fn a_handshake_whose_key_is_not_the_peers_id_fails() {
        let (mut a, _ida, mut b, idb) = pair();
        let now = Instant::now();
        let impostor = [9u8; 8];
        // b answers, but a thinks it talks to `impostor`.
        let out = a.send(impostor, private_message("1", "x").unwrap(), &[0x22; 32], now);
        let Out::Handshake(_, m1) = &out[0] else { panic!() };
        let reply = b.handshake(peer_id(&public_of(&[0x11; 32])), m1, &[0x44; 32], now);
        let Out::Handshake(_, m2) = &reply[0] else { panic!() };
        let got = a.handshake(impostor, m2, &[0; 32], now);
        assert!(matches!(&got[..], [Out::Failed(p, q)] if *p == impostor && q.len() == 1));
        assert!(!a.is_open(&impostor) && !a.is_open(&idb));
    }

    #[test]
    fn handshakes_time_out_and_open_sessions_ignore_stray_handshake_bytes() {
        let (mut a, ida, mut b, idb) = pair();
        let now = Instant::now();
        let out = a.send(idb, private_message("1", "x").unwrap(), &[0x22; 32], now);
        assert!(a.expire(now + Duration::from_secs(5)).is_empty());
        assert!(matches!(&a.expire(now + HANDSHAKE_TIMEOUT)[..], [Out::Failed(p, q)] if *p == idb && q.len() == 1));
        // Again, to the end; then a garbage second message leaves the session open.
        let out2 = a.send(idb, private_message("2", "y").unwrap(), &[0x22; 32], now);
        let _ = out;
        let (to_a, _) = carry(out2, ida, &mut b, now);
        let (to_b, _) = carry(to_a, idb, &mut a, now);
        carry(to_b, ida, &mut b, now);
        assert!(b.is_open(&ida));
        assert!(b.handshake(ida, &[7u8; 96], &[0; 32], now).is_empty());
        assert!(b.is_open(&ida));
        // A fresh first message from the peer (it restarted) is answered with a new session.
        let mut c = Handshake::new(true, &[0x11; 32], &[0x66; 32]);
        let again = b.handshake(ida, &c.write().unwrap(), &[0x77; 32], now);
        assert!(matches!(&again[..], [Out::Handshake(..)]));
        assert!(!b.is_open(&ida));
    }
}
