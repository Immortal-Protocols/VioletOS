//! What a frame of openings and closings is made of: the movements (app_motion.rs) turned into the
//! windows motion_draw.rs draws, and what is kept for that from one frame to the next. Nothing of
//! the screen and nothing of seL4 is here (moving.rs joins it to them), so the host's films run it
//! as the phone does (tests/integration/scenarios/closing.rs).
use super::app_motion::{Look, Motion, Tile, GAP};
use super::motion_draw::{pixels, box_tone, curtain::Curtain, draw, focus, Away, Behind, Flat, Focus, Frame, HalfState, Last, Readers, Rect, Sign, Window, AWAY, CIRCLE, CURVE, HH, HW, W};
use alloc::vec::Vec;

/// Closings that may go on under a movement (each has its sign away from Home, as it has).
const UNDER: usize = AWAY - 1;
/// Half rows of a picture made small at a time: a quarter of a millisecond on the Moto G Play.
const SLICE: usize = HH / 8;

/// An application's frame, whose it is (its pid) and which of its frames (its present count).
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub of: &'a dyn Frame,
    pub owner: u32,
    pub frame: u32,
}

/// An application's page made half its size (motion_draw `halve`): kept, and drawn from at once the
/// next time if the application drew nothing since.
#[derive(Default)]
struct Half {
    px: Vec<u32>,
    state: HalfState,
}

impl Half {
    /// The next `rows` half rows of it. Whether it may be drawn from.
    fn step(&mut self, page: &Page, rows: usize) -> bool {
        if self.px.is_empty() {
            // (once, kept: never a failed allocation that takes the runtime down)
            if self.px.try_reserve_exact(HW * HH).is_err() {
                return false;
            }
            self.px.resize(HW * HH, 0);
        }
        self.state.step(&mut self.px, page.owner, page.frame, page.of, rows)
    }

    /// Whether `page` is another one by now than was handed over: every twentieth of its rows is looked at. (Its rows stay out of the caller's frame.)
    #[inline(never)]
    fn is_unlike(&self, page: &Page) -> bool {
        let (mut rows, mut small) = ([[0u32; W]; 2], [0u32; HW]);
        (10..HH).step_by(20).any(|r| {
            page.of.read(2 * r, 0, &mut rows[0]);
            page.of.read(2 * r + 1, 0, &mut rows[1]);
            pixels::halve_row(&rows[0], &rows[1], &mut small);
            small[..] != self.px[r * HW..(r + 1) * HW]
        })
    }
}

/// What came of a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drawn {
    /// Nothing moved.
    Nothing,
    /// The surface is not free yet.
    Busy,
    /// It is drawn, all of it that is not as it was: this is what it left.
    Frame(Last),
}

/// What the movements are drawn with, kept from one to the next.
#[derive(Default)]
pub struct Stage {
    /// Applications still on their way home under the movement, the first of them first.
    pub under: Vec<Motion>,
    /// What stands behind the windows, small, and whose frame that is; it has drawn a little since
    /// (its signs move): good to be drawn from, made anew when there is time.
    behind: Behind,
    behind_of: u32,
    stale: bool,
    /// What of it changed since the last frame of a movement, and since it was made small.
    changed: Option<Rect>,
    again: Option<Rect>,
    /// The pages of the last two applications that moved.
    halves: [Half; 2],
    /// The sign an opening comes out of, as it stood on the glass when it was let go (Home then
    /// draws it on, back up from its press), of which application, and the tone of its box.
    sign: Vec<u32>,
    sign_of: u32,
    /// How wide and high it was then: its place is another one meanwhile, if it was pressed and the window has been on its way home since.
    sign_is: (i32, i32),
    tone: u32,
    readers: Readers,
    /// The black round the camera is there, as it is at rest (topedge.rs): a black page that goes up runs into it.
    pub drop: bool,
    /// The application of the window on top is at work just now, and may be drawing in its page (moving.rs `at_work`).
    pub at_work: bool,
}

fn rect(t: Tile) -> Rect {
    Rect { x: t.x, y: t.y, w: t.w, h: t.h }
}

/// What applications draw anew while a window moves or the top edge lies over them, as each of them last handed it over. They draw straight into the surface that a movement
/// reads (violet's device.rs `Screen::canvas`), and one that was just being drawn was seen half done: the drawing on Violet's page was gone for a
/// picture, five times in one slow swipe. As a part is handed over its application waits for the answer, and all of its page is whole.
#[derive(Default)]
pub struct Parts(Vec<Part>);

struct Part {
    owner: u32,
    at: Rect,
    px: Vec<u32>,
}

impl Parts {
    /// So many of them, and no more of the glass than this in all: to keep a fifth of it takes 2.6 ms on the Moto G Play, and the longest frame of a
    /// movement 13.1, in a refresh of 16.7. (An application that draws more than that anew each time is read as it is.)
    const MOST: usize = 8;
    const AREA: i32 = Rect::GLASS.w * Rect::GLASS.h / 5;

    /// Application `owner` hands `part` of its page over: that is kept, and what is kept of it already is as it is there now.
    pub fn handed(&mut self, owner: u32, part: Rect, page: &dyn Frame) {
        let part = part.on_glass(0);
        if part.w <= 0 || part.h <= 0 {
            return;
        }
        let mut whole = false;
        for p in self.0.iter_mut().filter(|p| p.owner == owner) {
            p.take(part, page);
            whole |= p.at.with(part) == p.at;
        }
        if whole || part.w * part.h > Self::AREA {
            return;
        }
        self.0.retain(|p| p.owner != owner || p.at.with(part) != part);
        // (the ones that were not drawn for the longest time go: nobody draws in them now)
        while self.0.len() >= Self::MOST || self.0.iter().map(|p| p.at.w * p.at.h).sum::<i32>() + part.w * part.h > Self::AREA {
            self.0.remove(0);
        }
        let (mut px, all) = (Vec::new(), (part.w * part.h) as usize);
        if self.0.try_reserve(1).is_ok() && px.try_reserve_exact(all).is_ok() {
            px.resize(all, 0);
            let mut p = Part { owner, at: part, px };
            p.take(part, page);
            self.0.push(p);
        }
    }

    /// Nothing of `owner`'s moves.
    pub fn forget(&mut self, owner: u32) {
        self.0.retain(|p| p.owner != owner);
    }

    /// Row `y` of application `owner`'s `page` from `x0` on: what is kept of it, and the rest from the page.
    fn row(&self, owner: u32, page: &dyn Frame, y: usize, x0: usize, out: &mut [u32]) {
        let (mut x, end) = (x0, x0 + out.len());
        while x < end {
            // the part that stands at `x`, or else where the next one begins
            let (mut here, mut next) = (None, end);
            for p in self.0.iter().filter(|p| p.owner == owner && (p.at.y..p.at.y + p.at.h).contains(&(y as i32))) {
                let (a, b) = (p.at.x as usize, (p.at.x + p.at.w) as usize);
                if a <= x && x < b {
                    (here, next) = (Some(p), b.min(end));
                    break;
                } else if a > x {
                    next = next.min(a);
                }
            }
            let to = &mut out[x - x0..next - x0];
            match here {
                Some(p) => {
                    let at = (y - p.at.y as usize) * p.at.w as usize + x - p.at.x as usize;
                    to.copy_from_slice(&p.px[at..at + to.len()]);
                }
                None => page.read(y, x, to),
            }
            x = next;
        }
    }

    /// The same over `dst`, all of the glass, which has the page already: only what is kept of it within `area` is put down.
    pub fn over(&self, owner: u32, area: Rect, dst: &mut [u32]) {
        for p in self.0.iter().filter(|p| p.owner == owner) {
            let Some(r) = both(p.at, area) else { continue };
            for y in r.y..r.y + r.h {
                let (at, from) = ((y * Rect::GLASS.w + r.x) as usize, ((y - p.at.y) * p.at.w + r.x - p.at.x) as usize);
                dst[at..at + r.w as usize].copy_from_slice(&p.px[from..from + r.w as usize]);
            }
        }
    }
}

impl Part {
    /// What of it lies in `part` is as `page` has it now.
    fn take(&mut self, part: Rect, page: &dyn Frame) {
        let Some(r) = both(self.at, part) else { return };
        for y in r.y..r.y + r.h {
            let at = ((y - self.at.y) * self.at.w + r.x - self.at.x) as usize;
            page.read(y as usize, r.x as usize, &mut self.px[at..at + r.w as usize]);
        }
    }
}

/// What two have together.
fn both(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let r = Rect { x, y, w: (a.x + a.w).min(b.x + b.w) - x, h: (a.y + a.h).min(b.y + b.h) - y };
    (r.w > 0 && r.h > 0).then_some(r)
}

/// The page of application `owner` as it was last handed over (`Parts`).
pub struct Whole<'a> {
    pub page: &'a dyn Frame,
    pub owner: u32,
    pub parts: &'a Parts,
}

impl Frame for Whole<'_> {
    fn read(&self, y: usize, x0: usize, out: &mut [u32]) {
        self.parts.row(self.owner, self.page, y, x0, out);
    }
}

impl Stage {
    /// The half-size copy that is, or shall be, application `owner`'s.
    fn half(&mut self, owner: u32) -> &mut Half {
        // (the one used last is the first: the other gives way)
        if !self.halves[0].state.is_of(owner) {
            self.halves.swap(0, 1);
        }
        &mut self.halves[0]
    }

    /// The page of the application `owner` half its size (HW x HH), if its `frame`th frame has been made so for a movement.
    pub fn small(&self, owner: u32, frame: u32) -> Option<&[u32]> {
        self.halves.iter().find(|h| h.state.is_all_of(owner, frame)).map(|h| &h.px[..HW * HH])
    }

    /// The application of a window that moves, or is about to, hands `part` of its `page` over, and does not draw while it does. That page is kept half its size as it is now, whole. (All applications draw straight into the page that a movement
    /// reads. What is small of that is kept as it is, `Parts`; one that draws all of it anew was seen half done: its ground first, its keys and pills last. They were gone for a picture or two, 28 December, the owner: "sometimes when
    /// opening apps buttons and pills etc flash".)
    pub fn handed(&mut self, page: &Page, part: Rect) {
        let part = part.on_glass(0);
        let half = self.half(page.owner);
        if half.state.as_handed(page.owner) {
            half.state.again(&mut half.px, page.frame, page.of, part.y as usize / 2..(part.y + part.h + 1) as usize / 2);
        } else {
            half.step(page, HH);
        }
    }

    /// No window moves.
    pub fn rest(&mut self) {
        self.under.clear();
        self.changed = None;
        for h in &mut self.halves {
            h.state.rest();
        }
    }

    /// `m` is still on its way home when another movement begins: it goes on under that.
    pub fn goes_on(&mut self, m: Motion) {
        if m.home && !m.has_contact() {
            if self.under.len() >= UNDER {
                self.under.remove(0);
            }
            self.under.push(m);
        }
    }

    /// Application `owner`'s, if it is still on its way home under the movement: it is taken out.
    pub fn take_under(&mut self, owner: u32) -> Option<Motion> {
        self.under.iter().position(|m| m.owner == owner).map(|k| self.under.remove(k))
    }

    /// Application `owner`'s is among those.
    pub fn is_under(&self, owner: u32) -> bool {
        self.under.iter().any(|m| m.owner == owner)
    }

    /// A movement begins over a glass at rest, which shows what is behind it but for `owed`.
    pub fn begins(&mut self, owed: Option<Rect>) -> Last {
        self.changed = owed;
        Last::NONE
    }

    /// Application `pid` drew `part` of its frame anew, while application `behind` stands behind a
    /// movement (None: nothing moves).
    pub fn presented(&mut self, pid: u32, part: Rect, behind: Option<u32>) {
        if pid == self.behind_of {
            self.stale = true;
            // (by its rows, which are what it takes to read them again: a tile as wide as Home is no more of them than one half as wide)
            if part.h * 4 > Rect::GLASS.h {
                self.behind.forget();
            }
            self.again = Some(self.again.map_or(part, |a| a.with(part)));
        }
        if behind == Some(pid) {
            self.changed = Some(self.changed.map_or(part, |c| c.with(part)));
        }
    }

    /// What of what is behind changed since the last frame, once.
    pub fn take_changed(&mut self) -> Option<Rect> {
        self.changed.take()
    }

    /// The sign at `tile` of Home's frame, or what stands there on the page of another application, which the application `owner` opens out of, as
    /// it stands.
    pub fn take_sign(&mut self, owner: u32, home: &dyn Frame, tile: Tile) {
        self.sign_of = 0;
        let (w, h) = (tile.w.max(1) as usize, tile.h.max(1) as usize);
        if self.sign.len() < w * h && self.sign.try_reserve_exact(w * h - self.sign.len()).is_err() {
            return;
        }
        self.sign.resize(w * h, 0);
        for (y, row) in self.sign.chunks_exact_mut(w).enumerate() {
            home.read((tile.y + y as i32).clamp(0, Rect::GLASS.h - 1) as usize, tile.x as usize, row);
        }
        self.sign_is = (w as i32, h as i32);
        self.tone = box_tone(&Flat { px: &self.sign, w }, Rect { x: 0, y: 0, w: tile.w, h: tile.h });
        self.sign_of = owner;
    }

    /// Application `owner`'s frame will stand behind the next movement: what is known of it is good
    /// if it drew nothing since.
    pub fn behind_anew(&mut self, owner: u32) {
        if self.behind_of != owner || self.stale {
            self.behind.forget();
            (self.behind_of, self.stale, self.again) = (owner, false, None);
        }
    }

    /// The next slice of what a movement needs made small: what will be behind it, then the page of
    /// the application that will move. Whether more is left.
    pub fn ahead(&mut self, behind: Option<&Page>, page: Option<&Page>) -> bool {
        if let Some(p) = behind.filter(|p| p.owner == self.behind_of) {
            if !self.behind.ready() && (self.behind.take(p.of, SLICE) || self.behind.begun()) {
                return true;
            }
        }
        page.is_some_and(|p| {
            let half = self.half(p.owner);
            !half.step(p, SLICE) && !half.px.is_empty()
        })
    }

    /// The frame `motion` and the closings under it stand at, from row `band` on: behind them
    /// `back`, their signs on `home`, their pages in `pages` (those of the closings first, `motion`'s
    /// last). `last`: what the frame before left on the glass (None: it is not known). `target` gives
    /// the surface to draw a part of the glass into.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    pub fn frame<'d>(&mut self, motion: &Motion, back: &Page, home: &dyn Frame, pages: &[Option<Page>], last: Option<Last>, band: usize, target: impl FnOnce(Rect) -> Option<&'d mut [u32]>) -> Drawn {
        if !motion.dirty && self.changed.is_none() && last.is_some() && !self.under.iter().any(|m| m.dirty) {
            return Drawn::Nothing;
        }
        if self.behind_of != back.owner {
            self.behind_anew(back.owner);
        }
        let look = motion.look();
        // (the page small, a part a frame where it was not made ready)
        // (while its application draws in it, as it was last handed over: half its size, which is not seen in what moves for a picture or two)
        let page = pages.last().copied().flatten();
        let held = self.at_work && page.is_some_and(|p| { let half = self.half(motion.owner); half.state.as_handed(p.owner) && (look.half || half.is_unlike(&p)) });
        let small = held || look.half && page.is_some_and(|p| self.half(motion.owner).step(&p, HH / 4));
        let mut looks = [Look::NONE; AWAY];
        let mut away: Away = [None; AWAY];
        let movers = || self.under.iter().chain([motion]);
        for ((l, a), m) in looks.iter_mut().zip(&mut away).zip(movers()) {
            *l = m.look();
            *a = l.hole.zip(m.ground).map(|(t, g)| (rect(t), g));
        }
        // (a sign Home shows pressed is seen behind the window too, as soft as the rest; one whose place
        // is empty anyway is not)
        let focus = focus(look.veil);
        if let Some(part) = self.again.take_if(|_| focus != Focus::Clear) {
            let unseen = away.iter().flatten().any(|(r, _)| r.with(part) == *r);
            if !unseen {
                self.behind.again(back.of, part);
            }
        }
        let focus = self.behind.show(back.of, focus, &away);
        // (as large as it was taken. Read as large as its place is now, the picture was sheared, and past its end the runtime stopped, and the phone with it: an app opened, sent home and touched again before it was there)
        let (sign_w, sign_h) = self.sign_is;
        let sign_px = Flat { px: &self.sign, w: sign_w.max(1) as usize };
        let mut windows = Vec::new();
        if windows.try_reserve(3 * (UNDER + 1)).is_err() {
            return Drawn::Nothing;
        }
        for (k, m) in self.under.iter().chain([motion]).enumerate() {
            let (l, top) = (&looks[k], k == self.under.len());
            let sign = (l.sign > 0).then(|| {
                // (what stands in a place on another application's page is one picture: no name goes before it, and beside a corner of it
                // stands what goes round the window too)
                let corner = if l.body > 0.0 { 0 } else { m.corner.unwrap_or(16) };
                let name_rows = if m.onto { 0 } else { m.tile.name_rows() };
                let home = if m.onto { back.of } else { home };
                if top && !m.home && self.sign_of == m.owner {
                    Sign { of: &sign_px, at: Rect { x: 0, y: 0, w: sign_w, h: sign_h }, corner, name_rows, tone: self.tone }
                } else {
                    Sign { of: home, at: rect(m.tile), corner, name_rows, tone: box_tone(home, rect(m.tile)) }
                }
            });
            let half = self.halves.iter().find(|h| (l.half || held && top) && h.state.whole_of(m.owner) && (small || !top));
            let page = pages.get(k).copied().flatten();
            let half = half.map(|h| Flat { px: &h.px, w: HW });
            if m.onto && sign.is_some() {
                // what goes round it, the picture of its place, and over that its own page as far as it has come
                let at = windows.len();
                push(&mut windows, m, &Look { page: 0, ..*l }, focus, None, None, sign, false);
                if l.body > 0.0 {
                    let round = windows[at].round(l.body, m.body_tone(), 256);
                    windows.insert(at, round);
                }
                if page.is_some() && l.page > 0 {
                    push(&mut windows, m, &Look { page: 256, there: l.page, sign: 0, line: 0, ..*l }, focus, page, half, None, false);
                }
                continue;
            }
            let at = windows.len();
            push(&mut windows, m, l, focus, page, half, sign, self.drop && m.paper | 0xff00_0000 == 0xff00_0000);
            if l.body > 0.0 {
                let round = windows[at].round(l.body, m.body_tone(), 256);
                windows.insert(at, round);
            }
        }
        let next = Last::of(focus, away, &windows);
        let clip = last.map_or(Rect::GLASS.on_glass(band), |last| last.to(&next, self.changed, band));
        if clip.w > 0 && clip.h > 0 {
            let Some(dst) = target(clip) else { return Drawn::Busy };
            draw(dst, clip, back.of, &mut self.behind, focus, &away, &windows, &mut self.readers);
        }
        self.changed = None;
        Drawn::Frame(next)
    }
}

/// The windows of one movement: the gap of ground its sign has round it, and the window itself.
#[allow(clippy::too_many_arguments)]
fn push<'a>(out: &mut Vec<Window<'a>>, m: &Motion, look: &Look, focus: Focus, page: Option<Page<'a>>, half: Option<Flat<'a>>, sign: Option<Sign<'a>>, drop: bool) {
    let window = Window {
        x0: look.x0,
        y0: look.y0,
        x1: look.x1,
        y1: look.y1,
        corner: look.corner,
        curve: CIRCLE + (CURVE - CIRCLE) * look.soft,
        there: look.there,
        line: look.line,
        paper: m.paper,
        page: if page.is_some() { look.page } else { 0 },
        of: page.map(|p| p.of),
        half,
        sign: look.sign,
        name: look.name,
        from: sign,
        curtain: look.curtain.map(|c| (Curtain { tip: c.tip, off: c.off, more: c.more }, drop)),
    };
    if let (true, Some(ground)) = (look.gap > 0, m.ground) {
        out.push(window.round(GAP, focus.lit(ground), look.gap));
    }
    out.push(window);
}
