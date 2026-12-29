use super::*;

/// The App Store's words.
const KINDS: [(&str, f32); 4] = [("Games", 48.7), ("Tools", 38.5), ("Media", 42.8), ("Other", 38.9)];
fn two() -> [Words; 2] {
    [Words::of(&KINDS, FROM), Words::halves(["My apps", "Leaderboard"])]
}
fn of(w: &[Words; 2]) -> Bar<'_> {
    Bar { sides: Some(&w[1]), side: Seen::on(w[1].places[0]), dress: Dress::Grey, ..Bar::new(&w[0]) }
}

fn picture(bar: Bar) -> Canvas {
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), st::GROUND);
    bar.draw(&mut cv, &Typography::load(), None);
    cv
}

/// (The owner: "a bit larger too": it was 52 high, and is 64.) One centre for its corners and the white shape's, the same between them on every side, and 16 beside each word.
#[test]
fn it_is_one_bar_at_the_foot_with_room_beside_each_word() {
    let (f, [kinds, sides]) = (Typography::load(), two());
    for (word, w) in KINDS {
        assert!((f.width(p::body(), word) - w).abs() < 0.1, "{word}: {}", f.width(p::body(), word));
    }
    assert_eq!((X, TOP, W, HIGH, 800.0 - TOP - HIGH), (12.0, 724.0, 336.0, 64.0, 12.0), "12 from the glass on three sides");
    assert_eq!((HIGH / 2.0, SHAPE / 2.0 + IN, SHAPE, GLASS - X, X + W - CROSS), (32.0, 32.0, 56.0, 32.0, 32.0));
    let ends: Vec<(f32, f32)> = kinds.places.iter().map(|p| Seen::on(*p).along()).collect();
    assert!((ends[0].0 - 62.0).abs() < 0.01 && (ends[3].1 - (X + W - IN)).abs() < 0.01, "4 before the bar's end, as over and under it: {ends:?}");
    for (place, (_, w)) in kinds.places.iter().zip(KINDS) {
        assert!(((place.1 - w) / 2.0 - 16.0).abs() < 0.01, "{place:?}");
    }
    let gaps: Vec<f32> = ends.windows(2).map(|s| s[1].0 - s[0].1 + 2.0 * BESIDE).collect();
    assert!(gaps.iter().all(|g| (g - gaps[0]).abs() < 0.01 && *g > 26.0), "as much between any two words: {gaps:?}");
    assert!(ends.windows(2).all(|s| s[1].0 + BESIDE - s[0].1 > 10.0), "the shape is never near the next word: {ends:?}");
    for (word, place) in sides.names.iter().zip(&sides.places) {
        assert!((place.1 - f.width(p::body(), word)) / 2.0 > 24.0, "{word}");
    }
}

/// How much one grey is told from another (WCAG: (a + 0.05) / (b + 0.05), of how light each is).
fn told(a: Color, b: Color) -> f32 {
    let light = |c: Color| {
        let part = |k: u32| { let v = (c >> k & 255) as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// (The owner: "it has too little contrast from the background at the bottom".) Whatever scrolls by, white, black or any grey between, by day and in the dark, each way it is dressed: the bar is told from what is beside its edge by 1.5 : 1 at the
/// least, all along its upper edge and at both its ends. And what is written on it is read: 4.5 : 1.
#[test]
fn it_is_told_from_every_page() {
    let w = two();
    let f = Typography::load();
    for (dress, night) in [(Dress::Grey, false), (Dress::Grey, true), (Dress::Ink, false), (Dress::Ink, true), (Dress::Bare, false), (Dress::Bare, true)] {
        let tones = dress.tones(night);
        assert!(told(tones.on_light, tones.light) > 4.5 && told(tones.ink, if dress == Dress::Bare { [st::GROUND, 0xFF00_0000][usize::from(night)] } else { tones.ground }) > 4.5);
        assert!(told(tones.soft, if dress == Dress::Bare { [st::GROUND, 0xFF00_0000][usize::from(night)] } else { tones.ground }) > 4.5, "{dress:?} {night}");
        let mut least = f32::MAX;
        for grey in (0..=255u32).step_by(15) {
            let mut cv = Canvas::new(crate::W, crate::H);
            cv.in_the_dark(night);
            cv.px.iter_mut().for_each(|p| *p = 0xFF00_0000 | grey * 0x01_0101);
            before(edges::Page::new(), TOP, 800.0, 0.0).over(&mut cv);
            Bar { dress, ..of(&w) }.draw(&mut cv, &f, None);
            let (top, mid) = (fp::px(TOP), fp::px(TOP + HIGH / 2.0));
            let own = |x: i32, y: i32| if dress == Dress::Bare { tones.light } else { cv.get(x, y) };
            for (beside, on) in [((360, top - 2), own(360, top + 4)), ((160, top - 2), own(160, top + 4)), ((fp::px(X) - 3, mid), own(fp::px(X) + 6, mid)), ((fp::px(X + W) + 2, mid), own(fp::px(X + W) - 4, mid))] {
                least = least.min(told(cv.get(beside.0, beside.1), on));
            }
        }
        println!("clock: {dress:?} {}: {least:.2} : 1 at the least", if night { "in the dark" } else { "by day" });
        assert!(least >= 1.5, "{dress:?} {night}: {least}");
    }
}

#[test]
fn a_finger_finds_what_stands_there() {
    let w = two();
    let at = |x: f32, y: f32| of(&w).at([x, y], false, false);
    assert_eq!([at(30.0, 756.0), at(60.0, 726.0), at(103.0, 787.0), at(180.0, 756.0), at(250.0, 730.0), at(340.0, 798.0)], [Some(Part::Glass), Some(Part::Glass), Some(Part::Kind(0)), Some(Part::Kind(1)), Some(Part::Kind(2)), Some(Part::Kind(3))]);
    assert_eq!((at(180.0, 723.0), at(4.0, 756.0)), (None, None));
    let open = |x: f32| Bar { y: 498.0, ..of(&w) }.at([x, 530.0], true, false);
    assert_eq!([open(30.0), open(200.0), open(282.0), open(286.0)], [Some(Part::Field), Some(Part::Field), Some(Part::Field), Some(Part::Cross)]);
    let behind = |x: f32| of(&w).at([x, 756.0], false, true);
    assert_eq!([behind(20.0), behind(70.0), behind(202.0), behind(204.0)], [Some(Part::Glass), Some(Part::Side(0)), Some(Part::Side(0)), Some(Part::Side(1))]);
}

/// The white shape under a finger is larger than its place and over the bar's edge, the bar is larger by a hundredth, and a word it lies on is larger too; the words beside it are what they were, dot for dot.
#[test]
fn under_a_finger_it_is_larger_and_so_is_its_word() {
    let w = two();
    let at = |grows: f32| picture(Bar { kind: Seen { grows, ..Seen::on(w[0].places[1]) }, ..of(&w) });
    let (rest, held) = (at(0.0), at(1.0));
    let mid = fp::px(w[0].places[1].0);
    let white = |cv: &Canvas| (1400..1600).filter(|y| cv.get(mid + 30, *y) & 0xFF_FFFF == 0xFF_FFFF && (1440..1584).contains(y)).count();
    assert!(white(&held) > white(&rest) + 10, "{} {}", white(&rest), white(&held));
    let wide = |cv: &Canvas, n: usize| { let m = fp::px(w[0].places[n].0); let ink: Vec<i32> = (m - 60..m + 60).filter(|x| (1496..1530).any(|y| cv.get(*x, y) & 255 < 0x70)).collect(); ink[ink.len() - 1] - ink[0] };
    assert!((6..=12).contains(&(wide(&held, 1) - wide(&rest, 1))), "{} {}", wide(&rest, 1), wide(&held, 1));
    let other = crate::Rect::new(fp::px(w[0].places[3].0) - 40, 1490, fp::px(w[0].places[3].0) + 40, 1536);
    assert_eq!(crate::still::differs(&rest, other, &held, (0, 0)), None);
}

/// It opens into the field, and into the two words behind the phone key: nothing stands anywhere else on the way than at its end, and the bar round it is the same in every picture.
#[test]
fn nothing_in_it_moves_for_the_search_or_the_phone_key() {
    let w = two();
    const TOP2: i32 = TOP as i32 * 2;
    // (the columns with print in them, from the darkest on)
    let inked = |cv: &Canvas, x: std::ops::Range<i32>| -> Vec<i32> {
        let deep = |x: i32| (TOP2 + 40..TOP2 + 88).map(|y| 0xD2u32.saturating_sub(cv.get(x, y) & 255)).max().unwrap();
        let most = x.clone().map(deep).max().unwrap();
        x.filter(|x| deep(*x) * 2 > most).collect()
    };
    let (shut, open, behind) = (picture(of(&w)), picture(Bar { open: 1.0, ..of(&w) }), picture(Bar { behind: 1.0, ..of(&w) }));
    let (glass, hint, sides) = ((60..116), (126..250), (430..660));
    for n in 1..20 {
        let k = n as f32 / 20.0;
        let now = picture(Bar { open: k, ..of(&w) });
        // (over, under and beside what stands in it)
        for y in (TOP2 - 20..TOP2 + 8).chain(TOP2 + 121..1600) {
            assert!((0..720).step_by(9).all(|x| now.get(x, y) == shut.get(x, y)), "{k}: row {y}");
        }
        assert_eq!(crate::still::differs(&shut, crate::Rect::new(glass.start, TOP2 + 12, glass.end, TOP2 + 116), &now, (0, 0)), None, "{k}: the glass stands");
        if k > 0.55 {
            assert_eq!(inked(&now, hint.clone()), inked(&open, hint.clone()), "{k}: what could be written");
        }
        let now = picture(Bar { behind: k, ..of(&w) });
        if k > 0.65 {
            assert_eq!(inked(&now, sides.clone()), inked(&behind, sides.clone()), "{k}: the word the white shape does not go over");
        }
    }
}
