//! A software access point for Radio's station (join.rs over wlan_axi.rs),
//! plugged into the firmware's register model (`radio_io::Air`). It answers
//! what a WPA3 or 802.1X access point answers:
//!
//! - SAE, in one of two ways. `Sae::Vector` is IEEE 802.11-2020 Annex J.10:
//!   it checks that the station's commit is the annex's (the station draws
//!   the annex's rand and mask), answers with the annex's peer commit, and
//!   confirms with the annex's KCK through BearSSL's HMAC-SHA-256, so the
//!   station is checked against published numbers, not against itself.
//!   `Sae::Peer` runs a second sae.rs instance as the access point (any
//!   password, hash-to-element, anti-clogging tokens, a wrong password).
//! - Open System authentication and association, recording the elements the
//!   station sent (its RSN and RSN Extension elements).
//! - EAP over EAPOL as an authenticator with its own RADIUS-like server:
//!   PEAPv0 with MSCHAPv2 and EAP-TLS, its TLS on BearSSL's server engine
//!   (eap_server.c), fragmenting and reassembling as hostapd does. A client
//!   certificate it does not trust gets a fatal unknown_ca alert and then
//!   EAP-Failure, as FreeRADIUS answers.
//!
//! `Many` puts several access points on the air, each answering frames to
//! its own address.
//!
//! It keeps the keys it derived (the SAE PMK and PMKID, the EAP MSK) for the
//! test to compare with what the station hands to its 4-way handshake.
use super::sae;
use std::cell::RefCell;
use std::rc::Rc;

// IEEE 802.11-2020 Annex J.10 (as hostap's common_module_tests.c carries it).
pub const J10_STA: [u8; 6] = [0x4d, 0x3f, 0x2f, 0xff, 0xe3, 0x87];
pub const J10_AP: [u8; 6] = [0xa5, 0xd8, 0xaa, 0x95, 0x8e, 0x3c];
pub const J10_PASSWORD: &[u8] = b"mekmitasdigoat";
pub const J10_RAND: &str = "992465fd3daa3c60aa6565b7f62a2a7f2e12dd12f198faf4fbed89d7ff1ace94";
pub const J10_MASK: &str = "9507a90f777a044d6a0830b91ea3d5dd70bece44e1acffb86983b5e1bf9fb322";
pub const J10_LOCAL_COMMIT: &str = "13002e2c0f0db52440ad146d967114ce005ce1eab0aa2c2e5c2871b774f6c2575c65d5ad9e00829707aa36ba8b859738fc961d08243505f47c035376d7ac4bc8d7b95083bf43827d0fc31ed778dd3671fd21a46d1091d64b6f9a1e1272621325dbe1";
pub const J10_PEER_COMMIT: &str = "1300591b96f3397fb945100848e7b550543b6720d88337ee93fc49fd6df7e08b5223e71b9bb048d3873f20556953a96c91536fd8ee6ca9b4a68a148b056a909be03e83ae208f60f8ef5537858074db06687032399862999b511e0a1552a5fea317c2";
pub const J10_KCK: &str = "1e733f6d9bd53256287304338831b09a39406d121017073a5c30db36f36cb81a";
pub const J10_PMK: &str = "4e4dfab1a2dd8ac1a91790f953faaa452ae5c6873ab75b63605ba663f8a7fe59";
pub const J10_PMKID: &str = "8747a600eea3f9f22475df58ca1e5498";

pub fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

extern "C" {
    fn test_hmac_sha256(key: *const u8, key_len: usize, data: *const u8, len: usize, out: *mut u8);
    fn eap_srv_size() -> usize;
    fn eap_srv_open(mem: *mut u8, cert: *const u8, cert_len: usize, key: *const u8, key_len: usize, ca: *const u8, ca_len: usize, entropy: *const u8, entropy_len: usize) -> i32;
    fn eap_srv_input(mem: *mut u8, data: *const u8, len: usize) -> i32;
    fn eap_srv_output(mem: *mut u8, out: *mut u8, max: usize) -> usize;
    fn eap_srv_established(mem: *mut u8) -> i32;
    fn eap_srv_export(mem: *mut u8, out: *mut u8, len: usize) -> i32;
    fn eap_srv_write(mem: *mut u8, data: *const u8, len: usize) -> i32;
    fn eap_srv_read(mem: *mut u8, out: *mut u8, max: usize) -> usize;
    fn eap_srv_cbc_only(on: i32);
}

fn hmac256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let data = parts.concat();
    let mut out = [0u8; 32];
    unsafe { test_hmac_sha256(key.as_ptr(), key.len(), data.as_ptr(), data.len(), out.as_mut_ptr()) };
    out
}

/// How the access point does SAE.
pub enum Sae {
    /// Annex J.10's peer.
    Vector,
    /// A second sae.rs instance with this password; `h2e` its password
    /// element method; `token`: demand an anti-clogging token first.
    Peer { password: Vec<u8>, h2e: bool, token: bool, state: Option<sae::Sae>, tokens_sent: u32 },
    /// Never answers.
    Silent,
}

/// The access point's server for 802.1X.
pub struct Server {
    /// eap.rs TYPE_PEAP or TYPE_TLS.
    pub method: u8,
    pub cert: Vec<u8>,
    pub key: Vec<u8>,
    /// EAP-TLS: the authority client certificates must chain to.
    pub client_ca: Option<Vec<u8>>,
    /// PEAP: the account inside the tunnel.
    pub user: Vec<u8>,
    pub password: Vec<u8>,
    /// The most TLS bytes per EAP request.
    pub fragment: usize,
    /// What the station sent as its identity before the tunnel.
    pub outer: Vec<u8>,
    /// The inner identity (PEAP).
    pub inner: Vec<u8>,
    id: u8,
    tls: Vec<u64>,
    open: bool,
    rx: Vec<u8>,
    tx: Vec<u8>,
    tx_total: usize,
    tx_first: bool,
    stage: u8,
    challenge: [u8; 16],
    pub msk: Option<[u8; 64]>,
    pub refused: bool,
    /// Offer only CBC suites (eap_server.c `eap_srv_cbc_only`).
    pub cbc_only: bool,
}

impl Server {
    pub fn new(method: u8, cert: Vec<u8>, key: Vec<u8>) -> Server {
        Server {
            method,
            cert,
            key,
            client_ca: None,
            user: Vec::new(),
            password: Vec::new(),
            fragment: 1000,
            outer: Vec::new(),
            inner: Vec::new(),
            id: 0,
            tls: vec![0u64; unsafe { eap_srv_size() } / 8 + 1],
            open: false,
            rx: Vec::new(),
            tx: Vec::new(),
            tx_total: 0,
            tx_first: true,
            stage: 0,
            challenge: [0x5c; 16],
            msk: None,
            refused: false,
            cbc_only: false,
        }
    }
    fn mem(&mut self) -> *mut u8 {
        self.tls.as_mut_ptr() as *mut u8
    }
}

pub struct Ap {
    pub bssid: [u8; 6],
    pub station: [u8; 6],
    pub sae: Sae,
    pub server: Option<Server>,
    /// The elements of the station's association request, as sent.
    pub association: Option<Vec<u8>>,
    /// SAE frames the station sent.
    pub sae_frames: Vec<Vec<u8>>,
    pub pmk: Option<[u8; 32]>,
    pub pmkid: Option<[u8; 16]>,
    pub log: Vec<String>,
}

impl Ap {
    pub fn new(bssid: [u8; 6], station: [u8; 6], sae: Sae, server: Option<Server>) -> Rc<RefCell<Ap>> {
        Rc::new(RefCell::new(Ap {
            bssid,
            station,
            sae,
            server,
            association: None,
            sae_frames: Vec::new(),
            pmk: None,
            pmkid: None,
            log: Vec::new(),
        }))
    }

    /// A management frame to the station: header and `body`.
    fn frame(&self, subtype: u8, body: &[u8]) -> Vec<u8> {
        let mut f = vec![0u8; 24];
        f[0] = subtype;
        f[4..10].copy_from_slice(&self.station);
        f[10..16].copy_from_slice(&self.bssid);
        f[16..22].copy_from_slice(&self.bssid);
        f.extend_from_slice(body);
        f
    }

    fn management(&mut self, frame: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!(&frame[4..10], &self.bssid, "to this access point");
        assert_eq!(&frame[10..16], &self.station);
        match frame[0] {
            0xb0 if frame[24..26] == [0, 0] => vec![self.frame(0xb0, &[0, 0, 2, 0, 0, 0])],
            0xb0 if frame[24..26] == [3, 0] => {
                self.sae_frames.push(frame[24..].to_vec());
                self.sae_frame(&frame[24..])
            }
            0x00 => {
                self.association = Some(frame[28..].to_vec());
                vec![self.frame(0x10, &[0x11, 0, 0, 0, 3, 0xc0])]
            }
            other => panic!("the station sent management frame {other:#x}"),
        }
    }

    fn sae_frame(&mut self, body: &[u8]) -> Vec<Vec<u8>> {
        let (seq, status, rest) = (u16::from_le_bytes([body[2], body[3]]), u16::from_le_bytes([body[4], body[5]]), &body[6..]);
        let mut out = Vec::new();
        match &mut self.sae {
            Sae::Silent => {}
            Sae::Vector => {
                let local = hex(J10_LOCAL_COMMIT);
                let peer = hex(J10_PEER_COMMIT);
                let kck = hex(J10_KCK);
                if seq == 1 {
                    assert_eq!(status, 0);
                    assert_eq!(rest, &local[..], "the station's commit is Annex J.10's");
                    out.push([&[3, 0, 1, 0, 0, 0][..], &peer].concat());
                    let sc = 1u16.to_le_bytes();
                    let confirm = hmac256(&kck, &[&sc, &peer[2..34], &peer[34..98], &local[2..34], &local[34..98]]);
                    out.push([&[3, 0, 2, 0, 0, 0][..], &sc, &confirm].concat());
                } else {
                    // The station's confirm, checked with the annex's KCK.
                    let want = hmac256(&kck, &[&rest[..2], &local[2..34], &local[34..98], &peer[2..34], &peer[34..98]]);
                    assert_eq!(&rest[2..34], &want, "the station's confirm verifies under Annex J.10's KCK");
                    self.pmk = Some(hex(J10_PMK).try_into().unwrap());
                    self.pmkid = Some(hex(J10_PMKID).try_into().unwrap());
                }
            }
            Sae::Peer { password, h2e, token, state, tokens_sent } => {
                let want_status = if *h2e { sae::STATUS_H2E } else { 0 };
                if seq == 1 && status == want_status && state.is_none() {
                    if *token && *tokens_sent == 0 {
                        // Anti-clogging: "come back with this token".
                        *tokens_sent += 1;
                        let t = [0x7a; 16];
                        let mut b = vec![3, 0, 1, 0, sae::STATUS_ANTI_CLOGGING as u8, 0, 19, 0];
                        if *h2e {
                            b.extend_from_slice(&[255, 17, 93]);
                        }
                        b.extend_from_slice(&t);
                        out.push(b);
                        return out.into_iter().map(|b| self.frame(0xb0, &b)).collect();
                    }
                    if *token {
                        // The token must come back: before the scalar, or (H2E) in its container.
                        let has = if *h2e { rest.ends_with(&[[255, 17, 93].as_slice(), &[0x7a; 16]].concat()) } else { rest[2..18] == [0x7a; 16] };
                        assert!(has, "the commit carries the token");
                    }
                    let pwe = if *h2e {
                        sae::pwe_from_pt(&sae::pt(b"wpa3 test", password, None).unwrap(), &self.station, &self.bssid).unwrap()
                    } else {
                        sae::hunting_and_pecking(password, &self.station, &self.bssid).unwrap()
                    };
                    let mut n = 90u8;
                    let mut s = sae::Sae::new(&pwe, *h2e, &mut |b: &mut [u8; 32]| {
                        n = n.wrapping_add(1);
                        for (i, x) in b.iter_mut().enumerate() {
                            *x = n.wrapping_mul(13).wrapping_add(i as u8) ^ 0x33;
                        }
                        b[0] &= 0x7f;
                        true
                    })
                    .unwrap();
                    let mut m = [0u8; sae::BODY_MAX];
                    let k = s.message(&mut m);
                    out.push(m[..k].to_vec());
                    let station_commit = if *token && !*h2e {
                        // Without the token: what the exchange is computed over.
                        [&body[..8], &body[24..]].concat()
                    } else if *token {
                        body[..body.len() - 19].to_vec()
                    } else {
                        body.to_vec()
                    };
                    assert_eq!(s.receive(&station_commit), sae::Step::Send);
                    let k = s.message(&mut m);
                    out.push(m[..k].to_vec());
                    *state = Some(s);
                } else if seq == 2 {
                    if let Some(s) = state.as_mut() {
                        if s.receive(body) == sae::Step::Done {
                            let (pmk, pmkid) = s.pmk().unwrap();
                            self.pmk = Some(*pmk);
                            self.pmkid = Some(*pmkid);
                        }
                        // A confirm that does not verify (another password) is dropped.
                    }
                }
            }
        }
        out.into_iter().map(|b| self.frame(0xb0, &b)).collect()
    }

    fn eapol(&mut self, ethernet: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!(&ethernet[..6], &self.bssid);
        assert_eq!(&ethernet[6..12], &self.station);
        let body = &ethernet[14..];
        let Some(server) = self.server.as_mut() else { return Vec::new() };
        let packets = match body[1] {
            1 => {
                server.id = server.id.wrapping_add(1);
                vec![request(server.id, 1, &[])]
            }
            0 => server.response(&body[4..4 + usize::from(u16::from_be_bytes([body[2], body[3]]))]),
            _ => Vec::new(),
        };
        let mut out = Vec::new();
        for p in packets {
            let mut e = Vec::new();
            e.extend_from_slice(&self.station);
            e.extend_from_slice(&self.bssid);
            e.extend_from_slice(&[0x88, 0x8e, 2, 0]);
            e.extend_from_slice(&(p.len() as u16).to_be_bytes());
            e.extend_from_slice(&p);
            out.push(e);
        }
        out
    }
}

fn request(id: u8, kind: u8, data: &[u8]) -> Vec<u8> {
    let mut p = vec![1, id];
    p.extend_from_slice(&((5 + data.len()) as u16).to_be_bytes());
    p.push(kind);
    p.extend_from_slice(data);
    p
}

impl Server {
    /// One EAP-Response from the station: the packets to send back.
    fn response(&mut self, p: &[u8]) -> Vec<Vec<u8>> {
        if p.len() < 5 || p[0] != 2 || p[1] != self.id {
            return Vec::new();
        }
        if self.refused {
            return vec![vec![4, self.id, 0, 4]];
        }
        let (kind, data) = (p[4], &p[5..]);
        if kind == 1 && !self.open {
            self.outer = data.to_vec();
            let mut entropy = [0u8; 32];
            entropy.iter_mut().enumerate().for_each(|(i, b)| *b = i as u8 * 7 + 1);
            // The server keeps a pointer to its certificate: the Server's own copy.
            let (cert, key, ca) = (&self.cert, &self.key, &self.client_ca);
            let mem = self.tls.as_mut_ptr() as *mut u8;
            unsafe { eap_srv_cbc_only(self.cbc_only as i32) };
            let rc = unsafe {
                eap_srv_open(
                    mem,
                    cert.as_ptr(),
                    cert.len(),
                    key.as_ptr(),
                    key.len(),
                    ca.as_ref().map_or(core::ptr::null(), |c| c.as_ptr()),
                    ca.as_ref().map_or(0, |c| c.len()),
                    entropy.as_ptr(),
                    entropy.len(),
                )
            };
            assert_eq!(rc, 0, "the test server starts");
            self.open = true;
            self.id = self.id.wrapping_add(1);
            return vec![request(self.id, self.method, &[0x20])];
        }
        if kind != self.method || data.is_empty() {
            return Vec::new();
        }
        let flags = data[0];
        let mut payload = &data[1..];
        if flags & 0x80 != 0 {
            payload = &payload[4..];
        }
        self.rx.extend_from_slice(payload);
        if flags & 0x40 != 0 {
            // More is coming: acknowledge this fragment.
            self.id = self.id.wrapping_add(1);
            return vec![request(self.id, self.method, &[0])];
        }
        let whole = std::mem::take(&mut self.rx);
        if !whole.is_empty() {
            if unsafe { eap_srv_input(self.mem(), whole.as_ptr(), whole.len()) } != 1 {
                // The handshake failed here (a client certificate it does not
                // trust): a fatal unknown_ca alert in the clear (BearSSL sends
                // none of its own), then EAP-Failure to the station's answer.
                self.refused = true;
                self.id = self.id.wrapping_add(1);
                return vec![request(self.id, self.method, &[0, 21, 3, 3, 0, 2, 2, 48])];
            }
            self.collect();
        }
        if self.tx.is_empty() && unsafe { eap_srv_established(self.mem()) } == 1 {
            if let Some(last) = self.after_handshake() {
                return last;
            }
            self.collect();
        }
        self.next_fragment()
    }

    fn collect(&mut self) {
        let mut buf = [0u8; 4096];
        loop {
            let n = unsafe { eap_srv_output(self.mem(), buf.as_mut_ptr(), buf.len()) };
            if n == 0 {
                break;
            }
            if self.tx.is_empty() {
                self.tx_first = true;
                self.tx_total = 0;
            }
            self.tx.extend_from_slice(&buf[..n]);
            self.tx_total += n;
        }
    }

    fn next_fragment(&mut self) -> Vec<Vec<u8>> {
        self.id = self.id.wrapping_add(1);
        let take = self.tx.len().min(self.fragment);
        let more = take < self.tx.len();
        let mut data = vec![if more { 0x40 } else { 0 }];
        if self.tx_first && more {
            data[0] |= 0x80;
            data.extend_from_slice(&(self.tx_total as u32).to_be_bytes());
        }
        self.tx_first = false;
        data.extend(self.tx.drain(..take));
        vec![request(self.id, self.method, &data)]
    }

    fn write(&mut self, plain: &[u8]) {
        assert_eq!(unsafe { eap_srv_write(self.mem(), plain.as_ptr(), plain.len()) }, 1);
    }

    fn read(&mut self) -> Vec<u8> {
        let mut buf = [0u8; 1024];
        let n = unsafe { eap_srv_read(self.mem(), buf.as_mut_ptr(), buf.len()) };
        buf[..n].to_vec()
    }

    fn success(&mut self) -> Option<Vec<Vec<u8>>> {
        let mut msk = [0u8; 64];
        assert_eq!(unsafe { eap_srv_export(self.mem(), msk.as_mut_ptr(), 64) }, 1);
        self.msk = Some(msk);
        Some(vec![vec![3, self.id, 0, 4]])
    }

    /// The tunnel is up and the station has nothing more to say in it: the
    /// method's next step. Some(packets) ends the conversation.
    fn after_handshake(&mut self) -> Option<Vec<Vec<u8>>> {
        use super::eap::mschapv2 as ms;
        if self.method == super::eap::TYPE_TLS {
            return self.success();
        }
        let got = self.read();
        match self.stage {
            0 => {
                // Inner identity request (no EAP header inside PEAPv0).
                self.write(&[1]);
                self.stage = 1;
            }
            1 => {
                assert_eq!(got[0], 1, "an inner identity");
                self.inner = got[1..].to_vec();
                let mut c = vec![26, 1, 42, 0, (4 + 1 + 16 + 6) as u8, 16];
                c.extend_from_slice(&self.challenge);
                c.extend_from_slice(b"radius");
                self.write(&c);
                self.stage = 2;
            }
            2 => {
                assert_eq!(got[..2], [26, 2], "an MSCHAPv2 response");
                let peer: [u8; 16] = got[6..22].try_into().unwrap();
                let nt: [u8; 24] = got[30..54].try_into().unwrap();
                let hash = ms::nt_hash(&self.password).unwrap();
                if self.inner == self.user && nt == ms::nt_response(&self.challenge, &peer, &self.user, &hash) {
                    let proof = ms::authenticator_response(&hash, &nt, &peer, &self.challenge, &self.user);
                    let text: String = format!("S={} M=OK", proof.iter().map(|b| format!("{b:02X}")).collect::<String>());
                    let mut m = vec![26, 3, 42];
                    m.extend_from_slice(&((4 + text.len()) as u16).to_be_bytes());
                    m.extend_from_slice(text.as_bytes());
                    self.write(&m);
                    self.stage = 3;
                } else {
                    let text = "E=691 R=0 V=3 M=refused";
                    let mut m = vec![26, 4, 42];
                    m.extend_from_slice(&((4 + text.len()) as u16).to_be_bytes());
                    m.extend_from_slice(text.as_bytes());
                    self.write(&m);
                    self.stage = 9;
                }
            }
            3 => {
                assert_eq!(got, [26, 3], "the success acknowledged");
                // The protected Result TLV, with its own EAP header.
                let id = self.id.wrapping_add(1);
                self.write(&[1, id, 0, 11, 33, 0x80, 3, 0, 2, 0, 1]);
                self.stage = 4;
            }
            4 => {
                assert_eq!(got[4..11], [33, 0x80, 3, 0, 2, 0, 1], "the station's result is success");
                return self.success();
            }
            _ => {
                self.refused = true;
                return Some(vec![vec![4, self.id, 0, 4]]);
            }
        }
        None
    }
}

/// The access point as the register model's `Air`.
pub struct Plug(pub Rc<RefCell<Ap>>);

/// Several access points on the air: a frame goes to the one it is
/// addressed to (none: nobody answers).
pub struct Many(pub Vec<Rc<RefCell<Ap>>>);

impl super::radio_io::Air for Many {
    fn management(&mut self, frame: &[u8]) -> Vec<Vec<u8>> {
        let to = self.0.iter().find(|ap| ap.borrow().bssid[..] == frame[4..10]);
        to.map_or(Vec::new(), |ap| ap.borrow_mut().management(frame))
    }
    fn eapol(&mut self, ethernet: &[u8]) -> Vec<Vec<u8>> {
        let to = self.0.iter().find(|ap| ap.borrow().bssid[..] == ethernet[..6]);
        to.map_or(Vec::new(), |ap| ap.borrow_mut().eapol(ethernet))
    }
}

impl super::radio_io::Air for Plug {
    fn management(&mut self, frame: &[u8]) -> Vec<Vec<u8>> {
        self.0.borrow_mut().management(frame)
    }
    fn eapol(&mut self, ethernet: &[u8]) -> Vec<Vec<u8>> {
        self.0.borrow_mut().eapol(ethernet)
    }
}

/// A beacon from `bssid` for `ssid` on `channel` with the RSN element body
/// `rsn` (after its version, group and pairwise CCMP), and these extra
/// elements (an RSN Extension, more rates).
pub fn beacon(bssid: [u8; 6], ssid: &[u8], channel: u8, rsn_tail: &[u8], extra: &[u8]) -> Vec<u8> {
    let mut f = vec![0u8; 36];
    f[0] = 0x80;
    f[16..22].copy_from_slice(&bssid);
    f[34] = 0x11;
    f.extend_from_slice(&[0, ssid.len() as u8]);
    f.extend_from_slice(ssid);
    f.extend_from_slice(&[1, 3, 0x8c, 0x98, 0xb0, 3, 1, channel]);
    let body = [&[1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4][..], rsn_tail].concat();
    f.extend_from_slice(&[48, body.len() as u8]);
    f.extend_from_slice(&body);
    f.extend_from_slice(extra);
    f
}
