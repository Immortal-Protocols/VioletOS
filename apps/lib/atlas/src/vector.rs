//! Bounded OpenMapTiles subset. All protobuf slices borrow the current response.
use super::{
    camera::Camera,
    world::{moved, Place, Scene, Shape},
};
use violet::location::Point;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct Tile(pub u8, pub i32, pub i32);

fn xyz(p: Point, n: f64) -> (f64, f64) {
    let lat = p.lat.clamp(-85.05112878, 85.05112878).to_radians();
    (
        (p.lon + 180.) / 360. * n,
        (1. - lat.tan().asinh() / std::f64::consts::PI) * 0.5 * n,
    )
}

pub fn visible(origin: Point, cam: Camera) -> Vec<Tile> {
    let c = moved(origin, cam.x, cam.y);
    if c.lat.abs() > 85.05113 {
        return vec![];
    }
    let mut z = (40_075_017. * c.lat.to_radians().cos() * cam.z / 384.)
        .log2()
        .ceil()
        .clamp(0., 14.) as u8;
    let [w, s, e, n] = cam.bounds(0.);
    loop {
        let size = 1i32 << z;
        let (x, y) = xyz(c, size as f64);
        let (_, top) = xyz(moved(origin, w, n), size as f64);
        let (_, bottom) = xyz(moved(origin, e, s), size as f64);
        let dx = (e - w) * size as f64
            / (720. * super::world::METRES_PER_DEGREE * origin.lat.to_radians().cos().max(0.001));
        let left = (x - dx).floor() as i32;
        let right = (x + dx).floor() as i32;
        if z > 0 && (right - left + 1) * (bottom.floor() as i32 - top.floor() as i32 + 1) > 12 {
            z -= 1;
            continue;
        }
        let mut tiles = Vec::new();
        for j in (top.floor() as i32).max(0)..=(bottom.floor() as i32).min(size - 1) {
            for i in left..=right {
                let tile = Tile(z, i.rem_euclid(size), j);
                if !tiles.contains(&tile) {
                    tiles.push(tile)
                }
            }
        }
        tiles.sort_by_key(|Tile(_, i, j)| {
            let d = (*i as f64 + 0.5 - x).abs();
            (1000. * d.min(size as f64 - d).hypot(*j as f64 + 0.5 - y)) as i32
        });
        return tiles;
    }
}

fn number(bytes: &mut &[u8]) -> Option<u32> {
    let mut v = 0;
    for shift in (0..35).step_by(7) {
        let (&b, rest) = bytes.split_first()?;
        *bytes = rest;
        if shift == 28 && b > 15 {
            return None;
        }
        v |= ((b & 127) as u32) << shift;
        if b < 128 {
            return Some(v);
        }
    }
    None
}

fn fields<'a>(
    mut data: &'a [u8],
    mut visit: impl FnMut(u32, &'a [u8]) -> Option<()>,
) -> Option<()> {
    while !data.is_empty() {
        let key = number(&mut data)?;
        if key < 8 {
            return None;
        }
        let len = match key & 7 {
            0 => data.iter().take(10).position(|v| *v < 128)? + 1,
            1 => 8,
            2 => number(&mut data)? as usize,
            5 => 4,
            _ => return None,
        };
        let (field, rest) = data.split_at_checked(len)?;
        visit(key, field)?;
        data = rest;
    }
    Some(())
}

fn text(bytes: &[u8]) -> &str {
    if bytes.len() > 128 {
        return "";
    }
    std::str::from_utf8(bytes).unwrap_or("")
}

// Keep only the encoded overlay layers while geometry is being loaded.
// Reuse the same bounded decoder later, without retaining whole responses.
#[derive(Default)]
pub struct Overlays {
    pub streets: Vec<u8>,
    pub pins: Vec<u8>,
}
impl Overlays {
    fn append(dst: &mut Vec<u8>, layer: &[u8]) {
        dst.push(26);
        let mut n = layer.len();
        while n >= 128 {
            dst.push((n as u8 & 127) | 128);
            n >>= 7;
        }
        dst.push(n as u8);
        dst.extend_from_slice(layer);
    }
}

// One scratch area per source worker. Borrowed protobuf fields never
// survive a call. Only owned, empty storage is passed to the next tile.
#[derive(Default)]
pub struct Decoder {
    scene: Scene,
    paths: Vec<Vec<Point>>,
    features: Vec<(u32, u32)>,
}
impl Decoder {
    pub fn recycle(&mut self, mut scene: Scene) {
        for mut shape in scene.shapes.drain(..) {
            if self.paths.len() < 4096 && shape.vertices.capacity() <= 16 {
                shape.vertices.clear();
                self.paths.push(shape.vertices);
            }
        }
        scene.places.clear();
        if scene.shapes.capacity() > 4096 {
            scene.shapes = Vec::new();
        }
        self.scene = scene;
    }

    pub fn base(&mut self, tile: Tile, data: &[u8]) -> Option<(Scene, Overlays)> {
        let mut later = Overlays::default();
        let scene = parse(self, tile, data, Some(&mut later))?;
        Some((scene, later))
    }

    pub fn decode(&mut self, tile: Tile, data: &[u8]) -> Option<Scene> {
        parse(self, tile, data, None)
    }
}

fn parse(
    decoder: &mut Decoder,
    tile: Tile,
    data: &[u8],
    mut later: Option<&mut Overlays>,
) -> Option<Scene> {
    if data.len() > 2 << 20 {
        return None;
    }
    let mut scene = std::mem::take(&mut decoder.scene);
    let mut budget = 120_000usize;
    fields(data, |key, layer| {
        if key != 26 {
            return Some(());
        }
        if let Some(later) = later.as_deref_mut() {
            let mut name = "";
            fields(layer, |tag, bytes| {
                if tag == 10 {
                    name = text(bytes);
                }
                Some(())
            })?;
            let dst = match name {
                "transportation_name" => Some(&mut later.streets),
                "place" | "poi" => Some(&mut later.pins),
                _ => None,
            };
            if let Some(dst) = dst {
                Overlays::append(dst, layer);
                return Some(());
            }
        }
        let (mut name, mut extent) = ("", 4096);
        let (mut keys, mut values) = (vec![], vec![]);
        let features = &mut decoder.features;
        features.clear();
        let bytes = layer;
        fields(layer, |tag, mut b| {
            match tag {
                10 => name = text(b),
                18 => features.push((
                    (b.as_ptr() as usize - bytes.as_ptr() as usize) as u32,
                    b.len() as u32,
                )),
                26 => keys.push(text(b)),
                34 => {
                    let mut value = "";
                    fields(b, |k, v| {
                        if k == 10 {
                            value = text(v)
                        }
                        Some(())
                    })?;
                    values.push(value);
                }
                40 => extent = number(&mut b)?,
                _ => {}
            }
            (keys.len() + values.len() + features.len() <= 50000).then_some(())
        })?;
        if !(1..=65536).contains(&extent) {
            return None;
        }
        let layer = match name {
            "building" if tile.0 == 14 => "building",
            "water" => "water",
            "waterway" => "stream",
            "landcover" | "landuse" | "park" => "land",
            "transportation" => "road",
            "transportation_name" => "label",
            "place" | "poi" => name,
            _ => return Some(()),
        };
        for &(offset, len) in features.iter() {
            let f = &bytes[offset as usize..(offset + len) as usize];
            let (mut class, mut sub, mut label, mut kind, mut geometry) = ("", "", "", 0, &[][..]);
            fields(f, |k, mut b| {
                match k {
                    18 => {
                        while !b.is_empty() {
                            let key = *keys.get(number(&mut b)? as usize)?;
                            let v = *values.get(number(&mut b)? as usize)?;
                            match key {
                                "class" => class = v,
                                "subclass" => sub = v,
                                "name" => label = v,
                                "name_int" if label.is_empty() => label = v,
                                _ => {}
                            }
                        }
                    }
                    24 => kind = number(&mut b)?,
                    34 => geometry = b,
                    _ => {}
                }
                Some(())
            })?;
            let mut target = layer;
            match (layer, kind) {
                ("poi", 1) => {
                    class = [sub, class]
                        .into_iter()
                        .find(|k| {
                            matches!(
                                *k,
                                "hospital"
                                    | "clinic"
                                    | "pharmacy"
                                    | "chemist"
                                    | "fire_station"
                                    | "police"
                                    | "drinking_water"
                                    | "water_tap"
                                    | "supermarket"
                                    | "convenience"
                                    | "library"
                                    | "town_hall"
                                    | "fuel"
                                    | "camp_site"
                                    | "hardware"
                                    | "station"
                                    | "castle"
                                    | "shelter"
                                    | "doityourself"
                            )
                        })
                        .unwrap_or("");
                    if class.is_empty() {
                        continue;
                    }
                }
                ("place", 1) if !label.is_empty() => {}
                ("road" | "label", 2) => match class {
                    "rail" | "transit" => target = "rail",
                    "minor" => class = "residential",
                    "primary" | "secondary" | "tertiary" | "trunk" | "motorway" | "service"
                    | "pedestrian" | "path" | "track" => {}
                    _ => continue,
                },
                ("land", 3) => match class {
                    "grass" | "park" | "pitch" | "wood" | "forest" | "farmland" | "orchard"
                    | "meadow" => {}
                    "cemetery" | "garden" | "playground" => class = "park",
                    _ if name == "park" => class = "park",
                    _ => continue,
                },
                ("building" | "water", 3) | ("stream", 2) => {}
                _ => continue,
            }
            let mut x = 0i32;
            let mut y = 0i32;
            let mut vertices = Vec::new();
            let mut start = 0;
            let n = (1 << tile.0) as f64;
            let scale = extent as f64;
            let push = |scene: &mut Scene, vertices: &mut Vec<Point>| {
                if vertices.len() >= 2 {
                    scene.shapes.push(Shape {
                        layer: target.into(),
                        class: class.into(),
                        name: if target == "label" {
                            label.into()
                        } else {
                            String::new()
                        },
                        vertices: std::mem::take(vertices),
                    });
                }
                vertices.clear();
            };
            while !geometry.is_empty() {
                let cmd = number(&mut geometry)?;
                let count = cmd >> 3;
                let op = cmd & 7;
                if count == 0 || !matches!(op, 1 | 2 | 7) {
                    return None;
                }
                budget = budget.checked_sub(count as usize)?;
                if op == 7 {
                    if kind != 3 || count != 1 || vertices.len() < start + 3 {
                        return None;
                    }
                    // Mask accumulates signed winding across rings. Keep outlines disjoint.
                    push(&mut scene, &mut vertices);
                    continue;
                }
                if op == 1 {
                    if kind == 2 {
                        push(&mut scene, &mut vertices)
                    }
                    start = vertices.len();
                }
                let delta = |v: u32| ((v >> 1) as i32) ^ -((v & 1) as i32);
                for _ in 0..count {
                    x = x.checked_add(delta(number(&mut geometry)?))?;
                    y = y.checked_add(delta(number(&mut geometry)?))?;
                    if x.unsigned_abs() > extent * 4 || y.unsigned_abs() > extent * 4 {
                        return None;
                    }
                    let u = x as f64 / scale;
                    let v = y as f64 / scale;
                    let point = Point {
                        lon: (tile.1 as f64 + u) * 360. / n - 180.,
                        lat: ((1. - 2. * (tile.2 as f64 + v) / n) * std::f64::consts::PI)
                            .sinh()
                            .atan()
                            .to_degrees(),
                    };
                    if kind == 1 {
                        if (0.0..1.).contains(&u) && (0.0..1.).contains(&v) {
                            scene.places.push(Place {
                                kind: class.into(),
                                name: label.into(),
                                point,
                            });
                        }
                    } else {
                        if vertices.capacity() == 0 {
                            vertices = decoder.paths.pop().unwrap_or_default();
                        }
                        vertices.push(point)
                    }
                    if scene.places.len() > 4096 || scene.shapes.len() > 20000 {
                        return None;
                    }
                }
            }
            push(&mut scene, &mut vertices);
        }
        Some(())
    })?;
    Some(scene)
}

impl Tile {
    pub fn bounds(self, origin: Point) -> [f64; 4] {
        let Tile(z, x, y) = self;
        let n = (1 << z) as f64;
        let p = |i: f64, j: f64| Point {
            lon: i * 360. / n - 180.,
            lat: ((1. - 2. * j / n) * std::f64::consts::PI)
                .sinh()
                .atan()
                .to_degrees(),
        };
        let (cx, _) = super::world::offset(origin, p(x as f64 + 0.5, y as f64));
        let half = 180. * super::world::METRES_PER_DEGREE * origin.lat.to_radians().cos() / n;
        let north = super::world::offset(origin, p(x as f64, y as f64)).1;
        let south = super::world::offset(origin, p(x as f64, y as f64 + 1.)).1;
        [cx - half, south, cx + half, north]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn decode(tile: Tile, data: &[u8]) -> Option<Scene> {
        Decoder::default().decode(tile, data)
    }
    #[test]
    fn dam_and_dateline() {
        let cam = Camera {
            x: 0.,
            y: 0.,
            z: 0.24,
        };
        let p = Point {
            lat: 52.37308,
            lon: 4.89255,
        };
        let tiles = visible(p, cam);
        assert!(tiles.contains(&Tile(14, 8414, 5384)) || tiles.contains(&Tile(14, 8415, 5384)));
        let edge = visible(
            Point {
                lat: 0.,
                lon: 179.99999,
            },
            cam,
        );
        assert!(edge.iter().any(|t| t.1 == 0));
        assert!(edge.iter().any(|t| t.1 == (1 << t.0) - 1));
    }
    #[test]
    fn decode_water_and_reject_truncation() {
        let tile = Tile(1, 1, 1);
        let mut b=b"\x1a\x18\x0a\x05water\x12\x0d\x18\x03\x22\x09\x09\x00\x00\x12\x10\x00\x00\x10\x0f\x28\x10".to_vec();
        let s = decode(tile, &b).unwrap();
        assert_eq!(s.shapes[0].vertices[1].lon, 90.);
        let mut decoder = Decoder::default();
        let first = decoder.decode(tile, &b).unwrap();
        let addr = first.shapes[0].vertices.as_ptr();
        decoder.recycle(first);
        let next = decoder.decode(tile, &b).unwrap();
        assert_eq!(next.shapes.len(), 1);
        assert_eq!(next.shapes[0].vertices.as_ptr(), addr);
        assert_eq!(next.shapes[0].vertices.len(), s.shapes[0].vertices.len());
        b.pop();
        assert!(decode(tile, &b).is_none());
        assert!(decode(tile, &[255; 20]).is_none());
    }
    #[test]
    #[ignore = "optional local OpenFreeMap sample"]
    fn dam_sample() {
        for x in 8414..=8415 {
            for y in 5383..=5385 {
                let bytes = std::fs::read(format!(
                    "{}/{x}-{y}.pbf",
                    std::env::var("ATLAS_SAMPLE").unwrap()
                ))
                .unwrap();
                let tile = Tile(14, x, y);
                let s = decode(tile, &bytes).unwrap();
                let (base, overlays) = Decoder::default().base(tile, &bytes).unwrap();
                assert!(base.places.is_empty());
                let streets = decode(tile, &overlays.streets).unwrap();
                let pins = decode(tile, &overlays.pins).unwrap();
                assert_eq!(base.shapes.len() + streets.shapes.len(), s.shapes.len());
                assert_eq!(pins.places.len(), s.places.len());
                eprintln!(
                    "{x}/{y}: {} shapes {} places",
                    s.shapes.len(),
                    s.places.len()
                );
                assert!(!s.shapes.is_empty() && !s.places.is_empty());
            }
        }
    }
}
