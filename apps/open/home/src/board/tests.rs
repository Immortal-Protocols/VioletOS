use super::*;
use crate::app_remove::Way;
use crate::carrysim::{self, Sim};
use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};

/// The first at the foot is the trash, the last is Open source of what is one's own, and Mod of everything else that can go.
const FOOT_LEFT: (f32, f32) = (108.0, 752.0);
const FOOT_RIGHT: (f32, f32) = (252.0, 752.0);
/// The trash of what lies in it, and Mod of what cannot go: it stands there alone.
const FOOT_ALONE: (f32, f32) = (180.0, 752.0);

impl Sim {
    /// Where every tile that is not carried is on the glass (device px), and over what it lies.
    fn boxes(&self) -> Vec<(String, [f32; 4], Over)> {
        let scroll = self.board.sees(&self.home);
        let carried = self.board.hand.as_ref().map(|h| h.name.clone());
        self.board.tiles.iter().filter(|t| Some(&t.name) != carried.as_ref() && !t.goes).map(|t| (t.name.clone(), self.board.pose(t, scroll).0.bounds(t.large()), t.over)).collect()
    }
    /// Every tile stands in its place, in its own size.
    fn stands(&self) -> bool {
        self.board.tiles.iter().all(|t| !t.moves() && t.over == Over::Rest && t.at[0].value == t.goal[0] && t.at[1].value == t.goal[1])
            && self.s.apps.iter().enumerate().all(|(i, a)| self.board.tile(&a.name).is_some_and(|k| Some(self.board.tiles[k].goal) == spot(&self.home, i)))
    }
}
/// How many times three of them lie over each other in this picture. (At a corner, no further than that is round, one may pass under two.) Of two that do one is under the other: one that crosses others is under them.
fn three(sim: &Sim) -> usize {
    // (one that comes down out of the hand is still as good as in it)
    let b: Vec<_> = sim.boxes().into_iter().filter(|b| b.2 != Over::Held).collect();
    let common = |of: &[&[f32; 4]], by: f32| {
        let at = |k: usize, most: bool| of.iter().map(|r| r[k]).fold(if most { f32::MAX } else { f32::MIN }, |a, v| if most { a.min(v) } else { a.max(v) });
        at(2, true) - at(0, false) > by && at(3, true) - at(1, false) > by
    };
    let mut all = 0;
    for i in 0..b.len() {
        for j in (i + 1..b.len()).filter(|&j| common(&[&b[i].1, &b[j].1], 2.0)) {
            assert!(b[i].2 != b[j].2 || b[i].2 == Over::Low, "{} and {} lie over each other: one of them is under the other", b[i].0, b[j].0);
            all += (j + 1..b.len()).filter(|&k| common(&[&b[i].1, &b[j].1, &b[k].1], 24.0)).count();
        }
    }
    all
}
fn never_three(sim: &mut Sim) {
    assert_eq!(three(sim), 0, "three over each other: {:?}", sim.boxes());
}
fn order(columns: &[usize], i: usize, to: Option<usize>) -> String {
    moved(columns, i, to).into_iter().map(|k| (b'a' + k as u8) as char).collect()
}

/// As few as can be change their column.
#[test]
fn the_others_stay_in_their_column_where_they_can() {
    let grid: Vec<usize> = (0..8).map(|k| k % 2 * 2).collect();
    // a b / c d / e f / g h: c goes, e and g go up, and h takes the place that is free
    assert_eq!([order(&grid, 2, None), order(&grid, 3, None), order(&grid, 7, None), order(&grid, 6, None)], ["abedgfh", "abcfehg", "abcdefg", "abcdefh"]);
    assert_eq!([order(&grid, 0, Some(6)), order(&grid, 6, Some(0)), order(&grid, 3, Some(5))], ["cbedgfah", "gbadcfeh", "abcfedgh"]);
    assert_eq!([order(&grid, 4, Some(3)), order(&grid, 7, Some(1)), order(&grid, 0, Some(1))], ["abcedfgh", "ahcbedgf", "bacdefgh"]);
    // to the other column there is no other way than that all between go on by one
    assert_eq!(order(&grid, 0, Some(7)), "bcdefgha");
    // a list has one column
    assert_eq!([order(&[0; 5], 1, None), order(&[0; 5], 0, Some(3))], ["acde", "bcdae"]);
}

/// (The owner, 28 December: "it needs to be easier to like move these widgets around and swap them"; and their lead, the day before: "No picture may show more than two tiles over each other".) Every tile is carried to every place: it changes
/// places with the one that stands there, near or far, and no other one moves; those that have another place set off in one picture, one that crosses others under them. Carried back, all of them stand as they stood, before it is let go; and let
/// go there it is as if nothing had been. In a list they make room for it, as in every list.
#[test]
fn it_changes_places_with_the_one_it_is_over() {
    let _held = fp::look::hold_worn();
    for (looks, all) in [(&[][..], vec![1, 2, 5, 8, 9]), (&[("home", "index")], vec![1, 4, 7])] {
        let list = !looks.is_empty();
        let n = carrysim::home(looks).1.apps.len();
        for &from in &all {
            for to in (1..n).filter(|t| *t != from) {
                let mut sim = Sim::new(looks, false);
                sim.blind = true;
                sim.frames(2, |_| {});
                let (a, b) = (sim.middle(from), sim.middle(to));
                // (what is under the glass, or where the trash is, is not a place to carry something to)
                if a.1 > 780.0 || b.1 > 600.0 {
                    continue;
                }
                let before: Vec<String> = sim.names().iter().map(|n| n.to_string()).collect();
                let mut want = before.clone();
                if list { let one = want.remove(from); want.insert(to, one) } else { want.swap(from, to) }
                let mut was = before.clone();
                // (a finger that goes across four places at 900 points a second is over each of the two between for a tenth of a second: one of them is on its way back while the next one goes, and they meet under a third for some pictures)
                let mut meet = 0;
                let mut sees = |sim: &mut Sim| {
                    meet += usize::from(three(sim) > 0);
                    if sim.names() != was {
                        was = sim.names().iter().map(|n| n.to_string()).collect();
                        assert!(sim.board.tiles.iter().filter(|t| t.name != before[from]).all(|t| t.waits.is_none() && (t.far() == 0.0 || t.at.iter().any(|m| m.moving()))), "all of them set off at once");
                    }
                };
                sim.drags(&[a, b], 12, &mut sees);
                sim.rests(b, 4, &mut sees);
                assert_eq!(sim.names(), want, "{from} to {to}: before the finger has rested");
                sim.rests(b, 30, &mut sees);
                let moved = sim.board.tiles.iter().filter(|t| t.name != before[from] && t.goal != spot(&sim.home, before.iter().position(|n| *n == t.name).unwrap()).unwrap()).count();
                assert!(list || moved == 1, "{from} to {to}: {moved} of the others have another place");
                // (15 points a picture: 900 a second)
                let n = ((b.0 - a.0).hypot(b.1 - a.1) / 15.0).ceil();
                for k in 1..=n as i32 {
                    sim.finger(TOUCH_MOVE, b.0 + (a.0 - b.0) * k as f32 / n, b.1 + (a.1 - b.1) * k as f32 / n);
                    sim.frames(1, &mut sees);
                }
                assert_eq!(sim.names(), before, "{from} to {to}, and back");
                for k in 1..=n as i32 {
                    sim.finger(TOUCH_MOVE, a.0 + (b.0 - a.0) * k as f32 / n, a.1 + (b.1 - a.1) * k as f32 / n);
                    sim.frames(1, &mut sees);
                }
                sim.finger(TOUCH_UP, b.0, b.1);
                sim.frames(60, sees);
                assert!(meet <= 16, "{from} to {to}: {meet} pictures with three over each other");
                assert!(sim.stands() && sim.names() == want && sim.did == [Out::Moved], "{from} to {to}: {:?}", sim.did);
            }
        }
    }
    fp::look::wear(fp::look::Settings::default());
}

/// A finger that shoots over them moves nothing; once it is slower they give way.
#[test]
fn a_finger_that_shoots_over_them_moves_nothing() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], false);
    sim.blind = true;
    let before: Vec<String> = sim.names().iter().map(|n| n.to_string()).collect();
    let (a, b) = (sim.middle(8), sim.middle(3));
    let a = (a.0, a.1.min(600.0));
    let was = sim.boxes();
    sim.finger(TOUCH_DOWN, a.0, a.1);
    sim.frames(1, |_| {});
    // (30 points a picture: 1800 a second)
    let far = (b.0 - a.0).hypot(b.1 - a.1);
    let n = (far / 30.0) as i32;
    for k in 1..=n {
        sim.finger(TOUCH_MOVE, a.0 + (b.0 - a.0) * k as f32 / n as f32, a.1 + (b.1 - a.1) * k as f32 / n as f32);
        sim.frames(1, |_| {});
        // (it is not as fast as that before the third picture)
        assert!(k > n - 1 || sim.boxes().iter().all(|(name, at, over)| *over == Over::Rest && was.iter().any(|w| w.0 == *name && w.1 == *at)), "{k} of {n}: nobody moves");
    }
    assert_eq!(sim.names(), before);
    sim.rests(b, 6, |_| {});
    assert!(sim.names() != before, "and now they do");
    // Missions is always the first in Studio
    let first = sim.middle(0);
    sim.rests(first, 40, |_| {});
    assert_eq!(sim.names()[0], "missions");
    sim.finger(TOUCH_UP, first.0, first.1);
    sim.frames(60, never_three);
    assert!(sim.stands() && sim.names()[0] == "missions");
    fp::look::wear(fp::look::Settings::default());
}

/// The owner's lead, 27 December: "a tile carried toward the foot must not make the list give way on its last stretch: once the finger is within reach of Delete or Open source, the order goes back to what it was before".
#[test]
fn a_tile_carried_to_the_foot_leaves_the_others_where_they_were() {
    let _held = fp::look::hold_worn();
    // (it rests on the way, long enough for those that give way there to stand, or not; or not at all)
    for rest in [0, 9, 14, 20, 60] {
        for (foot, out) in [(FOOT_RIGHT, Some(Out::Source("weather".into()))), (FOOT_LEFT, None)] {
            let mut sim = Sim::new(&[], false);
            sim.blind = true;
            let before: Vec<String> = sim.names().iter().map(|n| n.to_string()).collect();
            let on = sim.middle(5);
            sim.drags(&[sim.middle(2), on], 10, never_three);
            sim.rests(on, rest, never_three);
            assert!(rest == 0 || sim.names() != before, "they gave way");
            for k in 1..=10 {
                sim.finger(TOUCH_MOVE, on.0 + (foot.0 - on.0) * k as f32 / 10.0, on.1 + (foot.1 - on.1) * k as f32 / 10.0);
                sim.frames(1, never_three);
            }
            sim.rests(foot, 30, never_three);
            assert_eq!(sim.names(), before, "near to the foot they stand as before");
            if let Some(out) = out {
                sim.finger(TOUCH_UP, foot.0, foot.1);
                sim.frames(60, never_three);
                assert!(sim.stands() && sim.did == [out]);
                assert_eq!(sim.names(), before);
            } else {
                // (away from there again they give way again)
                for k in 1..=8 {
                    sim.finger(TOUCH_MOVE, foot.0 + (on.0 - foot.0) * k as f32 / 8.0, foot.1 + (on.1 - foot.1) * k as f32 / 8.0);
                    sim.frames(1, never_three);
                }
                sim.rests(on, 40, never_three);
                assert!(sim.names() != before);
            }
        }
    }
    fp::look::wear(fp::look::Settings::default());
}

/// Let go over the trash it goes in, the others close up, and the trash has it: touched, or pulled out of it, it is where it was.
#[test]
fn the_trash_takes_it_and_gives_it_back() {
    let _held = fp::look::hold_worn();
    for pulled in [false, true] {
        let mut sim = Sim::new(&[], false);
        sim.blind = true;
        let before: Vec<String> = sim.names().iter().map(|n| n.to_string()).collect();
        sim.drags(&[sim.middle(2), FOOT_LEFT], 24, never_three);
        sim.finger(TOUCH_UP, FOOT_LEFT.0, FOOT_LEFT.1);
        let mut small = LIFT + 0.001;
        sim.frames(60, |sim| {
            never_three(sim);
            if let Some(t) = sim.board.tiles.iter().find(|t| t.goes) {
                assert!(t.size.value <= small + 1e-4, "it only gets smaller");
                small = t.size.value;
            }
        });
        assert!(sim.did == [Out::Thrown("weather".into())] && !sim.names().contains(&"weather") && sim.stands() && sim.home.bins.has && small < 0.2);
        assert!(sim.throws.keeps() && sim.home.layout.thrown.len() == 1, "nothing was deleted yet");
        if pulled {
            sim.drags(&[FOOT_ALONE, (180.0, 700.0), (120.0, 420.0)], 12, never_three);
            assert!(sim.board.hand.as_ref().is_some_and(|h| h.name == "weather"), "it is in the hand");
            sim.finger(TOUCH_UP, 120.0, 420.0);
        } else {
            sim.tap(FOOT_ALONE.0, FOOT_ALONE.1);
        }
        sim.frames(80, never_three);
        assert!(sim.names() == before && sim.stands() && !sim.home.bins.has && !sim.throws.keeps() && sim.home.layout.thrown.is_empty(), "pulled {pulled}: {:?}", sim.names());
    }
    fp::look::wear(fp::look::Settings::default());
}

/// No tile can be moved any more, and the trash has something: the foot is there only for that, and goes once it is back, touched or pulled out of it; or once it cannot be had back any more.
#[test]
fn the_foot_goes_once_what_it_kept_is_back() {
    let _held = fp::look::hold_worn();
    for how in ["touched", "pulled", "over"] {
        let mut sim = Sim::new(&[], true);
        sim.blind = true;
        let before = sim.names().join(" ");
        sim.board.does(Out::Thrown("weather".into()), &mut sim.home, &mut sim.s, &mut sim.throws, &sim.installed, 0, sim.now);
        sim.frames(120, |_| {});
        assert!(sim.board.over() && sim.home.bins.has && !sim.home.bins.falling() && sim.names().len() == 9, "{how}");
        // (a finger comes down on it: main.rs has the board begin again)
        sim.board.begins(&mut sim.home, &sim.s, true);
        match how {
            "touched" => sim.tap(180.0, 752.0),
            "pulled" => {
                sim.drags(&[(180.0, 752.0), (180.0, 690.0), (120.0, 420.0)], 12, |_| {});
                assert!(sim.board.hand.is_some() && !sim.home.bins.falling(), "it can be let go over it again");
                sim.finger(TOUCH_UP, 120.0, 420.0);
            }
            _ => sim.board.keeps_no_more(&mut sim.home, &sim.s, sim.now),
        }
        sim.frames(120, |_| {});
        assert!(sim.board.over() && sim.home.bins.falling() && !sim.home.bins.has && !sim.home.bins.shown(), "{how}: it is gone");
        assert_eq!(sim.names().join(" ") == before, how != "over", "{how}");
    }
    fp::look::wear(fp::look::Settings::default());
}

/// One's own app let go over Open source comes back to its place, moving is over, and the App Store has it. One that is there already, one that somebody else made, and one of the phone have Mod in the same place, one that has to stay has
/// it alone: let go over that they come back too, and Violet has them.
#[test]
fn the_foot_takes_only_what_can_be_done() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], false);
    sim.blind = true;
    for (i, foot) in [(7, FOOT_LEFT), (6, FOOT_RIGHT)] {
        sim.drags(&[sim.middle(i), foot], 20, |_| {});
        sim.finger(TOUCH_UP, foot.0, foot.1);
        sim.frames(50, |_| {});
    }
    assert!(sim.did.is_empty() && sim.names().len() == 10 && sim.stands());
    sim.drags(&[sim.middle(2), FOOT_RIGHT], 20, |_| {});
    sim.finger(TOUCH_UP, FOOT_RIGHT.0, FOOT_RIGHT.1);
    assert_eq!(sim.did, [Out::Source("weather".into())]);
    sim.frames(80, |_| {});
    assert!(sim.board.over() && sim.stands() && sim.names().len() == 10);
    let (own, own_open, others) = (carrysim::knows(), Knows { given: vec!["weather".into()], ..carrysim::knows() }, Knows { mine: Vec::new(), ..carrysim::knows() });
    for (i, name, foot, knows) in [(3, "compass", FOOT_RIGHT, &own), (2, "weather", FOOT_RIGHT, &own_open), (2, "weather", FOOT_RIGHT, &others), (7, "settings", FOOT_ALONE, &own), (6, "store", FOOT_ALONE, &own)] {
        for touched in [false, true] {
            let mut sim = Sim::new(&[], false);
            sim.blind = true;
            sim.board.learns(knows.clone(), &mut sim.home, &sim.s, sim.now);
            let before = sim.names().join(" ");
            if touched {
                let (x, y) = sim.middle(i);
                sim.tap(x, y + 10.0);
                sim.frames(40, |_| {});
                sim.tap(foot.0, foot.1);
            } else {
                sim.drags(&[sim.middle(i), foot], 24, never_three);
                sim.rests(foot, 12, |_| {});
                carrysim::shot(&sim.c, "HOLD_SHOTS", &format!("mod-{name}"));
                sim.finger(TOUCH_UP, foot.0, foot.1);
            }
            assert_eq!(sim.did, [Out::Mod(name.into())], "{name} {touched}");
            sim.frames(80, |_| {});
            assert!(sim.board.over() && sim.stands() && sim.names().join(" ") == before && sim.home.layout.thrown.is_empty() && !sim.home.bins.shown(), "{name} {touched}: all of Home is as it was");
        }
    }
    fp::look::wear(fp::look::Settings::default());
}

/// Held by a finger that was on it already: it lifts from as small as its press has left it, without a step, is in the hand and follows; let go where it was it lies down again, nothing is done, and all of them can still be moved. (Low on the
/// glass too, where the trash comes up under the finger: nothing is thrown away by holding it.)
#[test]
fn one_that_is_held_lifts_and_let_go_lies_down_again() {
    let _held = fp::look::hold_worn();
    for (i, off) in [(2, (10.0, 30.0)), (4, (0.0, 0.0)), (8, (20.0, 55.0)), (9, (-60.0, -20.0))] {
        for goes in [false, true] {
            let mut sim = Sim::new(&[], false);
            sim.blind = true;
            sim.board.begins(&mut sim.home, &sim.s, false);
            let (mid, before) = (sim.middle(i), sim.names().join(" "));
            let at = (px(mid.0 + off.0), px((mid.1 + off.1).min(790.0)));
            fp::feel::record(true);
            sim.board.lifts(i, (0.976, -0.1), at, Trail::new(at.0, at.1, 0), &mut sim.home, &sim.s, sim.now);
            assert_eq!(fp::feel::take(), ["press"], "felt as it lifts");
            let (name, mut size) = (sim.s.apps[i].name.clone(), 0.976);
            let is = |sim: &Sim| { let t = &sim.board.tiles[sim.board.tile(&name).unwrap()]; (t.at[0].value, t.at[1].value - px(sim.home.scroll) as f32, t.size.value) };
            let first = is(&sim);
            sim.frames(40, |sim| {
                let now = is(sim);
                assert!((now.0, now.1) == (first.0, first.1) && now.2 >= size - 0.004 && now.2 - size < 0.02, "it lifts where it is: {now:?} after {size}");
                size = now.2;
            });
            assert!(size == LIFT && sim.home.bins.shown() && sim.home.scroll == 0.0);
            let (x, y) = (at.0 as f32 / SCALE, at.1 as f32 / SCALE);
            if goes {
                for k in 1..=12 {
                    sim.finger(TOUCH_MOVE, x, y - 16.0 * k as f32);
                    let now = is(&sim);
                    assert!((now.0 - first.0).abs() < 0.1 && (now.1 - first.1 + 32.0 * k as f32).abs() < 1.1, "with the finger: {now:?} {first:?} {k}");
                    sim.frames(1, |_| {});
                }
                sim.finger(TOUCH_UP, x, y - 192.0);
            } else {
                sim.finger(TOUCH_MOVE, x + 1.0, y);
                sim.finger(TOUCH_UP, x + 1.0, y);
                assert_eq!(fp::feel::take(), Vec::<&str>::new(), "nothing was done");
            }
            fp::feel::record(false);
            sim.frames(60, never_three);
            assert!(sim.stands() && !sim.board.ending() && if goes { sim.did.iter().all(|d| *d == Out::Moved) } else { sim.did.is_empty() && sim.names().join(" ") == before }, "{i} {goes}: {:?}", sim.did);
        }
    }
    fp::look::wear(fp::look::Settings::default());
}

/// Where a tile in the hand lies over another there is no edge between them, lighter or darker than both: only its own tone tells it from that, light and dark; and it comes from the tone of a pressed tile, without a step back.
#[test]
fn no_edge_is_round_a_tile_in_the_hand() {
    let _held = fp::look::hold_worn();
    for looks in [&[][..], &[("appearance", "dark")]] {
        let mut sim = Sim::new(looks, false);
        let (x, y) = sim.middle(2);
        sim.board.lifts(2, (0.976, 0.0), (px(x), px(y)), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
        let plate = |sim: &Sim| sim.c.get(px(x) + 60, px(y)) & 255;
        let (own, pressed) = (fp::b().key & 255, fp::b().key_pressed & 255);
        let mut was = pressed;
        sim.frames(20, |sim| {
            assert!(plate(sim).abs_diff(own) + 1 >= was.abs_diff(own), "{looks:?}: only further from its own tone: {:x} {was:x}", plate(sim));
            was = plate(sim);
        });
        assert!(was.abs_diff(own) >= 2 * pressed.abs_diff(own) - 2 && (was > own) == (pressed > own), "{own:x} {pressed:x} {was:x}");
        // (its right side over the tile beside it)
        sim.finger(TOUCH_MOVE, x + 85.0, y);
        sim.frames(4, |_| {});
        let row: Vec<u32> = (0..80).map(|k| sim.c.get(px(x + 85.0 + 83.0 * LIFT) - 40 + k, px(y)) & 255).collect();
        sim.finger(TOUCH_MOVE, x + 60.0, y + 90.0);
        sim.frames(40, |_| {});
        carrysim::shot(&sim.c, "HOLD_SHOTS", if looks.is_empty() { "held-light" } else { "held-dark" });
        assert!((row[0], row[79]) == (was, own) && row.iter().all(|v| (was.min(own)..=was.max(own)).contains(v)), "{looks:?}: {row:x?}");
    }
    fp::look::wear(fp::look::Settings::default());
}

/// (The owner, 28 December: "when hpdlign on an app on the home screen lets say it cant be open sourced then we dont even neexd to shw thaht option at the bottom, for beter UX just have the rmeove there and then if you cna open source
/// it we have both ptiosn there"; and later: "for apps you downloaded I also want the option for modding there"; and then: "we don't want the 3 options at the bottom but just the two".) The foot says what can be done with the one it is about, held, carried or touched, and nothing else: Remove and
/// Open source, Remove and Mod, or Mod alone in the middle. And each of them does what it says, by a touch as well.
#[test]
fn the_foot_says_what_can_be_done_with_the_one_it_is_about() {
    let _held = fp::look::hold_worn();
    let heads = |sim: &Sim| if sim.home.bins.falling() { Vec::new() } else { sim.home.bins.says_now() };
    let (remove, mods, open) = ((Which::Trash, Says::Remove), (Which::Mod, Says::Mod), (Which::Source, Says::OpenSource));
    for (name, way, with) in [("weather", Some(Way::Deleted), vec![remove, open]), ("compass", Some(Way::Off), vec![remove, mods]), ("settings", None, vec![mods]), ("store", None, vec![mods])] {
        for touched in [false, true] {
            let mut sim = Sim::new(&[], false);
            sim.frames(40, |_| {});
            assert!(heads(&sim).is_empty(), "it is about none of them yet");
            let i = sim.names().iter().position(|n| *n == name).unwrap();
            let (x, y) = sim.middle(i);
            if touched {
                sim.tap(x, y + 10.0);
            } else {
                sim.board.lifts(i, (0.976, 0.0), (px(x), px(y)), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
            }
            assert_eq!(heads(&sim), with, "{name}: at once");
            sim.frames(60, |_| {});
            carrysim::shot(&sim.c, "HOLD_SHOTS", &format!("foot-{name}-{touched}"));
            assert_eq!(sim.home.bins.shown(), !with.is_empty(), "{name}: with nothing to say it is not there");
            if with.len() == 1 {
                assert_eq!(sim.home.bins.mouth(Which::Mod)[0], 180.0, "alone it stands in the middle");
            }
            if !touched {
                sim.finger(TOUCH_UP, x, y);
            }
            // and what it says is done by a touch
            let foot = sim.home.bins.mouth(if way.is_some() { Which::Trash } else { Which::Mod });
            sim.tap(foot[0], foot[1]);
            assert_eq!(sim.did, [if way.is_some() { Out::Thrown(name.into()) } else { Out::Mod(name.into()) }]);
            sim.frames(90, |_| {});
            assert_eq!(sim.home.layout.thrown.iter().map(|t| (t.id.as_str(), t.way)).collect::<Vec<_>>(), way.map(|w| (name, w)).into_iter().collect::<Vec<_>>());
            assert_eq!(sim.names().contains(&name), way.is_none());
            if way.is_some() {
                assert_eq!(heads(&sim), [(Which::Trash, Says::Undo)], "{name}: it can be had back");
                sim.throws.left();
                sim.board.keeps_no_more(&mut sim.home, &sim.s, sim.now);
                sim.frames(60, |_| {});
                assert!(heads(&sim).is_empty() && !sim.home.bins.shown(), "{name}: and then there is nothing to say");
            }
        }
    }
    // from one to the other what is new comes and what is not for that one goes; and moving is over with something in the trash: that alone stays
    let mut sim = Sim::new(&[], false);
    for (i, with) in [(2, vec![remove, open]), (3, vec![remove, mods]), (2, vec![remove, open]), (7, vec![mods]), (3, vec![remove, mods])] {
        let (x, y) = sim.middle(i);
        sim.tap(x, y + 10.0);
        sim.frames(12, |_| {});
        assert_eq!(heads(&sim), with, "{i}");
    }
    sim.tap(FOOT_LEFT.0, FOOT_LEFT.1);
    sim.frames(60, |_| {});
    sim.board.end(&mut sim.home, &sim.s, sim.now);
    sim.frames(90, |_| {});
    assert!(sim.board.over() && heads(&sim) == [(Which::Trash, Says::Undo)] && sim.home.bins.mouth(Which::Trash)[0] == 180.0);
    // the App Store has one's own by a touch too
    let mut sim = Sim::new(&[], false);
    let (x, y) = sim.middle(2);
    sim.tap(x, y + 10.0);
    sim.frames(40, |_| {});
    sim.tap(FOOT_RIGHT.0, FOOT_RIGHT.1);
    assert_eq!(sim.did, [Out::Source("weather".into())]);
    fp::look::wear(fp::look::Settings::default());
}

/// On tile `i`, where it says nothing (points): between its name and its picture, at its left; on a flat one on its sign.
fn on_it(sim: &Sim, i: usize) -> (f32, f32) {
    let r = sim.home.tile_rect(i).unwrap();
    (r.x0 as f32 / SCALE + 30.0, r.y0 as f32 / SCALE + (r.height() as f32 / SCALE / 2.0).min(82.0))
}
/// The tile called `name`: its left upper corner on the glass and how large it is (points), and in which corner its handle is.
fn is(sim: &Sim, name: &str) -> ([f32; 4], f32) {
    let t = &sim.board.tiles[sim.board.tile(name).unwrap()];
    ([t.at[0].value, t.at[1].value - sim.board.sees(&sim.home), t.large[0].value, t.large[1].value].map(|v| v / SCALE), t.side)
}
/// Where a finger comes down on its handle.
fn handle(sim: &Sim, name: &str) -> (f32, f32) {
    let ([x, y, w, h], side) = is(sim, name);
    (if side < 0.0 { x + 11.0 } else { x + w - 11.0 }, y + h - 11.0)
}
/// Where that is on the glass (device px), with all of it.
fn handle_box(sim: &Sim, name: &str) -> Rect {
    let ([x, y, w, h], side) = is(sim, name);
    let (x0, y1) = (px(if side < 0.0 { x } else { x + w - 24.0 }), px(y + h));
    Rect::new(x0, y1 - 48, x0 + 48, y1)
}
/// Tile `i` is held for a moment and let go: it is about that one.
fn chosen(sim: &mut Sim, i: usize) -> String {
    let (x, y) = sim.middle(i);
    sim.board.lifts(i, (0.976, 0.0), (px(x), px(y.min(790.0))), Trail::new(px(x), px(y.min(790.0)), 0), &mut sim.home, &sim.s, sim.now);
    sim.frames(20, |_| {});
    sim.finger(TOUCH_UP, x, y.min(790.0));
    sim.frames(50, |_| {});
    sim.s.apps[i].name.clone()
}
/// Where every tile stands: its row, its column, and how large it is.
fn places(sim: &Sim) -> Vec<(String, (usize, usize, (usize, usize)))> {
    let mut all: Vec<_> = sim.s.apps.iter().enumerate().map(|(i, a)| (a.name.clone(), sim.home.cell(i).map(|c| (c.row, c.column, c.dims())).unwrap())).collect();
    all.sort();
    all
}
fn index(sim: &Sim, name: &str) -> usize {
    sim.s.apps.iter().position(|a| a.name == name).unwrap()
}
/// (The owner, 28 December: "I actually think that actually tapping it just does that".) The one that was held gets the next of the four sizes with each tap: its corner goes there without a step, its name and its sign go with it, the
/// others make room, and none is ever seen to jump. It is kept, and all of it is Home at rest in the end; and after four of them it is as before.
#[test]
fn a_tap_on_the_one_it_is_about_goes_from_one_size_to_the_next() {
    let _held = fp::look::hold_worn();
    for looks in [&[][..], &[("appearance", "dark")]] {
        let night = !looks.is_empty();
        // (one at the left, one at the right, the first of all, and the last row)
        for i in [2, 3, 0, 9, 8] {
            let mut sim = Sim::new(looks, false);
            sim.frames(2, |_| {});
            let name = chosen(&mut sim, i);
            let (order, before) = (sim.names().join(" "), places(&sim));
            for size in [TileSize::Flat, TileSize::Full, TileSize::Quarter, TileSize::Half] {
                let at = on_it(&sim, index(&sim, &name));
                assert!((60.0..CLEAR - 20.0).contains(&at.1), "{name}: it can be reached: {at:?}");
                let from = is(&sim, &name).0;
                sim.did.clear();
                let seen = |sim: &Sim| sim.board.tiles.iter().map(|t| (t.name.clone(), t.at[0].value, t.at[1].value - sim.board.sees(&sim.home))).collect::<Vec<_>>();
                let mut was = seen(&sim);
                sim.tap(at.0, at.1);
                assert_eq!(sim.did, [Out::Other(name.clone())]);
                let mut ways = vec![from];
                sim.blind = true;
                sim.frames(60, |sim| {
                    ways.push(is(sim, &name).0);
                    // nothing jumps, not even where Home has other rows now
                    let now = seen(sim);
                    for (a, b) in was.iter().zip(&now) {
                        assert!((a.1 - b.1).hypot(a.2 - b.2) < 110.0, "{name}: {} jumps from {:?} to {:?}", a.0, (a.1, a.2), (b.1, b.2));
                    }
                    was = now;
                });
                sim.blind = false;
                sim.frames(10, |_| {});
                // (with its weight, once a little past it: the owner, 28 December, "a nice physical feeling")
                for (n, to) in [2, 3].into_iter().zip(size.large()) {
                    let (from, way) = (from[n], ways.iter().map(|w| w[n]).collect::<Vec<_>>());
                    assert_eq!(*way.last().unwrap(), to);
                    let there = way.iter().position(|w| (w - to) * (to - from) >= 0.0).unwrap();
                    assert!(way[..=there].windows(2).all(|w| (w[1] - w[0]) * (to - from) >= 0.0), "never back on its way: {way:?}");
                    assert!(way.iter().all(|w| (w - to) * (to - from).signum() <= PAST + 0.05), "{way:?}");
                }
                assert!(sim.stands() && sim.board.rests(&sim.home), "{name}");
                let r = sim.home.tile_rect(index(&sim, &name)).unwrap();
                assert!(r.y0 >= 0 && r.y1 <= px(CLEAR) + 2, "{name}: all of it is in sight: {r:?}");
                // (what is on the glass is Home at rest, but for the foot and its handle)
                let mut rest = Canvas::new(W, H);
                let all = rest.bounds();
                sim.home.draw(&mut rest, &sim.fonts, &sim.s, all);
                let handle = handle_box(&sim, &name);
                let wrong = (90 * W..1360 * W).filter(|i| sim.c.px[*i] != rest.px[*i] && !handle.contains((i % W) as i32, (i / W) as i32)).count();
                assert_eq!(wrong, 0, "{name} at {size:?}");
                carrysim::shot(&sim.c, "HOLD_SHOTS", &format!("size-{}{name}-{size:?}", if night { "dark-" } else { "" }));
            }
            assert!(sim.home.layout.sizes.is_empty(), "a half again is what every tile is");
            assert_eq!((sim.names().join(" "), places(&sim)), (order, before), "{name}: and all of Home is as before");
        }
    }
    fp::look::wear(fp::look::Settings::default());
}

/// (The owner, 28 December: "I'm thinking we should maybe do this to control their size button like we did it for the control center".) The handle is seen in the corner of the one it is about, by day and in the dark. From each of the four
/// sizes that corner is pulled to each other one, down, to the side, or both at once: it is where the finger is, but near one of the sizes, where it is held; the corner across from it stays; the others make room as it falls in; and let go
/// it stands at exactly that size, and Home is what it would be if it were drawn anew. A tap there is a tap, and the tile is carried from anywhere else.
#[test]
fn its_corner_is_pulled_from_each_size_to_each_other_one() {
    let _held = fp::look::hold_worn();
    for (night, i) in [(false, 2), (true, 3), (false, 0), (false, 9), (true, 4)] {
        let mut sim = Sim::new(if night { &[("appearance", "dark")] } else { &[] }, false);
        sim.frames(2, |_| {});
        let name = chosen(&mut sim, i);
        let [quarter, half, flat, full] = TileSize::ALL;
        for size in [quarter, half, full, half, quarter, full, quarter, flat, full, flat, half, flat, quarter] {
            // (the handle is there, grey: told from its tile, and no ink yet)
            let (at, ink) = (handle_box(&sim, &name), fp::b().ink_1);
            let light = |c: violet::Color| (c >> 8 & 255) as i32;
            let plate = light(sim.c.get((at.x0 + at.x1) / 2, at.y0 + 2));
            let far = |sim: &Sim| (at.y0..at.y1 - 6).flat_map(|y| (at.x0 + 6..at.x1 - 6).map(move |x| (x, y))).map(|(x, y)| (light(sim.c.get(x, y)) - plate).abs()).max().unwrap();
            assert!((70..(light(ink) - plate).abs() - 60).contains(&far(&sim)), "{name}, night {night}: its handle is seen: {} of {}", far(&sim), (light(ink) - plate).abs());
            let (from, side) = is(&sim, &name);
            let (x, y) = handle(&sim, &name);
            let to = [0, 1].map(|n| size.large()[n] - from[n + 2]);
            let goes = (x + side * to[0], y + to[1]);
            let was = std::cell::Cell::new(from);
            let mut sizes = vec![sim.home.size(&name)];
            sim.did.clear();
            sim.finger(TOUCH_DOWN, x, y);
            sim.frames(1, |_| {});
            assert!(far(&sim) > (light(ink) - plate).abs() - 40, "{name}: in the same picture it is ink: {}", far(&sim));
            sim.blind = true;
            sim.drags(&[(x, y), goes], 34, |sim| {
                let now = is(sim, &name).0;
                // it goes with the finger, without a step, and the corner across from it does not move at all
                assert!((2..4).all(|n| (now[n] - was.get()[n]).abs() < 32.0), "{name}: {:?} {now:?}", was.get());
                let stays = |o: [f32; 4]| [if side < 0.0 { o[0] + o[2] } else { o[0] }, o[1]];
                assert!((0..2).all(|n| (stays(now)[n] - stays(was.get())[n]).abs() < 0.1), "{name}: the corner across stays: {:?} {now:?}", was.get());
                was.set(now);
                sizes.push(sim.home.size(&name));
            });
            sim.rests(goes, 20, |_| {});
            let now = is(&sim, &name).0;
            assert!((0..2).all(|n| (now[n + 2] - size.large()[n]).abs() < 1.5), "{name}: held at {size:?}: {now:?}");
            assert_eq!(sim.home.size(&name), size, "{name}");
            sizes.dedup();
            assert!(sizes.len() <= 3 && sim.did.is_empty(), "{name}: from one to the next: {sizes:?}");
            // (the others have made room by now)
            assert!(sim.board.tiles.iter().all(|t| t.name == name || t.far() < 0.5), "{name}: {size:?}");
            sim.finger(TOUCH_UP, goes.0, goes.1);
            sim.frames(60, |_| {});
            sim.blind = false;
            sim.frames(10, |_| {});
            assert_eq!(is(&sim, &name).0[2..], size.large());
            assert!(sim.stands() && sim.board.rests(&sim.home), "{name} at {size:?}");
            let r = sim.home.tile_rect(index(&sim, &name)).unwrap();
            assert!(r.y0 >= 0 && r.y1 <= px(CLEAR) + 2, "{name}: all of it is in sight: {r:?}");
            let mut rest = Canvas::new(W, H);
            let all = rest.bounds();
            sim.home.draw(&mut rest, &sim.fonts, &sim.s, all);
            let at = handle_box(&sim, &name);
            assert_eq!((90 * W..1360 * W).filter(|i| sim.c.px[*i] != rest.px[*i] && !at.contains((i % W) as i32, (i / W) as i32)).count(), 0, "{name} at {size:?}");
        }
        // a tap there is a tap; and the tile is carried from anywhere else
        let (x, y) = handle(&sim, &name);
        sim.did.clear();
        sim.tap(x, y);
        assert_eq!(sim.did, [Out::Other(name.clone())]);
        sim.frames(70, |_| {});
        let (x, y) = on_it(&sim, index(&sim, &name));
        sim.drags(&[(x, y), (x + 60.0, y)], 12, |sim| assert!(sim.board.pull.is_none()));
        assert!(sim.board.hand.is_some());
        sim.finger(TOUCH_UP, x, y);
        sim.frames(90, |_| {});
        assert!(sim.stands());
        // (it is over, and no handle is left)
        sim.board.end(&mut sim.home, &sim.s, sim.now);
        sim.frames(60, |_| {});
        assert!(sim.board.tiles.iter().all(|t| t.handle.value == 0.0));
    }
    fp::look::wear(fp::look::Settings::default());
}

/// Something one can feel: taken by the handle the tile answers in the same picture and sinks a little; at each size the corner gives a little and stays, however slowly it is pulled, until it is pulled out with a tick; it falls into the
/// next one with a tick; and what is let go, thrown or sent there by a tap is past its place once, by two points at the most, and there within half a second. No picture has a step in it that the finger did not make.
#[test]
fn a_corner_that_is_pulled_has_weight_and_is_felt_at_each_size() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], false);
    sim.blind = true;
    sim.frames(2, |_| {});
    let name = chosen(&mut sim, 2);
    let grip = |sim: &Sim| sim.board.tiles[sim.board.tile(&name).unwrap()].grip;
    let (from, y) = handle(&sim, &name);
    sim.finger(TOUCH_DOWN, from, y);
    sim.frames(12, |_| {});
    assert!(grip(&sim).has && grip(&sim).scale() < 0.992 && grip(&sim).bulge()[0] > 1.5, "it has the finger, and the corner goes after it");
    fp::feel::record(true);
    // slowly, up to the quarter, down to the half and out to all of it: a point in every picture
    let (mut was, mut felt, mut held) = (is(&sim, &name).0, Vec::new(), [0; 4]);
    let way = (1..=91).map(|k| (0.0, -k as f32)).chain((1..=91).map(|k| (0.0, k as f32 - 91.0))).chain((1..=182).map(|k| (k as f32, 0.0)));
    for (dx, dy) in way {
        sim.finger(TOUCH_MOVE, from + dx, y + dy);
        sim.frames(1, |_| {});
        felt.extend(fp::feel::take().into_iter().filter(|k| *k == "tick").map(|_| (dx, dy)));
        let now = is(&sim, &name).0;
        assert!((2..4).all(|n| (now[n] - was[n]).abs() < 7.0), "no step: {was:?} to {now:?} with the finger at {dx} {dy}");
        assert!((now[2] - (166.0 + dx)).abs() < 28.0 && (now[3] - (166.0 + dy)).abs() < 28.0, "never far from the finger: {now:?}");
        for (n, size) in TileSize::ALL.into_iter().enumerate() {
            held[n] += usize::from((now[2] - size.large()[0]).hypot(now[3] - size.large()[1]) < 4.2);
        }
        was = now;
    }
    assert!(held[0] > 30 && held[1] > 40 && held[3] > 14, "{held:?}");
    assert_eq!(felt.len(), 6, "out of one and into the next, three times: {felt:?}");
    sim.finger(TOUCH_UP, from + 182.0, y);
    sim.frames(60, |_| {});
    assert!(is(&sim, &name).0[2..] == TileSize::Full.large() && sim.stands() && grip(&sim).rests());
    // let go between two of them, still, slowly and thrown either way; and by a tap
    for (goes, frames, rests) in [((-60.0, 0.0), 20, 12), ((-110.0, 0.0), 20, 12), ((-60.0, 0.0), 7, 0), ((0.0, -50.0), 9, 0), ((0.0, 40.0), 5, 0), ((-90.0, -60.0), 9, 0), ((0.0, 0.0), 0, 0), ((0.0, 0.0), 0, 0), ((0.0, 0.0), 0, 0)] {
        let (x, y) = handle(&sim, &name);
        if frames == 0 {
            let (x, y) = on_it(&sim, index(&sim, &name));
            sim.tap(x, y);
        } else {
            sim.finger(TOUCH_DOWN, x, y);
            sim.frames(3, |_| {});
            for k in 1..=frames {
                let k = k as f32 / frames as f32;
                sim.finger(TOUCH_MOVE, x + goes.0 * k, y + goes.1 * k);
                sim.frames(1, |_| {});
            }
            sim.frames(rests, |_| {});
            sim.finger(TOUCH_UP, x + goes.0, y + goes.1);
        }
        let (start, end) = (is(&sim, &name).0, sim.home.size(&name).large());
        let (mut way, mut dip) = (vec![start], 1.0f32);
        sim.frames(40, |sim| { way.push(is(sim, &name).0); dip = dip.min(grip(sim).scale()); });
        for (n, end) in end.into_iter().enumerate() {
            let (start, way) = (start[n + 2], way.iter().map(|w| w[n + 2]).collect::<Vec<_>>());
            let past = way.iter().map(|w| (w - end) * (end - start).signum()).fold(0.0f32, f32::max);
            let what = format!("{goes:?} in {frames}: from {start} to {end}");
            assert!(past <= PAST + 0.05, "{what}: {past} past its place");
            let there = way.iter().rposition(|w| (w - end).abs() > 0.5).map_or(0, |k| k + 1);
            assert!(there <= 32, "{what}: there after {there} pictures");
            let turns = way.windows(3).filter(|w| (w[1] - w[0]) * (w[2] - w[1]) < 0.0 && (w[1] - end).abs() > 0.25).count();
            assert!(turns <= 2, "{what}: once past it and back: {way:?}");
        }
        assert!(frames == 0 || dip < 0.996, "it sinks under the finger that has its corner: {dip}");
        sim.frames(40, |_| {});
        assert!(sim.stands() && is(&sim, &name).0[2..] == end && grip(&sim).rests(), "{goes:?}");
    }
    fp::feel::record(false);
    fp::look::wear(fp::look::Settings::default());
}

/// In the moment it falls into another size the others set off for their places, all at once; each stays in its column, so none passes another one; and there are no more of them on their way than have to be.
#[test]
fn the_others_make_room_at_once_and_none_passes_another() {
    let _held = fp::look::hold_worn();
    for (i, by) in [(2usize, (170.0, 0.0)), (3, (-170.0, 0.0)), (2, (0.0, -85.0)), (3, (0.0, -85.0))] {
        let mut sim = Sim::new(&[], false);
        sim.blind = true;
        sim.frames(2, |_| {});
        let name = chosen(&mut sim, i);
        let (was, (x, y)) = (places(&sim), handle(&sim, &name));
        let mut first = None;
        let mut n = 0;
        let mut sees = |sim: &mut Sim| {
            n += 1;
            let of: Vec<_> = sim.board.tiles.iter().filter(|t| t.name != name).collect();
            // (but for the last one, which closes what is free at the end)
            assert!(of.iter().filter(|t| t.at[0].value != t.goal[0]).count() <= 1, "{name}: none leaves its column");
            if sim.home.size(&name) != TileSize::Half && first.is_none() {
                first = Some(n);
                assert!(of.iter().all(|t| t.at[1].value == t.goal[1] || t.at[1].moving()), "{name}: all of them set off");
            }
        };
        sim.drags(&[(x, y), (x + by.0, y + by.1)], 24, &mut sees);
        sim.rests((x + by.0, y + by.1), 40, &mut sees);
        sim.finger(TOUCH_UP, x + by.0, y + by.1);
        sim.frames(60, &mut sees);
        assert!(first.is_some() && sim.stands(), "{name}");
        let now = places(&sim);
        let others = |(a, b): &(&(String, (usize, usize, (usize, usize))), &(String, (usize, usize, (usize, usize))))| a.0 != name && !(a.1 .1 == b.1 .1 && a.1 .0.abs_diff(b.1 .0) <= 2);
        assert!(was.iter().zip(&now).filter(others).count() <= 1, "{name}: a row up or down: {now:?}");
    }
    // the lower one of two, pulled as high as the others: it stays under the finger, and gets the place of both as that lets go; the upper one goes behind it
    let mut sim = Sim::new(&[], false);
    sim.blind = true;
    for name in ["weather", "compass"] {
        sim.home.sized(name, TileSize::Quarter);
    }
    sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
    sim.board.begins(&mut sim.home, &sim.s, false);
    sim.frames(4, |_| {});
    let row = |sim: &Sim, name: &str| sim.home.cell(index(sim, name)).map(|c| (c.row, c.column)).unwrap();
    assert_eq!((row(&sim, "weather"), row(&sim, "compass")), ((2, 0), (3, 0)));
    let name = chosen(&mut sim, 3);
    let (from, (x, y)) = (is(&sim, &name).0, handle(&sim, &name));
    sim.drags(&[(x, y), (x, y + 85.0)], 24, |sim| assert_eq!(is(sim, &name).0[1], from[1], "it stays where it is seen"));
    sim.rests((x, y + 85.0), 30, |_| {});
    assert_eq!((name.as_str(), sim.home.size(&name), is(&sim, &name).0[1]), ("compass", TileSize::Half, from[1]));
    sim.finger(TOUCH_UP, x, y + 85.0);
    sim.frames(80, |_| {});
    assert!(sim.stands());
    assert_eq!((row(&sim, "compass"), row(&sim, "weather").1), ((2, 0), 0), "{:?}", places(&sim));
    fp::look::wear(fp::look::Settings::default());
}

/// (The owner's phone, 28 December: Settings, as wide as the glass, pulled to half of that, was two rows higher at once, beside another, and Home had slid down under the finger.) Home as it was there, seen at its lower end: the
/// one whose corner is pulled stays in its row and at its height as long as a finger has it, whichever size it gets; and pulled back all of Home is as one saw it before.
#[test]
fn the_one_that_is_pulled_stays_under_the_finger() {
    let _held = fp::look::hold_worn();
    fp::look::wear(fp::look::Settings::default());
    for which in 3..9 {
        let mut sim = Sim::new(&[], false);
        sim.blind = true;
        for i in 3..6 {
            let name = sim.s.apps[i].name.clone();
            sim.home.sized(&name, TileSize::Full);
        }
        sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
        sim.home.scroll = sim.home.max_scroll();
        sim.board.begins(&mut sim.home, &sim.s, false);
        sim.frames(4, |_| {});
        let name = sim.s.apps[which].name.clone();
        let (x, y) = sim.middle(which);
        if !(100.0..680.0).contains(&y) {
            continue;
        }
        sim.board.lifts(which, (0.976, 0.0), (px(x), px(y)), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
        sim.frames(20, |_| {});
        sim.finger(TOUCH_UP, x, y);
        sim.frames(60, |_| {});
        let (was, own) = (places(&sim), sim.home.size(&name));
        let on_glass = |sim: &Sim| { let t = &sim.board.tiles[sim.board.tile(&name).unwrap()]; (t.at[1].value - sim.board.sees(&sim.home), t.goal[1] - px(sim.home.scroll) as f32) };
        let ((from, y), side, high) = (handle(&sim, &name), is(&sim, &name).1, on_glass(&sim));
        let mut widths = std::collections::HashSet::new();
        let [there, on] = if side < 0.0 { [330.0, 20.0] } else { [40.0, 345.0] };
        sim.drags(&[(from, y), (there, y + 3.0), (from, y - 86.0), (on, y), (from, y + 3.0)], 40, |sim| {
            assert_eq!(on_glass(sim), high, "{name}: it stays at its height under the finger");
            widths.insert(format!("{:?}", sim.home.size(&name)));
        });
        sim.rests((from, y + 3.0), 20, |sim| assert_eq!(on_glass(sim), high, "{name}: and while that rests"));
        assert!(widths.len() >= 2, "{name}: {widths:?}");
        assert_eq!((sim.home.size(&name), places(&sim)), (own, was.clone()), "{name}: back where it was taken all of Home is as before");
        sim.finger(TOUCH_UP, from, y + 3.0);
        sim.frames(70, |_| {});
        assert!(sim.stands() && places(&sim) == was && sim.home.stays.is_none(), "{name}");
        // (let go at another width, and pulled back to its own with a second pull: Home is as it was before the first)
        let other = if own == TileSize::Full { TileSize::Half } else { TileSize::Full };
        for wants in [other, own] {
            let ((x, y), side) = (handle(&sim, &name), is(&sim, &name).1);
            let to = x + side * (wants.large()[0] - sim.home.size(&name).large()[0]);
            sim.drags(&[(x, y), (to, y + 3.0)], 30, |_| {});
            sim.finger(TOUCH_UP, to, y + 3.0);
            sim.frames(80, |_| {});
            assert!(sim.stands() && sim.home.size(&name) == wants, "{name}");
        }
        assert_eq!((sim.home.size(&name), places(&sim)), (own, was.clone()), "{name}: with two pulls, too");
        sim.board.end(&mut sim.home, &sim.s, sim.now);
    }
}

/// A finger that goes on from the one it is about has it in the hand, and its width stays. Tiles of all widths are carried and dropped among each other:
/// they come to stand, each where the order says, and a finger that rests moves them once.
#[test]
fn tiles_of_all_widths_are_carried_like_any_other() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], false);
    sim.blind = true;
    for name in ["music", "compass", "notes", "calculator", "health", "health"] {
        sim.home.sized(name, sim.home.size(name).next());
    }
    sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
    sim.board.begins(&mut sim.home, &sim.s, false);
    sim.frames(4, |_| {});
    carrysim::shot(&sim.c, "HOLD_SHOTS", "mixed");
    let n = sim.names().len();
    for from in 1..n {
        for to in 1..n {
            let (a, b) = (sim.middle(from), sim.middle(to));
            if from == to || a.1 > 640.0 || b.1 > 620.0 {
                continue;
            }
            sim.drags(&[a, b], 8, |_| {});
            let (mut orders, mut was) = (0, sim.names().join(" "));
            sim.rests(b, 90, |sim| {
                let now = sim.names().join(" ");
                orders += usize::from(now != was);
                was = now;
            });
            assert!(orders <= 1, "{from} to {to}: {orders} times");
            sim.finger(TOUCH_UP, b.0, b.1);
            sim.frames(70, |_| {});
            assert!(sim.stands() && sim.names().len() == n, "{from} to {to}");
        }
    }
    // from the one it is about
    let mut sim = Sim::new(&[], false);
    sim.blind = true;
    let (x, y) = sim.middle(4);
    sim.tap(x, y + 10.0);
    sim.frames(30, |_| {});
    let at = on_it(&sim, 4);
    sim.finger(TOUCH_DOWN, at.0, at.1);
    sim.frames(10, |_| {});
    for k in 1..=6 {
        sim.finger(TOUCH_MOVE, at.0 - 8.0 * k as f32, at.1 - 10.0 * k as f32);
        sim.frames(1, |_| {});
    }
    assert!(sim.board.hand.as_ref().is_some_and(|h| h.name == "notes"));
    sim.finger(TOUCH_UP, at.0 - 48.0, at.1 - 60.0);
    sim.frames(60, |_| {});
    assert!(sim.did.iter().all(|d| *d == Out::Moved) && sim.stands() && sim.home.layout.sizes.is_empty(), "{:?}", sim.did);
    // a list has one width
    let mut sim = Sim::new(&[("home", "index")], false);
    sim.blind = true;
    let (x, y) = sim.middle(3);
    sim.tap(x, y);
    sim.tap(x, y);
    assert_eq!(sim.did, [Out::Name("compass".into())]);
    fp::look::wear(fp::look::Settings::default());
}

/// (The owner's phone, 28 December.) A tile as wide as the glass is put before two that stand beside each other, and behind them again, wherever the finger has it; and none of the others changes its place but those.
#[test]
fn a_wide_one_goes_before_two_and_behind_them() {
    let _held = fp::look::hold_worn();
    fp::look::wear(fp::look::Settings::default());
    for side in [-110.0, 0.0, 110.0] {
        let mut sim = Sim::new(&[], false);
        sim.blind = true;
        let wide = sim.s.apps[4].name.clone();
        sim.home.sized(&wide, TileSize::Full);
        sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
        sim.board.begins(&mut sim.home, &sim.s, false);
        sim.frames(4, |_| {});
        let ix = |sim: &Sim, name: &str| sim.s.apps.iter().position(|a| a.name == name).unwrap();
        let row = |sim: &Sim, name: &str| sim.home.cell(ix(sim, name)).unwrap().row;
        let seen = |sim: &Sim| Board::as_read(&sim.home, &sim.s).iter().map(|a| a.name.clone()).collect::<Vec<_>>();
        let (before, at) = (seen(&sim), row(&sim, &wide));
        let pair: Vec<String> = sim.s.apps.iter().filter(|a| row(&sim, &a.name) == at - 2).map(|a| a.name.clone()).collect();
        assert_eq!(pair.len(), 2);
        let mut carry = |sim: &mut Sim, by: f32| {
            let (x, y) = sim.middle(ix(sim, &wide));
            sim.drags(&[(x + side, y), (x + side, y + by)], 14, |_| {});
            sim.rests((x + side, y + by), 60, |_| {});
            sim.finger(TOUCH_UP, x + side, y + by);
            sim.frames(80, |_| {});
            assert!(sim.stands());
        };
        let high = (sim.home.tile_rect(ix(&sim, &wide)).unwrap().y0 - sim.home.tile_rect(ix(&sim, &pair[0])).unwrap().y0) as f32 / SCALE;
        carry(&mut sim, -high);
        assert!(row(&sim, &wide) < row(&sim, &pair[0]) && row(&sim, &pair[0]) == row(&sim, &pair[1]), "{side}: {:?}", seen(&sim));
        carry(&mut sim, high);
        assert_eq!(seen(&sim), before, "{side}: and back");
    }
}

/// A touch on its name gives it another one; on the rest of it another width; the first one on another tile chooses that, wherever it is, and does nothing else. Where nothing is, it is enough. A tap is a tap: what is touched does not come into the hand.
#[test]
fn a_tap_is_a_tap() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], false);
    let (x, y) = sim.middle(3);
    // (the first touch says that it is about this one)
    sim.tap(x - 30.0, y - 50.0);
    assert!(sim.did.is_empty() && sim.board.chosen.as_deref() == Some("compass") && sim.home.layout.sizes.is_empty());
    sim.tap(x - 30.0, y - 50.0);
    assert_eq!(sim.did, [Out::Name("compass".into())], "its name");
    // (beside its name it is the width; and on another one nothing again)
    for (dx, dy) in [(55.0, -50.0), (-30.0, 50.0)] {
        sim.tap(x + dx, y + dy);
        assert_eq!(sim.did.last(), Some(&Out::Other("compass".into())));
        sim.frames(60, |_| {});
        sim.home.layout.sizes.clear();
        sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
        sim.board.begins(&mut sim.home, &sim.s, false);
        sim.board.chosen = Some("compass".into());
    }
    sim.did.clear();
    let ((a, b), (x, y)) = (sim.middle(index(&sim, "notes")), sim.middle(index(&sim, "compass")));
    sim.tap(a, b);
    assert!(sim.did.is_empty() && sim.board.chosen.as_deref() == Some("notes"));
    sim.tap(x, y);
    assert!(sim.did.is_empty() && sim.board.chosen.as_deref() == Some("compass") && sim.home.layout.sizes.is_empty());
    sim.finger(TOUCH_DOWN, x, y);
    sim.finger(TOUCH_MOVE, x + 3.0, y - 3.0);
    assert!(sim.board.hand.as_ref().is_some_and(|h| h.went < gesture::SLOP), "it goes with a finger that trembles");
    sim.finger(TOUCH_UP, x + 3.0, y - 3.0);
    assert_eq!(sim.did.len(), 1, "and that is a tap all the same: {:?}", sim.did);
    // (one that stays on it longer than for a tap has only held it)
    sim.frames(60, |_| {});
    let (x, y) = sim.middle(index(&sim, "compass"));
    sim.finger(TOUCH_DOWN, x, y);
    sim.frames(30, |_| {});
    sim.finger(TOUCH_UP, x, y);
    sim.frames(60, |_| {});
    assert!(sim.did.len() == 1 && sim.stands());
    sim.tap(180.0, 300.0);
    assert_eq!(sim.did.last(), Some(&Out::Ends));
    let mut k = 0;
    while !sim.board.over() {
        sim.frames(1, |_| {});
        k += 1;
        assert!(k < 90);
    }
    fp::look::wear(fp::look::Settings::default());
}

/// Held near to the foot of the glass, Home goes on under the tile, and nothing gives way meanwhile; the tile stays under the finger.
#[test]
fn home_goes_on_under_a_tile_that_is_held_at_its_end() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], false);
    sim.blind = true;
    for k in 0..10 {
        sim.installed.push(App { name: format!("app{k}"), title: format!("App {k}") });
    }
    sim.s.apps = sim.installed.clone();
    sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
    sim.board.changes(&mut sim.home, &sim.s, sim.now);
    let (n, max) = (sim.names().len(), sim.home.max_scroll());
    assert!(n == 20 && max > 600.0);
    let mut order: Option<Vec<String>> = None;
    sim.drags(&[sim.middle(4), (180.0, 672.0)], 14, |_| {});
    let under = |sim: &Sim| {
        let (h, t) = (sim.board.hand.as_ref().unwrap(), &sim.board.tiles[sim.board.tile("notes").unwrap()]);
        let far = (t.at[0].value - (h.at.0 - h.grab.0) as f32).hypot(t.at[1].value - (px(sim.home.scroll) + h.at.1 - h.grab.1) as f32);
        assert!(far < 1.0, "{far}");
    };
    let (mut was, mut speeds) = (0.0, Vec::new());
    sim.rests((180.0, 672.0), 150, |sim| {
        under(sim);
        speeds.push(sim.home.scroll - was);
        was = sim.home.scroll;
        // (while Home goes nobody gives way: they stand as they stood as that began)
        if sim.home.scroll < max && speeds.last() != Some(&0.0) {
            assert_eq!(sim.names(), *order.get_or_insert_with(|| sim.names().iter().map(|n| n.to_string()).collect::<Vec<_>>()));
        }
    });
    assert!(speeds[..6].iter().all(|v| *v == 0.0), "a tile that only comes past does not set it going: {speeds:?}");
    assert!(speeds.windows(2).filter(|w| w[1] > 0.0).all(|w| w[1] - w[0] < 2.1), "its speed comes and goes softly: {speeds:?}");
    assert_eq!(sim.home.scroll, max, "to its end");
    sim.finger(TOUCH_UP, 180.0, 600.0);
    sim.frames(60, |_| {});
    assert!(sim.stands());
    fp::look::wear(fp::look::Settings::default());
}

/// A finger on a tile never pushes Home, however fast it is and whichever way it goes: it has the tile. Beside the tiles Home goes with it, and on by itself; a touch on a tile stops that and has the tile, and one that lifts again was no tap.
#[test]
fn a_finger_on_a_tile_has_the_tile_and_one_beside_them_has_home() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], false);
    sim.blind = true;
    sim.frames(30, |_| {});
    let (before, max) = (sim.names().join(" "), sim.home.max_scroll());
    assert!(max > 100.0, "{max}");
    let pushes = |sim: &mut Sim, x: f32, by: f32| {
        sim.finger(TOUCH_DOWN, x, 500.0);
        sim.frames(1, |_| {});
        for k in 1..=5 {
            sim.finger(TOUCH_MOVE, x + 1.0, 500.0 + by * k as f32);
            sim.frames(1, |_| {});
        }
        assert_eq!((sim.board.hand.is_some(), sim.board.rolls.is_some()), (x > 12.0, x < 12.0), "at {x}");
        sim.finger(TOUCH_UP, x + 1.0, 500.0 + by * 5.0);
    };
    for by in [-12.0, 2.0, 30.0, -3.0] {
        pushes(&mut sim, 100.0, by);
        sim.frames(60, |_| {});
        assert!(sim.home.scroll == 0.0 && sim.stands() && sim.did.iter().all(|d| *d == Out::Moved), "{by}");
    }
    sim.did.clear();
    let order = sim.names().join(" ");
    pushes(&mut sim, 5.0, -12.0);
    let (mut was, mut far) = (sim.home.scroll, Vec::new());
    assert!(was > 30.0, "with the finger: {was}");
    sim.frames(20, |sim| {
        far.push(sim.home.scroll - was);
        was = sim.home.scroll;
    });
    assert!(far.iter().all(|d| *d >= 0.0) && far.iter().sum::<f32>() > 10.0, "and on by itself: {far:?}");
    // a finger that comes down stops it
    sim.finger(TOUCH_DOWN, 100.0, 300.0);
    sim.frames(4, |_| {});
    let stands = sim.home.scroll;
    assert!(sim.board.hand.is_some());
    sim.finger(TOUCH_UP, 100.0, 300.0);
    sim.frames(30, |sim| assert_eq!(sim.home.scroll, stands));
    assert!(sim.did.is_empty() && sim.names().join(" ") == order && sim.board.rolls.is_none(), "{:?} {before}", sim.did);
    // back to its beginning, where it stops
    (0..4).for_each(|_| {
        pushes(&mut sim, 5.0, 30.0);
        sim.frames(40, |_| {});
    });
    sim.frames(120, |_| {});
    assert!(sim.home.scroll == 0.0 && sim.board.rolls.is_none() && sim.did.is_empty() && sim.stands());
    fp::look::wear(fp::look::Settings::default());
}

/// Two fingers have Home, wherever they come down, and nothing is taken along; the first of them that has carried a tile somewhere keeps that, and Home goes under it with the other. The phone hands the touch from a finger that rests to one that
/// comes (`TOUCH_UP`, `TOUCH_DOWN`), and says of each of them where it is just after that (`MT_…`): so the first one is no tap. Alone a finger is a tap, in the moment it lifts.
#[test]
fn two_fingers_have_home() {
    use violet::device::{MT_DOWN, MT_MOVE, MT_UP};
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], false);
    sim.blind = true;
    let (x, y) = sim.middle(2);
    let (order, chosen) = (sim.names().join(" "), chosen(&mut sim, 3));
    let on = |sim: &Sim| (sim.board.hand.as_ref().map(|h| h.name.clone()), sim.board.chosen.clone());
    // the first one, and the other a moment later beside it
    sim.finger(TOUCH_DOWN, x, y);
    sim.finger_of(MT_DOWN, 0, x, y, 1);
    sim.frames(3, |_| {});
    assert_eq!(on(&sim), (Some("weather".into()), Some("weather".into())));
    sim.finger(TOUCH_UP, x, y);
    sim.finger(TOUCH_DOWN, x + 100.0, y);
    sim.finger_of(MT_DOWN, 1, x + 100.0, y, 2);
    assert!(sim.did.is_empty() && on(&sim) == (None, Some(chosen.clone())), "nothing was touched: {:?} {:?}", sim.did, on(&sim));
    for k in 1..=10 {
        let y = y - 9.0 * k as f32;
        sim.finger(TOUCH_MOVE, x + 100.0, y);
        sim.finger_of(MT_MOVE, 0, x, y, 2);
        sim.finger_of(MT_MOVE, 1, x + 100.0, y, 2);
        sim.frames(1, |_| {});
        assert!(on(&sim).0.is_none());
    }
    assert!((70.0..=90.0).contains(&sim.home.scroll), "with them: {}", sim.home.scroll);
    sim.finger_of(MT_UP, 0, x, y - 90.0, 1);
    sim.finger(TOUCH_UP, x + 100.0, y - 90.0);
    sim.finger_of(MT_UP, 1, x + 100.0, y - 90.0, 0);
    let was = sim.home.scroll;
    sim.frames(80, |_| {});
    assert!(sim.home.scroll > was && sim.did.is_empty() && sim.stands() && sim.names().join(" ") == order && sim.board.chosen == Some(chosen), "and on by itself: {was} {}", sim.home.scroll);
    // a tap, where the phone says of all fingers where they are
    let (x, y) = sim.middle(3);
    let y = y + 20.0;
    sim.finger(TOUCH_DOWN, x, y);
    sim.finger_of(MT_DOWN, 0, x, y, 1);
    sim.frames(4, |_| {});
    sim.finger(TOUCH_UP, x, y);
    assert!(sim.did.is_empty());
    sim.finger_of(MT_UP, 0, x, y, 0);
    assert_eq!(sim.did, [Out::Other("compass".into())]);
    sim.frames(60, |_| {});
    // one carries, the other moves Home under it
    let mut sim = Sim::new(&[], false);
    sim.blind = true;
    sim.frames(2, |_| {});
    let (x, y) = sim.middle(2);
    sim.finger(TOUCH_DOWN, x, y);
    sim.finger_of(MT_DOWN, 0, x, y, 1);
    for k in 1..=8 {
        sim.finger(TOUCH_MOVE, x + 5.0 * k as f32, y);
        sim.finger_of(MT_MOVE, 0, x + 5.0 * k as f32, y, 1);
        sim.frames(1, |_| {});
    }
    sim.finger_of(MT_DOWN, 1, 300.0, 600.0, 2);
    let is = |sim: &Sim| { let t = &sim.board.tiles[sim.board.tile("weather").unwrap()]; [t.at[0].value, t.at[1].value - sim.board.sees(&sim.home)] };
    let held = is(&sim);
    for k in 1..=10 {
        sim.finger_of(MT_MOVE, 1, 300.0, 600.0 - 10.0 * k as f32, 2);
        sim.frames(1, |_| {});
        assert_eq!(is(&sim), held, "it stays under its finger");
    }
    assert_eq!(sim.home.scroll, 100.0);
    sim.finger_of(MT_UP, 1, 300.0, 500.0, 1);
    sim.finger(TOUCH_MOVE, x + 60.0, y);
    assert!((is(&sim)[0] - held[0] - 40.0).abs() < 0.1, "and goes on with it");
    sim.finger(TOUCH_UP, x + 60.0, y);
    sim.finger_of(MT_UP, 0, x + 60.0, y, 0);
    sim.frames(60, |_| {});
    assert!(sim.stands() && sim.did.iter().all(|d| *d == Out::Moved), "{:?}", sim.did);
    fp::look::wear(fp::look::Settings::default());
}

/// What was drawn for it is given back one picture at a time, and all of it.
#[test]
fn its_pictures_go_one_after_the_other() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], false);
    chosen(&mut sim, 3);
    let all = sim.board.tiles.iter().flat_map(|t| &t.looks).flatten().count();
    assert!(all > sim.board.tiles.len(), "one of them in all of its sizes: {all}");
    sim.board.forget();
    assert_eq!((sim.board.tiles.len(), 1 + (0..100).take_while(|_| sim.board.gives_back()).count()), (0, all));
    assert!(!sim.board.gives_back());
    fp::look::wear(fp::look::Settings::default());
}

/// Up from the foot of the glass is enough, as it is everywhere; not out of the trash that has something, which gives that back.
#[test]
fn up_from_the_foot_ends_it() {
    let _held = fp::look::hold_worn();
    for x in [20.0, 180.0, 340.0] {
        let mut sim = Sim::new(&[], false);
        sim.frames(30, |_| {});
        sim.finger(TOUCH_DOWN, x, 795.0);
        for k in 1..=6 {
            sim.finger(TOUCH_MOVE, x, 795.0 - 14.0 * k as f32);
            sim.frames(1, |_| {});
        }
        sim.finger(TOUCH_UP, x, 711.0);
        assert_eq!(sim.did, [Out::Ends], "from {x}");
        sim.frames(60, |_| {});
        assert!(sim.board.over() && sim.stands());
    }
}

/// Everything comes to rest without a step: of all the pictures of a tile that is let go, of those that give way and of one that comes out of the trash, the last is as good as the one before it, and nothing goes past its
/// place by a pixel and back.
#[test]
fn nothing_shifts_as_it_comes_to_rest() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], false);
    let (a, b) = (sim.middle(2), sim.middle(5));
    sim.drags(&[a, b], 10, |_| {});
    sim.rests(b, 60, |_| {});
    let mut before = Canvas::new(W, H);
    let settles = |sim: &mut Sim, before: &mut Canvas, what: &str| {
        let mut steps = Vec::new();
        let mut k = 0;
        while k == 0 || !sim.stands() || sim.home.bins.moving() {
            before.copy_rows(&sim.c, 0, H as i32);
            sim.frames(1, |_| {});
            let far = before.px.iter().zip(sim.c.px.iter()).map(|(a, b)| (0..3).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap()).max().unwrap();
            steps.push(far);
            k += 1;
            assert!(k < 200, "{what}");
        }
        assert!(*steps.last().unwrap() <= 12, "{what}: the last picture is another than the one before: {steps:?}");
    };
    sim.finger(TOUCH_UP, b.0, b.1);
    settles(&mut sim, &mut before, "let go");
    sim.drags(&[sim.middle(3), FOOT_LEFT], 20, |_| {});
    sim.finger(TOUCH_UP, FOOT_LEFT.0, FOOT_LEFT.1);
    sim.frames(20, |_| {});
    settles(&mut sim, &mut before, "thrown away");
    sim.tap(FOOT_ALONE.0, FOOT_ALONE.1);
    settles(&mut sim, &mut before, "back again");
    fp::look::wear(fp::look::Settings::default());
}

/// After all of it (`calm`): the foot has the trash alone, and it is over once everything stands.
#[test]
fn one_goes_and_comes_back_and_it_is_over() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[], true);
    let before: Vec<String> = sim.names().iter().map(|n| n.to_string()).collect();
    let does = |sim: &mut Sim, out: Out| {
        sim.board.does(out, &mut sim.home, &mut sim.s, &mut sim.throws, &sim.installed, 0, sim.now);
        let mut k = 0;
        while !sim.board.over() {
            sim.frames(1, never_three);
            k += 1;
            assert!(k < 90, "it is over");
        }
    };
    does(&mut sim, Out::Thrown("weather".into()));
    assert!(!sim.names().contains(&"weather") && sim.home.bins.has);
    sim.board.begins(&mut sim.home, &sim.s, true);
    does(&mut sim, Out::Back(None));
    assert_eq!(sim.names(), before);
    fp::look::wear(fp::look::Settings::default());
}

/// Somebody who wants nothing to move: everything is where it belongs with the next picture.
#[test]
fn without_movement_all_of_it_is_there_at_once() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[("reduce", "on")], false);
    sim.frames(2, |_| {});
    assert!(!sim.home.bins.moving() && !sim.home.bins.shown(), "it is about none of them yet");
    let (a, b) = (sim.middle(2), sim.middle(5));
    sim.drags(&[a, b], 3, |_| {});
    sim.rests(b, 14, |_| {});
    assert!(sim.names()[5] == "weather" && sim.boxes().iter().all(|t| t.2 == Over::Rest));
    sim.finger(TOUCH_UP, b.0, b.1);
    sim.frames(2, |_| {});
    assert!(sim.stands() && sim.board.rests(&sim.home) && sim.home.bins.shown() && !sim.home.bins.moving());
    fp::look::wear(fp::look::Settings::default());
}

/// The owner, 28 December: "what is this wiggling, that's super weird". While nobody touches it every picture is the one before it, to the pixel, and none is asked for (`rests`): held and let go, carried, thrown away and back,
/// with a name or a look that is another; light, dark and as a list. And nothing is left undrawn for that: once it rests, one more picture would be the same.
#[test]
fn nothing_moves_and_nothing_is_drawn_while_nobody_touches_it() {
    let _held = fp::look::hold_worn();
    for looks in [&[][..], &[("appearance", "dark")], &[("home", "index")], &[("reduce", "on")], &[("searchBar", "always")]] {
        let mut sim = Sim::new(looks, false);
        let rests = |sim: &mut Sim, what: &str| {
            let mut k = 0;
            while !sim.board.rests(&sim.home) {
                sim.frames(1, |_| {});
                k += 1;
                assert!(k < 90, "{looks:?}, {what}: it comes to rest");
            }
            let was = sim.c.px.to_vec();
            sim.frames(40, |sim| assert!(sim.board.rests(&sim.home) && sim.c.px[..] == was[..], "{looks:?}, {what}: nothing moves"));
        };
        rests(&mut sim, "it has begun");
        let (a, b) = (sim.middle(2), sim.middle(1));
        sim.finger(TOUCH_DOWN, a.0, a.1);
        assert!(!sim.board.rests(&sim.home), "a finger is on it");
        sim.finger(TOUCH_UP, a.0, a.1);
        rests(&mut sim, "touched");
        sim.drags(&[a, b], 10, |sim| assert!(!sim.board.rests(&sim.home)));
        sim.rests(b, 30, |_| {});
        sim.finger(TOUCH_UP, b.0, b.1);
        rests(&mut sim, "carried");
        sim.board.does(Out::Thrown("weather".into()), &mut sim.home, &mut sim.s, &mut sim.throws, &sim.installed, 0, sim.now);
        rests(&mut sim, "thrown away");
        sim.board.does(Out::Back(None), &mut sim.home, &mut sim.s, &mut sim.throws, &sim.installed, 0, sim.now);
        rests(&mut sim, "back again");
        let was = sim.c.px.to_vec();
        sim.home.layout.rename("missions", "Work", "Missions");
        sim.board.renew(Some("missions"));
        assert!(!sim.board.rests(&sim.home));
        rests(&mut sim, "with another name");
        assert!(sim.c.px[..] != was[..], "{looks:?}: the name is there");
        sim.home.layout.rename("missions", "Missions", "Missions");
        // (and it ends from there)
        sim.board.does(Out::Ends, &mut sim.home, &mut sim.s, &mut sim.throws, &sim.installed, 0, sim.now);
        assert!(!sim.board.rests(&sim.home));
        sim.frames(60, |_| {});
        assert!(sim.board.over());
    }
    fp::look::wear(fp::look::Settings::default());
}

/// What stands on Home's page beside its tiles stays there while they are moved, and goes with them.
#[test]
fn what_stands_over_the_tiles_stays() {
    let _held = fp::look::hold_worn();
    let mut sim = Sim::new(&[("searchBar", "always")], false);
    assert!(sim.home.has_more_than_tiles());
    sim.frames(40, |_| {});
    let mut rest = Canvas::new(W, H);
    let all = rest.bounds();
    sim.home.bare = true;
    sim.home.draw(&mut rest, &sim.fonts, &sim.s, all);
    sim.home.bare = false;
    let field = bento::field();
    // (the first row of tiles begins two points over its end)
    for y in (field.y0..field.y1 - 8).step_by(3) {
        for x in (field.x0..field.x1).step_by(3) {
            assert_eq!(sim.c.get(x, y), rest.get(x, y), "{x} {y} of {field:?}");
        }
    }
    fp::look::wear(fp::look::Settings::default());
}

/// For the eye: HOLD_SHOTS=dir FILM=light writes every picture of all of it (or `dark`, or `list`).
#[test]
fn films() {
    if std::env::var("HOLD_SHOTS").is_err() {
        return;
    }
    let _held = fp::look::hold_worn();
    let which = std::env::var("FILM").unwrap_or_default();
    for (name, looks) in [("light", &[][..]), ("dark", &[("appearance", "dark")]), ("list", &[("home", "index")])].into_iter().filter(|f| f.0 == which) {
        let mut sim = Sim::new(looks, false);
        sim.film = Some(("HOLD_SHOTS", format!("board-{name}"), 0));
        sim.frames(50, |_| {});
        let (from, to) = (sim.middle(4), sim.middle(3));
        sim.drags(&[from, to], 22, |_| {});
        sim.rests(to, 40, |_| {});
        sim.finger(TOUCH_UP, to.0, to.1);
        sim.frames(30, |_| {});
        sim.drags(&[sim.middle(2), FOOT_RIGHT], 34, |_| {});
        sim.rests(FOOT_RIGHT, 10, |_| {});
        sim.finger(TOUCH_UP, FOOT_RIGHT.0, FOOT_RIGHT.1);
        sim.frames(40, |_| {});
        sim.drags(&[sim.middle(5), FOOT_LEFT], 34, |_| {});
        sim.rests(FOOT_LEFT, 10, |_| {});
        sim.finger(TOUCH_UP, FOOT_LEFT.0, FOOT_LEFT.1);
        sim.frames(60, |_| {});
        sim.tap(FOOT_ALONE.0, FOOT_ALONE.1);
        sim.frames(60, |_| {});
        sim.tap(180.0, 300.0);
        while !sim.board.over() {
            sim.frames(1, |_| {});
        }
    }
    fp::look::wear(fp::look::Settings::default());
}

/// Films for the canvas (984 to 987): HOLD_SHOTS=dir FILM=corner, a tile pulled at its corner through its three sizes and one at the right edge, light or dark (DARK=1); or FILM=foot, what can be done with one's own app, one that is on GitHub, one
/// somebody else made and one that has to stay.
#[test]
fn films_of_the_corner_and_the_foot() {
    let which = std::env::var("FILM").unwrap_or_default();
    if std::env::var("HOLD_SHOTS").is_err() || !matches!(which.as_str(), "corner" | "foot") {
        return;
    }
    let _held = fp::look::hold_worn();
    let night = std::env::var("DARK").is_ok();
    let mut sim = Sim::new(if night { &[("appearance", "dark")] } else { &[] }, false);
    sim.film = Some(("HOLD_SHOTS", format!("{which}{}", if night { "-night" } else { "" }), 0));
    sim.frames(24, |_| {});
    let holds = |sim: &mut Sim, name: &str, frames: u32| {
        let i = index(sim, name);
        let (x, y) = sim.middle(i);
        sim.board.lifts(i, (0.976, 0.0), (px(x), px(y)), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
        sim.frames(frames, |_| {});
        sim.finger(TOUCH_UP, x, y);
    };
    if which == "foot" {
        for name in ["compass", "weather", "settings"] {
            holds(&mut sim, name, 30);
            sim.frames(70, |_| {});
        }
        fp::look::wear(fp::look::Settings::default());
        return;
    }
    holds(&mut sim, "weather", 20);
    sim.frames(40, |_| {});
    let pull = |sim: &mut Sim, name: &str, way: &[(f32, f32)], frames: u32| {
        let (x, y) = handle(sim, name);
        let way: Vec<_> = std::iter::once((x, y)).chain(way.iter().map(|w| (x + w.0, y + w.1))).collect();
        sim.drags(&way, frames, |_| {});
        let end = way[way.len() - 1];
        sim.rests(end, 8, |_| {});
        sim.finger(TOUCH_UP, end.0, end.1);
        sim.frames(56, |_| {});
    };
    // (a half, a quarter, flat, whole, and back to a half)
    pull(&mut sim, "weather", &[(1.0, -86.0)], 40);
    pull(&mut sim, "weather", &[(170.0, 2.0)], 40);
    pull(&mut sim, "weather", &[(-2.0, 84.0)], 40);
    pull(&mut sim, "weather", &[(-172.0, 2.0)], 40);
    // (at the right edge by its left corner, flat and turned round half way)
    let (x, y) = on_it(&sim, index(&sim, "compass"));
    sim.tap(x, y);
    sim.frames(40, |_| {});
    pull(&mut sim, "compass", &[(-90.0, -60.0), (0.0, 0.0)], 34);
    pull(&mut sim, "compass", &[(-170.0, -84.0)], 44);
    fp::look::wear(fp::look::Settings::default());
}

/// cargo test --release … board -- --ignored --nocapture
#[test]
#[ignore = "a measurement"]
fn what_it_costs() {
    let _held = fp::look::hold_worn();
    let t = Instant::now();
    let mut sim = Sim::new(&[], false);
    println!("Home, and it begins: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0);
    let took = |sim: &mut Sim, what: &str, n: u32| {
        let (mut all, mut most) = (0.0, 0.0f64);
        for _ in 0..n {
            let t = Instant::now();
            sim.frames(1, |_| {});
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            (all, most) = (all + ms, most.max(ms));
        }
        println!("{what}: {:.3} ms a picture, at most {most:.3}", all / f64::from(n));
    };
    took(&mut sim, "they stand", 120);
    let (a, b) = (sim.middle(2), sim.middle(7));
    sim.drags(&[a, b], 10, |_| {});
    sim.finger(TOUCH_MOVE, b.0, b.1);
    took(&mut sim, "one is carried, and the others give way", 40);
    sim.finger(TOUCH_UP, b.0, b.1);
    sim.frames(80, |_| {});
    let (name, (x, y)) = { let name = chosen(&mut sim, 3); let at = handle(&sim, &name); (name, at) };
    sim.finger(TOUCH_DOWN, x, y);
    sim.finger(TOUCH_MOVE, x - 60.0, y - 20.0);
    took(&mut sim, "one is pulled at its corner, between two sizes", 40);
    println!("  ({:?})", is(&sim, &name).0);
    let t = Instant::now();
    (0..100).for_each(|_| sim.home.bins.lay(&mut sim.c));
    println!("the foot of that: {:.3} ms", t.elapsed().as_secs_f64() * 10.0);
}
