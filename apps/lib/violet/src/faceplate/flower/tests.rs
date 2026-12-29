use super::*;

const FILMS: [(Film, &str); 2] = [(Film::Seed, "live"), (Film::Day, "day")];
fn at(t: f32) -> Moment {
    Moment { t, ..Moment::default() }
}
/// It white on black, `side` high, with 20 pixels round its box.
fn picture(film: Film, m: Moment, side: f32) -> Canvas {
    let n = (side * SCALE) as usize + 40;
    let mut cv = Canvas::new(n, n);
    cv.px.fill(0xff00_0000);
    let mid = n as f32 / 2. / SCALE;
    draw(&mut cv, film, m, (mid, mid), side, 0xffff_ffff, 1.);
    cv
}
fn sum(cv: &Canvas) -> f32 {
    cv.px.iter().map(|c| (c & 255) as f32 / 255.).sum()
}

/// `FLOWER_SHEET=DIR`: 24 moments of each film at 24, 48 and 200 points, black on white, as the canvas draws them (companion/mac/taste/os-store/v26/flower-sheet.html draws the same), to be held beside each other.
#[test]
fn the_same_as_on_the_canvas() {
    let Ok(dir) = std::env::var("FLOWER_SHEET") else { return };
    for (film, name) in FILMS {
        for side in [24., 48., 200.] {
            let cell = side + 12.;
            let mut cv = Canvas::new((8. * cell * SCALE) as usize, (3. * cell * SCALE) as usize);
            cv.px.fill(0xffff_ffff);
            for i in 0..24 {
                draw(&mut cv, film, at((i as f32 + 0.5) / 24. * film.long()), (((i % 8) as f32 + 0.5) * cell, ((i / 8) as f32 + 0.5) * cell + side / 2. - 2. - foot(film, side)), side, 0xff00_0000, 1.);
            }
            let mut out = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/rs-{name}-{side}.ppm"), out).unwrap();
        }
    }
}

/// What the canvas draws at 48 points in those 24 moments, in a box of 60 points: how much ink there is (pixels), and where the middle of it is. (Measured in its own drawing, by Chrome.)
const CANVAS: [[(f32, f32, f32); 24]; 2] = [
    [(177., 59.6, 102.2), (147., 59.6, 103.3), (180., 59.2, 102.0), (179., 59.2, 102.0), (178., 60.5, 102.4), (173., 59.8, 102.6), (282., 61.9, 91.8), (556., 56.1, 79.4), (615., 59.1, 77.5), (636., 59.7, 75.3), (626., 59.5, 73.7), (665., 60.4, 75.1), (1100., 57.7, 56.8), (1064., 59.8, 57.1), (1063., 66.9, 57.9), (1053., 62.5, 57.6), (1069., 53.5, 57.0), (1059., 64.2, 57.5), (1065., 60.6, 57.3), (1094., 59.4, 55.0), (1055., 64.1, 59.0), (968., 63.8, 66.5), (454., 59.8, 86.5), (209., 57.7, 101.4)],
    [(445., 59.3, 72.2), (448., 59.6, 72.2), (469., 59.7, 71.3), (523., 60.2, 69.4), (687., 61.0, 67.5), (907., 61.2, 67.2), (998., 61.2, 67.0), (1110., 61.2, 67.1), (1201., 60.9, 67.2), (1260., 60.6, 67.3), (1279., 60.3, 67.4), (1280., 59.9, 67.4), (1281., 59.6, 67.3), (1280., 59.4, 67.4), (1280., 59.2, 67.4), (1280., 59.0, 67.3), (1282., 58.8, 67.3), (1276., 58.9, 67.1), (1193., 58.7, 66.0), (1027., 58.1, 64.7), (718., 58.4, 65.2), (472., 58.7, 70.9), (445., 58.9, 72.3), (446., 59.1, 72.2)],
];
#[test]
fn it_is_the_drawing_of_the_canvas() {
    for ((film, name), on_the_canvas) in FILMS.into_iter().zip(CANVAS) {
        for (i, (ink, x, y)) in on_the_canvas.into_iter().enumerate() {
            let mut cv = Canvas::new(120, 120);
            cv.px.fill(0xff00_0000);
            draw(&mut cv, film, at((i as f32 + 0.5) / 24. * film.long()), (30., 30. + 22. - foot(film, 48.)), 48., 0xffff_ffff, 1.);
            let is = sum(&cv);
            let middle = |of: &dyn Fn(usize) -> usize| cv.px.iter().enumerate().map(|(n, c)| (c & 255) as f32 / 255. * of(n) as f32).sum::<f32>() / is;
            let (mx, my) = (middle(&|n| n % 120), middle(&|n| n / 120));
            assert!((is - ink).abs() < 3. + ink * 0.015 && (mx - x).abs() < 0.3 && (my - y).abs() < 0.3, "{name} {i}: {is} at {mx} {my}, on the canvas {ink} at {x} {y}");
        }
    }
}

/// The blossom of the day: nothing jumps. From one picture to the next, sixty a second, hardly anything is another, also as the film begins again.
#[test]
fn the_day_never_jumps() {
    let film = Film::Day;
    for side in [24., 100.] {
        let n = (film.long() * 60.) as usize;
        let most = sum(&picture(film, at(film.bloom()), side));
        let mut was = picture(film, at(film.long() - 1. / 60.), side);
        for i in 0..n {
            let is = picture(film, at(i as f32 / 60.), side);
            let other = is.px.iter().zip(was.px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255) as f32 / 255.).sum::<f32>() / most;
            assert!(other < 0.28, "{side} at {}: {other} of it is another at once", i as f32 / 60.);
            was = is;
        }
    }
}

/// The seed's film is drawn as one is: twelve drawings a second, each held till the next. Its sheets are changed six times a second, also while the film stands somewhere, and then there are three; where it stands with nothing going on it is one picture.
#[test]
fn the_seed_is_twelve_drawings_a_second() {
    for side in [24., 100.] {
        let (mut was, mut others) = (picture(Film::Seed, at(0.), side), 0);
        for i in 1..=500 {
            let is = picture(Film::Seed, at(i as f32 / 60.), side);
            if is.px[..] != was.px[..] {
                assert!(i % 5 == 0, "{side}: another drawing after {i} sixtieths");
                others += 1;
            }
            was = is;
        }
        assert!((60..=100).contains(&others), "{side}: {others} drawings");
        // (it begins again where it ended: there is as little on the ground as there was)
        let [end, begins] = [99.5, 0.].map(|f| sum(&picture(Film::Seed, at(f / DRAWN), side)));
        assert!((end - begins).abs() < 0.35 * begins, "{side}: {end} and {begins}");
        let sheets: Vec<Canvas> = (0..12).map(|i| picture(Film::Seed, Moment { lives: i as f32 / DRAWN, ..at(46. / DRAWN) }, side)).collect();
        for (i, s) in sheets.iter().enumerate() {
            assert!((0..12).all(|k| (s.px[..] == sheets[k].px[..]) == (i / 2 % 3 == k / 2 % 3)), "{side}: {i}");
        }
        let far = |a: &Canvas, b: &Canvas| a.px.iter().zip(b.px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255) as f32 / 255.).sum::<f32>() / sum(a);
        assert!(far(&sheets[0], &sheets[2]) < 0.6, "{side}: a sheet is hardly another: {}", far(&sheets[0], &sheets[2]));
    }
}

/// How it sways in bloom goes round: at both ends it stands as it does without.
#[test]
fn in_bloom_it_sways_and_comes_back() {
    let stands = |sways: f32| picture(Film::Seed, Moment { t: SWAYS.1 / DRAWN, lives: 0., sways, much: 1. }, 100.);
    let rests = picture(Film::Seed, at(SWAYS.1 / DRAWN), 100.);
    assert!(stands(0.).px[..] == rests.px[..] && stands(5.).px[..] != rests.px[..] && stands(12.).px[..] != stands(5.).px[..]);
    assert!([F3.lean, F3.arm].iter().all(|k| keys(k, SWAYS.0).abs() < 1e-6 && keys(k, SWAYS.1).abs() < 1e-6));
}

/// Whoever puts a flower beside something else knows how far it reaches in bloom, where it stands straight, and how far under its middle it stands (`made::flower_reaches`).
#[test]
fn it_reaches_as_far_as_is_said() {
    let _look = crate::faceplate::look::hold_worn();
    for (work, film) in [("flower", Film::Seed), ("blossom", Film::Day)] {
        crate::faceplate::look::wear(crate::faceplate::look::settings_from(&[("form", "studio"), ("work", work)]));
        let (mut wide, mut low) = (0, 0);
        for i in 0..22 {
            let cv = picture(film, Moment { t: if film == Film::Seed { SWAYS.1 / DRAWN } else { film.bloom() }, lives: i as f32 / DRAWN, ..Moment::default() }, 60.);
            let mid = cv.w as i32 / 2;
            for (n, _) in cv.px.iter().enumerate().filter(|(_, c)| *c & 255 > 40) {
                (wide, low) = (wide.max(((n % cv.w) as i32 - mid).abs()), low.max((n / cv.w) as i32 - mid + 1));
            }
        }
        let (is, said) = ((wide as f32 / SCALE / 60., low as f32 / SCALE / 60.), crate::faceplate::made::flower_reaches());
        assert!((is.0 - said.0).abs() < 0.025 && (is.1 - said.1).abs() < 0.025, "{work}: it reaches {is:?}, and {said:?} is said");
    }
    crate::faceplate::look::wear(crate::faceplate::look::Settings::default());
}

/// All of it stands in its box, whatever it does.
#[test]
fn it_stays_in_its_box() {
    for (film, name) in FILMS {
        for side in [24., 100.] {
            let (mut wide, mut high, mut low) = (0, 0, 0);
            for i in 0..(film.long() * 20.) as usize {
                // (the seed's stands and sways only where it is open, and where it waits)
                for (lives, much) in [(0., 0.), (1.6, 0.), (4.8, if film == Film::Seed && (34..47).contains(&((i as f32 / 20. * DRAWN) as i32)) { 0.75 } else { 0. })] {
                    // (nothing is cut off at the side of what it is drawn in)
                    let cv = picture(film, Moment { t: i as f32 / 20., lives, sways: (i % 22) as f32, much }, side);
                    let mid = cv.w as i32 / 2;
                    for (n, _) in cv.px.iter().enumerate().filter(|(_, c)| *c & 255 > 0) {
                        let (x, y) = ((n % cv.w) as i32 - mid, (n / cv.w) as i32 - mid);
                        (wide, high) = (wide.max(x.abs()), high.max(-y));
                        low = low.max(y);
                    }
                }
            }
            println!("{name} {side}: {} beside its middle, {} over it, {} under it, of its side", wide as f32 / SCALE / side, high as f32 / SCALE / side, low as f32 / SCALE / side);
            assert!(wide as f32 / SCALE <= side * 0.46 + 1. && high.max(low) as f32 / SCALE <= side * 0.5 + 1.5, "{name} {side}: {wide} {high} {low}");
        }
    }
}

/// It stands on whatever is there: on one tone it is what filling its leaves with that would be, and where nothing of a line is the page is untouched, inside of a petal, too.
#[test]
fn it_hides_what_is_behind_and_nothing_of_the_page() {
    let m = at(SWAYS.1 / DRAWN);
    let shape = picture(Film::Seed, m, 100.);
    let mut on = Canvas::new(shape.w, shape.h);
    let page = |n: usize| 0xff00_0000 | (n as u32).wrapping_mul(2_654_435_761) >> 8;
    (0..on.px.len()).for_each(|n| on.px[n] = page(n));
    let mid = on.w as f32 / 2. / SCALE;
    draw(&mut on, Film::Seed, m, (mid, mid), 100., 0xffff_ffff, 1.);
    assert!((0..on.px.len()).all(|n| shape.px[n] & 255 > 0 || on.px[n] == page(n)));
    // the stem ends under the blossom: over it, and in the petal over that, there is no line
    let line = |x: f32, y: f32| shape.get(((mid + x) * SCALE) as i32, ((mid + y) * SCALE) as i32) & 255;
    let k = 100. / 182.;
    let column: Vec<bool> = (100..180).map(|y| line(-13. * k, 48. - y as f32 * k) > 128).collect();
    // (from its tip down: its line, much that is empty, and its line again)
    let mut runs: Vec<(bool, usize)> = Vec::new();
    for ink in column.into_iter().rev() {
        match runs.last_mut() { Some(r) if r.0 == ink => r.1 += 1, _ => runs.push((ink, 1)) }
    }
    assert!(runs.len() > 4 && !runs[0].0 && runs[1].1 < 6 && runs[2].1 >= 12 && runs[3].0, "a petal is empty inside, and has a line round it: {runs:?}");
}

/// `cargo test --release -p violet how_long_a_flower_takes -- --ignored --nocapture`, beside her ring. A phone takes 10 to 15 times as long.
#[test]
#[ignore = "a measurement, not a check"]
fn how_long_a_flower_takes() {
    use crate::faceplate::ring::{self, Mode, Ring};
    let mut cv = Canvas::new(500, 500);
    let clock = |does: &mut dyn FnMut(f32)| {
        // (the best of several: others work on this machine, too)
        (0..12).map(|_| {
            let t = std::time::Instant::now();
            (0..100).for_each(|i| does(i as f32 / 100.));
            t.elapsed().as_secs_f64() * 10.
        }).fold(f64::MAX, f64::min)
    };
    for side in [24f32, 48., 60., 100., 190.] {
        let mut her = Ring::settled(if side < 90. { ring::POINTS } else { ring::TALK_POINTS }, Mode::Fetch, 3.);
        let ring = clock(&mut |k| { her.step(1. / 30.); her.closes(k); her.draw_faint(&mut cv, 125., 125., side, 0xffff_ffff, 1.) });
        for (film, name) in FILMS {
            let all = clock(&mut |k| draw(&mut cv, film, at(k * film.long()), (125., 125.), side, 0xffff_ffff, 1.));
            let bloom = clock(&mut |k| draw(&mut cv, film, at(film.bloom() + k * 0.1), (125., 125.), side, 0xffff_ffff, 1.));
            println!("{side} points: her ring {ring:.3} ms, {name} {all:.3} ms, in bloom {bloom:.3} ms");
        }
    }
}
