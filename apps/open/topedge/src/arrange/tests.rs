use super::*;
use crate::panel::plan_of;

/// **All there are stand in one grid** (28 December 2026, the owner: "we don't need the categories, they can be in the grid"): as wide as what stands in the control center, as much air under a name as between two keys, in the middle between the glass's top and the
/// way back, and where it is with fewer left.
#[test]
fn what_can_be_added_is_one_grid() {
    let plan = plan_of(false, &Layout::default());
    let of = |text: &str| Arrange { layout: Layout::read(text).unwrap(), ..Arrange::default() }.offers(&plan);
    let usual = of("wbnd-L-S");
    assert_eq!(usual.iter().map(|o| ALL[o.what].title).take(4).collect::<Vec<_>>(), ["Silent", "Talk", "5 minutes", "Calculator"]);
    for (text, rows) in [("wbnd-L-S", 3), ("-", 5), ("wbnd-mtiq-L-S-er", 3)] {
        let all = of(text);
        assert_eq!(all.len(), ALL.len() - Layout::read(text).unwrap().all().len());
        let air = plan.pitch() - plan.key;
        for (i, o) in all.iter().enumerate() {
            assert_eq!(o.at.0, plan.column(i % COLS) + plan.key / 2.0);
            if let Some(under) = all.get(i + COLS) {
                assert_eq!(under.at.1 - o.at.1 - plan.key - NAMED, air, "as far from a name to the next row as from a key to the next key");
            }
        }
        let (top, foot) = (all[0].at.1 - plan.key / 2.0, all[0].at.1 - plan.key / 2.0 + rows as f32 * (plan.pitch() + NAMED) - air);
        assert!((top - (BACK.1 - BACK.2 - foot)).abs() < 0.01, "{text}: {top} over it, {} under it", BACK.1 - BACK.2 - foot);
        assert!(top > 44.0, "{text}: under the camera");
        assert!(all[0].at == usual[0].at || rows > AT_FIRST);
    }
    // each has all the room up to its neighbours, and the way back is none of them
    let a = Arrange { layout: Layout::read("-").unwrap(), ..Arrange::default() };
    for o in a.offers(&plan) {
        for (dx, dy) in [(0.0, 0.0), (-41.0, 0.0), (41.0, 45.0), (0.0, -41.0), (0.0, 60.0)] {
            assert_eq!(a.offered(&plan, o.at.0 + dx, o.at.1 + dy), Some(o.what));
        }
    }
    assert_eq!(a.offered(&plan, BACK.0, BACK.1 - BACK.2), None);
}

/// A key's end goes with the finger to both sizes and back, and in the last column it is its left one: that is grip.rs's to say, and this gives it the right numbers.
#[test]
fn a_handle_is_pulled_to_the_side_its_key_can_grow_to() {
    for (what, side) in [(0, 1.0), (3, -1.0)] {
        let mut a = Arrange::default();
        let plan = plan_of(false, &a.layout);
        a.begins(&plan, true);
        a.takes_handle(&plan, what, true);
        let mut did = Vec::new();
        for n in 0..=(plan.pitch() as i32) {
            did.extend(a.pulls_handle(&plan, [n as f32 * side, 0.0], true).map(|d| (n, d)));
        }
        assert_eq!(did, [(22, Did::Loose), (59, Did::Fell(1))], "{what}");
        assert_eq!(a.layout.of(what).unwrap().takes, WIDE);
        assert!(a.drops_handle(&plan, -2400.0 * side, false, true) == false, "held at a size it is that, however fast the hand goes");
        // touched: the other one
        a.takes_handle(&plan, what, true);
        assert!(a.drops_handle(&plan, 0.0, true, true) && a.layout.of(what).unwrap().takes == 1);
    }
}
