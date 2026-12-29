use super::*;

fn flat(c: Color) -> Canvas {
    let mut p = Canvas::new(crate::W, crate::H);
    p.px.fill(c);
    p
}

#[test]
fn a_box_grows_until_it_is_the_page_and_shrinks_into_itself_again() {
    // the page under it: a grey row on white; the page: white with a black part
    let mut under = flat(0xFFFFFFFF);
    st::tile(&mut under, 8.0, 300.0, 344.0, 72.0, st::TILE);
    under.fill(st::rect(100.0, 330.0, 40.0, 10.0), 0xFF000000);
    let mut page = flat(0xFFFFFFFF);
    page.fill(st::rect(0.0, 100.0, 360.0, 50.0), 0xFF000000);
    let from = Origin::row([8.0, 300.0, 344.0, 72.0]);
    let mut c = flat(1);
    Window::page(from, 1.0).draw(&mut c, &page, &under);
    let at = |c: &Canvas, x: f32, y: f32| c.px[(y * SCALE) as usize * crate::W + (x * SCALE) as usize];
    assert_eq!([at(&c, 180.0, 120.0), at(&c, 0.0, 400.0), at(&c, 359.5, 400.0), at(&c, 180.0, 700.0)], [at(&page, 180.0, 120.0), 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF], "it is the page");
    Window::page(from, 0.0).draw(&mut c, &page, &under);
    let off = c.px.iter().zip(under.px.iter()).filter(|(a, b)| (0..3).any(|k| ((*a >> (8 * k) & 255) as i32 - (*b >> (8 * k) & 255) as i32).abs() > 24)).count();
    assert!(off < 60, "it is the row, all but its rim: {off}");
    // (a grey on white is off by fifteen at the most: the rim of a row is within half of that)
    let rim = c.px.iter().zip(under.px.iter()).map(|(a, b)| ((*a & 255) as i32 - (*b & 255) as i32).abs()).max().unwrap();
    assert!(rim <= 8, "{rim}");
    // half way: larger than the row, smaller than the page, the rest of the page under it a little darker
    Window::page(from, 0.5).draw(&mut c, &page, &under);
    assert_eq!((at(&c, 180.0, 100.0), at(&c, 180.0, 790.0)), (0xFFD6D6D6, 0xFFD6D6D6), "sixteen of a hundred darker");
    assert!(at(&c, 180.0, 200.0) >> 16 & 255 > 0xF0 && at(&c, 180.0, 500.0) >> 16 & 255 > 0xF0, "the box is over what was there");
}

/// Version 12's shape: it is the row at the one end and the page at the other, its middle goes ahead, it never leaves the glass
/// on its way there, and what was touched goes along with it.
#[test]
fn a_shape_goes_from_the_box_to_the_page() {
    let mut under = flat(0xFFFFFFFF);
    st::tile(&mut under, 8.0, 300.0, 344.0, 72.0, st::TILE);
    under.fill(st::rect(100.0, 330.0, 40.0, 10.0), 0xFF000000);
    let mut page = flat(0xFF000000);
    page.fill(st::rect(0.0, 100.0, 360.0, 50.0), 0xFFFFFFFF);
    let from = Origin::row([8.0, 300.0, 344.0, 72.0]);
    let mut c = flat(1);
    let at = |c: &Canvas, x: f32, y: f32| c.px[(y * SCALE) as usize * crate::W + (x * SCALE) as usize];
    Window::shape(from, 1.0, 1.0, 1.0, 0xFF000000).draw(&mut c, &page, &under);
    assert_eq!([at(&c, 180.0, 120.0), at(&c, 0.0, 400.0), at(&c, 359.5, 400.0), at(&c, 180.0, 700.0)], [0xFFFFFFFF, 0xFF000000, 0xFF000000, 0xFF000000], "it is the page");
    Window::shape(from, 0.0, 0.0, 0.0, 0xFF000000).draw(&mut c, &page, &under);
    let off = c.px.iter().zip(under.px.iter()).filter(|(a, b)| (0..3).any(|k| ((*a >> (8 * k) & 255) as i32 - (*b >> (8 * k) & 255) as i32).abs() > 24)).count();
    assert!(off < 60, "it is the row, all but its rim: {off}");
    // its middle is half way down while it is hardly larger: the dark bar that stood in the row went along
    Window::shape(from, 0.5, 0.05, 0.05, 0xFF000000).draw(&mut c, &page, &under);
    assert!(at(&c, 120.0, 335.0 + 32.0) & 255 < 0x40, "what was touched goes with it");
    assert!(at(&c, 30.0, 304.0) & 255 < 0xF0, "and stands there still for whoever does not say that it left");
    Window::shape(from, 0.5, 0.05, 0.05, 0xFF000000).leaves(0xFFFFFFFF).draw(&mut c, &page, &under);
    assert!(at(&c, 30.0, 304.0) & 255 > 0xF0, "nothing is left at its place");
    for (place, size) in [(0.2, 0.05), (0.6, 0.3), (0.95, 0.8), (0.4, 0.1), (0.7, 0.3)] {
        let w = Window::shape(from, place, size, 0.5, 0xFF000000);
        assert!(w.r[0] >= -0.01 && w.r[1] >= -0.01 && w.r[2] <= 360.01 && w.r[3] <= 800.01, "{:?}", w.r);
        assert!(w.corner >= from.corner && w.corner <= (w.r[2] - w.r[0]).min(w.r[3] - w.r[1]) / 2.0 + 0.01);
    }
}

#[test]
fn a_page_comes_up_where_the_phone_is_on_its_way() {
    let (page, under) = (flat(0xFF000000), flat(0xFFFFFFFF));
    let mut c = flat(1);
    let mut at = |light: f32| {
        fade(&mut c, &page, &under, light);
        assert!(c.px.iter().all(|q| *q == c.px[0]));
        c.px[0] & 255
    };
    assert_eq!([-1.0, 1.0].map(&mut at), [255, 0]);
    // never anything of both, and never nothing: as much as is seen is all of one of them
    for k in -20..=20 {
        let light = k as f32 / 20.0;
        assert!((left(light) == 0.0) != (there(light) == 0.0) && left(light) + there(light) >= HINT - 1e-4);
    }
    let all: Vec<u32> = (0..=20).map(|k| at(k as f32 / 20.0)).collect();
    assert!(all.windows(2).all(|w| w[1] <= w[0]), "{all:?}");
    let mut c = flat(1);
    change(&mut c, &under, &page, 0.0, 28, [0, crate::H]);
    assert!(c.px.iter().all(|q| *q == 0xFFFFFFFF));
    change(&mut c, &under, &page, 1.0, 28, [0, 100]);
    assert_eq!((c.px[0], c.px[100 * crate::W]), (0xFF000000, 0xFFFFFFFF));
}

/// Never is anything of both pages seen, and what stands in the same place on both does not blink: only what is written on it changes.
#[test]
fn one_page_comes_when_the_other_is_gone() {
    let mut old = flat(0xFF00_0000);
    old.fill(Rect::new(100, 100, 300, 140), 0xFFFF_FFFF);
    let mut new = flat(0xFF00_0000);
    new.fill(Rect::new(400, 100, 600, 140), 0xFFFF_FFFF);
    // (a key at the same place on both, with another sign)
    let place = Rect::new(20, 80, 100, 160);
    let mut bare = Canvas::new(80, 80);
    bare.px.fill(0xFF23_2323);
    for (page, x) in [(&mut old, 40), (&mut new, 60)] {
        page.fill(place, 0xFF23_2323);
        page.fill(Rect::new(x, 100, x + 10, 140), 0xFFEC_ECEC);
    }
    let mut c = Canvas::new(crate::W, crate::H);
    for seen in [[1.0, 0.0], [0.6, 0.0], [0.02, 0.0], [0.0, 0.0], [0.0, 0.3], [0.0, 1.0]] {
        c.copy_rows(&new, 0, crate::H as i32);
        c.fill(Rect::new(0, 1500, 720, 1600), 0xFF17_1717);
        through(&mut c, &old, seen, 1500, &[(place, &bare)]);
        let at = |x: i32, y: i32| c.get(x, y) & 255;
        let near = |is: u32, share: f32, of: f32| (is as f32 - share * of).abs() <= 2.0;
        assert!(near(at(200, 120), seen[0], 255.0) && near(at(500, 120), seen[1], 255.0), "{seen:?}: {} {}", at(200, 120), at(500, 120));
        assert!((0x22..=0x23).contains(&at(90, 90)), "{seen:?}: the key's ground stands: {:x}", at(90, 90));
        assert!(near(at(45, 120) - 0x22, seen[0], 201.0) && near(at(65, 120) - 0x22, seen[1], 201.0), "{seen:?}: its signs {:x} {:x}", at(45, 120), at(65, 120));
        assert_eq!(at(360, 1550), 0x17, "what is below stays as it is");
    }
}

#[test]
fn what_lies_over_a_page_lets_go_of_a_phone_that_leaves_it() {
    let (mut c, mut was) = (flat(0xFF000000), Vec::new());
    let area = Rect::new(100, 200, 400, 2000);
    let mut at = |there: f32| {
        c.fill(c.bounds(), 0xFF000000);
        laid(&mut c, &mut was, area, there, |c| c.fill(c.bounds(), 0xFFFFFFFF));
        assert_eq!((c.px[199 * crate::W + 200], c.px[300 * crate::W + 99], c.px[300 * crate::W + 400]), (0xFF000000, 0xFF000000, 0xFF000000), "nowhere else");
        c.px[1599 * crate::W + 399] & 255
    };
    assert_eq!((at(0.0), at(1.0)), (0, 255));
    assert!((120..136).contains(&at(0.5)));
}

/// A box that was round is that again when it lands, and its rim with it (black on white, so that one sees it): the word at the end of a row, a round key.
#[test]
fn what_is_round_lands_round() {
    let page = flat(0xFFFFFFFF);
    for at in [[304.0, 36.0, 44.0, 44.0], [250.0, 300.0, 86.0, 40.0]] {
        let mut under = flat(0xFFFFFFFF);
        under.round_rect(st::rect(at[0], at[1], at[2], at[3]), at[3] / 2.0 * SCALE, 0xFF000000);
        let from = Origin { at, corner: at[3] / 2.0, fill: 0xFF000000 };
        let mut c = flat(1);
        Window::page(from, 0.0).draw(&mut c, &page, &under);
        let off = c.px.iter().zip(under.px.iter()).map(|(a, b)| ((*a & 255) as i32 - (*b & 255) as i32).abs()).max().unwrap();
        // (their edges are softened in two ways, that differ by a quarter of a pixel)
        assert!(off <= 80, "{at:?}: {off}");
    }
}

/// A frame says all of what is to be seen, whatever the one before had there: also where the box ends within a pixel.
#[test]
fn nothing_of_the_last_frame_stays() {
    let mut under = flat(0xFFFFFFFF);
    st::tile(&mut under, 8.0, 300.0, 344.0, 72.0, st::TILE);
    let page = flat(0xFFFFFFFF);
    let from = Origin::row([8.0, 300.0, 344.0, 72.0]);
    for k in 0..=60 {
        let w = Window::page(from, k as f32 / 60.0);
        let (mut a, mut b) = (flat(0xFF000000), flat(0xFFFF0000));
        w.draw(&mut a, &page, &under);
        w.draw(&mut b, &page, &under);
        assert_eq!(a.px.iter().zip(b.px.iter()).position(|(a, b)| a != b).map(|i| (i % crate::W, i / crate::W)), None, "at {k} of 60");
    }
}

/// (The audit of 28 December: a page that came out of a row stood at its full size and the box was a hole over it, letters cut at three of its sides.) What is on the page goes with the box: as large as that is wide and from its top on, in
/// every picture, and what was touched is gone before anything of it is there.
#[test]
fn a_page_is_carried_by_its_box() {
    let under = flat(0xFFFF_FFFF);
    let mut page = flat(0xFFFF_FFFF);
    // (two marks, left and right near its top)
    for x in [40, 660] {
        page.fill(Rect::new(x, 160, x + 20, 180), 0xFF00_0000);
    }
    for from in [Origin::row([12.0, 500.0, 336.0, 64.0]), Origin::row([126.0, 520.0, 108.0, 60.0]), Origin::pill([250.0, 300.0, 86.0, 40.0])] {
        let mut was: Option<[f32; 4]> = None;
        for k in 6..=20 {
            let w = Window::page(from, k as f32 / 20.0);
            let mut c = flat(1);
            w.draw(&mut c, &page, &under);
            let r = w.r.map(|v| v * SCALE);
            let size = (r[2] - r[0]) / 720.0;
            let mark = |x: f32| {
                let (at, y) = ((r[0] + (x + 10.0) * size) as i32, (r[1] + 170.0 * size) as i32);
                assert!(c.get(at, y) & 255 < 0xC0, "{from:?} {k}: at {at} {y}: {:08x}", c.get(at, y));
                at as f32
            };
            let (a, b) = (mark(40.0), mark(660.0));
            assert!(a > r[0] && b < r[2]);
            if let Some(was) = was {
                assert!((0..4).all(|i| (r[i] - was[i]).abs() < 80.0));
            }
            was = Some(r);
        }
        for k in 0..=20 {
            let w = Window::page(from, k as f32 / 20.0);
            assert!((w.there == 0.0) != (w.ghost.1 == 0.0) && w.there + w.ghost.1 >= HINT - 1e-4, "{k}");
        }
    }
}

/// How long a frame of each takes: cargo test -p violet --release shop::turn -- --nocapture, with PICS_CLOCK=1.
#[test]
fn how_long_a_frame_takes() {
    if std::env::var_os("PICS_CLOCK").is_none() {
        return;
    }
    let (page, under) = (flat(0xFFFAFAFA), flat(0xFFF0F0F0));
    let mut c = flat(1);
    let clock = |what: &str, f: &mut dyn FnMut()| {
        let t = Instant::now();
        (0..100).for_each(|_| f());
        println!("{what}: {:.2} ms", t.elapsed().as_secs_f64() * 10.0);
    };
    clock("side by side", &mut || beside(&mut c, Some(&page), Some(&under), 300, [0, crate::H], st::GROUND));
    clock("from the right", &mut || compose(&mut c, &page, &under, 300.0));
    clock("a page comes up", &mut || fade(&mut c, &page, &under, 0.3));
    clock("a box grows", &mut || Window::page(Origin::row([8.0, 300.0, 344.0, 72.0]), 0.5).draw(&mut c, &page, &under));
}

#[test]
fn two_pages_stand_side_by_side_and_past_them_is_the_ground() {
    let page = |c: u32| {
        let mut p = Canvas::new(crate::W, crate::H);
        // (each column tells which it is)
        (0..p.px.len()).for_each(|i| p.px[i] = c | (i % crate::W) as u32);
        p
    };
    let (a, b) = (page(0xFF10_0000), page(0xFF20_0000));
    let mut c = Canvas::new(crate::W, crate::H);
    let mut at = |l: Option<&Canvas>, r: Option<&Canvas>, x: i32| {
        c.px.fill(1);
        beside(&mut c, l, r, x, [10, 20], 0xFFFF_FFFF);
        assert_eq!((c.px[9 * crate::W], c.px[20 * crate::W]), (1, 1), "only those rows");
        let row = 10 * crate::W;
        [c.px[row], c.px[row + 299], c.px[row + 619], c.px[row + 719]]
    };
    assert_eq!(at(Some(&a), Some(&b), 0), [0xFF10_0000, 0xFF10_0000 | 299, 0xFF10_0000 | 619, 0xFF10_0000 | 719]);
    assert_eq!(at(Some(&a), Some(&b), 100), [0xFF10_0000 | 100, 0xFF10_0000 | 399, 0xFF10_0000 | 719, 0xFF20_0000 | 99]);
    assert_eq!(at(Some(&a), Some(&b), 720), [0xFF20_0000, 0xFF20_0000 | 299, 0xFF20_0000 | 619, 0xFF20_0000 | 719]);
    assert_eq!(at(Some(&a), None, 100), [0xFF10_0000 | 100, 0xFF10_0000 | 399, 0xFF10_0000 | 719, 0xFFFF_FFFF], "nothing comes after the last");
    assert_eq!(at(Some(&a), Some(&b), -100), [0xFFFF_FFFF, 0xFF10_0000 | 199, 0xFF10_0000 | 519, 0xFF10_0000 | 619], "or before the first");
}
