/// Resting voltage of one lithium-ion cell against charge, in (mV, percent).
/// A generic curve, not measured on any particular battery, and with no
/// correction for load or temperature: an estimate for a status line.
const CELL_CURVE: [(u32, u32); 11] = [
    (3300, 0), (3600, 5), (3700, 15), (3750, 25), (3790, 35), (3830, 45),
    (3870, 55), (3920, 65), (3980, 75), (4080, 87), (4200, 100),
];

/// An estimated charge for a cell voltage, or None for a reading no single
/// cell produces (a failed or disconnected measurement).
pub fn percent_from_millivolts(mv: u32) -> Option<u32> {
    if !(2500..=4600).contains(&mv) {
        return None;
    }
    let (low, high) = (CELL_CURVE[0], CELL_CURVE[CELL_CURVE.len() - 1]);
    if mv <= low.0 {
        return Some(0);
    }
    if mv >= high.0 {
        return Some(100);
    }
    for w in CELL_CURVE.windows(2) {
        let ((v0, p0), (v1, p1)) = (w[0], w[1]);
        if mv < v1 {
            return Some(p0 + (mv - v0) * (p1 - p0) / (v1 - v0));
        }
    }
    Some(100)
}
