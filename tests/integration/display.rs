//! Display as the phone has it: the shipped compositor and trusted system UI
//! (system/compositor: server.rs, trusted.rs, ui.rs, scene.rs, display.rs,
//! blit.rs), unchanged, over a fake board: scanout and the Open Runtime's
//! surface as arrays, the touch controller's state (what Touch would sample),
//! the system font, and the page Display shares with Storage, served by the
//! shipped Storage as Display's (crate::storage `serve_display`, mount.rs
//! `may`). The Open Runtime reaches it the way the phone's does: a call on
//! its Display capability (kernel::ipc, slot SLOT_DISPLAY), badged as the
//! Open Runtime; Runtime's worker blanks the screen with POWER 1.
use crate::kernel::clock;
use crate::protocol::*;
use std::cell::RefCell;
use std::collections::VecDeque;

#[path = "../../system/compositor/blit.rs"]
pub mod blit;
#[path = "../../system/compositor/display.rs"]
pub mod display;
#[path = "../../system/compositor/planes.rs"]
pub mod planes;
#[path = "../../system/compositor/scene.rs"]
pub mod scene;
#[path = "../../system/compositor/trusted.rs"]
pub mod trusted;
#[path = "../../system/compositor/ui.rs"]
pub mod ui;
#[path = "../../system/compositor/server.rs"]
pub mod server;

use display::{Hardware, CLASSIC_W, PIXELS, TAIL_WORDS};
use scene::{Rect, W};

/// runtime/open/sys.rs SLOT_DISPLAY: the Open Runtime's capability to Display.
pub const SLOT_DISPLAY: u32 = 14;

pub struct Board {
    /// Scanout: the frame, then the tail words.
    pub screen: Vec<u32>,
    /// The Open Runtime's surface (sys.rs FRAMEBUFFER on the phone).
    pub surface: Vec<u32>,
    /// Where a finger is on the glass now.
    pub finger: Option<(i32, i32)>,
    /// Touch's interrupt ring (the handset's): reports not yet read.
    pub ring: VecDeque<(i32, i32, bool)>,
    pub ring_live: bool,
    window: Vec<u8>,
}

impl Hardware for Board {
    fn classic_row(&mut self, _client: u32, _y: usize, out: &mut [u32; CLASSIC_W]) {
        out.fill(0);
    }
    fn scanout(&mut self) -> &mut [u32] {
        &mut self.screen
    }
    fn ticks(&mut self) -> u32 {
        (clock::now_ns() / 1000) as u32
    }
    fn ticks_per_ms(&mut self) -> u32 {
        1000
    }
    fn open_rows(&mut self, r: Rect) {
        for y in r.y0..r.y1 {
            let (a, b) = ((y * W + r.x0) as usize, (y * W + r.x1) as usize);
            self.screen[a..b].copy_from_slice(&self.surface[a..b]);
        }
    }
    fn glyph(&self, c: u8) -> Option<[u8; 5]> {
        font().iter().find(|(a, _)| *a == c).map(|(_, g)| *g)
    }
}

impl server::Board for Board {
    fn now_ns(&mut self) -> u64 {
        clock::now_ns()
    }
    fn ring_next(&mut self) -> Option<(i32, i32, bool)> {
        self.ring.pop_front()
    }
    fn ring_live(&mut self) -> bool {
        self.ring_live
    }
    fn sample(&mut self) -> Option<(i32, i32, bool)> {
        Some(match self.finger {
            Some((x, y)) => (x, y, true),
            // QEMU's controller reports a lift at 0, 0.
            None => (0, 0, false),
        })
    }
    fn key_window(&mut self) -> &mut [u8] {
        &mut self.window
    }
    fn key_send(&mut self, len: usize) -> u32 {
        crate::storage::serve_display(&mut self.window, len)
    }
    fn kdf_iterations(&mut self) -> u32 {
        // The phone times kdf::PROBE iterations on its clock; this clock
        // stands still, so the key block's least count.
        1000
    }
}

/// The system font (src/glyphs.h), as the image build reads it.
fn font() -> &'static [(u8, [u8; 5])] {
    use std::sync::OnceLock;
    static FONT: OnceLock<Vec<(u8, [u8; 5])>> = OnceLock::new();
    FONT.get_or_init(|| {
        let h = include_str!("../../src/glyphs.h");
        let start = h.find("alphabet[] = \"").unwrap() + 14;
        let alphabet: Vec<u8> = h[start..].bytes().take_while(|&b| b != b'"').collect();
        let rows: Vec<[u8; 5]> = h
            .split('{')
            .skip(1)
            .filter_map(|part| {
                let nums: Vec<u8> = part.split('}').next()?.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                (nums.len() == 5).then(|| [nums[0], nums[1], nums[2], nums[3], nums[4]])
            })
            .collect();
        alphabet.into_iter().zip(rows).collect()
    })
}

thread_local!(static DISPLAY: RefCell<Option<(server::Display, Board)>> = const { RefCell::new(None) });

/// Display starts with the phone (a boot: nothing of the last one is kept),
/// behind the Open Runtime's capability.
pub fn start() {
    let board = Board { screen: vec![0; PIXELS + TAIL_WORDS], surface: vec![0; PIXELS], finger: None, ring: VecDeque::new(), ring_live: false, window: vec![0; 4096] };
    DISPLAY.with(|d| *d.borrow_mut() = Some((server::Display::new(), board)));
    crate::kernel::ipc::serve(SLOT_DISPLAY, |m| with(|d, b| d.call(b, server::OPEN, m)));
}
pub fn with<R>(f: impl FnOnce(&mut server::Display, &mut Board) -> R) -> R {
    DISPLAY.with(|d| {
        let mut d = d.borrow_mut();
        let (display, board) = d.as_mut().expect("Display runs");
        f(display, board)
    })
}
/// Runtime's worker blanks the screen before it goes off (lanes.rs, lane 8).
pub fn blank() {
    with(|d, b| d.call(b, server::RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)));
}
/// What the panel shows at (x, y).
pub fn pixel(x: usize, y: usize) -> u32 {
    with(|_, b| b.screen[y * W as usize + x])
}
