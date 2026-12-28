//! Layout: block boxes, Flexbox (row/column/wrap/justify/align/gap),
//! inline-block boxes, unbreakable inline runs, list markers, responsive
//! non-crushing tables, interactive form controls, and async image slots.
//! Produces a display list in page coordinates (device pixels), link rects,
//! fragment anchors, image slots, and form controls, plus a single-call
//! `paint_page` renderer.
use std::cell::RefCell;
use std::collections::HashMap;

use crate::dom::{Document, Kind, DOCUMENT};
use crate::style::{Align, AlignItems, BorderSide, Dim, Display, FlexDirection, JustifyContent, Style, SCALE};
use violet::canvas::mix_w;
use violet::{mix, rgb, Canvas, Color, Fonts, Rect};

const MAX_LAYOUT_DEPTH: usize = 128;

#[derive(Debug)]
pub enum Item {
    Fill { r: Rect, color: Color },
    Text { x: i32, baseline: i32, text: String, size: f32, bold: bool, color: Color },
    Dot { cx: i32, cy: i32, radius: f32, color: Color },
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct ImageSlot {
    pub rect: Rect,
    pub src: String,
    pub alt: String,
    pub natural_width: i32,
    pub natural_height: i32,
    pub link: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Search,
    Password,
    Textarea,
    Submit,
    Button,
    Checkbox,
    Radio,
    Select,
}

#[derive(Clone, Debug)]
pub struct FormControl {
    pub rect: Rect,
    pub form_id: usize,
    pub form_action: String,
    pub form_method: String,
    pub name: String,
    pub kind: FieldKind,
    pub value: String,
    pub placeholder: String,
    pub hidden_inputs: Vec<(String, String)>,
}

pub struct Layout {
    pub items: Vec<Item>,
    pub links: Vec<(Rect, String)>,
    pub anchors: HashMap<String, i32>,
    pub images: Vec<ImageSlot>,
    pub forms: Vec<FormControl>,
    pub height: i32,
    pub background: Color,
    /// Optional border radius for `items[idx]` when it is an `Item::Fill`.
    pub round_radii: HashMap<usize, f32>,
    /// Mapping from placeholder `items[idx]` to `images[slot_idx]` for z-ordered image blitting.
    pub image_items: HashMap<usize, usize>,
    /// Mapping from box `items[idx]` to `forms[form_idx]` for live focused-input rendering.
    pub form_items: HashMap<usize, usize>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            links: Vec::new(),
            anchors: HashMap::new(),
            images: Vec::new(),
            forms: Vec::new(),
            height: 0,
            background: rgb(0xff, 0xff, 0xff),
            round_radii: HashMap::new(),
            image_items: HashMap::new(),
            form_items: HashMap::new(),
        }
    }
}

#[derive(Clone)]
struct FormContext {
    form_id: usize,
    action: String,
    method: String,
    hidden_inputs: Vec<(String, String)>,
}

enum Frag {
    Word { text: String, node: usize, link: Option<usize> },
    Image { width: i32, height: i32, node: usize, link: Option<usize> },
    InlineBox { node: usize, width: i32, link: Option<usize> },
    FormWidget { node: usize, width: i32, height: i32, kind: FieldKind, label: String, is_placeholder: bool },
    Space { node: usize, count: usize },
    Break,
}

struct Builder<'a> {
    d: &'a Document,
    styles: &'a [Style],
    fonts: &'a Fonts,
    has_block: Vec<bool>,
    measure_cache: RefCell<Vec<Option<(i32, i32)>>>,
    form_cache: HashMap<usize, FormContext>,
    next_form_id: usize,
    /// The bottom margin of the block just above, which the next block's top margin collapses with.
    margin: i32,
    /// Column widths of each table being laid out, by table node.
    columns: HashMap<usize, Vec<i32>>,
    /// Tables that had too many narrow columns and were switched to stacked mode.
    stacked_tables: HashMap<usize, bool>,
    out: Layout,
}

fn face(fonts: &Fonts, s: &Style) -> violet::Face {
    let size = s.font_size.round();
    if s.bold { fonts.bold(size) } else { fonts.regular(size) }
}

/// Paint a slice of `Layout` items between page rows `top..=bottom` shifted by `dy`,
/// rendering rounded fills, z-ordered decoded images (via `image_lookup`), and
/// optional live focused form text (`focused_form = Some((form_index, live_text))`).
pub fn paint_page<'a, F>(
    c: &mut Canvas,
    fonts: &Fonts,
    l: &Layout,
    mut image_lookup: F,
    focused_form: Option<(usize, &str)>,
    dy: i32,
    top: i32,
    bottom: i32,
) where
    F: FnMut(&str) -> Option<(u32, u32, &'a [u32])>,
{
    for (idx, item) in l.items.iter().enumerate() {
        match item {
            Item::Fill { r, color } => {
                if r.is_empty() || r.y1 < top || r.y0 > bottom {
                    continue;
                }
                let shifted = r.offset(0, dy);
                if let Some(&slot_idx) = l.image_items.get(&idx)
                    && let Some(slot) = l.images.get(slot_idx)
                {
                    if let Some((iw, ih, px)) = image_lookup(&slot.src) {
                        blit_slice(c, iw, ih, px, shifted);
                    } else {
                        c.round_rect(shifted, 6.0, *color);
                        if !slot.alt.is_empty() && shifted.width() >= 48 && shifted.height() >= 32 {
                            let f = fonts.regular(20.0);
                            let label = f.fit(&slot.alt, (shifted.width() - 16).max(8));
                            let base = shifted.y0 + (shifted.height() + f.ascent() - f.descent()) / 2;
                            f.draw(c, &label, shifted.x0 + 8, base, rgb(0x68, 0x64, 0x70));
                        }
                    }
                    continue;
                }
                if let Some(&radius) = l.round_radii.get(&idx)
                    && radius > 0.5
                {
                    c.round_rect(shifted, radius, *color);
                } else {
                    c.fill(shifted, *color);
                }
                // Highlight actively edited form input box.
                if let Some((fi, live_text)) = focused_form
                    && l.form_items.get(&idx).copied() == Some(fi)
                {
                    let accent = rgb(0x28, 0x5c, 0xc4);
                    // Crisp 3px focus ring around the input.
                    c.fill(Rect::new(shifted.x0, shifted.y0, shifted.x1, shifted.y0 + 3), accent);
                    c.fill(Rect::new(shifted.x0, shifted.y1 - 3, shifted.x1, shifted.y1), accent);
                    c.fill(Rect::new(shifted.x0, shifted.y0, shifted.x0 + 3, shifted.y1), accent);
                    c.fill(Rect::new(shifted.x1 - 3, shifted.y0, shifted.x1, shifted.y1), accent);
                    // Draw live typed text + caret over the box interior.
                    let inner = shifted.inset(4);
                    c.fill(inner, rgb(0xff, 0xff, 0xff));
                    let f = fonts.regular(26.0);
                    let base = inner.y0 + (inner.height() + f.ascent() - f.descent()) / 2;
                    let room = (inner.width() - 18).max(16);
                    let mut chars: Vec<char> = live_text.chars().collect();
                    while !chars.is_empty() && f.width(&chars.iter().collect::<String>()) > room {
                        chars.remove(0);
                    }
                    let shown: String = chars.into_iter().collect();
                    let end = f.draw(c, &shown, inner.x0 + 8, base, rgb(0x14, 0x14, 0x18));
                    // (as every caret on the phone: 2 points wide, a little higher than the letters, its middle on theirs)
                    c.round_rect(Rect::new(end + 2, base - 28, end + 6, base + 8), 2.0, accent);
                }
            }
            Item::Text { x, baseline, text, size, bold, color } => {
                if *baseline + 40 < top || *baseline - 80 > bottom {
                    continue;
                }
                let f = if *bold { fonts.bold(*size) } else { fonts.regular(*size) };
                f.draw(c, text, *x, baseline + dy, *color);
            }
            Item::Dot { cx, cy, radius, color } => {
                if *cy + 20 < top || *cy - 20 > bottom {
                    continue;
                }
                c.circle(*cx as f32, (cy + dy) as f32, *radius, *color);
            }
        }
    }
}

fn blit_slice(c: &mut Canvas, iw: u32, ih: u32, pixels: &[u32], dst: Rect) {
    if iw == 0 || ih == 0 || dst.is_empty() || pixels.len() < (iw as usize * ih as usize) {
        return;
    }
    let vis = dst.intersect(c.clip());
    if vis.is_empty() {
        return;
    }
    let dw = dst.width() as usize;
    let dh = dst.height() as usize;
    let sw = iw as usize;
    let sh = ih as usize;
    let cw = c.w;
    let vis_w = (vis.x1 - vis.x0) as usize;
    let x_off = (vis.x0 - dst.x0) as usize;

    // 16.16 fixed-point DDA stepping: zero per-pixel 64-bit integer divisions!
    let x_step = (((sw as u64) << 16) / dw as u64) as usize;
    let y_step = (((sh as u64) << 16) / dh as u64) as usize;
    let mut y_acc = ((vis.y0 - dst.y0) as usize) * y_step;
    let max_sy = sh - 1;
    let max_sx = sw - 1;

    if sw == dw {
        for y in vis.y0..vis.y1 {
            let sy = (y_acc >> 16).min(max_sy);
            y_acc += y_step;
            let src_row = &pixels[sy * sw + x_off..sy * sw + x_off + vis_w];
            let dst_start = y as usize * cw + vis.x0 as usize;
            let dst_row = &mut c.px[dst_start..dst_start + vis_w];
            for (d, &sp) in dst_row.iter_mut().zip(src_row.iter()) {
                let a = sp >> 24;
                if a == 255 {
                    *d = sp;
                } else if a != 0 {
                    *d = mix_w(*d, sp | 0xff00_0000, (a * 256) / 255);
                }
            }
        }
    } else {
        let x_start = x_off * x_step;
        for y in vis.y0..vis.y1 {
            let sy = (y_acc >> 16).min(max_sy);
            y_acc += y_step;
            let src_row = &pixels[sy * sw..(sy + 1) * sw];
            let dst_start = y as usize * cw + vis.x0 as usize;
            let dst_row = &mut c.px[dst_start..dst_start + vis_w];
            let mut x_acc = x_start;
            for d in dst_row.iter_mut() {
                let sx = (x_acc >> 16).min(max_sx);
                x_acc += x_step;
                let sp = src_row[sx];
                let a = sp >> 24;
                if a == 255 {
                    *d = sp;
                } else if a != 0 {
                    *d = mix_w(*d, sp | 0xff00_0000, (a * 256) / 255);
                }
            }
        }
    }
}

/// Compute `has_block` bottom-up in strictly O(N) time (no fixed-point loop).
fn compute_has_block(d: &Document, styles: &[Style]) -> Vec<bool> {
    let mut order = Vec::with_capacity(d.nodes.len());
    let mut stack = vec![DOCUMENT];
    while let Some(n) = stack.pop() {
        order.push(n);
        for &c in &d.node(n).children {
            stack.push(c);
        }
    }
    let mut has_block = vec![false; d.nodes.len() + 1];
    for &n in order.iter().rev() {
        let v = d.node(n).children.iter().any(|&c| {
            styles[c].display != Display::None && (styles[c].is_block() || has_block[c])
        });
        has_block[n] = v;
    }
    has_block
}

pub fn layout(d: &Document, styles: &[Style], fonts: &Fonts, width: i32) -> Layout {
    let has_block = compute_has_block(d, styles);
    let background = ["body", "html"]
        .iter()
        .filter_map(|n| d.find(DOCUMENT, n))
        .find_map(|n| styles[n].background)
        .unwrap_or(rgb(0xff, 0xff, 0xff));
    let mut b = Builder {
        d,
        styles,
        fonts,
        has_block,
        measure_cache: RefCell::new(vec![None; d.nodes.len() + 1]),
        form_cache: HashMap::new(),
        next_form_id: 1,
        margin: 0,
        columns: HashMap::new(),
        stacked_tables: HashMap::new(),
        out: Layout {
            items: Vec::with_capacity(256),
            links: Vec::new(),
            anchors: HashMap::new(),
            images: Vec::new(),
            forms: Vec::new(),
            height: 0,
            background,
            round_radii: HashMap::new(),
            image_items: HashMap::new(),
            form_items: HashMap::new(),
        },
    };
    let mut y = 0;
    for &c in &d.node(DOCUMENT).children {
        if matches!(d.node(c).kind, Kind::Element { .. }) {
            y = b.block(c, 0, width, y, None, 0);
        }
    }
    b.out.height = y;
    b.out
}

impl Builder<'_> {
    fn link_of(&self, node: usize, inherited: Option<usize>) -> Option<usize> {
        if self.d.name(node) == "a" && self.d.attribute(node, "href").is_some() { Some(node) } else { inherited }
    }

    fn effective_color(&self, s: &Style) -> Color {
        if s.opacity >= 0.99 {
            s.color
        } else {
            mix(self.out.background, s.color, s.opacity.clamp(0.05, 1.0))
        }
    }

    /// Resolve enclosing `<form>` metadata (cached per form node).
    fn form_context_for(&mut self, node: usize) -> FormContext {
        let mut cur = self.d.node(node).parent;
        let mut form_node = 0usize;
        while cur != 0 {
            if self.d.name(cur) == "form" {
                form_node = cur;
                break;
            }
            cur = self.d.node(cur).parent;
        }
        if form_node == 0 {
            return FormContext {
                form_id: 0,
                action: String::new(),
                method: "GET".into(),
                hidden_inputs: Vec::new(),
            };
        }
        if let Some(ctx) = self.form_cache.get(&form_node) {
            return ctx.clone();
        }
        let form_id = self.next_form_id;
        self.next_form_id += 1;
        let action = self.d.attribute(form_node, "action").unwrap_or("").trim().to_string();
        let method = self
            .d
            .attribute(form_node, "method")
            .map(|m| if m.trim().eq_ignore_ascii_case("post") { "POST" } else { "GET" })
            .unwrap_or("GET")
            .to_string();
        let mut hidden_inputs = Vec::new();
        let mut stack = vec![form_node];
        while let Some(n) = stack.pop() {
            if n != form_node && self.d.name(n) == "form" {
                continue;
            }
            if self.d.name(n) == "input"
                && self.d.attribute(n, "type").is_some_and(|t| t.eq_ignore_ascii_case("hidden"))
                && let Some(name) = self.d.attribute(n, "name").filter(|s| !s.is_empty())
            {
                let val = self.d.attribute(n, "value").unwrap_or("").to_string();
                hidden_inputs.push((name.to_string(), val));
            }
            for &c in self.d.node(n).children.iter().rev() {
                stack.push(c);
            }
        }
        let ctx = FormContext { form_id, action, method, hidden_inputs };
        self.form_cache.insert(form_node, ctx.clone());
        ctx
    }

    fn select_label(&self, node: usize) -> String {
        let mut first_opt: Option<String> = None;
        let mut stack = vec![node];
        while let Some(n) = stack.pop() {
            if self.d.name(n) == "option" {
                let text = self.d.text(n).split_whitespace().collect::<Vec<_>>().join(" ");
                if self.d.attribute(n, "selected").is_some() && !text.is_empty() {
                    return text;
                }
                if first_opt.is_none() && !text.is_empty() {
                    first_opt = Some(text);
                }
            } else {
                for &c in self.d.node(n).children.iter().rev() {
                    stack.push(c);
                }
            }
        }
        first_opt.unwrap_or_else(|| "Select".into())
    }

    fn resolve_box_width(&self, s: &Style, avail_w: i32) -> i32 {
        let mut bw = avail_w;
        let border_h = (s.border_left_w() + s.border_right_w()).round() as i32;
        let pad_h = (s.padding_left + s.padding_right).round() as i32;
        let to_border_box = |w: f32| -> i32 {
            let w = w.round() as i32;
            if s.box_sizing_border_box { w } else { w + pad_h + border_h }
        };
        if let Some(w) = s.width.resolve(avail_w as f32) {
            bw = to_border_box(w).min(avail_w);
        }
        if let Some(mw) = s.max_width.resolve(avail_w as f32) {
            bw = bw.min(to_border_box(mw));
        }
        if let Some(minw) = s.min_width.resolve(avail_w as f32) {
            bw = bw.max(to_border_box(minw).min(avail_w));
        }
        bw.clamp(0, avail_w)
    }

    fn emit_borders(&mut self, bx: i32, top: i32, bw: i32, bottom: i32, s: &Style) {
        if bw <= 0 || bottom <= top {
            return;
        }
        let draw_side = |out: &mut Vec<Item>, side: Option<BorderSide>, r: Rect| {
            if let Some(b) = side
                && b.width >= 0.5
                && !r.is_empty()
            {
                out.push(Item::Fill { r, color: b.color });
            }
        };
        if let Some(b) = s.border_top
            && b.width >= 0.5
        {
            let t = (b.width.round() as i32).clamp(1, 16);
            draw_side(&mut self.out.items, Some(b), Rect::new(bx, top, bx + bw, (top + t).min(bottom)));
        }
        if let Some(b) = s.border_bottom
            && b.width >= 0.5
        {
            let t = (b.width.round() as i32).clamp(1, 16);
            draw_side(&mut self.out.items, Some(b), Rect::new(bx, (bottom - t).max(top), bx + bw, bottom));
        }
        if let Some(b) = s.border_left
            && b.width >= 0.5
        {
            let t = (b.width.round() as i32).clamp(1, 16);
            draw_side(&mut self.out.items, Some(b), Rect::new(bx, top, (bx + t).min(bx + bw), bottom));
        }
        if let Some(b) = s.border_right
            && b.width >= 0.5
        {
            let t = (b.width.round() as i32).clamp(1, 16);
            draw_side(&mut self.out.items, Some(b), Rect::new((bx + bw - t).max(bx), top, bx + bw, bottom));
        }
    }

    fn shift_output_range(&mut self, items: (usize, usize), links: (usize, usize), imgs: (usize, usize), forms: (usize, usize), dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        for item in &mut self.out.items[items.0..items.1] {
            match item {
                Item::Fill { r, .. } => *r = r.offset(dx, dy),
                Item::Text { x, baseline, .. } => {
                    *x += dx;
                    *baseline += dy;
                }
                Item::Dot { cx, cy, .. } => {
                    *cx += dx;
                    *cy += dy;
                }
            }
        }
        for (r, _) in &mut self.out.links[links.0..links.1] {
            *r = r.offset(dx, dy);
        }
        for img in &mut self.out.images[imgs.0..imgs.1] {
            img.rect = img.rect.offset(dx, dy);
        }
        for form in &mut self.out.forms[forms.0..forms.1] {
            form.rect = form.rect.offset(dx, dy);
        }
    }

    fn block(&mut self, node: usize, x: i32, width: i32, y: i32, link: Option<usize>, depth: usize) -> i32 {
        if depth >= MAX_LAYOUT_DEPTH || width <= 0 {
            return y;
        }
        let s = &self.styles[node];
        if s.display == Display::None {
            return y;
        }
        let s = s.clone();
        let link = self.link_of(node, link);
        let top_margin = s.margin_top.round() as i32;
        let mut y = y - self.margin + self.margin.max(top_margin);
        self.margin = 0;

        let ml = s.margin_left.round() as i32;
        let mr = s.margin_right.round() as i32;
        let avail_w = (width - ml - mr).max(width.min(40)).min(width);
        let bw = self.resolve_box_width(&s, avail_w);
        let bx = if s.margin_left_auto && s.margin_right_auto && bw < avail_w {
            x + (width - bw) / 2
        } else if s.margin_left_auto && !s.margin_right_auto && bw < avail_w {
            x + (width - mr - bw).max(0)
        } else {
            x + ml.min((width - bw).max(0))
        };
        let bw = bw.min((x + width - bx).max(0));

        for anchor in ["id", "name"] {
            if let Some(a) = self.d.attribute(node, anchor)
                && !a.is_empty()
            {
                self.out.anchors.entry(a.to_string()).or_insert(y);
            }
        }

        // Pre-reserve an O(1) slot for the background fill (eliminates O(N²) Vec::insert!).
        let bg_slot = if s.background.is_some() {
            let idx = self.out.items.len();
            self.out.items.push(Item::Fill { r: Rect::new(0, 0, 0, 0), color: 0 });
            Some(idx)
        } else {
            None
        };

        let top = y;
        let bl = s.border_left_w().round() as i32;
        let br = s.border_right_w().round() as i32;
        let bt = s.border_top_w().round() as i32;
        let bb = s.border_bottom_w().round() as i32;
        let pl = s.padding_left.round() as i32;
        let pr = s.padding_right.round() as i32;
        let inner_x = (bx + bl + pl).min(bx + bw);
        let inner_w = (bw - bl - br - pl - pr).max(0);
        y += bt + s.padding_top.round() as i32;

        if s.display == Display::ListItem && s.bullets && !s.visibility_hidden {
            self.marker(node, &s, inner_x, y);
        }
        let name = self.d.name(node);
        if name == "table" || s.display == Display::Table {
            self.size_columns(node, inner_w);
        }
        if name == "hr" {
            let hr_color = s.border.or_else(|| s.border_top.map(|b| b.color)).unwrap_or(rgb(0xcc, 0xcc, 0xd4));
            self.out.items.push(Item::Fill { r: Rect::new(inner_x, y, inner_x + inner_w, y + 2), color: hr_color });
            y += 2;
        } else if name == "img" {
            if let Some((iw, ih)) = self.image_size(node, inner_w) {
                let r = Rect::new(inner_x, y, inner_x + iw.min(inner_w), y + ih);
                self.emit_image_slot(node, r, iw, ih, link);
                y += ih;
            }
        } else if matches!(name, "input" | "button" | "select" | "textarea") {
            let (kind, label, is_ph, fw, fh) = self.measure_form_widget(node, inner_w);
            let fw = fw.min(inner_w.max(60));
            let r = Rect::new(inner_x, y, inner_x + fw, y + fh);
            self.emit_form_widget(node, r, kind, &label, is_ph);
            y += fh + 4;
        } else if s.is_flex() {
            y = self.flex(node, &s, inner_x, inner_w, y, link, depth + 1);
        } else if s.display == Display::TableRow {
            y = self.row(node, inner_x, inner_w, y, link, depth + 1);
        } else {
            if name == "summary" {
                let f = face(self.fonts, &s);
                let base = y + f.ascent();
                self.out.items.push(Item::Text {
                    x: inner_x,
                    baseline: base,
                    text: "> ".into(),
                    size: f.size(),
                    bold: true,
                    color: self.effective_color(&s),
                });
                let shift = f.width("> ");
                y = self.content(node, inner_x + shift, (inner_w - shift).max(20), y, link, depth + 1);
            } else {
                y = self.content(node, inner_x, inner_w, y, link, depth + 1);
            }
        }

        y += s.padding_bottom.round() as i32 + bb;
        // Per CSS2.1 §10.5, percentage height/min-height resolves to `auto` when the
        // containing block has indefinite height; only apply definite `Dim::Px` heights.
        if let Dim::Px(h) = s.height {
            let min_y = top + (h.round() as i32).min((crate::style::VIEWPORT_CSS_HEIGHT * SCALE) as i32);
            if y < min_y {
                y = min_y;
            }
        }
        if let Dim::Px(mh) = s.min_height {
            let min_y = top + (mh.round() as i32).min((crate::style::VIEWPORT_CSS_HEIGHT * SCALE) as i32);
            if y < min_y {
                y = min_y;
            }
        }
        // Note: never pull `y` backwards above already-emitted children without clipping,
        // so text in `overflow: hidden; max-height` containers never collides with following blocks.

        if let (Some(idx), Some(color)) = (bg_slot, s.background) {
            if !s.visibility_hidden && y > top && bw > 0 {
                let c = if s.opacity < 0.99 { mix(self.out.background, color, s.opacity) } else { color };
                self.out.items[idx] = Item::Fill { r: Rect::new(bx, top, bx + bw, y), color: c };
                if s.border_radius > 0.5 {
                    self.out.round_radii.insert(idx, s.border_radius);
                }
            }
        }
        if !s.visibility_hidden && name != "hr" {
            self.emit_borders(bx, top, bw, y, &s);
        }
        self.margin = s.margin_bottom.round() as i32;
        y + self.margin
    }

    fn flex(&mut self, node: usize, s: &Style, x: i32, width: i32, y: i32, link: Option<usize>, depth: usize) -> i32 {
        let mut children: Vec<usize> = self
            .d
            .node(node)
            .children
            .iter()
            .copied()
            .filter(|&c| {
                if self.styles[c].display == Display::None {
                    return false;
                }
                match &self.d.node(c).kind {
                    Kind::Element { .. } => true,
                    Kind::Text(t) => !t.trim().is_empty(),
                    _ => false,
                }
            })
            .collect();
        if children.is_empty() {
            return y;
        }
        if matches!(s.flex_direction, FlexDirection::RowReverse | FlexDirection::ColumnReverse) {
            children.reverse();
        }
        let row_gap = s.row_gap.round() as i32;
        let col_gap = s.column_gap.round() as i32;

        // Column flex: stack children vertically with `row_gap`.
        if matches!(s.flex_direction, FlexDirection::Column | FlexDirection::ColumnReverse) {
            let mut cy = y;
            for (i, &c) in children.iter().enumerate() {
                if i > 0 {
                    cy += row_gap;
                }
                self.margin = 0;
                if matches!(self.d.node(c).kind, Kind::Text(_)) {
                    let mut run = Vec::new();
                    self.collect(c, link, &mut run, depth + 1);
                    cy = self.lines(run, x, width, cy, s.align, depth + 1);
                } else {
                    cy = self.block(c, x, width, cy, link, depth + 1);
                }
            }
            self.margin = 0;
            return cy;
        }

        // Row flex: compute each item's intrinsic min-content & preferred width,
        // NEVER crushing items below min-content word width, and auto-wrapping
        // overflowing rows cleanly on 360px mobile screens!
        struct FlexItem {
            node: usize,
            base_w: i32,
            min_w: i32,
            grow: f32,
            shrink: f32,
        }
        let mut items = Vec::with_capacity(children.len());
        for &c in &children {
            let cs = &self.styles[c];
            let (cmin, cmax) = self.measure(c, depth + 1);
            // `measure()` already includes margins/paddings/borders; add 4px rounding slack
            // so text-bearing flex items never wrap 1 char early (`Activ/e`).
            let slack = if cmax > 0 { 4 } else { 0 };
            let min_w = (cmin + slack).min(width).max(if cmax > 0 { 1 } else { 0 });
            let margins = (cs.margin_left + cs.margin_right).round() as i32;
            let basis = match cs.flex_basis.resolve(width as f32).or_else(|| cs.width.resolve(width as f32)) {
                Some(px) => (px.round() as i32 + margins).max(min_w).min(width),
                None => (cmax + slack).max(min_w).min(width),
            };
            items.push(FlexItem {
                node: c,
                base_w: basis.max(1),
                min_w: min_w.max(1),
                grow: cs.flex_grow,
                shrink: cs.flex_shrink,
            });
        }

        // Auto-wrap if `flex-wrap: wrap` OR if items cannot fit side-by-side even at `min_w`
        // without crushing words into vertical 1-char columns.
        let total_min_all: i32 = items.iter().map(|it| it.min_w).sum::<i32>() + col_gap * items.len().saturating_sub(1) as i32;
        let should_wrap = s.flex_wrap || (items.len() > 1 && total_min_all > width);

        let mut lines: Vec<Vec<usize>> = Vec::new();
        if should_wrap {
            let mut cur_line: Vec<usize> = Vec::new();
            let mut used = 0i32;
            for (idx, it) in items.iter().enumerate() {
                let item_w = it.base_w.max(it.min_w);
                let add = if cur_line.is_empty() { item_w } else { col_gap + item_w };
                if !cur_line.is_empty() && used + add > width {
                    lines.push(cur_line);
                    cur_line = vec![idx];
                    used = item_w;
                } else {
                    cur_line.push(idx);
                    used += add;
                }
            }
            if !cur_line.is_empty() {
                lines.push(cur_line);
            }
        } else {
            lines.push((0..items.len()).collect());
        }

        let mut cy = y;
        for (line_idx, line) in lines.iter().enumerate() {
            if line_idx > 0 {
                cy += row_gap.max(4);
            }
            let n = line.len();
            let gaps = col_gap * n.saturating_sub(1) as i32;
            let avail = (width - gaps).max(0);
            let total_base: i32 = line.iter().map(|&i| items[i].base_w).sum();

            let mut resolved_w: Vec<i32> = line.iter().map(|&i| items[i].base_w).collect();
            if total_base < avail {
                let spare = (avail - total_base) as f32;
                let total_grow: f32 = line.iter().map(|&i| items[i].grow).sum();
                if total_grow > 0.0 {
                    for (k, &i) in line.iter().enumerate() {
                        if items[i].grow > 0.0 {
                            resolved_w[k] += (spare * (items[i].grow / total_grow)).round() as i32;
                        }
                    }
                }
            } else if total_base > avail && total_base > 0 {
                // Shrink ONLY flexible slack above `min_w` so words are never broken mid-word.
                let over = (total_base - avail) as f32;
                let total_slack: f32 = line
                    .iter()
                    .map(|&i| (items[i].base_w - items[i].min_w).max(0) as f32 * items[i].shrink.max(0.1))
                    .sum();
                if total_slack > 0.0 {
                    for (k, &i) in line.iter().enumerate() {
                        let slack = (items[i].base_w - items[i].min_w).max(0) as f32;
                        let cut = (over * (slack * items[i].shrink.max(0.1) / total_slack)).round() as i32;
                        resolved_w[k] = (resolved_w[k] - cut).max(items[i].min_w);
                    }
                }
                // Final safety clamp if a single huge item still exceeds avail.
                let sum: i32 = resolved_w.iter().sum();
                if sum > avail && sum > 0 {
                    for w in &mut resolved_w {
                        *w = (*w * avail / sum).max(1);
                    }
                }
            }

            let used: i32 = resolved_w.iter().sum::<i32>() + gaps;
            let free = (width - used).max(0);
            let (mut cx, extra_gap) = match s.justify_content {
                JustifyContent::Start => (x, 0),
                JustifyContent::Center => (x + free / 2, 0),
                JustifyContent::End => (x + free, 0),
                JustifyContent::SpaceBetween => {
                    if n > 1 { (x, free / (n as i32 - 1)) } else { (x, 0) }
                }
                JustifyContent::SpaceAround => {
                    let pad = free / (n as i32 * 2).max(1);
                    (x + pad, pad * 2)
                }
                JustifyContent::SpaceEvenly => {
                    let step = free / (n as i32 + 1);
                    (x + step, step)
                }
            };

            let mut spans: Vec<(usize, usize, usize, usize, i32)> = Vec::with_capacity(n);
            let mut row_bottom = cy;
            for (k, &idx) in line.iter().enumerate() {
                let c = items[idx].node;
                let cw = resolved_w[k].min((x + width - cx).max(0));
                let i0 = self.out.items.len();
                let l0 = self.out.links.len();
                let im0 = self.out.images.len();
                let f0 = self.out.forms.len();
                self.margin = 0;
                let end_y = if matches!(self.d.node(c).kind, Kind::Text(_)) {
                    let mut run = Vec::new();
                    self.collect(c, link, &mut run, depth + 1);
                    self.lines(run, cx, cw, cy, s.align, depth + 1)
                } else {
                    self.block(c, cx, cw, cy, link, depth + 1)
                };
                spans.push((i0, l0, im0, f0, end_y - cy));
                row_bottom = row_bottom.max(end_y);
                cx += cw + col_gap + extra_gap;
            }

            // Apply vertical `align-items` (Center / End) within this flex line.
            let line_h = row_bottom - cy;
            if matches!(s.align_items, AlignItems::Center | AlignItems::End) {
                for (k, &(i0, l0, im0, f0, ih)) in spans.iter().enumerate() {
                    let dy = match s.align_items {
                        AlignItems::Center => (line_h - ih).max(0) / 2,
                        AlignItems::End => (line_h - ih).max(0),
                        _ => 0,
                    };
                    if dy > 0 {
                        let i1 = spans.get(k + 1).map_or(self.out.items.len(), |s| s.0);
                        let l1 = spans.get(k + 1).map_or(self.out.links.len(), |s| s.1);
                        let im1 = spans.get(k + 1).map_or(self.out.images.len(), |s| s.2);
                        let f1 = spans.get(k + 1).map_or(self.out.forms.len(), |s| s.3);
                        for item in &mut self.out.items[i0..i1] {
                            match item {
                                Item::Fill { r, .. } => *r = r.offset(0, dy),
                                Item::Text { baseline, .. } => *baseline += dy,
                                Item::Dot { cy, .. } => *cy += dy,
                            }
                        }
                        for (r, _) in &mut self.out.links[l0..l1] {
                            *r = r.offset(0, dy);
                        }
                        for img in &mut self.out.images[im0..im1] {
                            img.rect = img.rect.offset(0, dy);
                        }
                        for form in &mut self.out.forms[f0..f1] {
                            form.rect = form.rect.offset(0, dy);
                        }
                    }
                }
            }
            cy = row_bottom;
        }
        self.margin = 0;
        cy
    }

    fn marker(&mut self, node: usize, s: &Style, x: i32, y: i32) {
        let f = face(self.fonts, s);
        let parent = self.d.node(node).parent;
        let baseline = y + f.ascent();
        let color = self.effective_color(s);
        if self.d.name(parent) == "ol" {
            let start = self.d.attribute(parent, "start").and_then(|v| v.trim().parse::<i32>().ok()).unwrap_or(1);
            let index = self.d.node(parent).children.iter().filter(|&&c| self.d.name(c) == "li").position(|&c| c == node).unwrap_or(0);
            let text = format!("{}.", start + index as i32);
            let w = f.width(&text);
            self.out.items.push(Item::Text { x: (x - w - (5.0 * SCALE) as i32).max(2), baseline, text, size: f.size(), bold: s.bold, color });
        } else {
            let radius = (s.font_size / 8.0).clamp(2.5, 4.5);
            self.out.items.push(Item::Dot { cx: (x - (9.0 * SCALE) as i32).max(6), cy: baseline - (s.font_size * 0.33) as i32, radius, color });
        }
    }

    fn row(&mut self, node: usize, x: i32, width: i32, y: i32, link: Option<usize>, depth: usize) -> i32 {
        let cells: Vec<usize> = self
            .d
            .node(node)
            .children
            .iter()
            .copied()
            .filter(|&c| self.styles[c].display != Display::None && matches!(self.d.node(c).kind, Kind::Element { .. }))
            .collect();
        if cells.is_empty() {
            return y;
        }
        let mut table = self.d.node(node).parent;
        while table != 0 && self.d.name(table) != "table" {
            table = self.d.node(table).parent;
        }
        // If table has too many narrow columns for 360px mobile, stack cells cleanly.
        if self.stacked_tables.get(&table).copied().unwrap_or(false) {
            let mut cy = y;
            for &cell in &cells {
                self.margin = 0;
                cy = self.block(cell, x, width, cy, link, depth + 1);
            }
            self.margin = 0;
            return cy;
        }
        let spans: Vec<i32> = cells
            .iter()
            .map(|&c| self.d.attribute(c, "colspan").and_then(|v| v.trim().parse::<i32>().ok()).unwrap_or(1).clamp(1, 20))
            .collect();
        let columns: i32 = spans.iter().sum();
        let widths = self.columns.get(&table).filter(|w| w.len() as i32 >= columns && w.iter().sum::<i32>() > 0).cloned();
        let total: i32 = widths.as_ref().map_or(1, |w| w.iter().sum());
        let mut bottom = y;
        let mut column = 0usize;
        let mut cx = x;
        for (idx, (&cell, span)) in cells.iter().zip(spans).enumerate() {
            let rem = (x + width - cx).max(0);
            let cw = if idx + 1 == cells.len() {
                rem
            } else {
                let raw = match &widths {
                    Some(w) => w[column..column + span as usize].iter().sum::<i32>() * width / total,
                    None => width * span / columns,
                };
                raw.min(rem)
            };
            self.margin = 0;
            bottom = bottom.max(self.block(cell, cx, cw, y, link, depth + 1));
            cx += cw;
            column += span as usize;
        }
        self.margin = 0;
        bottom
    }

    /// Memoized narrowest & widest intrinsic width of a node (O(N) even for nested tables).
    fn measure(&self, node: usize, depth: usize) -> (i32, i32) {
        if depth >= MAX_LAYOUT_DEPTH {
            return (0, 0);
        }
        if let Some(cached) = self.measure_cache.borrow()[node] {
            return cached;
        }
        let s = &self.styles[node];
        if s.display == Display::None {
            return (0, 0);
        }
        let res = match &self.d.node(node).kind {
            Kind::Text(text) => {
                let f = face(self.fonts, s);
                let space = f.width(" ");
                let mut min = 0i32;
                let mut max = 0i32;
                let mut count = 0i32;
                for w in text.split_whitespace() {
                    let ww = f.width(w);
                    min = min.max(ww);
                    max += ww;
                    count += 1;
                }
                if count > 1 {
                    max += space * (count - 1);
                }
                if s.pre || s.nowrap { (max, max) } else { (min, max) }
            }
            Kind::Element { name, .. } => {
                let extra = (s.padding_left + s.padding_right + s.margin_left + s.margin_right + s.border_left_w() + s.border_right_w()).round() as i32;
                if name == "img" {
                    let w = if let Some((w, _)) = self.image_size(node, violet::W as i32) {
                        w
                    } else if let Some(alt) = self.d.attribute(node, "alt").map(str::trim).filter(|a| !a.is_empty()) {
                        face(self.fonts, s).width(&format!("[{alt}]"))
                    } else {
                        0
                    };
                    return (w + extra, w + extra);
                }
                if matches!(name.as_str(), "input" | "button" | "select" | "textarea") {
                    let (kind, _, _, fw, _) = self.measure_form_widget(node, violet::W as i32);
                    let min_fw = if matches!(kind, FieldKind::Text | FieldKind::Search | FieldKind::Password | FieldKind::Textarea) {
                        fw.min(180)
                    } else {
                        fw
                    };
                    return (min_fw + extra, fw + extra);
                }
                if let Dim::Px(px) = s.width {
                    let w = px.round() as i32 + if s.box_sizing_border_box { 0 } else { extra };
                    return (w.min(violet::W as i32), w.min(violet::W as i32));
                }
                let (mut min, mut max, mut line) = (0, 0, 0);
                if name == "table" || s.display == Display::Table {
                    for &c in &self.d.node(node).children {
                        let (cmin, cmax) = self.measure(c, depth + 1);
                        min = min.max(cmin);
                        max = max.max(cmax);
                    }
                    (min + extra, max + extra)
                } else if s.is_flex() && matches!(s.flex_direction, FlexDirection::Row | FlexDirection::RowReverse) {
                    let gap = s.column_gap.round() as i32;
                    let mut n = 0;
                    for &c in &self.d.node(node).children {
                        if self.styles[c].display == Display::None {
                            continue;
                        }
                        let (cmin, cmax) = self.measure(c, depth + 1);
                        if cmax > 0 {
                            if n > 0 {
                                max += gap;
                            }
                            min = min.max(cmin);
                            max += cmax;
                            n += 1;
                        }
                    }
                    (min + extra, max + extra)
                } else {
                    for &c in &self.d.node(node).children {
                        let cs = &self.styles[c];
                        if cs.display == Display::None {
                            continue;
                        }
                        let (cmin, cmax) = self.measure(c, depth + 1);
                        min = min.max(cmin);
                        let element = matches!(self.d.node(c).kind, Kind::Element { .. });
                        if self.d.name(c) == "br" {
                            max = max.max(line);
                            line = 0;
                        } else if element && cs.display == Display::TableRow {
                            max = max.max(cmax);
                        } else if element && (cs.is_block() || self.has_block[c]) && cs.display != Display::TableCell {
                            max = max.max(line).max(cmax);
                            line = 0;
                        } else {
                            line += cmax;
                        }
                    }
                    max = max.max(line);
                    (min + extra, max + extra)
                }
            }
            _ => (0, 0),
        };
        self.measure_cache.borrow_mut()[node] = Some(res);
        res
    }

    /// Size a table's columns cleanly for a 360 CSS px screen without crushing columns.
    fn size_columns(&mut self, table: usize, width: i32) {
        let mut rows = Vec::new();
        let mut stack = vec![table];
        while let Some(n) = stack.pop() {
            for &c in self.d.node(n).children.iter().rev() {
                if self.styles[c].display == Display::None {
                    continue;
                }
                match self.d.name(c) {
                    "tr" => rows.push(c),
                    "thead" | "tbody" | "tfoot" => stack.push(c),
                    _ => {}
                }
            }
        }
        rows.reverse();
        let mut min: Vec<i32> = Vec::new();
        let mut max: Vec<i32> = Vec::new();
        for &row in &rows {
            let mut column = 0usize;
            for &cell in &self.d.node(row).children {
                if !matches!(self.d.name(cell), "td" | "th") || self.styles[cell].display == Display::None {
                    continue;
                }
                let span = self.d.attribute(cell, "colspan").and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 20);
                if min.len() < column + span {
                    min.resize(column + span, 0);
                    max.resize(column + span, 0);
                }
                if span == 1 {
                    let (cmin, cmax) = self.measure(cell, 1);
                    min[column] = min[column].max(cmin);
                    max[column] = max[column].max(cmax);
                }
                column += span;
            }
        }
        if min.is_empty() {
            return;
        }
        // Count non-empty columns; if >= 6 substantial columns can't fit in 360px, stack cleanly.
        let active_cols = max.iter().filter(|&&m| m > 20).count();
        if active_cols >= 6 && width / (active_cols as i32) < 96 {
            self.stacked_tables.insert(table, true);
            return;
        }
        let (total_min, total_max): (i32, i32) = (min.iter().sum(), max.iter().sum());
        let widths: Vec<i32> = if total_max <= width {
            let spare = width - total_max;
            max.iter()
                .map(|&m| m + if total_max > 0 { spare * m / total_max } else { spare / max.len() as i32 })
                .collect()
        } else if total_min >= width {
            // Prevent any single ultra-wide word/column from starving other columns to 1 char.
            let cap = (width * 2 / 3).max(60);
            let clamped: Vec<i32> = min.iter().map(|&m| m.min(cap).max(if m > 0 { 24 } else { 0 })).collect();
            let sum: i32 = clamped.iter().sum::<i32>().max(1);
            clamped.iter().map(|&c| (c * width / sum).max(if c > 0 { 16 } else { 0 })).collect()
        } else {
            let room = width - total_min;
            let flexible: i32 = max.iter().zip(&min).map(|(a, b)| a - b).sum::<i32>().max(1);
            min.iter().zip(&max).map(|(&lo, &hi)| lo + room * (hi - lo) / flexible).collect()
        };
        self.columns.insert(table, widths);
    }

    fn image_size(&self, node: usize, max_w: i32) -> Option<(i32, i32)> {
        let src = self.d.attribute(node, "src").unwrap_or("").trim();
        let s = &self.styles[node];
        let attr_dim = |a: &str| -> Option<i32> {
            let v = self.d.attribute(node, a)?.trim().trim_end_matches("px");
            v.parse::<f32>().ok().map(|n| (n * SCALE).round() as i32)
        };
        let css_w = s.width.resolve(max_w as f32).map(|v| v.round() as i32);
        let css_h = s.height.resolve(crate::style::VIEWPORT_CSS_HEIGHT * SCALE).map(|v| v.round() as i32);
        let (w, h) = (css_w.or_else(|| attr_dim("width")), css_h.or_else(|| attr_dim("height")));

        // Skip 1x1 / 0x0 tracking pixels and decorative spacers.
        if let (Some(w), Some(h)) = (w, h)
            && w <= 4 && h <= 4
        {
            return None;
        }
        // Avoid huge empty placeholder blocks for SVG images (we decode PNG/JPEG/GIF/BMP).
        let is_svg = src.to_ascii_lowercase().contains(".svg") || src.starts_with("data:image/svg");
        if is_svg {
            return None;
        }
        let most = max_w.clamp(32, violet::W as i32 - 16);
        let (w, h) = match (w, h) {
            (Some(w), Some(h)) if w > 0 && h > 0 => (w, h),
            (Some(w), None) if w > 0 => (w, (w * 9 / 16).max(32)),
            (None, Some(h)) if h > 0 => ((h * 4 / 3).min(most), h),
            _ => {
                // Content raster image without explicit dimensions: give it a neat slot if it has a real URL.
                let lower = src.to_ascii_lowercase();
                let looks_raster = !src.is_empty()
                    && !src.starts_with("data:")
                    && (lower.contains(".png") || lower.contains(".jpg") || lower.contains(".jpeg") || lower.contains(".gif") || lower.contains("upload.wikimedia.org") || lower.contains("avatars.githubusercontent.com"));
                if looks_raster {
                    (most.min(480), 240)
                } else {
                    return None;
                }
            }
        };
        let (w, h) = if w > most { (most, (h as i64 * most as i64 / w.max(1) as i64).max(16) as i32) } else { (w, h) };
        Some((w.max(1), h.clamp(1, 900)))
    }

    fn emit_image_slot(&mut self, node: usize, r: Rect, nat_w: i32, nat_h: i32, link: Option<usize>) {
        let src = self.d.attribute(node, "src").unwrap_or("").trim().to_string();
        let alt = self.d.attribute(node, "alt").unwrap_or("").trim().to_string();
        let link_href = link.and_then(|a| self.d.attribute(a, "href")).map(str::to_string);
        let item_idx = self.out.items.len();
        self.out.items.push(Item::Fill { r, color: rgb(0xee, 0xec, 0xf0) });
        if !src.is_empty() {
            let slot_idx = self.out.images.len();
            self.out.images.push(ImageSlot {
                rect: r,
                src,
                alt,
                natural_width: nat_w,
                natural_height: nat_h,
                link: link_href.clone(),
            });
            self.out.image_items.insert(item_idx, slot_idx);
        }
        if let Some(href) = link_href {
            self.out.links.push((r, href));
        }
    }

    fn measure_form_widget(&self, node: usize, max_w: i32) -> (FieldKind, String, bool, i32, i32) {
        let name = self.d.name(node);
        let s = &self.styles[node];
        let f = face(self.fonts, s);
        let base_h = ((s.font_size * 1.9).round() as i32).max(60);
        match name {
            "select" => {
                let label = format!("{}  v", self.select_label(node));
                let w = (f.width(&label) + 32).clamp(140, max_w.max(140));
                (FieldKind::Select, label, false, w, base_h)
            }
            "button" => {
                let text = self.d.text(node).split_whitespace().collect::<Vec<_>>().join(" ");
                let label = if text.is_empty() { "Submit".into() } else { text };
                let kind = if self.d.attribute(node, "type").is_some_and(|t| t.eq_ignore_ascii_case("button")) {
                    FieldKind::Button
                } else {
                    FieldKind::Submit
                };
                let w = (f.width(&label) + 36).clamp(96, max_w.max(96));
                (kind, label, false, w, base_h)
            }
            "textarea" => {
                let val = self.d.text(node);
                let ph = self.d.attribute(node, "placeholder").unwrap_or("Enter text…");
                let (label, is_ph) = if !val.trim().is_empty() { (val, false) } else { (ph.to_string(), true) };
                let w = max_w.clamp(200, 620);
                (FieldKind::Textarea, label, is_ph, w, base_h * 2)
            }
            _ => {
                let kind_str = self.d.attribute(node, "type").unwrap_or("text").to_ascii_lowercase();
                match kind_str.as_str() {
                    "submit" | "button" | "reset" => {
                        let label = self
                            .d
                            .attribute(node, "value")
                            .filter(|v| !v.is_empty())
                            .unwrap_or(if kind_str == "reset" { "Reset" } else { "Submit" })
                            .to_string();
                        let kind = if kind_str == "submit" { FieldKind::Submit } else { FieldKind::Button };
                        let w = (f.width(&label) + 36).clamp(96, max_w.max(96));
                        (kind, label, false, w, base_h)
                    }
                    "checkbox" => (FieldKind::Checkbox, if self.d.attribute(node, "checked").is_some() { "1".into() } else { String::new() }, false, 36, 36),
                    "radio" => (FieldKind::Radio, if self.d.attribute(node, "checked").is_some() { "1".into() } else { String::new() }, false, 36, 36),
                    _ => {
                        let kind = match kind_str.as_str() {
                            "search" => FieldKind::Search,
                            "password" => FieldKind::Password,
                            _ => FieldKind::Text,
                        };
                        let val = self.d.attribute(node, "value").unwrap_or("");
                        let ph = self.d.attribute(node, "placeholder").unwrap_or("");
                        let (label, is_ph) = if !val.is_empty() {
                            (val.to_string(), false)
                        } else if !ph.is_empty() {
                            (ph.to_string(), true)
                        } else {
                            (if kind == FieldKind::Search { "Search…".into() } else { String::new() }, true)
                        };
                        let explicit_w = s.width.resolve(max_w as f32).map(|v| v.round() as i32);
                        let w = explicit_w.unwrap_or_else(|| max_w.min(440)).clamp(160, max_w.max(160));
                        (kind, label, is_ph, w, base_h)
                    }
                }
            }
        }
    }

    fn emit_form_widget(&mut self, node: usize, r: Rect, kind: FieldKind, label: &str, is_placeholder: bool) {
        let s = &self.styles[node];
        let f = face(self.fonts, s);
        let is_btn = matches!(kind, FieldKind::Submit | FieldKind::Button);
        let is_check = matches!(kind, FieldKind::Checkbox | FieldKind::Radio);

        let bg = if is_check {
            None
        } else if is_btn {
            Some(s.background.unwrap_or(rgb(0xe8, 0xe8, 0xee)))
        } else {
            Some(s.background.unwrap_or(rgb(0xff, 0xff, 0xff)))
        };
        let item_idx = self.out.items.len();
        if is_check {
            let border_col = rgb(0x88, 0x86, 0x90);
            let checked = !label.is_empty();
            if kind == FieldKind::Radio {
                let cx = (r.x0 + r.x1) / 2;
                let cy = (r.y0 + r.y1) / 2;
                self.out.items.push(Item::Dot { cx, cy, radius: 13.0, color: border_col });
                self.out.items.push(Item::Dot { cx, cy, radius: 10.0, color: rgb(0xff, 0xff, 0xff) });
                if checked {
                    self.out.items.push(Item::Dot { cx, cy, radius: 6.0, color: rgb(0x28, 0x5c, 0xc4) });
                }
            } else {
                let bx = r.inset(4);
                self.out.items.push(Item::Fill { r: bx, color: if checked { rgb(0x28, 0x5c, 0xc4) } else { rgb(0xff, 0xff, 0xff) } });
                self.out.round_radii.insert(item_idx, 5.0);
                for br in [
                    Rect::new(bx.x0, bx.y0, bx.x1, bx.y0 + 2),
                    Rect::new(bx.x0, bx.y1 - 2, bx.x1, bx.y1),
                    Rect::new(bx.x0, bx.y0, bx.x0 + 2, bx.y1),
                    Rect::new(bx.x1 - 2, bx.y0, bx.x1, bx.y1),
                ] {
                    self.out.items.push(Item::Fill { r: br, color: border_col });
                }
                if checked {
                    self.out.items.push(Item::Fill { r: bx.inset(6), color: rgb(0xff, 0xff, 0xff) });
                }
            }
        } else if let Some(bg_col) = bg {
            self.out.items.push(Item::Fill { r, color: bg_col });
            self.out.round_radii.insert(item_idx, s.border_radius.max(8.0));
            // Only draw a default input/button border when the author didn't give an explicit borderless button fill.
            let draw_border = if is_btn && s.background.is_some() {
                s.border_top.is_some() || s.border_bottom.is_some() || s.border_left.is_some() || s.border_right.is_some()
            } else {
                true
            };
            if draw_border {
                let border_col = s.border.or_else(|| s.border_top.map(|b| b.color)).unwrap_or(rgb(0xbc, 0xbc, 0xc6));
                for br in [
                    Rect::new(r.x0, r.y0, r.x1, r.y0 + 2),
                    Rect::new(r.x0, r.y1 - 2, r.x1, r.y1),
                    Rect::new(r.x0, r.y0, r.x0 + 2, r.y1),
                    Rect::new(r.x1 - 2, r.y0, r.x1, r.y1),
                ] {
                    self.out.items.push(Item::Fill { r: br, color: border_col });
                }
            }
        }

        let display_label = if is_check {
            String::new()
        } else if kind == FieldKind::Password && !is_placeholder {
            "•".repeat(label.chars().count())
        } else {
            label.to_string()
        };
        if !display_label.is_empty() {
            let ink = if is_placeholder {
                rgb(0x76, 0x74, 0x80)
            } else if s.background.is_none() {
                // Default light button/input surface: always use crisp dark ink even inside dark headers.
                rgb(0x1c, 0x1c, 0x24)
            } else {
                s.color
            };
            let pad = if is_check { 4 } else { 14 };
            let fit = f.fit(&display_label, (r.width() - pad * 2).max(16));
            let tx = if is_btn || is_check {
                r.x0 + ((r.width() - f.width(&fit)) / 2).max(4)
            } else {
                r.x0 + pad
            };
            let base = r.y0 + (r.height() + f.ascent() - f.descent()) / 2;
            self.out.items.push(Item::Text { x: tx, baseline: base, text: fit, size: f.size(), bold: is_btn || s.bold, color: ink });
        }

        let ctx = self.form_context_for(node);
        let form_idx = self.out.forms.len();
        let name = self.d.attribute(node, "name").unwrap_or("").to_string();
        let value = if self.d.name(node) == "textarea" {
            self.d.text(node)
        } else {
            self.d.attribute(node, "value").unwrap_or("").to_string()
        };
        let placeholder = self.d.attribute(node, "placeholder").unwrap_or("").to_string();
        self.out.forms.push(FormControl {
            rect: r,
            form_id: ctx.form_id,
            form_action: ctx.action,
            form_method: ctx.method,
            name,
            kind,
            value,
            placeholder,
            hidden_inputs: ctx.hidden_inputs,
        });
        if bg.is_some() {
            self.out.form_items.insert(item_idx, form_idx);
        }
    }

    /// The children of a block: runs of inline content, and block children.
    fn content(&mut self, node: usize, x: i32, width: i32, y: i32, link: Option<usize>, depth: usize) -> i32 {
        if depth >= MAX_LAYOUT_DEPTH {
            return y;
        }
        let align = self.styles[node].align;
        let mut y = y;
        let mut run: Vec<Frag> = Vec::new();
        let children = self.d.node(node).children.clone();
        for c in children {
            let st = &self.styles[c];
            if st.display == Display::None {
                continue;
            }
            let element = matches!(self.d.node(c).kind, Kind::Element { .. });
            if element && (st.is_block() || self.has_block[c]) && !matches!(st.display, Display::InlineBlock | Display::InlineFlex) {
                y = self.lines(std::mem::take(&mut run), x, width, y, align, depth + 1);
                y = self.block(c, x, width, y, link, depth + 1);
            } else {
                self.collect(c, link, &mut run, depth + 1);
            }
        }
        self.lines(run, x, width, y, align, depth + 1)
    }

    fn push_space(run: &mut Vec<Frag>, node: usize) {
        if matches!(run.last(), Some(Frag::Word { .. } | Frag::Image { .. } | Frag::InlineBox { .. } | Frag::FormWidget { .. })) {
            run.push(Frag::Space { node, count: 1 });
        }
    }

    fn collect(&self, node: usize, link: Option<usize>, run: &mut Vec<Frag>, depth: usize) {
        if depth >= MAX_LAYOUT_DEPTH {
            return;
        }
        let s = &self.styles[node];
        if s.display == Display::None {
            return;
        }
        match &self.d.node(node).kind {
            Kind::Text(text) => {
                if s.pre {
                    for (i, line) in text.replace('\t', "    ").split('\n').enumerate() {
                        if i > 0 {
                            run.push(Frag::Break);
                        }
                        let mut word = String::new();
                        let mut spaces = 0;
                        for ch in line.chars() {
                            if ch == ' ' {
                                if !word.is_empty() {
                                    run.push(Frag::Word { text: std::mem::take(&mut word), node, link });
                                }
                                spaces += 1;
                            } else {
                                if spaces > 0 {
                                    run.push(Frag::Space { node, count: spaces });
                                    spaces = 0;
                                }
                                word.push(ch);
                            }
                        }
                        if !word.is_empty() {
                            run.push(Frag::Word { text: word, node, link });
                        }
                        if spaces > 0 {
                            run.push(Frag::Space { node, count: spaces });
                        }
                    }
                    return;
                }
                if text.starts_with(char::is_whitespace) {
                    Self::push_space(run, node);
                }
                let mut words = text.split_whitespace().peekable();
                while let Some(w) = words.next() {
                    run.push(Frag::Word { text: w.to_string(), node, link });
                    if words.peek().is_some() {
                        run.push(Frag::Space { node, count: 1 });
                    }
                }
                if text.ends_with(char::is_whitespace) && !text.trim().is_empty() {
                    Self::push_space(run, node);
                }
            }
            Kind::Element { name, .. } => {
                let link = self.link_of(node, link);
                match name.as_str() {
                    "br" => run.push(Frag::Break),
                    "img" => {
                        let alt = self.d.attribute(node, "alt").unwrap_or("").trim();
                        if let Some((width, height)) = self.image_size(node, violet::W as i32 - 32) {
                            run.push(Frag::Image { width, height, node, link });
                        } else if !alt.is_empty() {
                            run.push(Frag::Word { text: format!("[{alt}]"), node, link });
                        }
                    }
                    "input" | "button" | "select" | "textarea" => {
                        let (kind, label, is_placeholder, width, height) = self.measure_form_widget(node, violet::W as i32 - 48);
                        run.push(Frag::FormWidget { node, width, height, kind, label, is_placeholder });
                    }
                    _ if matches!(s.display, Display::InlineBlock | Display::InlineFlex) => {
                        let (_, cmax) = self.measure(node, depth + 1);
                        let w = cmax.clamp(16, violet::W as i32 - 32);
                        run.push(Frag::InlineBox { node, width: w, link });
                    }
                    _ => {
                        for &c in &self.d.node(node).children {
                            if self.styles[c].display != Display::None {
                                self.collect(c, link, run, depth + 1);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn lines(&mut self, run: Vec<Frag>, x: i32, width: i32, y: i32, align: Align, depth: usize) -> i32 {
        if width <= 0 {
            return y;
        }
        let has_content = run.iter().any(|f| !matches!(f, Frag::Space { .. } | Frag::Break));
        if !has_content {
            let breaks = run.iter().filter(|f| matches!(f, Frag::Break)).count() as i32;
            if breaks > 0 {
                self.margin = 0;
            }
            return y + breaks * (crate::style::Style::root().font_size * 1.2) as i32;
        }
        self.margin = 0;

        struct InlineBoxSpan {
            items: (usize, usize),
            links: (usize, usize),
            imgs: (usize, usize),
            forms: (usize, usize),
            height: i32,
        }

        struct Placed {
            x: i32,
            width: i32,
            frag: usize,
            text: Option<String>,
            inline_box: Option<InlineBoxSpan>,
        }

        let mut y = y;
        let mut line: Vec<Placed> = Vec::new();
        let mut cursor = 0i32;

        let flush = |b: &mut Self, line: &mut Vec<Placed>, run: &[Frag], y: &mut i32| {
            while line.last().is_some_and(|p| p.text.is_none() && p.inline_box.is_none()) {
                line.pop();
            }
            let mut ascent = 0i32;
            let mut descent = 0i32;
            for p in line.iter() {
                if let Some(ref span) = p.inline_box {
                    ascent = ascent.max(span.height);
                    continue;
                }
                let node = match &run[p.frag] {
                    Frag::Image { height, .. } | Frag::FormWidget { height, .. } => {
                        ascent = ascent.max(*height);
                        descent = descent.max(6);
                        continue;
                    }
                    Frag::Word { node, .. } | Frag::Space { node, .. } => *node,
                    Frag::Break | Frag::InlineBox { .. } => continue,
                };
                let s = &b.styles[node];
                let f = face(b.fonts, s);
                let extra_leading = ((s.font_size * (s.line_height - 1.0).max(0.1)) * 0.5) as i32;
                ascent = ascent.max(f.ascent() + extra_leading);
                descent = descent.max(-f.descent() + extra_leading);
            }
            if line.is_empty() {
                let base = crate::style::Style::root().font_size;
                *y += (base * 1.2) as i32;
                return;
            }
            let used = line.last().map_or(0, |p| p.x + p.width);
            let shift = match align {
                Align::Left => 0,
                Align::Center => (width - used).max(0) / 2,
                Align::Right => (width - used).max(0),
            };
            let baseline = *y + ascent;
            let placed: Vec<Placed> = line.drain(..).collect();
            for (i, p) in placed.iter().enumerate() {
                if let Some(ref span) = p.inline_box {
                    // Position ONLY this inline-block's own emitted range at (x + shift + p.x, baseline - height).
                    let dx = x + shift + p.x;
                    let dy = baseline - span.height;
                    b.shift_output_range(span.items, span.links, span.imgs, span.forms, dx, dy);
                    continue;
                }
                match &run[p.frag] {
                    Frag::Image { height, node, link, .. } => {
                        let wx = x + shift + p.x;
                        let r = Rect::new(wx, baseline - height, wx + p.width, baseline);
                        b.emit_image_slot(*node, r, p.width, *height, *link);
                        continue;
                    }
                    Frag::FormWidget { node, height, kind, label, is_placeholder, .. } => {
                        let wx = x + shift + p.x;
                        let r = Rect::new(wx, baseline - height, wx + p.width, baseline);
                        b.emit_form_widget(*node, r, *kind, label, *is_placeholder);
                        continue;
                    }
                    Frag::Word { node, link, .. } => {
                        let s = &b.styles[*node];
                        if s.visibility_hidden {
                            continue;
                        }
                        let joined = match (placed.get(i + 1), placed.get(i + 2)) {
                            (Some(space), Some(next)) if space.text.is_none() && space.inline_box.is_none() => match &run[next.frag] {
                                Frag::Word { node: n2, link: l2, .. } => *l2 == *link && b.styles[*n2].underline,
                                _ => false,
                            },
                            _ => false,
                        };
                        let underline_end = if joined { x + shift + placed[i + 2].x } else { x + shift + p.x + p.width };
                        let text = p.text.clone().unwrap_or_default();
                        let wx = x + shift + p.x;
                        let f = face(b.fonts, s);
                        let color = b.effective_color(s);
                        if let Some(bg) = s.background {
                            let bg_idx = b.out.items.len();
                            b.out.items.push(Item::Fill {
                                r: Rect::new(wx - 2, baseline - f.ascent() - 1, wx + p.width + 2, baseline - f.descent() + 2),
                                color: bg,
                            });
                            if s.border_radius > 0.5 || s.monospace {
                                b.out.round_radii.insert(bg_idx, s.border_radius.max(4.0));
                            }
                        }
                        b.out.items.push(Item::Text { x: wx, baseline, text, size: f.size(), bold: s.bold, color });
                        if s.underline {
                            let t = (s.font_size / 14.0).max(2.0) as i32;
                            let uy = baseline + (s.font_size * 0.12) as i32;
                            b.out.items.push(Item::Fill { r: Rect::new(wx, uy, underline_end, uy + t), color });
                        }
                        if s.strikethrough {
                            let t = (s.font_size / 14.0).max(2.0) as i32;
                            let sy = baseline - (f.ascent() as f32 * 0.35) as i32;
                            b.out.items.push(Item::Fill { r: Rect::new(wx, sy, wx + p.width, sy + t), color });
                        }
                        if let Some(a) = link
                            && let Some(href) = b.d.attribute(*a, "href")
                        {
                            let r = Rect::new(wx - 6, baseline - ascent, wx + p.width + 6, baseline + descent);
                            b.out.links.push((r, href.to_string()));
                        }
                    }
                    _ => {}
                }
            }
            *y = baseline + descent;
        };

        // Iterate fragments, grouping consecutive adjacent `Frag::Word`s (no Space between them!)
        // so `[` + `1]` or `word` + `,` never split across lines!
        let mut widths: Vec<i32> = Vec::with_capacity(8);
        let mut i = 0usize;
        while i < run.len() {
            match &run[i] {
                Frag::Break => {
                    flush(self, &mut line, &run, &mut y);
                    cursor = 0;
                    i += 1;
                }
                Frag::Space { node, count } => {
                    if cursor == 0 && !self.styles[*node].pre {
                        i += 1;
                        continue;
                    }
                    let w = face(self.fonts, &self.styles[*node]).width(" ") * *count as i32;
                    line.push(Placed { x: cursor, width: w, frag: i, text: None, inline_box: None });
                    cursor += w;
                    i += 1;
                }
                Frag::Image { width: w, .. } => {
                    let w = (*w).min(width);
                    if cursor + w > width && cursor > 0 {
                        flush(self, &mut line, &run, &mut y);
                        cursor = 0;
                    }
                    line.push(Placed { x: cursor, width: w, frag: i, text: Some(String::new()), inline_box: None });
                    cursor += w;
                    i += 1;
                }
                Frag::FormWidget { width: w, .. } => {
                    let w = (*w).min(width);
                    if cursor + w > width && cursor > 0 {
                        flush(self, &mut line, &run, &mut y);
                        cursor = 0;
                    }
                    line.push(Placed { x: cursor, width: w, frag: i, text: Some(String::new()), inline_box: None });
                    cursor += w;
                    i += 1;
                }
                Frag::InlineBox { node, width: bw, link } => {
                    let bw = (*bw).min(width);
                    if cursor + bw > width && cursor > 0 {
                        flush(self, &mut line, &run, &mut y);
                        cursor = 0;
                    }
                    let i0 = self.out.items.len();
                    let l0 = self.out.links.len();
                    let im0 = self.out.images.len();
                    let f0 = self.out.forms.len();
                    let saved_margin = self.margin;
                    self.margin = 0;
                    let bh = self.block(*node, 0, bw, 0, *link, depth + 1);
                    self.margin = saved_margin;
                    let i1 = self.out.items.len();
                    let l1 = self.out.links.len();
                    let im1 = self.out.images.len();
                    let f1 = self.out.forms.len();
                    line.push(Placed {
                        x: cursor,
                        width: bw,
                        frag: i,
                        text: Some(String::new()),
                        inline_box: Some(InlineBoxSpan {
                            items: (i0, i1),
                            links: (l0, l1),
                            imgs: (im0, im1),
                            forms: (f0, f1),
                            height: bh.max(1),
                        }),
                    });
                    cursor += bw;
                    i += 1;
                }
                Frag::Word { .. } => {
                    // Find extent of consecutive adjacent Words (no Space/Break between them).
                    let start = i;
                    let mut group_w = 0i32;
                    widths.clear();
                    while i < run.len() {
                        if let Frag::Word { text, node, .. } = &run[i] {
                            let w = face(self.fonts, &self.styles[*node]).width(text);
                            widths.push(w);
                            group_w += w;
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    // Wrap the whole adjacent word group together if it fits on a fresh line!
                    if cursor > 0 && cursor + group_w > width {
                        flush(self, &mut line, &run, &mut y);
                        cursor = 0;
                    }
                    for (offset, &w) in widths.iter().enumerate() {
                        let frag_idx = start + offset;
                        let Frag::Word { text, node, .. } = &run[frag_idx] else {
                            continue;
                        };
                        if cursor + w > width && cursor > 0 {
                            flush(self, &mut line, &run, &mut y);
                            cursor = 0;
                        }
                        if w <= width {
                            line.push(Placed { x: cursor, width: w, frag: frag_idx, text: Some(text.clone()), inline_box: None });
                            cursor += w;
                            continue;
                        }
                        // A single word wider than the entire line: break cleanly in O(L) time.
                        let f = face(self.fonts, &self.styles[*node]);
                        let mut piece = String::new();
                        let mut pw = 0i32;
                        let mut ch_buf = [0u8; 4];
                        for ch in text.chars() {
                            let cw = f.width(ch.encode_utf8(&mut ch_buf));
                            if pw + cw > width && !piece.is_empty() {
                                line.push(Placed { x: cursor, width: pw, frag: frag_idx, text: Some(std::mem::take(&mut piece)), inline_box: None });
                                flush(self, &mut line, &run, &mut y);
                                cursor = 0;
                                pw = 0;
                            }
                            piece.push(ch);
                            pw += cw;
                        }
                        if !piece.is_empty() {
                            line.push(Placed { x: cursor, width: pw, frag: frag_idx, text: Some(piece), inline_box: None });
                            cursor += pw;
                        }
                    }
                }
            }
        }
        flush(self, &mut line, &run, &mut y);
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_inline_runs_stay_together() {
        // `[` + `1` + `]` across nested spans must not break across lines!
        let html = "<p>hello world foo bar baz qux quux corge grault garply<sup><a href=\"#r1\"><span>[</span>1<span>]</span></a></sup></p>";
        let d = crate::dom::parse(html);
        let sheet = crate::style::Sheet::from_document(&d, &[]);
        let styles = crate::style::compute(&d, &sheet);
        let fonts = Fonts::regular_and_bold();
        let l = layout(&d, &styles, &fonts, 300);
        let mut baselines: Vec<i32> = Vec::new();
        for item in &l.items {
            if let Item::Text { text, baseline, .. } = item
                && matches!(text.as_str(), "[" | "1" | "]")
            {
                baselines.push(*baseline);
            }
        }
        assert_eq!(baselines.len(), 3);
        assert_eq!(baselines[0], baselines[1]);
        assert_eq!(baselines[1], baselines[2]);
    }

    #[test]
    fn flexbox_row_places_items_horizontally_and_centers() {
        let html = r#"<style>.row { display: flex; justify-content: space-between; gap: 10px; }</style>
        <div class="row"><div>Left</div><div>Right</div></div>"#;
        let d = crate::dom::parse(html);
        let sheet = crate::style::Sheet::from_document(&d, &[]);
        let styles = crate::style::compute(&d, &sheet);
        let fonts = Fonts::regular_and_bold();
        let l = layout(&d, &styles, &fonts, 720);
        let left = l.items.iter().find_map(|i| match i { Item::Text { text, x, baseline, .. } if text == "Left" => Some((*x, *baseline)), _ => None }).unwrap();
        let right = l.items.iter().find_map(|i| match i { Item::Text { text, x, baseline, .. } if text == "Right" => Some((*x, *baseline)), _ => None }).unwrap();
        assert_eq!(left.1, right.1, "flex row items should share baseline");
        assert!(right.0 > left.0 + 300, "space-between should push Right near right edge: left={} right={}", left.0, right.0);
    }

    #[test]
    fn emits_interactive_forms_and_compact_select() {
        let html = r#"<form action="/lite/" method="get">
            <input type="hidden" name="kl" value="us-en">
            <input type="search" name="q" placeholder="Search web">
            <select name="df"><option>Any Time</option><option selected>Past Week</option><option>Past Month</option></select>
            <input type="submit" value="Search">
        </form>"#;
        let d = crate::dom::parse(html);
        let sheet = crate::style::Sheet::from_document(&d, &[]);
        let styles = crate::style::compute(&d, &sheet);
        let fonts = Fonts::regular_and_bold();
        let l = layout(&d, &styles, &fonts, 720);
        assert_eq!(l.forms.len(), 3);
        assert_eq!(l.forms[0].kind, FieldKind::Search);
        assert_eq!(l.forms[0].name, "q");
        assert_eq!(l.forms[0].form_action, "/lite/");
        assert_eq!(l.forms[0].hidden_inputs, vec![("kl".into(), "us-en".into())]);
        assert_eq!(l.forms[1].kind, FieldKind::Select);
        assert_eq!(l.forms[2].kind, FieldKind::Submit);
        // Ensure unselected <option> walls do NOT spill onto page!
        for item in &l.items {
            if let Item::Text { text, .. } = item {
                assert!(!text.contains("Any Time"), "unselected option leaked: {text}");
                assert!(!text.contains("Past Month"), "unselected option leaked: {text}");
            }
        }
    }

    #[test]
    fn emits_image_slots_and_fragment_anchors() {
        let html = r#"<h2 id="intro">Intro</h2><p><img src="/hero.png" width="300" height="200" alt="Hero"></p>"#;
        let d = crate::dom::parse(html);
        let sheet = crate::style::Sheet::from_document(&d, &[]);
        let styles = crate::style::compute(&d, &sheet);
        let fonts = Fonts::regular_and_bold();
        let l = layout(&d, &styles, &fonts, 720);
        assert!(l.anchors.contains_key("intro"));
        assert_eq!(l.images.len(), 1);
        assert_eq!(l.images[0].src, "/hero.png");
        assert_eq!(l.images[0].alt, "Hero");
        assert!(l.images[0].rect.width() <= 720);
    }

    #[test]
    fn table_never_overflows_viewport_width() {
        let html = "<table><tr><td>1.</td><td>^</td><td>Supercalifragilisticexpialidocious link title with many words that should wrap inside 720px cleanly</td></tr></table>";
        let d = crate::dom::parse(html);
        let sheet = crate::style::Sheet::from_document(&d, &[]);
        let styles = crate::style::compute(&d, &sheet);
        let fonts = Fonts::regular_and_bold();
        let l = layout(&d, &styles, &fonts, 720);
        for item in &l.items {
            if let Item::Fill { r, .. } = item {
                assert!(r.x1 <= 720, "fill overflowed viewport: {r:?}");
            }
        }
    }

    #[test]
    fn flex_row_does_not_crush_words_and_percent_height_stays_compact() {
        let html = r#"<style>
            .nav { display: flex; gap: 12px; }
            .nav a { padding: 4px 8px; }
            .tall { height: 100%; min-height: 100%; }
        </style>
        <div class="nav"><a href="/1">Install</a><a href="/2">Learn</a><a href="/3">Playground</a><a href="/4">Tools</a><a href="/5">Governance</a><a href="/6">Community</a><a href="/7">Blog</a></div>
        <div class="tall"><div class="tall"><p>Hello GitHub</p></div></div>"#;
        let d = crate::dom::parse(html);
        let sheet = crate::style::Sheet::from_document(&d, &[]);
        let styles = crate::style::compute(&d, &sheet);
        let fonts = Fonts::regular_and_bold();
        let l = layout(&d, &styles, &fonts, 720);
        // None of the nav words should be split mid-word!
        let texts: Vec<&str> = l.items.iter().filter_map(|i| match i { Item::Text { text, .. } => Some(text.as_str()), _ => None }).collect();
        for expected in ["Install", "Playground", "Governance", "Community"] {
            assert!(texts.contains(&expected), "word {expected} was crushed/split! got {texts:?}");
        }
        // `height: 100%` on nested divs must NOT inflate height to 1476px+!
        assert!(l.height < 400, "height: 100% inflated layout to {}", l.height);
    }

    #[test]
    fn svg_img_alt_measures_properly_in_flex_header() {
        let html = r#"<style>.hdr { display: flex; align-items: center; }</style>
        <div class="hdr"><div class="brand"><a href="/"><img src="wordmark.svg" alt="Wikipedia" width="140" height="22"></a></div><form><input type="submit" value="Search"></form></div>"#;
        let d = crate::dom::parse(html);
        let sheet = crate::style::Sheet::from_document(&d, &[]);
        let styles = crate::style::compute(&d, &sheet);
        let fonts = Fonts::regular_and_bold();
        let l = layout(&d, &styles, &fonts, 720);
        let texts: Vec<&str> = l.items.iter().filter_map(|i| match i { Item::Text { text, .. } => Some(text.as_str()), _ => None }).collect();
        assert!(texts.contains(&"[Wikipedia]"), "SVG alt text was split instead of staying intact: {texts:?}");
        assert!(l.height < 160, "Minerva-style flex header should stay compact, got height={}", l.height);
    }

    #[test]
    fn adjacent_inline_blocks_share_baseline_without_double_shift() {
        let html = r#"<style>.tab { display: inline-block; padding: 4px 8px; }</style>
        <div><a class="tab" href="/a">Article</a><a class="tab" href="/t">Talk</a></div>"#;
        let d = crate::dom::parse(html);
        let sheet = crate::style::Sheet::from_document(&d, &[]);
        let styles = crate::style::compute(&d, &sheet);
        let fonts = Fonts::regular_and_bold();
        let l = layout(&d, &styles, &fonts, 720);
        let art = l.items.iter().find_map(|i| match i { Item::Text { text, x, baseline, .. } if text == "Article" => Some((*x, *baseline)), _ => None }).unwrap();
        let talk = l.items.iter().find_map(|i| match i { Item::Text { text, x, baseline, .. } if text == "Talk" => Some((*x, *baseline)), _ => None }).unwrap();
        assert_eq!(art.1, talk.1, "adjacent inline-blocks must share exact baseline: art={art:?} talk={talk:?}");
        assert!(talk.0 > art.0, "Talk must sit to the right of Article");
    }
}
