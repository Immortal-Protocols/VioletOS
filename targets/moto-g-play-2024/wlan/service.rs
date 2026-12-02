#[path = "scan.rs"]
mod scan;
#[path = "../../moto-g-pure/station.rs"]
mod station;

use crate::protocol::*;
use core::{ptr::addr_of_mut, slice};
use scan::passive_scan::{AccessPoint, Results};
use scan::{scan_entry, select};
// station.rs uses the same scanner's AccessPoint type.
use scan::passive_scan;

const SOCKETS: *mut u8 = 0x0b00_0000 as *mut u8;
static mut RESULTS: Results = unsafe { core::mem::zeroed() };
static mut SELECTED: AccessPoint = unsafe { core::mem::zeroed() };

extern "C" {
    fn fg_platform_init() -> i32;
    fn fg_driver_start() -> i32;
    fn fg_driver_poll();
    fn fg_location_query(owner: u32, out: *mut u8) -> i32;
    fn fg_driver_scan(start: i32) -> i32;
    fn fg_driver_join(id: u32, pmk: *const u8) -> i32;
    fn fg_driver_link() -> i32;
    fn fg_driver_leave() -> i32;
    fn fg_driver_mac(mac: *mut u8);
    fn fg_radio_stage(stage: u32);
    fn ipc_try_receive(slot: u32, message: *mut Message) -> u32;
    fn open_sockets_poll(base: *mut u8, online: u32);
    fn station_net_join(mac: *const u8) -> i32;
    fn station_net_close();
    fn station_net_poll();
    // Frames the last station_net_poll took (ip/client.c).
    fn station_net_frames() -> u32;
    fn yield_cpu();
    fn station_net_uuid(out: *mut u8) -> i32;
}

// The Radio process serves IPC and invokes the firmware driver on one thread.
// Only the callbacks below borrow mutable scan state.
#[no_mangle]
unsafe extern "C" fn fogona_station_beacon(data: *const u8, count: usize) {
    if (36..=768).contains(&count) {
        (*addr_of_mut!(RESULTS)).frame(slice::from_raw_parts(data, count));
    }
}

#[no_mangle]
unsafe extern "C" fn fg_station_clear() {
    (*addr_of_mut!(RESULTS)).clear();
}

#[no_mangle]
unsafe extern "C" fn fg_station_pick(id: u32, bssid: *mut u8, mhz: *mut u32, ssid: *mut u8) -> u32 {
    let Some((ap, frequency)) = select(&*addr_of_mut!(RESULTS), id) else {
        return 0;
    };
    *addr_of_mut!(SELECTED) = ap;
    core::ptr::copy_nonoverlapping(ap.bssid.as_ptr(), bssid, ap.bssid.len());
    core::ptr::copy_nonoverlapping(ap.ssid.as_ptr(), ssid, ap.ssid_len);
    *mhz = frequency;
    ap.ssid_len as u32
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
    station::request(&*addr_of_mut!(SELECTED), *mac, associate != 0, &mut *out)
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

struct Radio {
    available: bool,
    enabled: bool,
    connected: u32,
}

impl Radio {
    fn leave(&mut self) {
        self.connected = 0;
        unsafe {
            station_net_close();
            open_sockets_poll(SOCKETS, 0);
            self.available &= fg_driver_leave() != 0;
        }
    }

    fn join(&mut self, id: u32, pmk: &[u8; 32]) -> Message {
        if *pmk == [0; 32] {
            return join_error(INVALID, JOIN_NO_KEY);
        }
        if self.connected != 0 {
            self.leave();
        }
        if !self.available || unsafe { fg_driver_join(id, pmk.as_ptr()) } == 0 {
            return join_error(OFFLINE, JOIN_NOT_FOUND);
        }
        unsafe { fg_radio_stage(4) };
        let link = wait_driver(16000, || unsafe { fg_driver_link() });
        if link != 1 {
            self.leave();
            return join_error(
                OFFLINE,
                if link == -1 {
                    JOIN_NO_ANSWER
                } else {
                    JOIN_HANDSHAKE_TIMEOUT
                },
            );
        }
        unsafe { fg_radio_stage(5) };
        let mut mac = [0; 6];
        unsafe { fg_driver_mac(mac.as_mut_ptr()) };
        if unsafe { station_net_join(mac.as_ptr()) } == 0 {
            self.leave();
            return join_error(OFFLINE, JOIN_NO_ADDRESS);
        }
        self.connected = id;
        unsafe { fg_radio_stage(6) };
        Message::result(id)
    }

    fn dispatch(&mut self, m: &Message) -> Message {
        match (m.op, m.key) {
            (GET, LOCATION_FIX) => {
                let mut fix = Message::result(0);
                match unsafe { fg_location_query(m.value, fix.data.as_mut_ptr()) } {
                    1 => { fix.value = 1; fix },
                    0 => fix,
                    _ => Message::error(OFFLINE),
                }
            }
            (GET, RADIO) => Message::result((self.available && self.enabled) as u32),
            (GET, PROFILE) => Message::result(self.connected).with_arg(self.enabled as u32),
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
                if self.connected == 0 {
                    if unsafe { fg_driver_scan(1) } < 0
                        || wait_driver(12000, || unsafe { fg_driver_scan(0) }) != 1
                    {
                        return Message::error(OFFLINE);
                    }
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
    };
    loop {
        unsafe {
            fg_driver_poll();
            if state.connected != 0 {
                if fg_driver_link() == 1 {
                    station_net_poll();
                } else {
                    state.leave();
                }
            }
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
