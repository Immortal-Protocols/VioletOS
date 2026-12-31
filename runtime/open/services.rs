//! Calls to other services: the one place the Open Runtime sends a request
//! to another process, and the table of what it sends.
//!
//! Every request leaves through `call` (or `send`, with a `Permit` that only
//! `may` gives). `TABLE` lists each operation the runtime sends today and
//! the tiers that may send it. The runtime is the system tier, which may
//! send all of them, so `call` is the plain IPC call it replaced and the
//! table is not in the phone's image. The services check the badge
//! themselves; this is a second line, in front of theirs.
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
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Tier {
    Sys = 1,
    App = 2,
    Jit = 4,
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
#[cfg(target_os = "none")]
const _: () = assert!(
    Service::Runtime.slot() == super::sys::SLOT_RUNTIME
        && Service::Display.slot() == super::sys::SLOT_DISPLAY
        && Service::Gpu.slot() == super::sys::SLOT_GPU
);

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
pub struct Row {
    pub op: Op,
    pub tiers: u8,
}
const SYS: u8 = Tier::Sys as u8;
const fn row(service: Service, code: u32, sel: u32) -> Row {
    Row { op: Op { service, code, sel }, tiers: SYS }
}
const fn runtime(code: u32, key: u32) -> Row {
    row(Service::Runtime, code, key)
}
const fn display(code: u32, key: u32) -> Row {
    row(Service::Display, code, key)
}
const fn pm(code: u32) -> Row {
    row(Service::Procmgr, code, 0)
}
const fn ask(frame_op: u8) -> Row {
    Row { op: Op::sentinel(frame_op), tiers: SYS }
}
const fn gfx(code: u32) -> Row {
    row(Service::Gpu, code, 0)
}
const fn file(code: u32) -> Row {
    row(Service::Files, code, 0)
}
const fn sock(code: u32) -> Row {
    row(Service::Net, code, 0)
}
const fn bt(code: u32) -> Row {
    row(Service::Bluetooth, code, 0)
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
    runtime(GET, RELAY),
    runtime(EXECUTE, RELAY),
    runtime(GET, CELLULAR),
    runtime(EXECUTE, CELLULAR),
    // ---- Display (trusted_ui.rs `call`, scanout.rs, touch.rs, device.rs, snapshot.rs) ----
    display(EXECUTE, SCREEN_SYNC),
    display(EXECUTE, SCREEN_SHOW),
    display(EXECUTE, SCREEN_BACK),
    display(EXECUTE, SCREEN_TOUCH),
    display(EXECUTE, SCREEN_TOUCH_SLOTS),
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
    pm(procmgr::BOOT),
    pm(procmgr::IMAGE),
    pm(procmgr::SEAL),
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
    row(Service::Sentinel, EXECUTE, sentinel::REQ_MAGIC),
    ask(sentinel::OP_ASK),
    ask(sentinel::OP_PATH),
    ask(sentinel::OP_DEVICE),
    ask(sentinel::OP_SYS),
    ask(sentinel::OP_EXEC),
    ask(sentinel::OP_LOAD),
    ask(sentinel::OP_RECORD),
    ask(sentinel::OP_FORGET),
    ask(sentinel::OP_EXPORT),
    ask(sentinel::OP_SEAL),
    ask(sentinel::OP_UNSEAL),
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
    file(files::LOAD),
    file(files::PASS),
    file(files::SYNC),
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
    file(files::STORED),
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
    file(files::RELAY),
    file(files::SECTORS),
    file(files::UPDATE),
    file(files::SECTORS_SEND),
    file(files::SECTORS_TAKE),
    file(files::NOTES),
    // (emulator test images)
    file(files::PROBE_FAULT),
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
    sock(net::VPN_OPEN),
    sock(net::VPN_WRITE),
    sock(net::VPN_READ),
    sock(net::VPN_POLL),
    sock(net::VPN_CLOSE),
    sock(net::VPN_STATUS),
    sock(net::VPN_STOP),
    sock(net::VPN_RELEASE),
    // (emulator test images)
    sock(net::PROBE_FAULT),
    // ---- the Bluetooth service (btremote.rs) ----
    bt(bluetooth::STATUS),
    bt(bluetooth::HCI_OPEN),
    bt(bluetooth::HCI_CLOSE),
    bt(bluetooth::HCI_SEND),
    bt(bluetooth::HCI_TAKE),
    bt(bluetooth::HCI_POLL),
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
    fn the_system_tier_may_send_every_row_and_the_others_none_yet() {
        for r in TABLE {
            assert!(allows(Tier::Sys, r.op) && may(r.op).is_some());
            assert!(!allows(Tier::App, r.op) && !allows(Tier::Jit, r.op));
        }
        // What the table misses is not refused to the system tier.
        assert!(allows(Tier::Sys, Op { service: Service::Gpu, code: 0xffff, sel: 0 }));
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
    fn a_refusal_reads_as_the_service_would_say_it() {
        assert_eq!(refused(Service::Files).op as i32, errno::EACCES);
        assert_eq!(refused(Service::Display).op, DENIED);
    }
}
