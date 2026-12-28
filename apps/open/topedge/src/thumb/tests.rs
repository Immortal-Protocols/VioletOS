use super::*;

/// Every number the four move by, as they were at midday of 27 December (commit 1eb87779), written out: how far a spring of its two poles is after so many seconds, and where sign and word stand then. `then` so far under the drop's place
/// she is, `meant` as much the thumb means it.
fn path_of(i: usize, come: f32, meant: f32) -> (f32, f32) {
    let (x, y) = [(64.5, 681.5), (139.5, 652.0), (220.5, 652.0), (295.5, 681.5)][i];
    // (up by the same curve as across: straight along the spring, as it was, it rose on for twelve pictures after all else stood, `nothing_creeps_once_the_rest_stands`)
    (180.0 + (x - 180.0) * smooth(0.2, 1.0, come), y + 34.0 * (1.0 - smooth(0.2, 1.0, come)) - 5.0 * meant)
}
fn after(seconds: f32, response: f32) -> f32 {
    let w = std::f32::consts::TAU / response * seconds;
    1.0 - (1.0 + w) * (-w).exp()
}
/// (her ring goes on by itself: only what stands over it is looked at)
fn words_of(t: &Thumb, w: &mut Within) -> Vec<u8> {
    t.draw(w, Rect::new(0, 0, 720, 1600));
    w.cv.px[..720 * 190].iter().map(|p| *p as u8).collect()
}
fn apart(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

/// The owner, 28 December: "we had it perfect once, the only problem was some slight pixel shift". Opening, under a thumb that goes from one to the next, let go of and closing, sign and word stand where they stood then, in every picture,
/// to a twentieth of a pixel; their black goes with them; there is nothing but black behind them; and the last picture that moves is the one that stays: nothing shifts.
#[test]
fn they_go_the_way_they_went() {
    let mut within = Within::new(&Typography::load());
    let mut t = Thumb::default();
    t.sit(true, true);
    t.called(false);
    let near = |t: &Thumb, i: usize, is: (f32, f32), what: &str| {
        let at = t.stands(i);
        assert!((at.0 - is.0).abs() < 0.03 && (at.1 - is.1).abs() < 0.03, "{what}: {i} is at {at:?} and was at {is:?}");
    };
    let settles = |t: &mut Thumb, within: &mut Within, what: &str| {
        let mut last = words_of(t, within);
        for n in 0..120 {
            step(t);
            let now = words_of(t, within);
            if !t.moving() {
                assert!(apart(&now, &last) <= 3, "{what}: the last picture that moves is the one that stays: {}", apart(&now, &last));
                return now;
            }
            assert!(n < 110, "{what}: it does not end");
            last = now;
        }
        last
    };
    for n in 1..=36 {
        step(&mut t);
        (0..4).for_each(|i| near(&t, i, path_of(i, after(n as f32 / 60.0, 0.50), 0.0), "it opens"));
    }
    let rest = settles(&mut t, &mut within, "it opens");
    (0..4).for_each(|i| assert_eq!(t.stands(i), AT[i]));
    // the thumb comes down on one, and goes on to the next
    assert_eq!(t.down(AT[1].0 + 12.0, AT[1].1 + 9.0), Did::Meant);
    let foot = |t: &Thumb, i: usize| (0..200).map(|k| AT[i].1 - 60.0 + k as f32 * 0.1).find(|y| t.liquid().at(AT[i].0, *y) < 0.0).unwrap();
    let black = foot(&t, 1);
    for n in 1..=20 {
        step(&mut t);
        near(&t, 1, path_of(1, 1.0, after(n as f32 / 60.0, 0.22)), "it is meant");
        [0, 2, 3].into_iter().for_each(|i| assert_eq!(t.stands(i), AT[i], "the others stand"));
    }
    assert!((6.0..10.0).contains(&(black - foot(&t, 1))), "its black swells and rises with it: {}", black - foot(&t, 1));
    let meant = settles(&mut t, &mut within, "it is meant");
    // (white it is, a little lighter than the others; and behind it there is nothing but black)
    let (x, y) = ((AT[1].0 * SCALE) as usize, (AT[1].1 * SCALE) as usize - FROM as usize);
    let round = |px: &[u8], far: usize| (0..40).map(|k| (k as f32 * 9.0).to_radians().sin_cos()).map(|(s, c)| px[(y as f32 + far as f32 * s) as usize * 720 + (x as f32 + far as f32 * c) as usize]).max().unwrap();
    assert!((60..68).all(|far| round(&meant, far) == 0), "nothing lies behind it");
    assert_eq!(t.moved(AT[2].0 - 9.0, AT[2].1 + 6.0, false), Did::Meant);
    for n in 1..=20 {
        step(&mut t);
        let k = after(n as f32 / 60.0, 0.22);
        near(&t, 2, path_of(2, 1.0, k), "the thumb goes on");
        near(&t, 1, path_of(1, 1.0, 1.0 - k), "the thumb goes on");
    }
    t.moved(180.0, 540.0, false);
    assert!(settles(&mut t, &mut within, "beside them") == rest, "beside them everything is as it was");
    t.goes(false);
    for n in 1..=24 {
        step(&mut t);
        (0..4).for_each(|i| near(&t, i, path_of(i, 1.0 - after(n as f32 / 60.0, 0.40), 0.0), "it closes"));
    }
}

fn step(t: &mut Thumb) {
    t.step(1.0 / 60.0, t.clock + 1.0 / 60.0);
}
fn run(t: &mut Thumb, frames: usize) {
    (0..frames).for_each(|_| step(t));
}

/// How far each part of it still is from where it rests (device pixels): the outer and the inner sign across and up, their rounds, her ring, and the black where one sees it: over a sign, beside an outer one, at its side below, and its foot.
const PARTS_OF_IT: [&str; 9] = ["sign x", "sign y", "round x", "round y", "ring", "black over", "black beside", "black's side", "foot"];
fn places(t: &Thumb) -> [f32; 9] {
    let l = t.liquid();
    // (from inside the black straight out to its edge, to a hundredth of a point)
    let edge = |x: f32, y: f32, (dx, dy): (f32, f32)| {
        let (mut a, mut b) = (0.0f32, 120.0f32);
        for _ in 0..16 {
            let m = 0.5 * (a + b);
            if l.at(x + dx * m, y + dy * m) < 0.0 { a = m } else { b = m }
        }
        a
    };
    let ((x0, y0), (rx, ry)) = (t.stands(0), t.round_at(0));
    [x0, y0, rx, ry, t.ring_at().1, edge(AT[1].0, AT[1].1, (0.0, -1.0)), edge(AT[0].0 + 10.0, AT[0].1, (-1.0, 0.0)), edge(180.0, 762.0, (1.0, 0.0)), edge(180.0, 750.0, (0.0, 1.0))].map(|v| v * SCALE)
}

/// **Nothing creeps on once the rest stands** (28 December 2026, the owner: "eventually all icons settle on their position; on the last few frames where they should be settling they then shift up weirdly"). Sign and word came up straight
/// along the spring, and across, with their rounds, by a curve that has no speed left at its end: for some twelve pictures they crept up by the last one and a half pixels in a black that stood. All of it lands by one progress now. As it opens and
/// as it closes: no part has more than a third of a pixel to go once half of them have less than a tenth.
#[test]
fn nothing_creeps_once_the_rest_stands() {
    let show = std::env::var_os("THUMB_SHOW").is_some();
    // (from the drop on Home; back into it; and out of the glass's foot, in an application)
    for (what, sits, closes) in [("opens", true, false), ("closes", true, true), ("comes", false, false)] {
        let mut t = Thumb::default();
        t.sit(sits, true);
        t.called(closes);
        if closes {
            t.goes(false);
        }
        let mut all = vec![places(&t)];
        while t.moving() {
            step(&mut t);
            all.push(places(&t));
        }
        let rest = all[all.len() - 1];
        // (what is not seen may go as it likes: closing, sign and round are gone long before the drop stands)
        let parts: Vec<usize> = if closes { vec![4, 7, 8] } else { (0..9).collect() };
        let far: Vec<Vec<f32>> = all.iter().map(|p| parts.iter().map(|i| (p[*i] - rest[*i]).abs()).collect()).collect();
        let from = far.iter().position(|f| f.iter().all(|v| *v < 9.0)).unwrap();
        if show {
            println!("{what}: {:?}", parts.iter().map(|i| PARTS_OF_IT[*i]).collect::<Vec<_>>());
            far.iter().enumerate().skip(from).take(25).for_each(|(n, f)| println!("{n:3} {}", f.iter().map(|v| format!("{v:6.2}")).collect::<String>()));
        }
        for (n, f) in far.iter().enumerate() {
            let (last, most) = f.iter().copied().enumerate().fold((0, 0.0f32), |a, b| if b.1 > a.1 { b } else { a });
            let stand = f.iter().filter(|v| **v < 0.1).count();
            assert!(2 * stand < f.len() || most <= 0.35, "{what}, picture {n}: {} has {most} pixels to go, and {stand} of {} stand", PARTS_OF_IT[parts[last]], f.len());
        }
        // (to half a pixel each: the signs are up no later than they are apart)
        if !closes {
            let stands = |i: usize| far.iter().rposition(|f| f[i] > 0.5).unwrap();
            let (first, last) = (parts.iter().map(|i| stands(*i)).min().unwrap(), parts.iter().map(|i| stands(*i)).max().unwrap());
            assert!(stands(1) <= stands(0) && stands(1) <= stands(2), "the signs do not rise once they stand across: {} and {}", stands(1), stands(0));
            if show {
                println!("half a pixel: the first after {first}, the last after {last}");
            }
        }
    }
}

/// For the canvas (THUMB_FILM=DIR): the thumb on its way over the four, a picture for each eighth point or so, and none of them under it.
#[test]
fn a_film_of_a_thumb_over_the_four() {
    let Some(dir) = std::env::var_os("THUMB_FILM") else { return };
    let (mut within, all) = (Within::new(&Typography::load()), Rect::new(0, 0, 720, 1600));
    for n in 0..=46 {
        let mut t = Thumb::default();
        t.called(true);
        t.step(1.0 / 60.0, 1.0);
        if n > 0 {
            let x = 40.0 + 280.0 * (n - 1) as f32 / 45.0;
            let y = 864.0 - (216.0f32.powi(2) - (x - 180.0).powi(2)).sqrt();
            t.down(x, y + 6.0);
            run(&mut t, 60);
        }
        t.changed(true);
        t.draw(&mut within, all);
        let mut out = vec![0; 720 * 1600];
        t.lay(&within.cv, &mut out, all);
        let mut raw = b"P6 720 480 255\n".to_vec();
        raw.extend(out[1120 * 720..].iter().flat_map(|c| [16, 8, 0].map(|s| ((c >> s & 255) + 0xD4 * (255 - (c >> 24)) / 255).min(255) as u8)));
        std::fs::write(std::path::Path::new(&dir).join(format!("four-{n:02}.ppm")), raw).unwrap();
    }
}

/// It rises out of the foot, holds four things that all lie in the black with room round them, and goes back the way it came; it is one body from the first moment to the last.
#[test]
fn one_body_with_four_things_in_it() {
    let mut t = Thumb::default();
    assert!(t.called(false) && t.on());
    let mut was = 900.0;
    for i in 0..70 {
        step(&mut t);
        let top = t.liquid().bounds()[1];
        assert!(top <= was + 0.6, "picture {i}: it only rises, {top} after {was}");
        was = top;
        // (over the middle there is one piece of black from its top to its foot)
        let l = t.liquid();
        let inside: Vec<bool> = (500..800).map(|y| l.at(180.0, y as f32) < 0.0).collect();
        assert!(inside.windows(2).filter(|w| w[0] != w[1]).count() <= 2, "picture {i}: it is in two pieces");
    }
    let l = t.liquid();
    for ((x, y), (word, ..)) in AT.into_iter().zip(HOLDS) {
        for (dx, dy) in [(-20.0, -23.0), (20.0, -23.0), (-20.0, 22.0), (20.0, 22.0)] {
            assert!(l.at(x + dx, y + dy) < -4.0, "{word} has room: {}", l.at(x + dx, y + dy));
        }
    }
    assert!(l.at(180.0, HER.1 + 16.0) < -16.0 && l.at(180.0, 790.0) > 2.0, "her ring has room, and it has let go of the glass");
    t.goes(false);
    run(&mut t, 60);
    assert!(!t.on() && !t.moving());
}

/// The four stand evenly: their middles on one arc, as far from one to the next; each sign as far over its word; and as much black round every one of them, and under her ring, as round the others.
#[test]
fn the_four_stand_evenly() {
    let apart: Vec<f32> = AT.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).collect();
    assert!(apart.iter().all(|d| (d - apart[0]).abs() < 0.6) && AT.iter().all(|(x, y)| ((x - 180.0).hypot(y - 864.0) - 216.0).abs() < 0.6), "{apart:?}");
    let mut t = Thumb::default();
    t.called(true);
    let l = t.liquid();
    let within = Within::new(&Typography::load());
    // (from a place in the black straight to its edge, whichever way is nearest)
    let far = |x: f32, y: f32| (0..60).map(|a| (a as f32 * 6.0).to_radians().sin_cos()).map(|(s, c)| (0..140).map(|n| n as f32 / 2.0).find(|n| l.at(x + c * n, y + s * n) > 0.0).unwrap_or(70.0)).fold(f32::MAX, f32::min);
    let mut gaps = Vec::new();
    for ((x, _), of) in AT.into_iter().zip(&within.four) {
        let (mut cv, room) = (Canvas::new(720, (1600 - FROM) as usize), of.room());
        of.lay(&mut cv, [0.0; 2], 1.0, dark::WHITE);
        let (w, h) = (room.width() as usize, room.height() as usize);
        let lit = |px: usize, py: usize| cv.px[(room.y0 as usize + py) * 720 + room.x0 as usize + px] & 255 > 0x80;
        let rows: Vec<usize> = (0..h).filter(|&py| (0..w).any(|px| lit(px, py))).collect();
        // (the row between the sign and the word)
        let gap = rows.windows(2).max_by_key(|w| w[1] - w[0]).unwrap();
        gaps.push((gap[1] - gap[0]) as f32 / SCALE);
        let mut least = f32::MAX;
        for &py in &rows {
            let all: Vec<usize> = (0..w).filter(|&px| lit(px, py)).collect();
            for px in [all[0], all[all.len() - 1]] {
                least = least.min(far((room.x0 as f32 + px as f32) / SCALE, (room.y0 + FROM) as f32 / SCALE + py as f32 / SCALE));
            }
        }
        // (24 round three of them; the microphone and "Talk" are narrower than the others, and all of it is as wide left as right)
        assert!((23.0..26.6).contains(&least), "{least} of black round what stands at {x}");
    }
    assert!(gaps.iter().all(|g| (g - gaps[0]).abs() <= 1.5), "from sign to word: {gaps:?}");
    let under = far(HER.0, HER.1 + 0.33 * HER.2);
    assert!((22.0..26.6).contains(&under), "{under} under her ring");
    // (and what a finger can take is 52 by 52 at least)
    assert!(NEAR >= 26.0 && ON_DROP >= 26.0 && apart[0] >= 52.0);
}

/// The thumb slides: the nearest one swells, each is felt once; let go on one it is chosen, and the black runs over all of the glass.
#[test]
fn a_thumb_slides_to_one_and_lets_go() {
    let mut t = Thumb::default();
    t.called(false);
    run(&mut t, 60);
    assert_eq!(t.down(180.0, 760.0), Did::Nothing);
    let mut felt = Vec::new();
    for i in 0..=40 {
        let k = i as f32 / 40.0;
        if t.moved(180.0 + 116.0 * k, 760.0 - 90.0 * k, false) == Did::Meant {
            felt.push(t.means.unwrap());
        }
        step(&mut t);
    }
    assert!(felt.last() == Some(&3) && felt.len() <= 2, "{felt:?}");
    assert_eq!(t.up(296.0, 670.0, 0.0, false, false), Did::Chose(3));
    let mut n = 0;
    while !t.covers() {
        step(&mut t);
        n += 1;
        assert!(n < 80);
    }
    assert!((25..70).contains(&n), "{n}");
    let l = t.liquid();
    assert!([(2.0, 60.0), (358.0, 60.0), (180.0, 1.0), (180.0, 799.0), (2.0, 740.0)].iter().all(|p| l.at(p.0, p.1) < 0.0), "all of the glass");
    // nothing that comes after changes that
    assert!(t.down(20.0, 100.0) == Did::Nothing && t.up(20.0, 100.0, 0.0, false, false) == Did::Nothing);
}

/// Her ring is Talk; beside the black it goes, on the black between them nothing happens; thrown down it goes.
#[test]
fn beside_it_it_goes() {
    let mut t = Thumb::default();
    let opened = |t: &mut Thumb| {
        *t = Thumb::default();
        t.called(false);
        run(t, 60);
    };
    opened(&mut t);
    t.down(184.0, 750.0);
    assert_eq!(t.up(184.0, 750.0, 0.0, false, false), Did::Chose(0));
    opened(&mut t);
    t.down(180.0, 200.0);
    assert_eq!(t.up(180.0, 200.0, 0.0, false, false), Did::Goes);
    opened(&mut t);
    t.down(180.0, 706.0);
    assert_eq!(t.up(180.0, 706.0, 0.0, false, false), Did::Nothing);
    assert!(t.on() && t.come.target == 1.0);
    t.down(180.0, 700.0);
    t.moved(180.0, 780.0, false);
    assert_eq!(t.up(180.0, 790.0, 900.0, false, false), Did::Goes);
    // held once more it goes too, and with less movement it is there at once
    opened(&mut t);
    assert!(!t.called(false));
    let mut still = Thumb::default();
    still.called(true);
    assert!(!still.moving() && still.liquid().at(180.0, 720.0) < 0.0);
}
