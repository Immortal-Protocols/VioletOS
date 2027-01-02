//! Calls to other services: the one place the Open Runtime sends a request
//! to another process, and the table of what it sends.
//!
//! Every request leaves through `call`, which takes a `Call`. A `Call` is
//! made only from a `Req`, and a `Req` only here: each is a named constant
//! in the module of its service below (`rt`, `display`, `pm`, `ask`, `gfx`,
//! `file`, `sock`, `bt`). So a request the table does not list has no name
//! and does not compile. Nothing is looked up when the phone runs: `call`
//! is the plain IPC call. `TABLE` is the same constants as rows, with the
//! tiers that may send each: the badge contract of docs/open-runtime-split.md.
//! The services check the badge against the same table themselves
//! (`Tier::of_badge`, `admits`); this is a second line, in front of theirs.
//!
//! What a `Req` fixes: the service, the request's `op`, and its `key` where
//! the service tells requests apart by it (Runtime, Display and the
//! Sentinel's carrier). Elsewhere `key` is the caller's (a slot, a client).
//! An operation carried inside a request (a file handle's read or write,
//! the Sentinel's frame) is not fixed here.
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

// Tier, Service and the badges: in a file of their own, which a service
// with no heap (Display) includes alone.
include!("tiers.rs");
/// This runtime's tier. There is one runtime today, and it is the system's.
pub const TIER: Tier = Tier::Sys;

// (mod.rs checks the slots against the runtime's sys.rs: the services that
// read this file through contract.rs have no sys.rs.)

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

/// A request the runtime may send: a row of the table, by name. The fields
/// are private and the two makers are private, so the constants below are
/// all there are.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Req {
    op: Op,
    /// The request's `key` is `op.sel`, not the caller's.
    keyed: bool,
}
impl Req {
    const fn keyed(service: Service, code: u32, key: u32) -> Req {
        Req { op: Op { service, code, sel: key }, keyed: true }
    }
    const fn plain(service: Service, code: u32) -> Req {
        Req { op: Op { service, code, sel: 0 }, keyed: false }
    }
    pub const fn op(self) -> Op {
        self.op
    }
    /// The request's `op` word.
    pub const fn code(self) -> u32 {
        self.op.code
    }
    /// This request with `value`. Its key is its own, or 0 where it has none.
    #[inline(always)]
    pub fn of(self, value: u32) -> Call {
        Call { m: Message { op: self.op.code, key: self.op.sel, value, arg: 0, data: [0; 32], tail: [0; 8] }, req: self }
    }
    /// This request with the caller's `key` (a slot, a client, a hint): for
    /// the services that do not tell requests apart by it. A request that
    /// has its own key keeps it.
    #[inline(always)]
    pub fn with(self, key: u32, value: u32) -> Call {
        Call { m: Message { op: self.op.code, key: if self.keyed { self.op.sel } else { key }, value, arg: 0, data: [0; 32], tail: [0; 8] }, req: self }
    }
    /// This request with `m`'s payload. Whatever `m` says its `op` is (and
    /// its `key`, where this request has its own), what is sent is this request.
    #[inline(always)]
    pub fn over(self, mut m: Message) -> Call {
        m.op = self.op.code;
        if self.keyed {
            m.key = self.op.sel;
        }
        Call { m, req: self }
    }
}

/// A request ready to send: a `Req` and the message that says it. Made only
/// by a `Req`. The message is private: the payload can be read (a `Call`
/// reads as its `Message`) and set by the functions below, and the two
/// words that say which request it is cannot be changed after. The message
/// is held whole so that sending it copies nothing (the runtime is built
/// for size, and a copy there is a call).
#[derive(Clone, Copy)]
pub struct Call {
    m: Message,
    req: Req,
}
impl core::ops::Deref for Call {
    type Target = Message;
    #[inline(always)]
    fn deref(&self) -> &Message {
        &self.m
    }
}
impl Call {
    pub const fn req(&self) -> Req {
        self.req
    }
    /// The message as it is sent.
    #[inline(always)]
    pub const fn m(&self) -> Message {
        self.m
    }
    #[inline(always)]
    pub fn with_arg(mut self, arg: u32) -> Call {
        self.m.arg = arg;
        self
    }
    #[inline(always)]
    pub fn set_value(&mut self, value: u32) {
        self.m.value = value;
    }
    #[inline(always)]
    pub fn set_arg(&mut self, arg: u32) {
        self.m.arg = arg;
    }
    /// The payload's first 32 bytes, to fill.
    #[inline(always)]
    pub fn data_mut(&mut self) -> &mut [u8; 32] {
        &mut self.m.data
    }
    /// The payload's last 8 bytes, to fill.
    #[inline(always)]
    pub fn tail_mut(&mut self) -> &mut [u8; 8] {
        &mut self.m.tail
    }
    /// As `Message::put_text`.
    pub fn put_text(&mut self, bytes: &[u8]) {
        self.m.put_text(bytes);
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
// Which runtimes may send a request (docs/open-runtime-split.md):
// - Runtime: the system runtime's alone. The others ask it.
// - Display: drawing its own surfaces and its touches are every runtime's;
//   the lock, prompts, brightness, capture and the rest are the system's.
// - The process manager: its own slots are every runtime's; the pool and the
//   image at boot are the system's. (JIT memory is a protection, in ADD and
//   PROTECT's value: the process manager checks that, not this table.)
// - The Sentinel: every runtime asks about its own apps; only the system's
//   loads, records, forgets, exports and seals.
// - Files: its apps' files are every runtime's; the volume's loading,
//   write-back, sectors, updates and the app store are the system's.
// - Net: sockets and names are every runtime's; the VPN is the system's.
// - Bluetooth: HCI for OPEN_APP's `hci` apps; the rest is the system's.
impl Row {
    /// The system runtime's alone.
    const fn sys(r: Req) -> Row {
        Row { op: r.op, tiers: SYS }
    }
    /// Every runtime's.
    const fn all(r: Req) -> Row {
        Row { op: r.op, tiers: ALL }
    }
    /// The system's and OPEN_APP's, not OPEN_JIT's.
    const fn app(r: Req) -> Row {
        Row { op: r.op, tiers: SYS | APP }
    }
}

/// Runtime, the broker (mod.rs `request`, haptic.rs, location.rs, wifi.rs; data.rs on AArch32).
#[allow(dead_code)]
pub mod rt {
    use super::*;
    /// Its key, if any, is a hint about the wait, not a selector.
    pub const POLL: Req = Req::plain(Service::Runtime, crate::protocol::POLL);
    pub const GET_FOCUS: Req = Req::keyed(Service::Runtime, GET, FOCUS);
    pub const GET_INVENTORY: Req = Req::keyed(Service::Runtime, GET, INVENTORY);
    pub const GET_FILE_LIST: Req = Req::keyed(Service::Runtime, GET, FILE_LIST);
    pub const GET_APPSTORE: Req = Req::keyed(Service::Runtime, GET, APPSTORE);
    pub const EXECUTE_APPSTORE: Req = Req::keyed(Service::Runtime, EXECUTE, APPSTORE);
    pub const EXECUTE_OPEN: Req = Req::keyed(Service::Runtime, EXECUTE, OPEN);
    pub const EXECUTE_INSTALL: Req = Req::keyed(Service::Runtime, EXECUTE, INSTALL);
    pub const GET_POWER: Req = Req::keyed(Service::Runtime, GET, POWER);
    pub const EXECUTE_POWER: Req = Req::keyed(Service::Runtime, EXECUTE, POWER);
    pub const GET_POWER_KEY: Req = Req::keyed(Service::Runtime, GET, POWER_KEY);
    pub const GET_VOLUME: Req = Req::keyed(Service::Runtime, GET, VOLUME);
    pub const EXECUTE_VOLUME: Req = Req::keyed(Service::Runtime, EXECUTE, VOLUME);
    pub const GET_PLAYBACK: Req = Req::keyed(Service::Runtime, GET, PLAYBACK);
    pub const EXECUTE_PLAYBACK: Req = Req::keyed(Service::Runtime, EXECUTE, PLAYBACK);
    pub const GET_MICROPHONE: Req = Req::keyed(Service::Runtime, GET, MICROPHONE);
    pub const EXECUTE_MICROPHONE: Req = Req::keyed(Service::Runtime, EXECUTE, MICROPHONE);
    pub const GET_LOCATION_FIX: Req = Req::keyed(Service::Runtime, GET, LOCATION_FIX);
    pub const EXECUTE_RADIO: Req = Req::keyed(Service::Runtime, EXECUTE, RADIO);
    pub const EXECUTE_BLUETOOTH_POWER: Req = Req::keyed(Service::Runtime, EXECUTE, BLUETOOTH_POWER);
    pub const GET_SCAN: Req = Req::keyed(Service::Runtime, GET, SCAN);
    pub const GET_PROFILE: Req = Req::keyed(Service::Runtime, GET, PROFILE);
    pub const EXECUTE_PROFILE: Req = Req::keyed(Service::Runtime, EXECUTE, PROFILE);
    pub const EXECUTE_WIFI_SECRET: Req = Req::keyed(Service::Runtime, EXECUTE, WIFI_SECRET);
    pub const GET_CELLULAR: Req = Req::keyed(Service::Runtime, GET, CELLULAR);
    pub const EXECUTE_CELLULAR: Req = Req::keyed(Service::Runtime, EXECUTE, CELLULAR);
    pub(super) const ROWS: &[Row] = &[Row::sys(POLL), Row::sys(GET_FOCUS), Row::sys(GET_INVENTORY), Row::sys(GET_FILE_LIST), Row::sys(GET_APPSTORE), Row::sys(EXECUTE_APPSTORE), Row::sys(EXECUTE_OPEN), Row::sys(EXECUTE_INSTALL), Row::sys(GET_POWER), Row::sys(EXECUTE_POWER), Row::sys(GET_POWER_KEY), Row::sys(GET_VOLUME), Row::sys(EXECUTE_VOLUME), Row::sys(GET_PLAYBACK), Row::sys(EXECUTE_PLAYBACK), Row::sys(GET_MICROPHONE), Row::sys(EXECUTE_MICROPHONE), Row::sys(GET_LOCATION_FIX), Row::sys(EXECUTE_RADIO), Row::sys(EXECUTE_BLUETOOTH_POWER), Row::sys(GET_SCAN), Row::sys(GET_PROFILE), Row::sys(EXECUTE_PROFILE), Row::sys(EXECUTE_WIFI_SECRET), Row::sys(GET_CELLULAR), Row::sys(EXECUTE_CELLULAR)];
}
/// Display (trusted_ui.rs `call`, scanout.rs, touch.rs, device.rs, snapshot.rs).
#[allow(dead_code)]
pub mod display {
    use super::*;
    pub const EXECUTE_SCREEN_SYNC: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_SYNC);
    pub const EXECUTE_SCREEN_SHOW: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_SHOW);
    pub const EXECUTE_SCREEN_BACK: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_BACK);
    pub const EXECUTE_SCREEN_TOUCH: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_TOUCH);
    pub const EXECUTE_SCREEN_TOUCH_SLOTS: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_TOUCH_SLOTS);
    pub const EXECUTE_SCREEN_PASSCODE: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_PASSCODE);
    pub const EXECUTE_SCREEN_PROMPT: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_PROMPT);
    pub const EXECUTE_SCREEN_PROMPT_WHY: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_PROMPT_WHY);
    pub const EXECUTE_SCREEN_LOCK: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_LOCK);
    pub const EXECUTE_SCREEN_BRIGHTNESS: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_BRIGHTNESS);
    pub const EXECUTE_SCREEN_NIGHT: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_NIGHT);
    pub const EXECUTE_SCREEN_LIP: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_LIP);
    pub const EXECUTE_SCREEN_SHARE: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_SHARE);
    pub const EXECUTE_SCREEN_SNAPSHOT: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_SNAPSHOT);
    pub const EXECUTE_SCREEN_FP: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_FP);
    pub const EXECUTE_SCREEN_OS_BACK: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_OS_BACK);
    pub const EXECUTE_SCREEN_USB: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_USB);
    pub const EXECUTE_SCREEN_VAULT_QUERY: Req = Req::keyed(Service::Display, EXECUTE, SCREEN_VAULT_QUERY);
    pub const GET_SCREEN_APP_QUERY: Req = Req::keyed(Service::Display, GET, SCREEN_APP_QUERY);
    pub(super) const ROWS: &[Row] = &[Row::all(EXECUTE_SCREEN_SYNC), Row::all(EXECUTE_SCREEN_SHOW), Row::all(EXECUTE_SCREEN_BACK), Row::all(EXECUTE_SCREEN_TOUCH), Row::all(EXECUTE_SCREEN_TOUCH_SLOTS), Row::sys(EXECUTE_SCREEN_PASSCODE), Row::sys(EXECUTE_SCREEN_PROMPT), Row::sys(EXECUTE_SCREEN_PROMPT_WHY), Row::sys(EXECUTE_SCREEN_LOCK), Row::sys(EXECUTE_SCREEN_BRIGHTNESS), Row::sys(EXECUTE_SCREEN_NIGHT), Row::sys(EXECUTE_SCREEN_LIP), Row::sys(EXECUTE_SCREEN_SHARE), Row::sys(EXECUTE_SCREEN_SNAPSHOT), Row::sys(EXECUTE_SCREEN_FP), Row::sys(EXECUTE_SCREEN_OS_BACK), Row::sys(EXECUTE_SCREEN_USB), Row::sys(EXECUTE_SCREEN_VAULT_QUERY), Row::sys(GET_SCREEN_APP_QUERY)];
}
/// The process manager (memory.rs). `key` is the app's slot.
#[allow(dead_code)]
pub mod pm {
    use super::*;
    pub const BOOT: Req = Req::plain(Service::Procmgr, procmgr::BOOT);
    pub const IMAGE: Req = Req::plain(Service::Procmgr, procmgr::IMAGE);
    pub const SEAL: Req = Req::plain(Service::Procmgr, procmgr::SEAL);
    pub const NEW: Req = Req::plain(Service::Procmgr, procmgr::NEW);
    pub const DROP: Req = Req::plain(Service::Procmgr, procmgr::DROP);
    pub const DESTROY: Req = Req::plain(Service::Procmgr, procmgr::DESTROY);
    pub const THREAD: Req = Req::plain(Service::Procmgr, procmgr::THREAD);
    pub const STUB: Req = Req::plain(Service::Procmgr, procmgr::STUB);
    pub const FAULT: Req = Req::plain(Service::Procmgr, procmgr::FAULT);
    pub const HOLDS: Req = Req::plain(Service::Procmgr, procmgr::HOLDS);
    pub const READ: Req = Req::plain(Service::Procmgr, procmgr::READ);
    pub const WRITE: Req = Req::plain(Service::Procmgr, procmgr::WRITE);
    pub const POKE: Req = Req::plain(Service::Procmgr, procmgr::POKE);
    pub const READ_STRING: Req = Req::plain(Service::Procmgr, procmgr::READ_STRING);
    pub const ADD: Req = Req::plain(Service::Procmgr, procmgr::ADD);
    pub const REMOVE: Req = Req::plain(Service::Procmgr, procmgr::REMOVE);
    pub const PROTECT: Req = Req::plain(Service::Procmgr, procmgr::PROTECT);
    pub const BRK: Req = Req::plain(Service::Procmgr, procmgr::BRK);
    pub const SYNC_CODE: Req = Req::plain(Service::Procmgr, procmgr::SYNC_CODE);
    pub const FORK: Req = Req::plain(Service::Procmgr, procmgr::FORK);
    pub const JOIN: Req = Req::plain(Service::Procmgr, procmgr::JOIN);
    pub const LOAD: Req = Req::plain(Service::Procmgr, procmgr::LOAD);
    pub const GATE64: Req = Req::plain(Service::Procmgr, procmgr::GATE64);
    pub const RESOLVE: Req = Req::plain(Service::Procmgr, procmgr::RESOLVE);
    pub const SURFACE: Req = Req::plain(Service::Procmgr, procmgr::SURFACE);
    pub const MAP: Req = Req::plain(Service::Procmgr, procmgr::MAP);
    pub const SURFACE_MAP: Req = Req::plain(Service::Procmgr, procmgr::SURFACE_MAP);
    pub const SURFACE_TRIM: Req = Req::plain(Service::Procmgr, procmgr::SURFACE_TRIM);
    pub const SURFACE_PREWARM: Req = Req::plain(Service::Procmgr, procmgr::SURFACE_PREWARM);
    pub const REGIONS: Req = Req::plain(Service::Procmgr, procmgr::REGIONS);
    pub const ADD_CODE: Req = Req::plain(Service::Procmgr, procmgr::ADD_CODE);
    pub const POKE_CODE: Req = Req::plain(Service::Procmgr, procmgr::POKE_CODE);
    pub const CLOCK64: Req = Req::plain(Service::Procmgr, procmgr::CLOCK64);
    pub const SHM_NEW: Req = Req::plain(Service::Procmgr, procmgr::SHM_NEW);
    pub const SHM_SIZE: Req = Req::plain(Service::Procmgr, procmgr::SHM_SIZE);
    pub const SHM_READ: Req = Req::plain(Service::Procmgr, procmgr::SHM_READ);
    pub const SHM_WRITE: Req = Req::plain(Service::Procmgr, procmgr::SHM_WRITE);
    pub const SHM_MAP: Req = Req::plain(Service::Procmgr, procmgr::SHM_MAP);
    pub const SHM_FREE: Req = Req::plain(Service::Procmgr, procmgr::SHM_FREE);
    pub const FILE_NEW: Req = Req::plain(Service::Procmgr, procmgr::FILE_NEW);
    pub const FILE_FILL: Req = Req::plain(Service::Procmgr, procmgr::FILE_FILL);
    pub const FILE_MAP: Req = Req::plain(Service::Procmgr, procmgr::FILE_MAP);
    pub const FILE_READ: Req = Req::plain(Service::Procmgr, procmgr::FILE_READ);
    pub const DISCARD: Req = Req::plain(Service::Procmgr, procmgr::DISCARD);
    pub(super) const ROWS: &[Row] = &[Row::sys(BOOT), Row::sys(IMAGE), Row::sys(SEAL), Row::all(NEW), Row::all(DROP), Row::all(DESTROY), Row::all(THREAD), Row::all(STUB), Row::all(FAULT), Row::all(HOLDS), Row::all(READ), Row::all(WRITE), Row::all(POKE), Row::all(READ_STRING), Row::all(ADD), Row::all(REMOVE), Row::all(PROTECT), Row::all(BRK), Row::all(SYNC_CODE), Row::all(FORK), Row::all(JOIN), Row::all(LOAD), Row::all(GATE64), Row::all(RESOLVE), Row::all(SURFACE), Row::all(MAP), Row::all(SURFACE_MAP), Row::all(SURFACE_TRIM), Row::all(SURFACE_PREWARM), Row::all(REGIONS), Row::all(ADD_CODE), Row::all(POKE_CODE), Row::all(CLOCK64), Row::all(SHM_NEW), Row::all(SHM_SIZE), Row::all(SHM_READ), Row::all(SHM_WRITE), Row::all(SHM_MAP), Row::all(SHM_FREE), Row::all(FILE_NEW), Row::all(FILE_FILL), Row::all(FILE_MAP), Row::all(FILE_READ), Row::all(DISCARD)];
}
/// The Sentinel (policy.rs). One message carries every question; the
/// question itself is in the frame (system/sentinel/common.rs OP_*), and
/// the rows after the carrier's list those.
#[allow(dead_code)]
pub mod ask {
    use super::*;
    pub const CARRIER: Req = Req::keyed(Service::Sentinel, EXECUTE, sentinel::REQ_MAGIC);
    pub(super) const ROWS: &[Row] = &[
        Row::all(CARRIER),
        Row { op: Op::sentinel(sentinel::OP_ASK), tiers: ALL },
        Row { op: Op::sentinel(sentinel::OP_PATH), tiers: ALL },
        Row { op: Op::sentinel(sentinel::OP_DEVICE), tiers: ALL },
        Row { op: Op::sentinel(sentinel::OP_SYS), tiers: ALL },
        Row { op: Op::sentinel(sentinel::OP_EXEC), tiers: ALL },
        Row { op: Op::sentinel(sentinel::OP_LOAD), tiers: SYS },
        Row { op: Op::sentinel(sentinel::OP_RECORD), tiers: SYS },
        Row { op: Op::sentinel(sentinel::OP_FORGET), tiers: SYS },
        Row { op: Op::sentinel(sentinel::OP_EXPORT), tiers: SYS },
        Row { op: Op::sentinel(sentinel::OP_SEAL), tiers: SYS },
        Row { op: Op::sentinel(sentinel::OP_UNSEAL), tiers: SYS },
        Row { op: Op::sentinel(sentinel::OP_SCORE), tiers: ALL },
    ];
}
/// The GPU service (gpu.rs, gpu_generation.rs). `key` is the client.
#[allow(dead_code)]
pub mod gfx {
    use super::*;
    pub const OP_GET_PARAM: Req = Req::plain(Service::Gpu, gpu::OP_GET_PARAM);
    pub const OP_STAGE_SURFACE: Req = Req::plain(Service::Gpu, gpu::OP_STAGE_SURFACE);
    pub const OP_MOTION_COMPOSIT: Req = Req::plain(Service::Gpu, gpu::OP_MOTION_COMPOSIT);
    pub const OP_3D_GET_CAPS: Req = Req::plain(Service::Gpu, gpu::OP_3D_GET_CAPS);
    pub const OP_3D_CREATE_BUF: Req = Req::plain(Service::Gpu, gpu::OP_3D_CREATE_BUF);
    pub const OP_3D_UPLOAD_BUF: Req = Req::plain(Service::Gpu, gpu::OP_3D_UPLOAD_BUF);
    pub const OP_3D_CREATE_TEX: Req = Req::plain(Service::Gpu, gpu::OP_3D_CREATE_TEX);
    pub const OP_3D_UPLOAD_TEX: Req = Req::plain(Service::Gpu, gpu::OP_3D_UPLOAD_TEX);
    pub const OP_3D_CREATE_TARGET: Req = Req::plain(Service::Gpu, gpu::OP_3D_CREATE_TARGET);
    pub const OP_3D_SUBMIT_PASS: Req = Req::plain(Service::Gpu, gpu::OP_3D_SUBMIT_PASS);
    pub const OP_3D_PRESENT_TARGET: Req = Req::plain(Service::Gpu, gpu::OP_3D_PRESENT_TARGET);
    pub const OP_3D_DESTROY_HANDLE: Req = Req::plain(Service::Gpu, gpu::OP_3D_DESTROY_HANDLE);
    pub const OP_3D_DESTROY_CLIENT: Req = Req::plain(Service::Gpu, gpu::OP_3D_DESTROY_CLIENT);
    pub const OP_3D_GET_STATS: Req = Req::plain(Service::Gpu, gpu::OP_3D_GET_STATS);
    #[cfg(fogona_vulkan)] pub const OP_VK_PLAY: Req = Req::plain(Service::Gpu, gpu::OP_VK_PLAY);
    #[cfg(fogona_vulkan)] pub const OP_VK_LOAD_PROGRAM: Req = Req::plain(Service::Gpu, gpu::OP_VK_LOAD_PROGRAM);
    #[cfg(fogona_vulkan)] pub const OP_VK_MESH_DATA: Req = Req::plain(Service::Gpu, gpu::OP_VK_MESH_DATA);
    #[cfg(fogona_vulkan)] pub const OP_VK_POLL: Req = Req::plain(Service::Gpu, gpu::OP_VK_POLL);
    #[cfg(fogona_vulkan)] pub const OP_VK_RECALL: Req = Req::plain(Service::Gpu, gpu::OP_VK_RECALL);
    #[cfg(fogona_vulkan)] pub const OP_VK_PAIR_KEY: Req = Req::plain(Service::Gpu, gpu::OP_VK_PAIR_KEY);
    pub const OP_VK_SHOWN: Req = Req::plain(Service::Gpu, gpu::OP_VK_SHOWN);
    pub(super) const ROWS: &[Row] = &[Row::all(OP_GET_PARAM), Row::all(OP_STAGE_SURFACE), Row::all(OP_MOTION_COMPOSIT), Row::all(OP_3D_GET_CAPS), Row::all(OP_3D_CREATE_BUF), Row::all(OP_3D_UPLOAD_BUF), Row::all(OP_3D_CREATE_TEX), Row::all(OP_3D_UPLOAD_TEX), Row::all(OP_3D_CREATE_TARGET), Row::all(OP_3D_SUBMIT_PASS), Row::all(OP_3D_PRESENT_TARGET), Row::all(OP_3D_DESTROY_HANDLE), Row::all(OP_3D_DESTROY_CLIENT), Row::all(OP_3D_GET_STATS), #[cfg(fogona_vulkan)] Row::all(OP_VK_PLAY), #[cfg(fogona_vulkan)] Row::all(OP_VK_LOAD_PROGRAM), #[cfg(fogona_vulkan)] Row::all(OP_VK_MESH_DATA), #[cfg(fogona_vulkan)] Row::all(OP_VK_POLL), #[cfg(fogona_vulkan)] Row::all(OP_VK_RECALL), #[cfg(fogona_vulkan)] Row::sys(OP_VK_PAIR_KEY), Row::all(OP_VK_SHOWN)];
}
/// The file bridge (datalink.rs). HSEND, RELAY, SECTORS and UPDATE carry an inner operation, not told apart here.
#[allow(dead_code)]
pub mod file {
    use super::*;
    pub const LOAD: Req = Req::plain(Service::Files, files::LOAD);
    pub const PASS: Req = Req::plain(Service::Files, files::PASS);
    pub const SYNC: Req = Req::plain(Service::Files, files::SYNC);
    pub const FSYNC: Req = Req::plain(Service::Files, files::FSYNC);
    pub const ANSWER: Req = Req::plain(Service::Files, files::ANSWER);
    pub const STAT: Req = Req::plain(Service::Files, files::STAT);
    pub const READ: Req = Req::plain(Service::Files, files::READ);
    pub const CREATE: Req = Req::plain(Service::Files, files::CREATE);
    pub const WRITE: Req = Req::plain(Service::Files, files::WRITE);
    pub const RESIZE: Req = Req::plain(Service::Files, files::RESIZE);
    pub const MKDIR: Req = Req::plain(Service::Files, files::MKDIR);
    pub const UNLINK: Req = Req::plain(Service::Files, files::UNLINK);
    pub const RENAME: Req = Req::plain(Service::Files, files::RENAME);
    pub const LIST: Req = Req::plain(Service::Files, files::LIST);
    pub const STORED: Req = Req::plain(Service::Files, files::STORED);
    pub const REPLACE: Req = Req::plain(Service::Files, files::REPLACE);
    pub const OPEN: Req = Req::plain(Service::Files, files::OPEN);
    pub const HREAD: Req = Req::plain(Service::Files, files::HREAD);
    pub const HWRITE: Req = Req::plain(Service::Files, files::HWRITE);
    pub const HRESIZE: Req = Req::plain(Service::Files, files::HRESIZE);
    pub const HSTAT: Req = Req::plain(Service::Files, files::HSTAT);
    pub const HCLOSE: Req = Req::plain(Service::Files, files::HCLOSE);
    pub const HSEND: Req = Req::plain(Service::Files, files::HSEND);
    pub const HTAKE: Req = Req::plain(Service::Files, files::HTAKE);
    pub const STATFS: Req = Req::plain(Service::Files, files::STATFS);
    pub const RELAY: Req = Req::plain(Service::Files, files::RELAY);
    pub const SECTORS: Req = Req::plain(Service::Files, files::SECTORS);
    pub const UPDATE: Req = Req::plain(Service::Files, files::UPDATE);
    pub const SECTORS_SEND: Req = Req::plain(Service::Files, files::SECTORS_SEND);
    pub const SECTORS_TAKE: Req = Req::plain(Service::Files, files::SECTORS_TAKE);
    pub const NOTES: Req = Req::plain(Service::Files, files::NOTES);
    pub const PROBE_FAULT: Req = Req::plain(Service::Files, files::PROBE_FAULT);
    pub(super) const ROWS: &[Row] = &[Row::sys(LOAD), Row::sys(PASS), Row::sys(SYNC), Row::all(FSYNC), Row::all(ANSWER), Row::all(STAT), Row::all(READ), Row::all(CREATE), Row::all(WRITE), Row::all(RESIZE), Row::all(MKDIR), Row::all(UNLINK), Row::all(RENAME), Row::all(LIST), Row::sys(STORED), Row::all(REPLACE), Row::all(OPEN), Row::all(HREAD), Row::all(HWRITE), Row::all(HRESIZE), Row::all(HSTAT), Row::all(HCLOSE), Row::all(HSEND), Row::all(HTAKE), Row::all(STATFS), Row::sys(RELAY), Row::sys(SECTORS), Row::sys(UPDATE), Row::sys(SECTORS_SEND), Row::sys(SECTORS_TAKE), Row::sys(NOTES), Row::sys(PROBE_FAULT)];
}
/// The net bridge (netlink.rs).
#[allow(dead_code)]
pub mod sock {
    use super::*;
    pub const ONLINE: Req = Req::plain(Service::Net, net::ONLINE);
    pub const OPEN: Req = Req::plain(Service::Net, net::OPEN);
    pub const STATUS: Req = Req::plain(Service::Net, net::STATUS);
    pub const SEND: Req = Req::plain(Service::Net, net::SEND);
    pub const RECV: Req = Req::plain(Service::Net, net::RECV);
    pub const SEND_DATAGRAM: Req = Req::plain(Service::Net, net::SEND_DATAGRAM);
    pub const RECV_DATAGRAM: Req = Req::plain(Service::Net, net::RECV_DATAGRAM);
    pub const SHUTDOWN: Req = Req::plain(Service::Net, net::SHUTDOWN);
    pub const CLOSE: Req = Req::plain(Service::Net, net::CLOSE);
    pub const TICK: Req = Req::plain(Service::Net, net::TICK);
    pub const DNS: Req = Req::plain(Service::Net, net::DNS);
    pub const RESOLVE: Req = Req::plain(Service::Net, net::RESOLVE);
    pub const HOST_OF: Req = Req::plain(Service::Net, net::HOST_OF);
    pub const FORGET: Req = Req::plain(Service::Net, net::FORGET);
    pub const RELEASE: Req = Req::plain(Service::Net, net::RELEASE);
    pub const VPN_OPEN: Req = Req::plain(Service::Net, net::VPN_OPEN);
    pub const VPN_WRITE: Req = Req::plain(Service::Net, net::VPN_WRITE);
    pub const VPN_READ: Req = Req::plain(Service::Net, net::VPN_READ);
    pub const VPN_POLL: Req = Req::plain(Service::Net, net::VPN_POLL);
    pub const VPN_CLOSE: Req = Req::plain(Service::Net, net::VPN_CLOSE);
    pub const VPN_STATUS: Req = Req::plain(Service::Net, net::VPN_STATUS);
    pub const VPN_STOP: Req = Req::plain(Service::Net, net::VPN_STOP);
    pub const VPN_RELEASE: Req = Req::plain(Service::Net, net::VPN_RELEASE);
    pub const PROBE_FAULT: Req = Req::plain(Service::Net, net::PROBE_FAULT);
    pub(super) const ROWS: &[Row] = &[Row::all(ONLINE), Row::all(OPEN), Row::all(STATUS), Row::all(SEND), Row::all(RECV), Row::all(SEND_DATAGRAM), Row::all(RECV_DATAGRAM), Row::all(SHUTDOWN), Row::all(CLOSE), Row::all(TICK), Row::all(DNS), Row::all(RESOLVE), Row::all(HOST_OF), Row::all(FORGET), Row::all(RELEASE), Row::sys(VPN_OPEN), Row::sys(VPN_WRITE), Row::sys(VPN_READ), Row::sys(VPN_POLL), Row::sys(VPN_CLOSE), Row::sys(VPN_STATUS), Row::sys(VPN_STOP), Row::sys(VPN_RELEASE), Row::sys(PROBE_FAULT)];
}
/// The Bluetooth service (btremote.rs).
#[allow(dead_code)]
pub mod bt {
    use super::*;
    pub const STATUS: Req = Req::plain(Service::Bluetooth, bluetooth::STATUS);
    pub const HCI_OPEN: Req = Req::plain(Service::Bluetooth, bluetooth::HCI_OPEN);
    pub const HCI_CLOSE: Req = Req::plain(Service::Bluetooth, bluetooth::HCI_CLOSE);
    pub const HCI_SEND: Req = Req::plain(Service::Bluetooth, bluetooth::HCI_SEND);
    pub const HCI_TAKE: Req = Req::plain(Service::Bluetooth, bluetooth::HCI_TAKE);
    pub const HCI_POLL: Req = Req::plain(Service::Bluetooth, bluetooth::HCI_POLL);
    pub const BT_OPEN: Req = Req::plain(Service::Bluetooth, bluetooth::BT_OPEN);
    pub const BT_CLOSE: Req = Req::plain(Service::Bluetooth, bluetooth::BT_CLOSE);
    pub const BT_WRITE: Req = Req::plain(Service::Bluetooth, bluetooth::BT_WRITE);
    pub const BT_READ: Req = Req::plain(Service::Bluetooth, bluetooth::BT_READ);
    pub const BT_POLL: Req = Req::plain(Service::Bluetooth, bluetooth::BT_POLL);
    pub const USB: Req = Req::plain(Service::Bluetooth, bluetooth::USB);
    pub const TICK: Req = Req::plain(Service::Bluetooth, bluetooth::TICK);
    pub const STORE_GIVE: Req = Req::plain(Service::Bluetooth, bluetooth::STORE_GIVE);
    pub const STORE_TAKE: Req = Req::plain(Service::Bluetooth, bluetooth::STORE_TAKE);
    pub const PROBE_FAULT: Req = Req::plain(Service::Bluetooth, bluetooth::PROBE_FAULT);
    pub(super) const ROWS: &[Row] = &[Row::sys(STATUS), Row::app(HCI_OPEN), Row::app(HCI_CLOSE), Row::app(HCI_SEND), Row::app(HCI_TAKE), Row::app(HCI_POLL), Row::sys(BT_OPEN), Row::sys(BT_CLOSE), Row::sys(BT_WRITE), Row::sys(BT_READ), Row::sys(BT_POLL), Row::sys(USB), Row::sys(TICK), Row::sys(STORE_GIVE), Row::sys(STORE_TAKE), Row::sys(PROBE_FAULT)];
}

const PARTS: &[&[Row]] = &[rt::ROWS, display::ROWS, pm::ROWS, ask::ROWS, gfx::ROWS, file::ROWS, sock::ROWS, bt::ROWS];
const ROWS: usize = {
    let (mut n, mut i) = (0, 0);
    while i < PARTS.len() {
        n += PARTS[i].len();
        i += 1;
    }
    n
};
const JOINED: [Row; ROWS] = {
    let mut all = [Row { op: Op { service: Service::Runtime, code: 0, sel: 0 }, tiers: 0 }; ROWS];
    let (mut n, mut i) = (0, 0);
    while i < PARTS.len() {
        let mut j = 0;
        while j < PARTS[i].len() {
            all[n] = PARTS[i][j];
            n += 1;
            j += 1;
        }
        i += 1;
    }
    all
};
/// Every operation the runtime sends: the constants above, as rows. A new
/// request needs a new constant, which is its row.
pub const TABLE: &[Row] = &JOINED;

/// Is `op` a row of the table, for tier `t`? (Tests and proofs: the phone
/// asks nothing.)
pub const fn allows(t: Tier, op: Op) -> bool {
    let mut i = 0;
    while i < TABLE.len() {
        if TABLE[i].op.same(op) && TABLE[i].tiers & t as u8 != 0 {
            return true;
        }
        i += 1;
    }
    false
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
/// What a service answers: `allows` over `op`'s service's rows alone for the
/// other runtimes, and anything for the system runtime (a service refuses it
/// nothing, listed or not).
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

/// What a caller gets for a request that was not sent, in the form the
/// service itself would refuse it: an error number from the four that answer
/// with one, DENIED from the others. (The Sentinel's callers get no answer.)
pub fn refused(s: Service) -> Message {
    match s {
        Service::Procmgr | Service::Files | Service::Net | Service::Bluetooth => Message::error(errno::EACCES as u32),
        Service::Runtime | Service::Display | Service::Sentinel | Service::Gpu => Message::error(DENIED),
    }
}

/// Host tests only: the request of `s` that `m` is, if the table lists it.
/// A test that writes a message by hand gets its name this way; a message
/// no row lists gets none.
#[cfg(not(target_os = "none"))]
pub fn named(s: Service, m: &Message) -> Option<Req> {
    let op = Op::of(s, m);
    let keyed = matches!(s, Service::Runtime | Service::Display | Service::Sentinel) && !(matches!(s, Service::Runtime) && m.op == POLL);
    // A question to the Sentinel is a row too, but a frame byte, not a message.
    let frame = matches!(s, Service::Sentinel) && m.key != sentinel::REQ_MAGIC;
    (allows(TIER, op) && !frame).then_some(Req { op, keyed })
}

/// The call itself.
#[inline(always)]
pub fn call(c: Call) -> Message {
    c.m.call(c.req.op.service.slot())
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
            assert!(allows(Tier::Sys, r.op));
            assert_eq!(allows(Tier::App, r.op), r.tiers & APP != 0);
            assert_eq!(allows(Tier::Jit, r.op), r.tiers & JIT != 0);
            // OPEN_JIT is given nothing OPEN_APP is not.
            assert!(r.tiers & JIT == 0 || r.tiers & APP != 0);
        }
        // What the table misses no tier may send: the runtime has no name for it.
        assert!(!allows(Tier::Sys, Op { service: Service::Gpu, code: 0xffff, sel: 0 }));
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
        assert!(allows(Tier::Sys, Op::of(Service::Sentinel, &Message::new(EXECUTE, sentinel::REQ_MAGIC, 1))));
        assert!(allows(Tier::Sys, Op::sentinel(sentinel::OP_SCORE)));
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
                    for t in [Tier::App, Tier::Jit] {
                        assert_eq!(allows_here(t, op), allows(t, op));
                    }
                    // A service refuses the system runtime nothing.
                    assert!(allows_here(Tier::Sys, op));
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

    #[test]
    fn a_call_is_its_request_whatever_the_message_said() {
        let c = display::EXECUTE_SCREEN_SHOW.over(Message::new(GET, SCREEN_LOCK, 7));
        assert!((c.m().op, c.m().key, c.m().value) == (EXECUTE, SCREEN_SHOW, 7));
        assert!(Op::of(Service::Display, &c.m()).same(display::EXECUTE_SCREEN_SHOW.op()));
        // Where the key is the caller's, it is kept, and the op is not.
        let c = pm::FAULT.over(Message::new(procmgr::DESTROY, 3, 0));
        assert!((c.m().op, c.m().key) == (procmgr::FAULT, 3));
        let c = rt::POLL.with(PROFILE, 9);
        assert!(Op::of(Service::Runtime, &c.m()).same(rt::POLL.op()) && c.m().key == PROFILE);
        assert!(allows(Tier::Sys, Op::of(Service::Sentinel, &ask::CARRIER.of(1).m())));
        assert!(allows(Tier::Sys, Op::sentinel(sentinel::OP_SCORE)));
    }
}
