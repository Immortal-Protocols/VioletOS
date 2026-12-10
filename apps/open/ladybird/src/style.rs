//! Computed style: HTML user-agent defaults, author style sheets (`<style>` and
//! linked sheets, with indexed selectors, ancestor Bloom filtering, CSS custom
//! properties, `@media`/`@layer`/`@supports`), and inline `style` attributes.
//! Lengths are converted to device pixels here (720 px screen = 360 CSS px @ 2×).
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use crate::dom::{Document, Kind, DOCUMENT};
use violet::{rgb, Color};

/// Device pixels per CSS pixel: the 720-pixel-wide screen is a 360 CSS px viewport.
pub const SCALE: f32 = 2.0;
pub const VIEWPORT_CSS_WIDTH: f32 = 360.0;
/// The height below the browser's toolbar, in CSS pixels.
pub const VIEWPORT_CSS_HEIGHT: f32 = 738.0;
const BASE: f32 = 16.0 * SCALE;

/// Hard security & performance bounds for untrusted CSS.
const MAX_RULES: usize = 8_000;
const MAX_CSS_BYTES: usize = 2 << 20;
const MAX_SELECTOR_PARTS: usize = 16;
const MAX_AT_DEPTH: usize = 16;
const MAX_VAR_DEPTH: u8 = 8;
const MAX_STYLE_DEPTH: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    None,
    Block,
    Inline,
    InlineBlock,
    Flex,
    InlineFlex,
    ListItem,
    Table,
    TableRow,
    TableCell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexDirection {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JustifyContent {
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignItems {
    Stretch,
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dim {
    Auto,
    Px(f32),
    Percent(f32),
}

impl Dim {
    pub fn resolve(self, basis: f32) -> Option<f32> {
        match self {
            Dim::Auto => None,
            Dim::Px(v) => Some(v.max(0.0)),
            Dim::Percent(p) => Some((p / 100.0 * basis).max(0.0)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderSide {
    pub width: f32,
    pub color: Color,
}

#[derive(Clone, Debug)]
pub struct Style {
    pub display: Display,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
    pub color: Color,
    pub background: Option<Color>,
    pub align: Align,
    pub pre: bool,
    pub pre_wrap: bool,
    pub nowrap: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub bullets: bool,
    pub line_height: f32,
    pub letter_spacing: f32,
    pub margin_top: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub margin_right: f32,
    pub margin_left_auto: bool,
    pub margin_right_auto: bool,
    pub padding_top: f32,
    pub padding_bottom: f32,
    pub padding_left: f32,
    pub padding_right: f32,
    pub border: Option<Color>,
    pub border_color_hint: Option<Color>,
    pub border_top: Option<BorderSide>,
    pub border_right: Option<BorderSide>,
    pub border_bottom: Option<BorderSide>,
    pub border_left: Option<BorderSide>,
    pub border_radius: f32,
    pub width: Dim,
    pub height: Dim,
    pub min_width: Dim,
    pub max_width: Dim,
    pub min_height: Dim,
    pub max_height: Dim,
    pub box_sizing_border_box: bool,
    pub flex_direction: FlexDirection,
    pub flex_wrap: bool,
    pub justify_content: JustifyContent,
    pub align_items: AlignItems,
    pub row_gap: f32,
    pub column_gap: f32,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Dim,
    pub opacity: f32,
    pub visibility_hidden: bool,
    pub overflow_hidden: bool,
    pub out_of_flow: bool,
    pub offscreen: bool,
    pub visually_hidden: bool,
    vars: Option<Arc<HashMap<String, String>>>,
}

impl Style {
    pub fn root() -> Style {
        Style {
            display: Display::Block,
            font_size: BASE,
            bold: false,
            italic: false,
            monospace: false,
            color: rgb(0, 0, 0),
            background: None,
            align: Align::Left,
            pre: false,
            pre_wrap: false,
            nowrap: false,
            underline: false,
            strikethrough: false,
            bullets: true,
            line_height: 1.25,
            letter_spacing: 0.0,
            margin_top: 0.0,
            margin_bottom: 0.0,
            margin_left: 0.0,
            margin_right: 0.0,
            margin_left_auto: false,
            margin_right_auto: false,
            padding_top: 0.0,
            padding_bottom: 0.0,
            padding_left: 0.0,
            padding_right: 0.0,
            border: None,
            border_color_hint: None,
            border_top: None,
            border_right: None,
            border_bottom: None,
            border_left: None,
            border_radius: 0.0,
            width: Dim::Auto,
            height: Dim::Auto,
            min_width: Dim::Auto,
            max_width: Dim::Auto,
            min_height: Dim::Auto,
            max_height: Dim::Auto,
            box_sizing_border_box: false,
            flex_direction: FlexDirection::Row,
            flex_wrap: false,
            justify_content: JustifyContent::Start,
            align_items: AlignItems::Stretch,
            row_gap: 0.0,
            column_gap: 0.0,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Dim::Auto,
            opacity: 1.0,
            visibility_hidden: false,
            overflow_hidden: false,
            out_of_flow: false,
            offscreen: false,
            visually_hidden: false,
            vars: None,
        }
    }

    /// What a child starts from: inherited CSS properties only.
    fn inherit(&self) -> Style {
        Style {
            display: Display::Inline,
            font_size: self.font_size,
            bold: self.bold,
            italic: self.italic,
            monospace: self.monospace,
            color: self.color,
            background: None,
            align: self.align,
            pre: self.pre,
            pre_wrap: self.pre_wrap,
            nowrap: self.nowrap,
            underline: self.underline,
            strikethrough: self.strikethrough,
            bullets: self.bullets,
            line_height: self.line_height,
            letter_spacing: self.letter_spacing,
            margin_top: 0.0,
            margin_bottom: 0.0,
            margin_left: 0.0,
            margin_right: 0.0,
            margin_left_auto: false,
            margin_right_auto: false,
            padding_top: 0.0,
            padding_bottom: 0.0,
            padding_left: 0.0,
            padding_right: 0.0,
            border: None,
            border_color_hint: None,
            border_top: None,
            border_right: None,
            border_bottom: None,
            border_left: None,
            border_radius: 0.0,
            width: Dim::Auto,
            height: Dim::Auto,
            min_width: Dim::Auto,
            max_width: Dim::Auto,
            min_height: Dim::Auto,
            max_height: Dim::Auto,
            box_sizing_border_box: false,
            flex_direction: FlexDirection::Row,
            flex_wrap: false,
            justify_content: JustifyContent::Start,
            align_items: AlignItems::Stretch,
            row_gap: 0.0,
            column_gap: 0.0,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Dim::Auto,
            opacity: 1.0,
            visibility_hidden: self.visibility_hidden,
            overflow_hidden: false,
            out_of_flow: false,
            offscreen: false,
            visually_hidden: false,
            vars: self.vars.clone(),
        }
    }

    #[inline]
    pub fn is_block(&self) -> bool {
        !matches!(self.display, Display::Inline | Display::InlineBlock | Display::InlineFlex | Display::None)
    }

    #[inline]
    pub fn is_flex(&self) -> bool {
        matches!(self.display, Display::Flex | Display::InlineFlex)
    }

    pub fn border_left_w(&self) -> f32 {
        self.border_left.map_or(0.0, |b| b.width)
    }
    pub fn border_right_w(&self) -> f32 {
        self.border_right.map_or(0.0, |b| b.width)
    }
    pub fn border_top_w(&self) -> f32 {
        self.border_top.map_or(0.0, |b| b.width)
    }
    pub fn border_bottom_w(&self) -> f32 {
        self.border_bottom.map_or(0.0, |b| b.width)
    }

    #[allow(dead_code)]
    pub fn custom_var(&self, name: &str) -> Option<&str> {
        self.vars.as_deref().and_then(|m| m.get(name)).map(String::as_str)
    }

    fn set_all_borders(&mut self, side: Option<BorderSide>) {
        self.border = side.map(|b| b.color);
        self.border_top = side;
        self.border_right = side;
        self.border_bottom = side;
        self.border_left = side;
    }
}

const HIDDEN: &[&str] = &[
    "head", "script", "style", "title", "meta", "link", "base", "template", "svg", "math", "iframe", "object", "embed",
    "canvas", "video", "audio", "source", "track", "map", "area", "datalist", "param", "noembed", "noframes", "dialog",
    "option", "optgroup",
];
const BLOCKS: &[&str] = &[
    "html", "body", "div", "p", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "dl", "dt", "dd", "blockquote", "pre",
    "hr", "thead", "tbody", "tfoot", "caption", "form", "header", "footer", "nav", "section", "article", "aside",
    "main", "figure", "figcaption", "address", "center", "details", "summary", "fieldset", "legend", "hgroup", "menu",
    "dir", "listing", "xmp", "plaintext", "search", "picture", "noscript", "frameset", "frame",
];

/// The HTML user-agent style sheet, with clean mobile defaults.
fn defaults(d: &Document, node: usize, name: &str, s: &mut Style) {
    let em = s.font_size;
    let parent = d.node(node).parent;
    if d.attribute(node, "hidden").is_some()
        || HIDDEN.contains(&name)
        || (name == "input" && d.attribute(node, "type").is_some_and(|t| t.eq_ignore_ascii_case("hidden")))
        || (parent != 0 && d.name(parent) == "details" && d.attribute(parent, "open").is_none() && name != "summary")
    {
        s.display = Display::None;
        return;
    }
    if BLOCKS.contains(&name) {
        s.display = Display::Block;
    }
    match name {
        "body" => {
            s.margin_top = 8.0 * SCALE;
            s.margin_bottom = 8.0 * SCALE;
            s.margin_left = 8.0 * SCALE;
            s.margin_right = 8.0 * SCALE;
        }
        "p" | "dl" | "figure" => {
            s.margin_top = em * 0.75;
            s.margin_bottom = em * 0.75;
        }
        "pre" | "listing" | "xmp" | "plaintext" => {
            s.margin_top = em * 0.75;
            s.margin_bottom = em * 0.75;
            s.padding_top = 8.0 * SCALE;
            s.padding_bottom = 8.0 * SCALE;
            s.padding_left = 10.0 * SCALE;
            s.padding_right = 10.0 * SCALE;
            s.background = Some(rgb(0xf4, 0xf4, 0xf6));
            s.border_radius = 4.0 * SCALE;
            s.monospace = true;
            s.font_size = em * 0.85;
            s.pre = true;
            s.pre_wrap = true;
        }
        "blockquote" => {
            s.margin_top = em * 0.75;
            s.margin_bottom = em * 0.75;
            s.margin_left = 8.0 * SCALE;
            s.margin_right = 8.0 * SCALE;
            s.padding_top = 4.0 * SCALE;
            s.padding_bottom = 4.0 * SCALE;
            s.padding_left = 12.0 * SCALE;
            s.border_left = Some(BorderSide { width: 3.0 * SCALE, color: rgb(0xa8, 0xa8, 0xb4) });
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let (size, margin) = match name {
                "h1" => (1.75, 0.55),
                "h2" => (1.4, 0.65),
                "h3" => (1.17, 0.75),
                "h4" => (1.0, 0.9),
                "h5" => (0.88, 1.0),
                _ => (0.78, 1.1),
            };
            s.font_size = em * size;
            s.bold = true;
            s.margin_top = s.font_size * margin;
            s.margin_bottom = s.font_size * (margin * 0.65);
        }
        "ul" | "ol" | "menu" | "dir" => {
            s.margin_top = em * 0.6;
            s.margin_bottom = em * 0.6;
            s.padding_left = 24.0 * SCALE;
        }
        "li" => s.display = Display::ListItem,
        "dd" => s.margin_left = 24.0 * SCALE,
        "hr" => {
            s.margin_top = em * 0.6;
            s.margin_bottom = em * 0.6;
            s.border = Some(rgb(0xcc, 0xcc, 0xd4));
            s.border_top = Some(BorderSide { width: SCALE, color: rgb(0xcc, 0xcc, 0xd4) });
        }
        "table" => {
            s.display = Display::Table;
            // As in browsers' quirks style sheet, tables do not inherit <center>.
            s.align = Align::Left;
        }
        "tr" => s.display = Display::TableRow,
        "td" | "th" => {
            s.display = Display::TableCell;
            s.padding_top = 2.0 * SCALE;
            s.padding_bottom = 2.0 * SCALE;
            s.padding_left = 3.0 * SCALE;
            s.padding_right = 3.0 * SCALE;
            if name == "th" {
                s.bold = true;
                s.align = Align::Center;
            }
        }
        "caption" | "center" => s.align = Align::Center,
        "b" | "strong" | "dt" | "legend" | "summary" => s.bold = true,
        "i" | "em" | "cite" | "dfn" | "var" => s.italic = true,
        "del" | "s" | "strike" => s.strikethrough = true,
        "small" | "sub" | "sup" => s.font_size = em * 0.83,
        "big" => s.font_size = em * 1.2,
        "a" => {
            if d.attribute(node, "href").is_some() {
                s.color = rgb(0x1a, 0x55, 0xc4);
                s.underline = true;
            }
        }
        "u" | "ins" => s.underline = true,
        "mark" => s.background = Some(rgb(0xff, 0xf2, 0x80)),
        "code" | "kbd" | "samp" | "tt" => {
            s.font_size = em * 0.88;
            s.monospace = true;
            if s.background.is_none() {
                s.background = Some(rgb(0xf0, 0xf0, 0xf4));
            }
        }
        "fieldset" => {
            s.margin_left = 2.0 * SCALE;
            s.set_all_borders(Some(BorderSide { width: SCALE, color: rgb(0xc0, 0xc0, 0xc8) }));
            s.padding_top = 6.0 * SCALE;
            s.padding_bottom = 6.0 * SCALE;
            s.padding_left = 8.0 * SCALE;
            s.padding_right = 8.0 * SCALE;
            s.border_radius = 4.0 * SCALE;
        }
        "details" => {
            s.margin_top = em * 0.4;
            s.margin_bottom = em * 0.4;
        }
        "button" | "input" | "select" => {
            s.display = Display::InlineBlock;
            s.box_sizing_border_box = true;
        }
        "textarea" => {
            s.display = Display::InlineBlock;
            s.pre = true;
            s.pre_wrap = true;
            s.box_sizing_border_box = true;
        }
        _ => {}
    }
    if let Some(align) = d.attribute(node, "align") {
        s.align = parse_align(align).unwrap_or(s.align);
    }
    if let Some(color) = d.attribute(node, "bgcolor").and_then(parse_color) {
        s.background = Some(color);
    }
    if name == "font"
        && let Some(color) = d.attribute(node, "color").and_then(parse_color)
    {
        s.color = color;
    }
    if matches!(name, "table" | "td" | "th" | "img")
        && let Some(w) = d.attribute(node, "width")
        && let Some(dim) = parse_html_dim(w)
    {
        s.width = dim;
    }
}

fn parse_html_dim(v: &str) -> Option<Dim> {
    let v = v.trim();
    if let Some(pc) = v.strip_suffix('%') {
        pc.trim().parse::<f32>().ok().map(Dim::Percent)
    } else {
        v.trim_end_matches("px").trim().parse::<f32>().ok().map(|n| Dim::Px(n * SCALE))
    }
}

fn parse_align(v: &str) -> Option<Align> {
    if v.eq_ignore_ascii_case("left") || v.eq_ignore_ascii_case("start") || v.eq_ignore_ascii_case("justify") {
        Some(Align::Left)
    } else if v.eq_ignore_ascii_case("center") || v.eq_ignore_ascii_case("middle") || v.eq_ignore_ascii_case("-webkit-center") {
        Some(Align::Center)
    } else if v.eq_ignore_ascii_case("right") || v.eq_ignore_ascii_case("end") {
        Some(Align::Right)
    } else {
        None
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match h as i32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (((r + m) * 255.0).round() as u8, ((g + m) * 255.0).round() as u8, ((b + m) * 255.0).round() as u8)
}

pub fn parse_color(v: &str) -> Option<Color> {
    parse_color_for(v, false)
}

pub fn parse_color_for(v: &str, dark: bool) -> Option<Color> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    let lower = v.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("light-dark(").and_then(|s| s.strip_suffix(')')) {
        let mut parts = split_top_level(inner, ',');
        let light = parts.next().unwrap_or("");
        let dark_c = parts.next().unwrap_or(light);
        return parse_color_for(if dark { dark_c } else { light }, dark);
    }
    if let Some(hex) = lower.strip_prefix('#') {
        let mut digits = [0u8; 8];
        if hex.len() > 8 {
            return None;
        }
        for (i, b) in hex.bytes().enumerate() {
            digits[i] = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                _ => return None,
            };
        }
        return match hex.len() {
            3 | 4 => {
                if hex.len() == 4 && digits[3] < 2 {
                    return None;
                }
                Some(rgb(digits[0] * 17, digits[1] * 17, digits[2] * 17))
            }
            6 | 8 => {
                if hex.len() == 8 && digits[6] * 16 + digits[7] < 26 {
                    return None;
                }
                Some(rgb(digits[0] * 16 + digits[1], digits[2] * 16 + digits[3], digits[4] * 16 + digits[5]))
            }
            _ => None,
        };
    }
    if let Some(inner) = lower.strip_prefix("rgba(").or_else(|| lower.strip_prefix("rgb(")) {
        let inner = inner.trim_end_matches(')');
        let parts: Vec<&str> = inner.split([',', ' ', '/']).filter(|p| !p.is_empty()).collect();
        if parts.len() < 3 {
            return None;
        }
        let channel = |p: &str| -> Option<u8> {
            if let Some(pc) = p.strip_suffix('%') {
                Some((pc.parse::<f32>().ok()? * 2.55).clamp(0.0, 255.0) as u8)
            } else {
                Some(p.parse::<f32>().ok()?.clamp(0.0, 255.0) as u8)
            }
        };
        if let Some(alpha) = parts.get(3) {
            let a = alpha
                .strip_suffix('%')
                .map_or_else(|| alpha.parse::<f32>().ok(), |p| p.parse::<f32>().ok().map(|x| x / 100.0))?;
            if a < 0.1 {
                return None;
            }
        }
        return Some(rgb(channel(parts[0])?, channel(parts[1])?, channel(parts[2])?));
    }
    if let Some(inner) = lower.strip_prefix("hsla(").or_else(|| lower.strip_prefix("hsl(")) {
        let inner = inner.trim_end_matches(')');
        let parts: Vec<&str> = inner.split([',', ' ', '/']).filter(|p| !p.is_empty()).collect();
        if parts.len() < 3 {
            return None;
        }
        let h_str = parts[0].trim_end_matches("deg");
        let h = h_str.parse::<f32>().ok()?;
        let s = parts[1].strip_suffix('%')?.parse::<f32>().ok()? / 100.0;
        let l = parts[2].strip_suffix('%')?.parse::<f32>().ok()? / 100.0;
        if let Some(alpha) = parts.get(3) {
            let a = alpha
                .strip_suffix('%')
                .map_or_else(|| alpha.parse::<f32>().ok(), |p| p.parse::<f32>().ok().map(|x| x / 100.0))?;
            if a < 0.1 {
                return None;
            }
        }
        let (r, g, b) = hsl_to_rgb(h, s, l);
        return Some(rgb(r, g, b));
    }
    let named = match lower.as_str() {
        "black" => 0x000000,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "orange" => 0xffa500,
        "purple" => 0x800080,
        "gray" | "grey" => 0x808080,
        "silver" => 0xc0c0c0,
        "maroon" => 0x800000,
        "navy" => 0x000080,
        "teal" => 0x008080,
        "olive" => 0x808000,
        "lime" => 0x00ff00,
        "aqua" | "cyan" => 0x00ffff,
        "fuchsia" | "magenta" => 0xff00ff,
        "darkgray" | "darkgrey" => 0xa9a9a9,
        "lightgray" | "lightgrey" => 0xd3d3d3,
        "dimgray" | "dimgrey" => 0x696969,
        "whitesmoke" => 0xf5f5f5,
        "gainsboro" => 0xdcdcdc,
        "darkblue" => 0x00008b,
        "darkred" => 0x8b0000,
        "darkgreen" => 0x006400,
        "brown" => 0xa52a2a,
        "pink" => 0xffc0cb,
        "gold" => 0xffd700,
        "beige" => 0xf5f5dc,
        "ivory" => 0xfffff0,
        "linen" => 0xfaf0e6,
        "lavender" => 0xe6e6fa,
        "lightblue" => 0xadd8e6,
        "lightyellow" => 0xffffe0,
        "steelblue" => 0x4682b4,
        "slategray" | "slategrey" => 0x708090,
        "lightslategray" | "lightslategrey" => 0x778899,
        "darkslategray" | "darkslategrey" => 0x2f4f4f,
        "crimson" => 0xdc143c,
        "indigo" => 0x4b0082,
        "violet" => 0xee82ee,
        "orangered" => 0xff4500,
        "rebeccapurple" => 0x663399,
        "coral" => 0xff7f50,
        "tomato" => 0xff6347,
        "salmon" => 0xfa8072,
        "khaki" => 0xf0e68c,
        "plum" => 0xdda0dd,
        "orchid" => 0xda70d6,
        "turquoise" => 0x40e0d0,
        "skyblue" => 0x87ceeb,
        "royalblue" => 0x4169e1,
        "dodgerblue" => 0x1e90ff,
        "cornflowerblue" => 0x6495ed,
        "midnightblue" => 0x191970,
        "forestgreen" => 0x228b22,
        "seagreen" => 0x2e8b57,
        "mediumseagreen" => 0x3cb371,
        "lightgreen" => 0x90ee90,
        "chocolate" => 0xd2691e,
        "sienna" => 0xa0522d,
        "tan" => 0xd2b48c,
        "wheat" => 0xf5deb3,
        "snow" => 0xfffafa,
        "ghostwhite" => 0xf8f8ff,
        "aliceblue" => 0xf0f8ff,
        "azure" => 0xf0ffff,
        "mintcream" => 0xf5fffa,
        "honeydew" => 0xf0fff0,
        "seashell" => 0xfff5ee,
        "oldlace" => 0xfdf5e6,
        "cornsilk" => 0xfff8dc,
        "mistyrose" => 0xffe4e1,
        "floralwhite" => 0xfffaf0,
        _ => return None,
    };
    Some(rgb((named >> 16) as u8, (named >> 8) as u8, named as u8))
}

/// A length in device pixels, relative to the element's font size `em`.
fn length(v: &str, em: f32, percent_of: f32) -> Option<f32> {
    let v = v.trim();
    if v == "0" {
        return Some(0.0);
    }
    // Simple `calc(...)` support for common `calc(100% - 20px)` patterns.
    if let Some(inner) = v.strip_prefix("calc(").and_then(|s| s.strip_suffix(')')) {
        return eval_simple_calc(inner, em, percent_of);
    }
    let number = |suffix: &str| v.strip_suffix(suffix).and_then(|n| n.trim().parse::<f32>().ok());
    if let Some(n) = number("px") {
        return Some(n * SCALE);
    }
    if let Some(n) = number("rem") {
        return Some(n * BASE);
    }
    if let Some(n) = number("em") {
        return Some(n * em);
    }
    if let Some(n) = number("ch") {
        return Some(n * em * 0.55);
    }
    if let Some(n) = number("ex") {
        return Some(n * em * 0.5);
    }
    if let Some(n) = number("%") {
        return Some(n / 100.0 * percent_of);
    }
    if let Some(n) = number("pt") {
        return Some(n * 4.0 / 3.0 * SCALE);
    }
    if let Some(n) = number("vw") {
        return Some(n / 100.0 * VIEWPORT_CSS_WIDTH * SCALE);
    }
    if let Some(n) = number("vh") {
        return Some(n / 100.0 * VIEWPORT_CSS_HEIGHT * SCALE);
    }
    if let Some(n) = number("vmin") {
        return Some(n / 100.0 * VIEWPORT_CSS_WIDTH.min(VIEWPORT_CSS_HEIGHT) * SCALE);
    }
    if let Some(n) = number("vmax") {
        return Some(n / 100.0 * VIEWPORT_CSS_WIDTH.max(VIEWPORT_CSS_HEIGHT) * SCALE);
    }
    None
}

fn eval_simple_calc(expr: &str, em: f32, percent_of: f32) -> Option<f32> {
    let mut total = 0.0f32;
    let mut sign = 1.0f32;
    let mut any = false;
    for tok in expr.split_whitespace() {
        match tok {
            "+" => sign = 1.0,
            "-" => sign = -1.0,
            _ => {
                let val = length(tok, em, percent_of)?;
                total += sign * val;
                any = true;
            }
        }
    }
    any.then_some(total)
}

fn parse_dim(v: &str, em: f32) -> Option<Dim> {
    let v = v.trim();
    if v.eq_ignore_ascii_case("auto") || v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("initial") {
        return Some(Dim::Auto);
    }
    if let Some(pc) = v.strip_suffix('%').and_then(|n| n.trim().parse::<f32>().ok()) {
        return Some(Dim::Percent(pc.clamp(0.0, 1000.0)));
    }
    length(v, em, VIEWPORT_CSS_WIDTH * SCALE).map(|px| Dim::Px(px.max(0.0)))
}

fn font_size(v: &str, parent: f32) -> Option<f32> {
    let keyword = match v.trim() {
        "xx-small" => Some(9.0),
        "x-small" => Some(10.0),
        "small" => Some(13.0),
        "medium" => Some(16.0),
        "large" => Some(18.0),
        "x-large" => Some(24.0),
        "xx-large" => Some(32.0),
        "smaller" => return Some(parent * 0.83),
        "larger" => return Some(parent * 1.2),
        _ => None,
    };
    if let Some(k) = keyword {
        return Some(k * SCALE);
    }
    length(v, parent, parent).map(|px| px.clamp(6.0 * SCALE, 64.0 * SCALE))
}

/// Resolve `var(--name)` and `var(--name, fallback)` recursively up to `MAX_VAR_DEPTH`.
fn resolve_vars<'a>(value: &'a str, vars: Option<&HashMap<String, String>>, depth: u8) -> Cow<'a, str> {
    if depth >= MAX_VAR_DEPTH || !value.contains("var(") {
        return Cow::Borrowed(value);
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(idx) = rest.find("var(") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 4..];
        let mut paren = 1usize;
        let mut end = None;
        for (i, ch) in after.char_indices() {
            match ch {
                '(' => paren += 1,
                ')' => {
                    paren -= 1;
                    if paren == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end_idx) = end else {
            out.push_str(&rest[idx..]);
            return Cow::Owned(out);
        };
        let inside = &after[..end_idx];
        let (var_name, fallback) = match split_first_top_level(inside, ',') {
            Some((a, b)) => (a.trim(), Some(b.trim())),
            None => (inside.trim(), None),
        };
        if let Some(val) = vars.and_then(|m| m.get(var_name)) {
            let resolved = resolve_vars(val, vars, depth + 1);
            out.push_str(&resolved);
        } else if let Some(fb) = fallback {
            let resolved = resolve_vars(fb, vars, depth + 1);
            out.push_str(&resolved);
        }
        rest = &after[end_idx + 1..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn split_first_top_level(s: &str, delim: char) -> Option<(&str, &str)> {
    let mut paren = 0usize;
    let mut quote: Option<char> = None;
    for (i, ch) in s.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            c if c == delim && paren == 0 => return Some((&s[..i], &s[i + ch.len_utf8()..])),
            _ => {}
        }
    }
    None
}

fn split_top_level(s: &str, delim: char) -> impl Iterator<Item = &str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<char> = None;
    for (i, ch) in s.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            c if c == delim && paren == 0 && bracket == 0 => {
                parts.push(&s[start..i]);
                start = i + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts.into_iter()
}

fn parse_border_side(lower: &str, em: f32, default_color: Color, dark: bool) -> Option<Option<BorderSide>> {
    let first = lower.split_whitespace().next().unwrap_or("");
    if first == "none" || first == "0" || first == "hidden" || lower.split_whitespace().any(|w| w == "none" || w == "hidden") {
        return Some(None);
    }
    let mut width = SCALE;
    let mut color = None;
    for tok in lower.split_whitespace() {
        if tok == "thin" {
            width = SCALE;
        } else if tok == "medium" {
            width = 2.0 * SCALE;
        } else if tok == "thick" {
            width = 3.0 * SCALE;
        } else if let Some(px) = length(tok, em, 0.0) {
            if px <= 0.0 {
                return Some(None);
            }
            width = px.clamp(1.0, 12.0 * SCALE);
        } else if tok == "currentcolor" {
            color = Some(default_color);
        } else if !matches!(tok, "solid" | "dashed" | "dotted" | "double" | "groove" | "ridge" | "inset" | "outset")
            && let Some(c) = parse_color_for(tok, dark)
        {
            color = Some(c);
        }
    }
    Some(Some(BorderSide { width, color: color.unwrap_or(default_color) }))
}

/// Apply one declaration. `parent_size` is the inherited font size.
fn apply(s: &mut Style, property: &str, raw_value: &str, has_var: bool, parent_size: f32, dark: bool) {
    let resolved = if has_var {
        resolve_vars(raw_value, s.vars.as_deref(), 0)
    } else {
        Cow::Borrowed(raw_value)
    };
    let value = resolved.trim();
    if value.is_empty() {
        return;
    }
    let em = s.font_size;
    let first = value.split_whitespace().next().unwrap_or("");
    match property {
        "display" => {
            if first.eq_ignore_ascii_case("none") {
                s.display = Display::None;
            } else if first.eq_ignore_ascii_case("flex") {
                s.display = Display::Flex;
            } else if first.eq_ignore_ascii_case("inline-flex") {
                s.display = Display::InlineFlex;
            } else if first.eq_ignore_ascii_case("inline-block") {
                s.display = Display::InlineBlock;
            } else if first.eq_ignore_ascii_case("inline") || first.eq_ignore_ascii_case("contents") || first.eq_ignore_ascii_case("inline-table") {
                s.display = Display::Inline;
            } else if first.eq_ignore_ascii_case("list-item") {
                s.display = Display::ListItem;
            } else if first.eq_ignore_ascii_case("table") {
                s.display = Display::Table;
            } else if first.eq_ignore_ascii_case("table-row") {
                s.display = Display::TableRow;
            } else if first.eq_ignore_ascii_case("table-cell") {
                s.display = Display::TableCell;
            } else if first.eq_ignore_ascii_case("block")
                || first.eq_ignore_ascii_case("grid")
                || first.eq_ignore_ascii_case("flow-root")
                || first.eq_ignore_ascii_case("table-row-group")
                || first.eq_ignore_ascii_case("table-header-group")
                || first.eq_ignore_ascii_case("table-footer-group")
                || first.eq_ignore_ascii_case("table-caption")
            {
                s.display = Display::Block;
            }
        }
        "visibility" => {
            if first.eq_ignore_ascii_case("hidden") || first.eq_ignore_ascii_case("collapse") {
                s.visibility_hidden = true;
            } else if first.eq_ignore_ascii_case("visible") {
                s.visibility_hidden = false;
            }
        }
        "position" => {
            s.out_of_flow = first.eq_ignore_ascii_case("fixed") || first.eq_ignore_ascii_case("absolute");
        }
        "transform" => {
            let compact: String = value.to_ascii_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
            if compact == "none" || compact.contains("translate(0,0)") || compact.contains("translatex(0)") {
                s.offscreen = false;
            } else if compact.contains("translate(-100%")
                || compact.contains("translatex(-100%")
                || compact.contains("translate3d(-100%")
                || compact.contains("translate(100%")
                || compact.contains("translatex(100%")
            {
                s.offscreen = true;
            }
        }
        "left" | "top" => {
            if let Some(px) = length(first, em, VIEWPORT_CSS_WIDTH * SCALE)
                && px <= -500.0 * SCALE
            {
                s.offscreen = true;
            }
        }
        "opacity" => {
            if let Ok(op) = first.parse::<f32>() {
                s.opacity = op.clamp(0.0, 1.0);
                if s.opacity <= 0.01 {
                    s.visually_hidden = true;
                }
            }
        }
        "clip" => {
            let compact: String = value.to_ascii_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
            if compact.starts_with("rect(")
                && (compact.contains("0,0,0,0")
                    || compact.contains("0px,0px,0px,0px")
                    || compact.contains("1px,1px,1px,1px")
                    || compact.contains("0,0,1px,0")
                    || compact.contains("1px,1px"))
            {
                s.visually_hidden = true;
            }
        }
        "clip-path" => {
            let lower = value.to_ascii_lowercase();
            if lower.contains("inset(50%)") || lower.contains("inset(100%)") || lower.contains("polygon(0") {
                s.visually_hidden = true;
            }
        }
        "overflow" | "overflow-x" | "overflow-y" => {
            s.overflow_hidden = first.eq_ignore_ascii_case("hidden") || first.eq_ignore_ascii_case("clip");
        }
        "color" => {
            if let Some(c) = parse_color_for(value, dark) {
                s.color = c;
            }
        }
        "background-color" => {
            if first.eq_ignore_ascii_case("transparent") || first.eq_ignore_ascii_case("none") {
                s.background = None;
            } else if let Some(c) = parse_color_for(value, dark) {
                s.background = Some(c);
            }
        }
        "background" => {
            if first.eq_ignore_ascii_case("none") || first.eq_ignore_ascii_case("transparent") {
                s.background = None;
            } else if let Some(c) = parse_color_for(value, dark).or_else(|| value.split_whitespace().find_map(|w| parse_color_for(w, dark))) {
                s.background = Some(c);
            }
        }
        "font-weight" => {
            if first.eq_ignore_ascii_case("bold") || first.eq_ignore_ascii_case("bolder") {
                s.bold = true;
            } else if first.eq_ignore_ascii_case("normal") || first.eq_ignore_ascii_case("lighter") {
                s.bold = false;
            } else if let Ok(w) = first.parse::<u32>() {
                s.bold = w >= 600;
            }
        }
        "font-style" => {
            if first.eq_ignore_ascii_case("italic") || first.eq_ignore_ascii_case("oblique") {
                s.italic = true;
            } else if first.eq_ignore_ascii_case("normal") {
                s.italic = false;
            }
        }
        "font-family" => {
            let lower = value.to_ascii_lowercase();
            s.monospace = lower.contains("monospace") || lower.contains("courier") || lower.contains("consolas") || lower.contains("menlo") || lower.contains("fira code");
        }
        "font-size" => {
            let lower = value.to_ascii_lowercase();
            if let Some(px) = font_size(&lower, parent_size) {
                s.font_size = px;
            }
        }
        "font" => {
            let lower = value.to_ascii_lowercase();
            for word in lower.split_whitespace() {
                if word == "bold" || word.parse::<u32>().is_ok_and(|w| w >= 600) {
                    s.bold = true;
                } else if word == "italic" || word == "oblique" {
                    s.italic = true;
                } else if word.contains("monospace") {
                    s.monospace = true;
                }
                if word.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    let mut parts = word.split('/');
                    if let Some(sz) = parts.next().and_then(|p| font_size(p, parent_size)) {
                        s.font_size = sz;
                    }
                    if let Some(lh) = parts.next() {
                        apply_line_height(s, lh);
                    }
                }
            }
        }
        "line-height" => apply_line_height(s, first),
        "letter-spacing" => {
            if first.eq_ignore_ascii_case("normal") {
                s.letter_spacing = 0.0;
            } else if let Some(px) = length(first, em, 0.0) {
                s.letter_spacing = px.clamp(-2.0 * SCALE, 8.0 * SCALE);
            }
        }
        "text-align" => s.align = parse_align(first).unwrap_or(s.align),
        "text-decoration" | "text-decoration-line" => {
            let lower = value.to_ascii_lowercase();
            if first.eq_ignore_ascii_case("none") {
                s.underline = false;
                s.strikethrough = false;
            } else {
                if lower.contains("underline") {
                    s.underline = true;
                }
                if lower.contains("line-through") {
                    s.strikethrough = true;
                }
            }
        }
        "white-space" => {
            if first.eq_ignore_ascii_case("pre") {
                s.pre = true;
                s.pre_wrap = false;
                s.nowrap = false;
            } else if first.eq_ignore_ascii_case("pre-wrap") || first.eq_ignore_ascii_case("pre-line") || first.eq_ignore_ascii_case("break-spaces") {
                s.pre = true;
                s.pre_wrap = true;
                s.nowrap = false;
            } else if first.eq_ignore_ascii_case("nowrap") {
                s.nowrap = true;
                s.pre = false;
            } else if first.eq_ignore_ascii_case("normal") {
                s.pre = false;
                s.pre_wrap = false;
                s.nowrap = false;
            }
        }
        "list-style" | "list-style-type" => {
            s.bullets = !value.to_ascii_lowercase().contains("none");
        }
        "box-sizing" => {
            if first.eq_ignore_ascii_case("border-box") {
                s.box_sizing_border_box = true;
            } else if first.eq_ignore_ascii_case("content-box") {
                s.box_sizing_border_box = false;
            }
        }
        "width" => {
            if let Some(d) = parse_dim(first, em) {
                s.width = d;
            }
        }
        "height" => {
            if let Some(d) = parse_dim(first, em) {
                s.height = d;
            }
        }
        "min-width" => {
            if let Some(d) = parse_dim(first, em) {
                s.min_width = d;
            }
        }
        "max-width" => {
            if let Some(d) = parse_dim(first, em) {
                s.max_width = d;
            }
        }
        "min-height" => {
            if let Some(d) = parse_dim(first, em) {
                s.min_height = d;
            }
        }
        "max-height" => {
            if let Some(d) = parse_dim(first, em) {
                s.max_height = d;
            }
        }
        "margin" => {
            let tokens: Vec<&str> = value.split_whitespace().collect();
            let parse_m = |p: &str| {
                if p.eq_ignore_ascii_case("auto") {
                    (0.0, true)
                } else {
                    (length(p, em, VIEWPORT_CSS_WIDTH * SCALE).unwrap_or(0.0).clamp(0.0, 160.0 * SCALE), false)
                }
            };
            let (t, r, b, l) = match tokens.as_slice() {
                [a] => {
                    let a = parse_m(a);
                    (a, a, a, a)
                }
                [a, b] => {
                    let (a, b) = (parse_m(a), parse_m(b));
                    (a, b, a, b)
                }
                [a, b, c] => {
                    let (a, b, c) = (parse_m(a), parse_m(b), parse_m(c));
                    (a, b, c, b)
                }
                [a, b, c, d, ..] => (parse_m(a), parse_m(b), parse_m(c), parse_m(d)),
                [] => return,
            };
            s.margin_top = t.0;
            s.margin_right = r.0;
            s.margin_bottom = b.0;
            s.margin_left = l.0;
            s.margin_right_auto = r.1;
            s.margin_left_auto = l.1;
        }
        "padding" => {
            let parts: Vec<f32> = value
                .split_whitespace()
                .map(|p| length(p, em, VIEWPORT_CSS_WIDTH * SCALE).unwrap_or(0.0).clamp(0.0, 160.0 * SCALE))
                .collect();
            let (top, right, bottom, left) = match parts.as_slice() {
                [a] => (*a, *a, *a, *a),
                [a, b] => (*a, *b, *a, *b),
                [a, b, c] => (*a, *b, *c, *b),
                [a, b, c, d, ..] => (*a, *b, *c, *d),
                [] => return,
            };
            (s.padding_top, s.padding_right, s.padding_bottom, s.padding_left) = (top, right, bottom, left);
        }
        "margin-top" | "margin-bottom" | "margin-left" | "margin-right" | "padding-top" | "padding-bottom" | "padding-left" | "padding-right" => {
            if property == "margin-left" && first.eq_ignore_ascii_case("auto") {
                s.margin_left = 0.0;
                s.margin_left_auto = true;
                return;
            }
            if property == "margin-right" && first.eq_ignore_ascii_case("auto") {
                s.margin_right = 0.0;
                s.margin_right_auto = true;
                return;
            }
            let Some(px) = length(first, em, VIEWPORT_CSS_WIDTH * SCALE) else {
                return;
            };
            let px = px.clamp(0.0, 160.0 * SCALE);
            match property {
                "margin-top" => s.margin_top = px,
                "margin-bottom" => s.margin_bottom = px,
                "margin-left" => {
                    s.margin_left = px;
                    s.margin_left_auto = false;
                }
                "margin-right" => {
                    s.margin_right = px;
                    s.margin_right_auto = false;
                }
                "padding-top" => s.padding_top = px,
                "padding-bottom" => s.padding_bottom = px,
                "padding-left" => s.padding_left = px,
                _ => s.padding_right = px,
            }
        }
        "border" => {
            let lower = value.to_ascii_lowercase();
            if let Some(side) = parse_border_side(&lower, em, s.color, dark) {
                s.set_all_borders(side);
            }
        }
        "border-top" => {
            let lower = value.to_ascii_lowercase();
            if let Some(side) = parse_border_side(&lower, em, s.color, dark) {
                s.border_top = side;
                if let Some(b) = side {
                    s.border = Some(b.color);
                }
            }
        }
        "border-right" => {
            let lower = value.to_ascii_lowercase();
            if let Some(side) = parse_border_side(&lower, em, s.color, dark) {
                s.border_right = side;
            }
        }
        "border-bottom" => {
            let lower = value.to_ascii_lowercase();
            if let Some(side) = parse_border_side(&lower, em, s.color, dark) {
                s.border_bottom = side;
                if let Some(b) = side {
                    s.border = Some(b.color);
                }
            }
        }
        "border-left" => {
            let lower = value.to_ascii_lowercase();
            if let Some(side) = parse_border_side(&lower, em, s.color, dark) {
                s.border_left = side;
            }
        }
        "border-color" => {
            if let Some(c) = parse_color_for(first, dark) {
                s.border_color_hint = Some(c);
                let mut any = false;
                for side in [&mut s.border_top, &mut s.border_right, &mut s.border_bottom, &mut s.border_left] {
                    if let Some(b) = side {
                        b.color = c;
                        any = true;
                    }
                }
                if any {
                    s.border = Some(c);
                }
            }
        }
        "border-width" => {
            if let Some(px) = length(first, em, 0.0) {
                if px <= 0.0 {
                    s.set_all_borders(None);
                } else {
                    let w = px.clamp(1.0, 12.0 * SCALE);
                    let col = s.border_color_hint.or(s.border).unwrap_or(s.color);
                    for side in [&mut s.border_top, &mut s.border_right, &mut s.border_bottom, &mut s.border_left] {
                        match side {
                            Some(b) => b.width = w,
                            None => *side = Some(BorderSide { width: w, color: col }),
                        }
                    }
                    s.border = Some(col);
                }
            }
        }
        "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" => {
            if let Some(px) = length(first, em, 0.0) {
                let target = match property {
                    "border-top-width" => &mut s.border_top,
                    "border-right-width" => &mut s.border_right,
                    "border-bottom-width" => &mut s.border_bottom,
                    _ => &mut s.border_left,
                };
                if px <= 0.0 {
                    *target = None;
                } else {
                    let w = px.clamp(1.0, 12.0 * SCALE);
                    let col = s.border_color_hint.or(s.border).unwrap_or(s.color);
                    *target = Some(BorderSide { width: w, color: target.map_or(col, |b| b.color) });
                }
            }
        }
        "border-style" => {
            if first.eq_ignore_ascii_case("none") || first.eq_ignore_ascii_case("hidden") {
                s.set_all_borders(None);
            }
        }
        "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style" => {
            if first.eq_ignore_ascii_case("none") || first.eq_ignore_ascii_case("hidden") {
                match property {
                    "border-top-style" => s.border_top = None,
                    "border-right-style" => s.border_right = None,
                    "border-bottom-style" => s.border_bottom = None,
                    _ => s.border_left = None,
                }
            }
        }
        "border-radius" => {
            if let Some(px) = length(first, em, 40.0 * SCALE) {
                s.border_radius = px.clamp(0.0, 48.0 * SCALE);
            }
        }
        "flex-direction" => {
            if first.eq_ignore_ascii_case("row") {
                s.flex_direction = FlexDirection::Row;
            } else if first.eq_ignore_ascii_case("row-reverse") {
                s.flex_direction = FlexDirection::RowReverse;
            } else if first.eq_ignore_ascii_case("column") {
                s.flex_direction = FlexDirection::Column;
            } else if first.eq_ignore_ascii_case("column-reverse") {
                s.flex_direction = FlexDirection::ColumnReverse;
            }
        }
        "flex-wrap" => {
            if first.eq_ignore_ascii_case("wrap") || first.eq_ignore_ascii_case("wrap-reverse") {
                s.flex_wrap = true;
            } else if first.eq_ignore_ascii_case("nowrap") {
                s.flex_wrap = false;
            }
        }
        "flex-flow" => {
            for tok in value.split_whitespace() {
                if tok.eq_ignore_ascii_case("row") {
                    s.flex_direction = FlexDirection::Row;
                } else if tok.eq_ignore_ascii_case("column") {
                    s.flex_direction = FlexDirection::Column;
                } else if tok.eq_ignore_ascii_case("wrap") {
                    s.flex_wrap = true;
                } else if tok.eq_ignore_ascii_case("nowrap") {
                    s.flex_wrap = false;
                }
            }
        }
        "justify-content" => {
            if first.eq_ignore_ascii_case("center") {
                s.justify_content = JustifyContent::Center;
            } else if first.eq_ignore_ascii_case("flex-end") || first.eq_ignore_ascii_case("end") || first.eq_ignore_ascii_case("right") {
                s.justify_content = JustifyContent::End;
            } else if first.eq_ignore_ascii_case("space-between") {
                s.justify_content = JustifyContent::SpaceBetween;
            } else if first.eq_ignore_ascii_case("space-around") {
                s.justify_content = JustifyContent::SpaceAround;
            } else if first.eq_ignore_ascii_case("space-evenly") {
                s.justify_content = JustifyContent::SpaceEvenly;
            } else if first.eq_ignore_ascii_case("flex-start") || first.eq_ignore_ascii_case("start") || first.eq_ignore_ascii_case("left") {
                s.justify_content = JustifyContent::Start;
            }
        }
        "align-items" => {
            if first.eq_ignore_ascii_case("center") {
                s.align_items = AlignItems::Center;
            } else if first.eq_ignore_ascii_case("flex-start") || first.eq_ignore_ascii_case("start") || first.eq_ignore_ascii_case("baseline") {
                s.align_items = AlignItems::Start;
            } else if first.eq_ignore_ascii_case("flex-end") || first.eq_ignore_ascii_case("end") {
                s.align_items = AlignItems::End;
            } else if first.eq_ignore_ascii_case("stretch") {
                s.align_items = AlignItems::Stretch;
            }
        }
        "gap" => {
            let mut it = value.split_whitespace();
            if let Some(a) = it.next().and_then(|t| length(t, em, VIEWPORT_CSS_WIDTH * SCALE)) {
                let a = a.clamp(0.0, 80.0 * SCALE);
                s.row_gap = a;
                s.column_gap = it
                    .next()
                    .and_then(|t| length(t, em, VIEWPORT_CSS_WIDTH * SCALE))
                    .map_or(a, |b| b.clamp(0.0, 80.0 * SCALE));
            }
        }
        "row-gap" => {
            if let Some(px) = length(first, em, VIEWPORT_CSS_HEIGHT * SCALE) {
                s.row_gap = px.clamp(0.0, 80.0 * SCALE);
            }
        }
        "column-gap" => {
            if let Some(px) = length(first, em, VIEWPORT_CSS_WIDTH * SCALE) {
                s.column_gap = px.clamp(0.0, 80.0 * SCALE);
            }
        }
        "flex-grow" => {
            if let Ok(n) = first.parse::<f32>() {
                s.flex_grow = n.clamp(0.0, 100.0);
            }
        }
        "flex-shrink" => {
            if let Ok(n) = first.parse::<f32>() {
                s.flex_shrink = n.clamp(0.0, 100.0);
            }
        }
        "flex-basis" => {
            if let Some(d) = parse_dim(first, em) {
                s.flex_basis = d;
            }
        }
        "flex" => {
            let toks: Vec<&str> = value.split_whitespace().collect();
            match toks.as_slice() {
                [a] if a.eq_ignore_ascii_case("none") => {
                    s.flex_grow = 0.0;
                    s.flex_shrink = 0.0;
                    s.flex_basis = Dim::Auto;
                }
                [a] if a.eq_ignore_ascii_case("auto") => {
                    s.flex_grow = 1.0;
                    s.flex_shrink = 1.0;
                    s.flex_basis = Dim::Auto;
                }
                [a] => {
                    if let Ok(g) = a.parse::<f32>() {
                        s.flex_grow = g.max(0.0);
                        s.flex_shrink = 1.0;
                        s.flex_basis = Dim::Px(0.0);
                    } else if let Some(b) = parse_dim(a, em) {
                        s.flex_grow = 1.0;
                        s.flex_basis = b;
                    }
                }
                [a, b] => {
                    if let Ok(g) = a.parse::<f32>() {
                        s.flex_grow = g.max(0.0);
                    }
                    if let Ok(sh) = b.parse::<f32>() {
                        s.flex_shrink = sh.max(0.0);
                    } else if let Some(bs) = parse_dim(b, em) {
                        s.flex_basis = bs;
                    }
                }
                [a, b, c, ..] => {
                    if let Ok(g) = a.parse::<f32>() {
                        s.flex_grow = g.max(0.0);
                    }
                    if let Ok(sh) = b.parse::<f32>() {
                        s.flex_shrink = sh.max(0.0);
                    }
                    if let Some(bs) = parse_dim(c, em) {
                        s.flex_basis = bs;
                    }
                }
                [] => {}
            }
        }
        _ => {}
    }
}

fn apply_line_height(s: &mut Style, tok: &str) {
    if tok.eq_ignore_ascii_case("normal") {
        s.line_height = 1.25;
    } else if let Ok(n) = tok.parse::<f32>() {
        s.line_height = n.clamp(1.0, 3.0);
    } else if let Some(px) = length(tok, s.font_size, s.font_size) {
        if s.font_size > 0.0 {
            s.line_height = (px / s.font_size).clamp(1.0, 3.0);
        }
    }
}

#[derive(Clone, Debug)]
struct Decl {
    property: String,
    value: String,
    important: bool,
    has_var: bool,
    is_custom: bool,
}

fn parse_declarations(block: &str) -> Vec<Decl> {
    let mut out = Vec::new();
    for raw in split_top_level(block, ';') {
        let Some((k, v)) = raw.split_once(':') else {
            continue;
        };
        let prop_raw = k.trim();
        if prop_raw.is_empty() {
            continue;
        }
        let is_custom = prop_raw.starts_with("--");
        let property = if is_custom { prop_raw.to_string() } else { prop_raw.to_ascii_lowercase() };
        let v_trim = v.trim();
        let (val_clean, important) = if let Some(stripped) = strip_important(v_trim) {
            (stripped.trim(), true)
        } else {
            (v_trim, false)
        };
        if val_clean.is_empty() {
            continue;
        }
        let has_var = val_clean.contains("var(");
        out.push(Decl {
            property,
            value: val_clean.to_string(),
            important,
            has_var,
            is_custom,
        });
    }
    out
}

fn strip_important(v: &str) -> Option<&str> {
    let b = v.as_bytes();
    if b.len() >= 10 && b[b.len() - 10..].eq_ignore_ascii_case(b"!important") {
        Some(&v[..v.len() - 10])
    } else {
        None
    }
}

// Selectors: compound selectors of type, #id, .class, [attr op val], and
// pseudo-classes (:first-child, :last-child, :only-child, :nth-child, :not,
// :empty, :checked, :link, :root), joined by descendant, >, +, ~ combinators.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Combinator {
    Descendant,
    Child,
    AdjSibling,
    GenSibling,
}

#[derive(Clone, Debug)]
enum AttrOp {
    Exists,
    Exact(String),
    Word(String),
    Prefix(String),
    Suffix(String),
    Substr(String),
    Dash(String),
}

#[derive(Clone, Debug)]
struct AttrMatch {
    name: String,
    op: AttrOp,
    case_insensitive: bool,
}

#[derive(Clone, Debug)]
enum Pseudo {
    Link,
    FirstChild,
    LastChild,
    OnlyChild,
    Empty,
    Checked,
    Disabled,
    NthChild(i32, i32), // a*n + b (1-based)
    Not(Box<Compound>),
}

#[derive(Clone, Debug, Default)]
struct Compound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<AttrMatch>,
    pseudos: Vec<Pseudo>,
    /// Combinator linking this compound to the one to its left (which is `parts[i + 1]`).
    combinator: Option<Combinator>,
}

#[derive(Debug)]
struct Selector {
    /// Rightmost first (`parts[0]` matches the target element).
    parts: Vec<Compound>,
    specificity: u32,
    /// 64-bit Bloom mask of ancestor tag/id/class tokens required for descendant/child parts.
    ancestor_bloom: u64,
}

#[derive(Debug)]
struct Rule {
    selector: Selector,
    decl_block: usize,
    order: usize,
}

/// Fast 64-bit 2-bit bloom hash for tag/id/class strings.
#[inline]
fn bloom_bits(prefix: u8, s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ (prefix as u64);
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let b1 = 1u64 << (h & 63);
    let b2 = 1u64 << ((h >> 17) & 63);
    b1 | b2
}

fn node_bloom(d: &Document, node: usize) -> u64 {
    let Kind::Element { name, .. } = &d.node(node).kind else {
        return 0;
    };
    let mut mask = bloom_bits(b't', name);
    if let Some(id) = d.attribute(node, "id") {
        mask |= bloom_bits(b'#', id);
    }
    if let Some(cls) = d.attribute(node, "class") {
        for c in cls.split_whitespace() {
            mask |= bloom_bits(b'.', c);
        }
    }
    mask
}

fn parse_nth(raw: &str) -> Option<(i32, i32)> {
    let s: String = raw.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    if s == "odd" {
        return Some((2, 1));
    }
    if s == "even" {
        return Some((2, 0));
    }
    if let Ok(b) = s.parse::<i32>() {
        return Some((0, b));
    }
    let n_pos = s.find('n')?;
    let a_str = &s[..n_pos];
    let b_str = &s[n_pos + 1..];
    let a = match a_str {
        "" | "+" => 1,
        "-" => -1,
        _ => a_str.parse::<i32>().ok()?,
    };
    let b = if b_str.is_empty() { 0 } else { b_str.parse::<i32>().ok()? };
    Some((a, b))
}

fn parse_attr_match(inner: &str) -> Option<AttrMatch> {
    let mut s = inner.trim();
    if s.is_empty() {
        return None;
    }
    let mut case_insensitive = false;
    if s.len() > 2 && (s.ends_with(" i") || s.ends_with(" I")) {
        case_insensitive = true;
        s = s[..s.len() - 2].trim_end();
    }
    if let Some(eq) = s.find('=') {
        let before = &s[..eq];
        let val_raw = s[eq + 1..].trim();
        let val = val_raw
            .strip_prefix('"')
            .and_then(|x| x.strip_suffix('"'))
            .or_else(|| val_raw.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
            .unwrap_or(val_raw)
            .to_string();
        let (name_raw, op) = if let Some(n) = before.strip_suffix('~') {
            (n, AttrOp::Word(val))
        } else if let Some(n) = before.strip_suffix('^') {
            (n, AttrOp::Prefix(val))
        } else if let Some(n) = before.strip_suffix('$') {
            (n, AttrOp::Suffix(val))
        } else if let Some(n) = before.strip_suffix('*') {
            (n, AttrOp::Substr(val))
        } else if let Some(n) = before.strip_suffix('|') {
            (n, AttrOp::Dash(val))
        } else {
            (before, AttrOp::Exact(val))
        };
        let name = name_raw.trim().to_ascii_lowercase();
        if name.is_empty() {
            return None;
        }
        Some(AttrMatch { name, op, case_insensitive })
    } else {
        Some(AttrMatch { name: s.to_ascii_lowercase(), op: AttrOp::Exists, case_insensitive })
    }
}

fn parse_compound(text: &str, allow_not: bool) -> Option<Compound> {
    let mut c = Compound::default();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let ident = |i: &mut usize| {
        let start = *i;
        while *i < chars.len() && (chars[*i].is_alphanumeric() || chars[*i] == '-' || chars[*i] == '_' || chars[*i] as u32 > 0x7f) {
            *i += 1;
        }
        chars[start..*i].iter().collect::<String>()
    };
    while i < chars.len() {
        match chars[i] {
            '*' => i += 1,
            '#' => {
                i += 1;
                let id = ident(&mut i);
                if id.is_empty() {
                    return None;
                }
                c.id = Some(id);
            }
            '.' => {
                i += 1;
                let cls = ident(&mut i);
                if cls.is_empty() {
                    return None;
                }
                c.classes.push(cls);
            }
            '[' => {
                let mut j = i + 1;
                let mut quote: Option<char> = None;
                while j < chars.len() {
                    if let Some(q) = quote {
                        if chars[j] == q {
                            quote = None;
                        }
                    } else if chars[j] == '"' || chars[j] == '\'' {
                        quote = Some(chars[j]);
                    } else if chars[j] == ']' {
                        break;
                    }
                    j += 1;
                }
                if j >= chars.len() {
                    return None;
                }
                let inner: String = chars[i + 1..j].iter().collect();
                c.attrs.push(parse_attr_match(&inner)?);
                i = j + 1;
            }
            ':' => {
                i += 1;
                if i < chars.len() && chars[i] == ':' {
                    // Pseudo-element (::before, ::after, etc.) — skip rule.
                    return None;
                }
                let pseudo = ident(&mut i).to_ascii_lowercase();
                if i < chars.len() && chars[i] == '(' {
                    // Parse balanced argument inside (...)
                    let mut depth = 1usize;
                    let start = i + 1;
                    i += 1;
                    while i < chars.len() && depth > 0 {
                        match chars[i] {
                            '(' => depth += 1,
                            ')' => depth -= 1,
                            _ => {}
                        }
                        i += 1;
                    }
                    if depth != 0 {
                        return None;
                    }
                    let arg: String = chars[start..i - 1].iter().collect();
                    match pseudo.as_str() {
                        "nth-child" => {
                            let (a, b) = parse_nth(&arg)?;
                            c.pseudos.push(Pseudo::NthChild(a, b));
                        }
                        "not" if allow_not => {
                            let inner = parse_compound(arg.trim(), false)?;
                            c.pseudos.push(Pseudo::Not(Box::new(inner)));
                        }
                        "is" | "where" if allow_not => {
                            // Support single simple selector inside :is()/:where().
                            let first_arg = arg.split(',').next()?.trim();
                            let inner = parse_compound(first_arg, false)?;
                            if let Some(t) = inner.tag {
                                c.tag = Some(t);
                            }
                            if let Some(id) = inner.id {
                                c.id = Some(id);
                            }
                            c.classes.extend(inner.classes);
                            c.attrs.extend(inner.attrs);
                            c.pseudos.extend(inner.pseudos);
                        }
                        _ => return None,
                    }
                } else {
                    match pseudo.as_str() {
                        "link" | "any-link" => c.pseudos.push(Pseudo::Link),
                        "root" => c.tag = Some("html".into()),
                        "first-child" => c.pseudos.push(Pseudo::FirstChild),
                        "last-child" => c.pseudos.push(Pseudo::LastChild),
                        "only-child" => c.pseudos.push(Pseudo::OnlyChild),
                        "empty" => c.pseudos.push(Pseudo::Empty),
                        "checked" => c.pseudos.push(Pseudo::Checked),
                        "disabled" => c.pseudos.push(Pseudo::Disabled),
                        // `:visited`, `:hover`, `:focus`, `:active`, `:target` do not match static unvisited elements.
                        _ => return None,
                    }
                }
            }
            ch if ch.is_alphabetic() => c.tag = Some(ident(&mut i).to_ascii_lowercase()),
            _ => return None,
        }
    }
    Some(c)
}

/// Tokenize a selector into compounds and combinators (` `, `>`, `+`, `~`) while
/// respecting `[...]` and `(...)`.
fn tokenize_selector(text: &str) -> Option<Vec<(String, Option<Combinator>)>> {
    let chars: Vec<char> = text.trim().chars().collect();
    if chars.is_empty() {
        return None;
    }
    let mut out: Vec<(String, Option<Combinator>)> = Vec::new();
    let mut cur = String::new();
    let mut pending_comb: Option<Combinator> = None;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<char> = None;
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if let Some(q) = quote {
            cur.push(ch);
            if ch == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            cur.push(ch);
            i += 1;
            continue;
        }
        if ch == '(' {
            paren += 1;
            cur.push(ch);
            i += 1;
            continue;
        }
        if ch == ')' {
            paren = paren.saturating_sub(1);
            cur.push(ch);
            i += 1;
            continue;
        }
        if ch == '[' {
            bracket += 1;
            cur.push(ch);
            i += 1;
            continue;
        }
        if ch == ']' {
            bracket = bracket.saturating_sub(1);
            cur.push(ch);
            i += 1;
            continue;
        }
        if paren == 0 && bracket == 0 {
            if ch.is_whitespace() {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), pending_comb));
                    pending_comb = Some(Combinator::Descendant);
                } else if pending_comb.is_none() && !out.is_empty() {
                    pending_comb = Some(Combinator::Descendant);
                }
                i += 1;
                continue;
            }
            if matches!(ch, '>' | '+' | '~') {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), pending_comb));
                }
                if out.is_empty() {
                    return None;
                }
                pending_comb = Some(match ch {
                    '>' => Combinator::Child,
                    '+' => Combinator::AdjSibling,
                    _ => Combinator::GenSibling,
                });
                i += 1;
                continue;
            }
        }
        cur.push(ch);
        i += 1;
    }
    if !cur.is_empty() {
        out.push((cur, pending_comb));
    }
    if out.is_empty() || out.len() > MAX_SELECTOR_PARTS {
        return None;
    }
    Some(out)
}

fn parse_selector(text: &str) -> Option<Selector> {
    let tokens = tokenize_selector(text)?;
    let mut parts: Vec<Compound> = Vec::with_capacity(tokens.len());
    for (tok, comb) in tokens {
        let mut compound = parse_compound(&tok, true)?;
        compound.combinator = comb;
        parts.push(compound);
    }
    let specificity: u32 = parts
        .iter()
        .map(|p| {
            p.id.is_some() as u32 * 10000
                + (p.classes.len() + p.attrs.len() + p.pseudos.len()) as u32 * 100
                + p.tag.is_some() as u32
        })
        .sum();
    parts.reverse();
    // Compute ancestor bloom mask for all strictly-ancestor compounds (reached via Descendant/Child).
    let mut ancestor_bloom = 0u64;
    let mut only_ancestors = true;
    for i in 0..parts.len().saturating_sub(1) {
        match parts[i].combinator {
            Some(Combinator::Descendant | Combinator::Child) if only_ancestors => {
                let anc = &parts[i + 1];
                if let Some(t) = &anc.tag {
                    ancestor_bloom |= bloom_bits(b't', t);
                }
                if let Some(id) = &anc.id {
                    ancestor_bloom |= bloom_bits(b'#', id);
                }
                for cls in &anc.classes {
                    ancestor_bloom |= bloom_bits(b'.', cls);
                }
            }
            _ => {
                only_ancestors = false;
            }
        }
    }
    Some(Selector { parts, specificity, ancestor_bloom })
}

pub fn media_applies(query: &str) -> bool {
    media_applies_with_dark(query, false)
}

pub fn media_applies_with_dark(query: &str, dark: bool) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    // Comma-separated media query list: true if ANY query matches.
    q.split(',').any(|branch| media_branch_applies(branch.trim(), dark))
}

fn media_branch_applies(q: &str, dark: bool) -> bool {
    if q.is_empty() {
        return true;
    }
    if q.contains("print") && !q.contains("screen") && !q.contains("all") {
        return false;
    }
    if q.contains("prefers-color-scheme: dark") || q.contains("prefers-color-scheme:dark") {
        if !dark {
            return false;
        }
    }
    if q.contains("prefers-color-scheme: light") || q.contains("prefers-color-scheme:light") {
        if dark {
            return false;
        }
    }
    let width = VIEWPORT_CSS_WIDTH;
    for (feature, at_least) in [("min-width", true), ("max-width", false)] {
        let mut rest = q;
        while let Some(i) = rest.find(feature) {
            rest = &rest[i + feature.len()..];
            let value: String = rest
                .trim_start_matches([' ', ':'])
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.' || c.is_alphabetic())
                .collect();
            let px = length(&value, 16.0 * SCALE, 0.0).map(|d| d / SCALE).unwrap_or(0.0);
            if (at_least && width < px) || (!at_least && width > px) {
                return false;
            }
        }
    }
    true
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start + 2..].find("*/").map_or("", |end| &rest[start + 2 + end + 2..]);
    }
    out.push_str(rest);
    out
}

fn parse_sheet_inner(css: &str, rules: &mut Vec<Rule>, decl_blocks: &mut Vec<Vec<Decl>>, dark: bool, depth: usize) {
    if depth >= MAX_AT_DEPTH || rules.len() >= MAX_RULES {
        return;
    }
    let bytes = css.as_bytes();
    let mut i = 0;
    while i < bytes.len() && rules.len() < MAX_RULES {
        // Skip whitespace and stray semicolons.
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b';') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        // Scan prelude up to `{` or statement-ending `;` (for `@import`, `@charset`, `@layer a, b;`).
        let start = i;
        let mut quote: Option<u8> = None;
        let mut found_open = None;
        let mut found_semi = None;
        while i < bytes.len() {
            let b = bytes[i];
            if let Some(q) = quote {
                if b == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if b == q {
                    quote = None;
                }
            } else if b == b'"' || b == b'\'' {
                quote = Some(b);
            } else if b == b'{' {
                found_open = Some(i);
                break;
            } else if b == b';' {
                found_semi = Some(i);
                break;
            }
            i += 1;
        }
        if let Some(semi) = found_semi {
            i = semi + 1;
            continue;
        }
        let Some(open) = found_open else {
            break;
        };
        let prelude = css[start..open].trim();
        // Find matching close brace while respecting quoted strings.
        let mut brace_depth = 0usize;
        let mut close = open;
        let mut q2: Option<u8> = None;
        let mut j = open;
        while j < bytes.len() {
            let b = bytes[j];
            if let Some(q) = q2 {
                if b == b'\\' && j + 1 < bytes.len() {
                    j += 2;
                    continue;
                }
                if b == q {
                    q2 = None;
                }
            } else if b == b'"' || b == b'\'' {
                q2 = Some(b);
            } else if b == b'{' {
                brace_depth += 1;
            } else if b == b'}' {
                brace_depth -= 1;
                if brace_depth == 0 {
                    close = j;
                    break;
                }
            }
            j += 1;
        }
        if close == open {
            break;
        }
        let body = &css[open + 1..close];
        if let Some(at) = prelude.strip_prefix('@') {
            let at_lower = at.to_ascii_lowercase();
            if let Some(query) = at_lower.strip_prefix("media") {
                if media_applies_with_dark(query, dark) {
                    parse_sheet_inner(body, rules, decl_blocks, dark, depth + 1);
                }
            } else if at_lower.starts_with("layer") {
                parse_sheet_inner(body, rules, decl_blocks, dark, depth + 1);
            } else if let Some(cond) = at_lower.strip_prefix("supports") {
                if !cond.trim_start().starts_with("not") {
                    parse_sheet_inner(body, rules, decl_blocks, dark, depth + 1);
                }
            }
        } else {
            let decls = parse_declarations(body);
            if !decls.is_empty() {
                let block_idx = decl_blocks.len();
                let mut added = false;
                for sel_str in split_top_level(prelude, ',') {
                    if rules.len() >= MAX_RULES {
                        break;
                    }
                    if let Some(selector) = parse_selector(sel_str) {
                        let order = rules.len();
                        rules.push(Rule { selector, decl_block: block_idx, order });
                        added = true;
                    }
                }
                if added {
                    decl_blocks.push(decls);
                }
            }
        }
        i = close + 1;
    }
}

fn parse_sheet(css: &str, rules: &mut Vec<Rule>, decl_blocks: &mut Vec<Vec<Decl>>, dark: bool) {
    if rules.len() >= MAX_RULES {
        return;
    }
    let clean = strip_comments(css);
    parse_sheet_inner(&clean, rules, decl_blocks, dark, 0);
}

fn matches_attr(d: &Document, node: usize, am: &AttrMatch) -> bool {
    let Some(actual) = d.attribute(node, &am.name) else {
        return false;
    };
    let eq = |a: &str, b: &str| if am.case_insensitive { a.eq_ignore_ascii_case(b) } else { a == b };
    match &am.op {
        AttrOp::Exists => true,
        AttrOp::Exact(v) => eq(actual, v),
        AttrOp::Word(v) => !v.is_empty() && actual.split_whitespace().any(|w| eq(w, v)),
        AttrOp::Prefix(v) => {
            if v.is_empty() {
                false
            } else if am.case_insensitive {
                actual.to_ascii_lowercase().starts_with(&v.to_ascii_lowercase())
            } else {
                actual.starts_with(v.as_str())
            }
        }
        AttrOp::Suffix(v) => {
            if v.is_empty() {
                false
            } else if am.case_insensitive {
                actual.to_ascii_lowercase().ends_with(&v.to_ascii_lowercase())
            } else {
                actual.ends_with(v.as_str())
            }
        }
        AttrOp::Substr(v) => {
            if v.is_empty() {
                false
            } else if am.case_insensitive {
                actual.to_ascii_lowercase().contains(&v.to_ascii_lowercase())
            } else {
                actual.contains(v.as_str())
            }
        }
        AttrOp::Dash(v) => eq(actual, v) || (actual.len() > v.len() && actual.as_bytes()[v.len()] == b'-' && eq(&actual[..v.len()], v)),
    }
}

fn matches_pseudo(d: &Document, node: usize, name: &str, p: &Pseudo) -> bool {
    match p {
        Pseudo::Link => name == "a" && d.attribute(node, "href").is_some(),
        Pseudo::FirstChild => d.element_child_position(node).is_some_and(|(pos, _)| pos == 1),
        Pseudo::LastChild => d.element_child_position(node).is_some_and(|(pos, total)| pos == total),
        Pseudo::OnlyChild => d.element_child_position(node).is_some_and(|(pos, total)| pos == 1 && total == 1),
        Pseudo::Empty => d.is_empty_element(node),
        Pseudo::Checked => d.attribute(node, "checked").is_some(),
        Pseudo::Disabled => d.attribute(node, "disabled").is_some(),
        Pseudo::NthChild(a, b) => {
            let Some((pos, _)) = d.element_child_position(node) else {
                return false;
            };
            let p = pos as i32;
            if *a == 0 {
                p == *b
            } else {
                let diff = p - *b;
                (diff % *a == 0) && (diff / *a >= 0)
            }
        }
        Pseudo::Not(inner) => !matches_compound(d, node, inner),
    }
}

fn matches_compound(d: &Document, node: usize, c: &Compound) -> bool {
    let Kind::Element { name, .. } = &d.node(node).kind else {
        return false;
    };
    if c.tag.as_ref().is_some_and(|t| t != name) {
        return false;
    }
    if let Some(id) = &c.id
        && d.attribute(node, "id") != Some(id.as_str())
    {
        return false;
    }
    if !c.classes.is_empty() {
        let classes = d.attribute(node, "class").unwrap_or("");
        if !c.classes.iter().all(|wanted| classes.split_whitespace().any(|have| have == wanted)) {
            return false;
        }
    }
    if !c.attrs.is_empty() && !c.attrs.iter().all(|a| matches_attr(d, node, a)) {
        return false;
    }
    if !c.pseudos.is_empty() && !c.pseudos.iter().all(|p| matches_pseudo(d, node, name, p)) {
        return false;
    }
    true
}

fn matches_selector_from(d: &Document, node: usize, parts: &[Compound], idx: usize) -> bool {
    if !matches_compound(d, node, &parts[idx]) {
        return false;
    }
    if idx + 1 >= parts.len() {
        return true;
    }
    match parts[idx].combinator.unwrap_or(Combinator::Descendant) {
        Combinator::Child => {
            let parent = d.node(node).parent;
            parent != 0 && d.is_element(parent) && matches_selector_from(d, parent, parts, idx + 1)
        }
        Combinator::Descendant => {
            let mut cur = d.node(node).parent;
            while cur != 0 && d.is_element(cur) {
                if matches_selector_from(d, cur, parts, idx + 1) {
                    return true;
                }
                cur = d.node(cur).parent;
            }
            false
        }
        Combinator::AdjSibling => {
            let Some(prev) = d.prev_element_sibling(node) else {
                return false;
            };
            matches_selector_from(d, prev, parts, idx + 1)
        }
        Combinator::GenSibling => {
            let mut cur = d.prev_element_sibling(node);
            while let Some(prev) = cur {
                if matches_selector_from(d, prev, parts, idx + 1) {
                    return true;
                }
                cur = d.prev_element_sibling(prev);
            }
            false
        }
    }
}

fn matches(d: &Document, node: usize, s: &Selector, ancestor_bloom: u64) -> bool {
    if (ancestor_bloom & s.ancestor_bloom) != s.ancestor_bloom {
        return false;
    }
    matches_selector_from(d, node, &s.parts, 0)
}

pub struct Sheet {
    rules: Vec<Rule>,
    decl_blocks: Vec<Vec<Decl>>,
    /// Rules bucketed by rightmost id, class, or tag so each element only tests relevant rules.
    by_id: HashMap<String, Vec<usize>>,
    by_class: HashMap<String, Vec<usize>>,
    by_tag: HashMap<String, Vec<usize>>,
    universal: Vec<usize>,
    dark: bool,
}

impl Sheet {
    /// The linked style sheets, then every `<style>` in the document, in order.
    pub fn from_document(d: &Document, linked: &[String]) -> Sheet {
        Self::from_document_with_dark(d, linked, false)
    }

    pub fn from_document_with_dark(d: &Document, linked: &[String], dark: bool) -> Sheet {
        let mut rules = Vec::new();
        let mut decl_blocks = Vec::new();
        let mut total_bytes = 0usize;
        for css in linked {
            if total_bytes >= MAX_CSS_BYTES || rules.len() >= MAX_RULES {
                break;
            }
            let take = css.len().min(MAX_CSS_BYTES - total_bytes);
            let mut end = take;
            while end > 0 && !css.is_char_boundary(end) {
                end -= 1;
            }
            total_bytes += end;
            parse_sheet(&css[..end], &mut rules, &mut decl_blocks, dark);
        }
        for (i, n) in d.nodes.iter().enumerate() {
            if total_bytes >= MAX_CSS_BYTES || rules.len() >= MAX_RULES {
                break;
            }
            if let Kind::Element { name, .. } = &n.kind
                && name == "style"
                && d.attribute(i + 1, "media").is_none_or(|m| media_applies_with_dark(m, dark))
            {
                let css = d.text(i + 1);
                let take = css.len().min(MAX_CSS_BYTES - total_bytes);
                let mut end = take;
                while end > 0 && !css.is_char_boundary(end) {
                    end -= 1;
                }
                total_bytes += end;
                parse_sheet(&css[..end], &mut rules, &mut decl_blocks, dark);
            }
        }
        let mut sheet = Sheet {
            rules,
            decl_blocks,
            by_id: HashMap::new(),
            by_class: HashMap::new(),
            by_tag: HashMap::new(),
            universal: Vec::new(),
            dark,
        };
        for (i, r) in sheet.rules.iter().enumerate() {
            let c = &r.selector.parts[0];
            if let Some(id) = &c.id {
                sheet.by_id.entry(id.clone()).or_default().push(i);
            } else if let Some(class) = c.classes.first() {
                sheet.by_class.entry(class.clone()).or_default().push(i);
            } else if let Some(tag) = &c.tag {
                sheet.by_tag.entry(tag.clone()).or_default().push(i);
            } else {
                sheet.universal.push(i);
            }
        }
        sheet
    }

    fn candidates_into(&self, d: &Document, node: usize, seen: &mut [u32], stamp: u32, out: &mut Vec<usize>) {
        out.clear();
        let mut push_bucket = |bucket: &[usize]| {
            for &idx in bucket {
                if seen[idx] != stamp {
                    seen[idx] = stamp;
                    out.push(idx);
                }
            }
        };
        push_bucket(&self.universal);
        if let Some(v) = self.by_tag.get(d.name(node)) {
            push_bucket(v);
        }
        if let Some(id) = d.attribute(node, "id")
            && let Some(v) = self.by_id.get(id)
        {
            push_bucket(v);
        }
        if let Some(cls) = d.attribute(node, "class") {
            for class in cls.split_whitespace() {
                if let Some(v) = self.by_class.get(class) {
                    push_bucket(v);
                }
            }
        }
    }

    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }
}

/// The computed style of every node, by handle (index 0 is unused).
/// Iterative traversal with ancestor Bloom filter and zero-alloc candidate gathering.
pub fn compute(d: &Document, sheet: &Sheet) -> Vec<Style> {
    let mut styles = vec![Style::root(); d.nodes.len() + 1];
    let mut seen = vec![0u32; sheet.rules.len()];
    let mut stamp = 0u32;
    let mut candidates: Vec<usize> = Vec::with_capacity(64);
    let mut matched: Vec<&Rule> = Vec::with_capacity(32);

    // Explicit stack: (node, parent_idx_or_0, ancestor_bloom, depth)
    let mut stack: Vec<(usize, usize, u64, usize)> = Vec::with_capacity(128);
    let root_style = Style::root();
    for &c in d.node(DOCUMENT).children.iter().rev() {
        stack.push((c, 0, 0u64, 1));
    }

    while let Some((node, parent_idx, ancestor_bloom, depth)) = stack.pop() {
        if depth > MAX_STYLE_DEPTH {
            continue;
        }
        let parent = if parent_idx == 0 { &root_style } else { &styles[parent_idx] };
        let mut s = parent.inherit();
        let mut next_bloom = ancestor_bloom;

        if let Kind::Element { name, .. } = &d.node(node).kind {
            defaults(d, node, name, &mut s);
            if s.display != Display::None {
                stamp = stamp.wrapping_add(1);
                if stamp == 0 {
                    seen.fill(0);
                    stamp = 1;
                }
                sheet.candidates_into(d, node, &mut seen, stamp, &mut candidates);
                matched.clear();
                for &idx in &candidates {
                    let r = &sheet.rules[idx];
                    if matches(d, node, &r.selector, ancestor_bloom) {
                        matched.push(r);
                    }
                }
                if matched.len() > 1 {
                    matched.sort_unstable_by_key(|r| (r.selector.specificity, r.order));
                }
                let inline = d.attribute(node, "style").map(parse_declarations);
                let inline_slice = inline.as_deref().unwrap_or(&[]);

                // Pass 1: apply custom properties (`--*`) first so `var()` in the same element sees them.
                let mut custom_updates: Option<HashMap<String, String>> = None;
                let mut apply_custom = |decl: &Decl| {
                    if decl.is_custom {
                        let map = custom_updates.get_or_insert_with(|| {
                            s.vars.as_deref().cloned().unwrap_or_default()
                        });
                        let val = if decl.has_var {
                            resolve_vars(&decl.value, Some(map), 0).into_owned()
                        } else {
                            decl.value.clone()
                        };
                        map.insert(decl.property.clone(), val);
                    }
                };
                for r in &matched {
                    for decl in &sheet.decl_blocks[r.decl_block] {
                        if !decl.important {
                            apply_custom(decl);
                        }
                    }
                }
                for decl in inline_slice {
                    if !decl.important {
                        apply_custom(decl);
                    }
                }
                for r in &matched {
                    for decl in &sheet.decl_blocks[r.decl_block] {
                        if decl.important {
                            apply_custom(decl);
                        }
                    }
                }
                for decl in inline_slice {
                    if decl.important {
                        apply_custom(decl);
                    }
                }
                if let Some(map) = custom_updates {
                    s.vars = Some(Arc::new(map));
                }

                // Pass 2: normal declarations, then `!important` declarations.
                let parent_size = parent.font_size;
                for r in &matched {
                    for decl in &sheet.decl_blocks[r.decl_block] {
                        if !decl.is_custom && !decl.important {
                            apply(&mut s, &decl.property, &decl.value, decl.has_var, parent_size, sheet.dark);
                        }
                    }
                }
                for decl in inline_slice {
                    if !decl.is_custom && !decl.important {
                        apply(&mut s, &decl.property, &decl.value, decl.has_var, parent_size, sheet.dark);
                    }
                }
                for r in &matched {
                    for decl in &sheet.decl_blocks[r.decl_block] {
                        if !decl.is_custom && decl.important {
                            apply(&mut s, &decl.property, &decl.value, decl.has_var, parent_size, sheet.dark);
                        }
                    }
                }
                for decl in inline_slice {
                    if !decl.is_custom && decl.important {
                        apply(&mut s, &decl.property, &decl.value, decl.has_var, parent_size, sheet.dark);
                    }
                }

                // Hide offscreen/hidden fixed/absolute drawers & overlays (e.g. Wikipedia's `#mw-mf-page-left`)
                // so they never consume in-flow flex width or viewport height.
                if s.out_of_flow && (s.visibility_hidden || s.offscreen) {
                    s.visually_hidden = true;
                }
                // Detect common screen-reader-only (`width: 1px; height: 1px; overflow: hidden`) hides.
                if s.overflow_hidden
                    && matches!(s.width, Dim::Px(w) if w <= SCALE + 0.5)
                    && matches!(s.height, Dim::Px(h) if h <= SCALE + 0.5)
                {
                    s.visually_hidden = true;
                }
                if s.visually_hidden {
                    s.display = Display::None;
                }

                // Keep text legible on the 360 CSS px mobile screen.
                s.font_size = s.font_size.max(10.0 * SCALE);
                next_bloom |= node_bloom(d, node);
            }
        } else {
            s.display = Display::Inline;
        }

        let hidden = s.display == Display::None;
        styles[node] = s;
        if !hidden {
            for &c in d.node(node).children.iter().rev() {
                stack.push((c, node, next_bloom, depth + 1));
            }
        }
    }
    styles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colors_and_media() {
        assert_eq!(parse_color("#fff"), Some(rgb(255, 255, 255)));
        assert_eq!(parse_color("rgb(10, 20, 30)"), Some(rgb(10, 20, 30)));
        assert_eq!(parse_color("rgba(0,0,0,0)"), None);
        assert_eq!(parse_color("hsl(0, 100%, 50%)"), Some(rgb(255, 0, 0)));
        assert_eq!(parse_color_for("light-dark(#eee, #222)", false), Some(rgb(0xee, 0xee, 0xee)));
        assert_eq!(parse_color_for("light-dark(#eee, #222)", true), Some(rgb(0x22, 0x22, 0x22)));
        assert!(media_applies("screen and (max-width: 600px)"));
        assert!(!media_applies("(min-width: 1024px)"));
        assert!(!media_applies("print"));
        assert!(media_applies_with_dark("(prefers-color-scheme: dark)", true));
        assert!(!media_applies_with_dark("(prefers-color-scheme: dark)", false));
    }

    #[test]
    fn applies_author_styles() {
        let d = crate::dom::parse("<style>.big{font-size:2em} div > p{color:red} #x{display:none}</style><div><p class=big>a</p></div><p id=x>b</p>");
        let sheet = Sheet::from_document(&d, &[]);
        let styles = compute(&d, &sheet);
        let ps: Vec<usize> = (1..=d.nodes.len()).filter(|&n| d.name(n) == "p").collect();
        assert_eq!(styles[ps[0]].color, rgb(255, 0, 0));
        assert_eq!(styles[ps[0]].font_size, 64.0);
        assert_eq!(styles[ps[1]].display, Display::None);
    }

    #[test]
    fn custom_properties_and_fallback() {
        let html = "<style>:root { --brand: #112233; --pad: 12px; } p { color: var(--brand); padding-left: var(--pad); background: var(--missing, #abcdef); }</style><p>hi</p>";
        let d = crate::dom::parse(html);
        let sheet = Sheet::from_document(&d, &[]);
        let styles = compute(&d, &sheet);
        let p = d.find(DOCUMENT, "p").unwrap();
        assert_eq!(styles[p].color, rgb(0x11, 0x22, 0x33));
        assert_eq!(styles[p].padding_left, 12.0 * SCALE);
        assert_eq!(styles[p].background, Some(rgb(0xab, 0xcd, 0xef)));
    }

    #[test]
    fn advanced_selectors_and_wikipedia_dropdown_hiding() {
        let html = r#"<style>
            .cb:not(:checked) ~ .menu { display: none; }
            li:first-child { color: red; }
            li:nth-child(even) { color: blue; }
            a[href^="https://"] { font-weight: bold; }
            .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; }
        </style>
        <div><input type="checkbox" class="cb"><div class="menu">Hidden Menu</div></div>
        <ul><li>1</li><li>2</li></ul>
        <a href="https://example.com">link</a>
        <span class="sr">screen reader</span>"#;
        let d = crate::dom::parse(html);
        let sheet = Sheet::from_document(&d, &[]);
        let styles = compute(&d, &sheet);
        let menu = (1..=d.nodes.len()).find(|&n| d.attribute(n, "class") == Some("menu")).unwrap();
        assert_eq!(styles[menu].display, Display::None);
        let lis: Vec<usize> = (1..=d.nodes.len()).filter(|&n| d.name(n) == "li").collect();
        assert_eq!(styles[lis[0]].color, rgb(255, 0, 0));
        assert_eq!(styles[lis[1]].color, rgb(0, 0, 255));
        let a = d.find(DOCUMENT, "a").unwrap();
        assert!(styles[a].bold);
        let sr = (1..=d.nodes.len()).find(|&n| d.attribute(n, "class") == Some("sr")).unwrap();
        assert_eq!(styles[sr].display, Display::None);
    }

    #[test]
    fn flex_and_box_sizing_properties() {
        let html = "<style>.f { display: flex; flex-direction: row; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 8px; box-sizing: border-box; max-width: 300px; border-radius: 6px; }</style><div class=f><span>a</span></div>";
        let d = crate::dom::parse(html);
        let sheet = Sheet::from_document(&d, &[]);
        let styles = compute(&d, &sheet);
        let div = d.find(DOCUMENT, "div").unwrap();
        assert_eq!(styles[div].display, Display::Flex);
        assert!(styles[div].flex_wrap);
        assert_eq!(styles[div].justify_content, JustifyContent::SpaceBetween);
        assert_eq!(styles[div].align_items, AlignItems::Center);
        assert_eq!(styles[div].column_gap, 8.0 * SCALE);
        assert!(styles[div].box_sizing_border_box);
        assert_eq!(styles[div].max_width, Dim::Px(300.0 * SCALE));
        assert_eq!(styles[div].border_radius, 6.0 * SCALE);
    }

    #[test]
    fn huge_css_bomb_is_capped() {
        let css = ".a { color: red; }\n".repeat(30_000);
        let d = crate::dom::parse("<p>hi</p>");
        let sheet = Sheet::from_document(&d, &[css]);
        assert!(sheet.rule_count() <= MAX_RULES);
    }

    #[test]
    fn visited_tailwind_zero_border_and_closed_details() {
        let html = r#"<style>
            * { border-width: 0; border-style: solid; border-color: #e5e7eb; }
            a { color: #000000; }
            a:visited { color: #828282; }
        </style>
        <a href="https://example.com">HN Title</a>
        <p>No border</p>
        <details><summary>caches</summary><div id="hidden-cache">Archive.org</div></details>
        <details open><summary>shown</summary><div id="open-cache">Visible</div></details>"#;
        let d = crate::dom::parse(html);
        let sheet = Sheet::from_document(&d, &[]);
        let styles = compute(&d, &sheet);
        let a = d.find(DOCUMENT, "a").unwrap();
        assert_eq!(styles[a].color, rgb(0, 0, 0), ":visited must not color unvisited links");
        let p = d.find(DOCUMENT, "p").unwrap();
        assert!(styles[p].border_top.is_none() && styles[p].border_left.is_none(), "border-width:0 must not create borders");
        let closed = (1..=d.nodes.len()).find(|&n| d.attribute(n, "id") == Some("hidden-cache")).unwrap();
        let opened = (1..=d.nodes.len()).find(|&n| d.attribute(n, "id") == Some("open-cache")).unwrap();
        assert_eq!(styles[closed].display, Display::None);
        assert_ne!(styles[opened].display, Display::None);
    }

    #[test]
    fn hides_offscreen_fixed_drawers() {
        let html = r#"<style>
            #mw-mf-page-left { position: fixed; visibility: hidden; min-width: 275px; transform: translate(-100%, 0); }
        </style>
        <div class="minerva-header"><div id="mw-mf-page-left">Drawer</div><div class="branding-box">Wikipedia</div></div>"#;
        let d = crate::dom::parse(html);
        let sheet = Sheet::from_document(&d, &[]);
        let styles = compute(&d, &sheet);
        let drawer = (1..=d.nodes.len()).find(|&n| d.attribute(n, "id") == Some("mw-mf-page-left")).unwrap();
        assert_eq!(styles[drawer].display, Display::None);
    }
}
