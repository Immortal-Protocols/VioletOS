use super::super::tests::{picture, read_off, Hand};
use super::*;

/// A phone on one of these pages, as it stands there.
fn phone(name: &str, online: bool) -> Hand {
    let mut a = crate::test_agent();
    assert!(scenes::set(&mut a, name));
    a.relay_up = online;
    let mut h = Hand::new(a);
    h.look();
    h
}
/// So many frames as the main loop makes them, each looked at.
fn film(h: &mut Hand, name: &str, frames: usize, mut look: impl FnMut(&Hand, usize)) {
    for n in 0..frames {
        h.frame(16);
        picture(&h.cv, &format!("film-code-{name}-{n:03}"));
        look(h, n);
    }
}
/// How much light is in a box (points), of all there could be; and where its middle is, up and down.
fn light(cv: &Canvas, (x, y, w, h): Box4) -> (f32, f32) {
    let r = fp::bounds(x, y, w, h);
    let (mut sum, mut down) = (0u64, 0u64);
    for y in r.y0..r.y1 {
        let row: u64 = (r.x0..r.x1).map(|x| u64::from(cv.get(x, y) & 255)).sum();
        (sum, down) = (sum + row, down + row * y as u64);
    }
    (sum as f32 / (r.width() * r.height()) as f32 / 255., down as f32 / sum.max(1) as f32)
}
const TILE: Box4 = (16., GROUND.1 + 150., 3., 36.);
const NEAR: Box4 = (130., GROUND.1 + 118., 100., 24.);
const MARK: Box4 = (28., GROUND.1 + 16., 40., 40.);
const UNDER: Box4 = (24., GROUND.1 + GROUND.2 + 20., 312., 80.);
const TITLE: Box4 = (24., GROUND.1 + GROUND.2 + 20., 312., 28.);

/// The page comes with the code on it: from its first picture on all of it goes the one way a page comes, evenly, and in the end it is the page as it is always drawn, with a code that can be
/// read. (27 December, late, the owner of the code that came out of its middle: "the animation is unnecessary".)
#[test]
fn the_page_comes_with_the_code_on_it() {
    let _look = studio();
    let mut h = phone("first", true);
    h.down_on(&Hit::Show);
    h.lift();
    let mut end = phone("show", true);
    end.a.secret = h.a.secret;
    end.look();
    let ink = |cv: &Canvas, at: Box4| 1. - light(cv, at).0 / light(cv, TILE).0;
    let (near, mark, words) = (ink(&end.cv, NEAR), ink(&end.cv, MARK), light(&end.cv, UNDER).0);
    let mut there = None;
    film(&mut h, "comes", 40, |h, n| {
        let tile = light(&h.cv, TILE).0;
        if tile > 0.1 {
            // (as much of the code as of the tile it lies on, and as much of the words)
            assert!((ink(&h.cv, NEAR) - near).abs() < 0.03 && (ink(&h.cv, MARK) - mark).abs() < 0.03, "picture {n}, {tile} of the tile");
            assert!((light(&h.cv, UNDER).0 / words - tile).abs() < 0.12, "picture {n}: {} of the words, {tile} of the tile", light(&h.cv, UNDER).0 / words);
        }
        if tile == 1. && there.is_none() {
            there = Some(n);
        }
    });
    assert!(there.is_some_and(|n| n < 24), "{there:?}");
    let ring = (180. - 24., GROUND.1 + 168. - 24., 48., 48.);
    let r = fp::bounds(ring.0, ring.1, ring.2, ring.3);
    assert!(h.cv.px.iter().zip(end.cv.px.iter()).enumerate().all(|(i, (a, b))| a == b || r.contains(i as i32 % 720, i as i32 / 720)), "the page as it is always drawn");
    assert_eq!(h.a.composer.view.stirs.get(), 0, "and nothing but the ring goes on");
    assert_eq!(read_off(&h.cv), [h.a.pairing_url()]);
}

/// The internet comes a moment later: until then there is the tile with the ring, and it is only said that there is no code yet if that takes longer. Then the code is there, and the words for
/// it. When the line breaks it is gone as soon.
#[test]
fn a_code_that_comes_later_is_there_at_once_on_a_tile_that_stands() {
    let _look = studio();
    let mut h = phone("first", false);
    h.down_on(&Hit::Show);
    h.lift();
    film(&mut h, "soon", 40, |h, n| {
        assert!(light(&h.cv, UNDER).0 < 0.001 || n < 8, "picture {n}: nothing is said yet");
    });
    film(&mut h, "later", 60, |_, _| {});
    assert!(light(&h.cv, UNDER).0 > 0.01, "now it is");
    h.a.relay_up = true;
    h.a.dirty = true;
    let mut seen = Vec::new();
    film(&mut h, "there", 60, |h, n| {
        assert!(light(&h.cv, TILE).0 > 0.999, "picture {n}: the tile stands");
        seen.push((light(&h.cv, UNDER).0, light(&h.cv, MARK).0));
    });
    assert!(seen.windows(2).all(|w| w[1].1 <= w[0].1 + 1e-4) && seen[7].1 > seen[8].1 - 1e-4 && seen[8].1 == seen[59].1, "all of its light in 120 ms: {seen:?}");
    assert!(seen.iter().position(|s| s.0 < 0.001).is_some_and(|n| (6..12).contains(&n)) && seen[59].0 > 0.01, "the words before went first");
    assert_eq!(read_off(&h.cv), [h.a.pairing_url()]);
    h.a.relay_up = false;
    h.a.dirty = true;
    let mut dark = Vec::new();
    film(&mut h, "goes", 40, |h, n| {
        assert!(light(&h.cv, TILE).0 > 0.999, "picture {n}: the tile stands");
        dark.push(1. - light(&h.cv, MARK).0);
    });
    assert!(dark.windows(2).all(|w| w[1] <= w[0] + 1e-4) && dark[9] < 0.001, "{dark:?}");
    // (no way there at all is another page)
    h.a.no_way = Some(NoWay::Offline);
    h.a.dirty = true;
    film(&mut h, "offline", 30, |_, _| {});
    assert!(light(&h.cv, TILE).0 < 0.01 && h.there(&Hit::Wifi));
}

/// What floats over a page lies on a shade: the page gets darker as the box comes and light again as it goes, every line on it stays where it is, and in the end it is the page as it was. The
/// keys one writes with stay as they are.
#[test]
fn a_page_gets_a_shade_behind_what_floats_over_it() {
    let _look = studio();
    let (mut h, ..) = super::super::tests::with_mac();
    h.a.composer.view.go(Page::Mac);
    h.look();
    // (how sharp the names and the rows over the box are, and how light)
    let seen = |cv: &Canvas| {
        let mut edges = 0u64;
        for y in 60..1000 {
            edges += (1..720).map(|x| u64::from((cv.get(x, y) & 255).abs_diff(cv.get(x - 1, y) & 255)).pow(2)).sum::<u64>();
        }
        (edges, light(cv, (0., 30., 360., 470.)).0)
    };
    let (before, was) = (seen(&h.cv), h.cv.px.to_vec());
    h.down_on(&Hit::Unpair);
    h.lift();
    let mut way = vec![before];
    film(&mut h, "floats", 40, |h, _| way.push(seen(&h.cv)));
    assert!(way[4..].windows(2).all(|w| w[1].0 <= w[0].0 + w[0].0 / 50), "it only gets darker: {way:?}");
    let open = *way.last().unwrap();
    assert!((0.2..0.36).contains(&(open.0 as f64 / before.0 as f64)) && (0.5..0.6).contains(&(open.1 / before.1)), "{before:?} {open:?}");
    h.down_on(&Hit::No);
    h.lift();
    film(&mut h, "falls", 40, |_, _| {});
    // (the two drops are never still)
    let drops = fp::bounds(0., 60., 360., 140.);
    let off = (0..was.len()).filter(|i| h.cv.px[*i] != was[*i] && !drops.contains(*i as i32 % 720, *i as i32 / 720)).count();
    assert_eq!(off, 0, "and there is the page as it was");
    // with the keyboard up a menu has the field and the keys before it, as sharp as they were
    let (mut h, ..) = super::super::tests::with_mac();
    h.a.composer.typing = true;
    h.look();
    let keys = |cv: &Canvas| cv.px[720 * (1600 - 412)..].to_vec();
    let was = keys(&h.cv);
    h.down_on(&Hit::Plus);
    h.lift();
    film(&mut h, "menu", 40, |h, n| assert!(n < 12 || keys(&h.cv) == was, "picture {n}: the keys are as they were"));
}

/// Another code in its place is there at once, and nothing else on the page changes.
#[test]
fn a_new_code_takes_the_place_of_the_old_one() {
    let _look = studio();
    let mut h = phone("show", true);
    h.a.secret = Some([3; 32]);
    h.a.dirty = true;
    let tile = fp::bounds(GROUND.0, GROUND.1, GROUND.2, GROUND.2);
    let ring = fp::bounds(180. - 24., GROUND.1 + 168. - 24., 48., 48.);
    let mut last = h.cv.px.to_vec();
    film(&mut h, "another", 6, |h, n| {
        let off = |i: usize| h.cv.px[i] != last[i] && !ring.contains(i as i32 % 720, i as i32 / 720);
        let changed = (0..720 * 1600).filter(|i| off(*i)).count();
        assert!((0..720 * 1600).all(|i| !off(i) || tile.contains(i as i32 % 720, i as i32 / 720)) && (changed > 0) == (n == 0), "picture {n}: only the code, once: {changed}");
        last = h.cv.px.to_vec();
    });
    assert_eq!(read_off(&h.cv), [h.a.pairing_url()]);
}

#[test]
fn an_address_at_home_is_told_from_one_in_the_internet() {
    for home in ["192.168.1.20:4242", "10.0.0.7:1", "172.20.1.1:9", "169.254.3.3:80"] {
        assert!(at_home(home), "{home}");
    }
    assert!(!at_home("93.184.216.34:4242") && !at_home("somewhere"));
}
