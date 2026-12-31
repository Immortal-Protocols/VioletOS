//! What stands where on a screen. Each screen is laid out once per change as a
//! list of `Part`s in logical points (360 x 800): what it is, where, and what a
//! finger on it does. Drawing and hit-testing read the same list, so a key is
//! always touched where it is seen. Parts that scroll stand in content
//! coordinates and are seen `off` higher, inside the screen's window.
use violet::faceplate::{ring::Mode, studio as st};

/// Targets reach this far past what is drawn: sweaty fingers miss by a few points.
pub const SLOP: f32 = 4.0;
/// The height of a chip.
pub const CHIP_H: f32 = 52.0;
/// Between chips, across and down.
pub const CHIP_GAP: f32 = 8.0;
/// Where a page's words begin and end, and how wide its tiles are.
pub const LEFT: f32 = st::EDGE;
pub const WIDE: f32 = 360.0 - 2.0 * st::EDGE;

/// What a finger can do on a screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Back,
    Next,
    Settings,
    EditProfile,
    Pick(Group, usize),
    Toggle(Toggle),
    PlanIt,
    OpenPlan,
    Cancel,
    Start,
    Easier,
    Harder,
    NewPlan,
    Exercise(usize, usize),
    SwapPick(usize),
    SwapKeep,
    /// Beside a sheet: it closes.
    Away,
    Done,
    Skip,
    SkipExercise,
    Pause,
    Resume,
    End,
    AddRest,
    Reps(i8),
    Load(i8),
    Effort(usize),
    Finish,
}

/// The choices a chip belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Goal,
    Experience,
    Equipment,
    Minutes,
    Days,
    Units,
    Limits,
    Focus,
    Length,
    Energy,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Toggle {
    Voice,
    Headset,
}

/// The signs a round key carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    Left,
    More,
    Pause,
    Minus,
    Plus,
}

/// How a key is painted: the one thing to do (black), or any other (grey).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Dark,
    Light,
}

/// The sizes of words a screen uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Type {
    /// 14/20, the one plain size.
    Body,
    /// 17/22, a page's name and what is said at once.
    Title,
    /// 32/38 medium: the exercise in a workout, read at arm's length.
    Huge,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    Ink,
    Soft,
    Faint,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    Name(String),
    NameLine(String, String),
    Disc(Sign),
    Group { name: String, end: String },
    Chip { word: String, on: bool },
    /// A key; one taller than a foot key says its word large, with `line` under it.
    Key { word: String, tone: Tone, ring: bool, line: String },
    Row { first: String, second: String, end: String },
    Switch { first: String, second: String, on: bool },
    Text { lines: Vec<String>, style: Type, ink: Ink, mid: bool },
    /// The one large figure of a page, its unit, and what it counts under it.
    Figure { value: String, unit: String, counts: String },
    /// A tile of figures beside each other, each with what it counts.
    Stats(Vec<(String, String)>),
    /// Violet's ring, doing `Mode`.
    Ring(Mode),
    /// A countdown: `share` of it still to go, the seconds, and what it counts.
    Countdown { share: f32, secs: String, label: String },
    /// How far through the workout, 0 to 1.
    Bar(f32),
    /// The white box of a sheet over the shaded page.
    Sheet,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Part {
    /// x, y, w, h in points; content coordinates when `scrolls`.
    pub at: [f32; 4],
    pub kind: Kind,
    pub hit: Option<Hit>,
    pub scrolls: bool,
}

/// The ground behind the keys at a page's foot reaches this far over the highest of them.
pub const BAND_OVER: f32 = 12.0;
/// What scrolls is seen from a little under the head (its name and line, its
/// round keys), so nothing of it stands against the head's last line.
pub const HEAD_CLEAR: f32 = st::HEAD_END + 8.0;
/// Over the ground behind the foot, what scrolls fades into it over this many points.
pub const FADE: f32 = 28.0;

/// A whole screen: what stands fixed, what scrolls in `window`, and a sheet over it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Page {
    pub parts: Vec<Part>,
    /// The band what scrolls is seen in (top, bottom), points. Below the bottom, on
    /// a page with keys at its foot, lies solid ground: nothing that scrolls is seen
    /// or touched there.
    pub window: (f32, f32),
    /// Where what scrolls ends, in content coordinates.
    pub height: f32,
    pub sheet: Vec<Part>,
}

/// Whether (x, y) is on `at`, with the slop around it.
pub fn on([x, y, w, h]: [f32; 4], tx: f32, ty: f32) -> bool {
    (x - SLOP..x + w + SLOP).contains(&tx) && (y - SLOP..y + h + SLOP).contains(&ty)
}

impl Page {
    /// Whether keys stand at the foot, over a band of ground.
    pub fn footed(&self) -> bool {
        self.window.1 < 800.0
    }

    /// How far what scrolls can go: far enough that its last part stands clear
    /// over the foot (the band and the keys in it), a gap between.
    pub fn max_scroll(&self) -> f32 {
        let gap = if self.footed() { st::APART - BAND_OVER } else { st::APART };
        (self.height + gap - self.window.1).max(0.0)
    }

    /// Where a part is seen now.
    pub fn seen(&self, p: &Part, off: f32) -> [f32; 4] {
        let [x, y, w, h] = p.at;
        if p.scrolls {
            [x, y - off, w, h]
        } else {
            [x, y, w, h]
        }
    }

    /// What a finger at (x, y) is on. With a sheet up, only the sheet counts and
    /// anywhere beside it closes it.
    pub fn hit(&self, x: f32, y: f32, off: f32) -> Option<Hit> {
        if !self.sheet.is_empty() {
            let inside = self.sheet.iter().any(|p| p.kind == Kind::Sheet && on(p.at, x, y));
            let hit = self.sheet.iter().rev().filter(|p| p.hit.is_some()).find(|p| on(p.at, x, y)).and_then(|p| p.hit);
            return hit.or(if inside { None } else { Some(Hit::Away) });
        }
        // fixed parts first: they float over what scrolls
        let fixed = self.parts.iter().filter(|p| !p.scrolls && p.hit.is_some()).find(|p| on(p.at, x, y));
        if let Some(p) = fixed {
            return p.hit;
        }
        if !(self.window.0..self.window.1).contains(&y) {
            return None;
        }
        self.parts.iter().filter(|p| p.scrolls && p.hit.is_some()).find(|p| on(self.seen(p, off), x, y)).and_then(|p| p.hit)
    }

    /// Where the part a hit belongs to is seen now (for drawing only it again).
    pub fn place(&self, hit: Hit, off: f32) -> Option<[f32; 4]> {
        self.sheet.iter().chain(&self.parts).find(|p| p.hit == Some(hit)).map(|p| self.seen(p, off))
    }

    /// Where the first part of a kind is seen (a countdown, the bar).
    pub fn place_of(&self, is: impl Fn(&Kind) -> bool, off: f32) -> Option<[f32; 4]> {
        self.parts.iter().find(|p| is(&p.kind)).map(|p| self.seen(p, off))
    }
}

/// Lays a page out from the top down: what scrolls flows, the head and foot are placed.
pub struct Lay {
    pub page: Page,
    pub y: f32,
}

impl Lay {
    /// A page whose scrolling content starts at `top` and is seen from under the
    /// head down to `bottom`.
    pub fn new(top: f32, bottom: f32) -> Lay {
        Lay { page: Page { window: (HEAD_CLEAR, bottom), ..Page::default() }, y: top }
    }
    /// A page with keys at its foot, the highest at `keys`: what scrolls is seen
    /// down to the band of ground behind them.
    pub fn footed(top: f32, keys: f32) -> Lay {
        Lay::new(top, keys - BAND_OVER)
    }
    /// A fixed part.
    pub fn fixed(&mut self, at: [f32; 4], kind: Kind, hit: Option<Hit>) {
        self.page.parts.push(Part { at, kind, hit, scrolls: false });
    }
    /// A part in the flow, `h` high, as wide as the page.
    pub fn flow(&mut self, h: f32, kind: Kind, hit: Option<Hit>) {
        self.flow_at([LEFT, self.y, WIDE, h], kind, hit);
        self.y += h;
    }
    /// A part in the flow at a place of its own (the flow does not move).
    pub fn flow_at(&mut self, at: [f32; 4], kind: Kind, hit: Option<Hit>) {
        self.page.height = self.page.height.max(at[1] + at[3]);
        self.page.parts.push(Part { at, kind, hit, scrolls: true });
    }
    pub fn gap(&mut self, h: f32) {
        self.y += h;
    }
    /// A group's name, and what stands at the end of its line.
    pub fn group(&mut self, name: &str, end: &str) {
        self.flow(20.0, Kind::Group { name: name.into(), end: end.into() }, None);
        self.y += st::UNDER;
    }
    /// Chips in `cols` columns: `on(i)` says which are chosen.
    pub fn chips(&mut self, group: Group, words: &[String], cols: usize, on: impl Fn(usize) -> bool) {
        for (i, word) in words.iter().enumerate() {
            let at = chip_at(self.y, i, cols);
            self.flow_at(at, Kind::Chip { word: word.clone(), on: on(i) }, Some(Hit::Pick(group, i)));
        }
        self.y += chips_height(words.len(), cols);
    }
    pub fn done(self) -> Page {
        self.page
    }
}

/// Where chip `i` of a grid of `cols` columns stands, the grid's top at `y`.
pub fn chip_at(y: f32, i: usize, cols: usize) -> [f32; 4] {
    let cols = cols.max(1);
    let w = (WIDE - (cols - 1) as f32 * CHIP_GAP) / cols as f32;
    let (row, col) = (i / cols, i % cols);
    [LEFT + col as f32 * (w + CHIP_GAP), y + row as f32 * (CHIP_H + CHIP_GAP), w, CHIP_H]
}

/// How high a grid of `n` chips in `cols` columns is.
pub fn chips_height(n: usize, cols: usize) -> f32 {
    let rows = n.div_ceil(cols.max(1));
    rows as f32 * CHIP_H + rows.saturating_sub(1) as f32 * CHIP_GAP
}

/// Keys side by side across the foot row at `y`: `n` of them, the `i`th.
pub fn across(y: f32, i: usize, n: usize) -> [f32; 4] {
    let (x, w) = (st::FOOT_SIDE, 360.0 - 2.0 * st::FOOT_SIDE);
    let n = n.max(1);
    let each = (w - (n - 1) as f32 * st::KEYS_APART) / n as f32;
    [x + i as f32 * (each + st::KEYS_APART), y, each, st::KEY_H]
}

/// A finger that moves, and the list that follows it and runs on when let go.
#[derive(Clone, Debug, Default)]
pub struct Scroll {
    pub off: f32,
    pub max: f32,
    /// Points a second, while it runs on.
    pub speed: f32,
    /// The finger: where the drag began, the offset then, and its last two samples.
    drag: Option<(f32, f32, [(f32, f64); 2])>,
}

impl Scroll {
    /// What may be scrolled now; an offset past it comes back inside.
    pub fn bound(&mut self, max: f32) {
        self.max = max.max(0.0);
        self.off = self.off.clamp(0.0, self.max);
    }
    pub fn reset(&mut self) {
        *self = Scroll { max: self.max, ..Scroll::default() };
    }
    pub fn grab(&mut self, y: f32, t: f64) {
        self.speed = 0.0;
        self.drag = Some((y, self.off, [(y, t), (y, t)]));
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    /// The finger is at `y` at time `t` (seconds).
    pub fn drag_to(&mut self, y: f32, t: f64) {
        if let Some((from, off, samples)) = &mut self.drag {
            self.off = (*off + *from - y).clamp(0.0, self.max);
            *samples = [samples[1], (y, t)];
        }
    }
    /// Let go: it runs on as fast as the finger went.
    pub fn release(&mut self) {
        if let Some((_, _, [(y0, t0), (y1, t1)])) = self.drag.take() {
            let dt = (t1 - t0) as f32;
            self.speed = if dt > 0.0 && dt < 0.1 { ((y0 - y1) / dt).clamp(-4000.0, 4000.0) } else { 0.0 };
        }
    }
    pub fn moving(&self) -> bool {
        self.drag.is_none() && self.speed.abs() > 8.0
    }
    /// `dt` seconds on: it slows and stops at the ends. True while it still runs.
    pub fn step(&mut self, dt: f32) -> bool {
        if !self.moving() {
            self.speed = 0.0;
            return false;
        }
        self.off += self.speed * dt;
        self.speed *= (-4.0 * dt).exp();
        if self.off <= 0.0 || self.off >= self.max {
            self.off = self.off.clamp(0.0, self.max);
            self.speed = 0.0;
        }
        self.moving()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Page {
        let mut lay = Lay::new(200.0, 600.0);
        lay.fixed([12.0, 44.0, 44.0, 44.0], Kind::Disc(Sign::Left), Some(Hit::Back));
        lay.chips(Group::Focus, &["A".into(), "B".into(), "C".into(), "D".into()], 3, |i| i == 1);
        lay.gap(600.0);
        lay.flow(52.0, Kind::Chip { word: "Far".into(), on: false }, Some(Hit::Start));
        lay.done()
    }

    #[test]
    fn chips_fill_the_width_in_even_columns() {
        let (a, c) = (chip_at(0.0, 0, 3), chip_at(0.0, 2, 3));
        assert_eq!(a[0], LEFT);
        assert!((c[0] + c[2] - (LEFT + WIDE)).abs() < 1e-3, "the last column ends where the page does");
        assert_eq!(chip_at(0.0, 3, 3)[1], CHIP_H + CHIP_GAP, "the fourth starts the next row");
        assert_eq!(chips_height(4, 3), 2.0 * CHIP_H + CHIP_GAP);
        assert_eq!(chips_height(0, 3), 0.0);
    }

    #[test]
    fn a_touch_finds_what_is_seen_there() {
        let p = page();
        let b = chip_at(200.0, 1, 3);
        assert_eq!(p.hit(b[0] + 10.0, b[1] + 10.0, 0.0), Some(Hit::Pick(Group::Focus, 1)));
        // a little beside it still counts, half the gap does not reach the next one
        assert_eq!(p.hit(b[0] - 3.0, b[1] + 10.0, 0.0), Some(Hit::Pick(Group::Focus, 1)));
        assert_eq!(p.hit(30.0, 60.0, 0.0), Some(Hit::Back));
        // scrolled 100 up: the chip is 100 higher, and what left the window is not touched
        assert_eq!(p.hit(b[0] + 10.0, b[1] - 90.0, 100.0), Some(Hit::Pick(Group::Focus, 1)));
        assert_eq!(p.hit(b[0] + 10.0, b[1] + 10.0, 100.0), None);
        assert!(p.max_scroll() > 0.0, "what is below the window can be scrolled to");
        let far = p.parts.iter().find(|x| x.hit == Some(Hit::Start)).unwrap().at;
        assert_eq!(p.hit(100.0, far[1] + 10.0, 0.0), None, "below the window nothing is touched");
        assert_eq!(p.hit(100.0, far[1] + 10.0 - p.max_scroll(), p.max_scroll()), Some(Hit::Start));
    }

    #[test]
    fn with_a_sheet_up_only_the_sheet_counts() {
        let mut p = page();
        p.sheet.push(Part { at: [8.0, 500.0, 344.0, 292.0], kind: Kind::Sheet, hit: None, scrolls: false });
        p.sheet.push(Part { at: [16.0, 700.0, 328.0, 63.0], kind: Kind::Chip { word: "Keep".into(), on: false }, hit: Some(Hit::SwapKeep), scrolls: false });
        assert_eq!(p.hit(30.0, 60.0, 0.0), Some(Hit::Away), "the page under it is not touched");
        assert_eq!(p.hit(100.0, 720.0, 0.0), Some(Hit::SwapKeep));
        assert_eq!(p.hit(100.0, 520.0, 0.0), None, "the sheet's own ground does nothing");
    }

    #[test]
    fn keys_across_the_foot_share_it() {
        let (a, b, c) = (across(700.0, 0, 3), across(700.0, 1, 3), across(700.0, 2, 3));
        assert_eq!(a[0], st::FOOT_SIDE);
        assert!((b[0] - (a[0] + a[2] + st::KEYS_APART)).abs() < 1e-3);
        assert!((c[0] + c[2] - (360.0 - st::FOOT_SIDE)).abs() < 1e-3);
    }

    #[test]
    fn a_fling_runs_on_and_stops_at_the_end() {
        let mut s = Scroll::default();
        s.bound(500.0);
        s.grab(400.0, 0.0);
        s.drag_to(380.0, 0.016);
        s.drag_to(340.0, 0.032);
        assert_eq!(s.off, 60.0);
        s.release();
        assert!(s.moving() && s.speed > 0.0, "it runs on the way the finger went");
        let mut n = 0;
        while s.step(1.0 / 60.0) {
            n += 1;
            assert!(n < 600, "it stops");
        }
        assert!(s.off > 60.0 && s.off <= 500.0);
        s.bound(10.0);
        assert_eq!(s.off, 10.0, "a shorter page brings it back inside");
    }
}
