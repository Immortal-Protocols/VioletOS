use super::*;

#[test]
fn a_touch_is_seen_where_it_is_and_nowhere_else() {
    let mut s = See::default();
    s.taps("send", 320.0, 760.0, 0.0);
    let (mut landed, mut most) = (Vec::new(), 0.0f32);
    for i in 0..60 {
        let now = i as f64 / 60.0;
        if s.step(now).is_some() {
            landed.push(i);
        }
        let Some((x, y, h, seen)) = s.mark(now) else { continue };
        assert_eq!((x, y), (320.0, 760.0), "it moves nowhere");
        assert!((19.0..31.0).contains(&h));
        most = most.max(seen);
        let t = s.takes(now);
        assert!(t.x0 >= 577 && t.y0 >= 1457, "{t:?}");
    }
    assert_eq!(landed, [7], "told once, when it is there");
    assert!((most - MUCH).abs() < 0.01 && !s.alive());
}

/// She looks: the page gets darker once, by the shade that lies behind everything, and is as light as it was; never out of focus. And the next talk is as the look says by then.
#[test]
fn it_gets_a_shade_darker_once() {
    for night in [false, true] {
        let mut s = See::default();
        assert_eq!(s.keeps(10.0, night), 256);
        s.goes_on(10.0);
        s.looks(10.0);
        let all: Vec<i32> = (0..=90).map(|i| {
            let now = 10.0 + AFTER + i as f64 / 60.0;
            assert!(s.fog(now, night).is_none());
            s.step(now);
            s.keeps(now, night)
        }).collect();
        let top = all.iter().position(|k| k == all.iter().min().unwrap()).unwrap();
        assert_eq!((all[0], all[top], all[90]), (256, afar::keeps(1.0, night), 256), "{all:?}");
        assert!(all[..=top].windows(2).all(|w| w[1] <= w[0]) && all[top..].windows(2).all(|w| w[1] >= w[0]), "once: {all:?}");
        assert!(all.windows(2).all(|w| (w[1] - w[0]).abs() <= if night { 11 } else { 5 }), "and never at once: {all:?}");
        s.looks(11.9);
        assert!(!s.alive(), "and no second time in that talk");
        (s.blurs, s.talk) = (true, Talk::default());
        s.looks(20.0);
        assert!(s.fog(20.5, night).is_some() && s.keeps(20.5, night) == 256);
    }
}

/// The page behind the control center, out of focus: an iPhone's veil, by how far it is pulled, as it was measured there (docs/design/os-store/v28.md): white and black by the third of the way.
#[test]
fn the_veil_is_the_measured_one() {
    let seen = |much: f32, ink: f32| { let (keep, fog) = veil(much); let milk = fog.milk as f32 / 256.0; (ink * (1.0 - milk) + 255.0 * milk) * keep as f32 / 256.0 };
    for (much, white) in [(0.0, 255.0), (0.333, 200.0), (0.667, 110.0), (1.0, 101.0)] {
        assert!((seen(much, 255.0) - white).abs() < 5.0, "{much}: {} for {white}", seen(much, 255.0));
    }
    assert!((seen(1.0, 0.0) - 62.0).abs() < 1.5 && seen(0.0, 0.0) == 0.0, "{}", seen(1.0, 0.0));
    let deep: Vec<u32> = (0..=40).map(|i| veil(i as f32 / 40.0).1.deep).collect();
    assert!(deep.windows(2).all(|w| w[1] >= w[0]) && deep[0] == 1 && deep[40] == (VEIL_DEEP * DEEP as f32).round() as u32);
}

/// For whoever has it out of focus: the page goes there once and back, all of it alike; and however often she looks in that talk there is no second time.
#[test]
fn the_page_goes_out_of_focus_in_one_breath() {
    let mut s = See { blurs: true, ..See::default() };
    s.goes_on(10.0);
    s.looks(10.0);
    assert_eq!(s.fog(10.0, false), Some(Fog { at: ALL, deep: 1, milk: 0 }), "it is said before anything of it is seen");
    assert!(s.moving(10.0) && s.alive());
    let deep: Vec<u32> = (0..88).map(|i| s.fog(10.0 + AFTER + i as f64 / 60.0, false).unwrap().deep).collect();
    let top = deep.iter().position(|d| d == deep.iter().max().unwrap()).unwrap();
    assert!(deep[0] == 1 && deep[87] < 8 && (deep[top] as f32 - BREATH_DEEP * DEEP as f32).abs() < 2.0, "{deep:?}");
    assert!(deep[..=top].windows(2).all(|w| w[1] >= w[0]) && deep[top..].windows(2).all(|w| w[1] <= w[0]), "once out and once back: {deep:?}");
    assert_eq!(s.fog(10.9, true).unwrap().milk, 0, "a dark page has no milk");
    // (it is one breath, whatever else begins meanwhile)
    s.hears(true, 10.4);
    s.looks(10.5);
    s.step(10.0 + AFTER + BREATH.iter().sum::<f64>() + 0.02);
    assert!(!s.alive() && s.fog(12.2, false).is_none(), "she looks on: no second one");
    // a pause between two words is no end of it; once she has stopped it is another talk
    for (stops, again, breathes) in [(20.0, 20.4, false), (30.0, 30.9, true)] {
        s.stops(stops);
        s.goes_on(again);
        s.looks(again);
        assert_eq!(s.alive(), breathes, "{stops}");
    }
}
