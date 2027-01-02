// Stable wire ABI: four control words followed by up to forty bytes of data.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Message {
    pub op: u32,
    pub key: u32,
    pub value: u32,
    pub arg: u32,
    pub data: [u8; 32],
    pub tail: [u8; 8],
}
// The wire is the same on AArch32 and AArch64: transport.c moves a Message as
// 14 32-bit words (WORDS), one per message register, and the shared pages
// (lanes.rs, process.rs) hold it as is. No field may take the word size.
const _: () = assert!(core::mem::size_of::<Message>() == 14 * 4 && core::mem::align_of::<Message>() == 4);
impl Message {
    pub fn new(op: u32, key: u32, value: u32) -> Self {
        Self {
            op,
            key,
            value,
            ..Self::default()
        }
    }
    pub fn with_arg(mut self, arg: u32) -> Self {
        self.arg = arg;
        self
    }
    pub fn result(value: u32) -> Self {
        Self::new(OK, 0, value)
    }
    pub fn error(code: u32) -> Self {
        Self::new(code, 0, 0)
    }
    pub fn call(mut self, slot: u32) -> Self {
        unsafe { ipc_call(slot, &mut self) };
        self
    }
    pub fn receive(slot: u32) -> (u32, Self) {
        let mut m = Self::default();
        let badge = unsafe { ipc_receive(slot, &mut m) };
        (badge, m)
    }
    pub fn reply(mut self) {
        unsafe { ipc_reply(&mut self) }
    }
    pub fn put_text(&mut self, bytes: &[u8]) {
        let mut i = 0;
        while i < bytes.len() && i < 40 {
            if i < 32 {
                self.data[i] = bytes[i];
            } else {
                self.tail[i - 32] = bytes[i];
            }
            i += 1;
        }
    }
    pub fn text(&self) -> [u8; 40] {
        let mut bytes = [0; 40];
        bytes[..32].copy_from_slice(&self.data);
        bytes[32..].copy_from_slice(&self.tail);
        bytes
    }
}
extern "C" {
    fn ipc_call(slot: u32, m: &mut Message);
    fn ipc_receive(slot: u32, m: &mut Message) -> u32;
    fn ipc_reply(m: &mut Message);
    pub fn ticks() -> u32;
    pub static ticks_per_ms: u32;
    pub fn delay_ms(ms: u32);
    pub fn delay_us(us: u32);
    /// Radio only: run above every other thread (1) or as before (0); see transport.c.
    pub fn hold_cpu(on: u32);
}
/// A note in the watch words (platform/sel4/include/watch.h): slot `slot`
/// (31: Radio's steps), `kind` (WATCH_STEP is 8), an argument and a detail
/// word. Kept across a SoC reset on the AArch64 handset, read after it with
/// `power watch`; nothing elsewhere, and on a host.
pub const WATCH_STEP: u32 = 8;
pub const WATCH_RADIO: u32 = 31;
#[cfg(target_os = "none")]
pub fn watch(slot: u32, kind: u32, arg: u32, detail: u32) {
    extern "C" {
        fn watch_slot(slot: u32, kind: u32, arg: u32, detail: u32);
    }
    unsafe { watch_slot(slot, kind, arg, detail) }
}
#[cfg(not(target_os = "none"))]
pub fn watch(_slot: u32, _kind: u32, _arg: u32, _detail: u32) {}
/// Whether the supervisor mapped the watch page into this process (at
/// 0x3ff000; transport.c `watch_on`).
#[cfg(target_os = "none")]
pub fn watch_mapped() -> bool {
    extern "C" {
        static watch_on: u32;
    }
    unsafe { core::ptr::addr_of!(watch_on).read_volatile() == 0x4843_5457 }
}
#[cfg(not(target_os = "none"))]
pub fn watch_mapped() -> bool {
    false
}
pub const SERVER: u32 = 1;
pub const LAUNCHER: u32 = 1;
pub const WATCH: u32 = 2;
pub const SUBSCRIBE: u32 = 1;
pub const GET: u32 = 2;
pub const EXECUTE: u32 = 3;
pub const POLL: u32 = 4;
pub const FORGET: u32 = 5;
pub const OK: u32 = 0;
pub const DENIED: u32 = 1;
pub const INVALID: u32 = 2;
pub const OFFLINE: u32 = 3;
pub const EMPTY: u32 = 4;
pub const BUSY: u32 = 5;
pub const CONTACT: u32 = 1;
pub const STATUS: u32 = 2;
pub const FOCUS: u32 = 3;
pub const OPEN: u32 = 4;
pub const SAVE: u32 = 5;
pub const PRESENT: u32 = 6;
pub const RADIO: u32 = 7;
pub const POWER: u32 = 8;
// GET reply flags. Diagnostic radio status has no on/off control.
// Internal service-to-worker handshake. Apps cannot dispatch this selector.
pub const RADIO_RAILS: u32 = 0x4051;
// Moto Radio -> supervisor. GET inspects, EXECUTE prepares the two fixed windows.
pub const RADIO_MEMORY: u32 = 0x4058;
pub const RADIO_PREPARE_POWER: u32 = 0x4052;
pub const RADIO_RELEASE_POWER:u32=0x405f;
pub const RADIO_RETAIN_POWER:u32=0x4053;
// Radio lane worker protocol. Long Fogona operations yield a token; the
// worker keeps the original caller's ticket pending until the result is ready.
pub const RADIO_PENDING: u32 = 0x40e0;
/// Private continuation cancellation and worker-only provenance on a join request.
pub const RADIO_CANCEL: u32 = 0x40e1;
pub const RADIO_AUTO_JOIN: u32 = 0x40e2;
/// Disable Bluetooth (0) or allow it (1). A demand-powered controller can
/// still sleep while allowed.
pub const BLUETOOTH_POWER: u32 = 0x40e3;
pub const RADIO_DIAGNOSTIC: u32 = 1 << 31;
pub const POWER_MILLIVOLTS: u32 = 1 << 31;

impl Message {
    /// GET POWER, selector 0. A gauge providing percentage and millivolts
    /// may also report signed mA (positive into the cell). Older replies
    /// have a zero tail, so the presence byte is separate from the reading.
    pub fn with_battery_current(mut self, ma: Option<i32>) -> Self {
        self.tail[..4].copy_from_slice(&ma.unwrap_or_default().to_le_bytes());
        self.tail[4] = ma.is_some() as u8;
        self
    }
    pub fn battery_current(&self) -> Option<i32> {
        if self.op != OK || self.value > 100 || !(2500..=5000).contains(&self.arg) || self.tail[4] != 1 {
            return None;
        }
        let ma = i32::from_le_bytes([self.tail[0], self.tail[1], self.tail[2], self.tail[3]]);
        // CW2217B, 5 mOhm sense resistor, 0.32 mA per signed 16-bit count.
        (-10_485..=10_485).contains(&ma).then_some(ma)
    }
}

// Power sub-requests in `value` under the POWER key (services/power/process.rs).
// GET POWER_INFO: thermal level, flags and governor state. GET POWER_LOCKS|index:
// a held wake lock, or with arg 1 an owner's accounting. EXECUTE
// POWER_LOCK|action<<4|kind with the app's pid in arg (0 release, 1 take, 2 app gone,
// 3 the lock carries a live app session, 4 it no longer does).
pub const POWER_INFO: u32 = 0x100;
pub const AUDIO_SPEAKERS: u32 = 0x407e;
pub const POWER_LOCKS: u32 = 0x200;
pub const POWER_LOCK: u32 = 0x300;
// GET POWER_HW|page: twelve words of the board's power hardware (value, arg,
// data, tail), for `power hw` in /dev/violet/sys; EMPTY past the last page.
pub const POWER_HW: u32 = 0x400;
// EXECUTE POWER_DVFS|mode: the frequency governor by the load (0), off (1,
// back to the board's boot point) or pinned at point n (0x10|n).
pub const POWER_DVFS: u32 = 0x500;
// Suspend to RAM (the handset, targets/moto-g-pure/suspend.rs). GET
// POWER_SUSPEND|page: the secure monitor's answers, the SPM's wake registers,
// the record of sleeps. EXECUTE POWER_SUSPEND|count with the seconds in arg:
// a run of sleeps (0 stops one). EXECUTE POWER_SUSPEND_FIRMWARE|index: the
// SPM firmware image the monitor runs.
pub const POWER_SUSPEND: u32 = 0x600;
pub const POWER_SUSPEND_FIRMWARE: u32 = 0x700;
// EXECUTE POWER_SUSPEND_AUTO|mode: automatic sleeps off (0), on (1: with the
// screen off, no wake lock and no cable), or forced on the cable too (2, a test).
pub const POWER_SUSPEND_AUTO: u32 = 0x800;
// GET POWER_ACCEL: live accelerometer reading in phone frame (value: state,
// arg: chip kind << 8 | chip id, data words 0..4: seq, x_um_s2, y_um_s2, z_um_s2).
pub const POWER_ACCEL: u32 = 0x900;
// EXECUTE POWER_HAPTIC|n: play n steps (at most 8) on the vibration motor,
// little-endian u16 ms in data (on, off, on ...), replacing any pattern still
// playing; n = 0 only asks for the motor's state. The reply is a reading of
// the power key, as GET POWER_KEY's (the Open Runtime's haptic request stands
// in for its key question on Power's lane, runtime/open/haptic.rs), with the
// motor's report in data and tail (services/power/motor.rs `Survey::report`:
// b"VIB2", state 1 ready / 2 no motor / 3 write failed, then the bytes read).
// GET POWER_HAPTIC: the same report, the value 0.
// GET POWER_HAPTIC|1: the SPMI arbiter's table as the motor's gate searched it
// (motor.rs `Arbiter::report`): its version in value, its features word in
// arg, and in data and tail every APID whose entry names a PM6125 GPIO
// (APID, PPID's low byte), with how many there were and were searched.
pub const POWER_HAPTIC: u32 = 0xa00;
pub const POWER_INFO_SENSOR: u32 = 1;
pub const POWER_INFO_SENSOR_FAILED: u32 = 2;
pub const POWER_INFO_DVFS: u32 = 4;
pub const POWER_INFO_SLEEP_DEFERRED: u32 = 8;
pub const POWER_INFO_SCREEN_OFF: u32 = 16;
// Suspended to idle now; and what Power asks of the screen's driver (the
// launcher): wake after the power key or a touch, sleep after the power key.
pub const POWER_INFO_SUSPENDED: u32 = 32;
pub const POWER_INFO_WANT_WAKE: u32 = 64;
pub const POWER_INFO_WANT_SLEEP: u32 = 128;
/// What the launcher (apps/launcher/process.rs) sends Runtime for Power's
/// POWER_INFO answer (`op`, `arg`): Some(0) wake, Some(1) sleep, None nothing.
/// With the Open Runtime installed (`open_runtime`) the power key is its own
/// (runtime/open/power.rs, lock.rs: a press in an app's live session mutes, a
/// hold asks Violet aside, two put the screen out), so Power's "the key was
/// pressed with the screen on, sleep" is not carried out: it turned the screen
/// off under every press in the emulator, where the key raises the wake line.
/// Its wake (a press or touch that ended a suspend) still is.
pub const fn power_wants(op: u32, arg: u32, open_runtime: bool) -> Option<u32> {
    if op != OK {
        None
    } else if arg & POWER_INFO_WANT_WAKE != 0 {
        Some(0)
    } else if arg & POWER_INFO_WANT_SLEEP != 0 && !open_runtime {
        Some(1)
    } else {
        None
    }
}
// POWER_INFO's tail: the battery charger (services/power/charger.rs
// `Report::words`). Word 0: state 3:0 (POWER_CHARGE_*), source 7:4 (0 none,
// 1 a USB host, 2 an adapter, 3 not known yet), chip 11:8, input limit in
// 100 mA 19:12, charge current in 20 mA 27:20. Word 1: charge voltage in
// mV 15:0, status 23:16, fault 31:24.
pub const POWER_CHARGE_NONE: u32 = 0;
pub const POWER_CHARGE_UNPLUGGED: u32 = 1;
pub const POWER_CHARGE_CHARGING: u32 = 2;
pub const POWER_CHARGE_FULL: u32 = 3;
pub const POWER_CHARGE_HOT: u32 = 4;
pub const POWER_CHARGE_COLD: u32 = 5;
pub const POWER_CHARGE_NO_TEMPERATURE: u32 = 6;
pub const POWER_CHARGE_FAULT: u32 = 7;
pub const POWER_CHARGE_IDLE: u32 = 8;
// A timekeeper deadline arriving as a receive's badge (runtime/transport.c,
// platform/sel4/include/timekeeper.h TK_BADGE): no message, nothing to reply to.
pub const TIMER_BADGE: u32 = 1 << 27;
// Why a POWER_LOCK was DENIED, in the reply's arg: the lock table is full, or
// an app asked with the screen off (a new lock, or past its allowance).
pub const POWER_LOCK_FULL: u32 = 1;
pub const POWER_LOCK_SCREEN_OFF: u32 = 2;
/// The power key, for the Open Runtime (runtime/open/power.rs). GET: value bit 0
/// is set while the key is held; arg counts presses where the board latches them
/// (QEMU), so a press shorter than a poll is still seen.
pub const POWER_KEY: u32 = 34;
pub const CATALOG: u32 = 9;
pub const QUIT: u32 = 10;
pub fn serve(mut dispatch: impl FnMut(Message) -> Message) -> ! {
    loop {
        let (_, m) = Message::receive(SERVER);
        dispatch(m).reply();
    }
}

pub const INVENTORY: u32 = 11;
pub const SURFACE: u32 = 12;

pub const APP_LAST: u32 = 14;
pub fn is_app(id: u32) -> bool {
    matches!(id, LAUNCHER | WATCH | WIFI..=APP_LAST)
}
pub const INBOX: u32 = 16;
pub const INSTALL: u32 = 17;
pub const REMOVE: u32 = 18;
pub const WHOAMI: u32 = 15;
pub const WIFI: u32 = 10;
pub const NETWORK: u32 = 13;
pub const RADIO_TEST: u32 = 14;
/// Open Runtime to Radio, keyed by a foreground session. Zero ends acquisition.
pub const LOCATION_FIX: u32 = 0x40a8;

pub const FILE_LIST: u32 = 21;
pub const FILE_READ: u32 = 22;
pub const FILE_WRITE: u32 = 23;
pub const FILE_TRUNCATE: u32 = 24;
pub const FILE_DELETE: u32 = 25;
/// In `arg` of FILE_WRITE and FILE_TRUNCATE: replace the file whole. Writes
/// append from offset 0 without showing; the truncate, at the full length,
/// publishes them all in one commit (services/storage/files.rs).
pub const FILE_STAGED: u32 = 0x100;
pub const STORAGE_FILE: u32 = 0x200;
/// APPSTORE: the installed apps' disk extent and /data's requests, for the
/// file bridge (or, with none, the Open Runtime) only (runtime/open/appstore.rs). GET reads `arg` sectors (at most 128) from sector
/// `value` into the shared window; EXECUTE writes them from it; EXECUTE with
/// `arg` 0 flushes. GET with `arg` 0 answers the extent's size in sectors.
pub const APPSTORE: u32 = 33;
pub const STORAGE_APPS: u32 = 0x210;
/// Display alone asks Storage, for the prompts in which the person approves a
/// system of their own, keeps one they tried or goes back to the previous one
/// (services/storage/slotwrite.rs `Approvals`). +0: 40 bytes (data, tail) from `value` of what
/// an approval covers of the owner's manifest that waits for one; +1: approve
/// the manifest whose SHA-256 is in data, for good (`value` 0) or only as a try
/// (1; INVALID on a board that cannot); +2: whether going back is possible
/// (value 1) or not (0); +3: approve going back; +4: whether a try runs that has
/// run well and can be kept (value 1) or not (0); +5: keep it.
pub const STORAGE_OWNER_OS: u32 = 0x220;
pub fn region(who: u32) -> u32 {
    match who {
        WATCH => 0,
        LAUNCHER => 1,
        WIFI..=APP_LAST => who - 8,
        OPEN_APPS => 7,
        _ => u32::MAX,
    }
}

/// GET SCAN i: the i-th network of the last scan. value is its profile ID (0 past
/// the end), the text its SSID, and arg its channel in the low byte plus the
/// SCAN_* security flags.
pub const SCAN: u32 = 26;
/// WPA2-Personal (PSK with CCMP): join it with its pairwise master key.
pub const SCAN_WPA2: u32 = 1 << 16;
/// No security: join it without a key.
pub const SCAN_OPEN: u32 = 1 << 17;
/// WPA3-Personal: the access point offers SAE (with management frame
/// protection), alone or beside PSK (SCAN_WPA2 too: transition mode). Join it
/// with its password in a WIFI_SECRET credential.
pub const SCAN_SAE: u32 = 1 << 18;
/// WPA2/WPA3-Enterprise: 802.1X (key management 00-0F-AC:1 or :5) with CCMP.
/// Join it with an EAP credential (WIFI_SECRET).
pub const SCAN_EAP: u32 = 1 << 19;

/// GET: value is the joined profile ID (0 for none). EXECUTE ID joins that
/// network; for a WPA2 network data[..32] may carry its pairwise master key
/// (PBKDF2-SHA1 of the passphrase and SSID), which Radio keeps for this boot.
/// Without one, Radio uses the profile provisioned over USB. tail[..8] is the
/// wall clock (Unix seconds, little-endian; 0 unknown), which an 802.1X join
/// checks certificate dates against. A WPA3 or Enterprise join also takes the
/// credential uploaded before it (WIFI_SECRET) when its SSID is the network's.
/// EXECUTE 0 leaves. A failed join answers OFFLINE or INVALID with one of the
/// JOIN_* reasons in value. A successful one answers the profile ID, with
/// data[0] the key management used (0 open, 2 or 6 PSK, 8 SAE, 1 or 5 802.1X)
/// and data[1] the Transition Disable bits the access point sent (bit 0: use
/// WPA3-Personal only from now on).
pub const PROFILE: u32 = 27;
/// GET PROFILE arg flag: Radio can validate a switch target and attempt rollback.
/// Its data bytes 0..4 hold channel, signed RSSI (zero if unknown), reconnecting,
/// and available. Bytes 4..8 and 8..12 hold locally submitted group-key replies
/// and the last disconnect reason as little-endian u32s. Byte 12 is 1 once
/// Radio has witnessed a firmware-confirmed group install after authorization.
pub const PROFILE_SWITCH: u32 = 1 << 8;
/// GET PROFILE arg flag: the answer also carries the joined link's addresses,
/// for Settings' page of the network (`Message::with_link`, `Message::link`).
/// data[13] is the IPv4 prefix length, data[14..18] the phone's address,
/// data[18..22] the router, data[22..26] the DNS server (each as on the wire),
/// data[26..32] the Wi-Fi address the phone joined with, and tail[..6] the
/// access point's. tail[6] and tail[7] are the link's mode (`Link::mode`):
/// the Wi-Fi generation (LINK_LEGACY for 802.11a/b/g, 4 for 802.11n, 5 for
/// 802.11ac, 6 for 802.11ax), then the spatial streams in the low four bits
/// and the channel width in the high four (1: 20 MHz, 2: 40, 3: 80, 4: 160).
/// A field of zeros is not known. The addresses name the phone and the place
/// it is in: the Open Runtime gives them to Settings alone
/// (runtime/open/wifi.rs).
pub const PROFILE_LINK: u32 = 1 << 9;
/// A demand-powered controller reports exactly one policy bit even when
/// Wi-Fi is off. HCI reports whether the controller is currently awake.
pub const PROFILE_BT_AUTO: u32 = 1 << 10;
pub const PROFILE_BT_OFF: u32 = 1 << 11;
/// `Link::mode[0]` for a link without 802.11n: 802.11a in the 5 GHz band, 802.11b/g in 2.4 GHz.
pub const LINK_LEGACY: u8 = 1;
/// PROFILE_LINK's fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Link {
    pub prefix: u8,
    pub address: [u8; 4],
    pub router: [u8; 4],
    pub dns: [u8; 4],
    pub station: [u8; 6],
    pub ap: [u8; 6],
    pub mode: [u8; 2],
}
impl Link {
    /// The link's mode as tail[6] and tail[7] of the answer carry it.
    pub fn mode_of(generation: u8, streams: u8, mhz: u32) -> [u8; 2] {
        let width = match mhz { 20 => 1, 40 => 2, 80 => 3, 160 => 4, _ => 0 };
        [generation, (streams & 15) | width << 4]
    }
    /// The spatial streams and the channel width in MHz (0 each when not known).
    pub fn streams_and_mhz(&self) -> (u8, u32) {
        (self.mode[1] & 15, [0, 20, 40, 80, 160].get((self.mode[1] >> 4) as usize).copied().unwrap_or(0))
    }
}
impl Message {
    /// A GET PROFILE answer with the link's addresses: `net` is the prefix
    /// length, the address, the router, the DNS server and the station's
    /// address in that order (ip/client.c station_net_link), `ap` the access
    /// point's address, `mode` the link's (`Link::mode_of`; zeros when not known).
    pub fn with_link(mut self, net: &[u8; 19], ap: &[u8; 6], mode: [u8; 2]) -> Self {
        self.arg |= PROFILE_LINK;
        self.data[13..32].copy_from_slice(net);
        self.tail[..6].copy_from_slice(ap);
        self.tail[6..8].copy_from_slice(&mode);
        self
    }
    /// The link's addresses, when a GET PROFILE answer carries them.
    pub fn link(&self) -> Option<Link> {
        let d = &self.data;
        (self.arg & PROFILE_LINK != 0).then(|| Link {
            prefix: d[13],
            address: [d[14], d[15], d[16], d[17]],
            router: [d[18], d[19], d[20], d[21]],
            dns: [d[22], d[23], d[24], d[25]],
            station: [d[26], d[27], d[28], d[29], d[30], d[31]],
            ap: [self.tail[0], self.tail[1], self.tail[2], self.tail[3], self.tail[4], self.tail[5]],
            mode: [self.tail[6], self.tail[7]],
        })
    }
}
/// The network is no longer in range (or was not in the last scan).
pub const JOIN_NOT_FOUND: u32 = 49;
/// No access point with that name answered association.
pub const JOIN_NO_ANSWER: u32 = 47;
/// The access point did not accept our answer in the WPA2 handshake (it
/// repeated its first message, or the supplicant rejected a frame): usually a
/// wrong key, but a lost frame looks the same, so a saved key is kept.
pub const JOIN_AUTH: u32 = 52;
/// The WPA2 handshake did not finish, but nothing shows the key is wrong (no
/// answer, or a lost frame). A saved key stays saved.
pub const JOIN_HANDSHAKE_TIMEOUT: u32 = 57;
/// Joined, but no address came from DHCP.
pub const JOIN_NO_ADDRESS: u32 = 53;
/// No key: neither one in the request nor a provisioned profile.
pub const JOIN_NO_KEY: u32 = 50;
/// 802.1X: the TLS session with the network's server failed. Its certificate
/// did not chain to the chosen authority, did not carry the server name, was
/// out of date for the phone's clock, or the server spoke no TLS 1.2 suite
/// Radio has.
pub const JOIN_SERVER_REFUSED: u32 = 61;
/// 802.1X: the server refused the sign-in (EAP-Failure): the identity,
/// password or client certificate.
pub const JOIN_SIGN_IN_REFUSED: u32 = 62;
/// The network is known to take WPA3 (joined with SAE before, or it sent
/// Transition Disable), but this access point offered only WPA2: refused, as
/// a same-named access point offering only WPA2 could be collecting
/// handshakes to guess the password from.
pub const JOIN_DOWNGRADE: u32 = 63;

/// EXECUTE: one piece of a network's credential (targets/moto-g-pure/credential.rs),
/// for the next join of that network: value the offset, arg the whole
/// length (at most credential::MAX), data and then tail the next 40 bytes.
/// Offset 0 starts a new credential and drops the last one; pieces must come
/// in order. EXECUTE with arg 0 drops the credential. Only the Open Runtime
/// sends it (for Settings).
pub const WIFI_SECRET: u32 = 35;

/// Cellular data modem and WDS session (Open Runtime only -> Fogona Radio).
pub const CELLULAR: u32 = 36;
pub const CELL_CMD_SET_ENABLED: u32 = 1;
pub const CELL_CMD_SET_APN: u32 = 2;
pub const CELL_CMD_SET_PIN: u32 = 3;
/// arg: absolute byte ceiling (MAX disables), data: day and reboot floor.
pub const CELL_CMD_METER: u32 = 4;
pub const CELL_FLAG_AVAILABLE: u32 = 1 << 7;
pub const CELL_FLAG_ENABLED: u32 = 1 << 8;
pub const CELL_FLAG_NAS_REG: u32 = 1 << 9;
pub const CELL_FLAG_PS: u32 = 1 << 10;
pub const CELL_FLAG_WDS_V4: u32 = 1 << 11;
pub const CELL_FLAG_WDS_V6: u32 = 1 << 12;
pub const CELL_FLAG_CLAT: u32 = 1 << 13;
pub const CELL_FLAG_DEFAULT: u32 = 1 << 14;
pub const CELL_FLAG_PROBE_ONLY: u32 = 1 << 15;
/// (page 0, beside the state 18..22, radio technology 22..26, roaming 26 and the card in its
/// slot 27) The modem has answered UIM's card status at least once: an absent SIM (state 0)
/// means there is none, not that the card has not been read yet.
pub const CELL_FLAG_SIM_KNOWN: u32 = 1 << 28;

// 29 was Phone Internet (RELAY), removed: do not reuse it for another key.

pub const STORAGE_DIAGNOSTIC: u32 = 0x300;

// Audio. VOLUME and PLAYBACK can be subscribed to, read with GET and changed
// with EXECUTE. Runtime forwards them to the Audio process, which also owns the
// hardware volume buttons and the headphone jack.
pub const VOLUME: u32 = 30;
pub const PLAYBACK: u32 = 31;
/// Audio is component 22, beside USB Diagnostics, so app and service IDs keep their values.
pub const AUDIO_COMPONENT: u32 = 22;
/// Runtime's capability slot for the Audio endpoint.
pub const AUDIO_SLOT: u32 = 2;
pub const VOLUME_MAX: u32 = 15;
/// EXECUTE VOLUME values beside an absolute level 0..=VOLUME_MAX.
pub const VOLUME_UP: u32 = 0x100;
pub const VOLUME_DOWN: u32 = 0x101;
/// Change the local routes without changing volume. arg carries the two IDs
/// in AudioRoute::bytes order. GET VOLUME returns the choices in tail[3..5].
pub const VOLUME_ROUTE: u32 = 0x102;

/// Stable IDs for the two independent choices: 0 automatic, 1 built-in,
/// 2 wired. The trailing two wire bytes are reserved. Never save a fallback
/// over a choice: the user may plug the same accessory back in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioRoute {
    pub input: u8,
    pub output: u8,
}
impl AudioRoute {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let &[input @ 0..=2, output @ 0..=2] = bytes else { return None };
        Some(Self { input, output })
    }
    pub fn bytes(self) -> [u8; 2] {
        [self.input, self.output]
    }
    pub fn wire(self) -> u32 {
        u16::from_le_bytes(self.bytes()) as u32
    }
    pub fn from_wire(arg: u32) -> Option<Self> {
        Self::decode(&u16::try_from(arg).ok()?.to_le_bytes())
    }
    pub fn headset_mic(self, available: bool) -> bool {
        self.input == 2 && available
    }
    pub fn headphones(self, plugged: bool) -> bool {
        self.output != 1 && plugged
    }
}
/// VOLUME replies: value is the level, arg carries these flags. tail[0] counts the presses of the hardware volume keys (at either end of the scale too), tail[1..3] says for how long the one that is
/// down has been (milliseconds, little endian): services/audio/keys.rs.
pub const AUDIO_HEADPHONES: u32 = 1 << 0; // Local output goes to wired headphones.
pub const AUDIO_SPEAKER_OUT: u32 = 1 << 1; // The speaker path is available.
pub const AUDIO_HEADPHONE_OUT: u32 = 1 << 2; // The headphone path is available.
pub const AUDIO_BUTTONS: u32 = 1 << 3; // Hardware volume buttons are being read.
pub const AUDIO_JACK: u32 = 1 << 4; // Jack detection is being read.
pub const AUDIO_MIC: u32 = 1 << 5; // The microphone can record.
pub const AUDIO_BLUETOOTH: u32 = 1 << 6; // The active output is A2DP.
/// Private PCM header words, after the Bluetooth relay (5..=12), before microphone control (16).
pub const PCM_DROP_TO: usize = 13;
pub const PCM_DROP_GENERATION: usize = 14;
pub const AUDIO_KEY_UP: u32 = 1 << 7; // The key for louder is down.
pub const AUDIO_KEY_DOWN: u32 = 1 << 8; // The key for quieter is down.
pub const AUDIO_PLUGGED: u32 = 1 << 9; // A plug is in the jack, even with speaker selected.
pub const AUDIO_HEADSET_MIC: u32 = 1 << 10; // A wired microphone is available.
pub const AUDIO_MIC_WIRED: u32 = 1 << 11; // The effective microphone is the wired one.
/// PLAYBACK: EXECUTE value is a sound (SOUND_STOP stops). For SOUND_TONE, arg is
/// frequency in hertz in the low 16 bits and duration in milliseconds in the high 16.
/// Replies carry the sound now playing in value (0 when idle) and, in arg, the
/// serial of the most recent request in the low 16 bits and its outcome above.
pub const SOUND_STOP: u32 = 0;
pub const SOUND_CLICK: u32 = 1;
pub const SOUND_CHIME: u32 = 2;
pub const SOUND_ALERT: u32 = 3;
pub const SOUND_TONE: u32 = 4;
/// The last microphone recording (see MICROPHONE). EMPTY when there is none.
pub const SOUND_RECORDING: u32 = 5;
pub const SOUND_LAST: u32 = SOUND_RECORDING;
/// PLAYBACK's value while an open app's PCM stream (/dev/violet/audio) plays.
pub const SOUND_STREAM: u32 = 6;
pub const PLAYBACK_PLAYED: u32 = 1 << 16; // The last request finished playing.
pub const PLAYBACK_STOPPED: u32 = 2 << 16; // It was stopped or replaced.
pub const PLAYBACK_NO_OUTPUT: u32 = 3 << 16; // No output path could play it.
pub const PLAYBACK_OUTCOME: u32 = 3 << 16;
/// MICROPHONE: subscribe, GET or EXECUTE. EXECUTE value is MIC_OFF, MIC_LISTEN
/// (show the input level) or MIC_RECORD (replace the recording, up to
/// MIC_RECORD_MS, then stop). Replies carry the input level in value, 0 (-60 dB
/// or quieter) to 100 (full scale), and in arg the mode in the low byte,
/// MIC_HAS_RECORDING, and the recording's length in tens of milliseconds in the
/// high 16 bits. Only the app on screen may turn it on; it turns off when that
/// app leaves the screen or the phone sleeps.
pub const MICROPHONE: u32 = 32;
pub const MIC_OFF: u32 = 0;
pub const MIC_LISTEN: u32 = 1;
pub const MIC_RECORD: u32 = 2;
/// EXECUTE MICROPHONE MIC_LISTEN arg bit (OPEN_APPS only): keep hardware
/// capture running across EXECUTE POWER 1 (screen-off) for an authorized
/// background voice session. Cleared on MIC_OFF or focus change.
pub const MIC_KEEP_ASLEEP: u32 = 1 << 0;
pub const MIC_MODE: u32 = 0xff;
pub const MIC_HAS_RECORDING: u32 = 1 << 8;
pub const MIC_LEVEL_MAX: u32 = 100;
pub const MIC_RECORD_MS: u32 = 4000;
/// Internal: Audio -> Power, a PMIC register read or masked write on the handset.
pub const PMIC_ACCESS: u32 = 0x4070;

// Camera. Component 25 serves the image sensors to the Open Runtime through a
// shared page (services/camera/process.rs); no app or Runtime calls it.
pub const CAMERA_COMPONENT: u32 = 25;
/// Internal: Camera -> supervisor (lifecycle slot 7): camera power, clocks and pins.
pub const CAMERA_PLATFORM: u32 = 0x4043;
/// Internal: Camera -> Power (Moto G Play 2024): EXECUTE value 1 or 0 turns
/// the front sensor's 1.2 V DVDD on or off (stock `camera_ldo_8m_dvdd`,
/// enabled by PM6125 GPIO1, which Power drives once the SPMI arbiter's table
/// gives it APID 0x95 alone: services/power/motor.rs DVDD_PIN). Answered OK
/// with value 1 switched and read back, 2 refused (never written), 3 a write
/// or read-back failed; the pin's report in data and tail (motor.rs
/// `Survey::report`, b"VIB2"). Any other value, or another board: INVALID.
pub const CAMERA_DVDD: u32 = 0x4071;

// Open Runtime. It hosts Linux-ABI apps (see runtime/open) and is Runtime's
// client 9, an identity no catalog app uses. The launcher brings it to the
// front with EXECUTE OPEN OPEN_APPS; while in front its frames reach the
// screen through Display (below).
pub const OPEN_APPS: u32 = 9;
pub const OPEN_COMPONENT: u32 = 24;
/// The file bridge (component 29, services/files, AArch64): Runtime's client
/// under this badge (supervisor.c FILES_RUNTIME_BADGE; Runtime's own number,
/// which no client of Runtime is), for Storage's lane (APPSTORE) and nothing
/// else. While it runs (its inventory bit), the Open Runtime gets no APPSTORE.
pub const FILES_BRIDGE: u32 = 3;
pub const FILES_COMPONENT: u32 = 29;

// The Open Runtime and Display (system/compositor/server.rs). The Open
// Runtime draws into a surface of its own (it has no mapping of scanout) and
// calls Display directly, on an endpoint capability badged OPEN_COMPONENT;
// Display composes the surface below the band, draws the band, the lock
// screen, the passcode pad and the prompts itself, and reads the touch
// controller first. Every reply's `value` is Display's state word:
// SCREEN_MODE (0 app, 1 lock, 2 passcode pad, 3 prompt) and the ST_* bits.
pub const DISPLAY_COMPONENT: u32 = 5;
/// What the Open Runtime shows (value: the SYNC_* bits, plus optional 24-bit ground RGB in
/// bits 8..=31 when SYNC_HAS_GROUND is set; arg: notifications in the low 16 bits and Shield
/// warnings in the high 16; data: the title of the app in front). Display does a slice of a
/// running passcode check, the idle lock and any drawing. Reply arg: the EV_* events since the
/// last SYNC; data[0..4]: the pid whose prompt was answered (EV_ANSWER). The request's
/// tail[0..4] is the pid of the app in front (0: none), which a pairing prompt is shown over;
/// tail[4..7] is the voice glow state (VOICE_* flags, agent output level 0..=255, mic input
/// level 0..=255); tail[7] bits 0..2 are drop_top, studio, key_home. Bits 3..5 select
/// Edge (0), Bars, Wave, Gauge, Lamp, Glow. Bit 6 reduces motion, bit 7 indicates connecting.
/// data[31] bit 7 selects the three-row Edge ramp.
pub const SCREEN_SYNC: u32 = 0x5c01;
/// From this byte of its answer on: how the last movement of a question, the lock or the pad went (0 pictures: none ended since the last SYNC): pictures and how many
/// came over 20 ms after the one before, a byte each; then all of it in ms, and in tenths of a ms the average and the longest time between two, and how long Display
/// was at work for one, on average and at the most: two bytes each.
pub const SYNC_MOVED: usize = 20;
/// A frame is drawn: data[0] the surface it is in (0 or 1, the Open
/// Runtime's two; the Moto G Play 2024 has a third, 2), of which rows changed: value x0 | y0 << 16, arg x1 | y1
/// << 16. Reply arg: what the composition took, in microseconds. DENIED:
/// not in front; BUSY: system UI covers the screen (nothing of the surface
/// is shown). Every reply, refusals too, says where to draw next: data[0]
/// the surface, data[1] 1 if it may be written now (0: Display still shows
/// it until the panel's frame ends; ask SCREEN_BACK), data[2] 1 if the front
/// surface is the hardware layer. The request's data[3] says whose page it is:
/// 1 the agent's, 2 another's (0: not said, then the title of the last
/// SCREEN_SYNC is taken, which may be one frame behind). With three surfaces:
/// data[5] 1 if it may be drawn into although data[1] is 0 (it may only not be
/// handed over yet), data[6] 1 + another surface that is free too (0: none).
pub const SCREEN_SHOW: u32 = 0x5c02;
/// Touch reports for the Open Runtime (value TOUCH_SAMPLE: also ask the
/// controller now). Reply arg: how many (0..=6); data: 6 bytes each, x and y
/// (u16 little-endian), down (0 or 1), 0. Only touches routed to the Open
/// Runtime's surface are in it; system UI keeps its own.
pub const SCREEN_TOUCH: u32 = 0x5c03;
pub const TOUCH_SAMPLE: u32 = 1;
pub const TOUCH_REPORTS: usize = 6;
/// `SCREEN_TOUCH` reply `arg` bit 31: hardware `CNTVCT` timestamps are packed into
/// `key` (low 32b of last sample `t_us`), `tail[4..8]` + `arg[4..31]` (high 9b of
/// 41-bit `last_us` followed by up to five 10-bit `64 us`-quantized inter-report deltas).
pub const TOUCH_HAS_TIME: u32 = 1 << 31;
const TOUCH_TIME_BITS: u32 = 41;
const TOUCH_TIME_MASK: u64 = (1u64 << TOUCH_TIME_BITS) - 1;

/// Pack `n` hardware report timestamps (microseconds, monotonic) into `SCREEN_TOUCH` reply fields.
/// Leaves `out.key = 0`, `out.tail[4..8] = 0`, `out.arg = n as u32` when no hw timestamps exist.
pub fn pack_touch_times(n: usize, times_us: &[u64], key: &mut u32, arg: &mut u32, tail4_8: &mut [u8]) {
    let count = n.min(TOUCH_REPORTS).min(times_us.len());
    *key = 0;
    *arg = count as u32;
    tail4_8[..4].copy_from_slice(&[0; 4]);
    if count == 0 || times_us[count - 1] == 0 {
        return;
    }
    let last_us = times_us[count - 1];
    let mut recon = last_us;
    let mut deltas = 0u64;
    for k in (0..(count - 1)).rev() {
        let prev = if times_us[k] != 0 { times_us[k] } else { recon };
        let dt_us = recon.saturating_sub(prev);
        let dt_q = ((dt_us.saturating_add(32)) >> 6).min(0x3ff);
        recon = recon.saturating_sub(dt_q << 6);
        deltas |= dt_q << (k * 10);
    }
    let extra = ((last_us >> 32) & 0x1ff) | (deltas << 9);
    *key = last_us as u32;
    tail4_8[..4].copy_from_slice(&(extra as u32).to_le_bytes());
    *arg = (count as u32) | (((extra >> 32) as u32) << 4) | TOUCH_HAS_TIME;
}

/// Unpack hardware timestamps (microseconds, unwrapped against `now_us`) from `SCREEN_TOUCH`.
/// Returns `false` when the reply carries no hardware timestamps (`TOUCH_HAS_TIME == 0`).
pub fn unpack_touch_times(n: usize, key: u32, arg: u32, tail4_8: &[u8], now_us: u64, out_us: &mut [u64; TOUCH_REPORTS]) -> bool {
    if (arg & TOUCH_HAS_TIME) == 0 || n == 0 || n > TOUCH_REPORTS || tail4_8.len() < 4 {
        return false;
    }
    let lo_extra = u32::from_le_bytes([tail4_8[0], tail4_8[1], tail4_8[2], tail4_8[3]]);
    let hi_extra = (arg >> 4) & 0x07ff_ffff;
    let extra = u64::from(lo_extra) | (u64::from(hi_extra) << 32);
    let last_lo41 = u64::from(key) | ((extra & 0x1ff) << 32);
    let age41 = (now_us & TOUCH_TIME_MASK).wrapping_sub(last_lo41) & TOUCH_TIME_MASK;
    let last_us = if now_us < (1u64 << TOUCH_TIME_BITS) && age41 > (1u64 << (TOUCH_TIME_BITS - 1)) {
        last_lo41
    } else if age41 < (1u64 << (TOUCH_TIME_BITS - 1)) {
        now_us.saturating_sub(age41)
    } else {
        now_us
    };
    let deltas = extra >> 9;
    out_us[n - 1] = last_us;
    for k in (0..(n - 1)).rev() {
        let dt_q = (deltas >> (k * 10)) & 0x3ff;
        out_us[k] = out_us[k + 1].saturating_sub(dt_q << 6);
    }
    true
}

/// A SCREEN_TOUCH report's sixth byte: REPORT_CANCELLED on a lift Display owes for a contact
/// it cancelled under the app (not the finger's release: nothing is decided by it); 0x80 | slot,
/// the primary contact's multi-touch slot; 0 from older Displays.
pub const REPORT_CANCELLED: u8 = 0x40;
/// Settings asked to set (value 1) or turn off (0) the passcode: data[0..16]
/// a salt for it, data[16..32] the key block's wrapping salt (random bytes:
/// Display has no generator). Reply arg: the cost a new one gets (kdf.rs `Cost::code`: Argon2id).
pub const SCREEN_PASSCODE: u32 = 0x5c04;
/// A prompt for the app in front: value the capability (one bit, 0 to
/// withdraw), arg its pid, data[0..24] its title, tail[0] 1 if installed.
pub const SCREEN_PROMPT: u32 = 0x5c05;
/// What the next prompt for app `arg` says besides its title (Studio's,
/// system/compositor/trusted.rs `Words`), sent just before its SCREEN_PROMPT:
/// value 0, data the name of its picture (its folder's name, zero-padded; the
/// words start afresh); value 1, 2, 3, data the next 32 bytes of why it asks
/// (runtime/open/sysui.rs `manifest_why`). DENIED for a piece out of turn.
pub const SCREEN_PROMPT_WHY: u32 = 0x5c0d;
/// The Bluetooth service (component 23, AArch64; services/bluetooth/server.rs)
/// asks Display for the pairing prompt itself, on its own capability badged
/// BLUETOOTH_COMPONENT: SCREEN_PROMPT with value CAP_PAIR (trusted.rs) and
/// the device's name, digits and kind in the text (OK shown; BUSY another
/// prompt is up, ask again; DENIED not now: locked, asleep, the passcode pad
/// up or no app in front), SCREEN_PROMPT 0 to withdraw it, and SCREEN_SYNC,
/// whose reply's arg says what became of it: PROMPT_UP still shown,
/// PROMPT_ALLOWED or PROMPT_REFUSED the user's answer (given once),
/// PROMPT_GONE taken down by Display (the app left the front, the phone
/// locked, the screen went off), 0 none asked. Display then takes no
/// CAP_PAIR prompt from the Open Runtime.
pub const BLUETOOTH_COMPONENT: u32 = 23;
pub const PROMPT_UP: u32 = 1;
pub const PROMPT_ALLOWED: u32 = 2;
pub const PROMPT_REFUSED: u32 = 3;
pub const PROMPT_GONE: u32 = 4;
/// Lock now (Home's Lock, "lock"). Reply arg 1 if it locked (a passcode is set).
pub const SCREEN_LOCK: u32 = 0x5c06;
/// Where to draw next: the reply's data[0..3] as SHOW's.
pub const SCREEN_BACK: u32 = 0x5c07;
/// Set or query panel backlight brightness (value 0..=100, or u32::MAX to query).
/// Reply arg is the active brightness percent (0..=100).
pub const SCREEN_BRIGHTNESS: u32 = 0x5c08;
/// The agent's screen held from the bottom edge (os/agent.js `lip`): while
/// the finger drags, the screen is the liquid's outline at p, which Display
/// draws over what the surface holds. value LIP_HOLD: arg the finger's way up
/// since the drag began, a share of the span (f32 bits; up is negative),
/// data[1] 1 to print it at once (else once a panel frame); reply arg the p
/// drawn (f32 bits). LIP_BACK and LIP_CLOSE: let go, arg the hand's speed in
/// p a second (f32 bits); back to 1 (data[0] 1: the surface holds the agent's
/// page already, else it is not seen through the outline until the next
/// frame handed over), or closing from where it stands (data[0] 1: the
/// surface holds the app under it already, else the closing waits for its
/// frame). DENIED: Display draws no liquid here.
pub const SCREEN_LIP: u32 = 0x5c0a;
pub const LIP_HOLD: u32 = 1;
pub const LIP_BACK: u32 = 2;
pub const LIP_CLOSE: u32 = 3;
/// Active multi-touch client contacts cached from the last SCREEN_TOUCH sample.
/// Reply arg: count (0..=TOUCH_SLOTS) | (primary_id << 8); data+tail: count * 6 bytes
/// each: x (u16 LE), y (u16 LE), slot_id (u8), flags (bit 0: down, bit 1: primary,
/// bits 2..4: controller event 0..=4). Only Open Runtime contacts are included.
pub const SCREEN_TOUCH_SLOTS: u32 = 0x5c09;
/// Fresh, non-consuming authorization check for app operations (arg: PID).
pub const SCREEN_APP_QUERY: u32 = 0x5c12;
/// Explicit app-scoped screen share control at the trusted Display boundary.
/// value SHARE_REVOKE (0): clear any active grant.
/// value SHARE_CONSUME (1) with arg == foreground pid: authorize one frame capture
/// (OK only if Display holds an active user-approved grant for that foreground pid
/// while unlocked, awake, focused and uncovered; consumes a one-shot grant).
pub const SCREEN_SHARE: u32 = 0x5c0b;
pub const SHARE_REVOKE: u32 = 0;
pub const SHARE_CONSUME: u32 = 1;
/// One frozen composed frame. BEGIN returns a request ID in arg. STATUS and
/// READ require that ID. READ returns the next 40 bytes (arg is the byte
/// count), and the last chunk consumes the authorization. The signed Agent's
/// process ID is in request data[0..4] on all operations.
pub const SCREEN_SNAPSHOT: u32 = 0x5c0c;
/// Fingerprints (value FINGER_*, arg the finger's id for FINGER_REMOVE). Unlock off is done at
/// once. All else waits for the passcode on Display's own pad: reply arg 1, and the answer
/// comes as a question's does (EV_ANSWER, EV_ALLOW, from FINGER_PID); Display then has Storage
/// keep the switch, or gives the Fingerprint service the order itself, on a page nobody else
/// writes. With no passcode set there is none to ask for: fingers are only removed (reply arg
/// 0, done), and the rest is INVALID, as is everything on a phone with no sensor. DENIED: not
/// now (locked, asleep, a pad or a question up).
pub const SCREEN_FP: u32 = 0x5c0e;
pub const FINGER_OFF: u32 = 0;
pub const FINGER_ON: u32 = 1;
// The next four are the Fingerprint service's commands, by its own numbers.
pub const FINGER_ENROL: u32 = 2;
/// (Display's to the service, never asked of Display.)
pub const FINGER_CANCEL: u32 = 3;
pub const FINGER_REMOVE: u32 = 6;
pub const FINGER_CLEAR: u32 = 7;
/// Who the answer is for: no app's pid (nor sysui.rs's or trusted_ui.rs's other ones).
pub const FINGER_PID: u32 = 0x7fff_fffa;
/// Whether the system before this one can be gone back to, for an app that
/// would offer it: the reply's arg is 1 or 0. SCREEN_PROMPT then asks the
/// person (trusted.rs CAP_OS_BACK; CAP_OWNER_OS for a system of their own,
/// CAP_OWNER_TRY to try one, CAP_OS_KEEP to keep the one they try).
/// Those take only `arg`: Display words them from what Storage holds
/// (STORAGE_OWNER_OS). They are INVALID when that is nothing to ask about,
/// and DENIED when the prompt cannot come up now.
pub const SCREEN_OS_BACK: u32 = 0x5c0f;
/// USB access off, now and from now on (value 0, the only one): asked by
/// Settings, and never a question. Reply INVALID: off, but Storage could not
/// keep it, so a restart may find it on. Turning it on is SCREEN_PROMPT with
/// trusted.rs CAP_USB: the person's answer, and the passcode, on Display
/// (INVALID: there is no disk to keep it on).
pub const SCREEN_USB: u32 = 0x5c10;
/// Fresh app credential authorization from trusted Display.
pub const SCREEN_VAULT_QUERY: u32 = 0x5c11;
/// The night light (runtime/open/night.rs): how much of red, green and blue every pixel keeps on its way to the glass, 255 all of it, in
/// the value's bytes from the lowest. Reply arg 1: the display engine does it, on everything there is to see; 0: this board's cannot,
/// and whoever draws has to.
pub const SCREEN_NIGHT: u32 = 0x5c13;
/// What Display says a computer on the cable may do, in one word of its
/// status page: USB_TAG and the USB_* bits. Each bit is a permission, so a
/// blank page, a word from something else or a Display that has not got there
/// yet all mean no. Display alone writes it; the USB worker reads it for
/// every request (targets/moto-g-play-2024/usb_access.h has the same numbers).
pub const USB_WORD: usize = 451;
pub const USB_TAG: u32 = 0x5553_4200;
/// USB access is on, and /data is open (before that nobody knows).
pub const USB_ON: u32 = 1;
/// The phone is not locked behind a passcode.
pub const USB_UNLOCKED: u32 = 2;
/// Display permits USB viewing and taps, including ordinary approval prompts.
pub const USB_CLEAR: u32 = 4;
/// /data is open and no passcode is set: a phone being set up may look like this.
pub const USB_SETUP: u32 = 8;
pub const SNAPSHOT_BEGIN: u32 = 0;
pub const SNAPSHOT_STATUS: u32 = 1;
pub const SNAPSHOT_READ: u32 = 2;
pub const SNAPSHOT_CANCEL: u32 = 3;
/// A capture with no question of its own. Display takes it only while it holds the
/// person's standing approval, which it collected itself (ST_SCREEN_ALLOWED); else DENIED.
/// The Open Runtime asks only for the pairing that approval was given for.
pub const SNAPSHOT_BEGIN_GRANTED: u32 = 4;
/// Settings asks for trusted confirmation of a standing approval, with no capture. After the
/// person's yes TAKE_GRANT puts it in force (INVALID: Storage could not keep it, so it is not).
pub const SNAPSHOT_ASK_GRANT: u32 = 5;
pub const SNAPSHOT_TAKE_GRANT: u32 = 6;
/// The standing approval is off, now and from now on: never a question. INVALID: off, but
/// Storage could not keep it, so a restart may find it on.
pub const SNAPSHOT_REVOKE_GRANT: u32 = 7;
/// STATUS response op when the user explicitly pressed Cancel.
pub const SNAPSHOT_DECLINED: u32 = 0x100;
/// BEGIN response op for a screen with credential entry or a pairing code.
pub const SNAPSHOT_PROTECTED: u32 = 0x101;
pub const SNAPSHOT_W: usize = 360;
pub const SNAPSHOT_H: usize = 800;
pub const SNAPSHOT_BYTES: usize = SNAPSHOT_W * SNAPSHOT_H * 3;
pub const TOUCH_SLOTS: usize = 6;
pub const SYNC_FOCUSED: u32 = 1;
pub const SYNC_APP: u32 = 2;
pub const SYNC_INSTALLED: u32 = 4;
pub const SYNC_MIC: u32 = 8;
pub const SYNC_CAM: u32 = 16;
pub const SYNC_ASLEEP: u32 = 32;
pub const SYNC_HAS_GROUND: u32 = 1 << 6;
/// An fp.rev commit is waiting for Display to apply the associated band settings.
pub const SYNC_CONFIG_CHANGED: u32 = 1 << 7;

/// Pack an active theme ground color (`0xAARRGGBB` / `0x00RRGGBB`) into `SCREEN_SYNC` `value`
/// bits 6 and 8..=31 (bits 0..=5 and 7 are other SYNC flags).
pub const fn sync_ground_bits(ground: u32) -> u32 {
    SYNC_HAS_GROUND | ((ground & 0x00ff_ffff) << 8)
}

/// Unpack the active ground color (`0xffRRGGBB`) from `SCREEN_SYNC` `value` when `SYNC_HAS_GROUND`
/// is set.
pub const fn sync_ground(value: u32) -> Option<u32> {
    if value & SYNC_HAS_GROUND != 0 {
        Some(0xff00_0000 | (value >> 8))
    } else {
        None
    }
}
/// The band's status word (SYNC data[24..28]; system/compositor/status_band.rs `paint_over`,
/// runtime/open/trusted_ui.rs `band_status`), past the minute (0..14) and what is in the battery (14, 15), Wi-Fi (16), the battery
/// (17, its charge 18..25) and the mobile signal (25..28): the data goes over the mobile network,
/// LTE ("LTE" after the bars); the battery is charging (the bolt); the radio has no SIM ("No
/// SIM" where the bars stand). Bit 31: the word is valid.
pub const BAND_LTE: u32 = 1 << 28;
pub const BAND_CHARGING: u32 = 1 << 29;
pub const BAND_NO_SIM: u32 = 1 << 30;
/// No figure in the battery; or the figure while it charges too, and a small bolt beside it.
pub const BAND_PLAIN: u32 = 1 << 14;
pub const BAND_BOTH: u32 = 1 << 15;
pub const SCREEN_MODE: u32 = 3;
pub const ST_LOCKED: u32 = 1 << 8;
pub const ST_OPENED: u32 = 1 << 9;
pub const ST_PIN_SET: u32 = 1 << 10;
pub const ST_ENTRY: u32 = 1 << 11;
/// Touch's interrupt ring is running (handset).
pub const ST_RING: u32 = 1 << 12;
/// A finger is on the glass.
pub const ST_DOWN: u32 = 1 << 13;
/// Events wait for the next SYNC.
pub const ST_EVENTS: u32 = 1 << 14;
/// The key block's state has been read (the first SYNC asks Storage).
pub const ST_STARTED: u32 = 1 << 15;
/// A passcode is being checked or derived: SYNC again soon, each call does a slice.
pub const ST_CHECKING: u32 = 1 << 16;
/// Multi-touch contacts active or transitioning (call SCREEN_TOUCH_SLOTS).
pub const ST_MULTI: u32 = 1 << 17;
/// Display holds an active user-authorized app-scoped screen share grant.
pub const ST_SCREEN_SHARE: u32 = 1 << 18;
/// Lock-screen fingerprint attempts exhausted until unlocked by passcode.
pub const ST_FP_LOCKOUT: u32 = 1 << 19;
/// Display holds the person's standing approval of screen captures (SNAPSHOT_BEGIN_GRANTED).
pub const ST_SCREEN_ALLOWED: u32 = 1 << 20;
/// A finger opens the phone (SCREEN_FP). Known once /data is open.
pub const ST_FINGER: u32 = 1 << 21;
/// USB access is on, /data is open and the phone is not locked.
pub const ST_USB: u32 = 1 << 24;
/// The passcode was set, changed or removed (ST_PIN_SET says which).
pub const EV_CHANGED: u32 = 1;
/// The passcode opened the volume just now: load /data.
pub const EV_OPENED: u32 = 2;
pub const EV_WRONG: u32 = 4;
/// A passcode typed during the back-off was not checked.
pub const EV_WAITED: u32 = 8;
/// The phone locked itself after AUTO_LOCK_NS without a touch.
pub const EV_IDLE: u32 = 16;
pub const EV_ANSWER: u32 = 32;
pub const EV_ALLOW: u32 = 64;
/// A pending question went away without a user answer (SCREEN_SYNC data[16..20] is its pid).
/// Leave bits 13–15 available for the typed consent answers in the credential stack.
pub const EV_PROMPT_GONE: u32 = 1 << 16;
/// Display has applied this SYNC's appearance. Applications may redraw on their next frame.
pub const EV_CONFIG_CHANGED: u32 = 1 << 17;
/// The band was held for a second: go Home.
pub const EV_HOME: u32 = 128;
/// Short tap on the left ear of the top band (start when off, stop when on).
pub const EV_VOICE_LEFT: u32 = 256;
/// Short tap on the right ear of the top band (start when off, mute/unmute when on).
pub const EV_VOICE_RIGHT: u32 = 512;
/// The top strip pulled down while the agent is there: its own screen (Faceplate 0.22).
pub const EV_AGENT_OPEN: u32 = 1024;
/// The top strip pushed up while the agent is there: the agent goes away.
pub const EV_AGENT_AWAY: u32 = 2048;
/// Display revoked an active screen-share grant (band indicator tap, lock, sleep, etc.).
pub const EV_SCREEN_REVOKED: u32 = 4096;
/// Consent answer belonging to a protected app update, never an ordinary grant.
pub const EV_CREDENTIAL_MIGRATION: u32 = 1 << 15;
pub const CAP_INSTALL_CHANGE: u32 = 1 << 24;
pub const CAP_CREDENTIAL_MIGRATION: u32 = 1 << 23;
/// Voice glow state flags in SCREEN_SYNC request tail[4], and what else is told in that byte.
pub const VOICE_ACTIVE: u8 = 1;
pub const VOICE_MUTED: u8 = 2;
/// Runtime verified the Agent is the sole mic reader. SYNC_MIC still reports actual use.
pub const VOICE_AGENT_MIC_ONLY: u8 = 4;
/// (the same byte) The agent's page is in front and goes back to where it came from by itself, up into the top edge or into its key
/// on Home (runtime/open/places.rs): Display's liquid does not come for it when it leaves.
pub const AGENT_OWN_WAY: u8 = 8;
/// (the same byte) While the agent listens her drop stands at the power key: she was called there, or her owner wants it so (runtime/open/places.rs `Side`).
pub const AGENT_AT_SIDE: u8 = 16;
/// (the same byte) A finger that comes in from the right edge is the app's (Settings, Agent: "Swipe from the right edge" is off).
pub const SIDE_APPS: u8 = 32;
/// SCREEN_SYNC tail[4]: show the double-press tip while the app is visible.
pub const LOCK_TIP: u8 = 64;
