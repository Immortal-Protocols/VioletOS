use super::*;
use fp::look;

fn studio(dark: bool) {
    look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("appearance", if dark { "dark" } else { "light" })]));
}
/// A page at rest.
fn drawn<A>(f: &Typography, sheet: &Sheet<A>, at: f64) -> Canvas {
    let mut cv = Canvas::new(violet::W, violet::H);
    s::ground(&mut cv);
    Pen { f, at, signs: at, press: &|_, _| Pressed::default(), lit: &|_| 0.0, on: &|_, _, on| f32::from(u8::from(on)), level: &|_, to| to, copied: &|_| None, slider: &|_| None, choice: &|_| None, sky: None }.draw(&mut cv, sheet, 0.0);
    cv
}

/// The rules of room (docs/design/os-store/v22.md, containers): a page begins 24 under its head; a group's name is 32 under a box and 12 over its boxes; those are 4 apart,
/// 64 high and 80 with a second line, 8 from the glass.
#[test]
fn a_page_stands_as_the_rules_of_room_have_it() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let sheet: Sheet<u8> = Sheet::lay(&f, "Settings", vec![
        Piece::label("Connections"),
        Piece::Row(Row::new("Wi-Fi").line("VIOLET LAB").act(1)),
        Piece::Row(Row::new("Bluetooth").act(2)),
        Piece::label("Phone"),
        Piece::Choice { key: "c", words: vec!["A".into(), "B".into()], chosen: 0, acts: vec![3, 4] },
        Piece::Note("One line.".into()),
        Piece::Gap,
        Piece::Key { word: "Go".into(), front: Front::None, fill: Fill::Off, act: Some(5) },
        Piece::Keys([("Restart".into(), 6), ("Power off".into(), 7)]),
    ], FOOT);
    let tops: Vec<f32> = sheet.put.iter().map(|q| q.y).collect();
    assert_eq!(tops, [112.0, 144.0, 228.0, 324.0, 356.0, 432.0, 452.0, 484.0, 555.0]);
    assert_eq!((sheet.height, sheet.max()), (555.0 + 63.0 + 48.0, 0.0));
    // touched where it is drawn: the seam under a box is its own, words and what cannot be used are nothing
    let find = |x: f32, y: f32, off: f32| sheet.at(x, y, off).and_then(|(n, i)| sheet.act(n, i)).copied();
    let hit = |x: f32, y: f32| find(x, y, 0.0);
    assert_eq!([hit(100.0, 146.0), hit(100.0, 226.0), hit(100.0, 230.0), hit(100.0, 306.0)], [Some(1), Some(1), Some(2), None]);
    assert_eq!([hit(60.0, 372.0), hit(300.0, 372.0), hit(100.0, 496.0), hit(4.0, 158.0)], [Some(3), Some(4), None, None]);
    assert_eq!([hit(100.0, 586.0), hit(180.0, 586.0), hit(260.0, 586.0)], [Some(6), None, Some(7)]);
    assert_eq!(find(100.0, 146.0, 84.0), Some(2), "scrolled");
    let cv = drawn(&f, &sheet, 0.0);
    let at = |x: f32, y: f32| cv.px[(y * SCALE) as usize * violet::W + (x * SCALE) as usize] & 0xFF_FFFF;
    assert_eq!([at(7.0, 170.0), at(9.0, 170.0), at(350.0, 170.0), at(353.0, 170.0)], [0xFF_FFFF, 0xF0_F0F0, 0xF0_F0F0, 0xFF_FFFF]);
    assert_eq!([at(180.0, 225.0), at(180.0, 143.0)], [0xFF_FFFF, 0xFF_FFFF]);
    let mut tags: Vec<u64> = sheet.put.iter().map(|q| q.tag).collect();
    tags.sort();
    tags.dedup();
    assert_eq!(tags.len(), 9, "each is one of its own");
}

/// A row that leads somewhere and ends in a switch or a word has two parts, a finger's width each at the least, where they are drawn; every other row is one.
#[test]
fn a_row_has_its_parts_where_they_are_drawn() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let sheet = Sheet::<u8>::lay(&f, "Display", vec![
        Piece::Row(Row::new("Night light").line("From 16:03 to 8:12").leads(1).also(End::Switch(true), 2)),
        Piece::Row(Row::new("Maps").leads(3).also(End::Pill("Put on Home"), 4)),
        Piece::Row(Row::new("Reduce motion").end(End::Switch(false)).act(5)),
        Piece::Row(Row::new("Headphones").end(End::Pill("Pair")).act(6)),
        Piece::Row(Row::new("It cannot be used").end(End::Switch(false)).off(true).act(7)),
    ], FOOT);
    let acts = |n: usize| sheet.put[n].piece.spots(sheet.put[n].h).iter().map(|q| q.act.copied()).collect::<Vec<_>>();
    assert_eq!([acts(0), acts(1), acts(2), acts(3), acts(4)], [vec![Some(1), Some(2)], vec![Some(3), Some(4)], vec![Some(5)], vec![Some(6)], vec![None]]);
    let hit = |n: usize, x: f32| sheet.at(x, sheet.put[n].y + 30.0, 0.0).and_then(|(n, i)| sheet.act(n, i)).copied();
    assert_eq!([hit(0, 40.0), hit(0, 250.0), hit(0, 303.0), hit(0, 348.0), hit(1, 180.0), hit(1, 230.0)], [Some(1), Some(1), Some(2), Some(2), Some(3), Some(4)]);
    for q in &sheet.put {
        for spot in q.piece.spots(q.h) {
            let [x, y, w, h] = spot.at;
            assert!(h >= 52.0 && w >= 52.0 && x >= s::X && x + w <= s::X + s::W + 0.6 && y + h <= q.h, "{:?}", spot.at);
        }
    }
    // the same thing in another group is the same row; one that has got higher is another
    let of = |rows: Vec<Piece<u8>>| Sheet::lay(&f, "", rows, 0.0).put.pop().unwrap().tag;
    let home = |line: &str| Piece::Row(Row::new("Home").key("net home").line(line));
    assert_eq!(of(vec![Piece::label("Networks"), home("")]), of(vec![Piece::label("Connected"), home("")]));
    assert_ne!(of(vec![home("")]), of(vec![home("Two lines")]));
}

/// A value gives way before a name does, and nothing ever runs into what ends the row.
#[test]
fn long_words_are_cut_before_what_stands_beside_them() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let long = "A name that goes on and on and does not end where a row has its end";
    let sheet: Sheet<u8> = Sheet::lay(&f, long, vec![
        Piece::Row(Row::new(long).line(long).sign(Sign::Own("wifi")).end(End::Switch(true)).act(1)),
        Piece::Row(Row::new(long).value(long).end(End::Check(true)).act(1)),
        Piece::Row(Row::new("Name").value(long)),
        Piece::Row(Row::new(long).line(long).end(End::Pill("Put on Home")).act(1)),
        Piece::Row(Row::new(long).end(End::Air(2, true)).act(1)),
        Piece::Row(Row::new(long).value("1.12 GB").sign(Sign::Own("wifi")).leads(1)),
        Piece::Row(Row::new(long).line(long).leads(1).also(End::Switch(true), 2)),
        Piece::Row(Row::new(long).end(End::Air(3, false)).leads(1)),
    ], FOOT);
    let cv = drawn(&f, &sheet, 0.0);
    let clear = |n: usize, from: f32, to: f32| {
        let q = &sheet.put[n];
        (((q.y + 18.0) * SCALE) as usize..((q.y + q.h - 18.0) * SCALE) as usize).all(|y| ((from * SCALE) as usize..(to * SCALE) as usize).all(|x| cv.px[y * violet::W + x] & 0xFF_FFFF == 0xF0_F0F0))
    };
    assert!(clear(0, 264.0, 277.0) && clear(6, 264.0, 277.0), "between the words and the switch");
    assert!((0..8).all(|n| n == 3 || clear(n, 329.0, 344.0)), "everything ends 24 before its box does");
    assert!(clear(5, 311.0, 321.0) && clear(7, 311.0, 321.0), "between what ends a row and its arrow");
    assert!(clear(0, 61.0, 73.0), "between the sign and the words");
    assert!(clear(4, 270.0, 281.0), "between the words and the lock");
}

/// The figure in a box that is as full as the battery is white where the box is black and black where it is not.
#[test]
fn a_level_is_what_it_says() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let sheet: Sheet<u8> = Sheet::lay(&f, "Battery", vec![Piece::Level { percent: Some(62) }], FOOT);
    let cv = drawn(&f, &sheet, 0.0);
    let at = |x: f32, y: f32| cv.px[(y * SCALE) as usize * violet::W + (x * SCALE) as usize] & 0xFF_FFFF;
    let edge = s::X + s::W * 0.62;
    assert_eq!([at(edge - 2.0, 180.0), at(edge + 2.0, 180.0)], [s::t().full & 0xFF_FFFF, s::t().tile & 0xFF_FFFF]);
}

#[test]
fn what_moves_by_itself_is_told_and_nothing_else_changes() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let sheet: Sheet<u8> = Sheet::lay(&f, "Settings", vec![
        Piece::Label { key: "", text: "Networks".into(), going: true },
        Piece::Row(Row::new("Wi-Fi").line("On").sign(Sign::Own("wifi"))),
        Piece::Row(Row::new("Agent").line("On").sign(Sign::Ring)),
        Piece::Row(Row::new("Notes").sign(Sign::App("notes".into()))),
        Piece::Row(Row::new("Joining").end(End::Going)),
        Piece::Key { word: "Ask".into(), front: Front::Ring, fill: Fill::Full, act: Some(1) },
    ], FOOT);
    let shot = |at: f64| drawn(&f, &sheet, at);
    let (a, b) = (shot(1.0), shot(1.35));
    let parts = sheet.lively(0.0, true);
    assert_eq!(parts.len(), 6);
    assert_eq!(sheet.lively(0.0, false).len(), 4, "where the signs rest the rings are left");
    for (i, (x, y)) in a.px.iter().zip(b.px.iter()).enumerate() {
        let (px, py) = ((i % violet::W) as i32, (i / violet::W) as i32);
        assert!(x == y || parts.iter().any(|r| r.contains(px, py)), "{px}, {py} changed and nobody said so");
    }
}
