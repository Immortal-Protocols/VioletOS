//! Whether something that moves is one and the same picture all the way (27 December 2026, the owner: "lots of things still have pixel shfit ... the preview text in the box
//! pixel shifts, rasterizes around").
//!
//! Words are set on whole pixels. Drawn at a place that is a fraction of a pixel beside the one before, they are not the same words moved a little: some letters go and
//! some stay, and a line steps against the box it stands in. What moves is therefore moved by whole pixels, and a test says so with these: it takes the same thing out of
//! each picture of a movement and out of the one at rest, and finds no difference.
use crate::{Canvas, Color, Rect};

/// What stands in `r` of a picture.
pub fn cut(cv: &Canvas, r: Rect) -> Vec<Color> {
    let r = r.intersect(cv.bounds());
    (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| cv.px[y as usize * cv.w + x as usize]).collect()
}
/// How many pixels of `r` in one picture are others than in `other`, where the same thing stands `(dx, dy)` further; and the first of them.
pub fn differs(cv: &Canvas, r: Rect, other: &Canvas, (dx, dy): (i32, i32)) -> Option<(usize, (i32, i32))> {
    let r = r.intersect(cv.bounds());
    let mut all = (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).filter(|&(x, y)| other.bounds().contains(x + dx, y + dy)).filter(|&(x, y)| {
        cv.px[y as usize * cv.w + x as usize] & 0xff_ffff != other.px[(y + dy) as usize * other.w + (x + dx) as usize] & 0xff_ffff
    });
    let first = all.next()?;
    Some((all.count() + 1, first))
}

/// For the test of an application in which something is written: a second goes by, and nobody does anything. `turn` is one turn of its loop (it draws what wants to be drawn; true: it
/// did). The caret goes and comes in that time, nothing else on the glass is another than it was, and nothing is drawn in between.
pub fn only_the_caret_moves(cv: &mut Canvas, mut turn: impl FnMut(&mut Canvas) -> bool) {
    use std::time::{Duration, Instant};
    // (what it had to do is done first)
    (0..40).for_each(|_| { turn(cv); });
    let (first, end) = (cv.px.to_vec(), Instant::now() + Duration::from_millis(1300));
    let (mut turns, mut drawn, mut others) = (0, 0, Rect::new(0, 0, 0, 0));
    while Instant::now() < end {
        turns += 1;
        if turn(cv) {
            drawn += 1;
            let w = cv.w;
            for i in (0..first.len()).filter(|i| first[*i] != cv.px[*i]) {
                let at = ((i % w) as i32, (i / w) as i32);
                others = others.union(Rect::new(at.0, at.1, at.0 + 1, at.1 + 1));
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    assert!(!others.is_empty(), "the caret stands still");
    assert!(others.width() <= 6 && others.height() <= 60, "something else is another: {others:?}");
    assert!(drawn >= 4 && drawn < turns / 2, "drawn {drawn} times in {turns} turns");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{faceplate::{self as fp, Style, Typography}, select};

    const BODY: Style = Style { mono: false, size: 14.0, line: 20.0, weight: 400, tracking_em: -0.006, uppercase: false };

    /// A field that rides up in steps of half a point: its box, its words, the hint in the place of them and the caret are one picture in every one of them. Drawn without
    /// `riding` its words go back and forth in it.
    #[test]
    fn a_field_on_its_way_is_one_picture() {
        let f = Typography::load();
        let picture = |text: &str, y: f32, rides: bool| {
            let mut cv = Canvas::new(720, 400);
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            let field = select::Field::new(60);
            field.around(&mut cv, &f, text, |cv| {
                let draw = |cv: &mut Canvas| {
                    cv.round_rect(fp::bounds(12.0, y, 336.0, 52.0), 48.0, 0xFFF0_F0F0);
                    if text.is_empty() {
                        select::hint(cv, &f, BODY, "Search settings", 60.0, y + 16.0, 220.0, 0xFF70_7070);
                    }
                    select::words(cv, &f, BODY, text, 60.0, y + 16.0, 220.0, 0xFF00_0000);
                };
                if rides { fp::riding(cv, y, draw) } else { draw(cv) }
            });
            cv
        };
        for text in ["", "wi", "a word that is much too long for all of it to be seen at once"] {
            let rest = picture(text, 60.0, true);
            let mut steps = 0;
            for n in 1..=9 {
                let y = 60.0 + n as f32 / 2.0;
                let r = fp::bounds(12.0, 60.0, 336.0, 52.0);
                assert_eq!(differs(&rest, r, &picture(text, y, true), (0, n)), None, "{text:?} at {y}");
                steps += usize::from(differs(&rest, r, &picture(text, y, false), (0, n)).is_some());
            }
            assert_eq!(steps, 5, "this is what it finds: every other picture was another one");
        }
    }
}
