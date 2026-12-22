//! Placement within the shared Fogona GPU pool. Callers supply page-aligned
//! bounds, size and occupied ranges (both GEM buffers and 3D resources).
use core::ops::Range;

/// Place temporary render targets at the high end, everything else at the low
/// end. When a background app releases its target, a new app can still fit
/// the same full-screen target after allocating its own vertices and textures.
pub fn find_space(
    pool: Range<u32>,
    size: u32,
    target: bool,
    occupied: impl Iterator<Item = Range<u32>> + Clone,
) -> Option<u32> {
    if size == 0 {
        return None;
    }
    let mut start = if target { pool.end.checked_sub(size)? } else { pool.start };
    loop {
        let end = start.checked_add(size)?;
        if start < pool.start || end > pool.end {
            return None;
        }
        let hit = occupied.clone().find(|r| start < r.end && end > r.start);
        match hit {
            None => return Some(start),
            Some(r) if target => start = r.start.checked_sub(size)?,
            Some(r) => start = r.end,
        }
    }
}
