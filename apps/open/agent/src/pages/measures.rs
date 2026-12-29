//! The ruler. Every box of every page, and how far what is in it is from its four sides, by the pixels of the picture. (27 December, the owner: "padding and spacing: it is not consistent, find
//! the ones that have mistakes".) `MEASURES=1` prints the whole table.
use super::tests::{shown, Hand};
use super::*;

/// What the pen drew: where, in points of the glass, and what of that can be seen (device pixels).
pub struct Drawn {
    pub what: Noted,
    pub clip: Rect,
}
impl Drawn {
    /// All of it stands `down` lower than it says.
    pub fn of(what: Noted, down: f32, clip: Rect) -> Drawn {
        let to = |b: Box4| (b.0, b.1 + down, b.2, b.3);
        let what = match what {
            Noted::Box(b, r, c) => Noted::Box(to(b), r, c),
            Noted::Words(w, b) => Noted::Words(w, to(b)),
            Noted::Sign(n, b) => Noted::Sign(n, to(b)),
        };
        Drawn { what, clip }
    }
    fn at(&self) -> Box4 {
        match &self.what {
            Noted::Box(b, ..) | Noted::Words(_, b) | Noted::Sign(_, b) => *b,
        }
    }
    fn whole(&self) -> bool {
        let r = fp::bounds(self.at().0, self.at().1, self.at().2, self.at().3);
        r.intersect(self.clip) == r
    }
}
fn holds(a: Box4, b: Box4) -> bool {
    let near = 0.6;
    b.0 >= a.0 - near && b.1 >= a.1 - near && b.0 + b.2 <= a.0 + a.2 + near && b.1 + b.3 <= a.1 + a.3 + near
}
fn touch(a: Box4, b: Box4) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// A box, what stands in it, and how far that is from its sides.
#[derive(Clone, Debug)]
pub struct Room {
    pub page: String,
    pub holds: Vec<String>,
    pub at: Box4,
    pub corner: f32,
    /// Left, over, right, under (points), by the ink; what is itself a box counts as far as that goes.
    pub room: [f32; 4],
    /// The first and the last thing in it, from the left, is a sign.
    pub signs: (bool, bool),
    /// How far the middle of its words, from their foot to the head of a capital, is under the middle of the box.
    pub under: Option<f32>,
}

/// The ink of what is drawn in `b`, on the colour `ground` (device pixels).
fn ink(cv: &Canvas, b: Box4, ground: u32) -> Option<Rect> {
    let r = fp::bounds(b.0 - 1., b.1 - 1., b.2 + 2., b.3 + 2.).intersect(cv.bounds());
    let far = |c: u32| [16, 8, 0].iter().map(|s| (c >> s & 0xff).abs_diff(ground >> s & 0xff)).max().unwrap();
    let lit: Vec<(i32, i32)> = (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).filter(|(x, y)| far(cv.get(*x, *y)) > 56).collect();
    let (x0, y0) = (lit.iter().map(|p| p.0).min()?, lit.iter().map(|p| p.1).min()?);
    Some(Rect::new(x0, y0, lit.iter().map(|p| p.0).max()? + 1, lit.iter().map(|p| p.1).max()? + 1))
}

/// Every box that is seen whole on this page and has something in it.
pub fn rooms(page: &str, h: &Hand) -> Vec<Room> {
    let all = h.a.composer.view.ruler.borrow();
    let mut out = Vec::new();
    for (n, d) in all.iter().enumerate() {
        let Noted::Box(at, corner, fill) = d.what else { continue };
        // (a dot of a scribble, or what covers a page, is no box)
        if at.3 < 16. || at.2 < 16. || at.3 > 700. || !d.whole() || !holds((0., 0., 360., 800.), at) {
            continue;
        }
        // what lies in it and in no other box that lies in it; and nothing lies over it that is no part of it
        let later = &all[n + 1..];
        let boxes: Vec<&Drawn> = later.iter().filter(|o| matches!(o.what, Noted::Box(..)) && o.at().2 > 6. && o.at() != at).collect();
        if later.iter().any(|o| matches!(o.what, Noted::Box(..)) && touch(o.at(), at) && !holds(at, o.at())) || later.iter().any(|o| matches!(o.what, Noted::Box(..)) && o.at() == at) {
            continue;
        }
        let own: Vec<&Drawn> = later.iter().filter(|o| holds(at, o.at()) && !boxes.iter().any(|b| !std::ptr::eq(*b, *o) && holds(at, b.at()) && holds(b.at(), o.at()))).collect();
        let ground = fill & 0xff_ffff;
        let mut inks: Vec<(Rect, bool, String)> = Vec::new();
        for o in own {
            let b = o.at();
            match &o.what {
                Noted::Box(..) if o.at().2 > 6. => inks.push((fp::bounds(b.0, b.1, b.2, b.3), false, format!("[{:.0}x{:.0}]", b.2, b.3))),
                Noted::Box(..) => {}
                Noted::Words(w, _) if w.trim().is_empty() => {}
                Noted::Words(w, _) => inks.extend(ink(&h.cv, b, ground).map(|r| (r, false, w.clone()))),
                Noted::Sign(s, _) => inks.extend(ink(&h.cv, b, ground).map(|r| (r, true, format!("<{s}>")))),
            }
        }
        if inks.is_empty() {
            continue;
        }
        let r = inks.iter().fold(inks[0].0, |a, b| a.union(b.0));
        let first = inks.iter().min_by_key(|i| i.0.x0).unwrap();
        let last = inks.iter().max_by_key(|i| i.0.x1).unwrap();
        let s = fp::SCALE;
        // (words stand in the middle by their capitals and figures, whatever hangs under the line)
        let words = later.iter().find(|o| matches!(&o.what, Noted::Words(w, _) if w.chars().next().is_some_and(|c| c.is_uppercase() || c.is_ascii_digit())) && holds(at, o.at()));
        let under = words.filter(|_| at.3 < 60.).and_then(|w| {
            let b = w.at();
            let first = ink(&h.cv, (b.0, b.1, 9., b.3), ground)?;
            Some((first.y0 + first.y1) as f32 / 2. / s - at.1 - at.3 / 2.)
        });
        out.push(Room {
            page: page.into(),
            holds: inks.iter().map(|i| i.2.clone()).collect(),
            at,
            corner,
            room: [r.x0 as f32 / s - at.0, r.y0 as f32 / s - at.1, at.0 + at.2 - r.x1 as f32 / s, at.1 + at.3 - r.y1 as f32 / s],
            signs: (first.1, last.1),
            under,
        });
    }
    out
}

#[test]
fn every_box_has_its_room() {
    let _look = studio();
    let f = Typography::load();
    let mut seen: Vec<Room> = Vec::new();
    for name in scenes::ALL {
        let (a, ..) = shown(name, &f);
        let mut h = Hand::new(a);
        h.look();
        for r in rooms(name, &h) {
            let same = |o: &Room| o.holds == r.holds && (o.at.2 - r.at.2).abs() < 0.6 && (o.at.3 - r.at.3).abs() < 0.6 && o.room.iter().zip(&r.room).all(|(a, b)| (a - b).abs() < 0.6);
            if !seen.iter().any(same) {
                seen.push(r);
            }
        }
    }
    if std::env::var_os("MEASURES").is_some() {
        println!("{:<14} {:>9} {:>5} | {:>5} {:>5} {:>5} {:>5} | {:>5} | what", "page", "size", "bend", "left", "over", "right", "under", "off");
        for r in &seen {
            let what: String = r.holds.join(" · ").chars().take(70).collect();
            println!("{:<14} {:>4.0}x{:<4.0} {:>5.1} | {:>5.1} {:>5.1} {:>5.1} {:>5.1} | {:>5} | {what}", r.page, r.at.2, r.at.3, r.corner, r.room[0], r.room[1], r.room[2], r.room[3], r.under.map_or(String::new(), |u| format!("{u:.1}")));
        }
    }
    assert!(seen.len() > 60, "{}", seen.len());
}
