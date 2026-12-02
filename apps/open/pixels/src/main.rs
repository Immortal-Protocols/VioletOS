//! Icons (os/apps/pixels.js, Faceplate round 18): the owner draws the picture of an
//! application on the sixteen by sixteen dots every picture is made of.
//!
//! The first screen lists the applications on Home, each with the picture it has now. A touch
//! opens the editor from the right: the picture lies on a board of 256 places, to be changed
//! or drawn anew with one finger and no tools (the first place touched decides: on an empty
//! one the finger draws, on a lit one it erases, and every place it passes follows). Mirror
//! draws the opposite place in the row too; Undo takes one stroke back (up to sixty), Clear
//! puts every dot out. Under the board stands the tile as it will be on Home. "Use on Home"
//! gives the application the picture everywhere; "System" puts the system's own on the board.
//!
//! Not here: the reference answers each place that changes with a tick, and the handset has
//! no way for an application to make one.
use std::fs;
use std::time::{Duration, Instant};
use violet::{
    device,
    faceplate::{
        self as fp, art, look,
        parts::{self, Tone, FULL, H, TOP, W},
        spring::{project, rubberband, Motion},
        tokens::{gesture, layout, size, space, spring},
        Hold, Typography,
    },
    Canvas, Color, Screen,
};

/// Places to a side of the board.
const N: usize = 16;
/// How many strokes Undo keeps.
const UNDO: usize = 60;
/// The board: the width of the screen less the margins, 8 inside it.
const BOARD_Y: f32 = TOP + space::S8 + size::CONTROL_SM + space::S16;
const BOARD_PAD: f32 = space::S8;
const PLACE: f32 = (FULL - 2.0 * BOARD_PAD) / N as f32;
/// A lit dot is 64 % of its place; an empty place a point of 30 % of that, at 0.16.
const DOT: f32 = 0.64;
const POINT: f32 = 0.3;
const FAINT: f32 = 0.16;
/// The tile under the board, as it will be on Home: two modules wide, one row.
const TILE_Y: f32 = BOARD_Y + FULL + layout::SEAM;
const TILE_W: f32 = 2.0 * 81.0 + layout::SEAM;
const TILE_H: f32 = size::CONTROL_MD;
/// The deck: Undo, Mirror, Clear in a row, the committing key under them.
const KEY_ROW: f32 = H - parts_safe() - 81.0 - layout::SEAM - size::CONTROL_MD;
const USE_Y: f32 = H - parts_safe() - 81.0;

const fn parts_safe() -> f32 {
    fp::tokens::device::HANDSET.safe_bottom
}

/// One application on Home: its id, its name, and the name of its picture.
#[derive(Clone, Debug, PartialEq)]
struct App {
    id: String,
    name: String,
}

impl App {
    /// The name its picture is drawn by (Home's own aliases).
    fn picture(&self) -> &str {
        match self.id.as_str() {
            "locomo" => "music",
            "ladybird" => "browser",
            "violet-repos" => "store",
            id => id,
        }
    }
}

/// The applications on Home, in Home's order (`/apps/.home`, "name<TAB>title" lines).
fn applications(catalog: &str) -> Vec<App> {
    let mut found: Vec<App> = Vec::new();
    for line in catalog.lines() {
        let Some((id, name)) = line.split_once('\t') else { continue };
        let (id, name) = (id.trim(), name.trim());
        if id.is_empty() || id == "home" || id == "bitchat" || id == "agent" || found.iter().any(|a| a.id == id) {
            continue;
        }
        found.push(App { id: id.into(), name: name.into() });
    }
    if found.iter().any(|a| a.id == "locomo") {
        found.retain(|a| a.id != "music");
    }
    let mut out = Vec::with_capacity(found.len());
    for id in ["locomo", "music", "recorder", "calculator", "compass", "notes", "maps", "chess", "health", "pixels", "violet-repos", "store", "settings", "ladybird"] {
        if let Some(at) = found.iter().position(|a| a.id == id) {
            out.push(found.remove(at));
        }
    }
    out.extend(found);
    out
}

/// The system's own picture of an application: its film's resting frame.
fn system_picture(app: &App) -> [u16; 16] {
    art::film(&fp::picture_name(app.picture())).map_or([0; 16], |(_, frames)| frames[0])
}

/// The board: which places are lit.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Grid([bool; N * N]);

impl Grid {
    fn of(rows: &[u16; 16]) -> Self {
        let mut g = [false; N * N];
        for (y, row) in rows.iter().enumerate() {
            for x in 0..N {
                g[y * N + x] = row >> x & 1 == 1;
            }
        }
        Grid(g)
    }
    fn rows(&self) -> [u16; 16] {
        let mut rows = [0u16; 16];
        for (i, on) in self.0.iter().enumerate() {
            if *on {
                rows[i / N] |= 1 << (i % N);
            }
        }
        rows
    }
    fn any(&self) -> bool {
        self.0.iter().any(|on| *on)
    }
}

/// The place opposite in the same row.
fn twin(i: usize) -> usize {
    let x = i % N;
    i - x + (N - 1 - x)
}

/// The place under a point of the screen (logical pixels), if it is on the board.
fn place_at(x: f32, y: f32) -> Option<usize> {
    let (left, top) = (layout::MARGIN + BOARD_PAD, BOARD_Y + BOARD_PAD);
    let side = N as f32 * PLACE;
    let (cx, cy) = (((x - left) / side * N as f32).floor(), ((y - top) / side * N as f32).floor());
    (cx >= 0.0 && cy >= 0.0 && cx < N as f32 && cy < N as f32).then(|| cy as usize * N + cx as usize)
}

/// The editor of one application's picture.
struct Editor {
    app: usize,
    system: [u16; 16],
    grid: Grid,
    /// How far each place is lit, 0.3 (a point) to 1 (a dot), on the spring `snap`.
    shown: Vec<Motion>,
    history: Vec<Grid>,
    mirror: bool,
    /// The stroke in hand: whether it draws, the last place it changed, the last point.
    stroke: Option<(bool, Option<usize>, (f32, f32))>,
    /// The tile under the board, made anew when a stroke ends.
    preview: [u16; 16],
}

impl Editor {
    fn new(app: usize, a: &App) -> Self {
        let system = system_picture(a);
        let start = look().own_icon(&a.id).copied().unwrap_or(system);
        let grid = Grid::of(&start);
        let shown = grid.0.iter().map(|on| Motion::at(if *on { 1.0 } else { POINT })).collect();
        Self { app, system, grid, shown, history: Vec::new(), mirror: false, stroke: None, preview: start }
    }

    fn keep(&mut self) {
        self.history.push(self.grid);
        if self.history.len() > UNDO {
            self.history.remove(0);
        }
    }

    /// Show the board as it is, every place springing to where it belongs.
    fn settle(&mut self) {
        for (i, on) in self.grid.0.iter().enumerate() {
            self.shown[i].aim(if *on { 1.0 } else { POINT });
        }
    }

    /// The finger reached place `i`: it, and its twin with Mirror on, follow the stroke.
    fn put(&mut self, i: usize) -> bool {
        let Some((draw, last, at)) = self.stroke else { return false };
        if last == Some(i) {
            return false;
        }
        self.stroke = Some((draw, Some(i), at));
        let mut changed = false;
        for j in if self.mirror { vec![i, twin(i)] } else { vec![i] } {
            if self.grid.0[j] != draw {
                self.grid.0[j] = draw;
                self.shown[j].aim(if draw { 1.0 } else { POINT });
                changed = true;
            }
        }
        changed
    }

    fn begin(&mut self, x: f32, y: f32) -> bool {
        let Some(i) = place_at(x, y) else { return false };
        self.keep();
        self.stroke = Some((!self.grid.0[i], None, (x, y)));
        self.put(i);
        true
    }

    /// The finger moved: every place between the last point and this one (in steps of 6, so a
    /// quick finger leaves no gaps).
    fn follow(&mut self, x: f32, y: f32) -> bool {
        let Some((_, _, (x0, y0))) = self.stroke else { return false };
        let steps = ((x - x0).hypot(y - y0) / 6.0).ceil().max(1.0) as usize;
        let mut changed = false;
        for s in 1..=steps {
            let k = s as f32 / steps as f32;
            if let Some(i) = place_at(x0 + (x - x0) * k, y0 + (y - y0) * k) {
                changed |= self.put(i);
            }
        }
        if let Some(stroke) = self.stroke.as_mut() {
            stroke.2 = (x, y);
        }
        changed
    }

    fn end(&mut self) {
        if self.stroke.take().is_some() {
            self.preview = self.grid.rows();
            // a stroke that changed nothing is no step for Undo
            if self.history.last() == Some(&self.grid) {
                self.history.pop();
            }
        }
    }

    fn undo(&mut self) {
        if let Some(g) = self.history.pop() {
            self.grid = g;
            self.preview = g.rows();
            self.settle();
        }
    }

    fn clear(&mut self) {
        if self.grid.any() {
            self.keep();
            self.grid = Grid([false; N * N]);
            self.preview = [0; 16];
            self.settle();
        }
    }

    fn system(&mut self) {
        self.keep();
        self.grid = Grid::of(&self.system);
        self.preview = self.system;
        self.settle();
    }

    fn moving(&self) -> bool {
        self.shown.iter().any(|m| m.moving())
    }

    fn advance(&mut self, now: Instant) {
        let still = look().is("reduce", "on");
        for m in self.shown.iter_mut() {
            if still {
                if m.moving() {
                    let t = m.target;
                    m.set(t);
                }
            } else {
                m.advance(now, &spring::SNAP, 0.002);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Row(usize),
    Back,
    System,
    Undo,
    Mirror,
    Clear,
    Use,
    Notice,
}

/// What the system says once a picture is used.
struct Notice {
    heading: String,
    message: &'static str,
    until: Instant,
}

struct Icons {
    apps: Vec<App>,
    f: Typography,
    scroll: Motion,
    editor: Option<Editor>,
    /// How far the editor is from its place at the right, 0 (in place) to 1 (gone).
    slide: Motion,
    pressed: Option<Hit>,
    /// A finger on the list or at the editor's left edge: where it began, and whether it drags.
    down: Option<(f32, f32, f32, bool, Instant)>,
    trail: Vec<(f32, Instant)>,
    notice: Option<Notice>,
}

const LIST_TOP: f32 = 106.0;
const ROW: f32 = size::CONTROL_LG;

fn list_top() -> f32 {
    parts::title_top(false) + fp::t().readout_md.line + layout::STACK_MD
}

impl Icons {
    fn new() -> Self {
        let mut me = Self {
            apps: Vec::new(),
            f: Typography::load(),
            scroll: Motion::at(0.0),
            editor: None,
            slide: Motion::at(1.0),
            pressed: None,
            down: None,
            trail: Vec::new(),
            notice: None,
        };
        me.read();
        me
    }

    fn read(&mut self) {
        self.apps = applications(&fs::read_to_string("/apps/.home").unwrap_or_default());
    }

    fn foot() -> f32 {
        H - parts_safe()
    }

    /// How far the list scrolls at most.
    fn reach(&self) -> f32 {
        let rows = self.apps.len() as f32;
        let content = rows * ROW + (rows - 1.0).max(0.0) * layout::SEAM + space::S24;
        (content - (Self::foot() - list_top())).max(0.0)
    }

    fn row_y(&self, i: usize) -> f32 {
        list_top() + i as f32 * (ROW + layout::SEAM) - self.scroll.value
    }

    fn open(&mut self, i: usize) {
        if let Some(a) = self.apps.get(i) {
            self.editor = Some(Editor::new(i, a));
            self.slide.set(1.0);
            self.slide.aim(0.0);
        }
    }

    fn close(&mut self) {
        self.slide.aim(1.0);
    }

    fn editing(&self) -> bool {
        self.editor.is_some() && self.slide.value < 0.5
    }

    fn system_key(&self) -> (f32, f32, f32, f32) {
        let w = self.f.width(fp::t().caption, "System") + 2.0 * space::S12;
        (W - layout::MARGIN - w, parts::BACK.1, w, size::CONTROL_SM)
    }

    fn deck_key(i: usize) -> (f32, f32, f32, f32) {
        let w = (FULL - 2.0 * layout::SEAM) / 3.0;
        (layout::MARGIN + i as f32 * (w + layout::SEAM), KEY_ROW, w, size::CONTROL_MD)
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let inside = |(fx, fy, fw, fh): (f32, f32, f32, f32)| x >= fx && x < fx + fw && y >= fy && y < fy + fh;
        if let Some(n) = &self.notice {
            let ((nx, ny, nw, nh), _) = parts::notice_frames(&self.f, &n.heading, n.message, None, parts::NOTICE_TOP);
            if inside((nx, ny, nw, nh)) {
                return Some(Hit::Notice);
            }
        }
        if self.editing() {
            if parts::back_hit(x, y) {
                return Some(Hit::Back);
            }
            if inside(self.system_key()) {
                return Some(Hit::System);
            }
            for (i, hit) in [Hit::Undo, Hit::Mirror, Hit::Clear].into_iter().enumerate() {
                if inside(Self::deck_key(i)) {
                    return Some(hit);
                }
            }
            if inside((layout::MARGIN, USE_Y, FULL, 81.0)) {
                return Some(Hit::Use);
            }
            return None;
        }
        if y < list_top() || y >= Self::foot() {
            return None;
        }
        (0..self.apps.len()).find(|i| inside((layout::MARGIN, self.row_y(*i), FULL, ROW))).map(Hit::Row)
    }

    fn act(&mut self, hit: Hit) {
        match hit {
            Hit::Row(i) => self.open(i),
            Hit::Back => self.close(),
            Hit::Notice => self.notice = None,
            Hit::System => self.editor.as_mut().map_or((), |e| e.system()),
            Hit::Undo => self.editor.as_mut().map_or((), |e| e.undo()),
            Hit::Clear => self.editor.as_mut().map_or((), |e| e.clear()),
            Hit::Mirror => self.editor.as_mut().map_or((), |e| e.mirror = !e.mirror),
            Hit::Use => self.use_picture(),
        }
    }

    /// The application takes the picture everywhere; if it is the system's own, it goes back
    /// to that. An application is never left without a picture.
    fn use_picture(&mut self) {
        let Some(e) = self.editor.as_ref() else { return };
        if !e.grid.any() {
            return;
        }
        let Some(app) = self.apps.get(e.app).cloned() else { return };
        let rows = e.grid.rows();
        let same = rows == e.system;
        if !look::set_own_icon(&app.id, (!same).then_some(rows)) {
            self.notice = Some(Notice { heading: app.name, message: "has no room for another picture", until: Instant::now() + Duration::from_millis(2000) });
            return;
        }
        self.notice = Some(Notice { heading: app.name, message: if same { "has the system’s picture" } else { "has your picture" }, until: Instant::now() + Duration::from_millis(2000) });
        self.close();
    }

    fn enabled(&self, hit: Hit) -> bool {
        let Some(e) = &self.editor else { return true };
        match hit {
            Hit::Undo => !e.history.is_empty(),
            Hit::Clear | Hit::Use => e.grid.any(),
            _ => true,
        }
    }

    /// A touch, in device pixels. True when the screen changed.
    fn touch(&mut self, kind: u16, px: i32, py: i32) -> bool {
        let (x, y) = (px as f32 / fp::SCALE, py as f32 / fp::SCALE);
        let now = Instant::now();
        match kind {
            device::TOUCH_DOWN => {
                self.trail.clear();
                if self.editing() {
                    if let Some(e) = self.editor.as_mut() {
                        // a stroke on the board is never the gesture that draws the pane back
                        if e.begin(x, y) {
                            return true;
                        }
                    }
                    if x < gesture::EDGE_WIDTH {
                        self.down = Some((x, y, self.slide.value, false, now));
                        return false;
                    }
                } else {
                    self.down = Some((x, y, self.scroll.value, false, now));
                    self.scroll.set(self.scroll.value);
                }
                self.pressed = self.hit(x, y).filter(|h| self.enabled(*h));
                self.pressed.is_some()
            }
            device::TOUCH_MOVE => {
                if let Some(e) = self.editor.as_mut().filter(|e| e.stroke.is_some()) {
                    return e.follow(x, y);
                }
                let Some((x0, y0, from, dragging, at)) = self.down else { return false };
                if self.editing() {
                    // the editor drawn back from the left edge
                    if dragging || (x - x0).abs() > gesture::SLOP {
                        self.down = Some((x0, y0, from, true, at));
                        self.pressed = None;
                        self.trail.push((x, now));
                        self.slide.set((from + (x - x0) / W).clamp(0.0, 1.0));
                        return true;
                    }
                    return false;
                }
                if dragging || (y - y0).abs() > gesture::SLOP {
                    self.down = Some((x0, y0, from, true, at));
                    self.pressed = None;
                    self.trail.push((y, now));
                    let want = from - (y - y0);
                    let reach = self.reach();
                    let over = if want < 0.0 { want } else if want > reach { want - reach } else { 0.0 };
                    self.scroll.set(want - over + rubberband(over, Self::foot() - list_top()));
                    return true;
                }
                let still = self.hit(x, y).filter(|h| self.enabled(*h));
                let changed = still != self.pressed && self.pressed.is_some();
                if still != self.pressed {
                    self.pressed = None;
                }
                changed
            }
            device::TOUCH_UP => {
                if let Some(e) = self.editor.as_mut().filter(|e| e.stroke.is_some()) {
                    e.end();
                    return true;
                }
                let down = self.down.take();
                let speed = self.speed(now);
                if let Some((_, _, _, true, _)) = down {
                    if self.editing() || self.slide.target == 0.0 && self.editor.is_some() && self.slide.value > 0.0 {
                        let k = self.slide.value + project(speed, gesture::DECELERATION_FAST) / W;
                        if k > gesture::DISMISS_FRACTION { self.close() } else { self.slide.aim(0.0) }
                    } else {
                        let end = (self.scroll.value - project(speed, gesture::DECELERATION)).clamp(0.0, self.reach());
                        self.scroll.to(end, -speed);
                    }
                    return true;
                }
                if let Some(hit) = self.pressed.take() {
                    if self.hit(x, y) == Some(hit) {
                        self.act(hit);
                    }
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// The finger's speed at the end, in logical pixels a second.
    fn speed(&self, now: Instant) -> f32 {
        let recent: Vec<_> = self.trail.iter().filter(|(_, t)| now.duration_since(*t) < Duration::from_millis(100)).collect();
        match (recent.first(), recent.last()) {
            (Some(a), Some(b)) if b.1 > a.1 => (b.0 - a.0) / b.1.duration_since(a.1).as_secs_f32(),
            _ => 0.0,
        }
    }

    fn moving(&self) -> bool {
        self.scroll.moving() || self.slide.moving() || self.editor.as_ref().is_some_and(|e| e.moving()) || self.notice.is_some()
    }

    /// One frame of what moves by itself. True when the screen changed.
    fn advance(&mut self) -> bool {
        let now = Instant::now();
        let mut changed = self.moving();
        self.scroll.advance(now, &spring::SETTLE, 0.05);
        self.slide.advance(now, &spring::SHEET, 0.0005);
        if let Some(e) = self.editor.as_mut() {
            e.advance(now);
        }
        if self.slide.target == 1.0 && !self.slide.moving() && self.editor.is_some() {
            self.editor = None;
            changed = true;
        }
        if self.notice.as_ref().is_some_and(|n| now >= n.until) {
            self.notice = None;
            changed = true;
        }
        changed
    }

    // ------------------------------------------------------------ drawing

    fn draw(&self, cv: &mut Canvas) {
        let off = (self.slide.value.clamp(0.0, 1.0) * W * fp::SCALE).round() as i32;
        match &self.editor {
            Some(e) if off <= 0 => self.draw_editor(cv, e),
            Some(e) => {
                let mut under = Canvas::new(cv.w, cv.h);
                self.draw_list(&mut under);
                let mut pane = Canvas::new(cv.w, cv.h);
                self.draw_editor(&mut pane, e);
                let (w, h) = (cv.w, cv.h);
                let off = (off as usize).min(w);
                for y in 0..h {
                    let row = y * w;
                    cv.px[row..row + off].copy_from_slice(&under.px[row..row + off]);
                    cv.px[row + off..row + w].copy_from_slice(&pane.px[row..row + w - off]);
                }
            }
            None => self.draw_list(cv),
        }
        if let Some(n) = &self.notice {
            parts::notice(cv, &self.f, &n.heading, n.message, None, false, parts::NOTICE_TOP);
        }
    }

    fn draw_list(&self, cv: &mut Canvas) {
        let (f, bx) = (&self.f, fp::b());
        parts::ground(cv);
        parts::title(cv, f, "Icons", false);
        let (top, foot) = (list_top(), Self::foot());
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(0.0, top, W, foot - top)));
        let heading = fp::t().heading;
        for (i, app) in self.apps.iter().enumerate() {
            let y = self.row_y(i);
            if y + ROW < top || y > foot {
                continue;
            }
            let pressed = self.pressed == Some(Hit::Row(i));
            fp::plate(cv, fp::bounds(layout::MARGIN, y, FULL, ROW), if pressed { bx.key_pressed } else { bx.key });
            // the picture it has now, in a column of 40, its name, "yours", a chevron
            let side = size::ICON_LG;
            let lead = layout::MARGIN + space::S12;
            fp::application_picture(cv, app.picture(), 0, lead + (space::S40 - side) / 2.0, y + (ROW - side) / 2.0, side, bx.ink_1);
            let chevron = W - layout::MARGIN - space::S12 - size::ICON_SM;
            let mine = look().own_icon(&app.id).is_some();
            let yours = if mine { f.width(fp::t().fine, "yours") + space::S12 } else { 0.0 };
            let name_x = lead + space::S40 + space::S12;
            let name = f.fit(heading, &app.name, chevron - space::S12 - yours - name_x);
            f.label(cv, heading, &name, name_x, y + (ROW - heading.line) / 2.0, bx.ink_1);
            if mine {
                f.label_end(cv, fp::t().fine, "yours", chevron - space::S12, y + (ROW - fp::t().fine.line) / 2.0, bx.ink_2);
            }
            fp::icon(cv, "chevron-right", chevron, y + (ROW - size::ICON_SM) / 2.0, size::ICON_SM, bx.ink_3);
        }
        cv.set_clip(clip);
        parts::round_window(cv, layout::MARGIN, top, FULL, foot - top);
        fp::home_indicator(cv);
    }

    fn draw_editor(&self, cv: &mut Canvas, e: &Editor) {
        let (f, bx) = (&self.f, fp::b());
        let app = &self.apps[e.app.min(self.apps.len().saturating_sub(1))];
        parts::ground(cv);
        // top: the back key, the application's name, "System"
        parts::back(cv, self.pressed == Some(Hit::Back));
        let heading = fp::t().heading;
        let (sx, sy, sw, sh) = self.system_key();
        let name_x = parts::BACK.0 + parts::BACK.2 + space::S12;
        let name = f.fit(heading, &app.name, sx - space::S12 - name_x);
        f.label(cv, heading, &name, name_x, parts::BACK.1 + (size::CONTROL_SM - heading.line) / 2.0, fp::g().ink_1);
        parts::key(cv, f, sx, sy, sw, sh, "System", None, Tone::Key, self.pressed == Some(Hit::System));
        // the board: every place the picture can have, an empty one a faint point, a lit one a dot
        fp::tile(cv, fp::bounds(layout::MARGIN, BOARD_Y, FULL, FULL), bx.key);
        let (left, top) = (layout::MARGIN + BOARD_PAD, BOARD_Y + BOARD_PAD);
        for (i, m) in e.shown.iter().enumerate() {
            let k = m.value.clamp(0.0, 1.2);
            let alpha = (FAINT + (1.0 - FAINT) * ((k - POINT) / (1.0 - POINT))).clamp(FAINT, 1.0);
            let r = PLACE * DOT * k / 2.0 * fp::SCALE;
            let (cx, cy) = ((left + (i % N) as f32 * PLACE + PLACE / 2.0) * fp::SCALE, (top + (i / N) as f32 * PLACE + PLACE / 2.0) * fp::SCALE);
            disc(cv, cx, cy, r, bx.ink_1, alpha);
        }
        // the tile as it will be on Home, and what it is
        self.draw_tile(cv, app, &e.preview);
        let fine = fp::t().fine;
        f.label(cv, fine, "as it will be on home", layout::MARGIN + TILE_W + layout::SEAM + space::S12, TILE_Y + TILE_H - fine.line - 1.5, fp::g().ink_2);
        // the deck
        for (i, (hit, word)) in [(Hit::Undo, "Undo"), (Hit::Mirror, "Mirror"), (Hit::Clear, "Clear")].into_iter().enumerate() {
            let (x, y, w, h) = Self::deck_key(i);
            if !self.enabled(hit) {
                off_key(cv, f, x, y, w, h, word, None);
            } else {
                let tone = if hit == Hit::Mirror && e.mirror { Tone::Strong } else { Tone::Key };
                parts::key(cv, f, x, y, w, h, word, None, tone, self.pressed == Some(hit));
            }
        }
        if self.enabled(Hit::Use) {
            parts::key(cv, f, layout::MARGIN, USE_Y, FULL, 81.0, "Use on Home", Some("check"), Tone::Accent, self.pressed == Some(Hit::Use));
        } else {
            off_key(cv, f, layout::MARGIN, USE_Y, FULL, 81.0, "Use on Home", Some("check"));
        }
        fp::home_indicator(cv);
    }

    /// Home's tile in a row: the name at the left, the picture at the right, held by what is
    /// lit in it (bento.rs).
    fn draw_tile(&self, cv: &mut Canvas, app: &App, rows: &[u16; 16]) {
        let bx = fp::b();
        let (x, y, w, h) = (layout::MARGIN, TILE_Y, TILE_W, TILE_H);
        fp::tile(cv, fp::bounds(x, y, w, h), bx.key);
        let style = fp::t().heading;
        let side = size::ICON_LG;
        let pic_x = x + w - layout::PAD_LG - side;
        cv.set_clip(cv.bounds().intersect(fp::bounds(x, y, pic_x - layout::SEAM - x, h)));
        self.f.label(cv, style, &app.name, x + layout::PAD_LG, y + (h - style.line) / 2.0, bx.ink_2);
        cv.set_clip(cv.bounds());
        if rows.iter().any(|r| *r != 0) {
            // the drawing as its own picture, under a name no application has
            look::wear(look::with_own_icon(look().settings.clone(), "own-preview", *rows));
            fp::picture(cv, "own-preview", 0, pic_x, y + ((h - side) / 2.0).round(), side, (Hold::End, Hold::Centre), bx.ink_2, None);
        }
    }
}

/// A key that cannot be pressed now: in the recess, its print the faintest ink.
fn off_key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, word: &str, glyph: Option<&str>) {
    let g = fp::g();
    fp::plate(cv, fp::bounds(x, y, w, h), g.recess);
    let large = h >= look().key;
    let style = if large { look().key_text() } else { fp::t().label };
    let side = if large { size::ICON_LG } else { size::ICON_SM };
    let text_w = f.width(style, word);
    let top = y + (h - style.line) / 2.0;
    match glyph {
        None => f.label(cv, style, word, x + (w - text_w) / 2.0, top, g.ink_4),
        Some(name) => {
            let left = x + (w - side - space::S8 - text_w) / 2.0;
            fp::icon(cv, name, left, y + (h - side) / 2.0, side, g.ink_4);
            f.label(cv, style, word, left + side + space::S8, top, g.ink_4);
        }
    }
}

/// A filled circle with a soft rim, at `alpha`.
fn disc(cv: &mut Canvas, cx: f32, cy: f32, r: f32, color: Color, alpha: f32) {
    if r <= 0.0 {
        return;
    }
    let (x0, x1) = ((cx - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32);
    let (y0, y1) = ((cy - r - 1.0).floor() as i32, (cy + r + 1.0).ceil() as i32);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let cover = (r - d + 0.5).clamp(0.0, 1.0);
            if cover > 0.0 {
                cv.blend(x, y, color, cover * alpha);
            }
        }
    }
}

fn main() {
    let mut screen = Screen::open().expect("display");
    let mut cv = screen.canvas();
    let events = violet::events().expect("input");
    let mut app = Icons::new();
    let mut active = true;
    let mut dirty = true;
    println!("pixels: ready");
    loop {
        dirty |= app.advance();
        if active && dirty {
            app.draw(&mut cv);
            screen.show_all(&cv);
            dirty = false;
        }
        let moving = app.moving();
        let next = if active && moving {
            match events.recv_timeout(Duration::from_millis(8)) {
                Ok(e) => Some(e),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            }
        } else {
            match events.recv() {
                Ok(e) => Some(e),
                Err(_) => return,
            }
        };
        let mut next = next;
        while let Some(e) = next {
            if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
                active = false;
            } else if e.focus_gained() {
                active = true;
                fp::refresh();
                app.read();
                dirty = true;
            } else if matches!(e.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP) && active {
                dirty |= app.touch(e.kind, e.x, e.y);
            }
            next = events.try_recv().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};

    fn catalog() -> &'static str {
        "settings\tSettings\nstore\tStore\nmusic\tMusic\nnotes\tNotes\nhome\tHome\npixels\tIcons\nhealth\tHealth\nweather\tWeather\n"
    }

    #[test]
    fn the_applications_stand_in_homes_order() {
        let ids: Vec<String> = applications(catalog()).into_iter().map(|a| a.id).collect();
        assert_eq!(ids, ["music", "notes", "health", "pixels", "store", "settings", "weather"]);
    }

    #[test]
    fn it_is_laid_out_as_the_reference_measures_it() {
        wear(settings_from(&[]));
        // handoff/screens/icons.json and icons-editor.json at 0.19
        assert_eq!((list_top(), ROW), (LIST_TOP, 64.0));
        assert_eq!((BOARD_Y, PLACE, FULL), (92.0, 20.0, 336.0));
        assert_eq!((TILE_Y, TILE_W, TILE_H), (432.0, 166.0, 48.0));
        let (x, y, w, h) = Icons::deck_key(1);
        assert!((x - 125.33).abs() < 0.01 && y == 655.0 && (w - 109.33).abs() < 0.01 && h == 48.0);
        assert_eq!(USE_Y, 707.0);
        let icons = Icons::new();
        let (sx, sy, sw, sh) = icons.system_key();
        assert!((sx - 280.77).abs() < 0.5 && sy == 44.0 && (sw - 67.23).abs() < 0.5 && sh == 32.0, "{sx} {sw}");
        assert_eq!((place_at(20.0, 100.0), place_at(339.9, 419.9), place_at(19.0, 100.0)), (Some(0), Some(255), None));
    }

    #[test]
    fn one_finger_draws_or_erases_by_the_first_place_and_leaves_no_gaps() {
        wear(settings_from(&[]));
        let app = App { id: "notes".into(), name: "Notes".into() };
        let mut e = Editor::new(0, &app);
        e.grid = Grid([false; N * N]);
        // a quick stroke across the first row of places: every place it passes is lit
        let row = BOARD_Y + BOARD_PAD + PLACE / 2.0;
        assert!(e.begin(20.0 + 1.0, row));
        e.follow(20.0 + 15.5 * PLACE, row);
        e.end();
        assert_eq!(e.grid.rows()[0], 0xffff);
        assert_eq!(e.history.len(), 1);
        // beginning on a lit place erases
        e.begin(20.0 + 5.5 * PLACE, row);
        e.follow(20.0 + 7.5 * PLACE, row);
        e.end();
        assert_eq!(e.grid.rows()[0], 0xffff & !(0b111 << 5));
        // with Mirror on the place opposite in the row follows
        e.mirror = true;
        e.begin(20.0 + 0.5 * PLACE, row + PLACE);
        e.end();
        assert_eq!(e.grid.rows()[1], 1 | 1 << 15);
        // Undo goes back one stroke; Clear puts all out and Undo brings it back
        e.undo();
        assert_eq!(e.grid.rows()[1], 0);
        let before = e.grid;
        e.clear();
        assert!(!e.grid.any());
        e.undo();
        assert_eq!(e.grid, before);
        // a stroke that changes nothing is no step
        let steps = e.history.len();
        e.begin(339.0, 419.0);
        e.end();
        e.begin(339.0, 419.0);
        e.end();
        assert_eq!(e.history.len(), steps + 2);
        // Undo keeps sixty strokes at most
        for _ in 0..80 {
            e.begin(339.0, 419.0);
            e.end();
        }
        assert_eq!(e.history.len(), UNDO);
    }

    #[test]
    fn the_editor_starts_from_the_picture_the_application_has_now() {
        let app = App { id: "notes".into(), name: "Notes".into() };
        wear(settings_from(&[("notesIcon", "nib")]));
        let system = Editor::new(0, &app);
        assert_eq!(system.grid.rows(), art::film("notes-nib").unwrap().1[0]);
        let mut mine = [0u16; 16];
        mine[3] = 0x0ff0;
        wear(look::with_own_icon(settings_from(&[]), "notes", mine));
        assert_eq!(Editor::new(0, &app).grid.rows(), mine);
        wear(settings_from(&[]));
    }
}
