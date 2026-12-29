use super::*;
use crate::Rect;

const ROWS: [(&str, &str); 4] = [(ALL, "All"), ("look", "Looks"), ("motion", "Animations"), ("gesture", "Gestures")];
/// As many as there can be: every category there is, and whole systems.
const MOST: [(&str, &str); 7] = [(ALL, "All"), ("look", "Looks"), ("motion", "Animations"), ("gesture", "Gestures"), ("smile", "Fun"), ("dots", "Other"), ("system", "Systems")];
fn foot(rows: &'static [(&'static str, &'static str)]) -> Foot<'static> {
    let white = Seen::on(places(rows.len())[0]);
    Foot { y: TOP, rows, pour: shut(), white, open: 0.0, typed: "", leaves: false, sign: ALL, gone: None, drawn: 9.0, still: true, time: Pressed::default(), search: Pressed::default(), cross: Pressed::default() }
}
/// The key, and so much of the way to the card.
fn shut() -> &'static Pour {
    let nowhere = Shape::round([0.0, 0.0, 1.0, 1.0], 0);
    Box::leak(Box::new(Pour::new(nowhere, nowhere).itself()))
}
fn so_far(way: f32) -> &'static Pour {
    let mut pour = shut().clone();
    pour.put(way);
    Box::leak(Box::new(pour))
}
fn up(rows: &'static [(&'static str, &'static str)]) -> Foot<'static> {
    Foot { pour: so_far(1.0), ..foot(rows) }
}
const PAGE: Color = 0xFF30_60C0;
fn picture(foot: &Foot, dark: bool) -> Canvas {
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.in_the_dark(dark);
    let all = cv.bounds();
    cv.fill(all, PAGE);
    foot.draw(&mut cv, &Typography::load(), &|_, _, _| {}, None);
    cv
}
fn near(a: Color, b: Color, by: u32) -> bool {
    (0..3).all(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255) <= by)
}

/// The rules for a container in a container (docs/design/os-store/v27.md): one centre for both corners, the same distance on all four sides, a row that is a capsule 48 to 52 high, 16 to 18 from its edge to what is written, a group 10 further.
#[test]
fn the_card_keeps_the_rules_for_a_container_in_a_container() {
    for rows in [&ROWS[..], &MOST[..]] {
        let foot = up(if rows.len() == 4 { &ROWS } else { &MOST });
        let (n, card) = (rows.len(), foot.body());
        let [x, y, w, h] = card.at;
        assert_eq!((x, 360.0 - x - w, 800.0 - y - h), (12.0, 12.0, 12.0), "as far from the foot of the glass as from its sides");
        assert_eq!(card.corner, ROW / 2.0 + IN);
        let first = foot.place(Part::Row(0));
        let last = foot.place(Part::Search);
        assert_eq!([first[0] - x, x + w - first[0] - first[2], first[1] - y, y + h - last[1] - last[3]], [IN; 4]);
        assert_eq!((first[3], foot.row(1) - foot.row(0), foot.row(n) - foot.row(n - 1)), (50.0, 50.0, 60.0));
        assert_eq!(SIGN - DRAWN / 2.0 - first[0], 16.0);
        assert!(y > st::BELOW && highest(n) < y, "{y}");
        assert_eq!(places(n).iter().map(|p| p.0).collect::<Vec<_>>(), (0..n).map(|k| foot.row(k)).collect::<Vec<_>>());
    }
    let f = Typography::load();
    assert!(MOST.iter().all(|(_, word)| WORD + f.width(p::key_style(), word) < X + W - IN - BEFORE_END), "all of every word");
    assert!(MOST.iter().all(|(sign, _)| p::has_sign(sign)));
}

/// (The owner: "it opens not nicely, it lifts but off balance".) It is the key itself that becomes the card: in every picture its right and its lower edge are where they were, its corners are alike at both sides, and what is written lies as
/// far within it on both sides as it will. Nothing of the key is left beside it.
#[test]
fn the_key_becomes_the_card() {
    for dark in [false, true] {
        for k in 1..=24 {
            let g = k as f32 / 24.0;
            let foot = Foot { pour: so_far(g), ..foot(&ROWS) };
            let [x, y, w, h] = foot.body().at;
            assert!((x + w - 348.0).abs() < 2e-3 && (y + h - 788.0).abs() < 2e-3, "{g}: {x} {y} {w} {h}");
            let cv = picture(&foot, dark);
            for i in 0..36 {
                let (a, b) = (cv.get(fp::px(x) + i, fp::px(y) + 6), cv.get(fp::px(x + w) - 1 - i, fp::px(y) + 6));
                assert!(near(a, b, 24), "{g}: {i}: {a:08x} {b:08x}");
            }
            // (over it and beside it is the page, but for Time Machine's key)
            assert!((900..fp::px(y) - 1).all(|j| (0..720).step_by(3).all(|i| cv.get(i, j) == PAGE)), "{g}");
            assert!((1460..1570).all(|j| cv.get(698, j) == PAGE), "{g}");
        }
        // (and once it is there nothing of Time Machine's key looks out)
        let cv = picture(&up(&ROWS), dark);
        let pill = cv.toned(Look::DARK.rest);
        assert!((1500..1580).all(|j| (20..60).all(|i| !near(cv.get(i, j), pill, 40))));
    }
}

/// There is the same between the white shape and the card, left and right and over it, and along the bend as much as beside it.
#[test]
fn the_white_shape_lies_as_far_in_all_round() {
    let [grey, light, _] = keyboard::floats(false);
    let cv = picture(&up(&ROWS), false);
    let is = |x: f32, y: f32, c: Color| near(cv.get((x * 2.0).round() as i32, (y * 2.0).round() as i32), c, 1);
    let [x, y, w, _] = up(&ROWS).body().at;
    let (mid, middle) = (y + IN + 25.0, x + w - 70.0);
    for (at, what) in [([x + IN + 1.6, mid], light), ([x + IN - 1.6, mid], grey), ([x + w - IN - 1.5, mid], light), ([x + w - IN + 1.0, mid], grey), ([middle, y + IN + 1.6], light), ([middle, y + IN - 1.6], grey)] {
        assert!(is(at[0], at[1], what), "{at:?} {what:08x}");
    }
    let from = (0..80).find(|i| near(cv.get(24 + i, 1016 + i), grey, 2)).unwrap();
    let to = (from..120).find(|i| near(cv.get(24 + i, 1016 + i), light, 2)).unwrap();
    assert!((((to - from) as f32 / SCALE * std::f32::consts::SQRT_2) - IN).abs() < 1.0, "{from} {to}");
}

/// There is something on it in every picture of its way, there and back: the key's sign, or what is written on the card. (One sees it: it differs from the body it lies on.)
#[test]
fn it_is_never_empty() {
    let _look = fp::look::hold_worn();
    let mut pour = shut().clone();
    pour.opens();
    for n in 0..70 {
        if n == 36 { pour.closes(); }
        pour.step(1.0 / 60.0);
        let foot = Foot { pour: &pour, ..foot(&ROWS) };
        let ([x, y, w, h], cv) = (foot.body().at.map(|v| v * SCALE), picture(&foot, false));
        let ground = cv.get((x + w / 2.0) as i32, (y + h * 0.04) as i32) & 255;
        let most = (y as i32 + 24..(y + h) as i32 - 24).flat_map(|j| (x as i32 + 24..(x + w) as i32 - 24).map(move |i| (i, j))).map(|(i, j)| (cv.get(i, j) & 255).abs_diff(ground)).max().unwrap();
        assert!(most >= 14, "{n}: {most}");
    }
}

/// It is the keyboard's grey, by day and in the dark, with what is chosen on it in white, or two steps lighter; and a word is there with all of its ink.
#[test]
fn it_is_of_the_keyboards_grey() {
    for dark in [false, true] {
        let [grey, light, ink] = keyboard::floats(dark);
        let foot = Foot { white: Seen::on(places(4)[1]), ..up(&ROWS) };
        let cv = picture(&foot, dark);
        for n in 0..4 {
            let mid = foot.row(n);
            assert!(near(cv.get(500, fp::px(mid)), if n == 1 { light } else { grey }, 0), "{dark} {n}");
            let y = fp::px(mid);
            let inked = (fp::px(WORD)..fp::px(WORD + 30.0)).flat_map(|x| (y - 16..y + 16).map(move |y| (x, y))).filter(|(x, y)| near(cv.get(*x, *y), ink, 24)).count();
            assert!(inked > 60, "{dark} {n}: {inked}");
        }
        // the key it comes from is black, or white in the dark, and grey as soon as it is no key any more
        let look = Look::DARK;
        let mut own = Canvas::new(4, 4);
        own.in_the_dark(dark);
        assert_eq!(picture(&self::foot(&ROWS), dark).get(600, 1512), own.toned(look.rest));
        assert!(near(picture(&Foot { pour: so_far(0.8), ..self::foot(&ROWS) }, dark).get(684, 1400), grey, 0));
    }
}

/// (The owner: "more contrast for the search button at the bottom".) The field and the way back lie on a ground of their own, two steps from the card's, as far apart as the two keys they stand on; and what is written on them, what
/// could be written too, has at least 7 : 1.
#[test]
fn the_search_reads_as_a_field_and_its_cross_as_a_key() {
    let light = |c: Color| { let v = (c & 255) as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    let to = |a: Color, b: Color| { let (a, b) = (light(a) + 0.05, light(b) + 0.05); if a > b { a / b } else { b / a } };
    let foot = up(&ROWS);
    let ([fx, fy, fw, fh], [cx, cy, cw, ch]) = (foot.place(Part::Search), foot.place(Part::Back));
    assert_eq!((cx - fx - fw, fy - cy, fh, cw, ch), (APART, 0.0, ROW, ROW, ROW));
    assert_eq!((X + W - cx - cw, X + OTHER + APART), (IN, 360.0 - X - HIGH));
    for night in [false, true] {
        let ([grey, light, ink], well) = (keyboard::floats(night), WELL[usize::from(night)]);
        assert!(to(well, grey) >= 1.24 && to(well, light) >= 1.2, "{night}: {} {}", to(well, grey), to(well, light));
        let could = mix_w(well, ink, (COULD * 256.0) as u32);
        assert!(to(could, well) >= 7.0 && to(ink, well) >= 7.0, "{night}: {}", to(could, well));
        let cv = picture(&foot, night);
        let mid = fp::px(fy + fh / 2.0);
        assert_eq!([cv.get(fp::px(fx) + 8, mid), cv.get(fp::px(fx + fw) - 8, mid), cv.get(fp::px(cx) + 6, mid), cv.get(fp::px(fx + fw + APART / 2.0), mid), cv.get(fp::px(cx + cw + IN / 2.0), mid)], [well, well, well, grey, grey]);
        // (the word and the sign are there with all of that)
        let (hint, sign) = ((fp::px(WORD)..fp::px(WORD + 50.0)), (fp::px(SIGN) - 22..fp::px(SIGN) + 22));
        for (of, what) in [(hint, could), (sign, ink)] {
            assert!(of.flat_map(|x| (mid - 20..mid + 20).map(move |y| (x, y))).filter(|(x, y)| near(cv.get(*x, *y), what, 6)).count() > 40, "{night} {what:08x}");
        }
    }
}

/// A word is drawn where it is, dot for dot, whether a finger has the white shape under it or not.
#[test]
fn nothing_in_the_card_gets_larger_under_a_finger() {
    let at = |pressed: f32| picture(&Foot { white: Seen { pressed, ..Seen::on(places(4)[1]) }, ..up(&ROWS) }, false);
    let (rest, held) = (at(0.0), at(1.0));
    let other: Vec<usize> = (0..rest.px.len()).filter(|i| rest.px[*i] != held.px[*i]).collect();
    let [x, y, w, h] = up(&ROWS).place(Part::Row(1)).map(|v| (v * SCALE) as usize);
    assert!(!other.is_empty() && other.iter().all(|i| (x..x + w).contains(&(i % crate::W)) && (y..y + h).contains(&(i / crate::W))));
    assert!(other.iter().all(|i| (rest.px[*i] & 255).abs_diff(held.px[*i] & 255) <= 20));
}

/// One kind's sign becomes another's: there is a sign on the key in every picture.
#[test]
fn the_key_is_never_without_its_sign() {
    let white = |cv: &Canvas| (600..664).flat_map(|x| (1484..1540).map(move |y| (x, y))).map(|(x, y)| cv.get(x, y) & 255).sum::<u32>() / 255;
    let whole = white(&picture(&Foot { sign: "motion", ..foot(&ROWS) }, false)).min(white(&picture(&Foot { sign: "look", ..foot(&ROWS) }, false)));
    for k in 0..=12 {
        let foot = Foot { sign: "motion", drawn: f64::MAX, still: false, gone: Some(("look", 1.0 - k as f32 / 12.0)), ..foot(&ROWS) };
        let now = white(&picture(&foot, false));
        assert!(now * 100 > whole * 85, "{k}: {now} of {whole}");
    }
}

#[test]
fn what_was_looked_for_goes_with_the_field() {
    let of = |open: f32, typed: &'static str, leaves: bool| picture(&Foot { open, typed, leaves, ..up(&ROWS) }, false);
    assert!(of(0.0, "vio", true).px[..] == of(0.0, "", false).px[..], "nothing of it is left");
    assert!(of(1.0, "vio", true).px[..] == of(1.0, "vio", false).px[..], "and it does not jump as it begins to go");
}

/// The search is the card's lowest row: open it is that alone, and what stands in it does not move.
#[test]
fn the_search_is_its_lowest_row_alone() {
    let (whole, alone) = (picture(&up(&ROWS), false), picture(&Foot { open: 1.0, ..up(&ROWS) }, false));
    assert_eq!(Foot { open: 1.0, ..up(&ROWS) }.body().at, [12.0, 718.0, 336.0, 70.0]);
    let row = Rect::new(60, 1472, 660, 1540);
    for y in row.y0..row.y1 {
        assert!((row.x0..row.x1).all(|x| whole.get(x, y) == alone.get(x, y)), "row {y}");
    }
    assert!(near(alone.get(360, 1400), PAGE, 0));
}

#[test]
fn a_finger_finds_what_stands_there() {
    let (shut, open) = (foot(&ROWS), up(&ROWS));
    let at = |x: f32, y: f32| shut.at([x, y], false, false);
    assert_eq!([at(316.0, 756.0), at(282.0, 798.0), at(270.0, 756.0), at(316.0, 700.0)], [Some(Part::Key), Some(Part::Key), None, None]);
    let at = |x: f32, y: f32| open.at([x, y], true, false);
    assert_eq!([at(100.0, 512.0), at(340.0, 593.0), at(20.0, 643.0), at(180.0, 714.0)], [0, 1, 2, 3].map(|n| Some(Part::Row(n))));
    assert_eq!([at(100.0, 756.0), at(270.0, 790.0), at(300.0, 756.0), at(100.0, 504.0), at(6.0, 600.0)], [Some(Part::Search), Some(Part::Search), Some(Part::Back), None, None]);
    let field = Foot { y: 498.0, ..open };
    assert_eq!([field.at([100.0, 530.0], true, true), field.at([316.0, 530.0], true, true), field.at([100.0, 480.0], true, true)], [Some(Part::Field), Some(Part::Cross), None]);
    // (a finger that slides: over all of them there is none, under them the last)
    assert_eq!([open.row_at(470.0), open.row_at(516.0), open.row_at(593.0), open.row_at(799.0)], [None, Some(0), Some(1), Some(4)]);
}
