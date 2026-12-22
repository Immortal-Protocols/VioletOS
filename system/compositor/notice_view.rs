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
    // The Agent header is fixed. Use this slot for its outgoing phase.
    title_or_prior: Line,
    summary: Line,
    same_line: bool,
    pub(super) margin: u32,
    playback: bool,
    offer: bool,
    agent: bool,
    pub folding: bool,
    mark: u32,
    prior_mark: u32,
    changed: u64,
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
        let agent = offer || note.kind == super::NOTICE_AGENT;
        let mut out = Self { large, offer, agent, live, playback: note.kind == super::NOTICE_PLAYBACK, ..Self::default() };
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
        if !agent { out.title_or_prior = Line::fit(string(&name), room, true, true); }
        let mut body = string(&note.text);
        // One readable line at rest. A downloaded app always keeps its
        // origin, even if it supplies a misleading activity label.
        let brief = if note.installed { string(&name) } else if offer { b"App ready" } else { body };
        let chrome = if live || agent { 128 } else { 194 };
        out.summary = Line::fit(brief, RIGHT - LEFT - chrome, large, true);
        let text_width = width(out.summary.text(), large);
        let w = (text_width + chrome).clamp(246, RIGHT - LEFT);
        // Centre the complete group (40px mark, 22px space, label).
        out.mark = (W - text_width - 62) / 2 + 20;
        // One consistent compact width for all short Agent phases.
        out.margin = (W - if agent { w.max(if large { 350 } else { 302 }) } else { w }) / 2;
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
        if self.agent { return if self.large { 104 } else { 88 }; }
        if self.large { 104 } else if self.live { 88 } else { 96 }
    }
    fn header(&self) -> u32 {
        if self.large { 152 } else { 140 }
    }
    fn buttons(&self) -> u32 {
        self.header() + self.leading() * self.n.saturating_sub(1)
    }
    fn key(&self) -> u32 {
        if self.large { 126 } else if self.agent { 120 } else { KEY }
    }
    fn pad(&self) -> u32 { if self.agent { 36 } else { PAD } }
    pub fn from_job(&mut self, old: &Self, now: u64) {
        self.title_or_prior = old.summary;
        self.prior_mark = old.mark;
        self.changed = now;
    }
    pub(super) fn fold(&mut self, job: &super::Note) {
        self.folding = true;
        let next = Self::new(job);
        self.summary = next.summary;
        self.mark = next.mark;
        self.changed = 0;
    }
    pub fn working(&self) -> bool { self.agent && !self.offer }
    pub fn extra(&self) -> u32 {
        self.buttons() + self.key() + self.pad() - self.compact()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Frame {
    pub rect: Rect,
    opacity: u32,
    inset: u32,
    reveal: u32,
    pub layout: Layout,
    // Continuous contour, independent of the enclosing damage rectangle.
    side: f32,
    bottom: f32,
    phase: f32,
    content: u32,
    change: u32,
    pressed: Target,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            rect: Rect::default(),
            opacity: 0,
            inset: 0,
            reveal: 0,
            layout: Layout::default(), side: 0., bottom: 0., phase: 0., content: 0, change: 0,
            pressed: Target::Outside,
        }
    }
}

impl Frame {
    pub fn new(layout: Layout, motion: &super::motion::Motion, now: u64, reduce: bool) -> Self {
        if layout.agent {
            let compact = layout.compact() as f32;
            let t = motion.progress();
            let dy = motion.translation();
            let away = (-dy / (compact + t * layout.extra() as f32 + 8.)).clamp(0., 1.);
            let amount = 1. - away;
            let reveal = t * smooth(amount);
            // Expand out from the middle. Keep the baseline fixed on entry
            // and withdrawal so the type never chases the last pixel.
            let u = 1. - reveal;
            let width = 1. - u * u * u;
            let rest = layout.margin as f32;
            let edge = rest - (rest - 40.) * width;
            let side = edge + (W as f32 * 0.5 - 72. - edge) * away * away;
            let top = TOP + (dy.max(0.) + 0.5) as u32;
            let bottom = top as f32 + compact * (1. - 0.65 * away) + layout.extra() as f32 * reveal;
            let opacity = (smooth(amount * 2.2) * 256.) as u32;
            let content = (smooth(1. - away * 2.6) * 256.) as u32;
            let change = if reduce || layout.changed == 0 { 256 } else {
                (now.saturating_sub(layout.changed) / 860_000).min(256) as u32
            };
            let x = side as u32;
            let rect = if opacity == 0 { Rect::default() } else {
                Rect::new(x, top, W - x, (bottom + 0.999) as u32)
            };
            return Self {
                layout, rect, side, bottom, opacity, content, change, inset: 0, reveal: (reveal * 256. + 0.5) as u32,
                pressed: motion.pressed(),
                phase: if reduce || reveal >= 1. || (layout.offer && !layout.folding && layout.changed == 0) { 0. } else {
                    (now % 2_400_000_000) as f32 * (core::f32::consts::TAU / 2_400_000_000.)
                },
            };
        }
        let extra = motion.extra();
        let height = layout.compact() + extra;
        let offset = motion.offset();
        let up = (-offset).max(0) as u32;
        let top = TOP + offset.max(0) as u32 - up.min(CLEARANCE);
        let reveal = extra * 256 / layout.extra();
        // Width leads height, as in the compact-to-expanded reference.
        // Keep a little elastic travel past the final width.
        let spread = reveal + reveal * 256u32.saturating_sub(reveal) / 512;
        let rest = layout.margin;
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
            opacity, side: 0., bottom: 0., phase: 0., content: 0, change: 0,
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
        let pad = self.layout.pad();
        let room = self.rect.y1.saturating_sub(y + pad).min(key);
        if self.layout.agent {
            // Both keys have one stable position. Reveal their ink as a pair
            // once there is enough room, without stretching the labels.
            let share = (smooth((room as f32 - 62.) / (key - 62) as f32) * 256.) as u32;
            let left = if first { 40 + pad } else { W / 2 + GAP / 2 };
            let right = if first { W / 2 - GAP / 2 } else { W - 40 - pad };
            let d = (key - room) / 2;
            return (Rect::new(left, y + d, right, y + key - d), share);
        }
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
        let tile = if self.pressed == Target::Body { DOWN } else { TILE };
        if l.agent {
            contour(p, y, self.side, self.rect.y0 as f32, W as f32 - self.side, self.bottom,
                56., self.opacity, tile);
        } else {
            contour(p, y, self.rect.x0 as f32, self.rect.y0 as f32, self.rect.x1 as f32,
                self.rect.y1 as f32, radius as f32, self.opacity, tile);
        }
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
        if l.agent {
            let q = progress as f32 / 256.;
            let at = smooth(q * 1.28);
            let base = self.rect.y0 as f32;
            let alpha = self.content;
            // Use the same curve as the left edge. The mark keeps its
            // breathing room even if a drag stops halfway through.
            let f = smooth(self.change as f32 / 256.);
            let centre = l.prior_mark as f32 * (1. - f) + l.mark as f32 * f;
            let u = 1. - q;
            let cx = 102. + (centre - 102.) * u * u * u;
            let cy = base + (l.compact() as f32 + (l.header() - l.compact()) as f32 * at) * 0.5;
            let short = smooth(1. - q * 1.76);
            let long = smooth((125. - cx) / 18.);
            let fade = (long * alpha as f32) as u32;
            // Keep type pinned to each endpoint. Only the mark travels.
            if short > 0. && alpha > 0 {
                let pending = self.change < 128;
                let text = if pending { l.title_or_prior.text() } else { l.summary.text() };
                let weight = if l.offer { 1. } else { smooth((self.change as f32 - 128.).abs() / 128.) };
                let x = (if pending { l.prior_mark } else { l.mark }) + 42;
                let y = self.rect.y0 as i32 + l.compact() as i32 / 2 - 20;
                if x + width(text, l.large) <= self.rect.x1 - 6 {
                    label(p, (short * weight * alpha as f32) as u32, x, y, text, l.large, INK);
                }
            }
            dust(p, y, cx, cy, self.phase, u, alpha);
            if fade == 0 { return; }
            let top = (self.rect.y0 + l.header() / 2) as i32 - 42;
            label(p, fade, 148, top, b"Agent", true, INK);
            for (i, &(a, b)) in l.lines[..l.n as usize].iter().enumerate() {
                let at = top + 44 + (i as u32 * l.leading()) as i32;
                let f = smooth((self.bottom - at as f32 - 43.) / 28.);
                label(p, (f * fade as f32) as u32, 148, at, &l.body.as_flattened()[a as usize..b as usize], l.large, SUBTITLE);
            }
        } else {
            if let Some(rows) = &l.icon {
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
                label(p, detail, TEXT, top, l.title_or_prior.text(), true, INK);
                if l.count.len > 0 {
                    label(p, detail, TEXT + width(l.title_or_prior.text(), true) + 16, top + 2, l.count.text(), l.large, SOFT);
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
            contour(p, y, r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32,
                KEY_RADIUS as f32, self.opacity, ui::mix(tile, fill, alpha));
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

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Average coverage across four subrows. The straight edges and the arcs
// share the exact same boundary, including fractional positions at rest.
fn contour<B: Hardware>(p: &mut Pen<B>, y: u32, x0: f32, top: f32, x1: f32, bottom: f32,
                        radius: f32, opacity: u32, ink: u32) {
    let r = radius.min((bottom - top) * 0.5);
    let mut cuts = [0.; 4];
    let mut inside = 0;
    let mut outer = r;
    let mut inner = 0f32;
    for i in 0..4 {
        let line = y as f32 + i as f32 * 0.25 + 0.125;
        if line < top || line >= bottom { continue; }
        let d = (r - (line - top).min(bottom - line)).max(0.);
        let cut = if d > 0. { r - ui::sqrtf(r * r - d * d) } else { 0. };
        cuts[inside] = cut;
        inside += 1;
        inner = inner.max(cut);
        outer = outer.min(cut);
    }
    if inside == 0 { return; }
    let share = opacity * inside as u32;
    let a = (x0 + inner + 0.9999) as u32;
    let b = (x1 - inner) as u32;
    if let Some((_, row)) = p.span(y, a, b) {
        if share == 1024 { row.fill(ink); }
        else { for px in row { *px = ui::mix(*px, ink, share as f32 / 1024.); } }
    }
    for x in ((x0 + outer) as u32..a).chain(b..(x1 - outer + 0.9999) as u32) {
        let dx = (x as f32 + 1. - x0).min(x1 - x as f32);
        let coverage: f32 = cuts[..inside].iter().map(|cut| (dx - cut).clamp(0., 1.)).sum();
        if let Some(pixel) = p.px(x as i32, y as i32) {
            *pixel = ui::mix(*pixel, ink, coverage * opacity as f32 / 1024.);
        }
    }
}

// Studio Agent's dust at header scale. Hold the points on their own
// centres and move only their luminance, so a slow turn cannot alias.
fn dust<B: Hardware>(p: &mut Pen<B>, y: u32, cx: f32, cy: f32, phase: f32, amount: f32, opacity: u32) {
    let dy = y as f32 + 0.5 - cy;
    if dy.abs() > 21. || opacity == 0 { return; }
    for i in 0..20 {
        let theta = (core::f32::consts::TAU / 20.) * i as f32;
        let d = dy - ui::sinf(theta) * 18.;
        if d.abs() >= 2.2 { continue; }
        let x = cx + ui::sinf(theta + core::f32::consts::FRAC_PI_2) * 18.;
        let strength = 0.72 + 0.28 * amount * ui::sinf(theta - phase);
        for px in x as i32 - 2..=x as i32 + 2 {
            let dx = px as f32 + 0.5 - x;
            let a = (2.05 - ui::sqrtf(dx * dx + d * d)).clamp(0., 1.);
            if let Some(pixel) = p.px(px, y as i32) {
                *pixel = ui::mix(*pixel, INK, a * strength * opacity as f32 / 256.);
            }
        }
    }
}
