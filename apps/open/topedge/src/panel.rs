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
    cloth,
    draw::{cap, carry, clock_of, drain, figure, figure_width, icon, large, left_of, sign, two, words, Hit, Tones, BLACK, IN_TILE, T14, T15, THIN26, WHITE},
    edge::{Edge, Stands, Tile, TILES},
    signs,
};
use violet::{
    faceplate::{self as fp, dark, focus, ring, slider::{self, Slider}, spring::spring, spring::Motion, taken::{Side, Taken}, tokens::Spring, Typography, SCALE},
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
/// The light and the sound: a row of each, its sign, where its line begins, and the room its figure has at the end.
const ROW: f32 = 40.0;
const SIGN: f32 = 24.0;
const LINE_X: f32 = SIGN + 14.0;
const FIGURE: f32 = 44.0;
/// The search over the keys: a capsule, so its sign stands a third of its height from its end, and the word 8 after that (docs/design/os-store/v22.md, "Containers").
const FIND_H: f32 = 44.0;
const FIND_IN: f32 = 14.0;
const FIND_SIGN: f32 = 20.0;
const FIND_WORD: f32 = FIND_IN + FIND_SIGN + 8.0;
/// How warm the night light is: a box as in a card, over the keys.
const WARM_H: f32 = slider::CARD.h;
/// What a finger switches: the network, Bluetooth, the night light, and light or dark pages.
pub const SWITCHES: [&str; 4] = ["wifi", "blue", "night", "dark"];
pub const NIGHT: usize = 2;
pub const DARK: usize = 3;

/// Where everything stands: from where on, how wide, how large a key is, and how far down each group begins.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plan {
    pub x: f32,
    pub w: f32,
    key: f32,
    pub find: f32,
    pub switches: f32,
    pub lines: f32,
    pub tiles: f32,
}
/// As wide as the glass: 26 in from its sides. The search and the keys are one group (20 between them), light and sound another (their signs 16 apart), what lies there the third: 30 and 32 between those, twice as
/// much as within. (12, 18 and 16 before: "a bit more padding and spacing", 27 December.)
const WIDE: Plan = Plan { x: 26.0, w: 308.0, key: 56.0, find: 46.0, switches: 110.0, lines: 188.0, tiles: 292.0 };
/// In the slim one: 16 in from its.
const SLIM: Plan = Plan { x: 47.0, w: 266.0, ..WIDE };
/// Where in a row its line begins, and how long it is; the row given by where it begins and how wide it is.
pub fn line_in((x, w): (f32, f32)) -> (f32, f32) {
    (x + LINE_X, w - LINE_X - FIGURE)
}
/// Where everything stands in what is pulled down.
pub fn plan(slim: bool) -> &'static Plan {
    if slim { &SLIM } else { &WIDE }
}

impl Plan {
    /// How far down the keys and `tiles` of what goes on reach (one that closes up is only a part of one): under that is only her ring.
    pub fn base(&self, tiles: f32) -> f32 {
        let (none, one, n) = (self.row(1) + SIGN / 2.0, self.tiles + TILE_H, tiles.clamp(0.0, TILES as f32));
        if n < 1.0 { none + (one - none) * n } else { one + (n - 1.0) * PITCH }
    }
    pub fn switch_x(&self, i: usize) -> f32 {
        self.x + i as f32 * (self.w - self.key) / (SWITCHES.len() - 1) as f32
    }
    /// Where a line begins, and how long it is.
    pub fn line(&self) -> (f32, f32) {
        line_in((self.x, self.w))
    }
    /// The middle of the row of the light (0) or the sound.
    pub fn row(&self, i: usize) -> f32 {
        self.lines + (i as f32 + 0.5) * ROW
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

/// What of it moves by itself, and what must be drawn again.
pub struct Panel {
    /// All of it must be drawn again.
    pub stale: bool,
    pub drawn: bool,
    lit: [Motion; SWITCHES.len()],
    /// Her ring; and by how much its clock is ahead of the edge's own (`ring::clock`: the ring on her page goes by the same).
    pub ring: ring::Ring,
    pub ahead: f64,
    /// The night light's key on its way to a slider.
    pub warm: (Motion, Motion),
    n: u64,
}
impl Default for Panel {
    fn default() -> Self {
        let still = || Motion::at(0.0);
        Panel { stale: false, drawn: false, lit: [still(); SWITCHES.len()], ring: ring::Ring::new(ring::TALK_POINTS), ahead: 0.0, warm: (still(), still()), n: 0 }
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
    pub fn light(&mut self, on: [bool; SWITCHES.len()]) {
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
        self.ring.advance_to(t + self.ahead);
        for (m, by) in [(&mut self.warm.0, &GOES), (&mut self.warm.1, &GROWS)] {
            if m.moving() {
                m.step(dt, by, 0.002);
            }
        }
    }
    pub fn moving(&self) -> bool {
        self.lit.iter().any(Motion::moving) || self.warm.0.moving() || self.warm.1.moving()
    }
}

/// Which switches are on, as the phone is.
pub fn switched(e: &Edge) -> [bool; SWITCHES.len()] {
    [!e.facts.wifi.is_empty() || e.facts.wifi_busy, e.facts.bluetooth, e.facts.night, e.facts.dark]
}
/// Where the slider for the night light is, and how wide it has grown: out of the key that was held.
pub fn warm_at(e: &Edge) -> Option<(f32, f32, f32)> {
    let (place, size) = (e.panel.warm.0.value.clamp(0.0, 1.0), e.panel.warm.1.value.clamp(0.0, 1.0));
    let p = e.plan();
    (size > 0.001 || e.panel.warm.1.target > 0.0).then(|| {
        let w = WARM_H + (p.w - WARM_H) * size;
        let from = p.switch_x(NIGHT) + p.key / 2.0;
        let middle = from + (p.x + p.w / 2.0 - from) * place;
        // (its place goes ahead: it must not leave the black by it)
        ((middle - w / 2.0).clamp(p.x - 5.0, p.x + p.w + 5.0 - w), p.switches + (p.key - WARM_H) / 2.0, w)
    })
}

/// A tile's own key: its word, or a pause.
fn tile_key(s: &Stands) -> Option<(&str, bool)> {
    let Stands::Said(s) = s else { return None };
    match &s.what {
        What::Note { key, light, .. } if !key.is_empty() => Some((key, *light)),
        What::Timer { .. } => Some(("Stop", false)),
        What::Music { playing, .. } => Some((if *playing { "pause" } else { "play" }, false)),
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
    if y > p.find - 6.0 && y < p.find + FIND_H + 5.0 && (p.x - 6.0..=p.x + p.w + 6.0).contains(&x) {
        return Some(Hit::Find);
    }
    if y > p.switches - 7.0 && y < p.switches + p.key + 7.0 {
        if warm_at(e).is_some() {
            return Some(Hit::Slide(2));
        }
        return (0..SWITCHES.len()).find(|&i| (x - p.switch_x(i) - p.key / 2.0).abs() <= p.key / 2.0 + 3.5).map(Hit::Switch);
    }
    if !(p.x - 8.0..=p.x + p.w + 8.0).contains(&x) {
        return None;
    }
    // (each of the two has all there is up to its neighbours: a finger needs 52)
    if y > p.switches + p.key + 7.0 && y < p.tiles - 8.0 {
        return Some(Hit::Slide(usize::from(y > (p.row(0) + p.row(1)) / 2.0)));
    }
    // (each where it is by now)
    let (tile, ..) = e.lying().find(|(_, at, there)| *there && *at < TILES as f32 * PITCH - 1.0 && (*at..at + PITCH).contains(&(y - p.tiles)))?;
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
    for (i, s) in [&e.bright, &e.volume].into_iter().enumerate() {
        if s.changed() || i == 1 && e.silences() {
            add(p.x - 8.0, p.row(i) - ROW / 2.0, p.w + 16.0, ROW);
        }
    }
    let mut switches = e.panel.lit.iter().any(Motion::moving) || warm_at(e).is_some() || e.panel.warm.1.moving();
    for h in e.pressed() {
        match h {
            Hit::Tile(_) | Hit::TileKey(_) => add(p.x - 14.0, p.tiles - 4.0, p.w + 28.0, TILES as f32 * PITCH + 8.0),
            Hit::Switch(_) => switches = true,
            Hit::Find => add(p.x - 4.0, p.find - 4.0, p.w + 8.0, FIND_H + 8.0),
            _ => {}
        }
    }
    if switches {
        add(p.x - 14.0, p.switches - 9.0, p.w + 28.0, p.key + 18.0);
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
    if within(p.find, FIND_H) {
        find(cv, f, t, e);
    }
    if within(p.switches, p.key) {
        switches(cv, f, t, e);
    }
    for (i, (what, s)) in [(("sun", 1.0), &e.bright), (("mute", e.silent()), &e.volume)].into_iter().enumerate() {
        if within(p.row(i) - ROW / 2.0, ROW) {
            line(cv, f, t, (p.x, p.w), p.row(i), what, s);
        }
    }
    for (tl, y, there) in e.lying() {
        // (one more than there is room for gets clear as it comes up into the last place)
        let seen = tl.comes.value.clamp(0.0, 1.0) * (TILES as f32 - y / PITCH).clamp(0.0, 1.0);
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

/// The search: touched, Home's own opens, whose field stands where this one does.
fn find(cv: &mut Canvas, f: &Typography, t: &Tones, e: &Edge) {
    let (p, k) = (e.plan(), e.touch_of(Hit::Find));
    let (x, y, w, h) = k.rect(p.x, p.find, p.w, FIND_H);
    cv.round_rect(fp::bounds(x, y, w, h), h / 2.0 * SCALE, violet::mix(t.tile, t.key, k.tone));
    icon(cv, "search", p.x + FIND_IN, p.find + 12.0, FIND_SIGN, 1.8, dark::WORDS);
    words(cv, f, T15, "Search", p.x + FIND_WORD, p.find + 12.0, p.w - FIND_WORD - FIND_H / 2.0, t.soft);
}

/// Light or sound: its sign (and how much of what can come to that is there: signs.rs), a line that is thick while a finger has it, and how much it is. The row is `w` wide from `left` on, `mid` its middle. Pulled past an
/// end the line gives, and what stands there goes along.
pub fn line(cv: &mut Canvas, f: &Typography, t: &Tones, (x, w): (f32, f32), mid: f32, (what, full): (&str, f32), s: &Slider) {
    let (v, held, [left, right]) = (s.shown(), s.thick(), s.beside());
    let end = x + w;
    // (what is seen of the larger of the two signs begins where the keys and the boxes do: 2 in from its field)
    signs::draw(cv, what, x - 2.0 + left, mid - SIGN / 2.0, SIGN, 1.8, dark::WORDS, full);
    // (the volume has a card of its own too, where its line is shorter, and it is told how loud it is there while this is not pulled down: it is always as long as its place)
    let (x, long) = line_in((x, w));
    let mut s = s.clone();
    s.stands(slider::LINE, long);
    let tones = slider::Tones { empty: dark::KEY, full: WHITE, ink: WHITE, soft: t.soft, on: BLACK, grip: WHITE };
    s.draw(cv, f, x, mid - slider::LINE.h / 2.0, &tones, slider::Head::Nothing, "");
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

fn switches(cv: &mut Canvas, f: &Typography, t: &Tones, e: &Edge) {
    let p = e.plan();
    let warm = warm_at(e);
    // (while the light's slider is there the others step back)
    let there = 1.0 - (e.panel.warm.1.value * 2.4).clamp(0.0, 1.0);
    for (i, what) in SWITCHES.into_iter().enumerate() {
        if i == NIGHT && warm.is_some() || there <= 0.01 {
            continue;
        }
        let (lit, k) = (e.panel.lit[i].value.clamp(0.0, 1.0), e.touch_of(Hit::Switch(i)));
        let (cx, cy, r) = k.circle(p.switch_x(i) + p.key / 2.0, p.switches + p.key / 2.0, p.key / 2.0);
        let ground = violet::mix(violet::mix(t.empty, dark::DOWN, k.tone), violet::mix(WHITE, dark::WHITE_DOWN, k.tone), lit);
        let ink = violet::mix(dark::WORDS, BLACK, lit);
        let side = 26.0 * k.scale(p.key, p.key);
        cv.circle(cx * SCALE, cy * SCALE, r * SCALE, violet::mix(BLACK, ground, there));
        signs::draw(cv, what, cx - side / 2.0, cy - side / 2.0, side, 1.9, violet::mix(BLACK, ink, there), lit);
    }
    if let Some((x, y, _)) = warm {
        let k = ((e.panel.warm.1.value - 0.5) / 0.4).clamp(0.0, 1.0);
        warm_slider(cv, f, t, x, y, &e.warm, k);
    }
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
        What::Note { title, line, .. } | What::Music { title, line, .. } | What::Ask { title, line, .. } => {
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
