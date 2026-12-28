//! A photo as a JPEG, small enough for the way to the Mac: baseline, colour at half the resolution, with the standard's own
//! tables (ITU T.81, annex K). Only what a picture for a question needs.

const LUMA: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92,
    49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const CHROMA: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45,
    38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];
/// How many codes there are of each length, and what they stand for: brightness and colour, the first of a block and the rest.
const DC: [([u8; 16], &[u8]); 2] = [
    ([0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
    ([0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
];
const AC: [([u8; 16], &[u8]); 2] = [
    (
        [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d],
        &[
            0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1,
            0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47,
            0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86,
            0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba,
            0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3,
            0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
        ],
    ),
    (
        [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
        &[
            0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52,
            0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46,
            0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84,
            0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8,
            0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3,
            0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
        ],
    ),
];

/// Each value's code and its length.
fn codes((counts, values): ([u8; 16], &[u8])) -> [(u16, u8); 256] {
    let mut out = [(0, 0); 256];
    let (mut code, mut n) = (0u16, 0);
    for (len, &count) in counts.iter().enumerate() {
        for _ in 0..count {
            out[values[n] as usize] = (code, len as u8 + 1);
            code += 1;
            n += 1;
        }
        code <<= 1;
    }
    out
}

struct Bits {
    out: Vec<u8>,
    held: u32,
    n: u8,
}
impl Bits {
    fn put(&mut self, value: u16, len: u8) {
        self.held = self.held << len | u32::from(value) & ((1 << len) - 1);
        self.n += len;
        while self.n >= 8 {
            let b = (self.held >> (self.n - 8)) as u8;
            self.out.push(b);
            if b == 0xff {
                self.out.push(0);
            }
            self.n -= 8;
        }
        self.held &= (1 << self.n) - 1;
    }
}

/// A row of the transform, its parts already as large as the table of the quantiser wants them.
fn turned(block: &[f32; 64], cos: &[[f32; 8]; 8]) -> [f32; 64] {
    let mut half = [0f32; 64];
    let mut out = [0f32; 64];
    for y in 0..8 {
        for u in 0..8 {
            half[y * 8 + u] = (0..8).map(|x| block[y * 8 + x] * cos[u][x]).sum();
        }
    }
    for v in 0..8 {
        for u in 0..8 {
            out[v * 8 + u] = (0..8).map(|y| half[y * 8 + u] * cos[v][y]).sum();
        }
    }
    out
}

/// `rgb` as a JPEG, at `quality` 1 to 100.
pub fn encode(w: usize, h: usize, rgb: &[u8], quality: u32) -> Vec<u8> {
    let scale = if quality < 50 { 5000 / quality.max(1) } else { 200 - quality.min(100) * 2 };
    let table = |t: &[u8; 64]| -> [u8; 64] { std::array::from_fn(|i| ((u32::from(t[i]) * scale + 50) / 100).clamp(1, 255) as u8) };
    let tables = [table(&LUMA), table(&CHROMA)];
    let mut out = vec![0xff, 0xd8];
    let mut part = |mark: u8, body: &[u8]| {
        out.extend([0xff, mark]);
        out.extend((body.len() as u16 + 2).to_be_bytes());
        out.extend(body);
    };
    part(0xe0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    for (i, t) in tables.iter().enumerate() {
        part(0xdb, &[&[i as u8][..], &ZIGZAG.map(|z| t[z])[..]].concat());
    }
    let size = [(h as u16).to_be_bytes(), (w as u16).to_be_bytes()].concat();
    part(0xc0, &[&[8][..], &size, &[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]].concat());
    for (class, both) in [DC, AC].iter().enumerate() {
        for (i, (counts, values)) in both.iter().enumerate() {
            part(0xc4, &[&[(class << 4 | i) as u8][..], &counts[..], values].concat());
        }
    }
    part(0xda, &[3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0]);

    let cos: [[f32; 8]; 8] = std::array::from_fn(|u| std::array::from_fn(|x| ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.).cos() * if u == 0 { 0.353_553_4 } else { 0.5 }));
    let (dc, ac) = (DC.map(codes), AC.map(codes));
    let mut bits = Bits { out, held: 0, n: 0 };
    let mut last = [0i32; 3];
    let mut code = |bits: &mut Bits, block: &[f32; 64], c: usize| {
        let kind = usize::from(c > 0);
        let t = turned(block, &cos);
        let q: [i32; 64] = std::array::from_fn(|i| (t[ZIGZAG[i]] / f32::from(tables[kind][ZIGZAG[i]])).round() as i32);
        let number = |bits: &mut Bits, v: i32, before: u8, codes: &[(u16, u8); 256]| {
            let len = (32 - v.unsigned_abs().leading_zeros()) as u8;
            let (code, n) = codes[(before << 4 | len) as usize];
            bits.put(code, n);
            bits.put(if v < 0 { (v - 1) as u16 } else { v as u16 }, len);
        };
        number(bits, q[0] - last[c], 0, &dc[kind]);
        last[c] = q[0];
        let mut zeros = 0;
        for &v in &q[1..] {
            if v == 0 {
                zeros += 1;
                continue;
            }
            while zeros > 15 {
                let (code, n) = ac[kind][0xf0];
                bits.put(code, n);
                zeros -= 16;
            }
            number(bits, v, zeros, &ac[kind]);
            zeros = 0;
        }
        if zeros > 0 {
            let (code, n) = ac[kind][0];
            bits.put(code, n);
        }
    };
    // brightness and colour of a pixel; past the edge the last one goes on
    let at = |x: usize, y: usize| -> [f32; 3] {
        let i = (y.min(h - 1) * w + x.min(w - 1)) * 3;
        let (r, g, b) = (f32::from(rgb[i]), f32::from(rgb[i + 1]), f32::from(rgb[i + 2]));
        [0.299 * r + 0.587 * g + 0.114 * b - 128., -0.1687 * r - 0.3313 * g + 0.5 * b, 0.5 * r - 0.4187 * g - 0.0813 * b]
    };
    for my in (0..h).step_by(16) {
        for mx in (0..w).step_by(16) {
            let all: Vec<[f32; 3]> = (0..256).map(|i| at(mx + i % 16, my + i / 16)).collect();
            for (bx, by) in [(0, 0), (8, 0), (0, 8), (8, 8)] {
                code(&mut bits, &std::array::from_fn(|i| all[(by + i / 8) * 16 + bx + i % 8][0]), 0);
            }
            for c in 1..3 {
                code(&mut bits, &std::array::from_fn(|i| {
                    let (x, y) = (i % 8 * 2, i / 8 * 2);
                    (all[y * 16 + x][c] + all[y * 16 + x + 1][c] + all[y * 16 + 16 + x][c] + all[y * 16 + 17 + x][c]) / 4.
                }), c);
            }
        }
    }
    bits.put(0x7f, 7);
    bits.out.extend([0xff, 0xd9]);
    bits.out
}

/// `rgb` no larger than `most` on its long side: each pixel the mean of those it stands for.
pub fn within(w: usize, h: usize, rgb: &[u8], most: usize) -> (usize, usize, Vec<u8>) {
    if w.max(h) <= most {
        return (w, h, rgb.to_vec());
    }
    let (nw, nh) = if w >= h { (most, (h * most / w).max(1)) } else { ((w * most / h).max(1), most) };
    let mut out = Vec::with_capacity(nw * nh * 3);
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            let mut sum = [0u32; 3];
            for sy in y0..y1 {
                for p in rgb[(sy * w + x0) * 3..(sy * w + x1) * 3].chunks_exact(3) {
                    (0..3).for_each(|c| sum[c] += u32::from(p[c]));
                }
            }
            let n = ((x1 - x0) * (y1 - y0)) as u32;
            out.extend(sum.map(|s| (s / n) as u8));
        }
    }
    (nw, nh, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With AGENT_JPEG_OUT=file the picture is written there, for the Mac's own reader (`sips -g all`).
    #[test]
    fn a_photo_becomes_a_small_jpeg() {
        let (w, h) = (330usize, 250usize);
        let rgb: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                let round = (x as f32 - 165.).hypot(y as f32 - 125.) < 70.;
                if round { [240, 90, 40] } else { [(x * 255 / w) as u8, (y * 255 / h) as u8, 120] }
            })
            .collect();
        let jpeg = encode(w, h, &rgb, 80);
        assert!(jpeg.starts_with(&[0xff, 0xd8, 0xff, 0xe0]) && jpeg.ends_with(&[0xff, 0xd9]));
        assert!(jpeg.len() < 14_000, "{}", jpeg.len());
        if let Ok(path) = std::env::var("AGENT_JPEG_OUT") {
            std::fs::write(path, &jpeg).unwrap();
        }
        let (nw, nh, small) = within(w, h, &rgb, 100);
        assert_eq!((nw, nh, small.len()), (100, 75, 100 * 75 * 3));
        assert!(small[(37 * 100 + 50) * 3] > 230, "the middle keeps its colour");
        assert_eq!(within(20, 10, &rgb[..600], 100).0, 20, "a small one stays as it is");
    }
}
