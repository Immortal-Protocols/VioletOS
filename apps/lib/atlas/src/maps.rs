//! Maps (HANDOFF 7, the cell of Maps, and 7.1): the map under the whole screen, one key that
//! floats at its edge, and a tray at the foot that is search and kinds of place when closed,
//! the list of what is near when pulled up, and the card of a place when one is chosen.
//! Ported from os/apps/maps.js; the Earth beyond the town is not built (see camera.rs).
use super::camera::{self, Camera, Sprung, Trail, BOTTOM, HEIGHT, MIDDLE, PEEK, TOP, WIDTH};
use super::consent::Consent;
use super::draw;
use super::gather::{self, Gathering, Glide, Glides, Spot};
use super::ground::{self, Ground, Taken, Tones};
use super::online::Online;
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
const ONLINE_NOTICE: &str = "This area needs online maps";
/// The key that floats at the top right: 12 from the edge, 8 under the band.
const KEY: (f32, f32, f32) = (WIDTH - layout::MARGIN - size::CONTROL_MD, TOP + space::S8, size::CONTROL_MD);
/// The pen under it, a tight seam apart (round 25: how the map is drawn).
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

/// A point of the map with its place on the ground (metres east and north of the origin).
pub struct Site {
    pub place: Place,
    pub id: String,
    pub x: f64,
    pub y: f64,
}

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
    Consent,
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
    fix: Option<Point>,
    origin: Option<Point>,
    you: (f64, f64),
    catalog: Vec<Atlas>,
    ground: Arc<Ground>,
    online: Option<Online>,
    consent: Consent,
    prompt_view: Option<Camera>,
    notice: glides::Glide,
    tiles: Option<Cache>,
    loaded: Option<LocalMaps>,
    pub sites: Vec<Site>,
    names: Vec<(Place, f64, f64)>,
    /// The camera: metres east and north, and the scale kept as its logarithm, so going out
    /// by half always takes the same time.
    vx: Sprung,
    vy: Sprung,
    lz: Sprung,
    /// The map coming closer by itself (round 18): one number from 0 to 1 on a spring without
    /// bounce, and from which height to which, about which ground.
    gl: Sprung,
    glide: Option<Closer>,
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
    /// What is looked for, its caret and what a finger does with it.
    field: violet::select::Field,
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

/// Keep the read-ahead area independent of the view that chooses the source.
struct LocalMaps {
    region: (f64, f64, f64),
    checked: Camera,
    grounds: Vec<Arc<Ground>>,
}

impl LocalMaps {
    fn covers(&self, cam: Camera, need: f64) -> bool {
        let (x, y, reach) = self.region;
        (cam.x - x).hypot(cam.y - y) + need <= reach
    }

    fn select(&mut self, catalog: &[Atlas], origin: Point, cam: Camera) -> Option<Arc<Ground>> {
        self.checked = cam;
        // Use the normal tray position so opening search never changes the source.
        // Leave half a control at the edges for the scale, credits and tools.
        let inset = size::CONTROL_MD / 2.0;
        let (west, north) = cam.ground(inset, TOP + inset);
        let (east, south) = cam.ground(WIDTH - inset, BOTTOM - PEEK - inset);
        let view = [west as f32, south as f32, east as f32, north as f32];
        for (i, db) in catalog.iter().enumerate() {
            // Read the next archive only when the earlier ones miss the view.
            if i == self.grounds.len() {
                let (x, y, reach) = self.region;
                let ground = db.around(moved(origin, x, y), reach)
                    .map(|scene| Ground::of(&scene, origin)).unwrap_or_default();
                self.grounds.push(Arc::new(ground));
            }
            if self.grounds[i].has_local_geometry(view) {
                return Some(self.grounds[i].clone());
            }
        }
        None
    }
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
            fix: None,
            origin: None,
            you: (0.0, 0.0),
            catalog,
            ground: Arc::default(),
            online: None,
            consent: Consent::open("/data/maps.openfreemap".into()),
            prompt_view: None,
            notice: glides::Glide::at(0.0),
            tiles: None,
            loaded: None,
            sites: Vec::new(),
            names: Vec::new(),
            vx: Sprung::at(0.0, &named::SETTLE, 0.5),
            vy: Sprung::at(0.0, &named::SETTLE, 0.5),
            lz: Sprung::at(camera::FIRST.log2() as f32, &named::MOVE, 0.0004),
            gl: Sprung::at(0.0, &GLIDE, 0.0004),
            glide: None,
            panned: false,
            layer: 0,
            style: sheets::chosen(),
            styles_open: false,
            list_scale: glides::Glide::at(LIST_FROM),
            list_fade: None,
            list_shown: 0.0,
            query: String::new(),
            typing: false,
            keys: Keyboard::with_action("Search").leading(),
            field: violet::select::Field::new(80),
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
        self.glide = None;
        self.gl.set(self.gl.value());
        self.vx.set(x as f32);
        self.vy.set(y as f32);
        self.lz.set(z.log2() as f32);
    }

    /// The handset stands here. The first fix is the origin of the map's ground.
    pub fn stand(&mut self, fix: Point) {
        let Some(origin) = self.origin.filter(|o| distance(*o, fix) < REGION / 2.0) else {
            self.origin = Some(fix);
            self.fix = Some(fix);
            self.you = (0.0, 0.0);
            let places = self.catalog.iter().filter_map(|db| db.places(fix, REGION).ok()).find(|p| !p.is_empty()).unwrap_or_default();
            self.place(places, fix);
            if let Some(view) = self.prompt_view.take() {
                self.look_at(view.x, view.y, view.z);
                self.panned = true;
            } else {
                self.look_at(0.0, 0.0, camera::FIRST);
                self.panned = false;
            }
            self.loaded = None;
            self.online = None;
            self.load(true);
            return;
        };
        self.fix = Some(fix);
        self.you = offset(origin, fix);
        if !self.panned {
            self.vx.to(self.you.0 as f32, &named::MOVE);
            self.vy.to(self.you.1 as f32, &named::MOVE);
        }
    }

    /// Lay the places of the map set on the ground about an origin.
    pub fn place(&mut self, places: Vec<Place>, origin: Point) {
        self.origin = Some(origin);
        self.sites.clear();
        self.names.clear();
        for place in places {
            let (x, y) = offset(origin, place.point);
            if place.settlement() {
                self.names.push((place, x, y));
            } else {
                self.sites.push(Site { id: place.id(), place, x, y });
            }
        }
        self.picked = None;
        self.glides.clear();
        self.gathering.forget();
        self.show();
    }

    /// The location is gone: nothing of where the handset was is kept.
    pub fn forget(&mut self) {
        self.fix = None;
        self.origin = None;
        self.tiles = None;
        self.ground = Arc::default();
        self.online = None;
        self.consent.close();
        self.notice.set(0.0);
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
        let read = Location::read();
        let changed = read != self.location;
        self.location = read;
        match read {
            Location::Fix(p) | Location::TestFix(p) => {
                if self.fix.is_none_or(|old| distance(old, p) > 2.0) {
                    self.stand(p);
                    return true;
                }
            }
            _ => {
                if self.fix.is_some() {
                    self.forget();
                    return true;
                }
            }
        }
        changed
    }

    /// Refresh the larger region only as needed. Recheck the visible map after
    /// a pan or zoom even if it stayed entirely inside that region.
    fn load(&mut self, settled: bool) {
        let Some(origin) = self.origin else { return };
        let cam = self.camera();
        let need = f64::from((WIDTH / 2.0 + 12.0).hypot(BOTTOM - MIDDLE.1 + 12.0)) / cam.z;
        let local = match &mut self.loaded {
            Some(local) if local.covers(cam, need) => {
                if !settled || local.checked == cam { return; }
                local
            }
            slot => {
                let reach = (need * 1.6).clamp(1200.0, 9000.0).max(need);
                slot.insert(LocalMaps { region: (cam.x, cam.y, reach), checked: cam, grounds: Vec::new() })
            }
        };
        if let Some(ground) = local.select(&self.catalog, origin, cam) {
            if Arc::ptr_eq(&self.ground, &ground) { return; }
            self.online = None;
            self.consent.close();
            self.tiles = None;
            self.ground = ground;
        } else if self.online.is_none() {
            self.tiles = None;
            self.ground = Arc::default();
            self.online = Some(Online::default());
        }
    }

    pub fn status(&self) -> &'static str {
        if let Some(warning) = self.consent.warning() {
            return warning;
        }
        if let Some(online) = &self.online {
            return online.status;
        }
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
                if layer == 0 { own != PLACE || place.landmark() } else { own + 1 == layer || (own == PLACE && place.landmark()) }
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

    /// A long way in one go: the ground turns first, the height follows.
    fn fly(&mut self, x: f64, y: f64, z: f64) {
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
        self.set_fineness();
        self.glide = Some(Closer::about(&cam, px, py, z));
        self.gl.set(0.0);
        self.gl.to(1.0, &GLIDE);
        self.panned = true;
    }

    // ---------------------------------------------------------------- one frame

    // Express both a drag and its coast as viewport pixels per second.
    // The raster scheduler never needs to know which gesture moved the map.
    fn pan_velocity(&self, now: Instant, cam: Camera) -> Option<(f32, f32)> {
        if self.glide.is_some() || self.lz.motion.moving() {
            return None;
        }
        if let Some(touch) = self.touch.as_ref().filter(|t| t.hold == Hold::Map && t.slid) {
            let (x, y) = touch.trail.speed(now).unwrap_or_default();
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

    fn camera_moving(&self) -> bool {
        self.glide.is_some() || self.vx.motion.moving() || self.vy.motion.moving() || self.lz.motion.moving()
            || self.touch.as_ref().is_some_and(|t| t.hold == Hold::Map && t.slid)
    }

    /// Move what moves: the camera, the tray, the chosen marker, and every place on its way
    /// into a disc or out of one. Returns true while something is still moving.
    pub fn advance(&mut self, now: Instant) -> bool {
        let dt = self.frame.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f64() * 1000.0);
        self.frame = Some(now);
        let mut moving = self.tiles.as_mut().is_some_and(|cache| cache.ready(now));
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
        let cam = self.camera();
        let settled = self.touch.is_none() && !self.camera_moving();
        if self.touch.is_none() {
            self.load(settled);
        }
        moving |= self.consent.step(now);
        // Keep the exit animation alive even when local coverage just replaced Online.
        let target = if self.needs_notice() { 1.0 } else { 0.0 };
        if self.notice.target != target {
            self.notice.to(target, target > 0.0, 0.0, now);
        }
        if self.notice.moving() {
            self.notice.advance(now);
            moving = true;
        }
        if self.consent.allowed() && settled {
            if let (Some(online), Some(origin)) = (&mut self.online, self.origin) {
                let before = online.status;
                if let Some(ground) = online.update(origin, cam, now) {
                    self.ground = Arc::new(ground);
                    match (&mut self.tiles, &self.loaded) {
                        (Some(cache), Some(local)) => cache.refresh(&self.ground, &cam, local.region),
                        _ => self.tiles = None,
                    }
                    moving = true;
                }
                moving |= online.status != before;
            }
        }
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
        self.gathering.decide(decided_at, self.layer, chosen.as_deref(), &self.spots);
        let ease = gather::ease(dt);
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
            let mut members = Vec::with_capacity(group.members.len());
            for &member in &group.members {
                let site = self.shown[member];
                let glide = self.glides.entry(site).or_insert_with(|| Glide::begin(many, group.x, group.y));
                moving |= glide.step(many, group.x, group.y, cam.z, ease);
                let (px, py) = cam.to_px(self.sites[site].x, self.sites[site].y);
                members.push((site, px, py));
            }
            self.seen.push(Seen { x: gx, y: gy, members, radius: gather::radius(group.members.len()) as f32 });
        }
        moving
    }

    pub fn wake(&self) -> Option<Instant> {
        let keys = self.keys.next_tick().filter(|_| self.typing);
        keys.into_iter().chain(self.typing.then(|| Instant::now() + self.field.wait())).chain(self.tiles.as_ref().and_then(Cache::wake))
            .chain(self.online.as_ref().filter(|_| self.consent.allowed()).and_then(Online::wake)).min()
    }

    /// The keyboard's own time: delete repeats while held, the letter above the finger goes.
    pub fn tick(&mut self) -> bool {
        if !self.typing {
            return false;
        }
        let (keys, mut redraw) = self.keys.tick();
        for key in keys {
            redraw |= self.key(key);
        }
        redraw |= self.field.step(&self.query, &self.keys) || !self.field.lives(&self.query).is_empty();
        if self.field.took() {
            self.touch = None;
        }
        redraw
    }

    fn needs_notice(&self) -> bool {
        self.online.is_some() && self.consent.can_offer() && self.ground.is_empty() && !self.camera_moving()
    }

    // One position for drawing and hit testing, relative to the moving tray.
    fn notice_frame(&self) -> (f32, f32, f32) {
        let w = self.fonts.width(draw::plain(fp::t().label), ONLINE_NOTICE) + 2.0 * (space::S20 + size::ICON_XS);
        let y = self.tray_top() - space::S20 - space::S12 * self.notice.value;
        ((WIDTH - w) / 2.0, y, w)
    }

    fn online_hit(&self, x: f32, y: f32) -> bool {
        if self.notice.value < 0.5 || !self.needs_notice() {
            return false;
        }
        let (left, mid, width) = self.notice_frame();
        inside(x, y, left, mid - size::ROW_SM / 2.0, width, size::ROW_SM)
    }

    fn draw_notice(&self, cv: &mut Canvas, pressed: bool) {
        let alpha = self.notice.value;
        if alpha <= 0.0 { return; }
        let (x, y, w) = self.notice_frame();
        let b = fp::b();
        let fill = if pressed { b.key_pressed } else { b.key };
        cv.round_rect_alpha(fp::bounds(x, y - space::S20, w, space::S40), fp::look().corner.key * fp::SCALE, fill, alpha);
        draw::figure(cv, "globe", x + space::S20, y, PITCH, b.ink_2, alpha);
        draw::print(cv, &self.fonts, fp::t().label, ONLINE_NOTICE, WIDTH / 2.0, y, 0.0, b.ink_1, None, alpha);
        draw::figure(cv, "chevron-right", x + w - space::S20, y, PITCH, b.ink_2, alpha);
    }

    fn draw_online(&self, cv: &mut Canvas, tones: &Tones) {
        let status = self.status();
        if status.is_empty() {
            return;
        }
        if self.ground.is_empty() {
            let style = fp::t().body;
            let top = (MIDDLE.1 + space::S80).min(self.tray_top() - size::CONTROL_MD - space::S24);
            self.fonts.label_mid(cv, style, status, 0., WIDTH, top - style.line - space::S12, tones.ink_2);
        } else {
            let style = fp::t().label;
            let w = self.fonts.width(style, status) + 2.0 * space::S12;
            fp::plate(cv, fp::bounds(layout::MARGIN, KEY.1, w, size::CONTROL_SM), fp::b().key);
            self.fonts.label(cv, style, status, layout::MARGIN + space::S12, KEY.1 + (size::CONTROL_SM - style.line) / 2., fp::b().ink_2);
        }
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
            self.draw_points(cv, &cam, &tones);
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
        self.draw_notice(cv, pressed == Some(Hold::Consent));
        if self.online.is_some() {
            self.draw_online(cv, &tones);
        } else {
            let status = self.status();
            if matches!(self.location, Location::TestFix(_)) && !self.ground.is_empty() {
                self.fonts.label(cv, fp::t().fine, status, layout::MARGIN, KEY.1, g.ink_2);
            } else if !status.is_empty() {
                self.fonts.label(cv, fp::t().body, status, layout::PAD_LG, 202.0, g.ink_2);
            }
        }
        if self.typing {
            // (what stands over its words, the menu and the magnifier, lies over the map as well)
            self.field.around(cv, &self.fonts, &self.query, |cv| {
                cv.set_clip(map);
                self.draw_tray(cv, pressed);
                cv.reset_clip();
            });
        } else {
            cv.set_clip(map);
            self.draw_tray(cv, pressed);
            cv.reset_clip();
        }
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
        self.consent.draw_sheet(cv, &self.fonts);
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
            self.tiles = None;
            self.style = style;
            sheets::keep(style);
        }
    }

    /// Lay the tiles straight into the app surface. An intermediate map would
    /// copy another 720 × 1520 pixels for every movement on the handset.
    fn lay_ground(&mut self, cv: &mut Canvas, cam: &Camera, tones: &Tones) {
        if self.tiles.is_none() && !self.ground.is_empty() {
            if let Some(local) = &self.loaded {
                self.tiles = Cache::new(&self.ground, tones, cam, local.region);
            }
        }
        if !self.tiles.as_mut().is_some_and(|tiles| tiles.show(cv, cam, self.frame.unwrap_or_else(Instant::now))) {
            ground::paint(cv, &self.ground, cam, tones);
        }
        // what has its room already: you, and every marker and disc (each keeps 42 by 42 free)
        let mut taken: Taken = Vec::new();
        if self.fix.is_some() {
            let (ux, uy) = cam.to_px(self.you.0, self.you.1);
            taken.push([ux, uy, 30.0, 30.0]);
        }
        for seen in &self.seen {
            taken.push([seen.x, seen.y, 42.0, 42.0]);
        }
        ground::names(cv, &self.fonts, &self.ground, &self.names, cam, tones, &mut taken);
    }

    /// Discs, markers, the chosen one on its tail, and you.
    fn draw_points(&self, cv: &mut Canvas, cam: &Camera, tones: &Tones) {
        let f = &self.fonts;
        let shown = ((cam.z - 0.03) / 0.03).clamp(0.0, 1.0) as f32;
        // A disc for several: round, grey, the number in it thin. It comes as its places go
        // into it; while discs glide into one another each part is drawn where it is, as one
        // shape, and the number waits until they have met.
        for seen in self.seen.iter().filter(|s| s.members.len() > 1) {
            let states: Vec<(f64, (f64, f64))> = seen
                .members
                .iter()
                .filter_map(|(site, _, _)| self.glides.get(site))
                .map(|glide| {
                    let (x, y) = cam.to_px(glide.x, glide.y);
                    (glide.gone, (f64::from(x), f64::from(y)))
                })
                .collect();
            if states.is_empty() {
                continue;
            }
            let disc = gather::disc(&states);
            let alpha = shown * disc.shown as f32;
            if disc.apart < 0.5 {
                draw::disc(cv, seen.x, seen.y, disc.radius as f32, tones.disc, alpha);
            } else {
                let mut at: Vec<(f32, f32)> = Vec::new();
                for p in &disc.at {
                    let p = (p.0 as f32, p.1 as f32);
                    if !at.iter().any(|o| (o.0 - p.0).hypot(o.1 - p.1) < 0.5) {
                        at.push(p);
                    }
                }
                draw::union(cv, &at, disc.radius as f32, tones.disc, alpha);
            }
            let count = seen.members.len();
            let figures = fp::Style { size: gather::figure_size(count), line: gather::figure_size(count), ..fp::t().readout_sm };
            draw::print(cv, f, figures, &count.to_string(), disc.middle.0 as f32, disc.middle.1 as f32 + 0.5, 0.0, tones.on_disc, None, alpha * disc.number as f32);
        }
        // A point: a round dark marker, large, and in it a small figure in dots. The chosen
        // one is larger, orange, lifted, and stands on a tail. One that is going into a disc,
        // or coming out of one, travels between its own place and the disc's.
        for (site, px, py) in self.seen.iter().flat_map(|s| s.members.iter()).rev() {
            let Some(glide) = self.glides.get(site) else { continue };
            if glide.gone > 0.985 {
                continue;
            }
            let gone = glide.gone as f32;
            let (qx, qy) = cam.to_px(glide.x, glide.y);
            let (x, y) = (px + (qx - px) * gone, py + (qy - py) * gone);
            let on = self.picked == Some(*site);
            let t = if on { self.grown.value() } else { 0.0 };
            let tone = if on { mix(tones.strong, tones.accent, t) } else { tones.strong };
            let side = (MARKER + 8.0 * t) * (1.0 - 0.3 * gone);
            let cy = y - 30.0 * t;
            let alpha = shown * (1.0 - gone);
            if t > 0.02 {
                let foot = cy + side / 2.0 - 2.0;
                cv.triangle([[(x - 7.0 * t) * fp::SCALE, foot * fp::SCALE], [x * fp::SCALE, y * fp::SCALE], [(x + 7.0 * t) * fp::SCALE, foot * fp::SCALE]], tone);
            }
            draw::disc(cv, x, cy, side / 2.0, tone, alpha);
            let place = &self.sites[*site].place;
            let ink = if on { mix(tones.on_strong, tones.on_accent, t) } else { tones.on_strong };
            draw::figure(cv, place.figure(), x, cy, (PITCH + 0.3 * t) * (1.0 - 0.3 * gone), ink, alpha);
            if gone < 0.02 && (on || cam.z > 1.4) {
                draw::print(cv, f, fp::t().caption, &place.label(), x, y + if on { 12.0 } else { 32.0 }, 0.0, tones.ink_1, Some(tones.land), 1.0);
            }
        }
        // you: orange is now
        if self.fix.is_some() {
            let (ux, uy) = cam.to_px(self.you.0, self.you.1);
            draw::disc(cv, ux, uy, 22.0, tones.accent, 0.22);
            draw::disc(cv, ux, uy, 6.0, tones.accent, 1.0);
        }
    }

    /// The scale and whose map this is, just above the tray.
    fn draw_foot(&self, cv: &mut Canvas, cam: &Camera, tones: &Tones) {
        if self.ground.is_empty() {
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
        if self.online.is_some() {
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
            let facts = format!("{} · {} · {:.0}° from you", place.kind_name(), far(metres), bearing.round() % 360.0);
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
        let room = parts::FULL - space::S16 - field;
        if self.typing {
            violet::select::words(cv, f, t.label, &self.query, left + space::S16, line_top, room, b.ink_1);
        }
        if self.query.is_empty() {
            f.label(cv, t.label, "Search the map", left + space::S16, line_top, b.ink_4);
        } else {
            if !self.typing {
                f.label(cv, t.label, &f.fit(t.label, &self.query, room), left + space::S16, line_top, b.ink_1);
            }
            fp::icon(cv, "close", left + parts::FULL - space::S4 - size::CONTROL_SM + (size::CONTROL_SM - size::ICON_XS) / 2.0, y + (field - size::ICON_XS) / 2.0, size::ICON_XS, b.ink_2);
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
            self.typing = false;
            return true;
        }
        let changed = self.field.press(&mut self.keys, key, &mut self.query, 80);
        if changed {
            self.scroll.set(0.0);
        }
        changed
    }

    /// A key of a keyboard that is plugged in, or of the host.
    pub fn typed(&mut self, key: Key) -> bool {
        self.typing && self.key(key)
    }

    /// A finger on what is written, on its menu or on what is taken of it. True: it is that one's.
    fn words_have(&mut self, kind: u16, x: f32, y: f32) -> bool {
        let keys = self.touch.as_ref().is_some_and(|t| t.hold == Hold::Keys) || kind == device::TOUCH_DOWN && y * fp::SCALE >= keyboard::TOP as f32;
        // (the cross at its end is a key of its own)
        let cross = kind == device::TOUCH_DOWN && !self.query.is_empty() && parts::search_clear_hit(x, layout::MARGIN, parts::FULL);
        let has = self.typing && !keys && !cross && self.field.touch(&mut self.query, kind, x, y).is_some();
        if has {
            self.touch = None;
        }
        has
    }

    pub fn touch(&mut self, kind: u16, x: f32, y: f32, t_us: u64, now: Instant) {
        if self.consent.touch(&self.fonts, kind, x, y, t_us) {
            return;
        }
        match kind {
            device::TOUCH_DOWN => self.down(x, y, now),
            device::TOUCH_MOVE => self.moved(x, y, now),
            device::TOUCH_UP => self.up(x, y, now),
            _ => {}
        }
    }

    fn down(&mut self, x: f32, y: f32, now: Instant) {
        if self.words_have(device::TOUCH_DOWN, x, y) {
            return;
        }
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
            let context = self.field.before(&self.query).to_string();
            for key in self.keys.touch(device::TOUCH_DOWN, (x * fp::SCALE) as i32, (y * fp::SCALE) as i32, &context) {
                self.key(key);
            }
            Hold::Keys
        } else if self.online_hit(x, y) {
            Hold::Consent
        } else if inside(x, y, KEY.0, KEY.1, KEY.2, KEY.2) {
            Hold::Locate
        } else if inside(x, y, PEN.0, PEN.1, PEN.2, PEN.2) {
            Hold::Pen
        } else if y >= BOTTOM || self.origin.is_none() && y < top {
            Hold::Nothing
        } else if y < top {
            // the map: a finger that comes down catches whatever was moving
            let cam = self.camera();
            self.look_at(cam.x, cam.y, cam.z);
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

    fn moved(&mut self, x: f32, y: f32, now: Instant) {
        if self.words_have(device::TOUCH_MOVE, x, y) {
            return;
        }
        let Some(mut touch) = self.touch.take() else { return };
        // Swiping back often starts on the notice. Hand the entire drag to the map.
        let off = (x - touch.start.0).hypot(y - touch.start.1);
        if touch.hold == Hold::Consent && off > gesture::SLOP {
            touch.hold = Hold::Map;
            touch.last = touch.start;
            touch.way = 0.0;
        }
        let (dx, dy) = (x - touch.last.0, y - touch.last.1);
        touch.last = (x, y);
        touch.way += dx.abs() + dy.abs();
        match touch.hold {
            Hold::Map => {
                if touch.way >= 4.0 {
                    touch.slid = true;
                    // the ground follows the finger, one to one
                    let cam = self.camera();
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
                let context = self.field.before(&self.query).to_string();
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
            Hold::Consent | Hold::Nothing => {}
        }
        self.touch = Some(touch);
    }

    fn up(&mut self, x: f32, y: f32, now: Instant) {
        if self.words_have(device::TOUCH_UP, x, y) {
            return;
        }
        let Some(touch) = self.touch.take() else { return };
        match touch.hold {
            Hold::Map => self.lift(&touch, x, y, now),
            Hold::Consent => {
                if (x - touch.start.0).hypot(y - touch.start.1) <= gesture::SLOP && self.online_hit(x, y) {
                    self.last_tap = None;
                    self.typing = false;
                    fp::feel::haptic("tick");
                    self.consent.show(&self.fonts);
                }
            }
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
                    self.field.clear();
                    self.scroll.set(0.0);
                }
                if !self.typing {
                    self.field.at_end();
                    self.keys.cancel();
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
                let context = self.field.before(&self.query).to_string();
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
            } else if self.last_tap.is_some_and(|last| now.saturating_duration_since(last).as_millis() < 320) {
                self.zoom_at(x, y, 2.0);
            } else if self.picked.is_some() {
                self.pick(None, false);
            }
            self.last_tap = Some(now);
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

    /// The application leaves the front: nothing of where the handset was is kept.
    pub fn leave(&mut self) {
        // Display takes focus for permission prompts. Remember only the pan
        // relative to the handset, never its coordinates or the loaded map.
        self.prompt_view = (self.consent.waiting() && self.panned).then(|| {
            let cam = self.camera();
            Camera { x: cam.x - self.you.0, y: cam.y - self.you.1, z: cam.z }
        });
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
        self.consent.resume();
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

    #[test]
    fn only_a_deliberate_choice_on_missing_coverage_can_start_network_consent() {
        let _look = crate::worn();
        let db = Atlas::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/maps/berlin.vmap"))).unwrap();
        let mut maps = Maps::with(vec![db]);
        let dir = std::env::temp_dir().join(format!("maps-choice-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("maps.openfreemap");
        maps.consent = Consent::open(file.clone());
        maps.consent.check = || crate::consent::Network::Allowed;
        let mut at = Instant::now();
        let advance = |maps: &mut Maps, at: &mut Instant| {
            for _ in 0..40 {
                *at += Duration::from_millis(16);
                maps.advance(*at);
            }
        };
        let tap = |maps: &mut Maps, x, y, t_us, at| {
            maps.touch(device::TOUCH_DOWN, x, y, t_us, at);
            maps.touch(device::TOUCH_UP, x, y, t_us, at);
        };

        maps.stand(HOME);
        maps.advance(at);
        assert!(maps.online.is_none());
        assert!(!maps.consent.touch(&maps.fonts, device::TOUCH_DOWN, 260., 750., 0));
        let amsterdam = Point { lat: 52.37308, lon: 4.89255 };
        maps.stand(amsterdam);
        advance(&mut maps, &mut at);
        assert_eq!(maps.online.as_ref().unwrap().status, "");
        assert!(maps.online_hit(180., 616.));
        assert!(!maps.online_hit(180., 446.), "the centre remains free to pan");
        assert!(!file.exists());
        tap(&mut maps, 180., 616., 0, at);
        advance(&mut maps, &mut at);
        assert!(!maps.needs_notice());
        assert!(!file.exists(), "opening the sheet is not a decision");
        tap(&mut maps, 180., 686., 0, at);
        advance(&mut maps, &mut at);
        assert!(!maps.needs_notice() && !maps.consent.allowed());
        assert!(!file.exists(), "reading the privacy details leaves the choice open");
        assert_eq!(maps.online.as_ref().unwrap().status, "");
        let camera = maps.camera();
        maps.touch(device::TOUCH_DOWN, 180., 637., 0, at);
        maps.touch(device::TOUCH_MOVE, 220., 637., 0, at);
        maps.touch(device::TOUCH_UP, 220., 637., 0, at);
        assert_eq!(maps.camera(), camera, "a sheet gesture cannot pan the map");
        tap(&mut maps, 90., 750., 0, at);
        advance(&mut maps, &mut at);
        assert_eq!(std::fs::read(&file).unwrap(), b"offline");
        maps.consent = Consent::open(file.clone());
        maps.consent.check = || crate::consent::Network::Allowed;
        assert!(maps.online_hit(180., 616.));
        assert!(!maps.online_hit(324., 168.), "only one way to reopen the sheet");
        maps.tray.set(TRAY);
        assert!(!maps.online_hit(180., 616.), "no target under the open tray");
        assert!(maps.online_hit(180., 262.));
        maps.tray.set(PEEK);
        tap(&mut maps, 180., 616., 0, at);
        assert!(!maps.online_hit(180., 616.), "the sheet owns all touches");
        advance(&mut maps, &mut at);
        assert!(!maps.consent.allowed(), "review is not consent");

        // Ask uses wall time as well as the actual touch timestamp to guard against double taps.
        std::thread::sleep(Duration::from_millis(360));
        tap(&mut maps, 260., 750., 1, at);
        assert_eq!(std::fs::read(&file).unwrap(), b"offline", "a tap queued before the sheet cannot grant access");
        tap(&mut maps, 260., 750., device::monotonic_us(), at);
        assert!(Consent::open(file.clone()).allowed());
        assert!(!maps.consent.allowed(), "wait for the sheet to leave before fetching tiles");
        assert_eq!(maps.online.as_ref().unwrap().status, "");
        advance(&mut maps, &mut at);
        assert_eq!(maps.status(), "Network access is off", "the host has no OS grant");
        assert!(!maps.online_hit(180., 616.));
        assert!(!maps.online_hit(324., 168.));
        maps.stand(HOME);
        maps.advance(at);
        assert!(maps.online.is_none(), "local coverage still wins");
        assert!(!maps.needs_notice());
        assert!(!maps.online_hit(324., 168.));
        assert!(maps.consent.allowed() && Consent::open(file.clone()).allowed());

        maps.stand(amsterdam);
        advance(&mut maps, &mut at);
        assert_eq!(maps.status(), "Network access is off", "saved consent still requires an OS grant");
        maps.down(324., 168., at);
        assert_eq!(maps.touch.as_ref().unwrap().hold, Hold::Map, "the area below the pen belongs to the map");
        maps.up(324., 168., at);
        assert!(maps.consent.allowed() && Consent::open(file).allowed());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Where the reference's "you" stands: the middle of Lastbook's Berlin set (os/earth.js, round 23).
    const HOME: Point = Point { lat: 52.52, lon: 13.405 };

    fn berlin(fix: Point) -> Maps {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/maps/berlin.vmap");
        let mut maps = Maps::with(vec![Atlas::open(Path::new(path)).unwrap()]);
        maps.stand(fix);
        maps
    }

    fn town() -> Maps {
        berlin(HOME)
    }

    #[test]
    fn coverage_can_change_inside_one_loaded_region() {
        let mut maps = berlin(Point { lat: 52.543, lon: 13.409 });
        let local = maps.ground.clone();
        let region = maps.loaded.as_ref().unwrap().region;
        assert!(!local.is_empty());
        maps.look_at(0., 700., camera::FIRST);
        maps.load(true);
        assert!(maps.online.is_some());
        assert_eq!(maps.loaded.as_ref().unwrap().region, region);
        maps.look_at(0., 0., camera::FIRST);
        maps.load(true);
        assert!(maps.online.is_none());
        assert!(Arc::ptr_eq(&local, &maps.ground), "return without reading the archive again");
        maps.look_at(region.2, 0., camera::FIRST);
        maps.load(true);
        assert_ne!(maps.loaded.as_ref().unwrap().region, region, "outside the radius, load a new region");
    }

    #[test]
    fn network_prompt_returns_to_the_requested_area_without_a_second_sheet() {
        let _look = crate::worn();
        let fix = Point { lat: 52.543, lon: 13.409 };
        let mut maps = berlin(fix);
        let file = std::env::temp_dir().join(format!("maps-system-grant-{}", std::process::id()));
        std::fs::write(&file, "offline").unwrap();
        maps.consent = Consent::open(file.clone());
        maps.consent.check = || crate::consent::Network::Pending;
        maps.look_at(40., 950., camera::FIRST * 2.);
        maps.panned = true;
        let before = maps.camera();
        let start = Instant::now();
        maps.advance(start);
        let now = start + Duration::from_secs(1);
        maps.advance(now);
        assert!(maps.online_hit(180., 616.));
        maps.down(180., 616., now);
        maps.up(180., 616., now);
        assert!(maps.consent.waiting() && !maps.consent.allowed());
        assert_eq!(std::fs::read(&file).unwrap(), b"offline");
        maps.leave();
        assert!(maps.origin.is_none() && maps.fix.is_none() && maps.online.is_none());
        maps.consent.check = || crate::consent::Network::Allowed;
        maps.arrive();
        maps.stand(fix);
        assert_eq!(maps.camera(), before);
        assert!(maps.online.is_some() && !maps.needs_notice());
        assert!(maps.consent.allowed() && Consent::open(file.clone()).allowed());
        maps.leave();
        maps.stand(fix);
        assert_eq!(maps.camera().y, 0., "ordinary backgrounding still forgets the pan");
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn first_drag_past_berlin_offers_online_maps_without_opening_a_sheet() {
        let _look = crate::worn();
        let mut maps = berlin(Point { lat: 52.5301, lon: 13.409 });
        maps.consent = Consent::open(std::path::PathBuf::new());
        maps.consent.check = || panic!("a drag must never request network access");
        let start = Instant::now();
        maps.down(177., 115., start);
        maps.moved(177., 118.5, start + Duration::from_millis(100));
        maps.moved(177., 617., start + Duration::from_secs(3));
        maps.advance(start + Duration::from_secs(3));
        assert!(maps.online.is_none(), "a drag keeps control until release");
        let end = start + Duration::from_millis(3120);
        maps.up(177., 617., end);
        maps.advance(end);
        let nearby = &maps.loaded.as_ref().unwrap().grounds[0];
        assert!(!nearby.is_empty(), "the wider archive read still reaches Berlin");
        assert_eq!(maps.online.as_ref().unwrap().status, "", "no network before consent");
        assert!(!maps.online_hit(180., 616.), "an invisible notice cannot take a tap");
        let entering = end + Duration::from_millis(80);
        assert!(maps.advance(entering));
        assert!(maps.notice.value > 0.0 && maps.notice.value < 1.0);
        let halfway = maps.notice_frame().1;
        let back = end + Duration::from_secs(2);
        maps.advance(back);
        assert!(maps.notice_frame().1 < halfway, "the notice rises above the tray");
        assert!(maps.online_hit(180., 616.));
        assert!(!maps.consent.allowed());

        // The return drag starts on the notice. Include the distance before crossing slop.
        let from = maps.camera();
        maps.down(177., 617., back);
        assert_eq!(maps.touch.as_ref().unwrap().hold, Hold::Consent);
        maps.moved(177., 612., back + Duration::from_millis(16));
        maps.moved(177., 580., back + Duration::from_millis(32));
        maps.advance(back + Duration::from_millis(32));
        assert!(!maps.online_hit(180., 616.), "a departing notice cannot take a tap");
        assert!(maps.advance(back + Duration::from_millis(112)));
        assert!(maps.notice.value > 0.0 && maps.notice.value < 1.0);
        maps.moved(177., 115., back + Duration::from_secs(1));
        let release = back + Duration::from_millis(1120);
        maps.up(177., 115., release);
        maps.advance(release);
        assert!(((from.y - maps.camera().y) * from.z - 502.0).abs() < 0.1);
        assert_eq!(maps.notice.value, 0.0);
        assert!(maps.online.is_none() && maps.consent.can_offer(), "back on the installed map without a sheet");
    }

    fn groups(maps: &Maps) -> Vec<Vec<String>> {
        maps.gathering.groups().iter().map(|g| g.members.iter().map(|&m| maps.sites[maps.shown[m]].id.clone()).collect()).collect()
    }

    #[test]
    fn the_caret_of_what_is_looked_for_goes_and_comes() {
        let (mut maps, old) = (town(), Fonts::load());
        let mut cv = Canvas::new(violet::W, violet::H);
        let start = Instant::now();
        maps.advance(start);
        (maps.typing, maps.query) = (true, "water".into());
        maps.settle(TRAY, 0.0);
        (1..200u64).for_each(|n| { maps.advance(start + std::time::Duration::from_millis(16 * n)); });
        maps.draw(&mut cv, &old);
        violet::still::only_the_caret_moves(&mut cv, |cv| {
            let draws = maps.tick();
            if draws {
                maps.draw(cv, &old);
            }
            draws
        });
        assert!(maps.wake().is_some_and(|at| at <= Instant::now() + std::time::Duration::from_millis(600)));
    }

    /// (28 December) What is looked for has a caret of its own: a held space bar leads it, and a letter is written where it stands.
    #[test]
    fn a_held_space_bar_leads_the_caret_of_what_is_looked_for() {
        let (mut maps, old) = (town(), Fonts::load());
        let mut cv = Canvas::new(violet::W, violet::H);
        let start = Instant::now();
        maps.advance(start);
        (maps.typing, maps.query) = (true, "water and bread".into());
        maps.settle(TRAY, 0.0);
        (1..200u64).for_each(|n| { maps.advance(start + std::time::Duration::from_millis(16 * n)); });
        let mut goes = |maps: &mut Maps, ms: u64| { let end = Instant::now() + std::time::Duration::from_millis(ms); while Instant::now() < end { maps.tick(); maps.draw(&mut cv, &old); std::thread::sleep(std::time::Duration::from_millis(6)); } };
        goes(&mut maps, 60);
        let (x, y) = (180.0, keyboard::TOP as f32 / fp::SCALE + 211.0);
        maps.down(x, y, Instant::now());
        goes(&mut maps, 650);
        maps.moved(x - 40.0, y, Instant::now());
        goes(&mut maps, 60);
        maps.up(x - 40.0, y, Instant::now());
        goes(&mut maps, 250);
        let at = maps.field.at(&maps.query);
        assert!(at < 12 && maps.query == "water and bread" && maps.typing, "{at}");
        maps.key(Key::Char('x'));
        assert_eq!(maps.query.find('x'), Some(at));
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
            maps.advance(start + Duration::from_millis(16) * i);
            // Crossing an archive edge can animate the notice. Every disc must stay put.
            for group in maps.gathering.groups() {
                let at_rest = Glide::begin(group.many(), group.x, group.y);
                for &member in &group.members {
                    if let Some(glide) = maps.glides.get(&maps.shown[member]) {
                        assert_eq!(*glide, at_rest);
                    }
                }
            }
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
