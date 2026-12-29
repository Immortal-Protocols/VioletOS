//! What Violet does on somebody's screen, so that one sees it (408 and 426 to 428 of the canvas). It is quiet, and it is seen where it
//! happens. (Before, water ran down the page, a light went round the glass, and a drop fell from the top onto the key. 25 December, the
//! owner: "I hate that, super bad animation ... it should not move this pill to the button at the bottom".)
//!
//! **She looks.** All of the page gets darker and is as light as before, in one breath, by the shade that lies behind everything that comes over a page (violet::faceplate::afar). Nothing gets out of focus.
//!
//! **She is there.** The same breath as she begins to listen over somebody's page ("whenever you start the agent I really love this 428").
//!
//! **Once each, and not again in that talk** (27 December, the owner: "this soft 'the agent can see your screen' thing should only happen when the agent is starting to listen or see the screen, not all the time again"): once as she
//! begins to listen, once as she looks for the first time. Not with every look, not where one leaves her page while she goes on, not because the page under her is another one. She has to have stopped first (`Talk`).
//!
//! **Out of focus** (whoever has it from the OS Store, `fp.behind` = `focus`): the breath is the one of 428 ("428 is good", the owner on 26 December), softly out of focus and back and a little lighter with it; and the page behind the control
//! center goes out of focus under a grey veil, as an iPhone's does (`veil`). The pages are the system's: here is only said how far out of focus one is (`Fog`), runtime/open/fog.rs lays it.
//!
//! **She touches something.** A soft round mark lies where she touches, as one would lie there under a finger, and fades. As soon as it is
//! there whoever sent it hears "landed", and does what it shows: the key gives in as it does under everybody's finger.
use violet::{
    faceplate::{afar, spring::{bezier, smoothstep}, SCALE},
    Color, Rect,
};

/// The breath begins so long after she looks (seconds); called, she answers sooner.
const AFTER: f64 = 0.36;
const CALLED: f64 = 0.10;
/// Between two of her words there may be nothing for so long, and it is one talk still.
const PAUSE: f64 = 0.6;
/// The breath: in, held, and out; how far out of focus the page gets (of `DEEP`), and how much milk.
const BREATH: [f64; 3] = [0.42, 0.14, 0.90];
const BREATH_DEEP: f32 = 0.80;
const BREATH_MILK: f32 = 36.0;
/// The veil behind the control center (measured on an iPhone, iOS 27: docs/design/os-store/v28.md): at its end white is 101 and black 62, so all of the page is a sixth as strong, on grey. The runtime mixes white into what is out of focus and
/// then takes light from all of it: so much of the one and of the other together are that. It is there by this part of the way, and the page is so far out of focus then (7 points, one standard deviation).
const VEIL: (f32, f32) = (0.847, 0.243);
const VEIL_IN: f32 = 0.80;
const VEIL_DEEP: f32 = 0.85;
/// As far out of focus as it gets.
pub const DEEP: u32 = 1024;
/// The mark: half its width (points), its grey and how much of it there is; it comes, lies and goes.
const HALF: f32 = 27.0;
const GREY: u32 = 0x78;
const MUCH: f32 = 0.34;
const COMES: f64 = 0.11;
const LIES: f64 = 0.12;
const GOES: f64 = 0.30;

/// What the page looks like now, for the system: where the middle of the blur is (device rows; `ALL`: everywhere alike), how far out of
/// focus the page is there (of `DEEP`), and how much milk is in it (of 256).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Fog {
    pub at: i32,
    pub deep: u32,
    pub milk: u32,
}
pub const ALL: i32 = i32::MIN;
impl Fog {
    /// The same, but so much of all there can be at the most (0 to 1): hardly there still at 0, never none of it.
    pub fn at_most(self, much: f32) -> Fog {
        let most = (much.clamp(0.0, 1.0) * DEEP as f32) as u32;
        if self.deep <= most {
            return self;
        }
        // (its milk goes with it)
        Fog { at: self.at, deep: most.max(1), milk: self.milk * most / self.deep }
    }
}

/// The page behind the control center, `much` of the way down (0 to 1), for whoever has it out of focus: what it keeps of its light (of 256), and how far out of focus it is, with the white in it. White is 236 on the way, 200, 110, and 101 in the
/// end; everything is a grey veil before it is dark.
pub fn veil(much: f32) -> (i32, Fog) {
    let s = smoothstep(0.0, VEIL_IN, much);
    let keep = 1.0 - (VEIL.0 - VEIL.1) * s;
    ((256.0 * keep).round() as i32, Fog { at: ALL, deep: ((VEIL_DEEP * DEEP as f32 * s).round() as u32).max(1), milk: (256.0 * VEIL.1 * s / keep).round() as u32 })
}

struct Tap {
    key: String,
    at: (f32, f32),
    began: f64,
    told: bool,
}

/// From the first word of hers until she has stopped: whether the page has been out of focus as she began to hear, and as she looked; and since when no word of hers stands there.
#[derive(Default)]
struct Talk {
    heard: bool,
    looked: bool,
    quiet: Option<f64>,
}

#[derive(Default)]
pub struct See {
    talk: Talk,
    /// When the breath begins.
    runs: Option<f64>,
    /// It is out of focus, and no shade (`fp.behind` = `focus`).
    pub blurs: bool,
    tap: Option<Tap>,
}

impl See {
    /// A word of hers is said: it is a new talk if she had stopped.
    pub fn goes_on(&mut self, now: f64) {
        if self.talk.quiet.take().is_some_and(|since| now - since > PAUSE) {
            self.talk = Talk::default();
        }
    }
    /// None of hers is there any more.
    pub fn stops(&mut self, now: f64) {
        self.talk.quiet.get_or_insert(now);
    }
    /// She hears; `over` somebody's page (on her own there is nothing to say).
    pub fn hears(&mut self, over: bool, now: f64) {
        if !std::mem::replace(&mut self.talk.heard, true) && over {
            self.breathes(now + CALLED);
        }
    }
    pub fn looks(&mut self, now: f64) {
        if !std::mem::replace(&mut self.talk.looked, true) {
            self.breathes(now + AFTER);
        }
    }
    /// It shows what it looks like, once, to somebody who tries it: nobody looks. (In no talk, so she still does it when she comes.)
    pub fn shows(&mut self, now: f64) {
        self.breathes(now + 2.0 * AFTER);
    }
    /// (One that is on its way says it for both.)
    fn breathes(&mut self, at: f64) {
        self.runs.get_or_insert(at);
    }
    pub fn taps(&mut self, key: &str, x: f32, y: f32, now: f64) {
        self.tap = Some(Tap { key: key.into(), at: (x, y), began: now, told: false });
    }
    /// The screen went off. (The talk goes on, if she does.)
    pub fn end(&mut self) {
        (self.runs, self.tap) = (None, None);
    }
    /// Movement is reduced: the word says it, and the page stays as it is.
    pub fn still(&mut self) {
        self.runs = None;
    }
    /// One step. The key of a touch that is there now.
    pub fn step(&mut self, now: f64) -> Option<String> {
        let long = BREATH.iter().sum::<f64>();
        self.runs.take_if(|from| now > *from + long);
        let tap = self.tap.as_mut()?;
        let t = now - tap.began;
        let landed = (t >= COMES && !tap.told).then(|| tap.key.clone());
        tap.told |= landed.is_some();
        if t > COMES + LIES + GOES {
            self.tap = None;
        }
        landed
    }
    pub fn moving(&self, now: f64) -> bool {
        self.tap.is_some() || self.runs.is_some_and(|from| now >= from - AFTER)
    }
    pub fn alive(&self) -> bool {
        self.tap.is_some() || self.runs.is_some()
    }
    /// When the blur begins.
    pub fn due(&self) -> Option<f64> {
        self.runs
    }

    /// How much of the breath there is now, 0 to 1.
    fn breath(&self, now: f64) -> Option<f32> {
        let t = (now - self.runs?).max(0.0) as f32;
        let [comes, stays, goes] = BREATH.map(|s| s as f32);
        Some(bezier([0.4, 0.0, 0.5, 1.0], (t / comes).min(1.0)) * (1.0 - bezier([0.35, 0.0, 0.15, 1.0], ((t - comes - stays) / goes).clamp(0.0, 1.0))))
    }
    /// The blur as it is now. It is said from the first moment on, hardly there still: the system has the page read and made soft by the time it
    /// is seen. `night`: the page is dark.
    pub fn fog(&self, now: f64, night: bool) -> Option<Fog> {
        let k = self.breath(now).filter(|_| self.blurs)?;
        Some(Fog { at: ALL, deep: ((k * BREATH_DEEP * DEEP as f32).round() as u32).max(1), milk: if night { 0 } else { (k * BREATH_MILK).round() as u32 } })
    }
    /// What of its light the page keeps, of 256.
    pub fn keeps(&self, now: f64, night: bool) -> i32 {
        afar::keeps(self.breath(now).filter(|_| !self.blurs).unwrap_or(0.0), night)
    }
    /// The mark: its middle, half its width, how much of it there is.
    fn mark(&self, now: f64) -> Option<(f32, f32, f32, f32)> {
        let tap = self.tap.as_ref()?;
        let t = (now - tap.began) as f32;
        let (comes, goes) = (COMES as f32, (COMES + LIES) as f32);
        let (here, gone) = (smoothstep(0.0, comes, t), smoothstep(goes, goes + GOES as f32, t));
        let seen = here * (1.0 - gone);
        (seen > 0.004).then_some((tap.at.0, tap.at.1, HALF * (0.74 + 0.26 * here + 0.12 * gone), MUCH * seen))
    }
    /// What of the screen the mark takes now, device pixels.
    pub fn takes(&self, now: f64) -> Rect {
        self.mark(now).map_or(Rect::new(0, 0, 0, 0), |(x, y, h, _)| violet::faceplate::bounds(x - h - 1.0, y - h - 1.0, 2.0 * h + 2.0, 2.0 * h + 2.0)).intersect(Rect::new(0, 0, 720, 1600))
    }
    /// Lay it into the picture of the edge (premultiplied), within `r`.
    pub fn draw(&self, out: &mut [Color], r: Rect, now: f64) {
        let Some((cx, cy, h, seen)) = self.mark(now) else { return };
        let b = self.takes(now).intersect(r);
        for y in b.y0..b.y1 {
            for x in b.x0..b.x1 {
                let far = ((x as f32 + 0.5) / SCALE - cx).hypot((y as f32 + 0.5) / SCALE - cy);
                let a = (((h - far) * SCALE + 0.5).clamp(0.0, 1.0) * seen * 255.0 + 0.5) as u32;
                if a == 0 {
                    continue;
                }
                let p = &mut out[y as usize * 720 + x as usize];
                let ch = |k: u32| (GREY * a + (*p >> k & 255) * (255 - a)) / 255;
                *p = (a + (*p >> 24) * (255 - a) / 255) << 24 | ch(16) << 16 | ch(8) << 8 | ch(0);
            }
        }
    }
}

#[cfg(test)]
mod tests;
