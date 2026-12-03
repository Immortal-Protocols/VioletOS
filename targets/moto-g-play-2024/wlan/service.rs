#[path = "scan.rs"]
mod scan;
#[path = "../../moto-g-pure/station.rs"]
mod station;

use crate::protocol::*;
use core::{ptr::addr_of_mut, slice};
use scan::passive_scan::AccessPoint;
use scan::Results;
use scan::{scan_entry, select};
// station.rs uses the same scanner's AccessPoint type.
use scan::passive_scan;

const SOCKETS: *mut u8 = 0x0b00_0000 as *mut u8;
static mut RESULTS: Results = unsafe { core::mem::zeroed() };
static mut PREVIOUS: [scan::ScanIdentity; 64] = unsafe { core::mem::zeroed() };
static mut PREVIOUS_COUNT: usize = 0;
static mut SELECTED: AccessPoint = unsafe { core::mem::zeroed() };

extern "C" {
    fn fg_platform_init() -> i32;
    fn fg_driver_available() -> i32;
    fn fg_driver_start() -> i32;
    fn fg_driver_poll();
    fn fg_driver_scan_started() -> i32;
    fn fg_driver_scan(start: i32) -> i32;
    fn fg_driver_join(pmk: *const u8, open: u32) -> i32;
    fn fg_driver_link() -> i32;
    fn fg_driver_leave() -> i32;
    fn fg_driver_mac(mac: *mut u8);
    fn fg_radio_stage(stage: u32);
    fn ipc_try_receive(slot: u32, message: *mut Message) -> u32;
    fn open_sockets_poll(base: *mut u8, online: u32);
    fn station_net_join(mac: *const u8) -> i32;
    fn station_net_close();
    fn fg_wifi_counts(rekeys: *mut u32, reason: *mut u32);
    fn fg_wifi_event(code: u32, detail: u32);
    fn station_net_has_address() -> i32;
    fn station_net_poll();
    // Frames the last station_net_poll took (ip/client.c).
    fn station_net_frames() -> u32;
    fn yield_cpu();
    fn station_net_uuid(out: *mut u8) -> i32;
}

// The Radio process serves IPC and invokes the firmware driver on one thread.
// Only the callbacks below borrow mutable scan state.
#[no_mangle]
unsafe extern "C" fn fogona_station_beacon(data: *const u8, count: usize, rssi: i32) {
    if (36..=768).contains(&count) {
        (*addr_of_mut!(RESULTS)).frame_with_signal(slice::from_raw_parts(data, count), rssi as i8);
    }
}

#[no_mangle]
unsafe extern "C" fn fg_station_clear(connected: u32) {
    let results = &mut *addr_of_mut!(RESULTS);
    PREVIOUS_COUNT = results.ap_count;
    for (slot, ap) in (*addr_of_mut!(PREVIOUS)).iter_mut().zip(&results.aps[..results.ap_count]) {
        *slot = scan::ScanIdentity::from_ap(ap);
    }
    results.clear();
    if connected != 0 {
        let ap = &*addr_of_mut!(SELECTED);
        results.preferred_ssid = ap.ssid;
        results.preferred_len = ap.ssid_len;
    }
}

#[no_mangle]
unsafe extern "C" fn fg_station_pick(bssid: *mut u8, mhz: *mut u32, ssid: *mut u8) -> u32 {
    let ap = &*addr_of_mut!(SELECTED);
    let Some(frequency) = scan::frequency(ap) else { return 0 };
    core::ptr::copy_nonoverlapping(ap.bssid.as_ptr(), bssid, ap.bssid.len());
    core::ptr::copy_nonoverlapping(ap.ssid.as_ptr(), ssid, ap.ssid_len);
    *mhz = frequency;
    ap.ssid_len as u32
}

#[no_mangle]
unsafe extern "C" fn fg_station_security(rsn: *mut u8, rsnxe: *mut u8, ext_len: *mut u32) -> u32 {
    let ap = &*addr_of_mut!(SELECTED);
    core::ptr::copy_nonoverlapping(ap.rsne.as_ptr(), rsn, ap.rsne_len);
    core::ptr::copy_nonoverlapping(ap.rsnxe.as_ptr(), rsnxe, ap.rsnxe_len);
    *ext_len = ap.rsnxe_len as u32;
    ap.rsne_len as u32
}

struct ActiveKey([u8; 32]);

impl Drop for ActiveKey {
    fn drop(&mut self) {
        for byte in &mut self.0 {
            unsafe { core::ptr::write_volatile(byte, 0) };
        }
    }
}

// fogona-station-wire.inc's frame buffer (STATION_REQUEST_MAX), which it
// stages in a 256-byte DMA slot.
const _: () = assert!(station::REQUEST_MAX == 192 && station::REQUEST_MAX <= 256);

#[no_mangle]
unsafe extern "C" fn fogona_station_request(
    mac: *const [u8; 6],
    associate: u32,
    out: *mut [u8; station::REQUEST_MAX],
) -> usize {
    // WMI configures this peer for legacy rates and non-QoS data.
    let mut ap = *addr_of_mut!(SELECTED);
    ap.wmm = false;
    station::request(&ap, *mac, associate != 0, &mut *out)
}

#[no_mangle]
unsafe extern "C" fn fogona_station_response(
    data: *const u8,
    count: usize,
    mac: *const [u8; 6],
    associate: u32,
) -> u32 {
    match station::response(
        slice::from_raw_parts(data, count),
        &*addr_of_mut!(SELECTED),
        *mac,
        associate != 0,
    ) {
        Some(Ok(aid)) => 1 + u32::from(aid),
        Some(Err(_)) => u32::MAX,
        None => 0,
    }
}

#[no_mangle]
unsafe extern "C" fn fogona_station_rates(out: *mut u8) -> usize {
    let ap = &*addr_of_mut!(SELECTED);
    core::ptr::copy_nonoverlapping(ap.rates.as_ptr(), out, ap.rate_count);
    ap.rate_count
}

#[no_mangle]
extern "C" fn radio_unix_time() -> u32 {
    let r = Message::new(GET, 0x405e, 0).call(7);
    if r.op == OK {
        r.value
    } else {
        0
    }
}

fn join_error(op: u32, reason: u32) -> Message {
    let mut reply = Message::error(op);
    reply.value = reason;
    reply
}

fn wait_driver(ms: u32, state: impl Fn() -> i32) -> i32 {
    let start = unsafe { ticks() };
    let timeout = unsafe { ticks_per_ms } * ms;
    loop {
        unsafe { fg_driver_poll() };
        let result = state();
        if result != 0 || unsafe { ticks() }.wrapping_sub(start) >= timeout {
            return result;
        }
        unsafe { delay_ms(1) };
    }
}

struct Recovery {
    id: u32,
    ap: AccessPoint,
    key: ActiveKey,
    since: u32,
    attempt: usize,
}

struct Radio {
    available: bool,
    enabled: bool,
    connected: u32,
    key: Option<ActiveKey>,
    recovery: Option<Recovery>,
}

impl Radio {
    fn leave(&mut self) {
        self.connected = 0;
        self.key = None;
        self.recovery = None;
        unsafe {
            station_net_close();
            open_sockets_poll(SOCKETS, 0);
            fg_driver_leave();
            fg_radio_stage(2);
        }
    }

    fn lost_link(&mut self) {
        let recovery = self.key.take().map(|key| Recovery {
            id: self.connected, ap: unsafe { *addr_of_mut!(SELECTED) }, key,
            since: unsafe { ticks() }, attempt: 0,
        });
        self.leave();
        self.recovery = recovery;
    }

    fn retry_link(&mut self) {
        const BACKOFF_MS: [u32; 3] = [500, 2_000, 4_000];
        let Some(r) = &self.recovery else { return };
        if unsafe { ticks() }.wrapping_sub(r.since) < BACKOFF_MS[r.attempt] * unsafe { ticks_per_ms } {
            return;
        }
        let mut r = self.recovery.take().unwrap();
        let result = self.try_join(r.id, r.ap, &r.key.0);
        if result.op != OK && result.value != JOIN_AUTH && r.attempt + 1 < BACKOFF_MS.len() {
            r.attempt += 1;
            r.since = unsafe { ticks() };
            self.recovery = Some(r);
        }
    }

    fn join(&mut self, id: u32, pmk: &[u8; 32]) -> Message {
        let (results, previous) = unsafe { (&*addr_of_mut!(RESULTS), &(&*addr_of_mut!(PREVIOUS))[..PREVIOUS_COUNT]) };
        let Some((candidate, id)) = select(results, previous, id) else {
            return join_error(OFFLINE, JOIN_NOT_FOUND);
        };
        if candidate.open != (*pmk == [0; 32]) {
            return join_error(INVALID, JOIN_NO_KEY);
        }
        self.recovery = None;
        let previous = self.key.take().map(|key| (self.connected, unsafe { *addr_of_mut!(SELECTED) }, key));
        if previous.is_some() {
            self.leave();
        }
        scan::join_or_restore(
            id, candidate, pmk,
            previous.as_ref().map(|(id, ap, key)| (*id, *ap, &key.0)),
            |last| scan::next_candidate(unsafe { &*addr_of_mut!(RESULTS) }, last, Some(last)),
            |id, ap, key| self.try_join(id, ap, key),
        )
    }

    fn try_join(&mut self, id: u32, ap: AccessPoint, pmk: &[u8; 32]) -> Message {
        unsafe { *addr_of_mut!(SELECTED) = ap };
        if unsafe { fg_driver_leave() } == 0 || unsafe { fg_driver_join(pmk.as_ptr(), ap.open as u32) } == 0 {
            return join_error(OFFLINE, JOIN_NO_ANSWER);
        }
        unsafe { fg_radio_stage(4) };
        let link = wait_driver(16000, || unsafe { fg_driver_link() });
        if link != 1 {
            if link == -3 { unsafe { fg_wifi_event(6, 0) }; }
            self.leave();
            return join_error(
                OFFLINE,
                match link {
                    -3 => JOIN_AUTH,
                    -1 => JOIN_NO_ANSWER,
                    _ => JOIN_HANDSHAKE_TIMEOUT,
                },
            );
        }
        unsafe { fg_radio_stage(5) };
        let mut mac = [0; 6];
        unsafe { fg_driver_mac(mac.as_mut_ptr()) };
        if unsafe { station_net_join(mac.as_ptr()) } == 0 {
            self.leave();
            unsafe { fg_wifi_event(8, 0) };
            return join_error(OFFLINE, JOIN_NO_ADDRESS);
        }
        self.connected = id;
        self.key = Some(ActiveKey(*pmk));
        unsafe { fg_wifi_event(7, 0); fg_radio_stage(6) };
        let mut reply = Message::result(id);
        reply.data[0] = if ap.open { 0 } else { 2 };
        reply
    }

    fn dispatch(&mut self, m: &Message) -> Message {
        match (m.op, m.key) {
            (GET, RADIO) => Message::result((self.available && self.enabled) as u32),
            (GET, PROFILE) => {
                let mut r = Message::result(self.connected).with_arg(self.enabled as u32 | PROFILE_SWITCH);
                if self.connected != 0 {
                    let ap = unsafe { &*addr_of_mut!(SELECTED) };
                    let results = unsafe { &*addr_of_mut!(RESULTS) };
                    r.data[0] = ap.channel;
                    r.data[1] = results.aps[..results.ap_count].iter().find(|p| p.bssid == ap.bssid)
                        .map_or(ap.rssi, |p| p.rssi) as u8;
                }
                r.data[2] = self.recovery.is_some() as u8;
                r.data[3] = self.available as u8;
                let (mut rekeys, mut reason) = (0, 0);
                unsafe { fg_wifi_counts(&mut rekeys, &mut reason) };
                r.data[4..8].copy_from_slice(&rekeys.to_le_bytes());
                r.data[8..12].copy_from_slice(&reason.to_le_bytes());
                r
            }
            (GET, NETWORK) => {
                Message::result((self.connected != 0) as u32).with_arg(self.enabled as u32)
            }
            (EXECUTE, RADIO | PROFILE) if m.value == 0 => {
                self.leave();
                if m.key == RADIO {
                    self.enabled = false;
                }
                Message::result(0)
            }
            (EXECUTE, RADIO) if m.value == 1 && self.available => {
                self.enabled = true;
                if self.connected == 0 && unsafe { fg_driver_leave() } == 0 {
                    return Message::error(OFFLINE);
                }
                let scan = || unsafe {
                    if self.connected != 0 {
                        station_net_poll();
                        open_sockets_poll(SOCKETS, 1);
                    }
                    fg_driver_scan(0)
                };
                if unsafe { fg_driver_scan(1) } < 0
                    || wait_driver(24000, || {
                        let status = scan();
                        if status != 0 { status } else { unsafe { fg_driver_scan_started() } }
                    }) != 1
                    || wait_driver(12000, scan) != 1 {
                    return Message::error(OFFLINE);
                }
                if self.connected == 0 {
                    unsafe { fg_radio_stage(3) };
                }
                Message::result(1)
            }
            (GET, SCAN) if self.available && self.enabled => {
                let results = unsafe { &*addr_of_mut!(RESULTS) };
                scan_entry(results, m.value as usize)
            }
            (EXECUTE, PROFILE) if self.enabled && m.value == self.connected => {
                Message::result(self.connected)
            }
            (EXECUTE, PROFILE) if self.available && self.enabled => self.join(m.value, &m.data),
            (EXECUTE, RADIO_TEST) if self.connected != 0 => {
                let mut uuid = [0; 36];
                if unsafe { station_net_uuid(uuid.as_mut_ptr()) } == 0 {
                    return Message::result(2);
                }
                let mut reply = Message::result(1);
                reply.put_text(&uuid);
                reply
            }
            _ => Message::error(OFFLINE),
        }
    }
}

pub fn run() -> ! {
    let ready = unsafe { fg_platform_init() } != 0;
    unsafe { fg_radio_stage(1) };
    let available = ready && unsafe { fg_driver_start() } != 0;
    if available {
        unsafe { fg_radio_stage(2) };
    }
    let mut state = Radio {
        available,
        enabled: available,
        connected: 0,
        key: None,
        recovery: None,
    };
    loop {
        unsafe {
            fg_driver_poll();
            state.available = available && fg_driver_available() != 0;
            if state.connected != 0 {
                if fg_driver_link() == 1 {
                    station_net_poll();
                    if station_net_has_address() == 0 {
                        state.lost_link();
                    }
                } else {
                    state.lost_link();
                }
            }
            state.retry_link();
            open_sockets_poll(SOCKETS, (state.connected != 0) as u32);
        }
        let mut request = Message::default();
        if unsafe { ipc_try_receive(SERVER, &mut request) } == 0 {
            // While frames are arriving go round again at once (giving the
            // CPU to any service of Radio's priority); nap only when quiet.
            if state.connected != 0 && unsafe { station_net_frames() } != 0 {
                unsafe { yield_cpu() };
            } else {
                unsafe { delay_ms(1) };
            }
        } else {
            let response = state.dispatch(&request);
            for byte in &mut request.data {
                unsafe { core::ptr::write_volatile(byte, 0) };
            }
            response.reply();
        }
    }
}
