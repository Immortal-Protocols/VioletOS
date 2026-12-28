//! Messages in the phone's own look (Studio): bitchat's one public conversation. One page: its name, how many phones are near as the figure, then the conversation: theirs on the left
//! in the tiles' grey with the sender's name over the first of a run, yours on the right in black; a time between runs more than five minutes apart; at the foot one field with the black
//! key that sends inside its end. With nothing said and nobody near, one quiet line where the conversation would be. The page scrolls as one and stands at its end.
//!
//! The distances are those of every page (faceplate/studio.rs) and, for what is said, those of the talk with Violet (docs/design/os-store/v22.md: words of 16/24, 16 beside and 10 over and
//! under them, 4 between two of one person). It had a scale of its own: 14/20, 12 over and under, corners of 19.
use violet::faceplate::{self as fp, interactions::messages as im, kit, studio as st, touch::Pressed, Style, Typography};
use violet::{select, shop::parts as p, Canvas, Rect};

/// A new time line between runs more than this apart (seconds; `timeGap` 5 minutes).
pub const TIME_GAP: i64 = im::TIME_GAP as i64 * 60;
/// What is said: its corner (one line of it is a capsule), over and under its words and beside them, at most so much of the page's width, between two of a run and between two runs.
pub const CORNER: f32 = 22.0;
pub const PAD_Y: f32 = 10.0;
pub const PAD_X: f32 = 16.0;
pub const WIDEST: f32 = im::bubble::WIDEST;
pub const RUN: f32 = 4.0;
pub const BETWEEN: f32 = 20.0;
/// The field, a capsule as high as a bar, and the key that sends, as far from its end as from its top and foot.
pub const FIELD: f32 = st::SEARCH_H;
pub const SEND: f32 = 44.0;
const SEND_IN: f32 = (FIELD - SEND) / 2.0;

/// The page and the foot stand 12 in from the glass.
pub const SIDE: f32 = st::FOOT_SIDE;
/// What scrolls ends 24 under the last that was said.
pub const END: f32 = 24.0;
pub const WIDE: f32 = 360.0 - 2.0 * SIDE;
/// Where the conversation begins.
pub const THREAD_TOP: f32 = st::FIGURE_END;
/// A time: so much over it (none under the head), and under it.
const TIME_OVER: f32 = 16.0;
const TIME_UNDER: f32 = st::UNDER;
/// A sender's name stands where their words begin, 4 over them.
const WHO_UNDER: f32 = 4.0;
/// The words in the field.
const FIELD_IN: f32 = st::IN;

/// What is said in the field when it is empty.
pub const PLACEHOLDER: &str = "Message everyone nearby";
/// The quiet line.
pub const NOBODY: &str = "No one nearby yet. Phones running bitchat within reach show here.";

/// The page's small type: a name, a time.
pub fn body() -> Style {
    p::body()
}
/// What is said, and what one writes.
pub fn said_style() -> Style {
    kit::reading()
}
pub fn field_style() -> Style {
    kit::reading()
}

// ---------------------------------------------------------------- the conversation laid out

/// One message as the page shows it: who said it (empty for yours), the words, and when
/// (seconds since 1970).
#[derive(Clone, Debug)]
pub struct Said<'a> {
    pub who: &'a str,
    pub text: &'a str,
    pub mine: bool,
    pub at: i64,
}

/// What stands on the page under the head, in page coordinates (0 at the top of what scrolls).
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Time { top: f32, label: String },
    Who { top: f32, name: String },
    Bubble { x: f32, y: f32, w: f32, h: f32, lines: Vec<String>, mine: bool },
    Quiet { top: f32, line: String },
}

#[derive(Clone, Debug, Default)]
pub struct Laid {
    pub parts: Vec<Part>,
    /// How tall what scrolls is, its end included.
    pub height: f32,
}

/// Words wrapped to `w` as the browser wraps them (`overflow-wrap: anywhere`): at spaces, and a
/// word wider than the line is broken where it must be.
pub fn wrap(f: &Typography, style: Style, text: &str, w: f32) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let trial = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if f.width(style, &trial) <= w {
                line = trial;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            // the word alone; broken by characters while it is wider than the line
            for c in word.chars() {
                let trial = format!("{line}{c}");
                if !line.is_empty() && f.width(style, &trial) > w {
                    out.push(std::mem::replace(&mut line, c.to_string()));
                } else {
                    line = trial;
                }
            }
        }
        out.push(line);
    }
    out
}

/// The conversation laid out under the head. `quiet` is the line shown when nothing is said.
pub fn lay(f: &Typography, said: &[Said], quiet: Option<&str>, clock: &dyn Fn(i64) -> String) -> Laid {
    let style = said_style();
    let widest = WIDE * WIDEST;
    let room = widest - 2.0 * PAD_X;
    let mut parts = Vec::new();
    let mut y = THREAD_TOP;
    if said.is_empty() {
        if let Some(q) = quiet {
            parts.push(Part::Quiet { top: y, line: q.into() });
            y += 80.0;
        }
        return Laid { parts, height: y + END };
    }
    for (i, m) in said.iter().enumerate() {
        let prev = i.checked_sub(1).map(|j| &said[j]);
        let gap = prev.is_none_or(|p| m.at - p.at > TIME_GAP);
        let run = !gap && prev.is_some_and(|p| p.mine == m.mine && p.who == m.who);
        if gap {
            y += if prev.is_some() { BETWEEN + TIME_OVER } else { 0.0 };
            parts.push(Part::Time { top: y, label: clock(m.at) });
            y += 20.0 + TIME_UNDER;
        } else {
            y += if run { RUN } else { BETWEEN };
        }
        if !m.mine && !run {
            parts.push(Part::Who { top: y, name: m.who.to_string() });
            y += 20.0 + WHO_UNDER;
        }
        let lines = wrap(f, style, m.text, room);
        // (as wide as its longest line)
        let w = (lines.iter().map(|l| f.width(style, l)).fold(0.0, f32::max).ceil() + 2.0 * PAD_X).min(widest);
        let h = 2.0 * PAD_Y + style.line * lines.len() as f32;
        let x = if m.mine { 360.0 - SIDE - w } else { SIDE };
        parts.push(Part::Bubble { x, y, w, h, lines, mine: m.mine });
        y += h;
    }
    Laid { parts, height: y + END }
}

// ---------------------------------------------------------------- the foot

/// The field's top when the room ends at `floor` (the bottom edge, or the keyboard's top).
pub fn field_top(floor: f32) -> f32 {
    floor - st::FOOT_BOTTOM - FIELD
}

/// The send key's frame (x, y, side) in the field that stands at `top`.
pub fn send_frame(top: f32) -> (f32, f32, f32) {
    (360.0 - SIDE - SEND_IN - SEND, top + SEND_IN, SEND)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Field,
    Send,
    Page,
}

/// What a touch at (x, y) (logical) is on, with the room ending at `floor`.
pub fn hit(x: f32, y: f32, floor: f32) -> Hit {
    let top = field_top(floor);
    let (sx, sy, s) = send_frame(top);
    if y >= top && y < top + FIELD + st::FOOT_BOTTOM {
        // the key takes a touch of its own size and the field's end round it
        if x >= sx - SEND_IN && y >= sy - SEND_IN && y < sy + s + SEND_IN {
            return Hit::Send;
        }
        if x >= SIDE && x < 360.0 - SIDE {
            return Hit::Field;
        }
    }
    Hit::Page
}

/// How much scrolls and how much is seen: (view, most).
pub fn room(laid: &Laid, floor: f32) -> (f32, f32) {
    let view = field_top(floor);
    (view, (laid.height - view).max(0.0))
}

// ---------------------------------------------------------------- drawing

pub struct Page<'a> {
    /// The phones near: the figure.
    pub near: usize,
    pub laid: &'a Laid,
    /// How far the page is scrolled (logical; 0 at its top).
    pub scroll: f32,
    /// Where the room ends: the bottom edge, or the keyboard's top.
    pub floor: f32,
    pub text: &'a str,
    pub typing: bool,
    /// How much of the key that sends is there, and how it is held.
    pub sends: f32,
    pub held: Pressed,
}

/// Device pixels of a logical rect.
fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    st::rect(x, y, w, h)
}

pub fn draw(cv: &mut Canvas, f: &Typography, page: &Page) {
    cv.in_the_dark(fp::look::exchanged());
    let (foot, s) = (field_top(page.floor), fp::snap(page.scroll));
    let (_, most) = room(page.laid, page.floor);
    let soft = fp::edges::Page::new().head(fp::edges::TIME, s).foot_to(foot, page.floor, most - page.scroll).under(cv);
    st::page(cv);
    let full = cv.clip();
    // what is said runs on under the field to the glass, or to the keyboard's top; the field floats over it
    let low = page.floor;
    cv.set_clip(Rect::new(0, 0, full.x1, fp::px(low)).intersect(full));
    let was = cv.shift_by(-fp::px(s));
    kit::name(cv, f, "Messages", 0.0, st::NAME_TOP - s);
    kit::figure(cv, f, [&page.near.to_string(), ""], &format!("{} nearby, over Bluetooth", if page.near == 1 { "phone" } else { "phones" }), 0.0, st::BELOW - s);
    // what is said: only what can be seen is drawn
    let seen = |top: f32, h: f32| top - s < low && top - s + h > 0.0;
    for part in &page.laid.parts {
        match part {
            Part::Time { top, label } if seen(*top, 20.0) => p::mid(cv, f, body(), label, 180.0, top - s, p::SOFT),
            Part::Who { top, name } if seen(*top, 20.0) => {
                fp::parts::one_line(cv, f, body(), name, SIDE + PAD_X, top - s, WIDE * WIDEST - 2.0 * PAD_X, p::SOFT);
            }
            Part::Bubble { x, y, w, h, lines, mine } if seen(*y, *h) => {
                let (fill, ink) = if *mine { (st::KEY, st::ON_KEY) } else { (st::TILE, st::INK) };
                st::soft_key(cv, *x, y - s, *w, *h, CORNER, fill);
                let style = said_style();
                for (i, line) in lines.iter().enumerate() {
                    f.label(cv, style, line, x + PAD_X, y - s + PAD_Y + style.line * i as f32, ink);
                }
            }
            Part::Quiet { top, line } => kit::empty(cv, f, line, 0.0, top - s),
            _ => {}
        }
    }
    cv.set_shift_y(was);
    // softly out of sight under the time and behind the field, while words pass there
    soft.lay(cv);
    draw_foot(cv, f, foot, page.text, page.typing, page.sends, page.held);
}

/// The foot: the field and, while there is something to send, the key for it in its end: it grows out of there as one begins to write. (The caret, and what is taken of the words, are
/// `violet::select`'s: main.rs `field`.)
pub fn draw_foot(cv: &mut Canvas, f: &Typography, top: f32, text: &str, typing: bool, sends: f32, held: Pressed) {
    let (sx, sy, side) = send_frame(top);
    let style = field_style();
    let (left, line) = (SIDE + FIELD_IN, top + (FIELD - style.line) / 2.0);
    let room = sx - left - 8.0;
    let ground = if typing { st::PRESSED } else { st::TILE };
    fp::riding(cv, top, |cv| {
        cv.round_rect(r(SIDE, top, WIDE, FIELD), FIELD / 2.0 * fp::SCALE, ground);
        if text.is_empty() {
            select::hint(cv, f, style, PLACEHOLDER, left, line, 360.0 - SIDE - FIELD_IN - left, p::SOFT_TILE);
        }
        select::words(cv, f, style, text, left, line, room, p::INK);
    });
    send_key(cv, [sx, sy, side], ground, sends, held);
}

/// The black round key that sends, with its arrow up, `there` of it out of the `ground` it lies on.
fn send_key(cv: &mut Canvas, [x, y, side]: [f32; 3], ground: violet::Color, there: f32, held: Pressed) {
    if there <= 0.01 {
        return;
    }
    let k = (0.6 + 0.4 * there) * held.scale(side, side);
    let key = violet::mix(ground, st::pressed_fill(st::KEY, st::KEY_PRESSED, held.tone), there.min(1.0));
    let arrow = violet::mix(ground, st::ON_KEY, there.min(1.0));
    let sc = fp::SCALE;
    let (cx, cy) = (x + side / 2.0, y + side / 2.0);
    cv.circle(cx * sc, cy * sc, side / 2.0 * k * sc, key);
    // the arrow: the 24 box of its drawing set at 20, in the middle of the key
    let u = 20.0 / 24.0 * k;
    let at = |px: f32, py: f32| ((cx + (px - 12.0) * u) * sc, (cy + (py - 12.0) * u) * sc);
    let w = 1.8 * u * sc;
    let (a, b) = (at(12.0, 19.0), at(12.0, 5.0));
    cv.line(a.0, a.1, b.0, b.1, w, arrow);
    let (l, t, rr) = (at(6.0, 11.0), at(12.0, 5.0), at(18.0, 11.0));
    cv.line(l.0, l.1, t.0, t.1, w, arrow);
    cv.line(t.0, t.1, rr.0, rr.1, w, arrow);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conversation(f: &Typography) -> Laid {
        let m = |who: &'static str, text: &'static str, ago: i64| Said { who: if who == "me" { "" } else { who }, text, mine: who == "me", at: 1_000_000 - ago * 60 };
        let said = [
            m("Kemal", "Anyone at the market? The bakery stand has bread left.", 42),
            m("Kemal", "Closing in twenty minutes.", 41),
            m("me", "On my way, thanks!", 40),
            m("Ada", "Water point at the station works again.", 12),
            m("Juno", "Can confirm, just filled two bottles.", 9),
            m("me", "Good to know. Is the north exit open?", 8),
            m("Ada", "Yes, both exits.", 7),
        ];
        lay(f, &said, Some(NOBODY), &|at| if at < 1_000_000 - 30 * 60 { "8:09".into() } else { "8:39".into() })
    }

    /// Theirs at the left, yours at the right, each as wide as its longest line needs; two of one person stand nearer to each other than to anybody else's, and a name nearest to what it is
    /// the name of.
    #[test]
    fn what_belongs_together_stands_together() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        let f = Typography::load();
        let laid = conversation(&f);
        let (view, most) = room(&laid, 800.0);
        assert_eq!(view, 732.0, "the field's top: 12 over the bottom edge, 56 high");
        assert!(most > 0.0 && laid.parts.first() == Some(&Part::Time { top: THREAD_TOP, label: "8:09".into() }));
        let boxes: Vec<(f32, f32, f32, f32, usize, bool)> = laid.parts.iter().filter_map(|p| match p {
            Part::Bubble { x, y, w, h, lines, mine } => Some((*x, *y, *w, *h, lines.len(), *mine)),
            _ => None,
        }).collect();
        for (x, _, w, h, lines, mine) in &boxes {
            assert_eq!(if *mine { x + w } else { *x }, if *mine { 360.0 - SIDE } else { SIDE });
            assert!(*h == 2.0 * PAD_Y + 24.0 * *lines as f32 && *w <= WIDE * WIDEST);
            assert!(CORNER * 2.0 <= *h, "one line is a capsule");
        }
        let after = |n: usize| boxes[n + 1].1 - boxes[n].1 - boxes[n].3;
        assert_eq!(after(0), RUN, "two of one person");
        assert_eq!(after(1), BETWEEN, "the next one's");
        assert_eq!(after(3), BETWEEN + 20.0 + WHO_UNDER, "with a name over it");
        assert_eq!(after(2), BETWEEN + TIME_OVER + 20.0 + TIME_UNDER + 20.0 + WHO_UNDER, "after a while: the time, then the name");
    }

    /// The foot: the field 12 from the sides and the bottom; the key that sends as far from its end as from its top and foot.
    #[test]
    fn the_key_that_sends_lies_in_the_end_of_the_field() {
        let top = field_top(800.0);
        assert_eq!((SIDE, top, WIDE, FIELD), (12.0, 732.0, 336.0, 56.0));
        let (x, y, s) = send_frame(top);
        assert_eq!([360.0 - SIDE - x - s, y - top, top + FIELD - y - s], [SEND_IN; 3]);
        assert_eq!(hit(320.0, 760.0, 800.0), Hit::Send);
        assert_eq!(hit(100.0, 760.0, 800.0), Hit::Field);
        assert_eq!(hit(100.0, 700.0, 800.0), Hit::Page);
        // with the keyboard up the foot rides 12 over it
        assert_eq!(field_top(800.0 - 300.0), 432.0);
    }

    /// Nobody near and nothing said: one quiet line where the conversation would begin.
    #[test]
    fn nobody_near_is_one_quiet_line() {
        let f = Typography::load();
        let laid = lay(&f, &[], Some(NOBODY), &|_| String::new());
        assert_eq!(laid.parts, [Part::Quiet { top: THREAD_TOP, line: NOBODY.into() }]);
    }

    /// A word longer than a bubble is broken where it must be (`overflow-wrap: anywhere`), and a
    /// run of one sender has one name over it, a new run after five minutes a time over it.
    #[test]
    fn long_words_break_and_runs_share_a_name() {
        let f = Typography::load();
        let long = "a".repeat(80);
        let said = [
            Said { who: "Ada", text: &long, mine: false, at: 0 },
            Said { who: "Ada", text: "and again", mine: false, at: 60 },
            Said { who: "Ada", text: "later", mine: false, at: 60 + TIME_GAP + 1 },
        ];
        let laid = lay(&f, &said, None, &|_| "t".into());
        let names = laid.parts.iter().filter(|p| matches!(p, Part::Who { .. })).count();
        let times = laid.parts.iter().filter(|p| matches!(p, Part::Time { .. })).count();
        assert_eq!((names, times), (2, 2));
        let Some(Part::Bubble { lines, w, .. }) = laid.parts.iter().find(|p| matches!(p, Part::Bubble { .. })) else { panic!() };
        assert!(lines.len() > 1 && *w <= WIDE * WIDEST && *w > WIDE * WIDEST - 12.0);
        assert!(lines.iter().all(|l| f.width(said_style(), l) <= WIDE * WIDEST - 2.0 * PAD_X));
    }
}
