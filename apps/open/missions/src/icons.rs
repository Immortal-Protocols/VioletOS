//! Crisp Faceplate Round 5 dot-matrix emblems for the Missions app:
//! category icons (Apps, OS, Security), featured hero artwork, and the
//! target beacon used in loading / empty / offline states.
use crate::model::Category;
use violet::{
    faceplate::{self as fp, tokens::size, Hold},
    Canvas, Color,
};

/// Convert a 16x16 ASCII bitmap (`#` = lit, `.` = off) into Faceplate's
/// row-major bitmask array (bit 0 = leftmost column).
const fn grid16(lines: [&str; 16]) -> [u32; 16] {
    let mut out = [0u32; 16];
    let mut r = 0;
    while r < 16 {
        let bytes = lines[r].as_bytes();
        let mut c = 0;
        let mut mask = 0u32;
        while c < 16 && c < bytes.len() {
            if bytes[c] == b'#' {
                mask |= 1u32 << c;
            }
            c += 1;
        }
        out[r] = mask;
        r += 1;
    }
    out
}

/// Convert a 9x9 ASCII bitmap (`#` = lit, `.` = off) for compact row icons.
const fn grid9(lines: [&str; 9]) -> [u32; 9] {
    let mut out = [0u32; 9];
    let mut r = 0;
    while r < 9 {
        let bytes = lines[r].as_bytes();
        let mut c = 0;
        let mut mask = 0u32;
        while c < 9 && c < bytes.len() {
            if bytes[c] == b'#' {
                mask |= 1u32 << c;
            }
            c += 1;
        }
        out[r] = mask;
        r += 1;
    }
    out
}

/// Apps: 2x2 modular bento tiles with a faceted spark tile in the top-right.
pub const APP_16: [u32; 16] = grid16([
    "................",
    "..####....##....",
    ".######..####...",
    ".######.######..",
    ".######.######..",
    ".######..####...",
    "..####....##....",
    "................",
    "................",
    "..####...####...",
    ".######.######..",
    ".######.######..",
    ".######.######..",
    ".######.######..",
    "..####...####...",
    "................",
]);

pub const APP_9: [u32; 9] = grid9([
    ".........",
    ".###..#..",
    ".###.###.",
    ".###..#..",
    ".........",
    ".###.###.",
    ".###.###.",
    ".###.###.",
    ".........",
]);

/// OS: Precision silicon processor / kernel core with pins and inner die.
pub const OS_16: [u32; 16] = grid16([
    "................",
    "....#..##..#....",
    "....#..##..#....",
    "...##########...",
    ".###........###.",
    "...#........#...",
    "...#..####..#...",
    ".###..####..###.",
    ".###..####..###.",
    "...#..####..#...",
    "...#........#...",
    ".###........###.",
    "...##########...",
    "....#..##..#....",
    "....#..##..#....",
    "................",
]);

pub const OS_9: [u32; 9] = grid9([
    "..#.#.#..",
    ".#######.",
    "##.....##",
    ".#..#..#.",
    "##.###.##",
    ".#..#..#.",
    "##.....##",
    ".#######.",
    "..#.#.#..",
]);

/// Security: Faceted heraldic shield with a crisp central keyhole emblem.
pub const SECURITY_16: [u32; 16] = grid16([
    "................",
    "......####......",
    "...##########...",
    "..############..",
    "..##........##..",
    "..##...##...##..",
    "..##..####..##..",
    "..##..####..##..",
    "..##...##...##..",
    "...##..##..##...",
    "...##......##...",
    "....##....##....",
    ".....##..##.....",
    "......####......",
    ".......##.......",
    "................",
]);

pub const SECURITY_9: [u32; 9] = grid9([
    "...###...",
    ".#######.",
    ".#.....#.",
    ".#..#..#.",
    ".#.###.#.",
    "..#.#.#..",
    "..#...#..",
    "...#.#...",
    "....#....",
]);

/// Target beacon emblem for empty / offline / loading states.
pub const TARGET_16: [u32; 16] = grid16([
    "................",
    ".....######.....",
    "...###....###...",
    "..##........##..",
    "..#..........#..",
    ".#....####....#.",
    ".#...#....#...#.",
    ".#..#..##..#..#.",
    ".#..#..##..#..#.",
    ".#...#....#...#.",
    ".#....####....#.",
    "..#..........#..",
    "..##........##..",
    "...###....###...",
    ".....######.....",
    "................",
]);

/// Draw a dot-matrix grid honoring the active Faceplate look (round/bold/fine/square/pixel).
fn draw_grid(
    cv: &mut Canvas,
    grid: &[u32],
    cols: usize,
    x: f32,
    y: f32,
    side: f32,
    color: Color,
    alpha: f32,
) {
    let look = fp::look();
    let settings = &look.settings;
    let pixel = settings.is("iconTheme", "pixel");
    let join = match settings.get("join") {
        "chosen" => "",
        other => other,
    };
    let how = fp::Dots {
        shape: if pixel { "pixel" } else { settings.get("dots") },
        join: if pixel { "" } else { join },
        hold: (Hold::Centre, Hold::Centre),
        live: None,
        alpha,
    };
    if pixel && settings.is("pixelGrid", "fine") {
        let fine = fp::fine_grid(grid, cols);
        fp::matrix(cv, &fine, 2 * cols - 1, x, y, side, color, how);
    } else {
        fp::matrix(cv, grid, cols, x, y, side, color, how);
    }
}

/// Draw the category dot-matrix icon inside a square box `side` wide at `(x, y)`.
/// Uses the crisp 9x9 matrix for small row glyphs (<= 28px) and the full 16x16
/// artwork for hero / detail badges.
pub fn draw_category(
    cv: &mut Canvas,
    category: Category,
    x: f32,
    y: f32,
    side: f32,
    color: Color,
) {
    if side <= size::ICON_MD + 4.0 {
        let grid: &[u32; 9] = match category {
            Category::App => &APP_9,
            Category::Os => &OS_9,
            Category::Security => &SECURITY_9,
        };
        draw_grid(cv, grid, 9, x, y, side, color, 1.0);
    } else {
        let grid: &[u32; 16] = match category {
            Category::App => &APP_16,
            Category::Os => &OS_16,
            Category::Security => &SECURITY_16,
        };
        draw_grid(cv, grid, 16, x, y, side, color, 1.0);
    }
}

/// Draw the Featured Hero card's right-hand dot-matrix illustration:
/// a subtle dot-matrix halo behind the bold 16x16 category emblem.
#[allow(dead_code)]
pub fn draw_featured_art(
    cv: &mut Canvas,
    category: Category,
    x: f32,
    y: f32,
    side: f32,
    primary: Color,
    accent: Color,
) {
    // Subtle corner accent lamp in the upper-right of the artwork bay
    let lamp = 3.0;
    cv.circle(
        (x + side - lamp - 2.0) * fp::SCALE,
        (y + lamp + 2.0) * fp::SCALE,
        lamp * fp::SCALE,
        accent,
    );
    let pad = (side * 0.14).round();
    let glyph = side - 2.0 * pad;
    draw_category(cv, category, x + pad, y + pad, glyph, primary);
}

/// Draw the concentric mission target emblem (empty / offline / loading cards).
pub fn draw_target(cv: &mut Canvas, x: f32, y: f32, side: f32, color: Color) {
    draw_grid(cv, &TARGET_16, 16, x, y, side, color, 1.0);
}

/// Draw a deterministic 5x5 mirrored dot-matrix contributor avatar (from `model::dot_avatar_bits`).
pub fn draw_avatar(cv: &mut Canvas, bits: [u8; 5], x: f32, y: f32, side: f32, color: Color) {
    let rows = bits.map(u32::from);
    draw_grid(cv, &rows, 5, x, y, side, color, 1.0);
}
