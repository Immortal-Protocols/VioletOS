//! Community (HANDOFF rounds 25 and 27, "Community"; os/apps/community.js at a445383): the
//! people who build the system, on the Earth.
//!
//!   the figure     how many contributors there are (`readout-xl`), and under it in fine print
//!                  with a lamp "contributors · N at work now"
//!   the globe      the Earth at night (globe.rs): a ball in the strong tone as wide as the
//!                  boxes, land in rows of dots lit from one side, a point of light for each
//!                  contributor with a place, in the accent with a glow while they are at work.
//!                  It turns by itself, and under the finger; let go, it keeps the hand's speed
//!                  and falls back to its own
//!   the line       under the globe, who it was last: name, place, state, their number; a touch
//!                  on a point makes it about them
//!   the deck       one key, Contributors (a list of everyone, the most contributions first);
//!                  the agent's key is gone (round 27)
//!
//! The list's page comes from the right and goes back on the one movement of round 27
//! (`spring::Glide`); its window is cut by its round corners and nothing else.
//!
//! The people are the project's own (people.rs: a snapshot of its log, built in).
mod globe;
mod people;

use std::sync::mpsc::RecvTimeoutError;
use std::time::Instant;

use globe::{Ball, Mark, Turn};
use people::Person;
use violet::{
    device,
    faceplate::{
        self as fp,
        interactions::push,
        parts::{self, Tone},
        scroll::Scroller,
        spring::{self as springs, Glide},
        tokens::{device::HANDSET, gesture, layout, press, size, space},
        Style, Typography,
    },
    Canvas, Color, Screen,
};

const W: f32 = parts::W;
const H: f32 = parts::H;
/// The finger turns the globe once it has moved this far (`drag(…, { slop: 3 })`).
const GLOBE_SLOP: f32 = 3.0;
/// How many of the finger's last samples are kept for its speed.
const TRAIL: usize = 16;
/// The globe's turning is sampled no more often than this (s) for the hand's speed, and a
/// hand still for longer than this (s) before it lifts throws nothing (`onMove`, `onEnd`).
const SPIN_SAMPLE: f32 = 0.004;
const SPIN_STILL: f32 = 0.09;

// ---------------------------------------------------------------- where things stand

/// The figure stands where the head ends (the title alone: 16 under it).
fn figure_top() -> f32 {
    parts::head_foot(false, 0.0)
}

/// The fine print with its lamp, 4 under the figure.
fn now_top() -> f32 {
    figure_top() + fp::t().readout_xl.line + space::S4
}

/// The deck at the foot: one large key high.
fn deck_top() -> f32 {
    H - HANDSET.safe_bottom - fp::look().key
}

/// The line under the globe: a large control high, a seam over the deck.
fn line_top() -> f32 {
    deck_top() - layout::SEAM - fp::look().control_lg
}

/// The globe's room: as wide as the boxes, everything between the fine print and the line, a
/// seam from each.
fn globe_room() -> (f32, f32, f32, f32) {
    let top = now_top() + fp::t().fine.line + layout::SEAM;
    (layout::MARGIN, top, parts::FULL, line_top() - layout::SEAM - top)
}

fn ball() -> Ball {
    let (x, y, w, h) = globe_room();
    Ball::in_room(x, y, w, h)
}

/// The one key at the foot, as wide as the boxes.
fn contributors_key() -> (f32, f32, f32, f32) {
    (layout::MARGIN, deck_top(), parts::FULL, fp::look().key)
}

/// The list's page: the back key, the title 16 under it, what scrolls 16 under the title.
fn page_title_top() -> f32 {
    parts::BACK.1 + parts::BACK.2 + layout::STACK_MD
}

fn window() -> (f32, f32) {
    (page_title_top() + fp::t().readout_md.line + layout::STACK_MD, H - HANDSET.safe_bottom)
}

fn row_h() -> f32 {
    fp::look().control_lg
}

/// How far the list scrolls at most, for `count` people.
fn most_scroll(f: &Typography, count: usize) -> f32 {
    let (top, foot) = window();
    let content = parts::group_label_height(f, "0 people", parts::FULL) + count as f32 * (row_h() + layout::SEAM) - layout::SEAM + space::S24;
    (content - (foot - top)).max(0.0)
}

fn inside((x, y, w, h): (f32, f32, f32, f32), px: f32, py: f32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

/// Data (the numbers) set with the tracking the screen's text gives it, as the reference does.
fn data_style() -> Style {
    let (data, label) = (fp::t().data, fp::t().label);
    Style { tracking_em: label.tracking_em * label.size / data.size, ..data }
}

// ---------------------------------------------------------------- the application

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Globe,
    Contributors,
    Back,
    /// The strip at the list page's left edge: it draws the page back (os/pane.js, the grip).
    Grip,
    List,
    None,
}

#[derive(Clone, Copy, Debug)]
struct Down {
    target: Target,
    /// Where the finger came down; once a drag has begun, where it began with the slop taken
    /// off (`drag` of src/motion/gesture.js: the part does not jump when the drag is seen).
    x: f32,
    y: f32,
    /// How the globe stood when its drag began.
    turn: Turn,
    moved: bool,
    /// The finger's last samples across (x, µs), the newest at `next - 1`, for the grip's speed.
    trail: [(f32, u64); TRAIL],
    next: usize,
    /// The globe's turning under the finger: the yaw and the time (µs) of the last sample,
    /// and the speed (rad a second), each new sample weighing half.
    spun: (f32, u64, f32),
}

impl Down {
    fn at(target: Target, x: f32, y: f32, turn: Turn, t_us: u64) -> Self {
        Down { target, x, y, turn, moved: false, trail: [(x, t_us); TRAIL], next: 1, spun: (turn.yaw, t_us, 0.0) }
    }

    /// The globe stands turned to `yaw` at `t_us`: the hand's speed is read again.
    fn spin(&mut self, yaw: f32, t_us: u64) {
        let (was, at, speed) = self.spun;
        let dt = t_us.saturating_sub(at) as f32 / 1e6;
        if dt > SPIN_SAMPLE {
            self.spun = (yaw, t_us, speed * 0.5 + (yaw - was) / dt * 0.5);
        }
    }

    /// The speed the globe keeps when the finger lifts at `t_us`: the hand's, at most
    /// `THROWN_MOST`, or its own if the hand had stopped.
    fn thrown(&self, t_us: u64) -> f32 {
        let (_, at, speed) = self.spun;
        if (t_us.saturating_sub(at) as f32 / 1e6) < SPIN_STILL {
            speed.clamp(-globe::THROWN_MOST, globe::THROWN_MOST)
        } else {
            globe::SPIN
        }
    }

    /// A new sample of the finger across.
    fn sample(&mut self, x: f32, t_us: u64) {
        self.trail[self.next % TRAIL] = (x, t_us);
        self.next += 1;
    }

    /// The speed across (px a second) when the finger lifts at `x` at `t_us`: from the oldest
    /// sample within the gesture's velocity window; none if the finger had stopped before it.
    fn speed(&self, x: f32, t_us: u64) -> f32 {
        let window = (gesture::VELOCITY_WINDOW * 1000.0) as u64;
        let oldest = (0..self.next.min(TRAIL))
            .map(|k| self.trail[(self.next - 1 - k) % TRAIL])
            .take_while(|&(_, t)| t_us.saturating_sub(t) <= window)
            .last();
        match oldest {
            Some((x0, t0)) if t_us > t0 => (x - x0) / ((t_us - t0) as f32 / 1e6),
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Globe,
    List,
}

/// What the words on the globe's screen say now: when any of it changes, all is drawn again.
#[derive(Clone, Debug, PartialEq, Default)]
struct Words {
    now: String,
    who: String,
    what: String,
    number: String,
    lit: bool,
}

struct Community {
    people: Vec<Person>,
    /// The contributors who have a place, as marks on the globe, and whose each is.
    marks: Vec<Mark>,
    owner: Vec<usize>,
    turn: Turn,
    /// How fast the globe turns by itself now (rad a second): its own, or a hand's falling
    /// back to it.
    speed: f32,
    /// Whether the marks have been told once who is at work (a flare is for someone who
    /// begins while the application is open, not for all who were at work when it opened).
    primed: bool,
    /// The person whose dot was touched.
    chosen: Option<usize>,
    page: Page,
    scroll: Scroller,
    down: Option<Down>,
    pressed: Target,
    /// The globe's own time, in seconds since it opened, and when it last moved on.
    t: f32,
    ticked: Instant,
    /// For the pictures of the reference's scenes: the clock held at one moment.
    held: Option<f32>,
}

impl Community {
    fn new(people: Vec<Person>, held: Option<f32>) -> Self {
        let mut marks = Vec::new();
        let mut owner = Vec::new();
        for (i, p) in people.iter().enumerate() {
            if let Some(place) = &p.place {
                marks.push(Mark { at: globe::unit(place.lat.to_radians(), place.lon.to_radians()), on: false, id: i, began: None });
                owner.push(i);
            }
        }
        let mut turn = Turn::default();
        if let Some(t) = held {
            turn.yaw += globe::SPIN * t;
        }
        Self { people, marks, owner, turn, speed: globe::SPIN, primed: false, chosen: None, page: Page::Globe, scroll: Scroller::new(1.0, 0.0), down: None, pressed: Target::None, t: held.unwrap_or(0.0), ticked: Instant::now(), held }
    }

    fn at_work(&self, now: i64) -> usize {
        self.people.iter().filter(|p| p.on(now)).count()
    }

    fn words(&self, now: i64) -> Words {
        let shown = self.chosen.or_else(|| people::latest(&self.people));
        let now_line = format!("contributors · {} at work now", self.at_work(now));
        match shown.map(|i| &self.people[i]) {
            Some(p) => Words { now: now_line, who: p.name.clone(), what: people::fine(p, now, true), number: people::grouped(p.n as u64), lit: p.on(now) },
            None => Words { now: now_line, who: "Touch a dot".into(), what: "to see who works there".into(), number: String::new(), lit: false },
        }
    }

    /// The globe moves on: it turns by itself unless a finger holds it, at the speed a hand
    /// left it falling back to its own.
    fn tick(&mut self, now_unix: i64) {
        let now = Instant::now();
        let dt = now.duration_since(self.ticked).as_secs_f32().min(0.05);
        self.ticked = now;
        if self.held.is_none() {
            self.t += dt;
            // a finger resting on the globe does not hold it; one that turns it does
            if !self.down.is_some_and(|d| d.target == Target::Globe && d.moved) {
                self.speed = globe::fall_back(self.speed, dt);
                self.turn.yaw += self.speed * dt;
            }
        }
        for m in &mut self.marks {
            let on = self.people[m.id].on(now_unix);
            if on && !m.on && self.primed {
                // someone begins: their glow flares once
                m.began = Some(self.t);
            }
            m.on = on;
        }
        self.primed = true;
    }

    /// The globe needs frames: it is shown and its clock runs.
    fn turning(&self) -> bool {
        self.page == Page::Globe && self.held.is_none()
    }

    fn hit(&self, x: f32, y: f32) -> Target {
        match self.page {
            Page::Globe if inside(contributors_key(), x, y) => Target::Contributors,
            Page::Globe if inside(globe_room(), x, y) => Target::Globe,
            Page::Globe => Target::None,
            Page::List if parts::back_hit(x, y) => Target::Back,
            Page::List if x < space::S20 => Target::Grip,
            Page::List if y >= window().0 => Target::List,
            Page::List => Target::None,
        }
    }

    /// A touch on the globe that did not turn it: the nearest dot within reach, or none.
    fn choose(&mut self, x: f32, y: f32) {
        self.chosen = globe::hit(ball(), self.turn, &self.marks, x, y).map(|m| self.owner[m]);
    }

    /// The finger on the globe is at (x, y): past the slop the drag begins from how the globe
    /// stands then, the slop taken off, and the globe turns with the finger. Whether it turned.
    fn drag_globe(&mut self, down: &mut Down, x: f32, y: f32) -> bool {
        if !down.moved {
            let (mx, my) = (x - down.x, y - down.y);
            if mx.hypot(my) < GLOBE_SLOP {
                return false;
            }
            down.moved = true;
            down.x += mx.signum() * mx.abs().min(GLOBE_SLOP);
            down.y += my.signum() * my.abs().min(GLOBE_SLOP);
            down.turn = self.turn;
        }
        self.turn = Turn::dragged(down.turn, x - down.x, y - down.y, ball().r);
        true
    }

    // ---------------------------------------------------------------- drawing

    fn draw_globe(&self, cv: &mut Canvas) {
        let (x, y, w, h) = globe_room();
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(x, y, w, h)));
        // nothing is drawn beyond the ball: the room round it is the ground
        cv.fill(cv.clip(), fp::g().chassis);
        let chosen = self.chosen.and_then(|p| self.owner.iter().position(|&o| o == p));
        globe::draw(cv, ball(), self.turn, &self.marks, chosen, self.t);
        cv.set_clip(clip);
    }

    fn draw_main(&self, cv: &mut Canvas, f: &Typography, words: &Words) {
        let (g, bx, t) = (fp::g(), fp::b(), fp::t());
        parts::ground(cv);
        parts::title(cv, f, "Community", false);
        f.label(cv, t.readout_xl, &people::grouped(self.people.len() as u64), layout::INSET, figure_top(), g.ink_1);
        let fine_top = now_top();
        parts::lamp(cv, layout::INSET + size::LAMP_MD / 2.0, fine_top + t.fine.line / 2.0, size::LAMP_MD, bx.accent);
        f.label(cv, t.fine, &words.now, layout::INSET + size::LAMP_MD + space::S8, fine_top, g.ink_2);
        self.draw_globe(cv);
        // the line: who it was last, or who was touched
        let (lx, ly, lw, lh) = (layout::MARGIN, line_top(), parts::FULL, fp::look().control_lg);
        fp::plate(cv, fp::bounds(lx, ly, lw, lh), bx.key);
        let lamp_x = lx + layout::PAD_LG;
        parts::lamp(cv, lamp_x + size::LAMP_MD / 2.0, ly + lh / 2.0, size::LAMP_MD, if words.lit { bx.accent } else { bx.lamp_off });
        let text_x = lamp_x + size::LAMP_MD + space::S12;
        let right = lx + lw - layout::PAD_LG;
        let number_w = if words.number.is_empty() { 0.0 } else { f.width(data_style(), &words.number) + space::S12 };
        if !words.number.is_empty() {
            f.label_end(cv, data_style(), &words.number, right, ly + (lh - data_style().line) / 2.0, bx.ink_2);
        }
        let room = right - number_w - text_x;
        let block = t.label.line + t.fine.line;
        parts::clip(cv, f, t.label, &words.who, text_x, ly + (lh - block) / 2.0, room, bx.ink_1);
        parts::clip(cv, f, t.fine, &words.what, text_x, ly + (lh - block) / 2.0 + t.label.line, room, bx.ink_2);
        // the deck: one key
        parts::large_key(cv, f, contributors_key(), "Contributors", "people", Tone::Strong, self.pressed == Target::Contributors);
        fp::home_indicator(cv);
    }

    fn draw_list(&self, cv: &mut Canvas, f: &Typography, now: i64) {
        let (g, bx, t) = (fp::g(), fp::b(), fp::t());
        parts::ground(cv);
        parts::back(cv, self.pressed == Target::Back);
        f.label(cv, t.readout_md, "Contributors", layout::INSET, page_title_top(), g.ink_1);
        let (top, foot) = window();
        let scroll = self.scroll.offset();
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(0.0, top, W, foot - top)));
        let total: u64 = self.people.iter().map(|p| p.n as u64).sum();
        let cap = format!("{} people · {} contributions", self.people.len(), people::grouped(total));
        let mut y = parts::group_label(cv, f, &cap, layout::MARGIN, top - scroll, parts::FULL);
        let (h, x, w) = (row_h(), layout::MARGIN, parts::FULL);
        let data = data_style();
        for (place, &i) in people::ranked(&self.people).iter().enumerate() {
            if y > foot {
                break;
            }
            if y + h >= top {
                let p = &self.people[i];
                fp::plate(cv, fp::bounds(x, y, w, h), bx.key);
                // the place in the list, in the middle of its column of 24
                let col = x + layout::PAD;
                f.label_mid(cv, data, &(place + 1).to_string(), col, col + space::S24, y + (h - data.line) / 2.0, bx.ink_3);
                let lamp_x = x + w - layout::PAD_LG - size::LAMP_MD;
                parts::lamp(cv, lamp_x + size::LAMP_MD / 2.0, y + h / 2.0, size::LAMP_MD, if p.on(now) { bx.accent } else { bx.lamp_off });
                let number = people::grouped(p.n as u64);
                let number_right = lamp_x - space::S12;
                f.label_end(cv, data, &number, number_right, y + (h - data.line) / 2.0, bx.ink_2);
                let text_x = col + space::S24 + space::S12;
                let room = number_right - f.width(data, &number) - space::S12 - text_x;
                let what = people::fine(p, now, false);
                let block = t.label.line + if what.is_empty() { 0.0 } else { t.fine.line };
                parts::clip(cv, f, t.label, &p.name, text_x, y + (h - block) / 2.0, room, bx.ink_1);
                if !what.is_empty() {
                    parts::clip(cv, f, t.fine, &what, text_x, y + (h - block) / 2.0 + t.label.line, room, bx.ink_2);
                }
            }
            y += h + layout::SEAM;
        }
        cv.set_clip(clip);
        // the window is cut by its round corners and nothing else (round 27: no blurred edge)
        parts::round_window(cv, 0.0, top, W, foot - top);
        fp::home_indicator(cv);
    }

    fn draw_page(&self, cv: &mut Canvas, f: &Typography, words: &Words, now: i64) {
        match self.page {
            Page::Globe => self.draw_main(cv, f, words),
            Page::List => self.draw_list(cv, f, now),
        }
    }
}

/// A page from the right over what lies under it (os/pane.js): `offset` is how far the page
/// still is from its place, in device pixels; what lies under gives way by
/// `interactions.push.under` of its travel.
fn slide(cv: &mut Canvas, under: &[Color], page: &[Color], offset: i32) {
    let w = cv.w;
    let h = cv.px.len() / w;
    let off = offset.clamp(0, w as i32) as usize;
    let give = ((w - off) as f32 * push::UNDER).round() as usize;
    for y in 0..h {
        let row = y * w;
        cv.px[row..row + off].copy_from_slice(&under[row + give..row + give + off]);
        cv.px[row + off..row + w].copy_from_slice(&page[row..row + w - off]);
    }
}

/// For the pictures of the reference's scenes on the Mac: the globe's clock held at one moment
/// (`COMMUNITY_SCENE_MS`), so that the same picture is drawn every time and nothing moves.
#[cfg(target_os = "macos")]
fn held_seconds() -> Option<f32> {
    std::env::var("COMMUNITY_SCENE_MS").ok().and_then(|v| v.parse::<f32>().ok()).map(|ms| ms / 1000.0)
}

#[cfg(not(target_os = "macos"))]
fn held_seconds() -> Option<f32> {
    None
}

/// A page on its way: how far the list page still is from its place (device px), on the one
/// movement of round 27, a picture of the globe's screen and one of the list, and whether a
/// finger holds it (drawing it back from the left edge).
struct Sliding {
    pos: Glide,
    under: Vec<Color>,
    page: Vec<Color>,
    held: bool,
}

impl Sliding {
    fn new(pos: Glide, under: Vec<Color>, page: Vec<Color>) -> Self {
        Sliding { pos, under, page, held: false }
    }

    /// The page arrives from the right (opening) …
    fn opening(under: Vec<Color>, page: Vec<Color>, now: Instant) -> Self {
        let mut pos = Glide::at(violet::W as f32);
        pos.to(0.0, true, 0.0, now);
        Sliding::new(pos, under, page)
    }

    /// … and goes back to the right, what lies under coming out from under it (closing).
    fn closing(under: Vec<Color>, page: Vec<Color>, now: Instant) -> Self {
        let mut pos = Glide::at(0.0);
        pos.to(violet::W as f32, false, 0.0, now);
        Sliding::new(pos, under, page)
    }
}

/// The pictures for a page on its way: the globe's screen under, the list over it.
fn pictures(app: &Community, fonts: &Typography, now: i64) -> (Vec<Color>, Vec<Color>) {
    let mut under = Canvas::new(violet::W, violet::H);
    app.draw_main(&mut under, fonts, &app.words(now));
    let mut page = Canvas::new(violet::W, violet::H);
    app.draw_list(&mut page, fonts, now);
    (under.px.to_vec(), page.px.to_vec())
}

/// The list page let go where it is (device px from its place) with the finger's speed `v`
/// (logical px a second): it leaves if where its momentum points is past half the screen
/// (os/pane.js), closing; else it goes back to its place, opening. Either way on the glide,
/// shortened by a hand faster than the curve begins. Whether it leaves.
fn let_go(s: &mut Sliding, v: f32, now: Instant) -> bool {
    let w = violet::W as f32;
    let v = v * fp::SCALE;
    let gone = s.pos.value + springs::project(v, gesture::DECELERATION_FAST) > w * push::DISMISS;
    s.held = false;
    s.pos.to(if gone { w } else { 0.0 }, !gone, v, now);
    gone
}

/// What the loop keeps besides the application: in front or not, whether everything is to be
/// drawn again, a page on its way.
struct Shell {
    active: bool,
    dirty: bool,
    sliding: Option<Sliding>,
}

/// One event from the system or the finger.
fn handle(app: &mut Community, shell: &mut Shell, event: &violet::Event, fonts: &Typography, now: i64) {
    if event.kind == device::LIFECYCLE {
        if event.focus_gained() {
            shell.active = true;
            fp::refresh();
            app.ticked = Instant::now();
            shell.dirty = true;
        } else if event.value == device::FOCUS_LOST {
            shell.active = false;
        }
        app.down = None;
        app.pressed = Target::None;
        // a page the finger was drawing back is let go where it is
        if let Some(s) = shell.sliding.as_mut().filter(|s| s.held) {
            if let_go(s, 0.0, Instant::now()) {
                app.page = Page::Globe;
            }
        }
        return;
    }
    // a page on its way takes no touch, except the finger that is drawing it back
    let held = shell.sliding.as_ref().is_some_and(|s| s.held);
    if !shell.active || (shell.sliding.is_some() && !held) || (held && event.kind == device::TOUCH_DOWN) {
        return;
    }
    let (x, y) = (event.x as f32 / fp::SCALE, event.y as f32 / fp::SCALE);
    let stamp = fp::scroll::stamp(event.t_us, Instant::now());
    match event.kind {
        device::TOUCH_DOWN => {
            let target = app.hit(x, y);
            app.pressed = if matches!(target, Target::Contributors | Target::Back) { target } else { Target::None };
            if target == Target::List {
                let (top, foot) = window();
                app.scroll.resize(foot - top, most_scroll(fonts, app.people.len()));
                app.scroll.down(y, stamp, Instant::now());
            }
            app.down = Some(Down::at(target, x, y, app.turn, stamp));
            shell.dirty |= app.pressed != Target::None;
        }
        device::TOUCH_MOVE => {
            let Some(mut down) = app.down else { return };
            let (dx, dy) = (x - down.x, y - down.y);
            match down.target {
                Target::Globe => {
                    // the globe turns with the finger
                    if app.drag_globe(&mut down, x, y) {
                        down.spin(app.turn.yaw, stamp);
                        shell.dirty |= app.held.is_some();
                    }
                }
                Target::Grip => {
                    // the page follows the finger to the right; to the left of its place it resists
                    if !down.moved {
                        if dx.hypot(dy) <= gesture::SLOP {
                            down.sample(x, stamp);
                            app.down = Some(down);
                            return;
                        }
                        if dy.abs() > dx.abs() {
                            // mostly downward or upward: not a drag back
                            app.down = None;
                            return;
                        }
                        down.moved = true;
                        down.x += dx.signum() * dx.abs().min(gesture::SLOP);
                        let (under, page) = pictures(app, fonts, now);
                        shell.sliding = Some(Sliding { held: true, ..Sliding::new(Glide::at(0.0), under, page) });
                    }
                    down.sample(x, stamp);
                    if let Some(s) = shell.sliding.as_mut() {
                        let to = (x - down.x) * fp::SCALE;
                        s.pos.set(if to < 0.0 { springs::rubberband(to, violet::W as f32) } else { to });
                    }
                    shell.dirty = true;
                }
                Target::List => {
                    if down.moved || dy.abs() > gesture::SLOP {
                        down.moved = true;
                        app.scroll.moved(y, stamp);
                        shell.dirty = true;
                    } else {
                        app.scroll.sample(y, stamp);
                    }
                }
                _ => {
                    if app.pressed != Target::None && dx.hypot(dy) > press::CANCEL_DISTANCE {
                        app.pressed = Target::None;
                        shell.dirty = true;
                    }
                }
            }
            app.down = Some(down);
        }
        device::TOUCH_UP => {
            let Some(down) = app.down.take() else { return };
            let pressed = std::mem::replace(&mut app.pressed, Target::None);
            match down.target {
                Target::Globe if !down.moved => app.choose(x, y),
                // let go, the globe keeps the hand's speed and falls back to its own
                Target::Globe => app.speed = down.thrown(stamp),
                Target::Grip if down.moved => {
                    if let Some(s) = shell.sliding.as_mut() {
                        if let_go(s, down.speed(x, stamp), Instant::now()) {
                            app.page = Page::Globe;
                        }
                    }
                }
                Target::List => app.scroll.up(stamp, Instant::now()),
                Target::Contributors if pressed == Target::Contributors => {
                    // the list arrives from the right
                    app.scroll.set(0.0);
                    app.page = Page::List;
                    let (under, page) = pictures(app, fonts, now);
                    shell.sliding = Some(Sliding::opening(under, page, Instant::now()));
                }
                Target::Back if pressed == Target::Back => {
                    // and goes back to the right, the globe coming out from under it
                    let (under, page) = pictures(app, fonts, now);
                    app.page = Page::Globe;
                    shell.sliding = Some(Sliding::closing(under, page, Instant::now()));
                }
                _ => {}
            }
            shell.dirty = true;
        }
        _ => {}
    }
}

fn main() {
    let mut screen = Screen::open().expect("display");
    let events = violet::events().expect("input");
    let fonts = Typography::load();
    let mut cv = screen.canvas();
    let mut app = Community::new(people::snapshot(), held_seconds());
    let mut shell = Shell { active: true, dirty: true, sliding: None };
    let mut shown = Words::default();
    // the words are set again only when what they say can have changed: another second, or
    // another dot touched (they are not made for every frame)
    let mut words = Words::default();
    let mut said: Option<(i64, Option<usize>)> = None;
    // the land is worked out once, before the first frame
    let _ = globe::land();
    println!("community: ready");
    loop {
        let now = violet::time::now_utc();
        let began = Instant::now();
        if shell.active {
            app.tick(now);
            if said != Some((now, app.chosen)) {
                words = app.words(now);
                said = Some((now, app.chosen));
            }
            if let Some(s) = shell.sliding.as_mut() {
                // a page on its way: on its glide, or where the finger holds it
                if !s.held || shell.dirty {
                    if !s.held {
                        s.pos.advance(Instant::now());
                    }
                    slide(&mut cv, &s.under, &s.page, s.pos.value.round() as i32);
                    screen.show_all(&cv);
                    shell.dirty = false;
                }
                if !s.held && !s.pos.moving() {
                    shell.sliding = None;
                    shell.dirty = true;
                }
            } else if shell.dirty || (app.page == Page::Globe && words != shown) {
                app.draw_page(&mut cv, &fonts, &words, now);
                screen.show_all(&cv);
                shown = words.clone();
                shell.dirty = false;
            } else if app.turning() {
                // the globe alone moves: only its room is drawn and shown
                app.draw_globe(&mut cv);
                let (x, y, w, h) = globe_room();
                screen.show(&cv, fp::bounds(x, y, w, h));
            } else if app.scroll.moving() {
                app.scroll.step(Instant::now());
                app.draw_list(&mut cv, &fonts, now);
                screen.show_all(&cv);
            }
        }
        let moving = shell.active && (app.turning() || shell.sliding.as_ref().is_some_and(|s| !s.held) || app.scroll.moving());
        let event = if moving {
            // one frame a period of the panel: the shared rhythm, and never sooner than a period
            // after this frame began (where nothing paces the frames, as on the Mac host)
            let wait = violet::frame::due().max(violet::frame::PERIOD.saturating_sub(began.elapsed()));
            match events.recv_timeout(wait) {
                Ok(e) => e,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            let Ok(e) = events.recv() else { return };
            e
        };
        // everything that has come is handled before the next frame: a finger's many moves in
        // one period draw one frame
        handle(&mut app, &mut shell, &event, &fonts, now);
        while let Ok(more) = events.try_recv() {
            handle(&mut app, &mut shell, &more, &fonts, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};
    use violet::faceplate::look::{settings_from, wear};

    static LOOK: Mutex<()> = Mutex::new(());
    fn dressed(pairs: &[(&str, &str)]) -> MutexGuard<'static, ()> {
        let guard = LOOK.lock().unwrap_or_else(|e| e.into_inner());
        wear(settings_from(pairs));
        guard
    }

    fn someone(name: &str, n: u32, last: i64, place: Option<(&str, f64, f64)>) -> Person {
        Person { name: name.into(), n, last, place: place.map(|(p, lat, lon)| people::Place { name: p.into(), lat, lon }) }
    }

    #[test]
    fn the_parts_stand_where_the_reference_measures_them() {
        let _look = dressed(&[]);
        // handoff/screens/community.json at a445383: the figure's line from 106, the lamp at
        // 171, the globe's canvas 12, 186, 336 × 449 (the ball 168 round in its middle), the
        // line 639 (64 high), the one key 12, 707, 336 × 81
        assert_eq!(figure_top(), 106.0);
        assert_eq!(now_top() + (fp::t().fine.line - size::LAMP_MD) / 2.0, 171.0);
        assert_eq!(globe_room(), (12.0, 186.0, 336.0, 449.0));
        assert_eq!(ball(), Ball { cx: 180.0, cy: 410.5, r: 168.0 });
        assert_eq!(line_top(), 639.0);
        assert_eq!(contributors_key(), (12.0, 707.0, 336.0, 81.0));
        // community-list.json: the title's text at 89 (its line from 92), the label at 146,
        // the first row at 170
        assert_eq!(page_title_top(), 92.0);
        assert_eq!(window().0, 146.0);
        let f = Typography::load();
        assert_eq!(window().0 + parts::group_label_height(&f, "36 people", parts::FULL), 170.0);
    }

    #[test]
    fn the_line_says_who_pushed_last_until_a_dot_is_touched() {
        let now = 1_796_300_000;
        let people = vec![someone("a", 9, now - 3 * 3600, None), someone("b", 3, now - 60, Some(("Berlin", 52.52, 13.4))), someone("c", 30, now - 86400, None)];
        let mut app = Community::new(people, Some(0.0));
        let w = app.words(now);
        assert_eq!((w.who.as_str(), w.what.as_str(), w.number.as_str(), w.lit), ("b", "berlin · at work now", "3", true));
        assert_eq!(w.now, "contributors · 1 at work now");
        // only those with a place are on the globe
        assert_eq!((app.marks.len(), app.owner.clone()), (1, vec![1]));
        app.chosen = Some(0);
        let w = app.words(now);
        assert_eq!((w.who.as_str(), w.what.as_str(), w.lit), ("a", "last push 3 h ago", false));
        // no one at all: the line says what a touch does
        let empty = Community::new(Vec::new(), Some(0.0)).words(now);
        assert_eq!((empty.who.as_str(), empty.what.as_str()), ("Touch a dot", "to see who works there"));
    }

    #[test]
    fn a_touch_on_a_dot_makes_the_line_about_them_and_elsewhere_lets_go() {
        let _look = dressed(&[]);
        let now = 1_796_300_000;
        // a place in the middle of the ball as it stands: the longitude −yaw, the latitude the tilt
        let lon = (globe::YAW as f64).to_degrees();
        let lat = (globe::TILT as f64).to_degrees();
        let mut app = Community::new(vec![someone("x", 1, now - 9999, None), someone("y", 2, now - 99_999, Some(("Somewhere", lat, lon)))], Some(0.0));
        app.tick(now);
        let b = ball();
        app.choose(b.cx + 3.0, b.cy - 2.0);
        assert_eq!(app.chosen, Some(1));
        app.choose(b.cx + 120.0, b.cy);
        assert_eq!(app.chosen, None);
    }

    #[test]
    fn the_globe_turns_by_itself_but_not_under_the_finger() {
        let mut app = Community::new(Vec::new(), None);
        app.ticked = Instant::now() - std::time::Duration::from_millis(20);
        app.tick(0);
        assert!(app.turn.yaw > globe::YAW);
        let yaw = app.turn.yaw;
        app.down = Some(Down { moved: true, ..Down::at(Target::Globe, 0.0, 0.0, app.turn, 0) });
        app.ticked = Instant::now() - std::time::Duration::from_millis(20);
        app.tick(0);
        assert_eq!(app.turn.yaw, yaw);
        // a held clock (the scenes' pictures) stands still
        let mut held = Community::new(Vec::new(), Some(2.0));
        assert!((held.turn.yaw - (globe::YAW + 2.0 * globe::SPIN)).abs() < 1e-6);
        held.tick(0);
        assert!(!held.turning());
    }

    #[test]
    fn a_resting_finger_does_not_hold_the_globe_and_a_drag_begins_without_a_jump() {
        let _look = dressed(&[]);
        let mut app = Community::new(Vec::new(), None);
        let b = ball();
        let mut down = Down::at(Target::Globe, b.cx, b.cy, app.turn, 0);
        app.down = Some(down);
        // a finger that rests: the globe goes on turning by itself
        app.ticked = Instant::now() - std::time::Duration::from_millis(20);
        app.tick(0);
        assert!(app.turn.yaw > globe::YAW);
        // within the slop nothing turns
        assert!(!app.drag_globe(&mut down, b.cx + 2.0, b.cy));
        // past it the drag begins from how the globe stands then, the slop taken off: 10 px
        // further than the slop turn it by 10 / r
        let from = app.turn;
        assert!(app.drag_globe(&mut down, b.cx + GLOBE_SLOP + 10.0, b.cy));
        assert!((app.turn.yaw - (from.yaw - 10.0 / b.r)).abs() < 1e-5 && app.turn.tilt == from.tilt);
        // and from then on the finger holds it
        app.down = Some(down);
        let yaw = app.turn.yaw;
        app.ticked = Instant::now() - std::time::Duration::from_millis(20);
        app.tick(0);
        assert_eq!(app.turn.yaw, yaw);
    }

    fn touch(kind: u16, x: f32, y: f32, t_us: u64) -> violet::Event {
        violet::Event { t_us, kind, code: 0, x: (x * fp::SCALE) as i32, y: (y * fp::SCALE) as i32, value: 0 }
    }

    #[test]
    fn the_list_is_drawn_back_from_its_left_edge_and_leaves_past_half_the_screen() {
        let _look = dressed(&[]);
        let f = Typography::load();
        let now = 1_796_300_000;
        let mut app = Community::new(vec![someone("a", 9, now - 3600, None)], Some(0.0));
        app.page = Page::List;
        // the strip at the left edge is the grip; the back key keeps its place over it
        assert_eq!(app.hit(10.0, 400.0), Target::Grip);
        assert_eq!(app.hit(20.0, 400.0), Target::List);
        assert_eq!(app.hit(parts::BACK.0 + 2.0, parts::BACK.1 + 2.0), Target::Back);
        let mut shell = Shell { active: true, dirty: false, sliding: None };
        // a short, slow drag: the page follows and comes back
        handle(&mut app, &mut shell, &touch(device::TOUCH_DOWN, 10.0, 400.0, 1_000_000), &f, now);
        handle(&mut app, &mut shell, &touch(device::TOUCH_MOVE, 40.0, 401.0, 1_100_000), &f, now);
        handle(&mut app, &mut shell, &touch(device::TOUCH_MOVE, 80.0, 401.0, 1_200_000), &f, now);
        let s = shell.sliding.as_ref().expect("the page follows the finger");
        assert!(s.held && (s.pos.value - (80.0 - 10.0 - gesture::SLOP) * fp::SCALE).abs() < 1e-3);
        handle(&mut app, &mut shell, &touch(device::TOUCH_UP, 80.0, 401.0, 1_400_000), &f, now);
        let s = shell.sliding.as_ref().unwrap();
        assert!(!s.held && s.pos.target == 0.0 && s.pos.moving() && app.page == Page::List);
        // a drag past half the screen: it leaves, and the globe's screen is there again
        shell.sliding = None;
        handle(&mut app, &mut shell, &touch(device::TOUCH_DOWN, 10.0, 400.0, 2_000_000), &f, now);
        handle(&mut app, &mut shell, &touch(device::TOUCH_MOVE, 120.0, 400.0, 2_100_000), &f, now);
        handle(&mut app, &mut shell, &touch(device::TOUCH_MOVE, 260.0, 400.0, 2_200_000), &f, now);
        handle(&mut app, &mut shell, &touch(device::TOUCH_UP, 262.0, 400.0, 2_216_000), &f, now);
        let s = shell.sliding.as_ref().unwrap();
        assert!(s.pos.target == violet::W as f32 && app.page == Page::Globe);
        // drawn mostly downward it is not a drag back
        shell.sliding = None;
        app.page = Page::List;
        handle(&mut app, &mut shell, &touch(device::TOUCH_DOWN, 10.0, 400.0, 3_000_000), &f, now);
        handle(&mut app, &mut shell, &touch(device::TOUCH_MOVE, 14.0, 440.0, 3_100_000), &f, now);
        assert!(shell.sliding.is_none() && app.down.is_none());
    }

    #[test]
    fn the_fingers_speed_is_read_over_its_last_tenth_of_a_second() {
        let mut down = Down::at(Target::Grip, 10.0, 400.0, Turn::default(), 1_000_000);
        for i in 1..=10u64 {
            down.sample(10.0 + 10.0 * i as f32, 1_000_000 + 16_000 * i);
        }
        // lifted where it last was, a moment later: still the speed it had (about 600 px a second)
        let v = down.speed(110.0, 1_168_000);
        assert!(v > 500.0 && v < 700.0, "{v}");
        // lifted after it had stopped: none
        assert_eq!(down.speed(110.0, 1_400_000), 0.0);
        // more samples than the trail keeps
        for i in 11..=40u64 {
            down.sample(10.0 + 10.0 * i as f32, 1_000_000 + 16_000 * i);
        }
        let v = down.speed(410.0, 1_000_000 + 16_000 * 41);
        assert!(v > 500.0 && v < 700.0, "{v}");
    }

    #[test]
    fn a_page_let_go_leaves_where_its_momentum_points() {
        use std::time::Duration;
        use violet::faceplate::spring::{GLIDE_CLOSE, GLIDE_OPEN};
        let w = violet::W as f32;
        let page = |at: f32| Sliding::new(Glide::at(at), Vec::new(), Vec::new());
        let now = Instant::now();
        let ms = |n: u64| now + Duration::from_millis(n);
        // slow, short of half: back to its place, opening, from rest: under a tenth of the way
        // at the first frame, nine tenths or more after one response
        let mut s = page(100.0);
        assert!(!let_go(&mut s, 0.0, now));
        assert_eq!(s.pos.target, 0.0);
        assert!(s.pos.advance(ms(16)) > 90.0);
        assert!(s.pos.advance(now + Duration::from_secs_f32(GLIDE_OPEN)) <= 10.0);
        // slow, past half: it leaves, closing, the same way
        let mut s = page(w * 0.6);
        assert!(let_go(&mut s, 0.0, now) && s.pos.target == w);
        assert!(s.pos.advance(ms(16)) < w * 0.6 + 0.1 * w * 0.4);
        assert!(s.pos.advance(now + Duration::from_secs_f32(GLIDE_CLOSE)) >= w - 0.1 * w * 0.4);
        // flicked from near its place: it leaves at the hand's speed, further on after 100 ms
        // than one let go still (no jump, nothing past its place)
        let mut s = page(40.0);
        assert!(let_go(&mut s, 8000.0, now));
        let mut still = Glide::at(40.0);
        still.to(w, false, 0.0, now);
        assert!(s.pos.advance(ms(100)) > still.advance(ms(100)), "{} {}", s.pos.value, still.value);
        let mut most: f32 = 0.0;
        for ms in (0..1000).step_by(8) {
            most = most.max(s.pos.advance(now + std::time::Duration::from_millis(ms)));
        }
        assert!(most <= w && !s.pos.moving());
    }

    #[test]
    fn the_list_opens_and_closes_on_the_glide() {
        use std::time::Duration;
        let now = Instant::now();
        let w = violet::W as f32;
        use violet::faceplate::spring::{GLIDE_CLOSE, GLIDE_OPEN};
        // a page from the right, from rest: under a tenth of the way at the first frame, nine
        // tenths or more after one response, at rest within two, never past its place
        let mut s = Sliding::opening(Vec::new(), Vec::new(), now);
        assert!(s.pos.advance(now + Duration::from_millis(16)) > w * 0.9);
        let at = s.pos.advance(now + Duration::from_secs_f32(GLIDE_OPEN));
        assert!(at <= w * 0.1 && at >= 0.0, "{at}");
        let at = s.pos.advance(now + Duration::from_secs_f32(2.0 * GLIDE_OPEN));
        assert!(at == 0.0 && !s.pos.moving(), "{at}");
        // and back to the right on the closing one
        let mut s = Sliding::closing(Vec::new(), Vec::new(), now);
        assert!(s.pos.advance(now + Duration::from_millis(16)) < w * 0.1);
        let at = s.pos.advance(now + Duration::from_secs_f32(GLIDE_CLOSE));
        assert!(at >= w * 0.9 && at <= w, "{at}");
        let at = s.pos.advance(now + Duration::from_secs_f32(2.0 * GLIDE_CLOSE));
        assert!(at == w && !s.pos.moving(), "{at}");
    }

    #[test]
    fn let_go_the_globe_keeps_the_hands_speed_at_most_four() {
        let mut down = Down::at(Target::Globe, 100.0, 400.0, Turn::default(), 1_000_000);
        // turned 0.05 rad every 16 ms: about 3 rad a second, read with each sample weighing half
        for i in 1..=12u64 {
            down.spin(globe::YAW + 0.05 * i as f32, 1_000_000 + 16_000 * i);
        }
        let v = down.thrown(1_000_000 + 16_000 * 12 + 10_000);
        assert!((v - 3.125).abs() < 0.01, "{v}");
        // lifted after the hand had stopped: the globe's own speed
        assert_eq!(down.thrown(1_000_000 + 16_000 * 12 + 200_000), globe::SPIN);
        // faster than four: four
        let mut fast = Down::at(Target::Globe, 100.0, 400.0, Turn::default(), 0);
        for i in 1..=12u64 {
            fast.spin(globe::YAW - 0.5 * i as f32, 16_000 * i);
        }
        assert_eq!(fast.thrown(16_000 * 12), -globe::THROWN_MOST);
    }

    #[test]
    fn someone_who_begins_flares_but_not_those_at_work_when_it_opened() {
        let now = 1_796_300_000;
        let people = vec![someone("a", 1, now - 60, Some(("Berlin", 52.52, 13.4))), someone("b", 1, now - 99_999, Some(("Lima", -12.05, -77.04)))];
        let mut app = Community::new(people, Some(1.0));
        app.tick(now);
        assert!(app.marks[0].on && app.marks[0].began.is_none());
        app.people[1].last = now;
        app.tick(now);
        assert!(app.marks[1].on && app.marks[1].began == Some(1.0));
    }

    #[test]
    fn the_list_scrolls_only_when_it_is_longer_than_its_window() {
        let _look = dressed(&[]);
        let f = Typography::load();
        assert_eq!(most_scroll(&f, 5), 0.0);
        // 36 people: 24 for the label, 36 rows of 64 four apart, 24 at the foot, in a window of 642
        assert_eq!(most_scroll(&f, 36), 24.0 + 36.0 * 68.0 - 4.0 + 24.0 - 642.0);
    }

    #[test]
    fn a_page_from_the_right_pushes_what_is_under_it_by_a_third_of_its_way() {
        let (w, h) = (violet::W, violet::H);
        let mut cv = Canvas::new(w, h);
        let under: Vec<Color> = (0..w * h).map(|i| (i % w) as u32).collect();
        let page = vec![0xffff_ffffu32; w * h];
        slide(&mut cv, &under, &page, 360);
        // half way: the left half shows what is under, moved by 0.3 of the 360 travelled
        assert_eq!(cv.px[0], 108);
        assert_eq!(cv.px[359], 467);
        assert_eq!(cv.px[360], 0xffff_ffff);
    }

    /// The globe drawn in a frame takes well under a frame of the panel (16.7 ms): measured
    /// on the Mac with `cargo test --release -p community -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn time_the_globe() {
        let _look = dressed(&[]);
        let now = 1_796_300_000;
        let many: Vec<Person> = (0..40).map(|i| someone("p", 1, if i % 5 == 0 { now } else { now - 99_999 }, Some(("p", (i as f64 * 37.0) % 140.0 - 70.0, (i as f64 * 83.0) % 360.0 - 180.0)))).collect();
        for (label, people) in [("no places", Vec::new()), ("forty places, eight at work", many)] {
            let mut app = Community::new(people, None);
            let mut cv = Canvas::new(violet::W, violet::H);
            let frames = 300;
            let began = Instant::now();
            for i in 0..frames {
                app.t = i as f32 / 60.0;
                app.turn.yaw += 0.01;
                app.tick(now);
                app.draw_globe(&mut cv);
            }
            println!("{label}: {:.2} ms a frame", began.elapsed().as_secs_f64() * 1000.0 / frames as f64);
        }
    }

    /// The globe with people on it, drawn into `COMMUNITY_DRAW_TO` (720 × 1600, 0xAARRGGBB,
    /// little-endian): the snapshot has no places, so this is how the dots, the rings and the
    /// lit land are looked at. Test marks only (Berlin and Lagos at work, Tokyo and Lima not),
    /// never shown on the handset.
    #[test]
    #[ignore]
    fn draw_people_on_the_globe() {
        let Ok(out) = std::env::var("COMMUNITY_DRAW_TO") else { return };
        let _look = dressed(&[]);
        let now = 1_796_300_000;
        let people = vec![
            someone("one", 40, now - 120, Some(("Berlin", 52.52, 13.4))),
            someone("two", 30, now - 99_999, Some(("Tokyo", 35.68, 139.69))),
            someone("three", 20, now - 300, Some(("Lagos", 6.45, 3.39))),
            someone("four", 10, now - 99_999, Some(("Lima", -12.05, -77.04))),
        ];
        let mut app = Community::new(people, Some(0.5));
        app.tick(now);
        app.chosen = Some(1);
        let f = Typography::load();
        let mut cv = Canvas::new(violet::W, violet::H);
        let words = app.words(now);
        app.draw_main(&mut cv, &f, &words);
        let bytes: Vec<u8> = cv.px.iter().flat_map(|p| p.to_le_bytes()).collect();
        std::fs::write(out, bytes).unwrap();
    }
}
