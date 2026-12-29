//! Shift, and the two signs under the keys (version 27).
use super::*;
use crate::faceplate::look;

/// All there is to see of a keyboard, by day or in the dark.
fn picture(k: &Keyboard, dark: bool) -> Vec<u32> {
    let mut c = Canvas::new(720, 1600);
    c.fill(c.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
    if dark { k.draw_dark(&mut c, &Fonts::faceplate()) } else { k.draw(&mut c, &Fonts::faceplate()) }
    c.px.to_vec()
}
fn at(key: Key) -> (i32, i32) {
    let (_, r) = layout(Page::Letters, false, true).into_iter().find(|(k, _)| *k == key).unwrap();
    ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2)
}
fn tap(k: &mut Keyboard, key: Key, now: Instant) {
    let (x, y) = at(key);
    let mut text = String::new();
    for kind in [TOUCH_DOWN, TOUCH_UP] {
        for key in k.touch_at(kind, x, y, "", now) {
            k.press_at(key, &mut text, 9, now);
        }
    }
}
/// The arrow of the shift key alone, black on white.
fn arrow(shift: Shift) -> Vec<i32> {
    let mut c = Canvas::new(64, 64);
    c.fill(c.bounds(), 0xFFFF_FFFF);
    shift_glyph(&mut c, 16.0, 16.0, shift, 0xFF00_0000);
    c.px.iter().map(|p| 255 - (p & 255) as i32).collect()
}

/// (The owner, 28 December: "I didn't like the animation when clicking the shift button, it should just become active filled or just border".) Whatever happens to shift, the picture after it is the last one: nothing of it is on its way, on the
/// phone's own keyboard and on every other one, by day and in the dark; and no picture is asked for.
#[test]
fn shift_is_another_in_one_picture() {
    let _look = look::hold_worn();
    let own: &[&[(&str, &str)]] = &[&[], &[("keyboard", "round")], &[("words", "liquid")]];
    for dress in own {
        look::wear(look::settings_from(&[look::PHONE_BASE, dress].concat()));
        for dark in [false, true] {
            let mut k = Keyboard::with_action("send").without_words();
            k.stand();
            let mut now = Instant::now();
            let mut seen = vec![picture(&k, dark)];
            for (after, is) in [(1000, Shift::Once), (1000, Shift::Off), (1000, Shift::Once), (150, Shift::Locked), (1000, Shift::Off)] {
                now += Duration::from_millis(after);
                tap(&mut k, Key::Shift, now);
                // (the key is not seen pressed any more)
                k.shown = None;
                assert_eq!(k.shift, is);
                let first = picture(&k, dark);
                for ms in (0..400).step_by(16) {
                    let (typed, moves) = k.tick_at(now + Duration::from_millis(ms));
                    assert!(typed.is_empty() && !moves && k.next_tick().is_none(), "{dress:?} {is:?}: something moves after {ms} ms");
                }
                assert!(picture(&k, dark) == first && !seen[seen.len() - 1..].contains(&first), "{dress:?} {is:?}: there is one picture of it");
                seen.push(first);
            }
            assert!(seen[0] == seen[2] && seen[1] == seen[3] && seen[2] == seen[5] && seen[4] != seen[3]);
        }
    }
    look::wear(look::Settings::default());
}

/// (The owner, 25 December: "the shift key ... edged lines on its filled out design".) Full, the arrow ends where its line ended, and in it there is nothing but ink. Locked it has a line of its own under it, as wide as its stem, with a gap
/// between the two, and all of it is about as high as it was.
#[test]
fn the_arrow_is_a_line_or_one_shape() {
    const N: usize = 64;
    let (line, full, locked) = (arrow(Shift::Off), arrow(Shift::Once), arrow(Shift::Locked));
    for i in 0..N * N {
        let (x, y) = (i % N, i / N);
        let outside = (0..x).all(|k| line[y * N + k] == 0) || (x + 1..N).all(|k| line[y * N + k] == 0);
        assert!(!outside || (line[i] - full[i]).abs() <= 1, "{x} {y}: {} {}", line[i], full[i]);
        let around = [i.wrapping_sub(1), i + 1, i.wrapping_sub(N), i + N].iter().filter(|k| full.get(**k).is_some_and(|v| *v < 128)).count();
        assert!(!(full[i] > 0 && full[i] < 255 && around == 0), "a seam in it at {x} {y}");
    }
    assert!(full.iter().sum::<i32>() > line.iter().sum::<i32>() * 3 / 2);
    let rows = |v: &[i32]| (0..N).map(|y| v[y * N..(y + 1) * N].iter().filter(|p| **p > 127).count()).collect::<Vec<_>>();
    let (one, two) = (rows(&full), rows(&locked));
    let span = |r: &[usize]| (r.iter().position(|n| *n > 0).unwrap(), r.iter().rposition(|n| *n > 0).unwrap());
    let ((a0, a1), (b0, b1)) = (span(&one), span(&two));
    assert!(a0.abs_diff(b0) <= 2 && a1.abs_diff(b1) <= 1, "{:?} {:?}", span(&one), span(&two));
    let gap = (b0..b1).filter(|y| two[*y] == 0).count();
    assert!((3..=5).contains(&gap) && two[b1 - 1].abs_diff(one[a1 - 1]) <= 1, "{gap}: {two:?} beside {one:?}");
}

/// Touched twice, shift stays: every letter is a capital until it is touched again. Touched once it goes with the next letter.
#[test]
fn touched_twice_it_is_locked() {
    let mut k = Keyboard::default().without_words();
    let (mut text, mut now) = (String::new(), Instant::now());
    let mut press = |k: &mut Keyboard, text: &mut String, key: Key, after: u64| {
        now += Duration::from_millis(after);
        k.press_at(key, text, 63, now);
    };
    for (key, after) in [(Key::Shift, 900), (Key::Char('a'), 200), (Key::Char('b'), 200), (Key::Shift, 900), (Key::Shift, 200), (Key::Char('c'), 900), (Key::Char('d'), 900), (Key::Space, 200), (Key::Char('e'), 200), (Key::Shift, 900), (Key::Char('f'), 200)] {
        press(&mut k, &mut text, key, after);
    }
    assert_eq!((text.as_str(), k.shift), ("AbCD Ef", Shift::Off));
}

/// (The owner, 28 December: "these icons can be in the strong color, don't have to be this off grey".) The globe and the small keyboard are in the letters' own ink, and as much to the eye as each other: as thick a line round it, and as large.
#[test]
fn both_signs_are_in_the_letters_ink() {
    let _look = look::hold_worn();
    look::wear(look::settings_from(look::PHONE_BASE));
    for (dark, tones) in [(false, &LIGHT), (true, &DARK)] {
        let mut k = Keyboard::default().without_words();
        k.stand();
        let px = picture(&k, dark);
        let ink: Vec<f32> = signs().iter().map(|&(_, x, y, w, h)| {
            let r = fp::bounds(x, y, w, h);
            let all = (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (y * 720 + x) as usize)).map(|i| px[i]);
            assert!(all.clone().any(|p| p == tones.ink), "the strongest of it is the ink itself");
            let far = |p: u32| ((p & 255) as f32 - (tones.tone & 255) as f32).abs() / ((tones.ink & 255) as f32 - (tones.tone & 255) as f32).abs();
            all.map(far).sum()
        }).collect();
        assert!((0.75..1.35).contains(&(ink[0] / ink[1])), "{ink:?}");
    }
    look::wear(look::Settings::default());
}

/// For the eye: SHIFT_PICTURE=FILE.ppm, the three states on both keyboards' key, and both signs, four times as large.
#[test]
fn pictures_of_shift_and_the_signs() {
    let Ok(file) = std::env::var("SHIFT_PICTURE") else { return };
    let _look = look::hold_worn();
    look::wear(look::settings_from(look::PHONE_BASE));
    let (w, h) = (5 * 90, 2 * 90);
    let mut out = vec![0u32; w * h];
    for (row, dark) in [false, true].into_iter().enumerate() {
        for (n, shift) in [Shift::Off, Shift::Once, Shift::Locked, Shift::Off, Shift::Off].into_iter().enumerate() {
            let k = Keyboard { shift, ..Keyboard::default().without_words() };
            let px = picture(&k, dark);
            let (x, y) = if n < 3 { at(Key::Shift) } else { let s = signs()[n - 3]; (fp::px(s.1 + s.3 / 2.0), fp::px(s.2 + s.4 / 2.0)) };
            for v in 0..90 {
                for u in 0..90 {
                    out[(row * 90 + v) * w + n * 90 + u] = px[(y as usize + v - 45) * 720 + (x + u as i32 - 45).max(0) as usize];
                }
            }
        }
    }
    let mut raw = format!("P6 {} {} 255\n", w * 4, h * 4).into_bytes();
    for y in 0..h * 4 {
        for x in 0..w * 4 {
            let p = out[y / 4 * w + x / 4];
            raw.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
    }
    std::fs::write(file, raw).unwrap();
    look::wear(look::Settings::default());
}
