//! How Home's tiles are packed.
//!
//! The page is made of **bands**, one under the other. In one of two rows stands what is two rows high, or two quarters over each other in the place of a half: so names stand on one line across all of it. A flat tile (version 28) is a band of
//! its own, of one row: what stands under it goes up to it all together, and no room is left there. A tile takes the first place that is large enough; one quarter alone leaves the room under it free only until there is another.
use super::{Cell, TileSize};
use crate::ui::App;
use std::collections::HashMap;

/// The row with which the band begins that has this one in it.
pub fn top(cells: &[Cell], row: usize) -> usize {
    let mut at = 0;
    loop {
        let high = if cells.iter().any(|c| c.row == at && c.dims() == (4, 1)) { 1 } else { 2 };
        if at + high > row {
            return at;
        }
        at += high;
    }
}
/// Which comes before which for somebody who reads Home: band after band, and in one the left column before the right one, of two that stand over each other the upper one first.
fn key(cells: &[Cell], c: &Cell) -> (usize, usize, usize) {
    (top(cells, c.row), c.column, c.row)
}
/// The tiles in the order in which one reads them.
pub fn read(cells: &[Cell]) -> Vec<usize> {
    let mut on: Vec<usize> = (0..cells.len()).collect();
    on.sort_by_cached_key(|&k| key(cells, &cells[k]));
    on
}

/// The bands as far as they are filled: where each begins, and what is taken of it (its two rows; a flat one has nothing left).
#[derive(Default)]
struct Bands(Vec<(usize, Option<[[bool; 2]; 2]>)>);
impl Bands {
    /// A tile of these columns and rows takes its place: the first from the band on that begins with row `from` or later, in one of these columns.
    fn take(&mut self, (width, height): (usize, usize), from: usize, columns: &[usize]) -> Cell {
        let end = self.0.last().map_or(0, |(top, has)| top + if has.is_some() { 2 } else { 1 });
        if (width, height) == (4, 1) {
            self.0.push((end, None));
            return Cell { column: 0, row: end, width, height };
        }
        // (what it takes of a band with its upper row on `low`: both halves of the glass, or one)
        let takes = |column: usize, low: usize| (0..2).flat_map(move |row| (0..2).map(move |half| (row, half))).filter(move |&(row, half)| (low..low + height).contains(&row) && (width == 4 || half == column / 2));
        for (top, has) in self.0.iter_mut().filter(|b| b.0 >= from).filter_map(|(top, has)| Some((*top, has.as_mut()?))) {
            for (column, low) in columns.iter().flat_map(|&column| (0..=2 - height).map(move |low| (column, low))) {
                if takes(column, low).all(|(row, half)| !has[row][half]) {
                    takes(column, low).for_each(|(row, half)| has[row][half] = true);
                    return Cell { column, row: top + low, width, height };
                }
            }
        }
        let mut has = [[false; 2]; 2];
        takes(columns[0], 0).for_each(|(row, half)| has[row][half] = true);
        self.0.push((end, Some(has)));
        Cell { column: columns[0], row: end, width, height }
    }
}

/// The order of the tiles, which stand in `cells`, once tile `i` stands in `own` (None: nowhere any more): all others keep their column and go up or down in it as far as they have to, so nobody passes another one. (What is free at the end of
/// a column is closed by whoever fits there first, as everywhere: `pack`.)
pub fn around(cells: &[Cell], i: usize, own: Option<Cell>) -> Vec<usize> {
    let mut on: Vec<usize> = read(cells).into_iter().filter(|&k| k != i).collect();
    if let Some(own) = own {
        let at = key(cells, &own);
        on.insert(on.iter().position(|&k| key(cells, &cells[k]) >= at).unwrap_or(on.len()), i);
    }
    let mut bands = Bands::default();
    let stand: Vec<Cell> = on.iter().map(|&k| own.filter(|_| k == i).unwrap_or(cells[k])).map(|c| bands.take(c.dims(), 0, &[c.column])).collect();
    read(&stand).into_iter().map(|k| on[k]).collect()
}

/// The places of tiles of these columns and rows, in this order. `stays`: which of them is in no band that begins before that row.
pub fn packed(dims: impl IntoIterator<Item = (usize, usize)>, stays: Option<(usize, usize)>) -> Vec<Cell> {
    let mut bands = Bands::default();
    dims.into_iter().enumerate().map(|(i, dims)| bands.take(dims, stays.filter(|s| s.0 == i).map_or(0, |s| s.1), if dims.0 == 4 { &[0] } else { &[0, 2] })).collect()
}
/// How large a tile is: half the glass wide unless its owner has made it another size.
pub fn size_of(app: &App, sizes: &HashMap<String, TileSize>) -> TileSize {
    sizes.get(&app.name).copied().unwrap_or(TileSize::Half)
}
/// The places of all of Home's tiles, in one of their sizes each; `index`: as a list, one under the other. The one of the name `stays` is in no band that begins before that row.
pub fn pack(apps: &[App], sizes: &HashMap<String, TileSize>, index: bool, stays: Option<&(String, usize)>) -> Vec<Cell> {
    if index {
        return (0..apps.len()).map(|row| Cell { column: 0, row, width: 4, height: 1 }).collect();
    }
    packed(apps.iter().map(|a| size_of(a, sizes).modules()), stays.and_then(|s| Some((apps.iter().position(|a| a.name == s.0)?, s.1))))
}
