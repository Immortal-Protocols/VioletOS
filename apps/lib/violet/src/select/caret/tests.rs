use super::*;

/// An application that only draws it has it stand; one that asks for its turns has it go and come, and draws it again only then.
#[test]
fn behind_what_is_written_it_stands_or_goes_and_comes() {
    let _look = fp::look::hold_worn();
    let (f, style) = (Typography::load(), letters(14.0, 20.0));
    let picture = |text: &str| {
        let mut cv = Canvas::new(200, 80);
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        behind(&mut cv, &f, style, text, 20.0, 10.0, 0xFF00_0000);
        let at = (0..cv.px.len()).filter(|i| cv.px[*i] != 0xFFFF_FFFF).map(|i| (i % 200) as i32).fold((i32::MAX, 0), |r, x| (r.0.min(x), r.1.max(x + 1)));
        (at, cv.px.iter().map(|p| 255 - (p & 255)).max().unwrap())
    };
    let end = fp::px(20.0 + f.width(style, "tide") + 1.0);
    assert_eq!((picture("tide"), picture("")), (((end - 2, end + 2), 255), ((32, 36), 255)));
    std::thread::sleep(Duration::from_millis(620));
    assert_eq!(picture("").1, 255, "nobody asks: it stands");
    behind_turns();
    let (mut seen, end) = (Vec::new(), Instant::now() + Duration::from_millis(1100));
    while Instant::now() < end {
        let (wait, another) = behind_turns();
        if let Some(r) = another {
            assert_eq!((r.x0, r.x1), (32, 36));
            seen.push(picture("").1);
        }
        std::thread::sleep(wait.min(Duration::from_millis(30)));
    }
    assert!(seen.contains(&0) && seen.contains(&255) && (4..80).contains(&seen.len()), "{seen:?}");
    assert_eq!((picture("t").1, behind_turns().1), (255, None), "typed, it is still");
}

const fn letters(size: f32, line: f32) -> Style {
    Style { mono: false, size, line, weight: 400, tracking_em: 0.0, uppercase: false }
}
/// Its rows and columns on a white glass: from, to, and how dark the darkest column is.
fn drawn(style: Style, x: f32, top: f32) -> (Rect, Canvas) {
    let mut cv = Canvas::new(200, 200);
    cv.fill(cv.bounds(), 0xFFFF_FFFF);
    caret(&mut cv, &Typography::load(), style, x, top, 0xFF00_0000, 1.0);
    let on = |x: i32, y: i32| cv.get(x, y) != 0xFFFF_FFFF;
    let all = (0..200).flat_map(|y| (0..200).map(move |x| (x, y))).filter(|p| on(p.0, p.1));
    let r = all.fold(None, |r: Option<Rect>, (x, y)| Some(r.map_or(Rect::new(x, y, x + 1, y + 1), |r| r.union(Rect::new(x, y, x + 1, y + 1))))).unwrap();
    (r, cv)
}

#[test]
fn it_is_two_wide_and_two_higher_than_the_letters() {
    for (size, line, high) in [(16.0, 24.0, 21.0), (14.0, 20.0, 18.5), (17.0, 22.0, 22.0), (20.0, 26.0, 26.0), (28.0, 34.0, 35.5), (15.0, 20.0, 20.0)] {
        let (r, _) = drawn(letters(size, line), 40.0, 20.0);
        assert_eq!((r.width() as f32 / SCALE, r.height() as f32 / SCALE), (WIDE, high), "{size}/{line}");
        assert!((r.height() as f32 / SCALE - (BOX * size + MORE)).abs() <= 0.25);
    }
}

#[test]
fn it_stands_as_far_over_a_capital_as_under_it() {
    let f = Typography::load();
    for (size, line) in [(16.0, 24.0), (14.0, 20.0), (17.0, 22.0), (15.0, 20.0), (28.0, 34.0)] {
        for top in [20.0, 20.5, 33.5] {
            let mut cv = Canvas::new(200, 200);
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            f.label(&mut cv, letters(size, line), "H", 10.0, top, 0xFF00_0000);
            let dark = |y: &i32| (0..200).any(|x| cv.get(x, *y) & 255 < 128);
            let (over, under) = ((0..200).find(dark).unwrap(), (0..200).rev().find(dark).unwrap() + 1);
            let (r, _) = drawn(letters(size, line), 40.0, top);
            let (above, below) = (over - r.y0, r.y1 - under);
            assert!((above - below).abs() <= 1 && above >= 6, "{size} at {top}: {above} over it, {below} under it");
        }
    }
}

#[test]
fn wherever_the_words_end_it_lies_on_whole_pixels_with_round_ends() {
    let whole = drawn(letters(16.0, 24.0), 40.0, 20.0);
    for x in [40.1, 40.24, 40.26, 40.4, 40.7, 40.99] {
        let (r, cv) = drawn(letters(16.0, 24.0), x, 20.0);
        assert_eq!((r.width(), r.y0, r.y1), (4, whole.0.y0, whole.0.y1), "{x}");
        assert_eq!((r.x0 + r.x1) / 2, fp::px(x), "its middle stands where the letter ends");
        for y in r.y0 + 2..r.y1 - 2 {
            assert!((r.x0..r.x1).all(|x| cv.get(x, y) & 0xff_ffff == 0), "no pixel of it is half there");
        }
        // round: the corners are lighter than the middle of the same row, and both sides are the same
        let row = |y: i32| [0, 1, 2, 3].map(|n| 255 - (cv.get(r.x0 + n, y) & 255) as i32);
        let end = row(r.y0);
        assert!(end[0] < 128 && end[1] > 200 && end[0] == end[3] && end[1] == end[2] && end == row(r.y1 - 1), "{end:?}");
    }
}

#[test]
fn it_touches_no_letter_where_there_is_room_beside_it() {
    assert_eq!([clear(Some('n'), None), clear(Some('n'), Some(' ')), clear(Some(' '), Some('b')), clear(None, Some('b'))], [1.0, 1.0, -1.0, -1.0]);
    assert_eq!([clear(Some('a'), Some('b')), clear(Some(' '), None), clear(None, None)], [0.0; 3]);
    // behind a letter with a stem at its end and before one that begins with one, the ground is seen between the two
    let (f, style) = (Typography::load(), letters(16.0, 24.0));
    for (text, at) in [("tin", 3), ("tin box", 3), ("tin box", 4)] {
        let mut cv = Canvas::new(200, 80);
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        f.label(&mut cv, style, text, 10.0, 6.0, 0xFF00_0000);
        let x = 10.0 + f.width(style, &text[..at]) + clear(text[..at].chars().last(), text[at..].chars().next());
        let r = caret_box(&cv, &f, style, x, 6.0);
        // (a row in the middle of the small letters)
        let y = (r.y0 + r.y1) / 2;
        let light = |x: i32| cv.get(x, y) & 255 > 230;
        assert!(light(r.x0 - 1) && light(r.x1) && (r.x0..r.x1).all(light), "{text:?} at {at}");
    }
}

#[test]
fn it_is_still_for_half_a_second_and_then_goes_and_comes_once_a_second() {
    let _look = fp::look::hold_worn();
    let at = |ms: u32| (breath(ms as f32 / 1000.0) * 100.0).round() as i32;
    assert_eq!([0, 499, 575, 650, 849, 925, 1000, 1499, 1575].map(at), [100, 100, 50, 0, 0, 50, 100, 100, 50]);
    // it asks for no picture while there is no other one
    assert!(changes(0.1).unwrap() > Duration::from_millis(390) && changes(0.7).unwrap() > Duration::from_millis(140));
    assert!([0.55, 0.9].iter().all(|t| changes(*t).unwrap() < Duration::from_millis(20)));
    // and never makes a step: softly is so much a frame at most
    for ms in 0..3000u32 {
        assert!((breath((ms + 16) as f32 / 1000.0) - breath(ms as f32 / 1000.0)).abs() < 0.12, "at {ms}");
    }
}

#[test]
fn typed_it_is_there_at_once_moved_it_glides_to_what_is_near() {
    let _look = fp::look::hold_worn();
    let t0 = Instant::now();
    let ms = |n: u64| t0 + Duration::from_millis(n);
    let mut c = Caret::default();
    c.stands(40.0, 0, ms(0));
    assert_eq!((c.x(), c.moving()), (40.0, false), "the first time it is there");
    c.stands(48.5, 0, ms(200));
    assert_eq!((c.x(), c.there(ms(690)), c.there(ms(860))), (48.5, 1.0, 0.0), "and still from then on");
    // to the beginning of the word before it: on its way at once, there after 80 ms and a little, never beyond it
    c.goes(10.0, 0, ms(1000));
    let mut way = vec![c.x()];
    for n in 1..=9 {
        c.step(ms(1000 + 16 * n));
        way.push(c.x());
    }
    assert!(way.windows(2).all(|w| w[1] <= w[0]) && way[1] < 44.0 && way[5] < 11.5 && way[9] == 10.0, "{way:?}");
    assert!(!c.moving() && c.there(ms(1160)) == 1.0);
    // far away, or in another line, it does not travel
    c.goes(200.0, 0, ms(2000));
    assert_eq!((c.x(), c.moving()), (200.0, false));
    c.goes(190.0, 1, ms(2100));
    assert_eq!((c.x(), c.line(), c.moving()), (190.0, 1, false));
    // asked again for where it is it goes on being still
    c.goes(190.0, 1, ms(2700));
    assert!(c.there(ms(2700)) < 0.5);
}
