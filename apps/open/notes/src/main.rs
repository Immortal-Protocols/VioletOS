//! Notes (os/apps/notes.js). Two screens and nothing else: every note in a list, and one
//! note to write in. A note has no title field: its first line is its name. It is saved as
//! it is typed, and a note left empty is thrown away.
//!
//! In the phone's own look (Studio) both are made of the parts every application has (violet::faceplate::kit). A note opens to be read: the keyboard comes with a touch on its
//! words, or by itself to a new one. (It came up over half of every note one only wanted to read.)

mod note_search;

use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};
use std::{fs, io};

use violet::faceplate::{
    self as fp, kit,
    parts::{self, Tone, FULL, H, TOP, W},
    studio as st,
    spring::Glide,
    swipe::{Moved, Swipe},
    taken::{Did, Taken},
    tokens::{self, gesture, layout, size, space},
    Style, Typography,
};
use violet::{
    device,
    keyboard::{self, Key, Keyboard},
    select::{self, Field},
    shop::{parts::{self as p, Look, Says}, ready::Ready},
    Canvas, Fonts, Rect, Screen,
};

/// When it was made, when it was last changed, what it says.
type Note = (i64, i64, String);
struct Book {
    revision: u64,
    notes: Vec<Note>,
}

/// What a first start shows: the notes of the reference (SEED in os/apps/notes.js), each
/// with its age in seconds: five hours, two days, six days.
const SAMPLE: [(i64, &str); 3] = [
    (5 * 3600, "Water\nPump behind the school works again. Bring the blue canister."),
    (2 * 86400, "Radio\nNews on 102.4 at seven and at nineteen."),
    (6 * 86400, "Tape for Sunday\nSide A, Grey room, Line out"),
];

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
        let notes = SAMPLE.into_iter().map(|(age, s)| (now - age, now - age, s.to_owned())).collect();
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

/// The day a note was made: today, yesterday, or the day and the month.
fn when(time: i64) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let day = time.div_euclid(86400);
    match violet::time::now_utc().div_euclid(86400) - day {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => {
            let (_, m, d) = violet::time::civil(day);
            format!("{d} {}", MONTHS[(m - 1) as usize])
        }
    }
}

// ---------------------------------------------------------------- measures

const BASE: &str = "/data/notes.faceplate";

/// The shared file lives beside the two private snapshots.
fn titles_path(base: &str) -> std::path::PathBuf {
    Path::new(base).with_file_name(note_search::TITLES_FILE)
}

/// Only the name Notes shows, never a preview or text from a later line.
fn title(text: &str) -> Option<&str> {
    let first = text.split(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}']).next()?.trim();
    let name = &first[..violet::boundary::place(&first, note_search::MAX_TITLE_BYTES)];
    (!name.is_empty() && !name.chars().any(char::is_control)).then_some(name)
}

const NOTE_MAX: usize = 65536;
const SEARCH_MAX: usize = 96;
/// A notice stays this long (`duration: 4000` of os.notify in the reference).
const NOTICE: Duration = Duration::from_millis(4000);
/// A bar shows this many lines of how its note goes on: one, cut with an ellipsis where it
/// runs out of room (os/apps/notes.js: `<span class="clip">`, white-space nowrap and
/// text-overflow ellipsis, since Faceplate 0.8), so every bar is the same height.
const MORE_LINES: usize = 1;

/// Where the words of a note begin, how wide they are, and how large.
fn column() -> f32 {
    if studio_on() { st::COLUMN } else { layout::INSET }
}
fn written() -> f32 {
    W - 2.0 * column()
}
fn note_style() -> Style {
    if studio_on() { kit::reading() } else { fp::t().heading }
}

/// The keyboard with this word on the key at its foot. Held, its space bar leads the caret.
fn keyboard(word: &'static str) -> Keyboard {
    Keyboard::with_action(word).leading()
}

/// How much of the screen the keyboard takes when it is `up` (0 to 1): every layer ends
/// that far above the bottom.
fn keyboard_height(up: f32) -> f32 {
    keyboard::HEIGHT * up
}

/// The room under the screen's own parts: the bottom safe area, which closes to one small
/// step as the keyboard comes up (round 18).
fn foot_room(up: f32) -> f32 {
    keyboard::foot(up)
}

/// Where the parts of the first screen stand.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Frame {
    /// The top of the search field.
    search: f32,
    /// The window the list scrolls in: its top and its foot.
    window: (f32, f32),
    /// The large key: x, y, width, height.
    key: (f32, f32, f32, f32),
}

/// How high the large key at the foot is with the keyboard `up` (0 to 1): as high as the
/// look says at rest (lower when keys are compact), a control's height with the keyboard up,
/// and between the two by the keyboard's own place (round 18, corrected 2 December).
fn key_height(up: f32) -> f32 {
    if studio_on() { st::KEY_H } else { keyboard::key_height(fp::look().key, up) }
}

/// (8 Dec) Studio is the design in use: the first page is drawn as owner-notes measures it.
fn studio_on() -> bool {
    fp::studio::on()
}

/// The search field's height.
fn field_h() -> f32 {
    if studio_on() { st::SEARCH_H } else { size::CONTROL_MD }
}
/// In Studio the rows begin under the field.
const ROWS: f32 = st::BELOW + st::SEARCH_H + st::UNDER;

/// The head is pinned (Round 23, the pattern's): the title, 8 under it the search field, 16
/// under that the window.
/// The deck is one module high at rest and rides on the keyboard, getting low with its key
/// (`81 − (81 − 48) · up`); the key, `high` now, stands in the middle of the row (as the
/// reference's pictures measure it: `notes-typing`, `home-compact-apps`).
fn frame(up: f32, high: f32) -> Frame {
    if studio_on() {
        // the key stays at the foot, and the keyboard of the search comes up over it: what is found has the room
        let key_y = H - st::FOOT_BOTTOM - high;
        return Frame { search: st::BELOW, window: (ROWS, (key_y - st::GAP).min(H - keyboard_height(up))), key: (st::FOOT_SIDE, key_y, W - 2.0 * st::FOOT_SIDE, high) };
    }
    let search = parts::head_follows(false);
    // (the row is as high as its key gets low: a key kept at its own height keeps its row)
    let module = tokens::module(W, layout::COLS_COMPACT);
    let module = if high < fp::look().key { keyboard::key_height(module, (fp::look().key - high) / (fp::look().key - size::CONTROL_MD)) } else { module };
    let deck = H - keyboard_height(up) - foot_room(up) - module;
    let high = high.min(module);
    Frame {
        search,
        window: (parts::head_foot(false, size::CONTROL_MD), deck - layout::SEAM),
        key: (layout::MARGIN, deck + (module - high) / 2.0, FULL, high),
    }
}

/// One note: where the day it was made and its text begin, and where the text ends.
fn page(up: f32) -> (f32, f32, f32) {
    if studio_on() {
        return (st::BELOW, st::BELOW + kit::UNDER_NAME, H - keyboard_height(up) - st::UNDER);
    }
    // (a page without a title: 16 under the bar that holds the back key; notes-note measures 100)
    let day = parts::page_top();
    let text = day + fp::t().fine.line + layout::STACK_MD;
    (day, text, H - keyboard_height(up) - foot_room(up) - layout::STACK_LG)
}

/// The key at the top right of a note that deletes it: x, y, side.
fn trash_key() -> (f32, f32, f32) {
    (W - parts::BACK.0 - parts::BACK.2, parts::BACK.1, parts::BACK.2)
}

/// A touch counts on the key and on the minimum target round it, like the back key's.
fn trash_hit(x: f32, y: f32) -> bool {
    if studio_on() { kit::head_hit(kit::KEY_RIGHT, x, y) } else { parts::back_hit(W - x, y) }
}
fn back_hit(x: f32, y: f32) -> bool {
    if studio_on() { kit::head_hit(kit::KEY_LEFT, x, y) } else { parts::back_hit(x, y) }
}

/// Where `Typography::label` sets the baseline of a line, under the top of its line box.
/// The shared type does not say, so it is measured: a capital stands on the baseline.
fn baseline(fonts: &Typography, style: Style) -> f32 {
    let top = style.size.ceil();
    let (w, h) = (fp::px(style.size) + 2, fp::px(top + style.line.max(style.size) + style.size));
    let mut scratch = Canvas::new(w as usize, h as usize);
    let paper = scratch.get(0, 0);
    fonts.label(&mut scratch, style, "H", 0.0, top, !paper);
    let foot = (0..h).rev().find(|&y| (0..w).any(|x| scratch.get(x, y) != paper)).map_or(0, |y| y + 1);
    foot as f32 / fp::SCALE - top
}

/// Break a text into lines no wider than `width`, as a field that is typed in does: every
/// character is kept (spaces too, so that one is seen to write them), a line breaks after a
/// space, spaces at the end of a line hang over, and a word wider than a line breaks inside.
/// Returns the byte range of each line.
fn lay(fonts: &Typography, style: Style, text: &str, width: f32) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let mut base = 0;
    for para in text.split('\n') {
        let para_lines = lines.len();
        let (mut start, mut at) = (0, 0);
        while at < para.len() {
            let rest = &para[at..];
            let word = rest.find(' ').unwrap_or(rest.len());
            let spaces = rest[word..].len() - rest[word..].trim_start_matches(' ').len();
            let end = at + word;
            if start < at && fonts.width(style, &para[start..end]) > width {
                lines.push((base + start, base + at));
                start = at;
            }
            while fonts.width(style, &para[start..end]) > width {
                let mut cut = start;
                for offset in violet::text::cluster_ends(&para[start..end]) {
                    let next = start + offset;
                    if cut > start && fonts.width(style, &para[start..next]) > width {
                        break;
                    }
                    cut = next;
                }
                if cut >= end {
                    break;
                }
                // Kinsoku: a closing punctuation or small kana does not start the
                // next line; it hangs on this one instead.
                for _ in 0..4 {
                    let next = para[cut..].chars().next();
                    if !matches!(next, Some('、' | '。' | '，' | '．' | '・' | '？' | '！'
                        | '）' | '」' | '』' | '】' | 'ー' | '々' | 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ'
                        | 'ぉ' | 'っ' | 'ゃ' | 'ゅ' | 'ょ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ'
                        | 'ッ' | 'ャ' | 'ュ' | 'ョ')) || cut >= end {
                        break;
                    }
                    cut += next.unwrap().len_utf8();
                }
                lines.push((base + start, base + cut));
                start = cut;
            }
            at = end + spaces;
        }
        // The wrapping above may already have pushed the paragraph's last line
        // (kinsoku hanging punctuation on it); do not add an empty one after it.
        // An empty paragraph (a blank line the writer typed) still gets its line.
        if start < para.len() || lines.len() == para_lines {
            lines.push((base + start, base + para.len()));
        }
        base += para.len() + 1;
    }
    lines
}

// ---------------------------------------------------------------- the application

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    List,
    Edit(usize),
}

/// What a key of Notes is felt as on touch-down: New note is strong, Back and the bin are
/// square keys (fp-button's press); the rest give nothing.
fn key_feel(press: Option<Press>) -> Option<&'static str> {
    match press? {
        Press::New | Press::Back | Press::Trash => Some("press"),
        _ => None,
    }
}

/// What is under the finger and shows it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Press {
    Bar(usize),
    New,
    Back,
    Trash,
    Undo,
}

/// What the notice says.
enum Said {
    /// A note was deleted: where it stood, and the note, so that it can come back.
    Deleted(usize, Note),
    Failed,
}

struct Notice {
    said: Said,
    since: Instant,
    /// How far it has dropped in: 0 above the screen, 1 in its place (on the glide of round
    /// 27, as everything that opens and closes).
    drop: Glide,
    leaving: bool,
}

/// One bar of the list, as it is drawn.
struct Bar {
    index: usize,
    first: String,
    day: String,
    more: Vec<String>,
    height: f32,
}

/// A finger that is down.
struct Down {
    x: f32,
    y: f32,
    scroll: f32,
    moved: bool,
    scrolling: bool,
}

/// Where a pane is going.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    /// A note was opened: it arrives.
    In,
    /// It was drawn back a little and let go: it returns to its place.
    Back,
    Out,
}

/// A note on its way in from the right, or out to it (os/pane.js), on the one movement of
/// round 27 (`spring::Glide`): opening in, closing out, a throw shortening it; or with the finger
/// that has it (`Notes::back`). It goes as a picture of itself, over a picture of the list.
struct Pane {
    shot: Canvas,
    /// How far it is from its place, in logical pixels: 0 in, the screen's width out.
    at: Glide,
    way: Way,
}

struct Notes {
    /// The touch being handled was sampled at this time (`Event::t_us`): for the list's speed.
    stamp: u64,
    fonts: Rc<Typography>,
    legacy: Fonts,
    base: String,
    book: Book,
    index: Option<note_search::Index>,
    page: Page,
    search: String,
    /// The caret in what is written, and what is taken of it: in the search, and in the note in hand.
    find: Field,
    body: Field,
    typing: bool,
    keys: Keyboard,
    /// The finger that is down came down on the keyboard.
    on_keys: bool,
    /// How far the list is scrolled, and how far the note in hand.
    scroll: f32,
    text_scroll: f32,
    /// The text makes room for the keyboard, on its movement.
    room: keyboard::Rides,
    hits: Vec<(usize, Rect)>,
    /// The lines of the note in hand, as byte ranges of its text.
    lines: Vec<(usize, usize)>,
    /// The note whose page said it is to go, by when it was made: it goes into the edge as soon as the list is there.
    binned: Option<i64>,
    /// What was written last could not be kept.
    lost: bool,
    /// A note pushed to the left goes under the edge of the glass, which keeps it for a while (820 of the canvas; a note is known there by when it was made): where it stood, and the note.
    swipe: Taken,
    taken: Vec<(usize, Note)>,
    notice: Option<Notice>,
    pressed: Option<Press>,
    /// How far each key that was touched has gone down: on the spring `press`, down under the
    /// finger and back after it (fp-button, gesture.js `pressable`), not in one frame.
    presses: parts::Presses,
    down: Option<Down>,
    pane: Option<Pane>,
    /// The finger that came down on the strip at the left edge of a note, from which the note is
    /// drawn back: every picture says where that is then (violet::faceplate::swipe).
    back: Swipe,
    /// The list under a note, as a picture, and what it shows.
    under: Canvas,
    ready: Ready<u64>,
    /// How high the large key is now: it moves to a control's height on the spring `move`
    /// while the keyboard is up, and back when the keyboard goes.
    /// The keyboard was asked up (it rises and falls by itself).
    kb_on: bool,
    /// Where the foot of the list or the note stood in the last frame drawn.
    drawn_foot: Option<f32>,
    /// The list, or a long note, as it moves on its own (fp::scroll: thrown, past an end and
    /// back, caught by a finger).
    flow: fp::scroll::Scroller,
    /// The note drawn ready for a back-swipe from the edge, on the touch-down in the strip
    /// (one canvas, kept between swipes).
    spare: Option<Canvas>,
    /// The spare shows the note as it stands for this touch (drawn on its touch-down); any
    /// other picture in it (a note that landed while the finger was down) is drawn again.
    spare_ready: bool,
}

impl Notes {
    fn new(book: Book, base: &str) -> Self {
        let (find, body) = (Field::new(SEARCH_MAX), Field::new(NOTE_MAX));
        find.awake(false);
        body.awake(false);
        let mut notes = Self {
            fonts: Rc::new(Typography::load()),
            legacy: Fonts::faceplate(),
            base: base.into(),
            book,
            index: note_search::read_index(&titles_path(base)),
            page: Page::List,
            search: String::new(),
            find,
            body,
            typing: false,
            keys: keyboard("search"),
            on_keys: false,
            scroll: 0.0,
            text_scroll: 0.0,
            room: keyboard::Rides::default(),
            hits: Vec::new(),
            lines: Vec::new(),
            binned: None,
            lost: false,
            swipe: Taken::default().stacks(),
            taken: Vec::new(),
            notice: None,
            pressed: None,
            presses: parts::Presses::default(),
            down: None,
            pane: None,
            back: Swipe::default(),
            under: Canvas::new(0, 0),
            ready: Ready::default(),
            kb_on: false,
            drawn_foot: None,
            stamp: 0,
            flow: fp::scroll::Scroller::new(1.0, 0.0),
            spare: None,
            spare_ready: false,
        };
        notes.publish_titles();
        notes
    }

    /// How far a key stands down now, held or not (on the spring `press`).
    /// (9 Dec, item 38) How much of its pressed tone a key shows now (`Presses::tone`).
    fn tone(&self, key: Press) -> f32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (key, "tone").hash(&mut h);
        self.presses.tone(h.finish(), self.pressed == Some(key))
    }

    /// How it stands under the finger, as every key of the phone.
    fn stands(&self, key: Press) -> fp::touch::Pressed {
        fp::touch::Pressed { tone: self.tone(key), grow: self.travel(key) / tokens::press::TRAVEL }
    }

    fn travel(&self, key: Press) -> f32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut h);
        self.presses.travel(h.finish(), self.pressed == Some(key))
    }

    /// How far the keyboard is up, 0 to 1, as it is drawn now.
    fn up(&self) -> f32 {
        if self.typing || self.keys.moving() { self.keys.up() } else { 0.0 }
    }

    /// Where the parts of the list stand on this frame. The large key follows the keyboard
    /// in the same frame: low while it is up on the list (in a note it keeps its height).
    fn frame(&self, _typing: bool) -> Frame {
        let up = self.up();
        let key = if self.page == Page::List && self.pane.is_none() { up } else { 0.0 };
        frame(up, key_height(key))
    }

    /// Where the list is seen and touched: its first row, its foot. In Studio the page goes whole, its name and its
    /// field with it, up to the glass (the owner, 25 December: "free flow").
    fn sight(&self) -> (f32, f32) {
        let (top, foot) = self.frame(self.typing).window;
        (if studio_on() { 0.0 } else { top }, foot)
    }

    /// (Kept for the callers: the key has no movement of its own any more.)
    fn aim_key(&mut self) {}

    fn say(&mut self, said: Said) {
        let mut drop = Glide::at(0.0);
        drop.to(1.0, true, 0.0, Instant::now());
        self.notice = Some(Notice { said, since: Instant::now(), drop, leaving: false });
    }

    fn save(&mut self) {
        let lost = self.book.save(&self.base).is_err();
        if lost {
            // (Home finds nothing that is not kept)
            self.index = None;
            let _ = fs::remove_file(titles_path(&self.base));
        } else {
            self.publish_titles();
        }
        // (said once, not with every letter)
        if lost && !std::mem::replace(&mut self.lost, lost) {
            if studio_on() {
                // (what the phone has to say comes out of its top edge)
                violet::top::say("notes", &violet::top::Say::note("Not saved", "The phone may be full").sign("app:notes"));
            } else {
                self.say(Said::Failed);
            }
        }
        self.lost = lost;
    }

    /// Newest first, with the actual book slot even when untitled notes are skipped.
    /// Keep the published generation over body edits that leave the list unchanged.
    fn publish_titles(&mut self) {
        let mut rows: Vec<_> = self.book.notes.iter().enumerate()
            .filter_map(|(i, (_, _, text))| Some((i, title(text)?))).collect();
        rows.sort_by_key(|&(i, _)| std::cmp::Reverse(self.book.notes[i].1));
        rows.truncate(note_search::MAX_TITLES);
        if let Some((revision, titles)) = &self.index {
            if *revision <= self.book.revision && rows.iter().copied().eq(titles.iter().map(|(i, s)| (*i, s.as_str()))) {
                return;
            }
        }
        let index: note_search::Index = (self.book.revision, rows.into_iter().map(|(i, s)| (i, s.to_owned())).collect());
        let path = titles_path(&self.base);
        // VioletFS permits rename only within one owner (the name before the dot).
        let stage = path.with_extension("new");
        if serde_json::to_vec(&index).is_ok_and(|bytes| note_search::replace(&path, &stage, &bytes).is_ok()) {
            self.index = Some(index);
        } else {
            self.index = None;
            let _ = fs::remove_file(path);
        }
    }

    /// A request is consumed once, on cold launch or return to the foreground.
    /// Reject stale slots before leaving the current editor or changing the book.
    fn open_requested(&mut self, path: &Path) {
        let bytes = note_search::read_limit(path, 64);
        if fs::remove_file(path).is_err() { return; }
        let Some((revision, mut slot)) = bytes.and_then(|b| serde_json::from_slice::<note_search::Request>(&b).ok()) else { return };
        let Some((published, rows)) = &self.index else { return };
        if revision != *published || !rows.iter().any(|(i, _)| *i == slot) { return; }
        // Leaving an empty editor has the same effect as Back. Account for a
        // removed slot before the selected note. Keep any non-empty draft.
        if let Page::Edit(i) = self.page {
            if self.book.notes[i].2.trim().is_empty() {
                self.book.notes.remove(i);
                if i < slot { slot -= 1; }
                self.save();
            }
        }
        self.search.clear();
        self.find.clear();
        self.scroll = 0.0;
        self.flow.set(0.0);
        self.pane = None;
        self.back.none();
        self.drawn_foot = None;
        self.kb_on = false;
        self.open(slot);
        // (in Studio the note stands there as Notes comes to the front: that is the movement, and a page that came from the right inside of it was a second one. It is there to be read, as every note that is opened)
        if let Some(pane) = self.pane.take_if(|_| studio_on()) {
            self.spare = Some(pane.shot);
        }
    }

    /// Delete a note. It can be had back for as long as the notice says so.
    fn erase(&mut self, i: usize) {
        if i < self.book.notes.len() {
            let note = self.book.notes.remove(i);
            self.save();
            self.say(Said::Deleted(i, note));
        }
    }

    /// The same for one that was pushed under the edge: that keeps it, so no notice asks.
    fn take_note(&mut self, id: usize) {
        if let Some(i) = self.book.notes.iter().position(|n| n.0 as usize == id) {
            self.taken.push((i, self.book.notes.remove(i)));
            self.save();
        }
    }
    /// Pulled out of there it is in the list again.
    fn bring_note(&mut self) {
        if let Some((at, note)) = self.taken.pop() {
            self.book.notes.insert(at.min(self.book.notes.len()), note);
            self.save();
        }
    }
    /// The list is left: what is on its way out of it is out of it.
    fn takes_leave(&mut self) {
        for id in self.swipe.leaves() {
            self.take_note(id);
        }
    }
    /// What became of a note that is pushed, and of what the edge keeps, one picture on.
    fn step_taken(&mut self) {
        match self.swipe.advance() {
            Did::Takes(id) => self.take_note(id),
            Did::Brings => self.bring_note(),
            Did::Gone => drop((!self.taken.is_empty()).then(|| self.taken.remove(0))),
            Did::Nothing => {}
        }
        // (at the end of the list there is nothing that could come up: what stands over it comes down)
        if self.page == Page::List && !self.flow.moving() && self.scroll > self.most_scroll() {
            self.scroll = self.most_scroll();
            self.flow.set(self.scroll);
        }
    }

    fn undo(&mut self) {
        if let Some(Notice { said: Said::Deleted(at, note), .. }) = self.notice.take() {
            let at = at.min(self.book.notes.len());
            self.book.notes.insert(at, note);
            // Undo can still be on screen after Home opens a different note.
            if let Page::Edit(i) = &mut self.page {
                if at <= *i { *i += 1; }
            }
            self.save();
        }
    }

    // ------------------------------------------------------------ the list

    /// What a note is known by while it is on its way.
    fn id(&self, i: usize) -> usize {
        self.book.notes[i].0 as usize
    }
    /// The notes that are shown, newest first: those whose text holds what is searched.
    fn bars(&self) -> Vec<Bar> {
        let f = &self.fonts;
        let find = self.search.trim().to_lowercase();
        // (a note just begun is not in the list until it says something)
        let begun = match self.page {
            Page::Edit(i) if self.book.notes[i].2.is_empty() => Some(i),
            _ => None,
        };
        let mut order: Vec<usize> = (0..self.book.notes.len())
            .filter(|&i| Some(i) != begun && (find.is_empty() || self.book.notes[i].2.to_lowercase().contains(&find)))
            .collect();
        order.sort_by_key(|&i| std::cmp::Reverse(self.book.notes[i].1));
        let caption = parts::caption_style();
        let inner = FULL - 2.0 * layout::PAD_LG;
        let studio = studio_on();
        order
            .into_iter()
            .map(|index| {
                let (made, _, text) = &self.book.notes[index];
                let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
                let lines = rest.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty());
                let rest = lines.fold(String::new(), |all, l| match all.chars().next_back() {
                    None => l,
                    // (a list is one with commas: "Milk, Bread")
                    Some(c) if c.is_alphanumeric() => format!("{all}, {l}"),
                    _ => format!("{all} {l}"),
                });
                if studio {
                    // one line under the name, cut where it runs out of room; a note of one line has a lower row
                    let more = if rest.is_empty() { Vec::new() } else { vec![f.fit(p::body(), &rest, kit::LINE_END - st::COLUMN)] };
                    let height = if more.is_empty() { st::LINE_H } else { st::ROW_H };
                    return Bar { index, first: if first.trim().is_empty() { "Empty".into() } else { first.to_string() }, day: when(*made), height, more };
                }
                let mut more = if rest.is_empty() { Vec::new() } else { parts::wrap(f, caption, &rest, inner) };
                if more.len() > MORE_LINES {
                    let tail = more.split_off(MORE_LINES - 1).join(" ");
                    more.push(f.fit(caption, &tail, inner));
                }
                let under = if more.is_empty() { 0.0 } else { space::S4 + more.len() as f32 * caption.line };
                Bar {
                    index,
                    first: if first.trim().is_empty() { "Empty".into() } else { first.to_string() },
                    day: when(*made),
                    height: 2.0 * layout::PAD + fp::t().heading.line + under,
                    more,
                }
            })
            .collect()
    }

    /// How high the list is with what stands under it in its window.
    fn list_height(bars: &[Bar]) -> f32 {
        let rows: f32 = bars.iter().map(|b| b.height).sum();
        rows + bars.len().saturating_sub(1) as f32 * layout::SEAM + space::S24 + layout::STACK_LG
    }

    /// How far the list can be scrolled, and how far the note in hand.
    fn most_scroll(&self) -> f32 {
        let (top, foot) = self.frame(self.typing && self.page == Page::List).window;
        let up: f32 = self.swipe.ups().map(|u| u.1).sum();
        (Self::list_height(&self.bars()) - up - (foot - top)).max(0.0)
    }

    /// The window of what scrolls on this page, and how far it scrolls at most.
    fn flow_range(&self) -> (f32, f32) {
        match self.page {
            Page::List => {
                let (top, foot) = self.frame(self.typing).window;
                (foot - top, self.most_scroll())
            }
            Page::Edit(_) => {
                let (_, top, foot) = page(self.up());
                (foot - top, self.most_text_scroll())
            }
        }
    }

    /// The page takes where the moving list stands now.
    fn take_flow(&mut self) {
        let at = self.flow.offset();
        match self.page {
            Page::List => self.scroll = at,
            Page::Edit(_) => self.text_scroll = at,
        }
    }

    fn most_text_scroll(&self) -> f32 {
        let (_, top, foot) = page(self.up());
        (self.lines.len() as f32 * note_style().line - (foot - top)).max(0.0)
    }

    fn draw_bar(&self, cv: &mut Canvas, bar: &Bar, y: f32) {
        let (f, bx) = (&self.fonts, fp::b());
        let (heading, fine, caption) = (fp::t().heading, fp::t().fine, parts::caption_style());
        let held = self.pressed == Some(Press::Bar(bar.index));
        fp::plate(cv, fp::bounds(layout::MARGIN, y, FULL, bar.height), if held { bx.key_pressed } else { bx.key });
        let (left, right) = (layout::MARGIN + layout::PAD_LG, layout::MARGIN + FULL - layout::PAD_LG);
        let top = y + layout::PAD;
        // the first line is the note's name; beside it, on the same baseline, the day it was made
        let room = right - left - space::S12 - f.width(fine, &bar.day);
        f.label(cv, heading, &f.fit(heading, &bar.first, room), left, top, bx.ink_1);
        f.label_end(cv, fine, &bar.day, right, top + baseline(f, heading) - baseline(f, fine), bx.ink_2);
        // under them how the note goes on
        for (n, line) in bar.more.iter().enumerate() {
            f.label(cv, caption, line, left, top + heading.line + space::S4 + n as f32 * caption.line, bx.ink_2);
        }
    }

    /// A note's row in Studio: its name and, at its end, the day; under them how it goes on.
    fn draw_row(&self, cv: &mut Canvas, bar: &Bar, y: f32) {
        let f = &self.fonts;
        kit::tile(cv, [st::EDGE, y, kit::W, bar.height], st::pressed_fill(st::TILE, st::PRESSED, self.tone(Press::Bar(bar.index))));
        let day = f.width(p::body(), &bar.day);
        let top = y + ((bar.height - 20.0 * (1 + bar.more.len()) as f32) / 2.0).round();
        kit::lines(cv, f, [top, 20.0], st::COLUMN, kit::LINE_END - day - st::BESIDE - st::COLUMN, &[(&bar.first, p::INK)]);
        f.label(cv, p::body(), &bar.day, kit::LINE_END - day, top, p::SOFT_TILE);
        for line in &bar.more {
            f.label(cv, p::body(), line, st::COLUMN, top + 20.0, p::SOFT_TILE);
        }
    }

    /// The first screen in Studio: its name, the search, every note as a row, and at the foot the key that makes one.
    fn draw_shelf(&mut self, cv: &mut Canvas, typing: bool) {
        cv.in_the_dark(fp::look::exchanged());
        self.hits.clear();
        let at = self.frame(typing);
        let up = keyboard_height(self.up());
        // (on whole device pixels, its words moved with it)
        let off = fp::snap(self.scroll);
        // what scrolls goes softly out of sight under the time, and over the key or the keyboard at the foot
        let (bar, low) = (at.key.1.min(H - up), if up > 0.0 { H - up } else { H });
        let soft = fp::edges::Page::new().head(fp::edges::TIME, off).foot_to(bar, low, self.most_scroll() - off).under(cv);
        st::page(cv);
        let clip = cv.clip();
        let shown = fp::bounds(0.0, 0.0, W, low);
        let window = fp::bounds(0.0, 0.0, W, at.window.1);
        cv.set_clip(clip.intersect(shown));
        let bars = self.bars();
        self.swipe.between(fp::edges::TIME, at.window.1);
        self.swipe.scrolled(off);
        cv.shifted(-fp::px(off), |cv| {
            kit::name(cv, &self.fonts, "Notes", 0.0, st::NAME_TOP - off);
            kit::field(cv, &self.fonts, [st::EDGE, at.search - off, kit::W], "search", "Search notes", &self.search, if typing { kit::Writes::Field } else { kit::Writes::NO });
            let mut y = at.window.0 - off;
            for bar in &bars {
                let plate = kit::place([st::EDGE, y, kit::W, bar.height]);
                // (one that goes under the edge, or comes out again, and what stands under it: that has come up by so much, its words with it)
                let (there, up) = self.swipe.row(self.id(bar.index), plate, bar.height + st::GAP);
                if there && plate.touches(shown) {
                    self.draw_row(cv, bar, y);
                }
                if there && plate.touches(window) {
                    self.hits.push((bar.index, plate.intersect(window)));
                }
                y += bar.height + st::GAP - up;
                cv.shift_by(-fp::px(up));
            }
            // (the words that say so come as the last one goes)
            let there = match &bars[..] { [] => 1.0, [bar] => self.swipe.clears(self.id(bar.index)), _ => 0.0 };
            if there > 0.0 {
                kit::empty_comes(cv, &self.fonts, if self.search.trim().is_empty() { "No notes yet" } else { "Nothing found" }, 0.0, at.window.0 - off, there);
            }
        });
        self.swipe.draw(cv);
        cv.set_clip(clip);
        soft.lay(cv);
        self.swipe.edge(cv);
        let (kx, ky, kw, _) = at.key;
        if up < H - ky {
            p::key(cv, &self.fonts, [kx, ky, kw], st::FOOT_CORNER, &Says::icon("New note", "plus"), Look::DARK, self.stands(Press::New), 0.0);
        }
    }

    /// The first screen. `typing`: one writes in the search field and the keyboard is up.
    fn draw_list(&mut self, cv: &mut Canvas, typing: bool) {
        if studio_on() {
            return self.draw_shelf(cv, typing);
        }
        parts::ground(cv);
        self.hits.clear();
        let at = self.frame(typing);
        // the list stands at its offset on whole device pixels, its words moved with it
        // (diag-look: they stepped a logical pixel at a time against their bars)
        let off = fp::snap(self.scroll);
        parts::title(cv, &self.fonts, "Notes", false);
        parts::search(cv, &self.fonts, layout::MARGIN, at.search, FULL, "Search notes", &self.search, typing);
        let (top, foot) = at.window;
        let window = fp::bounds(layout::MARGIN, top, FULL, foot - top);
        let clip = cv.clip();
        cv.set_clip(clip.intersect(window));
        let bars = self.bars();
        self.swipe.between(top, foot);
        self.swipe.scrolled(off);
        let mut y = top - off;
        cv.shifted(-fp::px(off), |cv| {
            for bar in &bars {
                let plate = fp::bounds(layout::MARGIN, y, FULL, bar.height);
                let (there, up) = self.swipe.row(self.id(bar.index), plate, bar.height + layout::SEAM);
                if there && plate.touches(window) {
                    self.draw_bar(cv, bar, y);
                    self.hits.push((bar.index, plate.intersect(window)));
                }
                y += bar.height + layout::SEAM - up;
                cv.shift_by(-fp::px(up));
            }
        });
        if bars.is_empty() {
            // nothing here: one line, on the ground (round 17)
            let style = fp::t().readout_sm;
            let mut line = top;
            for part in parts::wrap(&self.fonts, style, "No notes", FULL - 2.0 * layout::PAD) {
                self.fonts.label(cv, style, &part, layout::MARGIN + layout::PAD, line, fp::g().ink_1);
                line += style.line;
            }
        }
        // (one that is pushed goes to the glass's edge, over the margin)
        cv.set_clip(clip.intersect(fp::bounds(0.0, top, W, foot - top)));
        self.swipe.draw(cv);
        self.swipe.edge(cv);
        // what scrolls is cut round where the window cuts it, and by nothing else (round 27:
        // no blurred edge inside an application)
        let half = (foot - top) / 2.0;
        if self.scroll > 0.0 {
            cv.set_clip(clip.intersect(fp::bounds(layout::MARGIN, top, FULL, half)));
            parts::round_window(cv, layout::MARGIN, top, FULL, foot - top);
        }
        if y - layout::SEAM > foot {
            cv.set_clip(clip.intersect(fp::bounds(layout::MARGIN, top + half, FULL, foot - top - half)));
            parts::round_window(cv, layout::MARGIN, top, FULL, foot - top);
        }
        cv.set_clip(clip);
        parts::large_key_moving(cv, &self.fonts, at.key, "New note", "plus", Tone::Strong, self.pressed == Some(Press::New), self.travel(Press::New));
    }

    // ------------------------------------------------------------ one note

    fn relay(&mut self) {
        self.lines = match self.page {
            Page::Edit(i) => lay(&self.fonts, note_style(), &self.book.notes[i].2, written()),
            Page::List => Vec::new(),
        };
    }

    /// The line one writes in stays in view, and the note where it is if that is seen already.
    fn follow(&mut self) {
        if !matches!(self.page, Page::Edit(_)) {
            return;
        }
        // (the keyboard is on its way: it will be there with that)
        if self.keys.moving() {
            return self.room.sends(self.text_scroll, self.text_stands(if self.typing { 1.0 } else { 0.0 }), &self.keys);
        }
        self.text_scroll = self.text_stands(self.up());
        if !self.flow.tracking() {
            self.flow.set(self.text_scroll);
        }
    }
    /// Where the text stands with the keyboard `up`: the line one writes in is seen, and it goes no further than it has to.
    fn text_stands(&self, up: f32) -> f32 {
        let Page::Edit(i) = self.page else { return self.text_scroll };
        let (high, (_, top, foot)) = (note_style().line, page(up));
        let most = (self.lines.len() as f32 * high - (foot - top)).max(0.0);
        if !self.typing {
            return self.text_scroll.clamp(0.0, most);
        }
        let line = self.lines.partition_point(|l| l.0 <= self.body.at(&self.book.notes[i].2)).saturating_sub(1) as f32 * high;
        self.text_scroll.min(line).max(line + high - (foot - top)).clamp(0.0, most)
    }
    /// The note in hand was changed: it is kept as it is now.
    fn written(&mut self, i: usize) {
        self.book.notes[i].1 = violet::time::now_utc();
        self.save();
        self.relay();
        self.follow();
    }

    fn draw_note(&self, cv: &mut Canvas, i: usize, typing: bool) {
        let f = &self.fonts;
        let up = if typing || self.keys.moving() { self.up() } else { 0.0 };
        let ((day, top, foot), off) = (page(up), fp::snap(self.text_scroll));
        let (made, _, text) = &self.book.notes[i];
        if studio_on() {
            // the day it was made and what is written run on to the glass, softly out of sight under the keys at the head and over the keyboard
            cv.in_the_dark(fp::look::exchanged());
            let low = H - keyboard_height(up);
            let soft = fp::edges::Page::new().head(st::HEAD_END, off).foot_to(low, low, if up > 0.0 { self.most_text_scroll() - off } else { 0.0 }).under(cv);
            st::page(cv);
            let clip = cv.clip();
            cv.set_clip(clip.intersect(fp::bounds(0.0, 0.0, W, low)));
            cv.shifted(-fp::px(off), |cv| {
                let made = when(*made);
                let made = if made.ends_with("day") { made.to_lowercase() } else { made };
                kit::group(cv, f, &format!("Made {made}"), 0.0, day - off);
                if text.is_empty() {
                    select::hint(cv, f, note_style(), "Write", column(), top - off, written(), p::FAINT);
                }
                select::parts(cv, f, note_style(), text, &self.lines, column(), top - off, written(), p::INK);
            });
            cv.set_clip(clip);
            soft.lay(cv);
            kit::head_key(cv, kit::KEY_LEFT, "left", self.stands(Press::Back));
            kit::head_key(cv, kit::KEY_RIGHT, "bin", self.stands(Press::Trash));
            return;
        }
        parts::ground(cv);
        f.label(cv, fp::t().fine, &format!("made {}", when(*made).to_lowercase()), layout::INSET, day, fp::g().ink_2);
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(0.0, top, W, foot - top)));
        // the text stands at its offset on whole device pixels, its lines moved with it. (No line round the field: the caret alone says where one writes, `body`)
        cv.shifted(-fp::px(off), |cv| {
            if text.is_empty() {
                select::hint(cv, f, note_style(), "Write", column(), top - off, written(), fp::g().ink_4);
            }
            select::parts(cv, f, note_style(), text, &self.lines, column(), top - off, written(), fp::g().ink_1);
        });
        cv.set_clip(clip);
        parts::back_moving(cv, self.pressed == Some(Press::Back), self.travel(Press::Back));
        let (x, y, _) = trash_key();
        parts::square_key_moving(cv, x, y, "trash", self.pressed == Some(Press::Trash), self.travel(Press::Trash));
    }

    // ------------------------------------------------------------ the notice

    /// The notice (`parts::notice`, round 18): a box in the tone of a pressed box, the words,
    /// and a key when something can be had back. Returns the plate and the key, in logical
    /// pixels: (x, y, width, height) each.
    fn notice_boxes(&self) -> Option<((f32, f32, f32, f32), Option<(f32, f32, f32, f32)>)> {
        let notice = self.notice.as_ref()?;
        let (words, key) = self.notice_words()?;
        let rest = parts::NOTICE_TOP;
        // it drops in from above the screen and leaves the same way
        let y = rest - (1.0 - notice.drop.value) * (rest + parts::NOTICE_HIGH);
        Some(parts::notice_frames(&self.fonts, words, "", key, y))
    }

    fn notice_words(&self) -> Option<(&'static str, Option<&'static str>)> {
        Some(match self.notice.as_ref()?.said {
            Said::Deleted(..) => ("Note deleted", Some("Undo")),
            Said::Failed => ("Couldn’t save this change", None),
        })
    }

    fn draw_notice(&self, cv: &mut Canvas) {
        let (Some(((_, y, _, _), _)), Some((words, key))) = (self.notice_boxes(), self.notice_words()) else { return };
        parts::notice(cv, &self.fonts, words, "", key, self.pressed == Some(Press::Undo), y);
    }

    fn undo_hit(&self, x: f32, y: f32) -> bool {
        self.notice_boxes().and_then(|(plate, key)| key.map(|_| plate)).is_some_and(|(px, py, pw, ph)| {
            // the whole plate is the target of its one key
            x >= px && x < px + pw && y >= py && y < py + ph.max(size::TARGET)
        })
    }

    // ------------------------------------------------------------ drawing

    fn draw_page(&mut self, cv: &mut Canvas) {
        let fonts = self.fonts.clone();
        for field in [&self.find, &self.body] {
            field.dark(fp::look().settings.dark_appearance());
            if !studio_on() {
                field.on(fp::g().chassis);
            }
        }
        match self.page {
            Page::List => {
                // (the page has the field and the page itself apart)
                let (find, typing) = (std::mem::take(&mut self.find), self.typing);
                let search = self.search.clone();
                find.around(cv, &fonts, &search, |cv| self.draw_list(cv, typing));
                self.find = find;
            }
            Page::Edit(i) => {
                let (_, top, foot) = page(self.up());
                self.body.between(top, foot);
                self.body.around(cv, &fonts, &self.book.notes[i].2, |cv| self.draw_note(cv, i, self.typing));
            }
        }
        if self.typing || self.keys.moving() {
            self.draw_keys(cv);
        } else {
            fp::home_indicator(cv);
        }
    }
    fn draw_keys(&self, cv: &mut Canvas) {
        if studio_on() { self.keys.draw_grey(cv, &self.legacy) } else { self.keys.draw(cv, &self.legacy) }
    }

    /// Start the keyboard's rise or fall the moment the field is taken or left (also from
    /// draw, so the first frame never shows it standing before it rises).
    fn sync_keyboard(&mut self) -> bool {
        if self.typing == self.kb_on {
            return false;
        }
        if self.typing { self.keys.show() } else { self.keys.hide() }
        self.kb_on = self.typing;
        self.find.awake(self.typing && self.page == Page::List);
        self.body.awake(self.typing && self.page != Page::List);
        // (what is written makes room with it, and has its place again with it)
        if !self.flow.moving() {
            self.follow();
        }
        true
    }

    /// While only the keyboard moves (it rises or falls, and the key and the foot of the
    /// list or the note follow it), only the part of the screen from the highest foot of this
    /// frame and the last one down to the bottom changes: that part is drawn and shown, not
    /// the whole screen. None: draw everything.
    fn keyboard_damage(&mut self) -> Option<violet::Rect> {
        let foot = match self.page {
            Page::List => self.frame(self.typing).window.1,
            Page::Edit(_) => page(self.up()).2,
        };
        let was = self.drawn_foot.replace(foot);
        let alone = self.keys.moving() && !self.find.moving() && !self.body.moving() && self.pane.is_none() && self.notice.is_none() && !self.swipe.animating() && !self.flow.moving() && !self.room.goes() && self.down.is_none() && !self.presses.moving();
        let was = was.filter(|_| alone)?;
        // (from a little above, for the caret and the last line's descenders)
        let top = fp::px(was.min(foot) - note_style().line - if studio_on() { fp::edges::BEFORE } else { 0.0 }).max(0);
        Some(violet::Rect::new(0, top, violet::W as i32, violet::H as i32))
    }

    fn draw(&mut self, cv: &mut Canvas) {
        self.sync_keyboard();
        self.aim_key();
        if self.pressed.is_none() {
            // a key let go on a screen that has gone (New note, Back, Trash) comes back there
            // too, so it is not still down when that screen is seen again
            self.presses.let_go();
        }
        if let Some(at) = self.pane.as_ref().map(|p| fp::px(p.at.value).max(0) as f32) {
            // the list, and over it the note as far as it is out, as everywhere on the phone
            self.draw_under();
            if let Some(pane) = &self.pane {
                fp::back::lay(&mut cv.px, &pane.shot.px, &self.under.px, at);
            }
        } else {
            self.draw_page(cv);
        }
        self.draw_notice(cv);
    }

    /// The list as it lies under a note, all of it: what is there already is not drawn again.
    fn draw_under(&mut self) {
        self.list_under(true);
    }
    /// While nothing moves: a part of that, so that a finger that draws a note back need not wait
    /// for it. True: there may be more of it to draw.
    fn draw_ahead(&mut self) -> bool {
        matches!(self.page, Page::Edit(_)) && self.pane.is_none() && self.down.is_none() && !self.keys.moving() && self.list_under(false)
    }
    fn list_under(&mut self, all: bool) -> bool {
        let looks = self.list_looks();
        let (mut under, mut ready) = (std::mem::replace(&mut self.under, Canvas::new(0, 0)), std::mem::take(&mut self.ready));
        if under.w == 0 {
            under = Canvas::new(violet::W, violet::H);
        }
        if looks.is_none() {
            // (something on it moves: every picture of it is another)
            ready.gone();
        }
        let draw = |cv: &mut Canvas| {
            // (as one finds it: the note's keyboard goes with the note, and its own is down)
            let up = (std::mem::take(&mut self.typing), std::mem::replace(&mut self.keys, keyboard("search")));
            self.draw_list(cv, false);
            (self.typing, self.keys) = up;
            fp::home_indicator(cv);
        };
        let drawn = if all { ready.whole(&mut under, looks.unwrap_or(0), draw) } else { ready.more(&mut under, looks.unwrap_or(0), draw) };
        (self.under, self.ready) = (under, ready);
        drawn
    }
    /// All that says how the list looks under a note. None: something on it moves.
    fn list_looks(&self) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        if self.swipe.engaged() {
            return None;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (fp::px(self.scroll), &self.search, self.pressed.filter(|p| matches!(p, Press::Bar(_) | Press::New)), violet::time::now_utc().div_euclid(86400)).hash(&mut h);
        (self.tone(Press::New).to_bits(), self.travel(Press::New).to_bits(), self.swipe.due().is_some()).hash(&mut h);
        // (a note that says nothing yet is not in it: `bars`)
        for (i, note) in self.book.notes.iter().enumerate().filter(|(i, n)| !(self.page == Page::Edit(*i) && n.2.is_empty())) {
            (i, note).hash(&mut h);
        }
        Some(h.finish())
    }

    /// The note as it stands, for the pane that carries it.
    fn shot(&self, i: usize, typing: bool) -> Canvas {
        let mut shot = Canvas::new(violet::W, violet::H);
        self.shot_into(&mut shot, i, typing);
        shot
    }

    /// The same, into a canvas already made (the edge's spare, so the first frame of a
    /// back-swipe neither allocates nor draws the note).
    fn shot_into(&self, shot: &mut Canvas, i: usize, typing: bool) {
        // (its words as they stand, with nothing over them)
        self.body.bare(&self.book.notes[i].2, || self.draw_note(shot, i, typing));
        if typing {
            self.draw_keys(shot);
        } else {
            fp::home_indicator(shot);
        }
    }

    // ------------------------------------------------------------ moving between the two

    /// Open a note: it arrives from the right. One that is there to be written in has its keyboard with it, standing on the page as it does when that goes again. (It rose once the page was there, ten pictures later: the audit of 28 December.)
    fn open(&mut self, i: usize) {
        let (made, n) = (self.book.notes[i].0, self.book.notes.len());
        self.takes_leave();
        // (one that was on its way out may have stood before it)
        let Some(i) = Some(i).filter(|_| self.book.notes.len() == n).or_else(|| self.book.notes.iter().position(|n| n.0 == made)) else { return };
        self.page = Page::Edit(i);
        self.typing = false;
        self.pressed = None;
        self.text_scroll = 0.0;
        self.body.clear();
        self.keys = keyboard("return");
        if self.writes(i) {
            (self.typing, self.kb_on) = (true, true);
            self.keys.stand();
            // (with the words over it that a beginning has: the first turn wakes them, the next one says them)
            self.keys.sees("", None);
            (0..2).for_each(|_| _ = self.keys.tick());
        }
        self.relay();
        let mut shot = self.spare.take().unwrap_or_else(|| Canvas::new(violet::W, violet::H));
        self.shot_into(&mut shot, i, self.typing);
        let mut at = Glide::at(W);
        at.to(0.0, true, 0.0, violet::frame::time());
        self.pane = Some(Pane { shot, at, way: Way::In });
    }

    /// Whether note `i` is opened to be written in: a new one. (In the looks before Studio every one is.)
    fn writes(&self, i: usize) -> bool {
        self.book.notes[i].2.is_empty() || !studio_on()
    }
    fn write_new(&mut self) {
        let now = violet::time::now_utc();
        self.book.notes.push((now, now, String::new()));
        self.search.clear();
        self.find.clear();
        self.open(self.book.notes.len() - 1);
    }

    /// Leave the note for the list. It leaves to the right.
    fn close(&mut self) {
        self.close_at(0.0, violet::frame::time());
    }
    /// The same with the speed of the finger that drew it back, as of the picture it was seen in
    /// last; it goes over the glass's edge at a pace and is gone there. A note left empty is thrown away.
    fn close_at(&mut self, velocity: f32, since: Instant) {
        let Page::Edit(i) = self.page else { return };
        let mut pane = self.pane.take().unwrap_or_else(|| {
            let shot = self.shot(i, self.typing);
            Pane { shot, at: Glide::at(0.0), way: Way::Out }
        });
        pane.way = Way::Out;
        self.back.none();
        pane.at.leave(W, velocity, since);
        if self.book.notes[i].2.trim().is_empty() {
            self.book.notes.remove(i);
        }
        self.save();
        self.page = Page::List;
        self.typing = false;
        self.pressed = None;
        self.text_scroll = 0.0;
        // (the note's keyboard goes with its picture: none goes down over the list when that is there)
        // Save learned words before replacing the editor keyboard. The captured pane
        // already owns the animation, so sync_keyboard won't hide this instance.
        if self.kb_on {
            self.keys.hide();
        }
        (self.keys, self.kb_on) = (keyboard("search"), false);
        self.relay();
        self.scroll = self.scroll.min(self.most_scroll());
        self.pane = Some(pane);
    }

    /// The delete key of a note: the note leaves, is deleted, and can be had back.
    fn delete_open(&mut self) {
        let Page::Edit(i) = self.page else { return };
        let (made, empty) = (self.book.notes[i].0, self.book.notes[i].2.trim().is_empty());
        self.close();
        if !empty && studio_on() {
            self.binned = Some(made);
        } else if !empty {
            self.erase(i);
        }
    }
    /// Its row goes into the edge, which keeps it for a while, as if it had been pushed there.
    fn bin_goes(&mut self, made: i64) {
        let Some(i) = self.book.notes.iter().position(|n| n.0 == made) else { return };
        // (it has to be seen: changed a moment ago it is the first one)
        let mut y = ROWS;
        for bar in self.bars().iter().take_while(|b| b.index != i) {
            y += bar.height + st::GAP;
        }
        let (foot, high) = (self.frame(false).window.1, st::ROW_H);
        self.scroll = self.scroll.max(y + high + st::GAP - foot).min(y - ROWS).clamp(0.0, self.most_scroll());
        self.swipe.sends(self.id(i), kit::place([st::EDGE, y - fp::snap(self.scroll), kit::W, self.bars().iter().find(|b| b.index == i).map_or(high, |b| b.height)]));
    }

    // ------------------------------------------------------------ time

    /// Move what is moving, once for every picture. True when the screen needs drawing.
    fn step(&mut self) -> bool {
        // everything is brought to the instant of the frame to be drawn, on the panel's grid
        // (diag-perf M1), not to the moment the loop woke
        let now = violet::frame::time();
        let mut dirty = false;
        if let Some((pane, at)) = self.pane.as_mut().zip(self.back.picture(now)) {
            // (a finger has it: it is where that was at this picture's own moment)
            pane.at.set(at / fp::SCALE);
            dirty = true;
        }
        if self.swipe.animating() || self.swipe.due().is_some_and(|at| now >= at) {
            self.step_taken();
            dirty = true;
        }
        let mut landed = None;
        if let Some(pane) = self.pane.as_mut().filter(|_| !self.back.has()) {
            pane.at.advance(now);
            dirty = true;
            if !pane.at.moving() {
                landed = Some(pane.way);
            }
        }
        if let Some(way) = landed {
            if let Some(pane) = self.pane.take() {
                self.spare = Some(pane.shot);
            }
            // (its keyboard has come with it: now it is the glass's)
            if way == Way::In && self.typing {
                self.find.awake(false);
                self.body.awake(true);
                self.follow();
            }
            if let (Way::Out, Some(made)) = (way, self.binned.take()) {
                self.bin_goes(made);
            }
        }
        // the keyboard rises and falls by itself; the key and the layers that end at it follow
        dirty |= self.sync_keyboard();
        // (by itself, or with the finger that scrolls it)
        if self.flow.moving() {
            self.flow.step(now);
            self.take_flow();
            dirty = true;
        }
        if self.keys.moving() {
            self.keys.advance(now);
            // (a finger that scrolls has the text)
            if self.flow.moving() || self.flow.tracking() || self.down.as_ref().is_some_and(|d| d.scrolling) {
                self.room.stops();
            }
            if let Some(at) = self.room.now(&self.keys) {
                self.text_scroll = at;
                self.flow.set(at);
            }
            dirty = true;
        }
        if let Some(notice) = self.notice.as_mut() {
            if !notice.leaving && notice.since.elapsed() >= NOTICE {
                notice.leaving = true;
                notice.drop.to(0.0, false, 0.0, now);
            }
            if notice.drop.moving() {
                notice.drop.advance(now);
                dirty = true;
            }
            if notice.leaving && !notice.drop.moving() {
                self.notice = None;
                dirty = true;
            }
        }
        dirty |= self.keys_turn();
        dirty |= self.write();
        // a key on its way down or back (drawn where its spring has it)
        dirty |= self.presses.moving();
        dirty
    }

    /// One turn for the keyboard: a key that is held, the words over the keys, its menu. True when it is to be drawn again.
    fn keys_turn(&mut self) -> bool {
        if !self.typing {
            return false;
        }
        let (keys, redraw) = self.keys.tick();
        let typed = !keys.is_empty();
        for key in keys {
            self.input(key);
        }
        redraw || typed
    }

    /// One turn for what is written: the caret, and what is taken. True when it is to be drawn again.
    fn write(&mut self) -> bool {
        if self.pane.is_some() {
            return false;
        }
        let (field, text) = self.in_hand();
        let moves = field.step(text, &self.keys);
        let (took, runs) = (field.took(), field.runs());
        if took {
            self.lets_go_of_finger();
        }
        // at an edge of what is seen a long note runs on under the finger that takes a part of it
        if let (true, Page::Edit(i)) = (runs != 0.0, self.page) {
            let (view, most) = self.flow_range();
            self.flow.resize(view, most);
            if self.flow.run(runs / 60.0) {
                self.take_flow();
                self.body.again(&self.book.notes[i].2);
            }
        }
        moves || took || runs != 0.0
    }
    /// What one writes in on the page in view.
    fn in_hand(&self) -> (&Field, &str) {
        match self.page {
            Page::List => (&self.find, &self.search),
            Page::Edit(i) => (&self.body, &self.book.notes[i].2),
        }
    }
    /// Where only the caret is another one than was drawn, as it goes and comes.
    fn blinks(&self) -> Vec<Rect> {
        let (field, text) = self.in_hand();
        if self.pane.is_some() || !self.typing { Vec::new() } else { field.lives(text) }
    }
    /// The page lets go of the finger that is down: the words have it.
    fn lets_go_of_finger(&mut self) {
        (self.down, self.pressed) = (None, None);
        self.back.none();
        self.flow.cancel(Instant::now());
    }
    /// A finger on what is written, in the note or in the search. True: it is the words'.
    fn words_have(&mut self, kind: u16, x: f32, y: f32) -> bool {
        let did = match self.page {
            Page::Edit(i) => self.body.touch(&mut self.book.notes[i].2, kind, x, y),
            Page::List if self.typing => self.find.touch(&mut self.search, kind, x, y),
            // (a search nobody writes in is a key: it brings the keyboard)
            Page::List => None,
        };
        let Some(did) = did else { return false };
        self.lets_go_of_finger();
        match (did, self.page) {
            (select::Did::Caret(_), _) => {
                self.typing = true;
                self.follow();
            }
            (select::Did::Put { .. }, Page::Edit(i)) => self.written(i),
            (select::Did::Put { .. }, Page::List) => self.scroll = 0.0,
            _ => {}
        }
        true
    }

    /// How long nothing needs doing. None: until something is touched. Zero while something
    /// moves: the loop then draws when the next frame is due (`frame::due`, asked once a frame).
    fn wait(&self) -> Option<Duration> {
        let moving = self.swipe.animating()
            || self.keys.moving()
            || self.flow.moving()
            || self.typing != self.kb_on
            || (self.pane.is_some() && !self.back.has())
            || self.back.wants()
            || self.notice.as_ref().is_some_and(|n| n.drop.moving())
            || self.pane.is_none() && (self.in_hand().0.moving() || self.in_hand().0.runs() != 0.0)
            || self.presses.moving();
        if moving {
            return Some(Duration::ZERO);
        }
        let now = Instant::now();
        let notice = self.notice.as_ref().filter(|n| !n.leaving).map(|n| (n.since + NOTICE).saturating_duration_since(now));
        let keys = self.keys.next_tick().filter(|_| self.typing).map(|at| at.saturating_duration_since(now));
        let taken = self.swipe.due().map(|at| at.saturating_duration_since(now));
        // (a finger that stays on the words, and the caret as it goes and comes)
        let words = if self.typing { Some(self.in_hand().0.wait()) } else { self.in_hand().0.due() };
        [notice, keys, taken, words].into_iter().flatten().min()
    }

    // ------------------------------------------------------------ keys

    fn input(&mut self, k: Key) {
        if self.keys.emoji_search_input(k) { return; }
        match self.page {
            Page::Edit(i) => {
                // (return goes on in a new line, wherever one writes)
                let k = if k == Key::Go { Key::Typed('\n') } else { k };
                if self.body.press(&mut self.keys, k, &mut self.book.notes[i].2, NOTE_MAX) {
                    self.written(i);
                }
            }
            Page::List => {
                if k == Key::Go {
                    self.typing = false
                } else {
                    self.find.press(&mut self.keys, k, &mut self.search, SEARCH_MAX);
                    self.swipe.forgets();
                }
                self.scroll = 0.0;
            }
        }
    }

    // ------------------------------------------------------------ touch

    fn press_at(&self, x: f32, y: f32) -> Option<Press> {
        if self.undo_hit(x, y) {
            return Some(Press::Undo);
        }
        match self.page {
            Page::List => {
                let (kx, ky, kw, kh) = self.frame(self.typing).key;
                if x >= kx && x < kx + kw && y >= ky && y < ky + kh {
                    return Some(Press::New);
                }
                self.hits.iter().find(|(_, r)| r.contains(fp::px(x), fp::px(y))).map(|(i, _)| Press::Bar(*i))
            }
            Page::Edit(_) if back_hit(x, y) => Some(Press::Back),
            Page::Edit(_) if trash_hit(x, y) => Some(Press::Trash),
            Page::Edit(_) => None,
        }
    }

    /// A touch that stayed where it fell: `what` was under it when it came down.
    fn tap(&mut self, what: Option<Press>, x: f32, y: f32) {
        match what {
            Some(Press::Undo) => self.undo(),
            Some(Press::New) => {
                // notes.js: a new note is felt as it is made
                fp::feel::haptic("press");
                self.write_new()
            }
            Some(Press::Bar(i)) => self.open(i),
            Some(Press::Back) => self.close(),
            Some(Press::Trash) => self.delete_open(),
            None if self.page == Page::List => {
                let field = self.frame(self.typing).search - if studio_on() { fp::snap(self.scroll) } else { 0.0 };
                if y >= field && y < field + field_h() {
                    let clear = if studio_on() { kit::clears(st::EDGE, kit::W, x) } else { parts::search_clear_hit(x, layout::MARGIN, FULL) };
                    if !self.search.is_empty() && clear {
                        self.search.clear();
                        self.find.clear();
                        self.swipe.forgets();
                    }
                    if !self.typing {
                        self.keys = keyboard("search");
                    }
                    self.typing = true;
                } else {
                    // a touch beside the field ends it
                    self.typing = false;
                }
                self.scroll = self.scroll.min(self.most_scroll());
            }
            // a touch beside what is written in the note: one writes on at its end (on it: `words_have`)
            None => {
                self.body.at_end();
                self.typing = true;
                self.follow();
            }
        }
    }


    /// A touch. True when the screen needs drawing.
    fn touch(&mut self, kind: u16, px: i32, py: i32) -> bool {
        use device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
        // A note on its way is never landed by a touch (os/pane.js): it glides on, and the
        // touch is answered by the page it is going to. A finger on its grip, the strip at its
        // left edge (a tenth of the width, 36 px: fp::back::edge), catches it where it is; the
        // finger then carries it, and lets it go with its own speed. (Only a note arriving or coming back: one leaving is the list's.)
        let stamp = fp::scroll::stamp(self.stamp, Instant::now());
        if kind == TOUCH_DOWN {
            self.spare_ready = false;
            let (x, y) = (px as f32 / fp::SCALE, py as f32 / fp::SCALE);
            self.lets_go_of_pane();
            if let (Some(pane), Page::Edit(_)) = (self.pane.as_mut(), self.page) {
                if pane.way != Way::Out && y >= TOP && x >= pane.at.value && x < pane.at.value + fp::back::edge() {
                    pane.at.set(pane.at.value);
                    self.back = Swipe::caught(x, y, stamp, pane.at.value * fp::SCALE);
                    self.pressed = None;
                    self.down = Some(Down { x, y, scroll: self.text_scroll, moved: false, scrolling: false });
                    return true;
                }
            }
        }
        if !self.typing {
            self.on_keys = false;
        }
        // a touch that begins on the keyboard is the keyboard's until it lifts
        if self.typing && self.pane.is_none() && (self.on_keys || (kind == TOUCH_DOWN && py >= keyboard::TOP)) {
            self.on_keys = kind != TOUCH_UP;
            let context = { let (field, text) = self.in_hand(); field.before(text).to_string() };
            let typed = self.keys.touch(kind, px, py, &context);
            // (a finger that only rests there changes nothing one could see)
            let seen = !typed.is_empty() || !self.keys.is_drawn();
            for key in typed {
                self.input(key);
            }
            return seen;
        }
        let (x, y) = (px as f32 / fp::SCALE, py as f32 / fp::SCALE);
        if self.pane.is_none() && !self.swipe.has_finger() && self.words_have(kind, x, y) {
            return true;
        }
        match kind {
            TOUCH_DOWN => {
                // (what the edge keeps is over everything in the list)
                if self.page == Page::List && self.pane.is_none() && self.swipe.grabs(px, py, stamp) {
                    self.pressed = None;
                    self.down = None;
                    return true;
                }
                self.pressed = self.press_at(x, y);
                // (a note goes back from anywhere on it, as every page on the phone: from its left edge at once, further in when the finger clearly goes across, `fp::back::means`)
                let goes = matches!(self.page, Page::Edit(_)) && y >= TOP;
                let edge = goes && x < fp::back::edge();
                let scroll = if self.page == Page::List { self.scroll } else { self.text_scroll };
                // a list that is still moving is caught where it is; that touch presses nothing
                let (view, most) = self.flow_range();
                self.flow.resize(view, most);
                if !self.flow.moving() {
                    self.flow.set(scroll);
                }
                let caught = self.flow.down(y, fp::scroll::stamp(self.stamp, Instant::now()), Instant::now());
                self.down = Some(Down { x, y, scroll, moved: caught, scrolling: false });
                if caught {
                    self.pressed = None;
                    return true;
                }
                if goes {
                    self.back = Swipe::down(x, y, stamp);
                }
                // New note (strong) and the square keys of a note are felt as they go down
                if let Some(feel) = key_feel(self.pressed) {
                    fp::feel::haptic(feel);
                }
                if self.page == Page::List && self.pressed != Some(Press::Undo) {
                    let (top, foot) = self.sight();
                    let target = self.hits.iter().find(|(_, r)| y >= top && y < foot && r.contains(px, py));
                    let target = target.map(|(i, r)| (self.id(*i), *r));
                    self.swipe.begin(target, px, py, stamp);
                }
                if let (true, Page::Edit(i), None) = (edge, self.page, self.pane.as_ref()) {
                    // the note the edge may draw back is drawn now, while nothing moves, as it
                    // will look once the drag takes the press away; so is the list, if it is not there yet
                    self.draw_under();
                    let mut spare = self.spare.take().unwrap_or_else(|| Canvas::new(violet::W, violet::H));
                    let pressed = self.pressed.take();
                    self.shot_into(&mut spare, i, self.typing);
                    self.pressed = pressed;
                    self.spare = Some(spare);
                    self.spare_ready = true;
                }
                true
            }
            TOUCH_MOVE => {
                if self.swipe.has_finger() {
                    return self.swipe.follow(px, py, stamp);
                }
                let Some(down) = self.down.as_mut() else { return false };
                let (dx, dy) = (x - down.x, y - down.y);
                if !down.moved && dx.hypot(dy) > gesture::SLOP {
                    down.moved = true;
                    self.pressed = None;
                }
                let (moved, scrolling, began, from) = (down.moved, down.scrolling, down.y, down.scroll);
                // (a note still on its way in is nobody's before it is there)
                if self.back.has() || self.back.may() && self.pane.is_none() {
                    match self.back.moved(x, y, stamp) {
                        // (where it is, the next picture says)
                        Moved::Goes => return true,
                        Moved::Begins => {
                            let Page::Edit(i) = self.page else { return true };
                            self.body.goes(&self.book.notes[i].2);
                            let shot = match (self.spare.take(), std::mem::take(&mut self.spare_ready)) {
                                // drawn on the touch-down: the first frame is only put together
                                (Some(shot), true) => shot,
                                // (a picture from before, a note that landed under the finger: drawn
                                // again as the note stands now)
                                (Some(mut shot), false) => {
                                    self.shot_into(&mut shot, i, self.typing);
                                    shot
                                }
                                (None, _) => self.shot(i, self.typing),
                            };
                            self.pane = Some(Pane { shot, at: Glide::at(0.0), way: Way::Back });
                            return true;
                        }
                        Moved::Not => {}
                    }
                }
                if self.page == Page::List && self.swipe.follow(px, py, stamp) {
                    self.pressed = None;
                    return true;
                }
                if moved && (scrolling || dy.abs() > dx.abs()) {
                    // the list, or a long note, follows the finger
                    let within = match self.page {
                        Page::List => {
                            let (top, foot) = self.sight();
                            began >= top && began < foot
                        }
                        Page::Edit(_) => began >= page(self.up()).1,
                    };
                    if within {
                        if let Some(down) = self.down.as_mut() {
                            down.scrolling = true;
                        }
                        let _ = (from, dy);
                        self.flow.moved(y, fp::scroll::stamp(self.stamp, Instant::now()));
                        self.take_flow();
                    }
                }
                true
            }
            TOUCH_UP => {
                if self.swipe.has_finger() {
                    return self.swipe.release(px, py, stamp);
                }
                let Some(down) = self.down.take() else { return false };
                let held = self.pressed.take();
                if down.scrolling {
                    // let go: the list goes on, or springs back from past an end
                    self.flow.up(fp::scroll::stamp(self.stamp, Instant::now()), Instant::now());
                    self.take_flow();
                }
                if let Some(go) = self.back.up(x, y, stamp, violet::frame::time()) {
                    let Some(pane) = self.pane.as_mut() else { return true };
                    pane.at.set(go.at / fp::SCALE);
                    if go.leaves {
                        // let go far enough: the page goes (pane.js)
                        self.close_at(go.speed, go.since);
                    } else {
                        // (caught on its way in and let go without moving it, it goes on in)
                        if !go.tapped {
                            pane.way = Way::Back;
                        }
                        pane.at.release(0.0, true, go.speed, go.since);
                    }
                    return true;
                }
                let swiped = self.page == Page::List && self.swipe.release(px, py, stamp);
                if !swiped && !down.moved {
                    self.tap(held, x, y);
                }
                true
            }
            _ => false,
        }
    }

    /// The application left the front in the middle of something: let go of it.
    fn let_go(&mut self) {
        self.down = None;
        self.pressed = None;
        // (a key held as it went is at rest when the screen is seen again, not springing up)
        self.presses.clear();
        self.on_keys = false;
        self.keys.cancel();
        self.find.cancel();
        self.body.cancel();
        self.takes_leave();
        self.lets_go_of_pane();
    }
    /// The finger that had the note is gone, wherever it was: the note goes back to its place.
    fn lets_go_of_pane(&mut self) {
        if let Some((pane, go)) = self.pane.as_mut().zip(self.back.lifts(violet::frame::time())) {
            pane.at.set(go.at / fp::SCALE);
            pane.at.to(0.0, true, 0.0, violet::frame::time());
        }
    }
}

fn main() {
    // (white in the light, in the tones of the look that is worn; in the dark every grey for the dark's)
    fp::look::dark_by_exchange();
    fp::look::by_day();
    let mut screen = Screen::open().expect("display");
    let mut cv = screen.canvas();
    let input = violet::events().expect("input");
    let mut notes = match Book::load(BASE) {
        Ok(book) => Notes::new(book, BASE),
        Err(_) => {
            let _ = fs::remove_file(titles_path(BASE));
            let _ = fs::remove_file(note_search::REQUEST);
            parts::ground(&mut cv);
            Typography::load().label(&mut cv, fp::t().body, "Unable to read saved notes", layout::INSET, parts::title_top(false), fp::g().ink_1);
            screen.show_all(&cv);
            for _ in input {}
            return;
        }
    };
    notes.open_requested(Path::new(note_search::REQUEST));
    notes.draw(&mut cv);
    screen.show_all(&cv);
    println!("notes: ready");
    // a frame that is wanted before it is due waits for it: frames are drawn on the panel's
    // grid, once a frame, however fast the events come (perf-4's pattern), and everything is
    // brought to the frame's own instant then, once, not whenever a touch wakes the loop
    let mut dirty = false;
    let mut pending: Option<Duration> = None;
    loop {
        let mut next = match pending.take().or_else(|| notes.wait()) {
            Some(timeout) => match input.recv_timeout(timeout) {
                Ok(e) => Some(e),
                Err(RecvTimeoutError::Timeout) => {
                    // (the keyboard says when it wants its time, and that is always a little ahead: it has it now, or nothing of it would ever move on by itself)
                    dirty |= notes.keys_turn();
                    None
                },
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match input.recv() {
                Ok(e) => Some(e),
                Err(_) => return,
            },
        };
        // handle everything that queued up, then draw once
        while let Some(e) = next {
            if e.kind == device::LIFECYCLE {
                if !e.config_changed() {
                    notes.let_go();
                }
                if e.focus_gained() || e.config_changed() {
                    // a setting of Appearance may have changed, here in front or while another application was
                    if violet::frame::refresh_appearance(&e) {
                        notes.ready.gone();
                        notes.relay();
                        notes.scroll = notes.scroll.min(notes.most_scroll());
                        notes.text_scroll = notes.text_scroll.min(notes.most_text_scroll());
                        if let (Some(_), Page::Edit(i)) = (notes.pane.as_ref(), notes.page) {
                            let shot = notes.shot(i, notes.typing);
                            if let Some(pane) = notes.pane.as_mut() {
                                pane.shot = shot;
                            }
                        }
                    }
                    if e.focus_gained() {
                        notes.open_requested(Path::new(note_search::REQUEST));
                    }
                    dirty = true;
                }
            } else if matches!(e.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP) {
                notes.stamp = e.t_us;
                dirty |= notes.touch(e.kind, e.x, e.y);
            } else if let Some(k) = keyboard::from_event(&e) {
                if notes.typing {
                    notes.input(k);
                    dirty = true;
                }
            }
            next = input.try_recv().ok();
        }
        if !dirty && notes.wait() != Some(Duration::ZERO) {
            // (the caret, as it goes and comes: nothing else is drawn for it)
            for part in notes.blinks() {
                let clip = cv.clip();
                cv.set_clip(part);
                notes.draw(&mut cv);
                cv.set_clip(clip);
                screen.show(&cv, part);
            }
            // (nothing moves: the list under a note is drawn ahead, a part a turn)
            if notes.draw_ahead() {
                pending = Some(Duration::ZERO);
            }
            continue;
        }
        let due = violet::frame::due();
        if !due.is_zero() {
            pending = Some(due);
            continue;
        }
        dirty |= notes.step();
        if std::mem::take(&mut dirty) {
            match notes.keyboard_damage() {
                Some(r) => {
                    let clip = cv.clip();
                    cv.set_clip(r);
                    notes.draw(&mut cv);
                    cv.set_clip(clip);
                    screen.show(&cv, r);
                }
                None => {
                    notes.draw(&mut cv);
                    screen.show_all(&cv);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/live_appearance.rs"]
mod live_appearance;

#[cfg(test)]
mod tests {
    mod comes;
    use super::*;
    use std::sync::{Mutex, MutexGuard};
    use violet::faceplate::look::{settings_from, wear};

    /// The look is one for the whole process: a test that wears one holds this meanwhile.
    static LOOK: Mutex<()> = Mutex::new(());
    fn dressed(pairs: &[(&str, &str)]) -> MutexGuard<'static, ()> {
        let guard = LOOK.lock().unwrap_or_else(|e| e.into_inner());
        wear(settings_from(pairs));
        guard
    }

    /// Notes on a first start, saving into a folder of their own that goes with them.
    struct Fresh(Notes, std::path::PathBuf);
    impl std::ops::Deref for Fresh {
        type Target = Notes;
        fn deref(&self) -> &Notes {
            &self.0
        }
    }
    impl std::ops::DerefMut for Fresh {
        fn deref_mut(&mut self) -> &mut Notes {
            &mut self.0
        }
    }
    impl Drop for Fresh {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.1);
        }
    }

    fn fresh(name: &str) -> Fresh {
        let dir = std::env::temp_dir().join(format!("faceplate-notes-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let base = dir.join("notes").to_string_lossy().into_owned();
        Fresh(Notes::new(Book::load(&base).unwrap(), &base), dir)
    }

    #[test]
    fn no_extra_blank_line_after_punctuation() {
        let _look = dressed(&[]);
        let fonts = Typography::load();
        let style = note_style();
        // Kinsoku hangs the punctuation on the line; no empty line follows.
        let text = "あいうえお。";
        let width = fonts.width(style, "あいう");
        let lines = lay(&fonts, style, text, width);
        assert!(lines.len() > 1, "{lines:?}");
        assert!(lines.iter().all(|&(a, b)| a < b), "empty line in {lines:?}");
        assert_eq!(lines.last().unwrap().1, text.len());
        // A blank line the writer typed stays.
        let lines = lay(&fonts, style, "a.\n\nb", 400.0);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(lines[1].0, lines[1].1);
    }

    #[test]
    fn live_appearance_notes_list() {
        let _look = dressed(&[]);
        let mut notes = fresh("appearance");
        live_appearance::verify("notes", |cv| {
            notes.relay();
            notes.draw(cv);
        });
    }

    #[test]
    fn home_gets_only_first_lines_and_reuses_the_generation_for_body_edits() {
        let _look = dressed(&[]);
        let mut notes = fresh("titles");
        let path = titles_path(&notes.base);
        assert_eq!(note_search::read_index(&path).unwrap().1[0], (0, "Water".into()));
        notes.book.notes = vec![
            (0, 4, "\nbody only".into()),
            (0, 3, "  Élan [*]  \r\nsecret".into()),
            (0, 1, "Map\u{2028}private".into()),
            (0, 2, "first\nsecond".into()),
        ];
        notes.save();
        let published = note_search::read_index(&path).unwrap();
        assert_eq!(published, (1, vec![(1, "Élan [*]".into()), (3, "first".into()), (2, "Map".into())]));
        notes.book.notes[1].2.push_str(" more body");
        notes.save();
        assert_eq!(note_search::read_index(&path).unwrap(), published);
        notes.book.notes[1].2 = "Rename\nsecret".into();
        notes.save();
        assert_eq!(note_search::read_index(&path).unwrap().1[0], (1, "Rename".into()));
        notes.erase(1);
        assert_eq!(note_search::read_index(&path).unwrap().1, [(2, "first".into()), (1, "Map".into())]);
        notes.undo();
        assert_eq!(note_search::read_index(&path).unwrap().1[0], (1, "Rename".into()));
        // A missing or broken projection is rebuilt from the private snapshot.
        fs::write(&path, b"broken").unwrap();
        let _reopened = Notes::new(Book::load(&notes.base).unwrap(), &notes.base);
        assert_eq!(note_search::read_index(&path).unwrap().1[0], (1, "Rename".into()));
    }

    #[test]
    fn home_index_bounds_newest_titles_on_character_boundaries() {
        let _look = dressed(&[]);
        let mut notes = fresh("bounds");
        let count = note_search::MAX_TITLES;
        let long = "水".repeat(100);
        notes.book.notes = (0..=count).map(|i| (0, i as i64, long.clone())).collect();
        notes.save();
        let (_, rows) = note_search::read_index(&titles_path(&notes.base)).unwrap();
        assert_eq!(rows.len(), count);
        assert_eq!(rows[0], (count, "水".repeat(note_search::MAX_TITLE_BYTES / 3)));
        assert_eq!(rows.last().unwrap().0, 1);
    }

    #[test]
    fn home_opens_the_requested_note_once_on_launch_and_again_while_warm() {
        for studio in [false, true] {
            let _look = if studio { dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]) } else { dressed(&[]) };
            home_opens_the_requested_note();
        }
    }
    fn home_opens_the_requested_note() {
        let mut notes = fresh("selection");
        notes.book.notes.push((1, 1, "Radio\nanother body".into()));
        notes.save();
        let request = notes.1.join(".notes-open");
        let mut cold = Notes::new(Book::load(&notes.base).unwrap(), &notes.base);
        fs::write(&request, b"[1,3]").unwrap();
        cold.open_requested(&request);
        assert_eq!(cold.page, Page::Edit(3));
        // (where one writes in it is at its end; in Studio a note opens to be read, and the keyboard comes with a touch)
        assert_eq!(cold.body.before(&cold.book.notes[3].2), "Radio\nanother body");
        assert_eq!(cold.typing, !studio_on());
        assert!(!request.exists());
        cold.write_new();
        cold.open_requested(&request);
        assert_eq!(cold.page, Page::Edit(4), "no replay");
        cold.search = "old search".into();
        cold.scroll = 90.0;
        fs::write(&request, b"[1,1]").unwrap();
        cold.open_requested(&request);
        assert_eq!(cold.page, Page::Edit(1));
        assert_eq!(cold.book.notes.len(), 4);
        assert!(cold.search.is_empty() && cold.scroll == 0.0);
        assert_eq!(cold.book.notes[3].2, "Radio\nanother body");
    }

    #[test]
    fn deleted_stale_and_malformed_home_requests_cannot_open_a_different_slot() {
        let _look = dressed(&[]);
        let mut notes = fresh("stale");
        let request = notes.1.join(".notes-open");
        notes.erase(0);
        for bad in ["[0,0]", "[1,2]", "[1,-1]", "../notes", &" ".repeat(80)] {
            fs::write(&request, bad).unwrap();
            notes.open_requested(&request);
            assert!(!request.exists());
            assert_eq!(notes.page, Page::List);
        }
        assert_eq!(notes.book.notes[0].2, SAMPLE[1].1);
        fs::write(&request, b"[1,0]").unwrap();
        notes.open_requested(&request);
        assert_eq!(notes.page, Page::Edit(0));
        notes.undo();
        assert_eq!(notes.page, Page::Edit(1), "undo keeps the selected note");
        assert_eq!(notes.book.notes[1].2, SAMPLE[1].1);
    }

    #[test]
    fn a_first_start_shows_the_notes_of_the_reference() {
        let _look = dressed(&[]);
        let notes = fresh("sample");
        let bars = notes.bars();
        let firsts: Vec<&str> = bars.iter().map(|b| b.first.as_str()).collect();
        assert_eq!(firsts, ["Water", "Radio", "Tape for Sunday"]);
        // one line of how it goes on, cut where it runs out of room (notes.js `.clip`)
        assert_eq!(bars[0].more.len(), 1);
        assert!(bars[0].more[0].starts_with("Pump behind the school works again. Bring the bl") && bars[0].more[0].ends_with('\u{2026}'), "{:?}", bars[0].more);
        assert_eq!(bars[1].more, ["News on 102.4 at seven and at nineteen."]);
        assert_eq!(bars[2].more, ["Side A, Grey room, Line out"]);
        // five hours, two days and six days old, as the reference seeds them
        let now = violet::time::now_utc();
        let ages: Vec<i64> = notes.book.notes.iter().map(|n| (now - n.0 + 30) / 60).collect();
        assert_eq!(ages, [300, 2880, 8640]);
        assert_eq!(bars[1].day, when(now - 2 * 86400));
    }

    /// handoff/screens/notes.json (Round 23): the head is pinned, the bars follow in the window.
    #[test]
    fn the_first_screen_measures_as_the_reference_does() {
        // (the system's own form; Studio's is `studio_s_first_page_stands_where_owner_notes_measures_it`)
        let _look = dressed(&[("form", "faceplate"), ("look", "Faceplate"), ("theme", "ivory")]);
        let notes = fresh("measures");
        let at = frame(0.0, key_height(0.0));
        assert_eq!(at, Frame { search: 98.0, window: (162.0, 703.0), key: (12.0, 707.0, 336.0, 81.0) });
        // every bar 66, a note that goes on for long one line too (notes.json: 162, 232, 302)
        let heights: Vec<f32> = notes.bars().iter().map(|b| b.height).collect();
        assert_eq!(heights, [66.0, 66.0, 66.0]);
        // the day stands on the baseline of the first line: 7 lower in small type (8 Dec: Inter's)
        let f = &notes.fonts;
        assert_eq!(baseline(f, fp::t().heading) - baseline(f, fp::t().fine), 7.0);
        // one note: its day 16 under the bar of the back key, its text 16 under that
        assert_eq!(page(0.0), (100.0, 128.0, 764.0));
        assert_eq!(trash_key(), (316.0, 44.0, 32.0));
        assert!(trash_hit(330.0, 60.0) && !trash_hit(180.0, 60.0) && !trash_hit(330.0, 120.0));
    }

    /// New note is a strong key: felt as it goes down (fp-button), and again as the note is
    /// made (notes.js); the bars of the list are not keys and give nothing.
    #[test]
    fn new_note_is_felt_as_it_goes_down_and_as_the_note_is_made() {
        let _look = dressed(&[]);
        let mut notes = fresh("feel");
        let (kx, ky, kw, kh) = frame(0.0, key_height(0.0)).key;
        let (x, y) = (fp::px(kx + kw / 2.0), fp::px(ky + kh / 2.0));
        fp::feel::record(true);
        notes.touch(device::TOUCH_DOWN, x, y);
        assert_eq!(notes.pressed, Some(Press::New), "pressed on the frame it goes down");
        assert_eq!(fp::feel::take(), ["press"]);
        notes.touch(device::TOUCH_UP, x, y);
        assert_eq!(fp::feel::take(), ["press"]);
        assert_eq!(key_feel(Some(Press::Bar(0))), None);
        assert_eq!(key_feel(Some(Press::Trash)), Some("press"));
        fp::feel::record(false);
    }

    /// A key goes down on the spring `press` (not 2 px in one frame), frames run while it moves,
    /// and once it is back at rest the screen asks for none.
    #[test]
    fn a_key_goes_down_and_back_on_its_spring_and_then_the_screen_rests() {
        let _look = dressed(&[]);
        let mut notes = fresh("press");
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.draw(&mut cv);
        notes.step();
        assert_eq!(notes.wait(), None, "nothing moves before the touch");
        let (kx, ky, kw, kh) = frame(0.0, key_height(0.0)).key;
        let (x, y) = (fp::px(kx + kw / 2.0), fp::px(ky + kh / 2.0));
        notes.touch(device::TOUCH_DOWN, x, y);
        notes.draw(&mut cv);
        assert!(notes.presses.moving() && notes.wait().is_some(), "frames run while it goes down");
        std::thread::sleep(Duration::from_millis(30));
        let part = notes.travel(Press::New);
        assert!(part > 0.0 && part < tokens::press::TRAVEL, "part of the way down: {part}");
        std::thread::sleep(Duration::from_millis(300));
        assert!((notes.travel(Press::New) - tokens::press::TRAVEL).abs() < 0.05);
        // the finger slides off: no tap, and the key comes back on its spring
        let off = y - fp::px(gesture::SLOP * 3.0);
        notes.touch(device::TOUCH_MOVE, x, off);
        assert_eq!(notes.pressed, None);
        notes.draw(&mut cv);
        assert!(notes.step() && notes.wait().is_some(), "frames run while it comes back");
        std::thread::sleep(Duration::from_millis(400));
        notes.touch(device::TOUCH_UP, x, off);
        assert!(!notes.step() && notes.wait().is_none(), "at rest it asks for no frames");
        assert_eq!(notes.travel(Press::New), 0.0);
    }

    /// New note held all the way down and let go opens a note: the list it stood on is no
    /// longer drawn, and it comes back all the same (it is not found still down, springing up,
    /// when the list is seen again). A key held as the application goes behind is at rest.
    #[test]
    fn a_key_let_go_as_its_screen_goes_is_not_found_down_on_the_way_back() {
        let _look = dressed(&[]);
        let mut notes = fresh("press-gone");
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.draw(&mut cv);
        let (kx, ky, kw, kh) = frame(0.0, key_height(0.0)).key;
        let (x, y) = (fp::px(kx + kw / 2.0), fp::px(ky + kh / 2.0));
        notes.touch(device::TOUCH_DOWN, x, y);
        notes.draw(&mut cv);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!notes.presses.moving(), "held all the way down");
        notes.touch(device::TOUCH_UP, x, y);
        assert!(matches!(notes.page, Page::Edit(_)), "a new note");
        notes.draw(&mut cv);
        assert!(notes.presses.moving() && notes.wait().is_some(), "New note comes back, unseen");
        std::thread::sleep(Duration::from_millis(400));
        assert!(!notes.presses.moving());
        assert_eq!(notes.travel(Press::New), 0.0, "at rest, not down");
        // the application goes behind with a finger on a key: at rest when it is seen again
        notes.touch(device::TOUCH_DOWN, fp::px(parts::BACK.0 + 8.0), fp::px(parts::BACK.1 + 8.0));
        assert_eq!(notes.pressed, Some(Press::Back));
        notes.draw(&mut cv);
        std::thread::sleep(Duration::from_millis(300));
        notes.let_go();
        assert!(!notes.presses.moving() && notes.travel(Press::Back) == 0.0);
    }

    /// So much time goes by, as the loop runs it. `NOTES_SHOTS=DIR` writes what `shot` names.
    fn goes(notes: &mut Notes, cv: &mut Canvas, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            notes.step();
            notes.draw(cv);
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    fn shot(cv: &Canvas, name: &str) {
        let Ok(dir) = std::env::var("NOTES_SHOTS") else { return };
        let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
        out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        fs::write(format!("{dir}/notes-{name}.ppm"), out).unwrap();
    }
    fn tap(notes: &mut Notes, x: f32, y: f32) {
        notes.touch(device::TOUCH_DOWN, fp::px(x), fp::px(y));
        notes.touch(device::TOUCH_UP, fp::px(x), fp::px(y));
    }
    /// Where a part of the note in hand stands on the glass: a letter into it, in the middle of its line.
    fn on(notes: &Notes, what: &str) -> (f32, f32) {
        let Page::Edit(i) = notes.page else { panic!("no note is open") };
        let (text, style) = (&notes.book.notes[i].2, note_style());
        let at = text.find(what).unwrap();
        let line = notes.lines.partition_point(|l| l.0 <= at) - 1;
        let x = column() + notes.fonts.width(style, &text[notes.lines[line].0..at]) + 6.0;
        (x, page(notes.up()).1 + (line as f32 + 0.5) * style.line - notes.text_scroll)
    }

    /// One writes anywhere in a note: where one touches it, in a line of its own, in the place of a word.
    #[test]
    fn a_note_is_written_in_wherever_one_touches_it() {
        let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]);
        violet::clip::own("canister");
        let mut notes = fresh("anywhere");
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.book.notes[0].2 = "Water\nPump behind the school works again. Bring the blue barrel.\nAnd two cups".into();
        notes.open(0);
        goes(&mut notes, &mut cv, 1300);
        assert!(!notes.typing && notes.up() == 0.0, "it opens to be read");
        shot(&cv, "open");
        tap(&mut notes, 180.0, 600.0);
        goes(&mut notes, &mut cv, 900);
        assert!(notes.typing && notes.keys.up() > 0.99, "a touch under what is written: one writes on at its end");
        notes.input(Key::Typed('.'));
        assert!(notes.book.notes[0].2.ends_with("two cups."));
        goes(&mut notes, &mut cv, 60);
        let (x, y) = on(&notes, "school");
        tap(&mut notes, x, y);
        goes(&mut notes, &mut cv, 60);
        for c in "old ".chars() {
            notes.input(Key::Typed(c));
        }
        assert!(notes.book.notes[0].2.contains("behind the old school works"), "{:?}", notes.book.notes[0].2);
        goes(&mut notes, &mut cv, 400);
        let (x, y) = on(&notes, "Bring");
        tap(&mut notes, x - 4.0, y);
        goes(&mut notes, &mut cv, 60);
        notes.input(Key::Go);
        assert!(notes.book.notes[0].2.contains("works again. \nBring the"), "{:?}", notes.book.notes[0].2);
        notes.input(Key::Back);
        goes(&mut notes, &mut cv, 400);
        let (x, y) = on(&notes, "barrel");
        for _ in 0..2 {
            tap(&mut notes, x, y);
            goes(&mut notes, &mut cv, 40);
        }
        goes(&mut notes, &mut cv, 400);
        assert_eq!(notes.body.taken(&notes.book.notes[0].2), "barrel");
        shot(&cv, "taken");
        let (x, y) = notes.body.word_at(select::Word::Paste).expect("it can be put in");
        tap(&mut notes, x, y);
        assert!(notes.book.notes[0].2.contains("Bring the blue canister.\n"));
        // (and it is kept as it is now)
        assert_eq!(Book::load(&notes.base).unwrap().notes[0].2, notes.book.notes[0].2);
        // under what is written one writes on at its end
        goes(&mut notes, &mut cv, 300);
        tap(&mut notes, 180.0, 480.0);
        notes.input(Key::Typed('!'));
        assert!(notes.book.notes[0].2.ends_with("cups.!"));
    }

    /// What the OS Store shows of the menu over a word that is taken (apps/open/osstore/src/ships.rs): black, as the phone comes, and like smoke (`fp.textmenu`).
    /// NOTES_STORE=DIR writes DIR/black.ppm and DIR/smoke.ppm, for tools/osstore_pictures.py.
    #[test]
    fn what_the_os_store_shows_of_the_text_menu() {
        let Ok(dir) = std::env::var("NOTES_STORE") else { return };
        for menu in ["black", "smoke"] {
            let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("textmenu", menu)]);
            let mut notes = fresh(menu);
            let mut cv = Canvas::new(violet::W, violet::H);
            notes.book.notes[0].2 = "Saturday\nThe pump behind the school works again. Bring the blue barrel and two cups. Ada has the key and is there from nine. If it rains we meet at the library first and go from there. The bus leaves from the bridge every half hour, and Jonas can take four of us.\n\nWe need gloves, rope and the long ladder. Somebody has to ask next door for theirs, ours is too short for the roof. Lunch is soup, for ten.".into();
            notes.open(0);
            goes(&mut notes, &mut cv, 1300);
            let (x, y) = on(&notes, "bridge");
            for _ in 0..2 {
                tap(&mut notes, x + 14.0, y);
                goes(&mut notes, &mut cv, 40);
            }
            goes(&mut notes, &mut cv, 900);
            assert_eq!(notes.body.taken(&notes.book.notes[0].2), "bridge");
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            fs::write(format!("{dir}/{menu}.ppm"), out).unwrap();
        }
    }

    /// For the canvas (NOTES_FILM=DIR, with DARK=1 in the dark): an end of what is marked is pulled along its line and over the next one, and let go, sixty pictures a second as the phone draws them (DIR/pull-*.ppm, and when each was
    /// there in DIR/pull.txt); and the row of words, as it is and like smoke, at rest and with a finger on each of them (DIR/black-0.ppm, DIR/black-1.ppm ...).
    #[test]
    fn a_film_of_the_text_menu() {
        let Ok(dir) = std::env::var("NOTES_FILM") else { return };
        let save = |cv: &Canvas, name: &str| {
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
        };
        for menu in ["black", "smoke"] {
            let _look = dressed(fp::look::PHONE_BASE);
            kit::shots::wear(&[("textmenu", menu)]);
            let mut notes = fresh(menu);
            let mut cv = Canvas::new(violet::W, violet::H);
            notes.book.notes[0].2 = "Saturday\nThe pump behind the school works again. Bring the blue barrel and two cups. Ada has the key and is there from nine. If it rains we meet at the library first and go from there. The bus leaves from the bridge every half hour, and Jonas can take four of us.\n\nWe need gloves, rope and the long ladder. Somebody has to ask next door for theirs, ours is too short for the roof. Lunch is soup, for ten.".into();
            notes.open(0);
            goes(&mut notes, &mut cv, 1300);
            let (x, y) = on(&notes, "bridge");
            for _ in 0..2 {
                tap(&mut notes, x + 14.0, y);
                goes(&mut notes, &mut cv, 40);
            }
            goes(&mut notes, &mut cv, 900);
            assert_eq!(notes.body.taken(&notes.book.notes[0].2), "bridge");
            save(&cv, &format!("{menu}-0"));
            // (the row stands over the line before this one; a finger on a word that slides off it does nothing)
            let row = y - 60.0;
            for (n, at) in [44.0, 114.0, 168.0, 240.0].into_iter().enumerate() {
                notes.touch(device::TOUCH_DOWN, fp::px(at), fp::px(row));
                goes(&mut notes, &mut cv, 400);
                save(&cv, &format!("{menu}-{}", n + 1));
                notes.touch(device::TOUCH_MOVE, fp::px(at), fp::px(row - 160.0));
                notes.touch(device::TOUCH_UP, fp::px(at), fp::px(row - 160.0));
                goes(&mut notes, &mut cv, 500);
            }
            assert_eq!(notes.body.taken(&notes.book.notes[0].2), "bridge", "nothing was pressed");
            if menu == "smoke" {
                continue;
            }
            let (from, line) = ((on(&notes, " every").0 - 6.0, y + 15.0), note_style().line);
            let ease = |k: f32| k * k * (3.0 - 2.0 * k);
            // (when, in seconds, and where the finger is by then)
            let way = [(0.0, from), (0.45, from), (1.35, (from.0 + 96.0, from.1)), (1.7, (from.0 + 96.0, from.1)), (2.7, (92.0, from.1 + line)), (3.1, (92.0, from.1 + line))];
            let (start, mut shots, mut down) = (Instant::now(), Vec::<(u128, Vec<u32>)>::new(), false);
            loop {
                let t = start.elapsed().as_secs_f32();
                if t > 4.6 {
                    break;
                }
                if t >= 0.3 && t < 3.4 {
                    let u = t - 0.3;
                    let at = way.windows(2).find(|w| u < w[1].0).map_or(way[5].1, |w| {
                        let k = ease((u - w[0].0) / (w[1].0 - w[0].0));
                        (w[0].1 .0 + (w[1].1 .0 - w[0].1 .0) * k, w[0].1 .1 + (w[1].1 .1 - w[0].1 .1) * k)
                    });
                    notes.touch(if down { device::TOUCH_MOVE } else { device::TOUCH_DOWN }, fp::px(at.0), fp::px(at.1));
                    down = true;
                } else if down {
                    notes.touch(device::TOUCH_UP, fp::px(92.0), fp::px(from.1 + line));
                    down = false;
                }
                notes.step();
                notes.draw(&mut cv);
                if shots.last().is_none_or(|s| s.1[..] != cv.px[..]) {
                    shots.push((start.elapsed().as_millis(), cv.px.to_vec()));
                }
                let next = Duration::from_micros(16_667 * (start.elapsed().as_micros() as u64 / 16_667 + 1));
                std::thread::sleep(next.saturating_sub(start.elapsed()));
            }
            fs::write(format!("{dir}/pull.txt"), shots.iter().map(|s| format!("{}\n", s.0)).collect::<String>()).unwrap();
            for (n, (_, px)) in shots.into_iter().enumerate() {
                cv.px.copy_from_slice(&px);
                save(&cv, &format!("pull-{n:03}"));
            }
        }
    }

    /// The same of what stands over a finger that pulls an end of what is taken: a glass, or the letter (`fp.lens`). DIR/glass.ppm and DIR/letter.ppm.
    #[test]
    fn what_the_os_store_shows_of_the_lens() {
        let Ok(dir) = std::env::var("NOTES_STORE") else { return };
        for lens in ["glass", "letter"] {
            let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("lens", lens)]);
            let mut notes = fresh(lens);
            let mut cv = Canvas::new(violet::W, violet::H);
            notes.book.notes[0].2 = "Saturday\nThe pump behind the school works again. Bring the blue barrel and two cups. Ada has the key and is there from nine. If it rains we meet at the library first and go from there. The bus leaves from the bridge every half hour, and Jonas can take four of us.\n\nWe need gloves, rope and the long ladder. Somebody has to ask next door for theirs, ours is too short for the roof. Lunch is soup, for ten.".into();
            notes.open(0);
            goes(&mut notes, &mut cv, 1300);
            let (x, y) = on(&notes, "bridge");
            for _ in 0..2 {
                tap(&mut notes, x + 14.0, y);
                goes(&mut notes, &mut cv, 40);
            }
            goes(&mut notes, &mut cv, 900);
            // (its end has its head under the line)
            let end = (x - 6.0 + notes.fonts.width(note_style(), "bridge"), y + note_style().line / 2.0 + 8.0);
            notes.touch(device::TOUCH_DOWN, fp::px(end.0), fp::px(end.1));
            for k in 1..=10 {
                notes.touch(device::TOUCH_MOVE, fp::px(end.0 + 4.4 * k as f32), fp::px(end.1));
                goes(&mut notes, &mut cv, 24);
            }
            goes(&mut notes, &mut cv, 700);
            assert_eq!(notes.body.taken(&notes.book.notes[0].2), "bridge every");
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            fs::write(format!("{dir}/{lens}.ppm"), out).unwrap();
        }
    }

    /// The same of the keyboard: the phone's own, and each that can be had (`fp.keyboard`), as somebody writes: with what was typed and what is offered over the keys. DIR/ownkeys.ppm, DIR/roundkeys.ppm and so on.
    #[test]
    fn what_the_os_store_shows_of_the_keyboard() {
        let Ok(dir) = std::env::var("NOTES_STORE") else { return };
        for keys in ["own", "round", "open", "black"] {
            let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("keyboard", keys)]);
            let mut notes = fresh(keys);
            let mut cv = Canvas::new(violet::W, violet::H);
            notes.book.notes[0].2 = "Saturday\nThe pump behind the school works again. Bring the blue barrel and two cups. Ada has the key and is there from nine.\n\nWe need gloves, rope and the long ladde".into();
            notes.open(0);
            goes(&mut notes, &mut cv, 1300);
            tap(&mut notes, 180.0, 480.0);
            goes(&mut notes, &mut cv, 900);
            assert!(notes.typing);
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            fs::write(format!("{dir}/{keys}keys.ppm"), out).unwrap();
        }
    }

    /// The same of the words over the keys: the one a space will write in all of the ink, and in the keyboard's own liquid (`fp.words` = liquid). DIR/plainwords.ppm and DIR/liquidwords.ppm.
    #[test]
    fn what_the_os_store_shows_of_the_words() {
        let Ok(dir) = std::env::var("NOTES_STORE") else { return };
        for words in ["plain", "liquid"] {
            let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("words", words)]);
            let mut notes = fresh(words);
            let mut cv = Canvas::new(violet::W, violet::H);
            notes.book.notes[0].2 = "Saturday\nThe pump behind the school works again. Bring the blue barrel and two cups. Ada has the key and is there from nine.\n\nWe meet at the ".into();
            notes.open(0);
            goes(&mut notes, &mut cv, 1300);
            notes.body.at_end();
            notes.typing = true;
            goes(&mut notes, &mut cv, 900);
            for c in "bridhe".chars() {
                let (r, i, n) = ["qwertyuiop", "asdfghjkl", "zxcvbnm"].iter().enumerate().find_map(|(r, l)| l.find(c).map(|i| (r as f32, i as f32, l.len() as f32))).unwrap();
                let x = (360.0 - n * 29.985 - (n - 1.0) * 5.35) / 2.0 + i * 35.335 + 15.0;
                tap(&mut notes, x, keyboard::TOP as f32 / fp::SCALE + 46.5 + r * 48.5 + 21.0);
                goes(&mut notes, &mut cv, 120);
            }
            goes(&mut notes, &mut cv, 1200);
            assert!(notes.book.notes[0].2.ends_with("at the bridhe"), "{}", notes.book.notes[0].2);
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            fs::write(format!("{dir}/{words}words.ppm"), out).unwrap();
        }
    }

    /// (The owner's phone, 28 December: the word in its liquid came down only a step with each touch, and the globe's menu did not open at all. The keyboard always wanted its time a moment later, and the loop gave it none until something
    /// else moved.) Left alone, as `main` leaves it, what moves over the keys comes to rest by itself, and a menu of them opens, stands, and goes with a touch beside it.
    #[test]
    fn what_moves_in_the_keyboard_needs_no_touch() {
        let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("words", "liquid")]);
        let mut notes = fresh("alone");
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.book.notes[0].2 = "We meet at the ".into();
        notes.open(0);
        goes(&mut notes, &mut cv, 1300);
        notes.body.at_end();
        notes.typing = true;
        goes(&mut notes, &mut cv, 900);
        let alone = |notes: &mut Fresh, cv: &mut Canvas, ms: u64| {
            let (end, mut dirty) = (Instant::now() + Duration::from_millis(ms), false);
            while Instant::now() < end {
                std::thread::sleep(notes.wait().unwrap_or(Duration::from_millis(ms)).min(end.saturating_duration_since(Instant::now())));
                dirty |= notes.keys_turn();
                if !dirty && notes.wait() != Some(Duration::ZERO) {
                    continue;
                }
                std::thread::sleep(violet::frame::due());
                dirty |= notes.step();
                if std::mem::take(&mut dirty) {
                    notes.draw(cv);
                }
            }
        };
        // (the caret comes and goes meanwhile)
        let rests = |notes: &Fresh| notes.keys.next_tick().is_none_or(|at| at.saturating_duration_since(Instant::now()) > Duration::from_millis(20));
        for (x, y) in [(198.0, 669.0), (127.0, 572.0), (269.0, 572.0)] {
            tap(&mut notes, x, y);
            alone(&mut notes, &mut cv, 90);
        }
        alone(&mut notes, &mut cv, 1500);
        let text = notes.book.notes[0].2.clone();
        assert!(text.len() == 18 && rests(&notes), "the word has come down: {text}");
        tap(&mut notes, 38.0, 764.0);
        alone(&mut notes, &mut cv, 700);
        assert!(notes.keys.reaches_over() && rests(&notes), "the menu stands");
        notes.touch(device::TOUCH_DOWN, fp::px(330.0), fp::px(300.0 + keyboard::BELOW));
        notes.touch(device::TOUCH_UP, fp::px(330.0), fp::px(300.0 + keyboard::BELOW));
        alone(&mut notes, &mut cv, 600);
        assert!(!notes.keys.reaches_over() && notes.book.notes[0].2 == text, "and it goes, and nothing was written");
    }

    /// (Seen on the phone, 28 December: the letters go, and the caret does not move however far the finger goes.) The loop, with a finger that comes in between: it stays on the space bar, goes to the left and lifts. In every picture the caret has gone as far as the
    /// finger had, a magnifier stands over it, nothing is typed, and it is drawn without anybody else waking the loop.
    #[test]
    fn a_held_space_bar_leads_the_caret_in_the_loop() {
        let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]);
        let mut notes = fresh("leads");
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.book.notes[0].2 = "The pump behind the school works again.".into();
        notes.open(0);
        goes(&mut notes, &mut cv, 1300);
        notes.body.at_end();
        notes.typing = true;
        goes(&mut notes, &mut cv, 900);
        // one pass of the loop; how many pictures it made
        let mut pass = |notes: &mut Fresh, touch: Option<(u16, f32, f32)>| {
            let mut dirty = false;
            match touch {
                Some((kind, x, y)) => { notes.stamp += 16_000; dirty |= notes.touch(kind, fp::px(x), fp::px(y)) }
                None => { std::thread::sleep(notes.wait().unwrap_or(Duration::from_millis(16)).min(Duration::from_millis(16))); dirty |= notes.keys_turn() }
            }
            if !dirty && notes.wait() != Some(Duration::ZERO) {
                return 0;
            }
            std::thread::sleep(violet::frame::due());
            if notes.step() | dirty { notes.draw(&mut cv); return 1 }
            0
        };
        let (space, text) = ((180.0, keyboard::TOP as f32 / fp::SCALE + 46.5 + 3.0 * 48.5 + 19.0), notes.book.notes[0].2.clone());
        pass(&mut notes, Some((device::TOUCH_DOWN, space.0, space.1)));
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(600) { pass(&mut notes, None); }
        let at = |notes: &Fresh| notes.body.at(&notes.book.notes[0].2);
        assert_eq!(at(&notes), text.len());
        let mut pictures = 0;
        for n in 1..=20 {
            pictures += pass(&mut notes, Some((device::TOUCH_MOVE, space.0 - 3.0 * n as f32, space.1)));
        }
        assert!(pictures >= 18, "every step of the finger is seen: {pictures}");
        assert!(at(&notes) + 5 <= text.len(), "and the caret went: {} of {}", at(&notes), text.len());
        let there = at(&notes);
        pass(&mut notes, Some((device::TOUCH_UP, space.0 - 60.0, space.1)));
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(500) { pass(&mut notes, None); }
        assert_eq!((at(&notes), &notes.book.notes[0].2), (there, &text), "it stays there, and nothing was written");
    }

    /// The owner, 28 December: "for closing the keyboard the animation is feeling rigid and not smooth" (canvas 907). What is written makes room for the keyboard on its movement: in every picture of
    /// coming, going and turning round it has done as much of its way as that, the line one writes in is never under the keys, and it is back where it was. (NOTES_SHOTS=DIR KEYS_FILM=1: every picture.)
    #[test]
    fn the_text_makes_room_with_the_keyboard_and_has_its_place_again_with_it() {
        let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]);
        let mut notes = fresh("room");
        let mut cv = Canvas::new(violet::W, violet::H);
        let mut now = violet::frame::time();
        violet::frame::stands_at(Some(now));
        notes.book.notes[0].2 = (1..=22).map(|n| format!("Line {n} of what is written")).collect::<Vec<_>>().join("\n");
        notes.open(0);
        let mut goes = |notes: &mut Notes, cv: &mut Canvas| {
            now += Duration::from_micros(16_667);
            violet::frame::stands_at(Some(now));
            notes.step();
            notes.draw(cv);
        };
        (0..60).for_each(|_| goes(&mut notes, &mut cv));
        notes.body.at_end();
        let (rest, high) = (notes.text_scroll, note_style().line);
        let (_, top, foot) = page(1.0);
        let room = notes.lines.len() as f32 * high - (foot - top);
        assert!(room > rest + 60.0, "there is something to make room for: {rest} {room}");
        let mut n = 0;
        for (up, pictures) in [(true, 9), (false, 6), (true, 40), (false, 40)] {
            notes.typing = up;
            for _ in 0..pictures {
                goes(&mut notes, &mut cv);
                let is = notes.keys.up();
                assert!((notes.text_scroll - (rest + (room - rest) * is)).abs() < 0.6, "picture {n}: {} of {rest} to {room} at {is}", notes.text_scroll);
                let line = top + notes.lines.len() as f32 * high - notes.text_scroll;
                assert!(line <= H - keyboard_height(is) + 0.6, "picture {n}: the line one writes in ends at {line}, under the keys");
                if std::env::var("KEYS_FILM").is_ok() { shot(&cv, &format!("keys-{n:03}")) }
                n += 1;
            }
            assert!(pictures < 20 || !notes.keys.moving());
        }
        assert_eq!((notes.text_scroll, notes.keys.up()), (rest, 0.0));
        violet::frame::stands_at(None);
    }

    /// Of a long note the line is seen in which one writes, whatever is above it and below.
    #[test]
    fn the_line_one_writes_in_is_seen() {
        let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]);
        let mut notes = fresh("long");
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.book.notes[0].2 = (1..=40).map(|n| format!("Line {n}\n")).collect();
        notes.open(0);
        goes(&mut notes, &mut cv, 1300);
        assert!(notes.text_scroll == 0.0 && !notes.typing, "it opens at its beginning, to be read");
        notes.body.at_end();
        notes.typing = true;
        notes.follow();
        goes(&mut notes, &mut cv, 900);
        let seen = |notes: &Notes| {
            let (_, top, foot) = page(notes.up());
            let at = notes.body.at(&notes.book.notes[0].2);
            let line = notes.lines.partition_point(|l| l.0 <= at) - 1;
            let y = top + line as f32 * note_style().line - notes.text_scroll;
            y >= top - 0.5 && y + note_style().line <= foot + 0.5
        };
        assert!(seen(&notes) && notes.text_scroll == notes.most_text_scroll(), "the end, over the keyboard");
        // a finger that stays leads the caret; what is written there stays where it is seen
        let was = notes.text_scroll;
        let (x, y) = on(&notes, "Line 38");
        tap(&mut notes, x, y);
        goes(&mut notes, &mut cv, 60);
        notes.input(Key::Typed('x'));
        assert!(notes.book.notes[0].2.contains("\nxLine 38\n"));
        assert!(seen(&notes) && notes.text_scroll == was, "nothing jumps");
        // typed out of sight, it comes into sight
        notes.text_scroll = 0.0;
        notes.input(Key::Typed('y'));
        assert!(seen(&notes) && notes.text_scroll > 0.0);
    }

    /// The caret goes and comes, and only that is drawn again for it: the picture is the one of a whole frame.
    #[test]
    fn only_the_caret_is_drawn_while_nothing_else_moves() {
        let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]);
        for list in [true, false] {
            let mut notes = fresh(if list { "blinks-list" } else { "blinks" });
            let mut cv = Canvas::new(violet::W, violet::H);
            if list {
                notes.search = "rad".into();
                tap(&mut notes, 120.0, st::BELOW + 28.0);
                goes(&mut notes, &mut cv, 1000);
            } else {
                notes.open(0);
                goes(&mut notes, &mut cv, 900);
                tap(&mut notes, 180.0, 600.0);
                goes(&mut notes, &mut cv, 1000);
            }
            shot(&cv, if list { "search" } else { "caret" });
            let (mut parts, mut states) = (0, Vec::new());
            let end = Instant::now() + Duration::from_millis(1100);
            while Instant::now() < end {
                assert!(!notes.step(), "nothing else asks for a picture");
                for part in notes.blinks() {
                    assert!(part.width() <= 14 && part.height() <= 80, "{part:?}");
                    cv.set_clip(part);
                    notes.draw(&mut cv);
                    cv.reset_clip();
                    parts += 1;
                    states.push(violet::still::cut(&cv, part).iter().map(|p| 255 - (p & 255)).sum::<u32>());
                }
                let mut whole = Canvas::new(violet::W, violet::H);
                notes.draw(&mut whole);
                let caret = notes.in_hand().0.covers(notes.in_hand().1).unwrap();
                let beside = |cv: &Canvas| (0..cv.px.len()).filter(|i| !caret.contains((i % cv.w) as i32, (i / cv.w) as i32)).map(|i| cv.px[i]).collect::<Vec<_>>();
                assert!(beside(&whole) == beside(&cv));
                std::thread::sleep(notes.wait().unwrap_or_default().min(Duration::from_millis(40)));
            }
            assert!(parts >= 6 && states.iter().any(|s| *s == *states.iter().min().unwrap()) && states.iter().max() > states.iter().min(), "{parts} {states:?}");
        }
    }

    #[test]
    fn losing_focus_cancels_a_held_emoji_delete() {
        let _look = dressed(&[]);
        let mut notes = fresh("emoji-delete-focus");
        let mut text = "Draft❤️".to_string();
        notes.keys.press(Key::Page(keyboard::Page::Emoji), &mut text, NOTE_MAX);
        let x = fp::px(343.0);
        // (the last row of the emoji, 50 over the glass's foot)
        let y = fp::px(H - 70.0);
        assert_eq!(notes.keys.touch(device::TOUCH_DOWN, x, y, &text), vec![Key::Back]);
        assert!(notes.keys.next_tick().is_some());

        notes.let_go();
        assert!(notes.keys.next_tick().is_none());
        assert!(notes.keys.tick().0.is_empty());
        assert!(notes.keys.touch(device::TOUCH_UP, x, y, &text).is_empty());
    }

    #[test]
    fn the_deck_rides_on_the_keyboard_and_a_compact_key_is_lower() {
        {
            let _look = dressed(&[]);
            let typing = frame(1.0, key_height(1.0));
            // the row gets low with its key: the key ends 8 above the keyboard (design, 2 December)
            assert_eq!(typing.key.1 + typing.key.3, H - keyboard::HEIGHT - 12.0);
            assert_eq!(typing.window.1, H - keyboard::HEIGHT - 12.0 - size::CONTROL_MD - layout::SEAM);
            assert_eq!(page(1.0).2, H - keyboard::HEIGHT - 12.0 - layout::STACK_LG);
            // half way up: the key's height and its place by the keyboard's own place, nothing else
            let half = frame(0.5, key_height(0.5));
            assert_eq!(half.key.3, 81.0 - (81.0 - 48.0) * 0.5);
            assert_eq!(half.key.1 + half.key.3, H - keyboard::HEIGHT * 0.5 - keyboard::foot(0.5));
        }
        // handoff/screens/home-compact-apps.json: 56 high, in the middle of its module
        let _look = dressed(&[("density", "compact")]);
        assert_eq!(frame(0.0, key_height(0.0)).key, (12.0, 719.5, 336.0, 56.0));
        assert_eq!(frame(0.0, key_height(0.0)).window, (162.0, 703.0));
    }

    /// A note is pushed to the left and goes under the edge of the glass; it is gone from the file, too. Pulled out of there it is in its place again, as it was, to the bit. Left alone it stays
    /// away. Whoever opens another note while it still goes has the right one, and finds what the edge keeps as they come back. NOTES_SHOTS=DIR: as pictures.
    #[test]
    fn a_note_pushed_under_the_edge_can_be_had_back() {
        let _look = dressed(fp::look::PHONE_BASE);
        let mut notes = fresh("edge");
        let mut cv = Canvas::new(violet::W, violet::H);
        let (dir, mut now, mut n) = (std::env::var("NOTES_SHOTS").ok(), Instant::now(), 0u64);
        let glass = std::cell::RefCell::new(Vec::new());
        let mut frame = |notes: &mut Notes, touch: Option<(u16, f32, f32)>| {
            now += Duration::from_micros(16_667);
            n += 1;
            violet::frame::stands_at(Some(now));
            if let Some((kind, x, y)) = touch {
                notes.stamp = fp::back::touch_time(now - Duration::from_millis(2));
                notes.touch(kind, fp::px(x), fp::px(y));
            }
            notes.step();
            fp::parts::ground(&mut cv);
            notes.draw(&mut cv);
            violet::frame::stands_at(None);
            *glass.borrow_mut() = cv.px.to_vec();
            if let Some(dir) = &dir {
                let mut out = b"P6 720 1600 255\n".to_vec();
                out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                fs::write(format!("{dir}/{n:03}.ppm"), out).unwrap();
            }
        };
        let push = |notes: &mut Notes, frame: &mut dyn FnMut(&mut Notes, Option<(u16, f32, f32)>), y: f32, from: f32, by: f32| {
            frame(notes, Some((device::TOUCH_DOWN, from, y)));
            for i in 1..=14 {
                frame(notes, Some((device::TOUCH_MOVE, from + by * i as f32 / 14.0, y)));
            }
            frame(notes, Some((device::TOUCH_UP, from + by, y)));
            for _ in 0..60 {
                frame(notes, None);
            }
        };
        frame(&mut notes, None);
        let was = glass.borrow().clone();
        let firsts = |notes: &Notes| notes.bars().iter().map(|b| b.first.clone()).collect::<Vec<_>>();
        let texts = |notes: &Notes| Book::load(&notes.base).unwrap().notes.iter().map(|n| n.2.clone()).collect::<Vec<_>>();
        let (all, kept) = (firsts(&notes), texts(&notes));
        assert_eq!(all, ["Water", "Radio", "Tape for Sunday"]);
        let r = notes.hits.iter().map(|h| h.1).nth(1).unwrap();
        let y = (r.y0 + r.y1) as f32 / 2.0 / fp::SCALE;
        push(&mut notes, &mut frame, y, 320.0, -150.0);
        assert!(firsts(&notes) == ["Water", "Tape for Sunday"] && texts(&notes).len() == 2 && notes.notice.is_none(), "{:?}", firsts(&notes));
        assert!(notes.wait().is_some_and(|d| d > Duration::from_secs(4)), "the loop sleeps until it sinks");
        push(&mut notes, &mut frame, y, 10.0, 210.0);
        assert!(firsts(&notes) == all && texts(&notes) == kept && notes.swipe.due().is_none() && !notes.swipe.engaged());
        assert!(*glass.borrow() == was, "it is where it was");
        // two of them, one after the other into the same place, and both back
        push(&mut notes, &mut frame, y, 320.0, -150.0);
        push(&mut notes, &mut frame, y, 320.0, -150.0);
        assert!(firsts(&notes) == ["Water"] && notes.taken.len() == 2);
        push(&mut notes, &mut frame, y, 10.0, 210.0);
        assert!(firsts(&notes) == ["Water", "Tape for Sunday"] && notes.swipe.due().is_some());
        push(&mut notes, &mut frame, y, 10.0, 210.0);
        assert!(firsts(&notes) == all && texts(&notes) == kept && *glass.borrow() == was && notes.swipe.is_empty());
        // left alone, it is gone after a while
        push(&mut notes, &mut frame, y, 320.0, -150.0);
        for _ in 0..460 {
            frame(&mut notes, None);
        }
        assert!(firsts(&notes).len() == 2 && notes.swipe.due().is_none() && notes.wait().is_none());
        // the last one goes, and one opens another while it does: that is the right one, and what went is gone
        let mut notes = fresh("edge-open");
        frame(&mut notes, None);
        frame(&mut notes, Some((device::TOUCH_DOWN, 320.0, 220.0)));
        for i in 1..=8 {
            frame(&mut notes, Some((device::TOUCH_MOVE, 320.0 - 20.0 * i as f32, 220.0)));
        }
        frame(&mut notes, Some((device::TOUCH_UP, 160.0, 220.0)));
        frame(&mut notes, None);
        let radio = notes.book.notes.iter().position(|n| n.2.starts_with("Radio")).unwrap();
        assert!(radio == 1 && notes.book.notes.len() == 3);
        notes.open(radio);
        assert!(notes.page == Page::Edit(0) && notes.book.notes[0].2.starts_with("Radio") && texts(&notes).len() == 2);
        (0..40).for_each(|_| frame(&mut notes, None));
        notes.close();
        (0..40).for_each(|_| frame(&mut notes, None));
        assert!(notes.swipe.due().is_some() && firsts(&notes) == ["Radio", "Tape for Sunday"]);
        push(&mut notes, &mut frame, 220.0, 10.0, 210.0);
        assert!(firsts(&notes) == all && notes.swipe.due().is_none());
        // another search is another list: what was thrown away before it stays so
        push(&mut notes, &mut frame, 220.0, 320.0, -150.0);
        notes.typing = true;
        notes.input(Key::Typed('r'));
        (0..60).for_each(|_| frame(&mut notes, None));
        assert!(notes.swipe.due().is_none() && notes.taken.is_empty() && firsts(&notes) == ["Radio", "Tape for Sunday"]);
    }

    /// The last of a long list goes: there is nothing under it that could come up, so what stands over it comes down, in step, and the list ends where it ends.
    #[test]
    fn at_the_end_of_the_list_what_stands_over_it_comes_down() {
        let _look = dressed(fp::look::PHONE_BASE);
        let mut notes = fresh("end");
        let from = notes.book.notes[2].0;
        notes.book.notes.extend((1..=9).map(|n| (from - 86400 * n, from - 86400 * n, format!("Note {n}\nAnd what it says"))));
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.scroll = notes.most_scroll();
        let (most, now) = (notes.scroll, Instant::now());
        notes.draw(&mut cv);
        let (id, r) = notes.hits.iter().map(|(i, r)| (notes.id(*i), *r)).find(|(id, _)| *id == notes.id(10)).unwrap();
        notes.swipe.sends(id, r);
        let mut at = vec![notes.scroll];
        for n in 1..70u32 {
            violet::frame::stands_at(Some(now + Duration::from_micros(16_667) * n));
            notes.step();
            notes.draw(&mut cv);
            at.push(notes.scroll);
        }
        violet::frame::stands_at(None);
        assert!(notes.book.notes.len() == 11 && notes.scroll == most - st::ROW_H - st::GAP && notes.scroll == notes.most_scroll());
        assert!(at.windows(2).all(|w| (0.0..9.0).contains(&(w[0] - w[1]))), "calmly: {at:?}");
    }

    /// Round 17, handoff/screens/notes-typing.json: over the keyboard the key is a control high.
    #[test]
    fn over_the_keyboard_the_large_key_is_a_control_high() {
        let _look = dressed(&[]);
        let mut notes = fresh("typing");
        // (handoff/screens/notes-typing.json, 2 December: the key 8 above the keyboard, at 512 then;
        // 9 Dec, the iPhone's keyboard (studio-port 5c9579f1) is lower, and the key with it)
        let over = H - keyboard::HEIGHT - 12.0 - 48.0;
        assert_eq!(frame(1.0, key_height(1.0)).key, (12.0, over, 336.0, 48.0));
        notes.typing = true;
        notes.keys.stand();
        assert_eq!(notes.frame(true).key, (12.0, over, 336.0, 48.0));
        // in a note the keyboard is up too, but the key is the list's: it keeps its own height
        notes.typing = false;
        notes.open(0);
        notes.pane = None;
        notes.typing = true;
        notes.keys.stand();
        assert_eq!(notes.frame(true).key.3, fp::look().key);
    }

    #[test]
    fn an_empty_list_says_so_in_one_line() {
        let _look = dressed(&[]);
        let mut notes = fresh("empty");
        let lines = |notes: &mut Notes| {
            let mut cv = Canvas::new(violet::W, violet::H);
            notes.draw(&mut cv);
            // rows of the window that carry print, counted in lines of the style
            let (top, foot) = notes.frame(false).window;
            let ground = fp::g().chassis | 0xff00_0000;
            let inked: Vec<i32> = (fp::px(top)..fp::px(foot)).filter(|&y| (0..violet::W as i32).any(|x| cv.get(x, y) | 0xff00_0000 != ground)).collect();
            (inked.len(), inked.last().map_or(0.0, |y| *y as f32 / fp::SCALE - top))
        };
        // (9 Dec, the owner) a search that finds nothing says so in the same one line, and offers
        // nothing: no bar that hands the words to the agent, nothing under a touch
        notes.search = "zz".into();
        let (rows, reach) = lines(&mut notes);
        assert!(rows > 0 && reach <= fp::t().readout_sm.line, "one line only: {reach}");
        assert_eq!(notes.press_at(180.0, notes.frame(false).window.0 + 10.0), None);
        notes.search.clear();
        notes.book.notes.clear();
        let (rows, reach) = lines(&mut notes);
        assert!(rows > 0 && reach <= fp::t().readout_sm.line, "one line only: {reach}");
    }

    /// (9 Dec, the owner: "searching shows the Write … offer; it should just say No notes") In Studio a search that finds nothing says so in one line in the middle, where the first row would
    /// say its name; nothing moves by itself, and there is nothing to touch.
    #[test]
    fn a_search_that_finds_nothing_says_so_where_the_first_row_would_be() {
        let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]);
        let mut notes = fresh("none");
        notes.search = "zebra".into();
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.draw(&mut cv);
        let inked = |cv: &Canvas, x: i32, y: i32| cv.get(x, y) | 0xff00_0000 != 0xffff_ffff;
        let rows: Vec<i32> = (fp::px(ROWS)..fp::px(700.0)).filter(|&y| (0..violet::W as i32).any(|x| inked(&cv, x, y))).collect();
        let (first, last) = (rows[0] as f32 / fp::SCALE, *rows.last().unwrap() as f32 / fp::SCALE);
        assert!(first >= ROWS + 20.0 && last < ROWS + 40.0, "one line: {first}..{last}");
        let cols: Vec<i32> = (0..violet::W as i32).filter(|&x| rows.iter().any(|&y| inked(&cv, x, y))).collect();
        let (left, right) = (cols[0] as f32 / fp::SCALE, (*cols.last().unwrap() + 1) as f32 / fp::SCALE);
        assert!(((left + right) / 2.0 - 180.0).abs() < 1.5, "in the middle: {left}..{right}");
        assert_eq!(notes.press_at(180.0, ROWS + 30.0), None, "nothing to touch");
        assert_eq!(notes.wait(), None, "and nothing moves");
    }

    /// The rows stand by the one set of distances (kit.rs), and the key at the foot stays where it is while one searches: the keyboard comes over it.
    #[test]
    fn studio_s_first_page_is_made_of_the_parts_of_every_page() {
        let _look = dressed(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]);
        let mut notes = fresh("studio");
        let at = frame(0.0, key_height(0.0));
        assert_eq!((at.search, at.window), (st::BELOW, (ROWS, 721.0)));
        assert_eq!(at.key, (12.0, 725.0, 336.0, 63.0));
        let heights: Vec<f32> = notes.bars().iter().map(|b| b.height).collect();
        assert_eq!(heights, [st::ROW_H; 3]);
        notes.book.notes[0].2 = "One line".into();
        assert_eq!(notes.bars().iter().find(|b| b.first == "One line").unwrap().height, st::LINE_H);
        let up = frame(1.0, key_height(1.0));
        assert_eq!((up.key, up.window.1), (at.key, H - keyboard::HEIGHT));
    }

    /// The bin on a note's page: the page goes, and then its row under the edge, which keeps it for a while, as one that was pushed there. (A notice with Undo dropped from above.)
    #[test]
    fn a_note_that_is_thrown_away_on_its_own_page_goes_into_the_edge() {
        let _look = dressed(fp::look::PHONE_BASE);
        let mut notes = fresh("bin");
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.draw(&mut cv);
        let radio = notes.book.notes.iter().position(|n| n.2.starts_with("Radio")).unwrap();
        notes.open(radio);
        goes(&mut notes, &mut cv, 900);
        tap(&mut notes, kit::KEY_RIGHT + 22.0, 66.0);
        assert!(notes.page == Page::List && notes.book.notes.len() == 3, "it goes when the list is there");
        goes(&mut notes, &mut cv, 1800);
        assert_eq!(notes.bars().iter().map(|b| b.first.as_str()).collect::<Vec<_>>(), ["Water", "Tape for Sunday"]);
        assert!(notes.notice.is_none() && notes.swipe.due().is_some() && notes.taken.last().is_some_and(|t| t.1 .2.starts_with("Radio")));
    }

    /// `SHOTS=DIR cargo test -p faceplate-notes pictures`: both pages in every state, with DARK=1 in the dark.
    #[test]
    fn pictures() {
        if !kit::shots::wanted() {
            return;
        }
        let _look = dressed(fp::look::PHONE_BASE);
        kit::shots::wear(&[]);
        let shoot = |name: &str, change: &dyn Fn(&mut Notes, &mut Canvas)| {
            let mut notes = fresh(name);
            let now = violet::time::now_utc();
            let more = ["One line", "Donaudampfschifffahrtsgesellschaft and other words nobody needs\nLong", "Shopping\nMilk\nBread", "Ideas\nA clock that shows the tide", "Letter\nDear all, it was a long summer and nobody wrote", "Packing\nBoots, rope, the small stove", "Songs\nTwo for the road"];
            if name != "3-none" {
                notes.book.notes.extend(more.iter().enumerate().map(|(n, t)| (now - 86400 * (7 + n as i64), now - 86400 * (7 + n as i64), t.to_string())));
            }
            let mut cv = Canvas::new(violet::W, violet::H);
            change(&mut notes, &mut cv);
            notes.draw(&mut cv);
            kit::shots::keep(&format!("notes-{name}"), &cv);
        };
        shoot("1-list", &|_, _| {});
        shoot("2-end", &|n, _| n.scroll = n.most_scroll());
        shoot("3-none", &|n, _| n.book.notes.clear());
        shoot("4-search", &|n, cv| { tap(n, 120.0, st::BELOW + 28.0); goes(n, cv, 900); for c in "ra".chars() { n.input(Key::Typed(c)); } goes(n, cv, 100) });
        shoot("5-note", &|n, cv| { n.book.notes[0].2 += "\n\nAsk at the school which hours the gate is open. Two cups for everybody, and the rest into the tank behind the shed."; n.open(0); goes(n, cv, 900) });
        shoot("6-writing", &|n, cv| { n.open(0); goes(n, cv, 900); tap(n, 180.0, 600.0); goes(n, cv, 900) });
        shoot("7-long", &|n, cv| { n.book.notes[0].2 = (1..=40).map(|k| format!("Line {k} of a long list of things\n")).collect(); n.open(0); goes(n, cv, 900); n.text_scroll = 300.0 });
        shoot("8-new", &|n, cv| { n.write_new(); goes(n, cv, 1700) });
        shoot("9-pushed", &|n, cv| {
            n.draw(cv);
            let (r, now) = (n.hits[1].1, Instant::now());
            for i in 0..=12u32 {
                n.stamp = fp::back::touch_time(now) + 16_000 * u64::from(i);
                n.touch(if i == 0 { device::TOUCH_DOWN } else { device::TOUCH_MOVE }, 640 - 25 * i as i32, (r.y0 + r.y1) / 2);
            }
            goes(n, cv, 700)
        });
        shoot("a-in-the-edge", &|n, cv| { n.draw(cv); n.bin_goes(n.book.notes[1].0); goes(n, cv, 1600) });
    }

    #[test]
    fn large_type_moves_the_head_and_raises_the_bars() {
        // handoff/screens/look-large-type-notes.json (Round 23): the field 108, the first bar 172
        let _look = dressed(&[("typeScale", "large"), ("form", "faceplate"), ("look", "Faceplate"), ("theme", "ivory")]);
        let notes = fresh("large");
        assert_eq!(frame(0.0, key_height(0.0)).search, 108.0);
        assert_eq!(frame(0.0, key_height(0.0)).window.0, 172.0);
        let heights: Vec<f32> = notes.bars().iter().map(|b| b.height).collect();
        assert_eq!(heights, [68.0, 68.0, 68.0]);
        // (8 Dec: 9 in Inter)
        assert_eq!(baseline(&notes.fonts, fp::t().heading) - baseline(&notes.fonts, fp::t().fine), 9.0);
    }

    #[test]
    fn edits_follow_the_note_caret_across_lines_and_preserve_the_suffix() {
        let _look = dressed(&[]);
        let mut notes = fresh("caret");
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.book.notes[0].2 = format!("é 猫\n{}", "line\n".repeat(40));
        notes.open(0);
        goes(&mut notes, &mut cv, 1300);
        let end = notes.book.notes[0].2.len();
        notes.typing = true;
        goes(&mut notes, &mut cv, 900);
        notes.body.at_end();
        notes.follow();
        assert!(notes.body.at(&notes.book.notes[0].2) == end && notes.text_scroll > 0.0);
        notes.text_scroll = 0.0;
        goes(&mut notes, &mut cv, 60);
        // (right before the sign: `on` is a letter into it)
        let (x, y) = on(&notes, "猫");
        tap(&mut notes, x - 7.0, y);
        goes(&mut notes, &mut cv, 60);
        notes.input(Key::Go);
        notes.input(Key::Typed('A'));
        assert!(notes.book.notes[0].2.starts_with("é \nA猫\n"), "{:?}", &notes.book.notes[0].2[..12]);
        assert_eq!(notes.body.at(&notes.book.notes[0].2), "é \nA".len());
        assert_eq!(notes.text_scroll, 0.0);
        notes.input(Key::Back);
        notes.input(Key::Back);
        assert_eq!(notes.body.at(&notes.book.notes[0].2), "é ".len());
        assert_eq!(notes.book.notes[0].2.len(), end);
        assert!(notes.book.notes[0].2.starts_with("é 猫\n"));
    }

    #[test]
    fn a_note_is_laid_out_as_it_is_typed() {
        let _look = dressed(&[]);
        let f = Typography::load();
        let style = fp::t().heading;
        let text = "Water\nPump behind the school works again. Bring the blue canister.";
        let lines: Vec<&str> = lay(&f, style, text, 312.0).iter().map(|&(a, b)| &text[a..b]).collect();
        assert_eq!(lines, ["Water", "Pump behind the school works again. ", "Bring the blue canister."]);
        // every character is kept: a space at the end moves the caret, an empty line is a line
        let spaced = "a  b \n\nc";
        let lines: Vec<&str> = lay(&f, style, spaced, 312.0).iter().map(|&(a, b)| &spaced[a..b]).collect();
        assert_eq!(lines, ["a  b ", "", "c"]);
        assert_eq!(lay(&f, style, "", 312.0), [(0, 0)]);
        // a word wider than the line breaks inside it, and nothing is lost
        let long = "m".repeat(80);
        let parts = lay(&f, style, &long, 312.0);
        assert!(parts.len() > 1 && parts.iter().all(|&(a, b)| f.width(style, &long[a..b]) <= 312.0));
        assert_eq!(parts.iter().map(|&(a, b)| b - a).sum::<usize>(), long.len());
        let family = "👨‍👩‍👧‍👦";
        let emojis = family.repeat(4);
        let parts = lay(&f, style, &emojis, f.width(style, family) + 0.1);
        assert_eq!(parts.iter().map(|&(a, b)| &emojis[a..b]).collect::<Vec<_>>(), [family; 4]);
    }

    #[test]
    fn a_deleted_note_comes_back_where_it_stood() {
        let _look = dressed(&[]);
        let mut notes = fresh("undo");
        let before: Vec<String> = notes.book.notes.iter().map(|n| n.2.clone()).collect();
        notes.erase(1);
        assert_eq!(notes.book.notes.len(), 2);
        assert!(matches!(notes.notice.as_ref().map(|n| &n.said), Some(Said::Deleted(1, _))));
        // once it has dropped in it stands 12 under the band (round 18), in the middle, with its key
        notes.notice.as_mut().unwrap().drop.set(1.0);
        let ((x, y, w, _), key) = notes.notice_boxes().unwrap();
        assert!(key.is_some());
        assert_eq!(y, TOP + space::S12);
        assert!((x + w / 2.0 - W / 2.0).abs() < 0.01);
        assert!(notes.undo_hit(W / 2.0, y + 8.0));
        notes.undo();
        let after: Vec<String> = notes.book.notes.iter().map(|n| n.2.clone()).collect();
        assert_eq!(after, before);
        assert!(notes.notice.is_none());
        // and it was saved: a new start reads the same three notes
        assert_eq!(Book::load(&notes.base).unwrap().notes.len(), 3);
    }

    #[test]
    fn a_search_narrows_the_list_and_an_empty_note_is_thrown_away() {
        let _look = dressed(&[]);
        let mut notes = fresh("search");
        notes.search = "RADIO ".into();
        assert_eq!(notes.bars().iter().map(|b| b.index).collect::<Vec<_>>(), [1]);
        notes.search = "nothing says this".into();
        assert!(notes.bars().is_empty());
        notes.search.clear();
        // a new note is opened to be written in; left empty, it is gone again
        notes.write_new();
        assert_eq!((notes.page, notes.book.notes.len()), (Page::Edit(3), 4));
        assert_eq!(notes.bars().len(), 3, "a note just begun is not in the list yet");
        notes.pane = None;
        notes.typing = true;
        for ch in "Hi".chars() {
            notes.input(Key::Typed(ch));
        }
        notes.input(Key::Go);
        assert_eq!(notes.book.notes[3].2, "Hi\n");
        assert_eq!(notes.lines.len(), 2);
        for _ in 0..3 {
            notes.input(Key::Back);
        }
        notes.close();
        assert_eq!((notes.page, notes.book.notes.len(), notes.typing), (Page::List, 3, false));
    }

    #[test]
    fn the_delete_key_of_a_note_leaves_it_and_offers_it_back() {
        let _look = dressed(&[]);
        let mut notes = fresh("trash");
        notes.open(0);
        notes.pane = None;
        notes.delete_open();
        assert_eq!((notes.page, notes.book.notes.len()), (Page::List, 2));
        assert!(matches!(notes.notice.as_ref().map(|n| &n.said), Some(Said::Deleted(0, _))));
        assert!(notes.pane.as_ref().is_some_and(|p| p.way == Way::Out));
    }

    /// Notes with a note open, as its loop runs it (violet::faceplate::swiped).
    struct Runs(Fresh, Canvas, bool);
    impl Runs {
        fn new(name: &str, typing: bool) -> Runs {
            let mut notes = fresh(name);
            notes.open(0);
            notes.pane = None;
            if typing {
                notes.typing = true;
                notes.kb_on = true;
                notes.keys.stand();
                notes.follow();
            }
            while notes.draw_ahead() {}
            let mut cv = Canvas::new(violet::W, violet::H);
            notes.draw(&mut cv);
            Runs(notes, cv, false)
        }
    }
    impl fp::swiped::Page for Runs {
        fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, _: Instant) {
            self.0.stamp = t_us;
            self.2 |= self.0.touch(kind, x, y);
        }
        fn picture(&mut self, _: Instant) -> Option<f32> {
            self.2 |= self.0.step();
            if std::mem::take(&mut self.2) {
                self.0.draw(&mut self.1);
            }
            self.0.pane.as_ref().map(|p| p.at.value * fp::SCALE)
        }
        fn wants(&self) -> bool {
            self.2 || self.0.wait() == Some(Duration::ZERO)
        }
        fn glass(&self) -> &Canvas {
            &self.1
        }
        fn whole(&mut self) -> Canvas {
            let mut c = Canvas::new(violet::W, violet::H);
            self.0.draw(&mut c);
            c
        }
    }

    /// 27 December: a note goes with the finger as even as the pictures come, rests where it rests and is drawn no more meanwhile, goes on as it went when it is let go, is
    /// gone soon, and nothing of it is seen after that; with its keyboard, too. (SWIPES=DIR: as pictures.)
    #[test]
    fn a_note_goes_with_the_finger_as_even_as_the_pictures_come() {
        for (look, more) in [("phone", fp::look::PHONE_BASE), ("faceplate", &[("form", "faceplate"), ("look", "Faceplate"), ("theme", "ivory")])] {
            let _look = dressed(more);
            for typing in [false, true] {
                let name = format!("notes-{look}{}", if typing { "-typing" } else { "" });
                // (from its edge, and from the middle of its words)
                for (at, x, y) in [("", 6.0, 300.0), ("-middle", 110.0, 420.0), ("-words", 190.0, 130.0)] {
                    fp::swiped::goes_back(|| Runs::new(&name, typing), &format!("{name}{at}"), x, y);
                    fp::swiped::comes_back(|| Runs::new(&name, typing), &format!("{name}{at}-stays"), x, y);
                }
            }
        }
    }

    /// The list under a note is drawn before anybody touches it, a part a turn, and is the list one finds; what is there is not drawn again, and what changes is.
    #[test]
    fn the_list_is_there_before_a_finger_wants_it() {
        let _look = dressed(fp::look::PHONE_BASE);
        let mut notes = fresh("ahead");
        assert!(!notes.draw_ahead(), "on the list itself there is none under it");
        notes.open(1);
        assert!(!notes.draw_ahead(), "while a note comes nothing is drawn beside it");
        notes.pane = None;
        assert_eq!((0..40).take_while(|_| notes.draw_ahead()).count(), 8);
        let mut list = Canvas::new(violet::W, violet::H);
        notes.draw_list(&mut list, false);
        fp::home_indicator(&mut list);
        assert!(notes.under.px[..] == list.px[..]);
        // the keyboard of the note is none of the list's, whose key stays at the foot
        notes.typing = true;
        notes.keys.stand();
        notes.ready.gone();
        notes.draw_under();
        assert!(notes.under.px[..] == list.px[..]);
        notes.book.notes[1].2.push_str("\nand more");
        assert!(notes.draw_ahead(), "it says something else now");
    }

    /// What the two pages of a swipe cost to draw: `cargo test --release -p faceplate-notes -- --ignored what_a_page_costs --nocapture`
    #[test]
    #[ignore]
    fn what_a_page_costs() {
        let _look = dressed(fp::look::PHONE_BASE);
        let mut notes = fresh("costs");
        let words = "Pump behind the school works again. Bring the blue canister, and a rope that is long enough for the well. ";
        notes.book.notes = (0..40).map(|n| (1_790_000_000 + n, 1_790_000_000 + n, format!("Note {n}\n{}", words.repeat(1 + n as usize % 30)))).collect();
        let mut c = Canvas::new(violet::W, violet::H);
        for n in [0, 29] {
            notes.open(n);
            notes.pane = None;
            let mut ms = |draw: &mut dyn FnMut(&mut Notes, &mut Canvas)| {
                (0..3).for_each(|_| draw(&mut notes, &mut c));
                let t = Instant::now();
                (0..20).for_each(|_| draw(&mut notes, &mut c));
                t.elapsed().as_secs_f64() * 1000.0 / 20.0
            };
            let (note, list) = (ms(&mut |a, c| a.shot_into(c, n, false)), ms(&mut |a, c| a.draw_list(c, false)));
            println!("note {n}: {note:.2} ms, the list under it {list:.2} ms");
        }
    }

    /// A note on its way is never landed by a touch: a tap elsewhere lets it glide on, a
    /// finger on its left edge catches it where it is and carries it from there, and a still
    /// release lets it go on to its place.
    #[test]
    fn a_note_on_its_way_is_caught_by_its_edge_and_never_landed() {
        let _look = dressed(&[]);
        let mut notes = fresh("catch");
        notes.open(0);
        let t0 = Instant::now();
        let mid = notes.pane.as_mut().unwrap().at.advance(t0 + Duration::from_millis(120));
        assert!(mid > 40.0 && mid < W - 40.0, "{mid}");
        let d = |v: f32| (v * fp::SCALE) as i32;
        // a touch on the note, away from its edge: it is not landed
        notes.stamp = 1_000;
        notes.touch(device::TOUCH_DOWN, d(mid + 100.0), d(400.0));
        let pane = notes.pane.as_ref().expect("still on its way");
        assert!(pane.at.moving() && pane.at.value == mid && !notes.back.has());
        notes.touch(device::TOUCH_UP, d(mid + 100.0), d(400.0));
        // a finger on its edge catches it where it is
        notes.stamp = 200_000;
        notes.touch(device::TOUCH_DOWN, d(mid + 5.0), d(400.0));
        let pane = notes.pane.as_ref().unwrap();
        assert!(notes.back.has() && !pane.at.moving() && pane.at.value == mid);
        // and it follows from where it was
        for (n, far) in [(1, 6.0), (2, 30.0)] {
            notes.stamp = 200_000 + 16_000 * n;
            notes.touch(device::TOUCH_MOVE, d(mid + 5.0 + far), d(400.0));
            notes.step();
            let v = notes.pane.as_ref().unwrap().at.value;
            assert!((v - (mid + far)).abs() < 1.0, "{v} {mid}");
        }
        // let go still where it was caught: it goes on in
        let mut notes = fresh("catch-still");
        notes.open(0);
        let mid = notes.pane.as_mut().unwrap().at.advance(Instant::now() + Duration::from_millis(120));
        notes.stamp = 1_000;
        notes.touch(device::TOUCH_DOWN, d(mid + 5.0), d(400.0));
        notes.stamp = 60_000;
        notes.touch(device::TOUCH_UP, d(mid + 5.0), d(400.0));
        let pane = notes.pane.as_ref().unwrap();
        assert!(!notes.back.has() && pane.at.moving() && pane.at.target == 0.0 && pane.way == Way::In);
    }

    /// The note drawn back by its edge is the note as it stands: a picture left over from a
    /// note that landed while the finger was down is drawn again, never shown stale.
    #[test]
    fn a_back_swipe_never_shows_a_stale_picture_of_the_note() {
        let _look = dressed(&[]);
        let mut notes = fresh("stale");
        notes.open(0);
        let d = |v: f32| (v * fp::SCALE) as i32;
        // a finger in the strip while the note is still on its way (far from its edge)
        notes.stamp = 1_000;
        notes.touch(device::TOUCH_DOWN, d(5.0), d(400.0));
        assert!(notes.pane.is_some() && !notes.back.has());
        // the note lands under the finger: its picture is kept as the spare
        notes.pane.as_mut().unwrap().at.set(0.0);
        notes.step();
        assert!(notes.pane.is_none() && notes.spare.is_some());
        // and what it shows changes (without its keyboard here, so the picture holds still)
        notes.typing = false;
        notes.keys = Keyboard::with_action("return");
        notes.book.notes[0].2 = "Something else entirely".into();
        notes.stamp = 20_000;
        notes.touch(device::TOUCH_MOVE, d(40.0), d(402.0));
        let pane = notes.pane.as_ref().expect("drawn back by the edge");
        assert!(notes.back.has());
        assert!(pane.shot.px[..] == notes.shot(0, false).px[..], "the picture is the note as it stands");
    }

    #[test]
    fn a_note_and_the_notice_open_and_close_on_the_glide() {
        let _look = dressed(&[]);
        let mut notes = fresh("glide");
        notes.open(0);
        let t0 = Instant::now();
        // in from the right: never past its place, and at rest in the end (at its very start a
        // rounding may put it a hundred thousandth of a point back)
        let pane = notes.pane.as_mut().unwrap();
        let mut last = W;
        for ms in (0..1200).step_by(8) {
            let at = pane.at.advance(t0 + Duration::from_millis(ms));
            assert!(at >= 0.0 && at <= last + 1e-3, "{at} after {last}");
            last = at;
        }
        assert!(!pane.at.moving());
        // drawn back and thrown out: it goes on at the hand's speed, further on after 60 ms
        // than one let go still, and never past the glass's edge (the pane at rest is taken as it
        // is, so it sets off at once)
        let before = Instant::now();
        let mut still = Glide::at(0.0);
        still.leave(W, 0.0, before);
        notes.close_at(8000.0, before);
        let pane = notes.pane.as_mut().unwrap();
        let at = before + Duration::from_millis(60);
        assert!(pane.at.advance(at) > still.advance(at), "{} {}", pane.at.value, still.value);
        let mut most: f32 = 0.0;
        for ms in (0..1000).step_by(8) {
            most = most.max(pane.at.advance(before + Duration::from_millis(ms)));
        }
        assert!(most <= W && pane.at.value == W && !pane.at.moving());
        // the notice drops in on the opening glide, from rest: under a tenth of the way at the
        // first frame, nine tenths or more after one response
        notes.pane = None;
        let before = Instant::now();
        notes.say(Said::Failed);
        let t1 = Instant::now();
        let mut drop = notes.notice.as_ref().unwrap().drop;
        assert!(drop.target == 1.0 && drop.moving());
        assert!(drop.advance(before + Duration::from_millis(16)) < 0.1);
        assert!(drop.advance(t1 + Duration::from_secs_f32(fp::spring::GLIDE_OPEN)) >= 0.9);
    }

    #[test]
    fn a_bar_is_drawn_in_the_roles_of_a_box_on_the_ground_of_the_look() {
        // handoff/screens/colours-graphite-notes.json (Round 23): ground 800, boxes 700; the
        // first bar at 162, the search field at 98 in its own tone, `key-field`: under dark
        // boxes the well's step, here stone 800 (#353431), the ground's
        let _look = dressed(&[("ground", "800"), ("box", "700")]);
        let mut notes = fresh("graphite");
        let mut cv = Canvas::new(violet::W, violet::H);
        notes.draw(&mut cv);
        let rgb = |x: f32, y: f32| cv.get(fp::px(x), fp::px(y)) & 0x00ff_ffff;
        assert_eq!(rgb(6.0, 400.0), 0x353431);
        assert_eq!(rgb(180.0, 176.0), 0x4B4A46);
        // (the reference draws the field in the ground's own tone here, #353431; the owner asked
        // that it always stand a little apart, so where the rule gives the ground the port takes
        // the pressed step: parts::field_tone)
        assert_eq!(rgb(180.0, 112.0), fp::parts::field_tone() & 0x00ff_ffff);
        assert_ne!(rgb(180.0, 112.0), 0x353431, "the field stands apart from the ground");
        // the large key is the black key of the boxes: on a dark box it is light
        assert_eq!(rgb(20.0, 715.0), 0xBEBDB4);
        assert_eq!(notes.hits.len(), 3);
    }
}
