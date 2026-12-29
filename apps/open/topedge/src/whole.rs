//! The glass as the phone puts it together, for the tests: the edge draws into two pictures in turn (glass.rs), and with each of its frames the runtime lays what changed over the page again, which is as far out of
//! focus as the edge says (runtime/open/topedge.rs `top_present`, scanout.rs `compose_top`). The page may draw itself anew at any moment, too. So a test sees every picture as it is on the glass, and whether anything
//! was left on it that should not be there: `left_over` compares it with the same picture put together from nothing.
//!
//! What the runtime reads of a frame's words, which rows it composes again, how a page goes out of focus and how one row lies on another are its own sources, as they are on the phone.
use crate::{
    fog::Haze,
    glass::PLACE,
    motion_draw::Flat,
    toplayer::{lay_over, lighten, step_back, Place},
};
use violet::{Color, Rect};

const W: usize = 720;
const H: usize = 1600;
const NONE: Rect = Rect::new(0, 0, 0, 0);

pub struct Whole {
    edge: [Vec<Color>; 2],
    back: usize,
    behind: [Rect; 2],
    place: Place,
    haze: Option<Haze>,
    /// The page under it, and how often that drew itself; and the page alone, without the phone's own line, which is in that picture but is not the page's: only this goes out of focus.
    pub page: Vec<Color>,
    alone: Vec<Color>,
    drew: u32,
    /// What is on the glass.
    pub screen: Vec<Color>,
    /// Where a finger is (points), for a film that is to show it.
    pub finger: Option<(f32, f32)>,
}

impl Whole {
    pub fn new(page: &[Color]) -> Self {
        Whole { edge: [vec![0; W * H], vec![0; W * H]], back: 0, behind: [NONE; 2], place: Place::default(), haze: None, page: page.to_vec(), alone: alone(page), drew: 1, screen: page.to_vec(), finger: None }
    }

    /// A frame of the edge (glass.rs `show`): what of it is another than in the last one, its words, and how it is painted.
    pub fn show(&mut self, changed: Rect, words: &[i32; PLACE], paint: impl FnOnce(&mut [Color], Rect)) {
        for b in &mut self.behind {
            *b = if b.is_empty() { changed } else if changed.is_empty() { *b } else { b.union(changed) };
        }
        let all = std::mem::replace(&mut self.behind[self.back], NONE);
        if !all.is_empty() {
            paint(&mut self.edge[self.back], all);
        }
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let was = std::mem::replace(&mut self.place, Place::read(&bytes).expect("seventeen words"));
        if self.place.fog.is_some() {
            self.haze.get_or_insert_with(Haze::default).reads(&Flat { px: &self.alone, w: W }, (1, self.drew));
        } else if was.fog.is_some() {
            self.haze = None;
        }
        let own = [changed.x0, changed.y0, changed.x1, changed.y1].map(|v| v.max(0) as u32);
        let mut t = self.place.touched(&was, own);
        if self.place.band != was.band || self.place.rests() != was.rests() {
            // (the line of the time is printed anew over what lies under it)
            t = [0, 0, W as u32, t[3].max(72)];
        }
        self.compose(t, self.back);
        self.back ^= 1;
    }

    /// The page drew `r` of itself: that is laid, and the edge over it.
    pub fn drew(&mut self, r: Rect, px: impl FnOnce(&mut [Color])) {
        px(&mut self.page);
        self.alone = alone(&self.page);
        self.drew += 1;
        self.compose([r.x0 as u32, r.y0 as u32, r.x1 as u32, r.y1 as u32], self.back ^ 1);
    }

    fn compose(&mut self, [x0, y0, x1, y1]: [u32; 4], shown: usize) {
        let (x0, x1) = (x0.min(W as u32) as usize, x1.min(W as u32) as usize);
        for y in y0..y1.min(H as u32) {
            let mut row = self.row(y as usize, shown);
            let at = y as usize * W;
            if x0 < x1 {
                self.screen[at + x0..at + x1].copy_from_slice(&row.as_mut_slice()[x0..x1]);
            }
        }
    }
    /// One row, put together from nothing.
    fn row(&mut self, y: usize, shown: usize) -> Vec<Color> {
        let mut row = self.page[y * W..(y + 1) * W].to_vec();
        let p = &self.place;
        steps_aside(&mut row, y, u32::from(p.band), self.page[80 * W + 2]);
        let mut lighter = p.lighter;
        if let (Some(haze), Some(fog)) = (self.haze.as_mut().filter(|h| h.ready()), &p.fog) {
            // (scanout.rs `compose_top`)
            let at_once = fog.lighter(lighter);
            haze.lay(&at_once.unwrap_or(*fog), y, 0, &mut row);
            lighter = if at_once.is_some() { 0 } else { lighter };
        }
        if p.keep < 256 {
            step_back(&mut row, p.keep);
        }
        lighten(&mut row, lighter);
        if (y as u32) < p.rows || y as u32 >= p.foot {
            lay_over(&mut row, &self.edge[shown][y * W..(y + 1) * W]);
        }
        row.iter_mut().for_each(|p| *p |= 0xff00_0000);
        row
    }
    /// The rows of the glass that are another picture than what the frame says: none, if nothing was left over. (A page that is still being read is out of focus a little later than it is said; its rows are laid again
    /// with every step of that.)
    pub fn left_over(&mut self) -> Vec<usize> {
        let shown = self.back ^ 1;
        (0..H).filter(|&y| {
            let row = self.row(y, shown);
            self.screen[y * W..(y + 1) * W].iter().zip(&row).any(|(a, b)| (a | 0xff00_0000) != *b)
        }).collect()
    }
    /// A part of it, `DIR/NAME.ppm`. (DIR `|COMMAND`: all of them one after the other to that, for a film that leaves nothing on the disk.)
    pub fn part(&self, dir: &str, name: &str, r: Rect) {
        let mut out = format!("P6 {} {} 255\n", r.width(), r.height()).into_bytes();
        for (y, x) in (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (y, x))) {
            let c = self.screen[y as usize * W + x as usize];
            // (a soft grey round, seen on black and on white)
            let there = self.finger.map_or(0.0, |(fx, fy)| 0.42 * (39.5 - (x as f32 + 0.5 - 2.0 * fx).hypot(y as f32 + 0.5 - 2.0 * fy)).clamp(0.0, 1.0));
            out.extend([16, 8, 0].map(|k| { let v = (c >> k & 255) as f32; (v + (142.0 - v) * there).round() as u8 }));
        }
        let Some(command) = dir.strip_prefix('|') else { return std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap() };
        thread_local!(static TO: std::cell::RefCell<Option<Pipe>> = const { std::cell::RefCell::new(None) });
        TO.with_borrow_mut(|to| {
            let to = to.get_or_insert_with(|| Pipe(std::process::Command::new("sh").args(["-c", command]).stdin(std::process::Stdio::piped()).spawn().unwrap()));
            std::io::Write::write_all(to.0.stdin.as_mut().unwrap(), &out).unwrap();
        });
    }
}

/// Whoever packs a film: waited for once the last picture is given.
struct Pipe(std::process::Child);
impl Drop for Pipe {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}
fn alone(page: &[Color]) -> Vec<Color> {
    let mut alone = page.to_vec();
    alone[..76 * W].fill(page[80 * W + 2]);
    alone
}
/// The time, Wi-Fi and the charge are Display's, which lets them go out as the edge says (main.rs `band`, system/compositor/status_band.rs). Here they are in the page's own picture, `ground` is what lies behind them.
pub fn steps_aside(row: &mut [Color], y: usize, band: u32, ground: Color) {
    if y >= 76 || band & 8 == 0 {
        return;
    }
    let [all, signal, wifi] = [4, 8, 12].map(|at| band >> at & 15);
    for (x, c) in row.iter_mut().enumerate() {
        let gone = if (510..556).contains(&x) { all.max(signal) } else if (556..608).contains(&x) { all.max(wifi) } else { all };
        *c = violet::mix(*c, ground, gone as f32 / 15.0);
    }
}
