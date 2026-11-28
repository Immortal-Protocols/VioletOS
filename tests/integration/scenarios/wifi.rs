//! WPA3-Personal (SAE) and 802.1X (PEAP, EAP-TLS) joins: Radio's handset
//! station code (tests/integration/radio, the shipped targets/moto-g-pure
//! sources) against a software access point, and the way a network's
//! credential travels from Settings' saved networks through the Open Runtime
//! (runtime/open/wifi.rs, shipped) to Radio.
use crate::kernel;
use crate::open::{fs::Fs, wifi::Wifi};
use crate::protocol::*;
use crate::radio::ap::{self, beacon, hex, Ap, Plug, Server};
use crate::radio::credential::{self, Credential};
use crate::radio::join::{self, Env, Method};
use crate::radio::passive_scan::{AccessPoint, Results};
use crate::radio::wlan_axi::Axi;
use crate::radio::{eap, radio_io};
use crate::world::serve_through_runtime;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

const STATION: [u8; 6] = [2, 17, 34, 51, 68, 85];
const BSSID: [u8; 6] = [2, 5, 6, 7, 8, 9];
const SSID: &[u8] = b"wpa3 test";
/// RSN bodies after the ciphers: SAE alone with MFPC and MFPR; PSK and SAE
/// with MFPC (transition mode); PSK alone; 802.1X with SHA-256 and MFPR.
const SAE_ONLY: &[u8] = &[1, 0, 0, 0x0f, 0xac, 8, 0xc0, 0];
const TRANSITION: &[u8] = &[2, 0, 0, 0x0f, 0xac, 2, 0, 0x0f, 0xac, 8, 0x80, 0];
const TRANSITION_NO_MFP: &[u8] = &[2, 0, 0, 0x0f, 0xac, 2, 0, 0x0f, 0xac, 8, 0, 0];
const PSK_ONLY: &[u8] = &[1, 0, 0, 0x0f, 0xac, 2, 0, 0];
const ENTERPRISE: &[u8] = &[2, 0, 0, 0x0f, 0xac, 1, 0, 0x0f, 0xac, 5, 0xc0, 0];
/// RSN Extension: SAE hash-to-element.
const RSNXE_H2E: &[u8] = &[244, 1, 0x20];
/// BSS membership selector 123 (H2E only), as an extended rate.
const H2E_ONLY: &[u8] = &[50, 1, 0x80 | 123];

/// The access point as Radio's scan keeps it.
fn scanned(bssid: [u8; 6], rsn: &[u8], extra: &[u8]) -> AccessPoint {
    let mut r = Results::default();
    r.frame(&beacon(bssid, SSID, 6, rsn, extra));
    assert_eq!(r.ap_count, 1, "the scan keeps it");
    r.aps[0]
}

/// What join.rs gets from Radio: scripted random numbers, memory for TLS,
/// the clock, and a stand-in for hostap's 4-way handshake that records the
/// keys it was handed.
struct TestEnv {
    randoms: VecDeque<[u8; 32]>,
    counter: u8,
    tls: Vec<u64>,
    unix: u64,
    eap: Option<eap::Eap>,
    handed: Option<([u8; 32], Option<[u8; 16]>, AccessPoint)>,
    transition_disable: u8,
}

impl TestEnv {
    fn new() -> TestEnv {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        TestEnv { randoms: VecDeque::new(), counter: 0, tls: vec![0u64; 8192], unix: now, eap: None, handed: None, transition_disable: 0 }
    }
}

impl Env for TestEnv {
    fn random(&mut self, out: &mut [u8]) -> bool {
        if out.len() == 32 {
            if let Some(r) = self.randoms.pop_front() {
                out.copy_from_slice(&r);
                return true;
            }
        }
        for b in out.iter_mut() {
            self.counter = self.counter.wrapping_add(1);
            *b = self.counter.wrapping_mul(29) ^ 0x6b;
        }
        out[0] &= 0x7f;
        true
    }
    fn tls_memory(&mut self) -> (*mut u8, usize) {
        (self.tls.as_mut_ptr() as *mut u8, self.tls.len() * 8)
    }
    fn unix_time(&mut self) -> u64 {
        self.unix
    }
    fn eap_slot(&mut self) -> &mut Option<eap::Eap> {
        &mut self.eap
    }
    fn handshake(&mut self, _: &mut Axi, link: &AccessPoint, pmk: &[u8; 32], pmkid: Option<&[u8; 16]>) -> Result<u8, u32> {
        self.handed = Some((*pmk, pmkid.copied(), *link));
        Ok(self.transition_disable)
    }
}

/// The register model with `ap` on the air, and the station started on it.
fn on_air(ap: &Rc<RefCell<Ap>>, station: [u8; 6]) -> Axi {
    radio_io::reset();
    radio_io::with(|m| m.air = Some(Box::new(Plug(ap.clone()))));
    Axi::started(station)
}

fn sae_credential(password: &[u8], flags: u8) -> Vec<u8> {
    let c = Credential { ssid: SSID, method: credential::METHOD_SAE, password, flags, ..Default::default() };
    let mut out = vec![0u8; credential::MAX];
    let n = credential::build(&c, &mut out).unwrap();
    out.truncate(n);
    out
}

/// The RSN element's key management and capabilities in the station's association request.
fn sent_rsn(ap: &Rc<RefCell<Ap>>) -> (u8, u16, bool) {
    let elements = ap.borrow().association.clone().expect("the station associated");
    let mut rest = &elements[..];
    let (mut akm, mut caps, mut rsnxe) = (0, 0, false);
    while rest.len() >= 2 {
        let (id, n) = (rest[0], rest[1] as usize);
        let v = &rest[2..2 + n];
        if id == 48 {
            // version, group, one pairwise suite, one key management, capabilities
            akm = v[17];
            caps = u16::from_le_bytes([v[18], v[19]]);
        }
        if id == 244 {
            rsnxe = v == [0x20];
        }
        rest = &rest[2 + n..];
    }
    (akm, caps, rsnxe)
}

#[test]
fn wpa3_joins_with_the_annex_j10_exchange() {
    // Annex J.10's addresses have the group bit set, which a scan would not
    // keep: the access point is scanned under another address and given the
    // annex's.
    let mut link = scanned(BSSID, SAE_ONLY, &[]);
    link.bssid = ap::J10_AP;
    let air = Ap::new(ap::J10_AP, ap::J10_STA, ap::Sae::Vector, None);
    let mut axi = on_air(&air, ap::J10_STA);
    let record = {
        let c = Credential { ssid: SSID, method: credential::METHOD_SAE, password: ap::J10_PASSWORD, ..Default::default() };
        let mut out = vec![0u8; 256];
        let n = credential::build(&c, &mut out).unwrap();
        out.truncate(n);
        out
    };
    let c = credential::parse(&record).unwrap();
    let (planned, method) = join::plan(&link, Some(&c), false).unwrap();
    assert_eq!((method, planned.akm, planned.mfp), (Method::Sae { h2e: false }, 8, 2));
    let mut env = TestEnv::new();
    env.randoms.push_back(hex(ap::J10_RAND).try_into().unwrap());
    env.randoms.push_back(hex(ap::J10_MASK).try_into().unwrap());
    let joined = join::run(&mut axi, &planned, method, &c, &mut env).expect("joined");
    assert_eq!(joined.aid, 3);
    let (pmk, pmkid, handed) = env.handed.unwrap();
    assert_eq!(pmk.to_vec(), hex(ap::J10_PMK), "the PMK is the annex's");
    assert_eq!(pmkid.unwrap().to_vec(), hex(ap::J10_PMKID), "and so is the PMKID");
    assert_eq!(air.borrow().pmk, Some(pmk), "the access point accepted the station's confirm");
    assert_eq!(handed.akm, 8);
    // Association: SAE in the RSN element with management frame protection
    // capable and required (the access point requires it).
    assert_eq!(sent_rsn(&air), (8, 0xc0, false));
    assert_eq!(air.borrow().sae_frames.len(), 2, "one commit, one confirm");
}

#[test]
fn wpa3_with_hash_to_element_and_an_anti_clogging_token() {
    for (extra, h2e_only) in [(RSNXE_H2E.to_vec(), false), ([RSNXE_H2E, H2E_ONLY].concat(), true)] {
        let link = scanned(BSSID, SAE_ONLY, &extra);
        assert!(link.sae && link.h2e && link.h2e_only == h2e_only);
        let air = Ap::new(BSSID, STATION, ap::Sae::Peer { password: b"correct horse".to_vec(), h2e: true, token: true, state: None, tokens_sent: 0 }, None);
        let mut axi = on_air(&air, STATION);
        let record = sae_credential(b"correct horse", 0);
        let c = credential::parse(&record).unwrap();
        let (planned, method) = join::plan(&link, Some(&c), false).unwrap();
        assert_eq!(method, Method::Sae { h2e: true });
        let mut env = TestEnv::new();
        join::run(&mut axi, &planned, method, &c, &mut env).expect("joined");
        let (pmk, pmkid, _) = env.handed.unwrap();
        assert_eq!((Some(pmk), pmkid), (air.borrow().pmk, air.borrow().pmkid));
        // The token was asked for and sent back (three SAE frames), and the
        // association request says the station used hash-to-element.
        assert_eq!(air.borrow().sae_frames.len(), 3);
        assert_eq!(sent_rsn(&air), (8, 0xc0, true));
    }
    // Hunting-and-pecking with a transition-mode access point (frame
    // protection capable, not required): SAE, protected.
    let link = scanned(BSSID, TRANSITION, &[]);
    let air = Ap::new(BSSID, STATION, ap::Sae::Peer { password: b"correct horse".to_vec(), h2e: false, token: false, state: None, tokens_sent: 0 }, None);
    let mut axi = on_air(&air, STATION);
    let record = sae_credential(b"correct horse", 0);
    let c = credential::parse(&record).unwrap();
    let (planned, method) = join::plan(&link, Some(&c), true).unwrap();
    assert_eq!((method, planned.mfp), (Method::Sae { h2e: false }, 1));
    let mut env = TestEnv::new();
    join::run(&mut axi, &planned, method, &c, &mut env).expect("joined");
    assert_eq!(Some(env.handed.unwrap().0), air.borrow().pmk);
    assert_eq!(sent_rsn(&air), (8, 0x80, false));
}

#[test]
fn a_wrong_wpa3_password_and_a_silent_access_point_are_told_apart() {
    let link = scanned(BSSID, SAE_ONLY, &[]);
    let record = sae_credential(b"wrong horse", 0);
    let c = credential::parse(&record).unwrap();
    let (planned, method) = join::plan(&link, Some(&c), false).unwrap();
    // The access point answers the commit, then drops a confirm it cannot verify.
    let air = Ap::new(BSSID, STATION, ap::Sae::Peer { password: b"correct horse".to_vec(), h2e: false, token: false, state: None, tokens_sent: 0 }, None);
    let mut axi = on_air(&air, STATION);
    let mut env = TestEnv::new();
    assert_eq!(join::run(&mut axi, &planned, method, &c, &mut env).err(), Some(JOIN_AUTH));
    assert!(env.handed.is_none() && air.borrow().pmk.is_none());
    // Retransmitted, then given up inside the channel grant.
    let confirms = air.borrow().sae_frames.iter().filter(|f| f[2] == 2).count();
    assert!((2..=6).contains(&confirms), "{confirms} confirms");
    // Nobody answers at all.
    let air = Ap::new(BSSID, STATION, ap::Sae::Silent, None);
    let mut axi = on_air(&air, STATION);
    assert_eq!(join::run(&mut axi, &planned, method, &c, &mut TestEnv::new()).err(), Some(JOIN_NO_ANSWER));
    assert!(air.borrow().association.is_none(), "no association without SAE");
}

#[test]
fn transition_mode_prefers_wpa3_and_a_network_known_to_take_it_never_falls_back() {
    let record = sae_credential(b"correct horse", 0);
    let c = credential::parse(&record).unwrap();
    let only = sae_credential(b"correct horse", credential::FLAG_SAE_ONLY);
    let known = credential::parse(&only).unwrap();
    let plan = |rsn: &[u8], c: &Credential, psk: bool| join::plan(&scanned(BSSID, rsn, &[]), Some(c), psk).map(|(l, m)| (m, l.akm, l.mfp));
    // SAE where it can be used, PSK only where it cannot and the key is at hand.
    assert_eq!(plan(TRANSITION, &c, true), Ok((Method::Sae { h2e: false }, 8, 1)));
    assert_eq!(plan(TRANSITION_NO_MFP, &c, true), Ok((Method::Psk, 2, 0)));
    assert_eq!(plan(PSK_ONLY, &c, true), Ok((Method::Psk, 2, 0)));
    assert_eq!(plan(PSK_ONLY, &c, false), Err(JOIN_NO_KEY));
    // Known to take WPA3: a same-named access point offering only WPA2 gets nothing.
    assert_eq!(plan(PSK_ONLY, &known, true), Err(JOIN_DOWNGRADE));
    assert_eq!(plan(TRANSITION_NO_MFP, &known, true), Err(JOIN_DOWNGRADE));
    assert_eq!(plan(TRANSITION, &known, true), Ok((Method::Sae { h2e: false }, 8, 1)));
    // H2E only: SAE by hash-to-element, never PSK.
    let h2e_only = scanned(BSSID, TRANSITION, &[RSNXE_H2E, H2E_ONLY].concat());
    assert_eq!(join::plan(&h2e_only, Some(&c), true).map(|(_, m)| m), Ok(Method::Sae { h2e: true }));
    // No credential: a WPA3-only or Enterprise access point needs one.
    assert_eq!(join::plan(&scanned(BSSID, SAE_ONLY, &[]), None, true).err(), Some(JOIN_NO_KEY));
    assert_eq!(join::plan(&scanned(BSSID, ENTERPRISE, &[]), None, true).err(), Some(JOIN_NO_KEY));
    assert_eq!(join::plan(&scanned(BSSID, PSK_ONLY, &[]), None, true).map(|(_, m)| m), Ok(Method::Psk));
}

#[test]
fn the_scan_keeps_wpa3_and_enterprise_networks() {
    let a = scanned(BSSID, SAE_ONLY, RSNXE_H2E);
    assert!(a.sae && !a.wpa2_psk_ccmp && !a.eap && a.h2e && !a.h2e_only && a.joinable());
    assert_eq!(&a.rsnxe[..a.rsnxe_len], RSNXE_H2E);
    let t = scanned(BSSID, TRANSITION, &[]);
    assert!(t.sae && t.wpa2_psk_ccmp && (t.akm, t.mfp) == (2, 0), "WPA2 keeps what it always agreed");
    let n = scanned(BSSID, TRANSITION_NO_MFP, &[]);
    assert!(!n.sae && n.wpa2_psk_ccmp, "SAE needs frame protection");
    let e = scanned(BSSID, ENTERPRISE, &[]);
    assert!(e.eap && !e.sae && !e.wpa2_psk_ccmp && e.joinable());
    // SAE with a group management cipher Radio lacks, required: not joinable.
    let bad = scanned(BSSID, &[1, 0, 0, 0x0f, 0xac, 8, 0xc0, 0, 0, 0, 0, 0x0f, 0xac, 12], &[]);
    assert!(!bad.sae && !bad.joinable());
}

// ---------------------------------------------------------------- 802.1X

fn pki(name: &str) -> Vec<u8> {
    let dir = std::env::var("WIFI_PKI").expect("tests/integration/run.sh sets WIFI_PKI");
    std::fs::read(format!("{dir}/{name}")).unwrap_or_else(|e| panic!("{dir}/{name}: {e}"))
}

struct Enterprise {
    tls: bool,
    ca: Vec<u8>,
    server: &'static [u8],
    password: &'static [u8],
    cert: Vec<u8>,
    key: Vec<u8>,
}

impl Enterprise {
    fn peap() -> Enterprise {
        Enterprise { tls: false, ca: pki("ca.der"), server: b"radius.violet.test", password: b"hunter22", cert: Vec::new(), key: Vec::new() }
    }
    fn tls() -> Enterprise {
        Enterprise { tls: true, password: b"", cert: pki("client.der"), key: pki("client.key.der"), ..Enterprise::peap() }
    }
    fn record(&self) -> Vec<u8> {
        let c = Credential {
            ssid: SSID,
            method: if self.tls { credential::METHOD_TLS } else { credential::METHOD_PEAP },
            password: self.password,
            identity: b"rose@violet.test",
            outer: if self.tls { b"" } else { b"anonymous@violet.test" },
            ca: &self.ca,
            server: self.server,
            cert: &self.cert,
            key: &self.key,
            flags: 0,
        };
        let mut out = vec![0u8; credential::MAX];
        let n = credential::build(&c, &mut out).unwrap();
        out.truncate(n);
        out
    }
}

/// An Enterprise access point whose server runs `method` with the test PKI.
fn radius(method: u8, fragment: usize) -> Rc<RefCell<Ap>> {
    let mut server = Server::new(method, pki("server.der"), pki("server.key.der"));
    server.user = b"rose@violet.test".to_vec();
    server.password = b"hunter22".to_vec();
    server.fragment = fragment;
    if method == eap::TYPE_TLS {
        server.client_ca = Some(pki("ca.der"));
    }
    Ap::new(BSSID, STATION, ap::Sae::Silent, Some(server))
}

fn enterprise_join(air: &Rc<RefCell<Ap>>, e: &Enterprise, env: &mut TestEnv) -> Result<join::Joined, u32> {
    let link = scanned(BSSID, ENTERPRISE, &[]);
    let mut axi = on_air(air, STATION);
    let record = e.record();
    let c = credential::parse(&record).unwrap();
    let (planned, method) = join::plan(&link, Some(&c), false)?;
    assert_eq!((method, planned.akm, planned.mfp), (Method::Eap, 5, 2), "802.1X with SHA-256, protected as required");
    join::run(&mut axi, &planned, method, &c, env)
}

#[test]
fn peap_mschapv2_joins_and_hands_over_the_servers_key() {
    for fragment in [4000, 1000, 200] {
        let air = radius(eap::TYPE_PEAP, fragment);
        let mut env = TestEnv::new();
        enterprise_join(&air, &Enterprise::peap(), &mut env).expect("joined");
        let server = air.borrow();
        let server = server.server.as_ref().unwrap();
        let (pmk, pmkid, link) = env.handed.unwrap();
        assert_eq!(pmk[..], server.msk.unwrap()[..32], "the PMK is the MSK's first half, as the server derived it");
        assert_eq!((pmkid, link.akm), (None, 5));
        // The account went only inside the tunnel.
        assert_eq!(server.outer, b"anonymous@violet.test");
        assert_eq!(server.inner, b"rose@violet.test");
        assert_eq!(sent_rsn(&air).0, 5);
        assert!(env.eap.is_none(), "the EAP state (with the password) is gone");
    }
}

#[test]
fn peap_refuses_a_server_it_cannot_check() {
    // The wrong password: the server says no.
    let air = radius(eap::TYPE_PEAP, 1000);
    let e = Enterprise { password: b"hunter23", ..Enterprise::peap() };
    assert_eq!(enterprise_join(&air, &e, &mut TestEnv::new()).err(), Some(JOIN_SIGN_IN_REFUSED));
    // An authority that did not sign the server, a server name it does not
    // carry, a clock past its dates, no clock at all: the tunnel never comes
    // up, and the password never leaves the phone.
    for (e, unix) in [
        (Enterprise { ca: pki("other-ca.der"), ..Enterprise::peap() }, None),
        (Enterprise { server: b"evil.violet.test", ..Enterprise::peap() }, None),
        (Enterprise::peap(), Some(TestEnv::new().unix + 40 * 86_400)),
        (Enterprise::peap(), Some(0)),
    ] {
        let air = radius(eap::TYPE_PEAP, 1000);
        let mut env = TestEnv::new();
        if let Some(u) = unix {
            env.unix = u;
        }
        assert_eq!(enterprise_join(&air, &e, &mut env).err(), Some(JOIN_SERVER_REFUSED));
        let server = air.borrow();
        assert!(server.server.as_ref().unwrap().inner.is_empty(), "nothing inside a tunnel");
        assert!(env.handed.is_none());
    }
}

#[test]
fn eap_tls_joins_with_a_client_certificate() {
    let air = radius(eap::TYPE_TLS, 1000);
    let mut env = TestEnv::new();
    enterprise_join(&air, &Enterprise::tls(), &mut env).expect("joined");
    let (pmk, _, _) = env.handed.unwrap();
    assert_eq!(pmk[..], air.borrow().server.as_ref().unwrap().msk.unwrap()[..32]);
    assert_eq!(air.borrow().server.as_ref().unwrap().outer, b"rose@violet.test");
    // A client certificate from an authority the server does not trust.
    let air = radius(eap::TYPE_TLS, 1000);
    let e = Enterprise { cert: pki("stranger.der"), key: pki("stranger.key.der"), ..Enterprise::tls() };
    let refused = enterprise_join(&air, &e, &mut TestEnv::new()).err();
    assert!(matches!(refused, Some(JOIN_SIGN_IN_REFUSED | JOIN_SERVER_REFUSED)), "{refused:?}");
    assert!(air.borrow().server.as_ref().unwrap().refused);
}

// ------------------------------------------------- Settings to Radio

/// Radio's side of WIFI_SECRET and PROFILE, as radio.rs serves them: the
/// pieces go into the shipped credential store; a join is recorded.
struct FakeRadio {
    store: credential::Store,
    joins: Vec<Message>,
    order: Vec<u32>,
}

fn fake_radio(scan: Vec<(u32, &'static [u8], u32)>) -> Rc<RefCell<FakeRadio>> {
    let radio = Rc::new(RefCell::new(FakeRadio { store: credential::Store::new(), joins: Vec::new(), order: Vec::new() }));
    let r = radio.clone();
    serve_through_runtime(move |m: Message| {
        let mut radio = r.borrow_mut();
        if m.op == EXECUTE {
            radio.order.push(m.key);
        }
        match (m.op, m.key) {
            (EXECUTE, WIFI_SECRET) => {
                let mut piece = [0u8; credential::PIECE];
                piece[..32].copy_from_slice(&m.data);
                piece[32..].copy_from_slice(&m.tail);
                match radio.store.piece(m.value, m.arg, &piece) {
                    credential::Piece::Refused => Message::error(INVALID),
                    _ => Message::result(0),
                }
            }
            (EXECUTE, PROFILE) => {
                radio.joins.push(m);
                let mut r = Message::result(m.value);
                r.data[0] = 8;
                r
            }
            (GET, PROFILE) => Message::result(radio.joins.last().map_or(0, |j| j.value)),
            (EXECUTE, RADIO) => Message::result(0),
            (GET, SCAN) => match scan.get(m.value as usize) {
                Some((id, ssid, flags)) => {
                    let mut r = Message::result(*id);
                    r.put_text(ssid);
                    r.arg = *flags | 6;
                    r
                }
                None => Message::result(0),
            },
            _ => Message::error(OFFLINE),
        }
    });
    radio
}

fn hexs(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn settings_hands_radio_the_credential_in_pieces_before_the_join() {
    let radio = fake_radio(vec![(7, b"Office", SCAN_EAP)]);
    let mut wifi = Wifi::default();
    let fs = Fs::new(&[]);
    wifi.tick(&fs, 1_000, 1_800_000_000);
    let e = Enterprise { ca: vec![0x30; 1500], ..Enterprise::peap() };
    let base = e.record();
    let record = {
        let mut r = credential::parse(&base).unwrap();
        r.ssid = b"Office";
        let mut out = vec![0u8; credential::MAX];
        let n = credential::build(&r, &mut out).unwrap();
        out.truncate(n);
        out
    };
    let line = format!("join 7 - {}", hexs(&record));
    assert_eq!(wifi.command(true, &mut line.split_whitespace()), "ok\n");
    for _ in 0..200 {
        wifi.tick(&fs, 2_000, 1_800_000_000);
    }
    let r = radio.borrow();
    // Every piece, in order, then the join; Radio has the whole record.
    let pieces = r.order.iter().filter(|&&k| k == WIFI_SECRET).count();
    assert_eq!(pieces, record.len().div_ceil(credential::PIECE));
    assert_eq!(r.order.iter().rposition(|&k| k == WIFI_SECRET).unwrap() + 1, r.order.iter().position(|&k| k == PROFILE && true).unwrap());
    let kept = r.store.get(b"Office").unwrap();
    assert_eq!((kept.server, kept.ca.len()), (&b"radius.violet.test"[..], 1500));
    let join = r.joins.last().unwrap();
    assert_eq!((join.value, join.data, u64::from_le_bytes(join.tail)), (7, [0; 32], 1_800_000_000), "no PSK, and the wall clock");
    drop(r);
    // The state says how it was joined.
    assert!(wifi.command(true, &mut "state".split_whitespace()).contains(" keys=8 "));
    // Only Settings (wifi-admin) joins.
    assert!(wifi.command(false, &mut line.split_whitespace()).starts_with("error denied"));
    // A credential that is not hex, or too long, is refused before Radio sees it.
    assert!(wifi.command(true, &mut "join 7 - 0g".split_whitespace()).starts_with("error"));
    let long = format!("join 7 - {}", "00".repeat(credential::MAX + 1));
    assert!(wifi.command(true, &mut long.split_whitespace()).starts_with("error"));
}

#[test]
fn saved_wpa3_and_enterprise_networks_rejoin_with_their_credentials() {
    let radio = fake_radio(vec![(9, b"Other", SCAN_WPA2), (8, SSID, SCAN_SAE | SCAN_WPA2)]);
    let mut wifi = Wifi::default();
    let mut fs = Fs::new(&[]);
    let record = sae_credential(b"correct horse", credential::FLAG_SAE_ONLY);
    let pmk = [0x42u8; 32];
    let saved = format!("{} eap {}\n{} sae {} {}\n", hexs(b"Gone"), hexs(&Enterprise::peap().record()), hexs(SSID), hexs(&pmk), hexs(&record));
    *fs.writable(crate::open::wifi::SAVED, true, true, 0).unwrap() = saved.into_bytes();
    // The auto-connector's first look comes a few seconds after boot.
    for t in 0..400u64 {
        wifi.tick(&fs, 9_000_000_000 + t * 50_000_000, 1_800_000_000);
    }
    let r = radio.borrow();
    let join = r.joins.last().expect("an auto-join");
    assert_eq!((join.value, join.data), (8, pmk), "the WPA3 network in range, with its PMK for transition mode");
    assert_eq!(r.store.get(SSID).unwrap().flags, credential::FLAG_SAE_ONLY);
    assert!(kernel::serial::lines().iter().any(|l| l.contains("auto-join")));
}
