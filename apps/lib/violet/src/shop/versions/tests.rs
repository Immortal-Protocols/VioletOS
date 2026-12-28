use super::*;
use crate::{faceplate::look, shop::page::Pen};
use std::collections::HashMap;

type P = Page<Act, ()>;
/// The page stands at its beginning, and has all of the glass.
const TOP: [f32; 2] = [0.0, 800.0];

fn held() -> impl Drop {
    let held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
    held
}
fn draw(page: &P, off: f32, dark: bool) -> Canvas {
    let (f, none) = (Typography::load(), HashMap::new());
    let pen = Pen { f: &f, pics: &none, t: 9.0, still: true, lit: 0.0, tone: &|_| 0.0, pressed: &|_| Default::default(), star: None, ask: "", face: &|_, _, _, _| {}, own: &|_, _: &(), _, _, _| {}, moves: &|_| false };
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.in_the_dark(dark);
    pen.page(&mut cv, page, off, Act::Back, (&[], 0.0));
    cv
}
fn past() -> Versions {
    let version = |name: &str, day: &str, got: &str, news: &str, key: &'static str| Version { name: name.into(), day: day.into(), got: got.into(), news: news.into(), key, here: key.is_empty() };
    Versions {
        app: "Sunslip".into(),
        all: Some(("1,204".into(), "downloads".into())),
        rows: vec![
            version("Version 1.2", "20 December", "803", "The glider leans into its turns, and its shadow runs along under it.", ""),
            version("Version 1.1", "11 December", "221", "It begins slower, so that one has learned it after one flight.", "Go back to this"),
            version("Version 1.0", "2 December", "180", "", "Go back to this"),
            Version { name: "Version 0.9".into(), day: "1 December".into(), got: "0".into(), ..Version::default() },
        ],
        notes: Vec::new(),
    }
}
fn of(it: &Versions, open: &Opens) -> P {
    page(&Typography::load(), it, open, &|act| act)
}
fn tops(page: &P) -> Vec<(f32, f32)> {
    page.put.iter().filter(|q| matches!(q.el, El::Version(_))).map(|q| (q.y, q.h)).collect()
}

/// The newest is open from the start, for it says what is new; another one opens where it is touched, and that one closes. One is open at a time, touched again it closes, and one that
/// has nothing to say cannot be touched.
#[test]
fn one_version_is_open_at_a_time() {
    let _held = held();
    let (f, it, mut open, now) = (Typography::load(), past(), Opens::default(), crate::frame::time());
    assert_eq!((open.on(&it.rows), tops(&of(&it, &open))), (Some("Version 1.2"), vec![(232.0, 128.0), (364.0, 80.0), (448.0, 80.0), (532.0, 80.0)]));
    open.touch(&f, &it, 1, TOP, now, true);
    assert_eq!((open.on(&it.rows), tops(&of(&it, &open))), (Some("Version 1.1"), vec![(232.0, 80.0), (316.0, 184.0), (504.0, 80.0), (588.0, 80.0)]));
    let page = of(&it, &open);
    // (its key stands on the column of the words, and a finger gets 52 there)
    let key = page.put.iter().find(|q| matches!(q.el, El::Bring(_))).map(|q| (q.x, q.y, q.h)).unwrap();
    assert_eq!((key, [440.0, 460.0, 485.0].map(|y| page.hit(90.0, y - 5.0, 0.0, Act::Back).map(|h| h.0))), ((32.0, 440.0, 40.0), [Some(Act::Take(1)); 3]));
    assert_eq!([250.0, 330.0, 520.0, 600.0].map(|y| page.hit(180.0, y, 0.0, Act::Back).map(|h| h.0)), [Some(Act::Row(0)), Some(Act::Row(1)), Some(Act::Row(2)), None]);
    open.touch(&f, &it, 3, TOP, now, true);
    assert_eq!(open.on(&it.rows), Some("Version 1.1"), "it says nothing: nothing happens");
    open.touch(&f, &it, 1, TOP, now, true);
    assert_eq!((open.on(&it.rows), tops(&of(&it, &open))[3]), (None, (484.0, 80.0)));
    // nobody knows any downloads: no figure, and one that says nothing new is not open
    let few = Versions { all: None, rows: it.rows[2..].to_vec(), ..it.clone() };
    assert_eq!((Opens::default().on(&few.rows), tops(&of(&few, &Opens::default()))[0]), (None, (112.0, 80.0)));
}

/// (The owner, 27 December: "before settling, icons and text shift position by a few pixels".) A row that opens while another closes, picture by picture: each row under them is the same
/// picture moved by whole pixels, one way and evenly; the words in the one that opens are on their pixels from the first picture they are seen in; and the last picture is the one at rest.
#[test]
fn nothing_jumps_when_a_version_opens() {
    let _held = held();
    let (f, it, mut open, begin) = (Typography::load(), past(), Opens::default(), crate::frame::time());
    let rest = draw(&of(&it, &open), 0.0, false);
    let last_row = |page: &P| tops(page)[3].0;
    open.touch(&f, &it, 1, TOP, begin, false);
    let (mut at, mut steps, mut n) = (last_row(&of(&it, &open)), Vec::new(), 0u64);
    let foot = |y: f32| st::rect(8.0, y, 344.0, 80.0);
    let was = at;
    let mut last = Canvas::new(crate::W, crate::H);
    let words = |top: f32| st::rect(30.0, top + 66.0, 300.0, 44.0);
    // how it is at rest in the end
    let mut ends = open.clone();
    ends.step(begin + std::time::Duration::from_secs(5));
    let end = draw(&of(&it, &ends), 0.0, false);
    let dark = |cv: &Canvas, r: crate::Rect| -> Vec<(i32, i32)> {
        let deep = |x: i32, y: i32| (st::TILE & 255) as i32 - (cv.get(x, y) & 255) as i32;
        let all: Vec<_> = (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).collect();
        let most = all.iter().map(|(x, y)| deep(*x, *y)).max().unwrap();
        all.into_iter().filter(|(x, y)| deep(*x, *y) * 3 > most * 2).collect()
    };
    loop {
        n += 1;
        let moves = open.step(begin + std::time::Duration::from_micros(16_667 * n)).is_some();
        let page = of(&it, &open);
        let (cv, y) = (draw(&page, 0.0, false), last_row(&page));
        let by = ((y - was) * 2.0).round() as i32;
        assert_eq!(crate::still::differs(&rest, foot(was), &cv, (0, by)), None, "picture {n}: the row under it is another picture");
        steps.push(y - at);
        // (hardly out of focus any more: the words are on the pixels they end on)
        if open.way() > 0.93 {
            let top = tops(&page)[1].0;
            let (now, then) = (dark(&cv, words(top)), dark(&end, words(tops(&of(&it, &ends))[1].0)));
            let mid = |all: &[(i32, i32)]| (all.iter().map(|p| p.0).sum::<i32>() as f32 / all.len() as f32, all.iter().map(|p| p.1).sum::<i32>() as f32 / all.len() as f32);
            let ((ax, ay), (bx, by)) = (mid(&now), mid(&then));
            let moved = (tops(&of(&it, &ends))[1].0 - top) * 2.0;
            assert!((ax - bx).abs() < 0.6 && (ay + moved - by).abs() < 0.6, "picture {n}: the words are beside their place: {ax} {ay} for {bx} {by}");
        }
        at = y;
        if !moves || !open.moving() {
            last.copy_rows(&cv, 0, crate::H as i32);
            break;
        }
        assert!(n < 60, "it comes to rest");
    }
    assert!((18..45).contains(&n) && steps.iter().all(|s| *s >= 0.0) && steps.windows(2).all(|w| (w[1] - w[0]).abs() < 4.0), "{n}: {steps:?}");
    assert!(steps.iter().rev().take(3).all(|s| *s <= 0.5), "it gets there softly: {steps:?}");
    assert!(last.px[..] == end.px[..], "the last picture of the way is the one at rest");
}

/// A row far down opens, and the page goes along with it so far that all of it is to be seen: up, never back, and there as the row is. One that is in sight already moves nothing, a finger that comes takes the
/// page away from it, and whoever wants nothing to move is there at once.
#[test]
fn a_version_that_opens_is_to_be_seen() {
    let _held = held();
    let f = Typography::load();
    let mut it = past();
    it.rows.extend((0..9).map(|n| Version { name: format!("Version 0.{n}"), day: "1 November".into(), key: "Go back to this", news: "Something else.".into(), ..Version::default() }));
    let now = crate::frame::time();
    let after = |ms: u64| now + std::time::Duration::from_millis(ms);
    let mut open = Opens::default();
    assert_eq!((open.touch(&f, &it, 1, TOP, now, false), open.step(after(50))), (None, Some(None)), "it is in sight");
    open = Opens::default();
    assert_eq!(open.touch(&f, &it, 7, [60.0, 800.0], now, false), None);
    let (mut was, mut n) = (60.0, 0);
    while let Some(at) = open.step(after(16 * n)) {
        let at = at.expect("the page goes along");
        assert!(at >= was && at - was < 40.0, "{was} {at}");
        (was, n) = (at, n + 1);
    }
    let (y, h) = tops(&of(&it, &open))[7];
    assert_eq!((y + h - was, open.on(&it.rows)), (772.0, Some("Version 0.3")), "all of it, and a little under it");
    // from far down: never under the head
    assert_eq!(open.sees(&f, &it, 900.0, 800.0), (y - p::BELOW).min(of(&it, &open).max()));
    open = Opens::default();
    open.touch(&f, &it, 7, [60.0, 800.0], now, false);
    open.step(after(32));
    open.lets_go();
    assert_eq!(open.step(after(64)), Some(None));
    assert_eq!(Opens::default().touch(&f, &it, 7, [60.0, 800.0], now, true), Some(was));
}

/// VERSIONS_SHOTS=DIR writes what the page looks like, and a row that opens picture by picture.
#[test]
fn preview() {
    let Ok(dir) = std::env::var("VERSIONS_SHOTS") else { return };
    let _held = held();
    let save = |name: &str, cv: &Canvas| {
        let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
        out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/versions-{name}.ppm"), out).unwrap();
    };
    let (f, it) = (Typography::load(), past());
    for dark in [false, true] {
        let tail = if dark { "-dark" } else { "" };
        let mut open = Opens::default();
        save(&format!("first{tail}"), &draw(&of(&it, &open), 0.0, dark));
        open.touch(&f, &it, 1, TOP, crate::frame::time(), true);
        save(&format!("other{tail}"), &draw(&of(&it, &open), 0.0, dark));
    }
    let (mut open, begin) = (Opens::default(), crate::frame::time());
    open.touch(&f, &it, 1, TOP, begin, false);
    for n in 0..36u64 {
        open.step(begin + std::time::Duration::from_micros(16_667 * n));
        save(&format!("film-{n:02}"), &draw(&of(&it, &open), 0.0, false));
    }
}
