//! How Recorder's sheets and its menu come and go (round 27: everything that opens or closes by
//! itself moves on the one glide, `fp::spring::Glide`, x(t) = 1 − e^(−t / tau), tau
//! `glide::OPEN` opening and `glide::CLOSE` closing, never past its place).
//!
//! A sheet (src/components/sheet.js) rises from the bottom edge and goes back down; the scrim
//! clears with its place, not on a timer. A menu (src/components/menu.js `openAt`) scales from
//! `MENU_FROM` of its size to its size round the corner nearest its key, on the glide, while it
//! fades in over `duration::QUICK` on the standard easing; closed, it goes back the same way.
use std::time::Instant;
use violet::{
    faceplate::{self as fp, spring::Glide},
    Canvas, Rect,
};

/// A menu opens from this much of its size (dist/tokens.js `enter['scale-from']`; not among
/// the tokens the port imports).
pub const MENU_FROM: f32 = 0.92;

/// Motion is reduced (Settings › Sound and touch): everything is where it goes at once.
fn reduced() -> bool {
    fp::look().is("reduce", "on")
}

/// How far a sheet stands under its place, as a share of its way (1: gone under the bottom
/// edge, 0: at rest), and whether it is coming (opening) or going.
#[derive(Clone, Copy, Debug)]
pub struct Rise {
    glide: Glide,
    /// A finger holds it (it is open, wherever the finger has it).
    held: bool,
}

impl Default for Rise {
    fn default() -> Self {
        Rise { glide: Glide::at(1.0), held: false }
    }
}

impl Rise {
    /// Up from under the edge to its place.
    pub fn open(&mut self, now: Instant) {
        self.held = false;
        if reduced() {
            self.glide.set(0.0);
        } else {
            if !self.glide.moving() && self.glide.value <= 0.0 {
                self.glide.set(1.0);
            }
            self.glide.to(0.0, true, 0.0, now);
        }
    }

    /// Back down under the edge.
    pub fn close(&mut self, now: Instant) {
        self.held = false;
        if reduced() {
            self.glide.set(1.0);
        } else {
            self.glide.to(1.0, false, 0.0, now);
        }
    }

    /// Held by a finger at `share` of its way (sheet.js: it follows the finger one to one).
    pub fn hold(&mut self, share: f32) {
        self.held = true;
        self.glide.set(share);
    }

    /// Let go by a finger: back up to its place, or down under the edge, setting off at the
    /// hand's `speed` (shares of its way a second, downward positive).
    pub fn throw(&mut self, down: bool, speed: f32, now: Instant) {
        self.held = false;
        if reduced() {
            self.glide.set(if down { 1.0 } else { 0.0 });
        } else {
            self.glide.to(if down { 1.0 } else { 0.0 }, !down, speed, now);
        }
    }

    /// Where it is at `now`.
    pub fn advance(&mut self, now: Instant) -> f32 {
        self.glide.advance(now)
    }

    pub fn value(&self) -> f32 {
        self.glide.value
    }

    pub fn moving(&self) -> bool {
        self.glide.moving()
    }

    /// It is on its way up or at its place (not going down, not gone).
    pub fn opening(&self) -> bool {
        self.held || self.glide.target <= 0.0
    }

    /// It has gone down and come to rest.
    pub fn gone(&self) -> bool {
        !self.held && !self.glide.moving() && self.glide.value >= 1.0
    }
}

/// A menu's scale and fade.
#[derive(Clone, Copy, Debug)]
pub struct Pop {
    scale: Glide,
    open: bool,
    fade_from: f32,
    fade_at: Option<Instant>,
}

impl Default for Pop {
    fn default() -> Self {
        Pop { scale: Glide::at(MENU_FROM), open: false, fade_from: 0.0, fade_at: None }
    }
}

impl Pop {
    /// Open (true) or close, from where it is now.
    pub fn turn(&mut self, open: bool, now: Instant) {
        if self.open == open {
            return;
        }
        self.fade_from = self.opacity(now);
        self.open = open;
        if reduced() {
            self.scale.set(if open { 1.0 } else { MENU_FROM });
            self.fade_at = None;
            return;
        }
        if open && !self.scale.moving() && self.fade_from <= 0.0 {
            self.scale.set(MENU_FROM);
        }
        self.scale.to(if open { 1.0 } else { MENU_FROM }, open, 0.0, now);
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

    /// Bring it to `now`.
    pub fn advance(&mut self, now: Instant) {
        self.scale.advance(now);
        if self.fade_at.is_some_and(|at| now.saturating_duration_since(at).as_secs_f32() * 1000.0 >= fp::tokens::duration::QUICK) {
            self.fade_at = None;
        }
    }

    /// Its scale and opacity at `now`, or None when it is closed and at rest (not drawn).
    pub fn frame(&self, now: Instant) -> Option<(f32, f32)> {
        let alpha = self.opacity(now);
        (self.open || self.scale.moving() || alpha > 0.0).then_some((self.scale.value, alpha))
    }

    pub fn moving(&self) -> bool {
        self.scale.moving() || self.fade_at.is_some()
    }
}

/// How much of a pixel at (x, y) (device px) a rounded rectangle covers, softened over `soft`.
/// (The square root is taken only in the corners: along the sides and inside, the distance
/// to the edge is one subtraction; perf-6.)
fn covers(r: Rect, radius: f32, x: f32, y: f32, soft: f32) -> f32 {
    let (cx, cy) = ((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0);
    let (hw, hh) = (r.width() as f32 / 2.0, r.height() as f32 / 2.0);
    let radius = radius.min(hw).min(hh);
    let (qx, qy) = ((x - cx).abs() - (hw - radius), (y - cy).abs() - (hh - radius));
    let outside = if qx > 0.0 && qy > 0.0 { (qx * qx + qy * qy).sqrt() } else { qx.max(qy).max(0.0) + qx.max(qy).min(0.0) } - radius;
    (0.5 - outside / soft).clamp(0.0, 1.0)
}

/// Where the plate (device px) lands at `scale` round `anchor`: the pixels `scaled` touches.
pub fn scaled_area(plate: Rect, anchor: (f32, f32), scale: f32) -> Rect {
    if scale <= 0.0 {
        return Rect::new(0, 0, 0, 0);
    }
    let place = |x: i32, y: i32| (anchor.0 + (x as f32 - anchor.0) * scale, anchor.1 + (y as f32 - anchor.1) * scale);
    let (x0, y0) = place(plate.x0, plate.y0);
    let (x1, y1) = place(plate.x1, plate.y1);
    Rect::new(x0.floor() as i32, y0.floor() as i32, x1.ceil() as i32, y1.ceil() as i32)
}

/// Put what `src` holds inside `plate` (device px, corners of `radius` device px) onto `dst`
/// at `scale` round `anchor` (device px) and at `alpha`: a menu drawn at rest into `src`,
/// where its movement has it now. Only the pixels the scaled plate covers are touched.
/// Bilinear in fixed point (three packed blends a pixel; perf-6: per channel in floats it was
/// most of a menu frame).
pub fn scaled(dst: &mut Canvas, src: &Canvas, plate: Rect, radius: f32, anchor: (f32, f32), scale: f32, alpha: f32) {
    if alpha <= 0.0 || scale <= 0.0 || plate.is_empty() {
        return;
    }
    let area = scaled_area(plate, anchor, scale).intersect(dst.clip()).intersect(dst.bounds()).intersect(src.bounds());
    if area.is_empty() {
        return;
    }
    let mix = violet::canvas::mix_w;
    let soft = 1.0 / scale;
    // inside the plate's straight middle band (away from its rounded corners) a pixel is
    // covered whole as far as half a pixel (of the plate at rest) from its side
    let (cx, cy) = ((plate.x0 + plate.x1) as f32 / 2.0, (plate.y0 + plate.y1) as f32 / 2.0);
    let (hw, hh) = (plate.width() as f32 / 2.0, plate.height() as f32 / 2.0);
    let corner = radius.min(hw).min(hh);
    let (solid_x0, solid_x1) = (cx - hw + 0.5 * soft, cx + hw - 0.5 * soft);
    let whole = (alpha * 256.0).round() as u32;
    let (sw, dw) = (src.w, dst.w);
    let column = |ix: i32| ix.clamp(plate.x0, plate.x1 - 1) as usize;
    let inv = 1.0 / scale;
    let first_x = anchor.0 + (area.x0 as f32 + 0.5 - anchor.0) * inv;
    // (the left neighbour's column of the first pixel, and the step, in 16.16 fixed point)
    let (base, step) = (((first_x - 0.5) * 65536.0).floor() as i64, (inv * 65536.0).round() as i64);
    let (sp, dp): (&[u32], &mut [u32]) = (&src.px, &mut dst.px);
    let width = area.width() as usize;
    // every row samples the same columns: their two neighbours and weight, worked out once; a
    // row is then mixed between its two source rows first (once a column), and across after
    // (kept from one frame to the next: nothing allocated while the menu scales)
    thread_local! {
        static COLUMNS: std::cell::RefCell<(Vec<(u32, u32, u32)>, Vec<u32>)> = const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
    }
    COLUMNS.with_borrow_mut(|(cols, mixed)| {
        cols.clear();
        cols.extend((0..width).map(|n| {
            let fx = base + n as i64 * step;
            let (ix, tx) = ((fx >> 16) as i32, ((fx >> 8) & 0xff) as u32);
            (column(ix) as u32, column(ix + 1) as u32, tx)
        }));
        let (lo, hi) = (cols.first().map_or(0, |c| c.0) as usize, cols.last().map_or(0, |c| c.1) as usize);
        mixed.clear();
        mixed.resize(hi + 1, 0);
        for y in area.y0..area.y1 {
            // the row of the menu at rest that lands on this row's middle, and its two neighbours
            let sy = anchor.1 + (y as f32 + 0.5 - anchor.1) * inv;
            let fy = sy - 0.5;
            let iy = fy.floor();
            let ty = ((fy - iy) * 256.0) as u32;
            let (r0, r1) = ((iy as i32).clamp(plate.y0, plate.y1 - 1) as usize * sw, (iy as i32 + 1).clamp(plate.y0, plate.y1 - 1) as usize * sw);
            for c in lo..=hi {
                mixed[c] = mix(sp[r0 + c], sp[r1 + c], ty);
            }
            let middle = (sy - cy).abs() <= hh - corner.max(0.5 * soft);
            let row = &mut dp[y as usize * dw + area.x0 as usize..y as usize * dw + area.x1 as usize];
            // the columns whose point of the menu lies in its solid middle (covered whole)
            let (solid_from, solid_to) = if middle {
                (((solid_x0 - first_x) / inv).ceil().max(0.0) as usize, (((solid_x1 - first_x) / inv).floor() + 1.0).clamp(0.0, row.len() as f32) as usize)
            } else {
                (0, 0)
            };
            for (n, (d, &(c0, c1, tx))) in row.iter_mut().zip(cols.iter()).enumerate() {
                let cover = if n >= solid_from && n < solid_to { 1.0 } else { covers(plate, radius, first_x + n as f32 * inv, sy, soft) };
                if cover <= 0.0 {
                    continue;
                }
                let colour = mix(mixed[c0 as usize], mixed[c1 as usize], tx);
                let w = if cover >= 1.0 { whole } else { (cover * alpha * 256.0) as u32 };
                *d = if w >= 256 { colour | 0xff00_0000 } else { mix(*d, colour, w) };
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_sheet_rises_and_goes_on_the_glide_and_never_passes_its_place() {
        let t0 = Instant::now();
        let mut r = Rise::default();
        assert!(r.gone());
        r.open(t0);
        // opening, from rest: under a tenth of the way at the first frame (16 ms), nine tenths
        // or more after one response (0.35 s), at rest within two
        let (open, close) = (fp::spring::GLIDE_OPEN, fp::spring::GLIDE_CLOSE);
        assert!(r.advance(t0 + Duration::from_millis(16)) > 0.9);
        assert!(r.advance(t0 + Duration::from_secs_f32(open)) <= 0.1);
        let (mut least, mut last) = (f32::MAX, 1.0);
        for ms in (0..(2000.0 * open) as u64).step_by(8) {
            let v = r.advance(t0 + Duration::from_millis(ms));
            assert!(v <= last, "{v} after {last}");
            least = least.min(v);
            last = v;
        }
        assert!(least >= 0.0 && !r.moving() && r.value() == 0.0);
        // closing the same way on its own response (0.32 s), then gone
        let t1 = Instant::now();
        r.close(t1);
        assert!(r.advance(t1 + Duration::from_millis(16)) < 0.1);
        assert!(r.advance(t1 + Duration::from_secs_f32(close)) >= 0.9);
        assert!(r.advance(t1 + Duration::from_secs_f32(2.0 * close)) <= 1.0 && r.gone());
    }

    #[test]
    fn a_menu_scales_and_fades_in_and_out() {
        let t0 = Instant::now();
        let mut p = Pop::default();
        assert_eq!(p.frame(t0), None, "closed and at rest it is not drawn");
        p.turn(true, t0);
        p.advance(t0);
        let (s, a) = p.frame(t0).unwrap();
        assert!((s - MENU_FROM).abs() < 1e-3 && a < 0.01, "it begins small and clear");
        let later = t0 + Duration::from_secs(2);
        p.advance(later);
        assert_eq!(p.frame(later), Some((1.0, 1.0)));
        assert!(!p.moving());
        p.turn(false, later);
        let gone = later + Duration::from_secs(2);
        p.advance(gone);
        assert_eq!(p.frame(gone), None);
    }

    #[test]
    fn a_scaled_menu_stays_inside_its_scaled_plate() {
        let mut src = Canvas::new(100, 100);
        let plate = Rect::new(20, 20, 80, 80);
        src.fill(plate, 0xff11_2233);
        let mut dst = Canvas::new(100, 100);
        dst.fill(dst.bounds(), 0xffff_ffff);
        // round its foot right corner, half its size
        scaled(&mut dst, &src, plate, 0.0, (80.0, 80.0), 0.5, 1.0);
        assert_eq!(dst.get(70, 70), 0xff11_2233);
        assert_eq!(dst.get(30, 30), 0xffff_ffff, "nothing outside the scaled plate");
    }
}
