//! Icon sets one can put on the phone (version 12, pieces 351 to 354; the OS Store has them): "Loop", one thin line that never leaves
//! the paper; "Crayon", thick wax; "Pebble", round stones; "Thread", one even line on circles. The setting `iconTheme` says which one
//! is worn, and every sign of the phone that goes through marks.rs is then drawn from it: Home, the stores, Settings, the top edge.
//!
//! The marker's own signs are pixels a browser drew, some 700 KB of them. These are the lines and shapes themselves
//! (companion/mac/taste/os-store/sets, packed by tools/build_sets.mjs), four sets in 38 KB, laid down here in whatever size is asked
//! for. Each is worked out as one field of distances: how far a dot is from the edge of the sign. So parts that touch are one shape, a
//! part can be taken out of another, and the crayon's rough edge is that distance and a little noise.
//!
//! In the same way, and nowhere else, the phone has the letters of its marker ("letter/T", companion/mac/taste/os-store/sets/letter.mjs): what an application has for a sign that has none of its own
//! (initial.rs). They are no set one can wear. Their edge is torn as a browser tears that of the marker's own signs (`torn`), so they are of one hand with those, in every size.
use super::marks::inflate;
use crate::canvas::{Canvas, Color};
use std::cell::RefCell;
use std::rc::Rc;

/// The sets, by what the setting says.
pub const NAMES: [&str; 4] = ["loop", "crayon", "pebble", "thread"];
/// The letters of the marker: what they are called as if they were one.
pub const LETTER: &str = "letter";

/// A sign draws itself in so many frames, then moves in so many, the first of which is the sign at rest.
pub const DRAWN: usize = 7;
pub const MOVES: usize = 3;
/// How fast Home plays that (steps a second).
const FPS: f64 = super::marks::STEPS;
/// No point goes farther from its place than this when it moves, in points on the screen; the loud one less (the owner, 25 December:
/// "some wiggle too fast and too strong, like the sound"). As tools/render_signs.mjs has it for the marker's own.
const FAR: f32 = 0.45;
const LOUD: f32 = 0.25;
fn far(name: &str) -> f32 {
    if name == "volume" { LOUD } else { FAR }
}

/// What a line, or the edge of a shape, runs along: 1 to, 2 straight, 3 in a bend (two handles and its end).
enum Step {
    To([f32; 2]),
    Straight([f32; 2]),
    Bend([[f32; 2]; 3]),
    Close,
}
struct Part {
    fill: bool,
    cut: bool,
    width: f32,
    steps: Vec<Step>,
}
struct Set {
    name: &'static str,
    wax: bool,
    torn: bool,
    grade: f32,
    /// How far a point stands beside its place, over how much of the way that changes, and how far it goes when the sign moves.
    by: f32,
    far: f32,
    moves: f32,
    signs: Vec<(String, Vec<Part>)>,
}

/// How much of each dot a sign covers, and where that lies in its box.
pub struct Mask {
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
    pub cover: Vec<u8>,
}

type Key = (&'static str, String, u16, u8);
thread_local! {
    static SETS: RefCell<Vec<Rc<Set>>> = const { RefCell::new(Vec::new()) };
    static KEPT: RefCell<Vec<(Key, Rc<Mask>)>> = const { RefCell::new(Vec::new()) };
}
/// Bytes of drawn signs that are kept; the ones used longest ago go first.
const ROOM: usize = 1 << 20;

/// The set that is worn, if it is one of these.
pub fn on() -> Option<&'static str> {
    let theme = super::look();
    let theme = theme.settings.get("iconTheme");
    NAMES.into_iter().find(|n| *n == theme)
}

fn file(name: &str) -> Vec<u8> {
    #[cfg(feature = "image-fonts")]
    return std::fs::read(format!("/etc/marks/set-{name}.bin")).unwrap_or_default();
    #[cfg(not(feature = "image-fonts"))]
    match name {
        "loop" => include_bytes!("../../marks/set-loop.bin").to_vec(),
        "crayon" => include_bytes!("../../marks/set-crayon.bin").to_vec(),
        "pebble" => include_bytes!("../../marks/set-pebble.bin").to_vec(),
        LETTER => include_bytes!("../../marks/set-letter.bin").to_vec(),
        _ => include_bytes!("../../marks/set-thread.bin").to_vec(),
    }
}
/// How large the file of a set is.
pub fn bytes(name: &str) -> usize {
    file(name).len()
}

fn read(name: &'static str) -> Option<Set> {
    let data = file(name);
    let u16_at = |i: usize| data.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |i: usize| data.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if !data.starts_with(b"MKS1") {
        return None;
    }
    let part = |i: usize| Some(f32::from(u16_at(i)?) / 32.0);
    let (count, long, packed) = (u16_at(12)?, u32_at(14)?, u32_at(18)?);
    let mut raw = vec![0u8; long.min(1 << 20)];
    if inflate::into(data.get(22..22 + packed)?, &mut raw) != Some(long) {
        return None;
    }
    let mut set = Set { name, wax: data[4] & 1 == 1, torn: data[4] & 2 == 2, grade: f32::from(data[5]) / 100.0, by: part(6)?, far: part(8)?.max(1.0), moves: part(10)?, signs: Vec::new() };
    let mut i = 0;
    for _ in 0..count {
        let n = *raw.get(i)? as usize;
        let sign = std::str::from_utf8(raw.get(i + 1..i + 1 + n)?).ok()?.to_string();
        i += 1 + n;
        let end = i + 2 + u16::from_le_bytes([*raw.get(i)?, *raw.get(i + 1)?]) as usize;
        i += 2;
        let mut parts = Vec::new();
        let all = *raw.get(i)?;
        i += 1;
        for _ in 0..all {
            let (how, width) = (*raw.get(i)?, f32::from(u16::from_le_bytes([*raw.get(i + 1)?, *raw.get(i + 2)?])) / 16.0);
            i += 3;
            let (mut steps, mut at) = (Vec::new(), [0i32; 2]);
            loop {
                let step = *raw.get(i)?;
                i += 1;
                let mut point = || -> Option<[f32; 2]> {
                    for v in &mut at {
                        let (mut z, mut shift) = (0u32, 0);
                        loop {
                            let b = *raw.get(i)?;
                            i += 1;
                            z |= u32::from(b & 127) << shift;
                            shift += 7;
                            if b < 128 || shift > 21 {
                                break;
                            }
                        }
                        *v += if z & 1 == 1 { -((z >> 1) as i32) - 1 } else { (z >> 1) as i32 };
                    }
                    Some(at.map(|v| v as f32 / 16.0))
                };
                steps.push(match step {
                    0 => break,
                    1 => Step::To(point()?),
                    2 => Step::Straight(point()?),
                    3 => Step::Bend([point()?, point()?, point()?]),
                    _ => Step::Close,
                });
            }
            parts.push(Part { fill: how & 1 == 1, cut: how & 2 == 2, width, steps });
        }
        i = i.max(end);
        set.signs.push((sign, parts));
    }
    Some(set)
}

fn set(name: &'static str) -> Option<Rc<Set>> {
    SETS.with(|all| {
        let mut all = all.borrow_mut();
        if let Some(s) = all.iter().find(|s| s.name == name) {
            return Some(s.clone());
        }
        // (one is worn at a time; the store shows the others beside it)
        let s = Rc::new(read(name)?);
        all.push(s.clone());
        Some(s)
    })
}
/// The name a sign goes by in a set.
fn known(name: &str) -> &str {
    if name == "osstore" { "system" } else { name }
}

/// A sign as one certain set draws it, whatever is worn: "loop/home" is Loop's house.
pub fn named(name: &str) -> Option<(&'static str, &str)> {
    let (of, name) = name.split_once('/')?;
    NAMES.into_iter().chain([LETTER]).find(|n| *n == of).filter(|of| has(of, name)).map(|of| (of, name))
}

/// Whether set `of` has a drawing of this name.
pub fn has(of: &'static str, name: &str) -> bool {
    set(of).is_some_and(|s| s.signs.iter().any(|(n, _)| n == known(name)))
}
/// All signs of a set, by name.
pub fn signs(of: &'static str) -> Vec<String> {
    set(of).map_or(Vec::new(), |s| s.signs.iter().map(|(n, _)| n.clone()).collect())
}
/// Whether the signs of this set are a scribble: they draw themselves, move a little and rest. The others stand still.
pub fn scribbles(of: &'static str) -> bool {
    set(of).is_some_and(|s| s.moves > 0.0)
}

/// How a sign is to be seen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pose {
    /// So many sevenths of it are drawn.
    Drawn(usize),
    /// The `n`th of its movement; 0 is the sign at rest.
    Moves(usize),
}
pub const REST: Pose = Pose::Moves(0);

/// A film as Home plays every picture (marks.rs `at`): the sign at rest, how it draws itself, how it moves: frames a second, how many
/// frames, the first of the movement, and that it does not go on by itself.
pub fn film(of: &'static str) -> (f64, usize, usize, bool) {
    if scribbles(of) { (FPS, 1 + DRAWN + 4 * MOVES, 1 + DRAWN, false) } else { (FPS, 1, 1, false) }
}
pub fn in_film(frame: usize) -> Pose {
    match frame {
        0 => REST,
        k if k <= DRAWN => Pose::Drawn(k),
        k => Pose::Moves((k - DRAWN - 1) % MOVES),
    }
}
/// The frames of a sign in a row or on a tile (shop/parts.rs `sign`): on a tile it draws itself first.
pub fn frames(of: &'static str, side: f32) -> usize {
    match (scribbles(of), side >= 100.0) {
        (false, _) => 1,
        (true, false) => MOVES,
        (true, true) => DRAWN + MOVES,
    }
}
pub fn in_row(frame: usize, side: f32) -> Pose {
    match (side >= 100.0, frame) {
        (true, k) if k < DRAWN => Pose::Drawn(k + 1),
        (true, k) => Pose::Moves((k - DRAWN) % MOVES),
        (false, k) => Pose::Moves(k % MOVES),
    }
}

/// The sign `name` of set `of` in a box `side` device px across. None: the set has none of that name.
pub fn mask(of: &'static str, name: &str, pose: Pose, side: f32) -> Option<Rc<Mask>> {
    let pose = if scribbles(of) { pose } else { REST };
    let code = match pose {
        Pose::Drawn(k) => 100 + k.min(DRAWN) as u8,
        Pose::Moves(k) => (k % MOVES) as u8,
    };
    let key: Key = (of, known(name).to_string(), (side * 8.0).round() as u16, code);
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some(i) = kept.iter().position(|(k, _)| *k == key) {
            let hit = kept.remove(i);
            let mask = hit.1.clone();
            kept.push(hit);
            return Some(mask);
        }
        let set = set(of)?;
        let parts = &set.signs.iter().find(|(n, _)| *n == key.1)?.1;
        let mask = Rc::new(lay(&set, parts, far(&key.1), pose, side));
        let mut held: usize = kept.iter().map(|(_, m)| m.cover.len()).sum();
        while held + mask.cover.len() > ROOM && !kept.is_empty() {
            held -= kept.remove(0).1.cover.len();
        }
        kept.push((key, mask.clone()));
        Some(mask)
    })
}

/// The sign laid down in one colour, its box `side` device px across at (x, y). False: the set has none of that name.
pub fn draw(cv: &mut Canvas, of: &'static str, name: &str, pose: Pose, x: f32, y: f32, side: f32, color: Color) -> bool {
    let Some(m) = mask(of, name, pose, side) else { return false };
    let (x0, y0) = (x.round() as i32 + m.x, y.round() as i32 + m.y);
    for (row, line) in m.cover.chunks_exact(m.w.max(1)).enumerate() {
        cv.blend_row(x0, y0 + row as i32, line, color);
    }
    true
}

// ---------------------------------------------------------------- how a sign is worked out

/// Smooth noise from -1 to 1, the same everywhere and always (kit.mjs `noise`).
fn noise(x: f32, y: f32, seed: i32) -> f32 {
    let hash = |x: i32, y: i32| {
        let h = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263)).wrapping_add(seed.wrapping_mul(1_274_126_177));
        let h = (h ^ ((h as u32) >> 13) as i32).wrapping_mul(1_103_515_245);
        (h as u32 ^ ((h as u32) >> 16)) as f32 / 4_294_967_296.0
    };
    let (fx, fy) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v, i, j) = (ease(x - fx), ease(y - fy), fx as i32, fy as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    2.0 * mix(mix(hash(i, j), hash(i + 1, j), u), mix(hash(i, j + 1), hash(i + 1, j + 1), u), v) - 1.0
}
fn two(x: f32, y: f32, seed: i32) -> f32 {
    (noise(x, y, seed) + 0.5 * noise(2.0 * x + 17.0, 2.0 * y + 5.0, seed + 9)) / 1.5
}

/// The part as points close enough together, on the field of 100, each as far beside its place as the hand and the movement have it.
fn points(set: &Set, part: &Part, most: f32, moved: usize, side: f32) -> Vec<Vec<[f32; 2]>> {
    let far = if moved > 0 { set.moves.min(most * super::SCALE * 100.0 / side) } else { 0.0 };
    let beside = |[x, y]: [f32; 2]| {
        let (u, v) = (x / set.far + 40.0, y / set.far + 40.0);
        let mut p = [x, y];
        if set.by > 0.0 {
            (p[0], p[1]) = (x + set.by * noise(u, v, 7), y + set.by * noise(u, v, 8));
        }
        if far > 0.0 {
            // (together never farther than `far`)
            let seed = 20 + 2 * moved as i32;
            (p[0], p[1]) = (p[0] + 0.7 * far * noise(1.4 * u, 1.4 * v, seed), p[1] + 0.7 * far * noise(1.4 * u, 1.4 * v, seed + 1));
        }
        p
    };
    let mut runs: Vec<Vec<[f32; 2]>> = Vec::new();
    let (mut at, mut from) = ([0.0f32; 2], [0.0f32; 2]);
    let on = |runs: &mut Vec<Vec<[f32; 2]>>, a: [f32; 2], b: [f32; 2]| {
        // (a straight line is bent by the hand as well)
        let n = if set.by > 0.0 { ((b[0] - a[0]).hypot(b[1] - a[1]) / 4.0).ceil().max(1.0) as usize } else { 1 };
        for k in 1..=n {
            let t = k as f32 / n as f32;
            if let Some(run) = runs.last_mut() {
                run.push(beside([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]));
            }
        }
    };
    for step in &part.steps {
        match step {
            Step::To(p) => {
                (at, from) = (*p, *p);
                runs.push(vec![beside(*p)]);
            }
            Step::Straight(p) => {
                on(&mut runs, at, *p);
                at = *p;
            }
            Step::Bend([b, c, e]) => {
                let bend = |i: usize| ((at[i] - 2.0 * b[i] + c[i]).abs(), (b[i] - 2.0 * c[i] + e[i]).abs());
                let ((ax, bx), (ay, by)) = (bend(0), bend(1));
                // (no farther from the curve than a tenth of a device pixel)
                let n = (0.75 * ax.hypot(ay).max(bx.hypot(by)) * side / 100.0 / 0.1).sqrt().ceil().clamp(1.0, 40.0) as usize;
                let mut last = at;
                for k in 1..=n {
                    let t = k as f32 / n as f32;
                    let u = 1.0 - t;
                    let of = |i: usize| u * u * u * at[i] + 3.0 * u * u * t * b[i] + 3.0 * u * t * t * c[i] + t * t * t * e[i];
                    let p = [of(0), of(1)];
                    on(&mut runs, last, p);
                    last = p;
                }
                at = *e;
            }
            Step::Close => {
                on(&mut runs, at, from);
                at = from;
            }
        }
    }
    runs
}

fn lay(set: &Set, parts: &[Part], most: f32, pose: Pose, side: f32) -> Mask {
    let k = side / 100.0;
    let edge = (side * 0.12).ceil() as i32 + 2;
    let n = side.ceil() as i32 + 2 * edge;
    let place = |v: f32| v * k + edge as f32;
    // a thin line stays about as thick whatever the size of the sign
    let grade = if set.grade > 0.0 { (34.0 * super::SCALE / side.max(1.0)).powf(set.grade).clamp(0.75, 1.3) } else { 1.0 };
    let moved = if let Pose::Moves(m) = pose { m } else { 0 };
    let all: Vec<Vec<Vec<[f32; 2]>>> = parts.iter().map(|p| points(set, p, most, moved, side)).collect();
    // how much of the way is drawn already: a shape is there when its turn has come
    let long = |runs: &[Vec<[f32; 2]>]| runs.iter().flat_map(|r| r.windows(2)).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum::<f32>();
    let share = if let Pose::Drawn(d) = pose { d as f32 / DRAWN as f32 } else { 1.0 };
    let some = |of: &dyn Fn(&Part) -> bool| if share < 1.0 { parts.iter().zip(&all).filter(|(p, _)| of(p)).map(|(_, r)| long(r)).sum::<f32>() * share } else { f32::MAX };
    // (the thin line of a letter goes along with the thick one)
    let mut left = some(&|p| !set.torn || p.width > THIN);
    let mut thin = some(&|p| set.torn && p.width <= THIN);
    // the distance of each dot from the sign's edge, less than nothing inside it
    let mut whole = vec![f32::MAX; (n * n) as usize];
    let mut one = vec![f32::MAX; (n * n) as usize];
    for (part, runs) in parts.iter().zip(&all) {
        let left = if set.torn && part.width <= THIN { &mut thin } else { &mut left };
        if *left <= 0.0 {
            continue;
        }
        let half = if part.fill { 0.0 } else { part.width * grade * k / 2.0 };
        let (reach, mut area) = (half + 2.5, [n, n, 0, 0]);
        for w in runs.iter().flat_map(|r| r.windows(2).chain(r.chunks(1).filter(|_| r.len() == 1))) {
            if *left <= 0.0 {
                break;
            }
            let (a, mut b) = (w[0], w[w.len() - 1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if !part.fill && l > *left {
                b = [a[0] + (b[0] - a[0]) * *left / l, a[1] + (b[1] - a[1]) * *left / l];
            }
            *left -= l;
            let ([ax, ay], [bx, by]) = (a.map(place), b.map(place));
            let (dx, dy) = (bx - ax, by - ay);
            let over = 1.0 / (dx * dx + dy * dy).max(1e-6);
            let (x0, x1) = (((ax.min(bx) - reach).floor() as i32).max(0), ((ax.max(bx) + reach).ceil() as i32).min(n));
            let (y0, y1) = (((ay.min(by) - reach).floor() as i32).max(0), ((ay.max(by) + reach).ceil() as i32).min(n));
            area = [area[0].min(x0), area[1].min(y0), area[2].max(x1), area[3].max(y1)];
            for y in y0..y1 {
                let py = y as f32 + 0.5 - ay;
                for (x, d) in (x0..x1).zip(&mut one[(y * n + x0) as usize..(y * n + x1.max(x0)) as usize]) {
                    let px = x as f32 + 0.5 - ax;
                    let t = ((px * dx + py * dy) * over).clamp(0.0, 1.0);
                    let far = (px - t * dx) * (px - t * dx) + (py - t * dy) * (py - t * dy);
                    *d = d.min(far);
                }
            }
        }
        for y in area[1]..area[3] {
            // where a row goes over the shape's edge, and which way that runs there (a line that crosses itself encloses all of it)
            let mut cross: Vec<(f32, i32)> = Vec::new();
            if part.fill {
                let py = y as f32 + 0.5;
                for run in runs {
                    for (i, a) in run.iter().enumerate() {
                        let (a, b) = (a.map(place), run[(i + 1) % run.len()].map(place));
                        if (a[1] <= py) != (b[1] <= py) {
                            cross.push((a[0] + (b[0] - a[0]) * (py - a[1]) / (b[1] - a[1]), if a[1] < b[1] { 1 } else { -1 }));
                        }
                    }
                }
                cross.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
            for x in area[0]..area[2] {
                let i = (y * n + x) as usize;
                let d = std::mem::replace(&mut one[i], f32::MAX);
                let inside = part.fill && cross.iter().take_while(|c| c.0 < x as f32 + 0.5).map(|c| c.1).sum::<i32>() != 0;
                if d == f32::MAX && !inside {
                    continue;
                }
                let d = if d == f32::MAX { 1e4 } else { d.sqrt() };
                let d = if inside { -d } else { d - half };
                whole[i] = if part.cut { whole[i].max(-d) } else { whole[i].min(d) };
            }
        }
    }
    if set.torn {
        torn(&mut whole, n, edge, k);
    }
    let mut mask = Mask { x: 0, y: 0, w: 0, h: 0, cover: Vec::new() };
    let mut area = [n, n, 0, 0];
    let seed = 30 + moved as i32;
    // (the grain of the paper is never finer than the glass can show)
    let grain = (0.40 / k).min(0.44);
    let all: Vec<u8> = (0..n * n)
        .map(|i| {
            let d = whole[i as usize];
            if d > 4.0 + 2.0 * k {
                return 0;
            }
            let (x, y) = (i % n, i / n);
            let seen = if set.wax {
                let (u, v) = ((x - edge) as f32 / k, (y - edge) as f32 / k);
                let rough = 2.1 * two(0.13 * u + 9.0, 0.13 * v + 3.0, seed) * k;
                let wax = (1.22 + 1.55 * two(grain * (x as f32) * 1.0, grain * (y as f32) * 1.0, 60)).clamp(0.0, 1.0);
                (0.5 - d + rough).clamp(0.0, 1.0) * wax
            } else {
                (0.5 - d).clamp(0.0, 1.0)
            };
            let c = (seen * 255.0 + 0.5) as u8;
            if c > 0 {
                area = [area[0].min(x), area[1].min(y), area[2].max(x + 1), area[3].max(y + 1)];
            }
            c
        })
        .collect();
    if area[2] > area[0] {
        (mask.x, mask.y, mask.w, mask.h) = (area[0] - edge, area[1] - edge, (area[2] - area[0]) as usize, (area[3] - area[1]) as usize);
        mask.cover = (area[1]..area[3]).flat_map(|y| all[(y * n + area[0]) as usize..(y * n + area[2]) as usize].iter().copied()).collect();
    }
    mask
}

/// The second line of a letter is no thicker than this.
const THIN: f32 = 3.0;
/// How far the edge of the marker's lines is torn at the most, and how fast that changes along it (of the field of 100): v6.html's `paint`.
const TORN: f32 = 3.8;
const TEARS: f32 = 0.11;
/// Noise that is nothing at every whole place and leans another way at each of them: so it roughens an edge, and never bends what it is laid on as smooth waves would (kit.mjs `noise` does).
fn leaning(x: f32, y: f32, seed: i32) -> f32 {
    let lean = |i: i32, j: i32| {
        let h = i.wrapping_mul(374_761_393).wrapping_add(j.wrapping_mul(668_265_263)).wrapping_add(seed.wrapping_mul(1_274_126_177));
        let h = (h ^ ((h as u32) >> 13) as i32).wrapping_mul(1_103_515_245);
        let (s, c) = ((h as u32 ^ ((h as u32) >> 16)) as f32 / 4_294_967_296.0 * std::f32::consts::TAU).sin_cos();
        (x - i as f32) * c + (y - j as f32) * s
    };
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - i as f32), ease(y - j as f32));
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(mix(lean(i, j), lean(i + 1, j), u), mix(lean(i, j + 1), lean(i + 1, j + 1), u), v)
}
/// The edge of what is laid down here, torn: each dot of the glass looks for the line a little beside its place, always the same way at the same place. (So a browser does it for the marker's own
/// signs: turbulence, and a map that displaces by it. It takes whole dots, and that is what makes the edge rough and not only wavy.)
fn torn(whole: &mut [f32], n: i32, edge: i32, k: f32) {
    let was = whole.to_vec();
    for y in 0..n {
        for x in 0..n {
            let (u, v) = ((x - edge) as f32 / k * TEARS + 11.0, (y - edge) as f32 / k * TEARS + 23.0);
            let by = |seed| (TORN * k * 0.5 * (leaning(u, v, seed) + 0.5 * leaning(2.0 * u, 2.0 * v, seed + 9))).round() as i32;
            let (px, py) = (x + by(71), y + by(83));
            whole[(y * n + x) as usize] = if (0..n).contains(&px) && (0..n).contains(&py) { was[(py * n + px) as usize] } else { f32::MAX };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SETS_SHEET=DIR cargo test -p violet letters`: the letters beside Home's own signs, as Home draws both, light and dark, for a look by eye.
    #[test]
    fn letters() {
        let Ok(dir) = std::env::var("SETS_SHEET") else { return };
        let _look = crate::faceplate::look::hold_worn();
        crate::faceplate::look::wear(crate::faceplate::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("iconTheme", "rough")]));
        let own = ["music", "calculator", "notes", "maps", "store", "settings", "browser", "messages", "camera", "clock", "chess", "missions"];
        let all: Vec<String> = own.iter().map(|n| n.to_string()).chain(('A'..='Z').chain('0'..='9').chain(['*']).map(|c| format!("{LETTER}/{c}"))).collect();
        // how one draws itself, moves and rests, from the left
        let mut cv = Canvas::new(17 * 120, 5 * 120);
        cv.px.fill(0xFFF0_F0F0);
        for (row, sign) in ["letter/A", "letter/T", "letter/B", "letter/S", "messages"].iter().enumerate() {
            let count = super::super::marks::film(sign).unwrap().1.min(17);
            (0..count).for_each(|k| _ = super::super::marks::draw(&mut cv, sign, k, k as f32 * 120.0 + 12.0, row as f32 * 120.0 + 12.0, 96.0, 0xFF1C_1C1C));
        }
        let mut raw = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
        raw.extend(cv.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
        std::fs::write(format!("{dir}/letters-film.ppm"), raw).unwrap();
        // and all of them as what they cover, for the canvas: each a row, at rest and then as it draws itself, its box 160 px with 16 round it
        let mut cv = Canvas::new(8 * 192, 37 * 192);
        cv.px.fill(0xFF00_0000);
        for (row, c) in ('A'..='Z').chain('0'..='9').chain(['*']).enumerate() {
            (0..8).for_each(|k| assert!(super::super::marks::draw(&mut cv, &format!("{LETTER}/{c}"), k, k as f32 * 192.0 + 16.0, row as f32 * 192.0 + 16.0, 160.0, 0xFFFF_FFFF)));
        }
        let mut raw = format!("P5 {} {} 255\n", cv.w, cv.h).into_bytes();
        raw.extend(cv.px.iter().map(|c| *c as u8));
        std::fs::write(format!("{dir}/letters-cover.pgm"), raw).unwrap();
        for (name, ground, tile, ink) in [("light", 0xFFFF_FFFFu32, 0xFFF0_F0F0u32, 0xFF1C_1C1Cu32), ("dark", 0xFF00_0000, 0xFF17_1717, 0xFFEC_ECEC)] {
            for side in [48.0f32, 32.0, 96.0] {
                let (cols, cell) = (12, side + 28.0);
                let mut cv = Canvas::new((cols as f32 * cell * 2.0) as usize, (all.len().div_ceil(cols) as f32 * cell * 2.0) as usize);
                cv.fill(cv.bounds(), ground);
                for (i, sign) in all.iter().enumerate() {
                    let (x, y) = ((i % cols) as f32 * cell, (i / cols) as f32 * cell);
                    super::super::studio::soft(&mut cv, x + 2.0, y + 2.0, cell - 4.0, cell - 4.0, 16.0, tile);
                    assert!(super::super::marks::draw(&mut cv, sign, 0, (x + 14.0) * 2.0, (y + 14.0) * 2.0, side * 2.0, ink), "{sign}");
                }
                let mut raw = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
                raw.extend(cv.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
                std::fs::write(format!("{dir}/letters-{side}-{name}.ppm"), raw).unwrap();
            }
        }
    }

    /// Every sign the phone has is in every set, and nothing else is.
    #[test]
    fn each_set_has_every_sign_of_the_phone() {
        let mut phone: Vec<String> = Vec::new();
        for file in [&include_bytes!("../../marks/signs-76.bin")[..], include_bytes!("../../marks/pixels-96.bin"), include_bytes!("../../marks/signs-52.bin"), include_bytes!("../../../../open/settings/signs-68.bin")] {
            let at = |i: usize| u16::from_le_bytes([file[i], file[i + 1]]) as usize;
            let mut i = 6;
            for _ in 0..at(4) {
                let n = file[i] as usize;
                phone.push(String::from_utf8(file[i + 1..i + 1 + n].to_vec()).unwrap());
                i += 1 + n + 14 + 2 * at(i + 1 + n + 10);
                i += 4 + (at(i) | at(i + 2) << 16);
            }
        }
        // (these two are no signs: what is being built is told by Violet's own films)
        phone.retain(|n| n != "build" && n != "plant");
        phone.push("tree".into());
        phone.sort();
        phone.dedup();
        assert!(phone.len() > 90, "{}", phone.len());
        for of in NAMES {
            let mut there = signs(of);
            there.sort();
            assert_eq!(there, phone, "{of}");
        }
    }

    /// Whatever its size, a sign is there, stays about in its box, and is as heavy as the others of its set.
    #[test]
    fn a_sign_reads_at_every_size() {
        for of in NAMES {
            for side in [40.0, 68.0, 76.0, 96.0, 128.0] {
                let ink: Vec<(String, f32)> = signs(of)
                    .into_iter()
                    .map(|n| {
                        let m = mask(of, &n, REST, side).unwrap();
                        let over = side * 0.075;
                        assert!(m.x as f32 >= -over && m.y as f32 >= -over && (m.x as f32 + m.w as f32) <= side + over && (m.y as f32 + m.h as f32) <= side + over, "{of} {n} at {side}: {} {} {} {}", m.x, m.y, m.w, m.h);
                        let long = m.w.max(m.h) as f32 / side;
                        assert!((0.66..=1.14).contains(&long), "{of} {n} at {side}: {long} of its box");
                        (n, m.cover.iter().map(|c| f32::from(*c)).sum::<f32>() / 255.0 / side / side)
                    })
                    .collect();
                let middle = {
                    let mut v: Vec<f32> = ink.iter().map(|i| i.1).collect();
                    v.sort_by(f32::total_cmp);
                    v[v.len() / 2]
                };
                for (n, i) in ink.iter().filter(|(n, _)| !matches!(n.as_str(), "starred" | "dots")) {
                    assert!((0.36..2.3).contains(&(i / middle)), "{of} {n} at {side}: {i} of {middle}");
                }
            }
        }
    }

    /// The owner, 25 December: "some wiggle too fast and too strong". A sign that moves has every dot of its line within half a point.
    #[test]
    fn what_moves_stays_within_half_a_point_and_rests() {
        for of in ["loop", "crayon"] {
            let set = set(of).unwrap();
            for side in [68.0f32, 96.0, 120.0] {
                let (mut most, mut loud) = (0.0f32, 0.0f32);
                for (name, parts) in &set.signs {
                    for part in parts {
                        let rest = points(&set, part, far(name), 0, side);
                        for moved in 1..MOVES {
                            for (a, b) in rest.iter().flatten().zip(points(&set, part, far(name), moved, side).iter().flatten()) {
                                let went = (a[0] - b[0]).hypot(a[1] - b[1]) * side / 100.0 / super::super::SCALE;
                                (most, loud) = (most.max(went), if name == "volume" { loud.max(went) } else { loud });
                            }
                        }
                    }
                }
                assert!((0.15..=0.5).contains(&most) && (0.05..=0.35).contains(&loud), "{of} at {side}: {most} pt, Sound {loud} pt");
            }
            let (fps, count, from, turns) = film(of);
            assert!(fps <= 6.0 && (count - from) as f64 / fps <= 2.0 && !turns);
        }
        for of in ["pebble", "thread"] {
            assert_eq!((film(of).1, frames(of, 76.0), frames(of, 120.0)), (1, 1, 1), "{of} stands still");
        }
    }

    #[test]
    fn a_sign_draws_itself_from_nothing_to_all_of_it() {
        for of in ["loop", "crayon"] {
            for name in ["home", "music", "starred"] {
                let ink = |k: usize| mask(of, name, Pose::Drawn(k), 120.0).unwrap().cover.iter().map(|c| u32::from(*c)).sum::<u32>();
                let way: Vec<u32> = (1..=DRAWN).map(ink).collect();
                assert!(way.windows(2).all(|w| w[1] >= w[0]) && way[DRAWN - 1] > way[0], "{of} {name}: {way:?}");
            }
            let (a, b) = (mask(of, "home", Pose::Drawn(DRAWN), 120.0).unwrap(), mask(of, "home", REST, 120.0).unwrap());
            assert!(a.cover == b.cover, "all of it is the sign at rest");
        }
        assert_eq!([in_film(0), in_film(3), in_film(8), in_film(9), in_film(10), in_film(11)], [REST, Pose::Drawn(3), REST, Pose::Moves(1), Pose::Moves(2), REST]);
        assert_eq!([in_row(0, 120.0), in_row(7, 120.0), in_row(8, 120.0), in_row(1, 76.0)], [Pose::Drawn(1), REST, Pose::Moves(1), Pose::Moves(1)]);
    }

    /// SETS_SHEET=DIR: every sign of each set as the phone draws it, light and dark (PPM), at 60, 34 and 20 points.
    #[test]
    fn sheets() {
        let Ok(dir) = std::env::var("SETS_SHEET") else { return };
        let f = super::super::Typography::load();
        for of in NAMES {
            for (dark, ground, tile, ink, words) in [(false, 0xFFFF_FFFF, 0xFFF0_F0F0, 0xFF1C_1C1C, 0xFF6E_6E6E), (true, 0xFF00_0000, 0xFF17_1717, 0xFFEC_ECEC, 0xFF9A_9A9A)] {
                let all = signs(of);
                let (cols, cw, ch) = (12, 104, 124);
                let mut cv = Canvas::new((cols * (cw + 8) + 8) * 2, (all.len().div_ceil(cols) * (ch + 8) + 8) * 2);
                cv.fill(cv.bounds(), ground);
                for (i, name) in all.iter().enumerate() {
                    let (x, y) = ((8 + i % cols * (cw + 8)) as f32, (8 + i / cols * (ch + 8)) as f32);
                    super::super::studio::soft(&mut cv, x, y, cw as f32, ch as f32, 20.0, tile);
                    let s = super::super::SCALE;
                    draw(&mut cv, of, name, REST, (x + 22.0) * s, (y + 8.0) * s, 60.0 * s, ink);
                    draw(&mut cv, of, name, REST, (x + 18.0) * s, (y + 72.0) * s, 34.0 * s, ink);
                    draw(&mut cv, of, name, REST, (x + 66.0) * s, (y + 79.0) * s, 20.0 * s, ink);
                    let style = super::super::Style { size: 9.0, line: 12.0, ..super::super::studio::text_style() };
                    f.label_mid(&mut cv, style, name, x, x + cw as f32, y + 109.0, words);
                }
                let mut raw = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
                raw.extend(cv.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
                std::fs::write(format!("{dir}/{of}-{}.ppm", if dark { "dark" } else { "light" }), raw).unwrap();
            }
        }
    }

    /// How long a sign takes, and all of a page of them (SETS_CLOCK=1).
    #[test]
    fn how_long_a_sign_takes() {
        if std::env::var_os("SETS_CLOCK").is_none() {
            return;
        }
        for of in NAMES {
            let set = set(of).unwrap();
            let t = std::time::Instant::now();
            for (_, parts) in &set.signs {
                std::hint::black_box(lay(&set, parts, FAR, REST, 96.0));
            }
            println!("{of}: {:.3} ms a sign at 48 points", t.elapsed().as_secs_f64() * 1000.0 / set.signs.len() as f64);
        }
    }
}
