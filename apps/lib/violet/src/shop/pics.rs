//! The pictures of a store: each a whole phone with the change or the application on it, 360 by 800, drawn at any size in
//! the phone's own body and never cut (the design's one rule). A picture is a PNG as the recorder writes
//! it (tools/os_store.py): eight bits, no interlace.
//!
//! A phone is named by how wide its screen is and where the screen's top left stands; its body lies round that.
use super::{blend, lens::{self, Lens}};
use crate::{
    corner::{stretch, Cut, CURVE},
    faceplate::{studio::GLASS, SCALE},
    Canvas, Color, Rect,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

/// An application's picture in the store by its file (apps/open/store/looks, taken on the emulator). The image has them once, in /etc/looks,
/// for the store and for My Violet, which both show them; a build for a computer carries its own.
#[cfg(feature = "image-fonts")]
pub fn look(file: &str) -> Option<std::borrow::Cow<'static, [u8]>> {
    std::fs::read(format!("/etc/looks/{file}.png")).ok().map(Into::into)
}
#[cfg(not(feature = "image-fonts"))]
pub fn look(file: &str) -> Option<std::borrow::Cow<'static, [u8]>> {
    macro_rules! looks {
        ($($name:literal)*) => { match file { $($name => &include_bytes!(concat!("../../../../open/store/looks/", $name, ".png"))[..],)* _ => return None } };
    }
    Some(looks![
        "agent" "arcade" "arrakis" "bastion" "bitchat" "calculator" "chess" "community" "compass" "dead-air" "dead-west" "focus-timer" "health"
        "hypernova" "ladybird" "locomo" "maps" "marble-run" "meld" "missions" "moonlander" "mulholland" "music" "myviolet" "night-shift" "notes"
        "orbit" "osstore" "pdfreader" "pebbles" "pixels" "pixelstudio" "pluck" "recorder" "sandwake" "settings" "share-clock" "stack" "sunslip"
        "typewriter" "violetcity" "wifispeed"
    ].into())
}

pub const W: usize = 360;
pub const H: usize = 800;
const BODY: Color = 0xFF000000;
/// The same on a dark page, where black would not be seen.
const BODY_IN_THE_DARK: Color = crate::dusk::own(0x3A_3A3A);
fn body_on(cv: &Canvas) -> Color {
    if cv.is_dark() { BODY_IN_THE_DARK } else { BODY }
}
/// A page that has no picture yet.
const EMPTY: Color = 0xFFF4F4F4;

/// How high the screen of a phone is that is `w` wide.
pub fn tall(w: f32) -> f32 {
    w * H as f32 / W as f32
}
/// How thick its body is round that screen.
pub fn body(w: f32) -> f32 {
    w * 0.021 + 1.0
}
/// How round its screen looks at the corners: the glass's own, as much smaller.
pub fn round(w: f32) -> f32 {
    GLASS * w / W as f32
}

pub struct Picture {
    /// Another one for every picture there ever was: whose the copies are that it is out of focus with (lens.rs).
    no: u64,
    /// Its dots, `dots` across and down: 360 by 800, or as many as a page shows it with (`large`).
    px: Arc<Vec<u32>>,
    dots: (usize, usize),
    /// Made once for each size it was drawn at.
    sizes: RefCell<HashMap<(usize, usize), Arc<Vec<u32>>>>,
    /// Since when it is on a phone that somebody saw empty before.
    late: Cell<Option<Instant>>,
}
/// So long (seconds) a picture that comes late takes to stand on its phone.
const COMES: f32 = 0.28;

/// As many pictures as are held at once (a megabyte and a half each): what a screen of phones three across shows, and
/// the rows next to it. (18 while the OS Store came with 28 looks, 20 with 33. All of its small pictures stay there, and with 38 of them one had to go whenever somebody typed a letter: two more are 3 MB at the most.)
const HELD: usize = 22;
/// So much each of them weighs: one that is only as large as a list shows it (`Picture::listed`) takes a third of the room two across, and a seventh three across.
const WEIGHS: usize = 7;

/// Lets go of as many of the pictures that are not `near` as there are more than a store may hold; which they were, so that they
/// are asked for again when their phones come by. (All that were not near went at once: whoever turned round found nothing but empty phones, and every picture was read again while the list went on.)
pub fn trim(pics: &mut HashMap<String, Picture>, near: &[String]) -> Vec<String> {
    let mut over = pics.values().map(Picture::weighs).sum::<usize>().saturating_sub(HELD * WEIGHS);
    let mut far = Vec::new();
    // (the large ones first: with one of them the most is won)
    for large in [true, false] {
        for (k, p) in pics.iter().filter(|(k, p)| (p.dots.0 >= W) == large && !near.contains(k)) {
            if over == 0 {
                break;
            }
            over = over.saturating_sub(p.weighs());
            far.push(k.clone());
        }
    }
    away(far.iter().filter_map(|k| pics.remove(k)).collect());
    far
}
/// They are let go of beside the loop, a piece at a time. (A phone takes as long to give memory back as to take it, and nothing else of the system runs meanwhile: a dozen pictures let go of at
/// once, each with its copies, stopped a list under the owner's finger for 68 ms, on the Moto G Play, 27 December.) While something moves none goes (`way`).
fn away(gone: Vec<Picture>) {
    const REST: Duration = Duration::from_millis(12);
    let one_by_one = move || {
        gives_way();
        for Picture { px, sizes, .. } in gone {
            for piece in sizes.into_inner().into_values().chain([px]) {
                way();
                drop(piece);
                std::thread::sleep(REST);
            }
        }
    };
    // (where there is no thread to be had they go at once, as they are the closure's)
    let _ = std::thread::Builder::new().name("pictures".into()).spawn(one_by_one);
}

/// What the loop of a store does now, for the threads that unpack its pictures beside it: since when something moves on the glass (nanoseconds, 0: nothing does), and whether a list is pushed.
static MOVES: AtomicU64 = AtomicU64::new(0);
static PUSHED: AtomicBool = AtomicBool::new(false);
thread_local!(static GIVES: Cell<bool> = const { Cell::new(false) });
/// Nothing that moves is longer on its way than this; what does (a finger that rests on a page) is not waited for.
const LONG: Duration = Duration::from_millis(900);

fn nanos() -> u64 {
    static BEGAN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_nanos() as u64 + 1
}
/// Something moves on the glass, or not any more; a list goes with a finger or runs on.
pub fn moves(on: bool, list: bool) {
    if !on {
        MOVES.store(0, Ordering::Relaxed);
    } else if MOVES.load(Ordering::Relaxed) == 0 {
        MOVES.store(nanos(), Ordering::Relaxed);
    }
    PUSHED.store(list, Ordering::Relaxed);
}
/// Something begins to move, whatever else does already: said by who has heard of it, before its first picture. (Letters typed one after the other are one movement for the loop. Counted from the first of them it was longer than `LONG` by the
/// third, and pictures were unpacked in the middle of it.)
pub fn begins() {
    MOVES.store(nanos(), Ordering::Relaxed);
}
/// Whether something does, and has not for too long.
pub fn something_moves() -> bool {
    let since = MOVES.load(Ordering::Relaxed);
    since > 0 && nanos().saturating_sub(since) < LONG.as_nanos() as u64
}
/// Whoever unpacks pictures on this thread gives way from now on, many times in every picture: while something moves it stands still, and while a list is pushed it takes no more than half of the time. (All threads of an application take turns on
/// one core, runtime/open/cores.rs, so a thread of its own is none of its own: a picture that was being unpacked as a movement began took 80 ms, and half of each of the first pictures of the movement went into it. The owner's phone, 28 December.)
pub fn gives_way() {
    GIVES.set(true);
}
/// A part of a picture is done.
fn way() {
    if !GIVES.get() {
        return;
    }
    while something_moves() {
        std::thread::sleep(Duration::from_millis(4));
    }
    if PUSHED.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(3));
    }
}

/// A PNG's pixels, scaled to 360 by 800; None when it is not one this phone reads.
pub fn png(data: &[u8]) -> Option<Vec<u32>> {
    let (all, w, h) = read(data)?;
    Some(if (w, h) == (W, H) { all } else { scaled(&all, w, h, W, H) })
}

/// A phone in a picture somebody took of one, 360 by 800: the picture itself when it has a phone's shape, or the first
/// of several that stand side by side on one ground. None: it shows something else, and a phone is never cut.
pub fn phone_in(data: &[u8]) -> Option<Vec<u32>> {
    let (all, w, h) = read(data)?;
    let shape = w as f32 / h as f32;
    if (0.43..0.48).contains(&shape) {
        return Some(if (w, h) == (W, H) { all } else { scaled(&all, w, h, W, H) });
    }
    let one = (h * W).div_ceil(H);
    let ground = |x: usize| x < w && (0..h).step_by(3).all(|y| all[y * w + x] == all[one + 2]);
    if w < 2 * one || !(one + 2..one + 6).all(ground) {
        return None;
    }
    let first: Vec<u32> = (0..h).flat_map(|y| all[y * w..y * w + one].iter().copied()).collect();
    Some(if (one, h) == (W, H) { first } else { scaled(&first, one, h, W, H) })
}

/// A PNG's pixels as they are, and its size.
fn read(data: &[u8]) -> Option<(Vec<u32>, usize, usize)> {
    way();
    let body = data.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let word = |b: &[u8], i: usize| b.get(i..i + 4).map(|v| u32::from_be_bytes(v.try_into().unwrap()) as usize);
    let (mut i, mut w, mut h, mut kind) = (0, 0, 0, 0);
    let (mut z, mut palette) = (Vec::new(), Vec::new());
    while let Some(len) = word(body, i) {
        let name = body.get(i + 4..i + 8)?;
        let d = body.get(i + 8..(i + 8).checked_add(len)?)?;
        match name {
            b"IHDR" => {
                (w, h, kind) = (word(d, 0)?, word(d, 4)?, *d.get(9)?);
                if d.get(8) != Some(&8) || d.get(12) != Some(&0) || w == 0 || h == 0 || w > 2000 || h > 4000 {
                    return None;
                }
            }
            b"PLTE" => palette = d.to_vec(),
            b"IDAT" => z.extend_from_slice(d),
            b"IEND" => break,
            _ => {}
        }
        i += 12 + len;
    }
    let n = match kind {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let stride = w * n;
    let mut raw = crate::http::inflate_zlib_in_parts(&z, (stride + 1) * h, way).ok()?;
    // each row's filter taken off, in place
    for y in 0..h {
        let (done, rest) = raw.split_at_mut(y * (stride + 1));
        let up = if y > 0 { Some(&done[(y - 1) * (stride + 1) + 1..]) } else { None };
        let (filter, row) = rest[..stride + 1].split_first_mut()?;
        if y % 128 == 127 {
            way();
        }
        // (the simple ones for all of a row at once: they are most of them)
        match (*filter, up) {
            (0, _) | (2, None) => continue,
            (2, Some(up)) => {
                row.iter_mut().zip(up).for_each(|(p, u)| *p = p.wrapping_add(*u));
                continue;
            }
            (1, _) => {
                for x in n..stride {
                    row[x] = row[x].wrapping_add(row[x - n]);
                }
                continue;
            }
            _ => {}
        }
        for x in 0..stride {
            let a = if x >= n { row[x - n] as i32 } else { 0 };
            let b = up.map_or(0, |u| u[x] as i32);
            let c = if x >= n { up.map_or(0, |u| u[x - n] as i32) } else { 0 };
            let add = match *filter {
                3 => (a + b) / 2,
                4 => {
                    let (pa, pb, pc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
                    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                }
                _ => return None,
            };
            row[x] = row[x].wrapping_add(add as u8);
        }
    }
    let rgb = |r: u8, g: u8, b: u8| 0xFF000000 | (r as u32) << 16 | (g as u32) << 8 | b as u32;
    let mut colours = [0xFF000000u32; 256];
    colours.iter_mut().zip(palette.chunks_exact(3)).for_each(|(c, p)| *c = rgb(p[0], p[1], p[2]));
    let mut all: Vec<u32> = Vec::with_capacity(w * h);
    for (y, row) in raw.chunks_exact(stride + 1).map(|row| &row[1..]).enumerate() {
        if y % 256 == 255 {
            way();
        }
        match kind {
            0 => all.extend(row.iter().map(|&p| rgb(p, p, p))),
            3 => all.extend(row.iter().map(|&p| colours[p as usize])),
            4 => all.extend(row.chunks_exact(2).map(|p| rgb(p[0], p[0], p[0]))),
            2 => all.extend(row.chunks_exact(3).map(|p| rgb(p[0], p[1], p[2]))),
            _ => all.extend(row.chunks_exact(4).map(|p| rgb(p[0], p[1], p[2]))),
        }
    }
    Some((all, w, h))
}

/// The three colours of a pixel apart from each other, room above each: they can be weighed and added all at once.
#[inline(always)]
fn apart(p: u32) -> u64 {
    let p = p as u64;
    p & 0xFF | (p & 0xFF00) << 8 | (p & 0xFF_0000) << 16
}
/// Back together, after weights that make 256.
#[inline(always)]
fn together(v: u64) -> u64 {
    (v + 0x80_0080_0080) >> 8 & 0xFF_00FF_00FF
}

/// `src` (w by h) at tw by th: every pixel the mean of what it covers. First each row across, then the rows down.
fn scaled(src: &[u32], w: usize, h: usize, tw: usize, th: usize) -> Vec<u32> {
    way();
    // which pixels one new pixel covers, and how much of each, 256 in all
    let cover = |n: usize, tn: usize| -> Vec<(usize, Vec<u64>)> {
        (0..tn)
            .map(|t| {
                let (a, b) = (t as f32 * n as f32 / tn as f32, (t + 1) as f32 * n as f32 / tn as f32);
                let (i0, i1) = ((a as usize).min(n - 1), (b.ceil() as usize).min(n).max(a as usize + 1).min(n));
                let part: Vec<f32> = (i0..i1.max(i0 + 1)).map(|i| (b.min((i + 1) as f32) - a.max(i as f32)).max(0.0)).collect();
                let all: f32 = part.iter().sum::<f32>().max(1e-6);
                let mut weights: Vec<u64> = part.iter().map(|p| (p / all * 256.0).round() as u64).collect();
                let most = (0..weights.len()).max_by_key(|&i| weights[i]).unwrap_or(0);
                let rest: u64 = weights.iter().enumerate().filter(|(i, _)| *i != most).map(|(_, v)| v).sum();
                weights[most] = 256 - rest.min(256);
                (i0, weights)
            })
            .collect()
    };
    let (across, down) = (cover(w, tw), cover(h, th));
    let mut rows = vec![0u64; tw * h];
    for (n, (line, out)) in src.chunks_exact(w).zip(rows.chunks_exact_mut(tw)).enumerate() {
        if n % 128 == 127 {
            way();
        }
        for (o, (i, weights)) in out.iter_mut().zip(&across) {
            *o = together(line[*i..].iter().zip(weights).map(|(p, k)| apart(*p) * k).sum());
        }
    }
    let mut out = Vec::with_capacity(tw * th);
    let mut sum = vec![0u64; tw];
    for (n, (i, weights)) in down.iter().enumerate() {
        if n % 256 == 255 {
            way();
        }
        sum.fill(0);
        for (row, k) in rows[i * tw..].chunks_exact(tw).zip(weights) {
            sum.iter_mut().zip(row).for_each(|(s, p)| *s += p * k);
        }
        out.extend(sum.iter().map(|v| {
            let v = together(*v);
            marked((v & 0xFF | v >> 8 & 0xFF00 | v >> 16 & 0xFF_0000) as u32)
        }));
    }
    out
}

/// `src` (w by h) larger, at tw by th, each pixel between its neighbours.
fn grown(src: &[u32], w: usize, h: usize, tw: usize, th: usize) -> Vec<u32> {
    let place = |t: usize, n: usize, tn: usize| ((((t as f32 + 0.5) * n as f32 / tn as f32 - 0.5).max(0.0) * 256.0) as usize).min((n - 1) << 8);
    let across: Vec<(usize, u64)> = (0..tw).map(|t| place(t, w, tw)).map(|u| (u >> 8, (u & 255) as u64)).collect();
    // (a row of the picture spread out once serves every row it reaches)
    let spread = |y: usize| -> Vec<u64> {
        let line = &src[y * w..(y + 1) * w];
        across.iter().map(|&(i, f)| together(apart(line[i]) * (256 - f) + apart(line[(i + 1).min(w - 1)]) * f)).collect()
    };
    let mut out = Vec::with_capacity(tw * th);
    let mut two: Option<(usize, Vec<u64>, Vec<u64>)> = None;
    for t in 0..th {
        let v = place(t, h, th);
        let (y, f) = (v >> 8, (v & 255) as u64);
        let rows = match two.take() {
            Some(rows) if rows.0 == y => rows,
            Some((was, _, next)) if was + 1 == y => (y, next, spread((y + 1).min(h - 1))),
            _ => (y, spread(y), spread((y + 1).min(h - 1))),
        };
        out.extend(rows.1.iter().zip(&rows.2).map(|(a, b)| {
            let v = together(a * (256 - f) + b * f);
            marked((v & 0xFF | v >> 8 & 0xFF00 | v >> 16 & 0xFF_0000) as u32)
        }));
        two = Some(rows);
    }
    out
}

impl Picture {
    pub fn of(mut px: Vec<u32>) -> Picture {
        for p in &mut px {
            *p = marked(*p);
        }
        static NO: AtomicU64 = AtomicU64::new(0);
        Picture { no: NO.fetch_add(1, Ordering::Relaxed), px: Arc::new(px), dots: (W, H), sizes: RefCell::new(HashMap::new()), late: Cell::new(None) }
    }
    /// One that a page shows larger than 360 by 800, its phone's screen `wide` points: from a PNG with that many dots it is drawn there dot for
    /// dot. (A smaller PNG is what any other picture is.)
    pub fn large(data: &[u8], wide: f32) -> Option<Picture> {
        let (all, w, h) = read(data)?;
        let to = size(wide);
        let dots = if w >= to.0 && h >= to.1 { to } else { (W, H) };
        Some(Picture { dots, ..Picture::of(if (w, h) == dots { all } else { scaled(&all, w, h, dots.0, dots.1) }) })
    }

    /// One that a list shows, its phones' screens `wide` points: made that small once, where it was read, and nothing else of it is kept. So a store can hold all it has, and none is late when a finger throws the page by.
    pub fn listed(data: &[u8], wide: f32) -> Option<Picture> {
        let (all, w, h) = read(data)?;
        let (tw, th) = size(wide);
        Some(Picture::listed_of(scaled(&all, w, h, tw, th), wide))
    }
    /// The same from its dots, as many as that.
    pub fn listed_of(px: Vec<u32>, wide: f32) -> Picture {
        Picture { dots: size(wide), ..Picture::of(px) }
    }
    /// How much room it takes, of `WEIGHS`.
    fn weighs(&self) -> usize {
        // (one of 360 by 800 has those of a list with it)
        if self.dots == (W, H) { WEIGHS } else { (self.dots.0 * self.dots.1).div_ceil(W * H * 2 / WEIGHS) }
    }

    /// The same, made ready where it was read (no frame waits for it): at the sizes a list of phones shows.
    pub fn ready(px: Vec<u32>) -> Picture {
        Picture::ready_at(px, &[super::page::TWO, super::page::THREE])
    }
    /// The same for a store that shows its phones that wide.
    pub fn ready_at(px: Vec<u32>, wide: &[f32]) -> Picture {
        let p = Picture::of(px);
        for &w in wide {
            let (wide, high) = size(w);
            p.at(wide, high);
        }
        p
    }

    /// It came when its phone stood there empty already: from now on it fades in, and does not jump there.
    pub fn comes(&self) {
        self.late.set(Some(crate::frame::time()));
    }
    /// How much of it is there, 0 to 1.
    pub fn there(&self) -> f32 {
        let Some(at) = self.late.get() else { return 1.0 };
        let t = crate::frame::time().saturating_duration_since(at).as_secs_f32() / COMES;
        if t >= 1.0 {
            self.late.set(None);
            return 1.0;
        }
        crate::faceplate::spring::ease(t)
    }

    /// It may be out of focus soon: a part of what that takes is made now (a phone needs a millisecond for each). False: all of it is there.
    pub fn soften(&self) -> bool {
        let mut lens = Lens::of(self.no);
        let more = lens.make(&self.at(W, H));
        lens.back();
        more
    }

    /// The same picture, for whoever makes something of it beside the loop.
    pub fn again(&self) -> Picture {
        Picture { no: self.no, px: self.px.clone(), dots: self.dots, sizes: RefCell::default(), late: Cell::new(None) }
    }
    /// It in this size, which is not kept here.
    pub(super) fn sized(&self, w: usize, h: usize) -> Vec<u32> {
        let from = self.dots;
        match (w, h) {
            _ if (w, h) == from => self.px.to_vec(),
            _ if w > from.0 => grown(&self.px, from.0, from.1, w, h),
            _ => scaled(&self.px, from.0, from.1, w, h),
        }
    }
    /// As this phone's own screen, edge to edge (`whole`).
    pub(super) fn whole(&self) -> Vec<u32> {
        let px = self.sized(crate::W, crate::H);
        let mut out = px.clone();
        quiet(&mut out, &px);
        out
    }

    pub(super) fn at(&self, w: usize, h: usize) -> Arc<Vec<u32>> {
        // (the page's one phone shows it as it is)
        if (w, h) == self.dots {
            return self.px.clone();
        }
        if let Some(p) = self.sizes.borrow().get(&(w, h)) {
            return p.clone();
        }
        let made = Arc::new(self.sized(w, h));
        let mut sizes = self.sizes.borrow_mut();
        if sizes.len() >= 5 {
            sizes.clear();
        }
        sizes.insert((w, h), made.clone());
        made
    }
}

/// `blur` points out of focus, on a phone as wide as the page's one: a number that is another one whenever the picture looks otherwise.
pub fn step(blur: f32) -> u32 {
    lens::step(blur * W as f32 / super::page::ONE)
}

/// A picture on a phone's screen, read a row at a time: as it is, or out of focus.
struct Seen {
    /// It at the size of the screen.
    own: Arc<Vec<u32>>,
    wide: usize,
    high: usize,
    /// What it is out of focus with, and the rows that were read last (their numbers, and what is in them).
    soft: Option<(Lens, [(usize, Vec<Color>); 2])>,
}
impl Seen {
    fn of(pic: &Picture, (wide, high): (usize, usize), blur: f32) -> Seen {
        let soft = (step(blur) > 0).then(|| {
            let mut lens = Lens::of(pic.no);
            lens.turn(&pic.at(W, H), step(blur), wide);
            (lens, std::array::from_fn(|_| (usize::MAX, vec![0; wide])))
        });
        Seen { own: pic.at(wide, high), wide, high, soft }
    }
    /// Row `y` and the one under it.
    fn rows(&mut self, y: usize) -> [&[Color]; 2] {
        let both = [y, (y + 1).min(self.high - 1)];
        let Some((lens, rows)) = &mut self.soft else { return both.map(|y| &self.own[y * self.wide..][..self.wide]) };
        for y in both {
            // (one that follows another is in the other place: so each is made once)
            let (no, row) = &mut rows[y % 2];
            if std::mem::replace(no, y) != y {
                lens.row(&self.own, y, row);
            }
        }
        let [even, odd] = &self.soft.as_ref().unwrap().1;
        both.map(|y| if y % 2 == 0 { &even.1[..] } else { &odd.1[..] })
    }
    fn row(&mut self, y: usize) -> &[Color] {
        self.rows(y)[0]
    }
}
impl Drop for Seen {
    fn drop(&mut self) {
        if let Some((lens, _)) = self.soft.take() {
            lens.back();
        }
    }
}

/// A screen `w` points wide in device pixels.
pub(super) fn size(w: f32) -> (usize, usize) {
    ((w * SCALE).round() as usize, (tall(w) * SCALE).round() as usize)
}

/// A pixel of a picture, which no look may change (crate::canvas::PICTURE).
fn marked(p: u32) -> u32 {
    crate::canvas::PICTURE | (p & 0xFF_FFFF)
}

/// A whole phone, its screen `w` wide with its top left at (x, y) (points), `pic` on it (a grey page while it is on its way).
pub fn phone(cv: &mut Canvas, pic: Option<&Picture>, x: f32, y: f32, w: f32) {
    soft(cv, pic, x, y, w, 0.0);
}
/// The same with its picture `blur` points out of focus (`step`). The phone itself is as sharp as ever.
pub fn soft(cv: &mut Canvas, pic: Option<&Picture>, x: f32, y: f32, w: f32, blur: f32) {
    let px = |v: f32| (v * SCALE).round() as i32;
    let (wide, high) = size(w);
    let screen = Rect::new(px(x), px(y), px(x) + wide as i32, px(y) + high as i32);
    let edge = px(body(w));
    let whole = screen.inset(-edge);
    let clip = cv.clip();
    if !whole.touches(clip) {
        return;
    }
    super::meter::composed(whole.intersect(clip), 1);
    // (what stands inside something has its corner less the gap: here the other way round)
    let corner = round(w) * SCALE;
    // (only where the screen leaves it to be seen: at its ends, and beside the screen)
    let bend = (corner * stretch(CURVE)).ceil() as i32 + 2 * edge;
    for (y0, y1) in [(whole.y0, whole.y0 + bend), (whole.y1 - bend, whole.y1)] {
        cv.set_clip(clip.intersect(Rect::new(whole.x0, y0, whole.x1, y1)));
        cv.soft_rect(whole, corner + edge as f32, body_on(cv));
    }
    cv.set_clip(clip);
    for (x0, x1) in [(whole.x0, screen.x0), (screen.x1, whole.x1)] {
        cv.fill(Rect::new(x0, whole.y0 + bend, x1, whole.y1 - bend), body_on(cv));
    }
    let Some(pic) = pic else {
        cv.soft_rect(screen, corner, EMPTY);
        return;
    };
    let (mut seen, cut) = (Seen::of(pic, (wide, high), blur), Cut::new(screen, corner, CURVE));
    let there = pic.there();
    if there < 1.0 {
        cv.soft_rect(screen, corner, EMPTY);
        let much = (there * 256.0) as u32;
        for cy in screen.y0.max(clip.y0)..screen.y1.min(clip.y1) {
            let line = seen.row((cy - screen.y0) as usize);
            let (a, b) = cut.whole(cy);
            let (from, to) = (a.max(clip.x0), b.min(clip.x1));
            if from < to {
                let at = cy as usize * cv.w;
                blend::onto(&mut cv.px[at + from as usize..at + to as usize], &line[(from - screen.x0) as usize..], much);
            }
            for cx in (screen.x0..a).chain(b..screen.x1) {
                cv.blend8(cx, cy, line[(cx - screen.x0) as usize], (f32::from(cut.at(cx, cy)) * there) as u8);
            }
        }
        return;
    }
    for cy in screen.y0.max(clip.y0)..screen.y1.min(clip.y1) {
        let line = seen.row((cy - screen.y0) as usize);
        let (a, b) = cut.whole(cy);
        let (from, to) = (a.max(clip.x0), b.min(clip.x1));
        if from < to {
            let at = cy as usize * cv.w;
            cv.px[at + from as usize..at + to as usize].copy_from_slice(&line[(from - screen.x0) as usize..(to - screen.x0) as usize]);
        }
        for cx in (screen.x0..a).chain(b..screen.x1) {
            cv.blend8(cx, cy, line[(cx - screen.x0) as usize], cut.at(cx, cy));
        }
    }
}

/// Where the line at the top of a phone's screen says something: the time at the left, the signs at the right; from where to where across
/// and down (points on a screen 360 wide).
const SAYS: [(f32, f32); 2] = [(12.0, 80.0), (258.0, 352.0)];
const LINE: (f32, f32) = (5.0, 33.0);

/// The same phone, only so much of it there (0 to 1) over whatever it stands on: what comes onto a page, or goes from it, while others move (shop/sift.rs). Each of its pixels is worked out once. (It was drawn whole and then laid under what
/// was there before, which had been kept for that: every pixel went through the memory seven times, and four phones took more than a picture of a movement has.)
pub fn thin(cv: &mut Canvas, pic: Option<&Picture>, x: f32, y: f32, w: f32, there: f32) {
    let much = (there * 256.0).round() as u32;
    if much >= 256 {
        return soft(cv, pic, x, y, w, 0.0);
    } else if much == 0 {
        return;
    }
    let px = |v: f32| (v * SCALE).round() as i32;
    let (wide, high) = size(w);
    let screen = Rect::new(px(x), px(y), px(x) + wide as i32, px(y) + high as i32);
    let edge = px(body(w));
    let whole = screen.inset(-edge);
    let on = whole.intersect(cv.clip());
    if on.is_empty() {
        return;
    }
    super::meter::composed(on, 1);
    let corner = round(w) * SCALE;
    let (outer, inner) = (Cut::new(whole, corner + edge as f32, CURVE), Cut::new(screen, corner, CURVE));
    let (frame, empty) = (cv.toned(body_on(cv)), cv.toned(EMPTY));
    let (own, late) = (pic.map(|p| p.at(wide, high)), pic.map_or(0.0, Picture::there));
    let part = |a: u8| u32::from(a) * much / 255;
    for cy in on.y0..on.y1 {
        let row = &mut cv.px[cy as usize * cv.w..][..cv.w];
        let mut lay = |from: i32, to: i32, line: Option<&[Color]>, c: Color, much: u32| {
            let (from, to) = (from.max(on.x0), to.min(on.x1));
            if from < to {
                let out = &mut row[from as usize..to as usize];
                match line {
                    Some(line) => blend::onto(out, &line[(from - screen.x0) as usize..], much),
                    None => blend::into(out, c, much),
                }
            }
        };
        let (a, b) = outer.whole(cy);
        for cx in (whole.x0..a).chain(b..whole.x1) {
            lay(cx, cx + 1, None, frame, part(outer.at(cx, cy)));
        }
        if !(screen.y0..screen.y1).contains(&cy) {
            lay(a, b, None, frame, much);
            continue;
        }
        let (i, j) = inner.whole(cy);
        lay(a, screen.x0, None, frame, much);
        lay(screen.x1, b, None, frame, much);
        let line = own.as_ref().filter(|_| late > 0.0).map(|own| &own[(cy - screen.y0) as usize * wide..][..wide]);
        for cx in (screen.x0.max(a)..i).chain(j..screen.x1.min(b)) {
            let own = line.map_or(empty, |l| l[(cx - screen.x0) as usize]);
            lay(cx, cx + 1, None, crate::canvas::mix_w(frame, own, u32::from(inner.at(cx, cy)) * 256 / 255) | 0xFF00_0000, part(outer.at(cx, cy)));
        }
        if late < 1.0 {
            lay(i, j, None, empty, much);
        }
        if line.is_some() {
            lay(i, j, line, 0, if late < 1.0 { (much as f32 * late) as u32 } else { much });
        }
    }
}

/// A row of a picture without what the phone in it says at its top, as far as `gone`: there, every column goes from the picture's colour
/// over the line to the one under it. `v` is the row, between two of the picture's own; `all` is the picture, `wide` across.
/// (As large as the glass a picture lies under this phone's own line: two clocks and two batteries, one upon the other.)
fn silent(row: &mut [u32], all: &[u32], wide: usize, v: f32, gone: f32) {
    let k = wide as f32 / W as f32;
    let (over, under) = (LINE.0 * k, LINE.1 * k);
    if gone <= 0.0 || v <= over || v >= under {
        return;
    }
    let (a, b, t) = (&all[over as usize * wide..][..wide], &all[under as usize * wide..][..wide], (v - over) / (under - over));
    for (from, to) in SAYS {
        let (from, to) = ((from * k) as usize, ((to * k) as usize).min(wide));
        // (over the line lies one page and under it another: that is an edge of something, and no line on a page. The open control center has none)
        if differ(&a[from..to], &b[from..to]) {
            continue;
        }
        for x in from..to {
            row[x] = marked(crate::mix(row[x], crate::mix(a[x], b[x], t), gone));
        }
    }
}
/// Whether two pieces of a picture lie on grounds that have nothing to do with each other.
fn differ(a: &[u32], b: &[u32]) -> bool {
    let far = |(a, b): (&u32, &u32)| (0..3).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap_or(0);
    let all: Vec<u32> = a.iter().zip(b).step_by(8).map(far).collect();
    all.iter().sum::<u32>() > 48 * all.len() as u32
}

/// The picture as this phone's own screen, edge to edge.
pub fn whole(cv: &mut Canvas, pic: &Picture) {
    let px = pic.at(crate::W, crate::H);
    let n = cv.px.len();
    cv.px[..].copy_from_slice(&px[..n]);
    quiet(&mut cv.px[..], &px);
}
/// A picture as large as the glass without what it says at its top.
fn quiet(out: &mut [u32], px: &[u32]) {
    for y in 0..(LINE.1 * SCALE) as usize {
        silent(&mut out[y * crate::W..][..crate::W], px, crate::W, y as f32, 1.0);
    }
}

/// How far a soft corner's edge is from its box, so far down its bend (both of the bend's length, 0 to 1). Worked out once: several phones that move have it four times a row.
fn bend(deep: f32) -> f32 {
    const N: usize = 1024;
    static ALL: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    // (closest together where it is steepest)
    let all = ALL.get_or_init(|| (0..=N + 1).map(|i| 1.0 - (1.0 - (1.0 - (i as f32 / N as f32).powi(2)).max(0.0).powf(CURVE)).max(0.0).powf(1.0 / CURVE)).collect());
    let at = deep.clamp(0.0, 1.0).sqrt() * N as f32;
    let (i, f) = (at as usize, at.fract());
    all[i] + (all[i + 1] - all[i]) * f
}

/// One row of a box with soft corners that stands between the pixels: where it begins and ends in each quarter of the row.
pub(super) struct Row {
    ends: [(f32, f32); 4],
    /// How many of the quarters it is in at all.
    pub(super) n: usize,
}
impl Row {
    /// Row `y` of a box (its left, top, right and bottom) whose bend is `r` long.
    pub(super) fn of(y: i32, at: (f32, f32, f32, f32), r: f32) -> Row {
        Row::bent(y, at, r, CURVE)
    }
    /// The same with a curve of its own: 2 is a circle's.
    pub(super) fn bent(y: i32, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32, curve: f32) -> Row {
        let mut row = Row { ends: [(0.0, 0.0); 4], n: 0 };
        for q in 0..4 {
            let at = y as f32 + (q as f32 + 0.5) / 4.0;
            let deep = (at - y0).min(y1 - at);
            if deep < 0.0 {
                continue;
            }
            let out = if deep >= r {
                0.0
            } else if curve == CURVE {
                r * bend(deep / r)
            } else {
                r * (1.0 - (1.0 - (1.0 - deep / r).powf(curve)).max(0.0).powf(1.0 / curve))
            };
            row.ends[row.n] = (x0 + out, x1 - out);
            row.n += 1;
        }
        row
    }
    /// How much of pixel `x` is in it.
    pub(super) fn at(&self, x: i32) -> f32 {
        let x = x as f32;
        self.ends[..self.n].iter().map(|(a, b)| ((x + 1.0 - a).min(b - x)).clamp(0.0, 1.0)).sum::<f32>() / 4.0
    }
    /// The pixels all of which are in it.
    pub(super) fn whole(&self) -> (i32, i32) {
        if self.n < 4 {
            return (i32::MAX, i32::MIN);
        }
        let (a, b) = self.ends.iter().fold((f32::MIN, f32::MAX), |(a, b), e| (a.max(e.0), b.min(e.1)));
        (a.ceil() as i32, b.floor() as i32)
    }
    /// The pixels any of which is.
    pub(super) fn any(&self) -> (i32, i32) {
        let (a, b) = self.ends[..self.n].iter().fold((f32::MAX, f32::MIN), |(a, b), e| (a.min(e.0), b.max(e.1)));
        (a.floor() as i32, b.ceil() as i32)
    }
}

/// What lies round the screen of a phone: how wide its body is and the line round that (points at rest), the line's colour and the body's.
type Round = (f32, f32, Color, Color);
/// On black (depth.rs).
pub(super) const ON_BLACK: Round = (4.5, 1.5, 0xFF4A4A4A, BODY);

/// A phone that moves, on black (Time Machine): the middle of its screen's top edge at (cx, top) (points), the screen `w` wide
/// at rest and `k` of that now, `dark` 0 to 1 into black, its picture `blur` out of focus (`soft`). What the one before it hides, whose
/// top and size are `front`, is not drawn.
#[allow(clippy::too_many_arguments)]
pub fn moving(cv: &mut Canvas, pic: Option<&Picture>, cx: f32, top: f32, w: f32, k: f32, dark: f32, front: Option<(f32, f32)>, blur: f32) {
    scaled_phone(cv, pic, cx, top, w, k, dark, front, ON_BLACK, 0.0, blur);
}

/// A phone on its way from one place on a page to another, with the body `phone` gives it: its screen `w` wide now, its left top
/// at (x, y), any of them between two pixels, and its picture `blur` out of focus (`soft`).
pub fn flying(cv: &mut Canvas, pic: Option<&Picture>, x: f32, y: f32, w: f32, blur: f32) {
    // (from the size it is kept at that is next to this one: none is made while it flies)
    let base = if w <= super::page::TWO { super::page::TWO } else { super::page::ONE };
    let k = w / base;
    // (what it says at its top goes as it comes to fill the glass)
    let gone = ((w - super::page::ONE) / (W as f32 - super::page::ONE)).clamp(0.0, 1.0);
    // (and at the glass's own corners its body is the phone's own black)
    let around = match body_on(cv) {
        BODY => BODY,
        grey => crate::dusk::own(crate::mix(grey, BODY, gone)),
    };
    scaled_phone(cv, pic, x + w / 2.0, y, base, k, 0.0, None, (body(w) / k, 0.0, around, around), gone, blur);
}

/// How a phone stands that one pushes along, or that gives under a finger: its screen `w` wide at rest with its left top at (x, y), and
/// `k` of that now, about its own middle.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub k: f32,
    /// How much of it (0 to 1) has gone into the page it stands on.
    pub pale: f32,
    pub ground: Color,
    /// What is on its screen where there is no picture.
    pub blank: Color,
}
/// Such a phone: the versions of an application side by side, and any phone under a finger (My Violet).
pub fn pushed(cv: &mut Canvas, pic: Option<&Picture>, s: Stand) {
    let around = body_on(cv);
    let (ground, blank) = (cv.toned(s.ground), cv.toned(s.blank));
    faded_phone(cv, pic, s.x + s.w / 2.0, s.y + tall(s.w) * (1.0 - s.k) / 2.0, s.w, s.k, (s.pale, ground), None, (body(s.w), 0.0, around, around), 0.0, 0.0, blank);
}

#[allow(clippy::too_many_arguments)]
fn scaled_phone(cv: &mut Canvas, pic: Option<&Picture>, cx: f32, top: f32, w: f32, k: f32, dark: f32, front: Option<(f32, f32)>, about: Round, gone: f32, blur: f32) {
    let empty = cv.toned(EMPTY);
    faded_phone(cv, pic, cx, top, w, k, (dark, BODY), front, about, gone, blur, empty);
}

/// `fades`: how far (0 to 1) all of it has gone into which colour.
#[allow(clippy::too_many_arguments)]
fn faded_phone(cv: &mut Canvas, pic: Option<&Picture>, cx: f32, top: f32, w: f32, k: f32, fades: (f32, Color), front: Option<(f32, f32)>, about: Round, gone: f32, blur: f32, blank: Color) {
    let (wide, high) = size(w);
    let (x0, y0) = (cx * SCALE - wide as f32 * k / 2.0, top * SCALE);
    // a phone's screen and what lies round it, as boxes, and how long the bend of each is
    let grown = |top: f32, k: f32, by: f32| {
        let (by, half, y) = (by * k * SCALE, wide as f32 * k / 2.0, top * SCALE);
        ((cx * SCALE - half - by, y - by, cx * SCALE + half + by, y + high as f32 * k + by), (round(w) * k * SCALE + by) * stretch(CURVE))
    };
    let all_of_it = about.0 + about.1;
    let (rim, frame, screen) = (grown(top, k, all_of_it), grown(top, k, about.0), grown(top, k, 0.0));
    let before = front.map(|(top, k)| grown(top, k, all_of_it));
    let light = ((1.0 - fades.0.clamp(0.0, 1.0)) * 256.0) as u32;
    // (into black there is nothing to add)
    let into = fades.1 & 0xFF_FFFF;
    let dim = |c: u32| match light {
        256 => c,
        _ if into == 0 => 0xFF00_0000 | ((c & 0xFF00FF) * light >> 8 & 0xFF00FF) | ((c & 0xFF00) * light >> 8 & 0xFF00),
        _ => 0xFF00_0000 | crate::canvas::mix_w(c, into, 256 - light) & 0xFF_FFFF,
    };
    let (line, body, swaps) = (dim(about.2), dim(about.3), cv.exchanges());
    let mut seen = pic.map(|p| Seen::of(p, (wide, high), blur));
    let clip = cv.clip();
    // a step of one pixel in the picture, in 65536ths
    let step = (65536.0 / k) as i64;
    let begin = |at: i32, from: f32| (((at as f32 + 0.5 - from) / k - 0.5) * 65536.0) as i64;
    // the row of the picture that is being drawn, between two of its own and as dark as it is; one more at its end
    let mut here = vec![marked(dim(blank)); wide + 1];
    // how the columns of the screen that it covers show it
    let first = (rim.0.0.floor() as i32).max(clip.x0);
    let across = blend::Across::new(((rim.0.2.ceil() as i32).min(clip.x1) - first).max(0) as usize, begin(first, x0), step, wide);
    for y in (rim.0.1.floor() as i32).max(clip.y0)..(rim.0.3.ceil() as i32).min(clip.y1) {
        let outer = Row::of(y, rim.0, rim.1);
        if outer.n == 0 {
            continue;
        }
        let (from, to) = outer.any();
        let (from, to) = (from.max(clip.x0), to.min(clip.x1));
        // (`hidden`: the columns the one in front covers in this row. All of them: so it does in every row further down)
        let hidden = before.as_ref().map(|b| Row::of(y, b.0, b.1)).filter(|r| r.n == 4).map_or((0, 0), |r| r.whole());
        if hidden.0 <= from && to <= hidden.1 {
            break;
        }
        let (black, glass) = (Row::of(y, frame.0, frame.1), Row::of(y, screen.0, screen.1));
        if let Some(p) = seen.as_mut().filter(|_| glass.n > 0) {
            let v = begin(y, y0).clamp(0, (high as i64 - 1) << 16);
            let (v0, f) = ((v >> 16) as usize, (v >> 8 & 255) as u32);
            let [a, b] = p.rows(v0);
            // (darkened in the same go: Time Machine's)
            let lit = if into == 0 { light } else { 256 };
            let next = f * lit >> 8;
            blend::both(&mut here[..wide], a, lit - next, b, next);
            if light < lit {
                blend::into(&mut here[..wide], into, 256 - light);
            }
            here[..wide].iter_mut().for_each(|p| *p = marked(*p));
            silent(&mut here, &p.own, wide, v as f32 / 65536.0, gone);
            here[wide] = here[wide - 1];
        }
        let sample = |u: i64| -> u32 {
            let u = u.clamp(0, (wide as i64 - 1) << 16);
            let (i, f) = ((u >> 16) as usize, (u >> 8 & 255) as u32);
            marked(crate::canvas::mix_w(here[i], here[i + 1], f))
        };
        let edge = |cv: &mut Canvas, x: i32| {
            let mut c = crate::mix(line, body, black.at(x));
            let on = glass.at(x);
            if on > 0.0 {
                c = crate::mix(c, sample(begin(x, x0)), on);
            }
            cv.blend(x, y, if swaps { crate::dusk::own(c) } else { c }, outer.at(x));
        };
        let edge = |cv: &mut Canvas, x: i32| {
            if x < hidden.0 || x >= hidden.1 {
                edge(cv, x);
            }
        };
        // the screen in one go, what lies round it pixel by pixel; above and below the screen nearly all of a row is black
        let (a, b) = if glass.n > 0 { glass.whole() } else { black.whole() };
        let (a, b) = (a.max(from), b.min(to));
        if a >= b {
            (from..to).for_each(|x| edge(cv, x));
            continue;
        }
        (from..a).for_each(|x| edge(cv, x));
        let row = y as usize * cv.w;
        for (a, b) in if hidden.0 < hidden.1 { [(a, b.min(hidden.0)), (a.max(hidden.1), b)] } else { [(a, b), (0, 0)] } {
            if a >= b {
                continue;
            }
            let span = &mut cv.px[row + a as usize..row + b as usize];
            if glass.n == 0 {
                span.fill(body);
            } else {
                across.draw(span, (a - first) as usize, &here);
            }
        }
        (b..to).for_each(|x| edge(cv, x));
    }
}

#[cfg(test)]
mod tests;
