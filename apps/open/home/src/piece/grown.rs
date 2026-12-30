//! A tile between its four sizes: it is what it is at each of them, and goes from one to the other without a step.
use super::*;
use crate::bento::{Home, TileSize};
use crate::tile::{self, Face};
use violet::faceplate::{self as fp, Typography};

/// The pictures of a tile, as Home draws them.
fn looks(fonts: &Typography, label: &str, picture: &str, new_install: bool) -> [Look; 4] {
    TileSize::ALL.map(|size| {
        let ([w, h], ground) = (size.large().map(fp::px), fp::g().chassis);
        let mut cv = Canvas::new(w as usize, h as usize);
        let all = cv.bounds();
        cv.fill(all, ground);
        let face = Face { label, picture, frame: 0, live: None, pressed: false, lead: false, running: false, new_install, index: false, bare: false };
        tile::draw_moved(&mut cv, fonts, all, size.modules(), &face, all, false);
        cv.reset_clip();
        let app = crate::ui::App { name: picture.into(), title: label.into() };
        Look::of(cv, &Shape::of(w as usize, h as usize), ground, Home::sign_box(&app, size.modules(), size.large()[1]))
    })
}
fn page() -> Canvas {
    let mut c = Canvas::new(720, 420);
    c.fill(c.bounds(), fp::g().chassis);
    c
}
fn grown(looks: &[Look; 4], large: [f32; 2], size: f32, bulge: f32, side: f32) -> Canvas {
    let mut c = page();
    let all = c.bounds();
    Grown { looks: looks.each_ref(), at: [24.0, 40.0], large, size, bulge: [bulge; 2], side }.lay(&mut c, Tone::OWN, all);
    c
}
fn far(a: &Canvas, b: &Canvas) -> u32 {
    a.px.iter().zip(b.px.iter()).map(|(a, b)| (0..3).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap()).max().unwrap()
}
const APPS: [(&str, &str); 5] = [("Compass", "compass"), ("Tide Table", "weather"), ("Notes", "notes"), ("Neon Siege Breaker", "x"), ("Donaudampfschifffahrt", "z")];

/// At each of its sizes, with no finger on it, it is that picture: nothing changes as a finger takes the corner, nor as it comes to rest. Also one that is new, with the line round it; by day and in the dark.
#[test]
fn at_each_of_its_sizes_it_is_the_tile_itself() {
    let _look = fp::look::hold_worn();
    let fonts = Typography::load();
    for (look, new_install) in [("light", false), ("dark", false), ("light", true), ("dark", true)] {
        fp::look::wear(fp::look::settings_from(&[&fp::look::PHONE_BASE[..], &[("appearance", look)]].concat()));
        for (label, picture) in APPS {
            let looks = looks(&fonts, label, picture, new_install);
            for (own, size) in looks.iter().zip(TileSize::ALL) {
                let mut is = page();
                let all = is.bounds();
                own.lay(&mut is, Pose::at(24.0, 40.0), Tone::OWN, all);
                // ("New" stands at the right side of a tile, and goes with its name: only there is a step, as it comes to rest)
                let far = far(&grown(&looks, size.large().map(|v| v * fp::SCALE), 1.0, 0.0, 1.0), &is);
                assert!(far <= 3, "{label} {look} {new_install} {size:?}: {far}");
            }
        }
    }
    fp::look::wear(fp::look::Settings::default());
}

/// From one size to the next, a point at a time: its name and its sign are there all the way, whole, and never on each other; what is another from picture to picture is little; and where the corner bulges out after a finger there is no
/// hole, and beside it nothing.
#[test]
fn it_goes_from_one_size_to_the_other_without_a_step() {
    let _look = fp::look::hold_worn();
    fp::look::wear(fp::look::settings_from(&fp::look::PHONE_BASE));
    let fonts = Typography::load();
    let ink = |c: &Canvas| c.px.iter().map(|p| u64::from(240u32.saturating_sub(p & 255))).sum::<u64>() as f32;
    for (label, picture) in APPS {
        let looks = looks(&fonts, label, picture, false);
        let one_line = !label.contains("Siege");
        let whole = TileSize::ALL.map(|s| ink(&grown(&looks, s.large().map(|v| v * fp::SCALE), 1.0, 0.0, 1.0)));
        for (from, to) in [(1, 0), (1, 3), (0, 3), (0, 2), (2, 3), (1, 2)] {
            let [a, b] = [from, to].map(|n: usize| TileSize::ALL[n].large().map(|v| v * fp::SCALE));
            let n = 60;
            let mut was: Option<Canvas> = None;
            for k in 0..=n {
                let k = k as f32 / n as f32;
                let c = grown(&looks, [0, 1].map(|i| a[i] + (b[i] - a[i]) * k), 1.0, 0.0, 1.0);
                if one_line && !label.starts_with("Donau") {
                    let (all, least) = (ink(&c), whole[from].min(whole[to]));
                    assert!(all > 0.93 * least && all < 1.07 * whole[from].max(whole[to]), "{label} {from} to {to} at {k}: {all} of {least}: all of it is there");
                }
                if let Some(was) = was {
                    let other = was.px.iter().zip(c.px.iter()).filter(|(a, b)| (*a & 255).abs_diff(*b & 255) > 60).count();
                    assert!(other < 7000, "{label} {from} to {to} at {k}: {other} dots at once");
                }
                was = Some(c);
            }
        }
        // (a pixel of the page inside the tile would be a hole; the corner is out, and nothing else is)
        for side in [1.0, -1.0] {
            let [w, h] = TileSize::Half.large().map(|v| v * fp::SCALE);
            let (is, out) = (grown(&looks, [w, h], 1.0, 0.0, side), grown(&looks, [w, h], 1.0, 3.6, side));
            let page = fp::g().chassis;
            let near = |x: i32, y: i32| (if side < 0.0 { x - 24 } else { 24 + w as i32 - x }).abs() < 110 && (40 + h as i32 - y).abs() < 110;
            for y in 0..420 {
                for x in 0..720 {
                    let (a, b) = (is.get(x, y), out.get(x, y));
                    assert!(near(x, y) || a == b, "{label} {side}: {x} {y}");
                    assert!(a == page || b != page || (a & 255) > 246, "{label} {side}: a hole at {x} {y}");
                }
            }
            let foot = |c: &Canvas| (0..420).rev().find(|y| (0..720).any(|x| c.get(x, *y) != page)).unwrap();
            assert!((3..=4).contains(&(foot(&out) - foot(&is))), "{label}: out by {}", foot(&out) - foot(&is));
        }
    }
    fp::look::wear(fp::look::Settings::default());
}
