//! Exercise the shipped Fogona dispatcher and transitions against a controllable
//! firmware/clock edge. No radio frames, devices or real profiles are involved.
#![allow(dead_code)]
#[path = "../../../runtime/protocol.rs"]
mod protocol;
include!("service.rs");

mod hardware {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    pub struct Fake {
        pub link: i32,
        pub dhcp: i32,
        pub scan: i32,
        pub scanning: bool,
        pub stopped: bool,
        pub attempts: Vec<u8>,
        pub stage: u32,
        pub now: u32,
    }
    thread_local! { static HW: RefCell<Fake> = RefCell::new(Fake::default()); }
    pub fn with<T>(f: impl FnOnce(&mut Fake) -> T) -> T {
        HW.with(|h| f(&mut h.borrow_mut()))
    }
    #[no_mangle]
    static ticks_per_ms: u32 = 1;
    #[no_mangle]
    extern "C" fn ticks() -> u32 {
        with(|h| h.now)
    }
    #[no_mangle]
    extern "C" fn fg_driver_leave_step() -> i32 {
        with(|h| h.stopped as i32)
    }
    #[no_mangle]
    unsafe extern "C" fn fg_driver_join(_: *const u8, _: u32) -> i32 {
        with(|h| h.attempts.push((*addr_of_mut!(SELECTED)).bssid[5]));
        1
    }
    #[no_mangle]
    extern "C" fn fg_driver_scan(_: i32) -> i32 {
        with(|h| h.scan)
    }
    #[no_mangle]
    extern "C" fn fg_driver_scan_started() -> i32 {
        with(|h| h.scanning as i32)
    }
    #[no_mangle]
    extern "C" fn fg_driver_link() -> i32 {
        with(|h| h.link)
    }
    #[no_mangle]
    extern "C" fn fg_driver_mac(_: *mut u8) {}
    #[no_mangle]
    extern "C" fn station_net_begin_join(_: *const u8) -> i32 {
        1
    }
    #[no_mangle]
    extern "C" fn station_net_join_step() -> i32 {
        with(|h| h.dhcp)
    }
    #[no_mangle]
    extern "C" fn station_net_close() {}
    #[no_mangle]
    extern "C" fn station_net_uuid(_: *mut u8) -> i32 {
        0
    }
    #[no_mangle]
    extern "C" fn open_sockets_poll(_: *mut u8, _: u32) {}
    #[no_mangle]
    extern "C" fn fg_radio_stage(stage: u32) {
        with(|h| h.stage = stage);
    }
    #[no_mangle]
    extern "C" fn fg_wifi_counts(_: *mut u32, _: *mut u32) {}
    #[no_mangle]
    extern "C" fn fg_wifi_event(_: u32, _: u32) {}
}

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn ap(id: u8, name: u8, channel: u8) -> AccessPoint {
    let mut ssid = [0; 32];
    ssid[0] = name;
    AccessPoint {
        bssid: [2, 0, 0, 0, 0, id],
        ssid,
        ssid_len: 1,
        channel,
        akm: 2,
        wpa2_psk_ccmp: true,
        ..AccessPoint::default()
    }
}
fn radio(aps: &[AccessPoint]) -> Radio {
    hardware::with(|h| {
        *h = hardware::Fake {
            stopped: true,
            ..Default::default()
        }
    });
    unsafe {
        let results = &mut *addr_of_mut!(RESULTS);
        results.clear();
        results.aps[..aps.len()].copy_from_slice(aps);
        results.ap_count = aps.len();
        PREVIOUS_COUNT = 0;
    }
    Radio {
        available: true,
        enabled: true,
        connected: 0,
        key: None,
        recovery: None,
        draining: false,
        job: None,
        token: 0,
        waiting: false,
        result: None,
    }
}
fn join(r: &mut Radio, ap: AccessPoint) -> Message {
    let mut m = Message::new(EXECUTE, PROFILE, ap.profile_id());
    m.data = [1; 32];
    r.dispatch(&m)
}
fn advance(r: &mut Radio, t: u32) {
    hardware::with(|h| h.now = t);
    r.advance(t);
}
fn complete(r: &mut Radio, t: u32) {
    hardware::with(|h| {
        h.link = 1;
        h.dhcp = 1;
    });
    for dt in 0..3 {
        advance(r, t + dt);
    }
}

#[test]
fn pending_scan_remains_queryable_and_has_separate_bringup_and_scan_deadlines() {
    let _lock = SERIAL.lock().unwrap();
    let mut r = radio(&[]);
    let token = r.dispatch(&Message::new(EXECUTE, RADIO, 1));
    assert_eq!(token.op, RADIO_PENDING);
    advance(&mut r, 23_000);
    assert_eq!(r.dispatch(&Message::new(GET, PROFILE, 0)).op, OK);
    hardware::with(|h| h.scanning = true);
    advance(&mut r, 23_999);
    advance(&mut r, 35_000);
    assert_eq!(r.dispatch(&token).op, RADIO_PENDING);
    advance(&mut r, 36_000);
    assert_eq!(r.dispatch(&token).op, OFFLINE);
    assert_eq!(r.dispatch(&token).op, INVALID);
}
#[test]
fn failed_switch_tries_an_alternate_and_returns_original_error_after_rollback() {
    let _lock = SERIAL.lock().unwrap();
    let a = ap(1, 1, 6);
    let b = ap(2, 2, 36);
    let c = ap(3, 2, 6);
    let mut r = radio(&[a, b, c]);
    let first = join(&mut r, a);
    complete(&mut r, 1);
    assert_eq!(r.dispatch(&first).value, a.profile_id());
    let token = join(&mut r, b);
    hardware::with(|h| h.stopped = false);
    advance(&mut r, 5);
    assert_eq!(r.dispatch(&token).op, RADIO_PENDING);
    hardware::with(|h| {
        h.stopped = true;
        h.link = -1;
    });
    advance(&mut r, 6);
    advance(&mut r, 7);
    advance(&mut r, 8);
    hardware::with(|h| h.link = -3);
    advance(&mut r, 9);
    complete(&mut r, 10);
    let response = r.dispatch(&token);
    assert_eq!((response.op, response.value), (OFFLINE, JOIN_AUTH));
    assert_eq!(
        r.dispatch(&Message::new(GET, PROFILE, 0)).value,
        a.profile_id()
    );
    hardware::with(|h| assert_eq!(h.attempts, [1, 2, 3, 1]));
}
#[test]
fn dhcp_timeout_and_status_read_while_acquiring() {
    let _lock = SERIAL.lock().unwrap();
    let a = ap(1, 1, 6);
    let mut r = radio(&[a]);
    let token = join(&mut r, a);
    hardware::with(|h| h.link = 1);
    advance(&mut r, 1);
    advance(&mut r, 2);
    advance(&mut r, 30_001);
    assert_eq!(r.dispatch(&Message::new(GET, NETWORK, 0)).value, 0);
    assert_eq!(r.dispatch(&token).op, RADIO_PENDING);
    advance(&mut r, 30_002);
    assert_eq!(r.dispatch(&token).value, JOIN_NO_ADDRESS);
}
#[test]
fn relink_falls_back_to_another_radio_without_an_external_ticket() {
    let _lock = SERIAL.lock().unwrap();
    let a = ap(1, 1, 36);
    let b = ap(2, 1, 6);
    let mut r = radio(&[a, b]);
    let token = join(&mut r, a);
    complete(&mut r, 1);
    assert_eq!(r.dispatch(&token).op, OK);
    r.lost_link(5);
    hardware::with(|h| h.link = -1);
    advance(&mut r, 505);
    advance(&mut r, 506);
    assert_eq!(r.dispatch(&Message::new(GET, PROFILE, 0)).data[2], 1);
    complete(&mut r, 2506);
    assert_eq!(r.connected, a.profile_id());
    hardware::with(|h| assert_eq!(h.attempts, [1, 1, 2]));
}

#[test]
fn late_stop_unblocks_the_next_request_after_a_foreground_timeout() {
    let _lock = SERIAL.lock().unwrap();
    let a = ap(1, 1, 6);
    let mut r = radio(&[a]);
    let token = join(&mut r, a);
    complete(&mut r, 1);
    assert_eq!(r.dispatch(&token).op, OK);
    hardware::with(|h| h.stopped = false);
    let leave = r.dispatch(&Message::new(EXECUTE, PROFILE, 0));
    advance(&mut r, 2003);
    assert_eq!(r.dispatch(&leave).op, OFFLINE);
    let next = join(&mut r, a);
    advance(&mut r, 2004);
    hardware::with(|h| assert_eq!(h.attempts.len(), 1));
    hardware::with(|h| h.stopped = true);
    complete(&mut r, 2005);
    assert_eq!(r.dispatch(&next).op, OK);
}
