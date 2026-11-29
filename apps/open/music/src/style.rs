//! Locomo Music design tokens (Acid Yellow Light & Ink Dark themes) and vector icons.
use violet::{canvas::mix, Canvas, Color, Rect};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    pub surface: Color,
    pub card: Color,
    pub card_alt: Color,
    pub ink: Color,
    pub muted: Color,
    pub line: Color,
    pub border: Color,
    pub active_bg: Color,
    pub active_fg: Color,
    pub danger: Color,
    pub ok: Color,
}

impl Theme {
    /// Signature Locomo Music light theme (#cde50b acid yellow + #191919 ink).
    pub const LIGHT: Theme = Theme {
        dark: false,
        surface: 0xff_cd_e5_0b,
        card: 0xff_c2_da_08,
        card_alt: 0xff_b8_d0_06,
        ink: 0xff_19_19_19,
        muted: 0xff_46_4e_0a,
        line: 0xff_9f_b4_0c,
        border: 0xff_6f_7e_0c,
        active_bg: 0xff_19_19_19,
        active_fg: 0xff_cd_e5_0b,
        danger: 0xff_74_18_18,
        ok: 0xff_1b_5e_20,
    };

    /// Signature Locomo Music dark theme (#191919 ink + #cde50b acid yellow).
    pub const DARK: Theme = Theme {
        dark: true,
        surface: 0xff_19_19_19,
        card: 0xff_24_24_24,
        card_alt: 0xff_2f_2f_2f,
        ink: 0xff_cd_e5_0b,
        muted: 0xff_92_a0_2c,
        line: 0xff_33_36_1c,
        border: 0xff_58_62_16,
        active_bg: 0xff_cd_e5_0b,
        active_fg: 0xff_19_19_19,
        danger: 0xff_ff_9b_9b,
        ok: 0xff_8b_e2_4c,
    };

    pub fn get(dark: bool) -> Theme {
        if dark { Self::DARK } else { Self::LIGHT }
    }
}

/// Draw a crisp 2px rounded border over `fill` (or transparent background).
pub fn outline(c: &mut Canvas, r: Rect, radius: f32, border: Color, bg: Color) {
    c.round_rect(r, radius, border);
    c.round_rect(r.inset(2), (radius - 2.0).max(0.0), bg);
}

/// Draw a solid pill or outlined pill button.
pub fn pill(c: &mut Canvas, r: Rect, radius: f32, active: bool, t: &Theme) {
    if active {
        c.round_rect(r, radius, t.active_bg);
    } else {
        outline(c, r, radius, t.border, t.surface);
    }
}

/// Draw a Locomo vinyl record with grooves, center label, and optional rotation tick.
pub fn record(c: &mut Canvas, cx: f32, cy: f32, r: f32, angle: f32, t: &Theme) {
    c.circle(cx, cy, r, t.ink);
    let groove = mix(t.ink, t.surface, 0.22);
    for frac in [0.84f32, 0.72, 0.60, 0.48] {
        c.ring(cx, cy, r * frac, 1.8, groove);
    }
    // Rotating sheen/marker line so you can see the vinyl spinning when playing.
    let (sa, ca) = angle.sin_cos();
    let x0 = cx + ca * (r * 0.40);
    let y0 = cy + sa * (r * 0.40);
    let x1 = cx + ca * (r * 0.88);
    let y1 = cy + sa * (r * 0.88);
    c.line(x0, y0, x1, y1, 3.0, mix(t.ink, t.surface, 0.42));
    // Center label in signature surface color
    c.circle(cx, cy, r * 0.34, t.surface);
    c.ring(cx, cy, r * 0.34, 2.0, t.ink);
    c.circle(cx, cy, r * 0.10, t.ink);
}

/// Draw a crisp heart icon (filled or outlined) centered at (cx, cy) with half-size `s`.
pub fn heart(c: &mut Canvas, cx: f32, cy: f32, s: f32, filled: bool, color: Color, bg: Color) {
    let r = s * 0.52;
    let lx = cx - s * 0.44;
    let rx = cx + s * 0.44;
    let ty = cy - s * 0.18;
    if filled {
        c.circle(lx, ty, r, color);
        c.circle(rx, ty, r, color);
        c.triangle(
            [
                [cx - s * 0.92, ty + r * 0.25],
                [cx + s * 0.92, ty + r * 0.25],
                [cx, cy + s * 0.98],
            ],
            color,
        );
    } else {
        // Outer filled heart, then slightly smaller inner heart in `bg` for crisp outline.
        heart(c, cx, cy, s, true, color, bg);
        heart(c, cx, cy, s * 0.68, true, bg, bg);
    }
}

/// Draw a play triangle centered at (cx, cy).
pub fn play_icon(c: &mut Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    c.triangle(
        [
            [cx - s * 0.55, cy - s * 0.82],
            [cx - s * 0.55, cy + s * 0.82],
            [cx + s * 0.90, cy],
        ],
        color,
    );
}

/// Draw pause bars centered at (cx, cy).
pub fn pause_icon(c: &mut Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    let bw = (s * 0.42).round() as i32;
    let bh = (s * 0.82).round() as i32;
    let gap = (s * 0.24).round() as i32;
    let x = cx.round() as i32;
    let y = cy.round() as i32;
    c.round_rect(Rect::new(x - gap - bw, y - bh, x - gap, y + bh), 3.0, color);
    c.round_rect(Rect::new(x + gap, y - bh, x + gap + bw, y + bh), 3.0, color);
}

/// Draw next/skip-forward icon centered at (cx, cy).
pub fn next_icon(c: &mut Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    c.triangle(
        [
            [cx - s * 0.72, cy - s * 0.72],
            [cx - s * 0.72, cy + s * 0.72],
            [cx + s * 0.42, cy],
        ],
        color,
    );
    let bx = (cx + s * 0.48).round() as i32;
    let bw = (s * 0.30).max(4.0).round() as i32;
    let bh = (s * 0.72).round() as i32;
    let y = cy.round() as i32;
    c.round_rect(Rect::new(bx, y - bh, bx + bw, y + bh), 2.0, color);
}

/// Draw previous/skip-back icon centered at (cx, cy).
pub fn prev_icon(c: &mut Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    c.triangle(
        [
            [cx + s * 0.72, cy - s * 0.72],
            [cx + s * 0.72, cy + s * 0.72],
            [cx - s * 0.42, cy],
        ],
        color,
    );
    let bx = (cx - s * 0.78).round() as i32;
    let bw = (s * 0.30).max(4.0).round() as i32;
    let bh = (s * 0.72).round() as i32;
    let y = cy.round() as i32;
    c.round_rect(Rect::new(bx, y - bh, bx + bw, y + bh), 2.0, color);
}

/// Animated 3-bar equalizer icon for the currently playing track row.
pub fn eq_bars(c: &mut Canvas, cx: i32, cy: i32, phase: u32, playing: bool, color: Color) {
    let heights = if playing {
        [
            10 + ((phase * 7) % 18) as i32,
            10 + (((phase * 11) + 9) % 22) as i32,
            10 + (((phase * 5) + 15) % 18) as i32,
        ]
    } else {
        [8, 12, 8]
    };
    let base_y = cy + 14;
    for (i, h) in heights.iter().enumerate() {
        let x0 = cx - 13 + (i as i32) * 10;
        c.round_rect(Rect::new(x0, base_y - h, x0 + 6, base_y), 2.0, color);
    }
}

/// Draw a small sun/moon theme icon centered at (cx, cy).
pub fn theme_icon(c: &mut Canvas, cx: f32, cy: f32, dark: bool, color: Color, bg: Color) {
    if dark {
        // Sun (to switch to light mode)
        c.circle(cx, cy, 8.0, color);
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::FRAC_PI_4;
            let (s, co) = a.sin_cos();
            c.line(cx + co * 11.5, cy + s * 11.5, cx + co * 15.0, cy + s * 15.0, 2.4, color);
        }
    } else {
        // Crescent moon (to switch to dark mode)
        c.circle(cx, cy, 12.0, color);
        c.circle(cx + 5.5, cy - 3.5, 10.5, bg);
    }
}

/// Draw a magnifying glass search icon centered at (cx, cy).
pub fn search_icon(c: &mut Canvas, cx: f32, cy: f32, color: Color) {
    c.ring(cx - 3.0, cy - 3.0, 9.5, 2.6, color);
    c.line(cx + 4.0, cy + 4.0, cx + 11.5, cy + 11.5, 3.0, color);
}

/// Draw a distinctive minimal geometric emblem for each station card.
pub fn station_emblem(c: &mut Canvas, index: usize, cx: f32, cy: f32, r: f32, color: Color, bg: Color) {
    match index % 6 {
        0 => {
            // Concentric vinyl rings
            c.ring(cx, cy, r, 3.0, color);
            c.ring(cx, cy, r * 0.62, 2.2, color);
            c.circle(cx, cy, r * 0.24, color);
        }
        1 => {
            // Soundwave bars
            let hs = [0.45f32, 0.90, 0.65, 1.0, 0.55];
            for (i, h) in hs.iter().enumerate() {
                let x = (cx - r * 0.8 + (i as f32) * (r * 0.4)).round() as i32;
                let hh = (r * h).round() as i32;
                c.round_rect(Rect::new(x - 3, cy as i32 - hh, x + 4, cy as i32 + hh), 3.0, color);
            }
        }
        2 => {
            // Bold diamond + core
            c.triangle([[cx, cy - r], [cx + r, cy], [cx, cy + r]], color);
            c.triangle([[cx, cy - r], [cx - r, cy], [cx, cy + r]], color);
            c.circle(cx, cy, r * 0.34, bg);
        }
        3 => {
            // Double quarter-note / twin circles + stem
            c.circle(cx - r * 0.36, cy + r * 0.42, r * 0.30, color);
            c.circle(cx + r * 0.36, cy + r * 0.28, r * 0.30, color);
            c.line(cx - r * 0.12, cy + r * 0.36, cx - r * 0.12, cy - r * 0.68, 3.5, color);
            c.line(cx + r * 0.60, cy + r * 0.22, cx + r * 0.60, cy - r * 0.82, 3.5, color);
            c.line(cx - r * 0.12, cy - r * 0.68, cx + r * 0.60, cy - r * 0.82, 5.0, color);
        }
        4 => {
            // Sunburst / star rays
            c.circle(cx, cy, r * 0.36, color);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (s, co) = a.sin_cos();
                c.line(cx + co * r * 0.52, cy + s * r * 0.52, cx + co * r, cy + s * r, 3.0, color);
            }
        }
        _ => {
            // Stacked pulse arcs
            c.circle(cx, cy + r * 0.35, r * 0.24, color);
            c.arc(cx, cy + r * 0.35, r * 0.58, 3.0, -2.5, -0.64, color);
            c.arc(cx, cy + r * 0.35, r * 0.94, 3.0, -2.5, -0.64, color);
        }
    }
}

pub fn fmt_time(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{}:{:02}", secs / 60, secs % 60)
}
