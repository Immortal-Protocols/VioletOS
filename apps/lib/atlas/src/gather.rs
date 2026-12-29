//! Gathering (HANDOFF 7.1, round 16): which places of the map stand together as one disc.
//!
//! It is decided on the ground, at steps of nearness, and held: moving the map never changes
//! a disc, and coming closer changes discs at a few clear moments only, when they glide apart
//! or into one another. Ported as written from `paint()` in os/apps/maps.js; nothing here
//! knows where the camera is, only how near it is. Ground measures are metres, screen
//! measures logical pixels.
use std::collections::HashMap;

/// How far apart, in pixels at the scale of a step, two places must be to stand alone.
pub const REACH: f64 = 46.0;
/// A step is held until the view is this far from its middle, in steps (0.5 is its edge).
pub const HOLD: f64 = 0.65;
/// Groups whose middles are nearer than this share of the reach are joined.
pub const JOIN: f64 = 0.96;
/// How many times the groups are gone through to join those that still touch.
pub const PASSES: usize = 3;
/// Every change is animated per place by `1 − exp(−dt / 80 ms)`.
pub const EASE_MS: f64 = 80.0;
/// The longest time one frame may stand for, so a pause does not finish a glide at once.
pub const FRAME_MS: f64 = 64.0;
/// The number of a disc waits while its places are still apart: gone at this spread.
pub const WAIT: f64 = 10.0;

/// How near the camera is, in steps: half an octave of the scale (pixels per metre) to a step.
pub fn nearness(z: f64) -> f64 {
    2.0 * z.log2()
}

/// Step 1. `level = floor(2 · log2(z))`, held until the view is clearly past it: it changes
/// only when `|2 · log2(z) − (level + 0.5)| > 0.65`.
pub fn step(z: f64, held: Option<i32>) -> i32 {
    let at = nearness(z);
    match held {
        Some(level) if (at - (f64::from(level) + 0.5)).abs() <= HOLD => level,
        _ => at.floor() as i32,
    }
}

/// The reach of a step on the ground, in metres: `46 px / 2^(level / 2)`.
pub fn reach(level: i32) -> f64 {
    REACH / 2f64.powf(f64::from(level) / 2.0)
}

/// The scales (pixels per metre) between which a step is held, nearest last.
#[cfg(test)]
pub fn held_between(level: i32) -> (f64, f64) {
    let scale = |at: f64| 2f64.powf(at / 2.0);
    (scale(f64::from(level) + 0.5 - HOLD), scale(f64::from(level) + 0.5 + HOLD))
}

/// A place on the ground: what it is called by, and metres east and north of the map's origin.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub id: String,
    pub x: f64,
    pub y: f64,
}

/// Places that stand together at one step. One place alone is a marker; two or more are a disc.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Its first place: later ones join by how far they are from it.
    first: (f64, f64),
    /// Its middle: the mean of its places on the ground.
    pub x: f64,
    pub y: f64,
    /// The chosen place: it never gathers.
    pub own: bool,
    /// Its places, as indices into the spots that were given.
    pub members: Vec<usize>,
}

impl Group {
    pub fn many(&self) -> bool {
        self.members.len() > 1
    }
    fn centre(&mut self, spots: &[Spot]) {
        let n = self.members.len() as f64;
        self.x = self.members.iter().map(|&i| spots[i].x).sum::<f64>() / n;
        self.y = self.members.iter().map(|&i| spots[i].y).sum::<f64>() / n;
    }
}

/// Step 2. Groups for a step, for every place there is, in an order that does not depend on
/// the view (by identifier): each place joins the first group whose first place is within
/// the reach, else starts one; then groups whose middles are nearer than 0.96 of the reach
/// are joined (up to three passes). The chosen place never gathers.
pub fn groups(spots: &[Spot], chosen: Option<&str>, level: i32) -> Vec<Group> {
    let reach = reach(level);
    let mut order: Vec<usize> = (0..spots.len()).collect();
    order.sort_by(|&a, &b| spots[a].id.cmp(&spots[b].id).then(spots[a].x.total_cmp(&spots[b].x)).then(spots[a].y.total_cmp(&spots[b].y)));
    let mut list: Vec<Group> = Vec::new();
    for i in order {
        let p = &spots[i];
        let own = chosen == Some(p.id.as_str());
        let found = if own {
            None
        } else {
            list.iter().position(|q| !q.own && (q.first.0 - p.x).hypot(q.first.1 - p.y) < reach)
        };
        match found {
            Some(at) => list[at].members.push(i),
            None => list.push(Group { first: (p.x, p.y), x: p.x, y: p.y, own, members: vec![i] }),
        }
    }
    for group in &mut list {
        group.centre(spots);
    }
    // two that would still touch become one, so no disc lies on another
    for _ in 0..PASSES {
        let mut i = 0;
        while i < list.len() {
            let mut j = i + 1;
            while j < list.len() {
                let apart = (list[i].x - list[j].x).hypot(list[i].y - list[j].y);
                if list[i].own || list[j].own || apart >= reach * JOIN {
                    j += 1;
                    continue;
                }
                let taken = list.remove(j);
                list[i].members.extend(taken.members);
                list[i].centre(spots);
            }
            i += 1;
        }
    }
    list
}

/// The groups in use, worked out once per step (and when the layer, the chosen place or the
/// number of places changes), not per frame.
#[derive(Default)]
pub struct Gathering {
    level: Option<i32>,
    key: Option<(i32, usize, Option<String>, usize)>,
    groups: Vec<Group>,
    /// How many times the groups have been worked out.
    pub worked: u32,
}

impl Gathering {
    /// Call every frame with how near the camera is and what is shown. Returns true when
    /// the groups were worked out anew. Where the camera stands is not asked for.
    pub fn decide(&mut self, z: f64, layer: usize, chosen: Option<&str>, spots: &[Spot]) -> bool {
        let level = step(z, self.level);
        self.level = Some(level);
        let key = (level, layer, chosen.map(str::to_string), spots.len());
        if self.key.as_ref() == Some(&key) {
            return false;
        }
        self.groups = groups(spots, chosen, level);
        self.key = Some(key);
        self.worked += 1;
        true
    }
    /// Take the step of where the view will arrive, whatever step is held now.
    pub fn arrive(&mut self) {
        self.level = None;
    }
    /// The places themselves were read anew: the next frame works the groups out again.
    pub fn forget(&mut self) {
        self.key = None;
    }
    #[cfg(test)]
    pub fn level(&self) -> Option<i32> {
        self.level
    }
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }
}

/// How much of a change one frame makes: `1 − exp(−dt / 80 ms)`.
pub fn ease(dt_ms: f64) -> f64 {
    1.0 - (-dt_ms.clamp(0.0, FRAME_MS) / EASE_MS).exp()
}

/// One place on its way: how far it has gone into its disc (0 its own marker, 1 gone) and
/// the point on the ground where that disc is for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    pub gone: f64,
    pub label: crate::transition::Blend<usize>,
    pub x: f64,
    pub y: f64,
}

impl Glide {
    /// A place that is first seen is where it belongs at once.
    pub fn begin(many: bool, x: f64, y: f64) -> Self {
        Self { label: crate::transition::Blend::new(1, false), gone: if many { 1.0 } else { 0.0 }, x, y }
    }
    /// One frame toward the group it belongs to now, whose middle is (x, y). A place that
    /// had no disc takes the disc's point at once and travels there as it fades; one that
    /// comes from another disc keeps that disc's point and glides. Returns true while it
    /// is still on its way. `z` is the scale in pixels per metre.
    pub fn step(&mut self, many: bool, x: f64, y: f64, z: f64, ease: f64) -> bool {
        let mut moving = false;
        if many {
            if self.gone < 0.02 {
                (self.x, self.y) = (x, y);
            } else if (x - self.x).hypot(y - self.y) * z > 0.3 {
                self.x += (x - self.x) * ease;
                self.y += (y - self.y) * ease;
                moving = true;
            } else {
                (self.x, self.y) = (x, y);
            }
        }
        let to = if many { 1.0 } else { 0.0 };
        if (to - self.gone).abs() > 0.004 {
            self.gone += (to - self.gone) * ease;
            moving = true;
        } else {
            self.gone = to;
        }
        moving
    }
}

/// The glides of every place in view, by its index among the spots.
pub type Glides = HashMap<usize, Glide>;

/// A disc as it is drawn this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Disc {
    /// How far its places have gone into it, on average: its opacity.
    pub shown: f64,
    pub radius: f64,
    /// Where each of its places has the disc now (pixels); one circle is drawn at each.
    pub at: Vec<(f64, f64)>,
    /// The middle of those points: where the number stands.
    pub middle: (f64, f64),
    /// How far the farthest of them is from the middle.
    pub apart: f64,
    /// The opacity of the number, of the disc's own: it waits while the places are apart.
    pub number: f64,
}

/// The radius of a disc of `count` places at rest: 18, 21 from ten.
pub fn radius(count: usize) -> f64 {
    if count < 10 { 18.0 } else { 21.0 }
}

/// The size of the number in a disc: 16, 15 from ten.
pub fn figure_size(count: usize) -> f32 {
    if count < 10 { 16.0 } else { 15.0 }
}

/// How a group of two or more is drawn, given where each of its places has its disc on the
/// screen and how far each has gone into it.
pub fn disc(states: &[(f64, (f64, f64))]) -> Disc {
    let n = states.len().max(1) as f64;
    let shown = states.iter().map(|s| s.0).sum::<f64>() / n;
    let at: Vec<(f64, f64)> = states.iter().map(|s| s.1).collect();
    let middle = (at.iter().map(|p| p.0).sum::<f64>() / n, at.iter().map(|p| p.1).sum::<f64>() / n);
    let apart = at.iter().map(|p| (p.0 - middle.0).hypot(p.1 - middle.1)).fold(0.0, f64::max);
    Disc { shown, radius: radius(states.len()) * (0.7 + 0.3 * shown), at, middle, apart, number: (1.0 - apart / WAIT).clamp(0.0, 1.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(id: &str, x: f64, y: f64) -> Spot {
        Spot { id: id.into(), x, y }
    }

    /// The places of the bundled map set, on the ground about the reference's home.
    pub(crate) fn berlin() -> Vec<Spot> {
        use violet::location::Point;
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/maps/berlin.vmap");
        let home = Point { lat: 52.52, lon: 13.405 };
        let places = crate::world::Atlas::open(std::path::Path::new(path)).unwrap().places(home, 30_000.0).unwrap();
        places
            .iter()
            .filter(|p| !p.settlement())
            .map(|p| {
                let (x, y) = crate::world::offset(home, p.point);
                Spot { id: p.id(), x, y }
            })
            .collect()
    }

    fn names(spots: &[Spot], groups: &[Group]) -> Vec<Vec<String>> {
        groups.iter().map(|g| g.members.iter().map(|&i| spots[i].id.clone()).collect()).collect()
    }

    #[test]
    fn a_step_is_half_an_octave_of_the_scale() {
        // level = floor(2 · log2(z))
        assert_eq!(step(1.0, None), 0);
        assert_eq!(step(0.24, None), -5);
        assert_eq!(step(0.25, None), -4);
        assert_eq!(step(3.2, None), 3);
        assert_eq!(step(2.0, None), 2);
        // the reach on the ground is 46 px / 2^(level / 2): 46 m at one pixel a metre
        assert!((reach(0) - 46.0).abs() < 1e-9);
        assert!((reach(2) - 23.0).abs() < 1e-9);
        assert!((reach(-4) - 184.0).abs() < 1e-9);
    }

    #[test]
    fn a_view_resting_on_an_edge_between_two_steps_does_not_flicker() {
        // the edge between the steps −5 and −4 is at z = 0.25
        let mut held = Some(step(0.2499, None));
        assert_eq!(held, Some(-5));
        let mut changes = 0;
        for i in 0..2000 {
            // the view trembles about the edge, a twentieth of a step to either side
            let z = 0.25 * 2f64.powf(0.025 * ((i as f64) * 0.7).sin());
            let level = step(z, held);
            if Some(level) != held {
                changes += 1;
            }
            held = Some(level);
        }
        assert_eq!(changes, 0);
        // it changes once the view is clearly past the step: 0.65 from its middle
        let z = |at: f64| 2f64.powf(at / 2.0);
        assert_eq!(step(z(-3.86), Some(-5)), -5);
        assert_eq!(step(z(-3.84), Some(-5)), -4);
        // and coming back, the new step is held as long
        assert_eq!(step(z(-4.14), Some(-4)), -4);
        assert_eq!(step(z(-4.16), Some(-4)), -5);
        // a jump of several steps lands on the step of where the view is
        assert_eq!(step(3.2, Some(-5)), 3);
    }

    #[test]
    fn a_place_joins_the_first_group_whose_first_place_is_within_reach() {
        // at step 0 the reach is 46 m
        let spots = [spot("a", 0.0, 0.0), spot("b", 40.0, 0.0), spot("c", 80.0, 0.0), spot("d", 500.0, 0.0)];
        let found = groups(&spots, None, 0);
        // b joins a (40 < 46); c is 80 from a, so it starts its own, and the middles (20 and 80)
        // are 60 apart: more than 0.96 of the reach, so they stay two
        assert_eq!(names(&spots, &found), vec![vec!["a", "b"], vec!["c"], vec!["d"]]);
        assert_eq!((found[0].x, found[0].y), (20.0, 0.0));
        // groups whose middles are nearer than 0.96 of the reach are joined
        let spots = [spot("a", 0.0, 0.0), spot("b", 45.0, 0.0), spot("c", 60.0, 0.0)];
        let found = groups(&spots, None, 0);
        // a+b (middle 22.5) and c (60): 37.5 apart < 44.16 → one group of three
        assert_eq!(names(&spots, &found), vec![vec!["a", "b", "c"]]);
        assert!((found[0].x - 35.0).abs() < 1e-9);
    }

    #[test]
    fn the_order_is_by_identifier_not_by_how_the_places_are_given() {
        let spots = berlin();
        assert!(spots.len() > 100);
        let mut turned = spots.clone();
        turned.reverse();
        turned.rotate_left(17);
        for level in -8..=4 {
            let (a, b) = (groups(&spots, None, level), groups(&turned, None, level));
            assert_eq!(names(&spots, &a), names(&turned, &b), "step {level}");
        }
    }

    #[test]
    fn the_chosen_place_never_gathers() {
        let spots = [spot("a", 0.0, 0.0), spot("b", 5.0, 0.0), spot("c", 10.0, 0.0)];
        let found = groups(&spots, Some("b"), 0);
        assert_eq!(names(&spots, &found), vec![vec!["a", "c"], vec!["b"]]);
        assert!(found[1].own && !found[0].own);
        // in the real town, at every step, the chosen place is alone and no one joins it
        let spots = berlin();
        let chosen = spots[spots.len() / 2].id.clone();
        for level in -8..=4 {
            let found = groups(&spots, Some(&chosen), level);
            let own: Vec<_> = found.iter().filter(|g| g.own).collect();
            assert_eq!(own.len(), 1);
            assert_eq!(own[0].members.len(), 1);
            assert_eq!(spots[own[0].members[0]].id, chosen);
        }
    }

    #[test]
    fn every_place_is_in_exactly_one_group_at_every_step() {
        let spots = berlin();
        for level in -8..=4 {
            let found = groups(&spots, None, level);
            let mut seen = vec![0; spots.len()];
            for group in &found {
                for &i in &group.members {
                    seen[i] += 1;
                }
                let n = group.members.len() as f64;
                let mean = group.members.iter().map(|&i| spots[i].x).sum::<f64>() / n;
                assert!((mean - group.x).abs() < 1e-6);
            }
            assert!(seen.iter().all(|&n| n == 1), "step {level}");
        }
    }

    #[test]
    fn discs_never_overlap() {
        // Markers show from z 0.03; the map goes as near as 3.2: the steps −11 to 3.
        let spots = berlin();
        for level in -11..=3 {
            let found = groups(&spots, None, level);
            // the farthest view at which this step is still held: there the discs are closest
            let (far, _) = held_between(level);
            for (i, a) in found.iter().enumerate() {
                for b in &found[i + 1..] {
                    let apart = (a.x - b.x).hypot(a.y - b.y);
                    assert!(apart >= reach(level) * JOIN, "step {level}: middles {apart:.2} m apart, reach {:.2}", reach(level));
                    // on the screen: a marker is a disc of radius 20, a gathered one 18 or 21
                    let size = |g: &Group| if g.many() { radius(g.members.len()) } else { 20.0 };
                    assert!(apart * far >= size(a) + size(b), "step {level}: {:.2} px apart, radii {} and {}", apart * far, size(a), size(b));
                }
            }
        }
    }

    #[test]
    fn moving_the_map_never_changes_the_groups_and_they_are_worked_out_once_per_step() {
        let spots = berlin();
        let mut gathering = Gathering::default();
        assert!(gathering.decide(0.24, 0, None, &spots));
        let before = gathering.groups().to_vec();
        // sixty frames at one height: the camera may be anywhere, it is not asked for
        for _ in 0..60 {
            assert!(!gathering.decide(0.24, 0, None, &spots));
        }
        assert_eq!(gathering.worked, 1);
        assert_eq!(gathering.groups(), &before[..]);
        // within the step, coming a little closer changes nothing either
        assert!(!gathering.decide(0.2499, 0, None, &spots));
        assert!(!gathering.decide(0.26, 0, None, &spots));
        assert_eq!(gathering.worked, 1);
        // past the step they are worked out once more, and then held
        assert!(gathering.decide(0.34, 0, None, &spots));
        assert_eq!(gathering.level(), Some(-4));
        assert!(!gathering.decide(0.34, 0, None, &spots));
        assert_eq!(gathering.worked, 2);
        assert!(gathering.groups().len() > before.len());
        // the layer and the chosen place are the other reasons
        assert!(gathering.decide(0.34, 1, None, &spots[..20]));
        let chosen = spots[3].id.clone();
        assert!(gathering.decide(0.34, 1, Some(&chosen), &spots[..20]));
        assert!(!gathering.decide(0.34, 1, Some(&chosen), &spots[..20]));
        assert_eq!(gathering.worked, 4);
    }

    #[test]
    fn every_change_is_animated_by_one_minus_exp_of_dt_over_eighty_milliseconds() {
        assert!((ease(80.0) - (1.0 - (-64.0f64 / 80.0).exp())).abs() < 1e-12, "a frame counts for 64 ms at most");
        assert!((ease(16.0) - (1.0 - (-0.2f64).exp())).abs() < 1e-12);
        assert_eq!(ease(0.0), 0.0);
        // a place that joins a disc from being alone travels there and fades
        let mut glide = Glide::begin(false, 100.0, 0.0);
        assert_eq!(glide.gone, 0.0);
        assert!(glide.step(true, 0.0, 0.0, 1.0, ease(16.0)));
        assert_eq!((glide.x, glide.y), (0.0, 0.0), "it takes the disc's point at once");
        assert!((glide.gone - ease(16.0)).abs() < 1e-12);
        let mut frames = 1;
        while glide.step(true, 0.0, 0.0, 1.0, ease(16.0)) {
            frames += 1;
            assert!(frames < 200);
        }
        assert_eq!(glide.gone, 1.0);
        assert!((20..40).contains(&frames), "{frames} frames: about half a second");
        // a place whose disc changes keeps its old disc's point and glides to the new one
        let mut glide = Glide::begin(true, 0.0, 0.0);
        assert!(glide.step(true, 30.0, 0.0, 1.0, ease(16.0)));
        assert!(glide.x > 0.0 && glide.x < 30.0 && glide.gone == 1.0);
        while glide.step(true, 30.0, 0.0, 1.0, ease(16.0)) {}
        assert_eq!(glide.x, 30.0);
        // and one that leaves its disc comes out of it where the disc was
        let mut glide = Glide::begin(true, 0.0, 0.0);
        assert!(glide.step(false, 50.0, 50.0, 1.0, ease(16.0)));
        assert_eq!((glide.x, glide.y), (0.0, 0.0));
        assert!(glide.gone < 1.0);
    }

    #[test]
    fn the_number_waits_while_the_places_of_a_group_are_still_apart() {
        // two discs sliding into one: their places still have their old discs' points
        let apart = disc(&[(1.0, (100.0, 100.0)), (1.0, (100.0, 100.0)), (1.0, (130.0, 100.0))]);
        assert_eq!(apart.middle, (110.0, 100.0));
        assert_eq!(apart.apart, 20.0);
        assert_eq!(apart.number, 0.0, "no number while they are more than 10 px apart");
        let nearer = disc(&[(1.0, (100.0, 100.0)), (1.0, (106.0, 100.0))]);
        assert!((nearer.number - 0.7).abs() < 1e-9, "opacity 1 − spread / 10 px");
        let met = disc(&[(1.0, (100.0, 100.0)), (1.0, (100.0, 100.0))]);
        assert_eq!((met.apart, met.number, met.radius), (0.0, 1.0, 18.0));
        // a disc comes as its places go into it: smaller and fainter at first
        let coming = disc(&[(0.5, (0.0, 0.0)), (0.5, (0.0, 0.0))]);
        assert!((coming.radius - 18.0 * 0.85).abs() < 1e-9 && coming.shown == 0.5);
        // radius 18, 21 from ten places; the number 16 px, 15 from ten
        assert_eq!((radius(9), radius(10), figure_size(9), figure_size(10)), (18.0, 21.0, 16.0, 15.0));
    }
}
