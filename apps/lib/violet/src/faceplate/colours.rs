//! Print is computed, never taken on trust (os/colours.js in the Faceplate reference, ported
//! as written; HANDOFF "Print is computed", 2 December).
//!
//! From two choices, the ground and the boxes on it (each a step of the theme's grey ramp),
//! every role that print stands on and every ink is worked out, for the ground and for the
//! boxes alike:
//!
//! - the print's side: whichever end of the ramp reads better on the step;
//! - the surfaces beside it (pressed, the well, the recess) keep the theme's distances unless
//!   the print's end of the ramp would fall under a guard on them; then they stand nearer,
//!   and if that is not enough on the other side (on a mid grey the well is lighter than its
//!   box). The trough lies on the well's side, further out where the print allows it;
//! - each of the four inks starts from the grey chosen for it by eye and is made stronger,
//!   step by step, until it reads on every surface it can stand on: `NEED` on the box and its
//!   well, four fifths of that on what is only pressed or a trough. Beyond the ramp's ends,
//!   where a mid grey needs it, print is plain black or plain white;
//! - an ink is never fainter than the one below it.
//!
//! No table of inks per step: a table is what failed.
use super::themes::RAMP;
use crate::Color;

/// What ink-1 … ink-4 must reach, as contrast ratios (WCAG 2).
pub const NEED: [f64; 4] = [7.0, 4.5, 3.0, 1.85];
/// What a well, a trough and a pressed key must leave the print of their box.
pub const GUARD_WELL: f64 = 7.0;
pub const GUARD_RECESS: f64 = 9.0;
pub const GUARD_PRESSED: f64 = 4.5;
/// What is asked on a pressed key and in a trough, as a share of `NEED`.
const SOFT: f64 = 0.8;

/// Print's places: plain white, the thirteen steps of the ramp, plain black.
pub const INKS: usize = RAMP.len() + 2;
const WHITE: usize = 0;
const BLACK: usize = INKS - 1;

fn lin(v: f64) -> f64 {
    if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// Relative luminance of a colour.
pub fn luminance(c: Color) -> f64 {
    let ch = |shift: u32| lin(f64::from((c >> shift) & 0xff) / 255.0);
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}

/// Contrast ratio of two colours, 1 to 21.
pub fn contrast(a: Color, b: Color) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Print for a surface that is not a step of the ramp (the land of the map, a disc mixed
/// from two roles): the colour wished for where it reads, else moved toward black or white,
/// whichever reads better there, until it does.
pub fn print_on(bg: Color, wish: Color, need: f64) -> Color {
    if contrast(bg, wish) >= need {
        return wish;
    }
    let pole: Color = if contrast(bg, 0xff00_0000) >= contrast(bg, 0xffff_ffff) { 0xff00_0000 } else { 0xffff_ffff };
    let mut t = 0.1;
    while t < 0.95 {
        let c = crate::mix(wish | 0xff00_0000, pole, t as f32);
        if contrast(bg, c) >= need {
            return c;
        }
        t += 0.1;
    }
    pole
}

/// One theme's ramp as print sees it: places in `INKS` (0 plain white, 1 to 13 the steps,
/// 14 plain black).
pub struct Ramp {
    hex: [Color; INKS],
}

/// A step of the ramp (0 to 12) as a place in `INKS`.
pub fn place(step: usize) -> usize {
    step + 1
}

/// The inks a step would like (ink-1 … ink-4) as they were chosen by eye, as steps.
fn wish(step: usize) -> [usize; 4] {
    let s = |name: &str| RAMP.iter().position(|r| *r == name).unwrap();
    let pick = |a: &str, b: &str, c: &str, d: &str| [s(a), s(b), s(c), s(d)];
    match step {
        0..=3 => pick("900", "600", "500", "400"),
        4 => pick("950", "700", "700", "500"),
        5 => pick("950", "800", "800", "600"),
        6 => pick("950", "900", "900", "700"),
        7 => pick("0", "200", "200", "400"),
        _ => pick("0", "300", "400", "600"),
    }
}

impl Ramp {
    pub fn of(stone: &[Color; 13]) -> Self {
        let mut hex = [0xffff_ffff; INKS];
        hex[1..=RAMP.len()].copy_from_slice(stone);
        hex[BLACK] = 0xff00_0000;
        Ramp { hex }
    }

    /// The colour of a place in `INKS`.
    pub fn colour(&self, at: usize) -> Color {
        self.hex[at]
    }

    fn c(&self, a: usize, b: usize) -> f64 {
        contrast(self.hex[a], self.hex[b])
    }

    /// Does dark print read better on this step than light print? (false: the step is dark)
    pub fn dark_print(&self, step: usize) -> bool {
        self.c(place(12), place(step)) >= self.c(place(0), place(step))
    }

    pub fn is_dark(&self, step: usize) -> bool {
        !self.dark_print(step)
    }

    /// A surface beside `step`, `d` steps away (positive: darker), where the print of `step`
    /// still reaches `guard` (never more than the step itself gives).
    pub fn beside(&self, step: usize, d: i32, guard: f64, both: bool) -> Option<usize> {
        let pole = if self.dark_print(step) { place(12) } else { place(0) };
        let need = guard.min(self.c(pole, place(step)));
        let (sign, far) = (d.signum(), d.abs());
        let ways: &[i32] = if both { &[sign, -sign] } else { &[sign] };
        for &way in ways {
            for n in (1..=far).rev() {
                let c = step as i32 + way * n;
                if c < 0 || c >= RAMP.len() as i32 {
                    continue;
                }
                let c = c as usize;
                if self.dark_print(c) == self.dark_print(step) && self.c(pole, place(c)) >= need {
                    return Some(c);
                }
            }
        }
        None
    }

    /// The four inks for what stands on `step`, as places in `INKS`: `full` are the steps
    /// print is read on, `soft` those it only passes over.
    pub fn inks(&self, step: usize, full: &[usize], soft: &[usize]) -> [usize; 4] {
        let dark = self.dark_print(step);
        let wish = wish(step);
        let mut out = [0; 4];
        let ok = |ink: usize, need: f64, r: usize| {
            full.iter().all(|&f| self.c(ink, place(f)) >= need)
                // (the faintest ink, for an example in an empty field or a part that is off,
                // never stands on a pressed key or in a trough)
                && (r == 3 || soft.iter().all(|&f| self.c(ink, place(f)) >= need * SOFT))
        };
        let mut floor = if dark { WHITE } else { BLACK };
        for r in (0..4).rev() {
            let mut i = place(wish[r]);
            i = if dark { i.max(floor) } else { i.min(floor) };
            while !ok(i, NEED[r], r) {
                let next = if dark { i + 1 } else { i.wrapping_sub(1) };
                if next >= INKS {
                    break;
                }
                i = next;
            }
            out[r] = i;
            floor = i;
        }
        out
    }
}

fn step(i: usize, d: i32) -> usize {
    (i as i32 + d).clamp(0, RAMP.len() as i32 - 1) as usize
}

/// The roles of one surface's dress, as places in `INKS` (ground: `key*` unused).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dress {
    pub base: usize,
    pub pressed: usize,
    pub well: usize,
    pub recess: usize,
    pub level_soft: usize,
    pub level: usize,
    pub on_level: usize,
    pub inks: [usize; 4],
    /// A field that is searched in (`key-field`): one step off the boxes, never the ground's
    /// own step (a ground one step from its boxes takes the step on the box's other side).
    pub field: usize,
}

/// `dress` in os/colours.js: the roles of the ground (when one is chosen) and of the boxes,
/// as places in `INKS`, and whether each is dark. `ground` and `boxes` are steps, or None
/// for as the theme has it (the boxes then two steps from the ground).
pub fn dress(ramp: &Ramp, ground: Option<usize>, boxes: Option<usize>, dark: bool) -> (bool, bool, Option<Dress>, Dress) {
    let g_dark = ground.map_or(dark, |g| ramp.is_dark(g));
    let gi = ground.unwrap_or(if g_dark { 11 } else { 2 });
    let bx = boxes.unwrap_or_else(|| step(gi, if gi >= 2 { -2 } else { 2 }));
    let b_dark = ramp.is_dark(bx);
    let g = ground.map(|g| {
        let recess = ramp.beside(g, 1, GUARD_WELL, true).unwrap_or(g);
        let level = step(g, if g_dark { -4 } else { 2 });
        Dress {
            base: place(g),
            pressed: place(g),
            well: place(recess),
            recess: place(recess),
            level_soft: place(step(g, if g_dark { -3 } else { 1 })),
            level: place(level),
            on_level: ramp.inks(level, &[level], &[])[0],
            inks: ramp.inks(g, &[g], &[recess]),
            field: place(g),
        }
    });
    let pressed = ramp.beside(bx, if b_dark { -1 } else { 1 }, GUARD_PRESSED, true).unwrap_or(bx);
    let well = ramp.beside(bx, if b_dark { 1 } else { 2 }, GUARD_WELL, true).unwrap_or(bx);
    // the trough lies on the well's side of the box, further out where the print allows it,
    // else it is the well's own tone
    let side = (well as i32 - bx as i32).signum();
    let out = ramp.beside(bx, 3 * if side == 0 { 1 } else { side }, GUARD_RECESS, false);
    let recess = match out {
        Some(o) if (o as i32 - bx as i32).abs() >= (well as i32 - bx as i32).abs() => o,
        _ => well,
    };
    let level = step(bx, if b_dark { -2 } else { 4 });
    // a field that is searched in: one step off the boxes. If that step is the ground's own (a
    // ground one step from its boxes), the step on the other side of the box, so the field is
    // never lost in the ground (round 26, os/colours.js)
    let mut field = if b_dark { well } else { pressed };
    if ground == Some(field) {
        field = ramp.beside(bx, if b_dark { 1 } else { -1 }, GUARD_PRESSED, true).unwrap_or(if b_dark { pressed } else { well });
    }
    let b = Dress {
        base: place(bx),
        pressed: place(pressed),
        well: place(well),
        recess: place(recess),
        level_soft: place(step(bx, if b_dark { -1 } else { 3 })),
        level: place(level),
        on_level: ramp.inks(level, &[level], &[])[0],
        inks: ramp.inks(bx, &[bx, well], &[pressed, recess]),
        field: place(field),
    };
    (g_dark, b_dark, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::themes::THEMES;

    /// tools/check-colours.mjs: every theme, every ground, every box, light and dark. The
    /// weakest print anywhere must still read: ink-1 4.5, ink-2 4.5, ink-3 3, ink-4 1.85 on
    /// its box and its well (the reference measures 4.55, 4.54, 3.05 and 1.85).
    #[test]
    fn print_reads_in_every_pair_of_every_theme() {
        let mut weakest = [f64::MAX; 4];
        let mut pairs = 0;
        for theme in THEMES.iter() {
            let ramp = Ramp::of(&theme.stone);
            for g in 0..RAMP.len() {
                for b in 0..RAMP.len() {
                    for dark in [false, true] {
                        let (_, _, ground, boxes) = dress(&ramp, Some(g), Some(b), dark);
                        pairs += 1;
                        let mut check = |d: &Dress, on: &[usize]| {
                            for r in 0..4 {
                                for &s in on {
                                    weakest[r] = weakest[r].min(contrast(ramp.colour(d.inks[r]), ramp.colour(s)));
                                }
                            }
                        };
                        if let Some(gd) = ground {
                            check(&gd, &[gd.base]);
                        }
                        check(&boxes, &[boxes.base, boxes.well]);
                    }
                }
            }
        }
        assert_eq!(pairs, THEMES.len() * 13 * 13 * 2);
        assert!(weakest[0] >= 4.5 && weakest[1] >= 4.5 && weakest[2] >= 3.0 && weakest[3] >= 1.84, "{weakest:?}");
    }

    #[test]
    fn a_step_that_is_the_themes_own_gives_the_themes_own_inks_back() {
        // ivory's boxes at 0 (handoff table: pressed 50, well 100, trough 200, inks 900 600 500 400)
        let ivory = THEMES.iter().find(|t| t.name == "ivory").unwrap();
        let ramp = Ramp::of(&ivory.stone);
        let (_, _, _, b) = dress(&ramp, Some(2), Some(0), false);
        let at = |n: &str| place(RAMP.iter().position(|r| *r == n).unwrap());
        assert_eq!((b.pressed, b.well, b.recess), (at("50"), at("100"), at("200")));
        assert_eq!(b.inks, [at("900"), at("600"), at("500"), at("400")]);
    }

    #[test]
    fn print_on_moves_toward_the_pole_until_it_reads() {
        let land = 0xff80_8080;
        let c = print_on(land, 0xff70_7070, 4.5);
        assert!(contrast(land, c) >= 4.5);
        assert_eq!(print_on(0xffff_ffff, 0xff00_0000, 4.5), 0xff00_0000);
    }

    /// The roles of every theme and pair, in the format of the porting session's
    /// dress-all.mjs, to compare with os/colours.js line by line:
    /// `cargo test -p violet dump_every_pair -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn dump_every_pair() {
        let name = |at: usize| if at == WHITE { "white".to_string() } else if at == BLACK { "black".to_string() } else { RAMP[at - 1].to_string() };
        for theme in THEMES.iter() {
            let ramp = Ramp::of(&theme.stone);
            for g in 0..RAMP.len() {
                for b in 0..RAMP.len() {
                    let (gd, bd, ground, boxes) = dress(&ramp, Some(g), Some(b), false);
                    let gr = ground.unwrap();
                    let mut line = vec![theme.name.to_string(), RAMP[g].into(), RAMP[b].into(), (gd as u8).to_string(), (bd as u8).to_string()];
                    for at in [gr.recess, gr.level_soft, gr.level, gr.on_level, gr.inks[0], gr.inks[1], gr.inks[2], gr.inks[3]] {
                        line.push(name(at));
                    }
                    for at in [boxes.base, boxes.pressed, boxes.well, boxes.recess, boxes.level_soft, boxes.level, boxes.on_level, boxes.inks[0], boxes.inks[1], boxes.inks[2], boxes.inks[3]] {
                        line.push(name(at));
                    }
                    println!("DRESS {}", line.join(" "));
                }
            }
        }
    }
}
