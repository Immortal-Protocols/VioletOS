//! What is built for one, in the talk (862 of the canvas): one line. Her ring, what she does now with the light in it, how far it is, and an arrow: a touch opens it to the steps, and closes it again.
//!
//! (28 December, the owner, of four ways to show a plan that is worked off: the one line that opens, with "the loading icon of the ring here instead", more room, and no "pixel shift and stagger delay".)
//!
//! The steps are those of the plan one said yes to, as far as the Mac says which of them are finished (`Job::done`); where nobody says that, they are what was done so far. A mark says how each stands: a check,
//! a dot in a circle for the one she is at, a circle for what comes.
//!
//! **It opens as one thing.** The line stays where it is. All steps stand in their places from the first moment on; the room under the line gets larger on one spring, what is in it is uncovered by that, and gets
//! its light as one. Nothing in it moves, and nothing comes after something else.
use super::items::{LEFT, RING, RING_X};
use super::pen::{said, small};
use super::*;
use fp::spring::Motion as Spring;

/// The line's height, and where its words begin: 12 beside her ring. What stands at its end ends where every line of hers does.
pub const LINE: f32 = 48.;
const WORDS: f32 = 58.;
const END: f32 = 360. - LEFT;
/// A step is so high with what is between it and the next, the first so far under the line, and so much is left under the last.
const STEP: f32 = 36.;
const FIRST: f32 = 6.;
const LAST: f32 = 6.;
/// Its mark, in the middle under her ring; how thick its line is; and how long a check draws itself (s).
const MARK: f32 = 18.;
const THICK: f32 = 1.7;
const DRAWS: f32 = 0.32;
const OPENS: tokens::Spring = fp::spring::spring(0.38, 1.);
/// At most so many of them.
const MOST: usize = 7;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stands {
    Done,
    Now,
    Next,
}
pub type Steps = Vec<(String, Stands)>;

/// The steps of a plan, `done` of them finished.
pub fn of_plan(plan: &crate::chat::Plan, done: usize) -> Steps {
    super::items::steps(&plan.text).enumerate().map(|(n, words)| (words, if n < done { Stands::Done } else if n == done { Stands::Now } else { Stands::Next })).collect()
}
/// What was done so far, one line for the same thing done again.
fn of_work(all: &crate::work::Steps) -> Steps {
    let mut steps: Steps = Vec::new();
    for (words, done) in all.said() {
        steps.pop_if(|s| s.0 == words);
        steps.push((words.to_string(), if done { Stands::Done } else { Stands::Now }));
    }
    let over = steps.len().saturating_sub(MOST - 2);
    steps.drain(..over);
    steps
}
/// The plan build `id` was asked for with, if the Mac says how much of it is finished.
fn planned(a: &Agent, id: u64) -> Option<Steps> {
    let done = a.builds.job(id)?.done?;
    let plan = a.chat.plan.as_ref().filter(|p| p.id == id)?;
    Some(of_plan(plan, done)).filter(|s| s.len() > 1)
}

/// The line of a build that goes on.
pub fn line<'a>(a: &'a Agent, id: u64, words: String) -> super::items::Item<'a> {
    let job = a.builds.job(id);
    let (steps, count) = match (planned(a, id), job) {
        (Some(steps), _) => {
            let at = steps.iter().filter(|s| s.1 == Stands::Done).count();
            let count = format!("{} of {}", (at + 1).min(steps.len()), steps.len());
            (steps, count)
        }
        (None, Some(job)) => (of_work(&job.steps), String::new()),
        (None, None) => (of_work(&a.making), String::new()),
    };
    super::items::Item::Works { id, words, steps, count }
}

/// How far each of them is open.
#[derive(Default)]
pub struct Works {
    id: u64,
    open: bool,
    k: Option<Spring>,
    at: Option<Instant>,
    /// Those that were finished while somebody looked on, and since when.
    ticks: Vec<(String, Instant)>,
    known: Vec<String>,
}
impl Works {
    /// One picture further: how much of the steps is open (0 to 1).
    fn step(&mut self, id: u64, steps: &Steps, now: Instant, settled: bool) -> f32 {
        let done = || steps.iter().filter(|s| s.1 == Stands::Done).map(|s| s.0.clone()).collect::<Vec<_>>();
        if self.id != id {
            *self = Works { id, known: done(), ..Works::default() };
        }
        for words in done() {
            if !self.known.contains(&words) {
                if settled {
                    self.ticks.push((words.clone(), now));
                }
                self.known.push(words);
            }
        }
        self.ticks.retain(|t| now.saturating_duration_since(t.1).as_secs_f32() < DRAWS);
        let to = f32::from(u8::from(self.open && !steps.is_empty()));
        let k = self.k.get_or_insert(Spring::at(to));
        k.target = to;
        if !settled {
            k.set(to);
        } else if let Some(was) = self.at {
            k.step(now.saturating_duration_since(was).as_secs_f32().min(0.05), &OPENS, 0.002);
        }
        self.at = (k.value != k.target).then_some(now);
        k.value.clamp(0., 1.)
    }
    pub fn moves(&self) -> bool {
        self.at.is_some()
    }
    /// It was touched.
    pub fn turns(&mut self, now: Instant) {
        self.open = !self.open;
        self.at = Some(now);
    }
    #[cfg(test)]
    pub fn open(&self) -> bool {
        self.open
    }
}

/// How high it is, `steps` under it as far as they are open.
pub fn high(p: &Pen, id: u64, steps: &Steps) -> f32 {
    let v = p.view;
    let settled = v.settled.get() && !motion::reduced();
    let k = if p.whole { v.works.borrow_mut().step(id, steps, p.now, settled) } else { v.works.borrow().k.as_ref().map_or(0., |k| k.value.clamp(0., 1.)) };
    LINE + k * room(steps.len())
}
fn room(n: usize) -> f32 {
    if n == 0 { 0. } else { FIRST + STEP * n as f32 - (STEP - said().line) + LAST }
}

/// It, its top at `y`.
pub fn draw(p: &mut Pen, y: f32, id: u64, words: &str, steps: &Steps, count: &str, here: bool) {
    let v = p.view;
    let k = v.works.borrow().k.as_ref().map_or(0., |k| k.value.clamp(0., 1.));
    let hit = Hit::Works(id);
    let tone = if steps.is_empty() { 0. } else { p.tone(&hit, (LEFT, y, 360. - 2. * LEFT, LINE)) };
    if here {
        super::ring(p, Spot::Line, RING_X, y + (LINE - RING) / 2., RING, fp::ring::Mode::Load, 0.);
    }
    let mut end = END;
    if !steps.is_empty() {
        arrow(p, END - 5., y + LINE / 2., k, violet::mix(SOFT, WHITE, tone) | 0xff00_0000);
        end -= 10. + 10.;
    }
    if !count.is_empty() {
        end -= p.end(small(), count, end, y + (LINE - 20.) / 2., SOFT) + 12.;
    }
    super::grows::doing_in(p, words, WORDS, y + (LINE - said().line) / 2., end - WORDS);
    if k > 0.002 {
        let open = k * room(steps.len());
        let ticks = v.works.borrow().ticks.clone();
        // (they stand where they will be; what is not open yet covers them)
        p.within((0., y + LINE, 360., open), |p| {
            p.faded(((k - 0.2) / 0.6).clamp(0., 1.), |p| {
                for (n, (words, is)) in steps.iter().enumerate() {
                    let y = y + LINE + FIRST + STEP * n as f32;
                    let drawn = match is {
                        Stands::Done => ticks.iter().find(|t| t.0 == *words).map_or(1., |t| (p.now.saturating_duration_since(t.1).as_secs_f32() / DRAWS).min(1.)),
                        _ => 0.,
                    };
                    if drawn > 0. && drawn < 1. {
                        p.lives(0., y - 6., 360., STEP, 0);
                    }
                    mark(p, RING_X + (RING - MARK) / 2., y + (said().line - MARK) / 2., drawn, *is == Stands::Now);
                    let ink = violet::mix(INK, SOFT, drawn) | 0xff00_0000;
                    let words = p.f.fit(said(), words, END - WORDS);
                    p.text(said(), &words, WORDS, y, ink);
                }
            });
        });
    }
    // (the line opens and closes it; what is open leads to the page of the build)
    if steps.is_empty() {
        p.hit(if id == u64::MAX { Hit::Steps(Did::Now) } else { Hit::Build(id) }, 0., y, 360., LINE);
    } else {
        if k > 0.5 {
            p.hit(if id == u64::MAX { Hit::Steps(Did::Now) } else { Hit::Build(id) }, 0., y + LINE, 360., k * room(steps.len()));
        }
        p.hit(hit, 0., y, 360., LINE);
    }
}

/// The arrow at its end, its middle at (cx, cy): down, and up once it is open.
fn arrow(p: &mut Pen, cx: f32, cy: f32, k: f32, c: u32) {
    let (s, c, dy) = (fp::SCALE, p.ink(c), 2.5 * (1. - 2. * k));
    let at = |x: f32, y: f32| ((cx + x) * s, (cy + p.down + y) * s);
    let (l, m, r) = (at(-5., -dy), at(0., dy), at(5., -dy));
    p.cv.line(l.0, l.1, m.0, m.1, THICK * s, c);
    p.cv.line(m.0, m.1, r.0, r.1, THICK * s, c);
}
/// A circle for what comes, with a dot in it where she is, and the check it becomes: that draws itself as the circle goes.
fn mark(p: &mut Pen, x: f32, y: f32, done: f32, here: bool) {
    let (cx, cy, s) = (x + MARK / 2., y + p.down + MARK / 2., fp::SCALE);
    let circle = 1. - (done * 2.).min(1.);
    if circle > 0. {
        p.faded(circle, |p| {
            let (ring, dot) = (p.ink(HINT), p.ink(WHITE));
            p.cv.ring(cx * s, cy * s, 7.2 * s, THICK * s, ring);
            if here {
                p.cv.circle(cx * s, cy * s, 2.6 * s, dot);
            }
        });
    }
    if done <= 0. {
        return;
    }
    let (ink, way) = (p.ink(WHITE), [(4.2, 9.6), (7.6, 12.8), (14., 5.6)]);
    let long: [f32; 2] = std::array::from_fn(|i| (way[i + 1].0 - way[i].0 as f32).hypot(way[i + 1].1 - way[i].1));
    let mut left = done * (long[0] + long[1]);
    for i in 0..2 {
        let k = (left / long[i]).clamp(0., 1.);
        if k > 0. {
            let (a, b) = (way[i], way[i + 1]);
            let at = |q: (f32, f32)| ((x + q.0) * s, (y + p.down + q.1) * s);
            let (a, b) = (at(a), at((a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)));
            p.cv.line(a.0, a.1, b.0, b.1, THICK * s, ink);
        }
        left -= long[i];
    }
}

#[cfg(test)]
mod tests;
