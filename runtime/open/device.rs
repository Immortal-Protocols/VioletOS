//! Open files and the /dev/violet devices: the screen (a 720x1600 BGRA8888
//! double buffer an app maps and presents), touch and lifecycle events, and
//! a line-oriented system control file. Also the app list ("shell") the Open
//! Runtime draws when no app is in front.
use super::abi::*;
use super::policy::Cap;
use super::sys::{self, PAGE};
use super::vma::Va;
use super::{request, Runtime, Wait, MAX_APPS};
use crate::protocol::*;
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

#[path = "topedge.rs"]
pub mod topedge;
#[path = "moving.rs"]
pub mod moving;
#[path = "turning.rs"]
pub mod turning;

pub const WIDTH: usize = 720;
pub const HEIGHT: usize = 1600;
pub const STRIDE: usize = WIDTH * 4;
/// A screen buffer, rounded up to 64 KiB (apps map the second one at this offset).
pub const BUFFER_BYTES: usize = (STRIDE * HEIGHT + 0xffff) & !0xffff;
/// The most one read or write of a file moves (1 MiB): a longer one comes
/// back short, as POSIX allows, so a huge copy is many calls, each served in
/// turn with the other apps' calls, and its buffer cannot exhaust the heap.
pub const RW_SLICE: u32 = 1 << 20;

pub enum Kind {
    /// AF_UNIX SOCK_SEQPACKET socketpair; bounded records, no ancillary rights.
    Seqpacket(super::seqpacket::End),
    File { path: String },
    /// An open regular file after its last name was removed. Descriptions
    /// share the same contents but retain their access modes and positions.
    Detached { shm: Rc<super::memory::Shm>, stat: super::fs::Stat },
    Dir { path: String, entries: Vec<(String, bool)>, pos: usize },
    Screen,
    /// 48 kHz s16 PCM to the Audio service; `pending` holds a partial frame,
    /// `at` the stream's place in the ring, where its next frame is mixed in
    /// (pcmmix.rs; None until it first writes).
    Audio {
        channels: u32,
        pending: Vec<u8>,
        at: Option<u32>,
        #[cfg(target_arch = "aarch64")]
        media: bool,
        #[cfg(target_arch = "aarch64")]
        interrupted: u32,
    },
    /// Frames from the Camera service; `seen` is the last frame returned.
    Camera { seen: u32 },
    /// The microphone stream (16 kHz s16 mono); `seen` counts samples read.
    /// `revoked`: mic capability was revoked while open (capture already stopped).
    Mic { seen: u32, revoked: bool },
    /// The Bluetooth controller's HCI (hci.rs): one H4 packet per read or
    /// write; `client` is this app's place in the multiplexer (hcimux.rs).
    Hci { client: u8 },
    /// The system's Bluetooth host (btlink.rs): command lines in, event lines out.
    Bluetooth { client: u8 },
    /// One framed packet descriptor owned by the image WireGuard service.
    Vpn { owner: u32, claim: u32 },
    UsbSerial(super::usb_serial::Port),
    Events,
    Sys { pending: Vec<u8> },
    /// Biometrics control & status (/dev/violet/bio; Sentinel `biometrics` cap).
    Bio { pending: Vec<u8> },
    Log,
    Null,
    Random,
    /// Interest: (fd, events, data). `reported` holds, for edge-triggered
    /// entries (EPOLLET), the readiness last reported, so only changes wake.
    Epoll { interest: Vec<(i32, u32, u64)>, reported: Vec<(i32, u32)> },
    EventFd { count: u64 },
    /// Anonymous memory-backed file (`memfd_create`) with Linux seal flags:
    /// a shared memory object of the process manager's (memory.rs `Shm`),
    /// which MAP_SHARED maps into every process that holds it.
    MemFd { shm: Rc<super::memory::Shm>, seals: Rc<RefCell<u32>> },
    /// Linux `drm/msm` GPU render node (`/dev/dri/renderD128`, `/dev/violet/gpu`).
    Gpu(Rc<RefCell<super::gpu::GpuClient>>),
    Pipe { buffer: Rc<RefCell<VecDeque<u8>>>, write: bool, peer_open: Rc<RefCell<u32>> },
    /// A TCP socket: its slot once connect (or a network listen) was called,
    /// the peer, the address it is bound to, whether it is AF_INET6, and, for
    /// a listener or a loopback connection, its loopback.rs side (sockets.rs).
    Tcp { slot: Option<usize>, peer: (u32, u16), local: (u32, u16), v6: bool, lo: Option<super::loopback::Lo> },
    /// A UDP socket: DNS questions to the runtime's resolver are answered here;
    /// anything else goes through a Radio slot, opened on first use. `replies`
    /// holds datagrams (source, payload) ready to read; `allowed` the
    /// destinations the Shield has passed; `local` the address it is bound to
    /// (loopback datagrams to that port come here).
    Udp { peer: Option<(u32, u16)>, replies: VecDeque<((u32, u16), Vec<u8>)>, slot: Option<usize>, allowed: Vec<(u32, u16)>, local: (u32, u16), v6: bool },
}

/// Ancillary FD queue for AF_UNIX `SCM_RIGHTS` passing (`tx`, `rx`).
pub type FdQueue = Rc<RefCell<VecDeque<Vec<Rc<RefCell<OpenFile>>>>>>;

impl Kind {
    /// The path of a file descriptor's file, for the log.
    pub fn clone_path(&self) -> Option<alloc::string::String> {
        match self {
            Kind::File { path } => Some(path.clone()),
            _ => None,
        }
    }
}

pub struct OpenFile {
    pub kind: Kind,
    pub offset: u64,
    pub flags: u32,
    /// SO_RCVTIMEO in nanoseconds; 0 waits forever.
    pub recv_timeout: u64,
    /// `(tx, rx)` ancillary FD queues for AF_UNIX stream socketpairs.
    pub unix_fds: Option<(FdQueue, FdQueue)>,
    /// A `Kind::File` under /data that Storage holds open for this
    /// description (AArch64: the file bridge's OPEN): reads, writes and
    /// sizes go by the handle, so the description is the file itself, not
    /// whatever its path names now. The path is kept for the policy.
    pub stored: Option<Stored>,
}
/// Storage's handle of an open file; closed when the description goes.
pub struct Stored(pub u64);
impl Drop for Stored {
    fn drop(&mut self) {
        #[cfg(target_arch = "aarch64")]
        super::data::hclose(self.0);
    }
}
impl OpenFile {
    pub fn new(kind: Kind, flags: u32) -> Self {
        Self { kind, offset: 0, flags, recv_timeout: 0, unix_fds: None, stored: None }
    }
    /// Storage's handle, if the file is one it holds open.
    pub fn handle(&self) -> Option<u64> {
        self.stored.as_ref().map(|s| s.0)
    }
}
impl Drop for OpenFile {
    fn drop(&mut self) {
        if let Kind::Pipe { write: true, peer_open, .. } = &self.kind {
            *peer_open.borrow_mut() = 0;
        }
        if let Kind::Camera { .. } = self.kind {
            camera::want(false);
        }
        if let Kind::Mic { revoked: false, .. } = self.kind {
            mic::close();
        }
        if let Kind::Hci { client } = self.kind {
            super::hci::close(client);
        }
        if let Kind::Bluetooth { client } = self.kind {
            super::btlink::close(client);
        }
        if let Kind::Vpn { owner, claim } = self.kind {
            super::net::vpn_close(owner, claim);
        }
        if let Kind::Tcp { slot: Some(slot), .. } | Kind::Udp { slot: Some(slot), .. } = self.kind {
            super::net::close(slot);
        }
        // A network connection a listener was taking from Radio.
        if let Kind::Tcp { lo: Some(super::loopback::Lo::Listen(super::loopback::Listener { accepting: Some(slot), .. })), .. } = self.kind {
            super::net::close(slot);
        }
    }
}

pub struct Surface {
    /// Pool pages: buffer 0 then buffer 1.
    pub pages: Vec<u32>,
    pub shown: u32,
    pub has_frame: bool,
    /// How many frames it has presented (wrapping): which of them a copy was made from
    /// (`Half`), the buffer index alone does not say.
    pub presents: u32,
    /// Rows and columns presented but not yet shown, because the panel was
    /// reading them or the back surface was not free yet (scanout.rs): x0,
    /// y0, x1, y1, when it was first asked, and how long the copies took.
    pub pending: Option<([u32; 4], u64, u64)>,
    /// Of those, the ones not yet copied into the back surface.
    pub copy: Option<[u32; 4]>,
}
impl Surface {
    fn byte(&self, offset: usize) -> *mut u8 {
        let page = self.pages[offset / PAGE];
        (super::pool::page_va(page) + offset % PAGE) as *mut u8
    }
    fn copy_span(&self, mut offset: usize, mut dest: usize, mut bytes: usize) {
        while bytes != 0 {
            let chunk = (PAGE - offset % PAGE).min(bytes);
            let src = self.byte(offset);
            #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
            unsafe {
                let blocks = chunk / 64;
                let mut d = dest as *mut u8;
                let mut s = src as *const u8;
                if blocks != 0 {
                    core::arch::asm!(
                        "2:",
                        "prfm pldl1keep, [{s}, #256]",
                        "ld1 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{s}], #64",
                        "st1 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{d}], #64",
                        "subs {n}, {n}, #1",
                        "b.ne 2b",
                        d = inout(reg) d,
                        s = inout(reg) s,
                        n = inout(reg) blocks => _,
                        out("v0") _, out("v1") _, out("v2") _, out("v3") _,
                        options(nostack),
                    );
                }
                let rem = chunk & 63;
                if rem != 0 {
                    sys::copy_words(d, s, rem);
                }
            }
            #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
            sys::copy_words(dest as *mut u8, src, chunk);
            offset += chunk;
            dest += chunk;
            bytes -= chunk;
        }
    }
}

impl Shell {
    /// Arm for taps now unless a finger is already down (it must lift first).
    pub fn arm_with(&mut self, finger_down: bool) {
        self.armed = !finger_down;
        self.held = finger_down;
        // (a finger still down is waited out by `armed` from here)
        self.swallow = false;
    }
    /// The trusted UI covered the screen: forget the press in progress
    /// (trusted_ui.rs). Whether a finger was down.
    pub fn forget_finger(&mut self) -> bool {
        let held = self.held;
        self.held = false;
        self.down_at = None;
        self.swallow = false;
        held
    }
}

/// Home's tiles, where each stands now (apps/open/home: written whenever something comes in
/// front of Home; app_motion.rs `Tile::from_home` reads a line).
const HOME_TILES: &str = "/tmp/.home-tiles";
/// What an application of the image wants Home to open (apps/lib/violet/src/faceplate/mod.rs `request_open`): it is written, then `home` is said.
const HOME_OPENS: &str = "/tmp/.faceplate-open";
/// What an application looks like, for My Violet (`picture_of`): only its manifest names this file.
const PICTURE: &str = "/tmp/.app-picture";

/// The agent's screen held from the bottom edge (os/agent.js `lip`): the agent stays in front
/// while the finger drags, and Display draws the screen as the liquid's outline at its p.
#[derive(Clone, Copy)]
struct LipHold {
    owner: u32,
    lip: super::app_motion::Lip,
    /// p less the finger's way: where its way counts from (1, or where Display caught a screen
    /// still going back to 1).
    base: f32,
    /// The surface holds Home's frame (the outline covers the agent's page), not the agent's.
    home_shown: bool,
}

/// Below this p the app under the agent's screen is soon seen round the outline: the surface
/// holds Home's frame from here down. From LIP_PAGE_FROM (Display's SEEN_FROM, 0.88) up the
/// agent's page is seen through the outline: the surface holds the page from there. Between
/// them the outline covers all of the screen (from 0.86 up: belly.rs `COVERS`) and the surface
/// keeps what it held, so a finger resting at the line does not copy a frame at each move.
const LIP_HOME_BELOW: f32 = 0.865;
const LIP_PAGE_FROM: f32 = 0.88;
/// The outline over all of the screen in the tone, the page not seen through it: where it
/// stands while what the surface holds changes.
const LIP_COVER: f32 = 0.872;

/// Cached parsed contents of `/tmp/.home-tiles`, refreshed only when the raw bytes change.
#[derive(Default)]
struct HomeTilesCache {
    raw: Vec<u8>,
    valid: bool,
    ground: Option<u32>,
    corner: Option<i32>,
    tiles: Vec<(String, super::app_motion::Tile)>,
}

impl HomeTilesCache {
    fn sync(&mut self, data: Option<&[u8]>) {
        match data {
            None => {
                if self.valid {
                    self.raw.clear();
                    self.tiles.clear();
                    self.ground = None;
                    self.corner = None;
                    self.valid = false;
                }
            }
            Some(bytes) => {
                if self.valid && self.raw.as_slice() == bytes {
                    return;
                }
                self.raw.clear();
                self.raw.extend_from_slice(bytes);
                self.tiles.clear();
                let text = core::str::from_utf8(bytes).unwrap_or("");
                self.ground = super::app_motion::ground_of(text);
                self.corner = super::app_motion::corner_of(text);
                for line in text.lines() {
                    let mut words = line.split_whitespace();
                    let Some(path) = words.next() else { continue };
                    if path == "ground" || path == "corner" {
                        continue;
                    }
                    if let Some(t) = super::app_motion::Tile::read(&mut words).filter(|t| t.on_glass()) {
                        self.tiles.push((String::from(path), t));
                    }
                }
                self.valid = true;
            }
        }
    }
}

#[derive(Default)]
pub struct Shell {
    pub(super) replacement: Option<super::replacement::Replacement>,
    replacement_open: Option<super::replacement::Receipt>,
    /// The phone's top edge, over whatever is in front (topedge.rs).
    pub top: topedge::Top,
    /// The application that was in front before the one that is now: slot and process (`front before`).
    before: Option<(usize, u32)>,
    /// What each application's page stands on, as it was last seen (`page_ground`), and the ground of the look it was seen in:
    /// what the screen is filled with until its first frame (moving.rs `known_ground`). A dark game from a light Home, or a
    /// light page from a dark one, came with a flash.
    grounds: alloc::collections::BTreeMap<String, (u32, Option<u32>)>,
    /// The window that opens, closes or is held, and what its last frame left on the glass (None:
    /// all of the next is drawn); the closings under it and what they are drawn with (moving.rs).
    motion: Option<super::app_motion::Motion>,
    motion_dirty: Option<super::motion_draw::Last>,
    moving: moving::Moving,
    /// Light turns into dark (turning.rs).
    turning: turning::Turning,
    /// Cached parsed `/tmp/.home-tiles`.
    home_tiles: HomeTilesCache,
    /// A finger holding the agent's screen from the bottom edge.
    lip: Option<LipHold>,
    /// Let go short, the agent's screen goes back to 1 over Home's frame: whose, and when its
    /// outline covers the screen again (the agent's page goes into the surface then).
    lip_back: Option<(u32, u64)>,
    /// Where the applications one came to since Home was last there came from (places.rs: they go back there).
    pub places: super::places::Places,
    /// Violet is in front, under the top edge's black, which still runs down over what was there before (`on_glass`).
    under: Option<super::places::Under>,
    pub dirty: bool,
    /// A touch counts only after the finger has been lifted since coming to the front.
    pub armed: bool,
    /// The system ended the contact while the finger was still down (the agent's lip refused or
    /// let go by Display, a hold taken by another app in front): the rest of it is no one's
    /// until the lift (app_motion `swallowed`), never a fresh press mid-screen.
    swallow: bool,
    /// The press began on the band (trusted_ui.rs): the app never sees it.
    in_band: bool,
    held: bool,
    down_at: Option<(i32, i32, u64)>,
    /// Where the finger was last reported, so a contact that has not moved
    /// does not wake the app again.
    last_xy: (i32, i32),
    /// Per-slot active multi-touch coordinates delivered to an opted-in front app.
    mt_slots: [Option<(i32, i32)>; 16],
    pub message: String,
}

mod font {
    include!(env!("VIOLET_GLYPHS_RS"));
    pub fn tables() -> (&'static [u8], &'static [[u8; 5]]) {
        (ALPHABET, GLYPHS)
    }
}
pub fn glyph(c: u8) -> Option<&'static [u8; 5]> {
    let (alphabet, glyphs) = font::tables();
    let c = c.to_ascii_uppercase();
    alphabet.iter().position(|&a| a == c).map(|i| &glyphs[i])
}
pub const BG: u32 = 0xff191620;
pub const PANEL: u32 = 0xff302a39;
pub const INK: u32 = 0xffeeeaf8;
pub const ACCENT: u32 = 0xffd1b0fe;
pub const ALERT: u32 = 0xffff5a5f;
pub const OK_GREEN: u32 = 0xff6ee7a8;

/// What the finger holding the agent's screen did, to Display (protocol.rs SCREEN_LIP): the p
/// it draws the screen's outline at (None: refused, it draws no liquid here).
fn lip_call(value: u32, x: f32, under: bool, now: bool) -> Option<f32> {
    let mut m = Message::new(EXECUTE, SCREEN_LIP, value);
    m.arg = x.to_bits();
    m.data[0] = under as u8;
    m.data[1] = now as u8;
    let r = m.call(sys::SLOT_DISPLAY);
    super::trusted_ui::note_word(r.value);
    (r.op == OK).then(|| f32::from_bits(r.arg))
}

pub(super) const LAUNCH_GROUND: u32 = 0xffffffff;

pub(super) fn fill(x: usize, y: usize, w: usize, h: usize, color: u32) {
    // Into the back surface (scanout.rs), cached ordinary memory: a row is
    // one fill. Display shows the rows drawn once a pass (scanout.rs
    // `show_drawn`), below the band, which is Display's. While system UI is
    // up nothing of ours is shown, so nothing is drawn.
    if super::trusted_ui::covers() {
        return;
    }
    let (x0, x1, y1) = (x.min(WIDTH), (x + w).min(WIDTH), (y + h).min(HEIGHT));
    if x0 >= x1 || y >= y1 {
        return;
    }
    // Display may still show the back surface for the rest of the panel's
    // frame (at most a few milliseconds; `target` stops waiting after 100).
    let fb = loop {
        if let Some(fb) = super::scanout::target(x0 as u32, y as u32, x1 as u32, y1 as u32) {
            break fb;
        }
        sys::pause();
    };
    for row in y..y1 {
        let line = unsafe { core::slice::from_raw_parts_mut((fb as *mut u32).add(row * WIDTH + x0), x1 - x0) };
        line.fill(color);
    }
    super::scanout::mark_dirty(x0 as u32, y as u32, x1 as u32, y1 as u32);
}
fn text(x: usize, y: usize, s: &str, scale: usize, color: u32) {
    for (n, c) in s.bytes().enumerate() {
        let Some(g) = glyph(c) else { continue };
        for (col, &bits) in g.iter().enumerate() {
            for bit in 0..7 {
                if bits & (1 << bit) != 0 {
                    fill(x + (6 * n + col) * scale, y + bit * scale, scale, scale, color);
                }
            }
        }
    }
}

/// The page and frame window shared with Camera (see services/camera/process.rs).
pub mod camera {
    const PAGE: *mut u32 = 0x0912_0000 as *mut u32;
    const WINDOW: usize = 0x0b00_0000;
    fn get(i: usize) -> u32 {
        unsafe { PAGE.add(i).read_volatile() }
    }
    /// Camera writes its magic when it starts; the page exists only with Camera.
    pub fn present(mapped: bool) -> bool {
        mapped && get(8) == 0x314d_4143
    }
    pub fn want(on: bool) {
        unsafe { PAGE.write_volatile(on as u32) }
    }
    /// An app has the camera on (the band's CAM).
    pub fn wanted() -> bool {
        get(0) != 0
    }
    pub fn frames() -> u32 {
        get(10)
    }
    /// Power's last answer to Camera about the front sensor's DVDD (PM6125
    /// GPIO1; targets/moto-g-play-2024/camera.rs `pmic_gpio1_set`), logged when
    /// it changes: words 24..34 the pin's report, 34 the reply's op << 8 | state.
    #[cfg(not(small_catalog))]
    fn dvdd() {
        static LAST: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
        let answer = get(34);
        if answer == 0 {
            return;
        }
        let mut report = [0u8; 40];
        let mut sig = answer;
        for i in 0..10 {
            let w = get(24 + i);
            report[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
            sig = sig.rotate_left(5) ^ w;
        }
        if LAST.swap(sig, core::sync::atomic::Ordering::Relaxed) == sig {
            return;
        }
        let report = super::super::haptic::Report(report);
        if answer >> 8 == 0 && report.known() {
            super::super::Log::line(format_args!("camera: front DVDD {}", report));
        } else {
            super::super::Log::line(format_args!("camera: front DVDD not switched: Power answered op {}", answer >> 8));
        }
    }

    /// The CameraFrame header (runtime/open/abi.rs) for the newest frame, its
    /// offset in the window and its length, or the header alone after a failure.
    pub fn newest() -> ([u32; 8], Option<(usize, usize)>) {
        let (state, error) = (get(9), get(16));
        let frames = get(10);
        let h = [0x3146_4356, frames, get(12), get(13), get(14), get(15), get(17), state | error << 8];
        let frame = (state == 2).then(|| (WINDOW + get(11) as usize, (h[4] * h[3]) as usize));
        static LAST: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(u32::MAX);
        let sig = (state << 24) ^ error;
        if LAST.swap(sig, core::sync::atomic::Ordering::Relaxed) != sig {
            super::super::Log::line(format_args!(
                "camera: state={} err=0x{:x} sensor=0x{:x} frames={} aux=0x{:x}",
                state, error, get(17), frames, get(23)
            ));
            #[cfg(not(small_catalog))]
            dvdd();
        }
        (h, frame)
    }
}

/// Shared state/command pages for the isolated Fingerprint service (ID 30).
pub mod fp {
    use super::super::trusted_ui;
    use crate::protocol::{FINGER_CANCEL, FINGER_CLEAR, FINGER_ENROL, FINGER_REMOVE};
    use alloc::string::String;
    use core::sync::atomic::{fence, AtomicU32, Ordering};

    const STATE_PAGE: *const u32 = 0x0912_1000 as *const u32;
    const CMD_PAGE: *mut u32 = 0x091c_0000 as *mut u32;
    const MAGIC: u32 = 0x3130_5046; // "FP01"
    static CMD_SEQ: AtomicU32 = AtomicU32::new(0);

    #[inline(always)]
    fn get(i: usize) -> u32 {
        unsafe { STATE_PAGE.add(i).read_volatile() }
    }

    /// The Moto G Pure has no sensor: a constant there, so none of this is in its image.
    pub fn present(mapped: bool) -> bool {
        !cfg!(moto_board) && mapped && get(0) == MAGIC
    }

    pub fn touch_seq() -> u32 {
        let s = get(5);
        fence(Ordering::Acquire);
        s
    }

    pub fn touch_down() -> bool {
        get(4) != 0
    }

    pub fn gesture() -> (u32, u32) {
        (get(6), get(7))
    }

    pub fn send_cmd(op: u32, arg: u32) {
        unsafe {
            CMD_PAGE.add(1).write_volatile(op);
            CMD_PAGE.add(2).write_volatile(arg);
            fence(Ordering::Release);
            let next = CMD_SEQ.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
            CMD_PAGE.add(0).write_volatile(next);
            fence(Ordering::Release);
        }
    }

    fn state_name(s: u32) -> &'static str {
        match s {
            0 => "off",
            1 => "init",
            2 => "wakeup",
            3 => "touched",
            4 => "enrolling",
            5 => "identifying",
            6 => "sleep",
            7 => "error",
            _ => "unknown",
        }
    }

    fn op_status_name(s: u32) -> &'static str {
        match s {
            0 => "idle",
            1 => "wait_finger",
            2 => "progress",
            3 => "done",
            4 => "match",
            5 => "nomatch",
            6 => "bad_quality",
            7 => "canceled",
            8 => "error",
            _ => "unknown",
        }
    }

    pub fn status_line() -> String {
        fence(Ordering::Acquire);
        let state = state_name(get(1));
        let cnt = (get(8) as usize).min(5);
        let mut s = String::from("ready=1 hwid=");
        super::super::appstore::push_hex(&mut s, get(2));
        s.push_str(" state=");
        s.push_str(state);
        super::push_kv_list(&mut s, &[
            (" gpio83=", get(3) as u64),
            (" touch=", get(4) as u64),
            (" touch_seq=", get(5) as u64),
            (" gesture=", get(6) as u64),
            (" hold_ms=", get(7) as u64),
            (" enrolled=", cnt as u64),
        ]);
        s.push_str(" ids=");
        if cnt == 0 {
            s.push('-');
        } else {
            for i in 0..cnt {
                if i > 0 {
                    s.push(',');
                }
                super::super::appstore::push_u64(&mut s, u64::from(get(9 + i)));
            }
        }
        super::push_kv_u(&mut s, " op=", u64::from(get(15)));
        s.push_str(" op_status=");
        s.push_str(op_status_name(get(16)));
        super::push_kv_list(&mut s, &[
            (" rem=", get(17) as u64),
            (" steps=", get(18) as u64),
            (" last_id=", get(19) as u64),
            (" score=", get(20) as u64),
            (" db_bytes=", get(21) as u64),
            (" saved=", get(22) as u64),
            (" km=", get(25) as u64),
            (" hat=", get(26) as u64),
            (" event_seq=", get(27) as u64),
        ]);
        s.push_str(" err=");
        super::super::appstore::push_hex(&mut s, get(23));
        // (what Display says of the last change that needed the passcode)
        s.push_str(" ask=");
        s.push_str(trusted_ui::finger_answer());
        super::push_kv_u(&mut s, " unlock=", trusted_ui::finger_opens() as u64);
        s.push('\n');
        s
    }

    /// A line of /dev/violet/bio. Which fingers there are changes only by Display, after the
    /// passcode, and only for the app in front (`front`): its pad comes up over that one.
    pub fn command(line: &str, front: bool) -> String {
        if cfg!(moto_board) {
            return String::new(); // (nobody can have it open: `present`)
        }
        let change = |op, id| String::from(if front { trusted_ui::finger(op, id) } else { "error not in front\n" });
        let mut w = line.split_whitespace();
        match (w.next(), w.next()) {
            (Some("status"), None) => status_line(),
            (Some("wakeup"), None) => { send_cmd(1, 0); String::from("ok\n") }
            (Some("enrol"), Some("start")) => change(FINGER_ENROL, 0),
            (Some("enrol"), Some("cancel")) => { send_cmd(FINGER_CANCEL, 0); String::from("ok\n") }
            (Some("identify"), Some("start")) => { send_cmd(4, 0); String::from("ok\n") }
            (Some("identify"), Some("stop")) => { send_cmd(5, 0); String::from("ok\n") }
            (Some("delete"), Some("all")) => change(FINGER_CLEAR, 0),
            (Some("delete"), Some(id_s)) => match id_s.parse::<u32>() {
                Ok(id) if id != 0 => change(FINGER_REMOVE, id),
                _ => String::from("error invalid id\n"),
            },
            (Some("sleep"), None) => { send_cmd(8, 0); String::from("ok\n") }
            _ => String::from("error unknown bio command\n"),
        }
    }

    static mut LOCK_SENSOR_ARMED: bool = false;
    static mut COVERED_CANCELED: bool = false;

    /// Synchronize sensor operating mode with Display lock-screen / sleep state.
    pub fn sync_lock_sensor(mapped: bool, locked: bool, covered: bool, asleep: bool, fp_armed: bool) {
        if !present(mapped) {
            return;
        }
        unsafe {
            // Stop any app-initiated enrollment when covered by system UI or sleeping.
            if (covered || asleep) && !COVERED_CANCELED && get(1) == 4 {
                send_cmd(FINGER_CANCEL, 0);
            }
            COVERED_CANCELED = covered || asleep;

            let want_identify = !asleep && locked && fp_armed && get(8) > 0;
            if want_identify {
                if !LOCK_SENSOR_ARMED || get(1) != 5 {
                    send_cmd(4, 0); // CMD_IDENTIFY_START
                    LOCK_SENSOR_ARMED = true;
                }
            } else if LOCK_SENSOR_ARMED {
                if asleep {
                    send_cmd(8, 0); // CMD_DEEP_SLEEP
                } else {
                    send_cmd(1, 0); // CMD_WAKEUP_ARM
                }
                LOCK_SENSOR_ARMED = false;
            }
        }
    }
}

/// The microphone stream from Audio, in the pages after the PCM ring
/// (services/audio/process.rs, mod stream). Audio copies samples while
/// CAPTURE_WANTED is 1, which it is while any app has /dev/violet/mic open.
pub mod mic {
    use super::super::{mic_policy, request, request_with};
    use crate::protocol::*;
    use core::sync::atomic::{AtomicU32, Ordering};
    const _: () = assert!(mic_policy::MIC_KEEP_ASLEEP == MIC_KEEP_ASLEEP);
    const HEADER: *mut u32 = 0x0910_0000 as *mut u32;
    const RING: *const i16 = 0x0911_1000 as *const i16;
    pub const SAMPLES: u32 = if cfg!(fogona_board) { 4096 * 2 } else { 4096 * 4 };
    static READERS: AtomicU32 = AtomicU32::new(0);
    pub fn written() -> u32 {
        unsafe { HEADER.add(17).read_volatile() }
    }
    /// Start (or keep) the microphone for one more reader.
    pub fn open(keep_asleep: bool) -> u32 {
        READERS.fetch_add(1, Ordering::Relaxed);
        unsafe { HEADER.add(16).write_volatile(1) };
        // Not under system UI (a prompt, the passcode pad, the lock screen):
        // it resumes when that goes (trusted_ui.rs ui_switch).
        if !super::super::trusted_ui::covers() {
            request_with(EXECUTE, MICROPHONE, MIC_LISTEN, mic_policy::mic_listen_arg(keep_asleep));
        }
        written()
    }
    /// Some app has the microphone open (the band's MIC).
    pub fn active() -> bool {
        READERS.load(Ordering::Relaxed) > 0
    }
    pub fn single_reader() -> bool {
        READERS.load(Ordering::Relaxed) == 1
    }
    pub fn readers() -> u32 {
        READERS.load(Ordering::Relaxed)
    }
    /// The microphone again after the app in front changed (it turns off then).
    pub fn resume(keep_asleep: bool) {
        let mode = super::super::trusted_ui::word() & SCREEN_MODE;
        if mic_policy::may_resume_mic(READERS.load(Ordering::Relaxed), mode, keep_asleep) {
            request_with(EXECUTE, MICROPHONE, MIC_LISTEN, mic_policy::mic_listen_arg(keep_asleep));
        }
    }
    /// Re-sync Runtime's `MIC_KEEP_ASLEEP` flag after a reader closes/exits/revokes
    /// while other readers remain, so a non-system app cannot inherit screen-off capture.
    pub fn sync_keep_asleep(keep_asleep: bool, stop_if_unprivileged: bool) {
        if READERS.load(Ordering::Relaxed) == 0 {
            return;
        }
        if !keep_asleep && stop_if_unprivileged {
            request(EXECUTE, MICROPHONE, MIC_OFF);
        } else if !super::super::trusted_ui::covers() {
            request_with(EXECUTE, MICROPHONE, MIC_LISTEN, mic_policy::mic_listen_arg(keep_asleep));
        }
    }
    pub fn close() {
        if READERS.fetch_sub(1, Ordering::Relaxed) == 1 {
            unsafe { HEADER.add(16).write_volatile(0) };
            request(EXECUTE, MICROPHONE, MIC_OFF);
        }
    }
    /// Samples after `seen`, up to `max`; an overrun skips to the oldest retained frame.
    pub fn take(seen: &mut u32, max: usize, paired: bool) -> alloc::vec::Vec<u8> {
        let w = written();
        core::sync::atomic::fence(Ordering::Acquire);
        if w.wrapping_sub(*seen) > SAMPLES {
            *seen = w.wrapping_sub(SAMPLES);
        }
        let n = (w.wrapping_sub(*seen) as usize).min(max);
        let mut v = alloc::vec::Vec::with_capacity(n * if paired { 4 } else { 2 });
        for k in 0..n as u32 {
            let s = unsafe { RING.add((seen.wrapping_add(k) % SAMPLES) as usize).read_volatile() };
            v.extend_from_slice(&s.to_le_bytes());
            if paired {
                let index = SAMPLES + seen.wrapping_add(k) % SAMPLES;
                let r = unsafe { RING.add(index as usize).read_volatile() };
                v.extend_from_slice(&r.to_le_bytes());
            }
        }
        *seen = seen.wrapping_add(n as u32);
        v
    }
}

/// The PCM ring shared with Audio (see services/audio/process.rs).
pub(super) const PCM_HEADER: *mut u32 = 0x0910_0000 as *mut u32;
const PCM_RING: *mut [i16; 2] = 0x0910_1000 as *mut [i16; 2];
const PCM_FRAMES: u32 = 16 * 4096 / 4;
/// Audio writes its magic when it starts; the pages exist only with Audio.
pub fn audio_present(mapped: bool) -> bool {
    mapped && unsafe { PCM_HEADER.read_volatile() } == 0x314d_4350
}
fn pcm_heads() -> (u32, u32) {
    unsafe { (PCM_HEADER.add(2).read_volatile(), PCM_HEADER.add(3).read_volatile()) }
}
/// Frames the stream at `at` may still queue (pcmmix.rs).
fn pcm_room(at: Option<u32>) -> u32 {
    let (written, played) = pcm_heads();
    // Bound command-to-silence latency. Bluetooth already has a relay
    // queue and the sink has its own media buffer.
    #[cfg(target_arch = "aarch64")]
    if super::btlink::streaming() {
        return super::pcmmix::room(at, written, played, 48 * 60);
    }
    super::pcmmix::room(at, written, played, PCM_FRAMES)
}
/// Mix whole frames from `data` (after any partial frame left over) into the
/// ring at the stream's position `at` (pcmmix.rs). Returns the bytes taken,
/// which may be fewer than given when the stream's room runs out.
pub fn audio_write(channels: u32, pending: &mut Vec<u8>, at: &mut Option<u32>, data: &[u8]) -> usize {
    let (mut written, played) = pcm_heads();
    core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
    // The ring is this runtime's to write; Audio only reads it.
    let ring = unsafe { core::slice::from_raw_parts_mut(PCM_RING, PCM_FRAMES as usize) };
    #[cfg(target_arch = "aarch64")]
    let data = if super::btlink::streaming() {
        let bytes = super::pcmmix::room(*at, written, played, 48 * 60) as usize * channels as usize * 2;
        &data[..data.len().min(bytes.saturating_sub(pending.len()))]
    } else { data };
    let take = super::pcmmix::write(ring, &mut written, played, at, channels, pending, data);
    core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
    unsafe { PCM_HEADER.add(2).write_volatile(written) };
    take
}

/// AUDIO_IOC_DROP: what the stream at `at` wrote and has not been heard is not to be heard. Audio looks at PCM_DROP_GENERATION a thousand
/// times a second, ends the sound and skips to the frame in PCM_DROP_TO, the end of the ring (services/audio/process.rs). What another
/// application had queued there goes with it, a third of a second at most.
pub fn audio_drop(at: &mut Option<u32>) {
    let (written, played) = pcm_heads();
    if !super::pcmmix::to_be_heard(*at, played) {
        return;
    }
    unsafe {
        PCM_HEADER.add(PCM_DROP_TO).write_volatile(written);
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        PCM_HEADER.add(PCM_DROP_GENERATION).write_volatile(PCM_HEADER.add(PCM_DROP_GENERATION).read_volatile().wrapping_add(1));
    }
    // (what it writes next goes behind that, also before Audio has looked)
    *at = Some(written);
}

pub const ROW_Y: usize = 260;
pub const ROW_H: usize = 80;
const ROWS: usize = (HOME_Y - 40 - ROW_Y) / ROW_H;
const BG_ROW: u32 = 0xff231d2e;
pub const HOME_Y: usize = 1380;

/// Row height for a list of `n` programs: 80 px while they fit, then smaller
/// (down to 40) so installed apps never fall off the end. QEMU tests use the same rule.
pub fn row_height(n: usize) -> usize {
    if n <= ROWS { ROW_H } else { ((HOME_Y - 40 - ROW_Y) / n).max(40) }
}

/// Shared settings (see "get" and "set" in /dev/violet/sys).
const SETTINGS: &str = super::manifest::SETTINGS;

fn setting_key(k: &str) -> bool {
    (1..=64).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// High-frequency live IPC keys (Home <-> Agent UI state) live strictly in RAM
/// instead of persisting to UFS flash storage on every tick, as do the "ui."
/// hand-offs between apps (Home's "ui.settings wifi" opens Settings at Wi-Fi).
fn is_ephemeral_setting(k: &str) -> bool {
    // "sound.<app>": the level of the sound an application makes or hears, about thirty
    // times a second, so that its tile on Home can move with it (Faceplate round 15).
    // "ui.*": transient UI navigation hints (e.g. "ui.settings wifi" from Home setup).
    k.starts_with("agent.") || k.starts_with("sound.") || k.starts_with("ui.")
}

impl Runtime {
    /// The voice agent has a Mac: "peer" in its state, /data/agent.
    /// Read each time: what may be installed over USB and whether the agent
    /// starts depend on it.
    pub fn agent_paired(&self) -> bool {
        let paired = self.fs.with("/data/agent", |d| d.split(|&b| b == b'\n').any(|l| l.starts_with(b"peer "))) == Some(true);
        self.agent_paired_cache.set(Some(paired));
        paired
    }
    /// The same for a status report, which apps ask for again and again.
    /// `/data/agent` is stored on Storage, not resident in the file bridge, so
    /// reading it while a Storage commit is in flight waits for the commit and
    /// holds every app's calls behind it. Reuse the last known value while a
    /// commit is in flight and refresh on the next call after it finishes.
    fn agent_paired_lately(&self) -> bool {
        let known = self.agent_paired_cache.get().filter(|_| super::data::waiting() || super::data::wanted());
        known.unwrap_or_else(|| self.agent_paired())
    }
    pub(super) fn settings_text(&self) -> String {
        self.fs.with(SETTINGS, |d| String::from_utf8_lossy(d).into_owned()).unwrap_or_default()
    }
    pub(super) fn setting(&self, key: &str) -> Option<String> {
        if is_ephemeral_setting(key) {
            return self.ephemeral_settings.get(key).cloned();
        }
        self.settings_text().lines().find_map(|l| l.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| String::from(v)))
    }

    /// Titles from /apps/.home ("name<TAB>title" lines), for the apps that have one.
    pub(super) fn titles(&self) -> Vec<(String, String)> {
        let Some(home) = self.fs.contents("/apps/.home") else { return Vec::new() };
        core::str::from_utf8(home)
            .unwrap_or("")
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(n, t)| (String::from(n), String::from(t)))
            .collect()
    }
    /// Programs under /apps: titled apps first, then the rest, each sorted.
    pub fn app_entries(&self) -> Vec<String> {
        let titled: Vec<String> = self.titles().into_iter().map(|(n, _)| n).collect();
        let mut out: Vec<String> = titled
            .iter()
            .filter(|n| self.fs.stat(&super::appstore::app_path(n)).is_some())
            .map(|n| super::appstore::app_path(n))
            .collect();
        for (n, _) in self.fs.list("/apps") {
            if !n.starts_with('.') && !titled.contains(&n) {
                let p = super::appstore::app_path(&n);
                if p != super::HOME_APP && p != topedge::APP {
                    out.push(p);
                }
            }
        }
        out
    }

    /// Start the Home app, if there is one. It stays running; "home" shows it.
    /// `agent`: also the paired agent behind it (at first focus; not after a
    /// contained fault, mod.rs `recover`, where it may be running still).
    pub fn start_home(&mut self, agent: bool) {
        if self.fs.stat(super::HOME_APP).is_none() {
            return;
        }
        match self.launch(super::HOME_APP, &[], None) {
            Ok(i) => {
                self.home = Some(i);
                self.set_foreground(Some(i));
            }
            Err(e) => crate::log!("could not start Home: {}", e),
        }
        // Use the existing background service for either configured backend.
        // No authentication/account files are read by Runtime. An explicitly
        // suppressed startup (recovery/resume) and an existing Agent stay put.
        let paired = agent && self.agent_paired();
        let standalone = option_env!("VIOLET_CHATGPT_TRIAL") == Some("1");
        let running = (0..MAX_APPS).any(|n| self.started_from(n, super::appstore::INSTALLER));
        if super::lifecycle::start_agent(agent, paired, standalone, running) {
            // Only the first handset boot or an unfinished setup goes straight to Agent.
            let setup = standalone && cfg!(any(moto_board, fogona_board)) && !paired
                && self.fs.stat("/data/agent.openai-session").is_none()
                && (self.fs.stat("/data/agent").is_none()
                    || self.fs.with("/data/agent.setup", |d| d == b"pending").unwrap_or(false));
            if self.agent_behind() && setup {
                if let Some(i) = (0..MAX_APPS).find(|&n| self.started_from(n, super::appstore::INSTALLER)) {
                    self.set_foreground(Some(i));
                }
            }
        }
    }
    /// The agent runs, behind whatever is in front: it is started if it did not. False: it cannot be.
    pub fn agent_behind(&mut self) -> bool {
        const AGENT: &str = super::appstore::INSTALLER;
        if self.apps.iter().flatten().any(|a| a.path == AGENT) || self.fs.stat(AGENT).is_none() {
            return true;
        }
        let started = self.launch(AGENT, &[], None);
        if let Err(e) = &started {
            crate::log!("could not start the agent: {}", e);
        }
        started.is_ok()
    }
    /// Show the Home app when nothing else is in front (or the list without one).
    pub fn show_home(&mut self) {
        self.shell.replacement = None;
        match self.home {
            Some(h) if self.apps[h].is_some() => {
                if self.foreground != Some(h) {
                    self.set_foreground(Some(h));
                    self.refresh(h);
                    self.lifecycle(h, LIFECYCLE_FOCUS_GAINED);
                }
            }
            _ => self.shell.dirty = true,
        }
    }

    pub fn draw_shell(&mut self) {
        self.shell.dirty = false;
        fill(0, 0, WIDTH, HEIGHT, BG);
        text(42, 60, "VIOLET OS", 3, ACCENT);
        text(42, 110, "OPEN APPS", 8, INK);
        let entries = self.app_entries();
        if entries.is_empty() {
            text(42, ROW_Y, "NO APPS IN /APPS", 4, INK);
        }
        let titles = self.titles();
        let h = row_height(entries.len());
        let fits = (HOME_Y - 40 - ROW_Y) / h;
        for (i, path) in entries.iter().take(fits).enumerate() {
            let y = ROW_Y + i * h;
            let name = path.trim_start_matches("/apps/");
            let title = titles.iter().find(|(n, _)| n == name).map(|(_, t)| t.to_ascii_uppercase());
            fill(42, y, WIDTH - 84, h - 12, if title.is_some() { PANEL } else { BG_ROW });
            let shown: String = title.as_deref().unwrap_or(name).chars().take(16).collect();
            let scale = if h == ROW_H { if title.is_some() { 5 } else { 4 } } else if h >= 52 { 4 } else { 3 };
            text(72, y + (h - 12 - 7 * scale) / 2, &shown, scale, INK);
            match (0..MAX_APPS).find(|&n| self.started_from(n, path)).and_then(|n| self.apps[n].as_ref()) {
                Some(a) if a.frozen.is_some() => {
                    fill(42, y, 10, h - 12, ALERT);
                    if h == ROW_H {
                        text(72, y + 52, "FROZEN BY VIOLET SHIELD", 2, ALERT);
                    }
                }
                Some(_) => text(WIDTH - 72 - 7 * 2 * 8, y + (h - 12 - 14) / 2, "RUNNING", 2, ACCENT),
                None => {}
            }
        }
        if !self.shell.message.is_empty() {
            let m: String = self.shell.message.chars().take(36).collect();
            text(42, HOME_Y - 50, &m, 3, ACCENT);
        }
        fill(42, HOME_Y, WIDTH - 84, 150, PANEL);
        text(78, HOME_Y + 54, "HOME", 7, INK);
        self.draw_shield_status();
        super::scanout::show_drawn(&mut self.beam, super::trusted_ui::covers());
    }

    /// One line under the title: the companion link and the live Shields.
    pub fn draw_shield_status(&mut self) {
        fill(42, 190, WIDTH - 84, 40, BG);
        let linked = self.sentinel.online();
        let frozen = self.apps.iter().flatten().filter(|a| a.frozen.is_some()).count();
        let rules = self.shield.active();
        let mut line = String::from("SHIELD ");
        line.push_str(if linked { "LINKED" } else { "OFFLINE" });
        push_kv_u(&mut line, " - ", rules as u64);
        line.push_str(if rules == 1 { " RULE - " } else { " RULES - " });
        super::appstore::push_u64(&mut line, frozen as u64);
        line.push_str(" FROZEN");
        text(42, 196, &line, 3, if frozen > 0 { ALERT } else if linked { OK_GREEN } else { ACCENT });
    }

    fn shell_tap(&mut self, x: i32, y: i32) {
        let y = y as usize;
        if (HOME_Y..HOME_Y + 150).contains(&y) {
            if self.home.is_some() {
                self.show_home();
            } else {
                request(EXECUTE, OPEN, LAUNCHER);
            }
            return;
        }
        if y < ROW_Y || x < 42 || x > (WIDTH - 42) as i32 {
            return;
        }
        let entries = self.app_entries();
        let row = (y - ROW_Y) / row_height(entries.len());
        let Some(path) = entries.into_iter().nth(row) else { return };
        crate::log!("app list: tap at {},{} -> {}", x, y, path);
        if let Some(i) = (0..MAX_APPS).find(|&i| self.started_from(i, &path)) {
            self.set_foreground(Some(i));
            self.refresh(i);
            self.lifecycle(i, LIFECYCLE_FOCUS_GAINED);
            return;
        }
        match self.launch(&path, &[], None) {
            Ok(i) => {
                self.shell.message.clear();
                self.set_foreground(Some(i));
                let bg = self.launch_ground();
                fill(0, 0, WIDTH, HEIGHT, bg);
            }
            Err(e) => {
                crate::log!("could not start {}: {}", path, e);
                self.shell.message = e;
                self.shell.dirty = true;
            }
        }
    }

    /// The finger was lost without its lift (`why`: Display's word says no finger is down while
    /// the shell thinks one is, and every report waiting was taken; or Display owed a lift for a
    /// contact it took away: mod.rs). A swipe it held goes back to its app, never home; the
    /// agent's screen goes back to 1; an app holding it gets its lift where the finger was last
    /// (there is no cancel event yet).
    pub(super) fn touch_lost(&mut self, why: &str) {
        if !self.shell.armed {
            // (a finger waited out since coming to the front: it is off the glass now)
            self.shell.armed = true;
            self.shell.held = false;
            self.shell.swallow = false;
            return;
        }
        if !self.shell.held && !self.shell.swallow {
            return;
        }
        if self.shell.top.held() {
            self.top_touch(0, 0, false, sys::now_ns());
            return;
        }
        crate::log!("touch: {}, the finger is let go at {},{}", why, self.shell.last_xy.0, self.shell.last_xy.1);
        self.shell.swallow = false;
        let now = sys::now_ns();
        if let Some(m) = self.shell.motion.as_mut().filter(|m| m.has_contact()) {
            m.cancel(now);
            self.shell.held = false;
            return;
        }
        if self.shell.lip.is_some() {
            self.lip_cancel();
            self.shell.held = false;
            return;
        }
        let (x, y) = self.shell.last_xy;
        self.touch_at(x, y, false, now);
        self.shell.held = false;
    }

    /// The drag up from the bottom edge on the agent's screen is recognised: Display takes the
    /// screen as the liquid's outline at the finger's p (protocol.rs SCREEN_LIP). False: it
    /// draws no liquid here (the caller goes to Home at once).
    fn lip_begin(&mut self, i: usize, owner: u32, lip: super::app_motion::Lip) -> bool {
        // (caught on its way back before the page was in the surface: Home's frame is there)
        let back = self.shell.lip_back.take().filter(|&(o, _)| o == owner);
        let way = lip.way();
        let Some(p) = lip_call(LIP_HOLD, way, false, true) else {
            self.shell.lip_back = back;
            return false;
        };
        let mut hold = LipHold { owner, lip, base: p - way, home_shown: back.is_some() };
        hold.lip.p = p;
        match self.lip_switch(i, &mut hold, p) {
            Some(true) => hold.lip.p = lip_call(LIP_HOLD, way, false, true).unwrap_or(p),
            Some(false) => {}
            None => return false,
        }
        self.shell.lip = Some(hold);
        true
    }

    /// Before the outline at `next` is drawn, the surface holds what is seen with it: the
    /// agent's page from LIP_PAGE_FROM up (seen through the outline), Home's frame below
    /// LIP_HOME_BELOW (seen round it). While it changes, the outline stands over all of the
    /// screen in the tone (LIP_COVER), so neither is ever seen where the other belongs. Some(true):
    /// it changed (the outline at `next` is to be printed at once); None: Display let go of it.
    fn lip_switch(&mut self, i: usize, hold: &mut LipHold, next: f32) -> Option<bool> {
        let to_page = hold.home_shown && next >= LIP_PAGE_FROM;
        let to_home = !hold.home_shown && next < LIP_HOME_BELOW && self.home_surface().is_some();
        if !(to_page || to_home) {
            return Some(false);
        }
        lip_call(LIP_HOLD, LIP_COVER - hold.base, false, true)?;
        if self.lip_show(if to_page { Some(i) } else { self.home }) {
            hold.home_shown = to_home;
        }
        Some(true)
    }

    /// The finger holding the agent's screen (app `i`) moved or let go. While it drags, the
    /// screen follows it (agent.js `p.set(clamp(1 + dy / span(), 0.02, 1.02))`), Display
    /// printing the outline once a panel frame (at once where what is under it changes). Let
    /// go, where the throw would carry it short of 0.72 it closes from where it stands at the
    /// hand's speed and only then does Home come in front; otherwise it goes back to 1 with
    /// the hand's speed and the agent stays.
    fn lip_contact(&mut self, i: usize, mut hold: LipHold, x: i32, y: i32, down: bool, now: u64) {
        if let Some(lift) = hold.lip.jumped(x, y, now).filter(|_| down) {
            // another finger (a palm, the other hand): the swipe lets go where it was last seen,
            // as any app's does (app_motion `Edge::Jumped`), and this report is a press of its own
            crate::log!("agent screen: another finger at {},{}", x, y);
            let (lx, ly) = hold.lip.last();
            self.lip_contact(i, hold, lx, ly, false, lift);
            self.touch_at(x, y, true, now);
            return;
        }
        // (a lift is where the finger last was: its own report need not carry a place)
        self.shell.last_xy = if down { (x, y) } else { hold.lip.last() };
        self.shell.held = down;
        if down {
            if !hold.lip.moved(x, y, now) {
                // (a move along the edge only: its sample is kept, the hand's speed reads it)
                self.shell.lip = Some(hold);
                return;
            }
            let way = hold.lip.way();
            let next = (hold.base + way).clamp(0.02, 1.02);
            let held = match self.lip_switch(i, &mut hold, next) {
                Some(changed) => lip_call(LIP_HOLD, way, false, changed),
                None => None,
            };
            let Some(p) = held else {
                // Display let go of it (the screen covered, turned off): the page whole again,
                // and the rest of this contact is no one's (the agent never had its press)
                self.shell.lip = None;
                self.shell.swallow = true;
                self.lip_show(Some(i));
                return;
            };
            hold.lip.p = p;
            self.shell.lip = Some(hold);
            return;
        }
        self.shell.lip = None;
        // decided as any app's swipe is (app_motion `decide`)
        let d = hold.lip.decision(now);
        let (shuts, v) = hold.lip.release(now);
        let closes = shuts && self.home.is_some_and(|h| h != i) && self.home_surface().is_some();
        let (moves, last_y) = hold.lip.moves();
        crate::log!(
            "agent screen let go at p {} at {} p/s (thousandths): {} ({}, rise {} px at {} {} px/s, {} moves, the last at row {} {} ms before the lift, ring={})",
            (hold.lip.p * 1000.0) as i32, (v * 1000.0) as i32, if closes { "closes" } else { "back" },
            d.why, d.rise as i32, d.vx as i32, d.vy as i32, moves, last_y, d.quiet_ms, if self.ring.live() { "live" } else { "off" },
        );
        if closes {
            // the closing from where it stands; Home's frame under it, if the surface does not
            // hold it yet (Display holds the closing whole until it comes)
            lip_call(LIP_CLOSE, v, hold.home_shown, true);
            if !hold.home_shown {
                self.lip_show(self.home);
            }
            self.hand_to_home();
        } else if hold.home_shown && hold.lip.p < LIP_HOME_BELOW {
            // back over Home, seen round the outline until it covers the screen again: the page
            // goes into the surface then (`lip_tick`), and is seen through the outline from then
            lip_call(LIP_BACK, v, false, true);
            // (and a refresh more: what is seen of the outline is the picture before)
            let t = super::app_motion::Lip::back_after(hold.lip.p, v, LIP_HOME_BELOW).unwrap_or(0.0) + 1.0 / 60.0;
            self.shell.lip_back = Some((hold.owner, sys::now_ns() + (t * 1e9) as u64));
        } else {
            // the agent's latest page in the surface before the outline lets it be seen again
            self.lip_show(Some(i));
            lip_call(LIP_BACK, v, true, true);
        }
    }

    /// The agent's screen going back to 1 over Home: once its outline covers the screen, the
    /// agent's page goes into the surface (Display sees it through the outline from then).
    fn lip_tick(&mut self, now: u64) {
        let Some((owner, due)) = self.shell.lip_back else { return };
        let page = (0..MAX_APPS).find(|&n| self.apps[n].as_ref().is_some_and(|a| a.pid == owner));
        if page.is_none() || self.foreground != page || !self.focused || super::trusted_ui::covers() {
            self.shell.lip_back = None;
            return;
        }
        if now >= due {
            self.shell.lip_back = None;
            self.lip_show(page);
        }
    }

    /// The finger holding the agent's screen is forgotten (system UI covers the screen): the
    /// screen goes back to 1 and its page is in the surface again.
    pub(super) fn lip_cancel(&mut self) {
        let back = self.shell.lip_back.take();
        let Some(hold) = self.shell.lip.take() else {
            if let Some((owner, _)) = back {
                let page = (0..MAX_APPS).find(|&n| self.apps[n].as_ref().is_some_and(|a| a.pid == owner));
                self.lip_show(page);
            }
            return;
        };
        let page = (0..MAX_APPS).find(|&n| self.apps[n].as_ref().is_some_and(|a| a.pid == hold.owner));
        if hold.home_shown {
            self.lip_show(page);
        }
        lip_call(LIP_BACK, 0.0, true, true);
    }

    /// The screen went off (focus lost) while a finger held the agent's screen or it went back:
    /// Display, off, lets it go back to 1 itself, and the page is put in the surface again when
    /// the screen comes back (mod.rs: `refresh` of the app in front). Nothing held stays to
    /// keep the agent's frames from the screen, or to take the next finger for this one.
    pub(super) fn lip_forget(&mut self) {
        if self.shell.lip.take().is_some() && self.shell.held {
            // (still on the glass: the rest of its contact is no one's until it lifts, never a
            // move without its press on the agent)
            self.shell.held = false;
            self.shell.swallow = true;
        }
        self.shell.lip_back = None;
    }

    /// App `from`'s last frame, all of it, into the surface Display shows under the agent's
    /// outline (held from the bottom edge), and handed over. False: it has no frame.
    fn lip_show(&self, from: Option<usize>) -> bool {
        let Some(s) = from.and_then(|n| self.apps[n].as_ref()).and_then(|a| a.surface.as_ref()).filter(|s| s.has_frame) else { return false };
        // Display may still show the back surface for the rest of the panel's frame (at most a
        // few milliseconds): this frame decides what the outline is drawn over, so it waits
        let dst = loop {
            if let Some(fb) = super::scanout::target(0, 0, WIDTH as u32, HEIGHT as u32) {
                break fb;
            }
            sys::pause();
        };
        s.copy_span(s.shown as usize * BUFFER_BYTES, dst, STRIDE * HEIGHT);
        super::scanout::wrote(0, 0, WIDTH as u32, HEIGHT as u32);
        if let Some(app) = from.and_then(|n| self.apps[n].as_ref()) {
            super::scanout::mark_clean_current(app.pid, s.presents, s.shown);
        }
        super::scanout::show();
        true
    }

    /// Refresh the cached parsed `/tmp/.home-tiles` if its raw contents changed.
    fn sync_home_tiles(&mut self) {
        let cache = &mut self.shell.home_tiles;
        if self.fs.with(HOME_TILES, |d| cache.sync(Some(d))).is_none() {
            cache.sync(None);
        }
    }

    /// Where application `i` goes when it is left (places.rs: back to where it came from). Its sign is the one Home shows for it
    /// now (its list, written whenever something came in front of it: after a scroll, a resize in edit
    /// mode), else the one it was opened from.
    pub(super) fn way_of(&mut self, i: usize, owner: u32) -> super::places::Way {
        self.sync_home_tiles();
        let listed = self.shell.home_tiles.tiles.iter().find_map(|(path, t)| self.started_from(i, path).then_some(*t));
        let violet = self.started_from(i, super::places::VIOLET);
        match self.shell.places.way(owner, violet, listed) {
            // (the page it came out of is not there any more)
            super::places::Way::Page { of, .. } if self.on_page(of).is_none() => {
                self.shell.places.over(owner);
                self.shell.places.way(owner, violet, listed)
            }
            way => way,
        }
    }

    /// Application `n`, which has just come in front, came out of the right side: it goes back there.
    pub(super) fn from_the_side(&mut self, n: usize) {
        if let Some(pid) = self.apps[n].as_ref().map(|a| a.pid) {
            self.shell.places.comes(pid, super::places::Place::Side);
        }
    }

    /// The tile it goes home into, if it goes into one.
    fn home_tile(&mut self, i: usize, owner: u32) -> Option<super::app_motion::Tile> {
        match self.way_of(i, owner) {
            super::places::Way::Sign(tile) => Some(tile),
            _ => None,
        }
    }

    /// Home's ground (0xAARRGGBB), the first line of its list of tiles ("ground 0x..."): the
    /// tile's place is filled with it while the app's window is away from it.
    pub(super) fn home_ground(&mut self) -> Option<u32> {
        self.sync_home_tiles();
        self.shell.home_tiles.ground
    }

    /// Active fill color when clearing before an app's first frame, falling back to `LAUNCH_GROUND`.
    pub(super) fn launch_ground(&mut self) -> u32 {
        let path = self.foreground.and_then(|i| self.apps[i].as_ref()).map(|a| a.path.clone());
        let own = path.and_then(|path| self.known_ground(&path));
        own.or_else(|| self.active_ground()).unwrap_or(LAUNCH_GROUND)
    }

    /// The ground of the page application `i` shows: beside what stands on it, 3 pt in from each side, two of three points
    /// agreeing (as Display sees the agent's).
    fn page_ground(&self, i: usize) -> Option<u32> {
        let s = self.apps[i].as_ref()?.surface.as_ref().filter(|s| s.has_frame)?;
        let at = |x: usize, y: usize| unsafe { (s.byte(s.shown as usize * BUFFER_BYTES + y * STRIDE + x * 4) as *const u32).read_volatile() } | 0xff00_0000;
        let (a, b, c) = (at(6, 600), at(6, 1000), at(713, 800));
        if a == b || a == c { Some(a) } else { (b == c).then_some(b) }
    }

    /// The corner of Home's tiles (device px), from its list of tiles ("corner N").
    fn home_corner(&mut self) -> Option<i32> {
        self.sync_home_tiles();
        self.shell.home_tiles.corner
    }

    /// Release any held multi-touch slots when leaving the foreground or covered by system UI.
    fn release_mt_slots(&mut self, now: u64) {
        let mt_app = self.foreground.filter(|&i| self.apps[i].as_ref().is_some_and(|a| a.multitouch));
        for id in 0..16usize {
            if let Some((x, y)) = self.shell.mt_slots[id].take() {
                if let Some(i) = mt_app {
                    self.event(i, InputEvent {
                        timestamp_us: now / 1000,
                        kind: EVENT_TOUCH_SLOT_UP,
                        code: id as u16,
                        x,
                        y,
                        value: 0,
                    });
                }
            }
        }
    }

    /// Apply one poll/ring batch of primary reports plus optional multi-touch slot snapshots.
    pub fn apply_touch_batch(&mut self, reports: &[(i32, i32, bool, Option<u8>)], slots: Option<&[super::touch::MultiSlot]>, now: u64) {
        for &(x, y, down, slot_id) in reports {
            self.touch_with_slot(x, y, down, slot_id, slots.is_none(), now);
        }
        if let Some(mt) = slots {
            self.touch_slots(mt, now);
        }
    }

    /// Deliver multi-touch slot changes (`EVENT_TOUCH_SLOT_*`) to an opted-in foreground app.
    pub fn touch_slots(&mut self, slots: &[super::touch::MultiSlot], now: u64) {
        if self.shell.top.held() {
            return;
        }
        let active_count = slots.iter().filter(|s| s.down).count() as i32;
        if active_count > 0 {
            self.last_touch_ns = now;
        }
        if !self.shell.armed || self.shell.replacement.is_some() {
            return;
        }
        if !self.focused || super::trusted_ui::covers() {
            self.release_mt_slots(now);
            return;
        }
        let Some(i) = self.foreground else {
            self.shell.mt_slots = [None; 16];
            return;
        };
        // (with the band over the app, a press that reaches here from the band was handed over)
        if self.shell.in_band && !cfg!(band_over_app) {
            return;
        }
        if !self.apps[i].as_ref().is_some_and(|a| a.multitouch) {
            self.shell.mt_slots = [None; 16];
            return;
        }
        let t = now / 1000;
        let mut seen = [false; 16];
        for s in slots {
            let idx = s.id as usize;
            if idx >= 16 {
                continue;
            }
            seen[idx] = true;
            let value = active_count | ((s.p as i32) << 8);
            if s.down {
                match self.shell.mt_slots[idx] {
                    None => {
                        self.shell.mt_slots[idx] = Some((s.x, s.y));
                        self.event(i, InputEvent { timestamp_us: t, kind: EVENT_TOUCH_SLOT_DOWN, code: s.id as u16, x: s.x, y: s.y, value });
                    }
                    Some(prev) if prev != (s.x, s.y) => {
                        self.shell.mt_slots[idx] = Some((s.x, s.y));
                        self.event(i, InputEvent { timestamp_us: t, kind: EVENT_TOUCH_SLOT_MOVE, code: s.id as u16, x: s.x, y: s.y, value });
                    }
                    Some(_) => {}
                }
            } else if let Some((px, py)) = self.shell.mt_slots[idx].take() {
                let (ux, uy) = if s.x == 0 && s.y == 0 { (px, py) } else { (s.x, s.y) };
                self.event(i, InputEvent { timestamp_us: t, kind: EVENT_TOUCH_SLOT_UP, code: s.id as u16, x: ux, y: uy, value });
            }
        }
        for id in 0..16usize {
            if !seen[id] {
                if let Some((px, py)) = self.shell.mt_slots[id].take() {
                    self.event(i, InputEvent { timestamp_us: t, kind: EVENT_TOUCH_SLOT_UP, code: id as u16, x: px, y: py, value: active_count });
                }
            }
        }
    }

    /// A touch change from Runtime or the interrupt ring, in screen pixels.
    pub fn touch(&mut self, x: i32, y: i32, down: bool) {
        self.touch_with_slot(x, y, down, None, false, sys::now_ns());
    }

    /// A touch change, and when it was most likely made (`at`: a batch of reports read together
    /// is spread back at the controller's pace, app_motion `report_time`): the Home gesture
    /// reads the finger's speed from these times.
    pub fn touch_at(&mut self, x: i32, y: i32, down: bool, at: u64) {
        self.touch_with_slot(x, y, down, None, false, at);
    }

    /// The same with the primary contact's multi-touch slot (`slot_id`, where Display names it)
    /// and, with no slot snapshots this batch (`emit_mt`), its slot event for an app that asked
    /// for several fingers (violet::enable_multitouch).
    pub(super) fn touch_with_slot(&mut self, x: i32, y: i32, down: bool, slot_id: Option<u8>, emit_mt: bool, now: u64) {
        // Display keeps every touch of a prompt, the passcode pad, the lock
        // screen and the band (system/compositor/server.rs): this is one of
        // the app's or the app list's.
        // A finger on the glass (the idle samples between touches do not count).
        if down {
            self.last_touch_ns = now;
        }
        if self.shell.replacement.is_some() {
            if super::replacement::Replacement::home_contact(x, y, down) {
                self.show_home();
            }
            self.shell.arm_with(down);
            return;
        }
        if !self.shell.armed {
            self.shell.armed = !down;
            self.shell.held = down;
            return;
        }
        // a contact the system ended while the finger was down: no one's until it lifts
        if super::app_motion::swallowed(&mut self.shell.swallow, down) {
            self.shell.held = false;
            return;
        }
        let Some(i) = self.foreground else {
            if down && !self.shell.held {
                self.shell_tap(x, y);
            }
            self.shell.held = down;
            return;
        };
        if self.top_touch(x, y, down, now) { return; }
        if self.home_contact(i, x, y, down, now) { return; }
        // Holding the top edge for a second returns to the app list.
        if down && !self.shell.held {
            self.shell.down_at = Some((x, y, now));
            self.shell.in_band = (y as u32) < super::sysui::BAND_H;
        }
        // Touch is sampled continuously; only changes reach the app: a press,
        // a finger that moved, a release. (Every idle sample used to arrive
        // as another TOUCH_UP, waking the app in front ~250 times a second.)
        let kind = match (down, self.shell.held) {
            (true, false) => EVENT_TOUCH_DOWN,
            (true, true) if (x, y) != self.shell.last_xy => EVENT_TOUCH_MOVE,
            (true, true) => return,
            (false, true) => EVENT_TOUCH_UP,
            (false, false) => return,
        };
        // A lift keeps real lift coordinates when provided; fall back to `last_xy` only for
        // controllers (QEMU/Goodix) that emit (0, 0) on release.
        let (x, y) = if kind == EVENT_TOUCH_UP && x == 0 && y == 0 { self.shell.last_xy } else { (x, y) };
        self.shell.last_xy = (x, y);
        // (with the band over the app, Display keeps a press held on the band and says so with
        // EV_HOME; one that reaches here was handed over as the app's, a pull from the top edge)
        if let (false, Some((_, sy, t)), false) = (down, self.shell.down_at, cfg!(band_over_app)) {
            if sy < 48 && now - t > 1_000_000_000 {
                self.shell.held = false;
                self.shell.down_at = None;
                // On the closing movement into its tile (os/shell.js: the band held, close()).
                if self.close_to_home() {
                    return;
                }
                // Through set_foreground, so the app's grace counts from now (lifecycle.rs).
                self.set_foreground(None);
                self.show_home();
                return;
            }
        }
        self.shell.held = down;
        // A press that began on the band is the system's (holding it goes Home). With the band
        // over the app Display has already decided: one that reaches here is the app's.
        if self.shell.in_band && !cfg!(band_over_app) {
            return;
        }
        if self.home == Some(i) {
            let trail = &mut self.shell.top.trail;
            match kind {
                EVENT_TOUCH_DOWN => trail.down(now / 1000, x, y),
                EVENT_TOUCH_MOVE => trail.moved(now / 1000, x, y),
                _ => trail.up(now / 1000),
            }
            self.motion_soon(x, y, kind, now);
        }
        self.event(i, InputEvent { timestamp_us: now / 1000, kind, code: 0, x, y, value: 0 });
        if emit_mt && self.apps[i].as_ref().is_some_and(|a| a.multitouch) {
            if let Some(sid) = slot_id.filter(|&id| (id as usize) < 16) {
                let mt_kind = match kind {
                    EVENT_TOUCH_DOWN => EVENT_TOUCH_SLOT_DOWN,
                    EVENT_TOUCH_MOVE => EVENT_TOUCH_SLOT_MOVE,
                    _ => EVENT_TOUCH_SLOT_UP,
                };
                self.shell.mt_slots[sid as usize] = if down { Some((x, y)) } else { None };
                self.event(i, InputEvent { timestamp_us: now / 1000, kind: mt_kind, code: sid as u16, x, y, value: i32::from(down) });
            }
        }
    }

    pub fn event(&mut self, i: usize, e: InputEvent) {
        if self.foreground == Some(i) && matches!(e.kind, EVENT_TOUCH_DOWN | EVENT_TOUCH_MOVE | EVENT_TOUCH_UP) {
            self.shell.top.waits.felt(sys::now_ns());
        }
        if self.foreground == Some(i) && matches!(e.kind, EVENT_TOUCH_DOWN | EVENT_TOUCH_UP) {
            let now = sys::now_ns();
            self.frames.input_delivered(now);
            self.shm.note_touch_delivered(now);
        }
        if self.foreground == Some(i) && e.kind == EVENT_LIFECYCLE && e.value == LIFECYCLE_FOCUS_GAINED {
            self.frames.focus_at = Some(sys::now_ns());
        }
        if let Some(app) = self.apps[i].as_mut() {
            if app.events.len() < 256 {
                app.events.push_back(e);
            }
        }
    }
    /// Make `next` the app in front (None: the app list). The app that was in
    /// front hears FOCUS_LOST, so it stops drawing and recording.
    pub(super) fn cancel_location(&mut self) { self.location.cancel(); }

    pub fn set_foreground(&mut self, next: Option<usize>) {
        self.front(next, false);
    }

    /// set_foreground; `keep`: the movements under way go on (they are the caller's to end).
    fn front(&mut self, next: Option<usize>, keep: bool) {
        if self.foreground == next {
            return;
        }
        self.shell.replacement = None;
        super::usb_serial::revoke();
        self.app_api.cancel_current();
        let now = sys::now_ns();
        self.shell.before = self.foreground.and_then(|f| self.apps[f].as_ref().map(|a| (f, a.pid)));
        if let Some(f) = self.foreground {
            if let Some(app) = self.apps[f].as_mut() {
                app.used_ns = now;
                self.lifecycle(f, LIFECYCLE_FOCUS_LOST);
            }
            self.note_ground(f);
        }
        if let Some(app) = next.and_then(|n| self.apps[n].as_mut()) {
            app.used_ns = now;
            // opened: from now on it is running for Home
            app.warm = false;
        }
        // a finger the system holds in the edge strip (undecided, or holding a window) whose
        // movement ends here: the rest of its contact is no one's until it lifts (never a move
        // without its press on the next app)
        let edge_held = self.shell.held && self.shell.motion.is_some_and(|m| m.has_contact());
        if !keep {
            self.shell.motion = None;
        } else if edge_held {
            if let Some(m) = self.shell.motion.as_mut() {
                m.cancel(now);
            }
        }
        // a finger holding the agent's screen holds it no longer (Display closes it from where
        // it stood when it hears the agent is not in front); still on the glass, the rest of its
        // contact is no one's (never a press mid-screen on the next app) until it lifts
        if (self.shell.lip.take().is_some() || edge_held) && self.shell.held {
            self.shell.held = false;
            self.shell.swallow = true;
        }
        self.shell.lip_back = None;
        self.shell.under = None;
        self.location.cancel();
        self.shell.mt_slots = [None; 16];
        self.foreground = next;
        // (with a window on its way there it is over once that has landed: a finger may take it and open it again)
        if !keep && (next.is_none() || next == self.home) {
            self.shell.places.home();
        }
        super::scanout::page_is_the_agents(next.is_some_and(|n| self.started_from(n, super::appstore::INSTALLER)));
        self.top_front();
    }
    /// App memory in KiB: the pool left, and per running app its pages plus its
    /// screen surface, its page tables and lifecycle state (mod.rs). Every
    /// app's only for an app with the system capability (and "@sys memory"
    /// over USB); any other app sees its own.
    pub fn memory_report(&self, i: usize) -> String {
        self.lifecycle_report((!self.holds(i, Cap::System)).then_some(i))
    }
    fn holds_mic(&self, i: usize) -> bool {
        self.apps[i].as_ref().is_some_and(|a| {
            a.fds.iter().flatten().any(|f| matches!(f.borrow().kind, Kind::Mic { revoked: false, .. }))
        })
    }
    /// The app allowed to keep the microphone when it is not in front (the
    /// voice agent), while it holds it.
    pub fn background_listener(&self) -> Option<usize> {
        // The microphone from behind other apps takes the system capability too (policy.rs).
        (0..MAX_APPS).find(|&n| {
            self.apps[n].is_some()
                && super::mic_policy::allow_background_mic(self.holds(n, Cap::System), self.holds(n, Cap::Mic))
                && self.holds_mic(n)
        })
    }
    /// Keep Runtime's `MIC_KEEP_ASLEEP` aligned with whether an authorized
    /// background listener still holds `/dev/violet/mic`.
    pub fn sync_mic_keep_asleep(&self) {
        if !self.audio {
            return;
        }
        let bg = self.background_listener().is_some();
        let stop = self.power.asleep || super::trusted_ui::covers() || !self.focused;
        mic::sync_keep_asleep(bg, stop);
    }
    /// Revoke all open microphone descriptors for `owner`: stops hardware
    /// capture immediately when no authorized reader remains and wakes any
    /// thread blocked reading or polling them.
    pub fn revoke_mic(&mut self, owner: &str) {
        let mut revoked_any = false;
        for app in self.apps.iter().flatten() {
            if app.owner != owner {
                continue;
            }
            for f in app.fds.iter().flatten() {
                if let Ok(mut b) = f.try_borrow_mut() {
                    if let Kind::Mic { revoked, .. } = &mut b.kind {
                        if !*revoked {
                            *revoked = true;
                            mic::close();
                            revoked_any = true;
                        }
                    }
                }
            }
        }
        if revoked_any {
            self.sync_mic_keep_asleep();
            self.waits.full();
        }
    }
    pub(super) fn apps_changed(&mut self) {
        self.fs.mark_twin_dirty();
        self.sync_twin_dirty();
        self.shell.dirty = true;
        for i in 0..self.apps.len() {
            if self.apps[i].is_some() {
                self.lifecycle(i, LIFECYCLE_APPS_CHANGED);
            }
        }
    }

    pub fn lifecycle(&mut self, i: usize, value: i32) {
        // Revoke before notifying/parking client workers. Family helpers share
        // their foreground parent's lifecycle, including a separate GPU process.
        if value==LIFECYCLE_FOCUS_LOST||value==LIFECYCLE_FOCUS_GAINED {
            let root=self.root(i);
            for n in 0..MAX_APPS {
                if self.apps[n].is_none() || self.root(n) != root { continue; }
                if value == LIFECYCLE_FOCUS_LOST { super::gpu::suspend_owner(n); }
                else { super::gpu::resume_owner(n); }
            }
            if value==LIFECYCLE_FOCUS_LOST{super::gpu::retry_retirements();super::gpu::clear_stage_cache();}
        }
        let now_ns = sys::now_ns();
        let now = now_ns / 1000;
        if value == LIFECYCLE_FOCUS_LOST && self.foreground == Some(i) {
            self.app_api.cancel_current();
            self.release_mt_slots(now_ns);
        }
        if value == LIFECYCLE_FOCUS_LOST && self.audio {
            // An app that leaves the front stops recording, as with any app,
            // unless the agent is listening from the background (Home shows it).
            if self.background_listener().is_none() {
                request(EXECUTE, MICROPHONE, MIC_OFF);
            } else if Some(i) == self.background_listener() {
                crate::log!("the agent keeps listening in the background");
            }
        }
        if value == LIFECYCLE_FOCUS_GAINED && self.audio {
            // An app back in front that still holds the microphone hears again.
            if self.holds_mic(i) {
                mic::resume(self.background_listener().is_some());
            }
        }
        if value == LIFECYCLE_FOCUS_LOST && self.camera {
            // And its camera: an app may only watch while it is on screen.
            camera::want(false);
        }
        self.event(i, InputEvent { timestamp_us: now, kind: EVENT_LIFECYCLE, code: 0, x: 0, y: 0, value });
    }

    // (9 Dec, night, the owner: the agent opens with "a hard top edge") what stands on the screen before an
    // app's first frame: Studio's white ground, which every app is drawn on (was the old ivory, which stood
    // as a band over the top wherever the first frame did not reach)
    /// Show the buffer an app presented last, after it comes back to the front.
    pub fn refresh(&mut self, i: usize) {
        if self.shell.replacement.is_some() && self.foreground == Some(i) { return; }
        // (one that has drawn nothing yet, or nothing in this look, has none: what lies in its buffer is not its page)
        let shown = self.apps[i].as_ref().and_then(|a| a.surface.as_ref()).filter(|s| s.has_frame).map(|s| s.shown);
        match shown {
            Some(b) => self.show_frame(i, PresentRect { x: 0, y: 0, width: WIDTH as u32, height: HEIGHT as u32, buffer_index: b, flags: 0 }),
            // An app that only draws on the GPU has nothing here to show again.
            // After a question or a passcode its last picture is still there.
            #[cfg(fogona_vulkan)]
            None if super::gpu::still_shows(self, i, super::scanout::latest_index()) => {}
            None => {
                let bg = self.launch_ground();
                fill(0, 0, WIDTH, HEIGHT, bg);
            }
        }
    }

    /// Application `i` drew a frame, `r` of it new.
    pub fn present(&mut self, i: usize, r: PresentRect) {
        if self.is_top(i) {
            return; // (its frames come with their place: syscall.rs, topedge.rs)
        }
        if let Some(s) = self.apps[i].as_mut().and_then(|a| a.surface.as_mut()).filter(|_| r.buffer_index <= 1) {
            s.presents = s.presents.wrapping_add(1);
            self.motion_presented(i, &r);
        }
        self.show_frame(i, r);
        self.violet_drew(i);
    }

    /// `r` of the frame application `i` has in buffer `r.buffer_index` is shown, if it is the one in front.
    fn show_frame(&mut self, i: usize, mut r: PresentRect) {
        if let Some(full) = self.on_hotswap_present(i, r.buffer_index) {
            r = full;
        }
        let on_glass = self.on_glass() == Some(i);
        let on_screen = self.focused && on_glass;
        // (focused aside, it would have been shown: a frame the screen then lacks)
        let whole_dropped = !self.focused && !self.power.asleep && on_glass && !super::trusted_ui::covers()
            && r.width as usize >= WIDTH && r.height as usize >= HEIGHT;
        let Some(app) = self.apps[i].as_mut() else { return };
        let Some(s) = app.surface.as_mut() else { return };
        if on_screen && self.shell.replacement.as_ref().is_some_and(|r| r.first_frame(app.pid)) {
            r.x = 0; r.y = 0; r.width = WIDTH as u32; r.height = HEIGHT as u32;
        }
        if r.buffer_index > 1 {
            return;
        }
        s.shown = r.buffer_index;
        let first = !core::mem::replace(&mut s.has_frame, true);
        if !on_screen {
            if whole_dropped {
                crate::log!("present: the whole frame of the app in front dropped (not focused)");
            }
            s.pending = None;
            s.copy = None;
            // (one that was started ahead, mod.rs `warm_tick`, believes that it is in front and would draw on for nobody: Music, which
            // holds the speaker and so is never frozen, drew 80 pictures a second. It has its first one now, and hears that it is behind)
            if first && self.apps[i].as_ref().is_some_and(|a| a.warm) {
                self.event(i, InputEvent { timestamp_us: sys::now_ns() / 1000, kind: EVENT_LIFECYCLE, code: 0, x: 0, y: 0, value: LIFECYCLE_FOCUS_LOST });
            }
            self.on_hotswap_flushed(i);
            self.on_overlay_flushed(i);
            return;
        }
        if self.turn_has(i, &r) {
            self.on_hotswap_flushed(i);
            self.on_overlay_flushed(i);
            return;
        }
        let Some(s) = self.apps[i].as_mut().and_then(|a| a.surface.as_mut()) else { return };
        let x0 = r.x.min(WIDTH as u32);
        let x1 = r.x.saturating_add(r.width).min(WIDTH as u32);
        let y0 = r.y.min(HEIGHT as u32);
        let y1 = r.y.saturating_add(r.height).min(HEIGHT as u32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // (and what the phone's top edge wants laid again: the page is whole now, toplayer.rs `Waits`)
        let [x0, y0, x1, y1] = self.shell.top.waits.drew(sys::now_ns()).map_or([x0, y0, x1, y1], |t| [x0.min(t[0]), y0.min(t[1]), x1.max(t[2]), y1.max(t[3])]);
        let union = |p: [u32; 4]| [p[0].min(x0), p[1].min(y0), p[2].max(x1), p[3].max(y1)];
        s.pending = Some(match s.pending {
            Some((p, since, took)) => (union(p), since, took),
            None => ([x0, y0, x1, y1], sys::now_ns(), 0),
        });
        s.copy = Some(s.copy.map_or([x0, y0, x1, y1], union));
        self.shell.motion_dirty = None;
        if self.flush_present(i) {
            self.on_hotswap_flushed(i);
            self.on_overlay_flushed(i);
        }
    }

    /// Copy app i's presented rows into the back surface once Display has
    /// given it back, then hand the frame to Display if the panel is clear
    /// of its rows (or has waited long enough). With Display copying the
    /// surface into scanout, Display's copy is the only one the panel can
    /// see, so the beam is checked just before it, and Display cleans each
    /// band of rows to memory as it copies (the model above). With the
    /// hardware layer Display changes surfaces between the panel's frames and
    /// the beam does not matter. True when nothing is left pending.
    pub fn flush_present(&mut self, i: usize) -> bool {
        let on_screen = self.focused && self.on_glass() == Some(i);
        let Some(app_entry) = self.apps[i].as_mut() else { return true };
        let pid = app_entry.pid;
        let Some(s) = app_entry.surface.as_mut() else { return true };
        if s.pending.is_none() {
            return true;
        }
        if !on_screen {
            s.pending = None;
            s.copy = None;
            return true;
        }
        // Into the back surface, row by row, page by page of the app's
        // buffer. Rows staged from a buffer the app has since left were
        // presented too: they are shown with the rest.
        if let Some([x0, y0, x1, y1]) = s.copy {
            let t = sys::now_ns();
            let full_screen = x0 == 0 && y0 == 0 && x1 == WIDTH as u32 && y1 == HEIGHT as u32;
            let carried_clean = !full_screen && super::scanout::carried_clean_for(pid, s.shown);
            let Some(fb) = super::scanout::target(x0, y0, x1, y1) else { return false };
            let base = s.shown as usize * BUFFER_BYTES;
            let turn = self.shell.turning.turn.as_ref().filter(|t| t.pid == pid);
            if let Some(turn) = turn {
                // (light turns into dark: the page as it was, or as much of the new one in it as there is by now)
                let page = super::stage::Whole { page: &moving::Shown(s), owner: pid, parts: &self.shell.moving.parts };
                for y in y0 as usize..y1 as usize {
                    // SAFETY: the writable back surface (scanout `target`), which nothing else writes meanwhile.
                    turn.row(y, x0 as usize, &page, unsafe { core::slice::from_raw_parts_mut((fb + y * STRIDE) as *mut u32, WIDTH) }.get_mut(x0 as usize..x1 as usize).unwrap_or_default());
                }
            }
            for y in (y0 as usize..y1 as usize).filter(|_| turn.is_none()) {
                let mut off = base + y * STRIDE + x0 as usize * 4;
                let end = base + y * STRIDE + x1 as usize * 4;
                let mut dst = fb + y * STRIDE + x0 as usize * 4;
                while off < end {
                    let n = (PAGE - off % PAGE).min(end - off);
                    sys::copy_words(dst as *mut u8, s.byte(off), n);
                    off += n;
                    dst += n;
                }
            }
            // (as a window lands: what the application is drawing just now is put there as it was last whole, stage.rs `Parts`)
            let part = super::motion_draw::Rect { x: x0 as i32, y: y0 as i32, w: (x1 - x0) as i32, h: (y1 - y0) as i32 };
            // SAFETY: the writable back surface, all of it (scanout `target`), which nothing else writes meanwhile.
            if turn.is_none() {
                self.shell.moving.parts.over(pid, part, unsafe { core::slice::from_raw_parts_mut(fb as *mut u32, WIDTH * HEIGHT) });
            }
            super::scanout::wrote(x0, y0, x1, y1);
            if turn.is_none() && (full_screen || carried_clean) {
                super::scanout::mark_clean_current(pid, s.presents, s.shown);
            }
            s.copy = None;
            if let Some(p) = s.pending.as_mut() {
                p.2 += sys::now_ns() - t;
            }
        }
        let Some(([x0, y0, x1, y1], since, copied)) = s.pending else { return true };
        // Every row the frame changed, those carried over from the other
        // surface included; never the band's, and none while system UI is
        // up. Handed over all the same: Display keeps it, the latest frame.
        let [_, wy0, _, wy1] = super::scanout::drawn().unwrap_or([x0, y0, x1, y1]);
        let rows = super::sysui::app_rows(wy0, wy1, super::trusted_ui::covers());
        let start = sys::now_ns();
        if let Some((ry0, ry1)) = rows {
            if !super::scanout::layered() && !super::scanout::double_buffered() && !self.beam.clear_of(ry0, ry1) && start - since < super::scanout::MAX_WAIT_NS {
                return false;
            }
        }
        s.pending = None;
        let shown = super::scanout::show();
        if rows.is_none() {
            return true;
        }
        let end = sys::now_ns();
        if shown.is_some() { self.replacement_presented(i); }
        if let Some(us) = shown {
            self.frames.compose.add(us as u64 * 1000);
        }
        self.frames.waited.add(start - since);
        // The present's cost: the copies to the surface and Display's composition.
        self.frames.presented(start.saturating_sub(copied), end, ((x1 - x0) * (y1 - y0)) as u64);
        true
    }

    pub(super) fn replacement_presented(&mut self, i: usize) {
        if self.focused && self.foreground == Some(i) && !self.power.asleep
            && !super::trusted_ui::covers() && !super::trusted_ui::locked()
            && self.apps[i].as_ref().is_some_and(|a| self.shell.replacement.as_ref()
                .is_some_and(|r| r.first_frame(a.pid))) {
            self.shell.replacement = None;
        }
    }

    /// Presents waiting for the panel to move on.
    pub fn flush_presents(&mut self) {
        for i in 0..MAX_APPS {
            if self.present_pending(i) && self.flush_present(i) {
                self.on_hotswap_flushed(i);
                self.on_overlay_flushed(i);
            }
        }
    }

    pub fn present_pending(&self, i: usize) -> bool {
        self.apps[i].as_ref().and_then(|a| a.surface.as_ref()).map_or(false, |s| s.pending.is_some())
    }

    /// The app's screen surface, created on first open.
    pub fn surface(&mut self, i: usize) -> Result<(), i32> {
        if self.apps[i].as_ref().unwrap().surface.is_some() {
            return Ok(());
        }
        // Pool pages the process manager shows this process at their pool
        // addresses, and the app may map: the only app pages this process sees.
        let n = 2 * BUFFER_BYTES / PAGE;
        while self.pool.available() < n && self.foreground == Some(i) && self.reclaim(None) {}
        let (pages, recycled) = super::memory::surface_with_recycled(i, n).map_err(|_| super::syscall::ENOMEM)?;
        if recycled {
            for &p in &pages {
                unsafe { core::ptr::write_bytes(super::pool::page_va(p) as *mut u8, 0, PAGE) };
            }
        }
        let pid = self.apps[i].as_ref().unwrap().pid;
        super::gpu::invalidate_pid(pid);
        self.apps[i].as_mut().unwrap().surface = Some(Surface { pages, shown: 0, has_frame: false, presents: 0, pending: None, copy: None });
        Ok(())
    }

    /// Map the surface into the app (mmap of /dev/violet/screen).
    pub fn map_surface(&mut self, i: usize, va: Va, len: Va, offset: u32) -> Result<(), i32> {
        self.surface(i)?;
        let app = self.apps[i].as_mut().unwrap();
        let pages = app.surface.as_ref().unwrap().pages.len();
        let first = offset as usize / PAGE;
        let count = usize::try_from(len).map_err(|_| super::syscall::EINVAL)?.div_ceil(PAGE);
        if first + count > pages {
            return Err(super::syscall::EINVAL);
        }
        app.space.map_surface(va, first, count)
    }

    /// Whether a wait can finish now, and with what result.
    pub fn ready(&mut self, i: usize, wait: &Wait) -> Option<i32> {
        match wait {
            // (Wait::Page: the loop wakes it when its fill lands, mod.rs `page_ins`.)
            Wait::Futex { .. } | Wait::Sleep | Wait::Frozen | Wait::Signal | Wait::Page => None,
            // (The loop ends these, mod.rs `gpu_tick` and `gpu_turns`.)
            #[cfg(fogona_vulkan)]
            Wait::GpuDraw { .. } | Wait::GpuTurn { .. } => None,
            Wait::Yield => Some(0),
            // Answered while its app was frozen (mod.rs `wake`); check_waiters skips frozen apps.
            Wait::Held { result } => Some(*result),
            // The prompt was answered or withdrawn: the call runs again, and policy has the answer.
            Wait::Consent { cap } => {
                let pid = self.apps[i].as_ref().map_or(0, |a| a.pid);
                (!super::trusted_ui::pending(pid, *cap)).then_some(super::trusted_ui::RESTART)
            }
            Wait::Present { result } => (!self.present_pending(i)).then_some(*result),
            Wait::Sync { id } => super::data::answer(*id, i),
            #[cfg(not(target_arch = "aarch64"))]
            Wait::File { .. } => Some(super::syscall::EIO),
            #[cfg(target_arch = "aarch64")]
            Wait::File { job, fd, buf, moves } => {
                let done = super::data::finished(*job)?;
                let f = self.file(i, *fd);
                Some(match done {
                    Err(e) => e,
                    Ok(super::data::Job::Read { at, out, .. }) => {
                        let app = self.apps[i].as_mut().unwrap();
                        if !app.space.write(&mut self.k, &mut self.pool, *buf, &out) {
                            return Some(super::syscall::EFAULT);
                        }
                        if let Some(f) = f.filter(|_| *moves) {
                            f.borrow_mut().offset = at + out.len() as u64;
                        }
                        out.len() as i32
                    }
                    Ok(super::data::Job::Write { h, data, done, end, .. }) => {
                        if done > 0 {
                            self.file_written(h, end - done as u64, &data[..done]);
                        }
                        if let Some(f) = f {
                            if *moves {
                                f.borrow_mut().offset = end;
                            }
                            if let Some(path) = f.borrow().kind.clone_path() {
                                self.fs.note_mutation(&path);
                            }
                        }
                        done as i32
                    }
                })
            }
            Wait::Vsync { after, ptr, hold_motion } => {
                // Off-screen GPU present paced while a shell motion hides the foreground app
                // (`hold_motion == true`): hold until the motion finishes (`app_shown() || !shell_moving()`)
                // or foreground changes, rather than waking every VSync to submit discarded 3D draws.
                if *hold_motion {
                    if self.foreground == Some(i) && !self.app_shown() && self.shell_moving() {
                        return None;
                    }
                    if self.app_shown() || !self.shell_moving() {
                        return Some(0);
                    }
                }
                if self.beam.frame <= *after {
                    return None;
                }
                let (ptr, info) = (*ptr, self.vsync_info());
                if ptr != 0 {
                    let app = self.apps[i].as_mut().unwrap();
                    app.space.write(&mut self.k, &mut self.pool, ptr, &info);
                }
                Some(0)
            }
            Wait::Audio { fd, buf, len } => {
                let r = self.write_audio(i, *fd, *buf, *len);
                (r != 0).then_some(r)
            }
            Wait::Connect { fd } => self.connect_result(i, *fd),
            Wait::Send { fd, buf, len } => {
                let r = self.write(i, *fd, *buf, *len, None);
                (r != super::syscall::EAGAIN).then_some(r)
            }
            Wait::SendMsg { fd, carrier, buf, len, rights } => {
                let Some(sock) = self.matching_carrier(i, *fd, carrier) else {
                    return Some(super::syscall::EBADF);
                };
                let r = self.write(i, *fd, *buf, *len, None);
                if r == super::syscall::EAGAIN {
                    return None;
                }
                if r >= 0 {
                    Self::push_unix_fds(&sock, rights.clone());
                }
                Some(r)
            }
            Wait::Read { fd, buf, len } => {
                let r = self.read_now(i, *fd, *buf, *len);
                (r != super::syscall::EAGAIN).then_some(r)
            }
            Wait::RecvFrom { fd, buf, len, name, name_len, flags } => {
                let r = self.recv_from(i, *fd, *buf, *len, *name, *name_len, *flags);
                (r != super::syscall::EAGAIN).then_some(r)
            }
            Wait::PacketVectors { fd, carrier, vectors, count, send } => {
                if self.matching_carrier(i, *fd, carrier).is_none() { return Some(super::syscall::EBADF); }
                match self.packet_vectors_call(i, *fd, *vectors, *count, *send, true) {
                    super::syscall::Outcome::Done(r) if r != super::syscall::EAGAIN => Some(r),
                    _ => None,
                }
            },
            Wait::PacketMessage { fd, carrier, msg, flags, send } => {
                if self.matching_carrier(i, *fd, carrier).is_none() { return Some(super::syscall::EBADF); }
                match self.message_call(i, *fd, *msg, *flags | 0x40, *send) {
                    super::syscall::Outcome::Done(r) if r != super::syscall::EAGAIN => Some(r),
                    _ => None,
                }
            },
            Wait::RecvMsg { fd, msg, flags } => match self.message_call(i, *fd, *msg, *flags | 0x40, false) {
                super::syscall::Outcome::Done(r) if r != super::syscall::EAGAIN => Some(r),
                _ => None,
            },
            Wait::Accept { fd, addr, len, flags } => {
                let r = self.accept_now(i, *fd, *addr, *len, *flags);
                (r != super::syscall::EAGAIN).then_some(r)
            }
            Wait::Poll { fds, ptr, time64: _ } => {
                let mut n = 0;
                let mut out = Vec::new();
                for &(fd, events) in fds {
                    let rev = self.poll_mask(i, fd) & (events as u32 | 0x18);
                    if rev != 0 {
                        n += 1;
                    }
                    out.push(rev as i16);
                }
                if n == 0 {
                    return None;
                }
                let app = self.apps[i].as_mut().unwrap();
                for (k, rev) in out.iter().enumerate() {
                    app.space.write(&mut self.k, &mut self.pool, ptr + 8 * k as Va + 6, &rev.to_le_bytes());
                }
                Some(n)
            }
            Wait::Epoll { epfd, events, max } => {
                let n = self.epoll_collect(i, *epfd, *events, *max);
                (n > 0).then_some(n)
            }
        }
    }

    /// VsyncInfo for SCREEN_IOC_WAIT_VSYNC / SCREEN_IOC_VSYNC_INFO: sequence,
    /// period in µs, and hardware VSync start in µs of CLOCK_MONOTONIC.
    pub fn vsync_info(&mut self) -> [u8; 16] {
        let now = super::sys::now_ns();
        self.beam.tick();
        let ts_us = self.beam.vsync_at(now).unwrap_or(self.beam.frame_ns) / 1000;
        let mut b = [0u8; 16];
        b[0..4].copy_from_slice(&(self.beam.frame as u32).to_le_bytes());
        b[4..8].copy_from_slice(&self.beam.period_us().to_le_bytes());
        b[8..16].copy_from_slice(&ts_us.to_le_bytes());
        b
    }

    pub(super) fn serial_in_front(&self, i: usize, pid: u32) -> bool {
        self.focused && self.foreground == Some(i) && !self.power.asleep
            && super::trusted_ui::usb_access()
            && self.apps[i].as_ref().is_some_and(|app| app.pid == pid)
            && !super::trusted_ui::locked() && !super::trusted_ui::covers()
    }

    /// poll(2) bits for a descriptor: POLLIN 1, POLLOUT 4, POLLHUP 0x10, POLLNVAL 0x20.
    pub fn poll_mask(&mut self, i: usize, fd: i32) -> u32 {
        let app = self.apps[i].as_ref().unwrap();
        let Some(Some(f)) = app.fds.get(fd as usize) else { return 0x20 };
        let f = f.borrow();
        match &f.kind {
            Kind::Events => {
                if app.events.is_empty() { 4 } else { 5 }
            }
            Kind::EventFd { count } => 4 | (*count > 0) as u32,
            Kind::Pipe { buffer, write: false, peer_open } => {
                let b = buffer.borrow();
                (!b.is_empty()) as u32 | if *peer_open.borrow() == 0 { 0x11 } else { 0 }
            }
            // Writable while a PIPE_BUF write fits (lifecycle.rs `pipe_room`); POLLERR with no reader.
            Kind::Pipe { buffer, write: true, .. } if Rc::strong_count(buffer) < 2 => 0xc,
            Kind::Pipe { buffer, write: true, .. } => {
                let room = super::lifecycle::pipe_room(buffer.borrow().len(), super::pipe_bytes(app), super::lifecycle::PIPE_BUF);
                if room > 0 { 4 } else { 0 }
            }
            #[cfg(target_arch = "aarch64")]
            Kind::Audio { interrupted, media, .. } if *interrupted != 0 => if *media { 0 } else { 8 },
            Kind::Audio { at, .. } => if pcm_room(*at) > 0 { 4 } else { 0 },
            Kind::Camera { seen } => (camera::frames() != *seen && self.focused && self.foreground == Some(i) && !super::trusted_ui::covers()) as u32,
            Kind::Mic { seen, revoked } => {
                if super::mic_policy::mic_fd_revoked(*revoked, self.holds(i, Cap::Mic)) {
                    0x18
                } else {
                    (mic::written() != *seen) as u32
                }
            }
            Kind::Hci { client } => super::hci::readable(*client) as u32 | if super::hci::writable(*client) { 4 } else { 0 },
            Kind::Bluetooth { client } => super::btlink::readable(*client) as u32 | 4,
            Kind::UsbSerial(port) => {
                if self.serial_in_front(i, port.pid) && self.holds(i, Cap::UsbSerial) { port.poll() } else { 0x18 }
            }
            Kind::Vpn { owner, claim } => {
                if app.pid == *owner && self.vpn_service(i) { super::net::vpn_poll(*owner, *claim) } else { 0x18 }
            },
            Kind::Seqpacket(end) => end.poll(),
            Kind::Udp { replies, slot, .. } => 4 | (!replies.is_empty() || slot.is_some_and(|s| self.net.rx_ready(s) > 0)) as u32,
            // A listener or a loopback connection (sockets.rs): a listener is
            // readable when a connection waits here or in Radio.
            Kind::Tcp { lo: Some(lo), slot, .. } => {
                let accepting = match lo {
                    super::loopback::Lo::Listen(l) => l.accepting,
                    _ => None,
                };
                // While Radio is handing one over, readable once it has.
                let net = match accepting {
                    Some(s) => self.net.state(s).0 != super::net::CONNECTING,
                    None => slot.is_some_and(|s| self.net.waiting(s) > 0),
                };
                lo.poll(net)
            }
            Kind::Tcp { slot: None, .. } => 4,
            Kind::Tcp { slot: Some(slot), .. } => {
                let net = &self.net;
                match net.state(*slot).0 {
                    super::net::CONNECTING => 0,
                    super::net::OPEN => (net.rx_ready(*slot) > 0) as u32 | if net.tx_space(*slot) > 0 { 4 } else { 0 },
                    // EOF is readable even after the ring drains. The peer's FIN
                    // closes only the read half; the send ring still has normal backpressure.
                    super::net::PEER_CLOSED => 1 | 0x2000 | if net.send_closed(*slot) { 0x10 | 4 }
                        else if net.tx_space(*slot) != 0 { 4 } else { 0 },
                    _ => 1 | 4 | 8 | 0x10,
                }
            }
            Kind::Epoll { .. } => 0,
            Kind::Sys { pending } | Kind::Bio { pending } => 4 | (!pending.is_empty()) as u32,
            _ => 5,
        }
    }

    pub fn epoll_collect(&mut self, i: usize, epfd: i32, events: Va, max: u32) -> i32 {
        let interest = {
            let app = self.apps[i].as_ref().unwrap();
            let Some(Some(f)) = app.fds.get(epfd as usize) else { return super::syscall::EBADF };
            let f = f.borrow();
            match &f.kind {
                Kind::Epoll { interest, .. } => interest.clone(),
                _ => return super::syscall::EINVAL,
            }
        };
        const EPOLLET: u32 = 1 << 31;
        let mut n = 0u32;
        let mut edges: Vec<(i32, u32)> = Vec::new();
        for (fd, mask, data) in interest {
            if n >= max {
                break;
            }
            let ready = self.poll_mask(i, fd) & (mask | 0x18);
            let mut rev = ready;
            if mask & EPOLLET != 0 {
                // Edge-triggered writability: an idle socket stays writable, and
                // Go's poller would wake for it forever. EPOLLOUT is reported
                // once, and again after a write would block (epoll_rearm). Input
                // stays level-triggered: readers drain until EAGAIN.
                const EPOLLOUT: u32 = 4;
                let last = self.epoll_reported(i, epfd, fd);
                rev = ready & !(last & EPOLLOUT);
                edges.push((fd, ready & EPOLLOUT));
            }
            if rev == 0 {
                continue;
            }
            // struct epoll_event on ARM EABI: u32 events, 4 bytes padding, u64 data.
            let mut bytes = [0u8; 16];
            bytes[..4].copy_from_slice(&rev.to_le_bytes());
            bytes[8..].copy_from_slice(&data.to_le_bytes());
            let app = self.apps[i].as_mut().unwrap();
            app.space.write(&mut self.k, &mut self.pool, events + 16 * Va::from(n), &bytes);
            n += 1;
        }
        if !edges.is_empty() {
            if let Some(Some(f)) = self.apps[i].as_ref().unwrap().fds.get(epfd as usize) {
                if let Kind::Epoll { reported, .. } = &mut f.borrow_mut().kind {
                    for (fd, ready) in edges {
                        match reported.iter_mut().find(|r| r.0 == fd) {
                            Some(r) => r.1 = ready,
                            None => reported.push((fd, ready)),
                        }
                    }
                }
            }
        }
        n as i32
    }

    /// A write to fd would block: report its writability again when it returns.
    pub fn epoll_rearm(&mut self, i: usize, fd: i32) {
        for f in self.apps[i].as_ref().unwrap().fds.iter().flatten() {
            if let Ok(mut f) = f.try_borrow_mut() {
                if let Kind::Epoll { reported, .. } = &mut f.kind {
                    reported.retain(|r| r.0 != fd);
                }
            }
        }
    }

    fn epoll_reported(&self, i: usize, epfd: i32, fd: i32) -> u32 {
        let Some(Some(f)) = self.apps[i].as_ref().unwrap().fds.get(epfd as usize) else { return 0 };
        match &f.borrow().kind {
            Kind::Epoll { reported, .. } => reported.iter().find(|r| r.0 == fd).map_or(0, |r| r.1),
            _ => 0,
        }
    }

    /// Read without blocking; EAGAIN when nothing is available yet.
    pub fn read_now(&mut self, i: usize, fd: i32, buf: Va, len: u32) -> i32 {
        if self.is_packet(i, fd) {
            if len == 0 { return 0; }
            return self.packet_plain(i, fd, buf, len, false, 0).map_or_else(|e| e, |r| r.value as i32);
        }
        use super::syscall::*;
        let f = match self.apps[i].as_ref().unwrap().fds.get(fd as usize) {
            Some(Some(f)) => f.clone(),
            _ => return EBADF,
        };
        let mut f = f.borrow_mut();
        let offset = f.offset;
        // Violet Shield judged a write-only open as a write only: it cannot read.
        let write_only = !super::shield::fd_reads(f.flags);
        let handle = f.handle();
        let _ = handle;
        let data: Vec<u8> = match &mut f.kind {
            Kind::UsbSerial(port) => {
                if write_only || !self.serial_in_front(i, port.pid) || self.quarantined(i) || !self.holds(i, Cap::UsbSerial) {
                    return EACCES;
                }
                match port.read(len as usize) { Ok(bytes) => bytes, Err(e) => return e }
            }
            Kind::File { .. } | Kind::Detached { .. } if write_only => return EBADF,
            #[cfg(target_arch = "aarch64")]
            Kind::File { .. } if handle.is_some() => match super::data::hread(handle.unwrap_or(0), offset, len.min(RW_SLICE) as usize) {
                Ok(c) => c,
                Err(_) => return EIO,
            },
            Kind::File { path } => {
                let who = self.who(i, path);
                let Some(c) = self.fs.read_at_as(&who, path, offset, len.min(RW_SLICE) as usize) else { return EIO };
                c
            }
            Kind::MemFd { shm, .. } | Kind::Detached { shm, .. } => shm.read(offset, len.min(RW_SLICE) as usize),
            Kind::Dir { .. } => return EISDIR,
            Kind::Null | Kind::Log => Vec::new(),
            Kind::Random => {
                // The same generator as getrandom (entropy.rs); at most 64 KiB a read.
                self.poll_resume_info();
                let mut v = alloc::vec![0u8; (len as usize).min(65536)];
                if !self.entropy.fill(&mut v) {
                    return EIO;
                }
                v
            }
            Kind::Vpn { owner, claim } => {
                if write_only || !self.vpn_service(i) || self.apps[i].as_ref().map(|a| a.pid) != Some(*owner) {
                    return EACCES;
                }
                if self.quarantined(i) {
                    super::net::vpn_close(*owner, *claim);
                    return EACCES;
                }
                match super::net::vpn_read(*owner, *claim, len as usize) {
                    Ok(packet) => packet,
                    Err(e) => return e,
                }
            }
            Kind::Events => {
                let app = self.apps[i].as_mut().unwrap();
                let mut v = Vec::new();
                while v.len() + 24 <= len as usize {
                    let Some(e) = app.events.pop_front() else { break };
                    let raw: [u8; 24] = unsafe { core::mem::transmute(e) };
                    v.extend_from_slice(&raw);
                }
                if v.is_empty() {
                    return if len < 24 { EINVAL } else { EAGAIN };
                }
                v
            }
            Kind::Sys { pending } | Kind::Bio { pending } => {
                if pending.is_empty() {
                    return 0;
                }
                let n = pending.len().min(len as usize);
                pending.drain(..n).collect()
            }
            // A loopback connection (a listener: ENOTCONN).
            Kind::Tcp { lo: Some(lo), .. } => match lo.read(len as usize) {
                Ok(v) => v,
                Err(e) => return e,
            },
            Kind::Tcp { slot: None, .. } => return -107, // ENOTCONN
            Kind::Tcp { slot: Some(slot), .. } => {
                let slot = *slot;
                let mut got = self.net.recv(slot, len as usize);
                if got.is_empty() {
                    let (state, error) = self.net.state(slot);
                    if state == super::net::PEER_CLOSED {
                        // Re-check recv once: the relay or stack may finish advancing `rin`
                        // and set PEER_CLOSED between our initial recv() and state() checks.
                        got = self.net.recv(slot, len as usize);
                    }
                    if got.is_empty() {
                        return match state {
                            super::net::PEER_CLOSED => 0,
                            super::net::FAILED => -error.max(1),
                            super::net::CONNECTING => EAGAIN,
                            _ => EAGAIN,
                        };
                    }
                }
                super::sockets::touch(slot);
                got
            }
            Kind::Udp { replies, slot, .. } => {
                if let Some(d) = slot.and_then(|s| self.net.recv_datagram(s)) {
                    replies.push_back(d);
                }
                let Some((from, mut r)) = replies.pop_front() else { return EAGAIN };
                r.truncate(len as usize);
                self.net.last_from = from;
                r
            }
            Kind::EventFd { count } => {
                if *count == 0 {
                    return EAGAIN;
                }
                let v = count.to_le_bytes().to_vec();
                *count = 0;
                v
            }
            Kind::Pipe { buffer, write: false, peer_open } => {
                let mut b = buffer.borrow_mut();
                if b.is_empty() {
                    return if *peer_open.borrow() == 0 { 0 } else { EAGAIN };
                }
                let n = b.len().min(len as usize);
                b.drain(..n).collect()
            }
            Kind::Hci { client } => {
                if !super::hci::up() {
                    return ENETDOWN;
                }
                match super::hci::take(*client, len as usize) {
                    Some(v) => v,
                    None => return EAGAIN,
                }
            }
            Kind::Bluetooth { client } => match super::btlink::read(*client, len as usize) {
                Some(v) => v,
                None => return EAGAIN,
            },
            Kind::Mic { seen, revoked } => {
                if super::mic_policy::mic_fd_revoked(*revoked, self.holds(i, Cap::Mic)) {
                    let newly_revoked = !*revoked;
                    if newly_revoked {
                        *revoked = true;
                        mic::close();
                    }
                    drop(f);
                    if newly_revoked {
                        self.sync_mic_keep_asleep();
                    }
                    return EACCES;
                }
                let paired = cfg!(fogona_board) && self.holds(i, Cap::System) && self.started_from(i, "/apps/agent");
                let v = mic::take(seen, len as usize / if paired { 4 } else { 2 }, paired);
                if v.is_empty() {
                    return if len < 2 { EINVAL } else { EAGAIN };
                }
                v
            }
            Kind::Camera { seen } => {
                // Only the app on screen sees frames (not while the phone
                // sleeps or another screen is up); reading keeps the camera on.
                if !self.focused || self.foreground != Some(i) || super::trusted_ui::covers() || len < 32 {
                    return if len < 32 { EINVAL } else { EAGAIN };
                }
                camera::want(true);
                let (mut h, frame) = camera::newest();
                // A failure is reported once, as a header alone.
                let next = match h[7] & 0xff {
                    2 => h[1],
                    3 => u32::MAX,
                    _ => return EAGAIN,
                };
                if next == *seen {
                    return EAGAIN;
                }
                *seen = next;
                let mut n = 0;
                let app = self.apps[i].as_mut().unwrap();
                if let Some((at, bytes)) = frame {
                    n = bytes.min(len as usize - 32);
                    let pixels = unsafe { core::slice::from_raw_parts(at as *const u8, n) };
                    if !app.space.write(&mut self.k, &mut self.pool, buf + 32, pixels) {
                        return EFAULT;
                    }
                    // A frame that Camera overwrote while it was copied is marked torn.
                    if camera::frames().wrapping_sub(h[1]) > 1 {
                        h[7] |= 1 << 31;
                    }
                }
                let raw: [u8; 32] = unsafe { core::mem::transmute(h) };
                if !app.space.write(&mut self.k, &mut self.pool, buf, &raw) {
                    return EFAULT;
                }
                return 32 + n as i32;
            }
            _ => return EBADF,
        };
        let app = self.apps[i].as_mut().unwrap();
        if !app.space.write(&mut self.k, &mut self.pool, buf, &data) {
            return EFAULT;
        }
        if matches!(f.kind, Kind::File { .. } | Kind::Detached { .. }) {
            f.offset += data.len() as u64;
        }
        data.len() as i32
    }

    /// Write PCM; 0 means the ring is full and nothing was taken.
    pub fn write_audio(&mut self, i: usize, fd: i32, buf: Va, len: u32) -> i32 {
        use super::syscall::*;
        let f = match self.apps[i].as_ref().unwrap().fds.get(fd as usize) {
            Some(Some(f)) => f.clone(),
            _ => return EBADF,
        };
        #[cfg(target_arch = "aarch64")]
        if let Kind::Audio { interrupted, media, .. } = &f.borrow().kind {
            if *interrupted != 0 {
                // Media players can explicitly resume, other streams must
                // reopen. A stalled blocking write must not leak on fallback.
                return if *media { 0 } else { EPIPE };
            }
        }
        let data = {
            let app = self.apps[i].as_mut().unwrap();
            let mut v = alloc::vec![0u8; len.min(64 << 10) as usize];
            if !app.space.read(&mut self.k, &mut self.pool, buf, &mut v) {
                return EFAULT;
            }
            v
        };
        let mut f = f.borrow_mut();
        let Kind::Audio { channels, pending, at, .. } = &mut f.kind else { return EBADF };
        audio_write(*channels, pending, at, &data) as i32
    }

    /// Only the authentic executable built into the image can carry the
    /// decrypted IP traffic. Installed apps cannot gain access via manifests
    /// or by inheriting a descriptor into another process.
    pub(super) fn vpn_service(&self, i: usize) -> bool {
        self.apps[i].as_ref().is_some_and(|a| {
            a.path == "/apps/wireguard" && a.owner == "wireguard" &&
                !a.new_hash && (!self.fs.from_layer(&a.path) || self.is_authentic_layer(&a.path, &a.digest))
        }) && self.holds(i, Cap::System)
    }

    fn is_trusted_installer(&self, i: usize) -> bool {
        self.apps[i].as_ref().is_some_and(|a| {
            !a.new_hash
                && (!self.fs.from_layer(&a.path) || self.is_authentic_layer(&a.path, &a.digest))
                && matches!(
                    a.path.as_str(),
                    super::HOME_APP | super::wifi::SETTINGS_APP | super::appstore::INSTALLER | super::STORE_APP
                )
        })
    }

    fn is_image_installer(&self, i: usize) -> bool {
        self.apps[i].as_ref().is_some_and(|a| {
            !a.new_hash
                && (!self.fs.from_layer(&a.path) || self.is_authentic_layer(&a.path, &a.digest))
                && a.path == super::appstore::INSTALLER
        })
    }

    /// The last whole frame of the application `name`, half its size (360 x 800, as the glass has its pixels), into `PICTURE`: "ok 360 800".
    /// Nothing is kept of it here; whoever asked takes the file away.
    ///
    /// It is no way to look at what somebody does. Who may ask is who may read that file, which is the Sentinel's to say by the manifest: an
    /// application of the image, and of those My Violet alone, which has no network. It has to be in front (sysui.rs), so the application is not.
    /// And that is one a person put on this phone and that still runs: never one of the image, not Settings, not messages, not Violet.
    #[inline(never)]
    fn picture_of(&mut self, i: usize, name: &str) -> String {
        let path = super::appstore::app_path(name);
        let runs = (0..MAX_APPS).find(|&n| self.started_from(n, &path));
        if self.path_allowed(i, PICTURE, false).is_err() || runs.is_some_and(|n| !self.put_here(n)) {
            return String::from("error not allowed\n");
        }
        let _ = self.fs.unlink(PICTURE, false);
        match runs {
            None => String::from("error it does not run\n"),
            Some(n) if self.picture_into(n, PICTURE) => String::from("ok 360 800\n"),
            Some(_) => String::from("error it has drawn nothing\n"),
        }
    }
    /// A person put it on this phone: it is none of the image's own, nor one of those a system brought anew.
    fn put_here(&self, n: usize) -> bool {
        self.apps[n].as_ref().is_some_and(|a| self.fs.from_layer(&a.path) && !self.is_authentic_layer(&a.path, &a.digest))
    }

    /// Bring `path` to the front, started if it does not run, coming from where `asks` says; to Violet Shield it is `i` who does it.
    // (never inlined: `system`'s frame once ran off the stack)
    #[inline(never)]
    fn open_as(&mut self, i: usize, path: &str, asks: super::places::Asks) -> String {
        if let Some(n) = (0..MAX_APPS).find(|&n| self.started_from(n, path)) {
            if self.foreground != Some(n) {
                // in front, with Violet Shield told who put it there
                if !self.bring_moving(i, n, asks) { self.refresh(n); }
                self.lifecycle(n, LIFECYCLE_FOCUS_GAINED);
            }
            return String::from("ok\n");
        }
        // (started first, then moved: moving.rs)
        match self.launch(path, &[], Some(i)) {
            Ok(n) => {
                // in front, with Violet Shield told who put it there
                if !self.bring_moving(i, n, asks) {
                    let bg = self.launch_ground();
                    fill(0, 0, WIDTH, HEIGHT, bg);
                }
                String::from("ok\n")
            }
            Err(e) => err_line(&e),
        }
    }

    /// Handle a `/dev/violet/sys` line, returning raw bytes (used for binary
    /// `twin-apps read` chunks while delegating all text commands to `system`).
    pub(super) fn system_bytes(&mut self, i: usize, line: &str) -> Vec<u8> {
        // A process that gave up its powers asks nothing more; one that wants to needs none.
        if self.apps[i].as_ref().is_some_and(|a| a.confined) {
            return b"error confined\n".to_vec();
        }
        if line.trim() == "confine" {
            return if self.confine(i) { b"ok\n".to_vec() } else { b"error holds more than pipes\n".to_vec() };
        }
        let mut words = line.split_whitespace();
        if words.next() == Some("twin-apps") && words.next() == Some("read") {
            if self.sys_refused(i, line).is_some() || !self.is_image_installer(i) {
                return b"ERR\n".to_vec();
            }
            let (Some(name), Some(off_s), Some(len_s), None) = (words.next(), words.next(), words.next(), words.next()) else {
                return b"ERR\n".to_vec();
            };
            let (Ok(offset), Ok(req_len)) = (off_s.parse::<u64>(), len_s.parse::<usize>()) else {
                return b"ERR\n".to_vec();
            };
            if req_len > super::twin::MAX_TWIN_BUNDLE_READ_BYTES {
                return b"ERR\n".to_vec();
            }
            let Some(backing) = self.store.twin_bundle(name, self.fs.local()) else {
                return b"ERR\n".to_vec();
            };
            let Some(bytes) = super::appstore::Store::read_bundle_archive_slice(
                &mut super::data::AppWindow,
                backing.first_sector,
                backing.len,
                offset,
                req_len,
            ) else {
                return b"ERR\n".to_vec();
            };
            let mut out = Vec::with_capacity(8 + bytes.len());
            out.extend_from_slice(b"OK\0\0");
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(&bytes);
            return out;
        }
        self.system(i, line).into_bytes()
    }

    /// A command written to /dev/violet/sys. Answers are read back from it.
    pub fn system(&mut self, i: usize, line: &str) -> String {
        // The capability each command needs (policy.rs `sys_cap`).
        if let Some(refused) = self.sys_refused(i, line) {
            return refused;
        }
        // Who may give it, in front or not, locked or not (trusted_ui.rs, sysui.rs `may`).
        if let Err(refused) = self.ui_may(i, line) {
            return String::from(refused);
        }
        let mut words = line.split_whitespace();
        match words.next() {
            // Back to the Home app (or, without one, the classic launcher).
            Some("home") => {
                // set_foreground: the app leaving hears FOCUS_LOST and its grace counts from now.
                let search = words.next() == Some("search");
                if let Some(h) = self.home.filter(|&h| h != i) {
                    // (whoever is not in front means Home itself, and so does one that left word for it: it goes there, whatever page it came out of)
                    if search || self.foreground != Some(i) || self.fs.stat(HOME_OPENS).is_some() {
                        if let Some(pid) = self.foreground.and_then(|f| self.apps[f].as_ref()).map(|a| a.pid) {
                            self.shell.places.over(pid);
                        }
                    }
                    // on the closing movement into its tile (os/shell.js os.home: close())
                    // (the search of a Home that is in front already opens there and then)
                    if !(search && self.foreground == Some(h)) && !self.close_to_home() {
                        self.set_foreground(None);
                        self.show_home();
                    }
                    if search {
                        self.lifecycle(h, LIFECYCLE_SEARCH);
                    }
                    return String::from("ok\n");
                }
                if self.foreground == Some(i) {
                    self.set_foreground(None);
                    self.shell.dirty = true;
                }
                request(EXECUTE, OPEN, LAUNCHER);
                String::from("ok\n")
            }
            Some("multitouch") => {
                let enable = match words.next() {
                    Some("1" | "on") if words.next().is_none() => true,
                    Some("0" | "off") if words.next().is_none() => false,
                    _ => return String::from("error usage: multitouch 0|1\n"),
                };
                if let Some(app) = self.apps[i].as_mut() {
                    app.multitouch = enable;
                }
                if !enable && self.foreground == Some(i) {
                    self.shell.mt_slots = [None; 16];
                }
                String::from("ok\n")
            }
            // The list of every program in /apps.
            // "power off" and "power reboot" (power.rs); plain "power" is Power's state
            // (powerctl.rs, below).
            Some("power") if matches!(line.split_whitespace().nth(1), Some("off" | "reboot")) => self.power_command(i, &mut words),
            Some("location") if words.next().is_none() && self.foreground == Some(i) && self.focused && !super::trusted_ui::covers() => self.location.read(i, sys::now_ns()),
            Some("location") => String::from("unavailable\n"),
            // What the phone is (Settings › About › Device).
            Some("device") => match (words.next(), words.next()) {
                (None, _) => line_nl(device_label(cfg!(fogona_board), cfg!(moto_board))),
                (Some("model"), None) => line_nl(device_model(cfg!(fogona_board), cfg!(moto_board))),
                _ => err_line("usage: device [model]"),
            },
            Some("apps") => {
                self.set_foreground(None);
                self.shell.dirty = true;
                String::from("ok\n")
            }
            // Bluetooth: whether the controller is on, and whether an app has its HCI open.
            // The host (btlink.rs): ready, and how many bonds it keeps.
            Some("bluetooth") => {
                let (ready, bonds) = super::btlink::status();
                let mut s = String::new();
                push_kv_list(&mut s, &[
                    ("on=", super::hci::up() as u64),
                    (" open=", super::hci::is_open() as u64),
                    (" host=", ready as u64),
                    (" bonds=", bonds as u64),
                    // An off controller is present. A bring-up image can omit the service.
                    (" here=", cfg!(all(any(moto_board, fogona_board), not(no_bluetooth))) as u64),
                ]);
                s.push('\n');
                s
            }
            Some("auto-internet") => self.auto_internet(i, words.next()),
            #[cfg(fogona_board)]
            Some("meter") => {
                let verb = words.next();
                let image = self.profile(i).origin == super::policy::Origin::Image;
                let trusted = self.apps[i].as_ref().is_some_and(|a| {
                    matches!(a.path.as_str(), "/apps/meter" | "/apps/settings")
                        && (!self.fs.from_layer(&a.path) || self.is_authentic_layer(&a.path, &a.digest))
                });
                let settings = self.holds(i, Cap::WifiAdmin) && self.apps[i].as_ref().is_some_and(|a| a.path == "/apps/settings");
                if !image || !trusted || words.next().is_some() ||
                    (verb.is_some() && (!self.focused || self.foreground != Some(i) || self.power.asleep
                        || super::trusted_ui::locked() || super::trusted_ui::covers())) {
                    return String::from("error denied\n");
                }
                self.wifi.meter_cmd(&mut self.fs, settings, verb)
            }
            // Cellular data modem, APN and SIM status (runtime/open/wifi.rs).
            Some("cellular") => {
                let admin = self.holds(i, Cap::WifiAdmin);
                let now_s = (super::timesync::wall_ns(sys::now_ns()) / 1_000_000_000) as u32;
                self.wifi.cellular_cmd(&mut self.fs, admin, &mut words, now_s)
            }
            // Bring an app to the front, starting it if it is not running.
            Some("open") => match words.next() {
                Some("/apps/violet-auth") if option_env!("VIOLET_CHATGPT_TRIAL") == Some("1")
                    && !self.store.trusted_auth_browser() => String::from("error sign-in browser unavailable\n"),
                Some(path) => {
                    // (a paired update that has put its app back in front has opened it already)
                    if self.apps[i].as_ref().is_some_and(|a| self.shell.replacement_open.as_ref()
                        .is_some_and(|r| r.matches(path, a.pid, sys::now_ns(), words.clone().next() == Some("explicit")))) {
                        self.shell.replacement_open = None;
                        return String::from("ok\n");
                    }
                    let front = self.foreground == Some(i) && self.focused;
                    let sign = if self.home == Some(i) && front { super::app_motion::Tile::read(&mut words) } else { None };
                    let asks = super::places::Asks { pid: self.apps[i].as_ref().map_or(0, |a| a.pid), front, edge: self.is_top(i), sign, here: None };
                    self.open_as(i, path, asks)
                }
                None => String::from("error usage: open PATH\n"),
            },
            // "open-here NAME X Y W H CORNER EDGE": the same out of a place on the page of the application in front, and back into it when that is left
            // (places.rs `Place::Page`). Whoever may have Home open something may ask for this, and may no more by it: the Sentinel says who
            // (path_rule, by the manifest's `tmp:`), the application has to be one that Home lists or Violet, whom Home opens for anybody, and to
            // Violet Shield it is Home that opens it.
            Some("open-here") => {
                let (name, here) = (words.next().unwrap_or(""), super::places::Spot::read(&mut words));
                let (Some(home), Some(here), None) = (self.home.filter(|&h| h != i), here, words.next()) else {
                    return String::from("error usage: open-here NAME X Y W H CORNER EDGE\n");
                };
                let path = super::appstore::app_path(name);
                if self.path_allowed(i, HOME_OPENS, true).is_err() || path != super::places::VIOLET && !self.titles().iter().any(|(n, _)| n == name) {
                    return String::from("error not allowed\n");
                }
                let asks = super::places::Asks { pid: self.apps[i].as_ref().map_or(0, |a| a.pid), front: true, here: Some(here), ..Default::default() };
                self.open_as(home, &path, asks)
            }
            // Frame-pipeline measurements since the last `frames` (frames.rs).
            // The serve loop's costs since the last `loop` (meter.rs; tools/loop_bench.py).
            Some("loop") => {
                let now = sys::now_ns();
                self.stats.meter_asked = now;
                let report = self.meter.report(now, super::meter::PROCMGR.take());
                self.meter = super::meter::Meter { since: now, current: super::meter::OTHER, ..Default::default() };
                report
            }
            Some("frames") => {
                let mut s = super::touch::describe(&self.ring);
                s.push(' ');
                s.push_str(&self.frames.report(sys::now_ns()));
                s
            }
            // `bench tap X Y N`: N synthetic presses on the app in front;
            // `bench drag X Y DY N`: N drags of DY pixels over 250 ms each.
            // The foreground app's name, without capturing any pixels (agent only).
            Some("front") => {
                if !self.is_image_installer(i) {
                    return String::from("error only the agent may query the foreground app\n");
                }
                if !self.focused || super::trusted_ui::locked() || super::trusted_ui::covers() || self.power.asleep {
                    return String::from("error unavailable\n");
                }
                // (`front before`: what one came from, so that the agent can step aside to it when a person wants it
                // looked at; the picture itself is the paired agent's look at the glass: `screenshot display paired`)
                let mode = words.next();
                // Home publishes its tiles after presenting the first frame.
                if mode == Some("home-ready") {
                    let home = self.foreground.and_then(|f| self.apps[f].as_ref()).is_some_and(|a| a.name == "home");
                    return String::from(if home && self.fs.with(HOME_TILES, |d| !d.is_empty()) == Some(true) { "ok ready\n" } else { "pending\n" });
                }
                let front = if mode == Some("before") {
                    let was = self.shell.before.and_then(|(n, pid)| self.apps[n].as_ref().filter(|a| a.pid == pid && Some(n) != self.foreground));
                    match was {
                        Some(a) => a.name.as_str(),
                        None => return String::from("error nothing before\n"),
                    }
                } else {
                    self.foreground.and_then(|f| self.apps[f].as_ref()).map_or("apps", |a| a.name.as_str())
                };
                let mut out = String::from("ok ");
                out.push_str(front);
                out.push('\n');
                return out;
            }
            Some("app-api") => return self.app_api_command(i, words),
            // Semantic UI Tree (`violet.ui_tree.v1`): aggregates live foreground/lock/compositor
            // state with `/tmp/.ui-tree-<app>.json` (or `/tmp/.home-tiles` fallback for Home).
            Some("ui-tree") => {
                if !self.is_image_installer(i) {
                    return String::from("error only the agent may query ui-tree\n");
                }
                return self.sys_ui_tree();
            }
            // Explicit screen-share control: revoke immediately or query active share.
            Some("python-fault") => {
                let valid = words.next().filter(|_| words.next().is_none()).is_some_and(|line| {
                    self.apps[i].as_mut().is_some_and(|a| a.diagnostic.traceback(line))
                });
                String::from(if valid { "ok\n" } else { "error\n" })
            }
            Some("incident") => {
                use super::sysui::incident::FILE;
                match (words.next(), words.next()) {
                    (Some("clear"), None) => {
                        if !matches!(self.fs.unlink(FILE, false), Ok(()) | Err(super::syscall::ENOENT)) {
                            return String::from("error storage\n");
                        }
                        self.incidents.clear();
                        String::from("ok\n")
                    }
                    (Some("details"), None) => {
                        let mut s = String::new();
                        if self.incidents.previous {
                            return String::from("previous=1\n");
                        }
                        if let Some(location) = self.incidents.location {
                            let kind = if self.incidents.service.is_some() { "vpk" }
                                else if self.incidents.last == Some(super::sysui::Incident::Python) { "python" }
                                else { "app" };
                            s = alloc::format!("kind={} sha={} value={} ", kind, super::overlay::encode_hex(&location.digest), location.value);
                        }
                        if let Some(id) = self.incidents.service {
                            push_kv_u(&mut s, " service=", u64::from(id));
                            s.push(' ');
                        }
                        if let Some(commit) = self.fs.contents("/etc/violet-commit")
                            .and_then(|b| core::str::from_utf8(b).ok()).map(str::trim)
                            .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())) {
                            s.push_str("commit=");
                            s.push_str(commit);
                        }
                        s.push_str(if cfg!(target_arch = "aarch64") { " arch=aarch64\n" } else { " arch=aarch32\n" });
                        s
                    }
                    _ => String::from("error\n"),
                }
            }
            Some("agent-unpair") => {
                self.app_api.cancel_current();
                self.ephemeral_settings.insert(String::from("agent.cmd"), alloc::format!("settings{}:unpair", sys::now_ns()));
                String::from("ok\n")
            }
            Some("screen-access") => {
                let app = self.apps[i].as_ref().unwrap();
                let image = !app.new_hash
                    && (!self.fs.from_layer(&app.path) || self.is_authentic_layer(&app.path, &app.digest));
                let who = [image && app.path == super::wifi::SETTINGS_APP, self.is_my_violet(i), image && app.path == super::appstore::INSTALLER];
                return self.screen_access_command(app.pid, who, words)
            }
            Some("screen-share") => match words.next() {
                Some("stop") => {
                    super::trusted_ui::screen_share_revoke();
                    self.cancel_display_capture();
                    let _ = self.fs.unlink("/tmp/.agent-screen", false);
                    return String::from("ok\n");
                }
                Some("status") => {
                    return match super::trusted_ui::screen_share_active() {
                        Some((_, owner, one_shot)) => {
                            let mut s = String::from("active ");
                            s.push_str(&owner);
                            s.push_str(if one_shot { " once\n" } else { " app\n" });
                            s
                        }
                        None => String::from("off\n"),
                    };
                }
                _ => return String::from("error usage: screen-share stop|status\n"),
            },
            // "picture NAME": what an application of one's own looks like, for the phones on My Violet's pages.
            Some("picture") => match (words.next(), words.next()) {
                (Some(name), None) => self.picture_of(i, name),
                _ => String::from("error usage: picture NAME\n"),
            },
            // The agent's eyes and finger, for the owner's requests:
            // "screenshot [once|app]" captures ONLY the explicitly user-authorized foreground
            // app's own private Surface (never Display scanout, never sensitive system UI,
            // never unrelated apps, never without Display-verified consent) into
            // /tmp/.agent-screen; "gesture X1 Y1 X2 Y2 MS" touches the screen.
            // Only the boot-image agent (/apps/agent) may use them.
            Some(verb @ ("screenshot" | "gesture")) => {
                if !self.is_image_installer(i) {
                    return String::from("error only the agent sees and touches the screen\n");
                }
                if verb == "screenshot" {
                    self.sys_screenshot(i, words)
                } else if !self.focused || super::trusted_ui::locked() || super::trusted_ui::covers() || self.power.asleep {
                    String::from("error the open apps are not on screen\n")
                } else {
                    if words.clone().next() == Some("phone") {
                        words.next();
                        let target = words.next();
                        if !self.phone_screen_allowed() || !self.foreground.and_then(|f| self.apps[f].as_ref())
                            .is_some_and(|a| Some(a.name.as_str()) == target) {
                            return String::from("error revoked\n");
                        }
                    }
                    self.sys_gesture(words)
                }
            }
            // A line for the Bluetooth host from the Mac's USB client; its
            // answers go to the open log as "bt-usb: ..." (btlink.rs).
            Some("bt") => {
                let rest = line.trim_start().strip_prefix("bt").unwrap_or("").trim();
                String::from(if super::btlink::usb(rest) { "ok\n" } else { "error not ready\n" })
            }
            Some("bench") => {
                let verb = words.next();
                let (drag, release) = (verb == Some("drag"), verb == Some("press"));
                let mut n = words.map(|w| w.parse::<i32>().unwrap_or(-1));
                let (x, y) = (n.next().unwrap_or(-1), n.next().unwrap_or(-1));
                let dy = if drag { n.next().unwrap_or(0) } else { 0 };
                match n.next() {
                    Some(count) if x >= 0 && y >= 0 && count > 0 && drag == (dy != 0) => {
                        let now = sys::now_ns();
                        self.frames.report(now);
                        self.frames.bench = Some(super::frames::Bench { x, y, dy, step: 0, left: count as u32, next_ns: now + 300_000_000, pressed: false, release });
                        String::from("ok\n")
                    }
                    _ => String::from("error usage: bench tap X Y N | bench press X Y N | bench drag X Y DY N\n"),
                }
            }
            // The programs running now, as paths.
            // Installed apps (runtime/open/appstore.rs): "install NAME TITLE" keeps
            // the staged program as /apps/NAME across restarts and lists it under
            // TITLE; "uninstall NAME" removes it; "installed" lists them. Only an
            // app with the system capability (the agent, which takes installs from
            // the paired Mac and alone may write the staged program, and Settings)
            // gives them (checked above, policy.rs `sys_cap`).
            Some(verb @ ("install" | "uninstall")) => {
                self.diary.hand = super::diary::Hand::Violet;
                let answer = self.sys_install(i, verb, &mut words);
                self.diary.hand = Default::default();
                answer
            }
            // (deleting and taking it back: what the App Store and My Violet do as well)
            Some("install-app") if matches!(line.split_whitespace().nth(1), Some(".remove" | ".undo" | ".clear")) => {
                removed_line(self.sys_remove_app(i, &mut words))
            }
            Some("install-app") => {
                self.diary.hand = super::diary::Hand::Store;
                let done = self.sys_install_app(i, &mut words);
                self.diary.hand = Default::default();
                match done {
                    Ok(()) => String::from("ok\n"),
                    Err(e) => err_line(e),
                }
            }
            Some("installed") => self.store.list(),
            Some("bundle-digest") => {
                if !self.is_image_installer(i) { return String::from("error only the agent may query bundle identities"); }
                let Some(name) = words.next() else { return String::from("error missing package"); };
                if words.next().is_some() || !super::appstore::valid_name(name) { return String::from("error invalid package"); }
                self.store.bundle_digest(name)
            }
            Some("support-package") => {
                if !self.is_image_installer(i) { return String::from("error only the agent may query support packages"); }
                let Some(name) = words.next() else { return String::from("error missing package"); };
                if words.next().is_some() { return String::from("error extra arguments"); }
                self.store.support_package(name)
            }
            // My Violet, on the page of an app somebody put here: how much that keeps in its files. (For the same ones as the next, and for the same reason.)
            #[cfg(not(small_catalog))]
            Some("storage") if words.clone().count() == 1 => self.sys_keeps(i, words.next().unwrap_or("")),
            // Settings › Storage: how much there is and how much of it is free, in bytes. The installed apps have a place of
            // their own, everything the apps keep is in /data, and the system has its two slots. Not every app's to ask: what
            // is free now says what the others write.
            #[cfg(not(small_catalog))]
            Some("storage") if words.next().is_none() => {
                if !self.holds(i, Cap::System) && !self.holds(i, Cap::PhoneData) {
                    return String::from("error not allowed (needs phone-data)\n");
                }
                let ((apps, apps_free), Some((files, files_free))) = (self.store.room(), super::data::room()) else {
                    return String::from("error unavailable\n");
                };
                let mut s = String::new();
                push_kv_list(&mut s, &[("apps=", apps), (" apps_free=", apps_free), (" files=", files), (" files_free=", files_free), (" system=", super::update::slots())]);
                s.push('\n');
                s
            }
            // My Violet: what the phone was used for (diary.rs; `phone-data`: policy.rs `sys_cap`).
            #[cfg(not(small_catalog))]
            Some("diary") if words.next().is_none() => self.diary_text(),
            // Refresh cannot install or launch anything. Require the immutable
            // Store, without asking for install permission just to browse.
            Some("store-target") if self.is_trusted_installer(i) => self.store.target_info(self.fs.local()),
            Some("store-fit") if self.image_store(i) => self.store.store_query(self.fs.local(), words),
            Some("store-status") if self.image_store(i) => self.store.status(),
            Some("store-artifacts") if self.image_store(i) => self.store.artifacts(),
            Some("store-verdicts") if self.image_store(i) => match self.sys_store_verdicts(&mut words) {
                Ok(()) => String::from("ok\n"),
                Err(e) => err_line(e),
            },
            // Settings › Privacy: what every app was answered when the system asked for one of its
            // powers (manifest.rs `consents`), and an answer taken back. Settings only
            // (the system capability: policy.rs `sys_cap`).
            // (not in the 32-bit QEMU image, whose catalog has one 1 MiB window: its look has no Privacy page)
            #[cfg(not(small_catalog))]
            Some("consents") => self.consents(words.next()),
            #[cfg(not(small_catalog))]
            Some("consent-set") => match (words.next(), words.next().and_then(Cap::parse), words.next()) {
                (Some(name), Some(cap), Some(to)) => self.consent_set(name, cap, to),
                _ => String::from("error usage: consent-set NAME CAP deny|ask\n"),
            },
            // Full-system updates into the inactive boot slot (update.rs), for Settings and the agent.
            Some("update") => {
                let path = self.apps[i].as_ref().map_or(String::new(), |a| a.path.clone());
                let replaced = self.fs.from_layer(&path);
                super::update::command(&path, replaced, &mut self.fs, words)
            }
            // Signed personal `/apps/*` overlays + probation watchdog (overlay.rs).
            Some("overlay") => {
                if !self.is_trusted_installer(i) {
                    return String::from("error only system apps may manage overlays\n");
                }
                self.overlay_command(i, words)
            }
            // Phone Twin boundary snapshot & generation queries (twin.rs): built-in /apps/agent only.
            Some("twin-state") => {
                if !self.is_image_installer(i) {
                    return String::from("error only the agent may read twin state\n");
                }
                self.sync_twin_dirty();
                let commit = super::twin::resolve_base_commit(
                    self.fs.contents(super::twin::COMMIT_FILE),
                    &self.overlay.base_os_digest,
                );
                let mut out = String::new();
                super::twin::push_u64(&mut out, self.twin.generation());
                out.push('\t');
                out.push_str(&commit);
                out.push('\n');
                out
            }
            Some("twin-apps") => {
                if !self.is_image_installer(i) {
                    return String::from("error only the agent may list twin apps\n");
                }
                if let Some(sub) = words.next() {
                    if sub == "stat" {
                        let (Some(name), None) = (words.next(), words.next()) else {
                            return String::from("error usage: twin-apps stat NAME\n");
                        };
                        let Some(backing) = self.store.twin_bundle(name, self.fs.local()) else {
                            return String::from("error not found\n");
                        };
                        return alloc::format!("ok {} {}\n", backing.len, backing.time);
                    }
                    return String::from("error invalid twin-apps subcommand\n");
                }
                let mut paths = super::fs::PathSet::new();
                for e in &self.store.entries {
                    if e.package {
                        continue;
                    }
                    if e.bundle {
                        if self.store.twin_bundle(&e.name, self.fs.local()).is_some() {
                            paths.insert(super::appstore::app_path(&e.name));
                        }
                        continue;
                    }
                    let p = super::appstore::app_path(&e.name);
                    if super::twin::is_mirrorable_app_path(&p) && self.fs.stat(&p).is_some() {
                        paths.insert(p);
                    }
                }
                for app_name in self.overlay.active.keys() {
                    let p = super::appstore::app_path(app_name);
                    if super::twin::is_mirrorable_app_path(&p) && self.fs.stat(&p).is_some() {
                        paths.insert(p);
                    }
                }
                for meta in [super::appstore::TITLES, super::manifest::MANIFESTS] {
                    if super::twin::is_mirrorable_app_path(meta)
                        && self.fs.stat(meta).is_some_and(|st| st.mode & super::fs::S_IFMT == super::fs::S_IFREG)
                    {
                        paths.insert(String::from(meta));
                    }
                }
                let mut out = String::new();
                for p in paths.iter() {
                    out.push_str(p);
                    out.push('\n');
                }
                out
            }
            Some("twin-prefs") => {
                if !self.is_image_installer(i) {
                    return String::from("error only the agent may read twin prefs\n");
                }
                let mut out = super::twin::filter_mirrorable_prefs(&self.settings_text());
                match self.fs.with("/data/home.layout", |d| d.to_vec()) {
                    Some(raw_layout) if !raw_layout.is_empty() => {
                        if let Some(one_line) = super::twin::format_home_layout_pref(&raw_layout) {
                            out.push_str("twin.home_layout=");
                            out.push_str(&one_line);
                            out.push('\n');
                        } else {
                            crate::log!("twin-prefs: omitting invalid or oversized /data/home.layout ({} bytes)", raw_layout.len());
                        }
                    }
                    _ => {
                        out.push_str("twin.home_layout=");
                        out.push_str(super::twin::HOME_LAYOUT_ABSENT);
                        out.push('\n');
                    }
                }
                out
            }
            // App memory: the pool left, and what each running app holds (its pages,
            // its screen surface), in KiB. "@sys memory" over USB.
            Some("memory") => {
                let mut out = self.memory_report(i);
                out.push('\n');
                out
            }
            Some("running") => {
                // (an app warmed behind Home and never opened is not running for it)
                let mut out = String::new();
                for a in self.apps.iter().flatten().filter(|a| !a.warm) {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(self.started_as(&a.path));
                }
                out.push('\n');
                out
            }
            // Live voice glow state from the Agent app (or USB diagnostics):
            // "voice ACTIVE MUTED OUT_U8 IN_U8 [COMMAND_TOKEN CONNECTING]"
            Some("voice") => {
                let active = words.next().and_then(|w| w.parse::<u8>().ok());
                let muted = words.next().and_then(|w| w.parse::<u8>().ok());
                let out_lvl = words.next().and_then(|w| w.parse::<u8>().ok()).unwrap_or(0);
                let in_lvl = words.next().and_then(|w| w.parse::<u8>().ok()).unwrap_or(0);
                if let (Some(a), Some(m)) = (active, muted) {
                    let token = words.next();
                    let connecting = words.next().is_some_and(|w| w == "1");
                    super::trusted_ui::set_voice(a != 0, m != 0, out_lvl, in_lvl, token, connecting, sys::now_ns());
                    String::from("ok\n")
                } else {
                    String::from("error usage: voice ACTIVE MUTED OUT IN\n")
                }
            }
            // Shared settings ("get KEY", "set KEY VALUE"), kept by the runtime in
            // /data/settings, so apps can share a preference (Weather's city, which
            // Home shows) without opening each other's private /data files.
            Some("get") => match words.next().filter(|k| setting_key(k)) {
                Some(key) => {
                    let mut out = self.setting(key).unwrap_or_default();
                    out.push('\n');
                    out
                }
                None => String::from("error\n"),
            },
            Some("get-prefix") => {
                let prefix = words.next().filter(|k| setting_key(k));
                match (prefix, words.next()) {
                    (Some(prefix), None) => {
                        // (an application reads the look: the next whole page it hands over is in that)
                        let pid = self.apps[i].as_ref().map_or(0, |a| a.pid);
                        if let Some(turn) = self.shell.turning.turn.as_mut().filter(|_| prefix == "fp.") {
                            turn.reads(pid);
                        }
                        self.sys_get_prefix(prefix)
                    }
                    _ => String::from("error\n"),
                }
            }
            Some("set") => {
                let mut fields=words.clone();
                let key=fields.next().unwrap_or("");
                let value=fields.next().unwrap_or("");
                let owner=self.apps[i].as_ref().map_or("", |app|app.path.as_str());
                if !super::sysui::phone_voice_setting_allowed(owner, key, value, super::trusted_ui::covers()) {
                    return String::from("error not allowed\n");
                }
                let looks = words.clone().next() == Some("fp.rev");
                // A manual switch in Settings or Control Center ends Pause.
                // Internal schedule changes use sys_set and leave it intact.
                let out = self.write_setting(words, true);
                if looks && out.starts_with("ok") {
                    self.look_changed(i);
                }
                out
            }
            // Off unless Settings turned the Mac link on (shield.rs `LINK_FILE`).
            Some("shield-agent") if !self.shield.link => String::from("error off"),
            Some("shield-agent") =>
            {
                match words.next() {
                    Some("pull") => self.sentinel.agent_pull(sys::now_ns(), false),
                    Some("start") => self.sentinel.agent_pull(sys::now_ns(), true),
                    Some("push") if words.next().is_some_and(|text| self.sentinel.agent_push(text)) => String::from("ok"),
                    _ => String::from("error"),
                }
            }
            // Violet Shield's own enforcement (guard.rs): "shield-local" reports the mode,
            // quarantined apps and counts; Settings sets "shield-mode" and "shield-release NAME".
            Some(verb @ ("shield-local" | "shield-mode" | "shield-release")) => self.shield_sys(i, verb, words.next()),
            // Violet Shield's link to the paired Mac, on or off (Settings › Phone Link).
            Some("shield-link") => self.shield_link_sys(words.next()),
            // Violet Shield: the companion link, live rules and frozen apps, for Home.
            Some("shield") => self.sys_shield_summary(),
            // The API level (abi.rs `API_LEVEL`), any app's to ask: what it may count on from this system.
            Some("api") => alloc::format!("level={}\n", super::abi::API_LEVEL),
            Some("status") => self.sys_status(i),
            Some("volume") => self.sys_volume(line, words),
            Some("audio-route") => self.sys_audio_route(words),
            // Audio state in one line, sound playback, and microphone control.
            Some(verb @ ("audio" | "sound" | "mic")) => self.sys_audio(verb, words),
            Some("launch") => match words.next() {
                Some(path) => match self.launch(path, &[], Some(i)) {
                    Ok(n) => {
                        self.set_foreground(Some(n));
                        self.shield_fronted(i, n); // Violet Shield: who put it in front
                        String::from("ok\n")
                    }
                    Err(e) => err_line(&e),
                },
                None => String::from("error usage: launch PATH\n"),
            },
            // Wi-Fi: scan, list, join and leave (runtime/open/wifi.rs).
            Some("vpn") => {
                // Only Settings and the authentic service may manage this.
                let settings = self.apps[i].as_ref().is_some_and(|a| {
                    a.path == super::wifi::SETTINGS_APP && !a.new_hash &&
                        (!self.fs.from_layer(&a.path) || self.is_authentic_layer(&a.path, &a.digest))
                });
                if !settings && !self.vpn_service(i) { return String::from("error not allowed\n"); }
                match (words.next(), words.next()) {
                    (Some("status"), None) => {
                        let state = match super::net::vpn_status() {
                            1 => "off", 2 => "starting", 3 => "routing",
                            4 => "locked", _ => "unsupported",
                        };
                        alloc::format!("{state}\n")
                    }
                    (Some("stop"), None) if self.foreground == Some(i) && self.focused &&
                        !super::trusted_ui::locked() && !super::trusted_ui::covers() => {
                        match super::net::vpn_stop() {
                            Ok(_) => String::from("ok\n"),
                            Err(_) => String::from("error unavailable\n"),
                        }
                    }
                    _ => String::from("error not allowed\n"),
                }
            }
            Some("radios") => {
                let set = match (words.next(), words.next(), words.next()) {
                    (None, None, None) => None,
                    (Some(name @ ("wifi" | "bluetooth")), Some(state @ ("on" | "off")), None) => Some((name, state == "on")),
                    _ => return String::from("error usage: radios [wifi|bluetooth on|off]\n"),
                };
                let bt = cfg!(any(moto_board, fogona_board)).then(super::hci::up);
                match self.wifi.switches(set, bt) {
                    Some((wifi, bluetooth)) => alloc::format!("wifi={wifi} bluetooth={bluetooth}\n"),
                    None => String::from("error radio unavailable or busy\n"),
                }
            }
            Some("wifi") => {
                let admin = self.holds(i, Cap::WifiAdmin);
                if admin && words.clone().eq(["saved"]) {
                    // (is there a network it knows: the key at the top edge leads to Settings without one)
                    return String::from(if super::secrets::any(&self.fs, &super::secrets::NETWORKS) { "1\n" } else { "0\n" });
                }
                self.wifi.command(admin, &mut words)
            }
            // Wake locks and Power's governors (powerctl.rs); the wall clock (timesync.rs).
            Some("wakelock" | "wakelocks" | "power") => {
                let (pid, path) = self.apps[i].as_ref().map_or((0, ""), |a| (a.pid, a.path.as_str()));
                super::powerctl::command(pid, path, line)
            }
            Some("time") if words.next().is_none() => super::timesync::command(sys::now_ns()),
            // The night light (night.rs): what it does now, and how warm it is while a finger moves that.
            Some("night") if words.next().is_none() => self.night_line(),
            Some("warm") => match words.next().and_then(|w| w.parse::<u32>().ok()).filter(|w| *w <= 100) {
                Some(warm) => {
                    self.night.show(warm, sys::now_ns());
                    self.night_tick(sys::now_ns());
                    String::from("ok\n")
                }
                None => String::from("error usage: warm 0..100\n"),
            },
            Some("log") => {
                crate::log!("{}", join_words(&mut words));
                String::from("ok\n")
            }
            // The passcode, locking, secure prompts and notifications (trusted_ui.rs).
            Some("top") => self.top_command(i, line),
            Some(verb @ ("passcode" | "usb" | "lock" | "brightness" | "consent" | "notify" | "notifications")) => self.ui_sys(i, verb, line),
            // the motor, for the app in front (apps/lib/violet/src/haptic.rs)
            Some("haptic") => match words.next() {
                Some(kind) if self.foreground == Some(i) || self.home == Some(i) || self.is_top(i) => {
                    if super::haptic::play(kind) { String::from("ok\n") } else { String::from("error no motor\n") }
                }
                Some(_) => String::from("error not in front\n"),
                None => String::from("error usage: haptic tick|press|commit|success|warning|error\n"),
            },
            _ => String::from("error unknown command\n"),
        }
    }

    fn app_api_front(&mut self) -> Option<u32> {
        if !self.focused || self.power.asleep || super::trusted_ui::locked() || super::trusted_ui::covers() { return None; }
        let i = self.foreground?;
        if self.quarantined(i) { return None; }
        self.apps[i].as_ref().map(|a| a.pid)
    }

    /// Check Display at the actual request/reply boundary. A physical idle lock
    /// or trusted question may have arrived since Runtime's last ordinary sync.
    fn app_api_live_front(&mut self) -> Option<u32> {
        let front = self.app_api_front().filter(|&pid| {
            super::trusted_ui::call(Message::new(GET, SCREEN_APP_QUERY, 0).with_arg(pid)).op == OK
        });
        self.app_api.retain_preview_session(self.shm.live_session());
        self.app_api.observe(front, sys::now_ns());
        front
    }

    pub(super) fn app_api_refresh(&mut self) {
        if !self.app_api.active() { return; }
        self.app_api.retain_preview_session(self.shm.live_session());
        let front = self.app_api_front();
        self.app_api.observe(front, sys::now_ns());
        if !self.agent_paired() { self.app_api.revoke_agent(); }
    }

    fn app_api_command(&mut self, i: usize, mut words: core::str::SplitWhitespace<'_>) -> String {
        let Some(pid) = self.apps[i].as_ref().map(|a| a.pid) else { return "error unavailable\n".into() };
        let verb = words.next().unwrap_or("");
        self.app_api_refresh();
        match verb {
            "expose" if !self.quarantined(i) && self.profile(i).origin != super::policy::Origin::Other => {
                // Cap the allocation even on a hostile syscall with many words.
                let methods: Vec<_> = words.take(17).collect();
                self.app_api.expose(pid, &methods)
            }
            "withdraw" if words.next().is_none() => { self.app_api.remove(pid); "ok\n".into() }
            "take" if words.next().is_none() && self.app_api_live_front() == Some(pid) => self.app_api.take(pid),
            "reply" if self.app_api_live_front() == Some(pid) => match (words.next().and_then(|n| n.parse().ok()), words.next(), words.next()) {
                (Some(id), Some(payload), None) => self.app_api.reply(pid, id, payload),
                _ => "error invalid_request\n".into(),
            },
            "disconnect" if self.is_image_installer(i) && words.next().is_none() => { self.app_api.revoke_agent(); "ok\n".into() }
            "discover" | "call" | "result" | "cancel" if self.is_image_installer(i) && self.agent_paired() && !self.quarantined(i) => {
                self.app_api_owner(super::app_api::Caller::Agent(pid), verb, words)
            }
            _ => "error not_allowed\n".into(),
        }
    }

    /// The signed agent's paired owner channel and the developer Preview use
    /// the same mailbox. A process can only receive its own advertised calls.
    pub(super) fn app_api_owner(&mut self, caller: super::app_api::Caller, verb: &str,
                               mut words: core::str::SplitWhitespace<'_>) -> String {
        let front = self.app_api_live_front();
        if matches!(caller, super::app_api::Caller::Preview(session) if self.shm.live_session() != Some(session)) {
            return "error unavailable\n".into();
        }
        match verb {
            "discover" if words.next().is_none() => {
                let identity = front.and_then(|pid| {
                    let app = self.apps[self.foreground?].as_ref()?;
                    Some((pid, app.owner.as_str()))
                });
                self.app_api.discover(identity)
            },
            "call" => {
                let (Some(pid), Some(method), Some(payload), None) = (words.next().and_then(|n| n.parse::<u32>().ok()), words.next(), words.next(), words.next()) else {
                    return "error invalid_request\n".into();
                };
                let Some(i) = self.foreground.filter(|&i| self.apps[i].as_ref().is_some_and(|a| a.pid == pid && a.events.len() < 256)) else {
                    return "error wrong_app_or_busy\n".into();
                };
                match self.app_api.call(caller, front, pid, method, payload, sys::now_ns()) {
                    Ok(id) => {
                        self.event(i, InputEvent { timestamp_us: sys::now_ns() / 1000, kind: EVENT_APP_API, code: 0, x: 0, y: 0, value: 0 });
                        alloc::format!("ok {id}\n")
                    }
                    Err(reason) => alloc::format!("error {reason}\n"),
                }
            }
            "result" | "cancel" => match (words.next().and_then(|n| n.parse().ok()), words.next()) {
                (Some(id), None) if verb == "result" => self.app_api.result(caller, id),
                (Some(id), None) => self.app_api.cancel(caller, id),
                _ => "error invalid_request\n".into(),
            },
            _ => "error invalid_request\n".into(),
        }
    }

    /// Aggregate live compositor/lock/foreground state with `/tmp/.ui-tree-<app>.json`
    /// (falling back to `/tmp/.home-tiles` when Home is active and no JSON tree exists yet).
    /// When locked, covered by trusted UI, asleep, or unfocused, omit `"tree"` (and skip the
    /// `/tmp/.home-tiles` fallback) so foreground app semantics are never leaked.
    pub(super) fn sys_ui_tree(&self) -> String {
        use core::fmt::Write as _;
        let fg_app = self
            .foreground
            .and_then(|f| self.apps[f].as_ref())
            .map_or("home", |a| a.name.as_str());
        let active_app = if fg_app.is_empty() || fg_app == "apps" { "home" } else { fg_app };
        let locked = super::trusted_ui::locked();
        let covers = super::trusted_ui::covers();
        let asleep = self.power.asleep;
        let focused = self.focused;
        let frame_seq = self.frames.flips;
        let expose_tree = focused && !locked && !covers && !asleep;

        let app_tree: Option<String> = if expose_tree {
            let mut tree_path = String::with_capacity(24 + active_app.len());
            tree_path.push_str("/tmp/.ui-tree-");
            tree_path.push_str(active_app);
            tree_path.push_str(".json");

            self.fs.with(&tree_path, |bytes| {
                if bytes.len() <= 24 * 1024 {
                    core::str::from_utf8(bytes)
                        .ok()
                        .map(|s| s.trim())
                        .filter(|s| is_valid_json_object(s))
                        .map(String::from)
                } else {
                    None
                }
            }).flatten()
        } else {
            None
        };

        let mut out = String::with_capacity(256 + app_tree.as_ref().map_or(256, |s| s.len()));
        out.push_str("{\"ok\":true,\"schema\":\"violet.ui_tree.v1\",\"active_app\":\"");
        for ch in active_app.chars() {
            if ch == '"' || ch == '\\' { out.push('\\'); }
            out.push(ch);
        }
        let _ = core::write!(
            &mut out,
            "\",\"focused\":{},\"locked\":{},\"covers\":{},\"asleep\":{},\"frame_seq\":{},\"screen\":[{},{}]",
            focused, locked, covers, asleep, frame_seq, WIDTH, HEIGHT
        );
        if expose_tree {
            if let Some(raw_tree) = app_tree {
                out.push_str(",\"tree\":");
                out.push_str(&raw_tree);
            } else if active_app == "home" {
                // Synthesize fallback Home tiles from `/tmp/.home-tiles` if Home hasn't written JSON yet.
                let synth: Option<String> = self.fs.with(HOME_TILES, |bytes| {
                    let text = core::str::from_utf8(bytes).ok()?;
                    let mut s = String::from("{\"schema\":\"violet.ui_tree.v1\",\"app\":\"home\",\"screen\":[720,1600],\"elements\":[");
                    let mut first = true;
                    for line in text.lines() {
                        let mut it = line.split_whitespace();
                        let Some(path) = it.next() else { continue };
                        let Some(pkg) = path.strip_prefix("/apps/") else { continue };
                        let (Some(x), Some(y), Some(w), Some(h)) = (
                            it.next().and_then(|v| v.parse::<i32>().ok()),
                            it.next().and_then(|v| v.parse::<i32>().ok()),
                            it.next().and_then(|v| v.parse::<i32>().ok()),
                            it.next().and_then(|v| v.parse::<i32>().ok()),
                        ) else { continue };
                        if !first { s.push(','); }
                        first = false;
                        let visible = w > 0 && h > 0 && x + w > 0 && x < WIDTH as i32 && y + h > 0 && y < HEIGHT as i32;
                        let _ = core::write!(
                            &mut s,
                            "{{\"id\":\"tile.{pkg}\",\"role\":\"app_tile\",\"package\":\"{pkg}\",\"label\":\"{pkg}\",\"rect\":[{x},{y},{w},{h}],\"visible\":{visible}}}"
                        );
                    }
                    s.push_str("]}");
                    Some(s)
                }).flatten();
                if let Some(s) = synth {
                    out.push_str(",\"tree\":");
                    out.push_str(&s);
                }
            }
        }
        out.push_str("}\n");
        out
    }
}

/// Strict single-line RFC 8259 validator for untrusted app UI tree payloads:
/// rejects raw control bytes `< 0x20` (preventing line-framing breaks and
/// invalid strings), enforces valid JSON strings/escapes/numbers/literals and
/// balanced nesting up to a fixed depth, and requires depth to return to 0
/// strictly at the final `}` with no trailing tokens (preventing top-level
/// metadata spoofing via `{},"active_app":"..."` breakouts).
fn is_valid_json_object(s: &str) -> bool {
    const MAX_DEPTH: usize = 32;
    struct Parser<'a> {
        b: &'a [u8],
        i: usize,
        depth: usize,
    }
    fn hex_val(b: u8) -> Option<u16> {
        match b {
            b'0'..=b'9' => Some(u16::from(b - b'0')),
            b'a'..=b'f' => Some(u16::from(b - b'a' + 10)),
            b'A'..=b'F' => Some(u16::from(b - b'A' + 10)),
            _ => None,
        }
    }
    impl<'a> Parser<'a> {
        fn peek(&self) -> Option<u8> {
            self.b.get(self.i).copied()
        }
        fn next(&mut self) -> Option<u8> {
            let c = self.peek()?;
            self.i += 1;
            Some(c)
        }
        fn skip_ws(&mut self) {
            while self.peek() == Some(b' ') {
                self.i += 1;
            }
        }
        fn hex4(&mut self) -> Option<u16> {
            let mut v = 0u16;
            for _ in 0..4 {
                v = (v << 4) | hex_val(self.next()?)?;
            }
            Some(v)
        }
        fn eat(&mut self, lit: &[u8]) -> bool {
            if self.b[self.i..].starts_with(lit) {
                self.i += lit.len();
                true
            } else {
                false
            }
        }
        fn string(&mut self) -> bool {
            if self.next() != Some(b'"') {
                return false;
            }
            while let Some(c) = self.next() {
                match c {
                    b'"' => return true,
                    b'\\' => match self.next() {
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {}
                        Some(b'u') => {
                            let Some(code) = self.hex4() else { return false };
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.next() != Some(b'\\') || self.next() != Some(b'u') {
                                    return false;
                                }
                                let Some(low) = self.hex4() else { return false };
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return false;
                                }
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                return false;
                            }
                        }
                        _ => return false,
                    },
                    c if c < 0x20 => return false,
                    _ => {}
                }
            }
            false
        }
        fn number(&mut self) -> bool {
            if self.peek() == Some(b'-') {
                self.i += 1;
            }
            match self.next() {
                Some(b'0') => {}
                Some(b'1'..=b'9') => {
                    while matches!(self.peek(), Some(b'0'..=b'9')) {
                        self.i += 1;
                    }
                }
                _ => return false,
            }
            if self.peek() == Some(b'.') {
                self.i += 1;
                if !matches!(self.next(), Some(b'0'..=b'9')) {
                    return false;
                }
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.i += 1;
                }
            }
            if matches!(self.peek(), Some(b'e' | b'E')) {
                self.i += 1;
                if matches!(self.peek(), Some(b'+' | b'-')) {
                    self.i += 1;
                }
                if !matches!(self.next(), Some(b'0'..=b'9')) {
                    return false;
                }
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.i += 1;
                }
            }
            true
        }
        fn array(&mut self) -> bool {
            if self.next() != Some(b'[') || self.depth >= MAX_DEPTH {
                return false;
            }
            self.depth += 1;
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.i += 1;
                self.depth -= 1;
                return true;
            }
            loop {
                if !self.value() {
                    return false;
                }
                self.skip_ws();
                match self.next() {
                    Some(b',') => self.skip_ws(),
                    Some(b']') => {
                        self.depth -= 1;
                        return true;
                    }
                    _ => return false,
                }
            }
        }
        fn object(&mut self) -> bool {
            if self.next() != Some(b'{') || self.depth >= MAX_DEPTH {
                return false;
            }
            self.depth += 1;
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.i += 1;
                self.depth -= 1;
                return true;
            }
            loop {
                if !self.string() {
                    return false;
                }
                self.skip_ws();
                if self.next() != Some(b':') {
                    return false;
                }
                self.skip_ws();
                if !self.value() {
                    return false;
                }
                self.skip_ws();
                match self.next() {
                    Some(b',') => self.skip_ws(),
                    Some(b'}') => {
                        self.depth -= 1;
                        return true;
                    }
                    _ => return false,
                }
            }
        }
        fn value(&mut self) -> bool {
            match self.peek() {
                Some(b'{') => self.object(),
                Some(b'[') => self.array(),
                Some(b'"') => self.string(),
                Some(b'-' | b'0'..=b'9') => self.number(),
                Some(b't') => self.eat(b"true"),
                Some(b'f') => self.eat(b"false"),
                Some(b'n') => self.eat(b"null"),
                _ => false,
            }
        }
    }
    if s.is_empty() || s.as_bytes().iter().any(|&b| b < 0x20) {
        return false;
    }
    let mut p = Parser { b: s.as_bytes(), i: 0, depth: 0 };
    p.object() && p.i == p.b.len()
}

#[allow(dead_code)]
fn _size_check() {
    let _: [u8; 24] = unsafe { core::mem::transmute(InputEvent::default()) };
}

fn sound_name(sound: u32) -> &'static str {
    match sound {
        SOUND_CLICK => "click",
        SOUND_CHIME => "chime",
        SOUND_ALERT => "alert",
        SOUND_TONE => "tone",
        SOUND_RECORDING => "recording",
        SOUND_STREAM => "stream",
        _ => "none",
    }
}

/// Customer-facing device name reported by `violet::sys("device")` (Settings › About › Device).
pub fn device_label(fogona: bool, moto: bool) -> &'static str {
    if fogona || moto {
        "Violet phone"
    } else {
        "QEMU"
    }
}

/// What its maker calls it ("device model"): the line under the version in Settings › System, for whoever has it in the hand.
pub fn device_model(fogona: bool, moto: bool) -> &'static str {
    match (fogona, moto) {
        (true, _) => "Moto G Play",
        (_, true) => "Moto G Pure",
        _ => "QEMU",
    }
}

#[inline(never)]
fn err_line(msg: &str) -> String {
    let mut s = String::with_capacity(7 + msg.len());
    s.push_str("error ");
    s.push_str(msg);
    s.push('\n');
    s
}

#[inline(never)]
fn line_nl(val: &str) -> String {
    let mut s = String::with_capacity(val.len() + 1);
    s.push_str(val);
    s.push('\n');
    s
}

#[inline(never)]
fn join_words(words: &mut core::str::SplitWhitespace<'_>) -> String {
    let mut out = String::new();
    for w in words {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

#[inline(never)]
fn push_kv_u(s: &mut String, k: &str, v: u64) {
    s.push_str(k);
    super::appstore::push_u64(s, v);
}

#[inline(never)]
fn push_kv_i(s: &mut String, k: &str, v: i64) {
    s.push_str(k);
    super::appstore::push_i64(s, v);
}

#[inline(never)]
fn push_kv_str(s: &mut String, k: &str, v: &str) {
    s.push_str(k);
    s.push_str(v);
}

#[inline(never)]
fn push_kv_list(s: &mut String, pairs: &[(&str, u64)]) {
    for &(k, v) in pairs {
        push_kv_u(s, k, v);
    }
}

#[inline(never)]
fn ok_or_op(op: u32) -> String {
    if op == OK {
        String::from("ok\n")
    } else {
        let mut s = String::from("error ");
        super::appstore::push_u64(&mut s, u64::from(op));
        s.push('\n');
        s
    }
}

#[inline(never)]
fn chunk_path(owner: &str) -> String {
    let mut p = String::with_capacity(19 + owner.len());
    p.push_str("/data/");
    p.push_str(owner);
    p.push_str(".bundle-chunk");
    p
}

/// What a deletion says: "ok undo" while it can be taken back.
fn removed_line(done: Result<bool, &'static str>) -> String {
    match done {
        Ok(back) => String::from(if back { "ok undo\n" } else { "ok\n" }),
        Err(e) => err_line(e),
    }
}

fn invalid_title(title: &str) -> bool {
    title.is_empty() || title.chars().any(char::is_control)
}

impl Runtime {
    fn can_install_name(&self, name: &str) -> bool {
        !matches!(name, "python" | "agent")
            && !self.fs.local().has_image_app(name)
            && !self.book.reserved(name)
    }

    #[inline(never)]
    pub(super) fn reap_named(&mut self, name: &str) {
        // A replacement may change its entrypoint. Match the bundle root,
        // including all its processes, instead of resolving the new entrypoint.
        let slots = super::lifecycle::replaced_processes(true, name,
            self.apps.iter().enumerate().filter_map(|(slot, app)| app.as_ref().map(|a| (slot, a.path.as_str()))));
        for slot in slots { self.reap(slot); }
    }

    /// Stop every process in the protected owner's namespace, including
    /// detached helpers holding old executable pages or credential material.
    fn reap_protected_owner(&mut self, name: &str) {
        for i in 0..MAX_APPS {
            if self.apps[i].as_ref().is_some_and(|app| app.owner == name) {
                self.reap(i);
            }
        }
    }

    #[inline(never)]
    pub(super) fn finish_app_change(&mut self, name: &str, wipe_data: bool) {
        self.reap_named(name);
        self.settle_app(name, wipe_data);
        // (a package, Python's, is no app)
        if !self.store.entries.iter().any(|e| e.name == name && e.package) {
            let there = self.fs.stat(&super::appstore::app_path(name)).is_some();
            self.diary_app(name, there);
            if !there {
                self.diary_forget(name);
            }
        }
        self.apps_changed();
    }

    #[inline(never)]
    fn sys_screenshot(&mut self, i: usize, mut words: core::str::SplitWhitespace<'_>) -> String {
        if words.clone().next() == Some("display") {
            words.next();
            let requester = self.apps[i].as_ref().unwrap().pid;
            return self.screenshot_display(requester, words);
        }
        // Both routes use Settings > Agent > Allow screen access.
        let _ = self.fs.unlink("/tmp/.agent-screen", false);
        super::trusted_ui::screen_share_revoke();
        String::from("error denied\n")
    }

    #[inline(never)]
    fn sys_gesture(&mut self, words: core::str::SplitWhitespace<'_>) -> String {
        let v: Vec<i32> = words.map(|w| w.parse::<i32>().unwrap_or(-1)).collect();
        let inside = |x: i32, y: i32| (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y);
        match v.as_slice() {
            &[x1, y1, x2, y2, ms] if inside(x1, y1) && inside(x2, y2) && (0..=3000).contains(&ms) => {
                if self.gesture.is_some() {
                    return String::from("error a gesture is in progress\n");
                }
                self.gesture = Some(super::frames::Gesture { from: (x1, y1), to: (x2, y2), ms: ms.max(60) as u64, start_ns: 0 });
                String::from("ok\n")
            }
            _ => String::from("error usage: gesture X1 Y1 X2 Y2 MS\n"),
        }
    }

    #[inline(never)]
    fn sys_get_prefix(&self, prefix: &str) -> String {
        let mut out = String::new();
        for l in self.settings_text().lines() {
            if let Some((k, v)) = l.split_once('=') {
                if k.starts_with(prefix) && !is_ephemeral_setting(k) {
                    out.push_str(k);
                    out.push('=');
                    out.push_str(v);
                    out.push('\n');
                }
            }
        }
        for (k, v) in self.ephemeral_settings.iter() {
            if is_ephemeral_setting(k) && k.starts_with(prefix) {
                out.push_str(k);
                out.push('=');
                out.push_str(v);
                out.push('\n');
            }
        }
        if out.is_empty() {
            String::from("empty\n")
        } else {
            out
        }
    }

    pub(super) fn sync_trusted_ui_setting(key: &str, value: &str) {
        if key.starts_with("fp.night") || key == "time.city" {
            super::trusted_ui::night_set();
        }
        // Faceplate writes this last, after all parts of a look or preset are stored.
        if key == "fp.rev" {
            super::trusted_ui::appearance_committed();
        }
        if key == "fp.edgeRows" {
            super::trusted_ui::edge_rows_set(matches!(value, "ramp" | "three"));
        }
        if matches!(key, "fp.agentLook" | "fp.reduce") {
            super::trusted_ui::voice_header_set();
        }
        if matches!(
            key,
            "fp.agentDrop" | "fp.agentEdge" | "fp.form" | "fp.agentKey" | "fp.theme" | "fp.appearance" | "fp.ground" | "fp.box" | "fp.depth" | "fp.look"
        ) {
            super::trusted_ui::drop_top_set();
        }
        if key == "time.city" {
            if let Ok(city) = value.parse::<usize>() {
                super::trusted_ui::time_city_set(city);
            }
        }
        if key == "fp.battery" {
            super::trusted_ui::battery_set(value);
        }
        if key == "time.24h" {
            super::trusted_ui::time_24h_set(matches!(value, "1" | "on" | "true"));
        }
    }

    #[inline(never)]
    pub(super) fn sys_set(&mut self, words: core::str::SplitWhitespace<'_>) -> String {
        self.write_setting(words, false)
    }

    #[inline(never)]
    fn write_setting(&mut self, mut words: core::str::SplitWhitespace<'_>, manual: bool) -> String {
        let (Some(key), Some(value)) = (words.next().filter(|k| setting_key(k)), words.next()) else {
            return String::from("error\n");
        };
        if matches!(key, "fp.nightPause" | "fp.nightAdaptive") && !matches!(value, "0" | "1") {
            return String::from("error\n");
        }
        if value.len() > 64 || words.next().is_some() {
            return String::from("error\n");
        }
        // Display asks for the passcode before a finger opens the phone, and Storage keeps it.
        if key == "fp.unlock" {
            return String::from(super::trusted_ui::finger(if matches!(value, "1" | "on" | "true") { FINGER_ON } else { FINGER_OFF }, 0));
        }
        // Revocation must come through Settings' authorized command, never a
        // generic setting another foreground application can write.
        if key == "agent.cmd" && !super::sysui::agent_command_setting_allowed(value) {
            return String::from("error use agent-unpair\n");
        }
        if !super::sysui::phone_voice_value_allowed(key, value, super::trusted_ui::covers()) {
            return String::from("error voice control unavailable\n");
        }
        if is_ephemeral_setting(key) {
            self.ephemeral_settings.insert(String::from(key), String::from(value));
            if key == "agent.cmd" {
                super::trusted_ui::on_voice_cmd(value, sys::now_ns());
            }
            if key == "agent.ui" && self.setting("agent.voice").as_deref() != Some("ptt") {
                super::trusted_ui::voice_agent_ui(value);
            }
            return String::from("ok\n");
        }
        let prev_raw = self.settings_text();
        if key == "fp.appearance" {
            let was = prev_raw.lines().find_map(|l| l.strip_prefix("fp.appearance=")).unwrap_or("light");
            self.shell.turning.other_light |= (was.trim() == "dark") != (value == "dark");
        }
        let mut text = String::new();
        let resume = manual && key == "fp.nightLight";
        for l in prev_raw.lines() {
            if l.split_once('=').is_some_and(|(k, _)| k != key && !(resume && k == "fp.nightPause")) {
                text.push_str(l);
                text.push('\n');
            }
        }
        text.push_str(key);
        text.push('=');
        text.push_str(value);
        text.push('\n');
        if text.len() <= super::twin::MAX_PREFS_BYTES && self.fs.replace(SETTINGS, text.as_bytes(), 0) {
            Self::sync_trusted_ui_setting(key, value);
            self.sync_twin_dirty();
            String::from("ok\n")
        } else {
            String::from("error\n")
        }
    }

    pub fn twin_load(&mut self) {
        let raw = self.fs.with(super::twin::TWIN_GEN_FILE, |d| String::from_utf8_lossy(d).into_owned());
        self.twin.load(raw.as_deref());
        let mirrored = super::twin::filter_mirrorable_prefs(&self.settings_text());
        self.twin.seed_mirrored_prefs(&mirrored);
        let _ = self.fs.take_twin_dirty();
        let _ = self.fs.take_settings_dirty();
    }

    /// Flush any pending Phone Twin storage-boundary mutations (`vfs.rs`) into a
    /// single monotonic `state_generation` bump persisted to `/data/.twin-gen`.
    pub(super) fn sync_twin_dirty(&mut self) {
        let mut should_bump = self.fs.take_twin_dirty();
        if self.fs.take_settings_dirty() {
            let mirrored = super::twin::filter_mirrorable_prefs(&self.settings_text());
            if self.twin.update_mirrored_prefs(&mirrored) {
                should_bump = true;
            }
        }
        if should_bump {
            self.bump_twin_generation();
        }
    }

    pub(super) fn bump_twin_generation(&mut self) {
        self.twin.bump();
        let persisted = self.twin.format_persisted();
        let _ = self.fs.replace(super::twin::TWIN_GEN_FILE, persisted.as_bytes(), 0);
    }

    #[inline(never)]
    fn sys_shield_summary(&self) -> String {
        let mut s = String::new();
        push_kv_list(&mut s, &[
            ("on=", self.shield.link as u64),
            (" linked=", self.sentinel.online() as u64),
            (" rules=", self.shield.active() as u64),
        ]);
        s.push_str(" frozen=");
        let mut any = false;
        for a in self.apps.iter().flatten().filter(|a| a.frozen.is_some()) {
            if any {
                s.push(',');
            }
            any = true;
            s.push_str(&a.name);
        }
        if !any {
            s.push('-');
        }
        push_kv_u(&mut s, " warnings=", self.sentinel.warnings as u64);
        s.push('\n');
        s
    }

    #[inline(never)]
    fn sys_status(&mut self, i: usize) -> String {
        let power = request(GET, POWER, 0);
        let (percent, millivolts) = super::powerctl::battery(&power);
        let volume = request(GET, VOLUME, 0);
        let mut s = String::new();
        push_kv_i(&mut s, "battery=", percent.map(i64::from).unwrap_or(-1));
        push_kv_i(&mut s, " volume=", if volume.op == OK { i64::from(volume.value as i32) } else { -1 });
        push_kv_list(&mut s, &[
            (" headphones=", (volume.op == OK && volume.arg & AUDIO_HEADPHONES != 0) as u64),
            #[cfg(target_arch = "aarch64")]
            (" bluetooth=", (volume.op == OK && volume.arg & AUDIO_BLUETOOTH != 0) as u64),
            (" focused=", (self.focused && self.foreground == Some(i)) as u64),
            (" listening=", self.background_listener().is_some() as u64),
            (" paired=", self.agent_paired_lately() as u64),
            (" emulator=", (!cfg!(any(moto_board, fogona_board))) as u64),
        ]);
        if option_env!("VIOLET_CHATGPT_TRIAL") == Some("1") && self.home == Some(i) {
            // Only the setup card needs this bit. Never report a Mac pairing
            // for a text session or pass account identifiers to Home.
            let signed_in = self.fs.with("/data/agent.openai-session", |d| {
                d.windows(10).any(|w| w == b"\"refresh\":")
            }).unwrap_or(false);
            push_kv_u(&mut s, " chat=", signed_in as u64);
        }
        if cfg!(band_over_app) {
            s.push_str(" band=over");
        }
        if let Some(code) = self.incidents.last.and_then(|incident| incident.visible_code(&self.caller(i))) {
            s.push_str(" incident=");
            s.push_str(code);
            push_kv_u(&mut s, " repeats=", u64::from(self.incidents.count));
        }
        // Only the authenticated Settings image while visible may see the
        // detailed readings. No synthetic values when the board lacks a gauge.
        if let Some(mv) = millivolts.filter(|_| super::sysui::battery_detail_allowed(&self.caller(i))) {
            push_kv_u(&mut s, " battery_mv=", u64::from(mv));
            if let Some(ma) = power.battery_current() {
                push_kv_i(&mut s, " battery_ma=", i64::from(ma));
            }
        }
        #[cfg(fogona_usb_status)]
        push_kv_u(&mut s, " usb_phase=", u64::from(unsafe { (0x09b10000 as *const u32).read_volatile() }));
        s.push('\n');
        s
    }

    #[inline(never)]
    fn sys_volume(&self, line: &str, mut words: core::str::SplitWhitespace<'_>) -> String {
        let r = if line.split_whitespace().nth(1).is_some_and(|w| w == "up" || w == "down") {
            let step = if words.next() == Some("up") { VOLUME_UP } else { VOLUME_DOWN };
            request(EXECUTE, VOLUME, step)
        } else {
            // Numeric volume is a level only, never a route command.
            let level = words.next().and_then(|w| w.parse::<u32>().ok()).filter(|&v| v <= VOLUME_MAX).unwrap_or(u32::MAX);
            request(EXECUTE, VOLUME, level)
        };
        if r.op == OK {
            let mut s = String::new();
            push_kv_u(&mut s, "volume=", u64::from(r.value));
            s.push('\n');
            s
        } else {
            String::from("error\n")
        }
    }

    pub(super) fn restore_audio_route(&self) {
        if self.audio {
            if let Some(route) = self.fs.with(super::sysui::AUDIO_ROUTE_FILE, AudioRoute::decode).flatten() {
                super::request_with(EXECUTE, VOLUME, VOLUME_ROUTE, route.wire());
            }
        }
    }

    /// Only Settings in front (sysui::may). Setting an input never opens the microphone.
    fn sys_audio_route(&mut self, mut words: core::str::SplitWhitespace<'_>) -> String {
        let mut id = || words.next().and_then(|v| v.parse::<u8>().ok()).unwrap_or(u8::MAX);
        let Some(route) = AudioRoute::decode(&[id(), id()]).filter(|_| words.next().is_none()) else {
            return String::from("error usage: audio-route INPUT OUTPUT\n");
        };
        let current = request(GET, VOLUME, 0);
        if current.op != OK { return String::from("error no audio\n"); }
        if !super::data::kept() { return String::from("error storage\n"); }
        let apply = |r: AudioRoute| super::request_with(EXECUTE, VOLUME, VOLUME_ROUTE, r.wire());
        if apply(route).op != OK { return String::from("error route\n"); }
        if !self.fs.replace(super::sysui::AUDIO_ROUTE_FILE, &route.bytes(), 0) {
            apply(AudioRoute::decode(&current.tail[3..5]).unwrap_or_default());
            return String::from("error storage\n");
        }
        String::from("ok\n")
    }

    #[inline(never)]
    fn sys_audio(&self, verb: &str, mut words: core::str::SplitWhitespace<'_>) -> String {
        match verb {
            "audio" => {
                let volume = request(GET, VOLUME, 0);
                let playback = request(GET, PLAYBACK, 0);
                let mic = request(GET, MICROPHONE, 0);
                if volume.op != OK {
                    return String::from("error no audio\n");
                }
                let f = volume.arg;
                let outcome = match playback.arg & PLAYBACK_OUTCOME {
                    PLAYBACK_PLAYED => "played",
                    PLAYBACK_STOPPED => "stopped",
                    PLAYBACK_NO_OUTPUT => "no-output",
                    _ => "ready",
                };
                let mode = match mic.arg & MIC_MODE {
                    MIC_LISTEN => "listen",
                    MIC_RECORD => "record",
                    _ => "off",
                };
                let mut s = String::new();
                push_kv_list(&mut s, &[
                    ("volume=", u64::from(volume.value)),
                    (" max=", u64::from(VOLUME_MAX)),
                    (" headphones=", (f & AUDIO_HEADPHONES != 0) as u64),
                    #[cfg(target_arch = "aarch64")]
                    (" bluetooth=", (f & AUDIO_BLUETOOTH != 0) as u64),
                    (" speaker=", (f & AUDIO_SPEAKER_OUT != 0) as u64),
                    (" headphone_out=", (f & AUDIO_HEADPHONE_OUT != 0) as u64),
                    (" mic=", (f & AUDIO_MIC != 0) as u64),
                    (" plugged=", (f & AUDIO_PLUGGED != 0) as u64),
                    (" headset_mic=", (f & AUDIO_HEADSET_MIC != 0) as u64),
                    (" mic_wired=", (f & AUDIO_MIC_WIRED != 0) as u64),
                    (" input=", volume.tail[3] as u64),
                    (" output=", volume.tail[4] as u64),
                ]);
                push_kv_str(&mut s, " playing=", if playback.op == OK { sound_name(playback.value) } else { "none" });
                push_kv_str(&mut s, " outcome=", outcome);
                push_kv_str(&mut s, " mic_mode=", mode);
                push_kv_list(&mut s, &[
                    (" mic_level=", if mic.op == OK { u64::from(mic.value) } else { 0 }),
                    (" recording_ms=", if mic.op == OK { u64::from((mic.arg >> 16) * 10) } else { 0 }),
                ]);
                s.push('\n');
                s
            }
            "sound" => {
                let sound = match words.next().unwrap_or("") {
                    "stop" => SOUND_STOP,
                    "click" => SOUND_CLICK,
                    "chime" => SOUND_CHIME,
                    "alert" => SOUND_ALERT,
                    "tone" => SOUND_TONE,
                    "recording" => SOUND_RECORDING,
                    _ => return String::from("error usage: sound stop|click|chime|alert|tone HZ MS|recording\n"),
                };
                let hz = words.next().and_then(|w| w.parse::<u32>().ok()).unwrap_or(440).min(0xffff);
                let ms = words.next().and_then(|w| w.parse::<u32>().ok()).unwrap_or(1500).min(0xffff);
                let arg = if sound == SOUND_TONE { hz | ms << 16 } else { 0 };
                ok_or_op(super::request_with(EXECUTE, PLAYBACK, sound, arg).op)
            }
            _ => {
                let mode = match words.next() {
                    Some("record") => MIC_RECORD,
                    Some("listen") => MIC_LISTEN,
                    Some("off") => MIC_OFF,
                    _ => return String::from("error usage: mic record|listen|off\n"),
                };
                ok_or_op(request(EXECUTE, MICROPHONE, mode).op)
            }
        }
    }

    pub(super) fn remove_installed(&mut self, name: &str, protect_image: bool) -> Result<(), &'static str> {
        self.remove_app(name, protect_image, false).map(|_| ())
    }
    /// Delete app `name`. `undo`: so that it can be taken back for two minutes
    /// (manifest.rs `note_removed`), if it can; the answer says whether.
    #[inline(never)]
    fn remove_app(&mut self, name: &str, protect_image: bool, undo: bool) -> Result<bool, &'static str> {
        if !self.store.writable() { return Err("app directory unavailable or incompatible; retry after restart"); }
        let installed = super::appstore::app_path(name);
        let has_image = self.fs.local().has_image_app(name);
        let has_store_entry = self.store.entries.iter().any(|e| e.name == name && !e.package);
        let image = protect_image && self.fs.stat(&installed).is_some() && !self.fs.from_layer(&installed) && !has_store_entry;
        let blocked_name = if protect_image {
            installed == super::appstore::INSTALLER
        } else {
            matches!(name, "python" | "agent" | "home" | "settings" | "store")
        };
        if blocked_name || (!has_store_entry && (has_image || image || self.book.reserved(name))) {
            return Err("a built-in app has that name");
        }
        if self.store.is_protected(name) {
            if has_image || self.book.reserved(name) { return Err("protected name belongs to the system image"); }
            self.reap_protected_owner(name);
            if !self.erase_protected_data(name) { return Err("could not durably erase protected app data"); }
            self.store.remove_erased_protected(self.fs.local_mut(), &mut super::data::AppWindow, name)?;
            self.finish_app_change(name, false);
        } else {
            // (where an app of the image has the name too, the data is not this one's alone)
            let wipe = !(has_image || self.book.reserved(name));
            if undo && wipe && !cfg!(small_catalog) && self.note_removed(name, sys::now_ns()) {
                if let Err(why) = self.store.remove(self.fs.local_mut(), &mut super::data::AppWindow, name) {
                    self.unnote_removed();
                    return Err(why);
                }
                self.reap_named(name);
                self.forget_consent(name);
                self.diary_app(name, false);
                self.apps_changed();
                return Ok(true);
            }
            self.store.remove(self.fs.local_mut(), &mut super::data::AppWindow, name)?;
            self.finish_app_change(name, wipe);
        }
        Ok(false)
    }
    /// Put back the app that was deleted last, as it was, with its data.
    #[inline(never)]
    fn take_back(&mut self, name: &str) -> Result<(), &'static str> {
        if cfg!(small_catalog) || !self.comes_back(name, sys::now_ns()) {
            return Err("it cannot be taken back any more");
        }
        self.store.bring_back(self.fs.local_mut(), &mut super::data::AppWindow, name)?;
        self.unnote_removed();
        self.diary.back(name);
        self.apps_changed();
        Ok(())
    }
    /// My Violet as it came with the system, and not something that says it
    /// is.
    fn is_my_violet(&self, i: usize) -> bool {
        self.apps[i].as_ref().is_some_and(|a| {
            a.path == "/apps/myviolet" && !a.new_hash && (!self.fs.from_layer(&a.path) || self.is_authentic_layer(&a.path, &a.digest))
        })
    }
    /// "storage NAME": how much an app that somebody put here keeps in its
    /// files, in bytes (manifest.rs `keeps`).
    #[cfg(not(small_catalog))]
    #[inline(never)]
    fn sys_keeps(&self, i: usize, name: &str) -> String {
        if !self.holds(i, Cap::System) && !self.holds(i, Cap::PhoneData) {
            return String::from("error not allowed (needs phone-data)\n");
        }
        if !self.store.entries.iter().any(|e| e.name == name && !e.package) {
            return String::from("error no such app\n");
        }
        let Some(bytes) = self.keeps(name) else { return String::from("error too many files\n") };
        let mut s = String::from("keeps=");
        super::appstore::push_u64(&mut s, bytes);
        s.push('\n');
        s
    }
    /// What app `name` keeps goes; it stays, closed, and begins anew when it is
    /// opened. Only one that somebody put here and whose data is its own alone;
    /// that of a protected release is erased with it (`remove_app`).
    #[inline(never)]
    fn clear_app(&mut self, name: &str) -> Result<(), &'static str> {
        let own = self.store.entries.iter().any(|e| e.name == name && !e.package);
        if !own || self.fs.local().has_image_app(name) || self.book.reserved(name) || self.store.is_protected(name) {
            return Err("its data cannot be cleared");
        }
        self.reap_named(name);
        if self.clear_data(name) { Ok(()) } else { Err("the storage did not answer") }
    }
    /// "install-app .remove NAME [undo]", "install-app .undo NAME" and
    /// "install-app .clear NAME", from the App Store and the other apps that
    /// install, and from My Violet, which may do no more than this with them.
    #[inline(never)]
    fn sys_remove_app(&mut self, i: usize, words: &mut core::str::SplitWhitespace<'_>) -> Result<bool, &'static str> {
        if !self.is_my_violet(i) && !self.is_trusted_installer(i) {
            return Err("not allowed");
        }
        let what = words.next();
        let name = words.next().filter(|n| super::appstore::valid_name(n)).ok_or("bad arguments")?;
        let undo = words.next();
        if words.next().is_some() || undo.is_some_and(|w| what != Some(".remove") || w != "undo") {
            return Err("bad arguments");
        }
        let _lowered = sys::Lowered::new();
        match what {
            Some(".undo") => self.take_back(name).map(|()| false),
            Some(".clear") => self.clear_app(name).map(|()| false),
            _ => self.remove_app(name, false, undo.is_some()),
        }
    }

    /// Capture the exact foreground process before committing changes to the mount.
    fn refresh_candidate(&self, caller: usize, name: &str) -> Option<u32> {
        let front = self.foreground?;
        if self.home == Some(front) { return None; }
        let app = self.apps[front].as_ref()?;
        let path = super::appstore::app_path(name);
        // gpu_has_frame is set before the service/display can reject a present.
        // Eligibility needs a picture the panel actually showed, not a request.
        #[cfg(fogona_vulkan)]
        let gpu_frame = super::gpu::still_shows(self, front, super::scanout::latest_index());
        #[cfg(not(fogona_vulkan))]
        let gpu_frame = false;
        let state = super::replacement::Eligibility {
            paired_agent: self.is_image_installer(caller),
            exact_front: self.started_from(front, &path),
            framed: gpu_frame || app.surface.as_ref().is_some_and(|s| s.has_frame),
            focused: self.focused,
            awake: !self.power.asleep,
            uncovered: !super::trusted_ui::covers() && !super::trusted_ui::locked(),
            stable: self.app_shown() && self.shell.motion.is_none() && self.shell.under.is_none(),
            released: self.shell.armed && !self.shell.held && !self.shell.swallow,
        };
        state.allowed().then_some(app.pid)
    }

    fn finish_paired_app_change(&mut self, caller: usize, name: &str, candidate: Option<u32>) {
        // The commit is synchronous, but recheck focus and identity before retiring
        // anything. An ineligible/background install keeps the ordinary Home path.
        // Do not resolve started_from again: a successful commit may change
        // the bundle entrypoint, so only the captured process identity is stable.
        let refresh = candidate.is_some_and(|pid| self.foreground.and_then(|n| self.apps[n].as_ref())
                .is_some_and(|a| a.pid == pid))
            && self.focused && !self.power.asleep && !super::trusted_ui::covers()
            && !super::trusted_ui::locked() && self.app_shown()
            && self.shell.motion.is_none() && self.shell.under.is_none()
            && self.shell.armed && !self.shell.held && !self.shell.swallow;
        self.shell.replacement_open = None;
        if refresh { self.set_foreground(None); }
        self.finish_app_change(name, false);
        if !refresh { return; }
        let path = super::appstore::app_path(name);
        // Usual validation/manifest consent remains authoritative, with no grants
        // copied from the old code. A failed launch does not turn install into failure.
        let launched = self.can_launch(&path).and_then(|()| self.launch(&path, &[], Some(caller)));
        match launched {
            Ok(n) if self.focused && !self.power.asleep && !super::trusted_ui::covers()
                && !super::trusted_ui::locked() => {
                self.set_foreground(Some(n));
                self.shield_fronted(caller, n);
                self.lifecycle(n, LIFECYCLE_FOCUS_GAINED);
                let pid = self.apps[n].as_ref().unwrap().pid;
                self.shell.replacement = Some(super::replacement::Replacement::launched(pid, sys::now_ns()));
                if let Some(agent) = self.apps[caller].as_ref() {
                    self.shell.replacement_open = Some(super::replacement::Receipt::new(path, agent.pid, sys::now_ns()));
                }
            }
            _ => self.show_home(),
        }
    }

    #[inline(never)]
    fn sys_install(&mut self, i: usize, verb: &str, words: &mut core::str::SplitWhitespace<'_>) -> String {
        let Some(name) = words.next().filter(|n| super::appstore::valid_name(n)) else {
            return err_line(if verb == "install" { "usage: install NAME TITLE" } else { "usage: uninstall NAME [undo] | uninstall undo NAME" });
        };
        let title = join_words(words);
        let now = (self.clock(0) / 1_000_000_000) as u32;
        let _lowered = sys::Lowered::new();
        let res = if verb == "install" {
            let installed = super::appstore::app_path(name);
            let has_image = self.fs.local().has_image_app(name);
            let has_store_entry = self.store.entries.iter().any(|e| e.name == name && !e.package);
            let image = self.fs.stat(&installed).is_some() && !self.fs.from_layer(&installed) && !has_store_entry;
            if installed == super::appstore::INSTALLER || has_image || image || self.book.reserved(name) {
                return String::from("error a built-in app has that name\n");
            }
            let refresh = self.refresh_candidate(i, name);
            self.store.install(self.fs.local_mut(), &mut super::data::AppWindow, name, &title, now).map(|(bytes, after_restart)| {
                self.finish_paired_app_change(i, name, if after_restart { None } else { refresh });
                let mut out = String::from("ok ");
                super::appstore::push_u64(&mut out, bytes as u64);
                if after_restart {
                    out.push_str(" after-restart");
                }
                out.push('\n');
                out
            })
        } else if name == "undo" && !title.is_empty() {
            self.take_back(&title).map(|()| String::from("ok\n"))
        } else {
            self.remove_app(name, true, title == "undo").map(|back| removed_line(Ok(back)))
        };
        match res {
            Ok(s) => {
                crate::log!("{} {}", verb, name);
                s
            }
            Err(e) => err_line(e),
        }
    }

    #[inline(never)]
    fn check_install_name(&self, name: &str, max_len: usize) -> Result<(), &'static str> {
        if !super::appstore::valid_name(name) || name.len() > max_len || !self.can_install_name(name) {
            return Err("invalid app details");
        }
        Ok(())
    }

    fn image_store(&self, i: usize) -> bool {
        self.apps[i].as_ref().is_some_and(|app| app.path == super::STORE_APP
            && !app.new_hash && !self.fs.from_layer(&app.path))
    }

    fn sys_store_verdicts(&mut self, words: &mut core::str::SplitWhitespace<'_>) -> Result<(), &'static str> {
        let key = super::overlay::decode_hex_65(include_str!("../../store/verdict.pub").trim())
            .ok_or("no verdict key")?;
        let signature = words.next().filter(|s| s.len() <= 144 && words.next().is_none())
            .and_then(super::overlay::decode_hex).ok_or("invalid verdict signature")?;
        let bytes = self.fs.with("/data/store.verdict", |d| {
            (d.len() <= super::appstore::MAX_VERDICTS).then(|| d.to_vec())
        }).flatten().ok_or("missing verdicts")?;
        self.store.accept_verdicts(&mut super::data::AppWindow, &bytes, &signature, |body, sig| {
            unsafe extern "C" {
                fn sentinel_p256_verify(key: *const u8, hash: *const u8, sig: *const u8, sig_len: usize) -> i32;
            }
            unsafe { sentinel_p256_verify(key.as_ptr(), super::sha256(body).as_ptr(), sig.as_ptr(), sig.len()) == 1 }
        })
    }

    #[inline(never)]
    fn sys_install_app(&mut self, i: usize, words: &mut core::str::SplitWhitespace<'_>) -> Result<(), &'static str> {
        let first = words.next();
        if first.is_some_and(|w| w.starts_with('.')) && !self.is_trusted_installer(i) {
            return Err("not allowed");
        }
        if first == Some(".bundle-withdraw") {
            if !self.is_image_installer(i) { return Err("not allowed"); }
            let name = words.next().ok_or("missing app name")?;
            let digest = words.next().and_then(super::appstore::parse_hex32).ok_or("bad download digest")?;
            self.store.withdraw_bundle_review(name, digest);
            return Ok(());
        }
        let owner = self.apps[i].as_ref().map_or(String::new(), |a| a.owner.clone());
        if first == Some(".bundle-abort") {
            if let Some(name) = words.next() {
                self.cancel_protected_release(name);
                self.store.abort_bundle_upload(name);
            }
            let _ = self.fs.unlink(&chunk_path(&owner), false);
            return Ok(());
        }
        let now = (self.clock(0) / 1_000_000_000) as u32;
        let _lowered = sys::Lowered::new();
        match first {
            Some(".bundle-chunk") => {
                let (Some(name), Some(off_s)) = (words.next(), words.next()) else {
                    return Err("bad arguments");
                };
                let offset = off_s.parse::<u32>().map_err(|_| "invalid offset")?;
                let title = join_words(words);
                self.check_install_name(name, super::appstore::NEW_NAME)?;
                if offset == 0 && invalid_title(&title) {
                    return Err("invalid app details");
                }
                let path = chunk_path(&owner);
                let data = self.fs.with(&path, |d| d.to_vec()).ok_or("chunk missing")?;
                let _ = self.fs.unlink(&path, false);
                if data.is_empty() || data.len() > (super::appstore::WINDOW_SECTORS as usize) * 512 {
                    return Err("bad chunk size");
                }
                self.store.push_bundle_chunk(self.fs.local_mut(), &mut super::data::AppWindow, name, &title, offset, &data, now)?;
                Ok(())
            }
            Some(".protected-end") => {
                // Only the boot-image Store may assert independently verified
                // publisher/release provenance. Other installers may not make
                // an unrelated executable a successor of a protected release.
                if !self.image_store(i) {
                    return Err("protected release requires the image Store");
                }
                let (Some(name), Some(len), Some(digest), Some(publisher), Some(repository), Some(release),
                     Some(version), Some(commit), Some(slots)) = (words.next(), words.next(), words.next(), words.next(), words.next(),
                        words.next(), words.next(), words.next(), words.next()) else { return Err("bad arguments"); };
                if words.next().is_some() || !self.can_install_name(name) { return Err("invalid app details"); }
                let total_len = len.parse::<u32>().map_err(|_| "invalid length")?;
                let digest = super::appstore::parse_hex32(digest).ok_or("bad download digest")?;
                let provenance = super::appstore::Provenance::parse(publisher, repository, release, version, commit, digest, slots)
                    .ok_or("invalid protected release details")?;
                let candidate = self.store.prepare_release(self.fs.local(), &mut super::data::AppWindow, name, total_len, provenance)?;
                self.protected_release_consent(i, &candidate)?;
                self.reap_protected_owner(name);
                self.store.commit_release(self.fs.local_mut(), &mut super::data::AppWindow, candidate, now)?;
                self.finish_app_change(name, false);
                Ok(())
            }
            Some(".protected-confirm") => {
                let name = words.next().filter(|n| super::appstore::valid_name(n) && words.next().is_none()).ok_or("bad arguments")?;
                let candidate = self.confirmed_protected_release(i, name)?;
                self.reap_protected_owner(name);
                self.store.commit_release(self.fs.local_mut(), &mut super::data::AppWindow, candidate, now)?;
                self.finish_app_change(name, false);
                Ok(())
            }
            Some(".github-end") => {
                // Only the immutable image resolver may attest to GitHub API
                // responses. Agent, USB and development overlays stay local.
                if !self.image_store(i) {
                    return Err("GitHub install requires the image Store");
                }
                let (Some(name), Some(len), Some(hash), Some(owner), Some(repo), Some(asset)) =
                    (words.next(), words.next(), words.next(), words.next(), words.next(), words.next())
                    else { return Err("bad arguments"); };
                self.check_install_name(name, super::appstore::NEW_NAME)?;
                match (words.next(), words.next()) {
                    (Some("new"), None) if self.store.entries.iter().any(|e| e.name == name) => return Err("remove existing version first"),
                    (Some("new") | None, None) => {}
                    _ => return Err("bad arguments"),
                }
                if self.store.review.as_ref().is_some_and(|r| r.name == name && r.answer.is_none()) {
                    return Err(super::appstore::REVIEW_PENDING);
                }
                self.store.finish_github(self.fs.local_mut(), &mut super::data::AppWindow, name,
                    len.parse().map_err(|_| "invalid length")?,
                    super::appstore::parse_hex32(hash).ok_or("bad bundle digest")?,
                    owner.parse().map_err(|_| "invalid publisher")?, repo.parse().map_err(|_| "invalid repository")?,
                    super::appstore::parse_hex32(asset).ok_or("bad asset digest")?, now)?;
                self.finish_app_change(name, false);
                Ok(())
            }
            Some(".bundle-end") => {
                let (Some(name), Some(len_s), Some(digest)) = (words.next(), words.next(), words.next()) else {
                    return Err("bad arguments");
                };
                let total_len = len_s.parse::<u32>().map_err(|_| "invalid length")?;
                let expected = super::appstore::parse_hex32(digest).ok_or("bad download digest")?;
                if !self.can_install_name(name) {
                    return Err("invalid app details");
                }
                // Preserve the Store's create-only check at commit time.
                if words.next() == Some("new") && self.store.entries.iter().any(|e| e.name == name) {
                    return Err("remove existing version first");
                }
                let refresh = self.refresh_candidate(i, name);
                self.store.push_bundle_finish_verified(self.fs.local_mut(), &mut super::data::AppWindow, name, total_len, expected, now)?;
                self.finish_paired_app_change(i, name, refresh);
                Ok(())
            }
            _ => {
                let replace = first == Some(".update");
                let (Some(name), Some(digest)) = (if replace { words.next() } else { first }, words.next()) else {
                    return Err("missing download details");
                };
                let title = join_words(words);
                self.check_install_name(name, super::appstore::NEW_NAME)?;
                if invalid_title(&title) {
                    return Err("invalid app details");
                }
                let refresh = self.refresh_candidate(i, name);
                let changed = if replace {
                    self.store.update_app(self.fs.local_mut(), &mut super::data::AppWindow, name, &title, digest, now)?
                } else {
                    self.store.add_app(self.fs.local_mut(), &mut super::data::AppWindow, name, &title, digest, now)?
                };
                if changed {
                    self.finish_paired_app_change(i, name, refresh);
                } else if !replace {
                    self.apps_changed();
                }
                Ok(())
            }
        }
    }
}
