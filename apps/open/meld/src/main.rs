//! Meld, the game the agent built for the phone (wonderdawg's violetos-meld), as Faceplate draws
//! it (os/apps/meld.js; HANDOFF rounds 25 to 30, the later round holding where they differ).
//!
//!   the head      the points (`readout-lg`) and under them "best 2,539 · iris" in fine print;
//!                 nothing else (round 30: no box "next", no key that starts again)
//!   the vessel    a well cut into the casing. A sphere hangs over the line; slide anywhere in
//!                 the vessel to aim it (a line of dots runs down to where it will come to rest,
//!                 a ring of dots stands there), let go and it drops. Two of a kind that touch
//!                 are one of the next kind at once (round 29: nothing waits): a trace of the
//!                 two for 0.07 s, the new one springs up from half its size, a ring of its light
//!                 runs out, drops of both colours, the spheres near are pushed aside and come
//!                 back, the vessel shakes from Citron up or in a chain, a note sounds, and the
//!                 points rise from where it happened, the figure alone (round 30)
//!   the ladder    the eleven kinds in a row: those this run has reached in their colours, the
//!                 rest faint, a mark under the largest
//!   the end       a sphere that stands over the line for 2.2 s ends the run: a sheet with the
//!                 points, Again, and Change this game (the agent)
//!
//! The rules and the physics are in game.rs, the spheres in sphere.rs, the note in sound.rs.
mod game;
mod sound;
mod sphere;
mod studio;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use game::{Run, KINDS, TOP};
use sphere::{ladder_dot, tones, Pose, Spheres};
use violet::{
    device,
    faceplate::{
        self as fp,
        interactions::meld as M,
        parts::{self, Presses, Tone, FULL, H},
        spring::{ease, Glide, Motion},
        tokens::{self, duration, layout, size, space, spring},
        Style, Typography, SCALE,
    },
    Canvas, Color, Rect, Screen,
};

/// The record, kept as the phone's game kept it: "best tier".
const STATE: &str = "/data/meld";
/// The kinds a run in the reference pictures begins with (meld.js `ml-demo`).
const DEMO: [usize; 15] = [5, 3, 4, 2, 6, 1, 0, 3, 2, 4, 1, 0, 2, 7, 1];
const DEMO_SCORE: u32 = 1284;
/// What the agent is handed by "Change this game" (an editable draft).
const CHANGE: &str = "Change Meld:";
/// The sheet at the end comes half a second after the run is over (meld.js).
const SHEET_AFTER: Duration = Duration::from_millis(500);
/// A modal sheet touched beside its parts gives a little and comes back (sheet.js).
const SHEET_GIVES: f32 = 10.0;
/// The largest kind of the run stands larger in the ladder (meld.js `scale: 1.18`).
const LADDER_TOP: f32 = 1.18;
/// The points of a meld are written in the fine print's face at 13 px, 16 for a chain or a
/// large kind (round 30).
const POINTS: f32 = 13.0;
const POINTS_BIG: f32 = 16.0;
/// The line and the aiming dots are seen at these strengths (meld.js: 0.4; the line to where
/// it will land runs up to 0.55).
const LINE_ALPHA: f32 = 0.4;
const AIM_ALPHA: f32 = 0.55;
/// The dots of the aiming line and of the ring where it will land: their radius and pitch.
const AIM_DOT: f32 = space::S2 / 2.0;
const AIM_PITCH: f32 = space::S4;
/// Frames in which nothing drawn has changed before the loop waits for a touch.
const QUIET_FRAMES: u32 = 60;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Frame {
    fn contains(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

/// Where everything stands (meld.js's grid): the head 8 under the band, the vessel a seam
/// under the head's 4, the ladder a control high a seam over the safe foot.
struct Layout {
    head: f32,
    best: f32,
    vessel: Frame,
    ladder: Frame,
}

fn layout() -> Layout {
    if studio::on() {
        return studio::layout();
    }
    let t = fp::t();
    let head = parts::TOP + space::S8;
    let best = head + t.readout_lg.line + space::S2;
    let top = best + t.fine.line + space::S4 + layout::SEAM;
    let ladder_top = H - tokens::device::HANDSET.safe_bottom - layout::SEAM - size::CONTROL_MD;
    Layout {
        head,
        best,
        vessel: Frame { x: layout::MARGIN, y: top, w: FULL, h: ladder_top - layout::SEAM - top },
        ladder: Frame { x: layout::MARGIN, y: ladder_top, w: FULL, h: size::CONTROL_MD },
    }
}

/// The diameter of a kind in the ladder (meld.js: 6 + a fifth of its radius).
fn ladder_side(tier: usize) -> f32 {
    6.0 + game::radius(tier) * 0.2
}

/// The middles of the kinds in the ladder: spread between its padding, as `space-between` does.
fn ladder_xs(l: &Frame) -> [f32; KINDS] {
    let total: f32 = (0..KINDS).map(ladder_side).sum();
    let gap = (l.w - 2.0 * layout::PAD - total) / (KINDS - 1) as f32;
    let mut xs = [0.0; KINDS];
    let mut x = l.x + layout::PAD;
    for (t, out) in xs.iter_mut().enumerate() {
        *out = x + ladder_side(t) / 2.0;
        x += ladder_side(t) + gap;
    }
    xs
}

/// 1,459
fn commas(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + 4);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn load() -> (u32, usize) {
    let Ok(s) = std::fs::read_to_string(STATE) else { return (0, 0) };
    let mut parts = s.split_whitespace();
    let best = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let tier = parts.next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(TOP);
    (best, tier)
}

fn save(best: u32, tier: usize) {
    if let Err(e) = std::fs::write(STATE, format!("{best} {tier}\n")) {
        eprintln!("meld: the record could not be kept: {e}");
    }
}

/// A scene of the reference pictures, staged on the Mac only (tools/faceplate_host.py):
/// "run", "melding", "empty" or "over". The run is then still, and makes no sound.
fn scene() -> Option<String> {
    #[cfg(target_os = "macos")]
    if let Ok(s) = std::env::var("MELD_SCENE") {
        return Some(s);
    }
    None
}

// ---------------------------------------------------------------- small movements

/// Colour and opacity: over a duration of the design on its standard curve.
#[derive(Clone, Copy, Debug)]
struct Fade {
    from: f32,
    to: f32,
    at: Option<Instant>,
    ms: f32,
}

impl Fade {
    fn at(v: f32, ms: f32) -> Self {
        Fade { from: v, to: v, at: None, ms }
    }

    fn value(&self, now: Instant) -> f32 {
        match self.at {
            None => self.to,
            Some(at) => {
                let u = now.saturating_duration_since(at).as_secs_f32() * 1000.0 / self.ms;
                self.from + (self.to - self.from) * ease(u)
            }
        }
    }

    fn aim(&mut self, to: f32, now: Instant) {
        if to != self.to {
            self.from = self.value(now);
            self.to = to;
            self.at = Some(now);
        }
    }

    fn moving(&mut self, now: Instant) -> bool {
        if let Some(at) = self.at {
            if now.saturating_duration_since(at).as_secs_f32() * 1000.0 >= self.ms {
                self.at = None;
            }
        }
        self.at.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Key {
    Again,
    Change,
}

struct App {
    run: Run,
    spheres: Spheres,
    at: Layout,
    /// The kinds of the ladder: how far each is lit, and its scale.
    lit: [Fade; KINDS],
    grown: [Motion; KINDS],
    /// What is said at the vessel's top left, and how much it is seen.
    say: Fade,
    said: String,
    /// The sheet at the end: how far down it stands (0 risen), whether it is up or rising.
    sheet: Glide,
    sheet_up: bool,
    sheet_due: Option<Instant>,
    /// The sheet has been called for in this run (it comes once by itself; after the agent it
    /// is there again when Meld is seen again).
    sheet_called: bool,
    presses: Presses,
    pressed: Option<Key>,
    /// (Studio) The page under the box at the end.
    /// The clock the vessel's shake is drawn by.
    began: Instant,
    frozen: bool,
}

impl App {
    fn new(seed: u64) -> Self {
        let at = layout();
        let (best, tier) = load();
        let mut run = Run::new(at.vessel.w, at.vessel.h, seed, best, tier);
        run.reduced = fp::look().is("reduce", "on");
        let spheres = Spheres::new(run.k);
        let mut app = App {
            run,
            spheres,
            at,
            lit: [Fade::at(0.0, duration::BASE); KINDS],
            grown: [Motion::at(1.0); KINDS],
            say: Fade::at(0.0, duration::QUICK),
            said: String::new(),
            sheet: Glide::at(0.0),
            sheet_up: false,
            sheet_due: None,
            sheet_called: false,
            presses: Presses::default(),
            pressed: None,
            began: Instant::now(),
            frozen: false,
        };
        app.sheet.set(app.travel());
        app
    }

    /// The parts of the sheet from the top: the box with the points, Again, Change this game.
    fn sheet_parts(&self) -> (Frame, Frame, Frame) {
        if studio::on() {
            return studio::parts(fp::snap(self.sheet.value));
        }
        let t = fp::t();
        let (key, lg) = (fp::look().key, fp::look().control_lg);
        let foot = H - tokens::device::HANDSET.safe_bottom.max(layout::MARGIN) + fp::snap(self.sheet.value);
        let change = Frame { x: layout::MARGIN, y: foot - lg, w: FULL, h: lg };
        let again = Frame { x: layout::MARGIN, y: change.y - layout::SEAM_TIGHT - key, w: FULL, h: key };
        let high = layout::PAD_LG * 2.0 + t.readout_lg.line + space::S4 + t.fine.line;
        let what = Frame { x: layout::MARGIN, y: again.y - layout::SEAM_TIGHT - high, w: FULL, h: high };
        (what, again, change)
    }

    /// How far the sheet goes to be gone: its stack, its foot and 8 more (sheet.js `_travel`),
    /// the grab line's room kept though a modal sheet does not show it.
    fn travel(&self) -> f32 {
        if studio::on() {
            return studio::TRAVEL;
        }
        let t = fp::t();
        let stack = space::S4 + space::S4 + layout::SEAM_TIGHT
            + (layout::PAD_LG * 2.0 + t.readout_lg.line + space::S4 + t.fine.line)
            + layout::SEAM_TIGHT
            + fp::look().key
            + layout::SEAM_TIGHT
            + fp::look().control_lg;
        stack + tokens::device::HANDSET.safe_bottom.max(layout::MARGIN) + space::S8
    }

    fn show_sheet(&mut self, now: Instant) {
        self.sheet_due = None;
        if !self.sheet_up {
            self.sheet_up = true;
            self.sheet.to(0.0, true, 0.0, now);
        }
    }

    fn hide_sheet(&mut self, now: Instant) {
        if self.sheet_up {
            self.sheet_up = false;
            let travel = self.travel();
            self.sheet.to(travel, false, 0.0, now);
        }
    }

    fn sheet_seen(&self) -> bool {
        self.sheet_up || self.sheet.moving()
    }

    /// The look changed (a setting, the type scale): measure again.
    fn relayout(&mut self) {
        self.run.reduced = fp::look().is("reduce", "on");
        let at = layout();
        if at.vessel != self.at.vessel {
            let (old_w, old_h) = (self.run.w, self.run.h);
            let (w, h) = (at.vessel.w, at.vessel.h);
            for b in &mut self.run.balls {
                b.x *= w / old_w;
                b.y += h - old_h;
            }
            self.run.w = w;
            self.run.h = h;
            self.run.k = w / M::vessel::WIDTH;
            self.spheres = Spheres::new(self.run.k);
        }
        self.at = at;
        if !self.sheet_up && !self.sheet.moving() {
            let travel = self.travel();
            self.sheet.set(travel);
        }
    }

    /// The ladder, the words and the sheet on their way; true while any still moves.
    fn advance(&mut self, now: Instant) -> bool {
        let r = &self.run;
        let started = r.balls.len() as u32 + r.score > 0;
        let mut moving = false;
        for t in 0..KINDS {
            self.lit[t].aim(if t <= r.top && started { 1.0 } else { 0.0 }, now);
            moving |= self.lit[t].moving(now);
            let grown = if t == r.top && r.score > 0 { LADDER_TOP } else { 1.0 };
            self.grown[t].aim(grown);
            self.grown[t].advance(now, &spring::SNAP, 0.001);
            moving |= self.grown[t].moving();
        }
        match &r.said {
            Some((text, _)) => {
                if *text != self.said {
                    self.said = text.clone();
                }
                self.say.aim(1.0, now);
            }
            None => self.say.aim(0.0, now),
        }
        moving |= self.say.moving(now);
        self.sheet.advance(now);
        moving |= self.sheet.moving();
        if !self.sheet_seen() {
        }
        if let Some(due) = self.sheet_due {
            if now >= due {
                self.show_sheet(now);
            }
            moving = true;
        }
        moving || self.presses.moving()
    }

    /// What the vessel shows, in a number: when it stays the same frame after frame while
    /// nothing else moves, the loop waits for a touch.
    fn picture(&self) -> u64 {
        let mut h = DefaultHasher::new();
        let r = &self.run;
        for b in &r.balls {
            let rim = game::radius(b.tier) * r.k * SCALE;
            (b.id, b.tier, (b.x * SCALE).round() as i32, (b.y * SCALE).round() as i32, (b.angle * rim * 4.0).round() as i64).hash(&mut h);
        }
        ((r.drop_x * SCALE).round() as i32, r.aiming, r.cur, r.over, r.score).hash(&mut h);
        h.finish()
    }

    fn hit_sheet(&self, x: f32, y: f32) -> Option<Key> {
        let (_, again, change) = self.sheet_parts();
        if again.contains(x, y) {
            Some(Key::Again)
        } else if change.contains(x, y) {
            Some(Key::Change)
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------- drawing

/// A colour that may carry its own strength: opaque, and the strength.
fn strength(c: Color) -> (Color, f32) {
    let a = c >> 24;
    (c | 0xff00_0000, if a == 0 { 1.0 } else { a as f32 / 255.0 })
}

/// A disc in device px, at `alpha`.
fn disc(cv: &mut Canvas, cx: f32, cy: f32, r: f32, c: Color, alpha: f32) {
    if alpha <= 0.004 || r <= 0.0 {
        return;
    }
    let clip = cv.clip();
    let (x0, x1) = (((cx - r - 1.0).floor() as i32).max(clip.x0), ((cx + r + 1.0).ceil() as i32).min(clip.x1));
    let (y0, y1) = (((cy - r - 1.0).floor() as i32).max(clip.y0), ((cy + r + 1.0).ceil() as i32).min(clip.y1));
    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..x1 {
            let d = (x as f32 + 0.5 - cx).hypot(dy) - r;
            let cov = (0.5 - d).clamp(0.0, 1.0) * alpha;
            if cov > 0.0 {
                cv.blend(x, y, c, cov);
            }
        }
    }
}

/// A ring in device px: radius `r`, `width` wide, at `alpha`.
fn ring(cv: &mut Canvas, cx: f32, cy: f32, r: f32, width: f32, c: Color, alpha: f32) {
    if alpha <= 0.004 {
        return;
    }
    let e = r + width / 2.0 + 1.0;
    let clip = cv.clip();
    let (x0, x1) = (((cx - e).floor() as i32).max(clip.x0), ((cx + e).ceil() as i32).min(clip.x1));
    let (y0, y1) = (((cy - e).floor() as i32).max(clip.y0), ((cy + e).ceil() as i32).min(clip.y1));
    let inner = (r - width / 2.0 - 1.0).max(0.0);
    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let d2 = dx * dx + dy * dy;
            if d2 < inner * inner || d2 > e * e {
                continue;
            }
            // a line narrower than a pixel is drawn as a pixel at its share
            let (w, k) = if width < 1.0 { (1.0, width) } else { (width, 1.0) };
            let cov = (0.5 - ((d2.sqrt() - r).abs() - w / 2.0)).clamp(0.0, 1.0) * k * alpha;
            if cov > 0.0 {
                cv.blend(x, y, c, cov);
            }
        }
    }
}

/// The white of a supernova: a soft disc, strongest in the middle (meld.js `flashes`).
fn flash(cv: &mut Canvas, cx: f32, cy: f32, r: f32, alpha: f32) {
    let clip = cv.clip();
    let (x0, x1) = (((cx - r).floor() as i32).max(clip.x0), ((cx + r).ceil() as i32).min(clip.x1));
    let (y0, y1) = (((cy - r).floor() as i32).max(clip.y0), ((cy + r).ceil() as i32).min(clip.y1));
    for y in y0..y1 {
        for x in x0..x1 {
            let s = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) / r;
            if s >= 1.0 {
                continue;
            }
            let a = if s < 0.55 { 1.0 - 0.25 * s / 0.55 } else { 0.75 * (1.0 - (s - 0.55) / 0.45) };
            cv.blend(x, y, 0xffff_ffff, a * alpha);
        }
    }
}

/// A line of text at `alpha`: drawn, then what was under it is laid back over by the rest.
#[allow(clippy::too_many_arguments)]
fn faded(cv: &mut Canvas, f: &Typography, style: Style, text: &str, x: f32, top: f32, c: Color, alpha: f32) {
    if alpha <= 0.004 {
        return;
    }
    if alpha >= 0.996 {
        f.label(cv, style, text, x, top, c);
        return;
    }
    let w = f.width(style, text);
    let area = fp::bounds(x - space::S4, top - space::S4, w + space::S8, style.line + space::S8).intersect(cv.clip());
    if area.is_empty() {
        return;
    }
    let under: Vec<u32> = (area.y0..area.y1).flat_map(|y| (area.x0..area.x1).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).collect();
    f.label(cv, style, text, x, top, c);
    let keep = ((1.0 - alpha) * 256.0) as u32;
    let mut i = 0;
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            let at = y as usize * cv.w + x as usize;
            cv.px[at] = violet::canvas::mix_w(cv.px[at], under[i], keep);
            i += 1;
        }
    }
}

/// The ground again outside the round corners of a box drawn square (so that what was drawn in
/// it is cut round, as the reference's `overflow: hidden` cuts it).
fn cut_corners(cv: &mut Canvas, f: &Frame, radius: f32, ground: Color) {
    let (x0, y0, x1, y1) = (f.x * SCALE, f.y * SCALE, (f.x + f.w) * SCALE, (f.y + f.h) * SCALE);
    let r = radius * SCALE;
    let n = r.ceil() as i32 + 1;
    for (cx, cy, sx, sy) in [(x0 + r, y0 + r, -1.0, -1.0), (x1 - r, y0 + r, 1.0, -1.0), (x0 + r, y1 - r, -1.0, 1.0), (x1 - r, y1 - r, 1.0, 1.0)] {
        for j in 0..n {
            for i in 0..n {
                let px = if sx < 0.0 { x0 as i32 + i } else { x1 as i32 - 1 - i };
                let py = if sy < 0.0 { y0 as i32 + j } else { y1 as i32 - 1 - j };
                let (dx, dy) = ((px as f32 + 0.5 - cx) * sx, (py as f32 + 0.5 - cy) * sy);
                if dx <= 0.0 || dy <= 0.0 {
                    continue;
                }
                let out = (dx.hypot(dy) - r + 0.5).clamp(0.0, 1.0);
                if out > 0.0 {
                    cv.blend(px, py, ground, out);
                }
            }
        }
    }
}

/// The scrim under the sheet, weighed as the reference's browser weighs it (chess.rs `veil`).
fn veil(cv: &mut Canvas, area: Rect, tone: Color, share: f32) {
    let a = (((tone >> 24) & 0xff) as f32 * share.clamp(0.0, 1.0)).round() as u32;
    if a == 0 {
        return;
    }
    let part = |v: u32, w: u32| (v * w + 127) / 255;
    let over = [16, 8, 0].map(|shift| part((tone >> shift) & 0xff, a));
    let area = area.intersect(cv.clip());
    for y in area.y0..area.y1 {
        let row = y as usize * violet::W;
        for px in &mut cv.px[row + area.x0 as usize..row + area.x1 as usize] {
            let under = *px;
            let mut out = 0xff00_0000;
            for (i, shift) in [16, 8, 0].into_iter().enumerate() {
                out |= (over[i] + part((under >> shift) & 0xff, 255 - a)).min(255) << shift;
            }
            *px = out;
        }
    }
}

fn draw(app: &mut App, cv: &mut Canvas, f: &Typography, now: Instant) {
    let (gr, bx, t) = (fp::g(), fp::b(), fp::t());
    let studio = studio::on();
    let at = &app.at;
    let v = at.vessel;
    // the head: the points and the best
    let best = app.run.best.max(app.run.score);
    let tier = app.run.best_tier.max(app.run.top);
    if studio {
        cv.in_the_dark(fp::look::exchanged());
        fp::studio::page(cv);
        studio::head(app, cv, f);
    } else {
        parts::ground(cv);
        let text_x = layout::MARGIN + layout::PAD;
        f.label(cv, t.readout_lg, &commas(app.run.shown.round() as u32), text_x, at.head, gr.ink_1);
        f.label(cv, t.fine, &format!("best {} · {}", commas(best), game::name(tier).to_lowercase()), text_x, at.best, gr.ink_2);
    }

    // the vessel: a well, drawn square and cut round when all is in it
    cv.fill(fp::bounds(v.x, v.y, v.w, v.h), gr.recess);
    cv.set_clip(fp::bounds(v.x, v.y, v.w, v.h));
    draw_vessel(app, cv, f, now);
    cv.reset_clip();
    cut_corners(cv, &app.at.vessel, fp::look().corner.tile, gr.chassis);
    // what is said at its top left: a lamp in the accent and the words
    let say = app.say.value(now);
    if say > 0.004 && !app.said.is_empty() {
        let cap = t.caption;
        let (x, top) = (v.x + layout::PAD, v.y + space::S8);
        disc(cv, (x + size::LAMP_MD / 2.0) * SCALE, (top + cap.line / 2.0) * SCALE, size::LAMP_MD / 2.0 * SCALE, gr.accent, say);
        faded(cv, f, cap, &app.said, x + size::LAMP_MD + space::S8, top, gr.ink_1, say);
    }

    // the ladder
    let l = app.at.ladder;
    fp::plate(cv, fp::bounds(l.x, l.y, l.w, l.h), bx.key);
    let (off, off_a) = strength(bx.line_strong);
    // (its dots are written by hand: on a dark page those that are not lit are light)
    let off = cv.toned(off);
    let mid = l.y + l.h / 2.0;
    for (tier, x) in ladder_xs(&l).into_iter().enumerate() {
        let k = app.grown[tier].value;
        let d = ladder_side(tier) * k;
        ladder_dot(cv, x * SCALE, mid * SCALE, d * SCALE, tier, app.lit[tier].value(now), off, off_a);
        if tier == app.run.top && app.run.score > 0 {
            // the mark under the largest (the dot's `::after`, 4 + 2 under it, grown with it)
            let below = mid + (ladder_side(tier) / 2.0 + space::S4 + space::S2 / 2.0) * k;
            disc(cv, x * SCALE, below * SCALE, space::S2 / 2.0 * k * SCALE, bx.ink_1, 1.0);
        }
    }
    fp::home_indicator(cv);

    // the sheet at the end
    if app.sheet_seen() && studio {
        studio::end(app, cv, f);
    } else if app.sheet_seen() {
        let travel = app.travel();
        let shown = (1.0 - app.sheet.value / travel).clamp(0.0, 1.0);
        veil(cv, cv.bounds(), gr.scrim, shown);
        let (what, again, change) = app.sheet_parts();
        fp::plate(cv, fp::bounds(what.x, what.y, what.w, what.h), bx.key);
        let left = what.x + layout::PAD_LG;
        f.label(cv, t.readout_lg, &commas(app.run.score), left, what.y + layout::PAD_LG, bx.ink_1);
        let line = format!("the vessel is full · best {} · {}", commas(best), game::name(tier).to_lowercase());
        f.label(cv, t.fine, &line, left, what.y + layout::PAD_LG + t.readout_lg.line + space::S4, bx.ink_2);
        let held = app.pressed;
        let down = app.presses.travel(0, held == Some(Key::Again));
        parts::large_key_moving(cv, f, (again.x, again.y, again.w, again.h), "Again", "refresh", Tone::Strong, held == Some(Key::Again), down);
        let down = app.presses.travel(1, held == Some(Key::Change));
        parts::key_moving(cv, f, change.x, change.y, change.w, change.h, "Change this game", Some("mic"), Tone::Accent, held == Some(Key::Change), down);
    } else {
        app.presses.let_go();
    }
}

/// Everything in the vessel, in its own logical px from its top left, shaken as a whole.
fn draw_vessel(app: &mut App, cv: &mut Canvas, f: &Typography, now: Instant) {
    let gr = fp::g();
    let v = app.at.vessel;
    let r = &app.run;
    let ms = now.saturating_duration_since(app.began).as_secs_f32() * 1000.0;
    let (shx, shy) = if r.shake > 0.0 { ((ms / 23.0).sin() * r.shake * 0.5, (ms / 17.0).cos() * r.shake * 0.5) } else { (0.0, 0.0) };
    // a point of the vessel on the device's grid (positions are drawn on whole device pixels)
    let dev = |x: f32, y: f32| (((v.x + x + shx) * SCALE).round(), ((v.y + y + shy) * SCALE).round());

    // the line: a hairline; red and beating while a sphere stands over it
    let ly = r.line_y();
    let beat = if r.danger > 0.02 { 0.45 + 0.55 * ((ms / 1000.0) * (6.0 + r.danger * 10.0)).sin().abs() } else { 0.0 };
    let (line_c, line_a) = if r.danger > 0.02 { strength(gr.fault) } else { strength(gr.ink_3) };
    let (thick, alpha) = if r.danger > 0.02 { (2.0, 0.4 + 0.6 * beat) } else { (1.0, LINE_ALPHA) };
    let y = ((v.y + ly + shy - thick / 2.0) * SCALE).round() as i32;
    cv.round_rect_alpha(Rect::new(((v.x + shx) * SCALE).round() as i32, y, ((v.x + v.w + shx) * SCALE).round() as i32, y + (thick * SCALE) as i32), 0.0, line_c, alpha * line_a);

    // the sphere in the hand, and where it will come to rest
    if !r.over {
        let (cur, rr) = (r.cur, r.r(r.cur));
        let x = r.clamp_x(r.drop_x, cur);
        let hold = r.hold_y();
        let to = r.landing(x, rr);
        let ready = if r.cool <= 0.0 { 1.0 } else { 0.35 };
        if r.aiming && to - rr > hold + rr + 4.0 {
            let body = tones(cur)[1];
            let (from, till) = (hold + rr + 4.0, to - rr);
            let mut y = from;
            while y <= till {
                let share = (y - from) / (till - from).max(1.0);
                let (px, py) = dev(x, y);
                disc(cv, px, py, AIM_DOT * SCALE, body, AIM_ALPHA * share);
                y += AIM_PITCH;
            }
            // a ring of dots where it will come to rest
            let n = ((std::f32::consts::TAU * rr / AIM_PITCH).round() as usize).max(8);
            for i in 0..n {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                let (px, py) = dev(x + a.cos() * rr, to + a.sin() * rr);
                disc(cv, px, py, AIM_DOT * SCALE, body, AIM_ALPHA);
            }
        }
        let (px, py) = dev(x, hold);
        app.spheres.draw_held(cv, cur, px as i32, py as i32, ready);
    }
    // the two that met, a trace under the new one: shrinking to half, fading
    for o in &r.traces {
        let u = (o.t / o.d).min(1.0);
        let e = 1.0 - (1.0 - u).powi(2);
        let rad = r.r(o.tier) * (1.0 - 0.5 * e);
        for (ax, ay, angle) in [o.a, o.b] {
            let (px, py) = dev(ax + (o.x - ax) * e, ay + (o.y - ay) * e);
            app.spheres.draw_once(cv, Pose { angle, ..Pose::rest(o.tier, rad) }, px as i32, py as i32, 1.0 - e);
        }
    }
    for b in &r.balls {
        let size = r.r(b.tier);
        let (px, py) = dev(b.x + b.ox, b.y + b.oy + size * b.sq * 0.6);
        let pose = Pose { tier: b.tier, r: size * b.pop, angle: b.angle, sx: 1.0 + b.sq, sy: 1.0 - b.sq, hot: b.hot };
        app.spheres.draw(cv, b.id, pose, px as i32, py as i32, 1.0);
    }
    app.spheres.keep_only(r.balls.iter().map(|b| b.id));
    for o in &r.flashes {
        let u = o.t / o.d;
        let (px, py) = dev(o.x, o.y);
        flash(cv, px, py, o.r * (0.7 + 0.5 * u) * SCALE, (1.0 - u).powi(2));
    }
    // what a meld throws: a ring of its light that runs out and thins away, drops of both
    // colours, and its points
    for o in r.rings.iter().filter(|o| o.t >= 0.0) {
        let u = o.t / o.d;
        let e = 1.0 - (-u * 5.2).exp();
        let rad = o.r0 + (o.r1 - o.r0) * e;
        let (px, py) = dev(o.x, o.y);
        ring(cv, px, py, rad * SCALE, (o.w * (1.0 - e)).max(0.5) * SCALE, tones(o.tier)[o.shade], (1.0 - u).powf(1.4));
    }
    for o in r.drops.iter().filter(|o| o.t >= 0.0) {
        let u = o.t / o.d;
        let (px, py) = dev(o.x, o.y);
        disc(cv, px, py, o.s * (1.0 - u * 0.5) * SCALE, tones(o.tier)[o.shade], 1.0 - u * u);
    }
    // round 30: the figure alone, ink-1, rising 34 and fading
    for o in r.pops.iter().filter(|o| o.t >= 0.0) {
        let u = o.t / o.d;
        let alpha = if u < 0.75 { 1.0 } else { (1.0 - u) * 4.0 };
        let size = if o.big { POINTS_BIG } else { POINTS };
        let style = Style { size, line: size, tracking_em: 0.0, ..fp::t().fine };
        let text = format!("+{}", commas(o.pts));
        let x = o.x.clamp(26.0, (r.w - 26.0).max(26.0));
        let y = o.y - game::POINTS_RISE * r.k * (1.0 - (1.0 - u).powi(2));
        let w = f.width(style, &text);
        faded(cv, f, style, &text, fp::snap(v.x + x + shx - w / 2.0), fp::snap(v.y + y + shy - size / 2.0), gr.ink_1, alpha);
    }
}

// ---------------------------------------------------------------- the loop

fn main() {
    // (white in the light, in the tones of the look that is worn; in the dark every grey for the dark's)
    fp::look::dark_by_exchange();
    fp::look::by_day();
    let mut screen = Screen::open().expect("display");
    let events = violet::events().expect("touch");
    let fonts = Typography::load();
    let staged = scene();
    // (a scene's chances are fixed, so that the sphere in the hand is the reference's kind:
    // Apricot in "empty" and "melding", Berry in "run")
    let seed = match staged.as_deref() {
        Some("melding") => 0x9e37_79b9_7f4a_7c15 + 28_690_537,
        Some(_) => 0x9e37_79b9_7f4a_7c15 + 28_674_699,
        None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64) ^ 0x51a7_3c91_b2d4_e803,
    };
    let mut app = App::new(seed);
    match staged.as_deref() {
        Some("run") => app.run.stage(&DEMO, DEMO_SCORE),
        Some("melding") => {
            // the reference's moment: nine frames staged, then about as long again while the
            // page kept running before its picture was taken (its points have risen 0.3 s)
            app.run.stage(&DEMO, DEMO_SCORE);
            app.run.stage_meld(19);
        }
        Some("over") => {
            app.run.stage(&DEMO, DEMO_SCORE);
            app.run.over = true;
            app.sheet.set(0.0);
            app.sheet_up = true;
            app.sheet_called = true;
        }
        _ => {}
    }
    app.frozen = staged.is_some();
    let notes = sound::Notes::new(staged.is_none());
    let mut cv = screen.canvas();
    let mut active = true;
    let mut dirty = true;
    let mut last = violet::frame::time();
    let (mut seen, mut quiet) = (0u64, 0u32);
    let mut down: Option<(f32, f32)> = None;
    println!("meld: ready");
    loop {
        let now = violet::frame::time();
        let dt = now.saturating_duration_since(last).as_secs_f32();
        last = now;
        if active && !app.frozen {
            app.run.step(dt);
            for kind in app.run.felt.drain(..) {
                fp::feel::haptic(kind);
            }
            for (tier, chain) in app.run.notes.drain(..) {
                notes.sound(tier, chain);
            }
            if std::mem::take(&mut app.run.record_changed) {
                save(app.run.best, app.run.best_tier);
            }
            if app.run.over && !app.sheet_called {
                app.sheet_called = true;
                app.sheet_due = Some(now + SHEET_AFTER);
            }
        }
        let ui = app.advance(now);
        let picture = app.picture();
        quiet = if picture == seen { quiet.saturating_add(1) } else { 0 };
        seen = picture;
        let moving = !app.frozen && (app.run.busy() || quiet < QUIET_FRAMES) || ui;
        if active && (dirty || moving) {
            draw(&mut app, &mut cv, &fonts, now);
            screen.show_all(&cv);
            dirty = false;
        }
        let event = if active && moving {
            match events.recv_timeout(violet::frame::due()) {
                Ok(e) => e,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return,
            }
        } else {
            let Ok(e) = events.recv() else { return };
            // (after a wait the run goes on from now, not from before it)
            last = violet::frame::time();
            e
        };
        if event.kind == device::LIFECYCLE {
            if event.focus_gained() {
                active = true;
                fp::refresh();
                app.relayout();
                dirty = true;
                last = violet::frame::time();
                // the end's sheet is there again when the run is over (it was left for the agent)
                if app.run.over && !app.sheet_up {
                    app.show_sheet(last);
                }
            } else if event.value == device::FOCUS_LOST {
                active = false;
            } else if event.value == device::QUIT {
                return;
            }
            app.run.aiming = false;
            app.pressed = None;
            app.presses.clear();
            down = None;
            continue;
        }
        if !active {
            continue;
        }
        let (x, y) = (event.x as f32 / SCALE, event.y as f32 / SCALE);
        let now = violet::frame::time();
        match event.kind {
            device::TOUCH_DOWN => {
                down = Some((x, y));
                if app.sheet_seen() {
                    match app.hit_sheet(x, y) {
                        Some(key) => {
                            app.pressed = Some(key);
                            fp::feel::key_down(if key == Key::Again { Tone::Strong } else { Tone::Accent }, false);
                        }
                        None if app.sheet_up && !app.sheet_parts().0.contains(x, y) => {
                            // a modal sheet: touched beside it, it gives a little and comes back
                            let travel = app.travel();
                            let gives = app.sheet.value.max(SHEET_GIVES).min(travel);
                            app.sheet.set(gives);
                            app.sheet.to(0.0, true, 0.0, now);
                            fp::feel::haptic("warning");
                        }
                        None => {}
                    }
                } else if app.at.vessel.contains(x, y) && !app.run.over {
                    app.run.aiming = true;
                    app.run.drop_x = x - app.at.vessel.x;
                }
                dirty = true;
            }
            device::TOUCH_MOVE => {
                if app.run.aiming {
                    app.run.drop_x = x - app.at.vessel.x;
                    dirty = true;
                }
                if let (Some(_), Some((sx, sy))) = (app.pressed, down) {
                    if (x - sx).hypot(y - sy) > tokens::press::CANCEL_DISTANCE {
                        app.pressed = None;
                        dirty = true;
                    }
                }
            }
            device::TOUCH_UP => {
                down = None;
                if app.run.aiming {
                    app.run.drop_x = x - app.at.vessel.x;
                    app.run.aiming = false;
                    if app.run.drop() {
                        for kind in app.run.felt.drain(..) {
                            fp::feel::haptic(kind);
                        }
                    }
                }
                if let Some(key) = app.pressed.take() {
                    if app.hit_sheet(x, y) == Some(key) {
                        match key {
                            Key::Again => {
                                fp::feel::haptic("commit");
                                app.run.reset();
                                app.sheet_called = false;
                                app.hide_sheet(now);
                            }
                            Key::Change => {
                                app.hide_sheet(now);
                                if let Err(e) = fp::ask_agent(CHANGE) {
                                    eprintln!("meld: the agent could not be asked: {e}");
                                }
                            }
                        }
                    }
                }
                dirty = true;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{hold_worn, settings_from, wear};

    #[test]
    fn the_screen_stands_where_the_reference_has_it() {
        let _held = hold_worn();
        wear(settings_from(&[]));
        let at = layout();
        // handoff/screens/meld.json: the points at 24, 44 (their line); the best at 94; the
        // vessel 12, 114, 336 × 618; the ladder 12, 736, 336 × 48
        assert_eq!(at.head, 44.0);
        assert_eq!(at.best, 94.0);
        assert_eq!(at.vessel, Frame { x: 12.0, y: 114.0, w: 336.0, h: 618.0 });
        assert_eq!(at.ladder, Frame { x: 12.0, y: 736.0, w: 336.0, h: 48.0 });
        // the kinds of the ladder: Seed's left at 24, Berry's at 48.17, Solaris's right at 336
        let xs = ladder_xs(&at.ladder);
        assert!((xs[0] - ladder_side(0) / 2.0 - 24.0).abs() < 0.01);
        assert!((xs[1] - ladder_side(1) / 2.0 - 48.17).abs() < 0.01);
        assert!((xs[TOP] + ladder_side(TOP) / 2.0 - 336.0).abs() < 0.01);
    }

    #[test]
    fn the_sphere_hangs_and_the_line_lies_where_the_reference_has_them() {
        let _held = hold_worn();
        wear(settings_from(&[]));
        let at = layout();
        let run = Run::new(at.vessel.w, at.vessel.h, 1, 0, 0);
        // meld.png: the line at 213 on the screen (426 device px), the sphere in the hand at 151
        assert!((at.vessel.y + run.line_y() - 213.0).abs() < 0.5, "{}", at.vessel.y + run.line_y());
        assert!((at.vessel.y + run.hold_y() - 151.2).abs() < 0.5, "{}", at.vessel.y + run.hold_y());
    }

    #[test]
    fn points_are_written_with_commas() {
        assert_eq!(commas(0), "0");
        assert_eq!(commas(1459), "1,459");
        assert_eq!(commas(1_234_567), "1,234,567");
    }

    #[test]
    fn the_sheet_stands_on_the_safe_foot() {
        let _held = hold_worn();
        wear(settings_from(&[]));
        let mut app = App::new(1);
        app.sheet.set(0.0);
        let (what, again, change) = app.sheet_parts();
        assert_eq!(change.y + change.h, H - layout::MARGIN);
        assert_eq!(again.y + again.h + layout::SEAM_TIGHT, change.y);
        assert_eq!(what.y + what.h + layout::SEAM_TIGHT, again.y);
        assert!(app.travel() > H - what.y - space::S8, "gone when it has travelled");
    }
}
