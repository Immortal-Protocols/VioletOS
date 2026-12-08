//! Rasterize the protected status bar using the same design tokens as Home.
use super::{Hardware, Pen, VoiceRender, BAND_H, W};
#[allow(dead_code)]
#[path = "../../apps/lib/violet/src/faceplate/tokens.rs"]
mod tokens;
pub use self::tokens::theme::ash::light as colors;

/// tools/build_faceplate_band.py: a 16-byte header, then the time's figures and colon, the Wi-Fi
/// icon and the battery's figures (see the tool for the layout).
const ATLAS: &[u8] = include_bytes!("faceplate-band.alpha");
const SCALE: f32 = tokens::device::HANDSET.scale;
const INSET: u32 = (tokens::layout::INSET * SCALE) as u32;
const GAP: u32 = (tokens::space::S8 * SCALE) as u32;
const ICON: u32 = (tokens::size::ICON_XS * SCALE) as u32;
const fn byte(i: usize) -> usize {
    ATLAS[i] as usize
}
const fn half(i: usize) -> u32 {
    ATLAS[i] as u32 | (ATLAS[i + 1] as u32) << 8
}
const _: () = assert!(ATLAS[0] == b'F' && ATLAS[1] == b'B' && ATLAS[2] == b'A' && ATLAS[3] == b'2', "faceplate-band.alpha: run tools/build_faceplate_band.py");
/// The time (bars.js: caption at the scale 'small', 12/16, tabular figures): each figure's cell
/// and the advance of a figure and of the colon, in sixteenths of a device px.
const TIME_W: usize = byte(4);
const TIME_H: usize = byte(5);
const TIME_ADV: u32 = half(6);
const COLON_ADV: u32 = half(8);
/// The battery's number (`.bat b`: fine, 10/12, tabular).
const FINE_W: usize = byte(10);
const FINE_H: usize = byte(11);
const FINE_ADV: u32 = half(12);
const WIFI: usize = byte(14);
const TIME_AT: usize = 16;
const WIFI_AT: usize = TIME_AT + 11 * TIME_W * TIME_H;
const FINE_AT: usize = WIFI_AT + WIFI * WIFI;
/// The battery (bars.js `.bat`, handoff/screens/home-search.json 'fp-band' box 310,10 24x12 r 3):
/// its body in device px, the nub 1 px right of it (2x4, its right corners round by 1), and the
/// share of the ink its body and nub are printed in (`color-mix(currentColor 46%)`).
pub const BATTERY: (u32, u32, u32, u32) = (W - INSET - (tokens::space::S2 * SCALE) as u32 - (tokens::space::S24 * SCALE) as u32, 20, (tokens::space::S24 * SCALE) as u32, (tokens::space::S12 * SCALE) as u32);
const BATTERY_CORNER: f32 = tokens::radius::INNER * SCALE;
const BATTERY_SOFT: f32 = 0.46;
/// The Wi-Fi icon's left edge: 8 left of the battery (handoff: 286).
pub const WIFI_X: u32 = BATTERY.0 - GAP - ICON;
/// The light print, over what is dark.
pub const LIGHT_INK: u32 = 0xfff2_f1ec;

/// The design's own easing for colour, opacity and size, cubic-bezier(0.2, 0, 0, 1) (faceplate
/// spring.rs `ease`): the bezier's x(s) = t found by halving, then y(s). Strong from the start,
/// a long soft end; never the symmetric smoothstep.
pub fn ease_out(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let bez = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..20 {
        let mid = (lo + hi) * 0.5;
        if bez(mid, 0.2, 0.0) < t { lo = mid } else { hi = mid }
    }
    bez((lo + hi) * 0.5, 0.0, 1.0)
}

/// `under` with `ink` laid over it by `a` (0..255).
fn blend(under: u32, ink: u32, a: u32) -> u32 {
    let ch = |s: u32| ((((under >> s) & 255) * (255 - a) + ((ink >> s) & 255) * a + 127) / 255) << s;
    0xff00_0000 | ch(16) | ch(8) | ch(0)
}

/// The atlas cell at `at` (w x h) laid over what is under it in `ink`, its first row at screen
/// row y and its first column at x, as far as the pen's clip lets it.
fn glyph_over(p: &mut Pen<impl Hardware>, at: usize, w: usize, h: usize, x: u32, y: u32, ink: u32) {
    let (y0, y1) = (y.max(p.clip.y0), (y + h as u32).min(p.clip.y1));
    for sy in y0..y1 {
        let row = at + (sy - y) as usize * w;
        let Some((first, d)) = p.span(sy, x, x + w as u32) else { continue };
        let skip = (first - x) as usize;
        for (i, px) in d.iter_mut().enumerate() {
            let a = ATLAS.get(row + skip + i).copied().unwrap_or(0) as u32;
            if a != 0 {
                *px = blend(*px, ink, a);
            }
        }
    }
}

fn voice_bars(p: &mut Pen<impl Hardware>, x: u32, levels: &[u8; 12], color: u32) {
    for (index, level) in levels.iter().copied().enumerate() {
        let height = (u32::from(level) * 40 / 255).max(if index == 11 { 6 } else { 0 });
        if height == 0 {
            continue;
        }
        let left = x + index as u32 * 10;
        let top = 32 - height / 2;
        let cap = height.min(6) / 2;
        for dy in 0..height {
            let edge = dy.min(height - dy - 1);
            let inset = if edge == 0 && cap >= 2 {
                2
            } else if edge == 1 && cap >= 3 {
                1
            } else {
                0
            };
            p.rect(left + inset, top + dy, 6 - 2 * inset, 1, color);
        }
    }
}

/// Light print where what lies under the band is dark, dark print where it is light: the mean
/// luma of every 4th row of 16..48 at every 8th column, `under(x, y)` saying what lies there (the
/// app's own pixels with the liquid over them, worked out once a print: never read back from
/// scanout). It changes side only a margin past the middle (`last`: the print it is in now), so
/// a mid grey scrolled under it cannot flip it from frame to frame.
pub fn band_ink(mut under: impl FnMut(u32, u32) -> u32, last: u32) -> u32 {
    let (mut sum, mut n) = (0u32, 0u32);
    for y in (GAP..GAP + 32).step_by(4) {
        for x in (0..W).step_by(8) {
            sum += luma(under(x, y));
            n += 1;
        }
    }
    let mean = sum / n.max(1);
    let light = (last & 0x00ff_ffff) == (LIGHT_INK & 0x00ff_ffff);
    if mean < if light { 140 } else { 116 } { LIGHT_INK } else { colors::INK_1 }
}

/// The battery's number in the band's ground (bars.js `.bat b { color: var(--fp-chassis) }`):
/// the light ground under dark print, the dark ground under light print.
pub fn number_ink(ink: u32) -> u32 {
    if luma(ink) < 128 { colors::CHASSIS } else { tokens::theme::ash::dark::CHASSIS }
}

/// The time, h:mm without a leading nought, from the band's inset: tabular figures, each at
/// the whole device px nearest its place (the reference's text lands within half a px of it).
fn time(p: &mut Pen<impl Hardware>, minute: u32, ink: u32) {
    let (hour, minute) = (minute / 60, minute % 60);
    let chars = [(hour / 10) as u8, (hour % 10) as u8, 10, (minute / 10) as u8, (minute % 10) as u8];
    let mut pen = INSET * 16;
    for &c in &chars[if hour >= 10 { 0 } else { 1 }..] {
        glyph_over(p, TIME_AT + c as usize * TIME_W * TIME_H, TIME_W, TIME_H, (pen + 8) / 16, GAP, ink);
        pen += if c == 10 { COLON_ADV } else { TIME_ADV };
    }
}

/// How much of the pixel whose middle is (cx, cy) lies inside the box (x, y, w, h) whose left
/// corners are round by `rl` and right ones by `rr`.
fn round_cover(x: f32, y: f32, w: f32, h: f32, rl: f32, rr: f32, cx: f32, cy: f32) -> f32 {
    let r = if cx < x + w / 2.0 { rl } else { rr }.min(w / 2.0).min(h / 2.0);
    let qx = (x + r - cx).max(cx - (x + w - r)).max(0.0);
    let qy = (y + r - cy).max(cy - (y + h - r)).max(0.0);
    let outside = super::sqrtf(qx * qx + qy * qy) - r;
    let edge = (cx - x).min(x + w - cx).min(cy - y).min(y + h - cy);
    (0.5 - outside).clamp(0.0, 1.0).min((edge + 0.5).clamp(0.0, 1.0))
}

/// The battery (bars.js `.bat`): its body in the ink at 46 %, the charge filled in the whole
/// ink as far as it goes (cut by the body's round corners: `.bat i { overflow: hidden }`), the
/// nub 1 px right of it in the ink at 46 %, and the number in `number`, in the middle.
fn battery(p: &mut Pen<impl Hardware>, pct: u32, ink: u32, number: u32) {
    let (bx, by, bw, bh) = BATTERY;
    let (x, y, w, h) = (bx as f32, by as f32, bw as f32, bh as f32);
    let level = x + w * pct.min(100) as f32 / 100.0;
    let ink = ink & 0x00ff_ffff;
    let (nx, ny, nw, nh) = (x + w + SCALE, y + h / 2.0 - 2.0 * SCALE, 2.0 * SCALE, 4.0 * SCALE);
    for py in by.max(p.clip.y0)..(by + bh).min(p.clip.y1) {
        let Some((first, d)) = p.span(py, bx, (nx + nw) as u32 + 1) else { continue };
        for (i, px) in d.iter_mut().enumerate() {
            let (cx, cy) = ((first + i as u32) as f32 + 0.5, py as f32 + 0.5);
            let body = round_cover(x, y, w, h, BATTERY_CORNER, BATTERY_CORNER, cx, cy);
            let a = if body > 0.0 {
                let lit = (level - (cx - 0.5)).clamp(0.0, 1.0);
                body * (BATTERY_SOFT + (1.0 - BATTERY_SOFT) * lit)
            } else {
                BATTERY_SOFT * round_cover(nx, ny, nw, nh, 0.0, SCALE, cx, cy)
            };
            if a > 0.0 {
                *px = mix(*px, ink, a);
            }
        }
    }
    let mut digits = [0u8; 3];
    let n = if pct >= 100 { 3 } else if pct >= 10 { 2 } else { 1 };
    let mut v = pct.min(100);
    for k in (0..n).rev() {
        digits[k] = (v % 10) as u8;
        v /= 10;
    }
    let mut pen = (bx + bw / 2) * 16 - n as u32 * FINE_ADV / 2;
    for &c in &digits[..n] {
        glyph_over(p, FINE_AT + c as usize * FINE_W * FINE_H, FINE_W, FINE_H, (pen + 8) / 16, by, number);
        pen += FINE_ADV;
    }
}

/// Draw the four cellular signal bars (`apps/lib/violet/src/faceplate/art.rs` "signal" 24x24 box).
fn signal(p: &mut Pen<impl Hardware>, x0: u32, y0: u32, lit: u32, ink: u32) {
    const BARS: [(f32, f32, f32, f32); 4] = [
        (4.0, 15.0, 3.0, 5.0),
        (8.5, 11.5, 3.0, 8.5),
        (13.0, 8.0, 3.0, 12.0),
        (17.5, 4.0, 3.0, 16.0),
    ];
    let s = WIFI as f32 / 24.0;
    let r = s;
    let ink = ink & 0x00ff_ffff;
    for (idx, &(bx, by, bw, bh)) in BARS.iter().enumerate() {
        let (rx, ry, rw, rh) = (x0 as f32 + bx * s, y0 as f32 + by * s, bw * s, bh * s);
        let scale = if (idx as u32) < lit { 1.0 } else { 97.0 / 255.0 };
        let y_start = (ry as u32).max(p.clip.y0);
        let y_end = ((ry + rh) as u32 + 1).min(p.clip.y1);
        for py in y_start..y_end {
            let Some((first, d)) = p.span(py, rx as u32, (rx + rw) as u32 + 1) else { continue };
            let cy = py as f32 + 0.5;
            for (i, px) in d.iter_mut().enumerate() {
                let cx = (first + i as u32) as f32 + 0.5;
                let a = round_cover(rx, ry, rw, rh, r, r, cx, cy) * scale;
                if a > 0.0 {
                    *px = mix(*px, ink, a);
                }
            }
        }
    }
}

/// The band over the app's own pixels (no ground of its own): the time, Wi-Fi, cellular signal
/// and the battery (status bits 0..16 the minute of the day, 16 Wi-Fi linked, 17 a battery,
/// 18..25 its charge, 25..28 cellular signal/bars [0=hidden, 1..5=0..4 bars], 31 valid;
/// runtime/open/trusted_ui.rs), the lamps, or while the agent's voice is live its bars, in `ink`.
pub fn paint_over(p: &mut Pen<impl Hardware>, status: u32, indicators: u32, voice: &VoiceRender, ink: u32) {
    if voice.active {
        voice_bars(p, INSET, &voice.out_history, colors::ACCENT);
        if !voice.muted {
            voice_bars(p, W - INSET - 116, &voice.in_history, ink);
        }
    } else if status & (1 << 31) != 0 {
        time(p, (status & 0xffff).min(1439), ink);
        let wifi = status & (1 << 16) != 0;
        let cell = (status >> 25) & 7;
        if wifi {
            glyph_over(p, WIFI_AT, WIFI, WIFI, WIFI_X, GAP, ink);
        }
        if cell != 0 {
            let signal_x = if wifi { WIFI_X - GAP - WIFI as u32 } else { WIFI_X };
            signal(p, signal_x, GAP, cell.saturating_sub(1).min(4), ink);
        }
        if status & (1 << 17) != 0 {
            battery(p, (status >> 18) & 0x7f, ink, number_ink(ink));
        }
    }
    for (bit, x) in [(1, 184), (2, 204)] {
        if indicators & bit != 0 {
            for dy in 0..12u32 {
                let inset = [4, 2, 1, 1, 0, 0, 0, 0, 1, 1, 2, 4][dy as usize];
                p.rect(x + inset, 26 + dy, 12 - 2 * inset, 1, colors::ACCENT);
            }
        }
    }
    screen_share_lamp(p, indicators);
}

/// Trusted screen-share pill in the top band (bit 2 of indicators, set by Display alone).
/// Positioned in the left ear (`x = 224..284`, clear of the centered camera cutout)
/// so the user always sees when an app screen share is active and can tap it to revoke.
pub const SCREEN_SHARE_X0: u32 = 220;
pub const SCREEN_SHARE_X1: u32 = 288;
pub const SCREEN_SHARE_PILL: u32 = 0xffff_5a5f;

pub fn screen_share_lamp(p: &mut Pen<impl Hardware>, indicators: u32) {
    if indicators & 4 == 0 {
        return;
    }
    for dy in 0..24u32 {
        let inset = if dy == 0 || dy == 23 {
            4
        } else if dy == 1 || dy == 22 {
            2
        } else if dy == 2 || dy == 21 {
            1
        } else {
            0
        };
        p.rect(SCREEN_SHARE_X0 + inset, 20 + dy, (SCREEN_SHARE_X1 - SCREEN_SHARE_X0) - 2 * inset, 1, SCREEN_SHARE_PILL);
    }
    p.text(SCREEN_SHARE_X0 + 16, 25, b"SCR", 2, 0xff19_1620);
}

/// The band on its own ground (a board with the hardware layer: the app's rows start below it).
pub fn paint(p: &mut Pen<impl Hardware>, status: u32, indicators: u32, voice: &VoiceRender) {
    p.rect(0, 0, W, BAND_H, colors::CHASSIS);
    paint_over(p, status, indicators, voice, colors::INK_1);
}

// ---------------------------------------------------------------- the island (round 22)

/// The island's versions (the setting agentIsle; 0: none is drawn).
pub const ISLE_WORD: u8 = 1;
pub const ISLE_TAB: u8 = 2;
pub const ISLE_HIDDEN: u8 = 3;
pub const ISLE_LINE: u8 = 4;
/// The agent's phase as the island shows it.
pub const PHASE_LISTENING: u8 = 0;
pub const PHASE_THINKING: u8 = 1;
pub const PHASE_SPEAKING: u8 = 2;

/// What the island shows now (Faceplate 0.22, os/agent.js `place` and os/os.css `.ag-says`).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct IslandView {
    pub style: u8,
    pub phase: u8,
    pub answered: bool,
    /// The island's box: the boxes' pressed key in light, key and ground mixed in dark
    /// (`raised` in os/agent.js), as the agent's own app works it out.
    pub tone: u32,
    /// The answer spring (0: at rest, 1: the agent has answered).
    pub e: f32,
    /// The dip (logical px).
    pub nod: f32,
    /// The lamp's opacity (it breathes while the agent thinks).
    pub lamp: f32,
    /// The agent's voice, 0 to 1 (the line follows it).
    pub level: f32,
}

/// The four words, after the digits and the two icons in the atlas, each in a strip
/// WORD_STRIP wide (tools/build_faceplate_band.py), and how wide each word is drawn.
/// (Round 31 put the island out of use and its words are no longer in the atlas: `word` finds
/// none and draws nothing.)
const WORDS_AT: usize = ATLAS.len();
const WORD_STRIP: usize = 160;
const WORD_WIDTH: [u32; 4] = [111, 105, 115, 124];
/// The island's sizes in logical px (handoff/data/interactions.json `island` at 8727d28:
/// word 96×24 at 6, line 72×24 at 6, tab 48×22 at −8 and 10 longer answered, hidden 48×32
/// at −8 as much as there is an answer) and its corner (8).
const WORD_BOX: [f32; 3] = [96.0, 24.0, 6.0];
const LINE_BOX: [f32; 3] = [72.0, 24.0, 6.0];
const TAB_BOX: [f32; 3] = [48.0, 22.0, -8.0];
const TAB_ANSWERED: f32 = 10.0;
const HIDDEN_BOX: [f32; 3] = [48.0, 32.0, -8.0];
const CORNER: f32 = 8.0;

// (Display has no standard library: no f32::floor)
fn floor(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) > v { i - 1 } else { i }
}

fn ceil(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) < v { i + 1 } else { i }
}

fn luma(c: u32) -> u32 {
    (((c >> 16) & 255) * 3 + ((c >> 8) & 255) * 6 + (c & 255)) / 10
}

pub(super) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = (t.clamp(0.0, 1.0) * 256.0) as u32;
    let ch = |s: u32| ((((a >> s) & 255) * (256 - t) + ((b >> s) & 255) * t) >> 8) << s;
    0xff00_0000 | ch(16) | ch(8) | ch(0)
}

/// Lay `color` over the pixel at (x, y) by `alpha`, inside the band.
fn over(p: &mut Pen<impl Hardware>, x: i32, y: i32, color: u32, alpha: f32) {
    if y >= BAND_H as i32 || alpha <= 0.0 {
        return;
    }
    if let Some(d) = p.px(x, y) {
        *d = if alpha >= 1.0 { 0xff00_0000 | color } else { mix(*d, color, alpha) };
    }
}

/// A rectangle with round corners, its edge smoothed, cut by the band.
fn round_box(p: &mut Pen<impl Hardware>, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
    let r = r.min(w / 2.0).min(h / 2.0);
    for py in floor(y).max(0)..ceil(y + h).min(BAND_H as i32) {
        for px in floor(x).max(0)..ceil(x + w).min(W as i32) {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            // the distance outside the box's rounded outline
            let qx = (x + r - cx).max(cx - (x + w - r)).max(0.0);
            let qy = (y + r - cy).max(cy - (y + h - r)).max(0.0);
            let outside = super::sqrtf(qx * qx + qy * qy) - r;
            let edge = (cx - x).min(x + w - cx).min(cy - y).min(y + h - cy);
            let cover = (0.5 - outside).clamp(0.0, 1.0).min((edge + 0.5).clamp(0.0, 1.0));
            over(p, px, py, color, cover);
        }
    }
}

fn disc(p: &mut Pen<impl Hardware>, cx: f32, cy: f32, r: f32, color: u32, alpha: f32) {
    for py in (cy - r - 1.0) as i32..=(cy + r + 1.0) as i32 {
        for px in (cx - r - 1.0) as i32..=(cx + r + 1.0) as i32 {
            let (dx, dy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            let cover = (r + 0.5 - super::sqrtf(dx * dx + dy * dy)).clamp(0.0, 1.0);
            over(p, px, py, color, cover * alpha);
        }
    }
}

/// One of the four words, its strip's first `width` columns, at (x, y).
fn word(p: &mut Pen<impl Hardware>, index: usize, width: u32, x: i32, y: i32, ink: u32) {
    let base = WORDS_AT + index * WORD_STRIP * 32;
    for row in 0..32usize {
        for col in 0..width as usize {
            let a = ATLAS.get(base + row * WORD_STRIP + col).copied().unwrap_or(0);
            if a != 0 {
                over(p, x + col as i32, y + row as i32, ink, a as f32 / 255.0);
            }
        }
    }
}

/// The island between the agent's two sides, in the middle of the band.
pub fn island(p: &mut Pen<impl Hardware>, v: &IslandView) {
    let [bw, bh, by] = match v.style {
        ISLE_WORD => WORD_BOX,
        ISLE_LINE => LINE_BOX,
        ISLE_TAB => [TAB_BOX[0], TAB_BOX[1] + TAB_ANSWERED * v.e, TAB_BOX[2]],
        ISLE_HIDDEN => [HIDDEN_BOX[0], HIDDEN_BOX[1] * v.e, HIDDEN_BOX[2]],
        _ => return,
    };
    let h = (bh + v.nod) * SCALE;
    if h < 1.0 {
        return;
    }
    let (w, x, y) = (bw * SCALE, W as f32 / 2.0 - bw * SCALE / 2.0, by * SCALE);
    round_box(p, x, y, w, h, CORNER * SCALE, v.tone & 0x00ff_ffff);
    let ink = if luma(v.tone) < 128 { 0x00f2_f1ec } else { colors::INK_1 & 0x00ff_ffff };
    let accent = colors::ACCENT & 0x00ff_ffff;
    let mid = y + h / 2.0;
    match v.style {
        ISLE_WORD => {
            // a lamp of 6 and, 8 to its right, the word, together in the middle of the box
            let index = if v.answered { 3 } else { match v.phase { PHASE_THINKING => 1, PHASE_SPEAKING => 2, _ => 0 } };
            let (lamp, gap) = (6.0 * SCALE, 8.0 * SCALE);
            let left = W as f32 / 2.0 - (lamp + gap + WORD_WIDTH[index] as f32) / 2.0;
            let listening = !v.answered && v.phase == PHASE_LISTENING;
            disc(p, left + lamp / 2.0, mid, lamp / 2.0, if listening { mix(ink, v.tone, 0.45) & 0x00ff_ffff } else { accent }, if v.answered { 1.0 } else { v.lamp });
            word(p, index, WORD_WIDTH[index], (left + lamp + gap) as i32, (mid - 16.0) as i32 + 1, ink);
        }
        ISLE_TAB | ISLE_HIDDEN => {
            // a chevron down in the accent, 2 above the foot, as much as there is an answer
            let (cx, cy) = (W as f32 / 2.0, y + h - 2.0 * SCALE - 4.0);
            for (dx, dy) in [(-8.0, -4.0), (-4.0, 0.0), (0.0, 4.0), (4.0, 0.0), (8.0, -4.0)] {
                disc(p, cx + dx, cy + dy, 1.6, accent, v.e.clamp(0.0, 1.0));
            }
        }
        _ => {
            // round 21's line: 2.5 thick, round at its ends; 20 listening, 32 thinking, and
            // with the agent's voice 20 + 26·smooth(1.6·level)
            let level = (1.6 * v.level).clamp(0.0, 1.0);
            let length = match v.phase { PHASE_THINKING => 32.0, PHASE_SPEAKING => 20.0 + 26.0 * level * level * (3.0 - 2.0 * level), _ => 20.0 } * SCALE;
            let thick = 2.5 * SCALE;
            round_box(p, W as f32 / 2.0 - length / 2.0, mid - thick / 2.0, length, thick, thick / 2.0, ink);
        }
    }
}

// ---------------------------------------------------------------- the agent's edge (round 20)

/// The agent's two sides as dots along the screen's edge in each top corner, while the agent
/// is there, over whatever is in front (os/edge.js at ba503af; apps/lib/violet/src/faceplate/
/// edge.rs draws the same in the agent's own screen). Two rows of fine dots 4 and 8.5 in from
/// the edge, 5 apart along each row, down the side 50 and along the top 104 from the corner's
/// middle; the agent at the left in the accent, you at the right in the print of what lies
/// under. A voice runs from the corner outward at 320 a second; listening, the agent's side
/// breathes once in 5.03 s; thinking, beads run outward.
pub mod edge {
    use super::super::{expf, sinf, sqrtf};

    /// Device rows the edge reaches down (the field is 64 logical high).
    pub const ROWS: u32 = 128;
    const SCALE: f32 = 2.0;
    const WIDTH: f32 = 360.0;
    const RADIUS: f32 = 24.0;
    const TOP: f32 = 104.0;
    const SIDE: f32 = 50.0;
    const SPEED: f32 = 320.0;
    /// interactions::edge_rows (round 27): two rows, or three of slightly smaller dots to try
    /// (`edgeRows`): pitch, the first row in from the edge, the gap to the next, the dot's
    /// radius at rest and lit.
    #[derive(Clone, Copy)]
    struct Rows {
        n: u8,
        pitch: f32,
        first: f32,
        gap: f32,
        /// A dot's radius from MIN (hardly lit) to MAX (wholly): round 32's solid dots carry
        /// their strength in their size, never their transparency.
        min: f32,
        max: f32,
        /// How far along its length each row runs (the ramp's inner rows end sooner).
        reach: [f32; 3],
    }
    // interactions::edge_rows (round 32): two rows in use; the other choice a ramp of three
    const TWO: Rows = Rows { n: 2, pitch: 5.0, first: 4.0, gap: 4.6, min: 0.5, max: 1.3, reach: [1.0, 1.0, 1.0] };
    const THREE: Rows = Rows { n: 3, pitch: 4.6, first: 3.8, gap: 3.9, min: 0.46, max: 1.2, reach: [1.0, 0.68, 0.4] };
    // interactions::edge_listening (round 27): while it only listens the outer row alone is
    // lit (BRIGHT over REACH of its length, breathing); the rows further in are only marked,
    // and every row's dots are INNER the size of the row outside it; your side the same way in
    // the print of what lies under (ink-1), its outer row lit at YOU_BRIGHT
    // round 31 (interactions::edge_listening): while it listens ALL its rows are lit, each a
    // little less than the one outside it (ROW_BRIGHT), and each row's dots INNER the size of
    // the row outside it; yours the same way at YOU_BRIGHT (round 27's one row was a misreading)
    const BRIGHT: f32 = 0.94;
    const REACH: f32 = 0.8;
    const INNER: f32 = 0.82;
    const ROW_BRIGHT: [f32; 3] = [1.0, 0.84, 0.68];
    const MARKED: [f32; 3] = [0.2, 0.14, 0.1];
    const YOU_BRIGHT: f32 = 0.8;
    const YOU_MARKED: [f32; 3] = [0.2, 0.14, 0.1];
    const SOFT: f32 = 0.3;
    const BREATH: f32 = 0.045;
    const PERIOD: f32 = 5.03;
    const MEMORY: usize = 256;
    const RATE: f32 = 120.0;
    const MAX: usize = 128;
    /// How long the edge takes to come into view (os/edge.js `born`, 0.45 s), on the ease-out.
    const BORN_S: f32 = 0.45;

    pub const IDLE: u8 = 0;
    pub const LISTENING: u8 = 1;
    pub const THINKING: u8 = 2;
    pub const SPEAKING: u8 = 3;

    fn smooth(x: f32) -> f32 {
        let t = x.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
    /// The nearest half pixel to `v` (device px, not negative): a dot's middle lies on one, so
    /// every dot is the same crisp disc (round 32).
    fn floor_half(v: f32) -> f32 {
        ((v * 2.0 + 0.5) as i32) as f32 / 2.0
    }
    fn cosf(x: f32) -> f32 {
        sinf(x + core::f32::consts::FRAC_PI_2)
    }

    #[derive(Clone, Copy)]
    struct Dot {
        a: f32,
        far: f32,
        row: u8,
        x: f32,
        y: f32,
        end: f32,
    }

    #[derive(Clone, Copy)]
    struct Memory {
        level: f32,
        e: f32,
        hist: [f32; MEMORY],
        at: usize,
        acc: f32,
    }

    impl Memory {
        const fn new() -> Self {
            Memory { level: 0.0, e: 0.0, hist: [0.0; MEMORY], at: 0, acc: 0.0 }
        }
        fn step(&mut self, dt: f32) {
            let rate = if self.level > self.e { 30.0 } else { 7.0 };
            self.e += (self.level - self.e) * (1.0 - expf(-dt * rate));
            self.acc += dt * RATE;
            while self.acc >= 1.0 {
                self.acc -= 1.0;
                self.at = (self.at + 1) % MEMORY;
                self.hist[self.at] = self.e;
            }
        }
        fn ago(&self, s: f32) -> f32 {
            let f = (s * RATE).clamp(0.0, (MEMORY - 2) as f32);
            let i = f as usize;
            let a = self.hist[(self.at + MEMORY - i) % MEMORY];
            let b = self.hist[(self.at + MEMORY - i - 1) % MEMORY];
            a + (b - a) * (f - i as f32)
        }
    }

    const DOT0: Dot = Dot { a: 0.0, far: 0.0, row: 0, x: 0.0, y: 0.0, end: 0.0 };

    /// What the edge keeps from frame to frame: its dots and the two voices' history. In
    /// Display's static memory, not on its stack: this
    /// is most of them (it faulted there on the phone, 3 December).
    struct Data {
        dots: [Dot; MAX],
        lit: [[f32; MAX]; 2],
        glow: [[f32; MAX]; 2],
        side: [Memory; 2],
    }

    #[cfg(not(test))]
    static mut DATA: Data = Data { dots: [DOT0; MAX], lit: [[0.0; MAX]; 2], glow: [[1.0; MAX]; 2], side: [Memory::new(), Memory::new()] };

    #[cfg(not(test))]
    fn data() -> &'static mut Data {
        // (Display is one thread; only the one edge it has touches this)
        unsafe { &mut *core::ptr::addr_of_mut!(DATA) }
    }

    // (the host tests run many Displays at once, each on a thread of its own: an edge each)
    #[cfg(test)]
    fn data() -> &'static mut Data {
        std::thread_local!(static DATA: *mut Data = Box::into_raw(Box::new(Data { dots: [DOT0; MAX], lit: [[0.0; MAX]; 2], glow: [[1.0; MAX]; 2], side: [Memory::new(), Memory::new()] })));
        unsafe { &mut *DATA.with(|d| *d) }
    }

    pub struct Edge {
        n: usize,
        t: f32,
        born: f32,
        pub phase: u8,
        rows: Rows,
    }

    impl Edge {
        pub fn new() -> Self {
            let mut e = Edge { n: 0, t: 0.0, born: 0.0, phase: IDLE, rows: TWO };
            e.lay();
            e
        }

        /// Two rows or three (`edgeRows`): the dots are laid out again when it changes.
        pub fn set_rows(&mut self, three: bool) {
            let rows = if three { THREE } else { TWO };
            if rows.n != self.rows.n {
                self.rows = rows;
                self.lay();
                let data = data();
                data.lit = [[0.0; MAX]; 2];
            }
        }

        pub fn rows(&self) -> u8 {
            self.rows.n
        }

        fn lay(&mut self) {
            let e = self;
            e.n = 0;
            let Rows { n: rows, pitch, first, gap, .. } = e.rows;
            let data = data();
            let r_screen = RADIUS.max(first + gap * 2.0 + 2.0);
            let arc = r_screen * core::f32::consts::FRAC_PI_4;
            for row in 0..rows {
                let d = first + row as f32 * gap;
                let r = r_screen - d;
                let half = r * core::f32::consts::FRAC_PI_4;
                let mut u = -(SIDE - arc + half);
                while u <= TOP - arc + half && e.n < MAX {
                    let k = u / pitch;
                    let n = (if k < 0.0 { (k - 0.5) as i32 } else { (k + 0.5) as i32 }) as f32 * pitch;
                    let (x, y, s) = if n > half {
                        (r_screen + (n - half), d, arc + (n - half))
                    } else if n < -half {
                        (d, r_screen + (-n - half), -(arc + (-n - half)))
                    } else {
                        let th = core::f32::consts::FRAC_PI_4 + n / r;
                        (r_screen - cosf(th) * r, r_screen - sinf(th) * r, n / r * r_screen)
                    };
                    let a = if s < 0.0 { -s } else { s };
                    let far = a / (if s > 0.0 { TOP } else { SIDE } * e.rows.reach[(row as usize).min(2)]);
                    if far > 1.0 {
                        u += pitch;
                        continue;
                    }
                    data.dots[e.n] = Dot { a, far, row, x, y, end: ((1.0 - far) / 0.2).min(1.0) };
                    e.n += 1;
                    u += pitch;
                }
            }
        }

        /// The edge has come into view.
        pub fn start(&mut self) {
            self.born = 0.0;
            let data = data();
            data.lit = [[0.0; MAX]; 2];
            data.side = [Memory::new(), Memory::new()];
        }

        /// The two levels of this moment, 0 to 1: the agent's voice and yours.
        pub fn push(&mut self, agent: f32, you: f32) {
            let data = data();
            data.side[0].level = agent.clamp(0.0, 1.0);
            data.side[1].level = you.clamp(0.0, 1.0);
        }

        pub fn step(&mut self, dt: f32) {
            let dt = dt.clamp(0.0, 0.05);
            self.t += dt;
            self.born = (self.born + dt / BORN_S).min(1.0);
            if self.phase == IDLE {
                return;
            }
            let _ = PERIOD;
            let data = data();
            for sd in 0..2 {
                data.side[sd].step(dt);
                let thinking = sd == 0 && self.phase == THINKING;
                for i in 0..self.n {
                    let Dot { a, far, row, .. } = data.dots[i];
                    let row_f = row as f32;
                    let (mut want, mut glow) = if thinking {
                        let wave = 0.5 + 0.5 * cosf(((a - self.t * 84.0) / 44.0 - row_f * 0.12) * core::f32::consts::TAU);
                        let w2 = wave * wave;
                        // (1 − far)^0.7 as (1 − far)^0.75: Display has no powf
                        let f = (1.0 - far).max(0.0);
                        (w2 * w2 * wave * sqrtf(f) * sqrtf(sqrtf(f)) * if row > 0 { 0.7 } else { 1.0 }, 1.0)
                    } else {
                        // round 29: the inner rows reach nearly as far as the outer (0.04 of the
                        // length less for each row; it was 0.12)
                        let lv = data.side[sd].ago(a / SPEED + row_f * 0.02);
                        (smooth((lv * 1.3 - far - row_f * 0.04) / 0.2), 0.62 + 0.38 * (lv * 1.4).min(1.0))
                    };
                    // one row lit is for listening; while the agent speaks every row of its side is
                    // lit at least as while listening, the voice running through them (round 29)
                    {
                        // each side breathes on its own (design: sin(t · 1.25 + side · 1.6))
                        let breath = REACH + BREATH * sinf(self.t * 1.25 + sd as f32 * 1.6);
                        let here = if sd == 0 { BRIGHT } else { YOU_BRIGHT } * ROW_BRIGHT[(row as usize).min(2)] * smooth((breath - far - row_f * 0.03) / SOFT);
                        if here > want * glow {
                            want = here;
                            glow = 1.0;
                        }
                    }
                    data.glow[sd][i] = glow;
                    let lit = &mut data.lit[sd][i];
                    *lit += (want - *lit) * (1.0 - expf(-dt * if want > *lit { 28.0 } else { 9.0 }));
                }
            }
        }

        /// How far it has come into view, 0 to 1: its BORN_S clock on the design's ease-out
        /// (0.2, 0, 0, 1), strong from the first frame. (os/edge.js has smoothstep here, a slow
        /// symmetric start; the owner's rule for motion overrides it in the port, 3 December.)
        pub fn shown(&self) -> f32 {
            super::ease_out(self.born)
        }

        /// Each dot: its middle and radius in device px, and how much it shows (0 to 1), the
        /// agent's side first (`left` true).
        pub fn each(&self, f: impl FnMut(f32, f32, f32, f32, bool)) {
            self.each_near(f32::MIN, f32::MAX, f);
        }

        /// The same for the dots that can reach device rows y0..y1 (the rest are not worked out).
        pub fn each_near(&self, y0: f32, y1: f32, mut f: impl FnMut(f32, f32, f32, f32, bool)) {
            if self.phase == IDLE {
                return;
            }
            let show = self.shown();
            let data = data();
            for sd in 0..2 {
                for i in 0..self.n {
                    let dot = data.dots[i];
                    // (a dot's radius is at most 1.3 · 2 device px, its middle on a half px)
                    if dot.y * SCALE + 4.0 < y0 || dot.y * SCALE - 4.0 > y1 {
                        continue;
                    }
                    let on = data.lit[sd][i];
                    // round 32: solid dots. How lit a dot is, is its size (MIN to MAX, × INNER a
                    // row inward), never its transparency; its middle on a half pixel
                    let row = (dot.row as usize).min(2);
                    let marked = if sd == 0 { MARKED } else { YOU_MARKED }[row];
                    let f1 = (1.0 - dot.far).max(0.0);
                    // (1 − far)^(0.9 + 0.3 row) without powf: 0.9 as f·f^-0.1, 1.2 and 1.5 near
                    let fall = match row { 0 => f1 / sqrtf(sqrtf(sqrtf(f1.max(1e-6)))), 1 => f1 * sqrtf(sqrtf(f1)), _ => f1 * sqrtf(f1) };
                    let level = (marked * fall + on * data.glow[sd][i]).min(1.0) * dot.end;
                    let Rows { min, max, .. } = self.rows;
                    let mut inner = 1.0;
                    for _ in 0..row {
                        inner *= INNER;
                    }
                    let rad = (min + (max - min) * level) * inner * (0.35 + 0.65 * show);
                    if level < 0.04 || rad < 0.3 {
                        continue;
                    }
                    let x = if sd == 1 { WIDTH - dot.x } else { dot.x };
                    let half = |v: f32| floor_half(v * SCALE);
                    f(half(x), half(dot.y), rad * SCALE, (show * 1.5).min(1.0), sd == 0);
                }
            }
        }
    }
}

/// The agent's edge over the app's top rows: the accent at the left, the print of what lies
/// under (`ink`, `band_ink`) at the right. Only the dots that reach the pen's rows are worked out
/// (a print composes a row at a time).
pub fn paint_edge(p: &mut Pen<impl Hardware>, e: &edge::Edge, ink: u32) {
    let ink = ink & 0x00ff_ffff;
    let accent = colors::ACCENT & 0x00ff_ffff;
    let (y0, y1) = (p.clip.y0 as f32, p.clip.y1 as f32);
    // each dot drawn as it comes (no list of them: Display's stack is two pages)
    e.each_near(y0, y1, |x, y, r, a, left| disc_rows(p, x, y, r, if left { accent } else { ink }, a, edge::ROWS as i32));
}

/// A dot, cut by the rows the edge owns.
fn disc_rows(p: &mut Pen<impl Hardware>, cx: f32, cy: f32, r: f32, color: u32, alpha: f32, rows: i32) {
    // within the pen's clip: the band is painted strip by strip, each strip only its own rows
    let clip = p.clip;
    let (top, foot) = ((clip.y0 as i32).max(0), (clip.y1 as i32).min(rows) - 1);
    let (left, right) = ((clip.x0 as i32).max(0), (clip.x1 as i32).min(W as i32) - 1);
    for py in floor(cy - r - 1.0).max(top)..=ceil(cy + r + 1.0).min(foot) {
        for px in floor(cx - r - 1.0).max(left)..=ceil(cx + r + 1.0).min(right) {
            let (dx, dy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            // a small dot (a few pixels across, round 32's solid dots) by how many of 16 points
            // in the pixel lie inside it, so it stays round; a larger one by its distance
            let cover = if r < 2.5 {
                let mut n = 0;
                for k in 0..16 {
                    let (sx, sy) = (dx - 0.5 + ((k & 3) as f32 + 0.5) / 4.0, dy - 0.5 + ((k >> 2) as f32 + 0.5) / 4.0);
                    if sx * sx + sy * sy <= r * r {
                        n += 1;
                    }
                }
                n as f32 / 16.0
            } else {
                (r + 0.5 - super::sqrtf(dx * dx + dy * dy)).clamp(0.0, 1.0)
            };
            if cover > 0.0 {
                if let Some(d) = p.px(px, py) {
                    *d = mix(*d, color, cover * alpha);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- the power key's droplet

/// The liquid edge beside the power key (the owner, 3 December: "once you click that, there
/// also appears this satisfying liquid edge on the screen around it, that liquidly appears
/// there, that then gives you the option to pull on that and open the agent page ... black on
/// all designs ... look at the Apple iOS design of that ... Camera Control").
///
/// How Apple makes it (read from iOS 27's DropletUI, CameraOverlayAngel and SpringBoard; see
/// the port's notes): a black container mostly off-screen and the screen's edge, blurred
/// together and cut at half: a metaball, with concave fillets where the two meet. Here the same
/// shape is an exact field: the smooth union of a rounded box and the half-plane beyond the
/// edge, its fillet the droplet's radius. Its springs are Apple's: the shape on damping 0.7,
/// response 0.3 (the button hints); the swell on 1.0 and 0.4; the zoom to the whole screen on
/// 1.1 and 0.424 (the camera's launch from its button).
pub mod droplet {
    use super::super::{expf, sinf};

    const SCALE: f32 = 2.0;
    const W: f32 = 360.0;
    const H: f32 = 800.0;
    /// interactions::agent_open::spring (round 31): iOS's full-screen cover, response 0.344 s,
    /// damping ratio 1.
    const OPEN_RESPONSE: f32 = 0.344;
    /// interactions::agent_open::close_tau (rounds 33 and 34): closing is the exponential curve
    /// at full speed from the first frame, x = e^(−t / tau): 63 % of the way back after 75 ms,
    /// 95 % after 225. One movement, and nothing follows it (no wobble).
    const CLOSE_TAU: f32 = 0.075;
    /// The glide's shortest tau (tokens::glide::LEAST): let go by a hand faster than the
    /// curve begins, its tau is shortened to the hand's, never below this (spring.js glideTo).
    const LEAST_TAU: f32 = 0.04;
    /// interactions::agent_open seen_from and whole_at: the agent's page is seen from 0.88 of
    /// the pour and whole at 0.995 (agent.js `app.style.opacity`).
    pub const SEEN_FROM: f32 = 0.88;
    const WHOLE_AT: f32 = 0.995;
    /// tokens::springs::SHEET: agent.js's `p` is a spring on 'sheet' (0.42 s, damping ratio 1),
    /// and the screen let go short of closing goes back to 1 on it with the hand's velocity
    /// (`p.to(1, { velocity })`).
    const SHEET: (f32, f32) = (0.42, 1.0);
    /// Held from the bottom edge, the outline follows the finger between these (agent.js `lip`:
    /// `clamp(1 + dy / span(), 0.02, 1.02)`).
    const LIP_LEAST: f32 = 0.02;
    const LIP_MOST: f32 = 1.02;
    /// tokens::duration::QUICK (140 ms): the page arrived after the pour had passed SEEN_FROM,
    /// it comes in over this on the design's ease-out.
    const QUICK: f32 = 0.14;
    /// interactions::droplet hint (0.4, 1) and hintBy 10: when the agent has answered and its
    /// page is closed the plateau swells by HINT_BY and back, with a beckon (agent.js `hint`).
    const HINT: (f32, f32) = (0.4, 1.0);
    const HINT_BY: f32 = 10.0;
    /// The first beckon comes this long after it appears (agent.js `beckonAt = born + 1400`).
    const FIRST_BECKON: f32 = 1.4;
    /// A press that moved less than this is a tap (the drag helper's slop, 3): it kicks the
    /// liquid by TAP_KICK beckons (agent.js `onTap`).
    const TAP_SLOP: f32 = 3.0;
    const TAP_KICK: f32 = 1.4;
    /// Springs come to rest within these of their place, in the value's own units (position
    /// px and px/s; the pour's progress and progress/s), never a share of the target.
    const PX: (f32, f32) = (0.01, 0.1);
    const UNIT: (f32, f32) = (0.0005, 0.01);
    /// The finger's speed is forgotten when it stops: after IDLE_GRACE s without a move it
    /// fades on IDLE_TAU (a pull held still and then let go is no flick).
    const IDLE_GRACE: f32 = 0.03;
    const IDLE_TAU: f32 = 0.03;
    /// The power key on the Moto G Play 2024: logical rows 261 to 334 at the right edge
    /// (measured from Motorola's renders, ±5).
    pub const KEY_Y: f32 = 297.5;
    pub const KEY_LEN: f32 = 72.0;
    // interactions::droplet (round 32): a liquid, not a box with fillets. From the edge an S
    // to a flat middle, the middle, an S back: the plateau `plateau` long, `out` from the edge
    // at rest; each shoulder `shoulder` + `grows` per px it stands out, one cubic with its first
    // handle on the edge EASE.0 of the shoulder before its end and its second on the plateau's
    // line EASE.1 before its end (tangent at both ends: no corner)
    const EASE: (f32, f32) = (0.42, 0.62);
    /// Alive: it breathes, and every BECKON_EVERY s it bulges once (a kick of BECKON px/s on
    /// the wobble spring) to say it can be pulled.
    const BREATH: f32 = 1.6;
    const BREATH_RATE: f32 = 2.1;
    const BECKON_EVERY: f32 = 3.2;
    const BECKON: f32 = 150.0;
    const WOBBLE: (f32, f32) = (0.5, 0.42);
    /// Its own shape's spring (it comes, it returns).
    const SHAPE: (f32, f32) = (0.34, 0.62);
    /// Pulled: its middle follows the finger along the edge by FOLLOWS, the plateau grows by a
    /// quarter of the pull.
    const FOLLOWS: f32 = 0.5;
    /// Pulled this far in (or flicked in), it opens the agent's page; pushed back this far
    /// toward the edge, the agent goes away.
    pub const COMMIT: f32 = 96.0;
    const FLICK: f32 = 550.0;
    pub const PUSH_AWAY: f32 = 14.0;
    /// The agent's screen poured out of it: in to the far side + SWEEP, the plateau's half to
    /// half the edge + SWEEP, the shoulders longer by WAVE·sin(πp); its black gives way to the
    /// screen's tone over the first MELTS of the way.
    const SWEEP: f32 = 60.0;
    const WAVE: f32 = 150.0;
    const MELTS: f32 = 0.25;
    /// interactions::droplet::dots (round 33): three dots in the accent on the black while it
    /// has not been pulled, GAP apart along the liquid, radius R; one after another swells from
    /// LOW of that to all of it, a round every PERIOD s, each 0.18 of a round after the one
    /// before. They go as it is pulled (gone at GONE_AT px) and as the screen pours out.
    const DOT_R: f32 = 1.7;
    const DOT_GAP: f32 = 7.0;
    const DOT_LOW: f32 = 0.5;
    const DOT_PERIOD: f32 = 1.2;
    const DOT_GONE_AT: f32 = 22.0;

    /// The liquid's numbers on one edge (interactions::droplet, and its `top`, round 33).
    #[derive(Clone, Copy)]
    struct Shape {
        out: f32,
        plateau: f32,
        shoulder: f32,
        grows: f32,
        /// its middle along the edge
        mid: f32,
    }
    /// Beside the power key (round 32).
    const SIDE: Shape = Shape { out: 15.0, plateau: 46.0, shoulder: 30.0, grows: 0.9, mid: KEY_Y };
    /// Hanging from the middle of the top edge over the front camera (round 33, `agentDrop`:
    /// top): pulled DOWN. The camera's hole is NOT measured on the phone: `top.camera` (middle
    /// 180 across and 18 down, radius 10) is the design's estimate from the room the phone's own
    /// band keeps free and Motorola's drawings; OUT reaches 39 down, past it.
    const TOP: Shape = Shape { out: 39.0, plateau: 34.0, shoulder: 12.0, grows: 0.55, mid: 180.0 };
    /// On the top one the dots lie this far down (under the camera), as it stands at rest.
    const TOP_DOTS_AT: f32 = 33.5;

    pub const HIDDEN: u8 = 0;
    pub const SHOWN: u8 = 1;
    pub const HELD: u8 = 2;
    pub const LAUNCH: u8 = 3;
    pub const FADE: u8 = 4;
    /// The agent's screen running back into it (rounds 33 and 34).
    pub const CLOSING: u8 = 5;
    /// The agent's screen held by a finger from the bottom edge (os/agent.js `lip`, round 35:
    /// it is left as any application is): it IS the liquid's outline at the finger's p.
    pub const TRACK: u8 = 6;
    /// Let go short of closing: back to the whole screen on the sheet spring.
    pub const BACK: u8 = 7;

    /// What a release did.
    pub const NOTHING: u8 = 0;
    pub const OPEN: u8 = 1;
    pub const AWAY: u8 = 2;

    #[derive(Clone, Copy, Default)]
    struct Spr {
        x: f32,
        v: f32,
        to: f32,
    }

    impl Spr {
        const fn at(x: f32) -> Self {
            Spr { x, v: 0.0, to: x }
        }
        fn step(&mut self, dt: f32, (response, ratio): (f32, f32), (near, slow): (f32, f32)) -> bool {
            if self.x == self.to && self.v == 0.0 {
                return false;
            }
            let w = core::f32::consts::TAU / response;
            let (k, c) = (w * w, 2.0 * ratio * w);
            let h = dt / 4.0;
            for _ in 0..4 {
                let a = -k * (self.x - self.to) - c * self.v;
                self.v += a * h;
                self.x += self.v * h;
            }
            // at rest within its own units (round 35 audit: a share of `to` let the liquid's
            // middle, 297.5 along, settle with a jump of more than a device pixel)
            if (self.x - self.to).abs() < near && self.v.abs() < slow {
                self.x = self.to;
                self.v = 0.0;
            }
            true
        }
        fn moving(&self) -> bool {
            self.x != self.to || self.v != 0.0
        }
    }

    /// The outline at one moment: out, the plateau's half, its middle along the edge, the
    /// shoulder (logical px).
    #[derive(Clone, Copy, Default, PartialEq)]
    pub struct Outline {
        o: f32,
        half: f32,
        cy: f32,
        sh: f32,
    }

    impl Outline {
        /// Nowhere.
        pub const ZERO: Outline = Outline { o: 0.0, half: 0.0, cy: 0.0, sh: 0.0 };

        /// How far in from its edge it reaches at `a` along it (logical px; 0: not there).
        pub fn at(&self, a: f32) -> f32 {
            if self.o < 0.3 {
                return 0.0;
            }
            let d = (a - self.cy).abs();
            if d <= self.half {
                return self.o;
            }
            self.o * shoulder_at(1.0 - (d - self.half) / self.sh.max(0.01))
        }
    }

    /// (Copied as it was printed: Display gives back what that print covered as it moves.)
    #[derive(Clone, Copy)]
    pub struct Droplet {
        pub phase: u8,
        /// At the top edge (round 33) rather than beside the power key.
        top: bool,
        out: Spr,
        plateau: Spr,
        cy: Spr,
        wobble: Spr,
        /// The pour: its progress on the cover spring, and the shape it started from (out,
        /// plateau's half, middle, shoulder).
        pour: Spr,
        from: (f32, f32, f32, f32),
        alpha: f32,
        /// The agent's page is in front (it fades in once the pour has passed SEEN_FROM); in
        /// FADE, how long it has faded and whether by time (the page came late) or by the pour.
        arrived: bool,
        fade_t: f32,
        late: bool,
        /// Closing: how long it has run, and whether the liquid goes into the edge with it (the
        /// agent goes) or stays (round 34); `waiting`: held whole until the app under it has
        /// handed over a frame (Display lets it go).
        close_t: f32,
        going: bool,
        waiting: bool,
        /// Where the closing runs from (1: the whole screen; less: let go by a finger that had
        /// drawn it in) and its tau (CLOSE_TAU, shorter for a hand faster than the curve).
        close_p: f32,
        close_tau: f32,
        /// Held from the bottom edge: the p the finger's way counts from (1, or where a screen
        /// going back to 1 was caught). The p itself is `pour.x` (TRACK, BACK).
        lip_base: f32,
        /// Going back to 1 while the surface still holds the app under it: the page is not
        /// seen through the outline until it is in the surface (`page_in`).
        page_wait: bool,
        /// Leaving into the edge (the agent went with its page closed): on the closing curve,
        /// from (out, plateau) as they stood, on `leave_tau` (shorter if pushed away faster).
        leaving: bool,
        leave_t: f32,
        leave_tau: f32,
        leave_from: (f32, f32),
        /// The answered swell (agent.js `grow2`), and whether the agent had answered.
        hint: Spr,
        answered: bool,
        /// The finger, in the edge's terms (along it, in from it): where it came down, how far
        /// in it has pulled, how far it has moved at most, its speed in.
        start: (f32, f32),
        held_cy: f32,
        pull: f32,
        moved: f32,
        last: (f32, f32),
        speed: f32,
        t: f32,
        beckon_in: f32,
        /// The tone of the agent's screen, which the droplet's black gives way to as it pours.
        pub tone: u32,
    }

    /// One shoulder's curve at parameter `u` (0 at the edge, 1 at the plateau): how far out it
    /// stands (a share of `out`) and how far along it is (a share of the shoulder).
    const fn cubic(u: f32) -> (f32, f32) {
        let (a, b) = (1.0 - u, u);
        let out = 3.0 * a * b * b + b * b * b;
        let along = 3.0 * a * a * b * EASE.0 + 3.0 * a * b * b * (1.0 - (1.0 - EASE.1)) + b * b * b;
        (out, along)
    }

    /// How far out the shoulder stands at `along` (0 to 1 of its length from the edge), a share
    /// of the droplet's out: the curve's parameter found by halving (it rises with `along`).
    fn shoulder_at(along: f32) -> f32 {
        if along <= 0.0 {
            return 0.0;
        }
        if along >= 1.0 {
            return 1.0;
        }
        // (from the table: a print asks at every row, and the halving was most of its time)
        let f = along * SHOULDER_STEPS as f32;
        let i = (f as usize).min(SHOULDER_STEPS - 1);
        let (a, b) = (SHOULDER[i], SHOULDER[i + 1]);
        a + (b - a) * (f - i as f32)
    }

    /// The same by halving, exact (the table is made from it at compile time).
    const fn shoulder_halved(along: f32) -> f32 {
        if along <= 0.0 {
            return 0.0;
        }
        if along >= 1.0 {
            return 1.0;
        }
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        let mut k = 0;
        while k < 24 {
            let mid = (lo + hi) * 0.5;
            if cubic(mid).1 < along { lo = mid } else { hi = mid }
            k += 1;
        }
        cubic((lo + hi) * 0.5).0
    }

    const SHOULDER_STEPS: usize = 256;
    /// `shoulder_halved` at every 256th of the shoulder: read between two by a straight line, it
    /// is within 1/10 000 of the curve (a tenth of a device px at the whole screen's 840).
    static SHOULDER: [f32; SHOULDER_STEPS + 1] = {
        let mut t = [0.0f32; SHOULDER_STEPS + 1];
        let mut i = 0;
        while i <= SHOULDER_STEPS {
            t[i] = shoulder_halved(i as f32 / SHOULDER_STEPS as f32);
            i += 1;
        }
        t
    };

    /// How much of the agent's page is seen through the outline at `p` (agent.js
    /// `app.style.opacity`: from SEEN_FROM, whole at WHOLE_AT).
    fn seen(p: f32) -> f32 {
        ((p - SEEN_FROM) / (WHOLE_AT - SEEN_FROM)).clamp(0.0, 1.0)
    }

    impl Droplet {
        pub const fn new() -> Self {
            Droplet {
                phase: HIDDEN, top: false, out: Spr::at(0.0), plateau: Spr::at(SIDE.plateau), cy: Spr::at(KEY_Y), wobble: Spr::at(0.0),
                pour: Spr::at(0.0), from: (0.0, 0.0, KEY_Y, SIDE.shoulder), alpha: 1.0, arrived: false, fade_t: 0.0, late: false,
                close_t: 0.0, going: false, waiting: false, close_p: 1.0, close_tau: CLOSE_TAU, lip_base: 1.0, page_wait: false, leaving: false, leave_t: 0.0, leave_tau: CLOSE_TAU, leave_from: (0.0, 0.0),
                hint: Spr::at(0.0), answered: false, start: (0.0, 0.0), held_cy: KEY_Y,
                pull: 0.0, moved: 0.0, last: (0.0, 0.0), speed: 0.0, t: 0.0, beckon_in: BECKON_EVERY, tone: 0xff00_0000,
            }
        }

        fn g(&self) -> Shape {
            if self.top { TOP } else { SIDE }
        }
        /// The edge's length and the screen's depth from it (logical px).
        fn along(&self) -> f32 {
            if self.top { W } else { H }
        }
        fn depth(&self) -> f32 {
            if self.top { H } else { W }
        }
        /// A logical point in the edge's terms: (along it, in from it).
        fn edge_xy(&self, x: f32, y: f32) -> (f32, f32) {
            if self.top { (x, y) } else { (y, W - x) }
        }

        /// A new droplet that keeps what is not its own movement: the tone, the edge it is on,
        /// its clock and whether the agent had answered.
        fn fresh(&self) -> Droplet {
            let mut d = Droplet::new();
            (d.tone, d.top, d.t, d.answered) = (self.tone, self.top, self.t, self.answered);
            d
        }

        /// At the top edge or beside the power key (`agentDrop`): taken at once, unless it is
        /// pouring, closing, leaving or held (then when it is next at rest).
        pub fn set_top(&mut self, top: bool) {
            if top == self.top || self.leaving || matches!(self.phase, HELD | LAUNCH | FADE | CLOSING | TRACK | BACK) {
                return;
            }
            let phase = self.phase;
            *self = self.fresh();
            self.top = top;
            let g = self.g();
            self.cy = Spr::at(g.mid);
            self.held_cy = g.mid;
            self.plateau = Spr::at(g.plateau);
            if phase != HIDDEN {
                self.phase = SHOWN;
                self.out = Spr { x: 0.0, v: 0.0, to: g.out };
            }
        }

        pub fn top(&self) -> bool {
            self.top
        }

        /// It comes out of the edge (the agent has come): a wide, shallow bulge that gathers
        /// into its shape on its own spring. Called back while it is still leaving, it turns
        /// round from where it is at the speed it has (agent.js `out.to(G().out)` keeps the
        /// spring's place and speed).
        pub fn show(&mut self) {
            if self.phase != HIDDEN {
                return;
            }
            let g = self.g();
            if self.visible() {
                self.leaving = false;
                self.phase = SHOWN;
                self.out.to = g.out;
                self.plateau.to = g.plateau;
                self.cy.to = g.mid;
                self.beckon_in = FIRST_BECKON;
                return;
            }
            *self = self.fresh();
            self.phase = SHOWN;
            self.cy = Spr::at(g.mid);
            self.held_cy = g.mid;
            self.plateau = Spr { x: g.plateau * 1.7, v: 0.0, to: g.plateau };
            self.out.to = g.out;
            self.beckon_in = FIRST_BECKON;
        }

        /// It goes back into the edge: on the closing curve, at full speed from the first
        /// frame, without a wobble (agent.js `hide`: `bump.set(0); glideTo(out, 0, { kind:
        /// 'close', tau: closeTau })`).
        pub fn hide(&mut self) {
            if matches!(self.phase, SHOWN | HELD) {
                self.leave(0.0);
            }
        }

        /// Into the edge from where it stands: what shows of the wobble, the breath and the
        /// answered swell is folded into the start, so nothing jumps. `push`: the finger's
        /// speed toward the edge (px/s of `out`); faster than the curve begins, tau is
        /// shortened to it, never below LEAST_TAU (spring.js `glideTo`).
        fn leave(&mut self, push: f32) {
            let o0 = self.shape().0.max(0.0);
            let tau = if push > 0.0 && o0 > 0.0 { (o0 / push).clamp(LEAST_TAU, CLOSE_TAU) } else { CLOSE_TAU };
            let p0 = self.plateau.x + self.hint.x;
            self.phase = HIDDEN;
            self.wobble = Spr::at(0.0);
            self.hint = Spr::at(0.0);
            self.leaving = o0 > 0.3;
            self.leave_t = 0.0;
            self.leave_tau = tau;
            self.leave_from = (o0, p0);
            self.out = if self.leaving { Spr { x: o0, v: -o0 / tau, to: 0.0 } } else { Spr::at(0.0) };
            self.plateau = Spr { x: p0, v: 0.0, to: self.g().plateau * 0.6 };
        }

        /// The agent's screen has left: it runs back into the liquid on the closing curve
        /// (rounds 33 and 34), from filling the screen to the liquid at rest; `going` (the agent
        /// has gone too) and the liquid runs back into the edge on the same curve from the same
        /// moment, so everything goes into the edge without a stop on the way.
        pub fn close(&mut self, going: bool) {
            self.close_from(going, 1.0, 0.0);
        }

        /// The closing from `p` of the way (the outline a finger had drawn in, or 1), let go at
        /// `v` (p a second, toward 0 negative): agent.js `shrink(v)`, glideTo's close. A hand
        /// faster than the curve begins shortens its tau until the curve begins at the hand's
        /// speed, never below LEAST_TAU (spring.js `glideTo`): it never jumps or overshoots.
        pub fn close_from(&mut self, going: bool, p: f32, v: f32) {
            *self = self.fresh();
            let g = self.g();
            let p = p.clamp(0.0, LIP_MOST);
            self.phase = CLOSING;
            self.going = going;
            self.close_t = 0.0;
            self.close_p = p;
            self.close_tau = if p > 0.0 && -v > 0.0 { (p / -v).clamp(LEAST_TAU, CLOSE_TAU) } else { CLOSE_TAU };
            self.out = Spr::at(g.out);
            self.plateau = Spr::at(g.plateau);
            self.cy = Spr::at(g.mid);
            self.held_cy = g.mid;
        }

        /// The agent's screen held by a finger from the bottom edge (os/agent.js `lip`, round
        /// 35): while it drags, the screen IS the liquid's outline at p = 1 + `way` (the
        /// finger's way since the drag began, a share of the span; up is negative), between
        /// LIP_LEAST and LIP_MOST. Caught while it goes back to 1, the way counts from where it
        /// stands, so nothing jumps. `going`: the agent has gone (the liquid at rest is itself
        /// in the edge). The p drawn.
        pub fn track(&mut self, way: f32, going: bool) -> f32 {
            if self.phase != TRACK {
                let base = if self.phase == BACK { self.pour.x } else { 1.0 };
                let was_going = self.phase == BACK && self.going;
                // (caught on its way back before the page was in the surface: the app under it is
                // there still, never seen through the outline)
                let page_wait = self.phase == BACK && self.page_wait;
                *self = self.fresh();
                let g = self.g();
                self.phase = TRACK;
                self.going = going || was_going;
                self.lip_base = base;
                self.page_wait = page_wait;
                self.out = Spr::at(g.out);
                self.plateau = Spr::at(g.plateau);
                self.cy = Spr::at(g.mid);
                self.held_cy = g.mid;
            }
            let p = (self.lip_base + way).clamp(LIP_LEAST, LIP_MOST);
            self.pour = Spr::at(p);
            self.alpha = if self.page_wait { 1.0 } else { 1.0 - seen(p) };
            p
        }

        /// Held from the bottom edge or going back to 1: the p it stands at and its speed.
        pub fn tracked(&self) -> Option<(f32, f32)> {
            matches!(self.phase, TRACK | BACK).then_some((self.pour.x, self.pour.v))
        }

        /// Let go short of closing (agent.js: `p.to(1, { velocity })`): back to the whole
        /// screen on the sheet spring at the hand's speed `v` (p a second), the agent's page
        /// seen again from SEEN_FROM on the way. `page`: the surface holds the page already;
        /// else (the app under it is seen round the outline) the page is not seen through the
        /// outline until it is (`page_in`).
        pub fn track_back(&mut self, v: f32, page: bool) {
            if self.phase == TRACK {
                self.phase = BACK;
                self.pour.v = v.clamp(-40.0, 40.0);
                self.pour.to = 1.0;
                self.page_wait = !page;
            }
        }

        /// The surface holds the agent's page again (a frame was handed over while it goes back).
        /// Come after the way had passed where the page is first seen, it comes in on its own
        /// short ease (QUICK), as a page late for the opening does, never cut in at the way's
        /// place.
        pub fn page_in(&mut self) {
            if !self.page_wait {
                return;
            }
            self.page_wait = false;
            if self.phase == BACK && self.pour.x >= SEEN_FROM {
                self.late = true;
                self.fade_t = 0.0;
            }
        }

        /// Let go to close (agent.js `shrink(v)`): the closing from where the outline stands, at
        /// the hand's speed `v` (p a second).
        pub fn track_close(&mut self, v: f32) {
            if let Some((p, _)) = self.tracked() {
                let going = self.going;
                self.close_from(going, p, v);
            }
        }

        /// Held whole, the closing not begun, until `go`: Display waits for the app under it to
        /// hand over a frame, so the screen never runs back over the agent's last one.
        pub fn hold(&mut self) {
            if self.phase == CLOSING {
                self.waiting = true;
            }
        }

        pub fn go(&mut self) {
            self.waiting = false;
        }

        pub fn waiting(&self) -> bool {
            self.phase == CLOSING && self.waiting
        }

        /// The agent has gone while its screen runs back: the liquid goes with it.
        pub fn go_too(&mut self) {
            if self.phase == CLOSING {
                self.going = true;
            }
        }

        /// Whether the agent has answered. When it has, with its page closed, the liquid swells
        /// once by HINT_BY and back and beckons (agent.js `hint`).
        pub fn set_answered(&mut self, on: bool) {
            if on && !self.answered && matches!(self.phase, SHOWN | HELD) {
                self.hint = Spr { x: self.hint.x, v: self.hint.v, to: HINT_BY };
                self.wobble.v += BECKON;
            }
            self.answered = on;
        }

        /// How much of the screen the closing still fills (1 to 0).
        fn closing(&self) -> f32 {
            self.close_p * expf(-self.close_t / self.close_tau)
        }

        /// How far the screen stands poured out of the liquid now, while it runs back into it or
        /// a finger holds it (None: neither).
        pub fn lip_p(&self) -> Option<f32> {
            match self.phase {
                CLOSING => Some(self.closing()),
                TRACK | BACK => Some(self.pour.x),
                _ => None,
            }
        }

        /// The shape now in the edge's terms: out, the plateau's half, its middle along the
        /// edge, the shoulder (logical px).
        fn shape(&self) -> (f32, f32, f32, f32) {
            let lerp = |a: f32, b: f32, k: f32| a + (b - a) * k;
            let pour = |(o, half, cy, sh): (f32, f32, f32, f32), p: f32| {
                (
                    lerp(o, self.depth() + SWEEP, p),
                    lerp(half, self.along() / 2.0 + SWEEP, (1.2 * p).min(1.0)),
                    lerp(cy, self.along() / 2.0, p),
                    sh + WAVE * sinf(core::f32::consts::PI * p.min(1.0)),
                )
            };
            if matches!(self.phase, LAUNCH | FADE) {
                return pour(self.from, self.pour.x.clamp(0.0, 1.05));
            }
            let g = self.g();
            let breath = BREATH * sinf(self.t * BREATH_RATE);
            if let Some(p) = self.lip_p() {
                // the outline of opening, run back from the whole screen to the liquid at rest,
                // breathing as it will at rest (agent.js keeps `idle` while it closes: the liquid
                // it ends in is the one that goes on, no step); going, from a liquid that is
                // itself running back into the edge. Held from the bottom edge, the same outline
                // at the finger's p (agent.js: one `p` for both)
                let o = if self.going { g.out * p } else { g.out + breath };
                return pour((o, g.plateau / 2.0, g.mid, g.shoulder + g.grows * o), p);
            }
            let alive = if self.phase == SHOWN && self.out.x > 0.5 { breath } else { 0.0 };
            let o = (self.out.x + self.wobble.x + alive).max(0.0);
            (o, (self.plateau.x + self.hint.x) / 2.0, self.cy.x, g.shoulder + g.grows * o)
        }

        /// How far in from its edge the droplet reaches at `a` along it (logical px; 0: not
        /// there): rows down the right edge beside the power key, columns across the top.
        pub fn reach_at(&self, a: f32) -> f32 {
            self.outline().at(a)
        }

        /// Its outline as it stands now, worked out once (a print asks how far it reaches at every
        /// row: the shape, its breath's sine with it, is the same for all of them).
        pub fn outline(&self) -> Outline {
            let (o, half, cy, sh) = self.shape();
            Outline { o, half, cy, sh }
        }

        /// The colour it is drawn in now: black, giving way to the agent's screen's tone over
        /// the first quarter of the pour (and back to black over the last of the closing).
        pub fn colour(&self) -> u32 {
            let p = match self.phase {
                LAUNCH | FADE => self.pour.x,
                CLOSING | TRACK | BACK => self.lip_p().unwrap_or(0.0),
                _ => return 0xff00_0000,
            };
            let k = (p / MELTS).clamp(0.0, 1.0);
            let ch = |s: u32| (((self.tone >> s) & 255) as f32 * k) as u32;
            0xff00_0000 | ch(16) << 16 | ch(8) << 8 | ch(0)
        }

        /// A finger lands at (x, y), logical px, at `t` s: true if it takes the droplet.
        pub fn press(&mut self, x: f32, y: f32, t: f32) -> bool {
            if self.phase != SHOWN {
                return false;
            }
            let (a, d) = self.edge_xy(x, y);
            let (o, half, cy, sh) = self.shape();
            if d > o + 30.0 || (a - cy).abs() > half + sh * 0.5 + 24.0 {
                return false;
            }
            self.phase = HELD;
            self.start = (a, d);
            self.held_cy = self.cy.x;
            self.pull = 0.0;
            self.moved = 0.0;
            self.last = (d, t);
            self.speed = 0.0;
            // (as agent.js onStart: `bump.set(0)`, and held it does not breathe)
            self.wobble = Spr::at(0.0);
            true
        }

        /// The finger's speed is forgotten once it has stopped: Touch reports changes only, so
        /// a finger held still says nothing, and its last moving speed must not outlive it.
        fn forget(&mut self, t: f32) {
            let idle = t - self.last.1 - IDLE_GRACE;
            if idle > 0.0 {
                self.speed *= expf(-idle / IDLE_TAU);
            }
        }

        /// The finger moved: the droplet follows it in, one to one (pushed back toward the edge
        /// it gives half as much and keeps 3, agent.js onMove); its middle follows it along the
        /// edge by half, and its plateau grows by a quarter of the pull.
        pub fn drag(&mut self, x: f32, y: f32, t: f32) {
            if self.phase != HELD {
                return;
            }
            let g = self.g();
            let (a, d) = self.edge_xy(x, y);
            self.pull = d - self.start.1;
            self.moved = self.moved.max((a - self.start.0).abs()).max(self.pull.abs());
            self.forget(t);
            let dt = t - self.last.1;
            if dt > 0.004 {
                let v = (d - self.last.0) / dt;
                self.speed = self.speed * 0.4 + v * 0.6;
                self.last = (d, t);
            }
            let follow = (a - self.start.0).clamp(-70.0, 70.0) * FOLLOWS;
            let out = if self.pull >= 0.0 { g.out + self.pull } else { (g.out + self.pull * 0.5).max(3.0) };
            for (s, to) in [(&mut self.out, out), (&mut self.plateau, g.plateau + self.pull.max(0.0) / 4.0), (&mut self.cy, self.held_cy + follow)] {
                s.to = to;
                s.x = to;
                s.v = 0.0;
            }
        }

        /// The finger lifted at `t` s: OPEN if the agent's page is to open, AWAY if it was
        /// pushed back into the edge, else NOTHING (it returns on its own spring with the
        /// finger's speed; a tap kicks it in).
        pub fn release(&mut self, t: f32) -> u8 {
            if self.phase != HELD {
                return NOTHING;
            }
            let g = self.g();
            self.forget(t);
            // (os/agent.js: pulled `commit − out` from where it stands, or flicked in)
            if self.pull >= COMMIT - g.out || self.speed >= FLICK {
                self.launch();
                return OPEN;
            }
            if self.pull <= -PUSH_AWAY + 0.5 {
                // into the edge at the speed it was pushed (it moved at half the finger's)
                self.leave((-self.speed * 0.5).max(0.0));
                return AWAY;
            }
            self.phase = SHOWN;
            self.out.to = g.out;
            self.out.v = (if self.pull < 0.0 { self.speed * 0.5 } else { self.speed }).clamp(-2000.0, 2000.0);
            self.plateau.to = g.plateau;
            self.cy.to = g.mid;
            self.beckon_in = BECKON_EVERY;
            if self.moved < TAP_SLOP {
                // a tap: it is kicked in as by a beckon, stronger (agent.js onTap)
                self.out.v = 0.0;
                self.wobble.v += TAP_KICK * BECKON;
            }
            NOTHING
        }

        /// The agent's screen pours out of it (round 32): cut by the same outline as it grows
        /// on Apple's cover spring. Thrown open, the pour keeps the finger's speed (agent.js
        /// `grow(v / depth())`), in progress a second over the way the outline runs; never more
        /// than the spring's own w, so the critically damped pour cannot pass 1 (nothing under
        /// it is given back while it pours).
        fn launch(&mut self) {
            self.from = self.shape();
            self.phase = LAUNCH;
            let way = (self.depth() + SWEEP - self.from.0).max(1.0);
            let w = core::f32::consts::TAU / OPEN_RESPONSE;
            self.pour = Spr { x: 0.0, v: (self.speed.max(0.0) / way).min(w), to: 1.0 };
        }

        /// The agent's page is in front: it is seen from SEEN_FROM of the pour and whole at
        /// WHOLE_AT (agent.js `app.style.opacity`), and what filled the screen goes.
        pub fn fade(&mut self) {
            if self.phase == LAUNCH && !self.arrived {
                self.arrived = true;
                // (it came after the pour had passed where it is first seen: it comes in on its
                // own short ease, not cut in at the pour's place)
                self.late = self.pour.x >= SEEN_FROM;
            }
        }

        /// One frame; true while anything moves.
        pub fn step(&mut self, dt: f32) -> bool {
            let dt = dt.clamp(0.0, 0.05);
            self.t += dt;
            if self.phase == CLOSING {
                if self.waiting {
                    // held whole: nothing moves, nothing to print again until it goes
                    return false;
                }
                self.close_t += dt;
                // (ended where what is left of the way, 0.0005 of 405, is a fifth of a point:
                // the liquid at rest it hands over to shows no step)
                if self.closing() < 0.0005 {
                    let going = self.going;
                    *self = self.fresh();
                    if !going {
                        // the liquid at rest, and still (round 34: no wobble after it)
                        let g = self.g();
                        self.phase = SHOWN;
                        self.out = Spr::at(g.out);
                        self.plateau = Spr::at(g.plateau);
                        self.cy = Spr::at(g.mid);
                        self.held_cy = g.mid;
                    }
                }
                return true;
            }
            if self.phase == TRACK {
                // the finger holds it: it moves only as the finger does (printed at each move)
                return false;
            }
            if self.phase == BACK {
                if self.page_wait && !self.pour.moving() {
                    // back at 1 before the page is in the surface: the tone over all of it (never
                    // the app under it bare) until the page comes (`page_in`), nothing to print
                    return false;
                }
                self.pour.step(dt, SHEET, UNIT);
                self.alpha = if self.page_wait {
                    1.0
                } else if self.late {
                    self.fade_t += dt;
                    1.0 - super::ease_out(self.fade_t / QUICK)
                } else {
                    1.0 - seen(self.pour.x)
                };
                if !self.pour.moving() && self.alpha <= 0.0 {
                    // whole again: the agent's page alone, nothing over it
                    *self = self.fresh();
                }
                return true;
            }
            if self.leaving {
                // x = x0 · e^(−t / tau): the closing's own curve, at full speed from the first frame
                self.leave_t += dt;
                let k = expf(-self.leave_t / self.leave_tau);
                let ((o0, p0), tau, p_to) = (self.leave_from, self.leave_tau, self.g().plateau * 0.6);
                self.out = Spr { x: o0 * k, v: -o0 * k / tau, to: 0.0 };
                self.plateau = Spr { x: p_to + (p0 - p_to) * k, v: -(p0 - p_to) * k / tau, to: p_to };
                self.cy.step(dt, SHAPE, PX);
                if self.out.x < 0.3 {
                    self.leaving = false;
                    self.out = Spr::at(0.0);
                    self.plateau = Spr::at(p_to);
                }
                return true;
            }
            let mut moving = false;
            if matches!(self.phase, LAUNCH | FADE) {
                moving |= self.pour.step(dt, (OPEN_RESPONSE, 1.0), UNIT);
                if self.phase == LAUNCH && self.arrived && self.pour.x >= SEEN_FROM {
                    // seen from here on the pour's own progress (or, `late`, on its own ease):
                    // decided when the page came, never by how far one frame's step went past
                    self.phase = FADE;
                    self.fade_t = 0.0;
                }
            } else {
                moving |= self.out.step(dt, SHAPE, PX);
                moving |= self.plateau.step(dt, SHAPE, PX);
                moving |= self.cy.step(dt, SHAPE, PX);
                moving |= self.wobble.step(dt, WOBBLE, PX);
                moving |= self.hint.step(dt, HINT, PX);
                if self.hint.to > 0.0 && !self.hint.moving() {
                    // swelled: and back (agent.js `grow2.to(hintBy).then(() => grow2.to(0))`)
                    self.hint.to = 0.0;
                    moving = true;
                }
                if self.phase == SHOWN {
                    // it says it can be pulled: once every few seconds it bulges in
                    self.beckon_in -= dt;
                    if self.beckon_in <= 0.0 {
                        self.beckon_in = BECKON_EVERY;
                        self.wobble.v += BECKON;
                    }
                }
            }
            if self.phase == FADE {
                self.fade_t += dt;
                self.alpha = if self.late {
                    1.0 - super::ease_out(self.fade_t / QUICK)
                } else {
                    1.0 - ((self.pour.x - SEEN_FROM) / (WHOLE_AT - SEEN_FROM)).clamp(0.0, 1.0)
                };
                if self.alpha <= 0.0 {
                    *self = self.fresh();
                    return true;
                }
                moving = true;
            }
            // it breathes while it is out: always a frame to draw
            moving || self.phase == HELD || self.phase == SHOWN
        }

        /// It moves on its own (a frame would print it differently): out and breathing, pouring,
        /// fading, closing, going back to 1 or leaving; not while a finger holds the screen still,
        /// a closing waits for the app under it, or it waits at 1 for the agent's page.
        pub fn animates(&self) -> bool {
            self.visible()
                && self.phase != TRACK
                && !self.waiting()
                && !(self.phase == BACK && self.page_wait && !self.pour.moving())
        }

        /// Shown at all (or on its way in or out).
        pub fn visible(&self) -> bool {
            self.phase != HIDDEN || self.out.x > 0.3 || self.out.moving()
        }

        /// Filling the screen: Display holds the app's frames back.
        pub fn covers(&self) -> bool {
            matches!(self.phase, LAUNCH | FADE)
        }

        /// Logical (along, in) ranges to device (x0, y0, x1, y1).
        fn device(&self, a0: f32, a1: f32, d: f32) -> (u32, u32, u32, u32) {
            let (a0, a1) = (a0.max(0.0), a1.min(self.along()));
            let d = d.min(self.depth());
            if self.top {
                ((a0 * SCALE) as u32, 0, (a1 * SCALE) as u32, (d * SCALE) as u32)
            } else {
                (((W - d) * SCALE) as u32, (a0 * SCALE) as u32, (W * SCALE) as u32, (a1 * SCALE) as u32)
            }
        }

        /// The device rows and columns it can reach this frame (x0, y0, x1, y1).
        pub fn bounds(&self) -> (u32, u32, u32, u32) {
            let (o, half, cy, sh) = self.shape();
            let (x0, y0, x1, y1) = self.device(cy - half - sh - 1.0, cy + half + sh + 1.0, o + BREATH + 2.0);
            (x0, y0, x1.max(x0), y1.max(y0))
        }

        /// The hit area for a finger, device px (x0, y0, x1, y1), while it can be taken.
        pub fn hit(&self) -> Option<(u32, u32, u32, u32)> {
            if self.phase != SHOWN {
                return None;
            }
            let (o, half, cy, sh) = self.shape();
            let half = half + sh * 0.5 + 24.0;
            Some(self.device(cy - half, cy + half, o + 30.0))
        }

        /// How much of the device pixel (px, py) the droplet covers, 0 to 1.
        pub fn cover(&self, px: u32, py: u32) -> f32 {
            let (a, d) = if self.top { (px, py) } else { (py, (W * SCALE) as u32 - 1 - px) };
            let reach = self.reach_at((a as f32 + 0.5) / SCALE) * SCALE;
            ((reach - d as f32).clamp(0.0, 1.0)) * self.alpha
        }

        pub fn alpha(&self) -> f32 {
            self.alpha
        }

        /// Its middle along the edge now (logical px).
        pub fn middle(&self) -> f32 {
            self.shape().2
        }

        /// The three loading dots (round 33), device px: their middles and radii, while it has
        /// not been pulled.
        pub fn dots(&self, mut f: impl FnMut(f32, f32, f32)) {
            // poured out they go with the screen, and they come back as it runs in: gone past a
            // twelfth of the way (agent.js `clamp(1 − p · 12)`), so they never pop in at the end
            // of a closing. Where they stand is the liquid's own place, not the pour's outline
            let g = self.g();
            let (p, (o, cy), going) = match self.phase {
                SHOWN | HELD => {
                    let (o, _, cy, _) = self.shape();
                    (0.0, (o, cy), 1.0)
                }
                LAUNCH | FADE => (self.pour.x, (self.from.0, self.from.2), 1.0),
                CLOSING | TRACK | BACK => {
                    let p = self.lip_p().unwrap_or(0.0);
                    if self.going { (p, (g.out * p, g.mid), p) } else { (p, (g.out + BREATH * sinf(self.t * BREATH_RATE), g.mid), 1.0) }
                }
                _ => return,
            };
            let seen = (1.0 - self.pull.max(0.0) / DOT_GONE_AT).clamp(0.0, 1.0) * (1.0 - p * 12.0).clamp(0.0, 1.0) * (self.out.x / g.out).clamp(0.0, 1.0) * going;
            if seen < 0.02 {
                return;
            }
            // half way out beside the key; under the camera at the top
            let d = if self.top { TOP_DOTS_AT + (o - g.out) } else { (o / 2.0 + 0.5).max(5.0) };
            for i in 0..3 {
                let a = cy + (i as f32 - 1.0) * DOT_GAP;
                let u = 0.5 + 0.5 * sinf((self.t / DOT_PERIOD - i as f32 * 0.18) * core::f32::consts::TAU);
                let r = DOT_R * (DOT_LOW + (1.0 - DOT_LOW) * u) * seen;
                let (x, y) = if self.top { (a, d) } else { (W - d, a) };
                f(x * SCALE, y * SCALE, r * SCALE);
            }
        }
    }
}

/// How far the top droplet reaches down at each column (device px), for a print to fill once:
/// a row composed at a time then reads it rather than working the curve out at every pixel.
pub fn reach_columns(d: &droplet::Droplet, out: &mut [f32]) {
    let o = d.outline();
    for (x, r) in out.iter_mut().enumerate() {
        *r = if d.visible() { o.at((x as f32 + 0.5) / 2.0) * 2.0 } else { 0.0 };
    }
}

/// `a` with `b` laid over it by `w` of 256 (the whole-cover pixels of a translucent print share
/// one weight, worked out once).
fn mix_w(a: u32, b: u32, w: u32) -> u32 {
    let ch = |s: u32| ((((a >> s) & 255) * (256 - w) + ((b >> s) & 255) * w) >> 8) << s;
    0xff00_0000 | ch(16) | ch(8) | ch(0)
}

/// The droplet over what is under it, inside its bounds and the pen's clip: beside the power key
/// each row a span from the edge, its inner end the only pixel mixed by its cover; at the top each
/// column one (`cols`: its reach, `reach_columns`); then its three dots in the accent. Translucent
/// (the page seen through it), every pixel is mixed by one integer weight.
pub fn paint_droplet(p: &mut Pen<impl Hardware>, d: &droplet::Droplet, o: &droplet::Outline, cols: Option<&[f32]>, dots: bool) {
    let (x0, y0, x1, y1) = d.bounds();
    let colour = d.colour() & 0x00ff_ffff;
    let alpha = d.alpha();
    if alpha <= 0.0 || !d.visible() {
        // (the agent's page whole under a finger at the bottom edge: nothing of it over the page,
        // and no dots, which are gone past a twelfth of the pour)
        return;
    }
    let solid = 0xff00_0000 | colour;
    let weight = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
    let clip = p.clip;
    for py in y0.max(clip.y0)..y1.min(super::H).min(clip.y1) {
        if d.top() {
            let Some((first, row)) = p.span(py, x0, x1) else { continue };
            for (i, px) in row.iter_mut().enumerate() {
                let x = first as usize + i;
                let reach = match cols {
                    Some(c) => c.get(x).copied().unwrap_or(0.0),
                    None => o.at((x as f32 + 0.5) / 2.0) * 2.0,
                };
                let cover = (reach - py as f32).clamp(0.0, 1.0);
                if cover >= 1.0 {
                    *px = if alpha >= 1.0 { solid } else { mix_w(*px, colour, weight) };
                } else if cover > 0.0 {
                    *px = mix(*px, colour, cover * alpha);
                }
            }
        } else {
            let reach = o.at((py as f32 + 0.5) / 2.0) * 2.0;
            if reach <= 0.0 {
                continue;
            }
            let edge = W as f32 - reach;
            let Some((first, row)) = p.span(py, floor(edge).max(0) as u32, x1) else { continue };
            for (i, px) in row.iter_mut().enumerate() {
                let cover = ((first + i as u32) as f32 + 1.0 - edge).clamp(0.0, 1.0);
                if cover >= 1.0 {
                    *px = if alpha >= 1.0 { solid } else { mix_w(*px, colour, weight) };
                } else if cover > 0.0 {
                    *px = mix(*px, colour, cover * alpha);
                }
            }
        }
    }
    if dots {
        let accent = colors::ACCENT & 0x00ff_ffff;
        d.dots(|cx, cy, r| disc_rows(p, cx, cy, r, accent, 1.0, super::H as i32));
    }
}

/// Where the droplet stands over row `y` (device px), as one print sees it: the columns it
/// covers at all (x0..x1, its inner edge's pixel mixed). None: not on this row. `o`: its outline
/// (`Droplet::outline`), `cols`: the top one's reach a column.
pub fn droplet_row(d: &droplet::Droplet, o: &droplet::Outline, y: u32, cols: Option<&[f32]>) -> Option<(u32, u32)> {
    if !d.visible() || d.alpha() <= 0.0 {
        return None;
    }
    let (x0, y0, x1, y1) = d.bounds();
    if y < y0 || y >= y1 {
        return None;
    }
    if d.top() {
        let c = cols?;
        let (mut a, mut b) = (x1, x0);
        // (the reach rises to the middle and falls after it: the first and last columns over y)
        for x in x0..x1.min(c.len() as u32) {
            if c[x as usize] > y as f32 {
                a = x;
                break;
            }
        }
        for x in (x0..x1.min(c.len() as u32)).rev() {
            if c[x as usize] > y as f32 {
                b = x + 1;
                break;
            }
        }
        (a < b).then_some((a, b))
    } else {
        let reach = o.at((y as f32 + 0.5) / 2.0) * 2.0;
        (reach > 0.0).then(|| ((floor(W as f32 - reach).max(0) as u32), W))
    }
}

/// The box (x0, y0, x1, y1) the droplet's three loading dots stand in, if they show.
pub fn dots_box(d: &droplet::Droplet) -> Option<(u32, u32, u32, u32)> {
    if !d.visible() || d.alpha() <= 0.0 {
        return None;
    }
    let mut b = (W, super::H, 0, 0);
    d.dots(|cx, cy, r| {
        b = (
            b.0.min(floor(cx - r - 1.0).max(0) as u32),
            b.1.min(floor(cy - r - 1.0).max(0) as u32),
            b.2.max((ceil(cx + r + 1.0).max(0) as u32 + 1).min(W)),
            b.3.max((ceil(cy + r + 1.0).max(0) as u32 + 1).min(super::H)),
        );
    });
    (b.0 < b.2 && b.1 < b.3).then_some(b)
}

/// The pour's colour on a pixel it covers by `cover` now, that it covered by `old` in the colour
/// `was` when that was printed, the pixel holding `cur` (what scanout shows): what lay under it
/// is worked back out of `cur`, so a pour that only grows is painted over scanout (nothing of the
/// app's surface: it may hold the agent's page by now) without its edge darkening frame by frame.
pub fn regrow(cur: u32, was: u32, old: f32, colour: u32, cover: f32) -> u32 {
    if cover >= 1.0 {
        return 0xff00_0000 | colour;
    }
    let old = old.clamp(0.0, 0.98);
    let ch = |s: u32| {
        let (c, w) = (((cur >> s) & 255) as f32, ((was >> s) & 255) as f32);
        let under = ((c - w * old) / (1.0 - old)).clamp(0.0, 255.0);
        let n = under + (((colour >> s) & 255) as f32 - under) * cover.clamp(0.0, 1.0);
        ((n + 0.5) as u32).min(255) << s
    };
    0xff00_0000 | ch(16) | ch(8) | ch(0)
}
