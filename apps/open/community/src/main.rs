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
//! The list's page comes from the right and goes back there by its key, or with a finger from
//! anywhere on it, as every page on the phone does (violet's shop/pages.rs); its window is cut by
//! its round corners and nothing else.
//!
//! The people are the project's own (people.rs: a snapshot of its log, built in).
mod globe;
mod people;
mod studio;

use std::hash::{Hash, Hasher};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use globe::{Ball, Mark, Turn};
use people::Person;
use violet::{
    device,
    faceplate::{
        self as fp,
        parts::{self, Tone},
        scroll::Scroller,
        tokens::{device::HANDSET, gesture, layout, press, size, space},
        Style, Typography,
    },
    shop::pages::{Pages, Swipe},
    Canvas, Screen,
};

const W: f32 = parts::W;
const H: f32 = parts::H;
/// The finger turns the globe once it has moved this far (`drag(…, { slop: 3 })`).
const GLOBE_SLOP: f32 = 3.0;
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
    if studio::on() {
        return studio::globe_room();
    }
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
    if studio::on() {
        return studio::most_scroll(count);
    }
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
    /// The globe's turning under the finger: the yaw and the time (µs) of the last sample,
    /// and the speed (rad a second), each new sample weighing half.
    spun: (f32, u64, f32),
}

impl Down {
    fn at(target: Target, x: f32, y: f32, turn: Turn, t_us: u64) -> Self {
        Down { target, x, y, turn, moved: false, spun: (turn.yaw, t_us, 0.0) }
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
    /// In Studio how a key stands under the finger, and comes back after it.
    fades: parts::Fading<Target>,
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
        Self { people, marks, owner, turn, speed: globe::SPIN, primed: false, chosen: None, page: Page::Globe, scroll: Scroller::new(1.0, 0.0), down: None, pressed: Target::None, t: held.unwrap_or(0.0), ticked: Instant::now(), held, fades: parts::Fading::default() }
    }

    fn at_work(&self, now: i64) -> usize {
        self.people.iter().filter(|p| p.on(now)).count()
    }

    fn words(&self, now: i64) -> Words {
        if studio::on() {
            return self.s_words(now);
        }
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
        // (to the instant of the picture that is drawn)
        let now = violet::frame::time();
        let dt = now.saturating_duration_since(self.ticked).as_secs_f32().min(0.05);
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
        if studio::on() {
            return self.s_hit(x, y);
        }
        match self.page {
            Page::Globe if inside(contributors_key(), x, y) => Target::Contributors,
            Page::Globe if inside(globe_room(), x, y) => Target::Globe,
            Page::Globe => Target::None,
            Page::List if parts::back_hit(x, y) => Target::Back,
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
        cv.fill(cv.clip(), if studio::on() { fp::studio::GROUND } else { fp::g().chassis });
        let chosen = self.chosen.and_then(|p| self.owner.iter().position(|&o| o == p));
        globe::draw(cv, ball(), self.turn, &self.marks, chosen, self.t);
        cv.set_clip(clip);
    }

    fn draw_main(&self, cv: &mut Canvas, f: &Typography, words: &Words) {
        if studio::on() {
            return self.s_main(cv, f, words);
        }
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
        if studio::on() {
            return self.s_list(cv, f, now);
        }
        let (g, bx, t) = (fp::g(), fp::b(), fp::t());
        // (at the list's offset on whole device pixels, its words moved with it)
        let scroll = fp::snap(self.scroll.offset());
        parts::ground(cv);
        let was = cv.shift_by(-fp::px(scroll));
        f.label(cv, t.readout_md, "Contributors", layout::INSET, page_title_top(), g.ink_1);
        let (top, foot) = window();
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
        cv.set_shift_y(was);
        cv.set_clip(clip);
        // the window is cut by its round corners and nothing else (round 27: no blurred edge)
        parts::round_window(cv, 0.0, top, W, foot - top);
        parts::back(cv, self.pressed == Target::Back);
        fp::home_indicator(cv);
    }

    fn draw_page(&self, cv: &mut Canvas, f: &Typography, words: &Words, now: i64) {
        match self.page {
            Page::Globe => self.draw_main(cv, f, words),
            Page::List => self.draw_list(cv, f, now),
        }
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

/// What the loop keeps besides the application: in front or not, whether everything is to be
/// drawn again, and the list's page as it comes and goes over the globe's screen. Both are pictures
/// while it is on its way, and the globe stands still; its screen is drawn under the list while
/// nothing moves, so that a finger that draws the list back does not wait for it.
struct Shell {
    active: bool,
    dirty: bool,
    pages: Pages<u64>,
    /// The finger that has the page rested in the last picture of it.
    rests: bool,
    /// How often the look may have become another: a picture is as of then.
    asof: u32,
}

impl Shell {
    fn new() -> Self {
        Shell { active: true, dirty: true, pages: Pages::begin(), rests: false, asof: 0 }
    }
    /// The next picture is another: the page goes by itself, or with a finger that has not come to rest.
    fn wants(&self) -> bool {
        self.pages.moving() || self.pages.held() && !self.rests
    }

    /// All that says how the globe's screen looks.
    fn looks(&self, app: &Community, words: &Words) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&words.now, &words.who, &words.what, &words.number, words.lit, app.chosen, self.asof).hash(&mut h);
        (app.turn.yaw.to_bits(), app.turn.tilt.to_bits(), app.t.to_bits()).hash(&mut h);
        h.finish()
    }
    /// While nothing moves: a part of the globe's screen, under the list. True: there may be more of it.
    fn ahead(&mut self, app: &Community, fonts: &Typography, words: &Words) -> bool {
        app.page == Page::List && self.pages.ahead(self.looks(app, words), |c| app.draw_main(c, fonts, words))
    }

    /// The list arrives from the right, over what is on the `glass`.
    fn opens(&mut self, app: &mut Community, fonts: &Typography, glass: &Canvas, now: i64) {
        app.scroll.set(0.0);
        app.page = Page::List;
        self.pages.opens(glass, violet::frame::time(), |c| app.draw_list(c, fonts, now));
    }
    /// It is about to go off the globe's screen; nothing on it is pressed (`held`: something was).
    fn takes(&mut self, app: &mut Community, fonts: &Typography, glass: &Canvas, held: bool, now: i64) {
        (app.down, app.pressed) = (None, Target::None);
        app.scroll.cancel(Instant::now());
        let (app, words) = (&*app, app.words(now));
        let rest = |c: &mut Canvas| if held { app.draw_list(c, fonts, now) };
        self.pages.takes(Some(glass), rest, self.looks(app, &words), |c| app.draw_main(c, fonts, &words), violet::frame::time());
    }

    /// The picture of `at` while the page is on its way, on `cv`. None: it is not.
    fn picture(&mut self, cv: &mut Canvas, at: Instant) -> Option<f32> {
        self.pages.comes()?;
        // (where it went it is drawn once more as it is, and lives on)
        self.dirty = self.pages.step(at).is_some();
        self.rests = self.pages.held() && !self.pages.wants(at);
        self.pages.draw(cv);
        (!self.dirty).then(|| self.pages.at()).or(Some(0.0))
    }
}

/// One event from the system or the finger; `glass`: what is seen now.
fn handle(app: &mut Community, shell: &mut Shell, event: &violet::Event, fonts: &Typography, glass: &Canvas, now: i64) {
    if event.kind == device::LIFECYCLE {
        if event.focus_gained() {
            shell.active = true;
            fp::refresh();
            app.ticked = Instant::now();
            shell.asof += 1;
            shell.dirty = true;
        } else if event.value == device::FOCUS_LOST {
            shell.active = false;
        }
        app.down = None;
        app.pressed = Target::None;
        // (a page the finger was drawing back is in its place)
        shell.pages.cancel();
        shell.pages.stop();
        return;
    }
    if !shell.active {
        return;
    }
    let (x, y) = (event.x as f32 / fp::SCALE, event.y as f32 / fp::SCALE);
    let stamp = fp::scroll::stamp(event.t_us, Instant::now());
    // the page itself: caught on its way in, or drawn back from anywhere on it
    match event.kind {
        device::TOUCH_DOWN => {
            app.down = None;
            shell.rests = false;
            if shell.pages.down(x, y, stamp, app.page == Page::List) {
                return;
            }
        }
        device::TOUCH_MOVE => match shell.pages.moved(x, y, stamp) {
            Swipe::Not => {}
            Swipe::Begins(at) => {
                let held = app.pressed != Target::None;
                shell.takes(app, fonts, glass, held, now);
                shell.pages.hold(at);
                return;
            }
            Swipe::Goes => {
                shell.rests = false;
                return;
            }
        },
        device::TOUCH_UP => {
            if let Some((leaves, speed)) = shell.pages.up(x, y, stamp) {
                let at = violet::frame::time();
                if leaves {
                    app.page = Page::Globe;
                    shell.pages.leaves(speed, at);
                } else {
                    shell.pages.stays(speed, at);
                }
                return;
            }
        }
        _ => return,
    }
    // what is on a page that is still on its way takes no touch
    if shell.pages.on_its_way() {
        return;
    }
    match event.kind {
        device::TOUCH_DOWN => {
            let target = app.hit(x, y);
            app.pressed = if matches!(target, Target::Contributors | Target::Back) { target } else { Target::None };
            if target == Target::List {
                let (top, foot) = if studio::on() { (0.0, H) } else { window() };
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
                Target::List => {
                    if down.moved || dy.abs() > gesture::SLOP {
                        down.moved = true;
                        app.scroll.moved(y, stamp);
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
        _ => {
            let Some(down) = app.down.take() else { return };
            let pressed = std::mem::replace(&mut app.pressed, Target::None);
            match down.target {
                Target::Globe if !down.moved => app.choose(x, y),
                // let go, the globe keeps the hand's speed and falls back to its own
                Target::Globe => app.speed = down.thrown(stamp),
                Target::List => app.scroll.up(stamp, Instant::now()),
                Target::Contributors if pressed == Target::Contributors => shell.opens(app, fonts, glass, now),
                Target::Back if pressed == Target::Back => {
                    // back to the right, the globe coming out from under it
                    shell.takes(app, fonts, glass, true, now);
                    app.page = Page::Globe;
                    shell.pages.leaves(0.0, violet::frame::time());
                }
                _ => {}
            }
            shell.dirty = true;
        }
    }
}

fn main() {
    // (white in the light, in the tones of the look that is worn; in the dark every grey for the dark's)
    fp::look::dark_by_exchange();
    fp::look::by_day();
    let mut screen = Screen::open().expect("display");
    let events = violet::events().expect("input");
    let fonts = Typography::load();
    let mut cv = screen.canvas();
    let mut app = Community::new(people::snapshot(), held_seconds());
    let mut shell = Shell::new();
    let mut shown = Words::default();
    // the words are set again only when what they say can have changed: another second, or
    // another dot touched (they are not made for every frame)
    let mut words = Words::default();
    let mut said: Option<(i64, Option<usize>)> = None;
    // a picture was said to be due as the loop went to sleep (`due` says "now" once for each)
    let mut due_now = false;
    // the land is worked out once, before the first frame
    let _ = globe::land();
    println!("community: ready");
    loop {
        let now = violet::time::now_utc();
        if shell.active && said != Some((now, app.chosen)) {
            words = app.words(now);
            said = Some((now, app.chosen));
        }
        // a picture is drawn when one is due, on the panel's grid, however many touches came since the last
        let going = shell.pages.on_its_way();
        // (a key that comes back after a finger)
        shell.dirty |= !going && app.fades.moving();
        let moves = shell.wants() || !going && (app.turning() || app.scroll.moving());
        let wants = shell.active && (shell.dirty || moves || !going && app.page == Page::Globe && words != shown);
        let early = if wants && !std::mem::take(&mut due_now) { violet::frame::due() } else { Duration::ZERO };
        let mut more = false;
        if wants && early.is_zero() {
            let at = violet::frame::time();
            if shell.picture(&mut cv, at).is_some() {
                // (the globe stands still meanwhile)
                app.ticked = at;
                screen.show_all(&cv);
            } else {
                app.tick(now);
                let scrolls = app.scroll.moving();
                if scrolls {
                    app.scroll.step(at);
                }
                if shell.dirty || scrolls || (app.page == Page::Globe && words != shown) {
                    app.draw_page(&mut cv, &fonts, &words, now);
                    screen.show_all(&cv);
                    shown = words.clone();
                    shell.dirty = false;
                } else {
                    // the globe alone moves: only its room is drawn and shown
                    app.draw_globe(&mut cv);
                    let (x, y, w, h) = globe_room();
                    screen.show(&cv, fp::bounds(x, y, w, h));
                }
            }
        } else if shell.active && !wants {
            // (the globe's screen is drawn under the list, a part a turn, while nothing moves)
            more = shell.ahead(&app, &fonts, &words);
        }
        let going = shell.pages.on_its_way();
        let wait = if !shell.active {
            None
        } else if !early.is_zero() {
            Some(early)
        } else if shell.dirty || shell.wants() || !going && (app.turning() || app.scroll.moving() || app.fades.moving()) {
            let due = violet::frame::due();
            due_now = due.is_zero();
            Some(due)
        } else {
            more.then_some(Duration::ZERO)
        };
        let event = match wait {
            Some(wait) => match events.recv_timeout(wait) {
                Ok(e) => e,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => {
                let Ok(e) = events.recv() else { return };
                e
            }
        };
        // everything that has come is handled before the next frame: a finger's many moves in
        // one period draw one frame
        handle(&mut app, &mut shell, &event, &fonts, &cv, now);
        while let Ok(more) = events.try_recv() {
            handle(&mut app, &mut shell, &more, &fonts, &cv, now);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};
    use violet::faceplate::look::{settings_from, wear};

    static LOOK: Mutex<()> = Mutex::new(());
    pub(crate) fn dressed(pairs: &[(&str, &str)]) -> MutexGuard<'static, ()> {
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

    /// Community with its list open, as its loop runs it (violet::faceplate::swiped).
    struct Runs {
        app: Community,
        shell: Shell,
        fonts: Typography,
        cv: Canvas,
    }
    const NOW: i64 = 1_796_300_000;
    impl Runs {
        fn new() -> Runs {
            let people = (0..40).map(|i| someone("a contributor", 40 - i, NOW - 3600 * i64::from(i), (i % 5 == 0).then_some(("Berlin", 52.52, 13.4 + f64::from(i))))).collect();
            let mut p = Runs { app: Community::new(people, None), shell: Shell::new(), fonts: Typography::load(), cv: Canvas::new(violet::W, violet::H) };
            p.app.tick(NOW);
            p.app.page = Page::List;
            p.app.draw_list(&mut p.cv, &p.fonts, NOW);
            p.shell.dirty = false;
            let words = p.app.words(NOW);
            while p.shell.ahead(&p.app, &p.fonts, &words) {}
            p
        }
    }
    impl fp::swiped::Page for Runs {
        fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, _: Instant) {
            handle(&mut self.app, &mut self.shell, &violet::Event { t_us, kind, code: 0, x, y, value: 0 }, &self.fonts, &self.cv, NOW);
        }
        fn picture(&mut self, at: Instant) -> Option<f32> {
            let there = self.shell.picture(&mut self.cv, at);
            if there.is_none() {
                self.app.scroll.step(at);
                self.app.draw_page(&mut self.cv, &self.fonts, &self.app.words(NOW), NOW);
                self.shell.dirty = false;
            }
            there.filter(|_| !self.shell.dirty)
        }
        fn wants(&self) -> bool {
            self.shell.dirty || self.shell.wants() || self.app.scroll.moving()
        }
        fn glass(&self) -> &Canvas {
            &self.cv
        }
        fn whole(&mut self) -> Canvas {
            let mut c = Canvas::new(violet::W, violet::H);
            self.app.draw_page(&mut c, &self.fonts, &self.app.words(NOW), NOW);
            c
        }
    }

    /// 27 December: the list's page goes with the finger as even as the pictures come, from anywhere on it, rests where it rests, goes on as it went when it is let go, is gone soon, and nothing
    /// of it is seen after that; a finger that goes up or down scrolls. (SWIPES=DIR: as pictures.)
    #[test]
    fn the_list_goes_back_with_the_finger_from_anywhere_on_it() {
        for (look, more) in [("phone", fp::look::PHONE_BASE), ("faceplate", &[])] {
            let _look = dressed(more);
            fp::swiped::goes_back(Runs::new, &format!("community-{look}"), 6.0, 420.0);
            fp::swiped::comes_back(Runs::new, &format!("community-{look}-stays"), 150.0, 420.0);
            fp::swiped::from_anywhere(Runs::new, &format!("community-{look}"), &[(6.0, 420.0), (100.0, 120.0), (150.0, 330.0), (200.0, 700.0)]);
        }
        let _look = dressed(&[]);
        let mut p = Runs::new();
        for i in 0..=10u64 {
            let kind = if i == 0 { device::TOUCH_DOWN } else { device::TOUCH_MOVE };
            handle(&mut p.app, &mut p.shell, &touch(kind, 100.0, 500.0 - 20.0 * i as f32, 1_000 + 16_000 * i), &p.fonts, &p.cv, NOW);
        }
        assert!(p.app.scroll.offset() > 150.0 && !p.shell.pages.on_its_way());
    }

    /// The list opens from the right by its key and goes back there by its own; meanwhile neither is touched, and the globe stands still.
    #[test]
    fn the_list_comes_and_goes_by_its_keys() {
        let _look = dressed(&[]);
        let mut p = Runs::new();
        (p.app.page, p.shell) = (Page::Globe, Shell::new());
        let (x, y, w, h) = contributors_key();
        let back = (parts::BACK.0 + 10.0, parts::BACK.1 + 10.0);
        for (key, page) in [((x + w / 2.0, y + h / 2.0), Page::List), (back, Page::Globe)] {
            for kind in [device::TOUCH_DOWN, device::TOUCH_UP] {
                handle(&mut p.app, &mut p.shell, &touch(kind, key.0, key.1, 1_000), &p.fonts, &p.cv, NOW);
            }
            assert!(p.app.page == page && p.shell.pages.moving() && p.shell.pages.comes() == Some(page == Page::List));
            handle(&mut p.app, &mut p.shell, &touch(device::TOUCH_DOWN, 180.0, 420.0, 2_000), &p.fonts, &p.cv, NOW);
            assert!(p.app.down.is_none(), "it is on its way");
            let now = Instant::now();
            let n = (1..60).take_while(|n| p.shell.picture(&mut p.cv, now + Duration::from_millis(16 * n)).is_some()).count();
            assert!((5..40).contains(&n), "{n}");
        }
    }

    /// What the two pages of a swipe cost: `cargo test --release -p community -- --ignored what_a_page_costs --nocapture`
    #[test]
    #[ignore]
    fn what_a_page_costs() {
        let _look = dressed(fp::look::PHONE_BASE);
        let p = Runs::new();
        let (mut c, words) = (Canvas::new(violet::W, violet::H), p.app.words(NOW));
        let mut ms = |draw: &dyn Fn(&mut Canvas)| {
            (0..3).for_each(|_| draw(&mut c));
            let t = Instant::now();
            (0..20).for_each(|_| draw(&mut c));
            t.elapsed().as_secs_f64() * 1000.0 / 20.0
        };
        println!("the list {:.2} ms, the globe's screen under it {:.2} ms", ms(&|c| p.app.draw_list(c, &p.fonts, NOW)), ms(&|c| p.app.draw_main(c, &p.fonts, &words)));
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
