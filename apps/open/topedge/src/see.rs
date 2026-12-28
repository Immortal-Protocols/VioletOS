//! What Violet does on somebody's screen, so that one sees it (408 and 426 to 428 of the canvas). It is quiet, and it is seen where it
//! happens. (Before, water ran down the page, a light went round the glass, and a drop fell from the top onto the key. 25 December, the
//! owner: "I hate that, super bad animation ... it should not move this pill to the button at the bottom".)
//!
//! **She looks.** All of the page goes softly out of focus and back, in one breath, and gets a little lighter with it (428: "428 is good", the
//! owner on 26 December, of three ways to compare on the phone; the other two let a blur run over the page, from the top or from below). The
//! pages are the system's: here is only said how far out of focus it is (`Fog`), runtime/open/fog.rs lays it.
//!
//! **She is there.** The same breath as she begins to listen over somebody's page ("whenever you start the agent I really love this 428").
//!
//! **Once each, and not again in that talk** (27 December, the owner: "this soft 'the agent can see your screen' thing should only happen when the agent is starting to listen or see the screen, not all the time again"): once as she
//! begins to listen, once as she looks for the first time. Not with every look, not where one leaves her page while she goes on, not because the page under her is another one. She has to have stopped first (`Talk`).
//!
//! **A shade** (whoever has it from the OS Store, `fp.sees` = `shade`; 406 of the canvas, which was liked, with "a bit more soft blur", before there was 428): at the same moments the page gets a little darker, once, and is as light as before; nothing
//! gets out of focus. That is quicker, and the system has less to do for it.
//!
//! **She touches something.** A soft round mark lies where she touches, as one would lie there under a finger, and fades. As soon as it is
//! there whoever sent it hears "landed", and does what it shows: the key gives in as it does under everybody's finger.
use violet::{
    faceplate::{spring::{bezier, smoothstep}, SCALE},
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
/// The shade: in, held, and out; and what of its light a light page loses, and a dark one, of 256.
const SHADE: [f64; 3] = [0.13, 0.06, 0.62];
const DARKER: [f32; 2] = [28.0, 77.0];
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
    /// It is a shade.
    pub shade: bool,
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
        let long = if self.shade { SHADE } else { BREATH }.iter().sum::<f64>();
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

    /// The blur as it is now. It is said from the first moment on, hardly there still: the system has the page read and made soft by the time it
    /// is seen. `night`: the page is dark.
    pub fn fog(&self, now: f64, night: bool) -> Option<Fog> {
        if self.shade {
            return None;
        }
        let t = (now - self.runs?).max(0.0) as f32;
        let [comes, stays, goes] = BREATH.map(|s| s as f32);
        let k = bezier([0.4, 0.0, 0.5, 1.0], (t / comes).min(1.0)) * (1.0 - bezier([0.35, 0.0, 0.15, 1.0], ((t - comes - stays) / goes).clamp(0.0, 1.0)));
        Some(Fog { at: ALL, deep: ((k * BREATH_DEEP * DEEP as f32).round() as u32).max(1), milk: if night { 0 } else { (k * BREATH_MILK).round() as u32 } })
    }
    /// What of its light the page keeps, of 256.
    pub fn keeps(&self, now: f64, night: bool) -> i32 {
        let Some(from) = self.runs.filter(|_| self.shade) else { return 256 };
        let t = (now - from).max(0.0) as f32;
        let [comes, stays, goes] = SHADE.map(|s| s as f32);
        let k = bezier([0.0, 0.0, 0.58, 1.0], (t / comes).min(1.0)) * (1.0 - bezier([0.3, 0.0, 0.2, 1.0], ((t - comes - stays) / goes).clamp(0.0, 1.0)));
        256 - (k * DARKER[usize::from(night)]).round() as i32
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
mod tests {
    use super::*;

    #[test]
    fn a_touch_is_seen_where_it_is_and_nowhere_else() {
        let mut s = See::default();
        s.taps("send", 320.0, 760.0, 0.0);
        let (mut landed, mut most) = (Vec::new(), 0.0f32);
        for i in 0..60 {
            let now = i as f64 / 60.0;
            if s.step(now).is_some() {
                landed.push(i);
            }
            let Some((x, y, h, seen)) = s.mark(now) else { continue };
            assert_eq!((x, y), (320.0, 760.0), "it moves nowhere");
            assert!((19.0..31.0).contains(&h));
            most = most.max(seen);
            let t = s.takes(now);
            assert!(t.x0 >= 577 && t.y0 >= 1457, "{t:?}");
        }
        assert_eq!(landed, [7], "told once, when it is there");
        assert!((most - MUCH).abs() < 0.01 && !s.alive());
    }

    /// The same as a shade: darker once, and as light as it was; never out of focus. And the next talk is as the look says by then.
    #[test]
    fn or_it_gets_a_shade_darker_once() {
        for night in [false, true] {
            let mut s = See { shade: true, ..See::default() };
            assert_eq!(s.keeps(10.0, night), 256);
            s.goes_on(10.0);
            s.looks(10.0);
            let all: Vec<i32> = (0..=50).map(|i| {
                let now = 10.0 + AFTER + i as f64 / 60.0;
                assert!(s.fog(now, night).is_none());
                s.step(now);
                s.keeps(now, night)
            }).collect();
            let top = all.iter().position(|k| k == all.iter().min().unwrap()).unwrap();
            assert_eq!((all[0], all[top], all[50]), (256, 256 - DARKER[usize::from(night)] as i32, 256), "{all:?}");
            assert!(all[..=top].windows(2).all(|w| w[1] <= w[0]) && all[top..].windows(2).all(|w| w[1] >= w[0]), "once: {all:?}");
            s.looks(11.4);
            assert!(!s.alive(), "and no second time in that talk");
            (s.shade, s.talk) = (false, Talk::default());
            s.looks(20.0);
            assert!(s.fog(20.5, night).is_some() && s.keeps(20.5, night) == 256);
        }
    }

    /// She looks: the page goes out of focus once and back, all of it alike; and however often she looks in that talk there is no second time.
    #[test]
    fn the_page_goes_out_of_focus_in_one_breath() {
        let mut s = See::default();
        s.goes_on(10.0);
        s.looks(10.0);
        assert_eq!(s.fog(10.0, false), Some(Fog { at: ALL, deep: 1, milk: 0 }), "it is said before anything of it is seen");
        assert!(s.moving(10.0) && s.alive());
        let deep: Vec<u32> = (0..88).map(|i| s.fog(10.0 + AFTER + i as f64 / 60.0, false).unwrap().deep).collect();
        let top = deep.iter().position(|d| d == deep.iter().max().unwrap()).unwrap();
        assert!(deep[0] == 1 && deep[87] < 8 && (deep[top] as f32 - BREATH_DEEP * DEEP as f32).abs() < 2.0, "{deep:?}");
        assert!(deep[..=top].windows(2).all(|w| w[1] >= w[0]) && deep[top..].windows(2).all(|w| w[1] <= w[0]), "once out and once back: {deep:?}");
        assert_eq!(s.fog(10.9, true).unwrap().milk, 0, "a dark page has no milk");
        // (it is one breath, whatever else begins meanwhile)
        s.hears(true, 10.4);
        s.looks(10.5);
        s.step(10.0 + AFTER + BREATH.iter().sum::<f64>() + 0.02);
        assert!(!s.alive() && s.fog(12.2, false).is_none(), "she looks on: no second one");
        // a pause between two words is no end of it; once she has stopped it is another talk
        for (stops, again, breathes) in [(20.0, 20.4, false), (30.0, 30.9, true)] {
            s.stops(stops);
            s.goes_on(again);
            s.looks(again);
            assert_eq!(s.alive(), breathes, "{stops}");
        }
    }
}
