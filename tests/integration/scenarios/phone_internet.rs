//! Phone Internet: the network Radio hosts for Violet Relay on an iPhone
//! (runtime/protocol.rs's pairing code, targets/moto-g-pure/ip/relay_link.c's
//! keys, softap.rs and wlan_axi.rs's access point). There is no open network,
//! and nothing passes before the WPA2 handshake.
use crate::protocol::*;
use crate::radio::phone_clock::{PhoneClock, OLDEST};
use crate::radio::radio_io::{self, Air};
use crate::radio::wlan_axi::Axi;
use std::cell::RefCell;
use std::rc::Rc;

const STATION: [u8; 6] = [2, 17, 34, 51, 68, 85];
const PHONE: [u8; 6] = [6, 1, 2, 3, 4, 5];
const CODE: &[u8; 20] = b"3FA94C0B17DEHJKMNPQR";
const RSN: &[u8] = &[48, 20, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 2, 0, 0];

extern "C" {
    fn relay_root(code: *const u8, len: usize, root: *mut u8);
    fn relay_passphrase(root: *const u8, out: *mut u8);
    fn relay_wifi_key(root: *const u8, ssid: *const u8, len: usize, pmk: *mut u8);
    fn relay_link_key(root: *const u8, key: *mut u8);
}

/// Radio's random numbers (ip/client.c), which relay_link.c starts a link with. No link starts here:
/// ip/test/test_relay_link.c and companion/mac/Tests/PhoneInternetLinkHost.swift test those.
#[no_mangle]
extern "C" fn radio_random(_: *mut u8, _: usize) -> i32 {
    -1
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn a_pairing_code_names_an_encrypted_network_and_an_old_one_names_none() {
    assert!(valid_relay_code(CODE));
    for bad in [&CODE[..19], b"3FA94C0B17DEHJKMNPQRS", b"3fa94c0b17dehjkmnpqr", b"3FA94C0B17DEHJKMNPQU", b"3FA94C0B17DE", b""] {
        assert!(!valid_relay_code(bad), "{bad:?}");
    }
    assert!(old_relay_code(b"3FA94C0B17DE") && !old_relay_code(CODE));
    assert!(valid_relay_code(&relay_code(&core::array::from_fn(|i| (i * 37) as u8))));
    let mut ssid = [0; 32];
    let n = relay_ssid(CODE, &mut ssid);
    assert_eq!(&ssid[..n], b"VioletRelay-3FA9");

    // The values of Python's hmac and hashlib, which moto-relay uses, and of
    // companion/ios/Tests/RelayPairingTests.swift.
    let (mut root, mut word, mut pmk, mut link) = ([0u8; 32], [0xffu8; 17], [0u8; 32], [0u8; 32]);
    unsafe {
        relay_root(CODE.as_ptr(), CODE.len(), root.as_mut_ptr());
        relay_passphrase(root.as_ptr(), word.as_mut_ptr());
        relay_wifi_key(root.as_ptr(), ssid.as_ptr(), n, pmk.as_mut_ptr());
        relay_link_key(root.as_ptr(), link.as_mut_ptr());
    }
    assert_eq!(hex(&root), "0c867b8a305e341ef3010894ba563e233dc0c3d65184687765acfbed0cfe28ba");
    assert_eq!(&word, b"EKA2EDRMYNMAAWH0\0");
    assert_eq!(hex(&pmk), "f1d36f62005d5e3781820ad33b28699721e041a10bd6cff9ddff31da9127f0c4");
    assert_eq!(hex(&link), "d7d410480537fbddb3b0a832f13e13411941b0fa48c938a2b018f890a02ae852");
}

/// What the access point sent, from the 802.11 header on.
struct Heard(Rc<RefCell<Vec<Vec<u8>>>>);
impl Air for Heard {
    fn management(&mut self, frame: &[u8]) -> Vec<Vec<u8>> {
        self.0.borrow_mut().push(frame.to_vec());
        Vec::new()
    }
    fn eapol(&mut self, _: &[u8]) -> Vec<Vec<u8>> {
        Vec::new()
    }
}

fn from_phone(ap: &[u8; 6], kind: u8, body: &[u8]) {
    let mut f = vec![0u8; 24];
    f[0] = kind;
    f[4..10].copy_from_slice(ap);
    f[10..16].copy_from_slice(&PHONE);
    f[16..22].copy_from_slice(ap);
    f.extend_from_slice(body);
    radio_io::with(|m| m.receive_management(&f));
}

/// An Ethernet frame from the phone as the firmware hands it over.
fn data(ap: &[u8; 6], decrypted: bool) {
    let mut p = vec![0u8; 16];
    p[3] = 0x40;
    p[6] = 0x80;
    p[8] = 1;
    if decrypted {
        p[9] = 0x40;
    } else {
        p[10] = 0x04;
    }
    p.extend_from_slice(ap);
    p.extend_from_slice(&PHONE);
    p.extend_from_slice(&[8, 0, 0x45, 0, 0, 20]);
    p.resize(80, 0);
    p[0] = 80;
    radio_io::with(|m| m.receive_packet(&p));
}

fn poll(axi: &mut Axi) -> usize {
    axi.ap_poll(&mut [0; 1518], &mut [0; 1536]).unwrap().0
}

fn sent_data() -> usize {
    radio_io::with(|m| m.commands.iter().filter(|c| c[5] == 0x90).count())
}

#[test]
fn the_phones_network_is_encrypted_and_closed_until_the_handshake() {
    let heard = Rc::new(RefCell::new(Vec::new()));
    radio_io::reset();
    radio_io::with(|m| m.air = Some(Box::new(Heard(heard.clone()))));
    let mut axi = Axi::started(STATION);
    axi.start_ap(b"VioletRelay-3FA9", 6).unwrap();
    let ap = axi.ap.bssid;

    // The beacon and the probe response say privacy and WPA2 with CCMP and a password.
    let beacon = radio_io::with(|m| m.commands.iter().find(|c| c[5] != 0x90 && c.get(36) == Some(&0x18)).unwrap().clone());
    assert!(beacon.windows(RSN.len()).any(|w| w == RSN));
    let info = radio_io::with(|m| m.commands.iter().find(|c| c.get(36) == Some(&0x12)).unwrap()[64..].to_vec());
    assert_eq!((info[53], info[54]), (7, 6), "WPA2-PSK, encryption on");
    from_phone(&ap, 0x40, &[0, 0]);
    poll(&mut axi);
    let probe = heard.borrow_mut().pop().expect("a probe response");
    assert_eq!(probe[0], 0x50);
    assert_ne!(probe[34] & 0x10, 0, "privacy");
    assert!(probe.windows(RSN.len()).any(|w| w == RSN));

    // A phone that asks for an open network is not taken.
    from_phone(&ap, 0xb0, &[0, 0, 1, 0, 0, 0]);
    poll(&mut axi);
    assert_eq!(heard.borrow_mut().pop().unwrap()[0], 0xb0);
    from_phone(&ap, 0x00, &[0x31, 4, 10, 0]);
    poll(&mut axi);
    assert!(heard.borrow().is_empty());
    assert_ne!(axi.client_state, 2);

    let mut asks = vec![0x31, 4, 10, 0];
    asks.extend_from_slice(RSN);
    from_phone(&ap, 0x00, &asks);
    poll(&mut axi);
    assert_eq!(heard.borrow_mut().pop().unwrap()[0], 0x10);
    assert_eq!(axi.client_state, 2);

    // Associated is not admitted: no data either way before the keys.
    let mut out = [0u8; 64];
    out[..6].copy_from_slice(&PHONE);
    out[6..12].copy_from_slice(&ap);
    out[12] = 8;
    for decrypted in [false, true] {
        data(&ap, decrypted);
        assert_eq!(poll(&mut axi), 0);
    }
    axi.send_ip(&out).unwrap();
    assert_eq!(sent_data(), 0);

    // With them, only what the phone encrypted comes in, and what goes out is encrypted.
    axi.install_ccmp(true, 0, &[7; 16], &[]).unwrap();
    data(&ap, false);
    assert_eq!(poll(&mut axi), 0);
    data(&ap, true);
    assert_eq!(poll(&mut axi), 64);
    axi.send_ip(&out).unwrap();
    assert_eq!(sent_data(), 1);
    let frame = radio_io::with(|m| m.commands.iter().find(|c| c[5] == 0x90).unwrap().clone());
    assert_eq!(frame[12] & 2, 2, "protected");
}

#[test]
fn the_iphones_time_never_sets_the_clock_back_past_what_violetos_knows() {
    const PER_S: u32 = 1000;
    let mut clock = PhoneClock::new();
    assert_eq!(clock.unix(), 0);
    // Without a word from the runtime, no time from before this VioletOS existed.
    assert!(!clock.offer(0, 0) && !clock.offer(OLDEST - 1, 0));
    assert_eq!(clock.unix(), 0);
    assert!(clock.offer(OLDEST, 0));

    // With one, none from before that. The clock stays as it was.
    let built = 1_790_000_000;
    clock.at_least(built.into());
    assert!(!clock.offer(built - 1, 5 * PER_S));
    assert_eq!(clock.unix(), OLDEST);
    assert!(clock.offer(built, 5 * PER_S));
    assert_eq!(clock.unix(), built);

    // The floor only rises, and only with what the runtime knows.
    for unknown in [0, 1, u64::MAX] {
        clock.at_least(unknown);
        assert!(!clock.offer(built - 1, 5 * PER_S), "{unknown}");
    }
    // A wrong time from the future is not one the right time is refused for.
    assert!(clock.offer(u32::MAX - 1, 5 * PER_S) && clock.offer(built + 60, 5 * PER_S));

    // It runs across the tick counter's wrap, and stops at its end.
    assert!(clock.offer(built, u32::MAX - 500));
    clock.tick(499, PER_S);
    assert_eq!(clock.unix(), built + 1);
    clock.tick(1498, PER_S);
    assert_eq!(clock.unix(), built + 1);
    clock.tick(1500, PER_S);
    assert_eq!(clock.unix(), built + 2);
    assert!(clock.offer(u32::MAX, 0));
    clock.tick(3 * PER_S, PER_S);
    assert_eq!(clock.unix(), u32::MAX);
}
