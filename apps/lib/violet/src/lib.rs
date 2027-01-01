//! A small library for VioletOS open apps written in Rust: the /dev/violet
//! devices as ordinary Linux files (runtime/open/abi.rs), drawing on a
//! 720x1600 canvas, text in the Go fonts, and HTTPS with rustls.
pub mod agent;
pub mod boundary;
pub mod app_api;
pub mod camera;
pub mod canvas;
pub mod clip;
pub mod compositor;
pub mod corner;
pub mod device;
pub mod dusk;
mod emoji;
pub mod faceplate;
pub mod frame;
pub mod gpu;
pub mod haptic;
#[cfg(feature = "net")]
pub mod http;
pub mod keyboard;
pub mod location;
/// What the phone says of itself: its charge, its room, its Mac.
pub mod phone;
pub mod paper;
pub mod previous;
/// Text one can take hold of: two taps, a drop at each end, the menu, the letter over the finger.
pub mod select;
#[cfg(feature = "net")]
pub mod shop;
/// For tests: whether what moves is one and the same picture all the way.
pub mod still;
pub mod store;
pub mod text;
pub mod time;
pub mod top;
pub mod ui;
pub mod wifi;
pub mod voice_hold;

pub use canvas::{mix, rgb, Canvas, Color, Rect};
pub use compositor::Compositor;
pub use device::{events, enable_multitouch, fields, HAND_NOTICE, home, log, sys, A_HAND, A_HAND_LINES, TOUCH_THE_PHONE, Event, Events, Pinch, PinchEvent, Screen, H, MT_DOWN, MT_MOVE, MT_UP, W};
pub use device::{api_level, MIN_API_LEVEL};
pub use haptic::haptic;
pub use text::{Face, Fonts};

/// The shared look of the open apps: dark paper and cream ink (see paper.rs).
pub mod colors {
    use super::{paper, Color};
    pub const BACKGROUND: Color = paper::PAPER;
    pub const PANEL: Color = paper::PAPER_RAISED;
    pub const INK: Color = paper::CREAM;
    pub const MUTED: Color = paper::MUTED;
    pub const ACCENT: Color = paper::VIOLET;
}

pub use time::CITIES;

/// Where every app draws its "‹ Home" button (below the 72 px notch bar).
pub const HOME_BOX: Rect = Rect::new(28, 84, 188, 142);

/// A raised button with a centred label.
pub fn button(c: &mut Canvas, face: &Face, r: Rect, label: &str, bg: Color, ink: Color) {
    paper::slab(c, r, 22.0f32.min(r.height() as f32 / 2.0), bg);
    let base = r.y0 + (r.height() + face.ascent() - face.descent()) / 2;
    face.centered(c, label, r.x0, r.x1, base, ink);
}

/// The "‹ Home" button and a title.
pub fn header(c: &mut Canvas, fonts: &Fonts, title: &str) {
    button(c, &fonts.medium(24.0), HOME_BOX, "‹ Home", colors::PANEL, colors::INK);
    fonts.regular(48.0).draw(c, title, 40, 214, colors::INK);
}

#[cfg(any(feature = "python-https", test))]
mod python_font;
#[cfg(feature = "python-https")]
mod python_https;

/// App-bound wrapping under the authenticated OS storage key.
pub mod credential_vault;
pub mod secret;

#[cfg(feature = "store-index")]
pub mod store_index;
