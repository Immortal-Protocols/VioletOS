//! What the runtime keeps: its apps, their threads and what each waits for.
//!
//! Only the types and what can be asked of them without hardware. Boot, the
//! serve loop, the log page and every `impl Runtime` stay in mod.rs, which
//! re-exports all of this, so the names are where they were.
use super::device::OpenFile;
use super::memory::Pool;
use super::pool::Kernel;
use super::procmgr::Space;
use super::shield::ShieldPolicy;
use super::signal::Info;
use super::{
    abi, app_api, appstore, device, diary, entropy, frames, guard, hotswap, lifecycle, location, loopback, manifest,
    mapsync, meter, net, night, overlay, policy, power, scanout, sentinel, shm, signal, small, snapshot, sort, sysui,
    syscall, tmpquota, touch, twin, vma, waitset, wifi, Files, MAX_APPS,
};
#[cfg(fogona_vulkan)]
use super::gpu;
#[cfg(usb_coherent_shot)]
use super::usb_shot_frame;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

/// `wake`'s result for a thread in Wait::Page: an empty answer to its
/// fault (no system call result is this).
pub const PAGE_RESUME: i32 = i32::MIN;
/// The Home app: started at boot and shown whenever no other app is in front.
pub const HOME_APP: &str = "/apps/home";
/// The built-in Store app, allowed to update/uninstall Store-installed apps.
pub const STORE_APP: &str = "/apps/store";

#[derive(Clone)]
/// (Every app address a wait keeps is whole: vma::Va.)
pub enum Wait {
    Futex { app: usize, addr: vma::Va },
    Sleep,
    Poll { fds: Vec<(i32, i16)>, ptr: vma::Va, time64: bool },
    Epoll { epfd: i32, events: vma::Va, max: u32 },
    Read { fd: i32, buf: vma::Va, len: u32 },
    /// recvfrom/recvmsg: a read whose source address goes to `name`
    /// (`name_len`: the address of its length).
    RecvFrom { fd: i32, buf: vma::Va, len: u32, name: vma::Va, name_len: vma::Va, flags: u32 },
    /// A record operation retries whole, never one vector at a time.
    PacketVectors { fd: i32, carrier: alloc::rc::Weak<RefCell<device::OpenFile>>, vectors: vma::Va, count: u32, send: bool },
    PacketMessage { fd: i32, carrier: alloc::rc::Weak<RefCell<device::OpenFile>>, msg: vma::Va, flags: u32, send: bool },
    /// recvmsg: run again whole when bytes come, so the descriptors queued
    /// with them and msg_controllen are answered too (sockets.rs `message_call`).
    RecvMsg { fd: i32, msg: vma::Va, flags: u32 },
    /// A blocking accept/accept4 on a listening socket (sockets.rs).
    Accept { fd: i32, addr: vma::Va, len: vma::Va, flags: u32 },
    /// A blocking write to /dev/violet/audio waiting for room in the ring.
    Audio { fd: i32, buf: vma::Va, len: u32 },
    /// A blocking connect, or a send waiting for room in the socket's ring.
    Connect { fd: i32 },
    Send { fd: i32, buf: vma::Va, len: u32 },
    SendMsg {
        fd: i32,
        carrier: alloc::rc::Weak<RefCell<device::OpenFile>>,
        buf: vma::Va,
        len: u32,
        rights: Vec<FileRef>,
    },
    /// Held by a Violet Shield freeze; answered with EACCES when the app thaws.
    Frozen,
    /// A call that finished while its app was frozen (lifecycle or Shield):
    /// answered with `result` once the app runs again (`wake`).
    Held { result: i32 },
    /// fsync, fdatasync or sync: until the write-back has its scope on the
    /// volume and committed (data.rs `fsync`), which the loop carries on
    /// between other calls.
    Sync { id: u32 },
    /// A read or write of an open /data file that Storage works on while
    /// the loop serves other calls (AArch64: datalink.rs `submit`, job
    /// `job`). `buf`: where a read's bytes go; `moves`: the descriptor's
    /// offset follows (not pread or pwrite).
    File { job: u32, fd: i32, buf: vma::Va, moves: bool },
    /// A present waiting for the panel to scan past its rows (scanout.rs);
    /// answers the write with `result`.
    Present { result: i32 },
    /// SCREEN_IOC_WAIT_VSYNC: until a frame after `after` starts; VsyncInfo to `ptr`.
    /// When `hold_motion` is true (off-screen GPU present), hold while foreground is
    /// hidden by a shell motion and wake immediately once the motion ends.
    Vsync { after: u64, ptr: vma::Va, hold_motion: bool },
    /// An open or socket that needs the user's answer to the consent prompt
    /// up for it (trusted_ui.rs `pending`): run again once it is answered
    /// or withdrawn, when policy has the answer.
    Consent { cap: policy::Cap },
    /// sched_yield: answered 0 at the end of this pass of the serve loop,
    /// after every call already waiting for it (at once when there are
    /// none), never interrupted. A thread spinning on it waits its turn
    /// instead of taking one round trip of the loop after another.
    Yield,
    /// A page fault waiting for its page's fill, which Storage reads while
    /// the loop serves on (memory.rs pagein.rs): answered (`PAGE_RESUME`)
    /// when it lands or fails, and the thread faults again. Never
    /// interrupted, never timed out.
    Page,
    /// The 0x8a ioctl whose draw is on the GPU: `gpu_tick` answers it, and
    /// writes the fence and pixel into the structure at `ptr`. Never interrupted.
    #[cfg(fogona_vulkan)]
    GpuDraw { token: u64, ptr: vma::Va },
    /// Another GPU ioctl made meanwhile: nothing of it was done. `gpu_turns`
    /// makes it once the GPU is free, the lowest `order` first. (The client,
    /// not its descriptor: a vfork child has those only while it calls.)
    #[cfg(fogona_vulkan)]
    GpuTurn { order: u64, client: Rc<RefCell<gpu::GpuClient>>, cmd: u32, ptr: vma::Va },
    /// For a signal or a child (Thread.sig.waiting says which: pause,
    /// sigsuspend, sigtimedwait, wait4, a vfork parent); only syscall.rs
    /// wakes it. A timeout (sigtimedwait) answers EAGAIN.
    Signal,
}

impl Wait {
    /// A wait for the GPU, which no signal ends.
    pub(super) fn on_gpu(&self) -> bool {
        #[cfg(fogona_vulkan)]
        return matches!(self, Wait::GpuDraw { .. } | Wait::GpuTurn { .. });
        #[cfg(not(fogona_vulkan))]
        false
    }
}

/// The outcome of the Shield check at the choke point.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Allow,
    Deny,
    /// The app was frozen; the calling thread waits until it thaws.
    Frozen,
    /// The app was ended.
    Killed,
}

pub struct Frozen {
    pub until_ns: u64,
    pub shield_id: u32,
    /// Threads this freeze suspended (the rest were already blocked in a call).
    pub suspended: Vec<usize>,
}

/// Bytes an app has sent on a connection, reported as SOCK_TX.
pub struct TxStat {
    pub pid: u32,
    pub index: usize,
    pub host: String,
    pub port: u16,
    pub pending: u32,
    pub reported: u64,
    pub last_ns: u64,
}

pub struct Thread {
    #[cfg(all(fogona_board, target_arch = "aarch64"))]
    pub(super) voice_core: Option<u32>,
    pub tid: u32,
    pub tcb: u32,
    pub reply: Option<u32>,
    pub wait: Option<Wait>,
    pub deadline: Option<u64>,
    /// The fault message to answer with when it wakes: r0..r7 and FaultIP.
    pub saved: [u32; 9],
    /// set_tid_address / CLONE_CHILD_CLEARTID: an app address, or 0.
    pub clear_tid: vma::Va,
    pub alive: bool,
    pub slot: u32,
    /// Its scheduling context (MCS), or 0.
    pub sc: u32,
    /// Its signal mask, pending signals and alternate stack (signal.rs).
    pub sig: signal::Thread<syscall::Vfork>,
}

pub type FileRef = Rc<RefCell<device::OpenFile>>;
/// A MAP_SHARED mapping of a /data file Storage holds open (AArch64;
/// mapsync.rs has the rules). The description stays open with it, as a
/// mapping outlives close().
#[derive(Clone)]
pub struct SharedFile {
    pub map: mapsync::Map,
    pub file: FileRef,
}

pub struct App {
    /// Started behind Home so that its first open is as quick as the next (`warm_tick`), and
    /// not yet opened: Home does not count it as running.
    pub warm: bool,
    pub pid: u32,
    pub name: String,
    pub path: String,
    pub space: Space,
    pub cnode: u32,
    pub threads: Vec<Thread>,
    pub fds: Vec<Option<FileRef>>,
    /// Its shared mappings of /data files (`SharedFile`).
    pub shared_files: Vec<SharedFile>,
    pub cwd: String,
    pub events: alloc::collections::VecDeque<abi::InputEvent>,
    pub surface: Option<device::Surface>,
    /// True once the app has presented a 3D frame via `/dev/violet/gpu`.
    pub gpu_has_frame: bool,
    pub exit_code: Option<i32>,
    /// SHA-256 of the program file (the script, for interpreted programs).
    pub digest: [u8; 32],
    pub diagnostic: sysui::incident::Program,
    /// Not part of the boot image (written or pushed since boot).
    pub new_hash: bool,
    /// Violet Shield: the app this program belongs to (shield.rs `owner_of`).
    pub owner: String,
    pub frozen: Option<Frozen>,
    /// When it was last in front (ns), to close the least recently used first.
    pub used_ns: u64,
    /// Foreground, visible, cached or frozen (lifecycle.rs).
    pub life: lifecycle::Life,
    /// Signal actions, the parent and children, timers (signal.rs).
    pub sig: signal::Proc<syscall::CloseOnExec>,
    /// Opted into multi-touch slot events (`MT_DOWN`/`MOVE`/`UP`) via /dev/violet/sys.
    pub multitouch: bool,
    /// It gave up everything but its memory and its first three descriptors (confine.rs).
    pub confined: bool,
}

pub struct Runtime {
    pub(super) incidents: sysui::incident::Book,
    pub k: Kernel,
    pub pool: Pool,
    pub fs: Files,
    /// Installed apps kept on disk (appstore.rs).
    pub store: appstore::Store,
    pub diary: diary::Diary,
    pub apps: [Option<App>; MAX_APPS],
    pub(super) untypeds: Vec<u32>,
    /// The capability policy: the image's manifests and the user's answers (manifest.rs).
    pub book: manifest::Book,
    /// What each app keeps in /tmp.
    pub tmp: tmpquota::Quota,
    /// Runtime has put this process in front.
    pub focused: bool,
    /// The app on screen while focused; None shows the app list.
    pub foreground: Option<usize>,
    /// The running Home app, if /apps/home exists.
    pub home: Option<usize>,
    pub(super) home_tried: bool,
    pub shell: device::Shell,
    pub(super) next_pid: u32,
    /// The random generator behind getrandom, AT_RANDOM and app layouts.
    pub entropy: entropy::Drbg,
    pub(super) contact: Option<u32>,
    pub(super) last_poll: u64,
    /// Loop statistics, logged every 30 s while apps run.
    pub stats: Stats,
    /// The loop's costs since the last `loop` command (meter.rs).
    pub meter: meter::Meter,
    /// Which waiting threads a pass looks at (waitset.rs).
    pub waits: waitset::WaitSet,
    /// The apps frozen when the waits were last looked at (a change looks at all of them).
    pub(super) frozen_seen: u32,
    pub(super) usb_serial: u32,
    #[cfg(usb_coherent_shot)]
    pub(super) usb_frame: usb_shot_frame::Frame,
    #[cfg(all(qemu_board, target_arch = "aarch64"))]
    pub(super) resume_gen: u32,
    /// Audio is installed, so its PCM ring is mapped at 0x09100000.
    pub audio: bool,
    /// The Camera service's page and frames are mapped.
    pub camera: bool,
    /// The isolated Fingerprint service's state/command pages are mapped.
    pub fp: bool,
    pub(super) fp_touch_seen: u32,
    pub net: net::Net,
    pub shield: ShieldPolicy,
    pub scorer: guard::ScoreLink,
    pub sentinel: sentinel::Sentinel,
    pub last_touch_ns: u64,
    /// When `warm_tick` looks next, and the apps it could not start.
    pub(super) warm_next: u64,
    pub(super) warm_failed: Vec<String>,
    /// When the last USB install block was taken (`usb_installs`): the
    /// runtime then polls every millisecond, so the next block is not held
    /// up by the 16 or 50 ms poll.
    pub usb_install_ns: u64,
    pub tx_stats: Vec<Option<TxStat>>,
    pub(super) last_sentinel: u64,
    /// The "wifi" commands' running Radio requests.
    pub wifi: wifi::Wifi,
    pub(super) location: location::Location,
    pub(super) night: night::Night,
    /// Present cost, input-to-frame latency and touch polling (frames.rs).
    pub frames: frames::Frames,
    /// The agent's finger in progress (frames.rs Gesture).
    pub gesture: Option<frames::Gesture>,
    /// The panel's scan line and frame count (scanout.rs).
    pub beam: scanout::Beam,
    /// Reports Touch reads on its interrupt (touch.rs, handset).
    pub ring: touch::Ring,
    /// The app whose threads run in the foreground tier (MCS), as last applied.
    pub(super) tiered: Option<usize>,
    /// How many apps may run at once (at most MAX_APPS; see lifecycle::app_limit).
    pub app_limit: usize,
    /// Memory pressure and the apps closed for memory (lifecycle.rs).
    pub life: lifecycle::Book,
    /// The power key: screen off and on, held the agent (power.rs).
    pub power: power::Power,
    /// QEMU-only unified shared-memory ring state (zero-sized elsewhere).
    pub shm: shm::Shm,
    /// Ephemeral RAM-only shared keys (e.g. `agent.*` live UI IPC) so high-frequency
    /// updates never thrash UFS flash storage.
    #[cfg(fogona_vulkan)]
    pub(super) game_trust: super::game_trust::Trust,
    pub(super) screen_access: snapshot::ScreenAccess,
    pub(super) app_api: app_api::Api,
    /// Last observed `/data/agent` pairing state (None: never read) so status polls during an in-flight
    /// Storage commit do not block the serve loop on `data::settle()`.
    pub(super) agent_paired_cache: core::cell::Cell<Option<bool>>,
    /// Settings' `net.dns network` (plain DNS to the network's resolver), and
    /// when it was read (0: read it again; device.rs `tell_resolver`).
    pub(super) dns_plain: bool,
    pub(super) dns_read_at: u64,
    pub ephemeral_settings: small::Small<String>,
    pub hotswap: hotswap::State,
    pub overlay: overlay::State,
    pub twin: twin::TwinState,
    /// Last time `poll_runtime` kicked idle `/data` write-back (`last_flush_ns`)
    /// and polled `GET FOCUS` (`last_focus_ns`), plus the lock state sent.
    pub(super) last_flush_ns: u64,
    pub(super) last_focus_ns: u64,
    pub(super) focus_locked_sent: bool,
}

/// Whether fd's readiness can change without this loop doing it (a socket,
/// the audio or microphone ring, camera frames, Bluetooth), so a wait on it
/// needs polling. Unknown kinds count as such.
/// The objects a descriptor's readiness depends on, pushed to `out`
/// (waitset.rs); false when it can change without a call of this loop's
/// touching it. A pipe's or socket pair's ends share their buffer's key.
pub(super) fn file_keys(f: &FileRef, out: &mut Vec<waitset::Key>) -> bool {
    use device::Kind::*;
    let Ok(b) = f.try_borrow() else { return false };
    match &b.kind {
        Pipe { buffer, .. } => out.push(Rc::as_ptr(buffer) as *const u8 as usize as u64),
        Tcp { slot: None, lo: Some(loopback::Lo::Conn(e)), .. } => out.push(e.key()),
        Seqpacket(e) => out.push(e.key()),
        EventFd { .. } | Epoll { .. } | File { .. } | Dir { .. } | Log | Null | Random | Screen | MemFd { .. } => {
            out.push(Rc::as_ptr(f) as *const u8 as usize as u64)
        }
        _ => return false,
    }
    true
}

pub(super) fn external(app: &App, fd: i32) -> bool {
    use device::Kind::*;
    app.fds.get(fd as usize).and_then(|f| f.as_ref()).is_some_and(|f| {
        !matches!(f.borrow().kind, Events | Sys { .. } | EventFd { .. } | Pipe { .. } | File { .. } | Dir { .. } | Log | Null | Random | Screen)
    })
}

/// Bytes waiting in the pipes `app` writes to, each pipe once: runtime heap
/// it holds (lifecycle.rs `pipe_room`, `heap_victim`).
pub fn pipe_bytes(app: &App) -> usize {
    let mut ends: Vec<(usize, usize)> = app.fds.iter().flatten().filter_map(|f| match &f.borrow().kind {
        device::Kind::Pipe { buffer, write: true, .. } => Some((Rc::as_ptr(buffer) as usize, buffer.borrow().len())),
        _ => None,
    }).collect();
    sort::small(&mut ends);
    ends.dedup_by_key(|e| e.0);
    ends.iter().map(|e| e.1).sum()
}

/// Whether a wait needs the loop's short polling interval.
pub(super) fn polled(app: &App, w: &Wait) -> bool {
    match w {
        Wait::Read { fd, .. } => external(app, *fd),
        Wait::Poll { fds, .. } => fds.iter().any(|&(fd, _)| external(app, fd)),
        Wait::Epoll { epfd, .. } => app.fds.get(*epfd as usize).and_then(|f| f.as_ref()).map_or(true, |f| match &f.borrow().kind {
            device::Kind::Epoll { interest, .. } => interest.iter().any(|&(fd, _, _)| external(app, fd)),
            _ => true,
        }),
        _ => true,
    }
}

#[derive(Default)]
pub struct Stats {
    pub(super) since: u64,
    /// When the `loop` command last read the meter (device.rs).
    pub(super) meter_asked: u64,
    /// The slowest step of a Runtime poll: its ticks (Wi-Fi, Bluetooth,
    /// network time, USB requests: a program USB starts is loaded here),
    /// focus, touch; and the slowest write-back pass (data.rs `flush`).
    pub(super) slowest_step: [u64; 4],
    pub(super) slowest_poll: u64,
    pub(super) pass_start: u64,
}

impl Stats {
    pub(super) fn step(&mut self, i: usize, ns: u64) {
        self.slowest_step[i] = self.slowest_step[i].max(ns);
    }
}

/// What a system call came to (syscall.rs `dispatch`).
pub enum Outcome {
    Done(i32),
    Block(Wait, Option<u64>),
    /// The thread or its whole app ended; nothing to answer.
    Gone,
}

/// A descriptor to close at execve: its number and the open file it held
/// when FD_CLOEXEC was set. A number since reused for another file no longer
/// matches, so the record cannot close it.
pub type CloseOnExec = (u32, alloc::rc::Weak<RefCell<OpenFile>>);

/// The process a vfork child is while it runs in its parent's memory. Its
/// fields are swapped with the parent app's for the length of each of its
/// system calls (`vfork_swap`).
pub struct Vfork {
    pub pid: u32,
    pub fds: Vec<Option<FileRef>>,
    pub cwd: String,
    pub actions: alloc::boxed::Box<[signal::Action; 64]>,
    pub cloexec: Vec<CloseOnExec>,
    pub children: Vec<signal::Child>,
    pub ppid: u32,
    /// Signals sent to the child's pid, and its timers.
    pub pending: Vec<Info>,
    pub timers: Vec<signal::Timer>,
    /// The parent's thread, waiting until the child calls execve or exits.
    pub parent_slot: usize,
    /// Its fields are in the App now (during one of its calls), the App's here.
    pub swapped: bool,
}
