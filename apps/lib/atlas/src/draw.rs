//! What the map draws with and the shared look does not have: discs and figures that fade,
//! filled shapes with soft edges, and print that lies on the ground (with a halo in the
//! land's tone, at any angle, at any opacity). Positions are logical pixels and are not
//! rounded: on the map nothing snaps to whole pixels but upright print.
use std::cell::RefCell;
use std::collections::HashMap;
use violet::faceplate::{self as fp, Style, Typography};
use violet::{Canvas, Color, Rect};

const S: f32 = fp::SCALE;
/// A figure in lines is so many of its pitches across: 18 pt in a marker.
const FIGURE: f32 = 10.6;

/// A style as a canvas sets it: no tracking.
pub fn plain(style: Style) -> Style {
    Style { tracking_em: 0.0, ..style }
}

/// A style with the tracking it inherits from the screen's own text (label), which is what
/// the reference measures for captions and for print inside a drawing.
pub fn inherited(style: Style) -> Style {
    let label = fp::t().label;
    Style { tracking_em: label.tracking_em * label.size / style.size, ..style }
}

/// A line of print centred on a point.
pub fn centred(cv: &mut Canvas, f: &Typography, style: Style, text: &str, x: f32, y: f32, colour: Color) {
    f.label(cv, style, text, x - f.width(style, text) / 2.0, y - style.line / 2.0, colour)
}

/// Two tones mixed as the reference mixes them: each channel rounded to the nearest whole
/// (the shared `mix` counts in 256ths and can be one step off, which shows in a flat area).
pub fn mixed(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let channel = |shift: u32| {
        let (from, to) = ((a >> shift & 0xff) as f32, (b >> shift & 0xff) as f32);
        ((from + (to - from) * t).round() as u32) << shift
    };
    0xff00_0000 | channel(16) | channel(8) | channel(0)
}

/// A disc, anywhere: its middle is not moved to whole pixels.
pub fn disc(cv: &mut Canvas, x: f32, y: f32, r: f32, colour: Color, alpha: f32) {
    union(cv, &[(x, y)], r, colour, alpha);
}

/// Several discs of one radius as one shape, one fill: where they overlap nothing doubles.
pub fn union(cv: &mut Canvas, at: &[(f32, f32)], r: f32, colour: Color, alpha: f32) {
    if at.is_empty() || alpha <= 0.0 || r <= 0.0 {
        return;
    }
    let r = r * S;
    let points: Vec<(f32, f32)> = at.iter().map(|p| (p.0 * S, p.1 * S)).collect();
    let low = |pick: fn(&(f32, f32)) -> f32| points.iter().map(pick).fold(f32::INFINITY, f32::min);
    let high = |pick: fn(&(f32, f32)) -> f32| points.iter().map(pick).fold(f32::NEG_INFINITY, f32::max);
    let area = Rect::new((low(|p| p.0) - r - 1.0).floor() as i32, (low(|p| p.1) - r - 1.0).floor() as i32, (high(|p| p.0) + r + 2.0).ceil() as i32, (high(|p| p.1) + r + 2.0).ceil() as i32)
        .intersect(cv.clip());
    for py in area.y0..area.y1 {
        for px in area.x0..area.x1 {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            let nearest = points.iter().map(|p| (fx - p.0).hypot(fy - p.1)).fold(f32::INFINITY, f32::min);
            // (a pixel the edge only grazes counts as covered, as a browser's canvas has it)
            let cover = (0.5 - (nearest - r)).clamp(0.0, 1.0);
            let cover = if cover > 0.99 { 1.0 } else { cover };
            if cover > 0.0 {
                cv.blend(px, py, colour, cover * alpha.min(1.0));
            }
        }
    }
}

/// The figure of a point: the system's small icon in lines, its middle at (cx, cy) (27 December, the owner:
/// "we won't have these dotted icons, so never use them"). Where a look's icons are dots (os/figures.js):
/// the system's 9 by 9 glyph with its grid centred there, each dot a disc of 0.36 of the pitch. The shared `fp::figure` centres what is
/// lit instead, which sets half the figures half a dot from where the reference has them,
/// and it cannot fade; this one is used on the map and in the tray alike.
pub fn figure(cv: &mut Canvas, name: &str, cx: f32, cy: f32, pitch: f32, colour: Color, alpha: f32) {
    if fp::look().settings.is("icons", "line") {
        // (while it comes it is as far from the tone of its disc as that is there)
        let (side, under) = (pitch * FIGURE, cv.get((cx * S) as i32, (cy * S) as i32));
        if alpha > 0.02 {
            fp::drawing(cv, fp::lines(name), cx - side / 2.0, cy - side / 2.0, side, fp::tokens::size::STROKE_ICON, violet::mix(under, colour, alpha.min(1.0)));
        }
        return;
    }
    let Some(rows) = fp::art::symbol(name) else { return };
    let r = pitch * fp::art::DOT_ROUND / 2.0;
    for (row, mask) in rows.iter().enumerate() {
        for col in 0..9 {
            if mask >> col & 1 == 1 {
                disc(cv, cx + (col as f32 - 4.0) * pitch, cy + (row as f32 - 4.0) * pitch, r, colour, alpha);
            }
        }
    }
}

fn segment(cv: &mut Canvas, a: (f32, f32), b: (f32, f32), width: f32, colour: Color) {
    line(cv, (a.0 * S, a.1 * S), (b.0 * S, b.1 * S), width * S, colour)
}

/// A segment with round ends in device pixels: the canvas's own `line`, pixel for pixel, but
/// each row is looked at only where the segment can reach it, not across the whole box a
/// long slanting segment stands in (the map's roads, shores and outlines are mostly such).
pub fn line(cv: &mut Canvas, a: (f32, f32), b: (f32, f32), width: f32, colour: Color) {
    let (x0, y0, x1, y1) = (a.0, a.1, b.0, b.1);
    let area = Rect::new((x0.min(x1) - width) as i32, (y0.min(y1) - width) as i32, (x0.max(x1) + width) as i32 + 1, (y0.max(y1) + width) as i32 + 1).intersect(cv.clip());
    if area.is_empty() {
        return;
    }
    let (dx, dy) = (x1 - x0, y1 - y0);
    let l2 = dx * dx + dy * dy;
    // every pixel that is covered at all lies within this of the segment's line
    let reach = width / 2.0 + 1.0;
    for y in area.y0..area.y1 {
        let py = y as f32 + 0.5;
        let (from, to) = crossing(a, b, reach, py, area.x0, area.x1);
        for x in from..to {
            let px = x as f32 + 0.5;
            let t = if l2 > 0.0 { (((px - x0) * dx + (py - y0) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            let d = (px - x0 - t * dx).hypot(py - y0 - t * dy) - width / 2.0;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover > 0.0 {
                cv.blend(x, y, colour, cover);
            }
        }
    }
}

/// The pixels of a row (centres at `py`, from `x0` to before `x1`) that may lie within `reach`
/// of the segment a–b: where the band of that width about its line crosses the row. (A
/// segment's box holds far more than it reaches when it runs slanting.)
pub fn crossing(a: (f32, f32), b: (f32, f32), reach: f32, py: f32, x0: i32, x1: i32) -> (i32, i32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy);
    if length == 0.0 || dy.abs() <= 1e-3 || dx.abs() <= 1e-6 * length {
        return (x0, x1);
    }
    let (nx, ny) = (-dy / length, dx / length);
    let (p, q) = ((-reach - ny * (py - a.1)) / nx, (reach - ny * (py - a.1)) / nx);
    let (lo, hi) = (a.0 + p.min(q), a.0 + p.max(q));
    (x0.max((lo - 0.5).floor() as i32), x1.min((hi - 0.5).ceil() as i32 + 1))
}

/// A line through points, round at its ends and joints, dashed if asked (on, off).
pub fn stroke(cv: &mut Canvas, points: &[(f32, f32)], width: f32, colour: Color, dash: Option<(f32, f32)>) {
    let clip = cv.clip();
    let (x0, y0, x1, y1) = (clip.x0 as f32 / S - width, clip.y0 as f32 / S - width, clip.x1 as f32 / S + width, clip.y1 as f32 / S + width);
    let mut phase = 0.0;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        let outside = a.0.max(b.0) < x0 || a.0.min(b.0) > x1 || a.1.max(b.1) < y0 || a.1.min(b.1) > y1;
        let Some((on, off)) = dash else {
            if !outside {
                segment(cv, a, b, width, colour);
            }
            continue;
        };
        if length == 0.0 {
            continue;
        }
        if outside {
            phase = (phase + length) % (on + off);
            continue;
        }
        let mut at = 0.0;
        while at < length {
            let step = (if phase < on { on - phase } else { on + off - phase }).min(length - at);
            if step <= 0.0 {
                phase = 0.0;
                continue;
            }
            if phase < on {
                let point = |d: f32| (a.0 + dx * d / length, a.1 + dy * d / length);
                segment(cv, point(at), point(at + step), width, colour);
            }
            at += step;
            phase = (phase + step) % (on + off);
        }
    }
}

/// Filled shapes with soft edges: rings are laid into it, then filled in one go, so what
/// lies on one another does not double. Device pixels; an exact-area coverage buffer.
pub struct Mask {
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    stride: usize,
    acc: Vec<f32>,
    rows: (usize, usize),
}

impl Mask {
    pub fn new(area: Rect) -> Self {
        let (w, h) = (area.width().max(0) as usize, area.height().max(0) as usize);
        Self { x0: area.x0, y0: area.y0, w, h, stride: w + 2, acc: vec![0.0; (w + 2) * h], rows: (h, 0) }
    }

    /// A closed ring, in device pixels. Which way round it runs does not matter.
    pub fn ring(&mut self, points: &[(f32, f32)]) {
        if points.len() < 3 {
            return;
        }
        let mut twice = 0.0f64;
        let mut a = points[points.len() - 1];
        for &b in points {
            twice += f64::from(a.0) * f64::from(b.1) - f64::from(b.0) * f64::from(a.1);
            a = b;
        }
        let mut a = points[points.len() - 1];
        for &b in points {
            if twice < 0.0 {
                self.edge(b, a);
            } else {
                self.edge(a, b);
            }
            a = b;
        }
    }

    fn edge(&mut self, a: (f32, f32), b: (f32, f32)) {
        let (ax, ay) = (a.0 - self.x0 as f32, a.1 - self.y0 as f32);
        let (bx, by) = (b.0 - self.x0 as f32, b.1 - self.y0 as f32);
        if ay == by {
            return;
        }
        let (dir, (mut x0, mut y0), (mut x1, mut y1)) = if ay < by { (1.0, (ax, ay), (bx, by)) } else { (-1.0, (bx, by), (ax, ay)) };
        let h = self.h as f32;
        if y1 <= 0.0 || y0 >= h {
            return;
        }
        let slope = (x1 - x0) / (y1 - y0);
        if y0 < 0.0 {
            x0 -= y0 * slope;
            y0 = 0.0;
        }
        if y1 > h {
            x1 -= (y1 - h) * slope;
            y1 = h;
        }
        self.span(x0, y0, x1, y1, dir);
    }

    /// A piece that runs down the area's rows: what lies left of the area still turns the
    /// winding (it is laid on the left edge), what lies right of it is never reached.
    fn span(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, dir: f32) {
        let w = self.w as f32;
        if x0 <= 0.0 && x1 <= 0.0 {
            return self.line(0.0, y0, 0.0, y1, dir);
        }
        if x0 >= w && x1 >= w {
            return;
        }
        if (x0 < 0.0) != (x1 < 0.0) {
            let ym = y0 + (y1 - y0) * (0.0 - x0) / (x1 - x0);
            if x0 < 0.0 {
                self.line(0.0, y0, 0.0, ym, dir);
                self.span(0.0, ym, x1, y1, dir);
            } else {
                self.span(x0, y0, 0.0, ym, dir);
                self.line(0.0, ym, 0.0, y1, dir);
            }
            return;
        }
        if (x0 > w) != (x1 > w) {
            let ym = y0 + (y1 - y0) * (w - x0) / (x1 - x0);
            if x0 > w {
                self.span(w, ym, x1, y1, dir);
            } else {
                self.span(x0, y0, w, ym, dir);
            }
            return;
        }
        self.line(x0, y0, x1, y1, dir);
    }

    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, dir: f32) {
        if !(y1 > y0) {
            return;
        }
        let w = self.w as f32;
        let dxdy = (x1 - x0) / (y1 - y0);
        let mut x = x0.clamp(0.0, w);
        let first = (y0.max(0.0) as usize).min(self.h);
        let last = (y1.ceil().max(0.0) as usize).min(self.h);
        self.rows = (self.rows.0.min(first), self.rows.1.max(last));
        for y in first..last {
            let row = y * self.stride;
            let dy = ((y + 1) as f32).min(y1) - (y as f32).max(y0);
            let next = (x + dxdy * dy).clamp(0.0, w);
            let d = dy * dir;
            let (xa, xb) = if x < next { (x, next) } else { (next, x) };
            let (floor, ceil) = (xa.floor(), xb.ceil());
            let (ia, ib) = (floor as usize, ceil as usize);
            if ib <= ia + 1 {
                let middle = 0.5 * (x + next) - floor;
                self.acc[row + ia] += d - d * middle;
                self.acc[row + ia + 1] += d * middle;
            } else {
                let s = 1.0 / (xb - xa);
                let fa = xa - floor;
                let a0 = 0.5 * s * (1.0 - fa) * (1.0 - fa);
                let fb = xb - ceil + 1.0;
                let am = 0.5 * s * fb * fb;
                self.acc[row + ia] += d * a0;
                if ib == ia + 2 {
                    self.acc[row + ia + 1] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - fa);
                    self.acc[row + ia + 1] += d * (a1 - a0);
                    for i in ia + 2..ib - 1 {
                        self.acc[row + i] += d * s;
                    }
                    let a2 = a1 + (ib - ia - 3) as f32 * s;
                    self.acc[row + ib - 1] += d * (1.0 - a2 - am);
                }
                self.acc[row + ib] += d * am;
            }
            x = next;
        }
    }

    /// Hand every pixel that was laid in to `at` with how much of it is covered (device
    /// pixels, 0 … 1), and forget it: for what is drawn with the shapes as its window.
    pub fn each(&mut self, mut at: impl FnMut(i32, i32, f32)) {
        for y in self.rows.0..self.rows.1.min(self.h) {
            let row = y * self.stride;
            let py = self.y0 + y as i32;
            let mut sum = 0.0f32;
            for x in 0..self.w {
                sum += self.acc[row + x];
                let cover = sum.abs().min(1.0);
                if cover > 0.004 {
                    at(self.x0 + x as i32, py, if cover >= 0.998 { 1.0 } else { cover });
                }
            }
            self.acc[row..row + self.stride].fill(0.0);
        }
        self.rows = (self.h, 0);
    }

    /// Fill what was laid in, and forget it.
    pub fn fill(&mut self, cv: &mut Canvas, colour: Color, alpha: f32) {
        for y in self.rows.0..self.rows.1.min(self.h) {
            let row = y * self.stride;
            let py = self.y0 + y as i32;
            let mut sum = 0.0f32;
            let mut run: Option<usize> = None;
            for x in 0..self.w {
                sum += self.acc[row + x];
                let cover = sum.abs().min(1.0) * alpha;
                if cover >= 0.998 {
                    run.get_or_insert(x);
                    continue;
                }
                if let Some(from) = run.take() {
                    cv.fill(Rect::new(self.x0 + from as i32, py, self.x0 + x as i32, py + 1), colour);
                }
                if cover > 0.004 {
                    cv.blend(self.x0 + x as i32, py, colour, cover);
                }
            }
            if let Some(from) = run {
                cv.fill(Rect::new(self.x0 + from as i32, py, self.x0 + self.w as i32, py + 1), colour);
            }
            self.acc[row..row + self.stride].fill(0.0);
        }
        self.rows = (self.h, 0);
    }
}

/// A line of print kept as coverage, so it can be set at any place, angle and opacity, with
/// a halo round it (the canvas of the reference strokes its print 3 px wide in the land's
/// tone before it fills it).
pub struct Stamp {
    w: usize,
    h: usize,
    print: Vec<u8>,
    halo: Vec<u8>,
    /// From the stamp's middle down to the baseline, in logical pixels.
    pub base: f32,
    /// The width of the print itself, in logical pixels.
    pub width: f32,
}

/// The halo: every point within 1.5 logical pixels of the print.
const HALO: f32 = 1.5;
const PAD: usize = 4;

impl Stamp {
    fn of(f: &Typography, style: Style, text: &str) -> Self {
        let width = f.width(style, text);
        let (w, h) = ((width * S).ceil() as usize + 2 * PAD, (style.line * S).ceil() as usize + 2 * PAD);
        // the print stands in the middle of its stamp
        let (left, top) = ((w as f32 / S - width) / 2.0, (h as f32 / S - style.line) / 2.0);
        let cover = |text: &str| {
            let mut scratch = Canvas::new(w, h);
            f.label(&mut scratch, style, text, left, top, 0xffff_ffff);
            (0..w * h).map(|i| (scratch.px[i] & 0xff) as u8).collect::<Vec<u8>>()
        };
        let print = cover(text);
        // the baseline: where a letter that stands on it ends
        let flat = cover("H");
        let foot = (0..h).rev().find(|&y| (0..w).any(|x| flat[y * w + x] > 96)).map_or(h as f32 / 2.0, |y| y as f32 + 1.0);
        let reach = (HALO * S).ceil() as i32;
        let mut halo = vec![0u8; w * h];
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let mut most = 0.0f32;
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let (qx, qy) = (x + dx, y + dy);
                        if qx < 0 || qy < 0 || qx >= w as i32 || qy >= h as i32 {
                            continue;
                        }
                        let ink = print[qy as usize * w + qx as usize];
                        if ink == 0 {
                            continue;
                        }
                        let near = (HALO * S + 0.5 - ((dx * dx + dy * dy) as f32).sqrt()).clamp(0.0, 1.0);
                        most = most.max(f32::from(ink) * near);
                    }
                }
                halo[y as usize * w + x as usize] = most as u8;
            }
        }
        Self { w, h, print, halo, base: (foot - h as f32 / 2.0) / S, width }
    }

    fn sample(mask: &[u8], w: usize, h: usize, x: f32, y: f32) -> f32 {
        // (x, y) is a point of the stamp in device pixels; pixel i covers i .. i + 1
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (ix, iy) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - ix, fy - iy);
        let at = |cx: i32, cy: i32| if cx < 0 || cy < 0 || cx >= w as i32 || cy >= h as i32 { 0.0 } else { f32::from(mask[cy as usize * w + cx as usize]) };
        let (ix, iy) = (ix as i32, iy as i32);
        ((at(ix, iy) * (1.0 - tx) + at(ix + 1, iy) * tx) * (1.0 - ty) + (at(ix, iy + 1) * (1.0 - tx) + at(ix + 1, iy + 1) * tx) * ty) / 255.0
    }

    /// Set the print with its middle at (x, y), turned by `angle` (radians, clockwise on the
    /// screen). Upright print is set on whole device pixels so it stays sharp.
    #[allow(clippy::too_many_arguments)]
    pub fn set(&self, cv: &mut Canvas, x: f32, y: f32, angle: f32, colour: Color, halo: Option<Color>, alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        let (hw, hh) = (self.w as f32 / 2.0, self.h as f32 / 2.0);
        let upright = angle.abs() < 1e-4;
        let (cx, cy) = if upright { ((x * S - hw).round() + hw, (y * S - hh).round() + hh) } else { (x * S, y * S) };
        let (sin, cos) = angle.sin_cos();
        let reach = (hw * cos.abs() + hh * sin.abs(), hw * sin.abs() + hh * cos.abs());
        let area = Rect::new((cx - reach.0).floor() as i32, (cy - reach.1).floor() as i32, (cx + reach.0).ceil() as i32, (cy + reach.1).ceil() as i32).intersect(cv.clip());
        for py in area.y0..area.y1 {
            for px in area.x0..area.x1 {
                let (dx, dy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
                // back into the stamp: turn by −angle
                let (sx, sy) = (dx * cos + dy * sin + hw, -dx * sin + dy * cos + hh);
                if sx < -1.0 || sy < -1.0 || sx > self.w as f32 + 1.0 || sy > self.h as f32 + 1.0 {
                    continue;
                }
                if let Some(tone) = halo {
                    let cover = Self::sample(&self.halo, self.w, self.h, sx, sy);
                    if cover > 0.0 {
                        cv.blend(px, py, tone, cover * alpha);
                    }
                }
                let cover = Self::sample(&self.print, self.w, self.h, sx, sy);
                if cover > 0.0 {
                    cv.blend(px, py, colour, cover * alpha);
                }
            }
        }
    }
}

thread_local! {
    static STAMPS: RefCell<HashMap<(String, u32, u16, bool), std::rc::Rc<Stamp>>> = RefCell::new(HashMap::new());
}

/// The stamp of a line of print in a style; kept, since a map sets the same names frame after frame.
pub fn stamp(f: &Typography, style: Style, text: &str) -> std::rc::Rc<Stamp> {
    let key = (text.to_string(), (style.size * 64.0) as u32, style.weight, style.mono);
    STAMPS.with(|all| {
        let mut all = all.borrow_mut();
        if all.len() > 400 {
            all.clear();
        }
        all.entry(key).or_insert_with(|| std::rc::Rc::new(Stamp::of(f, plain(style), text))).clone()
    })
}

/// Print on the map: its middle at (x, y), a halo in `ground` round it.
#[allow(clippy::too_many_arguments)]
pub fn print(cv: &mut Canvas, f: &Typography, style: Style, text: &str, x: f32, y: f32, angle: f32, colour: Color, ground: Option<Color>, alpha: f32) {
    stamp(f, style, text).set(cv, x, y, angle, colour, ground, alpha)
}

/// Print on the map by its left end and its baseline (the scale, the credit).
#[allow(clippy::too_many_arguments)]
pub fn print_from(cv: &mut Canvas, f: &Typography, style: Style, text: &str, left: f32, baseline: f32, colour: Color, right_aligned: bool) {
    let stamp = stamp(f, style, text);
    let x = if right_aligned { left - stamp.width / 2.0 } else { left + stamp.width / 2.0 };
    stamp.set(cv, x, baseline - stamp.base, 0.0, colour, None, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the map nothing is made of dots: what stands in a marker is the small icon's own lines.
    #[test]
    fn a_figure_on_the_map_is_drawn_in_lines() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("icons", "line")]));
        for name in ["tap", "pill", "tooth", "shield", "flame", "tree", "drop", "train", "peak", "book", "home", "plus"] {
            let (mut is, mut own) = (Canvas::new(80, 80), Canvas::new(80, 80));
            figure(&mut is, name, 20.0, 20.0, 1.7, 0xffff_ffff, 1.0);
            let side = 1.7 * FIGURE;
            fp::drawing(&mut own, fp::lines(name), 20.0 - side / 2.0, 20.0 - side / 2.0, side, 1.5, 0xffff_ffff);
            assert!(is.px[..] == own.px[..] && is.px.iter().filter(|p| **p & 0xff > 0x80).count() > 40, "{name}");
        }
        fp::look::wear(fp::look::Settings::default());
    }

    #[test]
    fn a_ring_is_filled_whichever_way_it_runs_and_what_overlaps_does_not_double() {
        let mut cv = Canvas::new(40, 40);
        let mut mask = Mask::new(Rect::new(0, 0, 40, 40));
        let square = [(10.0, 10.0), (30.0, 10.0), (30.0, 30.0), (10.0, 30.0)];
        let mut back = square;
        back.reverse();
        mask.ring(&square);
        mask.ring(&back);
        mask.fill(&mut cv, 0xffff_ffff, 0.5);
        // half white over black, once: not three quarters
        assert_eq!(cv.get(20, 20) & 0xff, 0x80);
        assert_eq!(cv.get(5, 20) & 0xff, 0);
        assert_eq!(cv.get(35, 20) & 0xff, 0);
        // the mask is empty again
        mask.fill(&mut cv, 0xffff_0000, 1.0);
        assert_eq!(cv.get(20, 20) & 0xff, 0x80);
    }

    #[test]
    fn a_shape_larger_than_the_area_fills_it_to_its_edges() {
        let mut cv = Canvas::new(20, 20);
        let mut mask = Mask::new(Rect::new(0, 0, 20, 20));
        mask.ring(&[(-500.0, -300.0), (700.0, -300.0), (700.0, 900.0), (-500.0, 900.0)]);
        mask.fill(&mut cv, 0xffff_ffff, 1.0);
        for (x, y) in [(0, 0), (19, 0), (0, 19), (19, 19), (10, 10)] {
            assert_eq!(cv.get(x, y), 0xffff_ffff, "{x},{y}");
        }
        // a slanted edge across the area: half of it is filled
        mask.ring(&[(-100.0, -100.0), (120.0, 120.0), (-100.0, 120.0)]);
        let mut cv = Canvas::new(20, 20);
        mask.fill(&mut cv, 0xffff_ffff, 1.0);
        assert_eq!(cv.get(2, 17), 0xffff_ffff);
        assert_eq!(cv.get(17, 2) & 0xff, 0);
        assert!((cv.get(10, 10) & 0xff).abs_diff(0x80) <= 2);
    }

    #[test]
    fn a_line_is_the_canvas_line_pixel_for_pixel() {
        for (a, b, w) in [((10.0, 12.0), (190.0, 140.0), 1.4), ((30.5, 100.0), (31.0, 10.0), 5.0), ((5.0, 50.0), (195.0, 50.3), 2.2), ((100.0, 100.0), (100.0, 100.0), 6.0), ((180.0, 20.0), (20.0, 170.0), 0.9)] {
            let (mut ours, mut theirs) = (Canvas::new(200, 200), Canvas::new(200, 200));
            line(&mut ours, a, b, w, 0xffff_ffff);
            theirs.line(a.0, a.1, b.0, b.1, w, 0xffff_ffff);
            assert!(ours.px[..] == theirs.px[..], "{a:?} {b:?} {w}");
        }
    }

    #[test]
    fn discs_that_overlap_are_one_shape() {
        let mut cv = Canvas::new(80, 40);
        union(&mut cv, &[(10.0, 10.0), (14.0, 10.0)], 5.0, 0xffff_ffff, 0.5);
        // where both circles lie: blended once
        assert_eq!(cv.get(24, 20) & 0xff, 0x80);
        assert_eq!(cv.get(70, 20) & 0xff, 0);
    }
}
