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
const ISLAND_ANIM_MS: u32 = 16;
/// The droplet is printed at most once in this (a panel frame is 16.7 ms; the timer's 16 ms
/// passes it).
const DROPLET_FRAME_NS: u64 = 15_000_000;
/// A closing waits at most two panel frames for the app under it to hand over a frame.
const CLOSE_WAIT_NS: u64 = 33_400_000;
/// The top strip's pull (device px): down 28 (or a flick of 12 in under a quarter second)
/// opens the agent's screen, up 14 sends the agent away (os/agent.js: dy < -14).
const PULL_OPEN: i32 = 56;
const PULL_FLICK: i32 = 24;
const FLICK_NS: u64 = 250_000_000;
const PUSH_AWAY: i32 = 28;
/// The top strip as the agent's handle (round 22). The owner, 3 December: the power key's
/// droplet is "the trigger instead of the top dynamic island".
const TOP_STRIP_PULL: bool = false;
/// A finger that came down on the band over an app and goes down this far (px, more down than
/// sideways) is the app's from where it came down: Home pulls search from the very top edge
/// (the owner, 3 December: the top-edge pull "still buggy"; a pull begun on the band never
/// reached Home). Twenty px is Home's own slop for that pull, ten logical px.
const BAND_HANDOFF: i32 = 20;

pub trait Board: Hardware {
    /// A monotonic clock.
    fn now_ns(&mut self) -> u64;
    /// The next report Touch put in its interrupt ring (handset), oldest first.
    fn ring_next(&mut self) -> Option<(i32, i32, bool)>;
    /// Touch's interrupt ring is running.
    fn ring_live(&mut self) -> bool;
    /// The controller's state now, from Touch: x, y, finger down.
    fn sample(&mut self) -> Option<(i32, i32, bool)>;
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
    status: u32,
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

/// A value on a spring (response s, damping ratio), stepped by the frame.
#[derive(Clone, Copy, Default)]
struct Sprung {
    x: f32,
    v: f32,
    to: f32,
}

impl Sprung {
    /// True while it moves.
    fn step(&mut self, dt: f32, response: f32, ratio: f32) -> bool {
        if self.x == self.to && self.v == 0.0 {
            return false;
        }
        let w = core::f32::consts::TAU / response;
        let (k, c) = (w * w, 2.0 * ratio * w);
        let n = 4;
        let h = dt / n as f32;
        for _ in 0..n {
            let a = -k * (self.x - self.to) - c * self.v;
            self.v += a * h;
            self.x += self.v * h;
        }
        if (self.x - self.to).abs() < 0.002 && self.v.abs() < 0.02 {
            self.x = self.to;
            self.v = 0.0;
        }
        true
    }
}

/// The island in the band while the agent is there (Faceplate 0.22, os/agent.js): what the
/// runtime says of the agent (SCREEN_SYNC data[28..32]: the island's tone, then its version,
/// the agent's phase and whether it has answered), the answer spring `e` (0.4, 0.88), the dip
/// that says "pull me" (on the snap spring: 9 when the agent comes, 7 when it answers) and the
/// lamp that breathes while it thinks (1 to 0.25 and back in 1.6 s).
/// Rows given back and painted over at once (the band, the droplet): small enough that the
/// panel, reading the memory as it is written, never catches a strip half done.
const STRIP: u32 = 4;

/// Faceplate round 31: the island is out of use (interactions.island, islandLine, agentIsle).
const NO_ISLAND: bool = true;

#[derive(Clone, Copy, Default)]
struct IslandState {
    style: u8,
    phase: u8,
    answered: bool,
    tone: u32,
    shown: bool,
    /// The agent's form is the edge (bit 6): its sides are dots along the corners.
    edged: bool,
    /// The edge in three rows of smaller dots (bit 7; `edgeRows`, round 27), else two.
    three: bool,
    e: Sprung,
    nod: Sprung,
    nod_back: bool,
    think_s: f32,
    last_ns: u64,
    dirty: bool,
}

impl IslandState {
    fn update(&mut self, word: [u8; 4], active: bool) {
        let flags = word[3];
        // round 31: no island in the band; the edge and the droplet are the agent's (the word,
        // tab, hidden and line versions are out of use)
        let style = if active && !NO_ISLAND { (flags >> 3) & 7 } else { 0 };
        let phase = flags & 3;
        let answered = flags & 4 != 0;
        let tone = 0xff00_0000 | (word[0] as u32) << 16 | (word[1] as u32) << 8 | word[2] as u32;
        self.edged = active && flags & 0x40 != 0;
        self.three = flags & 0x80 != 0;
        let shown = style != 0;
        if shown && !self.shown {
            self.e = Sprung::default();
            self.nod = Sprung { to: 9.0, ..Sprung::default() };
            self.nod_back = true;
        }
        if answered != self.answered {
            self.e.to = if answered { 1.0 } else { 0.0 };
            if answered {
                self.nod.to = 7.0;
                self.nod_back = true;
            }
        }
        self.dirty |= (style, phase, answered, tone, shown) != (self.style, self.phase, self.answered, self.tone, self.shown);
        (self.style, self.phase, self.answered, self.tone, self.shown) = (style, phase, answered, tone, shown);
    }

    fn animating(&self) -> bool {
        self.shown && (self.e.x != self.e.to || self.e.v != 0.0 || self.nod.x != self.nod.to || self.nod.v != 0.0 || self.nod_back || (self.phase == ui::PHASE_THINKING && self.style == ui::ISLE_WORD))
    }

    fn step(&mut self, now: u64) {
        let dt = if self.last_ns == 0 { 0.016 } else { (now.saturating_sub(self.last_ns) as f32 * 1e-9).clamp(0.0, 0.064) };
        self.last_ns = now;
        if !self.animating() || dt <= 0.0 {
            return;
        }
        if self.nod_back && (self.nod.x - self.nod.to).abs() < 0.5 {
            self.nod.to = 0.0;
            self.nod_back = false;
        }
        let moved = self.e.step(dt, 0.4, 0.88) | self.nod.step(dt, 0.24, 0.8);
        self.think_s = if self.phase == ui::PHASE_THINKING { (self.think_s + dt) % 1.6 } else { 0.0 };
        self.dirty |= moved || self.phase == ui::PHASE_THINKING;
    }

    fn view(&self, level: f32) -> ui::IslandView {
        // ag-think: 0.8 s each way, ease-in-out, from 1 to 0.25
        let k = if self.think_s < 0.8 { self.think_s / 0.8 } else { (1.6 - self.think_s) / 0.8 };
        let eased = k * k * (3.0 - 2.0 * k);
        ui::IslandView {
            style: if self.shown { self.style } else { 0 },
            phase: self.phase,
            answered: self.answered,
            tone: self.tone,
            e: self.e.x,
            nod: self.nod.x,
            lamp: if self.phase == ui::PHASE_THINKING { 1.0 - 0.75 * eased } else { 1.0 },
            level,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct VoiceState {
    out_history: [u8; 12],
    in_history: [u8; 12],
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
        if active {
            self.out_history.rotate_left(1);
            self.out_history[11] = out_u8;
            self.in_history.rotate_left(1);
            self.in_history[11] = if muted { 0 } else { in_u8 };
        } else {
            self.out_history = [0; 12];
            self.in_history = [0; 12];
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
            out_history: self.out_history,
            in_history: self.in_history,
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
    /// The band is drawn over the app's own pixels (a board without a hardware layer, the app
    /// in front): the app has every row.
    over_app: bool,
    /// Pixel V10 dual-ear top voice glow animation state.
    voice: VoiceState,
    /// The island between the agent's two sides (round 22).
    island: IslandState,
    /// The agent's two sides as dots along the top corners (round 20), over whatever is in
    /// front while the agent is there with the edge as its form.
    edge: ui::Edge,
    edge_on: bool,
    edge_ns: u64,
    /// The edge has just gone: its rows below the band (its dots reach about 110 down, the
    /// band's print 72) are given back once with the band's next print.
    edge_left: bool,
    /// The liquid edge beside the power key: there while the agent is, pulled to open its page.
    droplet: ui::Droplet,
    droplet_ns: u64,
    /// When the finger took the droplet: its gesture's clock counts from here (an f32 of the
    /// nanoseconds since boot steps 8 ms after a day of uptime).
    droplet_t0: u64,
    /// A closing held whole until the app under it hands over a frame, at most until then.
    close_wait: u64,
    /// When the droplet was last printed (once a panel frame), and a print that may not wait
    /// (a finger on it, a change of what it covers).
    droplet_printed: u64,
    droplet_force: bool,
    /// What it covered when it was last drawn (to give those pixels back as it moves).
    droplet_drawn: Rect,
    droplet_dirty: bool,
    droplet_cover: bool,
    /// The agent's liquid at the top edge (`agentDrop`: top, round 34), and whether the agent's
    /// page was in front at the last pass (its leaving runs the liquid's closing).
    drop_top: bool,
    agent_was_front: bool,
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
    /// When the last finger came down: the idle lock's clock.
    pub touched_ns: u64,
    /// A press on the band that began then (while no overlay is up).
    band_press: Option<BandPress>,
    /// A press on the band handed to the app (BAND_HANDOFF): its touches are the app's until
    /// it lifts; `band_down` the press the app is still to be told of, where it began.
    band_handed: bool,
    band_down: Option<(i32, i32)>,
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
        let band = Band { status: 0, title: [0; TITLE], len: 0, app: false, installed: false, indicators: 0 };
        Display {
            comp: Compositor::new(),
            ui: Ui::new(),
            band,
            drawn_band: None,
            over_app: false,
            voice: VoiceState::default(),
            island: IslandState::default(),
            edge: ui::Edge::new(),
            edge_on: false,
            edge_ns: 0,
            edge_left: false,
            droplet: ui::Droplet::new(),
            droplet_ns: 0,
            droplet_t0: 0,
            close_wait: 0,
            droplet_printed: 0,
            droplet_force: false,
            droplet_drawn: Rect::new(0, 0, 0, 0),
            droplet_dirty: false,
            droplet_cover: false,
            drop_top: false,
            agent_was_front: false,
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
            touched_ns: 0,
            band_press: None,
            band_handed: false,
            band_down: None,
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
            Ok(_) => Message::result(0),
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
            SCREEN_LIP => self.lip(&m, now),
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
        if m.key == SCREEN_SHOW || m.key == SCREEN_BACK {
            // The surface to draw next, after the layer is settled.
            let b = self.comp.back();
            r.data[0] = b.buf as u8;
            r.data[1] = b.ready as u8;
            r.data[2] = b.layer as u8;
            // The mark that these say where to draw (runtime/open/scanout.rs).
            r.data[3] = 0x5f;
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
    }

    /// A finger is down, as the Open Runtime may know it: only while nothing
    /// of the system covers its rows (not a key of the lock screen or the
    /// pad). Held when an overlay goes, it is told so in that answer.
    fn client_down(&self) -> bool {
        self.down && self.focused && self.ui.mode() == Mode::App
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
        // the island's dip and its answer spring move at the panel's rate
        if self.focused && !self.off && self.over_app && (self.droplet.visible() || self.droplet_dirty) {
            at(ISLAND_ANIM_MS);
            // a print held back (once a panel frame) is made as soon as it may be: a pass that
            // came early must not push it to the timer's next 16 ms (prints 20 to 30 ms apart)
            if self.droplet_dirty {
                let left = (self.droplet_printed + DROPLET_FRAME_NS).saturating_sub(now);
                at((left.div_ceil(1_000_000) as u32).max(1));
            }
        }
        if !covered && self.focused && !self.off && self.over_app && (self.island.animating() || self.edge_on) {
            at(ISLAND_ANIM_MS);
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
        for _ in 0..4 * TOUCH_REPORTS {
            let Some((x, y, down)) = hw.ring_next() else { break };
            let _ = self.panel(x, y, down, now);
        }
        if !hw.ring_live() {
            if let Some((x, y, down)) = self.sample(hw) {
                let _ = self.panel(x, y, down, now);
            }
        }
    }

    /// Touch's state now, if it changed since the last sample: a press, a
    /// finger that moved, a release.
    fn sample(&mut self, hw: &mut impl Board) -> Option<(i32, i32, bool)> {
        let s = hw.sample()?;
        let changed = match self.sampled {
            Some((x, y, d)) => d != s.2 || (s.2 && (x, y) != (s.0, s.1)),
            None => s.2,
        };
        self.sampled = Some(s);
        changed.then_some(s)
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
        let mut band = Band { status: u32::from_le_bytes(m.data[24..28].try_into().unwrap()), title: [0; TITLE], len: 0, app: m.value & SYNC_APP != 0, installed: m.value & SYNC_INSTALLED != 0, indicators: 0 };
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
        self.island.update([m.data[28], m.data[29], m.data[30], m.data[31]], m.tail[4] & VOICE_ACTIVE != 0);
        self.drop_top = m.tail[7] & 1 != 0;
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
        let before = self.comp.budget.frames;
        match self.comp.present_open(hw, OPEN, r, buf) {
            Ok(_) => {
                // a closing held for this frame: the app under it is in surface now, the liquid
                // runs back from this instant
                if self.droplet.waiting() {
                    self.droplet.go();
                    self.droplet_ns = hw.now_ns();
                }
                // going back to 1 over the app under it: the agent's page is in the surface now
                self.droplet.page_in();
                // its top rows and the band over them, in the same step
                if self.over_app {
                    self.print_band(hw, Mode::App);
                    self.print_droplet(hw);
                }
                let mut a = Message::result(0);
                if self.comp.budget.frames != before {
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

    fn touches(&mut self, hw: &mut impl Board, m: &Message, now: u64) -> Message {
        let mut out = Message::result(0);
        let mut n = 0usize;
        let mut push = |x: i32, y: i32, down: bool, n: &mut usize| {
            let at = *n * 6;
            let bytes = [x.clamp(0, 0xffff) as u16, y.clamp(0, 0xffff) as u16];
            let mut b = [0u8; 6];
            b[..2].copy_from_slice(&bytes[0].to_le_bytes());
            b[2..4].copy_from_slice(&bytes[1].to_le_bytes());
            b[4] = down as u8;
            for (k, v) in b.iter().enumerate() {
                let i = at + k;
                if i < 32 {
                    out.data[i] = *v;
                } else {
                    out.tail[i - 32] = *v;
                }
            }
            *n += 1;
        };
        // (a press on the band may be handed over: room for it and the move that hands it)
        let room = |n: usize, band: bool| n + (band as usize) < TOUCH_REPORTS;
        while room(n, self.band_press.is_some()) {
            let Some((x, y, down)) = hw.ring_next() else { break };
            if let Some((x, y, down)) = self.panel(x, y, down, now) {
                if let Some((bx, by)) = self.band_down.take() {
                    push(bx, by, true, &mut n);
                }
                push(x, y, down, &mut n);
            }
        }
        if m.value & TOUCH_SAMPLE != 0 && room(n, self.band_press.is_some()) {
            if let Some(s) = self.sample(hw) {
                if let Some((x, y, down)) = self.panel(s.0, s.1, s.2, now) {
                    if let Some((bx, by)) = self.band_down.take() {
                        push(bx, by, true, &mut n);
                    }
                    push(x, y, down, &mut n);
                }
            }
        }
        out.arg = n as u32;
        out
    }

    /// A report from the panel. Some: the Open Runtime's to pass on.
    pub fn panel(&mut self, x: i32, y: i32, down: bool, now: u64) -> Option<(i32, i32, bool)> {
        let (x, y) = if down { self.last_xy = (x, y); (x, y) } else { self.last_xy };
        if down && !self.down {
            self.touched_ns = now;
        }
        self.down = down;
        // a press on the band handed to the app: the app's until it lifts
        if self.band_handed {
            self.band_handed = down;
            return self.focused.then_some((x, y, down));
        }
        if let Some(p) = self.band_press.filter(|_| down && cfg!(band_over_app) && self.focused && self.ui.mode() == Mode::App) {
            let (dx, dy) = (x - p.sx, y - p.sy);
            // (decided by the first way it goes: one that went sideways first stays the band's)
            if !p.moved && dy >= BAND_HANDOFF && dy > dx.abs() && !(TOP_STRIP_PULL && self.island.shown) {
                self.band_press = None;
                self.band_handed = true;
                self.band_down = Some((p.sx, p.sy));
                return Some((x, y, down));
            }
        }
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
        if self.ui.mode() == Mode::App && self.droplet_touch(x, y, down, now) {
            return;
        }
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
            // the whole top strip is the agent's handle while it is there (round 22): pulled
            // down it opens the agent's screen, pushed up (14) it sends the agent away
            let dy = y - p.sy;
            if TOP_STRIP_PULL && self.island.shown && dy <= -PUSH_AWAY {
                self.events |= EV_AGENT_AWAY;
                return;
            }
            if TOP_STRIP_PULL && self.island.shown && (dy >= PULL_OPEN || (dy >= PULL_FLICK && dt < FLICK_NS)) {
                self.events |= EV_AGENT_OPEN;
                return;
            }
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
        // The band over the app (the owner, 3 December: "it should flow beyond that, at the whole
        // screen"): on a board whose app rows are copied (no hardware layer) the app has every
        // row, and the band is the time, the charge and the lamps drawn over its pixels, with no
        // ground of its own. System UI keeps its own band.
        self.over_app = cfg!(band_over_app) && mode == Mode::App && !hw.has_open_layer();
        self.comp.scene.set_band(BAND_H);
        self.comp.scene.set_under(self.over_app);
        if mode == Mode::App && self.focused && !self.off {
            self.voice.step(now);
            self.island.step(now);
        }
        // the edge: on while the agent is there with it as its form, on a board whose band is
        // printed over the app
        let edge_on = self.over_app && self.island.edged && self.focused && !self.off;
        self.edge.set_rows(self.island.three);
        if edge_on && !self.edge_on {
            self.edge.start();
            self.edge_ns = now;
        }
        if self.edge_on && !edge_on {
            // its dots below the band would stay frozen on a still app: those rows are given
            // back once, the band printed over them without the edge (os/edge.js stop() clears
            // its whole canvas at once)
            self.edge_left = true;
            self.comp.top_wanted = true;
        }
        self.edge_on = edge_on;
        self.comp.top_rows = if edge_on || self.edge_left { ui::edge::ROWS } else { 0 };
        if edge_on {
            let dt = (now.saturating_sub(self.edge_ns) as f32 * 1e-9).clamp(0.0, 0.05);
            self.edge_ns = now;
            self.edge.phase = match self.island.phase {
                ui::PHASE_THINKING => ui::edge::THINKING,
                ui::PHASE_SPEAKING => ui::edge::SPEAKING,
                _ => ui::edge::LISTENING,
            };
            // the agent's voice on its side only while it speaks; yours on yours
            let agent = if self.island.phase == ui::PHASE_SPEAKING { self.voice.out_env } else { 0.0 };
            self.edge.push(agent, self.voice.in_env);
            self.edge.step(dt);
            self.island.dirty = true;
        }
        self.settle_droplet(mode, now);
        // The hardware layer (planes.rs) off before system UI is drawn under
        // it, and while the Open Runtime is not in front or the screen is
        // off; on again once the client's rows are its own.
        self.comp.sync_layer(hw, if self.focused && !self.off { OPEN } else { 0 });
        self.draw(hw, mode);
    }

    /// The droplet beside the power key: out of the edge while the agent is there and its page
    /// is not in front; while it fills the screen on its way to that page, the app's frames are
    /// held back.
    fn settle_droplet(&mut self, mode: Mode, now: u64) {
        let agent_front = &self.band.title[..self.band.len] == b"AGENT";
        let want = self.over_app && self.focused && !self.off && mode == Mode::App && self.voice.active && !agent_front;
        self.droplet.set_top(self.drop_top);
        // the agent's page has left (its key, or the power key pressed twice): it runs back into
        // the liquid in one movement, and the liquid with it into the edge if the agent has gone
        // too (rounds 33 and 34)
        // Left from the bottom edge, its closing began at the finger's release (SCREEN_LIP) and
        // goes on as it is; left otherwise while a finger held it, it closes from where it stood
        let lip_closing = self.droplet.phase == ui::droplet::CLOSING;
        if self.agent_was_front && !agent_front && !lip_closing && self.over_app && self.focused && !self.off && mode == Mode::App {
            match self.droplet.tracked() {
                Some((p, v)) => self.droplet.close_from(!self.voice.active, p, v),
                None => self.droplet.close(!self.voice.active),
            }
            // held whole until the app now in front has handed over a frame (what is given back
            // around the liquid comes from its surface, which until then holds the agent's last
            // frame), two panel frames at most; then it runs from its first instant (`go`)
            self.droplet.hold();
            self.close_wait = now + CLOSE_WAIT_NS;
            self.droplet_ns = now;
            self.droplet_dirty = true;
            self.droplet_force = true;
        }
        if self.droplet.phase == ui::droplet::TRACK && !(self.over_app && self.focused && !self.off && mode == Mode::App) {
            // held from the bottom edge when system UI came over it or the screen went off: no
            // finger holds it now, it goes back to 1
            self.droplet.track_back(0.0, true);
        }
        if self.droplet.waiting() && now >= self.close_wait {
            self.droplet.go();
            self.droplet_ns = now;
        }
        self.agent_was_front = agent_front;
        self.droplet.set_answered(self.island.answered);
        if !self.voice.active {
            self.droplet.go_too();
        }
        if want {
            self.droplet.show();
        } else if !self.droplet.covers() {
            self.droplet.hide();
        }
        if agent_front {
            self.droplet.fade();
        }
        // the black gives way to the agent's screen's tone as it pours (the tone the agent tells)
        self.droplet.tone = self.island.tone;
        let dt = if self.droplet_ns == 0 { 0.016 } else { (now.saturating_sub(self.droplet_ns) as f32 * 1e-9).clamp(0.0, 0.05) };
        self.droplet_ns = now;
        if self.droplet.visible() && self.droplet.step(dt) {
            self.droplet_dirty = true;
        }
        let cover = self.droplet.covers();
        if cover != self.droplet_cover {
            self.droplet_cover = cover;
            self.comp.scene.set_cover(cover || mode != Mode::App);
            self.droplet_dirty = true;
            self.droplet_force = true;
        }
        let claim = self.droplet.hit().map_or(Rect::new(0, 0, 0, 0), |(x0, y0, x1, y1)| Rect::new(x0, y0, x1, y1));
        self.comp.scene.set_claim(claim);
        let (x0, y0, x1, y1) = self.droplet.bounds();
        self.comp.overlay = if self.droplet.visible() && !cover { Rect::new(x0, y0, x1, y1).bound(&self.droplet_drawn) } else { Rect::new(0, 0, 0, 0) };
        // the screen's outline (held, going back, closing) stands on most of the screen: the
        // app's pixels under it are given back only by its own print, strip by strip with the
        // outline over them, never copied bare a moment before (the owner, 3 December: "the
        // whole screen glitches and flashes")
        self.comp.overlay_own = self.droplet.lip_p().is_some();
    }

    /// The agent's screen held from the bottom edge (SCREEN_LIP; os/agent.js `lip`): the Open
    /// Runtime follows the finger and keeps the agent in front while it drags; the screen is the
    /// liquid's outline at the finger's p, drawn here over what its surface holds (the agent's
    /// page from SEEN_FROM up, the app under it below). Let go, it goes back to 1 on the sheet
    /// spring or closes from where it stands at the hand's speed, and only then does the
    /// runtime hand over to the app under it.
    fn lip(&mut self, m: &Message, now: u64) -> Message {
        let agent_front = &self.band.title[..self.band.len] == b"AGENT";
        let able = self.over_app && self.focused && !self.off && self.ui.mode() == Mode::App;
        let x = f32::from_bits(m.arg);
        if !x.is_finite() {
            return Message::error(INVALID);
        }
        let held = self.droplet.tracked().is_some();
        // printed at once when the runtime asks (the first hold, a change of what the surface
        // holds, a release); a finger's every move is printed once a panel frame
        let mut now_print = m.data[1] != 0 || m.value != LIP_HOLD;
        match m.value {
            LIP_HOLD if able && (agent_front || held) => {
                now_print |= self.droplet.phase != ui::droplet::TRACK;
                let _ = self.droplet.track(x.clamp(-2.0, 2.0), !self.voice.active);
            }
            LIP_BACK if held => self.droplet.track_back(x, m.data[0] != 0),
            LIP_CLOSE if held => {
                self.droplet.track_close(x);
                if m.data[0] == 0 {
                    // the surface still holds the agent's page: held whole until the app under it
                    // hands over a frame (two panel frames at most), as any closing is
                    self.droplet.hold();
                    self.close_wait = now + CLOSE_WAIT_NS;
                }
            }
            LIP_HOLD | LIP_BACK | LIP_CLOSE => return Message::error(DENIED),
            _ => return Message::error(INVALID),
        }
        // what it does next begins now
        self.droplet_ns = now;
        self.droplet_dirty = true;
        self.droplet_force |= now_print;
        let mut r = Message::result(0);
        r.arg = self.droplet.tracked().map_or(0.0f32, |(p, _)| p).to_bits();
        r
    }

    /// A finger on the droplet: taken, pulled in, let go (true if it was the droplet's).
    fn droplet_touch(&mut self, x: i32, y: i32, down: bool, now: u64) -> bool {
        if self.band_press.is_some() {
            return false;
        }
        let (lx, ly) = (x as f32 / 2.0, y as f32 / 2.0);
        if self.droplet.phase == ui::droplet::HELD {
            // seconds since the press, exact whatever the uptime
            let t = now.saturating_sub(self.droplet_t0) as f32 * 1e-9;
            if down {
                self.droplet.drag(lx, ly, t);
            } else {
                match self.droplet.release(t) {
                    ui::droplet::OPEN => self.events |= EV_AGENT_OPEN,
                    // pushed back into the edge (round 32): the agent goes away
                    ui::droplet::AWAY => self.events |= EV_AGENT_AWAY,
                    _ => {}
                }
                // what it does now (pour, leave, return) begins at the lift, not at the last pass
                self.droplet_ns = now;
            }
            self.droplet_dirty = true;
            self.droplet_force = true;
            return true;
        }
        if down && self.droplet.press(lx, ly, 0.0) {
            self.droplet_t0 = now;
            self.droplet_dirty = true;
            self.droplet_force = true;
            return true;
        }
        false
    }

    /// The droplet over the app: the app's pixels it stood on given back, then the droplet over
    /// them, in one step; filling the screen, drawn over what is there.
    fn print_droplet(&mut self, hw: &mut impl Board) {
        if !(self.droplet_dirty || self.comp.overlay_wanted) {
            return;
        }
        // once a panel frame: every request settles it (a SYNC, each touch, the timer), and
        // printing at each would paint the whole screen several times a frame while it pours.
        // The app's pixels newly under it (`overlay_wanted`) and a finger on it never wait
        let now = hw.now_ns();
        if !self.comp.overlay_wanted && !self.droplet_force && now.saturating_sub(self.droplet_printed) < DROPLET_FRAME_NS {
            return;
        }
        self.droplet_printed = now;
        self.droplet_force = false;
        let (x0, y0, x1, y1) = self.droplet.bounds();
        let now_rect = Rect::new(x0, y0, x1, y1);
        let mut area = if self.droplet.visible() { now_rect.bound(&self.droplet_drawn) } else { self.droplet_drawn };
        if self.comp.overlay_wanted && self.comp.overlay_own {
            // what the composition left to this print (compose_open): all of it given back here
            area = area.bound(&self.comp.overlay);
        }
        if area.is_empty() {
            self.droplet_dirty = false;
            self.comp.overlay_wanted = false;
            return;
        }
        let t0 = hw.ticks();
        // filling the screen it only grows: what is under it stays covered; fading, and at the
        // edge, the app's pixels come first. Strip by strip (STRIP rows): each strip given back
        // and painted at once, so the panel, which reads this memory while it is written, never
        // shows the app's pixels without the droplet over them (the owner, 3 December: "the
        // whole screen glitches and flashes")
        let launching = self.droplet.phase == ui::droplet::LAUNCH;
        // where the band lies over the app's top rows, a strip given back is the band's too: it
        // is printed again under the liquid (the top one lies over it)
        let band_rows = if self.edge_on { ui::edge::ROWS } else { BAND_H };
        let level = self.voice.out_env.max(self.voice.in_env);
        let (voice, island) = (self.voice.render(), self.island.view(level));
        let mut y = area.y0;
        while y < area.y1 {
            let strip = Rect::new(area.x0, y, area.x1, (y + STRIP).min(area.y1));
            if !launching {
                self.comp.recopy(hw, strip);
            }
            let mut pen = Pen { hw: &mut *hw, clip: strip };
            if !launching && strip.y0 < band_rows {
                let edge = self.edge_on.then_some(&self.edge);
                ui::band_over_app(&mut pen, self.band.status, self.band.indicators, &voice, &island, edge);
            }
            if self.droplet.visible() {
                ui::paint_droplet(&mut pen, &self.droplet);
            }
            y = strip.y1;
        }
        self.comp.finish(hw, t0, area.area(), area.y0, area.y1);
        self.droplet_drawn = if self.droplet.visible() { now_rect } else { Rect::new(0, 0, 0, 0) };
        self.droplet_dirty = false;
        self.comp.overlay_wanted = false;
    }

    /// The band over the app's own top rows: those rows copied from its surface anew and the
    /// time, the charge and the lamps printed over them, one right after the other, whenever
    /// the rows or the band changed.
    fn print_band(&mut self, hw: &mut impl Board, mode: Mode) {
        let band = (mode, self.band);
        if !(self.comp.top_wanted || self.drawn_band != Some(band) || self.voice.dirty || self.island.dirty) {
            return;
        }
        let rows = if self.edge_on || self.edge_left { ui::edge::ROWS } else { BAND_H };
        if !self.comp.has_surface() {
            return;
        }
        self.edge_left = false;
        self.drawn_band = Some(band);
        self.voice.dirty = false;
        self.island.dirty = false;
        let t0 = hw.ticks();
        // strip by strip: the app's rows given back and the band printed over them at once, so
        // the panel never reads a strip without its band (the edge flashed: "super flashy")
        let level = self.voice.out_env.max(self.voice.in_env);
        let (voice, island) = (self.voice.render(), self.island.view(level));
        let mut y = 0;
        while y < rows {
            let strip = Rect::new(0, y, W, (y + STRIP).min(rows));
            self.comp.recopy(hw, strip);
            let mut pen = Pen { hw: &mut *hw, clip: strip };
            let edge = self.edge_on.then_some(&self.edge);
            ui::band_over_app(&mut pen, self.band.status, self.band.indicators, &voice, &island, edge);
            // the liquid at the top edge lies over the band: printed with it, never erased by it;
            // so does the pour over these rows, whose own print comes once a panel frame (the app
            // would show through its top until then)
            if self.droplet.visible() {
                ui::paint_droplet(&mut pen, &self.droplet);
            }
            y = strip.y1;
        }
        self.comp.top_wanted = false;
        self.comp.finish(hw, t0, (W * rows) as u64, 0, rows);
    }

    fn draw(&mut self, hw: &mut impl Board, mode: Mode) {
        if !self.focused || self.off {
            return;
        }
        let clip = self.comp.scene.system_region();
        if mode != Mode::App && self.dirty {
            self.dirty = false;
            let t0 = hw.ticks();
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
            let pixels = (W * (y1 - y0)) as u64;
            self.comp.finish(hw, t0, pixels, y0, y1);
        }
        if self.over_app {
            // the app's rows, then the band over its top rows when they or the band changed
            if !self.comp.scene.damage.is_empty() {
                self.comp.compose_open(hw);
            }
            self.print_band(hw, mode);
            self.print_droplet(hw);
            return;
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
                    ui::band_app(&mut pen, self.band.status, self.band.indicators, &self.voice.render());
                }
            }
            self.comp.finish(hw, t0, (W * BAND_H) as u64, 0, BAND_H);
        }
        // The client's rows that show someone else's pixels (it came back
        // to the front, or an overlay went): from its surface, now.
        if mode == Mode::App && !self.comp.scene.damage.is_empty() {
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
