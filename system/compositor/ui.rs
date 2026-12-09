//! What Display draws itself: the band, the lock screen, the passcode pad
//! and keyboard, and the prompts (the rules are trusted.rs). Every rectangle
//! is clipped to the rows that are the system's (scene.rs `system_region`),
//! so nothing here can reach the client's rows while an app is shown, and
//! nothing a client presents can reach these: Display alone writes scanout.
//! The font is the system's 5 x 7 one (src/glyphs.h), from the board.
use super::display::Hardware;
use super::scene::{Rect, H, W};
use super::trusted::{self, Ask, Mode, Ui, BAND_H, PROMPT_H, PROMPT_Y};

pub const BG: u32 = 0xff191620;
pub const PANEL: u32 = 0xff302a39;
pub const INK: u32 = 0xffeeeaf8;
pub const ACCENT: u32 = 0xffd1b0fe;
pub const ALERT: u32 = 0xffff5a5f;
pub const OK_GREEN: u32 = 0xff6ee7a8;
pub const AMBER: u32 = 0xffeeb264;
#[path="status_band.rs"]
mod status_band;
pub use status_band::droplet::{self, Droplet};
pub use status_band::edge::{self, Edge};
pub use status_band::paint_droplet;
pub use status_band::{band_ink, dots_box, droplet_row, paint_edge, paint_over, reach_columns, regrow, screen_share_lamp, LIGHT_INK, SCREEN_SHARE_PILL, SCREEN_SHARE_X0, SCREEN_SHARE_X1};
pub use status_band::{IslandView, PHASE_SPEAKING, PHASE_THINKING};
#[allow(unused_imports)]
pub use status_band::{BATTERY, LOW, ST_CHARGING, ST_LTE, ST_NO_SIM, STUDIO_INK};
pub const BAND_BG: u32 = status_band::colors::CHASSIS;
pub const HOME_BAND_BG: u32 = BAND_BG;
pub const HOME_MIC_GREEN: u32 = 0xff1f7a4c;
/// Pixel V10 dual-ear top-band layout around the centered front camera cutout.
pub const VOICE_LEFT_END: u32 = 304;
pub const VOICE_RIGHT_START: u32 = 416;
const VOICE_EAR_W: u32 = VOICE_LEFT_END;
pub const VOICE_REST_COLOR: u32 = 0xff7a7a7a;
pub const VOICE_REST_DARK: u32 = 0xff8e8e98;
const VOICE_REST_FLASH: u32 = 0xffb8b8c0;
const VOICE_REST_INSET: u32 = 18;
const VOICE_CELL: u32 = 4;
const VOICE_GRID_COLS: usize = (VOICE_EAR_W as usize / VOICE_CELL as usize) + 1;

/// Voice glow parameters passed from Display to `band_app`.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct VoiceRender {
    pub out_history: [u8; 12],
    pub in_history: [u8; 12],
    pub active: bool,
    pub muted: bool,
    pub out_env: f32,
    pub in_env: f32,
    pub clock_s: f32,
    /// Brief tactile tap-confirmation flash (ear 1 = left, 2 = right, env 0..1).
    pub flash_ear: u8,
    pub flash_env: f32,
}

impl VoiceRender {
    /// No voice.
    pub const ZERO: VoiceRender = VoiceRender { out_history: [0; 12], in_history: [0; 12], active: false, muted: false, out_env: 0.0, in_env: 0.0, clock_s: 0.0, flash_ear: 0, flash_env: 0.0 };
}

/// Whether a touch in the trusted band hits the active screen-share indicator (tap to revoke).
pub fn screen_share_hit(x: i32, y: i32) -> bool {
    y >= 0 && (y as u32) < BAND_H && x >= (SCREEN_SHARE_X0 as i32 - 6) && x <= (SCREEN_SHARE_X1 as i32 + 6)
}

/// Which voice ear `x` falls in (1: left/agent, 2: right/mic, 0: center camera gap).
pub fn voice_ear_target(x: i32) -> u8 {
    if (0..=(VOICE_LEFT_END as i32 + 20)).contains(&x) {
        1
    } else if ((VOICE_RIGHT_START as i32 - 20)..(W as i32)).contains(&x) {
        2
    } else {
        0
    }
}

#[path = "motion_math.rs"]
mod motion_math;
pub use motion_math::{expf, sinf, sqrtf};

#[inline]
fn lnf(x: f32) -> f32 {
    if x <= 0.0 {
        return -80.0;
    }
    let bits = x.to_bits();
    let mut exp = ((bits >> 23) & 0xff) as i32 - 127;
    let mut m = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000);
    if m > 1.414_213_56 {
        m *= 0.5;
        exp += 1;
    }
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let ln_m = 2.0 * t * (1.0 + t2 * (0.333_333_34 + t2 * (0.2 + t2 * 0.142_857_15)));
    ln_m + (exp as f32) * 0.693_147_18
}

#[inline]
fn powf(a: f32, p: f32) -> f32 {
    if a <= 0.0 { 0.0 } else { expf(p * lnf(a)) }
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Compile-time lookup table for `round((1 - sqrt(i / 128))^1.55 * 4096)` (Pixel V10 lobe falloff).
const LOBE_LUT: [u16; 129] = [
    4096, 3549, 3330, 3166, 3030, 2912, 2806, 2710, 2622, 2541, 2464, 2392, 2324, 2260, 2198, 2139,
    2083, 2029, 1977, 1927, 1878, 1832, 1786, 1742, 1700, 1658, 1618, 1579, 1541, 1504, 1468, 1433,
    1399, 1365, 1333, 1301, 1270, 1239, 1209, 1180, 1151, 1123, 1096, 1069, 1043, 1017,  992,  967,
     943,  919,  896,  873,  850,  828,  806,  785,  764,  744,  724,  704,  685,  666,  647,  629,
     611,  593,  576,  558,  542,  525,  509,  493,  478,  462,  447,  433,  418,  404,  390,  376,
     363,  350,  337,  324,  312,  300,  288,  276,  265,  254,  243,  232,  221,  211,  201,  191,
     182,  172,  163,  154,  146,  137,  129,  121,  113,  105,   98,   91,   84,   77,   71,   65,
      59,   53,   47,   42,   37,   32,   28,   23,   20,   16,   12,    9,    7,    4,    2,    1,
       0,
];

#[derive(Clone, Copy)]
struct LobeQ12 {
    cx: i32,
    inv_rx: i32,
    inv_ry: i32,
    col: [i32; 3],
    alpha: i32,
}

#[inline]
fn lobe_q12(cx: f32, rx: f32, ry: f32, col: [i32; 3], alpha: f32) -> LobeQ12 {
    LobeQ12 {
        cx: (cx * 4096.0) as i32,
        inv_rx: (4096.0 / rx) as i32,
        inv_ry: (4096.0 / ry) as i32,
        col,
        alpha: (alpha * 4096.0 + 0.5) as i32,
    }
}

/// Pure Q12 integer evaluation of the Pixel V10 `StatusVoiceGlow` shader (zero floats in inner loop).
#[inline]
fn eval_voice_q12(
    u: i32,
    v: i32,
    lobes: &[LobeQ12; 7],
    side_col: [i32; 3],
    side_u: i32,
    side_v: i32,
    cam_mask: i32,
    bot_mask: i32,
) -> [u8; 4] {
    let mut cr = 0i32;
    let mut cg = 0i32;
    let mut cb = 0i32;
    let mut ca = 0i32;
    let vy = v + 164; // v - (-0.04) in Q12
    for l in lobes {
        let qy = (vy * l.inv_ry) >> 12;
        if qy >= 4096 {
            continue;
        }
        let qx = ((u - l.cx) * l.inv_rx) >> 12;
        if qx <= -4096 || qx >= 4096 {
            continue;
        }
        let d2 = (qx * qx + qy * qy) >> 12;
        if d2 >= 4096 {
            continue;
        }
        let idx = (d2 >> 5) as usize;
        let frac = d2 & 31;
        let lut0 = LOBE_LUT[idx] as i32;
        let lut1 = LOBE_LUT[idx + 1] as i32;
        let falloff = lut0 + (((lut1 - lut0) * frac) >> 5);
        let a = (l.alpha * falloff) >> 12;
        if a <= 0 {
            continue;
        }
        let inv = 4096 - a;
        cr = ((l.col[0] * a) >> 12) + ((cr * inv) >> 12);
        cg = ((l.col[1] * a) >> 12) + ((cg * inv) >> 12);
        cb = ((l.col[2] * a) >> 12) + ((cb * inv) >> 12);
        ca = a + ((ca * inv) >> 12);
    }
    let sa = ((side_u * side_v) >> 12).min(4096);
    if sa > 0 {
        let inv = 4096 - sa;
        cr = ((side_col[0] * sa) >> 12) + ((cr * inv) >> 12);
        cg = ((side_col[1] * sa) >> 12) + ((cg * inv) >> 12);
        cb = ((side_col[2] * sa) >> 12) + ((cb * inv) >> 12);
        ca = sa + ((ca * inv) >> 12);
    }
    let mask = (bot_mask * cam_mask) >> 12;
    let r = ((((cr * mask) >> 12) * 255 + 2048) >> 12).clamp(0, 255) as u8;
    let g = ((((cg * mask) >> 12) * 255 + 2048) >> 12).clamp(0, 255) as u8;
    let b = ((((cb * mask) >> 12) * 255 + 2048) >> 12).clamp(0, 255) as u8;
    let a = ((((ca * mask) >> 12) * 255 + 2048) >> 12).clamp(0, 255) as u8;
    [r, g, b, a]
}

#[inline]
fn blend_premul_u8(dst: u32, sr: u32, sg: u32, sb: u32, sa: u32) -> u32 {
    if sa == 0 {
        return dst;
    }
    let inv = 255 - sa;
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let r = (sr + ((dr * inv + 128) >> 8)).min(255);
    let g = (sg + ((dg * inv + 128) >> 8)).min(255);
    let b = (sb + ((db * inv + 128) >> 8)).min(255);
    0xff00_0000 | (r << 16) | (g << 8) | b
}

/// Draw one resting/muted Pixel V10 hairline (4 px tall with crisp rounded caps).
fn draw_voice_rest<B: Hardware>(p: &mut Pen<B>, x0: u32, y: u32, color: u32) {
    let lx = x0 + VOICE_REST_INSET;
    let lw = VOICE_EAR_W.saturating_sub(VOICE_REST_INSET * 2);
    if lw < 6 {
        return;
    }
    p.rect(lx + 1, y, lw - 2, 1, color);
    p.rect(lx, y + 1, lw, 2, color);
    p.rect(lx + 1, y + 3, lw - 2, 1, color);
}

/// Draw one active voice glow ear using pure Q12 integer 4x4 streaming bilinear grid.
/// Writes `bg` blended with the glow in one single pass (zero flicker, ~850 B stack, <1 ms).
fn draw_voice_glow<B: Hardware>(p: &mut Pen<B>, x0: u32, voice: f32, clock_s: f32, warm: bool, bg: u32, flash: f32) {
    let ear_clip = Rect::new(x0, 0, x0 + VOICE_EAR_W, BAND_H).intersect(&p.clip);
    if ear_clip.is_empty() {
        return;
    }
    // Keep a gentle, unmistakable breathing halo even during quiet listening,
    // surging cleanly to full depth as speech arrives (+ instant tactile tap bloom).
    let raw = voice.clamp(0.0, 1.0);
    let breath = 0.24 + 0.05 * sinf(clock_s * 2.1);
    let voice = (raw + (1.0 - raw) * breath + flash * 0.32).clamp(0.0, 1.0);
    let depth = 0.12 + voice * 1.24;
    let drift = sinf(clock_s * 1.35) * voice * 0.085;
    let (deep, color, bright) = if warm {
        ([4096, 655, 102], [4096, 1802, 184], [4096, 3031, 737])
    } else {
        ([246, 983, 3891], [143, 2335, 4096], [614, 3523, 4096])
    };
    let lobes = [
        lobe_q12(-0.06 + drift, 0.70, depth * 0.90, deep, 0.80),
        lobe_q12(0.16 - drift, 0.49, depth * 1.12, color, 0.86),
        lobe_q12(0.37 + drift, 0.43, depth * 0.85, bright, 0.76),
        lobe_q12(0.57 - drift, 0.39, depth * 1.02, color, 0.76),
        lobe_q12(0.76 + drift, 0.35, depth * 0.73, deep, 0.66),
        lobe_q12(0.95 - drift, 0.32, depth * 0.65, color, 0.62),
        lobe_q12(0.04, 0.42, depth * 0.66, bright, 0.50),
    ];
    let inv_w = 1.0 / (VOICE_EAR_W as f32);
    let inv_h = 1.0 / (BAND_H as f32);
    let side_scale_u = 1.0 / (0.035 + voice * 0.20);
    let side_gain_v = 0.14 + voice * 0.45;
    // Precompute 1D u-tables once per ear (462 bytes on stack).
    let mut u_q12 = [0i16; VOICE_GRID_COLS];
    let mut cam_q12 = [0i16; VOICE_GRID_COLS];
    let mut side_u_q12 = [0i16; VOICE_GRID_COLS];
    for gx in 0..VOICE_GRID_COLS {
        let fx = ((gx as u32) * VOICE_CELL) as f32 * inv_w;
        let u = if warm { fx } else { 1.0 - fx };
        u_q12[gx] = (u * 4096.0 + 0.5) as i16;
        cam_q12[gx] = ((1.0 - smoothstep(0.84, 1.0, u)) * 4096.0 + 0.5) as i16;
        side_u_q12[gx] = (expf(-u * side_scale_u) * 4096.0 + 0.5) as i16;
    }
    let row_params = |py: u32| -> (i32, i32, i32) {
        let v = (py as f32) * inv_h;
        let vq = (v * 4096.0 + 0.5) as i32;
        let bot = ((1.0 - smoothstep(0.70, 1.0, v)) * 4096.0 + 0.5) as i32;
        let sv = (powf((1.0 - v).max(0.0), 1.4) * side_gain_v * 4096.0 + 0.5) as i32;
        (vq, bot, sv)
    };
    let mut prev = [[0u8; 4]; VOICE_GRID_COLS];
    let (v0, bot0, sv0) = row_params(0);
    for gx in 0..VOICE_GRID_COLS {
        prev[gx] = eval_voice_q12(u_q12[gx] as i32, v0, &lobes, color, side_u_q12[gx] as i32, sv0, cam_q12[gx] as i32, bot0);
    }
    let screen = p.hw.scanout();
    let grid_rows = (BAND_H / VOICE_CELL) as usize;
    for gy in 0..grid_rows {
        let y0 = (gy as u32) * VOICE_CELL;
        let (vn, botn, svn) = row_params(y0 + VOICE_CELL);
        let mut c01 = eval_voice_q12(u_q12[0] as i32, vn, &lobes, color, side_u_q12[0] as i32, svn, cam_q12[0] as i32, botn);
        for gx in 0..(VOICE_GRID_COLS - 1) {
            let c00 = prev[gx];
            let c10 = prev[gx + 1];
            let c11 = eval_voice_q12(u_q12[gx + 1] as i32, vn, &lobes, color, side_u_q12[gx + 1] as i32, svn, cam_q12[gx + 1] as i32, botn);
            prev[gx] = c01;
            let cx0 = x0 + (gx as u32) * VOICE_CELL;
            let opaque_zero = (c00[3] | c10[3] | c01[3] | c11[3]) == 0;
            for dy in 0..VOICE_CELL {
                let py = y0 + dy;
                if py < ear_clip.y0 || py >= ear_clip.y1 {
                    continue;
                }
                let row_base = (py * W) as usize;
                if opaque_zero {
                    for dx in 0..VOICE_CELL {
                        let px = cx0 + dx;
                        if px >= ear_clip.x0 && px < ear_clip.x1 {
                            screen[row_base + px as usize] = bg;
                        }
                    }
                    continue;
                }
                let wy1 = dy;
                let wy0 = VOICE_CELL - dy;
                for dx in 0..VOICE_CELL {
                    let px = cx0 + dx;
                    if px < ear_clip.x0 || px >= ear_clip.x1 {
                        continue;
                    }
                    let wx1 = dx;
                    let wx0 = VOICE_CELL - dx;
                    let w00 = wx0 * wy0;
                    let w10 = wx1 * wy0;
                    let w01 = wx0 * wy1;
                    let w11 = wx1 * wy1;
                    let sa = (c00[3] as u32 * w00 + c10[3] as u32 * w10 + c01[3] as u32 * w01 + c11[3] as u32 * w11 + 8) >> 4;
                    let i = row_base + px as usize;
                    if sa == 0 {
                        screen[i] = bg;
                    } else {
                        let sr = (c00[0] as u32 * w00 + c10[0] as u32 * w10 + c01[0] as u32 * w01 + c11[0] as u32 * w11 + 8) >> 4;
                        let sg = (c00[1] as u32 * w00 + c10[1] as u32 * w10 + c01[1] as u32 * w01 + c11[1] as u32 * w11 + 8) >> 4;
                        let sb = (c00[2] as u32 * w00 + c10[2] as u32 * w10 + c01[2] as u32 * w01 + c11[2] as u32 * w11 + 8) >> 4;
                        screen[i] = blend_premul_u8(bg, sr, sg, sb, sa);
                    }
                }
            }
            c01 = c11;
        }
        prev[VOICE_GRID_COLS - 1] = c01;
    }
}

/// Draw the full top band background and both Pixel V10 voice ears without a clearing flash.
fn draw_voice_band<B: Hardware>(p: &mut Pen<B>, voice: &VoiceRender, rest_y: u32, bg: u32, rest_col: u32) {
    let left_flash = if voice.flash_ear == 1 { voice.flash_env } else { 0.0 };
    let right_flash = if voice.flash_ear == 2 { voice.flash_env } else { 0.0 };
    // Center camera cutout gap
    p.rect(VOICE_LEFT_END, 0, VOICE_RIGHT_START - VOICE_LEFT_END, BAND_H, bg);
    if voice.active {
        draw_voice_glow(p, 0, voice.out_env, voice.clock_s, true, bg, left_flash);
    } else {
        p.rect(0, 0, VOICE_EAR_W, BAND_H, bg);
        draw_voice_rest(p, 0, rest_y, if left_flash > 0.2 { VOICE_REST_FLASH } else { rest_col });
    }
    if voice.active && !voice.muted {
        draw_voice_glow(p, VOICE_RIGHT_START, voice.in_env, voice.clock_s + 1.7, false, bg, right_flash);
    } else {
        p.rect(VOICE_RIGHT_START, 0, VOICE_EAR_W, BAND_H, bg);
        draw_voice_rest(p, VOICE_RIGHT_START, rest_y, if right_flash > 0.2 { VOICE_REST_FLASH } else { rest_col });
    }
}

/// Drawing clipped to `clip`: straight into scanout, or (`row`) into one screen row being
/// composed in Display's own memory (server.rs `print_overlays`: the band and the liquid are
/// laid over the app's pixels there and the row written to scanout once, never read back).
pub struct Pen<'a, B: Hardware> {
    pub hw: &'a mut B,
    pub clip: Rect,
    /// The row composed (its screen row, and its W pixels), or None: scanout.
    pub row: Option<(u32, &'a mut [u32])>,
}

impl<'a, B: Hardware> Pen<'a, B> {
    /// Drawing into scanout.
    pub fn new(hw: &'a mut B, clip: Rect) -> Self {
        Pen { hw, clip, row: None }
    }

    /// Columns x0..x1 of row y as far as the clip lets them be drawn: the first column and
    /// the pixels (None: none of them).
    pub fn span(&mut self, y: u32, x0: u32, x1: u32) -> Option<(u32, &mut [u32])> {
        let c = self.clip;
        let (a, b) = (x0.max(c.x0), x1.min(c.x1).min(W));
        if y < c.y0 || y >= c.y1 || a >= b {
            return None;
        }
        match &mut self.row {
            Some((ry, buf)) => {
                if y != *ry {
                    return None;
                }
                buf.get_mut(a as usize..b as usize).map(|s| (a, s))
            }
            None => self.hw.scanout().get_mut((y * W + a) as usize..(y * W + b) as usize).map(|s| (a, s)),
        }
    }

    /// The pixel (x, y), if the clip lets it be drawn.
    pub fn px(&mut self, x: i32, y: i32) -> Option<&mut u32> {
        if x < 0 || y < 0 {
            return None;
        }
        self.span(y as u32, x as u32, x as u32 + 1).and_then(|(_, s)| s.first_mut())
    }

    pub fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) {
        let r = Rect::new(x, y, x.saturating_add(w), y.saturating_add(h)).intersect(&self.clip);
        if r.is_empty() {
            return;
        }
        for row in r.y0..r.y1 {
            if let Some((_, d)) = self.span(row, r.x0, r.x1) {
                super::blit::fill(d, color);
            }
        }
    }
    pub fn text(&mut self, x: u32, y: u32, s: &[u8], scale: u32, color: u32) {
        self.print(x, y, s, scale, color, true)
    }
    /// `s` in capitals (`upper`: as every system screen but Studio's prompts prints), or as it
    /// is written, with the small letters, "?" and "'" (`SMALL`).
    pub fn print(&mut self, x: u32, y: u32, s: &[u8], scale: u32, color: u32, upper: bool) {
        for (n, &c) in s.iter().enumerate() {
            let g = if upper { self.hw.glyph(c.to_ascii_uppercase()) } else { small(c).or_else(|| self.hw.glyph(c)) };
            let Some(g) = g else { continue };
            for (col, &bits) in g.iter().enumerate() {
                for bit in 0..7 {
                    if bits & (1 << bit) != 0 {
                        self.rect(x + (6 * n as u32 + col as u32) * scale, y + bit * scale, scale, scale, color);
                    }
                }
            }
        }
    }
    pub fn centered(&mut self, y: u32, s: &[u8], scale: u32, color: u32) {
        self.middle(y, s, scale, color, true)
    }
    pub fn middle(&mut self, y: u32, s: &[u8], scale: u32, color: u32, upper: bool) {
        let w = (s.len() as u32 * 6 * scale).min(W);
        self.print((W - w) / 2, y, s, scale, color, upper);
    }
}

/// The system font's small letters g to z, "?", "'" and "," in its own style (src/glyphs.h has
/// a to f already): five columns, bit 0 the top row. Display's alone (Studio's prompts).
const SMALL: [[u8; 5]; 23] = [
    [12, 82, 82, 82, 62], [127, 8, 4, 4, 120], [0, 68, 125, 64, 0], [32, 64, 68, 61, 0],
    [127, 16, 40, 68, 0], [0, 65, 127, 64, 0], [124, 4, 24, 4, 120], [124, 8, 4, 4, 120],
    [56, 68, 68, 68, 56], [124, 20, 20, 20, 8], [8, 20, 20, 24, 124], [124, 8, 4, 4, 8],
    [72, 84, 84, 84, 32], [4, 63, 68, 64, 32], [60, 64, 64, 32, 124], [28, 32, 64, 32, 28],
    [60, 64, 48, 64, 60], [68, 40, 16, 40, 68], [12, 80, 80, 80, 60], [68, 100, 84, 76, 68],
    [2, 1, 81, 9, 6], [0, 5, 3, 0, 0], [0, 80, 48, 0, 0],
];
fn small(c: u8) -> Option<[u8; 5]> {
    match c {
        b'g'..=b'z' => Some(SMALL[(c - b'g') as usize]),
        b'?' => Some(SMALL[20]),
        b'\'' => Some(SMALL[21]),
        b',' => Some(SMALL[22]),
        _ => None,
    }
}

/// MIC, CAM, and SCR in the band while active.
fn lamps<B: Hardware>(p: &mut Pen<B>, indicators: u32, mic_x: u32, cam_x: u32) {
    if indicators & 1 != 0 {
        p.text(mic_x, 44, b"MIC", 3, OK_GREEN);
    }
    if indicators & 2 != 0 {
        p.text(cam_x, 44, b"CAM", 3, ALERT);
    }
    if indicators & 4 != 0 {
        p.text(cam_x + 72, 44, b"SCR", 3, AMBER);
    }
}

/// The band while system UI is up: the accent colour no app can put there
/// (no app's pixels reach these rows at all), and still MIC, CAM and SCR.
pub fn band_system<B: Hardware>(p: &mut Pen<B>, mode: Mode, indicators: u32) {
    p.rect(0, 0, W, BAND_H, ACCENT);
    p.text(16, 44, b"VIOLET SYSTEM", 3, BG);
    let what: &[u8] = match mode {
        Mode::Lock => b"LOCKED",
        Mode::Entry => b"PASSCODE",
        _ => b"PERMISSION",
    };
    p.text(W - 16 - what.len() as u32 * 18, 44, what, 3, BG);
    if indicators != 0 {
        let w = if indicators & 4 != 0 { 216 } else { 144 };
        p.rect(282, 40, w, 28, BG);
    }
    lamps(p, indicators, 290, 362);
}

/// The band over the app's own pixels: the time, the charge and the lamps in `ink`, an ink that
/// reads on what lies under them (`band_ink`), and no ground.
pub fn band_over_app<B: Hardware>(p: &mut Pen<B>, status: u32, indicators: u32, voice: &VoiceRender, island: &IslandView, edge: Option<&Edge>, ink: u32, studio: bool) {
    match edge {
        // the agent's liquid edge round the screen, and the screen-share lamp Display alone sets
        Some(e) => {
            status_band::paint_edge(p, e);
            status_band::screen_share_lamp(p, indicators);
        }
        None => status_band::paint_over(p, status, indicators, voice, ink, studio),
    }
    status_band::island(p, island);
}

/// The app's name and origin are also retained for system permission prompts.
pub fn band_app<B: Hardware>(p: &mut Pen<B>, status: u32, indicators: u32, voice: &VoiceRender, studio: bool) {
    status_band::paint(p, status, indicators, voice, studio);
}

/// The lock screen or the passcode pad, below the band. `wait`: seconds of
/// back-off left; `notes` and `warnings`: counts the lock screen shows (never
/// who sent a notification or what it says).
pub fn overlay<B: Hardware>(p: &mut Pen<B>, ui: &Ui, mode: Mode, wait: u64, notes: u32, warnings: u32) {
    let pass = &ui.pass;
    p.rect(0, BAND_H, W, H - BAND_H, BG);
    p.centered(150, pass.title().as_bytes(), 5, INK);
    let mut digits = [0u8; 20];
    let mut line = [0u8; 40];
    let n = if wait > 0 {
        join(&mut line, &[b"TRY AGAIN IN ", trusted::dec(wait, &mut digits), b" S"])
    } else {
        join(&mut line, &[pass.note.as_bytes()])
    };
    p.centered(250, &line[..n], 3, ALERT);
    // A dot per character: smaller ones for a long passcode.
    let n = pass.digits.len as u32;
    let pitch = if n > 14 { 20 } else { 48 };
    let x0 = 360u32.saturating_sub((n * pitch) / 2);
    for k in 0..n {
        p.rect(x0 + k * pitch + pitch / 5, 330, pitch * 5 / 8, pitch * 5 / 8, ACCENT);
    }
    if mode == Mode::Lock {
        if notes > 0 {
            let mut buf = [0u8; 40];
            let n = if notes == 1 {
                join(&mut buf, &[b"1 NOTIFICATION"])
            } else {
                join(&mut buf, &[trusted::dec(notes as u64, &mut digits), b" NOTIFICATIONS"])
            };
            p.centered(440, &buf[..n], 3, INK);
        }
        if warnings > 0 {
            let mut buf = [0u8; 40];
            let n = join(&mut buf, &[b"SHIELD WARNINGS: ", trusted::dec(warnings as u64, &mut digits)]);
            p.centered(490, &buf[..n], 3, AMBER);
        }
    } else {
        p.centered(440, b"ON THE SYSTEM KEYPAD", 3, ACCENT);
        p.centered(480, b"NO APP SEES THESE KEYS", 3, ACCENT);
    }
    let cancel = mode == Mode::Entry;
    let shift = pass.shift;
    let key = |p: &mut Pen<B>, key: u8, [x, y, w, h]: [u32; 4]| {
        let lit = key == trusted::SHIFT && shift;
        p.rect(x, y, w, h, if lit { ACCENT } else { PANEL });
        let glyph = [if key < 10 { b'0' + key } else { key }];
        let (label, scale): (&[u8], u32) = match key {
            trusted::DEL => (b"DEL", if pass.keyboard { 3 } else { 4 }),
            trusted::OK => (b"OK", 5),
            trusted::CANCEL => (b"CANCEL", 4),
            trusted::SWITCH => (if pass.keyboard { b"123" } else { b"ABC" }, 4),
            trusted::SHIFT => (b"SHIFT", 3),
            _ => (&glyph, if pass.keyboard { 5 } else { 7 }),
        };
        // Letters are drawn as capitals (the system font has no others);
        // they type in lower case unless SHIFT is lit, and in the accent
        // colour while it is.
        let ink = if lit { BG } else if shift && key.is_ascii_lowercase() { ACCENT } else { INK };
        let tw = (label.len() as u32 * 6 * scale).saturating_sub(scale);
        p.text(x + w.saturating_sub(tw) / 2, y + h.saturating_sub(7 * scale) / 2, label, scale, ink);
    };
    if pass.keyboard {
        for n in trusted::kb_keys(cancel) {
            let (k, r) = trusted::kb_key(n);
            key(p, k, r);
        }
    } else {
        for n in trusted::pad_keys(cancel) {
            key(p, trusted::pad_key(n), trusted::pad_rect(n));
        }
    }
}

/// Local confirmation for a still image of the screen that preceded this sheet. `studio`: in
/// Studio, and whether the scrim is still to be laid over what is under it (Some(true) once):
/// Studio's card, as an Allow prompt's (trusted.rs `snapshot_hit` judges its keys there).
pub fn snapshot_prompt<B: Hardware>(p: &mut Pen<B>, ongoing: bool, studio: Option<bool>) {
    if let Some(scrim) = studio {
        let (ask, why, keys): (&[&[u8]], &[&[u8]], [&[u8]; 2]) = if ongoing {
            (&[b"Allow the paired agent", b"to take screenshots?"], &[b"Turn it off in Settings."], [b"Allow", b"Don't allow"])
        } else {
            (&[b"Share one screenshot?"], &[b"Send the screen you just saw", b"to your paired Violet agent."], [b"Share", b"Cancel"])
        };
        return studio_card(p, scrim, ask, why, None, None, keys);
    }
    let y = PROMPT_Y;
    p.rect(40, y, 640, PROMPT_H, ACCENT);
    p.rect(46, y + 6, 628, PROMPT_H - 12, PANEL);
    p.centered(y + 45, b"VIOLET SYSTEM", 3, ACCENT);
    let (title, first, second, allow): (&[u8], &[u8], &[u8], &[u8]) = if ongoing {
        (b"ALLOW ONGOING ACCESS?", b"PAIRED AGENT CAN TAKE SCREENSHOTS", b"TURN OFF IN SETTINGS > AGENT", b"ALLOW")
    } else {
        (b"SHARE ONE SCREENSHOT?", b"SEND THE SCREEN YOU JUST SAW", b"TO YOUR PAIRED VIOLET AGENT", b"SHARE")
    };
    p.centered(y + 96, title, 4, INK);
    p.centered(y + 309, first, 3, INK);
    p.centered(y + 362, second, 3, INK);
    for (button, label, bg, ink) in [(trusted::DENY, &b"CANCEL"[..], BG, INK), (trusted::ALLOW, allow, ACCENT, BG)] {
        let [x, by, w, h] = trusted::snapshot_rect(button);
        p.rect(x, by, w, h, bg);
        p.text(x + (w - (label.len() as u32 * 24 - 4)) / 2, by + (h - 28) / 2, label, 4, ink);
    }
}

/// A prompt, over whatever the screen showed (`clear`: the lock screen or
/// the pad was up, and goes from around it). `studio`: in Studio, and
/// whether the scrim is still to be laid over the app (Some(true) once).
pub fn prompt<B: Hardware>(p: &mut Pen<B>, ask: &Ask, clear: bool, studio: Option<bool>) {
    if clear {
        p.rect(0, BAND_H, W, H - BAND_H, BG);
    }
    if let Some(scrim) = studio {
        return studio_prompt(p, ask, scrim && !clear);
    }
    let (y, h) = (PROMPT_Y, PROMPT_H);
    p.rect(40, y, 640, h, ACCENT);
    p.rect(46, y + 6, 628, h - 12, PANEL);
    p.centered(y + 40, b"VIOLET SYSTEM", 3, ACCENT);
    if ask.cap == trusted::CAP_PAIR {
        return pair_prompt(p, ask);
    }
    let title: &[u8] = if ask.len == 0 { b"AN APP" } else { ask.title() };
    p.centered(y + 110, title, 5, INK);
    if ask.installed || ask.len == 0 {
        p.centered(y + 170, b"INSTALLED BY VIOLET AGENT", 2, AMBER);
    }
    let lead: &[u8] = if trusted::is_screen_share_cap(ask.cap) { b"AGENT REQUESTS TO" } else { b"WANTS TO" };
    p.centered(y + 220, lead, 3, INK);
    p.centered(y + 260, trusted::cap_words(ask.cap).unwrap_or("").as_bytes(), 3, INK);
    for (b, label, bg, ink) in [(trusted::DENY, &b"DENY"[..], BG, INK), (trusted::ALLOW, &b"ALLOW"[..], ACCENT, BG)] {
        let [x, by, w, bh] = trusted::prompt_rect(b);
        p.rect(x, by, w, bh, bg);
        let tw = label.len() as u32 * 24 - 4;
        p.text(x + (w - tw) / 2, by + (bh - 28) / 2, label, 4, ink);
    }
}

/// Pairing a Bluetooth device: its name, the six digits to compare (or to
/// type on it), CANCEL and PAIR (trusted.rs DENY and ALLOW).
fn pair_prompt<B: Hardware>(p: &mut Pen<B>, ask: &Ask) {
    let y = PROMPT_Y;
    p.centered(y + 100, b"PAIR WITH", 3, INK);
    let title: &[u8] = if ask.len == 0 { b"A DEVICE" } else { ask.title() };
    p.centered(y + 150, title, 5, INK);
    let (one, two) = pair_lines(ask.kind);
    if ask.kind != trusted::PAIR_JUST_WORKS && ask.code.iter().all(|c| c.is_ascii_digit()) {
        p.centered(y + 230, &ask.code, 8, ACCENT);
    }
    p.centered(y + 310, one, 2, INK);
    p.centered(y + 340, two, 2, INK);
    for (b, label, bg, ink) in [(trusted::DENY, &b"CANCEL"[..], BG, INK), (trusted::ALLOW, &b"PAIR"[..], ACCENT, BG)] {
        let [x, by, w, bh] = trusted::prompt_rect(b);
        p.rect(x, by, w, bh, bg);
        let tw = label.len() as u32 * 24 - 4;
        p.text(x + (w - tw) / 2, by + (bh - 28) / 2, label, 4, ink);
    }
}

/// What a pairing prompt says of the code, in two lines.
fn pair_lines(kind: u8) -> (&'static [u8], &'static [u8]) {
    match kind {
        trusted::PAIR_NUMERIC => (b"PAIR ONLY IF THE OTHER", b"DEVICE SHOWS THIS CODE"),
        trusted::PAIR_PASSKEY => (b"TYPE THIS CODE ON IT", b"THEN PRESS ITS ENTER KEY"),
        _ => (b"IT SHOWS NO CODE: PAIR ONLY", b"IF YOU ARE PAIRING IT NOW"),
    }
}

/// Studio's card and keys (black and #f0f0f0) and its print.
const PAPER: u32 = 0xffff_ffff;
const BLACK: u32 = 0xff00_0000;
const GREY: u32 = 0xfff0_f0f0;
const SOFT: u32 = 0xff5c_5c5c;

/// A prompt in Studio (Faceplate os/system.js `allow` and `pairPrompt`, os/looks.css `.sy-ask`;
/// handoff/screens/owner-ask-location and owner-pair), in the system's font: the app under a
/// scrim of black at 18 % (`scrim`: laid once, as the prompt comes), a white card with corners of
/// 27 at the foot, and in it the keys one under the other, the one that allows black (trusted.rs
/// `studio_rect`). An app's picture is not drawn: Display has none (a pairing's Bluetooth rune is
/// Display's own).
fn studio_prompt<B: Hardware>(p: &mut Pen<B>, ask: &Ask, scrim: bool) {
    if scrim {
        lay_scrim(p);
    }
    let pair = ask.cap == trusted::CAP_PAIR;
    let title: &[u8] = if ask.len == 0 { if pair { b"a device" } else { b"an app" } } else { ask.title() };
    let (mut line, mut more) = ([0u8; 40], [0u8; 40]);
    if pair {
        // (9 Dec, the owner: "the pair screen should look like the allow screen ... not three
        // pills, but two") the Allow card: the rune, "Pair with Braun LE 1?", why in the soft
        // ink, the figures in two threes, then Pair (black) and Cancel (grey) in the card
        let shown = ask.kind != trusted::PAIR_JUST_WORKS && ask.code.iter().all(|c| c.is_ascii_digit());
        let mut code = [b' '; 7];
        code[..3].copy_from_slice(&ask.code[..3]);
        code[4..].copy_from_slice(&ask.code[3..]);
        let n = join(&mut line, &[b"Pair with ", title, b"?"]);
        studio_card(p, false, &[&line[..n]], pair_why(ask.kind), Some(&BLUETOOTH), shown.then_some(&code), [b"Pair", b"Cancel"]);
        return;
    }
    // "Allow Compass to / use where you are?" (the design's sentence, trusted.rs `cap_words`), why
    // in the soft ink (here: that the agent installed it) and Allow and Don't allow; the agent's
    // screen shares are asked of the agent
    let share = trusted::is_screen_share_cap(ask.cap);
    let n = if share { join(&mut line, &[b"Allow the paired agent to"]) } else { join(&mut line, &[b"Allow ", title, b" to"]) };
    let m = join(&mut more, &[trusted::cap_words(ask.cap).unwrap_or("").as_bytes(), b"?"]);
    let why: &[&[u8]] = if ask.installed || ask.len == 0 { &[b"Installed by the Violet agent"] } else { &[] };
    studio_card(p, false, &[&line[..n], &more[..m]], why, None, None, [b"Allow", b"Don't allow"]);
}

/// Why a pairing is asked, in the design's words (os/system.js `pairPrompt`), in two lines as
/// the card's width breaks them for the system's font.
fn pair_why(kind: u8) -> &'static [&'static [u8]] {
    match kind {
        trusted::PAIR_NUMERIC => &[b"Pair only if the other device", b"shows these figures."],
        trusted::PAIR_PASSKEY => &[b"Type these figures on it,", b"then press its Enter key."],
        _ => &[b"It shows no figures. Pair only", b"if you are pairing it now."],
    }
}

/// A picture in strokes on the design's 100 grid: (width, points) each, round at the ends and
/// the joins.
type Strokes = [(f32, &'static [(f32, f32)]); 2];

/// The rough Bluetooth rune at rest (Faceplate src/icons/art.js MARK.bluetooth, handoff/data/
/// art.json set rough, frame 0, as tools/import_faceplate.py flattens it into marks.bin): the line
/// 6.6 on 100, and the hand's second thin pass over 0.9 of its length.
const BLUETOOTH: Strokes = [
    (6.6, &[(27.07, 33.72), (71.33, 67.16), (49.53, 86.4), (49.29, 13.6), (71.27, 32.42), (28.37, 66.21)]),
    (2.2, &[(26.72, 31.68), (71.73, 67.8), (47.62, 87.5), (51.39, 12.44), (70.95, 33.83), (48.36, 51.96)]),
];
/// The card's picture: 64 square (os/looks.css `.sy-ask fp-dots` size lg), in #3a3a3a.
const PICTURE: u32 = 128;
const PICTURE_INK: u32 = 0xff3a_3a3a;

/// `strokes` drawn into the square at (x, y), `side` across: each pixel covered by how near it
/// lies to the nearest line (its half width, smoothed over one pixel).
fn draw_strokes<B: Hardware>(p: &mut Pen<B>, strokes: &Strokes, x: u32, y: u32, side: u32, ink: u32) {
    let k = side as f32 / 100.0;
    for row in y..y + side {
        let Some((x0, d)) = p.span(row, x, x + side) else { continue };
        let py = row as f32 + 0.5;
        for (i, px) in d.iter_mut().enumerate() {
            let qx = (x0 as usize + i) as f32 + 0.5;
            let mut cover = 0.0f32;
            for (width, pts) in strokes.iter() {
                let half = width * k / 2.0;
                for w in pts.windows(2) {
                    let (ax, ay, bx, by) = (x as f32 + w[0].0 * k, y as f32 + w[0].1 * k, x as f32 + w[1].0 * k, y as f32 + w[1].1 * k);
                    let (vx, vy) = (bx - ax, by - ay);
                    let len = vx * vx + vy * vy;
                    let t = if len > 0.0 { (((qx - ax) * vx + (py - ay) * vy) / len).clamp(0.0, 1.0) } else { 0.0 };
                    let (dx, dy) = (qx - ax - t * vx, py - ay - t * vy);
                    cover = cover.max((half + 0.5 - sqrtf(dx * dx + dy * dy)).clamp(0.0, 1.0));
                }
            }
            if cover > 0.0 {
                *px = status_band::mix(*px, ink, cover);
            }
        }
    }
}

/// Studio's card for a question (Faceplate os/looks.css `.sy-ask`, the settled sheet): white,
/// 24 from the sides, round by 27, standing 12 above the foot; in it, from the foot up: the two
/// keys (trusted.rs `studio_rect`, the first black), 28 over them a pairing's figures (50/52, in
/// two threes, 20 under what is above them), why in the soft ink (14/20), 8 over that the
/// question (17/22, centred, a line each of `ask`), and over it, 21 apart, the picture (64, 32
/// under the card's top). An Allow prompt's app picture is not drawn (Display has none): its card
/// is that much lower. `scrim`: lay black at 18 % over what is under it first.
#[allow(clippy::too_many_arguments)]
fn studio_card<B: Hardware>(p: &mut Pen<B>, scrim: bool, ask: &[&[u8]], why: &[&[u8]], picture: Option<&Strokes>, code: Option<&[u8; 7]>, keys: [&[u8]; 2]) {
    if scrim {
        lay_scrim(p);
    }
    let [_, key_y, _, _] = trusted::studio_rect(trusted::ALLOW);
    // the figures' line, 52 high, 28 over the keys; what is above stands 20 over it
    let code_y = key_y - 56 - 104;
    let why_y = if code.is_some() { code_y - 38 } else { key_y - 56 } - why.len() as u32 * 40;
    let ask_y = why_y - if why.is_empty() { 0 } else { 16 } - ask.len() as u32 * 44;
    let top = if picture.is_some() { ask_y - 42 - PICTURE - 64 } else { ask_y - 64 };
    round_rect(p, 24, top, 672, 1576 - top, PAPER);
    if let Some(strokes) = picture {
        draw_strokes(p, strokes, (W - PICTURE) / 2, top + 64, PICTURE, PICTURE_INK);
    }
    for (i, l) in ask.iter().enumerate() {
        let scale = if l.len() > 26 { 3 } else { 4 };
        p.middle(ask_y + i as u32 * 44 + (44 - 7 * scale) / 2, l, scale, BLACK, false);
    }
    for (i, l) in why.iter().enumerate() {
        p.middle(why_y + i as u32 * 40 + 10, l, 3, SOFT, false);
    }
    if let Some(code) = code {
        // the figures' glyphs 70 high in the line's middle (owner-pair: 1156 to 1228)
        p.middle(code_y + 17, code, 10, BLACK, false);
    }
    for (b, label) in [trusted::ALLOW, trusted::DENY].into_iter().zip(keys) {
        studio_key(p, b, label);
    }
}

/// One of Studio's keys (63 high, round by 19): Allow's black with white print, the other grey.
fn studio_key<B: Hardware>(p: &mut Pen<B>, b: u8, label: &[u8]) {
    let [x, y, w, h] = trusted::studio_rect(b);
    let allow = b == trusted::ALLOW;
    round_rect(p, x, y, w, h, if allow { BLACK } else { GREY });
    let tw = label.len() as u32 * 18 - 3;
    p.print(x + (w - tw) / 2, y + (h - 21) / 2, label, 3, if allow { PAPER } else { BLACK }, false);
}

/// Black at 18 % over the app (Studio's `--fp-scrim`), below the band.
fn lay_scrim<B: Hardware>(p: &mut Pen<B>) {
    for y in BAND_H..H {
        if let Some((_, d)) = p.span(y, 0, W) {
            for px in d {
                *px = status_band::mix(*px, BLACK, 0.18);
            }
        }
    }
}

/// `parts` one after another into `out`, every letter from `from` on small; how many bytes.
fn sentence(out: &mut [u8], parts: &[&[u8]], from: usize) -> usize {
    let n = join(out, parts);
    for b in out[from.min(n)..n].iter_mut() {
        b.make_ascii_lowercase();
    }
    n
}

/// A box with Studio's corners, 27 for a card and 19 for a key (device px 54 and 38; a box over
/// 128 high is a card), each row's ends smoothed by how much of their pixel the curve covers.
fn round_rect<B: Hardware>(p: &mut Pen<B>, x: u32, y: u32, w: u32, h: u32, color: u32) {
    let r = if h > 128 { 54 } else { 38 };
    for k in 0..h {
        let m = k.min(h - 1 - k);
        let d = if m < r { (r - m) as f32 - 0.5 } else { 0.0 };
        let inset = r as f32 - sqrtf((r * r) as f32 - d * d);
        let i = inset as u32;
        p.rect(x + i + 1, y + k, w - 2 * i - 2, 1, color);
        for ex in [x + i, x + w - 1 - i] {
            if let Some(px) = p.px(ex as i32, (y + k) as i32) {
                *px = status_band::mix(*px, color, 1.0 - (inset - i as f32));
            }
        }
    }
}

/// `parts` one after another into `out`; how many bytes.
fn join(out: &mut [u8], parts: &[&[u8]]) -> usize {
    let mut n = 0;
    for part in parts {
        for &b in part.iter() {
            if n < out.len() {
                out[n] = b;
                n += 1;
            }
        }
    }
    n
}
