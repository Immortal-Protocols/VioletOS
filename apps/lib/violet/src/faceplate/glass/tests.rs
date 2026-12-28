use super::*;
use crate::faceplate::dark;

/// A page nobody could draw: every pixel is another colour, the same ones each time.
fn noise(w: usize, h: usize) -> Canvas {
    let mut cv = Canvas::new(w, h);
    let mut n = 0x9E37_79B9u32;
    for p in cv.px.iter_mut() {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *p = 0xFF00_0000 | (n >> 8);
    }
    cv
}
fn paper(page: Color) -> Canvas {
    let mut cv = Canvas::new(720, 400);
    cv.fill(cv.bounds(), page);
    cv
}
const AT: At = [37.5, 120.0, 600.0, 208.0];
const LENS: Lens = Lens { at: [200.0, 60.0, 448.0, 164.0], of: (330.0, 270.0), times: 1.25 };

/// The page, and what lies on it, as far as the canvas is clipped to.
fn lay(under: &mut Under, cv: &mut Canvas, page: &Canvas, black: bool) {
    let clip = cv.clip();
    cv.copy_rows(page, clip.y0, clip.y1);
    under.keep(cv, looks(AT).union(LENS.looks()));
    if black { body(cv, AT, dark::KEY, dark::EDGE, 1.0) } else { under.smoke(cv, AT, &SMOKE) }
    under.lens(cv, &LENS, true);
}

/// Any part of a page drawn alone is what it is on the page drawn whole, though something lay all round it already; and nothing round it is touched.
#[test]
fn a_part_drawn_alone_is_what_it_is_on_the_whole_page() {
    for black in [false, true] {
        let (page, mut under, mut whole) = (noise(720, 400), Under::default(), Canvas::new(720, 400));
        lay(&mut under, &mut whole, &page, black);
        for part in [Rect::new(300, 150, 340, 180), Rect::new(36, 118, 60, 140), Rect::new(280, 200, 330, 260), Rect::new(0, 0, 720, 130), Rect::new(599, 160, 601, 162), Rect::new(190, 50, 230, 110)] {
            let mut cv = Canvas::new(720, 400);
            cv.px.copy_from_slice(&whole.px);
            cv.set_clip(part);
            cv.fill(part, 0xFF12_AB34);
            lay(&mut under, &mut cv, &page, black);
            let other = (0..720 * 400).find(|i| cv.px[*i] != whole.px[*i]);
            assert_eq!(other.map(|i| (i % 720, i / 720)), None, "black {black}, part {part:?}");
        }
    }
}

/// Black is black, all of it, with nothing round it on a light page; on a dark one it is a step lighter than that, and one fine line runs along its edge.
#[test]
fn black_is_one_tone_and_has_a_fine_line_only_in_the_dark() {
    let at = [40.0, 120.0, 600.0, 208.0];
    let mut cv = paper(0xFFFF_FFFF);
    body(&mut cv, at, dark::BLACK, 0.0, 1.0);
    assert!((120..208).all(|y| (90..550).all(|x| cv.get(x, y) == dark::BLACK)) && (90..550).all(|x| cv.get(x, 119) & cv.get(x, 208) == 0xFFFF_FFFF));
    // (its ends are half circles: half way up it is as long as it is said to be, at its top it begins where the circle does)
    let grey = |x: i32, y: i32| cv.get(x, y) & 255;
    assert!(grey(39, 163) == 255 && grey(40, 163) <= 2 && grey(599, 163) <= 2 && grey(600, 163) == 255);
    assert!((40..70).all(|x| grey(x, 121) == 255) && grey(84, 121) == 0);
    let mut cv = paper(0xFF00_0000);
    body(&mut cv, at, dark::KEY, dark::EDGE, 1.0);
    let line = mix_w(dark::KEY, WHITE, (dark::EDGE * 256.0).round() as u32);
    let column: Vec<Color> = (119..=208).map(|y| cv.get(300, y)).collect();
    assert_eq!((column[0], column[1], column[2], column[87], column[88], column[89]), (0xFF00_0000, line, dark::KEY, dark::KEY, line, 0xFF00_0000));
    assert!((cv.get(40, 163) & 255).abs_diff(line & 255) <= 1, "round its ends, too");
}

/// It lies between the pixels as well as on them: a little larger, or carried by less than a pixel, it goes that far and not in steps. So nothing of it jumps as it comes to rest.
#[test]
fn it_never_goes_in_steps() {
    let mut was = None::<(f64, f64)>;
    for n in 0..40 {
        let by = n as f32 * 0.1;
        let mut cv = paper(0xFFFF_FFFF);
        body(&mut cv, [100.0 - by, 100.0 + by, 400.0 + by, 180.0 + by], dark::BLACK, 0.0, 1.0);
        let dark = |x: i32, y: i32| f64::from(255 - (cv.get(x, y) & 255)) / 255.0;
        let (wide, top) = ((0..720).map(|x| dark(x, 140)).sum::<f64>(), 200.0 - (0..200).map(|y| dark(250, y)).sum::<f64>());
        if let Some(w) = was {
            // (as near as eight bits a pixel can say it; in steps it would be nothing, nothing, two)
            assert!((wide - w.0 - 0.2).abs() < 0.04, "{n}: {} wider", wide - w.0);
        }
        assert!((top - 200.0 + 80.0).abs() < 0.02, "as high as it was");
        was = Some((wide, top));
    }
}

/// Smoke over a page of one tone has one tone, but for the light on its edges: dark on white, lighter than black on black. And white words can be read on it, whatever is under it.
#[test]
fn smoke_is_dark_on_white_and_light_on_black_and_white_words_can_be_read_on_it() {
    for (page, smoke, tone) in [(0xFFFF_FFFFu32, SMOKE, 45..52), (0xFF00_0000, SMOKE_DARK, 38..42)] {
        let (mut cv, mut under) = (paper(page), Under::default());
        under.keep(&cv, looks(AT));
        under.smoke(&mut cv, AT, &smoke);
        let row = |y: i32| (cv.get(300, y) & 255) as i32;
        assert!(tone.contains(&row(164)) && (145..185).all(|y| row(y) == row(164)), "{} {:?}", row(164), (145..185).map(row).collect::<Vec<_>>());
        assert!(row(121) > row(164) + 60 && row(206) > row(164) + 12, "a line of light above, a little below: {} {}", row(121), row(206));
        assert_eq!((cv.get(300, 119), cv.get(300, 209)), (page, page), "and nothing beside it");
    }
    for smoke in [SMOKE, SMOKE_DARK] {
        let lightest = smoke.own + 255 * smoke.keep / 256;
        assert!(lightest <= 96, "a picture of pure white is no lighter than that under it: {lightest}");
    }
}

/// What the phone's processor does at once is what one by one is meant.
#[test]
fn four_cells_at_once_are_the_same_as_one_by_one() {
    let mut n = 7u32;
    let mut next = || { n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); n >> 16 };
    for _ in 0..4000 {
        let (a, b): ([u16; 8], [u16; 8]) = (std::array::from_fn(|k| if k % 4 == 3 { 0xFF00 } else { next() as u16 }), std::array::from_fn(|k| if k % 4 == 3 { 0xFF00 } else { next() as u16 }));
        let (fx, fy) = (next() & 255, next() & 255);
        assert_eq!(four(&a, &b, fx, fy), four_one_by_one(&a, &b, fx, fy), "{a:?} {b:?} {fx} {fy}");
        let (a, b) = ([next() << 16 | next(), next() << 16 | next()], [next() << 16 | next(), next() << 16 | next()]);
        let (fx, fy) = (next() % 129, next() % 129);
        assert_eq!(between(a, b, fx, fy), between_one_by_one(a, b, fx, fy), "{a:08x?} {b:08x?} {fx} {fy}");
    }
    // (at both ends of the way it is the pixel itself)
    assert_eq!((between([0xFF10_2030, 0xFF40_5060], [0xFF70_8090, 0xFFA0_B0C0], 0, 128), between([0xFF10_2030, 0xFF40_5060], [0xFF70_8090, 0xFFA0_B0C0], 128, 0)), (0xFF70_8090, 0xFF40_5060));
}

/// In its middle a lens shows the place it is meant to, larger by what it says.
#[test]
fn a_lens_shows_what_it_stands_for_larger() {
    let mut page = paper(0xFFFF_FFFF);
    // two lines on either side of the place, 40 apart
    page.fill(Rect::new(309, 200, 311, 340), 0xFF00_0000);
    page.fill(Rect::new(349, 200, 351, 340), 0xFF00_0000);
    let (mut under, mut cv) = (Under::default(), Canvas::new(720, 400));
    cv.px.copy_from_slice(&page.px);
    under.keep(&cv, LENS.looks());
    under.lens(&mut cv, &LENS, false);
    let dark: Vec<i32> = (240..410).filter(|x| cv.get(*x, 112) & 255 < 128).collect();
    let (a, b) = (dark[0], dark[dark.len() - 1]);
    assert!((a + b + 1 - 648).abs() <= 1 && (b - a - 52).abs() <= 1, "{dark:?}");
    assert_eq!(cv.get(324, 112) & 255, 255, "between them it is the page");
}

/// For the eye: GLASS_SHEET=DIR writes five panes over the same words, on a white page and on a black one, as large as they are and enlarged; the first is the one that is used.
#[test]
fn five_panes_beside_each_other() {
    let Ok(dir) = std::env::var("GLASS_SHEET") else { return };
    let _look = crate::faceplate::look::hold_worn();
    let f = crate::faceplate::Typography::load();
    let style = crate::faceplate::Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: -0.008, uppercase: false };
    let panes = [
        PANE,
        Pane { rim: 14.0, bends: 12.0, veil: 0.0, light: 0.85, shade: 0.07, round: 0.0 },
        Pane { rim: 16.0, bends: 17.0, veil: 0.40, light: 0.85, shade: 0.10, round: 0.0 },
        Pane { rim: 12.0, bends: 9.0, veil: 0.0, light: 0.60, shade: 0.05, round: 0.03 },
        Pane { rim: 14.0, bends: 13.0, veil: 0.30, light: 0.85, shade: 0.10, round: 0.045 },
    ];
    let (w, h) = (360, 330);
    for (name, ground, ink, night) in [("light", 0xFFFF_FFFF, 0xFF00_0000, false), ("dark", 0xFF00_0000, 0xFFFF_FFFF, true)] {
        let mut sheet = Canvas::new(w * panes.len(), h);
        for (n, pane) in panes.iter().enumerate() {
            let mut cv = Canvas::new(720, h);
            cv.fill(cv.bounds(), ground);
            for (k, text) in ["Maps was open for two hours", "tenth of your battery. It does", "be open now: the way home", "well-known to you. Until eight"].into_iter().enumerate() {
                f.label(&mut cv, style, text, 24.0, 40.0 + 24.0 * k as f32, ink);
            }
            let film = Rect::new(48, 2 * 88, 2 * 90, 2 * 112);
            for y in film.y0..film.y1 {
                blend_slice_w(&mut cv.px[y as usize * 720..][film.x0 as usize..film.x1 as usize], ink, if night { 58 } else { 39 });
            }
            let (tall, wide) = (96.0, 256.0);
            let lens = Lens { at: [180.0 - wide / 2.0, 146.0 - tall, 180.0 + wide / 2.0, 146.0], of: (180.0, 200.0), times: 1.25 };
            let mut under = Under::default();
            under.keep(&cv, lens.looks());
            under.pane(&mut cv, &lens, night, pane);
            for y in 0..h {
                sheet.px[y * w * panes.len() + n * w..][..w].copy_from_slice(&cv.px[y * 720..][..w]);
            }
        }
        let mut out = format!("P6 {} {} 255\n", sheet.w, sheet.h).into_bytes();
        out.extend(sheet.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
        std::fs::write(format!("{dir}/panes-{name}.ppm"), out).unwrap();
    }
}

/// `cargo test --release -p violet how_long_glass_takes -- --ignored --nocapture`. A phone takes 10 to 15 times as long.
#[test]
#[ignore = "a measurement, not a check"]
fn how_long_glass_takes() {
    let (page, mut under, mut cv) = (noise(720, 1600), Under::default(), Canvas::new(720, 1600));
    cv.px.copy_from_slice(&page.px);
    let menu = [20.0, 400.0, 664.0, 488.0];
    let mut clock = |name: &str, draw: &mut dyn FnMut(&mut Under, &mut Canvas)| {
        let t = std::time::Instant::now();
        (0..400).for_each(|_| draw(&mut under, &mut cv));
        println!("{name}: {:.3} ms", t.elapsed().as_secs_f64() * 1000.0 / 400.0);
    };
    clock("black", &mut |_, cv| body(cv, menu, dark::BLACK, 0.0, 1.0));
    clock("black in the dark", &mut |_, cv| body(cv, menu, dark::KEY, dark::EDGE, 1.0));
    clock("smoke", &mut |under, cv| {
        under.keep(cv, looks(menu));
        under.smoke(cv, menu, &SMOKE);
    });
    clock("a lens", &mut |under, cv| {
        under.keep(cv, LENS.looks());
        under.lens(cv, &LENS, true);
    });
}
