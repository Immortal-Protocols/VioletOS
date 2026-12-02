//! Rasterize the protected status bar using the same design tokens as Home.
use super::{Hardware, Pen, VoiceRender, BAND_H, W};
#[allow(dead_code)]
#[path = "../../apps/lib/violet/src/faceplate/tokens.rs"]
mod tokens;
pub use self::tokens::theme::ash::light as colors;

const ATLAS: &[u8] = include_bytes!("faceplate-band.alpha");
const SCALE: f32 = tokens::device::HANDSET.scale;
const INSET: u32 = (tokens::layout::INSET * SCALE) as u32;
const GAP: u32 = (tokens::space::S8 * SCALE) as u32;
const ICON: u32 = (tokens::size::ICON_XS * SCALE) as u32;

fn glyph(p: &mut Pen<impl Hardware>, offset: usize, width: usize, x: u32, y: u32) {
    let dest = p.hw.scanout();
    for row in 0..32 {
        for col in 0..width {
            let a = u32::from(ATLAS[offset + row * width + col]);
            if a == 0 {
                continue;
            }
            let blend = |shift: u32| {
                let bg = (colors::CHASSIS >> shift) & 255;
                let fg = (colors::INK_1 >> shift) & 255;
                (bg * (255 - a) + fg * a + 127) / 255
            };
            let address = (y as usize + row) * W as usize + x as usize + col;
            dest[address] = 0xff00_0000 | (blend(16) << 16) | (blend(8) << 8) | blend(0);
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

pub fn paint(p: &mut Pen<impl Hardware>, status: u32, indicators: u32, voice: &VoiceRender) {
    p.rect(0, 0, W, BAND_H, colors::CHASSIS);
    if voice.active {
        voice_bars(p, INSET, &voice.out_history, colors::ACCENT);
        if !voice.muted {
            voice_bars(p, W - INSET - 116, &voice.in_history, colors::INK_1);
        }
    } else if status & (1 << 31) != 0 {
        let minute = (status & 0xffff).min(1439);
        let hour = minute / 60;
        let mut x = INSET;
        let mut digit = |index: u32| {
            glyph(p, index as usize * 640, 20, x, GAP);
            x += if index == 10 { 7 } else { 16 };
        };
        if hour >= 10 {
            digit(hour / 10);
        }
        digit(hour % 10);
        digit(10);
        digit((minute % 60) / 10);
        digit(minute % 10);
        if status & (1 << 16) != 0 {
            glyph(p, 11 * 640, 32, W - INSET - ICON * 2 - GAP, GAP);
        }
        if status & (1 << 17) != 0 {
            glyph(p, 11 * 640 + 32 * 32, 32, W - INSET - ICON, GAP);
        }
    }
    // System-owned activity lamps remain visible while a sensor is held.
    for (bit, x) in [(1, 184), (2, 204)] {
        if indicators & bit != 0 {
            for dy in 0..12u32 {
                let inset = [4, 2, 1, 1, 0, 0, 0, 0, 1, 1, 2, 4][dy as usize];
                p.rect(x + inset, 26 + dy, 12 - 2 * inset, 1, colors::ACCENT);
            }
        }
    }
}
