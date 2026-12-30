use super::*;

/// How far the edge of what is white is from (cx, cy) in each of 360 directions (device pixels, between two of them too).
fn edge(cv: &Canvas, cx: f32, cy: f32) -> Vec<f32> {
    let at = |x: f32, y: f32| {
        let of = |x: i32, y: i32| (cv.px[y as usize * cv.w + x as usize] & 255) as f32 / 255.0;
        let ((x, y), (fx, fy)) = (((x - 0.5).floor(), (y - 0.5).floor()), ((x - 0.5).fract(), (y - 0.5).fract()));
        let (x, y) = (x as i32, y as i32);
        (of(x, y) * (1.0 - fx) + of(x + 1, y) * fx) * (1.0 - fy) + (of(x, y + 1) * (1.0 - fx) + of(x + 1, y + 1) * fx) * fy
    };
    (0..360).map(|a| {
        let (sin, cos) = (a as f32).to_radians().sin_cos();
        (0..2400).map(|n| 40.0 + n as f32 * 0.1).find(|r| at(cx + r * cos, cy + r * sin) < 0.5).unwrap()
    }).collect()
}

/// **One body, no hollow**: a key whose handle a finger has goes out at its lower right and nowhere else, and is round all along; not taken it is the round it was.
#[test]
fn a_key_that_goes_out_after_a_finger_is_one_round_body() {
    let mut cv = Canvas::new(360, 200);
    let mut draws = |to: f32, out: f32| {
        // (the other corner is the same, seen in a mirror)
        let (mut a, mut b) = (Canvas::new(360, 200), Canvas::new(360, 200));
        drop(&mut a, (50.0, to), 50.0, 30.0, (out, 1.0), 2.5, WHITE);
        drop(&mut b, (180.0 - to, 130.0), 50.0, 30.0, (out, -1.0), 2.5, WHITE);
        assert!(a.px.chunks(360).zip(b.px.chunks(360)).all(|(a, b)| a.iter().eq(b.iter().rev())), "{to} {out}");
        cv.fill(cv.bounds(), BLACK);
        drop(&mut cv, (50.0, to), 50.0, 30.0, (out, 1.0), 0.0, WHITE);
        edge(&cv, to * 2.0, 100.0)
    };
    let rest = draws(50.0, 0.0);
    assert!(rest.iter().all(|r| (r - 60.0).abs() < 0.35), "a circle");
    for out in [2.55, -0.3] {
        let pulled = draws(50.0, out);
        assert!((pulled[45] - 60.0 - 2.0 * out).abs() < 0.35, "{out}: {}", pulled[45]);
        assert!((90..360).all(|a| (pulled[a] - rest[a]).abs() < 0.35), "{out}: the rest of it stands");
        // (seen from a point of its edge the ones beside it on both sides are never further out than the line between them)
        let at = |a: usize| { let (sin, cos) = (a as f32).to_radians().sin_cos(); (pulled[a % 360] * cos, pulled[a % 360] * sin) };
        for a in 8..100 {
            let ((ax, ay), (bx, by), (x, y)) = (at(a - 8), at(a + 8), at(a));
            let far = ((bx - ax) * (y - ay) - (by - ay) * (x - ax)) / (bx - ax).hypot(by - ay);
            assert!(far < -0.05, "{out}: a hollow at {a}: {far}");
        }
    }
    // a wide one: its straight sides are straight up to where the round begins
    let wide = draws(130.0, 2.55);
    assert!((wide[90] - 60.0).abs() < 0.35 && (wide[270] - 60.0).abs() < 0.35 && (wide[45] - 65.1).abs() < 0.35);
}

/// What stands under a key that can be added is off-white: quieter than its sign (the owner: "more off-white than bright white"), and no grey. (4.5 to 1 is the least one can read.)
#[test]
fn the_names_are_quiet_and_can_be_read() {
    let light = |c: violet::Color| { let v = (c & 255) as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    let (name, sign) = ((light(crate::gallery::QUIET) + 0.05) / 0.05, (light(WHITE) + 0.05) / 0.05);
    assert!(name > 10.0 && name < sign * 0.65, "{name} beside {sign}");
}
