use super::*;

/// A page with a picture on it: lines, and a patch at `at` of its height in `color`.
fn picture(at: usize, color: Color) -> Picture {
    Picture::of((0..pics::W * pics::H).map(|i| {
        let (x, y) = (i % pics::W, i / pics::W);
        if (40..320).contains(&x) && (at..at + 120).contains(&y) { color } else if y % 40 < 3 || x % 60 < 2 { 0xFF20_3040 } else { 0xFFF0_F0F0 }
    }).collect())
}
fn black() -> Canvas {
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), BLACK);
    cv
}
fn apart(a: &Canvas, b: &Canvas) -> f32 {
    let far = |p: &Color, q: &Color| (0..3).map(|n| (p >> (8 * n) & 255).abs_diff(q >> (8 * n) & 255)).sum::<u32>();
    a.px.iter().zip(&b.px[..]).map(|(p, q)| far(p, q) as f32).sum::<f32>() / a.px.len() as f32 / 3.0
}
const FIRST: Stand = Stand { cx: 180.0, top: 160.0, k: 1.0 };
/// How one stands `d` places behind it.
fn behind(d: f32) -> Stand {
    Stand { top: 160.0 - 21.0 * d + d * d, k: size(d), ..FIRST }
}

#[test]
fn the_first_phone_is_dot_for_dot_the_one_that_stands_still() {
    let pic = picture(300, 0xFF10_8030);
    let (mut a, mut b) = (black(), black());
    phone(&mut a, &Shown::of(Some(&pic)), FIRST, Seen::default());
    pics::moving(&mut b, Some(&pic), 180.0, 160.0, WIDE, 1.0, 0.0, None, 0.0);
    assert!(apart(&a, &b) < 0.01, "{}", apart(&a, &b));
    let inside = |y: usize| &a.px[y * crate::W + 204..][..312];
    assert!((400..1000).all(|y| inside(y) == &b.px[y * crate::W + 204..][..312]), "its picture is the same dot for dot");
}

/// Where one rests behind another it is a picture of that very size, dot for dot, and not a larger one looked at between its dots.
#[test]
fn each_of_them_rests_as_a_picture_of_its_own_size() {
    let shown = Shown::of(Some(&picture(20, 0xFF10_8030)));
    for (n, wide) in [312, 276, 244, 216].into_iter().enumerate() {
        let at = behind(n as f32);
        assert_eq!((across(n as f32), at.top.fract(), shown.0[n].wide), (wide as f32, 0.0, wide), "whole dots");
        let mut cv = black();
        phone(&mut cv, &shown, at, Seen::default());
        let (left, top) = (360 - wide / 2, (at.top * SCALE) as usize);
        for y in 30..HEAD {
            assert_eq!(&cv.px[(top + y) * crate::W + left + 2..][..wide - 4], &shown.0[n].px[y * wide + 2..][..wide - 4], "{n}: row {y}");
        }
    }
}

/// From one place to the next no step of it is much larger than those beside it, also where one of its pictures takes over from another, and it lands without one.
#[test]
fn a_phone_that_comes_forward_never_jumps() {
    let shown = Shown::of(Some(&picture(20, 0xFF10_8030)));
    let at = |d: f32| {
        let mut cv = black();
        phone(&mut cv, &shown, behind(d), Seen { light: 0.62f32.powf(d), ..Seen::default() });
        cv
    };
    let steps: Vec<f32> = (0..=60).map(|n| n as f32 / 30.0).collect::<Vec<_>>().windows(2).map(|w| apart(&at(w[0]), &at(w[1]))).collect();
    for (n, w) in steps.windows(3).enumerate() {
        assert!(w[1] < 1.5 * w[0].max(w[2]) + 0.1, "step {n}: {w:?}");
    }
    // (between two pixels each is up to one level darker than it is)
    assert!(apart(&at(0.0001), &at(0.0)) < 0.2, "{}", apart(&at(0.0001), &at(0.0)));
}

/// Between two pixels, too, a phone's screen ends where its body begins: no line of it lies across the body.
#[test]
fn no_line_of_the_screen_lies_on_the_body() {
    let shown = Shown::of(None);
    for n in 0..40 {
        let at = FIRST.toward_glass(n as f32 * 0.013);
        let mut cv = black();
        phone(&mut cv, &shown, at, Seen::default());
        let Edge((x0, y0, x1, y1), _) = at.screen();
        let lit = |x: i32, y: i32| cv.px[y as usize * crate::W + x as usize] & 255 > 0x60;
        // (a column in the bend of each corner, over and under which there is body)
        for x in [x0 as i32 + 3, x1 as i32 - 4] {
            assert!((y0 as i32 - 8..y0 as i32 + 3).chain(y1 as i32 - 3..y1 as i32 + 8).all(|y| !lit(x, y)), "{at:?} at {x}");
        }
    }
}

/// Of one behind another only that is drawn which looks out over it, and what the one before it hides is as black as that is.
#[test]
fn nothing_is_seen_through_a_phone() {
    let shown = Shown::of(Some(&picture(20, 0xFF10_8030)));
    let mut both = black();
    phone(&mut both, &shown, behind(1.0), Seen { front: Some(FIRST.whole()), ..Seen::default() });
    let lit = |y: f32| (0..crate::W).filter(|x| both.px[(y * SCALE) as usize * crate::W + x] & 0xFF_FFFF != 0).count();
    assert!(lit(150.0) > 200 && [168.0, 200.0, 400.0].iter().all(|y| lit(*y) == 0), "{} {}", lit(150.0), lit(168.0));
}

#[test]
fn as_large_as_the_glass_a_page_is_the_page() {
    let px: Vec<Color> = (0..crate::W * crate::H).map(|i| PICTURE | (i as u32).wrapping_mul(2_654_435_761) >> 8).collect();
    let mut cv = black();
    page(&mut cv, &px, FIRST.toward_glass(1.0), 1.0);
    assert!(cv.px[..] == px[..], "dot for dot");
    // in the phone's place it is where the phone's screen is
    let mut cv = black();
    page(&mut cv, &vec![0xFFFF_FFFF; px.len()], FIRST, 1.0);
    let lit = |x: usize, y: usize| cv.px[y * crate::W + x] & 255 > 200;
    assert!(!lit(203, 700) && lit(204, 700) && lit(515, 700) && !lit(516, 700) && !lit(360, 319) && lit(360, 320));
    // and what it hides is not drawn
    let (mut a, shown) = (black(), Shown::of(None));
    phone(&mut a, &shown, FIRST, Seen { front: Some(FIRST.screen()), ..Seen::default() });
    assert_eq!(a.px[700 * crate::W + 360] & 0xFF_FFFF, 0);
    assert_eq!(a.px[700 * crate::W + 204 - 11] & 0xFF_FFFF, LINE & 0xFF_FFFF, "the line round its body is");
}

#[test]
fn the_phones_are_made_beside_the_loop_and_what_is_far_is_let_go_of() {
    let pics: HashMap<String, Picture> = [("a", 200), ("b", 500), ("c", 500)].map(|(n, y)| (n.to_string(), picture(y, 0xFF10_8030))).into();
    let names = |all: &[&str]| all.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let mut phones = Phones::default();
    let empty = |p: &Phones, n: &str| p.get(n).is_some_and(|s| s.0[0].px[0] == EMPTY);
    phones.near(&names(&["a", "b", "a", "c", "late"]), &pics);
    assert!(empty(&phones, "a"), "it is empty until it is there");
    phones.finish();
    assert!(!empty(&phones, "a") && !empty(&phones, "c") && empty(&phones, "late"));
    phones.may_fill("b", &pics);
    phones.finish();
    assert!(phones.whole("b").is_some_and(|w| w.len() == crate::W * crate::H) && phones.whole("a").is_none());
    phones.near(&names(&["b"]), &pics);
    assert!(phones.all.len() == 1 && phones.asked.is_empty() && !phones.poll());
}

/// CLOCK=1 cargo test -p violet --release what_they_cost -- --nocapture
#[test]
fn what_they_cost() {
    if std::env::var_os("CLOCK").is_none() {
        return;
    }
    let shown = Shown::of(Some(&picture(300, 0xFF10_8030)));
    let mut cv = black();
    let mut clock = |name: &str, draw: &mut dyn FnMut(&mut Canvas)| {
        // (a fast one of many: the machine has other work, too)
        let mut all: Vec<f64> = (0..200).map(|_| {
            let t = std::time::Instant::now();
            draw(&mut cv);
            t.elapsed().as_secs_f64() * 1000.0
        }).collect();
        all.sort_by(f64::total_cmp);
        println!("{name}: {:.3} ms, the middle one {:.3}", all[20], all[100]);
    };
    clock("black", &mut |cv| cv.fill(Rect::new(0, 184, 720, 1080), BLACK));
    clock("the first, at rest", &mut |cv| phone(cv, &shown, FIRST, Seen::default()));
    clock("on its way down", &mut |cv| phone(cv, &shown, Stand { top: 240.3, ..FIRST }, Seen { foot: [516.0, 540.0], ..Seen::default() }));
    for d in [0.5f32, 1.0, 1.5, 3.0] {
        clock(&format!("{d} behind"), &mut |cv| phone(cv, &shown, behind(d), Seen { light: 0.5, front: Some(if d < 1.0 { Stand { top: 350.0, ..FIRST } } else { behind(d - 1.0) }.whole()), ..Seen::default() }));
    }
    let px = vec![0xFF80_8080; crate::W * crate::H];
    for far in [0.98, 0.7, 0.3] {
        clock(&format!("a page, {far} of the glass"), &mut |cv| page(cv, &px, FIRST.toward_glass(far), if far > 0.5 { 1.0 } else { 0.5 }));
    }
    let t = std::time::Instant::now();
    let pic = picture(300, 0xFF10_8030);
    (0..10).for_each(|_| drop(Shown::of(Some(&pic))));
    println!("one made: {:.2} ms", t.elapsed().as_secs_f64() * 100.0);
}
