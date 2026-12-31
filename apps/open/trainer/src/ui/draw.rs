//! Drawing a laid-out screen in the phone's own look (Studio): a white page,
//! grey tiles, one black key, Inter, thin figures. Every part is drawn from the
//! same list the finger is tested against, inside the area asked for.
use super::layout::{Hit, Ink, Kind, Page, Part, Sign, Tone, FADE};
use super::screens::style;
use violet::faceplate::{self as fp, kit, look, ring, studio as st, touch::Pressed, touch::Touch, Style, Typography, SCALE};
use violet::shop::parts::{self as p, Look, Says, There};
use violet::{mix, Canvas, Color, Rect};

/// The page within `area`: its ground, what scrolls, the soft edges, what stands
/// fixed, and a sheet with the shade under it.
pub fn page(cv: &mut Canvas, f: &Typography, page: &Page, off: f32, touch: &Touch<Hit>, t: f64, area: Rect) {
    let off = fp::snap(off);
    cv.set_clip(area);
    cv.in_the_dark(look::exchanged());
    st::page(cv);
    let pressed = |part: &Part| part.hit.map_or_else(Pressed::default, |h| touch.of(&h));
    let max = page.max_scroll();
    // what scrolls is seen in its window: under the head, and over the solid
    // ground behind the keys at the foot (it fades into that ground)
    let window = fp::bounds(0.0, page.window.0, 360.0, page.window.1 - page.window.0);
    cv.set_clip(area.intersect(window));
    // (each part is drawn where it is seen; the shift sets its words on the
    // same whole device pixels as its box: `Canvas::shifted`)
    cv.shifted(-fp::px(off), |cv| {
        for part in page.parts.iter().filter(|x| x.scrolls) {
            let seen = Part { at: page.seen(part, off), ..part.clone() };
            one(cv, f, &seen, pressed(part), t);
        }
    });
    cv.set_clip(area);
    if max > 0.0 {
        let (head, foot) = st::edges(off, max);
        st::head_edge_at(cv, page.window.0, head);
        if page.footed() {
            st::foot_edge_between(cv, page.window.1 - FADE, page.window.1, foot);
        } else {
            st::foot_edge(cv, page.window.1, foot);
        }
    }
    for part in page.parts.iter().filter(|x| !x.scrolls) {
        one(cv, f, part, pressed(part), t);
    }
    if !page.sheet.is_empty() {
        fp::afar::over(cv, 1.0);
        cv.above(|cv| {
            for part in &page.sheet {
                one(cv, f, part, pressed(part), t);
            }
        });
    }
    cv.reset_clip();
}

fn ink(i: Ink) -> Color {
    match i {
        Ink::Ink => p::INK,
        Ink::Soft => p::SOFT,
        Ink::Faint => p::FAINT,
    }
}

fn look_of(t: Tone) -> Look {
    match t {
        Tone::Dark => Look::DARK,
        Tone::Light => Look::LIGHT,
    }
}

/// The large word of a tall key.
fn big_word() -> Style {
    Style { size: 30.0, line: 36.0, weight: 500, tracking_em: -0.02, ..st::text_style() }
}

fn one(cv: &mut Canvas, f: &Typography, part: &Part, pressed: Pressed, t: f64) {
    let [x, y, w, h] = part.at;
    // (nothing of it in what is drawn now: no work)
    if !fp::bounds(x - 4.0, y - 4.0, w + 8.0, h + 8.0).touches(cv.clip()) && part.kind != Kind::Sheet {
        return;
    }
    match &part.kind {
        Kind::Name(text) => kit::name(cv, f, text, 0.0, y),
        Kind::NameLine(name, line) => kit::name_and_line(cv, f, name, line, y),
        Kind::Disc(sign) => disc(cv, part.at, *sign, pressed),
        Kind::Group { name, end } => {
            kit::group(cv, f, name, 0.0, y);
            if !end.is_empty() {
                kit::ends(cv, f, end, 0.0, y, p::SOFT);
            }
        }
        Kind::Chip { word, on } => {
            let (rest, down, words) = if *on { (st::KEY, st::KEY_PRESSED, st::ON_KEY) } else { (st::TILE, st::CHOSEN, p::INK) };
            let (gx, gy, gw, gh) = pressed.rect(x, y, w, h);
            cv.round_rect(st::rect(gx, gy, gw, gh), st::KEY_RADIUS * SCALE, st::pressed_fill(rest, down, pressed.tone));
            // (a word too wide for its chip is set a size smaller before it is shortened)
            let s = [p::key_style(), p::body()].into_iter().find(|s| f.width(*s, word) <= w - 16.0).unwrap_or(p::body());
            f.label_mid(cv, s, &f.fit(s, word, w - 16.0), x, x + w, y + ((h - s.line) / 2.0).round(), words);
        }
        Kind::Key { word, tone, ring, line } => key(cv, f, part.at, word, look_of(*tone), *ring, line, pressed, t),
        Kind::Row { first, second, end } => {
            let (gx, gy, gw, gh) = pressed.rect(x, y, w, h);
            st::tile(cv, gx, gy, gw, gh, st::pressed_fill(st::TILE, st::PRESSED, pressed.tone));
            let end_w = if end.is_empty() { 0.0 } else { f.width(p::body(), end) + st::BESIDE };
            let room = w - 2.0 * st::IN - end_w;
            kit::lines(cv, f, [y, h], x + st::IN, room, &[(first, p::INK), (second, p::SOFT_TILE)]);
            if !end.is_empty() {
                f.label_end(cv, p::body(), end, x + w - st::IN, y + ((h - 20.0) / 2.0).round(), p::SOFT_TILE);
            }
        }
        Kind::Switch { first, second, on } => {
            st::tile(cv, x, y, w, h, st::pressed_fill(st::TILE, st::PRESSED, pressed.tone));
            let room = w - 2.0 * st::IN - kit::SWITCH[0] - st::BESIDE;
            kit::lines(cv, f, [y, h], x + st::IN, room, &[(first, p::INK), (second, p::SOFT_TILE)]);
            kit::switch(cv, x + w - st::END, y + h / 2.0, if *on { 1.0 } else { 0.0 }, pressed.grow.clamp(0.0, 1.0));
        }
        Kind::Text { lines, style: t, ink: i, mid } => {
            let s = style(*t);
            for (n, l) in lines.iter().enumerate() {
                let top = y + n as f32 * s.line;
                if *mid {
                    p::mid(cv, f, s, l, x + w / 2.0, top, ink(*i));
                } else {
                    f.label(cv, s, l, x, top, ink(*i));
                }
            }
        }
        Kind::Figure { value, unit, counts } => kit::figure(cv, f, [value, unit], counts, x + w / 2.0 - 180.0, y),
        Kind::Stats(cells) => {
            st::tile(cv, x, y, w, h, st::TILE);
            let n = cells.len().max(1) as f32;
            let cell = w / n;
            let figure = p::thin(30.0, 36.0);
            for (i, (value, what)) in cells.iter().enumerate() {
                let cx = x + cell * (i as f32 + 0.5);
                let room = cell - 12.0;
                kit::large_mid(cv, f, figure, &f.fit(figure, value, room), cx, y + 18.0, p::INK);
                p::mid(cv, f, p::body(), &f.fit(p::body(), what, room), cx, y + 58.0, p::SOFT_TILE);
            }
        }
        Kind::Ring(mode) => ring::draw(cv, x + w / 2.0, y + h / 2.0, w, *mode, t, p::INK),
        Kind::Countdown { share, secs, label } => countdown(cv, f, part.at, *share, secs, label),
        Kind::Bar(share) => {
            let r = h / 2.0 * SCALE;
            cv.round_rect(st::rect(x, y, w, h), r, st::TILE);
            let filled = (w * share.clamp(0.0, 1.0)).max(if *share > 0.0 { h } else { 0.0 });
            if filled > 0.0 {
                cv.round_rect(st::rect(x, y, filled, h), r, st::KEY);
            }
        }
        Kind::Sheet => st::soft(cv, x, y, w, h, st::POP_CORNER, st::GROUND),
    }
}

/// A key: as tall as a foot key it says its word as every key does (with Violet's
/// ring before it when it hands work to her); taller, its word is large and a
/// line stands under it.
#[allow(clippy::too_many_arguments)]
fn key(cv: &mut Canvas, f: &Typography, [x, y, w, h]: [f32; 4], word: &str, look: Look, ring: bool, line: &str, pressed: Pressed, t: f64) {
    if h <= st::KEY_H + 0.5 {
        p::key_ground(cv, [x, y, w], st::FOOT_CORNER, look, pressed);
        let says = if ring { Says::violet(word) } else { Says::word(word) };
        return p::key_words(cv, f, [x, y, w], &says, look.ink, t, There::WHOLE);
    }
    let (gx, gy, gw, gh) = pressed.rect(x, y, w, h);
    st::soft_key(cv, gx, gy, gw, gh, st::FOOT_CORNER + pressed.over(w, h), st::pressed_fill(look.rest, look.down, pressed.tone));
    let big = big_word();
    let has_line = !line.is_empty();
    let block = big.line + if has_line { 8.0 + 20.0 } else { 0.0 };
    let top = (y + (h - block) / 2.0).round();
    p::mid(cv, f, big, word, x + w / 2.0, top, look.ink);
    if has_line {
        let quiet = mix(look.ink, look.rest, p::QUIET);
        p::mid(cv, f, p::body(), &f.fit(p::body(), line, w - 2.0 * st::IN), x + w / 2.0, top + big.line + 8.0, quiet);
    }
}

/// A round key: grey, its sign in ink. 44 at the head, larger for the steppers.
fn disc(cv: &mut Canvas, [x, y, w, _]: [f32; 4], sign: Sign, pressed: Pressed) {
    let (cx, cy, r) = pressed.circle(x + w / 2.0, y + w / 2.0, w / 2.0);
    cv.circle(cx * SCALE, cy * SCALE, r * SCALE, st::pressed_fill(st::TILE, st::CHOSEN, pressed.tone));
    let k = r / 22.0;
    let ink = p::INK;
    match sign {
        Sign::Left => p::icon_about(cv, "left", [cx, cy], 20.0 * k, 1.6, ink),
        Sign::More => p::icon_about(cv, "more", [cx, cy], 20.0 * k, 3.0, ink),
        Sign::Plus | Sign::Minus => {
            let (arm, width) = (7.0 * k.min(1.3), 2.2 * SCALE);
            cv.line((cx - arm) * SCALE, cy * SCALE, (cx + arm) * SCALE, cy * SCALE, width, ink);
            if sign == Sign::Plus {
                cv.line(cx * SCALE, (cy - arm) * SCALE, cx * SCALE, (cy + arm) * SCALE, width, ink);
            }
        }
        Sign::Pause => {
            for dx in [-3.5, 3.5] {
                cv.round_rect(fp::bounds(cx + dx * k - 1.5, cy - 7.5 * k, 3.0, 15.0 * k), 1.5 * SCALE, ink);
            }
        }
    }
}

/// A countdown ring: a grey track, the time still to go in black from the top,
/// clockwise, the seconds large in its middle and what it counts under them.
fn countdown(cv: &mut Canvas, f: &Typography, [x, y, w, _]: [f32; 4], share: f32, secs: &str, label: &str) {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    const WIDTH: f32 = 10.0;
    let (cx, cy, r) = ((x + w / 2.0) * SCALE, (y + w / 2.0) * SCALE, (w / 2.0 - WIDTH) * SCALE);
    cv.ring(cx, cy, r, WIDTH * SCALE, st::TILE);
    let share = share.clamp(0.0, 1.0);
    if share > 0.0 {
        // (angles: 0 is right, up is positive; the arc runs from the top clockwise as far as what is left)
        let from = FRAC_PI_2 - share * TAU;
        if share >= 0.999 {
            cv.ring(cx, cy, r, WIDTH * SCALE, st::KEY);
        } else if from < -PI {
            cv.arc(cx, cy, r, WIDTH * SCALE, from + TAU, PI, st::KEY);
            cv.arc(cx, cy, r, WIDTH * SCALE, -PI, FRAC_PI_2, st::KEY);
        } else {
            cv.arc(cx, cy, r, WIDTH * SCALE, from, FRAC_PI_2, st::KEY);
        }
        // round ends
        for a in [FRAC_PI_2, from] {
            cv.circle(cx + r * a.cos(), cy - r * a.sin(), WIDTH * SCALE / 2.0, st::KEY);
        }
    }
    // (minutes and seconds are a size smaller, so they stay inside the ring)
    let figure = if secs.len() > 2 { p::thin(64.0, 64.0) } else { p::thin(84.0, 84.0) };
    kit::steady(cv, f, figure, secs, x + w / 2.0, y + w / 2.0 - 10.0 - figure.line / 2.0, p::INK);
    p::mid(cv, f, p::body(), label, x + w / 2.0, y + w / 2.0 + 36.0, p::SOFT);
}
