mod audio;
mod library;
use audio::{Capture, Player, Update};
use library::{day, peaks, stamp, Clip, Library, RATE};
use std::{
    fs,
    sync::{atomic::Ordering, mpsc::RecvTimeoutError, Arc},
    time::Duration,
};
use violet::{
    device,
    faceplate::{self as fp, Typography},
    keyboard::{Key, Keyboard, TOP},
    Canvas, Fonts, Screen,
};
#[derive(Copy, Clone, PartialEq)]
enum Page {
    Library,
    Deleted,
    Live,
    Detail,
}
#[derive(Copy, Clone, PartialEq)]
enum Sheet {
    None,
    More,
    Options,
    Rename,
    Trim,
    Erase,
}
const CLIP_HEIGHT: f32 = 68.;
const CLIP_STEP: f32 = CLIP_HEIGHT + fp::tokens::layout::SEAM;

struct Recorder {
    book: Library,
    page: Page,
    sheet: Sheet,
    index: usize,
    capture: Option<Capture>,
    finishing: bool,
    paused: bool,
    samples: usize,
    levels: Vec<f32>,
    pcm: Arc<Vec<i16>>,
    player: Option<Player>,
    position: usize,
    trim: Option<(usize, usize)>,
    name: String,
    keyboard: Keyboard,
    message: String,
    scroll: usize,
    active: bool,
    swipe: fp::swipe::SwipeRow,
    undo: Option<usize>,
}
fn button(
    cv: &mut Canvas,
    f: &Typography,
    rect: (f32, f32, f32, f32),
    icon: &str,
    label: &str,
    fill: u32,
) {
    let (x, y, w, h) = rect;
    fp::plate(cv, fp::bounds(x, y, w, h), fill);
    let color = if fill == fp::g().strong {
        fp::g().on_strong
    } else if fill == fp::g().fault {
        fp::g().on_fault
    } else {
        fp::g().ink_1
    };
    let size = if h <= 40. {
        16.
    } else if h < 80. {
        20.
    } else {
        32.
    };
    let style = if h >= 80. { fp::t().title } else { fp::t().label };
    let iw = if icon.is_empty() {
        0.
    } else {
        size + if label.is_empty() { 0. } else { 8. }
    };
    let left = x + (w - iw - f.width(style, label)) / 2.;
    if !icon.is_empty() {
        fp::icon(cv, icon, left, y + (h - size) / 2., size, color)
    }
    let top = y + (h - style.line) / 2.;
    f.label(cv, style, label, left + iw, top, color);
}
fn wave(cv: &mut Canvas, f: &Typography, levels: &[f32], time: f32, y: f32, h: f32) {
    let base = h - 26.;
    let mid = y + base / 2.;
    let first = ((time - 3.) * 20.).max(0.) as usize;
    let last = (((time + 3.) * 20.).ceil() as usize + 1).min(levels.len());
    for i in first..last {
        let x = (180. + (i as f32 / 20. - time) * 60.).round();
        let bh = (levels[i] * (base / 2. - 12.)).max(1.);
        cv.round_rect(
            fp::bounds(x - 1., mid - bh, 2., bh * 2.),
            2.,
            if x <= 180. { fp::g().ink_1 } else { fp::g().level },
        );
    }
    cv.fill(fp::bounds(0., y + base, 360., 1.), fp::g().level_soft);
    let first = ((time - 3.) * 2.).floor().max(0.) as usize;
    for i in first..=((time + 3.) * 2.).ceil() as usize {
        let sec = i as f32 / 2.;
        let x = (180. + (sec - time) * 60.).round();
        cv.fill(
            fp::bounds(x, y + base, 1., if i % 2 == 0 { 20. } else { 5. }),
            fp::g().level,
        );
        if i % 2 == 0 {
            f.label(cv, fp::t().fine, &stamp(sec), x + 4., y + h - 17., fp::g().ink_2)
        }
    }
    cv.fill(fp::bounds(179., y, 2., base), fp::g().accent);
    cv.circle(360., 2. * (y + base), 8., fp::g().accent);
}
impl Recorder {
    fn list(&self) -> Vec<usize> {
        self.book
            .clips
            .iter()
            .enumerate()
            .filter(|(_, r)| r.deleted == (self.page == Page::Deleted))
            .map(|(i, _)| i)
            .collect()
    }
    fn delete_clip(&mut self, index: usize) {
        self.book.clips[index].deleted = true;
        self.undo = Some(index);
        self.save();
    }
    fn save(&mut self) {
        if self.book.save().is_err() {
            self.message = "Couldn’t save the library".into()
        }
    }
    fn open(&mut self, i: usize) {
        match self.book.clips[i].read() {
            Ok(pcm) => {
                self.levels = peaks(&pcm);
                self.pcm = Arc::new(pcm);
                self.index = i;
                self.position = 0;
                self.trim = None;
                self.page = Page::Detail;
            }
            Err(_) => self.message = "Couldn’t read this recording".into(),
        }
    }
    fn play(&mut self) {
        if self.player.take().is_some() {
            return;
        }
        let (a, b) = self.trim.unwrap_or((0, self.pcm.len()));
        if self.position + RATE / 20 >= b {
            self.position = a
        }
        self.player = Some(Player::start(
            &self.book.clips[self.index],
            self.pcm.clone(),
            self.position.clamp(a, b),
            b,
        ));
    }
    fn seek(&mut self, pos: usize) {
        let playing = self.player.take().is_some();
        let (a, b) = self.trim.unwrap_or((0, self.pcm.len()));
        self.position = pos.clamp(a, b);
        if playing {
            self.play()
        }
    }
    fn rec(&mut self) {
        let mut id = self.book.next;
        while fs::metadata(library::path(id)).is_ok() {
            id += 1
        }
        self.book.next = id;
        self.samples = 0;
        self.levels.clear();
        self.paused = false;
        self.finishing = false;
        self.page = Page::Live;
        self.capture = Some(Capture::start(id))
    }
    fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Some(capture) = &self.capture {
            while let Ok(u) = capture.updates.try_recv() {
                changed = true;
                match u {
                    Update::Samples(n, p) => {
                        self.samples = n;
                        self.levels.push(p)
                    }
                    Update::Stopped(result, written) => {
                        self.capture = None;
                        self.page = Page::Library;
                        let id = self.book.next;
                        match result {
                            Ok(n) if n >= RATE * 3 / 10 => {
                                self.book
                                    .clips
                                    .insert(0, Clip::new(id, n, violet::time::now_utc()));
                                self.book.next = id + 1;
                                self.save()
                            }
                            Ok(_) => {
                                let _ = fs::remove_file(library::path(id));
                                self.message = "The recording was too short".into()
                            }
                            Err(_) if written.is_some_and(|n| n > 0) => {
                                self.book.clips.insert(
                                    0,
                                    Clip::new(id, written.unwrap(), violet::time::now_utc()),
                                );
                                self.book.next = id + 1;
                                self.save();
                                self.message =
                                    "Recording interrupted. The captured audio is in the library."
                                        .into()
                            }
                            Err(_) => {
                                if written == Some(0) {
                                    let _ = fs::remove_file(library::path(id));
                                }
                                self.message =
                                    "Recording stopped. Check microphone access and storage.".into()
                            }
                        }
                        break;
                    }
                }
            }
        }
        if let Some(p) = &self.player {
            let pos = p.pos.load(Ordering::Acquire);
            changed |= pos != self.position;
            self.position = pos;
            if let Ok(result) = p.done.try_recv() {
                self.player = None;
                changed = true;
                if result.is_err() {
                    self.message = "Audio output unavailable".into()
                }
            }
        }
        changed
    }
    fn controls(&self) -> Vec<String> {
        match self.sheet {
            Sheet::More => vec![
                "Rename",
                "Trim",
                "Speed and sound",
                "Duplicate",
                if self.book.clips[self.index].favourite {
                    "Unfavourite"
                } else {
                    "Favourite"
                },
                "Delete",
                "Cancel",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
            Sheet::Options => {
                let r = &self.book.clips[self.index];
                vec![
                    format!("Playback speed   {}×", r.speed),
                    format!("Skip silence   {}", if r.skip { "On" } else { "Off" }),
                    format!("Enhance   {}", if r.enhance { "On" } else { "Off" }),
                    "Reset".into(),
                    "Done".into(),
                ]
            }
            Sheet::Trim => vec![
                "Trim original".into(),
                "Save as new recording".into(),
                "Cancel".into(),
            ],
            Sheet::Erase => vec![
                "Delete all for good?".into(),
                "Delete all".into(),
                "Keep".into(),
            ],
            _ => vec![],
        }
    }
    fn choose(&mut self, n: usize) {
        let i = self.index;
        match self.sheet {
            Sheet::More => {
                self.sheet = Sheet::None;
                match n {
                    0 => {
                        self.sheet = Sheet::Rename;
                        self.name = self.book.clips[i].title.clone();
                        self.keyboard = Keyboard::with_action("Save");
                        return;
                    }
                    1 => {
                        self.trim = Some((0, self.pcm.len()));
                        return;
                    }
                    2 => {
                        self.sheet = Sheet::Options;
                        return;
                    }
                    3 => {
                        let mut r = self.book.clips[i].clone();
                        r.title.push_str(" copy");
                        self.book.clips.insert(i + 1, r)
                    }
                    4 => self.book.clips[i].favourite ^= true,
                    5 => {
                        self.book.clips[i].deleted = true;
                        self.undo = Some(i);
                        self.page = Page::Library;
                        self.scroll = 0
                    }
                    _ => return,
                }
            }
            Sheet::Options => {
                let r = &mut self.book.clips[i];
                match n {
                    0 => r.speed = if r.speed >= 2. { 0.5 } else { r.speed + 0.25 },
                    1 => r.skip ^= true,
                    2 => r.enhance ^= true,
                    3 => {
                        r.speed = 1.;
                        r.skip = false;
                        r.enhance = false
                    }
                    _ => self.sheet = Sheet::None,
                }
            }
            Sheet::Trim => {
                self.sheet = Sheet::None;
                if n > 1 {
                    return;
                }
                let Some((a, b)) = self.trim.take() else {
                    return;
                };
                let mut r = self.book.clips[i].clone();
                let base = r.start;
                r.start = base + a;
                r.end = base + b;
                if n == 0 {
                    self.book.clips[i] = r;
                    self.open(i)
                } else {
                    r.title.push_str(" trim");
                    r.created = violet::time::now_utc();
                    self.book.clips.insert(i + 1, r);
                    self.open(i)
                }
            }
            Sheet::Erase => {
                self.sheet = Sheet::None;
                if n != 1 {
                    return;
                }
                let removed: Vec<_> = self
                    .book
                    .clips
                    .iter()
                    .filter(|r| r.deleted && r.seed.is_none())
                    .map(|r| r.source)
                    .collect();
                let before = self.book.clips.clone();
                self.book.clips.retain(|r| !r.deleted);
                if self.book.save().is_err() {
                    self.book.clips = before;
                    self.message = "Couldn’t clear recordings".into();
                    return;
                }
                for id in removed {
                    if !self.book.clips.iter().any(|r| r.source == id) {
                        let _ = fs::remove_file(library::path(id));
                    }
                }
                self.page = Page::Library;
                return;
            }
            _ => return,
        }
        self.save()
    }
    fn draw(&self, cv: &mut Canvas, f: &Typography, fonts: &Fonts) {
        cv.fill(cv.bounds(), fp::g().chassis);
        match self.page {
            Page::Library | Page::Deleted => {
                let deleted = self.page == Page::Deleted;
                let y = if deleted { 164. } else { 116. };
                if deleted {
                    button(cv, f, (12., 44., 32., 32.), "chevron-left", "", fp::b().key)
                }
                f.label(
                    cv,
                    if deleted {
                        fp::t().readout_sm
                    } else {
                        fp::t().readout_md
                    },
                    if deleted {
                        "Recently deleted"
                    } else {
                        "Recordings"
                    },
                    24.,
                    if deleted { 100. } else { 52. },
                    fp::g().ink_1,
                );
                let order = self.list();
                let visible = order.iter().skip(self.scroll).take(9).collect::<Vec<_>>();
                cv.set_clip(fp::bounds(12., y, 336., 699. - y));
                for (k, &&i) in visible.iter().enumerate() {
                    let r = &self.book.clips[i];
                    let ry = y + k as f32 * CLIP_STEP;
                    fp::plate(cv, fp::bounds(12., ry, 336., CLIP_HEIGHT), fp::b().key);
                    cv.set_clip(fp::bounds(28., ry, 214., CLIP_HEIGHT).intersect(fp::bounds(
                        12.,
                        y,
                        336.,
                        699. - y,
                    )));
                    f.label(cv, fp::t().heading, &r.title, 28., ry + 12., fp::g().ink_1);
                    cv.set_clip(fp::bounds(12., y, 336., 699. - y));
                    f.label(
                        cv,
                        fp::t().caption,
                        &stamp(r.duration()),
                        28.,
                        ry + 40.,
                        fp::g().ink_2,
                    );
                    if deleted {
                        f.label(cv, fp::t().label, "Recover", 261., ry + 20., fp::g().ink_1)
                    } else {
                        let date = day(r.created).to_lowercase();
                        let dx = 332. - f.width(fp::t().fine, &date);
                        f.label(cv, fp::t().fine, &date, dx, ry + 20., fp::g().ink_2);
                        if r.favourite {
                            fp::icon(cv, "star", dx - 24., ry + 20., 16., fp::g().ink_2)
                        }
                    }
                }
                self.swipe.draw(cv);
                cv.reset_clip();
                if !deleted && self.undo.is_some() {
                    fp::plate(cv, fp::bounds(36., 40., 288., 40.), fp::g().strong);
                    f.label(cv, fp::t().label, "Recording deleted", 52., 50., fp::g().on_strong);
                    f.label(cv, fp::t().label, "Undo", 264., 50., fp::g().on_strong);
                }
                if visible.is_empty() {
                    f.label(
                        cv,
                        fp::t().heading,
                        if deleted {
                            "Nothing here"
                        } else {
                            "No recordings"
                        },
                        28.,
                        y + 32.,
                        fp::g().ink_1,
                    )
                }
                if !deleted && self.book.clips.iter().any(|r| r.deleted) {
                    button(
                        cv,
                        f,
                        (12., y + CLIP_STEP * visible.len() as f32 + 24., 336., 56.),
                        "trash",
                        "Recently deleted",
                        fp::b().key,
                    )
                }
                button(
                    cv,
                    f,
                    (12., 707., 336., 81.),
                    if deleted { "" } else { "record" },
                    if deleted { "Delete all" } else { "Record" },
                    if deleted { fp::g().fault } else { fp::g().accent },
                )
            }
            Page::Live => {
                f.label(
                    cv,
                    fp::t().readout_sm,
                    &format!("Recording {}", self.book.next),
                    24.,
                    52.,
                    fp::g().ink_1,
                );
                f.label(cv, fp::t().readout_sm, "today", 24., 88., fp::g().ink_3);
                let t = self.samples as f32 / RATE as f32;
                wave(cv, f, &self.levels, t, 178.25, 364.5);
                self.clock(cv, f, t, 568.);
                button(
                    cv,
                    f,
                    (12., 707., 251., 81.),
                    if self.paused { "play" } else { "pause" },
                    if self.paused { "Resume" } else { "Pause" },
                    fp::b().key,
                );
                button(cv, f, (267., 707., 81., 81.), "check", "", fp::g().strong)
            }
            Page::Detail => {
                let r = &self.book.clips[self.index];
                let t = self.position as f32 / RATE as f32;
                button(cv, f, (12., 44., 32., 32.), "chevron-left", "", fp::b().key);
                f.label(cv, fp::t().readout_sm, &r.title, 24., 100., fp::g().ink_1);
                f.label(
                    cv,
                    fp::t().readout_sm,
                    &format!("{} · {}", day(r.created), stamp(r.duration())),
                    24.,
                    136.,
                    fp::g().ink_3,
                );
                if self.trim.is_some() {
                    wave(cv, f, &self.levels, t, 188., 162.);
                    self.clock(cv, f, t, 366.);
                    for x in (1..312).step_by(3) {
                        let pos = x * self.pcm.len() / 312;
                        let p = self.levels.get(pos / (RATE / 20)).copied().unwrap_or(0.);
                        let h = (p * 20.).max(1.);
                        let tone = if self.trim.is_some_and(|(a, b)| pos < a || pos > b) {
                            fp::g().level_soft
                        } else if pos <= self.position {
                            fp::g().ink_1
                        } else {
                            fp::g().level
                        };
                        cv.round_rect(fp::bounds(23. + x as f32, 466. - h, 2., h * 2.), 2., tone)
                    }
                    let loc = |p: usize| 24. + 312. * p as f32 / self.pcm.len().max(1) as f32;
                    cv.fill(
                        fp::bounds(loc(self.position) - 1., 442., 2., 48.),
                        fp::g().accent,
                    );
                    if let Some((a, b)) = self.trim {
                        for p in [a, b] {
                            fp::plate(cv, fp::bounds(loc(p) - 6., 442., 12., 48.), fp::g().strong)
                        }
                    }
                    f.label(cv, fp::t().caption, &stamp(t), 24., 508., fp::g().ink_2);
                    let end = stamp(r.duration());
                    f.label(
                        cv,
                        fp::t().caption,
                        &end,
                        336. - f.width(fp::t().caption, &end),
                        508.,
                        fp::g().ink_2,
                    );
                } else {
                    wave(cv, f, &self.levels, t, 194., 364.5);
                    self.clock(cv, f, t, 574.5);
                }
                let play = if self.player.is_some() {
                    "pause"
                } else {
                    "play"
                };
                if self.trim.is_some() {
                    button(
                        cv,
                        f,
                        (12., 622., 336., 81.),
                        play,
                        "Play selection",
                        fp::b().key,
                    );
                    button(cv, f, (12., 707., 166., 81.), "", "Cancel", fp::b().key);
                    button(cv, f, (182., 707., 166., 81.), "", "Trim", fp::g().strong)
                } else {
                    button(
                        cv,
                        f,
                        (12., 707., 251., 81.),
                        play,
                        if self.player.is_some() {
                            "Pause"
                        } else {
                            "Play"
                        },
                        fp::b().key,
                    );
                    button(cv, f, (267., 707., 81., 81.), "more", "", fp::g().strong);
                }
            }
        }
        if self.sheet == Sheet::Rename {
            fp::plate(cv, fp::bounds(12., 394., 336., 164.), fp::g().recess);
            f.label(cv, fp::t().heading, "Rename", 24., 410., fp::g().ink_1);
            f.label(cv, fp::t().body, &self.name, 28., 451., fp::g().ink_1);
            button(cv, f, (24., 503., 150., 46.), "", "Cancel", fp::b().key);
            button(cv, f, (180., 503., 156., 46.), "", "Save", fp::g().strong);
            self.keyboard.draw(cv, fonts)
        } else {
            let rows = self.controls();
            let y = 788. - 56. * rows.len() as f32;
            for (i, r) in rows.iter().enumerate() {
                button(cv, f, (12., y + i as f32 * 56., 336., 54.), "", r, fp::b().key)
            }
            fp::home_indicator(cv)
        }
        if !self.message.is_empty() {
            fp::plate(cv, fp::bounds(12., 570., 336., 42.), fp::g().recess);
            f.label(cv, fp::t().caption, &self.message, 24., 582., fp::g().ink_1)
        }
    }
    fn clock(&self, cv: &mut Canvas, f: &Typography, t: f32, y: f32) {
        let s = format!("{}.{}", stamp(t), (t.fract() * 10.) as u32);
        f.label(
            cv,
            fp::t().readout_lg,
            &s,
            180. - f.width(fp::t().readout_lg, &s) / 2.,
            y,
            fp::g().ink_1,
        )
    }
    fn rename(&mut self) {
        if !self.name.trim().is_empty() {
            self.book.clips[self.index].title = self.name.trim().to_owned();
            self.save()
        }
        self.sheet = Sheet::None
    }
    fn tap(&mut self, x: f32, y: f32) {
        if let Some(i) = self.undo.take() {
            if self.page == Page::Library && (249. ..324.).contains(&x) && (40. ..80.).contains(&y)
            {
                self.book.clips[i].deleted = false;
                self.save();
                return;
            }
        }
        self.message.clear();
        if self.sheet == Sheet::Rename {
            if y * 2. >= TOP as f32 {
                if let Some(k) =
                    self.keyboard
                        .key_for_text((x * 2.) as i32, (y * 2.) as i32, &self.name)
                {
                    if k == Key::Go {
                        self.rename()
                    } else {
                        self.keyboard.press(k, &mut self.name, 80);
                    }
                }
            } else if y >= 500. && x > 178. {
                self.rename()
            } else if y >= 500. {
                self.sheet = Sheet::None
            }
            return;
        }
        if self.sheet != Sheet::None {
            let top = 788. - self.controls().len() as f32 * 56.;
            if y >= top && y < 788. {
                self.choose(((y - top) / 56.) as usize)
            } else {
                self.sheet = Sheet::None
            }
            return;
        }
        match self.page {
            Page::Library | Page::Deleted => {
                let deleted = self.page == Page::Deleted;
                let top = if deleted { 164. } else { 116. };
                if y >= 707. {
                    if deleted {
                        self.sheet = Sheet::Erase
                    } else {
                        self.rec()
                    }
                } else if y >= top {
                    let list = self.list();
                    let row = ((y - top) / CLIP_STEP) as usize;
                    if row < 9
                        && self.scroll + row < list.len()
                        && (y - top) % CLIP_STEP < CLIP_HEIGHT
                    {
                        let i = list[self.scroll + row];
                        if deleted {
                            self.book.clips[i].deleted = false;
                            self.save()
                        } else {
                            self.open(i)
                        }
                    } else if !deleted
                        && self.book.clips.iter().any(|r| r.deleted)
                        && y >= top
                            + CLIP_STEP * list.len().saturating_sub(self.scroll).min(9) as f32
                            + 24.
                    {
                        self.page = Page::Deleted;
                        self.scroll = 0
                    }
                } else if deleted && y < 82. {
                    self.page = Page::Library;
                    self.scroll = 0
                }
            }
            Page::Live => {
                if y >= 707. && !self.finishing {
                    if let Some(cap) = &self.capture {
                        if x >= 267. {
                            self.finishing = true;
                            cap.finish()
                        } else {
                            self.paused ^= true;
                            cap.pause(self.paused)
                        }
                    }
                }
            }
            Page::Detail => {
                if y < 78. {
                    self.player = None;
                    if x < 50. {
                        self.page = Page::Library;
                        self.pcm = Arc::default();
                        self.levels.clear()
                    }
                } else if self.trim.is_some() && (442. ..494.).contains(&y) {
                    self.seek(((x - 24.).clamp(0., 312.) / 312. * self.pcm.len() as f32) as usize)
                } else if self.trim.is_some() && (622. ..703.).contains(&y) {
                    self.play()
                } else if y >= 707. {
                    if self.trim.is_some() {
                        if x < 180. {
                            self.trim = None
                        } else {
                            self.sheet = Sheet::Trim
                        }
                    } else if x < 263. {
                        self.play()
                    } else if x >= 267. {
                        self.player = None;
                        self.sheet = Sheet::More;
                    }
                }
            }
        }
    }
}
fn main() {
    let mut screen = Screen::open().expect("display");
    let mut cv = screen.canvas();
    let input = violet::events().expect("input");
    let f = Typography::load();
    let fonts = Fonts::load();
    let Ok(book) = Library::open() else {
        cv.fill(cv.bounds(), fp::g().chassis);
        f.label(
            &mut cv,
            fp::t().body,
            "Unable to read recordings",
            24.,
            116.,
            fp::g().ink_1,
        );
        screen.show_all(&cv);
        for _ in input {}
        return;
    };
    let mut app = Recorder {
        book,
        page: Page::Library,
        sheet: Sheet::None,
        index: 0,
        capture: None,
        finishing: false,
        paused: false,
        samples: 0,
        levels: vec![],
        pcm: Arc::default(),
        player: None,
        position: 0,
        trim: None,
        name: String::new(),
        keyboard: Keyboard::with_action("Save"),
        message: String::new(),
        scroll: 0,
        active: true,
        swipe: Default::default(),
        undo: None,
    };
    let mut dirty = true;
    let mut down = None;
    println!("recorder: ready");
    loop {
        dirty |= app.tick();
        if app.swipe.animating() {
            if let Some(i) = app.swipe.advance() {
                app.delete_clip(i);
            }
            dirty = true;
        }
        if dirty && app.active {
            app.draw(&mut cv, &f, &fonts);
            screen.show_all(&cv);
            dirty = false
        }
        let event = if app.swipe.animating() || app.capture.is_some() || app.player.is_some() {
            let ms = if app.swipe.animating() { 16 } else { 50 };
            match input.recv_timeout(Duration::from_millis(ms)) {
                Ok(e) => e,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => return,
            }
        } else {
            let Ok(e) = input.recv() else { return };
            e
        };
        if event.kind == device::LIFECYCLE {
            if event.focus_gained() {
                app.active = true;
                dirty = true
            } else if event.value == device::FOCUS_LOST {
                app.active = false;
                app.player = None;
                if let Some(cap) = &app.capture {
                    cap.finish();
                    app.finishing = true
                }
            }
            down = None;
            if let Some(i) = app.swipe.committed() {
                app.delete_clip(i);
            }
            app.swipe.clear();
            continue;
        }
        if !app.active {
            continue;
        }
        let (x, y) = (event.x as f32 / 2., event.y as f32 / 2.);
        match event.kind {
            device::TOUCH_DOWN => {
                let mut target = None;
                if app.page == Page::Library
                    && app.sheet == Sheet::None
                    && (12. ..348.).contains(&x)
                    && (116. ..699.).contains(&y)
                    && (y - 116.) % CLIP_STEP < CLIP_HEIGHT
                {
                    let row = ((y - 116.) / CLIP_STEP) as usize;
                    if let Some(&i) = app.list().get(app.scroll + row) {
                        target = Some((
                            i,
                            fp::bounds(12., 116. + row as f32 * CLIP_STEP, 336., CLIP_HEIGHT),
                        ));
                    }
                }
                app.swipe.begin(target, event.x, event.y);
                down = Some((x, y, app.position, app.scroll));
            }
            device::TOUCH_MOVE => {
                if app.swipe.follow(event.x, event.y) {
                    dirty = true;
                    continue;
                }
                if let Some((sx, sy, start, scroll)) = down {
                    if app.page == Page::Detail && app.sheet == Sheet::None && (x - sx).abs() >= 2.
                    {
                        let waveform_end = if app.trim.is_some() { 350. } else { 558.5 };
                        if (188. ..waveform_end).contains(&sy) {
                            app.seek((start as f32-(x-sx)/60.*RATE as f32).max(0.)as usize);
                            dirty = true
                        }
                        if app.trim.is_some() && (438. ..497.).contains(&sy) {
                            let at =
                                ((x - 24.).clamp(0., 312.) / 312. * app.pcm.len() as f32) as usize;
                            if let Some((a, b)) = app.trim {
                                app.player = None;
                                let initial = ((sx - 24.).clamp(0., 312.) / 312.
                                    * app.pcm.len() as f32)
                                    as usize;
                                let gap = (RATE * 3 / 10).min(app.pcm.len());
                                app.trim = Some(if initial.abs_diff(a) <= initial.abs_diff(b) {
                                    (at.min(b.saturating_sub(gap)), b)
                                } else {
                                    (a, at.max(a + gap).min(app.pcm.len()))
                                });
                                app.position = app.trim.unwrap().0
                            } else {
                                app.seek(at)
                            }
                            dirty = true
                        }
                    } else if app.sheet == Sheet::None
                        && matches!(app.page, Page::Library | Page::Deleted)
                        && (y - sy).abs() > 8.
                    {
                        app.scroll = (scroll as isize + ((sy - y) / CLIP_STEP).round() as isize)
                            .clamp(0, app.list().len().saturating_sub(9) as isize)
                            as usize;
                        dirty = true
                    }
                }
            }
            device::TOUCH_UP => {
                if let Some((sx, sy, _, _)) = down.take() {
                    if app.swipe.release(event.x, event.y) {
                        dirty = true;
                    } else if (x - sx).abs() < 5. && (y - sy).abs() < 5. {
                        app.tap(x, y);
                        dirty = true;
                    }
                }
            }
            _ => {}
        }
    }
}
