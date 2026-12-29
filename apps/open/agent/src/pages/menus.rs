//! What comes out of a key: the menu of the plus, and who answers. A menu grows from its key and goes back to it, one shape there, the same shape back, and it comes up from behind the
//! field, so it never covers what is written there.
//!
//! What stands in the box is cut by it and has the box's own colour for its ground, so nothing of it is ever black.
//!
//! **Who answers** (470) lies over the field instead: the key itself, grown large, and what is written on it goes with it (poured.rs), as it is carried by every card that comes out of a key. (26 December, the
//! owner of the one before the last: "weird pixel shift and weird animation when exiting the model selector".)
//!
//! **How hard it thinks** belongs to the one that answers (811): its row is higher, and under its name lies the slider (hard.rs), for as long as the list is open. Another one that is touched opens its row while
//! that one closes, on one spring, and the list stays: its lower edge stands, and what is between the two glides. A touch beside it closes it.
use super::compose::{pill, plus_key};
use super::*;
use crate::models::Line;

pub fn between(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
pub fn blend(a: Box4, b: Box4, k: f32) -> Box4 {
    (between(a.0, b.0, k), between(a.1, b.1, k), between(a.2, b.2, k), between(a.3, b.3, k))
}
/// How far `k` is on the way from `a` to `b`, 0 to 1.
pub fn part(k: f32, a: f32, b: f32) -> f32 {
    ((k - a) / (b - a)).clamp(0., 1.)
}

/// What a box comes out of: where it is, how round, and in which colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Out {
    pub at: Box4,
    pub corner: f32,
    pub fill: u32,
    /// The page has it there, under the box: what it says goes a little of the way with the box, and is in it again at the end.
    pub said: bool,
}

impl Out {
    /// A key or a row of a page, by where a finger finds it.
    pub fn key(at: Box4, hit: &Hit) -> Out {
        // (a finger finds a row a little beyond its edges: `Pen::row`)
        let more = if matches!(hit, Hit::Unpair | Hit::Choose(_)) { GAP / 2. } else { 0. };
        let at = (at.0, at.1 + more, at.2, at.3 - 2. * more);
        let fill = match hit {
            Hit::Steps(_) => BLACK,
            Hit::Unpair | Hit::Choose(_) => BOX,
            _ => KEY,
        };
        Out { at, corner: (at.3 / 2.).min(fp::studio::ROW_RADIUS), fill, said: true }
    }
    /// A box that floats already.
    pub fn floating(at: Box4) -> Out {
        Out { at, corner: fp::studio::POP_CORNER, fill: BOX, said: false }
    }
}

/// What the page has in a box: how far each point is from the colour it stands on there.
struct Said {
    w: i32,
    px: Vec<[i16; 3]>,
}
fn three(c: u32) -> [i16; 3] {
    [16, 8, 0].map(|by| (c >> by & 0xff) as i16)
}
fn said(p: &Pen, from: &Out) -> Said {
    let r = p.rect(from.at.0, from.at.1, from.at.2, from.at.3);
    let all = p.cv.bounds();
    // (its colour as the page has it now, a little dimmer or not: at its left edge nothing is written)
    let (x, y) = (r.x0 + fp::px(5.), (r.y0 + r.y1) / 2);
    let own = three(if all.contains(x, y) { p.cv.get(x, y) } else { from.fill });
    // (beside its round corners is the page, which does not go with it)
    let cut = violet::corner::Cut::new(r, from.corner * fp::SCALE, violet::corner::CURVE);
    let px = (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| {
        let c = if all.contains(x, y) && cut.at(x, y) == 255 { three(p.cv.get(x, y)) } else { own };
        [c[0] - own[0], c[1] - own[1], c[2] - own[2]]
    }).collect();
    Said { w: r.width(), px }
}
/// `w` of it laid into the box `r`, from its upper left corner.
fn lay(p: &mut Pen, it: &Said, r: Rect, w: f32) {
    let to = r.intersect(p.cv.clip());
    let wide = p.cv.w;
    for (n, row) in it.px.chunks_exact(it.w.max(1) as usize).enumerate() {
        let y = r.y0 + n as i32;
        if y < to.y0 || y >= to.y1 {
            continue;
        }
        for (i, d) in row.iter().enumerate() {
            let x = r.x0 + i as i32;
            if x >= to.x0 && x < to.x1 && *d != [0; 3] {
                let at = y as usize * wide + x as usize;
                let c = three(p.cv.px[at]);
                p.cv.px[at] = (0..3).fold(0xff00_0000, |all, k| all | ((c[k] as f32 + d[k] as f32 * w).clamp(0., 255.) as u32) << (16 - 8 * k));
            }
        }
    }
}

/// The box `k` of the way from what it comes out of (0) to its place `to` (1). `inside` draws what stands in it, where it stands
/// at its place; it moves with the box's upper edge, and is cut by the box as it is, its round corners too.
pub fn grown(p: &mut Pen, k: f32, from: Out, to: Box4, corner: f32, fill: u32, inside: impl FnOnce(&mut Pen)) {
    let at = blend(from.at, to, k);
    #[cfg(test)]
    p.view.grew.set(Some(at));
    // (a key as high as it is round stays so: never rounder than half of itself)
    let round = between(from.corner, corner, k).min(at.2 / 2.).min(at.3 / 2.);
    let key = (from.said && k < SAID).then(|| said(p, &from));
    let rect = p.rect(at.0, at.1, at.2, at.3);
    let clip = rect.intersect(p.cv.clip());
    // what is beside its round corners, as it was, and with the box there
    let cut = violet::corner::Cut::new(rect, round * fp::SCALE, violet::corner::CURVE);
    let mut beside: Vec<(i32, i32, u32, u32)> = Vec::new();
    for y in clip.y0..clip.y1 {
        let (a, b) = cut.whole(y);
        for x in (clip.x0..a.clamp(clip.x0, clip.x1)).chain(b.clamp(clip.x0, clip.x1)..clip.x1) {
            beside.push((x, y, p.cv.get(x, y), 0));
        }
    }
    p.soft(at.0, at.1, at.2, at.3, round, violet::mix(from.fill, fill, part(k, 0., 0.4)) | 0xff00_0000);
    for b in &mut beside {
        b.3 = p.cv.get(b.0, b.1);
    }
    if let Some(key) = key {
        lay(p, &key, rect, 1. - part(k, 0., SAID));
    }
    let seen = part(k, 0.3, 0.85);
    if seen > 0. {
        p.within((at.0, at.1, at.2, at.3), |p| p.on(fill, |p| p.faded(seen, |p| p.moved(at.1 - to.1, inside))));
    }
    let wide = p.cv.w;
    for (x, y, was, boxed) in beside {
        let at = y as usize * wide + x as usize;
        if p.cv.px[at] != boxed {
            p.cv.px[at] = violet::mix(was, p.cv.px[at], f32::from(cut.at(x, y)) / 255.) | 0xff00_0000;
        }
    }
}
/// What the key says is gone when the box is this far.
const SAID: f32 = 0.3;

/// Which pixels a box has whose edges need not lie on whole ones: in each row those that are all its own, and how much of every other one.
struct Edges {
    all: Rect,
    some: Vec<(i32, i32, u8)>,
}
/// Each row of pixels is looked at in so many places.
const FINE: usize = 8;
impl Edges {
    /// `at` and `corner` in device pixels; `n`: how the corner bends (violet::corner), 2 a circle.
    fn of((x, y, w, h): Box4, corner: f32, n: f32, clip: Rect) -> Edges {
        let (x1, y1) = (x + w, y + h);
        let all = Rect::new(x.floor() as i32, y.floor() as i32, x1.ceil() as i32, y1.ceil() as i32).intersect(clip);
        let r = (corner * violet::corner::stretch(n)).min(w / 2.).min(h / 2.).max(0.);
        let mut some = Vec::new();
        for py in all.y0..all.y1 {
            // (how far in the box begins, in each part of the row; None: the row ends before it)
            let parts: [Option<f32>; FINE] = std::array::from_fn(|i| {
                let v = py as f32 + (i as f32 + 0.5) / FINE as f32;
                if v < y || v > y1 {
                    return None;
                }
                let d = ((y + r - v).max(v - y1 + r) / r.max(1e-3)).max(0.);
                Some(if d <= 0. { 0. } else { r * (1. - (1. - d.min(1.).powf(n)).max(0.).powf(1. / n)) })
            });
            let there = parts.iter().flatten().count();
            let (least, most) = parts.iter().flatten().fold((f32::MAX, 0f32), |(a, b), i| (a.min(*i), b.max(*i)));
            // (what is whole of the row begins and ends here)
            let (a, b) = if there < FINE { (all.x1, all.x1) } else { ((x + most).ceil() as i32, (x1 - most).floor() as i32) };
            let beside = |px: i32| {
                let (l, r) = (px as f32, px as f32 + 1.);
                let own: f32 = if there == 0 || r <= x + least || l >= x1 - least { 0. } else { parts.iter().flatten().map(|i| (r.min(x1 - i) - l.max(x + i)).clamp(0., 1.)).sum() };
                (own / FINE as f32 * 255. + 0.5) as u8
            };
            let (a, b) = if a < b { (a.max(all.x0), b.min(all.x1)) } else { (all.x1, all.x1) };
            some.extend((all.x0..a.min(all.x1)).chain(b.max(a)..all.x1).map(|px| (px, py, beside(px))));
        }
        Edges { all, some }
    }
}
/// A box at `at` whose corners look as round as `corner` and bend as `n` says, in the colour `fill`, and what `inside` draws where it stands: it is cut
/// by the box and by nothing else. Everything where it is, to a fraction of a pixel.
pub fn shaped(p: &mut Pen, at: Box4, corner: f32, n: f32, fill: u32, inside: impl FnOnce(&mut Pen)) {
    let s = fp::SCALE;
    let edges = Edges::of((at.0 * s, (at.1 + p.down) * s, at.2 * s, at.3 * s), corner * s, n, p.cv.clip());
    let was: Vec<u32> = edges.some.iter().map(|e| p.cv.get(e.0, e.1)).collect();
    let c = p.ink(fill);
    p.cv.fill(edges.all, c);
    let clip = p.cv.clip();
    p.cv.set_clip(edges.all);
    p.on(fill, inside);
    p.cv.set_clip(clip);
    let wide = p.cv.w;
    for ((x, y, own), was) in edges.some.into_iter().zip(was) {
        let at = y as usize * wide + x as usize;
        p.cv.px[at] = violet::mix(was, p.cv.px[at], f32::from(own) / 255.) | 0xff00_0000;
    }
}

/// A menu goes this many times as fast as it came: what one wanted of it is done. (It is in its key again within a quarter of a second.)
pub const GOES: f32 = 1.6;

const PAD: f32 = 8.;
const ROW: f32 = 48.;
/// The list of who answers: how wide it is, and where it ends: 4 before the white key, which no list lies over. A row of two lines.
const WHO_W: f32 = 234.;
const LIST_END: f32 = 294.;
const WHO: f32 = 56.;
const SOFTENS: f32 = 40.;
/// So much higher is the row of the one that answers, for the slider under its name: that lies in the middle of it, 12 from the list at each side. It is seen from this share of the way on: before that, the next
/// row stands there.
pub const MORE: f32 = 48.;
pub const SLIDER: (f32, f32) = (LIST_END - WHO_W + 12., WHO_W - 24.);
const COMES: f32 = (super::hard::HIGH + (MORE - super::hard::HIGH) / 2.) / MORE;
/// Nothing floats over the head, and no menu is higher than this.
const HIGHEST: f32 = HEAD_END + 12.;
const APART: f32 = 8.;
const MOST: f32 = 436.;

/// It is the list that lies over the field.
pub fn lists(menu: Menu) -> bool {
    menu == Menu::Models
}

/// A row of a menu: what it does, its sign, its words.
struct Entry {
    hit: Hit,
    sign: &'static str,
    text: String,
}

fn plus_entries(a: &Agent) -> Vec<Entry> {
    let v = &a.composer.view;
    let entry = |hit, sign, text: &str| Entry { hit, sign, text: text.into() };
    // (the emulator has no camera)
    let photo = (v.pictures_go && !a.emulator).then(|| entry(Hit::Photo, "photo", "Photo"));
    let screen = (v.pictures_go && !v.came_from.is_empty()).then(|| entry(Hit::Screen, "screen", "Screenshot"));
    photo.into_iter().chain(screen).chain([entry(Hit::Change, "fork", talk::TIPS[0].1), entry(Hit::Begin, "new", "New chat")]).collect()
}

/// How large a menu is, all of it.
fn size(a: &Agent, menu: Menu) -> (f32, f32) {
    match menu {
        // (that one is as high as its rows are, each on its way: `listed`)
        Menu::None | Menu::Models => (0., 0.),
        Menu::Plus => (256., ROW * plus_entries(a).len() as f32 + 2. * PAD),
    }
}

/// The key a menu belongs to, as it stands now over a field that ends at `floor`.
fn key(floor: f32) -> Out {
    // (what it says stands on the field, which is drawn over this)
    Out { said: false, ..plus_key(floor) }
}

/// Where a menu of this size stands: a box of its own over the field, which has the same colour.
fn place(p: &Pen, (w, h): (f32, f32), floor: f32) -> Box4 {
    let key = key(floor).at;
    let foot = p.view.field_top.get() - APART;
    let h = h.min(foot - HIGHEST).min(MOST);
    ((key.0 - 10.).clamp(12., 348. - w), foot - h, w, h)
}

/// The menu, as far open as it is; `floor`: where the field ends. (The list of who answers comes later, over the field: `listed`.)
pub fn draw(p: &mut Pen, a: &Agent, floor: f32) {
    let v = p.view;
    // (no box turns into another one)
    if v.menu != Menu::None && v.menu_was.get() != Menu::None && v.menu != v.menu_was.get() {
        v.menu_in.set(motion::Slide::at(0.));
    }
    let listing = lists(v.menu) || v.menu == Menu::None && lists(v.menu_was.get());
    let open = if listing { v.list_goes(v.menu != Menu::None, p.now) } else { v.slide_at(&v.menu_in, if v.menu == Menu::None { GOES } else { 1. }, v.menu != Menu::None, p.now) };
    if v.menu != Menu::None {
        v.menu_was.set(v.menu);
    }
    if open <= 0.002 && !(listing && v.list_moves()) {
        if v.menu == Menu::None {
            v.menu_was.set(Menu::None);
        }
        return;
    }
    let here = v.menu != Menu::None;
    if here {
        p.hit(Hit::Beside, 0., 0., 360., 800.);
    }
    let menu = v.menu_was.get();
    // what stands in it, and how large it is, is what it was as it was open last: one that goes is one shape all the way, whatever was chosen
    // in it and whatever the Mac says meanwhile
    if here {
        if lists(menu) {
            v.listed.replace(a.models.lines(a.session.is_some()));
        }
        v.menu_size.set(size(a, menu));
    }
    if lists(menu) {
        return;
    }
    let to = place(p, v.menu_size.get(), floor);
    v.menu_at.set(to);
    grown(p, open, key(floor), to, fp::studio::POP_CORNER, BOX, |p| {
        if here {
            p.hit(Hit::Nothing, to.0, to.1, to.2, to.3);
        }
        inside(p, a, to, here);
    });
}

/// What stands in the box of the plus, which is at (x, y, w, h); `here`: it can be touched.
fn inside(p: &mut Pen, a: &Agent, (x, y, w, h): Box4, here: bool) {
    let entries = plus_entries(a);
    p.within((x, y + 1., w, h - 2.), |p| {
        for (n, e) in entries.iter().enumerate() {
            let y = y + PAD + ROW * n as f32;
            let tone = p.tone(&e.hit, (x + PAD, y, w - 2. * PAD, ROW));
            if tone > 0. {
                p.soft(x + PAD, y, w - 2. * PAD, ROW, fp::studio::POP_KEY_CORNER, lit(BOX, tone));
            }
            let mut left = x + 22.;
            if !e.sign.is_empty() {
                p.sign(e.sign, left, y + 13., 22., 1.6, INK);
                left += 36.;
            }
            p.line(super::pen::small(), &e.text, left, y + 14., x + w - 22. - left, INK);
            if here {
                p.hit(e.hit.clone(), x + PAD, y, w - 2. * PAD, ROW);
            }
        }
    });
}

/// Who answers: the field's first key grown large, over the field, as far as it is. Its lower edge is the key's own.
pub fn listed(p: &mut Pen, a: &Agent, floor: f32) {
    let v = p.view;
    let (open, menu) = (v.menu_in.get().value(), v.menu_was.get());
    if !lists(menu) || open <= 0.002 && !v.list_moves() {
        return;
    }
    let here = v.menu == menu;
    // (as the finger has it: a little lighter, and a little larger)
    let mut key = pill(p, floor);
    let how = v.touch.borrow().of(&Hit::Pick);
    key.fill = lit(KEY, how.tone);
    key.at = how.rect(key.at.0, key.at.1, key.at.2, key.at.3);
    let (lines, rooms) = (v.listed.borrow(), v.hard.borrow());
    let rows: Vec<f32> = lines.iter().map(|l| WHO + MORE * rooms.open(&l.choice)).collect();
    let ((x0, y0, w0, h0), w) = (key.at, WHO_W);
    // (where nothing can be set it says why, under the last of them)
    let note = why_none(p, a);
    let all = rows.iter().sum::<f32>().max(WHO) + note.len() as f32 * super::pen::small().line + if note.is_empty() { 0. } else { NOTE_IN } + 2. * PAD;
    let foot = y0 + h0;
    let high = all.min(foot - HIGHEST);
    // (words are written on whole pixels, and its upper edge goes with them)
    let top = fp::snap(foot - high);
    let to = (x0.min(LIST_END - w), top, w, foot - top);
    v.menu_at.set(to);
    let off = if here {
        let mut list = v.list.borrow_mut();
        list.resize(high - 2. * PAD, all - high);
        list.step(p.now);
        // (the one that answers is seen with its slider, in a list that is longer than its room, too: as far as its row has opened, as far has the list gone there)
        let went = rooms.went();
        if let Some(i) = lines.iter().position(|l| is_set(a, l)).filter(|_| went > 0. && !list.tracking() && !list.moving()) {
            let top = PAD + rows[..i].iter().sum::<f32>();
            let to = list.offset().max(top + rows[i] + SOFTENS - high).min(top - SOFTENS).clamp(0., (all - high).max(0.));
            let by = (to - list.offset()) * went;
            list.run(by);
        }
        fp::snap(list.offset())
    } else {
        fp::snap(v.list.borrow().offset())
    };
    let written = |p: &mut Pen, here: bool| {
        let top = foot - high + PAD - off;
        list(p, a, &lines, &rows, (to.0, top, w), here);
        for (n, line) in note.iter().enumerate() {
            p.line(super::pen::small(), line, to.0 + 28., fp::snap(top + rows.iter().sum::<f32>().max(WHO) + 4. + n as f32 * super::pen::small().line), w - 48., SOFT);
        }
        // (one that is higher than its box goes softly out of sight at both ends, into the box)
        let x = to.0;
        let edge = |p: &mut Pen, from: f32, to: f32, there: f32| {
            let (r, c) = (p.rect(x, from.min(to), w, (to - from).abs()), p.ink(BOX));
            for y in r.y0..r.y1 {
                let u = (y - r.y0) as f32 / r.height().max(1) as f32;
                let k = fp::spring::smoothstep(0., 1., if from < to { 1. - u } else { u });
                p.cv.blend_span_weight(y, r.x0, r.x1, c, (k * there * 256.) as u32);
            }
        };
        let gone = [off, all - high - off].map(fp::edges::there);
        if gone[0] > 0. {
            edge(p, to.1, to.1 + SOFTENS, gone[0]);
        }
        if gone[1] > 0. {
            edge(p, foot, foot - SOFTENS, gone[1]);
        }
    };
    if here {
        p.hit(Hit::Nothing, to.0, to.1, to.2, to.3);
    }
    // (on its way it is a picture, made again when something in it is another)
    let now = a.models.now().unwrap_or_default();
    let what = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        rows.iter().for_each(|r| r.to_bits().hash(&mut h));
        (off.to_bits(), note.len()).hash(&mut h);
        lines.iter().for_each(|l| (&l.name, &l.under, l.can, l.choice.is(&now)).hash(&mut h));
        h.finish()
    };
    if let Some(_body) = super::poured::draw(p, a, key, to, what, |p| written(p, false)) {
        #[cfg(test)]
        v.grew.set(Some(_body));
        if here {
            // (where a finger finds what, and nothing of it is drawn)
            let clip = p.cv.clip();
            p.cv.set_clip(Rect::new(0, 0, 0, 0));
            written(p, true);
            p.cv.set_clip(clip);
        }
    } else {
        #[cfg(test)]
        v.grew.set(Some(to));
        shaped(p, to, fp::studio::POP_CORNER, violet::corner::CURVE, BOX, |p| written(p, here));
    }
    if here {
        p.rolls(Roll::List, to.0, to.1, to.2, to.3);
    }
}

/// The row whose slider is open: that of the one that answers, or of the one that would in its place.
fn is_set(a: &Agent, l: &Line) -> bool {
    match a.models.instead() {
        Some(c) => l.choice.who == c.who && l.choice.model == c.model,
        None => l.choice.is(&a.models.now().unwrap_or_default()),
    }
}
/// Why nobody can say here how hard it thinks, in lines as wide as the list. None: one can, or the Mac is away and says nothing anyway.
fn why_none(p: &Pen, a: &Agent) -> Vec<String> {
    a.models.no_levels().filter(|_| a.session.is_some()).map_or(Vec::new(), |why| super::pen::wrap(p.f, super::pen::small(), why, WHO_W - 48.))
}
/// So much more room there is over and under those lines.
const NOTE_IN: f32 = 16.;

/// The rows of that list from `y` on, in its box `wide` wide with the left edge `x`: what one can choose, a line under it, and a check at the one that is, whose row
/// has the slider. `rows`: how high each of them is.
fn list(p: &mut Pen, a: &Agent, lines: &[Line], rows: &[f32], (x, y, wide): (f32, f32, f32), here: bool) {
    let now = a.models.now().unwrap_or_default();
    let (left, right) = (x + PAD, wide - 2. * PAD);
    let two = |p: &mut Pen, y: f32, name: &str, under: &str, room: f32, (c, soft): (u32, u32)| {
        // (one line alone stands in the middle of its row)
        let down = if under.is_empty() { 18. } else { 8. };
        p.line(super::pen::small(), name, x + 28., y + down, room, c);
        p.line(super::pen::small(), under, x + 28., y + 28., room, soft);
    };
    if lines.is_empty() {
        return two(p, y, "Your Mac is not there", "It says who can answer", wide - 48., (INK, SOFT));
    }
    let (rooms, mut next) = (p.view.hard.borrow(), y);
    for (l, high) in lines.iter().zip(rows) {
        // (all of a row on the same pixels)
        let (y, hit) = (fp::snap(next), Hit::Choose(l.choice.clone()));
        next += high;
        let tone = p.tone(&hit, (left, y, right, WHO));
        if tone > 0. {
            p.soft(left, y, right, WHO, fp::studio::POP_KEY_CORNER, lit(BOX, tone));
        }
        // (what was just chosen is marked, also in a list that stood there before)
        let on = l.choice.is(&now);
        // (it is as far from the end of its row as from its upper edge, and the words end 8 before it)
        let check = wide - PAD - (WHO - 20.) / 2. - 20.;
        two(p, y, &l.name, &l.under, if on { check - 6. } else { wide - 28. } - 28., if l.can { (INK, SOFT) } else { (HINT, HINT) });
        if on {
            p.sign("check", x + check, y + 18., 20., 1.8, if l.can { INK } else { HINT });
        }
        if here && l.can {
            p.hit(hit, left, y, right, WHO);
        }
        let (seen, under) = (part((high - WHO) / MORE, COMES, 1.), y + WHO);
        if let Some(slider) = rooms.slider(&l.choice).filter(|_| seen > 0.) {
            p.faded(seen * slider.there(), |p| super::hard::draw(p, slider, under + (MORE - super::hard::HIGH) / 2.));
            // (as wide as the list and as high as its room: a finger finds it there)
            if here && l.can && slider.known() && is_set(a, l) {
                p.hit(Hit::Level, x, under, wide, MORE);
            }
            if p.view.stirs.get() & HARD != 0 {
                p.lives(x, under, wide, MORE, 0);
            }
        }
    }
}
