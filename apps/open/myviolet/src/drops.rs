//! The phone and the Mac as two drops of one liquid (companion/mac/taste/os-store/v11/pair.js, its numbers in PR11): apart they
//! reach for each other and never quite touch, paired they flow into one. The band between them has the same height all the way
//! and soft shoulders at both ends, and the Mac's foot runs softly into its lid.
//!
//! Both are one field of distances, joined by a smooth minimum, so the necks and the round shoulders are never drawn: they
//! come out of the shapes standing near each other. The field is looked at coarsely, then more closely only where its edge
//! runs, and in every block only at the shapes that can matter there: a slow core draws them thirty times a second with a
//! good part of its time left (`what_they_cost`).
use violet::{faceplate::SCALE, Canvas, Color, Rect};

/// The design's box, in points.
pub const W: f32 = 360.;
const TOP: f32 = 44.;
const FOOT: f32 = 180.;

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.) / k;
    a.min(b) - h * h * h * k / 6.
}

/// How far (x, y) is outside a box whose corners bend as |x|^n + |y|^n does.
#[allow(clippy::too_many_arguments)]
fn block(x: f32, y: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32, n: f32) -> f32 {
    let (qx, qy) = ((x - cx).abs() - hw + r, (y - cy).abs() - hh + r);
    if qx > 0. && qy > 0. {
        let d = if n == 2. { qx.hypot(qy) } else { (qx.powf(n) + qy.powf(n)).powf(1. / n) };
        d - r
    } else {
        qx.max(qy) - r
    }
}

/// Where the parts stand at a moment.
#[derive(Clone, Copy)]
struct Field {
    phone: (f32, f32),
    mac: (f32, f32),
    foot: f32,
    /// The two halves of the band: from the phone and from the Mac, how long each is, half as thick as this, and how high they
    /// run. Met they are one bar.
    from: (f32, f32),
    long: f32,
    thick: f32,
    level: f32,
    met: bool,
    /// How softly they leave the two.
    shoulder: f32,
}

const SOFT: f32 = 2.7;
/// Half as wide and high as they are, and how round (PR11).
const PHONE_AT: (f32, f32, f32) = (29., 58., 15.);
const LID_AT: (f32, f32, f32) = (60., 39., 13.);
const FOOT_AT: (f32, f32) = (77., 4.6);

/// The shapes, as bits: a block of pixels looks only at those that reach into it.
const LID: u8 = 1;
const BASE: u8 = 2;
const PHONE: u8 = 4;
const ARMS: u8 = 8;
const CAMERA: u8 = 16;
const PICTURE: u8 = 32;
#[cfg(test)]
const ALL: u8 = 63;
/// How softly the foot joins the lid; no shoulder is softer than this.
const FOOT_JOIN: f32 = 9.;
const MOST_JOIN: f32 = 24.;

impl Field {
    fn new(near: f32, t: f32) -> Field {
        let n = near.clamp(0., 1.06);
        let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
        let sway = 2.2 * (1. - n * 0.7);
        let (a, b) = ((t * 1.1).sin() * sway, (t * 0.9).cos() * sway);
        let (phone, mac) = (mix(84., 98., n), mix(264., 250., n));
        let from = (phone + PHONE_AT.0 - 10., mac - LID_AT.0 + 10.);
        let half = (from.1 - from.0) / 2.;
        let long = half * (n * 1.25).clamp(0., 1.18);
        Field { phone: (phone, 112. + a), mac: (mac, 104. + b), foot: 150. + b, from, long, thick: mix(3., 6.4, (n * 1.4).min(1.)), level: 112. + (a + b) / 2., met: long >= half, shoulder: mix(10., MOST_JOIN, (n * 1.3).min(1.)) }
    }

    fn lid(&self, x: f32, y: f32) -> f32 {
        block(x, y, self.mac.0, self.mac.1, LID_AT.0, LID_AT.1, LID_AT.2, SOFT)
    }
    fn base(&self, x: f32, y: f32) -> f32 {
        block(x, y, self.mac.0, self.foot, FOOT_AT.0, FOOT_AT.1, FOOT_AT.1, SOFT)
    }
    fn body(&self, x: f32, y: f32) -> f32 {
        block(x, y, self.phone.0, self.phone.1, PHONE_AT.0, PHONE_AT.1, PHONE_AT.2, SOFT)
    }
    fn arm(&self, x: f32, y: f32, cx: f32) -> f32 {
        block(x, y, cx, self.level, self.long / 2., self.thick, self.thick.min(self.long / 2.), 2.)
    }
    fn arms(&self, x: f32, y: f32) -> (f32, f32) {
        (self.arm(x, y, self.from.0 + self.long / 2.), self.arm(x, y, self.from.1 - self.long / 2.))
    }
    fn reaches(&self) -> bool {
        self.long > 4.
    }
    /// What is not white in them: the camera of the one, the picture of the other.
    fn camera(&self, x: f32, y: f32) -> f32 {
        (x - self.phone.0).hypot(y - (self.phone.1 - 46.)) - 4.2
    }
    fn picture(&self, x: f32, y: f32) -> f32 {
        block(x, y, self.mac.0, self.mac.1, 52., 31., 7.5, 2.)
    }

    /// How far (x, y) is outside the white (points), of the shapes in `of`.
    fn at(&self, x: f32, y: f32, of: u8) -> f32 {
        const FAR: f32 = 1e4;
        let mut mac = if of & LID != 0 { self.lid(x, y) } else { FAR };
        if of & BASE != 0 {
            mac = smin(mac, self.base(x, y), FOOT_JOIN);
        }
        let phone = if of & PHONE != 0 { self.body(x, y) } else { FAR };
        let mut d = mac.min(phone);
        if of & ARMS != 0 {
            // each half belongs to its own side; between them they are one bar as soon as they meet
            let (one, two) = self.arms(x, y);
            let band = if self.met { one.min(two) } else { smin(one, two, 10.) };
            d = smin(phone, one, self.shoulder).min(smin(mac, two, self.shoulder)).min(band);
        }
        if of & CAMERA != 0 {
            d = d.max(-self.camera(x, y));
        }
        if of & PICTURE != 0 {
            d = d.max(-self.picture(x, y));
        }
        d
    }

    /// Which shapes can matter within `r` of (x, y): one much farther away than the nearest changes nothing.
    fn near(&self, x: f32, y: f32, r: f32) -> u8 {
        let arms = if self.reaches() { let (one, two) = self.arms(x, y); one.min(two) } else { f32::MAX };
        let d = [self.lid(x, y), self.base(x, y), self.body(x, y), arms];
        let least = d.iter().fold(f32::MAX, |a, b| a.min(*b));
        let mut of = 0;
        for (i, bit) in [LID, BASE, PHONE, ARMS].into_iter().enumerate() {
            let join = if i == 3 || arms - least < 2. * r + MOST_JOIN { MOST_JOIN } else { FOOT_JOIN };
            if d[i] < f32::MAX && d[i] - least <= 2. * r + join {
                of |= bit;
            }
        }
        if self.camera(x, y) < 2. * r + 8. {
            of |= CAMERA;
        }
        if self.picture(x, y) < 2. * r + 8. {
            of |= PICTURE;
        }
        of
    }
}

/// The part of the screen the drops can touch, drawn `k` times as large at (x, y) (points).
pub fn frame(x: f32, y: f32, k: f32) -> Rect {
    violet::faceplate::studio::rect(x + 40. * k, y + TOP * k, (W - 40.) * k, (FOOT - TOP) * k)
}

/// Draw them at (x, y), `k` times the design's size, in `ink`; `near`: 0 apart, 1 one; `t` seconds since they were first seen.
pub fn draw(cv: &mut Canvas, x: f32, y: f32, k: f32, near: f32, t: f32, ink: Color) {
    let field = Field::new(near, t);
    let area = frame(x, y, k).intersect(cv.clip());
    // a device pixel in the design's points, and a distance in device pixels
    let one = 1. / (SCALE * k);
    let point = |px: i32, py: i32| ((px as f32 - x * SCALE) * one, (py as f32 - y * SCALE) * one);
    const BLOCK: i32 = 16;
    const CELL: i32 = 4;
    const ROW: usize = (BLOCK / CELL) as usize + 1;
    let reach = BLOCK as f32 * std::f32::consts::FRAC_1_SQRT_2 + 1.;
    let (first, left) = (area.y0.div_euclid(BLOCK) * BLOCK, area.x0.div_euclid(BLOCK) * BLOCK);
    for by in (first..area.y1).step_by(BLOCK as usize) {
        for bx in (left..area.x1).step_by(BLOCK as usize) {
            let (mx, my) = point(bx + BLOCK / 2, by + BLOCK / 2);
            let of = field.near(mx, my, reach * one);
            let look = |px: i32, py: i32| {
                let (x, y) = point(px, py);
                field.at(x, y, of) / one
            };
            let middle = look(bx + BLOCK / 2, by + BLOCK / 2);
            if middle > reach {
                continue;
            }
            if middle < -reach {
                cv.fill(Rect::new(bx, by, bx + BLOCK, by + BLOCK), ink);
                continue;
            }
            let mut d = [[0f32; ROW]; ROW];
            for (j, row) in d.iter_mut().enumerate() {
                for (i, v) in row.iter_mut().enumerate() {
                    *v = look(bx + i as i32 * CELL, by + j as i32 * CELL);
                }
            }
            for j in 0..ROW - 1 {
                for i in 0..ROW - 1 {
                    let (a, b, c, e) = (d[j][i], d[j][i + 1], d[j + 1][i], d[j + 1][i + 1]);
                    let (cx, cy) = (bx + i as i32 * CELL, by + j as i32 * CELL);
                    if a.min(b).min(c).min(e) > 2. {
                        continue;
                    }
                    if a.max(b).max(c).max(e) < -2. {
                        cv.fill(Rect::new(cx, cy, cx + CELL, cy + CELL), ink);
                        continue;
                    }
                    // the edge runs through it: looked at every two pixels, and between those it is straight
                    let half = CELL / 2;
                    let (n, w, m, o, u) = (look(cx + half, cy), look(cx, cy + half), look(cx + half, cy + half), look(cx + CELL, cy + half), look(cx + half, cy + CELL));
                    for (qx, qy, a, b, c, e) in [(0, 0, a, n, w, m), (half, 0, n, b, m, o), (0, half, w, m, c, u), (half, half, m, o, u, e)] {
                        for (px, py, v) in [(0, 0, 9. * a + 3. * b + 3. * c + e), (1, 0, 3. * a + 9. * b + c + 3. * e), (0, 1, 3. * a + b + 9. * c + 3. * e), (1, 1, a + 3. * b + 3. * c + 9. * e)] {
                            cv.blend(cx + qx + px, cy + qy + py, ink, (0.5 - v / 16.).clamp(0., 1.));
                        }
                    }
                }
            }
        }
    }
}

/// How far the two have come together `t` seconds after they were paired: they meet, swing softly once and hang together.
pub fn meeting(t: f32) -> f32 {
    let t = t - 0.3;
    if t < 0. { 0.1 } else { 1. - 0.9 * (-t * 3.6).exp() * (t * 6.2).cos() }
}
/// After this long it is over, and nothing is drawn anew.
pub const MET: f32 = 2.2;

/// Apart: they reach out and draw back, about once in eight seconds, and never touch.
pub fn reaching(t: f32) -> f32 {
    (0.13 + 0.13 * (t * 0.8).sin() + 0.05 * (t * 2.1).sin()).max(0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(near: f32, t: f32) -> Canvas {
        let mut cv = Canvas::new(720, 440);
        draw(&mut cv, 0., 0., 1., near, t, 0xffff_ffff);
        cv
    }

    /// Whether white leads from the phone to the Mac without a gap.
    fn one(cv: &Canvas) -> bool {
        let lit = |x: i32, y: i32| cv.get(x, y) & 255 > 127;
        let mut seen = vec![false; cv.w * cv.h];
        let mut todo = vec![(176, 300)];
        assert!(lit(176, 300), "inside the phone");
        while let Some((x, y)) = todo.pop() {
            if x < 0 || y < 0 || x >= cv.w as i32 || y >= cv.h as i32 || !lit(x, y) || std::mem::replace(&mut seen[y as usize * cv.w + x as usize], true) {
                continue;
            }
            if x > 500 {
                return true;
            }
            todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
        }
        false
    }

    #[test]
    fn they_touch_only_when_they_are_paired() {
        for i in 0..80 {
            let t = i as f32 / 5.;
            assert!(!one(&drawn(reaching(t), t)), "not paired, {t} s in");
        }
        assert!(!one(&drawn(meeting(0.), 0.)));
        assert!(one(&drawn(1., 3.)) && one(&drawn(meeting(MET), 9.)));
        // the band has the same height all the way between its shoulders: no notch where its halves meet, whatever the moment
        for i in 0..60 {
            let cv = drawn(if i < 30 { 1. } else { meeting(1.2 + i as f32 / 40.) }, i as f32 / 3.);
            let high = |x: i32| (180..270).filter(|&y| cv.get(x, y) & 255 > 127).count() as i32;
            let all: Vec<i32> = (300..352).map(high).collect();
            assert!(all.iter().all(|h| (24..=28).contains(h)) && all.windows(2).all(|w| (w[0] - w[1]).abs() <= 2), "{i}: {all:?}");
        }
        // it runs past its place once and is then still
        let most = (0..300).map(|i| meeting(i as f32 / 100.)).fold(0., f32::max);
        assert!(most > 1.02 && most < 1.25, "{most}");
        assert!((meeting(MET) - 1.).abs() < 0.01);
    }

    /// The coarse looks find the same picture as a look at every pixel.
    #[test]
    fn the_cells_draw_what_the_field_says() {
        for (near, t) in [(0., 0.), (0.1, 0.4), (0.3, 1.7), (0.7, 2.), (0.86, 1.), (1., 2.)] {
            let (cv, field) = (drawn(near, t), Field::new(near, t));
            let of = if field.reaches() { ALL } else { ALL & !ARMS };
            let (mut worst, mut off) = (0, 0);
            for y in 0..440 {
                for x in 0..720 {
                    let d = field.at((x as f32 + 0.5) / 2., (y as f32 + 0.5) / 2., of) * 2.;
                    let want = ((0.5 - d).clamp(0., 1.) * 255.) as i32;
                    let by = (want - (cv.get(x, y) & 255) as i32).abs();
                    worst = worst.max(by);
                    off += i32::from(by > 12);
                }
            }
            // (an edge is straight between looks two pixels apart: in the tightest corner, the Mac's foot, that is a fifth of one)
            assert!(worst <= 60 && off <= 120, "{near}: a pixel is {worst} of 255 off, {off} by more than 12");
        }
    }

    #[test]
    fn nothing_is_drawn_outside_their_frame_or_the_clip() {
        let mut cv = Canvas::new(720, 1600);
        draw(&mut cv, 18., 66., 0.9, 1., 1., 0xffff_ffff);
        let r = frame(18., 66., 0.9);
        assert!((0..1600).all(|y| (0..720).all(|x| r.contains(x, y) || cv.get(x, y) & 255 == 0)));
        let mut part = Canvas::new(720, 1600);
        part.set_clip(Rect::new(200, 200, 333, 301));
        draw(&mut part, 18., 66., 0.9, 1., 1., 0xffff_ffff);
        assert!((0..1600).all(|y| (0..720).all(|x| part.get(x, y) == if part.clip().contains(x, y) { cv.get(x, y) } else { 0xff00_0000 })), "a part of it is the same picture");
    }

    /// What one picture of them costs here (`cargo test --release -p agent drops -- --nocapture`).
    #[test]
    fn what_they_cost() {
        let mut cv = Canvas::new(720, 1600);
        let began = std::time::Instant::now();
        for i in 0..60 {
            draw(&mut cv, 0., 112., 1., 0.3, i as f32 / 60., 0xffff_ffff);
        }
        println!("the drops: {:?} a picture", began.elapsed() / 60);
    }
}
