//! The parts every page of a store is made of, drawn as the design has them (companion/mac/taste/os-store, version 8;
//! every length is measured there). Studio's own parts (crate::faceplate::studio) where it has them.
//!
//! Only these styles of type: names 17/22, words on a key 15/20, all else 14/20, thin 26/30 for a figure.
use super::blend;
use crate::{
    corner::{Cut, CURVE},
    faceplate::{self as fp, dark, focus, glint, marks, ring, studio as st, touch::Pressed, Style, Typography, SCALE},
    Canvas, Color, Rect,
};
use std::{cell::RefCell, rc::Rc};

pub const INK: Color = 0xFF000000;
/// Black at 56 % and 44 % as they stand on the page and on a tile (the canvas prints in an opaque colour).
pub const SOFT: Color = 0xFF707070;
pub const FAINT: Color = 0xFF8F8F8F;
pub const SOFT_TILE: Color = 0xFF6A6A6A;
pub const PILL: Color = st::PILL;
pub const PILL_DOWN: Color = st::PILL_DOWN;
/// What the marker pictures are drawn in.
pub const MARK: Color = 0xFF1C1C1C;
/// What floats (the round keys, the places and the key at the foot) stands 12 in from the screen's sides, what scrolls
/// with the page (tiles, keys) 8.
pub const X: f32 = st::FOOT_SIDE;
pub const W: f32 = 360.0 - 2.0 * X;
pub const TX: f32 = st::EDGE;
pub const TW: f32 = 360.0 - 2.0 * TX;
/// Where words begin in a box of a page, and so much there is over the first line of them in one (studio.rs, "the rules of room").
pub const IN: f32 = st::COLUMN;
pub const OVER: f32 = 20.0;
/// The line box of a page's name, the round keys beside it, and where a page begins under them.
/// (27 December, the owner: "the icons at the top and the name almost touch the system icons, like battery and Wi-Fi: not good". They began where the line of the time ends, at 36.)
pub const NAME_Y: f32 = st::NAME_TOP;
pub const DISC_Y: f32 = st::HEAD_TOP;
/// What is as wide as the page and stands at its head (a search field) keeps 8 to the black round the front camera, which
/// ends at 36 (apps/open/topedge/src/liquid.rs `REST`).
pub const FIELD_Y: f32 = 44.0;
pub const BELOW: f32 = st::BELOW;
/// A row with two lines. Its sign is so large, or its face, and there the words beside those begin. What ends it, a key of 40, has as much room to its end as over it (`end_of`).
pub const ROW_H: f32 = st::ROW_H;
pub const ROW_SIGN: f32 = 34.0;
pub const FACE: f32 = 44.0;
pub const BY_SIGN: f32 = st::IN + ROW_SIGN + st::BESIDE;
pub const BY_FACE: f32 = (ROW_H - FACE) / 2.0 + FACE + st::BESIDE;
pub fn end_of(row: f32) -> f32 {
    (row - 40.0) / 2.0
}
/// Between tiles of a kind.
pub const GAP: f32 = st::GAP;

pub fn body() -> Style {
    Style { tracking_em: -0.0095, ..st::text_style() }
}
pub fn title() -> Style {
    fp::t().title
}
pub fn key_style() -> Style {
    Style { size: 15.0, line: 20.0, tracking_em: -0.008, ..st::text_style() }
}
/// A figure: 26/30, thin.
pub fn figure() -> Style {
    thin(26.0, 30.0)
}
pub fn thin(size: f32, line: f32) -> Style {
    Style { size, line, weight: 300, tracking_em: -0.02, ..st::text_style() }
}

pub fn words(cv: &mut Canvas, f: &Typography, text: &str, x: f32, top: f32, w: f32, ink: Color) {
    fp::parts::one_line(cv, f, body(), text, x, top, w, ink);
}
pub fn mid(cv: &mut Canvas, f: &Typography, style: Style, text: &str, cx: f32, top: f32, ink: Color) {
    let w = f.width(style, text);
    f.label(cv, style, text, ((cx - w / 2.0) * SCALE).round() / SCALE, top, ink);
}
pub fn wrap(f: &Typography, text: &str, w: f32) -> Vec<String> {
    fp::parts::wrap(f, body(), text, w)
}

/// `text` on one line `w` wide. What does not fit goes by whole words: "Steer through red…".
pub fn short(f: &Typography, text: &str, w: f32) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut cut = line.as_str();
    while f.width(body(), &line) > w {
        let Some(at) = cut.rfind(' ') else { return f.fit(body(), &line, w) };
        cut = cut[..at].trim_end_matches([',', ';', ':', '.', ' ']);
        let less = format!("{cut}…");
        if f.width(body(), &less) <= w {
            return less;
        }
    }
    line
}

/// A paragraph as `text-wrap: pretty` sets it: no word stands alone in its last line.
pub fn pretty(f: &Typography, text: &str, w: f32) -> Vec<String> {
    let mut lines = wrap(f, text, w);
    if let [.., before, last] = lines.as_mut_slice() {
        if !last.is_empty() && !last.contains(' ') && before.split(' ').count() > 2 {
            let at = before.rfind(' ').unwrap_or(0);
            let more = format!("{} {last}", &before[at + 1..]);
            if f.width(body(), &more) <= w {
                before.truncate(at);
                *last = more;
            }
        }
    }
    lines
}

/// The same lines set as evenly as they can be (`text-wrap: balance`): no last word alone.
pub fn balanced(f: &Typography, text: &str, w: f32) -> Vec<String> {
    fp::parts::balanced(f, body(), text, w)
}

// ---------------------------------------------------------------- line signs

/// The runs of a line sign on its field of 24, as the canvas draws them (v8/parts.js `P7`).
fn runs(name: &str) -> Vec<Vec<(f32, f32)>> {
    let arc = |cx: f32, cy: f32, r: f32, from: f32, to: f32| -> Vec<(f32, f32)> {
        (0..=40).map(|i| (from + (to - from) * i as f32 / 40.0).to_radians()).map(|a| (cx + r * a.cos(), cy + r * a.sin())).collect()
    };
    let phone = |x: f32, y: f32, w: f32, h: f32, r: f32| -> Vec<(f32, f32)> {
        let mut p = arc(x + w - r, y + r, r, -90.0, 0.0);
        p.extend(arc(x + w - r, y + h - r, r, 0.0, 90.0));
        p.extend(arc(x + r, y + h - r, r, 90.0, 180.0));
        p.extend(arc(x + r, y + r, r, 180.0, 270.0));
        p.push(p[0]);
        p
    };
    match name {
        "left" => vec![vec![(14.5, 5.5), (8.0, 12.0), (14.5, 18.5)]],
        "right" => vec![vec![(9.5, 5.5), (16.0, 12.0), (9.5, 18.5)]],
        "down" => vec![vec![(5.5, 9.5), (12.0, 16.0), (18.5, 9.5)]],
        "plus" => vec![vec![(12.0, 5.0), (12.0, 19.0)], vec![(5.0, 12.0), (19.0, 12.0)]],
        "x" => vec![vec![(6.5, 6.5), (17.5, 17.5)], vec![(17.5, 6.5), (6.5, 17.5)]],
        "check" => vec![vec![(5.0, 12.5), (9.7, 17.2), (19.0, 7.5)]],
        "get" => vec![vec![(12.0, 4.5), (12.0, 15.5)], vec![(7.0, 11.0), (12.0, 16.0), (17.0, 11.0)], vec![(5.0, 20.0), (19.0, 20.0)]],
        "put" => vec![vec![(12.0, 16.0), (12.0, 4.8)], vec![(7.0, 9.5), (12.0, 4.5), (17.0, 9.5)], vec![(5.0, 20.0), (19.0, 20.0)]],
        "undo" => vec![vec![(4.5, 5.0), (4.5, 10.0), (9.5, 10.0)], arc(12.06, 13.56, 8.0, 206.5, 526.0)],
        "turn" => vec![vec![(19.5, 5.0), (19.5, 10.0), (14.5, 10.0)], arc(11.94, 13.56, 8.0, -26.5, -346.0)],
        // (three dots: a line of no length is as thick as it is wide)
        "more" => [5.0, 12.0, 19.0].iter().map(|&x| vec![(x, 12.0), (x, 12.0)]).collect(),
        "search" => vec![arc(10.8, 10.8, 6.3, 0.0, 360.0), vec![(15.6, 15.6), (20.0, 20.0)]],
        "bin" => vec![
            vec![(4.5, 7.0), (19.5, 7.0)],
            vec![(9.5, 7.0), (9.5, 4.5), (14.5, 4.5), (14.5, 7.0)],
            vec![(6.5, 7.0), (7.4, 20.0), (16.6, 20.0), (17.5, 7.0)],
            vec![(10.3, 11.0), (10.3, 16.5)],
            vec![(13.7, 11.0), (13.7, 16.5)],
        ],
        // (three steps, the middle one the highest)
        "ranks" => {
            let step = |x: f32, y: f32, end: f32, w: f32| -> Vec<(f32, f32)> {
                let mut side = arc(x + 1.0, y + 1.0, 1.0, 180.0, 270.0);
                side.insert(0, (x, end));
                side.push((x + w, y));
                side
            };
            let mirrored = |run: Vec<(f32, f32)>| run.into_iter().map(|(x, y)| (24.0 - x, y)).collect::<Vec<_>>();
            let mut middle = step(9.2, 7.1, 19.3, 2.8);
            middle.extend(mirrored(step(9.2, 7.1, 19.3, 2.8)).into_iter().rev());
            vec![vec![(3.9, 19.5), (20.1, 19.5)], step(5.4, 13.7, 19.3, 3.8), middle, mirrored(step(5.4, 10.9, 19.3, 3.8))]
        }
        "screen" => vec![phone(7.0, 3.5, 10.0, 17.0, 2.6), vec![(10.8, 17.7), (13.2, 17.7)]],
        "two" => vec![phone(4.0, 4.5, 6.6, 15.0, 2.0), phone(13.4, 4.5, 6.6, 15.0, 2.0)],
        "three" => [2.5, 9.5, 16.5].iter().map(|&x| phone(x, 6.0, 5.0, 12.0, 1.7)).collect(),
        _ => Vec::new(),
    }
}

/// How far (x, y) is from the nearest of `lines`.
fn from_lines(lines: &[Vec<(f32, f32)>], x: f32, y: f32) -> f32 {
    let mut near = f32::MAX;
    for line in lines {
        for w in line.windows(2) {
            let ((ax, ay), (bx, by)) = (w[0], w[1]);
            let (dx, dy) = (bx - ax, by - ay);
            let l = dx * dx + dy * dy;
            let t = if l > 0.0 { (((x - ax) * dx + (y - ay) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
            near = near.min((x - ax - t * dx).powi(2) + (y - ay - t * dy).powi(2));
        }
    }
    near.sqrt()
}

/// A drawing kept as how much of each pixel it covers: made once, then laid down in any ink.
struct Shape {
    x: i32,
    y: i32,
    w: usize,
    cover: Vec<u8>,
}
impl Shape {
    fn lay(&self, cv: &mut Canvas, x: i32, y: i32, ink: Color) {
        for (row, line) in self.cover.chunks_exact(self.w).enumerate() {
            cv.blend_row(x + self.x, y + self.y + row as i32, line, ink);
        }
    }
}

type Kept<K> = RefCell<Vec<(K, Rc<Shape>)>>;
/// The shape kept under `key`, made when it is not there; as many as `most` are kept, the last used.
fn kept<K: PartialEq>(all: &'static std::thread::LocalKey<Kept<K>>, most: usize, key: K, make: impl FnOnce(&K) -> Shape) -> Rc<Shape> {
    all.with(|all| {
        let mut all = all.borrow_mut();
        if let Some(at) = all.iter().position(|(k, _)| *k == key) {
            let hit = all.remove(at);
            let shape = hit.1.clone();
            all.push(hit);
            return shape;
        }
        if all.len() >= most {
            all.remove(0);
        }
        let shape = Rc::new(make(&key));
        all.push((key, shape.clone()));
        shape
    })
}

/// A line sign, `side` across at (x, y), its line `width` points thick.
pub fn icon(cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, width: f32, ink: Color) {
    icon_at(cv, name, [(x * SCALE).round(), (y * SCALE).round()], side, width, ink);
}
/// The same with its middle at (cx, cy), whatever its size: the sign of a key that gives in under a finger. (Put down by its left and top on whole
/// pixels it went to one side by half a pixel, and back: one that is 39 pixels across has no pixel in its middle. The owner, 26 December: "has a pixel
/// shift on the plus icon".)
pub fn icon_about(cv: &mut Canvas, name: &str, [cx, cy]: [f32; 2], side: f32, width: f32, ink: Color) {
    icon_at(cv, name, [cx, cy].map(|m| (m - side / 2.0) * SCALE), side, width, ink);
}
/// Its left and top in device pixels, to a quarter of one.
fn icon_at(cv: &mut Canvas, name: &str, at: [f32; 2], side: f32, width: f32, ink: Color) {
    thread_local!(static ICONS: Kept<(String, [u32; 4])> = const { RefCell::new(Vec::new()) });
    let quarters = at.map(|v| (v * 4.0).round() as i32);
    // (one that begins between two pixels is a drawing of its own)
    let within = quarters.map(|q| q.rem_euclid(4) as u32);
    let shape = kept(&ICONS, 40, (name.to_string(), [(side * 16.0) as u32, (width * 16.0) as u32, within[0], within[1]]), |_| {
        let (k, half, px) = (side * SCALE / 24.0, width * SCALE / 2.0, (side * SCALE).ceil() as i32 + 5);
        let [dx, dy] = within.map(|q| q as f32 / 4.0);
        let lines: Vec<Vec<(f32, f32)>> = runs(name).into_iter().map(|r| r.into_iter().map(|(a, b)| (a * k + dx, b * k + dy)).collect()).collect();
        let at = |i: i32| (i - 2) as f32 + 0.5;
        let cover = (0..px * px).map(|i| ((0.5 + half - from_lines(&lines, at(i % px), at(i / px))).clamp(0.0, 1.0) * 255.0 + 0.5) as u8).collect();
        Shape { x: -2, y: -2, w: px as usize, cover }
    });
    shape.lay(cv, quarters[0].div_euclid(4), quarters[1].div_euclid(4), ink);
}

// ---------------------------------------------------------------- the marker's signs

/// The sizes (px) the signs of the stores are there at: a row's, whose film is its boil, and a tile's, which draws itself
/// first (tools/render_signs.mjs); and that of one in a key, which does that too. Any other size is one of the first two scaled.
const IN_KEY: u16 = 56;
const SMALL: u16 = 76;
const LARGE: u16 = 120;

/// Which of a sign's `n` last frames is to be seen `t` seconds after it was drawn. A hand that draws holds still sooner or later: a
/// sign moves at most six times a second, for two seconds, and then rests (the owner, 25 December: "some wiggle too fast and too
/// strong"; how far its points go is settled where it is made, tools/render_signs.mjs).
pub fn boils(t: f64, n: usize) -> usize {
    if t < 0.0 || t >= BOILS || n < 2 { 0 } else { ((t * STEPS) as usize) % n }
}
pub const STEPS: f64 = 6.0;
pub const BOILS: f64 = 2.0;
/// By then every sign has drawn itself (seven frames, ten a second) and moved, and rests.
pub const RESTS: f64 = DRAWS + BOILS + 0.2;

/// Whether the phone has this sign.
pub fn has_sign(name: &str) -> bool {
    marks::pixels::frames(name, SMALL as f32) > 0
}

/// What the sign of application `id`, which is called `name`, is called wherever a sign has a name: the same one Home has for it (faceplate/initial.rs says which that is).
pub fn of_app(id: &str, name: &str) -> String {
    fp::initial::of_app(id, name)
}
/// What `name` is called among the signs. None: it is an application's, and drawn already, at rest: its owner drew it, or it is one of Home's, which are there for Home's sizes alone.
fn app_sign(cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, ink: Color) -> Option<String> {
    match fp::initial::Is::of(name) {
        fp::initial::Is::Own(id) => {
            fp::picture(cv, &id, 0, x, y, side, (fp::Hold::Centre, fp::Hold::Centre), ink, None);
            None
        }
        fp::initial::Is::Drawn(sign) if name.starts_with("app:") && !has_sign(&sign) => (!marks::draw(cv, &sign, 0, (x * SCALE).round(), (y * SCALE).round(), side * SCALE, ink)).then_some(sign),
        fp::initial::Is::Drawn(sign) => Some(sign),
    }
}

/// The sign of a phone that has no picture, `blur` points out of focus as a picture would be. If it is still being drawn (`t`, as in
/// `sign`) that goes on; then it rests.
#[allow(clippy::too_many_arguments)]
pub fn sign_out_of_focus(cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, blur: f32, t: f64, ink: Color) {
    let rests = t >= DRAWN as f64 / PER_SECOND;
    if super::pics::step(blur) == 0 {
        return sign(cv, name, x, y, side, t, rests, ink);
    }
    focus::soft(cv, st::rect(x - 4.0, y - 4.0, side + 8.0, side + 8.0), blur, 1.0, ink, |own, dx, dy| {
        sign(own, name, x + dx as f32 / SCALE, y + dy as f32 / SCALE, side, t, rests, 0xFFFFFFFF);
    });
}
/// A sign is drawn in so many pictures, and so many of them a second.
const DRAWN: usize = 7;
const PER_SECOND: f64 = 10.0;
/// So long that takes, in seconds: `sign` that much later begins with the whole sign, where it says what a page is about.
pub const DRAWS: f64 = DRAWN as f64 / PER_SECOND;

/// A sign of the marker, `side` across at (x, y): its film while `t` (seconds since the page came up) runs, drawn once
/// and then a slow boil; `still` shows it at rest. A sign this phone does not know is the store's own. "loop/home" is the one of that
/// icon set, whichever is on the phone (marks.rs `worn`).
pub fn sign(cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, t: f64, still: bool, ink: Color) {
    let Some(name) = app_sign(cv, name, x, y, side, ink) else { return };
    let px = side * SCALE;
    let from = if px == IN_KEY as f32 && marks::pixels::frames(&name, px) > 0 { IN_KEY } else if px > 90.0 && marks::pixels::frames(&name, LARGE as f32) > 0 { LARGE } else { SMALL };
    let name = if has_sign(&name) { name.as_str() } else { "system" };
    let n = marks::pixels::frames(name, from as f32);
    if n == 0 {
        return;
    }
    let drawn = if n >= DRAWN { DRAWN } else { 0 };
    let k = (t * PER_SECOND) as usize;
    let frame = (if still { drawn } else if k < drawn { k } else { drawn + boils(t - drawn as f64 / PER_SECOND, n - drawn) }).min(n - 1);
    let (x, y) = ((x * SCALE).round(), (y * SCALE).round());
    if px == from as f32 {
        marks::pixels::draw(cv, name, frame, x, y, px, ink);
    } else {
        marks::pixels::draw_scaled(cv, name, frame, x, y, px, from, ink);
    }
}

/// The marker's star, its middle at (cx, cy) and `side` across, `full` from 0 (its line alone) to 1 (given); `size` 1 at rest.
///
/// It fills from its middle, and full it is one shape: a drawing of its own whose edge is the outer edge of that line (`starred`,
/// tools/render_signs.mjs). On the way there the two are laid as one, so nothing is to be seen where they meet. (The owner, 25
/// December: "is not filling perfectly but has edged lines on its filled out design". It was a fan of triangles with a line on it.)
pub fn star(cv: &mut Canvas, cx: f32, cy: f32, side: f32, full: f32, size: f32, t: f64, still: bool) {
    let px = (side * SCALE).round();
    let n = marks::pixels::frames("star", px).max(1);
    let frame = if still { 0 } else { boils(t, n) };
    let (x, y) = ((cx * SCALE - px / 2.0).round(), (cy * SCALE - px / 2.0).round());
    let parts: &[(&str, f32)] = if full >= 0.999 { &[("starred", size)] } else if full <= 0.001 { &[("star", size)] } else { &[("star", size), ("starred", size * full)] };
    marks::pixels::draw_one(cv, parts, frame, x, y, px, STAR_MIDDLE, MARK);
}
/// The middle of the star in its box (it stands a little lower than the box's).
const STAR_MIDDLE: (f32, f32) = (0.5, 0.52);

// ---------------------------------------------------------------- keys

/// A disc 44 across with a line sign of 20: grey on a page, a key of the dark scale on a black one (`dark`). It grows under a finger, and
/// its sign with it. Whatever runs under it, it keeps its grey (the owner, 28 December: "changes colour on scroll" was a fault).
pub fn disc(cv: &mut Canvas, x: f32, y: f32, name: &str, pressed: Pressed, dark: bool) {
    let (cx, cy, r) = pressed.circle(x + 22.0, y + 22.0, 22.0);
    let (rest, down, ink) = if dark { (dark::KEY, dark::DOWN, dark::WORDS) } else { (st::TILE, st::CHOSEN, INK) };
    cv.circle(cx * SCALE, cy * SCALE, r * SCALE, st::pressed_fill(rest, down, pressed.tone));
    // (of quarter points only: each size of a sign is worked out once and kept. A dot is as large as its line is thick)
    let side = (20.0 * pressed.scale(44.0, 44.0) * 4.0).round() / 4.0;
    let [dx, dy] = beside(name).map(|by| by * side / 24.0);
    icon_about(cv, name, [cx + dx, cy + dy], side, if name == "more" { 3.0 } else { 1.6 }, ink);
}
/// How far a sign has to go, on its field of 24, for its middle to be in the middle of a round key. (28 December, the owner of the two keys at the head of a note: "right side padding on the delete, not left side edge padding on the back
/// circle return button is not good". Both stand 12 from the glass's edge; but the arrow was drawn more than half a point to the left in its own.)
fn beside(name: &str) -> [f32; 2] {
    thread_local!(static BESIDE: RefCell<Vec<(String, [f32; 2])>> = const { RefCell::new(Vec::new()) });
    BESIDE.with_borrow_mut(|all| {
        if let Some(b) = all.iter().find(|b| b.0 == name) {
            return b.1;
        }
        let ends = runs(name).into_iter().flatten().fold([24.0f32, 24.0, 0.0, 0.0], |e, (x, y)| [e[0].min(x), e[1].min(y), e[2].max(x), e[3].max(y)]);
        let by = if ends[0] > ends[2] { [0.0; 2] } else { [12.0 - (ends[0] + ends[2]) / 2.0, 12.0 - (ends[1] + ends[3]) / 2.0] };
        all.push((name.into(), by));
        by
    })
}

/// The words in a capsule begin where its straight line does: half its height from its end (docs/design/os-store/v22.md, "Containers").
pub const PILL_IN: f32 = 20.0;
const CAPSULE_IN: f32 = 22.0;

/// The capsule at the end of a row, its right end at `right`: 40 high, its word and nothing else. How wide it is.
pub fn pill(cv: &mut Canvas, f: &Typography, right: f32, y: f32, word: &str, pressed: Pressed) -> f32 {
    let w = pill_width(f, word);
    let (x, top, wide, high) = pressed.rect(right - w, y, w, 40.0);
    cv.round_rect(st::rect(x, top, wide, high), high / 2.0 * SCALE, st::pressed_fill(PILL, PILL_DOWN, pressed.tone));
    f.label(cv, body(), word, right - w + PILL_IN, y + 10.0, INK);
    w
}
/// The same where it is the one thing to do: black, and white in the dark.
pub fn pill_black(cv: &mut Canvas, f: &Typography, right: f32, y: f32, word: &str, pressed: Pressed) {
    let (w, look) = (pill_width(f, word), Look::DARK);
    let (x, top, wide, high) = pressed.rect(right - w, y, w, 40.0);
    cv.round_rect(st::rect(x, top, wide, high), high / 2.0 * SCALE, st::pressed_fill(look.rest, look.down, pressed.tone));
    f.label(cv, body(), word, right - w + PILL_IN, y + 10.0, look.ink);
}
pub fn pill_width(f: &Typography, word: &str) -> f32 {
    (f.width(body(), word) * SCALE).round() / SCALE + 2.0 * PILL_IN
}
/// The same capsule while what it fetches comes: how much of it is there, and a light on its way through that, `lit` seconds after the
/// page came up. How wide it is: always as wide.
pub fn pill_share(cv: &mut Canvas, f: &Typography, right: f32, y: f32, share: f32, lit: f64) -> f32 {
    let (style, text) = (body(), format!("{:.0}%", share.clamp(0.0, 1.0) * 100.0));
    let (w, wide) = (pill_width(f, "100%"), figures_width(f, style, &text));
    cv.round_rect(st::rect(right - w, y, w, 40.0), 20.0 * SCALE, PILL);
    let from = right - (w + wide) / 2.0;
    figures(f, style, &text, |one, x| glint::draw_part(cv, f, style, one, from + x, y + 10.0, crate::mix(INK, PILL, QUIET), INK, lit, (from, wide)));
    w
}
/// How much of its ground there is in what is quiet on a key: 56 % of its ink are left, as of the words on a page that stand behind others.
pub const QUIET: f32 = 0.44;

/// A word in a corner of the page (Edit, Done): a capsule 44 high, black where it is what one came for.
#[allow(clippy::too_many_arguments)]
pub fn capsule(cv: &mut Canvas, f: &Typography, right: f32, y: f32, word: &str, dark: bool, off: bool, pressed: Pressed) {
    let w = capsule_width(f, word);
    let (rest, down, ink) = if off { (st::TILE, st::TILE, FAINT) } else if dark { (st::KEY, st::KEY_PRESSED, st::ON_KEY) } else { (st::TILE, st::CHOSEN, INK) };
    let (x, top, wide, high) = pressed.rect(right - w, y, w, 44.0);
    cv.round_rect(st::rect(x, top, wide, high), high / 2.0 * SCALE, st::pressed_fill(rest, down, pressed.tone));
    f.label(cv, key_style(), word, right - w + CAPSULE_IN, y + 12.0, ink);
}
pub fn capsule_width(f: &Typography, word: &str) -> f32 {
    (f.width(key_style(), word) * SCALE).round() / SCALE + 2.0 * CAPSULE_IN
}

/// What a key says: a word, and before it a sign or Violet's ring (a key that hands work to her).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Says {
    pub word: String,
    pub icon: &'static str,
    pub ring: bool,
}
impl Says {
    pub fn word(word: impl Into<String>) -> Says {
        Says { word: word.into(), icon: "", ring: false }
    }
    pub fn icon(word: impl Into<String>, icon: &'static str) -> Says {
        Says { word: word.into(), icon, ring: false }
    }
    pub fn violet(word: impl Into<String>) -> Says {
        Says { word: word.into(), icon: "", ring: true }
    }
}

/// What a key is painted in.
#[derive(Clone, Copy)]
pub struct Look {
    pub rest: Color,
    pub down: Color,
    pub ink: Color,
}
impl Look {
    pub const DARK: Look = Look { rest: st::KEY, down: st::KEY_PRESSED, ink: st::ON_KEY };
    pub const LIGHT: Look = Look { rest: st::TILE, down: 0xFFE0E0E0, ink: INK };
    pub const OFF: Look = Look { ink: FAINT, ..Look::LIGHT };
    /// On a black page: the one key that matters, any other, and one that does nothing now.
    pub const WHITE: Look = Look { rest: dark::WHITE, down: dark::WHITE_DOWN, ink: INK };
    pub const NIGHT: Look = Look { rest: dark::KEY, down: dark::DOWN, ink: dark::WORDS };
    pub const NIGHT_OFF: Look = Look { rest: dark::KEY, down: dark::KEY, ink: dark::HINT };
}

/// How much of something is there that comes or goes (0 to 1), how far it is out of focus (points), and how large it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct There {
    pub seen: f32,
    pub blur: f32,
    pub size: f32,
}
impl There {
    pub const WHOLE: There = There { seen: 1.0, blur: 0.0, size: 1.0 };
    /// `there` of the way from nothing, `blur` out of focus and `small`, to its place.
    pub fn at(there: f32, blur: f32, small: f32) -> There {
        There { seen: there, blur: blur * (1.0 - there), size: small + (1.0 - small) * there }
    }
    /// The same as large as it is: words that take the place of others only get clear where they stand. (Of another size a line is other letters in every picture, and as it comes to rest all of
    /// them go to their pixels at once: "before settling, icons and text shift position by a few pixels", the owner, 27 December.)
    pub fn clear(there: f32, blur: f32) -> There {
        There::at(there, blur, 1.0)
    }
}

/// How large a key's sign is, and how far before the word it ends: half of what the words are high, as in every key that is lower (v22.md, "Containers", 4). Violet's ring has its own measures: ring.rs `in_key`.
const SIGN: f32 = 22.0;
const APART: f32 = 8.0;
/// The first letter of a word begins so far inside its own box.
const LETTER: f32 = 1.0;
/// The line box of what a key says, from its top.
const LINE: f32 = 21.5;

/// Where what a key says begins, and how much of it is the sign before the word: both together stand in its middle.
fn begins(f: &Typography, [x, _, w]: [f32; 3], says: &Says) -> (f32, f32) {
    if says.ring {
        return (ring::in_key(x, w, f.width(key_style(), &says.word)).1 - ring::KEY_AHEAD, ring::KEY_AHEAD);
    }
    let ahead = if says.icon.is_empty() { 0.0 } else { SIGN + APART - LETTER };
    (((x + (w - f.width(key_style(), &says.word) - ahead) / 2.0) * SCALE).round() / SCALE, ahead)
}
/// The middle of Violet's ring in a key at (x, y), `w` wide, that says `word`; and how large the box is that it moves in.
pub fn ring_at(f: &Typography, at: [f32; 3], word: &str) -> (f32, f32, f32) {
    (begins(f, at, &Says::violet(word)).0 + ring::KEY_WIDE / 2.0, at[1] + st::KEY_H / 2.0, ring::KEY_BOX)
}

/// A key, 63 high; `corner` st::FOOT_CORNER on a page and at its foot, st::POP_KEY_CORNER in a pop-up.
#[allow(clippy::too_many_arguments)]
pub fn key(cv: &mut Canvas, f: &Typography, at: [f32; 3], corner: f32, says: &Says, look: Look, pressed: Pressed, t: f64) {
    key_ground(cv, at, corner, look, pressed);
    key_words(cv, f, at, says, look.ink, t, There::WHOLE);
}
/// Its ground alone.
pub fn key_ground(cv: &mut Canvas, [x, y, w]: [f32; 3], corner: f32, look: Look, pressed: Pressed) {
    let (gx, gy, gw, gh) = pressed.rect(x, y, w, st::KEY_H);
    st::soft_key(cv, gx, gy, gw, gh, corner + pressed.over(w, st::KEY_H), st::pressed_fill(look.rest, look.down, pressed.tone));
}
/// What it says, alone: the sign and the word together in its middle.
#[allow(clippy::too_many_arguments)]
pub fn key_words(cv: &mut Canvas, f: &Typography, at: [f32; 3], says: &Says, ink: Color, t: f64, there: There) {
    let style = key_style();
    let (left, ahead) = begins(f, at, says);
    let y = at[1];
    if there == There::WHOLE {
        if says.ring {
            ring::draw_in_key(cv, left + ring::KEY_WIDE / 2.0, y + st::KEY_H / 2.0, t, ink);
        } else if ahead > 0.0 {
            icon(cv, says.icon, left, y + (st::KEY_H - SIGN) / 2.0, SIGN, 1.6, ink);
        }
        return f.label(cv, style, &says.word, left + ahead, y + LINE, ink);
    }
    // each part by itself, out of focus and about its own middle, one picture drawn out to its size
    if ahead > 0.0 {
        const ROOM: f32 = 28.0;
        let (cx, cy) = (left + if says.ring { ring::KEY_WIDE } else { SIGN } / 2.0, y + st::KEY_H / 2.0);
        focus::soft_sized(cv, st::rect(cx - ROOM, cy - ROOM, 2.0 * ROOM, 2.0 * ROOM), (there.blur, there.size), there.seen, ink, |own, dx, dy| {
            let (cx, cy) = (cx + dx as f32 / SCALE, cy + dy as f32 / SCALE);
            if says.ring { ring::draw_in_key(own, cx, cy, t, 0xFFFFFFFF) } else { icon(own, says.icon, cx - SIGN / 2.0, cy - SIGN / 2.0, SIGN, 1.6, 0xFFFFFFFF) }
        });
    }
    let wide = f.width(style, &says.word);
    line_out_of_focus(cv, [left + ahead, y, wide], ink, there, |own, dx, top| f.label(own, style, &says.word, left + ahead + dx, top, 0xFFFFFFFF));
}
/// A line of words that gets clear where it stands, `there` of it (`There::clear`): in every picture its letters are on the pixels they are on at rest.
#[allow(clippy::too_many_arguments)]
pub fn clear(cv: &mut Canvas, f: &Typography, style: Style, text: &str, x: f32, top: f32, ink: Color, there: There) {
    focus::line(cv, f, style, text, [x, top], (there.blur, there.seen), ink);
}
/// A line on a key at (x, y), so wide, out of focus and a little smaller: `draw` prints it in white as it stands at rest, so much to the right and at that height.
fn line_out_of_focus(cv: &mut Canvas, [x, y, wide]: [f32; 3], ink: Color, there: There, draw: impl FnOnce(&mut Canvas, f32, f32)) {
    let shift = cv.shift_y();
    focus::soft_sized(cv, st::rect(x - 2.0, y + LINE - 6.0, wide + 4.0, 32.0), (there.blur, there.size), there.seen, ink, |own, dx, dy| {
        own.shifted(shift + dy, |own| draw(own, dx as f32 / SCALE, y + LINE + dy as f32 / SCALE));
    });
}
/// The word a key says while something goes on: quiet, and a light on its way through it (faceplate/glint.rs), `lit` seconds after that began.
#[allow(clippy::too_many_arguments)]
pub fn key_light(cv: &mut Canvas, f: &Typography, at: [f32; 3], says: &Says, quiet: Color, light: Color, lit: f64) {
    glint::draw(cv, f, key_style(), &says.word, begins(f, at, says).0, at[1] + LINE, quiet, light, lit);
}
/// And how much of it is there, in figures that end at `right`, on the same line.
pub fn key_figure(cv: &mut Canvas, f: &Typography, [right, y]: [f32; 2], text: &str, ink: Color, there: There) {
    let (style, wide) = (key_style(), figures_width(f, key_style(), text));
    if there == There::WHOLE {
        figures(f, style, text, |one, x| f.label(cv, style, one, right - wide + x, y + LINE, ink));
        return;
    }
    line_out_of_focus(cv, [right - wide, y, wide], ink, there, |own, dx, top| {
        figures(f, style, text, |one, x| f.label(own, style, one, right - wide + x + dx, top, 0xFFFFFFFF));
    });
}

/// `text` letter by letter, where each begins in its line: all figures take the same room, so what counts does not shake.
/// How wide that is.
fn figures(f: &Typography, style: Style, text: &str, mut letter: impl FnMut(&str, f32)) -> f32 {
    let widest = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"].iter().map(|d| f.width(style, d)).fold(0.0, f32::max);
    text.chars().fold(0.0, |x, c| {
        let mut one = [0; 4];
        let one = &*c.encode_utf8(&mut one);
        let w = f.width(style, one);
        let room = if c.is_ascii_digit() { widest } else { w };
        letter(one, x + (room - w) / 2.0);
        x + room
    })
}
fn figures_width(f: &Typography, style: Style, text: &str) -> f32 {
    figures(f, style, text, |_, _| {})
}

/// How much of place `i` lies on the white tile that stands at `at`.
pub fn on_white(i: usize, at: f32) -> f32 {
    1.0 - (i as f32 - at).abs().min(1.0)
}

/// The places at the foot, from one side to the other.
pub fn places(cv: &mut Canvas, f: &Typography, y: f32, names: &[&str], at: f32) {
    bar(cv, f, X, y, W, names, at);
}

/// Words side by side, as wide as each other: a grey capsule `w` wide from `x`, a white one in it at `at` (a fraction while it
/// slides); a word turns black as the white comes under it. It lies on the page by itself, nothing white round it.
pub fn bar(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, names: &[&str], at: f32) {
    capsule_between(cv, x, x + w, y, st::PLACES_H, st::TILE, 1.0);
    let cell = (w - 8.0) / names.len() as f32;
    capsule_between(cv, x + 4.0 + cell * at, x + 4.0 + cell * (at + 1.0), y + 4.0, st::PLACES_H - 8.0, st::thumb(cv), 1.0);
    bar_words(cv, f, x, y, w, names, at, 1.0);
}

/// The words of a bar alone, `there` (0 to 1) how much of them is to be seen.
#[allow(clippy::too_many_arguments)]
pub fn bar_words(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, names: &[&str], at: f32, there: f32) {
    let cell = (w - 8.0) / names.len() as f32;
    for (i, name) in names.iter().enumerate() {
        if let Some(ink) = faint(crate::mix(SOFT_TILE, INK, on_white(i, at)), there) {
            mid(cv, f, body(), name, x + 4.0 + cell * (i as f32 + 0.5), y + 18.0, ink);
        }
    }
}

/// `ink` as far as it is there (0 to 1); None: nothing of it is.
pub fn faint(ink: Color, there: f32) -> Option<Color> {
    let a = (there.clamp(0.0, 1.0) * 255.0).round() as u32;
    (a > 0).then_some(a << 24 | ink & 0xFF_FFFF)
}

/// A capsule from one place to another, `h` high: it may change its length in every frame.
#[allow(clippy::too_many_arguments)]
pub fn capsule_between(cv: &mut Canvas, x0: f32, x1: f32, y: f32, h: f32, fill: Color, there: f32) {
    if there > 0.0 && x1 > x0 {
        cv.round_rect_alpha(st::rect(x0, y, x1 - x0, h), h / 2.0 * SCALE, fill, there);
    }
}
/// Where the white tile of a bar of `n`, `w` wide from `x`, stands while a finger is at `at`.
pub fn thumb_at(x: f32, w: f32, n: usize, at: f32) -> f32 {
    let cell = (w - 8.0) / n as f32;
    ((at - x - 4.0) / cell - 0.5).clamp(0.0, n as f32 - 1.0)
}

// ---------------------------------------------------------------- a question

/// One key of a pop-up.
pub struct Choice {
    pub says: Says,
    pub look: Look,
    pub pressed: Pressed,
}

/// How high a pop-up is with so many lines under its name and so many rows of keys.
pub fn pop_height(lines: usize, rows: usize) -> f32 {
    28.0 + 22.0 + 4.0 + 20.0 * lines as f32 + 24.0 + (st::KEY_H + GAP) * rows as f32 - GAP + st::POP_IN
}

/// Its words set evenly.
pub fn pop_lines(f: &Typography, text: &str) -> Vec<String> {
    balanced(f, text, TW - 2.0 * st::POP_IN - 48.0)
}

/// A pop-up over the page, `up` (0 to 1) of its way: it floats 8 from the left, the right and below, its keys 8 inside it;
/// a row may hold two of them, 8 apart. The page under it gets darker with it.
pub fn pop(cv: &mut Canvas, f: &Typography, up: f32, name: &str, lines: &[String], rows: Vec<Vec<Choice>>) {
    let h = pop_height(lines.len(), rows.len());
    fp::afar::over(cv, up);
    cv.above(|cv| {
        let y = st::pop(cv, h, up, st::GROUND);
        mid(cv, f, title(), name, 180.0, y + 28.0, INK);
        for (n, line) in lines.iter().enumerate() {
            mid(cv, f, body(), line, 180.0, y + 54.0 + 20.0 * n as f32, SOFT);
        }
        let first = y + h - st::POP_IN + GAP - (st::KEY_H + GAP) * rows.len() as f32;
        for (n, row) in rows.into_iter().enumerate() {
            let all = row.len() as f32;
            let w = (TW - 2.0 * st::POP_IN - GAP * (all - 1.0)) / all;
            for (i, c) in row.into_iter().enumerate() {
                key(cv, f, [TX + st::POP_IN + (w + GAP) * i as f32, first + (st::KEY_H + GAP) * n as f32, w], st::POP_KEY_CORNER, &c.says, c.look, c.pressed, 0.0);
            }
        }
    });
}

/// Where key `n` of a pop-up is that stands, counted row by row (`rows`: how many each holds): its left, top, width and height.
pub fn pop_place(rows: &[usize], n: usize) -> Option<[f32; 4]> {
    let first = 800.0 - 2.0 * st::POP_IN + GAP - (st::KEY_H + GAP) * rows.len() as f32;
    let (mut row, mut i) = (0, n);
    while i >= *rows.get(row)? {
        i -= rows[row];
        row += 1;
    }
    let w = (TW - 2.0 * st::POP_IN - GAP * (rows[row] as f32 - 1.0)) / rows[row] as f32;
    Some([TX + st::POP_IN + (w + GAP) * i as f32, first + (st::KEY_H + GAP) * row as f32, w, st::KEY_H])
}

/// What lies under a finger while a pop-up is up, its keys counted row by row (`rows`: how many each holds). Err: beside it.
pub fn pop_at(x: f32, y: f32, lines: usize, rows: &[usize]) -> Result<Option<usize>, ()> {
    let foot = 800.0 - st::POP_IN;
    if y < foot - pop_height(lines, rows.len()) || y >= foot || !(TX..TX + TW).contains(&x) {
        return Err(());
    }
    let first = foot - st::POP_IN + GAP - (st::KEY_H + GAP) * rows.len() as f32;
    let row = ((y - first) / (st::KEY_H + GAP)).floor();
    if row < 0.0 || row as usize >= rows.len() {
        return Ok(None);
    }
    let across = (((x - TX - st::POP_IN) / (TW - 2.0 * st::POP_IN)).clamp(0.0, 0.999) * rows[row as usize] as f32) as usize;
    Ok(Some(rows[..row as usize].iter().sum::<usize>() + across))
}

// ---------------------------------------------------------------- forks

/// One line of a tree: how deep it stands, 0 the first.
pub struct Branch<'a> {
    pub name: &'a str,
    pub by: &'a str,
    pub count: String,
    pub deep: usize,
    pub tone: f32,
}
pub const BRANCH_H: f32 = 64.0;
/// So much over the first and under the last of them: with what is in each it makes the room over words.
pub const BRANCH_IN: f32 = 8.0;
pub fn tree_height(rows: usize) -> f32 {
    2.0 * BRANCH_IN + BRANCH_H * rows as f32
}

/// How large the dot is that stands for a change, its line round it and all.
const DOT: f32 = 7.0;

/// The branches of a tree whose lines stand so deep, in the marker's hand (v8/stores.js `treeOf`).
fn branches(deep: &[u8]) -> Shape {
    let line = |i: usize| BRANCH_H * i as f32 + 32.0;
    let bend = |x: f32, y: f32, to: f32, on: f32| -> Vec<(f32, f32)> {
        let mut p: Vec<(f32, f32)> = (0..=12).map(|k| k as f32 / 12.0).map(|t| (x + t * t * (to - x), y - 20.0 + 20.0 * (2.0 * t - t * t))).collect();
        p.push((on, y));
        p
    };
    let (mut lines, mut dots) = (Vec::new(), Vec::new());
    if let Some(last) = deep.iter().rposition(|&d| d == 1) {
        lines.push(vec![(30.0, line(0)), (30.0, line(last) - 20.0)]);
    }
    let mut parent = 0;
    for (i, &d) in deep.iter().enumerate() {
        match d {
            1 => {
                lines.push(bend(30.0, line(i), 42.0, 44.0));
                parent = i;
            }
            2 => {
                lines.push(vec![(48.0, line(parent)), (48.0, line(i) - 20.0)]);
                lines.push(bend(48.0, line(i), 62.0, 74.0));
            }
            _ => {}
        }
        dots.push(([30.0, 48.0, 78.0][d.min(2) as usize], line(i)));
    }
    let (w, h) = ((90.0 * SCALE) as usize, (BRANCH_H * deep.len() as f32 * SCALE) as usize);
    let mut cover = vec![0u8; w * h];
    // (only near a line or a dot is there anything: the rest is not asked)
    let mut near = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let room = |v: f32, most: usize| ((v * SCALE).max(0.0) as usize).min(most);
        for py in room(y0 - 4.0, h)..room(y1 + 4.0, h) {
            for px in room(x0 - 4.0, w)..room(x1 + 4.0, w) {
                if cover[py * w + px] > 0 {
                    continue;
                }
                let (x, y) = ((px as f32 + 0.5) / SCALE, (py as f32 + 0.5) / SCALE);
                let dot = dots.iter().map(|d| (x - d.0).hypot(y - d.1) - DOT).fold(f32::MAX, f32::min);
                let far = dot.min(from_lines(&lines, x, y) - 1.5);
                cover[py * w + px] = ((0.5 - far * SCALE).clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    };
    for l in &lines {
        for s in l.windows(2) {
            near(s[0].0.min(s[1].0), s[0].1.min(s[1].1), s[0].0.max(s[1].0), s[0].1.max(s[1].1));
        }
    }
    for d in &dots {
        near(d.0 - DOT, d.1 - DOT, d.0 + DOT, d.1 + DOT);
    }
    Shape { x: 0, y: 0, w, cover }
}

/// Forks as what they are: a branch that leaves the line, in the marker's hand.
pub fn tree(cv: &mut Canvas, f: &Typography, y: f32, rows: &[Branch]) {
    thread_local!(static TREES: Kept<Vec<u8>> = const { RefCell::new(Vec::new()) });
    st::tile(cv, TX, y, TW, tree_height(rows.len()), st::TILE);
    let deep: Vec<u8> = rows.iter().map(|r| r.deep.min(2) as u8).collect();
    kept(&TREES, 3, deep, |d| branches(d)).lay(cv, ((TX + 4.0) * SCALE) as i32, ((y + BRANCH_IN) * SCALE).round() as i32, MARK);
    for (i, r) in rows.iter().enumerate() {
        let (x, top) = (TX + if r.deep == 2 { 98.0 } else { 68.0 }, y + BRANCH_IN + BRANCH_H * i as f32 + 12.0);
        let ink = |c: Color| crate::mix(c, st::TILE, r.tone * 0.4);
        let room = TX + TW - st::IN - x - if r.count.is_empty() { 0.0 } else { f.width(body(), &r.count) + 12.0 };
        words(cv, f, r.name, x, top, room, ink(INK));
        words(cv, f, r.by, x, top + 20.0, room, ink(SOFT_TILE));
        if !r.count.is_empty() {
            f.label_end(cv, body(), &r.count, TX + TW - st::IN, top + 10.0, ink(SOFT_TILE));
        }
    }
}

/// The turning arc of something that is going on, 24 across.
pub fn going(cv: &mut Canvas, x: f32, y: f32, t: f64) {
    let (cx, cy, s) = ((x + 12.0) * SCALE, (y + 12.0) * SCALE, SCALE);
    cv.ring(cx, cy, 9.0 * s, 1.5 * s, 0xFFD6D6D6);
    let a = (t * 5.2) as f32 % std::f32::consts::TAU;
    cv.arc(cx, cy, 9.0 * s, 1.5 * s, a, a + 1.57, INK);
}

/// What lies in a rect with soft corners goes `share` of the way into the page.
pub fn pale(cv: &mut Canvas, r: Rect, corner: f32, share: f32) {
    if share <= 0.0 {
        return;
    }
    let (cut, w, clip, ground) = (Cut::new(r, corner * SCALE, CURVE), (share.min(1.0) * 256.0) as u32, cv.clip(), cv.toned(st::GROUND));
    for y in r.y0.max(clip.y0)..r.y1.min(clip.y1) {
        let (a, b) = cut.whole(y);
        let (from, to, row) = (a.max(clip.x0), b.min(clip.x1), y as usize * cv.w);
        if from < to {
            blend::into(&mut cv.px[row + from as usize..row + to as usize], ground, w);
        }
        for x in (r.x0..a).chain(b..r.x1) {
            cv.blend(x, y, st::GROUND, share * cut.at(x, y) as f32 / 255.0);
        }
    }
}

#[cfg(test)]
mod tests {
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
}
