//! What opens and closes on the agent's screens moves on the one movement of round 27
//! (`fp::spring::Glide`: x(t) = 1 − e^(−t / tau), tau `glide::OPEN` opening and `glide::CLOSE`
//! closing, never past its place): its menus, its notice, the keyboard and the text box riding
//! on it, and the pairing screen as a pane from the bottom. Here are the pieces they share:
//! a menu's scale and fade (`Pop`), and the copies that put a part drawn at rest where its
//! movement has it (a menu scaled round its corner, a pane or the keyboard lower down).
use std::time::Instant;
use violet::{
    faceplate::{self as fp, spring::Glide},
    Canvas, Rect,
};

/// A menu opens from this much of its size, round the corner nearest the key that opened it
/// (dist/tokens.js `enter['scale-from']`, src/components/menu.js; not among tokens.rs's).
pub const SCALE_FROM: f32 = 0.92;

/// Motion is reduced (Settings › Sound and touch): everything is where it goes at once.
pub fn reduced() -> bool {
    fp::look().is("reduce", "on")
}

/// What goes by whole pixels of the glass never comes to its place slower than this (points a second: a pixel in every picture). By itself a spring creeps over the last of them, which is seen as single steps with
/// pauses between them (`Motion::advance_evenly`, `Glide::evenly`; 27 December, late, the owner: "before settling, icons and text shift position by a few pixels").
pub const EVENLY: f32 = 30.0;
/// The same for a slide, in thousandths of its way: for the keyboard, whose way is the longest.
const SLIDES_EVENLY: f32 = 1000.0 * EVENLY / violet::keyboard::HEIGHT;
/// The same for what goes by a law of its own: `left` says how many points of its way there are after so many seconds. From the moment on when it would get slower than that it goes on evenly.
pub fn evenly(t: f32, left: impl Fn(f32) -> f32) -> f32 {
    const DT: f32 = 1.0 / 120.0;
    let (mut was, mut fastest, mut at) = (left(0.0), 0f32, 0.0);
    while at + DT <= t {
        let is = left(at + DT);
        let speed = (was - is) / DT;
        if speed < EVENLY.min(fastest) {
            return (was - EVENLY * (t - at)).max(0.0);
        }
        (was, fastest, at) = (is, fastest.max(speed), at + DT);
    }
    left(t)
}

/// The glides here run in thousandths of their way. `Glide` comes to rest once less than 0.01
/// of its unit is left, which is meant for px: on a way of 1 it would stop a hundredth short
/// and jump the rest (16 device px of a pane the screen's height, 2 % of a menu's scale).
/// In thousandths it rests when less than 0.05 % is left (`e^(−t/tau)` < 0.0005), as smooth
/// as the reference's springs (precision 0.001).
const UNIT: f32 = 1000.0;

/// A value that glides to 1 (open) and back to 0 (closed), at once when motion is reduced.
#[derive(Clone, Copy, Debug, Default)]
pub struct Slide {
    glide: Glide,
    /// Its own time: what it was at some moment, and how many times as fast it has gone since. None: it is everybody's.
    time: Option<(Instant, Instant, f32)>,
}

impl Slide {
    pub fn at(value: f32) -> Self {
        Slide { glide: Glide::at(value * UNIT).evenly(SLIDES_EVENLY), time: None }
    }

    /// Open (true) or close, from where it is now.
    pub fn go(&mut self, open: bool, now: Instant) {
        self.go_at(1.0, open, now);
    }
    /// The same, `pace` times as fast as everything else.
    pub fn go_at(&mut self, pace: f32, open: bool, now: Instant) {
        let target = if open { UNIT } else { 0.0 };
        if reduced() {
            self.glide.set(target);
        } else if self.glide.target != target || (!self.glide.moving() && self.glide.value != target) {
            let own = self.own(now);
            self.time = Some((own, now, pace));
            self.glide.to(target, open, 0.0, own);
        }
    }
    fn own(&self, now: Instant) -> Instant {
        self.time.map_or(now, |(own, at, pace)| own + now.saturating_duration_since(at).mul_f32(pace))
    }

    /// Stand at a value, with no movement.
    pub fn set(&mut self, value: f32) {
        self.glide.set(value * UNIT);
    }

    /// Be where it goes: nobody sees it on its way.
    pub fn finish(&mut self) {
        self.glide.set(self.glide.target);
    }

    /// Where it is at `now`.
    pub fn at_now(&mut self, now: Instant) -> f32 {
        self.glide.advance(self.own(now)) / UNIT
    }

    pub fn value(&self) -> f32 {
        self.glide.value / UNIT
    }

    pub fn moving(&self) -> bool {
        self.glide.moving()
    }
    /// It is open, or on its way there.
    pub fn opens(&self) -> bool {
        self.glide.target > 0.0
    }
}

/// A menu (src/components/menu.js): open, it scales from `SCALE_FROM` to its size on the glide
/// while it fades in over `duration::QUICK` on the standard easing; closed, it goes back the
/// same way (the scale on the closing tau), and is gone once at rest.
#[derive(Clone, Copy, Debug)]
pub struct Pop {
    scale: Glide,
    open: bool,
    fade_from: f32,
    fade_at: Option<Instant>,
}

impl Default for Pop {
    fn default() -> Self {
        Pop { scale: Glide::at(SCALE_FROM * UNIT), open: false, fade_from: 0.0, fade_at: None }
    }
}

impl Pop {
    pub fn show(&mut self, now: Instant) {
        self.turn(true, now);
    }

    pub fn hide(&mut self, now: Instant) {
        self.turn(false, now);
    }

    fn turn(&mut self, open: bool, now: Instant) {
        if self.open == open {
            return;
        }
        self.fade_from = self.opacity(now);
        self.open = open;
        let (shut, whole) = (SCALE_FROM * UNIT, UNIT);
        if reduced() {
            self.scale.set(if open { whole } else { shut });
            self.fade_at = None;
            return;
        }
        if open && !self.scale.moving() && self.fade_from <= 0.0 {
            self.scale.set(shut);
        }
        self.scale.to(if open { whole } else { shut }, open, 0.0, now);
        self.fade_at = Some(now);
    }

    fn opacity(&self, now: Instant) -> f32 {
        let to = if self.open { 1.0 } else { 0.0 };
        let Some(at) = self.fade_at else { return to };
        let t = now.saturating_duration_since(at).as_secs_f32() * 1000.0 / fp::tokens::duration::QUICK;
        if t >= 1.0 {
            return to;
        }
        self.fade_from + (to - self.fade_from) * fp::spring::ease(t)
    }

    /// Its scale and opacity at `now`, or None when it is closed and at rest (not drawn).
    pub fn frame(&mut self, now: Instant) -> Option<(f32, f32)> {
        let scale = self.scale.advance(now) / UNIT;
        let alpha = self.opacity(now);
        if self.fade_at.is_some_and(|at| now.saturating_duration_since(at).as_secs_f32() * 1000.0 >= fp::tokens::duration::QUICK) {
            self.fade_at = None;
        }
        if !self.open && alpha <= 0.0 {
            // faded out: nothing of it shows, so the rest of its scale is not drawn either
            self.scale.set(SCALE_FROM * UNIT);
            self.fade_at = None;
            return None;
        }
        Some((scale, alpha))
    }

    pub fn moving(&self) -> bool {
        self.scale.moving() || self.fade_at.is_some()
    }
}

/// cubic-bezier(x1, y1, x2, y2) at `t` (0 to 1): the curve's x(s) = t found by halving, then
/// y(s), as a browser eases an animation.
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let bez = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, x1, x2) < t { lo = mid } else { hi = mid }
    }
    bez((lo + hi) / 2.0, y1, y2)
}

/// The entrances of the conversation (os/agent.js): your words rise 36 from 0.92 of their size
/// and fade in, 340 ms on cubic-bezier(0.2, 0.9, 0.25, 1) round their bottom right corner
/// (`.ag-you` transform-origin 100 % 100 %); the ring where the answer will stand rises 12 and
/// fades in, 260 ms on (0.2, 0, 0, 1) after 120 ms; the orange key pops 0.8 → 1.08 → 1 over
/// 240 ms on (0.2, 0, 0, 1) when its glyph changes.
pub const YOU_IN: f32 = 0.34;
pub const RING_IN: (f32, f32) = (0.12, 0.26);
pub const KEY_POP: f32 = 0.24;

/// Your words `t` s after they were sent: how far in (0 to 1), from which (rise, scale,
/// opacity) follow.
pub fn you_in(t: f32) -> f32 {
    if reduced() {
        return 1.0;
    }
    cubic_bezier(0.2, 0.9, 0.25, 1.0, t / YOU_IN)
}

/// The ring where the answer will stand, `t` s after it came: how far in (0 to 1).
pub fn ring_in(t: f32) -> f32 {
    if reduced() {
        return 1.0;
    }
    cubic_bezier(0.2, 0.0, 0.0, 1.0, (t - RING_IN.0) / RING_IN.1)
}

/// The orange key's scale `t` s after its glyph changed: the keyframes 0.8, 1.08, 1 at 0, ½
/// and 1 of the eased time (a WAAPI easing runs over the whole of the keyframes).
pub fn key_pop(t: f32) -> f32 {
    if reduced() || t >= KEY_POP {
        return 1.0;
    }
    let p = cubic_bezier(0.2, 0.0, 0.0, 1.0, t / KEY_POP);
    if p < 0.5 { 0.8 + 0.28 * (p / 0.5) } else { 1.08 - 0.08 * ((p - 0.5) / 0.5) }
}

/// A rounded rectangle (device px) and how much of a point it covers.
fn covers(r: Rect, radius: f32, x: f32, y: f32, soft: f32) -> f32 {
    let (cx, cy) = ((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0);
    let (hw, hh) = (r.width() as f32 / 2.0, r.height() as f32 / 2.0);
    let radius = radius.min(hw).min(hh);
    let (qx, qy) = ((x - cx).abs() - (hw - radius), (y - cy).abs() - (hh - radius));
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius;
    (0.5 - outside / soft).clamp(0.0, 1.0)
}

/// Put what `src` holds inside `shapes` (rounded rectangles, device px, with their corner
/// radius) onto `dst` at `scale` round `anchor` (device px) and at `alpha`: a part drawn at
/// rest into `src` where its movement has it now. The shapes cut it, so nothing of `src`
/// round them comes along.
pub fn scaled(dst: &mut Canvas, src: &Canvas, shapes: &[(Rect, f32)], anchor: (f32, f32), scale: f32, alpha: f32) {
    if alpha <= 0.0 || scale <= 0.0 || shapes.is_empty() {
        return;
    }
    let whole = shapes.iter().fold(shapes[0].0, |a, (r, _)| a.union(*r));
    let place = |x: i32, y: i32| (anchor.0 + (x as f32 - anchor.0) * scale, anchor.1 + (y as f32 - anchor.1) * scale);
    let (x0, y0) = place(whole.x0, whole.y0);
    let (x1, y1) = place(whole.x1, whole.y1);
    let area = Rect::new(x0.floor() as i32, y0.floor() as i32, x1.ceil() as i32, y1.ceil() as i32).intersect(dst.clip()).intersect(src.bounds());
    let sample = |x: f32, y: f32| {
        // bilinear, inside the source
        let (x, y) = (x - 0.5, y - 0.5);
        let (fx, fy) = (x.floor(), y.floor());
        let (tx, ty) = (x - fx, y - fy);
        let at = |px: i32, py: i32| src.get(px.clamp(whole.x0, whole.x1 - 1), py.clamp(whole.y0, whole.y1 - 1));
        let (a, b) = (at(fx as i32, fy as i32), at(fx as i32 + 1, fy as i32));
        let (c, d) = (at(fx as i32, fy as i32 + 1), at(fx as i32 + 1, fy as i32 + 1));
        let ch = |v: u32, s: u32| ((v >> s) & 0xff) as f32;
        let mixed = |s: u32| {
            let top = ch(a, s) + (ch(b, s) - ch(a, s)) * tx;
            let low = ch(c, s) + (ch(d, s) - ch(c, s)) * tx;
            (top + (low - top) * ty).round().clamp(0.0, 255.0) as u32
        };
        0xff00_0000 | mixed(16) << 16 | mixed(8) << 8 | mixed(0)
    };
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            // the point of the part at rest that lands on this pixel's middle
            let (sx, sy) = (anchor.0 + (x as f32 + 0.5 - anchor.0) / scale, anchor.1 + (y as f32 + 0.5 - anchor.1) / scale);
            let cover = shapes.iter().map(|&(r, radius)| covers(r, radius, sx, sy, 1.0 / scale)).fold(0.0, f32::max);
            if cover > 0.0 {
                dst.blend(x, y, sample(sx, sy), cover * alpha);
            }
        }
    }
}

/// The `rows` rows of `src` from `y0 + down` copied onto `dst` from `y0` (`lowered` the other
/// way): what a part drawn apart and then put `down` rows lower will stand over.
pub fn raised(dst: &mut Canvas, src: &Canvas, y0: i32, down: i32, rows: i32) {
    let w = dst.w.min(src.w);
    for y in y0.max(0)..(y0 + rows).min(dst.h as i32) {
        let from = y + down.max(0);
        if from < 0 || from >= src.h as i32 {
            continue;
        }
        let (a, b) = (y as usize * dst.w, from as usize * src.w);
        dst.px[a..a + w].copy_from_slice(&src.px[b..b + w]);
    }
}

/// Copy rows of `src` onto `dst` `down` rows lower: `src`'s rows from `y0` (device px) land
/// from `y0 + down` to the foot of `dst` (both canvases the screen's size).
pub fn lowered(dst: &mut Canvas, src: &Canvas, y0: i32, down: i32) {
    let (w, h) = (dst.w.min(src.w), dst.h.min(src.h) as i32);
    let down = down.max(0);
    for y in (y0 + down).max(0)..h {
        let from = y - down;
        if from < 0 || from >= src.h as i32 {
            continue;
        }
        let (a, b) = (y as usize * dst.w, from as usize * src.w);
        dst.px[a..a + w].copy_from_slice(&src.px[b..b + w]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_slide_glides_and_never_passes_its_place() {
        let mut s = Slide::at(0.0);
        let t0 = Instant::now();
        s.go(true, t0);
        let mut last = 0.0;
        for i in 1..60 {
            let v = s.at_now(t0 + Duration::from_millis(i * 8));
            assert!(v >= last && v <= 1.0);
            last = v;
        }
        // from rest it starts gently: under a tenth of the way at the first frame (16 ms), at
        // least nine tenths after one response (0.35 s opening)
        let (open, close) = (fp::spring::GLIDE_OPEN, fp::spring::GLIDE_CLOSE);
        let mut s = Slide::at(0.0);
        s.go(true, t0);
        let v = s.at_now(t0 + Duration::from_millis(16));
        assert!(v > 0.0 && v < 0.1, "{v}");
        let v = s.at_now(t0 + Duration::from_secs_f32(open));
        assert!(v >= 0.9 && v <= 1.0, "{v}");
        // closing the same way, on its own response (0.32 s)
        s.set(1.0);
        s.go(false, t0);
        let v = s.at_now(t0 + Duration::from_millis(16));
        assert!(v < 1.0 && v > 0.9, "{v}");
        let v = s.at_now(t0 + Duration::from_secs_f32(close));
        assert!(v <= 0.1 && v >= 0.0, "{v}");
    }

    /// No jump at the end: with a hundredth of the way left (a pane the screen's height: 16
    /// device px) it is still gliding, and it comes to rest only within 0.05 % of its place,
    /// in under two responses.
    #[test]
    fn a_slide_comes_to_rest_without_a_jump() {
        let t0 = Instant::now();
        let open = fp::spring::GLIDE_OPEN;
        let mut s = Slide::at(0.0);
        s.go(true, t0);
        // the first frame with less than a hundredth of the way left
        let mut t = 0.0;
        let mut v = 0.0;
        while v < 0.99 {
            t += 1.0 / 60.0;
            v = s.at_now(t0 + Duration::from_secs_f32(t));
        }
        assert!(s.moving() && v < 0.995, "{v}");
        let mut step = f32::MAX;
        let mut last = v;
        while s.moving() {
            t += 1.0 / 60.0;
            let v = s.at_now(t0 + Duration::from_secs_f32(t));
            if s.moving() {
                // on its way each step is smaller than the one before, or as large to the pixel it stands on
                assert!(v >= last && v - last <= step + 0.0023, "a step of {} at {t}", v - last);
            } else {
                // and the step onto its place is no jump: a pixel for the keyboard, whose way is 500
                assert!(v - last < 0.0021, "the last step {}", v - last);
            }
            step = v - last;
            last = v;
        }
        assert_eq!(s.value(), 1.0);
        assert!(t < 2.0 * open, "at rest after {t} s");
        // a menu's scale, 0.92 to 1: still on its way with about a tenth of it left (220 ms in)
        let mut p = Pop::default();
        p.show(t0);
        let (scale, _) = p.frame(t0 + Duration::from_millis(220)).unwrap();
        assert!(scale > 0.99 && scale < 0.995 && p.moving(), "{scale}");
    }

    #[test]
    fn a_menu_grows_from_its_corner_and_fades_in() {
        let mut p = Pop::default();
        let t0 = Instant::now();
        assert!(p.frame(t0).is_none());
        p.show(t0);
        let (s, a) = p.frame(t0).unwrap();
        assert!((s - SCALE_FROM).abs() < 1e-3 && a < 0.01);
        let (s, a) = p.frame(t0 + Duration::from_millis(400)).unwrap();
        assert!(s > 0.999 && a == 1.0);
        p.hide(t0 + Duration::from_millis(400));
        assert!(p.frame(t0 + Duration::from_millis(2000)).is_none());
    }

    #[test]
    fn the_conversations_entrances_are_the_designs_curves() {
        // display-agent-12: os/agent.js:192, 200, 306
        assert_eq!(cubic_bezier(0.2, 0.9, 0.25, 1.0, 0.0), 0.0);
        assert_eq!(cubic_bezier(0.2, 0.9, 0.25, 1.0, 1.0), 1.0);
        // your words: quick off the mark (y1 0.9) and never past their place
        let mut last = 0.0;
        for i in 1..=34 {
            let e = you_in(i as f32 * 0.01);
            assert!(e >= last && e <= 1.0, "{e}");
            last = e;
        }
        assert!(you_in(0.034) > 0.25, "a tenth of its time in, a quarter of the way: {}", you_in(0.034));
        assert_eq!(you_in(YOU_IN), 1.0);
        // the ring waits 120 ms, then comes in on the ease-out over 260
        assert_eq!(ring_in(0.1), 0.0);
        assert!(ring_in(0.12 + 0.065) > 0.5, "{}", ring_in(0.185));
        assert_eq!(ring_in(0.38), 1.0);
        // the key: 0.8, past its size to 1.08, and back to 1
        assert!((key_pop(0.0) - 0.8).abs() < 1e-4);
        let most = (0..240).map(|ms| key_pop(ms as f32 / 1000.0)).fold(0.0, f32::max);
        assert!((most - 1.08).abs() < 0.005, "{most}");
        assert_eq!(key_pop(KEY_POP), 1.0);
    }

    #[test]
    fn a_scaled_part_lands_round_its_anchor() {
        let mut src = Canvas::new(100, 100);
        src.fill(src.bounds(), 0xff00_0000);
        src.fill(Rect::new(20, 20, 60, 60), 0xffff_ffff);
        let mut dst = Canvas::new(100, 100);
        dst.fill(dst.bounds(), 0xff00_0000);
        scaled(&mut dst, &src, &[(Rect::new(20, 20, 60, 60), 0.0)], (20.0, 20.0), 0.5, 1.0);
        assert_eq!(dst.get(30, 30), 0xffff_ffff);
        assert_eq!(dst.get(45, 45), 0xff00_0000);
        let mut low = Canvas::new(10, 10);
        let mut high = Canvas::new(10, 10);
        high.fill(Rect::new(0, 0, 10, 1), 0xffff_ffff);
        lowered(&mut low, &high, 0, 4);
        assert_eq!(low.get(5, 4), 0xffff_ffff);
        assert_ne!(low.get(5, 3), 0xffff_ffff);
    }
}
