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

/// Light print where what lies under the band is dark, dark print where it is light: the
/// average of the rows the print stands on.
fn ink_over(p: &mut Pen<impl Hardware>) -> u32 {
    let dest = p.hw.scanout();
    let (mut sum, mut n) = (0u64, 0u64);
    for y in (GAP..GAP + 32).step_by(4) {
        for x in (0..W).step_by(8) {
            let c = dest[(y * W + x) as usize];
            sum += u64::from(((c >> 16) & 255) * 3 + ((c >> 8) & 255) * 6 + (c & 255)) / 10;
            n += 1;
        }
    }
    if sum / n.max(1) < 128 { 0x00f2_f1ec } else { colors::INK_1 }
}

fn glyph_over(p: &mut Pen<impl Hardware>, offset: usize, width: usize, x: u32, y: u32, ink: u32) {
    let dest = p.hw.scanout();
    for row in 0..32 {
        for col in 0..width {
            let a = u32::from(ATLAS[offset + row * width + col]);
            if a == 0 {
                continue;
            }
            let address = (y as usize + row) * W as usize + x as usize + col;
            let under = dest[address];
            let blend = |shift: u32| (((under >> shift) & 255) * (255 - a) + ((ink >> shift) & 255) * a + 127) / 255;
            dest[address] = 0xff00_0000 | (blend(16) << 16) | (blend(8) << 8) | blend(0);
        }
    }
}

/// The band over the app's own pixels (no ground): the time, the charge, the lamps, the voice.
pub fn paint_over(p: &mut Pen<impl Hardware>, status: u32, indicators: u32, voice: &VoiceRender) {
    let ink = ink_over(p);
    if voice.active {
        voice_bars(p, INSET, &voice.out_history, colors::ACCENT);
        if !voice.muted {
            voice_bars(p, W - INSET - 116, &voice.in_history, ink);
        }
    } else if status & (1 << 31) != 0 {
        let minute = (status & 0xffff).min(1439);
        let hour = minute / 60;
        let mut x = INSET;
        let mut digit = |p: &mut Pen<_>, index: u32| {
            glyph_over(p, index as usize * 640, 20, x, GAP, ink);
            x += if index == 10 { 7 } else { 16 };
        };
        if hour >= 10 {
            digit(p, hour / 10);
        }
        digit(p, hour % 10);
        digit(p, 10);
        digit(p, (minute % 60) / 10);
        digit(p, minute % 10);
        if status & (1 << 16) != 0 {
            glyph_over(p, 11 * 640, 32, W - INSET - ICON * 2 - GAP, GAP, ink);
        }
        if status & (1 << 17) != 0 {
            glyph_over(p, 11 * 640 + 32 * 32, 32, W - INSET - ICON, GAP, ink);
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
const WORDS_AT: usize = 11 * 640 + 2 * 32 * 32;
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

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = (t.clamp(0.0, 1.0) * 256.0) as u32;
    let ch = |s: u32| ((((a >> s) & 255) * (256 - t) + ((b >> s) & 255) * t) >> 8) << s;
    0xff00_0000 | ch(16) | ch(8) | ch(0)
}

/// Lay `color` over the pixel at (x, y) by `alpha`, inside the band.
fn over(p: &mut Pen<impl Hardware>, x: i32, y: i32, color: u32, alpha: f32) {
    if x < 0 || y < 0 || x >= W as i32 || y >= BAND_H as i32 || alpha <= 0.0 {
        return;
    }
    let dest = p.hw.scanout();
    let at = y as usize * W as usize + x as usize;
    dest[at] = if alpha >= 1.0 { 0xff00_0000 | color } else { mix(dest[at], color, alpha) };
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
        rest: f32,
        lit: f32,
    }
    const TWO: Rows = Rows { n: 2, pitch: 5.0, first: 4.0, gap: 4.5, rest: 0.6, lit: 1.15 };
    const THREE: Rows = Rows { n: 3, pitch: 4.2, first: 3.2, gap: 3.5, rest: 0.5, lit: 0.95 };
    // interactions::edge_listening (round 27): while it only listens the outer row alone is
    // lit (BRIGHT over REACH of its length, breathing); the rows further in are only marked,
    // and every row's dots are INNER the size of the row outside it; your side the same way in
    // the print of what lies under (ink-1), its outer row lit at YOU_BRIGHT
    const BRIGHT: f32 = 0.94;
    const REACH: f32 = 0.8;
    const INNER: f32 = 0.8;
    const MARKED: [f32; 3] = [0.56, 0.22, 0.14];
    const YOU_BRIGHT: f32 = 0.72;
    const YOU_MARKED: [f32; 3] = [0.5, 0.2, 0.12];
    const SOFT: f32 = 0.3;
    const BREATH: f32 = 0.045;
    const PERIOD: f32 = 5.03;
    const MEMORY: usize = 256;
    const RATE: f32 = 120.0;
    const MAX: usize = 128;

    pub const IDLE: u8 = 0;
    pub const LISTENING: u8 = 1;
    pub const THINKING: u8 = 2;
    pub const SPEAKING: u8 = 3;

    fn smooth(x: f32) -> f32 {
        let t = x.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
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
    /// Display's static memory, not on its stack: Display runs on two pages of stack, and this
    /// is most of them (it faulted there on the phone, 3 December).
    struct Data {
        dots: [Dot; MAX],
        lit: [[f32; MAX]; 2],
        glow: [[f32; MAX]; 2],
        side: [Memory; 2],
    }

    static mut DATA: Data = Data { dots: [DOT0; MAX], lit: [[0.0; MAX]; 2], glow: [[1.0; MAX]; 2], side: [Memory::new(), Memory::new()] };

    fn data() -> &'static mut Data {
        // (Display is one thread; only the one edge it has touches this)
        unsafe { &mut *core::ptr::addr_of_mut!(DATA) }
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
                    let far = a / if s > 0.0 { TOP } else { SIDE };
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
            self.born = (self.born + dt / 0.45).min(1.0);
            if self.phase == IDLE {
                return;
            }
            let breath = REACH + BREATH * sinf(self.t * core::f32::consts::TAU / PERIOD);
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
                    if row == 0 || (sd == 0 && self.phase == SPEAKING) {
                        let here = if sd == 0 { BRIGHT } else { YOU_BRIGHT } * smooth((breath - far) / SOFT);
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

        /// Each dot: its middle and radius in device px, and how much it shows (0 to 1), the
        /// agent's side first (`left` true).
        pub fn each(&self, mut f: impl FnMut(f32, f32, f32, f32, bool)) {
            if self.phase == IDLE {
                return;
            }
            let show = smooth(self.born);
            let data = data();
            for sd in 0..2 {
                for i in 0..self.n {
                    let dot = data.dots[i];
                    let on = data.lit[sd][i];
                    // rest marks (no powf here): yours (1 − far)^1.2 and ^1.6 as ^1.25 and ^1.5;
                    // the agent's MARKED · (1 − far)^0.9 and ^1.2 as ^0.875 and ^1.25
                    let f1 = (1.0 - dot.far).max(0.0);
                    let marked = if sd == 0 { MARKED } else { YOU_MARKED }[(dot.row as usize).min(2)];
                    let rest = marked * if dot.row == 0 {
                        if f1 > 0.0 { f1 / sqrtf(sqrtf(sqrtf(f1))) } else { 0.0 }
                    } else {
                        f1 * sqrtf(sqrtf(f1))
                    };
                    let alpha = (rest + on * data.glow[sd][i]).min(1.0) * show * dot.end;
                    if alpha < 0.02 {
                        continue;
                    }
                    let x = if sd == 1 { WIDTH - dot.x } else { dot.x };
                    // every row's dots INNER the size of the row outside it, lit or not
                    let size = match dot.row { 0 => 1.0, 1 => INNER, _ => INNER * INNER };
                    let Rows { rest: r0, lit: r1, .. } = self.rows;
                    f(x * SCALE, dot.y * SCALE, (r0 + (r1 - r0) * on) * size * SCALE, alpha, sd == 0);
                }
            }
        }
    }
}

/// The agent's edge over the app's top rows: the accent at the left, the print of what lies
/// under at the right.
pub fn paint_edge(p: &mut Pen<impl Hardware>, e: &edge::Edge) {
    let ink = ink_over(p) & 0x00ff_ffff;
    let accent = colors::ACCENT & 0x00ff_ffff;
    // each dot drawn as it comes (no list of them: Display's stack is two pages)
    e.each(|x, y, r, a, left| disc_rows(p, x, y, r, if left { accent } else { ink }, a, edge::ROWS as i32));
}

/// A dot, cut by the rows the edge owns.
fn disc_rows(p: &mut Pen<impl Hardware>, cx: f32, cy: f32, r: f32, color: u32, alpha: f32, rows: i32) {
    for py in floor(cy - r - 1.0).max(0)..=ceil(cy + r + 1.0).min(rows - 1) {
        for px in floor(cx - r - 1.0).max(0)..=ceil(cx + r + 1.0).min(W as i32 - 1) {
            let (dx, dy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            let cover = (r + 0.5 - super::sqrtf(dx * dx + dy * dy)).clamp(0.0, 1.0);
            if cover > 0.0 {
                let dest = p.hw.scanout();
                let at = py as usize * W as usize + px as usize;
                dest[at] = mix(dest[at], color, cover * alpha);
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
    use super::super::{sqrtf, expf};

    const SCALE: f32 = 2.0;
    const W: f32 = 360.0;
    /// interactions::agent_open::TAU: the agent's screen opens on 1 - e^(-t / 0.12) (round 29).
    const AGENT_OPEN_TAU: f32 = 0.12;
    const H: f32 = 800.0;
    /// The power key on the Moto G Play 2024: logical rows 261 to 334 at the right edge
    /// (measured from Motorola's renders, ±5).
    pub const KEY_Y: f32 = 297.5;
    pub const KEY_LEN: f32 = 72.0;
    /// At rest: how far it stands out of the edge, the corner of its box, its fillet.
    const OUT: f32 = 16.0;
    const CORNER: f32 = 14.0;
    const FILLET: f32 = 12.0;
    /// Its box, most of it beyond the edge.
    const DEPTH: f32 = 50.0;
    /// Pulled this far in (or flicked in), it opens the agent's page.
    pub const COMMIT: f32 = 96.0;
    const FLICK: f32 = 550.0;
    /// The rim of the screen's own corners.
    const SCREEN_CORNER: f32 = 24.0;

    pub const HIDDEN: u8 = 0;
    pub const SHOWN: u8 = 1;
    pub const HELD: u8 = 2;
    pub const LAUNCH: u8 = 3;
    pub const FADE: u8 = 4;

    #[derive(Clone, Copy, Default)]
    struct Spr {
        x: f32,
        v: f32,
        to: f32,
    }

    impl Spr {
        fn at(x: f32) -> Self {
            Spr { x, v: 0.0, to: x }
        }
        fn step(&mut self, dt: f32, response: f32, ratio: f32) -> bool {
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
            let scale = self.to.abs().max(1.0);
            if (self.x - self.to).abs() < 0.002 * scale && self.v.abs() < 0.02 * scale {
                self.x = self.to;
                self.v = 0.0;
            }
            true
        }
        fn moving(&self) -> bool {
            self.x != self.to || self.v != 0.0
        }
    }

    pub struct Droplet {
        pub phase: u8,
        out: Spr,
        len: Spr,
        cy: Spr,
        depth: Spr,
        corner: Spr,
        fillet: Spr,
        swell: Spr,
        alpha: f32,
        pulse: f32,
        /// The finger: where it came down (x), how far in it has pulled, its speed in.
        start: f32,
        pull: f32,
        last: (f32, f32),
        speed: f32,
        t: f32,
        /// The agent's screen opening (round 29, interactions::agent_open): one progress on
        /// the exponential curve, and where each part stood when it set off.
        lp: f32,
        from: [f32; 6],
    }

    impl Droplet {
        pub fn new() -> Self {
            Droplet { phase: HIDDEN, out: Spr::at(0.0), len: Spr::at(KEY_LEN), cy: Spr::at(KEY_Y), depth: Spr::at(DEPTH), corner: Spr::at(CORNER), fillet: Spr::at(FILLET), swell: Spr::at(0.2), alpha: 1.0, pulse: 0.0, start: 0.0, pull: 0.0, last: (0.0, 0.0), speed: 0.0, t: 0.0, lp: 0.0, from: [0.0; 6] }
        }

        /// It comes out of the edge (the agent has come).
        pub fn show(&mut self) {
            if self.phase != HIDDEN {
                return;
            }
            *self = Droplet::new();
            self.phase = SHOWN;
            // it comes as Apple's does (measured from Apple's film of Camera Control): a wide,
            // shallow bulge of the edge that deepens and gathers into its shape, nine tenths
            // there in about 0.17 s; then a little swell past its size and back
            self.len.x = KEY_LEN * 1.7;
            self.swell.x = 1.0;
            self.out.to = OUT;
            self.swell.to = 1.08;
            self.pulse = 0.2;
        }

        /// It goes back into the edge.
        pub fn hide(&mut self) {
            if matches!(self.phase, SHOWN | HELD) {
                // back into the edge, drawing in toward the key's middle as it sinks
                self.phase = HIDDEN;
                self.out.to = 0.0;
                self.len.to = KEY_LEN * 0.6;
            }
        }

        /// A finger lands at (x, y), logical px: true if it takes the droplet.
        pub fn press(&mut self, x: f32, y: f32, t: f32) -> bool {
            if self.phase != SHOWN {
                return false;
            }
            let s = self.swell.x.max(0.5);
            let half = self.len.x * s / 2.0 + 24.0;
            if x < W - (self.out.x * s + 30.0) || (y - self.cy.x).abs() > half {
                return false;
            }
            self.phase = HELD;
            self.start = x;
            self.pull = 0.0;
            self.last = (x, t);
            self.speed = 0.0;
            self.swell.to = 1.15;
            true
        }

        /// The finger moved: the droplet follows it in, one to one, and swells a little as it
        /// is drawn out (Apple's rubber band: ln(1 + d/100) / (1 + ln(1 + d/100))).
        pub fn drag(&mut self, x: f32, t: f32) {
            if self.phase != HELD {
                return;
            }
            self.pull = (self.start - x).max(-OUT);
            let dt = t - self.last.1;
            if dt > 0.004 {
                let v = (self.last.0 - x) / dt;
                self.speed = self.speed * 0.4 + v * 0.6;
                self.last = (x, t);
            }
            let d = self.pull.max(0.0);
            let l = ln1p(d / 100.0);
            self.out.to = OUT + self.pull;
            self.out.x = self.out.to;
            self.out.v = 0.0;
            self.swell.to = 1.15 + 0.2 * l / (1.0 + l);
        }

        /// The finger lifted: true if the agent's page is to open.
        pub fn release(&mut self) -> bool {
            if self.phase != HELD {
                return false;
            }
            if self.pull >= COMMIT || (self.speed >= FLICK && self.pull >= 20.0) {
                self.launch();
                return true;
            }
            self.phase = SHOWN;
            self.out.to = OUT;
            self.out.v = -self.speed.min(2000.0);
            self.swell.to = 1.0;
            false
        }

        /// The droplet becomes the screen (Apple's camera, launched from its button).
        fn launch(&mut self) {
            self.phase = LAUNCH;
            self.out.to = W + 40.0;
            self.depth.to = W + 80.0;
            self.len.to = H + 40.0;
            self.cy.to = H / 2.0;
            self.corner.to = SCREEN_CORNER;
            self.fillet.to = 0.0;
            self.swell.to = 1.0;
            // round 29: two movements on one progress; step() moves every part from here
            self.lp = 0.0;
            self.from = [self.out.x, self.depth.x, self.len.x, self.cy.x, self.corner.x, self.fillet.x];
        }

        /// The agent's page is in front: the black that filled the screen goes.
        pub fn fade(&mut self) {
            if self.phase == LAUNCH {
                self.phase = FADE;
            }
        }

        /// One frame; true while anything moves.
        pub fn step(&mut self, dt: f32) -> bool {
            let dt = dt.clamp(0.0, 0.05);
            self.t += dt;
            if self.pulse > 0.0 {
                self.pulse -= dt;
                if self.pulse <= 0.0 && self.phase == SHOWN {
                    self.swell.to = 1.0;
                }
            }
            let mut moving = false;
            if matches!(self.phase, LAUNCH | FADE) {
                // the agent's screen opens in two movements on one progress p (round 29,
                // interactions::agent_open, os/agent.js place()): p on the exponential curve,
                // tau 0.12; across (how far in from the edge) and the corners follow
                // 1 - (1 - p)^3 and lead, so it is a band across first; down (its length)
                // follows p, so the sheet then pours and slows into its place
                self.lp = 1.0 - (1.0 - self.lp) * expf(-dt / AGENT_OPEN_TAU);
                if self.lp > 0.999 {
                    self.lp = 1.0;
                }
                let (p, q) = (self.lp, 1.0 - (1.0 - self.lp) * (1.0 - self.lp) * (1.0 - self.lp));
                let f = self.from;
                let go = |s: &mut Spr, from: f32, k: f32| {
                    s.x = from + (s.to - from) * k;
                    s.v = 0.0;
                };
                go(&mut self.out, f[0], q);
                go(&mut self.depth, f[1], q);
                go(&mut self.len, f[2], p);
                go(&mut self.cy, f[3], p);
                go(&mut self.corner, f[4], q);
                go(&mut self.fillet, f[5], q);
                moving |= self.lp < 1.0;
            } else {
                moving |= self.out.step(dt, 0.3, 0.7);
                moving |= self.depth.step(dt, 0.3, 0.7);
                moving |= self.len.step(dt, 0.3, 0.7);
                moving |= self.cy.step(dt, 0.3, 0.7);
                moving |= self.corner.step(dt, 0.3, 1.0);
                moving |= self.fillet.step(dt, 0.3, 1.0);
            }
            moving |= self.swell.step(dt, 0.4, 1.0);
            if self.phase == FADE {
                self.alpha = (self.alpha - dt / 0.18).max(0.0);
                if self.alpha <= 0.0 {
                    *self = Droplet::new();
                    return true;
                }
                moving = true;
            }
            moving || self.phase == HELD
        }

        /// Shown at all (or on its way in or out).
        pub fn visible(&self) -> bool {
            self.phase != HIDDEN || self.out.x > 0.3 || self.out.moving()
        }

        /// Filling the screen: Display holds the app's frames back.
        pub fn covers(&self) -> bool {
            matches!(self.phase, LAUNCH | FADE)
        }

        /// The device rows and columns it can reach this frame (x0, y0, x1, y1).
        pub fn bounds(&self) -> (u32, u32, u32, u32) {
            let s = self.swell.x;
            let reach = self.out.x * s + self.fillet.x * 2.0 + 2.0;
            let half = self.len.x * s / 2.0 + self.fillet.x * 2.0 + 2.0;
            let x0 = ((W - reach).max(0.0) * SCALE) as u32;
            let y0 = ((self.cy.x - half).max(0.0) * SCALE) as u32;
            let y1 = ((self.cy.x + half).min(H) * SCALE) as u32;
            (x0, y0, (W * SCALE) as u32, y1.max(y0))
        }

        /// The hit area for a finger, device px (x0, y0, x1, y1), while it can be taken.
        pub fn hit(&self) -> Option<(u32, u32, u32, u32)> {
            if self.phase != SHOWN {
                return None;
            }
            let half = self.len.x / 2.0 + 24.0;
            let x0 = ((W - (self.out.x + 30.0)).max(0.0) * SCALE) as u32;
            Some((x0, ((self.cy.x - half).max(0.0) * SCALE) as u32, (W * SCALE) as u32, ((self.cy.x + half).min(H) * SCALE) as u32))
        }

        /// How much of the device pixel (px, py) the droplet covers, 0 to 1.
        pub fn cover(&self, px: u32, py: u32) -> f32 {
            let (x, y) = ((px as f32 + 0.5) / SCALE, (py as f32 + 0.5) / SCALE);
            let s = self.swell.x;
            let (out, len, depth) = (self.out.x * s, self.len.x * s, self.depth.x.max(self.out.x * s + 4.0));
            let r = self.corner.x.min(len / 2.0).min(depth / 2.0).max(0.0);
            // the box: its middle beyond the edge, `out` of it inside the screen
            let (cx, cy) = (W + depth / 2.0 - out, self.cy.x);
            let (qx, qy) = ((x - cx).abs() - depth / 2.0 + r, (y - cy).abs() - len / 2.0 + r);
            let outside = sqrtf(qx.max(0.0) * qx.max(0.0) + qy.max(0.0) * qy.max(0.0));
            let boxd = outside + qx.max(qy).min(0.0) - r;
            // the half-plane beyond the edge, joined to the box with a fillet of the droplet's
            // radius (a polynomial smooth minimum)
            let edge = W - x;
            let k = self.fillet.x * 2.0;
            let d = if k > 0.01 {
                let h = (k - (boxd - edge).abs()).max(0.0) / k;
                boxd.min(edge) - h * h * k / 4.0
            } else {
                boxd.min(edge)
            };
            // (into device px: a soft rim one pixel wide)
            (0.5 - d * SCALE).clamp(0.0, 1.0) * self.alpha
        }
    }

    /// ln(1 + x) for x ≥ 0 (Display has no logarithm): x / (1 + x/2) refined by Newton on exp.
    fn ln1p(x: f32) -> f32 {
        let mut y = x / (1.0 + x * 0.5);
        for _ in 0..3 {
            let e = expf(y);
            y -= (e - 1.0 - x) / e;
        }
        y
    }
}

/// The droplet over what is under it, inside its bounds: always black.
pub fn paint_droplet(p: &mut Pen<impl Hardware>, d: &droplet::Droplet) {
    let (x0, y0, x1, y1) = d.bounds();
    for py in y0..y1.min(super::H) {
        for px in x0..x1.min(W) {
            let a = d.cover(px, py);
            if a > 0.0 {
                let dest = p.hw.scanout();
                let at = py as usize * W as usize + px as usize;
                dest[at] = if a >= 1.0 { 0xff00_0000 } else { mix(dest[at], 0, a) };
            }
        }
    }
}
