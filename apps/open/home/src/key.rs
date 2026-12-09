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
//! more free under its last tile while the look has a key. A tap opens the agent; the bar's
//! microphone talks at once. What the agent does comes from the runtime's shared settings the
//! agent writes (agent.ui: its voice; agent.isle: thinking; agent.build: the Mac's build, which
//! Home also shows as the tile first on Home, build.rs), see `doing`.
use std::time::{Duration, Instant};

use violet::faceplate::{self as fp, building::Build, interactions::{agent_key as K, building}, ring, Typography};
use violet::{Canvas, Color, Rect};

use crate::ui::{AgentPhase, State};

/// The key at rest and pressed (os/agentkey.js `:active`), and what is printed on it.
const BLACK: Color = 0xFF00_0000;
const PRESSED: Color = 0xFF26_2626;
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

const SCREEN: (f32, f32) = (fp::tokens::device::HANDSET.width, fp::tokens::device::HANDSET.height);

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
    if form().is_some() { K::ROOM } else { 0.0 }
}

/// The fade the key stands over: the screen's last 120.
pub fn area() -> Rect {
    fp::bounds(0.0, SCREEN.1 - K::FADE, SCREEN.0, K::FADE)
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
                let style = words_style(14.0);
                let of_w = of.as_ref().map_or(0.0, |o| 8.0 + f.width(style, o));
                let most = w - (K::thumb::SIDE + size + 34.0);
                let words = f.fit(style, &says, (most - 32.0 - of_w).max(0.0));
                let width = 16.0 + f.width(style, &words) + of_w + 16.0;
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

/// The ring at `t` seconds; with reduced motion it stands, settled in its mode.
fn draw_ring(canvas: &mut Canvas, l: &Layout, mode: ring::Mode, t: f64) {
    let (cx, cy, size) = l.ring;
    let previous = canvas.clip();
    canvas.set_clip(previous.intersect(fp::bounds(cx - size / 2.0, cy - size / 2.0, size, size)));
    if fp::look().settings.is("reduce", "on") {
        ring::Ring::settled(ring::POINTS, mode, 0.0).draw(canvas, cx, cy, size, WHITE);
    } else {
        ring::draw(canvas, cx, cy, size, mode, t, WHITE);
    }
    canvas.set_clip(previous);
}

/// The fade over what Home drew under it: from nothing to the ground over its first 62 %, the
/// ground under that (`.os-akey::before`), within the canvas's clip.
fn fade(canvas: &mut Canvas, ground: Color) {
    let r = area().intersect(canvas.clip());
    if r.is_empty() {
        return;
    }
    let top = area().y0 as f32;
    let span = K::FADE * fp::SCALE * 0.62;
    for y in r.y0..r.y1 {
        let a = ((y as f32 + 0.5 - top) / span).clamp(0.0, 1.0);
        if a >= 1.0 {
            canvas.fill(Rect::new(r.x0, y, r.x1, y + 1), ground);
        } else if a > 0.0 {
            for x in r.x0..r.x1 {
                canvas.blend(x, y, ground, a);
            }
        }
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

/// What is pressed of the key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    None,
    Key,
    Mic,
}

/// The key over what Home drew, within the canvas's clip: the fade, then the form; `t` the
/// ring's time (s).
pub fn draw(canvas: &mut Canvas, f: &Typography, l: &Layout, doing: &Doing, pressed: Press, t: f64) {
    let ground = fp::g().chassis;
    fade(canvas, ground);
    let clip = canvas.clip();
    let (x, y, w, h) = l.key;
    if l.key_rect().intersect(clip).is_empty() && l.label.is_none_or(|(lx, ly, lw, lh)| fp::bounds(lx, ly, lw, lh).intersect(clip).is_empty()) && l.arc.is_none() {
        return;
    }
    let fill = if pressed == Press::Key { PRESSED } else { BLACK };
    match l.form {
        Form::Thumb => {
            canvas.circle((x + w / 2.0) * fp::SCALE, (y + h / 2.0) * fp::SCALE, w / 2.0 * fp::SCALE, fill);
            if let Some(share) = l.arc {
                // a circle of 35 on a 76 box laid 7 outside the key (78 across), a line of 3
                let k = (w + 2.0 * (K::thumb::ARC_GAP + 3.0)) / 76.0;
                let (cx, cy) = ((x + w / 2.0) * fp::SCALE, (y + h / 2.0) * fp::SCALE);
                let (r, width) = (35.0 * k * fp::SCALE, 3.0 * k * fp::SCALE);
                canvas.ring(cx, cy, r, width, ARC_TRACK);
                arc_from_top(canvas, cx, cy, r, width, share, BLACK);
            }
            if let Some((lx, ly, lw, lh)) = l.label {
                canvas.round_rect(fp::bounds(lx, ly, lw, lh), lh / 2.0 * fp::SCALE, LABEL);
            }
        }
        _ => canvas.round_rect(l.key_rect(), h / 2.0 * fp::SCALE, fill),
    }
    let on_label = l.form == Form::Thumb;
    if let Some((wx, top, words, size)) = &l.words {
        let soft = l.form == Form::Bar && *doing == Doing::Rest;
        let ink = if on_label { BLACK } else if soft { SOFT } else { WHITE };
        f.label(canvas, words_style(*size), words, *wx, *top, ink);
    }
    if let Some((ox, top, of)) = &l.of {
        let size = if on_label { 14.0 } else { 15.0 };
        f.label(canvas, words_style(size), of, *ox, *top, if on_label { LABEL_SOFT } else { SOFT });
    }
    if let Some((lx, ly, lw, share)) = l.line {
        let line = fp::bounds(lx, ly, lw, 2.0);
        canvas.round_rect(line, fp::SCALE, TRACK);
        let filled = Rect::new(line.x0, line.y0, line.x0 + (line.width() as f32 * share).round() as i32, line.y1);
        canvas.round_rect(filled, fp::SCALE, WHITE);
    }
    if let Some((cx, cy, size)) = l.mic {
        // pressed, it is smaller (`.ak-mic:active { scale: .92 }`)
        let r = size / 2.0 * if pressed == Press::Mic { 0.92 } else { 1.0 };
        canvas.circle(cx * fp::SCALE, cy * fp::SCALE, r * fp::SCALE, WHITE);
        mic_mark(canvas, cx, cy, BLACK);
    }
    // the ring last, on the key's own black (pressed: its pressed black under it)
    if !l.ring_rect().intersect(clip).is_empty() {
        let (cx, cy, size) = l.ring;
        if l.form == Form::Thumb {
            // (inside the round key, its box is all black)
            canvas.fill(fp::bounds(cx - size / 2.0, cy - size / 2.0, size, size).intersect(clip), fill);
        }
        draw_ring(canvas, l, doing.ring(), t);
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
            assert_eq!((form(), room()), (Some(f), 96.0));
        }
        fp::look::wear(fp::look::Settings::default());
        assert_eq!(area(), fp::bounds(0.0, 680.0, 360.0, 120.0));
    }

    /// The fade: nothing at its top, the ground from 62 % of its height down.
    #[test]
    fn the_fade_goes_to_the_ground() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::Settings::default());
        let ground = fp::g().chassis;
        let mut c = Canvas::new(violet::W, violet::H);
        c.fill(c.bounds(), 0xFF00_0000);
        fade(&mut c, ground);
        assert_eq!(c.get(10, fp::px(680.0) - 1), 0xFF00_0000);
        assert_ne!(c.get(10, fp::px(700.0)), 0xFF00_0000);
        assert_eq!(c.get(10, fp::px(680.0 + 0.62 * 120.0) + 1), ground);
        assert_eq!(c.get(10, violet::H as i32 - 1), ground);
    }
}
