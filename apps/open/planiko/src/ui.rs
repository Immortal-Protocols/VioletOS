//! The small shell both apps share: one draw pass that also records what can be tapped, a
//! scrolling window, a text prompt over Violet's keyboard, a notice with Undo, and the event
//! loop. Drawing uses the system's own Studio parts. Sizes are logical points (360 x 800).
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use violet::{
    device,
    faceplate::{self as fp, parts, studio as st, Typography},
    keyboard::{self, Key, Keyboard, Shift},
    Canvas, Color, Fonts, Rect, Screen,
};

/// Nothing to tap below this: a swipe up from there goes Home.
pub const FOOT: f32 = 744.0;
pub const KEY_Y: f32 = FOOT - st::KEY_H;
pub const LEFT: f32 = st::EDGE;
pub const WIDE: f32 = 360.0 - 2.0 * st::EDGE;
const NOTICE: Duration = Duration::from_secs(6);
/// A finger that travels further than this scrolls; it no longer taps.
const SLOP: i32 = 16;

pub struct Ui<'a, A> {
    pub cv: &'a mut Canvas,
    pub f: &'a Typography,
    pub hits: Vec<(Rect, A)>,
    held: Option<A>,
    window: Option<Rect>,
}

impl<'a, A: Copy + PartialEq> Ui<'a, A> {
    pub fn new(cv: &'a mut Canvas, f: &'a Typography, held: Option<A>) -> Self {
        Ui { cv, f, hits: Vec::new(), held, window: None }
    }

    pub fn is_held(&self, a: A) -> bool {
        self.held == Some(a)
    }

    pub fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, a: A) {
        let mut r = st::rect(x, y, w, h);
        if let Some(window) = self.window {
            r = r.intersect(window);
        }
        if !r.is_empty() {
            self.hits.push((r, a));
        }
    }

    pub fn title(&mut self, text: &str) {
        let text = self.f.fit(fp::t().title, text, 230.0);
        st::name(self.cv, self.f, &text, st::NAME_TOP);
    }

    pub fn back(&mut self, a: A) {
        let pressed = self.is_held(a);
        parts::back(self.cv, pressed);
        let (x, y, side) = parts::BACK;
        self.hit(x - 8.0, y - 8.0, side.max(60.0), side.max(60.0), a);
    }

    pub fn words(&mut self, text: &str, x: f32, top: f32, w: f32, ink: Color) {
        st::words(self.cv, self.f, text, x, top, w, ink);
    }

    pub fn words_end(&mut self, text: &str, right: f32, top: f32, ink: Color) {
        self.f.label_end(self.cv, st::text_style(), text, right, top, ink);
    }

    pub fn centred(&mut self, text: &str, top: f32, ink: Color) {
        st::words_centred(self.cv, self.f, text, 180.0, top, ink);
    }

    /// A row with one or two lines; `trail` points at its right are left free.
    pub fn row(&mut self, y: f32, h: f32, first: &str, second: &str, trail: f32, a: Option<A>) {
        let pressed = a.is_some_and(|a| self.is_held(a));
        st::row(self.cv, self.f, y, h, first, second, st::TILE_INK, trail, if pressed { 1.0 } else { 0.0 });
        if let Some(a) = a {
            self.hit(LEFT, y, WIDE, h, a);
        }
    }

    pub fn key(&mut self, x: f32, w: f32, y: f32, word: &str, dark: bool, a: A) {
        let pressed = if self.is_held(a) { 1.0 } else { 0.0 };
        st::key(self.cv, self.f, x, y, w, st::KEY_H, word, dark, pressed, 0.0, |_, _, _, _, _| {});
        self.hit(x, y, w, st::KEY_H, a);
    }

    /// Keys side by side across the page.
    pub fn keys(&mut self, y: f32, keys: &[(&str, bool, A)]) {
        let gap = 4.0;
        let w = (WIDE - gap * (keys.len() as f32 - 1.0)) / keys.len() as f32;
        for (i, (word, dark, a)) in keys.iter().enumerate() {
            self.key(LEFT + i as f32 * (w + gap), w, y, word, *dark, *a);
        }
    }

    /// A small key inside a row, in the page's white; a taller target than it looks.
    pub fn small(&mut self, x: f32, y: f32, w: f32, word: &str, a: A) {
        let fill = if self.is_held(a) { st::CHOSEN } else { st::GROUND };
        self.cv.round_rect(st::rect(x, y + 8.0, w, 44.0), 15.0 * fp::SCALE, fill);
        self.f.label_mid(self.cv, st::text_style(), word, x, x + w, y + 20.0, st::INK);
        self.hit(x, y, w, 60.0, a);
    }

    /// A setting: its name, its value, and keys that step it.
    pub fn stepper(&mut self, y: f32, name: &str, value: &str, less: A, more: A) {
        st::tile(self.cv, LEFT, y, WIDE, 60.0, st::TILE);
        self.words(name, 40.0, y + 20.0, 74.0, st::INK);
        let style = st::text_style();
        let value = self.f.fit(style, value, 106.0);
        self.f.label_mid(self.cv, style, &value, 116.0, 222.0, y + 20.0, st::INK);
        self.small(224.0, y, 58.0, "−", less);
        self.small(286.0, y, 58.0, "+", more);
    }

    /// A setting that is tapped: its name and its value.
    pub fn setting(&mut self, y: f32, name: &str, value: &str, a: A) {
        self.row(y, 60.0, name, "", 200.0, Some(a));
        let value = self.f.fit(st::text_style(), value, 190.0);
        self.words_end(&value, 328.0, y + 20.0, st::INK);
    }

    /// What `draw` draws is cut to the window from `top` to `foot`, and so is what it can tap.
    pub fn window(&mut self, top: f32, foot: f32, draw: impl FnOnce(&mut Self)) {
        let r = st::rect(0.0, top, 360.0, foot - top);
        self.window = Some(r);
        self.cv.set_clip(r);
        draw(self);
        self.cv.reset_clip();
        self.window = None;
    }

    /// The page that asks for a line of text: a field, suggestions, and the key over the keyboard.
    pub fn prompt(&mut self, name: &str, text: &str, hint: &str, picks: &[(String, A)], word: &str, ok: A, back: A) {
        st::page(self.cv);
        self.back(back);
        self.title(name);
        self.cv.round_rect(st::rect(LEFT, 112.0, WIDE, 60.0), st::KEY_RADIUS * fp::SCALE, st::FIELD);
        // the end of a long line stays in view, where the caret is
        let style = st::text_style();
        let mut shown = text;
        while self.f.width(style, shown) > 280.0 {
            let mut chars = shown.chars();
            chars.next();
            shown = chars.as_str();
        }
        if text.is_empty() {
            self.words(hint, 37.0, 132.0, 291.0, st::SOFT);
        } else {
            self.words(shown, 32.0, 132.0, 296.0, st::INK);
        }
        let caret = 32.0 + self.f.width(style, shown) + 1.0;
        self.cv.fill(st::rect(caret, 130.0, 1.5, 24.0), st::INK);
        let foot = 800.0 - keyboard::HEIGHT - 8.0 - st::KEY_H;
        let mut y = 176.0;
        for (label, a) in picks {
            if y + 60.0 > foot - 4.0 {
                break;
            }
            self.row(y, 60.0, label, "", 0.0, Some(*a));
            y += 62.0;
        }
        self.key(LEFT, WIDE, foot, word, true, ok);
    }
}

/// What the notice says, whether it offers Undo, and since when.
pub struct Notice {
    pub text: String,
    pub undo: bool,
    since: Instant,
}

impl Notice {
    pub fn new(text: impl Into<String>, undo: bool) -> Option<Notice> {
        Some(Notice { text: text.into(), undo, since: Instant::now() })
    }

    pub fn draw<A: Copy + PartialEq>(&self, ui: &mut Ui<A>, y: f32, undo: A) {
        let pressed = self.undo && ui.is_held(undo);
        ui.cv.round_rect(st::rect(LEFT, y, WIDE, 60.0), st::KEY_RADIUS * fp::SCALE, if pressed { st::KEY_PRESSED } else { st::KEY });
        ui.words(&self.text, 32.0, y + 20.0, if self.undo { 230.0 } else { 296.0 }, st::ON_KEY);
        if self.undo {
            ui.words_end("Undo", 328.0, y + 20.0, st::ON_KEY);
        }
        ui.hit(LEFT, y, WIDE, 60.0, undo);
    }
}

pub trait App {
    type Action: Copy + PartialEq;
    fn draw(&mut self, ui: &mut Ui<Self::Action>);
    fn act(&mut self, a: Self::Action);
    /// The text being typed and its longest length in bytes; the keyboard is up while there is one.
    fn field(&mut self) -> Option<(&mut String, usize)>;
    /// The keyboard's action key.
    fn go(&mut self);
    /// How far the page is scrolled, and how far it can be.
    fn scroll(&mut self) -> (&mut f32, f32);
    fn notice(&mut self) -> &mut Option<Notice>;
    /// The app is in front again, or a minute went by: read the clock.
    fn wake(&mut self);
}

struct Down<A> {
    x: i32,
    y: i32,
    from: f32,
    action: Option<A>,
    on_keys: bool,
    scrolling: bool,
}

/// The shell round an app: what is down, the keyboard, and what the last frame could tap.
pub struct Shell<P: App> {
    pub app: P,
    fonts: Typography,
    legacy: Fonts,
    keys: Keyboard,
    typing: bool,
    hits: Vec<(Rect, P::Action)>,
    down: Option<Down<P::Action>>,
}

impl<P: App> Shell<P> {
    pub fn new(app: P) -> Self {
        Shell { app, fonts: Typography::load(), legacy: Fonts::faceplate(), keys: Keyboard::with_action("done"), typing: false, hits: Vec::new(), down: None }
    }

    pub fn draw(&mut self, cv: &mut Canvas) {
        let typing = self.app.field().is_some();
        if typing && !self.typing {
            self.keys = Keyboard::with_action("done");
            self.keys.stand();
            if self.app.field().is_some_and(|(t, _)| t.is_empty()) {
                self.keys.shift = Shift::Once;
            }
        }
        self.typing = typing;
        let (at, max) = self.app.scroll();
        *at = at.clamp(0.0, max.max(0.0));
        let held = self.down.as_ref().and_then(|d| d.action);
        let mut ui = Ui::new(cv, &self.fonts, held);
        self.app.draw(&mut ui);
        self.hits = std::mem::take(&mut ui.hits);
        if typing {
            self.keys.draw(cv, &self.legacy);
        }
        fp::home_indicator(cv);
    }

    /// What is on top is what was drawn last.
    fn at(&self, x: i32, y: i32) -> Option<P::Action> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, a)| *a)
    }

    fn press(&mut self, key: Key) {
        if key == Key::Go {
            return self.app.go();
        }
        if let Some((text, max)) = self.app.field() {
            self.keys.press(key, text, max);
        }
    }

    pub fn touch(&mut self, kind: u16, x: i32, y: i32) {
        if kind == device::TOUCH_DOWN {
            let on_keys = self.typing && y as f32 >= self.keys.top() * fp::SCALE;
            let action = if on_keys { None } else { self.at(x, y) };
            let from = *self.app.scroll().0;
            self.down = Some(Down { x, y, from, action, on_keys, scrolling: false });
        }
        let Some(down) = &mut self.down else { return };
        if down.on_keys {
            let context = self.app.field().map(|(t, _)| t.clone()).unwrap_or_default();
            for key in self.keys.touch(kind, x, y, &context) {
                self.press(key);
            }
        } else if kind == device::TOUCH_MOVE {
            let far = y - down.y;
            if far.abs() > SLOP || (x - down.x).abs() > SLOP * 2 {
                down.scrolling = true;
                down.action = None;
            }
            if down.scrolling {
                let (at, max) = self.app.scroll();
                *at = (down.from - far as f32 / fp::SCALE).clamp(0.0, max.max(0.0));
            }
        } else if kind == device::TOUCH_UP {
            let action = down.action;
            if action.is_some() && action == self.at(x, y) {
                fp::feel::haptic("tick");
                self.app.act(action.unwrap());
            }
        }
        if kind == device::TOUCH_UP {
            self.down = None;
        }
    }

    fn let_go(&mut self) {
        self.down = None;
        self.keys.cancel();
    }

    /// Whether something on the page changed by itself: a held key, a notice that is over.
    fn tick(&mut self) -> bool {
        let mut dirty = false;
        if self.typing {
            let (keys, redraw) = self.keys.tick();
            dirty = redraw || !keys.is_empty();
            for key in keys {
                self.press(key);
            }
        }
        let notice = self.app.notice();
        if notice.as_ref().is_some_and(|n| n.since.elapsed() >= NOTICE) {
            *notice = None;
            dirty = true;
        }
        dirty
    }

    fn wait(&mut self) -> Duration {
        // on the minute, so that the time shown is the time it is
        let mut wait = Duration::from_secs(60 - violet::time::now_utc().rem_euclid(60) as u64);
        if let Some(at) = self.keys.next_tick().filter(|_| self.typing) {
            wait = wait.min(at.saturating_duration_since(Instant::now()));
        }
        if let Some(n) = self.app.notice() {
            wait = wait.min(NOTICE.saturating_sub(n.since.elapsed()));
        }
        wait
    }

    pub fn run(mut self) {
        let mut screen = Screen::open().expect("no screen");
        let events = violet::events().expect("no events");
        let mut cv = screen.canvas();
        let mut dirty = true;
        let mut front = true;
        loop {
            dirty |= self.tick();
            if dirty && front {
                self.draw(&mut cv);
                screen.show_all(&cv);
                dirty = false;
            }
            let wait = if front { self.wait() } else { Duration::from_secs(3600) };
            let mut next = match events.recv_timeout(wait) {
                Ok(e) => Some(e),
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    self.app.wake();
                    dirty = true;
                    None
                }
            };
            // everything that has come in is handled before the next frame is drawn
            while let Some(e) = next {
                match e.kind {
                    device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP => {
                        // a tap is judged by the page it was made on
                        if e.kind == device::TOUCH_DOWN && dirty && front {
                            self.draw(&mut cv);
                        }
                        self.touch(e.kind, e.x, e.y);
                        dirty = true;
                    }
                    device::LIFECYCLE => match e.value {
                        device::QUIT => return,
                        device::FOCUS_LOST => {
                            self.let_go();
                            front = false;
                        }
                        device::FOCUS_GAINED => {
                            self.app.wake();
                            front = true;
                            dirty = true;
                        }
                        _ => {}
                    },
                    _ => {
                        if let Some(key) = keyboard::from_event(&e) {
                            self.press(key);
                            dirty = true;
                        }
                    }
                }
                next = events.try_recv().ok();
            }
        }
    }
}

/// The wall clock where the phone is (the city chosen in Settings), in minutes since 1970.
pub fn wall_minutes() -> i64 {
    let city = violet::sys("get time.city").trim().parse().unwrap_or(0);
    let utc = violet::time::now_utc();
    let east = violet::time::offset(violet::time::zone(city), utc).map_or(0, |o| o.seconds);
    (utc + east).div_euclid(60)
}

/// "Wed 23 Dec" for a day since 1970.
pub fn day_name(day: i64) -> String {
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (_, m, d) = violet::time::civil(day);
    format!("{} {d} {}", DAYS[(day + 3).rem_euclid(7) as usize], MONTHS[m as usize - 1])
}

/// Saves and reads back: `Journal` itself does not say when a write failed.
pub fn save_checked(app: &str, journal: &mut violet::store::Journal, text: &str) -> bool {
    journal.save_str(text);
    violet::store::Journal::new(app).load_str("") == text
}

/// Fields of a saved line hold no tab and no line break.
pub fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
pub mod testing {
    use super::*;

    /// Draws the page and, with VIOLET_PREVIEW set to a folder, writes it there as NAME.ppm.
    pub fn shot<P: App>(shell: &mut Shell<P>, name: &str) {
        let mut cv = Canvas::new(720, 1600);
        shell.draw(&mut cv);
        for (r, _) in &shell.hits {
            assert!(r.x0 >= 0 && r.x1 <= 720 && r.y1 <= 1488, "{name}: a target out of place, {:?}", (r.x0, r.y0, r.x1, r.y1));
        }
        if let Ok(dir) = std::env::var("VIOLET_PREVIEW") {
            let mut out = b"P6\n720 1600\n255\n".to_vec();
            for &p in cv.px.iter() {
                out.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            }
            std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
        }
    }

    /// Taps the middle of what does `a`, through the same path a finger takes.
    pub fn tap<P: App>(shell: &mut Shell<P>, a: P::Action) {
        let mut cv = Canvas::new(720, 1600);
        shell.draw(&mut cv);
        let r = shell.hits.iter().rev().find(|(_, b)| *b == a).expect("nothing to tap").0;
        let (x, y) = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
        // small keys stand on their row: aim at a point that is this action's
        let (x, y) = if shell.at(x, y) == Some(a) { (x, y) } else { (r.x0 + 30, y) };
        shell.touch(device::TOUCH_DOWN, x, y);
        shell.touch(device::TOUCH_UP, x, y);
    }
}
