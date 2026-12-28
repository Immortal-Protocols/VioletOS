use super::*;
use crate::sheet::{End, Row, Sign, FOOT};
use fp::look;
use std::time::Duration;

fn studio(calm: bool) {
    look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("appearance", "light")]));
    look::set("reduce", if calm { "on" } else { "off" });
}
/// Rows that may be there or not, each in its group: a name with a `/` before it begins one.
fn page(f: &Typography, rows: &[&'static str]) -> Sheet<u8> {
    let pieces = rows.iter().map(|name| match name.strip_prefix('/') {
        Some(group) => Piece::label(group),
        None => Piece::Row(Row::new(*name).key(*name).end(End::Switch(false)).act(4)),
    });
    Sheet::lay(f, "Page", pieces.collect(), FOOT)
}
/// A page as somebody sees it who has just come to it.
fn fresh(f: &Typography, sheet: &Sheet<u8>) -> Canvas {
    let mut cv = Canvas::new(violet::W, violet::H);
    Leaf::new(true).draw(&mut cv, f, sheet, 0.0);
    cv
}
/// Pictures sixty times a second, on a clock of their own, until nothing moves; at the most `most`. Each as the glass has it.
struct Film<'a> {
    leaf: Leaf,
    cv: Canvas,
    f: &'a Typography,
    now: Instant,
}
impl<'a> Film<'a> {
    fn new(f: &'a Typography, sheet: &Sheet<u8>) -> Self {
        let mut film = Film { leaf: Leaf::new(true), cv: Canvas::new(violet::W, violet::H), f, now: Instant::now() };
        film.next(sheet);
        film
    }
    fn next(&mut self, sheet: &Sheet<u8>) {
        violet::frame::stands_at(Some(self.now));
        self.leaf.tick(sheet);
        self.leaf.draw(&mut self.cv, self.f, sheet, 0.0);
        self.now += Duration::from_micros(16_667);
    }
    /// What `each` sees in every picture on the way to `sheet`.
    fn to<R>(&mut self, sheet: &Sheet<u8>, mut each: impl FnMut(&Film) -> R) -> Vec<R> {
        let mut out = Vec::new();
        for _ in 0..90 {
            self.next(sheet);
            out.push(each(self));
            if !self.leaf.moving() {
                return out;
            }
        }
        panic!("it never rests");
    }
}
impl Drop for Film<'_> {
    fn drop(&mut self) {
        violet::frame::stands_at(None);
    }
}
fn tag(sheet: &Sheet<u8>, name: &str) -> u64 {
    sheet.put.iter().find(|q| matches!(&q.piece, Piece::Row(r) if r.name == name)).expect("it is on the page").tag
}
fn far(a: &Canvas, b: &Canvas) -> u32 {
    a.px.iter().zip(b.px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255)).max().unwrap()
}

/// Whatever comes, goes or goes past others: each of those that stay sets off softly, never turns, never stands still on its way and never steps; the last picture on the way is the one at rest,
/// and that is the page as somebody finds it who comes to it now.
#[test]
fn nothing_jumps_as_it_comes_to_rest() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let ways: [(&str, &[&str], &[&str]); 6] = [
        ("one goes", &["/One", "A", "B", "C", "/Two", "D"], &["/One", "A", "C", "/Two", "D"]),
        ("one comes", &["/One", "A", "C", "/Two", "D"], &["/One", "A", "B", "C", "/Two", "D"]),
        ("one goes up past others", &["Wi-Fi", "/Connected", "Lab", "/Networks", "Home", "Guest", "Studio"], &["Wi-Fi", "/Connected", "Studio", "/Networks", "Lab", "Home", "Guest"]),
        ("a group comes with it", &["Wi-Fi", "/Networks", "Home", "Guest", "Studio"], &["Wi-Fi", "/Connected", "Guest", "/Networks", "Home", "Studio"]),
        ("all but one go", &["Wi-Fi", "/Networks", "Home", "Guest"], &["Wi-Fi"]),
        ("and all come", &["Wi-Fi"], &["Wi-Fi", "/Networks", "Home", "Guest"]),
    ];
    for (name, was, is) in ways {
        let (from, to) = (page(&f, was), page(&f, is));
        let stay: Vec<&str> = is.iter().copied().filter(|n| !n.starts_with('/') && was.contains(n)).collect();
        let mut film = Film::new(&f, &from);
        let start: Vec<f32> = stay.iter().map(|n| film.leaf.place(tag(&from, n)).unwrap().0).collect();
        let (mut last, mut rests) = (None, None);
        let seen = film.to(&to, |film| {
            last = rests.replace(film.cv.px.to_vec());
            stay.iter().map(|n| film.leaf.place(tag(&to, n)).unwrap().0).collect::<Vec<f32>>()
        });
        for (k, n) in stay.iter().enumerate() {
            let end = to.put.iter().find(|q| q.tag == tag(&to, n)).unwrap().y;
            let way: Vec<f32> = std::iter::once(start[k]).chain(seen.iter().map(|s| s[k])).collect();
            assert_eq!(*way.last().unwrap(), end, "{name}, {n}: it is where the page has it");
            let steps: Vec<f32> = way.windows(2).map(|w| (w[1] - w[0]) * (end - start[k]).signum()).collect();
            if end == start[k] {
                assert!(steps.iter().all(|s| *s == 0.0), "{name}, {n}: it stands");
                continue;
            }
            assert!(steps.iter().all(|s| *s > -0.001), "{name}, {n}: it never turns: {steps:?}");
            // (from one picture to the next its step gets longer or shorter by a little, and it is a small one that ends it)
            let whole = (end - start[k]).abs();
            assert!(steps.windows(2).all(|w| (w[1] - w[0]).abs() <= whole * 0.045), "{name}, {n}: it never steps: {steps:?}");
            let stops = steps.iter().rposition(|s| *s > 0.0).unwrap();
            assert!(steps[..stops].iter().skip(1).all(|s| *s > 0.0) && steps[stops] < 0.12, "{name}, {n}: it never stands still on its way, and comes to rest: {steps:?}");
        }
        let (last, rests) = (last.unwrap(), rests.unwrap());
        let step = last.iter().zip(&rests).map(|(a, b)| (a & 255).abs_diff(b & 255)).max().unwrap();
        assert!(step <= 12, "{name}: the last picture on the way is the one at rest: {step}");
        assert_eq!(far(&film.cv, &fresh(&f, &to)), 0, "{name}: and that is a page that was always so");
    }
    look::wear(look::Settings::default());
}

/// Caught on its way it turns where it is, with the speed it has.
#[test]
fn what_is_on_its_way_can_be_sent_back() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let (three, two) = (page(&f, &["A", "B", "C"]), page(&f, &["A", "C"]));
    let mut film = Film::new(&f, &three);
    let at = |film: &Film| film.leaf.place(tag(&three, "C")).unwrap().0;
    (0..8).for_each(|_| film.next(&two));
    let (here, was) = (at(&film), film.leaf.place(tag(&three, "B")).map(|p| p.1));
    assert!(here < three.put[2].y - 10.0 && here > two.put[1].y + 10.0 && was.is_some_and(|there| there < 0.6), "{here}, {was:?}");
    let before = at(&film);
    film.next(&three);
    assert!((at(&film) - before).abs() < 12.0 && at(&film) < before, "it goes on a little as it went");
    film.to(&three, |_| ());
    assert_eq!(far(&film.cv, &fresh(&f, &three)), 0);
    look::wear(look::Settings::default());
}

/// A row that goes past others lies over them, darker than they are, and all of its words can be read all the way; what comes under it is not seen through it.
#[test]
fn the_one_that_goes_past_others_lies_over_them() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let (from, to) = (page(&f, &["Wi-Fi", "Home", "Guest", "Meadow"]), page(&f, &["Wi-Fi", "Meadow", "Home", "Guest"]));
    let mut film = Film::new(&f, &from);
    let ink = |cv: &Canvas, y: f32| {
        let (x0, x1, y0) = (fp::px(30.0) as usize, fp::px(120.0) as usize, fp::px(y));
        (y0..y0 + fp::px(64.0)).flat_map(|y| (x0..x1).map(move |x| (x, y as usize))).map(|(x, y)| f64::from(255 - (cv.px[y * cv.w + x] & 255))).sum::<f64>()
    };
    let rests = ink(&film.cv, from.put[3].y);
    let mut dark = 0;
    film.to(&to, |film| {
        let y = film.leaf.place(tag(&to, "Meadow")).unwrap().0;
        let ground = film.cv.px[fp::px(y + 32.0) as usize * violet::W + fp::px(200.0) as usize] & 255;
        dark += usize::from(ground < 0xE8);
        // (as much ink as at rest, but for its darker ground)
        let more = f64::from(0xF0 - ground.min(0xF0)) * 180.0 * 128.0;
        assert!((ink(&film.cv, y) - more - rests).abs() < rests * 0.10, "at {y}: {} of {rests}", ink(&film.cv, y) - more);
    });
    assert!(dark > 8, "it is dark on its way: {dark}");
    look::wear(look::Settings::default());
}

/// Other words come where the old ones were, and everything else on the row stands.
#[test]
fn other_words_come_where_the_old_ones_were() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let one = |value: &str| Sheet::<u8>::lay(&f, "Page", vec![Piece::Row(Row::new("Test the connection").key("test").value(value).act(1)), Piece::Row(Row::new("Under it"))], FOOT);
    let (none, says) = (one(""), one("48 Mbps, 22 ms"));
    let mut film = Film::new(&f, &none);
    let start = film.cv.px.to_vec();
    let end = fresh(&f, &says);
    let mut some = 0;
    film.to(&says, |film| {
        for (n, px) in film.cv.px.iter().enumerate() {
            let (a, b, px) = (start[n] & 255, end.px[n] & 255, px & 255);
            assert!(px + 2 >= a.min(b) && px <= a.max(b) + 2, "between what was there and what is");
        }
        some += usize::from(far(&film.cv, &end) > 40);
    });
    assert!((4..20).contains(&some), "it takes a moment: {some}");
    assert_eq!(far(&film.cv, &end), 0);
    look::wear(look::Settings::default());
}

/// For somebody who wants no movement it is all there at once.
#[test]
fn nobody_has_to_see_it_move() {
    let _held = look::hold_worn();
    studio(true);
    let f = Typography::load();
    let (three, two) = (page(&f, &["A", "B", "C"]), page(&f, &["C", "A"]));
    let mut film = Film::new(&f, &three);
    film.next(&two);
    assert!(!film.leaf.moving() && far(&film.cv, &fresh(&f, &two)) == 0);
    look::wear(look::Settings::default());
}

/// A value that is touched is taken along; a light runs through it once, nothing else on the page is another, and it is as it was.
#[test]
fn a_light_runs_through_what_was_copied() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let sheet: Sheet<u8> = Sheet::lay(&f, "Page", vec![Piece::Row(Row::new("Router").value("192.168.1.1").copies(7)), Piece::Row(Row::new("Under it").act(1))], FOOT);
    let mut film = Film::new(&f, &sheet);
    let y = sheet.put[0].y + 30.0;
    violet::frame::stands_at(Some(film.now));
    assert_eq!(film.leaf.touch(&sheet, TOUCH_DOWN, 100.0, y, 1_000), None);
    assert_eq!(film.leaf.touch(&sheet, TOUCH_UP, 100.0, y, 60_000), Some(Did::Act(7)));
    let rests = fresh(&f, &sheet);
    let left = fp::px(328.0 - f.width(s::body(), "192.168.1.1")) as usize - 2;
    let mut darkest = 255;
    let pictures = film.to(&sheet, |film| {
        // (the row itself answers the finger as well: only its words are looked at, against that)
        let lit = (0..violet::W * fp::px(y + 30.0) as usize).filter(|n| (left..660).contains(&(n % violet::W))).map(|n| film.cv.px[n] & 255).min().unwrap();
        darkest = darkest.min(lit);
    });
    assert!(pictures.len() >= 20 && darkest < 0x20, "{} pictures, {darkest:x}", pictures.len());
    assert_eq!(far(&film.cv, &rests), 0);
    look::wear(look::Settings::default());
}

/// A finger that rests on the version holds it; one that moves on, or rests on a row, holds nothing.
#[test]
fn a_finger_that_rests_holds() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let sheet: Sheet<u8> = Sheet::lay(&f, "System", vec![Piece::Figure { value: "Violet 22".into(), line: "A phone".into(), hold: Some(7) }, Piece::Row(Row::new("Row").act(1))], FOOT);
    let mut leaf = Leaf::new(true);
    let y = sheet.put[0].y + 40.0;
    let mut hold = |y: f32, to: f32| {
        leaf.touch(&sheet, TOUCH_DOWN, 180.0, y, 1_000);
        leaf.touch(&sheet, TOUCH_MOVE, 180.0, to, 20_000);
        assert_eq!(leaf.held(&sheet), None, "not at once");
        std::thread::sleep(Duration::from_millis(620));
        let did = leaf.held(&sheet);
        leaf.touch(&sheet, TOUCH_UP, 180.0, to, 700_000);
        did
    };
    assert_eq!([hold(y, y + 2.0), hold(y, y + 60.0), hold(sheet.put[1].y + 20.0, sheet.put[1].y + 20.0)], [Some(7), None, None]);
    look::wear(look::Settings::default());
}

/// A switch at the end of a row that leads somewhere else is that switch, and the rest of the row leads there.
#[test]
fn a_row_with_a_switch_and_a_page_is_both() {
    let _held = look::hold_worn();
    studio(false);
    let f = Typography::load();
    let sheet: Sheet<u8> = Sheet::lay(&f, "Display", vec![Piece::Row(Row::new("Night light").leads(1).also(End::Switch(false), 2)), Piece::Row(Row::new("Maps").sign(Sign::App("maps".into())).leads(3).also(End::Pill("Put on Home"), 4))], FOOT);
    let mut leaf = Leaf::new(true);
    leaf.draw(&mut Canvas::new(violet::W, violet::H), &f, &sheet, 0.0);
    let mut tap = |x: f32, n: usize| {
        let y = sheet.put[n].y + 30.0;
        assert_eq!(leaf.touch(&sheet, TOUCH_DOWN, x, y, 1_000), None);
        leaf.touch(&sheet, TOUCH_UP, x, y, 60_000)
    };
    assert_eq!([tap(60.0, 0), tap(240.0, 0), tap(300.0, 0), tap(60.0, 1), tap(290.0, 1)], [1, 1, 2, 3, 4].map(|n| Some(Did::Act(n))));
    look::wear(look::Settings::default());
}
