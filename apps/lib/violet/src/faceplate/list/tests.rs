use super::*;

const VIEW: f32 = 600.0;
const MS: fn(u64) -> Duration = Duration::from_millis;

/// A height for a row, others for others.
fn high(key: usize) -> f32 {
    30.0 + (key * 37 % 11) as f32 * 7.5
}

fn list(n: usize, height: impl Fn(usize) -> Height) -> List<usize> {
    let mut list = List::new(6.0);
    list.window(10.0, 100.0, 340.0, VIEW);
    list.rows((0..n).map(|i| (i, height(i))));
    list
}

/// Where a row is on the glass now, to the point it scrolls by.
fn stands(list: &List<usize>, key: usize) -> f64 {
    list.top(list.index(key).unwrap()) - list.scroll.offset() as f64
}

/// A finger at `y` that moves by `dy` every 8 ms, `n` times, and lifts. When.
fn flick(list: &mut List<usize>, t0: Instant, y: f32, dy: f32, n: u64) -> Instant {
    let at = |k: u64| t0 + MS(8 * k);
    list.touch(TOUCH_DOWN, 50.0, y, 1_000_000, t0);
    for k in 1..=n {
        list.touch(TOUCH_MOVE, 50.0, y + dy * k as f32, 1_000_000 + 8_000 * k, at(k));
    }
    list.touch(TOUCH_UP, 50.0, y + dy * n as f32, 1_000_000 + 8_000 * (n + 1), at(n + 1));
    at(n + 1)
}

/// The Python list (`apps/lib/python/violet.py`) has this physics written out again: both are held to
/// the offsets in `moves.txt`. (`MOVES=1` prints them anew.)
#[test]
fn it_moves_as_moves_txt_says() {
    let t0 = Instant::now();
    let mut list = List::new(6.0);
    list.window(0.0, 0.0, 340.0, VIEW);
    let (mut ms, mut steps) = (0u64, 0);
    for line in include_str!("moves.txt").lines().filter(|l| !l.starts_with('#')) {
        let word: Vec<&str> = line.split_whitespace().collect();
        let n = |i: usize| word[i].parse::<f32>().unwrap();
        let (at, us) = (|ms: u64| t0 + MS(ms), |ms: u64| 1_000_000 + ms * 1000);
        match word[0] {
            "rows" => list.rows((0..n(1) as usize).map(|i| (i, Height::Exact(n(2) / 2.0)))),
            "finger" => {
                let (y, dy) = (n(1) / 2.0, n(2) / 2.0);
                list.touch(TOUCH_DOWN, 50.0, y, us(ms), at(ms));
                for k in 1..=n(3) as u64 {
                    ms += 8;
                    list.touch(TOUCH_MOVE, 50.0, y + dy * k as f32, us(ms), at(ms));
                }
                ms += n(4) as u64;
                list.touch(TOUCH_UP, 50.0, 0.0, us(ms), at(ms));
            }
            _ => {
                for _ in 0..n(1) as u64 {
                    ms += 16;
                    list.step(at(ms));
                }
                steps += 1;
                let (is, moving) = (list.scroll.offset() * 2.0, list.moving());
                if std::env::var_os("MOVES").is_some() {
                    println!("steps {} {is:.2} {}", word[1], moving as u8);
                } else {
                    assert!((is - n(2)).abs() < 0.1 && moving == (n(3) == 1.0), "{line}: {is} {moving}");
                }
            }
        }
    }
    assert!(steps > 20);
}

/// The physics is the Scroller's to the bit: dragged, thrown, against both ends.
#[test]
fn it_scrolls_as_the_scroller_does() {
    let now = Instant::now();
    let mut list = list(300, |i| Height::Exact(high(i)));
    let most: f32 = (0..300).map(|i| high(i) + 6.0).sum::<f32>() - 6.0 - VIEW;
    let mut bare = Scroller::new(VIEW, most);
    let mut t = now;
    for (y, dy) in [(500.0, -9.0), (650.0, -40.0), (200.0, 6.0), (150.0, 45.0), (150.0, 45.0), (650.0, -60.0), (650.0, -60.0), (650.0, -60.0)] {
        let us = |at: Instant| 1_000_000 + at.duration_since(now).as_micros() as u64;
        bare.down(y, us(t), t);
        list.scroll.down(y, us(t), t);
        for k in 1..=10 {
            t += MS(8);
            bare.moved(y + dy * k as f32, us(t));
            list.scroll.moved(y + dy * k as f32, us(t));
        }
        bare.up(us(t), t);
        list.scroll.up(us(t), t);
        for _ in 0..40 {
            t += MS(16);
            bare.resize(VIEW, most);
            bare.step(t);
            list.step(t);
            list.layout(|_| unreachable!("they are exact"));
            assert_eq!(list.scroll.offset().to_bits(), bare.offset().to_bits());
            assert_eq!(list.moving(), bare.moving());
        }
    }
}

/// What is seen is what a look at every row finds; and drawn, it is the picture of a list that draws every row.
#[test]
fn only_what_is_seen_is_drawn_and_nothing_is_missing() {
    let mut list = list(400, |i| Height::Exact(high(i))).pad(12.0, 20.0);
    let paint = |cv: &mut Canvas, i: usize, y: f32, h: f32| {
        cv.fill(super::super::bounds(10.0, y, 340.0, h), 0xff00_0000 | (i as u32 * 7919));
    };
    for offset in [-40.0, 0.0, 12.0, 41.5, 1000.25, 7777.0, 1.0e9] {
        list.scroll.set(offset);
        if offset > 0.0 {
            list.fit(false);
        }
        let from = super::super::snap(list.scroll.offset()) - 12.0;
        let tops: Vec<f32> = (0..400).scan(0.0, |y, i| Some(std::mem::replace(y, *y + high(i) + 6.0))).collect();
        let seen: Vec<usize> = (0..400).filter(|&i| tops[i] + high(i) > from && tops[i] < from + VIEW).collect();
        assert_eq!(list.seen().collect::<Vec<_>>(), seen, "at {offset}");
        assert!(seen.len() < 20);
        let (mut a, mut b) = (Canvas::new(crate::W, crate::H), Canvas::new(crate::W, crate::H));
        let mut drawn = 0;
        list.draw(&mut a, |cv, row| {
            drawn += 1;
            paint(cv, row.key, row.y, row.h)
        });
        assert_eq!(drawn, seen.len());
        let all = b.clip();
        b.set_clip(all.intersect(super::super::bounds(10.0, 100.0, 340.0, VIEW)));
        (0..400).for_each(|i| paint(&mut b, i, 100.0 + tops[i] - from, high(i)));
        assert!(a.px[..] == b.px[..], "at {offset}");
        assert_eq!(a.clip(), all);
    }
}

/// Heights are asked for once, of the rows that come into view and no others, and nothing that is seen moves for it: scrolled down, up again from the middle, and thrown.
#[test]
fn a_height_is_asked_for_when_it_is_seen_and_moves_nothing() {
    let mut list = list(5000, |_| Height::About(48.0));
    let mut asked = vec![0; 5000];
    list.layout(|i| (asked[i] += 1, high(i)).1);
    assert_eq!(asked.iter().sum::<i32>() as usize, list.seen().len());
    assert!(list.jump(2500, To::Top));
    list.layout(|i| (asked[i] += 1, high(i)).1);
    assert_eq!(stands(&list, 2500), 0.0);
    let mut now = Instant::now();
    for (y, dy) in [(150.0, 45.0), (650.0, -45.0)] {
        now = flick(&mut list, now, y, dy, 10);
        for _ in 0..200 {
            now += MS(16);
            list.step(now);
            let known: Vec<(usize, f64)> = list.seen().filter(|&i| list.known[i]).map(|i| (i, stands(&list, i))).collect();
            assert!(!known.is_empty(), "a picture is no further on than a window");
            list.layout(|i| (asked[i] += 1, high(i)).1);
            for (i, was) in known {
                assert!((stands(&list, i) - was).abs() < 0.02, "row {i} moved from {was} to {}", stands(&list, i));
            }
            assert!(list.seen().all(|i| list.known[i] && (list.height(i) - high(i)).abs() < 0.001));
        }
        assert!(!list.moving());
    }
    assert!(asked.iter().all(|&n| n <= 1));
    assert!(asked.iter().sum::<i32>() < 400, "it is a long list");
}

/// Thrown at an end that is not where it was thought: it bounces off the one there is, and rests there.
#[test]
fn a_throw_finds_the_end_there_is() {
    for thought in [20.0, 48.0, 90.0] {
        let mut list = list(60, |_| Height::About(thought));
        list.layout(high);
        let mut now = Instant::now();
        for _ in 0..4 {
            now = flick(&mut list, now, 680.0, -58.0, 10);
            let mut last = None;
            for _ in 0..150 {
                now += MS(16);
                list.step(now);
                if let Some((row, was)) = last.filter(|&(row, _)| list.known[row]) {
                    // (8000 a second at most: no picture is further from the last)
                    let gone: f64 = stands(&list, row) - was;
                    assert!(gone.abs() < 8000.0 * 0.0165, "{thought}: it jumped by {gone}");
                }
                list.layout(high);
                last = list.seen().next().map(|i| (i, stands(&list, i)));
            }
        }
        assert!(!list.moving());
        assert_eq!(list.seen().last(), Some(59));
        assert!((stands(&list, 59) + high(59) as f64 - VIEW as f64).abs() < 0.02, "{thought}");
    }
}

/// The list gets longer while it bounces off its end (the next part of it has come): it goes on into what is new.
#[test]
fn what_comes_at_the_end_is_run_into() {
    let mut list = list(40, |i| Height::Exact(high(i)));
    let mut now = Instant::now();
    list.jump(39, To::Foot);
    now = flick(&mut list, now, 680.0, -30.0, 10);
    now += MS(16);
    list.step(now);
    let was = list.scroll.offset();
    assert!(list.moving() && was > list.top(39) as f32 + high(39) - VIEW);
    list.rows((0..80).map(|i| (i, Height::Exact(high(i)))));
    assert_eq!(list.scroll.offset(), was);
    for _ in 0..200 {
        now += MS(16);
        list.step(now);
        assert!(list.scroll.offset() >= was);
    }
    assert!(!list.moving());
}

/// Rows come and go: the first one that is seen and still there stays where it is, under a finger and in a throw as at rest.
#[test]
fn what_is_seen_stays_when_the_rows_change() {
    let exact = |keys: Vec<usize>| keys.into_iter().map(|i| (i, Height::Exact(high(i))));
    for how in ["rests", "held", "thrown"] {
        let mut list = list(200, |i| Height::Exact(high(i)));
        let mut now = Instant::now();
        list.jump(100, To::Top);
        match how {
            "held" => {
                list.touch(TOUCH_DOWN, 50.0, 400.0, 1_000_000, now);
                list.touch(TOUCH_MOVE, 50.0, 370.0, 1_008_000, now);
            }
            "thrown" => {
                now = flick(&mut list, now, 600.0, -30.0, 10) + MS(16);
                list.step(now);
            }
            _ => {}
        }
        let first = list.seen().start;
        let was = stands(&list, first);
        // thirty new ones over all of it, ten gone from over it
        list.rows(exact((1000..1030).chain(10..200).collect()));
        assert!((stands(&list, first) - was).abs() < 0.02, "{how}");
        // the first of them goes: the next one stays
        let was = stands(&list, first + 1);
        list.rows(exact((1000..1030).chain(10..200).filter(|&i| i != first).collect()));
        assert!((stands(&list, first + 1) - was).abs() < 0.02, "{how}");
        if how == "held" {
            list.touch(TOUCH_MOVE, 50.0, 350.0, 1_016_000, now);
            assert!((stands(&list, first + 1) - was + 20.0).abs() < 0.02);
        }
        assert_eq!(list.moving(), how == "thrown");
    }
    // at the start one sees what is new
    let mut top = list(200, |i| Height::Exact(high(i)));
    top.rows(exact((1000..1030).chain(0..200).collect()));
    assert_eq!((top.scroll.offset(), top.keys[top.seen().start]), (0.0, 1000));
    // places as keys: the offset stays
    let mut places = list(200, |_| Height::Exact(50.0));
    places.scroll.set(777.0);
    places.rows((0..180).map(|i| (i, Height::Exact(50.0))));
    assert_eq!(places.scroll.offset(), 777.0);
    // far shorter than it was, or empty: it ends where it ends
    places.rows((0..12).map(|i| (i, Height::Exact(50.0))));
    assert_eq!(places.scroll.offset(), 12.0 * 56.0 - 6.0 - VIEW);
    places.rows([]);
    assert_eq!((places.scroll.offset(), places.seen()), (0.0, 0..0));
    assert_eq!(places.hit(50.0, 300.0), None);
}

/// The same where heights are only thought of: a new pass over them moves nothing either.
#[test]
fn what_is_seen_stays_though_no_height_is_known_any_more() {
    let mut list = list(500, |_| Height::About(48.0));
    list.jump(250, To::Top);
    list.layout(high);
    list.scroll.run(13.0);
    list.layout(high);
    let was = stands(&list, 250);
    list.rows((900..950).chain(0..500).map(|i| (i, Height::About(48.0))));
    list.layout(high);
    assert!((stands(&list, 250) - was).abs() < 0.02);
}

#[test]
fn a_jump_puts_a_row_where_it_is_asked() {
    for about in [false, true] {
        let mut list = list(1000, |i| if about { Height::About(20.0) } else { Height::Exact(high(i)) });
        let mut go = |key, to| {
            let there = list.jump(key, to);
            list.layout(high);
            let i = list.index(key);
            (there, i.map(|_| stands(&list, key) as f32), list.scroll.offset())
        };
        let foot = |key| VIEW - high(key);
        assert_eq!(go(500, To::Top).1, Some(0.0));
        assert_eq!(go(500, To::Foot).1, Some(foot(500)));
        let (_, was, _) = go(498, To::Near);
        assert!(was.unwrap() > 0.0 && was.unwrap() < foot(498), "it is seen: nothing moves");
        assert_eq!(go(500, To::Near).1, Some(foot(500)));
        assert_eq!(go(700, To::Near).1, Some(foot(700)));
        assert_eq!(go(600, To::Near).1, Some(0.0));
        // an end is an end
        assert_eq!(go(0, To::Foot), (true, Some(0.0), 0.0));
        let (_, at, _) = go(999, To::Top);
        assert!((at.unwrap() - foot(999)).abs() < 0.02, "{at:?}");
        assert!(!go(5000, To::Top).0);
    }
}

#[test]
fn a_finger_hits_the_row_it_is_on_and_no_gap() {
    let mut list = list(100, |_| Height::Exact(50.0)).pad(20.0, 0.0);
    list.scroll.set(100.0);
    // (the first row is from 20 to 70 in the list, the second from 76)
    for (y, on) in [(100.0, Some((1, 24.0))), (125.0, Some((1, 49.0))), (127.0, None), (132.0, Some((2, 0.0))), (99.0, None), (700.0, None)] {
        assert_eq!(list.hit(50.0, y), on, "{y}");
    }
    assert_eq!((list.hit(9.0, 100.0), list.hit(350.0, 100.0)), (None, None));
    list.scroll.set(0.0);
    assert_eq!(list.hit(50.0, 110.0), None, "over the first");
}

#[test]
fn taps_and_presses() {
    let t = Instant::now();
    let new = || list(100, |_| Height::Exact(50.0));
    let pressed = |list: &List<usize>| list.held.shown();
    let (down, up) = (|l: &mut List<usize>, y, at| l.touch(TOUCH_DOWN, 50.0, y, 1_000_000, at), |l: &mut List<usize>, y, at| l.touch(TOUCH_UP, 50.0, y, 1_200_000, at));
    // a quick one is seen as it lifts, and acted on once it was
    let mut l = new();
    assert_eq!(down(&mut l, 170.0, t), Does::Nothing);
    assert_eq!(pressed(&l), None);
    assert_eq!(up(&mut l, 172.0, t + MS(60)), Does::Draws);
    assert_eq!(pressed(&l), Some(1));
    let wait = l.wait(t + MS(60)).unwrap();
    assert_eq!(l.step(t + MS(60) + wait), Does::Tapped(1));
    assert_eq!((pressed(&l), l.wait(t), l.step(t + MS(900))), (None, None, Does::Nothing));
    // one that rests is seen while it rests, and acted on as it lifts
    down(&mut l, 170.0, t);
    assert_eq!(l.step(t + MS(200)), Does::Draws);
    assert_eq!(pressed(&l), Some(1));
    assert_eq!(l.step(t + MS(900)), Does::Nothing, "nobody asked for long presses");
    assert_eq!(up(&mut l, 170.0, t + MS(950)), Does::Tapped(1));
    // a scroll, a finger that goes aside, one that is taken away: no tap
    for (x, y) in [(50.0, 140.0), (70.0, 170.0)] {
        let mut l = new();
        down(&mut l, 170.0, t);
        l.step(t + MS(200));
        assert_eq!(l.touch(TOUCH_MOVE, x, y, 1_100_000, t + MS(210)), Does::Draws);
        assert_eq!(pressed(&l), None);
        l.touch(TOUCH_MOVE, 50.0, 170.0, 1_200_000, t + MS(220));
        assert!(!matches!(up(&mut l, 170.0, t + MS(400)), Does::Tapped(_)));
        assert!(!matches!(l.step(t + MS(3000)), Does::Tapped(_)));
    }
    down(&mut l, 170.0, t);
    l.cancel(t + MS(20));
    assert_eq!((up(&mut l, 170.0, t + MS(40)), l.wait(t)), (Does::Nothing, None));
    // the finger that stops a throw presses nothing
    let mut l = new();
    let at = flick(&mut l, t, 600.0, -30.0, 10) + MS(16);
    l.step(at);
    assert!(l.moving());
    down(&mut l, 300.0, at + MS(8));
    up(&mut l, 300.0, at + MS(60));
    assert_eq!((l.moving(), l.wait(at)), (false, None));
    // a long press, for who wants one: once, and its lift taps nothing
    let mut l = new().long_press();
    down(&mut l, 170.0, t);
    l.step(t + MS(160));
    let wait = l.wait(t + MS(160)).unwrap();
    assert_eq!(l.step(t + MS(160) + wait), Does::Pressed(1));
    assert_eq!((l.step(t + MS(900)), up(&mut l, 170.0, t + MS(950))), (Does::Nothing, Does::Nothing));
    // the next finger comes before the flash is over: the first tap is not lost
    down(&mut l, 170.0, t);
    up(&mut l, 170.0, t + MS(30));
    assert_eq!(down(&mut l, 230.0, t + MS(40)), Does::Tapped(1));
    // the row is gone before it is acted on
    let mut l = new();
    for lifted in [false, true] {
        l.rows((0..100).map(|i| (i, Height::Exact(50.0))));
        down(&mut l, 170.0, t);
        if lifted {
            up(&mut l, 170.0, t + MS(30));
        }
        l.rows((2..100).map(|i| (i, Height::Exact(50.0))));
        assert!(!matches!(l.step(t + MS(400)), Does::Tapped(_)));
        assert!(!matches!(up(&mut l, 170.0, t + MS(420)), Does::Tapped(_)));
    }
    // beside the window it is somebody else's
    assert_eq!((down(&mut l, 90.0, t), up(&mut l, 90.0, t)), (Does::Nothing, Does::Nothing));
}

/// What a picture costs, of a list that draws every row and of this one:
/// `cargo test --release -p violet -- --ignored what_a_long_list_costs --nocapture`
#[test]
#[ignore]
fn what_a_long_list_costs() {
    use super::super::{parts, t, Typography};
    let (f, mut cv) = (Typography::load(), Canvas::new(crate::W, crate::H));
    let words = |i: usize| format!("Row {i} of a list that is long, with words enough for two lines of it or for three");
    let high = |f: &Typography, i: usize| 24.0 + parts::wrap(f, t().caption, &words(i), 300.0).len() as f32 * t().caption.line;
    let draw = |cv: &mut Canvas, f: &Typography, i: usize, y: f32, h: f32| {
        super::super::plate(cv, super::super::bounds(10.0, y, 340.0, h), super::super::b().key);
        for (n, line) in parts::wrap(f, t().caption, &words(i), 300.0).iter().enumerate() {
            f.label(cv, t().caption, line, 30.0, y + 12.0 + n as f32 * t().caption.line, super::super::b().ink_1);
        }
    };
    let ms = |n: u32, f: &mut dyn FnMut()| {
        let at = Instant::now();
        (0..n).for_each(|_| f());
        at.elapsed().as_secs_f64() * 1000.0 / n as f64
    };
    for n in [100usize, 1000, 10_000] {
        let every = ms(3, &mut || {
            let mut y = 100.0 - 1000.0;
            let all = cv.clip();
            cv.set_clip(all.intersect(super::super::bounds(10.0, 100.0, 340.0, VIEW)));
            for i in 0..n {
                let h = high(&f, i);
                draw(&mut cv, &f, i, y, h);
                y += h + 6.0;
            }
            cv.set_clip(all);
        });
        let mut list = list(n, |_| Height::About(60.0));
        let change = ms(20, &mut || list.rows((0..n).map(|i| (i, Height::About(60.0)))));
        let mut offset = 1000.0;
        let seen = ms(200, &mut || {
            offset += 7.0;
            list.scroll.set(offset % 4000.0);
            list.layout(|i| high(&f, i));
            list.draw(&mut cv, |cv, row| draw(cv, &f, row.key, row.y, row.h));
        });
        println!("{n} rows: every row {every:.2} ms a picture, the list {seen:.3} ms; new rows {change:.3} ms");
    }
}
