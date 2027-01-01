//! The Agent surface (docs/app-sessions.md section 5): an app's live session on the Agent's own
//! screen, in purple (Violet's own screen stays black: the colour says who is listening). The
//! system draws everything here from the session's state (app_session.rs `View`); the app only
//! says what `show` holds, as text, never pixels, so it cannot pass for Violet. During an aside
//! Violet's black orb stands inside the purple frame with her name over it (on an app-surface
//! session the whole screen is black for it).
use super::{dust, fp, Activity, Agent, Canvas, Instant, Motion, Ring, Typography};
use crate::app_session::{Show, Surface, View};
use std::cell::Cell;

/// The session's ground: the same purple as the top edge's session tile (`SESSION_PURPLE`,
/// 0xFF7B3FE4, in apps/open/topedge/src/draw.rs), so the tile and this screen read as one.
pub const PURPLE: u32 = 0xFF7B_3FE4;
/// A plate on it (the show's panel, the cards), and a key: the purple darkened, so white
/// print keeps its contrast.
const PLATE: u32 = violet::rgb(0x5e, 0x2c, 0xb4);
const KEY: u32 = violet::rgb(0x52, 0x24, 0xa3);
const KEY_DOWN: u32 = violet::rgb(0x3f, 0x1a, 0x82);
const END: u32 = violet::rgb(0xd9, 0x3f, 0x4f);
const END_DOWN: u32 = violet::rgb(0xb3, 0x2f, 0x3e);
const INK: u32 = violet::rgb(0xff, 0xff, 0xff);
const INK_2: u32 = violet::rgb(0xd8, 0xcc, 0xee);
const INK_3: u32 = violet::rgb(0xa8, 0x97, 0xcc);
/// Violet's own, in an aside.
const BLACK: u32 = violet::rgb(0, 0, 0);
const BLACK_KEY: u32 = violet::rgb(0x26, 0x26, 0x2a);
const BLACK_KEY_DOWN: u32 = violet::rgb(0x3a, 0x3a, 0x40);

const M: f32 = 24.;
const W: f32 = 360. - 2. * M;
const HALF: f32 = (W - 8.) / 2.;
const OPEN_Y: f32 = 604.;
const KEYS_Y: f32 = 656.;
const SHOW_Y: f32 = 300.;
const SHOW_KEYS_Y: f32 = 376.;
const CARDS_Y: f32 = 428.;
const CARD_H: f32 = 48.;
const BACK_Y: f32 = 680.;
/// The purple frame round Violet's black, in an aside on the Agent surface.
const FRAME: f32 = 12.;

/// What a finger can press on the session's screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CallPress {
    Open,
    Mute,
    End,
    Key(usize),
    Orb,
    /// "Back to TITLE", in an aside.
    Back,
}

/// Where the moving parts stood when the screen was last drawn whole (logical px).
#[derive(Debug, Clone, Copy)]
pub struct CallDrawn {
    orb: (f32, f32, f32),
    ground: u32,
    /// A running timer's box.
    timer: Option<(f32, f32, f32, f32)>,
}

/// The ring, and what the last whole frame drew.
pub struct CallState {
    pub ring: std::cell::RefCell<Ring>,
    pub drawn: Cell<Option<CallDrawn>>,
}

impl Default for CallState {
    fn default() -> Self {
        CallState { ring: std::cell::RefCell::new(Ring::new(dust::FIRST_POINTS)), drawn: Cell::new(None) }
    }
}

/// The session's screen is what the Agent shows (an agent-surface session, or an aside).
pub fn shown(a: &Agent) -> bool {
    a.call_screen() && a.sheet.is_none()
}

fn utc_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// m:ss (h:mm:ss past an hour), rounded up so that it reads 0:00 only at the end.
pub fn clock(ms: u64) -> String {
    let s = ms.div_ceil(1000);
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// The orb's box: smaller when the app shows something under it.
fn orb_box(show: bool) -> (f32, f32, f32) {
    let side = if show { 112. } else { 160. };
    ((360. - side) / 2., if show { 104. } else { 150. }, side)
}

/// The orb's motion and tint for the session's phase.
fn orb_look(a: &Agent, v: &View) -> (dust::Mode, f32, u32) {
    if v.lost {
        return (dust::Mode::Idle, 0., INK_3);
    }
    if v.muted {
        return (dust::Mode::Idle, 0., INK_3);
    }
    match v.phase.as_str() {
        "speaking" => (dust::Mode::Speak, a.out_level, violet::rgb(0xff, 0xe2, 0xb0)),
        "thinking" => (dust::Mode::Think, 0., violet::rgb(0xcf, 0xbd, 0xff)),
        "user" => (dust::Mode::Listen, a.level, INK),
        "connecting" => (dust::Mode::Think, 0., INK_2),
        _ => (dust::Mode::Listen, a.level, INK),
    }
}

fn phase_word(v: &View) -> &'static str {
    if v.lost {
        return "Reconnecting…";
    }
    if v.muted {
        return "Muted";
    }
    match v.phase.as_str() {
        "speaking" => "Speaking",
        "thinking" => "Thinking",
        "user" => "Hearing you",
        "connecting" => "Connecting…",
        _ => "Listening",
    }
}

/// Violet's orb in an aside, and her word.
fn violet_look(a: &Agent) -> (dust::Mode, f32, &'static str) {
    if a.activity == Activity::Thinking {
        (dust::Mode::Think, 0., "Thinking")
    } else if a.speaking || a.activity == Activity::Speaking {
        (dust::Mode::Speak, a.out_level, "Speaking")
    } else {
        (dust::Mode::Listen, a.level, "Listening")
    }
}

fn key(cv: &mut Canvas, f: &Typography, (x, y, w, h): (f32, f32, f32, f32), word: &str, fill: u32, ink: u32) {
    fp::plate(cv, fp::bounds(x, y, w, h), fill);
    let style = fp::t().heading;
    let word = f.fit(style, word, w - 24.);
    f.label_mid(cv, style, &word, x, x + w, y + (h - style.line) / 2., ink);
}

fn show_keys(show: &Show) -> Vec<(f32, f32, f32, f32)> {
    let n = show.keys.len();
    (0..n).map(|i| if n == 1 { (M, SHOW_KEYS_Y, W, 44.) } else { (M + (HALF + 8.) * i as f32, SHOW_KEYS_Y, HALF, 44.) }).collect()
}

fn open_key() -> (f32, f32, f32, f32) {
    (M, OPEN_Y, W, 44.)
}
fn mute_key() -> (f32, f32, f32, f32) {
    (M, KEYS_Y, HALF, 56.)
}
fn end_key() -> (f32, f32, f32, f32) {
    (M + HALF + 8., KEYS_Y, HALF, 56.)
}
fn back_key() -> (f32, f32, f32, f32) {
    (M + 8., BACK_Y, W - 16., 52.)
}

fn inside((x, y, w, h): (f32, f32, f32, f32), px: f32, py: f32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

/// What is under a finger at (x, y) (logical px).
pub fn hit(a: &Agent, x: f32, y: f32) -> Option<CallPress> {
    let v = a.live.view()?;
    if v.aside {
        return inside(back_key(), x, y).then_some(CallPress::Back);
    }
    let show = v.show.as_ref();
    let (ox, oy, side) = orb_box(show.is_some());
    if inside((ox, oy, side, side), x, y) {
        return Some(CallPress::Orb);
    }
    if let Some(s) = show {
        if let Some(i) = show_keys(s).iter().position(|k| inside(*k, x, y)) {
            return Some(CallPress::Key(i));
        }
    }
    [(open_key(), CallPress::Open), (mute_key(), CallPress::Mute), (end_key(), CallPress::End)].into_iter().find(|(k, _)| inside(*k, x, y)).map(|(_, p)| p)
}

fn pressed(a: &Agent, p: CallPress) -> bool {
    a.call_press.is_some_and(|(q, _, _)| q == p)
}

/// The last lines of `text` that fit `rows` lines of `width`.
fn last_lines(f: &Typography, style: fp::Style, text: &str, width: f32, rows: usize) -> Vec<String> {
    let lines = fp::parts::wrap(f, style, text.trim(), width);
    let from = lines.len().saturating_sub(rows);
    lines[from..].to_vec()
}

/// The session's screen, whole.
pub fn draw(a: &Agent, cv: &mut Canvas, f: &Typography, now: Instant) {
    let Some(v) = a.live.view() else { return };
    if v.aside {
        return draw_aside(a, &v, cv, f, now);
    }
    cv.fill(cv.bounds(), PURPLE);
    let title = a.app_title.as_str();
    // the app's sign: its initial on a tile, and its title
    fp::tile(cv, fp::bounds(M, 48., 40., 40.), KEY);
    let initial: String = title.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    f.label_mid(cv, fp::t().title, &initial, M, M + 40., 48. + (40. - fp::t().title.line) / 2., INK);
    f.label(cv, fp::t().title, &f.fit(fp::t().title, title, W - 52.), M + 52., 46., INK);
    f.label(cv, fp::t().caption, phase_word(&v), M + 52., 72., INK_2);
    // the orb
    let show = v.show.as_ref();
    let (ox, oy, side) = orb_box(show.is_some());
    let (mode, level, ink) = orb_look(a, &v);
    {
        let mut ring = a.composer.call.ring.borrow_mut();
        ring.step(mode, level, now);
        ring.paint(cv, ox, oy, side, ink);
    }
    // captions: the user's last words, then the coach's as heard
    let top = oy + side + 16.;
    let rows = if show.is_some() { 2 } else { 5 };
    let mut y = top;
    if !v.user.trim().is_empty() {
        let style = fp::t().label;
        let line = f.fit(style, v.user.trim(), W);
        f.label(cv, style, &line, M, y, if v.user_final { INK_2 } else { INK_3 });
        y += style.line + 4.;
    }
    if !v.coach.trim().is_empty() {
        let style = fp::t().body;
        for line in last_lines(f, style, &v.coach, W, rows) {
            f.label(cv, style, &line, M, y, INK);
            y += style.line;
        }
    }
    // what the app shows
    let mut timer_box = None;
    if let Some(s) = show {
        fp::tile(cv, fp::bounds(M, SHOW_Y, W, 68.), PLATE);
        let mut right = M + W - 16.;
        if let Some(t) = &s.timer {
            let style = fp::t().readout_sm;
            let text = clock(t.left_ms(utc_ms()));
            let w = f.width(style, "00:00").max(f.width(style, &text));
            let b = (right - w, SHOW_Y + 8., w, 52.);
            draw_timer(cv, f, b, &text, &t.label);
            if t.paused_ms.is_none() {
                timer_box = Some(b);
            }
            right -= w + 12.;
        }
        f.label(cv, fp::t().heading, &f.fit(fp::t().heading, &s.title, right - M - 16.), M + 16., SHOW_Y + 12., INK);
        f.label(cv, fp::t().label, &f.fit(fp::t().label, &s.line, right - M - 16.), M + 16., SHOW_Y + 38., INK_2);
        for (i, b) in show_keys(s).into_iter().enumerate() {
            let down = pressed(a, CallPress::Key(i));
            key(cv, f, b, &s.keys[i].1, if down { KEY_DOWN } else { KEY }, INK);
        }
        let cards_y = if s.keys.is_empty() { SHOW_KEYS_Y } else { CARDS_Y };
        for (i, (t, l)) in s.cards.iter().enumerate() {
            let cy = cards_y + (CARD_H + 4.) * i as f32;
            fp::plate(cv, fp::bounds(M, cy, W, CARD_H), PLATE);
            f.label(cv, fp::t().label, &f.fit(fp::t().label, t, W - 32.), M + 16., cy + 6., INK);
            f.label(cv, fp::t().caption, &f.fit(fp::t().caption, l, W - 32.), M + 16., cy + 26., INK_2);
        }
    }
    // the keys of the session: the app, the microphone, the end
    key(cv, f, open_key(), &format!("Open {title}"), if pressed(a, CallPress::Open) { KEY_DOWN } else { KEY }, INK);
    key(cv, f, mute_key(), if v.muted { "Unmute" } else { "Mute" }, if pressed(a, CallPress::Mute) { KEY_DOWN } else { KEY }, INK);
    key(cv, f, end_key(), "End", if pressed(a, CallPress::End) { END_DOWN } else { END }, INK);
    fp::home_indicator(cv);
    a.composer.call.drawn.set(Some(CallDrawn { orb: (ox, oy, side), ground: PURPLE, timer: timer_box }));
}

fn draw_timer(cv: &mut Canvas, f: &Typography, (x, y, w, _): (f32, f32, f32, f32), text: &str, label: &str) {
    let style = fp::t().readout_sm;
    f.label_end(cv, style, text, x + w, y, INK);
    let cap = fp::t().caption;
    f.label_end(cv, cap, &f.fit(cap, label, 120.), x + w, y + style.line, INK_2);
}

/// An aside: Violet's black inside the purple frame (all black on an app-surface session).
fn draw_aside(a: &Agent, v: &View, cv: &mut Canvas, f: &Typography, now: Instant) {
    let framed = v.surface == Surface::Agent;
    cv.fill(cv.bounds(), if framed { PURPLE } else { BLACK });
    if framed {
        cv.round_rect(fp::bounds(FRAME, 36., 360. - 2. * FRAME, 800. - 36. - FRAME - 12.), 28. * fp::SCALE, BLACK);
    }
    f.label_mid(cv, fp::t().title, "Violet", 0., 360., 96., INK);
    let (mode, level, word) = violet_look(a);
    let (side, oy) = (160., 160.);
    let ox = (360. - side) / 2.;
    {
        let mut ring = a.composer.call.ring.borrow_mut();
        ring.step(mode, level, now);
        ring.paint(cv, ox, oy, side, INK);
    }
    f.label_mid(cv, fp::t().caption, word, 0., 360., oy + side + 16., violet::rgb(0xb8, 0xb8, 0xc0));
    let (told, _) = a.said.told();
    let words = if !told.trim().is_empty() { told } else { a.partial.clone().unwrap_or_default() };
    let mut y = oy + side + 48.;
    for line in last_lines(f, fp::t().body, &words, W - 16., 6) {
        f.label(cv, fp::t().body, &line, M + 8., y, INK);
        y += fp::t().body.line;
    }
    key(cv, f, back_key(), &format!("Back to {}", a.app_title), if pressed(a, CallPress::Back) { BLACK_KEY_DOWN } else { BLACK_KEY }, INK);
    a.composer.call.drawn.set(Some(CallDrawn { orb: (ox, oy, side), ground: BLACK, timer: None }));
}

/// What moves: the orb, and a running timer; Parts once the screen was drawn whole.
pub fn motion(a: &Agent) -> Motion {
    let Some(d) = a.composer.call.drawn.get() else { return Motion::Whole };
    if a.live.view().is_some_and(|v| v.aside) != (d.ground == BLACK) {
        return Motion::Whole;
    }
    if a.composer.call.ring.borrow().lively() || d.timer.is_some() { Motion::Parts } else { Motion::Still }
}

/// The orb and the timer alone, over the last whole frame.
pub fn parts(a: &Agent, cv: &mut Canvas, f: &Typography, now: Instant) -> Option<Vec<violet::Rect>> {
    let d = a.composer.call.drawn.get()?;
    let v = a.live.view()?;
    let (mode, level, ink) = if v.aside { let (m, l, _) = violet_look(a); (m, l, INK) } else { orb_look(a, &v) };
    let (ox, oy, side) = d.orb;
    let square = fp::bounds(ox, oy, side, side);
    cv.set_clip(square);
    cv.fill(square, d.ground);
    {
        let mut ring = a.composer.call.ring.borrow_mut();
        ring.step(mode, level, now);
        ring.paint(cv, ox, oy, side, ink);
    }
    cv.reset_clip();
    let mut out = vec![square];
    if let (Some(b), Some(t)) = (d.timer, v.show.as_ref().and_then(|s| s.timer.as_ref())) {
        let (x, y, w, h) = b;
        let r = fp::bounds(x - 4., y, w + 4., h);
        cv.set_clip(r);
        cv.fill(r, PLATE);
        draw_timer(cv, f, b, &clock(t.left_ms(utc_ms())), &t.label);
        cv.reset_clip();
        out.push(r);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_clock_reads_minutes_and_seconds_and_zero_only_at_the_end() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(1), "0:01");
        assert_eq!(clock(90_000), "1:30");
        assert_eq!(clock(3_661_000), "1:01:01");
    }

    /// The purple screen as it draws: `AGENT_SCREEN_OUT=dir cargo test -p agent pictures_of_the_session`
    /// writes dir/session-*.ppm.
    #[test]
    fn pictures_of_the_session_screen() {
        let _look = super::super::classic();
        let f = Typography::load();
        let scenes: [(&str, fn(&mut Agent, u64)); 3] = [
            ("session-show", |a, conn| {
                a.live.test_from_app(conn, json!({"t": "show", "title": "Bench press", "line": "Set 3 of 5 · 60 kg",
                    "timer": {"label": "Rest", "end_ms": utc_ms() + 75_000},
                    "keys": [{"id": "done", "label": "Set done"}, {"id": "skip", "label": "Skip"}],
                    "cards": [{"title": "Set 2", "line": "8 reps at 60 kg"}, {"title": "Set 1", "line": "10 reps at 55 kg"}]}));
            }),
            ("session-plain", |_, _| {}),
            ("session-aside", |a, _| {
                a.begin_aside();
                a.said.text("Sure. Your next meeting is at three.");
            }),
        ];
        for (scene, set) in scenes {
            let mut a = crate::tests::connected_agent().0;
            a.live = crate::app_session::tests::hub(&[]);
            crate::app_session::tests::online(&a.live);
            let (conn, _app) = a.live.test_open_agent("trainer");
            a.pump_live();
            a.app_title = "Trainer".into();
            let id = json!(crate::app_session::tests::current_id(&a.live));
            a.live.from_mac(&json!({"t": "live_state", "id": id, "phase": "speaking"}));
            a.live.from_mac(&json!({"t": "live_user", "id": id, "text": "Done, that was eight.", "final": true}));
            a.live.from_mac(&json!({"t": "live_coach", "id": id, "text": "Nice work. Rest for a minute and fifteen, then the fourth set.", "final": true, "heard": true}));
            set(&mut a, conn);
            assert!(shown(&a), "{scene}");
            let mut cv = Canvas::new(720, 1600);
            draw(&a, &mut cv, &f, Instant::now());
            assert_eq!(cv.get(4, 400), PURPLE, "{scene}: the purple ground (the frame in an aside)");
            if scene == "session-aside" {
                assert_eq!(cv.get(60, 1400), BLACK, "Violet's black inside the frame");
            }
            picture(&cv, scene);
        }
    }

    fn picture(cv: &Canvas, scene: &str) {
        let Ok(dir) = std::env::var("AGENT_SCREEN_OUT") else { return };
        let mut ppm = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
        for y in 0..cv.h as i32 {
            for x in 0..cv.w as i32 {
                let p = cv.get(x, y);
                ppm.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            }
        }
        std::fs::write(std::path::Path::new(&dir).join(format!("{scene}.ppm")), ppm).unwrap();
    }

    #[test]
    fn the_keys_and_the_orb_are_where_they_are_drawn() {
        let mut a = crate::tests::connected_agent().0;
        a.live = crate::app_session::tests::hub(&[]);
        crate::app_session::tests::online(&a.live);
        let (conn, _app) = a.live.test_open_agent("trainer");
        a.pump_live();
        a.live.test_from_app(conn, json!({"t": "show", "title": "x", "keys": [{"id": "done", "label": "Done"}, {"id": "skip", "label": "Skip"}]}));
        assert_eq!(hit(&a, 100., SHOW_KEYS_Y + 10.), Some(CallPress::Key(0)));
        assert_eq!(hit(&a, 300., SHOW_KEYS_Y + 10.), Some(CallPress::Key(1)));
        assert_eq!(hit(&a, 180., OPEN_Y + 10.), Some(CallPress::Open));
        assert_eq!(hit(&a, 60., KEYS_Y + 10.), Some(CallPress::Mute));
        assert_eq!(hit(&a, 300., KEYS_Y + 10.), Some(CallPress::End));
        assert_eq!(hit(&a, 180., 160.), Some(CallPress::Orb));
        a.begin_aside();
        assert_eq!(hit(&a, 180., BACK_Y + 10.), Some(CallPress::Back));
        assert_eq!(hit(&a, 300., KEYS_Y + 10.), None, "only Back in an aside");
    }
}
