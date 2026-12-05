//! Spatial blocks of native Lastbook geometry, indexed by their geographic extent.
use super::world::{moved, unpack, Place, Scene, Shape};
use std::cell::RefCell;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use violet::location::Point;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid offline map")
}
fn take<'a>(bytes: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
    let (head, tail) = bytes.split_at_checked(n).ok_or_else(invalid)?;
    *bytes = tail;
    Ok(head)
}
fn word<const N: usize>(bytes: &mut &[u8]) -> io::Result<[u8; N]> {
    take(bytes, N)?.try_into().map_err(|_| invalid())
}
fn bounds(bytes: &mut &[u8]) -> io::Result<[i32; 4]> {
    Ok([
        i32::from_le_bytes(word(bytes)?),
        i32::from_le_bytes(word(bytes)?),
        i32::from_le_bytes(word(bytes)?),
        i32::from_le_bytes(word(bytes)?),
    ])
}
fn intersects(b: [i32; 4], q: [i32; 4]) -> bool {
    b[2] >= q[0] && b[0] <= q[2] && b[3] >= q[1] && b[1] <= q[3]
}
struct Block {
    bounds: [i32; 4],
    offset: u64,
    size: usize,
}
pub struct Atlas {
    file: RefCell<File>,
    blocks: Vec<Block>,
}
impl Atlas {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        let mut header = [0u8; 12];
        file.read_exact(&mut header)?;
        if &header[..8] != b"VLATLAS1" {
            return Err(invalid());
        }
        let count = u32::from_le_bytes(header[8..].try_into().unwrap()) as usize;
        if count > 1_000_000 || 12 + 28 * count as u64 > length {
            return Err(invalid());
        }
        let mut raw = vec![0; 28 * count];
        file.read_exact(&mut raw)?;
        let mut bytes = raw.as_slice();
        let mut blocks = Vec::with_capacity(count);
        for _ in 0..count {
            let bounds = bounds(&mut bytes)?;
            let offset = u64::from_le_bytes(word(&mut bytes)?);
            let size = u32::from_le_bytes(word(&mut bytes)?) as usize;
            if size > 4 * 1024 * 1024
                || offset < 12 + count as u64 * 28
                || offset
                    .checked_add(size as u64)
                    .is_none_or(|end| end > length)
            {
                return Err(invalid());
            }
            blocks.push(Block {
                bounds,
                offset,
                size,
            });
        }
        Ok(Self {
            file: RefCell::new(file),
            blocks,
        })
    }
    /// Every shape and place within `radius` metres of a point, nearest places first.
    pub fn around(&self, center: Point, radius: f64) -> io::Result<Scene> {
        self.read(center, radius, true, true)
    }
    /// The places alone: what Maps gathers and the Compass points to. They are asked for
    /// about a fixed point, so the set does not change while the map is moved.
    pub fn places(&self, center: Point, radius: f64) -> io::Result<Vec<Place>> {
        Ok(self.read(center, radius, false, true)?.places)
    }
    fn read(&self, center: Point, radius: f64, shapes: bool, places: bool) -> io::Result<Scene> {
        let low = moved(center, -radius, -radius);
        let high = moved(center, radius, radius);
        let intervals = if low.lon <= high.lon {
            vec![(low.lon, high.lon)]
        } else {
            vec![(low.lon, 180.), (-180., high.lon)]
        };
        let queries: Vec<_> = intervals
            .iter()
            .map(|&(w, e)| {
                [
                    (w * 1e6).floor() as i32,
                    (low.lat * 1e6).floor() as i32,
                    (e * 1e6).ceil() as i32,
                    (high.lat * 1e6).ceil() as i32,
                ]
            })
            .collect();
        let visible = |b| queries.iter().any(|&q| intersects(b, q));
        let mut scene = Scene::default();
        // A bound for a damaged or foreign file, not for a real set: the centre of Berlin
        // (berlin.vmap, round 23) holds 10 366 shapes within the reach Maps reads at its first
        // scale (3 km and more, kept while it comes closer), and at 8192 buildings were dropped
        // where the blocks ran out (seen at street scale).
        const SHAPES: usize = 32_768;
        let mut file = self.file.borrow_mut();
        let mut data = Vec::new();
        for block in self.blocks.iter().filter(|b| visible(b.bounds)) {
            data.resize(block.size, 0);
            file.seek(SeekFrom::Start(block.offset))?;
            file.read_exact(&mut data)?;
            let mut records = data.as_slice();
            while !records.is_empty() {
                let box_ = bounds(&mut records)?;
                let kind = word::<1>(&mut records)?[0];
                let ls = u16::from_le_bytes(word(&mut records)?) as usize;
                let cs = u16::from_le_bytes(word(&mut records)?) as usize;
                let ns = u16::from_le_bytes(word(&mut records)?) as usize;
                let gs = u32::from_le_bytes(word(&mut records)?) as usize;
                let layer = take(&mut records, ls)?;
                let class = take(&mut records, cs)?;
                let name = take(&mut records, ns)?;
                let geo = take(&mut records, gs)?;
                if !visible(box_) {
                    continue;
                }
                let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
                match kind {
                    0 if shapes && scene.shapes.len() < SHAPES => unpack(geo, |vertices| {
                        scene.shapes.push(Shape {
                            layer: text(layer),
                            class: text(class),
                            name: text(name),
                            vertices,
                        })
                    }),
                    1 if places && scene.places.len() < 4096 => scene.places.push(Place {
                        kind: text(class),
                        name: text(name),
                        point: Point {
                            lon: box_[0] as f64 / 1e6,
                            lat: box_[1] as f64 / 1e6,
                        },
                    }),
                    0 | 1 => {}
                    _ => return Err(invalid()),
                }
            }
        }
        scene.shapes.sort_by_key(|s| match s.layer.as_str() {
            "land" => 0,
            "water" | "river" => 1,
            "building" | "bldg" => 2,
            "road" => 3,
            _ => 4,
        });
        scene.places.sort_by(|a, b| {
            super::world::distance(center, a.point)
                .total_cmp(&super::world::distance(center, b.point))
        });
        Ok(scene)
    }
}
