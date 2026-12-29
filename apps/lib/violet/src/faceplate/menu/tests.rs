use super::*;
use crate::{Rect, H, W};

const KEY: [f32; 4] = [16.0, 742.0, 44.0, 44.0];
const TONES: Tones = Tones { card: 0xFFD2_D2D2, row: 0xFFFF_FFFF, ink: 0xFF0F_0F0F };
fn menu(words: &[&str]) -> (Menu, Typography) {
    let f = Typography::load();
    let rows = words.iter().enumerate().map(|(n, w)| { let r = Row::new(*w, n == 1); if n + 1 == words.len() { r.apart() } else { r } }).collect();
    (Menu::open(&f, rows, KEY, 737.0, false), f)
}
fn open(m: &mut Menu) {
    (0..60).for_each(|_| m.step(1.0 / 60.0));
    assert!(m.far() == 1.0 && !m.moving());
}
fn drawn(m: &Menu, f: &Typography) -> Canvas {
    let mut c = Canvas::new(W, H);
    c.fill(c.bounds(), 0xFF00_00FF);
    m.draw(&mut c, f, 0.0, &TONES);
    c
}
/// What of the glass it has: left, top, right and lower edge.
fn room(c: &Canvas) -> Option<Rect> {
    let all: Vec<(i32, i32)> = (0..H as i32).flat_map(|y| (0..W as i32).map(move |x| (x, y))).filter(|(x, y)| c.get(*x, *y) != 0xFF00_00FF).collect();
    let (x, y) = (all.iter().map(|p| p.0), all.iter().map(|p| p.1));
    Some(Rect::new(x.clone().min()?, y.clone().min()?, x.max()? + 1, y.max()? + 1))
}

/// The card's corner and the row's go about one centre, and there is as much between them on all sides; words begin further in than the row does; two groups are further apart than two rows. It is as wide as its longest word needs.
#[test]
fn what_lies_in_it_lies_even() {
    let (mut m, f) = menu(&["One", "Two", "Three"]);
    open(&mut m);
    let [left, top, wide, high] = m.card();
    assert_eq!((CORNER - ROW / 2.0, m.tops.clone(), high), (ROUND, vec![10.0, 58.0, 116.0], 174.0));
    assert!(left == BESIDE && (top + high - 737.0).abs() < 0.01 && wide == LEAST);
    let (long, _) = menu(&["One", "Two", "A word that is a good deal longer"]);
    assert!(long.card()[2] > wide + 60.0 && long.card()[2] < 360.0 - 2.0 * BESIDE);
    // the first row under a finger: ten from the card's three sides, and round its own corner the card is nowhere thinner than that
    m.touch(TOUCH_DOWN, 100.0, m.middle(0).1);
    let c = drawn(&m, &f);
    let row = ((left + ROUND) * 2.0, (top + ROUND) * 2.0);
    let at = |x: f32, y: f32| c.get(x as i32, y as i32);
    assert!(at(row.0 + 40.0, row.1 + 1.0) == TONES.row && at(row.0 + 40.0, row.1 - 2.0) == TONES.card && at(row.0 + 1.0, row.1 + 48.0) == TONES.row && at(row.0 - 2.0, row.1 + 48.0) == TONES.card);
    for turn in 1..9 {
        let (sin, cos) = (turn as f32 / 18.0 * std::f32::consts::PI).sin_cos();
        // (from their common centre outwards: where the row ends, and where the card does)
        let centre = (row.0 + ROW, row.1 + ROW);
        let ends = |tone: u32| (0..200).map(|r| r as f32 / 2.0).filter(|r| at(centre.0 - r * cos, centre.1 - r * sin) == tone).last().unwrap();
        let (inner, outer) = (ends(TONES.row), ends(TONES.card));
        assert!((outer - inner - 2.0 * ROUND).abs() < 5.0, "at {turn}: {inner} and {outer}");
    }
}

/// It opens level: its four sides set off together and arrive together, out of its key, and in a quarter of a second it is there but for a hair. It goes back faster, and then there is nothing of it.
#[test]
fn it_opens_level_and_goes_faster() {
    let (mut m, f) = menu(&["One", "Two", "Three"]);
    assert_eq!(room(&drawn(&m, &f)), None);
    let (from, to) = (KEY, m.card());
    let mut took = [0, 0];
    for n in 1..=60 {
        m.step(1.0 / 60.0);
        if let Some(r) = room(&drawn(&m, &f)).filter(|_| n % 3 == 1) {
            let far: Vec<f32> = [(r.x0, from[0], to[0]), (r.y0, from[1], to[1]), (r.x1, from[0] + from[2], to[0] + to[2]), (r.y1, from[1] + from[3], to[1] + to[3])].iter().filter(|s| (s.1 - s.2).abs() > 20.0).map(|s| (s.0 as f32 / 2.0 - s.1) / (s.2 - s.1)).collect();
            assert!(far.iter().all(|k| (k - m.far()).abs() < 0.03), "{n}: {far:?} at {}", m.far());
        }
        took[0] += usize::from(m.far() < 0.95);
    }
    m.closes(false);
    for _ in 0..60 {
        m.step(1.0 / 60.0);
        took[1] += usize::from(m.far() > 0.05);
    }
    assert!((8..=18).contains(&took[0]) && took[1] < took[0] && m.gone() && room(&drawn(&m, &f)).is_none(), "{took:?}");
}

/// A finger that stays down goes over the rows and lifts on one. The row it is on is another one at once: nothing slides.
#[test]
fn a_finger_that_stays_goes_over_the_rows() {
    let (mut m, f) = menu(&["One", "Two", "Three"]);
    open(&mut m);
    let rows: Vec<(f32, f32)> = (0..3).map(|n| m.middle(n)).collect();
    for n in [2, 1, 0, 1] {
        assert_eq!((m.touch(TOUCH_MOVE, rows[n].0, rows[n].1), m.at()), (Did::Nothing, Some(n)));
        let c = drawn(&m, &f);
        let lit: Vec<bool> = rows.iter().map(|r| c.get((r.0 * 2.0 + 20.0) as i32, (r.1 * 2.0) as i32) == TONES.row).collect();
        assert_eq!(lit, (0..3).map(|k| k == n).collect::<Vec<_>>());
        assert!(!m.moving());
    }
    assert_eq!(m.touch(TOUCH_UP, rows[1].0, rows[1].1), Did::Chose(1));
    // off all of them, and lifted there: it goes and nothing is chosen
    let (mut m, _) = menu(&["One", "Two", "Three"]);
    open(&mut m);
    m.touch(TOUCH_MOVE, rows[1].0, rows[1].1);
    m.touch(TOUCH_MOVE, 340.0, 300.0);
    assert_eq!((m.at(), m.touch(TOUCH_UP, 340.0, 300.0)), (None, Did::Left));
}

/// A tap opens it and it stays; a second one chooses, or closes it where it comes down beside it, and what that finger does then is nothing to anybody.
#[test]
fn a_tap_opens_it_and_a_second_one_chooses() {
    let begin = || { let (mut m, _) = menu(&["One", "Two", "Three"]); let at = (KEY[0] + 20.0, KEY[1] + 24.0); m.touch(TOUCH_MOVE, at.0 + 3.0, at.1); assert_eq!(m.touch(TOUCH_UP, at.0, at.1), Did::Nothing); open(&mut m); m };
    let mut m = begin();
    let (x, y) = m.middle(2);
    assert_eq!((m.touch(TOUCH_DOWN, x, y), m.touch(TOUCH_UP, x, y)), (Did::Nothing, Did::Chose(2)));
    let mut m = begin();
    assert_eq!((m.touch(TOUCH_DOWN, 180.0, 200.0), m.touch(TOUCH_MOVE, x, y), m.at(), m.touch(TOUCH_UP, x, y)), (Did::Left, Did::Nothing, None, Did::Nothing));
    // (between two groups there is nobody, and it stays)
    let mut m = begin();
    let gap = m.card()[1] + 111.0;
    assert_eq!((m.touch(TOUCH_DOWN, x, gap), m.touch(TOUCH_UP, x, gap)), (Did::Nothing, Did::Nothing));
}
