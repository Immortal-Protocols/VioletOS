//! The ground close by: land, water, buildings, roads and their names, in the system's own
//! greys (HANDOFF 7, the cell of Maps, and 7.1 "Tones"). Drawn as `paint()` in os/apps/maps.js
//! draws it; every tone is a role of the look in use.
use super::camera::{self, Camera};
use super::draw::{self, Mask};
use super::world::{offset, Place, Scene};
use violet::faceplate::{self as fp, Typography};
use violet::location::Point;
use violet::{Canvas, Color};
use super::draw::mixed as mix;

/// A shape on the ground, in metres east and north of the map's origin, with the box it lies in.
pub struct Feature {
    /// Land: the index of its class. A road: its rank. A stream: its width class.
    pub class: u8,
    pub name: String,
    pub bounds: [f32; 4],
    pub points: Vec<(f32, f32)>,
}

/// The classes of land that are drawn, in the order they are laid, and how far each is
/// moved from the land's tone toward `level`.
pub const LAND: [(&str, f32); 6] = [("farm", 0.07), ("grass", 0.16), ("orchard", 0.24), ("park", 0.30), ("wood", 0.50), ("pitch", 0.20)];
/// The width of a road by its rank (0 a path … 5), at the first scale.
pub const ROAD: [f32; 6] = [0.9, 1.5, 2.6, 3.6, 4.6, 5.6];

#[derive(Default)]
pub struct Ground {
    pub land: Vec<Feature>,
    pub water: Vec<Feature>,
    pub streams: Vec<Feature>,
    pub buildings: Vec<Feature>,
    pub roads: Vec<Feature>,
    pub rail: Vec<Feature>,
}

fn land_class(class: &str) -> Option<u8> {
    let class = match class {
        "forest" => "wood",
        "meadow" => "grass",
        "farmland" => "farm",
        other => other,
    };
    LAND.iter().position(|(name, _)| *name == class).map(|i| i as u8)
}

/// The rank of a road by Lastbook's class (OpenStreetMap's): 0 a path … 5 a motorway. The
/// table of the design's tools/map/lastbook.py (round 23): motorway, trunk 5 · primary 4 ·
/// secondary, tertiary 3 · residential, unclassified, living street 2 · pedestrian, service 1 ·
/// footway, path, track 0.
pub fn road_rank(class: &str) -> u8 {
    match class {
        "motorway" | "trunk" => 5,
        "motorway_link" | "trunk_link" | "primary" => 4,
        "primary_link" | "secondary" | "secondary_link" | "tertiary" => 3,
        "tertiary_link" | "residential" | "living_street" | "unclassified" => 2,
        "service" | "pedestrian" => 1,
        _ => 0,
    }
}

impl Ground {
    pub fn of(scene: &Scene, origin: Point) -> Self {
        let mut ground = Self::default();
        for shape in &scene.shapes {
            let points: Vec<(f32, f32)> = shape
                .vertices
                .iter()
                .map(|p| {
                    let (x, y) = offset(origin, *p);
                    (x as f32, y as f32)
                })
                .collect();
            if points.len() < 2 {
                continue;
            }
            let mut bounds = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
            for p in &points {
                bounds = [bounds[0].min(p.0), bounds[1].min(p.1), bounds[2].max(p.0), bounds[3].max(p.1)];
            }
            let feature = |class: u8| Feature { class, name: shape.name.clone(), bounds, points: points.clone() };
            match shape.layer.as_str() {
                "land" | "beach" => {
                    if let Some(class) = land_class(&shape.class) {
                        ground.land.push(feature(class));
                    }
                }
                "water" => ground.water.push(feature(0)),
                // Lastbook's own sets call the layer "bldg" (HANDOFF round 23); the bundled one "building"
                "building" | "bldg" => ground.buildings.push(feature(0)),
                "road" | "roads" => ground.roads.push(feature(road_rank(&shape.class))),
                "rail" | "railway" => ground.rail.push(feature(0)),
                _ => ground.streams.push(feature(if shape.class == "river" { 2 } else { 1 })),
            }
        }
        ground
    }
    pub fn is_empty(&self) -> bool {
        self.land.is_empty() && self.water.is_empty() && self.roads.is_empty() && self.buildings.is_empty()
    }
}

/// The tones of the map: role tokens and mixtures of them, nothing else.
pub struct Tones {
    pub land: Color,
    /// The tone below the land: `level` on a light ground, `recess` on a dark one.
    pub sea: Color,
    pub road: Color,
    pub casing: Color,
    pub building: Color,
    pub areas: [Color; 6],
    pub ink_1: Color,
    pub ink_2: Color,
    pub ink_3: Color,
    pub strong: Color,
    pub on_strong: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// A disc of several places: `strong` moved 36 % toward the land.
    pub disc: Color,
    /// The number printed in that disc, measured against it.
    pub on_disc: Color,
}

use violet::faceplate::colours::{print_on, NEED};

impl Tones {
    pub fn now() -> Self {
        let (g, b) = (fp::g(), fp::b());
        let land = mix(g.chassis, b.key, 0.45);
        let level = g.level;
        let green = |c: Color| c >> 8 & 0xff;
        // a dark map with a pale sea reads as a negative: there the sea is the recess
        let sea = if green(level) > green(land) { g.recess } else { level };
        Self {
            land,
            sea,
            road: b.key,
            casing: mix(land, level, 0.8),
            building: mix(land, level, 0.34),
            areas: LAND.map(|(_, share)| mix(land, level, share)),
            // the land is a mixture of the ground and the boxes, a tone of its own: the ground's
            // print is measured against it here, so a name on the map reads in every pair of
            // colours (print is computed, 2 December: printOn in os/colours.js)
            ink_1: print_on(land, g.ink_1, NEED[0]),
            ink_2: print_on(land, g.ink_2, NEED[1]),
            ink_3: print_on(land, g.ink_3, NEED[2]),
            strong: g.strong,
            on_strong: g.on_strong,
            accent: g.accent,
            on_accent: g.on_accent,
            disc: mix(g.strong, land, 0.36),
            on_disc: print_on(mix(g.strong, land, 0.36), g.on_strong, NEED[1]),
        }
    }
}

/// What already has its room on the map: the middle of a box and its size, in pixels.
pub type Taken = Vec<[f32; 4]>;

pub fn clash(taken: &Taken, x: f32, y: f32, w: f32, h: f32) -> bool {
    taken.iter().any(|b| (b[0] - x).abs() < (b[2] + w) / 2.0 && (b[1] - y).abs() < (b[3] + h) / 2.0)
}

/// The land, the water, the buildings, the roads and the rails, as the camera sees them.
pub fn paint(cv: &mut Canvas, ground: &Ground, cam: &Camera, tones: &Tones) {
    let area = fp::bounds(0.0, camera::TOP, camera::WIDTH, camera::HEIGHT);
    let before = cv.clip();
    cv.set_clip(area);
    cv.fill(area, tones.land);
    let z = cam.z as f32;
    let view = cam.bounds(12.0).map(|v| v as f32);
    let seen = |f: &Feature| f.bounds[2] >= view[0] && f.bounds[0] <= view[2] && f.bounds[3] >= view[1] && f.bounds[1] <= view[3];
    let (cx, cy) = (cam.x as f32, cam.y as f32);
    let px = |p: &(f32, f32)| (camera::MIDDLE.0 + (p.0 - cx) * z, camera::MIDDLE.1 - (p.1 - cy) * z);
    let device = |p: &(f32, f32)| {
        let (x, y) = px(p);
        (x * fp::SCALE, y * fp::SCALE)
    };
    let mut mask = Mask::new(area);
    let mut ring: Vec<(f32, f32)> = Vec::new();
    let mut lay = |mask: &mut Mask, f: &Feature| {
        ring.clear();
        ring.extend(f.points.iter().map(device));
        mask.ring(&ring);
    };
    // growing things in steps of grey: fields barely, grass, orchards, parks, woods darkest
    for class in 0..LAND.len() as u8 {
        let mut any = false;
        for f in ground.land.iter().filter(|f| f.class == class && seen(f)) {
            lay(&mut mask, f);
            any = true;
        }
        if any {
            mask.fill(cv, tones.areas[class as usize], 1.0);
        }
    }
    for f in ground.water.iter().filter(|f| seen(f)) {
        lay(&mut mask, f);
    }
    mask.fill(cv, tones.sea, 1.0);
    let mut line: Vec<(f32, f32)> = Vec::new();
    let mut run = |cv: &mut Canvas, f: &Feature, width: f32, tone: Color, dash: Option<(f32, f32)>| {
        line.clear();
        line.extend(f.points.iter().map(px));
        draw::stroke(cv, &line, width, tone, dash);
    };
    for f in ground.streams.iter().filter(|f| seen(f)) {
        let width: f32 = if f.class == 2 { 3.0 } else { 1.2 };
        run(cv, f, width * (z / 0.3).clamp(0.7, 2.4), tones.sea, None);
    }
    if cam.z >= 0.42 {
        for f in ground.buildings.iter().filter(|f| seen(f)) {
            lay(&mut mask, f);
        }
        mask.fill(cv, tones.building, 1.0);
    }
    // roads: lesser ones first; each gets its edge, then its fill, so crossings join
    let grow = (z / 0.3).clamp(0.6, 3.6);
    let least: u8 = if cam.z < 0.1 { 3 } else if cam.z < 0.2 { 2 } else if cam.z < 0.3 { 1 } else { 0 };
    if least == 0 {
        for f in ground.roads.iter().filter(|f| f.class == 0 && seen(f)) {
            run(cv, f, (ROAD[0] * grow * 0.6).max(1.0), tones.casing, Some((3.0, 3.0)));
        }
    }
    for edge in [true, false] {
        for rank in least.max(1)..=5 {
            let width = ROAD[rank as usize] * grow;
            if edge && width < 1.7 {
                continue;
            }
            let tone = if edge || width < 1.7 { tones.casing } else { tones.road };
            for f in ground.roads.iter().filter(|f| f.class == rank && seen(f)) {
                run(cv, f, if edge { width + 1.6 } else { width }, tone, None);
            }
        }
    }
    for f in ground.rail.iter().filter(|f| seen(f)) {
        run(cv, f, 1.2, tones.ink_3, Some((6.0, 4.0)));
    }
    cv.set_clip(before);
}

/// The names of places close by, which give way to what has its room already, and the names
/// of streets, lying along their longest piece, once each.
pub fn names(cv: &mut Canvas, f: &Typography, ground: &Ground, places: &[(Place, f64, f64)], cam: &Camera, tones: &Tones, taken: &mut Taken) {
    let area = fp::bounds(0.0, camera::TOP, camera::WIDTH, camera::HEIGHT);
    let before = cv.clip();
    cv.set_clip(area);
    let (fine, caption) = (fp::t().fine, fp::t().caption);
    // the reference counts in the canvas's own pixels, which begin under the band
    let (w, h) = (camera::WIDTH, camera::HEIGHT);
    for (place, x, y) in places {
        let large = place.large();
        if !large && cam.z < 0.6 {
            continue;
        }
        let (px, py) = cam.to_px(*x, *y);
        let name = place.label();
        let width = name.chars().count() as f32 * if large { 7.5 } else { 5.5 };
        let cy = py - camera::TOP;
        if px < -40.0 || cy < 0.0 || px > w + 40.0 || cy > h || clash(taken, px, py, width, 16.0) {
            continue;
        }
        taken.push([px, py, width, 16.0]);
        let town = matches!(place.kind.as_str(), "town" | "city");
        let text = if town { name } else { name.to_lowercase() };
        draw::print(cv, f, if town { caption } else { fine }, &text, px, py, 0.0, tones.ink_2, Some(tones.land), 1.0);
    }
    if cam.z >= 0.95 {
        let view = cam.bounds(0.0).map(|v| v as f32);
        let mut named: Vec<&str> = Vec::new();
        for road in &ground.roads {
            let b = road.bounds;
            if road.class < 2 || road.name.is_empty() || named.contains(&road.name.as_str()) || road.points.len() < 2 {
                continue;
            }
            if !(b[2] >= view[0] && b[0] <= view[2] && b[3] >= view[1] && b[1] <= view[3]) {
                continue;
            }
            let (mut best, mut at) = (0.0f32, 0);
            for (i, pair) in road.points.windows(2).enumerate() {
                let d = (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
                if d > best {
                    (best, at) = (d, i);
                }
            }
            let width = road.name.chars().count() as f32 * 5.4;
            if best * (cam.z as f32) < width * 0.9 {
                continue;
            }
            let (a, b) = (road.points[at], road.points[at + 1]);
            let (ax, ay) = cam.to_px(f64::from(a.0), f64::from(a.1));
            let (bx, by) = cam.to_px(f64::from(b.0), f64::from(b.1));
            let (x, y) = ((ax + bx) / 2.0, (ay + by) / 2.0);
            let cy = y - camera::TOP;
            if x < 20.0 || cy < 10.0 || x > w - 20.0 || cy > h - 10.0 || clash(taken, x, y, width, width * 0.6) {
                continue;
            }
            let mut angle = (by - ay).atan2(bx - ax);
            if angle > std::f32::consts::FRAC_PI_2 {
                angle -= std::f32::consts::PI;
            }
            if angle < -std::f32::consts::FRAC_PI_2 {
                angle += std::f32::consts::PI;
            }
            named.push(&road.name);
            taken.push([x, y, width, 14.0]);
            draw::print(cv, f, fine, &road.name, x, y, angle, tones.ink_3, Some(tones.land), 1.0);
        }
    }
    cv.set_clip(before);
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};

    fn hex(c: Color) -> u32 {
        c & 0x00ff_ffff
    }

    #[test]
    fn the_tones_of_the_map_are_roles_and_mixtures_of_roles() {
        // ivory, light: chassis E0DFD8, key F3F2ED, level BEBDB4
        wear(settings_from(&[]));
        let tones = Tones::now();
        assert_eq!(hex(tones.land), hex(mix(fp::g().chassis, fp::b().key, 0.45)));
        assert_eq!(hex(tones.sea), hex(fp::g().level), "light: the sea is the level");
        assert_eq!(hex(tones.road), hex(fp::b().key));
        assert_eq!(hex(tones.casing), hex(mix(tones.land, fp::g().level, 0.8)));
        assert_eq!(hex(tones.strong), hex(fp::g().strong));
        assert_eq!(hex(tones.disc), hex(mix(fp::g().strong, tones.land, 0.36)));
        // dark: the level is lighter than the land, so the sea is the recess
        wear(settings_from(&[("appearance", "dark")]));
        let tones = Tones::now();
        assert_eq!(hex(tones.sea), hex(fp::g().recess));
        assert_eq!(hex(tones.land), hex(mix(fp::g().chassis, fp::b().key, 0.45)));
        wear(settings_from(&[]));
    }

    #[test]
    fn a_name_gives_way_to_what_has_its_room() {
        let taken: Taken = vec![[100.0, 100.0, 42.0, 42.0]];
        assert!(clash(&taken, 110.0, 100.0, 30.0, 16.0));
        assert!(!clash(&taken, 140.0, 100.0, 30.0, 16.0));
        assert!(!clash(&taken, 100.0, 130.0, 30.0, 16.0));
    }

    #[test]
    fn roads_are_ranked_from_path_to_motorway() {
        assert_eq!((road_rank("path"), road_rank("service"), road_rank("residential"), road_rank("secondary"), road_rank("primary"), road_rank("motorway")), (0, 1, 2, 3, 4, 5));
        assert_eq!(land_class("forest"), land_class("wood"));
        assert_eq!(land_class("res"), None);
    }
}
