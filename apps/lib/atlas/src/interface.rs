use super::world::*;
use std::{
    path::Path,
    sync::mpsc::RecvTimeoutError,
    time::{Duration, Instant},
};
use violet::faceplate::{
    self as fp,
    Typography,
};
use violet::{
    device,
    keyboard::{self, Key, Keyboard},
    location::{Location, Point},
    Canvas, Color, Fonts, Rect, Screen,
};

fn panel(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, color: Color) {
    fp::plate(cv, fp::bounds(x, y, w, h), color)
}
fn segment(cv: &mut Canvas, x: f32, y: f32, xx: f32, yy: f32, weight: f32, color: Color) {
    cv.line(x * 2., y * 2., xx * 2., yy * 2., weight * 2., color)
}
fn stroke(
    cv: &mut Canvas,
    points: &[(f32, f32)],
    width: f32,
    color: Color,
    dash: Option<(f32, f32)>,
) {
    let mut phase = 0.;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if let Some((on, off)) = dash {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let length = dx.hypot(dy);
            if length == 0. {
                continue;
            }
            let mut at = 0.;
            while at < length {
                let step = (if phase < on {
                    on - phase
                } else {
                    on + off - phase
                })
                .min(length - at);
                if step <= 0. {
                    phase = 0.;
                    continue;
                }
                if phase < on {
                    segment(
                        cv,
                        a.0 + dx * at / length,
                        a.1 + dy * at / length,
                        a.0 + dx * (at + step) / length,
                        a.1 + dy * (at + step) / length,
                        width,
                        color,
                    )
                }
                at += step;
                phase = (phase + step) % (on + off);
            }
        } else {
            segment(cv, a.0, a.1, b.0, b.1, width, color)
        }
    }
}
fn circle(cv: &mut Canvas, x: f32, y: f32, r: f32, color: Color) {
    cv.circle(x * 2., y * 2., r * 2., color)
}
fn centered(
    cv: &mut Canvas,
    fonts: &Typography,
    style: fp::Style,
    s: &str,
    mid: f32,
    y: f32,
    color: Color,
) {
    // fp::Style is generated verbatim from the handoff and is moved into label.
    let measure = fp::Style {
        mono: style.mono,
        size: style.size,
        line: style.line,
        weight: style.weight,
        tracking_em: style.tracking_em,
        uppercase: style.uppercase,
    };
    let x = mid - fonts.width(measure, s) / 2.;
    fonts.label(cv, style, s, x, y, color)
}
fn polygon(cv: &mut Canvas, points: &[(f32, f32)], clip: Rect, color: Color) {
    if points.len() < 3 {
        return;
    }
    let bottom = points.iter().fold(f32::NEG_INFINITY, |s, p| s.max(p.1)) * 2.;
    let top = points.iter().fold(f32::INFINITY, |s, p| s.min(p.1)) * 2.;
    let mut intersections = Vec::new();
    for py in (top.floor() as i32).max(clip.y0)..(bottom.ceil() as i32).min(clip.y1) {
        let y = (py as f32 + 0.5) / 2.;
        intersections.clear();
        let mut a = points[points.len() - 1];
        for &b in points {
            if (a.1 <= y && b.1 > y) || (b.1 <= y && a.1 > y) {
                intersections.push(2. * (a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1)));
            }
            a = b;
        }
        intersections.sort_unstable_by(f32::total_cmp);
        for p in intersections.chunks_exact(2) {
            cv.fill(
                Rect::new(
                    (p[0] - 0.5).ceil() as i32,
                    py,
                    (p[1] - 0.5).ceil() as i32,
                    py + 1,
                ),
                color,
            );
        }
    }
}

struct View {
    compass: bool,
    location: Location,
    center: Option<Point>,
    gps: Option<Point>,
    zoom: f64,
    bearing: f64,
    catalog: Vec<Atlas>,
    scene: Scene,
    expanded: bool,
    filter: usize,
    selected: Option<Place>,
    search: String,
    typing: bool,
    keys: Keyboard,
    scroll: usize,
    panned: bool,
    last_map_tap: Option<Instant>,
    follow_target: Option<Place>,
}
impl View {
    fn new(compass: bool) -> Self {
        let catalog = ["/data/lastbook-map.vmap", "/etc/lastbook-map.vmap"]
            .iter()
            .filter_map(|p| Atlas::open(Path::new(p)).ok())
            .collect();
        Self {
            compass,
            location: Location::Acquiring,
            center: None,
            gps: None,
            zoom: 0.24,
            bearing: 0.,
            catalog,
            scene: Scene::default(),
            expanded: false,
            filter: 0,
            selected: None,
            search: String::new(),
            typing: false,
            keys: Keyboard::with_action("Search"),
            scroll: 0,
            panned: false,
            last_map_tap: None,
            follow_target: if compass {
                super::destination::take()
            } else {
                None
            },
        }
    }
    fn refresh(&mut self) {
        self.scene = Scene::default();
        if let Some(center) = self.center {
            for db in &self.catalog {
                if let Ok(scene) = db.around(center, (550. / self.zoom).clamp(1200., 6000.)) {
                    if !scene.shapes.is_empty() || !scene.places.is_empty() {
                        self.scene = scene;
                        break;
                    }
                }
            }
        }
    }
    fn poll(&mut self) -> bool {
        let result = Location::read();
        let dirty = result != self.location;
        self.location = result;
        if let Location::Fix(p) | Location::TestFix(p) = result {
            if self.gps.is_none_or(|old| distance(old, p) > 2.) {
                self.gps = Some(p);
                if !self.panned || self.center.is_none() {
                    self.center = Some(p);
                    self.refresh();
                }
                return true;
            }
        } else if self.gps.take().is_some() {
            self.center = None;
            self.panned = false;
            self.scene = Scene::default();
            self.selected = None;
            self.follow_target = None;
            return true;
        }
        dirty
    }
    fn status(&self) -> &'static str {
        match self.location {
            Location::Denied => "Location access is off",
            Location::Unavailable => "Location unavailable",
            Location::Acquiring => "Finding your location",
            _ if self.catalog.is_empty() => "No offline map installed",
            _ if self.scene.shapes.is_empty() => "Outside the installed map",
            Location::TestFix(_) => "Simulator location",
            _ => "",
        }
    }
    fn projection(&self, p: Point) -> (f32, f32) {
        let Some(center) = self.center else {
            return (180., 336.);
        };
        let (x, y) = offset(center, p);
        (180. + (x * self.zoom) as f32, 336. - (y * self.zoom) as f32)
    }
    fn tray(&self) -> f32 {
        if self.selected.is_some() {
            559.
        } else if self.expanded || self.typing {
            294.
        } else {
            648.
        }
    }
    fn list(&self) -> impl Iterator<Item = &Place> {
        let search = self.search.trim().to_lowercase();
        self.scene.places.iter().filter(move |p| {
            (self.filter == 0 || p.layer() + 1 == self.filter)
                && (search.is_empty()
                    || p.label().to_lowercase().contains(&search)
                    || p.kind.to_lowercase().contains(&search))
        })
    }
    fn draw(&self, cv: &mut Canvas, f: &Typography, old: &Fonts) {
        let all = cv.bounds();
        cv.fill(all, fp::g().chassis);
        if self.compass {
            self.draw_compass(cv, f);
        } else {
            self.draw_map(cv, f, old);
        }
        if !self.typing {
            fp::home_indicator(cv);
        }
    }
    fn draw_map(&self, cv: &mut Canvas, f: &Typography, old: &Fonts) {
        let tray = self.tray();
        let land = violet::mix(fp::g().chassis, fp::b().key, 0.45);
        let clip = fp::bounds(0., 36., 360., tray - 36.);
        cv.set_clip(clip);
        cv.fill(clip, land);
        let mut roads: [Vec<Vec<(f32, f32)>>; 6] = std::array::from_fn(|_| Vec::new());
        let mut rails = Vec::new();
        for s in &self.scene.shapes {
            let pts: Vec<_> = s.vertices.iter().map(|p| self.projection(*p)).collect();
            if pts.iter().all(|p| p.0 < -4.)
                || pts.iter().all(|p| p.0 > 364.)
                || pts.iter().all(|p| p.1 < 32.)
                || pts.iter().all(|p| p.1 > tray + 4.)
            {
                continue;
            }
            match s.layer.as_str() {
                "land" | "water" | "building" | "beach" => {
                    if s.layer == "building" && self.zoom < 0.42 {
                        continue;
                    }
                    let t = match s.layer.as_str() {
                        "water" => 1.,
                        "building" => 0.34,
                        _ => match s.class.as_str() {
                            "forest" | "wood" => 0.5,
                            "park" => 0.3,
                            "orchard" => 0.24,
                            "grass" | "meadow" => 0.16,
                            "pitch" => 0.2,
                            "farm" | "farmland" => 0.07,
                            _ => continue,
                        },
                    };
                    polygon(cv, &pts, clip, violet::mix(land, fp::g().level, t));
                }
                "road" | "roads" => {
                    let rank = match s.class.as_str() {
                        "motorway" | "trunk" | "motorway_link" => 5,
                        "primary" | "primary_link" => 4,
                        "secondary" | "secondary_link" | "tertiary" => 3,
                        "residential" | "living_street" | "unclassified" => 2,
                        "service" | "track" => 1,
                        _ => 0,
                    };
                    roads[rank].push(pts);
                }
                "rail" | "railway" => rails.push(pts),
                _ => {
                    let weight = if s.class == "river" { 3. } else { 1.2 }
                        * (self.zoom as f32 / 0.3).clamp(0.7, 2.4);
                    stroke(cv, &pts, weight, fp::g().level, None);
                }
            }
        }
        let casing = violet::mix(land, fp::g().level, 0.8);
        let grow = (self.zoom as f32 / 0.3).clamp(0.6, 3.6);
        let minimum = if self.zoom < 0.1 {
            3
        } else if self.zoom < 0.2 {
            2
        } else if self.zoom < 0.3 {
            1
        } else {
            0
        };
        if minimum == 0 {
            for pts in &roads[0] {
                stroke(cv, pts, (0.54 * grow).max(1.), casing, Some((3., 3.)))
            }
        }
        for edge in [true, false] {
            for rank in minimum.max(1)..=5 {
                let width = [0.9, 1.5, 2.6, 3.6, 4.6, 5.6][rank] * grow;
                if edge && width < 1.7 {
                    continue;
                }
                let tone = if edge || width < 1.7 { casing } else { fp::b().key };
                for pts in &roads[rank] {
                    stroke(cv, pts, if edge { width + 1.6 } else { width }, tone, None)
                }
            }
        }
        for pts in &rails {
            stroke(cv, pts, 1.2, fp::g().ink_3, Some((6., 4.)))
        }
        let mut marks: Vec<(f32, f32)> = Vec::new();
        for place in self.scene.places.iter().filter(|p| p.settlement()) {
            let (x, y) = self.projection(place.point);
            if !(0. ..360.).contains(&x) || y < 36. || y > tray {
                continue;
            }
            centered(cv, f, fp::t().caption, &place.label(), x, y - 8., fp::g().ink_2);
            marks.push((x, y));
        }
        for p in self.list().filter(|p| {
            !p.settlement()
                && (p.layer() != 4
                    || matches!(
                        p.kind.as_str(),
                        "castle" | "station" | "town hall" | "town_hall"
                    ))
        }) {
            let (x, y) = self.projection(p.point);
            if !(8.0..=352.0).contains(&x)
                || y < 44.
                || y > tray - 8.
                || marks
                    .iter()
                    .any(|(a, b)| (x - a).abs() < 20. && (y - b).abs() < 20.)
            {
                continue;
            }
            circle(cv, x, y, 11., fp::g().strong);
            fp::figure(cv, p.figure(), x, y, 1.7, fp::g().on_strong);
            marks.push((x, y));
            if marks.len() >= 60 {
                break;
            }
        }
        if let Some(p) = self.gps {
            let (x, y) = self.projection(p);
            cv.round_rect_alpha(fp::bounds(x - 22., y - 22., 44., 44.), 44., fp::g().accent, 0.22);
            circle(cv, x, y, 9., fp::b().key);
            circle(cv, x, y, 6.5, fp::g().accent)
        }
        if let Some(p) = &self.selected {
            let (x, y) = self.projection(p.point);
            let cy = y - 22.;
            let point = |x, y| [x * fp::SCALE, y * fp::SCALE];
            cv.triangle(
                [
                    point(x - 5., cy + 11.),
                    point(x, y),
                    point(x + 5., cy + 11.),
                ],
                fp::g().accent,
            );
            circle(cv, x, cy, 16., fp::g().accent);
            fp::figure(cv, p.figure(), x, cy, 1.7, fp::g().on_accent);
        }
        cv.reset_clip();
        panel(cv, 300., 44., 48., 48., fp::b().key);
        fp::icon(cv, "locate", 314., 58., 20., fp::g().ink_1);
        if !self.status().is_empty() {
            let test =
                matches!(self.location, Location::TestFix(_)) && !self.scene.shapes.is_empty();
            if test {
                f.label(cv, fp::t().fine, self.status(), 12., 44., fp::g().ink_2);
            } else {
                f.label(cv, fp::t().body, self.status(), 16., 202., fp::g().ink_2);
            }
        }
        if !self.scene.shapes.is_empty() {
            let scale = [20., 50., 100., 200., 500., 1000., 2000., 5000.]
                .into_iter()
                .find(|n| n * self.zoom >= 44.)
                .unwrap_or(5000.);
            cv.fill(
                fp::bounds(12., tray - 12., (scale * self.zoom) as f32, 2.),
                fp::g().ink_1,
            );
            f.label(cv, fp::t().fine, &far(scale), 12., tray - 29., fp::g().ink_1);
            let attribution = "© OpenStreetMap";
            f.label(
                cv,
                fp::t().fine,
                attribution,
                348. - f.width(fp::t().fine, attribution),
                tray - 22.,
                fp::g().ink_3,
            );
        }
        panel(cv, 0., tray, 360., 820. - tray, fp::b().key);
        let handle = fp::g().line_strong;
        cv.round_rect_alpha(
            fp::bounds(164., tray + 9., 32., 2.),
            fp::SCALE,
            handle,
            (handle >> 24) as f32 / 255.,
        );
        if let Some(p) = &self.selected {
            f.label(cv, fp::t().readout_sm, &p.label(), 16., tray + 28., fp::g().ink_1);
            if let Some(origin) = self.gps {
                f.label(
                    cv,
                    fp::t().caption,
                    &format!(
                        "{} · {} · {:.0}° from you",
                        p.kind,
                        far(distance(origin, p.point)),
                        bearing(origin, p.point)
                    ),
                    16.,
                    tray + 68.,
                    fp::g().ink_2,
                );
            }
            panel(cv, 296., tray + 28., 48., 48., fp::b().key);
            fp::icon(cv, "close", 310., tray + 42., 20., fp::g().ink_1);
            if let Some(note) = p.note() {
                panel(cv, 12., tray + 96., 336., 40., fp::b().key_well);
                f.label(cv, fp::t().caption, note, 28., tray + 108., fp::g().ink_2);
            }
            panel(cv, 12., tray + 144., 336., 81., fp::g().strong);
            centered(
                cv,
                f,
                fp::t().title,
                "Guide me there",
                180.,
                tray + 172.,
                fp::g().on_strong,
            );
        } else {
            panel(cv, 12., tray + 28., 336., 48., fp::b().key_well);
            f.label(
                cv,
                fp::t().label,
                if self.search.is_empty() {
                    "Search the map"
                } else {
                    &self.search
                },
                28.,
                tray + 42.,
                if self.search.is_empty() {
                    fp::g().ink_3
                } else {
                    fp::g().ink_1
                },
            );
            panel(cv, 12., tray + 84., 336., 48., fp::g().recess);
            for (i, title) in ["All", "Help", "Water", "Supplies", "Food"]
                .iter()
                .enumerate()
            {
                let x = 16. + 65.6 * i as f32;
                if i == self.filter {
                    cv.round_rect(fp::bounds(x, tray + 88., 65.6, 40.), 4. * fp::SCALE, fp::b().key);
                }
                centered(
                    cv,
                    f,
                    fp::t().label,
                    title,
                    x + 32.8,
                    tray + 98.,
                    if i == self.filter { fp::g().ink_1 } else { fp::g().ink_2 },
                );
            }
            for (i, p) in self.list().skip(self.scroll).take(7).enumerate() {
                let y = tray + 140. + i as f32 * 60.;
                panel(cv, 12., y, 336., 56., fp::b().key_well);
                fp::icon(cv, LAYERS[p.layer()].1, 30., y + 18., 20., fp::g().ink_1);
                cv.set_clip(fp::bounds(63., y, 213., 56.));
                f.label(cv, fp::t().body, &p.label(), 64., y + 8., fp::g().ink_1);
                f.label(cv, fp::t().caption, &p.kind, 64., y + 30., fp::g().ink_2);
                cv.reset_clip();
                if let Some(origin) = self.gps {
                    let value = far(distance(origin, p.point));
                    f.label(
                        cv,
                        fp::t().caption,
                        &value,
                        332. - f.width(fp::t().caption, &value),
                        y + 20.,
                        fp::g().ink_2,
                    );
                }
            }
        }
        if self.typing {
            self.keys.draw(cv, old)
        }
    }
    fn draw_compass(&self, cv: &mut Canvas, f: &Typography) {
        if let (Some(target), Some(origin)) = (&self.follow_target, self.gps) {
            panel(cv, 12., 44., 48., 48., fp::b().key);
            fp::icon(cv, "arrow-left", 26., 58., 20., fp::g().ink_1);
            f.label(cv, fp::t().body, &target.label(), 72., 48., fp::g().ink_1);
            f.label(
                cv,
                fp::t().caption,
                &format!(
                    "{} · {:.0}°",
                    far(distance(origin, target.point)),
                    bearing(origin, target.point)
                ),
                72.,
                72.,
                fp::g().ink_2,
            );
        }
        let center = (180., 312.5);
        let xy = |d: f64, r: f64| {
            let a = (d - self.bearing).to_radians();
            (
                center.0 + (r * a.sin()) as f32,
                center.1 - (r * a.cos()) as f32,
            )
        };
        for d in (0..360).step_by(2) {
            let major = d % 30 == 0;
            let (a, b) = (
                xy(d as f64, if major { 100. } else { 106. }),
                xy(d as f64, 122.),
            );
            segment(
                cv,
                a.0,
                a.1,
                b.0,
                b.1,
                if major { 2. } else { 1. },
                if major {
                    fp::g().ink_1
                } else {
                    violet::mix(fp::g().chassis, fp::g().ink_1, (fp::g().line_strong >> 24) as f32 / 255.)
                },
            );
            if major {
                let (x, y) = xy(d as f64, 146.);
                centered(cv, f, fp::t().caption, &d.to_string(), x, y - 8., fp::g().ink_2);
            }
            if d % 90 == 0 {
                let (x, y) = xy(d as f64, 70.);
                centered(
                    cv,
                    f,
                    fp::t().heading,
                    ["N", "E", "S", "W"][d / 90],
                    x,
                    y - 12.,
                    fp::g().ink_1,
                );
            }
        }
        let (nx, ny) = xy(0., 138.);
        let (bx, by) = xy(0., 127.);
        let rad = (-self.bearing).to_radians();
        let (dx, dy) = ((6. * rad.cos()) as f32, (6. * rad.sin()) as f32);
        cv.triangle(
            [
                [2. * nx, 2. * ny],
                [2. * (bx - dx), 2. * (by - dy)],
                [2. * (bx + dx), 2. * (by + dy)],
            ],
            fp::g().ink_1,
        );
        let hair = violet::mix(fp::g().chassis, fp::g().ink_1, (fp::g().line_strong >> 24) as f32 / 255.);
        circle(cv, center.0, center.1, 32., fp::g().recess);
        segment(cv, 124., center.1, 236., center.1, 1., hair);
        segment(cv, 180., center.1 - 56., 180., center.1 + 56., 1., hair);
        segment(
            cv,
            180.,
            center.1 - 164.,
            180.,
            center.1 - 92.,
            3.,
            fp::g().accent,
        );
        let heading = self.bearing.round() as usize % 360;
        let dir = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][((heading + 22) / 45) % 8];
        let val = format!("{heading}°");
        let mid =
            (360. - f.width(fp::t().readout_lg, &val) - 12. - f.width(fp::t().readout_lg, dir)) / 2.;
        f.label(cv, fp::t().readout_lg, &val, mid, 584., fp::g().ink_1);
        f.label(
            cv,
            fp::t().readout_lg,
            dir,
            mid + f.width(fp::t().readout_lg, &val) + 12.,
            584.,
            fp::g().ink_3,
        );
        centered(
            cv,
            f,
            fp::t().caption,
            if self.status().is_empty() {
                "Drag the dial to turn"
            } else {
                self.status()
            },
            180.,
            664.,
            fp::g().ink_2,
        );
        for (i, p) in [
            self.scene.places.iter().find(|p| p.layer() == 1),
            self.scene
                .places
                .iter()
                .find(|p| !p.settlement() && p.layer() == 4),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 12. + 170. * i as f32;
            panel(cv, x, 707., 166., 81., fp::b().key);
            let label = p.map(Place::label).unwrap_or_else(|| {
                if i == 0 {
                    "Water".into()
                } else {
                    "Places".into()
                }
            });
            cv.set_clip(fp::bounds(x + 10., 712., 146., 70.));
            f.label(cv, fp::t().body, &label, x + 12., 715., fp::g().ink_1);
            if let (Some(p), Some(origin)) = (p, self.gps) {
                f.label(
                    cv,
                    fp::t().heading,
                    &far(distance(origin, p.point)),
                    x + 12.,
                    751.,
                    fp::g().ink_2,
                );
                cv.reset_clip();
                let (m, n) = xy(bearing(origin, p.point), 94.);
                fp::icon(cv, LAYERS[p.layer()].1, m - 8., n - 8., 16., fp::g().ink_1);
            }
            cv.reset_clip();
        }
    }
    fn select(&mut self, place: Option<Place>) {
        if let Some(place) = &place {
            self.zoom = self.zoom.max(0.8);
            self.center = Some(place.point);
            self.panned = true;
            self.refresh();
        }
        self.selected = place;
        self.typing = false;
    }

    fn key(&mut self, key: Key) {
        if key == Key::Go {
            self.typing = false
        } else {
            self.keys.press(key, &mut self.search, 80);
            self.scroll = 0;
        }
    }
    fn tap(&mut self, x: f32, y: f32) {
        if self.compass {
            if self.follow_target.is_some() && y < 106. {
                self.follow_target = None;
                let _ = fp::request_open("maps");
                return;
            }
            if y >= 707. {
                let near = self.scene.places.iter().find(|p| {
                    if x < 180. {
                        p.layer() == 1
                    } else {
                        p.settlement() || p.layer() == 4
                    }
                });
                if let (Some(p), Some(g)) = (near, self.gps) {
                    self.bearing = bearing(g, p.point);
                }
            }
            return;
        }
        let tray = self.tray();
        if self.typing && (y * 2.) as i32 >= keyboard::TOP {
            if let Some(k) = self
                .keys
                .key_for_text((x * 2.) as i32, (y * 2.) as i32, &self.search)
            {
                self.key(k);
            }
            return;
        }
        if (300.0..348.0).contains(&x) && (44.0..92.0).contains(&y) {
            self.center = self.gps;
            self.panned = false;
            self.last_map_tap = None;
            self.refresh();
            return;
        }
        if let Some(p) = &self.selected {
            if y >= tray + 144. && y < tray + 225. {
                if super::destination::open(p).is_err() {
                    self.follow_target = Some(p.clone());
                    self.compass = true;
                }
            }
            if y < tray || x >= 296. {
                self.selected = None
            }
            return;
        }
        if y < tray {
            self.typing = false;
            let picked = self
                .list()
                .find(|p| {
                    let (a, b) = self.projection(p.point);
                    (x - a).hypot(y - b) < 22.
                })
                .cloned();
            if picked.is_some() {
                self.last_map_tap = None;
                self.select(picked);
            } else {
                let now = Instant::now();
                if self
                    .last_map_tap
                    .take()
                    .is_some_and(|t| now.duration_since(t).as_millis() < 320)
                {
                    if let Some(center) = self.center {
                        let zoom = (self.zoom * 2.).clamp(0.06, 3.2);
                        let difference = 1. / self.zoom - 1. / zoom;
                        self.center = Some(moved(
                            center,
                            f64::from(x - 180.) * difference,
                            f64::from(336. - y) * difference,
                        ));
                        self.zoom = zoom;
                        self.panned = true;
                        self.refresh();
                    }
                } else {
                    self.last_map_tap = Some(now);
                }
            }
            return;
        }
        if y < tray + 24. {
            self.expanded = !self.expanded;
            self.typing = false;
        } else if y < tray + 80. {
            self.expanded = true;
            self.typing = true;
        } else if y < tray + 136. {
            self.filter = (((x - 16.) / 65.6).floor() as i32).clamp(0, 4) as usize;
            self.scroll = 0;
            self.typing = false;
        } else {
            let idx = self.scroll + ((y - tray - 140.).max(0.) / 60.) as usize;
            let picked = self.list().nth(idx).cloned();
            self.select(picked);
            self.typing = false;
        }
    }
}
pub fn run(compass: bool) {
    let mut screen = Screen::open().expect("display");
    let input = violet::events().expect("input");
    let mut cv = screen.canvas();
    let fonts = Typography::load();
    let old = Fonts::load();
    let mut view = View::new(compass);
    let mut active = true;
    let mut next = Instant::now();
    let mut down = None;
    let mut last = (0., 0.);
    let mut dirty = true;
    println!("{}: ready", if compass { "compass" } else { "maps" });
    loop {
        if active && Instant::now() >= next {
            dirty |= view.poll();
            next = Instant::now() + Duration::from_secs(1)
        }
        if active && dirty {
            view.draw(&mut cv, &fonts, &old);
            screen.show_all(&cv);
            dirty = false
        }
        let evt = if active {
            match input.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(e) => e,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            }
        } else {
            match input.recv() {
                Ok(e) => e,
                Err(_) => break,
            }
        };
        if evt.kind == device::LIFECYCLE {
            if evt.value == device::FOCUS_LOST {
                active = false;
                down = None;
                view.last_map_tap = None;
                view.gps = None;
                view.center = None;
                view.panned = false;
                view.scene = Scene::default();
                view.selected = None;
                view.location = Location::Acquiring;
            }
            if evt.focus_gained() {
                if compass {
                    if let Some(target) = super::destination::take() {
                        view.follow_target = Some(target);
                    }
                } else {
                    view.compass = false;
                }
                active = true;
                dirty = true;
                next = Instant::now();
            }
            continue;
        }
        if !active {
            continue;
        }
        let (x, y) = (evt.x as f32 / 2., evt.y as f32 / 2.);
        match evt.kind {
            device::TOUCH_DOWN => {
                down = Some((x, y, view.tray()));
                last = (x, y)
            }
            device::TOUCH_MOVE => {
                if let Some((sx, sy, tray)) = down {
                    if view.compass && sy < 580. {
                        view.bearing =
                            (view.bearing - f64::from(x - last.0) * 0.5).rem_euclid(360.);
                        dirty = true;
                    } else if !view.compass
                        && sy < tray
                        && !view.typing
                        && !(sx >= 300. && (44.0..92.0).contains(&sy))
                    {
                        if let Some(p) = view.center {
                            view.center = Some(moved(
                                p,
                                f64::from(last.0 - x) / view.zoom,
                                f64::from(y - last.1) / view.zoom,
                            ));
                            view.panned = true;
                            dirty = true;
                        }
                    }
                    last = (x, y);
                }
            }
            device::TOUCH_UP => {
                if let Some((sx, sy, tray)) = down.take() {
                    if (x - sx).hypot(y - sy) < 5. {
                        view.tap(x, y)
                    } else if !view.compass && sy >= tray && sy < tray + 28. {
                        view.expanded = y < sy;
                        view.typing = false;
                        view.selected = None;
                    } else if !view.compass && sy >= tray + 136. {
                        view.scroll = (view.scroll as i32 + ((sy - y) / 60.).round() as i32)
                            .clamp(0, view.list().count().saturating_sub(1) as i32)
                            as usize
                    } else if view.panned {
                        view.refresh();
                    }
                    dirty = true
                }
            }
            _ => {
                if view.typing {
                    if let Some(k) = keyboard::from_event(&evt) {
                        view.key(k);
                        dirty = true
                    }
                }
            }
        }
    }
}
