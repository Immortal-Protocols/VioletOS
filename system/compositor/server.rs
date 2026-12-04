//! The Display process's requests, with the hardware behind `Board` (the
//! real one is services/display/process.rs; the host tests fake it): the
//! built-in apps' presents and the screen blanking that come through
//! Runtime's workers, and the Open Runtime's calls (runtime/protocol.rs
//! SCREEN_*).
//!
//! The Open Runtime draws into a surface of its own and says which rows
//! changed (SHOW); Display composes them below the band, never while system
//! UI covers the screen (scene.rs). The band, the lock screen, the passcode
//! pad and the prompts are drawn here (ui.rs) under the rules of trusted.rs.
//! Touches come to Display first (TOUCH): from Touch's interrupt ring on the
//! handset, from Touch itself when asked to sample. Each one is routed by
//! scene.rs; the Open Runtime is handed only those that land on its rows
//! while nothing covers them. The passcode is checked here, against
//! Storage's key block, through a window only Display and Storage share.
//!
//! What the trusted UI needs does not wait for the Open Runtime to call:
//! Display has a timer and Touch's signal of its own (process.rs), and on
//! each (`tick`, `touch_arrived`) it runs the idle lock, a slice of a
//! passcode check, and, while an overlay is up, reads the touches itself.
//! While one is up the Open Runtime is not woken for a touch and its state
//! word says no finger is down, so it learns neither where nor when a key
//! of the lock screen or the pad was pressed.
use super::display::{Compositor, Hardware};
use super::scene::{Rect, Refusal, Route, H, W};
use super::trusted::{self, Ask, Info, Mode, State, Ui, Vault, BAND_H, TITLE};
use super::ui::{self, Pen};
use crate::protocol::*;

#[path = "../../services/storage/vfsproto.rs"]
pub mod vfsproto;

/// The Open Runtime, as the scene and the badges know it.
pub const OPEN: u32 = OPEN_COMPONENT;
/// Runtime's workers call with this badge (supervisor.c `workers`).
pub const RUNTIME_BADGE: u32 = 3;
/// The Bluetooth service (component 23, AArch64): it asks for the pairing
/// prompt itself (runtime/protocol.rs BLUETOOTH_COMPONENT).
pub const BLUETOOTH: u32 = BLUETOOTH_COMPONENT;
/// What one slice of a passcode check may take, per call.
const SLICE_NS: u64 = 4_000_000;
/// A press on the band held this long goes Home.
const HOLD_NS: u64 = 1_000_000_000;
/// Short tap on the left/right voice ear (Pixel V10 AgentStatusControls, tuned for one-handed taps).
const VOICE_TAP_MAX_NS: u64 = 450_000_000;
const VOICE_TAP_DEBOUNCE_NS: u64 = 450_000_000;
const VOICE_TAP_SLOP_SQ: i32 = 48 * 48;
/// Display's own passes (`next_tick_ms`): while an overlay is up and touches
/// must be sampled (QEMU), while it is up with Touch's ring (its countdown,
/// its taps' arming), while a passcode is being checked, and while the top
/// voice glow is animating.
const COVERED_SAMPLE_MS: u32 = 16;
const COVERED_RING_MS: u32 = 250;
const CHECKING_MS: u32 = 8;
const VOICE_ANIM_MS: u32 = 50;

/// One multi-touch contact read from Touch's controller snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TouchSlot {
    pub id: u8,
    pub x: i32,
    pub y: i32,
    pub ev: u8,
    pub p: u8,
    pub down: bool,
}

/// Primary single-touch state plus up to `TOUCH_SLOTS` concurrent contacts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TouchSample {
    pub x: i32,
    pub y: i32,
    pub down: bool,
    pub any_down: bool,
    pub primary_id: u8,
    pub count: usize,
    pub slots: [TouchSlot; TOUCH_SLOTS],
}

pub trait Board: Hardware {
    /// A monotonic clock.
    fn now_ns(&mut self) -> u64;
    /// The next report Touch put in its interrupt ring (handset), oldest first.
    fn ring_next(&mut self) -> Option<(i32, i32, bool)>;
    /// Same as `ring_next`, plus optional primary slot metadata (`0x80 | (slot_id & 0x0f)`).
    fn ring_next_meta(&mut self) -> Option<(i32, i32, bool, u8)> {
        self.ring_next().map(|(x, y, d)| (x, y, d, 0))
    }
    /// Next multi-touch snapshot Touch put in its interrupt ring (Fogona), oldest first.
    fn ring_mt_next(&mut self) -> Option<TouchSample> {
        None
    }
    /// Touch's interrupt ring is running.
    fn ring_live(&mut self) -> bool;
    /// The controller's state now, from Touch: x, y, finger down.
    fn sample(&mut self) -> Option<(i32, i32, bool)>;
    /// Multi-touch controller snapshot (`TOUCH_SLOTS` max). Defaults to wrapping `sample()`.
    fn sample_multi(&mut self) -> Option<TouchSample> {
        let (x, y, down) = self.sample()?;
        let mut s = TouchSample {
            x,
            y,
            down,
            any_down: down,
            primary_id: 0,
            count: usize::from(down),
            slots: [TouchSlot::default(); TOUCH_SLOTS],
        };
        if down {
            s.slots[0] = TouchSlot { id: 0, x, y, ev: 2, p: 0, down: true };
        }
        Some(s)
    }
    /// The page Display shares with Storage for the key block's requests.
    fn key_window(&mut self) -> &mut [u8];
    /// Send Storage the request in the first `len` bytes of the window: its
    /// answer's code (OK, OFFLINE when there is no disk, ...).
    fn key_send(&mut self, len: usize) -> u32;
    /// PBKDF2 iterations for a new passcode on this device (kdf.rs
    /// `iterations_for` over a timed kdf::PROBE).
    fn kdf_iterations(&mut self) -> u32;
}

/// The band's content as the Open Runtime gave it last.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Band {
    title: [u8; TITLE],
    len: usize,
    app: bool,
    installed: bool,
    indicators: u32,
}

#[derive(Clone, Copy)]
struct BandPress {
    down_ns: u64,
    sx: i32,
    sy: i32,
    moved: bool,
}

#[derive(Clone, Copy, Default)]
struct VoiceState {
    active: bool,
    muted: bool,
    out_target: f32,
    in_target: f32,
    out_env: f32,
    in_env: f32,
    flash_ear: u8,
    flash_env: f32,
    last_ns: u64,
    clock_s: f32,
    dirty: bool,
}

impl VoiceState {
    fn trigger_flash(&mut self, ear: u8) {
        self.flash_ear = ear;
        self.flash_env = 1.0;
        self.dirty = true;
    }

    fn update(&mut self, flags: u8, out_u8: u8, in_u8: u8) {
        let active = flags & VOICE_ACTIVE != 0;
        let muted = flags & VOICE_MUTED != 0;
        if active != self.active || muted != self.muted {
            self.dirty = true;
            if !active {
                self.out_env = 0.0;
                self.in_env = 0.0;
                if self.flash_env <= 0.01 {
                    self.last_ns = 0;
                }
            } else if muted {
                self.in_env = 0.0;
            }
        }
        self.active = active;
        self.muted = muted;
        self.out_target = if active { out_u8 as f32 * (1.0 / 255.0) } else { 0.0 };
        self.in_target = if active && !muted { in_u8 as f32 * (1.0 / 255.0) } else { 0.0 };
    }

    fn animating(&self) -> bool {
        self.active || self.out_env > 0.002 || self.in_env > 0.002 || self.flash_env > 0.01
    }

    fn step(&mut self, now: u64) {
        if !self.animating() {
            return;
        }
        let dt_ms = if self.last_ns == 0 {
            16.0
        } else {
            (now.saturating_sub(self.last_ns) as f32 * 1e-6).clamp(0.0, 100.0)
        };
        self.last_ns = now;
        if dt_ms <= 0.0 {
            return;
        }
        self.clock_s += dt_ms * 0.001;
        if self.clock_s > 6283.185 {
            self.clock_s -= 6283.185;
        }
        if self.flash_env > 0.0 {
            self.flash_env = (self.flash_env - dt_ms / 160.0).max(0.0);
            if self.flash_env <= 0.01 {
                self.flash_env = 0.0;
                self.flash_ear = 0;
            }
            self.dirty = true;
        }
        let step_env = |env: &mut f32, level: f32| {
            let target = ui::sqrtf(level.clamp(0.0, 1.0));
            let tau = if target > *env { 40.0 } else { 180.0 };
            *env += (target - *env) * (1.0 - ui::expf(-dt_ms / tau));
        };
        if self.active {
            step_env(&mut self.out_env, self.out_target);
        } else {
            self.out_env = 0.0;
        }
        if self.active && !self.muted {
            step_env(&mut self.in_env, self.in_target);
        } else {
            self.in_env = 0.0;
        }
        self.dirty = true;
    }

    fn render(&self) -> ui::VoiceRender {
        ui::VoiceRender {
            active: self.active,
            muted: self.muted,
            out_env: self.out_env,
            in_env: self.in_env,
            clock_s: self.clock_s,
            flash_ear: self.flash_ear,
            flash_env: self.flash_env,
        }
    }
}

pub struct Display {
    pub comp: Compositor,
    pub ui: Ui,
    band: Band,
    /// What the band showed when it was last drawn (None: draw it).
    drawn_band: Option<(Mode, Band)>,
    /// Pixel V10 dual-ear top voice glow animation state.
    voice: VoiceState,
    /// Notifications and Shield warnings, the lock screen's counts.
    counts: (u32, u32),
    /// The Open Runtime is in front (Runtime said so), and the screen is on.
    focused: bool,
    off: bool,
    /// The key block's state has been read.
    started: bool,
    /// The overlay as last switched to (drawn and armed), and whether it
    /// must be drawn again.
    shown: Mode,
    dirty: bool,
    /// A prompt over the lock screen or the pad: clear what they drew.
    clear: bool,
    /// Seconds of back-off last drawn.
    wait: u64,
    /// For the Open Runtime's next SYNC: EV_* bits, and the pid answered.
    events: u32,
    answered: u32,
    /// Where the finger was last seen down (a lift is judged there: a
    /// controller's lift sample need not carry a position), and whether it is.
    last_xy: (i32, i32),
    down: bool,
    /// The last sample from Touch, to pass on changes only.
    sampled: Option<(i32, i32, bool)>,
    /// Client-owned multi-touch contacts cached from the latest hardware sample.
    client_slots: [TouchSlot; TOUCH_SLOTS],
    client_slot_count: usize,
    client_primary_id: u8,
    client_any_down: bool,
    mt_latched: bool,
    mt_dirty: bool,
    /// When the last finger came down: the idle lock's clock.
    pub touched_ns: u64,
    /// A press on the band that began then (while no overlay is up).
    band_press: Option<BandPress>,
    /// Debounce clock for short left/right voice ear taps on the band.
    last_voice_tap_ns: u64,
    /// The key block's wrapping salt for the next passcode change.
    kek: [u8; 16],
    /// Who may ask for the pairing prompt (CAP_PAIR): the Bluetooth service
    /// where it runs (AArch64, cfg bt_service), else the Open Runtime, which
    /// runs the Bluetooth host itself (AArch32).
    pub pair_by: u32,
    /// The pid of the app in front, as the Open Runtime's last SYNC said.
    front_pid: u32,
    /// What became of the Bluetooth service's pairing prompt (PROMPT_*),
    /// until the service's next SYNC.
    bt_state: u32,
    /// Panel backlight brightness (0..=100 percent), restored on screen wake.
    brightness: u8,
}

impl Display {
    pub fn new() -> Display {
        let band = Band { title: [0; TITLE], len: 0, app: false, installed: false, indicators: 0 };
        Display {
            comp: Compositor::new(),
            ui: Ui::new(),
            band,
            drawn_band: None,
            voice: VoiceState::default(),
            counts: (0, 0),
            focused: false,
            off: false,
            started: false,
            shown: Mode::App,
            dirty: true,
            clear: false,
            wait: 0,
            events: 0,
            answered: 0,
            last_xy: (-1, -1),
            down: false,
            sampled: None,
            client_slots: [TouchSlot::default(); TOUCH_SLOTS],
            client_slot_count: 0,
            client_primary_id: 0,
            client_any_down: false,
            mt_latched: false,
            mt_dirty: false,
            touched_ns: 0,
            band_press: None,
            last_voice_tap_ns: 0,
            kek: [0; 16],
            pair_by: if cfg!(bt_service) { BLUETOOTH } else { OPEN },
            front_pid: 0,
            bt_state: 0,
            brightness: 100,
        }
    }

    /// One request, by who sent it (the endpoint's badge).
    pub fn call(&mut self, hw: &mut impl Board, badge: u32, m: Message) -> Message {
        match badge {
            RUNTIME_BADGE => self.runtime(hw, m),
            OPEN => self.open(hw, m),
            BLUETOOTH if self.pair_by == BLUETOOTH => self.bluetooth(hw, m),
            _ => Message::error(DENIED),
        }
    }

    /// Runtime's workers: a built-in app's present (Runtime forwards one only
    /// from the app in front, runtime/process.rs), and EXECUTE POWER 1, the
    /// blank before the screen goes off.
    fn runtime(&mut self, hw: &mut impl Board, m: Message) -> Message {
        let now = hw.now_ns();
        if self.idle(now) {
            self.settle(hw, now);
        }
        if m.op == EXECUTE && m.key == POWER {
            self.comp.clear(hw);
            self.comp.scene.set_power(false);
            self.off = true;
            hw.set_brightness(0);
            // The screen going off locks the phone, if there is a passcode.
            self.ui.pass.lock();
            self.settle(hw, now);
            hw.scanout_commit();
            return Message::result(0);
        }
        if m.op != EXECUTE || m.key != PRESENT || !is_app(m.value) {
            return Message::error(INVALID);
        }
        // Rows first..end of the app's surface, as the app counts them.
        let (first, end) = (m.arg >> 16, m.arg & 0xffff);
        if first >= end || end > super::display::CLASSIC_H as u32 {
            return Message::error(INVALID);
        }
        // A built-in app in front: the open apps are not, and the band is theirs.
        if self.comp.scene.front() == OPEN {
            self.focused = false;
            self.comp.scene.set_band(0);
        }
        self.comp.scene.set_power(true);
        match self.comp.present_classic(hw, m.value, first, end) {
            Ok(_) => {
                hw.scanout_commit();
                Message::result(0)
            }
            Err(_) => Message::error(INVALID),
        }
    }

    /// The Open Runtime's calls. Every answer carries the state word.
    fn open(&mut self, hw: &mut impl Board, m: Message) -> Message {
        let now = hw.now_ns();
        self.start(hw, now);
        // Whatever it calls (a client that only presents still meets it),
        // and the lock screen covers its rows before the request is served.
        if self.idle(now) {
            self.settle(hw, now);
        }
        let mut r = match m.key {
            SCREEN_SYNC => self.sync(hw, &m, now),
            SCREEN_SHOW => self.show(hw, &m),
            SCREEN_BACK => {
                // A surface that waited too long for the end of the panel's
                // frame goes on the layer now (no interrupt came).
                self.comp.frame_done(hw, true);
                Message::result(0)
            }
            SCREEN_TOUCH => self.touches(hw, &m, now),
            SCREEN_TOUCH_SLOTS => self.touch_slots(),
            SCREEN_PASSCODE => self.passcode(hw, &m),
            SCREEN_PROMPT => {
                let ok = if m.value == 0 {
                    self.ui.withdraw(m.arg);
                    true
                } else if m.value == trusted::CAP_PAIR && self.pair_by != OPEN {
                    // The Bluetooth service asks for its own pairings: a
                    // pairing prompt from the Open Runtime is a forgery.
                    false
                } else {
                    let name = m.text();
                    let ask = if m.value == trusted::CAP_PAIR {
                        Ask::pair(m.arg, &name[..TITLE], &name[24..30], name[30])
                    } else {
                        Ask::new(m.arg, m.value, &name[..TITLE], m.tail[0] == 1)
                    };
                    self.ui.ask(ask)
                };
                if ok { Message::result(0) } else { Message::error(DENIED) }
            }
            SCREEN_LOCK => {
                let mut r = Message::result(0);
                r.arg = self.ui.pass.lock() as u32;
                r
            }
            SCREEN_BRIGHTNESS => {
                if m.value <= 100 {
                    self.brightness = m.value as u8;
                    if !self.off {
                        hw.set_brightness(self.brightness);
                    }
                }
                let mut r = Message::result(0);
                r.arg = self.brightness as u32;
                r
            }
            _ => Message::error(INVALID),
        };
        self.settle(hw, now);
        hw.scanout_commit();
        if m.key == SCREEN_SHOW || m.key == SCREEN_BACK {
            // The surface to draw next, after the layer and scanout flip are settled.
            // With copied double-buffered scanout (`SCANOUT[0/1]`), Open's OTHER
            // compositor surface (`b.buf`) is already free to draw the next frame
            // in parallel with VSync once Display has copied the current frame out
            // of Open's front surface (`!open_queued`). Only throttle when an
            // uncopied Open frame is still waiting for VSync so band/voice ticks
            // on VSync can never starve Open for 100 ms.
            let b = self.comp.back();
            let open_queued = !self.comp.scene.damage.is_empty();
            let back_ready = b.ready && (!hw.scanout_double_buffered() || hw.scanout_ready() || !open_queued);
            r.data[0] = b.buf as u8;
            r.data[1] = back_ready as u8;
            r.data[2] = b.layer as u8;
            // The mark that these say where to draw (runtime/open/scanout.rs).
            r.data[3] = 0x5f;
            r.data[4] = hw.scanout_double_buffered() as u8;
        }
        if m.key == SCREEN_SYNC {
            r.arg = core::mem::take(&mut self.events);
            r.data[..4].copy_from_slice(&core::mem::take(&mut self.answered).to_le_bytes());
        }
        r.value = self.state(hw);
        r
    }

    /// The state word every answer to the Open Runtime carries.
    pub fn state(&mut self, hw: &mut impl Board) -> u32 {
        let p = &self.ui.pass;
        self.ui.mode() as u32
            | (p.locked as u32) * ST_LOCKED
            | (p.opened as u32) * ST_OPENED
            | (p.is_set() as u32) * ST_PIN_SET
            | (p.step.is_some() as u32) * ST_ENTRY
            | (hw.ring_live() as u32) * ST_RING
            | (self.client_down() as u32) * ST_DOWN
            | (self.events != 0) as u32 * ST_EVENTS
            | (self.started as u32) * ST_STARTED
            | (p.busy() as u32) * ST_CHECKING
            | (self.client_multi() as u32) * ST_MULTI
    }

    /// A finger is down, as the Open Runtime may know it: only while nothing
    /// of the system covers its rows (not a key of the lock screen or the
    /// pad). Held when an overlay goes, it is told so in that answer.
    fn client_down(&self) -> bool {
        (self.down || self.client_any_down) && self.focused && self.ui.mode() == Mode::App
    }

    fn client_multi(&self) -> bool {
        self.mt_dirty && self.focused && self.ui.mode() == Mode::App
    }

    /// The idle lock: no touch for trusted::AUTO_LOCK_NS. Run on every
    /// request and on Display's own timer, not only when the Open Runtime
    /// syncs.
    fn idle(&mut self, now: u64) -> bool {
        let locked = self.started && self.ui.pass.idle(now, self.touched_ns);
        if locked {
            self.events |= EV_IDLE;
        }
        locked
    }

    /// Display's own pass (its timer, process.rs): the idle lock, a slice of
    /// a passcode check, and while an overlay is up its touches, read here,
    /// so neither waits for the Open Runtime's calls.
    pub fn tick(&mut self, hw: &mut impl Board) {
        let now = hw.now_ns();
        if !self.started {
            return;
        }
        let _ = self.idle(now);
        if self.ui.mode() != Mode::App {
            self.system_touches(hw, now);
        }
        self.work(hw, now);
        self.comp.frame_done(hw, true);
        self.settle(hw, now);
        hw.scanout_commit();
    }

    /// Touch signalled a report in its ring (handset). True: the Open
    /// Runtime is to be woken for it (nothing covers its rows, and it asks
    /// for its touches, TOUCH; before its first call, its TOUCH is what
    /// starts Display, which then routes them). Otherwise Display reads
    /// them itself.
    pub fn touch_arrived(&mut self, hw: &mut impl Board) -> bool {
        if !self.started || self.ui.mode() == Mode::App {
            return true;
        }
        self.tick(hw);
        false
    }

    /// When Display's next pass is due, in milliseconds from `now` (None:
    /// only when called). `ring`: touches arrive by Touch's signal.
    pub fn next_tick_ms(&self, now: u64, ring: bool) -> Option<u32> {
        if !self.started {
            return None;
        }
        let covered = self.ui.mode() != Mode::App && self.focused && !self.off;
        let mut ms = None;
        let mut at = |m: u32| ms = Some(ms.map_or(m, |n: u32| n.min(m)));
        if self.ui.pass.busy() {
            at(CHECKING_MS);
        }
        if self.comp.pending.is_some() {
            at(super::display::FLIP_LATE_MS);
        }
        if covered {
            at(if ring { COVERED_RING_MS } else { COVERED_SAMPLE_MS });
        } else if self.focused && !self.off && self.voice.animating() {
            at(VOICE_ANIM_MS);
        }
        if self.ui.pass.is_set() && !self.ui.pass.locked {
            let left = (self.touched_ns + trusted::AUTO_LOCK_NS).saturating_sub(now);
            at((left / 1_000_000).clamp(10, 60_000) as u32 + 1);
        }
        ms
    }

    /// Every report Touch has for Display while an overlay is up: they are
    /// all the system's (the scene routes nothing to a covered client).
    fn system_touches(&mut self, hw: &mut impl Board, now: u64) {
        self.clear_client_mt();
        for _ in 0..4 * TOUCH_REPORTS {
            let Some((x, y, down)) = hw.ring_next() else { break };
            self.sampled = Some((x, y, down));
            let _ = self.panel(x, y, down, now);
        }
        // Discard any MT snapshots recorded while covered so lockscreen/pad touches never leak.
        while hw.ring_mt_next().is_some() {}
        if !hw.ring_live() {
            if let Some((x, y, down)) = self.sample(hw) {
                let _ = self.panel(x, y, down, now);
            }
        }
    }

    fn primary_changed(&mut self, s: (i32, i32, bool)) -> Option<(i32, i32, bool)> {
        let changed = match self.sampled {
            Some((x, y, d)) => d != s.2 || (s.2 && (x, y) != (s.0, s.1)),
            None => s.2,
        };
        self.sampled = Some(s);
        changed.then_some(s)
    }

    /// Touch's state now, if it changed since the last sample: a press, a
    /// finger that moved, a release.
    fn sample(&mut self, hw: &mut impl Board) -> Option<(i32, i32, bool)> {
        let s = hw.sample()?;
        self.primary_changed(s)
    }

    /// The first call: what Storage says of the key block (a passcode locks
    /// the phone before anything is shown).
    fn start(&mut self, hw: &mut impl Board, now: u64) {
        if self.started {
            return;
        }
        self.started = true;
        let info = key_call(hw, vfsproto::UNLOCK, &[0; vfsproto::ENTROPY]);
        self.ui.pass.boot(info, now);
    }

    /// Whether the Bluetooth service's pairing prompt may be up: the phone
    /// unlocked, no passcode pad, the screen on, the open apps in front with
    /// an app on screen, and that app the one it was shown over.
    fn pairing_allowed(&self) -> bool {
        let p = &self.ui.pass;
        let over = self.ui.prompt.filter(|a| a.by == BLUETOOTH).map_or(self.front_pid, |a| a.pid);
        !p.locked && p.step.is_none() && self.focused && !self.off && self.band.app && self.front_pid != 0 && over == self.front_pid
    }

    /// The Bluetooth service's calls (runtime/protocol.rs BLUETOOTH_COMPONENT):
    /// its pairing prompt, shown over the app in front, and the answer.
    fn bluetooth(&mut self, hw: &mut impl Board, m: Message) -> Message {
        let now = hw.now_ns();
        self.start(hw, now);
        if self.idle(now) {
            self.settle(hw, now);
        }
        let r = match m.key {
            SCREEN_PROMPT if m.value == 0 => {
                self.ui.withdraw_by(BLUETOOTH);
                self.bt_state = 0;
                Message::result(0)
            }
            SCREEN_PROMPT if m.value == trusted::CAP_PAIR => {
                let name = m.text();
                let mut ask = Ask::pair(self.front_pid, &name[..TITLE], &name[24..30], name[30]);
                ask.by = BLUETOOTH;
                if !self.pairing_allowed() {
                    Message::error(DENIED)
                } else if self.ui.prompt.is_some_and(|p| p.by != BLUETOOTH) {
                    // A consent prompt is up: the pairing waits for it.
                    Message::error(BUSY)
                } else if self.ui.ask(ask) {
                    self.bt_state = PROMPT_UP;
                    Message::result(0)
                } else {
                    Message::error(DENIED)
                }
            }
            SCREEN_SYNC => {
                // What the last touches and the Open Runtime's last SYNC changed.
                self.settle(hw, now);
                let mut r = Message::result(0);
                r.arg = self.bt_state;
                if self.bt_state != PROMPT_UP {
                    self.bt_state = 0;
                }
                r
            }
            _ => Message::error(INVALID),
        };
        self.settle(hw, now);
        r
    }

    fn sync(&mut self, hw: &mut impl Board, m: &Message, now: u64) -> Message {
        let asleep = m.value & SYNC_ASLEEP != 0;
        if asleep {
            self.ui.pass.lock();
        }
        let text = m.text();
        let mut band = Band { title: [0; TITLE], len: 0, app: m.value & SYNC_APP != 0, installed: m.value & SYNC_INSTALLED != 0, indicators: 0 };
        band.indicators = (m.value & SYNC_MIC != 0) as u32 | ((m.value & SYNC_CAM != 0) as u32) << 1;
        for &b in text[..TITLE].iter().take_while(|&&b| b != 0) {
            band.title[band.len] = trusted::clean(b);
            band.len += 1;
        }
        self.band = band;
        let counts = (m.arg & 0xffff, m.arg >> 16);
        if counts != self.counts {
            self.counts = counts;
            self.dirty = true;
        }
        let was_off = self.off;
        self.focus(m.value & SYNC_FOCUSED != 0 && !asleep);
        if was_off && !self.off {
            hw.set_brightness(self.brightness);
        }
        self.front_pid = u32::from_le_bytes([m.tail[0], m.tail[1], m.tail[2], m.tail[3]]);
        self.voice.update(m.tail[4], m.tail[5], m.tail[6]);
        self.work(hw, now);
        let _ = self.idle(now);
        Message::result(0)
    }

    /// The Open Runtime is in front now (or not). Coming to the front, its
    /// surface is shown below the band, and the band and any overlay are
    /// drawn again.
    fn focus(&mut self, on: bool) {
        if !on {
            self.focused = false;
            return;
        }
        let back = !self.focused || self.off || self.comp.scene.front() != OPEN;
        if !back {
            return;
        }
        self.focused = true;
        self.off = false;
        self.comp.scene.set_power(true);
        // A built-in app's gesture in progress is cancelled (it is not in front).
        let _ = self.comp.scene.set_front(OPEN, 1, 1);
        self.comp.scene.set_band(BAND_H);
        // Everything of ours again: the client's rows from the surface, the
        // band and the overlay (drawn in `settle`).
        self.comp.scene.damage.add(Rect::new(0, 0, W, H));
        self.drawn_band = None;
        self.dirty = true;
    }

    fn show(&mut self, hw: &mut impl Board, m: &Message) -> Message {
        // data[0]: the surface the frame is in (runtime/open/flip.rs).
        let buf = m.data[0] as usize;
        if !self.focused {
            if buf <= 1 && self.comp.layer.is_none() {
                self.comp.front = Some(buf);
            }
            return Message::error(DENIED);
        }
        let r = Rect::new(m.value & 0xffff, m.value >> 16, m.arg & 0xffff, m.arg >> 16);
        hw.set_open_gpu_dma(buf, m.data[1] != 0);
        let saved = self.comp.budget;
        match self.comp.present_open(hw, OPEN, r, buf) {
            Ok(_) => {
                let did_compose = self.comp.budget.frames != saved.frames;
                let mut a = Message::result(0);
                if did_compose {
                    a.arg = super::scene::ticks_us(self.comp.budget.last, self.comp.budget.ticks_per_ms);
                }
                a
            }
            // Only band rows: nothing of it is the client's to show.
            Err(Refusal::SystemRows) => Message::result(0),
            Err(Refusal::Covered) | Err(Refusal::Off) => Message::error(BUSY),
            Err(Refusal::NotFront) => Message::error(DENIED),
            Err(Refusal::Invalid) => Message::error(INVALID),
        }
    }

    fn put_report(out: &mut Message, idx: usize, b: [u8; 6]) {
        let at = idx * 6;
        for (k, v) in b.iter().enumerate() {
            let i = at + k;
            if i < 32 {
                out.data[i] = *v;
            } else if i < 40 {
                out.tail[i - 32] = *v;
            }
        }
    }

    fn clear_client_mt(&mut self) {
        self.client_slots = [TouchSlot::default(); TOUCH_SLOTS];
        self.client_slot_count = 0;
        self.client_primary_id = 0;
        self.client_any_down = false;
        self.mt_latched = false;
        self.mt_dirty = false;
    }

    fn route_mt_slots(&mut self, ms: &TouchSample, now: u64) {
        if ms.any_down {
            self.touched_ns = now;
        }
        let mut present_mask = 0u16;
        let mut routed = [TouchSlot::default(); TOUCH_SLOTS];
        let mut rcount = 0usize;
        let mut active_down = 0usize;
        for slot in &ms.slots[..ms.count.min(TOUCH_SLOTS)] {
            if slot.id < 16 {
                present_mask |= 1u16 << slot.id;
            }
            if let Route::Client(c) = self.comp.scene.route_slot(slot.id, slot.x, slot.y, slot.down) {
                if c == OPEN && self.focused && self.ui.mode() == Mode::App && rcount < TOUCH_SLOTS {
                    routed[rcount] = *slot;
                    rcount += 1;
                    if slot.down {
                        active_down += 1;
                    }
                }
            }
        }
        self.comp.scene.clear_stale_slots(present_mask);
        let allow_client = self.focused && self.ui.mode() == Mode::App && self.comp.scene.is_on() && !self.comp.scene.covered();
        if !allow_client {
            self.clear_client_mt();
            return;
        }
        self.client_any_down = active_down > 0;
        let was_latched = self.mt_latched;
        if active_down >= 2 {
            self.mt_latched = true;
        } else if active_down == 0 {
            self.mt_latched = false;
        }
        let changed = rcount != self.client_slot_count
            || routed[..rcount] != self.client_slots[..self.client_slot_count]
            || ms.primary_id != self.client_primary_id;
        self.client_slots = routed;
        self.client_slot_count = rcount;
        self.client_primary_id = ms.primary_id;
        if (self.mt_latched || was_latched) && changed {
            self.mt_dirty = true;
        }
    }

    fn touch_slots(&mut self) -> Message {
        let mut out = Message::result(0);
        if !self.focused || self.ui.mode() != Mode::App || !self.comp.scene.is_on() || self.comp.scene.covered() {
            self.clear_client_mt();
            return out;
        }
        self.mt_dirty = false;
        let n = self.client_slot_count.min(TOUCH_SLOTS);
        out.arg = (n as u32) | ((self.client_primary_id as u32) << 8);
        for k in 0..n {
            let s = self.client_slots[k];
            let mut b = [0u8; 6];
            b[..2].copy_from_slice(&(s.x.clamp(0, 0xffff) as u16).to_le_bytes());
            b[2..4].copy_from_slice(&(s.y.clamp(0, 0xffff) as u16).to_le_bytes());
            b[4] = s.id;
            b[5] = (s.down as u8) | ((s.ev & 7) << 1) | (s.p & 0xf0);
            Self::put_report(&mut out, k, b);
        }
        out
    }

    fn touches(&mut self, hw: &mut impl Board, m: &Message, now: u64) -> Message {
        let mut out = Message::result(0);
        let mut n = 0usize;
        let mut push = |x: i32, y: i32, down: bool, slot_meta: u8, n: &mut usize| {
            let mut b = [0u8; 6];
            b[..2].copy_from_slice(&(x.clamp(0, 0xffff) as u16).to_le_bytes());
            b[2..4].copy_from_slice(&(y.clamp(0, 0xffff) as u16).to_le_bytes());
            b[4] = down as u8;
            b[5] = slot_meta;
            Self::put_report(&mut out, *n, b);
            *n += 1;
        };
        let mut ring_primary_seen = false;
        while n < TOUCH_REPORTS {
            let Some((x, y, down, slot_meta)) = hw.ring_next_meta() else { break };
            ring_primary_seen = true;
            self.sampled = Some((x, y, down));
            if let Some((x, y, down)) = self.panel(x, y, down, now) {
                push(x, y, down, slot_meta, &mut n);
            }
        }
        let mut ring_mt_seen = false;
        while let Some(ms) = hw.ring_mt_next() {
            ring_mt_seen = true;
            self.route_mt_slots(&ms, now);
        }
        if m.value & TOUCH_SAMPLE != 0 && n < TOUCH_REPORTS && !(hw.ring_live() && (ring_primary_seen || ring_mt_seen)) {
            if let Some(ms) = hw.sample_multi() {
                if let Some(s) = self.primary_changed((ms.x, ms.y, ms.down)) {
                    if let Some((x, y, down)) = self.panel(s.0, s.1, s.2, now) {
                        push(x, y, down, (ms.primary_id & 0x0f) | 0x80, &mut n);
                    }
                }
                self.route_mt_slots(&ms, now);
            }
        }
        out.arg = n as u32;
        out
    }

    /// A report from the panel. Some: the Open Runtime's to pass on.
    pub fn panel(&mut self, x: i32, y: i32, down: bool, now: u64) -> Option<(i32, i32, bool)> {
        let (x, y) = if down || x != 0 || y != 0 { self.last_xy = (x, y); (x, y) } else { self.last_xy };
        if down && !self.down {
            self.touched_ns = now;
        }
        self.down = down;
        match self.comp.scene.route(x, y, down, false, false) {
            Route::Client(c) if c == OPEN && self.focused => Some((x, y, down)),
            Route::System => {
                self.system_touch(x, y, down, now);
                None
            }
            _ => None,
        }
    }

    /// A touch that is the system's: an overlay's key or button, or a press
    /// on the band (held a second, it goes Home; short tap on left/right ear
    /// controls the voice session).
    fn system_touch(&mut self, x: i32, y: i32, down: bool, now: u64) {
        if self.ui.mode() != Mode::App {
            self.band_press = None;
            let acts = self.ui.touch(x, y, down, now);
            if acts != 0 && self.ui.pass.note == "WAIT" {
                self.events |= EV_WAITED;
            }
            self.apply(acts);
            return;
        }
        if down {
            match &mut self.band_press {
                None if (y as u32) < BAND_H => {
                    self.band_press = Some(BandPress { down_ns: now, sx: x, sy: y, moved: false });
                }
                Some(p) => {
                    let dx = x - p.sx;
                    let dy = y - p.sy;
                    if dx * dx + dy * dy > VOICE_TAP_SLOP_SQ {
                        p.moved = true;
                    }
                }
                _ => {}
            }
        } else if let Some(p) = self.band_press.take() {
            let dt = now.saturating_sub(p.down_ns);
            if dt >= HOLD_NS {
                self.events |= EV_HOME;
            } else if dt <= VOICE_TAP_MAX_NS && !p.moved && (p.sy as u32) < BAND_H {
                let dx = x - p.sx;
                let dy = y - p.sy;
                let debounced = self.last_voice_tap_ns == 0 || now.saturating_sub(self.last_voice_tap_ns) >= VOICE_TAP_DEBOUNCE_NS;
                if dx * dx + dy * dy <= VOICE_TAP_SLOP_SQ && debounced {
                    match ui::voice_ear_target(p.sx) {
                        1 => {
                            self.last_voice_tap_ns = now;
                            self.voice.trigger_flash(1);
                            self.events |= EV_VOICE_LEFT;
                        }
                        2 => {
                            self.last_voice_tap_ns = now;
                            self.voice.trigger_flash(2);
                            self.events |= EV_VOICE_RIGHT;
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn passcode(&mut self, hw: &mut impl Board, m: &Message) -> Message {
        let text = m.text();
        self.kek.copy_from_slice(&text[16..32]);
        let mut r = Message::result(0);
        let ok = if m.value == 1 {
            let salt: [u8; 16] = text[..16].try_into().unwrap_or([0; 16]);
            if salt.iter().all(|&b| b == salt[0]) {
                return Message::error(INVALID);
            }
            if self.ui.pass.locked || self.ui.pass.step.is_some() {
                return Message::error(DENIED);
            }
            let n = hw.kdf_iterations();
            self.ui.pass.new_iterations = n;
            r.arg = n;
            self.ui.pass.begin(Some(salt))
        } else {
            self.ui.pass.begin(None)
        };
        if ok { r } else { Message::error(DENIED) }
    }

    /// A slice of a running passcode check (the key block decides at its end).
    fn work(&mut self, hw: &mut impl Board, now: u64) {
        if !self.ui.pass.busy() {
            return;
        }
        let start = hw.now_ns();
        let kek = self.kek;
        let mut vault = KeyBlock { hw, kek };
        let mut acts = 0;
        while self.ui.pass.busy() && vault.hw.now_ns().saturating_sub(start) < SLICE_NS {
            acts |= self.ui.pass.work(500, now, &mut vault);
        }
        if acts != 0 && self.ui.pass.note == "WRONG PASSCODE" {
            self.events |= EV_WRONG;
        }
        self.apply(acts);
    }

    fn apply(&mut self, acts: u8) {
        if acts & trusted::CHANGED != 0 {
            self.events |= EV_CHANGED;
        }
        if acts & trusted::OPENED != 0 {
            self.events |= EV_OPENED;
        }
        if acts & trusted::REDRAW != 0 {
            self.dirty = true;
        }
    }

    /// After every request: overlays coming and going (covering the client
    /// or giving its rows back), an answered prompt, and the drawing.
    fn settle(&mut self, hw: &mut impl Board, now: u64) {
        if let Some((pid, allow)) = self.ui.answer.take() {
            if self.ui.answer_by == BLUETOOTH {
                // The Bluetooth service's: its next SYNC hears it, the Open Runtime never.
                self.bt_state = if allow { PROMPT_ALLOWED } else { PROMPT_REFUSED };
            } else {
                self.events |= EV_ANSWER | if allow { EV_ALLOW } else { 0 };
                self.answered = pid;
            }
        }
        // The Bluetooth service's prompt goes when its app leaves the front,
        // the phone locks, the pad comes up or the screen goes off.
        if self.ui.prompt.is_some_and(|p| p.by == BLUETOOTH) && !self.pairing_allowed() {
            self.ui.withdraw_by(BLUETOOTH);
            self.bt_state = PROMPT_GONE;
        }
        let mode = self.ui.mode();
        if mode != self.shown {
            let from = self.shown;
            self.shown = mode;
            // Covered, the client's gesture in progress reaches no one; the
            // client's rows come back from its surface when the cover goes.
            self.comp.scene.set_cover(mode != Mode::App);
            // Armed from now, when it is drawn: nothing counted before this.
            self.ui.arm(now, self.down || self.ui.taps.held);
            self.dirty = true;
            self.clear = mode == Mode::Prompt && from != Mode::App;
            self.band_press = None;
        }
        let wait = self.ui.pass.not_before.saturating_sub(now).div_ceil(1_000_000_000);
        if wait != self.wait {
            self.wait = wait;
            self.dirty |= mode != Mode::App;
        }
        self.comp.scene.set_band(BAND_H);
        if mode == Mode::App && self.focused && !self.off {
            self.voice.step(now);
        }
        // The hardware layer (planes.rs) off before system UI is drawn under
        // it, and while the Open Runtime is not in front or the screen is
        // off; on again once the client's rows are its own.
        self.comp.sync_layer(hw, if self.focused && !self.off { OPEN } else { 0 });
        self.draw(hw, mode);
    }

    fn draw(&mut self, hw: &mut impl Board, mode: Mode) {
        if !self.focused || self.off || !hw.scanout_ready() {
            return;
        }
        let clip = self.comp.scene.system_region();
        if mode != Mode::App && self.dirty {
            self.dirty = false;
            let t0 = hw.ticks();
            let was_clear = self.clear;
            let (y0, y1) = {
                let mut pen = Pen { hw: &mut *hw, clip };
                if mode == Mode::Prompt {
                    let clear = core::mem::take(&mut self.clear);
                    if let Some(ask) = self.ui.prompt.as_ref() {
                        ui::prompt(&mut pen, ask, clear);
                    }
                    if clear { (BAND_H, H) } else { (trusted::PROMPT_Y, trusted::PROMPT_Y + trusted::PROMPT_H) }
                } else {
                    ui::overlay(&mut pen, &self.ui, mode, self.wait, self.counts.0, self.counts.1);
                    (BAND_H, H)
                }
            };
            let painted = if mode == Mode::Prompt && !was_clear {
                Rect::new(40, trusted::PROMPT_Y, 680, trusted::PROMPT_Y + trusted::PROMPT_H)
            } else {
                Rect::new(0, y0, W, y1)
            };
            hw.scanout_wrote(painted);
            let pixels = (W * (y1 - y0)) as u64;
            self.comp.finish(hw, t0, pixels, y0, y1);
        }
        let band = (mode, self.band);
        if self.drawn_band != Some(band) || (mode == Mode::App && self.voice.dirty) {
            self.drawn_band = Some(band);
            self.voice.dirty = false;
            let t0 = hw.ticks();
            {
                let mut pen = Pen { hw: &mut *hw, clip };
                if mode != Mode::App {
                    ui::band_system(&mut pen, mode, self.band.indicators);
                } else {
                    let title = if self.band.app { &self.band.title[..self.band.len] } else { &[][..] };
                    ui::band_app(&mut pen, title, self.band.installed && self.band.app, self.band.indicators, &self.voice.render());
                }
            }
            hw.scanout_wrote(Rect::new(0, 0, W, BAND_H));
            self.comp.finish(hw, t0, (W * BAND_H) as u64, 0, BAND_H);
        }
        // The client's rows that show someone else's pixels (it came back
        // to the front, or an overlay went): from its surface, now.
        if mode == Mode::App
            && (!self.comp.scene.damage.is_empty()
                || (hw.open_layer_shadow_latched() && self.comp.pending.is_some()))
        {
            self.comp.compose_open(hw);
        }
    }
}

/// Storage's key block through Display's window (trusted.rs `Vault`).
struct KeyBlock<'a, B: Board> {
    hw: &'a mut B,
    kek: [u8; 16],
}
impl<B: Board> Vault for KeyBlock<'_, B> {
    fn unlock(&mut self, secret: &[u8; 32]) -> Info {
        let mut data = [0u8; vfsproto::ENTROPY + 32];
        data[vfsproto::ENTROPY..].copy_from_slice(secret);
        let r = key_call(self.hw, vfsproto::UNLOCK, &data);
        trusted::wipe(&mut data);
        r.unwrap_or(closed())
    }
    fn set(&mut self, old: Option<&[u8; 32]>, new: Option<&trusted::NewSecret>) -> Info {
        use vfsproto::{ENTROPY, KEY_ALNUM, KEY_NEW, KEY_OLD};
        let mut data = [0u8; vfsproto::SETPIN_LEN];
        // The wrapping salt (mount.rs `set_pin`: the request's random bytes 80..96).
        data[80..96].copy_from_slice(&self.kek);
        let mut flags = 0;
        if let Some(o) = old {
            flags |= KEY_OLD;
            data[ENTROPY + 24..ENTROPY + 56].copy_from_slice(o);
        }
        if let Some(n) = new {
            flags |= KEY_NEW | if n.alnum { KEY_ALNUM } else { 0 };
            data[ENTROPY + 4..ENTROPY + 8].copy_from_slice(&n.iterations.to_le_bytes());
            data[ENTROPY + 8..ENTROPY + 24].copy_from_slice(&n.salt);
            data[ENTROPY + 56..ENTROPY + 88].copy_from_slice(&n.secret);
        }
        data[ENTROPY..ENTROPY + 4].copy_from_slice(&flags.to_le_bytes());
        let r = key_call(self.hw, vfsproto::SETPIN, &data);
        trusted::wipe(&mut data);
        r.unwrap_or(closed())
    }
}

fn closed() -> Info {
    Info { state: State::Closed, ..Info::default() }
}

/// One request to the key block (vfsproto.rs UNLOCK or SETPIN). None:
/// Storage has no disk at all, so nothing was ever kept.
pub fn key_call(hw: &mut impl Board, op: u32, data: &[u8]) -> Option<Info> {
    let r = vfsproto::Req { op, ..vfsproto::Req::default() };
    let Some(n) = vfsproto::encode(hw.key_window(), &r, b"", b"", b"", data) else { return Some(closed()) };
    let code = hw.key_send(n);
    let win = hw.key_window();
    let answer = vfsproto::answer(win);
    let k = vfsproto::KeyInfo::decode(answer.value, win.get(vfsproto::REPLY..vfsproto::REPLY + answer.len.min(vfsproto::KEYINFO)).unwrap_or(&[]));
    // Nothing of the request (a secret) stays in the window.
    win[..vfsproto::REPLY].fill(0);
    if let Some(rest) = win.get_mut(vfsproto::HEAD..n) {
        rest.fill(0);
    }
    match code {
        OK if answer.status == 0 => {}
        OFFLINE => return None,
        _ => return Some(closed()),
    }
    let state = match k.state {
        vfsproto::OPEN => State::Open,
        vfsproto::LOCKED => State::Locked,
        vfsproto::WRONG => State::Wrong,
        vfsproto::WAIT => State::Wait,
        vfsproto::UNSURE => State::Unsure,
        _ => State::Closed,
    };
    Some(Info { state, pin_set: k.pin_set, alnum: k.alnum, failures: k.failures, iterations: k.iterations, wait: k.wait as u64, salt: k.salt })
}
