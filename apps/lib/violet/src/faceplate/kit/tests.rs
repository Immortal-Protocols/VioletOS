use super::*;

/// A white page in the phone's own look, which nobody changes meanwhile.
fn page() -> (Canvas, Typography, std::sync::MutexGuard<'static, ()>) {
    use crate::faceplate::look;
    let worn = look::hold_worn();
    look::wear(look::settings_from(look::PHONE_BASE));
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), st::GROUND);
    (cv, Typography::load(), worn)
}
/// What of `part` is darker than `than`: its left, top, right and bottom in points.
fn inked(cv: &Canvas, part: [f32; 4], than: u32) -> [f32; 4] {
    let (r, mut b) = (place(part), [i32::MAX, i32::MAX, 0, 0]);
    for y in r.y0..r.y1 {
        for x in r.x0..r.x1 {
            if cv.get(x, y) & 255 < than {
                b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            }
        }
    }
    b.map(|v| v as f32 / SCALE)
}

/// The owner, 28 December, of the two keys at the head of a note: the padding at the right of the one that deletes and at the left of the one that goes back "is not good". Both circles are as far from their edge of the glass, on the
/// same line, as large, and the sign of each stands in its middle.
#[test]
fn the_two_keys_of_a_head_stand_alike_and_their_signs_in_the_middle() {
    for (left, right) in [("left", "bin"), ("x", "plus"), ("down", "put"), ("left", "screen"), ("left", "more"), ("left", "turn"), ("left", "get")] {
        let (mut cv, _, _worn) = page();
        head_key(&mut cv, KEY_LEFT, left, Pressed::default());
        head_key(&mut cv, KEY_RIGHT, right, Pressed::default());
        let room = [0.0, st::HEAD_TOP - 8.0, 180.0, 64.0];
        let (l, r) = (inked(&cv, room, 0xFA), inked(&cv, [180.0, room[1], 180.0, room[3]], 0xFA));
        assert_eq!((l[0], l[1], l[2] - l[0]), (360.0 - r[2], r[1], r[2] - r[0]), "{left} and {right}: {l:?} {r:?}");
        assert!((l[0] - st::FOOT_SIDE).abs() <= 0.5, "{l:?}");
        for (name, at, on) in [(left, l, [0.0, room[1], 180.0, room[3]]), (right, r, [180.0, room[1], 180.0, room[3]])] {
            let sign = inked(&cv, on, 0x80);
            let aside = [sign[0] - at[0] - (at[2] - sign[2]), sign[1] - at[1] - (at[3] - sign[3])];
            assert!(aside.iter().all(|a| a.abs() <= 1.0), "{name}: {aside:?} points more on the one side than on the other");
        }
    }
}

/// A time that runs stands still but for the figures that change: from one tenth and one second to the next what is before them is the same picture, and the point and what follows it are where
/// they were. And it is as narrow as it is written where nothing runs: its 1 has no room round it.
#[test]
fn a_time_that_runs_does_not_shake_and_is_set_as_it_is_written() {
    let (mut cv, f, _worn) = page();
    let style = p::thin(64.0, 64.0);
    let mut of = |text: &str| {
        cv.fill(cv.bounds(), st::GROUND);
        running(&mut cv, &f, style, text, 180.0, 100.0, p::INK);
        cv.px.to_vec()
    };
    let one = |c: &str| f.width(style, c);
    let widest = ('0'..='9').map(|c| one(c.encode_utf8(&mut [0; 4]))).fold(0.0, f32::max);
    let left = super::super::snap(180.0 - (f.width(style, "0:1") + 2.0 * widest + one(".")) / 2.0);
    let (seconds, point) = (left + f.width(style, "0:1"), left + f.width(style, "0:1") + widest);
    let same = |a: &[Color], b: &[Color], from: f32, to: f32| {
        let [x0, x1] = [from, to].map(|x| (x * crate::faceplate::SCALE).round().clamp(0.0, crate::W as f32) as usize);
        (0..crate::H).all(|y| a[y * crate::W + x0..y * crate::W + x1] == b[y * crate::W + x0..y * crate::W + x1])
    };
    let first = of("0:12.4");
    for (next, tenths) in [("0:11.4", false), ("0:14.4", false), ("0:12.1", true)] {
        let now = of(next);
        assert!(same(&first, &now, 0.0, seconds - 1.0), "{next}: what is before it");
        assert!(same(&first, &now, if tenths { 0.0 } else { point + 1.0 }, if tenths { point + one(".") - 1.0 } else { 360.0 }), "{next}: what is after it");
        assert!(first != now);
    }
    assert!(f.width(style, "0:1") < 2.0 * widest + one(":") - 12.0);
}

/// A large time is set as it is written: a 1 takes less room than a 0, and the colon stands in the middle of the figures, not on their line.
#[test]
fn a_large_time_is_set_as_it_is_written() {
    let f = Typography::load();
    let big = p::thin(64.0, 64.0);
    assert!(f.width(big, "11:11") < f.width(big, "00:00") - 40.0);
    let rows = |text: &str| {
        let mut cv = Canvas::new(720, 200);
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        large(&mut cv, &f, big, text, 20.0, 10.0, 0xFF00_0000);
        let dark: Vec<usize> = (0..200).filter(|y| (0..720).any(|x| cv.px[y * 720 + x] & 255 < 128)).collect();
        (dark[0] as i32, dark[dark.len() - 1] as i32)
    };
    // (what is between the 1s alone)
    let only_colon = {
        let mut cv = Canvas::new(720, 200);
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        large(&mut cv, &f, big, "0:0", 20.0, 10.0, 0xFF00_0000);
        let (a, b) = (((20.0 + f.width(big, "0")) * 2.0) as usize, ((20.0 + f.width(big, "0:")) * 2.0) as usize);
        let dark: Vec<usize> = (0..200).filter(|y| (a..b).any(|x| cv.px[y * 720 + x] & 255 < 128)).collect();
        (dark[0] as i32, dark[dark.len() - 1] as i32)
    };
    let figures = rows("00");
    assert!(((only_colon.0 - figures.0) - (figures.1 - only_colon.1)).abs() <= 3, "{only_colon:?} in {figures:?}");
    // one that is no time stays as it is
    assert_eq!(rows("Now: 5"), { let mut cv = Canvas::new(720, 200); cv.fill(cv.bounds(), 0xFFFF_FFFF); f.label(&mut cv, big, "Now: 5", 20.0, 10.0, 0xFF00_0000); let d: Vec<usize> = (0..200).filter(|y| (0..720).any(|x| cv.px[y * 720 + x] & 255 < 128)).collect(); (d[0] as i32, d[d.len() - 1] as i32) });
}

/// (27 December, the owner: "outer radius = inner radius + padding")
#[test]
fn what_lies_in_something_round_has_its_corner_less_the_gap() {
    assert_eq!(st::GLASS - st::FOOT_SIDE, st::FOOT_CORNER);
    assert_eq!([st::GLASS - st::POP_IN, st::POP_CORNER - st::POP_IN], [st::POP_CORNER, st::POP_KEY_CORNER]);
    // the white of a bar in its grey: 4 in on every side of a capsule
    assert_eq!(st::PLACES_H / 2.0 - 4.0, (st::PLACES_H - 8.0) / 2.0);
    // words are never nearer to a bend than to a side
    assert!(st::IN >= 0.7 * st::ROW_RADIUS);
}

#[test]
fn a_row_has_as_much_room_over_its_words_as_the_sheet_says_and_a_pill_the_same_on_three_sides() {
    assert_eq!((st::GRID_ROW_H - 40.0) / 2.0, 20.0);
    assert_eq!((st::GRID_ROW_H - 40.0) / 2.0, st::END);
    assert_eq!(st::COLUMN, 32.0);
    // inside is at most half of outside: between two groups, a group and its name, two tiles
    assert!(st::APART >= 2.0 * st::UNDER && st::UNDER >= 2.0 * st::GAP);
    assert_eq!([st::GRID_ROW_H, st::EDGE, st::IN, st::BESIDE, st::END, st::APART, st::UNDER, st::GAP, st::KEYS_APART, st::BELOW, st::FIGURE_END, st::SEARCH_H].map(|v| v % 4.0), [0.0; 12], "all of it on the grid");
}

#[test]
fn the_words_of_a_page_begin_on_one_column() {
    let (mut cv, f, _look) = page();
    group(&mut cv, &f, "House", 0.0, 100.0);
    tile(&mut cv, [st::EDGE, 132.0, W, st::GRID_ROW_H], st::TILE);
    lines(&mut cv, &f, [132.0, st::GRID_ROW_H], st::COLUMN, 200.0, &[("House", p::INK), ("House", p::SOFT_TILE)]);
    let at = |part: [f32; 4]| inked(&cv, part, 150);
    let (name, first, second) = (at([20.0, 100.0, 200.0, 20.0]), at([20.0, 152.0, 200.0, 20.0]), at([20.0, 172.0, 200.0, 20.0]));
    // (a soft ink's own edge is half a point farther in)
    assert!((name[0] - first[0]).abs() <= 0.5 && (first[0] - second[0]).abs() <= 0.5, "{name:?} {first:?} {second:?}");
    // and as much is over the first line as under the second
    let (over, under) = (first[1] - 132.0, 132.0 + st::GRID_ROW_H - second[3]);
    assert!((over - under).abs() <= 1.5, "{over} {under}");
    // one line stands in the middle of a lower row
    tile(&mut cv, [st::EDGE, 300.0, W, st::LINE_H], st::TILE);
    lines(&mut cv, &f, [300.0, st::LINE_H], st::COLUMN, 200.0, &[("House", p::INK), ("", p::SOFT_TILE)]);
    let one = inked(&cv, [20.0, 304.0, 200.0, 56.0], 150);
    assert!(((one[1] - 300.0) - (300.0 + st::LINE_H - one[3])).abs() <= 1.5, "{one:?}");
}

#[test]
fn a_finger_gets_52_by_52_on_what_is_small() {
    for x in [KEY_LEFT, KEY_RIGHT, KEY_BESIDE] {
        let wide = (0..720).filter(|i| head_hit(x, *i as f32 / 2.0, 66.0)).count() as f32 / 2.0;
        let high = (0..400).filter(|i| head_hit(x, x + 22.0, *i as f32 / 2.0)).count() as f32 / 2.0;
        assert!(wide >= 52.0 && high >= 52.0, "{x}: {wide} {high}");
    }
    assert!(!(0..720).any(|i| [KEY_LEFT, KEY_BESIDE, KEY_RIGHT].iter().filter(|k| head_hit(**k, i as f32 / 2.0, 66.0)).count() > 1), "and no two keys the same place");
    let (_, f, _look) = page();
    let high = (0..400).filter(|i| ends_hit(&f, "See all", 100.0, 320.0, *i as f32 / 2.0)).count() as f32 / 2.0;
    assert!(high >= 52.0 && ends_hit(&f, "See all", 100.0, 359.0, 110.0));
}

#[test]
fn a_long_name_stands_in_two_lines_between_the_round_keys_and_never_under_them() {
    for (text, lines) in [("Music", 1), ("Seamless Voice Network Handoff", 2), ("Donaudampfschifffahrtsgesellschaftskapitän", 1), ("A name of a great many words that nobody could ever read on so small a glass as this one", 2)] {
        let (mut cv, f, _look) = page();
        assert_eq!(name_lines(&f, text).len(), lines, "{text}");
        name(&mut cv, &f, text, 0.0, st::NAME_TOP);
        let at = inked(&cv, [0.0, 36.0, 360.0, 64.0], 150);
        assert!(at[0] >= KEY_LEFT + 44.0 + 8.0 - 0.5 && at[2] <= KEY_RIGHT - 8.0 + 0.5 && at[1] >= st::HEAD_TOP && at[3] <= st::HEAD_END + 1.5, "{text}: {at:?}");
        assert!(((at[0] + at[2]) / 2.0 - 180.0).abs() <= 1.5);
    }
}

#[test]
fn a_figure_and_what_it_counts_stand_in_the_middle_and_nearer_to_each_other_than_to_what_follows() {
    let (mut cv, f, _look) = page();
    figure(&mut cv, &f, ["4,755", "pt"], "your points", 0.0, st::BELOW);
    let (big, small) = (inked(&cv, [0.0, st::BELOW, 360.0, 66.0], 200), inked(&cv, [0.0, st::BELOW + 68.0, 360.0, 20.0], 200));
    assert!(((big[0] + big[2]) / 2.0 - 180.0).abs() <= 2.5 && ((small[0] + small[2]) / 2.0 - 180.0).abs() <= 1.0, "{big:?} {small:?}");
    let (between, after) = (small[1] - (st::BELOW + 56.0), st::FIGURE_END - small[3]);
    assert!(2.0 * between <= after + 1.0, "{between} {after}");
}

/// "A sign begins there too with what one sees of it, not with its box."
#[test]
fn what_one_sees_of_a_picture_is_known() {
    for name in ["chess", "notes", "missions"] {
        let (mut cv, _, _look) = page();
        let at = seen_of(name, 64.0);
        assert!(at[0] >= 0.0 && at[2] <= 65.0 && at[2] - at[0] > 16.0 && at[3] - at[1] > 16.0, "{name}: {at:?}");
        super::super::picture(&mut cv, name, 0, 100.0 - at[0], 100.0 - at[1], 64.0, (super::super::Hold::Start, super::super::Hold::Start), 0xFF00_0000, None);
        let ink = inked(&cv, [60.0, 60.0, 140.0, 140.0], 150);
        assert!((ink[0] - 100.0).abs() <= 1.0 && (ink[1] - 100.0).abs() <= 1.0, "{name}: {ink:?}");
    }
}

/// What a game says rises, its key answers as a finger lifts and only when it is there, and it goes as it was.
#[test]
fn the_card_of_a_game_comes_answers_and_goes() {
    use crate::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
    let (_, f, _look) = page();
    let card = game::Card { name: "Paused".into(), figure: Some(("1,204".into(), "points".into())), facts: vec![("Fuel", "+120".into())], says: "Slide to steer.", key: "Go on".into() };
    let h = game::height(&f, &card);
    assert_eq!(h, 28.0 + 22.0 + 20.0 + st::FIGURE_H + 20.0 + 32.0 + 20.0 + 20.0 + 24.0 + st::KEY_H + 8.0);
    let mut shown = game::Shown::default();
    shown.step(Some(card.clone()), 0.016);
    assert!(!{ shown.touch(TOUCH_DOWN, 180.0, 750.0); shown.touch(TOUCH_UP, 180.0, 750.0) }, "it is not there yet");
    for _ in 0..90 {
        shown.step(Some(card.clone()), 0.016);
    }
    assert!(!{ shown.touch(TOUCH_DOWN, 180.0, 400.0); shown.touch(TOUCH_UP, 180.0, 400.0) });
    assert!(!{ shown.touch(TOUCH_DOWN, 180.0, 750.0); shown.touch(TOUCH_MOVE, 180.0, 500.0); shown.touch(TOUCH_UP, 180.0, 750.0) }, "the finger left it");
    assert!({ shown.touch(TOUCH_DOWN, 180.0, 750.0); shown.touch(TOUCH_UP, 182.0, 752.0) });
    let mut cv = Canvas::new(crate::W, crate::H);
    shown.draw(&mut cv, &f);
    assert_eq!(cv.get(super::super::px(180.0), super::super::px(800.0 - 8.0 - h + 4.0)) & 255, 0x17, "in the tones of the dark");
    let n = (0..200).take_while(|_| shown.step(None, 0.016)).count();
    assert!((5..120).contains(&n));
}

#[test]
fn a_field_s_hint_and_what_is_written_begin_at_one_place_and_end_before_the_cross() {
    let (mut cv, f, _look) = page();
    for sign in ["search", ""] {
        let left = st::EDGE + written(sign);
        cv.fill(cv.bounds(), st::GROUND);
        field(&mut cv, &f, [st::EDGE, 100.0, W], sign, "House", "", Writes::NO);
        let hint = inked(&cv, [left - 4.0, 104.0, 200.0, 48.0], 180);
        cv.fill(cv.bounds(), st::GROUND);
        field(&mut cv, &f, [st::EDGE, 100.0, W], sign, "Search", "House", Writes::NO);
        let typed = inked(&cv, [left - 4.0, 104.0, 200.0, 48.0], 180);
        assert!((hint[0] - typed[0]).abs() <= 0.5 && (hint[1] - typed[1]).abs() <= 0.5, "{hint:?} {typed:?}");
    }
    field(&mut cv, &f, [st::EDGE, 100.0, W], "search", "Search", "House", Writes::NO);
    let sign = inked(&cv, [st::EDGE, 104.0, SIGN_IN + SIGN, 48.0], 180);
    assert!((sign[0] - st::EDGE - SIGN_IN).abs() <= 3.5 && ((sign[1] + sign[3]) / 2.0 - 128.0).abs() <= 1.0, "{sign:?}");
    assert!(clears(st::EDGE, W, RIGHT - 20.0) && !clears(st::EDGE, W, 200.0));
}
