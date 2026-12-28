//! How a finished thing looks: the picture the Mac's test phone was taken of it, and the one of what was there before. The new
//! one pours into the phone from its top edge, by itself, under a finger, or with the two words under it.
use super::*;
use std::collections::HashMap;
use std::rc::Rc;

/// The phone: 204 wide in the middle, 16 under the head.
const AT: (f32, f32, f32, f32) = (78., HEAD_END + 16., 204., 453.);
/// The two words under it.
const WORDS: (f32, f32) = (AT.1 + AT.3 + 17., 48.);
const W: usize = 408;
const H: usize = 906;

/// Pictures as large as they are shown, by their names; None for one that is not there (yet).
#[derive(Default)]
pub struct Pictures(HashMap<String, Option<Rc<Vec<u32>>>>);

/// How far the new one has come: 0 the old one, 1 the new one.
#[derive(Clone, Copy)]
pub struct Pour {
    pub way: motion::Slide,
    /// Under a finger: where it was, and where that finger came down.
    pub held: Option<(f32, f32)>,
    /// It poured by itself once.
    pub began: Option<Instant>,
    /// The line bends as fast as it goes.
    bend: f32,
    was: f32,
}
impl Pour {
    pub fn new() -> Pour {
        Pour { way: motion::Slide::at(0.), held: None, began: None, bend: 0., was: 0. }
    }
    #[cfg(test)]
    pub fn bends(&self) -> f32 {
        self.bend
    }
}

/// 360 by 800 to the size it is shown at, each pixel between the four next to it.
fn larger(px: &[u32]) -> Vec<u32> {
    let (w, h) = (360usize, 800usize);
    let mut out = Vec::with_capacity(W * H);
    for y in 0..H {
        let fy = ((y as f32 + 0.5) * h as f32 / H as f32 - 0.5).max(0.);
        let (y0, ky) = (fy as usize, (fy.fract() * 256.) as u32);
        let y1 = (y0 + 1).min(h - 1);
        for x in 0..W {
            let fx = ((x as f32 + 0.5) * w as f32 / W as f32 - 0.5).max(0.);
            let (x0, kx) = (fx as usize, (fx.fract() * 256.) as u32);
            let x1 = (x0 + 1).min(w - 1);
            let row = |y: usize| violet::canvas::mix_w(px[y * w + x0], px[y * w + x1], kx);
            out.push(0xff00_0000 | violet::canvas::mix_w(row(y0), row(y1), ky));
        }
    }
    out
}

impl Pictures {
    fn get(&mut self, a: &Agent, name: &str) -> Option<Rc<Vec<u32>>> {
        if name.is_empty() {
            return None;
        }
        if let Some(Some(p)) = self.0.get(name) {
            return Some(p.clone());
        }
        let data = std::fs::read(format!("{}{name}", a.shop.files.picture)).ok();
        let px = data.and_then(|d| violet::shop::pics::png(&d)).filter(|p| p.len() == 360 * 800).map(|p| Rc::new(larger(&p)));
        if self.0.len() >= 4 {
            self.0.clear();
        }
        self.0.insert(name.into(), px.clone());
        px
    }
}

/// There is a picture of that name.
pub fn has(a: &Agent, name: &str) -> bool {
    !name.is_empty() && std::path::Path::new(&format!("{}{name}", a.shop.files.picture)).exists()
}
/// There is a picture of how the finished thing looks.
pub fn there(a: &Agent, job: &crate::builds::Job) -> bool {
    has(a, &job.after)
}

type Key = (Hit, String, &'static str);

pub fn build(p: &mut Pen, a: &Agent, id: u64) {
    let Some(job) = a.builds.job(id) else { return };
    let main = if job.waits {
        Some((Hit::Allow(id), "Install".to_string(), "get"))
    } else {
        a.app_of(job).map(|app| (Hit::Open(app), format!("Open {}", job.title), ""))
    };
    page(p, a, &job.title, (&job.after, &job.before), main, [(Hit::ToStore(id), "Add to the store".into(), ""), (Hit::ChangeIt(id), "Change it".into(), "")]);
}

pub fn offer(p: &mut Pen, a: &Agent) {
    let Some(o) = &a.staged_offer else { return };
    let main = (o.state == "ready").then(|| (Hit::Install, "Install".to_string(), "get"));
    page(p, a, &o.title, (&o.picture, ""), main, [(Hit::NotNow, "Not now".into(), ""), (Hit::ChangeOffer, "Change it".into(), "")]);
}

/// The phone with the two pictures by their names, and the keys: the white one over two that share a row.
fn page(p: &mut Pen, a: &Agent, title: &str, (after, before): (&str, &str), main: Option<Key>, low: [Key; 2]) {
    let v = p.view;
    head(p, title);
    let (after, before) = {
        let mut all = v.pictures.borrow_mut();
        (all.get(a, after), all.get(a, before))
    };
    let mut pour = v.pour.get();
    let two = before.is_some();
    if pour.began.is_none() {
        pour.began = Some(p.now);
        pour.way.set(if two && !motion::reduced() { 0. } else { 1. });
        pour.was = pour.way.value();
    }
    if !two {
        // (one picture alone: there is nothing to wait for)
        v.poured.set(true);
    }
    // by itself, a moment after it is seen
    let age = pour.began.map_or(0., |t| p.now.saturating_duration_since(t).as_secs_f32());
    if two && pour.held.is_none() && age > 1.1 && age < 60. && pour.way.value() <= 0. && !pour.way.moving() && pour.began.is_some() && !v.poured.get() {
        v.poured.set(true);
        pour.way.go(true, p.now);
    }
    let at = if two { pour.way.at_now(p.now) } else { 1. };
    if p.whole {
        // (0.9 of it is left after a sixtieth of a second, however many frames there were)
        let frames = v.drawn.get().map_or(1., |d| p.now.saturating_duration_since(d).as_secs_f32() * 60.).clamp(0., 8.);
        pour.bend = ((pour.bend + (at - pour.was) * 3.4) * 0.9f32.powf(frames)).clamp(-1., 1.);
        pour.was = at;
    }
    let bend = pour.bend;
    v.pour.set(pour);
    let (x, y, w, h) = AT;
    let corner = w * 0.1375 / 1.268;
    for (out, c) in [(w * 0.021 + 2.5, DOWN), (w * 0.021 + 1., BLACK), (0., BOX)] {
        p.soft(x - out, y - out, w + 2. * out, h + 2. * out, corner + out, c);
    }
    match after {
        Some(after) => {
            let r = p.rect(x, y, w, h);
            let cut = violet::corner::Cut::new(r, corner * fp::SCALE, violet::corner::CURVE);
            // where the new one ends, for each column: its line hangs with its speed and is never quite still while it goes
            let going = at > 0. && at < 1.;
            let t = seconds(p.now) as f32;
            let line: Vec<f32> = (0..W)
                .map(|i| {
                    let (px, u) = (i as f32 / 2., (i as f32 / W as f32 - 0.5) * 2.);
                    (at * (h + 44.) - 22. + bend * 34. * (1. - u * u) + if going { (px * 0.05 + t * 2.6).sin() * (1.2 + bend.abs() * 5.) } else { 0. }) * fp::SCALE
                })
                .collect();
            let clip = p.cv.clip();
            let r = r.intersect(clip);
            let seen = p.seen;
            let (x0, y0) = ((x * fp::SCALE) as i32, ((y + p.down) * fp::SCALE) as i32);
            let (least, most) = line.iter().fold((f32::MAX, f32::MIN), |(a, b), l| (a.min(*l), b.max(*l)));
            for sy in r.y0..r.y1 {
                let iy = (sy - y0) as usize;
                if iy >= H {
                    continue;
                }
                let whole = cut.whole(sy);
                let (new, old) = (&after[iy * W..(iy + 1) * W], before.as_ref().map(|b| &b[iy * W..(iy + 1) * W]));
                let at = |ix: usize| -> u32 {
                    let off = line[ix] - iy as f32;
                    0xff00_0000 | match old {
                        Some(old) if off < 0. => old[ix],
                        // (a black line between the two)
                        Some(_) if off < 3. && going => 0,
                        _ => new[ix],
                    }
                };
                // most of a row is one picture's own pixels, in one piece; only the corners are mixed
                let (a, b) = if seen >= 0.999 { (whole.0.max(r.x0), whole.1.min(r.x1)) } else { (r.x0, r.x0) };
                if a < b {
                    let row = &mut p.cv.px[sy as usize * 720 + a as usize..sy as usize * 720 + b as usize];
                    let from = (a - x0) as usize;
                    let piece = from..from + row.len();
                    match old {
                        Some(old) if (iy as f32) > most => row.copy_from_slice(&old[piece]),
                        Some(_) if iy as f32 > least - 3. => row.iter_mut().enumerate().for_each(|(n, px)| *px = at(from + n)),
                        _ => row.copy_from_slice(&new[piece]),
                    }
                }
                for sx in (r.x0..r.x1).filter(|x| !(a..b).contains(x)) {
                    let ix = (sx - x0) as usize;
                    if ix < W {
                        let k = if (whole.0..whole.1).contains(&sx) { 1. } else { f32::from(cut.at(sx, sy)) / 255. };
                        p.cv.blend(sx, sy, at(ix), k * seen);
                    }
                }
            }
        }
        None => p.middle(super::pen::small(), "Its picture is on the way.", x, x + w, y + h / 2. - 10., SOFT),
    }
    if two {
        p.hit(Hit::Pour, x, y, w, h);
        let (top, high) = WORDS;
        p.round(x, top, w, high, high / 2., KEY);
        let half = (w - 8.) / 2.;
        p.round(x + 4. + half * at, top + 4., half, high - 8., (high - 8.) / 2., WHITE);
        for (i, word) in ["Before", "After"].into_iter().enumerate() {
            let left = x + 4. + half * i as f32;
            let on = if i == 1 { at } else { 1. - at };
            p.middle(super::pen::small(), word, left, left + half, top + 14., if on > 0.5 { BLACK } else { INK });
            p.hit(Hit::Side(i == 1), left, top, half, high);
        }
    }
    let rows = if main.is_some() { 2 } else { 1 };
    if let Some((hit, word, sign)) = main {
        p.key(hit, &word, sign, true, EDGE, keys_top(2), 336., fp::studio::FOOT_CORNER);
    }
    let y = keys_top(rows) + (KEY_H + GAP) * (rows - 1) as f32;
    for (i, (hit, word, sign)) in low.into_iter().enumerate() {
        p.key(hit, &word, sign, false, EDGE + 170. * i as f32, y, 166., fp::studio::FOOT_CORNER);
    }
}

impl View {
    /// The new one pours or draws back.
    pub fn pours(&self) -> bool {
        let pour = self.pour.get();
        matches!(self.page, Page::Look(_) | Page::LookOffer) && (pour.way.moving() || pour.held.is_some() || pour.bend.abs() > 0.004 || (!self.poured.get() && pour.began.is_some()))
    }
    pub(super) fn pour_down(&self, y: f32, now: Instant) {
        let mut pour = self.pour.get();
        let at = pour.way.at_now(now);
        pour.way.set(at);
        pour.held = Some((at, y));
        self.poured.set(true);
        self.pour.set(pour);
    }
    pub(super) fn pour_move(&self, y: f32) {
        let mut pour = self.pour.get();
        if let Some((from, began)) = pour.held {
            pour.way.set((from + (y - began) / AT.3).clamp(0., 1.));
            self.pour.set(pour);
        }
    }
    /// The finger lifted: to the side it is nearer to; a tap goes to the other one.
    pub(super) fn pour_up(&self, moved: bool, now: Instant) {
        let mut pour = self.pour.get();
        if let Some((from, _)) = pour.held.take() {
            let at = pour.way.value();
            pour.way.go(if moved { at > 0.5 } else { from < 0.5 }, now);
            self.pour.set(pour);
        }
    }
    pub(super) fn pour_to(&self, new: bool, now: Instant) {
        let mut pour = self.pour.get();
        self.poured.set(true);
        pour.way.go(new, now);
        self.pour.set(pour);
    }
}
