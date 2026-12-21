//! Studio alert geometry, hit regions and paint. The hand and the timer never
//! reason about pixels here. A single presentation frame drives paint and hit testing.
use super::motion::Target;
use super::{ui, Hardware, Pen, Rect, BAND_H, W};
#[cfg(any(band_over_app, target_pointer_width = "64"))]
use ui::prompt_type;

// Keep the raised plate distinct from Studio fields (#e8) and rows (#f0).
const TILE: u32 = 0xffdedede;
const DOWN: u32 = 0xffcecece;
const INK: u32 = 0xff000000;
const SOFT: u32 = 0xff626262;
// At rest, leave 8 px of daylight before Studio’s search row at y=228.
const CLEARANCE: u32 = 16;
const TOP: u32 = BAND_H + CLEARANCE;
const LEFT: u32 = 40;
const RIGHT: u32 = W - LEFT;
const TEXT: u32 = LEFT + 134;
const KEY: u32 = 112;
const PAD: u32 = 20;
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
    count: Line,
    // Text has an 80-byte budget across all lines. Keep offsets into a
    // single copy, including space for a possible final ellipsis.
    body: [[u8; 28]; 3],
    lines: [(u8, u8); 8],
    n: u32,
    icon: Option<[[u8; 3]; 24]>,
    large: bool,
}

impl Layout {
    pub(super) fn new(note: &super::Note) -> Self {
        let large = note.large;
        let mut out = Self { large, ..Self::default() };
        let mut name = [0; 30];
        let prefix: &[u8] = if note.installed { b"Installed " } else { b"" };
        name[..prefix.len()].copy_from_slice(prefix);
        name[prefix.len()..prefix.len() + 20].copy_from_slice(&note.title);
        if note.has_mark {
            out.icon = Some(note.mark);
        }
        let mut digits = [0; 20];
        let trailing: &[u8] = if note.count > 1 {
            super::trusted::dec(note.count as u64, &mut digits)
        } else {
            b"now"
        };
        out.count = Line::fit(trailing, 100, large, true);
        out.title = Line::fit(string(&name), RIGHT - TEXT - 60 - width(trailing, large), true, true);
        let mut body = string(&note.text);
        let mut end = 0;
        for i in 0..out.lines.len() {
            if body.is_empty() {
                break;
            }
            // Reserve an ellipsis on line one. Its words never reflow during a hold.
            let room = RIGHT - TEXT - 34;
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
        if self.large {
            148
        } else {
            132
        }
    }
    fn buttons(&self) -> u32 {
        self.compact() + self.leading() * self.n.saturating_sub(1) + 8
    }
    pub fn extra(&self) -> u32 {
        self.buttons() + if self.large { KEY * 2 + GAP } else { KEY } + PAD - self.compact()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Frame {
    pub rect: Rect,
    opacity: u32,
    pub layout: Layout,
    pressed: Target,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            rect: Rect::default(),
            opacity: 0,
            layout: Layout::default(),
            pressed: Target::Outside,
        }
    }
}

impl Frame {
    pub fn new(layout: Layout, motion: &super::motion::Motion) -> Self {
        let height = layout.compact() + motion.extra();
        let offset = motion.offset();
        // Ease into the clearance below the camera. As upward travel
        // continues, fade the whole pill instead of wiping it at the band.
        let up = (-offset).max(0) as u32;
        let top = TOP + offset.max(0) as u32 - CLEARANCE * up / (CLEARANCE + up);
        let opacity = 256 - (up * 256 / (height + 8)).min(256);
        Self {
            rect: if opacity == 0 { Rect::default() } else { Rect::new(LEFT, top, RIGHT, top + height) },
            opacity,
            layout,
            pressed: motion.pressed(),
        }
    }

    /// Keys grow from their centres and lighten into view only once there
    /// is room for a complete key. The label and the hit target travel with it.
    fn button(&self, target: Target) -> (Rect, u32) {
        let first = target == Target::Open;
        let vertical = self.layout.large;
        let y = self.rect.y0 + self.layout.buttons() + if !first && vertical { KEY + GAP } else { 0 };
        let room = self.rect.y1.saturating_sub(y + PAD).min(KEY);
        let share = (room.saturating_sub(48) * 256) / (KEY - 48);
        let inset = (256 - share) * 12 / 256 + if self.pressed == target { 4 } else { 0 };
        let left = if vertical || first { LEFT + PAD } else { W / 2 + GAP / 2 };
        let right = if vertical || !first { RIGHT - PAD } else { W / 2 - GAP / 2 };
        let dy = inset / 2;
        (Rect::new(left + inset, y + dy, right - inset, y + room.saturating_sub(dy)), share)
    }
    pub fn hit(&self, x: i32, y: i32) -> Target {
        if !self.rect.contains(x, y) {
            return Target::Outside;
        }
        for t in [Target::Open, Target::Dismiss] {
            let (r, share) = self.button(t);
            if share >= 192 && r.contains(x, y) {
                return t;
            }
        }
        if y >= (self.rect.y0 + self.layout.buttons()) as i32 {
            Target::Outside
        } else {
            Target::Body
        }
    }

    pub fn row<B: Hardware>(&self, p: &mut Pen<B>, y: u32) {
        if y < self.rect.y0 || y >= self.rect.y1 { return; }
        let l = &self.layout;
        let height = self.rect.y1 - self.rect.y0;
        let added = height - l.compact();
        let radius = (l.compact() / 2).saturating_sub(added / 5).max(58);
        let dy = y - self.rect.y0;
        let tile = if self.pressed == Target::Body { DOWN } else { TILE };
        round_row(p, self.opacity, y, LEFT, RIGHT, dy, height, radius, tile);
        let mid = self.rect.y0 + l.compact() / 2;
        let top = mid as i32 - 42;
        let iy = y as i32 - mid as i32;
        if (-46..46).contains(&iy) {
            round_row(p, self.opacity, y, LEFT + 22, LEFT + 114, (iy + 46) as u32, 92, 28, 0xffffffff);
            if let Some(rows) = &l.icon {
                let i = (iy + 24) as usize;
                if i < 48 {
                    let row = &rows[i / 2];
                    for x in 0..24 {
                        if row[x / 8] & (1 << (x % 8)) != 0 {
                            let left = LEFT + 44 + 2 * x as u32;
                            if let Some((_, pixels)) = p.span(y, left, left + 2) {
                                for px in pixels { *px = ui::mix(*px, INK, self.opacity as f32 / 256.); }
                            }
                        }
                    }
                }
            } else {
                let initial = &l.title.text()[..l.title.len.min(1)];
                label(p, self.opacity, LEFT + 68 - width(initial, true) / 2, mid as i32 - 22, initial, true, INK);
            }
        }
        label(p, self.opacity, TEXT, top, l.title.text(), true, INK);
        label(p, self.opacity, RIGHT - 38 - width(l.count.text(), l.large), top + 2, l.count.text(), l.large, SOFT);
        let body = top + 44;
        let leading = l.leading();
        for i in 0..l.n {
            let at = body + (i * leading) as i32;
            if y as i32 >= at && (y as i32) < at + leading as i32 {
                let (start, end) = l.lines[i as usize];
                let line = &l.body.as_flattened()[start as usize..end as usize];
                let t = (self.rect.y1 as i32 - at - leading as i32 - 8).max(0) as f32 / 32.;
                let ink = if i == 0 { 0xff383838 } else { ui::mix(tile, 0xff383838, t) };
                label(p, self.opacity, TEXT, at, line, l.large, ink);
                if i == 0 && l.n > 1 && added < leading {
                    label(p, self.opacity, TEXT + width(line, l.large), at, b"...", l.large, ui::mix(ink, tile, added as f32 / leading as f32));
                }
            }
        }
        for t in [Target::Open, Target::Dismiss] {
            let (r, share) = self.button(t);
            if share == 0 || y < r.y0 || y >= r.y1 { continue; }
            let open = t == Target::Open;
            let alpha = share as f32 / 256.;
            let fill = match (open, self.pressed == t) {
                (true, true) => 0xff262626,
                (true, false) => INK,
                (false, true) => DOWN,
                _ => 0xffffffff,
            };
            let h = r.y1 - r.y0;
            round_row(p, self.opacity, y, r.x0, r.x1, y - r.y0, h, 38.min(h / 2), ui::mix(tile, fill, alpha));
            let text: &[u8] = if open { b"Open" } else { b"Dismiss" };
            let ink = ui::mix(tile, if open { 0xffffffff } else { INK }, alpha);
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
