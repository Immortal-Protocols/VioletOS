//! Faceplate's paired voice drawings. Edge uses the solid dots, two rows and
//! three-row ramp from 606bc824. Sample the same short history as Bars, so
//! Display needs neither a second animation loop nor a frame-sized canvas.
use super::super::sinf;
use super::{disc_rows, over, round_box, Hardware, Pen, VoiceRender, INSET, W};

pub const CORNER_ROWS: u32 = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VoiceStyle {
    #[default]
    Edge,
    Bars,
    Wave,
    Gauge,
    Lamp,
    Glow,
    Liquid,
    Ripple,
}

impl VoiceStyle {
    pub fn liquid(self) -> bool { matches!(self, Self::Liquid | Self::Ripple) }

    pub fn decode(flags: u8) -> Self {
        match (flags >> 3) & 7 {
            1 => Self::Bars,
            2 => Self::Wave,
            3 => Self::Gauge,
            4 => Self::Lamp,
            5 => Self::Glow,
            6 => Self::Liquid,
            7 => Self::Ripple,
            _ => Self::Edge,
        }
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Distances along each row in logical pixels. The longer radius follows the
// actual Play glass (see faceplate/edge.rs). Only the painting extends down
// the sides. The system's touch target stays at 72 physical rows.
fn edge(p: &mut Pen<impl Hardware>, v: &VoiceRender, ink: u32, accent: u32) {
    use core::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
    let radius = if cfg!(fogona_board) { 34.0 } else { 24.0 };
    let (pitch, first, gap, rows, min, max) = if v.three {
        (4.6, 3.8, 3.9, 3, 0.46, 1.2)
    } else {
        (5.0, 4.0, 4.6, 2, 0.5, 1.3)
    };
    let arc = radius * FRAC_PI_4;
    // A separate 36-point band cannot paint over the app. Taper the last
    // dot inside it instead of clipping a full-size dot at the boundary.
    let vertical = if cfg!(band_over_app) { 50. } else { arc + 34. - radius };
    for row in 0..rows {
        let d = first + row as f32 * gap;
        let r = radius - d;
        let half = r * FRAC_PI_4;
        let reach = if v.three { [1., 0.68, 0.4][row] } else { 1. };
        let mut n = -((vertical - arc + half) / pitch + 0.5) as i32;
        while n as f32 * pitch <= 104. - arc + half {
            let u = n as f32 * pitch;
            n += 1;
            let (x, y, s) = if u > half {
                (radius + u - half, d, arc + u - half)
            } else if u < -half {
                (d, radius - u - half, -(arc - u - half))
            } else {
                let a = FRAC_PI_4 + u / r;
                (
                    radius - sinf(a + FRAC_PI_2) * r,
                    radius - sinf(a) * r,
                    u / r * radius,
                )
            };
            let y = ((y * 4. + 0.5) as i32) as f32 * 0.5;
            if y + 4. < p.clip.y0 as f32 || y - 4. > p.clip.y1 as f32 {
                continue;
            }
            let a = s.abs();
            let far = a / (if s > 0. { 104. } else { vertical } * reach);
            if far >= 1. {
                continue;
            }
            let x = ((x * 4. + 0.5) as i32) as f32 * 0.5;
            for side in 0..2 {
                let left = side == 0;
                if !left && v.muted {
                    continue;
                }
                let history = if left { &v.out_history } else { &v.in_history };
                // Voice travels from the corner outward at 320 logical pixels/s.
                let delay = ((a / 320. + row as f32 * 0.02) * 30.).min(10.999);
                let i = delay as usize;
                let f = delay - i as f32;
                let level = (history[11 - i] as f32 * (1. - f) + history[10 - i] as f32 * f) / 255.;
                let breath = if v.reduced {
                    0.
                } else {
                    0.045 * sinf(v.clock_s * 1.25 + side as f32 * 1.6)
                };
                let rest = smooth((0.8 + breath - far - row as f32 * 0.03) / 0.3)
                    * [1., 0.84, 0.68][row]
                    * if left { 0.76 } else { 0.68 };
                let signal = if left && v.thinking && !v.reduced {
                    let wave =
                        0.5 + 0.5 * sinf(((a - v.clock_s * 84.) / 44. - row as f32 * 0.12) * TAU);
                    wave * wave * wave
                } else if v.reduced {
                    if (if left { v.out_env } else { v.in_env }) > 0.15 {
                        0.9
                    } else {
                        0.
                    }
                } else {
                    smooth((level * 1.4 - far - row as f32 * 0.04) / 0.2)
                };
                let strength = if left && v.thinking {
                    0.22 + 0.78 * signal
                } else {
                    rest.max(signal)
                };
                let size = (min + (max - min) * strength)
                    * [1., 0.82, 0.67][row]
                    * ((1. - far) * 5.).min(1.);
                if size >= 0.3 {
                    disc_rows(
                        p,
                        if left { x } else { W as f32 - x },
                        y,
                        size * 2.,
                        if left { accent } else { ink },
                        1.,
                        CORNER_ROWS as i32,
                    );
                }
            }
        }
    }
}

fn bars(p: &mut Pen<impl Hardware>, levels: &[u8; 12], mirror: bool, color: u32) {
    for (i, level) in levels.iter().enumerate() {
        let h = (u32::from(*level) * 40 / 255).max(if i == 11 { 6 } else { 0 });
        if h == 0 {
            continue;
        }
        let x = INSET + i as u32 * 10;
        let x = if mirror { W - x - 6 } else { x };
        round_box(p, x as f32, 32. - h as f32 * 0.5, 6., h as f32, 3., color);
    }
}

fn wave(p: &mut Pen<impl Hardware>, mirror: bool, level: f32, t: f32, color: u32) {
    // Three traveling curves under a bell. Composite each stroke directly
    // against the current row, including transparent hardware overlays.
    for x in 0..144 {
        let u = x as f32 / 36. - 2.;
        let f = 4. / (4. + u * u * u * u);
        let swing = 17.2 * level * f * f * f * f;
        let px = (INSET + x) as i32;
        let px = if mirror { W as i32 - 1 - px } else { px };
        for (k, shift, opacity) in [(0.34, 0., 0.2), (-0.6, 0.5, 0.45), (1., 1., 1.)] {
            let mid = 32. - swing * k * sinf(4.4 * u - t * 8. - shift);
            for y in (mid as i32 - 2).max(p.clip.y0 as i32)..(mid as i32 + 3).min(p.clip.y1 as i32)
            {
                let a = (2. - (y as f32 + 0.5 - mid).abs()).clamp(0., 1.);
                over(p, px, y, color, opacity * a);
            }
        }
    }
}

// A capsule in a U-shaped cradle. Leave a gap on either side of the
// diagonal so the slash stays visible on both light and dark surfaces.
fn microphone_off(p: &mut Pen<impl Hardware>, ink: u32) {
    use super::super::sqrtf;
    let x0 = W as i32 - 76;
    for y in 11.max(p.clip.y0)..54.min(p.clip.y1) {
        let dy = y as f32 + 0.5 - 32.;
        for x in -20..20 {
            let dx = x as f32 + 0.5;
            let cap = (dy + 5.).abs() - 6.;
            let capsule = 7.5 - sqrtf(dx * dx + cap.max(0.) * cap.max(0.));
            let radius = sqrtf(dx * dx + dy.max(0.) * dy.max(0.));
            let cradle = (2.25 - (radius - 12.).abs()).min(dy + 4.);
            let stem = (2.5 - dx.abs()).min(dy - 12.).min(21. - dy);
            let line = (dx - dy).abs() * core::f32::consts::FRAC_1_SQRT_2;
            let slash = (2.5 - line).min(33. - (dx + dy).abs());
            let glyph = capsule.max(cradle).max(stem).min(line - 4.5);
            over(p, x0 + x, y as i32, ink, slash.max(glyph).clamp(0., 1.));
        }
    }
}

pub(super) fn paint(p: &mut Pen<impl Hardware>, v: &VoiceRender, ink: u32, left_ink: u32, accent: u32) {
    if v.muted {
        microphone_off(p, ink);
    }
    if v.style.liquid() {
        return liquid(p, v, left_ink, ink);
    }
    if v.connecting {
        // A pending connection carries no microphone or playback levels.
        for i in 0..3 {
            let r = if v.reduced {
                4.
            } else {
                4. + 1.5 * sinf(v.clock_s * 6. - i as f32)
            };
            disc_rows(p, 56. + i as f32 * 16., 32., r, left_ink, 1., 72);
        }
        return;
    }
    if v.style == VoiceStyle::Glow {
        return super::super::draw_voice_band(p, v);
    }
    if v.style == VoiceStyle::Edge {
        return edge(p, v, ink, accent);
    }
    if p.clip.y0 >= 56 {
        return;
    }
    for right in [false, true] {
        if right && v.muted {
            continue;
        }
        let color = if right { ink } else { accent };
        let x = if right {
            W as f32 - INSET as f32 - 116.
        } else {
            INSET as f32
        };
        let level = if right { v.in_env } else { v.out_env };
        let thinking = !right && v.thinking;
        let t = if v.reduced { 0. } else { v.clock_s };
        let level = if thinking {
            0.42 + 0.22 * sinf(t * 5.)
        } else if v.reduced {
            if level > 0.15 {
                0.7
            } else {
                0.
            }
        } else {
            level
        };
        match v.style {
            VoiceStyle::Bars => {
                if thinking || v.reduced {
                    let mut h = [0; 12];
                    for (i, a) in h.iter_mut().enumerate() {
                        let dx = i as f32 - 5.5 - 5.5 * sinf(t * 4.);
                        *a = (level * 255. / (1. + dx * dx * 0.4)) as u8;
                    }
                    bars(p, &h, right, color);
                } else {
                    bars(
                        p,
                        if right { &v.in_history } else { &v.out_history },
                        right,
                        color,
                    );
                }
            }
            VoiceStyle::Wave => wave(p, right, level, t, color),
            VoiceStyle::Gauge => {
                let w = 10. + 106. * level;
                for y in 26..38 {
                    if y >= p.clip.y0 && y < p.clip.y1 {
                        for dx in 0..116 {
                            over(p, x as i32 + dx, y as i32, color, 0.22);
                        }
                    }
                }
                round_box(
                    p,
                    if right { x + 116. - w } else { x },
                    26.,
                    w,
                    12.,
                    6.,
                    color,
                );
            }
            VoiceStyle::Lamp => disc_rows(p, x + 58., 32., 5. + 12. * level, color, 1., 72),
            VoiceStyle::Edge | VoiceStyle::Glow | VoiceStyle::Ripple | VoiceStyle::Liquid => {}
        }
    }
}

// Sample once per frame. Display can ask for the same header a scanline
// at a time. Trigonometry, phase and audio interpolation stay off that path.
impl VoiceRender {
    pub fn liquid_profile(&mut self, presence: f32, mic: f32, thought: f32, fraction: f32) {
        let ease = |s: f32| smooth(s.clamp(0., 1.));
        let bell = |x: f32| { let t = (1. - x * x).max(0.); t * t * t };
        let t = if self.reduced { 0. } else { self.clock_s };
        for side in 0..2 {
            let history = if side == 0 { self.out_history } else { self.in_history };
            let now = if side == 0 { self.out_env } else { self.in_env };
            let opening = ease(if side == 0 { presence } else { mic.min(presence) });
            let tap = if self.flash_ear as usize == side + 1 && !self.reduced { self.flash_env } else { 0. };
            let phase = t * 5.6 + side as f32 * 0.87;
            for (i, depth) in self.crests[side].iter_mut().enumerate() {
                let x = i as f32 * 4.;
                // Interpolate across the 30 Hz history clock. The syllable
                // moves in from the corner even when reports arrive in bursts.
                let lag = (x * 0.044 + 1. - fraction).clamp(0., 10.999);
                let j = lag as usize;
                let a = history[11 - j] as f32;
                let b = history[10 - j] as f32;
                let sample = (a + (b - a) * (lag - j as f32)) / 255.;
                let mut power = (0.68 * sample + 0.32 * now).clamp(0., 1.);
                if side == 0 {
                    power = power.max(thought * (0.36 + 0.15 * sinf(t * 3.8 - x * 0.031)));
                }
                if self.reduced { power = if power > 0.12 { 0.6 } else { 0. }; }
                let wave = sinf(phase - x * 0.055);
                let drift = sinf(phase * 0.57 - x * 0.031);
                let h = if self.style == VoiceStyle::Ripple {
                    let mask = bell((x - 85.) / 85.);
                    mask * (10. + power * (29. + 13. * wave + 5. * drift))
                        + 10. * power * bell((x - 135.) / 43.)
                } else if self.three {
                    // A single rounded drop hanging from the glass.
                    let c = 94. + (6. * drift + 4. * wave) * power;
                    (12. + (36. + 6. * drift) * power) * bell((x - c) / (48. + 22. * power))
                        + 4. * bell((x - 94.) / 83.)
                } else {
                    // A continuous meniscus around the outside corner.
                    let foot = (1. - x / 58.).max(0.);
                    let lip = (1. - x / 176.).max(0.);
                    51. * foot * foot * foot + (9. + 6. * power) * lip * lip
                        + (5. + power * (28. + 7. * wave + 4. * drift)) *
                            bell((x - 70. - 14. * power * drift) / (70. + 12. * power))
                        + 7. * power * bell((x - 124.) / 49.)
                };
                *depth = (4. * opening * (h * (1. - 0.15 * tap)).min(63.) + 0.5) as u8;
            }
        }
    }
}

fn liquid(p: &mut Pen<impl Hardware>, v: &VoiceRender, left: u32, right: u32) {
    for (side, ink) in [left, right].into_iter().enumerate() {
        let crest = &v.crests[side];
        for i in 0..crest.len() - 1 {
            let y0 = crest[i] as f32 * 0.25;
            let y1 = crest[i + 1] as f32 * 0.25;
            if y0.max(y1) <= p.clip.y0 as f32 { continue; }
            for k in 0..4 {
                let x = (i * 4 + k) as i32;
                let x = if side == 0 { x } else { W as i32 - x - 1 };
                let height = y0 + (y1 - y0) * (k as f32 + 0.5) * 0.25;
                for y in p.clip.y0..p.clip.y1.min(height as u32 + 1) {
                    over(p, x, y as i32, ink, (height - y as f32).min(1.));
                }
            }
        }
    }
}
