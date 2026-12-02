//! Shared Faceplate geometry, type and dot artwork. Public dimensions are logical pixels.
mod art;
pub mod tokens;

pub mod swipe;
pub const OPEN_REQUEST: &str = "/tmp/.faceplate-open";

/// Image apps ask Home to open a catalog entry, without gaining the system capability.
pub fn request_open(name: &str) -> std::io::Result<()> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(std::io::Error::other("Invalid application name"));
    }
    let pending = format!("{OPEN_REQUEST}.{}", std::process::id());
    std::fs::write(&pending, name)?;
    std::fs::rename(pending, OPEN_REQUEST)?;
    if crate::sys("home") != "ok" {
        let _ = std::fs::remove_file(OPEN_REQUEST);
        return Err(std::io::Error::other("Couldn’t reach Home"));
    }
    Ok(())
}

/// Hand an editable request to the foreground Agent through its declared shared directory.
pub fn write_agent_draft(request: &str) -> std::io::Result<()> {
    let tmp = format!("/tmp/.faceplate-ask.{}", std::process::id());
    std::fs::write(&tmp, request.trim())?;
    std::fs::rename(tmp, "/tmp/.faceplate-ask")?;
    Ok(())
}

pub fn ask_agent(request: &str) -> std::io::Result<()> {
    write_agent_draft(request)?;
    request_open("agent")
}
pub use self::tokens::theme::ash::light as palette;
use self::tokens::{device, radius, size, TextStyle};
use crate::{Canvas, Color, Face, Rect};

pub const TYPEFACE: &str = "Space Grotesk";
pub const SCALE: f32 = device::HANDSET.scale;

pub fn px(logical: f32) -> i32 {
    (logical * SCALE).round() as i32
}

pub fn bounds(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(px(x), px(y), px(x + w), px(y + h))
}

pub fn plate(canvas: &mut Canvas, rect: Rect, fill: Color) {
    canvas.round_rect(rect, radius::BOX * SCALE, fill)
}

/// Static fonts share a glyph cache across every point size within one application.
pub struct Typography {
    light: Face,
    regular: Face,
    medium: Face,
    mono: Face,
}

macro_rules! handoff_face {
    ($name:literal) => {{
        #[cfg(feature = "image-fonts")]
        let face = Face::from_bytes(
            &std::fs::read(concat!("/etc/fonts/faceplate/", $name))
                .expect(concat!("missing ", $name)),
        );
        #[cfg(not(feature = "image-fonts"))]
        let face = Face::from_bytes(include_bytes!(concat!("../../fonts/faceplate/", $name)));
        face
    }};
}

impl Typography {
    pub fn load() -> Self {
        Self {
            light: handoff_face!("SpaceGrotesk-Light.ttf"),
            regular: handoff_face!("SpaceGrotesk-Regular.ttf"),
            medium: handoff_face!("SpaceGrotesk-Medium.ttf"),
            mono: handoff_face!("GeistMono-Regular.ttf"),
        }
    }

    fn face(&self, style: &TextStyle) -> Face {
        let base = match (style.mono, style.weight) {
            (true, _) => &self.mono,
            (_, 300) => &self.light,
            (_, 500) => &self.medium,
            _ => &self.regular,
        };
        base.resized(style.size * SCALE)
    }

    pub fn width(&self, style: TextStyle, value: &str) -> f32 {
        self.face(&style)
            .tracked_width(value, style.tracking_em * style.size * SCALE)
            / SCALE
    }

    /// x and top refer to the CSS line box, not the glyph's ink box.
    pub fn label(
        &self,
        canvas: &mut Canvas,
        style: TextStyle,
        value: &str,
        x: f32,
        top: f32,
        color: Color,
    ) {
        let face = self.face(&style);
        let baseline = (px(top) as f32
            + (style.line * SCALE + (face.ascent() + face.descent()) as f32) / 2.0)
            .round() as i32;
        face.draw_run(
            canvas,
            value,
            px(x),
            baseline,
            color,
            style.tracking_em * style.size * SCALE,
            true,
        );
    }
}

/// The 48 by 2 footer mark in the handset shell.
pub fn home_indicator(canvas: &mut Canvas) {
    let bounds = bounds(
        (tokens::device::HANDSET.width - tokens::space::S48) / 2.,
        tokens::device::HANDSET.height - tokens::space::S4 - tokens::space::S2,
        tokens::space::S48,
        tokens::space::S2,
    );
    let tone = palette::LINE_STRONG;
    canvas.round_rect_alpha(bounds, SCALE, tone, (tone >> 24) as f32 / 255.);
}

fn dots(canvas: &mut Canvas, rows: &[u16], x: f32, y: f32, side: f32, color: Color) {
    let pitch = side * SCALE / rows.len() as f32;
    let radius = pitch * art::FINE_DOT_DIAMETER / 2.0;
    for (row, &mask) in rows.iter().enumerate() {
        let mut lit = mask;
        while lit != 0 {
            let col = lit.trailing_zeros();
            canvas.circle(
                x * SCALE + (col as f32 + 0.5) * pitch,
                y * SCALE + (row as f32 + 0.5) * pitch,
                radius,
                color,
            );
            lit &= lit - 1;
        }
    }
}

pub fn icon(canvas: &mut Canvas, name: &str, x: f32, y: f32, side: f32, color: Color) {
    // Transport symbols use the filled primitives from src/icons/icons.js in every appearance.
    let scale = side / 24.;
    let point = |a: f32, b: f32| [(x + a * scale) * SCALE, (y + b * scale) * SCALE];
    let triangle = |cv: &mut Canvas, a, b, c| cv.triangle([a, b, c], color);
    let key = |cv: &mut Canvas, a, b, w, h, r| {
        cv.round_rect(
            bounds(x + a * scale, y + b * scale, w * scale, h * scale),
            r * scale * SCALE,
            color,
        )
    };
    match name {
        "play" => triangle(canvas, point(8., 5.), point(19., 12.), point(8., 19.)),
        "pause" => {
            key(canvas, 7., 5., 3.5, 14., 1.);
            key(canvas, 13.5, 5., 3.5, 14., 1.);
        }
        "stop" => key(canvas, 6., 6., 12., 12., 2.),
        "record" => {
            let [cx, cy] = point(12., 12.);
            canvas.circle(cx, cy, 6. * scale * SCALE, color);
        }
        "next" => {
            triangle(canvas, point(5., 6.), point(14., 12.), point(5., 18.));
            key(canvas, 16.5, 6., 2.5, 12., 1.);
        }
        "prev" | "previous" => {
            triangle(canvas, point(19., 6.), point(10., 12.), point(19., 18.));
            key(canvas, 5., 6., 2.5, 12., 1.);
        }
        "forward" | "rewind" => {
            let (a, b) = if name == "forward" {
                (3., 21.)
            } else {
                (21., 3.)
            };
            triangle(canvas, point(a, 6.), point(12., 12.), point(a, 18.));
            triangle(canvas, point(12., 6.), point(b, 12.), point(12., 18.));
        }
        _ => {
            if let Some(rows) = art::symbol(name) {
                let columns = rows.iter().fold(0u16, |all, row| all | row);
                if columns != 0 {
                    let left = columns.trailing_zeros() as f32;
                    let right = (15 - columns.leading_zeros()) as f32;
                    let top = rows.iter().position(|&row| row != 0).unwrap() as f32;
                    let bottom = rows.iter().rposition(|&row| row != 0).unwrap() as f32;
                    let pitch = side / 9.;
                    let shift = |first, last| {
                        let delta = (4. - (first + last) * 0.5) * pitch;
                        if pitch.fract() == 0. {
                            f32::round(delta * 2.) / 2.
                        } else {
                            delta
                        }
                    };
                    dots(
                        canvas,
                        rows,
                        x + shift(left, right),
                        y + shift(top, bottom),
                        side,
                        color,
                    );
                }
            }
        }
    }
}

/// Continuous marker drawings on the moving map use the handoff's 24-unit grid.
pub fn map_symbol(cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, color: Color) {
    let unit = side / 24.0;
    let width = 1.9 * unit * SCALE / (unit * 1.6).sqrt();
    for stroke in art::marker(name) {
        for pair in stroke.windows(2) {
            let point = |(a, b): (f32, f32)| {
                (
                    (x + (a - 12.) * unit) * SCALE,
                    (y + (b - 12.) * unit) * SCALE,
                )
            };
            let (ax, ay) = point(pair[0]);
            let (bx, by) = point(pair[1]);
            cv.line(ax, ay, bx, by, width, color);
        }
    }
}

pub fn numerals(canvas: &mut Canvas, value: &str, mut x: f32, y: f32, height: f32, color: Color) {
    let pitch = height / 7.;
    let radius = pitch * SCALE * art::FINE_DOT_DIAMETER / 2.;
    for ch in value.chars() {
        let Some((width, rows)) = art::numeral(ch) else {
            continue;
        };
        for (row, mask) in rows.iter().enumerate() {
            for col in 0..width {
                if mask & (1 << col) != 0 {
                    canvas.circle(
                        (x + (col as f32 + 0.5) * pitch) * SCALE,
                        (y + (row as f32 + 0.5) * pitch) * SCALE,
                        radius,
                        color,
                    )
                }
            }
        }
        x += (width as f32 + 1.) * pitch;
    }
}
pub fn application_picture(
    canvas: &mut Canvas,
    name: &str,
    frame: usize,
    x: f32,
    y: f32,
    side: f32,
    color: Color,
) {
    if side <= size::ICON_LG {
        if let Some(rows) = art::small(name) {
            dots(canvas, rows, x, y, side, color);
            return;
        }
    }
    if let Some((_, frames)) = art::film(name) {
        dots(canvas, &frames[frame % frames.len()], x, y, side, color);
    }
}

/// Play a tile's film once, slowing to rest. Home waits three seconds between plays.
pub fn film_frame(name: &str, elapsed_ms: f64, running: bool) -> usize {
    let Some((fps, frames)) = art::film(name) else {
        return 0;
    };
    let count = frames.len();
    if count < 2 || elapsed_ms < 0.0 {
        return 0;
    }
    let interval = 1000.0 / fps as f64;
    if running || matches!(name, "notes" | "browser") {
        return 1 + (elapsed_ms / interval) as usize % (count - 1);
    }
    let duration = |i: usize| interval * (1.0 + 2.2 * (i as f64 / count as f64).powi(3));
    let cycle = (0..count).map(duration).sum::<f64>() + 3000.0;
    let mut t = elapsed_ms % cycle;
    for i in 0..count {
        t -= duration(i);
        if t < 0.0 {
            return i;
        }
    }
    0
}
