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
    fn fg_location_query(owner: u32, out: *mut u8) -> i32;
    fn fg_driver_rx_ready() -> i32;
    fn fg_driver_scan_started() -> i32;
    fn fg_driver_scan(start: i32) -> i32;
    fn fg_driver_join(pmk: *const u8, open: u32) -> i32;
    fn fg_driver_link() -> i32;
    fn fg_driver_leave_step() -> i32;
    fn fg_driver_mac(mac: *mut u8);
    fn fg_radio_stage(stage: u32);
    fn fg_wifi_signal(channel: u32, rssi: i32);
    fn ipc_try_receive(slot: u32, message: *mut Message) -> u32;
    fn open_sockets_poll(base: *mut u8, online: u32);
    fn station_net_begin_join(mac: *const u8) -> i32;
    fn station_net_join_step() -> i32;
    fn station_net_close();
    fn fg_wifi_counts(rekeys: *mut u32, reason: *mut u32) -> u32;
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
unsafe extern "C" fn fogona_station_beacon(data: *const u8, count: usize, rssi: i32, active: *const [u8; 6]) {
    if (36..=768).contains(&count) {
        (*addr_of_mut!(RESULTS)).frame_with_signal(slice::from_raw_parts(data, count), rssi as i8, active.as_ref().copied());
    }
}

// Snapshot exactly the bounded scan table that supplies Settings' network list.
#[no_mangle]
unsafe extern "C" fn fg_station_scan_result_count() -> u8 {
    (*addr_of_mut!(RESULTS)).ap_count as u8
}

#[no_mangle]
unsafe extern "C" fn fg_station_clear() {
    let results = &mut *addr_of_mut!(RESULTS);
    PREVIOUS_COUNT = results.ap_count;
    for (slot, ap) in (*addr_of_mut!(PREVIOUS)).iter_mut().zip(&results.aps[..results.ap_count]) {
        *slot = scan::ScanIdentity::from_ap(ap);
    }
    results.clear();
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

fn elapsed(start: u32, now: u32, ms: u32) -> bool {
    now.wrapping_sub(start) >= ms * unsafe { ticks_per_ms }
}

struct Profile {
    id: u32,
    ap: AccessPoint,
    key: ActiveKey,
}

enum Purpose {
    Switch { previous: Option<Profile>, attempts: u8 },
    Rollback(Message),
    Recover(usize),
}

enum Phase { Drain, Link, Address }

enum Operation {
    Leave,
    Scan { started: bool, scanning: bool },
    Join { profile: Profile, purpose: Purpose, phase: Phase },
}

struct Job { op: Operation, since: u32 }

struct Radio {
    available: bool,
    enabled: bool,
    connected: u32,
    key: Option<ActiveKey>,
    recovery: Option<(Profile, usize, u32)>,
    draining: bool,
    job: Option<Job>,
    token: u32,
    waiting: bool,
    result: Option<Message>,
}

impl Radio {
    // Preserve the last measured signal for the active radio if a later scan
    // omits it. Publish exactly the same sample to Settings and USB.
    fn publish_signal(&self) -> (u8, i8) {
        let sample = if self.connected == 0 {
            (0, 0)
        } else {
            let ap = unsafe { &mut *addr_of_mut!(SELECTED) };
            let results = unsafe { &*addr_of_mut!(RESULTS) };
            if let Some(row) = results.aps[..results.ap_count].iter().find(|row| row.bssid == ap.bssid && row.rssi < 0) {
                ap.rssi = row.rssi;
            }
            (ap.channel, ap.rssi)
        };
        unsafe { fg_wifi_signal(u32::from(sample.0), i32::from(sample.1)); }
        sample
    }

    fn close_link(&mut self) {
        self.connected = 0;
        self.publish_signal();
        self.key = None;
        self.draining = true;
        unsafe {
            station_net_close();
            open_sockets_poll(SOCKETS, 0);
            fg_radio_stage(2);
        }
    }

    fn active_profile(&mut self) -> Option<Profile> {
        self.key.take().map(|key| Profile {
            id: self.connected, ap: unsafe { *addr_of_mut!(SELECTED) }, key,
        })
    }

    fn lost_link(&mut self, now: u32) {
        self.recovery = self.active_profile().map(|profile| (profile, 0, now));
        self.close_link();
    }

    fn schedule(&mut self, op: Operation, now: u32) {
        self.job = Some(Job { op, since: now });
    }

    fn start(&mut self, op: Operation) -> Message {
        self.token = self.token.wrapping_add(1).max(1);
        self.waiting = true;
        self.result = None;
        self.schedule(op, unsafe { ticks() });
        Message::new(RADIO_PENDING, 0, self.token)
    }

    fn finish(&mut self, reply: Message) {
        if self.waiting { self.result = Some(reply); }
    }

    fn preempt_recovery(&mut self) {
        if !matches!(&self.job, Some(Job { op: Operation::Join { purpose: Purpose::Recover(_), .. }, .. })) { return; }
        if let Some(Job { op: Operation::Join { profile, purpose: Purpose::Recover(n), .. }, .. }) = self.job.take() {
            self.recovery = Some((profile, n, unsafe { ticks() }));
            self.close_link();
        }
    }

    fn join(&mut self, id: u32, pmk: &[u8; 32]) -> Message {
        let (results, previous) = unsafe { (&*addr_of_mut!(RESULTS), &(&*addr_of_mut!(PREVIOUS))[..PREVIOUS_COUNT]) };
        let Some((ap, id)) = select(results, previous, id) else { return join_error(OFFLINE, JOIN_NOT_FOUND) };
        if ap.open != (*pmk == [0; 32]) { return join_error(INVALID, JOIN_NO_KEY); }
        self.preempt_recovery();
        let previous = self.active_profile().or_else(|| self.recovery.take().map(|r| r.0));
        self.close_link();
        self.start(Operation::Join {
            profile: Profile { id, ap, key: ActiveKey(*pmk) },
            purpose: Purpose::Switch { previous, attempts: 1 }, phase: Phase::Drain,
        })
    }

    fn retry_recovery(&mut self, mut profile: Profile, attempt: usize, now: u32) {
        let results = unsafe { &*addr_of_mut!(RESULTS) };
        if let Some(ap) = scan::relink_candidate(results, &profile.ap) { profile.ap = ap; }
        self.recovery = Some((profile, attempt, now));
    }

    fn failed_attempt(&mut self, mut profile: Profile, purpose: Purpose, code: u32, now: u32) {
        self.close_link();
        let error = join_error(OFFLINE, code);
        let results = unsafe { &*addr_of_mut!(RESULTS) };
        match purpose {
            Purpose::Switch { previous, attempts } => {
                if attempts < 3 && matches!(code, JOIN_NO_ANSWER | JOIN_HANDSHAKE_TIMEOUT | JOIN_NO_ADDRESS) {
                    if let Some(ap) = scan::next_candidate(results, &profile.ap, Some(&profile.ap)) {
                        profile.ap = ap;
                        self.schedule(Operation::Join { profile, purpose: Purpose::Switch { previous, attempts: attempts + 1 }, phase: Phase::Drain }, now);
                        return;
                    }
                }
                if let Some(profile) = previous {
                    self.schedule(Operation::Join { profile, purpose: Purpose::Rollback(error), phase: Phase::Drain }, now);
                } else { self.finish(error); }
            }
            Purpose::Rollback(original) => {
                // The saved AP may have moved or stopped answering during the switch.
                // Return the target's error now and give its old network the remaining
                // two ordinary recovery attempts. An explicit leave still cancels them.
                if code != JOIN_AUTH { self.retry_recovery(profile, 1, now); }
                self.finish(original);
            }
            Purpose::Recover(n) if n < 2 && code != JOIN_AUTH => {
                self.retry_recovery(profile, n + 1, now);
            }
            Purpose::Recover(_) => {}
        }
    }

    fn advance(&mut self, now: u32) {
        if self.draining {
            self.draining = unsafe { fg_driver_leave_step() } != 1;
        }
        if self.job.is_none() && !self.waiting && !self.draining {
            if let Some((_, n, since)) = &self.recovery {
                if elapsed(*since, now, [500, 2000, 4000][*n]) {
                    let (profile, n, _) = self.recovery.take().unwrap();
                    self.schedule(Operation::Join { profile, purpose: Purpose::Recover(n), phase: Phase::Drain }, now);
                }
            }
        }
        let Some(Job { op, mut since }) = self.job.take() else { return };
        let next = match op {
            Operation::Leave => {
                if !self.draining { return self.finish(Message::result(0)); }
                if elapsed(since, now, 2000) { return self.finish(Message::error(OFFLINE)); }
                Operation::Leave
            }
            Operation::Scan { mut started, mut scanning } => {
                if !self.draining {
                    let status = unsafe { fg_driver_scan((!started) as i32) };
                    started = true;
                    if status == 1 {
                        self.publish_signal();
                        return self.finish(Message::result(1));
                    }
                    if status < 0 { return self.finish(Message::error(OFFLINE)); }
                    if !scanning && unsafe { fg_driver_scan_started() } != 0 {
                        scanning = true;
                        since = now;
                    }
                }
                if !self.available || elapsed(since, now, if scanning { 12000 } else { 24000 }) {
                    return self.finish(Message::error(OFFLINE));
                }
                Operation::Scan { started, scanning }
            }
            Operation::Join { mut profile, purpose, phase } => {
                let phase = match phase {
                    Phase::Drain if self.draining => {
                        if elapsed(since, now, 2000) {
                            // Firmware still owns the previous buffers. Preserve the known-good
                            // profile and spend no association attempts until STOPPED arrives.
                            let error = match purpose {
                                Purpose::Switch { previous, .. } => {
                                    self.recovery = previous.map(|p| (p, 0, now));
                                    join_error(OFFLINE, JOIN_NO_ANSWER)
                                }
                                Purpose::Rollback(error) => {
                                    self.recovery = Some((profile, 0, now));
                                    error
                                }
                                Purpose::Recover(attempt) => {
                                    self.recovery = Some((profile, attempt, now));
                                    return;
                                }
                            };
                            return self.finish(error);
                        }
                        Phase::Drain
                    }
                    Phase::Drain => {
                        profile.ap.mfp = 0;
                        unsafe { *addr_of_mut!(SELECTED) = profile.ap; }
                        if unsafe { fg_driver_join(profile.key.0.as_ptr(), profile.ap.open as u32) } == 0 {
                            return self.failed_attempt(profile, purpose, JOIN_NO_ANSWER, now);
                        }
                        unsafe { fg_radio_stage(4); }
                        since = now;
                        Phase::Link
                    }
                    Phase::Link => {
                        let link = unsafe { fg_driver_link() };
                        if link == 1 {
                            let mut mac = [0; 6];
                            unsafe { fg_radio_stage(5); fg_driver_mac(mac.as_mut_ptr()); }
                            if unsafe { station_net_begin_join(mac.as_ptr()) } == 0 {
                                unsafe { fg_wifi_event(8, 0); }
                                return self.failed_attempt(profile, purpose, JOIN_NO_ADDRESS, now);
                            }
                            since = now;
                            Phase::Address
                        } else if link < 0 || elapsed(since, now, 16000) {
                            if link == -3 { unsafe { fg_wifi_event(6, 0); } }
                            let code = match link { -3 => JOIN_AUTH, -1 => JOIN_NO_ANSWER, _ => JOIN_HANDSHAKE_TIMEOUT };
                            return self.failed_attempt(profile, purpose, code, now);
                        } else { Phase::Link }
                    }
                    Phase::Address => {
                        let status = unsafe { station_net_join_step() };
                        // Polling DHCP can also process a link-loss event on the receive
                        // path. Only commit the target while the association is still up.
                        let link = unsafe { fg_driver_link() };
                        if link != 1 {
                            let code = match link {
                                -3 => { unsafe { fg_wifi_event(6, 0); } JOIN_AUTH }
                                -2 => JOIN_HANDSHAKE_TIMEOUT,
                                _ => JOIN_NO_ANSWER,
                            };
                            return self.failed_attempt(profile, purpose, code, now);
                        }
                        if status == 1 {
                            self.connected = profile.id;
                            self.key = Some(profile.key);
                            self.publish_signal();
                            unsafe { fg_wifi_event(7, 0); fg_radio_stage(6); }
                            let mut reply = Message::result(self.connected);
                            reply.data[0] = if profile.ap.open { 0 } else { 2 };
                            return self.finish(match purpose { Purpose::Rollback(original) => original, _ => reply });
                        }
                        if status < 0 || elapsed(since, now, 30000) {
                            unsafe { fg_wifi_event(8, 0); }
                            return self.failed_attempt(profile, purpose, JOIN_NO_ADDRESS, now);
                        }
                        Phase::Address
                    }
                };
                Operation::Join { profile, purpose, phase }
            }
        };
        self.schedule(next, since);
    }

    fn dispatch(&mut self, m: &Message) -> Message {
        if matches!(m.op, RADIO_PENDING | RADIO_CANCEL) {
            if !self.waiting || m.value != self.token { return Message::error(INVALID); }
            if let Some(reply) = self.result.take() {
                self.waiting = false;
                return reply;
            }
            if m.op == RADIO_CANCEL {
                if !matches!(&self.job, Some(Job { op: Operation::Join { .. }, .. })) {
                    return Message::error(INVALID);
                }
                if let Some(Job { op: Operation::Join { profile, purpose, .. }, .. }) = self.job.take() {
                    let now = unsafe { ticks() };
                    self.recovery = match purpose {
                        Purpose::Switch { previous, .. } => previous.map(|p| (p, 0, now)),
                        Purpose::Rollback(_) => Some((profile, 0, now)),
                        Purpose::Recover(attempt) => Some((profile, attempt, now)),
                    };
                }
                self.close_link();
                self.waiting = false;
                return Message::error(OFFLINE);
            }
            return Message::new(RADIO_PENDING, 0, self.token);
        }
        if m.op == EXECUTE && self.waiting { return Message::error(OFFLINE); }
        match (m.op, m.key) {
            (GET, LOCATION_FIX) => {
                let mut fix = Message::result(0);
                match unsafe { fg_location_query(m.value, fix.data.as_mut_ptr()) } {
                    1 => { fix.value = 1; fix },
                    0 => fix,
                    _ => Message::error(OFFLINE),
                }
            }
            (GET, RADIO) => {
                let mut r = Message::result((self.available && self.enabled) as u32);
                let label: &[u8] = match self.job.as_ref().map(|job| &job.op) {
                    _ if !self.available => b"MODEM UNAVAILABLE",
                    Some(Operation::Leave) => b"WIFI DISCONNECTING",
                    _ if !self.enabled => b"WIFI OFF",
                    Some(Operation::Scan { .. }) => b"WIFI SCANNING",
                    Some(Operation::Join { purpose: Purpose::Recover(_) | Purpose::Rollback(_), .. }) => b"WIFI RECONNECTING",
                    Some(Operation::Join { phase: Phase::Address, .. }) => b"WIFI ACQUIRING ADDRESS",
                    Some(Operation::Join { .. }) => b"WIFI CONNECTING",
                    None if self.draining => b"WIFI WAITING FOR FIRMWARE",
                    None if self.recovery.is_some() => b"WIFI RECONNECTING",
                    None if self.connected != 0 => b"WIFI CONNECTED",
                    None => b"WIFI IDLE",
                };
                r.put_text(label);
                r
            }
            (GET, PROFILE) => {
                let mut r = Message::result(self.connected).with_arg(self.enabled as u32 | PROFILE_SWITCH);
                let (channel, rssi) = self.publish_signal();
                r.data[0] = channel;
                r.data[1] = rssi as u8;
                r.data[2] = (self.recovery.is_some() || matches!(self.job.as_ref().map(|j| &j.op),
                    Some(Operation::Join { purpose: Purpose::Recover(_) | Purpose::Rollback(_), .. }))) as u8;
                r.data[3] = self.available as u8;
                let (mut rekeys, mut reason) = (0, 0);
                r.data[12] = unsafe { fg_wifi_counts(&mut rekeys, &mut reason) } as u8;
                r.data[4..8].copy_from_slice(&rekeys.to_le_bytes());
                r.data[8..12].copy_from_slice(&reason.to_le_bytes());
                r
            }
            (GET, NETWORK) => {
                Message::result((self.connected != 0) as u32).with_arg(self.enabled as u32)
            }
            (EXECUTE, RADIO | PROFILE) if m.value == 0 => {
                self.preempt_recovery();
                self.recovery = None;
                self.close_link();
                if m.key == RADIO { self.enabled = false; }
                self.start(Operation::Leave)
            }
            (EXECUTE, RADIO) if m.value == 1 && self.available => {
                self.preempt_recovery();
                self.enabled = true;
                self.start(Operation::Scan { started: false, scanning: false })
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
        recovery: None, draining: false, job: None, token: 0, waiting: false, result: None,
    };
    loop {
        unsafe {
            fg_driver_poll();
            state.available = available && fg_driver_available() != 0;
            if state.connected != 0 {
                if fg_driver_link() == 1 {
                    station_net_poll();
                    if station_net_has_address() == 0 {
                        state.lost_link(ticks());
                    }
                } else {
                    state.lost_link(ticks());
                }
            }
            state.advance(ticks());
            open_sockets_poll(SOCKETS, (state.connected != 0) as u32);
        }
        let mut request = Message::default();
        if unsafe { ipc_try_receive(SERVER, &mut request) } == 0 {
            // A completion can contain control work before the next Ethernet
            // indication. Check the next ready descriptors before the idle nap.
            if state.connected != 0 && unsafe { station_net_frames() != 0 || fg_driver_rx_ready() != 0 } {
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
