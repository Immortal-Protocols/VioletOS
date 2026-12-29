use super::*;

/// A 4 by 2 PNG, RGB, its rows filtered with Sub and Up (made with zlib's stored blocks by hand).
fn small() -> Vec<u8> {
    let rows: [&[u8]; 2] = [&[1, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], &[2, 0, 0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0]];
    let raw: Vec<u8> = rows.concat();
    let mut z = vec![0x78, 0x01, 1];
    z.extend((raw.len() as u16).to_le_bytes());
    z.extend((!(raw.len() as u16)).to_le_bytes());
    z.extend(&raw);
    let (mut a, mut b) = (1u32, 0u32);
    for v in &raw {
        a = (a + *v as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |name: &[u8], d: &[u8]| {
        out.extend((d.len() as u32).to_be_bytes());
        out.extend(name);
        out.extend(d);
        out.extend([0; 4]);
    };
    chunk(b"IHDR", &[0, 0, 0, 4, 0, 0, 0, 2, 8, 2, 0, 0, 0]);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

#[test]
fn a_png_is_read_with_its_filters() {
    let p = Picture::of(png(&small()).expect("a picture"));
    assert_eq!((p.px.len(), p.px[0], p.px[W - 1]), (W * H, 0xFEFF0000, 0xFEFF0000), "Sub carries the red along the row");
    assert_eq!(p.px[(H - 1) * W], 0xFEFF0000, "Up brings it down");
    assert_eq!(p.px[(H - 1) * W + 130], 0xFEFFFF00);
    let mut cut = small();
    cut.truncate(60);
    assert!(png(&cut).is_none() && png(b"nothing").is_none());
}

/// The recorder's own picture (tools/os_store.py `EYE`): packed as tightly as it goes, so that the last
/// pixel is out before the stream has ended.
#[test]
fn a_picture_as_the_recorder_writes_it() {
    let Ok(path) = std::env::var("OSSTORE_PNG") else { return };
    assert_eq!(png(&std::fs::read(path).unwrap()).map(|p| p.len()), Some(W * H));
}

#[test]
fn a_store_holds_no_more_pictures_than_it_shows() {
    let mut held: HashMap<String, Picture> = (0..HELD).map(|n| (n.to_string(), Picture::of(vec![0; 4]))).collect();
    assert!(trim(&mut held, &[]).is_empty(), "as many as fit");
    held.insert("new".into(), Picture::of(vec![0; 4]));
    let far = trim(&mut held, &["new".into(), "3".into()]);
    assert_eq!((far.len(), held.len(), held.contains_key("3"), held.contains_key("new")), (1, HELD, true, true), "one came, and one goes: the rest is there for whoever turns round");
    // (of those that are only as large as a list shows them many weigh as little as one)
    let light = || Picture::listed_of(vec![0; 4], super::super::page::THREE);
    assert_eq!((light().weighs(), Picture::listed_of(vec![0; 4], super::super::page::TWO).weighs()), (2, 3));
    (0..40).for_each(|n| drop(held.insert(format!("small {n}"), light())));
    let near: Vec<String> = (0..40).map(|n| format!("small {n}")).collect();
    let far = trim(&mut held, &near);
    assert_eq!((far.len(), held.len()), ((80usize).div_ceil(WEIGHS), HELD + 40 - (80usize).div_ceil(WEIGHS)));
    assert!(near.iter().all(|n| held.contains_key(n)) && trim(&mut held, &near).is_empty());
}

/// To give memory back takes a phone as long as to take it: that waits until nothing moves, too. And a letter after a letter is a movement of its own, however long the first of them has been on its way.
#[test]
fn nothing_is_let_go_of_while_something_moves() {
    let stands = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
    let picture = Picture::of(vec![0; 4]);
    let held = picture.px.clone();
    moves(true, false);
    away(vec![picture]);
    for _ in 0..4 {
        stands(300);
        begins();
        assert!(something_moves());
    }
    assert_eq!(Arc::strong_count(&held), 2, "after more than a second it is still there");
    moves(false, false);
    let begin = Instant::now();
    while Arc::strong_count(&held) > 1 {
        assert!(begin.elapsed() < Duration::from_secs(20));
        stands(2);
    }
}

/// One with more dots is drawn dot for dot on a phone that large, and is the same picture at every other size and out of focus.
#[test]
fn a_larger_phone_has_its_picture_dot_for_dot() {
    let wide = 204.0;
    let (w, h) = size(wide);
    assert_eq!((w, h), (408, 907));
    // (lines two dots wide: scaled up from 360 they would be grey)
    let px: Vec<u32> = (0..w * h).map(|i| if i % w / 2 % 2 == 0 { 0xFF00_0000 } else { 0xFFFF_FFFF }).collect();
    let large = Picture { dots: (w, h), ..Picture::of(px) };
    let mut cv = Canvas::new(crate::W, crate::H);
    phone(&mut cv, Some(&large), 78.0, 108.0, wide);
    let row: Vec<u32> = (300..316).map(|x| cv.get(156 + x, 800) & 0xFF_FFFF).collect();
    assert_eq!(row[..4], [0, 0, 0xFF_FFFF, 0xFF_FFFF], "{row:x?}");
    let grey = |p: u32| (p & 0xFF) as i32;
    let small = large.at(W, H);
    assert_eq!(small.len(), W * H);
    let mean = small[400 * W..401 * W].iter().map(|p| grey(*p)).sum::<i32>() / W as i32;
    assert!((110..146).contains(&mean), "{mean}");
    assert_eq!(large.at(720, 1600).len(), 720 * 1600);
    soft(&mut cv, Some(&large), 78.0, 108.0, wide, 6.0);
    assert!((90..166).contains(&grey(cv.get(360, 800))), "out of focus it is grey: {}", grey(cv.get(360, 800)));
}

#[test]
fn a_picture_of_something_else_is_no_phone() {
    assert!(phone_in(&small()).is_none(), "four by two");
}

#[test]
fn a_picture_keeps_its_colours_at_every_size() {
    // a slope across and one down, and one flat colour
    let px: Vec<u32> = (0..W * H).map(|i| 0xFF00_0000 | ((i % W * 255 / (W - 1)) as u32) << 16 | ((i / W * 255 / (H - 1)) as u32) << 8 | 0x5A).collect();
    let p = Picture::of(px);
    for (w, h) in [(300, 667), (196, 436), (156, 347), (312, 693), (720, 1600)] {
        let at = p.at(w, h);
        assert_eq!(at.len(), w * h);
        for (x, y) in [(0, 0), (w / 2, h / 3), (w - 1, h - 1), (w / 7, h - 2)] {
            let c = at[y * w + x];
            let want = [(x as f32 + 0.5) / w as f32 * 255.0, (y as f32 + 0.5) / h as f32 * 255.0, 90.0];
            let got = [c >> 16 & 255, c >> 8 & 255, c & 255];
            assert!(c >> 24 == 0xFE && want.iter().zip(got).all(|(a, b)| (a - b as f32).abs() <= 2.0), "{w} by {h} at {x},{y}: {got:?} for {want:?}");
        }
    }
    let flat = Picture::of(vec![0xFFFF_FFFF; W * H]);
    assert!(flat.at(300, 667).iter().chain(flat.at(720, 1600).iter()).all(|p| *p == 0xFEFF_FFFF), "white stays white");
}

/// How long the sizes take: cargo test -p violet --release shop::pics -- --nocapture, with PICS_CLOCK=1.
#[test]
fn how_long_a_size_takes() {
    if std::env::var_os("PICS_CLOCK").is_none() {
        return;
    }
    let p = Picture::of((0..(W * H) as u32).map(|i| i.wrapping_mul(2_654_435_761)).collect());
    let clock = |what: &str, n: u32, f: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        (0..n).for_each(|_| f());
        println!("{what}: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
    };
    clock("two across", 20, &mut || drop(scaled(&p.px, W, H, 300, 667)));
    clock("three across", 20, &mut || drop(scaled(&p.px, W, H, 196, 436)));
    clock("the whole screen", 20, &mut || drop(grown(&p.px, W, H, 720, 1600)));
    let mut cv = Canvas::new(crate::W, crate::H);
    clock("a still phone", 200, &mut || phone(&mut cv, Some(&p), 19.0, 204.0, 150.0));
    clock("a phone that flies", 100, &mut || flying(&mut cv, Some(&p), 60.3, 104.2, 166.0, 0.0));
    clock("a phone that fills the screen", 40, &mut || flying(&mut cv, Some(&p), 10.3, 14.2, 330.0, 0.0));
    clock("a moving phone, half a stop on", 100, &mut || {
        moving(&mut cv, Some(&p), 180.0, 131.0, 156.0, 0.94, 0.19, Some((307.0, 1.04)), 0.0);
        moving(&mut cv, Some(&p), 180.0, 307.0, 156.0, 1.04, 0.0, None, 0.0);
    });
}

/// One that is only so much there is what it would be if it were drawn and the page laid over it again, as much less: light and dark, with its picture, without one, and while that comes; and each of its pixels is written once.
#[test]
fn a_phone_that_comes_is_so_much_of_it_over_what_is_there() {
    let pic = Picture::ready((0..W * H).map(|i| 0xFF00_0000 | (i as u32).wrapping_mul(0x01_9E37)).collect());
    for dark in [false, true] {
        for there in [0.0f32, 0.2, 0.55, 0.9, 1.0] {
            for own in [Some(&pic), None] {
                let ground = || {
                    let mut cv = Canvas::new(crate::W, crate::H);
                    cv.in_the_dark(dark);
                    cv.px.iter_mut().enumerate().for_each(|(i, p)| *p = 0xFF00_0000 | (i as u32 / 7 % 200) * 0x01_0101);
                    cv
                };
                let (mut one, mut whole, under) = (ground(), ground(), ground());
                crate::shop::meter::since();
                thin(&mut one, own, 16.0, 116.5, 154.0, there);
                assert!(crate::shop::meter::since() <= 326 * 702);
                soft(&mut whole, own, 16.0, 116.5, 154.0, 0.0);
                for (i, ((a, b), c)) in one.px.iter().zip(&whole.px).zip(&under.px).enumerate() {
                    for k in [0, 8, 16] {
                        let of = |p: u32| (p >> k & 255) as f32;
                        let is = of(*c) + (of(*b) - of(*c)) * there;
                        assert!((of(*a) - is).abs() <= 4.0, "{dark} {there}: {} is {} and not {is}", i, of(*a));
                    }
                }
            }
        }
    }
}

#[test]
fn a_phone_is_whole_at_every_size() {
    let p = Picture::of(vec![0xFF00FF00; W * H]);
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), 0xFFFFFFFF);
    phone(&mut cv, Some(&p), 90.0, 108.0, 180.0);
    let at = |x: f32, y: f32| cv.px[(y * SCALE) as usize * crate::W + (x * SCALE) as usize];
    assert_eq!((at(180.0, 300.0), at(86.0, 300.0), at(273.5, 300.0)), (0xFE00FF00, BODY, BODY), "the picture, marked as one, and its body both sides");
    assert_eq!((at(85.5, 103.5), at(180.0, 104.0), at(180.0, 511.5)), (0xFFFFFFFF, BODY, BODY), "round outside, an edge above and below");
    assert_eq!((at(93.0, 111.0), at(98.0, 116.0)), (BODY, 0xFE00FF00), "round inside, and the picture's own right after the bend");
    assert_eq!(p.at(300, 667).len(), 300 * 667);
    // only what may be drawn is
    cv.fill(cv.bounds(), 0xFFFFFFFF);
    cv.set_clip(Rect::new(0, 400, 720, 500));
    phone(&mut cv, Some(&p), 90.0, 108.0, 180.0);
    assert_eq!((cv.get(360, 399), cv.get(360, 400), cv.get(360, 500)), (0xFFFFFFFF, 0xFE00FF00, 0xFFFFFFFF));
}

#[test]
fn a_moving_phone_stands_where_a_still_one_does() {
    let px: Vec<u32> = (0..W * H).map(|i| 0xFF000000 | ((i / W / 4) as u32) << 8 | (i % W / 2) as u32).collect();
    let p = Picture::of(px);
    let (mut a, mut b) = (Canvas::new(crate::W, crate::H), Canvas::new(crate::W, crate::H));
    phone(&mut a, Some(&p), 102.0, 150.0, 156.0);
    moving(&mut b, Some(&p), 180.0, 150.0, 156.0, 1.0, 0.0, None, 0.0);
    let far = |x: i32, y: i32| {
        let (p, q) = (a.get(x, y), b.get(x, y));
        (0..3).map(|k| ((p >> (8 * k) & 255) as i32 - (q >> (8 * k) & 255) as i32).abs()).max().unwrap()
    };
    let screen = Cut::new(Rect::new(204, 300, 516, 993), round(156.0) * SCALE, CURVE);
    for y in 300..993 {
        for x in (204..516).filter(|&x| screen.at(x, y) == 255) {
            assert!(far(x, y) <= 24, "at {x},{y}: {:x} {:x}, {}", a.get(x, y), b.get(x, y), far(x, y));
        }
        assert_eq!(far(360, y), 0, "at rest it is the very same picture");
    }
    assert_eq!((b.get(360, 288) & 0xFFFFFF, b.get(360, 293) & 0xFFFFFF, b.get(360, 286) & 0xFFFFFF), (0x4A4A4A, 0, 0), "a line round the black, nothing round that");
}

#[test]
fn a_flying_phone_leaves_and_lands_where_the_still_ones_stand() {
    let px: Vec<u32> = (0..W * H).map(|i| 0xFF000000 | ((i / W / 4) as u32) << 8 | (i % W / 2) as u32).collect();
    let p = Picture::of(px);
    for (x, y, w) in [(19.0, 100.0, super::super::page::TWO), (90.0, 108.0, super::super::page::ONE)] {
        let (mut a, mut b) = (Canvas::new(crate::W, crate::H), Canvas::new(crate::W, crate::H));
        a.fill(a.bounds(), 0xFFFFFFFF);
        b.fill(b.bounds(), 0xFFFFFFFF);
        phone(&mut a, Some(&p), x, y, w);
        flying(&mut b, Some(&p), x, y, w, 0.0);
        let mut worst = 0;
        for (n, (p, q)) in a.px.iter().zip(b.px.iter()).enumerate() {
            let far = (0..3).map(|k| ((p >> (8 * k) & 255) as i32 - (q >> (8 * k) & 255) as i32).abs()).max().unwrap();
            // (the body's rim lies on whole pixels there and between two here)
            let (px, py) = ((n % crate::W) as f32 / SCALE - x, (n / crate::W) as f32 / SCALE - y);
            if (6.0..w - 6.0).contains(&px) && (20.0..tall(w) - 20.0).contains(&py) {
                worst = worst.max(far);
            }
        }
        assert!(worst <= 3, "{w} wide: {worst}");
    }
    // half way it is whole too: a black body round a picture, nothing of it outside
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), 0xFFFFFFFF);
    flying(&mut cv, Some(&p), 50.3, 90.7, 91.4, 0.0);
    let at = |x: f32, y: f32| cv.px[(y * SCALE) as usize * crate::W + (x * SCALE) as usize] & 0xFF_FFFF;
    assert_eq!((at(49.0, 200.0), at(143.0, 200.0), at(46.5, 200.0), at(145.5, 200.0)), (0, 0, 0xFF_FFFF, 0xFF_FFFF));
}

/// (The owner, 25 December: "really soft blur, sexy, satisfying". An application's picture is out of focus while it comes.) Only what
/// is on the screen gets soft: the phone round it is, dot for dot, the one that stands there in focus.
#[test]
fn a_phones_picture_goes_out_of_focus_and_the_phone_does_not() {
    let px: Vec<u32> = (0..W * H).map(|i| if (i % W / 9 + i / W / 7) % 2 == 0 { 0xFFF0_C040 } else { 0xFF10_2060 }).collect();
    let p = Picture::of(px);
    let on = |draw: &dyn Fn(&mut Canvas)| {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        draw(&mut cv);
        cv
    };
    let one = super::super::page::ONE;
    let sharp = on(&|cv| phone(cv, Some(&p), 90.0, 108.0, one));
    let far = |a: &Canvas, b: &Canvas, inside: bool| {
        let screen = Cut::new(st_rect(90.0, 108.0, one), round(one) * SCALE, CURVE);
        (0..a.px.len()).filter(|n| (screen.at((n % crate::W) as i32, (n / crate::W) as i32) > 0) == inside).map(|n| (0..3).map(|k| (a.px[n] >> (8 * k) & 255).abs_diff(b.px[n] >> (8 * k) & 255)).max().unwrap()).max().unwrap()
    };
    let mut last = 0;
    for blur in [0.04, 0.4, 1.0, 4.0, 16.0] {
        let cv = on(&|cv| soft(cv, Some(&p), 90.0, 108.0, one, blur));
        assert_eq!(far(&cv, &sharp, false), 0, "{blur}: the page and the body are as they were");
        let now = far(&cv, &sharp, true);
        assert!(now >= last && (blur > 0.1 || now <= 3), "{blur}: {now} after {last}");
        last = now;
        // one that lands there stands as it will stand, and so does one that moves without going anywhere
        let lands = on(&|cv| flying(cv, Some(&p), 90.0, 108.0, one, blur));
        assert!((270..960).step_by(3).all(|y| (182..538).step_by(3).all(|x| (0..3).all(|k| (lands.get(x, y) >> (8 * k) & 255).abs_diff(cv.get(x, y) >> (8 * k) & 255) <= 1))), "{blur}");
    }
    assert!(last > 100);
    assert!(on(&|cv| soft(cv, Some(&p), 90.0, 108.0, one, 0.0)).px[..] == sharp.px[..], "and in focus again it is the picture itself");
    // half of it drawn again is that half (a page draws only where something changed)
    let whole = on(&|cv| soft(cv, Some(&p), 90.0, 108.0, one, 3.0));
    let mut part = on(&|cv| soft(cv, Some(&p), 90.0, 108.0, one, 3.0));
    part.set_clip(Rect::new(200, 401, 700, 900));
    part.fill(part.bounds(), 0xFFFF_FFFF);
    soft(&mut part, Some(&p), 90.0, 108.0, one, 3.0);
    assert!(part.px[..] == whole.px[..]);
    // Time Machine's, of another size, on black
    let time = |blur: f32| on(&|cv| moving(cv, Some(&p), 180.0, 150.0, 156.0, 1.0, 0.0, None, blur));
    let (sharp, near, soft) = (time(0.0), time(0.04), time(16.0));
    assert!((0..sharp.px.len()).all(|n| (0..3).all(|k| (sharp.px[n] >> (8 * k) & 255).abs_diff(near.px[n] >> (8 * k) & 255) <= 3)), "the first step is no other picture");
    assert!((320..970).all(|y| (sharp.get(200, y), sharp.get(196, y)) == (soft.get(200, y), soft.get(196, y))) && (soft.get(360, 600) >> 16 & 255).abs_diff(0x80) < 12, "{:x}", soft.get(360, 600));
}
fn st_rect(x: f32, y: f32, w: f32) -> Rect {
    let (wide, high) = size(w);
    Rect::new((x * SCALE) as i32, (y * SCALE) as i32, (x * SCALE) as i32 + wide as i32, (y * SCALE) as i32 + high as i32)
}

/// On a dark page a phone's body is a step of grey, or nobody would see where it ends; its picture stays what it is. As large as the
/// glass it is this phone's own black.
#[test]
fn a_phone_on_a_dark_page_can_be_told_from_it() {
    let white = Picture::of(vec![0xFFFF_FFFF; W * H]);
    let on = |fly: Option<f32>| {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.in_the_dark(true);
        cv.fill(cv.bounds(), crate::faceplate::studio::GROUND);
        match fly {
            None => phone(&mut cv, Some(&white), 90.0, 100.0, super::super::page::ONE),
            Some(w) => flying(&mut cv, Some(&white), 180.0 - w / 2.0, if w < 360.0 { 100.0 } else { 0.0 }, w, 0.0),
        }
        cv
    };
    for cv in [on(None), on(Some(super::super::page::ONE))] {
        assert_eq!([100, 180 - 4, 360].map(|x| cv.get(x, 600) & 0xFF), [0x00, 0x3A, 0xFF], "the page, its body, its picture");
    }
    let full = on(Some(360.0));
    assert_eq!((full.get(1, 1) & 0xFF, full.get(360, 800) & 0xFF), (0x00, 0xFF));
    // and none that has no picture yet is white
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.in_the_dark(true);
    phone(&mut cv, None, 90.0, 100.0, super::super::page::ONE);
    assert_eq!(cv.get(360, 600) & 0xFF, 0x12);
}

/// As large as the glass a picture has no clock and no battery of its own: this phone's stand there. On its way there they go, and
/// nothing else of it changes.
#[test]
fn what_a_picture_says_at_its_top_goes_as_it_fills_the_glass() {
    // light above, dark below, a black clock and a black battery
    let mut px = vec![0xFFF0_F0F0u32; W * H];
    px[36 * W..].fill(0xFF20_4060);
    for y in 14..28 {
        px[y * W + 20..y * W + 44].fill(0xFF00_0000);
        px[y * W + 310..y * W + 340].fill(0xFF00_0000);
    }
    let pic = Picture::of(px);
    let black = |cv: &Canvas| (28..56usize).flat_map(|y| (40..88usize).chain(620..680).map(move |x| (x, y))).filter(|(x, y)| cv.px[y * crate::W + x] & 0xFF < 0xE0).count();
    let mut cv = Canvas::new(crate::W, crate::H);
    whole(&mut cv, &pic);
    assert!(black(&cv) == 0 && cv.get(60, 40) & 0xFF_FFFF == 0xF0_F0F0 && cv.get(60, 400) & 0xFF_FFFF == 0x20_4060);
    let mut cv = Canvas::new(crate::W, crate::H);
    flying(&mut cv, Some(&pic), 0.0, 0.0, 360.0, 0.0);
    assert_eq!(black(&cv), 0);
    // on its page it is as it was taken
    let mut cv = Canvas::new(crate::W, crate::H);
    flying(&mut cv, Some(&pic), 90.0, 100.0, super::super::page::ONE, 0.0);
    assert_eq!(cv.get((90.0 + 16.0) as i32 * 2, (100.0 + 10.0) as i32 * 2) & 0xFF_FFFF, 0);
}

/// One that is pushed along stands at rest where a still one does; beside it it is smaller about its own middle and has gone into the
/// page, its body too.
/// An open control center has no such line: a black card with room over it is no page with words on it, and stays what it is.
#[test]
fn a_picture_without_a_line_at_its_top_is_left_alone() {
    let px: Vec<u32> = (0..W * H).map(|i| if (8..320).contains(&(i / W)) && (8..352).contains(&(i % W)) { 0xFF00_0000 } else { 0xFFA0_A0A0 }).collect();
    let pic = Picture::of(px);
    let mut cv = Canvas::new(crate::W, crate::H);
    whole(&mut cv, &pic);
    assert!(cv.px[..crate::W * 100] == pic.at(crate::W, crate::H)[..crate::W * 100]);
}

#[test]
fn a_phone_one_pushes_goes_into_the_page_beside_the_middle() {
    let p = Picture::of((0..W * H).map(|i| if i < W * H / 2 { 0xFFC0_8040 } else { 0xFF20_4060 }).collect());
    let stand = Stand { x: 80.0, y: 106.0, w: 200.0, k: 1.0, pale: 0.0, ground: 0xFFFF_FFFF, blank: 0xFFFF_FFFF };
    let on = |draw: &dyn Fn(&mut Canvas)| {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        draw(&mut cv);
        cv
    };
    let (still, rests) = (on(&|cv| phone(cv, Some(&p), 80.0, 106.0, 200.0)), on(&|cv| pushed(cv, Some(&p), stand)));
    assert!((260..1050).step_by(7).all(|y| (180..540).step_by(7).all(|x| still.get(x, y) == rests.get(x, y))));
    let beside = on(&|cv| pushed(cv, Some(&p), Stand { k: 0.87, pale: 0.42, ..stand }));
    let at = |x: i32, y: i32| beside.get(x, y) & 0xFF_FFFF;
    // (its screen is 174 wide now: from 93 to 267, its body 4.5 round it)
    assert_eq!((at(360, 300), at(360, 900)), (0xDA_B590, 0x7E_90A3), "both halves of its picture, 42 % white");
    assert!((0x68..0x6E).contains(&(at(182, 600) & 0xFF)) && at(172, 600) == 0xFF_FFFF, "{:x}", at(182, 600));
    // without a picture it is blank
    assert_eq!(on(&|cv| pushed(cv, None, stand)).get(360, 600) & 0xFF_FFFF, 0xFF_FFFF);
}

#[test]
fn a_phone_further_back_is_smaller_darker_and_drawn_only_where_it_shows() {
    let p = Picture::of(vec![0xFFFFFFFF; W * H]);
    let mut cv = Canvas::new(crate::W, crate::H);
    // (the one in front begins at 150: its line at 144)
    moving(&mut cv, Some(&p), 180.0, 130.0, 156.0, 0.885, 0.342, Some((150.0, 1.0)), 0.0);
    assert_eq!(cv.get(360, 280) & 0xFF, 167, "a third into black");
    assert_eq!((cv.get(360, 287) & 0xFF, cv.get(360, 288) & 0xFF, cv.get(360, 700) & 0xFF), (167, 0, 0), "no further than what stands before it");
    assert_eq!((cv.get(210, 286) & 0xFF, cv.get(232, 286) & 0xFF), (0, 167), "narrower");
    // with the one in front it is the same as if all of it had been drawn
    moving(&mut cv, Some(&p), 180.0, 150.0, 156.0, 1.0, 0.0, None, 0.0);
    let mut whole = Canvas::new(crate::W, crate::H);
    moving(&mut whole, Some(&p), 180.0, 130.0, 156.0, 0.885, 0.342, None, 0.0);
    moving(&mut whole, Some(&p), 180.0, 150.0, 156.0, 1.0, 0.0, None, 0.0);
    assert!(whole.px[..] == cv.px[..]);
}

/// A picture as large as the glass is the same drawn a part at a time, what it says at its top left out too, and nothing as large as that is kept for it.
#[test]
fn as_large_as_the_glass_it_can_be_drawn_in_parts() {
    let of = |w: usize, h: usize| (0..w * h).map(|i| 0xFF00_0000 | (((i % w) * 7 + i / w * 3) as u32 & 0xFF) * 0x01_0203 & 0xFF_FFFF).collect::<Vec<u32>>();
    for pic in [Picture::of(of(W, H)), Picture::listed_of(of(size(236.0).0, size(236.0).1), 236.0)] {
        let mut parts = Canvas::new(crate::W, crate::H);
        for n in 0..16 {
            parts.set_clip(Rect::new(0, n * 100, crate::W as i32, (n + 1) * 100));
            whole(&mut parts, &pic);
        }
        assert!(pic.sizes.borrow().is_empty(), "nothing of it is kept");
        let mut once = Canvas::new(crate::W, crate::H);
        whole(&mut once, &pic);
        assert!(parts.px[..] == once.px[..]);
    }
}
