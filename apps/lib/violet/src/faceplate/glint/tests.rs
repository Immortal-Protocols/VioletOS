use super::*;
use crate::{canvas::Rect, faceplate::{dark, look::{hold_worn, settings_from, wear, Settings}, studio as st}};

const X: f32 = 21.5;
const Y: f32 = 10.0;

fn style() -> Style {
    Style { size: 14.0, line: 20.0, weight: 400, ..st::text_style() }
}
/// A black page with something drawn on it.
fn on(clip: Option<Rect>, draw: impl Fn(&mut Canvas)) -> Canvas {
    let mut cv = Canvas::new(300, 80);
    cv.fill(cv.bounds(), 0xFF00_0000);
    cv.set_clip(clip.unwrap_or(cv.bounds()));
    draw(&mut cv);
    cv
}
fn word(f: &Typography, t: f64) -> Canvas {
    on(None, |cv| draw(cv, f, style(), "Thinking", X, Y, dark::SECOND, dark::WHITE, t))
}
fn plain(f: &Typography, ink: Color) -> Canvas {
    on(None, |cv| f.label(cv, style(), "Thinking", X, Y, ink))
}
/// How far (0 to 1) each column of the word is from the quiet tone to the light, where a letter covers a pixel of it whole.
fn lit(cv: &Canvas, whole: &Canvas) -> Vec<(i32, f32)> {
    let far = |c: Color| ((c & 255) as f32 - (dark::SECOND & 255) as f32) / ((dark::WHITE & 255) as f32 - (dark::SECOND & 255) as f32);
    (0..300).filter_map(|x| (0..80).find(|&y| whole.get(x, y) & 255 == 255).map(|y| (x, far(cv.get(x, y))))).collect()
}

#[test]
fn a_round_begins_and_ends_with_the_word_as_it_stands() {
    let _look = hold_worn();
    let f = Typography::load();
    let quiet = plain(&f, dark::SECOND);
    for t in [0.0, PASSES, 1.9, ROUND - 0.001, ROUND, 7.0 * ROUND, -0.1] {
        assert!(word(&f, t).px[..] == quiet.px[..], "{t}");
    }
    assert!(word(&f, 0.85).px[..] != quiet.px[..]);
    // and nothing in it jumps: from one frame to the next no dot changes by more than a part of the way there is
    let mut last = word(&f, 0.0);
    for n in 1..=(2.0 * ROUND / 0.0167) as usize {
        let now = word(&f, n as f64 * 0.0167);
        let far = now.px.iter().zip(last.px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255)).max().unwrap();
        assert!(far <= 20, "frame {n}: {far} of {}", (dark::WHITE & 255) - (dark::SECOND & 255));
        last = now;
    }
}

#[test]
fn the_light_is_one_soft_hill_and_the_letters_keep_their_edges() {
    let _look = hold_worn();
    let f = Typography::load();
    let (quiet, light) = (plain(&f, dark::SECOND), plain(&f, dark::WHITE));
    for t in [0.4, 0.7, 0.85, 1.0, 1.3] {
        let cv = word(&f, t);
        // up to its middle there is more of it in every column, and then less
        let lit = lit(&cv, &light);
        let top = (0..lit.len()).max_by(|a, b| lit[*a].1.total_cmp(&lit[*b].1)).unwrap();
        assert!(lit[..=top].windows(2).all(|w| w[1].1 >= w[0].1) && lit[top..].windows(2).all(|w| w[1].1 <= w[0].1), "{t}: {lit:?}");
        let (middle, reach) = at(t, f.width(style(), "Thinking")).unwrap();
        let near = lit.iter().map(|(x, _)| ((*x as f32 + 0.5) / SCALE - X - middle).abs() / reach).fold(1.0, f32::min);
        assert!((lit[top].1 - band(near)).abs() < 0.02 && (near > 0.1 || lit[top].1 > 0.97), "{t}: all of it in its middle: {} at {near}", lit[top].1);
        // no edge: from one column to the next it is only a little more
        assert!(lit.windows(2).filter(|w| w[1].0 == w[0].0 + 1).all(|w| (w[1].1 - w[0].1).abs() < 0.06), "{t}: {lit:?}");
        // each dot is as much letter as it always is: as far between the two printed words as the light of its column says
        for (n, px) in cv.px.iter().enumerate() {
            let share = band((((n % 300) as f32 + 0.5) / SCALE - X - middle) / reach);
            let (a, b) = ((quiet.px[n] & 255) as f32, (light.px[n] & 255) as f32);
            assert!(((px & 255) as f32 - (a + (b - a) * share)).abs() <= 2.0, "{t} at {} {}: {px:x} between {a} and {b}, {share}", n % 300, n / 300);
        }
    }
}

#[test]
fn it_crosses_every_word_in_the_same_time_from_outside_to_outside() {
    for w in [20.0, 57.0, 160.0] {
        let reach = at(0.0, w).unwrap().1;
        assert_eq!(reach, w / 4.0);
        assert!(band(0.0) == 1.0 && band(0.19) == 1.0 && (band(0.6) - 0.5).abs() < 1e-6 && band(1.0) == 0.0, "full in its middle, half of it half way out, and nothing at its end");
        assert!((at(0.0, w).unwrap().0 + reach).abs() < 1e-3 && (at(PASSES - 1e-6, w).unwrap().0 - w - reach).abs() < 0.01, "{w}");
        assert!(at(PASSES, w).is_none());
        assert!((at(PASSES / 2.0, w).unwrap().0 - w / 2.0).abs() < 1e-3, "half way it is in the middle");
        // evenly, from its first moment to its last
        let speed = |t: f64| (at(t + 0.01, w).unwrap().0 - at(t, w).unwrap().0) / 0.01;
        assert!([0.0, 0.4, 0.9, PASSES - 0.0101].iter().all(|t| (speed(*t) - speed(0.5)).abs() < 0.02 * speed(0.5)));
    }
}

#[test]
fn only_what_may_be_drawn_is_and_nothing_beside_the_word() {
    let _look = hold_worn();
    let f = Typography::load();
    let whole = word(&f, 0.55);
    let inked: Vec<i32> = (0..300).filter(|x| (0..80).any(|y| whole.get(*x, y) & 255 > 0)).collect();
    let w = f.width(style(), "Thinking");
    assert!(inked[0] >= (X * SCALE) as i32 - 1 && *inked.last().unwrap() <= ((X + w) * SCALE) as i32 + 1, "{inked:?}");
    // a part of it is that part of the whole
    for clip in [Rect::new(60, 24, 91, 50), Rect::new(0, 0, 70, 80), Rect::new(101, 0, 300, 35)] {
        let part = on(Some(clip), |cv| draw(cv, &f, style(), "Thinking", X, Y, dark::SECOND, dark::WHITE, 0.55));
        for (n, p) in part.px.iter().enumerate() {
            let (x, y) = (n as i32 % 300, n as i32 / 300);
            assert_eq!(*p, if clip.contains(x, y) { whole.px[n] } else { 0xFF00_0000 }, "{x} {y} in {clip:?}");
        }
    }
    // and where none of it may be, nothing is
    for clip in [Rect::new(200, 0, 300, 80), Rect::new(0, 60, 300, 80), Rect::new(50, 50, 50, 50)] {
        assert!(on(Some(clip), |cv| draw(cv, &f, style(), "Thinking", X, Y, dark::SECOND, dark::WHITE, 0.55)).px.iter().all(|p| *p == 0xFF00_0000));
    }
    // the word may begin outside the canvas, or end there
    for x in [-30.0, 130.0] {
        on(None, |cv| draw(cv, &f, style(), "Thinking", x, Y, dark::SECOND, dark::WHITE, 0.55));
    }
}

#[test]
fn inks_that_are_only_half_there_and_the_dark_are_taken_as_a_label_takes_them() {
    let _look = hold_worn();
    let f = Typography::load();
    let page = |dark: bool, draw: &dyn Fn(&mut Canvas)| {
        let mut cv = Canvas::new(300, 80);
        cv.in_the_dark(dark);
        cv.fill(cv.bounds(), st::GROUND);
        draw(&mut cv);
        cv
    };
    // (the columns in the middle of the light have all of it)
    let w = f.width(style(), "Building");
    let (l, r) = (((60.0 + w * 0.46) * SCALE) as usize, ((60.0 + w * 0.54) * SCALE) as usize);
    for dark in [false, true] {
        let of = |ink: Color| page(dark, &|cv| f.label(cv, style(), "Building", 60.0, Y, ink));
        let lit = page(dark, &|cv| draw(cv, &f, style(), "Building", 60.0, Y, st::FAINT, st::INK, PASSES / 2.0));
        assert!(lit.px.iter().zip(of(st::INK).px.iter()).enumerate().filter(|(n, _)| (l..r).contains(&(n % 300))).all(|(_, (a, b))| (a & 255).abs_diff(b & 255) <= 4), "{dark}");
        let quiet = page(dark, &|cv| draw(cv, &f, style(), "Building", 60.0, Y, st::FAINT, st::INK, 1.85));
        assert!(quiet.px[..] == of(st::FAINT).px[..], "{dark}");
    }
}

#[test]
fn a_loop_may_sleep_while_the_word_stands() {
    let _look = hold_worn();
    assert!(moves(0.0, 0.016) && moves(1.6, 1.61) && moves(1.7, 1.9), "the light is on its way, or has just left");
    assert!(!moves(1.75, 1.95) && !moves(1.8 + 3.0 * ROUND, 1.9 + 3.0 * ROUND) && !moves(0.5, 0.5));
    assert!(moves(1.8, 2.05) && moves(1.8, 9.0) && moves(ROUND, ROUND + 0.01), "the next one comes");
    // it says so for every frame that is another one than the last
    let f = Typography::load();
    let mut last = word(&f, 0.0);
    for n in 0..(2.0 * ROUND / 0.05) as usize {
        let (a, b) = (n as f64 * 0.05, (n + 1) as f64 * 0.05);
        let now = word(&f, b);
        assert!(moves(a, b) || now.px[..] == last.px[..], "{a} to {b}");
        last = now;
    }
}

#[test]
fn whoever_wants_nothing_to_move_reads_the_word_in_its_light() {
    let _look = hold_worn();
    let f = Typography::load();
    wear(settings_from(&[("reduce", "on")]));
    let light = plain(&f, dark::WHITE);
    assert!([0.0, 0.3, 0.55, 1.6].iter().all(|t| word(&f, *t).px[..] == light.px[..]) && !moves(0.0, 0.5));
    wear(Settings::default());
}

/// GLINT=DIR cargo test -p violet --release glint -- --nocapture: how it looks (DIR/NAME.ppm, a row for each moment), and what a
/// frame of it takes.
#[test]
fn a_picture_of_it() {
    let Ok(dir) = std::env::var("GLINT") else { return };
    let _look = hold_worn();
    wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
    let f = Typography::load();
    let sets: [(&str, Color, Color, Color, f32); 4] = [("black-14", dark::BLACK, dark::SECOND, dark::WHITE, 14.0), ("white-14", st::GROUND, 0xFF8F_8F8F, st::INK, 14.0), ("key-15", st::KEY, 0xFF80_8080, st::ON_KEY, 15.0), ("white-key-15", dark::WHITE, 0xFF8F_8F8F, st::INK, 15.0)];
    for (name, ground, quiet, light, size) in sets {
        let style = Style { size, ..style() };
        let mut cv = Canvas::new(720, 14 * 56);
        cv.fill(cv.bounds(), ground);
        for n in 0..14 {
            for (word, x) in [("Thinking", 14.0), ("Speaking", 92.0), ("Muted", 170.0), ("Allow it on your phone", 222.0)] {
                draw(&mut cv, &f, style, word, x, 28.0 * n as f32 + 4.0, quiet, light, n as f64 * 0.1);
            }
        }
        let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
        out.extend(cv.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
        std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
        let begin = std::time::Instant::now();
        (0..2000).for_each(|n| draw(&mut cv, &f, style, "Thinking", 14.0, 4.0, quiet, light, n as f64 * 0.0005));
        let lit = begin.elapsed();
        (0..2000).for_each(|_| f.label(&mut cv, style, "Thinking", 14.0, 4.0, quiet));
        println!("{name}: {:.1} us, printed {:.1} us", lit.as_secs_f64() * 500.0, (begin.elapsed() - lit).as_secs_f64() * 500.0);
    }
    wear(Settings::default());
}
