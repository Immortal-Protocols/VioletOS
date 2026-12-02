//! The note's first line is its title. Every edit is saved in the app's own data.
use std::{fs, io, time::Instant};
use violet::faceplate::{self as fp, Typography};
use violet::{
    device,
    keyboard::{self, Key, Keyboard},
    Canvas, Fonts, Rect, Screen,
};

type Note = (i64, i64, String);
struct Book {
    revision: u64,
    notes: Vec<Note>,
}
impl Book {
    fn load(base: &str) -> io::Result<Self> {
        let mut best = None;
        let mut invalid = false;
        for slot in 0..2 {
            match fs::read(format!("{base}.{slot}")) {
                Ok(bytes) => match serde_json::from_slice::<(u64, Vec<Note>)>(&bytes) {
                    Ok((revision, notes))
                        if best.as_ref().is_none_or(|b: &Book| revision > b.revision) =>
                    {
                        best = Some(Book { revision, notes })
                    }
                    Ok(_) => {}
                    Err(_) => invalid = true,
                },
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        if let Some(b) = best {
            return Ok(b);
        }
        if invalid {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Unable to read saved notes",
            ));
        }
        let now = violet::time::now_utc();
        let notes = [
            (
                18000,
                "Water\nPump behind the school works again. Bring the blue canister.",
            ),
            (172800, "Radio\nNews on 102.4 at seven and at nineteen."),
            (518400, "Tape for Sunday\nSide A, Grey room, Line out"),
        ]
        .into_iter()
        .map(|(age, s)| (now - age, now - age, s.to_owned()))
        .collect();
        Ok(Self { revision: 0, notes })
    }
    fn save(&mut self, base: &str) -> io::Result<()> {
        let next = self.revision.checked_add(1).ok_or(io::ErrorKind::Other)?;
        let data = serde_json::to_vec(&(next, &self.notes))?;
        fs::write(format!("{base}.{}", next % 2), data)?;
        self.revision = next;
        Ok(())
    }
}
fn when(time: i64) -> String {
    let day = time.div_euclid(86400);
    match violet::time::now_utc().div_euclid(86400) - day {
        0 => "today".into(),
        1 => "yesterday".into(),
        _ => {
            let (_, m, d) = violet::time::civil(day);
            format!(
                "{d} {}",
                [
                    "january",
                    "february",
                    "march",
                    "april",
                    "may",
                    "june",
                    "july",
                    "august",
                    "september",
                    "october",
                    "november",
                    "december"
                ][(m - 1) as usize]
            )
        }
    }
}
fn wrap(f: &Typography, s: &str, width: f32, body: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in s.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let trial = if line.is_empty() {
                word.into()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty()
                && f.width(if body { fp::t().heading } else { fp::t().caption }, &trial) > width
            {
                lines.push(std::mem::take(&mut line));
                line = word.into();
            } else {
                line = trial
            }
        }
        lines.push(line)
    }
    lines
}
enum Page {
    List,
    Edit(usize),
    Delete(usize),
}
struct Notes {
    book: Book,
    page: Page,
    search: String,
    typing: bool,
    keys: Keyboard,
    scroll: f32,
    hits: Vec<(usize, Rect)>,
    err: Option<String>,
    swipe: fp::swipe::SwipeRow,
    undo: Option<(usize, Note)>,
}
const BASE: &str = "/data/notes.faceplate";
impl Notes {
    fn save(&mut self) {
        self.err = self
            .book
            .save(BASE)
            .err()
            .map(|_| "Couldn’t save this change".into())
    }
    fn erase(&mut self, i: usize) {
        if i < self.book.notes.len() {
            self.undo = Some((i, self.book.notes.remove(i)));
            self.save();
        }
    }
    fn close(&mut self) {
        if let Page::Edit(i) = self.page {
            if self.book.notes[i].2.trim().is_empty() {
                self.book.notes.remove(i);
            }
            self.save();
        }
        self.page = Page::List;
        self.typing = false;
        self.scroll = 0.;
    }
    fn draw(&mut self, cv: &mut Canvas, f: &Typography, legacy: &Fonts) {
        cv.fill(cv.bounds(), fp::g().chassis);
        self.hits.clear();
        let b = |x, y, w, h| fp::bounds(x, y, w, h);
        if let Page::Edit(i) = self.page {
            for (x, icon) in [(12., "chevron-left"), (316., "trash")] {
                fp::plate(cv, b(x, 44., 32., 32.), fp::b().key);
                fp::icon(cv, icon, x + 8., 52., 16., fp::g().ink_1)
            }
            let (made, _, s) = &self.book.notes[i];
            f.label(
                cv,
                fp::t().fine,
                &format!("made {}", when(*made)),
                24.,
                100.,
                fp::g().ink_2,
            );
            cv.set_clip(b(24., 128., 312., if self.typing { 436. } else { 656. }));
            let lines = wrap(f, s, 312., true);
            for (i, l) in lines.iter().enumerate() {
                f.label(
                    cv,
                    fp::t().heading,
                    l,
                    24.,
                    128. + 24. * i as f32 - self.scroll,
                    fp::g().ink_1,
                );
            }
            if self.typing {
                let last = lines.last().map(String::as_str).unwrap_or("");
                let x = 24. + f.width(fp::t().heading, last);
                cv.fill(
                    fp::bounds(
                        x,
                        128. + lines.len().saturating_sub(1) as f32 * 24. - self.scroll,
                        2.,
                        24.,
                    ),
                    fp::g().accent,
                );
            }
            cv.reset_clip();
        } else {
            f.label(cv, fp::t().readout_md, "Notes", 24., 52., fp::g().ink_1);
            fp::plate(cv, b(12., 116., 336., 48.), fp::b().key);
            f.label(
                cv,
                fp::t().body,
                if self.search.is_empty() {
                    "Search notes"
                } else {
                    &self.search
                },
                28.,
                128.,
                fp::g().ink_2,
            );
            let list = b(12., 180., 336., if self.typing { 385. } else { 515. });
            cv.set_clip(list);
            let mut order: Vec<_> = (0..self.book.notes.len())
                .filter(|&i| {
                    self.book.notes[i]
                        .2
                        .to_lowercase()
                        .contains(&self.search.to_lowercase())
                })
                .collect();
            order.sort_by_key(|&i| std::cmp::Reverse(self.book.notes[i].1));
            let mut y = 180. - self.scroll;
            for idx in order {
                let (at, _, s) = &self.book.notes[idx];
                let (title, body) = s.split_once('\n').unwrap_or((s, ""));
                let summary = wrap(f, body, 304., false);
                let rows = summary.len().clamp(1, 2);
                let height = 52. + rows as f32 * 16.;
                let plate = b(12., y, 336., height);
                if plate.touches(list) {
                    fp::plate(cv, plate, fp::b().key);
                    self.hits.push((idx, plate.intersect(list)));
                    let date = when(*at);
                    let dw = f.width(fp::t().fine, &date);
                    cv.set_clip(list.intersect(b(28., y, 292. - dw, 39.)));
                    f.label(cv, fp::t().heading, title, 28., y + 12., fp::g().ink_1);
                    cv.set_clip(list);
                    f.label(cv, fp::t().fine, &date, 332. - dw, y + 20., fp::g().ink_2);
                    for (n, l) in summary.iter().take(rows).enumerate() {
                        f.label(
                            cv,
                            fp::t().caption,
                            l,
                            28.,
                            y + 40. + n as f32 * 16.,
                            fp::g().ink_2,
                        );
                    }
                }
                y += height + 4.;
            }
            self.swipe.draw(cv);
            cv.reset_clip();
            if !self.typing {
                fp::plate(cv, b(12., 707., 336., 81.), fp::g().strong);
                let left = 180. - (f.width(fp::t().title, "New note") + 40.) / 2.;
                fp::icon(cv, "plus", left, 735.5, 24., fp::g().on_strong);
                f.label(cv, fp::t().title, "New note", left + 40., 733.5, fp::g().on_strong);
            }
        }
        if self.typing {
            self.keys.draw(cv, legacy);
        }
        if matches!(self.page, Page::Delete(_)) {
            fp::plate(cv, b(12., 615., 336., 173.), fp::g().recess);
            f.label(cv, fp::t().heading, "Delete this note?", 28., 633., fp::g().ink_1);
            for (j, s) in ["Cancel", "Delete"].iter().enumerate() {
                let x = 24. + 158. * j as f32;
                fp::plate(
                    cv,
                    b(x, 697., 150., 56.),
                    if j == 0 { fp::b().key } else { fp::g().strong },
                );
                f.label(
                    cv,
                    fp::t().body,
                    s,
                    x + 75. - f.width(fp::t().body, s) / 2.,
                    713.,
                    if j == 0 { fp::g().ink_1 } else { fp::g().on_strong },
                );
            }
        }
        if matches!(self.page, Page::List) && self.undo.is_some() {
            fp::plate(cv, b(66., 40., 228., 40.), fp::g().strong);
            f.label(cv, fp::t().label, "Note deleted", 82., 50., fp::g().on_strong);
            f.label(cv, fp::t().label, "Undo", 232., 50., fp::g().on_strong);
        }
        if !self.typing {
            fp::home_indicator(cv);
        }
        if let Some(msg) = &self.err {
            fp::plate(cv, b(12., 548., 336., 40.), fp::g().recess);
            f.label(cv, fp::t().caption, msg, 24., 560., fp::g().ink_1);
        }
    }
    fn input(&mut self, k: Key) {
        match self.page {
            Page::Edit(i) => {
                let note = &mut self.book.notes[i];
                if k == Key::Go {
                    note.2.push('\n');
                } else if !self.keys.press(k, &mut note.2, 65536) {
                    return;
                }
                note.1 = violet::time::now_utc();
                self.save();
            }
            Page::List => {
                if k == Key::Go {
                    self.typing = false
                } else {
                    self.keys.press(k, &mut self.search, 96);
                }
                self.scroll = 0.;
            }
            Page::Delete(_) => {}
        }
    }
    fn tap(&mut self, x: i32, y: i32, long: bool) {
        if matches!(self.page, Page::List) && fp::bounds(215., 40., 79., 40.).contains(x, y) {
            if let Some((at, note)) = self.undo.take() {
                self.book.notes.insert(at.min(self.book.notes.len()), note);
                self.save();
                return;
            }
        }
        if let Page::Delete(i) = self.page {
            if y >= 1394 && y < 1506 && x >= 364 {
                self.erase(i);
            }
            self.page = Page::List;
            self.typing = false;
            return;
        }
        if self.typing && y >= keyboard::TOP {
            let context = match self.page {
                Page::Edit(i) => &self.book.notes[i].2,
                _ => &self.search,
            };
            if let Some(k) = self.keys.key_for_text(x, y, context) {
                self.input(k);
            }
            return;
        }
        match self.page {
            Page::List if (232..328).contains(&y) => {
                self.typing = true;
                self.keys = Keyboard::with_action("Search");
            }
            Page::List if y >= 1414 && !self.typing => {
                let at = violet::time::now_utc();
                self.book.notes.push((at, at, String::new()));
                self.page = Page::Edit(self.book.notes.len() - 1);
                self.typing = true;
                self.keys = Keyboard::with_action("Return");
                self.scroll = 0.;
            }
            Page::List => {
                if let Some((i, _)) = self.hits.iter().find(|(_, r)| r.contains(x, y)) {
                    self.page = if long {
                        Page::Delete(*i)
                    } else {
                        Page::Edit(*i)
                    };
                    self.typing = !long;
                    self.keys = Keyboard::with_action("Return");
                    self.scroll = 0.;
                }
            }
            Page::Edit(_) if y < 178 && x < 116 => self.close(),
            Page::Edit(i) if y < 178 && x > 604 => {
                self.page = Page::Delete(i);
                self.typing = false;
            }
            Page::Edit(_) => self.typing = true,
            _ => {}
        }
    }
}
fn main() {
    let mut screen = Screen::open().expect("display");
    let mut cv = screen.canvas();
    let input = violet::events().expect("input");
    let f = Typography::load();
    let old = Fonts::load();
    let mut notes = match Book::load(BASE) {
        Ok(book) => Notes {
            book,
            page: Page::List,
            search: String::new(),
            typing: false,
            keys: Keyboard::with_action("Search"),
            scroll: 0.,
            hits: Vec::new(),
            err: None,
            swipe: Default::default(),
            undo: None,
        },
        Err(_) => {
            cv.fill(cv.bounds(), fp::g().chassis);
            f.label(
                &mut cv,
                fp::t().body,
                "Unable to read saved notes",
                24.,
                116.,
                fp::g().ink_1,
            );
            screen.show_all(&cv);
            for _ in input {}
            return;
        }
    };
    let mut down = None;
    notes.draw(&mut cv, &f, &old);
    screen.show_all(&cv);
    println!("notes: ready");
    loop {
        if notes.swipe.animating() {
            if let Some(i) = notes.swipe.advance() {
                notes.erase(i);
            }
            notes.draw(&mut cv, &f, &old);
            screen.show_all(&cv);
        }
        let e = if notes.swipe.animating() {
            match input.recv_timeout(std::time::Duration::from_millis(16)) {
                Ok(e) => e,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return,
            }
        } else {
            let Ok(e) = input.recv() else { return };
            e
        };
        if e.kind == device::LIFECYCLE {
            down = None;
            if let Some(i) = notes.swipe.committed() {
                notes.erase(i);
            }
            notes.swipe.clear();
            if !e.focus_gained() {
                continue;
            }
        } else if e.kind == device::TOUCH_DOWN {
            let target = matches!(notes.page, Page::List)
                .then(|| {
                    notes
                        .hits
                        .iter()
                        .copied()
                        .find(|(_, r)| r.contains(e.x, e.y))
                })
                .flatten();
            notes.swipe.begin(target, e.x, e.y);
            down = Some((e.x, e.y, Instant::now(), notes.scroll));
            continue;
        } else if e.kind == device::TOUCH_MOVE {
            if notes.swipe.follow(e.x, e.y) {
                notes.draw(&mut cv, &f, &old);
                screen.show_all(&cv);
                continue;
            }
            if let Some((_, sy, _, old)) = down {
                if (e.y - sy).abs() < 6 {
                    continue;
                }
                let limit = match notes.page {
                    Page::List => notes.book.notes.len().saturating_mul(88) as f32,
                    Page::Edit(i) => {
                        wrap(&f, &notes.book.notes[i].2, 312., true).len() as f32 * 24.
                    }
                    Page::Delete(_) => 0.,
                };
                notes.scroll = (old + (sy - e.y) as f32 / 2.).clamp(0., (limit - 360.).max(0.));
            } else {
                continue;
            }
        } else if e.kind == device::TOUCH_UP {
            if let Some((x, y, t, _)) = down.take() {
                if !notes.swipe.release(e.x, e.y) && (x - e.x).abs() < 9 && (y - e.y).abs() < 9 {
                    notes.tap(e.x, e.y, t.elapsed().as_millis() > 500);
                }
            }
        } else if let Some(k) = keyboard::from_event(&e) {
            if notes.typing {
                notes.input(k)
            } else {
                continue;
            }
        } else {
            continue;
        }
        notes.draw(&mut cv, &f, &old);
        screen.show_all(&cv);
    }
}
