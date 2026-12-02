pub use crate::archive::Atlas;
#[cfg(test)]
use std::path::Path;
use violet::location::Point;

pub const METRES_PER_DEGREE: f64 = std::f64::consts::PI * 6_371_000.0 / 180.0;

pub fn offset(center: Point, point: Point) -> (f64, f64) {
    let lon = (point.lon - center.lon + 180.0).rem_euclid(360.0) - 180.0;
    (
        lon * METRES_PER_DEGREE * center.lat.to_radians().cos(),
        (point.lat - center.lat) * METRES_PER_DEGREE,
    )
}

pub fn moved(point: Point, east: f64, north: f64) -> Point {
    Point {
        lat: (point.lat + north / METRES_PER_DEGREE).clamp(-89.99, 89.99),
        lon: (point.lon
            + east / (METRES_PER_DEGREE * point.lat.to_radians().cos().max(0.0001))
            + 180.)
            .rem_euclid(360.)
            - 180.,
    }
}
pub fn distance(origin: Point, target: Point) -> f64 {
    let (x, y) = offset(origin, target);
    x.hypot(y)
}
pub fn bearing(origin: Point, target: Point) -> f64 {
    let (x, y) = offset(origin, target);
    x.atan2(y).to_degrees().rem_euclid(360.)
}
pub fn far(m: f64) -> String {
    if m < 1000. {
        format!("{} m", ((m / 10.).round() as i32).max(1) * 10)
    } else {
        format!("{:.1} km", m / 1000.)
    }
}

pub struct Shape {
    pub layer: String,
    pub class: String,
    pub vertices: Vec<Point>,
}
#[derive(Clone)]
pub struct Place {
    pub kind: String,
    pub name: String,
    pub point: Point,
}
impl Place {
    pub fn label(&self) -> String {
        if self.name.trim().is_empty() {
            self.kind.replace('_', " ")
        } else {
            self.name.clone()
        }
    }
    pub fn layer(&self) -> usize {
        match self.kind.as_str() {
            "hospital" | "clinic" | "pharmacy" | "doctors" | "doctor" | "dentist"
            | "fire_station" | "fire station" | "police" | "shelter" => 0,
            "drinking_water" | "spring" | "water_well" | "water_tap" | "tap" | "pump"
            | "reservoir" => 1,
            "supermarket" | "convenience" | "hardware" | "fuel" | "camp_site" | "food shop" => 2,
            "orchard" | "vineyard" | "berries" => 3,
            _ => 4,
        }
    }
    pub fn note(&self) -> Option<&'static str> {
        match self.kind.as_str() {
            "spring" => Some("Mapped spring. Treat the water before drinking."),
            "tap" | "drinking_water" | "water_tap" => {
                Some("Drinking-water tap. Check that it still runs.")
            }
            "pump" | "water_well" => Some("Untested water. Treat it before drinking."),
            "orchard" => Some("From the land-use map. Check access locally."),
            "shelter" => Some("A structure for shelter. It may be locked or in use."),
            "pharmacy" | "food shop" | "supermarket" | "convenience" => {
                Some("Opening hours are not known offline.")
            }
            _ => None,
        }
    }
    pub fn figure(&self) -> &'static str {
        match self.kind.as_str() {
            "pharmacy" | "clinic" | "hospital" => "aid",
            "fire station" | "fire_station" => "flame",
            "police" => "lock",
            "shelter" => "roof",
            "food shop" | "supermarket" | "convenience" => "bag",
            "fuel" => "fuel",
            "campsite" | "camp_site" => "tent",
            "castle" => "castle",
            "viewpoint" => "eye",
            "hill" => "arrow-up",
            "water tower" | "water_tower" => "drop",
            _ => LAYERS[self.layer()].1,
        }
    }
    pub fn settlement(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "city" | "town" | "village" | "hamlet" | "suburb" | "settlement"
        )
    }
}
pub const LAYERS: [(&str, &str); 5] = [
    ("Help", "plus"),
    ("Water", "drop"),
    ("Supplies", "box"),
    ("Food", "tree"),
    ("Places", "home"),
];

#[derive(Default)]
pub struct Scene {
    pub shapes: Vec<Shape>,
    pub places: Vec<Place>,
}

pub(crate) fn unpack(blob: &[u8], mut part: impl FnMut(Vec<Point>)) {
    if blob.len() % 4 != 0 {
        return;
    }
    let mut ints = blob
        .chunks_exact(4)
        .map(|b| i32::from_le_bytes(b.try_into().unwrap()));
    let Some(n) = ints.next() else { return };
    if n < 0 || n as usize > ints.len() {
        return;
    }
    for _ in 0..n {
        let Some(count) = ints.next() else { return };
        if count < 0 || count as usize > ints.len() / 2 {
            return;
        }
        let (mut x, mut y) = (0i64, 0i64);
        let mut points = Vec::with_capacity(count as usize);
        for _ in 0..count {
            x += i64::from(ints.next().unwrap());
            y += i64::from(ints.next().unwrap());
            if !(-180_000_000..=180_000_000).contains(&x)
                || !(-90_000_000..=90_000_000).contains(&y)
            {
                return;
            }
            points.push(Point {
                lon: x as f64 / 1e6,
                lat: y as f64 / 1e6,
            });
        }
        if !points.is_empty() {
            part(points)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_lastbook_source_when_supplied() {
        if let Ok(p) = std::env::var("LASTBOOK_TEST_DB") {
            let s = Atlas::open(Path::new(&p))
                .unwrap()
                .around(
                    Point {
                        lat: 52.52,
                        lon: 13.405,
                    },
                    1000.,
                )
                .unwrap();
            assert!(!s.shapes.is_empty());
            assert!(s.places.iter().any(|p| !p.name.is_empty()));
        }
    }
    #[test]
    fn malformed_geometry_and_antimeridian() {
        let mut n = 0;
        unpack(&[1, 0, 0, 0, 255, 255, 255, 127], |_| n += 1);
        assert_eq!(n, 0);
        let (dx, _) = offset(
            Point {
                lat: 0.,
                lon: 179.999,
            },
            Point {
                lat: 0.,
                lon: -179.999,
            },
        );
        assert!((dx - 222.39).abs() < 1.);
    }
}
