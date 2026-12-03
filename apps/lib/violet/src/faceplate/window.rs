//! The soft edge of a window (Round 23: `fp-screen window`, its part `soft` in os/os.css,
//! `interactions.windowEdge`).
//!
//! In an application the list scrolls in a round window under its pinned head. Once it has
//! been scrolled, what passes the top edge of the window goes out of focus and thins away:
//!
//! - the list itself is masked, nothing at the very edge and whole from 16 down
//!   (`linear-gradient(rgba(0,0,0, 1 − s) 0, #000 16px)`): where it is thin the ground shows;
//! - over the top 24 lie four layers of blur (1, 2, 4, 8), each solid from the top to a share
//!   of the height and gone a little further down; nothing is laid over the blur;
//! - all of it comes in with `s = clamp(scrollTop / 24, 0, 1)` and is gone at the start.
//!
//! As in `soft.rs` (Home's edge) one blur does the four layers: at a row the layers that reach
//! it add their spread (variances add when blurs are stacked), so each row is blurred by its
//! own amount. The blur reads what the layers would see, the window's own top (the backdrop is
//! clipped to the box that blurs it), at half the resolution: down the columns by a Gaussian of
//! the row's spread, along the row by two box passes of a fractional radius. At most 24 by 336
//! logical pixels: a fraction of a millisecond on the handset (see the bench below).
use super::interactions::window_edge as edge;
use super::{g, px, SCALE};
use crate::{Canvas, Rect};

/// How far the edge has come in when the list has scrolled `scroll` (logical px).
pub fn amount(scroll: f32) -> f32 {
    if scroll.is_finite() { (scroll / edge::APPEARS).clamp(0.0, 1.0) } else { 0.0 }
}

/// How much of the list shows `y` logical px under the window's top (the mask), the edge in
/// by `amount`.
pub fn shown(y: f32, amount: f32) -> f32 {
    let a = amount.clamp(0.0, 1.0);
    ((1.0 - a) + a * (y / edge::THIN)).clamp(0.0, 1.0)
}

/// The spread (logical px) the four layers give the row at `t` of the edge's height.
pub fn sigma(t: f32) -> f32 {
    let mut v = 0.0;
    for l in edge::LAYERS.iter() {
        let a = if t <= l.solid_to {
            1.0
        } else if t >= l.gone_at {
            0.0
        } else {
            1.0 - (t - l.solid_to) / (l.gone_at - l.solid_to)
        };
        v += a * l.blur * l.blur;
    }
    v.sqrt()
}

/// Buffers kept from frame to frame, and the weights down the columns (they depend only on
/// how many rows the edge has).
#[derive(Default)]
pub struct Edge {
    planes: [Vec<f32>; 3],
    tmp: Vec<f32>,
    /// For each half-resolution row: the rows it reads and their weights.
    down: Vec<Vec<(usize, f32)>>,
    /// Each half-resolution row's radius along the row (two box passes).
    across: Vec<f32>,
}

impl Edge {
    pub fn new() -> Self {
        Edge::default()
    }

    fn weights(&mut self, hh: usize) {
        if self.down.len() == hh {
            return;
        }
        self.down = (0..hh)
            .map(|j| {
                let s = sigma((j as f32 + 0.5) / hh as f32);
                if s < 0.05 {
                    return vec![(j, 1.0)];
                }
                // a Gaussian of the row's spread, its ends held at the window's (the backdrop
                // is the box's own: beyond it there is nothing to read)
                let reach = (3.0 * s).ceil() as i32;
                let mut w = vec![0.0f32; hh];
                for d in -reach..=reach {
                    let k = (j as i32 + d).clamp(0, hh as i32 - 1) as usize;
                    w[k] += (-(d * d) as f32 / (2.0 * s * s)).exp();
                }
                let total: f32 = w.iter().sum();
                w.iter().enumerate().filter(|(_, v)| **v > 1e-4 * total).map(|(k, v)| (k, v / total)).collect()
            })
            .collect();
        // two box passes of width 2r + 1 have a variance of ((2r + 1)² − 1) / 6
        self.across = (0..hh)
            .map(|j| {
                let s = sigma((j as f32 + 0.5) / hh as f32);
                ((6.0 * s * s + 1.0).sqrt() - 1.0) / 2.0
            })
            .collect();
    }

    /// Make the top of a window soft: the window's left edge `x`, top `y`, width `w` and
    /// height `h` in logical px, its list scrolled `scroll`. Draws only inside the canvas's
    /// clip; nothing at all while the list is at its start.
    pub fn apply(&mut self, cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, scroll: f32) {
        let a = amount(scroll);
        if a <= 0.0 {
            return;
        }
        let region = Rect::new(px(x), px(y), px(x + w), px(y + edge::HEIGHT.min(h))).intersect(cv.bounds());
        let write = region.intersect(cv.clip());
        if write.is_empty() || region.width() < 2 || region.height() < 2 {
            return;
        }
        let stride = cv.w;
        let (x0, y0) = (region.x0 as usize, region.y0 as usize);
        let (rw, rh) = (region.width() as usize, region.height() as usize);
        let ground = g().chassis;
        // the full height of the edge in device rows, whatever part of it is on the canvas
        let rows = px(edge::HEIGHT.min(h)).max(1) as usize;
        let top = (region.y0 - px(y)).max(0) as usize;

        // 1. the mask: the list thins to the ground toward the top edge
        let thin = px(edge::THIN) as usize;
        for r in 0..rh.min(thin.saturating_sub(top)) {
            let shown = shown((top + r) as f32 / SCALE + 0.5 / SCALE, a);
            if shown >= 1.0 {
                continue;
            }
            let wgt = (shown * 256.0) as u32;
            let dy = y0 + r;
            if (dy as i32) < write.y0 || (dy as i32) >= write.y1 {
                continue;
            }
            let line = dy * stride;
            for dx in write.x0 as usize..write.x1 as usize {
                let p = cv.px[line + dx];
                cv.px[line + dx] = crate::canvas::mix_w(ground, p, wgt);
            }
        }

        // 2. the blur, at half the resolution (a logical pixel is the mean of its device pixels)
        let half = (SCALE as usize).max(1);
        let (hw, hh) = ((rw / half).max(1), (rh / half).max(1));
        self.weights(hh);
        for p in self.planes.iter_mut() {
            p.clear();
            p.resize(hw * hh, 0.0);
        }
        let norm = 1.0 / (half * half) as f32;
        for j in 0..hh {
            for i in 0..hw {
                let mut acc = [0u32; 3];
                for dy in 0..half {
                    let row = (y0 + (j * half + dy).min(rh - 1)) * stride + x0;
                    for dx in 0..half {
                        let p = cv.px[row + (i * half + dx).min(rw - 1)];
                        acc[0] += (p >> 16) & 0xff;
                        acc[1] += (p >> 8) & 0xff;
                        acc[2] += p & 0xff;
                    }
                }
                for c in 0..3 {
                    self.planes[c][j * hw + i] = acc[c] as f32 * norm;
                }
            }
        }
        let Edge { planes, tmp, down, across } = self;
        tmp.resize(hw * hh, 0.0);
        for plane in planes.iter_mut() {
            // down the columns, every row by its own spread
            for (j, taps) in down.iter().enumerate() {
                let out = &mut tmp[j * hw..j * hw + hw];
                out.iter_mut().for_each(|v| *v = 0.0);
                for &(k, wk) in taps {
                    let src = &plane[k * hw..k * hw + hw];
                    for (o, s) in out.iter_mut().zip(src) {
                        *o += wk * s;
                    }
                }
            }
            // then along each row, twice
            for j in 0..hh {
                let row = j * hw;
                box_pass(&tmp[row..row + hw], &mut plane[row..row + hw], across[j]);
                box_pass(&plane[row..row + hw], &mut tmp[row..row + hw], across[j]);
            }
            core::mem::swap(plane, tmp);
        }

        // 3. laid over the masked list, as much as the row is blurred and the edge is in
        let cols: Vec<(usize, usize, f32)> = (0..rw)
            .map(|c| {
                let fx = ((c as f32 + 0.5) / half as f32 - 0.5).max(0.0);
                let i0 = (fx as usize).min(hw - 1);
                (i0, (i0 + 1).min(hw - 1), fx - i0 as f32)
            })
            .collect();
        let mut mixed = [vec![0.0f32; hw], vec![0.0f32; hw], vec![0.0f32; hw]];
        for r in 0..rh {
            let dy = y0 + r;
            if (dy as i32) < write.y0 || (dy as i32) >= write.y1 {
                continue;
            }
            let s = sigma(((top + r) as f32 + 0.5) / rows as f32) * SCALE;
            let k = a * s.min(1.0);
            if k <= 0.0 {
                continue;
            }
            let fy = ((r as f32 + 0.5) / half as f32 - 0.5).max(0.0);
            let j0 = (fy as usize).min(hh - 1);
            let j1 = (j0 + 1).min(hh - 1);
            let wy = fy - j0 as f32;
            for c in 0..3 {
                let p = &planes[c];
                for (i, m) in mixed[c].iter_mut().enumerate() {
                    *m = p[j0 * hw + i] * (1.0 - wy) + p[j1 * hw + i] * wy;
                }
            }
            let line = dy * stride;
            for dx in write.x0 as usize..write.x1 as usize {
                let (i0, i1, wx) = cols[dx - x0];
                let orig = cv.px[line + dx];
                let mut out = 0xff00_0000u32;
                for (c, m) in mixed.iter().enumerate() {
                    let blur = m[i0] * (1.0 - wx) + m[i1] * wx;
                    let shift = 16 - 8 * c as u32;
                    let o = ((orig >> shift) & 0xff) as f32;
                    out |= ((o + (blur - o) * k).round().clamp(0.0, 255.0) as u32) << shift;
                }
                cv.px[line + dx] = out;
            }
        }
    }
}

/// A box blur of radius `r` (a fraction at its ends) along a row, the row's ends held beyond it.
fn box_pass(src: &[f32], dst: &mut [f32], r: f32) {
    let n = src.len() as i32;
    if r <= 0.0 || n == 0 {
        dst.copy_from_slice(src);
        return;
    }
    let whole = r.floor() as i32;
    let frac = r - whole as f32;
    let at = |i: i32| src[i.clamp(0, n - 1) as usize];
    let den = 1.0 / ((2 * whole + 1) as f32 + 2.0 * frac);
    let mut sum: f32 = (-whole..=whole).map(at).sum();
    for i in 0..n {
        let ends = at(i - whole - 1) + at(i + whole + 1);
        dst[i as usize] = (sum + ends * frac) * den;
        sum += at(i + whole + 1) - at(i - whole);
    }
}

thread_local! {
    static EDGE: std::cell::RefCell<Edge> = std::cell::RefCell::new(Edge::new());
}

/// The same with buffers kept for the thread (an application draws on one).
pub fn soften(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, scroll: f32) {
    if amount(scroll) <= 0.0 {
        return;
    }
    EDGE.with(|e| e.borrow_mut().apply(cv, x, y, w, h, scroll));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edge_comes_in_over_the_first_24_and_is_blurred_most_at_the_top() {
        assert_eq!(amount(0.0), 0.0);
        assert_eq!(amount(-30.0), 0.0);
        assert_eq!(amount(12.0), 0.5);
        assert_eq!(amount(44.0), 1.0);
        // the four layers (1, 2, 4, 8) all at the top: √85
        assert!((sigma(0.0) - 85f32.sqrt()).abs() < 1e-4, "{}", sigma(0.0));
        assert!(sigma(0.5) < sigma(0.2) && sigma(0.99) < 0.2 && sigma(1.0) == 0.0);
        // the mask: nothing at the very edge, whole from 16 down; at the start all of it shows
        assert_eq!(shown(0.0, 1.0), 0.0);
        assert_eq!(shown(8.0, 1.0), 0.5);
        assert_eq!(shown(16.0, 1.0), 1.0);
        assert_eq!(shown(0.0, 0.0), 1.0);
        assert_eq!(shown(0.0, 0.5), 0.5);
    }

    fn stripes(w: usize, h: usize) -> Canvas {
        let mut cv = Canvas::new(w, h);
        for (k, p) in cv.px.iter_mut().enumerate() {
            *p = if (k % w) / 20 % 2 == 0 { 0xffff_ffff } else { 0xff00_0000 };
        }
        cv
    }

    #[test]
    fn a_list_at_its_start_is_left_alone_and_a_scrolled_one_thins_into_the_ground() {
        crate::faceplate::look::wear(crate::faceplate::look::settings_from(&[]));
        let (w, h) = (720, 200);
        let mut cv = stripes(w, h);
        let before: Vec<u32> = cv.px.to_vec();
        Edge::new().apply(&mut cv, 12.0, 20.0, 336.0, 60.0, 0.0);
        assert_eq!(&cv.px[..], &before[..], "at the start nothing changes");
        Edge::new().apply(&mut cv, 12.0, 20.0, 336.0, 60.0, 44.0);
        let at = |x: usize, y: usize| cv.px[y * w + x];
        // the first row of the window has thinned into the ground and is out of focus: one
        // tone, between the ground and what the stripes average to
        let ground = (g().chassis & 0xff) as i32;
        let first = |x: usize| (at(x, 40) & 0xff) as i32;
        assert!((first(300) - first(320)).abs() < 12, "{} {}", first(300), first(320));
        assert!((first(300) - ground).abs() < (127 - ground).abs(), "{} (ground {ground})", first(300));
        // under the edge, and beside the window, it is as it was
        for x in [10, 30, 300, 700] {
            assert_eq!(at(x, 40 + 48), before[(40 + 48) * w + x]);
            assert_eq!(at(x, 39), before[39 * w + x]);
        }
        assert_eq!(at(20, 50), before[50 * w + 20], "left of the window");
        // a few rows in the stripes are one grey (out of focus), near the foot they are sharp
        let grey = |p: u32| (p & 0xff) as i32;
        assert!((grey(at(310, 44)) - grey(at(330, 44))).abs() < 40, "{} {}", grey(at(310, 44)), grey(at(330, 44)));
        assert!((grey(at(310, 86)) - grey(at(330, 86))).abs() > 180, "{} {}", grey(at(310, 86)), grey(at(330, 86)));
    }

    #[test]
    fn it_draws_only_inside_the_clip() {
        crate::faceplate::look::wear(crate::faceplate::look::settings_from(&[]));
        let (w, h) = (720, 200);
        let mut cv = stripes(w, h);
        let before: Vec<u32> = cv.px.to_vec();
        cv.set_clip(Rect::new(0, 100, w as i32, h as i32));
        Edge::new().apply(&mut cv, 12.0, 20.0, 336.0, 60.0, 44.0);
        assert_eq!(&cv.px[..], &before[..]);
    }
}

#[cfg(test)]
mod bench {
    use super::*;

    #[test]
    #[ignore]
    fn how_long_the_window_edge_takes() {
        crate::faceplate::look::wear(crate::faceplate::look::settings_from(&[]));
        let mut cv = Canvas::new(720, 1600);
        for (k, p) in cv.px.iter_mut().enumerate() {
            *p = 0xff00_0000 | (k as u32).wrapping_mul(2654435761) >> 8;
        }
        let mut edge = Edge::new();
        let t0 = std::time::Instant::now();
        for _ in 0..200 {
            edge.apply(&mut cv, 12.0, 162.0, 336.0, 600.0, 44.0);
        }
        println!("the window's soft edge: {:.3} ms", t0.elapsed().as_secs_f64() * 1000.0 / 200.0);
    }
}
