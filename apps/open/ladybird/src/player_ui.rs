//! Tactile Faceplate Video Player overlay for Ladybird (YouTube & MP4 playback).
//! Supports both Portrait (16:9 centered with full Faceplate transport & scrubbable
//! timeline) and Landscape (90° CW fullscreen with tap-to-toggle auto-hiding HUD),
//! respecting VioletOS's top 72px system status band and bottom home indicator pill.
use std::time::{Duration, Instant};

use crate::video::{self, PlayerSnapshot};
use violet::faceplate::{
    self as fp,
    parts::{self, FULL, H, W},
    tokens::{layout, size, space},
    Typography,
};
use violet::{Canvas, Color, Rect};

// Theater dark Faceplate stone roles (consistent in both Elfenbein and Night looks).
const GROUND: Color = 0xFF131211; // stone-950
const SURFACE: Color = 0xFF2A2826; // stone-850
const SURFACE_PRESSED: Color = 0xFF353431; // stone-800
const TRACK: Color = 0xFF353431;
const BUFFERED: Color = 0xFF5F5F59;
const INK_1: Color = 0xFFF3F2ED;
const INK_2: Color = 0xFFBEBDB4;
const INK_3: Color = 0xFF7C7B74;
const FAULT_BG: Color = 0xFF4A1C16;
const FAULT_FG: Color = 0xFFFF8A7A;

const HUD_AUTO_HIDE: Duration = Duration::from_millis(3500);

// Logical geometry
const TOP_Y: f32 = 40.0; // safely below y = 36 (72 dev px) system status band
const TOP_H: f32 = 44.0;
const TIMELINE_Y: f32 = 594.0;
const TIMELINE_HIT_H: f32 = 44.0;
const TRANSPORT_Y: f32 = 674.0;
const TRANSPORT_H: f32 = 56.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerAction {
    Close,
    TogglePause,
    SeekBack10,
    SeekForward10,
    ToggleLandscape,
    SeekToMs(u32),
    Retry,
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    rect: Rect,
    action: PlayerAction,
    press_id: u64,
}

pub struct PlayerUi {
    pub landscape: bool,
    pub hud_visible: bool,
    pub hud_since: Instant,
    pub scrubbing: bool,
    pub scrub_ms: u32,
    hits: Vec<Hit>,
    timeline_rect: Rect,
    last_duration_ms: u32,
}

impl PlayerUi {
    pub fn new() -> Self {
        Self {
            landscape: false,
            hud_visible: true,
            hud_since: Instant::now(),
            scrubbing: false,
            scrub_ms: 0,
            hits: Vec::new(),
            timeline_rect: Rect::new(0, 0, 0, 0),
            last_duration_ms: 0,
        }
    }

    pub fn show_hud(&mut self) {
        self.hud_visible = true;
        self.hud_since = Instant::now();
    }

    pub fn tick(&mut self, paused: bool) -> bool {
        if self.landscape && self.hud_visible && !paused && !self.scrubbing && self.hud_since.elapsed() >= HUD_AUTO_HIDE {
            self.hud_visible = false;
            return true;
        }
        false
    }

    pub fn press_id_at(&self, x: i32, y: i32) -> Option<u64> {
        self.hits
            .iter()
            .find(|h| h.rect.contains(x, y))
            .map(|h| h.press_id)
    }

    pub fn timeline_contains(&self, x: i32, y: i32) -> bool {
        self.timeline_rect.contains(x, y) && self.last_duration_ms > 0
    }

    pub fn ms_for_x(&self, x: i32) -> u32 {
        let w = self.timeline_rect.width().max(1);
        let frac = ((x - self.timeline_rect.x0) as f32 / w as f32).clamp(0.0, 1.0);
        (frac * self.last_duration_ms as f32).round() as u32
    }

    pub fn tap(&mut self, x: i32, y: i32) -> Option<PlayerAction> {
        if self.landscape && !self.hud_visible {
            self.show_hud();
            return None;
        }
        if let Some(hit) = self.hits.iter().find(|h| h.rect.contains(x, y)) {
            let act = hit.action;
            if act == PlayerAction::ToggleLandscape {
                self.landscape = !self.landscape;
                self.show_hud();
            } else {
                self.show_hud();
            }
            return Some(act);
        }
        if self.timeline_contains(x, y) {
            self.show_hud();
            return Some(PlayerAction::SeekToMs(self.ms_for_x(x)));
        }
        // Tap on video area: toggle HUD in landscape, toggle pause in portrait.
        if self.landscape {
            self.hud_visible = !self.hud_visible;
            if self.hud_visible {
                self.hud_since = Instant::now();
            }
            None
        } else if y >= fp::px(TOP_Y + TOP_H) && y < fp::px(TIMELINE_Y) {
            Some(PlayerAction::TogglePause)
        } else {
            None
        }
    }

    pub fn draw(
        &mut self,
        cv: &mut Canvas,
        fonts: &Typography,
        snap: &PlayerSnapshot,
        pressed: Option<u64>,
        presses: &parts::Presses,
    ) {
        self.hits.clear();
        self.last_duration_ms = snap.duration_ms;

        // Solid dark cinema backdrop (also keeps top 72px system band pure ground!).
        cv.fill(cv.bounds(), GROUND);

        if self.landscape {
            self.draw_landscape(cv, fonts, snap, pressed, presses);
        } else {
            self.draw_portrait(cv, fonts, snap, pressed, presses);
        }

        // Standard Faceplate home indicator pill (tinted for dark theater surface)
        let pill = fp::bounds((W - space::S48) / 2.0, H - space::S4 - space::S2, space::S48, space::S2);
        cv.round_rect_alpha(pill, fp::SCALE, INK_1, 0.35);
    }

    fn draw_portrait(
        &mut self,
        cv: &mut Canvas,
        fonts: &Typography,
        snap: &PlayerSnapshot,
        pressed: Option<u64>,
        presses: &parts::Presses,
    ) {
        let t = fp::t();
        let accent = fp::b().accent;
        let on_accent = fp::b().on_accent;

        // ------------------------------------------------------------ Top bar
        let close_pid = 9101u64;
        let close_tr = presses.travel(close_pid, pressed == Some(close_pid));
        let cx = layout::MARGIN;
        let cy = TOP_Y + (TOP_H - size::CONTROL_SM) / 2.0;
        fp::plate(
            cv,
            fp::bounds(cx + close_tr, cy + close_tr, size::CONTROL_SM - 2.0 * close_tr, size::CONTROL_SM - 2.0 * close_tr),
            if pressed == Some(close_pid) { SURFACE_PRESSED } else { SURFACE },
        );
        fp::icon(
            cv,
            "close",
            cx + (size::CONTROL_SM - size::ICON_XS) / 2.0,
            cy + (size::CONTROL_SM - size::ICON_XS) / 2.0,
            size::ICON_XS,
            INK_1,
        );
        self.hits.push(Hit {
            rect: fp::bounds(cx - 6.0, TOP_Y, size::CONTROL_SM + 16.0, TOP_H),
            action: PlayerAction::Close,
            press_id: close_pid,
        });

        // Right quality / FPS status pill
        let pill_label = if let Some(_) = &snap.error {
            "Error".to_string()
        } else if snap.fps_x10 > 0 {
            let fps = (snap.fps_x10 + 5) / 10;
            if snap.quality.is_empty() {
                format!("{fps} fps")
            } else {
                format!("{} · {fps}fps", snap.quality)
            }
        } else if !snap.status.is_empty() {
            snap.status.clone()
        } else {
            "Loading…".into()
        };
        let pill_w = (fonts.width(t.micro, &pill_label) + space::S16).clamp(58.0, 120.0);
        let pill_h = 26.0;
        let pill_x = W - layout::MARGIN - pill_w;
        let pill_y = TOP_Y + (TOP_H - pill_h) / 2.0;
        fp::plate(cv, fp::bounds(pill_x, pill_y, pill_w, pill_h), SURFACE);
        parts::clip(
            cv,
            fonts,
            t.micro,
            &pill_label,
            pill_x + space::S8,
            pill_y + (pill_h - t.micro.line) / 2.0,
            pill_w - space::S16,
            INK_2,
        );

        // Title & author in top bar
        let title_x = cx + size::CONTROL_SM + space::S12;
        let title_w = (pill_x - space::S8 - title_x).max(40.0);
        let title_text = if snap.title.is_empty() { "Video" } else { &snap.title };
        if snap.author.is_empty() {
            parts::clip(cv, fonts, t.label, title_text, title_x, TOP_Y + (TOP_H - t.label.line) / 2.0, title_w, INK_1);
        } else {
            parts::clip(cv, fonts, t.label, title_text, title_x, TOP_Y + 4.0, title_w, INK_1);
            parts::clip(cv, fonts, t.micro, &snap.author, title_x, TOP_Y + 24.0, title_w, INK_3);
        }

        // ------------------------------------------------------------ Video stage (centered 16:9)
        let stage_top = 156.0;
        let stage_h = 203.0; // 360 * 9 / 16 = 202.5 logical -> 720x406 device px
        let stage_y = stage_top + 70.0;
        let stage_rect = fp::bounds(0.0, stage_y, W, stage_h);

        if let Some(err) = &snap.error {
            let card_h = 186.0;
            let card_y = stage_y + 8.0;
            fp::tile(cv, fp::bounds(layout::MARGIN, card_y, FULL, card_h), SURFACE);
            let badge_y = card_y + space::S16;
            fp::inner(cv, fp::bounds(layout::MARGIN + space::S16, badge_y, 32.0, 32.0), FAULT_BG);
            fp::icon(cv, "warning", layout::MARGIN + space::S16 + 8.0, badge_y + 8.0, size::ICON_XS, FAULT_FG);
            fonts.label(cv, t.heading, "Playback Error", layout::MARGIN + 60.0, badge_y + 5.0, INK_1);
            let lines = parts::wrap(fonts, t.caption, err, FULL - 2.0 * layout::PAD_LG);
            for (i, line) in lines.iter().take(3).enumerate() {
                fonts.label(cv, t.caption, line, layout::MARGIN + layout::PAD_LG, badge_y + 44.0 + i as f32 * t.caption.line, INK_2);
            }
            let retry_pid = 9109u64;
            let retry_y = card_y + card_h - space::S16 - 40.0;
            let tr = presses.travel(retry_pid, pressed == Some(retry_pid));
            fp::plate(
                cv,
                fp::bounds(layout::MARGIN + layout::PAD_LG + tr, retry_y + tr, 120.0 - 2.0 * tr, 40.0 - 2.0 * tr),
                accent,
            );
            fonts.label_mid(
                cv,
                t.label,
                "Retry",
                layout::MARGIN + layout::PAD_LG,
                layout::MARGIN + layout::PAD_LG + 120.0,
                retry_y + (40.0 - t.label.line) / 2.0,
                on_accent,
            );
            self.hits.push(Hit {
                rect: fp::bounds(layout::MARGIN + layout::PAD_LG, retry_y, 120.0, 40.0),
                action: PlayerAction::Retry,
                press_id: retry_pid,
            });
        } else if let Some(frame) = &snap.frame {
            video::blit_portrait(cv, frame, stage_rect);
            if snap.paused || snap.ended {
                // Subtle centered play badge overlay when paused/ended
                let r = 28.0 * fp::SCALE;
                let mid_x = (stage_rect.x0 + stage_rect.x1) as f32 / 2.0;
                let mid_y = (stage_rect.y0 + stage_rect.y1) as f32 / 2.0;
                cv.round_rect_alpha(
                    Rect::new((mid_x - r) as i32, (mid_y - r) as i32, (mid_x + r) as i32, (mid_y + r) as i32),
                    r,
                    GROUND,
                    0.65,
                );
                fp::icon(
                    cv,
                    "play",
                    mid_x / fp::SCALE - size::ICON_MD / 2.0,
                    mid_y / fp::SCALE - size::ICON_MD / 2.0,
                    size::ICON_MD,
                    INK_1,
                );
            }
        } else {
            // Buffering placeholder stage
            cv.fill(stage_rect, 0xFF1A1918);
            let msg = if snap.status.is_empty() { "Connecting to video stream…" } else { &snap.status };
            fonts.label_mid(cv, t.body, msg, 16.0, W - 16.0, stage_y + (stage_h - t.body.line) / 2.0, INK_2);
        }

        // Video info caption under stage
        let info_y = stage_y + stage_h + space::S20;
        if !snap.title.is_empty() {
            let lines = parts::wrap(fonts, t.heading, &snap.title, FULL - space::S8);
            for (i, line) in lines.iter().take(2).enumerate() {
                fonts.label(cv, t.heading, line, layout::MARGIN + space::S4, info_y + i as f32 * t.heading.line, INK_1);
            }
            if !snap.author.is_empty() {
                let ay = info_y + lines.len().min(2) as f32 * t.heading.line + space::S4;
                fonts.label(cv, t.caption, &snap.author, layout::MARGIN + space::S4, ay, INK_3);
            }
        }

        // ------------------------------------------------------------ Scrubbable timeline
        self.draw_timeline(cv, fonts, snap, TIMELINE_Y);

        // ------------------------------------------------------------ Bottom transport dock
        self.draw_transport(cv, fonts, snap, TRANSPORT_Y, pressed, presses);
    }

    fn draw_landscape(
        &mut self,
        cv: &mut Canvas,
        fonts: &Typography,
        snap: &PlayerSnapshot,
        pressed: Option<u64>,
        presses: &parts::Presses,
    ) {
        let t = fp::t();
        // Fullscreen video stage below the 72px system band and above home indicator.
        let stage_rect = fp::bounds(0.0, TOP_Y, W, H - TOP_Y - space::S16);

        if let Some(frame) = &snap.frame {
            let _ = video::blit_landscape(cv, frame, stage_rect);
        } else if let Some(err) = &snap.error {
            fonts.label_mid(cv, t.body, err, 20.0, W - 20.0, H / 2.0, FAULT_FG);
        } else {
            let msg = if snap.status.is_empty() { "Buffering…" } else { &snap.status };
            fonts.label_mid(cv, t.body, msg, 20.0, W - 20.0, H / 2.0, INK_2);
        }

        if !self.hud_visible && !snap.paused && snap.error.is_none() {
            self.timeline_rect = Rect::new(0, 0, 0, 0);
            return;
        }

        // Translucent top & bottom HUD scrim bars
        cv.round_rect_alpha(fp::bounds(0.0, TOP_Y - 4.0, W, TOP_H + 12.0), 0.0, GROUND, 0.72);
        cv.round_rect_alpha(fp::bounds(0.0, 624.0, W, H - 624.0), 0.0, GROUND, 0.76);

        // Top close + title
        let close_pid = 9101u64;
        let close_tr = presses.travel(close_pid, pressed == Some(close_pid));
        let cx = layout::MARGIN;
        let cy = TOP_Y + (TOP_H - size::CONTROL_SM) / 2.0;
        fp::plate(
            cv,
            fp::bounds(cx + close_tr, cy + close_tr, size::CONTROL_SM - 2.0 * close_tr, size::CONTROL_SM - 2.0 * close_tr),
            if pressed == Some(close_pid) { SURFACE_PRESSED } else { SURFACE },
        );
        fp::icon(cv, "close", cx + (size::CONTROL_SM - size::ICON_XS) / 2.0, cy + (size::CONTROL_SM - size::ICON_XS) / 2.0, size::ICON_XS, INK_1);
        self.hits.push(Hit {
            rect: fp::bounds(cx - 6.0, TOP_Y, size::CONTROL_SM + 16.0, TOP_H),
            action: PlayerAction::Close,
            press_id: close_pid,
        });

        let title_x = cx + size::CONTROL_SM + space::S12;
        parts::clip(cv, fonts, t.label, &snap.title, title_x, TOP_Y + (TOP_H - t.label.line) / 2.0, W - title_x - layout::MARGIN, INK_1);

        self.draw_timeline(cv, fonts, snap, 636.0);
        self.draw_transport(cv, fonts, snap, 706.0, pressed, presses);
    }

    fn draw_timeline(&mut self, cv: &mut Canvas, fonts: &Typography, snap: &PlayerSnapshot, y: f32) {
        let t = fp::t();
        let accent = fp::b().accent;
        let x = layout::MARGIN + space::S4;
        let w = FULL - space::S8;
        let track_h = 5.0;
        let track_y = y + 14.0;

        self.timeline_rect = fp::bounds(x, y, w, TIMELINE_HIT_H);

        let dur = snap.duration_ms.max(1) as f32;
        let pos_ms = if self.scrubbing { self.scrub_ms } else { snap.position_ms };
        let played_frac = if snap.duration_ms > 0 { (pos_ms as f32 / dur).clamp(0.0, 1.0) } else { 0.0 };
        let buf_frac = if snap.duration_ms > 0 { (snap.buffered_ms as f32 / dur).clamp(played_frac, 1.0) } else { 0.0 };

        let r = track_h * fp::SCALE / 2.0;
        cv.round_rect(fp::bounds(x, track_y, w, track_h), r, TRACK);
        if buf_frac > 0.005 {
            cv.round_rect(fp::bounds(x, track_y, (w * buf_frac).max(track_h), track_h), r, BUFFERED);
        }
        if played_frac > 0.005 {
            cv.round_rect(fp::bounds(x, track_y, (w * played_frac).max(track_h), track_h), r, accent);
        }

        // Scrub knob
        let knob_r = if self.scrubbing { 8.5 } else { 6.5 };
        let kx = x + w * played_frac;
        let ky = track_y + track_h / 2.0;
        cv.circle(kx * fp::SCALE, ky * fp::SCALE, knob_r * fp::SCALE, INK_1);

        // Time labels
        let label_y = track_y + 14.0;
        fonts.label(cv, t.data, &fmt_time(pos_ms), x, label_y, INK_2);
        let dur_text = if snap.duration_ms > 0 { fmt_time(snap.duration_ms) } else { "--:--".into() };
        fonts.label_end(cv, t.data, &dur_text, x + w, label_y, INK_3);
    }

    fn draw_transport(
        &mut self,
        cv: &mut Canvas,
        fonts: &Typography,
        snap: &PlayerSnapshot,
        y: f32,
        pressed: Option<u64>,
        presses: &parts::Presses,
    ) {
        let t = fp::t();
        let accent = fp::b().accent;
        let accent_pressed = fp::b().accent_pressed;
        let on_accent = fp::b().on_accent;

        let gap = layout::SEAM;
        let side_w = 66.0;
        let play_w = FULL - 3.0 * side_w - 3.0 * gap;
        let h = TRANSPORT_H;

        let slots: [(PlayerAction, u64, f32, bool); 4] = [
            (PlayerAction::SeekBack10, 9102, side_w, false),
            (PlayerAction::TogglePause, 9103, play_w, true),
            (PlayerAction::SeekForward10, 9104, side_w, false),
            (PlayerAction::ToggleLandscape, 9105, side_w, false),
        ];

        let mut x = layout::MARGIN;
        for (action, pid, w, is_primary) in slots {
            let is_pressed = pressed == Some(pid);
            let tr = presses.travel(pid, is_pressed);
            let rect = fp::bounds(x + tr, y + tr, w - 2.0 * tr, h - 2.0 * tr);
            let fill = if is_primary {
                if is_pressed { accent_pressed } else { accent }
            } else if is_pressed {
                SURFACE_PRESSED
            } else {
                SURFACE
            };
            fp::plate(cv, rect, fill);
            let ink = if is_primary { on_accent } else { INK_1 };

            match action {
                PlayerAction::SeekBack10 => {
                    fonts.label_mid(cv, t.caption, "-10s", x, x + w, y + (h - t.caption.line) / 2.0, ink);
                }
                PlayerAction::TogglePause => {
                    let glyph = if snap.paused || snap.ended { "play" } else { "pause" };
                    let label = if snap.ended {
                        "Replay"
                    } else if snap.paused {
                        "Play"
                    } else {
                        "Pause"
                    };
                    let icon_s = size::ICON_SM;
                    let tw = fonts.width(t.label, label);
                    let total = icon_s + space::S8 + tw;
                    let left = x + (w - total) / 2.0;
                    fp::icon(cv, glyph, left, y + (h - icon_s) / 2.0, icon_s, ink);
                    fonts.label(cv, t.label, label, left + icon_s + space::S8, y + (h - t.label.line) / 2.0, ink);
                }
                PlayerAction::SeekForward10 => {
                    fonts.label_mid(cv, t.caption, "+10s", x, x + w, y + (h - t.caption.line) / 2.0, ink);
                }
                PlayerAction::ToggleLandscape => {
                    fp::icon(
                        cv,
                        "expand",
                        x + (w - size::ICON_SM) / 2.0,
                        y + (h - size::ICON_SM) / 2.0,
                        size::ICON_SM,
                        if self.landscape { accent } else { ink },
                    );
                }
                _ => {}
            }

            self.hits.push(Hit {
                rect: fp::bounds(x, y, w, h),
                action,
                press_id: pid,
            });
            x += w + gap;
        }
    }
}

fn fmt_time(ms: u32) -> String {
    let secs = ms / 1000;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::VideoFrame;

    #[test]
    fn formats_timestamps_cleanly() {
        assert_eq!(fmt_time(0), "0:00");
        assert_eq!(fmt_time(42_000), "0:42");
        assert_eq!(fmt_time(213_000), "3:33");
        assert_eq!(fmt_time(3_661_000), "1:01:01");
    }

    #[test]
    fn player_overlay_respects_system_band() {
        let mut ui = PlayerUi::new();
        let fonts = Typography::load();
        let presses = parts::Presses::default();
        let snap = PlayerSnapshot {
            title: "Test Video".into(),
            author: "Channel".into(),
            status: "Playing".into(),
            error: None,
            quality: "360p".into(),
            frame: Some(VideoFrame {
                w: 4,
                h: 2,
                px: std::sync::Arc::new(vec![0xFFFF0000; 8]),
            }),
            frame_seq: 1,
            fps_x10: 300,
            position_ms: 42_000,
            duration_ms: 213_000,
            buffered_ms: 90_000,
            paused: false,
            ended: false,
        };
        let mut cv = Canvas::new(violet::W, violet::H);
        ui.draw(&mut cv, &fonts, &snap, None, &presses);
        for y in 0..72 {
            for x in 0..violet::W as i32 {
                assert_eq!(cv.get(x, y) | 0xff00_0000, GROUND, "intrusion at {x},{y}");
            }
        }
    }
}
