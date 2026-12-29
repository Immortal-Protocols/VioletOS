//! The Compass in Studio (os/apps/compass.js, `[data-form="studio"]`; handoff/screens/owner-compass):
//! one grey disc with its ticks on it, the figures every 30 round it and N, E, S, W inside, the
//! white hole in the middle, the line at the top that is now and the small black triangle that
//! is north; under it the heading in the thin figures and what it is in words; at the foot two
//! rows, each with a round grey key holding an arrow.
//!
//! The owner's two changes of 8 Dec: no marks for the water and the places on the dial (the rows
//! say where they are), and each row's arrow turns to the exact bearing of its place as the dial
//! turns, not in eighths.
//!
//! A frame while the dial turns draws only what moves: the dial, the heading and the two keys
//! with their arrows (`Compass::frame`).
use super::camera::{Sprung, Trail};
use super::compass::{guide, mark_cell, mark_feel, marks, norm, rel, Mark};
use super::world::*;
use std::path::Path;
use std::time::Instant;
use violet::faceplate::tokens::{device::HANDSET, gesture, size, spring as named};
use violet::faceplate::{self as fp, interactions, spring::project, studio as st, Style, Typography};
use violet::location::{Location, Point};
use violet::{Canvas, Color, Rect};

const WORDS: [&str; 8] = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];
/// Facing a point within this many degrees, its key is black (compass.js: `Math.abs(turn) <= 8`).
const FACING: f64 = 8.0;
const REGION: f64 = 30_000.0;

/// The dial (compass.js `dial()`, a field of 336 drawn 336 across): the disc 9 % in from the
/// field (radius 137.76), ticks every 2° from 106 (the thirties from 100) to 122, the figures on
/// 146, the letters on 70, the hole 32, the triangle at 127 … 138, the line from 92 to 164.
const DISC: f32 = 168.0 * 0.82;
const HOLE: f32 = 32.0;
const FIGURES: f32 = 146.0;
const LETTERS: f32 = 70.0;
/// The key at the right of a row: 44 across, 21 in from the row's right, in its middle.
const KEY: f32 = 44.0;
const KEY_IN: f32 = 21.0;
/// The arrow in that key: an icon of 20 (44 less 12 a side).
const ARROW: f32 = 20.0;
/// The key behind the arrow: #e2e2e2, black when the point is faced.
const KEY_GREY: Color = 0xFFE2E2E2;
/// The figures round the dial and the letters on it, as the reference's picture has them.
const FIGURE_GREY: Color = 0xFF868686;
const LETTER_GREY: Color = 0xFF6A6A6A;

/// A tone with opacity as it stands on a ground (the canvas draws a colour's alpha as opaque).
pub fn over(ground: Color, tone: Color) -> Color {
    let a = (tone >> 24) as f32 / 255.0;
    let ch = |s: u32| ((((tone >> s) & 255) as f32 * a + ((ground >> s) & 255) as f32 * (1.0 - a)).round() as u32) << s;
    0xFF00_0000 | ch(16) | ch(8) | ch(0)
}

/// Where the parts stand (owner-compass): the rows at the foot 8 in and over the safe foot, the
/// page's gap apart; the heading's line 134 over the first row, its words 48.5 over it; the
/// dial in the middle of what lies between the safe top (and 16) and the heading (less 16).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub centre: (f32, f32),
    pub read: f32,
    pub say: f32,
    pub rows: [f32; 2],
}

pub fn layout() -> Layout {
    let second = HANDSET.height - HANDSET.safe_bottom - st::EDGE - st::ROW_H;
    let first = second - st::gap() - st::ROW_H;
    let read = first - 134.0;
    let say = first - 48.5;
    Layout { centre: (HANDSET.width / 2.0, ((HANDSET.safe_top + read) / 2.0).round()), read, say, rows: [first, second] }
}

impl Layout {
    /// What the dial covers: the needle's top to the lowest figure, the figures at the sides.
    fn dial(&self) -> Rect {
        let (cx, cy) = self.centre;
        fp::bounds(cx - 168.0, cy - 168.0, 336.0, 336.0)
    }
    /// The heading, its words and a line of guidance under them.
    fn read_rect(&self) -> Rect {
        fp::bounds(0.0, self.read - 8.0, HANDSET.width, self.rows[0] - (self.read - 8.0) - 4.0)
    }
    /// The middle of row `k`'s key.
    fn key_centre(&self, k: usize) -> (f32, f32) {
        (HANDSET.width - st::EDGE - KEY_IN - KEY / 2.0, self.rows[k] + st::ROW_H / 2.0)
    }
    fn key_rect(&self, k: usize) -> Rect {
        let (x, y) = self.key_centre(k);
        fp::bounds(x - KEY / 2.0 - 1.0, y - KEY / 2.0 - 1.0, KEY + 2.0, KEY + 2.0)
    }
    fn row_rect(&self, k: usize) -> Rect {
        fp::bounds(st::EDGE, self.rows[k], HANDSET.width - 2.0 * st::EDGE, st::ROW_H)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hold {
    Dial,
    Row(usize),
    Nothing,
}

struct Touch {
    hold: Hold,
    start: (f32, f32),
    from: f32,
    slid: bool,
    trail: Trail,
}

pub struct Compass {
    fonts: Typography,
    location: Location,
    fix: Option<Point>,
    catalog: Vec<Atlas>,
    places: Vec<Place>,
    shared_places: bool,
    points: Vec<Mark>,
    /// The heading, kept unwrapped (it may pass 360) so the dial never spins back.
    heading: Sprung,
    /// Which of the nearest, by kind: touching a row takes the next.
    pick: [usize; 2],
    target: Option<Place>,
    touch: Option<Touch>,
    /// The last mark of thirty degrees passed, and which of the two rows' points is faced.
    felt: (Option<i32>, u8),
    /// What was last drawn of what moves: the heading as a whole degree … (a frame draws only
    /// what has changed since).
    drawn: Option<Drawn>,
}

#[derive(Clone, PartialEq)]
struct Drawn {
    heading: f32,
    pressed: Option<Hold>,
    pick: [usize; 2],
    note: String,
    points: usize,
}

impl Default for Compass {
    fn default() -> Self {
        Self::new()
    }
}

impl Compass {
    pub fn new() -> Self {
        let catalog = ["/data/lastbook-map.vmap", "/etc/lastbook-map.vmap"].iter().filter_map(|p| Atlas::open(Path::new(p)).ok()).collect();
        Self {
            fonts: Typography::load(),
            location: Location::Acquiring,
            fix: None,
            catalog,
            places: Vec::new(),
            shared_places: false,
            points: Vec::new(),
            heading: Sprung::at(0.0, &named::MOVE, 0.02),
            pick: [0, 0],
            target: super::destination::take(),
            touch: None,
            felt: (None, 0),
            drawn: None,
        }
    }

    pub fn heading(&self) -> f64 {
        norm(f64::from(self.heading.value()))
    }

    /// The nearest of a kind that the row shows now (no allocation: asked at every frame).
    fn nearest(&self, water: bool) -> Option<&Mark> {
        let of = || self.points.iter().filter(move |p| p.water == water);
        let n = of().count();
        if n == 0 { None } else { of().nth(self.pick[usize::from(!water)] % n) }
    }

    /// Feel the dial where it stands now (compass.js `draw`): every mark of thirty degrees that
    /// passes under the line, and turning to face a row's point.
    fn feel(&mut self) {
        use interactions::haptics::compass as h;
        let a = self.heading();
        let (cell, clear) = mark_cell(a, f64::from(h::EVERY), f64::from(h::PAST));
        match self.felt.0 {
            None => self.felt.0 = Some(cell),
            Some(last) if last != cell && clear => {
                self.felt.0 = Some(cell);
                fp::feel::haptic(mark_feel(a, f64::from(h::EVERY)));
            }
            _ => {}
        }
        let within = f64::from(h::FACING_WITHIN);
        let facing = [true, false].into_iter().enumerate().fold(0u8, |bits, (k, water)| {
            let on = self.nearest(water).is_some_and(|m| rel(m.bearing, a).round().abs() <= within);
            bits | (u8::from(on) << k)
        });
        if facing != self.felt.1 {
            self.felt.1 = facing;
            if facing != 0 {
                fp::feel::haptic(h::FACING);
            }
        }
    }

    fn stand(&mut self, fix: Point) {
        if self.places.is_empty() || self.fix.is_none() {
            self.places = self.catalog.iter().filter_map(|db| db.places(fix, REGION).ok()).find(|p| !p.is_empty()).unwrap_or_default();
            self.shared_places = false;
            if self.places.is_empty() {
                self.places = super::destination::shared(fix);
                self.shared_places = !self.places.is_empty();
            }
        }
        self.fix = Some(fix);
        self.points = marks(&self.places, fix);
    }

    pub fn poll(&mut self) -> bool {
        let read = Location::read();
        let changed = read != self.location;
        self.location = read;
        match read {
            Location::Fix(p) | Location::TestFix(p) => {
                if self.fix.is_none_or(|old| distance(old, p) > 2.0) {
                    self.stand(p);
                    return true;
                }
            }
            _ => {
                if self.fix.take().is_some() {
                    self.places.clear();
                    self.points.clear();
                    self.target = None;
                    return true;
                }
            }
        }
        changed
    }

    fn status(&self) -> &'static str {
        match self.location {
            Location::Denied => "Location access is off",
            Location::Unavailable => "Location unavailable",
            Location::Acquiring => "Finding your location",
            _ if self.shared_places => "Saved places · partial coverage",
            _ if self.catalog.is_empty() => "No offline map installed",
            _ if self.places.is_empty() => "Outside the installed map",
            Location::TestFix(_) => "Simulator location",
            _ => "",
        }
    }

    /// The line under the words: guidance to a point from Maps, or why there are no points.
    fn note(&self) -> String {
        if let (Some(target), Some(fix)) = (&self.target, self.fix) {
            return guide(&target.label(), distance(fix, target.point), rel(bearing(fix, target.point), self.heading()));
        }
        self.status().to_lowercase()
    }

    pub fn advance(&mut self, now: Instant) -> bool {
        let moving = self.heading.advance(now);
        self.feel();
        moving
    }

    pub fn arrive(&mut self) {
        fp::refresh();
        if let Some(target) = super::destination::take() {
            self.target = Some(target);
        }
        self.drawn = None;
    }

    pub fn leave(&mut self) {
        self.touch = None;
        self.felt = (None, 0);
        self.fix = None;
        self.places.clear();
        self.points.clear();
        self.location = Location::Acquiring;
        self.drawn = None;
    }

    fn now(&self) -> Drawn {
        Drawn {
            heading: self.heading.value(),
            pressed: self.touch.as_ref().map(|t| t.hold),
            pick: self.pick,
            note: self.note(),
            points: self.points.len(),
        }
    }

    /// Draw what has changed since the last frame; the places drawn (none: nothing changed).
    /// While the dial turns that is the dial, the heading and the two keys, each on its own.
    pub fn frame(&mut self, cv: &mut Canvas) -> Vec<Rect> {
        let now = self.now();
        let at = layout();
        let mut areas = Vec::new();
        match &self.drawn {
            Some(was) if was.points == now.points && was.pick == now.pick && was.note == now.note => {
                if was.heading != now.heading {
                    areas.extend([at.dial(), at.read_rect(), at.key_rect(0), at.key_rect(1)]);
                }
                if was.pressed != now.pressed {
                    for k in 0..2 {
                        if [was.pressed, now.pressed].contains(&Some(Hold::Row(k))) {
                            areas.retain(|r| *r != at.key_rect(k));
                            areas.push(at.row_rect(k));
                        }
                    }
                }
            }
            _ => areas.push(cv.bounds()),
        }
        self.drawn = Some(now);
        for &area in &areas {
            self.draw(cv, area);
        }
        areas
    }

    /// Everything that touches `area`, and nothing outside it.
    pub fn draw(&self, cv: &mut Canvas, area: Rect) {
        let (f, s) = (&self.fonts, fp::SCALE);
        let at = layout();
        let full = area == cv.bounds();
        cv.set_clip(area);
        st::page(cv);
        if self.shared_places && self.fix.is_some() {
            f.label_mid(cv, fp::t().fine, "OpenFreeMap © OpenMapTiles · Data from OpenStreetMap", 0., HANDSET.width, 48., ink());
        }
        let heading = self.heading();
        let (cx, cy) = at.centre;
        if area.touches(at.dial()) {
            self.dial(cv, cx, cy, heading);
        }
        if area.touches(at.read_rect()) {
            // the heading in the thin figures, the degree sign with it; what it is in words
            let figure = format!("{}°", heading.round() as u32 % 360);
            let style = fp::t().readout_xl;
            f.label_mid(cv, style, &figure, 0.0, HANDSET.width, at.read, ink());
            let say = format!("facing {}", WORDS[(heading / 45.0).round() as usize % 8]);
            let soft = over(st::GROUND, st::SOFT);
            f.label_mid(cv, st::text_style(), &say, 0.0, HANDSET.width, at.say, soft);
            let note = self.note();
            if !note.is_empty() {
                f.label_mid(cv, st::text_style(), &f.fit(st::text_style(), &note, HANDSET.width - 2.0 * st::IN), 0.0, HANDSET.width, at.say + 20.0, soft);
            }
        }
        let pressed = self.touch.as_ref().map(|t| t.hold);
        for (k, water) in [true, false].into_iter().enumerate() {
            if !area.touches(at.row_rect(k)) {
                continue;
            }
            let mark = self.nearest(water);
            let name = mark.map_or(if water { "Water" } else { "Places" }.to_string(), |m| m.name.clone());
            let kind = if water { "nearest water" } else { "nearest place" };
            let second = mark.map_or(kind.to_string(), |m| format!("{} · {kind}", far(m.metres)));
            let down = pressed == Some(Hold::Row(k));
            // the words stop 12 before the key (grid: words, 44 for the key, 12 between)
            let trail = KEY + KEY_IN + 12.0 - 8.0;
            row(cv, f, at.rows[k], &name, &second, trail, down);
            let (kx, ky) = at.key_centre(k);
            let turn = mark.map(|m| rel(m.bearing, heading));
            let facing = turn.is_some_and(|t| t.round().abs() <= FACING);
            cv.circle(kx * s, ky * s, KEY / 2.0 * s, if facing { st::KEY } else { KEY_GREY });
            arrow(cv, kx, ky, turn.unwrap_or(0.0) as f32, if facing { st::ON_KEY } else { st::INK });
        }
        if full {
            fp::home_indicator(cv);
        }
        cv.reset_clip();
    }

    fn dial(&self, cv: &mut Canvas, cx: f32, cy: f32, heading: f64) {
        let (f, s) = (&self.fonts, fp::SCALE);
        let on_ring = |degrees: f64, r: f32| {
            let a = (degrees - heading).to_radians();
            (cx + r * a.sin() as f32, cy - r * a.cos() as f32)
        };
        cv.circle(cx * s, cy * s, DISC * s, st::TILE);
        // a tick every 2°, 1 wide at 18 % black, cut square (the canvas rounds a line's ends,
        // so it is drawn short by half its width at each end); every 30° 1.5 black, round
        let minor = over(st::TILE, 0x2E000000);
        for d in (0..360).step_by(2) {
            if d % 30 == 0 {
                continue;
            }
            let (a, b) = (on_ring(f64::from(d), 106.0 + 0.5), on_ring(f64::from(d), 122.0 - 0.5));
            cv.line(a.0 * s, a.1 * s, b.0 * s, b.1 * s, s, minor);
        }
        for d in (0..360).step_by(30) {
            let (a, b) = (on_ring(f64::from(d), 100.0), on_ring(f64::from(d), 122.0));
            cv.line(a.0 * s, a.1 * s, b.0 * s, b.1 * s, 1.5 * s, st::INK);
        }
        // north: the small black triangle beyond the ticks
        let rad = (-heading).to_radians();
        let turn = |x: f32, y: f32| {
            let (sin, cos) = (rad.sin() as f32, rad.cos() as f32);
            [(cx + x * cos - y * sin) * s, (cy + x * sin + y * cos) * s]
        };
        cv.triangle([turn(0.0, -138.0), turn(-6.0, -127.0), turn(6.0, -127.0)], st::INK);
        // figures and letters travel round with the dial but stay upright
        let figures = Style { size: 12.0, line: 12.0, weight: 400, tracking_em: 0.0, ..st::text_style() };
        // (the reference's print: 44 % black reads #868686 there, 56 % on the disc #6a6a6a)
        let faint = FIGURE_GREY;
        for d in (0..360).step_by(30) {
            let (x, y) = on_ring(f64::from(d), FIGURES);
            central(cv, f, figures, &d.to_string(), x, y, faint);
        }
        let letters = Style { size: 17.0, line: 16.0, weight: 400, tracking_em: 0.0, ..st::text_style() };
        let soft = LETTER_GREY;
        for (i, letter) in ["N", "E", "S", "W"].iter().enumerate() {
            let (x, y) = on_ring(90.0 * i as f64, LETTERS);
            central(cv, f, letters, letter, x, y, if i == 0 { st::INK } else { soft });
        }
        // the hole, and the line at the top that is now, over everything
        cv.circle(cx * s, cy * s, HOLE * s, st::GROUND);
        cv.line(cx * s, (cy - 164.0) * s, cx * s, (cy - 92.0) * s, size::STROKE_MARK * 1.5 * s, st::KEY);
    }

    pub fn down(&mut self, x: f32, y: f32) {
        let at = layout();
        let hold = if y < at.read {
            Hold::Dial
        } else if let Some(k) = (0..2).find(|&k| y >= at.rows[k] && y < at.rows[k] + st::ROW_H && x >= st::EDGE && x < HANDSET.width - st::EDGE) {
            Hold::Row(k)
        } else {
            Hold::Nothing
        };
        let from = self.heading.value();
        if hold == Hold::Dial {
            self.heading.set(from);
        }
        self.touch = Some(Touch { hold, start: (x, y), from, slid: false, trail: Trail::default() });
    }

    pub fn moved(&mut self, x: f32, y: f32, now: Instant) {
        let Some(touch) = self.touch.as_mut() else { return };
        match touch.hold {
            Hold::Dial => {
                // without a sensor: drag across the dial, half a degree to a pixel
                touch.slid |= (x - touch.start.0).abs() > 2.0;
                if touch.slid {
                    self.heading.set(touch.from - (x - touch.start.0) * 0.5);
                    touch.trail.push(now, x, y);
                    self.feel();
                }
            }
            Hold::Row(_) => {
                if (x - touch.start.0).hypot(y - touch.start.1) > gesture::SLOP {
                    touch.hold = Hold::Nothing;
                }
            }
            Hold::Nothing => {}
        }
    }

    pub fn up(&mut self, now: Instant) {
        let Some(touch) = self.touch.take() else { return };
        match touch.hold {
            Hold::Dial if touch.slid => {
                // it coasts on, then settles
                if let Some((speed, _)) = touch.trail.speed(now) {
                    let to = self.heading.value() - project(speed, gesture::DECELERATION) * 0.5 / 3.0;
                    self.heading.thrown(to, -speed * 0.5, &named::SETTLE);
                }
            }
            Hold::Row(k) => {
                // the next of that kind (compass.js: a tick)
                fp::feel::haptic("tick");
                self.pick[k] += 1
            }
            _ => {}
        }
    }
}

/// A row of the foot (studio's row, its name in the first ink as the reference has it, what is
/// under it black): a tile 344 × 86 at (8, y), its two lines in the middle, 32 in.
fn row(cv: &mut Canvas, f: &Typography, y: f32, first: &str, second: &str, trail: f32, pressed: bool) {
    let w = HANDSET.width - 2.0 * st::EDGE;
    st::tile(cv, st::EDGE, y, w, st::ROW_H, if pressed { st::PRESSED } else { st::TILE });
    let top = y + ((st::ROW_H - 40.0) / 2.0).round();
    let room = w - st::IN - trail - 8.0;
    st::words(cv, f, first, st::EDGE + st::IN, top, room, ink());
    st::words(cv, f, second, st::EDGE + st::IN, top + 20.0, room, st::INK);
}

fn ink() -> Color {
    fp::g().ink_1
}

/// A line of print whose middle (the middle of its em box, SVG's `dominant-baseline: central`)
/// stands on (x, y).
fn central(cv: &mut Canvas, f: &Typography, style: Style, text: &str, x: f32, y: f32, colour: Color) {
    f.label(cv, style, text, x - f.width(style, text) / 2.0, y - style.line / 2.0, colour)
}

/// The arrow (the system's `arrow-up`, drawn lines) turned by `degrees` clockwise about the
/// middle of its key, at any angle: the dial's exact bearing, not eighths.
fn arrow(cv: &mut Canvas, cx: f32, cy: f32, degrees: f32, colour: Color) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let k = ARROW / 24.0;
    let s = fp::SCALE;
    let at = |x: f32, y: f32| {
        let (dx, dy) = ((x - 12.0) * k, (y - 12.0) * k);
        ((cx + dx * cos - dy * sin) * s, (cy + dx * sin + dy * cos) * s)
    };
    let w = size::STROKE_ICON * s;
    for (op, v) in fp::art::line("arrow-up") {
        if matches!(op, 'l' | 'p') {
            for (a, b) in v.chunks(2).zip(v.chunks(2).skip(1)) {
                let (a, b) = (at(a[0], a[1]), at(b[0], b[1]));
                cv.line(a.0, a.1, b.0, b.1, w, colour);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_stands_as_the_reference_measures_it() {
        let _look = crate::worn();
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("seam", "4")]));
        // owner-compass.json: rows at 604 and 694, 86 high; the hole's middle at 253
        let at = layout();
        assert_eq!((at.rows, at.centre, at.read), ([604.0, 694.0], (180.0, 253.0), 470.0));
    }

    fn studio_compass() -> (std::sync::MutexGuard<'static, ()>, Compass) {
        let look = crate::worn();
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("seam", "4")]));
        let mut c = Compass::new();
        let mark = |water, bearing| Mark { water, name: if water { "Tap" } else { "Hall" }.into(), icon: "", bearing, metres: 390.0 };
        c.points = vec![mark(true, 200.0), mark(false, 37.0)];
        (look, c)
    }

    /// While the dial turns only the dial, the heading and the two keys are drawn again; a row
    /// touched is drawn whole; a new place is the whole page.
    #[test]
    fn a_turning_dial_draws_only_what_moves() {
        let (_look, mut c) = studio_compass();
        let mut cv = Canvas::new(violet::W, violet::H);
        assert_eq!(c.frame(&mut cv), vec![cv.bounds()]);
        assert!(c.frame(&mut cv).is_empty(), "nothing changed: nothing drawn");
        c.heading.set(10.0);
        let at = layout();
        assert_eq!(c.frame(&mut cv), vec![at.dial(), at.read_rect(), at.key_rect(0), at.key_rect(1)]);
        c.down(100.0, at.rows[1] + 10.0);
        assert_eq!(c.frame(&mut cv), vec![at.row_rect(1)]);
        c.up(Instant::now());
        assert_eq!(c.frame(&mut cv), vec![cv.bounds()], "the next place of that kind");
        // what was drawn in parts is what a whole page draws
        c.heading.set(77.0);
        c.frame(&mut cv);
        let mut whole = Canvas::new(violet::W, violet::H);
        let all = whole.bounds();
        c.draw(&mut whole, all);
        assert!(cv.px[..] == whole.px[..]);
    }

    /// (8 Dec, the owner: "make the arrows at the bottom really move 360 with you") the arrow
    /// stands at the exact bearing: 37° is not 45°, and facing it the key is black.
    #[test]
    fn the_arrow_turns_to_the_exact_bearing() {
        let (_look, mut c) = studio_compass();
        let at = layout();
        let (kx, ky) = at.key_centre(1);
        let key = |c: &mut Compass, heading: f32| {
            c.heading.set(heading);
            let mut cv = Canvas::new(violet::W, violet::H);
            let all = cv.bounds();
            c.draw(&mut cv, all);
            let r = at.key_rect(1);
            (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).collect::<Vec<_>>()
        };
        let (exact, eighth) = (key(&mut c, 0.0), key(&mut c, -8.0));
        assert_ne!(exact, eighth);
        c.heading.set(37.0);
        let mut cv = Canvas::new(violet::W, violet::H);
        let all = cv.bounds();
        c.draw(&mut cv, all);
        assert_eq!(cv.get(fp::px(kx - 16.0), fp::px(ky)) | 0xFF00_0000, st::KEY, "faced: the key is black");
    }

    #[test]
    fn a_tone_with_opacity_is_mixed_into_its_ground() {
        assert_eq!(over(st::TILE, 0x2E000000), 0xFFC5C5C5);
        assert_eq!(over(st::GROUND, st::SOFT), 0xFF707070);
    }
}
