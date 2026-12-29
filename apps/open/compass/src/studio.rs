//! The Compass in the phone's own look (Studio): one grey disc with its ticks on it, the figures every 30 round it and N, E, S, W inside, a white hole in the middle, the line that is now at
//! the top and the small black triangle that is north; under it the degree as the page's figure and what that is in words; at the foot the nearest water and the nearest place, each with an
//! arrow that turns to the exact bearing of its place as the dial turns (8 December, the owner: "make the arrows at the bottom really move 360 with you").
//!
//! Nothing here can feel north yet, on any phone: the dial goes with the finger that turns it, and the page says "set by hand". Where the phone cannot tell where it is there are no rows, but
//! one line that says so (until 27 December they stood there all the same, with arrows that pointed nowhere).
//!
//! A frame while the dial turns draws only what moves: the dial, the figure and the two arrows (`Compass::frame`).
use super::camera::{Sprung, Trail};
use super::compass::{mark_cell, mark_feel, marks, norm, rel, Mark};
use super::world::*;
use std::path::Path;
use std::time::Instant;
use violet::faceplate::tokens::{device::HANDSET, gesture, size, spring as named};
use violet::faceplate::{self as fp, interactions, kit, spring::project, studio as st, Style, Typography};
use violet::location::{Location, Point};
use violet::shop::parts as p;
use violet::{Canvas, Color, Rect};

const WORDS: [&str; 8] = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];
/// Facing a point within this many degrees, its key is black (compass.js: `Math.abs(turn) <= 8`).
const FACING: f64 = 8.0;
const REGION: f64 = 30_000.0;

/// The dial: the disc, its ticks every 2° from 106 (the thirties from 100) to 122, the figures round it, the letters on it, the hole, the triangle at 127 to 138, and the line that is now, which
/// ends where the disc does (it ran on through the figure over it).
const DISC: f32 = 168.0 * 0.82;
const HOLE: f32 = 32.0;
const FIGURES: f32 = 150.0;
const LETTERS: f32 = 70.0;
const LINE: (f32, f32) = (92.0, 132.0);
/// The round ground of a row's arrow: as far from the row's end as from its top and foot.
const KEY: f32 = 44.0;
const KEY_IN: f32 = (st::ROW_H - KEY) / 2.0;
const ARROW: f32 = 20.0;

/// A tone with opacity as it stands on a ground (the canvas draws a colour's alpha as opaque).
pub fn over(ground: Color, tone: Color) -> Color {
    let a = (tone >> 24) as f32 / 255.0;
    let ch = |s: u32| ((((tone >> s) & 255) as f32 * a + ((ground >> s) & 255) as f32 * (1.0 - a)).round() as u32) << s;
    0xFF00_0000 | ch(16) | ch(8) | ch(0)
}

/// Where the parts stand: the rows at the foot, the figure over them, the dial in the middle of what lies between the page's name and the figure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub centre: (f32, f32),
    pub read: f32,
    pub rows: [f32; 2],
}

pub fn layout() -> Layout {
    let second = HANDSET.height - st::FOOT_SIDE - st::ROW_H;
    let first = second - st::GAP - st::ROW_H;
    let read = first - st::APART - st::FIGURE_H;
    Layout { centre: (HANDSET.width / 2.0, ((st::HEAD_END + read) / 2.0).round()), read, rows: [first, second] }
}

impl Layout {
    /// What the dial covers, its figures with it.
    fn dial(&self) -> Rect {
        let (cx, cy) = self.centre;
        fp::bounds(cx - 168.0, cy - 164.0, 336.0, 328.0)
    }
    /// The figure and its words.
    fn read_rect(&self) -> Rect {
        fp::bounds(0.0, self.read - 4.0, HANDSET.width, st::FIGURE_H + 8.0)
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
        fp::bounds(st::EDGE, self.rows[k], kit::W, st::ROW_H)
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
    /// Where the finger was last, and how far it has turned the dial (clockwise, degrees).
    last: (f32, f32),
    from: f32,
    turned: f32,
    slid: bool,
    trail: Trail,
}

/// How far a finger that goes from `a` to `b` turns the dial about its middle, clockwise.
fn turns(centre: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let at = |p: (f32, f32)| (p.0 - centre.0).atan2(centre.1 - p.1).to_degrees();
    (at(b) - at(a) + 540.0).rem_euclid(360.0) - 180.0
}

pub struct Compass {
    fonts: Typography,
    location: Location,
    fix: Option<Point>,
    catalog: Vec<Atlas>,
    places: Vec<Place>,
    points: Vec<Mark>,
    /// The heading, kept unwrapped (it may pass 360) so the dial never spins back.
    heading: Sprung,
    /// Which of the nearest, by kind: touching a row takes the next.
    pick: [usize; 2],
    target: Option<Place>,
    touch: Option<Touch>,
    /// The last mark of thirty degrees passed, and which of the two rows' points is faced.
    felt: (Option<i32>, u8),
    presses: fp::parts::Presses,
    /// What was last drawn of what moves (a frame draws only what has changed since).
    drawn: Option<Drawn>,
}

#[derive(Clone, PartialEq)]
struct Drawn {
    heading: f32,
    /// How much each row is pressed.
    tones: [f32; 2],
    pick: [usize; 2],
    says: String,
    quiet: Option<&'static str>,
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
            points: Vec::new(),
            heading: Sprung::at(0.0, &named::MOVE, 0.02),
            pick: [0, 0],
            target: super::destination::take(),
            touch: None,
            felt: (None, 0),
            presses: Default::default(),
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

    /// Why there is no row: one line that stands where they would.
    fn quiet(&self) -> Option<&'static str> {
        Some(match self.location {
            _ if !self.points.is_empty() => return None,
            Location::Denied => "The Compass may not know where you are",
            Location::Unavailable => "This phone cannot tell yet where it is, so no water and no place is shown here.",
            Location::Acquiring => "Finding out where you are",
            _ if self.catalog.is_empty() => "There is no map on this phone yet",
            _ if self.places.is_empty() => "You are outside the map on this phone",
            _ => "No water and no place near you",
        })
    }

    /// What the figure is in words, or the way to a point from Maps.
    fn says(&self) -> String {
        if let (Some(target), Some(fix)) = (&self.target, self.fix) {
            let turn = rel(bearing(fix, target.point), self.heading()).round();
            let way = if turn.abs() <= FACING { "straight ahead".to_string() } else { format!("{}\u{b0} to your {}", turn.abs(), if turn > 0.0 { "right" } else { "left" }) };
            return format!("{}, {}, {way}", target.label(), far(distance(fix, target.point)));
        }
        format!("{}, set by hand", WORDS[(self.heading() / 45.0).round() as usize % 8])
    }

    pub fn advance(&mut self, now: Instant) -> bool {
        let moving = self.heading.advance(now);
        self.feel();
        moving || self.presses.moving()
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
        self.presses.clear();
        self.felt = (None, 0);
        self.fix = None;
        self.places.clear();
        self.points.clear();
        self.location = Location::Acquiring;
        self.drawn = None;
    }

    fn tone(&self, k: usize) -> f32 {
        self.presses.tone(k as u64, self.touch.as_ref().is_some_and(|t| t.hold == Hold::Row(k)))
    }
    fn now(&self) -> Drawn {
        Drawn {
            heading: self.heading.value(),
            tones: [self.tone(0), self.tone(1)],
            pick: self.pick,
            says: self.says(),
            quiet: self.quiet(),
            points: self.points.len(),
        }
    }

    /// Draw what has changed since the last frame; the places drawn (none: nothing changed).
    /// While the dial turns that is the dial, the figure and the two arrows, each on its own.
    pub fn frame(&mut self, cv: &mut Canvas) -> Vec<Rect> {
        let now = self.now();
        let at = layout();
        let mut areas = Vec::new();
        match &self.drawn {
            Some(was) if was.points == now.points && was.pick == now.pick && was.quiet == now.quiet => {
                if was.heading != now.heading {
                    areas.extend([at.dial(), at.read_rect()]);
                    if now.quiet.is_none() {
                        areas.extend([at.key_rect(0), at.key_rect(1)]);
                    }
                } else if was.says != now.says {
                    areas.push(at.read_rect());
                }
                for k in 0..2 {
                    if was.tones[k] != now.tones[k] {
                        areas.retain(|r| *r != at.key_rect(k));
                        areas.push(at.row_rect(k));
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
        cv.in_the_dark(fp::look::exchanged());
        cv.set_clip(area);
        st::page(cv);
        kit::name(cv, f, "Compass", 0.0, st::NAME_TOP);
        let heading = self.heading();
        let (cx, cy) = at.centre;
        if area.touches(at.dial()) {
            self.dial(cv, cx, cy, heading);
        }
        if area.touches(at.read_rect()) {
            // (the figures stand still while they count, the sign behind them)
            let big = p::thin(64.0, 64.0);
            let (_, end) = kit::steady(cv, f, big, &format!("{}", heading.round() as u32 % 360), HANDSET.width / 2.0, at.read, p::INK);
            f.label(cv, big, "\u{b0}", end, at.read, p::FAINT);
            p::mid(cv, f, p::body(), &f.fit(p::body(), &self.says(), kit::LINE_END - st::COLUMN), HANDSET.width / 2.0, at.read + 68.0, p::SOFT);
        }
        if let Some(quiet) = self.quiet() {
            kit::empty(cv, f, quiet, 0.0, at.rows[0]);
        }
        for (k, water) in [true, false].into_iter().enumerate() {
            let Some(mark) = self.nearest(water).filter(|_| area.touches(at.row_rect(k))) else { continue };
            let (top, (kx, ky)) = (at.rows[k], at.key_centre(k));
            // (a touch takes the next of its kind: that one is not the nearest any more)
            let kind = match (water, self.points.iter().find(|m| m.water == water).is_some_and(|first| std::ptr::eq(first, mark))) {
                (true, true) => "the nearest water",
                (true, false) => "water near you",
                (false, true) => "the nearest place",
                (false, false) => "a place near you",
            };
            kit::tile(cv, [st::EDGE, top, kit::W, st::ROW_H], st::pressed_fill(st::TILE, st::PRESSED, self.tone(k)));
            kit::lines(cv, f, [top, st::ROW_H], st::COLUMN, kx - KEY / 2.0 - st::BESIDE - st::COLUMN, &[(&mark.name, p::INK), (&format!("{}, {kind}", far(mark.metres)), p::SOFT_TILE)]);
            let turn = rel(mark.bearing, heading);
            let facing = turn.round().abs() <= FACING;
            cv.circle(kx * s, ky * s, KEY / 2.0 * s, if facing { st::KEY } else { st::PILL });
            arrow(cv, kx, ky, turn as f32, if facing { st::ON_KEY } else { p::INK });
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
        for d in (0..360).step_by(30) {
            let (x, y) = on_ring(f64::from(d), FIGURES);
            central(cv, f, p::body(), &d.to_string(), x, y, p::SOFT);
        }
        for (i, letter) in ["N", "E", "S", "W"].iter().enumerate() {
            let (x, y) = on_ring(90.0 * i as f64, LETTERS);
            central(cv, f, p::title(), letter, x, y, if i == 0 { p::INK } else { p::SOFT_TILE });
        }
        // the hole, and the line at the top that is now, over everything
        cv.circle(cx * s, cy * s, HOLE * s, st::GROUND);
        cv.line(cx * s, (cy - LINE.1) * s, cx * s, (cy - LINE.0) * s, size::STROKE_MARK * 1.5 * s, st::KEY);
    }

    pub fn down(&mut self, x: f32, y: f32) {
        let at = layout();
        let hold = if y < at.read {
            Hold::Dial
        } else if let Some(k) = (0..2).find(|&k| y >= at.rows[k] && y < at.rows[k] + st::ROW_H && x >= st::EDGE && x < HANDSET.width - st::EDGE && self.nearest(k == 0).is_some()) {
            Hold::Row(k)
        } else {
            Hold::Nothing
        };
        let from = self.heading.value();
        if hold == Hold::Dial {
            self.heading.set(from);
        }
        self.touch = Some(Touch { hold, start: (x, y), last: (x, y), from, turned: 0.0, slid: false, trail: Trail::default() });
    }

    pub fn moved(&mut self, x: f32, y: f32, now: Instant) {
        let Some(touch) = self.touch.as_mut() else { return };
        match touch.hold {
            Hold::Dial => {
                // it goes with the finger, about its middle: what lies under that stays there
                touch.slid |= (x - touch.start.0).hypot(y - touch.start.1) > 2.0;
                let centre = layout().centre;
                // (over the hole a hair is half a turn: there it waits)
                if touch.slid && (x - centre.0).hypot(y - centre.1) > HOLE {
                    touch.turned += turns(centre, touch.last, (x, y));
                    self.heading.set(touch.from - touch.turned);
                    touch.trail.push(now, x, y);
                    touch.last = (x, y);
                    self.feel();
                } else if touch.slid {
                    touch.last = (x, y);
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
                if let Some((vx, vy)) = touch.trail.speed(now) {
                    let centre = layout().centre;
                    let (dx, dy) = (touch.last.0 - centre.0, touch.last.1 - centre.1);
                    let speed = ((dx * vy - dy * vx) / (dx * dx + dy * dy).max(HOLE * HOLE)).to_degrees();
                    let to = self.heading.value() - project(speed, gesture::DECELERATION) / 3.0;
                    self.heading.thrown(to, -speed, &named::SETTLE);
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

    fn dressed() -> std::sync::MutexGuard<'static, ()> {
        let look = crate::worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        look
    }

    /// The name, the dial with its figures, the degree and the rows: nothing stands in the way of anything, and a row's arrow is as far from its end as from its top and foot.
    #[test]
    fn everything_on_the_page_has_its_room() {
        let _look = dressed();
        let at = layout();
        let (top, foot) = (at.centre.1 - FIGURES - 10.0, at.centre.1 + FIGURES + 10.0);
        assert!(top >= st::NAME_TOP + 22.0 + 16.0 && foot + 16.0 <= at.read, "{at:?}");
        assert_eq!((at.rows[0] - at.read - st::FIGURE_H, at.rows[1] - at.rows[0], 800.0 - at.rows[1] - st::ROW_H), (st::APART, st::ROW_H + st::GAP, 12.0));
        let (kx, ky) = at.key_centre(0);
        assert_eq!([kit::RIGHT - kx - KEY / 2.0, ky - KEY / 2.0 - at.rows[0]], [KEY_IN; 2]);
        assert!(at.dial().y0 <= fp::px(top) && at.dial().y1 >= fp::px(foot) && at.dial().y1 <= at.read_rect().y0);
    }

    fn studio_compass() -> (std::sync::MutexGuard<'static, ()>, Compass) {
        let look = dressed();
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
        while c.presses.moving() {
            std::thread::sleep(std::time::Duration::from_millis(20));
            c.frame(&mut cv);
        }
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

    /// What lies under the finger stays under it, wherever on the dial that is; let go it runs on the way it went.
    #[test]
    fn the_dial_goes_with_the_finger() {
        let (_look, mut c) = studio_compass();
        let (cx, cy) = layout().centre;
        let on = |a: f32| (cx + 110.0 * a.to_radians().sin(), cy - 110.0 * a.to_radians().cos());
        let t0 = Instant::now();
        for (from, by) in [(0.0f32, 90.0f32), (200.0, -120.0), (350.0, 40.0)] {
            c.heading.set(30.0);
            let (x, y) = on(from);
            c.down(x, y);
            for i in 1..=30 {
                let (x, y) = on(from + by * i as f32 / 30.0);
                c.moved(x, y, t0 + std::time::Duration::from_millis(8 * i));
            }
            assert!((c.heading.value() - (30.0 - by)).abs() < 0.1, "{from} by {by}: {}", c.heading.value());
            c.up(t0 + std::time::Duration::from_millis(250));
            let mut now = t0 + std::time::Duration::from_millis(250);
            for _ in 0..240 {
                now += std::time::Duration::from_millis(8);
                c.advance(now);
            }
            let on = c.heading.value() - (30.0 - by);
            assert!(on * by < 0.0 && on.abs() > 5.0 && on.abs() < 180.0, "it runs on: {on}");
        }
    }

    /// Without a place there is no row, and nothing where one would be answers a finger: the page says why.
    #[test]
    fn a_phone_that_cannot_tell_where_it_is_has_no_rows() {
        let (_look, mut c) = studio_compass();
        assert_eq!(c.quiet(), None);
        c.points.clear();
        c.location = Location::Unavailable;
        assert!(c.quiet().is_some() && c.says().ends_with("set by hand"));
        c.down(100.0, layout().rows[0] + 40.0);
        assert!(c.touch.as_ref().is_some_and(|t| t.hold == Hold::Nothing));
    }

    /// `SHOTS=DIR cargo test -p compass pictures`: with DARK=1 in the dark.
    #[test]
    fn pictures() {
        use kit::shots;
        if !shots::wanted() {
            return;
        }
        for (name, heading, far, held) in [("1-north", 0.0, true, None), ("2-turned", 163.0, true, Some(1)), ("3-faces", 200.0, true, None), ("4-no-place", 45.0, false, None)] {
            let (_look, mut c) = studio_compass();
            shots::wear(&[]);
            c.points[1].name = "Community hall of the northern allotment gardens".into();
            c.heading.set(heading);
            if !far {
                c.points.clear();
                c.location = Location::Unavailable;
            }
            if let Some(k) = held {
                c.down(100.0, layout().rows[k] + 10.0);
            }
            let mut cv = Canvas::new(violet::W, violet::H);
            c.frame(&mut cv);
            shots::keep(&format!("compass-{name}"), &cv);
        }
    }

    #[test]
    fn a_tone_with_opacity_is_mixed_into_its_ground() {
        assert_eq!(over(st::TILE, 0x2E000000), 0xFFC5C5C5);
        assert_eq!(over(st::GROUND, st::SOFT), 0xFF707070);
    }
}
