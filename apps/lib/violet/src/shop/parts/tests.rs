use super::*;

#[test]
fn no_word_stands_alone_in_a_paragraphs_last_line() {
    let _look = fp::look::hold_worn();
    fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
    let f = Typography::load();
    let text = "Fly low and fast over the red sand. One finger steers, and what you brush past makes you faster.";
    let lines = pretty(&f, text, 304.0);
    assert_eq!(lines.last().map(String::as_str), Some("you faster."), "{lines:?}");
    assert_eq!(lines.join(" "), text);
    // one line, cut where a word ends; a single word too long for it is cut anywhere
    let line = |w: f32| short(&f, "Plan the day, check in  and out", w);
    assert_eq!((line(400.0).as_str(), line(145.0).as_str(), line(96.0).as_str()), ("Plan the day, check in and out", "Plan the day, check…", "Plan the day…"));
    let word = short(&f, "Donaudampfschifffahrt", 60.0);
    assert!(word.ends_with('…') && word.starts_with("Don") && f.width(body(), &word) <= 60.0, "{word}");
    assert!(lines.iter().all(|l| f.width(body(), l) <= 304.0));
    assert_eq!(pretty(&f, "Snow", 304.0), ["Snow"]);
    assert_eq!(pretty(&f, "", 304.0), [""]);
}

/// The sign of a key that gives in under a finger keeps its middle: at every size it is as far to the left as to the right, and as far up as down.
#[test]
fn a_sign_gives_in_about_its_middle() {
    let at = |cv: &Canvas, x: i32, y: i32| (cv.get(x, y) & 255) as i32;
    for quarter in 72..=88 {
        let side = quarter as f32 / 4.0;
        let mut cv = Canvas::new(160, 160);
        cv.px.fill(0xFFFFFFFF);
        icon_about(&mut cv, "plus", [40.0, 40.0], side, 1.6, INK);
        let off = (0..160).flat_map(|y| (0..160).map(move |x| (x, y))).map(|(x, y)| (at(&cv, x, y) - at(&cv, 159 - x, y)).abs().max((at(&cv, x, y) - at(&cv, x, 159 - y)).abs())).max().unwrap();
        assert!(off <= 1 && at(&cv, 79, 79) < 40, "{side}: {off}");
    }
    // at rest it is what it always was
    let (mut a, mut b) = (Canvas::new(160, 160), Canvas::new(160, 160));
    icon(&mut a, "undo", 30.0, 30.0, 20.0, 1.6, INK);
    icon_about(&mut b, "undo", [40.0, 40.0], 20.0, 1.6, INK);
    assert!(a.px[..] == b.px[..]);
}

/// Where in a picture something else than `ground` is: its left, top, right and bottom, on the screen (points).
fn inked(cv: &Canvas, r: Rect, ground: Color) -> [f32; 4] {
    lit(cv, r, ground, 127)
}
/// The same for whatever differs from the ground by more than `least`.
fn lit(cv: &Canvas, r: Rect, ground: Color, least: u32) -> [f32; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (r.x1, r.y1, r.x0, r.y0);
    for y in r.y0..r.y1 {
        for x in r.x0..r.x1 {
            // (half of it or more: where its edge is)
            if (cv.get(x, y) & 255).abs_diff(ground & 255) > least {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    [x0, y0, x1, y1].map(|v| v as f32 / SCALE)
}

/// (the owner, 25 December: "spacing of ring and mod text doesn't feel right and it should say mod with violet"; 28 December, of "Make a new app" and "Add a setting": "why so bad padding between the ring and text") In the
/// picture: from the ring, as one sees it, to the word it is as far as from any other sign of a key to its word; both together stand in the middle of the key; and the ring stands on the middle of its height, as every sign does.
/// `RING_KEYS=DIR` writes the keys.
#[test]
fn the_ring_and_its_words_stand_together_in_the_middle_of_a_key() {
    let _look = fp::look::hold_worn();
    let f = Typography::load();
    let all = [Says::violet("Make a new app"), Says::violet("Add a setting"), Says::violet("Build with Violet"), Says::violet("Mod with Violet"), Says::icon("New note", "plus"), Says::icon("Install", "get"), Says::icon("Restart", "check")];
    let mut cv = Canvas::new(crate::W, 160 * all.len());
    let mut apart = Vec::new();
    for (n, says) in all.iter().enumerate() {
        for (x, w) in [(88.0f32, 264.0f32), (8.0, 344.0)] {
            let y = 8.0 + 80.0 * n as f32;
            let at = [x, y, w];
            let (left, ahead) = begins(&f, at, says);
            cv.fill(st::rect(0.0, y - 8.0, 360.0, 80.0), 0xFFFF_FFFF);
            // (its dust goes round: how much there is in each column and row over some turns)
            let area = st::rect(left - 4.0, y + 8.0, ahead + 1.0, 46.0);
            let (mut columns, mut rows) = (vec![0u32; area.width() as usize], vec![0u32; area.height() as usize]);
            for turn in 0..24 {
                key(&mut cv, &f, at, st::FOOT_CORNER, says, Look::DARK, Pressed::default(), turn as f64 * 0.7);
                for py in area.y0..area.y1 {
                    for px in area.x0..area.x1 {
                        let light = cv.get(px, py) & 255;
                        columns[(px - area.x0) as usize] += light;
                        rows[(py - area.y0) as usize] += light;
                    }
                }
            }
            // (where a side of it is seen: what is a tenth as strong as its strongest there, and not the last grain that strays)
            let ends = |of: &[u32], from: i32| {
                let most = *of.iter().max().unwrap();
                let seen = |v: &u32| *v * 10 > most;
                ((from + of.iter().position(seen).unwrap() as i32) as f32 / SCALE, (from + of.iter().rposition(seen).unwrap() as i32 + 1) as f32 / SCALE)
            };
            let (across, down) = (ends(&columns, area.x0), ends(&rows, area.y0));
            let words = inked(&cv, st::rect(left + ahead - 1.0, y + 6.0, f.width(key_style(), &says.word) + 4.0, 50.0), st::KEY);
            let (gap, before, after) = (words[0] - across.1, across.0 - x, x + w - words[2]);
            eprintln!("{:<18} sign {:.1} by {:.1}, {gap:.1} to the word, {before:.1} before and {after:.1} after both, middle {:.2} of {:.2}", says.word, across.1 - across.0, down.1 - down.0, (down.0 + down.1) / 2.0 - y, st::KEY_H / 2.0);
            apart.push(gap);
            if says.ring {
                assert!((across.1 - across.0 - ring::KEY_WIDE).abs() <= 1.5 && (down.1 - down.0 - ring::KEY_WIDE).abs() <= 1.5, "as wide as it is counted: {across:?} {down:?}");
                assert!((before - after).abs() <= 1.5, "{}: both in its middle: {before} and {after}", says.word);
                assert!(((down.0 + down.1) / 2.0 - y - st::KEY_H / 2.0).abs() <= 0.5, "on the middle of the key: {down:?}");
            }
        }
    }
    let (least, most) = apart.iter().fold((f32::MAX, 0f32), |e, g| (e.0.min(*g), e.1.max(*g)));
    assert!(most - least <= 1.5, "the same from every sign to its word: {apart:?}");
    if let Ok(dir) = std::env::var("RING_KEYS") {
        let mut out = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
        out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/keys.ppm"), out).unwrap();
    }
}

/// (the owner, 25 December: the star "is not filling perfectly but has edged lines on its filled out design")
#[test]
fn a_star_that_is_given_is_one_shape_and_fills_from_its_middle() {
    let page = |full: f32, size: f32| {
        let mut cv = Canvas::new(200, 200);
        cv.fill(cv.bounds(), st::TILE);
        star(&mut cv, 50.0, 50.0, 26.0, full, size, 0.0, true);
        cv
    };
    let ink = |cv: &Canvas, x: i32, y: i32| (st::TILE & 255) as i32 - (cv.get(x, y) & 255) as i32;
    let most = (st::TILE & 255) as i32 - (MARK & 255) as i32;
    let (line, full) = (page(0.0, 1.0), page(1.0, 1.0));
    // seen from outside, both have the same edge: from each side the first dots that are not the page are the same ones
    for n in 60..140 {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let first = |cv: &Canvas| {
                let at = |i: i32| match (dx, dy) { (1, _) => (i, n), (-1, _) => (199 - i, n), (_, 1) => (n, i), _ => (n, 199 - i) };
                (0..200).map(|i| { let (x, y) = at(i); (i, ink(cv, x, y)) }).find(|p| p.1 > 0)
            };
            let (a, b) = (first(&line), first(&full));
            assert!(a.map(|p| p.0) == b.map(|p| p.0) && a.zip(b).is_none_or(|(a, b)| (a.1 - b.1).abs() < 40), "{n} {dx} {dy}: {a:?} {b:?}");
        }
    }
    // full it has nothing lighter in it: along each row all between its edges is ink
    for y in 60..140 {
        let row: Vec<i32> = (0..200).map(|x| ink(&full, x, y)).collect();
        let solid: Vec<usize> = (0..200).filter(|x| row[*x] >= most - 1).collect();
        if let (Some(a), Some(b)) = (solid.first(), solid.last()) {
            // (between two of its points the page is seen: there it goes all the way down to it, and never stops half way)
            let holes = (*a..=*b).filter(|x| row[*x] > 0 && row[*x] < most - 1).count();
            assert!(holes <= 8, "row {y}: {holes} dots half filled in it");
        }
    }
    // on the way: its middle is ink, round that the page, then its line
    let half = page(0.5, 1.0);
    assert!(ink(&half, 100, 101) >= most - 1 && (50..150).any(|y| ink(&half, 100, y) == 0), "it fills from its middle");
    let sum = |cv: &Canvas| (0..200 * 200).map(|i| ink(cv, i % 200, i / 200) as i64).sum::<i64>();
    let way: Vec<i64> = (0..=20).map(|i| sum(&page(i as f32 / 20.0, 1.0))).collect();
    assert!(way.windows(2).all(|w| w[1] as f64 >= w[0] as f64 * 0.995), "and only gets fuller: {way:?}");
    assert!(sum(&page(1.0, 1.05)) > way[20] && sum(&page(1.0, 0.8)) < way[20], "larger and smaller as it swings");
}

#[test]
fn a_finger_finds_the_keys_of_a_pop_up_and_what_is_beside_it() {
    // Go back to this?: four lines, two keys
    assert_eq!(pop_height(4, 2), 296.0);
    assert_eq!(pop_at(180.0, 495.0, 4, &[1, 1]), Err(()), "over it");
    assert_eq!(pop_at(180.0, 795.0, 4, &[1, 1]), Err(()), "under it");
    assert_eq!(pop_at(180.0, 520.0, 4, &[1, 1]), Ok(None), "its words");
    assert_eq!((pop_at(180.0, 660.0, 4, &[1, 1]), pop_at(180.0, 780.0, 4, &[1, 1])), (Ok(Some(0)), Ok(Some(1))));
    // two in a row
    assert_eq!([40.0, 300.0].map(|x| pop_at(x, 600.0, 1, &[2, 2, 1])), [Ok(Some(0)), Ok(Some(1))]);
    assert_eq!([40.0, 300.0].map(|x| pop_at(x, 780.0, 1, &[2, 2, 1])), [Ok(Some(4)), Ok(Some(4))]);
    // and each is where it is said to be
    for n in 0..5 {
        let [x, y, w, h] = pop_place(&[2, 2, 1], n).unwrap();
        assert!([(x + 2.0, y + 2.0), (x + w - 2.0, y + h - 2.0)].iter().all(|(x, y)| pop_at(*x, *y, 1, &[2, 2, 1]) == Ok(Some(n))), "{n}");
    }
    assert_eq!(pop_place(&[2, 2, 1], 5), None);
}

#[test]
fn a_bar_has_nothing_round_it_and_its_words_turn_with_the_white() {
    let f = Typography::load();
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), 0xFF3366CC);
    bar(&mut cv, &f, 72.0, 732.0, 276.0, &["Games", "Tools", "Media", "Other"], 1.0);
    let px = |x: f32, y: f32| cv.px[(y * SCALE) as usize * crate::W + (x * SCALE) as usize];
    assert_eq!((px(71.0, 760.0), px(349.0, 760.0), px(200.0, 731.0), px(200.0, 789.0)), (0xFF3366CC, 0xFF3366CC, 0xFF3366CC, 0xFF3366CC), "the page goes up to it");
    assert_eq!((px(110.0, 740.0), px(176.0, 740.0), px(243.0, 740.0)), (st::TILE, st::GROUND, st::TILE), "four cells of 67, the second is white");
    assert_eq!((faint(INK, 0.0), faint(INK, 0.5), faint(INK, 2.0)), (None, Some(0x8000_0000), Some(INK)));
}

#[test]
fn the_bar_follows_the_finger_and_stops_at_its_ends() {
    let at = |x: f32| thumb_at(TX, TW, 5, x);
    assert_eq!((at(0.0), at(359.0)), (0.0, 4.0));
    assert!((at(180.0) - 2.0).abs() < 1e-4, "{}", at(180.0));
    assert!((at(180.0 + 67.2) - 3.0).abs() < 1e-4, "one kind on, one to one");
}

#[test]
fn a_tree_is_drawn_once_and_its_dots_stand_where_its_lines_are() {
    let s = branches(&[0, 1, 2]);
    let at = |x: f32, y: f32| s.cover[(y * SCALE) as usize * s.w + (x * SCALE) as usize];
    assert_eq!((at(30.0, 32.0), at(48.0, 96.0), at(78.0, 160.0)), (255, 255, 255), "three dots");
    assert_eq!((at(30.0, 60.0), at(48.0, 130.0)), (255, 255), "the trunk, and the branch's own");
    assert_eq!((at(30.0, 130.0), at(10.0, 32.0), at(70.0, 32.0)), (0, 0, 0), "the trunk ends at its last branch");
}
