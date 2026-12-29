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
