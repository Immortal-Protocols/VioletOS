//! The ground close by: land, water, buildings, roads and their names, in the system's own
//! greys (HANDOFF 7, the cell of Maps, and 7.1 "Tones"). Drawn as `paint()` in os/apps/maps.js
//! draws it; every tone is a role of the look in use.
use super::camera::{self, Camera};
use super::draw::{self, Mask};
use super::sheets::Sheet;
use super::world::{offset, Place, Scene};
use violet::faceplate::{self as fp, Typography};
use violet::location::Point;
use violet::{Canvas, Color, Rect};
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
    pub parts: Vec<([f64;4], std::sync::Arc<Ground>)>,
    pub labels: Vec<Feature>,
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
            let feature = |class: u8| Feature { class, name: shape.name.clone(), bounds, points };
            match shape.layer.as_str() {
                "land" | "beach" => {
                    if let Some(class) = land_class(&shape.class) {
                        ground.land.push(feature(class));
                    }
                }
                "water" => ground.water.push(feature(0)),
                // Lastbook's own sets call the layer "bldg" (HANDOFF round 23); the bundled one "building"
                "building" | "bldg" => ground.buildings.push(feature(0)),
                "label" => ground.labels.push(feature(road_rank(&shape.class))),
                "road" | "roads" => ground.roads.push(feature(road_rank(&shape.class))),
                "rail" | "railway" => ground.rail.push(feature(0)),
                _ => ground.streams.push(feature(if shape.class == "river" { 2 } else { 1 })),
            }
        }
        ground
    }
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.land.is_empty() && self.water.is_empty() && self.roads.is_empty()
            && self.buildings.is_empty() && self.rail.is_empty() && self.streams.is_empty()
    }
}

/// The tones of the map: role tokens and mixtures of them, or a sheet's own paper and inks.
#[derive(Clone)]
pub struct Tones {
    pub land: Color,
    /// The tone below the land: `level` on a light ground, `recess` on a dark one.
    pub sea: Color,
    pub road: Color,
    pub casing: Color,
    /// Buildings are filled with this (a sheet may only outline them).
    pub building: Option<Color>,
    /// Growing things, in the order of `LAND` (a sheet may rule them instead).
    pub areas: Option<[Color; 6]>,
    pub rail: Color,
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
    /// The sheet the map is drawn as, or none: the system's own.
    pub sheet: Option<&'static Sheet>,
}

use violet::faceplate::colours::{print_on, NEED};

impl Tones {
    /// The system's own: the greys of the look in use.
    pub fn now() -> Self {
        let (g, b) = (fp::g(), fp::b());
        let land = mix(g.chassis, b.key, 0.45);
        let level = g.level;
        let green = |c: Color| c >> 8 & 0xff;
        // a dark map with a pale sea reads as a negative: there the sea is the recess
        let sea = if green(level) > green(land) { g.recess } else { level };
        // the land is a mixture of the ground and the boxes, a tone of its own: the ground's
        // print is measured against it here, so a name on the map reads in every pair of
        // colours (print is computed, 2 December: printOn in os/colours.js)
        let ink_3 = print_on(land, g.ink_3, NEED[2]);
        Self {
            land,
            sea,
            road: b.key,
            casing: mix(land, level, 0.8),
            building: Some(mix(land, level, 0.34)),
            areas: Some(LAND.map(|(_, share)| mix(land, level, share))),
            rail: ink_3,
            ink_1: print_on(land, g.ink_1, NEED[0]),
            ink_2: print_on(land, g.ink_2, NEED[1]),
            ink_3,
            strong: g.strong,
            on_strong: g.on_strong,
            accent: g.accent,
            on_accent: g.on_accent,
            disc: mix(g.strong, land, 0.36),
            on_disc: print_on(mix(g.strong, land, 0.36), g.on_strong, NEED[1]),
            sheet: None,
        }
    }

    /// The map drawn as a sheet: its paper and inks in place of the system's greys. The
    /// markers over it (strong, the accent and their print) stay the system's; the disc of
    /// several is mixed toward the sheet's paper, as it is toward the land.
    pub fn drawn(sheet: Option<&'static Sheet>) -> Self {
        let mut tones = Self::now();
        let Some(s) = sheet else { return tones };
        tones.land = s.paper;
        tones.sea = s.sea;
        tones.road = s.road.unwrap_or(s.paper);
        tones.casing = s.casing.unwrap_or(s.ink[2]);
        tones.building = s.building;
        tones.areas = s.fills;
        tones.rail = s.rail;
        tones.ink_1 = s.ink[0];
        tones.ink_2 = s.label.unwrap_or(s.ink[1]);
        tones.ink_3 = s.ink[2];
        tones.disc = mix(tones.strong, s.paper, 0.36);
        tones.on_disc = print_on(tones.disc, tones.on_strong, NEED[1]);
        tones.sheet = Some(s);
        tones
    }
}

/// What already has its room on the map: the middle of a box and its size, in pixels.
pub type Taken = Vec<[f32; 4]>;

pub fn clash(taken: &Taken, x: f32, y: f32, w: f32, h: f32) -> bool {
    taken.iter().any(|b| (b[0] - x).abs() < (b[2] + w) / 2.0 && (b[1] - y).abs() < (b[3] + h) / 2.0)
}

/// The land, the water, the buildings, the roads and the rails, as the camera sees them: in
/// the system's greys, or as the sheet of `tones` (`paint()` in os/apps/maps.js).
pub fn paint(cv: &mut Canvas, ground: &Ground, cam: &Camera, tones: &Tones) {
    let area = fp::bounds(0.0, camera::TOP, camera::WIDTH, camera::HEIGHT);
    paint_area(cv, ground, cam, tones, area);
}

/// The same projection and strokes for a whole frame and any part of one. Keep the
/// whole path (including its dash phase) when it crosses the edge of the clip.
pub fn paint_area(cv: &mut Canvas, ground: &Ground, cam: &Camera, tones: &Tones, area: Rect) {
    paint_masked(cv, ground, cam, tones, area, &mut Mask::new(area));
}

/// `Mask` empties its touched rows after each fill. Keep one on the worker
/// to avoid allocating a quarter MiB of coverage for every new tile.
pub fn paint_masked(cv: &mut Canvas, ground: &Ground, cam: &Camera, tones: &Tones, area: Rect, mask: &mut Mask) {
    let _ = paint_checked(cv, ground, cam, tones, area, mask, &mut || true);
}

/// Check only between complete paint passes. The mask is empty at each
/// checkpoint, so an interrupted worker can immediately reuse its storage.
pub(super) fn paint_checked(cv: &mut Canvas, ground: &Ground, cam: &Camera, tones: &Tones,
    area: Rect, mask: &mut Mask, proceed: &mut impl FnMut() -> bool) -> bool {
    let before = cv.clip();
    let done = paint_contents(cv, ground, cam, tones, area, mask, proceed);
    cv.set_clip(before);
    done
}

fn paint_contents(cv: &mut Canvas, ground: &Ground, cam: &Camera, tones: &Tones,
    area: Rect, mask: &mut Mask, proceed: &mut impl FnMut() -> bool) -> bool {
    if !proceed() { return false; }
    cv.set_clip(area);
    cv.fill(area, tones.land);
    // Paint buffered geometry only inside the tile that owns each pixel.
    if !ground.parts.is_empty() {
        let bounds = |[w,s,e,n]: &[f64;4]| {
            let (l,t) = cam.to_px(*w,*n);
            let (r,b) = cam.to_px(*e,*s);
            let edge = |v:f32| (v * fp::SCALE).round() as i32;
            Rect::new(edge(l),edge(t),edge(r),edge(b)).intersect(area)
        };
        // A detail tile paints its own opaque land over the entire clip.
        let start = ground.parts.iter().rposition(|(b,_)| bounds(b) == area).unwrap_or(0);
        for (b, piece) in &ground.parts[start..] {
            let clip = bounds(b);
            if !clip.is_empty() && !paint_checked(cv, piece, cam, tones, clip, mask, proceed) {
                return false;
            }
        }
        return true;
    }
    let sheet = tones.sheet;
    let z = cam.z as f32;
    // Include the widest road casing and, on a sheet, the outermost shore line.
    let pad = sheet.map_or(12.0, |s| (f32::from(s.rings) * 11.0 + 1.0).max(12.0));
    let (west, north) = cam.ground(area.x0 as f32 / fp::SCALE - pad, area.y0 as f32 / fp::SCALE - pad);
    let (east, south) = cam.ground(area.x1 as f32 / fp::SCALE + pad, area.y1 as f32 / fp::SCALE + pad);
    let view = [west as f32, south as f32, east as f32, north as f32];
    let seen = |f: &Feature| f.bounds[2] >= view[0] && f.bounds[0] <= view[2] && f.bounds[3] >= view[1] && f.bounds[1] <= view[3];
    let (cx, cy) = (cam.x as f32, cam.y as f32);
    let px = |p: &(f32, f32)| (camera::MIDDLE.0 + (p.0 - cx) * z, camera::MIDDLE.1 - (p.1 - cy) * z);
    let device = |p: &(f32, f32)| {
        let (x, y) = px(p);
        (x * fp::SCALE, y * fp::SCALE)
    };
    let mut ring: Vec<(f32, f32)> = Vec::new();
    let mut lay = |mask: &mut Mask, f: &Feature| {
        ring.clear();
        ring.extend(f.points.iter().map(device));
        mask.ring(&ring);
    };
    let mut line: Vec<(f32, f32)> = Vec::new();
    // a line along a shape; `closed` comes back to where it began (an outline)
    let mut run = |cv: &mut Canvas, f: &Feature, width: f32, tone: Color, dash: Option<(f32, f32)>, closed: bool| {
        line.clear();
        line.extend(f.points.iter().map(px));
        if closed && f.points.len() > 2 {
            line.push(px(&f.points[0]));
        }
        draw::stroke(cv, &line, width, tone, dash);
    };
    // growing things in steps of grey: fields barely, grass, orchards, parks, woods darkest
    if let Some(areas) = tones.areas {
        for class in 0..LAND.len() as u8 {
            if !proceed() { return false; }
            let mut any = false;
            for f in ground.land.iter().filter(|f| f.class == class && seen(f)) {
                lay(mask, f);
                any = true;
            }
            if any {
                mask.fill(cv, areas[class as usize], 1.0);
            }
        }
    }
    // growing things ruled with slanting lines: the shapes are the window, the lines run
    // across the whole view; then each shape's outline in the same ink
    if let Some((ink, gap)) = sheet.and_then(|s| s.hatch) {
        let mut any = false;
        for f in ground.land.iter().filter(|f| seen(f)) {
            lay(mask, f);
            any = true;
        }
        if any {
            let rule = Ruling::new(gap, cam);
            // along a row the place between two lines grows by half a pixel a pixel
            let mut last = (i32::MIN, i32::MIN, 0.0f32);
            mask.each(|x, y, cover| {
                let along = if y == last.0 && x == last.1 + 1 { rule.next(last.2) } else { rule.along(x, y) };
                last = (y, x, along);
                let lit = rule.lit(along);
                if lit > 0.0 {
                    cv.blend(x, y, ink, cover * lit);
                }
            });
            for f in ground.land.iter().filter(|f| seen(f)) {
                run(cv, f, 0.7, ink, None, true);
            }
        }
    }
    if !proceed() { return false; }
    let water: Vec<&Feature> = ground.water.iter().filter(|f| seen(f)).collect();
    for f in &water {
        lay(mask, f);
    }
    match sheet.filter(|s| s.rings > 0) {
        Some(s) => shore(cv, mask, &water, &device, tones.sea, s.ring_ink.unwrap_or(s.water_line), s.rings, z),
        None => mask.fill(cv, tones.sea, 1.0),
    }
    if let Some(s) = sheet {
        for f in &water {
            run(cv, f, 1.1, s.water_line, None, true);
        }
    }
    if !proceed() { return false; }
    let (river, brook, stream_tone) = match sheet {
        Some(s) => (1.4, 0.8, s.water_line),
        None => (3.0, 1.2, tones.sea),
    };
    for f in ground.streams.iter().filter(|f| seen(f)) {
        let width: f32 = if f.class == 2 { river } else { brook };
        run(cv, f, width * (z / 0.3).clamp(0.7, 2.4), stream_tone, None, false);
    }
    if !proceed() { return false; }
    if cam.z >= 0.42 {
        if let Some(fill) = tones.building {
            for f in ground.buildings.iter().filter(|f| seen(f)) {
                lay(mask, f);
            }
            mask.fill(cv, fill, 1.0);
        }
        if let Some(outline) = sheet.and_then(|s| s.building_line) {
            for f in ground.buildings.iter().filter(|f| seen(f)) {
                run(cv, f, 0.6, outline, None, true);
            }
        }
    }
    // roads: lesser ones first; each gets its edge, then its fill, so crossings join
    let grow = (z / 0.3).clamp(0.6, 3.6);
    let least: u8 = if cam.z < 0.1 { 3 } else if cam.z < 0.2 { 2 } else if cam.z < 0.3 { 1 } else { 0 };
    if least == 0 {
        for f in ground.roads.iter().filter(|f| f.class == 0 && seen(f)) {
            run(cv, f, (ROAD[0] * grow * 0.6).max(1.0), tones.casing, Some((3.0, 3.0)), false);
        }
    }
    if let Some((ink, widths)) = sheet.and_then(|s| s.mono) {
        // single lines in one ink, as wide as their rank
        for rank in least.max(1)..=5 {
            if !proceed() { return false; }
            let width = widths[rank as usize] * (z / 0.3).clamp(0.8, 1.8);
            for f in ground.roads.iter().filter(|f| f.class == rank && seen(f)) {
                run(cv, f, width, ink, None, false);
            }
        }
    } else {
        let (edged, minor) = match sheet {
            Some(s) => (1.2, s.minor.unwrap_or(tones.casing)),
            None => (1.6, tones.casing),
        };
        for edge in [true, false] {
            for rank in least.max(1)..=5 {
                if !proceed() { return false; }
                let width = ROAD[rank as usize] * grow;
                if edge && width < 1.7 {
                    continue;
                }
                let tone = if edge { tones.casing } else if width < 1.7 { minor } else { tones.road };
                for f in ground.roads.iter().filter(|f| f.class == rank && seen(f)) {
                    run(cv, f, if edge { width + edged } else { width }, tone, None, false);
                }
            }
        }
    }
    if !proceed() { return false; }
    for f in ground.rail.iter().filter(|f| seen(f)) {
        run(cv, f, 1.2, tones.rail, Some((6.0, 4.0)), false);
    }
    true
}

/// The ruling of a sheet: lines that rise to the right at 45°, `gap` px apart along a row
/// (wider when the map is far: `gap · max(1, 0.5 / z)`), 0.6 px wide. They lie where the
/// reference's canvas lays them at the origin. Anchor them to the ground in both axes so
/// that two pieces drawn at different times agree where they meet.
pub struct Ruling {
    /// Along a row, in logical pixels.
    gap: f32,
    /// Where a line crosses: x + y (logical, y from the map's top) at this, modulo the gap.
    phase: f32,
}

impl Ruling {
    pub fn new(gap: f32, cam: &Camera) -> Self {
        let z = cam.z as f32;
        let gap = gap * (0.5 / z).max(1.0);
        let phase = f64::from(camera::HEIGHT + camera::WIDTH / 2.0) + cam.z * (cam.y - cam.x);
        Self { gap, phase: phase.rem_euclid(f64::from(gap)) as f32 }
    }

    /// How much of a device pixel the ruling covers.
    #[cfg(test)]
    pub fn cover(&self, x: i32, y: i32) -> f32 {
        self.lit(self.along(x, y))
    }

    /// How far a device pixel's middle is past the last line, along its row (logical px).
    pub fn along(&self, x: i32, y: i32) -> f32 {
        let (sx, sy) = ((x as f32 + 0.5) / fp::SCALE, (y as f32 + 0.5) / fp::SCALE - camera::TOP);
        (sx + sy - self.phase).rem_euclid(self.gap)
    }

    /// The same for the next pixel of the row.
    pub fn next(&self, along: f32) -> f32 {
        let along = along + 1.0 / fp::SCALE;
        if along >= self.gap { along - self.gap } else { along }
    }

    /// How much of a pixel `along` past a line is covered by the lines either side of it.
    pub fn lit(&self, along: f32) -> f32 {
        let off = along.min(self.gap - along) * std::f32::consts::FRAC_1_SQRT_2 * fp::SCALE;
        // a line 0.6 px wide: 0.6 device pixels to either side of its middle
        (0.3 * fp::SCALE + 0.5 - off).clamp(0.0, 1.0)
    }
}

/// What `shore` works in, kept from one frame to the next: a frame neither asks for nor clears
/// a screenful of memory (on the phone that is a page fault for every 4 KB, every frame). Every
/// entry of `cover` and `far` is zero again when `shore` returns; only the water is touched.
#[derive(Default)]
struct Wet {
    /// How much of each pixel of the water's box is water, in 255ths (0: land).
    cover: Vec<u8>,
    /// How far each water pixel is from the shore, plus one (0: not reached).
    far: Vec<f32>,
    /// The pixels of the box that are water.
    wet: Vec<u32>,
    /// The pieces of shore on the screen.
    edges: Vec<((f32, f32), (f32, f32))>,
}

thread_local! {
    static WET: std::cell::RefCell<Wet> = std::cell::RefCell::new(Wet::default());
}

/// The water of a sheet with lines that follow its shore inside it. Made without geometry, as
/// the reference makes it: the water is the window, and the shore is stroked 2·i·step wide in
/// the lines' ink and then a hair narrower in the water's colour, from the widest inward. What
/// stays is a line 0.7 px wide at i·step from the shore, for i = 1 … rings; here it is drawn
/// from each water pixel's distance to the nearest piece of shore.
#[allow(clippy::too_many_arguments)]
fn shore(cv: &mut Canvas, mask: &mut Mask, water: &[&Feature], device: &impl Fn(&(f32, f32)) -> (f32, f32), sea: Color, ink: Color, rings: u8, z: f32) {
    WET.with(|kept| {
        let mut kept = kept.borrow_mut();
        let Wet { cover, far, wet, edges } = &mut *kept;
        let s = fp::SCALE;
        let step = 5.0 * (z / 0.3).clamp(0.8, 2.2) * s;
        let reach = f32::from(rings) * step + s;
        let clip = cv.clip();
        // the pieces of shore, and the water's box on the screen, within the map
        edges.clear();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for f in water {
            let n = f.points.len();
            for i in 0..n {
                let (a, b) = (device(&f.points[i]), device(&f.points[(i + 1) % n]));
                edges.push((a, b));
                (x0, y0, x1, y1) = (x0.min(a.0), y0.min(a.1), x1.max(a.0), y1.max(a.1));
            }
        }
        let bx = Rect::new(x0.floor() as i32, y0.floor() as i32, x1.ceil() as i32 + 1, y1.ceil() as i32 + 1).intersect(clip);
        if edges.is_empty() || bx.is_empty() {
            mask.fill(cv, sea, 1.0);
            return;
        }
        let w = bx.width() as usize;
        let size = w * bx.height() as usize;
        if cover.len() < size {
            cover.resize(size, 0);
            far.resize(size, 0.0);
        }
        let at = |x: i32, y: i32| (y - bx.y0) as usize * w + (x - bx.x0) as usize;
        // the water, and which pixels are water at all: what follows looks only at those
        wet.clear();
        mask.each(|x, y, c| {
            cv.blend(x, y, sea, c);
            if bx.contains(x, y) {
                let i = at(x, y);
                cover[i] = (c * 255.0).round().max(1.0) as u8;
                wet.push(i as u32);
            }
        });
        // how far each water pixel is from the shore, as far as the widest stroke reaches
        for &(a, b) in edges.iter() {
            let around = Rect::new((a.0.min(b.0) - reach).floor() as i32, (a.1.min(b.1) - reach).floor() as i32, (a.0.max(b.0) + reach).ceil() as i32 + 1, (a.1.max(b.1) + reach).ceil() as i32 + 1).intersect(bx);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l2 = dx * dx + dy * dy;
            for y in around.y0..around.y1 {
                let fy = y as f32 + 0.5;
                let row = (y - bx.y0) as usize * w;
                let (from, to) = draw::crossing(a, b, reach + 1.0, fy, around.x0, around.x1);
                for x in from.max(around.x0)..to {
                    let i = row + (x - bx.x0) as usize;
                    if cover[i] == 0 {
                        continue;
                    }
                    let fx = x as f32 + 0.5;
                    let t = if l2 > 0.0 { (((fx - a.0) * dx + (fy - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                    let d = (fx - a.0 - t * dx).hypot(fy - a.1 - t * dy) + 1.0;
                    if far[i] == 0.0 || d < far[i] {
                        far[i] = d;
                    }
                }
            }
        }
        let half = 0.35 * s;
        for &i in wet.iter() {
            let i = i as usize;
            let d = far[i] - 1.0;
            if d >= 0.0 && d < reach {
                let nearest = (d / step).round().clamp(1.0, f32::from(rings));
                let ink_cover = (half + 0.5 - (d - nearest * step).abs()).clamp(0.0, 1.0);
                if ink_cover > 0.0 {
                    cv.blend(bx.x0 + (i % w) as i32, bx.y0 + (i / w) as i32, ink, ink_cover * f32::from(cover[i]) / 255.0);
                }
            }
            // back to zero for the next frame
            cover[i] = 0;
            far[i] = 0.0;
        }
        wet.clear();
    });
}

/// Street geometry and place names can arrive independently of the basemap.
pub struct Names<'a> {
    pub streets: &'a Ground,
    pub places: &'a [(Place, f64, f64)],
}

/// The names of places close by, which give way to what has its room already, and the names
/// of streets, lying along their longest piece, once each.
pub fn names(cv: &mut Canvas, f: &Typography, names: Names<'_>, cam: &Camera, tones: &Tones, taken: &mut Taken, mut opacity: impl FnMut(&str) -> f32) {
    let Names { streets: ground, places } = names;
    let area = fp::bounds(0.0, camera::TOP, camera::WIDTH, camera::HEIGHT);
    let before = cv.clip();
    cv.set_clip(area.intersect(before));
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
        for road in ground.roads.iter().chain(&ground.labels).chain(ground.parts.iter().flat_map(|(_, part)| part.labels.iter())) {
            if named.len() >= 96 { break; }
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
            let alpha = opacity(&road.name);
            if alpha > 0.0 {
                draw::print(cv, f, fine, &road.name, x, y, angle, tones.ink_3, Some(tones.land), alpha);
            }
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
        let _look = crate::worn();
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

    use crate::sheets::STYLES;

    fn sheet(id: &str) -> &'static Sheet {
        STYLES.iter().find(|s| s.id == id).and_then(|s| s.sheet.as_ref()).unwrap()
    }

    /// A square of `half` metres either side of a point, as a shape of the ground.
    fn square(x: f32, y: f32, half: f32) -> Feature {
        let points = vec![(x - half, y - half), (x + half, y - half), (x + half, y + half), (x - half, y + half)];
        Feature { class: 0, name: String::new(), bounds: [x - half, y - half, x + half, y + half], points }
    }

    fn red(c: Color) -> u32 {
        c >> 16 & 0xff
    }

    #[test]
    fn a_sheet_is_the_same_in_light_and_dark_and_in_every_theme_and_the_markers_stay_the_systems() {
        let _look = crate::worn();
        for style in STYLES.iter().filter(|s| s.sheet.is_some()) {
            let mut seen = Vec::new();
            for pairs in [&[][..], &[("appearance", "dark")][..], &[("theme", "ash")][..], &[("theme", "ash"), ("appearance", "dark")][..]] {
                wear(settings_from(pairs));
                let t = Tones::drawn(style.sheet.as_ref());
                assert_eq!(hex(t.strong), hex(fp::g().strong), "{}: the markers are the system's", style.id);
                assert_eq!(hex(t.accent), hex(fp::g().accent));
                seen.push((t.land, t.sea, t.road, t.casing, t.building, t.areas, t.rail, [t.ink_1, t.ink_2, t.ink_3]));
            }
            assert!(seen.windows(2).all(|w| w[0] == w[1]), "{}", style.id);
        }
        wear(settings_from(&[]));
        // System is the map as it was
        let (now, system) = (Tones::now(), Tones::drawn(None));
        assert_eq!((now.land, now.sea, now.road, now.building, now.areas, now.ink_2), (system.land, system.sea, system.road, system.building, system.areas, system.ink_2));
        // a sheet's names are its own (the survey's in its dark red), its disc is mixed toward its paper
        let survey = Tones::drawn(Some(sheet("survey")));
        assert_eq!((hex(survey.ink_2), hex(survey.land)), (0x8C2F22, 0xEAF2E6));
        assert_eq!(hex(survey.disc), hex(mix(fp::g().strong, survey.land, 0.36)));
        assert!(Tones::drawn(Some(sheet("line"))).areas.is_none(), "the line sheet is line alone");
    }

    #[test]
    fn the_ruling_runs_across_the_view_at_45_degrees_and_follows_the_ground_east_and_west() {
        let cam = Camera { x: 0.0, y: 0.0, z: 0.24 };
        let rule = Ruling::new(5.0, &cam);
        // far out the lines stand wider apart: 5 · 0.5 / 0.24
        assert!((rule.gap - 5.0 * 0.5 / 0.24).abs() < 1e-4);
        // on one row the lines come at every gap; one row lower each is a pixel further left
        let row = |rule: &Ruling, y: i32| (0..720).map(|x| rule.cover(x, y)).collect::<Vec<f32>>();
        let lines = |cover: &[f32]| cover.windows(2).filter(|w| w[0] < 0.5 && w[1] >= 0.5).count();
        let first = row(&rule, 400);
        assert!((lines(&first) as f32 - 360.0 / rule.gap).abs() <= 1.0, "{}", lines(&first));
        assert!(first.iter().any(|&c| c > 0.9) && first.iter().any(|&c| c == 0.0));
        assert!((0..719).all(|x| (rule.next(rule.along(x, 400)) - rule.along(x + 1, 400)).abs() < 1e-3 || (rule.next(rule.along(x, 400)) - rule.along(x + 1, 400)).abs() > rule.gap - 1e-3));
        let below = row(&rule, 402);
        assert!((0..700).all(|x| (below[x] - first[x + 2]).abs() < 1e-3), "x + y is what places a line");
        // the camera a gap east: the same lines (the ground moved under them by a gap)
        let east = Ruling::new(5.0, &Camera { x: f64::from(rule.gap) / cam.z, ..cam });
        assert!((0..720).all(|x| (east.cover(x, 400) - first[x as usize]).abs() < 1e-2));
        // half a gap east: the lines lie between the old ones
        let half = Ruling::new(5.0, &Camera { x: f64::from(rule.gap) / 2.0 / cam.z, ..cam });
        assert!((0..720).filter(|&x| first[x as usize] > 0.9).all(|x| half.cover(x, 400) == 0.0));
    }

    #[test]
    fn rail_and_streams_each_count_as_local_map_coverage() {
        let mut ground = Ground::default();
        assert!(ground.is_empty());
        ground.rail.push(square(1., 1., 1.));
        assert!(!ground.is_empty());
        ground.streams.append(&mut ground.rail);
        assert!(!ground.is_empty());
    }

    #[test]
    fn clipped_pieces_meet_across_water_hatching_and_dashed_roads() {
        let _look = crate::worn();
        wear(settings_from(&[]));
        let cam = Camera { x: 0.0, y: 0.0, z: 0.5 };
        let ground = Ground {
            land: vec![square(0.0, 0.0, 160.0)],
            water: vec![square(0.0, 0.0, 72.0)],
            roads: vec![Feature {
                points: vec![(-150.0, 20.0), (150.0, -20.0)],
                ..square(0.0, 0.0, 150.0)
            }],
            ..Ground::default()
        };
        let ground = std::sync::Arc::new(ground);
        let mut streamed = Ground { parts: vec![
            ([-500., -500., 0., 500.], ground.clone()),
            ([0., -500., 500., 500.], ground.clone()),
        ], ..Ground::default() };
        let area = Rect::new(240, 560, 480, 800);
        for style in &STYLES {
            let tones = Tones::drawn(style.sheet.as_ref());
            let mut whole = Canvas::new(480, 800);
            let mut pieces = Canvas::new(480, 800);
            paint_area(&mut whole, &ground, &cam, &tones, area);
            for x in [240, 360] {
                for y in [560, 680] {
                    paint_area(&mut pieces, &ground, &cam, &tones, Rect::new(x, y, x + 120, y + 120));
                }
            }
            assert!(whole.px.iter().eq(pieces.px.iter()), "{}", style.id);
            for _ in 0..2 {
                let mut tiled = Canvas::new(480, 800);
                paint_area(&mut tiled, &streamed, &cam, &tones, area);
                assert!(whole.px.iter().eq(tiled.px.iter()), "source seam in {}",style.id);
                streamed.parts.reverse();
            }
        }
    }

    #[test]
    fn lines_follow_the_shore_inside_the_water_and_growing_things_are_ruled_in_their_window() {
        let _look = crate::worn();
        wear(settings_from(&[]));
        let cam = Camera { x: 0.0, y: 0.0, z: 0.24 };
        // a pond of 400 m square under the middle of the map: 96 px across, its west shore at 132
        let ground = Ground { water: vec![square(0.0, 0.0, 200.0)], ..Ground::default() };
        let blueprint = sheet("blueprint");
        let tones = Tones::drawn(Some(blueprint));
        let mut cv = Canvas::new(720, 1600);
        paint(&mut cv, &ground, &cam, &tones);
        let y = fp::px(camera::MIDDLE.1);
        let shore = fp::px(camera::MIDDLE.0 - 200.0 * 0.24);
        assert_eq!(hex(cv.get(shore - 20, y)), hex(blueprint.paper), "the land is the sheet's paper");
        // step 5 · clamp(0.24 / 0.3, 0.8, 2.2) = 4 px: a line every 8 device pixels, four of them
        let (sea, ink) = (red(blueprint.sea), red(blueprint.ring_ink.unwrap()));
        for i in 1..=4 {
            let on = cv.get(shore + 8 * i - 1, y);
            assert!(red(on) > sea + (ink - sea) / 2, "line {i}: {:06x}", hex(on));
            assert_eq!(hex(cv.get(shore + 8 * i + 3, y)), hex(blueprint.sea), "between lines {i} and {}", i + 1);
        }
        assert_eq!(hex(cv.get(shore + 8 * 5 + 1, y)), hex(blueprint.sea), "no fifth line");
        assert_eq!(hex(cv.get(shore + 8 * 4 + 1, fp::px(camera::MIDDLE.1 - 30.0))), hex(blueprint.sea));
        // the shore itself is drawn in the sheet's ink
        assert_eq!(hex(cv.get(shore, y)), hex(blueprint.water_line));
        // what the shore works in is kept from frame to frame and left clean: another view,
        // and then the first again, gives the same pixels
        let mut other = Canvas::new(720, 1600);
        paint(&mut other, &ground, &Camera { x: 60.0, y: -40.0, z: 0.5 }, &tones);
        let mut again = Canvas::new(720, 1600);
        paint(&mut again, &ground, &cam, &tones);
        assert!(again.px[..] == cv.px[..], "the same frame twice");

        // the same square as a park on the line sheet: ruled inside, its outline round it, nothing outside
        let line = sheet("line");
        let ground = Ground { land: vec![Feature { class: 3, ..square(0.0, 0.0, 200.0) }], ..Ground::default() };
        let mut cv = Canvas::new(720, 1600);
        paint(&mut cv, &ground, &cam, &Tones::drawn(Some(line)));
        let (hatch, _) = line.hatch.unwrap();
        let row: Vec<u32> = (shore + 4..shore + 188).map(|x| hex(cv.get(x, y))).collect();
        assert!(row.iter().any(|&c| c == hex(line.paper)) && row.iter().any(|&c| c == hex(hatch)), "ruled");
        assert!((shore - 60..shore - 4).all(|x| hex(cv.get(x, y)) == hex(line.paper)), "nothing outside the window");
        assert!(red(cv.get(shore, y)) < (red(hatch) + red(line.paper)) / 2, "the outline, 0.7 px on the shape's edge");
        // System fills the same square in its own grey, unruled
        let mut cv = Canvas::new(720, 1600);
        let system = Tones::now();
        paint(&mut cv, &ground, &cam, &system);
        assert!((shore + 4..shore + 188).all(|x| hex(cv.get(x, y)) == hex(system.areas.unwrap()[3])));
    }

    /// How long the ground takes, in each way it is drawn (run with
    /// `cargo test --release -p atlas -- --ignored --nocapture how_long`).
    #[test]
    #[ignore]
    fn how_long_the_ground_takes() {
        use std::path::Path;
        use std::time::Instant;
        wear(settings_from(&[]));
        let home = Point { lat: 52.52, lon: 13.405 };
        let atlas = super::super::world::Atlas::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/maps/berlin.vmap"))).unwrap();
        let ground = Ground::of(&atlas.around(home, 4000.0).unwrap(), home);
        let mut cv = Canvas::new(720, 1600);
        for z in [0.24, 0.5, 1.0, 3.2] {
            let cam = Camera { x: 0.0, y: 0.0, z };
            let mut line = format!("z {z:4}:");
            for style in &STYLES {
                let tones = Tones::drawn(style.sheet.as_ref());
                paint(&mut cv, &ground, &cam, &tones);
                let start = Instant::now();
                for _ in 0..10 {
                    paint(&mut cv, &ground, &cam, &tones);
                }
                line += &format!("  {} {:.1} ms", style.id, start.elapsed().as_secs_f64() * 100.0);
            }
            println!("{line}");
            // the parts of the line sheet, one left out at a time
            let base = sheet("line").clone();
            let mut parts = format!("        line without:");
            for (what, cut) in [("ruling", Sheet { hatch: None, ..base.clone() }), ("rings", Sheet { rings: 0, ..base.clone() }), ("outlines", Sheet { building_line: None, ..base.clone() }), ("shore", Sheet { rings: 0, water_line: base.paper, ..base.clone() })] {
                let cut: &'static Sheet = Box::leak(Box::new(cut));
                let tones = Tones::drawn(Some(cut));
                let start = Instant::now();
                for _ in 0..10 {
                    paint(&mut cv, &ground, &cam, &tones);
                }
                parts += &format!("  {what} {:.1} ms", start.elapsed().as_secs_f64() * 100.0);
            }
            println!("{parts}");
        }
    }
}
