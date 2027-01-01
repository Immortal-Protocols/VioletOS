//! The pictures of Missions: each mission's line picture (the design's ICON table, an SVG on a
//! 34 field, stroke 1.5, round ends), the people's faces (the three real builders' GitHub
//! pictures, the rest GitHub's own five-by-five squares, `identicon()`), the
//! tick of what is done. Positions are logical points; the canvas is in device pixels.
use violet::faceplate::SCALE;
use violet::{Canvas, Color};

/// A pen on a field of `view` units drawn `side` points across at (x, y).
struct Pen<'a> {
    cv: &'a mut Canvas,
    x: f32,
    y: f32,
    k: f32,
    w: f32,
    ink: Color,
}

impl Pen<'_> {
    fn at(&self, a: f32, b: f32) -> (f32, f32) {
        ((self.x + a * self.k) * SCALE, (self.y + b * self.k) * SCALE)
    }
    fn seg(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.cv.line(a.0, a.1, b.0, b.1, self.w, self.ink);
    }
    /// An open run of points (x, y, x, y …).
    fn poly(&mut self, p: &[f32]) {
        let pts: Vec<_> = p.chunks(2).map(|q| self.at(q[0], q[1])).collect();
        for w in pts.windows(2) {
            self.seg(w[0], w[1]);
        }
    }
    /// A closed one.
    fn shape(&mut self, p: &[f32]) {
        self.poly(p);
        let n = p.len();
        let (a, b) = (self.at(p[n - 2], p[n - 1]), self.at(p[0], p[1]));
        self.seg(a, b);
    }
    fn ring(&mut self, cx: f32, cy: f32, r: f32) {
        let (x, y) = self.at(cx, cy);
        self.cv.ring(x, y, r * self.k * SCALE, self.w, self.ink);
    }
    /// A dot: a zero-length segment with round ends (`h.01`).
    fn dot(&mut self, cx: f32, cy: f32) {
        let (x, y) = self.at(cx, cy);
        self.cv.circle(x, y, self.w / 2.0, self.ink);
    }
    /// Points along a circle's arc from angle `a0` to `a1` (radians, y down), as short pieces.
    fn sweep(&mut self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) {
        let steps = (((a1 - a0).abs() * r * self.k).ceil() as usize).clamp(6, 64);
        let mut last = self.at(cx + r * a0.cos(), cy + r * a0.sin());
        for i in 1..=steps {
            let a = a0 + (a1 - a0) * i as f32 / steps as f32;
            let p = self.at(cx + r * a.cos(), cy + r * a.sin());
            self.seg(last, p);
            last = p;
        }
    }
    /// SVG's `A r r 0 large sweep x1 y1` from (x0, y0), for a circle.
    fn arc(&mut self, x0: f32, y0: f32, r: f32, large: bool, sweep: bool, x1: f32, y1: f32) {
        let (hx, hy) = ((x0 - x1) / 2.0, (y0 - y1) / 2.0);
        let d2 = hx * hx + hy * hy;
        let r = r.max(d2.sqrt());
        let sign = if large == sweep { -1.0 } else { 1.0 };
        let coef = sign * ((r * r - d2) / d2).max(0.0).sqrt();
        let (cx, cy) = (coef * hy + (x0 + x1) / 2.0, -coef * hx + (y0 + y1) / 2.0);
        let a0 = (y0 - cy).atan2(x0 - cx);
        let mut a1 = (y1 - cy).atan2(x1 - cx);
        let tau = std::f32::consts::TAU;
        if sweep && a1 < a0 {
            a1 += tau;
        }
        if !sweep && a1 > a0 {
            a1 -= tau;
        }
        self.sweep(cx, cy, r, a0, a1);
    }
    /// A cubic Bézier from p0 to p3.
    fn cubic(&mut self, p: [f32; 8]) {
        let n = 16;
        let mut last = self.at(p[0], p[1]);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            let q = self.at(a * p[0] + b * p[2] + c * p[4] + d * p[6], a * p[1] + b * p[3] + c * p[5] + d * p[7]);
            self.seg(last, q);
            last = q;
        }
    }
    /// A rectangle with round corners (`rect rx`).
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        use std::f32::consts::{FRAC_PI_2, PI};
        self.poly(&[x + r, y, x + w - r, y]);
        self.poly(&[x + w, y + r, x + w, y + h - r]);
        self.poly(&[x + w - r, y + h, x + r, y + h]);
        self.poly(&[x, y + h - r, x, y + r]);
        self.sweep(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
        self.sweep(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
        self.sweep(x + r, y + h - r, r, FRAC_PI_2, PI);
        self.sweep(x + r, y + r, r, PI, PI + FRAC_PI_2);
    }
}

/// A mission's picture (or `user`), its 34 field `side` points across at (x, y), stroke 1.5 of
/// the field.
pub fn icon(cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, ink: Color) {
    let k = side / 34.0;
    let mut p = Pen { cv, x, y, k, w: 1.5 * k * SCALE, ink };
    match name {
        "clock" => {
            p.ring(17.0, 17.0, 12.0);
            p.poly(&[17.0, 10.0, 17.0, 17.0, 22.0, 20.0]);
        }
        "sliders" => {
            p.poly(&[6.0, 12.0, 26.0, 12.0]);
            p.poly(&[21.0, 7.0, 26.0, 12.0, 21.0, 17.0]);
            p.poly(&[28.0, 22.0, 8.0, 22.0]);
            p.poly(&[13.0, 17.0, 8.0, 22.0, 13.0, 27.0]);
        }
        "keys" => {
            p.rect(4.0, 9.0, 26.0, 16.0, 2.5);
            for x in [9.0, 14.0, 19.0, 24.0] {
                p.dot(x + 0.005, 14.0);
            }
            p.poly(&[11.0, 20.0, 23.0, 20.0]);
        }
        "battery" => {
            p.rect(4.0, 11.0, 23.0, 12.0, 2.5);
            p.poly(&[30.0, 15.0, 30.0, 19.0]);
            p.poly(&[8.0, 15.0, 8.0, 19.0]);
        }
        "file" => {
            p.shape(&[10.0, 4.0, 19.0, 4.0, 25.0, 10.0, 25.0, 30.0, 10.0, 30.0]);
            p.poly(&[19.0, 4.0, 19.0, 10.0, 25.0, 10.0]);
        }
        "box" => {
            p.shape(&[5.0, 11.0, 17.0, 5.0, 29.0, 11.0, 29.0, 23.0, 17.0, 29.0, 5.0, 23.0]);
            p.poly(&[5.0, 11.0, 17.0, 17.0, 29.0, 11.0]);
            p.poly(&[17.0, 17.0, 17.0, 29.0]);
        }
        "user" => {
            p.ring(17.0, 12.0, 6.0);
            // M6 29c1.4-5.6 5.6-8.6 11-8.6S26.6 23.4 28 29
            p.cubic([6.0, 29.0, 7.4, 23.4, 11.6, 20.4, 17.0, 20.4]);
            p.cubic([17.0, 20.4, 22.4, 20.4, 26.6, 23.4, 28.0, 29.0]);
        }
        "camera" => {
            p.shape(&[4.0, 11.0, 10.0, 11.0, 12.5, 7.5, 21.5, 7.5, 24.0, 11.0, 30.0, 11.0, 30.0, 27.0, 4.0, 27.0]);
            p.ring(17.0, 18.5, 5.0);
        }
        "message" => p.shape(&[5.0, 7.0, 29.0, 7.0, 29.0, 23.0, 14.0, 23.0, 8.0, 28.0, 8.0, 23.0, 5.0, 23.0]),
        "pin" => {
            // M17 30s9-8.5 9-15a9 9 0 0 0-18 0c0 6.5 9 15 9 15z
            p.cubic([17.0, 30.0, 17.0, 30.0, 26.0, 21.5, 26.0, 15.0]);
            p.arc(26.0, 15.0, 9.0, false, false, 8.0, 15.0);
            p.cubic([8.0, 15.0, 8.0, 21.5, 17.0, 30.0, 17.0, 30.0]);
            p.ring(17.0, 15.0, 3.0);
        }
        "volume" => {
            p.shape(&[6.0, 13.0, 11.0, 13.0, 18.0, 7.0, 18.0, 27.0, 11.0, 21.0, 6.0, 21.0]);
            p.arc(23.0, 12.0, 7.0, false, true, 23.0, 22.0);
            p.arc(26.5, 9.0, 11.5, false, true, 26.5, 25.0);
        }
        "wifi" => violet::faceplate::line::wifi_in(p.cv, x, y, side, ink, violet::faceplate::line::Wifi::On(3)),
        "grid" => {
            for (x, y) in [(6.0, 6.0), (19.0, 6.0), (6.0, 19.0), (19.0, 19.0)] {
                p.rect(x, y, 9.0, 9.0, 2.0);
            }
        }
        "bluetooth" => p.poly(&[10.0, 11.0, 24.0, 23.0, 17.0, 29.0, 17.0, 5.0, 24.0, 11.0, 10.0, 23.0]),
        "check" => p.poly(&[6.0, 17.5, 13.5, 25.0, 28.0, 9.0]),
        "lock" => {
            p.rect(7.0, 15.0, 20.0, 14.0, 3.0);
            p.poly(&[11.0, 15.0, 11.0, 11.0]);
            p.arc(11.0, 11.0, 6.0, false, true, 23.0, 11.0);
            p.poly(&[23.0, 11.0, 23.0, 15.0]);
        }
        _ => {}
    }
}

/// What is done: the black disc 44 across at (x, y) and its white tick (`M3 8.5 6.5 12 13 4`,
/// stroke 1.6 on a 16 field, in its middle).
pub fn done(cv: &mut Canvas, x: f32, y: f32) {
    cv.circle((x + 22.0) * SCALE, (y + 22.0) * SCALE, 22.0 * SCALE, 0xFF000000);
    let mut p = Pen { cv, x: x + 14.0, y: y + 14.0, k: 1.0, w: 1.6 * SCALE, ink: 0xFFFFFFFF };
    p.poly(&[3.0, 8.5, 6.5, 12.0, 13.0, 4.0]);
}

/// The three builders with a picture of their own, in the order of faces.rgb.
const FACES: [&str; 3] = ["nskpaun", "wonderdawg", "leanderlorenzo"];
const SIDE: usize = 88;
static FACE_PIXELS: &[u8] = include_bytes!("faces.rgb");
/// (9 Dec) The picture at the top of a person's page, 96 points (`.ms-who-top img`): 192 device
/// pixels, made from the same pictures (make_faces.py), so it is not the row's picture enlarged.
const BIG: usize = 192;
static FACE_PIXELS_BIG: &[u8] = include_bytes!("faces96.rgb");

/// Builder `i`'s own picture, `side` pixels square, from `pixels`.
fn own(pixels: &[u8], i: usize, side: usize) -> Vec<u32> {
    colours(&pixels[i * side * side * 3..(i + 1) * side * side * 3], side).chunks(3).map(|c| violet::canvas::PICTURE | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32).collect()
}

/// A picture's RGB from its file, where each byte is the difference from what its neighbours to the left
/// and above suggest (make_faces.py): the two files pack a third smaller than as plain pixels.
fn colours(file: &[u8], side: usize) -> Vec<u8> {
    let row = side * 3;
    let mut out = vec![0u8; file.len()];
    for i in 0..file.len() {
        let (first, top) = (i % row < 3, i < row);
        let left = if first { 0 } else { out[i - 3] as i32 };
        let up = if top { 0 } else { out[i - row] as i32 };
        let corner = if first || top { 0 } else { out[i - row - 3] as i32 };
        out[i] = file[i].wrapping_add((left + up - corner).clamp(left.min(up), left.max(up)) as u8);
    }
    out
}

/// `pic` (`side` pixels square) in a circle as wide at (x, y) (logical; `border-radius: 50%`).
fn disc(cv: &mut Canvas, pic: &[u32], side: usize, x: f32, y: f32) {
    let (x0, y0) = ((x * SCALE).round() as i32, (y * SCALE).round() as i32);
    let r = side as f32 / 2.0;
    for j in 0..side {
        let dy = j as f32 + 0.5 - r;
        for i in 0..side {
            let dx = i as f32 + 0.5 - r;
            let cover = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if cover > 0.0 {
                cv.blend(x0 + i as i32, y0 + j as i32, pic[j * side + i], cover);
            }
        }
    }
}

/// GitHub's picture for an account without one (`identicon()`): five by five squares, mirrored,
/// in one colour of its own, on #f2f2f2, as an SVG with the view -1 … 6 drawn 88 pixels across.
fn identicon(name: &str) -> Vec<u32> {
    identicon_sized(name, SIDE)
}

/// The same, `side` pixels across.
fn identicon_sized(name: &str, side: usize) -> Vec<u32> {
    let mut h: u32 = 0;
    for ch in name.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(ch as u32);
    }
    let hue = (h % 360) as f32;
    let fill = hsl(hue, 0.45, 0.62);
    let mut cells = Vec::new();
    for y in 0..5u32 {
        for x in 0..3u32 {
            if (h >> ((y * 3 + x) % 24)) & 1 == 1 {
                cells.push((x as f32, y as f32));
                if x < 2 {
                    cells.push(((4 - x) as f32, y as f32));
                }
            }
        }
    }
    let unit = side as f32 / 7.0;
    let mut out = vec![0u32; side * side];
    for py in 0..side {
        for px in 0..side {
            // how much of this pixel the squares cover (each 1.02 wide, from its corner)
            let (u0, v0) = (px as f32 / unit - 1.0, py as f32 / unit - 1.0);
            let (u1, v1) = (u0 + 1.0 / unit, v0 + 1.0 / unit);
            let mut cover = 0.0f32;
            for &(cx, cy) in &cells {
                let ow = (u1.min(cx + 1.02) - u0.max(cx)).max(0.0);
                let oh = (v1.min(cy + 1.02) - v0.max(cy)).max(0.0);
                cover += ow * oh * unit * unit;
            }
            out[py * side + px] = violet::mix(0xFFF2F2F2, fill, cover.min(1.0));
        }
    }
    out
}

fn hsl(h: f32, s: f32, l: f32) -> Color {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let v = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    0xFF00_0000 | (v(r) << 16) | (v(g) << 8) | v(b)
}

/// Every person's picture, made once (13 × 88 × 88); and the large one of the person whose page
/// is open, made when it is first drawn.
pub struct Faces {
    pics: Vec<(String, Vec<u32>)>,
    big: std::cell::RefCell<Option<(String, Vec<u32>)>>,
}

impl Faces {
    pub fn new<'a>(names: impl Iterator<Item = &'a str>) -> Self {
        let pics = names
            .map(|n| {
                let lower = n.to_ascii_lowercase();
                let pic = match FACES.iter().position(|f| *f == lower) {
                    Some(i) => own(FACE_PIXELS, i, SIDE),
                    None => identicon(n),
                };
                (n.to_string(), pic)
            })
            .collect();
        Faces { pics, big: std::cell::RefCell::new(None) }
    }

    /// The person's picture in a circle 44 across at (x, y) (`border-radius: 50%`).
    pub fn draw(&self, cv: &mut Canvas, name: &str, x: f32, y: f32) {
        let Some((_, pic)) = self.pics.iter().find(|(n, _)| n == name) else { return };
        disc(cv, pic, SIDE, x, y);
    }

    /// (9 Dec) The person's picture in a circle 96 across at (x, y): the top of their page.
    pub fn draw_big(&self, cv: &mut Canvas, name: &str, x: f32, y: f32) {
        let mut big = self.big.borrow_mut();
        if big.as_ref().is_none_or(|(n, _)| n != name) {
            let lower = name.to_ascii_lowercase();
            let pic = match FACES.iter().position(|f| *f == lower) {
                Some(i) => own(FACE_PIXELS_BIG, i, BIG),
                None => identicon_sized(name, BIG),
            };
            *big = Some((name.to_string(), pic));
        }
        if let Some((_, pic)) = big.as_ref() {
            disc(cv, pic, BIG, x, y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hues_are_the_designs() {
        assert_eq!(hsl(120.0, 1.0, 0.5), 0xFF00FF00);
    }

    #[test]
    fn portraits_come_out_as_they_were_drawn() {
        for (file, side, pixels) in [(FACE_PIXELS, SIDE, 0xb9a1_112c_1aff_2facu64), (FACE_PIXELS_BIG, BIG, 0xe892_b9a6_a82c_d349)] {
            let all = file.chunks(side * side * 3).flat_map(|one| colours(one, side));
            assert_eq!(all.fold(0xcbf2_9ce4_8422_2325, |h: u64, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)), pixels);
        }
    }
}
