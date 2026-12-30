use super::*;
use crate::Rect;

const ROWS: [(&str, &str); 4] = [(ALL, "All"), ("look", "Looks"), ("motion", "Animations"), ("gesture", "Gestures")];
/// As many as there can be: every category there is, and whole systems.
const MOST: [(&str, &str); 7] = [(ALL, "All"), ("look", "Looks"), ("motion", "Animations"), ("gesture", "Gestures"), ("smile", "Fun"), ("dots", "Other"), ("system", "Systems")];
fn foot(rows: &'static [(&'static str, &'static str)]) -> Foot<'static> {
    let white = Seen::on(places(rows.len())[0]);
    Foot { y: TOP, rows, grown: 0.0, white, open: 0.0, typed: "", leaves: false, sign: ALL, drawn: 9.0, still: true, time: Pressed::default(), cross: Pressed::default() }
}
fn up(rows: &'static [(&'static str, &'static str)]) -> Foot<'static> {
    Foot { grown: 1.0, ..foot(rows) }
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
        let (n, card) = (rows.len(), foot.card());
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
    assert!(MOST.iter().all(|(_, word)| WORD + f.width(p::key_style(), word) * 1.12 < BACK - BEFORE_CROSS), "all of every word");
    assert!(MOST.iter().all(|(sign, _)| p::has_sign(sign)));
}

/// (The owner: "it opens not nicely, it lifts but off balance".) In every picture its right and its lower edge are where they were, its upper edge is level, its width and its height are as far as each other, and its corner is about the
/// white shape's, of which it stays 10 on every side; it never gets flat, nor pointed.
#[test]
fn it_grows_level_and_about_one_centre() {
    for dark in [false, true] {
        for k in 1..=24 {
            let g = k as f32 / 24.0;
            let foot = Foot { grown: g, ..foot(&ROWS) };
            let card = foot.card();
            let [x, y, w, h] = card.at;
            assert!((x + w - 348.0).abs() < 1e-3 && (y + h - 788.0).abs() < 1e-3);
            assert!(((w - 64.0) / 272.0 - (h - 64.0) / 216.0).abs() < 1e-4 && (card.corner - (32.0 + 3.0 * g)).abs() < 1e-3);
            assert!(card.corner * stretch(card.curve()) <= w.min(h) / 2.0 + 0.01);
            let cv = picture(&foot, dark);
            // (the first row of the glass it is seen in, over its whole width between the bends)
            let edge = |x: f32| (900..1600).find(|y| !near(cv.get(fp::px(x), *y), PAGE, 40)).unwrap();
            let bend = (card.corner * stretch(CURVE)).min(w / 2.0);
            let tops: Vec<i32> = (0..=8).map(|i| edge(x + bend + (w - 2.0 * bend - 0.5) * i as f32 / 8.0)).collect();
            assert!(tops.iter().all(|t| (t - tops[0]).abs() <= 1), "{g}: level: {tops:?}");
            // (and as round at its left as at its right)
            for i in 0..36 {
                let (a, b) = (cv.get(fp::px(x) + i, fp::px(y) + 6), cv.get(fp::px(x + w) - 1 - i, fp::px(y) + 6));
                assert!(near(a, b, 3), "{g}: {i}: {a:08x} {b:08x}");
            }
        }
    }
}

/// From the first picture on there is the same between the white shape and the card, left and right and over it.
#[test]
fn the_white_shape_lies_as_far_in_all_the_way() {
    let [grey, light, _] = keyboard::floats(false);
    for k in 9..=24 {
        let foot = Foot { grown: k as f32 / 24.0, ..foot(&ROWS) };
        let [x, y, w, _] = foot.card().at;
        let cv = picture(&foot, false);
        let is = |x: f32, y: f32, c: Color| near(cv.get((x * 2.0).round() as i32, (y * 2.0).round() as i32), c, 1);
        let (mid, middle) = (y + IN + 25.0, x + w - 70.0);
        // (at its left where no word stands in the way)
        let left = if (30.0..154.0).contains(&(x + IN)) { vec![] } else { vec![([x + IN + 1.6, mid], light), ([x + IN - 1.6, mid], grey)] };
        for (at, what) in left.into_iter().chain([([x + w - IN - 1.5, mid], light), ([x + w - IN + 1.0, mid], grey), ([middle, y + IN + 1.6], light), ([middle, y + IN - 1.6], grey)]) {
            assert!(is(at[0], at[1], what), "{k}: {at:?} {what:08x}: {:08x}", cv.get((at[0] * 2.0).round() as i32, (at[1] * 2.0).round() as i32));
        }
    }
    // and there is as much between them along the bend as beside it
    let cv = picture(&up(&ROWS), false);
    let from = (0..80).find(|i| near(cv.get(24 + i, 1016 + i), grey, 2)).unwrap();
    let to = (from..120).find(|i| near(cv.get(24 + i, 1016 + i), light, 2)).unwrap();
    assert!((((to - from) as f32 / SCALE * std::f32::consts::SQRT_2) - IN).abs() < 1.0, "{from} {to}");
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
        assert!(near(picture(&Foot { grown: 0.4, ..self::foot(&ROWS) }, dark).get(690, 1450), grey, 0));
    }
}

/// Under a finger the white shape is larger and so is what is written in it, about its sign: nothing of it is cut, and the row beside it is what it was.
#[test]
fn a_row_under_the_white_shape_gets_larger_with_it() {
    let places = places(4);
    let at = |grows: f32| picture(&Foot { white: Seen { grows, ..Seen::on(places[1]) }, ..up(&ROWS) }, false);
    let (rest, held) = (at(0.0), at(1.0));
    let right = |cv: &Canvas, n: usize| {
        let mid = fp::px(up(&ROWS).row(n));
        (fp::px(WORD)..fp::px(260.0)).rev().find(|x| (mid - 14..mid + 14).any(|y| cv.get(*x, y) & 255 < 90)).unwrap()
    };
    assert!((12..=18).contains(&(right(&held, 1) - right(&rest, 1))), "{} {}", right(&rest, 1), right(&held, 1));
    assert_eq!(right(&held, 3), right(&rest, 3));
    let again = at(0.0);
    assert!(rest.px[..] == again.px[..]);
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
    assert_eq!(Foot { open: 1.0, ..up(&ROWS) }.card().at, [12.0, 718.0, 336.0, 70.0]);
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
