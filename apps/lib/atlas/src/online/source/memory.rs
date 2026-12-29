//! Project decoded shapes into one local coordinate frame. Account
//! for overview and detail separately and decode annotations on demand.
use crate::{
    ground::Ground,
    online::{layers, Update, View},
    vector::{self, Tile},
    world::{Scene, Site},
};
use std::sync::Arc;
use violet::location::Point;

const ACTIVE_BYTES: usize = 8 << 20;
// Spare room in a small view can keep more neighbours decoded. The
// active view is still capped separately, even when the LRU is empty.
const DETAIL_CACHE: usize = 12 << 20;
const OVERVIEW_CACHE: usize = 4 << 20;
const OVERVIEW_BYTES: usize = 2 << 20;

// Full and simplified geometry can share XYZ, but not a cache entry.
#[derive(Clone, Copy, Default)]
pub(super) struct Usage {
    detail: usize,
    overview: usize,
}
impl Usage {
    fn fits(self, coarse: bool, bytes: usize) -> bool {
        if coarse {
            bytes <= OVERVIEW_BYTES && self.overview + bytes <= OVERVIEW_CACHE
        } else {
            self.detail + bytes <= ACTIVE_BYTES
        }
    }

    fn charge(&mut self, coarse: bool, bytes: usize) {
        if coarse {
            self.overview += bytes;
        } else {
            self.detail += bytes;
        }
    }
}

pub(super) struct Part {
    coarse: bool,
    pub(super) tile: Tile,
    pub(super) ground: Arc<Ground>,
    overlays: vector::Overlays,
    cost: usize,
}
fn cost(g: &Ground) -> usize {
    [
        &g.land,
        &g.roads,
        &g.buildings,
        &g.labels,
        &g.water,
        &g.streams,
        &g.rail,
    ]
    .iter()
    .map(|list| {
        list.capacity() * std::mem::size_of::<crate::ground::Feature>()
            + list
                .iter()
                .map(|f| f.points.capacity() * 8 + f.name.capacity())
                .sum::<usize>()
    })
    .sum()
}
struct Annotations {
    streets: layers::Layer<Ground>,
    pins: layers::Layer<Vec<Site>>,
}
impl Default for Annotations {
    fn default() -> Self {
        Self {
            streets: layers::Layer::new(2 << 20),
            pins: layers::Layer::new(1 << 20),
        }
    }
}

#[derive(Default)]
pub(in crate::online) struct Memory {
    pub(super) decoder: vector::Decoder,
    layers: Annotations,
    pub(super) key: Option<(Point, String)>,
    pub(super) parts: Vec<Part>,
    // Most recently visible at the back. Never shared across map revisions.
    recent: std::collections::VecDeque<Part>,
    sizes: std::collections::VecDeque<(Tile, bool, usize)>,
}
impl Memory {
    pub(super) fn select(&mut self, tiles: &[Tile], parents: &[Tile]) -> Usage {
        let mut used = Usage::default();
        self.recent.extend(self.parts.drain(..));
        for (wanted, coarse) in [(tiles, false), (parents, true)] {
            for tile in wanted {
                if let Some(i) = self
                    .recent
                    .iter()
                    .position(|p| p.tile == *tile && p.coarse == coarse)
                {
                    if used.fits(coarse, self.recent[i].cost) {
                        let part = self.recent.remove(i).unwrap();
                        used.charge(coarse, part.cost);
                        self.parts.push(part);
                    }
                }
            }
        }
        self.trim(used);
        used
    }

    fn trim(&mut self, mut used: Usage) {
        for p in &self.recent {
            used.charge(p.coarse, p.cost);
        }
        for (coarse, mut total, limit) in [
            (true, used.overview, OVERVIEW_CACHE),
            (false, used.detail, DETAIL_CACHE),
        ] {
            let mut count = self.recent.iter().filter(|p| p.coarse == coarse).count();
            self.recent.retain(|p| {
                if p.coarse == coarse && (total > limit || count > 32) {
                    total -= p.cost;
                    count -= 1;
                    false
                } else {
                    true
                }
            });
        }
    }

    pub(super) fn fits(&self, tile: Tile, bytes: Usage, overview: bool) -> bool {
        if self
            .recent
            .iter()
            .any(|p| p.tile == tile && p.coarse == overview)
        {
            return false;
        }
        self.sizes
            .iter()
            .find(|(t, c, _)| *t == tile && *c == overview)
            .is_none_or(|(_, _, size)| bytes.fits(overview, *size))
    }

    // Annotation work starts only after the last base update has been sent.
    // Keep it interruptible between tiles, and never annotate parent tiles.
    pub(in crate::online) fn annotations(
        &mut self,
        view: &View,
        current: impl Fn() -> bool,
        permit: impl Fn() -> bool,
        mut send: impl FnMut(Update),
    ) {
        let parts = &self.parts;
        let decoder = &mut self.decoder;
        let detail = || {
            view.tiles
                .iter()
                .filter_map(|t| parts.iter().find(|p| p.tile == *t))
        };
        let mut streets = Ground::default();
        let mut left = 2 << 20;
        for part in detail() {
            if !current() {
                return;
            }
            if part.overlays.streets.is_empty() {
                continue;
            }
            if let Some((piece, bytes)) = self.layers.streets.get(part.tile, || {
                if !permit() {
                    return None;
                }
                let scene = decoder.decode(part.tile, &part.overlays.streets)?;
                let piece = Ground::of(&scene, view.origin);
                decoder.recycle(scene);
                let bytes = cost(&piece) + std::mem::size_of::<Ground>();
                Some((piece, bytes))
            }) {
                if bytes > left {
                    break;
                }
                left -= bytes;
                streets.parts.push((part.tile.bounds(view.origin), piece));
            }
        }
        if !current() {
            return;
        }
        send(Update::Streets(streets));
        let mut places = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for part in detail() {
            if !current() {
                return;
            }
            if part.overlays.pins.is_empty() {
                continue;
            }
            if let Some((pins, _)) = self.layers.pins.get(part.tile, || {
                if !permit() {
                    return None;
                }
                let mut scene = decoder.decode(part.tile, &part.overlays.pins)?;
                // This cache is scoped to the projection and source revision.
                // Project and identify places once, before publishing a snapshot.
                let pins: Vec<_> = scene
                    .places
                    .drain(..)
                    .map(|p| Site::new(p, view.origin))
                    .collect();
                decoder.recycle(scene);
                let bytes = pins.capacity() * std::mem::size_of::<Site>()
                    + pins
                        .iter()
                        .map(|p| {
                            p.id.capacity() + p.place.kind.capacity() + p.place.name.capacity()
                        })
                        .sum::<usize>();
                Some((pins, bytes))
            }) {
                for p in pins.iter() {
                    if seen.insert(p.id.clone()) {
                        places.push(p.clone());
                    }
                    if places.len() == 1024 {
                        break;
                    }
                }
            }
            if places.len() == 1024 {
                break;
            }
        }
        if current() {
            send(Update::Pins(places));
        }
    }

    pub(super) fn admit(
        &mut self,
        tile: Tile,
        coarse: bool,
        origin: Point,
        revision: &str,
        decoded: (Scene, vector::Overlays),
        bytes: &mut Usage,
    ) -> bool {
        let (scene, mut overlays) = decoded;
        let mut piece = measure!(GEOMETRY, Ground::of(&scene, origin));
        self.decoder.recycle(scene);
        if coarse {
            overlays = vector::Overlays::default();
            piece.roads.retain(|f| f.class >= 2);
        }
        // Discard geometric Vec growth slack before charging the tile.
        for features in [
            &mut piece.land,
            &mut piece.water,
            &mut piece.roads,
            &mut piece.rail,
            &mut piece.buildings,
            &mut piece.streams,
            &mut piece.labels,
        ] {
            features.shrink_to_fit();
        }
        overlays.streets.shrink_to_fit();
        overlays.pins.shrink_to_fit();
        let cost = cost(&piece)
            + overlays.streets.capacity()
            + overlays.pins.capacity()
            + std::mem::size_of::<Part>()
            + std::mem::size_of::<Ground>();
        self.key = Some((origin, revision.to_owned()));

        self.sizes.retain(|(t, c, _)| *t != tile || *c != coarse);
        self.sizes.push_back((tile, coarse, cost));
        if self.sizes.len() > 64 {
            self.sizes.pop_front();
        }
        if !bytes.fits(coarse, cost) {
            return false;
        }
        bytes.charge(coarse, cost);
        self.trim(*bytes);
        if !coarse {
            self.layers.streets.forget(tile);
            self.layers.pins.forget(tile);
        }
        self.parts.push(Part {
            coarse,
            tile,
            ground: Arc::new(piece),
            overlays,
            cost,
        });

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::DAM;
    #[test]
    #[ignore = "optional local OpenFreeMap sample"]
    fn dam_sample_reuses_both_layers_after_panning_back() {
        let mut mem = Memory::default();
        let tile = Tile(14, 8415, 5384);
        let view = View {
            corridor: None,
            origin: DAM,
            tiles: vec![tile],
            net: false,
            style: 0,
        };
        let data = std::fs::read(format!(
            "{}/8415-5384.pbf",
            std::env::var("ATLAS_SAMPLE").unwrap()
        ))
        .unwrap();
        let (scene, overlays) = mem.decoder.base(tile, &data).unwrap();
        mem.decoder.recycle(scene);
        mem.parts.push(Part {
            coarse: false,
            tile,
            ground: Arc::new(Ground::default()),
            overlays,
            cost: data.len(),
        });
        let read = |mem: &mut Memory| {
            let mut labels = None;
            let mut ids = Vec::new();
            mem.annotations(
                &view,
                || true,
                || true,
                |update| match update {
                    Update::Streets(g) => labels = Some(g.parts[0].1.clone()),
                    Update::Pins(p) => {
                        for site in p {
                            assert_eq!(
                                (site.x, site.y),
                                crate::world::offset(view.origin, site.place.point)
                            );
                            assert_eq!(site.id, site.place.id());
                            ids.push(site.id);
                        }
                    }
                    _ => panic!("unexpected base update"),
                },
            );
            (labels.unwrap(), ids)
        };
        let (first, ids) = read(&mut mem);
        assert!(!first.labels.is_empty() && !ids.is_empty());
        mem.select(&[Tile(11, 1052, 673)], &[]);
        mem.select(&view.tiles, &[]);
        let (again, returned) = read(&mut mem);
        assert!(Arc::ptr_eq(&first, &again));
        assert_eq!(ids, returned);
        assert!(mem
            .layers
            .pins
            .get(tile, || panic!("pins decoded again"))
            .is_some());
    }

    #[test]
    fn backtracking_promotes_recent_geometry_within_both_budgets() {
        let mut mem = Memory::default();
        let tile = |x| Tile(14, x, 1);
        let part = |x| Part {
            coarse: false,
            tile: tile(x),
            ground: Arc::new(Ground::default()),
            overlays: vector::Overlays::default(),
            cost: 3 << 20,
        };
        mem.parts = vec![part(0), part(1)];
        let one = mem.parts[1].ground.clone();
        mem.select(&[tile(2), tile(3)], &[]);
        mem.parts = vec![part(2), part(3)];
        mem.select(&[tile(1), tile(2)], &[]);
        assert!(mem.parts.iter().any(|p| Arc::ptr_eq(&one, &p.ground)));
        assert_eq!(mem.recent.len(), 2);
        mem.select(&[tile(4)], &[]);
        assert_eq!(mem.recent.len(), 4);
        mem.trim(Usage {
            detail: ACTIVE_BYTES,
            overview: 0,
        });
        assert_eq!(mem.recent.len(), 1);
        assert!(mem.recent.iter().all(|p| p.tile != tile(0)));
        mem.sizes.push_back((tile(5), false, 3 << 20));
        assert!(!mem.fits(
            tile(5),
            Usage {
                detail: 6 << 20,
                overview: 0
            },
            false
        ));
        assert!(mem.fits(
            tile(5),
            Usage {
                detail: 5 << 20,
                overview: OVERVIEW_CACHE
            },
            false
        ));
        assert!(mem.fits(tile(5), Usage::default(), true));
        mem.select(&[Tile(11, 0, 0)], &[]);
        assert_eq!(mem.recent.len(), 1);
        assert_eq!(mem.sizes.len(), 1);
    }

    #[test]
    fn overview_cannot_evict_or_impersonate_detail_at_the_same_xyz() {
        let mut mem = Memory::default();
        let tile = Tile(11, 100, 100);
        let full = Arc::new(Ground::default());
        mem.parts.push(Part {
            tile,
            coarse: false,
            cost: 5 << 20,
            ground: full.clone(),
            overlays: Default::default(),
        });
        mem.select(&[], &[tile]);
        assert!(mem.parts.is_empty());
        for x in 100..103 {
            mem.recent.push_back(Part {
                tile: Tile(11, x, 100),
                coarse: true,
                cost: 2 << 20,
                ground: Arc::default(),
                overlays: Default::default(),
            });
        }
        mem.trim(Usage::default());
        assert_eq!(mem.recent.len(), 3);
        mem.select(&[tile], &[]);
        assert!(Arc::ptr_eq(&full, &mem.parts[0].ground));
    }
}
