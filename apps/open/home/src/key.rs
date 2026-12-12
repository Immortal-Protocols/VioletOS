//! (9 Dec) The agent's key at the foot of Home (Faceplate os/agentkey.js, `interactions.agentKey`;
//! references owner-akey-{capsule,thumb,bar}-{rest,listen,build,done}), in the form the look
//! chooses (`agentKey`; off by default, and then nothing of it is drawn):
//!
//! - capsule: black, 52 high, in the middle 28 over the foot: the ring 28, 12 in, and what the
//!   agent does 10 beside it (15/20 white); as wide as its words, 22 after them.
//! - thumb: a round black key 64, 24 from the right edge, the ring 40 in it; what the agent does
//!   in a grey label 40 high beside it (none at rest); a build goes round the key, 4 outside it.
//! - bar: black, 56 high, Home's margin from each side: the ring 30, the words (soft at rest),
//!   a white microphone key 40 at the right.
//!
//! All stand over a fade 120 high, from nothing to the ground in its first 62 %. Home keeps 96
//! more free under its last tile while the look has a key. A tap opens the agent out of the
//! key (the runtime grows its app from the key's box); a hold talks at once, as the bar's
//! microphone does.
//!
//! (9 Dec, refined from iOS 27's Dynamic Island: `interactions.agentKey.motion`, os/agentkey.js)
//! It moves as the browser's key does, frame for frame, every number a function of the clock
//! (`Motion`, `Seg`, `pulse_at`): the capsule's width (the thumb's label) on ONE spring, from
//! where it is with the speed it has; the words crossing inside the moving shape (the old
//! leaving quickly and squishing toward the ring, the new coming a moment later); pressed, it
//! grows as the island does under a finger and settles back; a build landing on Home gets the
//! island's pulse once. What the agent does comes from the runtime's shared settings the
//! agent writes (agent.ui: its voice; agent.isle: thinking; agent.build: the Mac's build, which
//! Home also shows as the tile first on Home, build.rs), see `doing`.
use std::time::{Duration, Instant};

use violet::faceplate::{self as fp, building::Build, interactions::{agent_key as K, agent_key::motion as MV, building}, ring, Typography};
use violet::{mix, Canvas, Color, Rect};

use crate::ui::{AgentPhase, State};

/// The key (black; pressed it grows, os/agentkey.js `pulseAt`, it no longer darkens), and what
/// is printed on it.
const BLACK: Color = 0xFF00_0000;
const WHITE: Color = 0xFFFF_FFFF;
/// White at 56 % on black (`.ak-of`, the bar's words at rest), at 22 % (the line's track).
const SOFT: Color = 0xFF8F_8F8F;
const TRACK: Color = 0xFF38_3838;
/// The thumb's label (#f0f0f0, black print, its "2 of 3" black at 56 %) and the build's arc
/// round the key (#e0e0e0, the share in black).
const LABEL: Color = 0xFFF0_F0F0;
const LABEL_SOFT: Color = 0xFF6A_6A6A;
const ARC_TRACK: Color = 0xFFE0_E0E0;
/// How long the key says that a built app is on Home (the design shows each stage of a build
/// `stepSeconds`; it gives no time of its own for this one).
pub const DONE_FOR: Duration = Duration::from_secs(building::STEP_SECONDS as u64);
/// The ring's frames: as the other rings in keys are drawn (missions, My Violet).
pub const RING_EVERY: f64 = 33.0;
/// While the key itself moves (its width, its words, its pulse): every frame of the screen.
pub const FRAME_EVERY: f64 = 1000.0 / 60.0;
pub const SCREEN_W: f32 = SCREEN.0;

const SCREEN: (f32, f32) = (fp::tokens::device::HANDSET.width, fp::tokens::device::HANDSET.height);
/// Top of the bottom fade zone above the agent's key (logical pt).
pub const AREA_TOP: f32 = 660.0;
/// Logical y where the fade reaches 100% solid `ground` — cleanly above every pill top
/// (`Thumb` at 708.0, `Bar` at 716.0, `Capsule` at 720.0).
pub const SOLID_Y: f32 = 700.0;
pub const FADE_H: f32 = SCREEN.1 - AREA_TOP;
/// Extra bottom scroll clearance reserved below the last row when the agent's key is shown
/// (`800 - foot(28) - 124 = 648`, leaving 12 pt crisp gap above `AREA_TOP = 660`).
pub const ROOM: f32 = 124.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Capsule,
    Thumb,
    Bar,
}

/// The form the look chooses; None while it is off.
pub fn form() -> Option<Form> {
    match fp::look().settings.get("agentKey") {
        "capsule" => Some(Form::Capsule),
        "thumb" => Some(Form::Thumb),
        "bar" => Some(Form::Bar),
        _ => None,
    }
}

/// What the agent is doing, as the key says it (os/agentkey.js `DOING`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doing {
    Rest,
    Listen,
    Think,
    /// the Mac builds `title`; `step` of the design's three (0, 1, 2)
    Build { title: String, step: usize },
    /// `title` was built and is on Home now
    Done { title: String },
}

impl Doing {
    pub fn ring(&self) -> ring::Mode {
        match self {
            Doing::Rest | Doing::Done { .. } => ring::Mode::Idle,
            Doing::Listen => ring::Mode::Listen,
            Doing::Think => ring::Mode::Think,
            Doing::Build { .. } => ring::Mode::Build,
        }
    }

    pub fn says(&self) -> String {
        match self {
            Doing::Rest => "Ask Violet".into(),
            Doing::Listen => "Listening".into(),
            Doing::Think => "Thinking".into(),
            Doing::Build { title, .. } => format!("Building {title}"),
            Doing::Done { title } => format!("{title} is on Home"),
        }
    }

    /// "2 of 3" while it builds.
    pub fn of(&self) -> Option<String> {
        match self {
            Doing::Build { step, .. } => Some(format!("{} of {}", step + 1, building::STEPS.len())),
            _ => None,
        }
    }

    /// How far the build's line (or the thumb's arc) is filled: the middle of the step's share.
    pub fn filled(&self) -> Option<f32> {
        match self {
            Doing::Build { step, .. } => Some((*step as f32 + 0.5) / building::STEPS.len() as f32),
            _ => None,
        }
    }
}

/// What the agent is doing for the key, from what Home last heard: thinking (agent.isle) first,
/// then its voice (agent.ui: listening, coming to listen or speaking, a conversation going on),
/// then the Mac's build (agent.build; a failed one is left to the tile first on Home), then an
/// app built a moment ago (`State::built`, `DONE_FOR`), else at rest.
pub fn doing(s: &State, now: Instant) -> Doing {
    if s.agent.thinking {
        return Doing::Think;
    }
    if matches!(s.agent.phase, AgentPhase::Listening | AgentPhase::Connecting | AgentPhase::Speaking) {
        return Doing::Listen;
    }
    if let Some(b) = s.build.as_ref().filter(|b| b.moving()) {
        return Doing::Build { title: b.title.clone(), step: b.stage.step().unwrap_or(0) };
    }
    if let Some((title, _)) = s.built.as_ref().filter(|(_, at)| now.saturating_duration_since(*at) < DONE_FOR) {
        return Doing::Done { title: title.clone() };
    }
    Doing::Rest
}

/// A build that was there and is not any more, and did not fail: it was installed (the agent
/// says "-" only then, building.rs), and the key says so for a moment.
pub fn installed(was: Option<&Build>, now: Option<&Build>) -> Option<String> {
    match (was, now) {
        (Some(b), None) if b.moving() => Some(b.title.clone()),
        _ => None,
    }
}

/// The room Home keeps under its last tile while the look has a key (`--os-akey-room`).
pub fn room() -> f32 {
    if form().is_some() { ROOM } else { 0.0 }
}

/// The fade zone the key stands over: from `AREA_TOP` (660 pt) to the bottom of the screen.
pub fn area() -> Rect {
    fp::bounds(0.0, AREA_TOP, SCREEN.0, FADE_H)
}

/// Where everything of the key stands, logical (os/agentkey.js CSS).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub form: Form,
    /// the black key: x, y, width, height (round by half its height)
    pub key: (f32, f32, f32, f32),
    /// the ring: centre and size
    pub ring: (f32, f32, f32),
    /// what it says: x, top of the line, the words (cut to their room), their style's size
    pub words: Option<(f32, f32, String, f32)>,
    pub of: Option<(f32, f32, String)>,
    /// the build's line: x, y, width (2 high), and the share filled
    pub line: Option<(f32, f32, f32, f32)>,
    /// the thumb's label: x, y, width, height
    pub label: Option<(f32, f32, f32, f32)>,
    /// the thumb's arc round the key while it builds: the share filled
    pub arc: Option<f32>,
    /// the bar's microphone key: centre and size
    pub mic: Option<(f32, f32, f32)>,
}

/// 15/20 on the black keys, 14/20 in the thumb's label (Inter's tracking as the reference sets
/// it, -0.112 px).
fn words_style(size: f32) -> fp::Style {
    fp::Style { size, line: 20.0, tracking_em: -0.112 / size, ..fp::t().body }
}

pub fn layout(form: Form, doing: &Doing, f: &Typography) -> Layout {
    let (w, h) = SCREEN;
    let says = doing.says();
    let of = doing.of();
    match form {
        Form::Capsule => {
            let (height, ring) = (K::capsule::HEIGHT, K::capsule::RING);
            let style = words_style(15.0);
            let of_w = of.as_ref().map_or(0.0, |o| 10.0 + f.width(style, o));
            // padding 0 22 0 12, the ring, a gap of 10; never wider than the screen less 48
            let most = w - 48.0;
            let room = (most - 12.0 - ring - 10.0 - of_w - 22.0).max(0.0);
            let words = f.fit(style, &says, room);
            let width = 12.0 + ring + 10.0 + f.width(style, &words) + of_w + 22.0;
            let (x, y) = ((w - width) / 2.0, h - K::BOTTOM - height);
            let mid = y + height / 2.0;
            let wx = x + 12.0 + ring + 10.0;
            Layout {
                form,
                key: (x, y, width, height),
                ring: (x + 12.0 + ring / 2.0, mid, ring),
                of: of.map(|o| (wx + f.width(style, &words) + 10.0, mid - 10.0, o)),
                words: Some((wx, mid - 10.0, words, 15.0)),
                line: doing.filled().map(|share| (x + 20.0, y + height - 7.0 - 2.0, width - 40.0, share)),
                label: None,
                arc: None,
                mic: None,
            }
        }
        Form::Thumb => {
            let size = K::thumb::SIZE;
            let (x, y) = (w - K::thumb::SIDE - size, h - K::BOTTOM - size);
            let (cx, cy) = (x + size / 2.0, y + size / 2.0);
            // the label: 40 high, its right 10 from the key, padding 0 16, a gap of 8; none at rest
            let label = (*doing != Doing::Rest).then(|| {
                let (width, words) = thumb_label(doing, f);
                let right = x - 10.0;
                ((right - width, cy - 20.0, width, 40.0), words)
            });
            let style = words_style(14.0);
            Layout {
                form,
                key: (x, y, size, size),
                ring: (cx, cy, K::thumb::RING),
                words: label.as_ref().map(|((lx, ly, _, _), words)| (lx + 16.0, ly + 10.0, words.clone(), 14.0)),
                of: label.as_ref().and_then(|((lx, ly, _, _), words)| of.clone().map(|o| (lx + 16.0 + f.width(style, words) + 8.0, ly + 10.0, o))),
                line: None,
                label: label.map(|(r, _)| r),
                arc: doing.filled(),
                mic: None,
            }
        }
        Form::Bar => {
            let (height, ring) = (K::bar::HEIGHT, K::bar::RING);
            let (x, y, width) = (K::bar::SIDE, h - K::BOTTOM - height, w - 2.0 * K::bar::SIDE);
            let mid = y + height / 2.0;
            let style = words_style(15.0);
            // padding 0 8 0 14, gaps of 12; the microphone 40 at the right; "2 of 3" 4 before
            // the gap to it
            let mic_x = x + width - 8.0 - 40.0;
            let of_w = of.as_ref().map_or(0.0, |o| f.width(style, o));
            let wx = x + 14.0 + ring + 12.0;
            let end = if of.is_some() { mic_x - 12.0 - 4.0 - of_w - 12.0 } else { mic_x - 12.0 };
            let words = f.fit(style, &says, (end - wx).max(0.0));
            Layout {
                form,
                key: (x, y, width, height),
                ring: (x + 14.0 + ring / 2.0, mid, ring),
                words: Some((wx, mid - 10.0, words, 15.0)),
                of: of.map(|o| (mic_x - 12.0 - 4.0 - of_w, mid - 10.0, o)),
                line: doing.filled().map(|share| (x + 26.0, y + height - 5.0 - 2.0, width - 52.0, share)),
                label: None,
                arc: None,
                mic: Some((mic_x + 20.0, mid, 40.0)),
            }
        }
    }
}

/// The thumb's label for what the agent does: its width and its words (cut to the room beside
/// the key), as it stands when it is out (at rest too: it grows out of the key to that width).
fn thumb_label(doing: &Doing, f: &Typography) -> (f32, String) {
    let style = words_style(14.0);
    let of_w = doing.of().as_ref().map_or(0.0, |o| 8.0 + f.width(style, o));
    let most = SCREEN.0 - (K::thumb::SIDE + K::thumb::SIZE + 34.0);
    let words = f.fit(style, &doing.says(), (most - 32.0 - of_w).max(0.0));
    (16.0 + f.width(style, &words) + of_w + 16.0, words)
}

/// The width the moving shape comes to rest at for `doing`: the capsule's, or the thumb's
/// label's (os/agentkey.js `target`); the bar does not change its width.
pub fn shape_width(form: Form, doing: &Doing, f: &Typography) -> f32 {
    match form {
        Form::Capsule => layout(form, doing, f).key.2,
        Form::Thumb => thumb_label(doing, f).0,
        Form::Bar => layout(form, doing, f).key.2,
    }
}

// ---------- motion: every number a function of the clock (os/agentkey.js)

/// The closed-form damped spring (src/motion/spring.js `springAt`): where it is and how fast it
/// goes `t` s after it set off from `x0` with speed `v0` toward `to`. The design's springs here
/// are never over-damped; a ratio of 1 or more is taken as critical.
pub fn spring_at(response: f32, zeta: f32, x0: f32, to: f32, v0: f32, t: f32) -> (f32, f32) {
    let w0 = std::f32::consts::TAU / response;
    let d = x0 - to;
    if zeta < 1.0 {
        let wd = w0 * (1.0 - zeta * zeta).sqrt();
        let a = zeta * w0;
        let c2 = (v0 + a * d) / wd;
        let e = (-a * t).exp();
        let (s, c) = (wd * t).sin_cos();
        (to + e * (d * c + c2 * s), e * ((c2 * wd - a * d) * c - (a * c2 + d * wd) * s))
    } else {
        let c2 = v0 + w0 * d;
        let e = (-w0 * t).exp();
        (to + e * (d + c2 * t), e * (c2 - w0 * (d + c2 * t)))
    }
}

/// One value on a spring, as a function of the clock alone: the browser's SpringValue, which
/// starts each movement from where the value is with the speed it has. A movement may wait
/// (`go_after`); waiting, it stands where it was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub x0: f32,
    pub v0: f32,
    pub to: f32,
    pub at: Option<Instant>,
    pub spring: [f32; 2],
}

impl Seg {
    pub fn still(x: f32) -> Self {
        Seg { x0: x, v0: 0.0, to: x, at: None, spring: [1.0, 1.0] }
    }
    /// Where it is and its speed at `now`.
    pub fn value(&self, now: Instant) -> (f32, f32) {
        match self.at {
            None => (self.to, 0.0),
            Some(at) if now < at => (self.x0, self.v0),
            Some(at) => spring_at(self.spring[0], self.spring[1], self.x0, self.to, self.v0, now.duration_since(at).as_secs_f32()),
        }
    }
    pub fn x(&self, now: Instant) -> f32 {
        self.value(now).0
    }
    pub fn go(&mut self, to: f32, spring: [f32; 2], now: Instant) {
        self.go_after(to, spring, 0.0, now);
    }
    pub fn go_after(&mut self, to: f32, spring: [f32; 2], delay: f32, now: Instant) {
        let (x, v) = self.value(now);
        *self = Seg { x0: x, v0: v, to, at: Some(now + Duration::from_secs_f32(delay.max(0.0))), spring };
    }
    /// Within `eps` of its place and all but still.
    pub fn settled(&self, now: Instant, eps: f32) -> bool {
        let (x, v) = self.value(now);
        self.at.is_none() || (self.at.is_some_and(|at| now >= at) && (x - self.to).abs() < eps && v.abs() < eps * 20.0)
    }
}

/// The island's pulse (os/agentkey.js `pulseAt`): its scale `t` s after the finger came down,
/// the finger up after `up` s (f32::INFINITY while it is down): toward `toward` on the press's
/// `out` spring for as long as the finger is down but at most out[2] s, then back to 1 on its
/// `back` spring from where it is, with the speed it has.
pub fn pulse_at(t: f32, up: f32, toward: f32) -> f32 {
    let (o, b) = (MV::press::OUT, MV::press::BACK);
    let out = up.min(o[2]).max(0.0);
    if t <= out {
        return spring_at(o[0], o[1], 1.0, toward, 0.0, t.max(0.0)).0;
    }
    let (x, v) = spring_at(o[0], o[1], 1.0, toward, 0.0, out);
    spring_at(b[0], b[1], x, 1.0, v, t - out).0
}

/// What a part `width` px wide is pulled toward when pressed: the island's own pull, or for a
/// wider part the island's pixels (os/agentkey.js `pressScale`).
pub fn press_toward(width: f32) -> f32 {
    1.0 + (MV::press::TOWARD - 1.0) * (MV::press::ISLAND / width.max(1.0)).min(1.0)
}

/// A press of the key (or the bar's microphone) and its pulse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulse {
    pub at: Instant,
    /// how long the finger was down (s); None while it is
    pub up: Option<f32>,
    pub toward: f32,
    pub part: Press,
}

impl Pulse {
    pub fn scale(&self, now: Instant) -> f32 {
        pulse_at(now.saturating_duration_since(self.at).as_secs_f32(), self.up.unwrap_or(f32::INFINITY), self.toward)
    }
    pub fn over(&self, now: Instant) -> bool {
        self.up.is_some_and(|up| now.saturating_duration_since(self.at).as_secs_f32() > up + MV::press::SETTLE)
    }
}

/// How the key moves: kept by Home, told each new thing the agent does (`go`) and each press;
/// what is drawn is read from it at the frame's time (`draw`).
#[derive(Clone, Debug, Default)]
pub struct Motion {
    pub form: Option<Form>,
    pub doing: Option<Doing>,
    /// the capsule's width, or the thumb's label's
    pub width: Option<Seg>,
    /// the thumb's label: 1 out, 0 gone into the key
    pub shown: Option<Seg>,
    /// the build's share (the line, the thumb's arc), and its track's light
    pub share: Option<Seg>,
    pub track: Option<Seg>,
    /// the light of the words now, and the words leaving with theirs
    pub words: Option<Seg>,
    pub old: Option<(Doing, Seg)>,
    pub pulse: Option<Pulse>,
}

impl Motion {
    /// Stand at `doing` at once (Home appearing, another form): nothing moves.
    pub fn set(&mut self, form: Form, doing: &Doing, f: &Typography) {
        let build = matches!(doing, Doing::Build { .. });
        *self = Motion {
            form: Some(form),
            doing: Some(doing.clone()),
            width: Some(Seg::still(shape_width(form, doing, f))),
            shown: Some(Seg::still(if *doing == Doing::Rest { 0.0 } else { 1.0 })),
            share: Some(Seg::still(doing.filled().unwrap_or(0.0))),
            track: Some(Seg::still(if build { 1.0 } else { 0.0 })),
            words: Some(Seg::still(1.0)),
            old: None,
            pulse: self.pulse,
        };
    }

    /// Go to `doing` from where everything stands at `now` (os/agentkey.js `move`): the shape
    /// on the island's spring, the old words out on the quick spring, the new ones in after a
    /// moment, the build's line on its own; a build that landed gets the island's pulse.
    pub fn go(&mut self, form: Form, doing: &Doing, f: &Typography, now: Instant) {
        let Some(was) = self.doing.clone().filter(|_| self.form == Some(form)) else {
            self.set(form, doing, f);
            return;
        };
        if was == *doing {
            return;
        }
        let mut old = self.words.unwrap_or(Seg::still(1.0));
        old.go(0.0, MV::words::OUT, now);
        self.old = Some((was.clone(), old));
        let mut words = Seg::still(0.0);
        words.go_after(1.0, MV::words::IN, MV::words::DELAY, now);
        self.words = Some(words);
        let seg = |s: &mut Option<Seg>, x: f32, to: f32, spring: [f32; 2]| s.get_or_insert(Seg::still(x)).go(to, spring, now);
        seg(&mut self.width, shape_width(form, &was, f), shape_width(form, doing, f), MV::MORPH);
        seg(&mut self.share, was.filled().unwrap_or(0.0), doing.filled().unwrap_or(0.0), MV::LINE);
        let (build, was_build) = (matches!(doing, Doing::Build { .. }), matches!(was, Doing::Build { .. }));
        if build != was_build {
            let spring = if build { MV::words::IN } else { MV::words::OUT };
            seg(&mut self.track, if was_build { 1.0 } else { 0.0 }, if build { 1.0 } else { 0.0 }, spring);
        }
        if form == Form::Thumb {
            seg(&mut self.shown, if was == Doing::Rest { 0.0 } else { 1.0 }, if *doing == Doing::Rest { 0.0 } else { 1.0 }, MV::MORPH);
        }
        if matches!(doing, Doing::Done { .. }) && was_build {
            self.ack(shape_width(form, doing, f).max(if form == Form::Thumb { K::thumb::SIZE } else { 0.0 }), now);
        }
        self.doing = Some(doing.clone());
    }

    /// The finger came down on the key (or the microphone) `width` px wide.
    pub fn press(&mut self, part: Press, width: f32, now: Instant) {
        self.pulse = Some(Pulse { at: now, up: None, toward: press_toward(width), part });
    }

    /// The finger went up.
    pub fn lift(&mut self, now: Instant) {
        if let Some(p) = self.pulse.as_mut().filter(|p| p.up.is_none()) {
            p.up = Some(now.saturating_duration_since(p.at).as_secs_f32());
        }
    }

    /// The island's acknowledging pulse: a tap's (`press.tap`).
    pub fn ack(&mut self, width: f32, now: Instant) {
        self.pulse = Some(Pulse { at: now, up: Some(MV::press::TAP), toward: press_toward(width), part: Press::Key });
    }

    /// How long the finger has been down on the key (s), while it is.
    pub fn held(&self, now: Instant) -> Option<f32> {
        self.pulse.filter(|p| p.up.is_none() && p.part == Press::Key).map(|p| now.saturating_duration_since(p.at).as_secs_f32())
    }

    /// Whether anything of it still moves at `now` (Home draws it every frame until it rests).
    pub fn moving(&self, now: Instant) -> bool {
        let segs = [(self.width, 0.05), (self.shown, 0.002), (self.share, 0.001), (self.track, 0.002), (self.words, 0.002)];
        segs.iter().any(|(s, eps)| s.is_some_and(|s| !s.settled(now, *eps)))
            || self.old.as_ref().is_some_and(|(_, s)| !s.settled(now, 0.002))
            || self.pulse.is_some_and(|p| !p.over(now))
    }

    fn val(s: Option<Seg>, now: Instant, or: f32) -> f32 {
        s.map_or(or, |s| s.x(now))
    }
}

impl Layout {
    /// The key's box on the glass (what opens the agent; for the bar, all of it but the
    /// microphone, `mic_rect`).
    pub fn key_rect(&self) -> Rect {
        let (x, y, w, h) = self.key;
        fp::bounds(x, y, w, h)
    }

    pub fn mic_rect(&self) -> Option<Rect> {
        self.mic.map(|(cx, cy, s)| fp::bounds(cx - s / 2.0, cy - s / 2.0, s, s))
    }

    /// Where the ring is drawn (its dust is cut to its box).
    pub fn ring_rect(&self) -> Rect {
        let (cx, cy, s) = self.ring;
        fp::bounds(cx - s / 2.0, cy - s / 2.0, s, s).inset(-2)
    }
}

/// The ring at `t` seconds centred at (cx, cy), `size` across; with reduced motion it stands,
/// settled in its mode. (It keeps its size while the key is pressed: ring.rs knows a ring again
/// by its size, and a ring at a new size each frame would start afresh and lose its blend.)
fn draw_ring(canvas: &mut Canvas, (cx, cy, size): (f32, f32, f32), mode: ring::Mode, t: f64) {
    let previous = canvas.clip();
    canvas.set_clip(previous.intersect(fp::bounds(cx - size / 2.0, cy - size / 2.0, size, size)));
    if fp::look().settings.is("reduce", "on") {
        ring::Ring::settled(ring::POINTS, mode, 0.0).draw(canvas, cx, cy, size, WHITE);
    } else {
        ring::draw(canvas, cx, cy, size, mode, t, WHITE);
    }
    canvas.set_clip(previous);
}

/// Smoothly dissolve tiles over `AREA_TOP..SOLID_Y` (`660..700` pt) into solid `ground` on a
/// 40 pt smoothstep S-curve, then fill solid `ground` from `SOLID_Y` to the bottom edge so cards
/// never butt against or bleed around the `Ask Violet` bar (`716..772` pt).
fn fade(canvas: &mut Canvas, ground: Color) {
    let r = area().intersect(canvas.clip());
    if r.is_empty() {
        return;
    }
    let top = fp::px(AREA_TOP) as f32;
    let solid_px = fp::px(SOLID_Y);
    let span = (solid_px as f32 - top).max(1.0);
    let fade_end = r.y1.min(solid_px);
    for y in r.y0..fade_end {
        let t = ((y as f32 + 0.5 - top) / span).clamp(0.0, 1.0);
        let a = t * t * (3.0 - 2.0 * t);
        let w = (a * 256.0).round() as u32;
        if w >= 256 {
            canvas.fill(Rect::new(r.x0, y, r.x1, y + 1), ground);
        } else if w > 0 {
            canvas.blend_span_weight(y, r.x0, r.x1, ground, w);
        }
    }
    if r.y1 > solid_px {
        canvas.fill(Rect::new(r.x0, r.y0.max(solid_px), r.x1, r.y1), ground);
    }
}

/// An arc round (cx, cy) from the top, clockwise, `share` of a turn (device px).
fn arc_from_top(canvas: &mut Canvas, cx: f32, cy: f32, r: f32, width: f32, share: f32, c: Color) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let from = FRAC_PI_2 - share.clamp(0.0, 1.0) * 2.0 * PI;
    if from >= -PI {
        canvas.arc(cx, cy, r, width, from, FRAC_PI_2, c);
    } else {
        canvas.arc(cx, cy, r, width, -PI, FRAC_PI_2, c);
        canvas.arc(cx, cy, r, width, from + 2.0 * PI, PI, c);
    }
    // the round end at the top (stroke-linecap round)
    canvas.circle(cx, cy - r, width / 2.0, c);
    let end = from;
    canvas.circle(cx + r * end.cos(), cy - r * end.sin(), width / 2.0, c);
}

/// The microphone (os/agentkey.js MIC, 18 on its 18 grid, a line of 1.6) centred at (cx, cy).
fn mic_mark(canvas: &mut Canvas, cx: f32, cy: f32, c: Color) {
    use std::f32::consts::PI;
    let s = fp::SCALE;
    let (ox, oy) = ((cx - 9.0) * s, (cy - 9.0) * s);
    let p = |x: f32, y: f32| (ox + x * s, oy + y * s);
    let w = 1.6 * s;
    // the capsule: x 6.5 to 11.5, y 2 to 11, round by 2.5
    for x in [6.5, 11.5] {
        let (a, b) = (p(x, 4.5), p(x, 8.5));
        canvas.line(a.0, a.1, b.0, b.1, w, c);
    }
    let (tx, ty) = p(9.0, 4.5);
    canvas.arc(tx, ty, 2.5 * s, w, 0.0, PI, c);
    let (bx, by) = p(9.0, 8.5);
    canvas.arc(bx, by, 2.5 * s, w, -PI, 0.0, c);
    // the stand: half a circle of 5.5 under it, and the stem
    canvas.arc(bx, by, 5.5 * s, w, -PI, 0.0, c);
    for x in [3.5, 14.5] {
        let (a, _) = p(x, 8.5);
        canvas.circle(a, by, w / 2.0, c);
    }
    let (a, b) = (p(9.0, 14.0), p(9.0, 16.5));
    canvas.line(a.0, a.1, b.0, b.1, w, c);
}

/// Held this long (s) the key talks at once.
pub const HOLD: f32 = MV::HOLD;

/// The key's box on the glass as it stands at `now` (its width and its pulse): what the agent's
/// app grows out of when the key is tapped.
pub fn grown(l: &Layout, m: &Motion, now: Instant) -> Rect {
    let (x, y, w, h) = l.key;
    let ours = m.form == Some(l.form);
    let k = m.pulse.filter(|p| ours && p.part == Press::Key).map_or(1.0, |p| p.scale(now));
    let width = if ours && l.form == Form::Capsule { Motion::val(m.width, now, w) } else { w };
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    fp::bounds(cx - width * k / 2.0, cy - h * k / 2.0, width * k, h * k)
}

/// What is pressed of the key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Key,
    Mic,
}

/// Text at a size the glyph cache keeps (by the quarter point: parts.rs does the same for a key
/// going down).
fn quarter(size: f32) -> f32 {
    (size * 4.0).round() / 4.0
}

/// One layer of words: what `doing` says (and its "2 of 3") from `left`, its line's middle at
/// `mid`, cut to `room`, at `alpha` of its light over `ground` and squished toward its left as it
/// fades (os/agentkey.js `fade`); `k` the key's own pulse; `of_at` where its "2 of 3" stands when
/// not right after the words (the bar's, before the microphone).
#[allow(clippy::too_many_arguments)]
fn words_layer(canvas: &mut Canvas, f: &Typography, doing: &Doing, size: f32, gap: f32, (left, mid, room): (f32, f32, f32), alpha: f32, k: f32, (ink, soft, ground): (Color, Color, Color), of_at: Option<f32>) {
    if alpha <= 0.004 {
        return;
    }
    let squish = MV::words::SQUISH + (1.0 - MV::words::SQUISH) * alpha.clamp(0.0, 1.0);
    let base = words_style(size);
    let of = doing.of();
    let of_w = of.as_ref().map_or(0.0, |o| gap + f.width(base, o));
    // (half a pixel to spare: the room was measured from these very words, and a rounding must
    // not cut them)
    let says = f.fit(base, &doing.says(), (room - if of_at.is_some() { 0.0 } else { of_w }).max(0.0) + 0.5);
    let z = quarter(size * squish * k);
    let style = fp::Style { line: 20.0 * z / size, ..words_style(z) };
    let a = alpha.clamp(0.0, 1.0);
    f.label(canvas, style, &says, left, mid - style.line / 2.0, mix(ground, ink, a));
    if let Some(o) = of {
        let x = of_at.unwrap_or(left + f.width(style, &says) + gap * squish * k);
        f.label(canvas, style, &o, x, mid - style.line / 2.0, mix(ground, soft, a));
    }
}

/// The key over what Home drew, within the canvas's clip: the fade, then the form as it stands
/// at `now` (`m`: its width, its words, its pulse); `t` the ring's time (s). `l` is where the
/// key comes to rest for what the agent does now.
pub fn draw(canvas: &mut Canvas, f: &Typography, l: &Layout, doing: &Doing, m: &Motion, now: Instant, t: f64) {
    let ground = fp::g().chassis;
    fade(canvas, ground);
    let clip = canvas.clip();
    let (x, y, w, h) = l.key;
    if l.key_rect().inset(-fp::px(12.0)).intersect(clip).is_empty() && l.label.is_none_or(|(lx, ly, lw, lh)| fp::bounds(lx, ly, lw, lh).intersect(clip).is_empty()) && l.arc.is_none() && m.form != Some(Form::Thumb) {
        return;
    }
    let ours = m.form == Some(l.form);
    let pulse = m.pulse.filter(|_| ours && !fp::look().settings.is("reduce", "on"));
    let k_of = |part: Press| pulse.filter(|p| p.part == part).map_or(1.0, |p| p.scale(now));
    let (kk, km) = (k_of(Press::Key), k_of(Press::Mic));
    let words = if ours { Motion::val(m.words, now, 1.0) } else { 1.0 };
    let old = m.old.as_ref().filter(|_| ours).map(|(d, s)| (d, s.x(now)));
    let share = if ours { Motion::val(m.share, now, l.line.map_or(0.0, |v| v.3)) } else { doing.filled().unwrap_or(0.0) };
    let track = if ours { Motion::val(m.track, now, 0.0) } else if doing.filled().is_some() { 1.0 } else { 0.0 };
    let line = |canvas: &mut Canvas, lx: f32, ly: f32, lw: f32| {
        if track <= 0.004 && share <= 0.001 {
            return;
        }
        let r = fp::bounds(lx, ly, lw.max(0.0), 2.0);
        canvas.round_rect(r, fp::SCALE, mix(BLACK, TRACK, track.clamp(0.0, 1.0)));
        let filled = Rect::new(r.x0, r.y0, r.x0 + (r.width() as f32 * share.clamp(0.0, 1.0)).round() as i32, r.y1);
        canvas.round_rect(filled, fp::SCALE, mix(BLACK, WHITE, track.clamp(0.0, 1.0)));
    };
    match l.form {
        Form::Capsule => {
            // its width on the island's spring, round its middle; pressed, all of it grows
            let width = if ours { Motion::val(m.width, now, w) } else { w };
            let (cx, cy) = (SCREEN.0 / 2.0, y + h / 2.0);
            let (kw, kh) = (width * kk, h * kk);
            let (kx, ky) = (cx - kw / 2.0, cy - kh / 2.0);
            canvas.round_rect(fp::bounds(kx, ky, kw, kh), kh / 2.0 * fp::SCALE, BLACK);
            let ring = K::capsule::RING;
            let wx = kx + (12.0 + ring + 10.0) * kk;
            // the words are laid out at the size they rest at, and the moving shape cuts them
            let previous = canvas.clip();
            canvas.set_clip(previous.intersect(fp::bounds(kx + 12.0 * kk, ky, (kw - 22.0 * kk).max(0.0), kh)));
            if let Some((d, a)) = old {
                let room = shape_width(Form::Capsule, d, f) - (12.0 + ring + 10.0 + 22.0);
                words_layer(canvas, f, d, 15.0, 10.0, (wx, cy, room), a, kk, (WHITE, SOFT, BLACK), None);
            }
            let room = shape_width(Form::Capsule, doing, f) - (12.0 + ring + 10.0 + 22.0);
            words_layer(canvas, f, doing, 15.0, 10.0, (wx, cy, room), words, kk, (WHITE, SOFT, BLACK), None);
            canvas.set_clip(previous);
            line(canvas, kx + 20.0 * kk, ky + kh - 9.0 * kk, kw - 40.0 * kk);
            if !l.ring_rect().inset(-fp::px(width.max(w))).intersect(clip).is_empty() {
                draw_ring(canvas, (kx + (12.0 + ring / 2.0) * kk, cy, ring), doing.ring(), t);
            }
        }
        Form::Thumb => {
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            canvas.circle(cx * fp::SCALE, cy * fp::SCALE, w / 2.0 * kk * fp::SCALE, BLACK);
            if share > 0.001 || track > 0.004 {
                // a circle of 35 on a 76 box laid 7 outside the key (78 across), a line of 3
                let k = (w + 2.0 * (K::thumb::ARC_GAP + 3.0)) / 76.0;
                let (r, width) = (35.0 * k * fp::SCALE, 3.0 * k * fp::SCALE);
                let ground_line = mix(ground, ARC_TRACK, track.clamp(0.0, 1.0));
                canvas.ring(cx * fp::SCALE, cy * fp::SCALE, r, width, ground_line);
                if share > 0.002 {
                    arc_from_top(canvas, cx * fp::SCALE, cy * fp::SCALE, r, width, share, BLACK);
                }
            }
            // the label grows out of the key to the left, its light with it
            let shown = if ours { Motion::val(m.shown, now, if l.label.is_some() { 1.0 } else { 0.0 }) } else if l.label.is_some() { 1.0 } else { 0.0 };
            let full = if ours { Motion::val(m.width, now, thumb_label(doing, f).0) } else { thumb_label(doing, f).0 };
            let lw = (full * shown.max(0.0)).max(0.0);
            let light = (shown * 1.6).clamp(0.0, 1.0);
            if lw > 0.5 && light > 0.004 {
                let right = x - 10.0;
                let label = fp::bounds(right - lw, cy - 20.0, lw, 40.0);
                let fill = mix(ground, LABEL, light);
                canvas.round_rect(label, 20.0 * fp::SCALE, fill);
                let previous = canvas.clip();
                canvas.set_clip(previous.intersect(label));
                let wx = right - lw + 16.0;
                // (the words of rest are never in the label: it is out only while the agent does something)
                if let Some((d, a)) = old.filter(|(d, _)| **d != Doing::Rest) {
                    words_layer(canvas, f, d, 14.0, 8.0, (wx, cy, thumb_label(d, f).0 - 32.0), a * light, 1.0, (BLACK, LABEL_SOFT, fill), None);
                }
                words_layer(canvas, f, doing, 14.0, 8.0, (wx, cy, thumb_label(doing, f).0 - 32.0), words * light, 1.0, (BLACK, LABEL_SOFT, fill), None);
                canvas.set_clip(previous);
            }
            if !l.ring_rect().intersect(clip).is_empty() {
                // (inside the round key, its box is all black)
                let (rx, ry, size) = l.ring;
                canvas.fill(fp::bounds(rx - size / 2.0, ry - size / 2.0, size, size).intersect(clip).intersect(fp::bounds(cx - w / 2.0, cy - h / 2.0, w, h)), BLACK);
                draw_ring(canvas, l.ring, doing.ring(), t);
            }
        }
        Form::Bar => {
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            let (kw, kh) = (w * kk, h * kk);
            let (kx, ky) = (cx - kw / 2.0, cy - kh / 2.0);
            canvas.round_rect(fp::bounds(kx, ky, kw, kh), kh / 2.0 * fp::SCALE, BLACK);
            let at = |px: f32| cx + (px - cx) * kk;
            let (mx, my, ms) = l.mic.unwrap_or((x + w - 28.0, cy, 40.0));
            let wx = at(x + 14.0 + K::bar::RING + 12.0);
            let previous = canvas.clip();
            let style = words_style(15.0);
            let of_x = |d: &Doing| d.of().map(|o| at(mx - ms / 2.0 - 12.0 - 4.0 - f.width(style, &o)));
            let room = |d: &Doing| (mx - ms / 2.0 - 12.0 - d.of().map_or(0.0, |o| 4.0 + f.width(style, &o) + 12.0)) - (x + 14.0 + K::bar::RING + 12.0);
            let ink = |d: &Doing| if *d == Doing::Rest { SOFT } else { WHITE };
            canvas.set_clip(previous.intersect(fp::bounds(kx, ky, kw, kh)));
            if let Some((d, a)) = old {
                words_layer(canvas, f, d, 15.0, 4.0, (wx, cy, room(d)), a, kk, (ink(d), SOFT, BLACK), of_x(d));
            }
            words_layer(canvas, f, doing, 15.0, 4.0, (wx, cy, room(doing)), words, kk, (ink(doing), SOFT, BLACK), of_x(doing));
            canvas.set_clip(previous);
            line(canvas, kx + 26.0 * kk, ky + kh - 7.0 * kk, kw - 52.0 * kk);
            // the microphone: its own pulse when it is what was pressed
            let (mcx, mcy) = (at(mx), my);
            canvas.circle(mcx * fp::SCALE, mcy * fp::SCALE, ms / 2.0 * kk * km * fp::SCALE, WHITE);
            mic_mark(canvas, mcx, mcy, BLACK);
            if !l.ring_rect().intersect(clip).is_empty() {
                draw_ring(canvas, (at(l.ring.0), l.ring.1, l.ring.2), doing.ring(), t);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::building::Stage;

    fn fonts() -> Typography {
        Typography::load()
    }

    #[test]
    fn it_says_what_the_agent_does() {
        let build = Doing::Build { title: "Rounds".into(), step: 1 };
        assert_eq!((Doing::Rest.says(), Doing::Rest.ring()), ("Ask Violet".into(), ring::Mode::Idle));
        assert_eq!((Doing::Listen.says(), Doing::Listen.ring()), ("Listening".into(), ring::Mode::Listen));
        assert_eq!((Doing::Think.says(), Doing::Think.ring()), ("Thinking".into(), ring::Mode::Think));
        assert_eq!((build.says(), build.of(), build.ring()), ("Building Rounds".into(), Some("2 of 3".into()), ring::Mode::Build));
        assert_eq!(build.filled(), Some(0.5));
        let done = Doing::Done { title: "Rounds".into() };
        assert_eq!((done.says(), done.of(), done.filled()), ("Rounds is on Home".into(), None, None));
    }

    #[test]
    fn what_it_does_comes_from_what_the_agent_tells_home() {
        let now = Instant::now();
        let mut s = crate::preview::state(0);
        assert_eq!(doing(&s, now), Doing::Rest);
        s.build = Some(Build { title: "Rounds".into(), stage: Stage::Building });
        assert_eq!(doing(&s, now), Doing::Build { title: "Rounds".into(), step: 1 });
        s.build = Some(Build { title: "Rounds".into(), stage: Stage::Installing });
        assert_eq!(doing(&s, now), Doing::Build { title: "Rounds".into(), step: 2 });
        s.agent.phase = AgentPhase::Listening;
        assert_eq!(doing(&s, now), Doing::Listen, "a voice comes before the build");
        s.agent.thinking = true;
        assert_eq!(doing(&s, now), Doing::Think);
        s.agent = Default::default();
        // a failed build is the tile's to say
        s.build = Some(Build { title: "Rounds".into(), stage: Stage::Failed });
        assert_eq!(doing(&s, now), Doing::Rest);
        // installed: the agent says "-"; for a moment the key says it is on Home
        let was = Build { title: "Rounds".into(), stage: Stage::Installing };
        assert_eq!(installed(Some(&was), None), Some("Rounds".into()));
        assert_eq!(installed(Some(&Build { title: "Rounds".into(), stage: Stage::Failed }), None), None);
        assert_eq!(installed(None, None), None);
        assert_eq!(installed(Some(&was), Some(&was)), None);
        s.build = None;
        s.built = Some(("Rounds".into(), now));
        assert_eq!(doing(&s, now), Doing::Done { title: "Rounds".into() });
        assert_eq!(doing(&s, now + DONE_FOR), Doing::Rest);
    }

    /// owner-akey-capsule-rest.json / -build.json: the capsule 109.23, 720, 141.55 × 52 with
    /// "Ask Violet" at 159.23; building, 62.66, 234.67 wide, "2 of 3" at 234.8 and the line
    /// 82.66, 763, 194.67 wide. The ring 28 at 121.23, 732.
    #[test]
    fn the_capsule_is_as_wide_as_its_words() {
        let _look = fp::look::hold_worn();
        let f = fonts();
        let near = |a: f32, b: f32| (a - b).abs() < 1.5;
        let l = layout(Form::Capsule, &Doing::Rest, &f);
        let (x, y, w, h) = l.key;
        assert!(near(x, 109.23) && y == 720.0 && near(w, 141.55) && h == 52.0, "{:?}", l.key);
        assert_eq!((l.ring.0 - 14.0, l.ring.1 - 14.0, l.ring.2), (x + 12.0, 732.0, 28.0));
        assert!(near(l.words.as_ref().unwrap().0, 159.23) && l.line.is_none() && l.of.is_none());
        let l = layout(Form::Capsule, &Doing::Build { title: "Rounds".into(), step: 1 }, &f);
        let (x, _, w, _) = l.key;
        assert!(near(x, 62.66) && near(w, 234.67), "{:?}", l.key);
        assert!(near(l.of.as_ref().unwrap().0, 234.8));
        let (lx, ly, lw, share) = l.line.unwrap();
        assert!(near(lx, 82.66) && ly == 763.0 && near(lw, 194.67) && share == 0.5);
        // a long name is cut, never wider than the screen less 48
        let l = layout(Form::Capsule, &Doing::Build { title: "A very long name for an app somebody asked for".into(), step: 0 }, &f);
        assert!(l.key.2 <= 312.0 + 0.01 && l.words.unwrap().2.ends_with('…'));
    }

    /// owner-akey-thumb-*.json: the key 272, 708, 64 round, the ring 40 at 284, 720; building, the
    /// label 79.02, 720, 182.98 × 40, its words at 95.02 and "2 of 3" at 208.03; at rest no label.
    #[test]
    fn the_thumb_stands_under_the_right_thumb() {
        let _look = fp::look::hold_worn();
        let f = fonts();
        let near = |a: f32, b: f32| (a - b).abs() < 1.5;
        let l = layout(Form::Thumb, &Doing::Rest, &f);
        assert_eq!(l.key, (272.0, 708.0, 64.0, 64.0));
        assert_eq!(l.ring, (304.0, 740.0, 40.0));
        assert!(l.label.is_none() && l.words.is_none() && l.arc.is_none());
        let l = layout(Form::Thumb, &Doing::Build { title: "Rounds".into(), step: 1 }, &f);
        let (lx, ly, lw, lh) = l.label.unwrap();
        assert!(near(lx, 79.02) && ly == 720.0 && near(lw, 182.98) && lh == 40.0, "{:?}", l.label);
        assert!(near(l.words.as_ref().unwrap().0, 95.02) && near(l.of.as_ref().unwrap().0, 208.03));
        assert_eq!(l.arc, Some(0.5));
        assert!(layout(Form::Thumb, &Doing::Listen, &f).label.is_some());
    }

    /// owner-akey-bar-*.json: the bar 12, 716, 336 × 56, the ring 30 at 26, 729, the words at 68,
    /// the microphone 300, 724, 40; building, "2 of 3" at 243.47 and the line 38, 765, 284 wide.
    #[test]
    fn the_bar_is_the_width_of_home() {
        let _look = fp::look::hold_worn();
        let f = fonts();
        let near = |a: f32, b: f32| (a - b).abs() < 1.5;
        let l = layout(Form::Bar, &Doing::Rest, &f);
        assert_eq!(l.key, (12.0, 716.0, 336.0, 56.0));
        assert_eq!(l.ring, (41.0, 744.0, 30.0));
        assert_eq!(l.words.as_ref().unwrap().0, 68.0);
        assert_eq!(l.mic, Some((320.0, 744.0, 40.0)));
        let l = layout(Form::Bar, &Doing::Build { title: "Rounds".into(), step: 1 }, &f);
        assert!(near(l.of.as_ref().unwrap().0, 243.47), "{:?}", l.of);
        assert_eq!(l.line, Some((38.0, 765.0, 284.0, 0.5)));
    }

    #[test]
    fn home_keeps_room_only_while_the_look_has_a_key() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::Settings::default());
        assert_eq!((form(), room()), (None, 0.0));
        for (v, f) in [("capsule", Form::Capsule), ("thumb", Form::Thumb), ("bar", Form::Bar)] {
            fp::look::wear(fp::look::settings_from(&[("agentKey", v)]));
            assert_eq!((form(), room()), (Some(f), ROOM));
        }
        fp::look::wear(fp::look::Settings::default());
        assert_eq!(area(), fp::bounds(0.0, AREA_TOP, 360.0, FADE_H));
    }

    // ---------- the motion (os/agentkey.js; interactions.agentKey.motion; tools/akey-rig.mjs in
    // Faceplate measures the browser's key the same way)

    fn at(t0: Instant, s: f32) -> Instant {
        t0 + Duration::from_secs_f32(s)
    }

    /// The island's spring (0.512 / 0.816): it passes its place by e^(−πζ/√(1−ζ²)) = 1.2 % of
    /// the way, once, and rests within a pixel of a capsule's change by 0.6 s; critically damped,
    /// it never passes.
    #[test]
    fn the_springs_are_the_islands() {
        let [r, z] = MV::MORPH;
        let peak = (0..2000).map(|i| spring_at(r, z, 0.0, 1.0, 0.0, i as f32 / 1000.0).0).fold(0.0f32, f32::max);
        assert!((peak - 1.012).abs() < 0.001, "{peak}");
        assert!((spring_at(r, z, 132.0, 235.0, 0.0, 0.6).0 - 235.0).abs() < 1.0);
        let [r, z] = MV::LINE;
        assert!((0..2000).all(|i| spring_at(r, z, 0.0, 1.0, 0.0, i as f32 / 1000.0).0 <= 1.0));
        // a speed it already has is kept: the first instant it moves the way it was going
        let (x, v) = spring_at(r, z, 0.0, 1.0, -3.0, 0.001);
        assert!(x < 0.0 && v < 0.0);
    }

    /// The pulse as measured on the island (iPhone 17 simulator, 9 Dec): held, ×1.122 wide at
    /// 222 ms; a tap of 100 ms, ×1.069 at 142 ms. Here for the island's own width (toward 1.157),
    /// within the fit's 0.7 pt on 125.3.
    #[test]
    fn a_press_grows_as_the_island_does() {
        let peak = |up: f32| (0..1500).map(|i| (i as f32 / 1000.0, pulse_at(i as f32 / 1000.0, up, press_toward(125.3)))).fold((0.0, 0.0f32), |a, b| if b.1 > a.1 { b } else { a });
        let (t, k) = peak(f32::INFINITY);
        assert!((k - 1.122).abs() < 0.008 && (0.19..0.26).contains(&t), "held: {k} at {t}");
        let (t, k) = peak(0.1);
        assert!((k - 1.069).abs() < 0.012 && (0.1..0.2).contains(&t), "tap: {k} at {t}");
        // and it settles back to the key's own size
        assert!((pulse_at(1.2, 0.1, press_toward(125.3)) - 1.0).abs() < 0.001);
        assert!((pulse_at(0.0, f32::INFINITY, 1.157) - 1.0).abs() < 1e-6);
        // a wider part grows by the island's pixels, not its share; a smaller one as the island
        assert!((press_toward(125.3) - 1.157).abs() < 1e-5 && press_toward(64.0) == press_toward(125.3));
        assert!((press_toward(336.0) - (1.0 + 0.157 * 125.3 / 336.0)).abs() < 1e-5);
    }

    /// Time-based, not frame-based: what is drawn is a function of the clock alone, however many
    /// frames were drawn on the way (a slow frame, or none at all, changes nothing).
    #[test]
    fn the_key_moves_by_the_clock_not_the_frames() {
        let _look = fp::look::hold_worn();
        let f = fonts();
        let t0 = Instant::now();
        let build = Doing::Build { title: "Rounds".into(), step: 1 };
        let mut a = Motion::default();
        a.set(Form::Capsule, &Doing::Rest, &f);
        let mut b = a.clone();
        a.go(Form::Capsule, &build, &f, t0);
        b.go(Form::Capsule, &build, &f, t0);
        // `a` is looked at every frame, `b` once
        let mut seen = 0.0;
        for i in 0..20 {
            seen = Motion::val(a.width, at(t0, i as f32 / 60.0), 0.0);
        }
        let _ = seen;
        let t = at(t0, 19.0 / 60.0);
        assert_eq!(Motion::val(a.width, t, 0.0), Motion::val(b.width, t, 0.0));
        assert_eq!(a.words.unwrap().x(t), b.words.unwrap().x(t));
    }

    /// Rest → build on the capsule: from 141.55 to 234.67 on the island's spring, never a jump
    /// (no frame of 60 moves it more than the spring's fastest), past its place by about 1.2 %
    /// once, at rest by 0.7 s; the words cross: the old gone quickly, the new after 0.1 s.
    #[test]
    fn the_capsule_widens_on_one_spring_and_its_words_cross() {
        let _look = fp::look::hold_worn();
        let f = fonts();
        let t0 = Instant::now();
        let build = Doing::Build { title: "Rounds".into(), step: 1 };
        let mut m = Motion::default();
        m.set(Form::Capsule, &Doing::Rest, &f);
        let (from, to) = (layout(Form::Capsule, &Doing::Rest, &f).key.2, layout(Form::Capsule, &build, &f).key.2);
        m.go(Form::Capsule, &build, &f, t0);
        let w = |s: f32| Motion::val(m.width, at(t0, s), 0.0);
        assert!((w(0.0) - from).abs() < 1e-3);
        let frames: Vec<f32> = (0..60).map(|i| w(i as f32 / 60.0)).collect();
        let most = frames.windows(2).map(|p| (p[1] - p[0]).abs()).fold(0.0f32, f32::max);
        assert!(most < 0.2 * (to - from), "a frame moved {most}");
        let over = frames.iter().fold(0.0f32, |a, &x| a.max(x - to));
        assert!((over / (to - from) - 0.012).abs() < 0.003, "past its place {over}");
        assert!((w(0.7) - to).abs() < 0.5);
        assert!(m.moving(at(t0, 0.3)) && !m.moving(at(t0, 2.0)));
        // the words: the old at full light, all but gone (5 %) by 0.15 s; the new dark until 0.1 s
        let old = m.old.as_ref().unwrap().1;
        assert!((old.x(t0) - 1.0).abs() < 1e-4 && old.x(at(t0, 0.15)) < 0.06 && old.x(at(t0, 0.3)) < 0.002);
        let new = m.words.unwrap();
        assert!(new.x(at(t0, 0.099)) == 0.0 && new.x(at(t0, 0.3)) > 0.5 && new.x(at(t0, 0.9)) > 0.97);
        // the build's line comes with it, on its own spring, never past its share
        assert!((0..120).all(|i| Motion::val(m.share, at(t0, i as f32 / 60.0), 0.0) <= 0.5 + 1e-4));
    }

    /// Sent elsewhere mid-way, it goes on from where it is with the speed it has: no jump in
    /// where it is, none in how fast it goes.
    #[test]
    fn caught_mid_way_it_turns_without_a_jump() {
        let _look = fp::look::hold_worn();
        let f = fonts();
        let t0 = Instant::now();
        let mut m = Motion::default();
        m.set(Form::Capsule, &Doing::Rest, &f);
        m.go(Form::Capsule, &Doing::Build { title: "Rounds".into(), step: 1 }, &f, t0);
        let mid = at(t0, 0.12);
        let before = m.width.unwrap().value(mid);
        m.go(Form::Capsule, &Doing::Listen, &f, mid);
        let after = m.width.unwrap().value(mid);
        assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-2, "{before:?} {after:?}");
        // the words that were coming leave from the light they had
        let (_, old) = m.old.as_ref().unwrap();
        assert!((old.x(mid) - before_words(t0, mid)).abs() < 1e-4);
    }

    fn before_words(t0: Instant, t: Instant) -> f32 {
        let mut s = Seg::still(0.0);
        s.go_after(1.0, MV::words::IN, MV::words::DELAY, t0);
        s.x(t)
    }

    /// The thumb's label grows out of the key and goes back into it at rest; a build that lands
    /// on Home gets the island's pulse once, a tap's.
    #[test]
    fn the_thumbs_label_grows_out_of_the_key_and_a_landed_build_pulses() {
        let _look = fp::look::hold_worn();
        let f = fonts();
        let t0 = Instant::now();
        let mut m = Motion::default();
        m.set(Form::Thumb, &Doing::Rest, &f);
        assert_eq!(m.shown.unwrap().x(t0), 0.0);
        m.go(Form::Thumb, &Doing::Listen, &f, t0);
        let shown = |s: f32| m.shown.unwrap().x(at(t0, s));
        assert!(shown(0.0) == 0.0 && shown(0.1) > 0.2 && (shown(0.8) - 1.0).abs() < 0.01);
        let t1 = at(t0, 1.0);
        let build = Doing::Build { title: "Rounds".into(), step: 2 };
        m.go(Form::Thumb, &build, &f, t1);
        let t2 = at(t1, 1.0);
        m.go(Form::Thumb, &Doing::Done { title: "Rounds".into() }, &f, t2);
        let p = m.pulse.expect("a landed build pulses");
        let most = (0..60).map(|i| p.scale(at(t2, i as f32 / 60.0))).fold(0.0f32, f32::max);
        assert!(most > 1.05 && most < 1.09, "{most}");
        assert!(!m.moving(at(t2, 2.0)));
        m.go(Form::Thumb, &Doing::Rest, &f, at(t2, 2.0));
        assert!(m.shown.unwrap().x(at(t2, 3.0)) < 0.01);
    }

    /// Held, the key says how long; let go, its pulse settles; the box the agent's app grows out
    /// of is the key as it stands, pulse and all.
    #[test]
    fn a_hold_is_timed_and_a_tap_opens_out_of_the_key() {
        let _look = fp::look::hold_worn();
        let f = fonts();
        let t0 = Instant::now();
        let mut m = Motion::default();
        m.set(Form::Capsule, &Doing::Rest, &f);
        let l = layout(Form::Capsule, &Doing::Rest, &f);
        m.press(Press::Key, l.key.2, t0);
        assert!((m.held(at(t0, 0.5)).unwrap() - 0.5).abs() < 1e-4);
        assert!(HOLD > 0.3 && HOLD < 0.6);
        let r = grown(&l, &m, at(t0, 0.2));
        assert!(r.width() > fp::px(l.key.2) && r.height() > fp::px(l.key.3));
        m.lift(at(t0, 0.07));
        assert!(m.held(at(t0, 0.5)).is_none());
        assert!(m.moving(at(t0, 0.5)) && !m.moving(at(t0, 2.0)));
        assert_eq!(grown(&l, &m, at(t0, 3.0)), l.key_rect());
    }

    /// Stills of the key moving, for the eye (PPM, the foot of the screen only):
    /// `FILM_DIR=/abs/path cargo test -p home --release -- --ignored --nocapture key_film`.
    /// capsule rest → build, build → done (its pulse), and a press held 0.3 s; thumb rest → build.
    #[test]
    #[ignore]
    fn key_film() {
        let Ok(dir) = std::env::var("FILM_DIR") else { return };
        let _look = fp::look::hold_worn();
        let f = fonts();
        let build = Doing::Build { title: "Rounds".into(), step: 1 };
        let done = Doing::Done { title: "Rounds".into() };
        let save = |name: &str, i: usize, c: &Canvas| {
            let top = fp::px(SCREEN.1 - 140.0);
            let mut out = format!("P6\n{} {}\n255\n", violet::W, violet::H as i32 - top).into_bytes();
            for y in top..violet::H as i32 {
                for x in 0..violet::W as i32 {
                    let p = c.get(x, y);
                    out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
                }
            }
            std::fs::write(format!("{dir}/{name}-{i:02}.ppm"), out).unwrap();
        };
        for (form, name) in [(Form::Capsule, "capsule"), (Form::Thumb, "thumb")] {
            fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("agentKey", if form == Form::Thumb { "thumb" } else { "capsule" })]));
            let t0 = Instant::now();
            for (scene, from, to, press) in [("build", Doing::Rest, build.clone(), false), ("done", build.clone(), done.clone(), false), ("press", Doing::Rest, Doing::Rest, true)] {
                if form == Form::Thumb && scene != "build" {
                    continue;
                }
                let mut m = Motion::default();
                m.set(form, &from, &f);
                if press {
                    m.press(Press::Key, layout(form, &from, &f).key.2, t0);
                    m.lift(at(t0, 0.3));
                } else {
                    m.go(form, &to, &f, t0);
                }
                let l = layout(form, &to, &f);
                for i in 0..14 {
                    let now = at(t0, i as f32 * 0.04);
                    let mut c = Canvas::new(violet::W, violet::H);
                    c.fill(c.bounds(), fp::g().chassis);
                    draw(&mut c, &f, &l, &to, &m, now, 10.0 + i as f64 * 0.04);
                    save(&format!("{name}-{scene}"), i, &c);
                }
            }
        }
    }

    /// Smoothstep fade clears tiles strictly above every `Ask Violet` pill top and respects theme ground.
    #[test]
    fn the_fade_goes_to_the_ground() {
        let _look = fp::look::hold_worn();
        for settings in [
            fp::look::Settings::default(),
            fp::look::settings_from(fp::look::PHONE_BASE),
            fp::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("appearance", "dark")]),
        ] {
            fp::look::wear(settings);
            let ground = fp::g().chassis;
            let fill_other = if ground == 0xFF00_0000 { 0xFFFF_FFFF } else { 0xFF00_0000 };
            let mut c = Canvas::new(violet::W, violet::H);
            c.fill(c.bounds(), fill_other);
            fade(&mut c, ground);
            // Strictly untouched above AREA_TOP (660 pt)
            assert_eq!(c.get(10, fp::px(AREA_TOP) - 1), fill_other);
            // Transitioning around midpoint (680 pt) on smoothstep curve
            let mid = c.get(10, fp::px(680.0));
            assert_ne!(mid, fill_other);
            assert_ne!(mid, ground);
            // 100% solid ground from SOLID_Y (700 pt) down through Thumb (708), Bar (716), Capsule (720), and bottom (800)
            for y in [SOLID_Y, 708.0, 716.0, 720.0, 772.0] {
                assert_eq!(c.get(10, fp::px(y)), ground, "expected solid ground at {y} pt");
            }
            assert_eq!(c.get(10, violet::H as i32 - 1), ground);
        }
    }

    #[test]
    fn agent_key_room_clears_fade_top() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(&[("agentKey", "bar")]));
        assert_eq!(room(), 124.0);
        assert_eq!(area(), fp::bounds(0.0, 660.0, 360.0, 140.0));
        fp::look::wear(fp::look::settings_from(&[("agentKey", "off")]));
        assert_eq!(room(), 0.0);
    }
}
