//! (9 Dec) Edit mode's remove key (faceplate e5e53c9: os/shell.js `tile` and the `[data-rm]`
//! press in `drawHome`, os/looks.css `.os-rm`, `interactions.editRemove`; reference owner-edit):
//! every tile that may leave Home carries, besides its size key, a small black round key with a
//! white minus, on the tile's top-left corner `out` outside it, so that it covers neither the
//! tile's name nor its picture; it is drawn over the tile and the gap and turns with the tile.
//! Its touch area reaches 10 beyond it (`.os-rm::after { inset: -10px }`). Pressed, the tile
//! shrinks to `to` of its size and fades in `seconds` on cubic-bezier(0.32, 0.72, 0, 1), then
//! the others close up. While a tile is carried no key is shown (`.os-carrying .os-edit`).
use violet::faceplate::{self as fp, interactions::edit_remove};
use violet::{Canvas, Rect};

/// The touch area beyond the key, all round (os/looks.css `.os-rm::after`).
pub const REACH: f32 = 10.0;
/// The minus: 10 × 1.6, its ends round (os/looks.css `.os-rm i`).
const MINUS_W: f32 = 10.0;
const MINUS_H: f32 = 1.6;
const KEY: u32 = 0xFF00_0000;
const INK: u32 = 0xFFFF_FFFF;

/// The key's middle for a tile whose box is `tile` (device px).
pub fn middle(tile: Rect) -> (f32, f32) {
    let d = (edit_remove::SIZE / 2.0 - edit_remove::OUT) * fp::SCALE;
    (tile.x0 as f32 + d, tile.y0 as f32 + d)
}

/// The key's box for a tile whose box is `tile` (device px).
pub fn rect(tile: Rect) -> Rect {
    let (x, y) = (tile.x0 as f32 / fp::SCALE - edit_remove::OUT, tile.y0 as f32 / fp::SCALE - edit_remove::OUT);
    fp::bounds(x, y, edit_remove::SIZE, edit_remove::SIZE)
}

/// Where a touch takes the key (device px).
pub fn reach(tile: Rect) -> Rect {
    rect(tile).inset(-fp::px(REACH))
}

/// The movement's curve, cubic-bezier(0.32, 0.72, 0, 1), at `t` of its time (0 to 1).
pub fn curve(t: f32) -> f32 {
    bezier(0.32, 0.72, 0.0, 1.0, t)
}

/// A CSS cubic-bezier(x1, y1, x2, y2) at `t`: x(u) = t found by Newton's method, bisection when
/// it stalls, then y(u).
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let at = |a: f32, b: f32, u: f32| 3.0 * a * u * (1.0 - u) * (1.0 - u) + 3.0 * b * u * u * (1.0 - u) + u * u * u;
    let slope = |a: f32, b: f32, u: f32| 3.0 * a * (1.0 - u) * (1.0 - u) + 6.0 * (b - a) * u * (1.0 - u) + 3.0 * (1.0 - b) * u * u;
    let mut u = t;
    for _ in 0..8 {
        let (x, d) = (at(x1, x2, u) - t, slope(x1, x2, u));
        if x.abs() < 1e-6 {
            return at(y1, y2, u);
        }
        if d.abs() < 1e-6 {
            break;
        }
        u = (u - x / d).clamp(0.0, 1.0);
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    u = t;
    for _ in 0..30 {
        let x = at(x1, x2, u);
        if (x - t).abs() < 1e-6 {
            break;
        }
        if x < t { lo = u } else { hi = u }
        u = (lo + hi) / 2.0;
    }
    at(y1, y2, u)
}

/// The key with its middle at (cx, cy) (device px), `k` times its size, `alpha` of it, within
/// `clip`.
pub fn draw(c: &mut Canvas, cx: f32, cy: f32, k: f32, alpha: f32, clip: Rect) {
    if alpha <= 0.0 {
        return;
    }
    let r = edit_remove::SIZE / 2.0 * fp::SCALE * k;
    let area = Rect::new((cx - r - 1.0).floor() as i32, (cy - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32, (cy + r + 1.0).ceil() as i32)
        .intersect(clip)
        .intersect(c.bounds());
    if area.is_empty() {
        return;
    }
    // the minus: a segment with round ends, as long as the bar and as thick
    let half = (MINUS_W - MINUS_H) / 2.0 * fp::SCALE * k;
    let thick = MINUS_H * fp::SCALE * k / 2.0;
    for y in area.y0..area.y1 {
        let py = y as f32 + 0.5 - cy;
        for x in area.x0..area.x1 {
            let px = x as f32 + 0.5 - cx;
            let disc = (0.5 - ((px * px + py * py).sqrt() - r)).clamp(0.0, 1.0);
            if disc <= 0.0 {
                continue;
            }
            let along = px.clamp(-half, half);
            let bar = (0.5 - (((px - along).powi(2) + py * py).sqrt() - thick)).clamp(0.0, 1.0);
            let i = y as usize * c.w + x as usize;
            let under = c.px[i];
            let keyed = violet::canvas::mix_w(under, KEY, (disc * alpha * 256.0).round() as u32);
            c.px[i] = violet::canvas::mix_w(keyed, INK, (bar * alpha * 256.0).round() as u32);
        }
    }
}

/// Every tile's key: `rects(i)` the box tile `i` stands in now and `angle(i)` its turn
/// (radians, as tremble.rs turns it about its middle), `skip(i)` a tile that has none.
pub fn draw_all(c: &mut Canvas, n: usize, rects: impl Fn(usize) -> Option<Rect>, angle: impl Fn(usize) -> f64, skip: impl Fn(usize) -> bool, clip: Rect) {
    for i in 0..n {
        if skip(i) {
            continue;
        }
        let Some(r) = rects(i) else { continue };
        let (mx, my) = middle(r);
        let (ox, oy) = ((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0);
        let a = angle(i);
        let (s, co) = (a.sin() as f32, a.cos() as f32);
        let (dx, dy) = (mx - ox, my - oy);
        draw(c, ox + co * dx - s * dy, oy + s * dx + co * dy, 1.0, 1.0, clip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over Music (12, 210, 166 × 166) the key stands at (5, 203), 26 round (owner-edit.json:
    /// 3.95, 203.76 as it trembles); its touch reaches 10 beyond.
    #[test]
    fn the_key_stands_on_the_tiles_corner_outside_it() {
        let tile = fp::bounds(12.0, 210.0, 166.0, 166.0);
        assert_eq!(rect(tile), fp::bounds(5.0, 203.0, 26.0, 26.0));
        assert_eq!(middle(tile), (fp::px(18.0) as f32, fp::px(216.0) as f32));
        assert!(reach(tile).contains(fp::px(-4.0), fp::px(194.0)));
        assert!(!reach(tile).contains(fp::px(42.0), fp::px(230.0)));
    }

    #[test]
    fn the_curve_runs_from_rest_to_rest() {
        assert_eq!(curve(0.0), 0.0);
        assert_eq!(curve(1.0), 1.0);
        // (0.32, 0.72, 0, 1): most of the way early
        assert!(curve(0.25) > 0.6 && curve(0.25) < 0.8);
        let mut last = 0.0;
        for k in 1..=20 {
            let v = curve(k as f32 / 20.0);
            assert!(v >= last);
            last = v;
        }
    }

    #[test]
    fn the_key_is_black_with_a_white_minus() {
        let mut c = Canvas::new(100, 100);
        let all = c.bounds();
        c.fill(all, 0xFFF0_F0F0);
        draw(&mut c, 50.0, 50.0, 1.0, 1.0, all);
        assert_eq!(c.px[50 * 100 + 50] & 0xFF_FFFF, 0xFF_FFFF);
        assert_eq!(c.px[40 * 100 + 50] & 0xFF_FFFF, 0);
        assert_eq!(c.px[5 * 100 + 5] & 0xFF_FFFF, 0xF0_F0F0);
    }
}
