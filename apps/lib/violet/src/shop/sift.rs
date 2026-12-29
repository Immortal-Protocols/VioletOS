//! What stays of a page of phones and what goes, when others are wanted: as one types in a store's search (find.rs), and as that ends. There is one page all the while. A phone that is on it before and after goes to its new place, over the
//! others; one that is not wanted gets paler where it stands, quickly, and one that is new gets clear where it will stand once that has gone. So nothing is ever seen twice, and what was looked at is not lost. (Until 28 December one page went into another
//! by getting clear over it: two rows of phones were seen through each other, a little apart.)
//!
//! Each way starts from where things are, however far they are, so a letter after a letter, or the cross in the middle of it, turns it round and nothing jumps.
use crate::{
    faceplate::{
        self as fp,
        spring::{spring, Motion},
        tokens::Spring,
    },
    shop::page::{El, Page, Put},
};
use std::{
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

/// One goes to its place; one gets paler, or clear, and so much later that is.
pub const GOES: Spring = spring(0.42, 1.0);
const PALE: Spring = spring(0.12, 1.0);
const CLEAR: Spring = spring(0.32, 1.0);
const LATER: Duration = Duration::from_millis(60);
/// By then so little is left of what goes. That is gone with this picture, and what comes begins with as much: so the one gives way to the other, and there is neither a picture with both in one place nor an empty one.
const HINT: f32 = 0.16;
/// So little of one there was as it had begun to come, or was left of one that goes: once something else is wanted it is gone. (Whoever types fast has no more on the way at once than whoever types slowly.)
const HARDLY: f32 = 0.35;
/// One that is new comes up to its place from so far under it (points).
const FROM: f32 = 14.0;

/// One that is on the page, on its way.
struct Comes {
    by: [Motion; 2],
    there: Motion,
    /// It begins to be seen then.
    waits: Option<Instant>,
}
/// One that is not, where it is on the glass.
struct Leaves<H, O> {
    put: Rc<Put<H, O>>,
    y: f32,
    there: Motion,
}
pub struct Sift<H, O> {
    comes: HashMap<String, Comes>,
    leaves: Vec<Leaves<H, O>>,
    /// All that is new and no phone.
    rest: Comes,
}
impl<H, O> Default for Sift<H, O> {
    fn default() -> Self {
        Sift { comes: HashMap::new(), leaves: Vec::new(), rest: Comes::there() }
    }
}
impl Comes {
    fn there() -> Comes {
        Comes { by: [Motion::at(0.0); 2], there: Motion::at(1.0), waits: None }
    }
    fn new(now: Instant) -> Comes {
        let mut by = [Motion::at(0.0), Motion::at(FROM)];
        by[1].aim_at(0.0, now);
        Comes { by, there: Motion::at(0.0), waits: Some(now + LATER) }
    }
    fn moving(&self) -> bool {
        self.waits.is_some() || self.there.moving() || self.by.iter().any(|m| m.moving())
    }
    fn step(&mut self, now: Instant) {
        self.by.iter_mut().for_each(|m| m.advance_evenly(now, &GOES, 30.0));
        if let Some(at) = self.waits.take_if(|at| now >= *at) {
            self.there.set(HINT);
            self.there.aim_at(1.0, at);
        }
        self.there.advance(now, &CLEAR, 0.003);
    }
}

/// What it is called: its picture.
fn name<H, O>(put: &Put<H, O>) -> Option<&String> {
    if let El::Phone { pic, .. } = &put.el { Some(pic) } else { None }
}

impl<H, O> Sift<H, O> {
    /// `was` was on the glass, `off` down, as it is on its way now; from now on it is `new`, `to` down. `foot`: what is under that is not seen.
    pub fn turns(&mut self, was: Page<H, O>, off: f32, new: &Page<H, O>, to: f32, foot: f32, now: Instant) {
        let seen = |y: f32, h: f32| y < foot && y + h > 0.0;
        // where each is that is seen: how it comes, or goes
        let mut here: HashMap<String, ([f32; 2], [f32; 2], Motion)> = HashMap::new();
        let mut old: Vec<Put<H, O>> = Vec::new();
        for put in was.put {
            let Some(name) = name(&put).cloned() else {
                old.push(put);
                continue;
            };
            let still = Comes::there();
            let c = self.comes.get(&name).unwrap_or(&still);
            let at = [put.x + c.by[0].value, put.y - off + c.by[1].value];
            if seen(at[1], put.h) {
                here.insert(name, (at, c.by.map(|m| m.velocity), c.there));
            }
            old.push(put);
        }
        for l in &self.leaves {
            if let Some(name) = name(&l.put) {
                here.entry(name.clone()).or_insert(([l.put.x, l.y], [0.0; 2], l.there));
            }
        }
        let mut comes = HashMap::new();
        for put in &new.put {
            let Some(name) = name(put) else { continue };
            let y = put.y - to;
            // (those under the keyboard or the bar come as the others do: as that goes away all of them are of one light)
            if y >= 800.0 || y + put.h <= 0.0 {
                continue;
            }
            // (one that was seen before goes from there; it may have been on its way out)
            let c = match here.remove(name) {
                Some((at, speed, there)) => {
                    let mut c = Comes { by: [Motion::at(at[0] - put.x), Motion::at(at[1] - y)], there, waits: None };
                    c.by.iter_mut().zip(speed).for_each(|(m, v)| {
                        m.velocity = v;
                        m.aim_at(0.0, now);
                    });
                    c.there.aim_at(1.0, now);
                    c
                }
                None => Comes::new(now),
            };
            comes.insert(name.clone(), c);
        }
        // (what goes on going out, unless it is wanted again)
        self.leaves.retain(|l| l.there.value > HARDLY && name(&l.put).is_none_or(|n| !comes.contains_key(n)));
        let rest = self.rest.there;
        for put in old {
            let y = put.y - off;
            let (x, y, mut there) = match name(&put) {
                Some(n) => match here.get(n).filter(|_| !self.leaves.iter().any(|l| name(&l.put) == Some(n))) {
                    Some((at, _, there)) => (at[0], at[1], *there),
                    None => continue,
                },
                None if seen(y, put.h) && rest.value > 0.0 => (put.x, y, rest),
                None => continue,
            };
            if there.value <= HARDLY {
                continue;
            }
            there.aim_at(0.0, now);
            self.leaves.push(Leaves { put: Rc::new(Put { x, ..put }), y, there });
        }
        self.comes = comes;
        self.rest = Comes { by: [Motion::at(0.0); 2], ..Comes::new(now) };
    }
    /// Everything is where it is going, at once.
    pub fn stands(&mut self) {
        *self = Sift::default();
    }
    pub fn step(&mut self, now: Instant) {
        self.comes.values_mut().for_each(|c| c.step(now));
        self.comes.retain(|_, c| c.moving());
        self.leaves.iter_mut().for_each(|l| l.there.advance(now, &PALE, 0.003));
        self.leaves.retain(|l| l.there.value > HINT);
        self.rest.step(now);
    }
    pub fn moving(&self) -> bool {
        !self.comes.is_empty() || !self.leaves.is_empty() || self.rest.moving()
    }

    /// Those that go, and how much of each is there: under all others.
    pub fn out(&self) -> impl Iterator<Item = (&Put<H, O>, f32, f32)> {
        self.leaves.iter().map(|l| (&*l.put, l.y, l.there.value.clamp(0.0, 1.0)))
    }
    /// How far one that is on the page is from its place, on whole pixels, and how much of it is there.
    pub fn of(&self, put: &Put<H, O>) -> ([f32; 2], f32) {
        let c = match name(put) {
            Some(n) => match self.comes.get(n) {
                Some(c) => c,
                None => return ([0.0; 2], 1.0),
            },
            None => &self.rest,
        };
        (c.by.map(|m| fp::snap(m.value)), c.there.value.clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shop::arrival::Focus;

    type P = Page<u8, ()>;
    /// Phones two across, by their pictures, from `top` on.
    fn page(names: &str, top: f32) -> P {
        let mut page = P::new(800.0, false);
        page.at(8.0, top - 32.0, 100.0, 20.0, El::Sub("New".into()), None);
        for (n, name) in names.split(' ').filter(|n| !n.is_empty()).enumerate() {
            let el = El::Phone { pic: name.into(), sign: String::new(), first: name.into(), second: String::new(), focus: Focus::default() };
            page.at(16.0 + 174.0 * (n % 2) as f32, top + 420.0 * (n / 2) as f32, 154.0, 392.0, el, None);
        }
        page
    }
    /// All that is seen: what, where and how much of it.
    fn all(s: &Sift<u8, ()>, page: &P, off: f32) -> Vec<(String, [f32; 2], f32)> {
        let word = |put: &Put<u8, ()>| name(put).cloned().unwrap_or("word".into());
        let mut all: Vec<_> = s.out().map(|(put, y, there)| (word(put), [put.x, y], there)).collect();
        all.extend(page.put.iter().map(|q| (word(q), q, s.of(q))).map(|(n, q, (by, there))| (n, [q.x + by[0], q.y - off + by[1]], there)));
        all
    }
    fn at(all: &[(String, [f32; 2], f32)], name: &str) -> Option<([f32; 2], f32)> {
        let mut here = all.iter().filter(|a| a.0 == name && a.2 > 0.0 && a.1[1] < 800.0 && a.1[1] > -392.0);
        let one = here.next().map(|a| (a.1, a.2));
        assert!(here.next().is_none(), "{name} is seen twice: {all:?}");
        one
    }

    /// Letter after letter, and back in the middle of it: what fits goes to its place, evenly and never back; what does not gets paler where it is; and in no picture does anything jump or stand there twice.
    #[test]
    fn what_fits_goes_to_its_place_and_the_rest_goes_where_it_stands() {
        let mut s = Sift::default();
        let mut now = Instant::now();
        let mut go = |s: &mut Sift<u8, ()>, p: &P, was: &mut Vec<(String, [f32; 2], f32)>, n: usize| {
            for _ in 0..n {
                now += Duration::from_micros(16_667);
                s.step(now);
                let seen = all(s, p, 0.0);
                for name in ["a", "b", "c", "d", "e", "x"] {
                    if let (Some((from, thin)), Some((to, there))) = (at(was, name), at(&seen, name)) {
                        assert!((from[0] - to[0]).hypot(from[1] - to[1]) < 48.0 && (thin - there).abs() < 0.4, "{name} jumps from {from:?} {thin} to {to:?} {there}");
                    }
                }
                *was = seen;
            }
            now
        };
        let first = page("a b c d e", 112.0);
        let mut was = all(&s, &first, 0.0);
        let mut at_ = go(&mut s, &first, &mut was, 1);
        // "c" fits, and one that was not there
        let two = page("c x", 44.0);
        s.turns(page("a b c d e", 112.0), 0.0, &two, 0.0, 520.0, at_);
        assert!(s.moving() && at(&all(&s, &two, 0.0), "c") == Some(([16.0, 532.0], 1.0)) || at(&all(&s, &two, 0.0), "c").is_none(), "it begins where it is");
        go(&mut s, &two, &mut was, 2);
        let half = all(&s, &two, 0.0);
        assert_eq!((at(&half, "a").unwrap().0, at(&half, "b").unwrap().0), ([16.0, 112.0], [190.0, 112.0]), "those that go stay where they are");
        assert!(at(&half, "a").unwrap().1 < 0.8 && at(&half, "x").is_none());
        // the one gives way to the other: in every picture there is something in each place, and never both
        let mut both = [0; 2];
        for _ in 0..12 {
            go(&mut s, &two, &mut was, 1);
            let now = all(&s, &two, 0.0);
            let (goes, comes) = (at(&now, "b"), at(&now, "x"));
            assert!(goes.is_some() != comes.is_some() && goes.or(comes).unwrap().1 >= HINT, "{goes:?} {comes:?}");
            both[usize::from(comes.is_some())] += 1;
        }
        assert!(both[0] > 0 && both[1] > 6, "{both:?}");
        at_ = go(&mut s, &two, &mut was, 1);
        // the letter is taken back at once: all of it turns round where it is
        s.turns(page("c x", 44.0), 0.0, &first, 0.0, 520.0, at_);
        go(&mut s, &first, &mut was, 90);
        assert!(!s.moving());
        assert_eq!(all(&s, &first, 0.0).iter().map(|a| (a.1[1], a.2)).collect::<Vec<_>>(), first.put.iter().map(|q| (q.y, 1.0)).collect::<Vec<_>>(), "and stands as it stood");
    }

    /// One that was seen before and after goes over there, whichever way that is; from the page's own scroll on.
    #[test]
    fn one_that_stays_goes_from_where_it_was_seen() {
        let (mut s, now) = (Sift::default(), Instant::now());
        let new = page("d b", 44.0);
        // (scrolled by 532: c and d are the first in sight)
        s.turns(page("a b c d", 112.0), 532.0, &new, 0.0, 600.0, now);
        let seen = all(&s, &new, 0.0);
        assert_eq!(at(&seen, "d"), Some(([190.0, 0.0], 1.0)));
        assert_eq!((at(&seen, "c"), at(&seen, "b")), (Some(([16.0, 0.0], 1.0)), None), "b was out of sight: it comes where it will stand");
        s.stands();
        assert_eq!((s.moving(), at(&all(&s, &new, 0.0), "d")), (false, Some(([16.0, 44.0], 1.0))));
    }
}
