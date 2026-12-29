pub use crate::archive::Atlas;
#[cfg(test)]
use std::path::Path;
use violet::faceplate as fp;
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
    /// A street's name; empty where the map set gives none.
    pub name: String,
    pub vertices: Vec<Point>,
}
#[derive(Clone, Debug)]
pub struct Place {
    pub kind: String,
    pub name: String,
    pub point: Point,
}

/// A point of the map with its place on the ground (metres east and north of the origin).
#[derive(Clone)]
pub struct Site {
    pub place: Place,
    pub id: String,
    pub x: f64,
    pub y: f64,
}

impl Site {
    pub fn new(place: Place, origin: Point) -> Self {
        let (x, y) = offset(origin, place.point);
        Self { id: place.id(), place, x, y }
    }
}

/// The layers of the map, as Lastbook has them: (its key in the design's data, its name,
/// the figure of a kind that has none of its own).
pub const LAYERS: [(&str, &str); 5] = [
    ("help", "Help"),
    ("water", "Water"),
    ("supply", "Supplies"),
    ("food", "Food"),
    ("place", "Places"),
];
/// The layer of places that are shown for what they are, not for what they give.
pub const PLACE: usize = 4;

/// The design's word for a kind of point (os/world.js); Lastbook's own tags are read as these.
fn word(kind: &str) -> &str {
    match kind {
        "drinking_water" | "water_tap" => "tap",
        "water_well" => "pump",
        "water_tower" => "water tower",
        "doctors" => "doctor",
        "fire_station" => "fire station",
        "supermarket" | "convenience" => "food shop",
        "doityourself" => "hardware",
        "perennial_veg" => "berries",
        "camp_site" => "campsite",
        "town_hall" => "town hall",
        "community_centre" => "community building",
        other => other,
    }
}

impl Place {
    /// What kind of point this is, in the design's words ("food shop", "tap").
    pub fn kind_name(&self) -> String {
        word(&self.kind).replace('_', " ")
    }
    /// `name || NAME[kind] || Kind` of os/world.js.
    pub fn label(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }
        match word(&self.kind) {
            "tap" => "Drinking water".into(),
            "pump" => "Well".into(),
            "hardware" => "Hardware store".into(),
            other => {
                let other = other.replace('_', " ");
                let mut letters = other.chars();
                match letters.next() {
                    Some(first) => first.to_uppercase().chain(letters).collect(),
                    None => other,
                }
            }
        }
    }
    /// 0 help · 1 water · 2 supplies · 3 food · 4 places: Lastbook's own groups (round 23,
    /// its web/map.js; os/data/map.json of the design). Schools, universities and the rest
    /// that no layer of Lastbook's holds are places.
    pub fn layer(&self) -> usize {
        match word(&self.kind) {
            "hospital" | "clinic" | "pharmacy" | "chemist" | "doctor" | "dentist" | "fire station"
            | "police" | "shelter" | "community building" | "town hall" | "library" => 0,
            "tap" | "spring" | "pump" | "water tower" | "reservoir" | "lake" | "pond" | "dam" => 1,
            "food shop" | "hardware" | "fuel" | "campsite" => 2,
            "orchard" | "vineyard" | "berries" => 3,
            _ => PLACE,
        }
    }
    /// The caution printed with a kind (CAUTION in os/world.js, after Lastbook).
    pub fn note(&self) -> Option<&'static str> {
        match word(&self.kind) {
            "pump" => Some("Untested water. Filter, then boil or disinfect before drinking."),
            "spring" => Some("Mapped spring. Treat the water before drinking."),
            "tap" => Some("Drinking-water tap. Check that it still runs."),
            "orchard" => Some("From the land-use map: usually right for large orchards."),
            "shelter" => Some("A structure for shelter. It may be locked or in use."),
            "pharmacy" | "food shop" | "hardware" => Some("Opening hours are not known offline."),
            "chemist" => Some("A chemist’s shop, not a pharmacy. Opening hours are not known offline."),
            "water tower" => Some("A water tower: a landmark, not a place to draw water."),
            "pond" | "lake" | "reservoir" => Some("Untested water. Filter, then boil or disinfect before drinking."),
            _ => None,
        }
    }
    /// The figure of dots that says what the point is: by its kind, else by its layer
    /// (handoff/data/figures.json, through the shared table).
    pub fn figure(&self) -> &'static str {
        fp::art::figure(word(&self.kind))
            .or_else(|| fp::art::layer_figure(LAYERS[self.layer()].0))
            .unwrap_or("pin")
    }
    /// The small icon of its layer (the Compass marks points by layer).
    pub fn layer_icon(&self) -> &'static str {
        fp::art::layer_figure(LAYERS[self.layer()].0).unwrap_or("pin")
    }
    /// A name on the map, not a point: a town, a part of one, a square.
    pub fn settlement(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "city" | "town" | "village" | "hamlet" | "suburb" | "settlement" | "locality"
                | "square" | "neighbourhood" | "quarter"
        )
    }
    /// Towns, their parts and villages are named at every height; lesser names only close up.
    pub fn large(&self) -> bool {
        matches!(self.kind.as_str(), "city" | "town" | "suburb" | "village")
    }
    /// A landmark that stays on the map whatever layer is shown (SHOWN_PLACES of os/apps/maps.js;
    /// round 23: a town hall is help now, in Lastbook's groups).
    pub fn landmark(&self) -> bool {
        matches!(word(&self.kind), "castle" | "station")
    }
    /// What the point is called by, so every list of points can be put in one order that
    /// has nothing to do with the view: its name (or kind) and where it is.
    pub fn id(&self) -> String {
        let name = if self.name.trim().is_empty() { self.kind_name() } else { self.name.to_lowercase() };
        let mut slug = String::with_capacity(name.len() + 24);
        let mut gap = false;
        for c in name.chars() {
            if c.is_ascii_alphanumeric() {
                if gap && !slug.is_empty() {
                    slug.push('-');
                }
                slug.push(c);
                gap = false;
            } else {
                gap = true;
            }
        }
        format!("{slug}-{:.0}-{:.0}", self.point.lat * 1e6, self.point.lon * 1e6)
    }
}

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
    fn the_bundled_set_is_read_whole() {
        // apps/lib/atlas/maps/berlin.vmap, from the design's os/data/map.json (f0176a7): 5194
        // buildings, 4252 roads, 678 pieces of green, 15 waters, 21 streams, 206 rails, 420 points
        // and 2 names. Maps reads the ground once at its first scale (a reach of 3 km and more) and
        // keeps it while coming closer, so every shape must come back, not the first 8192
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/maps/berlin.vmap");
        let s = Atlas::open(Path::new(path)).unwrap().around(Point { lat: 52.52, lon: 13.405 }, 3000.).unwrap();
        let count = |layer: &str| s.shapes.iter().filter(|x| x.layer == layer).count();
        assert_eq!((count("building"), count("road"), count("land"), count("water"), count("river"), count("rail")), (5194, 4252, 678, 15, 21, 206));
        assert_eq!(s.places.len(), 422);
        assert_eq!(s.places.iter().filter(|p| p.settlement()).count(), 2);
    }
    fn place(kind: &str, name: &str) -> Place {
        Place { kind: kind.into(), name: name.into(), point: Point { lat: 50.18, lon: 8.51 } }
    }
    #[test]
    fn a_kind_has_its_figure_its_layer_and_its_caution() {
        // handoff/data/figures.json and os/world.js
        for (kind, figure, layer) in [
            ("pharmacy", "pill", 0), ("doctor", "plus", 0), ("dentist", "tooth", 0), ("fire station", "flame", 0), ("police", "shield", 0),
            ("shelter", "roof", 0), ("community building", "people", 0), ("tap", "tap", 1), ("spring", "drop", 1), ("pump", "pump", 1),
            ("food shop", "bag", 2), ("hardware", "box", 2), ("fuel", "fuel", 2), ("campsite", "tent", 2), ("orchard", "tree", 3),
            ("castle", "castle", 4), ("viewpoint", "eye", 4), ("town hall", "flag", 0), ("school", "book", 4), ("church", "chapel", 4),
            ("station", "train", 4), ("hill", "peak", 4),
        ] {
            let p = place(kind, "");
            assert_eq!((p.figure(), p.layer()), (figure, layer), "{kind}");
        }
        // a kind that is not listed takes the figure of its layer
        assert_eq!(place("vineyard", "").figure(), "tree");
        assert_eq!(place("monument", "").figure(), "home");
        assert_eq!(place("church", "").layer_icon(), "home");
        // Lastbook's own tags are read as the design's kinds
        assert_eq!((place("drinking_water", "").figure(), place("drinking_water", "").kind_name()), ("tap", "tap".to_string()));
        assert_eq!((place("fire_station", "").figure(), place("supermarket", "").kind_name()), ("flame", "food shop".to_string()));
        assert_eq!(place("spring", "").note(), Some("Mapped spring. Treat the water before drinking."));
        assert_eq!(place("castle", "").note(), None);
    }
    #[test]
    fn the_points_stand_in_lastbooks_own_groups() {
        // round 23 (HANDOFF "Maps shows Lastbook's map"; lastbook web/map.js): chemist, library and
        // town hall are help, do-it-yourself stores hardware, schools and universities places
        for (kind, layer) in [
            ("hospital", 0), ("clinic", 0), ("doctors", 0), ("chemist", 0), ("community_centre", 0), ("town_hall", 0), ("library", 0),
            ("drinking_water", 1), ("water_well", 1), ("reservoir", 1), ("lake", 1), ("pond", 1), ("dam", 1), ("water_tower", 1),
            ("supermarket", 2), ("convenience", 2), ("doityourself", 2), ("hardware", 2), ("camp_site", 2),
            ("orchard", 3), ("vineyard", 3), ("berries", 3), ("perennial_veg", 3),
            ("school", 4), ("university", 4),
        ] {
            assert_eq!(place(kind, "").layer(), layer, "{kind}");
        }
        assert_eq!((place("doityourself", "").kind_name(), place("doityourself", "").label()), ("hardware".to_string(), "Hardware store".to_string()));
        assert_eq!((place("chemist", "").figure(), place("library", "").figure(), place("pond", "").figure()), ("pill", "book", "drop"));
        assert_eq!(place("chemist", "").note(), Some("A chemist\u{2019}s shop, not a pharmacy. Opening hours are not known offline."));
        assert_eq!(place("water tower", "").note(), Some("A water tower: a landmark, not a place to draw water."));
        assert_eq!(place("pond", "").note(), Some("Untested water. Filter, then boil or disinfect before drinking."));
        assert_eq!(place("hardware", "").note(), Some("Opening hours are not known offline."));
        // a town hall is no longer a landmark that stays whatever layer is shown (os/apps/maps.js)
        assert!(!place("town hall", "Rotes Rathaus").landmark() && place("station", "").landmark());
    }
    #[test]
    fn a_place_is_called_by_its_name_or_by_what_it_is() {
        assert_eq!(place("pharmacy", "Hof-Apotheke").label(), "Hof-Apotheke");
        assert_eq!(place("spring", "").label(), "Spring");
        assert_eq!(place("tap", "").label(), "Drinking water");
        assert_eq!(place("pump", " ").label(), "Well");
        assert_eq!(place("food shop", "").label(), "Food shop");
        // names on the map are not points: they are not gathered and not listed
        assert!(place("town", "Kronberg im Taunus").settlement() && place("square", "Dorfplatz").settlement());
        assert!(place("town", "").large() && !place("locality", "").large());
        assert!(!place("castle", "Burg").settlement() && place("castle", "Burg").landmark());
        // the identifier says nothing about the view, and two places never share one
        assert_eq!(place("pharmacy", "Hof-Apotheke").id(), "hof-apotheke-50180000-8510000");
        assert_eq!(place("spring", "").id(), "spring-50180000-8510000");
        assert_eq!((far(704.9), far(1240.0), far(3.0)), ("700 m".to_string(), "1.2 km".to_string(), "10 m".to_string()));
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
