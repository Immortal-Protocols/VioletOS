use super::*;
use crate::faceplate::look;

const GREY: Color = 0xFFE3_E3E3;
const PAGE: Color = 0xFFD0_D0D0;
const INK: Color = 0xFF0F_0F0F;
fn key() -> Shape {
    Shape::round([305.0, 747.0, 34.0, 34.0], GREY)
}
/// A menu over it, a wide low card, and a tall one at the other side.
fn cards() -> [Shape; 3] {
    [[124.0, 505.0, 226.0, 232.0], [10.0, 600.0, 340.0, 120.0], [120.0, 200.0, 180.0, 460.0]].map(|at| Shape { at, corner: 34.0, tone: GREY })
}
/// What is written: a dark bar at each end and one in the middle, so that one can say where it is and how large.
fn bars(p: &Pour) -> impl Fn(&mut Canvas, i32, i32) + '_ {
    let [l, t, w, h] = p.card.at.map(|v| (v * SCALE) as i32);
    move |cv, dx, dy| {
        for (x, y, bw, bh) in [(40, 40, 40, 12), (w - 80, h - 52, 40, 12), (w / 2 - 30, h / 2 - 6, 60, 12)] {
            cv.fill(Rect::new(l + x + dx, t + y + dy, l + x + bw + dx, t + y + bh + dy), INK);
        }
    }
}
fn picture(p: &Pour) -> Canvas {
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), PAGE);
    p.draw(&mut cv, [0, 0], 1, bars(p));
    cv
}
fn goes(p: &mut Pour, n: usize) {
    (0..n).for_each(|_| { p.step(1.0 / 60.0); });
}

/// As the iPhone's (docs/design/os-store/v28.md): most of it is there in a quarter of a second, it is a little too large once, and rests in less than half a second. It goes back in 12 pictures, never too far, and the key swings once.
#[test]
fn it_comes_and_goes_in_its_time() {
    let _look = look::hold_worn();
    let mut p = Pour::new(key(), cards()[0]);
    assert!(p.gone() && !p.moving());
    p.opens();
    let mut way = Vec::new();
    while p.moving() { p.step(1.0 / 60.0); way.push(p.way.value); }
    let there = way.iter().position(|k| *k >= 0.98).unwrap() + 1;
    let most = way.iter().cloned().fold(0.0, f32::max);
    assert!((12..=16).contains(&there) && way.len() <= 36 && (1.008..1.03).contains(&most), "{there}, {} pictures, {most}", way.len());
    // (past its place once, and then it does not come under that by a pixel)
    let top = way.iter().position(|k| *k == most).unwrap();
    assert!(way[..=top].windows(2).all(|w| w[1] > w[0]) && way[top..].iter().all(|k| *k > 0.998), "no second swing");
    p.closes();
    let (mut way, mut key) = (Vec::new(), Vec::new());
    while p.moving() { p.step(1.0 / 60.0); way.push(p.way.value); key.push(p.key_size()); }
    let small = way.iter().position(|k| *k <= 0.0).unwrap() + 1;
    assert!((12..=15).contains(&small) && way.iter().all(|k| *k >= -1e-4), "{small}");
    let most = key.iter().cloned().fold(0.0, f32::max);
    assert!((1.025..1.06).contains(&most) && key.iter().all(|k| *k > 0.98), "{most}");
    assert!(p.gone() && p.key_size() == 1.0);
}

/// It is one body: what is written on it is about its middle and as much smaller as that is, in every picture of the way; it never leaves the body; and its two ends are as far from the middle as each other.
#[test]
fn what_is_written_goes_with_the_body() {
    let _look = look::hold_worn();
    for card in cards() {
        let mut p = Pour::new(key(), card);
        p.opens();
        for n in 0..44 {
            if n == 24 { p.closes(); }
            goes(&mut p, 1);
            let (seen, _) = p.clear();
            let body = p.body();
            let as_body = (body.at[2] / card.at[2]).min(body.at[3] / card.at[3]);
            assert!(p.size() <= as_body + 1e-4 && p.size() >= as_body * (1.0 - INSIDE) - 1e-4, "as large as the body, and never cut by it");
            if seen < 0.2 { continue; }
            // (its weight: how dark each pixel is within the body)
            let cv = picture(&p);
            let (mut all, mut x, mut y) = (0.0f64, 0.0f64, 0.0f64);
            let plain = f64::from(mix_w(p.body().tone, card.tone, 256) & 255);
            let b = body.at.map(|v| v * SCALE);
            for j in (b[1] as i32 + 2)..(b[1] + b[3]) as i32 - 2 {
                for i in (b[0] as i32 + 2)..(b[0] + b[2]) as i32 - 2 {
                    if body.away((i as f32 + 0.5) / SCALE, (j as f32 + 0.5) / SCALE) > -1.5 { continue; }
                    let dark = plain - f64::from(cv.get(i, j) & 255);
                    if dark > 1.0 { (all, x, y) = (all + dark, x + dark * (f64::from(i) + 0.5), y + dark * (f64::from(j) + 0.5)); }
                }
            }
            let [mx, my] = body.middle().map(|v| f64::from(v * SCALE));
            assert!(all > 0.0 && (x / all - mx).abs() < 1.6 && (y / all - my).abs() < 1.6, "{card:?} picture {n}: {} {} for {mx} {my}", x / all, y / all);
        }
    }
}

/// No picture between two states that is neither: from one to the next no side of the body goes farther than a fifth of its way, nothing of what is written gets darker and paler by more than a step, and where it rests it is to the bit what is
/// drawn there by itself. The key is there in every picture, whole.
#[test]
fn nothing_of_it_jumps() {
    let _look = look::hold_worn();
    for card in cards() {
        let mut p = Pour::new(key(), card);
        p.opens();
        let (mut was, mut clear) = (p.body().at, p.clear());
        for n in 0..100 {
            // (turned round on its way, twice, and left alone in the end)
            match n { 7 => p.closes(), 11 => p.opens(), 50 => p.closes(), _ => {} }
            goes(&mut p, 1);
            let (now, c) = (p.body().at, p.clear());
            for k in 0..4 {
                assert!((now[k] - was[k]).abs() <= 0.21 * (card.at[k] - p.key.at[k]).abs().max(120.0), "{card:?} {n}: side {k} from {} to {}", was[k], now[k]);
            }
            assert!((c.0 - clear.0).abs() < 0.36 && (c.1 - clear.1).abs() < 0.4, "{n}: {clear:?} to {c:?}");
            (was, clear) = (now, c);
            if n % 3 == 0 && p.moving() {
                let cv = picture(&p);
                assert_eq!(cv.get(644, 1528), GREY, "the key in picture {n}");
            }
            if n == 46 {
                assert!(p.stands());
                let mut by_itself = Canvas::new(crate::W, crate::H);
                by_itself.fill(by_itself.bounds(), PAGE);
                by_itself.soft_rect(Rect::new((card.at[0] * 2.0) as i32, (card.at[1] * 2.0) as i32, ((card.at[0] + card.at[2]) * 2.0) as i32, ((card.at[1] + card.at[3]) * 2.0) as i32), card.corner * SCALE, GREY);
                bars(&p)(&mut by_itself, 0, 0);
                let cv = picture(&p);
                // (its corners are those of every other card but for a breath)
                let far = (0..1480).flat_map(|y| (0..720).map(move |x| (x, y))).map(|(x, y)| (cv.get(x, y) & 255).abs_diff(by_itself.get(x, y) & 255)).max().unwrap();
                assert!(far <= 6, "{card:?}: {far}");
            }
        }
        assert!(p.gone());
        let nothing = picture(&p);
        assert!(nothing.px.iter().all(|c| *c == PAGE));
    }
}

/// A neck joins the drop to its key as it leaves and as it comes back, and only then.
#[test]
fn a_neck_joins_them_near_the_key() {
    let _look = look::hold_worn();
    let mut p = Pour::new(key(), cards()[0]);
    // is there a way in grey from the key's middle to the body's?
    let joined = |p: &Pour| { let cv = picture(p); let ([a, b], [c, d]) = (p.key.middle(), p.body().middle()); (0..=200).all(|n| { let k = n as f32 / 200.0; cv.get(((a + (c - a) * k) * 2.0) as i32, ((b + (d - b) * k) * 2.0) as i32) & 255 != PAGE & 255 }) };
    for (open, want) in [(true, 1..=7), (false, 3..=6)] {
        if open { p.opens() } else { p.closes() }
        let mut seen = Vec::new();
        for _ in 0..40 {
            goes(&mut p, 1);
            if p.body().away(p.key.middle()[0], p.key.middle()[1]) > 0.0 { seen.push(joined(&p)); }
        }
        let with = seen.iter().filter(|j| **j).count();
        assert!(want.contains(&with) && seen.windows(2).filter(|w| w[0] != w[1]).count() <= 1, "open {open}: {seen:?}");
    }
}

/// Where the card takes its key's own place the key becomes it: the sides they have in common stand still, each of the others goes one way and past its place once, what is written is about its middle, and so is the key's sign, which is
/// there again before the key is.
#[test]
fn a_key_that_itself_becomes_the_card() {
    let _look = look::hold_worn();
    let (key, card) = (Shape::round([284.0, 724.0, 64.0, 64.0], GREY), Shape { at: [12.0, 508.0, 336.0, 280.0], corner: 35.0, tone: GREY });
    let mut p = Pour::new(key, card).itself();
    p.opens();
    let (mut was, mut turns, mut goes_up) = (key.at, 0, true);
    for n in 0..90 {
        match n { 40 => p.closes(), 46 => p.opens(), 49 => p.closes(), _ => {} }
        goes(&mut p, 1);
        let b = p.body();
        assert!((b.at[0] + b.at[2] - 348.0).abs() < 2e-3 && (b.at[1] + b.at[3] - 788.0).abs() < 2e-3, "{n}: {b:?}");
        if n < 40 && (b.at[2] - was[2]).abs() > 0.05 && (b.at[2] - 336.0).abs() > 0.7 {
            turns += usize::from((b.at[2] > was[2]) != goes_up);
            goes_up = b.at[2] > was[2];
        }
        assert!((b.at[2] - was[2]).abs() < 50.0 && (b.at[3] - was[3]).abs() < 50.0, "{n}: {was:?} {b:?}");
        was = b.at;
        let (middle, size, seen) = p.sign();
        assert!(middle == b.middle() && size >= 0.98 && (0.0..=1.0).contains(&seen));
        assert!(p.clear().0 + seen > 0.12, "{n}: something is on it");
        let (written, _) = p.clear();
        if written < 0.2 || p.stands() { continue; }
        let cv = picture(&p);
        let (mut all, mut x, mut y) = (0.0f64, 0.0f64, 0.0f64);
        let [l, t, w, h] = b.at.map(|v| (v * SCALE) as i32);
        for j in t + 4..t + h - 4 {
            for i in l + 4..l + w - 4 {
                if b.away((i as f32 + 0.5) / SCALE, (j as f32 + 0.5) / SCALE) > -1.5 { continue; }
                let dark = f64::from(GREY & 255) - f64::from(cv.get(i, j) & 255);
                if dark > 1.0 { (all, x, y) = (all + dark, x + dark * (f64::from(i) + 0.5), y + dark * (f64::from(j) + 0.5)); }
            }
        }
        let [mx, my] = b.middle().map(|v| f64::from(v * SCALE));
        assert!(all > 0.0 && (x / all - mx).abs() < 1.6 && (y / all - my).abs() < 1.6, "{n}: {} {} for {mx} {my}", x / all, y / all);
    }
    assert!(turns <= 1, "once past its place, and no second swing: {turns}");
    assert!(p.gone() && p.body().at == key.at && p.sign().2 == 1.0);
}

/// The key is as large as it is in every picture: behind it, away from the card, nothing of the drop ever reaches out farther than the key itself swings, and from one picture to the next that is no step.
#[test]
fn the_key_is_never_blown_up() {
    let _look = look::hold_worn();
    for card in cards() {
        let mut p = Pour::new(key(), card);
        p.opens();
        let ([kx, ky], [cx, cy], r) = (p.key.middle(), p.card.middle(), p.key.at[2] / 2.0);
        let far = (kx - cx).hypot(ky - cy);
        let (ax, ay) = ((kx - cx) / far, (ky - cy) / far);
        let mut was = r;
        for n in 0..90 {
            match n { 6 => p.closes(), 14 => p.opens(), 50 => p.closes(), _ => {} }
            goes(&mut p, 1);
            if !p.moving() { continue; }
            let cv = picture(&p);
            let reach = (0..120).map(|i| i as f32 * 0.25).take_while(|d| { let (x, y) = (kx + ax * d, ky + ay * d); (y as usize) < 799 && x < 359.0 && cv.get((x * SCALE) as i32, (y * SCALE) as i32) != PAGE }).last().unwrap();
            assert!(reach <= r * 1.06 + 1.0 && (reach - was).abs() <= 1.6, "{card:?} picture {n}: {reach} after {was}, the key is {r}");
            was = reach;
        }
    }
}

/// Between two tones it turns from the one into the other along the neck, and each is itself on its own.
#[test]
fn the_key_keeps_its_own_tone() {
    let _look = look::hold_worn();
    let mut p = Pour::new(Shape { tone: 0xFF00_0000, ..key() }, cards()[0]);
    p.opens();
    for n in 0..30 {
        goes(&mut p, 1);
        let cv = picture(&p);
        let (key, [bx, by]) = (cv.get(644, 1528) & 255, p.body().middle());
        let on = p.body().away(322.0, 764.0) < 0.0;
        assert!(on || key == 0, "{n}: {key}");
        assert!(cv.get((bx * 2.0) as i32 + 50, (by * 2.0) as i32 + 30) & 255 >= p.body().tone & 255 || p.body().at[2] < 60.0, "{n}");
    }
}

/// What the dearest picture of it costs here: `cargo test --release -p violet how_long_a_pour_takes -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn how_long_a_pour_takes() {
    let mut p = Pour::new(key(), cards()[0]);
    p.opens();
    let mut cv = Canvas::new(crate::W, crate::H);
    let mut all = Vec::new();
    while p.moving() {
        p.step(1.0 / 60.0);
        let best = (0..5).map(|_| { let at = std::time::Instant::now(); p.draw(&mut cv, [0, 0], 1, bars(&p)); at.elapsed().as_secs_f64() * 1000.0 }).fold(f64::MAX, f64::min);
        all.push(best);
    }
    let at = std::time::Instant::now();
    p.way.set(0.9);
    p.draw(&mut cv, [0, 0], 2, bars(&p));
    println!("dearest {:.2} ms, all {:?}; the first with its writing {:.2}", all.iter().cloned().fold(0.0, f64::max), all.iter().map(|m| (m * 100.0).round() / 100.0).collect::<Vec<_>>(), at.elapsed().as_secs_f64() * 1000.0);
}
