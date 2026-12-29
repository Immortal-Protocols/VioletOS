use super::*;
use crate::{signs, studio as s};
use violet::faceplate::{look, Typography};

fn studio(dark: bool) {
    look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("appearance", if dark { "dark" } else { "light" })]));
}
fn glass(fill: Color) -> Canvas {
    let mut cv = Canvas::new(violet::W, violet::H);
    cv.fill(cv.bounds(), fill);
    cv
}
/// A row as a page has it.
fn row(cv: &mut Canvas, f: &Typography, y: f32) {
    s::tile(cv, y, 64.0, s::t().tile);
    signs::draw(cv, "wifi", s::SIGN_X, y + 15.0, 0.0, s::t().mark);
    f.label(cv, s::body(), "Low sun, over the bay", s::BY_SIGN, y + 22.0, s::t().ink);
    s::switch(cv, 328.0, y + 32.0, 1.0, 0.0);
}
const ALL: Way = Way { top: 0.0, seen: 1.0, room: f32::MAX, cut: None, on: 1.0 };
fn far(a: &Canvas, b: &Canvas) -> u32 {
    a.px.iter().zip(b.px.iter()).flat_map(|(a, b)| (0..3).map(move |c| (a >> (8 * c) & 255).abs_diff(b >> (8 * c) & 255))).max().unwrap()
}

/// Where it rests it is what drawing it there gives, to the bit; also where it is cut to its outline.
#[test]
fn at_rest_it_is_what_is_drawn_there() {
    let _held = look::hold_worn();
    let f = Typography::load();
    for dark in [false, true] {
        studio(dark);
        for y in [112.0, 300.5, 655.0] {
            let mut drawn = glass(s::t().page);
            let up = if (y as f32).fract() > 0.0 { 1 } else { 0 };
            drawn.shifted(up, |cv| row(cv, &f, y));
            for cut in [None, Some(s::t().tile)] {
                let mut cv = glass(s::t().page);
                carry(&mut cv, 64.0, None, Way { top: y * SCALE, cut, ..ALL }, |cv, y| row(cv, &f, y));
                assert!(far(&cv, &drawn) <= if cut.is_some() { 1 } else { 0 }, "at {y}, cut {}: {}", cut.is_some(), far(&cv, &drawn));
            }
        }
    }
    look::wear(look::Settings::default());
}

/// Between two pixels it is where it is said to be: what it has on it goes as evenly as it is carried, and never in steps.
#[test]
fn it_goes_as_evenly_as_it_is_carried() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    // (where the middle of its words lies)
    let middle = |cv: &Canvas| {
        let (mut all, mut sum) = (0.0, 0.0);
        for y in 200..420 {
            for x in fp::px(s::BY_SIGN) as usize..fp::px(250.0) as usize {
                let ink = f64::from(0xF0u32.saturating_sub(cv.px[y * cv.w + x] & 255));
                (all, sum) = (all + ink, sum + ink * y as f64);
            }
        }
        sum / all
    };
    for cut in [None, Some(s::t().tile)] {
        let mut was = None;
        for n in 0..=50 {
            let mut cv = glass(s::t().page);
            carry(&mut cv, 64.0, None, Way { top: 240.0 + 0.13 * n as f32, cut, ..ALL }, |cv, y| row(cv, &f, y));
            let at = middle(&cv);
            if let Some(was) = was.replace(at) {
                assert!((at - was - 0.13f64).abs() < 0.03, "{n}: {}", at - was);
            }
        }
    }
    look::wear(look::Settings::default());
}

/// Where there is not room for all of it, it is a lower box with its own round corners, and nothing of it is beyond that room.
#[test]
fn it_is_as_high_as_there_is_room() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    for room in [21.5f32, 60.0, 90.25, 127.0] {
        let mut cv = glass(s::t().page);
        carry(&mut cv, 64.0, None, Way { top: 240.0, room, cut: Some(s::t().tile), ..ALL }, |cv, y| row(cv, &f, y));
        let grey = |x: usize, y: f32| cv.px[y as usize * cv.w + x] & 255;
        let end = 240.0 + room;
        assert!((0..violet::W).all(|x| (end.ceil() as usize..violet::H).all(|y| cv.px[y * cv.w + x] == s::t().page)), "{room}: nothing under it");
        assert_eq!([grey(360, 241.0), grey(360, end - 2.0)], [0xF0, 0xF0], "{room}: as wide as that in the middle");
        // (a corner is cut off at both ends, and as much at one as at the other)
        for x in 16..52 {
            assert!(grey(x, 240.0).abs_diff(grey(720 - 1 - x, 240.0)) <= 1);
            if room.fract() == 0.0 {
                assert!(grey(x, 240.0).abs_diff(grey(x, end - 1.0)) <= 1, "{room}: at {x}");
            }
        }
        assert_eq!([grey(17, 240.0), grey(17, end.ceil() - 1.0)], [0xFF, 0xFF], "{room}: round");
    }
    // before its words have room it is a box with nothing on it
    let mut cv = glass(s::t().page);
    carry(&mut cv, 64.0, None, Way { top: 240.0, room: 60.0, cut: Some(s::t().tile), on: 0.0, ..ALL }, |cv, y| row(cv, &f, y));
    assert!(cv.px.iter().all(|p| (0xF0..=0xFF).contains(&(p & 255))));
    // not all of its light: between the page and it
    let mut cv = glass(s::t().page);
    carry(&mut cv, 64.0, None, Way { top: 240.0, seen: 0.5, ..ALL }, |cv, y| row(cv, &f, y));
    assert!((0xF7..=0xF8).contains(&(cv.px[250 * cv.w + 360] & 255)));
    look::wear(look::Settings::default());
}

/// Where it says something else than before the old words go first and then the new ones come: they never stand over each other, and what is the same in both never blinks.
#[test]
fn the_old_words_go_before_the_new_ones_come() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let mut old = glass(s::t().page);
    s::tile(&mut old, 120.0, 64.0, s::t().tile);
    f.label(&mut old, s::body(), "Other words", s::BY_SIGN, 142.0, s::t().ink);
    let was = taken(&old, 120.0, 64.0);
    let at = |left: f32| {
        let mut cv = glass(s::t().page);
        carry(&mut cv, 64.0, Some((&was, left)), Way { top: 240.0, ..ALL }, |cv, y| row(cv, &f, y));
        cv
    };
    let (all, none) = (at(1.0), at(0.0));
    let mut new = glass(s::t().page);
    row(&mut new, &f, 120.0);
    assert!(all.px[..] == old.px[..] && none.px[..] == new.px[..]);
    for left in [0.9, 0.7, 0.5, 0.3, 0.1] {
        for (h, (a, b)) in at(left).px.iter().zip(all.px.iter().zip(none.px.iter())) {
            let (h, a, b) = (h & 255, a & 255, b & 255);
            assert!(h + 1 >= a.min(b) && h <= a.max(b) + 1 && (a != b || h.abs_diff(a) <= 1), "{left}");
            // (nothing of the new ones in the first half, nothing of the old ones in the second)
            let (ink, ground) = if left > 0.5 { (b < a, a) } else { (a < b, b) };
            assert!(!ink || h + 1 >= ground, "{left}: {h:x} between {a:x} and {b:x}");
        }
    }
    look::wear(look::Settings::default());
}

/// What a row on its way costs, in milliseconds on this machine: `cargo test --release -p settings -- --ignored what_a_row_on_its_way_costs --nocapture`
#[test]
#[ignore]
fn what_a_row_on_its_way_costs() {
    let _held = look::hold_worn();
    studio(false);
    let (f, mut cv) = (Typography::load(), glass(s::t().page));
    let mut each = |name: &str, way: Way| {
        let t = std::time::Instant::now();
        (0..2000).for_each(|n| carry(&mut cv, 64.0, None, Way { top: 240.0 + 0.37 * (n % 9) as f32, ..way }, |cv, y| row(cv, &f, y)));
        println!("{name}: {:.4}", t.elapsed().as_secs_f64() / 2.0);
    };
    each("as it is", ALL);
    each("paler", Way { seen: 0.6, ..ALL });
    each("cut to its outline", Way { cut: Some(s::t().tile), ..ALL });
    each("half of it", Way { cut: Some(s::t().tile), room: 70.0, seen: 0.6, ..ALL });
    look::wear(look::Settings::default());
}
