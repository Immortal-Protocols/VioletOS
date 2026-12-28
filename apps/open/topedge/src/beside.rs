//! The volume where its keys are (791 of the canvas, "is good", the owner, 28 December 2026): as one of them goes down a black body comes out of the glass's right edge beside them, in it an upright white line, louder upwards, and
//! the speaker under that. It goes back into the edge a moment after the key was let go of. What stands at the camera stays there. (Until then it came down out of the camera in a card, 790: that is had from the OS Store now,
//! `fp.volume` = `card`; card.rs.)
//!
//! **The line is the one of the control center stood upright** (slider.rs, `LINE`): it runs on evenly under a key that is held, gets thicker, passes its place as that is let go of and comes back, and gives at its ends; and the body
//! gives with it, in the same direction. It is drawn lying, as it is everywhere, and laid down turned: so there is one line and not two. A finger can take it, too.
//!
//! Its shape is the liquid of the branches (violet::faceplate::branch), as at the thumb; `lay` puts one of those with what stands in it into the edge's picture.
use crate::{draw::BLACK, signs};
use violet::{
    faceplate::{
        branch::{Cover, Liquid, Part, Side, CELL},
        dark, focus,
        slider::{self, Slider},
        spring::{spring, Motion},
        tokens::Spring,
        SCALE,
    },
    Canvas, Color, Rect,
};

/// How long the line is, where its upper end stands and its middle (points), and how high the sign's middle stands under its lower end.
pub const LONG: f32 = 132.0;
const TOP: f32 = 142.0;
const MIDDLE: f32 = 333.0;
const SIGN_UNDER: f32 = 12.0;
const SIGN: f32 = 24.0;
/// The body: how far it comes out of the edge, how high it is, and as high as what it comes from; its middle; its corner, and how softly it runs into the edge at the most.
const DEEP: f32 = 54.0;
const HIGH: (f32, f32) = (70.0, LONG + 76.0);
const MID: f32 = TOP + 0.5 * (LONG + 36.0);
const ROUND: f32 = 33.0;
const RUNS: f32 = 30.0;
/// It gives by this share of what the line does at an end, and moves that way.
const GIVES: f32 = 0.3;
/// It comes out and gets as high as it is; it goes back (aimed past the edge, so that nothing of it creeps along there).
const COMES: [Spring; 2] = [spring(0.32, 0.92), spring(0.34, 0.92)];
const GOES: [Spring; 2] = [spring(0.40, 1.0), spring(0.46, 1.0)];
const PAST: f32 = 6.0;
/// What stands in it gets clear once there is room for it, from so far out of focus (points), and goes sooner than the black.
const CLEARS: Spring = spring(0.20, 1.0);
const LEAVES: Spring = spring(0.14, 1.0);
const ROOM_FOR_IT: f32 = HIGH.1 - 50.0;
const OUT_OF_FOCUS: f32 = 6.0;
/// The picture of what stands in it: where it begins and how large it is (points).
const AT: (f32, f32) = (302.0, 116.0);
const SIZE: (f32, f32) = (58.0, 200.0);

pub struct Beside {
    deep: Motion,
    high: Motion,
    clear: Motion,
    comes: bool,
    /// It moved in the last step.
    moved: bool,
    /// When it goes. (None: a key is down, or a finger is on it.)
    pub until: Option<f64>,
}
impl Default for Beside {
    fn default() -> Self {
        Beside { deep: Motion::at(0.0), high: Motion::at(HIGH.0), clear: Motion::at(0.0), comes: false, moved: false, until: None }
    }
}

impl Beside {
    /// It is there, or comes.
    pub fn there(&self) -> bool {
        self.comes
    }
    /// Something of it is on the glass.
    pub fn is(&self) -> bool {
        self.comes || self.deep.value > 0.0
    }
    pub fn moving(&self) -> bool {
        self.deep.moving() || self.high.moving() || self.clear.moving()
    }
    /// It is another picture than one frame ago: on its way, or just come to rest.
    pub fn changed(&self) -> bool {
        self.moved || self.moving()
    }
    pub fn come(&mut self, still: bool) {
        self.comes = true;
        if still {
            (self.deep.set(DEEP), self.high.set(HIGH.1), self.clear.set(1.0));
        }
    }
    pub fn go(&mut self, still: bool) {
        (self.comes, self.until) = (false, None);
        if still {
            *self = Beside::default();
        }
    }
    pub fn step(&mut self, dt: f32) {
        if !self.is() {
            return;
        }
        let ([deep, high], clear) = if self.comes { (COMES, CLEARS) } else { (GOES, LEAVES) };
        self.deep.aim(if self.comes { DEEP } else { -PAST });
        self.high.aim(if self.comes { HIGH.1 } else { HIGH.0 });
        self.clear.aim(if self.comes && self.high.value > ROOM_FOR_IT { 1.0 } else if self.comes { self.clear.value } else { 0.0 });
        self.moved = self.moving();
        self.deep.step(dt, &deep, 0.02);
        self.high.step(dt, &high, 0.02);
        self.clear.step(dt, &clear, 0.003);
        if !self.comes && self.deep.value <= 0.0 {
            *self = Beside::default();
        }
    }

    /// How far along the line, from its quiet end on, a finger is that is so far down.
    pub fn along(y: f32) -> f32 {
        TOP + LONG - y
    }
    /// Where a finger is its own (device pixels).
    pub fn grip(&self) -> [i32; 4] {
        if !self.comes {
            return [0; 4];
        }
        [360.0 - DEEP - 10.0, MID - 0.5 * HIGH.1 - 6.0, 360.0, MID + 0.5 * HIGH.1 + 6.0].map(|v| (v * SCALE) as i32)
    }

    /// How far out it is, how high and where its middle is, with what it gives.
    fn body(&self, s: &Slider) -> (f32, f32, f32) {
        // (to a key all of it gives, to a finger only the line)
        let a = GIVES * s.gives_to_a_key();
        let up = if s.beside()[0] < 0.0 { 1.0 } else { -1.0 };
        (self.deep.value + 0.6 * a, self.high.value + 1.6 * a, MID + 0.8 * a * up)
    }
    fn liquid(&self, s: &Slider) -> Liquid {
        let (deep, high, mid) = self.body(s);
        let k = RUNS.min(1.6 * deep).max(0.0);
        // (its middle lies beyond the edge: its corners there are never seen)
        let mut l = Liquid::new(Part::pill_bent(360.0 + 30.0 - 0.5 * deep, mid, deep + 60.0, high, ROUND.min(0.5 * high).min(0.5 * deep + 30.0), 2.64), 120.0);
        l.add(Part::edge(Side::Right, |_| 0.0).runs(k, k));
        l
    }
    /// What of the glass it takes now (device pixels).
    pub fn takes(&self, s: &Slider) -> Rect {
        if self.deep.value <= 0.0 {
            return Rect::new(0, 0, 0, 0);
        }
        let (deep, high, mid) = self.body(s);
        let far = 0.5 * high + RUNS;
        violet::faceplate::bounds(360.0 - deep - 3.0, mid - far, deep + 3.0, 2.0 * far).intersect(Rect::new(0, 0, 720, 1600))
    }

    /// The picture `draw` draws into.
    pub fn picture() -> Canvas {
        Canvas::new((SIZE.0 * SCALE) as usize, (SIZE.1 * SCALE) as usize)
    }
    /// What stands in it: the line and the speaker, crossed out by as much as it is `silent`.
    pub fn draw(&self, cv: &mut Canvas, f: &violet::faceplate::Typography, s: &Slider, silent: f32) {
        let (all, much) = (cv.bounds(), self.clear.value.clamp(0.0, 1.0));
        cv.fill(all, BLACK);
        if much < 0.004 {
            return;
        }
        // the line, lying: from its quiet end on, with room at both for what it gives
        const FREE: f32 = 14.0;
        let mut lies = Canvas::new(((LONG + 2.0 * FREE) * SCALE) as usize, (24.0 * SCALE) as usize);
        lies.fill(lies.bounds(), BLACK);
        let mut line = s.clone();
        line.stands(slider::LINE, LONG);
        let tones = slider::Tones { empty: dark::KEY, full: dark::WHITE, ink: dark::WHITE, soft: dark::WHITE, on: BLACK, grip: dark::WHITE };
        line.draw(&mut lies, f, FREE, 12.0 - 0.5 * slider::LINE.h, &tones, slider::Head::Nothing, "");
        let below = -line.beside()[0];
        focus::soft(cv, all, if much > 0.985 { 0.0 } else { OUT_OF_FOCUS * (1.0 - much) }, much, dark::WHITE, |own, dx, dy| {
            let d = |v: f32| (v * SCALE).round() as i32;
            let (left, foot) = (d(MIDDLE - AT.0 - 12.0) + dx, d(TOP + LONG + FREE - AT.1) + dy);
            for (v, row) in lies.px.chunks_exact(lies.w).enumerate() {
                for (u, c) in row.iter().enumerate().filter(|(_, c)| **c != BLACK) {
                    let (x, y) = (left + v as i32, foot - 1 - u as i32);
                    if x >= 0 && y >= 0 && (x as usize) < own.w && (y as usize) < own.h {
                        own.px[y as usize * own.w + x as usize] = *c;
                    }
                }
            }
            let (x, y) = (MIDDLE - AT.0 - 0.5 * SIGN, TOP + LONG + SIGN_UNDER - 0.5 * SIGN - AT.1 + below);
            signs::draw(own, "mute", x + dx as f32 / SCALE, y + dy as f32 / SCALE, SIGN, 1.8, dark::WORDS, silent);
        });
    }
    /// It lies over whatever is in the edge's picture, within `r`. `line`: how light a fine line along its edge is, over a dark page.
    pub fn lay(&self, cv: &Canvas, s: &Slider, out: &mut [Color], r: Rect, line: f32) {
        let r = r.intersect(self.takes(s));
        if !r.is_empty() {
            lay(&mut self.liquid(s), cv, ((AT.0 * SCALE) as i32, (AT.1 * SCALE) as i32), out, r, line);
        }
    }
}

/// A body of liquid with a picture in it, whose left upper corner is at `from` (device pixels; beside the picture it is black), over whatever is in the edge's picture (premultiplied), within `r`. `line`: how light a fine line
/// along its edge is, over a dark page.
pub fn lay(l: &mut Liquid, cv: &Canvas, from: (i32, i32), out: &mut [Color], r: Rect, line: f32) {
    let on = Rect::new(from.0, from.1, from.0 + cv.w as i32, from.1 + cv.h as i32);
    let part = |c: Color, a: u32| {
        let rb = ((c & 0x00ff_00ff) * a + 0x0080_0080 >> 8) & 0x00ff_00ff;
        let g = ((c & 0x0000_ff00) * a + 0x8000 >> 8) & 0x0000_ff00;
        a << 24 | rb | g
    };
    let over = |d: &mut Color, s: Color| {
        let a = 255 - (s >> 24);
        if a == 0 {
            *d = s;
        } else if *d >> 24 != 0 {
            *d = s + part(*d | 0xff00_0000, (*d >> 24) * a / 255);
        } else {
            *d = s;
        }
    };
    // (deep in the black, which is most of it: as it is in the picture, as many cells beside each other at once as there are)
    let deep = |out: &mut [Color], [y, x0, x1]: [i32; 3]| {
        let (a, b) = (x0.max(r.x0), x1.min(r.x1));
        for py in y.max(r.y0)..(y + CELL).min(r.y1) {
            let to = &mut out[py as usize * 720..][a as usize..b as usize];
            let (p, q) = if (on.y0..on.y1).contains(&py) { (a.max(on.x0), b.min(on.x1)) } else { (b, b) };
            if p >= q {
                to.fill(BLACK);
                continue;
            }
            to[..(p - a) as usize].fill(BLACK);
            to[(q - a) as usize..].fill(BLACK);
            let row = (py - on.y0) as usize * cv.w;
            to[(p - a) as usize..(q - a) as usize].copy_from_slice(&cv.px[row + (p - on.x0) as usize..row + (q - on.x0) as usize]);
        }
    };
    let mut run = |l: &Liquid, own: Option<Color>| {
        let mut row: Option<[i32; 3]> = None;
        l.cells(r, |x, y, cover| {
            if let (Cover::All, None) = (&cover, own) {
                match &mut row {
                    Some([at, _, x1]) if *at == y && *x1 == x => *x1 += CELL,
                    _ => row.replace([y, x, x + CELL]).into_iter().for_each(|full| deep(out, full)),
                }
                return;
            }
            for j in 0..CELL {
                let py = y + j;
                if py < r.y0 || py >= r.y1 {
                    continue;
                }
                for i in 0..CELL {
                    let px = x + i;
                    if px < r.x0 || px >= r.x1 {
                        continue;
                    }
                    let a = match &cover {
                        Cover::All => 255,
                        Cover::Some(mask) => u32::from(mask[(j * CELL + i) as usize]),
                    };
                    if a == 0 {
                        continue;
                    }
                    let within = px >= on.x0 && px < on.x1 && py >= on.y0 && py < on.y1;
                    let c = own.unwrap_or_else(|| if within { cv.px[(py - on.y0) as usize * cv.w + (px - on.x0) as usize] } else { BLACK });
                    over(&mut out[py as usize * 720 + px as usize], part(c, a));
                }
            }
        });
        row.into_iter().for_each(|full| deep(out, full));
    };
    if line > 0.0 {
        let grey = (line * 255.0) as u32;
        l.grown = 0.5;
        run(l, Some(BLACK | grey << 16 | grey << 8 | grey));
        l.grown = 0.0;
    }
    run(l, None);
}
