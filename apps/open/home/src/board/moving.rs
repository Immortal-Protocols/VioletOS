//! How easy it is to move a tile, in numbers. (The owner, 28 December: "right now it's very hard to move them around. It is possible, but it's like not really responsive.")
use super::*;
use crate::carrysim::Sim;
use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};

/// Numbers that look like chance and are the same every time.
struct Dice(u32);
impl Dice {
    fn of(&mut self, from: f32, to: f32) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        from + (to - from) * (self.0 % 10_000) as f32 / 10_000.0
    }
}
/// The five ways a finger takes a tile here: slow, fast, near one of its sides, on its name, and a tile that is a quarter.
const KINDS: [&str; 5] = ["slow", "fast", "from the side", "on the name", "a quarter"];
/// What came of one: after how many ms and points the tile was in the hand (None: never), what it did instead, and whether the tile stands where it was carried to.
struct Went {
    lifts: Option<(f32, f32)>,
    instead: Option<&'static str>,
    there: bool,
}
/// Home for finger `n`: every second one with tiles of several sizes.
fn home_for(n: usize, kind: usize) -> Sim {
    let mut sim = Sim::new(&[], false);
    if n % 2 == 1 || kind == 4 {
        for (name, size) in [("music", TileSize::Quarter), ("weather", TileSize::Quarter), ("notes", TileSize::Full), ("store", TileSize::Quarter), ("calculator", TileSize::Quarter)] {
            sim.home.sized(name, size);
        }
        sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
        sim.board.begins(&mut sim.home, &sim.s, false);
    }
    sim.blind = true;
    // (moving has been going on for a while: it is about one of them already)
    sim.board.chosen = Some(sim.s.apps[1 + n % 5].name.clone());
    sim.frames(30, |_| {});
    sim
}
/// A made-up finger that wants to carry a tile to where another one of its size stands: it comes down, waits as long as one does (up to 0.2 s), goes there as a hand goes, waits a little or not at all, and lets go.
fn goes(n: usize, dice: &mut Dice) -> Went {
    let kind = n % KINDS.len();
    let mut sim = home_for(n / KINDS.len(), kind);
    let on_glass = |sim: &Sim, i: usize| sim.home.tile_rect(i).unwrap();
    let count = sim.s.apps.len();
    let fits = |sim: &Sim, i: usize| (60..px(640.0)).contains(&((on_glass(sim, i).y0 + on_glass(sim, i).y1) / 2)) && i > 0;
    let quarter = |sim: &Sim, i: usize| on_glass(sim, i).height() < px(100.0);
    let pairs: Vec<(usize, usize)> = (0..count).flat_map(|i| (0..count).map(move |j| (i, j))).filter(|&(i, j)| {
        i != j && fits(&sim, i) && fits(&sim, j) && sim.home.cell(i).unwrap().dims() == sim.home.cell(j).unwrap().dims() && (kind != 4 || quarter(&sim, i))
    }).collect();
    let (i, j) = pairs[dice.of(0.0, pairs.len() as f32) as usize];
    let (name, a, b) = (sim.s.apps[i].name.clone(), on_glass(&sim, i), on_glass(&sim, j));
    let [w, h] = [a.width(), a.height()].map(|v| v as f32 / SCALE);
    let into = match kind {
        2 => match dice.of(0.0, 4.0) as usize {
            0 => (dice.of(2.0, 8.0), dice.of(8.0, h - 8.0)),
            1 => (w - dice.of(2.0, 8.0), dice.of(8.0, h - 8.0)),
            2 => (dice.of(8.0, w - 8.0), dice.of(2.0, 8.0)),
            _ => (dice.of(8.0, w - 8.0), h - dice.of(2.0, 8.0)),
        },
        3 => (dice.of(16.0, 60.0), if h < 100.0 { h / 2.0 } else { 26.0 }),
        _ => (dice.of(w * 0.12, w * 0.88), dice.of(h * 0.12, h * 0.88)),
    };
    let from = (a.x0 as f32 / SCALE + into.0, a.y0 as f32 / SCALE + into.1);
    // (nobody lets go exactly over the middle)
    let to = (from.0 + (b.x0 - a.x0) as f32 / SCALE + dice.of(-14.0, 14.0), from.1 + (b.y0 - a.y0) as f32 / SCALE + dice.of(-14.0, 14.0));
    let far = (to.0 - from.0).hypot(to.1 - from.1);
    let seconds = if kind == 1 { dice.of(0.16, 0.28) } else if kind == 0 { dice.of(0.7, 1.2) } else { dice.of(0.3, 0.6) } * (far / 180.0).sqrt();
    let (waits, stays) = (dice.of(0.0, 12.0) as u32, if kind == 1 { 0 } else { dice.of(0.0, 12.0) as u32 });
    let scroll = sim.home.scroll;
    let mut lifts = None;
    let (mut instead, mut at) = (None, from);
    sim.finger(TOUCH_DOWN, from.0, from.1);
    let mut k = 0;
    let mut looks = |sim: &mut Sim, at: (f32, f32)| {
        if lifts.is_none() && sim.board.hand.as_ref().is_some_and(|h| h.name == name) {
            lifts = Some((k as f32 * 16.7, (at.0 - from.0).hypot(at.1 - from.1)));
        }
        instead = instead.or(if sim.board.pull.is_some() { Some("pulls a corner") } else if sim.board.rolls.is_some() || (sim.board.hand.is_none() && sim.home.scroll != scroll) { Some("scrolls Home") } else if sim.board.ending() { Some("ends it") } else { None });
        k += 1;
    };
    looks(&mut sim, at);
    let steps = (seconds * 60.0).ceil() as u32;
    for n in 0..waits + steps + stays {
        let part = (n.saturating_sub(waits) as f32 / steps as f32).min(1.0);
        let part = part * part * part * (10.0 - 15.0 * part + 6.0 * part * part);
        at = (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
        sim.frames(1, |_| {});
        sim.finger(TOUCH_MOVE, at.0, at.1);
        looks(&mut sim, at);
    }
    sim.finger(TOUCH_UP, at.0, at.1);
    looks(&mut sim, at);
    sim.frames(100, |_| {});
    let i = sim.s.apps.iter().position(|a| a.name == name).unwrap();
    let r = sim.home.tile_rect(i).unwrap();
    let there = instead.is_none() && (r.x0 - b.x0).abs() < 4 && (r.y0 - b.y0).abs() < px(20.0);
    Went { lifts, instead, there }
}

/// Of 200 fingers of all kinds: each of them has the tile it came down on in the picture of the touch, but for one that comes down on the handle itself, and brings it to where it carries it. (Version 27: 98 of them did, of the fast ones none; half of
/// them had the tile after 217 ms and 12.6 points.) `-- --nocapture` says it for each kind.
#[test]
fn two_hundred_fingers() {
    let _held = fp::look::hold_worn();
    let mut dice = Dice(20_281_228);
    let all: Vec<(usize, Went)> = (0..200).map(|n| (n % KINDS.len(), goes(n, &mut dice))).collect();
    let of = |v: &mut Vec<f32>, part: f32| { v.sort_by(f32::total_cmp); v.get(((v.len() as f32 - 1.0) * part) as usize).copied().unwrap_or(f32::NAN) };
    for (kind, name) in KINDS.iter().enumerate().map(|k| (Some(k.0), *k.1)).chain([(None, "all")]) {
        let some: Vec<&Went> = all.iter().filter(|w| kind.is_none_or(|k| w.0 == k)).map(|w| &w.1).collect();
        let (mut ms, mut points): (Vec<f32>, Vec<f32>) = some.iter().filter_map(|w| w.lifts).unzip();
        let mut did = std::collections::BTreeMap::new();
        some.iter().filter_map(|w| w.instead).for_each(|w| *did.entry(w).or_insert(0) += 1);
        println!("{name:>14}: of {} it lifts for {}, after {:.0} ms (nine of ten within {:.0}) and {:.1} points ({:.1}); instead: {did:?}; {} stand where they were carried to", some.len(), ms.len(), of(&mut ms, 0.5), of(&mut ms, 0.9), of(&mut points, 0.5), of(&mut points, 0.9), some.iter().filter(|w| w.there).count());
    }
    assert!(all.iter().all(|w| w.1.lifts.map_or(w.1.instead == Some("pulls a corner"), |(ms, points)| ms == 0.0 && points == 0.0)), "it has it at once");
    assert!(all.iter().filter(|w| w.1.there).count() >= 196, "and brings it there");
    fp::look::wear(fp::look::Settings::default());
}

/// How far a tile has to go until another gives way, and how long that takes: carried evenly, without a stop, from one place to the next. Its middle is over the other's then, by a third of the way to that one's at the most, and as it goes the less
/// the faster. (Version 27: only once it had rested there for 0.12 s.)
#[test]
fn how_far_until_another_gives_way() {
    let _held = fp::look::hold_worn();
    for (what, i, j) in [("to the side", 2, 3), ("down", 2, 4), ("up", 4, 2), ("across", 2, 5)] {
        for speed in [120.0, 300.0, 700.0] {
            let mut sim = Sim::new(&[], false);
            sim.blind = true;
            sim.frames(4, |_| {});
            let (a, b, was) = (sim.middle(i), sim.middle(j), sim.names().join(" "));
            let (way, mut k, mut gave) = ((b.0 - a.0).hypot(b.1 - a.1), 0, None);
            sim.finger(TOUCH_DOWN, a.0, a.1);
            sim.frames(6, |_| {});
            while gave.is_none() && k < 400 {
                k += 1;
                let part = (k as f32 * speed / 60.0 / way).min(1.0);
                sim.finger(TOUCH_MOVE, a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part);
                sim.frames(1, |_| {});
                gave = (sim.names().join(" ") != was).then_some(part);
            }
            assert!(gave.is_some_and(|g| (0.49..0.68).contains(&g)), "{what} at {speed}: {gave:?}");
            println!("{what:>12} at {speed:.0} points a second: it gives way at {:.0} % of the way, after {:.0} ms", gave.unwrap_or(9.99) * 100.0, k as f32 * 16.7);
        }
    }
    fp::look::wear(fp::look::Settings::default());
}

/// Films: HOLD_SHOTS=dir FILM=move (or `turn`, `mixed`), DARK=1 for the dark. A finger that takes a tile, brings it to the place beside it and lets go; one that turns round half way and comes back; and among tiles of several sizes.
#[test]
fn films_of_moving() {
    let which = std::env::var("FILM").unwrap_or_default();
    if std::env::var("HOLD_SHOTS").is_err() || !matches!(which.as_str(), "move" | "turn" | "mixed") {
        return;
    }
    let _held = fp::look::hold_worn();
    let night = std::env::var("DARK").is_ok();
    let mut sim = Sim::new(if night { &[("appearance", "dark")] } else { &[] }, false);
    if which == "mixed" {
        for (name, size) in [("music", TileSize::Quarter), ("weather", TileSize::Quarter), ("notes", TileSize::Full), ("store", TileSize::Flat), ("calculator", TileSize::Quarter)] {
            sim.home.sized(name, size);
        }
        sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
        sim.board.begins(&mut sim.home, &sim.s, false);
    }
    sim.board.chosen = Some("compass".into());
    sim.frames(40, |_| {});
    sim.film = Some(("HOLD_SHOTS", format!("{which}{}", if night { "-night" } else { "" }), 0));
    let index = |sim: &Sim, name: &str| sim.s.apps.iter().position(|a| a.name == name).unwrap();
    // from one place through others, so many pictures for each way, with a rest at the end
    let goes = |sim: &mut Sim, name: &str, to: &[(&str, u32)], rests: u32| {
        let from = sim.middle(index(sim, name));
        let to: Vec<((f32, f32), u32)> = to.iter().map(|(n, f)| (sim.middle(index(sim, n)), *f)).collect();
        println!("{name} is taken in picture {}", sim.film.as_ref().unwrap().2);
        sim.finger(TOUCH_DOWN, from.0, from.1);
        sim.frames(4, |_| {});
        let mut at = from;
        for (to, frames) in to {
            for k in 1..=frames {
                let part = k as f32 / frames as f32;
                let part = part * part * part * (10.0 - 15.0 * part + 6.0 * part * part);
                sim.finger(TOUCH_MOVE, at.0 + (to.0 - at.0) * part, at.1 + (to.1 - at.1) * part);
                sim.frames(1, |_| {});
            }
            at = to;
        }
        sim.frames(rests, |_| {});
        println!("let go in picture {}", sim.film.as_ref().unwrap().2);
        sim.finger(TOUCH_UP, at.0, at.1);
        sim.frames(40, |_| {});
    };
    match which.as_str() {
        "move" => {
            goes(&mut sim, "weather", &[("compass", 26)], 2);
            goes(&mut sim, "compass", &[("music", 40)], 0);
            goes(&mut sim, "calculator", &[("weather", 14)], 0);
        }
        "turn" => {
            goes(&mut sim, "weather", &[("compass", 24), ("weather", 24)], 0);
            goes(&mut sim, "music", &[("notes", 30), ("music", 30)], 0);
        }
        _ => {
            goes(&mut sim, "compass", &[("music", 26)], 0);
            goes(&mut sim, "store", &[("weather", 34)], 0);
            goes(&mut sim, "music", &[("calculator", 34)], 0);
        }
    }
    fp::look::wear(fp::look::Settings::default());
}
