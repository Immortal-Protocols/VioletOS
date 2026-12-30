//! The supplicant calls back synchronously on Radio's sole thread.
use super::{passive_scan::AccessPoint, radio_io, station, wlan_axi::Axi};
use crate::protocol::*;
use core::slice;

extern "C" {
    fn station_wpa_open(
        ctx: *mut core::ffi::c_void,
        mac: *const u8,
        ap: *const u8,
        ssid: *const u8,
        ssid_len: usize,
        beacon: *const u8,
        beacon_len: usize,
        assoc: *const u8,
        assoc_len: usize,
        pmk: *const u8,
        akm: i32,
        mfp: i32,
        pmkid: *const u8,
        pmksa: i32,
        ap_rsnxe: *const u8,
        ap_rsnxe_len: usize,
        own_rsnxe: *const u8,
        own_rsnxe_len: usize,
    ) -> i32;
    fn station_wpa_transition_disable() -> u8;
    fn station_wpa_rx(frame: *const u8, n: usize) -> i32;
    fn station_wpa_close();
    fn station_wpa_poll();
}

#[no_mangle]
pub(super) unsafe extern "C" fn radio_random(out: *mut u8, n: usize) -> i32 {
    static mut LAST: [u8; 16] = [0; 16];
    for chunk in slice::from_raw_parts_mut(out, n).chunks_mut(16) {
        let r = Message::new(GET, 0x405c, 0).call(7);
        let block: [u8; 16] = r.data[..16].try_into().unwrap();
        if r.op != OK || r.value != 16 || block == [0; 16] || LAST == block {
            return -1;
        }
        LAST = block;
        chunk.copy_from_slice(&block[..chunk.len()]);
    }
    0
}

#[no_mangle]
unsafe extern "C" fn radio_send_eapol(ctx: *mut Axi, p: *const u8, n: usize) -> i32 {
    if (*ctx).transmit_eapol(slice::from_raw_parts(p, n)).is_ok() {
        0
    } else {
        -1
    }
}
#[no_mangle]
unsafe extern "C" fn radio_set_ccmp(
    ctx: *mut Axi,
    pair: i32,
    id: i32,
    key: *const u8,
    seq: *const u8,
    n: usize,
) -> i32 {
    if key.is_null() || n > 8 || (n != 0 && seq.is_null()) || !(0..4).contains(&id) {
        return -1;
    }
    let counter = if n == 0 {
        &[]
    } else {
        slice::from_raw_parts(seq, n)
    };
    if (*ctx)
        .install_ccmp(pair != 0, id as u8, slice::from_raw_parts(key, 16), counter)
        .is_ok()
    {
        0
    } else {
        -1
    }
}

/// The integrity group key (IGTK) from the handshake or a group rekey, with
/// its 6-byte packet number. Only a link that negotiated management frame
/// protection takes one.
#[no_mangle]
unsafe extern "C" fn radio_set_igtk(ctx: *mut Axi, id: i32, key: *const u8, ipn: *const u8) -> i32 {
    if key.is_null() || ipn.is_null() || !(4..=5).contains(&id) {
        return -1;
    }
    let (key, ipn) = (slice::from_raw_parts(key, 16), slice::from_raw_parts(ipn, 6));
    if (*ctx).install_igtk(id as u8, key, ipn).is_ok() {
        0
    } else {
        -1
    }
}

/// A network's key from an app (SSID, its length, PMK), kept for this boot only.
static mut APP_KEY: ([u8; 32], usize, [u8; 32]) = ([0; 32], 0, [0; 32]);

/// Keep `pmk` for `ssid`; it wins over the USB-provisioned profile for that name.
pub fn remember_key(ssid: &[u8], pmk: &[u8; 32]) {
    let n = ssid.len().min(32);
    unsafe {
        let key = &mut *core::ptr::addr_of_mut!(APP_KEY);
        key.0 = [0; 32];
        key.0[..n].copy_from_slice(&ssid[..n]);
        key.1 = n;
        key.2 = *pmk;
    }
}

fn app_key(ssid: &[u8]) -> Option<[u8; 32]> {
    let key = unsafe { &*core::ptr::addr_of!(APP_KEY) };
    (key.1 != 0 && key.1 == ssid.len() && key.0[..key.1] == *ssid).then_some(key.2)
}

/// Whether a PSK for `ssid` is at hand (from an app or provisioned over USB),
/// for choosing between SAE and PSK on a transition-mode access point.
pub fn have_key(ssid: &[u8]) -> bool {
    app_key(ssid).is_some() || profile_key(ssid).is_some()
}

/// The WPA2-Personal handshake with the network's PSK.
pub fn authorize(axi: &mut Axi, ap: &AccessPoint) -> Result<(), u32> {
    let mut profile = Message::result(0);
    if let Some(pmk) = app_key(&ap.ssid[..ap.ssid_len]) {
        profile.data = pmk;
    } else {
        let mut q = Message::new(GET, 0x405d, ap.ssid_len as u32);
        q.put_text(&ap.ssid[..ap.ssid_len]);
        profile = q.call(7);
        if profile.op != OK {
            return Err(50);
        }
    }
    let akm = if ap.akm == 6 { 6 } else { 2 };
    let result = handshake(axi, ap, &profile.data, akm, None, false);
    for byte in &mut profile.data {
        unsafe {
            core::ptr::write_volatile(byte, 0);
        }
    }
    result
}

/// The 4-way handshake after SAE (with its PMKID) or 802.1X (the PMK from
/// the EAP method), on the link `ap` describes (its `akm` and `mfp` as
/// join.rs chose them). Answers the Transition Disable bits message 3 carried.
pub fn authorize_with(axi: &mut Axi, ap: &AccessPoint, pmk: &[u8; 32], pmkid: Option<&[u8; 16]>) -> Result<u8, u32> {
    handshake(axi, ap, pmk, ap.akm, pmkid, true)?;
    Ok(unsafe { station_wpa_transition_disable() })
}

fn handshake(axi: &mut Axi, ap: &AccessPoint, pmk: &[u8; 32], akm: u8, pmkid: Option<&[u8; 16]>, pmksa: bool) -> Result<(), u32> {
    let mac = axi.station;
    // The same element as in the association request (station::request).
    let mut rsn = [0; station::RSN_MAX];
    let rsn_len = station::rsne(ap, &mut rsn);
    // The access point's RSN Extension element from its beacon, whatever the
    // key management: message 3 carries it whenever the beacon does, and
    // hostap refuses a message 3 that differs from what it was given (an
    // access point without one is as before). Ours exists only on an SAE
    // link by hash-to-element (station::rsnxe, as in the association).
    let own = station::rsnxe(ap);
    let ap_x = &ap.rsnxe[..ap.rsnxe_len];
    let own_x: &[u8] = own.as_ref().map_or(&[], |x| &x[..]);
    let rc = unsafe {
        station_wpa_open(
            (axi as *mut Axi).cast(),
            mac.as_ptr(),
            ap.bssid.as_ptr(),
            ap.ssid.as_ptr(),
            ap.ssid_len,
            ap.rsne.as_ptr(),
            ap.rsne_len,
            rsn.as_ptr(),
            rsn_len,
            pmk.as_ptr(),
            i32::from(akm),
            i32::from(ap.mfp),
            pmkid.map_or(core::ptr::null(), |p| p.as_ptr()),
            i32::from(pmksa),
            ap_x.as_ptr(),
            ap_x.len(),
            own_x.as_ptr(),
            own_x.len(),
        )
    };
    radio_io::trace(4, u32::from(rc == 0));
    if rc != 0 {
        return Err(JOIN_HANDSHAKE_TIMEOUT);
    }
    let start = radio_io::now();
    let mut frame = [0; 1536];
    // EAPOL frames from the access point. With a wrong key it never sends
    // message 3: it keeps repeating message 1 after our message 2. Only that
    // (message 1 at least three times) is reported as JOIN_AUTH, which makes
    // the Wi-Fi app ask for the password again; silence or one lost frame is
    // JOIN_HANDSHAKE_TIMEOUT. Neither costs a saved key.
    let mut received = 0u32;
    let result = (|| {
        while !radio_io::expired(start, 8000) {
            unsafe { station_wpa_poll() };
            let n = axi.receive_eapol(&mut frame)?;
            if n != 0 {
                received += 1;
                let result = unsafe { station_wpa_rx(frame.as_ptr(), n) };
                radio_io::trace(4, 0x10000 | ((result as u32 & 0xff) << 8) | u32::from(frame[6]));
                match result {
                    1 => return Ok(()),
                    -1 | -2 => return Err(JOIN_AUTH),
                    _ => {}
                }
            }
        }
        Err(if received >= 3 { JOIN_AUTH } else { JOIN_HANDSHAKE_TIMEOUT })
    })();
    if result.is_err() {
        unsafe { station_wpa_close() };
        // Keys this handshake may already have installed are of no more use.
        axi.leave();
    }
    result
}

extern "C" {
    fn station_net_host(mac: *const u8, wait_ms: u32) -> i32;
    fn station_net_relay_root(root: *const u8);
    fn station_net_leased() -> i32;
}
pub fn leased() -> bool {
    unsafe { station_net_leased() != 0 }
}
/// Drop the hosted IP network but keep the access point running.
pub unsafe fn close_net() {
    station_net_close();
    LINK_ERROR = false;
    TX_FAILURES = 0;
}
extern "C" {
    fn ap_wpa_start(radio: *mut core::ffi::c_void, aa: *const u8, spa: *const u8, pmk: *const u8) -> i32;
    fn ap_wpa_rx(frame: *const u8, n: usize) -> i32;
    fn ap_wpa_poll() -> i32;
    fn ap_wpa_done() -> i32;
    fn ap_wpa_report() -> u32;
}
pub fn handshake_report() -> u32 {
    unsafe { ap_wpa_report() }
}
// The keys a pairing code gives (ip/relay_link.c).
mod relay_link {
    extern "C" {
        pub fn relay_root(code: *const u8, len: usize, root: *mut u8);
        pub fn relay_wifi_key(root: *const u8, ssid: *const u8, len: usize, pmk: *mut u8);
    }
}
pub fn relay_root(code: &[u8]) -> [u8; 32] {
    let mut root = [0; 32];
    unsafe { relay_link::relay_root(code.as_ptr(), code.len(), root.as_mut_ptr()) };
    root
}
pub fn relay_wifi_key(root: &[u8; 32], ssid: &[u8]) -> [u8; 32] {
    let mut pmk = [0; 32];
    unsafe { relay_link::relay_wifi_key(root.as_ptr(), ssid.as_ptr(), ssid.len(), pmk.as_mut_ptr()) };
    pmk
}
/// Drive the access point's 4-way handshake with the associated phone.
/// A failed handshake waits for the phone to associate again.
pub fn authenticator_step(axi: &mut Axi, pmk: &[u8; 32], eapol: &[u8]) -> Result<(), u32> {
    unsafe {
        if core::mem::take(&mut axi.new_client) {
            let (aa, spa) = (axi.ap.bssid, axi.peer_address());
            ap_wpa_start((axi as *mut Axi).cast(), aa.as_ptr(), spa.as_ptr(), pmk.as_ptr());
        }
        let rc = if eapol.is_empty() { ap_wpa_poll() } else { ap_wpa_rx(eapol.as_ptr(), eapol.len()) };
        if rc < 0 {
            axi.client_state = 0;
        }
    }
    Ok(())
}
pub fn authenticated() -> bool {
    unsafe { ap_wpa_done() != 0 }
}
/// Read the provisioned pairwise master key for `ssid` from the supervisor.
pub fn profile_key(ssid: &[u8]) -> Option<[u8; 32]> {
    let mut q = Message::new(GET, 0x405d, ssid.len() as u32);
    q.put_text(ssid);
    let mut profile = q.call(7);
    if profile.op != OK {
        return None;
    }
    let key = profile.data[..32].try_into().ok();
    for byte in &mut profile.data {
        unsafe { core::ptr::write_volatile(byte, 0) };
    }
    key
}
/// Serve the phone's network on the access point and wait for its DHCP lease.
/// `root` is what the pairing code gives.
pub unsafe fn host_ip(dev: *mut Axi, root: &[u8; 32]) -> bool {
    DEVICE = dev;
    LINK_ERROR = false;
    station_net_relay_root(root.as_ptr());
    let mac = (*dev).ap.bssid;
    station_net_host(mac.as_ptr(), 0) != 0 && !LINK_ERROR
}
extern "C" {
    fn station_net_close();
    fn station_net_join(mac: *const u8) -> i32;
    fn station_net_poll();
    fn station_net_uuid(out: *mut u8) -> i32;
}
static mut DEVICE: *mut Axi = core::ptr::null_mut();
static mut LINK_ERROR: bool = false;
/// Transmit failures in a row. One full TX ring is not a dead link: lwIP
/// retransmits. Only a run of them (or a deauthentication) ends the link.
static mut TX_FAILURES: u32 = 0;
const TX_FAILURE_LIMIT: u32 = 32;
/// What the last join_ip saw (radio.rs records it on a stage-53 failure):
/// frames sent, sends that failed, frames received.
pub static mut JOIN_SENT: u32 = 0;
pub static mut JOIN_SEND_FAILED: u32 = 0;
pub static mut JOIN_RECEIVED: u32 = 0;
/// Whether the link was declared lost during it.
pub fn link_error() -> bool {
    unsafe { LINK_ERROR }
}
#[no_mangle]
unsafe extern "C" fn radio_l2_send(p: *const u8, n: usize) -> i32 {
    if DEVICE.is_null() {
        return -1;
    }
    if (*DEVICE).send_ip(slice::from_raw_parts(p, n)).is_err() {
        JOIN_SEND_FAILED += 1;
        TX_FAILURES += 1;
        if TX_FAILURES >= TX_FAILURE_LIMIT || !(*DEVICE).link_keyed() {
            LINK_ERROR = true;
        }
        return -1;
    }
    TX_FAILURES = 0;
    JOIN_SENT += 1;
    0
}
#[no_mangle]
unsafe extern "C" fn radio_l2_recv(p: *mut u8, n: usize) -> i32 {
    if DEVICE.is_null() || LINK_ERROR {
        return -1;
    }
    let mut key = [0; 1536];
    match (*DEVICE).poll_data(slice::from_raw_parts_mut(p, n), &mut key) {
        Ok((size, 0)) => {
            if size > 0 {
                JOIN_RECEIVED += 1;
            }
            size as i32
        }
        Ok((_, size)) if (*DEVICE).ap_mode => {
            ap_wpa_rx(key.as_ptr(), size);
            0
        }
        // A key frame after the handshake. Only hostap deciding that the
        // link must go (-1) ends it. A frame it merely rejects (-2: replayed
        // counter, bad MIC, malformed) can be anybody's and is dropped.
        Ok((_, size)) if station_wpa_rx(key.as_ptr(), size) != -1 => 0,
        _ => {
            LINK_ERROR = true;
            -1
        }
    }
}
/// Unix time from the phone, kept as (seconds, tick at those seconds). The 32-bit tick
/// counter wraps every few minutes, so `tick_clock` re-anchors it on every loop pass.
static mut PHONE_CLOCK: Option<(u32, u32)> = None;
pub fn tick_clock() {
    unsafe {
        if let Some((secs, at)) = PHONE_CLOCK {
            let per_s = ticks_per_ms * 1000;
            let whole = radio_io::now().wrapping_sub(at) / per_s;
            if whole > 0 {
                PHONE_CLOCK = Some((secs + whole, at.wrapping_add(whole * per_s)));
            }
        }
    }
}
extern "C" {
    fn station_net_phone_time(out: *mut u32) -> i32;
    fn station_net_relay_fault() -> i32;
    static ticks_per_ms: u32;
}
/// Ask the phone's relay for the time. Returns true when it answered.
pub unsafe fn phone_time() -> bool {
    let mut secs = 0u32;
    if station_net_phone_time(&mut secs) != 1 || secs < 1_704_067_200 {
        return false;
    }
    PHONE_CLOCK = Some((secs, radio_io::now()));
    true
}
/// Why the last `phone_time` got no link, as RELAY's failure code (0: it may still come).
pub fn relay_fault() -> u32 {
    // relay_link.h's relay_result
    match unsafe { station_net_relay_fault() } {
        3 => RELAY_WRONG_CODE,
        4 => RELAY_UPDATE_IPHONE,
        5 => RELAY_UPDATE_PHONE,
        _ => 0,
    }
}
/// The best Unix time Radio has (0: none): `radio_unix_time`.
pub fn unix_time() -> u32 {
    radio_unix_time()
}
#[no_mangle]
extern "C" fn radio_unix_time() -> u32 {
    let r = Message::new(GET, 0x405e, 0).call(7);
    if r.op == OK && r.value != 0 {
        return r.value;
    }
    tick_clock();
    unsafe { PHONE_CLOCK.map_or(0, |(secs, _)| secs) }
}
pub unsafe fn join_ip(dev: *mut Axi) -> bool {
    DEVICE = dev;
    LINK_ERROR = false;
    TX_FAILURES = 0;
    JOIN_SENT = 0;
    JOIN_SEND_FAILED = 0;
    JOIN_RECEIVED = 0;
    let mac = (*dev).station;
    station_net_join(mac.as_ptr()) != 0 && !LINK_ERROR
}
pub unsafe fn close() {
    station_net_close();
    station_wpa_close();
    if !DEVICE.is_null() {
        (*DEVICE).leave();
    }
    DEVICE = core::ptr::null_mut();
    LINK_ERROR = false;
    TX_FAILURES = 0;
}
pub unsafe fn poll() -> bool {
    station_wpa_poll();
    station_net_poll();
    !LINK_ERROR
}
pub unsafe fn uuid(out: &mut [u8; 36]) -> bool {
    station_net_uuid(out.as_mut_ptr()) == 1
}
