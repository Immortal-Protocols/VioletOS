use super::{vector, Camera, Point, Tile};
/// Predict a short strip at the leading edge. Input is finger velocity in
/// logical pixels per second. Screen Y grows south, world Y grows north.
/// Never turn a fast flick into a long corridor of detail downloads.
pub(super) fn ahead(
    origin: Point,
    cam: Camera,
    visible: &[Tile],
    velocity: (f32, f32),
) -> Vec<Tile> {
    let (dx, dy) = velocity;
    let speed = dx.hypot(dy);
    if speed < 80. || !speed.is_finite() || visible.is_empty() {
        return Vec::new();
    }
    let seconds = 0.6_f32.min(240. / speed);
    let future = Camera {
        x: cam.x - f64::from(dx * seconds) / cam.z,
        y: cam.y + f64::from(dy * seconds) / cam.z,
        ..cam
    };
    let mut extra: Vec<_> = vector::visible(origin, future)
        .into_iter()
        .filter(|t| t.0 == visible[0].0 && !visible.contains(t))
        .take(3)
        .collect();
    extra.sort();
    extra
}

#[test]
fn dam_pan_warms_the_next_column_and_parent_before_crossing() {
    use super::DAM;
    let cam = Camera {
        x: 700.,
        y: 0.,
        z: 0.24,
    };
    let visible = vector::visible(DAM, cam);
    assert!(visible.iter().all(|t| t.1 < 8416));
    let extra = ahead(DAM, cam, &visible, (-400., 0.));
    assert!(!extra.is_empty() && extra.len() <= 3);
    assert!(extra.iter().all(|t| t.1 == 8416));
    assert!(overview(&extra).contains(&Tile(11, 1052, 673)));
    assert!(ahead(DAM, cam, &visible, (3., -4.)).is_empty());
    assert!(ahead(DAM, cam, &visible, (400., 0.))
        .iter()
        .all(|t| t.1 < 8416));
    assert!(ahead(DAM, cam, &visible, (5000., 5000.)).len() <= 3);
}

// A single source generation owns both arrival and corridor. Do not
// cancel the arrival downloads as the camera passes intermediate scales.
pub(super) fn supporting(
    tiles: &[Tile],
    z: f64,
    corridor: Option<Camera>,
    origin: Point,
) -> Vec<Tile> {
    let mut support = preloaded(tiles, z);
    if let Some(cam) = corridor {
        let visible = vector::visible(origin, cam);
        let coarse = overview(&visible);
        for tile in if coarse.is_empty() { visible } else { coarse } {
            if !support.contains(&tile) && !tiles.contains(&tile) {
                support.push(tile);
            }
        }
    }
    support
}

// A parent covers 8 × 8 detailed tiles. Request only parents intersecting
// the current screen. Their pixels keep the streets visible across fast pans.
pub(super) fn overview(tiles: &[Tile]) -> Vec<Tile> {
    let mut parents = Vec::new();
    for &Tile(z, x, y) in tiles {
        if z < 3 {
            continue;
        }
        let parent = Tile(z - 3, x / 8, y / 8);
        if !parents.contains(&parent) {
            parents.push(parent)
        }
    }
    parents
}

// A street-level view can fit inside a single tile. Warm the coarse
// neighbours across its edges before a zoom-out exposes them. Never
// request the neighbouring detail tiles themselves.
pub(super) fn preloaded(tiles: &[Tile], z: f64) -> Vec<Tile> {
    if z < 0.6 {
        return if tiles.len() > 1 {
            overview(tiles)
        } else {
            Vec::new()
        };
    }
    let mut parents = overview(tiles);
    for &Tile(level, x, y) in tiles {
        if level < 3 {
            continue;
        }
        let size = 1 << level;
        for dy in [-1, 0, 1] {
            if !(0..size).contains(&(y + dy)) {
                continue;
            }
            for dx in [-1, 0, 1] {
                let t = Tile(level - 3, (x + dx).rem_euclid(size) / 8, (y + dy) / 8);
                if !parents.contains(&t) && parents.len() < 4 {
                    parents.push(t);
                }
            }
        }
    }
    parents
}

/// Stable priority within each source tier preserves centre-first ordering.
/// Supply cache probes separately so the policy can be replayed without I/O.
pub(super) fn schedule(
    tiles: &[Tile],
    parents: &[Tile],
    z: f64,
    parallel: bool,
    memory: impl Fn(&Tile) -> bool,
    disk: impl Fn(&Tile) -> bool,
    current: impl Fn(&Tile) -> bool,
) -> (Vec<Tile>, usize) {
    // Reuse already decoded detail first. A preview must not cover an
    // existing sharp street with a coarse parent during a short pan.
    let mut order = tiles.to_vec();
    order.sort_by_key(|t| {
        if memory(t) {
            0
        } else if disk(t) {
            1
        } else {
            2
        }
    });
    let retained = order.iter().take_while(|t| memory(t)).count();
    let mut queue: Vec<_> = parents.iter().chain(&order).copied().collect();
    if z >= 0.6 {
        // Detail before speculative coverage, including cache hits.
        queue.rotate_left(parents.len());
    }
    if parallel {
        // Present memory and disk hits before blocking on a network miss.
        queue.sort_by_key(|t| !memory(t) && !current(t));
    }
    (queue, retained)
}

#[test]
fn warm_and_local_work_precede_network_and_deep_views_prefer_detail() {
    let a = Tile(14, 1, 1);
    let b = Tile(14, 2, 1);
    let parent = Tile(11, 0, 0);
    let (queue, retained) = schedule(
        &[a, b],
        &[parent],
        2.,
        true,
        |t| *t == b,
        |_| false,
        |t| *t == parent,
    );
    assert_eq!(queue, [b, parent, a]);
    assert_eq!(retained, 1);
    let (queue, _) = schedule(&[a, b], &[parent], 2., true, |_| true, |_| false, |_| false);
    assert_eq!(queue, [a, b, parent]);
}

#[test]
fn street_zoom_warms_the_other_side_of_the_amsterdam_boundary() {
    let detail = Tile(14, 8416, 5384);
    let parents = preloaded(&[detail], 3.2);
    assert!(parents.contains(&Tile(11, 1052, 673)));
    assert!(parents.contains(&Tile(11, 1052, 672)));
    assert_eq!(parents.len(), 4);
    assert!(parents.iter().all(|t| t.0 == 11));
    assert_eq!(
        preloaded(&[Tile(14, 0, 0)], 2.),
        vec![Tile(11, 0, 0), Tile(11, 2047, 0)]
    );
}

#[test]
fn neighbouring_views_share_the_same_overview() {
    let t = Tile(14, 8414, 5384);
    let next = Tile(14, 8415, 5384);
    assert_eq!(overview(&[t, next]), vec![Tile(11, 1051, 673)]);
    assert_eq!(overview(&[t]), overview(&[next]));
}
