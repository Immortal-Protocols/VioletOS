use super::*;
const DT: f32 = 1.0 / 60.0;
/// Home's three: a quarter, a half, the whole.
fn sizes() -> Vec<[f32; 2]> {
    vec![[164.0, 81.0], [164.0, 166.0], [332.0, 166.0]]
}

#[test]
fn a_finger_is_answered_in_the_same_picture() {
    let mut g = Grip::default();
    assert_eq!(g.seen(), Seen { thick: 2.5, long: 26.0, out: [0.0; 2], ink: 0.0 });
    g.takes(false);
    assert_eq!(g.seen().ink, 1.0, "ink, before anything has moved");
    for _ in 0..7 {
        g.step(DT);
    }
    let s = g.seen();
    assert!(s.thick > 4.2 && s.long < 19.0 && s.out[0] > 1.6, "{s:?}");
    assert!(g.bulge()[0] < s.out[0] && g.bulge()[0] > 1.3, "the corner goes after it");
    assert!(g.scale() < 0.992);
}
#[test]
fn one_that_is_longer_at_rest_is_a_third_shorter_too_and_as_thick() {
    let mut g = Grip::resting(3.0, 32.0);
    assert_eq!((g.seen().thick, g.seen().long), (3.0, 32.0));
    g.takes(true);
    let (s, long) = (g.seen(), 32.0 * 17.5 / 26.0);
    assert!((s.thick - 4.5).abs() < 1e-5 && (s.long - long).abs() < 1e-4, "{s:?}");
}
#[test]
fn let_go_the_corner_swings_back_once_and_the_handle_is_thin_last() {
    let mut g = Grip::default();
    g.takes(true);
    g.lets_go(false);
    let (mut least, mut n, mut corner) = (f32::MAX, 0, 0);
    while g.moving() && n < 120 {
        g.step(DT);
        n += 1;
        least = least.min(g.bulge()[0]);
        if g.corner.moving() {
            corner = n;
        }
    }
    assert!(least < -0.05 && least > -0.6, "past its curve by {least}");
    assert!((20..75).contains(&n), "{n} pictures, the corner {corner}");
    assert_eq!(g.seen(), Grip::default().seen());
}
#[test]
fn it_is_drawn_out_along_a_pull_and_never_apart() {
    let mut g = Grip::default();
    g.takes(true);
    let rest = g.seen();
    g.pulled([12.0, 0.0]);
    let s = g.seen();
    assert!(s.long > rest.long + 5.0 && s.thick < rest.thick && s.thick > 3.0 && s.out[0] > rest.out[0] && s.out[1] == rest.out[1], "{s:?}");
    g.pulled([400.0, 300.0]);
    assert!(g.seen().long <= rest.long + 7.01 && g.seen().out[0] <= rest.out[0] + 2.01);
}
#[test]
fn held_it_gives_comes_loose_goes_along_and_falls_into_the_next() {
    let mut p = Pull::new(sizes(), 1, [164.0, 166.0]);
    let (mut did, mut before) = (Vec::new(), p.shown()[0]);
    for x in 0..180 {
        if let Some(d) = p.to([x as f32, 0.0], false) {
            did.push((x, d));
        }
        p.step(DT);
        let now = p.shown()[0];
        assert!(now > before - 1.2 && now - before < 14.0, "at {x}: {before} to {now}");
        before = now;
        if x < 22 {
            assert!(now < 168.1, "held at {x}: {now}");
        }
    }
    assert_eq!(did, vec![(22, Did::Loose), (143, Did::Fell(2))]);
    assert_eq!(p.lets_go([0.0; 2]), 2);
    assert!(p.shown()[0] < 332.0 + 11.0 && p.shown()[1] == 166.0);
}
#[test]
fn from_a_quarter_down_is_a_half_and_down_and_to_the_right_the_whole() {
    let mut p = Pull::new(sizes(), 0, [164.0, 81.0]);
    let fell = |p: &mut Pull, to: [f32; 2]| (1..=40).filter_map(|n| p.to([to[0] * n as f32 / 40.0, to[1] * n as f32 / 40.0], true)).filter(|d| matches!(d, Did::Fell(_))).collect::<Vec<_>>();
    assert_eq!(fell(&mut p, [0.0, 85.0]), vec![Did::Fell(1)]);
    let mut p = Pull::new(sizes(), 0, [164.0, 81.0]);
    assert_eq!(fell(&mut p, [168.0, 85.0]), vec![Did::Fell(2)]);
    // only to the right there is no size: let go it is the one that is nearest
    let mut p = Pull::new(sizes(), 0, [164.0, 81.0]);
    p.to([60.0, 0.0], true);
    assert_eq!((p.held(), p.lets_go([0.0; 2])), (None, 0));
    assert_eq!(p.lets_go([1800.0, 400.0]), 2, "thrown");
}
#[test]
fn a_hand_that_goes_to_and_fro_at_the_edge_of_a_size_does_not_make_it_tremble() {
    let mut p = Pull::new(sizes(), 1, [164.0, 166.0]);
    let mut n = 0;
    for k in 0..200 {
        let x = 23.0 + if k % 2 == 0 { 3.0 } else { -3.0 };
        n += usize::from(p.to([x, 0.0], false).is_some());
        p.step(DT);
    }
    assert_eq!(n, 1);
}
#[test]
fn beyond_the_last_size_it_gives_a_little() {
    let mut p = Pull::new(sizes(), 2, [332.0, 166.0]);
    p.to([200.0, 300.0], true);
    let [w, h] = p.shown();
    assert!(w > 335.0 && w < 342.5 && h > 169.0 && h < 176.5, "{w} {h}");
    assert_eq!(p.held(), Some(2));
}
#[test]
fn the_handle_is_one_shape_about_the_corners_own_centre() {
    let w = 120;
    let mut c = Canvas::new(w, w);
    c.fill(crate::Rect::new(0, 0, w as i32, w as i32), 0xffff_ffff);
    let mut g = Grip::default();
    g.takes(true);
    g.draw(&mut c, [40.0, 40.0], 50.0, 2.0, 1.0, (0xff96_9696, 0xff00_0000), 0.5);
    let out = OUT * std::f32::consts::FRAC_1_SQRT_2 * 2.0;
    let at = |a: f32, r: f32| c.px[(40.0 + out + r * a.sin()) as usize * w + (40.0 + out + r * a.cos()) as usize];
    let mid = at(std::f32::consts::FRAC_PI_4, 50.0);
    // half there: the same grey in its middle and in its round ends, nowhere darker
    for a in [-0.33f32, -0.2, 0.0, 0.2, 0.33] {
        assert_eq!(at(std::f32::consts::FRAC_PI_4 + a, 50.0), mid, "at {a}");
    }
    assert_eq!(at(std::f32::consts::FRAC_PI_4, 40.0), c.px[0]);
    assert_eq!(at(std::f32::consts::FRAC_PI_4 + 0.55, 50.0), c.px[0]);
}
