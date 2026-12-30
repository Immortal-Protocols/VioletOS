use super::*;
use crate::bento::{rows::packed, TileSize};

/// The order `n` stands for, of `len` tiles, each of one of the four sizes.
fn sizes(mut n: usize, len: usize) -> Vec<(usize, usize)> {
    (0..len).map(|_| { let s = TileSize::ALL[n % 4]; n /= 4; s.modules() }).collect()
}
fn ways(dims: &[(usize, usize)], i: usize) -> (Vec<Cell>, Ways) {
    let cells = packed(dims.iter().copied(), None);
    let ways = Ways::of(&cells, i, false, |on| Some(packed(on.iter().map(|&k| dims[k]), None)));
    (cells, ways)
}
/// How many of the others stand somewhere else in that way.
fn go(cells: &[Cell], dims: &[(usize, usize)], i: usize, order: &[usize]) -> usize {
    let now = packed(order.iter().map(|&k| dims[k]), None);
    order.iter().zip(now).filter(|(k, c)| **k != i && *c != cells[**k]).count()
}

/// Of all the ways up to six tiles of the four sizes can stand: each can go to where every other one of its size stands, and only that one goes, to where it stood. Its places are all different, the first is its own, and it stands there in that order.
/// And nine in ten parts of the page are no further than a row from one, all but a few no further than two.
#[test]
fn it_can_go_wherever_there_is_a_place() {
    let _look = violet::faceplate::look::hold_worn();
    let mut far = [0usize; 6];
    for len in 2..=6 {
        for n in 0..4usize.pow(len as u32) {
            let dims = sizes(n, len);
            for i in 0..len {
                let (cells, ways) = ways(&dims, i);
                assert_eq!((ways.all[0].at, go(&cells, &dims, i, &ways.all[0].order)), ((cells[i].column, cells[i].row), 0));
                let mut seen = std::collections::HashSet::new();
                for w in &ways.all {
                    let now = packed(w.order.iter().map(|&k| dims[k]), None);
                    let own = now[w.order.iter().position(|&k| k == i).unwrap()];
                    assert!(seen.insert(w.at) && (own.column, own.row) == w.at, "{dims:?} {i}");
                }
                for k in (0..len).filter(|&k| k != i && dims[k] == dims[i]) {
                    let way = ways.all.iter().find(|w| w.at == (cells[k].column, cells[k].row)).unwrap_or_else(|| panic!("{dims:?}: {i} cannot go to {k}"));
                    assert_eq!(go(&cells, &dims, i, &way.order), 1, "{dims:?}: {i} to {k}: {:?}", way.order);
                }
                // (every place of its size on the page there is, a row at a time)
                let rows = cells.iter().map(|c| c.row + c.height).max().unwrap();
                for row in 0..=rows.saturating_sub(dims[i].1) {
                    for column in if dims[i].0 == 4 { &[0][..] } else { &[0, 2] } {
                        let near = ways.all.iter().map(|w| w.at.0.abs_diff(*column) + w.at.1.abs_diff(row)).min().unwrap();
                        far[near.min(5)] += 1;
                    }
                }
            }
        }
    }
    println!("how far each part of the page is from a place, in rows: {far:?}");
    let all: usize = far.iter().sum();
    assert!(far[0] + far[1] > all * 9 / 10 && far[3] + far[4] + far[5] < all / 50, "{far:?}");
}

/// A half goes to where two quarters stand, and they to where it stood; a whole one with a pair of halves; a flat one between two bands, and what is between goes up or down by its height.
#[test]
fn of_different_sizes_the_fewest_go() {
    let _look = violet::faceplate::look::hold_worn();
    let [q, h, l, f] = TileSize::ALL.map(TileSize::modules);
    for (dims, i, at, most) in [
        // h h | h (q q) : the second goes to the quarters
        (vec![h, h, h, q, q], 1, (2, 2), 2),
        // h h | f | h h : the whole one before the first two, and behind the last
        (vec![h, h, f, h, h], 2, (0, 0), 2),
        (vec![h, h, f, h, h], 2, (0, 4), 2),
        // a half and all of its band go to where the whole one is
        (vec![h, h, f, h, h], 0, (0, 2), 2),
        // flat: before the second pair, that goes down by a row
        (vec![h, h, h, h, l], 4, (0, 2), 2),
        (vec![l, h, h, h, h], 0, (0, 2), 2),
        // a quarter to the other side, where a half stands: the pair goes along
        (vec![h, q, q], 1, (0, 0), 2),
    ] {
        let (cells, ways) = ways(&dims, i);
        let way = ways.all.iter().find(|w| w.at == at).unwrap_or_else(|| panic!("{dims:?} {i}: {:?}", ways.all.iter().map(|w| w.at).collect::<Vec<_>>()));
        assert!(go(&cells, &dims, i, &way.order) <= most, "{dims:?} {i}: {:?}", way.order);
    }
}

/// It is over another place from the half of the way on: resting by a third of the way to the middle of it, going as soon as that; it goes back in the same way; and thrown it has the next one from a quarter of the way on, and never the one after.
#[test]
fn it_is_over_a_place_once_its_middle_is() {
    let _look = violet::faceplate::look::hold_worn();
    let (_, mut ways) = ways(&[(2, 2); 6], 0);
    let at = |ways: &Ways, n: usize| ways.all[n].at;
    for (held, leads, lands, wants) in [
        ([1.3, 0.0], [0.0; 2], false, (0, 0)), ([1.35, 0.0], [0.0; 2], false, (2, 0)), ([1.05, 0.0], [0.8, 0.0], false, (2, 0)), ([0.95, 0.0], [9.0, 0.0], false, (0, 0)),
        ([0.0, 1.35], [0.0; 2], false, (0, 2)), ([2.1, 3.9], [0.0; 2], false, (2, 4)), ([0.95, 0.0], [0.0; 2], true, (0, 0)), ([1.05, 0.0], [0.0; 2], true, (2, 0)),
        ([0.5, 0.0], [9.0, 0.0], true, (2, 0)), ([0.1, 1.9], [0.0, 9.0], true, (0, 2)),
    ] {
        ways.now = 0;
        assert_eq!(at(&ways, ways.over(held, leads, lands)), wants, "{held:?} {leads:?} {lands}");
    }
    ways.now = (0..ways.all.len()).find(|&n| at(&ways, n) == (2, 0)).unwrap();
    assert_eq!([[0.7, 0.0], [0.6, 0.0]].map(|h| at(&ways, ways.over(h, [0.0; 2], false))), [(2, 0), (0, 0)], "and back");
}

/// cargo test --release … ways -- --ignored --nocapture
#[test]
#[ignore = "a measurement"]
fn what_it_costs_to_find_them() {
    let dims: Vec<_> = (0..40).map(|n| TileSize::ALL[[1, 0, 1, 1, 2, 0, 3, 1][n % 8]].modules()).collect();
    let t = std::time::Instant::now();
    let n: usize = (0..40).map(|i| ways(&dims, i).1.all.len()).sum();
    println!("forty tiles: {:.3} ms for each, {} places", t.elapsed().as_secs_f64() * 25.0, n / 40);
}
