//! Calls to other services: the one place the Open Runtime sends a request
//! to another process, and the table of what it sends.
//!
//! Every request leaves through `call` (or `send`, with a `Permit` that only
//! `may` gives). `TABLE` lists each operation the runtime sends today and
//! the tiers that may send it: the badge contract of
//! docs/open-runtime-split.md. The runtime is the system tier, which may
//! send all of them, so `call` is the plain IPC call it replaced and the
//! table is not in the phone's image. The services check the badge against
//! the same table themselves (`Tier::of_badge`, `admits`); this is a second
//! line, in front of theirs.
//!
//! No state here, and nothing but the call itself reaches the kernel.
use super::policy::wire as sentinel;
use super::{errno, gpu::proto as gpu, memory::proto as procmgr};
use crate::protocol::*;

// The requests of the three AArch64 bridges. Read here on every build, so the
// table is the same one whichever link the build has.
#[allow(dead_code, unused_imports)]
#[path = "../../services/bluetooth/proto.rs"]
mod bluetooth;
#[allow(dead_code, unused_imports)]
#[path = "../../services/files/proto.rs"]
mod files;
#[allow(dead_code, unused_imports)]
#[path = "../../services/net/proto.rs"]
mod net;

/// What a runtime is trusted with. One bit each: a row of `TABLE` names a set.
/// Bit 8 is kept for OPEN_AGENT, should the Agent get a runtime of its own
/// (docs/open-runtime-split.md, Decision 5): no row names it yet.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Tier {
    Sys = 1,
    App = 2,
    Jit = 4,
}

/// The badges the supervisor gives each runtime's endpoint capabilities
/// (supervisor.c OPEN_RUNTIME_BADGE is the system's). On Display the
/// runtime's component number is its badge, so there the others are new
/// numbers above every component's. 12 and 34 are kept for OPEN_AGENT.
pub const BADGE_SYS: u32 = 9;
pub const BADGE_APP: u32 = 10;
pub const BADGE_JIT: u32 = 11;
pub const DISPLAY_BADGE_SYS: u32 = 24;
pub const DISPLAY_BADGE_APP: u32 = 32;
pub const DISPLAY_BADGE_JIT: u32 = 33;

impl Tier {
    /// The runtime that holds `badge` on `s`'s endpoint, if a runtime does.
    /// On Runtime's endpoint 10 to 14 are the older catalog apps' badges, so
    /// there only the system runtime has one.
    pub const fn of_badge(s: Service, badge: u32) -> Option<Tier> {
        match (s, badge) {
            (Service::Runtime, BADGE_SYS) => Some(Tier::Sys),
            (Service::Runtime, _) => None,
            (Service::Display, DISPLAY_BADGE_SYS) => Some(Tier::Sys),
            (Service::Display, DISPLAY_BADGE_APP) => Some(Tier::App),
            (Service::Display, DISPLAY_BADGE_JIT) => Some(Tier::Jit),
            (Service::Display, _) => None,
            (_, BADGE_SYS) => Some(Tier::Sys),
            (_, BADGE_APP) => Some(Tier::App),
            (_, BADGE_JIT) => Some(Tier::Jit),
            _ => None,
        }
    }
}
/// This runtime's tier. There is one runtime today, and it is the system's.
pub const TIER: Tier = Tier::Sys;

/// The processes the runtime calls.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Service {
    /// Runtime, the broker: power, sound, radio, Storage's lane.
    Runtime,
    Display,
    /// The process manager: every app's memory.
    Procmgr,
    Sentinel,
    Gpu,
    /// The file bridge: /data (AArch64).
    Files,
    /// The net bridge: sockets (AArch64).
    Net,
    /// The Bluetooth service (AArch64).
    Bluetooth,
}
impl Service {
    /// The endpoint's slot in this process's CSpace (supervisor.c OPEN_SLOT_*).
    pub const fn slot(self) -> u32 {
        match self {
            Service::Runtime => 2,
            Service::Display => 14,
            Service::Procmgr => 18,
            Service::Sentinel => 9,
            Service::Gpu => 28,
            Service::Files => 27,
            Service::Net => 17,
            Service::Bluetooth => 19,
        }
    }
}
// (mod.rs checks these against the runtime's sys.rs: the services that read
// this file through contract.rs have no sys.rs.)

/// One operation of one service. `code` is the request's `op`. `sel` is its
/// `key` where the service tells requests apart by it (Runtime, Display and
/// the Sentinel's carrier), and 0 elsewhere.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Op {
    pub service: Service,
    pub code: u32,
    pub sel: u32,
}
impl Op {
    /// The operation `m` asks of `s`.
    pub const fn of(s: Service, m: &Message) -> Op {
        let sel = match s {
            // A POLL names a ticket. Its key, if any, is a hint about the wait.
            Service::Runtime if m.op == POLL => 0,
            Service::Runtime | Service::Display | Service::Sentinel => m.key,
            _ => 0,
        };
        Op { service: s, code: m.op, sel }
    }
    /// A question to the Sentinel. Its message says only EXECUTE: the
    /// operation is in the frame (system/sentinel/common.rs OP_*).
    pub const fn sentinel(frame_op: u8) -> Op {
        Op { service: Service::Sentinel, code: frame_op as u32, sel: 0 }
    }
    const fn same(self, o: Op) -> bool {
        self.service as u8 == o.service as u8 && self.code == o.code && self.sel == o.sel
    }
}

/// An operation and the tiers that may send it (`Tier` bits).
#[derive(Clone, Copy)]
pub struct Row {
    pub op: Op,
    pub tiers: u8,
}
const SYS: u8 = Tier::Sys as u8;
const APP: u8 = Tier::App as u8;
const JIT: u8 = Tier::Jit as u8;
/// Every runtime.
const ALL: u8 = SYS | APP | JIT;
const fn row(service: Service, code: u32, sel: u32, tiers: u8) -> Row {
    Row { op: Op { service, code, sel }, tiers }
}
// Runtime: the system runtime's alone. The others ask it (docs/open-runtime-split.md).
const fn runtime(code: u32, key: u32) -> Row {
    row(Service::Runtime, code, key, SYS)
}
// Display: drawing its own surfaces and its touches are every runtime's;
// the lock, prompts, brightness, capture and the rest are the system's.
const fn display(code: u32, key: u32) -> Row {
    row(Service::Display, code, key, SYS)
}
const fn draw(code: u32, key: u32) -> Row {
    row(Service::Display, code, key, ALL)
}
// The process manager: its own slots are every runtime's; the pool and the
// image at boot are the system's. (JIT memory is a protection, in ADD and
// PROTECT's value: the process manager checks that, not this table.)
const fn pm(code: u32) -> Row {
    row(Service::Procmgr, code, 0, ALL)
}
const fn pm_sys(code: u32) -> Row {
    row(Service::Procmgr, code, 0, SYS)
}
// The Sentinel: every runtime asks about its own apps; only the system's
// loads, records, forgets, exports and seals.
const fn ask(frame_op: u8) -> Row {
    Row { op: Op::sentinel(frame_op), tiers: ALL }
}
const fn ask_sys(frame_op: u8) -> Row {
    Row { op: Op::sentinel(frame_op), tiers: SYS }
}
const fn gfx(code: u32) -> Row {
    row(Service::Gpu, code, 0, ALL)
}
// Files: its apps' files are every runtime's; the volume's loading,
// write-back, sectors, updates and the app store are the system's.
const fn file(code: u32) -> Row {
    row(Service::Files, code, 0, ALL)
}
const fn file_sys(code: u32) -> Row {
    row(Service::Files, code, 0, SYS)
}
// Net: sockets and names are every runtime's; the VPN is the system's.
const fn sock(code: u32) -> Row {
    row(Service::Net, code, 0, ALL)
}
const fn sock_sys(code: u32) -> Row {
    row(Service::Net, code, 0, SYS)
}
// Bluetooth: HCI for OPEN_APP's `hci` apps; the rest is the system's. None for OPEN_JIT.
const fn bt(code: u32) -> Row {
    row(Service::Bluetooth, code, 0, SYS)
}
const fn hci(code: u32) -> Row {
    row(Service::Bluetooth, code, 0, SYS | APP)
}

/// Every operation the runtime sends. A new request needs a new row.
pub const TABLE: &[Row] = &[
    // ---- Runtime (mod.rs `request`, haptic.rs, location.rs, wifi.rs; data.rs on AArch32) ----
    runtime(POLL, 0),
    runtime(GET, FOCUS),
    runtime(GET, INVENTORY),
    runtime(GET, FILE_LIST),
    runtime(GET, APPSTORE),
    runtime(EXECUTE, APPSTORE),
    runtime(EXECUTE, OPEN),
    runtime(EXECUTE, INSTALL),
    runtime(GET, POWER),
    runtime(EXECUTE, POWER),
    runtime(GET, POWER_KEY),
    runtime(GET, VOLUME),
    runtime(EXECUTE, VOLUME),
    runtime(GET, PLAYBACK),
    runtime(EXECUTE, PLAYBACK),
    runtime(GET, MICROPHONE),
    runtime(EXECUTE, MICROPHONE),
    runtime(GET, LOCATION_FIX),
    runtime(EXECUTE, RADIO),
    runtime(EXECUTE, BLUETOOTH_POWER),
    runtime(GET, SCAN),
    runtime(GET, PROFILE),
    runtime(EXECUTE, PROFILE),
    runtime(EXECUTE, WIFI_SECRET),
    runtime(GET, CELLULAR),
    runtime(EXECUTE, CELLULAR),
    // ---- Display (trusted_ui.rs `call`, scanout.rs, touch.rs, device.rs, snapshot.rs) ----
    draw(EXECUTE, SCREEN_SYNC),
    draw(EXECUTE, SCREEN_SHOW),
    draw(EXECUTE, SCREEN_BACK),
    draw(EXECUTE, SCREEN_TOUCH),
    draw(EXECUTE, SCREEN_TOUCH_SLOTS),
    display(EXECUTE, SCREEN_PASSCODE),
    display(EXECUTE, SCREEN_PROMPT),
    display(EXECUTE, SCREEN_PROMPT_WHY),
    display(EXECUTE, SCREEN_LOCK),
    display(EXECUTE, SCREEN_BRIGHTNESS),
    display(EXECUTE, SCREEN_NIGHT),
    display(EXECUTE, SCREEN_LIP),
    display(EXECUTE, SCREEN_SHARE),
    display(EXECUTE, SCREEN_SNAPSHOT),
    display(EXECUTE, SCREEN_FP),
    display(EXECUTE, SCREEN_OS_BACK),
    display(EXECUTE, SCREEN_USB),
    display(EXECUTE, SCREEN_VAULT_QUERY),
    display(GET, SCREEN_APP_QUERY),
    // ---- the process manager (memory.rs) ----
    pm_sys(procmgr::BOOT),
    pm_sys(procmgr::IMAGE),
    pm_sys(procmgr::SEAL),
    pm(procmgr::NEW),
    pm(procmgr::DROP),
    pm(procmgr::DESTROY),
    pm(procmgr::THREAD),
    pm(procmgr::STUB),
    pm(procmgr::FAULT),
    pm(procmgr::HOLDS),
    pm(procmgr::READ),
    pm(procmgr::WRITE),
    pm(procmgr::POKE),
    pm(procmgr::READ_STRING),
    pm(procmgr::ADD),
    pm(procmgr::REMOVE),
    pm(procmgr::PROTECT),
    pm(procmgr::BRK),
    pm(procmgr::SYNC_CODE),
    pm(procmgr::FORK),
    pm(procmgr::JOIN),
    pm(procmgr::LOAD),
    pm(procmgr::GATE64),
    pm(procmgr::RESOLVE),
    pm(procmgr::SURFACE),
    pm(procmgr::MAP),
    pm(procmgr::SURFACE_MAP),
    pm(procmgr::SURFACE_TRIM),
    pm(procmgr::SURFACE_PREWARM),
    pm(procmgr::REGIONS),
    pm(procmgr::ADD_CODE),
    pm(procmgr::POKE_CODE),
    pm(procmgr::CLOCK64),
    pm(procmgr::SHM_NEW),
    pm(procmgr::SHM_SIZE),
    pm(procmgr::SHM_READ),
    pm(procmgr::SHM_WRITE),
    pm(procmgr::SHM_MAP),
    pm(procmgr::SHM_FREE),
    pm(procmgr::FILE_NEW),
    pm(procmgr::FILE_FILL),
    pm(procmgr::FILE_MAP),
    pm(procmgr::FILE_READ),
    pm(procmgr::DISCARD),
    // ---- the Sentinel (policy.rs `call_out`; guard.rs asks OP_SCORE) ----
    // What carries each of them: one message, the same for all.
    row(Service::Sentinel, EXECUTE, sentinel::REQ_MAGIC, ALL),
    ask(sentinel::OP_ASK),
    ask(sentinel::OP_PATH),
    ask(sentinel::OP_DEVICE),
    ask(sentinel::OP_SYS),
    ask(sentinel::OP_EXEC),
    ask_sys(sentinel::OP_LOAD),
    ask_sys(sentinel::OP_RECORD),
    ask_sys(sentinel::OP_FORGET),
    ask_sys(sentinel::OP_EXPORT),
    ask_sys(sentinel::OP_SEAL),
    ask_sys(sentinel::OP_UNSEAL),
    ask(sentinel::OP_SCORE),
    // ---- the GPU service (gpu.rs, gpu_generation.rs) ----
    gfx(gpu::OP_GET_PARAM),
    gfx(gpu::OP_STAGE_SURFACE),
    gfx(gpu::OP_MOTION_COMPOSIT),
    gfx(gpu::OP_3D_GET_CAPS),
    gfx(gpu::OP_3D_CREATE_BUF),
    gfx(gpu::OP_3D_UPLOAD_BUF),
    gfx(gpu::OP_3D_CREATE_TEX),
    gfx(gpu::OP_3D_UPLOAD_TEX),
    gfx(gpu::OP_3D_CREATE_TARGET),
    gfx(gpu::OP_3D_SUBMIT_PASS),
    gfx(gpu::OP_3D_PRESENT_TARGET),
    gfx(gpu::OP_3D_DESTROY_HANDLE),
    gfx(gpu::OP_3D_DESTROY_CLIENT),
    gfx(gpu::OP_3D_GET_STATS),
    #[cfg(fogona_vulkan)]
    gfx(gpu::OP_VK_PLAY),
    #[cfg(fogona_vulkan)]
    gfx(gpu::OP_VK_LOAD_PROGRAM),
    #[cfg(fogona_vulkan)]
    gfx(gpu::OP_VK_MESH_DATA),
    #[cfg(fogona_vulkan)]
    gfx(gpu::OP_VK_POLL),
    #[cfg(fogona_vulkan)]
    gfx(gpu::OP_VK_RECALL),
    gfx(gpu::OP_VK_SHOWN),
    // ---- the file bridge (datalink.rs) ----
    file_sys(files::LOAD),
    file_sys(files::PASS),
    file_sys(files::SYNC),
    file(files::FSYNC),
    file(files::ANSWER),
    file(files::STAT),
    file(files::READ),
    file(files::CREATE),
    file(files::WRITE),
    file(files::RESIZE),
    file(files::MKDIR),
    file(files::UNLINK),
    file(files::RENAME),
    file(files::LIST),
    file_sys(files::STORED),
    file(files::REPLACE),
    file(files::OPEN),
    file(files::HREAD),
    file(files::HWRITE),
    file(files::HRESIZE),
    file(files::HSTAT),
    file(files::HCLOSE),
    // HSEND, RELAY, SECTORS and UPDATE carry an inner operation, not told apart here.
    file(files::HSEND),
    file(files::HTAKE),
    file(files::STATFS),
    file_sys(files::RELAY),
    file_sys(files::SECTORS),
    file_sys(files::UPDATE),
    file_sys(files::SECTORS_SEND),
    file_sys(files::SECTORS_TAKE),
    file_sys(files::NOTES),
    // (emulator test images)
    file_sys(files::PROBE_FAULT),
    // ---- the net bridge (netlink.rs) ----
    sock(net::ONLINE),
    sock(net::OPEN),
    sock(net::STATUS),
    sock(net::SEND),
    sock(net::RECV),
    sock(net::SEND_DATAGRAM),
    sock(net::RECV_DATAGRAM),
    sock(net::SHUTDOWN),
    sock(net::CLOSE),
    sock(net::TICK),
    sock(net::DNS),
    sock(net::RESOLVE),
    sock(net::HOST_OF),
    sock(net::FORGET),
    sock(net::RELEASE),
    sock_sys(net::VPN_OPEN),
    sock_sys(net::VPN_WRITE),
    sock_sys(net::VPN_READ),
    sock_sys(net::VPN_POLL),
    sock_sys(net::VPN_CLOSE),
    sock_sys(net::VPN_STATUS),
    sock_sys(net::VPN_STOP),
    sock_sys(net::VPN_RELEASE),
    // (emulator test images)
    sock_sys(net::PROBE_FAULT),
    // ---- the Bluetooth service (btremote.rs) ----
    bt(bluetooth::STATUS),
    hci(bluetooth::HCI_OPEN),
    hci(bluetooth::HCI_CLOSE),
    hci(bluetooth::HCI_SEND),
    hci(bluetooth::HCI_TAKE),
    hci(bluetooth::HCI_POLL),
    bt(bluetooth::BT_OPEN),
    bt(bluetooth::BT_CLOSE),
    bt(bluetooth::BT_WRITE),
    bt(bluetooth::BT_READ),
    bt(bluetooth::BT_POLL),
    bt(bluetooth::USB),
    bt(bluetooth::TICK),
    bt(bluetooth::STORE_GIVE),
    bt(bluetooth::STORE_TAKE),
    // (emulator test images)
    bt(bluetooth::PROBE_FAULT),
];

/// Is `op` a row of the table, for tier `t`?
const fn listed(t: Tier, op: Op) -> bool {
    let mut i = 0;
    while i < TABLE.len() {
        if TABLE[i].op.same(op) && TABLE[i].tiers & t as u8 != 0 {
            return true;
        }
        i += 1;
    }
    false
}

/// The rule. The system tier may send anything, as it does today: a request
/// the table misses is not refused. Any other tier sends only its rows.
#[inline(always)]
pub const fn allows(t: Tier, op: Op) -> bool {
    matches!(t, Tier::Sys) || listed(t, op)
}

// What a service links: its own rows of TABLE, picked out when it is
// compiled, not the whole table (about 4 KiB in each service otherwise).
const fn count(s: Service) -> usize {
    let (mut i, mut n) = (0, 0);
    while i < TABLE.len() {
        if TABLE[i].op.service as u8 == s as u8 {
            n += 1;
        }
        i += 1;
    }
    n
}
const fn rows_of<const N: usize>(s: Service) -> [Row; N] {
    let mut out = [Row { op: Op { service: s, code: 0, sel: 0 }, tiers: 0 }; N];
    let (mut i, mut n) = (0, 0);
    while i < TABLE.len() {
        if TABLE[i].op.service as u8 == s as u8 {
            out[n] = TABLE[i];
            n += 1;
        }
        i += 1;
    }
    out
}
const RUNTIME_ROWS: [Row; count(Service::Runtime)] = rows_of(Service::Runtime);
const DISPLAY_ROWS: [Row; count(Service::Display)] = rows_of(Service::Display);
const PROCMGR_ROWS: [Row; count(Service::Procmgr)] = rows_of(Service::Procmgr);
const SENTINEL_ROWS: [Row; count(Service::Sentinel)] = rows_of(Service::Sentinel);
const GPU_ROWS: [Row; count(Service::Gpu)] = rows_of(Service::Gpu);
const FILES_ROWS: [Row; count(Service::Files)] = rows_of(Service::Files);
const NET_ROWS: [Row; count(Service::Net)] = rows_of(Service::Net);
const BLUETOOTH_ROWS: [Row; count(Service::Bluetooth)] = rows_of(Service::Bluetooth);
/// Service `s`'s rows of TABLE, in table order.
#[inline(always)]
pub const fn rows(s: Service) -> &'static [Row] {
    match s {
        Service::Runtime => &RUNTIME_ROWS,
        Service::Display => &DISPLAY_ROWS,
        Service::Procmgr => &PROCMGR_ROWS,
        Service::Sentinel => &SENTINEL_ROWS,
        Service::Gpu => &GPU_ROWS,
        Service::Files => &FILES_ROWS,
        Service::Net => &NET_ROWS,
        Service::Bluetooth => &BLUETOOTH_ROWS,
    }
}
/// `allows`, over `op`'s service's rows alone: the same answer.
#[inline(always)]
const fn allows_here(t: Tier, op: Op) -> bool {
    if matches!(t, Tier::Sys) {
        return true;
    }
    let r = rows(op.service);
    let mut i = 0;
    while i < r.len() {
        if r[i].op.same(op) && r[i].tiers & t as u8 != 0 {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether a service answers `m` from the holder of `badge` on its endpoint:
/// a runtime's badge, and an operation its tier may send. What any other
/// badge sends is for the service's own rules (its other clients), not this.
/// The Sentinel's question is in its frame: it asks `admits_question` too.
#[inline(always)]
pub const fn admits(s: Service, badge: u32, m: &Message) -> bool {
    match Tier::of_badge(s, badge) {
        Some(t) => allows_here(t, Op::of(s, m)),
        None => false,
    }
}
/// The Sentinel's second check, once the frame is read: its operation byte.
#[inline(always)]
pub const fn admits_question(badge: u32, frame_op: u8) -> bool {
    match Tier::of_badge(Service::Sentinel, badge) {
        Some(t) => allows_here(t, Op::sentinel(frame_op)),
        None => false,
    }
}

/// A service's first look at a request, before anything in it: the
/// runtime to serve it for, or the answer for a caller that is no runtime
/// or asks what its runtime may not. A refusal is answered, never dropped,
/// so a caller is not left blocked (docs/open-runtime-split.md). A service
/// with other clients (Display's Runtime and Bluetooth badges) looks at
/// those before it asks here.
#[inline(always)]
pub fn gate(s: Service, badge: u32, m: &Message) -> Result<Tier, Message> {
    match Tier::of_badge(s, badge) {
        Some(t) if allows_here(t, Op::of(s, m)) => Ok(t),
        _ => Err(refused(s)),
    }
}

/// Leave to send one request. Only `may` makes one.
pub struct Permit(());

/// Whether this runtime may send `op`.
#[inline(always)]
pub fn may(op: Op) -> Option<Permit> {
    // Host tests only: what they send is in the table.
    #[cfg(not(target_os = "none"))]
    assert!(listed(TIER, op), "services.rs TABLE has no row for service {} op {:#x} key {:#x}", op.service as u8, op.code, op.sel);
    if allows(TIER, op) {
        Some(Permit(()))
    } else {
        None
    }
}

/// The call itself.
#[inline(always)]
pub fn send(_: Permit, s: Service, m: Message) -> Message {
    m.call(s.slot())
}

/// Ask `s`: the request if this runtime may send it, a refusal if not.
#[inline(always)]
pub fn call(s: Service, m: Message) -> Message {
    match may(Op::of(s, &m)) {
        Some(p) => send(p, s, m),
        None => refused(s),
    }
}

/// What a caller gets for a request that was not sent, in the form the
/// service itself would refuse it: an error number from the four that answer
/// with one, DENIED from the others. (The Sentinel's callers get no answer.)
pub fn refused(s: Service) -> Message {
    match s {
        Service::Procmgr | Service::Files | Service::Net | Service::Bluetooth => Message::error(errno::EACCES as u32),
        Service::Runtime | Service::Display | Service::Sentinel | Service::Gpu => Message::error(DENIED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_operation_is_listed_twice() {
        for (i, a) in TABLE.iter().enumerate() {
            for b in &TABLE[i + 1..] {
                assert!(!a.op.same(b.op), "service {} op {:#x} key {:#x}", a.op.service as u8, a.op.code, a.op.sel);
            }
        }
    }

    #[test]
    fn the_system_tier_may_send_every_row_and_the_others_what_the_contract_gives() {
        for r in TABLE {
            assert!(allows(Tier::Sys, r.op) && may(r.op).is_some());
            assert_eq!(allows(Tier::App, r.op), r.tiers & APP != 0);
            assert_eq!(allows(Tier::Jit, r.op), r.tiers & JIT != 0);
            // OPEN_JIT is given nothing OPEN_APP is not.
            assert!(r.tiers & JIT == 0 || r.tiers & APP != 0);
        }
        // What the table misses is not refused to the system tier.
        assert!(allows(Tier::Sys, Op { service: Service::Gpu, code: 0xffff, sel: 0 }));
        assert!(!allows(Tier::App, Op { service: Service::Gpu, code: 0xffff, sel: 0 }));
    }

    #[test]
    fn the_contract_gives_the_other_runtimes_none_of_the_systems_powers() {
        let app = |s, code, sel| allows(Tier::App, Op { service: s, code, sel });
        // Runtime: nothing at all.
        assert!(TABLE.iter().filter(|r| r.op.service == Service::Runtime).all(|r| r.tiers == SYS));
        // The lock, prompts, brightness, capture and the passcode.
        for key in [SCREEN_LOCK, SCREEN_PROMPT, SCREEN_PASSCODE, SCREEN_BRIGHTNESS, SCREEN_SHARE, SCREEN_SNAPSHOT, SCREEN_FP, SCREEN_USB] {
            assert!(!app(Service::Display, EXECUTE, key));
        }
        assert!(app(Service::Display, EXECUTE, SCREEN_SHOW) && app(Service::Display, EXECUTE, SCREEN_TOUCH));
        // The pool at boot, the volume's sectors and updates, the VPN, the consent store.
        assert!(!app(Service::Procmgr, procmgr::BOOT, 0) && !app(Service::Procmgr, procmgr::IMAGE, 0) && app(Service::Procmgr, procmgr::FAULT, 0));
        for code in [files::LOAD, files::SECTORS, files::UPDATE, files::RELAY] {
            assert!(!app(Service::Files, code, 0));
        }
        assert!(app(Service::Files, files::OPEN, 0) && app(Service::Net, net::OPEN, 0) && !app(Service::Net, net::VPN_OPEN, 0));
        for op in [sentinel::OP_LOAD, sentinel::OP_RECORD, sentinel::OP_FORGET, sentinel::OP_SEAL, sentinel::OP_UNSEAL] {
            assert!(!allows(Tier::App, Op::sentinel(op)));
        }
        assert!(allows(Tier::Jit, Op::sentinel(sentinel::OP_ASK)));
        // Bluetooth: HCI for OPEN_APP only.
        assert!(app(Service::Bluetooth, bluetooth::HCI_SEND, 0) && !allows(Tier::Jit, Op { service: Service::Bluetooth, code: bluetooth::HCI_SEND, sel: 0 }));
        assert!(!app(Service::Bluetooth, bluetooth::BT_OPEN, 0));
    }

    #[test]
    fn a_badge_is_one_runtime_and_the_services_admit_by_it() {
        for s in [Service::Procmgr, Service::Files, Service::Net, Service::Sentinel, Service::Gpu, Service::Bluetooth] {
            assert!(Tier::of_badge(s, 9) == Some(Tier::Sys) && Tier::of_badge(s, 10) == Some(Tier::App) && Tier::of_badge(s, 11) == Some(Tier::Jit));
            // 12 is kept for OPEN_AGENT, and no other number is a runtime.
            for b in [0, 3, 5, 8, 12, 13, 24, 32, 0x100, u32::MAX] {
                assert!(Tier::of_badge(s, b).is_none(), "badge {b}");
            }
        }
        assert!(Tier::of_badge(Service::Display, 24) == Some(Tier::Sys) && Tier::of_badge(Service::Display, 32) == Some(Tier::App) && Tier::of_badge(Service::Display, 33) == Some(Tier::Jit));
        for b in [3, 9, 10, 23, 34] {
            assert!(Tier::of_badge(Service::Display, b).is_none(), "Display badge {b}");
        }
        // Runtime's 10 to 14 are catalog apps, not runtimes.
        assert!(Tier::of_badge(Service::Runtime, 9) == Some(Tier::Sys));
        for b in 10..=14 {
            assert!(Tier::of_badge(Service::Runtime, b).is_none());
        }
        let lock = Message::new(EXECUTE, SCREEN_LOCK, 0);
        assert!(admits(Service::Display, 24, &lock) && !admits(Service::Display, 32, &lock) && !admits(Service::Display, 3, &lock));
        let fault = Message::new(procmgr::FAULT, 0, 0);
        assert!(admits(Service::Procmgr, 10, &fault) && !admits(Service::Procmgr, 10, &Message::new(procmgr::BOOT, 0, 0)));
        assert!(admits_question(11, sentinel::OP_ASK) && !admits_question(11, sentinel::OP_RECORD) && !admits_question(12, sentinel::OP_ASK));
    }

    #[test]
    fn a_request_is_named_by_what_its_service_reads() {
        let m = Message::new(EXECUTE, SCREEN_SHOW, 7);
        assert!(Op::of(Service::Display, &m).same(Op { service: Service::Display, code: EXECUTE, sel: SCREEN_SHOW }));
        assert!(Op::of(Service::Runtime, &Message::new(POLL, PROFILE, 9)).same(Op { service: Service::Runtime, code: POLL, sel: 0 }));
        assert!(Op::of(Service::Procmgr, &Message::new(procmgr::FAULT, 3, 0)).same(Op { service: Service::Procmgr, code: procmgr::FAULT, sel: 0 }));
        assert!(listed(Tier::Sys, Op::of(Service::Sentinel, &Message::new(EXECUTE, sentinel::REQ_MAGIC, 1))));
        assert!(listed(Tier::Sys, Op::sentinel(sentinel::OP_SCORE)));
    }

    #[test]
    fn a_services_rows_are_its_rows_of_the_table_and_answer_the_same() {
        let all = [Service::Runtime, Service::Display, Service::Procmgr, Service::Sentinel, Service::Gpu, Service::Files, Service::Net, Service::Bluetooth];
        let mut total = 0;
        for s in all {
            let mut mine = TABLE.iter().filter(|r| r.op.service == s);
            for a in rows(s) {
                let b = mine.next().expect("as many rows");
                assert!(a.op.same(b.op) && a.tiers == b.tiers);
            }
            assert!(mine.next().is_none());
            total += rows(s).len();
            for r in TABLE {
                for d in [0u32, 1] {
                    let op = Op { service: s, code: r.op.code.wrapping_add(d), sel: r.op.sel };
                    for t in [Tier::Sys, Tier::App, Tier::Jit] {
                        assert_eq!(allows_here(t, op), allows(t, op));
                    }
                }
            }
        }
        assert_eq!(total, TABLE.len());
    }

    #[test]
    fn the_gate_answers_every_refusal() {
        assert!(matches!(gate(Service::Files, 9, &Message::new(files::SECTORS, 0, 0)), Ok(Tier::Sys)));
        assert!(matches!(gate(Service::Files, 10, &Message::new(files::OPEN, 0, 0)), Ok(Tier::App)));
        assert_eq!(gate(Service::Files, 10, &Message::new(files::SECTORS, 0, 0)).err().map(|m| m.op as i32), Some(errno::EACCES));
        assert_eq!(gate(Service::Net, 0x100, &Message::new(net::OPEN, 0, 0)).err().map(|m| m.op as i32), Some(errno::EACCES));
        assert_eq!(gate(Service::Display, 32, &Message::new(EXECUTE, SCREEN_LOCK, 0)).err().map(|m| m.op), Some(DENIED));
    }

    #[test]
    fn a_refusal_reads_as_the_service_would_say_it() {
        assert_eq!(refused(Service::Files).op as i32, errno::EACCES);
        assert_eq!(refused(Service::Display).op, DENIED);
    }
}
