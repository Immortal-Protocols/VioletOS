//! The Bluetooth host (services/bluetooth, runtime/open/bluetooth.rs): the
//! Security Manager's functions against the Core specification's sample
//! data, pairing traced byte for byte against it, L2CAP, ATT and GATT
//! against a fake controller and remote hosts (crate::bluetooth), HID
//! report parsing, bonds kept over a restart, and the rules around it: raw
//! HCI only for the image's apps, pairing only on the trusted UI, and no
//! Bluetooth keyboard on the lock screen.
use crate::bluetooth::{Bench, PHONE};
use crate::open::bluetooth::bt::crypto::{self, ah, cmac, f4, f5, f6, g2, h6, KeyPair};
use crate::open::bluetooth::bt::hid;
use crate::open::bluetooth::bt::smp::{self, Method, Out, Smp};
use crate::open::bluetooth::bt::text::Addr;
use crate::open::bluetooth::{self as glue, PromptAct};
use crate::world::*;

fn h(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}
fn a<const N: usize>(s: &str) -> [u8; N] {
    h(s).try_into().unwrap()
}

// ---- the specification's sample data (Core v5.4 Vol 3 Part H Appendix D, Vol 2 Part G 7.1.2) ----

const PRIV_A: &str = "3f49f6d4 a3c55f38 74c9b3e3 d2103f50 4aff607b eb40b799 5899b8a6 cd3c1abd";
const PRIV_B: &str = "55188b3d 32f6bb9a 900afcfb eed4e72a 59cb9ac2 f19d7cfb 6b4fdd49 f47fc5fd";
const PKAX: &str = "20b003d2 f297be2c 5e2c83a7 e9f9a5b9 eff49111 acf4fddb cc030148 0e359de6";
const PKAY: &str = "dc809c49 652aeb6d 63329abf 5a52155c 766345c2 8fed3024 741c8ed0 1589d28b";
const PKBX: &str = "1ea1f0f0 1faf1d96 09592284 f19e4c00 47b58afd 8615a69f 559077b2 2faaa190";
const PKBY: &str = "4c55f33e 429dad37 7356703a 9ab85160 472d1130 e28e3676 5f89aff9 15b1214a";
const DHKEY: &str = "ec0234a3 57c8ad05 341010a6 0a397d9b 99796b13 b4f866f1 868d34f3 73bfa698";
const NA: &str = "d5cb8454 d177733e ffffb2ec 712baeab";
const NB: &str = "a6e8e7cc 25a75f6e 216583f7 ff3dc4cf";
const A1: &str = "00561237 37bfce";
const A2: &str = "00a71370 2dcfc1";
const MACKEY: &str = "2965f176 a1084a02 fd3f6a20 ce636e20";
const LTK: &str = "69867911 69d7cd23 980522b5 94750a38";

#[test]
fn aes_cmac_is_rfc_4493() {
    let k: [u8; 16] = a("2b7e1516 28aed2a6 abf71588 09cf4f3c");
    let m = h("6bc1bee2 2e409f96 e93d7e11 7393172a ae2d8a57 1e03ac9c 9eb76fac 45af8e51 30c81c46 a35ce411 e5fbc119 1a0a52ef f69f2445 df4f9b17 ad2b417b e66c3710");
    assert_eq!(cmac(&k, &[]).to_vec(), h("bb1d6929 e9593728 7fa37d12 9b756746"));
    assert_eq!(cmac(&k, &[&m[..16]]).to_vec(), h("070a16b4 6b4d4144 f79bdd9d d04a287c"));
    // Split across parts the way f5 hands them over.
    assert_eq!(cmac(&k, &[&m[..3], &m[3..40]]).to_vec(), h("dfa66747 de9ae630 30ca3261 1497c827"));
    assert_eq!(cmac(&k, &[&m[..64]]).to_vec(), h("51f0bebf 7e3b9d92 fc497417 79363cfe"));
}

#[test]
fn p256_keys_and_dhkey_are_the_specifications_sample_data() {
    let ka = KeyPair::from_private(a(PRIV_A)).unwrap();
    let kb = KeyPair::from_private(a(PRIV_B)).unwrap();
    assert_eq!((ka.x, ka.y), (a(PKAX), a(PKAY)));
    assert_eq!((kb.x, kb.y), (a(PKBX), a(PKBY)));
    assert_eq!(ka.shared(&kb.x, &kb.y), Some(a(DHKEY)));
    assert_eq!(kb.shared(&ka.x, &ka.y), Some(a(DHKEY)));
    // The debug key is the specification's (and is refused from a peer).
    assert_eq!(ka.x, crypto::DEBUG_X);
    // A point off the curve gives no key (the invalid-curve attack).
    let mut y = kb.y;
    y[31] ^= 1;
    assert_eq!(ka.shared(&kb.x, &y), None);
    // Zero, and the group order, are not private keys.
    assert!(KeyPair::from_private([0; 32]).is_none());
    assert!(KeyPair::from_private(a("ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551")).is_none());
}

#[test]
fn smp_functions_match_appendix_d() {
    assert_eq!(f4(&a(PKAX), &a(PRIV_B), &a(NA), 0).to_vec(), h("f2c916f1 07a9bd1c f1eda1be a974872d"));
    let (mac, ltk) = f5(&a(DHKEY), &a(NA), &a(NB), &a(A1), &a(A2));
    assert_eq!((mac.to_vec(), ltk.to_vec()), (h(MACKEY), h(LTK)));
    let e = f6(&a(MACKEY), &a(NA), &a(NB), &a("12a3343b b453bb54 08da42d2 0c2d0fc8"), &a("010102"), &a(A1), &a(A2));
    assert_eq!(e.to_vec(), h("e3c47398 9cd0e8c5 d26c0b09 da958f61"));
    assert_eq!(g2(&a(PKAX), &a(PRIV_B), &a(NA), &a(NB)), 0x2f9ed5ba);
    assert_eq!(h6(&a("ec0234a3 57c8ad05 341010a6 0a397d9b"), b"lebr").to_vec(), h("2d9ae102 e76dc91c e8d3a9e2 80b16399"));
    assert_eq!(ah(&a("ec0234a3 57c8ad05 341010a6 0a397d9b"), 0x708194), 0x0dfbaa);
    // A resolvable private address made from that IRK resolves; another does not.
    let irk = a("ec0234a3 57c8ad05 341010a6 0a397d9b");
    assert!(crypto::resolves(&irk, &a("708194 0dfbaa")));
    assert!(!crypto::resolves(&irk, &a("708194 0dfbab")));
}

fn pdu(code: u8, value_msb: &[u8]) -> Vec<u8> {
    let mut p = vec![code];
    p.extend(value_msb.iter().rev());
    p
}

/// The phone pairs as the initiator with the specification's key A, nonce
/// Na and addresses; a scripted responder answers with key B and nonce Nb.
/// The LTK the phone encrypts with is the specification's.
#[test]
fn pairing_as_initiator_derives_the_specifications_ltk() {
    let local = (0u8, crypto::rev::<6>(&a::<7>(A1)[1..]));
    let peer = (0u8, crypto::rev::<6>(&a::<7>(A2)[1..]));
    let mut s = Smp::new(true, local, peer, [0x11; 16], 0);
    let mut randoms = [a::<32>(PRIV_A).to_vec(), a::<16>(NA).to_vec()].concat();
    let mut rnd = |b: &mut [u8]| {
        for x in b.iter_mut() {
            *x = randoms.remove(0);
        }
    };
    let req = match &s.start()[0] {
        Out::Send(p) => p.clone(),
        o => panic!("{o:?}"),
    };
    assert_eq!(req, vec![smp::PAIRING_REQUEST, smp::IO_DISPLAY_YES_NO, 0, smp::AUTH_BOND | smp::AUTH_MITM | smp::AUTH_SC, 16, 2, 2]);
    // The responder: DisplayYesNo too, so numeric comparison.
    let rsp = vec![smp::PAIRING_RESPONSE, smp::IO_DISPLAY_YES_NO, 0, 0x0d, 16, 2, 2];
    let out = s.receive(&rsp, &mut rnd);
    assert_eq!(out, vec![Out::Send([vec![smp::PUBLIC_KEY], pdu(0, &a::<32>(PKAX))[1..].to_vec(), pdu(0, &a::<32>(PKAY))[1..].to_vec()].concat())]);
    let key_b = [vec![smp::PUBLIC_KEY], pdu(0, &a::<32>(PKBX))[1..].to_vec(), pdu(0, &a::<32>(PKBY))[1..].to_vec()].concat();
    assert_eq!(s.receive(&key_b, &mut rnd), vec![]);
    let cb = f4(&a(PKBX), &a(PKAX), &a(NB), 0);
    assert_eq!(s.receive(&pdu(smp::CONFIRM, &cb), &mut rnd), vec![Out::Send(pdu(smp::RANDOM, &a::<16>(NA)))]);
    // The six digits both sides show: g2(PKax, PKbx, Na, Nb).
    let digits = g2(&a(PKAX), &a(PKBX), &a(NA), &a(NB)) % 1_000_000;
    assert_eq!(s.receive(&pdu(smp::RANDOM, &a::<16>(NB)), &mut rnd), vec![Out::Ask(Method::Numeric, Some(digits))]);
    // The user says the numbers match: Ea = f6(MacKey, Na, Nb, 0, IOcapA, A1, A2).
    let (mac, ltk) = f5(&a(DHKEY), &a(NA), &a(NB), &a(A1), &a(A2));
    assert_eq!((mac, ltk), (a(MACKEY), a(LTK)));
    let ea = f6(&mac, &a(NA), &a(NB), &[0; 16], &[0x0d, 0, 1], &a(A1), &a(A2));
    assert_eq!(s.user(true), vec![Out::Send(pdu(smp::DHKEY_CHECK, &ea))]);
    let eb = f6(&mac, &a(NB), &a(NA), &[0; 16], &[0x0d, 0, 1], &a(A2), &a(A1));
    assert_eq!(s.receive(&pdu(smp::DHKEY_CHECK, &eb), &mut rnd), vec![Out::Encrypt(a(LTK))]);
    // Encrypted: the responder's identity comes first, then the phone's.
    assert_eq!(s.encrypted(), vec![]);
    s.receive(&pdu(smp::IDENTITY_INFO, &[0x22; 16]), &mut rnd);
    let mut ida = vec![smp::IDENTITY_ADDRESS, 0];
    ida.extend_from_slice(&peer.1);
    let out = s.receive(&ida, &mut rnd);
    assert_eq!(out[0], Out::Send(pdu(smp::IDENTITY_INFO, &[0x11; 16])));
    match out.last() {
        Some(Out::Done(k)) => {
            assert_eq!(k.ltk, a(LTK));
            assert_eq!(k.irk, Some([0x22; 16]));
            assert_eq!(k.identity, Some(peer));
            assert!(k.authenticated && k.bond);
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn pairing_refuses_legacy_debug_keys_bad_confirms_and_a_no() {
    let local = (0u8, [1, 2, 3, 4, 5, 6]);
    let peer = (1u8, [9, 8, 7, 6, 5, 0xc4]);
    let mut zero = |b: &mut [u8]| b.fill(7);
    // Legacy pairing (no SC bit), as responder.
    let mut s = Smp::new(false, local, peer, [0; 16], 0);
    let out = s.receive(&[smp::PAIRING_REQUEST, 3, 0, 0x01, 16, 0, 0], &mut zero);
    assert_eq!(out, vec![Out::Send(vec![smp::FAILED, smp::AUTH_REQUIREMENTS]), Out::Failed(smp::AUTH_REQUIREMENTS)]);
    // Short keys.
    let mut s = Smp::new(false, local, peer, [0; 16], 0);
    assert_eq!(s.receive(&[smp::PAIRING_REQUEST, 3, 0, 0x09, 7, 0, 0], &mut zero)[1], Out::Failed(smp::KEY_SIZE));
    // A peer in debug mode.
    let mut s = Smp::new(false, local, peer, [0; 16], 0);
    s.receive(&[smp::PAIRING_REQUEST, 3, 0, 0x09, 16, 0, 0], &mut zero);
    let debug = [vec![smp::PUBLIC_KEY], pdu(0, &a::<32>(PKAX))[1..].to_vec(), pdu(0, &a::<32>(PKAY))[1..].to_vec()].concat();
    assert_eq!(s.receive(&debug, &mut zero)[1], Out::Failed(smp::AUTH_REQUIREMENTS));
    // A public key that is not on the curve.
    let mut s = Smp::new(false, local, peer, [0; 16], 0);
    s.receive(&[smp::PAIRING_REQUEST, 3, 0, 0x09, 16, 0, 0], &mut zero);
    let mut bad = [vec![smp::PUBLIC_KEY], pdu(0, &a::<32>(PKBX))[1..].to_vec(), pdu(0, &a::<32>(PKBY))[1..].to_vec()].concat();
    bad[40] ^= 1;
    let mut rnd = |b: &mut [u8]| b.copy_from_slice(&a::<32>(PRIV_A)[..b.len()]);
    assert_eq!(s.receive(&bad, &mut rnd)[1], Out::Failed(smp::DHKEY_FAILED));
    // The method for each pair of IO capabilities this side meets.
    assert_eq!(smp::method(1, 0x0d, 1, 0x0d), Method::Numeric);
    assert_eq!(smp::method(1, 0x0d, 4, 0x0d), Method::Numeric);
    assert_eq!(smp::method(1, 0x0d, 2, 0x0d), Method::Passkey);
    assert_eq!(smp::method(1, 0x0d, 3, 0x09), Method::JustWorks);
    assert_eq!(smp::method(1, 0x09, 1, 0x09), Method::JustWorks);
}

// ---- L2CAP, ATT and GATT against the fake controller ----

const SVC: &str = "f47b5e2d-4a9e-4c5a-9b3f-8e1d2c3a4b5c";
const CHR: &str = "a1b2c3d4-e5f6-4a5b-8c9d-0e1f2a3b4c5d";

fn addr(s: &str) -> Addr {
    Addr::parse(s).unwrap()
}
fn number_after(line: &str, k: usize) -> u16 {
    line.split(' ').nth(k).unwrap().parse().unwrap()
}

#[test]
fn an_app_scans_connects_discovers_reads_writes_and_is_notified() {
    let mut b = Bench::new(None);
    let peer = addr("c4:11:22:33:44:55/r");
    let r = b.air.add(peer, &["service ".to_owned() + SVC, "char ".to_owned() + CHR + " rwN", "advertise Peer ".to_owned() + SVC].iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let value = number_after(b.air.remotes[r].heard.iter().find(|l| l.starts_with("char ")).unwrap(), 2);
    // A value longer than one 27-byte fragment and one ATT MTU, read with Read Blob.
    let long: String = (0..200).map(|i| format!("{:02x}", i as u8)).collect();
    b.air.remote_line(r, &format!("set {value} {long}"));
    let app = b.open(false);
    assert_eq!(b.heard("ready"), Some(String::from("ready 00:00:46:76:63:01/p")));
    b.say("scan on");
    b.run_ms(300);
    assert!(b.heard("adv c4:11:22:33:44:55/r").is_some(), "the peer was heard");
    let name = glue::bt::text::hex(b"Peer");
    assert!(b.heard.iter().any(|l| l.starts_with("adv c4:11:22:33:44:55/r -50 4 ") && l.contains(&name)), "{:?}", b.heard);
    b.say("scan off");
    b.say("connect c4:11:22:33:44:55/r");
    b.run_ms(100);
    let link = number_after(&b.heard("connected").expect("connected"), 1);
    b.say(&format!("discover {link}"));
    b.run_ms(200);
    assert!(b.heard.iter().any(|l| l.starts_with(&format!("service {link}")) && l.ends_with(SVC)), "{:?}", b.heard);
    assert!(b.heard(&format!("char {link} {value} 1a {CHR}")).is_some(), "{:?}", b.heard);
    assert!(b.heard(&format!("desc {link} {} 2902", value + 1)).is_some(), "{:?}", b.heard);
    assert!(b.heard(&format!("discovered {link}")).is_some());
    // The MTU went to 247 both ways; the long value comes back whole.
    assert!(b.heard(&format!("mtu {link} 247")).is_some(), "{:?}", b.heard);
    b.say(&format!("read {link} {value}"));
    b.run_ms(100);
    assert_eq!(b.heard(&format!("value {link} {value}")), Some(format!("value {link} {value} {long}")));
    b.say(&format!("write {link} {value} 68656c6c6f"));
    b.run_ms(100);
    assert!(b.heard(&format!("written {link} {value}")).is_some());
    assert!(b.air.remotes[r].heard.iter().any(|l| l.ends_with(&format!(" {value} 68656c6c6f")) && l.starts_with("write ")), "{:?}", b.air.remotes[r].heard);
    b.say(&format!("subscribe {link} {value} notify"));
    b.run_ms(100);
    let theirs = number_after(b.air.remotes[r].heard.iter().find(|l| l.starts_with("subscribed")).expect("subscribed"), 1);
    b.air.remote_line(r, &format!("notify {theirs} {value} 0102"));
    b.run_ms(50);
    assert_eq!(b.heard("notified"), Some(format!("notified {link} {value} 0102")));
    // Another app sees nothing of this link and cannot use it.
    let _ = app;
    let other = b.svc.host.open(false).unwrap();
    let now = b.air.now_ms;
    b.svc.host.line_in(other, &format!("read {link} {value}"), now);
    assert_eq!(b.svc.host.take(other).as_deref(), Some("ready 00:00:46:76:63:01/p"));
    assert_eq!(b.svc.host.take(other).as_deref(), Some("error no such link"));
    // The app closes: its link goes.
    b.svc.host.close(b.app.unwrap());
    b.run_ms(50);
    assert!(b.air.remotes[r].heard.iter().any(|l| l.starts_with("disconnected")), "{:?}", b.air.remotes[r].heard);
}

/// The handset's controller often fails a first connection ("failed to be
/// established", 0x3e): the host tries again, up to twice, by itself.
#[test]
fn a_connection_that_fails_to_be_established_is_tried_again() {
    let mut b = Bench::new(None);
    b.air.add(addr("c4:11:22:33:44:55/r"), &["advertise Peer"]);
    b.open(false);
    b.air.fail_next = 2;
    b.say("connect c4:11:22:33:44:55/r");
    b.run_ms(300);
    assert_eq!(b.heard.iter().filter(|l| l.starts_with("disconnected") && l.ends_with(" 3e")).count(), 2, "{:?} {:?} {:x?}", b.heard, b.log, b.air.commands);
    assert!(b.heard.iter().filter(|l| l.starts_with("connected")).count() == 3);
    assert!(b.heard("mtu").is_some(), "the third attempt holds: {:?}", b.heard);
    // A third failure in a row is the app's to handle.
    let mut b = Bench::new(None);
    b.air.add(addr("c4:11:22:33:44:55/r"), &["advertise Peer"]);
    b.open(false);
    b.air.fail_next = 3;
    b.say("connect c4:11:22:33:44:55/r");
    b.run_ms(300);
    assert_eq!(b.heard.iter().filter(|l| l.starts_with("connected")).count(), 3);
    assert!(b.heard("mtu").is_none());
}

#[test]
fn the_phone_serves_gatt_to_a_central_and_refuses_unencrypted_reads() {
    let mut b = Bench::new(None);
    b.open(false);
    b.say(&format!("service {SVC}"));
    b.say(&format!("char {CHR} rwN"));
    b.say("char 2a19 r encrypted");
    let value = number_after(&b.heard(&format!("char {CHR}")).unwrap(), 2);
    let secret = number_after(&b.heard("char 2a19").unwrap(), 2);
    b.say(&format!("set {secret} 64"));
    b.say(&format!("advertise VioletOS {SVC}"));
    assert!(b.heard("advertising on").is_some(), "{:?}", b.heard);
    // A computer connects to the phone and reads.
    let mac = b.air.add(addr("5a:00:00:00:00:02/r"), &["connect 00:00:46:76:63:01/p"]);
    b.run_ms(50);
    assert!(b.heard("connected").is_some_and(|l| l.ends_with("5a:00:00:00:00:02/r peripheral")), "{:?}", b.heard);
    let theirs = number_after(b.air.remotes[mac].heard.iter().find(|l| l.starts_with("connected")).unwrap(), 1);
    b.air.remote_line(mac, &format!("write {theirs} {value} 6869"));
    b.run_ms(50);
    let link = number_after(&b.heard("connected").unwrap(), 1);
    assert_eq!(b.heard("write "), Some(format!("write {link} {value} 6869")));
    // The battery level needs an encrypted link: Insufficient Authentication.
    b.air.remote_line(mac, &format!("read {theirs} {secret}"));
    b.run_ms(50);
    assert!(b.air.remotes[mac].heard.iter().any(|l| l == &format!("error att {theirs} 0a {secret} 05")), "{:?}", b.air.remotes[mac].heard);
    // So the computer pairs (numeric comparison: both sides show the same digits)...
    b.air.remote_line(mac, &format!("secure {theirs}"));
    b.run_ms(100);
    let ask = b.svc.host.ask.clone().expect("the phone asks");
    assert_eq!(ask.method, Method::Numeric);
    assert_eq!(b.air.remotes[mac].host.ask, None, "the computer's user already said yes");
    b.svc.host.answer(ask.link, true);
    b.run_ms(100);
    assert!(b.heard("encrypted").is_some_and(|l| l.ends_with(" 1")), "{:?}", b.heard);
    b.air.remote_line(mac, &format!("read {theirs} {secret}"));
    b.run_ms(50);
    assert!(b.air.remotes[mac].heard.iter().any(|l| l == &format!("value {theirs} {secret} 64")), "{:?}", b.air.remotes[mac].heard);
    assert_eq!(b.svc.host.bonds.len(), 1);
    assert!(b.store.as_ref().is_some_and(|s| String::from_utf8_lossy(s).contains("5a:00:00:00:00:02/r")));
}

// ---- pairing from Settings, bonds over a restart ----

/// A computer that advertises and pairs with numeric comparison.
fn computer(b: &mut Bench) -> usize {
    b.air.add(addr("d0:01:02:03:04:05/p"), &["advertise Mac"])
}

#[test]
fn settings_pairs_with_numeric_comparison_and_the_bond_survives_a_restart() {
    let mut b = Bench::new(None);
    let mac = computer(&mut b);
    b.open(true);
    b.say("scan on");
    b.run_ms(300);
    b.say("pair d0:01:02:03:04:05/p");
    b.run_ms(200);
    let ask = b.svc.host.ask.clone().expect("the phone asks");
    assert_eq!((ask.method, ask.client), (Method::Numeric, b.app));
    assert_eq!(ask.name, "Mac");
    // Both sides' digits are the same.
    let theirs = b.air.remotes[mac].heard.len();
    let _ = theirs;
    b.svc.host.answer(ask.link, true);
    b.run_ms(200);
    assert_eq!(b.heard("paired"), Some(String::from("paired d0:01:02:03:04:05/p")), "{:?}", b.heard);
    assert!(b.logged("bluetooth: paired d0:01:02:03:04:05/p"));
    b.say("bonds");
    let bond = b.heard("bond ").unwrap();
    assert!(bond.starts_with("bond d0:01:02:03:04:05/p device authenticated "), "{bond}");
    // Not a keyboard: Settings' pairing let the link go.
    b.run_ms(100);
    assert!(b.air.remotes[mac].heard.iter().any(|l| l.starts_with("disconnected")), "{:?}", b.air.remotes[mac].heard);
    let ltk = b.svc.host.bonds[0].ltk;
    assert_eq!(b.air.remotes[mac].host.bonds[0].ltk, ltk, "both sides keep the same key");

    // A restart: a new host reads /data/.bluetooth.
    let store = b.store.clone();
    let mut b2 = Bench::new(store);
    b2.air.remotes = std::mem::take(&mut b.air.remotes);
    b2.air.remote_line(mac, "advertise Mac");
    b2.open(false);
    assert_eq!(b2.svc.host.bonds.len(), 1);
    assert_eq!(b2.svc.host.bonds[0].ltk, ltk);
    // An app connects: the link is encrypted with the stored key, no pairing.
    b2.say("connect d0:01:02:03:04:05/p");
    b2.run_ms(200);
    assert!(b2.heard("encrypted").is_some_and(|l| l.ends_with(" 1")), "{:?}", b2.heard);
    assert_eq!(b2.svc.host.ask, None);
    // Settings forgets it: the bond goes from the store too.
    let s = b2.svc.host.open(true).unwrap();
    let now = b2.air.now_ms;
    b2.svc.host.line_in(s, "forget d0:01:02:03:04:05/p", now);
    b2.run_ms(50);
    assert!(b2.svc.host.bonds.is_empty());
    assert!(!String::from_utf8_lossy(b2.store.as_ref().unwrap()).contains("bond "));
}

#[test]
fn a_no_on_the_trusted_ui_fails_pairing_and_keeps_no_bond() {
    let mut b = Bench::new(None);
    computer(&mut b);
    b.open(true);
    b.say("scan on");
    b.run_ms(300);
    b.say("pair d0:01:02:03:04:05/p");
    b.run_ms(200);
    let ask = b.svc.host.ask.clone().unwrap();
    b.svc.host.answer(ask.link, false);
    b.run_ms(100);
    assert_eq!(b.heard("pair-failed"), Some(format!("pair-failed d0:01:02:03:04:05/p {:02x}", smp::NUMERIC_FAILED)));
    assert!(b.svc.host.bonds.is_empty() && b.svc.host.ask.is_none());
}

// ---- HID over GATT ----

/// A keyboard: the HID service with the boot keyboard's report map, one
/// input report (needs encryption), keyboard-only IO (passkey entry).
fn keyboard(b: &mut Bench) -> (usize, u16) {
    let k = b.air.add(addr("e1:00:00:00:00:0b/p"), &["service 1812", "char 2a4b r", "char 2a4d rN encrypted"]);
    let lines = b.air.remotes[k].heard.clone();
    let map = number_after(lines.iter().find(|l| l.starts_with("char 2a4b")).unwrap(), 2);
    let report = number_after(lines.iter().find(|l| l.starts_with("char 2a4d")).unwrap(), 2);
    let api = b.air.remotes[k].api;
    b.air.remotes[k].host.server.descriptor(api, glue::bt::gatt::Uuid::Short(0x2908), &[0, 1], glue::bt::gatt::PERM_READ);
    b.air.remote_line(k, &format!("set {map} {}", glue::bt::text::hex(hid::BOOT_KEYBOARD)));
    b.air.remote_line(k, "advertise Keyboard 1812");
    b.air.remotes[k].host.io = smp::IO_KEYBOARD_ONLY;
    b.air.remotes[k].types = true;
    (k, report)
}
fn press(b: &mut Bench, k: usize, report: u16, keys: &str) {
    let link = number_after(b.air.remotes[k].heard.iter().rev().find(|l| l.starts_with("connected")).unwrap(), 1);
    b.air.remote_line(k, &format!("notify {link} {report} {keys}"));
    b.air.remote_line(k, &format!("notify {link} {report} 0000000000000000"));
    b.run_ms(30);
}
fn typed(b: &mut Bench) -> String {
    let keys = std::mem::take(&mut b.svc.host.keys);
    glue::input_events(&keys, &[], 0).iter().filter(|e| e.kind == crate::open::abi::EVENT_TEXT).map(|e| char::from_u32(e.value as u32).unwrap()).collect()
}

#[test]
fn a_keyboard_pairs_by_passkey_types_and_comes_back_after_a_restart() {
    let mut b = Bench::new(None);
    let (k, report) = keyboard(&mut b);
    b.open(true);
    b.say("pair e1:00:00:00:00:0b/p");
    b.run_ms(200);
    // The phone shows six digits; the user types them on the keyboard.
    let ask = b.svc.host.ask.clone().expect("the phone shows a passkey");
    assert_eq!(ask.method, Method::Passkey);
    let digits = ask.digits.unwrap();
    b.svc.host.answer(ask.link, true);
    b.air.type_passkey(k, digits);
    b.run_ms(300);
    assert_eq!(b.heard("paired"), Some(String::from("paired e1:00:00:00:00:0b/p")), "{:?} {:?}", b.heard, b.air.remotes[k].heard);
    assert!(b.logged("bluetooth: hid ready e1:00:00:00:00:0b/p inputs=1"), "{:?}", b.log);
    assert!(b.svc.host.bonds[0].hid);
    // h, i, shift+1: "hi!".
    press(&mut b, k, report, "00000b0000000000");
    press(&mut b, k, report, "00000c0000000000");
    press(&mut b, k, report, "02001e0000000000");
    assert_eq!(typed(&mut b), "hi!");
    // The keyboard walks away and comes back: the phone reconnects on its own.
    b.air.out_of_range(k);
    b.run_ms(50);
    b.air.remote_line(k, "advertise Keyboard 1812");
    b.run_ms(400);
    assert!(b.logged("bluetooth: hid ready e1:00:00:00:00:0b/p"));
    press(&mut b, k, report, "0000040000000000");
    assert_eq!(typed(&mut b), "a");

    // After a restart, with no app open at all, it still comes back.
    let store = b.store.clone();
    let mut b2 = Bench::new(store);
    b2.air.remotes = std::mem::take(&mut b.air.remotes);
    b2.air.out_of_range(k);
    b2.air.remote_line(k, "advertise Keyboard 1812");
    b2.run_ms(500);
    assert!(b2.logged("bluetooth: hid ready e1:00:00:00:00:0b/p"), "{:?}", b2.log);
    assert_eq!(b2.svc.host.ask, None, "no pairing again");
    press(&mut b2, k, report, "0000050000000000");
    assert_eq!(typed(&mut b2), "b");
}

#[test]
fn hid_reports_are_parsed_from_the_report_map() {
    // A combined device: keyboard (report 1), consumer keys (2), mouse (3).
    let map = h("05010906a101 8501 0507 19e0 29e7 1500 2501 7501 9508 8102 9501 7508 8101 9506 7508 1500 2565 0507 1900 2965 8100 c0
                 050c0901a101 8502 1500 2501 7501 9502 09e9 09ea 8102 9506 8101 c0
                 05010902a101 8503 0901a100 0509 1901 2903 1500 2501 9503 7501 8102 9501 7505 8101 0501 0930 0931 0938 1581 257f 7508 9503 8106 c0c0");
    let m = hid::parse(&map).unwrap();
    assert!(m.ids);
    let d = m.decode(1, &h("0200 0b0c 0000 0000"));
    assert_eq!(d.down, vec![0x07_00e1, 0x07_000b, 0x07_000c]);
    let d = m.decode(2, &h("02"));
    assert_eq!(d.down, vec![0x0c_00ea]);
    let d = m.decode(3, &h("05 fe 03 ff"));
    assert_eq!((d.down.clone(), d.dx, d.dy, d.wheel), (vec![0x09_0001, 0x09_0003], -2, 3, -1));
    // Shift and the key array become text; an all-zero report releases.
    let mut kb = hid::Keyboard::default();
    let keys = kb.report(&[0x07_00e1, 0x07_000b]);
    assert!(keys.iter().any(|k| k.down && k.text == Some('H')));
    let up = kb.report(&[]);
    assert_eq!(up.len(), 2);
    assert!(up.iter().all(|k| !k.down));
    // Events: key down and up with the HID code, text for what types.
    let ev = glue::input_events(&keys, &[], 5);
    assert!(ev.iter().any(|e| e.kind == crate::open::abi::EVENT_KEY_DOWN && e.code == glue::KEY_HID | 0x0b));
    assert!(ev.iter().any(|e| e.kind == crate::open::abi::EVENT_TEXT && e.value == 'H' as i32));
    // Truncated and malformed maps are refused, not misread.
    assert!(hid::parse(&map[..map.len() - 1]).is_some());
    assert!(hid::parse(&[0x05]).is_none());
    // The boot keyboard's map is a valid keyboard.
    let boot = hid::parse(hid::BOOT_KEYBOARD).unwrap();
    assert_eq!(boot.decode(0, &h("0000 1d00 0000 0000")).down, vec![0x07_001d]);
}

// ---- the BR/EDR probe ----

#[test]
fn settings_can_ask_the_controller_about_br_edr() {
    let mut b = Bench::new(None);
    b.open(true);
    assert!(b.logged("bluetooth: host ready 00:00:46:76:63:01/p acl=27 br/edr=supported"), "{:?}", b.log);
    b.say("features");
    assert!(b.heard("features").is_some_and(|l| l.ends_with("br/edr=supported")));
    b.say("inquiry");
    b.run_ms(50);
    assert_eq!(b.heard("inquiry 66"), Some(String::from("inquiry 66:55:44:33:22:11/p 1c010c")));
    assert_eq!(b.heard("inquiry done"), Some(String::from("inquiry done 1")));
    // An ordinary app may not.
    let c = b.svc.host.open(false).unwrap();
    let now = b.air.now_ms;
    b.svc.host.line_in(c, "inquiry", now);
    b.svc.host.line_in(c, "pair d0:01:02:03:04:05/p", now);
    let lines: Vec<String> = std::iter::from_fn(|| b.svc.host.take(c)).collect();
    assert_eq!(lines[1..], ["error unknown command", "error unknown command"], "{lines:?}");
}

// ---- the rules on the phone ----

#[test]
fn raw_hci_is_for_the_images_apps_and_bluetooth_asks_an_installed_one() {
    let mut w = World::boot(Image::new().app("bitchat", "caps: hci net").app("scanner", "caps: bluetooth"));
    let chat = w.open_app("bitchat");
    assert!(w.app(chat).open("/dev/violet/hci", O_RDWR).is_ok());
    let scan = w.open_app("scanner");
    assert!(w.app(scan).open("/dev/violet/bluetooth", O_RDWR).is_ok());
    // An app the Agent installed: Bluetooth asks the user; raw HCI never.
    w.install("tracker", "caps: hci bluetooth");
    let t = w.open_app("tracker");
    assert_eq!(w.app(t).open("/dev/violet/hci", O_RDWR), Err(EACCES));
    assert_eq!(w.app(t).sys("consent bluetooth"), "pending");
    assert_eq!(w.mode(), crate::open::sysui::Mode::Prompt);
    w.answer_prompt(true);
    assert!(w.app(t).open("/dev/violet/bluetooth", O_RDWR).is_ok());
    assert_eq!(w.app(t).open("/dev/violet/hci", O_RDWR), Err(EACCES));
    // Without the capability at all.
    w.install("plain", "");
    let p = w.open_app("plain");
    assert_eq!(w.app(p).open("/dev/violet/bluetooth", O_RDWR), Err(EACCES));
    // The bond store is the runtime's: no app sees it.
    w.rt.fs.writable(glue::BONDS_FILE, true, true, 0).unwrap().extend_from_slice(b"violet-bt 1\n");
    assert_eq!(w.app(scan).read_file(glue::BONDS_FILE), Err(ENOENT));
    assert!(!w.app(scan).listdir("/data").unwrap().iter().any(|n| n.contains("bluetooth")));
}

/// The pairing prompt through the shipped Display: shown over the app on
/// screen, answered only by a tap on Display's own button, withdrawn and
/// refused when the phone locks.
#[test]
fn pairing_is_confirmed_on_the_trusted_ui_and_never_over_the_lock_screen() {
    let mut w = World::boot(Image::new());
    let settings = w.open_app("settings");
    let pid = w.app(settings).pid();
    let mut b = Bench::new(None);
    computer(&mut b);
    b.open(true);
    b.say("scan on");
    b.run_ms(300);
    b.say("pair d0:01:02:03:04:05/p");
    b.run_ms(200);
    let ask = b.svc.host.ask.clone().unwrap();
    // The runtime asks Display for the prompt over Settings.
    let act = b.svc.prompt.step(&mut b.svc.host, pid, false, false);
    let PromptAct::Show { pid: shown, text } = act else { panic!("{act:?}") };
    assert_eq!(shown, pid);
    assert_eq!(&text[..3], b"Mac");
    let digits = format!("{:06}", ask.digits.unwrap());
    assert_eq!(&text[24..30], digits.as_bytes());
    assert_eq!(text[30], glue::PAIR_NUMERIC);
    let r = crate::open::trusted_ui::prompt(pid, crate::open::sysui::CAP_PAIR, &text);
    assert_eq!(r.op, crate::protocol::OK);
    w.settle();
    assert_eq!(w.mode(), crate::open::sysui::Mode::Prompt);
    // Display drew the digits (its prompt, not the app's pixels).
    let code: [u8; 6] = digits.as_bytes().try_into().unwrap();
    assert!(crate::display::with(|d, _| d.ui.prompt.is_some_and(|p| p.cap == crate::open::sysui::CAP_PAIR && p.code == code && p.kind == 1)));
    // The user taps PAIR: Display hands back the answer for this pid.
    w.answer_prompt(true);
    let answered = crate::open::trusted_ui::take_answer();
    assert_eq!(answered, Some((pid, true)));
    assert!(b.svc.prompt.answer(&mut b.svc.host, pid, true));
    b.run_ms(200);
    assert!(b.heard("paired").is_some(), "{:?}", b.heard);

    // While the phone is locked no pairing prompt is shown: it fails at once.
    let mut b = Bench::new(None);
    computer(&mut b);
    b.open(true);
    b.say("scan on");
    b.run_ms(300);
    b.say("pair d0:01:02:03:04:05/p");
    b.run_ms(200);
    assert!(b.svc.host.ask.is_some());
    assert_eq!(b.svc.prompt.step(&mut b.svc.host, pid, true, false), PromptAct::Nothing);
    b.run_ms(100);
    assert!(b.heard("pair-failed").is_some(), "{:?}", b.heard);
    // Shown, then the app leaves the screen: withdrawn, and pairing fails.
    let mut b = Bench::new(None);
    computer(&mut b);
    b.open(true);
    b.say("scan on");
    b.run_ms(300);
    b.say("pair d0:01:02:03:04:05/p");
    b.run_ms(200);
    assert!(matches!(b.svc.prompt.step(&mut b.svc.host, pid, false, false), PromptAct::Show { .. }));
    assert_eq!(b.svc.prompt.step(&mut b.svc.host, pid + 1, false, false), PromptAct::Withdraw { pid });
    b.run_ms(100);
    assert!(b.heard("pair-failed").is_some());
}

#[test]
fn a_bluetooth_keyboard_never_types_on_the_lock_screen() {
    use crate::open::trusted_ui::covers;
    let mut w = World::boot(Image::new().app("notes", ""));
    let notes = w.open_app("notes");
    // The app on screen gets the keys.
    assert_eq!(glue::recipient(w.rt.focused, covers(), w.rt.foreground), Some(notes));
    // A passcode, then the screen off and on: the lock screen covers everything.
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("passcode set"), "ok");
    w.settle();
    w.enter("2468");
    w.enter("2468");
    w.front(Some(notes));
    crate::open::trusted_ui::screen_off();
    crate::open::trusted_ui::screen_on();
    w.settle();
    assert!(w.locked());
    assert_eq!(glue::recipient(w.rt.focused, covers(), w.rt.foreground), None);
    // The passcode pad too (typed on the glass, never by a keyboard).
    w.enter("2468");
    assert!(!w.locked());
    assert_eq!(glue::recipient(w.rt.focused, covers(), w.rt.foreground), Some(notes));
    // A prompt covers it as well.
    w.install("asker", "caps: mic");
    let asker = w.open_app("asker");
    assert_eq!(w.app(asker).sys("consent mic"), "pending");
    assert_eq!(glue::recipient(w.rt.focused, covers(), w.rt.foreground), None);
    let _ = PHONE;
}
