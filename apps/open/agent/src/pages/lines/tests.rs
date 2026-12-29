use super::*;

const LOOK: (f32, f32) = (22., 1.8);
const KEY: Box4 = (8., 8., 44., 44.);

fn page() -> Canvas {
    let mut c = Canvas::new(120, 120);
    c.fill(c.bounds(), WHITE);
    c
}
fn drawn(f: &Typography, sign: &Turning) -> Canvas {
    let (view, mut c) = (View::new(), page());
    draw(&mut Pen::new(&mut c, f, &view, Instant::now(), false), sign, KEY, 1., BLACK);
    c
}
/// The most one pixel of them differs.
fn apart(a: &Canvas, b: &Canvas) -> u32 {
    a.px.iter().zip(b.px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255)).max().unwrap()
}
/// The sheet of all ways, picture by picture, with AGENT_SCREEN_OUT.
fn picture(name: &str, shots: &[Canvas]) {
    let Ok(dir) = std::env::var("AGENT_SCREEN_OUT") else { return };
    let (w, h) = (120 * shots.len(), 120);
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for y in 0..h {
        for c in shots {
            out.extend(c.px[y * 120..(y + 1) * 120].iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        }
    }
    std::fs::write(format!("{dir}/lines-{name}.ppm"), out).unwrap();
}

/// At rest they are the signs as every other sign is drawn, to the pixel, and so they are in the last picture of the way.
#[test]
fn a_sign_goes_and_the_next_one_comes() {
    let f = Typography::load();
    for (from, to) in SIGNS.iter().flat_map(|a| SIGNS.iter().map(move |b| (*a, *b))).filter(|(a, b)| a != b) {
        let begin = Instant::now();
        let mut t = Turning::of(from, LOOK);
        for sign in [from, to].into_iter().filter(|s| !s.is_empty()) {
            let mut own = page();
            crate::signs::draw(&mut own, sign, 19., 19., LOOK.0, LOOK.1, BLACK);
            assert_eq!(apart(&own, &drawn(&f, &Turning::of(sign, LOOK))), 0, "{sign}");
        }
        t.turn(to, LOOK, begin);
        assert_eq!(apart(&drawn(&f, &t), &drawn(&f, &Turning::of(from, LOOK))), 0, "{from} to {to} begins where it was");
        let of = |t: &Turning, s: &str| t.there[number(s)].value;
        let (mut shots, mut n, mut most, mut whole) = (vec![drawn(&f, &t)], 0, 0f32, 0);
        while t.moves() {
            n += 1;
            t.step(begin + Duration::from_secs_f32(n as f32 / 60.));
            let (goes, comes) = (of(&t, from), of(&t, to));
            assert!(comes == 0. || goes <= HALF, "{from} to {to}, picture {n}: {goes} of the one is there as the other one comes");
            assert!(n < 7 || goes == 0., "{from} to {to}, picture {n}: it is away after a tenth of a second");
            if comes >= 1. && whole == 0 {
                whole = n;
            }
            most = most.max(comes);
            shots.push(drawn(&f, &t));
            assert!(n < 40, "{from} to {to} never comes to rest");
        }
        assert!((11..=15).contains(&whole), "{from} to {to}: it is there after {whole} pictures");
        // (it passes its size, by less than four hundredths)
        let size = SMALL + (1. - SMALL) * most;
        assert!((1.01..1.04).contains(&size), "{from} to {to}: {size}");
        let last = &shots[shots.len() - 1];
        assert_eq!(apart(last, &drawn(&f, &Turning::of(to, LOOK))), 0, "{from} to {to}: the last picture of the way is the one at rest");
        assert!(apart(last, &shots[shots.len() - 2]) < 14, "{from} to {to}: {} in the last picture", apart(last, &shots[shots.len() - 2]));
        picture(&format!("{}-{}", if from.is_empty() { "none" } else { from }, if to.is_empty() { "none" } else { to }), &shots);
    }
}

/// One letter, and it is taken back at once: the sign turns round where it is, whenever that is, and no sign is there or away at once.
#[test]
fn it_turns_back_on_its_way() {
    for back in 2..16 {
        let begin = Instant::now();
        let at = |n: usize| begin + Duration::from_secs_f32(n as f32 / 60.);
        let mut t = Turning::of("voice", LOOK);
        t.turn("up", LOOK, begin);
        let mut was = t.there.map(|m| m.value);
        for n in 1..60 {
            if n == back {
                t.turn("voice", LOOK, at(n - 1));
            }
            t.step(at(n));
            let is = t.there.map(|m| m.value);
            assert!(is.iter().zip(&was).all(|(a, b)| (a - b).abs() < 0.21), "back at {back}, picture {n}: {was:?} to {is:?}");
            was = is;
        }
        assert!(!t.moves() && was == [1., 0., 0., 0., 0.] && t.is() == "voice", "{was:?}");
    }
}

/// The key goes from the field to the bar one talks with: both ends are the sign of that end, and between them there is never much of both.
#[test]
fn on_the_way_to_another_place_one_goes_and_the_other_comes() {
    let f = Typography::load();
    let at = |from: &'static str, to: &str, k: f32| {
        let (view, mut c) = (View::new(), page());
        draw_between(&mut Pen::new(&mut c, &f, &view, Instant::now(), false), (from, LOOK), &Turning::of(to, (24., 1.8)), k, KEY, 1., BLACK);
        c
    };
    for (from, to) in [("voice", "x"), ("up", "stop"), ("stop", "stop"), ("", "x")] {
        assert_eq!(apart(&at(from, to, 0.), &drawn(&f, &Turning::of(from, LOOK))), 0, "{from} to {to}");
        assert_eq!(apart(&at(from, to, 1.), &drawn(&f, &Turning::of(to, (24., 1.8)))), 0, "{from} to {to}");
    }
}

/// The microphone is the sign it always was, becomes five dots, and no picture on that way is far from the one before it. Its body is there in every one of them, whole and in the middle, and only gets smaller; what else there is
/// of the microphone goes before the outer dots come.
#[test]
fn the_microphone_becomes_the_wave() {
    let (f, view, now) = (Typography::load(), View::new(), Instant::now());
    let shots: Vec<Canvas> = (0..=20).map(|n| {
        let mut c = page();
        hears(&mut Pen::new(&mut c, &f, &view, now, false), KEY, n as f32 / 20., [(4., 4.); 5], 6.5, BLACK);
        c
    }).collect();
    picture("mic", &shots);
    // (and as it is on the glass, a picture every 60th of a second: there, a voice, and back)
    let (mut m, mut film, begin) = (Motion::at(0.), Vec::new(), now);
    for n in 0..72 {
        let at = begin + Duration::from_secs_f32(n as f32 / 60.);
        m.aim_at(f32::from(u8::from(n < 44)), at);
        m.advance(at, &TURNS, 0.002);
        let voice = if (20..56).contains(&n) { ((n - 20) as f32 * 0.35).sin().max(0.) } else { 0. };
        let mut c = page();
        hears(&mut Pen::new(&mut c, &f, &view, now, false), KEY, m.value, [0.5, 0.8, 1., 0.8, 0.5].map(|b| (4., 4. + 10. * b * voice)), 6.5, BLACK);
        film.push(c);
    }
    picture("mic-film", &film);
    let mut own = page();
    crate::signs::draw(&mut own, "mic", 19., 19., MIC.0, MIC.1, BLACK);
    assert!(apart(&own, &shots[0]) <= 16, "the microphone: {}", apart(&own, &shots[0]));
    for w in shots.windows(2) {
        let moved = w[0].px.iter().zip(w[1].px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255)).sum::<u32>() as f32 / 255.;
        assert!(moved < 110., "{moved}");
    }
    // (its body: what is dark in the middle column is one piece under the open middle of it, and as wide as it is high at the end)
    let mut was = f32::MAX;
    // (and it falls into no more pieces than the microphone and the wave have between them: the bow's halves, the body, and in the end the two outer ones)
    let pieces = |c: &Canvas| {
        let mut seen: Vec<bool> = c.px.iter().map(|p| p & 255 > 110).collect();
        let mut n = 0;
        for i in 0..seen.len() {
            let mut next = vec![i];
            n += usize::from(!seen[i]);
            while let Some(i) = next.pop() {
                if !std::mem::replace(&mut seen[i], true) {
                    next.extend([i - 1, i + 1, i - 120, i + 120, i - 121, i - 119, i + 119, i + 121]);
                }
            }
        }
        n
    };
    let all: Vec<usize> = shots.iter().map(&pieces).collect();
    assert!(all[0] == 2 && all[20] == 5 && all.windows(2).all(|w| w[1] >= w[0]), "{all:?}");
    for (n, c) in shots.iter().enumerate() {
        let dark = |x: usize, y: usize| c.px[y * 120 + x] & 255 < 128;
        // (from the outer edge of the body on the one side to that on the other, on the line where it is widest)
        let y = 60 - (2.61 * 2. * (1. - n as f32 / 20.)).round() as usize;
        let (left, right) = ((44..60).find(|x| (*x..56).all(|x| dark(x, y)) || dark(*x, y) && *x >= 52).unwrap(), (60..76).rev().find(|x| dark(*x, y) && *x <= 67).unwrap());
        let wide = (right - left + 1) as f32;
        assert!(wide <= was + 1. && (left + right).abs_diff(119) <= 1, "picture {n}: the body from {left} to {right}");
        was = wide;
        assert!(n < 11 || (55..66).all(|y| dark(59, y) || (y as f32 - 60.).abs() > 2.), "picture {n}: it is full");
    }
    // (five of them, 4 across and evenly apart, on the line of the key's middle)
    let line = &shots[20].px[60 * 120..61 * 120];
    let dark: Vec<usize> = (0..120).filter(|x| line[*x] & 255 < 128).collect();
    let dots = 1 + dark.windows(2).filter(|w| w[1] - w[0] > 1).count();
    assert!(dots == 5 && (36..=42).contains(&dark.len()), "{dark:?}");
}

/// What it costs, for a look at it (`--nocapture`): a phone is some fifteen times slower.
#[test]
fn what_a_turning_sign_costs() {
    let (f, view, now) = (Typography::load(), View::new(), Instant::now());
    let mut c = page();
    let mut p = Pen::new(&mut c, &f, &view, now, false);
    let begin = Instant::now();
    for n in 0..200 {
        draw_between(&mut p, ("voice", LOOK), &Turning::of("up", LOOK), n as f32 / 200., KEY, 1., BLACK);
    }
    println!("a sign that turns: {:?} a picture", begin.elapsed() / 200);
    let begin = Instant::now();
    for n in 0..200 {
        hears(&mut p, KEY, n as f32 / 200., [(4., 4.); 5], 6.5, BLACK);
    }
    println!("the microphone: {:?} a picture", begin.elapsed() / 200);
}
