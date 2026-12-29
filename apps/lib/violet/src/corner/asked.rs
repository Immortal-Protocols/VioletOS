use super::*;

/// Asked only where its edge is, a bend is the one it is when every pixel of it is asked.
#[test]
fn a_bend_is_whole_and_empty_where_nobody_asks() {
    for n in [2.0, KEY_CURVE, 2.4, CURVE] {
        for r in [1.0f32, 3.3, 12.0, 20.5, 64.0, 70.3, 88.9, 120.0] {
            let b = Bend::new(r, n);
            let from = b.side as f32 - r;
            for (k, c) in b.cover.iter().enumerate() {
                let [x, y] = [k % b.side, k / b.side].map(|v| v as f32 + 0.5 - from);
                let d = if x <= 0.0 && y <= 0.0 { -1.0 } else { outside(x.max(0.0), y.max(0.0), r, n) };
                assert_eq!(*c, ((0.5 - d).clamp(0.0, 1.0) * 255.0 + 0.5) as u8, "{n} {r}: {x}, {y}");
            }
        }
    }
}
