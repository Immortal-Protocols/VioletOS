//! A picture out of focus, as far as one likes, and back into it (an application's while it comes, arrival.rs).
//!
//! What is soft needs few dots. So there are seven copies of the picture, each further out of focus than the one before, from half its
//! size down to an eighth, and what is between two of them is made of both. They are no further apart than that nobody sees it: a
//! picture made that way is, beside one that was truly blurred that far, the same. A copy is made when it is first needed, or before
//! that while nothing moves (`make`), and none takes longer than a small part of a frame. A frame then is a picture of half its size made
//! larger, and close to the end the picture itself mixed into that.
//!
//! Every step of it is a mean of a few rows, or of a row and itself a little aside (`weigh`), rounded and not cut off: nothing gets darker
//! on the way.
use super::{
    blend::Across,
    pics::{H, W},
};
use crate::Color;
use std::cell::RefCell;

/// The copies: how often the picture is halved for it, and how often it goes through the filter after the one before it.
const COPIES: [(usize, usize); 7] = [(1, 0), (1, 1), (1, 2), (2, 1), (2, 4), (3, 3), (3, 11)];
/// The filter, and the one that halves.
const SOFT: [u16; 5] = [1, 4, 6, 4, 1];
const HALF: [u16; 6] = [1, 5, 10, 10, 5, 1];
/// Made larger, a dot is this much of the one it lies in, and of the one it lies next to.
const LARGE: [u16; 2] = [3, 1];

/// How far out of focus the picture is in each of them, 0 the picture itself: one standard deviation in its own pixels, squared. (What is
/// blurred twice is so by both together, counted that way. The filter makes 1 of it, halving 1.25, making larger 0.75, each in pixels of the size it works on.)
const SPREAD: [f32; COPIES.len() + 1] = {
    let (mut out, mut all, mut size, mut k) = ([0.0; COPIES.len() + 1], 0.0, 0, 0);
    while k < COPIES.len() {
        while size < COPIES[k].0 {
            all += 1.25 * (1 << (2 * size)) as f32;
            size += 1;
        }
        let px = (1 << (2 * size)) as f32;
        all += COPIES[k].1 as f32 * px;
        out[k + 1] = all + (px - 1.0) / 4.0;
        k += 1;
    }
    out
};

/// A picture so far out of focus (one standard deviation, in its own pixels) as a number: how many copies on it is, in 256ths of the way
/// from one to the next. 0: the picture itself. As long as this stays the same, so does what one sees.
pub fn step(blur: f32) -> u32 {
    let far = (blur * blur).min(SPREAD[COPIES.len()]);
    let k = (1..COPIES.len()).take_while(|k| SPREAD[*k] <= far).count();
    k as u32 * 256 + ((far - SPREAD[k]) / (SPREAD[k + 1] - SPREAD[k]) * 256.0).round() as u32
}

/// The copies of one picture.
pub struct Lens {
    /// Whose they are (pics.rs `Picture`), and how many of them are there.
    of: u64,
    made: usize,
    copies: [Vec<Color>; COPIES.len()],
    /// The step it is seen at. The picture at half its size as it is seen from the first copy on, and at which step that is; and as much
    /// room again.
    at: u32,
    now: Vec<Color>,
    seen: u32,
    room: Vec<Color>,
    /// How that half lies on a screen of another width than the picture's.
    across: Option<(usize, Across)>,
}

/// So many pictures can be out of focus at once: two, while a finger turns from one to the next.
const KEPT: usize = 2;
thread_local! {
    /// The lenses that were used last. (Their memory is used again for the next picture: fresh memory is dear on a phone, see faceplate/focus.rs.)
    static LENSES: RefCell<Vec<Lens>> = const { RefCell::new(Vec::new()) };
}

impl Lens {
    /// The one for picture `of`, with the copies it has already. It is given back when it is not used any more (`back`).
    pub fn of(of: u64) -> Lens {
        LENSES.with_borrow_mut(|all| {
            if let Some(at) = all.iter().position(|l| l.of == of) {
                return all.remove(at);
            }
            let new = || Lens { of, made: 0, copies: Default::default(), at: 0, now: Vec::new(), seen: 0, room: Vec::new(), across: None };
            let mut lens = if all.len() < KEPT { new() } else { all.remove(0) };
            (lens.of, lens.made, lens.seen) = (of, 0, 0);
            lens
        })
    }
    pub fn back(self) {
        LENSES.with_borrow_mut(|all| all.push(self));
    }

    /// Make the next copy of `px`, the picture. False: they are all there.
    pub fn make(&mut self, px: &[Color]) -> bool {
        let k = self.made;
        let Some(&(size, passes)) = COPIES.get(k) else { return false };
        let (w, h) = (W >> size, H >> size);
        let (before, rest) = self.copies.split_at_mut(k);
        let (from, was) = before.last().map_or((px, 0), |last| (&last[..], COPIES[k - 1].0));
        let copy = &mut rest[0];
        copy.resize(w * h, 0);
        if size > was { halve(from, 2 * w, copy) } else { copy.copy_from_slice(from) }
        self.room.resize((W / 2) * (H / 2), 0);
        for _ in 0..passes {
            soften(copy, w, &mut self.room[..w * h]);
        }
        self.made += 1;
        self.made < COPIES.len()
    }

    /// From now on `px`, the picture, is seen at this step, on a screen `wide` pixels wide.
    pub fn turn(&mut self, px: &[Color], step: u32, wide: usize) {
        if wide != W && self.across.as_ref().is_none_or(|a| a.0 != wide) {
            let far = (W as i64 / 2 << 16) / wide as i64;
            self.across = Some((wide, Across::new(wide, far / 2 - (1 << 15), far, W / 2)));
        }
        self.at = step;
        let (k, w) = ((step / 256) as usize, (step % 256) as u16);
        while self.made < k + usize::from(w > 0) {
            self.make(px);
        }
        if k == 0 || std::mem::replace(&mut self.seen, step) == step {
            return;
        }
        // the two it is between, at the size of the larger one, and that as large as half the picture
        let (mut size, a) = (COPIES[k - 1].0, &self.copies[k - 1]);
        self.now.resize((W / 2) * (H / 2), 0);
        self.room.resize((W / 2) * (H / 2), 0);
        let now = &mut self.now[..a.len()];
        match self.copies.get(k).filter(|_| w > 0) {
            None => now.copy_from_slice(a),
            Some(b) if b.len() == a.len() => weigh(now, [a, b], [256 - w, w]),
            Some(b) => {
                let b_large = &mut self.room[..a.len()];
                enlarge(b, W >> (size + 1), b_large);
                weigh(now, [a, b_large], [256 - w, w]);
            }
        }
        while size > 1 {
            enlarge(&self.now[..(W >> size) * (H >> size)], W >> size, &mut self.room[..(W >> (size - 1)) * (H >> (size - 1))]);
            std::mem::swap(&mut self.now, &mut self.room);
            size -= 1;
        }
    }

    /// Row `y` of it as it is seen now, on that screen; `own` is the picture at the screen's size, for what is close to it.
    pub fn row(&self, own: &[Color], y: usize, out: &mut [Color]) {
        let half = if self.at < 256 { &self.copies[0] } else { &self.now };
        match &self.across {
            Some((wide, across)) if *wide == out.len() => {
                // (between two rows of the half, and there between two pixels)
                let high = own.len() / wide;
                let v = (((2 * y + 1) * (H / 2) * 128) / high).saturating_sub(128);
                let (r, f, mut line) = ((v >> 8) as isize, (v & 255) as u16, [0; W / 2 + 1]);
                weigh(&mut line[..W / 2], [row_of(half, W / 2, r), row_of(half, W / 2, r + 1)], [256 - f, f]);
                line[W / 2] = line[W / 2 - 1];
                across.draw(out, 0, &line);
            }
            _ => larger(half, W / 2, y, out),
        }
        if self.at < 256 {
            let (n, w, mut soft) = (out.len(), self.at as u16, [0; crate::W]);
            soft[..n].copy_from_slice(out);
            weigh(out, [&own[y * n..(y + 1) * n], &soft[..n]], [256 - w, w]);
        }
    }
}

/// Every byte of `out` is the mean of those in `rows` at its place, by these weights (together a power of two, 256 at the most).
#[inline(always)]
fn weigh<const N: usize>(out: &mut [Color], rows: [&[Color]; N], by: [u16; N]) {
    let (n, all) = (out.len(), by.iter().sum::<u16>());
    assert!(all.is_power_of_two() && all <= 256 && rows.iter().all(|r| r.len() >= n));
    if let Some(alone) = by.iter().position(|b| *b == 256) {
        return out.copy_from_slice(&rows[alone][..n]);
    }
    // (every row is `n` pixels long at least, and every weight fits into a byte)
    let (rows, out) = (rows.map(|r| r.as_ptr().cast::<u8>()), out.as_mut_ptr().cast::<u8>());
    for i in unsafe { by_sixteens(out, rows, by, all.trailing_zeros(), 4 * n) }..4 * n {
        let sum: u16 = (0..N).map(|k| u16::from(unsafe { *rows[k].add(i) }) * by[k]).sum();
        unsafe { *out.add(i) = (sum + all / 2 >> all.trailing_zeros()) as u8 };
    }
}
/// The whole sixteens of `n` bytes at once, and how many bytes those were: none where there is nothing to do it with. (By hand, as in
/// blend.rs: the applications are built small, and then the compiler does not do it. It is five times as fast.)
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
#[inline(always)]
unsafe fn by_sixteens<const N: usize>(out: *mut u8, rows: [*const u8; N], by: [u16; N], shift: u32, n: usize) -> usize {
    use core::arch::aarch64::*;
    let (n, by, back) = (n & !15, by.map(|b| vdup_n_u8(b as u8)), vdupq_n_s16(-(shift as i16)));
    for i in (0..n).step_by(16) {
        let (mut low, mut high) = (vdupq_n_u16(0), vdupq_n_u16(0));
        for k in 0..N {
            let row = vld1q_u8(rows[k].add(i));
            low = vmlal_u8(low, vget_low_u8(row), by[k]);
            high = vmlal_u8(high, vget_high_u8(row), by[k]);
        }
        // (rounded, and back into a byte each)
        vst1q_u8(out.add(i), vcombine_u8(vmovn_u16(vrshlq_u16(low, back)), vmovn_u16(vrshlq_u16(high, back))));
    }
    n
}
#[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
unsafe fn by_sixteens<const N: usize>(_: *mut u8, _: [*const u8; N], _: [u16; N], _: u32, _: usize) -> usize {
    0
}

/// `line` with its first and last pixels again before and behind it, two of each: what lies beside a picture is what is at its edge.
fn at_its_ends(line: &mut [Color]) {
    let n = line.len();
    (line[0], line[1]) = (line[2], line[2]);
    (line[n - 2], line[n - 1]) = (line[n - 3], line[n - 3]);
}
/// Row `y` of a picture `w` wide, or the one at its edge.
fn row_of(px: &[Color], w: usize, y: isize) -> &[Color] {
    let y = y.clamp(0, (px.len() / w) as isize - 1) as usize;
    &px[y * w..(y + 1) * w]
}

/// A picture `w` wide once through the filter; `room` is as large.
fn soften(px: &mut [Color], w: usize, room: &mut [Color]) {
    let mut line = [0; W + 4];
    let line = &mut line[..w + 4];
    for (y, out) in room.chunks_exact_mut(w).enumerate() {
        weigh(&mut line[2..w + 2], std::array::from_fn::<_, 5, _>(|k| row_of(px, w, y as isize + k as isize - 2)), SOFT);
        at_its_ends(line);
        weigh(out, std::array::from_fn::<_, 5, _>(|k| &line[k..k + w]), SOFT);
    }
    px.copy_from_slice(room);
}

/// A picture `w` wide at half its size.
fn halve(px: &[Color], w: usize, out: &mut [Color]) {
    let (mut line, mut even, mut odd) = ([0; W + 4], [0; W / 2 + 2], [0; W / 2 + 2]);
    let line = &mut line[..w + 4];
    for (y, out) in out.chunks_exact_mut(w / 2).enumerate() {
        weigh(&mut line[2..w + 2], std::array::from_fn::<_, 6, _>(|k| row_of(px, w, 2 * y as isize + k as isize - 2)), HALF);
        at_its_ends(line);
        for ((two, e), o) in line.chunks_exact(2).zip(&mut even).zip(&mut odd) {
            (*e, *o) = (two[0], two[1]);
        }
        let n = w / 2;
        weigh(out, [&even[..n], &odd[..n], &even[1..n + 1], &odd[1..n + 1], &even[2..n + 2], &odd[2..n + 2]], HALF);
    }
}

/// A picture `w` wide at twice its size.
fn enlarge(px: &[Color], w: usize, out: &mut [Color]) {
    out.chunks_exact_mut(2 * w).enumerate().for_each(|(y, out)| larger(px, w, y, out));
}
/// Row `y` of it: each dot lies between the four next to it.
fn larger(px: &[Color], w: usize, y: usize, out: &mut [Color]) {
    let (mut line, mut left, mut right) = ([0; W / 2 + 4], [0; W / 2], [0; W / 2]);
    let (line, near) = (&mut line[..w + 4], (y / 2) as isize);
    weigh(&mut line[2..w + 2], [row_of(px, w, near), row_of(px, w, if y % 2 == 0 { near - 1 } else { near + 1 })], LARGE);
    at_its_ends(line);
    let (left, right) = (&mut left[..w], &mut right[..w]);
    weigh(left, [&line[2..w + 2], &line[1..w + 1]], LARGE);
    weigh(right, [&line[2..w + 2], &line[3..w + 3]], LARGE);
    for ((two, l), r) in out.chunks_exact_mut(2).zip(left).zip(right) {
        (two[0], two[1]) = (*l, *r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All of `px` as it is seen at a step.
    fn seen(lens: &mut Lens, px: &[Color], at: u32) -> Vec<Color> {
        let mut out = vec![0; W * H];
        lens.turn(px, at, W);
        out.chunks_exact_mut(W).enumerate().for_each(|(y, row)| lens.row(px, y, row));
        out
    }
    /// A picture of hard edges: bars, dots of one pixel, and colours that fill nothing.
    fn harsh() -> Vec<Color> {
        (0..W * H).map(|i| {
            let (x, y) = (i % W, i / W);
            let c = match y / 160 { 0 => x / 7 % 2 * 255, 1 => (x * 7 + y * 13) % 11 / 10 * 255, 2 => y / 3 % 2 * 200, 3 => x * 255 / W, _ => usize::from(x > 200) * 255 } as u32;
            0xFE00_0000 | c << 16 | (255 - c) << 8 | (x / 40 % 2 * 255) as u32
        }).collect()
    }
    fn far(a: &[Color], b: &[Color]) -> u32 {
        a.iter().zip(b).flat_map(|(a, b)| [0, 8, 16].map(|s| (a >> s & 255).abs_diff(b >> s & 255))).max().unwrap()
    }

    #[test]
    fn a_step_is_as_far_out_of_focus_as_it_says() {
        assert_eq!((step(0.0), step(0.04), step(1000.0)), (0, 0, 7 * 256));
        assert!((0..400).map(|n| step(n as f32 * 0.1)).collect::<Vec<_>>().windows(2).all(|w| w[1] >= w[0]));
        assert!(SPREAD.windows(2).skip(1).all(|w| (w[1] / w[0]).sqrt() < 1.8) && (32.0..32.5).contains(&SPREAD[7].sqrt()), "{:?}", SPREAD.map(f32::sqrt));
        // a white bar on black, 40 wide: what it spreads beyond that is what was asked for
        let bar: Vec<Color> = (0..W * H).map(|i| if (160..200).contains(&(i % W)) { 0xFEFF_FFFF } else { 0xFE00_0000 }).collect();
        let mut lens = Lens::of(1);
        for blur in [0.5f32, 1.0, 1.41, 2.0, 3.0, 3.74, 5.0, 8.0, 12.0, 17.0, 22.0] {
            let all = seen(&mut lens, &bar, step(blur));
            let row = &all[400 * W..401 * W];
            let (mut sum, mut mean, mut square) = (0.0, 0.0, 0.0);
            for (x, p) in row.iter().enumerate() {
                let (x, v) = (x as f64, (p & 255) as f64);
                (sum, mean, square) = (sum + v, mean + v * x, square + v * x * x);
            }
            let (mean, square) = (mean / sum, square / sum);
            let own = (square - mean * mean - (40.0 * 40.0 - 1.0) / 12.0).max(0.0).sqrt();
            assert!((own - blur as f64).abs() < 0.12 + 0.05 * blur as f64 && (mean - 179.5).abs() < 0.2, "{blur}: {own}, its middle at {mean}");
        }
    }

    /// From the picture itself all the way out nothing jumps, not even where one copy takes over from another; nothing gets darker, and a
    /// colour that fills everything stays what it is.
    #[test]
    fn it_goes_out_of_focus_without_a_step_and_no_light_is_lost() {
        let px = harsh();
        let mut lens = Lens::of(2);
        let light = |px: &[Color]| px.iter().map(|p| (p & 255) as f64 + (p >> 8 & 255) as f64 + (p >> 16 & 255) as f64).sum::<f64>() / (3 * W * H) as f64;
        let whole = light(&px);
        let mut last = px.clone();
        for at in (1..=64).chain((72..7 * 256).step_by(8)).chain([255, 256, 257]).chain([511, 512, 513]).chain([1023, 1024, 1025, 7 * 256 - 1, 7 * 256]) {
            let now = seen(&mut lens, &px, at);
            assert!(now.iter().all(|p| p >> 24 == 0xFE), "it stays a picture");
            assert!((light(&now) - whole).abs() < 1.2, "{at}: {} of {whole}", light(&now));
            if at <= 64 {
                assert!(far(&now, &last) <= 2, "{at}: {}", far(&now, &last));
            }
            last = now;
        }
        for at in [255, 511, 767, 1023, 1279, 1535] {
            let (a, b) = (seen(&mut lens, &px, at), seen(&mut lens, &px, at + 1));
            assert!(far(&a, &b) <= 2, "from {at} to the next: {}", far(&a, &b));
        }
        let grey = vec![0xFE80_4020; W * H];
        let mut lens = Lens::of(3);
        assert!([1, 200, 256, 700, 1500, 1792].iter().all(|at| seen(&mut lens, &grey, *at) == grey));
    }

    /// On a screen of another size it is that picture, softly: close to it it is what that size shows, and far from it what the picture's
    /// own size does.
    #[test]
    fn a_screen_of_another_size_shows_the_same() {
        let picture = super::super::pics::Picture::of(harsh());
        let (own, whole) = (picture.at(312, 693), picture.at(W, H));
        let mut lens = Lens::of(31);
        let mut on = |at: u32| {
            let mut out = vec![0; 312 * 693];
            lens.turn(&whole, at, 312);
            out.chunks_exact_mut(312).enumerate().for_each(|(y, row)| lens.row(&own, y, row));
            out
        };
        assert!(far(&on(1), &own) <= 2, "its first step is no other picture");
        for at in [255, 511, 1023] {
            assert!(far(&on(at), &on(at + 1)) <= 2, "{at}");
        }
        for at in [300, 700, 1300] {
            let (small, mut large) = (on(at), vec![0; W * H]);
            lens_at(&whole, at, &mut large);
            // (the bars are as wide as this is soft: where the picture is even, both show the same)
            for (x, y) in [(20, 600), (100, 640), (250, 660), (160, 500), (30, 560)] {
                let (a, b) = (small[y * 312 + x], large[(y as f32 / 693.0 * 800.0) as usize * W + (x as f32 / 312.0 * 360.0) as usize]);
                assert!(far(&[a], &[b]) <= 6, "{at}: {a:x} {b:x} at {x} {y}");
            }
        }
    }
    fn lens_at(px: &[Color], at: u32, out: &mut [Color]) {
        let mut lens = Lens::of(32);
        out.copy_from_slice(&seen(&mut lens, px, at));
    }

    #[test]
    fn a_mean_is_the_same_by_sixteens_and_one_by_one() {
        let row = |k: u32| (0..37u32).map(|i| (i * 7919 + k * 104_729).wrapping_mul(2_654_435_761)).collect::<Vec<Color>>();
        let rows: [Vec<Color>; 6] = std::array::from_fn(|k| row(k as u32));
        let byte = |c: Color, k: usize| (c >> (8 * k) & 255) as f64;
        fn check<const N: usize>(rows: [&[Color]; N], by: [u16; N], byte: &dyn Fn(Color, usize) -> f64) {
            let mut out = [0; 37];
            weigh(&mut out, rows, by);
            for (i, o) in out.iter().enumerate() {
                for k in 0..4 {
                    let want = (0..N).map(|r| byte(rows[r][i], k) * by[r] as f64).sum::<f64>() / by.iter().sum::<u16>() as f64;
                    assert_eq!(byte(*o, k), (want + 0.5).floor(), "{i} {k} by {by:?}");
                }
            }
        }
        check(std::array::from_fn::<_, 5, _>(|k| &rows[k][..]), SOFT, &byte);
        check(std::array::from_fn::<_, 6, _>(|k| &rows[k][..]), HALF, &byte);
        for by in [LARGE, [255, 1], [1, 255], [128, 128], [256, 0], [0, 256]] {
            check([&rows[0][..], &rows[1][..]], by, &byte);
        }
    }

    #[test]
    fn a_lens_remembers_whose_it_is_and_two_can_be_used_at_once() {
        let (a, b) = (harsh(), vec![0xFE12_3456; W * H]);
        for (of, px) in [(11, &a), (12, &b)] {
            let mut lens = Lens::of(of);
            while lens.make(px) {}
            lens.back();
        }
        let (one, two) = (Lens::of(11), Lens::of(12));
        assert_eq!((one.made, two.made), (7, 7), "both are there still");
        one.back();
        two.back();
        // a third takes the place of the one that was used longest ago, and begins anew
        let mut third = Lens::of(13);
        assert_eq!(third.made, 0);
        assert!(seen(&mut third, &b, 900) == b);
        third.back();
        assert_eq!((Lens::of(12).made, Lens::of(11).made), (7, 0));
    }

    /// LENS_CLOCK=1 cargo test -p violet --release lens -- --nocapture: how long each copy takes, and a frame at each of them.
    #[test]
    fn how_long_it_takes() {
        if std::env::var_os("LENS_CLOCK").is_none() {
            return;
        }
        let px = harsh();
        let mut lens = Lens::of(21);
        let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.0;
        for k in 0..COPIES.len() {
            let t = std::time::Instant::now();
            lens.make(&px);
            println!("copy {k}: {:.2} ms", ms(t));
        }
        for at in [40, 300, 600, 900, 1100, 1400, 1700] {
            let t = std::time::Instant::now();
            let mut out = vec![0; W];
            for n in 0..50 {
                lens.turn(&px, at + n % 2, W);
                (0..H).for_each(|y| lens.row(&px, y, std::hint::black_box(&mut out)));
            }
            println!("a frame at {at}: {:.2} ms", ms(t) / 50.0);
        }
    }
}
