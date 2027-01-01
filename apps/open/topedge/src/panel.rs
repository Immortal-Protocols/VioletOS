//! What stands in what is pulled down: the control center (454 of the canvas; 590 and 592 since version 21).
//!
//! 25 December, the owner, of number 327: "I do like actually 327, but I don't like the bottom agent thing. I want a smoother edge to the
//! left and right, like we have on the power agent button". So the keys come first: four that switch something, all of them something that
//! happens at once (there was a fifth, that kept messages quiet: "for the control center we don't need the silent button", 27 December); under them the light and the sound; then what goes on and what was said. In the belly under them lies Violet's ring
//! (cloth.rs says where): touched or pulled on, all of it is hers.
//!
//! 26 December: "over the icons we can include a search bar, actually", which opens Home's own search; light and sound are lines again
//! instead of boxes, close to each other ("too big, I preferred 365, a line that gets thick, maybe a bit thicker"). All of it lies still where it stands; the
//! edge of the black goes over it (cloth.rs).
use crate::{
    arrange::{self, Item},
    cloth,
    controls::{self, Layout, Place, Does, ALL, COLS, LIGHT, NIGHT, ROWS, SOUND},
    draw::{cap, carry, clock_of, drain, figure, figure_width, icon, large, left_of, sign, two, words, Hit, Tones, BLACK, IN_TILE, T14, THIN26, WHITE},
    edge::{Edge, Stands, Tile, TILES},
    signs,
};
use violet::{
    faceplate::{self as fp, branch::{Liquid, Part}, dark, focus, ring, slider::{self, Slider}, spring::spring, spring::Motion, taken::{Side, Taken}, tokens::Spring, Typography, SCALE},
    top::{Say, What, With},
    Canvas, Rect,
};

pub const TILE_H: f32 = 66.0;
pub const GAP: f32 = 4.0;
/// From one tile to the next.
pub const PITCH: f32 = TILE_H + GAP;
const TILE_CORNER: f32 = 27.0;
/// A key in one of them.
const TILE_KEY: f32 = 36.0;
/// The light and the sound: a row of each (28 between two lines, and all of it is a finger's), its sign, where its line begins, and the room its figure has at the end.
const ROW: f32 = 45.0;
const SIGN: f32 = 24.0;
const LINE_X: f32 = SIGN + 14.0;
const FIGURE: f32 = 44.0;
/// The search over the keys: a capsule, so its sign stands a third of its height from its end, and the word 8 after that (docs/design/os-store/v22.md, "Containers").
const FIND_H: f32 = 44.0;
pub const FIND_IN: f32 = 14.0;
const FIND_SIGN: f32 = 20.0;
const FIND_WORD: f32 = FIND_IN + FIND_SIGN + 8.0;
/// The signs in its upper corners: in the row of the time and the charge, which stand there while this is up, and as light as those; no key round them. The plus is 13 wide as it is seen, the power sign 16.
const CORNER_Y: f32 = 22.0;
const CORNER: [f32; 2] = [21.0, 24.0];
const CORNER_WEIGHT: f32 = 1.8;
/// (a finger's: from the corner to so far beyond the sign's middle)
const CORNER_TAKES: f32 = 26.0;
/// Held, the power sign grows by so much until all of it goes black.
const CORNER_GROWS: f32 = 0.34;
/// How warm the night light is: a box as in a card, over the keys.
const WARM_H: f32 = slider::CARD.h;
/// The sign in a round key, and its line.
const IN_KEY: (f32, f32) = (26.0, 1.9);
const KEY: f32 = 56.0;
const FIND: f32 = 46.0;
/// Under the search, and between two rows of keys; between keys and a line (whose row has air of its own); and from what is lowest to what lies there.
const APART: f32 = 20.0;
const TO_LINE: f32 = 22.0;
const TO_TILES: f32 = 32.0;
/// So much of a line's row is under what one sees of it.
const UNDER_LINE: f32 = 10.0;

/// Where everything stands: from where on, how wide, how large a key is, and how far down each row begins. It is made of what is chosen (controls.rs); a row with nothing in it takes no room.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plan {
    pub x: f32,
    pub w: f32,
    pub key: f32,
    pub find: f32,
    rows: [f32; ROWS],
    /// Where the light and the sound are (the middle of each), and the key of the night light (its left and top).
    pub lines: [Option<f32>; 2],
    night: Option<(f32, f32)>,
    /// How far down the last of them goes; where the first of what lies there begins; and of how many of those there is room.
    none: f32,
    pub tiles: f32,
    pub most: usize,
}
/// As wide as the glass: 26 in from its sides; and the slim one: 16 in from its. The search and the keys are one group (20 between them), light and sound another (their signs 21 apart), what lies there the third: 32 between those, half as much
/// again as within. (12, 18 and 16 before: "a bit more padding and spacing", 27 December.)
const WIDE: (f32, f32) = (26.0, 308.0);
const SLIM: (f32, f32) = (47.0, 266.0);
/// Where in a row its line begins, and how long it is; the row given by where it begins and how wide it is.
pub fn line_in((x, w): (f32, f32)) -> (f32, f32) {
    (x + LINE_X, w - LINE_X - FIGURE)
}
/// Where everything stands in what is pulled down, as it is arranged.
pub fn plan_of(slim: bool, layout: &Layout) -> Plan {
    let (x, w) = if slim { SLIM } else { WIDE };
    let (mut y, mut before, mut rows) = (FIND + FIND_H, None, [0.0; ROWS]);
    for (row, top) in rows.iter_mut().enumerate() {
        let Some((what, _)) = layout.all().iter().find(|(_, p)| p.row == row) else { continue };
        let line = ALL[*what].is_line();
        *top = y + match (before, line) {
            (Some(true), true) => 0.0,
            (None | Some(false), false) => APART,
            _ => TO_LINE,
        };
        y = *top + if line { ROW } else { KEY };
        before = Some(line);
    }
    let none = y - if before == Some(true) { UNDER_LINE } else { 0.0 };
    let tiles = none + TO_TILES;
    let most = (((LOWEST - tiles - TILE_H) / PITCH).floor() as usize + 1).min(TILES);
    let mut plan = Plan { x, w, key: KEY, find: FIND, rows, lines: [None; 2], night: None, none, tiles, most };
    plan.lines = [LIGHT, SOUND].map(|n| layout.of(n).map(|p| plan.middle(&p)[1]));
    plan.night = layout.of(NIGHT).map(|p| (plan.column(p.col), rows[p.row]));
    plan
}
/// So far down what lies there goes at the most: her ring under it, and the page is still seen.
const LOWEST: f32 = 652.0;
/// The same as the phone comes.
#[cfg(test)]
pub fn plan(slim: bool) -> Plan {
    plan_of(slim, &Layout::default())
}

impl Plan {
    /// How far down the keys and `tiles` of what goes on reach (one that closes up is only a part of one): under that is only her ring.
    pub fn base(&self, tiles: f32) -> f32 {
        let (none, one, n) = (self.none, self.tiles + TILE_H, tiles.clamp(0.0, self.most as f32));
        if n < 1.0 { none + (one - none) * n } else { one + (n - 1.0) * PITCH }
    }
    /// The left of a place in a row.
    pub fn column(&self, col: usize) -> f32 {
        self.x + col as f32 * (self.w - self.key) / (COLS - 1) as f32
    }
    /// From one place in a row to the next.
    pub fn pitch(&self) -> f32 {
        self.column(1) - self.column(0)
    }
    /// The middle of what stands at a place (of a key that takes two, of the first of them): in use, and while they are arranged.
    pub fn middle(&self, p: &Place) -> [f32; 2] {
        if p.takes == COLS { [self.x + self.w / 2.0, self.rows[p.row] + ROW / 2.0] } else { [self.column(p.col) + self.key / 2.0, self.rows[p.row] + self.key / 2.0] }
    }
    pub fn arranged(&self, p: &Place) -> [f32; 2] {
        [self.middle(p)[0], arrange::TOP + p.row as f32 * arrange::PITCH + self.key / 2.0]
    }
    /// The place of that size that is nearest, among the first `rows`.
    pub fn nearest(&self, at: [f32; 2], takes: usize, rows: usize) -> Place {
        let far = |p: &Place| {
            let m = self.arranged(p);
            (m[0] - at[0]).hypot(m[1] - at[1])
        };
        let all = (0..rows.clamp(1, ROWS)).flat_map(|row| (0..=COLS - takes).map(move |col| Place { row, col, takes }));
        all.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(Place { row: 0, col: 0, takes })
    }
    /// The middle of the plus (0) and of the power sign (1), so that what is seen of each ends where the keys do.
    pub fn corner(&self, i: usize) -> (f32, f32) {
        (if i == 0 { self.x + 6.75 } else { self.x + self.w - 8.0 }, CORNER_Y)
    }
    /// Where a line begins, and how long it is.
    pub fn line(&self) -> (f32, f32) {
        line_in((self.x, self.w))
    }
}

/// What Violet does, for her ring.
pub fn she_does<'a>(lasting: impl Iterator<Item = &'a Say> + Clone) -> ring::Mode {
    let hers = |s: &&Say| s.open.ends_with("/agent") || s.sign.starts_with("ring") || s.sign.starts_with("made") || s.sign == "eye";
    let of = |what: fn(&What) -> bool| lasting.clone().filter(hers).filter(|s| what(&s.what)).last();
    // (a question before her work, and her work before a word)
    if of(|w| matches!(w, What::Ask { .. })).is_some() {
        return ring::Mode::Ask;
    }
    if of(|w| matches!(w, What::Note { share: Some(_), .. })).is_some() {
        return ring::Mode::Build;
    }
    match of(|w| matches!(w, What::Word { .. })).map(|s| &s.what) {
        Some(What::Word { word, with: With::Voice }) if word.starts_with("Talk") || word.starts_with("Speak") => ring::Mode::Speak,
        Some(What::Word { with: With::Voice, .. }) => ring::Mode::Listen,
        Some(_) => ring::Mode::Think,
        None => ring::Mode::Idle,
    }
}

const LIT: Spring = spring(0.26, 1.0);
/// A key held becomes a slider: its place first, its size after it.
const GOES: Spring = spring(0.18, 1.0);
const GROWS: Spring = spring(0.30, 1.0);

/// The power sign under a finger that stays, as long as that has to; and let go of.
const HELD: Spring = spring(0.80, 1.0);
const LETS_GO: Spring = spring(0.34, 0.80);

/// What of it moves by itself, and what must be drawn again.
pub struct Panel {
    /// All of it must be drawn again.
    pub stale: bool,
    pub drawn: bool,
    lit: [Motion; ALL.len()],
    /// Her ring; and by how much its clock is ahead of the edge's own (`ring::clock`: the ring on her page goes by the same).
    pub ring: ring::Ring,
    pub ahead: f64,
    /// The night light's key on its way to a slider.
    pub warm: (Motion, Motion),
    /// The power sign is held: how far.
    pub off: Motion,
    n: u64,
}
impl Default for Panel {
    fn default() -> Self {
        let still = || Motion::at(0.0);
        Panel { stale: false, drawn: false, lit: [still(); ALL.len()], ring: ring::Ring::new(ring::TALK_POINTS), ahead: 0.0, warm: (still(), still()), off: still(), n: 0 }
    }
}

impl Panel {
    pub fn count(&mut self) -> u64 {
        self.n += 1;
        self.n
    }
    /// It comes down.
    pub fn opened(&mut self) {
        (self.stale, self.drawn) = (true, false);
        self.warm = (Motion::at(0.0), Motion::at(0.0));
        self.off.set(0.0);
    }
    /// The night light's slider goes back into its key. (What rests is not set in motion: a spring told to go where it is moves for a
    /// frame, and all of it would not be at rest.)
    pub fn cool(&mut self) {
        for m in [&mut self.warm.0, &mut self.warm.1] {
            if m.value != 0.0 || m.moving() {
                m.aim(0.0);
            }
        }
    }
    pub fn light(&mut self, on: [bool; ALL.len()]) {
        for (m, on) in self.lit.iter_mut().zip(on) {
            let to = if on { 1.0 } else { 0.0 };
            if m.target != to {
                if self.drawn { m.aim(to) } else { m.set(to) }
            }
        }
    }
    pub fn step(&mut self, dt: f32, t: f64) {
        for m in &mut self.lit {
            if m.moving() {
                m.step(dt, &LIT, 0.01);
            }
        }
        if self.off.moving() {
            self.off.step(dt, if self.off.target > 0.0 { &HELD } else { &LETS_GO }, 0.002);
        }
        self.ring.advance_to(t + self.ahead);
        for (m, by) in [(&mut self.warm.0, &GOES), (&mut self.warm.1, &GROWS)] {
            if m.moving() {
                m.step(dt, by, 0.002);
            }
        }
    }
    pub fn moving(&self) -> bool {
        self.lit.iter().any(Motion::moving) || self.warm.0.moving() || self.warm.1.moving() || self.off.moving()
    }
}

/// Which of them are on, as the phone is.
pub fn switched(e: &Edge) -> [bool; ALL.len()] {
    use crate::phone::Radio;
    // A pending write or read is not an acknowledgement. Keep the last light.
    std::array::from_fn(|i| match ALL[i].does {
        Does::Wifi if e.facts.wifi == Radio::Pending => e.panel.lit[i].target > 0.0,
        Does::Bluetooth if e.facts.bluetooth == Radio::Pending => e.panel.lit[i].target > 0.0,
        Does::Wifi => e.facts.wifi == Radio::On,
        Does::Bluetooth => e.facts.bluetooth == Radio::On,
        Does::Night => e.facts.night,
        Does::Dark => e.facts.dark,
        Does::Silent => e.volume.level() <= 0.0,
        Does::Timer(_) => e.times(),
        Does::Violet("talk") => e.talks(),
        _ => false,
    })
}
/// Where the slider for the night light is, and how wide it has grown: out of the key that was held.
pub fn warm_at(e: &Edge) -> Option<(f32, f32, f32)> {
    let (place, size) = (e.panel.warm.0.value.clamp(0.0, 1.0), e.panel.warm.1.value.clamp(0.0, 1.0));
    let p = e.plan();
    p.night.filter(|_| size > 0.001 || e.panel.warm.1.target > 0.0).map(|(left, top)| {
        let w = WARM_H + (p.w - WARM_H) * size;
        let from = left + p.key / 2.0;
        let middle = from + (p.x + p.w / 2.0 - from) * place;
        // (its place goes ahead: it must not leave the black by it)
        ((middle - w / 2.0).clamp(p.x - 5.0, p.x + p.w + 5.0 - w), top + (p.key - WARM_H) / 2.0, w)
    })
}

/// A tile's own key: its word, or a pause.
fn tile_key(s: &Stands) -> Option<(&str, bool)> {
    let Stands::Said(s) = s else { return None };
    match &s.what {
        What::Note { key, light, .. } if !key.is_empty() => Some((key, *light)),
        What::Timer { .. } => Some(("Stop", false)),
        What::Music { playing, .. } => Some((if *playing { "pause" } else { "play" }, false)),
        What::Call { muted, .. } => Some((crate::card::mute_word(*muted), *muted)),
        What::Try { yes, .. } => Some((yes, true)),
        _ => None,
    }
}
fn is_icon(word: &str) -> bool {
    matches!(word, "pause" | "play")
}

pub fn hit(e: &Edge, x: f32, y: f32) -> Option<Hit> {
    let p = e.plan();
    // (her ring in the belly, and as much round it as a finger needs)
    let (base, first) = (e.full(), e.liquid.cloth.first());
    if y > base + 6.0 && y < first + 12.0 && (x - 180.0).abs() < 66.0 {
        return Some(Hit::Violet);
    }
    if y < p.find - 2.0 {
        let near = |i: usize| (x - p.corner(i).0) * if i == 0 { 1.0 } else { -1.0 } < CORNER_TAKES;
        return [Hit::More, Hit::Power].into_iter().enumerate().find(|(i, _)| near(*i)).map(|h| h.1);
    }
    if y > p.find - 6.0 && y < p.find + FIND_H + 5.0 && (p.x - 6.0..=p.x + p.w + 6.0).contains(&x) {
        return Some(Hit::Find);
    }
    if warm_at(e).is_some() && p.night.is_some_and(|(_, top)| y > top - 7.0 && y < top + p.key + 7.0) {
        return Some(Hit::Slide(2));
    }
    let key = |(what, at): &(usize, Place)| {
        let [mx, my] = p.middle(at);
        let second = (at.takes - 1) as f32 * p.pitch();
        (!ALL[*what].is_line() && (x - x.clamp(mx, mx + second)).abs() <= p.key / 2.0 + 3.5 && (y - my).abs() < p.key / 2.0 + 7.0).then_some(*what)
    };
    if let Some(what) = e.arrange.layout.all().iter().find_map(key) {
        return Some(Hit::Switch(what));
    }
    // (between two keys there is nothing)
    let beside = |(what, at): &(usize, Place)| !ALL[*what].is_line() && (y - p.middle(at)[1]).abs() < p.key / 2.0 + 7.0;
    if !(p.x - 8.0..=p.x + p.w + 8.0).contains(&x) || e.arrange.layout.all().iter().any(beside) {
        return None;
    }
    // (each of the two has all there is up to its neighbours: a finger needs 52)
    let line = p.lines.iter().enumerate().filter_map(|(n, at)| at.map(|at| (n, (y - at).abs()))).filter(|(_, far)| *far < 38.0).min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((n, _)) = line.filter(|_| y < p.tiles - 8.0) {
        return Some(Hit::Slide(n));
    }
    // (each where it is by now)
    let (tile, ..) = e.lying().find(|(_, at, there)| *there && *at < p.most as f32 * PITCH - 1.0 && (*at..at + PITCH).contains(&(y - p.tiles)))?;
    let key = tile_key(&tile.stands).filter(|_| tile.kept.is_none());
    Some(if key.is_some() && x > p.x + p.w - 84.0 { Hit::TileKey(tile.id) } else { Hit::Tile(tile.id) })
}

/// What is thrown out of what lies there goes under the edge of the black, to either side, and that keeps it for seven seconds: the glass's sides, or those of the slim one. (The owner, 27 December, late: "when you throw
/// something away, it gets saved on the liquid edge, and then to undo that you can click on that and pull it back"; "across all of these throw-away things where you slide something away". A tile was only gone.)
pub fn under(slim: bool) -> [Taken; 2] {
    let x = if slim { crate::liquid::HALF_W - cloth::SLIM_HALF } else { 0.0 };
    [Taken::at(Side::Left, x), Taken::at(Side::Right, 360.0 - x)].map(|t| t.black().round(TILE_CORNER))
}
/// The slim one's sides lean with a hand that pulls it: what comes out of them goes on a little beyond where they stand, so that no black comes between the two.
fn goes_beyond(cv: &mut Canvas, e: &Edge, clip: Rect) {
    const BY: usize = 16;
    if !e.liquid.cloth.slim {
        return;
    }
    let (left, right) = (((crate::liquid::HALF_W - cloth::SLIM_HALF) * SCALE) as usize, ((crate::liquid::HALF_W + cloth::SLIM_HALF) * SCALE) as usize);
    let room = clip.intersect(cv.bounds());
    if room.x0 > (left - BY) as i32 || room.x1 < (right + BY) as i32 {
        return;
    }
    for y in e.under.iter().flat_map(Taken::strips).flat_map(|r| r.y0.max(room.y0)..r.y1.min(room.y1)) {
        let row = &mut cv.px[y as usize * 720..][..720];
        let (a, b) = (row[left], row[right - 1]);
        row[left - BY..left].fill(a);
        row[right..right + BY].fill(b);
    }
}

/// The parts that change by themselves or under a finger, for a frame that draws no more than those.
pub fn moving(e: &Edge, beaten: bool) -> Vec<Rect> {
    let mut out = Vec::new();
    let mut add = |x: f32, y: f32, w: f32, h: f32| out.push(fp::bounds(x, y, w, h));
    let p = e.plan();
    // (while they are arranged all of it moves)
    if e.arrange.is() {
        let own = e.bright.changed() || e.volume.changed() || e.silences() || e.panel.lit.iter().any(Motion::moving);
        if own || e.liquid.cloth.settles() || e.arrange.all_stirs() {
            add(0.0, 0.0, 360.0, e.arrange.low);
            return out;
        }
        e.arrange.handles_stir(&p).for_each(|[x, y, w, h]| add(x, y, w, h));
        for h in e.pressed() {
            match h {
                Hit::Minus(what) => {
                    if let Some(i) = e.arrange.item(what) {
                        let ((x, y), r) = (e.arrange.minus(&p, i, i.at.map(|m| m.value)), arrange::MINUS.1 + MINUS_AIR + 1.0);
                        add(x - r, y - r, 2.0 * r, 2.0 * r);
                    }
                }
                Hit::Add => add(100.0, e.liquid.cloth.ring_rests() - 14.0, 160.0, 28.0),
                _ => {}
            }
        }
        return out;
    }
    for ((i, s), at) in [&e.bright, &e.volume].into_iter().enumerate().zip(p.lines) {
        if let Some(mid) = at.filter(|_| s.changed() || i == 1 && e.silences()) {
            add(p.x - 8.0, mid - ROW / 2.0, p.w + 16.0, ROW);
        }
    }
    let mut corner = |i: usize| {
        let (x, y) = p.corner(i);
        add(x - 24.0, y - 22.0, 48.0, 46.0);
    };
    if e.panel.off.moving() {
        corner(1);
    }
    let pressed = e.pressed();
    [Hit::More, Hit::Power].iter().enumerate().filter(|(_, h)| pressed.contains(h)).for_each(|(i, _)| corner(i));
    let warm = warm_at(e).is_some() || e.panel.warm.1.moving();
    let layout = &e.arrange.layout;
    let mut rows: Vec<usize> = layout.all().iter().filter(|(what, _)| e.panel.lit[*what].moving() || warm && *what == NIGHT || pressed.contains(&Hit::Switch(*what))).map(|(_, at)| at.row).collect();
    rows.dedup();
    for h in pressed {
        match h {
            Hit::Tile(_) | Hit::TileKey(_) => add(p.x - 14.0, p.tiles - 4.0, p.w + 28.0, p.most as f32 * PITCH + 8.0),
            Hit::Find => add(p.x - 4.0, p.find - 4.0, p.w + 8.0, FIND_H + 8.0),
            _ => {}
        }
    }
    for row in rows {
        add(p.x - 14.0, p.rows[row] - 9.0, p.w + 28.0, p.key + 18.0);
    }
    // (a tile a finger pushes is over all of the width: it goes to the edge)
    for (_, y, _) in e.lying().filter(|(t, _, there)| *there && (e.kept_comes(t.kept) || beaten && crate::card::beat(&t.stands, f64::MAX).is_some())) {
        add(0.0, p.tiles + y - 2.0, 360.0, TILE_H + 4.0);
    }
    if !e.stirred.is_empty() {
        out.push(e.stirred);
    }
    out
}

/// All that is pulled down, as far as `clip` asks for it.
pub fn draw(cv: &mut Canvas, f: &Typography, t: &Tones, e: &Edge, now: f64, clip: Rect) {
    cv.set_clip(clip);
    cv.fill(clip.intersect(cv.bounds()), BLACK);
    let within = |y: f32, h: f32| ((y - 10.0) * SCALE) < clip.y1 as f32 && ((y + h + 10.0) * SCALE) > clip.y0 as f32;
    let p = e.plan();
    // (what is not there while they are arranged, and how much of it there is)
    let rest = e.arrange.rest();
    if rest > 0.0 {
        if within(0.0, p.find - 10.0) {
            corners(cv, e, rest);
        }
        if within(p.find, FIND_H) {
            find(cv, f, t, e, rest);
        }
    }
    if e.arrange.is() {
        arranged(cv, f, t, e);
    } else {
        switches(cv, f, t, e, within);
        for ((what, s), mid) in [(("sun", 1.0), &e.bright), (("mute", e.silent()), &e.volume)].into_iter().zip(p.lines) {
            if let Some(mid) = mid.filter(|m| within(m - ROW / 2.0, ROW)) {
                line(cv, f, t, slider::THICK, (p.x, p.w), mid, what, s);
            }
        }
    }
    for (tl, y, there) in e.lying() {
        // (one more than there is room for gets clear as it comes up into the last place)
        let seen = tl.comes.value.clamp(0.0, 1.0) * (p.most as f32 - y / PITCH).clamp(0.0, 1.0) * rest;
        if there && seen > 0.0 && within(p.tiles + y, TILE_H) {
            tile(cv, f, t, tl, e, now, y, seen);
        }
    }
    // (those under a finger, or on their way, are taken from where they were just drawn)
    e.under.iter().for_each(|u| u.draw(cv));
    e.under.iter().for_each(|u| u.edge(cv));
    goes_beyond(cv, e, clip);
    cv.reset_clip();
}

/// The two plain signs in its corners. Pressed each is a little smaller and paler; the power sign grows under a finger that stays on it.
fn corners(cv: &mut Canvas, e: &Edge, seen: f32) {
    if e.arrange.is() {
        // (on its way: cut out once, and only its light is another)
        for (i, what) in ["plus", "power"].into_iter().enumerate() {
            let ink = violet::mix(WHITE, dark::SECOND, e.touch_of([Hit::More, Hit::Power][i]).tone);
            carried_sign(cv, what, (CORNER[i], CORNER_WEIGHT), 0.0, e.plan().corner(i), 1.0, seen, ink);
        }
        return;
    }
    for (i, (what, hit)) in [("plus", Hit::More), ("power", Hit::Power)].into_iter().enumerate() {
        let (k, (x, y)) = (e.touch_of(hit), e.plan().corner(i));
        let grown = if i == 1 { 1.0 + CORNER_GROWS * e.panel.off.value } else { 1.0 };
        let side = CORNER[i] * k.scale(CORNER[i], CORNER[i]) * grown;
        signs::draw(cv, what, x - side / 2.0, y - side / 2.0, side, CORNER_WEIGHT * grown.sqrt(), violet::mix(BLACK, violet::mix(WHITE, dark::SECOND, k.tone * (1.0 - e.panel.off.value.clamp(0.0, 1.0))), seen), 0.0);
    }
}
/// The search's field: its left, its top, how wide and how high it is under a finger, and its tone.
pub fn field(t: &Tones, e: &Edge) -> ([f32; 4], violet::Color) {
    let (p, k) = (e.plan(), e.touch_of(Hit::Find));
    let (x, y, w, h) = k.rect(p.x, p.find, p.w, FIND_H);
    ([x, y, w, h], violet::mix(t.tile, t.key, k.tone))
}
/// The search: touched, it goes to where Home's own stands (find.rs). (Its word is set as every field's of the phone is: it was a size larger, and would have had to be set anew on that way.)
fn find(cv: &mut Canvas, f: &Typography, t: &Tones, e: &Edge, seen: f32) {
    let (p, ([x, y, w, h], tile)) = (e.plan(), field(t, e));
    let of = |ink| violet::mix(BLACK, ink, seen);
    if e.arrange.is() {
        // (as `corners`)
        let r = FIND_H / 2.0;
        pill(cv, (p.x + r, p.x + p.w - r), p.find + r, r, of(tile));
        carried_sign(cv, "search", (FIND_SIGN, 1.8), 1.0, (p.x + FIND_IN + FIND_SIGN / 2.0, p.find + r), 1.0, seen, dark::WORDS);
        return cut("Search".into(), 60.0, 24.0, |own| f.label(own, fp::studio::text_style(), "Search", 2.0, 2.0, WHITE), |m| m.lay(cv, [(p.x + FIND_WORD - 2.0) * SCALE, (p.find + 10.0) * SCALE], seen, t.soft));
    }
    cv.round_rect(fp::bounds(x, y, w, h), h / 2.0 * SCALE, of(tile));
    icon(cv, "search", p.x + FIND_IN, p.find + 12.0, FIND_SIGN, 1.8, of(dark::WORDS));
    words(cv, f, fp::studio::text_style(), "Search", p.x + FIND_WORD, p.find + 12.0, p.w - FIND_WORD - FIND_H / 2.0, of(t.soft));
}

/// Light or sound: its sign (and how much of what can come to that is there: signs.rs), a line that is thick while a finger has it, and how much it is. The row is `w` wide from `left` on, `mid` its middle. Pulled past an
/// end the line gives, and what stands there goes along.
#[allow(clippy::too_many_arguments)]
pub fn line(cv: &mut Canvas, f: &Typography, t: &Tones, kind: slider::Kind, (x, w): (f32, f32), mid: f32, (what, full): (&str, f32), s: &Slider) {
    let (v, held, [left, right]) = (s.shown(), s.lit(), s.beside());
    let end = x + w;
    // (what is seen of the larger of the two signs begins where the keys and the boxes do: 2 in from its field)
    signs::draw(cv, what, x - 2.0 + left, mid - SIGN / 2.0, SIGN, 1.8, dark::WORDS, full);
    // (the volume has a card of its own too, where its line is shorter, and it is told how loud it is there while this is not pulled down: it is always as long as its place)
    let (x, long) = line_in((x, w));
    let mut s = s.clone();
    s.stands(kind, long);
    let tones = slider::Tones { empty: dark::KEY, full: WHITE, ink: WHITE, soft: t.soft, on: BLACK, grip: WHITE };
    s.draw(cv, f, x, mid - kind.h / 2.0, &tones, slider::Head::Nothing, "");
    let much = ((v * 100.0).round() as i32).to_string();
    let wide = figure_width(f, T14, &much);
    slider::beside(cv, (end - wide - 1.0, mid - 11.0, wide + 2.0), right, violet::mix(t.soft, dark::WORDS, held), |cv, dx, dy, ink| figure(cv, f, T14, &much, end - wide + dx, mid - 10.0 + dy, ink));
}

/// Her ring where the cloth has it, in the middle of a picture of its own (main.rs lays it down on whole pixels): how large, how much of it, and how far from that middle, right and down (a part of a device pixel).
pub fn her_ring(cv: &mut Canvas, e: &Edge, size: f32, seen: f32, room: Rect, [right, down]: [f32; 2]) {
    cv.set_clip(room);
    cv.fill(room, BLACK);
    let middle = cv.w as f32 / 2.0 / SCALE;
    e.panel.ring.draw_faint(cv, middle + right / SCALE, middle + down / SCALE, size, WHITE, seen);
    cv.reset_clip();
}
/// How far her dust reaches from the middle, a share of the ring's box: to its edge.
pub const REACH: f32 = 0.5;
/// The picture's side, in points.
pub const RING_ROOM: f32 = 2.0 * REACH * cloth::RING + 8.0;

fn switches(cv: &mut Canvas, f: &Typography, t: &Tones, e: &Edge, within: impl Fn(f32, f32) -> bool) {
    let p = e.plan();
    let warm = warm_at(e);
    // (while the light's slider is there the others in its row step back)
    let there = 1.0 - (e.panel.warm.1.value * 2.4).clamp(0.0, 1.0);
    let row = e.arrange.layout.of(NIGHT).map(|at| at.row);
    for (what, at) in e.arrange.layout.all().iter().filter(|(what, at)| !ALL[*what].is_line() && within(p.rows[at.row], p.key)) {
        let there = if row == Some(at.row) { there } else { 1.0 };
        if *what == NIGHT && warm.is_some() || there <= 0.01 {
            continue;
        }
        let (k, [mx, my]) = (e.touch_of(Hit::Switch(*what)), p.middle(at));
        let ((cx, cy, r), (ground, ink, lit)) = (k.circle(mx, my, p.key / 2.0), tones_of(t, e, *what, k.tone));
        let side = IN_KEY.0 * k.scale(p.key, p.key);
        if at.takes == controls::WIDE {
            // (it gives in as a whole, and its sign and its name stand where they do)
            Liquid::new(Part::pill_bent(cx + p.pitch() / 2.0, cy, p.pitch() + 2.0 * r, 2.0 * r, r, 2.0), 1.0).draw(cv, violet::mix(BLACK, ground, there), 0, 0);
            words(cv, f, T14, name_in(f, &p, *what), mx + NAME.0, my - 10.0, p.pitch(), violet::mix(BLACK, ink, there));
        } else {
            cv.circle(cx * SCALE, cy * SCALE, r * SCALE, violet::mix(BLACK, ground, there));
        }
        signs::draw(cv, ALL[*what].sign, cx - side / 2.0, cy - side / 2.0, side, IN_KEY.1, violet::mix(BLACK, ink, there), lit);
    }
    if let Some((x, y, _)) = warm {
        let k = ((e.panel.warm.1.value - 0.5) / 0.4).clamp(0.0, 1.0);
        warm_slider(cv, f, t, x, y, &e.warm, k);
    }
}
/// What stands in one that takes two places.
fn name_in(f: &Typography, p: &Plan, what: usize) -> &'static str {
    ALL[what].name(|word| f.width(T14, word) <= p.pitch() + p.key / 2.0 - NAME.0 - NAME.1)
}
/// The ground of a key and its sign, and how much of that is filled: as it is on, and under a finger. (Silent is on when its speaker is crossed out.)
fn tones_of(t: &Tones, e: &Edge, what: usize, down: f32) -> (violet::Color, violet::Color, f32) {
    let lit = e.panel.lit[what].value.clamp(0.0, 1.0);
    let ground = violet::mix(violet::mix(t.empty, dark::DOWN, down), violet::mix(WHITE, dark::WHITE_DOWN, down), lit);
    (ground, violet::mix(dark::WORDS, BLACK, lit), lit)
}
/// How warm the night light is. `k`: how much there is of its number yet.
fn warm_slider(cv: &mut Canvas, f: &Typography, t: &Tones, x: f32, y: f32, s: &Slider, k: f32) {
    let moon = |cv: &mut Canvas, x: f32, y: f32, ink| signs::draw(cv, "night", x - 3.0, y - 3.0, 26.0, 1.9, ink, 1.0);
    let tones = fp::slider::Tones { empty: dark::KEY, full: WHITE, ink: WHITE, soft: violet::mix(dark::KEY, t.soft, k), on: BLACK, grip: 0xFF80_8080 };
    let value = if k > 0.02 { ((s.shown() * 100.0).round() as i32).to_string() } else { String::new() };
    s.draw(cv, f, x, y, &tones, fp::slider::Head::Icon(&moon), &value);
}

/// Where a tile stands in a picture of its own, and how large that is (points).
const IN_OWN: (f32, f32) = (4.0, 2.0);
const OWN: (f32, f32) = (320.0, 70.0);
/// Those that are on their way, each drawn once: what it shows, and its picture.
type Own = Vec<(String, Canvas)>;
thread_local! {
    static WAYS: std::cell::RefCell<Own> = const { std::cell::RefCell::new(Vec::new()) };
}
/// Room for them, kept: new memory is dear in the middle of a movement.
pub fn warm() {
    WAYS.with(|w| w.borrow_mut().extend((0..=TILES).map(|_| (String::new(), Canvas::new((OWN.0 * SCALE) as usize, (OWN.1 * SCALE) as usize)))));
}

/// One of what lies there, `y` down from the first one's place, and how much of it there is. At rest it is drawn where it stands; on its way up into another's place it is drawn once and carried, so that it never goes in steps,
/// and its words never shift in it ("before settling, icons and text shift position by a few pixels", 27 December, late).
#[allow(clippy::too_many_arguments)]
fn tile(cv: &mut Canvas, f: &Typography, t: &Tones, tl: &Tile, e: &Edge, now: f64, y: f32, there: f32) {
    let p = e.plan();
    let pushed = e.under.iter().any(|u| u.has(tl.id));
    let (x, y) = (p.x, p.tiles + if pushed { fp::snap(y) } else { y });
    // (one that a finger pushes is on whole pixels: taken.rs has it as it is drawn here)
    if there >= 1.0 && (pushed || y.fract() == 0.0) {
        return tile_at(cv, f, t, tl, e, now, (x, y));
    }
    let held = [Hit::Tile(tl.id), Hit::TileKey(tl.id)].map(|h| e.touch_of(h));
    let beats = crate::card::beat(&tl.stands, f64::MAX).is_some() || e.kept_comes(tl.kept);
    // (and how wide it is: in the slim one all of it is narrower)
    let shows = format!("{} {} {:?} {} {:?} {} {}", p.w, tl.key, tl.stands, tl.at, held, tl.grown.is(), if beats { now } else { 0.0 });
    WAYS.with(|ways| {
        let ways = &mut *ways.borrow_mut();
        // (the one of it there is already, or the room that was used longest ago)
        let n = ways.iter().position(|w| w.0 == shows).unwrap_or(0);
        let mut own = if ways.is_empty() { (String::new(), Canvas::new((OWN.0 * SCALE) as usize, (OWN.1 * SCALE) as usize)) } else { ways.remove(n) };
        if own.0 != shows {
            own.1.px.fill(0);
            tile_at(&mut own.1, f, t, tl, e, now, IN_OWN);
            own.0 = shows;
        }
        carry(cv, &own.1, [(x - IN_OWN.0) * SCALE, (y - IN_OWN.1) * SCALE], (256.0 * there) as u32);
        ways.push(own);
    });
}
/// A tile, its left top at a whole point.
#[allow(clippy::too_many_arguments)]
fn tile_at(cv: &mut Canvas, f: &Typography, t: &Tones, tl: &Tile, e: &Edge, now: f64, (x, y): (f32, f32)) {
    let wide = e.plan().w;
    let [k, on_key] = [Hit::Tile(tl.id), Hit::TileKey(tl.id)].map(|h| e.touch_of(h));
    let (bx, by, bw, bh) = k.rect(x, y, wide, TILE_H);
    cv.soft_rect(fp::bounds(bx, by, bw, bh), TILE_CORNER * SCALE, violet::mix(t.tile, t.key, k.tone));
    let Stands::Said(s) = &tl.stands else { return };
    let row = y + 11.0;
    let mut right = x + wide - 20.0;
    match tile_key(&tl.stands) {
        // (it stays: a check in the place of its key)
        Some(_) if tl.kept.is_some() => {
            let there = tl.kept.map_or(1.0, |t| ((now - t) as f32 / crate::card::KEPT_COMES).clamp(0.0, 1.0));
            let mid = x + wide - TILE_H / 2.0;
            signs::draw(cv, "check", mid - 11.0, y + 22.0, 22.0, 1.9, WHITE, there);
            right = mid - 11.0 - 12.0;
        }
        Some((word, light)) => {
            let k = on_key;
            if is_icon(word) {
                // (what ends a row has as much room to its end as over and under it)
                let (side, mid) = (22.0 * k.scale(38.0, 38.0), x + wide - TILE_H / 2.0);
                signs::draw(cv, word, mid - side / 2.0, y + 33.0 - side / 2.0, side, 1.9, violet::mix(WHITE, t.soft, k.tone), 0.0);
                right = mid - 11.0 - 12.0;
            } else {
                let at = x + wide - (TILE_H - TILE_KEY) / 2.0;
                right = at - cap(cv, f, t, word, at, y + (TILE_H - TILE_KEY) / 2.0, TILE_KEY, light, k) - 12.0;
            }
        }
        None => {
            let say = match s.what {
                What::Note { share: Some(p), .. } | What::Word { with: With::Share(p), .. } => format!("{p}%"),
                What::Note { .. } => tl.at.clone(),
                _ => String::new(),
            };
            if !say.is_empty() {
                let w = figure_width(f, T14, &say);
                figure(cv, f, T14, &say, right - w, y + 23.0, t.soft);
                right -= w + 12.0;
            }
        }
    }
    let line_x = x + 66.0;
    match &s.what {
        What::Timer { end_ms, of_s } => {
            let ms = left_of(*end_ms);
            drain(cv, t, x + 33.0, y + 33.0, 13.0, 2.4, ms as f32 / (*of_s as f32 * 1000.0).max(1.0));
            large(cv, f, THIN26, &clock_of(ms), line_x, y + 18.0, WHITE);
        }
        What::Note { title, line, .. } | What::Music { title, line, .. } | What::Ask { title, line, .. } | What::Call { title, line, .. } => {
            let what = if s.sign.is_empty() { if matches!(s.what, What::Music { .. }) { "app:music" } else { "ring" } } else { &s.sign };
            sign(cv, f, t, what, title, (x + 33.0, y + 33.0, IN_TILE), (now, f64::MAX), tl.grown.is());
            two(cv, f, t, title, line, line_x, row, right - line_x);
        }
        // (no sign: "the icon there makes no sense". In the slim one there is no room for all of the line)
        What::Try { title, .. } => {
            let (all, room) = ("Until you lock the phone", right - x - 20.0);
            two(cv, f, t, title, if tl.kept.is_some() { "On your phone" } else if f.width(T14, all) <= room { all } else { "Until you lock it" }, x + 20.0, row, room);
        }
        What::Word { word, .. } => {
            sign(cv, f, t, if s.sign.is_empty() { "ring:think" } else { &s.sign }, word, (x + 33.0, y + 33.0, IN_TILE), (now, f64::MAX), tl.grown.is());
            two(cv, f, t, word, "", line_x, row, right - line_x);
        }
    }
}
/// All that lies there, with the edge's own beside it, and room for one more under the last of them.
pub fn tiles_area(e: &Edge) -> Rect {
    fp::bounds(0.0, e.plan().tiles - 24.0, 360.0, (TILES + 1) as f32 * PITCH + 22.0)
}

/// A sign that turns into another one, `k` of the way: the one goes out of focus and small, the other the other way.
#[allow(clippy::too_many_arguments, dead_code)]
pub fn turns(cv: &mut Canvas, from: &str, to: &str, (cx, cy): (f32, f32), side: f32, width: f32, ink: violet::Color, k: f32) {
    let k = k.clamp(0.0, 1.0);
    for (name, seen) in [(from, 1.0 - k), (to, k)] {
        if seen <= 0.0 {
            continue;
        }
        let s = side * (0.6 + 0.4 * seen);
        let room = fp::bounds(cx - side / 2.0 - 1.0, cy - side / 2.0 - 1.0, side + 2.0, side + 2.0);
        focus::soft(cv, room, 5.0 * (1.0 - seen), seen, ink, |own, dx, dy| signs::draw(own, name, cx - s / 2.0 + dx as f32 / SCALE, cy - s / 2.0 + dy as f32 / SCALE, s, width, WHITE, 0.0));
    }
}

// ---------------------------------------------------------------- while they are arranged (arrange.rs)

/// A line that is taken from its place lies in a body as wide as the row of keys, and round at its ends about the same middles as the first of those and the last. So its sign stands where theirs do: it goes in by so much, and its figure too.
const INTO_BODY: f32 = KEY / 2.0 - (SIGN / 2.0 - 2.0);
/// A key that takes two places: its name begins so far from the middle of its sign, and ends so far from its end.
const NAME: (f32, f32) = (19.0, 13.0);
/// Round a minus there is so much black, so that it is seen on a white key too; and round the key a finger has.
const MINUS_AIR: f32 = 2.5;
/// Held it is a little larger still.
const LIFTED: f32 = 0.06;

/// What is carried of a key or a line is cut out once, and laid down between two pixels: nothing of it is drawn anew on the way.
type Cut = Vec<(String, fp::carried::Mask)>;
thread_local! {
    static CUT: std::cell::RefCell<Cut> = const { std::cell::RefCell::new(Vec::new()) };
}
fn cut(name: String, w: f32, h: f32, draw: impl FnOnce(&mut Canvas), then: impl FnOnce(&fp::carried::Mask)) {
    CUT.with(|all| {
        let all = &mut *all.borrow_mut();
        let n = all.iter().position(|c| c.0 == name).unwrap_or_else(|| {
            if all.len() > 40 {
                all.remove(0);
            }
            all.push((name, fp::carried::Mask::of(Rect::new(0, 0, (w * SCALE) as i32, (h * SCALE) as i32), |cv, _, _| draw(cv))));
            all.len() - 1
        });
        then(&all[n].1);
    });
}
/// A sign with its middle at (x, y), `size` times as large as it is.
#[allow(clippy::too_many_arguments)]
fn carried_sign(cv: &mut Canvas, what: &'static str, (side, weight): (f32, f32), full: f32, (x, y): (f32, f32), size: f32, seen: f32, ink: violet::Color) {
    let half = side / 2.0 + 2.0;
    cut(format!("{what} {side} {weight} {full:.2}"), 2.0 * half, 2.0 * half, |own| signs::draw(own, what, 2.0, 2.0, side, weight, WHITE, full), |m| {
        m.lay_sized(cv, [half * SCALE; 2], size, [(x - half) * SCALE, (y - half) * SCALE], seen, ink);
    });
}

/// What is round at both its ends, about `from` and `to`: a key, a wide one, a line's body (points, and between two pixels too). Its inside is filled, and only its edge is asked how far it is.
fn pill(cv: &mut Canvas, (from, to): (f32, f32), y: f32, r: f32, ink: violet::Color) {
    let ([from, to, y, r], clip) = ([from, to, y, r].map(|v| v * SCALE), cv.clip());
    for py in ((y - r) as i32 - 1).max(clip.y0)..((y + r) as i32 + 2).min(clip.y1) {
        let down = py as f32 + 0.5 - y;
        let half = |r: f32| r * r - down * down;
        let (all, whole) = (half(r + 0.5), half(r - 0.5));
        if all <= 0.0 || r < 0.5 {
            continue;
        }
        let ends = |by: f32| ((from - by - 0.5).ceil() as i32, (to + by - 0.5).floor() as i32 + 1);
        let (x0, x1) = ends(all.sqrt());
        let (a, b) = if whole > 0.0 { ends(whole.sqrt()) } else { (x1, x1) };
        cv.fill(Rect::new(a, py, b, py + 1), ink);
        for px in (x0.max(clip.x0)..a.min(clip.x1)).chain(b.max(clip.x0)..x1.min(clip.x1)) {
            let x = px as f32 + 0.5;
            cv.blend(px, py, ink, (0.5 + r - (x - x.clamp(from, to)).hypot(down)).clamp(0.0, 1.0));
        }
    }
}

/// A key a finger has by its handle: round about `from` and `to` (the middles of its ends), and one of them, `side`, goes `out` further out at its lower corner (or in, as it swings back): most in the middle of that quarter, less and less to where the
/// straight sides begin. So it is one body, a drop that is pulled, with no corner and no hollow anywhere. Round it is a hair of black. (Points.)
#[allow(clippy::too_many_arguments)]
fn drop(cv: &mut Canvas, (from, to): (f32, f32), y: f32, r: f32, (out, side): (f32, f32), air: f32, ink: violet::Color) {
    let [from, to, y, r, out, air] = [from, to, y, r, out, air].map(|v| v * SCALE);
    let more = air + out.max(0.0) + 1.0;
    let area = Rect::new((from - r - more) as i32, (y - r - more) as i32, (to + r + more) as i32 + 1, (y + r + more) as i32 + 1).intersect(cv.clip()).intersect(cv.bounds());
    if area.is_empty() {
        return;
    }
    let (mut body, mut round) = (vec![0u8; area.width() as usize], vec![0u8; area.width() as usize]);
    let covers = |d: f32| ((0.5 - d).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let wide = area.width() as usize;
    for py in area.y0..area.y1 {
        let down = py as f32 + 0.5 - y;
        // (between these two columns all of it is the key's: only what is near the edge is asked)
        let within = (r - more - 1.0).max(0.0).powi(2) - down * down;
        let [a, b] = if within > 0.0 { [from - within.sqrt(), to + within.sqrt()].map(|x| (x as i32 - area.x0).clamp(0, wide as i32) as usize) } else { [wide; 2] };
        for row in [&mut body, &mut round] {
            row[a..b.max(a)].fill(255);
        }
        for n in (0..a).chain(b.max(a)..wide) {
            let (b, k) = (&mut body[n], &mut round[n]);
            let px = (area.x0 + n as i32) as f32 + 0.5;
            let right = px - px.clamp(from, to);
            let far = right.hypot(down);
            let mut d = far - r;
            if d.abs() <= more && right * side > 0.0 && down > 0.0 {
                // (1 in the middle of the quarter, 0 at both its ends, and level there: the sine of twice the angle, squared)
                d -= out * (2.0 * right * down / (far * far)).powi(2);
            }
            (*b, *k) = (covers(d), covers(d - air));
        }
        cv.blend_row(area.x0, py, &round, BLACK);
        cv.blend_row(area.x0, py, &body, ink);
    }
}

/// All of them on their way from where they stand in use to where they are arranged, or there: the free places, each of them with its minus, the one a finger has over all others, and what adds one more.
fn arranged(cv: &mut Canvas, f: &Typography, t: &Tones, e: &Edge) {
    let (p, a) = (e.plan(), &e.arrange);
    let (k, there) = (a.open(), a.there());
    let large = 1.0 + arrange::LARGER * k;
    let base = e.liquid.cloth.base();
    if there > 0.0 {
        for row in 0..ROWS {
            // (as the black comes down to it, and goes from it)
            let y = arrange::TOP + row as f32 * arrange::PITCH + p.key / 2.0;
            let seen = there * ((base - y) / (p.key / 2.0)).clamp(0.0, 1.0);
            for (col, seen) in (0..COLS).map(|col| (col, seen * a.free(row, col))).filter(|(_, seen)| *seen > 0.01) {
                cv.circle((p.column(col) + p.key / 2.0) * SCALE, y * SCALE, p.key / 2.0 * large * SCALE, violet::mix(BLACK, dark::BOX, seen));
            }
        }
    }
    for i in &a.items {
        item(cv, f, t, e, &p, i, large, there);
    }
    if there > 0.0 {
        let (y, pressed) = (e.liquid.cloth.ring_rests(), e.touch_of(Hit::Add));
        let ink = violet::mix(BLACK, violet::mix(WHITE, t.soft, pressed.tone), there);
        let (word, sign, gap) = ("Add a control", 16.0, 8.0);
        let wide = f.width(T14, word);
        let left = (360.0 - wide - sign - gap) / 2.0;
        carried_sign(cv, "plus", (20.0, CORNER_WEIGHT), 0.0, (left + sign / 2.0, y), 1.0, 1.0, ink);
        cut(format!("add {wide}"), wide + 4.0, 24.0, |own| f.label(own, T14, word, 2.0, 2.0, WHITE), |m| m.lay(cv, [(left + sign + gap - 2.0) * SCALE, (y - 12.0) * SCALE], 1.0, ink));
    }
}
#[allow(clippy::too_many_arguments)]
fn item(cv: &mut Canvas, f: &Typography, t: &Tones, e: &Edge, p: &Plan, i: &Item, large: f32, there: f32) {
    let a = &e.arrange;
    let lift = if a.lifted == Some(i.what) { a.lift.value.clamp(0.0, 1.0) } else { 0.0 };
    let ([x, y], grown) = (a.middle(p, i), i.there.value.max(0.0));
    let size = grown * (large + LIFTED * lift);
    if size < 0.02 {
        return;
    }
    let (r, clip) = (p.key / 2.0 * size, cv.clip());
    // (not in what is asked for: its minus and its handle are the farthest of it)
    if (y + r + 14.0) * SCALE < clip.y0 as f32 || (y - r - 14.0) * SCALE > clip.y1 as f32 {
        return;
    }
    if ALL[i.what].is_line() {
        let (n, seen) = (usize::from(i.what == SOUND), grown.min(1.0));
        let half = (p.w - p.key) / 2.0 * grown.min(1.02);
        let body = violet::mix(BLACK, violet::mix(dark::BOX, dark::KEY, lift), a.open());
        pill(cv, (x - half, x + half), y, r, body);
        if grown > 0.6 {
            let into = INTO_BODY * a.open();
            carried_line(cv, f, t, (x - p.w / 2.0 + into, p.w - 2.0 * into, y), n, e, body, ((seen - 0.6) / 0.4).clamp(0.0, 1.0));
        }
    } else {
        let (ground, ink, lit) = tones_of(t, e, i.what, lift);
        let wide = i.wide.value.max(0.0);
        let more = wide * p.pitch() * grown.min(1.0);
        // (a hair of black round the one a finger has: white on white would be one)
        let air = MINUS_AIR * a.lies_over(i);
        // (under the finger that has its handle all of it sinks, about its own middle)
        let sunk = i.grip.scale();
        let ((x, r, size), end) = ((x + more * (1.0 - sunk) / 2.0, r * sunk, size * sunk), x + more * (1.0 + sunk) / 2.0);
        if !i.grip.rests() {
            drop(cv, (x, end), y, r, (i.grip.bulge()[0] * std::f32::consts::SQRT_2, i.side), air, ground);
        } else {
            if air > 0.05 {
                pill(cv, (x, end), y, r + air, BLACK);
            }
            pill(cv, (x, end), y, r, ground);
        }
        if wide > 0.001 {
            // (its name comes once there is room for it)
            let seen = ((wide - 0.6) / 0.4).clamp(0.0, 1.0) * grown.min(1.0);
            let word = name_in(f, p, i.what);
            let w = f.width(T14, word);
            let clip = cv.clip();
            cv.set_clip(clip.intersect(fp::bounds(x, y - r, more + r - 8.0, 2.0 * r)));
            cut(format!("name {word}"), w + 4.0, 24.0, |own| f.label(own, T14, word, 2.0, 2.0, WHITE), |m| m.lay(cv, [(x + NAME.0 - 2.0) * SCALE, (y - 12.0) * SCALE], seen * seen, ink));
            cv.set_clip(clip);
        }
        carried_sign(cv, ALL[i.what].sign, IN_KEY, lit, (x, y), size, 1.0, ink);
        // (its handle: not of one that is carried)
        let (about, ring, seen) = (if i.side < 0.0 { x } else { end }, r + arrange::HANDLE, there * (1.0 - lift) * grown.min(1.0) * i.shows.value.clamp(0.0, 1.0));
        let rests = p.key / 2.0 * (1.0 + arrange::LARGER) + arrange::HANDLE;
        // (a finger has it; or its key is only growing: then it is of another size with every picture)
        if !i.grip.rests() || ring < rests - 2.0 && seen > 0.0 {
            i.grip.draw(cv, [about * SCALE, y * SCALE], ring * SCALE, SCALE, i.side, (dark::SECOND, WHITE), seen);
        } else if seen > 0.0 {
            // (nobody has it: cut out once, as it is where all of them rest, and it goes along with the edge)
            // (no more than where it is: a square that begins so far from that middle, to the side and down)
            // (and as far off as its middle and its two ends are, half and half: they are as good as one for the few points the key gets larger)
            let (first, room, by) = (8.0, rests - 5.0, (ring - rests) * 1.058 * std::f32::consts::FRAC_1_SQRT_2);
            let from = if i.side < 0.0 { first + room } else { -first };
            cut(format!("handle {}", i.side), room, room, |own| i.grip.draw(own, [from * SCALE, -first * SCALE], rests * SCALE, SCALE, i.side, (WHITE, WHITE), 1.0), |m| {
                m.lay(cv, [(about + i.side * by - from) * SCALE, (y + by + first) * SCALE], seen, dark::SECOND);
            });
        }
    }
    // (it takes one out: not from under the finger that has it)
    let seen = there * (1.0 - lift) * grown.min(1.0);
    if seen > 0.02 {
        let ((mx, my), r) = (a.minus(p, i, [x, y]), arrange::MINUS.1);
        let k = e.touch_of(Hit::Minus(i.what));
        // (it grows out of the edge, and what it cuts out of that with it)
        let r = r * k.scale(2.0 * r, 2.0 * r) * seen;
        cv.circle(mx * SCALE, my * SCALE, (r + MINUS_AIR * seen) * SCALE, BLACK);
        cv.circle(mx * SCALE, my * SCALE, r * SCALE, violet::mix(dark::DOWN, dark::SECOND, 0.4 * k.tone));
        carried_sign(cv, "minus", (18.0, 1.8), 0.0, (mx, my), seen, seen, WHITE);
    }
}
/// The light or the sound in its body: what stands in `line`, between two pixels too. (x, w, y): its left, how wide it is, its middle; `seen`: how much of it there is yet.
#[allow(clippy::too_many_arguments)]
fn carried_line(cv: &mut Canvas, f: &Typography, t: &Tones, (x, w, y): (f32, f32, f32), n: usize, e: &Edge, ground: violet::Color, seen: f32) {
    let ((what, full), s) = if n == 0 { (("sun", 1.0), &e.bright) } else { (("mute", e.silent()), &e.volume) };
    let of = |ink| violet::mix(ground, ink, seen);
    carried_sign(cv, what, (SIGN, 1.8), full, (x - 2.0 + SIGN / 2.0, y), 1.0, seen, dark::WORDS);
    let (at, long) = line_in((x, w));
    let mut own = s.clone();
    own.stands(slider::THICK, long);
    let tones = slider::Tones { empty: of(dark::KEY), full: of(WHITE), ink: of(WHITE), soft: of(t.soft), on: BLACK, grip: of(WHITE) };
    own.draw(cv, f, at, y - slider::THICK.h / 2.0, &tones, slider::Head::Nothing, "");
    let much = ((s.shown() * 100.0).round() as i32).to_string();
    let wide = figure_width(f, T14, &much);
    cut(format!("figure {much}"), wide + 4.0, 24.0, |own| figure(own, f, T14, &much, 2.0, 2.0, WHITE), |m| m.lay(cv, [(x + w - wide - 2.0) * SCALE, (y - 12.0) * SCALE], seen, t.soft));
}

#[cfg(test)]
mod tests;
