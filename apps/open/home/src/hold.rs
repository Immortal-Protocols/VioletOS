//! (9 Dec) A long hold on a tile, in Studio (faceplate os/shell.js `holdMenu`, os/os.css
//! `.os-hold*`, `interactions.holdMenu`; reference owner-hold-menu): instead of edit mode, a black
//! menu by the tile. 268 wide, radius 27, 6 in; it grows from 0.92 of its size on a spring
//! (response 0.32, damping 0.78) about the middle of the tile's side it stands on, fading in over
//! 0.14 s, while the page dims (black 14 %, over 0.2 s); 8 from the tile, below it when it fits,
//! else above. The held tile grows to 1.03 of its size (with the press it still has while the
//! finger is down). First the sizes, as pictures of Home's four by two grid (Small 2 × 1, Square
//! 2 × 2, Wide 4 × 2; the part the tile would take lit, the rest at 25 %), the tile's own white
//! with black ink, the others #1C1C1C with white at 62 %; then rows 52 high: Rename, Edit Home,
//! Take it off Home, each with its small line picture at the right. (Open source is for the
//! owner's own applications: the phone has none yet.) Choosing, or touching beside it, closes it.
//!
//! What it costs: Home as it stood is kept (`base`) and the menu drawn once into a picture of its
//! own; a frame sets the base, the tile at its size, the dim and the menu at its size and
//! opacity, over the whole glass only while the dim changes, else over the menu and the tile.
use std::time::Instant;

use crate::bento::{Home, TileSize};
use crate::ui::State;
use violet::canvas::mix_w;
use violet::faceplate::{self as fp, spring::{self, Motion}, tokens, Typography};
use violet::{Canvas, Color, Rect, H, W};

/// `interactions.holdMenu` (the design's numbers; its scrim is os/os.css's black at 14 %, as the
/// reference picture has it).
pub const WIDTH: f32 = 268.0;
pub const FROM: f32 = 0.92;
const SPRING: tokens::Spring = spring::spring(0.32, 0.78);
pub const SCRIM: f32 = 0.14;
pub const GAP: f32 = 8.0;
/// the scrim's fade and the menu's (os.css: 200 ms and 140 ms); gone 240 ms after it closes
const SCRIM_S: f32 = 0.2;
const FADE_S: f32 = 0.14;
const GONE_S: f32 = 0.24;
/// the held tile (os.css `.os-held`: 1.03 on 260 ms)
const GROW: f32 = 1.03;
const GROW_SPRING: tokens::Spring = spring::spring(0.26, 0.78);
const PAD: f32 = 6.0;
const RADIUS: f32 = 27.0;
const SIZES_H: f32 = 67.0;
const SIZE_GAP: f32 = 4.0;
const ROW_H: f32 = 52.0;
const INNER_RADIUS: f32 = 21.0;
const CHOSEN: Color = 0xFFFFFFFF;
const OTHER: Color = 0xFF1C1C1C;
const PRESSED: Color = 0xFF262626;
/// white at 62 % on #1C1C1C, and its squares at a quarter of that
const OTHER_INK: Color = 0xFFA9A9A9;
const OTHER_DIM: Color = 0xFF3F3F3F;
/// black at 25 % on white
const CHOSEN_DIM: Color = 0xFFBFBFBF;
/// the rows' pictures: white at 80 % on black
const ROW_ICON: Color = 0xFFCCCCCC;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Size(TileSize),
    Rename,
    Edit,
    Remove,
}

const ROWS: [(Hit, &str); 3] = [(Hit::Rename, "Rename"), (Hit::Edit, "Edit Home"), (Hit::Remove, "Take it off Home")];
const SIZES: [(TileSize, &str); 3] = [(TileSize::Quarter, "Small"), (TileSize::Half, "Square"), (TileSize::Full, "Wide")];

pub struct Menu {
    /// the application held, and the tile's index in Home's list when it was held
    pub name: String,
    pub index: usize,
    /// the tile's box on the glass (device px)
    pub tile: Rect,
    /// the menu's box at rest (device px)
    pub at: Rect,
    /// the point it grows from (device px)
    origin: (f32, f32),
    /// the tile's size now (the chosen picture)
    pub size: TileSize,
    pub pressed: Option<Hit>,
    scale: Motion,
    press: Motion,
    grow: Motion,
    /// the finger that held is still down (the tile in its pressed tones)
    pub down: bool,
    /// the held tile is drawn over Home (not once its size was changed: the glide has it)
    pub tile_shown: bool,
    opened: Instant,
    closed: Option<Instant>,
    /// to close at this time (a size chosen: os/shell.js `setTimeout(closeHold, 260)`)
    close_at: Option<Instant>,
    /// what the scrim and the menu's opacity were when it began to close
    from: (f32, f32),
    sprite: Canvas,
    tile_plain: Canvas,
    tile_pressed: Canvas,
    /// Home as it stood, the held tile's box laid with the ground
    pub base: Canvas,
    pub drawn: Instant,
    /// the last frame drew the scrim as it now stays (the next can be the menu and tile alone)
    still_scrim: bool,
    /// what the last frame changed
    last: Rect,
}

/// The menu's box for a tile whose box is `tile` (device px): 8 from it, below it when it fits
/// (24 over the glass's foot), else above it (40 under the glass's top at least); its side the
/// tile's side of the screen. And whether it is below.
pub fn place(tile: Rect, rows: usize) -> (Rect, bool) {
    let (tx, ty, tw, th) = (tile.x0 as f32 / fp::SCALE, tile.y0 as f32 / fp::SCALE, tile.width() as f32 / fp::SCALE, tile.height() as f32 / fp::SCALE);
    let (sw, sh) = (W as f32 / fp::SCALE, H as f32 / fp::SCALE);
    let mh = height(rows);
    let left = (tx + if tx + tw / 2.0 > sw / 2.0 { tw - WIDTH } else { 0.0 }).min(sw - WIDTH - 8.0).max(8.0);
    let below = ty + th + GAP + mh < sh - 24.0;
    let top = if below { ty + th + GAP } else { (ty - GAP - mh).max(40.0) };
    (fp::bounds(left.round(), top.round(), WIDTH, mh), below)
}

fn height(rows: usize) -> f32 {
    PAD + SIZES_H + PAD + rows as f32 * ROW_H + PAD
}

impl Menu {
    /// The tile `i` of `s` was held: Home stands in `c` as it is (the tile pressed). `press`:
    /// its press as it is now (size and speed).
    pub fn open(home: &Home, s: &State, c: &Canvas, i: usize, press: (f32, f32), now: Instant) -> Option<Menu> {
        let tile = home.tile_rect(i)?;
        let cell = home.cell(i)?;
        let size = match (cell.width, cell.height) {
            (4, _) => TileSize::Full,
            (_, 1) => TileSize::Quarter,
            _ => TileSize::Half,
        };
        let (at, below) = place(tile, ROWS.len());
        let origin = ((tile.x0 + tile.x1) as f32 / 2.0, if below { at.y0 as f32 } else { at.y1 as f32 });
        let mut base = Canvas::new(c.w, c.h);
        base.copy_rows(c, 0, c.h as i32);
        base.fill(tile, fp::g().chassis);
        let mut scale = Motion::at(FROM);
        scale.to(1.0, 0.0);
        let mut pm = Motion::at(press.0);
        pm.to(crate::press::rest(tile), press.1);
        let mut grow = Motion::at(1.0);
        grow.to(GROW, 0.0);
        let mut m = Menu {
            name: s.apps[i].name.clone(),
            index: i,
            tile,
            at,
            origin,
            size,
            pressed: None,
            scale,
            press: pm,
            grow,
            down: true,
            tile_shown: true,
            opened: now,
            closed: None,
            close_at: None,
            from: (1.0, 1.0),
            sprite: Canvas::new(at.width() as usize, at.height() as usize),
            tile_plain: crate::press::sprite_of(home, s, i, tile, false)?,
            tile_pressed: crate::press::sprite_of(home, s, i, tile, true)?,
            base,
            drawn: now,
            still_scrim: false,
            last: Rect::new(0, 0, 0, 0),
        };
        m.paint(&home.fonts);
        Some(m)
    }

    /// The menu drawn anew into its picture (a size chosen, a row pressed).
    pub fn paint(&mut self, f: &Typography) {
        draw_menu(&mut self.sprite, f, self.size, self.pressed);
    }

    /// What a touch at (x, y) is on: a size, a row, or nothing of the menu (None).
    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        if !self.at.contains(x, y) || self.closed.is_some() {
            return None;
        }
        let (lx, ly) = ((x - self.at.x0) as f32 / fp::SCALE, (y - self.at.y0) as f32 / fp::SCALE);
        let inner = WIDTH - 2.0 * PAD;
        if (PAD..PAD + SIZES_H).contains(&ly) {
            let w = (inner - 2.0 * SIZE_GAP) / 3.0;
            let k = (((lx - PAD) / (w + SIZE_GAP)).floor().max(0.0) as usize).min(2);
            return Some(Hit::Size(SIZES[k].0));
        }
        let top = PAD + SIZES_H + PAD;
        if ly >= top {
            let k = ((ly - top) / ROW_H).floor() as usize;
            return ROWS.get(k).map(|r| r.0);
        }
        None
    }

    /// Inside the menu's box (a touch there that is on nothing does nothing).
    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.at.contains(x, y)
    }

    /// The finger that held lifted: the tile in its own tones, its press let go.
    pub fn release(&mut self) {
        self.down = false;
        self.press.aim(1.0);
    }

    /// Closes: the menu shrinks and fades, the dim goes, the tile comes back to its size.
    pub fn close(&mut self, now: Instant) {
        if self.closed.is_some() {
            return;
        }
        self.from = (self.scrim(now), self.opacity(now));
        self.closed = Some(now);
        self.scale.aim(FROM);
        self.grow.aim(1.0);
        self.press.aim(1.0);
        self.down = false;
        self.pressed = None;
        self.still_scrim = false;
    }

    pub fn closing(&self) -> bool {
        self.closed.is_some() || self.close_at.is_some()
    }

    /// Closes `after` seconds from `now`.
    pub fn close_after(&mut self, now: Instant, after: f32) {
        self.close_at = Some(now + std::time::Duration::from_secs_f32(after));
    }

    /// Closed and gone.
    pub fn gone(&self, now: Instant) -> bool {
        self.closed.is_some_and(|c| now.saturating_duration_since(c).as_secs_f32() >= GONE_S)
    }

    fn scrim(&self, now: Instant) -> f32 {
        match self.closed {
            Some(c) => self.from.0 * (1.0 - spring::ease(now.saturating_duration_since(c).as_secs_f32() / SCRIM_S)),
            None => spring::ease(now.saturating_duration_since(self.opened).as_secs_f32() / SCRIM_S),
        }
    }

    fn opacity(&self, now: Instant) -> f32 {
        match self.closed {
            Some(c) => self.from.1 * (1.0 - (now.saturating_duration_since(c).as_secs_f32() / FADE_S).min(1.0)),
            None => (now.saturating_duration_since(self.opened).as_secs_f32() / FADE_S).min(1.0),
        }
    }

    /// Something moves: a frame for every frame of the panel.
    pub fn animating(&self, now: Instant) -> bool {
        self.scale.moving()
            || (self.tile_shown && (self.press.moving() || self.grow.moving()))
            || self.closed.is_some()
            || self.close_at.is_some()
            || now.saturating_duration_since(self.opened).as_secs_f32() < SCRIM_S.max(FADE_S)
            || !self.still_scrim
    }

    /// The menu's box at its size of the moment (device px).
    fn scaled_at(&self) -> Rect {
        let k = self.scale.value;
        let (ox, oy) = self.origin;
        let f = |v: i32, o: f32| o + (v as f32 - o) * k;
        Rect::new(f(self.at.x0, ox).floor() as i32, f(self.at.y0, oy).floor() as i32, f(self.at.x1, ox).ceil() as i32 + 1, f(self.at.y1, oy).ceil() as i32 + 1)
    }

    fn tile_box(&self) -> Rect {
        let k = (self.press.value * self.grow.value).max(1.0);
        let (w, h) = (self.tile.width() as f32, self.tile.height() as f32);
        let (dx, dy) = (((k - 1.0) * w / 2.0).ceil() as i32 + 1, ((k - 1.0) * h / 2.0).ceil() as i32 + 1);
        self.tile.inset(-dx.max(dy))
    }

    /// The area the next frame changes (the whole glass while the dim changes).
    fn area(&self, now: Instant) -> Rect {
        let all = Rect::new(0, 0, W as i32, H as i32);
        let fading = self.closed.is_some() || now.saturating_duration_since(self.opened).as_secs_f32() < SCRIM_S || !self.still_scrim;
        if fading {
            return all;
        }
        let mut r = self.scaled_at().union(self.at);
        if self.tile_shown {
            r = r.union(self.tile_box());
        }
        r.intersect(all)
    }

    /// One frame into `c` at `now`; the area drawn.
    pub fn frame(&mut self, c: &mut Canvas, now: Instant) -> Rect {
        if self.close_at.is_some_and(|at| now >= at) {
            self.close_at = None;
            self.close(now);
        }
        self.scale.advance(now, &SPRING, 0.0005);
        self.press.advance(now, &tokens::spring::PRESS, 0.0005);
        self.grow.advance(now, &GROW_SPRING, 0.0005);
        // (and what the last frame drew: a menu a hair larger then leaves nothing behind)
        let area = self.area(now);
        let area = if self.last.is_empty() { area } else { area.union(self.last) };
        self.last = self.area(now);
        self.drawn = now;
        self.compose(c, area, now);
        let settled_scrim = self.closed.is_none() && now.saturating_duration_since(self.opened).as_secs_f32() >= SCRIM_S;
        self.still_scrim = settled_scrim;
        area
    }

    /// The menu as it stands into `c` within `area` (a size or row pressed redraws it at rest).
    pub fn compose(&self, c: &mut Canvas, area: Rect, now: Instant) {
        let area = area.intersect(c.bounds());
        if area.is_empty() {
            return;
        }
        c.reset_clip();
        for y in area.y0..area.y1 {
            let row = y as usize * c.w;
            c.px[row + area.x0 as usize..row + area.x1 as usize].copy_from_slice(&self.base.px[row + area.x0 as usize..row + area.x1 as usize]);
        }
        if self.tile_shown {
            let sprite = if self.down { &self.tile_pressed } else { &self.tile_plain };
            grown(c, sprite, self.tile, self.press.value * self.grow.value, fp::g().chassis, area);
        }
        let dim = (self.scrim(now) * SCRIM * 256.0).round() as u32;
        if dim > 0 {
            for y in area.y0..area.y1 {
                let row = y as usize * c.w;
                for p in &mut c.px[row + area.x0 as usize..row + area.x1 as usize] {
                    *p = mix_w(*p, 0xFF00_0000, dim);
                }
            }
        }
        let op = self.opacity(now);
        if op > 0.0 {
            self.lay_menu(c, area, op);
        }
    }

    /// The menu's picture at its size of the moment about `origin`, its round corners cut
    /// anew at that size, `op` of it over what is there.
    fn lay_menu(&self, c: &mut Canvas, area: Rect, op: f32) {
        let k = self.scale.value;
        let (ox, oy) = self.origin;
        let out = self.scaled_at().intersect(area);
        if out.is_empty() {
            return;
        }
        let (x0, y0) = (self.at.x0 as f32, self.at.y0 as f32);
        // the box at this size, in device px
        let (bx0, by0) = (ox + (x0 - ox) * k, oy + (y0 - oy) * k);
        let (bw, bh) = (self.at.width() as f32 * k, self.at.height() as f32 * k);
        let r = RADIUS * fp::SCALE * k;
        let (sw, sh) = (self.sprite.w as i32, self.sprite.h as i32);
        let exact = (k - 1.0).abs() < 1e-4;
        for y in out.y0..out.y1 {
            let py = y as f32 + 0.5;
            let row = y as usize * c.w;
            // where this row falls in the picture, in 1/256 of a pixel
            let fy = (((py - oy) / k + oy - y0 - 0.5) * 256.0).round() as i32;
            let (sy, wy) = ((fy >> 8).clamp(0, sh - 1), (fy & 255) as u32);
            let sy1 = (sy + 1).min(sh - 1);
            for x in out.x0..out.x1 {
                let px = x as f32 + 0.5;
                let cov = round_cover(px - bx0, py - by0, bw, bh, r);
                if cov <= 0.0 {
                    continue;
                }
                let sample = if exact {
                    let sx = (x - self.at.x0).clamp(0, sw - 1);
                    self.sprite.px[(sy * sw + sx) as usize]
                } else {
                    let fx = (((px - ox) / k + ox - x0 - 0.5) * 256.0).round() as i32;
                    let (sx, wx) = ((fx >> 8).clamp(0, sw - 1), (fx & 255) as u32);
                    let sx1 = (sx + 1).min(sw - 1);
                    let g = |xx: i32, yy: i32| self.sprite.px[(yy * sw + xx) as usize];
                    mix_w(mix_w(g(sx, sy), g(sx1, sy), wx), mix_w(g(sx, sy1), g(sx1, sy1), wx), wy)
                };
                let w = (cov * op * 256.0).round() as u32;
                let i = row + x as usize;
                c.px[i] = if w >= 256 { sample | 0xFF00_0000 } else { mix_w(c.px[i], sample, w) };
            }
        }
    }
}

/// How much of a pixel whose middle is at (x, y) from a round box's top left corner the box
/// (w × h, corners `r`) covers.
fn round_cover(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let dx = (x - w / 2.0).abs() - (w / 2.0 - r);
    let dy = (y - h / 2.0).abs() - (h / 2.0 - r);
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    let d = outside + dx.max(dy).min(0.0) - r;
    (0.5 - d).clamp(0.0, 1.0)
}

/// `sprite` (a tile in its box `rect`) at `k` times its size about its middle, larger or smaller,
/// within `clip`; what falls outside it is `ground` (land.rs `scaled_in`, which only shrinks).
pub fn grown(out: &mut Canvas, sprite: &Canvas, rect: Rect, k: f32, ground: u32, clip: Rect) {
    let (w, h) = (sprite.w as i32, sprite.h as i32);
    if w == 0 || h == 0 {
        return;
    }
    let k = k.clamp(0.5, 1.5);
    let room = if k > 1.0 { (((k - 1.0) * w.max(h) as f32) / 2.0).ceil() as i32 + 1 } else { 0 };
    let area = rect.inset(-room).intersect(out.bounds()).intersect(clip);
    if area.is_empty() {
        return;
    }
    let at = |d: i32, size: i32| -> i32 {
        let c = size as f32 / 2.0;
        (((d as f32 + 0.5 - c) / k + c - 0.5) * 256.0).round() as i32
    };
    let cols: Vec<i32> = (area.x0..area.x1).map(|x| at(x - rect.x0, w)).collect();
    let px = |sx: i32, sy: i32| -> u32 {
        if sx < 0 || sy < 0 || sx >= w || sy >= h { ground } else { sprite.px[(sy * w + sx) as usize] }
    };
    for y in area.y0..area.y1 {
        let fy = at(y - rect.y0, h);
        let (sy, wy) = (fy >> 8, (fy & 255) as u32);
        let row = y as usize * out.w;
        for (n, x) in (area.x0..area.x1).enumerate() {
            let fx = cols[n];
            let (sx, wx) = (fx >> 8, (fx & 255) as u32);
            let top = mix_w(px(sx, sy), px(sx + 1, sy), wx);
            let bottom = mix_w(px(sx, sy + 1), px(sx + 1, sy + 1), wx);
            out.px[row + x as usize] = mix_w(top, bottom, wy);
        }
    }
}

/// Home's grid as a picture (os/shell.js `gridPic`): four by two squares of 8, 11 apart, the part
/// a tile of `size` takes in `lit`, the rest in `dim`, its top left at (x, y) (points).
fn grid_pic(c: &mut Canvas, x: f32, y: f32, size: TileSize, lit: Color, dim: Color) {
    let (w, h) = size.modules();
    for r in 0..2 {
        for col in 0..4 {
            let on = col < w && r < h;
            c.round_rect(fp::bounds(x + col as f32 * 11.0, y + r as f32 * 11.0, 8.0, 8.0), 2.0 * fp::SCALE, if on { lit } else { dim });
        }
    }
}

/// The rows' pictures (os/shell.js: 24 × 24, a line 1.6 with round ends, drawn 18 across): a pen,
/// two lines, a cross.
fn row_icon(c: &mut Canvas, hit: Hit, x: f32, y: f32) {
    let s = 18.0 / 24.0;
    let p = |px: f32, py: f32| ((x + px * s) * fp::SCALE, (y + py * s) * fp::SCALE);
    let width = 1.6 * s * fp::SCALE;
    let mut seg = |a: (f32, f32), b: (f32, f32)| {
        let (a, b) = (p(a.0, a.1), p(b.0, b.1));
        c.line(a.0, a.1, b.0, b.1, width, ROW_ICON);
    };
    match hit {
        Hit::Rename => {
            let pts = [(4.0, 20.0), (8.0, 20.0), (19.0, 9.0), (15.0, 5.0), (4.0, 16.0), (4.0, 20.0)];
            for w in pts.windows(2) {
                seg(w[0], w[1]);
            }
        }
        Hit::Edit => {
            seg((4.0, 8.0), (20.0, 8.0));
            seg((4.0, 16.0), (20.0, 16.0));
        }
        Hit::Remove => {
            seg((6.0, 6.0), (18.0, 18.0));
            seg((18.0, 6.0), (6.0, 18.0));
        }
        Hit::Size(_) => {}
    }
}

/// The menu at rest into `c` (its own picture, the menu's size, black where the menu is):
/// `size` the tile's size now, `pressed` what a finger is on.
pub fn draw_menu(c: &mut Canvas, f: &Typography, size: TileSize, pressed: Option<Hit>) {
    let all = c.bounds();
    c.reset_clip();
    c.fill(all, 0xFF00_0000);
    let inner = WIDTH - 2.0 * PAD;
    let bw = (inner - 2.0 * SIZE_GAP) / 3.0;
    let label = fp::Style { size: 13.0, line: 16.0, tracking_em: -0.112 / 13.0, ..fp::t().body };
    for (k, (sz, word)) in SIZES.iter().enumerate() {
        let x = PAD + k as f32 * (bw + SIZE_GAP);
        let chosen = *sz == size;
        let fill = if pressed == Some(Hit::Size(*sz)) { PRESSED } else if chosen { CHOSEN } else { OTHER };
        c.round_rect(fp::bounds(x, PAD, bw, SIZES_H), INNER_RADIUS * fp::SCALE, fill);
        let (lit, dim, ink) = if chosen && fill == CHOSEN { (0xFF00_0000, CHOSEN_DIM, 0xFF00_0000) } else { (OTHER_INK, OTHER_DIM, OTHER_INK) };
        // (on a whole point, as the reference's browser sets the middle one: half a point down)
        grid_pic(c, (x + (bw - 41.0) / 2.0 - 0.1).round(), PAD + 14.0, *sz, lit, dim);
        f.label_mid(c, label, word, x, x + bw, PAD + 14.0 + 19.0 + 8.0, ink);
    }
    let words = fp::Style { size: 15.0, line: 20.0, tracking_em: -0.112 / 15.0, ..fp::t().body };
    let mut y = PAD + SIZES_H + PAD;
    for (hit, word) in ROWS {
        if pressed == Some(hit) {
            c.round_rect(fp::bounds(PAD, y, inner, ROW_H), INNER_RADIUS * fp::SCALE, PRESSED);
        }
        f.label(c, words, word, PAD + 20.0, y + (ROW_H - 20.0) / 2.0, 0xFFFF_FFFF);
        row_icon(c, hit, PAD + inner - 18.0 - 18.0, y + (ROW_H - 18.0) / 2.0);
        y += ROW_H;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Under Recorder (182, 210, 166 × 166), the menu stands 8 below it at its right edge, 268
    /// wide and 241 high (owner-hold-menu.json: 80, 384, 268 × 241); near the foot it goes above.
    #[test]
    fn the_menu_stands_by_the_tile() {
        let (r, below) = place(fp::bounds(182.0, 210.0, 166.0, 166.0), 3);
        assert!(below);
        assert_eq!(r, fp::bounds(80.0, 384.0, 268.0, 241.0));
        let (r, below) = place(fp::bounds(12.0, 635.0, 166.0, 81.0), 3);
        assert!(!below);
        assert_eq!((r.x0, r.y1), (fp::px(12.0), fp::px(635.0 - 8.0)));
    }

    #[test]
    fn a_rounded_box_covers_its_inside_and_not_its_corners() {
        assert_eq!(round_cover(50.0, 50.0, 100.0, 100.0, 20.0), 1.0);
        assert_eq!(round_cover(0.5, 0.5, 100.0, 100.0, 20.0), 0.0);
        assert_eq!(round_cover(50.0, 0.5, 100.0, 100.0, 20.0), 1.0);
        assert_eq!(round_cover(50.0, -0.5, 100.0, 100.0, 20.0), 0.0);
    }
}
