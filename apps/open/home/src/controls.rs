//! A pull from the right end of the status band. Display hands off a downward
//! drag after the band has ruled out a tap. The rest of Home still pulls search.
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};
use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::faceplate::{self as fp, spring::{spring, Motion, Tracker}, Typography};
use violet::{Canvas, Event, Events, Screen};

const HEIGHT: f32 = 324.0;
const SHADOW: f32 = 5.0;
const LEFT: f32 = 12.0;
const WIDTH: f32 = 336.0;
const TILE_Y: f32 = 96.0;
const TILE_W: f32 = 108.0;
const BAR_Y: f32 = 230.0;
const POLL: Duration = Duration::from_millis(250);

pub fn begins(e: &Event) -> bool {
    e.kind == TOUCH_DOWN && (fp::px(240.0)..violet::W as i32).contains(&e.x) && (0..fp::px(36.0)).contains(&e.y)
}

#[derive(Default, Clone, Copy, PartialEq, Debug)]
struct State {
    wifi: Option<bool>,
    bluetooth: Option<bool>,
    level: Option<u8>,
    light: Option<u8>,
}

impl State {
    fn read(answer: &str) -> Self {
        let fields = violet::fields(answer);
        let number = |key: &str, max| fields.get(key)?.parse::<u8>().ok().filter(|&v| v <= max);
        Self {
            wifi: number("wifi", 1).map(|v| v == 1),
            bluetooth: number("bluetooth", 1).map(|v| v == 1),
            level: number("volume", 15),
            light: number("brightness", 100),
        }
    }

    fn mute(&mut self, restore: &mut u8, sys: impl FnOnce(&str) -> String) -> bool {
        let answer = sys(&format!("controls mute {restore}"));
        self.level = Self::read(&answer).level;
        let fields = violet::fields(&answer);
        if let Some(saved) = fields.get("restore").and_then(|v| v.parse().ok()).filter(|v| (1..=15).contains(v)) {
            *restore = saved;
        }
        self.level.is_some()
    }

    fn brightness(&mut self, value: u8, sys: impl FnOnce(&str) -> String) -> bool {
        let old = self.light;
        self.light = Self::read(&sys(&format!("controls brightness {value}"))).light;
        old.zip(self.light).is_some_and(|(old, new)| detent(old, new))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit { Pull, Close, Wifi, Bluetooth, Mute, Light }

fn hit(x: f32, y: f32) -> Hit {
    if y >= HEIGHT || x >= 300.0 && (40.0..88.0).contains(&y) {
        return Hit::Close;
    }
    if (TILE_Y..TILE_Y + 96.0).contains(&y) {
        for (i, tile) in [Hit::Wifi, Hit::Bluetooth, Hit::Mute].into_iter().enumerate() {
            let left = LEFT + i as f32 * (TILE_W + 6.0);
            if (left..left + TILE_W).contains(&x) { return tile; }
        }
    }
    if (LEFT..LEFT + WIDTH).contains(&x) && (BAR_Y..BAR_Y + 64.0).contains(&y) {
        return Hit::Light;
    }
    Hit::Pull
}

/// Keep the existing setting under the finger on a drag. A tap sets the absolute value.
fn level(start: u8, x: f32, dx: f32, tap: bool) -> u8 {
    let pct = if tap { (x - LEFT) * 100.0 / WIDTH } else { start as f32 + dx * 100.0 / WIDTH };
    pct.round().clamp(5.0, 100.0) as u8
}

fn detent(old: u8, new: u8) -> bool {
    [25, 50, 75, 100].into_iter().any(|p| old < p && p <= new || old > p && p >= new)
}

struct Finger {
    x: f32,
    y: f32,
    start: f32,
    level: Option<u8>,
    target: Hit,
    moved: bool,
    tracker: Tracker,
}

#[derive(Default)]
struct Shade {
    position: Motion,
    finger: Option<Finger>,
    state: State,
}

#[derive(Debug, PartialEq)]
enum Action { Wifi, Bluetooth, Mute, Light(u8) }

impl Shade {
    fn release(&mut self, speed: f32, reduced: bool) {
        // Project just the next 100 ms. Preserve the measured speed when handing the
        // gesture to the spring, even when the destination is back where it began.
        let velocity = speed.clamp(-2400.0, 2400.0);
        let y = self.position.value;
        let target = if y >= 8.0 && y + velocity * 0.10 >= HEIGHT / 2.0 { HEIGHT } else { 0.0 };
        if reduced { self.position.set(target); } else { self.position.to(target, velocity); }
    }

    fn touch(&mut self, e: Event, reduced: bool) -> Option<Action> {
        let (x, y) = (e.x as f32 / fp::SCALE, e.y as f32 / fp::SCALE);
        let stamp = fp::scroll::stamp(e.t_us, Instant::now());
        if e.kind == TOUCH_DOWN {
            let start = self.position.value.clamp(0.0, HEIGHT);
            let target = if self.position.moving() || start < HEIGHT { Hit::Pull } else { hit(x, y) };
            self.position.set(start);
            let mut tracker = Tracker::default();
            tracker.start(stamp, x, y);
            self.finger = Some(Finger { x, y, start, level: self.state.light, target, moved: false, tracker });
            return None;
        }
        let mut finger = self.finger.take()?;
        finger.tracker.add(stamp, x, y);
        let (dx, dy) = (x - finger.x, y - finger.y);
        if !finger.moved && dx.hypot(dy) > 6.0 {
            finger.moved = true;
            // A dismissal can begin over the slider. Once a horizontal scrub has
            // started, though, moving off the track must not steal it.
            if dy.abs() > dx.abs() {
                finger.target = Hit::Pull;
            }
        }
        let up = e.kind == TOUCH_UP;
        let mut action = None;
        if finger.target == Hit::Light {
            if let Some(initial) = finger.level {
                let pct = level(initial, x, dx, up && !finger.moved);
                if (finger.moved || up) && self.state.light != Some(pct) {
                    action = Some(Action::Light(pct));
                }
            }
        } else if finger.target == Hit::Pull {
            self.position.set((finger.start + dy).clamp(0.0, HEIGHT));
            if up { self.release(finger.tracker.velocity().1, reduced); }
        } else if up && !finger.moved && hit(x, y) == finger.target {
            action = match finger.target {
                Hit::Wifi if self.state.wifi.is_some() => Some(Action::Wifi),
                Hit::Bluetooth if self.state.bluetooth.is_some() => Some(Action::Bluetooth),
                Hit::Mute if self.state.level.is_some() => Some(Action::Mute),
                Hit::Close => {
                    if reduced { self.position.set(0.0); } else { self.position.to(0.0, 0.0); }
                    None
                }
                _ => None,
            };
        }
        if !up { self.finger = Some(finger); }
        action
    }

    fn draw(&self, cv: &mut Canvas, fonts: &Typography) {
        let (g, b, t) = (fp::g(), fp::b(), fp::t());
        let y = fp::snap(self.position.value.clamp(0.0, HEIGHT) - HEIGHT);
        let held = self.finger.as_ref().map(|f| f.target);
        let panel = fp::bounds(0.0, y - 24.0, 360.0, HEIGHT + 24.0);
        let shadow = fp::bounds(0.0, y - 24.0 + SHADOW, 360.0, HEIGHT + 24.0);
        cv.round_rect_alpha(shadow, fp::look().corner.tile * fp::SCALE, 0xff00_0000, 0.09);
        fp::tile(cv, panel, g.chassis);
        fonts.label(cv, t.title, "Quick controls", 20.0, y + 52.0, g.ink_1);
        fp::icon(cv, "close", 312.0, y + 52.0, 24.0, g.ink_1);
        let wifi = match self.state.wifi { Some(true) => "Joined", Some(false) => "Offline", None => "Unavailable" };
        let bt = match self.state.bluetooth { Some(true) => "On", Some(false) => "Off", None => "Unavailable" };
        let muted = self.state.level == Some(0);
        let sound = self.state.level.map_or("Unavailable".into(), |level| format!("{}%", (level as u32 * 100 + 7) / 15));
        for (i, (key, icon, title, status)) in [
            (Hit::Wifi, "wifi", "Wi-Fi", wifi),
            (Hit::Bluetooth, "bluetooth", "Bluetooth", bt),
            (Hit::Mute, if muted { "volume-off" } else { "volume" }, if muted { "Unmute" } else { "Mute" }, sound.as_str()),
        ].into_iter().enumerate() {
            let x = LEFT + i as f32 * (TILE_W + 6.0);
            let top = y + TILE_Y;
            let pressed = held == Some(key);
            let (fill, ink, soft) = if key == Hit::Mute && muted {
                (if pressed { b.accent_pressed } else { b.accent }, b.on_accent, b.on_accent)
            } else {
                (if pressed { b.key_pressed } else { b.key }, b.ink_1, b.ink_2)
            };
            fp::tile(cv, fp::bounds(x, top, TILE_W, 96.0), fill);
            fp::icon(cv, icon, x + 10.0, top + 10.0, 24.0, ink);
            if key != Hit::Mute {
                fp::icon(cv, "chevron-right", x + TILE_W - 26.0, top + 12.0, 16.0, soft);
            }
            fonts.label(cv, t.label, &fonts.fit(t.label, title, TILE_W - 20.0), x + 10.0, top + 43.0, ink);
            fonts.label(cv, t.caption, &fonts.fit(t.caption, status, TILE_W - 20.0), x + 10.0, top + 67.0, soft);
        }
        fonts.label(cv, t.label, "Brightness", 20.0, y + 202.0, g.ink_2);
        let light = self.state.light.map_or("—".into(), |v| v.to_string());
        let share = self.state.light.unwrap_or(0) as f32 / 100.0;
        if fp::studio::on() {
            fp::studio::slider(cv, fonts, LEFT, y + BAR_Y, WIDTH, share, &format!("{light}%"), Some("sun"), 0.0, 0.0);
        } else {
            fp::parts::slider(cv, fonts, LEFT, y + BAR_Y, WIDTH, share, &light, "%", "sun");
        }
        cv.round_rect(fp::bounds(154.0, y + 307.0, 52.0, 4.0), fp::SCALE * 2.0, g.ink_3);
    }
}

/// Keep the pixels under the panel and give Home the first non-touch event unmodified.
/// No foreground change, power press, system prompt or app-list change waits for dismissal.
pub fn run(first: Event, events: &Events, cv: &mut Canvas, screen: &mut Screen, restore: &mut u8) -> Option<Event> {
    let rows = fp::px(HEIGHT + SHADOW);
    let area = violet::Rect::new(0, 0, violet::W as i32, rows);
    let mut under = Canvas::new(violet::W, rows as usize);
    under.copy_rows(cv, 0, rows);
    let fonts = Typography::load();
    let reduced = fp::look().is("reduce", "on");
    let mut shade = Shade { state: State::read(&violet::sys("controls")), ..Shade::default() };
    shade.touch(first, reduced);
    let mut poll = Instant::now() + POLL;
    let mut settings = None;
    let deferred = loop {
        let mut wait = poll.saturating_duration_since(Instant::now());
        if shade.position.moving() { wait = wait.min(violet::frame::due()); }
        let event = events.recv_timeout(wait);
        let idle = matches!(event, Err(RecvTimeoutError::Timeout));
        match event {
            Ok(e) if matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) => {
                match shade.touch(e, reduced) {
                    Some(action @ (Action::Wifi | Action::Bluetooth)) => {
                        settings = Some(action);
                        break None;
                    }
                    Some(Action::Mute) => {
                        if shade.state.mute(restore, violet::sys) { violet::haptic("commit"); }
                    }
                    Some(Action::Light(value)) => {
                        if shade.state.brightness(value, violet::sys) { violet::haptic("tick"); }
                    }
                    None => {}
                }
            }
            Ok(other) => break Some(other),
            Err(RecvTimeoutError::Disconnected) => break None,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        if now >= poll {
            poll = now + POLL;
            let live = State::read(&violet::sys("controls"));
            if idle && live == shade.state && !shade.position.moving() { continue; }
            shade.state = live;
        }
        shade.position.advance(violet::frame::time(), &spring(0.32, 0.94), 0.25);
        if shade.finger.is_none() && !shade.position.moving() && shade.position.value == 0.0 { break None; }
        cv.copy_rows(&under, 0, rows);
        shade.draw(cv, &fonts);
        screen.show(cv, area);
    };
    cv.copy_rows(&under, 0, rows);
    screen.show(cv, area);
    if let Some(action) = settings {
        // Wi-Fi and Bluetooth share a radio that stays powered. Only Settings may
        // change networks or manage bonds. Bluetooth has no deep link on this build.
        if action == Action::Wifi { let _ = violet::sys("set ui.settings wifi"); }
        let _ = violet::sys("open /apps/settings");
    }
    deferred
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: u16, x: f32, y: f32, ms: u64) -> Event {
        Event { kind, t_us: 1_000_000 + ms * 1000, x: fp::px(x), y: fp::px(y), code: 0, value: 0 }
    }

    fn opened() -> Shade {
        Shade {
            position: Motion::at(HEIGHT),
            state: State::read("wifi=1 bluetooth=0 volume=10 brightness=50"),
            finger: None,
        }
    }

    #[test]
    fn only_the_top_right_down_starts_controls_and_a_short_pull_returns_home() {
        let start = event(TOUCH_DOWN, 290.0, 18.0, 0);
        assert!(begins(&start));
        assert!(!begins(&event(TOUCH_DOWN, 180.0, 18.0, 0)));
        assert!(!begins(&event(TOUCH_DOWN, 290.0, 36.0, 0)));
        assert!(!begins(&event(TOUCH_MOVE, 290.0, 18.0, 0)));
        let mut shade = Shade::default();
        shade.touch(start, true);
        shade.touch(event(TOUCH_MOVE, 290.0, 52.0, 90), true);
        assert_eq!(shade.position.value, 34.0);
        shade.touch(event(TOUCH_UP, 290.0, 52.0, 150), true);
        assert_eq!(shade.position.value, 0.0);
        assert!(!shade.position.moving());
    }

    #[test]
    fn a_flick_can_cross_the_halfway_threshold_in_either_direction() {
        let mut shade = Shade::default();
        for (start, speed, goal) in [
            (161.0, 0.0, 0.0), (162.0, 0.0, HEIGHT), (94.0, 900.0, HEIGHT),
            (225.0, -900.0, 0.0), (3.0, 2200.0, 0.0),
        ] {
            shade.position.set(start);
            shade.release(speed, false);
            assert_eq!(shade.position.target, goal);
            assert_eq!(shade.position.velocity, speed);
            for _ in 0..60 { shade.position.step(1.0 / 60.0, &spring(0.32, 0.94), 0.25); }
            assert_eq!(shade.position.value, goal);
            assert!(!shade.position.moving());
        }
    }

    #[test]
    fn a_swipe_from_a_tile_closes_without_toggling_or_tapping_home() {
        let mut shade = opened();
        shade.touch(event(TOUCH_DOWN, 280.0, 125.0, 0), true);
        assert_eq!(shade.touch(event(TOUCH_MOVE, 280.0, 65.0, 25), true), None);
        assert_eq!(shade.touch(event(TOUCH_UP, 280.0, 25.0, 50), true), None);
        assert_eq!(shade.position.value, 0.0);
        for (x, action) in [(60.0, Action::Wifi), (171.0, Action::Bluetooth), (281.0, Action::Mute)] {
            let mut shade = opened();
            shade.touch(event(TOUCH_DOWN, x, 130.0, 0), true);
            assert_eq!(shade.touch(event(TOUCH_UP, x, 130.0, 10), true), Some(action));
        }
        let mut shade = opened();
        shade.touch(event(TOUCH_DOWN, 160.0, 550.0, 0), true);
        shade.touch(event(TOUCH_UP, 160.0, 550.0, 10), true);
        assert_eq!(shade.position.value, 0.0);
    }

    #[test]
    fn brightness_follows_delta_and_ticks_only_on_confirmed_quarters() {
        let mut dismiss = opened();
        dismiss.touch(event(TOUCH_DOWN, 40.0, 250.0, 0), true);
        assert_eq!(dismiss.touch(event(TOUCH_UP, 50.0, 40.0, 100), true), None);
        assert_eq!(dismiss.position.value, 0.0);
        let mut shade = opened();
        assert_eq!(shade.touch(event(TOUCH_DOWN, 40.0, 250.0, 0), true), None);
        assert_eq!(shade.touch(event(TOUCH_MOVE, 124.0, 250.0, 15), true), Some(Action::Light(75)));
        assert!(!shade.state.brightness(75, |cmd| { assert_eq!(cmd, "controls brightness 75"); "brightness=74".into() }));
        assert!(shade.state.brightness(76, |_| "brightness=76".into()));
        assert!(!shade.state.brightness(77, |_| "brightness=77".into()));
        assert!(!shade.state.brightness(100, |_| "error".into()));
        assert_eq!(shade.state.light, None);
        for q in [25, 50, 75, 100] {
            assert!(detent(q - 1, q));
            assert!(!detent(q, q));
            assert!(!detent(q, q - 1));
        }
        assert!(detent(51, 49));
        assert_eq!(level(50, 60.0, -210.0, false), 5);
        assert_eq!(level(50, 360.0, 265.0, false), 100);
        assert_eq!(level(70, 96.0, 0.0, true), 25);
    }

    #[test]
    fn mute_restores_the_live_level_and_a_refusal_never_claims_success() {
        let mut state = opened().state;
        let mut restore = 8;
        assert!(state.mute(&mut restore, |cmd| { assert_eq!(cmd, "controls mute 8"); "volume=0 restore=12".into() }));
        assert_eq!((state.level, restore), (Some(0), 12));
        assert!(state.mute(&mut restore, |cmd| { assert_eq!(cmd, "controls mute 12"); "volume=12 restore=12".into() }));
        assert_eq!(state.level, Some(12));
        assert!(!state.mute(&mut restore, |_| "error not allowed".into()));
        assert_eq!(state.level, None);
        assert_eq!(State::read("error"), State::default());
    }

    #[test]
    fn the_shade_redraws_in_both_designs_and_restores_the_exact_home_pixels() {
        let _held = fp::look::hold_worn();
        let fonts = Typography::load();
        for form in ["faceplate", "studio"] {
            fp::look::wear(fp::look::settings_from(&[("form", form), ("theme", if form == "studio" { "studio" } else { "ivory" })]));
            let state = crate::pull::tests::state();
            let mut home = crate::bento::Home::new();
            home.arrange_for(&state.apps, &state);
            let mut cv = Canvas::new(violet::W, violet::H);
            let all = cv.bounds();
            home.draw(&mut cv, &violet::Fonts::faceplate(), &state, all);
            let base = cv.px.to_vec();
            let rows = fp::px(HEIGHT + SHADOW);
            let mut saved = Canvas::new(violet::W, rows as usize);
            saved.copy_rows(&cv, 0, rows);
            let mut shade = opened();
            shade.draw(&mut cv, &fonts);
            let shown = cv.px.to_vec();
            if let Some(dir) = std::env::var_os("VIOLET_CONTROLS_CAPTURE") {
                let bytes: Vec<u8> = cv.px.iter().flat_map(|p| p.to_le_bytes()).collect();
                std::fs::write(std::path::PathBuf::from(dir).join(format!("{form}.bgra")), bytes).unwrap();
            }
            shade.state.level = Some(0);
            shade.draw(&mut cv, &fonts);
            assert!(shown != cv.px[..]);
            cv.copy_rows(&saved, 0, rows);
            assert!(base == cv.px[..]);
        }
        fp::look::wear(fp::look::Settings::default());
    }
}
