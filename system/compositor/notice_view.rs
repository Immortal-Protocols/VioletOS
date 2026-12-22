//! Studio alert geometry, hit regions and paint. The hand and the timer never
//! reason about pixels here. A single presentation frame drives paint and hit testing.
use super::motion::Target;
use super::{ui, Hardware, Pen, Rect, BAND_H, W};
#[cfg(any(band_over_app, target_pointer_width = "64"))]
use ui::prompt_type;

// The system plate uses inverse Studio ink. Art, type and disclosure
// share a single surface, distinct from the underlying app's grey tiles.
const TILE: u32 = 0xff111111;
const DOWN: u32 = 0xff272727;
const INK: u32 = 0xffffffff;
const SOFT: u32 = 0xffbcbcbc;
const SUBTITLE: u32 = 0xffdddddd;
const KEY_INK: u32 = 0xff101010;
const DISCLOSURE: u32 = 112;
// The top edge never crosses the trusted band.
const CLEARANCE: u32 = 16;
const TOP: u32 = BAND_H + CLEARANCE;
// Match the Studio foot and Notes rows. The inner and outer bottom
// arcs share a centre, including when the actions stack.
const LEFT: u32 = 24;
const RIGHT: u32 = W - LEFT;
const TEXT: u32 = LEFT + 116;
const ROW_RADIUS: u32 = 66;
const KEY_RADIUS: u32 = 38;
const KEY: u32 = 112;
const PAD: u32 = ROW_RADIUS - KEY_RADIUS;
const GAP: u32 = 16;

#[derive(Clone, Copy, Default, PartialEq)]
struct Line {
    bytes: [u8; 32],
    len: usize,
}
impl Line {
    fn fit(text: &[u8], max: u32, big: bool, last: bool) -> Self {
        let mut line = Self::default();
        let mut n = 0;
        while n < text.len().min(32) && width(&text[..=n], big) <= max {
            n += 1;
        }
        if n < text.len() && !last {
            if let Some(space) = text[..n].iter().rposition(|b| *b == b' ') {
                n = space.max(1);
            }
        }
        line.bytes[..n].copy_from_slice(&text[..n]);
        if n < text.len() && last {
            while n > 0 && (n > 29 || width(&text[..n], big) + width(b"...", big) > max) {
                n -= 1;
            }
            line.bytes[n..n + 3].copy_from_slice(b"...");
            n += 3;
        }
        line.len = n;
        line
    }
    fn text(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

#[cfg(any(band_over_app, target_pointer_width = "64"))]
fn face(big: bool) -> prompt_type::Face {
    if big { prompt_type::face(0).narrow(973) } else { prompt_type::face(1).narrow(983) }
}

fn width(text: &[u8], big: bool) -> u32 {
    #[cfg(any(band_over_app, target_pointer_width = "64"))]
    {
        face(big).width(text).div_ceil(16)
    }
    #[cfg(not(any(band_over_app, target_pointer_width = "64")))]
    {
        text.len() as u32 * if big { 30 } else { 24 }
    }
}

fn label<B: Hardware>(p: &mut Pen<B>, share: u32, x: u32, top: i32, text: &[u8], big: bool, ink: u32) {
    if top >= p.clip.y1 as i32 || top + 46 <= p.clip.y0 as i32 {
        return;
    }
    #[cfg(any(band_over_app, target_pointer_width = "64"))]
    face(big).print(p, x as i32 * 16, top.max(0) as u32, text, ink, share);
    #[cfg(not(any(band_over_app, target_pointer_width = "64")))]
    if share >= 128 { p.text(x, (top + 6).max(0) as u32, text, if big { 5 } else { 4 }, ink); }
}

fn string(bytes: &[u8]) -> &[u8] {
    bytes.split(|b| *b == 0).next().unwrap_or_default()
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Layout {
    title: Line,
    summary: Line,
    same_line: bool,
    pub(super) margin: u32,
    playback: bool,
    offer: bool,
    live: bool,
    count: Line,
    // Text has an 80-byte budget across all lines. Keep offsets into a
    // single copy, including space for a possible final ellipsis.
    body: [[u8; 28]; 3],
    lines: [(u8, u8); 8],
    n: u32,
    icon: Option<[[u8; 3]; 24]>,
    initial: u8,
    large: bool,
}

impl Layout {
    pub(super) fn new(note: &super::Note) -> Self {
        let large = note.large;
        let offer = note.kind == super::NOTICE_OFFER;
        let live = note.kind != 0 && !offer;
        let mut out = Self { large, offer, live, playback: note.kind == super::NOTICE_PLAYBACK, ..Self::default() };
        let mut name = [0; 30];
        let prefix: &[u8] = if note.installed { b"Installed " } else { b"" };
        name[..prefix.len()].copy_from_slice(prefix);
        name[prefix.len()..prefix.len() + 20].copy_from_slice(&note.title);
        out.initial = note.title[0];
        if note.has_mark {
            out.icon = Some(note.mark);
        }
        if note.count > 1 {
            let mut digits = [0; 20];
            let n = super::trusted::dec(note.count as u64, &mut digits);
            let mut count = [0; 7];
            count[..n.len()].copy_from_slice(n);
            count[n.len()..n.len() + 4].copy_from_slice(b" new");
            out.count = Line::fit(string(&count), 180, large, true);
        }
        let room = RIGHT - TEXT - DISCLOSURE - 20 - width(out.count.text(), large);
        out.title = Line::fit(string(&name), room, true, true);
        let mut body = string(&note.text);
        // One readable line at rest. A downloaded app always keeps its
        // origin, even if it supplies a misleading activity label.
        let brief = if note.installed { string(&name) } else if offer { b"App ready" } else { body };
        let chrome = if live { 128 } else { 194 };
        out.summary = Line::fit(brief, RIGHT - LEFT - chrome, large, true);
        let w = (width(out.summary.text(), large) + chrome).clamp(246, RIGHT - LEFT);
        out.margin = (W - w) / 2;
        let mut end = 0;
        for i in 0..out.lines.len() {
            if body.is_empty() {
                break;
            }
            // Reserve an ellipsis on line one. Its words never reflow during a hold.
            let room = RIGHT - TEXT - if i == 0 { DISCLOSURE } else { 36 };
            let ellipsis = if i == 0 && width(body, large) > room { width(b"...", large) } else { 0 };
            let line = Line::fit(body, room - ellipsis, large, i == out.lines.len() - 1);
            let start = end;
            end += line.len;
            out.body.as_flattened_mut()[start..end].copy_from_slice(line.text());
            out.lines[i] = (start as u8, end as u8);
            out.n += 1;
            body = &body[line.len.min(body.len())..];
            while body.first() == Some(&b' ') {
                body = &body[1..];
            }
        }
        out.same_line = out.n == 1 && out.summary.text() == &out.body.as_flattened()[..end];
        out
    }
    fn leading(&self) -> u32 {
        if self.large {
            46
        } else {
            40
        }
    }
    pub fn compact(&self) -> u32 {
        if self.large { 104 } else if self.live { 88 } else { 96 }
    }
    fn header(&self) -> u32 {
        if self.large { 152 } else { 140 }
    }
    fn buttons(&self) -> u32 {
        self.header() + self.leading() * self.n.saturating_sub(1)
    }
    fn key(&self) -> u32 {
        if self.large { 126 } else { KEY }
    }
    pub fn extra(&self) -> u32 {
        self.buttons() + self.key() + PAD - self.compact()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Frame {
    pub rect: Rect,
    opacity: u32,
    inset: u32,
    reveal: u32,
    pub layout: Layout,
    pressed: Target,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            rect: Rect::default(),
            opacity: 0,
            inset: 0,
            reveal: 0,
            layout: Layout::default(),
            pressed: Target::Outside,
        }
    }
}

impl Frame {
    pub fn new(layout: Layout, motion: &super::motion::Motion) -> Self {
        let extra = motion.extra();
        let height = layout.compact() + extra;
        let offset = motion.offset();
        let up = (-offset).max(0) as u32;
        let top = TOP + offset.max(0) as u32 - up.min(CLEARANCE);
        let reveal = extra * 256 / layout.extra();
        // Width leads height, as in the compact-to-expanded reference.
        // Keep a little elastic travel past the final width.
        let spread = reveal + reveal * 256u32.saturating_sub(reveal) / 512;
        let rest = (layout.margin as i32 + motion.adjustment()).clamp(LEFT as i32, 238) as u32;
        let margin = rest - (rest - LEFT) * spread / 256;
        let fraction = (up * 256 / (height + 8)).min(256);
        let inset = fraction * 22 / 256 + motion.press() / 64;
        let x = margin + (W / 2 - margin - 76) * fraction / 256 + motion.press() / 48;
        // Avoid ghost text on a small upward drag or a half-pressed card.
        let opacity = 256 - (fraction.saturating_sub(68) * 256 / 188);
        Self {
            rect: if opacity == 0 { Rect::default() } else {
                Rect::new(x, top, W - x, top + height - inset)
            },
            opacity,
            inset,
            reveal,
            layout,
            pressed: motion.pressed(),
        }
    }

    /// Keys grow from their centres and lighten into view only once there
    /// is room for a complete key. The label and the hit target travel with it.
    fn button(&self, target: Target) -> (Rect, u32) {
        let first = target == Target::Open;
        let key = self.layout.key();
        let y = self.rect.y0 + self.layout.buttons() - self.inset;
        let room = self.rect.y1.saturating_sub(y + PAD).min(key);
        let share = (room.saturating_sub(54) * 256) / (key - 54);
        let inset = (256 - share) * 4 / 256 + if self.pressed == target { 4 } else { 0 };
        let left = if first { self.rect.x0 + PAD } else { W / 2 + GAP / 2 };
        let right = if !first { self.rect.x1 - PAD } else { W / 2 - GAP / 2 };
        let dy = inset / 2;
        (Rect::new(left + inset, y + dy, right - inset, y + room.saturating_sub(dy)), share)
    }
    pub fn hit(&self, x: i32, y: i32) -> Target {
        if !self.rect.contains(x, y) {
            return Target::Outside;
        }
        if (self.layout.offer || (!self.layout.live && x >= (self.rect.x1 - DISCLOSURE) as i32))
            && y < (self.rect.y0 + self.layout.header().min(self.rect.y1 - self.rect.y0) - self.inset) as i32 {
            return Target::Toggle;
        }
        for t in [Target::Open, Target::Dismiss] {
            let (r, share) = self.button(t);
            if share >= 192 && r.contains(x, y) {
                return t;
            }
        }
        if y >= (self.rect.y0 + self.layout.buttons() - self.inset) as i32 {
            Target::Outside
        } else if self.layout.offer { Target::Toggle } else { Target::Body }
    }

    pub fn row<B: Hardware>(&self, p: &mut Pen<B>, y: u32) {
        if y < self.rect.y0 || y >= self.rect.y1 { return; }
        let l = &self.layout;
        let height = self.rect.y1 - self.rect.y0;
        let radius = (height / 2).min(ROW_RADIUS);
        let dy = y - self.rect.y0;
        let tile = if self.pressed == Target::Body { DOWN } else { TILE };
        round_row(p, self.opacity, y, self.rect.x0, self.rect.x1, dy, height, radius, tile);
        let progress = self.reveal.min(256);
        let header = (l.compact() + (l.header() - l.compact()) * progress / 256) - self.inset;
        let mid = self.rect.y0 + header / 2;
        let top = mid as i32 - 42;
        let iy = y as i32 - mid as i32;
        let icon_mid = self.rect.x0 + 48 + 16 * progress / 256;
        let expanded = (progress.saturating_sub(140) * 256 / 82).min(256);
        let opacity = self.opacity * (self.opacity.saturating_sub(152) * 256 / 104) / 256;
        let detail = expanded * opacity / 256;
        if opacity == 0 { return; }
        if l.playback && l.icon.is_some() {
            // Studio app_line("music"): the record, label and spindle.
            // Rasterize the circles at panel scale to keep the rim smooth.
            if (-24..=24).contains(&iy) {
                for x in -24..=24 {
                    let d = ui::sqrtf((x * x + iy * iy) as f32);
                    let edge = (d - 21.).abs().min((d - 8.).abs()).min(d);
                    if edge < 2.5 {
                        if let Some(px) = p.px(icon_mid as i32 + x, y as i32) {
                            *px = ui::mix(*px, INK, (2.5 - edge).min(1.) * opacity as f32 / 256.);
                        }
                    }
                }
            }
        } else if let Some(rows) = &l.icon {
            // Interpolate between the 24 mask sample centres. Decode two
            // scanlines once, then sharpen the coverage ramp for thin ink.
            if (-29..29).contains(&iy) {
                let fy = (iy + 29) as u32 * 2;
                let row = |v: u32| {
                    let [lo, mid, hi] = rows[v as usize];
                    u32::from_le_bytes([lo, mid, hi, 0])
                };
                let (above, below) = (row(fy / 5), row(fy / 5 + 1));
                if let Some((start, pixels)) = p.span(y, icon_mid - 29, icon_mid + 29) {
                    for (i, px) in pixels.iter_mut().enumerate() {
                        let fx = (start + i as u32 + 29 - icon_mid) * 2;
                        let (a, b) = (fx % 5, fy % 5);
                        let at = |r: u32| {
                            let bits = r >> (fx / 5);
                            (bits & 1) * (5 - a) + ((bits >> 1) & 1) * a
                        };
                        let cover = (at(above) * (5 - b) + at(below) * b).saturating_sub(6).min(13);
                        if cover != 0 { *px = ui::mix(*px, INK, (cover * opacity) as f32 / 3328.); }
                    }
                }
            }
        } else if l.initial != 0 {
            let initial = &[l.initial];
            label(p, self.opacity, icon_mid - width(initial, true) / 2, mid as i32 - 22, initial, true, INK);
        }
        // A short message is one moving line, never two overlapping
        // copies. When wrapping changes the words, finish fading the
        // short version before the complete lines come into view.
        let brief = if l.same_line { 256 } else { (140u32.saturating_sub(progress) * 4).min(256) };
        if brief > 0 {
            let x = self.rect.x0 + 88 + (TEXT - LEFT - 88) * progress / 256;
            let y = mid as i32 - 20 + (22 * progress / 256) as i32;
            if x + width(l.summary.text(), l.large) < self.rect.x1 - 14 {
                label(p, brief * opacity / 256, x, y, l.summary.text(), l.large,
                    ui::mix(INK, SUBTITLE, progress as f32 / 256.));
            }
        }
        if detail > 0 {
            label(p, detail, TEXT, top, l.title.text(), true, INK);
            if l.count.len > 0 {
                label(p, detail, TEXT + width(l.title.text(), true) + 16, top + 2, l.count.text(), l.large, SOFT);
            }
        }
        // The chevron rotates through a horizontal line with the live reveal.
        if !l.live && (-12..=12).contains(&iy) {
            let turn = 1. - 2. * progress as f32 / 256.;
            let colour = if self.pressed == Target::Toggle { INK } else { SOFT };
            // Distance to the two segments gives the same round end caps
            // and line weight throughout the turn.
            for x in -14i32..=14 {
                let (dx, dy) = (x.abs() as f32, iy as f32 - 5.5 * turn);
                let t = ((dx - dy * turn) / (1. + turn * turn)).clamp(0., 11.);
                let d = ui::sqrtf((dx - t) * (dx - t) + (dy + t * turn) * (dy + t * turn));
                let a = (2.25 - d).clamp(0., 1.) * self.opacity as f32 / 256.;
                if a > 0. {
                    if let Some(px) = p.px((self.rect.x1 - 52) as i32 + x, y as i32) {
                        *px = ui::mix(*px, colour, a);
                    }
                }
            }
        }
        let body = top + 44;
        let leading = l.leading();
        if detail == 0 { return; }
        for i in (l.same_line as u32)..l.n {
            let at = body + (i * leading) as i32;
            if y as i32 >= at && (y as i32) < at + leading as i32 {
                let (start, end) = l.lines[i as usize];
                let line = &l.body.as_flattened()[start as usize..end as usize];
                let t = (self.rect.y1 as i32 - at - leading as i32 - 8).max(0) as f32 / 32.;
                let ink = if i == 0 { SUBTITLE } else { ui::mix(tile, SUBTITLE, t) };
                label(p, detail, TEXT, at, line, l.large, ink);
            }
        }
        for t in [Target::Open, Target::Dismiss] {
            let (r, share) = self.button(t);
            if share == 0 || y < r.y0 || y >= r.y1 { continue; }
            let open = t == Target::Open;
            let alpha = share as f32 / 256.;
            let fill = match (open, self.pressed == t) {
                (true, true) => 0xffd0d0d0,
                (true, false) => INK,
                (false, true) => 0xff515151,
                _ => 0xff333333,
            };
            let h = r.y1 - r.y0;
            round_row(p, self.opacity, y, r.x0, r.x1, y - r.y0, h, KEY_RADIUS.min(h / 2), ui::mix(tile, fill, alpha));
            let text: &[u8] = match (open, l.offer, l.live) {
                (true, true, _) => b"Install",
                (false, true, _) => b"Later",
                (true, _, _) if l.playback => b"Pause",
                (true, _, _) => b"Open",
                (false, _, true) => b"Hide",
                _ => b"Dismiss",
            };
            let ink = ui::mix(tile, if open { KEY_INK } else { INK }, alpha);
            let mid = ((r.y0 + r.y1) / 2) as i32;
            // The prompt key atlas only contains consent vocabulary.
            label(p, self.opacity, (r.x0 + r.x1 - width(text, true)) / 2, mid - 22, text, true, ink);
        }
    }
}

fn round_row<B: Hardware>(p: &mut Pen<B>, opacity: u32, y: u32, left: u32, right: u32, dy: u32, height: u32, radius: u32, colour: u32) {
    let d = (radius as f32 - dy.min(height - 1 - dy) as f32 - 0.5).max(0.);
    let inset = radius as f32 - ui::sqrtf((radius * radius) as f32 - d * d);
    let dx = inset as u32;
    if let Some((_, row)) = p.span(y, left + dx + 1, right - dx - 1) {
        if opacity == 256 {
            row.fill(colour);
        } else {
            for pixel in row { *pixel = ui::mix(*pixel, colour, opacity as f32 / 256.); }
        }
    }
    for x in [left + dx, right - dx - 1] {
        if let Some(pixel) = p.px(x as i32, y as i32) {
            *pixel = ui::mix(*pixel, colour, (1.0 - (inset - dx as f32)) * opacity as f32 / 256.);
        }
    }
}
