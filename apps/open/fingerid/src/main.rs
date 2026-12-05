//! Finger ID: live Level 1 capacitive side-button tester & Level 2 in-TrustZone
//! fingerprint enrollment / identification app for Moto G Play 2024 (fogona).
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use violet::device::{KEY_DOWN, KEY_FINGER, KEY_UP, TOUCH_DOWN, TOUCH_UP};
use violet::{rgb, Canvas, Color, Fonts, Rect, Screen, H, HOME_BOX, W};

// The look's own tones, light or dark (Settings > Colours): the screen's ground, boxes with no
// line round them, the strong key for the one main action, the fault key for clearing.
struct Pal { bg: Color, card: Color, hero: Color, ink: Color, muted: Color, main: Color, good: Color, amber: Color, danger: Color, pill: Color, white: Color, quiet: Color, dim: Color }

fn pal() -> Pal {
    let (g, b) = (violet::faceplate::g(), violet::faceplate::b());
    Pal {
        bg: g.chassis,
        card: b.key,
        hero: b.strong,
        ink: b.ink_1,
        muted: b.ink_2,
        main: b.accent,
        good: b.active,
        amber: b.caution,
        danger: b.fault,
        pill: b.level_soft,
        white: b.on_strong,
        quiet: b.on_strong_2,
        dim: b.strong_well,
    }
}

const BTN_ENROL: Rect = Rect::new(40, 1010, 348, 1110);
const BTN_IDENT: Rect = Rect::new(372, 1010, 680, 1110);
const BTN_CANCEL: Rect = Rect::new(40, 1136, 348, 1236);
const BTN_CLEAR: Rect = Rect::new(372, 1136, 680, 1236);

fn bio_cmd(cmd: &str) -> Option<String> {
    let mut f = OpenOptions::new().read(true).write(true).open("/dev/violet/bio").ok()?;
    f.write_all(format!("{cmd}\n").as_bytes()).ok()?;
    let mut buf = [0u8; 1024];
    let n = f.read(&mut buf).unwrap_or(0);
    Some(String::from_utf8_lossy(&buf[..n]).trim().to_string())
}

#[derive(Default)]
struct State {
    bio_available: bool,
    hwid: String,
    svc_state: String,
    touch_down: bool,
    taps: u32,
    holds: u32,
    last_hold_ms: u32,
    enrolled: u32,
    ids: String,
    op_status: String,
    enrol_rem: u32,
    enrol_steps: u32,
    last_id: u32,
    score: u32,
    db_bytes: u32,
    db_saved: bool,
    km_ready: bool,
    hat_ready: bool,
    event_seq: u32,
    err: String,
    banner: String,
    log_lines: Vec<String>,
}

impl State {
    fn push_log(&mut self, msg: String) {
        violet::log(&format!("fingerid: {msg}"));
        if self.log_lines.len() >= 5 {
            self.log_lines.remove(0);
        }
        self.log_lines.push(msg);
    }

    fn poll_bio(&mut self) {
        let Some(raw) = bio_cmd("status") else {
            self.bio_available = false;
            return;
        };
        self.bio_available = true;
        let f: HashMap<String, String> = violet::fields(&raw);
        let get = |k: &str, d: &str| f.get(k).map(|s| s.as_str()).unwrap_or(d).to_string();
        let get_u = |k: &str| f.get(k).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);

        self.hwid = get("hwid", "0x0");
        self.svc_state = get("state", "off");
        self.enrolled = get_u("enrolled");
        self.ids = get("ids", "-");
        let prev_op = self.op_status.clone();
        let prev_ev = self.event_seq;
        self.op_status = get("op_status", "idle");
        self.enrol_rem = get_u("rem");
        self.enrol_steps = get_u("steps");
        self.last_id = get_u("last_id");
        self.score = get_u("score");
        self.db_bytes = get_u("db_bytes");
        self.db_saved = get_u("saved") != 0;
        self.km_ready = get_u("km") != 0;
        self.hat_ready = get_u("hat") != 0;
        self.event_seq = get_u("event_seq");
        self.err = get("err", "0x0");

        if self.op_status != prev_op || (prev_ev != 0 && self.event_seq != prev_ev) {
            match self.op_status.as_str() {
                "done" => {
                    self.banner = if self.last_id != 0 {
                        format!("Enrolled finger #{}", self.last_id)
                    } else {
                        "Operation completed".into()
                    };
                    self.push_log(self.banner.clone());
                }
                "match" => {
                    self.banner = format!("MATCHED finger #{} (score {})", self.last_id, self.score);
                    self.push_log(self.banner.clone());
                }
                "nomatch" => {
                    self.banner = "No match — try again".into();
                    self.push_log("identify: no match".into());
                }
                "bad_quality" => {
                    self.banner = "Cover sensor cleanly".into();
                }
                "error" => {
                    self.banner = format!("Sensor/TA error {}", self.err);
                    self.push_log(self.banner.clone());
                }
                _ => {}
            }
        }
    }
}

fn draw_card(c: &mut Canvas, r: Rect, fill: Color) {
    c.round_rect(r, 24.0, fill);
}

fn draw_btn(c: &mut Canvas, fonts: &Fonts, r: Rect, label: &str, bg: Color, fg: Color) {
    c.round_rect(r, 20.0, bg);
    let f = fonts.medium(28.0);
    let y = r.y0 + (r.height() + f.ascent() - f.descent()) / 2;
    f.centered(c, label, r.x0, r.x1, y, fg);
}

fn render(c: &mut Canvas, fonts: &Fonts, s: &State) {
    violet::faceplate::refresh();
    let p = pal();
    c.fill(Rect::new(0, 0, W as i32, H as i32), p.bg);

    // Header below BAND_H (72 px)
    draw_btn(c, fonts, HOME_BOX, "‹ Home", p.pill, p.ink);
    fonts.bold(44.0).draw(c, "Finger ID", 40, 212, p.ink);
    let sub = if s.bio_available {
        format!("FPC1520 {}  •  {}", s.hwid, s.svc_state)
    } else {
        "Fingerprint service unavailable".into()
    };
    fonts.regular(24.0).draw(c, &sub, 40, 250, p.muted);

    // Level 1 Hero Card: Live Capacitive Side Button
    let hero_r = Rect::new(40, 286, 680, 620);
    c.round_rect(hero_r, 28.0, p.hero);
    let ring_col = if s.touch_down {
        p.good
    } else if s.svc_state == "enrolling" {
        p.main
    } else if s.svc_state == "identifying" {
        p.amber
    } else {
        p.quiet
    };
    c.circle(360.0, 422.0, 86.0, p.dim);
    c.ring(360.0, 422.0, 86.0, 8.0, ring_col);
    c.ring(360.0, 422.0, 60.0, 4.0, ring_col);
    c.ring(360.0, 422.0, 34.0, 4.0, ring_col);

    let touch_txt = if s.touch_down {
        "Finger on the sensor"
    } else if s.svc_state == "enrolling" {
        "Touch the side sensor to enrol"
    } else if s.svc_state == "identifying" {
        "Touch the side sensor to match"
    } else {
        "Touch the side sensor"
    };
    fonts.bold(28.0).centered(c, touch_txt, 60, 660, 548, p.white);
    let stats = format!(
        "Taps: {}   •   Holds: {}   •   Last: {} ms",
        s.taps, s.holds, s.last_hold_ms
    );
    fonts.regular(22.0).centered(c, &stats, 60, 660, 590, p.quiet);

    // Level 2 Status Card: Templates, Match & Enroll Progress
    draw_card(c, Rect::new(40, 646, 680, 982), p.card);
    fonts.bold(26.0).draw(c, "TrustZone Biometrics", 68, 696, p.ink);
    let tmpl = format!("Enrolled: {} / 5   (IDs: {})", s.enrolled, s.ids);
    fonts.regular(24.0).draw(c, &tmpl, 68, 742, p.ink);
    let db_sz = if s.db_bytes >= 1024 * 1024 {
        format!("{:.2} MB", s.db_bytes as f32 / (1024.0 * 1024.0))
    } else if s.db_bytes >= 1024 {
        format!("{} KB", s.db_bytes / 1024)
    } else {
        format!("{} B", s.db_bytes)
    };
    let db = format!(
        "Encrypted DB: {} ({})   •   KM:{} HAT:{}",
        db_sz,
        if s.db_saved { "saved" } else { "RAM" },
        if s.km_ready { "ok" } else { "no" },
        if s.hat_ready { "ok" } else { "no" }
    );
    fonts.regular(21.0).draw(c, &db, 68, 782, p.muted);

    // Progress / result pill
    let pill_bg = match s.op_status.as_str() {
        "match" | "done" => p.good,
        "nomatch" | "bad_quality" => p.amber,
        "error" => p.danger,
        "wait_finger" | "progress" => p.main,
        _ => p.pill,
    };
    let pill_fg = if pill_bg == p.pill { p.ink } else { p.white };
    let msg = if s.svc_state == "enrolling" {
        format!("Enrolling: step {}, {} left", s.enrol_steps, s.enrol_rem)
    } else if !s.banner.is_empty() {
        s.banner.clone()
    } else {
        format!("Status: {}  (err {})", s.op_status, s.err)
    };
    c.round_rect(Rect::new(68, 816, 652, 892), 18.0, pill_bg);
    fonts.medium(25.0).centered(c, &msg, 76, 644, 864, pill_fg);

    // Progress bar for enrollment
    let bar_bg = Rect::new(68, 916, 652, 946);
    c.round_rect(bar_bg, 12.0, p.pill);
    let total = (s.enrol_steps + s.enrol_rem).max(1);
    let frac = if s.svc_state == "enrolling" {
        (s.enrol_steps as f32 / total as f32).clamp(0.08, 1.0)
    } else if s.enrolled > 0 {
        (s.enrolled as f32 / 5.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fw = (bar_bg.width() as f32 * frac) as i32;
    if fw > 8 {
        c.round_rect(Rect::new(bar_bg.x0, bar_bg.y0, bar_bg.x0 + fw, bar_bg.y1), 12.0, p.main);
    }

    // Action buttons
    draw_btn(c, fonts, BTN_ENROL, "Enrol a finger", p.main, p.white);
    draw_btn(c, fonts, BTN_IDENT, "Identify", p.good, p.white);
    draw_btn(c, fonts, BTN_CANCEL, "Stop / Wake", p.pill, p.ink);
    draw_btn(c, fonts, BTN_CLEAR, "Clear all", p.danger, p.white);

    // Event log card
    draw_card(c, Rect::new(40, 1266, 680, 1556), p.card);
    fonts.bold(22.0).draw(c, "Recent events", 68, 1308, p.muted);
    let f_log = fonts.regular(22.0);
    for (idx, line) in s.log_lines.iter().enumerate() {
        f_log.draw(c, line, 68, 1348 + idx as i32 * 40, p.ink);
    }
}

fn main() {
    let Ok(mut screen) = Screen::open() else { return };
    let Ok(events) = violet::events() else { return };
    let fonts = Fonts::load();
    let mut state = State::default();
    state.poll_bio();
    state.push_log("Finger ID ready".into());

    let mut dirty = true;
    let mut down_at: Option<(i32, i32)> = None;

    loop {
        if dirty {
            let mut canvas = screen.canvas();
            render(&mut canvas, &fonts, &state);
            screen.show_all(&canvas);
            dirty = false;
        }
        match events.recv_timeout(Duration::from_millis(80)) {
            Ok(ev) => {
                if ev.kind == KEY_DOWN && ev.code == KEY_FINGER {
                    state.touch_down = true;
                    state.push_log("KEY_FINGER DOWN".into());
                    dirty = true;
                } else if ev.kind == KEY_UP && ev.code == KEY_FINGER {
                    state.touch_down = false;
                    state.last_hold_ms = ev.value.max(0) as u32;
                    if ev.x == 3 {
                        state.holds += 1;
                        state.push_log(format!("KEY_FINGER HOLD ({} ms)", state.last_hold_ms));
                    } else {
                        state.taps += 1;
                        state.push_log(format!("KEY_FINGER TAP ({} ms)", state.last_hold_ms));
                    }
                    dirty = true;
                } else if ev.kind == TOUCH_DOWN {
                    down_at = Some((ev.x, ev.y));
                } else if ev.kind == TOUCH_UP {
                    let (x, y) = (ev.x, ev.y);
                    if down_at.take().is_some() {
                        if HOME_BOX.contains(x, y) {
                            violet::home();
                        } else if BTN_ENROL.contains(x, y) {
                            state.banner = "Starting enrollment...".into();
                            let _ = bio_cmd("enrol start");
                            state.push_log("cmd: enrol start".into());
                            dirty = true;
                        } else if BTN_IDENT.contains(x, y) {
                            state.banner = "Touch side sensor to match".into();
                            let _ = bio_cmd("identify start");
                            state.push_log("cmd: identify start".into());
                            dirty = true;
                        } else if BTN_CANCEL.contains(x, y) {
                            let _ = bio_cmd("enrol cancel");
                            let _ = bio_cmd("identify stop");
                            state.banner = "Returned to button mode".into();
                            state.push_log("cmd: cancel / wakeup".into());
                            dirty = true;
                        } else if BTN_CLEAR.contains(x, y) {
                            let _ = bio_cmd("delete all");
                            state.banner = "Cleared templates".into();
                            state.push_log("cmd: delete all".into());
                            dirty = true;
                        }
                    }
                } else if ev.focus_gained() {
                    dirty = true;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                let prev = (
                    state.svc_state.clone(),
                    state.op_status.clone(),
                    state.enrol_steps,
                    state.enrol_rem,
                    state.enrolled,
                    state.last_id,
                    state.db_bytes,
                    state.event_seq,
                );
                state.poll_bio();
                let next = (
                    state.svc_state.clone(),
                    state.op_status.clone(),
                    state.enrol_steps,
                    state.enrol_rem,
                    state.enrolled,
                    state.last_id,
                    state.db_bytes,
                    state.event_seq,
                );
                if next != prev {
                    dirty = true;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}
