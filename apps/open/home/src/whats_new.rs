//! One-time "What's new" screen shown in Home on first start after an OTA update
//! (and reopenable anytime from Settings › Updates).
//!
//! Layout (Studio, 360 × 800 logical points):
//! - Plain white page (`GROUND`), black ink (`INK`), second lines at 56% (`SOFT`).
//! - "What's new": left 32, top 60, Inter Light 34/40, tracking -0.02em.
//! - Boiling squiggly update mark at right of title: 36 × 36, right 30, top 62
//!   (reuses `update_card::draw_squiggly_icon`).
//! - "VioletOS {version} · {date}": left 32, top 106, `SOFT`.
//! - Up to 3 features starting at top 168, 32 in from both sides, 34 apart:
//!   title 17/22 in ink, 4 under it one sentence 14/20 in `SOFT` (max 2 lines),
//!   48 × 48 Studio marker picture on the right (`pixels-96.bin`), 20 from text.
//! - Foot: one black key 336 × 63, 12 from sides and bottom, "Go to Home".
//! - Motion: arrives in 380 ms, dismisses downward in 320 ms, cubic-bezier(.16, 1, .3, 1).
//!   Swipe up from the foot also dismisses. Respects `reduce` motion.
use std::path::Path;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use violet::faceplate::{self as fp, marks, parts, studio as st, Style, Typography};
use violet::{Canvas, Rect};

pub const NOTES_PATH: &str = "/etc/whats-new.json";
pub const SEEN_PATH: &str = "/data/home.whatsnew";

const W: f32 = 360.0;
const H: f32 = 800.0;
const PAD_X: f32 = 32.0;
const TITLE_Y: f32 = 60.0;
const SUB_Y: f32 = 106.0;
const MARK_TOP_SIZE: f32 = 36.0;
const MARK_TOP_X: f32 = W - 30.0 - MARK_TOP_SIZE;
const MARK_TOP_Y: f32 = 62.0;

const LIST_TOP: f32 = 168.0;
const ITEM_GAP: f32 = 34.0;
const ITEM_MARK_SIDE: f32 = 48.0;
const ITEM_MARK_GAP: f32 = 20.0;
const ITEM_MARK_X: f32 = W - PAD_X - ITEM_MARK_SIDE;
const ITEM_TEXT_W: f32 = ITEM_MARK_X - ITEM_MARK_GAP - PAD_X;
const MAX_ITEMS: usize = 3;

const ARRIVE_MS: f64 = 380.0;
const DISMISS_MS: f64 = 320.0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feature {
    pub title: String,
    pub line: String,
    pub mark: String,
    #[serde(default)]
    pub phones: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseNotes {
    pub version: String,
    pub date: String,
    pub features: Vec<Feature>,
}

impl ReleaseNotes {
    pub fn version_num(&self) -> Option<u32> {
        self.version.trim().parse::<u32>().ok()
    }

    /// Filter features for `board` (`"fogona"` / `"play"`, `"moto"` / `"pure"`,
    /// or `"qemu"` treated as matching `"both"` / `"play"`), capped at 3 items.
    pub fn for_board(&self, board: &str) -> Vec<Feature> {
        let want = match board.trim().to_ascii_lowercase().as_str() {
            "moto" | "pure" | "moto-g-pure" => "pure",
            _ => "play",
        };
        self.features
            .iter()
            .filter(|f| match f.phones.as_deref().map(str::trim) {
                None | Some("") | Some("both") | Some("all") => true,
                Some("play") | Some("fogona") => want == "play",
                Some("pure") | Some("moto") => want == "pure",
                Some(_) => false,
            })
            .take(MAX_ITEMS)
            .cloned()
            .collect()
    }
}

pub fn load_notes_from(path: &Path, board: &str) -> Option<ReleaseNotes> {
    let raw = std::fs::read_to_string(path).ok()?;
    let mut notes: ReleaseNotes = serde_json::from_str(&raw).ok()?;
    let filtered = notes.for_board(board);
    if filtered.is_empty() {
        return None;
    }
    notes.features = filtered;
    Some(notes)
}

pub fn detect_board() -> &'static str {
    let dev = violet::sys("device");
    let lower = dev.to_ascii_lowercase();
    if lower.contains("pure") || lower.contains("moto-g-pure") {
        "pure"
    } else {
        "play"
    }
}

pub fn load_notes() -> Option<ReleaseNotes> {
    load_notes_from(Path::new(NOTES_PATH), detect_board())
}

pub fn read_seen_from(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path).ok()?.trim().parse::<u32>().ok()
}

pub fn write_seen_to(path: &Path, version: u32) -> bool {
    std::fs::write(path, format!("{version}\n")).is_ok()
}

/// True when `update info` reports the running slot is still an unconfirmed trial (`trial=1`).
pub fn is_trial() -> bool {
    violet::fields(&violet::sys("update info"))
        .get("trial")
        .is_some_and(|v| v == "1")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartDecision {
    /// Never-updated phone: record current version silently (when not trial) and show nothing.
    SilentSeed(u32),
    /// Running version is newer than last seen and notes exist: show the screen.
    Show,
    /// Already seen, no version bump, or no notes: show nothing.
    Skip,
}

/// Decide what to do on Home startup.
pub fn decide_on_start(running: Option<u32>, seen: Option<u32>, has_notes: bool) -> StartDecision {
    let Some(cur) = running else {
        return StartDecision::Skip;
    };
    match seen {
        None => StartDecision::SilentSeed(cur),
        Some(prev) if cur > prev && has_notes => StartDecision::Show,
        Some(_) => StartDecision::Skip,
    }
}

/// Evaluate `cubic-bezier(0.16, 1.0, 0.3, 1.0)` for `t` in `[0, 1]`.
pub fn ease_out_expo_bezier(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    // Solve B_x(u) = t via 6 Newton/bisection steps (monotonic on [0, 1]).
    let bx = |u: f64| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * 0.16 + 3.0 * inv * u * u * 0.30 + u * u * u
    };
    let by = |u: f64| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * 1.0 + 3.0 * inv * u * u * 1.0 + u * u * u
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..12 {
        let mid = 0.5 * (lo + hi);
        if bx(mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    by(0.5 * (lo + hi))
}

/// The "Go to Home" black key rect at the foot (in device pixels, at rest).
pub fn key_rect() -> Rect {
    let x = st::FOOT_SIDE;
    let w = W - 2.0 * st::FOOT_SIDE;
    let y = H - st::FOOT_BOTTOM - st::KEY_H;
    fp::bounds(x, y, w, st::KEY_H)
}

/// Live UI state for the full-screen What's new overlay in Home.
pub struct Screen {
    pub notes: ReleaseNotes,
    pub opened_at: Instant,
    pub closing_at: Option<Instant>,
    pub pressed_key: bool,
    pub swipe_start_y: Option<i32>,
    /// Version to persist once dismissed and `trial=0` (`None` when reopened from Settings).
    pub mark_version: Option<u32>,
}

impl Screen {
    pub fn open(notes: ReleaseNotes, mark_version: Option<u32>, now: Instant) -> Self {
        Self {
            notes,
            opened_at: now,
            closing_at: None,
            pressed_key: false,
            swipe_start_y: None,
            mark_version,
        }
    }

    pub fn dismiss(&mut self, now: Instant) {
        if self.closing_at.is_none() {
            self.closing_at = Some(now);
            self.pressed_key = false;
        }
    }

    /// Vertical slide offset in logical points (`0.0` at rest, `H` off-screen below).
    pub fn offset_y(&self, now: Instant) -> f32 {
        if fp::look().settings.is("reduce", "on") {
            return if self.closing_at.is_some() { H } else { 0.0 };
        }
        if let Some(at) = self.closing_at {
            let t = (now.saturating_duration_since(at).as_secs_f64() * 1000.0 / DISMISS_MS).clamp(0.0, 1.0);
            return (ease_out_expo_bezier(t) as f32) * H;
        }
        let t = (now.saturating_duration_since(self.opened_at).as_secs_f64() * 1000.0 / ARRIVE_MS).clamp(0.0, 1.0);
        ((1.0 - ease_out_expo_bezier(t)) as f32) * H
    }

    pub fn finished_closing(&self, now: Instant) -> bool {
        let Some(at) = self.closing_at else { return false };
        if fp::look().settings.is("reduce", "on") {
            return true;
        }
        now.saturating_duration_since(at).as_secs_f64() * 1000.0 >= DISMISS_MS
    }

    pub fn animating(&self, now: Instant) -> bool {
        if fp::look().settings.is("reduce", "on") {
            return false;
        }
        if self.closing_at.is_some() {
            return !self.finished_closing(now);
        }
        now.saturating_duration_since(self.opened_at).as_secs_f64() * 1000.0 < ARRIVE_MS
    }

    pub fn draw(&self, cv: &mut Canvas, f: &Typography, now: Instant) {
        let dy = fp::snap(self.offset_y(now));
        let dy_px = fp::px(dy);
        let ms = now.saturating_duration_since(self.opened_at).as_secs_f64() * 1000.0;
        let reduce = fp::look().settings.is("reduce", "on");

        let page_rect = Rect::new(0, dy_px, violet::W as i32, violet::H as i32 + dy_px);
        let clip = cv.clip();
        cv.set_clip(clip.intersect(Rect::new(0, dy_px.max(0), violet::W as i32, violet::H as i32)));
        cv.fill(page_rect, st::GROUND);

        // Big "What's new" (Inter Light 34/40, tracking -0.02em)
        let hero_style = Style {
            size: 34.0,
            line: 40.0,
            tracking_em: -0.02,
            ..fp::t().readout_xl
        };
        f.label(cv, hero_style, "What\u{2019}s new", PAD_X, TITLE_Y + dy, st::INK);

        // Boiling squiggly update mark at right of title (36 x 36, right 30, top 62)
        let boil = if reduce { 0 } else { crate::update_card::frame(ms) };
        crate::update_card::draw_squiggly_icon(cv, MARK_TOP_X, MARK_TOP_Y + dy, MARK_TOP_SIZE, st::INK, boil);

        // "VioletOS {version} · {date}"
        let sub = format!("VioletOS {} \u{00B7} {}", self.notes.version, self.notes.date);
        f.label(cv, st::text_style(), &sub, PAD_X, SUB_Y + dy, st::SOFT);

        // Up to 3 features (each description wraps up to 3 lines cleanly).
        const MAX_DESC_LINES: usize = 3;
        let title_style = fp::t().title;
        let body_style = st::text_style();
        let mut y = LIST_TOP + dy;
        for item in self.notes.features.iter().take(MAX_ITEMS) {
            let mut lines = parts::wrap(f, body_style, &item.line, ITEM_TEXT_W);
            if lines.len() > MAX_DESC_LINES {
                lines.truncate(MAX_DESC_LINES);
                if let Some(last) = lines.last_mut() {
                    let trimmed = last.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':'));
                    *last = parts::one_line_text(f, body_style, &format!("{trimmed}\u{2026}"), ITEM_TEXT_W);
                }
            }
            let text_h = 22.0 + 4.0 + (lines.len().max(1) as f32) * 20.0;
            let row_h = text_h.max(ITEM_MARK_SIDE);

            parts::one_line(cv, f, title_style, &item.title, PAD_X, y, ITEM_TEXT_W, st::INK);
            for (li, line) in lines.iter().enumerate() {
                f.label(cv, body_style, line, PAD_X, y + 26.0 + li as f32 * 20.0, st::SOFT);
            }

            let mark_y = y + (row_h - ITEM_MARK_SIDE) * 0.5;
            let frame = if reduce {
                0
            } else {
                marks::at(&item.mark, 6.0, 6, 0, false, ms, false).0
            };
            let s = fp::SCALE;
            let _ = marks::draw(cv, &item.mark, frame, ITEM_MARK_X * s, mark_y * s, ITEM_MARK_SIDE * s, st::INK);

            y += row_h + ITEM_GAP;
        }

        // Foot black key: "Go to Home"
        let kx = st::FOOT_SIDE;
        let kw = W - 2.0 * st::FOOT_SIDE;
        let ky = H - st::FOOT_BOTTOM - st::KEY_H + dy;
        let p = if self.pressed_key { 1.0f32 } else { 0.0f32 };
        st::key(cv, f, kx, ky, kw, st::KEY_H, "Go to Home", true, p, 0.0, |_, _, _, _, _| {});

        cv.set_clip(clip);
    }
}

/// Check if Settings › Updates asked Home to reopen the What's new screen.
pub fn consume_reopen_request() -> bool {
    let asked = violet::sys("get ui.whatsnew");
    if asked.trim() == "open" {
        let _ = violet::sys("set ui.whatsnew -");
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_json() -> &'static str {
        r#"{
          "version": "9",
          "date": "10 December",
          "features": [
            { "title": "A new look", "line": "Home, Settings and your apps now share one plain white design.", "phones": "both", "mark": "settings" },
            { "title": "Updates on Home", "line": "Home shows Update available when one is ready. Tap it to install.", "phones": "play", "mark": "store" },
            { "title": "Live browser", "line": "Ladybird opens sites live through your paired Mac automatically.", "phones": "both", "mark": "browser" },
            { "title": "Privacy", "line": "Settings › Privacy lists what each app may use. Switch any of it off.", "phones": "both", "mark": "camera" }
          ]
        }"#
    }

    #[test]
    fn board_filtering_and_three_item_cap() {
        let notes: ReleaseNotes = serde_json::from_str(sample_json()).unwrap();
        let play = notes.for_board("fogona");
        assert_eq!(play.len(), 3);
        assert_eq!(play[0].title, "A new look");
        assert_eq!(play[1].title, "Updates on Home");
        assert_eq!(play[2].title, "Live browser");

        let pure = notes.for_board("moto");
        assert_eq!(pure.len(), 3);
        assert_eq!(pure[0].title, "A new look");
        assert_eq!(pure[1].title, "Live browser");
        assert_eq!(pure[2].title, "Privacy");
    }

    #[test]
    fn start_decision_handles_fresh_upgrade_and_seen() {
        // Fresh phone (no seen file) -> seed silently, show nothing
        assert_eq!(decide_on_start(Some(9), None, true), StartDecision::SilentSeed(9));
        // Upgraded 8 -> 9 with notes -> show once
        assert_eq!(decide_on_start(Some(9), Some(8), true), StartDecision::Show);
        // Upgraded 8 -> 9 without notes -> skip gracefully
        assert_eq!(decide_on_start(Some(9), Some(8), false), StartDecision::Skip);
        // Already seen 9 -> skip
        assert_eq!(decide_on_start(Some(9), Some(9), true), StartDecision::Skip);
        // Rolled back 9 -> 8 after seeing 8 -> skip
        assert_eq!(decide_on_start(Some(8), Some(8), true), StartDecision::Skip);
    }

    #[test]
    fn screen_renders_and_dismisses_cleanly() {
        let mut notes: ReleaseNotes = serde_json::from_str(sample_json()).unwrap();
        notes.features = notes.for_board("fogona");
        let t0 = Instant::now();
        let mut scr = Screen::open(notes, Some(9), t0);
        let mut cv = Canvas::new(violet::W, violet::H);
        let f = Typography::load();
        scr.draw(&mut cv, &f, t0 + std::time::Duration::from_millis(400));
        // White page background at top-left
        assert_eq!(cv.get(10, 10) & 0xFFFFFF, 0xFFFFFF);
        // Black foot key "Go to Home"
        let kr = key_rect();
        assert_eq!(cv.get((kr.x0 + kr.x1) / 2, kr.y0 + 10) & 0xFFFFFF, 0x000000);
        // Dismiss finishes after 320ms
        scr.dismiss(t0 + std::time::Duration::from_millis(500));
        assert!(!scr.finished_closing(t0 + std::time::Duration::from_millis(600)));
        assert!(scr.finished_closing(t0 + std::time::Duration::from_millis(850)));
    }

    #[test]
    fn seen_file_roundtrip_and_trial_rollback_safety() {
        let dir = std::env::temp_dir().join(format!("violet-wn-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let seen = dir.join("home.whatsnew");
        let _ = std::fs::remove_file(&seen);

        // Fresh phone -> SilentSeed(8), then persisted once trial=0
        assert_eq!(read_seen_from(&seen), None);
        assert_eq!(decide_on_start(Some(8), read_seen_from(&seen), true), StartDecision::SilentSeed(8));
        assert!(write_seen_to(&seen, 8));
        assert_eq!(read_seen_from(&seen), Some(8));

        // Update to v9 -> Show; if trial rolls back before trial=0, seen stays 8 so retrying v9 shows again
        assert_eq!(decide_on_start(Some(9), read_seen_from(&seen), true), StartDecision::Show);
        assert_eq!(read_seen_from(&seen), Some(8));
        // Once trial=0 & dismissed -> seen becomes 9 and never shows again for v9
        assert!(write_seen_to(&seen, 9));
        assert_eq!(decide_on_start(Some(9), read_seen_from(&seen), true), StartDecision::Skip);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
