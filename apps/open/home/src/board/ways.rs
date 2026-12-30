//! Where a tile that is carried can stand, and who gives way for it (version 28). The owner, 28 December: "it needs to be easier to like move these widgets around and swap them".
//!
//! All of it is worked out once, from how the tiles stood as the finger took it: every place there is for it, and for each of them the order in which the fewest of the others stand anywhere else (`Ways`). So whoever gave way is on its way
//! back in the moment the tile is, and all of Home is as it was once that is over its own place again.
use crate::bento::rows::{around, read, top};
use crate::bento::Cell;

/// From the half of the way to another place on its middle is over what stands there. A tile that rests has that place once it is so much of the way from there to the middle of it; and one that goes, by as much earlier as it goes faster, down to
/// the half. (Without this a finger that trembles just between two places would send the other one to and fro.)
pub const OVER: f32 = 1.0 / 3.0;
/// Thrown, it goes on by so much of its own width and height at the most: a quarter of the way is enough then, and one that is let go over a place is not thrown past it.
const THROW: f32 = 0.3;

/// A place a tile can have (column, row), and the order of all of them in which it has it.
struct Way {
    at: (usize, usize),
    order: Vec<usize>,
}
/// All the places for one of them, the one it has first.
pub struct Ways {
    all: Vec<Way>,
    dims: (usize, usize),
    pub now: usize,
}
impl Ways {
    /// For tile `i` of those that stand in `cells`. `stand`: where they stand in another order (None: they cannot stand like that). `list`: they stand one under the other, and make room for it as in every list.
    pub fn of(cells: &[Cell], i: usize, list: bool, stand: impl Fn(&[usize]) -> Option<Vec<Cell>>) -> Ways {
        let own = cells[i];
        let mut all = vec![(Way { at: (own.column, own.row), order: (0..cells.len()).collect() }, (0, 0))];
        for order in orders(cells, i, list) {
            let Some(cells_now) = stand(&order) else { continue };
            let (mut at, mut go, mut far) = (own, 0, 0);
            for (&k, c) in order.iter().zip(&cells_now) {
                if k == i {
                    at = *c;
                } else if *c != cells[k] {
                    (go, far) = (go + 1, far + c.column.abs_diff(cells[k].column) + c.row.abs_diff(cells[k].row));
                }
            }
            let at = (at.column, at.row);
            match all.iter_mut().find(|w| w.0.at == at) {
                Some((way, moves)) if (go, far) < *moves => (*moves, way.order) = ((go, far), order),
                Some(_) => {}
                None => all.push((Way { at, order }, (go, far))),
            }
        }
        Ways { all: all.into_iter().map(|w| w.0).collect(), dims: own.dims(), now: 0 }
    }
    /// The order in which it stands where it is over now.
    pub fn order(&self) -> &[usize] {
        &self.all[self.now].order
    }
    /// Which of the places it is over: its left upper corner is held at `held` and will be so much further in a moment (`leads`), in columns and rows. `lands`: it is let go, and the nearest one is its.
    pub fn over(&self, held: [f32; 2], leads: [f32; 2], lands: bool) -> usize {
        let large = [self.dims.0 as f32, self.dims.1 as f32];
        let ahead = [0, 1].map(|n| { let most = if lands { THROW } else { OVER / 2.0 } * large[n]; held[n] + leads[n].clamp(-most, most) });
        let place = |w: &Way| [w.at.0 as f32, w.at.1 as f32];
        let far = |w: &Way| { let at = place(w); (at[0] - ahead[0]).powi(2) + (at[1] - ahead[1]).powi(2) };
        let Some(to) = (0..self.all.len()).min_by(|&a, &b| far(&self.all[a]).total_cmp(&far(&self.all[b]))).filter(|&to| to != self.now) else { return self.now };
        let (from, to_at) = (place(&self.all[self.now]), place(&self.all[to]));
        let way = [to_at[0] - from[0], to_at[1] - from[1]];
        let gone = ((ahead[0] - from[0]) * way[0] + (ahead[1] - from[1]) * way[1]) / (way[0] * way[0] + way[1] * way[1]);
        if lands || gone > 0.5 + OVER / 2.0 { to } else { self.now }
    }
}

/// Every order that could bring tile `i` somewhere else: it changes places with what takes the same room; its whole band goes before another one, or behind that, or changes places with it; it goes before each of the others in their order; and the
/// others keep their column and go up and down round it. (Where it stands then, and how many of the others somewhere else, is seen once they are packed.)
fn orders(cells: &[Cell], i: usize, list: bool) -> Vec<Vec<usize>> {
    let on = read(cells);
    let stood = on.iter().position(|&k| k == i).unwrap_or(0);
    let goes = |to: usize| { let mut on = on.clone(); let own = on.remove(stood); on.insert(to, own); on };
    let mut all: Vec<Vec<usize>> = (0..on.len()).filter(|&to| to != stood).map(goes).collect();
    if list {
        return all;
    }
    let own = cells[i];
    // the bands, each with those that stand in it
    let mut bands: Vec<(usize, Vec<usize>)> = Vec::new();
    for &k in &on {
        let at = top(cells, cells[k].row);
        match bands.last_mut().filter(|b| b.0 == at) { Some(b) => b.1.push(k), None => bands.push((at, vec![k])) }
    }
    let high = |b: &(usize, Vec<usize>)| if cells[b.1[0]].dims() == (4, 1) { 1 } else { 2 };
    let mine = bands.iter().position(|b| b.1.contains(&i)).unwrap_or(0);
    let flat = |bands: Vec<&Vec<usize>>| bands.into_iter().flatten().copied().collect::<Vec<usize>>();
    for (n, b) in bands.iter().enumerate() {
        if high(b) == 2 && high(&bands[mine]) == 2 {
            for (column, low) in [0, 2].into_iter().filter(|c| c + own.width <= 4).flat_map(|c| (0..=2 - own.height).map(move |low| (c, low))) {
                all.extend(changes_places(cells, i, bands[mine].0, b.0, (column, b.0 + low)).map(|c| read(&c)));
                all.push(around(cells, i, Some(Cell { column, row: b.0 + low, ..own })));
            }
        }
        if n != mine {
            let mut others: Vec<&Vec<usize>> = bands.iter().map(|b| &b.1).collect();
            others.swap(n, mine);
            all.push(flat(others));
            let mut others: Vec<&Vec<usize>> = bands.iter().map(|b| &b.1).collect();
            let own = others.remove(mine);
            others.insert(n, own);
            all.push(flat(others));
        }
    }
    all
}

/// Tile `i`, whose band of two rows begins with row `from`, stands at `to` (column, row) in the one that begins with row `at`, and what stood there where that stood: one other tile if it is as large as this one, or as many as take the same room.
/// What does not go into that room goes with all of its own: a half and a quarter change places as two halves, a half and a whole one as two bands. None: there is none that could.
fn changes_places(cells: &[Cell], i: usize, from: usize, at: usize, to: (usize, usize)) -> Option<Vec<Cell>> {
    let mut cells = cells.to_vec();
    let mut from = from;
    // (what is larger is done first; then it goes to its place among those it came with)
    for _ in 0..3 {
        let own = cells[i];
        if (own.column, own.row) == to {
            return Some(cells);
        }
        let rooms = [own.dims(), (2, 2), (4, 2)].into_iter().filter(|r| r.0 >= own.width && r.1 >= own.height);
        let (w, h, a, b) = rooms.map(|(w, h)| (w, h, (own.column / w * w, from + (own.row - from) / h * h), (to.0 / w * w, at + (to.1 - at) / h * h))).find(|&(w, h, a, b)| {
            let inside = |c: &Cell, r: (usize, usize)| c.column >= r.0 && c.column + c.width <= r.0 + w && c.row >= r.1 && c.row + c.height <= r.1 + h;
            let apart = |c: &Cell, r: (usize, usize)| c.column >= r.0 + w || c.column + c.width <= r.0 || c.row >= r.1 + h || c.row + c.height <= r.1;
            a != b && cells.iter().all(|c| [a, b].into_iter().all(|r| inside(c, r) || apart(c, r)))
        })?;
        for c in &mut cells {
            let is = |r: (usize, usize)| (r.0..r.0 + w).contains(&c.column) && (r.1..r.1 + h).contains(&c.row);
            let (a, b) = if is(a) { (a, b) } else if is(b) { (b, a) } else { continue };
            (c.column, c.row) = (c.column - a.0 + b.0, c.row - a.1 + b.1);
        }
        from = at;
    }
    None
}

#[cfg(test)]
mod tests;
