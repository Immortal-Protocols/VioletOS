//! Maps (HANDOFF 7, the cell of Maps, and 7.1): the map under the whole screen, one key that
//! floats at its edge, and a tray at the foot that is search and kinds of place when closed,
//! the list of what is near when pulled up, and the card of a place when one is chosen.
//! Installed archives and streamed tiles share the camera, styles and place layers.
mod layers;
mod location;
#[cfg(test)]
mod replay;
use super::camera::{self, Camera, Sprung, Trail, BOTTOM, HEIGHT, MIDDLE, PEEK, TOP, WIDTH};
use super::draw;
use super::gather::{self, Gathering, Glide, Glides, Spot};
use super::ground::{self, Ground, Taken, Tones};
use super::sheets::{self, STYLES};
use super::tiles::{Cache, Pan};
use super::world::*;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use violet::faceplate::tokens::{gesture, layout, size, space, spring as named};
use violet::faceplate::{self as fp, parts, spring::{self as glides, project}, Typography};
use violet::keyboard::{self, Key, Keyboard};
use violet::location::{Location, Point};
use super::draw::mixed as mix;
use violet::{device, Canvas, Fonts, Rect};

/// The tray pulled up: two thirds of the map's height.
pub const TRAY: f32 = 502.0;
/// The line the tray is pulled by, and the room it has.
const GRAB: f32 = 20.0;
/// The key that floats at the top right: 12 from the edge, 8 under the band.
const KEY: (f32, f32, f32) = (WIDTH - layout::MARGIN - size::CONTROL_MD, TOP + space::S8, size::CONTROL_MD);
/// The pen under it, a tight seam apart (round 25: how the map is drawn). The reference has
/// the globe between the two; the Earth beyond the town is not built here, and nor is its key.
const PEN: (f32, f32, f32) = (KEY.0, KEY.1 + KEY.2 + layout::SEAM_TIGHT, KEY.2);
/// How far under the pen the list is opened (`openAt({ x, y: bottom + 6 })` in maps.js).
const UNDER_PEN: f32 = 6.0;

/// The list the pen opens (`fp-menu`, opened at a point `openAt` in src/components/menu.js):
/// two modules and a seam wide, a row of 44 for each way, a seam under the point; where it
/// would run past the margin it ends at the point instead (here: its right edge is the pen's
/// left), and where there is no room under the point it stands over it.
pub fn list_frame() -> (f32, f32, f32, f32) {
    list_place().0
}

/// The list's frame, and the corner it grows from (`--_ox`, `--_oy` of fp-menu: the left
/// edge when it runs right of the point, else the right; its top when it stands under the
/// point, else its foot), in logical px.
fn list_place() -> ((f32, f32, f32, f32), (f32, f32)) {
    let w = 2.0 * fp::tokens::module(WIDTH, layout::COLS_COMPACT) + layout::SEAM;
    let h = STYLES.len() as f32 * size::ROW_SM;
    let (ax, ay) = (PEN.0, PEN.1 + PEN.2 + UNDER_PEN);
    let left = ax + w <= WIDTH - layout::MARGIN;
    let below = ay + layout::SEAM + h <= parts::H - layout::MARGIN;
    let x = (if left { ax } else { ax - w }).clamp(layout::MARGIN, (WIDTH - layout::MARGIN - w).max(layout::MARGIN));
    let y = if below { ay + layout::SEAM } else { (ay - layout::SEAM - h).max(layout::MARGIN) };
    ((x, y, w, h), (if left { x } else { x + w }, if below { y } else { y + h }))
}

/// How small the list is when it begins to open and when it has closed (`enter.scale-from` of
/// the design's dist/tokens.js; the port's tokens.rs does not carry `enter`).
const LIST_FROM: f32 = 0.92;

/// The list's opacity on its way: from what it was to what it goes to, over
/// `duration::QUICK` on the standard easing (the CSS transition of fp-menu's plate).
#[derive(Clone, Copy, Debug)]
struct Fade {
    from: f32,
    to: f32,
    at: Instant,
}

impl Fade {
    fn at(&self, now: Instant) -> f32 {
        let t = now.saturating_duration_since(self.at).as_secs_f32() * 1000.0 / fp::tokens::duration::QUICK;
        self.from + (self.to - self.from) * glides::ease(t.min(1.0))
    }

    fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at).as_secs_f32() * 1000.0 >= fp::tokens::duration::QUICK
    }
}

/// How much of a rounded rectangle (device px, its corner `r`) covers a point.
fn covers(frame: Rect, r: f32, x: f32, y: f32) -> f32 {
    let (x0, y0, x1, y1) = (frame.x0 as f32, frame.y0 as f32, frame.x1 as f32, frame.y1 as f32);
    let (dx, dy) = ((x0 + r - x).max(x - (x1 - r)), (y0 + r - y).max(y - (y1 - r)));
    if dx > 0.0 && dy > 0.0 {
        (r + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0)
    } else {
        ((x - x0).min(x1 - x).min(y - y0).min(y1 - y) + 0.5).clamp(0.0, 1.0)
    }
}
/// The spring the map comes closer on by itself (round 18).
const GLIDE: fp::tokens::Spring = fp::spring::spring(0.6, 1.0);

/// From which height to which (log2 of the scale), and the ground that stays under the point.
#[derive(Clone, Copy, Debug)]
struct Closer {
    l0: f64,
    l1: f64,
    ox: f64,
    oy: f64,
    ax: f64,
    ay: f64,
}

impl Closer {
    fn about(cam: &Camera, px: f32, py: f32, z: f64) -> Self {
        let (ox, oy) = (f64::from(px - camera::MIDDLE.0), f64::from(py - camera::MIDDLE.1));
        Closer { l0: cam.z.log2(), l1: z.log2(), ox, oy, ax: cam.x + ox / cam.z, ay: cam.y - oy / cam.z }
    }
    /// The middle and the height at `u` of the way: the height straight in octaves.
    fn at(&self, u: f64) -> (f64, f64, f64) {
        let l = self.l0 + (self.l1 - self.l0) * u;
        let z = 2f64.powf(l);
        (self.ax - self.ox / z, self.ay + self.oy / z, l)
    }
}

/// A marker: a disc of 40, its figure at a pitch of 1.7; the chosen one 48 and 2, lifted 30.
const MARKER: f32 = 40.0;
const PITCH: f32 = 1.7;
/// How many results the list holds.
const RESULTS: usize = 24;
/// Places are read once, this far about where the map was opened.
const REGION: f64 = 30_000.0;

/// A group in view this frame: its middle on the screen and its places with theirs.
struct Seen {
    x: f32,
    y: f32,
    members: Vec<(usize, f32, f32)>,
    radius: f32,
}

/// What a part is felt as when the finger comes down on it: the square keys and the strong
/// one press (fp-button's press); the rest give nothing until they act.
fn key_feel(hold: Hold) -> Option<&'static str> {
    matches!(hold, Hold::Locate | Hold::Pen | Hold::Close | Hold::Guide).then_some("press")
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hold {
    Map,
    Locate,
    /// The pen: the list of the ways the map is drawn.
    Pen,
    /// One of the rows of the list while it is open.
    Ways(usize),
    Grab,
    Search,
    Layers,
    List(Option<usize>),
    Close,
    Guide,
    Keys,
    /// The bar a search that found nothing offers: it hands the words to the agent.
    Offer,
    Nothing,
}

struct Touch {
    hold: Hold,
    start: (f32, f32),
    last: (f32, f32),
    /// How far the finger has gone, by its way (the map) and whether it has left its slop.
    way: f32,
    slid: bool,
    /// The tray's height or the list's place when the finger came down.
    from: f32,
    /// The slop taken out once the tray's drag was recognised (so it does not jump).
    ox: f32,
    trail: Trail,
}

pub struct Maps {
    pub fonts: Typography,
    pub location: Location,
    reader: Option<location::Reader>,
    fix: Option<Point>,
    origin: Option<Point>,
    you: (f64, f64),
    catalog: Vec<Atlas>,
    online: super::online::Online,
    manual: bool,
    outside: bool,
    ground: Arc<Ground>,
    tiles: Option<Cache>,
    loaded: Option<(f64, f64, f64)>,
    pub sites: Vec<Site>,
    names: Vec<(Place, f64, f64)>,
    street_fade: super::street_fade::Streets,
    /// The camera: metres east and north, and the scale kept as its logarithm, so going out
    /// by half always takes the same time.
    vx: Sprung,
    vy: Sprung,
    lz: Sprung,
    /// The map coming closer by itself (round 18): one number from 0 to 1 on a spring without
    /// bounce, and from which height to which, about which ground.
    gl: Sprung,
    glide: Option<Closer>,
    flight: Option<super::flight::Flight>,
    panned: bool,
    pub layer: usize,
    /// How the map is drawn: an index of `sheets::STYLES` (the setting `mapStyle`).
    pub style: usize,
    /// The list of the ways is open.
    pub styles_open: bool,
    /// The list on its way (round 27: a menu opens and closes on the one movement): its scale
    /// from `LIST_FROM` to 1 on the glide, about the corner it grows from, and its opacity.
    list_scale: glides::Glide,
    list_fade: Option<Fade>,
    /// Its opacity as of the last frame.
    list_shown: f32,
    query: String,
    typing: bool,
    keys: Keyboard,
    pub picked: Option<usize>,
    /// The film of the bar that hands an empty search to the agent.
    offer: parts::OfferClock,
    grown: Sprung,
    /// The tray's height: a sheet, so it opens and closes on the one movement of round 27
    /// (`spring::Glide`), rising opening and falling closing, a throw shortening it.
    tray: glides::Glide,
    /// The list of what a search or a layer finds: the shared list physics (fp::scroll, as
    /// Music, Notes, the Store and Pixels): one to one under the finger with the slop taken
    /// out, a throw that slows by UIScrollView's 0.998 at full speed, rubber past its ends.
    scroll: fp::scroll::Scroller,
    /// The places the layer shows (indices of sites) and the same as spots of the ground.
    shown: Vec<usize>,
    spots: Vec<Spot>,
    pub gathering: Gathering,
    glides: Glides,
    seen: Vec<Seen>,
    frame: Option<Instant>,
    touch: Option<Touch>,
    last_tap: Option<Instant>,
}

fn inside(x: f32, y: f32, left: f32, top: f32, w: f32, h: f32) -> bool {
    x >= left && x < left + w && y >= top && y < top + h
}

fn coordinates(query: &str) -> Option<Point> {
    let (a, b) = query.split_once(',')?;
    let lat = a.trim().parse().ok()?;
    let lon = b.trim().parse().ok()?;
    ((-85.05113..=85.05113).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some(Point { lat, lon })
}

#[test]
fn manual_coordinates_are_bounded() {
    assert_eq!(coordinates("52.37308, 4.89255"),Some(super::online::DAM));
    for q in ["NaN,2","90,0","0,181","Berlin"] { assert!(coordinates(q).is_none()); }
}

fn local_ground(origin: Point, cam: Camera, loaded: Option<(f64, f64, f64)>,
                lookup: impl FnOnce(Point, f64) -> Option<Scene>) -> Option<(Arc<Ground>, f64)> {
    let need = f64::from((WIDTH / 2.0 + 12.0).hypot(BOTTOM - MIDDLE.1 + 12.0)) / cam.z;
    if loaded.is_some_and(|(x, y, reach)| (cam.x - x).hypot(cam.y - y) + need <= reach) {
        return None;
    }
    let reach = (need * 1.6).clamp(1200.0, 9000.0).max(need);
    let centre = moved(origin, cam.x, cam.y);
    let ground = lookup(centre, reach).map(|s| Arc::new(Ground::of(&s, origin))).unwrap_or_default();
    Some((ground, reach))
}

#[test]
fn local_lookup_follows_camera_only_beyond_loaded_radius() {
    let origin = Point { lat: 52.37308, lon: 4.89255 };
    let db = Atlas::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/maps/berlin.vmap"))).unwrap();
    let mut cam = Camera { x: 0., y: 0., z: camera::FIRST };
    let (ground, reach) = local_ground(origin, cam, None, |p, r| Some(db.around(p, r).unwrap())).unwrap();
    assert!(ground.is_empty());
    let loaded = Some((0., 0., reach));
    cam.x = 5.;
    assert!(local_ground(origin, cam, loaded, |_, _| panic!()).is_none());
    cam.x = reach;
    assert!(local_ground(origin, cam, loaded, |p, _| { assert!(p.lon > origin.lon); None }).is_some());
}

impl Maps {
    pub fn new() -> Self {
        let catalog = ["/data/lastbook-map.vmap", "/etc/lastbook-map.vmap"].iter().filter_map(|p| Atlas::open(Path::new(p)).ok()).collect();
        Self::with(catalog)
    }

    pub fn with(catalog: Vec<Atlas>) -> Self {
        Self {
            fonts: Typography::load(),
            location: Location::Acquiring,
            reader: None,
            fix: None,
            origin: None,
            you: (0.0, 0.0),
            catalog,
            online: Default::default(),
            manual: false,
            outside: false,
            ground: Arc::default(),
            tiles: None,
            loaded: None,
            sites: Vec::new(),
            names: Vec::new(),
            street_fade: Default::default(),
            vx: Sprung::at(0.0, &named::SETTLE, 0.5),
            vy: Sprung::at(0.0, &named::SETTLE, 0.5),
            lz: Sprung::at(camera::FIRST.log2() as f32, &named::MOVE, 0.0004),
            gl: Sprung::at(0.0, &GLIDE, 0.0004),
            glide: None,
            flight: None,
            panned: false,
            layer: 0,
            style: sheets::chosen(),
            styles_open: false,
            list_scale: glides::Glide::at(LIST_FROM),
            list_fade: None,
            list_shown: 0.0,
            query: String::new(),
            typing: false,
            keys: Keyboard::with_action("Search"),
            picked: None,
            offer: Default::default(),
            grown: Sprung::at(0.0, &named::SNAP, 0.002),
            tray: glides::Glide::at(PEEK),
            scroll: fp::scroll::Scroller::new(1.0, 0.0),
            shown: Vec::new(),
            spots: Vec::new(),
            gathering: Gathering::default(),
            glides: Glides::new(),
            seen: Vec::new(),
            frame: None,
            touch: None,
            last_tap: None,
        }
    }

    // ---------------------------------------------------------------- where the handset is

    pub fn camera(&self) -> Camera {
        Camera { x: f64::from(self.vx.value()), y: f64::from(self.vy.value()), z: 2f64.powf(f64::from(self.lz.value())) }
    }

    /// Look at a point of the ground from a height, at once.
    pub fn look_at(&mut self, x: f64, y: f64, z: f64) {
        self.flight = None;
        self.glide = None;
        self.gl.set(self.gl.value());
        self.vx.set(x as f32);
        self.vy.set(y as f32);
        self.lz.set(z.log2() as f32);
    }

    /// The handset stands here. The first fix is the origin of the map's ground.
    pub fn stand(&mut self, fix: Point) {
        let Some(origin) = self.origin.filter(|o| distance(*o, fix) < REGION / 2.0) else {
            if self.online.showing || self.online.waiting {
                self.online.cancel();
                self.ground = Arc::default();
                self.tiles = None;
            }
            self.origin = Some(fix);
            self.fix = Some(fix);
            self.you = (0.0, 0.0);
            let places = self.catalog.iter().filter_map(|db| db.places(fix, REGION).ok()).find(|p| !p.is_empty()).unwrap_or_default();
            self.place(places, fix);
            self.look_at(0.0, 0.0, camera::FIRST);
            self.panned = false;
            self.loaded = None;
            self.load();
            return;
        };
        self.fix = Some(fix);
        self.you = offset(origin, fix);
        if !self.panned {
            self.vx.to(self.you.0 as f32, &named::MOVE);
            self.vy.to(self.you.1 as f32, &named::MOVE);
        }
    }

    // Online snapshots reorder sites. Carry only visible motion across the
    // replacement, by stable place identity, within this ground coordinate frame.
    fn refresh_pins(&mut self, sites: Vec<Site>, origin: Point) {
        let mut previous: std::collections::HashMap<_, _> = self.glides.drain()
            .map(|(i, glide)| (std::mem::take(&mut self.sites[i].id), glide)).collect();
        self.set_sites(sites, origin);
        for (i, site) in self.sites.iter().enumerate() {
            if let Some(glide) = previous.remove(&site.id) {
                self.glides.insert(i, glide);
            }
        }
    }

    /// Lay the places of the map set on the ground about an origin.
    pub fn place(&mut self, places: Vec<Place>, origin: Point) {
        let sites = places.into_iter().map(|p| Site::new(p, origin)).collect();
        self.set_sites(sites, origin);
    }

    fn set_sites(&mut self, mut sites: Vec<Site>, origin: Point) {
        self.origin = Some(origin);
        self.names.clear();
        sites.retain(|site| {
            if !site.place.settlement() { return true; }
            self.names.push((site.place.clone(), site.x, site.y));
            self.online.showing
        });
        self.sites = sites;
        self.picked = None;
        self.glides.clear();
        self.gathering.forget();
        self.show();
    }

    /// Discard the active view and its location. The private disk cache survives.
    pub fn forget(&mut self) {
        self.reader = None;
        self.flight = None;
        self.glide = None;
        self.street_fade = Default::default();
        self.online.cancel();
        self.manual = false;
        self.outside = false;
        self.query.clear();
        self.fix = None;
        self.origin = None;
        self.tiles = None;
        self.ground = Arc::default();
        self.loaded = None;
        self.sites.clear();
        self.names.clear();
        self.shown.clear();
        self.spots.clear();
        self.seen.clear();
        self.glides.clear();
        self.gathering.forget();
        self.picked = None;
        self.panned = false;
        self.typing = false;
        self.tray.set(PEEK);
        self.grown.set(0.0);
    }

    pub fn poll(&mut self) -> bool {
        if self.reader.is_none() {
            self.reader = location::Reader::start(Location::read);
        }
        if self.reader.as_mut().is_some_and(location::Reader::request) {
            return false;
        }
        self.reader = None;
        self.update_location(Location::Unavailable)
    }

    fn update_location(&mut self, read: Location) -> bool {
        let changed = read != self.location;
        self.location = read;
        if self.manual { return changed; }
        match read {
            Location::Fix(p) | Location::TestFix(p) => {
                if self.fix.is_none_or(|old| distance(old, p) > 2.0) {
                    self.stand(p);
                    return true;
                }
            }
            // The foreground service can report "acquiring" between fixes.
            // Hide the dot, but keep the camera, tiles and active gesture.
            Location::Acquiring => {
                self.fix = None;
            }
            Location::Denied | Location::Unavailable => {
                if self.origin.is_some() {
                    self.forget();
                    return true;
                }
            }
        }
        changed
    }

    // Flights and anchored zooms have a known endpoint. Request its data
    // once instead of cancelling downloads at every intermediate scale.
    fn destination(&self) -> Option<Camera> {
        if let Some(f) = self.flight { return Some(f.end); }
        if let Some(g) = self.glide {
            let (x, y, l) = g.at(1.0);
            return Some(Camera { x, y, z: 2f64.powf(l as f32 as f64) });
        }
        self.lz.motion.moving().then(|| Camera {
            x: self.vx.target().into(), y: self.vy.target().into(),
            z: 2f64.powf(self.lz.target().into()),
        })
    }

    /// Read the shapes about the camera, if what is in memory does not reach.
    fn load(&mut self) {
        let Some(origin) = self.origin else { return };
        let cam = self.destination().unwrap_or_else(|| self.camera());
        let Some((ground, reach)) = local_ground(origin, cam, self.loaded, |centre, reach| {
            self.catalog.iter().filter_map(|db| db.around(centre, reach).ok()).find(|scene| !scene.shapes.is_empty())
        }) else {
            if self.outside { self.request_view(origin, cam); }
            return;
        };
        let was_outside = self.outside;
        self.outside = ground.is_empty();
        if self.outside {
            self.request_view(origin, cam);
        } else if self.online.showing || self.online.waiting || was_outside {
            self.online.cancel();
            let places = self.catalog.iter().filter_map(|db| db.places(origin, REGION).ok()).find(|p| !p.is_empty()).unwrap_or_default();
            self.place(places, origin);
        }
        if !self.outside || !self.online.showing {
            self.tiles = None;
            self.ground = ground;
        }
        self.loaded = Some((cam.x, cam.y, reach));
    }

    fn request_view(&mut self, origin: Point, cam: Camera) {
        let reuse = self.online.showing && self.tiles.as_ref().is_some_and(|c| {
            (self.flight.is_some() && c.same_style(self.style)) || c.covers(&cam, self.style)
        });
        let corridor = self.flight.filter(|_| !self.tiles.as_ref().is_some_and(Cache::prepared)).map(|f| f.corridor());
        let velocity = self.touch.as_ref().filter(|_| self.dragging_map())
            .and_then(|t| t.trail.speed(self.frame?));
        self.online.update(origin, cam, self.style, reuse, corridor, velocity);
    }

    fn receive_tiles(&mut self) -> bool {
        use super::online::{Budget, Update};
        let Some(origin) = self.origin else { return false };
        let budget = if self.flight.is_some() || self.glide.is_some() || self.lz.motion.moving() {
            Budget::Paused
        } else if self.dragging_map() || self.vx.motion.moving() || self.vy.motion.moving() {
            Budget::OneTile
        } else if self.tiles.as_ref().is_none_or(Cache::settled) {
            Budget::Idle
        } else {
            Budget::Paused
        };
        let Some(update) = self.online.poll(budget) else { return false };
        let sites = match update {
            Update::Margin(ground) => {
                return self.tiles.as_mut().is_some_and(|cache| cache.extend_margin(&self.ground, ground));
            }
            Update::Base(mut frame) => {
                if frame.preview && frame.cache.is_none() {
                    let target = self.flight.map_or_else(|| self.camera(), |f| f.end);
                    if self.tiles.as_ref().is_some_and(|c| c.loses_coverage(target, &frame.ground)) {
                        return true;
                    }
                }
                if frame.ground.is_empty() && !self.online.showing {
                    return self.sites.is_empty();
                }
                self.online.showing = true;
                if let Some(mut next) = frame.cache.take() {
                    if let Some(old) = self.tiles.take() {
                        next.reuse(old, &self.ground, &frame.ground);
                    }
                    self.tiles = Some(*next);
                } else if frame.ground.is_empty() {
                    self.tiles = None;
                } else if let Some(tiles) = &mut self.tiles {
                    tiles.revise(&frame.ground);
                }
                self.ground = frame.ground;
                return true;
            }
            Update::Streets(streets) => {
                self.online.streets = streets;
                return self.online.showing;
            }
            Update::Pins(sites) => sites,
        };
        if !self.online.showing && sites.is_empty() {
            return self.sites.is_empty();
        }
        let chosen = self.picked.map(|i| self.sites[i].id.clone());
        self.online.showing = !self.ground.is_empty() || !sites.is_empty();
        self.refresh_pins(sites, origin);
        if let Some(id) = chosen {
            self.picked = self.sites.iter().position(|s| s.id == id);
            if self.picked.is_none() { self.pick(None, false); }
        }
        self.scroll.set(0.);
        true
    }

    pub fn status(&self) -> &'static str {
        if self.online.showing || (self.manual && !self.ground.is_empty()) { return ""; }
        if self.online.waiting && self.ground.is_empty() { return "Loading map…"; }
        if self.outside && self.ground.is_empty() { return self.online.missing(); }
        if self.manual && self.ground.is_empty() { return "No saved map here"; }
        match self.location {
            Location::Denied => "Location access is off",
            Location::Unavailable => "Location unavailable",
            Location::Acquiring => "Finding your location",
            _ if self.catalog.is_empty() => "No offline map installed",
            _ if self.ground.is_empty() => "Outside the installed map",
            Location::TestFix(_) => "Simulator location",
            _ => "",
        }
    }

    // ---------------------------------------------------------------- what is shown

    /// The places the layer shows on the map: its own, and the landmarks that always stay.
    fn show(&mut self) {
        let layer = self.layer;
        self.shown = (0..self.sites.len())
            .filter(|&i| {
                let place = &self.sites[i].place;
                let own = place.layer();
                if place.settlement() { false } else if layer == 0 { own != PLACE || place.landmark() } else { own + 1 == layer || (own == PLACE && place.landmark()) }
            })
            .collect();
        self.spots = self.shown.iter().map(|&i| Spot { id: self.sites[i].id.clone(), x: self.sites[i].x, y: self.sites[i].y }).collect();
    }

    fn away(&self, site: &Site) -> f64 {
        (site.x - self.you.0).hypot(site.y - self.you.1)
    }

    /// The list of the tray: what the search finds, or what the layer holds, nearest first.
    pub fn results(&self) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        let mut found: Vec<usize> = (0..self.sites.len())
            .filter(|&i| {
                let place = &self.sites[i].place;
                let own = place.layer();
                if !query.is_empty() {
                    format!("{} {} {}", place.label(), place.kind_name(), LAYERS[own].1).to_lowercase().contains(&query)
                } else if self.layer == 0 {
                    own != PLACE
                } else {
                    own + 1 == self.layer
                }
            })
            .collect();
        found.sort_by(|&a, &b| self.away(&self.sites[a]).total_cmp(&self.away(&self.sites[b])));
        found.truncate(RESULTS);
        found
    }

    // ---------------------------------------------------------------- the tray

    fn tray_top(&self) -> f32 {
        // pulled past its height the tray gives nothing more
        BOTTOM - self.tray.value.min(TRAY)
    }

    fn row(&self) -> f32 {
        fp::look().row
    }

    fn note_lines(&self, place: &Place) -> Vec<String> {
        place.note().map(|note| parts::wrap(&self.fonts, parts::caption_style(), note, parts::FULL - 2.0 * layout::PAD_LG)).unwrap_or_default()
    }

    /// The card of a place, as high as it needs: its head, its caution, the key.
    fn card_height(&self, place: &Place) -> f32 {
        let t = fp::t();
        let head = (t.readout_sm.line + space::S4 + t.label.line).max(size::CONTROL_MD);
        let lines = self.note_lines(place).len() as f32;
        let note = if lines > 0.0 { space::S8 + 2.0 * layout::PAD + lines * t.caption.line } else { 0.0 };
        (2.0 * GRAB + head + note + space::S8 + fp::look().key).min(TRAY)
    }

    fn stops(&self) -> Vec<f32> {
        match self.picked {
            Some(i) => vec![self.card_height(&self.sites[i].place)],
            None => vec![PEEK, TRAY],
        }
    }

    /// The tray goes to a height: up is opening, down closing; `velocity` is the hand's (up).
    fn settle(&mut self, to: f32, velocity: f32) {
        let opening = to >= self.tray.value;
        self.tray.to(to, opening, velocity, Instant::now());
    }

    /// Where the list's window begins and ends on the screen, and how far the list can be
    /// moved when the tray is up.
    fn list_window(&self, count: usize) -> (f32, f32, f32) {
        let head = GRAB + space::S8 + 2.0 * (size::CONTROL_MD + space::S8);
        let keys = if self.typing { keyboard::TOP as f32 / fp::SCALE } else { BOTTOM };
        let top = self.tray_top() + head;
        let foot = (self.tray_top() + TRAY - GRAB).min(BOTTOM).min(keys);
        let all = count as f32 * (self.row() + layout::SEAM) - layout::SEAM;
        let room = (BOTTOM - GRAB).min(keys) - (BOTTOM - TRAY + head);
        (top, foot, (all - room).max(0.0))
    }

    /// Choose a place, or none. From the list the map goes to it: it comes to stand in the
    /// middle of what the card leaves free, at 0.8 px a metre or closer.
    pub fn pick(&mut self, site: Option<usize>, centre: bool) {
        self.picked = site;
        self.typing = false;
        self.grown.set(0.0);
        match site {
            Some(i) => {
                self.grown.to(1.0, &named::SNAP);
                let card = self.card_height(&self.sites[i].place);
                self.settle(card, 0.0);
                if centre {
                    let cam = self.camera();
                    let z = cam.z.max(0.8);
                    let up = f64::from((HEIGHT - card) / 2.0 - (HEIGHT - PEEK) / 2.0) / z;
                    self.fly(self.sites[i].x, self.sites[i].y + up, z);
                    self.panned = true;
                }
            }
            None => self.settle(PEEK, 0.0),
        }
    }

    /// Short moves use springs. Longer moves open out to show both endpoints.
    fn fly(&mut self, x: f64, y: f64, z: f64) {
        // A locate press also supersedes an unfinished double tap.
        self.glide = None;
        self.gl.set(0.);
        let from = self.camera();
        let end = Camera { x: x as f32 as f64, y: y as f32 as f64, z: 2f64.powf(z.log2() as f32 as f64) };
        self.flight = super::flight::Flight::new(from, end, Instant::now());
        if self.flight.is_some() {
            self.vx.set(from.x as f32);
            self.vy.set(from.y as f32);
            self.lz.set(from.z.log2() as f32);
            return;
        }
        self.set_fineness();
        self.vx.to(x as f32, &fp::spring::spring(0.42, 1.0));
        self.vy.to(y as f32, &fp::spring::spring(0.42, 1.0));
        self.lz.to(z.log2() as f32, &fp::spring::spring(0.85, 1.0));
    }

    /// The camera comes to rest within a fifth of a pixel, at any height.
    fn set_fineness(&mut self) {
        let fine = (0.2 / self.camera().z) as f32;
        self.vx.precision = fine;
        self.vy.precision = fine;
    }

    /// Come closer (or go away) by a factor about a point of the screen: one straight
    /// movement (round 18). The height runs from where it is to where it goes on one number
    /// (0 to 1, a spring without bounce), and the middle is worked out from the height at each
    /// moment, so the ground under the finger stays there. (Before, the height and the two
    /// sides of the middle each had a spring of their own and did not agree on the way.)
    fn zoom_at(&mut self, px: f32, py: f32, factor: f64) {
        let cam = self.camera();
        let from = self.glide.map_or(f64::from(self.lz.target()), |g| g.l1);
        let z = camera::limited(2f64.powf(from) * factor, true);
        // Retarget from the displayed camera, carrying velocity in octaves/s
        // across the change in span. At the zoom limit keep the existing path.
        if self.glide.is_some_and(|g| g.l1 == z.log2()) { return; }
        let next = Closer::about(&cam, px, py, z);
        let span = next.l1 - next.l0;
        if span.abs() < 1e-6 { return; }
        let speed = self.glide.map_or(0.0, |g| {
            f64::from(self.gl.motion.velocity) * (g.l1 - g.l0) / span
        });
        self.set_fineness();
        self.glide = Some(next);
        self.gl.set(0.0);
        self.gl.thrown(1.0, speed as f32, &GLIDE);
        self.panned = true;
    }

    // ---------------------------------------------------------------- one frame

    /// Move what moves: the camera, the tray, the chosen marker, and every place on its way
    /// into a disc or out of one. Returns true while something is still moving.
    pub fn advance(&mut self, now: Instant) -> bool {
        let dt = self.frame.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f64() * 1000.0);
        self.frame = Some(now);
        let camera = self.online.showing.then(|| self.camera());
        let in_motion = camera.is_some() && !self.still_online();
        let mut moving = self.tiles.as_mut().is_some_and(|cache| {
            cache.motion(in_motion);
            cache.ready(now, camera)
        });
        moving |= self.street_fade.animating && self.origin.is_some();
        for sprung in [&mut self.vx, &mut self.vy, &mut self.lz, &mut self.gl, &mut self.grown] {
            moving |= sprung.advance(now);
        }
        if self.scroll.moving() {
            self.scroll.step(now);
            moving = true;
        }
        if self.tray.moving() {
            self.tray.advance(now);
            moving = true;
        }
        if self.list_scale.moving() || self.list_fade.is_some() {
            self.list_scale.advance(now);
            if self.list_fade.is_some_and(|f| f.done(now)) {
                self.list_fade = None;
                // closed and faded: what is left of its shrinking is not seen
                if !self.styles_open {
                    self.list_scale.set(LIST_FROM);
                }
            }
            self.list_shown = self.list_alpha(now);
            moving = true;
        }
        if let Some(g) = self.glide {
            let (x, y, l) = g.at(f64::from(self.gl.value()));
            self.lz.set(l as f32);
            self.vx.set(x as f32);
            self.vy.set(y as f32);
            if !self.gl.motion.moving() {
                self.glide = None;
            }
        }
        let route = self.flight.filter(|_| self.online.showing).map(|f| f.corridor());
        let covered = self.tiles.as_mut().is_some_and(|c| c.prepare(route));
        if let Some(f) = &mut self.flight {
            let frame = measure!(CAMERA, f.advance(now, route.is_none() || covered, |next| {
                self.tiles.as_ref().is_some_and(|cache| cache.outruns_grid(next))
            }));
            let cam = frame.unwrap_or(f.end);
            self.vx.set(cam.x as f32);
            self.vy.set(cam.y as f32);
            self.lz.set(cam.z.log2() as f32);
            if frame.is_none() { self.flight = None; }
            moving = true;
        }
        // A map drag can accept new ground. While a row or marker is
        // pressed its index must continue to refer to the same place.
        if self.touch.is_none() {
            self.load();
            moving |= self.receive_tiles();
        } else if self.dragging_map() && self.outside {
            if let Some(origin) = self.origin {
                self.request_view(origin, self.camera());
            }
            moving |= self.receive_tiles();
        }
        let cam = self.camera();
        self.seen.clear();
        // the bar's film plays while a search finds nothing
        let words = (self.picked.is_none() && !self.query.trim().is_empty() && self.results().is_empty()).then(|| self.query.trim().to_string());
        self.offer.track(words.as_deref());
        moving |= self.offer.playing();
        if self.origin.is_none() || cam.z < 0.03 {
            return moving;
        }
        // which places stand together: decided for this step of nearness, not for this frame
        let chosen = self.picked.map(|i| self.sites[i].id.clone());
        // (while it comes closer by itself the grouping is the one of where it will arrive: the
        // discs part once, on the way, and not at every step it passes)
        let decided_at = match self.glide {
            Some(g) => {
                self.gathering.arrive();
                2f64.powf(g.l1)
            }
            None => cam.z,
        };
        measure!(GROUPS, self.gathering.decide(decided_at, self.layer, chosen.as_deref(), &self.spots));
        let ease = gather::ease(dt);
        let bottom = self.tray_top();
        for group in self.gathering.groups() {
            let (gx, gy) = cam.to_px(group.x, group.y);
            let cy = gy - TOP;
            if gx < -90.0 || cy < -90.0 || gx > WIDTH + 90.0 || cy > HEIGHT + 90.0 {
                for &member in &group.members {
                    self.glides.remove(&self.shown[member]);
                }
                continue;
            }
            let many = group.many();
            let count = group.members.len();
            // New arrivals join the existing disc where it is in flight.
            let prior = group.members.iter().find_map(|&m| self.glides.get(&self.shown[m]).copied());
            // The margin keeps glides alive across a pan. Start the entrance
            // only when the marker reaches the visible map. Never charge time
            // spent loading a snapshot to a group that did not exist last frame.
            let radius = gather::radius(count) as f32;
            let visible = gx + radius > 0. && gx - radius < WIDTH
                && gy + radius > TOP && gy - radius < bottom;
            let mut label = prior.map_or_else(|| crate::transition::Blend::new(count, self.online.showing), |g| g.label);
            if visible || label.opacity() > 0. {
                moving |= label.weight < 1.;
                moving |= label.advance(count, if prior.is_some() { dt } else { 0. });
            }
            let mut centre = (0., 0.);
            let mut members = Vec::with_capacity(count);
            for &member in &group.members {
                let site = self.shown[member];
                let glide = self.glides.entry(site).or_insert_with(|| {
                    prior.filter(|g| many && g.gone > 0.98).unwrap_or_else(|| Glide::begin(many, group.x, group.y))
                });
                glide.label = label;
                moving |= glide.step(many, group.x, group.y, cam.z, ease);
                centre.0 += glide.x;
                centre.1 += glide.y;
                let (px, py) = cam.to_px(self.sites[site].x, self.sites[site].y);
                members.push((site, px, py));
            }
            let (x, y) = if many { cam.to_px(centre.0 / count as f64, centre.1 / count as f64) } else { (gx, gy) };
            self.seen.push(Seen { x, y, members, radius });
        }
        moving
    }

    // Express both a drag and its coast as viewport pixels per second.
    // The raster scheduler never needs to know which gesture moved the map.
    fn pan_velocity(&self, now: Instant, cam: Camera) -> Option<(f32, f32)> {
        if self.flight.is_some() || self.glide.is_some() || self.lz.motion.moving() {
            return None;
        }
        if self.dragging_map() {
            let (x, y) = self.touch.as_ref()?.trail.speed(now).unwrap_or_default();
            return Some((-x * fp::SCALE, -y * fp::SCALE));
        }
        let scale = cam.z as f32 * fp::SCALE;
        (self.vx.motion.moving() || self.vy.motion.moving())
            .then(|| (self.vx.motion.velocity * scale, -self.vy.motion.velocity * scale))
    }

    pub fn finish_frame(&mut self, start: Instant, moving: bool) {
        let cam = self.camera();
        let pan = self.pan_velocity(start, cam).map(|velocity| Pan { camera: cam, velocity });
        if let Some(cache) = &mut self.tiles {
            cache.finish_frame(start.elapsed(), moving || self.touch.is_some(), pan);
        }
    }

    fn still_online(&self) -> bool {
        self.online.showing && self.touch.is_none() && self.glide.is_none() && self.flight.is_none()
            && !self.vx.motion.moving() && !self.vy.motion.moving() && !self.lz.motion.moving()
    }

    fn dragging_map(&self) -> bool {
        self.touch.as_ref().is_some_and(|t| t.hold == Hold::Map && t.way >= 6.)
    }

    pub fn wake(&self) -> Option<Instant> {
        let keys = self.keys.next_tick().filter(|_| self.typing);
        let fix = self.reader.as_ref().is_some_and(location::Reader::pending)
            .then(|| Instant::now() + violet::frame::PERIOD);
        keys.into_iter().chain(fix).chain(self.tiles.as_ref().and_then(Cache::wake))
            .chain((self.street_fade.animating && self.origin.is_some()).then(|| Instant::now() + violet::frame::PERIOD))
            .chain((self.online.waiting && (self.touch.is_none() || self.dragging_map())).then(|| Instant::now() + violet::frame::PERIOD)).min()
    }

    /// Consume service replies on the UI thread, even with no keyboard or animation.
    pub fn tick(&mut self) -> bool {
        let changed = self.reader.as_mut().and_then(location::Reader::take)
            .is_some_and(|fix| self.update_location(fix));
        if !self.typing {
            return changed;
        }
        let (keys, mut redraw) = self.keys.tick();
        redraw |= changed;
        for key in keys {
            redraw |= self.key(key);
        }
        redraw
    }

    // ---------------------------------------------------------------- drawing

    pub fn draw(&mut self, cv: &mut Canvas, old: &Fonts) {
        let tones = Tones::drawn(STYLES[self.style].sheet.as_ref());
        let cam = self.camera();
        let map = fp::bounds(0.0, TOP, WIDTH, HEIGHT);
        cv.reset_clip();
        cv.fill(fp::bounds(0.0, 0.0, WIDTH, TOP), fp::g().chassis);
        cv.fill(fp::bounds(0.0, BOTTOM, WIDTH, parts::H - BOTTOM), fp::g().chassis);
        cv.set_clip(map);
        if self.origin.is_some() {
            // The tray covers the rest, except at its two rounded corners.
            let below = ((self.tray_top() + fp::look().corner.tile) * fp::SCALE).ceil() as i32 + 1;
            cv.set_clip(Rect::new(map.x0, map.y0, map.x1, below.min(map.y1)));
            self.lay_ground(cv, &cam, &tones);
            cv.set_clip(map);
            measure!(POINTS, self.points().draw(cv, &cam, &tones));
            measure!(LOCATION, layers::location(cv, &cam, &tones, self.fix.map(|_| self.you)));
            self.draw_foot(cv, &cam, &tones);
        } else {
            cv.fill(map, tones.land);
        }
        cv.reset_clip();
        let (g, b) = (fp::g(), fp::b());
        let pressed = self.touch.as_ref().map(|t| t.hold);
        // the key that floats: back to where you are
        let on = pressed == Some(Hold::Locate);
        square_key(cv, (KEY.0, KEY.1, KEY.2), "locate", if on { b.key_pressed } else { b.key }, b.ink_1, on);
        // the pen under it: how the map is drawn
        let on = pressed == Some(Hold::Pen);
        square_key(cv, (PEN.0, PEN.1, PEN.2), "edit", if on { b.key_pressed } else { b.key }, b.ink_1, on);
        let status = self.status();
        if !status.is_empty() {
            if matches!(self.location, Location::TestFix(_)) && !self.ground.is_empty() {
                self.fonts.label(cv, fp::t().fine, status, layout::MARGIN, TOP + 55., g.ink_2);
            } else {
                self.fonts.label(cv, fp::t().body, status, layout::PAD_LG, 202.0, g.ink_2);
            }
        }
        cv.set_clip(map);
        self.draw_tray(cv, pressed);
        cv.reset_clip();
        if self.styles_open || self.list_shown > 0.0 {
            let (scale, alpha) = (self.list_scale.value, self.list_shown);
            if scale >= 1.0 - 1e-4 && alpha >= 1.0 - 1e-3 {
                self.draw_ways(cv, pressed);
            } else if alpha > 0.0 {
                self.draw_ways_on_their_way(cv, pressed, scale, alpha);
            }
        }
        if self.typing {
            self.keys.draw(cv, old);
        } else {
            fp::home_indicator(cv);
        }
    }

    fn browse(&mut self, point: Point) {
        self.forget();
        self.manual = true;
        self.origin = Some(point);
        self.query.clear();
        let places = self.catalog.iter().filter_map(|db| db.places(point, REGION).ok()).find(|p| !p.is_empty()).unwrap_or_default();
        self.place(places, point);
        self.you = (0.,0.);
        self.look_at(0.,0.,camera::FIRST);
    }

    /// The list of the ways the map is drawn (`fp-menu`): what floats is the strong surface,
    /// with no scrim and no shadow; a row of 44 for each, its name in `label` 16 from the
    /// edge, a hairline between them; a row darkens while it is pressed.
    fn draw_ways(&self, cv: &mut Canvas, pressed: Option<Hold>) {
        let (f, b, t) = (&self.fonts, fp::b(), fp::t());
        let (x, y, w, h) = list_frame();
        let plate = fp::bounds(x, y, w, h);
        fp::tile(cv, plate, b.strong);
        let clip = cv.clip();
        for (i, style) in STYLES.iter().enumerate() {
            let top = y + i as f32 * size::ROW_SM;
            if pressed == Some(Hold::Ways(i)) {
                cv.set_clip(clip.intersect(fp::bounds(x, top, w, size::ROW_SM)));
                fp::tile(cv, plate, b.strong_well);
                cv.set_clip(clip);
            }
            f.label(cv, t.label, style.name, x + layout::PAD_LG, top + (size::ROW_SM - t.label.line) / 2.0, b.on_strong);
            if i + 1 < STYLES.len() {
                let hair = fp::bounds(x, top + size::ROW_SM - size::STROKE_HAIR, w, size::STROKE_HAIR).intersect(clip);
                let alpha = (b.strong_line >> 24) as f32 / 255.0;
                for py in hair.y0..hair.y1 {
                    for px in hair.x0..hair.x1 {
                        cv.blend(px, py, b.strong_line, alpha);
                    }
                }
            }
        }
    }

    /// The list on its way in or out: drawn as it stands, then laid back over what lies under
    /// it at `scale` about the corner it grows from and at `alpha` (fp-menu's plate: `scale`,
    /// `opacity`, `transform-origin`).
    fn draw_ways_on_their_way(&self, cv: &mut Canvas, pressed: Option<Hold>, scale: f32, alpha: f32) {
        let ((x, y, w, h), (ox, oy)) = list_place();
        let frame = fp::bounds(x, y, w, h);
        let area = frame.intersect(cv.bounds());
        if area.is_empty() {
            return;
        }
        let (aw, ah) = (area.width() as usize, area.height() as usize);
        let grab = |cv: &Canvas| {
            let mut out = Vec::with_capacity(aw * ah);
            for py in area.y0..area.y1 {
                let row = py as usize * cv.w;
                out.extend_from_slice(&cv.px[row + area.x0 as usize..row + area.x1 as usize]);
            }
            out
        };
        let under = grab(cv);
        self.draw_ways(cv, pressed);
        let list = grab(cv);
        let (ox, oy) = (ox * fp::SCALE, oy * fp::SCALE);
        let r = fp::look().corner.tile * fp::SCALE;
        let at = |sx: i32, sy: i32| list[(sy.clamp(0, ah as i32 - 1) as usize) * aw + sx.clamp(0, aw as i32 - 1) as usize];
        for py in area.y0..area.y1 {
            let row = py as usize * cv.w;
            for px in area.x0..area.x1 {
                let below = under[(py - area.y0) as usize * aw + (px - area.x0) as usize];
                // where this pixel's middle comes from in the list as it stands
                let (sx, sy) = (ox + (px as f32 + 0.5 - ox) / scale, oy + (py as f32 + 0.5 - oy) / scale);
                let cover = covers(frame, r, sx, sy) * alpha;
                cv.px[row + px as usize] = if cover <= 0.0 {
                    below
                } else {
                    // the list there, between its four nearest pixels
                    let (fx, fy) = (sx - 0.5 - area.x0 as f32, sy - 0.5 - area.y0 as f32);
                    let (ix, iy) = (fx.floor() as i32, fy.floor() as i32);
                    let (tx, ty) = (fx - ix as f32, fy - iy as f32);
                    let top = mix(at(ix, iy), at(ix + 1, iy), tx);
                    let foot = mix(at(ix, iy + 1), at(ix + 1, iy + 1), tx);
                    mix(below, mix(top, foot, ty), cover)
                };
            }
        }
    }

    /// Open or close the list of the ways (fp-menu's `open`): opening, it begins small and
    /// unseen (`openAt`) and grows on the opening glide as it comes in; closing, it shrinks on
    /// the closing glide as it goes.
    fn show_list(&mut self, open: bool, now: Instant) {
        if open == self.styles_open {
            return;
        }
        // (how clear it is now, read before it is told which way it goes)
        let from = self.list_alpha(now);
        self.styles_open = open;
        if open {
            self.list_scale.set(LIST_FROM);
            self.list_scale.to(1.0, true, 0.0, now);
            self.list_fade = Some(Fade { from: 0.0, to: 1.0, at: now });
        } else {
            self.list_scale.to(LIST_FROM, false, 0.0, now);
            self.list_fade = Some(Fade { from, to: 0.0, at: now });
        }
        self.list_shown = self.list_alpha(now);
    }

    /// How clear the list is at `now`.
    fn list_alpha(&self, now: Instant) -> f32 {
        self.list_fade.map_or(if self.styles_open { 1.0 } else { 0.0 }, |f| f.at(now))
    }

    /// The row of the list under a point, if the point is on the list.
    fn way_at(x: f32, y: f32) -> Option<usize> {
        let (lx, ly, w, h) = list_frame();
        inside(x, y, lx, ly, w, h).then(|| (((y - ly) / size::ROW_SM) as usize).min(STYLES.len() - 1))
    }

    /// Draw the map another way, and keep the choice.
    pub fn draw_as(&mut self, style: usize) {
        let style = style.min(STYLES.len() - 1);
        if style != self.style {
            if !self.online.showing { self.tiles = None; }
            self.style = style;
            sheets::keep(style);
        }
    }

    /// The scale and whose map this is, just above the tray.
    fn draw_foot(&self, cv: &mut Canvas, cam: &Camera, tones: &Tones) {
        if self.ground.is_empty() && !self.online.showing {
            return;
        }
        let edge = self.tray_top() - 10.0;
        let fine = fp::t().fine;
        let lengths = [20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 20_000.0, 50_000.0];
        if let Some(len) = lengths.into_iter().find(|m| m * cam.z >= 44.0) {
            cv.fill(fp::bounds(layout::MARGIN, edge - 2.0, (len * cam.z) as f32, 2.0), tones.ink_1);
            let label = if len < 1000.0 { format!("{len:.0} m") } else { format!("{} km", len / 1000.0) };
            draw::print_from(cv, &self.fonts, fine, &label, layout::MARGIN, edge - 7.0, tones.ink_1, false);
        }
        if self.online.showing {
            let credit = draw::stamp(&self.fonts, fine, "© OpenMapTiles · © OpenStreetMap (ODbL)");
            credit.set(cv, WIDTH - layout::MARGIN - credit.width / 2., edge - credit.base,
                       0., tones.ink_1, Some(tones.land), 1.);
            return;
        }
        draw::print_from(cv, &self.fonts, fine, "© OpenStreetMap", WIDTH - layout::MARGIN, edge, tones.ink_3, true);
    }

    fn draw_tray(&self, cv: &mut Canvas, pressed: Option<Hold>) {
        let (f, b, t) = (&self.fonts, fp::b(), fp::t());
        let top = self.tray_top();
        let map = cv.clip();
        // the tray is a box, and what stands in it is in the roles of a box
        // (only its upper corners are round: it runs on under the foot of the map)
        fp::tile(cv, fp::bounds(0.0, top, WIDTH, TRAY + space::S40), b.key);
        let line = b.line_strong;
        cv.round_rect_alpha(fp::bounds((WIDTH - space::S32) / 2.0, top + (GRAB - space::S2) / 2.0, space::S32, space::S2), fp::SCALE, line, (line >> 24) as f32 / 255.0);
        let left = layout::MARGIN;
        let mut y = top + GRAB + space::S8;
        if let Some(site) = self.picked.map(|i| &self.sites[i]) {
            // its card: the name, what and how far, the caution, and the one key
            let place = &site.place;
            let inset = left + space::S4;
            let key = WIDTH - left - space::S4 - size::CONTROL_MD;
            f.label(cv, t.readout_sm, &f.fit(t.readout_sm, &place.label(), key - space::S12 - inset), inset, y, b.ink_1);
            let metres = self.away(site);
            let bearing = (site.x - self.you.0).atan2(site.y - self.you.1).to_degrees().rem_euclid(360.0);
            let facts = if self.manual { format!("{} · {} from map origin", place.kind_name(), far(metres)) }
                else { format!("{} · {} · {:.0}° from you", place.kind_name(), far(metres), bearing.round() % 360.0) };
            f.label(cv, t.label, &f.fit(t.label, &facts, key - space::S12 - inset), inset, y + t.readout_sm.line + space::S4, b.ink_2);
            let on = pressed == Some(Hold::Close);
            square_key(cv, (key, y, size::CONTROL_MD), "close", if on { fp::parts::sunk() } else { b.key_well }, b.ink_1, on);
            y += (t.readout_sm.line + space::S4 + t.label.line).max(size::CONTROL_MD) + space::S8;
            let lines = self.note_lines(place);
            if !lines.is_empty() {
                let style = parts::caption_style();
                let high = 2.0 * layout::PAD + lines.len() as f32 * style.line;
                fp::plate(cv, fp::bounds(left, y, parts::FULL, high), b.key_well);
                for (i, text) in lines.iter().enumerate() {
                    f.label(cv, style, text, left + layout::PAD_LG, y + layout::PAD + i as f32 * style.line, b.ink_2);
                }
                y += high + space::S8;
            }
            guide_key(cv, f, left, y, parts::FULL, fp::look().key, pressed == Some(Hold::Guide));
            return;
        }
        // search, the kinds of place, and what is near
        let field = size::CONTROL_MD;
        fp::plate(cv, fp::bounds(left, y, parts::FULL, field), b.key_well);
        let line_top = y + (field - t.label.line) / 2.0;
        if self.query.is_empty() {
            f.label(cv, t.label, if self.online.showing { "Loaded places or lat, lon" } else { "Search the map or enter lat, lon" }, left + space::S16, line_top, b.ink_4);
        } else {
            f.label(cv, t.label, &f.fit(t.label, &self.query, parts::FULL - space::S16 - field), left + space::S16, line_top, b.ink_1);
            fp::icon(cv, "close", left + parts::FULL - space::S4 - size::CONTROL_SM + (size::CONTROL_SM - size::ICON_XS) / 2.0, y + (field - size::ICON_XS) / 2.0, size::ICON_XS, b.ink_2);
        }
        if self.typing {
            let at = left + space::S16 + if self.query.is_empty() { 0.0 } else { f.width(t.label, &self.query).min(parts::FULL - space::S16 - field) };
            cv.fill(fp::bounds(at, line_top - 1.0, size::STROKE_MARK / 2.0 + 0.5, t.label.line + 2.0), b.accent);
        }
        y += field + space::S8;
        // one of five: a thumb in a trough, in the tones of the box they stand in
        fp::plate(cv, fp::bounds(left, y, parts::FULL, field), b.recess);
        let cell = (parts::FULL - 2.0 * space::S4) / LAYERS.len() as f32;
        fp::inner(cv, fp::bounds(left + space::S4 + self.layer as f32 * cell, y + space::S4, cell, field - 2.0 * space::S4), b.key);
        for (i, word) in ["All", "Help", "Water", "Supplies", "Food"].iter().enumerate() {
            let from = left + space::S4 + i as f32 * cell;
            f.label_mid(cv, t.label, word, from, from + cell, y + (field - t.label.line) / 2.0, if i == self.layer { b.ink_1 } else { b.ink_2 });
        }
        // A collapsed tray never shows the sorted search results.
        let (start, bottom, _) = self.list_window(0);
        if start >= bottom { return; }
        let results = self.results();
        let (list_top, foot, _) = self.list_window(results.len());
        let window = Rect::new(map.x0, fp::px(list_top), map.x1, fp::px(foot)).intersect(map);
        cv.set_clip(window);
        if results.is_empty() && !self.query.trim().is_empty() {
            // a search that found nothing offers to ask: the bar that hands it to the agent, set
            // into the tray (key-well, its key key)
            parts::offer(cv, f, left, list_top, parts::FULL, "Ask the agent", self.query.trim(), self.offer.frame(), true, pressed == Some(Hold::Offer));
        } else if results.is_empty() {
            f.label(cv, t.label, "Nothing found", left + layout::PAD, list_top + space::S16, b.ink_1);
        }
        let (row, caption) = (self.row(), parts::caption_style());
        for (i, &index) in results.iter().enumerate() {
            let y = list_top + i as f32 * (row + layout::SEAM) - self.scroll.offset();
            if y + row < list_top || y > foot {
                continue;
            }
            let site = &self.sites[index];
            let held = pressed == Some(Hold::List(Some(i)));
            fp::plate(cv, fp::bounds(left, y, parts::FULL, row), if held { fp::parts::sunk() } else { b.key_well });
            // the marker of the map in the tone of the list (round 18: dark discs in a light
            // list were too heavy): round, in `key-well` as the row is, the figure in ink
            let disc = left + layout::PAD_LG - space::S4;
            draw::disc(cv, disc + MARKER / 2.0, y + row / 2.0, MARKER / 2.0, b.key_well, 1.0);
            draw::figure(cv, site.place.figure(), disc + MARKER / 2.0, y + row / 2.0, PITCH, b.ink_1, 1.0);
            let text = disc + MARKER + space::S12;
            let away = far(self.away(site));
            let right = left + parts::FULL - layout::PAD_LG;
            let room = right - f.width(t.label, &away) - space::S12 - text;
            let block = t.label.line + caption.line;
            let first = y + (row - block) / 2.0;
            f.label(cv, t.label, &f.fit(t.label, &site.place.label(), room), text, first, b.ink_1);
            f.label(cv, caption, &f.fit(caption, &site.place.kind_name(), room), text, first + t.label.line, b.ink_2);
            f.label_end(cv, t.label, &away, right, y + (row - t.label.line) / 2.0, b.ink_2);
        }
        cv.set_clip(map);
    }

    // ---------------------------------------------------------------- touch

    fn key(&mut self, key: Key) -> bool {
        if key == Key::Go {
            if let Some(p) = coordinates(&self.query) { self.browse(p); }
            self.typing = false;
            return true;
        }
        let changed = self.keys.press(key, &mut self.query, 80);
        if changed {
            self.scroll.set(0.0);
        }
        changed
    }

    /// A key of a keyboard that is plugged in, or of the host.
    pub fn typed(&mut self, key: Key) -> bool {
        self.typing && self.key(key)
    }

    pub fn down(&mut self, x: f32, y: f32, now: Instant) {
        // Interrupt optional work before processing a new gesture.
        if let Some(cache) = &mut self.tiles { cache.motion(true); }
        let top = self.tray_top();
        let mut from = 0.0;
        let mut caught = false;
        // while the list is open a touch on it is for a row; anywhere else it closes the list
        // without choosing and goes on to what it touches, as fp-menu's pointerdown outside does
        // (on the pen: closed and opened again)
        let way = if self.styles_open { Self::way_at(x, y) } else { None };
        if way.is_none() {
            self.show_list(false, now);
        }
        let hold = if let Some(row) = way {
            Hold::Ways(row)
        } else if self.typing && y * fp::SCALE >= keyboard::TOP as f32 {
            let context = self.query.clone();
            for key in self.keys.touch(device::TOUCH_DOWN, (x * fp::SCALE) as i32, (y * fp::SCALE) as i32, &context) {
                self.key(key);
            }
            Hold::Keys
        } else if inside(x, y, KEY.0, KEY.1, KEY.2, KEY.2) {
            Hold::Locate
        } else if inside(x, y, PEN.0, PEN.1, PEN.2, PEN.2) {
            Hold::Pen
        } else if y >= BOTTOM || self.origin.is_none() && y < top {
            Hold::Nothing
        } else if y < top {
            // Catch a coasting pan immediately. A tap can extend a zoom,
            // so wait for an actual drag before taking over its camera.
            if self.glide.is_none() {
                let cam = self.camera();
                self.look_at(cam.x, cam.y, cam.z);
            }
            Hold::Map
        } else if y < top + GRAB + space::S8 {
            from = self.tray.value;
            self.tray.set(from);
            Hold::Grab
        } else if let Some(site) = self.picked {
            let head = top + GRAB + space::S8;
            let key = WIDTH - layout::MARGIN - space::S4 - size::CONTROL_MD;
            let guide = top + self.card_height(&self.sites[site].place) - space::S12 - fp::look().key;
            if inside(x, y, key, head, size::CONTROL_MD, size::CONTROL_MD) {
                Hold::Close
            } else if inside(x, y, layout::MARGIN, guide, parts::FULL, fp::look().key) {
                Hold::Guide
            } else {
                Hold::Nothing
            }
        } else {
            let field = size::CONTROL_MD;
            let search = top + GRAB + space::S8;
            let layers = search + field + space::S8;
            let results = self.results();
            let (list_top, foot, _) = self.list_window(results.len());
            if inside(x, y, layout::MARGIN, search, parts::FULL, field) {
                Hold::Search
            } else if inside(x, y, layout::MARGIN, layers, parts::FULL, field) {
                Hold::Layers
            } else if y >= list_top && y < foot && results.is_empty() && !self.query.trim().is_empty() {
                if parts::offer_hit(x, y, layout::MARGIN, list_top, parts::FULL) { Hold::Offer } else { Hold::Nothing }
            } else if y >= list_top && y < foot {
                // a list still moving is caught where it is: that touch presses nothing
                let (_, _, most) = self.list_window(results.len());
                self.scroll.resize(foot - list_top, most);
                caught = self.scroll.down(y, fp::scroll::stamp(0, now), now);
                from = self.scroll.offset();
                let pitch = self.row() + layout::SEAM;
                let at = y - list_top + from;
                let row = (at / pitch) as usize;
                Hold::List((!caught && at >= 0.0 && at - row as f32 * pitch < self.row() && row < results.len() && x >= layout::MARGIN && x < WIDTH - layout::MARGIN).then_some(row))
            } else {
                Hold::Nothing
            }
        };
        // the square keys (where you are, the pen, the card's close) and Guide me there (strong)
        // are felt as they go down (fp-button)
        if let Some(feel) = key_feel(hold) {
            fp::feel::haptic(feel);
        }
        self.touch = Some(Touch { hold, start: (x, y), last: (x, y), way: 0.0, slid: caught, from, ox: 0.0, trail: Trail::default() });
    }

    pub fn moved(&mut self, x: f32, y: f32, now: Instant) {
        let Some(mut touch) = self.touch.take() else { return };
        let (mut dx, mut dy) = (x - touch.last.0, y - touch.last.1);
        touch.last = (x, y);
        touch.way += dx.abs() + dy.abs();
        let off = (x - touch.start.0).hypot(y - touch.start.1);
        // A tap belongs to the floating control, but a drag belongs to
        // the map beneath it.
        if self.origin.is_some() && off > gesture::SLOP && off >= 6.0
            && matches!(touch.hold, Hold::Locate | Hold::Pen)
        {
            let cam = self.camera();
            self.look_at(cam.x, cam.y, cam.z);
            touch.hold = Hold::Map;
            dx = x - touch.start.0;
            dy = y - touch.start.1;
        }
        match touch.hold {
            Hold::Map => {
                if touch.way >= 4.0 && (self.glide.is_none() || touch.way >= 6.0) {
                    // the ground follows the finger, one to one
                    let cam = self.camera();
                    if self.glide.is_some() {
                        self.look_at(cam.x, cam.y, cam.z);
                        dx = x - touch.start.0;
                        dy = y - touch.start.1;
                    }
                    if touch.way >= 6.0 { self.last_tap = None; }
                    self.vx.set((cam.x - f64::from(dx) / cam.z) as f32);
                    self.vy.set((cam.y + f64::from(dy) / cam.z) as f32);
                    self.panned = true;
                    touch.trail.push(now, x, y);
                }
            }
            Hold::Grab => {
                if !touch.slid && (y - touch.start.1).abs() > 4.0 {
                    touch.slid = true;
                    touch.ox = (y - touch.start.1).signum() * 4.0;
                }
                if touch.slid {
                    self.tray.set((touch.from - (y - touch.start.1 - touch.ox)).clamp(40.0, TRAY + 12.0));
                    touch.trail.push(now, x, y);
                }
            }
            Hold::List(row) => {
                touch.slid |= (y - touch.start.1).abs() > gesture::SLOP;
                let t_us = fp::scroll::stamp(0, now);
                if touch.slid {
                    // one to one with the finger, and it gives past its ends
                    self.scroll.moved(y, t_us);
                    touch.hold = Hold::List(None);
                } else {
                    self.scroll.sample(y, t_us);
                    touch.hold = Hold::List(row);
                }
            }
            Hold::Keys => {
                let context = self.query.clone();
                for key in self.keys.touch(device::TOUCH_MOVE, (x * fp::SCALE) as i32, (y * fp::SCALE) as i32, &context) {
                    self.key(key);
                }
            }
            Hold::Ways(row) => {
                // a row is let go once the finger has left it; the list stays
                if Self::way_at(x, y) != Some(row) {
                    touch.hold = Hold::Nothing;
                }
            }
            Hold::Locate | Hold::Pen | Hold::Search | Hold::Layers | Hold::Close | Hold::Guide | Hold::Offer => {
                // a press is let go once the finger has left the part
                if off > fp::tokens::press::CANCEL_DISTANCE + size::CONTROL_MD / 2.0 {
                    touch.hold = Hold::Nothing;
                }
            }
            Hold::Nothing => {}
        }
        self.touch = Some(touch);
    }

    pub fn up(&mut self, x: f32, y: f32, now: Instant) {
        let Some(touch) = self.touch.take() else { return };
        match touch.hold {
            Hold::Map => self.lift(&touch, x, y, now),
            Hold::Pen => {
                self.show_list(true, now);
                self.typing = false;
            }
            Hold::Ways(row) => {
                // how the map is drawn, chosen (maps.js: a commit)
                fp::feel::haptic("commit");
                self.draw_as(row);
                self.show_list(false, now);
            }
            Hold::Locate => {
                if self.manual {
                    self.forget();
                    self.poll();
                    return;
                }
                if self.fix.is_none() { return; }
                fp::feel::haptic("tick");
                // back to where you are, at the first scale
                self.fly(self.you.0, self.you.1, camera::FIRST);
                self.panned = false;
                self.last_tap = None;
            }
            Hold::Grab => {
                if !touch.slid {
                    if self.picked.is_none() {
                        let to = if self.tray.target == PEEK { TRAY } else { PEEK };
                        self.typing &= to == TRAY;
                        self.settle(to, 0.0);
                    }
                    return;
                }
                let speed = touch.trail.speed(now).map_or(0.0, |v| v.1);
                let rest = self.tray.value - project(speed, gesture::DECELERATION_FAST);
                let stops = self.stops();
                if self.picked.is_some() && rest < stops[0] * 0.55 {
                    return self.pick(None, false);
                }
                let to = stops.iter().copied().min_by(|a, b| (a - rest).abs().total_cmp(&(b - rest).abs())).unwrap_or(PEEK);
                self.typing &= to == TRAY;
                // let go: at the hand's speed whichever way it went (spring::Glide::release)
                let opening = to >= self.tray.value;
                self.tray.release(to, opening, -speed, Instant::now());
            }
            Hold::Search => {
                if !self.query.is_empty() && parts::search_clear_hit(x, layout::MARGIN, parts::FULL) {
                    self.query.clear();
                    self.scroll.set(0.0);
                }
                self.typing = true;
                self.settle(TRAY, 0.0);
            }
            Hold::Layers => {
                let layer = parts::segment_at(x, layout::MARGIN, parts::FULL, LAYERS.len());
                // a new choice of the segmented control
                if layer != self.layer {
                    fp::feel::haptic("tick");
                }
                self.layer = layer;
                self.scroll.set(0.0);
                self.show();
                if self.picked.is_some_and(|site| !self.shown.contains(&site)) {
                    self.pick(None, false);
                }
            }
            Hold::List(row) => {
                // let go: the list runs on by its momentum, or comes back from past an end
                self.scroll.up(fp::scroll::stamp(0, now), now);
                if let Some(site) = row.filter(|_| !touch.slid).and_then(|row| self.results().get(row).copied()) {
                    self.query.clear();
                    self.scroll.set(0.0);
                    self.pick(Some(site), true);
                }
            }
            Hold::Close => self.pick(None, false),
            Hold::Offer => {
                // handing words to the agent
                fp::feel::haptic("press");
                let _ = fp::ask_agent(&format!("Where is {}?", self.query.trim()));
            }
            Hold::Guide => {
                if let Some(site) = self.picked {
                    let _ = super::destination::open(&self.sites[site].place);
                }
            }
            Hold::Keys => {
                let context = self.query.clone();
                for key in self.keys.touch(device::TOUCH_UP, (x * fp::SCALE) as i32, (y * fp::SCALE) as i32, &context) {
                    self.key(key);
                }
            }
            Hold::Nothing => {}
        }
    }

    /// A finger leaves the map: a tap chooses the point under it, opens a disc by coming
    /// closer to it, or, the second within 320 ms, comes closer by two; a drag coasts.
    fn lift(&mut self, touch: &Touch, x: f32, y: f32, now: Instant) {
        self.typing = false;
        if touch.way < 6.0 {
            let double = self.last_tap.take().is_some_and(|last| now.saturating_duration_since(last).as_millis() < 320);
            // Markers moving under the finger must not steal a follow-up pair.
            if self.glide.is_some() {
                if double { self.zoom_at(x, y, 2.0); } else { self.last_tap = Some(now); }
                return;
            }
            let (mut best, mut nearest, mut many) = (None, 26.0f32, None);
            for seen in &self.seen {
                if seen.members.len() > 1 {
                    if (seen.x - x).hypot(seen.y - y) < seen.radius + 8.0 {
                        many = Some((seen.x, seen.y));
                    }
                    continue;
                }
                let (site, px, py) = seen.members[0];
                let lifted = if self.picked == Some(site) { (px - x).hypot(py - 30.0 - y) } else { 99.0 };
                let d = (px - x).hypot(py - y).min(lifted);
                if d < nearest {
                    (nearest, best) = (d, Some(site));
                }
            }
            if let Some(site) = best {
                // a point chosen (maps.js: a tick)
                fp::feel::haptic("tick");
                self.pick(Some(site), false);
                self.last_tap = None;
                return;
            }
            if let Some((gx, gy)) = many {
                fp::feel::haptic("tick");
                self.zoom_at(gx, gy, 2.4);
            } else if double {
                self.zoom_at(x, y, 2.0);
            } else {
                if self.picked.is_some() { self.pick(None, false); }
                self.last_tap = Some(now);
            }
            return;
        }
        if let Some((sx, sy)) = touch.trail.speed(now) {
            // let go, it runs on and settles
            let cam = self.camera();
            self.set_fineness();
            let (sx, sy) = (f64::from(sx), f64::from(sy));
            let fast = gesture::DECELERATION_FAST;
            self.vx.thrown((cam.x - f64::from(project(sx as f32, fast)) / cam.z) as f32, (-sx / cam.z) as f32, &named::SETTLE);
            self.vy.thrown((cam.y + f64::from(project(sy as f32, fast)) / cam.z) as f32, (sy / cam.z) as f32, &named::SETTLE);
        }
    }

    /// Leave the foreground and cancel the current view.
    pub fn leave(&mut self) {
        self.touch = None;
        self.styles_open = false;
        self.list_scale.set(LIST_FROM);
        self.list_fade = None;
        self.list_shown = 0.0;
        self.last_tap = None;
        self.location = Location::Acquiring;
        self.forget();
    }

    /// The application comes to the front: the look may have changed.
    pub fn arrive(&mut self) {
        fp::refresh();
        self.tiles = None;
        self.style = sheets::chosen();
        self.frame = None;
    }
}

/// The one key of a card, a module high: "Guide me there", which hands the place to the Compass.
fn guide_key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, pressed: bool) {
    let (fill, ink) = parts::key_tones(parts::Tone::Strong, pressed);
    let travel = if pressed { fp::tokens::press::TRAVEL } else { 0.0 };
    if let Some(fill) = fill {
        fp::plate(cv, fp::bounds(x + travel, y + travel, w - 2.0 * travel, h - 2.0 * travel), fill);
    }
    // a key one module high carries the large icon (32) and its word in the key's own style;
    // pressed, both shrink with the plate round its middle (parts::key; the owner, 3 December)
    let k = if pressed { (h - 2.0 * travel) / h } else { 1.0 };
    let base = fp::look().key_text();
    let style = fp::Style { size: base.size * k, line: base.line * k, ..base };
    let (side, gap, word) = (size::ICON_LG * k, space::S8 * k, "Guide me there");
    let left = x + (w - side - gap - f.width(style, word)) / 2.0;
    fp::icon(cv, "arrow-up-right", left, y + (h - side) / 2.0, side, ink);
    f.label(cv, style, word, left + side + gap, y + (h - style.line) / 2.0, ink);
}

/// A square key with its icon (fp-button shape="square"): pressed it travels 2 px per edge and
/// its icon shrinks with it round the same middle (parts::key; the owner, 3 December).
fn square_key(cv: &mut Canvas, (x, y, side): (f32, f32, f32), glyph: &str, fill: u32, ink: u32, pressed: bool) {
    let travel = if pressed { fp::tokens::press::TRAVEL } else { 0.0 };
    fp::plate(cv, fp::bounds(x + travel, y + travel, side - 2.0 * travel, side - 2.0 * travel), fill);
    let icon = size::ICON_SM * (side - 2.0 * travel) / side;
    fp::icon(cv, glyph, x + (side - icon) / 2.0, y + (side - icon) / 2.0, icon, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recenter_supersedes_zoom_and_a_drag_cancels_the_destination() {
        let mut maps = town();
        maps.look_at(300., 200., 1.);
        maps.zoom_at(90.,260.,2.);
        maps.fly(0.,0.,camera::FIRST);
        let target = maps.destination().unwrap();
        assert_eq!((target.x, target.y), (0.,0.));
        assert!((target.z - camera::FIRST).abs() < 1e-6);
        let now = Instant::now();
        maps.down(140.,200.,now);
        maps.moved(160.,200.,now);
        assert!(maps.destination().is_none());
    }

    #[test]
    fn consecutive_double_taps_extend_zoom_until_a_drag_takes_over() {
        let mut maps = town();
        maps.look_at(0., 0., 0.25);
        let start = Instant::now();
        let (x, y) = (90., 260.);
        let tap = |maps: &mut Maps, ms| {
            let at = start + Duration::from_millis(ms);
            maps.down(x, y, at);
            maps.up(x, y, at);
        };
        tap(&mut maps, 0);
        tap(&mut maps, 60);
        let first = maps.glide.unwrap();
        assert_eq!(first.l1, -1.);
        maps.advance(start + Duration::from_millis(100));
        let before = maps.camera();
        maps.down(x, y, start + Duration::from_millis(110));
        maps.advance(start + Duration::from_millis(130));
        assert!(maps.camera().z > before.z);
        maps.up(x, y, start + Duration::from_millis(140));
        assert_eq!(maps.glide.unwrap().l1, first.l1);
        let speed = f64::from(maps.gl.motion.velocity) * (first.l1 - first.l0);
        let middle = maps.camera();
        tap(&mut maps, 200);
        let next = maps.glide.unwrap();
        assert_eq!(next.l1, 0.);
        assert_eq!(maps.camera(), middle);
        assert!(speed > 0. && (f64::from(maps.gl.motion.velocity) * (next.l1 - next.l0) - speed).abs() < 1e-5);
        let at = start + Duration::from_millis(220);
        maps.down(x, y, at);
        maps.moved(x + 12., y, at);
        assert!(maps.glide.is_none() && maps.camera().x < middle.x);
        assert!(maps.last_tap.is_none());
    }

    #[test]
    fn coming_closer_is_one_straight_movement_and_the_ground_under_the_finger_stays() {
        let cam = Camera { x: 1200.0, y: -300.0, z: 0.5 };
        let (px, py) = (90.0, 260.0);
        let under = cam.ground(px, py);
        let g = Closer::about(&cam, px, py, 0.5 * 2.4);
        let mut last = f64::MIN;
        for k in 0..=20 {
            let (x, y, l) = g.at(f64::from(k) / 20.0);
            let at = Camera { x, y, z: 2f64.powf(l) };
            let (gx, gy) = at.ground(px, py);
            assert!((gx - under.0).abs() < 1e-6 && (gy - under.1).abs() < 1e-6, "{k}");
            // the height runs straight in octaves, one way
            assert!(l >= last);
            last = l;
        }
        assert!((last - (0.5f64 * 2.4).log2()).abs() < 1e-9);
    }
    use std::time::Duration;

    /// Where the reference's "you" stands: the middle of Lastbook's Berlin set (os/earth.js, round 23).
    const HOME: Point = Point { lat: 52.52, lon: 13.405 };

    /// Maps over the bundled map set, standing at the reference's home, with no handset under it.
    fn town() -> Maps {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/maps/berlin.vmap");
        let places = Atlas::open(Path::new(path)).unwrap().places(HOME, REGION).unwrap();
        let mut maps = Maps::with(Vec::new());
        maps.place(places, HOME);
        maps.fix = Some(HOME);
        maps
    }

    fn groups(maps: &Maps) -> Vec<Vec<String>> {
        maps.gathering.groups().iter().map(|g| g.members.iter().map(|&m| maps.sites[maps.shown[m]].id.clone()).collect()).collect()
    }

    #[test]
    fn drag_and_coast_predict_the_same_viewport_direction() {
        let mut maps = town();
        let start = Instant::now();
        let end = start + Duration::from_millis(32);
        assert!(maps.pan_velocity(start, maps.camera()).is_none());
        maps.down(240., 300., start);
        maps.moved(225., 308., start + Duration::from_millis(16));
        maps.moved(210., 316., end);
        let drag = maps.pan_velocity(end, maps.camera()).unwrap();
        assert!(drag.0 > 0. && drag.1 < 0.);
        maps.up(210., 316., end);
        let coast = maps.pan_velocity(end, maps.camera()).unwrap();
        assert!((drag.0 - coast.0).abs() < 1. && (drag.1 - coast.1).abs() < 1.);
        maps.zoom_at(210., 316., 2.);
        assert!(maps.pan_velocity(end, maps.camera()).is_none());
    }

    #[test]
    fn leaving_discards_an_in_flight_location_reply() {
        use std::sync::mpsc;
        let mut maps = Maps::with(vec![]);
        let (start, started) = mpsc::channel();
        let (finish, gate) = mpsc::channel();
        maps.reader = location::Reader::start(move || {
            start.send(()).unwrap();
            gate.recv().unwrap();
            Location::TestFix(HOME)
        });
        assert!(!maps.poll());
        started.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(maps.wake().is_some());
        maps.leave();
        finish.send(()).unwrap();
        assert!(!maps.tick());
        assert!(maps.reader.is_none() && maps.fix.is_none() && maps.origin.is_none());
    }

    #[test]
    fn manual_browse_never_creates_a_fix_and_ends_on_leave() {
        let mut maps = Maps::with(vec![]);
        maps.location = Location::Denied;
        maps.browse(super::super::online::DAM);
        assert!(maps.manual && maps.fix.is_none());
        maps.query = "52.37, 4.89".into();
        maps.street_fade.opacity("Damrak", Instant::now(), true);
        maps.online.showing = true;
        maps.leave();
        assert!(!maps.online.showing && !maps.street_fade.animating);
        assert!(maps.origin.is_none() && maps.query.is_empty());
    }

    #[test]
    fn acquiring_between_fixes_preserves_the_drag_but_revocation_clears_the_map() {
        let mut maps = town();
        maps.location = Location::TestFix(HOME);
        maps.online.showing = true;
        let now = Instant::now();
        maps.down(200., 300., now);
        maps.moved(120., 300., now);
        let x = maps.camera().x;
        assert!(maps.update_location(Location::Acquiring));
        assert!(maps.fix.is_none() && maps.online.showing && maps.dragging_map());
        assert_eq!(maps.origin, Some(HOME));
        assert!(maps.update_location(Location::TestFix(HOME)));
        assert_eq!(maps.camera().x, x);
        maps.update_location(Location::Acquiring);
        maps.update_location(Location::Denied);
        assert!(maps.origin.is_none() && maps.sites.is_empty());
    }

    #[test]
    fn dragging_from_a_floating_control_moves_the_map_before_release() {
        let start = Instant::now();
        for (x, y) in [(KEY.0 + 16., KEY.1 + 16.), (PEN.0 + 16., PEN.1 + 16.)] {
            let mut maps = town();
            let cam = maps.camera();
            maps.down(x, y, start);
            maps.moved(x, y + 2., start + Duration::from_millis(8));
            assert!(!maps.dragging_map());
            maps.moved(x, y + 80., start + Duration::from_millis(32));
            assert!(maps.dragging_map());
            assert!(((maps.camera().y - cam.y) * cam.z - 80.).abs() < 0.01);
            maps.up(x, y + 80., start + Duration::from_millis(100));
            assert!(!maps.styles_open && maps.panned);
        }
    }

    fn snapshot(places: Vec<Place>) -> Vec<Site> {
        places.into_iter().map(|p| Site::new(p, HOME)).collect()
    }

    fn cluster_fixture() -> Maps {
        let mut maps = town();
        // These tests supply their own snapshots. An empty local catalog
        // would start a worker whose reply could replace the test pins.
        maps.loaded = Some((0., 0., REGION));
        maps
    }

    #[test]
    fn new_cluster_starts_at_the_edge_and_survives_a_slow_frame() {
        let mut maps = cluster_fixture();
        let mut a = maps.sites[maps.shown[0]].place.clone();
        a.point = HOME;
        let mut b = a.clone();
        b.point.lon += 0.0003;
        let now = Instant::now();
        maps.place(vec![], HOME);
        maps.advance(now);
        maps.online.showing = true;
        maps.refresh_pins(snapshot(vec![a.clone(), b.clone()]), HOME);
        let z = maps.camera().z;
        maps.vx.set((-230. / z) as f32);
        maps.advance(now + Duration::from_millis(300));
        maps.advance(now + Duration::from_millis(500));
        assert_eq!(maps.glides[&0].label.opacity(), 0.);
        maps.vx.set(0.);
        assert!(maps.advance(now + Duration::from_millis(800)));
        let first = maps.glides[&0].label.opacity();
        assert!(first <= 0.125);
        maps.refresh_pins(snapshot(vec![b, a]), HOME);
        maps.advance(now + Duration::from_millis(1100));
        let next = maps.glides[&0].label.opacity();
        assert!(next > first && next <= first + 0.125);
    }

    #[test]
    fn streamed_cluster_survives_reordering_and_moves_with_its_hit_area() {
        let mut maps = cluster_fixture();
        let mut a = maps.sites[maps.shown[0]].place.clone();
        a.point = HOME;
        let mut b = a.clone();
        b.point.lon += 0.0003;
        let mut c = a.clone();
        c.point.lon += 0.001;
        let now = Instant::now();
        maps.place(vec![a.clone(), b.clone()], HOME);
        maps.advance(now);
        let x = maps.seen[0].x;
        maps.online.showing = true;
        maps.refresh_pins(snapshot(vec![c.clone(), b.clone(), a.clone()]), HOME);
        maps.advance(now + Duration::from_millis(32));
        let target = maps.camera().to_px(maps.gathering.groups()[0].x, 0.).0;
        assert!(x < maps.seen[0].x && maps.seen[0].x < target);
        let label = maps.glides[&0].label;
        assert_eq!((label.from, label.to), (Some(2), 3));
        maps.refresh_pins(snapshot(vec![a, b, c]), HOME);
        maps.advance(now + Duration::from_millis(64));
        assert!(maps.glides[&0].label.weight > label.weight);
    }

    #[test]
    fn moving_the_map_never_changes_a_disc() {
        let mut maps = town();
        let start = Instant::now();
        maps.advance(start);
        let before = groups(&maps);
        assert!(before.iter().any(|g| g.len() > 1) && before.iter().any(|g| g.len() == 1));
        // the camera is carried all over the town, frame after frame, at one height
        for i in 1..200u32 {
            let turn = f64::from(i) * 0.37;
            maps.look_at(2500.0 * turn.cos(), 1800.0 * (turn * 1.7).sin(), camera::FIRST);
            let moving = maps.advance(start + Duration::from_millis(16) * i);
            assert!(!moving, "nothing glides while the map is only moved");
            assert_eq!(groups(&maps), before);
        }
        assert_eq!(maps.gathering.worked, 1, "worked out once for the step, not per frame");
        // a finger does the same: down, a long way across, up
        maps.look_at(0.0, 0.0, camera::FIRST);
        maps.down(180.0, 300.0, start);
        for i in 0..40 {
            maps.moved(180.0 + 4.0 * i as f32, 300.0 + 3.0 * i as f32, start + Duration::from_millis(8 * i));
        }
        maps.up(336.0, 417.0, start + Duration::from_secs(1));
        assert!(maps.camera().x < -500.0, "the ground followed the finger");
        maps.advance(start + Duration::from_secs(5));
        assert_eq!(groups(&maps), before);
        assert_eq!(maps.gathering.worked, 1);
    }

    #[test]
    fn coming_closer_changes_the_discs_at_a_step_and_then_they_glide() {
        let mut maps = town();
        let start = Instant::now();
        maps.advance(start);
        let before = groups(&maps);
        // within the step, and resting on its edge (0.25), nothing changes
        for (i, z) in [0.2499, 0.2501, 0.2499, 0.26, 0.245, 0.2501].into_iter().enumerate() {
            maps.look_at(0.0, 0.0, z);
            assert!(!maps.advance(start + Duration::from_millis(16 * (i as u64 + 1))));
            assert_eq!(groups(&maps), before);
        }
        assert_eq!(maps.gathering.worked, 1);
        // clearly past it the groups are worked out once more, and every place that changes glides
        maps.look_at(0.0, 0.0, 0.34);
        let mut at = start + Duration::from_secs(1);
        assert!(maps.advance(at), "places are on their way");
        assert_eq!((maps.gathering.worked, maps.gathering.level()), (2, Some(-4)));
        let after = groups(&maps);
        assert!(after.len() > before.len(), "discs came apart");
        at += Duration::from_millis(16);
        maps.advance(at);
        assert!(maps.glides.values().any(|g| g.gone > 0.0 && g.gone < 1.0), "a place between its disc and its own marker");
        let mut frames = 0;
        loop {
            at += Duration::from_millis(16);
            if !maps.advance(at) {
                break;
            }
            frames += 1;
            assert!(frames < 120, "the glide comes to rest");
        }
        assert!(maps.glides.values().all(|g| g.gone == 0.0 || g.gone == 1.0));
        assert_eq!((maps.gathering.worked, groups(&maps)), (2, after));
    }

    #[test]
    fn the_chosen_place_stands_alone_and_the_tray_becomes_its_card() {
        let mut maps = town();
        let start = Instant::now();
        maps.advance(start);
        // a place that stands in a disc now
        let group = maps.gathering.groups().iter().find(|g| g.many()).unwrap().members.clone();
        let site = maps.shown[group[0]];
        maps.pick(Some(site), true);
        let mut at = start;
        for _ in 0..400 {
            at += Duration::from_millis(16);
            if !maps.advance(at) {
                break;
            }
        }
        let own: Vec<_> = maps.gathering.groups().iter().filter(|g| g.own).collect();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].members.iter().map(|&m| maps.shown[m]).collect::<Vec<_>>(), vec![site]);
        // the map went to it, at 0.8 px a metre, and it stands in the middle of what the card leaves free
        let card = maps.card_height(&maps.sites[site].place);
        assert_eq!(maps.tray.value, card);
        let cam = maps.camera();
        assert!((cam.z - 0.8).abs() < 1e-3);
        let (px, py) = cam.to_px(maps.sites[site].x, maps.sites[site].y);
        assert!((px - WIDTH / 2.0).abs() < 0.5 && (py - (TOP + (HEIGHT - card) / 2.0)).abs() < 0.5, "{px},{py}");
        // let go, the tray is search and kinds again: it falls on the closing glide, from rest,
        // and never below its place
        let before = Instant::now();
        maps.pick(None, false);
        let t0 = Instant::now();
        assert_eq!(maps.tray.target, PEEK);
        let way = card - PEEK;
        assert!(maps.tray.advance(before + Duration::from_millis(16)) > card - 0.1 * way);
        assert!(maps.tray.advance(t0 + Duration::from_secs_f32(fp::spring::GLIDE_CLOSE)) <= PEEK + 0.1 * way);
        let (mut least, mut last) = (f32::MAX, card);
        for ms in (0..1000).step_by(8) {
            let v = maps.tray.advance(t0 + Duration::from_millis(ms));
            // (at its very start a rounding may put it a hundred thousandth of a point back)
            assert!(v <= last + 1e-3, "{v} after {last}");
            least = least.min(v);
            last = v;
        }
        assert!(least >= PEEK && !maps.tray.moving());
    }

    #[test]
    fn the_tray_pulled_up_rises_on_the_opening_glide_and_a_throw_carries_it_further() {
        let open = fp::spring::GLIDE_OPEN;
        let mut maps = town();
        // from rest: under a tenth of the way at the first frame, nine tenths after one
        // response, at rest within two, never past its place
        let before = Instant::now();
        maps.settle(TRAY, 0.0);
        let t0 = Instant::now();
        let way = TRAY - PEEK;
        assert_eq!(maps.tray.target, TRAY);
        assert!(maps.tray.advance(before + Duration::from_millis(16)) < PEEK + 0.1 * way);
        assert!(maps.tray.advance(t0 + Duration::from_secs_f32(open)) >= PEEK + 0.9 * way);
        let mut most: f32 = 0.0;
        for ms in (0..(2000.0 * open) as u64).step_by(8) {
            most = most.max(maps.tray.advance(t0 + Duration::from_millis(ms)));
        }
        assert!(most <= TRAY && maps.tray.value == TRAY && !maps.tray.moving());
        // thrown down: it goes on at the hand's speed, so it is further down 100 ms in than
        // one let go still, and it still never passes its place
        let mut still = glides::Glide::at(TRAY);
        still.to(PEEK, false, 0.0, Instant::now());
        let t1 = Instant::now();
        maps.settle(PEEK, -6000.0);
        let at = t1 + Duration::from_millis(100);
        assert!(maps.tray.advance(at) < still.advance(at), "{} {}", maps.tray.value, still.value);
        let mut least = f32::MAX;
        for ms in (0..1000).step_by(8) {
            least = least.min(maps.tray.advance(t1 + Duration::from_millis(ms)));
        }
        assert!(least >= PEEK && maps.tray.value == PEEK && !maps.tray.moving());
    }

    /// The list under the finger is the shared list physics: one to one with the slop taken
    /// out, and let go moving it slows from the first frame (a decay, never a spring aimed
    /// ahead that speeds it up after the finger has gone).
    #[test]
    fn the_list_follows_the_finger_and_a_throw_only_slows() {
        let mut maps = town();
        maps.settle(TRAY, 0.0);
        let t0 = Instant::now();
        maps.tray.advance(t0 + Duration::from_secs(2));
        let (top, foot, most) = maps.list_window(maps.results().len());
        assert!(most > 100.0, "{most}");
        let y0 = (top + foot) / 2.0;
        maps.down(200.0, y0, t0);
        let ms = |n: u64| t0 + Duration::from_millis(n);
        maps.moved(200.0, y0 - 6.0, ms(8));
        assert_eq!(maps.scroll.offset(), 0.0, "under the slop");
        maps.moved(200.0, y0 - 30.0, ms(16));
        let first = maps.scroll.offset();
        assert!(first > 0.0 && first < 30.0, "the slop is taken out: {first}");
        for (n, dy) in [50.0, 70.0, 90.0].into_iter().enumerate() {
            maps.moved(200.0, y0 - dy, ms(24 + 8 * n as u64));
        }
        let held = maps.scroll.offset();
        assert!((held - (first + 60.0)).abs() < 0.5, "one to one: {held} {first}");
        maps.up(200.0, y0 - 90.0, ms(48));
        assert!(maps.scroll.moving());
        // frame by frame, each step is no longer than the one before
        let (mut last, mut step) = (held, f32::MAX);
        for n in 1..30u64 {
            maps.scroll.step(ms(48 + 16 * n));
            let now = maps.scroll.offset();
            assert!(now - last <= step + 0.01, "it sped up at frame {n}: {} after {step}", now - last);
            step = now - last;
            last = now;
        }
        // and drawn past its top it gives like rubber, not a hard stop
        maps.scroll.set(0.0);
        maps.down(200.0, y0, ms(1000));
        maps.moved(200.0, y0 + 20.0, ms(1008));
        maps.moved(200.0, y0 + 120.0, ms(1016));
        let past = maps.scroll.offset();
        assert!(past < 0.0 && past > -100.0, "{past}");
    }

    #[test]
    fn the_card_is_as_high_as_it_needs() {
        let _look = crate::worn();
        fp::look::wear(fp::look::settings_from(&[]));
        let maps = town();
        let spring = Place { kind: "spring".into(), name: String::new(), point: HOME };
        // handoff/screens/maps-card.json: the tray stands 227 high (796 − 569)
        assert_eq!(maps.card_height(&spring), 227.0);
        let hall = Place { kind: "town hall".into(), name: "Rathaus".into(), point: HOME };
        assert_eq!(maps.card_height(&hall), 179.0, "no caution, no plate for it");
        assert_eq!(maps.stops(), vec![PEEK, TRAY]);
    }

    #[test]
    fn the_list_of_the_ways_opens_and_closes_on_the_glide_and_fades() {
        let mut maps = town();
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let pen = (PEN.0 + PEN.2 / 2.0, PEN.1 + PEN.2 / 2.0);
        maps.down(pen.0, pen.1, t0);
        maps.up(pen.0, pen.1, t0);
        // it begins small and unseen, and grows on the opening glide from rest: under a tenth
        // of the way at the first frame, nine tenths or more after one response
        assert!(maps.styles_open && maps.list_scale.value == LIST_FROM && maps.list_shown < 1e-6);
        let way = 1.0 - LIST_FROM;
        let open = (fp::spring::GLIDE_OPEN * 1000.0).ceil() as u64;
        let mut last = LIST_FROM;
        for n in (8..800).step_by(8) {
            maps.advance(ms(n));
            let s = maps.list_scale.value;
            assert!(s >= last && s <= 1.0, "{s} after {last}");
            if n == 16 {
                assert!(s < LIST_FROM + 0.1 * way, "{s}");
            }
            if (open..open + 8).contains(&n) {
                assert!(s >= LIST_FROM + 0.9 * way, "{s}");
            }
            last = s;
        }
        assert!(maps.list_scale.value == 1.0 && !maps.list_scale.moving() && maps.list_shown == 1.0 && maps.list_fade.is_none());
        // a touch beside it closes it: it shrinks on the closing glide, from rest, and fades over
        // the quick duration, and once faded it is gone
        maps.down(60.0, 400.0, ms(1000));
        maps.up(60.0, 400.0, ms(1000));
        assert!(!maps.styles_open && maps.list_scale.target == LIST_FROM);
        maps.advance(ms(1016));
        assert!(maps.list_scale.value > 1.0 - 0.1 * way && maps.list_scale.value < 1.0, "{}", maps.list_scale.value);
        maps.advance(ms(1070));
        assert!(maps.list_shown > 0.0 && maps.list_shown < 1.0 && maps.list_scale.value < 1.0);
        maps.advance(ms(1000 + fp::tokens::duration::QUICK as u64 + 8));
        assert!(maps.list_shown == 0.0 && !maps.list_scale.moving() && maps.list_fade.is_none());
    }

    #[test]
    fn the_list_on_its_way_is_the_list_made_smaller_about_its_corner() {
        let mut maps = town();
        let old = Fonts::load();
        let t0 = Instant::now();
        maps.down(PEN.0 + 10.0, PEN.1 + 10.0, t0);
        maps.up(PEN.0 + 10.0, PEN.1 + 10.0, t0);
        // at rest, open: the list as it stands
        maps.list_scale.set(1.0);
        maps.list_fade = None;
        maps.list_shown = 1.0;
        let mut open = Canvas::new(device::W, device::H);
        maps.draw(&mut open, &old);
        // fully clear at full size on its way: the same picture
        let mut same = Canvas::new(device::W, device::H);
        maps.list_shown = 0.9995;
        maps.draw(&mut same, &old);
        let ((x, y, w, h), (ox, oy)) = list_place();
        let frame = fp::bounds(x, y, w, h);
        let differ = (frame.y0..frame.y1).flat_map(|py| (frame.x0..frame.x1).map(move |px| (px, py))).filter(|&(px, py)| open.get(px, py) != same.get(px, py)).count();
        assert!(differ * 50 < (frame.width() * frame.height()) as usize, "{differ}");
        // smaller: the corner it grows from stays where it is, the far corner is the map
        maps.list_scale.set(LIST_FROM);
        maps.list_shown = 1.0 - 1e-2;
        let mut small = Canvas::new(device::W, device::H);
        maps.draw(&mut small, &old);
        let mut none = Canvas::new(device::W, device::H);
        maps.styles_open = false;
        maps.list_shown = 0.0;
        maps.draw(&mut none, &old);
        let (cx, cy) = ((ox * fp::SCALE) as i32, (oy * fp::SCALE) as i32);
        // just inside the corner it grows from (right edge, top): the list's tone
        let near = (cx - 30, cy + 30);
        assert!(small.get(near.0, near.1) | 0xff00_0000 != none.get(near.0, near.1) | 0xff00_0000);
        // the far corner (left, foot), inside the frame at full size: the map again
        let far = (frame.x0 + 6, frame.y1 - 6);
        assert_eq!(small.get(far.0, far.1) | 0xff00_0000, none.get(far.0, far.1) | 0xff00_0000);
    }

    #[test]
    fn the_pen_opens_the_five_ways_and_a_row_draws_the_map_so() {
        // handoff/screens/maps-styles.json: the list is 166 wide, five rows of 44, its right
        // edge on the pen's left, a seam under the point 6 below the pen
        let (x, y, w, h) = list_frame();
        assert_eq!((x, w, h), (PEN.0 - 166.0, 166.0, 220.0));
        assert_eq!(y, PEN.1 + PEN.2 + 6.0 + 4.0);
        assert_eq!(PEN.1, KEY.1 + KEY.2 + 2.0, "a tight seam under the first key");
        let _look = crate::worn();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/maps/berlin.vmap");
        let mut maps = Maps::with(vec![Atlas::open(Path::new(path)).unwrap()]);
        maps.stand(HOME);
        let mut cv = Canvas::new(device::W, device::H);
        maps.lay_ground(&mut cv, &maps.camera(), &Tones::now());
        assert!(maps.tiles.is_some() && maps.wake().is_some());
        let at = Instant::now();
        let tap = |maps: &mut Maps, px: f32, py: f32| {
            maps.down(px, py, at);
            maps.up(px, py, at);
        };
        let pen = (PEN.0 + PEN.2 / 2.0, PEN.1 + PEN.2 / 2.0);
        assert_eq!((maps.style, maps.styles_open), (0, false));
        fp::feel::record(true);
        maps.down(pen.0, pen.1, at);
        assert_eq!(fp::feel::take(), ["press"], "the pen is a square key: felt as it goes down");
        maps.up(pen.0, pen.1, at);
        assert!(maps.styles_open);
        // the fourth row: the sea chart; the list closes
        tap(&mut maps, x + w / 2.0, y + 3.5 * 44.0);
        assert_eq!(fp::feel::take(), ["commit"], "a way of drawing chosen");
        fp::feel::record(false);
        assert_eq!((maps.style, maps.styles_open), (3, false));
        assert!(maps.tiles.is_none() && maps.wake().is_none(), "discard the old sheet and its pending tiles");
        maps.lay_ground(&mut cv, &maps.camera(), &Tones::drawn(STYLES[maps.style].sheet.as_ref()));
        assert!(maps.tiles.is_some());
        // a touch beside the list closes it and chooses nothing, and goes on to what it
        // touches (fp-menu's pointerdown outside): here the map, which follows the finger
        tap(&mut maps, pen.0, pen.1);
        let cam = maps.camera();
        maps.down(60.0, 400.0, at);
        assert!(!maps.styles_open);
        maps.moved(90.0, 430.0, at);
        maps.moved(120.0, 460.0, at);
        maps.up(120.0, 460.0, at);
        assert_eq!((maps.style, maps.styles_open), (3, false));
        assert!(maps.camera() != cam, "the map was moved");
        // the pen while the list is open: closed and opened again, as the reference does
        tap(&mut maps, pen.0, pen.1);
        tap(&mut maps, pen.0, pen.1);
        assert!(maps.styles_open);
        // a finger that leaves its row chooses nothing, and the list stays
        tap(&mut maps, pen.0, pen.1);
        maps.down(x + 20.0, y + 10.0, at);
        maps.moved(x + 20.0, y + 60.0, at);
        maps.up(x + 20.0, y + 60.0, at);
        assert_eq!((maps.style, maps.styles_open), (3, true));
        tap(&mut maps, x + 20.0, y + 10.0);
        assert_eq!((maps.style, maps.styles_open), (0, false), "System, the map as it was");
        maps.lay_ground(&mut cv, &maps.camera(), &Tones::now());
        assert!(maps.tiles.is_some());
        maps.forget();
        assert!(maps.tiles.is_none() && maps.wake().is_none());
    }

    #[test]
    fn the_list_is_what_the_layer_holds_nearest_first() {
        let mut maps = town();
        // handoff/screens/maps-list.json
        let names: Vec<String> = maps.results().iter().take(6).map(|&i| maps.sites[i].place.label()).collect();
        assert_eq!(names, ["Shelter", "Lido Multishop", "Humboldt-Universität zu Berlin Universitätsbibliothek Zweigbibliothek Theologie", "dm", "REWE City", "Apotheke Hackesches Quartier"]);
        assert!(maps.results().len() <= RESULTS);
        assert!(maps.results().iter().all(|&i| maps.sites[i].place.layer() != PLACE), "places are not listed under All");
        // the water layer: its own points on the map, and the landmarks that always stay
        maps.layer = 2;
        maps.show();
        assert!(maps.results().iter().all(|&i| maps.sites[i].place.layer() == 1));
        // handoff/screens/maps-card.json: the nearest water is a tap, 390 m away
        assert_eq!(maps.sites[maps.results()[0]].place.label(), "Drinking water");
        // (the centre of Berlin has no castle and no station among its points: no landmark stays)
        assert!(maps.shown.iter().all(|&i| maps.sites[i].place.layer() == 1 || maps.sites[i].place.landmark()));
        // search looks in the name, the kind and the layer, whatever layer is shown
        maps.query = "apo".into();
        let found: Vec<String> = maps.results().iter().map(|&i| maps.sites[i].place.label()).collect();
        assert!(found.len() >= 2 && found.iter().all(|n| n.to_lowercase().contains("apo")), "{found:?}");
    }
}
