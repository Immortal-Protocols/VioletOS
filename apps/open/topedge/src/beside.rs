//! The volume where its keys are (791 of the canvas, "is good", the owner, 28 December 2026): as one of them goes down a black body comes out of the glass's right edge beside them, in it an upright white line, louder upwards, and
//! nothing else ("remove the icon, just have the line there, and have equal top bottom padding for the bar", the owner, 28 December): there is as much black over it and under it as beside it. It goes back into the edge a moment after the key was let go of. What stands at the camera stays there. (Until then it came down out of the camera in a card, 790: that is had from the OS Store now,
//! `fp.volume` = `card`; card.rs.)
//!
//! **Black and line are one thing.** The line stands in the middle of the black with the same room on every side, from the first moment it comes out of the edge: short and a little thick at first, then as long and slim as it is. A key
//! moves only what is white in it, in one soft movement (slider.rs, `PRESS`), and never the black. **At its loudest and at nothing, pulled on, both stretch along the glass**: longer at that end, while the other end stays where it is, and
//! clearly slimmer, the line from 18 under the finger to 10 and the black by the same share; under a finger by 13 points, for a key that is pressed there again by a third of that, for one that is held by 9 to 10; and
//! one that is held draws them along wherever the white is, by 4 points. Let go they spring back, a point past their rest. (28 December, the owner: "when clicking it, it jumps
//! unsmoothly ... on the overshoot, instead of like on the iPhone it overshoots and gets larger, which doesn't make sense: it needs to extend and get slimmer".)
//!
//! The line is the one of the control center stood upright (slider.rs, `LINE`): it is drawn lying, as it is everywhere, and laid down turned, so there is one line and not two. A finger can take it, too.
//!
//! Its shape is the liquid of the branches (violet::faceplate::branch), as at the thumb; `lay` puts one of those with what stands in it into the edge's picture.
use crate::draw::BLACK;
use violet::{
    faceplate::{
        branch::{Cover, Liquid, Part, Side, CELL},
        dark,
        slider::{self, Slider},
        spring::{spring, Motion},
        tokens::Spring,
        SCALE,
    },
    Canvas, Color, Rect,
};

/// How long the line is, where its upper end stands and its middle (points): the body's own.
pub const LONG: f32 = 132.0;
const TOP: f32 = 142.0;
/// The body: how far it comes out of the edge, how high it is, and as high as what it comes from; its middle; its corner, and how softly it runs into the edge at the most.
const DEEP: f32 = 54.0;
/// So much black there is round the line, on every side: what its two sides have.
pub const ROUND_IT: f32 = 0.5 * (DEEP - slider::LINE.h);
const HIGH: (f32, f32) = (118.0, LONG + 2.0 * ROUND_IT);
const MID: f32 = TOP + 0.5 * LONG;
const ROUND: f32 = 33.0;
const RUNS: f32 = 30.0;
/// As long as it is short the line in it is thicker: by this power of how much shorter it is.
const THICKER: f32 = 0.6;
/// It comes out and gets as high as it is; it goes back (aimed past the edge, so that nothing of it creeps along there).
const COMES: [Spring; 2] = [spring(0.32, 0.92), spring(0.34, 0.92)];
const GOES: [Spring; 2] = [spring(0.40, 1.0), spring(0.46, 1.0)];
const PAST: f32 = 6.0;
/// The picture of what stands in it: where it begins and how large it is (points).
const AT: (f32, f32) = (302.0, 116.0);
const SIZE: (f32, f32) = (58.0, 200.0);

pub struct Beside {
    deep: Motion,
    high: Motion,
    comes: bool,
    /// It moved in the last step.
    moved: bool,
    /// When it goes. (None: a key is down, or a finger is on it.)
    pub until: Option<f64>,
}
impl Default for Beside {
    fn default() -> Self {
        Beside { deep: Motion::at(0.0), high: Motion::at(HIGH.0), comes: false, moved: false, until: None }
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
    /// How much of its way out it is.
    pub fn out(&self) -> f32 {
        (self.deep.value / DEEP).clamp(0.0, 1.0)
    }
    pub fn moving(&self) -> bool {
        self.deep.moving() || self.high.moving()
    }
    /// It is another picture than one frame ago: on its way, or just come to rest.
    pub fn changed(&self) -> bool {
        self.moved || self.moving()
    }
    pub fn come(&mut self, still: bool) {
        self.comes = true;
        if still {
            (self.deep.set(DEEP), self.high.set(HIGH.1));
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
        let [deep, high] = if self.comes { COMES } else { GOES };
        self.deep.aim(if self.comes { DEEP } else { -PAST });
        self.high.aim(if self.comes { HIGH.1 } else { HIGH.0 });
        self.moved = self.moving();
        self.deep.step(dt, &deep, 0.02);
        self.high.step(dt, &high, 0.02);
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

    /// How far out it is, how high, and where its middle is: stretched it is longer at the end that is pulled, and as much slimmer as the line in it (`Slider::slim`).
    fn body(&self, s: &Slider) -> (f32, f32, f32) {
        let [down, up] = s.stretch();
        let high = self.high.value + down + up;
        (self.deep.value * s.slim(), high, MID + 0.5 * (down - up))
    }
    /// How far out and how high it is (for a test).
    #[cfg(test)]
    pub fn size(&self, s: &Slider) -> (f32, f32) {
        let (deep, high, _) = self.body(s);
        (deep, high)
    }
    /// The line in it (points): its middle across, how thick it is, and from where to where it goes.
    fn line(&self, s: &Slider) -> (f32, f32, [f32; 2]) {
        let (deep, high, mid) = self.body(s);
        let ([down, up], long) = (s.stretch(), high - 2.0 * ROUND_IT);
        let own = long - down - up;
        // (the line of the control center, whatever that looks like at the moment, is as thick here)
        let thick = (slider::LINE.h * s.slim() + slider::LINE.thicker() * s.thick()) * (LONG / own.max(1.0)).max(1.0).powf(THICKER);
        // (as far from the black's left side as from the glass)
        (360.0 - deep + 0.5 * DEEP * s.slim(), thick, [mid - 0.5 * long, mid + 0.5 * long])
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
    /// What stands in it: the line.
    pub fn draw(&self, cv: &mut Canvas, f: &violet::faceplate::Typography, s: &Slider) {
        cv.fill(cv.bounds(), BLACK);
        if !self.is() {
            return;
        }
        // the line, lying: from its quiet end on, in a picture that lies on whole pixels
        let (across, thick, [top, foot]) = self.line(s);
        let (x0, y1) = (((across - 0.5 * thick) * SCALE).floor() - 1.0, (foot * SCALE).ceil() + 1.0);
        let (wide, high) = ((((foot - top) * SCALE).ceil() + 4.0) as usize, ((thick * SCALE).ceil() + 4.0) as usize);
        let mut lies = Canvas::new(wide, high);
        lies.fill(lies.bounds(), BLACK);
        let tones = slider::Tones { empty: dark::KEY, full: dark::WHITE, ink: dark::WHITE, soft: dark::WHITE, on: BLACK, grip: dark::WHITE };
        s.draw_in(&mut lies, f, [y1 - foot * SCALE, (across - 0.5 * thick) * SCALE - x0, y1 - top * SCALE, (across + 0.5 * thick) * SCALE - x0], &tones);
        let (left, under) = (x0 as i32 - (AT.0 * SCALE) as i32, y1 as i32 - (AT.1 * SCALE) as i32);
        for (v, row) in lies.px.chunks_exact(wide).enumerate() {
            for (u, c) in row.iter().enumerate().filter(|(_, c)| **c != BLACK) {
                let (x, y) = (left + v as i32, under - 1 - u as i32);
                if x >= 0 && y >= 0 && (x as usize) < cv.w && (y as usize) < cv.h {
                    cv.px[y as usize * cv.w + x as usize] = *c;
                }
            }
        }
    }
    /// It lies over whatever is in the edge's picture, within `r`.
    pub fn lay(&self, cv: &Canvas, s: &Slider, out: &mut [Color], r: Rect) {
        let r = r.intersect(self.takes(s));
        if !r.is_empty() {
            lay(&self.liquid(s), cv, ((AT.0 * SCALE) as i32, (AT.1 * SCALE) as i32), out, r);
        }
    }
}

/// A body of liquid with a picture in it, whose left upper corner is at `from` (device pixels; beside the picture it is black), over whatever is in the edge's picture (premultiplied), within `r`.
pub fn lay(l: &Liquid, cv: &Canvas, from: (i32, i32), out: &mut [Color], r: Rect) {
    lay_in(l, cv, from, BLACK, out, r);
}
/// The same, and beside the picture it is `beyond`.
pub fn lay_in(l: &Liquid, cv: &Canvas, from: (i32, i32), beyond: Color, out: &mut [Color], r: Rect) {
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
                to.fill(beyond);
                continue;
            }
            to[..(p - a) as usize].fill(beyond);
            to[(q - a) as usize..].fill(beyond);
            let row = (py - on.y0) as usize * cv.w;
            to[(p - a) as usize..(q - a) as usize].copy_from_slice(&cv.px[row + (p - on.x0) as usize..row + (q - on.x0) as usize]);
        }
    };
    let mut row: Option<[i32; 3]> = None;
    l.cells(r, |x, y, cover| {
        let Cover::Some(mask) = cover else {
            match &mut row {
                Some([at, _, x1]) if *at == y && *x1 == x => *x1 += CELL,
                _ => row.replace([y, x, x + CELL]).into_iter().for_each(|full| deep(out, full)),
            }
            return;
        };
        for j in 0..CELL {
            let py = y + j;
            if py < r.y0 || py >= r.y1 {
                continue;
            }
            for i in 0..CELL {
                let (px, a) = (x + i, u32::from(mask[(j * CELL + i) as usize]));
                if px < r.x0 || px >= r.x1 || a == 0 {
                    continue;
                }
                let within = px >= on.x0 && px < on.x1 && py >= on.y0 && py < on.y1;
                let c = if within { cv.px[(py - on.y0) as usize * cv.w + (px - on.x0) as usize] } else { beyond };
                over(&mut out[py as usize * 720 + px as usize], part(c, a));
            }
        }
    });
    row.into_iter().for_each(|full| deep(out, full));
}
