//! How the pages of My Violet look at one moment: everything where pages.rs has put it, with what lives on it (`Life`: Violet's ring, a
//! shape that fills, words that change). The page of an app and the one of its versions are drawn by the App Store's own pen (`Pen::shop`).
use crate::facts::{Does, Facts};
use crate::kit::{self as k, body, sign, thin, title, words, From, Say, Tones, BESIDE, IN, ROW_CORNER, SIGN};
use crate::looks::Look;
use crate::pages::{self, El, Foot, Hit, Mark, Page, Put, Scr, Shop, CAP, HEAD, KEY, RING, RING_Y, SAYS_Y};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use violet::{
    corner::{Cut, CURVE},
    faceplate::{
        self as fp,
        edges,
        made::{self, Growing},
        ring::{self, Mode, Ring},
        spring::{spring, Motion},
        studio as st,
        tokens::Spring,
        touch::{Pressed, Touch},
        Typography, SCALE,
    },
    select,
    shop::{page as shop, parts as p, product::Act},
    Canvas, Rect,
};

/// How far what streams into Violet's large ring comes from, by its own size.
const STREAMS: f32 = 0.61;
/// None of that comes among the words under the ring: over so much above them it fades. And so does a page over the keys.
const FADES: f32 = 12.0;
/// The shape of the battery (v14/hub14.js HUB14): its corner, and that of the end of what is black in it; the battery's cap.
/// It fills once, this long after its page began to come.
const SOLID: f32 = 30.0;
const END: f32 = 7.0;
const CAP_IS: [f32; 2] = [8.0, 34.0];
const FILLS: Spring = spring(0.62, 0.95);
const FILLS_AFTER: Duration = Duration::from_millis(180);

/// What of a page moves in this frame, beside what a finger is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moves {
    does: bool,
    says: bool,
    level: bool,
    makes: bool,
    /// A picture fades in.
    pub looks: bool,
}

pub struct Life {
    /// Violet, as she is now, and what she does.
    ring: Ring,
    does: [Say; 2],
    /// Words that change where they stand: the value of a row by its name.
    says: HashMap<String, Say>,
    /// How far the shape is black, and when it begins to fill.
    level: Motion,
    fills: Option<Instant>,
    /// How far what she makes is seen to be.
    makes: Growing,
    /// The phone and the Mac: 0 apart, 1 one; the seconds since they were seen.
    near: f32,
    t: f64,
    at: Option<Instant>,
}

/// One step of a value on its spring; true if it moved in this frame.
fn step(m: &mut Motion, dt: f32, by: &Spring, near: f32) -> bool {
    let moves = m.moving();
    if moves {
        m.step(dt, by, near);
    }
    moves
}

impl Life {
    pub fn new() -> Life {
        Life {
            ring: Ring::new(ring::TALK_POINTS),
            does: Default::default(),
            says: HashMap::new(),
            level: Motion::at(0.0),
            fills: None,
            makes: Growing::at(0.0),
            near: 0.0,
            t: 0.0,
            at: None,
        }
    }

    /// What the facts say now of Violet.
    pub fn says(&mut self, f: &Facts, now: Instant) {
        self.ring.set(match &f.does {
            Does::Makes(_) => Mode::Build,
            Does::Listens => Mode::Listen,
            Does::Thinks => Mode::Think,
            Does::Speaks => Mode::Speak,
            Does::NoMac | Does::Idle => Mode::Idle,
        });
        let (what, far) = pages::does(f);
        self.does[0].set(&what, now);
        self.does[1].set(&far, now);
    }

    /// A page with a solid shape on it opens: that is empty, and fills.
    pub fn fresh_level(&mut self, now: Instant) {
        self.level = Motion::at(0.0);
        self.fills = (!k::still()).then(|| now + FILLS_AFTER);
    }

    /// One frame further; what of a page moved. `full`: how far the shape on it is black. Violet's rings live on beside this
    /// (`Pen::lively`), as long as the page they are on stands on the glass (`stands`; `first`: it is the one with her large ring): on a page
    /// that is on its way, or under another one, they are part of its picture, and go on from there.
    pub fn step(&mut self, f: &Facts, full: Option<f32>, (stands, first): (bool, bool), now: Instant) -> Moves {
        let dt = self.at.map_or(1.0 / 60.0, |at| now.saturating_duration_since(at).as_secs_f32());
        self.at = Some(now);
        if stands {
            self.t += f64::from(dt.min(1.0));
            if first {
                self.ring.step(dt);
            }
        }
        // (after a rest nothing jumps)
        let dt = dt.min(0.05);
        let moving = |all: &[Say]| all.iter().any(|s| s.moving(now));
        let mut m = Moves { does: moving(&self.does), says: self.says.values().any(|s| s.moving(now)), ..Moves::default() };
        self.fills = self.fills.filter(|at| full.is_some() && now < *at);
        if let Some(full) = full.filter(|to| self.fills.is_none() && self.level.target != *to) {
            if k::still() { self.level.set(full) } else { self.level.aim(full) }
            m.level = true;
        }
        m.level |= step(&mut self.level, dt, &FILLS, 0.1);
        let share = if let Does::Makes(b) = &f.does { f32::from(b.share.unwrap_or(8)) / 100.0 } else { 0.0 };
        if share == 0.0 {
            self.makes = Growing::at(0.0);
        }
        m.makes = self.makes.step(share, dt);
        let near = if f.mac.paired { 1.0 } else { crate::drops::reaching(self.t as f32) };
        self.near += (near - self.near) * (1.0 - (-dt * 5.0).exp());
        m
    }
    /// Something began with the last frame that was drawn, or is under way.
    pub fn wants(&self, now: Instant) -> bool {
        self.fills.is_some() || self.level.moving() || self.says.values().chain(&self.does).any(|s| s.moving(now))
    }

    /// Another page is seen: what is said on it is so from the start, and does not come out of what the last one said there.
    pub fn anew(&mut self) {
        self.says.clear();
    }

    /// What stands under `name` says `text` now.
    fn say(&mut self, name: &str, text: &str, now: Instant) -> &Say {
        if !self.says.contains_key(name) {
            self.says.insert(name.into(), Say::default());
        }
        let say = self.says.get_mut(name).expect("it was put there");
        say.set(text, now);
        say
    }
}

/// A name while it is typed, in the row it belongs to.
pub struct Typed<'a> {
    pub hit: &'a Hit,
    pub text: &'a str,
}

/// What a page is drawn with.
pub struct Pen<'a> {
    pub f: &'a Typography,
    pub touch: &'a Touch<Hit>,
    pub life: &'a RefCell<Life>,
    pub look: &'a Look,
    /// Seconds since the page came up: its signs move from then on.
    pub at: f64,
    pub now: Instant,
    pub typed: Option<Typed<'a>>,
    /// A row of the page closes: what stands under this height is still so far down.
    pub gap: (f32, f32),
}

/// What a key at this place may take up on the glass.
fn p_room([x, y, w, h]: [f32; 4]) -> Rect {
    st::rect(x - 4.0, y - 4.0, w + 8.0, h + 8.0)
}

/// Whether a page is black whatever the phone's look is: it is about Violet.
pub fn black(scr: &Scr) -> bool {
    *scr == Scr::Mac
}

/// Where what scrolls on a page goes softly out of sight: under the way back, or on the first page under the line with the time; and behind the key at the foot.
pub fn edges(scr: &Scr, page: &Page, off: f32, t: &Tones) -> edges::Page {
    let off = fp::snap(off);
    if let Some(shop) = &page.shop {
        return shop.page.edges(off);
    }
    let all = edges::Page::new().on(t.page).head(if *scr == Scr::First { edges::TIME } else { HEAD }, off);
    if page.foot.is_some() { all.foot(KEY[1], page.max() - off) } else { all }
}

/// A page that goes on under the keys, for a name is written at its head: it is gone where they begin, or half a line of words would stand there.
pub fn ends(cv: &mut Canvas, t: &Tones, top: f32) {
    let (from, to) = (fp::px(top - FADES), fp::px(top));
    for row in from..to {
        cv.blend_span_weight(row, 0, violet::W as i32, t.page, (((row - from) as f32 + 0.5) / (to - from) as f32 * 256.0) as u32);
    }
}

impl Pen<'_> {
    fn pressed(&self, put: &Put) -> Pressed {
        put.hit.as_ref().map_or(Pressed::default(), |h| self.touch.of(h))
    }
    /// Where a part of the page is on the glass, scrolled by `off`.
    fn on_glass(&self, put: &Put, off: f32) -> [f32; 4] {
        let [x, y, w, h] = put.at;
        [x, y - off + if y >= self.gap.0 { self.gap.1 } else { 0.0 }, w, h]
    }

    /// A page of the App Store's kind, all of it, with its round keys; `id`: whose, for the pictures on it.
    pub fn shop(&self, cv: &mut Canvas, t: &Tones, shop: &Shop, id: &str, off: f32) {
        let was = cv.in_the_dark(t.dark());
        self.shops(shop, id, |pen| pen.page(cv, &shop.page, off, Act::Back, (&[], 0.0)));
        cv.in_the_dark(was);
        if let Some(name) = self.typed.as_ref().filter(|q| matches!(q.hit, Hit::Name(_))) {
            // (it is typed where it stands, in the middle: as wide as it is)
            let (f, y, wide) = (self.f, pages::NAME_Y - off, 220.0);
            if name.text.is_empty() {
                select::hint(cv, f, title(), "Name", fp::snap(180.0 - f.width(title(), "Name") / 2.0), y, wide, t.quiet);
            }
            let w = f.width(title(), name.text).min(wide);
            select::words(cv, f, title(), name.text, fp::snap(180.0 - w / 2.0), y, w + 3.0, t.ink);
        }
    }
    /// The pen of the App Store's pages, as this one holds it.
    fn shops<R>(&self, shop: &Shop, id: &str, does: impl FnOnce(&shop::Pen<Act, ()>) -> R) -> R {
        let of = |act: Act| shop.does(act).map_or(Pressed::default(), |hit| self.touch.of(hit));
        // (the sign on a phone is there from the start and rests: only Violet's ring lives)
        let t = p::RESTS + self.life.borrow().t;
        let pen = shop::Pen { f: self.f, pics: self.look.all(id), t, still: k::still(), lit: 0.0, tone: &|act| of(act).tone, pressed: &of, star: None, ask: "", face: &|_, _, _, _| {}, own: &|_, _: &(), _, _, _| {}, moves: &|_| false };
        does(&pen)
    }

    /// What stands on a page scrolled by `off`.
    pub fn page(&self, cv: &mut Canvas, t: &Tones, page: &Page, off: f32) {
        let clip = cv.clip();
        // (whole device pixels, or the words would swim over their boxes)
        let off = fp::snap(off);
        // (its name, between the round keys in its corners)
        let y = pages::NAME_Y - off;
        p::mid(cv, self.f, title(), &self.f.fit(title(), &page.name, 220.0), 180.0, y, t.ink);
        if !page.line.is_empty() {
            p::mid(cv, self.f, body(), &self.f.fit(body(), &page.line, 220.0), 180.0, y + 22.0, t.quiet);
        }
        for put in &page.put {
            let [x, y, w, h] = self.on_glass(put, off);
            if !clip.intersect(st::rect(x - 8.0, y - 20.0, w + 16.0, h + 28.0)).is_empty() {
                self.put(cv, t, put, [x, y, w, h]);
            }
        }
    }

    fn put(&self, cv: &mut Canvas, t: &Tones, put: &Put, at: [f32; 4]) {
        let (f, [x, y, w, h], pressed) = (self.f, at, self.pressed(put));
        let mid = x + w / 2.0;
        match &put.el {
            El::Violet => {
                let life = self.life.borrow();
                life.ring.draw(cv, mid, y + RING_Y, RING + 2.0 * pressed.over(RING, RING), t.ink);
                let (from, to) = ((y + SAYS_Y - FADES) * SCALE, (y + SAYS_Y) * SCALE);
                let (left, right) = (((mid - RING) * SCALE) as i32, ((mid + RING) * SCALE) as i32);
                for row in from as i32..((y + h) * SCALE) as i32 {
                    let k = ((row as f32 + 0.5 - from) / (to - from)).min(1.0);
                    cv.blend_span_weight(row, left, right, t.page, (k * 256.0) as u32);
                }
                life.does[0].draw(cv, f, title(), From::Middle, mid, y + SAYS_Y, w - 40.0, t.ink, self.now);
                life.does[1].draw(cv, f, body(), From::Middle, mid, y + SAYS_Y + 24.0, w - 40.0, t.quiet, self.now);
            }
            El::Figure(figure, word) => {
                p::mid(cv, f, thin(26.0, 30.0), figure, mid, y + 4.0, t.ink);
                p::mid(cv, f, body(), word, mid, y + 34.0, t.quiet);
            }
            El::Label(name) => words(cv, f, name, x + IN, y, 220.0, t.quiet),
            El::Big(figure) => p::mid(cv, f, thin(64.0, 64.0), figure, mid, y, t.ink),
            El::Say(line) => p::mid(cv, f, body(), line, mid, y, t.quiet),
            El::Row { mark, name, value, middle } => {
                // (a row only gets darker)
                st::soft(cv, x, y, w, h, ROW_CORNER, k::between(t.tile, t.key, pressed.tone));
                let top = y + (h - 20.0) / 2.0;
                if *middle {
                    return p::mid(cv, f, body(), name, mid, top, t.ink);
                }
                let (sx, sy) = (x + IN, y + (h - SIGN) / 2.0);
                let left = x + IN
                    + match mark {
                        Mark::None => 0.0,
                        Mark::Sign(name) => {
                            sign(cv, t, name, sx, sy, self.at);
                            SIGN + BESIDE
                        }
                        Mark::Ring => {
                            ring::draw(cv, sx + SIGN / 2.0, sy + SIGN / 2.0, SIGN, Mode::Idle, 0.0, t.mark);
                            SIGN + BESIDE
                        }
                        Mark::Made => {
                            made::small(cv, (sx + SIGN / 2.0, sy + SIGN / 2.0), SIGN, made::What::App, self.life.borrow().makes.is(), self.at, t.mark);
                            SIGN + BESIDE
                        }
                    };
                let right = x + w - IN;
                let typed = self.typed.as_ref().filter(|q| Some(q.hit) == put.hit.as_ref());
                // (what the name leaves is the value's, and never less than a third of the row)
                let room = right - left;
                let most = (room - f.width(body(), name) - 14.0).max(room / 3.0);
                let end = most.min(f.width(body(), typed.map_or(value, |q| q.text)));
                words(cv, f, name, left, top, if end > 0.0 { room - end - 14.0 } else { room }, t.ink);
                match typed {
                    Some(typed) => self.typed(cv, t, typed, right, top, most),
                    // (two apps may have one name, and another figure on another page; none of them changes while it is seen)
                    None if matches!(put.hit, Some(Hit::Open(Scr::App(_)) | Hit::Changes(_) | Hit::Start(_))) => k::ends(cv, f, body(), &f.fit(body(), value, most), right, top, t.soft),
                    None => self.life.borrow_mut().say(name, value, self.now).draw(cv, f, body(), From::Right, right, top, most, t.soft, self.now),
                }
            }
            El::Pair => {
                let life = self.life.borrow();
                // (the two stand 18 more to the left than they are drawn, so that they are in the middle)
                crate::drops::draw(cv, x - 26.0, y - 26.0, 1.0, life.near, life.t as f32, t.full);
            }
            El::Level { .. } => self.level(cv, t, [x, y, w - CAP, h]),
            El::Head(name, line) => {
                p::mid(cv, f, thin(26.0, 30.0), &f.fit(thin(26.0, 30.0), name, w - 40.0), mid, y, t.ink);
                p::mid(cv, f, body(), line, mid, y + h - 20.0, t.quiet);
            }
            El::Nothing(name, text) => {
                p::mid(cv, f, title(), name, mid, y, t.ink);
                for (n, l) in p::balanced(f, text, 260.0).iter().enumerate() {
                    p::mid(cv, f, body(), l, mid, y + 26.0 + 20.0 * n as f32, t.quiet);
                }
            }
        }
    }

    /// The one key of a page, at the foot of the glass, over what scrolls.
    pub fn foot(&self, cv: &mut Canvas, t: &Tones, foot: &Foot) {
        let ([x, y, w, _], life) = (KEY, self.life.borrow());
        let look = p::Look { rest: t.full, down: t.full_down, ink: t.on };
        p::key_ground(cv, [x, y, w], st::FOOT_CORNER, look, self.touch.of(&foot.hit));
        p::key_words(cv, self.f, [x, y, w], &self.says(foot), look.ink, life.t, p::There::WHOLE);
    }
    fn says(&self, foot: &Foot) -> p::Says {
        match foot {
            Foot { hers: true, word, .. } => p::Says::violet(*word),
            Foot { icon: "", word, .. } => p::Says::word(*word),
            Foot { icon, word, .. } => p::Says::icon(*word, icon),
        }
    }
    /// Where her ring is in that key.
    fn foot_ring(&self, foot: &Foot) -> Rect {
        let (cx, cy, side) = p::ring_at(self.f, [KEY[0], KEY[1], KEY[2]], foot.word);
        st::rect(cx - side / 2.0, cy - side / 2.0, side, side)
    }

    /// The battery, one solid shape, black from its left as far as it is full; that ends upright, with corners of its own.
    fn level(&self, cv: &mut Canvas, t: &Tones, [x, y, w, h]: [f32; 4]) {
        let (r, clip) = (st::rect(x, y, w, h), cv.clip());
        let round = END * SCALE;
        let end = r.x0 as f32 + self.life.borrow().level.value.clamp(0.0, w) * SCALE;
        // (the columns its corners are in, and the rows between them)
        let (from, to) = ((end - round).floor() as i32, end.floor() as i32);
        let (top, foot) = (r.y0 + round as i32, r.y1 - round as i32);
        for (part, fill) in [
            (Rect::new(r.x0, r.y0, from, r.y1), t.full),
            (Rect::new(from, top, to, foot), t.full),
            (Rect::new(to, top, to + 1, foot), k::between(t.tile, t.full, end - to as f32)),
            (Rect::new(to + 1, r.y0, r.x1, r.y1), t.tile),
        ] {
            cv.set_clip(clip.intersect(part));
            st::soft(cv, x, y, w, h, SOLID, fill);
        }
        cv.set_clip(clip);
        let cut = Cut::new(r, SOLID * SCALE, CURVE);
        for (rows, mid) in [(r.y0..top, top), (foot..r.y1, foot)] {
            for (py, px) in rows.flat_map(|py| (from..=to).map(move |px| (py, px))) {
                let (dx, dy) = ((px as f32 + 0.5 - end + round).max(0.0), (py - mid) as f32 + 0.5);
                cv.blend8(px, py, k::between(t.tile, t.full, round + 0.5 - dx.hypot(dy)), cut.at(px, py));
            }
        }
        let [w, high] = CAP_IS;
        cv.round_rect(st::rect(x + pages::LEVEL[0] - w, y + (h - high) / 2.0, w, high), w / 2.0 * SCALE, t.tile);
    }

    /// The name as it is typed: where one writes in it stays in sight. (Its caret, and what is taken of it: `violet::select`, main.rs `page`.)
    fn typed(&self, cv: &mut Canvas, t: &Tones, typed: &Typed, right: f32, top: f32, most: f32) {
        let (f, text) = (self.f, typed.text);
        select::words(cv, f, body(), text, fp::snap(right - f.width(body(), text).min(most)), top, most + 3.0, t.ink);
    }

    /// Where on the glass something moves in this frame: what goes down under a finger or swings back (`keys`), and what `moves` says. (`soft`: an edge
    /// spreads what moves under it.)
    pub fn rooms(&self, page: &Page, off: f32, soft: &edges::Page, moves: &Moves, keys: &[Hit]) -> Vec<Rect> {
        let glass = st::rect(0.0, 0.0, 360.0, 800.0);
        if let Some(shop) = &page.shop {
            // (a picture that fades in is on its phone)
            let phone = shop.does(Act::Look).filter(|_| moves.looks);
            return keys.iter().chain(phone).filter_map(|hit| shop.room(self.f, hit, off)).map(|r| r.intersect(glass)).filter(|r| !r.is_empty()).collect();
        }
        let life = self.life.borrow();
        let moved = |put: &Put| {
            put.hit.as_ref().is_some_and(|h| keys.contains(h))
                || match &put.el {
                    El::Violet => moves.does,
                    El::Level { .. } => moves.level,
                    El::Row { mark: Mark::Made, .. } if moves.makes => true,
                    El::Row { name, .. } => moves.says && life.says.get(name).is_some_and(|s| s.moving(self.now)),
                    _ => false,
                }
        };
        let room = |put: &Put| {
            let [x, y, w, h] = self.on_glass(put, off);
            st::rect(x - 12.0, y - 12.0, w + 24.0, h + 24.0).intersect(glass)
        };
        let mut all: Vec<Rect> = page.put.iter().filter(|q| moved(q)).map(room).filter(|r| !r.is_empty()).map(|r| soft.reach(r)).collect();
        if page.foot.as_ref().is_some_and(|k| keys.contains(&k.hit)) {
            all.push(p_room(KEY));
        }
        all
    }
    /// Where something moves by itself, and how often it is drawn: Violet's ring, the one that closes, the phone and its Mac thirty times a
    /// second, the marker's signs ten times, as long as they move.
    pub fn lively(&self, page: &Page, id: &str, off: f32, soft: &edges::Page) -> (Vec<Rect>, Duration) {
        if let Some(shop) = &page.shop {
            // (her ring in the key that has her change it, as long as that is in sight; else only the sign on the phone)
            let ring = shop.does(Act::Mod).and_then(|hit| shop.place(self.f, hit, off)).is_some_and(|(at, _)| at[1] < 800.0);
            return (self.shops(shop, id, |pen| pen.lively(&shop.page, off)), Duration::from_millis(if ring { 33 } else { 100 }));
        }
        let (mut rings, mut signs) = (Vec::new(), Vec::new());
        let glass = st::rect(0.0, 0.0, 360.0, 800.0);
        let (calm, moves) = (k::still(), !k::still() && self.at < p::RESTS);
        let about = |cx: f32, cy: f32, r: f32| st::rect(cx - r, cy - r, 2.0 * r, 2.0 * r).intersect(glass);
        for put in &page.put {
            let [x, y, w, h] = self.on_glass(put, off);
            let mid = y + h / 2.0;
            match &put.el {
                El::Violet if self.life.borrow().ring.lively() => rings.push(about(x + w / 2.0, y + RING_Y, STREAMS * RING)),
                El::Row { mark: Mark::Made, .. } if made::moving() => rings.push(about(x + IN + SIGN / 2.0, mid, 22.0)),
                El::Pair if !calm => rings.push(st::rect(x + 6.0, y, w - 12.0, h - 16.0).intersect(glass)),
                El::Row { mark: Mark::Sign(_), .. } if moves => signs.push(about(x + IN + SIGN / 2.0, mid, 18.0)),
                _ => {}
            }
        }
        for all in [&mut rings, &mut signs] {
            all.retain(|r| !r.is_empty());
            all.iter_mut().for_each(|r| *r = soft.reach(*r));
        }
        if let Some(foot) = page.foot.as_ref().filter(|k| k.hers && !calm) {
            rings.push(self.foot_ring(foot));
        }
        let often = if rings.is_empty() { 100 } else { 33 };
        rings.append(&mut signs);
        (rings, Duration::from_millis(often))
    }
}
