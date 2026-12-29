//! Compass (HANDOFF 7): the instrument alone in the middle of the screen, the heading in large
//! type under it, and at the foot two rows that say where the nearest water and the nearest
//! place are, how far, and which way to turn. Ported from os/apps/compass.js. The handset
//! gives no heading yet, so the dial is turned by the finger; it coasts and settles.
use super::camera::{Sprung, Trail};
use super::draw;
use super::world::*;
use std::path::Path;
use std::time::Instant;
use violet::faceplate::tokens::{device::HANDSET, gesture, layout, size, space, spring as named};
use violet::faceplate::{self as fp, interactions, parts, spring::project, Typography};
use violet::location::{Location, Point};
use violet::{mix, Canvas};

const DIRECTIONS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
/// How many of the nearest waters and places the dial marks.
const WATERS: usize = 4;
const PLACES: usize = 3;
/// Two marks never share a place: they stand at least this far apart on the ring.
const APART: f64 = 15.0;
/// Facing a point within this many degrees, its arrow is orange.
const FACING: f64 = 8.0;
const REGION: f64 = 30_000.0;

pub fn norm(a: f64) -> f64 {
    a.rem_euclid(360.0)
}

/// −180 … 180: how far to turn from one bearing to another, right is positive.
pub fn rel(to: f64, from: f64) -> f64 {
    (to - from + 540.0).rem_euclid(360.0) - 180.0
}

/// The direction a heading is called by, in eighths.
pub fn direction(heading: f64) -> &'static str {
    DIRECTIONS[(norm(heading) / 45.0).round() as usize % 8]
}

/// Marks that would sit on one another are moved apart along the ring (never inward, where
/// the letters stand): taken round the dial, each stands at least 15° after the one before.
pub fn spread(bearings: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..bearings.len()).collect();
    order.sort_by(|&a, &b| bearings[a].total_cmp(&bearings[b]));
    let mut out = vec![0.0; bearings.len()];
    let mut last = -99.0f64;
    for i in order {
        let at = bearings[i].max(last + APART);
        out[i] = at;
        last = at;
    }
    out
}

/// The arrow that says which way to turn, in eighths of a turn: an upright or a diagonal
/// arrow, and by how many quarter turns it is turned (clockwise).
pub fn arrow(turn: f64) -> (&'static str, usize) {
    let step = (turn / 45.0).round() as i64;
    let diagonal = step.rem_euclid(2) == 1;
    (if diagonal { "arrow-up-right" } else { "arrow-up" }, (step.rem_euclid(8) / 2) as usize)
}

/// A 9 by 9 glyph turned by quarter turns, clockwise.
pub fn turned(rows: &[u16; 9], quarters: usize) -> [u16; 9] {
    let mut now = *rows;
    for _ in 0..quarters % 4 {
        let mut next = [0u16; 9];
        for (r, row) in next.iter_mut().enumerate() {
            for c in 0..9 {
                if now[8 - c] >> r & 1 == 1 {
                    *row |= 1 << c;
                }
            }
        }
        now = next;
    }
    now
}

/// The line under the heading while the Compass guides to a point from Maps.
pub fn guide(name: &str, metres: f64, turn: f64) -> String {
    let turn = turn.round();
    let way = if turn.abs() <= FACING { "straight ahead".to_string() } else { format!("turn {}° {}", turn.abs(), if turn > 0.0 { "right" } else { "left" }) };
    format!("to {} · {} · {way}", name.to_lowercase(), far(metres))
}

/// A point the dial marks: of the water or of the places around.
#[derive(Clone, Debug)]
pub struct Mark {
    pub water: bool,
    pub name: String,
    pub icon: &'static str,
    pub bearing: f64,
    pub metres: f64,
}

/// The four nearest waters and the three nearest places about a point, nearest first.
pub fn marks(places: &[Place], from: Point) -> Vec<Mark> {
    let near = |water: bool, count: usize| {
        let mut found: Vec<Mark> = places
            .iter()
            .filter(|p| !p.settlement() && if water { p.layer() == 1 } else { p.layer() == PLACE })
            .map(|p| Mark { water, name: p.label(), icon: p.layer_icon(), bearing: bearing(from, p.point), metres: distance(from, p.point) })
            .collect();
        found.sort_by(|a, b| a.metres.total_cmp(&b.metres));
        found.truncate(count);
        found
    };
    let mut all = near(true, WATERS);
    all.extend(near(false, PLACES));
    all
}

/// Where the parts of the screen stand: the display zone runs from the band to the deck,
/// 16 from the top and 24 from the foot, its parts 16 apart; the deck is two rows.
pub struct Layout {
    pub centre: (f32, f32),
    pub read: f32,
    pub note: f32,
    pub rows: [f32; 2],
    pub row: f32,
}

pub fn layout(with_note: bool) -> Layout {
    let t = fp::t();
    let row = fp::look().control_lg;
    let second = HANDSET.height - HANDSET.safe_bottom - row;
    let first = second - layout::SEAM - row;
    let foot = first - layout::SEAM - layout::STACK_LG;
    let note = foot - t.fine.line;
    let read = (if with_note { note - layout::STACK_MD } else { foot }) - t.readout_lg.line;
    let face = (HANDSET.safe_top + layout::STACK_MD, read - layout::STACK_MD);
    Layout { centre: (HANDSET.width / 2.0, (face.0 + face.1) / 2.0), read, note, rows: [first, second], row }
}

#[derive(Clone, Copy, PartialEq)]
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
    pub fonts: Typography,
    pub location: Location,
    fix: Option<Point>,
    catalog: Vec<Atlas>,
    places: Vec<Place>,
    shared_places: bool,
    pub points: Vec<Mark>,
    shown: Vec<f64>,
    /// The heading, kept unwrapped (it may pass 360) so the dial never spins back.
    heading: Sprung,
    /// Which of the nearest, by kind: touching a row takes the next.
    pick: [usize; 2],
    pub target: Option<Place>,
    touch: Option<Touch>,
    /// What is felt as the dial turns: the last mark of thirty degrees passed (none before the
    /// heading is known) and which of the two rows is faced (bit 0 water, bit 1 a place).
    felt: (Option<i32>, u8),
}

/// The mark of `every` degrees a heading `a` (0 to 360) is in, and whether it is clear of the
/// mark's edges by `past` (compass.js: a hand that trembles on a mark does not rattle).
pub fn mark_cell(a: f64, every: f64, past: f64) -> (i32, bool) {
    let cell = (a / every).floor();
    let off = a - cell * every;
    (cell as i32, off.min(every - off) >= past)
}

/// What passing into the mark nearest `a` is felt as: the four points of the compass firmly.
pub fn mark_feel(a: f64, every: f64) -> &'static str {
    let mark = ((a / every).round() * every) % 360.0;
    if mark % 90.0 == 0.0 { interactions::haptics::compass::CARDINAL } else { interactions::haptics::compass::MARK }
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
            shown: Vec::new(),
            heading: Sprung::at(0.0, &named::MOVE, 0.02),
            pick: [0, 0],
            target: super::destination::take(),
            touch: None,
            felt: (None, 0),
        }
    }

    /// Feel the dial where it stands now (compass.js `draw`): every mark of thirty degrees that
    /// passes under the line, whoever turns the dial, and turning to face a row's point.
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

    pub fn heading(&self) -> f64 {
        norm(f64::from(self.heading.value()))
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
        self.shown = spread(&self.points.iter().map(|p| p.bearing).collect::<Vec<_>>());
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
                    self.shown.clear();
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

    /// The line of fine print under the heading: only while it guides to a point from Maps
    /// (or, on the handset, while there is no location to point from).
    fn note(&self) -> String {
        if let (Some(target), Some(fix)) = (&self.target, self.fix) {
            return guide(&target.label(), distance(fix, target.point), rel(bearing(fix, target.point), self.heading()));
        }
        self.status().to_lowercase()
    }

    /// The nearest of a kind that the row shows now.
    /// (No allocation: `feel` asks this at every frame of a turning dial.)
    fn nearest(&self, water: bool) -> Option<&Mark> {
        let of = || self.points.iter().filter(move |p| p.water == water);
        let n = of().count();
        if n == 0 { None } else { of().nth(self.pick[usize::from(!water)] % n) }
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
    }

    pub fn leave(&mut self) {
        self.touch = None;
        self.felt = (None, 0);
        self.fix = None;
        self.places.clear();
        self.points.clear();
        self.shown.clear();
        self.location = Location::Acquiring;
    }

    pub fn draw(&self, cv: &mut Canvas) {
        cv.reset_clip();
        parts::ground(cv);
        let (f, g, b, t) = (&self.fonts, fp::g(), fp::b(), fp::t());
        let note = self.note();
        let at = layout(!note.is_empty());
        let (cx, cy) = at.centre;
        let heading = self.heading();
        let s = fp::SCALE;
        let on_ring = |degrees: f64, r: f32| {
            let a = (degrees - heading).to_radians();
            (cx + r * a.sin() as f32, cy - r * a.cos() as f32)
        };
        if self.shared_places && self.fix.is_some() {
            f.label_mid(cv, t.fine, "OpenFreeMap © OpenMapTiles · Data from OpenStreetMap", 0., HANDSET.width, 48., g.ink_2);
        }
        // the ring: a tick every 2° and a heavy one every 30°
        let hair = g.line_strong;
        let faint = mix(g.chassis, hair | 0xff00_0000, (hair >> 24) as f32 / 255.0);
        for d in (0..360).step_by(2) {
            let major = d % 30 == 0;
            let (width, tone) = if major { (size::STROKE_MARK, g.ink_1) } else { (size::STROKE_HAIR, faint) };
            // (the canvas rounds the ends of a line; the reference's ticks are cut square)
            let inner: f32 = if major { 100.0 } else { 106.0 };
            let (a, b) = (on_ring(f64::from(d), inner + width / 2.0), on_ring(f64::from(d), 122.0 - width / 2.0));
            cv.line(a.0 * s, a.1 * s, b.0 * s, b.1 * s, width * s, tone);
        }
        // north: a triangle on the ring
        let rad = (-heading).to_radians();
        let turn = |x: f32, y: f32| {
            let (sin, cos) = (rad.sin() as f32, rad.cos() as f32);
            [(cx + x * cos - y * sin) * s, (cy + x * sin + y * cos) * s]
        };
        cv.triangle([turn(0.0, -138.0), turn(-6.0, -127.0), turn(6.0, -127.0)], g.ink_1);
        // figures and letters travel round with the dial but stay upright
        let figures = draw::inherited(t.caption);
        for d in (0..360).step_by(30) {
            let (x, y) = on_ring(f64::from(d), 146.0);
            draw::centred(cv, f, figures, &d.to_string(), x, y, g.ink_2);
        }
        let letters = draw::inherited(t.heading);
        for (i, letter) in ["N", "E", "S", "W"].iter().enumerate() {
            let (x, y) = on_ring(90.0 * i as f64, 70.0);
            draw::centred(cv, f, letters, letter, x, y, if i == 0 { g.ink_1 } else { g.ink_2 });
        }
        // the level and the cross-hair
        cv.circle(cx * s, cy * s, 32.0 * s, g.recess);
        let alpha = (hair >> 24) as f32 / 255.0;
        cv.round_rect_alpha(fp::bounds(cx - 56.0, cy - size::STROKE_HAIR / 2.0, 112.0, size::STROKE_HAIR), 0.0, hair, alpha);
        cv.round_rect_alpha(fp::bounds(cx - size::STROKE_HAIR / 2.0, cy - 56.0, size::STROKE_HAIR, 112.0), 0.0, hair, alpha);
        // the points around: small icons on the ring, each on a patch of the casing
        for (mark, shown) in self.points.iter().zip(&self.shown) {
            let (x, y) = on_ring(*shown, 94.0);
            fp::inner(cv, fp::bounds(x - space::S20 / 2.0, y - space::S20 / 2.0, space::S20, space::S20), g.chassis);
            fp::icon(cv, mark.icon, x - size::ICON_XS / 2.0, y - size::ICON_XS / 2.0, size::ICON_XS, g.ink_1);
        }
        // the fixed line at the top: now. Drawn last, over the marks and the figures.
        cv.line(cx * s, (cy - 164.0) * s, cx * s, (cy - 92.0) * s, size::STROKE_MARK * 1.5 * s, g.accent);

        // the heading: degrees in the first ink, the direction in the third
        let style = t.readout_lg;
        let (value, word) = (format!("{}°", heading.round() as u32 % 360), direction(heading));
        let (value_w, word_w) = (f.width(style, &value), f.width(style, word));
        let left = (HANDSET.width - value_w - space::S12 - word_w) / 2.0;
        f.label(cv, style, &value, left, at.read, g.ink_1);
        f.label(cv, style, word, left + value_w + space::S12, at.read, g.ink_3);
        if !note.is_empty() {
            let fine = t.fine;
            f.label_mid(cv, fine, &note, 0.0, HANDSET.width, at.note, g.ink_2);
        }

        // the two rows at the foot, built like the list in Maps
        let pressed = self.touch.as_ref().map(|touch| touch.hold);
        for (k, water) in [true, false].into_iter().enumerate() {
            let (y, h) = (at.rows[k], at.row);
            let x = layout::MARGIN;
            fp::plate(cv, fp::bounds(x, y, parts::FULL, h), if pressed == Some(Hold::Row(k)) { b.key_pressed } else { b.key });
            let mark = self.nearest(water);
            let icon = mark.map_or(if water { "drop" } else { "home" }, |m| m.icon);
            fp::icon(cv, icon, x + layout::PAD_LG, y + (h - size::ICON_MD) / 2.0, size::ICON_MD, b.ink_1);
            let text = x + layout::PAD_LG + size::ICON_MD + space::S12;
            let caption = parts::caption_style();
            let first = y + (h - t.label.line - caption.line) / 2.0;
            let arrow_x = x + parts::FULL - layout::PAD_LG - size::ICON_MD;
            let mut room = arrow_x - space::S12 - text;
            if let Some(mark) = mark {
                let away = far(mark.metres);
                room -= f.width(t.data, &away) + space::S12;
                f.label_end(cv, t.data, &away, arrow_x - space::S12, y + (h - t.data.line) / 2.0, b.ink_2);
                let turn = rel(mark.bearing, heading).round();
                let (name, quarters) = arrow(turn);
                turned_icon(cv, name, quarters, arrow_x, y + (h - size::ICON_MD) / 2.0, size::ICON_MD, if turn.abs() <= FACING { b.accent } else { b.ink_3 });
            }
            let name = mark.map_or(if water { "Water" } else { "Places" }.to_string(), |m| m.name.clone());
            f.label(cv, t.label, &f.fit(t.label, &name, room), text, first, b.ink_1);
            f.label(cv, caption, if water { "nearest water" } else { "nearest place" }, text, first + t.label.line, b.ink_2);
        }
        fp::home_indicator(cv);
    }

    pub fn down(&mut self, x: f32, y: f32) {
        let at = layout(!self.note().is_empty());
        let hold = if y < at.read {
            Hold::Dial
        } else if let Some(k) = (0..2).find(|&k| y >= at.rows[k] && y < at.rows[k] + at.row && x >= layout::MARGIN && x < HANDSET.width - layout::MARGIN) {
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

/// A small icon turned by quarter turns about the middle of its box, as the reference turns
/// its arrow: the dots themselves are turned, or the drawn lines when the system's icons are lines.
fn turned_icon(cv: &mut Canvas, name: &str, quarters: usize, x: f32, y: f32, side: f32, colour: violet::Color) {
    if quarters % 4 == 0 {
        return fp::icon(cv, name, x, y, side, colour);
    }
    let settings = &fp::look().settings;
    let lines = fp::art::line(name);
    if settings.is("icons", "line") && !lines.is_empty() {
        let mut numbers: Vec<Vec<f32>> = Vec::new();
        for (_, values) in lines {
            let mut values = values.to_vec();
            for _ in 0..quarters % 4 {
                for pair in values.chunks_mut(2) {
                    if let [px, py] = pair {
                        (*px, *py) = (24.0 - *py, *px);
                    }
                }
            }
            numbers.push(values);
        }
        let ops: Vec<(char, &[f32])> = lines.iter().zip(&numbers).map(|((op, _), values)| (*op, values.as_slice())).collect();
        return fp::drawing(cv, &ops, x, y, side, size::STROKE_ICON, colour);
    }
    let Some(rows) = fp::art::symbol(name) else { return };
    let rows = turned(rows, quarters).map(u32::from);
    let join = if settings.is("join", "dots") { "" } else { "lines" };
    fp::matrix(cv, &rows, 9, x, y, side, colour, fp::Dots { shape: settings.get("dots"), join, hold: (fp::Hold::Centre, fp::Hold::Centre), live: None, alpha: 1.0 });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_felt_once_the_heading_is_clear_of_it_and_the_four_points_firmly() {
        // (interactions.haptics.compass: every 30°, felt 1.5° past)
        assert_eq!(mark_cell(31.0, 30.0, 1.5), (1, false), "a hand trembling on the mark does not rattle");
        assert_eq!(mark_cell(32.0, 30.0, 1.5), (1, true));
        assert_eq!(mark_cell(359.0, 30.0, 1.5), (11, false));
        assert_eq!(mark_feel(32.0, 30.0), "tick");
        assert_eq!(mark_feel(88.0, 30.0), "press");
        assert_eq!(mark_feel(358.0, 30.0), "press", "north");
    }

    /// compass.js `draw`: nothing in the first moment; a mark passed is felt once (the four
    /// points firmly), and turning to face a row's point commits once, not at every frame.
    #[test]
    fn the_dial_is_felt_mark_by_mark_and_facing_a_point_commits_once() {
        use violet::faceplate::feel;
        let mut c = Compass::new();
        let mark = |water, bearing| Mark { water, name: String::new(), icon: "", bearing, metres: 100.0 };
        c.points = vec![mark(true, 90.0), mark(false, 200.0)];
        feel::record(true);
        let mut at = |c: &mut Compass, deg: f32| {
            c.heading.set(deg);
            c.feel();
            feel::take()
        };
        assert_eq!(at(&mut c, 0.0), Vec::<&str>::new(), "the first moment: nothing");
        assert_eq!(at(&mut c, 20.0), Vec::<&str>::new());
        assert_eq!(at(&mut c, 30.5), Vec::<&str>::new(), "on the mark, not yet past it");
        assert_eq!(at(&mut c, 33.0), ["tick"]);
        assert_eq!(at(&mut c, 34.0), Vec::<&str>::new(), "held on it: once");
        assert_eq!(at(&mut c, 85.0), ["press", "commit"], "east, and facing the water");
        assert_eq!(at(&mut c, 86.0), Vec::<&str>::new());
        assert_eq!(at(&mut c, 120.0), Vec::<&str>::new(), "on the next mark, and no longer facing it");
        feel::record(false);
    }

    #[test]
    fn the_heading_is_called_by_its_eighth() {
        assert_eq!((direction(324.0), direction(0.0), direction(359.0), direction(22.0), direction(23.0), direction(181.0)), ("NW", "N", "N", "N", "NE", "S"));
        assert_eq!(rel(10.0, 350.0), 20.0);
        assert_eq!(rel(350.0, 10.0), -20.0);
        assert_eq!(rel(180.0, 0.0), -180.0);
        assert_eq!(norm(-36.0), 324.0);
    }

    #[test]
    fn two_marks_never_share_a_place() {
        // taken round the dial, each stands at least 15° after the one before
        let shown = spread(&[100.0, 12.0, 104.0, 20.0, 300.0]);
        assert_eq!(shown, vec![100.0, 12.0, 115.0, 27.0, 300.0]);
        let mut sorted = shown.clone();
        sorted.sort_by(f64::total_cmp);
        assert!(sorted.windows(2).all(|pair| pair[1] - pair[0] >= APART));
    }

    #[test]
    fn the_arrow_turns_in_eighths() {
        assert_eq!(arrow(0.0), ("arrow-up", 0));
        assert_eq!(arrow(22.0), ("arrow-up", 0));
        assert_eq!(arrow(48.0), ("arrow-up-right", 0));
        assert_eq!(arrow(90.0), ("arrow-up", 1));
        assert_eq!(arrow(135.0), ("arrow-up-right", 1));
        assert_eq!(arrow(180.0), ("arrow-up", 2));
        assert_eq!(arrow(-180.0), ("arrow-up", 2));
        assert_eq!(arrow(-90.0), ("arrow-up", 3));
        assert_eq!(arrow(-45.0), ("arrow-up-right", 3));
        assert_eq!(arrow(-135.0), ("arrow-up-right", 2));
    }

    #[test]
    fn a_glyph_is_turned_by_quarter_turns() {
        // one dot at the top, one column right of the middle
        let mut rows = [0u16; 9];
        rows[0] = 1 << 5;
        let once = turned(&rows, 1);
        assert_eq!(once[5], 1 << 8, "top goes to the right");
        let twice = turned(&rows, 2);
        assert_eq!(twice[8], 1 << 3);
        assert_eq!(turned(&rows, 4), rows);
        assert_eq!(turned(&turned(&rows, 3), 1), rows);
    }

    #[test]
    fn the_line_of_guidance_reads_as_the_design_has_it() {
        assert_eq!(guide("Spring", 700.0, 3.0), "to spring · 700 m · straight ahead");
        assert_eq!(guide("Rotes Rathaus", 1240.0, -41.6), "to rotes rathaus · 1.2 km · turn 42° left");
        assert_eq!(guide("Rewe", 240.0, 9.0), "to rewe · 240 m · turn 9° right");
    }

    #[test]
    fn the_dial_stands_in_the_middle_of_what_the_heading_leaves() {
        let _look = crate::worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let at = layout(false);
        // handoff/screens/compass.json: the heading's line at 580, rows at 656 and 724, 64 high
        assert_eq!((at.centre, at.read, at.rows, at.row), ((180.0, 308.0), 580.0, [656.0, 724.0], 64.0));
        // with the line of guidance the heading moves up by the line and the gap
        let at = layout(true);
        assert_eq!((at.note, at.read, at.centre.1), (616.0, 552.0, 294.0));
    }

    #[test]
    fn the_dial_marks_the_nearest_waters_and_places_of_the_map() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/maps/berlin.vmap");
        let home = Point { lat: 52.52, lon: 13.405 };
        let places = Atlas::open(Path::new(path)).unwrap().places(home, REGION).unwrap();
        let found = marks(&places, home);
        assert_eq!(found.iter().filter(|m| m.water).count(), WATERS);
        assert_eq!(found.iter().filter(|m| !m.water).count(), PLACES);
        // handoff/screens/compass.json (round 23, Lastbook's Berlin): the nearest place is a faculty
        // of the Humboldt University, 190 m away
        let place = found.iter().find(|m| !m.water).unwrap();
        assert_eq!((place.name.as_str(), far(place.metres).as_str(), place.icon), ("Wirtschaftswissenschaftliche Fakultät der HU", "190 m", "home"));
        // the nearest water is the tap the reference shows at 390 m. The reference's own data counts
        // 110 574 m to a degree of latitude; with R = 6 371 000 m (HANDOFF 7.1) it is 111 195, so the
        // handset measures a point a little farther north or south than the reference does.
        let water = found.iter().find(|m| m.water).unwrap();
        assert_eq!((water.name.as_str(), water.icon), ("Drinking water", "drop"));
        assert!((water.metres - 390.0).abs() < 390.0 * 0.01, "{}", water.metres);
    }
}
