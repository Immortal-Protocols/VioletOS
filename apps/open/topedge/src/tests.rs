//! The edge with a phone made up around it: news and fingers in, frames and commands out.
use super::*;
use edge::Stands;
use violet::top::{Say, Step, What, With};

mod canvas;
mod talk;

/// The middle of a bar's row, under the camera; and of the volume's slider.
const ROW: f32 = 66.0;
const SLIDE: f32 = 62.0;
/// What is pulled down: the middle of its search, of its five keys, of the light and the volume, and of the first of what lies there.
const FIND: f32 = 68.0;
const KEYS: f32 = 138.0;
const LIGHT: f32 = 210.5;
const VOLUME: f32 = 255.5;
const FIRST_TILE: f32 = 333.0;

/// Studio, as the phone wears it. (One lock for all: the look is one of the process.)
fn worn() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let lock = ONE.lock().unwrap_or_else(|e| e.into_inner());
    fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", "rough")]));
    lock
}

/// The control center in its three forms: whether it is the slim one, and whether its edge is the wave (neither: the hill).
const FORMS: [(bool, bool); 3] = [(false, false), (true, false), (false, true)];

struct Phone {
    e: Edge,
    p: Pictures,
    f: std::rc::Rc<Typography>,
    t: f64,
    beat: f64,
    out: Vec<Color>,
    said: String,
    did: Vec<String>,
    frames: usize,
    /// The glass as it is put together, for whoever asks (`on_glass`).
    whole: Option<whole::Whole>,
    /// Where a finger is.
    finger: Option<(f32, f32)>,
}
impl Phone {
    fn new() -> Self {
        let f = std::rc::Rc::new(Typography::load());
        let mut e = Edge::new(f.clone());
        let mut facts = phone::Facts { known: true, battery: 64, bright: 72, volume: (7, 15), time: "14:02".into(), day: "Thursday 24 December".into(), wifi: "Home".into(), wifi_saved: true, bluetooth: true, ..Default::default() };
        facts.full_line = "Full around 16:40".into();
        e.told(facts);
        let mut p = Phone { e, p: Pictures::new(), f, t: 0.0, beat: 0.0, out: vec![0; 720 * 1600], said: String::new(), did: Vec::new(), frames: 0, whole: None, finger: None };
        p.run(0.6);
        p
    }
    /// A frame of 1/60 s.
    fn frame(&mut self) {
        let dt = 1.0 / 60.0;
        self.t += dt;
        self.e.step(self.t, dt as f32);
        self.did.append(&mut self.e.out);
        self.e.ask_ground = false;
        let beaten = self.t - self.beat >= 0.031;
        if beaten {
            self.beat = self.t;
        }
        if let Some((r, at)) = self.p.frame(&mut self.e, &self.f, self.t, beaten) {
            self.p.paint(&self.e, &mut self.out, r);
            if let Some(whole) = &mut self.whole {
                whole.show(r, &at, |out, r| self.p.paint(&self.e, out, r));
            }
            // (between what is at the top and what is at the foot there is nothing: what was there has been taken away. Three rows of her were left there once, too pale to be noticed)
            let [head, foot] = self.p.spans[0];
            assert!(head >= foot || self.out[head as usize * 720..foot as usize * 720].iter().all(|c| *c == 0), "something was left between {head} and {foot}");
            self.said = format!("top at {}", at.map(|n| n.to_string()).join(" "));
            self.frames += 1;
        }
    }
    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0).round() as usize {
            self.frame();
        }
    }
    /// From now on every picture is put together as it is on the phone, over this page.
    fn on_glass(&mut self, page: &[Color]) {
        self.whole = Some(whole::Whole::new(page));
        self.p.anew();
        self.frame();
    }
    /// What the loop does while nothing moves (main.rs): what a pull would bring is drawn, and its pictures out of focus.
    fn idles(&mut self) {
        (0..80).for_each(|_| self.idles_a_little());
    }
    /// One piece of what is drawn ahead.
    fn idles_a_little(&mut self) {
        if self.e.may_be_laid_out() && self.p.owes(&self.e) {
            self.p.ahead(&mut self.e, &self.f, self.t);
        } else if self.e.open && self.p.owes_calm(&self.e) {
            self.p.calm(&self.e, PIECE as usize);
        }
    }
    /// Nothing moves for so long, and no step is taken.
    fn rests(&mut self, seconds: f64) {
        self.run(1.0);
        assert!(!self.e.busy(), "it is at rest");
        self.t += seconds;
    }
    fn news(&mut self, line: &str) {
        self.e.wakes(self.t);
        self.e.news(line);
    }
    fn say(&mut self, key: &str, s: Say) {
        self.news(&format!("say {key} {}", s.wire()));
    }
    fn event(&mut self, kind: u16, x: f32, y: f32, value: i32) {
        self.finger = (kind != TOUCH_UP).then_some((x, y));
        self.e.wakes(self.t);
        let t_us = fp::back::touch_time(self.e.begun + std::time::Duration::from_secs_f64(self.t));
        self.e.touch(&Event { t_us, kind, code: 0, x: (x * 2.0) as i32, y: (y * 2.0) as i32, value }, &self.f);
    }
    fn tap(&mut self, x: f32, y: f32) {
        self.event(TOUCH_DOWN, x, y, 0);
        self.run(0.05);
        self.event(TOUCH_UP, x, y, 0);
        self.run(0.02);
    }
    fn drag(&mut self, from: (f32, f32), to: (f32, f32), seconds: f64, band: bool) {
        self.event(TOUCH_DOWN, from.0, from.1, i32::from(band));
        let n = (seconds * 60.0).round().max(1.0) as usize;
        for i in 1..=n {
            let a = i as f32 / n as f32;
            self.frame();
            self.event(TOUCH_MOVE, from.0 + (to.0 - from.0) * a, from.1 + (to.1 - from.1) * a, 0);
        }
    }
    fn lift(&mut self, x: f32, y: f32) {
        self.event(TOUCH_UP, x, y, 0);
        self.run(0.02);
    }
    fn key(&self) -> String {
        self.e.card.as_ref().map_or(String::new(), |c| c.key.clone())
    }
    fn did(&mut self) -> String {
        std::mem::take(&mut self.did).join("; ")
    }

    /// The page behind as the runtime lays it (fog.rs): as far out of focus as the edge says, with as much milk in it. (Each dot runs so far, three times one after the other.)
    fn behind(&self, page: &[Color]) -> Vec<Color> {
        let n = |k: usize| self.said.split(' ').nth(2 + k).and_then(|w| w.parse::<i32>().ok()).unwrap_or(0);
        let (r, milk) = (n(9) * 18 / 1024, n(10) as f32 / 256.0);
        if r == 0 {
            return page.to_vec();
        }
        let mut behind: Vec<[f32; 3]> = page.iter().map(|c| [16, 8, 0].map(|k| (c >> k & 255) as f32)).collect();
        for (step, along, across) in [(1, 720, 1600), (720, 1600, 720)].into_iter().cycle().take(6) {
            for line in 0..across {
                let at = |i: usize| i * step + line * if step == 1 { 720 } else { 1 };
                let old: Vec<[f32; 3]> = (0..along).map(|i| behind[at(i)]).collect();
                for k in 0..3 {
                    let last = along as i32 - 1;
                    let mut sum: f32 = (-r..=r).map(|i| old[i.clamp(0, last) as usize][k]).sum();
                    for i in 0..along as i32 {
                        behind[at(i as usize)][k] = sum / (2 * r + 1) as f32;
                        sum += old[(i + r + 1).min(last) as usize][k] - old[(i - r).max(0) as usize][k];
                    }
                }
            }
        }
        behind.iter().map(|c| c.iter().fold(0xff, |all, v| all << 8 | (v + (255.0 - v) * milk).round() as u32)).collect()
    }

    /// A pixel of the screen as it is seen: the frame over a page.
    fn over(s: Color, d: Color, keep: u32) -> [u8; 3] {
        let a = 255 - (s >> 24);
        [16, 8, 0].map(|k| ((s >> k & 255) + ((d >> k & 255) * keep / 256) * a / 255).min(255) as u8)
    }
    fn keeps(&self) -> u32 {
        self.said.split(' ').nth(3).and_then(|w| w.parse().ok()).unwrap_or(256)
    }
    /// How far out of focus the page is, of 1024.
    fn soft(&self) -> i32 {
        self.said.split(' ').nth(11).and_then(|w| w.parse().ok()).unwrap_or(0)
    }
    /// All of it, `out/NAME.raw` (720 x 1600, BGRA).
    fn see(&self, dir: &str, name: &str, page: &[Color]) {
        let keep = self.keeps();
        let px: Vec<u8> = self.out.iter().zip(page).flat_map(|(&s, &d)| {
            let [r, g, b] = Self::over(s, d, keep);
            [b, g, r, 255]
        }).collect();
        std::fs::write(format!("{dir}/{name}.raw"), px).unwrap();
    }
    /// The page, with the phone's own line on it as far as the edge says that it is there.
    fn aside(&self, page: &[Color]) -> Vec<Color> {
        let band = self.said.split(' ').nth(4).and_then(|b| b.parse().ok()).unwrap_or(0);
        let (mut out, ground) = (page.to_vec(), page[80 * 720 + 2]);
        out.chunks_mut(720).enumerate().for_each(|(y, row)| whole::steps_aside(row, y, band, ground));
        out
    }
    /// A part of it, `DIR/NAME.ppm`.
    fn part(&self, dir: &str, name: &str, page: &[Color], r: Rect) {
        let page = self.aside(page);
        let mut out = format!("P6 {} {} 255\n", r.width(), r.height()).into_bytes();
        for y in r.y0..r.y1 {
            let row = (y * 720 + r.x0) as usize..(y * 720 + r.x1) as usize;
            out.extend(self.out[row.clone()].iter().zip(&page[row]).flat_map(|(&s, &d)| Self::over(s, d, self.keeps())));
        }
        std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
    }
}

/// One whose owner has the volume in a card at the camera, from the OS Store.
fn in_card() -> Phone {
    let mut p = Phone::new();
    p.e.loud_card = true;
    p
}
fn everything(p: &mut Phone) {
    p.say("agent-build", Say::note("Bigger drops", "Building").share(62, "Building").sign("made"));
    p.run(7.0);
    p.e.news("note /apps/bitchat behind Bitchat\tMara: Are you still coming tonight?");
    p.e.news("say music /apps/music 1 Tin roof\tSide A");
    p.run(8.0);
}

/// A word that comes out of the camera has every picture for itself. ("Copied" stood still for its 18th to its 20th picture on the owner's phone, 27 December: a quarter of a second after anything was said all that a pull brings
/// was drawn anew, and three times out of focus, each in one picture, though nothing in it was another.)
#[test]
fn a_word_that_comes_out_has_its_pictures_for_itself() {
    let _look = worn();
    let copied = Say::word("Copied", With::Check).stays(2);
    let hers = Say::word("Listening", With::Voice).opens("/apps/agent");
    for (key, s, lies) in [("copied", copied, false), ("agent", hers, true), ("ask", Say::ask("Install Tide Table?", "", "Not now", "Install"), true)] {
        let mut p = Phone::new();
        p.idles();
        p.rests(1.0);
        assert!(!p.p.owes(&p.e));
        p.say(key, s);
        assert_eq!(p.p.owes(&p.e), lies, "{key}: drawn anew only if it lies in it");
        let mut was = p.out.clone();
        let mut still = None;
        for i in 0..160 {
            p.frame();
            // (its edge goes on by less than a third of a pixel; and the light in her word, her ring and the bars go on)
            let other = (0..720 * 600).filter(|&i| (p.out[i] >> 24).abs_diff(was[i] >> 24) > 80 || key != "agent" && (p.out[i] & 255).abs_diff(was[i] & 255) > 32).count();
            assert!(other < 60 || !p.e.may_be_laid_out(), "{key}, picture {i}: {other} pixels are another, and it is drawn meanwhile");
            if p.e.may_be_laid_out() {
                still.get_or_insert(i);
            }
            was.copy_from_slice(&p.out);
        }
        // (as she begins to listen the page goes out of focus and back: that is dear enough)
        assert!(still.is_some_and(|i| i < if key == "agent" { 130 } else { 60 }), "{key}: and then there is time for it, {still:?}");
    }
}

/// What is made of it a piece at a time is what it is all at once: out of focus, too.
#[test]
fn a_piece_at_a_time_is_the_same_picture() {
    let mut src = Canvas::new(720, CALM_ROWS);
    let mut n = 7u32;
    src.px.iter_mut().for_each(|p| {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *p = 0xff00_0000 | n >> 8;
    });
    let mut half = draw::Half::new(CALM_ROWS);
    for (rows, radius) in [(CALM_ROWS, CALM[2]), (1012, CALM[1]), (532, CALM[0])] {
        let (mut whole, mut parts) = (Canvas::new(720, CALM_ROWS), Canvas::new(720, CALM_ROWS));
        draw::soften(&src, &mut whole, &mut half, rows, radius);
        for from in (0..rows).step_by(PIECE as usize) {
            draw::soften_some(&src, &mut parts, &mut half, rows, from..(from + PIECE as usize).min(rows), radius);
        }
        assert!(whole.px[..] == parts.px[..], "{rows} rows, {radius}");
        assert!(whole.px[..720 * rows] == softened(&src, rows, radius)[..720 * rows], "{rows} rows, {radius}: as each pixel by itself says");
    }
}
/// `draw::soften` as it is meant: half its size, the mean of a box along and down, twice, and back to its size.
fn softened(src: &Canvas, rows: usize, radius: f32) -> Vec<Color> {
    let (w, h, r) = (360i32, rows as i32 / 2, ((radius / 2.0).round() as i32).clamp(1, 16));
    let ch = |p: u32| [16, 8, 0].map(|k| p >> k & 255);
    let mean = |ps: &[u32]| (0..3).fold(0, |all, k| all << 8 | ps.iter().map(|p| ch(*p)[k]).sum::<u32>() / ps.len() as u32);
    let px = |x: i32, y: i32| src.px[(y * 720 + x) as usize];
    let mut a: Vec<u32> = (0..w * h).map(|i| (2 * (i % w), 2 * (i / w))).map(|(x, y)| mean(&[px(x, y), px(x + 1, y), px(x, y + 1), px(x + 1, y + 1)])).collect();
    for step in 0..4 {
        let b = a;
        let at = |x: i32, y: i32| b[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
        a = (0..w * h).map(|i| (i % w, i / w)).map(|(x, y)| mean(&(-r..=r).map(|d| if step % 2 == 0 { at(x + d, y) } else { at(x, y + d) }).collect::<Vec<_>>())).collect();
    }
    let at = |x: i32, y: i32| a[(y.min(h - 1) * w + x.min(w - 1)) as usize];
    let mut out = vec![0; 720 * CALM_ROWS];
    for (i, d) in out[..(720 * 2 * h) as usize].iter_mut().enumerate() {
        let (x, y) = (i as i32 % 720, i as i32 / 720);
        let (x0, x1, y0, y1) = ((x.max(1) - 1) / 2, (x + 1) / 2, (y.max(1) - 1) / 2, (y + 1) / 2);
        *d = 0xff00_0000 | mean(&[at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1)]);
    }
    out
}

/// All of it is drawn while nothing moves, or the first frame of every pull would come late (16 ms on the Moto G Play); and the pull
/// that finds it drawn is the same, pixel by pixel, as one that does not.
#[test]
fn a_pull_finds_it_drawn_and_looks_no_different() {
    let _worn = worn();
    for blurs in [false, true] {
        pull_finds_it_drawn(blurs);
    }
}
/// `blurs`: the page behind it goes out of focus (`fp.behind`), and what stands in it comes from there: three pictures more of it.
fn pull_finds_it_drawn(blurs: bool) {
    let (mut a, mut b) = (Phone::new(), Phone::new());
    for p in [&mut a, &mut b] {
        p.e.see.blurs = blurs;
        everything(p);
        p.rests(3.0);
    }
    assert!(a.p.owes(&a.e), "something has come since it was drawn");
    let (f, t) = (a.f.clone(), a.t);
    // (all of it, and then three times out of focus, each a piece at a time: all at once each took as long as a frame)
    let mut pieces = 0;
    while a.p.owes(&a.e) {
        a.p.ahead(&mut a.e, &f, t);
        pieces += 1;
        assert!(pieces < 100, "it is never drawn");
    }
    assert!(if blurs { 12..30 } else { 4..12 }.contains(&pieces) && a.e.may_be_laid_out(), "drawn in {pieces} pieces, and nothing of it is seen");
    // (what is thrown away while it lies ready would be seen: the page's black is not drawn again)
    for p in [&mut a, &mut b] {
        p.event(TOUCH_DOWN, 190.0, 3.0, 1);
    }
    for k in 1..=60 {
        for p in [&mut a, &mut b] {
            if k <= 12 {
                p.event(TOUCH_MOVE, 190.0, 3.0 + k as f32 * 24.0, 0);
            } else if k == 13 {
                p.event(TOUCH_UP, 190.0, 291.0, 0);
            }
            p.frame();
        }
        // (out of focus, under the edge, a sign that beats looks as it did when it was drawn: in the one a little earlier than in the other)
        // (and where nothing lay ready its pictures out of focus are made with the first frames, one with each: until then what is there, which is next to nothing, is sharp)
        let hardly = a.e.stands() < 0.1;
        let beats = |p: Color, q: Color, y: usize| (y > 512 || hardly) && (0..4).all(|k| (p >> (8 * k) & 255).abs_diff(q >> (8 * k) & 255) <= 24);
        let other: Vec<usize> = (0..a.out.len()).filter(|&i| a.out[i] != b.out[i] && !beats(a.out[i], b.out[i], i / 720)).collect();
        let (x, y) = (|i: &usize| i % 720, |i: &usize| i / 720);
        assert!(other.is_empty(), "frame {k}: {} pixels, x {:?}..{:?}, y {:?}..{:?}", other.len(), other.iter().map(x).min(), other.iter().map(x).max(), other.iter().map(y).min(), other.iter().map(y).max());
    }
    assert!(a.e.open && b.e.open);
    // up again, and the network is gone: what lay ready is of no use any more
    for p in [&mut a, &mut b] {
        p.e.close();
        p.run(3.0);
        p.rests(2.0);
    }
    assert!(a.p.owes(&a.e), "it was changed while it was down");
    let t = a.t;
    (0..100).take_while(|_| a.p.owes(&a.e).then(|| a.p.ahead(&mut a.e, &f, t)).is_some()).count();
    assert!(!a.p.owes(&a.e));
    let gone = phone::Facts { wifi: String::new(), ..a.e.facts.clone() };
    for p in [&mut a, &mut b] {
        p.e.wakes(p.t);
        p.e.told(gone.clone());
    }
    assert!(a.p.owes(&a.e), "another network");
    for p in [&mut a, &mut b] {
        p.drag((190.0, 3.0), (190.0, 290.0), 0.2, true);
        p.lift(190.0, 290.0);
        p.run(0.8);
    }
    // (a letter's rim may be rounded the other way when it was cut out for another place first: a level of 255)
    let same = |p: Color, q: Color| (0..4).all(|k| (p >> (8 * k) & 255).abs_diff(q >> (8 * k) & 255) <= 1);
    let other: Vec<usize> = (0..a.out.len()).filter(|&i| !same(a.out[i], b.out[i])).map(|i| i / 720).collect();
    assert!(other.is_empty(), "and all of it is as it is now, but for rows {:?} to {:?}", other.first(), other.last());
}

/// What one tries shows itself: the page does once what it will do when she looks (`fp.behind`), and she still does it when she comes; nothing else that is tried has it.
#[test]
fn a_shade_that_is_tried_is_seen_once() {
    let _look = worn();
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.say("try", Say::tries("Slim", "words"));
    p.run(0.5);
    assert!(!p.e.see.alive());
    p.say("try", Say::tries("Out of focus", "motion"));
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.say("try", Say::tries("Out of focus", "motion"));
    let mut keeps = Vec::new();
    for _ in 0..180 {
        p.run(1.0 / 60.0);
        keeps.push(p.keeps());
    }
    assert!(keeps[0] == 256 && *keeps.iter().min().unwrap() < 235 && *keeps.last().unwrap() == 256 && !p.e.see.alive(), "{keeps:?}");
    p.say("agent", Say::word("Listening", With::Voice).opens("/apps/agent"));
    p.run(0.4);
    assert!(p.e.see.alive() && p.keeps() < 250 && p.soft() == 0, "{}", p.keeps());
}

/// The pictures the OS Store shows of what comes with the phone in two forms (tools/osstore_pictures.py): TOPEDGE_STORE=DIR takes Home from
/// DIR/rough.ppm (HOME_ICONS=DIR cargo test -p home home_with_each_icon_set) and writes hill, slim, wave, side, thumb, below, plainbutton, litbutton, called, stays, volside and volcard beside it.
#[test]
fn what_the_os_store_shows_of_it() {
    let Ok(dir) = std::env::var("TOPEDGE_STORE") else { return };
    let _look = worn();
    let home = std::fs::read(format!("{dir}/rough.ppm")).unwrap();
    let mut home: Vec<Color> = home[home.len() - 720 * 1600 * 3..].chunks_exact(3).map(|c| u32::from_be_bytes([255, c[0], c[1], c[2]])).collect();
    // (the phone's own line, with the time and the charge, is Display's: that tool lays it over the picture it belongs on)
    let ground = home[80 * 720 + 2];
    home[..76 * 720].fill(ground);
    let save = |name: &str, p: &Phone, page: &[Color]| {
        p.see(&dir, name, page);
        let raw = std::fs::read(format!("{dir}/{name}.raw")).unwrap();
        std::fs::remove_file(format!("{dir}/{name}.raw")).unwrap();
        let mut out = b"P6 720 1600 255\n".to_vec();
        out.extend(raw.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]));
        std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
    };
    // (and with the page behind it out of focus: `fp.behind` = focus)
    for (name, slim, wave) in [("hill", false, false), ("slim", true, false), ("wave", false, true), ("focus", false, false)] {
        let mut p = Phone::new();
        (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave, p.e.see.blurs) = (slim, wave, name == "focus");
        p.drag((180.0, 8.0), (184.0, 240.0), 0.5, true);
        p.lift(184.0, 240.0);
        p.run(1.6);
        save(name, &p, &p.behind(&home));
    }
    // the volume pulled past its end: a slider with weight gives there, a firm one stands (`fp.sliders`)
    for (name, sliders) in [("weight", "weight"), ("firm", "firm")] {
        fp::look::put_on("sliders", sliders);
        let mut p = Phone::new();
        p.drag((180.0, 8.0), (184.0, 240.0), 0.5, true);
        p.lift(184.0, 240.0);
        p.run(1.6);
        p.drag((180.0, VOLUME), (420.0, VOLUME), 0.5, false);
        p.run(0.4);
        save(name, &p, &p.behind(&home));
    }
    fp::look::put_on("sliders", "weight");
    let mut p = Phone::new();
    p.news("thumb");
    p.run(1.4);
    let behind = p.behind(&home);
    save("thumb", &p, &behind);
    // pulled up from below, a moment before she lets go of the glass
    let mut p = Phone::new();
    p.e.from_below = true;
    p.news("front /apps/home");
    p.news("foot 1");
    p.run(1.0);
    p.drag((180.0, 794.0), (180.0, 734.0), 0.6, false);
    p.run(0.6);
    let behind = p.behind(&home);
    save("below", &p, &behind);
    // she sits at the thumb, in each thing her button can be (`fp.button`): on a Home with four apps on it, where she is alone in the lower half, or in a list one would not tell one from another
    let mut few = home.clone();
    few[772 * 720..].fill(ground);
    for (name, lit) in [("plainbutton", "plain"), ("litbutton", "lit"), ("brimbutton", "brim"), ("turnbutton", "turn"), ("acrossbutton", "across"), ("daybutton", "day"), ("dropbutton", "drop"), ("barebutton", "bare"), ("tilebutton", "tile"), ("holebutton", "hole")] {
        let mut p = Phone::new();
        p.e.at_thumb = true;
        p.e.thumb.lights(crate::lit::of(lit), page_of(false));
        p.news("front /apps/home");
        p.news("foot 1");
        p.run(4.0);
        save(name, &p, &few);
    }
    // the volume beside its keys, as the phone has it, and in a card (`fp.volume` = card)
    for (name, card) in [("volside", false), ("volcard", true)] {
        let mut p = Phone::new();
        p.e.loud_card = card;
        p.news("volume 9 15 key");
        p.run(1.0);
        save(name, &p, &home);
    }
    // she listens, her ring before her word (`fp.herword`)
    fp::look::put_on("herword", "ring");
    {
        let mut p = Phone::new();
        p.news("front /apps/home");
        p.say("agent", Say::word("Listening", With::Voice).opens("/apps/agent"));
        p.run(2.6);
        save("ringfirst", &p, &p.behind(&home));
    }
    fp::look::put_on("herword", "word");
    // Violet from the side is Display's (droplet.rs): the same line, beside the key she comes out of, with her word at the top; and her drop there while she listens, or nothing
    let mut p = Phone::new();
    p.say("agent", Say::word("Listening", With::Voice).opens("/apps/agent"));
    p.run(1.4);
    // `deep`: how far in the black is at a row (points)
    let beside = |deep: &dyn Fn(f32) -> f32| {
        let mut page = home.clone();
        for y in 0..1600 {
            // (its edge between two dots)
            let from: f32 = 720.0 - 2.0 * deep((y as f32 + 0.5) / 2.0);
            for x in from.floor().max(0.0) as usize..720 {
                let dark = (x as f32 + 1.0 - from).clamp(0.0, 1.0);
                let d = &mut page[y * 720 + x];
                let ch = |k: u32| ((*d >> k & 255) as f32 * (1.0 - dark)).round() as u32;
                *d = 0xff00_0000 | ch(16) << 16 | ch(8) << 8 | ch(0);
            }
        }
        page
    };
    let line = cloth::belly::SIDE.line(&cloth::belly::Belly { tip: 132.0, off: -96.0, more: 9.0 });
    save("side", &p, &beside(&|y| line.at(y)));
    save("called", &p, &home);
    // (15 out of the edge, 46 of it straight, each shoulder an S of 43.5: `droplet::SIDE`, `EASE`)
    let drop = |y: f32| {
        let along = ((y - 297.5).abs() - 23.0) / 43.5;
        let (mut from, mut to) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let u = (from + to) / 2.0;
            let v = 1.0 - u;
            let x = 3.0 * v * v * u * 0.62 + 3.0 * v * u * u * 0.58 + u * u * u;
            if x < along { from = u } else { to = u }
        }
        let v = 1.0 - from;
        15.6 * (v * v * v + 3.0 * v * v * from)
    };
    let mut page = beside(&|y| if (y - 297.5).abs() < 23.0 + 43.5 { drop(y) } else { 0.0 });
    // (and her three dots, one after the other)
    let mut cv = Canvas::new(720, 1600);
    cv.px.copy_from_slice(&page);
    for (i, r) in [(-1.0f32, 1.2f32), (0.0, 1.7), (1.0, 1.0)] {
        cv.circle((360.0 - 7.6) * SCALE, (297.5 + 7.0 * i) * SCALE, r * SCALE, 0xffff_ffff);
    }
    page.copy_from_slice(&cv.px);
    save("stays", &p, &page);
}

/// Pictures of all of it for the eye: TOPEDGE_PREVIEW=DIR, with TOPEDGE_PAGE a picture (raw, 720 x 1600) to lay it over.
#[test]
fn preview() {
    let Ok(dir) = std::env::var("TOPEDGE_PREVIEW") else { return };
    let _look = worn();
    let page: Vec<Color> = match std::env::var("TOPEDGE_PAGE").ok().and_then(|p| std::fs::read(p).ok()) {
        Some(raw) => raw.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], 255])).collect(),
        None => vec![0xffff_ffff; 720 * 1600],
    };
    let shot = |name: &str, set: &dyn Fn(&mut Phone)| {
        let mut p = Phone::new();
        // (TOPEDGE_NIGHT: as over a dark page)
        p.e.liquid.night = std::env::var_os("TOPEDGE_NIGHT").is_some();
        set(&mut p);
        p.see(&dir, name, &p.behind(&p.aside(&page)));
    };
    shot("00-rest", &|_| {});
    let one = |s: Say, after: f64| move |p: &mut Phone| {
        p.say("x", s.clone());
        p.run(after);
    };
    shot("145-timer", &|p| { p.say("timer", Say::timer(192)); p.run(1.4) });
    shot("145b-timer-small", &|p| { p.say("timer", Say::timer(192)); p.run(6.0) });
    let app = |p: &mut Phone, percent: u8| p.say("app", Say::note("Tide Table", "Downloading").share(percent, "Tide Table").sign("app:music"));
    shot("426-look", &|p| { p.say("look", Say::looks("Looking").opens("/apps/agent")); p.run(1.2) });
    for i in 0..12 {
        shot(&format!("332-tap-{i:02}"), &|p| { p.say("agent", Say::word("Writing", With::Dots).opens("/apps/agent")); p.run(1.2); p.say("agent", Say::taps("Tapping Send", 322, 760).opens("/apps/agent")); p.run(0.1 + i as f64 * 0.1) });
    }
    shot("333-steps", &|p| { p.say("work", Say::note("Tide Table", "Violet makes it").share(45, "Tide Table").sign("made").steps(&[("Reading how tides are told", Step::Done), ("Drawing the curve of the day", Step::Now), ("Writing the app", Step::Next), ("Trying it on a test phone", Step::Next)])); p.run(1.6) });
    shot("334-ask", &|p| { p.say("ask", Say::ask("Send this to Mara?", "I am on my way. Keep a chair free, it will be about nine.", "No", "Send").sign("face:Mara")); p.run(1.4) });
    shot("335-undo", &|p| { p.say("gone", Say::note("Tide Table", "Deleted").sign("app:music").undo("Undo", 6)); p.run(2.4) });
    shot("336-app", &|p| { app(p, 60); p.run(7.0) });
    shot("420-two", &|p| { p.say("timer", Say::timer(157)); p.run(5.0); app(p, 42); p.run(8.0) });
    let hers = |p: &mut Phone| p.say("agent", Say::word("Working", With::Share(64)).opens("/apps/agent"));
    for i in 0..10 {
        shot(&format!("420-parting-{i:02}"), &|p| { p.say("timer", Say::timer(157)); p.run(5.0); hers(p); p.run(0.05 + i as f64 * 0.05) });
    }
    for i in 0..12 {
        shot(&format!("418-light-{i:02}"), &|p| { p.say("agent", Say::word("Thinking", With::Dots).opens("/apps/agent")); p.run(1.2 + i as f64 * 0.16) });
    }
    shot("146-volume", &|p| { p.e.loud_card = true; p.e.news("volume 7 15 key"); p.run(0.4); p.e.news("volume 8 15 key"); p.run(0.7) });
    shot("146b-volume-pulled", &|p| { p.e.loud_card = true; p.e.news("volume 14 15 key"); p.run(0.8); p.drag((120.0, SLIDE), (260.0, SLIDE), 0.4, false); p.run(0.3) });
    shot("147-charging", &|p| { p.run(6.0); p.e.told(phone::Facts { plugged: true, battery: 91, ..p.e.facts.clone() }); p.run(1.2) });
    // version 20: the word left, its sign right; what is tried; the hill and the slim one, pulled by a calm hand, let go, and pulled on to her
    let agent = |s: Say| s.opens("/apps/agent");
    shot("554-listening", &one(agent(Say::word("Listening", With::Voice)), 1.3));
    shot("554b-working", &one(agent(Say::word("Working", With::Share(62))), 1.3));
    shot("555-copied", &|p| { p.say("copied", Say::word("Copied", With::Check).stays(2)); p.run(1.2) });
    shot("555b-music", &|p| { p.say("music", Say::music("Tin roof", "Side A", true)); p.run(1.2) });
    for i in 0..8 {
        shot(&format!("557-try-{i}"), &|p| { p.say("try", Say::tries("Slim", "look")); p.run(1.4); p.tap(130.0, 20.0); p.run(0.02 + i as f64 * 0.07) });
    }
    // she goes into the glass as an application opens
    for i in 0..8 {
        shot(&format!("594s-sinks-{i}"), &|p| {
            p.news("front /apps/home");
            p.news("foot 1");
            p.e.at_thumb = true;
            p.run(1.0);
            p.news("foot 0");
            p.run(0.02 + 0.04 * i as f64);
        });
    }
    // she sits at the thumb, over a light page and a dark one; under a finger she opens; it is on one of the four; and the black runs over all of the glass
    for (name, night) in [("594-thumb", false), ("594n-thumb", true)] {
        for i in 0..14 {
            shot(&format!("{name}-{i:02}"), &|p| {
                p.news("front /apps/home");
                p.news("foot 1");
                p.e.at_thumb = true;
                p.run(1.0);
                p.e.liquid.night = night;
                if i == 0 {
                    return p.run(0.1);
                }
                p.event(TOUCH_DOWN, 182.0, 760.0, 0);
                p.run(0.02 + 0.06 * i.min(6) as f64 + if i > 6 { 0.6 } else { 0.0 });
                if i > 6 {
                    for k in 1..=12 {
                        p.frame();
                        p.event(TOUCH_MOVE, 182.0 + 40.0 * k as f32 / 12.0, 760.0 - 110.0 * k as f32 / 12.0, 0);
                    }
                    p.run(0.3);
                }
                if i > 7 {
                    p.lift(222.0, 650.0);
                    p.run(0.08 * (i as f64 - 8.0));
                }
            });
        }
    }
    for (name, slim) in [("590-hill", false), ("592-slim", true)] {
        for i in 0..16 {
            shot(&format!("{name}-{i:02}"), &|p| {
                p.e.liquid.cloth.slim = slim;
                p.drag((180.0, 8.0), (184.0, 8.0 + 300.0 * (i.min(9) as f32 + 1.0) / 10.0), 0.12 * (i.min(9) as f64 + 1.0), true);
                if i > 9 {
                    p.lift(184.0, 308.0);
                    p.run(1.4);
                }
                if i > 10 {
                    p.drag((180.0, 300.0), (184.0, 300.0 + 90.0 * (i as f32 - 10.0)), 0.3 * (i as f64 - 10.0), false);
                }
            });
        }
    }
    shot("148-low", &|p| { p.e.told(phone::Facts { battery: 12, left_line: "About 50 minutes".into(), ..p.e.facts.clone() }); p.run(1.2) });
    shot("149-music", &one(Say::music("Tin roof", "Side A", true).sign("app:music"), 1.2));
    shot("150-mara", &|p| { p.e.news("note /apps/bitchat behind Bitchat\tMara: Are you still coming tonight?"); p.run(1.2) });
    shot("151-on", &one(Say::note("Droplet volume is on", "Press a volume key").sign("drops").key("Undo"), 1.2));
    shot("152-update", &one(Say::ask("Violet 21 is here", "Your changes come along.", "Tonight", "Now").sign("system"), 1.2));
    shot("153-ask", &one(Say::ask("Install Bigger drops?", "Your phone restarts once.", "Not now", "Install").sign("ring:hand"), 1.2));
    shot("154-ready", &one(Say::note("Tide Table is ready", "Built in 3 minutes").sign("ring").main_key("Open"), 1.2));
    shot("155-install", &one(Say::note("Installing Night", "Building the apps").sign("made").share(34, "Installing"), 1.2));
    shot("155b-install-small", &one(Say::note("Installing Night", "Building the apps").sign("made").share(34, "Installing"), 6.5));
    shot("156-mac", &one(Say::note("Your Mac is asleep", "Violet goes on when it wakes").sign("icon:mac"), 1.2));
    shot("157-listening", &one(Say::word("Listening", With::Voice), 1.21));
    shot("158-thinking", &one(Say::word("Thinking", With::Dots), 1.2));
    shot("159-working", &one(Say::word("Working", With::Share(62)), 1.2));
    shot("141-open", &|p| { everything(p); p.drag((180.0, 8.0), (182.0, 230.0), 0.35, true); p.lift(182.0, 230.0); p.run(1.2) });
    shot("141b-open-empty", &|p| { p.drag((180.0, 8.0), (182.0, 230.0), 0.35, true); p.lift(182.0, 230.0); p.run(1.2) });
    shot("141c-dark", &|p| { p.e.liquid.night = true; everything(p); p.drag((180.0, 8.0), (182.0, 230.0), 0.35, true); p.lift(182.0, 230.0); p.run(1.2) });
    shot("151c-dark", &|p| { p.e.liquid.night = true; p.say("x", Say::note("Droplet volume is on", "Press a volume key").sign("drops").key("Undo")); p.run(1.2) });
    // a word of hers is touched, or pulled at the side: every second frame until her page is there (TOPEDGE_HER: a picture of that)
    let her = std::env::var("TOPEDGE_HER").ok().and_then(|p| std::fs::read(p).ok()).map_or(vec![0xff00_0000; 720 * 1600], |raw| raw.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], 255])).collect());
    for (name, pulled) in [("word", false), ("wordpull", true)] {
        let mut p = Phone::new();
        p.e.liquid.night = std::env::var_os("TOPEDGE_NIGHT").is_some();
        p.say("agent", Say::word("Listening", With::Voice).opens("/apps/agent"));
        p.run(1.3);
        if pulled { p.event(TOUCH_DOWN, 250.0, 24.0, 0) } else { p.tap(130.0, 24.0) }
        for i in 0..84 {
            if pulled && i < 26 {
                p.event(TOUCH_MOVE, 250.0, 24.0 + i as f32 * 7.0, 0);
            } else if pulled && i == 26 {
                p.lift(250.0, 206.0);
            }
            if p.e.liquid.cloth.all() {
                p.e.news("front /apps/agent");
            }
            p.frame();
            if i % 2 == 0 {
                p.see(&dir, &format!("{name}-{i:02}"), if p.e.liquid.cloth.all() || !p.e.pours() && i > 30 { &her } else { &page });
            }
        }
    }
    // from one thing to the next: Violet's word, its question, the answer, and the word again; one message after the other
    let mut p = Phone::new();
    p.e.liquid.night = std::env::var_os("TOPEDGE_NIGHT").is_some();
    p.say("agent", Say::word("Thinking", With::Dots).opens("/apps/agent"));
    p.run(1.2);
    p.say("ask", Say::ask("Install Focus Timer?", "Your Mac made it for your phone.", "Not now", "Install").sign("ring:hand"));
    let mut n = 0;
    let mut film = |p: &mut Phone, frames: usize| {
        for i in 0..frames {
            p.frame();
            if i % 4 == 3 {
                p.see(&dir, &format!("film-{n:02}"), &page);
                n += 1;
            }
        }
    };
    film(&mut p, 40);
    p.run(0.6);
    p.say("agent", Say::word("Working", With::Share(4)).opens("/apps/agent"));
    p.tap(250.0, 163.0);
    film(&mut p, 40);
    p.run(0.5);
    p.say("built", Say::note("Focus Timer is ready", "Built in 3 minutes").sign("ring").main_key("Open").opens("/apps/agent"));
    film(&mut p, 32);
    // how it moves: a pull, and a message as it comes
    let mut p = Phone::new();
    p.event(TOUCH_DOWN, 214.0, 10.0, 1);
    for i in 1..=18 {
        for k in 0..2 {
            p.frame();
            if i <= 12 {
                p.event(TOUCH_MOVE, 214.0 - i as f32, 10.0 + ((i - 1) * 2 + k + 1) as f32 * 10.6, 0);
            } else if i == 13 && k == 0 {
                p.event(TOUCH_UP, 202.0, 264.0, 0);
            }
        }
        p.see(&dir, &format!("pull-{i:02}"), &page);
    }
    // and on from there to her
    p.run(1.0);
    p.event(TOUCH_DOWN, 180.0, 286.0, 0);
    for i in 1..=18 {
        for k in 0..2 {
            p.frame();
            if i <= 9 {
                p.event(TOUCH_MOVE, 180.0, 286.0 + ((i - 1) * 2 + k + 1) as f32 * 11.0, 0);
            } else if i == 10 && k == 0 {
                p.event(TOUCH_UP, 180.0, 484.0, 0);
            }
        }
        p.see(&dir, &format!("on-{i:02}"), &page);
    }
    let mut p = Phone::new();
    p.say("x", Say::note("Tide Table is ready", "Built in 3 minutes").sign("ring").main_key("Open"));
    for i in 1..=12 {
        p.frame();
        p.frame();
        p.see(&dir, &format!("come-{i:02}"), &page);
    }
}

/// What the page behind costs the runtime, by the runtime's own code (whole.rs): how often all of the glass is laid again while the control center is pulled down and thrown up, and how long that takes each time; darker, and out of focus.
/// TOPEDGE_BEHIND=1 cargo test --profile host-test -p topedge what_the_page_behind_costs -- --nocapture
#[test]
fn what_the_page_behind_costs() {
    if std::env::var_os("TOPEDGE_BEHIND").is_none() {
        return;
    }
    let _look = worn();
    let page: Vec<Color> = (0..720 * 1600).map(|i| if i / 720 % 60 < 9 && i % 720 % 14 < 6 { 0xff30_3030 } else { 0xfff4_f4f4 }).collect();
    for (name, blurs) in [("darker", false), ("out of focus", true)] {
        let mut p = Phone::new();
        p.e.see.blurs = blurs;
        p.on_glass(&page);
        p.idles();
        let lays = |p: &mut Phone| (0..5).map(|_| { let t = std::time::Instant::now(); p.whole.as_mut().unwrap().drew(Rect::new(0, 0, 720, 1600), |_| {}); t.elapsed().as_secs_f64() * 1e3 }).fold(f64::MAX, f64::min);
        let plain = lays(&mut p);
        let (mut laid, mut frames, mut worst, mut all) = (0, 0, 0.0f64, 0.0);
        let mut look = |p: &mut Phone, n: usize| for _ in 0..n {
            let was = (p.keeps(), p.soft(), p.said.split(' ').next_back().unwrap_or("").to_string());
            p.frame();
            frames += 1;
            if was != (p.keeps(), p.soft(), p.said.split(' ').next_back().unwrap_or("").to_string()) {
                laid += 1;
                let least = lays(p) - plain;
                (worst, all) = (worst.max(least), all + least);
            }
        };
        p.event(TOUCH_DOWN, 184.0, 6.0, 1);
        for i in 1..=14 {
            p.event(TOUCH_MOVE, 184.0, 6.0 + 20.0 * i as f32, 0);
            look(&mut p, 1);
        }
        p.event(TOUCH_UP, 184.0, 286.0, 0);
        look(&mut p, 60);
        p.e.close();
        look(&mut p, 60);
        println!("{name}: {laid} of {frames} pictures lay all of the glass again, {:.2} ms each more than the page as it is ({plain:.2}), the dearest {worst:.2}", all / laid as f64);
    }
}

/// **What is written goes with the black, and nothing is cut by it** (28 December 2026: the sign of "Undo" and its key were cut by its sides for eight pictures, the steps in the island by its foot). Whatever comes as a card, goes, is pushed up, taken
/// back half way, or opened, in every picture: what is lit of it is as wide as the black has it, about its middle, as far apart as it is written, and there is black round all of it.
#[test]
fn nothing_that_is_written_is_cut_by_the_black() {
    let _look = worn();
    let steps = [("The tides", Step::Done), ("The curve", Step::Now), ("Choose one harbour or two, and keep that for the next time", Step::Next)];
    let all: [(&str, Say); 6] = [
        ("Undo", Say::note("Tide Table", "Deleted").sign("app:music").undo("Undo", 5)),
        ("ready", Say::note("Tide Table is ready", "Built in 3 minutes").sign("app:music").main_key("Open").stays(9)),
        ("music", Say::music("Tin roof", "Mara", true).opens("/apps/music")),
        ("a timer", Say::timer(754_000)),
        ("a question", Say::ask("Install Tide Table?", "Your Mac made it for your phone.", "Not now", "Install").sign("app:music")),
        ("the island", Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent").steps(&steps)),
    ];
    // from where to where anything is lit under the word, and the black beside it on the same rows
    // (as it goes it gets pale: against the lightest thing there. Where that is nearly nothing nothing is asked)
    let lit = |p: &Phone, from: usize| {
        let own = |c: Color| if c >> 24 == 255 { c & 255 } else { 0 };
        let most = p.out[from * 720..620 * 720].iter().map(|c| own(*c)).max().unwrap_or(0);
        if most < 0x50 {
            return None;
        }
        let mut b: Option<[usize; 4]> = None;
        for y in from..620 {
            for x in 0..720 {
                if own(p.out[y * 720 + x]) > most * 3 / 8 {
                    let [x0, y0, x1, y1] = b.unwrap_or([x, y, x, y]);
                    b = Some([x0.min(x), y0.min(y), x1.max(x), y1.max(y)]);
                }
            }
        }
        b
    };
    for (what, say) in &all {
        let isle = *what == "the island";
        for way in ["comes and goes", "turned round", "pushed up"] {
            let mut p = Phone::new();
            p.news("front /apps/maps");
            // (what goes on stands beside the camera as a word, and a finger opens it)
            let small = isle || *what == "music";
            if small {
                p.say("x", say.clone());
                p.run(6.0);
            }
            p.idles();
            let mut rest = None;
            for i in 0..190 {
                match (i, way, small) {
                    (0, _, false) => p.say("x", say.clone()),
                    (0, _, true) if isle => p.tap(180.0, 22.0),
                    (0, _, true) => p.event(TOUCH_DOWN, 120.0, 20.0, 0),
                    (40, _, true) if !isle => p.event(TOUCH_UP, 120.0, 20.0, 0),
                    (120, "comes and goes", true) => p.tap(180.0, 700.0),
                    (9, "turned round", false) | (120, "comes and goes", false) => p.news("say x"),
                    (9, "turned round", true) => p.tap(180.0, 700.0),
                    (80, "pushed up", _) => p.event(TOUCH_DOWN, 180.0, 90.0, 0),
                    (81..=94, "pushed up", _) => p.event(TOUCH_MOVE, 180.0, 90.0 - 5.0 * (i - 80) as f32, 0),
                    (95, "pushed up", _) => p.event(TOUCH_UP, 180.0, 20.0, 0),
                    _ => {}
                }
                p.frame();
                let Some([x0, y0, x1, y1]) = lit(&p, if isle { 92 } else { 78 }) else { continue };
                let black = |x: i32, y: i32| x >= 0 && y >= 0 && x < 720 && p.out[y as usize * 720 + x as usize] >> 24 == 255;
                let (cx, cy) = ((x0 + x1) as i32 / 2, (y0 + y1) as i32 / 2);
                assert!(black(x0 as i32 - 6, cy) && black(x1 as i32 + 6, cy) && black(cx, y1 as i32 + 6), "{what}, {way}, picture {i}: it ends at {x0} to {x1}, {y1}, and so does the black");
                if i == 70 {
                    rest = Some([x0, y0, x1, y1]);
                }
                // (each thing of it is there or is not: a part of one alone is one that is cut. So its left and its right end are as far from the middle as they are at rest, in the same measure)
                if let Some(r) = rest.filter(|_| i > 70 && y1 - y0 > 8) {
                    let share = |a: usize, b: usize| (a as f32 - 360.0) / (b as f32 - 360.0);
                    let (left, right) = (share(x0, r[0]), share(x1, r[2]));
                    assert!((left - right).abs() < 0.07, "{what}, {way}, picture {i}: its left end is at {left:.2} of its way, its right one at {right:.2}: one of them is cut ({x0} to {x1})");
                }
            }
            assert!(way == "turned round" || rest.is_some(), "{what}, {way}");
        }
    }
}

/// The words beside the camera, too: each comes out of the black with its sign or her ring, goes into the next one, and goes. In every picture there is black round all that is lit of it, as much to its ends as it is large; it never goes through the camera's hole;
/// and as long as the black is on its way out of nothing, or back, the word is as large as that.
#[test]
fn no_word_beside_the_camera_is_uncovered() {
    let _look = worn();
    let hers = |w: &str, with: With| Say::word(w, with).opens("/apps/agent");
    let all: [(&str, Vec<Say>); 7] = [
        ("a talk", vec![hers("Connecting", With::Dots), hers("Listening", With::Voice), hers("Thinking", With::Dots), hers("Speaking", With::Voice), hers("Ended", With::Nothing).sign("ring")]),
        ("Done", vec![Say::word("Done", With::Check)]),
        ("Saved", vec![Say::word("Saved", With::Check)]),
        ("Copied", vec![Say::word("Copied", With::Check).sign("copy")]),
        ("a trial", vec![Say::tries("Slim", "words")]),
        ("music", vec![Say::music("Tin roof", "Mara", true)]),
        ("a word alone", vec![Say::word("On silent", With::Nothing)]),
    ];
    for (what, says) in all {
        let mut p = Phone::new();
        p.news("front /apps/maps");
        p.idles();
        let n = says.len();
        for i in 0..(n * 60 + 60) {
            if i % 60 == 0 {
                match says.get(i / 60) {
                    Some(say) => p.say("x", say.clone().stays(0)),
                    None => p.news("say x"),
                }
            }
            p.frame();
            let row = |y: usize| &p.out[y * 720..(y + 1) * 720];
            let own = |c: Color| if c >> 24 == 255 { c & 255 } else { 0 };
            let most = p.out[..88 * 720].iter().map(|c| own(*c)).max().unwrap();
            if most < 0x50 {
                continue;
            }
            let lit = |x: usize| (6..86).any(|y| own(row(y)[x]) > most * 3 / 8);
            let (Some(l), Some(r)) = ((0..720).find(|x| lit(*x)), (0..720).rev().find(|x| lit(*x))) else { continue };
            // (the black on the camera's line)
            let (from, to) = ((0..720).find(|x| row(44)[*x] >> 24 == 255).unwrap(), (0..720).rev().find(|x| row(44)[*x] >> 24 == 255).unwrap());
            let full = to - from;
            assert!(l >= from + 7 && r + 7 <= to, "{what}, picture {i}: lit from {l} to {r}, black from {from} to {to}");
            assert!(!(336..384).any(lit), "{what}, picture {i}: something is lit in the camera's hole");
            // (16 from its end where it rests, a fifteenth of all of it: never less than a third of that, however small it is)
            let share = (l - from).min(to - r) as f32 / full as f32;
            assert!(share > 0.022, "{what}, picture {i}: {l} to {r} in {from} to {to}");
        }
    }
}

/// A finger that comes down on what stands beside the camera is felt at once, whatever that is, her sign with it: it has less light within two pictures, nothing of it moves or gets larger, and it has all of it again once the finger is gone; also where that pulled.
#[test]
fn a_finger_on_the_word_is_answered_at_once() {
    let _look = worn();
    for (what, say) in [("music", Say::music("Tin roof", "Mara", true)), ("Listening", Say::word("Listening", With::Voice).opens("/apps/agent")), ("a word", Say::word("On silent", With::Nothing).stays(20))] {
        for pulls in [false, true] {
            let mut p = Phone::new();
            p.news("front /apps/maps");
            p.say("x", say.clone());
            p.run(if what == "music" { 1.0 } else { 3.0 });
            let edge = |p: &Phone| p.out[..720 * 100].iter().map(|c| c >> 24).collect::<Vec<_>>();
            // (her sign, and her word, by themselves have more light and less: by all there is of it)
            let light = |p: &mut Phone, n: usize| { let mut all = 0; for _ in 0..n { p.frame(); all += p.out[..720 * 90].iter().map(|c| u64::from(c & 255)).sum::<u64>(); } all as f32 / n as f32 };
            let (rest, shape) = (light(&mut p, 40), edge(&p));
            assert!(rest > 3000.0, "{what}");
            p.event(TOUCH_DOWN, 140.0, 22.0, 0);
            assert!(light(&mut p, 2) < 0.97 * rest, "{what}: nothing after two pictures");
            p.run(0.15);
            let held = light(&mut p, 30);
            assert!((0.45..0.72).contains(&(held / rest)) && edge(&p) == shape, "{what}: {held} of {rest}");
            if pulls {
                (1..=8).for_each(|i| p.event(TOUCH_MOVE, 140.0, 22.0 + 2.0 * i as f32, 0));
                p.run(0.4);
                assert!(!p.e.touch.alive().any(|h| *h == crate::draw::Hit::Word), "{what}: it is pulled, and not pressed any more");
            }
            p.event(TOUCH_UP, 140.0, 22.0, 1);
            p.run(0.5);
            assert!(!p.e.touch.alive().any(|h| *h == crate::draw::Hit::Word), "{what}");
        }
    }
}

/// Display's point, which says that something listens or looks (system/compositor/ask_card.rs `POINT`: its middle 200, 22, half as wide as 2, and black of its own as far as 5), has room beside the camera, whatever stands there: nothing that is lit is
/// under that black, nor nearer to it than 1.
#[test]
fn there_is_room_for_the_point_beside_the_camera() {
    let _look = worn();
    let all: Vec<(&str, Vec<(&str, Say)>)> = vec![
        ("Listening", vec![("agent", Say::word("Listening", With::Voice).opens("/apps/agent"))]),
        ("Thinking", vec![("agent", Say::word("Thinking", With::Dots).opens("/apps/agent"))]),
        ("Looking", vec![("agent", Say::looks("Looking").opens("/apps/agent"))]),
        ("Tapping Send", vec![("agent", Say::taps("Tapping Send", 180, 700).opens("/apps/agent"))]),
        ("building", vec![("work", Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent"))]),
        ("two at once", vec![("work", Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent")), ("agent", Say::word("Listening", With::Voice).opens("/apps/agent"))]),
        ("a timer and her", vec![("timer", Say::timer(600)), ("agent", Say::word("Listening", With::Voice).opens("/apps/agent"))]),
        ("music and her", vec![("music", Say::music("Low tide", "Harbour", true)), ("agent", Say::word("Listening", With::Voice).opens("/apps/agent"))]),
        ("copied", vec![("copied", Say::word("Copied", With::Check).stays(9))]),
        ("a message", vec![("x", Say::note("Moons is ready", "Built in 3 minutes").key("Open").stays(9))]),
        ("a question", vec![("x", Say::ask("Install Moons?", "Your phone restarts once.", "Not now", "Install"))]),
        ("something tried", vec![("try", Say::tries("Slim", "words"))]),
    ];
    for (what, says) in all {
        let mut p = Phone::new();
        p.news("front /apps/maps");
        for (key, say) in says {
            p.say(key, say);
            p.run(0.8);
        }
        for i in 0..240 {
            p.frame();
            let near = (30..58).flat_map(|y| (386..415).map(move |x| (x, y))).filter(|&(x, y)| (x as f32 + 0.5 - 400.0).hypot(y as f32 + 0.5 - 44.0) < 12.0);
            for (x, y) in near {
                let c = p.out[y * 720 + x];
                assert!(c & 0xff_ffff == 0, "{what}, picture {i}: ({x}, {y}) is lit, {c:x}");
            }
        }
    }
}

/// Films of what moves, every picture of it, cut to where it happens: TOPEDGE_FILM=DIR, and TOPEDGE_FILMS=NAME for those whose name begins so. DIR/NAME-NNN.ppm.
#[test]
fn films() {
    let Ok(dir) = std::env::var("TOPEDGE_FILM") else { return };
    let _look = worn();
    let page: Vec<Color> = match std::env::var("TOPEDGE_PAGE").ok().and_then(|p| std::fs::read(p).ok()) {
        Some(raw) => raw.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], 255])).collect(),
        None => vec![0xffff_ffff; 720 * 1600],
    };
    let some = std::env::var("TOPEDGE_FILMS").unwrap_or_default();
    // (what happens before each picture: its number, from 0)
    let film = |name: &str, r: [i32; 4], begins: &dyn Fn(&mut Phone), n: usize, each: &mut dyn FnMut(&mut Phone, usize)| {
        if !name.starts_with(&some) {
            return;
        }
        // (for the canvas: all of the glass)
        let r = if std::env::var_os("TOPEDGE_ALL").is_some() { [0, 0, 720, 1600] } else { r };
        let mut p = Phone::new();
        p.e.liquid.night = std::env::var_os("TOPEDGE_NIGHT").is_some();
        p.e.see.blurs = std::env::var_os("TOPEDGE_BLURS").is_some();
        p.on_glass(&page);
        begins(&mut p);
        p.idles();
        for i in 0..n {
            each(&mut p, i);
            p.frame();
            if !p.e.busy() {
                p.idles();
            }
            let finger = p.finger.filter(|_| std::env::var_os("TOPEDGE_ALL").is_some());
            let whole = p.whole.as_mut().unwrap();
            whole.finger = finger;
            whole.part(&dir, &format!("{name}-{i:03}"), Rect::new(r[0], r[1], r[2], r[3]));
        }
    };
    let open = |p: &mut Phone| {
        p.drag((180.0, 8.0), (184.0, 240.0), 0.4, true);
        p.lift(184.0, 240.0);
        p.run(1.6);
    };
    // the page behind (version 28; TOPEDGE_BLURS: out of focus): all of it pulled down by a hand and pushed up again; turned round half way, twice
    let all = [0, 0, 720, 1600];
    film("behind-slow", all, &|_| {}, 130, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, 184.0, 6.0, 1),
        1..=40 => p.event(TOUCH_MOVE, 184.0, 6.0 + 7.0 * i as f32, 0),
        41 => p.event(TOUCH_UP, 184.0, 286.0, 0),
        80 => p.event(TOUCH_DOWN, 184.0, 560.0, 1),
        81..=100 => p.event(TOUCH_MOVE, 184.0, 560.0 - 18.0 * (i - 80) as f32, 0),
        101 => p.event(TOUCH_UP, 184.0, 200.0, 0),
        _ => {}
    });
    film("behind-turned", all, &|_| {}, 110, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, 184.0, 6.0, 1),
        1..=24 => p.event(TOUCH_MOVE, 184.0, 6.0 + 8.0 * i as f32, 0),
        25..=42 => p.event(TOUCH_MOVE, 184.0, 198.0 - 8.0 * (i - 24) as f32, 0),
        43..=66 => p.event(TOUCH_MOVE, 184.0, 54.0 + 10.0 * (i - 42) as f32, 0),
        67 => p.event(TOUCH_UP, 184.0, 294.0, 0),
        _ => {}
    });
    // the control center comes into focus: pulled slowly by a hand, and thrown (2 of version 22)
    for (name, slim, wave) in [("center-hill", false, false), ("center-slim", true, false), ("center-wave", false, true)] {
        let all = [0, 0, 720, 760];
        let begins = move |p: &mut Phone| (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave) = (slim, wave);
        film(&format!("{name}-slow"), all, &begins, 70, &mut |p, i| match i {
            0 => p.event(TOUCH_DOWN, 184.0, 6.0, 1),
            1..=60 => p.event(TOUCH_MOVE, 184.0, 6.0 + 5.0 * i as f32, 0),
            61 => p.event(TOUCH_UP, 184.0, 306.0, 0),
            _ => {}
        });
        film(&format!("{name}-thrown"), all, &begins, 90, &mut |p, i| match i {
            0 => p.event(TOUCH_DOWN, 184.0, 6.0, 1),
            1..=6 => p.event(TOUCH_MOVE, 184.0, 6.0 + 18.0 * i as f32, 0),
            7 => p.event(TOUCH_UP, 184.0, 114.0, 0),
            50 => p.e.close(),
            _ => {}
        });
    }
    // it closes while something goes on beside the camera: one word, and two things at once (6 of version 26)
    for (name, slim, two) in [("closes-hill-word", false, false), ("closes-slim-word", true, false), ("closes-hill-two", false, true), ("closes-slim-two", true, true)] {
        let begins = move |p: &mut Phone| {
            p.e.liquid.cloth.slim = slim;
            p.news("front /apps/home");
            p.say("work", Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent"));
            if two {
                p.say("agent", Say::word("Thinking", With::Dots).opens("/apps/agent"));
            }
            p.run(3.0);
            p.drag((180.0, 8.0), (184.0, 240.0), 0.4, true);
            p.lift(184.0, 240.0);
            p.run(1.6);
        };
        film(name, [0, 0, 720, 620], &begins, 60, &mut |p, i| if i == 2 { p.e.close() });
    }
    // the slim one is pulled on to Violet by a hand, a little to the right; pulled on and pushed back; and thrown (2 of version 23)
    let whole = [0, 0, 720, 1600];
    let hangs = |p: &mut Phone| {
        p.e.liquid.cloth.slim = true;
        p.drag((180.0, 8.0), (184.0, 240.0), 0.4, true);
        p.lift(184.0, 240.0);
        p.run(1.6);
    };
    let (soft, x, y) = (|a: f32| a * a * (3.0 - 2.0 * a), 186.0, 292.0);
    film("slim-on", whole, &hangs, 120, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, x, y, 0),
        1..=50 => p.event(TOUCH_MOVE, x + 0.6 * i as f32, y + 260.0 * soft(i as f32 / 50.0), 0),
        64 => p.event(TOUCH_UP, x + 30.0, y + 260.0, 0),
        _ => {}
    });
    let hill = |p: &mut Phone| {
        p.drag((180.0, 8.0), (184.0, 240.0), 0.4, true);
        p.lift(184.0, 240.0);
        p.run(1.6);
    };
    let wave = |p: &mut Phone| {
        p.e.liquid.cloth.wave = true;
        hill(p);
    };
    film("wave-on", whole, &wave, 120, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, x, y, 0),
        1..=50 => p.event(TOUCH_MOVE, x + 0.6 * i as f32, y + 260.0 * soft(i as f32 / 50.0), 0),
        64 => p.event(TOUCH_UP, x + 30.0, y + 260.0, 0),
        _ => {}
    });
    film("hill-on", whole, &hill, 120, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, x, y, 0),
        1..=50 => p.event(TOUCH_MOVE, x + 0.6 * i as f32, y + 260.0 * soft(i as f32 / 50.0), 0),
        64 => p.event(TOUCH_UP, x + 30.0, y + 260.0, 0),
        _ => {}
    });
    film("slim-back", whole, &hangs, 130, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, x, y, 0),
        1..=36 => p.event(TOUCH_MOVE, x, y + 200.0 * soft(i as f32 / 36.0), 0),
        44..=80 => p.event(TOUCH_MOVE, x, y + 200.0 - 200.0 * soft((i - 44) as f32 / 36.0), 0),
        86 => p.event(TOUCH_UP, x, y, 0),
        _ => {}
    });
    film("slim-thrown", whole, &hangs, 70, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, x, y, 0),
        1..=6 => p.event(TOUCH_MOVE, x, y + 17.0 * i as f32, 0),
        7 => p.event(TOUCH_UP, x, y + 102.0, 0),
        _ => {}
    });
    // what lies there is thrown out to a side and kept by the edge; pushed slowly, let go of, and had back by a touch; in the slim one to the other side, quickly, and pulled out again (the thrown tile, version 23)
    let lies = [0, 440, 720, 1240];
    for slim in [false, true] {
        let three = |p: &mut Phone| {
            pulls_down(p, &[("music", Say::music("Tin roof", "Mara", false).opens("/apps/music")), ("ready", Say::note("Tide Table", "On your phone").sign("app:music").key("Open").opens("/apps/tide")), ("try", Say::tries("At your thumb", "look"))], slim);
        };
        let (y, to, n) = (FIRST_TILE + 70.0, if slim { 1.0 } else { -1.0 }, if slim { 7 } else { 34 });
        let hill = if slim { 318.0 } else { 12.0 };
        film(&format!("thrown-{}", if slim { "slim" } else { "wide" }), lies, &three, 210, &mut |p, i| match i {
            0 => p.event(TOUCH_DOWN, 180.0, y, 0),
            i if i <= n => p.event(TOUCH_MOVE, 180.0 + to * 130.0 * i as f32 / n as f32, y, 0),
            i if i == n + 2 => p.event(TOUCH_UP, 180.0 + to * 130.0, y, 0),
            120 => p.event(TOUCH_DOWN, hill, y, 0),
            i if slim && (121..=144).contains(&i) => p.event(TOUCH_MOVE, hill - to * 6.0 * (i - 120) as f32, y, 0),
            i if i == if slim { 146 } else { 125 } => p.event(TOUCH_UP, if slim { hill - to * 144.0 } else { hill }, y, 0),
            _ => {}
        });
    }
    // she sits at the thumb: under a finger she opens, it slides to one, lets go (7 of version 22)
    let sits = |p: &mut Phone| {
        p.news("front /apps/home");
        p.news("foot 1");
        p.e.at_thumb = true;
        p.run(1.5);
    };
    let foot = [0, 1080, 720, 1600];
    film("thumb-slide", foot, &sits, 90, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, 182.0, 762.0, 0),
        34..=54 => p.event(TOUCH_MOVE, 182.0 + 40.0 * (i - 34) as f32 / 20.0, 762.0 - 108.0 * (i - 34) as f32 / 20.0, 0),
        62 => p.event(TOUCH_UP, 222.0, 654.0, 0),
        _ => {}
    });
    // (a finger opens her, goes over all four and back, off them, and she closes: 927 of the canvas)
    film("thumb-four", foot, &sits, 280, &mut |p, i| {
        let along = |k: f32| (52.0 + 256.0 * k, 690.0 - 44.0 * (k * std::f32::consts::PI).sin());
        match i {
            0 => p.event(TOUCH_DOWN, 182.0, 762.0, 0),
            40..=52 => { let (k, to) = ((i - 40) as f32 / 12.0, along(0.0)); p.event(TOUCH_MOVE, 182.0 + (to.0 - 182.0) * k, 762.0 + (to.1 - 762.0) * k, 0) }
            60..=130 => { let (x, y) = along((i - 60) as f32 / 70.0); p.event(TOUCH_MOVE, x, y, 0) }
            140..=180 => { let (x, y) = along(1.0 - (i - 140) as f32 / 80.0); p.event(TOUCH_MOVE, x, y, 0) }
            190..=200 => p.event(TOUCH_MOVE, 180.0, 646.0 - 8.0 * (i - 190) as f32, 0),
            216 => p.event(TOUCH_UP, 180.0, 566.0, 0),
            226 => p.event(TOUCH_DOWN, 180.0, 300.0, 0),
            229 => p.event(TOUCH_UP, 180.0, 300.0, 0),
            _ => {}
        }
    });
    film("thumb-closes", foot, &sits, 90, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, 182.0, 762.0, 0),
        4 => p.event(TOUCH_UP, 182.0, 762.0, 0),
        50 => p.event(TOUCH_DOWN, 180.0, 300.0, 0),
        53 => p.event(TOUCH_UP, 180.0, 300.0, 0),
        _ => {}
    });
    // pulled up from below (8 of version 22): let go too soon; and on, until it lets go of the glass, and to Build
    let below = |p: &mut Phone| {
        p.e.from_below = true;
        p.news("front /apps/home");
        p.news("foot 1");
        p.run(1.0);
    };
    film("below-back", foot, &below, 80, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, 200.0, 792.0, 0),
        1..=30 => p.event(TOUCH_MOVE, 200.0, 792.0 - 1.8 * i as f32, 0),
        36 => p.event(TOUCH_UP, 200.0, 738.0, 0),
        _ => {}
    });
    film("below-open", foot, &below, 120, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, 230.0, 794.0, 0),
        1..=36 => p.event(TOUCH_MOVE, 230.0 - 1.2 * i as f32, 794.0 - 2.2 * i as f32, 0),
        48..=66 => p.event(TOUCH_MOVE, 186.8 - 2.5 * (i - 48) as f32, 714.8 - 3.4 * (i - 48) as f32, 0),
        76 => p.event(TOUCH_UP, 141.8, 653.6, 0),
        _ => {}
    });
    // called by the side key where Home has something at its foot (TOPEDGE_PAGE: a Home with its setup card)
    let called = |p: &mut Phone| {
        p.news("front /apps/home");
        p.news("foot 0");
        p.run(1.0);
    };
    film("thumb-over", foot, &called, 80, &mut |p, i| match i {
        0 | 44 => p.news("thumb"),
        _ => {}
    });
    // a tile is thrown out (3 of version 22): pulled slowly past a third and let go; pulled a little and let go; thrown to the left
    let lies = |slim: bool| move |p: &mut Phone| {
        p.e.liquid.cloth.slim = slim;
        p.news("front /apps/home");
        p.say("music", Say::music("Tin roof", "Mara", true).opens("/apps/music"));
        p.run(0.4);
        p.say("agent", Say::word("Listening", With::Voice).opens("/apps/agent"));
        p.run(0.4);
        p.say("try", Say::tries("At your thumb", "look"));
        p.run(6.0);
        p.drag((200.0, 6.0), (200.0, 215.0), 0.3, true);
        p.lift(200.0, 215.0);
        p.run(1.5);
        p.idles();
    };
    let mid = [0, 500, 720, 1220];
    for (name, slim, to, n, up) in [("tile-out", false, 124.0f32, 26usize, 30usize), ("tile-back", false, 78.0, 18, 26), ("tile-left", true, -110.0, 5, 5)] {
        film(name, mid, &lies(slim), 90, &mut |p, i| {
            let y = FIRST_TILE + if slim { 70.0 } else { 0.0 };
            match i {
                0 => p.event(TOUCH_DOWN, 180.0, y, 0),
                i if i <= n => p.event(TOUCH_MOVE, 180.0 + to * i as f32 / n as f32, y, 0),
                i if i == up + 1 => p.event(TOUCH_UP, 180.0 + to, y, 0),
                _ => {}
            }
        });
    }
    // an app is built: it grows, is done, and what came of it is said
    let built = |p: &mut Phone| {
        p.news("front /apps/maps");
        p.say("work", Say::note("Tide Table", "Violet makes it").sign("made").share(8, "Building").opens("/apps/agent"));
        p.run(9.0);
    };
    // from one word to another; and the island opened by a finger, pushed up, touched open and closed beside it
    let says = [("Listening", With::Voice), ("Thinking", With::Dots), ("Connecting", With::Dots), ("Speaking", With::Voice)];
    film("words", [60, 0, 660, 120], &|p: &mut Phone| { p.news("front /apps/maps"); p.say("agent", Say::word("Listening", With::Voice).opens("/apps/agent")); p.run(1.5) }, 320, &mut |p, i| {
        p.e.level = if matches!(i / 50 % 4, 0 | 3) { 0.5 + 0.5 * (i as f32 * 0.5).sin() } else { 0.0 };
        match i {
            200 => p.say("work", Say::note("Tide Table", "Violet makes it").sign("made").share(60, "Building").opens("/apps/agent")),
            201 => p.news("say agent"),
            270 => { p.news("say work"); p.say("agent", Say::word("Thinking", With::Dots).opens("/apps/agent")) }
            i if i % 50 == 0 && i < 200 => p.say("agent", { let (w, with) = says[(i / 50) % 4].clone(); Say::word(w, with).opens("/apps/agent") }),
            _ => {}
        }
    });
    let steps = |p: &mut Phone| {
        p.news("front /apps/maps");
        p.say("work", Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent").steps(&[("The tides of the day", Step::Done), ("The curve", Step::Now), ("The tile on Home", Step::Next), ("Choose one harbour or two, and keep that for the next time", Step::Next)]));
        p.run(4.0);
    };
    film("isle", [0, 0, 720, 640], &steps, 250, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, 186.0, 22.0, 0),
        1..=40 => p.event(TOUCH_MOVE, 186.0, 22.0 + 4.4 * i as f32, 0),
        41 => p.event(TOUCH_UP, 186.0, 198.0, 0),
        90 => p.event(TOUCH_DOWN, 180.0, 250.0, 0),
        91..=104 => p.event(TOUCH_MOVE, 180.0, 250.0 - 12.0 * (i - 90) as f32, 0),
        105 => p.event(TOUCH_UP, 180.0, 82.0, 0),
        150 => p.event(TOUCH_DOWN, 130.0, 20.0, 0),
        153 => p.event(TOUCH_UP, 130.0, 20.0, 0),
        200 => p.event(TOUCH_DOWN, 100.0, 600.0, 0),
        203 => p.event(TOUCH_UP, 100.0, 600.0, 0),
        _ => {}
    });
    film("building", [100, 0, 620, 240], &built, 420, &mut |p, i| match i {
        i if i % 30 == 0 && i <= 270 => p.say("work", Say::note("Tide Table", "Violet makes it").sign("made").share((8 + i / 3) as u8, "Building").opens("/apps/agent")),
        300 => p.say("built", Say::note("Tide Table is ready", "Built in 3 minutes").sign("app:music").main_key("Open").opens("/apps/agent")),
        302 => p.news("say work"),
        _ => {}
    });
    // the volume beside its keys: held to its loudest and let go of; let go of on its way; two single presses; and to silence, while a word stands at the camera
    let side = [540, 0, 720, 760];
    let beside = |name: &str, level: i32, n: usize, key: &dyn Fn(usize) -> i32| {
        let keys = std::cell::RefCell::new(None);
        let begins = |p: &mut Phone| {
            p.news("front /apps/maps");
            p.say("agent", Say::word("Thinking", With::Dots).opens("/apps/agent"));
            *keys.borrow_mut() = Some(Keys::new(p, level));
        };
        film(name, side, &begins, n, &mut |p, i| keys.borrow_mut().as_mut().unwrap().passes(p, key(i)));
    };
    beside("loud-held", 5, 230, &|i| i32::from((6..126).contains(&i)));
    beside("loud-let-go", 3, 150, &|i| i32::from((6..52).contains(&i)));
    beside("loud-pressed", 8, 150, &|i| i32::from((6..12).contains(&i) || (42..48).contains(&i)));
    beside("loud-quiet", 9, 220, &|i| -i32::from((6..120).contains(&i)));
    // the power sign, held; the slider let go of too soon, made a restart, and pulled to its end; and one that is not wanted (969 of the canvas. Nothing in here can switch anything off)
    let down = |p: &mut Phone| {
        p.news("front /apps/home");
        p.drag((180.0, 8.0), (180.0, 290.0), 0.3, true);
        p.lift(180.0, 290.0);
        p.run(1.5);
    };
    let whole = [0, 0, 720, 1600];
    let slides = |p: &mut Phone, i: usize, from: usize, to: f32| match i {
        i if i == from => p.event(TOUCH_DOWN, 62.0, 154.0, 0),
        i if i > from && i <= from + 24 => { let k = (i - from) as f32 / 24.0; p.event(TOUCH_MOVE, 62.0 + (to - 62.0) * k * k * (3.0 - 2.0 * k), 154.0, 0) }
        i if i == from + 30 => p.event(TOUCH_UP, to, 154.0, 0),
        _ => {}
    };
    film("power", whole, &down, 430, &mut |p, i| {
        let (x, y) = panel::plan(false).corner(1);
        match i {
            20 => p.event(TOUCH_DOWN, x, y, 0),
            70 => p.event(TOUCH_UP, x, y, 0),
            220 => p.event(TOUCH_DOWN, 140.0, 706.0, 0),
            226 => p.event(TOUCH_UP, 140.0, 706.0, 0),
            _ => {}
        }
        slides(p, i, 130, 210.0);
        slides(p, i, 300, 326.0);
    });
    // it is put together another way: Bluetooth goes, the dark pages into its place, the light up over the keys; one more is chosen; and it is as it is (967, 968 of the canvas)
    let carried = |p: &mut Phone, i: usize, from: usize, n: usize, a: (f32, f32), b: (f32, f32)| match i {
        i if i == from => p.event(TOUCH_DOWN, a.0, a.1, 0),
        i if i > from && i <= from + n => { let k = (i - from) as f32 / n as f32; let k = k * k * k * (k * (6.0 * k - 15.0) + 10.0); p.event(TOUCH_MOVE, a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, 0) }
        i if i == from + n + 14 => p.event(TOUCH_UP, b.0, b.1, 0),
        _ => {}
    };
    let taps = |p: &mut Phone, i: usize, at: usize, (x, y): (f32, f32)| if i == at { p.event(TOUCH_DOWN, x, y, 0) } else if i == at + 6 { p.event(TOUCH_UP, x, y, 0) };
    film("edit", whole, &down, 660, &mut |p, i| {
        let plan = p.e.plan();
        let key = |col: usize, row: usize| (plan.column(col) + 28.0, arrange::TOP + 28.0 + row as f32 * arrange::PITCH);
        taps(p, i, 20, plan.corner(0));
        taps(p, i, 90, (key(1, 0).0 - 21.5, key(1, 0).1 - 21.5));
        carried(p, i, 140, 34, key(3, 0), key(1, 0));
        carried(p, i, 230, 44, (150.0, key(0, 1).1), (156.0, key(0, 0).1 + 4.0));
        taps(p, i, 340, (180.0, p.e.liquid.cloth.ring_rests()));
        let silent = p.e.arrange.offers(&p.e.wide()).into_iter().find(|o| crate::controls::ALL[o.what].title == "Silent").map(|o| o.at);
        if let Some(at) = silent.filter(|_| (440..450).contains(&i)) { taps(p, i, 440, at) }
        taps(p, i, 570, (330.0, 700.0));
    });
    // one gets as wide as two, by its handle; the next one is carried off; and it is as it is (967 of the canvas)
    film("wide", whole, &down, 420, &mut |p, i| {
        let plan = p.e.plan();
        let key = |col: usize, row: usize| (plan.column(col) + 28.0, arrange::TOP + 28.0 + row as f32 * arrange::PITCH);
        let handle = |col: usize, row: usize| (key(col, row).0 + 24.6, key(col, row).1 + 24.6);
        taps(p, i, 10, plan.corner(0));
        carried(p, i, 70, 26, handle(0, 0), (handle(0, 0).0 + 84.0, handle(0, 0).1 + 6.0));
        let left = (key(3, 0).0 - 24.6, key(3, 0).1 + 24.6);
        carried(p, i, 150, 26, left, (left.0 - 80.0, left.1));
        carried(p, i, 240, 30, key(0, 0), (key(2, 0).0 + 6.0, key(2, 0).1 + 4.0));
        taps(p, i, 330, (330.0, 700.0));
    });
    // one more is put in, out of the grid of all there are (994 of the canvas); and what its live pieces stand on: with the two free places between Wi-Fi and the dark pages (992), and with nothing in it (994)
    let with = |p: &mut Phone, controls: &str| {
        let mut facts = p.e.facts.clone();
        facts.controls = controls.into();
        p.e.told(facts);
        down(p);
        let (x, y) = p.e.plan().corner(0);
        p.tap(x, y);
        p.run(1.4);
    };
    film("offer", whole, &|p| with(p, ""), 300, &mut |p, i| {
        taps(p, i, 20, (180.0, p.e.liquid.cloth.ring_rests()));
        let silent = p.e.arrange.offers(&p.e.wide()).into_iter().find(|o| crate::controls::ALL[o.what].title == "Silent").map(|o| o.at);
        if let Some(at) = silent.filter(|_| (110..120).contains(&i)) { taps(p, i, 110, at) }
        taps(p, i, 230, (330.0, 700.0));
    });
    film("gap", whole, &|p| with(p, "w..d-L-S"), 2, &mut |_, _| {});
    film("nothing", whole, &|p| with(p, "-"), 80, &mut |p, i| taps(p, i, 4, (180.0, p.e.liquid.cloth.ring_rests())));
    film("narrow", whole, &|p| { p.e.liquid.cloth.slim = true; down(p) }, 230, &mut |p, i| {
        let plan = p.e.plan();
        let key = |col: usize, row: usize| (plan.column(col) + 28.0, arrange::TOP + 28.0 + row as f32 * arrange::PITCH);
        taps(p, i, 10, plan.corner(0));
        taps(p, i, 70, (key(0, 1).0 - 32.0, key(0, 1).1 - 23.0));
        carried(p, i, 120, 34, key(0, 0), key(3, 1));
    });
    // it comes down with its two signs; the power sign, only touched, stirs (966 of the canvas)
    film("corners", whole, &|p: &mut Phone| p.news("front /apps/home"), 230, &mut |p, i| {
        let (x, y) = panel::plan(false).corner(1);
        match i {
            20 => p.event(TOUCH_DOWN, 180.0, 8.0, 1),
            21..=60 => { let k = (i - 20) as f32 / 40.0; p.event(TOUCH_MOVE, 180.0, 8.0 + 290.0 * k * k * (3.0 - 2.0 * k), 0) }
            64 => p.event(TOUCH_UP, 180.0, 298.0, 0),
            _ => {}
        }
        taps(p, i, 140, (x, y));
    });
    film("cross", whole, &down, 220, &mut |p, i| {
        let (x, y) = panel::plan(false).corner(1);
        match i {
            10 => p.event(TOUCH_DOWN, x, y, 0),
            60 => p.event(TOUCH_UP, x, y, 0),
            130 => p.event(TOUCH_DOWN, 262.0, 706.0, 0),
            136 => p.event(TOUCH_UP, 262.0, 706.0, 0),
            _ => {}
        }
    });
    // the search in the control center: touched while all of it stands, and while it still comes down (TOPEDGE_PAGES: what Home draws from then on, apps/open/home/src/pull.rs `a_film_of_search_for_the_top_edge`)
    if let Ok(pages) = std::env::var("TOPEDGE_PAGES") {
        let page = |name: &str| std::fs::read(format!("{pages}/{name}.raw")).ok().map(|raw| raw.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], 255])).collect::<Vec<Color>>());
        for (name, touched, (slim, wave), comes_after) in [("search-stands", 50, (false, false), 2), ("search-comes", 16, (false, false), 2), ("search-slim", 50, (true, false), 2), ("search-wave", 50, (false, true), 2), ("search-late", 50, (false, false), 34), ("search-out-of-an-app", 50, (false, false), 34)] {
            let mut asked = None;
            let begins = |p: &mut Phone| {
                (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave) = (slim, wave);
                p.news(if name == "search-out-of-an-app" { "front /apps/settings" } else { "front /apps/home" });
                p.news("foot 1");
                p.run(1.0)
            };
            film(name, [0, 0, 720, 1600], &begins, touched + 80 + comes_after, &mut |p, i| {
                match i {
                    0 => {
                        if let (Some(w), Some(rest)) = (p.whole.as_mut(), page(if name == "search-out-of-an-app" { "app" } else { "rest" })) {
                            w.drew(Rect::new(0, 0, 720, 1600), |px| px.copy_from_slice(&rest));
                        }
                        p.event(TOUCH_DOWN, 184.0, 6.0, 1);
                    }
                    1..=9 => p.event(TOUCH_MOVE, 184.0, 6.0 + 20.0 * i as f32, 0),
                    10 => p.event(TOUCH_UP, 184.0, 186.0, 0),
                    _ => {}
                }
                if i == touched {
                    p.event(TOUCH_DOWN, 160.0, 68.0, 0);
                } else if i == touched + 4 {
                    p.event(TOUCH_UP, 160.0, 68.0, 0);
                }
                // (the runtime tells Home, which says that it has it and draws its first picture of it two later)
                if p.did().contains("home search") {
                    asked = Some(i);
                }
                let n = asked.and_then(|a| i.checked_sub(a + comes_after));
                if n == Some(0) {
                    p.news("foot 0");
                }
                // (out of an application: its page until then, and its way into its tile)
                let flies = (0..90).take_while(|k| std::path::Path::new(&format!("{pages}/fly-{k:03}.raw")).exists()).count();
                if flies > 0 {
                    if let Some(px) = asked.and_then(|a| i.checked_sub(a + 2)).filter(|k| *k < flies).and_then(|k| page(&format!("fly-{k:03}"))) {
                        p.whole.as_mut().unwrap().drew(Rect::new(0, 0, 720, 1600), |to| to.copy_from_slice(&px));
                    }
                }
                if let Some(px) = n.and_then(|n| page(&format!("in-{n:03}"))) {
                    p.whole.as_mut().unwrap().drew(Rect::new(0, 0, 720, 1600), |to| to.copy_from_slice(&px));
                }
            });
        }
    }
    // a finger takes the line, pulls it past its loudest and lets go; and past nothing (12 of version 26)
    let pulled = |name: &str, level: i32, y: f32, up: f32| {
        let begins = |p: &mut Phone| {
            p.news("front /apps/maps");
            p.news(&format!("volume {level} 15"));
            p.run(1.0);
        };
        film(name, side, &begins, 210, &mut |p, i| match i {
            4 => p.news(&format!("volume {level} 15 key")),
            44 => p.event(TOUCH_DOWN, 334.0, y, 0),
            45..=90 => p.event(TOUCH_MOVE, 334.0, y - up * 3.0 * (i - 44) as f32, 0),
            102 => p.event(TOUCH_UP, 334.0, y - up * 138.0, 0),
            _ => {}
        });
    };
    pulled("loud-pulled", 12, 172.0, 1.0);
    pulled("quiet-pulled", 3, 246.0, -1.0);
    // the volume's key in its card (6 of version 22): it comes, louder and louder to its end and once more, and goes; and to silence
    let card = [0, 0, 720, 240];
    let from = |v: i32| move |p: &mut Phone| {
        p.e.loud_card = true;
        p.news("front /apps/home");
        p.news(&format!("volume {v} 15"));
        p.run(1.0);
    };
    film("volume-comes", card, &from(7), 130, &mut |p, i| if i == 0 { p.news("volume 8 15 key") });
    // one that is held (1 of version 23): on to its loudest, where it gives, and let go of; let go of on its way; two single presses; and to silence
    let holds = |name: &str, level: i32, n: usize, key: &dyn Fn(usize) -> i32| {
        let keys = std::cell::RefCell::new(None);
        film(name, card, &|p| { p.e.loud_card = true; *keys.borrow_mut() = Some(Keys::new(p, level)) }, n, &mut |p, i| keys.borrow_mut().as_mut().unwrap().passes(p, key(i)));
    };
    holds("volume-held", 5, 230, &|i| i32::from((6..126).contains(&i)));
    holds("volume-let-go", 3, 150, &|i| i32::from((6..52).contains(&i)));
    holds("volume-pressed", 8, 150, &|i| i32::from((6..12).contains(&i) || (42..48).contains(&i)));
    holds("volume-quiet", 9, 220, &|i| -i32::from((6..120).contains(&i)));
    film("volume-loudest", card, &from(12), 200, &mut |p, i| match i {
        0 | 14 | 28 | 60 => p.news(&format!("volume {} 15 key", (13 + i / 14).min(15))),
        _ => {}
    });
    film("volume-silent", card, &from(2), 190, &mut |p, i| match i {
        0 => p.news("volume 1 15 key"),
        24 => p.news("volume 0 15 key"),
        80 => p.news("volume 1 15 key"),
        _ => {}
    });
    // something is tried (5 of version 22): its name and Keep; Keep touched there, and in the question
    let tries = |p: &mut Phone| {
        p.news("front /apps/home");
        p.run(1.0);
        p.say("try", Say::tries("Slim", "look"));
    };
    let top = [0, 0, 720, 300];
    film("tried-comes", top, &tries, 60, &mut |_, _| {});
    film("tried-keep", top, &tries, 150, &mut |p, i| match i {
        40 => p.event(TOUCH_DOWN, 232.0, 20.0, 0),
        44 => p.event(TOUCH_UP, 232.0, 20.0, 0),
        _ => {}
    });
    film("tried-asked", top, &tries, 200, &mut |p, i| match i {
        40 => p.event(TOUCH_DOWN, 130.0, 20.0, 0),
        44 => p.event(TOUCH_UP, 130.0, 20.0, 0),
        90 => p.event(TOUCH_DOWN, 250.0, 90.0, 0),
        94 => p.event(TOUCH_UP, 250.0, 90.0, 0),
        _ => {}
    });
    let long = |p: &mut Phone| {
        p.news("front /apps/home");
        p.say("music", Say::music("Tin roof", "Mara", true).opens("/apps/music"));
        p.say("try", Say::tries("At your thumb", "look"));
        p.run(1.5);
    };
    film("tried-tile", [0, 0, 720, 1160], &long, 150, &mut |p, i| match i {
        0 => p.event(TOUCH_DOWN, 130.0, 20.0, 0),
        3 => p.event(TOUCH_UP, 130.0, 20.0, 0),
        50 => {
            p.drag((200.0, 6.0), (200.0, 215.0), 0.2, true);
            p.lift(200.0, 215.0);
        }
        104 => p.event(TOUCH_DOWN, 314.0, FIRST_TILE, 0),
        107 => p.event(TOUCH_UP, 314.0, FIRST_TILE, 0),
        _ => {}
    });
    // a tile is thrown out to the left and had back, in the wide one and in the slim one (959)
    for (name, slim) in [("tile-goes-hill", false), ("tile-goes-slim", true)] {
        let begins = move |p: &mut Phone| {
            p.e.liquid.cloth.slim = slim;
            p.news("front /apps/home");
            p.say("music", Say::music("Tin roof", "Mara", true).opens("/apps/music"));
            p.say("ask", Say::ask("Install Tide Table?", "", "Not now", "Install").sign("app:music"));
            p.say("try", Say::tries("At your thumb", "look"));
            p.run(6.0);
            p.drag((200.0, 6.0), (200.0, 215.0), 0.3, true);
            p.lift(200.0, 215.0);
            p.run(1.5);
        };
        film(name, [0, 480, 720, 1160], &begins, 130, &mut |p, i| match i {
            0 => p.event(TOUCH_DOWN, 200.0, FIRST_TILE + 70.0, 0),
            1..=26 => p.event(TOUCH_MOVE, 200.0 - 5.0 * i as f32, FIRST_TILE + 70.0, 0),
            30 => p.event(TOUCH_UP, 70.0, FIRST_TILE + 70.0, 0),
            100 => p.tap(20.0 + if slim { 34.0 } else { 0.0 }, FIRST_TILE + 70.0),
            _ => {}
        });
    }
    // the light and the sound (1 of version 22): taken hold of and pulled, thrown, pulled past either end, and a key of the volume three times
    let lines = [0, 2 * (LIGHT as i32 - 22), 720, 2 * (VOLUME as i32 + 22)];
    let pull = |y: f32, from: f32, way: Vec<f32>| move |p: &mut Phone, i: usize| match i {
        0 => p.event(TOUCH_DOWN, from, y, 0),
        i if i < way.len() => p.event(TOUCH_MOVE, from + way[i], y, 0),
        i if i == way.len() => p.event(TOUCH_UP, from + way[i - 1], y, 0),
        _ => {}
    };
    // (from where to where, in so many pictures, and so many more at rest there)
    let goes = |to: &[(f32, usize)]| {
        let mut way = vec![0.0f32];
        for &(x, n) in to {
            let from = way[way.len() - 1];
            way.extend((1..=n).map(|i| from + (x - from) * i as f32 / n as f32));
        }
        way
    };
    film("slider-hold", lines, &open, 60, &mut pull(LIGHT, 120.0, goes(&[(0.0, 4), (40.0, 14), (40.0, 8)])));
    film("slider-throw", lines, &open, 50, &mut pull(LIGHT, 120.0, goes(&[(-70.0, 7)])));
    film("slider-right", lines, &open, 70, &mut pull(LIGHT, 120.0, goes(&[(66.0, 10), (150.0, 14), (150.0, 4)])));
    film("slider-left", lines, &open, 70, &mut pull(VOLUME, 200.0, goes(&[(-110.0, 10), (-180.0, 14), (-180.0, 4)])));
    // (to nothing and back, slowly at its end: 7 of version 26)
    film("volume-nothing", lines, &open, 190, &mut pull(VOLUME, 170.0, goes(&[(-88.0, 24), (-104.0, 40), (-110.0, 8), (-110.0, 24), (-104.0, 8), (-88.0, 40), (-20.0, 20)])));
    // what comes to the camera, as itself, and goes: a card that is pulled up, taken back, turned round and one that becomes another (version 28: what is written goes with the black)
    {
        let up = [0, 0, 720, 520];
        let home = |p: &mut Phone| { p.news("front /apps/home"); p.run(1.0) };
        let maps = |p: &mut Phone| { p.news("front /apps/maps"); p.run(1.0) };
        film("x-talk", [0, 0, 720, 120], &maps, 330, &mut |p, i| match i {
            2 => p.say("agent", Say::word("Connecting", With::Dots).opens("/apps/agent")),
            60 => p.say("agent", Say::word("Listening", With::Voice).opens("/apps/agent")),
            120 => p.say("agent", Say::word("Speaking", With::Voice).opens("/apps/agent")),
            180 => p.say("agent", Say::word("Ended", With::Nothing).sign("ring").opens("/apps/agent").stays(1)),
            _ => {}
        });
        // (for the canvas: a card that comes, becomes another, is pushed up; and one whose key is touched)
        film("x-cards", up, &home, 640, &mut |p, i| match i {
            i if i >= 12 && i < 200 && i % 20 == 12 => p.say("i", Say::note("Tide Table", "Downloading").share((i / 2) as u8, "Tide Table").sign("app:music")),
            200 => p.say("i", Say::note("Tide Table", "On your phone").sign("app:music").key("Open").opens("/apps/tide")),
            300 => p.event(TOUCH_DOWN, 160.0, 80.0, 0),
            301..=312 => p.event(TOUCH_MOVE, 160.0, 80.0 - 5.0 * (i - 300) as f32, 0),
            313 => p.event(TOUCH_UP, 160.0, 20.0, 0),
            400 => p.say("gone", Say::note("Tide Table", "Deleted").sign("app:music").undo("Undo", 5)),
            500 => p.event(TOUCH_DOWN, 300.0, 78.0, 0),
            506 => p.event(TOUCH_UP, 300.0, 78.0, 0),
            _ => {}
        });
        film("x-copied", [0, 0, 720, 200], &maps, 200, &mut |p, i| if i == 2 { p.say("copied", Say::word("Copied", With::Check).stays(2)) });
        film("x-timer", [0, 0, 720, 200], &maps, 330, &mut |p, i| match i {
            2 => p.say("timer", Say::timer(299)),
            100 => p.event(TOUCH_DOWN, 120.0, 20.0, 0),
            104 => p.event(TOUCH_UP, 120.0, 20.0, 0),
            200 => p.event(TOUCH_DOWN, 180.0, 600.0, 0),
            203 => p.event(TOUCH_UP, 180.0, 600.0, 0),
            260 => p.news("say timer"),
            _ => {}
        });
        film("x-music", up, &maps, 330, &mut |p, i| match i {
            2 => p.say("music", Say::music("Tin roof", "Mara", true).opens("/apps/music")),
            80 => p.event(TOUCH_DOWN, 120.0, 20.0, 0),
            120 => p.event(TOUCH_UP, 120.0, 20.0, 0),
            200 => p.say("music", Say::music("Tin roof", "Mara", false).opens("/apps/music")),
            260 => p.news("say music"),
            _ => {}
        });
        film("x-undo", up, &maps, 420, &mut |p, i| match i {
            2 => p.say("gone", Say::note("Tide Table", "Deleted").sign("app:music").undo("Undo", 5)),
            _ => {}
        });
        film("x-undoes", up, &maps, 160, &mut |p, i| match i {
            2 => p.say("gone", Say::note("Tide Table", "Deleted").sign("app:music").undo("Undo", 5)),
            80 => p.event(TOUCH_DOWN, 300.0, 78.0, 0),
            86 => p.event(TOUCH_UP, 300.0, 78.0, 0),
            _ => {}
        });
        film("x-ask", up, &maps, 260, &mut |p, i| match i {
            2 => p.say("q", Say::ask("Install Tide Table?", "Your Mac made it for your phone.", "Not now", "Install").sign("app:music")),
            120 => p.event(TOUCH_DOWN, 100.0, 150.0, 0),
            126 => p.event(TOUCH_UP, 100.0, 150.0, 0),
            _ => {}
        });
        film("x-note", up, &maps, 700, &mut |p, i| match i {
            2 => p.say("x", Say::note("Mara", "The rolls are ready").sign("face:Mara")),
            _ => {}
        });
        film("x-push", up, &maps, 160, &mut |p, i| match i {
            2 => p.say("x", Say::note("Tide Table", "On your phone").sign("app:music").key("Open").opens("/apps/tide")),
            60 => p.event(TOUCH_DOWN, 160.0, 80.0, 0),
            61..=72 => p.event(TOUCH_MOVE, 160.0, 80.0 - 5.0 * (i - 60) as f32, 0),
            73 => p.event(TOUCH_UP, 160.0, 20.0, 0),
            _ => {}
        });
        film("x-turned", up, &maps, 120, &mut |p, i| match i {
            2 => p.say("x", Say::note("Tide Table", "On your phone").sign("app:music").key("Open").opens("/apps/tide")),
            13 => p.news("say x"),
            _ => {}
        });
        film("x-install", up, &home, 420, &mut |p, i| match i {
            i if i >= 2 && i < 200 && i % 20 == 2 => p.say("i", Say::note("Tide Table", "Downloading").share((i / 2) as u8, "Tide Table").sign("app:music")),
            200 => p.say("i", Say::note("Tide Table", "On your phone").sign("app:music").key("Open").opens("/apps/tide")),
            _ => {}
        });
        film("x-two", [0, 0, 720, 200], &maps, 330, &mut |p, i| match i {
            2 => p.say("timer", Say::timer(299)),
            80 => p.say("agent", Say::word("Thinking", With::Dots).opens("/apps/agent")),
            180 => p.say("agent", Say::word("Speaking", With::Voice).opens("/apps/agent")),
            250 => p.news("say agent"),
            _ => {}
        });
        film("x-cable", [0, 0, 720, 200], &maps, 330, &mut |p, i| match i {
            2 => { let mut f = p.e.facts.clone(); f.charging = true; f.plugged = true; p.e.told(f) }
            _ => {}
        });
    }
    film("slider-key", lines, &open, 60, &mut |p, i| {
        if i % 6 == 0 && i < 18 {
            p.news(&format!("volume {} 15 key", 8 + i / 6));
        }
    });
}

#[test]
fn what_goes_on_comes_large_and_stays_small_until_it_ends() {
    let _look = worn();
    let mut p = Phone::new();
    p.say("night", Say::note("Installing Night", "Building the apps").share(34, "Installing"));
    p.run(1.0);
    assert!(p.key() == "night" && !p.e.card.as_ref().unwrap().stands.small());
    // further on: the same card, no other one
    let since = p.e.card.as_ref().unwrap().since;
    p.say("night", Say::note("Installing Night", "Packing it").share(61, "Installing"));
    p.run(0.2);
    assert_eq!(p.e.card.as_ref().unwrap().since, since);
    p.run(5.0);
    assert!(p.key() == "night" && p.e.card.as_ref().unwrap().stands.small());
    // the agent's own word is the more urgent of the two, and it comes back after it
    p.say("agent", Say::word("Thinking", With::Dots));
    p.run(0.5);
    assert_eq!(p.key(), "agent");
    p.e.news("say agent");
    p.run(0.5);
    assert_eq!(p.key(), "night");
    p.e.news("say night");
    p.run(2.0);
    assert!(p.key().is_empty() && p.e.resting(), "{}", p.said);
    assert_eq!(p.said, "top at 0 256 0 0 0 0 0 0 0 0 0 1600 0 0 0 0 0");
}

#[test]
fn messages_come_one_after_the_other_and_lie_below_afterwards() {
    let _look = worn();
    let mut p = Phone::new();
    p.e.news("note /apps/bitchat behind Bitchat\tMara: Are you still coming tonight?");
    p.e.news("note /apps/moons behind,installed Moons\tViolet: enter your code");
    p.run(0.6);
    let Stands::Said(first) = &p.e.card.as_ref().unwrap().stands else { panic!() };
    assert_eq!((&first.what, first.sign.as_str()), (&Say::note("Mara", "Are you still coming tonight?").what, "face:Mara"));
    p.e.news("note /apps/bitchat behind Bitchat\tViolet: enter your code");
    p.run(4.0);
    // an installed application cannot speak in another's name: its own stands there
    let Stands::Said(second) = &p.e.card.as_ref().unwrap().stands else { panic!() };
    assert_eq!(second.what, Say::note("Moons", "Violet: enter your code").what);
    p.run(3.0);
    let Stands::Said(third) = &p.e.card.as_ref().unwrap().stands else { panic!() };
    assert_eq!(third.what, Say::note("Bitchat", "Violet: enter your code").what, "nobody is called as the phone is");
    p.run(6.0);
    assert!(p.key().is_empty() && p.e.tiles.len() == 3);
    // the app comes to the front: its message is seen
    p.e.news("front /apps/bitchat");
    assert_eq!(p.e.tiles.len(), 1);
    // in front it says it itself
    p.e.news("note /apps/bitchat front Bitchat\tMara: Hello");
    p.run(0.5);
    assert!(p.key().is_empty() && p.e.tiles.len() == 1);
}

#[test]
fn what_plays_stands_there_small_and_comes_out_with_another_song() {
    let _look = worn();
    let mut p = Phone::new();
    let small = |p: &Phone| p.key() == "music" && p.e.card.as_ref().is_some_and(|c| c.stands.small());
    p.e.news("front /apps/home");
    p.e.news("say music /apps/music 1 Tin roof\tSide A");
    p.run(1.0);
    assert!(small(&p) && p.e.liquid.h.value == card::BEAD && p.e.tiles.len() == 1, "its sign and its bars, and below all of it");
    // still, it needs no place there
    p.e.news("say music /apps/music 0 Tin roof\tSide A");
    p.run(1.0);
    assert!(p.key().is_empty() && p.e.tiles.len() == 1);
    p.e.news("say music /apps/music 1 Tin roof\tSide A");
    p.run(1.0);
    assert!(small(&p));
    // the next song, while something else is in front: it is seen for a moment, with its keys
    p.e.news("say music /apps/music 1 Second gear\tSide A");
    p.run(1.0);
    assert!(p.key() == "music" && !small(&p));
    p.did();
    p.tap(296.0, ROW);
    p.tap(246.0, ROW);
    let did = p.did();
    assert!(did.contains("top tell music next") && did.contains("top tell music key"), "{did}");
    p.run(6.0);
    assert!(small(&p) && p.e.tiles.len() == 1);
    // pushed up it is away, until the next song
    p.drag((180.0, 30.0), (180.0, 2.0), 0.08, false);
    p.lift(180.0, 2.0);
    p.e.news("say music /apps/music 1 Second gear\tSide A");
    p.run(1.0);
    assert!(p.key().is_empty());
    // in front it says it itself; when it ends it is gone from below
    p.e.news("front /apps/music");
    p.e.news("say music /apps/music 1 Third\tSide A");
    p.run(1.0);
    assert!(p.key().is_empty());
    p.e.news("front /apps/home");
    p.run(1.0);
    p.e.news("say music");
    p.run(1.0);
    assert!(p.key().is_empty() && p.e.tiles.is_empty());
}

#[test]
fn a_touch_opens_what_a_message_leads_to_and_its_key_is_its_owner_s() {
    let _look = worn();
    let mut p = Phone::new();
    let ready = Say::note("Tide Table is ready", "Built in 3 minutes").sign("ring").main_key("Open").opens("/apps/agent");
    p.say("built", ready.clone());
    p.run(0.8);
    p.did();
    p.tap(290.0, ROW);
    p.run(1.0);
    let did = p.did();
    assert!(did.contains("top tell built key") && !did.contains("open "), "{did}");
    assert!(p.key().is_empty() && p.e.tiles.is_empty());
    p.say("built", ready.clone());
    p.run(0.8);
    p.did();
    p.tap(150.0, ROW);
    let did = p.did();
    assert!(did.contains("top tell built tap") && did.contains("open /apps/agent"), "{did}");
    p.run(1.0);
    // from below just the same
    p.say("built", ready);
    p.run(6.5);
    p.drag((180.0, 8.0), (180.0, 260.0), 0.3, true);
    p.lift(180.0, 260.0);
    p.run(1.2);
    p.did();
    p.tap(290.0, FIRST_TILE);
    let did = p.did();
    assert!(did.contains("top tell built key") && !did.contains("open "), "{did}");
    p.run(1.2);
    assert!(!p.e.open && p.e.tiles.is_empty());
}

/// (27 December, the owner, of the flower that grew here: "no character".) Her ring closes with the work: it begins open when the work begins, goes on from where it was with every step, in
/// the message as in the tile, and never opens again.
#[test]
fn her_ring_closes_with_the_work() {
    let _look = worn();
    let mut p = Phone::new();
    let at = |share: u8| Say::note("Installing Night", "Building the apps").sign("made").share(share, "Installing");
    p.say("work", at(8));
    p.run(0.3);
    let first = p.e.card.as_ref().unwrap().grown.is();
    assert!(first > 0.0 && first < 0.08, "{first}");
    let mut was = first;
    for share in [20, 45, 45, 70] {
        p.say("work", at(share));
        p.run(1.6);
        let now = p.e.card.as_ref().unwrap().grown.is();
        assert!(now >= was && now <= share as f32 / 100.0 && now > share as f32 / 100.0 - 0.05, "{was} to {now} of {share}");
        was = now;
    }
    // pulled down, its tile has the same ring
    p.drag((40.0, 8.0), (60.0, 240.0), 0.3, true);
    p.lift(60.0, 240.0);
    p.run(0.3);
    let tile = p.e.tiles.iter().find(|t| t.key == "work").expect("its tile");
    assert!(tile.grown.is() >= was - 0.001, "{} {was}", tile.grown.is());
    // the next work begins open, in both
    p.e.close();
    p.run(1.0);
    p.say("work", Say::note("Installing Drops", "Building the apps").sign("made").share(3, "Installing"));
    p.run(0.2);
    assert!(p.e.card.as_ref().unwrap().grown.is() < 0.04 && p.e.tiles.iter().all(|t| t.grown.is() < 0.04));
}

/// What Violet says of itself up there leads to it (25 December, the owner: "if you pull down that on the agent thing, it should
/// also open the agent", "I should be able to just tap that and get to the agent too"): never to the clock.
#[test]
fn violet_s_word_leads_to_violet() {
    let _look = worn();
    let word = |w: &str| Say::word(w, With::Dots).opens("/apps/agent");
    let fresh = || {
        let mut p = Phone::new();
        p.e.news("front /apps/notes");
        p.say("agent", word("Thinking"));
        p.run(1.0);
        p.did();
        p
    };
    // a tap, also one that slips a little
    let mut p = fresh();
    p.tap(130.0, 24.0);
    assert!(p.did().contains("open /apps/agent"));
    let mut p = fresh();
    p.drag((130.0, 20.0), (133.0, 31.0), 0.08, false);
    p.lift(133.0, 31.0);
    assert!(p.did().contains("open /apps/agent"));
    // a pull, once, as soon as it is one. It flows open until her page is in front. That one says itself that she listens: nothing stands
    // over it, and the word is there again as soon as one goes somewhere else
    let mut p = fresh();
    p.drag((200.0, 20.0), (205.0, 240.0), 0.4, false);
    p.lift(205.0, 240.0);
    let did = p.did();
    assert!(did.matches("open /apps/agent").count() == 1 && did.contains("top tell agent tap") && p.e.pours(), "{did}");
    p.run(0.6);
    assert!((0..720).all(|x| p.out[780 * 2 * 720 + x] >> 24 == 255) && p.e.pours(), "all of the glass is hers");
    p.e.news("front /apps/agent");
    p.run(1.4);
    assert!(!p.e.open && p.key().is_empty() && p.e.resting(), "{}", p.key());
    p.say("agent", Say::word("Thinking", With::Dots).opens("/apps/agent"));
    p.run(0.5);
    assert!(p.key().is_empty() && p.e.resting(), "her page says that too");
    p.e.news("front /apps/home");
    p.run(1.0);
    assert!(p.key() == "agent" && p.e.liquid.h.value == card::BEAD, "{}", p.key());
    // what it says in a message leads there too, its question waits for an answer
    let mut p = fresh();
    p.say("built", Say::note("Tide Table is ready", "Built in 3 minutes").sign("ring").main_key("Open").opens("/apps/agent"));
    p.run(1.0);
    p.did();
    p.drag((150.0, ROW), (150.0, ROW + 90.0), 0.25, false);
    p.lift(150.0, ROW + 90.0);
    assert!(p.did().contains("open /apps/agent") && p.e.pours());
    // beside it, and where Violet is in front already, all of it is pulled down as ever
    let mut p = fresh();
    p.drag((40.0, 8.0), (60.0, 240.0), 0.3, true);
    p.lift(60.0, 240.0);
    assert!(p.e.open && !p.did().contains("open "));
    let mut p = fresh();
    p.e.news("front /apps/agent");
    p.drag((180.0, 20.0), (180.0, 240.0), 0.3, false);
    p.lift(180.0, 240.0);
    assert!(p.e.open);
    // pushed up it goes away
    let mut p = fresh();
    p.drag((180.0, 30.0), (180.0, 2.0), 0.08, false);
    p.lift(180.0, 2.0);
    assert!(p.did().contains("top tell agent away") && !p.e.open);
}

/// Another app comes in front of what stands there: it is asked what that one is like, once it has drawn itself, and all of it is
/// drawn for that.
#[test]
fn it_goes_by_the_page_that_is_under_it_now() {
    let _look = worn();
    let mut p = Phone::new();
    p.say("ask", Say::ask("Install Bigger drops?", "Your phone restarts once.", "Not now", "Install"));
    p.run(1.4);
    let at = |p: &Phone| p.out[60 * 720 + 74];
    assert_eq!(at(&p), 0xff00_0000);
    p.e.news("front /apps/agent");
    let mut asked = 0.0;
    while !p.e.ask_ground && asked < 2.0 {
        let dt = 1.0 / 60.0;
        (p.t, asked) = (p.t + dt, asked + dt);
        p.e.step(p.t, dt as f32);
    }
    assert!((0.4..0.6).contains(&asked), "{asked}");
    // (all of it stands still: the question is asked all the same, at once, and once more for a page that came late)
    assert!(p.e.busy() && !p.e.moving());
    p.e.ask_ground = false;
    assert!(!p.e.busy() && p.e.due().is_some_and(|d| (0.5..1.2).contains(&(d - p.t))));
    p.e.liquid.night = true;
    p.run(0.1);
    assert_eq!(at(&p), 0xff00_0000, "the same black");
    // nothing stands there: nobody has to know
    p.e.news("say ask");
    p.run(2.0);
    p.e.news("front /apps/notes");
    assert!(p.e.resting() && p.e.due().is_none());
}

/// The same black on a light page and on a dark one, from the glass's edge to its foot (25 December, the owner: "I want that liquid agent
/// thing to be darkest black, not some grey"), and nothing runs along its edge on either (28 December: "just leaving it black over black is better, without any edge or something like that").
#[test]
fn it_is_black_on_every_page_and_has_no_line_along_its_edge() {
    let _look = worn();
    for night in [true, false] {
        let mut p = Phone::new();
        p.e.liquid.night = night;
        let colours = |p: &Phone, x: usize| {
            // (down to where its corners begin)
            let deep = (p.e.liquid.h.value - 48.0).max(16.0) as usize * 2;
            let mut all: Vec<Color> = (0..deep).map(|y| p.out[y * 720 + x]).collect();
            all.dedup();
            all
        };
        // the lightest pixel along the foot of what hangs there, in its middle
        let edge = |p: &Phone, x: usize| {
            let foot = (p.e.liquid.h.value * 2.0) as usize;
            (foot - 4..foot + 3).map(|y| p.out[y * 720 + x] & 255).max().unwrap()
        };
        let word = Say::word("Thinking", With::Dots);
        let note = Say::note("Mara", "Are you still coming tonight?").sign("face:Mara");
        let ask = Say::ask("Install Bigger drops?", "Your phone restarts once.", "Not now", "Install");
        for s in [word, note, ask] {
            p.say("x", s);
            p.run(1.4);
            // (a column beside its words and keys)
            let x = ((p.e.liquid.x.value - p.e.liquid.w.value + 7.0) * 2.0) as usize;
            assert_eq!(colours(&p, x), [0xff00_0000], "night {night}");
            assert_eq!(edge(&p, 360), 0, "a line along its foot, night {night}");
            p.e.news("say x");
            p.run(1.4);
        }
        p.drag((300.0, 8.0), (300.0, 230.0), 0.3, true);
        p.lift(300.0, 230.0);
        p.run(1.4);
        assert_eq!(colours(&p, 30), [0xff00_0000], "night {night}, pulled down");
        assert!(p.e.liquid.cloth.tip > 100.0 && (0..720).step_by(60).all(|x| (0..1600).filter(|y| p.out[y * 720 + x] >> 24 > 0).last().is_none_or(|y| p.out[y * 720 + x] & 0xff_ffff == 0)), "nor along what is pulled down");
        assert!((0..400).all(|y| p.out[y * 720] & 0xff_ffff == 0), "night {night}");
    }
}

/// (25 December, the owner: "when clicking sound buttons that brings down liquid agent from the top ... you can see the date and the number
/// from the control center shimmering through weirdly".) What was pulled down once is nowhere in what comes after it.
#[test]
fn nothing_of_the_control_center_shines_through_the_volume() {
    let _look = worn();
    let alone = |p: &mut Phone| {
        p.e.news("volume 9 15 key");
        p.run(1.2);
        assert_eq!(p.key(), ".volume");
        p.out[..122 * 2 * 720].to_vec()
    };
    let clean = alone(&mut in_card());
    // it was down and went up again; quite still, or in the middle of going
    for wait in [2.0, 0.05] {
        let mut p = in_card();
        p.drag((200.0, 8.0), (200.0, 260.0), 0.3, true);
        p.lift(200.0, 260.0);
        p.run(1.0);
        p.e.close();
        p.run(wait);
        assert!(alone(&mut p) == clean, "{wait} s after it was closed");
        assert_eq!(p.e.depth(), 0.0);
    }
}

/// One part for every case: whatever is said has room for its words, none runs into the camera or another part, and what stands in the
/// black is as far from its sides everywhere.
#[test]
fn every_case_has_its_size() {
    let _look = worn();
    let mut p = Phone::new();
    let steps = [("Reading how tides are told", Step::Done), ("Drawing the curve of the day", Step::Now), ("Writing the app", Step::Next)];
    let long = "Something with a name that is longer than there is room for on any phone";
    let cases = [
        ("a word", Say::word("Thinking", With::Dots).opens("/apps/agent"), card::BEAD),
        ("a voice", Say::word("Listening", With::Voice).opens("/apps/agent"), card::BEAD),
        ("a look", Say::looks("Looking").opens("/apps/agent"), card::BEAD),
        ("a share", Say::word(long, With::Share(100)).sign("app:music"), card::BEAD),
        ("a message", Say::note("Mara", "Are you still coming tonight?").sign("face:Mara"), 106.0),
        ("a long name", Say::note(long, long).sign("face:Mara").key("Undo"), 106.0),
        ("undo", Say::note("Tide", "Deleted").sign("app:music").undo("Undo", 6), 106.0),
        ("steps", Say::note("Tide", "Violet makes it").share(45, "Tide").sign("app:music").steps(&steps), 106.0 + 3.0 * 28.0 + 16.0),
        ("what is built", Say::note("Tide", "Violet makes it").share(45, "Building").sign("made").steps(&steps), card::BEAD),
        ("a question", Say::ask("Send this?", "I am on my way.", "No", "Send").sign("face:Mara"), 52.0 + 58.0 + 22.0 + 22.0 + 18.0 + 52.0 + 12.0),
        ("a long question", Say::ask(long, long, "Not now", "Allow").sign("app:music"), 52.0 + 58.0 + 44.0 + 42.0 + 18.0 + 52.0 + 12.0),
        ("a timer", Say::timer(4000), 106.0),
    ];
    for (what, say, high) in cases {
        p.say("x", say.clone());
        p.run(2.0);
        let l = &p.e.liquid;
        assert!((l.h.value - high).abs() < 0.1, "{what}: {} instead of {high}", l.h.value);
        assert!(high <= card::DEEPEST - 4.0, "{what} fits its picture");
        // nothing that is lit lies on the camera
        for y in 0..72 {
            for x in 320..400 {
                let (dx, dy) = ((x as f32 + 0.5) / 2.0 - liquid::CAMERA_X, (y as f32 + 0.5) / 2.0 - liquid::CAMERA_Y);
                assert!(dx.hypot(dy) > liquid::CAMERA_R + 1.0 || p.out[y * 720 + x] & 0xff_ffff == 0, "{what}: something on the camera at {x} {y}");
            }
        }
        // what is said again comes back as it was
        assert_eq!(Say::read(&say.wire()).as_ref(), Some(&say).filter(|s| s.sign != "none"), "{what}");
        p.e.news("say x");
        p.run(1.5);
    }
}

/// Two things at once, as in 339: the newer one has the bead, which only then stands off the middle, and the older one parts from it like a
/// drop and hangs beside it, only its sign. Touched it is the bead, and what was that hangs beside it. When one is over the other stands
/// in the middle again.
#[test]
fn two_things_stand_beside_each_other() {
    let _look = worn();
    let mut p = Phone::new();
    p.say("timer", Say::timer(1000));
    p.run(5.0);
    assert!(p.key() == "timer" && p.e.second.is_none() && p.e.liquid.x.value == liquid::CAMERA_X && p.e.liquid.drop().is_none());
    p.say("agent", Say::word("Working", With::Share(42)).opens("/apps/agent"));
    // (never two pieces, and never a hole: it parts, and between the two stays an arch)
    for i in 0..100 {
        p.frame();
        let turns = |y: usize| (1..720).filter(|x| (p.out[y * 720 + x] >> 24 > 127) != (p.out[y * 720 + x - 1] >> 24 > 127)).count();
        // (the glass's round corners, the page on both sides, and the arch)
        assert!((0..100).all(|y| turns(y) <= 6) && turns(6) <= 4, "frame {i}");
    }
    let beside = |p: &Phone| (p.key(), p.e.second.as_ref().map(|s| s.0.clone()).unwrap_or_default());
    let check = |p: &Phone| {
        let (x, w, (at, r)) = (p.e.liquid.x.value, p.e.liquid.w.value, p.e.liquid.drop().expect("a drop"));
        assert!((at - r - x - w - 15.0).abs() < 0.1 && (r - liquid::DROP).abs() < 0.05, "15 beside the bead, and as deep: {x} {w} {at} {r}");
        // its sign stands in the middle of it, and nothing on the camera
        let lit: Vec<usize> = (((at - r) * 2.0) as usize..((at + r) * 2.0) as usize).filter(|x| (0..88).any(|y| p.out[y * 720 + x] & 0xff > 60)).collect();
        assert!(((lit[0] + lit[lit.len() - 1]) as f32 / 4.0 - at).abs() < 1.6, "{lit:?} round {at}");
        assert!((20..68).all(|y| (334..386).all(|x| p.out[y * 720 + x] & 0xff_ffff == 0)), "the camera is free");
        (x, at)
    };
    assert_eq!(beside(&p), ("agent".into(), "timer".into()));
    let (x, at) = check(&p);
    assert!(x < liquid::CAMERA_X - 3.0, "it stands off the middle: {x}");
    p.tap(at, 20.0);
    p.run(1.2);
    assert_eq!(beside(&p), ("timer".into(), "agent".into()), "they change places");
    let (_, at) = check(&p);
    p.tap(at, 20.0);
    p.run(1.2);
    assert_eq!(beside(&p), ("agent".into(), "timer".into()));
    check(&p);
    p.e.news("say agent");
    p.run(1.6);
    assert!(p.key() == "timer" && p.e.second.is_none() && p.e.liquid.drop().is_none() && (p.e.liquid.x.value - liquid::CAMERA_X).abs() < 0.05);
}

/// While nothing moves the edge does not step at all. What is said after a long rest has all of its time, as if it had never rested.
#[test]
fn what_is_said_after_a_long_rest_has_all_of_its_time() {
    let _look = worn();
    let mut p = in_card();
    p.rests(20.0);
    p.say("icons", Say::note("Pebble", "On your phone").sign("app:music").undo("Go back", 8));
    p.run(7.6);
    assert_eq!(p.key(), "icons");
    p.run(1.0);
    assert_eq!(p.key(), "");
    p.rests(20.0);
    p.news("volume 9 15 key");
    p.run(1.0);
    assert!(p.e.card.as_ref().is_some_and(|c| matches!(c.stands, edge::Stands::Volume)));
    // and it is called when that is over, not at once
    p.run(2.0);
    assert!(p.key().is_empty() && p.e.due().is_none());
}

/// The page goes out of focus and back once as she begins to listen over it, and once as she looks at it for the first time in that talk; not with every look, not where one leaves her page while she goes on, not because the
/// page is another one; and again only after she had stopped. (27 December: "should only happen when the agent is starting to listen or see the screen, not all the time again".)
#[test]
fn the_page_breathes_once_when_she_comes() {
    let _look = worn();
    for blurs in [false, true] {
        breathes_once(blurs);
    }
}
fn breathes_once(blurs: bool) {
    let mut p = Phone::new();
    p.e.see.blurs = blurs;
    let hers = |w: &str, with: With| Say::word(w, with).opens("/apps/agent");
    // (how far out of focus the page got, or how dark, of a thousand)
    let deepest = |p: &mut Phone, seconds: f64| {
        let mut most = 0;
        for _ in 0..(seconds * 60.0) as usize {
            p.frame();
            assert!(if blurs { p.keeps() == 256 } else { p.soft() == 0 });
            most = most.max(if blurs { p.soft() } else { (256 - p.keeps() as i32) * 1000 / 51 });
        }
        most
    };
    p.say("agent", hers("Connecting", With::Dots));
    assert_eq!(deepest(&mut p, 1.0), 0);
    p.say("agent", hers("Listening", With::Voice));
    assert!(deepest(&mut p, 1.7) > 700);
    for (word, with) in [("Thinking", With::Dots), ("Speaking", With::Voice), ("Listening", With::Voice)] {
        p.say("agent", hers(word, with));
        assert_eq!(deepest(&mut p, 1.2), 0, "{word}");
    }
    // to her page and away from it again, and on to another one
    for front in ["/apps/agent", "/apps/notes", "/apps/home"] {
        p.news(&format!("front {front}"));
        assert_eq!(deepest(&mut p, 2.4), 0, "{front}");
    }
    // she looks: the first time, and never again however often
    p.say("agent", hers("Looking", With::Eye));
    assert!(deepest(&mut p, 2.0) > 700);
    for (word, with) in [("Tapping Send", With::Nothing), ("Looking", With::Eye), ("Thinking", With::Dots), ("Looking", With::Eye)] {
        p.say("agent", hers(word, with));
        assert_eq!(deepest(&mut p, 2.0), 0, "{word}");
    }
    p.news("front /apps/maps");
    assert_eq!(deepest(&mut p, 2.0), 0, "another page under her");
    // she has stopped, and is called again
    p.news("say agent");
    assert_eq!(deepest(&mut p, 1.0), 0);
    p.say("agent", hers("Listening", With::Voice));
    assert!(deepest(&mut p, 1.7) > 700, "called again");
    // begun on her own page there is nothing to say, nor when one leaves that
    p.news("say agent");
    p.news("front /apps/agent");
    p.run(1.0);
    p.say("agent", hers("Listening", With::Voice));
    assert_eq!(deepest(&mut p, 1.5), 0);
    p.news("front /apps/home");
    assert_eq!(deepest(&mut p, 2.0), 0);
    // the screen went off and on while she listens: that is no beginning either
    p.news("screen off");
    p.run(0.5);
    p.news("screen on");
    p.say("agent", hers("Listening", With::Voice));
    assert_eq!(deepest(&mut p, 2.0), 0);
}

/// What says that something is done goes by itself after three seconds, softly, whatever stands beside it; what goes on stays as long as it goes on.
#[test]
fn copied_goes_after_three_seconds_and_a_timer_stays() {
    let _look = worn();
    let copied = || Say::word("Copied", With::Check).stays(2);
    let mut p = Phone::new();
    p.say("copied", copied());
    p.run(2.8);
    assert_eq!(p.key(), "copied");
    p.run(0.3);
    assert_eq!(p.key(), "", "it is on its way");
    let goes = p.e.old.iter().map(|c| c.here.value).fold(0.0f32, f32::max);
    assert!(goes > 0.0, "and does not vanish: {goes}");
    p.run(1.2);
    assert!(p.e.resting() && p.e.tiles.is_empty(), "nothing of it lies below");
    // copied once more while it stands there it has its time once more
    p.say("copied", copied());
    p.run(2.0);
    p.say("copied", copied());
    p.run(2.0);
    assert_eq!(p.key(), "copied");
    p.run(1.4);
    assert_eq!(p.key(), "");
    // a timer runs: it stands back for the word, and is there again
    p.say("timer", Say::timer(1_234));
    p.run(5.0);
    assert_eq!(p.key(), "timer");
    p.say("copied", copied());
    p.run(1.0);
    assert!(p.key() == "copied" && p.e.second.as_ref().is_some_and(|s| s.0 == "timer"));
    p.run(2.4);
    assert!(p.key() == "timer" && p.e.second.is_none());
    p.run(60.0);
    assert_eq!(p.key(), "timer", "as long as it runs");
    // what nobody could see because of a question is no news when that is answered
    p.say("ask", Say::ask("Install Moons?", "Your phone restarts once.", "Not now", "Install"));
    p.run(1.0);
    p.say("copied", copied());
    p.run(5.0);
    p.e.news("say ask");
    p.run(1.0);
    assert_eq!(p.key(), "timer");
}

/// What can be taken back stands there for its time and nothing in it counts down (25 December, the owner: "I don't really like the undo
/// progression bar"): not a pixel of it changes from the first second to the last.
#[test]
fn undo_stands_still_for_its_time() {
    let _look = worn();
    let mut p = Phone::new();
    p.say("gone", Say::note("Tide", "Deleted").sign("app:music").undo("Undo", 5));
    p.run(1.2);
    let at_first = p.out[..720 * 230].to_vec();
    p.run(3.2);
    assert!(p.key() == "gone" && at_first == p.out[..720 * 230]);
    // the liquid goes home first: bringing something back may take all of the phone for a moment
    p.tap(290.0, ROW);
    p.run(0.2);
    assert!(!p.did().contains("top tell") && p.e.due().is_some_and(|d| d < p.t + 0.5));
    p.run(0.3);
    assert!(p.key().is_empty() && p.e.liquid.h.value < liquid::REST.h + 2.0, "it is home: {}", p.e.liquid.h.value);
    assert!(p.did().contains("top tell gone key"));
    p.run(2.0);
    assert!(!p.did().contains("top tell"), "once");
}

/// The keys come first, and at their foot hangs Violet: touched, pulled on or thrown down, all of it is hers and her page opens under it.
#[test]
fn violet_hangs_at_the_foot_of_the_control_center() {
    let _look = worn();
    let open = |p: &mut Phone| {
        p.drag((180.0, 8.0), (180.0, 260.0), 0.3, true);
        p.lift(180.0, 260.0);
        p.run(1.4);
        p.did();
        assert!(p.e.open && p.e.liquid.cloth.stop == cloth::Stop::Keys);
    };
    let hers = |p: &mut Phone, to: &str| {
        let did = p.did();
        assert!(did.contains(&format!("set ui.agent {to}; open /apps/agent")) && did.matches("open ").count() == 1, "{did} at {}", p.e.liquid.cloth.tip);
        // the black goes on over all of the glass, and there is nothing in it: what stood there and her ring have gone out
        p.run(0.8);
        assert!(p.out[..720 * 1600].iter().all(|px| *px == 0xff00_0000), "all of it is black");
        // her page is there: it comes out of the black softly, and the finger is the page's at once
        p.e.news("front /apps/agent");
        let word = |p: &Phone, n: usize| p.said.split(' ').nth(n).unwrap().parse::<i32>().unwrap();
        let mut keeps = Vec::new();
        for _ in 0..52 {
            p.frame();
            if p.e.revealed().is_some() {
                keeps.push(word(p, 3));
                assert_eq!((word(p, 5), word(p, 7), word(p, 9)), (0, 0, 0), "{}", p.said);
                assert!(p.out[1500 * 720 + 360] == 0 && p.out[4] == 0, "nothing black is laid any more");
            }
        }
        assert!(keeps.len() > 12 && keeps[0] < 40 && keeps[keeps.len() - 1] > 220 && keeps.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 40), "{keeps:?}");
        assert!(!p.e.open && !p.e.liquid.cloth.on() && p.e.depth() == 0.0 && !p.e.moving() && p.e.card.is_none());
        p.e.news("front /apps/notes");
        p.run(1.4);
        p.did();
    };
    // without a Mac it leads to connecting one
    let mut p = Phone::new();
    open(&mut p);
    let tip = p.e.liquid.cloth.first();
    p.tap(180.0, tip - 36.0);
    hers(&mut p, "pair");
    // with one she listens
    p.e.told(phone::Facts { mac: phone::mac("Anna's~Mac|1"), ..p.e.facts.clone() });
    open(&mut p);
    p.tap(196.0, tip - 20.0);
    hers(&mut p, "talk");
    // pulled on and let go
    open(&mut p);
    p.drag((180.0, tip - 30.0), (186.0, tip + 80.0), 0.4, false);
    assert!(p.e.open && p.did().is_empty(), "as long as the finger is on it nothing is decided");
    p.lift(186.0, tip + 80.0);
    hers(&mut p, "talk");
    // pulled on nearly to the foot, it does not wait for that, and goes on as fast as the finger was
    open(&mut p);
    p.drag((180.0, tip - 30.0), (180.0, tip + 232.0), 0.5, false);
    assert!(p.did().is_empty() && (p.e.liquid.cloth.tip - (tip + 254.0)).abs() < 4.0, "it stays under the finger: {}", p.e.liquid.cloth.tip);
    p.event(TOUCH_MOVE, 180.0, tip + 290.0, 0);
    p.frame();
    hers(&mut p, "talk");
    p.lift(180.0, tip + 290.0);
    // a little, and let go: back to the keys
    open(&mut p);
    p.drag((180.0, tip - 30.0), (180.0, tip + 20.0), 0.4, false);
    p.run(0.3);
    p.lift(180.0, tip + 20.0);
    p.run(1.4);
    assert!(p.e.open && p.did().is_empty() && (p.e.liquid.cloth.tip - tip).abs() < 0.1);
    // under the black it is the page's: a touch there closes it
    p.tap(40.0, tip - 20.0);
    p.run(1.4);
    assert!(!p.e.open && p.e.resting());
    // what she works at lies there as everything else that goes on, and her ring works
    p.say("agent-build", Say::note("Tide Table", "Building").share(62, "Building").sign("made"));
    p.run(7.0);
    p.e.news("note /apps/bitchat behind Bitchat\tMara: Are you still coming tonight?");
    p.run(6.0);
    assert_eq!(p.e.she_does(), fp::ring::Mode::Build);
    open(&mut p);
    assert_eq!((p.e.shown_tiles(), p.e.tiles.len()), (2, 2));
    // with many of them there is still room for her
    p.e.close();
    p.run(1.4);
    for i in 0..6 {
        p.e.news(&format!("note /apps/bitchat behind Bitchat\tBen: {i}"));
        p.run(6.0);
    }
    open(&mut p);
    assert_eq!(p.e.shown_tiles(), 5);
    assert!(p.e.liquid.cloth.first() < 728.0, "{}", p.e.liquid.cloth.first());
}

/// What lay there and is gone leaves nothing of itself in the black her ring lies in. (Seen on the phone: "Connecting", of a word that had
/// ended while all of it was down, stood there round her ring.)
#[test]
fn nothing_that_is_gone_stands_in_the_black() {
    let _look = worn();
    let clean = {
        let mut p = Phone::new();
        p.drag((180.0, 8.0), (180.0, 260.0), 0.3, true);
        p.lift(180.0, 260.0);
        p.run(1.6);
        p
    };
    let mut p = Phone::new();
    p.say("agent", Say::word("Connecting", With::Dots).opens("/apps/agent"));
    p.run(1.5);
    p.drag((300.0, 8.0), (180.0, 260.0), 0.3, true);
    p.lift(180.0, 260.0);
    p.run(1.4);
    assert_eq!(p.e.shown_tiles(), 1);
    p.e.news("say agent");
    p.run(2.0);
    assert!(p.e.shown_tiles() == 0 && (p.e.liquid.cloth.tip - 347.3).abs() < 0.1, "{}", p.e.liquid.cloth.tip);
    // (all but the ring, which turns)
    let rows = |p: &Phone| (0..690usize).flat_map(|y| (0..720usize).filter(move |x| y < 490 || !(296..424).contains(x)).map(move |x| (x, y))).map(|(x, y)| p.out[y * 720 + x]).collect::<Vec<_>>();
    assert!(rows(&p) == rows(&clean), "as if it had never been there");
}

/// What the finger sees on its way: no wall, and no slit of the page beside the black (25 December, the owner: "when you pull down, on the
/// left and right edge you can see a hard edge").
#[test]
fn it_comes_down_without_a_hard_edge() {
    let _look = worn();
    let mut p = Phone::new();
    let check = |p: &Phone, when: &str| {
        // (where the page begins on each side: its top is round, and narrow there)
        let top = |a: usize, b: usize| (a..b).map(|x| p.e.liquid.cloth.at(x as f32)).fold(f32::MAX, f32::min);
        let tops = [top(0, 180), top(180, 361)];
        for y in (60..p.e.liquid.low() as usize).step_by(4) {
            let row = &p.out[y * 2 * 720..(y * 2 + 1) * 720];
            let black = |x: usize| row[x] >> 24 > 127;
            // how often it turns from black to page and back: the page is one piece on each side of what hangs in the middle
            let turns = (1..720).filter(|x| black(*x) != black(x - 1)).count();
            assert!(turns <= 4, "{when}, row {y}: {turns} edges in a row");
            // a piece of page is never a slit
            let mut from = None;
            for x in 0..=720 {
                match (x < 720 && !black(x), from) {
                    (true, None) => from = Some(x),
                    (false, Some(a)) => {
                        // (a pixel or three at the glass's very side are its round corner)
                        let side = x < 5 || a > 714;
                        assert!(side || x - a > 24 || (y as f32) < tops[usize::from(a > 360)] + 8.0, "{when}, row {y}: {} pixels of page from {a}", x - a);
                        from = None;
                    }
                    _ => {}
                }
            }
        }
    };
    p.event(TOUCH_DOWN, 176.0, 6.0, 1);
    for i in 1..=80 {
        p.frame();
        p.event(TOUCH_MOVE, 176.0 + i as f32 * 0.2, 6.0 + i as f32 * 4.0, 0);
        check(&p, &format!("pulled {}", i * 4));
    }
    p.lift(192.0, 326.0);
    for i in 0..60 {
        p.frame();
        check(&p, &format!("let go, frame {i}"));
    }
    p.e.close();
    for i in 0..40 {
        p.frame();
        check(&p, &format!("going up, frame {i}"));
    }
}

/// (25 December, the owner: "also the night button doesn't do anything. If we have that button there it should turn the full phone into
/// night shift mode".)
#[test]
fn the_moon_warms_the_phone_and_held_it_says_how_much() {
    let _look = worn();
    let mut p = Phone::new();
    p.e.told(phone::Facts { warm: 50, ..p.e.facts.clone() });
    p.drag((180.0, 8.0), (180.0, 260.0), 0.3, true);
    p.lift(180.0, 260.0);
    p.run(1.4);
    p.did();
    let moon = panel::plan(false).column(2) + 28.0;
    p.tap(moon, KEYS);
    assert!(p.e.facts.night && p.did().contains("set fp.nightLight 1"));
    p.run(0.6);
    p.tap(moon, KEYS);
    assert!(!p.e.facts.night && p.did().contains("set fp.nightLight 0"));
    p.run(2.0);
    // held: the key grows into a slider under the finger, which moves it without being lifted
    p.event(TOUCH_DOWN, moon, KEYS, 0);
    p.run(0.3);
    assert!(panel::warm_at(&p.e).is_none(), "a touch is not yet a hold");
    p.run(0.5);
    let (x, _, w) = panel::warm_at(&p.e).expect("it is a slider");
    assert!(w > 250.0 && x < 60.0, "{x} {w}");
    assert!(p.e.facts.night, "and the light is on");
    for i in 0..20 {
        p.event(TOUCH_MOVE, moon + 5.0 * i as f32, KEYS + 1.0, 0);
        p.frame();
    }
    p.lift(moon + 95.0, KEYS + 1.0);
    let did = p.did();
    assert!(did.contains("warm ") && did.contains("set fp.nightWarm ") && p.e.facts.warm > 60, "{did} {}", p.e.facts.warm);
    p.run(3.0);
    assert!(panel::warm_at(&p.e).is_none() && p.e.open, "and then a key again");
}

/// A key goes with its finger and does nothing when the finger leaves it.
#[test]
fn a_key_answers_the_finger_and_lets_go_of_it() {
    let _look = worn();
    let mut p = Phone::new();
    p.say("ask", Say::ask("Install Bigger drops?", "Your phone restarts once.", "Not now", "Install"));
    p.run(1.4);
    p.did();
    p.event(TOUCH_DOWN, 250.0, 175.0, 0);
    p.run(0.12);
    let k = p.e.touch_of(draw::Hit::Key(1));
    assert!(k.grow > 0.95 && k.tone > 0.9, "{k:?}");
    for i in 0..12 {
        p.event(TOUCH_MOVE, 250.0 + 6.0 * i as f32, 176.0, 0);
        p.frame();
    }
    p.run(0.5);
    assert!(p.e.touch_of(draw::Hit::Key(1)).grow.abs() < 0.2, "the finger is beside it");
    p.lift(316.0, 176.0);
    p.run(1.0);
    assert!(p.key() == "ask" && !p.did().contains("top tell"), "nothing was answered");
}

#[test]
fn a_question_waits_for_its_answer_and_only_one_is_given() {
    let _look = worn();
    let mut p = in_card();
    p.say("ask", Say::ask("Install Bigger drops?", "Your phone restarts once.", "Not now", "Install"));
    p.run(12.0);
    assert_eq!(p.key(), "ask");
    // the volume passes over it and it is there again (a slider in an app is not its keys)
    p.e.news("volume 8 15");
    p.run(0.4);
    assert_eq!(p.key(), "ask");
    p.e.news("volume 9 15 key");
    p.run(0.4);
    assert_eq!(p.key(), ".volume");
    p.run(2.4);
    assert_eq!(p.key(), "ask");
    // pushed up it is not answered, it lies below; from there it comes out again
    p.drag((180.0, 120.0), (180.0, 40.0), 0.12, false);
    p.lift(180.0, 40.0);
    p.run(1.0);
    assert!(p.key().is_empty());
    assert!(p.did().contains("top tell ask away"));
    p.drag((180.0, 8.0), (180.0, 260.0), 0.3, true);
    p.lift(180.0, 260.0);
    p.run(1.2);
    assert!(p.e.open && p.e.shown_tiles() == 1);
    p.tap(150.0, FIRST_TILE);
    p.run(1.0);
    assert!(!p.e.open && p.key() == "ask");
    p.tap(250.0, 175.0);
    p.run(1.0);
    let did = p.did();
    assert!(did.matches("top tell ask yes").count() == 1 && !did.contains("ask no"), "{did}");
    assert!(p.key().is_empty() && p.e.tiles.is_empty());
}

#[test]
fn a_finger_pulls_all_of_it_down_and_pushes_it_up_again() {
    let _look = worn();
    let mut p = Phone::new();
    everything(&mut p);
    p.did();
    // a little, and let go: it swings back
    p.drag((200.0, 6.0), (200.0, 80.0), 0.3, true);
    let deep = p.e.liquid.low();
    assert!((80.0..120.0).contains(&deep), "the edge follows the finger: {deep}");
    p.run(0.4);
    p.lift(200.0, 80.0);
    p.run(1.5);
    assert!(!p.e.open && p.e.liquid.low() < 48.0);
    // a flick: short, and all of it comes with the speed it had, whether the frames saw it or it was all there at once (Home
    // gives the edge a finger that is gone already: runtime/open/toplayer.rs `Trail`)
    for (way, ms) in [(125.0f32, 90u64), (125.0, 200), (90.0, 90), (60.0, 60)] {
        for at_once in [false, true] {
            let t0 = (p.t * 1e6) as u64 + 1;
            let at = |p: &mut Phone, kind: u16, ms: u64, y: f32, value: i32| {
                p.e.touch(&Event { t_us: t0 + ms * 1000, kind, code: 0, x: 400, y: (y * 2.0) as i32, value }, &p.f);
            };
            at(&mut p, TOUCH_DOWN, 0, 0.0, 1);
            for i in 1..=6u64 {
                if !at_once {
                    p.run(ms as f64 / 6000.0);
                }
                at(&mut p, TOUCH_MOVE, ms * i / 6, way * i as f32 / 6.0, 0);
            }
            at(&mut p, TOUCH_UP, ms + 8, way, 0);
            assert!(p.e.open, "{way} in {ms} ms, at once {at_once}");
            p.run(1.6);
            assert!((p.e.liquid.cloth.tip - 585.3).abs() < 0.1, "{}", p.e.liquid.cloth.tip);
            p.e.close();
            p.run(1.5);
        }
    }
    // far: it stays under the finger all the way, up and down
    p.drag((200.0, 6.0), (200.0, 215.0), 0.3, true);
    assert!(p.e.open);
    let tip = p.e.liquid.cloth.tip;
    p.event(TOUCH_MOVE, 200.0, 335.0, 0);
    p.run(0.3);
    assert!((p.e.liquid.cloth.tip - tip - 120.0).abs() < 1.0, "{tip} {}", p.e.liquid.cloth.tip);
    p.lift(200.0, 335.0);
    p.run(1.5);
    assert!((p.e.liquid.cloth.tip - 585.3).abs() < 0.1 && p.e.full() == 506.0, "three boxes, and the belly under them");
    assert!(p.said.starts_with("top at 117") && p.said.contains(" 205 65530 0 0 720 1600 1 0 0 0 1600 "), "a shade, and nothing out of focus: {}", p.said);
    // the volume follows the finger while it moves, and is left at a step
    p.did();
    p.drag((120.0, VOLUME), (230.0, VOLUME + 2.0), 0.3, false);
    p.lift(230.0, VOLUME + 2.0);
    p.run(0.8);
    let did = p.did();
    assert!(did.contains("volume 1") && !did.contains("brightness"), "{did}");
    // light and dark pages are a switch, the last of four, and it ends where the lines end (there is none for quiet any more)
    let plan = panel::plan(false);
    assert_eq!(plan.column(3) + 56.0, plan.x + plan.w);
    p.tap(plan.column(3) + 28.0, KEYS);
    assert!(p.e.facts.dark && p.did().contains("appearance dark"));
    p.tap(plan.column(3) + 28.0, KEYS);
    p.did();
    // what lies there is thrown out to the side: a message, and what plays
    let n = p.e.shown_tiles();
    let box_of = |p: &Phone, key: &str| FIRST_TILE + p.e.tiles.iter().position(|t| t.key.starts_with(key)).unwrap() as f32 * 70.0;
    let y = box_of(&p, ".note");
    p.drag((120.0, y), (300.0, y), 0.15, false);
    p.lift(300.0, y);
    p.run(1.0);
    assert_eq!(p.e.shown_tiles(), n - 1);
    let y = box_of(&p, "music");
    p.drag((120.0, y), (300.0, y), 0.15, false);
    p.lift(300.0, y);
    p.run(1.0);
    assert_eq!(p.e.shown_tiles(), n - 2);
    // up again
    p.drag((180.0, 400.0), (180.0, 200.0), 0.12, false);
    p.lift(180.0, 200.0);
    p.run(1.5);
    assert!(!p.e.open && !p.said.ends_with(" 1"), "{}", p.said);
}

/// A timer's large time is set as it is written, in its card and in its tile: a 1 takes no more room than it is wide, and the colon stands in the middle of the figures. (27 December, late, the owner: "I don't understand why
/// the time number at the top, the big one, is always in this mono font".)
#[test]
fn a_timers_time_is_set_as_it_is_written() {
    let mut p = Phone::new();
    let time = |p: &Phone, x: f32, y: f32, high: f32| {
        let lit = |x: usize, y: usize| p.out[y * 720 + x] & 0xFF > 110;
        let (rows, columns) = ((y * 2.0) as usize..((y + high) * 2.0) as usize, (x * 2.0) as usize - 6..(x * 2.0) as usize + 150);
        // (each figure: from where to where, and how high it stands)
        let mut all: Vec<[usize; 4]> = Vec::new();
        for x in columns {
            let ys: Vec<usize> = rows.clone().filter(|y| lit(x, *y)).collect();
            if let (Some(a), Some(b)) = (ys.first(), ys.last()) {
                match all.last_mut().filter(|l| l[1] + 1 == x) {
                    Some(l) => *l = [l[0], x, l[2].min(*a), l[3].max(*b)],
                    None => all.push([x, x, *a, *b]),
                }
            }
        }
        all
    };
    let looks = |all: Vec<[usize; 4]>, of: &str| {
        let [one, two, colon] = [0, 1, 2].map(|i| all[i]);
        assert!(all.len() == 5 && one[1] - one[0] < 18 && two[1] - two[0] < 18, "{of}: {all:?}");
        assert!(two[0] - one[1] < 14 && colon[0] - two[1] < 14, "{of}: a 1 has no more room than it needs, {all:?}");
        assert!((one[2] + one[3]).abs_diff(colon[2] + colon[3]) <= 3 && colon[3] + 3 < one[3], "{of}: the colon stands in the middle, {all:?}");
    };
    // (eleven minutes and a half: the test may take its time)
    p.say("timer", Say::timer(11 * 60 + 40));
    p.run(1.4);
    looks(time(&p, 55.0, 47.0, 38.0), "in its card");
    p.run(5.0);
    p.drag((180.0, 8.0), (184.0, 330.0), 0.4, true);
    p.lift(184.0, 330.0);
    p.run(1.6);
    let plan = p.e.plan();
    looks(time(&p, plan.x + 66.0, plan.tiles + 18.0, 30.0), "in its tile");
}

#[test]
fn a_timer_counts_beside_the_camera_and_calls_at_its_end() {
    let _look = worn();
    let mut p = Phone::new();
    p.say("timer", Say::timer(1));
    p.run(0.4);
    assert!(p.key() == "timer" && p.did().contains("wakelock 1"));
    std::thread::sleep(Duration::from_millis(1050));
    p.run(0.2);
    let did = p.did();
    assert!(did.contains("sound alert"), "{did}");
    p.run(3.0);
    assert!(p.key() == "timer" && p.did().contains("sound alert"));
    // Stop
    p.tap(295.0, ROW);
    p.run(1.0);
    let did = p.did();
    assert!(did.contains("sound stop") && did.contains("wakelock 0") && did.contains("top tell timer end"), "{did}");
    assert!(p.key().is_empty());
    // taken back where it was set, it lets the phone sleep too
    p.say("timer", Say::timer(300));
    p.run(0.5);
    assert!(p.did().contains("wakelock 1"));
    p.e.news("say timer");
    p.run(0.5);
    let did = p.did();
    assert!(p.key().is_empty() && did.contains("wakelock 0") && !did.contains("sound"), "{did}");
    // whoever set it may go; the agent's word goes with the agent
    p.say("timer", Say::timer(300));
    p.say("agent", Say::word("Thinking", With::Dots));
    p.e.news("bye timer");
    p.e.news("bye agent");
    p.run(4.0);
    assert!(p.key() == "timer" && matches!(&p.e.card.as_ref().unwrap().stands, Stands::Small(Say { what: What::Timer { .. }, .. })));
}

#[test]
fn the_light_goes_back_to_what_it_was_when_the_phone_is_charged() {
    let _look = worn();
    let mut p = Phone::new();
    p.e.told(phone::Facts { battery: 15, ..p.e.facts.clone() });
    p.run(0.6);
    p.tap(290.0, ROW);
    assert!(p.did().contains("brightness 20"));
    p.run(1.0);
    // said once at each of the two marks
    p.e.told(phone::Facts { battery: 14, bright: 20, ..p.e.facts.clone() });
    p.run(0.6);
    assert!(p.key().is_empty());
    p.e.told(phone::Facts { battery: 5, ..p.e.facts.clone() });
    p.run(0.6);
    assert_eq!(p.key(), ".low");
    p.run(6.0);
    p.e.told(phone::Facts { plugged: true, ..p.e.facts.clone() });
    p.run(0.6);
    assert!(p.key() == ".charge" && p.did().contains("brightness 72"));
}

/// Only the plug says it, once: whatever the charger does while the cable is in, and a plug that is moved, say nothing.
#[test]
fn that_it_charges_is_said_when_the_cable_goes_in_and_not_again() {
    let _look = worn();
    let mut p = Phone::new();
    let told = |p: &mut Phone, plugged: bool, charging: bool| p.e.told(phone::Facts { plugged, charging, ..p.e.facts.clone() });
    p.run(6.0);
    told(&mut p, true, false);
    p.run(0.6);
    assert_eq!(p.key(), ".charge");
    told(&mut p, true, true);
    p.run(2.6);
    assert!(p.key().is_empty() && p.e.tiles.is_empty(), "it went up again by itself, and lies nowhere");
    for i in 0..40 {
        told(&mut p, true, i % 2 == 0);
        p.run(0.4);
        assert!(p.key().is_empty(), "the charger rests and goes on: {i}");
    }
    told(&mut p, false, false);
    p.run(2.0);
    told(&mut p, true, true);
    p.run(0.6);
    assert!(p.key().is_empty(), "the plug was only moved");
    told(&mut p, false, false);
    p.run(6.0);
    told(&mut p, true, true);
    p.run(0.6);
    assert_eq!(p.key(), ".charge");
    // the cable went in while nobody could see the phone: it is not said when the screen comes on, later either
    told(&mut p, false, false);
    p.run(8.0);
    p.e.news("screen off");
    p.run(1.0);
    p.e.news("screen on");
    told(&mut p, true, true);
    p.run(0.6);
    assert!(p.key().is_empty(), "found, not news");
    told(&mut p, true, false);
    p.run(3.0);
    assert!(p.key().is_empty());
    // out while the screen was off, and put in as soon as it is on: that is news
    p.e.news("screen off");
    p.e.news("screen on");
    told(&mut p, false, false);
    p.run(1.0);
    told(&mut p, true, true);
    p.run(0.6);
    assert_eq!(p.key(), ".charge");
    // on the cable since before it ran: not news either
    let mut p = Phone::new();
    p.e = Edge::new(p.f.clone());
    p.e.told(phone::Facts { known: true, battery: 64, plugged: true, charging: true, ..Default::default() });
    p.run(0.6);
    assert!(p.key().is_empty());
}

/// A slider clicks at each of its steps, no faster than the motor can, and once at an end. Past that it stretches, and the black with it, which is less deep for that, and let go all is as it was; so it does for a key that is
/// pressed there.
#[test]
fn a_slider_has_weight_and_ends_that_give() {
    let _look = worn();
    let mut p = in_card();
    let count = |did: &str, what: &str| did.matches(what).count();
    p.e.news("volume 5 15 key");
    p.run(0.8);
    assert!(p.key() == ".volume" && count(&p.did(), "haptic tick") == 1, "a key is felt");
    // slowly over five steps: five clicks
    let step = panel::line_in(card::ROW_OF_SOUND).1 / 15.0;
    p.drag((100.0, SLIDE), (100.0 + 5.0 * step + 1.0, SLIDE), 1.2, false);
    let did = p.did();
    assert_eq!((count(&did, "haptic tick"), count(&did, "haptic commit")), (5, 0), "{did}");
    p.lift(100.0 + 5.0 * step + 1.0, SLIDE);
    p.run(0.6);
    p.did();
    // at once to the end and on: fewer clicks than steps, and one at the end
    let end = 100.0 + 5.0 * step + 8.0;
    p.drag((100.0, SLIDE), (end, SLIDE), 0.2, false);
    p.frame();
    let did = p.did();
    assert!((1..=3).contains(&count(&did, "haptic tick")) && did.ends_with("haptic tick"), "{did}");
    p.run(0.3);
    let black = |p: &Phone| p.out[..720 * 280].iter().map(|c| c >> 24).collect::<Vec<_>>();
    let (held, wide) = (p.out[..720 * 280].to_vec(), |p: &Phone| p.out[(SLIDE * 2.0) as usize * 720..][..720].iter().filter(|c| **c & 0xff > 0x80).count());
    let (was, edge) = (wide(&p), black(&p));
    p.event(TOUCH_MOVE, 356.0, SLIDE, 0);
    p.run(0.2);
    let did = p.did();
    let ends = |b: &[u32]| { let row = &b[(SLIDE * 2.0) as usize * 720..][..720]; let all: Vec<usize> = (100..620).filter(|x| row[*x] > 127).collect(); (all[0], all[all.len() - 1], (0..280).filter(|y| b[y * 720 + 360] > 127).count()) };
    let ((l0, r0, h0), (l1, r1, h1)) = (ends(&edge), ends(&black(&p)));
    assert!(wide(&p) > was + 12 && !did.contains("haptic"), "pulled past its end it gets longer, {} after {was}; {did}", wide(&p));
    assert!(l0.abs_diff(l1) <= 1 && (12..=28).contains(&(r1 - r0)) && (4..=14).contains(&(h0 - h1)), "and its black with it: from {l0} to {r0}, {h0} deep, and then from {l1} to {r1}, {h1} deep");
    let a = |p: &Phone, x: usize| p.out[(SLIDE * 2.0) as usize * 720 + x] >> 24;
    assert!((688..708).all(|x| a(&p, x) == 0), "the page is still seen beside it");
    p.event(TOUCH_MOVE, end, SLIDE, 0);
    p.run(0.8);
    assert!(held == p.out[..720 * 280], "and back it is as it was");
    p.lift(end, SLIDE);
    p.run(0.8);
    let rest = p.out[..720 * 280].to_vec();
    // a key at the end: felt, it gives a little, and then it is the same picture
    p.did();
    p.e.news("volume 15 15 key");
    let (mut most, n) = (0, wide(&p));
    for _ in 0..60 {
        p.frame();
        most = most.max(wide(&p));
    }
    let other: Vec<_> = (0..rest.len()).filter(|i| rest[*i] != p.out[*i]).map(|i| (i % 720, i / 720, rest[i], p.out[i])).collect();
    assert!(most > n + 1 && other.is_empty(), "{most} after {n}, {:?}", &other[..other.len().min(9)]);
    assert!(p.did().contains("haptic press") && !p.e.volume.moving() && p.e.volume.shown() == 1.0);
}

#[test]
fn the_shape_is_the_canvas_s_and_leaves_the_sides_of_the_glass_alone() {
    let _look = worn();
    let mut p = Phone::new();
    let a = |p: &Phone, x: f32, y: f32| p.out[(y * 2.0) as usize * 720 + (x * 2.0) as usize] >> 24;
    // at rest: nothing, Display draws the drop
    assert!(p.said.starts_with("top at 0 256 0 "), "{}", p.said);
    p.say("x", Say::note("Tide Table is ready", "Built in 3 minutes").main_key("Open"));
    p.run(1.6);
    assert!(a(&p, 180.0, 105.0) == 255 && a(&p, 180.0, 107.0) == 0, "106 deep: its row stands under the camera");
    assert!(a(&p, 30.0, 60.0) == 255 && (0..26).all(|x| a(&p, x as f32, 60.0) == 0), "152 to each side, and the glass's edge free");
    // the gap round the key: as wide at the side as at the foot, and along its bend
    let (kx, ky) = (312.0 - 20.0, ROW);
    for deg in [0.0f32, 15.0, 30.0, 45.0, 60.0, 75.0, 90.0] {
        let (s, c) = deg.to_radians().sin_cos();
        let mut d = 20.0;
        while a(&p, kx + c * d, ky + s * d) > 127 {
            d += 0.1;
        }
        assert!((d - 20.0 - 20.0).abs() < 1.6, "at {deg} the gap is {}", d - 20.0);
    }
}

/// The screen went off with something there: when it comes on again what is still so stands there at once, whole, and what
/// was only a message lies below.
#[test]
fn after_the_screen_was_off_what_lasts_stands_there_at_once() {
    let _look = worn();
    let mut p = Phone::new();
    p.say("agent", Say::word("Thinking", With::Dots));
    p.say("built", Say::note("Tide Table is ready", "Built in 3 minutes").main_key("Open").opens("/apps/agent"));
    p.run(1.0);
    assert_eq!(p.key(), "built");
    p.e.news("screen off");
    p.p.anew();
    p.say("done", Say::note("Moons is ready", "").main_key("Open").opens("/apps/moons"));
    assert!(p.key().is_empty() && p.e.resting());
    assert!(p.e.tiles.iter().any(|t| t.key == "built"), "the one that stood there is not lost");
    p.out.fill(0);
    p.e.news("screen on");
    p.p.anew();
    p.frame();
    p.frame();
    assert!(p.said.starts_with("top at 215"), "a whole message at once: {}", p.said);
    assert_eq!(p.out[100 * 720 + 360] >> 24, 255);
    p.run(8.0);
    assert!(p.key() == "agent" && p.said.starts_with("top at 9"), "{} {}", p.key(), p.said);
}

#[test]
fn a_frame_is_drawn_only_when_it_is_another_one() {
    let _look = worn();
    let mut p = Phone::new();
    p.run(1.0);
    p.frames = 0;
    p.run(3.0);
    assert_eq!(p.frames, 0, "at rest");
    p.say("x", Say::word("Installing", With::Share(3)));
    p.run(3.0);
    p.frames = 0;
    p.run(3.0);
    assert_eq!(p.frames, 0, "a word that stands");
    p.say("x", Say::word("Thinking", With::Dots));
    p.run(2.0);
    p.frames = 0;
    p.run(1.0);
    assert!((25..=34).contains(&p.frames), "dots at half the panel's pace: {}", p.frames);
}

/// The shape at rest is Display's to draw (system/compositor/ui.rs `rest_drop`): the same black, so that nothing moves
/// when the first thing comes out of it. TOPEDGE_DROP=1 writes its table anew.
#[test]
fn the_drop_at_rest_is_display_s() {
    const W: usize = 112;
    let mut rows = Rows::default();
    let field = liquid::Liquid::default();
    // (as many rows as the band has: system/compositor/trusted.rs `BAND_H`)
    const DEEP: usize = 72;
    rows.trace(&field.field(), DEEP);
    let mut table = vec![0u8; DEEP * W];
    for y in 0..DEEP {
        for r in rows.line(y) {
            for x in r.x0.max(360)..r.x1.min(360 + W as i32) {
                table[y * W + (x - 360) as usize] = rows.cover(r, x);
            }
        }
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../system/compositor/drop.alpha");
    if std::env::var("TOPEDGE_DROP").is_ok() {
        std::fs::write(path, &table).unwrap();
    }
    assert!(std::fs::read(path).unwrap() == table, "run once with TOPEDGE_DROP=1");
    // it holds the camera, as wide all round it, and the disc Display keeps there: 28 device pixels round (360, 44)
    let (y0, hole) = (liquid::CAMERA_Y * 2.0, liquid::CAMERA_R * 2.0);
    for deg in -10..=90 {
        let (s, c) = (deg as f32).to_radians().sin_cos();
        let at = |r: f32| table.get((y0 + r * s) as usize * W + (r * c) as usize).copied().unwrap_or(0);
        assert!(at(27.4) > 235, "at {deg} the disc looks out");
        let ends = (0..80).map(|i| 20.0 + i as f32 * 0.25).find(|r| at(*r) < 128).unwrap_or(99.0) - hole;
        assert!(deg < 0 || (3.0..5.6).contains(&ends), "at {deg} the black round the camera is {ends}");
    }
    // and runs out before the time and the charge, without an end that shows
    assert!((0..DEEP).all(|y| table[y * W + W - 1] == 0) && table[W - 12] < 40);
}

#[test]
fn small_sums() {
    assert_eq!(draw::clock_of(192_000), "3:12");
    assert_eq!(draw::clock_of(191_001), "3:12");
    assert_eq!(draw::clock_of(0), "0:00");
    assert_eq!(draw::clock_of(3_661_000), "1:01:01");
    assert_eq!(phone::latest(["volume 3", "look", "volume 5", "open a", "look"].map(String::from).to_vec()), ["volume 5", "open a", "look"]);
    // 24 December 2026, 13:11 in San Francisco (city 0) is 21:11 UTC
    assert_eq!(phone::clock(0, 1_798_146_660, false).unwrap(), ("1:11".into(), "Thursday 24 December".into()));
    assert_eq!(phone::clock(0, 1_798_146_660, true).unwrap().0, "13:11");
    assert_eq!((phone::clock(0, 1_798_146_660 - 13 * 3600, false).unwrap().0, phone::clock(0, 1_798_146_660 - 3600, false).unwrap().0), ("12:11".into(), "12:11".into()));
    assert_eq!(phone::about(48.0), "About 50 minutes");
    assert_eq!(phone::about(64.0), "About an hour");
    assert_eq!(phone::about(170.0), "About 3 hours");
    assert!(phone::hours_to_full(91, 0).is_none() && (1.4..2.0).contains(&phone::hours_to_full(50, 2000).unwrap()));
    let (mut d, t) = (phone::Drain::default(), Instant::now());
    d.saw(15, false, t);
    assert_eq!(d.line(15), "");
    d.saw(14, false, t + Duration::from_secs(240));
    assert_eq!(d.line(14), "About an hour");
    d.saw(14, true, t + Duration::from_secs(250));
    assert_eq!(d.line(14), "");
}

/// What drawing costs, for the eye: run with --nocapture.
#[test]
fn what_drawing_costs() {
    let _look = worn();
    let mut p = Phone::new();
    everything(&mut p);
    p.drag((180.0, 8.0), (182.0, 230.0), 0.35, true);
    p.lift(182.0, 230.0);
    p.run(1.0);
    let t = TONES;
    let mut cv = Canvas::new(720, 1600);
    let time = |what: &str, n: u32, f: &mut dyn FnMut()| {
        f();
        let at = Instant::now();
        (0..n).for_each(|_| f());
        println!("{what}: {:.2} ms", at.elapsed().as_secs_f64() * 1000.0 / n as f64);
    };
    for (what, r) in [("all pulled down", Rect::new(0, 0, 720, 1184)), ("the search", Rect::new(44, 84, 676, 188)), ("the switches", Rect::new(24, 186, 696, 336)), ("a line", Rect::new(48, 336, 672, 416)), ("a tile", Rect::new(84, 512, 636, 644))] {
        time(what, 20, &mut || panel::draw(&mut cv, &p.f, &t, &p.e, 1.0, r));
    }
    for (what, s) in [("a note", Say::note("Tide Table is ready", "Built in 3 minutes").sign("ring").main_key("Open")), ("a sign", Say::note("Droplet volume is on", "Press a volume key").sign("drops").key("Undo")), ("a timer", Say::timer(300)), ("an ask", Say::ask("Install Bigger drops?", "Your phone restarts once.", "Not now", "Install")), ("a word", Say::word("Thinking", With::Dots))] {
        let c = edge::Card::still(Stands::Said(s));
        time(what, 50, &mut || card::draw(&mut cv, &p.f, &t, &c, None, &p.e.touch, (&p.e.volume, 0.0), 1.0, (0.5, 0.0)));
    }
    let mut soft = Canvas::new(720, CARD_ROWS);
    let mut half = draw::Half::new(CARD_ROWS);
    time("out of focus", 50, &mut || draw::soften(&cv, &mut soft, &mut half, 194, 18.0));
    let all = Rect::new(0, 0, 720, 1184);
    time("laid", 20, &mut || p.p.paint(&p.e, &mut p.out, all));
    // whole pictures while something moves: under a finger, and by itself
    let film = |what: &str, p: &mut Phone, n: usize| {
        let (mut most, mut sum) = ((0f64, 0), 0f64);
        for i in 0..n {
            let at = Instant::now();
            p.frame();
            let ms = at.elapsed().as_secs_f64() * 1000.0;
            (most, sum) = (if ms > most.0 { (ms, i) } else { most }, sum + ms);
        }
        println!("{what}: {:.2} ms a picture, {:.2} at the most (the {}th)", sum / n as f64, most.0, most.1);
    };
    // what a pull brings, drawn before anybody pulls: a piece at a time, between two pictures of something else
    let (mut pieces, mut most, mut sum) = (0, 0f64, 0f64);
    let mut q = Phone::new();
    everything(&mut q);
    q.rests(3.0);
    while q.p.owes(&q.e) {
        let (f, t, at) = (q.f.clone(), q.t, Instant::now());
        q.p.ahead(&mut q.e, &f, t);
        let ms = at.elapsed().as_secs_f64() * 1000.0;
        (pieces, most, sum) = (pieces + 1, most.max(ms), sum + ms);
    }
    println!("drawn ahead: {sum:.2} ms in {pieces} pieces, {most:.2} at the most");
    // what comes as a card and goes, and the island as it opens and shuts
    for (what, say) in [("a message", Say::note("Tide Table is ready", "Built in 3 minutes").sign("app:music").main_key("Open").stays(9)), ("a question", Say::ask("Install Tide Table?", "Your Mac made it for your phone.", "Not now", "Install").sign("app:music"))] {
        let mut p = Phone::new();
        p.idles();
        p.say("x", say);
        film(&format!("{what} comes"), &mut p, 26);
        p.run(1.0);
        p.news("say x");
        film(&format!("{what} goes"), &mut p, 20);
    }
    {
        let mut p = Phone::new();
        p.news("front /apps/maps");
        p.say("x", Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent").steps(&[("The tides", violet::top::Step::Done), ("The curve", violet::top::Step::Now), ("Choose one harbour or two, and keep that", violet::top::Step::Next)]));
        p.run(6.0);
        p.idles();
        p.tap(180.0, 22.0);
        film("the island opens", &mut p, 30);
        p.run(1.0);
        p.tap(180.0, 700.0);
        film("the island shuts", &mut p, 30);
    }
    let mut p = Phone::new();
    p.run(1.0);
    p.say("copied", Say::word("Copied", With::Check).stays(2));
    film("copied", &mut p, 40);
    p.run(4.0);
    p.news("volume 9 15 key");
    film("the volume comes", &mut p, 30);
    p.run(3.0);
    everything(&mut p);
    p.drag((180.0, 8.0), (182.0, 230.0), 0.35, true);
    p.lift(182.0, 230.0);
    p.run(1.5);
    p.drag((120.0, FIRST_TILE), (300.0, FIRST_TILE), 0.2, false);
    p.event(TOUCH_UP, 300.0, FIRST_TILE, 0);
    film("a tile is thrown out", &mut p, 30);
    for (what, slim) in [("the hill comes", false), ("the slim one comes", true)] {
        let mut p = Phone::new();
        p.run(1.0);
        p.e.liquid.cloth.slim = slim;
        p.idles();
        p.drag((180.0, 8.0), (184.0, 120.0), 0.1, true);
        p.lift(184.0, 120.0);
        film(what, &mut p, 36);
        p.run(1.0);
        p.e.close();
        film("  and goes", &mut p, 30);
    }
    let mut p = Phone::new();
    p.run(1.0);
    p.news("thumb");
    film("she comes to the thumb", &mut p, 36);
    let mut p = Phone::new();
    p.e.from_below = true;
    p.news("front /apps/home");
    p.news("foot 1");
    p.run(1.0);
    p.event(TOUCH_DOWN, 180.0, 794.0, 0);
    let mut took = Vec::new();
    for i in 1..=40 {
        p.event(TOUCH_MOVE, 180.0, 794.0 - 2.4 * i as f32, 0);
        let t = std::time::Instant::now();
        p.frame();
        took.push(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("pulled up from below: {:.2} ms a picture, {:.2} the most", took.iter().sum::<f64>() / took.len() as f64, took.iter().copied().fold(0.0, f64::max));
    p.run(1.0);
    film("  at rest there", &mut p, 30);
    p.tap(140.0, 648.0);
    film("  and over all of the glass", &mut p, 40);
    // something that is tried: it comes by itself; pushed up it is a word beside the camera, and that asks
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.run(1.0);
    p.e.liquid.cloth.slim = true;
    p.say("try", Say::tries("Slim", "pill"));
    film("what is tried says so", &mut p, 36);
    p.idles();
    film("  and comes by itself", &mut p, 84);
    p.drag((180.0, 300.0), (180.0, 60.0), 0.2, false);
    p.lift(180.0, 60.0);
    film("  pushed up it is a word, and asks", &mut p, 130);
    film("  and is a word again", &mut p, 560);
    // pulled down and pushed up again while Violet listens and something is tried: two tiles, one of which lives
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.news("foot 1");
    p.e.at_thumb = true;
    p.say("try", Say::tries("At your thumb", "thumb"));
    p.run(3.0);
    p.tap(180.0, 300.0);
    p.run(1.0);
    p.say("agent", Say::word("Listening", With::Voice).sign("ring:listen"));
    p.run(2.0);
    p.idles();
    p.event(TOUCH_DOWN, 200.0, 4.0, 1);
    let pull = |what: &str, p: &mut Phone, from: f32, to: f32| {
        let (mut most, mut sum) = ((0f64, 0), 0f64);
        for i in 0..60 {
            p.event(TOUCH_MOVE, 200.0, from + (to - from) * (i + 1) as f32 / 60.0, 0);
            let at = Instant::now();
            p.frame();
            let ms = at.elapsed().as_secs_f64() * 1000.0;
            (most, sum) = (if ms > most.0 { (ms, i) } else { most }, sum + ms);
        }
        println!("{what}: {:.2} ms a picture, {:.2} at the most (the {}th)", sum / 60.0, most.0, most.1);
    };
    pull("pulled down slowly while she listens", &mut p, 4.0, 330.0);
    p.event(TOUCH_UP, 200.0, 330.0, 0);
    film("  it comes to rest", &mut p, 40);
    film("  and lives there", &mut p, 60);
    p.event(TOUCH_DOWN, 200.0, 300.0, 0);
    pull("  pushed up from one of its tiles", &mut p, 300.0, 60.0);
    p.event(TOUCH_UP, 200.0, 60.0, 0);
    film("  and it goes", &mut p, 60);
    // it is put together another way
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.drag((180.0, 8.0), (180.0, 290.0), 0.3, true);
    p.lift(180.0, 290.0);
    p.run(1.5);
    let (x, y) = panel::plan(false).corner(0);
    p.tap(x, y);
    film("it is to be arranged", &mut p, 40);
    let mid = arrange::TOP + 28.0 + arrange::PITCH;
    p.event(TOUCH_DOWN, 180.0, mid, 0);
    for i in 0..4 {
        p.event(TOUCH_MOVE, 180.0, mid - 19.0 * (i + 1) as f32, 0);
        film("  a line is carried, the keys give way", &mut p, 8);
    }
    p.lift(180.0, mid - 76.0);
    film("  it goes into its place", &mut p, 30);
    p.tap(180.0, p.e.liquid.cloth.ring_rests());
    film("  all there are", &mut p, 50);
    let (x, y) = p.e.arrange.offers(&p.e.wide())[0].at;
    p.tap(x, y);
    film("  one is put in", &mut p, 60);
    let (x, y) = (place(&p, 1, 0).0 + 24.5, place(&p, 1, 0).1 + 24.5);
    p.event(TOUCH_DOWN, x, y, 0);
    film("  a handle is gripped", &mut p, 12);
    for i in 0..5 {
        p.event(TOUCH_MOVE, x + 17.0 * (i + 1) as f32, y, 0);
        film("  and pulled", &mut p, 6);
    }
    p.lift(x + 85.0, y);
    film("  let go of", &mut p, 40);
    p.tap(330.0, 700.0);
    film("  and it is as it is", &mut p, 50);
}

/// All that is pulled down is drawn once, and then only what changes in it. It was drawn anew for the minute that went by, for every press of a volume key, and in the frame in which it was let
/// go of on its way up (a word came out at the top): each of them a frame left out, and three where it is out of focus. (27 December, on the owner's phone, under their own finger.)
#[test]
fn what_is_pulled_down_is_drawn_once() {
    let _look = worn();
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.say("agent", Say::word("Listening", With::Voice).opens("/apps/agent"));
    p.run(1.0);
    p.drag((180.0, 8.0), (184.0, 230.0), 0.4, true);
    p.lift(184.0, 230.0);
    p.run(1.5);
    assert!(p.e.open && !p.e.tiles.is_empty());
    let n = p.p.wholes;
    // the volume by its keys, the light, the minute
    for v in [8, 9, 10] {
        p.news(&format!("volume {v} 15 key"));
        p.run(0.2);
    }
    let mut facts = p.e.facts.clone();
    (facts.volume, facts.bright, facts.time) = ((10, 15), 40, "14:03".into());
    p.e.told(facts);
    p.run(0.8);
    assert_eq!(p.p.wholes, n, "nothing of that is another picture");
    // (and what was drawn alone is what all of it would be, but for the last hair of a slider's way, a thirtieth of a pixel: a few shades of 255 at its end)
    let was = p.p.panel.px.to_vec();
    let (e, f, t) = (&p.e, &p.f, p.t);
    p.p.all_of_panel(e, f, t);
    let ring = (panel::plan(false).tiles * SCALE) as usize * 720;
    let off = |c: &(&Color, &Color)| (0..3).map(|k| (c.0 >> (8 * k) & 255).abs_diff(c.1 >> (8 * k) & 255)).max().unwrap();
    let off: Vec<u32> = was[..ring].iter().zip(&p.p.panel.px[..ring]).map(|c| off(&c)).filter(|d| *d > 0).collect();
    assert!(off.len() < 200 && off.iter().all(|d| *d < 12), "it is the same: {} are another, by {:?}", off.len(), off.iter().max());
    let n = p.p.wholes;
    // pushed up from its tile
    p.drag((180.0, 250.0), (180.0, 60.0), 0.25, false);
    p.lift(180.0, 60.0);
    p.run(1.0);
    assert!(!p.e.open && p.p.wholes == n, "drawn {} times on its way up", p.p.wholes - n);
    // another tile is another picture, of no more than what lies there
    p.drag((180.0, 8.0), (184.0, 230.0), 0.4, true);
    p.lift(184.0, 230.0);
    p.run(1.5);
    let n = p.p.wholes;
    p.say("timer", Say::timer(1_234_567));
    p.run(1.2);
    let at = |x: usize, y: f32| p.out[(y * 2.0) as usize * 720 + x] & 0xff_ffff;
    assert!(p.p.wholes == n && at(400, FIRST_TILE - 26.0) == at(400, FIRST_TILE + 44.0) && at(400, FIRST_TILE) != 0 && at(400, FIRST_TILE + 35.0) == 0, "two boxes, and what lies over them was not drawn again");
}

/// "From below" (27 December: "create one variant where we have 594, and you can access it by liquid swiping up from the bottom, connecting it to that"): nothing sits at the foot of Home; a finger from the glass's lower edge pulls
/// the black up, one to one, and is in its tip all the way. Let go too soon it sinks back; high enough it lets go of the glass, and is her body with the four in it, and the same finger slides on to one of them.
#[test]
fn a_finger_from_below_pulls_her_up() {
    let _look = worn();
    let begin = || {
        let mut p = Phone::new();
        p.e.from_below = true;
        p.news("front /apps/home");
        p.news("foot 1");
        p.run(1.0);
        p.did();
        p
    };
    let words = |p: &Phone| p.said.split(' ').skip(2).map(|w| w.parse::<i32>().unwrap()).collect::<Vec<_>>();
    let hold = |p: &Phone| words(p)[12..16].to_vec();
    // (its highest row, and the column that is in)
    let tip = |p: &Phone| (1000..1600).find_map(|y| (0..720).find(|x| p.out[y * 720 + x] >> 24 > 127).map(|_| {
        let on: Vec<usize> = (0..720).filter(|x| p.out[y * 720 + x] >> 24 > 127).collect();
        (y as f32 / 2.0, (on[0] + on[on.len() - 1]) as f32 / 4.0)
    }));
    let shade = |p: &Phone| 256 - words(p)[1];
    let fog = |p: &Phone| words(p)[9];
    let mut p = begin();
    assert_eq!((hold(&p), words(&p)[11], tip(&p)), (vec![0, 1552, 720, 1600], 1600, None), "nothing is seen, and the lowest 24 points are its own");
    // a touch there was Home's: nothing of her is seen, and Home hears of it
    p.event(TOUCH_DOWN, 90.0, 785.0, 0);
    p.frame();
    p.event(TOUCH_MOVE, 91.0, 783.0, 0);
    p.frame();
    assert_eq!(tip(&p), None);
    p.lift(91.0, 783.0);
    p.run(0.3);
    assert_eq!((p.did().as_str(), p.e.thumb.is(), p.e.resting()), ("top gives 180 1570", false, true));
    // slowly up, to one side
    for (x, away) in [(180.0f32, 0.0f32), (90.0, 0.4)] {
        let mut p = begin();
        p.event(TOUCH_DOWN, x, 790.0, 0);
        assert!(p.did().is_empty(), "a finger that comes down there is not felt");
        let (mut was, mut deep) = (800.0, 0);
        for i in 1..=50 {
            let (fx, fy) = (x + away * i as f32, 790.0 - i as f32);
            p.event(TOUCH_MOVE, fx, fy, 0);
            p.frame();
            let Some((top, mid)) = tip(&p) else { continue };
            assert!(top <= was + 0.01, "it only rises");
            assert!(i < 37 || (fy - top - 14.0).abs() < 1.3 && (mid - fx).abs() < 2.0, "{i}: the finger, at {fx} {fy}, is in its tip, {top} at {mid}");
            // it is one with the glass's edge, and no wider up there than down there
            assert!(p.out[1599 * 720 + (2.0 * fx) as usize] >> 24 == 255, "{i}: it hangs on the glass");
            assert!(shade(&p) >= deep && fog(&p) == 0, "the page gets darker with the way, and never out of focus");
            (was, deep) = (top, shade(&p));
        }
        assert!((was - 726.0).abs() < 1.3 && !p.e.thumb.on() && deep > 20, "{was}, {deep}");
        // let go: it sinks back, once, and the page is clear again; Home has not been asked for anything
        p.run(0.2);
        p.event(TOUCH_UP, x + away * 50.0, 740.0, 0);
        let (mut last, mut low) = (was, 0);
        for _ in 0..60 {
            p.frame();
            let now = tip(&p).map_or(800.0, |t| t.0);
            assert!(now >= last - 0.01, "it only sinks: {now} after {last}");
            low += usize::from((797.0..800.0).contains(&now));
            last = now;
        }
        assert!(low < 3, "nothing of it creeps along the edge: {low} pictures");
        assert!(tip(&p).is_none() && shade(&p) == 0 && p.e.resting() && p.did().is_empty() && !p.e.thumb.is());
    }
    // on: the neck gets thin, and she lets go of the glass; the finger slides on to Mod
    let mut p = begin();
    p.event(TOUCH_DOWN, 180.0, 792.0, 0);
    let (mut hung, mut parts) = (false, None);
    for i in 1..=80 {
        p.event(TOUCH_MOVE, 180.0, 792.0 - i as f32, 0);
        p.frame();
        let on = p.out[1590 * 720 + 360] >> 24 > 0;
        hung |= on;
        if hung && !on {
            parts.get_or_insert(8.0 + i as f32);
        }
    }
    let at = parts.expect("it lets go of the glass");
    assert!((68.0..82.0).contains(&at) && p.e.thumb.on() && p.did() == "haptic commit", "{at} up");
    p.run(0.5);
    let shape = |p: &Phone| p.out[720 * 1200..].iter().map(|c| c >> 24).collect::<Vec<_>>();
    let mut open = Phone::new();
    open.news("front /apps/home");
    open.news("thumb");
    open.run(1.5);
    for k in 1..=20 {
        p.event(TOUCH_MOVE, 180.0 + 2.0 * k as f32, 712.0 - 3.0 * k as f32, 0);
        p.frame();
    }
    assert!(p.did().contains("haptic tick"), "Mod is meant");
    p.event(TOUCH_UP, 220.0, 652.0, 0);
    p.run(0.05);
    let did = p.did();
    assert!(did.contains("set ui.agent mod; open /apps/agent") || did.contains("set ui.agent pair; open /apps/agent"), "{did}");
    // let go as soon as it is free it stays open, in its place, as it is at the thumb; and closed it goes into the glass
    for (to, holds) in [((180.0, 704.0), 0.3), ((96.0, 700.0), 0.0)] {
        let mut p = begin();
        p.drag((100.0, 790.0), to, 0.5, false);
        p.run(holds);
        p.lift(to.0, to.1);
        p.run(1.6);
        let did = p.did();
        assert!(p.e.thumb.on() && shape(&p) == shape(&open) && !did.contains("open ") && !did.contains("tick"), "{to:?}: {did}");
    }
    let mut p = begin();
    p.drag((180.0, 790.0), (180.0, 704.0), 0.5, false);
    p.lift(180.0, 704.0);
    p.run(1.6);
    p.tap(180.0, 300.0);
    p.run(1.2);
    assert!(!p.e.thumb.is() && tip(&p).is_none() && shade(&p) == 0);
    assert_eq!(hold(&p), [0, 1552, 720, 1600], "and may be pulled up again");
    // thrown up it opens, from wherever it is, and nothing is chosen by that
    let mut p = begin();
    p.drag((70.0, 795.0), (74.0, 742.0), 0.06, false);
    p.lift(74.0, 742.0);
    p.run(1.6);
    assert!(p.e.thumb.on() && p.e.thumb.chose.is_none() && shape(&p) == shape(&open));
    let mut p = begin();
    p.drag((70.0, 795.0), (74.0, 670.0), 0.1, false);
    p.lift(74.0, 670.0);
    p.run(1.6);
    assert!(p.e.thumb.on() && p.e.thumb.chose.is_none(), "it went through Talk, and meant none of it");
    // caught as it sinks back it is in the hand again
    let mut p = begin();
    p.drag((180.0, 790.0), (180.0, 740.0), 0.3, false);
    p.lift(180.0, 740.0);
    p.run(0.03);
    let high = tip(&p).unwrap().0;
    p.event(TOUCH_DOWN, 180.0, high + 14.0, 0);
    p.frame();
    p.event(TOUCH_MOVE, 180.0, high + 4.0, 0);
    p.frame();
    assert!((tip(&p).unwrap().0 - high + 10.0).abs() < 1.5);
    p.lift(180.0, high + 4.0);
    p.run(1.0);
    // in an application the foot is the way Home; with a search open on Home there is no room; and the side key brings her as ever
    p.news("front /apps/maps");
    p.run(0.3);
    assert_eq!(hold(&p), [0; 4]);
    p.news("thumb");
    p.run(1.0);
    assert!(p.e.thumb.on());
    p.news("front /apps/home");
    p.news("foot 0");
    p.run(1.0);
    assert_eq!(hold(&p), [0; 4]);
}

/// What lies in the control center, pulled down, with everything that was said before; what is said comes in this order, so the last one lies on top.
fn pulled_down(say: &[(&str, Say)], slim: bool) -> Phone {
    let mut p = Phone::new();
    pulls_down(&mut p, say, slim);
    p
}
fn pulls_down(p: &mut Phone, say: &[(&str, Say)], slim: bool) {
    p.e.liquid.cloth.slim = slim;
    p.news("front /apps/home");
    for (key, s) in say {
        p.say(key, s.clone());
        p.run(0.2);
    }
    p.run(6.0);
    p.drag((200.0, 6.0), (200.0, 215.0), 0.3, true);
    p.lift(200.0, 215.0);
    p.run(1.5);
    p.did();
}
fn lie_there(p: &Phone) -> Vec<String> {
    p.e.tiles.iter().map(|t| t.key.clone()).collect()
}
/// The middle of a tile, down the glass.
fn tile_y(p: &Phone, key: &str) -> f32 {
    FIRST_TILE + p.e.lying().find(|l| l.0.key == key).unwrap().1
}
/// How far in from each side what the edge has there comes, at this height (device pixels): it is black.
fn hills(p: &Phone, y: f32) -> [usize; 2] {
    let row = &p.out[(y * 2.0) as usize * 720..][..720];
    // (the slim one begins to bend beside its last tile, and nothing is quite at its edge)
    let (from, to) = if p.e.liquid.cloth.slim { (62 + 9, 657 - 9) } else { (0, 719) };
    let line = |c: &Color| (0x2a..0x60).contains(&(c & 255));
    // (its sign stands in it, and it ends where a tile begins to be seen)
    let far = |row: &mut dyn Iterator<Item = &Color>| row.take(104).take_while(|c| *c & 255 != fp::dark::BOX & 255).enumerate().filter(|(_, c)| line(c)).last().map_or(0, |(n, _)| n + 1);
    [far(&mut row[from..].iter()), far(&mut row[..=to].iter().rev())]
}

/// Every tile can be thrown out of what is pulled down, to either side, and goes under the black's own edge there (27 December, the owner: "I want to be able to swipe the 'listening', 'at your thumb' or whatever container pill
/// there is ... by swiping remove it from there smoothly"; and late that day: "when you throw something away, it gets saved on the liquid edge ... across all of these throw-away things"). It goes with the finger, one to one, and
/// keeps its colour, and the edge comes to meet it; let go of too early it comes back; else it goes, and what lies under it and the black's own lower edge come up as one.
#[test]
fn every_tile_can_be_thrown_out() {
    let _look = worn();
    let music = |title: &str| Say::music(title, "Mara", true).opens("/apps/music");
    let hers = |w: &str| Say::word(w, With::Voice).opens("/apps/agent");
    let begin = |say: &[(&str, Say)]| pulled_down(say, false);
    let keys = lie_there;
    let throw = |p: &mut Phone, key: &str| {
        let y = tile_y(p, key);
        p.drag((250.0, y), (90.0, y), 0.12, false);
        p.lift(90.0, y);
        p.run(1.0);
    };
    let light = |p: &Phone, y: f32| (((y - 30.0) * 2.0) as usize..((y + 30.0) * 2.0) as usize).flat_map(|y| (0..720).map(move |x| (x, y))).map(|(x, y)| p.out[y * 720 + x] & 255).max().unwrap();

    // under the finger, one to one, to either side
    let mut p = begin(&[("music", music("Tin roof")), ("try", Say::tries("Slim", "look"))]);
    assert_eq!(keys(&p), ["try", "music"]);
    let rests = p.out.clone();
    for side in [1.0f32, -1.0] {
        p.drag((180.0, FIRST_TILE), (180.0 + side * 80.0, FIRST_TILE + 6.0), 0.3, false);
        p.run(0.2);
        // (the end of it that is still there)
        let row = &p.out[(FIRST_TILE * 2.0) as usize * 720..][..720];
        let is = |c: &Color| c & 255 == fp::dark::BOX & 255;
        let end = if side > 0.0 { row.iter().position(is).unwrap() as f32 / 2.0 - 26.0 } else { 334.0 - row.iter().rposition(is).unwrap() as f32 / 2.0 };
        assert!((end - 80.0).abs() <= 1.5, "{end} to the side");
        assert!(light(&p, FIRST_TILE) > 250, "it keeps its colour");
        let hill = hills(&p, FIRST_TILE)[usize::from(side > 0.0)];
        assert!((66..88).contains(&hill), "the edge comes to meet it: {hill}");
        // let go of too early it comes back, and all of it is as it was
        p.lift(180.0 + side * 80.0, FIRST_TILE + 6.0);
        p.run(1.2);
        assert!(keys(&p).len() == 2 && p.did().is_empty() && p.e.under.iter().all(|u| u.is_empty()));
        assert!((0..720 * 900).all(|i| (280..440).contains(&(i % 720)) && i / 720 > 760 || p.out[i] == rests[i]), "as if nobody had touched it");
    }

    // far enough it goes; and in the same pictures the next one and the edge come up, each by the same share of its way
    p.drag((120.0, FIRST_TILE), (250.0, FIRST_TILE), 0.6, false);
    p.run(0.3);
    let tip = p.e.liquid.cloth.tip;
    p.event(TOUCH_UP, 250.0, FIRST_TILE, 0);
    let mut up = 0.0;
    for i in 0..60 {
        p.frame();
        let (rises, edge) = ((FIRST_TILE + 70.0 - tile_y(&p, "music")) / 70.0, (tip - p.e.liquid.cloth.tip) / 70.0);
        assert!((rises - edge).abs() < 0.012 && rises >= up - 0.001, "picture {i}: the next one {rises} of its way, the edge {edge}");
        up = rises;
    }
    assert!(up == 1.0 && keys(&p) == ["music"] && (p.e.liquid.cloth.tip - p.e.liquid.cloth.first()).abs() < 0.01);
    // what each of them means. Slim is tried still: its name stands at the edge again once all of it is up; and no tile says so
    assert_eq!(p.did().matches("top tell").count(), 0);
    p.e.close();
    p.run(1.5);
    assert!(p.e.lasting_keys().contains(&"try") && keys(&p) == ["music"]);
    // music plays on, and has a tile again with the next song: the edge has nothing to give back then
    let mut p = begin(&[("music", music("Tin roof"))]);
    throw(&mut p, "music");
    p.say("music", Say::music("Tin roof", "Mara", false).opens("/apps/music"));
    p.say("music", music("Tin roof"));
    p.run(0.3);
    assert!(keys(&p).is_empty() && p.e.lasting_keys() == ["music"] && !p.did().contains("top tell"));
    p.say("music", music("Low tide"));
    p.run(1.2);
    assert!(keys(&p) == ["music"] && p.e.under.iter().all(|u| u.is_empty()));
    // she does not hear on without a sign: the talk ends at once, and nothing of it is kept. (What she takes back meanwhile does not take the tile away from under its own movement)
    let mut p = begin(&[("agent", hers("Listening"))]);
    p.drag((250.0, FIRST_TILE), (90.0, FIRST_TILE), 0.12, false);
    p.lift(90.0, FIRST_TILE);
    assert!(p.did().contains("top tell agent end"));
    p.news("say agent");
    p.frame();
    assert_eq!(p.e.tiles.len(), 1);
    p.run(1.6);
    assert!(p.e.tiles.is_empty() && p.e.lasting_keys().is_empty() && p.e.open && p.e.under.iter().all(|u| u.is_empty()) && hills(&p, FIRST_TILE) == [0; 2]);
    assert!((p.e.liquid.cloth.tip - 347.3).abs() < 0.1, "and all of it is as short as with nothing in it: {}", p.e.liquid.cloth.tip);
    p.say("agent", hers("Listening"));
    p.run(0.6);
    assert_eq!(keys(&p), ["agent"], "called again she says so again");
    // while she works on something, only the tile goes
    let mut p = begin(&[("agent", Say::word("Working", With::Dots).opens("/apps/agent")), ("timer", Say::timer(900))]);
    for key in ["agent", "timer"] {
        throw(&mut p, key);
    }
    assert!(keys(&p).is_empty() && p.e.lasting_keys().len() == 2 && !p.did().contains("top tell"));
    // a hand that turns back before it lets go keeps it; and one that throws it over a short way does not
    let mut p = begin(&[("music", music("Tin roof"))]);
    p.drag((120.0, FIRST_TILE), (300.0, FIRST_TILE), 0.3, false);
    for i in 1..=8 {
        p.frame();
        p.event(TOUCH_MOVE, 300.0 - 7.0 * i as f32, FIRST_TILE, 0);
    }
    p.lift(244.0, FIRST_TILE);
    p.run(1.0);
    assert_eq!(keys(&p), ["music"]);
    p.drag((180.0, FIRST_TILE), (225.0, FIRST_TILE), 0.05, false);
    p.lift(225.0, FIRST_TILE);
    p.run(1.0);
    assert!(keys(&p).is_empty());
}

/// The edge keeps what was thrown out for seven seconds, and gives it back: "to undo that you can click on that and pull it back" (the owner, 27 December, late). In the wide one and in the slim one, on both sides, touched or
/// pulled out, all of it is to the bit what it was. It means something only once nobody can have it back.
#[test]
fn the_edge_gives_back_what_was_thrown_out() {
    let _look = worn();
    let three = [
        ("music", Say::music("Tin roof", "Mara", false).opens("/apps/music")),
        // (a sign that stands still: her ring would turn)
        ("ask", Say::ask("Install Tide Table?", "", "Not now", "Install").sign("app:music")),
        ("try", Say::tries("At your thumb", "look")),
    ];
    let none = |p: &Phone| p.e.under.iter().all(|u| u.is_empty());
    for (slim, side, pulled) in [(false, 0, false), (false, 1, true), (true, 1, false), (true, 0, true)] {
        let what = format!("slim {slim}, side {side}, pulled {pulled}");
        let mut p = pulled_down(&three, slim);
        assert_eq!(lie_there(&p), ["try", "ask", "music"]);
        let (rests, tip, y) = (p.out.clone(), p.e.liquid.cloth.tip, tile_y(&p, "ask"));
        let to = if side == 0 { -1.0 } else { 1.0 };
        let throws = |p: &mut Phone| {
            p.drag((180.0, y), (180.0 + 130.0 * to, y), 0.25, false);
            p.lift(180.0 + 130.0 * to, y);
            p.run(1.2);
        };
        throws(&mut p);
        // it is kept: a hill of the edge stands where it lay, on that side; and nobody was told yet
        // (it stands no further down than the black's side goes: at the foot its middle is a little over the tile's)
        let deepest = |p: &Phone| (-6..=0).map(|n| hills(p, y + 4.0 * n as f32)).fold([0; 2], |a, b| [a[0].max(b[0]), a[1].max(b[1])]);
        let kept = deepest(&p);
        assert!((76..92).contains(&kept[side]) && kept[1 - side] == 0, "{what}: {kept:?}");
        let did = p.did();
        assert!(lie_there(&p) == ["try", "music"] && !did.contains("top tell") && (tip - p.e.liquid.cloth.tip - 70.0).abs() < 0.1, "{what}: {:?}, {did}, {} of {tip}", lie_there(&p), p.e.liquid.cloth.tip);
        // and given back
        let edge = p.e.plan().x - if slim { 16.0 } else { 26.0 };
        let hill = if side == 0 { edge + 12.0 } else { 360.0 - edge - 12.0 };
        if pulled {
            p.drag((hill, y), (hill - 150.0 * to, y), 0.4, false);
            p.lift(hill - 150.0 * to, y);
        } else {
            p.tap(hill, y);
        }
        p.run(1.6);
        assert!(lie_there(&p) == ["try", "ask", "music"] && none(&p) && !p.did().contains("top tell"), "{what}: {:?}", lie_there(&p));
        let other: Vec<_> = (0..720 * 1100).filter(|i| p.out[*i] != rests[*i] && !((270..450).contains(&(i % 720)) && i / 720 > 1000)).map(|i| (i % 720, i / 720, rests[i], p.out[i])).collect();
        let ends = |at: fn(&(usize, usize, Color, Color)) -> usize| (other.iter().map(at).min(), other.iter().map(at).max());
        assert!(other.is_empty() && p.e.liquid.cloth.tip == tip, "{what}: it is as it was, but for {} dots from {:?} by {:?}: {:x?}", other.len(), ends(|o| o.0), ends(|o| o.1), &other[..other.len().min(4)]);
        // seven seconds, and it is gone for good; only now it is a question that was put away
        throws(&mut p);
        p.run(5.6);
        assert!(deepest(&p)[side] >= 76 && !p.did().contains("top tell"), "{what}: it is there for all of that");
        p.run(1.4);
        assert!(hills(&p, y) == [0; 2] && none(&p) && p.did().matches("top tell ask away").count() == 1, "{what}");
        assert!(!p.e.busy(), "{what}: and all of it rests");
    }
    // the last one lies under the edge in its own room; without it all of it gets shorter, and not before
    for slim in [false, true] {
        let mut p = pulled_down(&three[..1], slim);
        let (tip, none) = (p.e.liquid.cloth.tip, if slim { 356.3 } else { 347.3 });
        p.drag((180.0, FIRST_TILE), (40.0, FIRST_TILE), 0.2, false);
        p.lift(40.0, FIRST_TILE);
        p.run(6.0);
        assert!(p.e.tiles.is_empty() && p.e.liquid.cloth.tip == tip, "{} of {tip}", p.e.liquid.cloth.tip);
        p.run(2.4);
        assert!((p.e.liquid.cloth.tip - none).abs() < 0.1, "slim {slim}: {}", p.e.liquid.cloth.tip);
    }
    // another one thrown out: the first one is gone for good, and the edge has the second
    let mut p = pulled_down(&three, false);
    for (key, to) in [("ask", 1.0f32), ("try", -1.0)] {
        let y = tile_y(&p, key);
        p.drag((180.0, y), (180.0 + 130.0 * to, y), 0.2, false);
        p.lift(180.0 + 130.0 * to, y);
        p.run(1.2);
    }
    assert!(p.did().matches("top tell ask away").count() == 1 && hills(&p, FIRST_TILE)[0] > 30 && hills(&p, FIRST_TILE + 70.0)[1] == 0);
    p.tap(12.0, FIRST_TILE);
    p.run(1.4);
    assert!(lie_there(&p) == ["try", "music"] && p.e.lasting_keys().contains(&"try"));
    // all of it goes up: what is kept is gone, and it is a question that was put away; pulled down again nothing of it is there
    let mut p = pulled_down(&three, false);
    let y = tile_y(&p, "ask");
    p.drag((180.0, y), (320.0, y), 0.2, false);
    p.lift(320.0, y);
    p.run(1.0);
    p.did();
    p.e.close();
    p.run(1.5);
    assert!(p.did().contains("top tell ask away") && p.key() != "ask" && p.e.resting() == p.key().is_empty());
    p.drag((200.0, 6.0), (200.0, 215.0), 0.3, true);
    p.lift(200.0, 215.0);
    p.run(1.5);
    assert!(lie_there(&p) == ["try", "music"] && hills(&p, y) == [0; 2]);
    // a finger that goes up or down on a tile has all of it, and one that only touches a tile opens what it leads to
    p.drag((180.0, FIRST_TILE + 70.0), (186.0, FIRST_TILE), 0.2, false);
    assert!(p.e.under.iter().all(|u| u.is_empty()) && p.e.liquid.cloth.tip < p.e.liquid.cloth.first() - 40.0);
}

/// The page behind gets darker by what somebody pulls or opens over it, by one shade: the control center, Violet at the thumb, the island's steps. It only gets darker on the way there and only lighter on the way back.
#[test]
fn what_one_opens_makes_the_page_darker() {
    let _look = worn();
    for night in [false, true] {
        let shade = 256 - fp::afar::keeps(1.0, night);
        let away = |p: &Phone| { assert_eq!(p.soft(), 0, "nothing gets out of focus"); 256 - p.keeps() as i32 };
        let ways: [(&str, &dyn Fn(&mut Phone), &dyn Fn(&mut Phone), &dyn Fn(&mut Phone)); 3] = [
            ("the control center", &everything, &|p| { p.drag((180.0, 8.0), (182.0, 230.0), 0.3, true); p.lift(182.0, 230.0) }, &|p| p.e.close()),
            ("Violet at the thumb", &|p| { p.e.at_thumb = true; p.news("front /apps/home"); p.news("foot 1") }, &|p| p.news("thumb"), &|p| p.tap(180.0, 300.0)),
            ("the island", &|p| {
                p.news("front /apps/home");
                p.say("work", Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent").steps(&[("The tides", Step::Done), ("The curve", Step::Now), ("The tile", Step::Next)]));
                p.run(6.0);
            }, &|p| p.tap(180.0, 22.0), &|p| p.tap(180.0, 700.0)),
        ];
        for (name, before, opens, closes) in ways {
            let mut p = Phone::new();
            p.e.liquid.night = night;
            before(&mut p);
            p.run(2.0);
            assert_eq!(away(&p), 0, "{name}");
            opens(&mut p);
            let way: Vec<i32> = std::iter::repeat_with(|| { p.frame(); away(&p) }).take(110).collect();
            assert!(way.windows(2).all(|w| w[1] >= w[0]) && way[109] == shade, "{name}, night {night}: {way:?}");
            closes(&mut p);
            let way: Vec<i32> = std::iter::repeat_with(|| { p.frame(); away(&p) }).take(140).collect();
            assert!(way.windows(2).all(|w| w[1] <= w[0]) && way[139] == 0, "{name}, night {night}: {way:?}");
        }
    }
}

/// What comes by itself leaves the page as it is, whatever it says or asks and however long it stands there: Home would be dark until somebody answers, and nobody had asked for it. ("Violet is here", an update, a message, something installed,
/// something that is tried, what goes on, the battery, the volume.)
#[test]
fn what_comes_by_itself_leaves_the_page_as_it_is() {
    let _look = worn();
    let all = [
        ("an update", Say::ask("Violet 28 is here", "It takes one restart.", "Later", "Install").sign("system")),
        ("one that is ready", Say::ask("Violet 28 is ready", "Your phone restarts once.", "Later", "Restart").sign("system")),
        ("a message", Say::note("Moons is ready", "Built in 3 minutes")),
        ("something installed", Say::note("Tide Table", "Installed").key("Open")),
        ("something tried", Say::tries("Slim", "words")),
        ("a word", Say::word("Thinking", With::Dots).opens("/apps/agent")),
        ("music", Say::music("Low tide", "Harbour", true)),
    ];
    for night in [false, true] {
        for (name, say) in &all {
            let mut p = Phone::new();
            p.e.liquid.night = night;
            p.news("front /apps/home");
            p.say("x", say.clone());
            for i in 0..240 {
                p.frame();
                assert!(p.keeps() == 256 && p.soft() == 0, "{name}, night {night}, picture {i}: {}", p.said);
            }
            p.e.news("say x");
            p.run(1.5);
            assert_eq!(p.keeps(), 256);
        }
        // the volume by its keys, and a finger on that
        let mut p = in_card();
        p.e.liquid.night = night;
        p.e.news("volume 7 15 key");
        p.run(0.6);
        p.drag((120.0, ROW), (200.0, ROW), 0.3, false);
        assert_eq!((p.key().as_str(), p.keeps(), p.soft()), (".volume", 256, 0));
    }
}

/// Pushed up, all of it is gone before the next card stands there, and the page only gets lighter meanwhile; nor has a card its own picture on the black.
#[test]
fn a_card_comes_without_the_page_behind_it_flickering() {
    let _look = worn();
    let mut p = in_card();
    everything(&mut p);
    p.drag((180.0, 8.0), (182.0, 230.0), 0.3, true);
    p.lift(182.0, 230.0);
    p.run(1.2);
    p.drag((180.0, 500.0), (180.0, 300.0), 0.12, false);
    p.lift(180.0, 300.0);
    p.say("ask", Say::ask("Install Bigger drops?", "Your phone restarts once.", "Not now", "Install"));
    let mut was = p.keeps();
    for i in 0..90 {
        p.frame();
        assert!(p.keeps() >= was && p.soft() == 0, "frame {i}: dark again, {} after {was}", p.keeps());
        was = p.keeps();
    }
    assert_eq!((was, p.key()), (256, "ask".into()));
    for say in [Say::ask("Install Moons?", "Your phone restarts once.", "Not now", "Install"), Say::note("Moons is ready", "Built in 3 minutes")] {
        p.e.news("say ask");
        p.e.news("say x");
        p.run(1.5);
        p.say("x", say);
        for _ in 0..90 {
            p.frame();
            assert!(p.p.looks.last().is_some_and(|l| l.much == 0) && p.keeps() == 256, "{}", p.said);
        }
    }
}

/// She looks: the page gets darker once and is as it was, or goes out of focus and back (`fp.behind`). That is the system's to lay; here it is said how much of it there is, from the first moment on, and nothing of the edge lies on the page.
#[test]
fn she_looks_and_one_sees_it() {
    let _look = worn();
    for blurs in [false, true] {
        let mut p = Phone::new();
        p.e.see.blurs = blurs;
        let fog = |p: &Phone| p.said.split(' ').skip(10).take(3).map(|n| n.parse::<i32>().unwrap()).collect::<Vec<_>>();
        p.say("look", Say::looks("Looking").opens("/apps/agent"));
        let mut way = Vec::new();
        for _ in 0..140 {
            p.frame();
            way.push(if blurs { fog(&p) } else { vec![256 - p.keeps() as i32] });
            assert!((100..1600).all(|y| p.out[y * 720] >> 24 == 0 && p.out[y * 720 + 360] >> 24 == 0 && p.out[y * 720 + 719] >> 24 == 0), "nothing of its own runs down the page or round it");
            assert!(p.said.starts_with("top at ") && if blurs { p.keeps() == 256 } else { fog(&p) == [0, 0, 0] }, "one of the two alone: {}", p.said);
        }
        if blurs {
            let runs = way.iter().take_while(|f| f[1] > 0).count();
            assert!((104..=114).contains(&runs) && way[runs..].iter().all(|f| f == &[0, 0, 0]), "once, and then the page is as it was: {runs}");
            assert_eq!(way[0], [i32::MIN, 1, 0], "it is said before anything of it is seen");
            let top = way.iter().map(|f| f[1]).max().unwrap();
            assert!(way[..runs].iter().all(|f| f[0] == i32::MIN) && top > 780 && way[runs - 1][1] < 40, "all of the page alike, out of focus and back: {top}");
        } else {
            let way: Vec<i32> = way.iter().map(|w| w[0]).collect();
            let top = way.iter().position(|w| w == way.iter().max().unwrap()).unwrap();
            assert!(way[top] == 51 && way[0] == 0 && way[139] == 0 && way[..=top].windows(2).all(|w| w[1] >= w[0]) && way[top..].windows(2).all(|w| w[1] <= w[0]), "darker once, by the one shade: {way:?}");
        }
        // she looks on: nothing more
        for _ in 0..200 {
            p.frame();
            assert!(fog(&p) == [0, 0, 0] && p.keeps() == 256);
        }
        p.e.news("say look");
        p.run(2.5);
        assert!(p.e.resting() && p.said.starts_with("top at 0 256 0 "), "{}", p.said);
        p.frames = 0;
        p.run(2.0);
        assert_eq!(p.frames, 0);
        // who wants no movement reads the word
        p.e.still = true;
        p.say("look", Say::looks("Looking").opens("/apps/agent"));
        p.run(1.0);
        assert!(p.key() == "look" && fog(&p) == [0, 0, 0] && p.keeps() == 256);
    }
}

/// While somebody speaks the bars move and the light runs, and the edge of the black stands still (25 December, the owner: "edges not
/// smooth ... not buttery smooth").
#[test]
fn the_edge_stands_still_while_somebody_speaks() {
    let _look = worn();
    let mut p = Phone::new();
    p.say("agent", Say::word("Listening", With::Voice).opens("/apps/agent"));
    p.run(2.0);
    let edge = |p: &Phone| p.out[..720 * 100].iter().map(|c| c >> 24).collect::<Vec<_>>();
    let (at_first, bars) = (edge(&p), p.out[..720 * 88].to_vec());
    for i in 0..60 {
        p.e.level = (i % 7) as f32 / 7.0;
        p.frame();
        assert!(edge(&p) == at_first, "frame {i}");
    }
    assert!(bars != p.out[..720 * 88]);
}

/// The charge is a sign and a figure, small, and nothing larger comes of it (556 of the canvas; the owner: "I do not like the big charging feedback").
#[test]
fn the_charge_is_a_sign_and_a_figure() {
    let _look = worn();
    let mut p = Phone::new();
    p.run(6.0);
    p.e.told(phone::Facts { plugged: true, ..p.e.facts.clone() });
    p.run(1.2);
    assert!(p.key() == ".charge" && p.e.card.as_ref().unwrap().stands.small());
    let (x, w, h) = (p.e.liquid.x.value, p.e.liquid.w.value, p.e.liquid.h.value);
    assert!((x - liquid::CAMERA_X).abs() < 0.01 && w < 90.0 && (h - card::BEAD).abs() < 0.1, "{x} {w} {h}: the time and the charge keep their place");
    // touched it goes, and it is never larger than that
    p.tap(x + 40.0, 20.0);
    let mut most = 0.0f32;
    for _ in 0..60 {
        p.frame();
        most = most.max(p.e.liquid.h.value);
    }
    assert!(p.key().is_empty() && most < card::BEAD + 3.0, "{most}");
    p.run(1.0);
    assert!(p.e.resting() && p.e.tiles.is_empty());
}

/// The time, the signal, Wi-Fi and the charge step aside for what comes out of the camera, or stay: at rest each of them is there or not, never half; no black comes nearer than 6.5 points to one that stays; and none of them goes or
/// comes at once. Beside "Listening" the time and the charge stay (they stand further out since the charge has its figure in it, 27 December, late).
#[test]
fn what_stands_beside_a_word_is_there_or_not() {
    let _look = worn();
    let agent = |s: Say| s.opens("/apps/agent");
    let band = |p: &Phone| {
        let b: i32 = p.said.split(' ').nth(4).unwrap().parse().unwrap();
        [b >> 4 & 15, b >> 8 & 15, b >> 12 & 15]
    };
    for (s, stay) in [
        (agent(Say::word("Listening", With::Voice)), [true, false, false]),
        (agent(Say::word("Speaking", With::Voice)), [true, false, false]),
        (agent(Say::word("Working", With::Share(64))), [true, false, true]),
        (Say::word("Copied", With::Check).sign("copy"), [true, false, true]),
        (Say::music("Tin roof", "Mara", true), [true, true, true]),
        (Say::timer(761), [true, false, true]),
        (Say::tries("At your thumb", "look"), [false, false, false]),
        (Say::note("Tide Table is ready", "Built in 3 minutes").main_key("Open"), [false, false, false]),
    ] {
        let mut p = Phone::new();
        let small = !matches!(s.what, What::Note { .. });
        p.e.show_for_test(if small { Stands::Small(s.clone()) } else { Stands::Said(s.clone()) });
        let mut was = [0; 3];
        let mut goes = |p: &mut Phone, n: usize| {
            for _ in 0..n {
                p.frame();
                let now = band(p);
                assert!(now.iter().zip(&was).all(|(a, b)| a.abs_diff(*b) <= 12), "{:?}: from {was:?} to {now:?} in a picture", s.what);
                was = now;
            }
        };
        goes(&mut p, 90);
        assert_eq!(band(&p).map(|gone| gone < 2), stay, "{:?}", s.what);
        assert!(band(&p).iter().all(|gone| *gone == 0 || *gone > 13), "{:?}: half there, {:?}", s.what, band(&p));
        for (at, there) in STANDS.into_iter().zip(stay) {
            assert!(!there || p.e.liquid.reaches().0 < at - CLEAR + 0.1, "{:?}: {} at {at}", s.what, p.e.liquid.reaches().0);
        }
        p.e.news("say none");
        p.e.card = None;
        p.e.liquid.to(liquid::REST, None);
        goes(&mut p, 80);
        assert_eq!(band(&p), [0; 3]);
    }
}

/// And from each word to each other one as well: beside a word that is less wide than the one before, what stands there comes back whole. (After "Connecting" the time stood a little paler beside "Speaking" for as long as that.)
#[test]
fn what_stands_beside_the_next_word_is_there_or_not() {
    let _look = worn();
    let words = [("Connecting", With::Dots), ("Listening", With::Voice), ("Thinking", With::Dots), ("Speaking", With::Voice), ("Ended", With::Nothing), ("Reading", With::Dots)];
    for (first, a) in &words {
        for (then, b) in &words {
            let mut p = Phone::new();
            p.news("front /apps/maps");
            p.say("agent", Say::word(first, a.clone()).opens("/apps/agent"));
            p.run(1.4);
            p.say("agent", Say::word(then, b.clone()).opens("/apps/agent"));
            let band = |p: &Phone| {
                let b: i32 = p.said.split(' ').nth(4).unwrap().parse().unwrap();
                [b >> 4 & 15, b >> 8 & 15, b >> 12 & 15]
            };
            let mut was = band(&p);
            for i in 0..84 {
                p.frame();
                let now = band(&p);
                assert!(now.iter().zip(&was).all(|(a, b)| a.abs_diff(*b) <= 5), "{first}, {then}: from {was:?} to {now:?} in picture {i}");
                was = now;
            }
            assert!(was.iter().all(|gone| *gone == 0 || *gone > 13), "{then} after {first}: half there, {was:?}");
        }
    }
}

/// Pulled on to Violet the wide control center is one straight line with the page's round corners under it, all of them on the glass. (They were cut off a few points under the line: nothing was drawn lower than its middle.)
#[test]
fn pulled_on_the_page_under_it_keeps_its_corners() {
    let _look = worn();
    let mut p = Phone::new();
    p.drag((180.0, 8.0), (184.0, 240.0), 0.4, true);
    p.lift(184.0, 240.0);
    p.run(1.6);
    let foot = |p: &Phone, x: usize| (0..1600).take_while(|y| p.out[y * 720 + x] >> 24 == 255).count();
    p.drag((186.0, 292.0), (240.0, 500.0), 0.8, false);
    let line: Vec<usize> = (0..720).map(|x| foot(&p, x)).collect();
    assert!((120..600).all(|x| line[x].abs_diff(line[360]) <= 1) && line[360] > 900, "straight: {:?}", &line[120..130]);
    let deeper: Vec<usize> = [4, 12, 30, 60].map(|x| line[x] - line[360]).to_vec();
    assert!(deeper[0] > 60 && deeper.windows(2).all(|w| w[1] < w[0]) && (0..720).all(|x| line[x].abs_diff(line[719 - x]) <= 1), "round at both sides: {deeper:?}");
}

/// While an app is built the top says so (870 of the canvas): the word at the left with the light in it, her ring at the right, which closes as far as the work is. Done, it is whole and stands for a moment, and then what came of it is
/// said. There is no flower unless somebody has it from the OS Store (28 December 2026, the owner: "I don't want the flower as the base ... base I want our well designed ring").
#[test]
fn building_is_her_ring_that_closes() {
    let _look = worn();
    // (and with her dots, for whoever has those from the OS Store: then it is the outline of a tile, or of a phone, that closes as far)
    for (sign, as_) in [("made", "ring"), ("made:phone", "ring"), ("made", "dots"), ("made:phone", "dots")] {
        fp::look::put_on("work", as_);
        let work = |n: u8| Say::note("Tide Table", "Violet makes it").sign(sign).share(n, "Building").opens("/apps/agent");
        let mut p = Phone::new();
        p.news("front /apps/maps");
        p.say("work", work(10));
        p.run(6.0);
        assert!(p.key() == "work" && p.e.her.flower().is_none() && p.e.card.as_ref().unwrap().stands.small());
        // how much of the ring is a line: of so many directions from its middle those in which it is bright
        let closed = |p: &Phone| {
            let (x, y) = (2.0 * p.e.her.x(), 2.0 * liquid::CAMERA_Y);
            (0..120).filter(|i| { let (s, c) = (*i as f32 / 120.0 * std::f32::consts::TAU).sin_cos(); (12..26).any(|r| p.out[(y + r as f32 * s) as usize * 720 + (x + r as f32 * c) as usize] & 0xff > 200) }).count()
        };
        let mut was = closed(&p);
        for n in [30, 60, 97] {
            p.say("work", work(n));
            p.run(12.0);
            let now = closed(&p);
            // (a phone is higher than it is wide: seen from its middle its top is short and its sides are long)
            assert!(now > was + if as_ == "dots" { 4 } else { 12 }, "{sign}, {as_}: at {n} {now} of 120, after {was}");
            was = now;
        }
        p.news("say work");
        p.say("built", Say::note("Tide Table is ready", "Built in 3 minutes").sign("app:tide").main_key("Open").opens("/apps/agent"));
        let (mut whole, mut n) = (0, 0);
        while p.key() == "work" {
            p.frame();
            whole += usize::from(closed(&p) > 104);
            n += 1;
            assert!(n < 200, "it stands there for good");
        }
        assert!(p.key() == "built" && (sign != "made" || whole >= 40), "{sign}: whole for {whole} pictures of {n}");
    }
    fp::look::put_on("work", "ring");
}

/// **Whatever stands beside the camera has as much black at its left end as at its right one**, measured on the glass, from the end of the black to the first white of the word and from the last white of what ends it (28 December 2026, the
/// owner, of 891: "why is the ring off balance here, not the same padding and not well balanced", "why does it have so much padding to the right side"). The camera is the middle of all of it; her ring stands on the camera's line, a circle
/// whose middle is where it says. From one word to the next, while the island opens and open the same holds at every moment it is at rest; and in the control center her ring is in the glass's middle.
#[test]
fn what_stands_beside_the_camera_is_in_balance() {
    let _look = worn();
    let agent = |w: &str, with: With| Say::word(w, with).opens("/apps/agent");
    let steps = [("The tides", Step::Done), ("The curve", Step::Now), ("The tile", Step::Next)];
    // where the black begins and ends in the camera's row, and where the first and the last white is, but for a dot of dust
    let measure = |p: &Phone, what: &str| {
        // (opened its sides are straight from under its shoulders on)
        let row = if what == "opened" { 200 } else { 2 * liquid::CAMERA_Y as usize };
        let black: Vec<usize> = (0..720).filter(|x| p.out[row * 720 + x] >> 24 > 127).collect();
        let lit: Vec<usize> = (0..720).filter(|x| (24..66).filter(|y| p.out[y * 720 + x] & 0xff > 90).count() > 0).collect();
        let (left, right) = (lit[0] - black[0], black[black.len() - 1] - lit[lit.len() - 1]);
        assert!(left.abs_diff(right) <= 5, "{what}: {} at the left, {} at the right (points)", left as f32 / 2.0, right as f32 / 2.0);
        assert!((black[0] as i32 + black[black.len() - 1] as i32 - 719).abs() <= 1, "{what}: the camera is its middle");
        (left as f32 / 2.0, right as f32 / 2.0)
    };
    // her ring: as far over that line as under it, and as far to its left as to its right (by the light of each of its four quarters, over three seconds: a light goes round in it, and it is lit from the upper right a little)
    let round = |p: &mut Phone, (x, y): (f32, f32), what: &str| {
        let (mut sum, mut all) = ([0.0f32; 2], 0.0f32);
        for _ in 0..180 {
            p.frame();
            let n = if y > 40.0 { 48 } else { 24 };
            for (i, j) in (-n..n).flat_map(|j| (-n..n).map(move |i| (i, j))) {
                let v = (p.out[((2.0 * y) as i32 + j) as usize * 720 + ((2.0 * x) as i32 + i) as usize] & 0xff) as f32;
                (sum, all) = ([sum[0] + v * (i as f32 + 0.5), sum[1] + v * (j as f32 + 0.5)], all + v);
            }
        }
        assert!(sum.iter().all(|s| (s / all).abs() < if y > 40.0 { 5.0 } else { 2.5 }), "{what}: the middle of her ring is {:?} (device pixels) beside where it says", sum.map(|s| s / all));
    };
    let mut p = Phone::new();
    p.news("front /apps/maps");
    for (word, with) in [("Listening", With::Voice), ("Thinking", With::Dots), ("Speaking", With::Voice), ("Reading", With::Dots), ("On", With::Dots), ("Connecting", With::Dots)] {
        p.say("agent", agent(word, with));
        p.run(2.0);
        measure(&p, word);
    }
    p.news("say agent");
    p.say("work", Say::note("Tide Table", "Violet makes it").sign("made").share(100, "Building").opens("/apps/agent").steps(&steps));
    p.run(4.0);
    let small = measure(&p, "Building");
    let x = p.e.her.x();
    round(&mut p, (x, liquid::CAMERA_Y), "Building");
    p.tap(130.0, 20.0);
    p.run(1.2);
    assert!(p.e.liquid.isle.open());
    let open = measure(&p, "opened");
    round(&mut p, (isle::SIGN, liquid::CAMERA_Y), "opened");
    assert!((14.0..19.0).contains(&small.1) && (18.0..23.0).contains(&open.1), "{small:?} {open:?}");
    for (slim, wave) in FORMS {
        let mut p = Phone::new();
        (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave) = (slim, wave);
        p.drag((180.0, 8.0), (184.0, 240.0), 0.4, true);
        p.lift(184.0, 240.0);
        p.run(1.6);
        let (x, y, ..) = p.e.liquid.cloth.ring();
        assert_eq!(x, 180.0);
        round(&mut p, (x, y), "in the control center");
    }
    // the same for what is no word of hers
    for (what, s) in [("Copied", Say::word("Copied", With::Check).sign("copy")), ("Installed", Say::word("Installed", With::Check)), ("a timer", Say::timer(161))] {
        let mut p = Phone::new();
        p.news("front /apps/maps");
        p.say("it", s);
        p.run(if what == "a timer" { 9.0 } else { 0.9 });
        measure(&p, what);
    }
}

/// While an app is built and a flower is worn (from the OS Store: one that grows, or a blossom that opens), it stands at the right (870 of the canvas), and is as far as the work (the one that grows plays on to the next of its rests): it goes on with that, never back, and stands there and
/// breathes, thirty pictures a second and no more. Where nobody says how far it is it is the whole film, again and again. Done, it is soon in full bloom, stands so for a moment, and then what came of it is said, whichever of the two is
/// heard first; what failed or was stopped goes at once.
#[test]
fn the_flower_that_is_worn_grows_with_the_work() {
    let _look = worn();
    let work = |n: Option<u8>| {
        // (on her own page she says no more than that she builds)
        n.map_or_else(|| Say::word("Building", With::Dots).sign("made").opens("/apps/agent"), |n| Say::note("Tide Table", "Violet makes it").sign("made").share(n, "Building").opens("/apps/agent"))
    };
    let ready = Say::note("Tide Table is ready", "Built in 3 minutes").sign("app:tide").main_key("Open").opens("/apps/agent");
    // the white right of the camera
    let ink = |p: &Phone| (12..76).flat_map(|y| (400..540).map(move |x| (x, y))).map(|(x, y)| (p.out[y * 720 + x] & 255) as f32 / 255.0).sum::<f32>();
    // (how long its film is, and where it stands with 40 and with 80 per cent of the work)
    for (worn, long, at_40, at_80) in [("flower", 100.0 / 12.0f32, 34.0 / 12.0f32, 46.0 / 12.0f32), ("blossom", 9.0, 0.4 * 5.2, 0.8 * 5.2)] {
        fp::look::put_on("work", worn);
        let begin = |n: Option<u8>| {
            let mut p = Phone::new();
            p.news("front /apps/maps");
            p.say("work", work(n));
            p.run(12.0);
            assert!(p.key() == "work" && p.e.her.flower().is_some(), "it is a word by now");
            p
        };
        // (for the eye, FLOWER_SHEET=DIR: the top of the glass at eight shares, one under the other)
        if let Ok(dir) = std::env::var("FLOWER_SHEET") {
            let mut out = format!("P6 720 {} 255\n", 8 * 88).into_bytes();
            for n in [5, 20, 35, 50, 65, 80, 90, 99] {
                let p = begin(Some(n));
                out.extend(p.out[..720 * 88].iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
            }
            std::fs::write(format!("{dir}/edge-{worn}.ppm"), out).unwrap();
        }
        // it goes on with the work, softly and never back; and it wants no picture for itself between two beats
        let mut p = begin(Some(40));
        let film = |p: &Phone| p.e.her.film().0;
        assert!((film(&p) - at_40).abs() < 0.1, "{worn}: {}", film(&p));
        p.say("work", work(Some(80)));
        let (mut was, mut lit) = (film(&p), ink(&p));
        for i in 0..420 {
            p.frame();
            let (is, now) = (film(&p), ink(&p));
            assert!(is >= was - 1e-3 && is - was < 0.08 && !p.e.grows(), "{worn} {i}: {was} to {is}");
            // (drawing by drawing its leaves go up and down: that is more at once than when it only grows)
            assert!((now - lit).abs() < if worn == "flower" { 0.3 } else { 0.12 } * lit.max(120.0), "{worn} {i}: {lit} to {now}");
            (was, lit) = (is, now);
        }
        assert!((was - at_80).abs() < 0.1, "{worn}: {was}");
        // (it is another one with every other picture of the panel at most, and the drawn one no more than twelve times a second)
        let mut others = 0;
        let flower = |p: &Phone| (12..76).flat_map(|y| (p.e.her.x() as usize * 2 - 26..p.e.her.x() as usize * 2 + 26).map(move |x| y * 720 + x)).map(|i| p.out[i]).collect::<Vec<_>>();
        let mut last = flower(&p);
        for _ in 0..240 {
            p.frame();
            let is = flower(&p);
            others += usize::from(is != last);
            last = is;
        }
        assert!((20..=if worn == "flower" { 50 } else { 125 }).contains(&others), "{worn}: {others} of 240");
        // nobody says how far it is
        let mut p = begin(None);
        let mut starts = 0;
        let mut was = film(&p);
        for _ in 0..(2.0 * long * 60.0) as usize {
            p.frame();
            starts += usize::from(film(&p) < was);
            was = film(&p);
        }
        assert_eq!(starts, 2, "{worn}");
        // it is done
        for (first, share) in [("it is ready", Some(97)), ("it goes on no more", Some(97)), ("it is ready", Some(20))] {
            let mut p = begin(share);
            if first == "it is ready" {
                p.say("built", ready.clone());
                p.run(0.1);
                p.news("say work");
            } else {
                p.news("say work");
                p.run(0.1);
                p.say("built", ready.clone());
            }
            let (mut whole, mut n) = (0, 0);
            while p.key() == "work" {
                p.frame();
                whole += usize::from(p.e.her.flower() == Some(true));
                n += 1;
                assert!(n < 200, "{worn}, {first}: it stands there for good");
            }
            assert!(p.key() == "built" && whole >= 45, "{worn}, {first} at {share:?}: in bloom for {whole} pictures of {n}");
            p.run(12.0);
            assert!(p.key().is_empty() && !p.e.busy(), "{worn}, {first}");
        }
        // stopped on its way; and where another word comes instead it goes as far as it was, and is never whole for that
        let mut p = begin(Some(40));
        p.news("say work");
        p.run(0.6);
        assert!(p.key().is_empty() && !p.e.grows());
        let mut p = begin(Some(40));
        let was = ink(&p);
        p.news("say work");
        p.say("agent", Say::word("Thinking", With::Dots).opens("/apps/agent"));
        for i in 0..8 {
            p.frame();
            assert!(ink(&p) < was.max(20.0) * 1.35, "{worn}, picture {i}: {} after {was}", ink(&p));
        }
    }
}

/// Her ring at the top hears the voice (nobody had told it one: while she listened or spoke it was a circle that hardly moved): the louder she is, the wider it is.
#[test]
fn the_ring_at_the_top_goes_with_the_voice() {
    let _look = worn();
    let wide = |voice: f32| {
        let mut p = Phone::new();
        p.say("agent", Say::word("Speaking", With::Voice).opens("/apps/agent"));
        p.e.level = voice;
        p.run(1.5);
        let (x, y) = ((2.0 * p.e.her.x()).round(), 2.0 * liquid::CAMERA_Y);
        let lit: Vec<(f32, f32)> = (0..60).flat_map(|j| (0..60).map(move |i| (i as f32 - 29.5, j as f32 - 29.5))).map(|(i, j)| (i.hypot(j), (p.out[(y + j) as usize * 720 + (x + i) as usize] & 0xff) as f32)).collect();
        lit.iter().map(|l| l.0 * l.1).sum::<f32>() / lit.iter().map(|l| l.1).sum::<f32>()
    };
    let (quiet, loud) = (wide(0.0), wide(0.9));
    assert!(loud > quiet * 1.15, "{quiet} and {loud}");
}

/// From one word to another nothing cuts (872, the owner, 28 December: "it's just glitching ... the switch between thinking, loading, listening is super weird, it just cuts"). The black goes to its new width in one movement that
/// does not swing, also when a third word comes in the middle of it; the old word is gone before the new one is clear, and there is hardly a moment without either; her sign is one and goes along; and nothing lies there of before. Words that come faster than one could read them are gathered,
/// and one that is taken back a moment before the next is said closes nothing.
#[test]
fn from_one_word_to_another_nothing_cuts() {
    let _look = worn();
    let agent = |w: &str, with: With| Say::word(w, with).opens("/apps/agent");
    let page: Vec<Color> = vec![0xffff_ffff; 720 * 1600];
    let mut p = Phone::new();
    p.news("front /apps/maps");
    p.on_glass(&page);
    p.say("agent", agent("Listening", With::Voice));
    p.run(1.5);
    let ink = |p: &Phone, x: std::ops::Range<usize>| (0..88).flat_map(|y| x.clone().map(move |x| (x, y))).map(|(x, y)| (p.out[y * 720 + x] & 255) as f32 / 255.0).sum::<f32>();
    let goes = |p: &mut Phone, n: usize, what: &str| {
        let to = p.e.liquid.w.target;
        let from = p.e.liquid.w.value;
        let mut none = 0;
        for i in 0..n {
            let (was, x) = (p.e.liquid.w.value, p.e.her.x());
            p.frame();
            let now = p.e.liquid.w.value;
            assert!((now - was).abs() < 4.0 && now <= from.max(to).max(was) + 0.3 && now >= from.min(to).min(was) - 0.3, "{what}, {i}: {was} to {now}, from {from} to {to}");
            assert!((p.e.liquid.h.value - card::BEAD).abs() < 0.01 && p.e.liquid.bow.value.abs() < 0.01, "{what}, {i}: it is as deep as it was");
            assert!((p.e.her.x() - x).abs() < 3.0 && p.e.her.is(), "{what}, {i}: her sign is one, and goes along");
            assert!(ink(p, 390..640) > 5.0, "{what}, {i}: {} of a sign", ink(p, 390..640));
            let (new, old) = (p.e.card.as_ref().map_or(0.0, |c| c.here.value), p.e.old.iter().map(|c| c.here.value).fold(0.0f32, f32::max));
            assert!(new.min(old) < 0.14, "{what}, {i}: {new} of the new word and {old} of the old one");
            none = if new.max(old) < 0.2 { none + 1 } else { 0 };
            assert!(none <= 5, "{what}, {i}: there is no word for {none} pictures");
            assert!(p.whole.as_mut().unwrap().left_over().is_empty(), "{what}, {i}");
        }
    };
    p.say("agent", agent("Thinking", With::Dots));
    goes(&mut p, 24, "to a shorter one");
    p.say("agent", agent("Connecting", With::Dots));
    goes(&mut p, 9, "to a longer one");
    p.run(0.4);
    p.say("agent", agent("Speaking", With::Voice));
    goes(&mut p, 60, "and on");
    p.news("say agent");
    p.run(0.05);
    p.say("work", Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent"));
    goes(&mut p, 80, "taken back, and another one said");
    assert_eq!(p.key(), "work");
    // three in a fifth of a second: the last one is said
    p.news("say work");
    p.say("agent", agent("Thinking", With::Dots));
    p.run(0.6);
    let mut said = Vec::new();
    for w in ["Reading", "Writing", "Looking"] {
        p.say("agent", agent(w, With::Dots));
        for _ in 0..4 {
            p.frame();
            if let Some(Stands::Small(Say { what: What::Word { word, .. }, .. })) = p.e.card.as_ref().map(|c| &c.stands) {
                said.push(word.clone());
            }
        }
    }
    p.run(0.6);
    said.dedup();
    assert!(!said.contains(&"Writing".to_string()) && matches!(&p.e.card.as_ref().unwrap().stands, Stands::Small(Say { what: What::Word { word, .. }, .. }) if word == "Looking"), "{said:?}");
    // the light goes on by one clock
    assert!(p.e.card.as_ref().unwrap().shines < p.e.card.as_ref().unwrap().since);
    p.news("say agent");
    p.run(2.4);
    assert!(p.key().is_empty() && p.e.resting());
}

/// What is built is opened from the word (871 and 892: "I want to be able to close and open it, more like 590 with the agent button; and when closing it goes to the dynamic island on top"; 901: "with some edge space left and right it would be superior"; and of one 8 from the glass: "too wide ... I want this card to have the same width as the other pop ups"). A
/// finger has it one to one, a touch opens it and one beside it closes it; it can be caught at any moment. It is one black from the first picture to the last, only gets more on its way down and less on its way up, and the last
/// picture of either way is the one that stands there: nothing jumps at an end. Her ring at the end of its first row leads to her page.
#[test]
fn the_island_opens_and_closes_as_one() {
    let _look = worn();
    let page: Vec<Color> = (0..720 * 1600).map(|i| if i / 720 % 60 < 4 { 0xffb0_b0b0 } else { 0xfff4_f4f4 }).collect();
    let work = Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent").steps(&[("The tides", Step::Done), ("The curve", Step::Now), ("The tile", Step::Next), ("Try it", Step::Next)]);
    let begin = || {
        let mut p = Phone::new();
        p.news("front /apps/maps");
        p.e.facts.mac = Some(("Mac".into(), true));
        p.on_glass(&page);
        p.say("work", work.clone());
        p.run(3.0);
        assert!(p.key() == "work" && p.e.card.as_ref().unwrap().stands.small() && p.e.liquid.h.target == card::BEAD, "it is a word from the start");
        p.did();
        p
    };
    let black = |p: &Phone| p.out.iter().map(|c| c >> 24 == 255).collect::<Vec<bool>>();
    let deep = |p: &Phone| (0..1600).take_while(|y| p.out[y * 720 + 360] >> 24 == 255).count() as f32 / 2.0;
    // `grows`: nothing that was black is not (or the other way round), and it goes by a step at a time
    let goes = |p: &mut Phone, n: usize, grows: bool, what: &str| {
        let (mut was, mut foot) = (black(p), deep(p));
        for i in 0..n {
            p.frame();
            let (now, to) = (black(p), deep(p));
            let wrong = was.iter().zip(&now).filter(|(a, b)| if grows { **a && !**b } else { !**a && **b }).count();
            assert!(wrong < 60, "{what}, {i}: {wrong} pixels go the other way");
            assert!((to - foot).abs() < 46.0, "{what}, {i}: from {foot} to {to}");
            assert!(p.whole.as_mut().unwrap().left_over().is_empty(), "{what}, {i}");
            let notched: Vec<_> = notches(&p.out).into_iter().filter(|n| n.1 > 100).collect();
            assert!(notched.is_empty(), "{what}, {i}: {:?}", &notched[..notched.len().min(5)]);
            (was, foot) = (now, to);
        }
    };
    let mut p = begin();
    let word = p.out.clone();
    let differ = |a: &[Color], b: &[Color]| a.iter().zip(b).filter(|(a, b)| (*a >> 24).abs_diff(*b >> 24) > 12).count();
    // a touch opens it, one beside it closes it
    p.tap(130.0, 20.0);
    goes(&mut p, 60, true, "touched");
    assert!(p.e.liquid.isle.open() && !p.e.liquid.moving() && !p.did().contains("open "), "it leads nowhere yet");
    let open = p.out.clone();
    let full = deep(&p);
    assert_eq!(full, 204.0);
    // (it is the card a question stands in, dot for dot where that has its shoulders, its sides and its corners: nothing at the camera has another shape)
    let mut asks = Phone::new();
    asks.say("ask", Say::ask("Send it?", "To Mara", "Not now", "Send").sign("none"));
    asks.run(2.0);
    let low = deep(&asks);
    let edge = |p: &Phone, foot: f32, from_foot: bool| (0..170).map(|y| { let y = if from_foot { (2.0 * foot) as usize - 1 - y } else { y }; (0..360).map(|x| p.out[y * 720 + x] >> 24).sum::<u32>() / 64 }).collect::<Vec<_>>();
    for foot in [false, true] {
        let (a, b) = (edge(&p, full, foot), edge(&asks, low, foot));
        assert!(a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 1), "at its foot {foot}: {a:?} and {b:?}");
    }
    // (28 of the page at each side, down to where it rounds; and nothing of it is another colour than black there)
    for y in [130usize, 220, 300] {
        assert!([0, 54, 665, 719].iter().all(|x| p.out[y * 720 + x] >> 24 == 0) && [57, 662].iter().all(|x| p.out[y * 720 + x] >> 24 == 255), "{y}: 28 of the page beside it");
    }
    let lit = |p: &Phone, y: f32| (90..620).map(|x| p.out[(2.0 * y) as usize * 720 + x] & 255).max().unwrap();
    assert!((0..4).all(|i| lit(&p, 66.0 + 36.0 * i as f32) > 120) && lit(&p, 84.0) == 0 && p.keeps() == 205, "four steps, and a shade behind");
    let place = p.said.split(' ').skip(2).map(|w| w.parse::<i32>().unwrap()).collect::<Vec<_>>();
    assert!(place[7] == 1 && place[9] == 0, "every finger is its own, and nothing is out of focus: {place:?}");
    p.tap(100.0, 100.0);
    p.run(0.3);
    assert!(p.e.liquid.isle.open(), "a touch on what stands there does nothing");
    p.tap(100.0, 500.0);
    goes(&mut p, 60, false, "closed");
    assert!(!p.e.liquid.isle.is() && p.key() == "work" && !p.e.liquid.moving() && differ(&word, &p.out) == 0, "it is the word again, dot for dot: {}", differ(&word, &p.out));
    // pulled by a hand, one to one; caught on its way back, and pulled on
    p.event(TOUCH_DOWN, 200.0, 24.0, 0);
    let mut was = deep(&p);
    for i in 1..=50 {
        p.event(TOUCH_MOVE, 200.0, 24.0 + 3.0 * i as f32, 0);
        p.frame();
        let now = deep(&p);
        assert!(i < 3 || (now - was - 3.0).abs() < 0.8, "{i}: it goes with the finger, {was} to {now}");
        // (the time ends 122 from the middle: it is gone before the black is there)
        let (reach, gone) = (p.e.liquid.reaches().0, p.said.split(' ').nth(4).unwrap().parse::<i32>().unwrap() >> 4 & 15);
        assert!(reach < 122.0 - 3.0 || gone == 15, "{i}: the black is {reach} from the middle, and {gone} of 15 of the time is gone");
        was = now;
    }
    p.event(TOUCH_UP, 200.0, 174.0, 0);
    goes(&mut p, 60, true, "let go of past half of its way");
    assert_eq!(differ(&open, &p.out), 0, "it is what a touch opened");
    p.event(TOUCH_DOWN, 180.0, 240.0, 0);
    for i in 1..=8 {
        p.event(TOUCH_MOVE, 180.0, 240.0 - 14.0 * i as f32, 0);
        p.frame();
    }
    p.event(TOUCH_UP, 180.0, 128.0, 0);
    goes(&mut p, 5, false, "thrown up");
    let at = p.e.liquid.isle.at();
    p.event(TOUCH_DOWN, 90.0, 300.0, 0);
    (0..5).for_each(|_| p.frame());
    assert_eq!(p.e.liquid.isle.at(), at, "caught it stands still");
    p.event(TOUCH_MOVE, 90.0, 306.0, 0);
    p.event(TOUCH_MOVE, 90.0, 480.0, 0);
    p.frame();
    p.event(TOUCH_UP, 90.0, 480.0, 0);
    p.run(1.2);
    assert!(p.e.liquid.isle.open() && differ(&open, &p.out) == 0);
    // a message that comes meanwhile waits; what is done is whole, closes, and then it is said
    p.say("built", Say::note("Tide Table is ready", "Built in 3 minutes").sign("app:tide").main_key("Open").opens("/apps/agent"));
    p.news("say work");
    p.run(4.5);
    assert!(p.key() == "built" && !p.e.liquid.isle.is(), "{}", p.key());
    // her ring leads to her page
    let mut p = begin();
    p.tap(130.0, 20.0);
    p.run(1.0);
    p.did();
    p.tap(isle::SIGN, 22.0);
    assert!(p.did().contains("open /apps/agent"));
    goes(&mut p, 40, true, "to her page");
    assert!(p.out.iter().all(|c| c >> 24 == 255), "all of the glass");
    p.news("front /apps/agent");
    p.run(2.6);
    assert!(p.e.resting() && p.out.iter().all(|c| *c == 0));
}

/// Something is tried (557; anew on 27 December: "the icon there makes no sense, and also just saying Trying makes no sense"): its name stands beside the camera for as long as it is on, and Keep, which is a key. Touched
/// anywhere else it asks whether it stays, with two keys as every question; let alone it is its name again. What is answered is told, once; and what stays says so with a check, for a second.
#[test]
fn something_tried_says_its_name_and_asks_whether_it_stays() {
    let _look = worn();
    let begin = || {
        let mut p = Phone::new();
        p.say("try", Say::tries("Slim", "look"));
        p.run(1.5);
        p
    };
    let small = |p: &Phone| p.key() == "try" && p.e.card.as_ref().unwrap().stands.small();
    let asks = |p: &Phone| p.key() == "try" && matches!(&p.e.card.as_ref().unwrap().stands, Stands::Said(_));
    let mut p = begin();
    assert!(small(&p) && p.e.tiles.len() == 1, "it lies in what is pulled down, too");
    p.run(30.0);
    assert!(small(&p), "until somebody says what is to be of it");
    // the name at the left, Keep at the right, whiter than that
    let lit = |p: &Phone, x: std::ops::Range<usize>| (24..60).flat_map(|y| x.clone().map(move |x| (x, y))).map(|(x, y)| p.out[y * 720 + x] & 255).max().unwrap();
    let (left, right) = (200..320, 400..520);
    assert!(lit(&p, right.clone()) > 240 && (120..200).contains(&lit(&p, left.clone())), "{} {}", lit(&p, left.clone()), lit(&p, right.clone()));
    p.tap(130.0, 20.0);
    p.run(1.0);
    assert!(asks(&p) && p.e.liquid.h.value > 110.0);
    p.tap(180.0, 48.0);
    p.run(1.0);
    assert!(small(&p), "a touch beside its keys answers nothing");
    p.tap(130.0, 20.0);
    p.run(7.5);
    assert!(small(&p) && (p.e.liquid.h.value - card::BEAD).abs() < 0.5, "let alone it is its name again");
    // Keep, beside the camera and in the question: told once, and a check for a second, whatever Home says meanwhile
    for asked in [false, true] {
        let mut p = begin();
        if asked {
            p.tap(130.0, 20.0);
            p.run(1.0);
        }
        p.did();
        if asked { p.tap(250.0, 90.0) } else { p.tap(232.0, 20.0) }
        let did = p.did();
        assert!(did.matches("top tell try yes").count() == 1 && did.contains("commit") && p.e.tiles.is_empty(), "{did}");
        p.news("say try");
        p.run(0.75);
        assert!(p.key() == ".kept" && lit(&p, left.clone()) > 240 && lit(&p, right.clone()) > 240 && (p.e.liquid.h.value - card::BEAD).abs() < 1.0, "its name and a check");
        p.tap(232.0, 20.0);
        assert!(!p.did().contains("tell") && p.key() == ".kept", "there is nothing more to touch");
        p.run(1.2);
        assert!(p.key().is_empty() && p.e.lasting_keys().is_empty());
    }
    // it goes back
    let mut p = begin();
    p.tap(130.0, 20.0);
    p.run(1.0);
    p.did();
    p.tap(110.0, 90.0);
    assert!(p.did().contains("top tell try no"));
    p.run(1.0);
    assert!(p.key().is_empty() && p.e.tiles.is_empty());
    // in what is pulled down it is a tile: Keep there does the same, and the tile says so before it goes; a touch beside that asks
    for keep in [true, false] {
        let mut p = begin();
        p.drag((200.0, 6.0), (200.0, 215.0), 0.3, true);
        p.lift(200.0, 215.0);
        p.run(1.4);
        p.did();
        p.tap(if keep { 314.0 } else { 120.0 }, FIRST_TILE);
        assert_eq!(p.did().contains("top tell try yes"), keep);
        if keep {
            p.news("say try");
        }
        p.run(0.6);
        assert_eq!((p.e.open, p.e.shown_tiles()), (keep, 1), "its tile says so");
        p.run(1.4);
        assert!(if keep { p.e.open && p.e.shown_tiles() == 0 && p.e.lasting_keys().is_empty() } else { asks(&p) });
    }
}

/// A question closes to something small: what stood in it goes, and does not come back. (The picture of the small one lies where another was drawn before, and of that all that lay further down was seen for six pictures: the
/// question again, and its white key.) And while it opens and closes a white key is never cut by the edge.
#[test]
fn what_goes_does_not_come_back() {
    let _look = worn();
    let mut p = Phone::new();
    p.say("try", Say::tries("Slim", "look"));
    p.run(1.5);
    let under = |p: &Phone, y: std::ops::Range<usize>| y.flat_map(|y| (60..660).map(move |x| (x, y))).map(|(x, y)| if p.out[y * 720 + x] >> 24 == 255 { p.out[y * 720 + x] & 255 } else { 0 }).max().unwrap();
    // (the last three points of the black over the page have nothing white in them)
    let cut = |p: &Phone| {
        let foot = (p.e.liquid.h.value * 2.0) as usize;
        foot > 130 && under(p, foot - 6..foot) > 70
    };
    for (x, y) in [(250.0, 90.0), (110.0, 90.0)] {
        p.say("try", Say::tries("Slim", "look"));
        p.run(1.5);
        p.event(TOUCH_DOWN, 130.0, 20.0, 0);
        p.event(TOUCH_UP, 130.0, 20.0, 0);
        for i in 0..60 {
            p.frame();
            assert!(!cut(&p), "picture {i}: a key is in the edge as it opens");
        }
        assert!(under(&p, 140..260) > 250);
        p.tap(x, y);
        let mut gone = false;
        for i in 0..60 {
            p.frame();
            let now = under(&p, 124..400);
            assert!(!cut(&p), "picture {i}: a key is in the edge as it closes");
            assert!(!gone || now < 60, "picture {i}: {now} of it is back");
            gone |= now < 40;
        }
        assert!(gone);
        p.news("say try");
        p.run(2.0);
    }
}

/// How near what is lit in the rows `on` comes to where the black ends, at right angles to that wherever it bends; and how near to its straight sides and its foot (points). The glass's own sides are such, too.
/// `least`: from which light on something is seen.
fn rooms(p: &Phone, on: std::ops::Range<usize>, least: u32) -> (f32, f32) {
    let at = |x: usize, y: usize| p.out[y * 720 + x];
    let black = |x: usize, y: usize| at(x, y) >> 24 >= 128;
    let foot = (0..1590).rev().find(|&y| (0..720).any(|x| black(x, y))).unwrap() + 1;
    // (its edge: a place in it beside one that is not)
    let edge: Vec<(f32, f32)> = (1..foot + 1).flat_map(|y| (1..719).map(move |x| (x, y))).filter(|&(x, y)| black(x, y) != black(x - 1, y) || black(x, y) != black(x, y - 1)).map(|(x, y)| (x as f32, y as f32)).collect();
    // (its sides are straight where it is as wide as here)
    let wide: Vec<usize> = (0..720).filter(|&x| black(x, 180.min(foot / 2))).collect();
    let (mut bend, mut side) = (f32::MAX, f32::MAX);
    for y in on {
        let lit = |&x: &usize| black(x, y) && at(x, y) & 255 > least;
        let (Some(l), Some(r)) = ((0..720).find(lit), (0..720).rev().find(lit)) else { continue };
        side = side.min((l - wide[0]) as f32).min((wide[wide.len() - 1] - r) as f32).min((foot - y) as f32);
        for x in [l, r + 1] {
            bend = bend.min(edge.iter().map(|e| (e.0 - x as f32).hypot(e.1 - y as f32 - 0.5)).fold(f32::MAX, f32::min));
        }
    }
    (bend / 2.0, side / 2.0)
}

/// Nothing stands nearer to a bend than to a side (the lead, of the slim control center: "the last row stands much nearer to the bend than the row over it does to the side"): in what is pulled down, in both its forms, and in
/// every card.
#[test]
fn nothing_stands_nearer_to_a_bend_than_to_a_side() {
    let _look = worn();
    for (slim, wave) in FORMS {
        for tiles in [false, true] {
            let mut p = in_card();
            (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave) = (slim, wave);
            if tiles {
                p.say("music", Say::music("Tin roof", "Mara", true).opens("/apps/music"));
                p.run(1.0);
            }
            p.drag((200.0, 6.0), (200.0, 215.0), 0.3, true);
            p.lift(200.0, 215.0);
            p.run(2.0);
            let row = |y: f32, high: f32, least: u32| rooms(&p, ((y - high) * 2.0) as usize..((y + high) * 2.0) as usize, least);
            let (over, last) = (row(LIGHT, 13.0, 0x70), row(VOLUME, 13.0, 0x70));
            assert!(over.0 >= over.1 - 0.5 && last.0 >= last.1 - 0.6 && last.0 >= over.1, "slim {slim}, wave {wave}: the light {over:?}, the sound {last:?}");
            if tiles {
                // (the box itself)
                let last = row(FIRST_TILE, 33.0, 0x0c);
                assert!(last.0 >= last.1 - 0.6, "slim {slim}, wave {wave}: the last tile {last:?}");
            }
        }
    }
    let agent = |s: Say| s.opens("/apps/agent");
    use violet::top::Step;
    for (what, s, least) in [
        ("a message", Say::note("Bigger drops", "On your phone").sign("app:music").key("Undo"), 0x20),
        // (a line of words has corners of its own that come near a round one, and the softer curve of a card is not quite round a key's end: a tenth of the room may go to that)
        ("one without a sign", Say::note("Bigger drops", "Your phone is as it was before").key("Undo"), 0x70),
        ("one line", Say::note("Bigger drops", ""), 0x70),
        ("how far", Say::note("Tide Table", "Building").share(62, "").sign("ring:build"), 0x70),
        ("its steps", Say::note("Tide Table", "Building").sign("made").steps(&[("Reading", Step::Done), ("Drawing the curve", Step::Now), ("Install it", Step::Next)]), 0x70),
        ("a question", Say::ask("Install Tide Table?", "It may use the network.", "Not now", "Install").sign("ring:hand"), 0x20),
        ("one without a sign", Say::ask("Install Tide Table?", "It may use the network.", "Not now", "Install").sign("none"), 0x20),
        ("what is tried", Say::tries("Slim", "look"), 0x20),
        ("what plays", Say::music("Tin roof", "Mara", true), 0x20),
        ("a timer", Say::timer(754), 0x20),
        ("a word of hers", agent(Say::word("Listening", With::Voice)), 0x70),
        ("a word and a sign", Say::word("Copied", With::Check).sign("copy"), 0x70),
    ] {
        let mut p = in_card();
        p.e.show_for_test(Stands::Said(s));
        p.run(1.2);
        let (bend, side) = rooms(&p, 0..CARD_ROWS, least);
        assert!(bend >= side * 0.9, "{what}: {bend} from a bend, {side} from a side");
    }
    for v in ["0", "7", "15"] {
        let mut p = in_card();
        p.news(&format!("volume {v} 15 key"));
        p.run(1.1);
        let (bend, side) = rooms(&p, 0..CARD_ROWS, 0x70);
        assert!(bend >= side * 0.9 && (19.0..=21.5).contains(&side), "the volume at {v}: {bend} from a bend, {side} from a side");
    }
}

/// The volume to choose from (TOPEDGE_CHOICE=DIR, TOPEDGE_PAGE a page): the card there is, and a calmer one that nobody built, which stays in the line of the time: the speaker left of the camera, the line right of it.
#[test]
fn the_volume_and_a_calmer_one() {
    let (Ok(dir), Some(page)) = (std::env::var("TOPEDGE_CHOICE"), std::env::var("TOPEDGE_PAGE").ok().and_then(|p| std::fs::read(p).ok())) else { return };
    let _look = worn();
    let page: Vec<Color> = page.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], 255])).collect();
    for v in [8, 15, 0] {
        let mut p = in_card();
        p.news(&format!("volume {v} 15 key"));
        p.run(1.0);
        p.part(&dir, &format!("card-{v}"), &page, Rect::new(0, 0, 720, 260));
        let mut p = in_card();
        p.e.show_for_test(Stands::Small(Say::word("", With::Nothing)));
        p.run(0.5);
        p.e.liquid.set(liquid::Shape { x: 180.0, w: 114.0, h: card::BEAD, r: card::BEAD / 2.0, k: 28.0 });
        p.frame();
        let mut cv = Canvas::new(720, 1600);
        cv.px.copy_from_slice(&p.out);
        let mut line = violet::faceplate::slider::Slider::new(violet::faceplate::slider::LINE, 62.0, 15, v as f32 / 15.0);
        let tones = violet::faceplate::slider::Tones { empty: fp::dark::KEY, full: draw::WHITE, ink: draw::WHITE, soft: draw::WHITE, on: draw::BLACK, grip: draw::WHITE };
        signs::draw(&mut cv, "mute", 180.0 - 114.0 + 14.0, liquid::CAMERA_Y - 11.0, 22.0, 1.8, draw::WHITE, if v == 0 { 1.0 } else { 0.0 });
        line.step(0.016, true);
        line.draw(&mut cv, &p.f, 180.0 + 114.0 - 18.0 - 62.0, liquid::CAMERA_Y - 6.0, &tones, violet::faceplate::slider::Head::Nothing, "");
        p.out.copy_from_slice(&cv.px);
        p.part(&dir, &format!("calm-{v}"), &page, Rect::new(0, 0, 720, 260));
    }
}

/// In the control center the volume's line is as long as the light's, also when the phone said how loud it is just before that was pulled down, or while it comes. (In its own card it is
/// shorter, and stood here as short as there: seen on the phone, 27 December.)
#[test]
fn the_volumes_line_is_as_long_as_the_lights() {
    let _look = worn();
    for slim in [false, true] {
        for when in [None, Some(0), Some(6), Some(20), Some(60)] {
            let mut p = Phone::new();
            p.e.liquid.cloth.slim = slim;
            p.news("volume 8 15");
            // (at rest what a pull brings is drawn ahead, in pieces, a picture of time between them)
            for _ in 0..120 {
                p.frame();
                if !p.e.busy() {
                    p.idles_a_little();
                }
            }
            p.drag((180.0, 8.0), (184.0, 240.0), 0.3, true);
            p.lift(184.0, 240.0);
            for n in 0..120 {
                if when == Some(n) {
                    p.news("volume 9 15");
                }
                p.frame();
            }
            let plan = p.e.plan();
            let (x, long) = plan.line();
            for row in 0..2 {
                let seen = |at: f32| p.out[(plan.lines[row].unwrap() * 2.0) as usize * 720 + (at * 2.0) as usize] & 0xff_ffff;
                assert!(seen(x + 4.0) != 0 && seen(x + long - 4.0) != 0, "row {row}, slim {slim}, said at {when:?}: its line ends before its place does");
            }
        }
    }
}

/// The volume (27 December: "the sound slider dynamic island, new version for that since we now have the new design for that also in control center"): its key brings a low card with the line of the control center in it. It is there
/// at once, and the end of the white still on its way; as long as somebody presses it stays, and goes 1.2 s after the last time. At its loudest the line gives a little, once, and the card with it; and silent, the speaker is crossed out.
#[test]
fn the_volume_is_a_low_card_that_gives() {
    let _look = worn();
    let mut p = in_card();
    p.news("volume 8 15 key");
    let there = |p: &Phone| p.e.card.as_ref().map_or(0.0, |c| c.here.value);
    let mut seen = 0;
    while there(&p) < 0.5 {
        p.frame();
        seen += 1;
        assert!(seen < 60, "it does not come");
    }
    assert!(seen <= 7 && p.e.liquid.h.value > 60.0 && p.e.volume.moving(), "seen after {seen} pictures, {} deep", p.e.liquid.h.value);
    p.run(0.28 - seen as f64 / 60.0);
    assert!((p.e.liquid.h.value - 90.0).abs() < 4.0, "{}", p.e.liquid.h.value);
    // pressed again and again it stays
    for v in 9..=15 {
        p.run(0.6);
        p.news(&format!("volume {v} 15 key"));
        assert_eq!(p.key(), ".volume");
    }
    p.run(1.0);
    assert!(p.key() == ".volume" && !p.e.liquid.moving());
    // at its loudest: a little longer at that end, and by as much less deep; and back, once
    p.news("volume 15 15 key");
    let mut size = Vec::new();
    for _ in 0..60 {
        p.frame();
        let is = p.e.liquid.shape();
        size.push((is.w - 118.0, is.h - 90.0, is.x - is.w - 62.0));
    }
    let most = size.iter().map(|s| s.0).fold(f32::MIN, f32::max);
    let at = size.iter().position(|s| s.0 == most).unwrap();
    assert!((1.2..=3.0).contains(&most) && at < 14 && size.iter().all(|s| s.2.abs() < 1e-3 && ((118.0 + s.0) * (90.0 + s.1) - 118.0 * 90.0).abs() < 1.0), "{most} wider to each side of its middle after {at}: {size:?}");
    springs_back(&size.iter().map(|s| s.0).collect::<Vec<_>>(), "pressed at its loudest");
    p.run(0.3);
    assert!(p.key().is_empty(), "1.2 s after the last press");
    // to nothing: the speaker is crossed out, and not at once
    let mut p = in_card();
    p.news("volume 1 15 key");
    p.run(0.8);
    let sign = |p: &Phone| (92..140).flat_map(|y| (160..208).map(move |x| (x, y))).map(|(x, y)| p.out[y * 720 + x]).collect::<Vec<_>>();
    let sounds = sign(&p);
    p.news("volume 0 15 key");
    let mut all = Vec::new();
    for _ in 0..50 {
        p.frame();
        all.push(sign(&p));
    }
    let turns = all.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(turns > 10 && all[49] != sounds && p.e.silent() == 1.0, "{turns} pictures of it");
    p.news("volume 1 15 key");
    p.run(0.9);
    assert!(sign(&p) == sounds, "and back");
}

/// The volume's keys as the phone has them, from the contact to the edge: Audio looks at them every 4 ms and sets the loudness (services/audio/keys.rs), the runtime asks it every 30 ms, or 16 while one is down, and says what is
/// another (runtime/open/topedge.rs).
struct Keys {
    audio: keys::Keys,
    level: i32,
    told: toplayer::Volume,
    /// (ms) What time it is, and when it is asked next.
    now: f64,
    looks: u32,
    asks: u32,
}
impl Keys {
    fn new(p: &mut Phone, level: i32) -> Self {
        let mut told = toplayer::Volume::default();
        told.hears(level as u32, 15, 0, None);
        p.news(&format!("volume {level} 15"));
        p.run(1.0);
        p.did();
        Keys { audio: keys::Keys::at(false, false), level, told, now: 1_000.0, looks: 1_000, asks: 1_007 }
    }
    /// A picture's time with this key down (1 louder, -1 quieter, 0 none), and the picture.
    fn frame(&mut self, p: &mut Phone, key: i32) {
        self.passes(p, key);
        p.frame();
    }
    fn passes(&mut self, p: &mut Phone, key: i32) {
        self.now += 1000.0 / 60.0;
        while f64::from(self.looks) < self.now {
            self.looks += 4;
            self.level = (self.level + self.audio.update(key > 0, key < 0, self.looks, 1)).clamp(0, 15);
            if self.looks >= self.asks {
                let held = self.audio.held(self.looks, 1);
                self.asks = self.looks + if held.is_some() { 16 } else { 30 };
                if let Some(line) = self.told.hears(self.level as u32, 15, self.audio.presses, held.map(|(way, t)| (way as i8, t as u16))) {
                    p.news(&line);
                }
            }
        }
    }
}
/// Where the white of the volume's line ends in the picture (points), its row's middle at `y`, from `x` on for `long`.
fn white_ends(p: &Phone, (x, long): (f32, f32), y: f32) -> f32 {
    if y.is_nan() {
        // (beside its keys it stands upright, its quiet end 274 down)
        return (240..548).map(|row| p.out[row * 720 + 666]).map(|c| ((c & 255) as f32 - 35.0).max(0.0) / 220.0).sum::<f32>() / 2.0;
    }
    let row = &p.out[(y * 2.0) as usize * 720..][..720];
    // (as much of the pixel it ends in as is white: the grey beside it is #232323)
    let from = (2.0 * x) as usize;
    x + row[from..(2.0 * (x + long)) as usize + 24].iter().map(|c| ((c & 255) as f32 - 35.0).max(0.0) / 220.0).sum::<f32>() / 2.0
}

/// A key of the volume that is held (the owner, 27 December: "it has no overshoot, it doesn't grow smoothly but in increments, no nice feel to it ... when holding the volume buttons it feels not good and smooth now"). From the
/// contact to the picture: the end of the white runs on evenly for as long as it is down, together with what one hears; let go it passes where that stops, and comes back to it once. Beside its keys, in its card and in the control center.
#[test]
fn a_key_of_the_volume_that_is_held_runs_on_evenly() {
    let _look = worn();
    for (place, slim) in [("beside its keys", None), ("its card", None), ("the control center", Some(false)), ("the slim one", Some(true))] {
        for (from, key, pictures) in [(1, 1, 76), (14, -1, 76), (3, 1, 41), (12, -1, 47), (6, 1, 30)] {
            let upright = place == "beside its keys";
            let mut p = Phone::new();
            p.e.loud_card = !upright;
            if let Some(slim) = slim {
                p.e.liquid.cloth.slim = slim;
                p.drag((180.0, 8.0), (184.0, 240.0), 0.3, true);
                p.lift(184.0, 240.0);
                p.run(1.5);
            }
            let mut k = Keys::new(&mut p, from);
            let (at, y) = match slim { _ if upright => ((0.0, beside::LONG), f32::NAN), None => (panel::line_in(card::ROW_OF_SOUND), SLIDE), Some(_) => (p.e.plan().line(), VOLUME) };
            let when = format!("{place}, from {from}, {key}, {pictures} pictures");
            let mut ends = Vec::new();
            for _ in 0..pictures {
                k.frame(&mut p, key);
                ends.push(white_ends(&p, at, y));
                // (what one hears is where the line is, or is on its way to)
                let ahead = (p.e.volume.level() * 15.0 - k.level as f32).abs();
                assert!(ahead < 1.5, "{when}: it is set to {}, and the line goes to {}", k.level, p.e.volume.level() * 15.0);
            }
            let out = key as f32;
            let speed: Vec<f32> = ends.windows(2).map(|w| (w[1] - w[0]) * out * 60.0).collect();
            // (from the picture on in which it is known to be held; to its end, and there the line gives)
            // (beside its keys it is all there, and in focus, a few pictures later)
            let ran: Vec<f32> = speed[if upright { 27 } else { 21 }..].iter().copied().take_while(|v| *v > 0.0).collect::<Vec<_>>();
            let ran = &ran[..ran.len().min(62).saturating_sub(if pictures > 70 { 8 } else { 0 })];
            let mean = ran.iter().sum::<f32>() / ran.len() as f32;
            assert!(ran.len() >= (pictures - if upright { 30 } else { 24 }).min(36) && ran.iter().all(|v| *v > mean / 3.0), "{when}: it waits, {} pictures of {mean}: {speed:?}", ran.len());
            assert!(ran.windows(2).all(|v| (v[1] - v[0]).abs() < 0.12 * at.1), "{when}: it goes in steps: {ran:?}");
            // let go
            let to = |level: i32| at.0 + at.1 * level as f32 / 15.0;
            let mut after = Vec::new();
            for _ in 0..70 {
                k.frame(&mut p, 0);
                after.push((white_ends(&p, at, y) - to(k.level)) * out);
            }
            assert!(after[69].abs() < 0.3 && p.e.volume.level() * 15.0 == k.level as f32, "{when}: it ends at {} of {}", white_ends(&p, at, y), to(k.level));
            if (1..15).contains(&k.level) {
                let most = after.iter().fold(0.0f32, |a, b| a.max(*b));
                let least = after.iter().skip_while(|a| **a < most).fold(9.0f32, |a, b| a.min(*b));
                // (as far as it runs on, and by what it was drawn along)
                assert!((0.6..=7.6).contains(&most) && least > -1.0, "{when}: it passes its place by {most}, and comes back to {least}: {after:?}");
            }
            let felt = p.did().matches("haptic").count();
            assert!(felt == if (1..15).contains(&k.level) { 1 } else { 2 }, "{when}: felt as it is pressed, and at its end: {felt}");
            // (and goes, 1.2 s after)
            if slim.is_none() {
                assert!(if upright { p.e.beside.there() && p.key().is_empty() } else { p.key() == ".volume" });
                (0..20).for_each(|_| k.frame(&mut p, 0));
                assert!(p.key().is_empty() && !p.e.beside.there(), "{when}");
            }
        }
    }
}

/// How it springs back that was stretched (points, a picture after the other, from when it was let go of): in one go to a little past its rest, by a twelfth of what it was, and softly to it.
fn springs_back(all: &[f32], what: &str) {
    let most = all.iter().fold(0.0f32, |a, b| a.max(*b));
    let (from, least) = (all.iter().position(|v| *v == most).unwrap(), all.iter().fold(0.0f32, |a, b| a.min(*b)));
    let low = all.iter().position(|v| *v == least).unwrap();
    assert!(all[from..=low].windows(2).all(|w| w[1] <= w[0] + 0.02) && (-0.11 * most..-0.04 * most).contains(&least) && low - from < 22, "{what}: from {most} to {least} in {}: {all:?}", low - from);
    assert!(all[low + 14..].iter().all(|v| v.abs() < 0.02 * most.max(5.0)) && *all.last().unwrap() == 0.0, "{what}: once: {all:?}");
}

/// Held at its loudest the line stretches: longer at that end and slimmer, its other end where it is, its sign and its figure where they are, and its card with it, which is never larger than it was. Let go all of it springs back,
/// past its rest by less than a point, and is what it was. At silence the same at the other end. As long as it is held it stands there.
#[test]
fn at_its_loudest_the_line_stretches_to_a_key_that_is_held() {
    let _look = worn();
    for (from, key) in [(13, 1), (2, -1)] {
        let mut p = in_card();
        let mut k = Keys::new(&mut p, from);
        for _ in 0..60 {
            k.frame(&mut p, key);
        }
        let mut most = Vec::new();
        for _ in 0..180 {
            k.frame(&mut p, key);
            let (is, [l, r]) = (p.e.liquid.shape(), p.e.volume.stretch());
            most.push(l + r);
            assert!(if key > 0 { l == 0.0 && (is.x - is.w - 62.0).abs() < 1e-3 } else { r == 0.0 && (is.x + is.w - 298.0).abs() < 1e-3 }, "its other end stays");
            assert!((is.w * is.h - 118.0 * 90.0).abs() < 1.0 && is.h <= 90.1, "there is never more of it: {is:?}");
        }
        assert!(p.key() == ".volume" && k.level == if key > 0 { 15 } else { 0 }, "it stands there as long as somebody holds it");
        assert!(most.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 0.5) && (9.0..10.0).contains(&most[149]) && (9.3..9.7).contains(&p.e.volume.thickness()), "nearly as far as a finger can, and slimmer: {:?}", &most[..20]);
        assert_eq!(p.e.silent(), if key > 0 { 0.0 } else { 1.0 });
        assert_eq!(p.did().matches("haptic").count(), 2, "felt as it is pressed and as it comes there");
        let mut after = Vec::new();
        for _ in 0..68 {
            k.frame(&mut p, 0);
            after.push(p.e.volume.stretch().iter().sum::<f32>());
        }
        springs_back(&after, "let go");
        assert!(!p.e.volume.moving());
        // the picture is the one that stands there when it is that loud
        let mut other = in_card();
        let mut l = Keys::new(&mut other, if key > 0 { 14 } else { 1 });
        (0..5).for_each(|_| l.frame(&mut other, key));
        (0..66).for_each(|_| l.frame(&mut other, 0));
        assert!(!other.e.volume.moving() && other.key() == ".volume");
        let differ: Vec<_> = (0..720 * 240).filter(|i| p.out[*i] != other.out[*i]).map(|i| (i % 720, i / 720, p.out[i], other.out[i])).collect();
        assert!(differ.is_empty(), "{key}: and then it is what it was: {:x?}", &differ[..differ.len().min(6)]);
    }
}

/// **A press of the volume's key is one soft movement** (28 December 2026, the owner: "the volume controller on the right side, when clicking it, jumps unsmoothly"). Whenever it is pressed, the first time, again while all of it still comes,
/// four times on end, down after up, or as it goes away: the line sets off from where it is as fast as it goes at that moment, passes nothing, and is there a quarter of a second after the last press; neither it nor its black gets any
/// thicker for it; and both come out of the glass and go into it as one thing, with the same room round the line in every picture. What is heard late, twice, or of before changes nothing of that.
#[test]
fn a_press_of_the_volume_is_one_soft_movement() {
    let _look = worn();
    let step = beside::LONG / 15.0;
    // (of the line as it stands there)
    let reaches = |p: &Phone| p.e.volume.reaches() / p.e.volume.w * beside::LONG;
    // when each key goes down (pictures) and which: 7 pictures long each
    let cases: [(&str, i32, &[(usize, i32)]); 6] = [
        ("the first", 7, &[(4, 1)]),
        ("again while it comes", 7, &[(4, 1), (13, 1)]),
        ("four on end", 5, &[(4, 1), (14, 1), (24, 1), (34, 1)]),
        ("down after up", 7, &[(4, 1), (15, -1), (25, -1)]),
        ("again as it goes", 7, &[(4, 1), (92, 1)]),
        ("the last one before its loudest, and that", 13, &[(4, 1), (40, 1)]),
    ];
    for (what, from, presses) in cases {
        let mut p = Phone::new();
        p.news("front /apps/maps");
        p.run(1.0);
        let mut k = Keys::new(&mut p, from);
        let (mut was, mut speed, mut black) = (reaches(&p), 0.0f32, (0.0f32, 0.0f32));
        let last = presses[presses.len() - 1].0;
        for i in 0..last + 60 {
            let key = presses.iter().find(|(at, _)| (*at..at + 7).contains(&i)).map_or(0, |p| p.1);
            k.frame(&mut p, key);
            let (is, when) = (reaches(&p), format!("{what}, picture {i}"));
            let now = is - was;
            // (one step is 8.8 points: no more than a quarter of it in a picture, and how fast it goes never changes by much at once)
            let most = if presses.len() > 2 { 3.2 } else { 2.4 };
            assert!(now.abs() < most, "{when}: {now} points at once");
            assert!((now - speed).abs() < 1.0, "{when}: from {speed} to {now} points a picture");
            assert!(p.e.volume.thick() == 0.0 && p.e.volume.stretch() == [0.0; 2], "{when}: it only gets fuller");
            let (deep, high) = p.e.beside.size(&p.e.volume);
            assert!(deep <= 54.6 && high <= 174.6, "{when}: the black is {deep} by {high}");
            if i > 8 && i < last {
                assert!(deep >= black.0 - 0.7 || what == "again as it goes", "{when}: it only comes: {deep} after {}", black.0);
            }
            assert!((deep - black.0).abs() < 8.5, "{when}: {deep} after {}", black.0);
            (was, speed, black) = (is, now, (deep, high));
            if i > last + 19 {
                assert!((is - k.level as f32 * step).abs() < 0.12, "{when}: it is there, {is} for {}", k.level as f32 * step);
            }
            // the line in its black: as far from that's side, over it and under it, whenever it is seen
            if deep > 40.0 {
                let row = |y: f32| &p.out[(2.0 * y) as usize * 720..][..720];
                let across = row(208.0);
                let (left, on) = (across.iter().position(|c| *c >> 24 > 127).unwrap(), across.iter().position(|c| c & 255 > 24).unwrap());
                let end = 719 - across.iter().rev().position(|c| c & 255 > 24).unwrap();
                assert!((on - left).abs_diff(42) <= 6, "{when}: {} at its left", (on - left) as f32 / 2.0);
                let mid = (on + end) / 2;
                let column = |y: usize| p.out[y * 720 + mid];
                let (top, first) = ((0..800).find(|y| column(*y) >> 24 > 127).unwrap(), (0..800).find(|y| column(*y) & 255 > 24).unwrap());
                assert!((first - top).abs_diff(42) <= 5, "{when}: {} over it", (first - top) as f32 / 2.0);
            }
        }
        assert!(p.e.beside.there(), "{what}");
    }
    // heard late and twice: it is on its way to 9 and hears of 8 again; a finger set it to 5 over 7 and 6, and that comes back one by one after it let go
    let mut p = Phone::new();
    p.news("volume 7 15");
    p.run(0.5);
    p.news("volume 8 15 key up 24");
    p.run(0.05);
    p.news("volume 8 15 key");
    p.news("volume 9 15 key up 20");
    let mut was = reaches(&p);
    for i in 0..40 {
        if i == 3 {
            p.news("volume 9 15 key up 20");
        }
        if i == 6 {
            p.news("volume 9 15 key");
            p.news("volume 9 15");
        }
        p.frame();
        assert!(reaches(&p) >= was - 1e-3, "picture {i}: it goes back, from {was} to {}", reaches(&p));
        was = reaches(&p);
    }
    assert!((was - 9.0 * step).abs() < 0.05);
    p.did();
    let y = |level: f32| 274.0 - level * step;
    p.drag((334.0, y(9.0)), (334.0, y(5.0)), 0.3, false);
    p.run(0.1);
    p.event(TOUCH_MOVE, 334.0, y(5.0) + 0.5, 0);
    p.run(0.1);
    p.lift(334.0, y(5.0) + 0.5);
    let sent: Vec<i32> = p.did().split("; ").filter_map(|d| d.strip_prefix("volume ")?.parse().ok()).collect();
    assert!(sent.len() >= 3 && *sent.last().unwrap() == 5, "{sent:?}");
    p.run(0.1);
    for v in &sent {
        p.news(&format!("volume {v} 15"));
        p.run(0.03);
        assert!((reaches(&p) - 5.0 * step).abs() < 0.4, "{v} is no news: {} for {}", reaches(&p), 5.0 * step);
    }
    // (somebody else's is)
    p.run(1.0);
    p.news("volume 12 15");
    p.run(1.0);
    assert!((reaches(&p) - 12.0 * step).abs() < 0.05);
}

/// **Pulled past its end by a finger it stretches along the glass, and is never larger** (28 December, the owner: "it needs to extend and get slimmer"): with the finger, less and less, 12 to 14 points at the most, its other end where it is; the
/// line and the black round it clearly slimmer: the line from 18 under the finger to 10, which is less than at rest. Let go it springs back, past its rest by a point, once. The same at nothing, downwards.
#[test]
fn a_finger_stretches_the_volume_along_the_glass() {
    let _look = worn();
    for (level, up) in [(15i32, 1.0f32), (0, -1.0)] {
        let mut p = Phone::new();
        p.news("front /apps/maps");
        p.news(&format!("volume {level} 15"));
        p.run(1.0);
        p.news(&format!("volume {level} 15 key"));
        p.run(0.9);
        let edge = |p: &Phone, black: bool, from_top: bool| {
            // (beside its round shoulders: where the line is, wherever that is)
            let is = |y: &usize| p.out[y * 720 + 630..(y + 1) * 720 - 24].iter().any(|c| if black { c >> 24 > 127 } else { c & 255 > 24 });
            if from_top { (0..800).find(is).unwrap() } else { (0..800).rev().find(is).unwrap() }
        };
        let deep = |p: &Phone, y: usize| p.out[y * 720..(y + 1) * 720].iter().rev().take_while(|c| *c >> 24 > 127).count() as f32 / 2.0;
        let stays = [edge(&p, true, up < 0.0), edge(&p, false, up < 0.0)];
        let y0 = if up > 0.0 { 150.0 } else { 266.0 };
        p.event(TOUCH_DOWN, 334.0, y0, 0);
        let (mut most, mut slim, mut line) = (0.0f32, 54.0f32, 0.0f32);
        for i in 1..=60 {
            p.event(TOUCH_MOVE, 334.0, y0 - up * 2.4 * i as f32, 0);
            p.frame();
            let s: f32 = p.e.volume.stretch().iter().sum();
            assert!(s >= most && s - most < 1.4 && s < 14.0, "{level}, {i}: {s} after {most}");
            most = s;
            assert!(stays.iter().zip([edge(&p, true, up < 0.0), edge(&p, false, up < 0.0)]).all(|(a, b)| a.abs_diff(b) <= 1), "{level}, {i}: its other end stays where it is");
            let (black, high) = p.e.beside.size(&p.e.volume);
            assert!(black <= slim && black * high <= 54.0 * 174.0 + 1.0 && (deep(&p, 416) - black).abs() < 1.0, "{level}, {i}: {black} by {high}, and one sees {}", deep(&p, 416));
            // (the line: 18 thick under the finger, 12 again a third of the way on, and 10)
            let thick = p.out[416 * 720 + 560..417 * 720].iter().map(|c| ((c & 255) as f32 / if up > 0.0 { 255.0 } else { 35.0 }).min(1.0)).sum::<f32>() / 2.0;
            assert!(s < 4.4 || thick < 12.3, "{level}, {i}: {thick} thick, and {s} longer");
            (slim, line) = (black, thick);
        }
        assert!((11.0..14.0).contains(&most) && (9.6..10.6).contains(&line) && (44.0..47.0).contains(&slim), "{level}: {most} longer, the line {line} and the black {slim}");
        p.event(TOUCH_UP, 334.0, y0 - up * 144.0, 0);
        let mut back = vec![most];
        while p.e.volume.moving() {
            p.frame();
            back.push(p.e.volume.stretch().iter().sum());
            assert!(back.len() < 70);
        }
        springs_back(&back, "a finger lets go");
        assert!(p.e.beside.size(&p.e.volume) == (54.0, 174.0) && !p.did().contains(&format!("volume {}", (level - 1).abs())), "{level}");
        // pressed there again: a third of it
        p.news(&format!("volume {level} 15 key {} 24", if up > 0.0 { "up" } else { "down" }));
        let mut most = 0.0f32;
        for i in 0..75 {
            if i == 6 {
                p.news(&format!("volume {level} 15 key"));
            }
            p.frame();
            most = most.max(p.e.volume.stretch().iter().sum());
        }
        assert!((2.5..5.5).contains(&most) && !p.e.volume.moving(), "{level}: {most} for a key");
    }
    // **as long as a key is held both are drawn along**, wherever the white is (the owner, 28 December: "when you keep the button pressed the slider should get slightly slimmer"): longer the way it goes, the line 11 thick and the black by
    // the same share, the other end where it is; one that is pressed once is not; let go it springs back
    for (from, key) in [(3, 1), (12, -1)] {
        let mut p = Phone::new();
        p.news("front /apps/maps");
        p.run(1.0);
        let mut k = Keys::new(&mut p, from);
        let mut was = [0.0f32; 2];
        for i in 0..44 {
            k.frame(&mut p, key);
            let s = p.e.volume.stretch();
            let [other, that] = if key > 0 { s } else { [s[1], s[0]] };
            assert!(other == 0.0 && that >= was[0] && that - was[0] < 0.45 && (i > 16 || that == 0.0), "{key}, {i}: {s:?} after {was:?}");
            was = [that, other];
        }
        let ((deep, high), thick) = (p.e.beside.size(&p.e.volume), p.e.volume.thickness());
        assert!((3.3..3.8).contains(&was[0]) && (10.8..11.2).contains(&thick) && (deep / 54.0 - thick / 12.0).abs() < 0.01 && (high - 174.0 - was[0]).abs() < 0.1, "{key}: {was:?} longer, {thick} thick, in {deep} by {high}");
        let mut back = vec![was[0]];
        for _ in 0..70 {
            k.frame(&mut p, 0);
            back.push(p.e.volume.stretch().iter().sum());
        }
        springs_back(&back, "a key is let go of on its way");
        assert_eq!(p.e.beside.size(&p.e.volume), (54.0, 174.0));
    }
}

/// The volume beside its keys (791, "is good", the owner, 28 December). A key brings it out of the glass's right edge, in a quarter of a second, with the line in it upright; what stands at the camera stays there, and the page as
/// sharp as it is. As long as somebody presses it stays, and goes 1.2 s after the last time, all of it. A finger can take the line. Held at its loudest it gives, and so does the body.
#[test]
fn the_volume_comes_out_beside_its_keys() {
    let _look = worn();
    let page: Vec<Color> = (0..720 * 1600).map(|i| if i / 720 % 40 < 4 { 0xff30_3030 } else { 0xfff4_f4f4 }).collect();
    let mut p = Phone::new();
    p.news("front /apps/maps");
    p.say("agent", Say::word("Thinking", With::Dots).opens("/apps/agent"));
    p.on_glass(&page);
    p.run(1.5);
    p.did();
    let whole = |p: &mut Phone, n: usize| {
        for i in 0..n {
            p.frame();
            let left = p.whole.as_mut().unwrap().left_over();
            assert!(left.is_empty(), "picture {i}: rows {:?} to {:?} are of before", left.first(), left.last());
            assert_eq!((p.key().as_str(), p.keeps(), p.said.split(' ').nth(11)), ("agent", 256, Some("0")), "the word stays, and the page is as it was");
        }
    };
    let deep = |p: &Phone| (0..720).rev().take_while(|x| p.out[452 * 720 + x] >> 24 > 127).count() as f32 / 2.0;
    p.news("volume 8 15 key");
    whole(&mut p, 15);
    assert!((49.0..58.0).contains(&deep(&p)) && p.did().contains("haptic tick"), "{} deep", deep(&p));
    whole(&mut p, 30);
    assert_eq!(deep(&p), 54.0);
    let white = |p: &Phone| white_ends(p, (0.0, beside::LONG), f32::NAN);
    assert!((white(&p) - beside::LONG * 8.0 / 15.0).abs() < 0.6, "{} of white", white(&p));
    // the line alone stands in it, with as much black over and under it as at both its sides
    let ink: Vec<(usize, usize)> = (0..800).flat_map(|y| (540..720).map(move |x| (x, y))).filter(|&(x, y)| p.out[y * 720 + x] & 255 > 24).collect();
    let (x0, x1) = (ink.iter().map(|i| i.0).min().unwrap(), ink.iter().map(|i| i.0).max().unwrap() + 1);
    let (y0, y1) = (ink.iter().map(|i| i.1).min().unwrap(), ink.iter().map(|i| i.1).max().unwrap() + 1);
    let black = |x: usize, y: usize| p.out[y * 720 + x] >> 24 > 127;
    let (over, under) = ((0..y0).rev().take_while(|y| black(666, *y)).count(), (y1..1600).take_while(|y| black(666, *y)).count());
    let (left, right) = ((0..x0).rev().take_while(|x| black(*x, 416)).count(), 720 - x1);
    assert_eq!(([x1 - x0, y1 - y0], [over, under, left, right]), ([24, 264], [42; 4]), "the line, and what is round it");
    // (upright: louder is further up; and it is as wide as it is everywhere)
    let lit = |p: &Phone, y: f32| p.out[(2.0 * y) as usize * 720 + 666] & 255;
    assert!(lit(&p, 268.0) > 200 && lit(&p, 210.0) > 200 && (20..60).contains(&lit(&p, 190.0)) && lit(&p, 134.0) == 0, "white below, grey above");
    assert_eq!((640..700).filter(|x| p.out[500 * 720 + x] & 255 > 200).count(), 24, "12 thick");
    for v in 9..=12 {
        whole(&mut p, 36);
        p.news(&format!("volume {v} 15 key"));
        assert!(p.e.beside.there());
    }
    whole(&mut p, 60);
    // a finger takes the line where it is, and pulls it down: the volume follows, and nothing opens
    let place = p.said.split(' ').skip(2).map(|w| w.parse::<i32>().unwrap()).collect::<Vec<_>>();
    assert!(place[3] <= 612 && place[5] == 720 && place[4] < 250 && place[6] > 590, "a finger on it is its own: {place:?}");
    p.did();
    p.drag((334.0, 170.0), (330.0, 214.0), 0.3, false);
    whole(&mut p, 100);
    assert!((white(&p) - (beside::LONG * 0.8 - 44.0)).abs() < 1.6 && p.e.beside.there(), "one to one, and as long as it is there it stays: {}", white(&p));
    p.lift(330.0, 214.0);
    let did = p.did();
    assert!(did.contains("volume 7") && !did.contains("open") && !p.e.open, "{did}");
    whole(&mut p, 66);
    assert!(p.e.beside.there());
    whole(&mut p, 40);
    assert!(!p.e.beside.is() && deep(&p) == 0.0 && p.out[110 * 720..].iter().all(|c| *c == 0), "it has gone into the glass, all of it");
    // it is pushed past its loudest: the line stretches, and the body with it, which is slimmer for that
    let mut k = Keys::new(&mut p, 13);
    (0..90).for_each(|_| k.frame(&mut p, 1));
    let most = deep(&p);
    assert!((41.5..44.0).contains(&most) && p.e.beside.there(), "{most}");
    (0..60).for_each(|_| k.frame(&mut p, 0));
    assert_eq!(deep(&p), 54.0);
    // what is pulled down has the line in it: it goes; and with the screen it is gone at once
    p.drag((60.0, 3.0), (60.0, 260.0), 0.3, true);
    p.lift(60.0, 260.0);
    p.run(0.8);
    assert!(p.e.open && !p.e.beside.is());
    p.e.close();
    p.run(1.5);
    p.news("volume 9 15 key");
    p.run(0.3);
    p.news("screen off");
    assert!(!p.e.beside.is());
}

/// Whatever is heard of a key, it never holds the line for good: the screen goes off while it is down, or that it was let go of is not heard.
#[test]
fn a_key_that_is_lost_lets_go() {
    let _look = worn();
    let mut p = in_card();
    p.news("volume 8 15 key up 12");
    p.run(1.0);
    p.news("screen off");
    assert!(!p.e.volume.key_is_down() && p.e.card.is_none());
    p.news("screen on");
    p.run(1.0);
    p.news("volume 9 15 key down 3");
    p.run(19.0);
    assert!(p.key() == ".volume" && p.e.volume.key_is_down());
    p.run(4.0);
    assert!(p.key().is_empty() && !p.e.volume.key_is_down() && !p.e.busy());
}

/// What is lit in the pictures of one movement, in one part of the glass: for whoever looks how it comes to rest.
struct Film {
    on: Rect,
    /// How light each pixel is, a picture after the other. (What is not black there is not the edge's.)
    all: Vec<Vec<u8>>,
}
/// Something that is lit when all of it is at rest, and has nothing lit near it: a word, a sign, a figure. Its box, and how much light is in that.
#[derive(Clone, Copy, Debug)]
struct Lit {
    at: [usize; 4],
    light: f64,
}
impl Film {
    fn new(on: Rect) -> Self {
        Film { on, all: Vec::new() }
    }
    fn takes(&mut self, p: &Phone) {
        let r = self.on;
        self.all.push((r.y0..r.y1).flat_map(|y| &p.out[(y * 720 + r.x0) as usize..(y * 720 + r.x1) as usize]).map(|c| if c >> 24 == 255 { (c & 255) as u8 } else { 0 }).collect());
    }
    /// So many pictures, `each` before every one of them.
    fn of(p: &mut Phone, on: Rect, n: usize, mut each: impl FnMut(&mut Phone, usize)) -> Self {
        let mut film = Film::new(on);
        for i in 0..n {
            each(p, i);
            p.frame();
            film.takes(p);
        }
        film
    }
    /// The light in a box of picture `i`, from 0x40 on. (A key's grey is none.)
    fn light(&self, i: usize, [x0, y0, x1, y1]: [usize; 4]) -> f64 {
        let w = self.on.width() as usize;
        (y0..y1).flat_map(|y| &self.all[i][y * w + x0..y * w + x1]).map(|l| f64::from(l.saturating_sub(0x40))).sum()
    }
    /// How far what is in this box of picture `a` lies from where it is in picture `b` (pixels, right and down), and how alike the two are, 0 to 1. (However pale it is, or out of focus, or half of it lit: it is laid over the other,
    /// and moved until it fits best.)
    fn apart(&self, a: usize, b: usize, [x0, y0, x1, y1]: [usize; 4]) -> ([f64; 2], f64) {
        const MOST: i32 = 3;
        let (w, h) = (self.on.width(), self.on.height());
        let px = |i: usize, x: i32, y: i32| if x < 0 || y < 0 || x >= w || y >= h { 0.0 } else { f64::from(self.all[i][(y * w + x) as usize]) };
        let alike = |dx: i32, dy: i32| {
            let (mut n, mut p, mut q, mut pp, mut qq, mut pq) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            for y in y0 as i32..y1 as i32 {
                for x in x0 as i32..x1 as i32 {
                    let (u, v) = (px(a, x + dx, y + dy), px(b, x, y));
                    (n, p, q, pp, qq, pq) = (n + 1.0, p + u, q + v, pp + u * u, qq + v * v, pq + u * v);
                }
            }
            (n * pq - p * q) / ((n * pp - p * p) * (n * qq - q * q)).max(1e-9f64).sqrt()
        };
        let mut best = (0, 0, alike(0, 0));
        for (dx, dy) in (-MOST..=MOST).flat_map(|dy| (-MOST..=MOST).map(move |dx| (dx, dy))) {
            let k = alike(dx, dy);
            if k > best.2 + 1e-9 {
                best = (dx, dy, k);
            }
        }
        // (between two pixels: where a bow through three of them is highest)
        let top = |before: f64, after: f64| 0.5 * (before - after) / (before - 2.0 * best.2 + after).min(-1e-9);
        let (dx, dy, k) = best;
        ([f64::from(dx) + top(alike(dx - 1, dy), alike(dx + 1, dy)), f64::from(dy) + top(alike(dx, dy - 1), alike(dx, dy + 1))], k)
    }
    /// Each thing that stands there in the last picture, with six dark pixels round it.
    fn things(&self) -> Vec<Lit> {
        const APART: usize = 6;
        let (w, h, last) = (self.on.width() as usize, self.on.height() as usize, self.all.len() - 1);
        let lit: Vec<bool> = self.all[last].iter().map(|l| *l > 0x58).collect();
        let (mut seen, mut out) = (vec![false; w * h], Vec::new());
        for from in 0..w * h {
            if !lit[from] || seen[from] {
                continue;
            }
            let (mut todo, mut at) = (vec![from], [w, h, 0, 0]);
            seen[from] = true;
            while let Some(i) = todo.pop() {
                let (x, y) = (i % w, i / w);
                at = [at[0].min(x), at[1].min(y), at[2].max(x + 1), at[3].max(y + 1)];
                for v in y.saturating_sub(APART)..(y + APART + 1).min(h) {
                    for u in x.saturating_sub(APART)..(x + APART + 1).min(w) {
                        if lit[v * w + u] && !std::mem::replace(&mut seen[v * w + u], true) {
                            todo.push(v * w + u);
                        }
                    }
                }
            }
            let room = [at[0].saturating_sub(3), at[1].saturating_sub(3), (at[2] + 3).min(w), (at[3] + 3).min(h)];
            out.push(Lit { at: room, light: self.light(last, room) });
        }
        out
    }
    /// What stands there in the end never took its place at once. `still`: it did not move at all, from the first picture in which it could be read. Of what is let out (`moves`: boxes on the glass) nothing is asked: a white line that
    /// gets longer, her ring that turns. How many things there were.
    fn comes_to_rest(&self, name: &str, still: bool, moves: &[Rect]) -> usize {
        let last = self.all.len() - 1;
        let within = |a: &[usize; 4]| moves.iter().any(|r| r.touches(Rect::new(a[0] as i32, a[1] as i32, a[2] as i32, a[3] as i32).offset(self.on.x0, self.on.y0)));
        // (a white key is uncovered from its top on: what stands in it stands in the same picture as the words over it)
        let things: Vec<Lit> = self.things().into_iter().filter(|t| !within(&t.at) && t.light > 255.0 * 12.0 && t.at[3] - t.at[1] < 78).collect();
        for t in &things {
            let place = [t.at[0] as i32 + self.on.x0, t.at[1] as i32 + self.on.y0];
            // (as far back as it can be read, and is what it will be)
            let far = |a: [f64; 2]| a[0].hypot(a[1]);
            let mut steps: Vec<f64> = Vec::new();
            for i in (0..last).rev() {
                let ([x, y], alike) = if self.all[i] == self.all[i + 1] { ([0.0; 2], 1.0) } else { self.apart(i, i + 1, t.at) };
                if self.light(i, t.at) < 0.3 * t.light || alike < 0.85 {
                    break;
                }
                steps.push(far([x, y]));
                if still && self.all[i] != self.all[last] {
                    let (away, alike) = self.apart(i, last, t.at);
                    assert!(alike < 0.75 || far(away) < 0.5, "{name}: what stands at {place:?} is {away:.2?} pixels from there, {} pictures before the last ({alike:.2} alike)", last - i);
                }
            }
            // (it stands, or all but, and goes on by half a pixel or more, and stands)
            for i in 2..steps.len().saturating_sub(2) {
                let (before, after) = (steps[i + 1].max(steps[i + 2]), steps[i - 1].max(steps[i - 2]));
                assert!(steps[i] < 0.45 || before > 0.15 || after > 0.15, "{name}: what stands at {place:?} goes on by {:.2} pixels at once, {i} pictures before the last", steps[i]);
            }
        }
        // (and the last picture of the way is the one at rest)
        let end = (0..last).rev().find(|&i| self.all[i] != self.all[last]).map_or(0, |i| i);
        let other = self.all[end].iter().zip(&self.all[last]).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
        assert!(other < 40 || !moves.is_empty(), "{name}: the last picture before it rests is another by {other}");
        things.len()
    }
}

/// "Icons and text have at the end a weird pixel shift animation that I want to fix; this pixel shift is a lot of times a big problem with animations, that before settling, icons and text shift position by a few pixels" (the
/// owner, 27 December, late). Everything that comes to rest in this application, picture by picture: what stands in a word, a card, the control center and at the thumb gets clear where it stands and never moves; what goes along
/// with something (a figure beside a line that gives, a tile that comes up into another's place) is carried, and nothing takes its last pixel at once.
#[test]
fn nothing_shifts_as_it_comes_to_rest() {
    let _look = worn();
    let top = Rect::new(0, 0, 720, 640);
    let agent = |s: Say| s.opens("/apps/agent");
    // a word, a card: it comes, another takes its place, and it closes to something small
    use violet::top::Step;
    let hers = [Rect::new(400, 0, 720, 96)];
    let all: [(&str, Say, &[Rect], usize); 9] = [
        ("Copied", Say::word("Copied", With::Check).sign("copy"), &[], 2),
        ("Listening", agent(Say::word("Listening", With::Voice)), &hers, 1),
        ("64%", agent(Say::word("Working", With::Share(64))), &hers, 1),
        ("what is tried", Say::tries("At your thumb", "look"), &[], 2),
        ("a message", Say::note("Bigger drops", "On your phone").sign("app:music").key("Undo"), &[], 4),
        ("a question", Say::ask("Install Tide Table?", "It may use the network.", "Not now", "Install").sign("none"), &[], 3),
        ("its steps", Say::note("Tide Table", "Building").sign("none").steps(&[("Reading", Step::Done), ("Install it", Step::Next)]), &[], 4),
        ("what plays", Say::music("Tin roof", "Mara", false).opens("/apps/music"), &[], 3),
        ("a timer", Say::timer(754_000), &[Rect::new(0, 0, 400, 200)], 1),
    ];
    for (name, s, moves, least) in all {
        for before in [None, Some(Say::word("Delivered", With::Nothing)), Some(Say::note("Bigger drops", "On your phone").key("Undo"))] {
            let mut p = in_card();
            if let Some(b) = &before {
                p.e.show_for_test(Stands::Said(b.clone()));
                p.run(1.5);
            }
            let small = matches!(s.what, What::Word { .. } | What::Try { .. });
            let stands = if small { Stands::Small(s.clone()) } else { Stands::Said(s.clone()) };
            let film = Film::of(&mut p, top, 90, |p, i| if i == 0 { p.e.show_for_test(stands.clone()) });
            // (what is written comes with the black, is there before that rests, and from then on nothing of it moves; and a word that takes the place of another one gets clear where it stands)
            let words = small && matches!(before, Some(Say { what: What::Word { .. }, .. })) && !matches!(s.what, What::Try { .. });
            let n = film.comes_to_rest(&format!("{name}, after {:?}", before.as_ref().map(|b| &b.what)), words, moves);
            let rest = Film { on: film.on, all: film.all[24..].to_vec() };
            rest.comes_to_rest(&format!("{name}, once it is there"), true, moves);
            assert!(n >= least, "{name}: {n} things");
        }
    }
    // the volume: its card comes; its line goes on; it gives at its end, and its figure with it, and all of it comes back
    let line = [fp::bounds(panel::line_in(card::ROW_OF_SOUND).0 - 14.0, 40.0, panel::line_in(card::ROW_OF_SOUND).1 + 28.0, 36.0)];
    for (from, key, until) in [(7, 1, 9), (11, 1, 90), (3, -1, 80), (8, 1, 40)] {
        let mut p = in_card();
        let mut k = Keys::new(&mut p, from);
        let film = Film::of(&mut p, top, until + 66, |p, i| k.passes(p, if i < until { key } else { 0 }));
        // (its figure counts on for as long as it is held; from then on, and in the speaker's sign, nothing is anything else)
        let rest = Film { on: film.on, all: film.all[until + 10..].to_vec() };
        assert!(rest.comes_to_rest(&format!("the volume from {from}, held for {until}"), false, &line) >= 2);
    }
    // the control center, in both its forms: down, up and down again; and a slider that gives at its end
    for slim in [false, true] {
        let all = Rect::new(0, 0, 720, 560);
        let mut p = in_card();
        p.e.liquid.cloth.slim = slim;
        p.idles();
        let film = Film::of(&mut p, all, 110, |p, i| match i {
            0 => p.event(TOUCH_DOWN, 184.0, 6.0, 1),
            1..=20 => p.event(TOUCH_MOVE, 184.0, 6.0 + 9.0 * i as f32, 0),
            21 => p.event(TOUCH_UP, 184.0, 186.0, 0),
            _ => {}
        });
        let (x, long) = p.e.plan().line();
        let lines = [Rect::new(280, 516, 440, 700), fp::bounds(x - 14.0, LIGHT - 16.0, long + 28.0, 72.0)];
        assert!(film.comes_to_rest(&format!("the control center, slim {slim}"), true, &lines) >= 7);
        for (y, to) in [(LIGHT, 1.0), (LIGHT, -1.0), (VOLUME, 1.0)] {
            let from = x + long * 0.6;
            let film = Film::of(&mut p, all, 90, |p, i| match i {
                0 => p.event(TOUCH_DOWN, from, y, 0),
                1..=20 => p.event(TOUCH_MOVE, from + to * 11.0 * i as f32, y, 0),
                24 => p.event(TOUCH_UP, from + to * 220.0, y, 0),
                _ => {}
            });
            let rest = Film { on: film.on, all: film.all[24..].to_vec() };
            assert!(rest.comes_to_rest(&format!("a slider let go of at its end, {y} to {to}, slim {slim}"), false, &lines) >= 7);
        }
    }
    // what lies there: one is pulled aside and let go of, one is thrown out and the others come up into its place
    let mut p = in_card();
    p.say("ready", Say::note("Tide Table", "On your phone").sign("app:music").key("Open").opens("/apps/tide"));
    p.run(6.0);
    p.say("music", Say::music("Tin roof", "Mara", false).opens("/apps/music"));
    p.say("try", Say::tries("At your thumb", "look"));
    p.run(9.0);
    p.drag((200.0, 6.0), (200.0, 215.0), 0.3, true);
    p.lift(200.0, 215.0);
    p.run(1.5);
    let lies = Rect::new(0, 560, 720, 1100);
    assert_eq!(p.e.shown_tiles(), 3);
    for (what, to, pictures) in [("comes back", 60.0f32, 12), ("is thrown out", 190.0, 7), ("is had back", 0.0, 4)] {
        // (the edge has it on the right)
        let from = if to == 0.0 { 350.0 } else { 150.0 };
        let film = Film::of(&mut p, lies, 90, |p, i| match i {
            0 => p.event(TOUCH_DOWN, from, FIRST_TILE, 0),
            i if i <= pictures => p.event(TOUCH_MOVE, from + to * i as f32 / pictures as f32, FIRST_TILE, 0),
            i if i == pictures + 1 => p.event(TOUCH_UP, from + to, FIRST_TILE, 0),
            _ => {}
        });
        let rest = Film { on: film.on, all: film.all[pictures + 1..].to_vec() };
        let n = rest.comes_to_rest(&format!("a tile {what}"), false, &[Rect::new(280, 960, 440, 1300)]);
        assert!(n >= 6, "a tile {what}: {n} things");
    }
    // at the thumb: she opens, one is meant, she closes; and pulled up from below
    let foot = Rect::new(0, 1200, 720, 1600);
    let ring = [Rect::new(300, 1420, 420, 1600)];
    for below in [false, true] {
        let mut p = in_card();
        p.news("front /apps/home");
        p.news("foot 1");
        (p.e.at_thumb, p.e.from_below) = (!below, below);
        p.run(1.5);
        let film = Film::of(&mut p, foot, 110, |p, i| match (below, i) {
            (false, 0) => p.event(TOUCH_DOWN, 180.0, 762.0, 0),
            (false, 5) => p.event(TOUCH_UP, 180.0, 762.0, 0),
            (true, 0) => p.event(TOUCH_DOWN, 200.0, 794.0, 0),
            (true, 1..=36) => p.event(TOUCH_MOVE, 200.0, 794.0 - 2.4 * i as f32, 0),
            (true, 37) => p.event(TOUCH_UP, 200.0, 707.0, 0),
            _ => {}
        });
        // (they come out of her ring with the liquid, and take no step at the end: thumb.rs `they_go_the_way_they_went`)
        assert_eq!(film.comes_to_rest(&format!("she opens at the thumb, from below {below}"), false, &ring), 8);
        let film = Film::of(&mut p, foot, 60, |p, i| match i {
            0 => p.event(TOUCH_DOWN, 180.0, 748.0, 0),
            1..=20 => p.event(TOUCH_MOVE, 180.0 + 2.0 * i as f32, 748.0 - 4.6 * i as f32, 0),
            _ => {}
        });
        // (it rises under the thumb, and comes to rest there without a step at the end)
        assert_eq!(film.comes_to_rest("the one that is meant", false, &ring), 8);
    }
}

/// Her ring goes along with the black's lower edge between two pixels, too: as a tile was thrown out and all of it got shorter, it took the last of its way in steps of one.
#[test]
fn her_ring_goes_along_between_two_pixels() {
    let _look = worn();
    let mut p = pulled_down(&[("music", Say::music("Tin roof", "Mara", false).opens("/apps/music")), ("try", Say::tries("Slim", "look"))], false);
    p.drag((180.0, FIRST_TILE), (40.0, FIRST_TILE), 0.2, false);
    p.lift(40.0, FIRST_TILE);
    let mut parts = 0;
    for _ in 0..70 {
        p.frame();
        let (x, y, ..) = p.e.liquid.cloth.ring();
        let [px, py, _, right, down] = p.p.ring_at.unwrap();
        let off = [(px as f32 + right as f32 / 16.0 - x * SCALE).abs(), (py as f32 + down as f32 / 16.0 - y * SCALE).abs()];
        assert!(off.iter().all(|o| *o < 0.04), "it is where the edge has it, but for {off:?} pixels");
        parts += usize::from(down != 0);
    }
    assert!(parts > 20);
    // (and that is where it is drawn: half a pixel on, its light is half a pixel on)
    let middle = |by: [f32; 2]| {
        let side = (panel::RING_ROOM * SCALE) as usize;
        let mut cv = Canvas::new(side, side);
        panel::her_ring(&mut cv, &p.e, cloth::RING, 1.0, Rect::new(0, 0, side as i32, side as i32), by);
        let lit = |i: usize| f64::from(cv.px[i] & 255);
        let all: f64 = (0..side * side).map(lit).sum();
        ((0..side * side).map(|i| lit(i) * (i % side) as f64).sum::<f64>() / all, (0..side * side).map(|i| lit(i) * (i / side) as f64).sum::<f64>() / all)
    };
    let (a, b) = (middle([0.0, 0.0]), middle([0.0, 0.5]));
    // (a dot of it has only so many steps of light)
    assert!((0.35..0.65).contains(&(b.1 - a.1)) && (b.0 - a.0).abs() < 0.05, "{a:?} {b:?}");
}

/// Where the edge of the black has a notch or a spike of a pixel or two: a place that is lighter than what is right beside it on both sides, or darker, along its row or its column.
fn notches(out: &[Color]) -> Vec<(usize, usize)> {
    let at = |x: usize, y: usize| (out[y * 720 + x] >> 24) as i32;
    let odd = |a: i32, before: [i32; 3], after: [i32; 3]| {
        let (up, down) = (|v: [i32; 3]| v.into_iter().max().unwrap(), |v: [i32; 3]| v.into_iter().min().unwrap());
        up(before).min(up(after)) > a + 56 || down(before).max(down(after)) < a - 56
    };
    (60..1590).flat_map(|y| (3..717).map(move |x| (x, y))).filter(|&(x, y)| {
        let a = at(x, y);
        // (in the midst of the black, or of the page, there is none)
        (at(x - 1, y) != a || at(x, y - 1) != a) && (odd(a, [1, 2, 3].map(|i| at(x - i, y)), [1, 2, 3].map(|i| at(x + i, y))) || odd(a, [1, 2, 3].map(|i| at(x, y - i)), [1, 2, 3].map(|i| at(x, y + i))))
    }).collect()
}

/// The edge has no notch, however far it is pulled and wherever it stands. (The slim one had some at rest, a pixel large, beside its lowest place and where its sides end; and as it came down a dot lay beside it.)
#[test]
fn the_edge_has_no_notches() {
    let _look = worn();
    for (slim, wave) in FORMS {
        let mut p = Phone::new();
        (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave) = (slim, wave);
        p.event(TOUCH_DOWN, 200.0, 4.0, 1);
        for i in 1..=230 {
            p.event(TOUCH_MOVE, 200.0 - 0.1 * i as f32, 4.0 + 2.3 * i as f32, 0);
            p.frame();
            let n = notches(&p.out);
            assert!(n.is_empty(), "slim {slim}, wave {wave}, the tip at {}: {} notches, {:?}", p.e.liquid.cloth.tip, n.len(), &n[..n.len().min(6)]);
        }
        p.e.close();
        p.run(1.5);
        p.drag((200.0, 6.0), (200.0, 215.0), 0.3, true);
        p.lift(200.0, 215.0);
        p.run(2.0);
        assert_eq!(notches(&p.out), [], "slim {slim}, wave {wave}, at rest");
    }
    for s in [Say::word("Copied", With::Check).sign("copy"), Say::note("Bigger drops", "On your phone").sign("app:music").key("Undo"), Say::ask("Install Tide Table?", "It may use the network.", "Not now", "Install").sign("ring:hand")] {
        let mut p = Phone::new();
        p.e.show_for_test(Stands::Said(s.clone()));
        for i in 0..60 {
            p.frame();
            let n = notches(&p.out);
            assert!(n.is_empty(), "{:?}, picture {i}: {:?}", s.what, &n[..n.len().min(6)]);
        }
    }
}

/// What somebody tries in the OS Store shows itself: Home comes, then the control center comes down (or she opens at the foot), and when that has gone again two keys ask whether it
/// stays. Whoever goes on somewhere else is not asked.
#[test]
fn what_is_tried_shows_itself_and_then_asks() {
    let _look = worn();
    let asks = |p: &Phone| p.key() == "try" && matches!(&p.e.card.as_ref().unwrap().stands, Stands::Said(_));
    let small = |p: &Phone| p.key() == "try" && p.e.card.as_ref().unwrap().stands.small();
    for early in [true, false] {
        // (Home hears of it before it is in front, or after)
        let mut p = Phone::new();
        p.news("front /apps/osstore");
        if early {
            p.say("try", Say::tries("Slim", "pill"));
            p.run(2.0);
            assert!(!p.e.open && p.key().is_empty(), "over the store nothing comes, and nothing is said yet");
        }
        p.news("front /apps/home");
        p.run(0.1);
        if !early {
            p.say("try", Say::tries("Slim", "pill"));
        }
        p.run(0.5);
        assert!(!p.e.open && p.key().is_empty(), "first one sees Home");
        p.run(1.2);
        assert!(p.e.open && p.e.liquid.cloth.stop == cloth::Stop::Keys && p.e.tiles.len() == 1);
        p.run(20.0);
        assert!(p.e.open, "it stays as if one had pulled it down");
        // pushed up, it is a word, and that opens into its keys; let alone it is a word again, for good
        p.drag((180.0, 300.0), (180.0, 60.0), 0.2, false);
        p.lift(180.0, 60.0);
        p.run(0.4);
        assert!(!p.e.open);
        p.run(1.4);
        assert!(asks(&p), "{}", p.key());
        p.run(8.0);
        assert!(small(&p));
        p.run(20.0);
        assert!(small(&p) && !p.e.open && !p.e.yet_to_show());
    }
    // her at the thumb
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.news("foot 1");
    p.e.at_thumb = true;
    p.say("try", Say::tries("At your thumb", "thumb"));
    p.run(0.6);
    assert!(!p.e.thumb.on() && p.e.thumb.is());
    p.run(1.2);
    assert!(p.e.thumb.on() && small(&p));
    p.tap(180.0, 300.0);
    p.run(1.6);
    assert!(!p.e.thumb.on() && p.e.thumb.sits() && asks(&p));
    // icons are seen anyway
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.say("try", Say::tries("Loop", "loop/home"));
    p.run(1.2);
    assert!(small(&p) && !p.e.open);
    p.run(1.4);
    assert!(asks(&p));
    // a finger comes first; somebody who opens something else, or takes it back, or turns the screen off, is left alone
    for (what, after) in [("front /apps/maps", "front /apps/home"), ("say try", ""), ("screen off", "screen on")] {
        let mut p = Phone::new();
        p.news("front /apps/home");
        p.say("try", Say::tries("Slim", "pill"));
        p.run(0.3);
        p.event(TOUCH_DOWN, 180.0, 400.0, 0);
        p.run(1.5);
        assert!(!p.e.open, "a finger is there");
        p.lift(180.0, 400.0);
        p.run(0.3);
        p.news(what);
        p.run(1.5);
        if !after.is_empty() {
            p.news(after);
        }
        p.run(2.5);
        assert!(!p.e.open && !p.e.yet_to_show(), "{what}");
        assert_eq!(small(&p), what != "say try", "{what}");
    }
}

/// Somebody has "At your thumb" from the OS Store: the side key held brings her body out of the foot of the glass, every finger is its own then, one of the four is chosen by letting go on
/// it, and her page comes out of the same black. (503, 559)
#[test]
fn she_comes_to_the_thumb() {
    let _look = worn();
    let mut p = Phone::new();
    p.news("front /apps/maps");
    p.news("thumb");
    p.run(1.0);
    let place = |p: &Phone| p.said.split(' ').skip(2).map(|w| w.parse::<i32>().unwrap()).collect::<Vec<_>>();
    let at = place(&p);
    // (its rows begin where the body does: what lies over it is the page's alone)
    assert!(at[0] < 100 && (1100..1300).contains(&at[11]) && at[1] == 205 && at[3..7] == [0, 0, 720, 1600] && at[8..11] == [0; 3], "the page gets a fifth darker and stays sharp, and every finger is hers: {at:?}");
    let black = |p: &Phone, x: f32, y: f32| p.out[(y * 2.0) as usize * 720 + (x * 2.0) as usize] >> 24 == 255;
    assert!(black(&p, 180.0, 700.0) && !black(&p, 180.0, 560.0) && !black(&p, 180.0, 796.0) && !black(&p, 180.0, 60.0));
    p.did();
    p.drag((180.0, 760.0), (222.0, 652.0), 0.3, false);
    p.run(0.2);
    p.lift(222.0, 652.0);
    let did = p.did();
    assert!(did.contains("set ui.agent mod; open /apps/agent") || did.contains("set ui.agent pair; open /apps/agent"), "{did}");
    // (the system puts her page there once the edge has said that all of it is black: from the first frame on, and the corners at the glass's top come last. Before,
    // her page was there while the page behind was still to be seen)
    let corners = |p: &Phone| [(0, 0), (719, 0), (0, 1599), (719, 1599)].iter().all(|&(x, y)| p.out[y * 720 + x] >> 24 == 255);
    p.frame();
    assert!(place(&p)[7] == 1 && !corners(&p), "all of the glass will be black: {:?}", place(&p));
    let mut waits = 1;
    while !corners(&p) {
        p.frame();
        waits += 1;
        assert!(place(&p)[7] == 1 && waits < 60, "{waits}: {:?}", place(&p));
    }
    assert!((0..1600).step_by(8).all(|y| (0..720).step_by(8).all(|x| p.out[y * 720 + x] >> 24 == 255)), "and then it is");
    p.news("front /apps/agent");
    p.run(0.3);
    assert!((0..1600).step_by(40).all(|y| (0..720).step_by(24).all(|x| p.out[y * 720 + x] >> 24 == 255)) || p.e.revealed().is_some(), "all of the glass is black");
    p.run(1.6);
    assert!(p.e.resting() && place(&p)[..2] == [0, 256] && p.out.iter().all(|c| *c == 0), "and then it is her page");
    // beside it: it goes, and nothing was opened; the screen off: it is gone at once
    p.news("front /apps/maps");
    p.news("thumb");
    p.run(1.0);
    p.did();
    p.tap(180.0, 200.0);
    p.run(1.0);
    assert!(p.e.resting() && !p.did().contains("open "));
    p.news("thumb");
    p.run(0.4);
    p.news("screen off");
    p.news("screen on");
    p.run(0.2);
    assert!(p.e.resting() && !p.e.thumb.on());
}

/// (The owner, 28 December: "the button feels a bit 2D flat".) With "Her own light" on she lights the black she sits in: more where her soft light is, and that goes round with it; a rim is seen there, and the edge of the black where it is dark. It is
/// where the black is and nowhere else, it asks for no picture more, no picture of it is far from the one before, pressed it is brighter; and as she is open, and for whoever has it not on, everything is to the bit what it was.
/// `LIT_SHOTS=DIR`: as pictures.
#[test]
fn she_lights_the_black_she_sits_in() {
    let _look = worn();
    let begins = |lit: bool| {
        let mut p = Phone::new();
        p.e.at_thumb = true;
        p.e.thumb.lights(crate::lit::of(if lit { "lit" } else { "plain" }), page_of(false));
        p.news("front /apps/home");
        p.news("foot 1");
        p.run(3.0);
        p
    };
    let (mut lit, mut plain) = (begins(true), begins(false));
    let square = |p: &Phone| -> Vec<i32> { (1474..1574).flat_map(|y| (310..410).map(move |x| (x, y))).map(|(x, y)| if p.out[y * 720 + x] >> 24 == 255 { (p.out[y * 720 + x] & 0xff) as i32 } else { -1 }).collect() };
    let far = |i: usize| ((i % 100) as f32 - 49.5).hypot((i / 100) as f32 - 49.5) / 2.0;
    // ---- at rest: how light it is on the side of her light, and across from that; out at the rim, and in her middle
    let mut sides = Vec::new();
    for _ in 0..8 {
        let (a, b, lamp) = (square(&lit), square(&plain), lit.e.thumb.lamp());
        assert!(a.iter().zip(&b).all(|(a, b)| (*a < 0) == (*b < 0) && (*a >= *b - 1 || *b > 150)), "the black is where it was, and nothing of her ring is darker");
        let of = |turn: f32, from: f32, to: f32| {
            let near = |i: &usize| (from..to).contains(&far(*i)) && (((i / 100) as f32 - 49.5).atan2((i % 100) as f32 - 49.5) - lamp - turn).cos() > 0.9;
            let all: Vec<i32> = (0..a.len()).filter(near).map(|i| a[i].max(0) - b[i].max(0)).collect();
            all.iter().sum::<i32>() as f32 / all.len() as f32
        };
        let pi = std::f32::consts::PI;
        sides.push((lamp, [of(0.0, 15.5, 18.5), of(pi, 15.5, 18.5), of(0.0, 22.5, 23.2), of(pi, 22.5, 23.2), of(0.0, 0.0, 2.5)]));
        lit.run(0.6);
        plain.run(0.6);
    }
    for (lamp, [here, across, rim, dark_rim, middle]) in &sides {
        assert!((14.0..34.0).contains(here) && (3.0..13.0).contains(across) && *here > 2.0 * across, "round her: {here} here, {across} across from it");
        assert!((40.0..110.0).contains(rim) && (2.0..16.0).contains(dark_rim) && *middle < 6.0, "the rim: {rim} here, {dark_rim} across from it (her light is at {lamp}), {middle} in the middle");
    }
    assert!(sides.windows(2).all(|w| (w[1].0 - w[0].0).rem_euclid(std::f32::consts::TAU) > 0.4), "it goes round with her light");
    // ---- it costs no picture more: as many a second, of a square that is a little larger, and no other pixel
    let (mut pixels, mut most) = (0, 0);
    let mut was = square(&lit);
    let beats = (1.0 / thumb::BEAT) as usize;
    for _ in 0..beats {
        lit.t += thumb::BEAT;
        lit.e.step(lit.t, 1.0 / 60.0);
        let (r, _) = lit.p.frame(&mut lit.e, &lit.f, lit.t, true).expect("a picture of her ring");
        lit.p.paint(&lit.e, &mut lit.out, r);
        assert!(r.x0 >= 310 && r.x1 <= 410 && r.y0 >= 1474 && r.y1 <= 1574, "{r:?}");
        pixels += r.width() * r.height();
        let now = square(&lit);
        // (where no grain is: from there to the rim)
        most = most.max((0..now.len()).filter(|i| (19.0..22.0).contains(&far(*i))).map(|i| (now[i] - was[i]).abs()).max().unwrap());
        was = now;
    }
    assert!(pixels <= 200_000 && most <= 4, "{pixels} pixels a second, and {most} from one picture to the next");
    assert!(!lit.e.busy() && lit.e.resting());
    // (and both on one clock again)
    for p in [&mut lit, &mut plain] {
        p.t = 20.0;
        p.run(0.5);
    }
    // ---- a finger comes down: brighter at once, then it goes out as she opens, without a jump; open she is to the bit as ever
    let dir = std::env::var("LIT_SHOTS").ok();
    let shot = |p: &Phone, n: usize| {
        let Some(dir) = &dir else { return };
        for (night, ground) in [("light", 0xffff_ffffu32), ("dark", 0xff00_0000)] {
            let mut out = b"P6 720 480 255\n".to_vec();
            for c in &p.out[1120 * 720..1600 * 720] {
                let a = 255 - (c >> 24);
                out.extend([16, 8, 0].map(|s| ((c >> s & 0xff) + (ground >> s & 0xff) * a / 255).min(255) as u8));
            }
            std::fs::write(format!("{dir}/{night}-{n:03}.ppm"), out).unwrap();
        }
    };
    shot(&lit, 0);
    let light = |p: &Phone| -> f32 { let s = square(p); (0..s.len()).filter(|i| (15.5..18.5).contains(&far(*i))).map(|i| s[i].max(0) as f32).sum::<f32>() };
    let (rests, mut before) = (light(&lit) - light(&plain), 0.0);
    for p in [&mut lit, &mut plain] {
        p.event(TOUCH_DOWN, 180.0, 762.0, 0);
    }
    let mut seen = Vec::new();
    for n in 1..=60 {
        lit.frame();
        plain.frame();
        shot(&lit, n);
        let now = light(&lit) - light(&plain);
        seen.push(now);
        before = now;
    }
    assert!(before == 0.0 && seen[0] > 0.9 * rests && seen.windows(2).all(|w| (w[1] - w[0]).abs() < 0.4 * rests), "{rests}: {seen:?}");
    // (the rim is whole as long as it is there: all round the black, a point inside its edge, with no gap in it)
    let mut t = begins(true);
    t.event(TOUCH_DOWN, 180.0, 762.0, 0);
    for n in 1..=3 {
        t.frame();
        let (l, mut rim) = (t.e.thumb.liquid(), Vec::new());
        for k in 0..72 {
            let (s, c) = (k as f32 * 5.0).to_radians().sin_cos();
            let edge = (0..400).map(|i| i as f32 * 0.1).find(|r| l.at(180.0 + c * r, 758.0 + s * r) >= -1.2).unwrap();
            let (x, y) = (((180.0 + c * edge) * 2.0) as usize, ((758.0 + s * edge) * 2.0) as usize);
            rim.push((y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y))).map(|(x, y)| t.out[y * 720 + x] & 0xff).max().unwrap() as i32);
        }
        let (least, most) = (*rim.iter().min().unwrap(), *rim.iter().max().unwrap());
        assert!(most < 8 || least > 0, "picture {n}: from {least} to {most}: {rim:?}");
        assert!(rim.iter().zip(rim.iter().cycle().skip(1)).all(|(a, b)| (a - b).abs() <= 4 + most / 5), "picture {n}: it breaks off: {rim:?}");
    }
    let last = seen.iter().rposition(|v| *v > 0.0).unwrap();
    assert!(last < 24, "it is gone after {last} pictures");
    lit.run(1.0);
    plain.run(1.0);
    // (her ring is on the same clock in both)
    assert!(lit.e.thumb.on() && lit.out[..1410 * 720] == plain.out[..1410 * 720], "open, her body is as it was");
    for p in [&mut lit, &mut plain] {
        p.lift(180.0, 762.0);
        p.tap(180.0, 300.0);
        p.run(2.0);
    }
    assert!(light(&lit) > 1.5 * light(&plain), "and closed it is there again");
    // ---- taken off it is plain at once
    lit.e.thumb.lights(None, page_of(false));
    lit.run(0.2);
    let (a, b) = (square(&lit), square(&plain));
    assert!((0..a.len()).filter(|i| (19.0..23.0).contains(&far(*i))).all(|i| a[i] == b[i] || (a[i] - b[i]).abs() < 40 && b[i] > 0), "nothing of it is left");
}

/// The page under the button, as Home's is by day and in the dark.
fn page_of(night: bool) -> crate::lit::Page {
    let grey = |v: u32| 0xff00_0000 | v * 0x1_0101;
    if night { crate::lit::Page { ground: grey(0x0F), tile: grey(0x2D), ink: grey(0xF0), night } } else { crate::lit::Page { ground: grey(0xFF), tile: grey(0xF0), ink: grey(0x0F), night } }
}

/// (The owner, 28 December, night: "for the ring button at the bottom, find some new variants too, please"; and of Soft light: "that looks weird".) What the button can be (`lit::Is`): a drop on the glass's edge, only her dust on the page, one of
/// Home's tiles, a hole in the page. At rest each is that and asks for no picture more than her ring does; under a finger it turns into her own body, which is to the bit the one it always was, goes back the same way, can be turned round half way, and in no
/// picture does anything jump. `BUTTON_FILM=DIR` (with home-light.pgm and home-dark.pgm, the lower 260 points of Home): DIR/NAME.pgm, twelve pictures each of coming, going and turned round, light, then dark.
#[test]
fn the_button_can_be_something_else_and_opens_as_ever() {
    use crate::lit::{of, Is, LOOKS};
    let _look = worn();
    assert!(of("glow").is_none() && of("nothing").is_none(), "Soft light is gone: whoever wears it has the plain button");
    let begins = |name: &str, night: bool| {
        let mut p = Phone::new();
        p.e.at_thumb = true;
        p.e.thumb.lights(of(name), page_of(night));
        p.news("front /apps/home");
        p.news("foot 1");
        p.run(3.0);
        p
    };
    let film = std::env::var("BUTTON_FILM").ok();
    for (name, look) in LOOKS.into_iter().filter(|l| l.1.is != Is::Round) {
        let mut sheet: Vec<u8> = Vec::new();
        for night in [false, true] {
            let home: Vec<u8> = film.as_ref().map(|d| std::fs::read(format!("{d}/home-{}.pgm", if night { "dark" } else { "light" })).unwrap()).map_or(vec![if night { 0x2D } else { 0xF0 }; 720 * 520], |f| f[f.len() - 720 * 520..].to_vec());
            // (the glass as one sees it: that over the page)
            let seen = |p: &Phone| -> Vec<u8> { p.out[1080 * 720..].iter().zip(&home).map(|(c, h)| ((c & 255) + u32::from(*h) * (255 - (c >> 24)) / 255).min(255) as u8).collect() };
            let (mut p, mut plain) = (begins(name, night), begins("plain", night));
            // ---- at rest: it is there, it is small, and there is nothing of it anywhere else
            let rests = seen(&p);
            let at = |v: &[u8], x: f32, y: f32| v[((y - 540.0) * 2.0) as usize * 720 + (x * 2.0) as usize];
            let there: Vec<usize> = (0..rests.len()).filter(|i| rests[*i].abs_diff(home[*i]) > 6).collect();
            let (x0, x1) = there.iter().fold((720, 0), |(a, b), i| (a.min(i % 720), b.max(i % 720)));
            let wide = (x1 - x0) as f32 / 2.0;
            assert!(p.out[..1440 * 720].iter().all(|c| *c == 0) && there.len() > 300, "{name}, {night}: {}", there.len());
            match look.is {
                Is::Drop => assert!((52.0..150.0).contains(&wide) && at(&rests, 180.0, 798.0) < 40 && at(&rests, 180.0, 752.0) < 60, "it stands on the glass's edge, {wide} wide there"),
                Is::Bare => assert!((26.0..44.0).contains(&wide) && at(&rests, 176.0, 762.0) == at(&home, 176.0, 762.0) && there.iter().all(|i| if night { rests[*i] > home[*i] } else { rests[*i] < home[*i] }), "only her dust, in the page's ink: {wide}"),
                Is::Tile => assert!(at(&rests, 164.0, 776.0).abs_diff(if night { 0x2D } else { 0xF0 }) < 2 && at(&rests, 156.0, 762.0).abs_diff(if night { 0x0F } else { 0xFF }) < 2, "a tile, and the gap round it: {} {}", at(&rests, 164.0, 776.0), at(&rests, 156.0, 762.0)),
                _ => assert!((46.0..50.0).contains(&wide) && at(&rests, 180.0, 739.5) > if night { 40 } else { 110 } && at(&rests, 180.0, 784.0) < 12, "one sees how thick the page is at its upper edge only: {}", at(&rests, 180.0, 739.5)),
            }
            // ---- a second of that: as many pictures as her ring has, and what is not her dust stands still
            let mut took = f64::MAX;
            for _ in 0..(1.0 / thumb::BEAT) as usize {
                p.t += thumb::BEAT;
                p.e.step(p.t, 1.0 / 60.0);
                let begun = std::time::Instant::now();
                let (r, _) = p.p.frame(&mut p.e, &p.f, p.t, true).expect("a picture of her ring");
                p.p.paint(&p.e, &mut p.out, r);
                took = took.min(begun.elapsed().as_secs_f64() * 1e3);
                assert!(r.width() * r.height() <= 21_000 && r.y0 > 1440, "{r:?}");
            }
            assert!(p.e.resting() && !p.e.busy());
            // ---- it opens, and closes; opens, is let go of half way and closes, and is taken once more on its way back
            for q in [&mut p, &mut plain] {
                q.t = 20.0;
                q.run(0.5);
            }
            // (where the button is; her dust and her light go on in it)
            let covers = |p: &Phone| p.out[1080 * 720..].iter().map(|c| c >> 24).collect::<Vec<_>>();
            let rest = covers(&p);
            let mut slow = 0.0f64;
            // (her ring is to be seen in every picture, and never a spot in its middle on the page: the light of what is in it, against what is on its line)
            let ring = |v: &[u8], at: f32| {
                let near = |from: f32, to: f32| ((at as usize - 14) * 2..(at as usize + 14) * 2).flat_map(|y| (330..354).chain(366..390).map(move |x| (x, y))).filter(move |(x, y)| (from..to).contains(&((*x as f32 - 359.5).hypot(*y as f32 + 0.5 - 2.0 * at) / 2.0))).map(|(x, y)| v[(y - 1080) * 720 + x]).collect::<Vec<u8>>();
                // (not where the gap between two tiles runs through)
                let (middle, between) = (near(0.0, 5.0), near(8.5, 10.5));
                let middle_of = |v: &[u8]| { let mut v = v.to_vec(); v.sort_unstable(); v[v.len() / 2] };
                assert!(middle_of(&middle).abs_diff(middle_of(&between)) < 26, "{name}: a spot in her ring: {} in {}", middle_of(&middle), middle_of(&between));
            };
            let mut goes = |p: &mut Phone, n: usize, sheet: &mut Vec<u8>, every: usize| {
                let mut was = seen(p);
                let mut most = 0.0f32;
                for k in 0..n {
                    let begun = std::time::Instant::now();
                    p.frame();
                    slow = slow.max(begun.elapsed().as_secs_f64() * 1e3);
                    let is = seen(p);
                    most = most.max(is.iter().zip(&was).map(|(a, b)| a.abs_diff(*b) as f32).sum::<f32>() / 255.0);
                    if k % every == every - 1 && k / every < 12 { sheet.extend(&is) }
                    if look.is == Is::Bare { ring(&is, p.e.thumb.lamp_at().1) }
                    // (some of her dust stands out from what it is on, in each of them)
                    let y = p.e.thumb.lamp_at().1;
                    let row: Vec<u8> = (((y - 17.0) * 2.0) as usize..((y + 17.0) * 2.0) as usize).flat_map(|y| (326..394).map(move |x| (x, y))).map(|(x, y)| is[(y - 1080) * 720 + x]).collect();
                    let mut tones = row.clone();
                    tones.sort_unstable();
                    let ground = tones[tones.len() / 2];
                    assert!(row.iter().filter(|v| v.abs_diff(ground) > 60).count() > 60, "{name}, {night}: picture {k}: her ring is not to be seen on {ground}");
                    was = is;
                }
                most
            };
            p.event(TOUCH_DOWN, 180.0, 762.0, 0);
            plain.event(TOUCH_DOWN, 180.0, 762.0, 0);
            let opens = goes(&mut p, 60, &mut sheet, 2);
            let as_ever = goes(&mut plain, 60, &mut Vec::new(), 2);
            p.lift(180.0, 762.0);
            plain.lift(180.0, 762.0);
            p.run(1.0);
            plain.run(1.0);
            assert!(p.e.thumb.on() && p.out == plain.out, "{name}: open, all of her is as it was");
            p.tap(180.0, 300.0);
            plain.tap(180.0, 300.0);
            let closes = goes(&mut p, 60, &mut sheet, 2);
            let closes_as_ever = goes(&mut plain, 60, &mut Vec::new(), 2);
            p.run(1.0);
            plain.run(1.0);
            let back = covers(&p);
            let other = |i: &usize| (i % 720) as f32 / 2.0 - 180.0;
            let far = (0..back.len()).filter(|i| other(i).hypot((i / 720) as f32 / 2.0 - 222.0) > 30.0 && back[*i].abs_diff(rest[*i]) > 3).count();
            assert_eq!(far, 0, "{name}: it is what it was");
            let mut turns = |p: &mut Phone, sheet: &mut Vec<u8>| {
                p.event(TOUCH_DOWN, 180.0, 762.0, 0);
                (0..8).for_each(|_| p.frame());
                p.lift(180.0, 762.0);
                p.tap(180.0, 300.0);
                let most = goes(p, 8, sheet, 1);
                p.event(TOUCH_DOWN, 180.0, 762.0, 0);
                let most = most.max(goes(p, 40, sheet, 2));
                p.lift(180.0, 762.0);
                most
            };
            let (turned, turned_as_ever) = (turns(&mut p, &mut sheet), turns(&mut plain, &mut Vec::new()));
            film.iter().for_each(|dir| std::fs::write(format!("{dir}/{name}.pgm"), [format!("P5 720 {} 255\n", sheet.len() / 720).as_bytes(), &sheet].concat()).unwrap());
            println!("{name}, {}: {took:.3} ms at rest, {slow:.2} at most as it opens; most of another picture {opens:.0} opening ({as_ever:.0} the plain one), {closes:.0} ({closes_as_ever:.0}) closing, {turned:.0} ({turned_as_ever:.0}) turned round", if night { "dark" } else { "light" });
            for (is, ever) in [(opens, as_ever), (closes, closes_as_ever), (turned, turned_as_ever)] {
                assert!(is < 1.25 * ever + 1500.0, "{name}: nothing jumps that did not: {is} where the plain one has {ever}");
            }
            assert!(took < 0.5, "{took}");
        }
    }
}

/// (On the phone, 28 December: closing a drop or a hole lost two pictures each time, "a frame took 21 ms (14 drawn, …)": as what the button is came back, its shape was asked for at each of 23 000 pixels, for the hole twice.) The dearest picture of opening
/// and closing is little more work than the plain button's: so often a shape is asked how far a point is from it, in what lights the black and in what lays it on the glass. It is less than the plain one's as she lies open.
#[test]
fn what_lights_the_button_is_little_work_on_its_way() {
    let _look = worn();
    // (the dearest picture of the way there and of the way back, and the dearest of those in which there is something on the black)
    let dearest = |name: &str| {
        let mut p = Phone::new();
        p.e.at_thumb = true;
        p.e.thumb.lights(crate::lit::of(name), page_of(false));
        p.news("front /apps/home");
        p.news("foot 1");
        p.run(3.0);
        [762.0, 300.0].map(|y| {
            p.event(TOUCH_DOWN, 180.0, y, 0);
            let (mut most, mut lights) = (0, 0);
            for n in 0..60 {
                if n == 3 { p.lift(180.0, y) }
                crate::lit::ASKS.with(|n| n.set(0));
                p.frame();
                let lit = crate::lit::ASKS.with(|n| n.get());
                // (branch.rs `cells`: a cell the outline runs through is asked at 36 places and in its middle)
                let mut laid = 0;
                p.e.thumb.liquid().cells(Rect::new(0, 1080, 720, 1600), |_, _, cover| laid += if let violet::faceplate::branch::Cover::Some(_) = cover { 37 } else { 1 });
                most = most.max(lit + laid);
                lights = lights.max(lit);
            }
            p.run(1.0);
            (most, lights)
        })
    };
    let plain = dearest("plain");
    assert!(plain.iter().all(|w| w.1 == 0));
    for (name, _) in crate::lit::LOOKS {
        for ((most, lights), (ever, _)) in dearest(name).into_iter().zip(plain) {
            println!("{name}: {most} questions in the dearest picture, {lights} of them for its light; the plain one {ever}");
            assert!(most <= ever * 5 / 4 && lights < 2_000, "{name}: {most} where the plain one has {ever}, {lights} for its light");
        }
    }
}

/// What lights the black while it moves is laid through fewer points than what does at rest: where the one becomes the other nobody sees it. Of 255 greys they are two apart at the most.
#[test]
fn the_last_picture_of_the_way_is_the_one_at_rest() {
    let _look = worn();
    for (name, look) in crate::lit::LOOKS.into_iter().filter(|l| l.1.is_lit()) {
        for night in [false, true] {
            let mut p = Phone::new();
            p.e.at_thumb = true;
            p.e.thumb.lights(Some(look_of(name)), page_of(night));
            p.news("front /apps/home");
            p.news("foot 1");
            p.run(3.0);
            let (black, (x, y)) = (p.e.thumb.liquid(), p.e.thumb.lamp_at());
            let mut lit = crate::lit::Lit::new(look_of(name), night, |dx, dy| -black.at(x + dx, y + dy));
            for lamp in [0.4, 2.0, 3.7, 5.5] {
                let (ground, _) = look.ground(night, 0.0);
                let mut pictures = [false, true].map(|moves| {
                    let mut cv = Canvas::new(720, 520);
                    cv.fill(cv.bounds(), crate::lit::grey(ground));
                    lit.draw(&mut cv, (x * SCALE, (y - 540.0) * SCALE), lamp, 1080.0, ground, moves.then_some(crate::lit::Moves { pressed: 0.0, pool: 1.0, rim: 1.0, cut: 1.0, black: &black }));
                    cv.px
                });
                // (what is beside the black is not laid on the glass)
                let on = |i: usize| black.at(((i % 720) as f32 + 0.5) / SCALE, ((i / 720) as f32 + 0.5) / SCALE + 540.0) < 0.25;
                let [rests, comes] = &mut pictures;
                let apart = (0..rests.len()).filter(|i| rests[*i] != comes[*i] && on(*i)).map(|i| (rests[i] & 255).abs_diff(comes[i] & 255)).max().unwrap_or(0);
                let light = rests.iter().map(|c| c & 255).max().unwrap();
                assert!(apart <= 2 && light > 30, "{name}, {night}, her light at {lamp}: {apart} apart, of {light}");
            }
        }
    }
}
fn look_of(name: &str) -> &'static crate::lit::Look {
    crate::lit::of(name).unwrap()
}

/// (Seen on a fresh phone, 28 December: "A drop" was tried, and nothing of it was to be seen until "At your thumb" was there as well.) Whoever tries or puts on what her button is has the button, on Home, and with it all it does; taken off again, or gone back
/// from, it is gone if it was not there before, and else it is what it was. It goes into the glass as what it is, and the other comes out of it: in no picture it is anything between.
#[test]
fn whoever_chooses_what_her_button_is_has_the_button() {
    let _look = worn();
    let wears = |p: &mut Phone, all: &[(&str, &str)]| p.e.wears(fp::look::wear(fp::look::settings_from(&[fp::look::PHONE_BASE, all].concat())));
    // (what is at the foot: how much of it is there. Where there is only her, that is her dust, which turns: there one sees that some of it is there, and only near her line)
    let all_of = |p: &Phone| p.out[1080 * 720..].iter().map(|c| c >> 24).collect::<Vec<_>>();
    let foot = |p: &Phone| {
        let v = all_of(p);
        let near = |i: usize| ((i % 720) as f32 - 359.5).hypot((i / 720) as f32 + 1080.0 - 1523.5) < 58.0;
        let round = v[(1524 - 1080) * 720 + 360] == 255;
        let dust = (0..v.len()).filter(|i| near(*i) && v[*i] > 100).count();
        if round || dust < 40 { v } else { v.iter().enumerate().map(|(i, c)| if near(i) { 1 } else { *c }).collect() }
    };
    let tone = |p: &Phone, x: f32, y: f32| p.out[(y * 2.0) as usize * 720 + (x * 2.0) as usize];
    let home = |p: &mut Phone| {
        p.news("front /apps/home");
        p.news("foot 1");
        p.run(2.0);
        assert!(p.e.resting() && !p.e.busy());
    };
    let begins = |all: &[(&str, &str)]| {
        let mut p = Phone::new();
        wears(&mut p, all);
        home(&mut p);
        p
    };
    let fresh = begins(&[]);
    assert!(!fresh.e.thumb.is() && foot(&fresh).iter().all(|c| *c == 0), "a phone as it comes has nothing there");
    let plain = foot(&begins(&[("violet", "thumb")]));
    for (name, look) in crate::lit::LOOKS {
        let there = foot(&begins(&[("violet", "thumb"), ("button", name)]));
        // ---- tried in the store, on a phone as it comes, one is led to Home: there it is, as with her at the thumb
        let mut p = begins(&[]);
        p.news("front /apps/osstore");
        p.run(0.5);
        wears(&mut p, &[("button", name)]);
        p.run(0.5);
        assert!(!p.e.thumb.is(), "{name}: in the store there is none");
        home(&mut p);
        assert!(p.e.thumb.sits() && foot(&p) == there, "{name}: it stands there");
        // ---- kept, it is the button: touched she opens, and she goes back into it
        p.event(TOUCH_DOWN, 180.0, 762.0, 0);
        p.run(0.8);
        assert!(p.e.thumb.on());
        p.lift(180.0, 762.0);
        p.tap(180.0, 300.0);
        p.run(2.0);
        assert!(!p.e.thumb.on() && foot(&p) == there, "{name}: and it is there again");
        // ---- gone back from while one looks at it: it sinks as what it is
        wears(&mut p, &[]);
        let mut pictures = 0;
        for _ in 0..90 {
            p.frame();
            if !p.e.thumb.is() { break }
            pictures += 1;
            if look.is == crate::lit::Is::Tile {
                // (near its lower corner, where nothing of her dust is)
                let c = tone(&p, 164.0, 779.0);
                assert!(c >> 24 < 255 || c & 255 > 0xE0, "{name}, picture {pictures}: it is black before it has gone, {c:08x}");
            }
        }
        assert!((6..60).contains(&pictures), "{name}: gone after {pictures} pictures");
        p.run(1.0);
        assert!(p.e.resting() && !p.e.busy() && foot(&p).iter().all(|c| *c == 0), "{name}: nothing is left of it, and nothing goes on");
        // ---- where she is at the thumb anyway it is the plain one that comes then, and the other way round
        let mut p = begins(&[("violet", "thumb")]);
        for (all, is) in [(vec![("violet", "thumb"), ("button", name)], &there), (vec![("violet", "thumb")], &plain)] {
            wears(&mut p, &all);
            // (so many pictures the foot of the glass is empty between the two: it is never exchanged on it, and nobody waits for the other)
            let mut empty = 0;
            for _ in 0..150 {
                p.frame();
                empty += usize::from(all_of(&p).iter().all(|c| *c < 8));
            }
            assert!((1..=12).contains(&empty) && p.e.thumb.sits() && foot(&p) == *is && p.e.resting(), "{name}: the one goes, the other comes: {empty} empty");
        }
    }
    // ---- "From below": nothing sits there, and a finger pulls her up anywhere. With a button of one's own it is that the finger finds, and beside it the glass is Home's
    let below = [("violet", "below")];
    let mut p = begins(&below);
    assert!(!p.e.thumb.is() && p.e.thumb.grip()[2] == 720);
    wears(&mut p, &[below[0], ("button", "hole")]);
    p.run(2.0);
    let [x0, _, x1, _] = p.e.thumb.grip();
    assert!(p.e.thumb.sits() && x0 > 240 && x1 < 480);
    p.event(TOUCH_DOWN, 180.0, 794.0, 0);
    p.run(0.8);
    assert!(p.e.thumb.on(), "from the edge she opens too, where she stands");
    p.lift(180.0, 794.0);
    p.tap(180.0, 300.0);
    p.run(2.0);
    wears(&mut p, &below);
    p.run(2.0);
    assert!(!p.e.thumb.is() && p.e.thumb.grip()[2] == 720 && p.e.resting(), "and with the look it goes again");
    fp::look::wear(fp::look::Settings::default());
}

/// The four for the canvas (1066; companion/mac/taste/os-store/v28/ring/film.py asks for it): `BUTTON_LOOP=DIR`, with home-light.pgm and home-dark.pgm (the lowest 260 points of Home) in it, writes DIR/NAME-light.gray and NAME-dark.gray: 300 pictures
/// of 720 by 520, 60 a second: at rest, touched and open, and let go of again.
#[test]
fn films_of_what_the_button_can_be() {
    let Ok(dir) = std::env::var("BUTTON_LOOP") else { return };
    let _look = worn();
    for (name, _) in crate::lit::LOOKS.into_iter().filter(|l| l.1.is != crate::lit::Is::Round) {
        for night in [false, true] {
            let tone = if night { "dark" } else { "light" };
            let home = std::fs::read(format!("{dir}/home-{tone}.pgm")).unwrap();
            let home = &home[home.len() - 720 * 520..];
            let mut p = Phone::new();
            p.e.at_thumb = true;
            p.e.thumb.lights(crate::lit::of(name), page_of(night));
            p.news("front /apps/home");
            p.news("foot 1");
            p.run(3.0);
            let mut out = Vec::with_capacity(300 * 720 * 520);
            for n in 0..300 {
                match n {
                    40 => p.event(TOUCH_DOWN, 180.0, 762.0, 0),
                    46 => p.lift(180.0, 762.0),
                    134 => p.event(TOUCH_DOWN, 180.0, 300.0, 0),
                    138 => p.lift(180.0, 300.0),
                    _ => {}
                }
                p.frame();
                if n == 120 {
                    // (all of it open, as white on black: the four alone)
                    std::fs::write(format!("{dir}/open.gray"), p.out[1080 * 720..].iter().map(|c| *c as u8).collect::<Vec<_>>()).unwrap();
                }
                out.extend(p.out[1080 * 720..].iter().zip(home).map(|(c, h)| ((c & 255) + u32::from(*h) * (255 - (c >> 24)) / 255).min(255) as u8));
            }
            assert!(p.e.resting(), "{name}: it is at rest again before the film begins anew");
            std::fs::write(format!("{dir}/{name}-{tone}.gray"), out).unwrap();
        }
    }
}

/// (The owner, 28 December: "the agent button with its glow is good, still give me some more variants of that".) Each way her light goes in the button (`fp.button`, lit.rs `LOOKS`), over light pages and dark ones: it is where the black is and nowhere
/// else, asks for no picture more than her ring does and none for whoever wants less movement, goes round without a jump, and is gone as she opens. `LIT_SHOTS=DIR`: each at rest and under a finger.
#[test]
fn every_way_her_light_goes_stays_in_the_button() {
    let _look = worn();
    let begins = |name: &str, night: bool| {
        let mut p = Phone::new();
        p.e.at_thumb = true;
        p.e.thumb.lights(crate::lit::of(name), page_of(night));
        p.news("front /apps/home");
        p.news("foot 1");
        p.run(3.0);
        p
    };
    assert_eq!(violet::faceplate::look::OPTIONS.iter().find(|o| o.0 == "button").unwrap().1[1..], crate::lit::LOOKS.map(|l| l.0), "each can be put on, and there is none that nobody can have");
    let foot = 1440 * 720..1600 * 720;
    let far = |i: usize| ((i % 720) as f32 - 359.5).hypot((i / 720 + 1440) as f32 - 1523.5) / 2.0;
    let mut shots: Vec<Vec<u8>> = Vec::new();
    for (name, _) in crate::lit::LOOKS.into_iter().filter(|l| l.1.is == crate::lit::Is::Round) {
        for night in [false, true] {
            let (mut p, mut plain) = (begins(name, night), begins("plain", night));
            let mut shot = |p: &Phone| shots.push((1464..1584).flat_map(|y| (300..420).map(move |x| (x, y))).map(|(x, y)| { let c = p.out[y * 720 + x]; ((c & 0xff) + if night { 0 } else { 255 - (c >> 24) }).min(255) as u8 }).collect());
            // ---- nowhere but on the black; and there one sees it
            let (a, b) = (&p.out[foot.clone()], &plain.out[foot.clone()]);
            assert!(a.iter().zip(b).all(|(a, b)| a >> 24 == b >> 24), "{name}: the button is where it was");
            assert!(p.out[..foot.start] == plain.out[..foot.start] && (0..a.len()).filter(|i| far(*i) > 25.0).all(|i| a[i] == b[i]), "{name}: no light beside it");
            let lit = (0..a.len()).filter(|i| far(*i) < 23.5 && (a[*i] & 255).abs_diff(b[*i] & 255) > 8).count();
            assert!(lit > 900, "{name}, {night}: {lit} pixels of it");
            // its grey by day, and she is black on it; in the dark it is dark as all of the others are by day too
            let middle = a[(1524 - 1440) * 720 + 360] & 255;
            assert!(if name == "day" && !night { middle > 0xD8 } else { middle < 0x30 }, "{name}, {night}: {middle:x}");
            if name == "day" && !night {
                assert!((0..a.len()).filter(|i| (11.0..16.0).contains(&far(*i)) && a[*i] & 255 < 0x60).count() > 40, "her dust is dark on it");
            }
            shot(&p);
            // ---- a second of it: as many pictures as her ring has, of the same square, and nothing in them jumps
            let mut was = p.out.clone();
            let (mut most, mut took) = (0.0f32, f64::MAX);
            for _ in 0..(1.0 / thumb::BEAT) as usize {
                p.t += thumb::BEAT;
                p.e.step(p.t, 1.0 / 60.0);
                let at = std::time::Instant::now();
                let (r, _) = p.p.frame(&mut p.e, &p.f, p.t, true).expect("a picture of her ring");
                took = took.min(at.elapsed().as_secs_f64() * 1e3);
                p.p.paint(&p.e, &mut p.out, r);
                assert!(r.x0 >= 310 && r.x1 <= 410 && r.y0 >= 1474 && r.y1 <= 1574, "{r:?}");
                let ways = foot.clone().filter(|i| (17.5..23.5).contains(&far(i - foot.start))).map(|i| (p.out[i] & 255).abs_diff(was[i] & 255) as f32);
                let (n, all) = ways.fold((0, 0.0), |(n, all), d| (n + 1, all + d));
                most = most.max(all / n as f32);
                was.copy_from_slice(&p.out);
            }
            assert!(most < 6.0 && !p.e.busy() && p.e.resting(), "{name}: {most} of 255 is another from one picture to the next");
            println!("{name}, {}: {took:.3} ms a picture", if night { "dark" } else { "light" });
            assert!(took < 0.4, "{name}: {took} ms");
            // ---- a finger: it answers in the first picture, goes out without a jump, and open she is as ever; closed it is there again
            for q in [&mut p, &mut plain] {
                q.t = 20.0;
                q.run(0.5);
            }
            let sum = |p: &Phone| foot.clone().filter(|i| far(i - foot.start) < 23.0).map(|i| (p.out[i] & 255) as f32).sum::<f32>() / 6600.0;
            let (rests, mut seen) = (sum(&p), vec![sum(&p) - sum(&plain)]);
            for q in [&mut p, &mut plain] {
                q.event(TOUCH_DOWN, 180.0, 762.0, 0);
            }
            for n in 0..40 {
                p.frame();
                plain.frame();
                if n == 1 { shot(&p) }
                seen.push(sum(&p) - sum(&plain));
            }
            assert!(seen[40] == 0.0 && seen.windows(2).all(|w| (w[1] - w[0]).abs() < 0.34 * rests.max(12.0)), "{name}, {night}: {rests}, {seen:?}");
            p.run(1.0);
            plain.run(1.0);
            assert!(p.e.thumb.on() && p.out == plain.out, "{name}: open, all of her is as it was");
            for q in [&mut p, &mut plain] {
                q.lift(180.0, 762.0);
                q.tap(180.0, 300.0);
                q.run(2.0);
            }
            assert!((sum(&p) - sum(&plain)).abs() > 1.5, "{name}: and closed it is there again");
        }
    }
    if let Ok(dir) = std::env::var("LIT_SHOTS") {
        std::fs::write(format!("{dir}/buttons.pgm"), [format!("P5 120 {} 255\n", 120 * shots.len()).into_bytes(), shots.concat()].concat()).unwrap();
    }
    // ---- less movement: she stands, and nothing is drawn for her light
    violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[violet::faceplate::look::PHONE_BASE, &[("reduce", "on"), ("button", "turn")][..]].concat()));
    let p = begins("turn", false);
    assert!(!p.e.thumb.lives() && !p.e.busy());
    violet::faceplate::look::wear(Default::default());
}

/// The owner, 27 December: "the at your thumb is not really working, because I don't see the agent there". She sits at the foot of Home, from the moment she was chosen in the OS Store on: a
/// finger that comes down on her opens her, and may slide on; tapped she stays open. In an application, or where Home has something at its foot, she has gone into the glass, and what
/// is there is touched.
#[test]
fn she_sits_at_the_foot_of_home() {
    let _look = worn();
    let mut p = Phone::new();
    let place = |p: &Phone| p.said.split(' ').skip(2).map(|w| w.parse::<i32>().unwrap()).collect::<Vec<_>>();
    let black = |p: &Phone, x: f32, y: f32| p.out[(y * 2.0) as usize * 720 + (x * 2.0) as usize] >> 24 == 255;
    let nothing = |p: &Phone| p.out[1400 * 720..].iter().all(|c| *c == 0);
    p.news("front /apps/home");
    p.news("foot 1");
    p.run(1.0);
    assert!(nothing(&p), "whoever has not chosen her sees nothing of her");
    p.e.at_thumb = true;
    p.run(1.0);
    let at = place(&p);
    assert!((1468..1480).contains(&at[11]) && at[0] == 0 && at[3..7] == [0; 4] && at[12..16] == [276, 1440, 444, 1600], "she is there, and a finger on her is hers: {at:?}");
    assert!(black(&p, 180.0, 742.0) && black(&p, 180.0, 782.0) && black(&p, 158.0, 762.0) && !black(&p, 154.0, 762.0) && !black(&p, 180.0, 790.0) && p.out[..1468 * 720].iter().all(|c| *c == 0), "a drop, and nothing else");
    // (the names of Home's right row begin at 206, and those of the fifth stand as high as she does: she is on none)
    assert!((1400..1600).all(|y| p.out[y * 720 + 410..(y + 1) * 720].iter().all(|c| *c == 0)));
    let ring = |p: &Phone| p.out[1480 * 720..1570 * 720].iter().filter(|c| **c & 0xff > 0x60).count();
    assert!(ring(&p) > 60, "with her ring in it: {}", ring(&p));
    // (28 December, the owner: "the ring is not really moving") her ring lives as long as she is there, however long that is; nothing else is drawn for it, and nothing holds the phone awake
    p.run(30.0);
    assert!(!p.e.busy() && p.e.resting() && p.e.thumb.lives());
    let (mut moved, mut took, mut pixels) = (0.0, 0.0, 0);
    let bright = |p: &Phone| (1474..1574).flat_map(|y| (310..410).map(move |x| (x, y))).map(|(x, y)| (p.out[y * 720 + x] & 0xff) as i32).collect::<Vec<_>>();
    let mut was = bright(&p);
    let beats = (1.0 / thumb::BEAT) as usize;
    for _ in 0..beats {
        p.t += thumb::BEAT;
        let began = std::time::Instant::now();
        p.e.step(p.t, 1.0 / 60.0);
        let (r, at) = p.p.frame(&mut p.e, &p.f, p.t, true).expect("a picture of her ring");
        p.p.paint(&p.e, &mut p.out, r);
        took += began.elapsed().as_secs_f64() * 1000.0;
        assert!(r.x0 >= 310 && r.x1 <= 410 && r.y0 >= 1474 && r.y1 <= 1574 && at[1] == 256, "no more than her ring: {r:?}");
        pixels += r.width() * r.height();
        let now = bright(&p);
        moved += now.iter().zip(&was).map(|(a, b)| (a - b).abs() as f32).sum::<f32>() / 7744.0;
        was = now;
    }
    eprintln!("at rest at the thumb: {beats} pictures and {pixels} pixels a second, {took:.1} ms of it here; it changes by {:.2} of 255 a picture", moved / beats as f32);
    assert!(pixels < 160_000 && moved / beats as f32 > 1.5, "{pixels} {moved}");
    // (the screen goes off: no picture any more, until it is on again)
    p.news("screen off");
    assert!(!p.e.thumb.lives() && !p.e.busy() && p.e.due().is_none());
    p.news("screen on");
    p.run(1.0);
    assert!(p.e.thumb.lives() && ring(&p) > 60);
    // a finger comes down on her and slides on to Other
    p.did();
    p.event(TOUCH_DOWN, 186.0, 760.0, 0);
    p.run(0.6);
    assert!(p.e.thumb.on() && black(&p, 64.0, 676.0) && place(&p)[1] == 205 && place(&p)[9] == 0, "she is open under it");
    p.event(TOUCH_MOVE, 240.0, 700.0, 0);
    p.frame();
    p.event(TOUCH_MOVE, 296.0, 676.0, 0);
    p.run(0.2);
    p.lift(296.0, 676.0);
    let did = p.did();
    assert!(did.contains("set ui.agent write; open /apps/agent") || did.contains("set ui.agent pair; open /apps/agent"), "{did}");
    p.run(1.0);
    p.news("front /apps/agent");
    p.run(2.6);
    assert!(nothing(&p) && p.e.resting(), "her page has all of the glass");
    // Home again: she is there; tapped she opens and stays, beside her she closes and is the drop
    p.news("front /apps/home");
    p.run(1.0);
    assert!(black(&p, 180.0, 744.0) && p.e.resting());
    p.did();
    p.tap(180.0, 758.0);
    p.run(1.0);
    assert!(p.e.thumb.on() && p.did().is_empty() || p.e.thumb.on());
    p.tap(180.0, 300.0);
    p.run(1.0);
    assert!(!p.e.thumb.on() && black(&p, 180.0, 744.0) && !black(&p, 180.0, 700.0) && !p.did().contains("open "));
    // an application opens, or Home needs its foot: she goes into the glass; and what is pulled down has all of the glass
    for (gone, back) in [("front /apps/maps", "front /apps/home"), ("foot 0", "foot 1")] {
        p.news(gone);
        p.run(0.8);
        assert!(nothing(&p) && place(&p)[11] == 1600 && place(&p)[12..16] == [0; 4], "{gone}: {:?}", place(&p));
        p.news(back);
        p.run(1.0);
        assert!(black(&p, 180.0, 744.0), "{back}");
    }
    p.drag((180.0, 8.0), (184.0, 240.0), 0.4, true);
    p.lift(184.0, 240.0);
    p.run(1.4);
    assert!(p.e.open && nothing(&p));
    // held in an application, the side key brings her up out of the glass, and she goes there again
    p.e.close();
    p.news("front /apps/maps");
    p.run(1.4);
    p.news("thumb");
    p.run(0.05);
    let first = place(&p)[11];
    p.run(1.0);
    assert!(first > 1300 && p.e.thumb.on() && black(&p, 180.0, 700.0));
    p.tap(180.0, 200.0);
    p.run(1.0);
    assert!(nothing(&p) && p.e.resting());
}

/// "The top edge is producing glitches", the owner, of her at the thumb (27 December). What goes on at the top and at the foot at the same time, on the glass as the phone puts it together (whole.rs), picture by picture:
/// a word comes and goes while she sits there, while she opens and while she is open; Home scrolls under her; an application opens over Home; she is called where Home has something at its foot; one of the four is chosen
/// and her page comes under the black; the control center is pulled down over her. Nothing is ever left where it was, the page never goes out of focus at once, and the black that runs over the glass only gets more.
#[test]
fn nothing_glitches_while_she_is_at_the_thumb() {
    let _look = worn();
    // a page with boxes and lines on it, and where it is scrolled to
    let page = |off: usize| (0..720 * 1600).map(|i| { let (x, y) = (i % 720, i / 720 + off); if y % 168 < 8 || x % 360 < 8 { 0xffff_ffff } else if y % 42 < 5 && x % 360 > 60 && x % 360 < 200 { 0xff20_2020 } else { 0xfff0_f0f0 } }).collect::<Vec<Color>>();
    let fog = |p: &Phone| p.said.split(' ').nth(11).map_or(0, |n| n.parse::<i32>().unwrap());
    // each picture is what it would be if it were put together from nothing
    let look = |p: &mut Phone, n: usize, what: &str| {
        for i in 0..n {
            let was = (fog(p), p.keeps());
            p.frame();
            let left = p.whole.as_mut().unwrap().left_over();
            assert!(left.is_empty(), "{what}, picture {i}: rows {:?} to {:?} are of before", left.first(), left.last());
            // (where she comes out of the glass's own edge she is as thin as a thread for a moment, and so is what is between them; and between her black and the drop round the camera as they meet)
            let n: Vec<_> = notches(&p.out).into_iter().filter(|n| (100..1560).contains(&n.1)).collect();
            assert!(n.is_empty(), "{what}, picture {i}: the edge has notches, {:?}", &n[..n.len().min(6)]);
            // (under black that is over all of the glass it may)
            let seen = p.whole.as_ref().unwrap().screen.iter().step_by(97).any(|c| c & 0xff_ffff != 0);
            assert!(!seen || (fog(p) - was.0).abs() < 300, "{what}, picture {i}: the page goes from {} to {} out of focus at once", was.0, fog(p));
            // (its light comes back in one go where her page came out of the black: that is all of the glass, and black)
            let her_page = what.starts_with("her page");
            assert!(!seen || her_page || p.keeps().abs_diff(was.1) <= 12 && p.keeps() >= 204, "{what}, picture {i}: the page keeps {} of its light, and then {}", was.1, p.keeps());
        }
    };
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.news("foot 1");
    p.e.at_thumb = true;
    p.on_glass(&page(0));
    look(&mut p, 40, "she comes up");
    let word = |w: &str| Say::word(w, With::Dots).opens("/apps/agent");
    p.say("agent", word("Thinking"));
    look(&mut p, 30, "a word comes while she sits there");
    // Home scrolls: all of it is another picture each time, and her ring turns meanwhile
    for i in 1..40 {
        let next = page(i * 7);
        p.whole.as_mut().unwrap().drew(Rect::new(0, 0, 720, 1600), |px| px.copy_from_slice(&next));
        look(&mut p, 1, "Home scrolls under her");
    }
    p.news("say agent");
    p.event(TOUCH_DOWN, 182.0, 762.0, 0);
    look(&mut p, 9, "the word goes as she opens");
    p.say("agent", word("Listening"));
    look(&mut p, 40, "another comes while she opens");
    p.event(TOUCH_UP, 182.0, 762.0, 0);
    p.news("say agent");
    look(&mut p, 40, "and goes while she is open");
    p.tap(180.0, 300.0);
    look(&mut p, 14, "she closes");
    // an application opens, and she goes into the glass; then the side key calls her there, and once more
    p.news("front /apps/maps");
    look(&mut p, 40, "an application opens as she closes");
    p.news("thumb");
    look(&mut p, 12, "called over an application");
    p.news("thumb");
    look(&mut p, 50, "and sent away again");
    // Home, but there is something at its foot; it goes while she is open
    p.news("front /apps/home");
    p.news("foot 0");
    look(&mut p, 10, "Home has something at its foot");
    p.news("thumb");
    look(&mut p, 40, "called over that");
    p.news("foot 1");
    look(&mut p, 10, "that goes");
    // one is chosen: the black over the glass only gets more, and once all of it is black her page is under it
    p.event(TOUCH_DOWN, 140.0, 652.0, 0);
    look(&mut p, 10, "one of them is meant");
    p.event(TOUCH_UP, 140.0, 652.0, 0);
    let black = |p: &Phone| p.whole.as_ref().unwrap().screen.iter().map(|c| c & 0xff_ffff == 0).collect::<Vec<_>>();
    let mut was = black(&p);
    for i in 0..60 {
        look(&mut p, 1, "chosen");
        let now = black(&p);
        let lost = was.iter().zip(&now).enumerate().filter(|(_, (a, b))| **a && !**b).map(|(i, _)| (i % 720, i / 720)).collect::<Vec<_>>();
        // (the letters and signs that go in it, and a pixel along its edge; the one that was meant has swollen, and gives that back)
        assert!(i < 8 || lost.is_empty(), "picture {i}: the black gives back {} pixels, at {:?}", lost.len(), &lost[..lost.len().min(4)]);
        was = now;
        if was.iter().all(|b| *b) {
            break;
        }
    }
    assert!(was.iter().all(|b| *b), "all of the glass is black");
    let hers: Vec<Color> = (0..720 * 1600).map(|i| if i / 720 % 200 < 20 { 0xffc0_c0c0 } else { 0xff00_0000 }).collect();
    p.whole.as_mut().unwrap().drew(Rect::new(0, 0, 720, 1600), |px| px.copy_from_slice(&hers));
    assert!(black(&p).iter().all(|b| *b), "nothing of her page is seen before the black goes");
    p.news("front /apps/agent");
    look(&mut p, 80, "her page comes out of the black");
    assert!(p.whole.as_ref().unwrap().screen.iter().zip(&hers).all(|(a, b)| a & 0xff_ffff == b & 0xff_ffff) && p.e.resting());
    // Home again, and the control center is pulled down over her while a word stands there
    let home = page(0);
    p.whole.as_mut().unwrap().drew(Rect::new(0, 0, 720, 1600), |px| px.copy_from_slice(&home));
    p.news("front /apps/home");
    p.say("agent", word("Working"));
    look(&mut p, 50, "Home again");
    p.event(TOUCH_DOWN, 40.0, 4.0, 1);
    for i in 1..=30 {
        p.event(TOUCH_MOVE, 40.0 + i as f32, 4.0 + 9.0 * i as f32, 0);
        look(&mut p, 1, "pulled down over her");
    }
    p.event(TOUCH_UP, 70.0, 274.0, 0);
    look(&mut p, 60, "it comes to rest");
    p.e.close();
    look(&mut p, 60, "and goes, and she is there again");
    assert!(p.e.thumb.sits() && p.key() == "agent");
    // "From below": nothing sits there; pulled up and let go of, caught, while the word at the top goes; then on, slowly through the neck, until she lets go of the glass and opens
    (p.e.at_thumb, p.e.from_below) = (false, true);
    look(&mut p, 60, "she goes into the glass");
    p.event(TOUCH_DOWN, 120.0, 790.0, 0);
    for i in 1..=26 {
        p.event(TOUCH_MOVE, 120.0 + i as f32, 790.0 - 2.0 * i as f32, 0);
        look(&mut p, 1, "pulled up from below");
    }
    p.event(TOUCH_UP, 146.0, 738.0, 0);
    p.news("say agent");
    look(&mut p, 4, "it sinks back, and the word goes");
    p.event(TOUCH_DOWN, 146.0, 778.0, 0);
    for i in 1..=8 {
        p.event(TOUCH_MOVE, 146.0, 778.0 - 2.0 * i as f32, 0);
        look(&mut p, 1, "caught again");
    }
    p.event(TOUCH_UP, 146.0, 762.0, 0);
    look(&mut p, 40, "and let go of");
    assert!(!p.e.thumb.is() && fog(&p) == 0);
    p.event(TOUCH_DOWN, 250.0, 794.0, 0);
    for i in 1..=180 {
        p.event(TOUCH_MOVE, 250.0, 794.0 - 0.5 * i as f32, 0);
        look(&mut p, 1, "slowly, until she lets go of the glass");
    }
    assert!(p.e.thumb.on());
    p.event(TOUCH_UP, 250.0, 704.0, 0);
    p.news("front /apps/maps");
    look(&mut p, 60, "an application opens over her");
}

/// A page is read by the runtime in parts, and only then goes out of focus: whoever says how far knows after how many frames that is (`READ`).
#[test]
fn a_page_is_read_before_it_goes_out_of_focus() {
    use crate::{fog::Haze, motion_draw::Flat};
    let page = vec![0xff80_8080u32; 720 * 1600];
    let mut h = Haze::default();
    let frames = (1..60).find(|_| {
        h.reads(&Flat { px: &page, w: 720 }, (1, 1));
        h.ready()
    });
    assert_eq!(frames, Some(READ as i32));
}

/// She touches something: a soft mark lies there at once and fades, and whoever sent it hears when it is there. Nothing else moves.
#[test]
fn one_sees_where_she_touches() {
    let _look = worn();
    let mut p = Phone::new();
    p.say("agent", Say::word("Writing", With::Dots).opens("/apps/agent"));
    p.run(1.2);
    p.did();
    p.say("agent", Say::taps("Sending", 322, 760).opens("/apps/agent"));
    p.run(0.08);
    assert!(!p.did().contains("landed"));
    p.run(0.08);
    assert!(p.did().contains("top tell agent landed"));
    let there = p.out[760 * 2 * 720 + 644] >> 24;
    assert!((70..=90).contains(&there), "it lies on the place, and what it lies on is seen through it: {there}");
    assert!((60..720).all(|y| (0..360).all(|x| p.out[y * 2 * 720 + x * 2] >> 24 == 0)), "nothing between the top and the place");
    p.run(1.0);
    assert!(p.key() == "agent" && !p.did().contains("landed"));
    assert!((60..800).all(|y| (0..360).all(|x| p.out[y * 2 * 720 + x * 2] >> 24 == 0)), "nothing is left on the page");
}

/// Any application may use the same part for something of its own, under its own name and sign, and never as the phone.
#[test]
fn an_application_shows_how_far_something_of_its_own_is() {
    let _look = worn();
    let mut p = Phone::new();
    let live = |p: &mut Phone, s: &Say| p.e.news(&format!("say live:/apps/pizza {}", s.wire()));
    live(&mut p, &Say::note("Margherita", "On its way").share(40, "Pizza").sign("face:Mara").opens("/apps/settings").steps(&[("In the oven", Step::Done), ("On its way", Step::Now)]));
    p.run(2.0);
    let c = p.e.card.as_ref().unwrap();
    let Stands::Said(s) = &c.stands else { panic!() };
    assert_eq!((s.sign.as_str(), s.open.as_str()), ("app:pizza", "/apps/pizza"), "its own sign, and back to itself");
    p.run(6.0);
    assert!(p.e.card.as_ref().unwrap().stands.small(), "then it is a bead");
    p.did();
    p.tap(150.0, 20.0);
    p.run(0.5);
    p.tap(150.0, 37.0);
    assert!(p.did().contains("open /apps/pizza"));
    p.e.news("say live:/apps/pizza");
    p.run(2.0);
    assert!(p.key().is_empty());
    // not a question, not Violet's eye, not her drop, not her name
    live(&mut p, &Say::ask("Violet asks for your passcode", "", "No", "Yes"));
    p.run(1.0);
    assert!(p.key().is_empty());
    live(&mut p, &Say::looks("Violet"));
    p.run(1.5);
    let (Stands::Small(s) | Stands::Said(s)) = &p.e.card.as_ref().unwrap().stands else { panic!() };
    assert!(matches!(&s.what, What::Word { word, with: With::Nothing } if word == "pizza") && !p.e.see.alive());
    // the application is gone, and what it said with it
    p.e.news("bye live:/apps/pizza");
    p.run(2.0);
    assert!(p.key().is_empty());
}

/// The edge of what is pulled down is black all along it, also while it goes over keys that are still there.
#[test]
fn the_edge_of_the_black_is_black_however_fast_it_goes() {
    let _look = worn();
    for ms in [80, 160, 320] {
        let mut p = Phone::new();
        p.event(TOUCH_DOWN, 180.0, 6.0, 1);
        for i in 1..=14 {
            p.event(TOUCH_MOVE, 180.0, 6.0 + i as f32 * 22.0, 0);
            p.frame();
        }
        p.event(TOUCH_UP, 180.0, 314.0, 0);
        p.run(1.0);
        assert!(p.e.open && p.out[(LIGHT * 2.0) as usize * 720 + 180] & 0xff > 0xc0, "the light is there, bright");
        p.event(TOUCH_DOWN, 180.0, 540.0, 1);
        let n = (ms as f32 / 16.7).ceil() as usize;
        let mut over = 0;
        for i in 1..=n + 40 {
            if i <= n {
                p.event(TOUCH_MOVE, 180.0, 540.0 - 300.0 * i as f32 / n as f32, 0);
            } else if i == n + 1 {
                p.event(TOUCH_UP, 180.0, 240.0, 0);
            }
            p.frame();
            // (between the two sides of the keys; the ring lies in the middle)
            for x in (60..660).step_by(12).filter(|x| !(290..430).contains(x)) {
                let foot = (0..1600).take_while(|row| p.out[row * 720 + x] >> 24 == 255).count();
                let lit = (foot.saturating_sub(5)..foot).map(|row| p.out[row * 720 + x] & 0xff).max().unwrap_or(0);
                assert!(lit < 10, "{ms} ms, picture {i}, column {x}: {lit} at the edge at {foot}");
                over += usize::from((112..600).contains(&foot) && (0..foot).any(|row| p.out[row * 720 + x] & 0xff > 60));
            }
        }
        assert!(p.e.resting() && over > 0, "{ms}: they went with it");
    }
}

/// What stands in it lies still, and all of it comes into focus together, with how far it is pulled, at any speed (591 of the canvas: "but 591 and 590 is good, probably 591 best"): dark at first, then far out
/// of focus, clear before the edge rests; and nothing of it is ever cut by the edge. Violet's ring is white and sharp from the moment the edge leaves it.
#[test]
fn all_of_it_comes_into_focus_together() {
    let _look = worn();
    for (slim, wave, blurs) in FORMS.into_iter().flat_map(|(s, w)| [(s, w, false), (s, w, true)]) {
        // what is there at rest: the light of each thing, and of her ring
        let plan = panel::plan(slim);
        let boxes = [("the search", (plan.x, plan.find, plan.w, 44.0)), ("the keys", (plan.x, KEYS - 28.0, plan.w, 56.0)), ("the light", (plan.x, plan.lines[0].unwrap() - 12.0, plan.w, 24.0)), ("the sound", (plan.x, plan.lines[1].unwrap() - 12.0, plan.w, 24.0))];
        let light = |(x, y, w, h): (f32, f32, f32, f32)| fp::bounds(x, y, w, h);
        let sum = |p: &Phone, r: Rect| (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| u64::from(p.out[y as usize * 720 + x as usize] & 0xff)).sum::<u64>();
        // (how sharp it is: the steepest step beside each other)
        let steep = |p: &Phone, r: Rect| (r.y0..r.y1).flat_map(|y| (r.x0 + 1..r.x1).map(move |x| (x, y))).map(|(x, y)| { let at = |x: i32| (p.out[y as usize * 720 + x as usize] & 0xff) as i32; (at(x) - at(x - 1)).unsigned_abs() }).max().unwrap();
        for ms in [120, 400, 1600] {
            let mut p = Phone::new();
            (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave, p.e.see.blurs) = (slim, wave, blurs);
            p.run(0.5);
            p.idles();
            p.event(TOUCH_DOWN, 180.0, 6.0, 1);
            let n = ms * 6 / 100;
            let mut shares = Vec::new();
            for i in 1..=n + 70 {
                if i <= n {
                    p.event(TOUCH_MOVE, 180.0, 6.0 + 296.0 * i as f32 / n as f32, 0);
                } else if i == n + 1 {
                    p.event(TOUCH_UP, 180.0, 302.0, 0);
                }
                p.frame();
                let c = &p.e.liquid.cloth;
                shares.push((c.tip / c.first(), boxes.map(|b| (sum(&p, light(b.1)), steep(&p, light(b.1)))), p.e.stands()));
                // her ring: every dot of it that is well inside the black is as it is at rest
                let (x, y, _, there) = c.ring();
                if p.e.open && c.tip < c.first() {
                    let lit = (((y - 17.0) * 2.0) as usize..((y + 17.0) * 2.0) as usize).flat_map(|py| (((x - 17.0) * 2.0) as usize..((x + 17.0) * 2.0) as usize).map(move |px| (px, py)));
                    let most = lit.filter(|&(px, py)| (c.at(px as f32 / 2.0) * 2.0 - py as f32) > 14.0).map(|(px, py)| p.out[py * 720 + px] & 0xff).max().unwrap_or(0);
                    let over = c.at(x) - y;
                    assert!(over < 4.0 || there == 1.0 && most > 0xc0, "slim {slim}, wave {wave}, {ms} ms, picture {i}: her ring is {most}, the edge {over} under its middle");
                }
            }
            let (_, rest, _) = shares[shares.len() - 1];
            assert!(p.e.open && p.e.stands() == 1.0 && rest.iter().all(|r| r.0 > 20_000 && r.1 > 30), "{rest:?}");
            for (i, (way, now, there)) in shares.iter().enumerate() {
                let of = |k: usize| now[k].0 as f32 / rest[k].0 as f32;
                if *way < 0.25 {
                    assert!((0..4).all(|k| of(k) < 0.01), "slim {slim}, wave {wave}, {ms} ms, picture {i}: it is seen at {way}");
                } else if (0.93..1.001).contains(way) {
                    // (the lower line's two ends lie under the edge's shoulders until it is nearly at rest)
                    assert!((0..if *way < 0.99 { 3 } else { 4 }).all(|k| (of(k) - 1.0).abs() < 0.02), "slim {slim}, wave {wave}, {ms} ms, picture {i}: all of it is there at {way}: {:?}", [of(0), of(1), of(2), of(3)]);
                } else if *way > 0.6 {
                    // (the search and the keys are well inside by then: as light as each other)
                    assert!((of(0) - of(1)).abs() < 0.12, "slim {slim}, wave {wave}, {ms} ms, picture {i}: together, {} and {}", of(0), of(1));
                    // (from out of focus only for whoever has the page behind it so; for all others it gets its light, sharp from the first moment on)
                    assert!(!blurs || *there > 0.93 || now[1].1 < rest[1].1 * 3 / 4, "slim {slim}, wave {wave}, {ms} ms, picture {i}: it is sharp already at {way}");
                }
            }
        }
    }
}

/// **Coming and going, all of it is there in every picture, its right half as its left** (28 December 2026, the owner: "the right half of the control center pull glitches when you close it, just glitches from not being there to
/// being there"). Whatever goes on beside the camera meanwhile, whichever edge it has, however it comes and goes, and while the application under it draws its own right half: the black hangs from the glass's upper edge without
/// a hole; it is the same on both sides; what a word stands in is there from the first picture to the last, and never parts from it and comes again; and nothing of the picture before is left on the glass.
/// (The slim one was all that was drawn as long as there was any of it: the black round "Building" got as small as the camera with it, and all of it was there again at once, a moment after.)
#[test]
fn both_halves_of_it_are_there_in_every_picture() {
    let _look = worn();
    let page: Vec<Color> = (0..720 * 1600).map(|i| if i / 720 % 60 < 4 { 0xffb0_b0b0 } else { 0xfff4_f4f4 }).collect();
    // how deep the black is in every column; and that there is no hole in it
    let deep = |p: &Phone, what: &str| -> Vec<usize> {
        (0..720).map(|x| {
            let d = (0..1600).take_while(|y| p.out[y * 720 + x] >> 24 == 255).count();
            let under = (d + 3..1600).find(|y| p.out[y * 720 + x] >> 24 == 255);
            assert!(under.is_none(), "{what}: a hole in column {x} from {d} to {under:?}: {:?}", (d - 3..d + 8).map(|y| (x - 3..x + 4).map(|x| p.out[y * 720 + x] >> 24).collect::<Vec<_>>()).collect::<Vec<_>>());
            d
        }).collect()
    };
    for (slim, wave) in FORMS {
        for beside in ["nothing", "a word", "two at once"] {
            for way in ["touched beside", "thrown up", "Home", "caught", "something in it opened"] {
                let mut p = Phone::new();
                (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave) = (slim, wave);
                p.news("front /apps/maps");
                if beside != "nothing" {
                    p.say("work", Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent"));
                }
                if beside == "two at once" {
                    p.say("agent", Say::word("Thinking", With::Dots).opens("/apps/agent"));
                }
                p.run(3.0);
                p.idles();
                p.on_glass(&page);
                let word = deep(&p, "the word");
                let (mut n, mut was) = (0, 0);
                let mut look = |p: &mut Phone, what: &str| {
                    n += 1;
                    // (not while that is being read, or out of focus: then it is laid a little later)
                    if n % 3 == 0 && p.p.hazed == 0 {
                        let to = 0xffc0_c0c0 + n % 7;
                        p.whole.as_mut().unwrap().drew(Rect::new(360, 200, 720, 700), |px| (200..700).for_each(|y| px[y * 720 + 360..(y + 1) * 720].fill(to)));
                    }
                    p.frame();
                    let what = format!("slim {slim}, wave {wave}, {beside}, {way}, {what} {n}");
                    let now = deep(p, &what);
                    if beside != "two at once" {
                        // (a finger beside the middle has it lean to that side)
                        let lean = 2.0 * p.e.liquid.cloth.belly().off.abs() + 3.0;
                        let (l, r) = ((0..360).map(|x| now[x]).sum::<usize>() as f32 / 360.0, (360..720).map(|x| now[x]).sum::<usize>() as f32 / 360.0);
                        assert!((l - r).abs() < 1.0 + 2.0 * lean, "{what}: {l} at the left, {r} at the right");
                    }
                    // (what stands beside the camera is black all the time, as deep as it is there: no column of it gets bare)
                    let bare = (0..720).filter(|&x| word[x] > 60 && now[x] < 60).count();
                    // (as it is pulled down what hangs there draws itself together, a little with each picture)
                    assert!(if p.e.open || p.e.finger_is_down() { bare < was + 90 } else { bare <= was }, "{what}: {bare} columns of what stands beside the camera are bare, after {was}");
                    was = bare;
                    assert!(p.whole.as_mut().unwrap().left_over().is_empty(), "{what}: something was left over");
                    // (painted a part at a time it is what it is painted at once)
                    let mut all = vec![0; 720 * 1600];
                    p.p.paint(&p.e, &mut all, Rect::new(0, 0, 720, 1600));
                    assert!(all == p.out, "{what}: a part of it was not painted");
                };
                p.event(TOUCH_DOWN, 184.0, 6.0, 1);
                for i in 1..=30 {
                    p.event(TOUCH_MOVE, 184.0, 6.0 + 9.0 * i as f32, 0);
                    look(&mut p, "pulled");
                }
                p.event(TOUCH_UP, 184.0, 276.0, 0);
                (0..70).for_each(|_| look(&mut p, "opened"));
                assert!(p.e.open && p.e.stands() == 1.0);
                match way {
                    "touched beside" => {
                        p.event(TOUCH_DOWN, 180.0, 720.0, 0);
                        look(&mut p, "a finger");
                        p.event(TOUCH_UP, 180.0, 720.0, 0);
                    }
                    "something in it opened" => p.e.close(),
                    _ => {
                        // (Home: a finger from the lower edge of the glass)
                        let y = if way == "Home" { 797.0 } else { 300.0 };
                        p.event(TOUCH_DOWN, 180.0, y, 0);
                        for i in 1..=6 {
                            p.event(TOUCH_MOVE, 180.0, y - 22.0 * i as f32, 0);
                            look(&mut p, "pushed");
                        }
                        p.event(TOUCH_UP, 180.0, y - 132.0, 0);
                    }
                }
                if way == "caught" {
                    (0..4).for_each(|_| look(&mut p, "goes"));
                    p.event(TOUCH_DOWN, 120.0, 40.0, 1);
                    for i in 1..=8 {
                        p.event(TOUCH_MOVE, 120.0, 40.0 + 6.0 * i as f32, 0);
                        look(&mut p, "caught");
                    }
                    for i in 1..=6 {
                        p.event(TOUCH_MOVE, 120.0, 88.0 - 14.0 * i as f32, 0);
                        look(&mut p, "thrown up");
                    }
                    p.event(TOUCH_UP, 120.0, 4.0, 0);
                }
                (0..110).for_each(|_| look(&mut p, "goes"));
                assert!(!p.e.open && !p.e.liquid.cloth.on(), "slim {slim}, wave {wave}, {beside}, {way}");
                assert!(beside == "nothing" || p.e.card.as_ref().is_some_and(|c| c.stands.small()));
            }
        }
    }
}

/// **There is one measure of focus for all of it** (591 of the canvas; 28 December 2026, the owner: "the edge blur is not needed ... just make at once the variation of that animation"). At any height of the edge, coming and going, by a
/// hand and thrown, every dot that stands in it is exactly as far out of focus and as light as every other, wherever the edge is: what one sees is the one picture of all of it at that moment. Only along the edge itself there is black, two
/// points and a half thick, and four points in all of it is there: nothing gets its light with the edge that goes over it.
#[test]
fn all_of_it_has_one_focus_wherever_the_edge_is() {
    let _look = worn();
    for (slim, wave, blurs) in FORMS.into_iter().flat_map(|(s, w)| [(s, w, false), (s, w, true)]) {
        let mut p = Phone::new();
        (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave, p.e.see.blurs) = (slim, wave, blurs);
        p.run(1.0);
        p.idles();
        let (mut seen, mut between) = (0, 0);
        let mut look = |p: &mut Phone, what: &str| {
            p.frame();
            let much = (p.e.stands() * 256.0).round() as u32;
            let (near, far) = p.p.between();
            let c = &p.e.liquid.cloth;
            if much == 0 || !c.on() {
                return;
            }
            between += usize::from(far.is_some());
            // the one picture
            let foot = ((p.e.full() * 2.0) as usize).min(1600);
            let one = |i: usize| {
                let ch = |c: Color, k: u32| (c >> k & 255) as f32;
                let (a, (b, k)) = (near.px[i], far.map_or((near.px[i], 0), |(cv, k)| (cv.px.get(i).copied().unwrap_or(near.px[i]), k)));
                [16, 8, 0].map(|s| (ch(a, s) + (ch(b, s) - ch(a, s)) * k as f32 / 256.0) * much as f32 / 256.0)
            };
            let (line, sides) = ({ let mut l = Vec::new(); c.line(&mut l); l }, c.sides());
            // (beside the camera what goes on stands again as it goes up)
            for y in (90..foot).step_by(3) {
                for x in (0..720).step_by(3) {
                    let (deep, lean) = line[x];
                    let within = ((deep * 2.0 - y as f32) * lean).min(sides.as_ref().map_or(f32::MAX, |s| s((x as f32 + 0.5) / 2.0)));
                    let is = p.out[y * 720 + x];
                    if within > 10.0 {
                        let (one, is) = (one(y * 720 + x), [16, 8, 0].map(|s| (is >> s & 255) as f32));
                        assert!(one.iter().zip(&is).all(|(a, b)| (a - b).abs() < 5.0), "slim {slim}, wave {wave}, {what}: at {x}, {y}, {within} within the edge, it is {is:?} and all of it {one:?}");
                        seen += usize::from(one[0] > 40.0);
                    } else if (0.0..3.5).contains(&within) {
                        assert!(is & 255 < 10, "slim {slim}, wave {wave}, {what}: at {x}, {y} the edge is black");
                    }
                }
            }
        };
        // (her ring is no part of it: it is as it is; and here it is not there at all)
        p.e.panel.ring = fp::ring::Ring::new(1);
        for (hand, thrown) in [(5.0f32, 40), (24.0, 6)] {
            p.event(TOUCH_DOWN, 210.0, 6.0, 1);
            for i in 1..=(if hand < 10.0 { 60 } else { 9 }) {
                p.event(TOUCH_MOVE, 210.0, 6.0 + hand * i as f32, 0);
                look(&mut p, &format!("{hand} a picture, down {i}"));
            }
            p.event(TOUCH_UP, 210.0, 6.0 + hand * if hand < 10.0 { 60.0 } else { 9.0 }, 0);
            (0..80).for_each(|i| look(&mut p, &format!("{hand} a picture, let go {i}")));
            assert!(p.e.open && p.e.stands() == 1.0);
            p.event(TOUCH_DOWN, 180.0, 420.0, 0);
            for i in 1..=thrown {
                p.event(TOUCH_MOVE, 180.0, 420.0 - 260.0 * i as f32 / thrown as f32, 0);
                look(&mut p, &format!("up in {thrown}, {i}"));
            }
            p.event(TOUCH_UP, 180.0, 160.0, 0);
            (0..90).for_each(|i| look(&mut p, &format!("up in {thrown}, let go {i}")));
            if p.e.open {
                p.e.close();
                (0..90).for_each(|i| look(&mut p, &format!("up {i}")));
            }
            p.idles();
        }
        assert!(seen > 20_000 && if blurs { between > 40 } else { between == 0 }, "{seen} dots in {between} pictures");
    }
}

/// **Black over black is black over black** (28 December 2026, the owner: "just leaving it black over black is better, without any edge or something like that, because now it gets a weird grey colour and too much contrast. Maybe slightly off
/// from the black, just very slightly"). Whatever black comes out of the glass's edges, a page that is black is #060606 all over with it, never at once, and black again when it has gone; nothing runs along the edge; a white one stays
/// white, but for the shade there is behind some; and what is small, a word at the camera or her drop at the foot, changes nothing of the page. One rule for all of it (runtime/open/toplayer.rs `lighten`), here over the page as the phone puts
/// it together.
#[test]
fn black_over_black_is_hardly_seen() {
    let _look = worn();
    let steps = [("The tides", Step::Done), ("The curve", Step::Now)];
    let pull = |slim: bool, wave: bool| move |p: &mut Phone| {
        (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave) = (slim, wave);
        p.event(TOUCH_DOWN, 184.0, 6.0, 1);
        (1..=6).for_each(|i| p.event(TOUCH_MOVE, 184.0, 6.0 + 18.0 * i as f32, 0));
        p.event(TOUCH_UP, 184.0, 114.0, 0);
    };
    type Does = Box<dyn Fn(&mut Phone)>;
    // what comes, how it goes, and a place beside it on the glass (device pixels)
    let all: Vec<(&str, Does, Does, (usize, usize))> = vec![
        ("the hill", Box::new(pull(false, false)), Box::new(|p| p.e.close()), (360, 1200)),
        ("the slim one", Box::new(pull(true, false)), Box::new(|p| p.e.close()), (20, 400)),
        ("the wave", Box::new(pull(false, true)), Box::new(|p| p.e.close()), (360, 1200)),
        ("a message", Box::new(|p| p.say("m", Say::note("Mara", "The rolls are ready").sign("face:Mara"))), Box::new(|p| p.news("say m")), (360, 400)),
        ("a question", Box::new(|p| p.say("q", Say::ask("Send it?", "To Mara", "Not now", "Send").sign("none"))), Box::new(|p| p.news("say q")), (360, 700)),
        ("the volume at the side", Box::new(|p| p.news("volume 8 15 key")), Box::new(|_| {}), (300, 416)),
        ("the volume in its card", Box::new(|p| { p.e.loud_card = true; p.news("volume 8 15 key") }), Box::new(|_| {}), (360, 400)),
        ("the island", Box::new(move |p| p.tap(130.0, 20.0)), Box::new(|p| p.tap(100.0, 600.0)), (360, 900)),
        ("at the thumb", Box::new(|p| p.news("thumb")), Box::new(|p| p.news("thumb")), (360, 900)),
    ];
    for (what, comes, goes, beside) in &all {
        for white in [false, true] {
            let page = vec![if white { 0xffff_ffff } else { 0xff00_0000 }; 720 * 1600];
            let mut p = Phone::new();
            p.news("front /apps/maps");
            if *what == "the island" {
                p.say("work", Say::note("Tide Table", "Violet makes it").sign("made").share(40, "Building").opens("/apps/agent").steps(&steps));
            }
            p.run(3.0);
            p.idles();
            p.e.liquid.night = !white;
            p.on_glass(&page);
            let at = |p: &Phone, (x, y): (usize, usize)| p.whole.as_ref().unwrap().screen[y * 720 + x] & 255;
            // (a word at the camera changes nothing, nor does nothing)
            assert_eq!((at(&p, *beside), at(&p, (4, 1590))), if white { (255, 255) } else { (0, 0) }, "{what}: at rest");
            comes(&mut p);
            let (mut was, mut most, mut least) = (at(&p, *beside), 0, 255);
            for n in 0..260 {
                if n == 100 {
                    goes(&mut p);
                }
                p.frame();
                p.e.liquid.night = !white;
                let now = at(&p, *beside);
                (most, least) = (most.max(now), least.min(now));
                assert!(p.whole.as_mut().unwrap().left_over().is_empty(), "{what}, picture {n}");
                if !white {
                    assert!(now.abs_diff(was) <= 2 && now <= 6, "{what}, picture {n}: from {was} to {now} at once");
                    // (all of the page alike)
                    assert!(now.abs_diff(at(&p, (4, 1590))) <= 1, "{what}, picture {n}: {now} beside it and {} at the glass's foot", at(&p, (4, 1590)));
                }
                was = now;
            }
            if white {
                assert!(least >= 204, "{what}: a white page is {least}");
            } else {
                assert_eq!(most, 6, "{what}: how light a black page is beside it");
            }
            assert!(p.whole.as_ref().unwrap().screen[100 * 720..] == page[100 * 720..], "{what}: and then the page is as it was, to the pixel");
        }
    }
    // a word, and her drop at the foot: nothing of the page is another
    let page = vec![0xff00_0000; 720 * 1600];
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.news("foot 1");
    p.e.at_thumb = true;
    p.on_glass(&page);
    p.say("agent", Say::word("Listening", With::Voice).opens("/apps/agent"));
    for n in 0..90 {
        p.e.liquid.night = true;
        p.frame();
        assert!(p.whole.as_ref().unwrap().screen[200 * 720..1300 * 720].iter().all(|c| c & 0xff_ffff == 0), "picture {n}: {}, {} deep", p.said, p.e.liquid.h.value);
    }
}

/// It goes with the finger from the first moment on, frame by frame, and thrown up it goes the same way back: only up, her ring once.
#[test]
fn it_goes_with_the_finger() {
    let _look = worn();
    let mut p = Phone::new();
    p.event(TOUCH_DOWN, 180.0, 6.0, 1);
    let mut was = 0;
    for i in 1..=44 {
        p.frame();
        let y = 6.0 + i as f32 * 5.6;
        p.event(TOUCH_MOVE, 180.0, y, 0);
        p.frame();
        let black = (0..1600).take_while(|row| p.out[row * 720 + 360] >> 24 == 255).count() / 2;
        assert!(black >= was && black + 8 > was, "it never goes back");
        assert!(i < 8 || (black as f32 - y).abs() < 30.0, "the black is where the finger is: {black} under {y}");
        was = black;
    }
    p.event(TOUCH_UP, 180.0, 252.0, 0);
    p.run(1.5);
    assert!(p.e.open && p.e.stands() == 1.0, "all of it is there");
    p.drag((190.0, 550.0), (190.0, 150.0), 0.10, false);
    p.lift(190.0, 150.0);
    let (mut tip, mut ring) = (p.e.liquid.cloth.tip, 1.0f32);
    for _ in 0..60 {
        p.frame();
        let c = &p.e.liquid.cloth;
        let (.., size, seen) = c.ring();
        assert!(c.tip <= tip && seen <= ring && (size == cloth::RING || !c.on()), "{} after {tip}, her ring {size} {seen} after {ring}", c.tip);
        (tip, ring) = (c.tip, seen);
    }
    assert!(p.e.resting());
}

/// **The phone is switched off by a pull and by nothing else** (28 December 2026, the owner: "on the right side I want to add a power off sign. Exactly like apple"). The sign is held; the black goes over all of the glass and one slider stands in
/// it. A tap on the sign, a slider that is let go of short of its end, one that something else took the finger from, and the key that makes it a restart do nothing; half a minute later, or by the cross, the phone is there again. (These lines go
/// into a list here. Nothing in this test can switch anything off.)
#[test]
fn the_phone_goes_off_by_a_pull_and_by_nothing_else() {
    let _look = worn();
    let sign = |slim: bool| panel::plan(slim).corner(1);
    let begin = |slim: bool, wave: bool| {
        let mut p = Phone::new();
        (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave) = (slim, wave);
        p.news("front /apps/maps");
        p.on_glass(&vec![0xffff_ffff; 720 * 1600]);
        p.drag((180.0, 8.0), (180.0, 290.0), 0.3, true);
        p.lift(180.0, 290.0);
        p.run(1.4);
        p.did();
        p
    };
    let holds = |p: &mut Phone, slim: bool| {
        let (x, y) = sign(slim);
        p.event(TOUCH_DOWN, x, y, 0);
        p.run(0.8);
        p.event(TOUCH_UP, x, y, 0);
        p.run(1.6);
    };
    let says = |p: &mut Phone| { let did = p.did(); (did.contains("power off"), did.contains("power reboot")) };
    let bed = |p: &Phone, x: f32| p.out[(2.0 * 154.0) as usize * 720 + (2.0 * x) as usize] & 255;
    for (slim, wave) in FORMS {
        let mut p = begin(slim, wave);
        // both signs, as far from the two sides as what stands under them; the clock and the charge are Display's and gone
        let lit = |p: &Phone, x: std::ops::Range<usize>| { let all: Vec<(usize, usize)> = (0..88).flat_map(|y| x.clone().map(move |x| (x, y))).filter(|(x, y)| p.out[y * 720 + x] & 255 > 110).collect(); (all.iter().map(|a| a.0).min().unwrap(), all.iter().map(|a| a.0).max().unwrap(), all.iter().map(|a| a.1).min().unwrap(), all.iter().map(|a| a.1).max().unwrap()) };
        let plan = panel::plan(slim);
        let (plus, power) = (lit(&p, 2 * plan.x as usize - 20..300), lit(&p, 420..2 * (plan.x + plan.w) as usize + 20));
        assert!(plus.0.abs_diff(2 * plan.x as usize) <= 2 && power.1.abs_diff(2 * (plan.x + plan.w) as usize - 1) <= 2, "slim {slim}: {plus:?} {power:?}");
        assert!((24..=29).contains(&(plus.1 - plus.0 + 1)) && (30..=34).contains(&(power.1 - power.0 + 1)) && (plus.2 + plus.3).abs_diff(88) <= 2, "{plus:?} {power:?}");
        // touched it only stirs
        let (x, y) = sign(slim);
        p.tap(x, y);
        p.run(1.0);
        assert!(p.e.open && p.e.power.is_none() && says(&mut p) == (false, false), "a touch does nothing");
        // held: all black, and one thing to pull
        holds(&mut p, slim);
        assert!(p.e.power.is_some() && p.e.liquid.cloth.all() && p.out.iter().all(|c| c >> 24 == 255), "slim {slim}, wave {wave}");
        assert!(bed(&p, 40.0) == 255 && bed(&p, 320.0) == 0x23 && p.whole.as_mut().unwrap().left_over().is_empty(), "{} {}", bed(&p, 40.0), bed(&p, 320.0));
        // not to its end, let go of: it goes back
        for (to, lost) in [(250.0, false), (322.0, true)] {
            p.event(TOUCH_DOWN, 62.0, 154.0, 0);
            (1..=20).for_each(|n| { p.event(TOUCH_MOVE, 62.0 + (to - 62.0) * n as f32 / 20.0, 154.0, 0); p.frame() });
            assert!(bed(&p, to.min(298.0) + 24.0) == 255, "{to}: it is under the finger, {}", bed(&p, to.min(298.0) + 24.0));
            let t_us = fp::back::touch_time(p.e.begun + std::time::Duration::from_secs_f64(p.t));
            p.e.touch(&Event { t_us, kind: TOUCH_UP, code: u16::from(lost), x: 2 * to as i32, y: 308, value: 0 }, &p.f.clone());
            p.run(1.2);
            assert!(says(&mut p) == (false, false) && bed(&p, 120.0) == 0x23, "let go of at {to}: it is where it was");
        }
        // the cross: the black goes up, and what stood in it is not seen again
        p.tap(262.0, 706.0);
        for n in 0..90 {
            p.frame();
            assert!(p.e.stands() == 0.0 && p.p.ring_at.is_none(), "picture {n}");
        }
        assert!(p.e.power.is_none() && p.e.resting() && says(&mut p) == (false, false), "slim {slim}");
        // (and pulled down again all of it is there)
        p.drag((180.0, 8.0), (180.0, 290.0), 0.3, true);
        p.lift(180.0, 290.0);
        p.run(1.4);
        assert!(p.e.stands() == 1.0 && p.p.ring_at.is_some());
    }
    // nobody wants it
    let mut p = begin(false, false);
    holds(&mut p, false);
    p.run(31.0);
    assert!(p.e.resting() && p.e.power.is_none() && says(&mut p) == (false, false));
    // pulled to its end, as what it says it is: once, and after all of it has gone
    for again in [false, true] {
        let mut p = begin(false, false);
        holds(&mut p, false);
        if again {
            p.tap(140.0, 706.0);
            p.run(0.8);
            assert_eq!(says(&mut p), (false, false), "that key starts nothing");
        }
        p.event(TOUCH_DOWN, 62.0, 154.0, 0);
        (1..=20).for_each(|n| { p.event(TOUCH_MOVE, 62.0 + 262.0 * n as f32 / 20.0, 154.0, 0); p.frame() });
        p.run(0.5);
        assert_eq!(says(&mut p), (false, false), "not under the finger yet");
        p.lift(324.0, 154.0);
        p.run(0.2);
        assert_eq!(says(&mut p), (false, false));
        p.run(1.0);
        assert_eq!(says(&mut p), (!again, again));
        assert!(p.out.iter().all(|c| *c == 0xff00_0000), "and nothing is seen any more");
        // it was refused: the phone is there still, and so is this
        p.run(9.0);
        assert!(says(&mut p) == (false, false) && bed(&p, 40.0) == 255 && bed(&p, 200.0) != 255);
    }
    // the screen goes off meanwhile: nothing is left of it
    let mut p = begin(false, false);
    holds(&mut p, false);
    p.news("screen off");
    assert!(p.e.power.is_none() && !p.e.open);
}

fn count(text: &str, what: &str) -> usize {
    text.matches(what).count()
}
/// The control center is down over a page, with this arrangement in it.
fn arranged_as(controls: &str, slim: bool, wave: bool) -> Phone {
    let mut p = Phone::new();
    (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave) = (slim, wave);
    let mut facts = p.e.facts.clone();
    facts.controls = controls.into();
    p.e.told(facts);
    p.news("front /apps/maps");
    p.on_glass(&vec![0xffff_ffff; 720 * 1600]);
    p.drag((180.0, 8.0), (180.0, 290.0), 0.3, true);
    p.lift(180.0, 290.0);
    p.run(1.6);
    p.did();
    p
}
/// The middle of a place while they are arranged.
fn place(p: &Phone, row: usize, col: usize) -> (f32, f32) {
    (p.e.plan().column(col) + 28.0, arrange::TOP + 28.0 + row as f32 * arrange::PITCH)
}

/// **The control center is put together another way** (28 December 2026, the owner: "when you click edit I want to have the option to customize this bar by adding or removing controls from it, exactly like on the iOS control center"). The plus; a minus takes one out and leaves a gap;
/// a finger carries one, one to one, and what stands where it rests gives way; one more is chosen from all there are; a touch on nothing ends it. Meanwhile nothing is switched. It is written down once, and what stands there then is what a phone shows that starts with it.
#[test]
fn it_is_put_together_another_way() {
    let _look = worn();
    let written = |p: &Phone| p.e.arrange.layout.write();
    for (slim, wave) in FORMS {
        let mut p = arranged_as("", slim, wave);
        let before = p.out.clone();
        let (x, y) = p.e.plan().corner(0);
        p.tap(x, y);
        p.run(1.4);
        assert!(p.e.arrange.on() && p.e.arrange.open() == 1.0 && !p.e.moving(), "slim {slim}: it is to be arranged, and all of it rests");
        // (its pictures out of focus are of this, and not of what stood there before: the search came back for a moment as "Add a control" was touched)
        p.idles();
        let at = 100 * 720 + 360;
        p.e.see.blurs = true;
        p.idles();
        assert!(p.p.calms == CALM.len() && p.p.calm.iter().chain([&p.p.panel]).all(|c| c.px[at] & 0xff < 12), "slim {slim}: {:?}", p.p.calm.iter().map(|c| c.px[at] & 0xff).collect::<Vec<_>>());
        p.e.see.blurs = false;
        // Bluetooth goes, and leaves a gap
        let (x, y) = place(&p, 0, 1);
        p.tap(x - 21.5, y - 21.5);
        p.run(1.0);
        assert_eq!(written(&p), "w.nd-L-S");
        // the dark pages into that: under the finger all the way, and the night light gives nothing up for good
        let (from, to) = (place(&p, 0, 3), place(&p, 0, 1));
        p.event(TOUCH_DOWN, from.0 + 6.0, from.1 - 4.0, 0);
        for n in 1..=30 {
            let at = (from.0 + (to.0 - from.0) * n as f32 / 30.0, from.1);
            p.event(TOUCH_MOVE, at.0 + 6.0, at.1 - 4.0, 0);
            p.frame();
            let has = p.e.arrange.items.iter().find(|i| i.what == 3).map(|i| [i.at[0].value, i.at[1].value]).unwrap();
            assert!((has[0] - at.0).abs() < 0.51 && (has[1] - at.1).abs() < 0.51, "{has:?} under {at:?}");
        }
        p.run(0.5);
        assert_eq!(written(&p), "wdn-L-S", "what stood on the way is where it was, but for the one that was in the last place it passed");
        p.lift(to.0 + 6.0, to.1 - 4.0);
        p.run(1.0);
        // the light over the keys: they change places
        let (from, to) = (place(&p, 1, 1), place(&p, 0, 1));
        p.drag(from, (to.0, to.1 + 6.0), 0.4, false);
        p.run(0.4);
        p.lift(to.0, to.1 + 6.0);
        p.run(1.0);
        assert_eq!(written(&p), "L-wdn-S");
        // taken by something else in the middle of it: it goes where it was last
        p.event(TOUCH_DOWN, place(&p, 2, 1).0, place(&p, 2, 1).1, 0);
        p.event(TOUCH_MOVE, 190.0, 420.0, 0);
        p.frame();
        let t_us = fp::back::touch_time(p.e.begun + std::time::Duration::from_secs_f64(p.t));
        p.e.touch(&Event { t_us, kind: TOUCH_UP, code: 1, x: 380, y: 840, value: 0 }, &p.f.clone());
        p.run(1.2);
        assert!(!p.e.arrange.holds() && !p.e.moving());
        let was = written(&p);
        // one more: all there are and are not there yet, and not one that is
        let y = p.e.liquid.cloth.ring_rests();
        p.tap(180.0, y);
        p.run(1.2);
        assert!(p.e.liquid.cloth.all() && p.e.arrange.seen.value == 1.0 && p.out.iter().all(|c| c >> 24 == 255) && p.whole.as_mut().unwrap().left_over().is_empty());
        let offers: Vec<_> = p.e.arrange.offers(&p.e.wide()).into_iter().collect();
        assert_eq!(offers.len(), controls::ALL.len() - 5);
        assert!(offers.iter().all(|o| p.e.arrange.layout.of(o.what).is_none() && o.at.1 + 56.0 < arrange::BACK.1 - arrange::BACK.2));
        // (the way back: nothing is another)
        p.tap(arrange::BACK.0, arrange::BACK.1);
        p.run(2.2);
        assert!(p.e.arrange.on() && !p.e.arrange.page && written(&p) == was && !p.e.moving(), "{} {} {} {was} {} {:?}", p.e.arrange.on(), p.e.arrange.page, written(&p), p.e.arrange.moving(), p.e.liquid.cloth.moving());
        p.tap(180.0, y);
        p.run(1.2);
        let silent = offers.iter().find(|o| controls::ALL[o.what].title == "Silent").unwrap();
        p.tap(silent.at.0, silent.at.1);
        p.run(2.2);
        assert!(p.e.arrange.layout.of(silent.what).is_some() && !p.e.liquid.cloth.all() && !p.e.moving(), "slim {slim}: {}", written(&p));
        let kept = written(&p);
        let did = p.did();
        assert!(!["set ", "volume", "brightness", "wifi", "open", "appearance", "warm"].iter().any(|w| did.lines().any(|l| l.starts_with(w))), "nothing was switched, and nothing written yet: {did}");
        // a touch on nothing: that is it
        p.tap(330.0, 700.0);
        p.run(1.6);
        assert!(p.e.open && !p.e.arrange.is() && !p.e.moving());
        assert_eq!(count(&p.did(), &format!("set fp.controls {kept}")), 1);
        let mut q = arranged_as(&kept, slim, wave);
        let ring = q.e.liquid.cloth.ring();
        let not_ring = |i: usize| ((i % 720) as f32 / 2.0 - ring.0).hypot((i / 720) as f32 / 2.0 - ring.1) > 28.0;
        let off = p.out.iter().zip(&q.out).enumerate().filter(|(i, (a, b))| a != b && not_ring(*i)).count();
        assert_eq!(off, 0, "slim {slim}, wave {wave}: {kept} is what a phone shows that starts with it");
        assert!(before != p.out);
        // it does what it is there for
        let at = q.e.plan().middle(&q.e.arrange.layout.of(silent.what).unwrap());
        q.tap(at[0], at[1]);
        q.run(0.6);
        assert!(q.e.volume.level() == 0.0 && q.did().contains("volume 0") && q.e.open);
        q.tap(at[0], at[1]);
        q.run(0.6);
        assert!(q.e.volume.level() > 0.3, "and as loud as it was: {}", q.e.volume.level());
    }
}

/// **A key is one place wide, or two with its name in it**, by the handle at its lower right, and that snaps as a tile's side does on Home: held at each size it gives a little, it has to be pulled out, goes with the finger, and falls into the other one, which is felt; what
/// stands there gives way in that moment, and is where it was when the finger goes back. At the end of a row it grows to the left, and its right end stands still. A touch is the other size.
#[test]
fn a_key_is_as_wide_as_one_or_two() {
    let _look = worn();
    let written = |p: &Phone| p.e.arrange.layout.write();
    let one = |p: &Phone, what: usize| { let i = p.e.arrange.items.iter().find(|i| i.what == what).unwrap(); let (a, b) = p.e.arrange.round_ends(&p.e.plan(), i, i.at.map(|m| m.value)); (a, b) };
    for (slim, wave) in FORMS {
        let mut p = arranged_as("", slim, wave);
        let (x, y) = p.e.plan().corner(0);
        p.tap(x, y);
        p.run(1.4);
        let pitch = p.e.plan().pitch();
        let handle = |p: &Phone, col: usize| (place(p, 0, col).0 + 24.5, place(p, 0, col).1 + 24.5);
        let (hx, hy) = handle(&p, 0);
        p.did();
        p.event(TOUCH_DOWN, hx, hy, 0);
        let mut wide = |p: &mut Phone, by: f32| { p.event(TOUCH_MOVE, hx + by, hy, 0); p.run(0.4); let (a, b) = one(p, 0); assert!((a - place(p, 0, 0).0).abs() < 0.01, "its left end stands"); b - a };
        // held: it gives, and no more
        let gives = wide(&mut p, 18.0);
        assert!((1.0..4.0).contains(&gives) && written(&p) == "wbnd-L-S", "slim {slim}: {gives}");
        // pulled out: it is under the finger, and it is no other size yet
        let by = wide(&mut p, 34.0);
        assert!((by - 34.0).abs() < 0.6 && written(&p) == "wbnd-L-S" && count(&p.did(), "haptic tick") == 1, "it comes loose, which is felt: {by}");
        // near the other size it falls into that, felt once, and the next one gives way
        let by = wide(&mut p, pitch - 20.0);
        assert!((by - pitch).abs() < 4.0 && written(&p) == "w+nd-L-S-.b" && count(&p.did(), "haptic tick") == 1, "{by} of {pitch}: {}", written(&p));
        let by = wide(&mut p, pitch + 200.0);
        assert!(by > pitch && by < pitch + 10.0, "there is nothing beyond it: {by}");
        // and back: all of it stands as it stood
        let by = wide(&mut p, 3.0);
        assert!(by < 4.0 && written(&p) == "wbnd-L-S", "{by}: {}", written(&p));
        wide(&mut p, pitch);
        p.lift(hx + pitch, hy);
        p.run(1.0);
        assert!(written(&p) == "w+nd-L-S-.b" && !p.e.moving() && (one(&p, 0).1 - one(&p, 0).0 - pitch).abs() < 0.01);
        // at the row's end it grows to the left
        let (ex, ey) = (place(&p, 0, 3).0 - 24.5, handle(&p, 3).1);
        let end = one(&p, 3).1;
        p.event(TOUCH_DOWN, ex, ey, 0);
        for n in 1..=24 {
            p.event(TOUCH_MOVE, ex - pitch * n as f32 / 24.0, ey, 0);
            p.frame();
            assert!((one(&p, 3).1 - end).abs() < 0.01, "picture {n}: its right end stands");
        }
        p.lift(ex - pitch, ey);
        for n in 0..60 {
            p.frame();
            assert!((one(&p, 3).1 - end).abs() < 0.01, "picture {n} after that");
        }
        assert_eq!(written(&p), "w+d+-L-S-.bn");
        // touched: the other size, and that one again
        let at = (one(&p, 0).1 + 24.5, hy);
        p.tap(at.0, at.1);
        p.run(1.0);
        assert_eq!(written(&p), "w.d+-L-S-.bn");
        p.tap(hx, hy);
        p.run(1.0);
        let kept = written(&p);
        assert_eq!(kept, "w+d+-L-S-.bn");
        p.tap(330.0, 760.0);
        p.run(1.6);
        assert_eq!(count(&p.did(), &format!("set fp.controls {kept}")), 1);
        let q = arranged_as(&kept, slim, wave);
        let ring = q.e.liquid.cloth.ring();
        let not_ring = |i: usize| ((i % 720) as f32 / 2.0 - ring.0).hypot((i / 720) as f32 / 2.0 - ring.1) > 28.0;
        assert_eq!(p.out.iter().zip(&q.out).enumerate().filter(|(i, (a, b))| a != b && not_ring(*i)).count(), 0, "slim {slim}, wave {wave}");
        // both its places are it
        let plan = q.e.plan();
        let [_, y] = plan.middle(&q.e.arrange.layout.of(0).unwrap());
        assert!((plan.x + 4.0..plan.x + pitch + 52.0).contains(&100.0) && [4.0, 60.0, pitch + 50.0].iter().all(|x| panel::hit(&q.e, plan.x + x, y) == Some(draw::Hit::Switch(0))));
    }
}

/// **The handle answers the grip** (28 December 2026, the owner: "some nice feedback feeling animation for when gripping that"; docs/design/os-store/v27.md, "The grip"). In the picture in which a finger comes it is white; a few later the key goes out after it, as one
/// body, and all of it has sunk a little; let go all of that is as it was, to the last dot, and nothing beside it was ever another.
#[test]
fn a_handle_answers_the_grip() {
    let _look = worn();
    for (slim, wave) in FORMS {
        let mut p = arranged_as("", slim, wave);
        let (x, y) = p.e.plan().corner(0);
        p.tap(x, y);
        p.run(1.6);
        let before = p.out.clone();
        // (a night light that is off: grey, so that its handle is lighter than all of it)
        let (kx, ky) = place(&p, 0, 2);
        let (hx, hy) = (kx + 24.6, ky + 24.6);
        let at = |p: &Phone, far: f32| p.out[((ky + far * std::f32::consts::FRAC_1_SQRT_2) * 2.0) as usize * 720 + ((kx + far * std::f32::consts::FRAC_1_SQRT_2) * 2.0) as usize] & 0xff;
        assert!((0x90..=0xa0).contains(&at(&p, 34.7)) && at(&p, 32.4) == 0, "at rest it is grey, and there is black before it: {:x} {:x}", at(&p, 34.7), at(&p, 32.4));
        p.event(TOUCH_DOWN, hx, hy, 0);
        p.frame();
        assert!(at(&p, 35.0) > 0xf0, "white, in the first picture: {:x}", at(&p, 35.0));
        (0..8).for_each(|_| p.frame());
        assert!(at(&p, 31.6) == 0x23 && at(&p, 38.0) > 0xf0 && at(&p, 41.0) == 0, "the key goes out, and its handle before it: {:x} {:x} {:x}", at(&p, 31.6), at(&p, 38.0), at(&p, 41.0));
        // (its other side sinks by half of a hundredth, and what is beside it stands)
        let off: Vec<usize> = p.out.iter().zip(&before).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
        assert!(off.iter().all(|i| ((i % 720) as f32 / 2.0 - kx).abs().max(((i / 720) as f32 / 2.0 - ky).abs()) < 43.0), "nothing beside it is another: slim {slim}: {:?}", off.iter().map(|i| ((i % 720) as f32 / 2.0 - kx, (i / 720) as f32 / 2.0 - ky)).filter(|(x, y)| x.abs().max(y.abs()) >= 43.0).take(6).collect::<Vec<_>>());
        // (a touch as short as this would be the other size: it is taken away)
        let t_us = fp::back::touch_time(p.e.begun + std::time::Duration::from_secs_f64(p.t));
        p.e.touch(&Event { t_us, kind: TOUCH_UP, code: 1, x: (hx * 2.0) as i32, y: (hy * 2.0) as i32, value: 0 }, &p.f.clone());
        let mut n = 0;
        while p.e.moving() && n < 90 {
            p.frame();
            n += 1;
        }
        assert!(n < 50, "{n} pictures until all of it rests");
        p.run(0.1);
        assert_eq!(p.out.iter().zip(&before).filter(|(a, b)| a != b).count(), 0, "slim {slim}, wave {wave}");
    }
}

/// **What is drawn in parts is what all of it would be**, in every picture while a handle is pulled, held and let go of, and while "Add a control" is touched: only what moves is drawn then. (A key that had given way stood a pixel too high for as long as the finger still had the
/// handle, and went into its place when that let go: 28 December 2026.)
#[test]
fn what_is_drawn_in_parts_is_what_all_of_it_would_be() {
    let _look = worn();
    for (slim, wave) in FORMS {
        let mut p = arranged_as("", slim, wave);
        let (x, y) = p.e.plan().corner(0);
        p.tap(x, y);
        p.run(1.4);
        let same = |p: &mut Phone, when: &str| {
            let was = p.p.panel.px.to_vec();
            let (e, f, t) = (&p.e, &p.f, p.t);
            p.p.all_of_panel(e, f, t);
            let off = was.iter().zip(&p.p.panel.px).filter(|(a, b)| a != b).count();
            assert_eq!(off, 0, "slim {slim}, wave {wave}, {when}");
        };
        same(&mut p, "at rest");
        let (pitch, (hx, hy)) = (p.e.plan().pitch(), (place(&p, 0, 0).0 + 24.5, place(&p, 0, 0).1 + 24.5));
        p.event(TOUCH_DOWN, hx, hy, 0);
        for n in 0..70 {
            if n < 20 { p.event(TOUCH_MOVE, hx + pitch * (n + 1) as f32 / 20.0, hy, 0) }
            p.frame();
            if n % 4 == 1 || n > 40 { same(&mut p, &format!("pulled, picture {n}")) }
        }
        p.lift(hx + pitch, hy);
        for n in 0..60 {
            p.frame();
            if n % 5 == 0 { same(&mut p, &format!("let go of, picture {n}")) }
        }
        let y = p.e.liquid.cloth.ring_rests();
        p.event(TOUCH_DOWN, 180.0, y, 0);
        for n in 0..12 {
            p.frame();
            same(&mut p, &format!("a word is touched, picture {n}"));
        }
    }
}

/// **The corner a finger has is the one that moves**, in every column, and it goes the way the finger goes (the handle is at the lower right; of a key that ends at the row's end at the lower left, as on Home). Carried to there or from there the handle changes sides, and
/// only once its key lies: never both at once, and none is seen to jump.
#[test]
fn finger_and_corner_go_the_same_way_in_every_column() {
    let _look = worn();
    let item = |p: &Phone, what: usize| *p.e.arrange.items.iter().find(|i| i.what == what).unwrap();
    let ends = |p: &Phone, what: usize| { let i = item(p, what); p.e.arrange.round_ends(&p.e.plan(), &i, i.at.map(|m| m.value)) };
    for (slim, wave) in FORMS {
        for (controls, col, wide) in [("w-L", 0, false), (".w-L", 1, false), ("..w-L", 2, false), ("...w-L", 3, false), ("w+-L", 0, true), (".w+-L", 1, true), ("..w+-L", 2, true)] {
            let mut p = arranged_as(controls, slim, wave);
            let (x, y) = p.e.plan().corner(0);
            p.tap(x, y);
            p.run(1.4);
            let pitch = p.e.plan().pitch();
            let left = col + 1 + usize::from(wide) == controls::COLS;
            let (hx, hy) = p.e.arrange.handle(&p.e.plan(), &item(&p, 0), [place(&p, 0, col).0, place(&p, 0, col).1]);
            assert!(item(&p, 0).side == if left { -1.0 } else { 1.0 } && p.e.arrange.hit(&p.e.plan(), hx, hy) == arrange::On::Handle(0), "{controls}");
            // outwards where it is small, inwards where it is wide
            let way = if left == wide { 1.0 } else { -1.0 };
            let (a, b) = ends(&p, 0);
            p.event(TOUCH_DOWN, hx, hy, 0);
            for by in 1..=(pitch as i32) {
                p.event(TOUCH_MOVE, hx + way * by as f32, hy, 0);
                p.frame();
                let (now, stands) = if left { (ends(&p, 0).0 - a, ends(&p, 0).1 - b) } else { (ends(&p, 0).1 - b, ends(&p, 0).0 - a) };
                assert!(now * way > -0.01 && stands.abs() < 0.01, "slim {slim}, {controls}, {by}: the corner went {now}, the other end {stands}");
                if by == 40 {
                    assert!((now * way - 40.0).abs() < 3.0, "slim {slim}, {controls}: {now} under a finger that went {by}");
                }
            }
            p.lift(hx + way * pitch, hy);
            p.run(1.2);
            let (l, r) = ends(&p, 0);
            assert!(((r - l) - if wide { 0.0 } else { pitch }).abs() < 0.01 && if left { (r - b).abs() < 0.01 } else { (l - a).abs() < 0.01 }, "slim {slim}, {controls}: {l} {r}");
            let ends_row = p.e.arrange.layout.of(0).unwrap().ends_row();
            assert!(item(&p, 0).side == if ends_row { -1.0 } else { 1.0 } && item(&p, 0).shows.value == 1.0 && !p.e.moving(), "{controls}: and its handle is at the corner that moves next");
        }
        // carried to the row's end, and back
        let mut p = arranged_as("w-L", slim, wave);
        let (x, y) = p.e.plan().corner(0);
        p.tap(x, y);
        p.run(1.4);
        for (from, to) in [(0, 3), (3, 1)] {
            let (from, to) = (place(&p, 0, from), place(&p, 0, to));
            let was = item(&p, 0).side;
            p.event(TOUCH_DOWN, from.0, from.1, 0);
            for n in 1..=90 {
                let k = (n as f32 / 20.0).min(1.0);
                if n < 40 { p.event(TOUCH_MOVE, from.0 + (to.0 - from.0) * k, from.1, 0) } else if n == 40 { p.event(TOUCH_UP, to.0, to.1, 0) }
                p.frame();
                let i = item(&p, 0);
                assert!(i.side == was || n >= 40 && !i.at.iter().any(fp::spring::Motion::moving), "picture {n}: it changes sides once its key lies");
                assert!(i.side == was || i.shows.value < 1.0 || n > 50, "picture {n}: and comes there softly");
            }
            p.run(0.6);
            assert!(item(&p, 0).side == -was && item(&p, 0).shows.value == 1.0 && !p.e.moving());
        }
    }
}

/// With nothing in it there is the search and her ring; with all there are in it there is room for one that lies there; and what cannot be read is what the phone comes with.
#[test]
fn nothing_in_it_and_all_of_it() {
    let _look = worn();
    let mut all = controls::Layout::read("-").unwrap();
    for what in 0..controls::ALL.len() {
        all = all.with(what).unwrap();
    }
    for (slim, wave) in FORMS {
        let mut p = arranged_as("-", slim, wave);
        assert_eq!(p.e.liquid.cloth.base(), 90.0);
        let hits: Vec<_> = (0..800).step_by(6).flat_map(|y| (0..360).step_by(6).map(move |x| (x as f32, y as f32))).filter_map(|(x, y)| panel::hit(&p.e, x, y)).filter(|h| !matches!(h, draw::Hit::Find | draw::Hit::Violet | draw::Hit::More | draw::Hit::Power)).collect();
        assert!(p.e.stands() == 1.0 && hits.is_empty(), "{} {hits:?}", p.e.stands());
        // (one is put in again)
        let (x, y) = p.e.plan().corner(0);
        p.tap(x, y);
        p.run(1.2);
        let y = p.e.liquid.cloth.ring_rests();
        p.tap(180.0, y);
        p.run(1.2);
        let offers: Vec<_> = p.e.arrange.offers(&p.e.wide()).into_iter().collect();
        assert!(offers.len() == controls::ALL.len() && offers.iter().all(|o| o.at.1 + 55.0 < arrange::BACK.1 - arrange::BACK.2), "all of them on one page: {:?}", offers.last());
        p.tap(offers[0].at.0, offers[0].at.1);
        p.run(1.6);
        assert_eq!(p.e.arrange.layout.all().len(), 1);
        // all there are
        let mut p = arranged_as(&all.write(), slim, wave);
        everything(&mut p);
        assert!(p.e.shown_tiles() >= 1 && p.e.plan().most >= 1 && p.e.liquid.cloth.first() < 760.0, "{} {}", p.e.shown_tiles(), p.e.liquid.cloth.first());
        // each is where a finger finds it, and nothing stands on anything
        let plan = p.e.plan();
        for (what, at) in p.e.arrange.layout.all() {
            let [x, y] = plan.middle(at);
            let hit = panel::hit(&p.e, x, y);
            let line = controls::ALL[*what].is_line();
            assert!(if line { matches!(hit, Some(draw::Hit::Slide(_))) } else { hit == Some(draw::Hit::Switch(*what)) }, "{what}: {hit:?}");
        }
    }
    let p = arranged_as("something else", false, false);
    assert_eq!(p.e.arrange.layout, controls::Layout::default());
}

/// Whatever the control center has in it goes on as it was when all of it goes up, or the screen goes off, in the middle of it; and what was changed by then is kept.
#[test]
fn it_may_be_left_in_the_middle_of_it() {
    let _look = worn();
    for off in [false, true] {
        for carries in [false, true] {
            let mut p = arranged_as("", false, false);
            let (x, y) = p.e.plan().corner(0);
            p.tap(x, y);
            p.run(1.0);
            let (x, y) = place(&p, 0, 0);
            p.tap(x - 21.5, y - 21.5);
            p.run(0.2);
            if carries {
                p.event(TOUCH_DOWN, place(&p, 0, 2).0, place(&p, 0, 2).1, 0);
                p.event(TOUCH_MOVE, 80.0, 90.0, 0);
                p.frame();
            } else {
                p.tap(180.0, p.e.liquid.cloth.ring_rests());
                p.run(0.2);
            }
            if off { p.news("screen off") } else { p.e.close() }
            p.frame();
            let did = p.did();
            assert!(!p.e.open && count(&did, "set fp.controls ") == 1, "off {off}, carries {carries}: {} {did}", p.e.open);
            if off { p.news("screen on") }
            p.run(1.6);
            assert!(p.e.resting() && !p.e.busy(), "off {off}, carries {carries}");
            p.drag((180.0, 8.0), (180.0, 290.0), 0.3, true);
            p.lift(180.0, 290.0);
            p.run(1.6);
            assert!(p.e.open && !p.e.arrange.is() && p.e.arrange.layout.of(0).is_none() && p.e.arrange.seen.value == 0.0 && !p.e.moving());
        }
    }
}

/// **The search goes to Home's as one field** (28 December 2026, the owner: "selecting the search bar: that transition is not smooth yet and has some glitches and rigid transitions"). It is there in every picture, sharp, from where it stood to
/// where Home has its own, and only gets wider; what stood round it only leaves; Home is asked once, and not before the page behind is quite clear (what makes that soft is an old picture of it: the keyboard was seen twice). The black waits for
/// Home, however long an application takes to go, and is not at the field before that has arrived. If Home never answers it goes up all the same; and whoever wants no movement has it at once.
#[test]
fn the_search_goes_to_homes_as_one_field() {
    let _look = worn();
    let page = vec![0xffff_ffffu32; 720 * 1600];
    // the field's row, between its words and its end: from where to where it is, on the black
    let box_of = |p: &Phone| {
        let row = &p.out[136 * 720..137 * 720];
        let is = |c: &Color| (0x12..0x2c).contains(&(c & 255)) && c >> 24 == 255;
        (row.iter().position(is), row.iter().rposition(is))
    };
    // (its first letters, wherever they are by then)
    let words = |p: &Phone| (116..140).flat_map(|y| (108..230).map(move |x| (x, y))).filter(|(x, y)| p.out[y * 720 + x] & 255 > 0x60).count();
    for (slim, wave) in FORMS {
        for (what, answers) in [("Home is in front", Some(2)), ("an application goes first", Some(34)), ("nobody answers", None)] {
            let when = format!("slim {slim}, wave {wave}, {what}");
            let mut p = Phone::new();
            (p.e.liquid.cloth.slim, p.e.liquid.cloth.wave) = (slim, wave);
            p.news(if what == "Home is in front" { "front /apps/home" } else { "front /apps/maps" });
            p.news("foot 1");
            p.on_glass(&page);
            p.drag((180.0, 8.0), (180.0, 290.0), 0.3, true);
            p.lift(180.0, 290.0);
            p.run(1.4);
            p.did();
            let begins = box_of(&p);
            assert_eq!(begins, if slim { (Some(94), Some(625)) } else { (Some(52), Some(667)) }, "{when}: where it stands");
            p.tap(200.0, FIND);
            let (mut asked, mut up, mut was, mut rest, mut tip) = (None, None, begins, 1.0f32, p.e.liquid.cloth.tip);
            for n in 0..150 {
                if let Some(a) = asked.and_then(|a: usize| answers.map(|w| a + w)).filter(|a| *a == n) {
                    up = Some(a);
                    p.news("foot 0");
                }
                p.frame();
                assert!(p.whole.as_mut().unwrap().left_over().is_empty(), "{when}, picture {n}");
                let fog = p.said.split(' ').nth(11).unwrap() != "0";
                if p.did().contains("home search") {
                    assert!(asked.is_none() && !fog && n <= 9, "{when}: Home is asked once, at picture {n}, and nothing of the page is soft");
                    asked = Some(n);
                }
                assert!(asked.is_none() || !fog, "{when}, picture {n}: the page is clear, and stays that");
                let c = &p.e.liquid.cloth;
                assert!(c.tip <= tip + 0.6 || !c.on(), "{when}, picture {n}: the black only goes up: {} after {tip}", c.tip);
                tip = c.tip;
                assert!(p.e.stands() <= rest + 1e-3, "{when}, picture {n}: what stood round it only leaves");
                rest = p.e.stands();
                // as long as there is black over all of it: one field, which only gets wider, by a little in each picture
                if c.on() && [14.0, 346.0].iter().all(|x| c.at(*x) > 100.0) && (!slim || c.tip > 190.0) {
                    let is = box_of(&p);
                    let ((a, b), (c, d)) = ((is.0.expect("a field"), is.1.expect("a field")), (was.0.unwrap(), was.1.unwrap()));
                    assert!(a <= c && b >= d && c - a <= 7 && b - d <= 7, "{when}, picture {n}: {is:?} after {was:?}");
                    was = is;
                }
                assert!(!c.on() || c.at(56.0).min(c.at(100.0)) < 74.0 || words(&p) > 180, "{when}, picture {n}: its words are there: {}", words(&p));
                // it has arrived before the edge is at it, or Home's would not lie under it
                if up.is_some() && !slim && c.on() && c.at(30.0).min(c.at(330.0)) < 97.0 && c.at(180.0) > 97.0 {
                    let far = p.e.finds.way();
                    assert!(14.0 * (1.0 - far) < 0.5, "{when}, picture {n}: the edge is at it, and it has {} points to go", 14.0 * (1.0 - far));
                }
                if answers.is_some_and(|w| w > 20) && asked.is_some_and(|a| n > a + 20) && up.is_none() {
                    assert!(c.on() && c.tip > 150.0, "{when}, picture {n}: it waits for Home, {} deep", c.tip);
                }
            }
            assert!(asked.is_some() && p.e.resting() && !p.e.finds.is(), "{when}: and then nothing is left of it");
            assert!(p.out.iter().all(|c| *c == 0), "{when}");
        }
    }
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.drag((180.0, 8.0), (180.0, 290.0), 0.3, true);
    p.lift(180.0, 290.0);
    p.run(1.4);
    p.e.still = true;
    p.did();
    p.tap(200.0, FIND);
    p.frame();
    assert!(p.did().contains("home search") && !p.e.liquid.cloth.on(), "at once");
}

/// Pulled on that way, at any moment of it, the field comes back from where it is, and so does all the rest; and then it is what it was, to the pixel. Only touched (who taps twice) it goes on.
#[test]
fn the_search_can_be_caught_on_its_way() {
    let _look = worn();
    let begin = || {
        let mut p = Phone::new();
        p.news("front /apps/home");
        p.news("foot 1");
        p.drag((180.0, 8.0), (180.0, 290.0), 0.3, true);
        p.lift(180.0, 290.0);
        p.run(2.0);
        p.did();
        p
    };
    for at in [1, 4, 8, 13, 18] {
        let mut p = begin();
        let stood = p.out.clone();
        p.tap(200.0, FIND);
        (0..at).for_each(|_| p.frame());
        p.event(TOUCH_DOWN, 180.0, 90.0, 0);
        let mut was = p.e.finds.way();
        // (down to where it stands, by as much as it is higher by now)
        let far = (p.e.liquid.cloth.first() - p.e.liquid.cloth.tip).max(0.0) + 24.0;
        for n in 1..=30 {
            p.event(TOUCH_MOVE, 180.0, 90.0 + far * n as f32 / 30.0, 0);
            p.frame();
            let is = p.e.finds.way();
            assert!((is - was).abs() < 0.16, "pulled at {at}, picture {n}: from {was} to {is}");
            was = is;
        }
        p.lift(180.0, 90.0 + far);
        p.run(2.0);
        assert!(p.e.open && !p.e.finds.is(), "pulled at {at}: {} and {}", p.e.open, p.e.finds.way());
        // (her ring turns)
        let differ: Vec<_> = (0..720 * 1600).filter(|i| !((540..670).contains(&(i / 720)) && (290..430).contains(&(i % 720))) && p.out[*i] != stood[*i]).map(|i| (i % 720, i / 720, stood[i], p.out[i])).collect();
        assert!(differ.is_empty(), "pulled at {at}: it is what it was, but for {}: {:x?} to {:?}", differ.len(), &differ[..differ.len().min(5)], differ.last());
        // a touch alone
        let mut p = begin();
        p.tap(200.0, FIND);
        (0..at).for_each(|_| p.frame());
        p.tap(200.0, FIND);
        p.run(0.3);
        assert_eq!(p.did().matches("home search").count(), 1, "tapped again at {at}");
        p.news("foot 0");
        p.run(1.0);
        assert!(!p.e.open && p.e.resting(), "tapped again at {at}: it goes on");
    }
}

/// The search over the keys is Home's own: a touch brings that, and the black goes up round it. A touch beside a line sets nothing; one on it does.
#[test]
fn the_search_leads_to_homes_and_a_line_is_set_where_it_is_touched() {
    let _look = worn();
    let open = |p: &mut Phone| {
        p.drag((180.0, 8.0), (180.0, 290.0), 0.3, true);
        p.lift(180.0, 290.0);
        p.run(1.4);
        p.did();
    };
    let mut p = Phone::new();
    open(&mut p);
    p.tap(200.0, FIND);
    p.run(0.2);
    assert!(p.did().contains("home search"));
    p.run(1.4);
    assert!(!p.e.open && p.e.resting());
    open(&mut p);
    let (light, sound) = (p.e.bright.level(), p.e.volume.level());
    for (x, y) in [(36.0, LIGHT), (322.0, LIGHT), (36.0, VOLUME), (322.0, VOLUME)] {
        p.tap(x, y);
        p.run(0.5);
    }
    assert!(p.e.open && (p.e.bright.level(), p.e.volume.level()) == (light, sound), "its sign and its figure are not the line");
    let (left, long) = panel::plan(false).line();
    p.tap(left + long * 0.5, LIGHT);
    p.tap(left + long, VOLUME);
    p.run(0.8);
    assert!((p.e.bright.level() - 0.5).abs() < 0.03 && p.e.volume.level() == 1.0, "{} {}", p.e.bright.level(), p.e.volume.level());
    // under a finger it is thick, and thin again
    let tall = |p: &Phone| (0..80).filter(|dy| p.out[((LIGHT - 20.0) * 2.0) as usize * 720 + dy * 720 + ((left + 20.0) * 2.0) as usize] & 0xff > 0x80).count();
    assert_eq!(tall(&p), 34);
    p.drag((left + 60.0, LIGHT), (left + 90.0, LIGHT), 0.6, false);
    assert!((50..=51).contains(&tall(&p)), "by half, as every line of the phone: {}", tall(&p));
    p.lift(left + 90.0, LIGHT);
    p.run(0.8);
    assert_eq!(tall(&p), 34);
}

/// What it costs to arrange the control center, picture by picture (drawn, laid; ms on this machine, the middle of nine): run with --nocapture. The arrangement and the look are those that were measured on the owner's phone (28 December 2026).
#[test]
fn what_arranging_costs() {
    let _look = worn();
    let most = 58;
    let mut all: Vec<(&str, Vec<Vec<(f64, f64, Rect)>>)> = ["it is to be arranged", "add a control opens", "add a control closes", "the arranging ends"].map(|n| (n, Vec::new())).into();
    for _ in 0..std::env::var("TOPEDGE_COSTS").ok().and_then(|n| n.parse().ok()).unwrap_or(1) {
        let mut p = arranged_as("w+d+-L-S-b+n+", false, true);
        p.idles();
        p.whole = None;
        for (n, (_, of)) in all.iter_mut().enumerate().filter(|(n, _)| n % 3 == 0 || std::env::var_os("TOPEDGE_ENDS").is_none()) {
            let (x, y) = match n { 0 => p.e.plan().corner(0), 1 => (180.0, p.e.liquid.cloth.ring_rests()), 2 => (arrange::BACK.0, arrange::BACK.1), _ => (330.0, 760.0) };
            p.tap(x, y);
            of.push((0..most).map(|_| {
                let dt = 1.0 / 60.0;
                p.t += dt;
                p.e.step(p.t, dt as f32);
                p.e.out.clear();
                let beaten = p.t - p.beat >= 0.031;
                if beaten {
                    p.beat = p.t;
                }
                let at = Instant::now();
                let Some((r, _)) = p.p.frame(&mut p.e, &p.f, p.t, beaten) else { return (at.elapsed().as_secs_f64() * 1e3, 0.0, Rect::new(0, 0, 0, 0)) };
                let drawn = at.elapsed().as_secs_f64() * 1e3;
                let at = Instant::now();
                p.p.paint(&p.e, &mut p.out, r);
                (drawn, at.elapsed().as_secs_f64() * 1e3, r)
            }).collect());
            p.run(1.0);
            p.idles();
        }
    }
    for (name, runs) in all.iter().filter(|a| !a.1.is_empty()) {
        let middle = |i: usize, of: &dyn Fn(&(f64, f64, Rect)) -> f64| { let mut v: Vec<f64> = runs.iter().map(|r| of(&r[i])).collect(); v.sort_by(f64::total_cmp); v[v.len() / 2] };
        let each: Vec<(f64, f64, Rect)> = (0..most).map(|i| (middle(i, &|r| r.0), middle(i, &|r| r.1), runs[0][i].2)).collect();
        let shown: Vec<_> = each.iter().filter(|r| r.2.y1 > r.2.y0).collect();
        let sum = |of: &dyn Fn(&(f64, f64, Rect)) -> f64| shown.iter().map(|r| of(r)).sum::<f64>() / shown.len() as f64;
        println!("{name}: {} pictures, {:.2} drawn and {:.2} laid, {:.2} together, {:.2} at the most", shown.len(), sum(&|r| r.0), sum(&|r| r.1), sum(&|r| r.0 + r.1), shown.iter().map(|r| r.0 + r.1).fold(0.0, f64::max));
        if std::env::var_os("TOPEDGE_COSTS").is_some() {
            for (i, (d, l, r)) in each.iter().enumerate().filter(|(_, r)| r.2.y1 > r.2.y0).step_by(std::env::var("TOPEDGE_STEP").ok().and_then(|n| n.parse().ok()).unwrap_or(3)) {
                println!("    {i:2}: {d:.2} {l:.2}  rows {} to {}, {} wide", r.y0, r.y1, r.width());
            }
        }
    }
}
