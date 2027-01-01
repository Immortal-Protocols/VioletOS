//! Recorder as Faceplate draws it (os/apps/recorder.js): the recordings, one recording, a
//! recording being made, and what was deleted. Capture and playback are audio.rs, untouched.
mod audio;
mod kit;
mod library;
mod motion;
mod studio;
use audio::{Capture, Player, Update};
use kit::{Item, Kit, Part, Size, H, W};
use library::{day, short, Clip, Library, COLUMNS, RATE};
use std::{
    cell::{Cell, RefCell},
    fs,
    hash::{Hash, Hasher},
    sync::{mpsc::RecvTimeoutError, Arc},
    time::{Duration, Instant},
};
use violet::{
    device,
    faceplate::{
        self as fp,
        parts::{self, Row, Tone, Trail, FULL},
        spring::Glide,
        swipe::{LetGo, Moved, Swipe},
        tokens::{gesture, layout, press, size, space},
    },
    keyboard::{Key, Keyboard},
    shop::ready::Ready,
    Canvas, Fonts, Rect, Screen,
};
// the waveform's clock (perf-5): a clock locked to the frames
use violet::frame::Readout;

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
enum Page {
    Library,
    Deleted,
    Live,
    Detail,
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
enum Sheet {
    None,
    More,
    Options,
    Rename,
    Trim,
    Erase,
}

/// What a finger can be on.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
enum Hit {
    Back,
    /// The bar a search that found nothing offers: it hands the words to the agent.
    Offer,
    /// The search field, and the quiet key in it that clears it.
    Search,
    Clear,
    Record,
    Bar(usize),
    Deleted,
    Recover(usize),
    Erase,
    Pause,
    Finish,
    Play,
    More,
    CancelTrim,
    ApplyTrim,
    Undo,
    /// A line of the menu.
    Item(usize),
    /// A part of the sheet.
    Part(usize),
    /// A row of the list in the sheet of options.
    Row(usize),
    /// Beside the menu or the sheet: it closes.
    Outside,
}

/// What a finger that is down is doing.
#[derive(Copy, Clone, PartialEq, Debug)]
enum Drag {
    None,
    Scroll,
    /// The waveform moves under the fixed playhead.
    Wave { from: usize, playing: bool },
    Overview,
    /// One of the two handles of a trim: the first (true) or the second.
    Handle(bool),
    /// The bar of the playback speed.
    Speed,
    /// A sheet pulled down by the finger (sheet.js): where it stood (a share of its way) and
    /// its way (logical px).
    Sheet { from: f32, travel: f32 },
    /// A page from the right (the recently deleted, a recording), wherever nothing on it is pushed
    /// sideways itself: a finger that goes across draws it back. True when the list lies there, which
    /// is the finger's if it goes up or down.
    Edge(bool),
}

struct Down {
    x: f32,
    y: f32,
    drag: Drag,
    moved: bool,
    /// The slop taken out once a sheet's drag was recognised.
    oy: f32,
    /// The finger's samples by the touch's own times (gesture.js Tracker).
    trail: fp::spring::Tracker,
}

/// A stand-in for the microphone where there is none (the Mac host), as the reference has
/// one: the same syllables, a column every twentieth of a second. With a limit it gives that
/// many seconds and then no more, so a picture of it can be taken.
struct StandIn {
    columns: Vec<f32>,
    given: usize,
    limit: Option<usize>,
    next: Instant,
}

/// `VIOLET_RECORDER_INPUT=simulated` or `simulated:4.2` (seconds, then it holds).
fn stand_in_asked(value: Option<&str>) -> Option<Option<f32>> {
    let rest = value?.strip_prefix("simulated")?;
    match rest.strip_prefix(':') {
        Some(seconds) => seconds.parse().ok().map(Some),
        None if rest.is_empty() => Some(None),
        None => None,
    }
}

struct Notice {
    heading: String,
    message: String,
    /// The recording that comes back with Undo.
    undo: Option<usize>,
    until: Instant,
}

struct Recorder {
    book: Library,
    page: Page,
    sheet: Sheet,
    index: usize,
    capture: Option<Capture>,
    stand_in: Option<StandIn>,
    simulated: Option<Option<f32>>,
    finishing: bool,
    paused: bool,
    samples: usize,
    levels: Vec<f32>,
    pcm: Arc<Vec<i16>>,
    player: Option<Player>,
    position: usize,
    trim: Option<(usize, usize)>,
    name: String,
    /// What is typed into "Search recordings", and whether the field has the caret.
    search: String,
    typing: bool,
    /// How far the keyboard is up, 0 to 1: the deck rides on it and its key gives way.
    keyboard: Keyboard,
    on_keys: bool,
    notice: Option<Notice>,
    /// The list's physics (thrown, past its ends and back).
    scroll: fp::scroll::Scroller,
    /// The touch being handled was sampled at this time (`Event::t_us`).
    stamp: u64,
    /// The film of the bar that hands an empty search to the agent.
    offer: fp::parts::OfferClock,
    active: bool,
    /// A recording pushed to the left goes under the edge of the glass, which keeps it for a while (820 of the canvas).
    swipe: fp::taken::Taken,
    /// The one it keeps.
    taken: Vec<usize>,
    /// In Studio: what is asked in the phone's own box, and whether that still moves; the page under a box of the Recorder's, out of focus.
    ask: Option<(Sheet, fp::ask::Ask)>,
    asks: bool,
    /// The one whose page said it is to go: it goes into the edge as soon as the recordings are there.
    binned: Option<usize>,
    /// In Studio the slider of the speed, the two switches beside it, and when they moved on last.
    speed: fp::slider::Slider,
    switches: [fp::spring::Motion; 2],
    stepped: Option<Instant>,
    pressed: Option<Hit>,
    down: Option<Down>,
    /// The sheet on the screen: the one asked for (`sheet`), or one on its way down.
    drawn: Sheet,
    /// How far the drawn sheet stands under its place, and the menu's scale and fade (round 27:
    /// they come and go on the glide).
    rise: motion::Rise,
    pop: motion::Pop,
    /// A page from the right drawn back by its edge (logical px from its place): with the finger
    /// that has it (`back`: every picture says where it is then, violet::faceplate::swipe), and
    /// gliding back with the hand's speed when let go short (os/pane.js).
    carry: Glide,
    back: Swipe,
    /// The keys going down and coming back on the spring `press` (2 px an edge).
    presses: parts::Presses,
    /// The page the keys were last drawn on: a page drawn anew has its keys at rest.
    keys_page: std::cell::Cell<Option<Page>>,
    /// The hand that drew a page away: its speed, and where and when the page was seen last, once.
    thrown: Option<LetGo>,
    /// The menu is drawn here at rest while it scales, then put on the screen.
    scratch: std::cell::RefCell<Option<Canvas>>,
    /// What the scratch picture holds: the menu with this line pressed (drawn once a change,
    /// not every frame it scales: perf-6).
    scratch_holds: Cell<Option<Option<usize>>>,
    /// The time the waveform is drawn at, and its clock (perf-5).
    readout: Readout,
    wave_t: f32,
    /// The recordings the list shows, worked out once per change of the library or of the
    /// search, with the fingerprint of what they came from (perf-12: a Vec and lowercased
    /// strings several times a frame).
    shown_list: RefCell<(u64, Vec<usize>)>,
    /// What a bar of the list says, per recording (the day, the time, the fitted title), kept
    /// until its recording changes (perf-12).
    bar_words: RefCell<Vec<(u64, String, String, String)>>,
    /// The parts of the sheet drawn, kept until what they say changes (perf-12).
    parts_kept: RefCell<Option<(u64, Vec<Part>)>>,
    /// The row to what was deleted, by the count it shows (perf-12).
    deleted_kept: RefCell<Option<(usize, Row)>>,
    /// Counts changes to the keyboard's own picture (a key under a finger, the letter shown
    /// over it), which the frame's key cannot see.
    keyboard_gen: u64,
    /// Where the caret is another one than in the picture before.
    caret: Option<Rect>,
    /// What is written, in the search or in a name: its caret, and what a finger does with it.
    field: violet::select::Field,
    /// (Studio) The menu of a recording comes out of its key as a drop, and goes back into that (violet::faceplate::pours); how wide it is, once that was measured.
    pour: Option<fp::pours::Pour>,
    poured: Option<Instant>,
    menu_wide: std::cell::Cell<f32>,
    /// The instant of the frame being drawn (`frame::time`, set by `tick`).
    at: Instant,
}

/// What the microphone hears now, 0 to 1: its peak while a recording runs, nothing while it
/// is paused or there is none. Home's tile moves with it (HANDOFF round 15).
#[allow(dead_code)]
fn level_now(app: &Recorder) -> f32 {
    let recording = (app.capture.is_some() || app.stand_in.is_some()) && !app.paused && !app.finishing;
    if recording { app.levels.last().copied().unwrap_or(0.).clamp(0., 1.) } else { 0. }
}

/// The keys of the deck carry a word, or their icon alone: one setting, and it shows at once.
fn word(label: &'static str) -> &'static str {
    if fp::look().settings.is("recKeys", "icons") { "" } else { label }
}

/// The height of the Record key: a module, 63 in Studio (owner-recorder).
fn record_height() -> f32 {
    if studio::on() { fp::studio::KEY_H } else { Size::Key.height() }
}

/// The search field's height: a control, 52 in Studio.
fn field_height() -> f32 {
    if studio::on() { fp::studio::SEARCH_H } else { size::CONTROL_MD }
}

fn bar_height() -> f32 {
    if studio::on() {
        return fp::studio::ROW_H;
    }
    2. * layout::PAD + fp::t().heading.line + layout::STACK_XS + fp::t().caption.line
}
/// Nothing to show is one line.
fn none_height() -> f32 {
    if studio::on() { 60. } else { fp::t().readout_sm.line }
}

/// Where the waveform and the time under it stand between a heading and the deck.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Stage {
    wave: f32,
    height: f32,
    clock: f32,
    /// The overview strip with its two handles, while trimming.
    overview: Option<f32>,
}

/// Where the heading of a page stands (it has no title): 16 under the bar of 48 that holds
/// the back key (recorder-detail measures 100). A page's title stands higher since round 25
/// (`parts::title_top(true)`), the heading of a recording does not.
fn page_top() -> f32 {
    parts::title_top(false) + size::CONTROL_MD
}

/// The waveform is four and a half modules high where there is room, never under two, and
/// stands with the time in the middle of what the heading and the deck leave free.
fn stage(page: bool, deck_rows: usize, trimming: bool) -> Stage {
    if studio::on() {
        return studio::stage(trimming);
    }
    let u = kit::module();
    let lines = fp::t().readout_sm.line;
    let top = if page { page_top() } else { parts::title_top(false) } + 2. * lines + layout::STACK_MD;
    let bottom = kit::deck_top(deck_rows) - layout::SEAM - layout::STACK_LG;
    let trim = if trimming { layout::STACK_MD + size::CONTROL_MD + layout::STACK_SM + fp::t().data.line } else { 0. };
    let rest = layout::STACK_MD + fp::t().readout_lg.line + trim;
    let height = (bottom - top - rest).clamp(2. * u, 4.5 * u);
    let wave = top + ((bottom - top - rest - height) / 2.).max(0.);
    let clock = wave + height + layout::STACK_MD;
    Stage { wave, height, clock, overview: trimming.then_some(clock + fp::t().readout_lg.line + layout::STACK_MD) }
}

const PIXELS_A_SECOND: f32 = 60.;

/// Where the strip of the whole recording begins while it is cut, and how wide it is.
fn strip() -> (f32, f32) {
    if studio::on() { (studio::STRIP[0], studio::STRIP[2]) } else { (layout::INSET, W - 2. * layout::INSET) }
}

/// How far behind the latest report (a buffer of the microphone, a chunk of the player) the
/// waveform is shown, in seconds: a report's worth, so it never shows what was not heard yet,
/// and a frame more, so a report that comes a little late never holds it still for a frame
/// (perf-5: with no room it stopped and went on whenever a buffer was late).
fn wave_lag(report: f64) -> f64 {
    report + violet::frame::PERIOD.as_secs_f64()
}

/// The waveform that slides under a fixed playhead (`drawWave` in the reference, as written):
/// thin round bars, what was heard in ink and what is to come in grey, on its time scale.
fn wave(cv: &mut Canvas, k: &Kit, levels: &[f32], t: f32, y: f32, height: f32) {
    let g = fp::g();
    // a canvas has whole pixels: its height rounds, and it stands on a whole device pixel
    let (y, h) = ((y * fp::SCALE).floor() / fp::SCALE, height.round());
    // (the time scale under the sound: in Studio in the page's own type, each second in the middle under its line)
    let (cx, ruler) = ((W / 2.).round(), if studio::on() { 32. } else { space::S24 + space::S2 });
    let (base, bar) = (h - ruler, size::STROKE_MARK);
    let (mid, amp) = (base / 2., base / 2. - space::S12);
    let rate = COLUMNS as f32;
    let dev = |v: f32| v * fp::SCALE;
    let to_come = kit::over(g.chassis, g.line_strong);
    // (round 42, the owner: "all the dotted stuff is no longer our visual identity") in Studio
    // silence is one quiet line across, under the sound, and there are no hairlines
    let studio = studio::on();
    if studio {
        cv.fill(fp::bounds(0., y + mid.round() - 0.5, W, size::STROKE_HAIR), to_come);
    }
    if !levels.is_empty() {
        let first = ((t - cx / PIXELS_A_SECOND) * rate).floor().max(0.) as usize;
        let last = (((t + (W - cx) / PIXELS_A_SECOND) * rate).ceil().max(0.) as usize).min(levels.len() - 1);
        for (i, level) in levels.iter().enumerate().take(last + 1).skip(first) {
            // on a whole device pixel: the wave slides 2 device px every frame, at any speed
            // of playback, with no hiccup where the reference's whole points rounded
            let x = fp::snap(cx + (i as f32 / rate - t) * PIXELS_A_SECOND);
            let half = (level * amp).max(bar / 2.);
            let tone = if x <= cx { g.ink_1 } else { to_come };
            // a bar with round ends: two discs and what lies between them
            let (r, top, foot) = (dev(bar / 2.), dev(y + mid - half), dev(y + mid + half));
            cv.circle(dev(x), top + r, r, tone);
            cv.circle(dev(x), foot - r, r, tone);
            cv.fill(Rect::new((dev(x) - r) as i32, (top + r).round() as i32, (dev(x) + r) as i32, (foot - r).round() as i32), tone);
        }
    }
    // the time scale lies under the sound, on the line the playhead stands on; and the same
    // line lies over it (round 27, "the recorder app misses a top line": the sound lies between two)
    let line = kit::stack(g.chassis, &[g.line]);
    if !studio {
        cv.fill(fp::bounds(0., y + base, W, size::STROKE_HAIR), line);
        cv.fill(fp::bounds(0., y, W, size::STROKE_HAIR), line);
    }
    let fine = fp::Style { tracking_em: 0., ..fp::t().fine };
    let from = (((t - cx / PIXELS_A_SECOND) * 2.).floor() / 2.).max(0.);
    let mut half_seconds = (from * 2.) as i32;
    while half_seconds as f32 / 2. <= t + (W - cx) / PIXELS_A_SECOND + 0.5 {
        let second = half_seconds as f32 / 2.;
        let x = fp::snap(cx + (second - t) * PIXELS_A_SECOND);
        let whole = half_seconds % 2 == 0;
        let tick = match (studio, whole) {
            (true, whole) => if whole { 8. } else { 4. },
            (_, true) => ruler - space::S4 - space::S2,
            _ => space::S4 + size::STROKE_HAIR,
        };
        cv.fill(fp::bounds(x, y + base, size::STROKE_HAIR, tick), to_come);
        if !studio {
            cv.fill(fp::bounds(x, y + base, size::STROKE_HAIR, size::STROKE_HAIR), kit::stack(g.chassis, &[g.line, g.line_strong]));
        }
        if whole && studio {
            let (style, says) = (violet::shop::parts::body(), short(second));
            k.f.label(cv, style, &says, x - k.f.width(style, &says) / 2., y + base + 12., violet::shop::parts::SOFT);
        } else if whole {
            k.f.label(cv, fine, &short(second), x + space::S4, y + h - (space::S8 - size::STROKE_HAIR) - k.baseline(fine), g.ink_2);
        }
        half_seconds += 1;
    }
    // the playhead
    cv.fill(fp::bounds(cx - bar / 2., y, bar, base), now_ink());
    cv.circle(dev(cx), dev(y + base), dev(space::S4), now_ink());
}
/// Now, on both tracks: black, and white in the dark. (28 December, the owner: "why is the recorder audio track line in this orange tone and not black?") The looks before Studio have their accent for it.
fn now_ink() -> violet::Color {
    if fp::studio::on() { fp::g().ink_1 } else { fp::g().accent }
}

/// The whole recording in one strip (`drawOverview`): what is played, what is to come, and
/// what a trim leaves out.
fn overview(cv: &mut Canvas, levels: &[f32], duration: f32, t: f32, trim: Option<(f32, f32)>, x0: f32, y: f32, w: f32) {
    let g = fp::g();
    let (h, bar) = (size::CONTROL_MD, size::STROKE_MARK);
    let dev = |v: f32| v * fp::SCALE;
    let mut x = 1.;
    while x < w && !levels.is_empty() && duration > 0. {
        let time = x / w * duration;
        let level = levels[((time * COLUMNS as f32) as usize).min(levels.len() - 1)];
        let half = (level * (h / 2. - space::S4)).max(bar / 2.);
        let inside = trim.is_none_or(|(a, b)| time >= a && time <= b);
        let tone = if !inside { kit::over(g.chassis, g.line) } else if time <= t { g.ink_1 } else { kit::over(g.chassis, g.line_strong) };
        let (r, top, foot) = (dev(bar / 2.), dev(y + h / 2. - half), dev(y + h / 2. + half));
        cv.circle(dev(x0 + x), top + r, r, tone);
        cv.circle(dev(x0 + x), foot - r, r, tone);
        cv.fill(Rect::new((dev(x0 + x) - r) as i32, (top + r).round() as i32, (dev(x0 + x) + r) as i32, (foot - r).round() as i32), tone);
        x += 3.;
    }
    let at = if duration > 0. { (t / duration * w).round() } else { 0. };
    cv.fill(fp::bounds(x0 + at - bar / 2., y, bar, h), now_ink());
}

impl Recorder {
    fn new(book: Library, simulated: Option<Option<f32>>) -> Self {
        Self {
            book,
            page: Page::Library,
            sheet: Sheet::None,
            index: 0,
            capture: None,
            stand_in: None,
            simulated,
            finishing: false,
            paused: false,
            samples: 0,
            levels: vec![],
            pcm: Arc::default(),
            player: None,
            position: 0,
            trim: None,
            name: String::new(),
            search: String::new(),
            typing: false,
            keyboard: Keyboard::with_action("done").travels(violet::keyboard::FOOT_WAY),
            on_keys: false,
            notice: None,
            scroll: fp::scroll::Scroller::new(1.0, 0.0),
            stamp: 0,
            offer: Default::default(),
            active: true,
            swipe: fp::taken::Taken::default().stacks(),
            taken: Vec::new(),
            ask: None,
            asks: false,
            binned: None,
            speed: studio::speeds(),
            switches: [fp::spring::Motion::at(0.), fp::spring::Motion::at(0.)],
            stepped: None,
            pressed: None,
            down: None,
            drawn: Sheet::None,
            rise: Default::default(),
            carry: Glide::at(0.),
            back: Swipe::default(),
            presses: Default::default(),
            keys_page: Default::default(),
            thrown: None,
            pop: Default::default(),
            scratch: Default::default(),
            scratch_holds: Cell::new(None),
            readout: Readout::default(),
            wave_t: 0.0,
            shown_list: RefCell::new((0, Vec::new())),
            bar_words: RefCell::new(Vec::new()),
            parts_kept: RefCell::new(None),
            deleted_kept: RefCell::new(None),
            keyboard_gen: 0,
            caret: None,
            field: violet::select::Field::new(80),
            pour: None,
            poured: None,
            menu_wide: Default::default(),
            at: Instant::now(),
        }
    }

    fn list(&self, deleted: bool) -> Vec<usize> {
        self.book.clips.iter().enumerate().filter(|(_, r)| r.deleted == deleted).map(|(i, _)| i).collect()
    }

    /// The recordings of the list: all of them, or those the search finds by name or by day.
    fn shown(&self) -> Vec<usize> {
        self.shown_ref().clone()
    }

    /// What the list shows comes from: the search and every recording's name, day and place.
    fn list_print(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.search.trim().hash(&mut h);
        for r in &self.book.clips {
            (r.deleted, &r.title, r.created).hash(&mut h);
        }
        h.finish()
    }

    /// The recordings of the list, worked out again only when the library or the search changed.
    fn shown_ref(&self) -> std::cell::Ref<'_, Vec<usize>> {
        let print = self.list_print();
        if self.shown_list.borrow().0 != print || print == 0 {
            let q = self.search.trim().to_lowercase();
            let mut kept = self.shown_list.borrow_mut();
            kept.1.clear();
            for (i, r) in self.book.clips.iter().enumerate() {
                if !r.deleted && (q.is_empty() || r.title.to_lowercase().contains(&q) || day(r.created).to_lowercase().contains(&q)) {
                    kept.1.push(i);
                }
            }
            kept.0 = print;
        }
        std::cell::Ref::map(self.shown_list.borrow(), |kept| &kept.1)
    }

    /// How many recordings were deleted (and may come back).
    fn deleted_count(&self) -> usize {
        self.book.clips.iter().filter(|r| r.deleted).count()
    }

    fn searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    /// How far the keyboard is up under the first screen, 0 to 1.
    fn lifted(&self) -> f32 {
        if self.page == Page::Library && (self.typing || (self.keyboard.moving() && self.sheet != Sheet::Rename)) { self.keyboard.up() } else { 0. }
    }

    /// The top of the deck's row on the first screen: it rides on the keyboard and stays as
    /// high as it is.
    fn deck_row(&self) -> f32 {
        // (the room under the deck closes to one small step as the keyboard comes up: round 18)
        let up = self.lifted();
        let foot = violet::keyboard::foot(up);
        H - violet::keyboard::HEIGHT * up - foot - violet::keyboard::key_height(record_height(), up)
    }

    /// The key across that row: its top and its height. While the keyboard is up the key is
    /// a control high, in the middle of its row (HANDOFF round 17; `notes-typing.json`).
    fn record_frame(&self) -> (f32, f32) {
        // (the row gets low with the key: it ends 8 above the keyboard, design 2 December)
        let h = violet::keyboard::key_height(record_height(), self.lifted());
        (self.deck_row(), h)
    }

    /// The search field under the headline, pinned with it: 8 under the title (Round 23, the
    /// pattern's head).
    fn search_top(&self) -> f32 {
        if studio::on() { self.s_field() } else { parts::head_follows(false) }
    }

    fn set_typing(&mut self, on: bool) {
        if on && !self.typing {
            self.keyboard = Keyboard::with_action("search").leading().travels(violet::keyboard::FOOT_WAY);
            self.field.clear();
            self.field.at_end();
        }
        // the keyboard rises and falls by itself; the deck's key rides on it (round 18)
        if on { self.keyboard.show() } else if self.typing { self.keyboard.hide() }
        self.typing = on;
        self.on_keys &= on;
    }

    fn say(&mut self, heading: &str, message: &str) {
        if studio::on() {
            return self.s_say(heading, message);
        }
        self.notice = Some(Notice { heading: heading.into(), message: message.into(), undo: None, until: Instant::now() + Duration::from_secs(4) });
    }

    /// A recording goes to Recently deleted, and can come back.
    fn delete_clip(&mut self, index: usize) {
        self.book.clips[index].deleted = true;
        self.save();
        self.notice = Some(Notice { heading: "Recording deleted".into(), message: String::new(), undo: Some(index), until: Instant::now() + Duration::from_secs(4) });
    }

    /// The same for one that was pushed under the edge: that keeps it, so no notice asks.
    fn take_clip(&mut self, index: usize) {
        if let Some(clip) = self.book.clips.get_mut(index) {
            clip.deleted = true;
            self.taken.push(index);
            self.save();
        }
    }
    /// One whose own page said it is to go: its row goes under the edge, now that the recordings are there, as if it had been pushed there.
    fn bin_goes(&mut self, k: &Kit) {
        if self.page != Page::Library {
            return;
        }
        let Some(row) = self.binned.take().and_then(|i| self.shown_ref().iter().position(|&s| s == i).map(|row| (i, row))) else { return };
        let ((top, bottom), at) = (self.window(), self.bar_top(row.1));
        // (it has to be seen)
        let off = self.scroll.offset().max(at + bar_height() + layout::SEAM - (bottom - top)).min(at).clamp(0., self.most_scroll(k));
        self.scroll.set(off);
        if let Some((x, y, w, h)) = self.bar_frame(k, row.1) {
            self.swipe.sends(row.0, fp::bounds(x, y, w, h));
        }
    }
    /// Pulled out of there it is in the list again.
    fn bring_clip(&mut self) {
        if let Some(clip) = self.taken.pop().and_then(|i| self.book.clips.get_mut(i)) {
            clip.deleted = false;
            self.save();
        }
    }
    /// Recordings stand elsewhere in the library now: the edge keeps none of them any more (what was deleted lies in Recently deleted).
    fn forget_taken(&mut self) {
        self.swipe.clear();
        self.taken.clear();
    }

    fn save(&mut self) {
        if self.book.save().is_err() {
            self.say("Nothing was saved", "The library could not be written")
        }
    }

    fn open(&mut self, i: usize) {
        match self.book.clips[i].read() {
            Ok(pcm) => {
                self.levels = self.book.clips[i].levels(&pcm);
                self.pcm = Arc::new(pcm);
                self.index = i;
                self.position = 0;
                self.readout.reset(0.0);
                self.wave_t = 0.0;
                self.trim = None;
                self.page = Page::Detail;
            }
            Err(_) => self.say("Not opened", "The audio could not be read"),
        }
    }

    fn close_detail(&mut self) {
        self.player = None;
        self.trim = None;
        self.sheet = Sheet::None;
        self.page = Page::Library;
        self.pcm = Arc::default();
        self.levels.clear();
    }

    fn play(&mut self) {
        if self.player.take().is_some() {
            return;
        }
        let (a, b) = self.trim.unwrap_or((0, self.pcm.len()));
        if self.position + RATE / 20 >= b {
            self.position = a
        }
        self.position = self.position.clamp(a, b);
        self.readout.reset(self.position as f64 / RATE as f64);
        self.player = Some(Player::start(&self.book.clips[self.index], self.pcm.clone(), self.position, b));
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
        self.readout.reset(0.0);
        self.wave_t = 0.0;
        self.paused = false;
        self.finishing = false;
        self.page = Page::Live;
        // recording begins
        fp::feel::haptic("commit");
        match self.simulated {
            Some(limit) => {
                let columns = library::voice_peaks(&library::voice(600., id as u32));
                self.stand_in = Some(StandIn { columns, given: 0, limit: limit.map(|s| (s * COLUMNS as f32).round() as usize), next: Instant::now() + Duration::from_millis(1000 / COLUMNS as u64) });
            }
            None => self.capture = Some(Capture::start(id)),
        }
    }

    /// A recording has ended with `length` samples kept (or none): it joins the library.
    fn keep(&mut self, id: u64, length: Option<usize>, seed: Option<u32>, interrupted: bool) {
        self.page = Page::Library;
        match length {
            Some(n) if n >= RATE * 3 / 10 || (interrupted && n > 0) => {
                let mut clip = Clip::new(id, n, violet::time::now_utc());
                clip.seed = seed;
                let said = format!("{} · {}", clip.title, short(clip.duration()));
                self.forget_taken();
                self.book.clips.insert(0, clip);
                self.book.next = id + 1;
                self.save();
                // a recording kept
                fp::feel::haptic("success");
                if interrupted {
                    self.say("Recording interrupted", "What was heard is kept")
                } else {
                    self.say("Saved", &said)
                }
            }
            Some(_) if !interrupted => {
                let _ = fs::remove_file(library::path(id));
                self.say("Nothing was saved", "The recording was too short")
            }
            other => {
                if other == Some(0) {
                    let _ = fs::remove_file(library::path(id));
                }
                self.say("Nothing was saved", "Check the microphone and the storage")
            }
        }
    }

    fn finish(&mut self) {
        if self.finishing {
            return;
        }
        if let Some(cap) = &self.capture {
            self.finishing = true;
            cap.finish()
        } else if self.stand_in.take().is_some() {
            let id = self.book.next;
            self.keep(id, Some(self.samples), Some(id as u32), false);
        }
    }

    /// Bring everything to the frame `now` (`violet::frame::time`: the grid instant of the
    /// frame to be drawn, so every movement steps one period a frame, diag-perf M1). True when
    /// something on the screen changed.
    fn tick(&mut self, now: Instant) -> bool {
        self.at = now;
        let mut changed = false;
        let mut stopped = None;
        if let Some(capture) = &self.capture {
            while let Ok(u) = capture.updates.try_recv() {
                changed = true;
                match u {
                    Update::Samples(n, p, at) => {
                        self.samples = n;
                        self.levels.push(p);
                        self.readout.report(n as f64 / RATE as f64, at, 1.0, wave_lag(1.0 / COLUMNS as f64));
                    }
                    Update::Stopped(result, written) => {
                        stopped = Some((result, written));
                        break;
                    }
                }
            }
        }
        if let Some((result, written)) = stopped {
            self.capture = None;
            let id = self.book.next;
            match result {
                Ok(n) => self.keep(id, Some(n), None, false),
                Err(_) => self.keep(id, written, None, true),
            }
        }
        if let Some(sim) = &mut self.stand_in {
            let wall = Instant::now();
            if self.paused {
                sim.next = wall + Duration::from_millis(1000 / COLUMNS as u64);
            }
            while !self.paused && wall >= sim.next && sim.limit.is_none_or(|limit| sim.given < limit) {
                // one column of the stand-in's own waveform for every twentieth of a second
                self.levels.push(sim.columns[sim.given % sim.columns.len()]);
                sim.given += 1;
                self.samples = sim.given * RATE / COLUMNS;
                self.readout.report(self.samples as f64 / RATE as f64, sim.next, 1.0, wave_lag(1.0 / COLUMNS as f64));
                sim.next += Duration::from_millis(1000 / COLUMNS as u64);
                changed = true;
            }
        }
        if let Some(p) = &self.player {
            let (pos, at) = p.heard();
            if pos != self.position {
                self.position = pos;
                // (a chunk of 20 ms, at the speed it plays)
                let speed = f64::from(p.speed);
                self.readout.report(pos as f64 / RATE as f64, at, speed, wave_lag(0.02) * speed);
                changed = true;
            }
            if let Ok(result) = p.done.try_recv() {
                self.player = None;
                changed = true;
                if result.is_err() {
                    self.say("Not played", "There is no sound output")
                }
            }
        }
        // the waveform's time at this frame: the clock while it records or plays, else where it is
        let t = match self.page {
            Page::Live => self.readout.frame(now),
            Page::Detail if self.player.is_some() => self.readout.frame(now),
            Page::Detail => {
                self.readout.reset(self.position as f64 / RATE as f64);
                self.readout.shown()
            }
            _ => 0.0,
        } as f32;
        changed |= t != self.wave_t;
        self.wave_t = t;
        if self.notice.as_ref().is_some_and(|n| Instant::now() >= n.until) {
            self.notice = None;
            changed = true;
        }
        if self.scroll.moving() {
            self.scroll.step(now);
            changed = true;
        }
        if self.keyboard.moving() {
            self.keyboard.advance(now);
            changed = true;
        }
        if self.sheet == Sheet::Rename || self.typing {
            let (keys, redraw) = self.keyboard.tick();
            if redraw || !keys.is_empty() {
                self.keyboard_gen += 1;
                changed = true;
            }
            for key in keys {
                self.type_key(key);
            }
            // (and the caret goes and comes: only that is drawn for it)
            self.caret = if studio::on() {
                if self.field.step(self.written(), &self.keyboard) {
                    self.keyboard_gen += 1;
                    changed = true;
                }
                if self.field.took() {
                    (self.down, self.pressed) = (None, None);
                }
                self.field.lives(self.written()).into_iter().reduce(|a, b| a.union(b))
            } else {
                violet::select::behind_turns().1
            };
            changed |= self.caret.is_some();
        }
        // the bar's film plays while a search finds nothing: a frame when it steps (12 a
        // second), not at every frame of the panel (perf-8)
        let offered = !studio::on() && self.page == Page::Library && self.searching() && self.shown_ref().is_empty();
        self.offer.track(if offered { Some(self.search.trim()) } else { None });
        changed |= self.offer.changed();
        changed |= self.settle(now);
        let dt = self.stepped.replace(now).map_or(1. / 60., |was| now.saturating_duration_since(was).as_secs_f32()).min(0.05);
        changed |= studio::on() && self.s_settle(dt);
        if let Some((_, ask)) = &mut self.ask {
            self.asks = ask.step(now);
            if ask.gone() {
                self.ask = None;
            }
            changed = true;
        }
        if self.carry.moving() {
            self.carry.advance(now);
            changed = true;
        }
        // a key on its way down or back (drawn where its spring has it)
        changed |= self.presses.moving();
        changed
    }

    /// The recording is being made and heard now (not paused, not finishing).
    fn recording(&self) -> bool {
        (self.capture.is_some() && !self.finishing) || self.stand_in.as_ref().is_some_and(|s| s.limit.is_none_or(|l| s.given < l))
    }

    /// How far a key stands down now, held or not (on the spring `press`).
    /// (9 Dec, item 38) How much of its pressed tone a key shows now (`Presses::tone`).
    fn tone(&self, hit: Hit) -> f32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (hit, "tone").hash(&mut h);
        self.presses.tone(h.finish(), self.pressed == Some(hit))
    }

    fn travel(&self, hit: Hit) -> f32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        hit.hash(&mut h);
        self.presses.travel(h.finish(), self.pressed == Some(hit))
    }

    /// The page from the right as a finger draws it back (or as it glides back): how far it
    /// stands from its place, logical px. None while it is in its place.
    fn carried(&self) -> Option<f32> {
        (self.back.has() || self.carry.value != 0. || self.carry.moving()).then_some(self.carry.value)
    }

    /// All that says how the recordings look under a page from the right.
    fn under_print(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let up = if self.page == Page::Deleted { 0. } else { self.scroll.offset() };
        (self.list_print(), &self.search, fp::px(up)).hash(&mut h);
        for r in &self.book.clips {
            r.duration().to_bits().hash(&mut h);
        }
        h.finish()
    }

    /// The page under a page from the right (the recordings, as going back finds them).
    fn draw_under(&mut self, cv: &mut Canvas, k: &Kit, fonts: &Fonts) {
        let (page, pressed) = (self.page, self.pressed.take());
        let scroll = (page == Page::Deleted).then(|| self.scroll.clone());
        if scroll.is_some() {
            self.scroll.set(0.);
        }
        self.page = Page::Library;
        self.paint(cv, k, fonts);
        self.page = page;
        self.pressed = pressed;
        if let Some(scroll) = scroll {
            self.scroll = scroll;
        }
    }

    /// What is pushed aside, and what the edge keeps, one frame on. True: something of it is to be drawn.
    fn step_taken(&mut self, k: &Kit, now: Instant) -> bool {
        if !self.swipe.animating() && self.swipe.due().is_none_or(|at| now < at) {
            return false;
        }
        match self.swipe.advance() {
            fp::taken::Did::Takes(i) => self.take_clip(i),
            fp::taken::Did::Brings => self.bring_clip(),
            fp::taken::Did::Gone => drop((!self.taken.is_empty()).then(|| self.taken.remove(0))),
            fp::taken::Did::Nothing => {}
        }
        // (at the end of the list there is nothing that could come up: what stands over it comes down)
        if self.page == Page::Library && !self.scroll.moving() && self.scroll.offset() > self.most_scroll(k) {
            self.scroll.set(self.most_scroll(k));
        }
        true
    }

    /// How long the screen may rest before something on it moves by itself.
    fn rest(&self) -> Option<Duration> {
        // the waveform runs on its clock at every frame while it records or plays in front,
        // and until it has caught up with what was heard (perf-5)
        let sounding = match self.page {
            Page::Live => (self.recording() && !self.paused) || self.readout.moving(),
            Page::Detail => self.player.is_some(),
            _ => false,
        };
        // (at once: when the next picture is due the loop asks, once)
        if sounding || self.swipe.animating() || self.scroll.moving() || self.keyboard.moving() || self.rise.moving() || self.pop.moving() || self.pour.as_ref().is_some_and(|p| p.moving()) || self.carry.moving() || self.back.wants() || self.presses.moving() || self.speed.moving() || self.switches.iter().any(|m| m.moving()) || (self.ask.is_some() && self.asks) {
            return Some(Duration::ZERO);
        }
        // the microphone's reports while it records behind a page that does not show them, and
        // its last one as it finishes (the recording is kept when it comes, not at the next
        // touch: finishing is not recording, and without this the loop slept on its input)
        let mut wait = if self.capture.is_some() || self.recording() || self.player.is_some() { Some(Duration::from_millis(50)) } else { None };
        let mut sooner = |d: Duration| wait = Some(wait.map_or(d, |w| w.min(d)));
        // the offer's film: when it steps, 12 times a second (perf-8)
        if let Some(d) = self.offer.next_change() {
            sooner(d)
        }
        if let Some(n) = &self.notice {
            sooner(n.until.saturating_duration_since(Instant::now()))
        }
        if let Some(at) = self.swipe.due() {
            sooner(at.saturating_duration_since(Instant::now()))
        }
        if self.sheet == Sheet::Rename || self.typing {
            // (and the caret goes and comes)
            sooner(if studio::on() { self.field.wait() } else { violet::select::behind_turns().0 });
            if let Some(at) = self.keyboard.next_tick() {
                sooner(at.saturating_duration_since(Instant::now()))
            }
        }
        wait
    }

    // ------------------------------------------------------------ where things stand

    /// The window the list scrolls in: under the pinned head, over the deck.
    fn window(&self) -> (f32, f32) {
        if studio::on() {
            return self.s_window();
        }
        if self.page == Page::Deleted {
            return (page_top() + 2. * fp::t().readout_sm.line + layout::STACK_MD, kit::deck_top(1) - layout::SEAM);
        }
        (parts::head_foot(false, size::CONTROL_MD), self.deck_row() - layout::SEAM)
    }

    /// Where the list is seen and touched: from there, to there. In Studio a page goes whole, its name and its field with it,
    /// from the glass's top (the owner, 25 December: "free flow") to its foot, under the key that floats there.
    fn sight(&self) -> (f32, f32) {
        let (top, bottom) = self.window();
        if studio::on() { (0., if self.lifted() > 0. { bottom } else { H }) } else { (top, bottom) }
    }

    /// The row to what was deleted, made again only when the count changes (perf-12).
    fn deleted_row(&self) -> std::cell::Ref<'_, Row> {
        let count = self.deleted_count();
        if self.deleted_kept.borrow().as_ref().is_none_or(|(n, _)| *n != count) {
            let row = Row::new("Recently deleted").icon("trash").value(count.to_string()).trail(Trail::Chevron);
            *self.deleted_kept.borrow_mut() = Some((count, row));
        }
        std::cell::Ref::map(self.deleted_kept.borrow(), |kept| &kept.as_ref().unwrap().1)
    }

    /// The tops of the bars of the list, the top of the row "Recently deleted" if it is there,
    /// and the height of it all; in the list's own coordinates.
    fn place(&self, k: &Kit) -> (Vec<f32>, Option<f32>, f32) {
        let (count, deleted, height) = self.layout(k);
        ((0..count).map(|i| self.bar_top(i)).collect(), deleted, height)
    }

    /// How far the n-th bar in the list, and what follows it, has come up over others that go under the edge, or come out again.
    fn up(&self, n: usize) -> f32 {
        let shown = self.shown_ref();
        self.swipe.ups().filter(|(id, _)| shown.iter().position(|i| i == id).is_some_and(|at| at < n)).map(|(_, up)| up).sum()
    }
    /// The top of the n-th bar in the list.
    fn bar_top(&self, n: usize) -> f32 {
        n as f32 * (bar_height() + layout::SEAM) - self.up(n)
    }
    /// How far it is from one to the next. (The last one that goes leaves the one line that says so.)
    fn pitch(&self) -> f32 {
        if self.shown_ref().len() == 1 { bar_height() - none_height() } else { bar_height() + layout::SEAM }
    }

    /// `place` with nothing allocated: how many bars (the n-th stands at n times a bar and a
    /// seam), the top of the row "Recently deleted", and the height of it all.
    fn layout(&self, k: &Kit) -> (usize, Option<f32>, f32) {
        let count = self.shown_ref().len();
        let step = bar_height() + layout::SEAM;
        let mut foot = if count == 0 && self.searching() && !studio::on() { fp::parts::offer_height() } else if count == 0 { none_height() } else { count as f32 * step - layout::SEAM };
        foot -= self.up(count);
        let deleted = (self.deleted_count() > 0 && !self.searching()).then(|| {
            let (apart, high) = if studio::on() { (fp::studio::APART, fp::studio::LINE_H) } else { (layout::STACK_LG, self.deleted_row().height(&k.f, FULL)) };
            let top = foot + apart;
            foot = top + high;
            top
        });
        (count, deleted, foot + layout::STACK_LG)
    }

    fn deleted_rows(&self) -> Vec<Row> {
        self.list(true).iter().map(|&i| Row::new(self.book.clips[i].title.clone()).caption(format!("{} · {}", day(self.book.clips[i].created), short(self.book.clips[i].duration())))).collect()
    }

    fn most_scroll(&self, k: &Kit) -> f32 {
        let (top, bottom) = self.window();
        let height = match self.page {
            Page::Library => self.layout(k).2,
            Page::Deleted if studio::on() => self.deleted_count() as f32 * (bar_height() + layout::SEAM) + layout::STACK_LG,
            Page::Deleted => parts::list_height(&k.f, &self.deleted_rows(), FULL) + layout::STACK_LG,
            _ => 0.,
        };
        (height - (bottom - top)).max(0.)
    }

    /// The frame on the screen of a bar of the list, by its place in the list.
    fn bar_frame(&self, k: &Kit, row: usize) -> Option<(f32, f32, f32, f32)> {
        let (top, _) = self.window();
        if row >= self.layout(k).0 {
            return None;
        }
        let at = self.bar_top(row);
        // (where it is drawn: at the list's offset snapped to the device pixel)
        let (x, w) = if studio::on() { (fp::studio::EDGE, fp::kit::W) } else { (layout::MARGIN, FULL) };
        Some((x, top + at - fp::snap(self.scroll.offset()), w, bar_height()))
    }

    fn deck_rows(&self) -> usize {
        if self.page == Page::Detail && self.trim.is_some() { 2 } else { 1 }
    }

    fn stage(&self) -> Stage {
        stage(self.page == Page::Detail, self.deck_rows(), self.trim.is_some())
    }

    fn menu_items() -> [Item; 5] {
        [
            Item { word: "Rename", glyph: Some("edit") },
            Item { word: "Trim", glyph: Some("expand") },
            Item { word: "Speed and sound", glyph: Some("sliders") },
            Item { word: "Duplicate", glyph: Some("copy") },
            Item { word: "Delete", glyph: None },
        ]
    }

    fn menu_frame(&self, k: &Kit) -> (f32, f32, f32, f32) {
        if studio::on() {
            return self.s_menu(k);
        }
        kit::menu_frame(&k.f, &Self::menu_items(), self.more_frame())
    }

    /// The key the menu opens at (the deck's fourth column).
    fn more_frame(&self) -> (f32, f32, f32, f32) {
        if studio::on() {
            return (fp::kit::KEY_RIGHT, fp::studio::HEAD_TOP, fp::studio::HEAD_KEY, fp::studio::HEAD_KEY);
        }
        let (x, w) = kit::columns(3, 1);
        (x, kit::deck_top(1), w, Size::Key.height())
    }

    fn sheet_parts(&self) -> std::cell::Ref<'_, Vec<Part>> {
        self.parts_of(self.sheet)
    }

    /// The parts of `sheet` (the one asked for, or one on its way down), made again only when
    /// what they say changed (a sheet is drawn every frame it moves: perf-12).
    fn parts_of(&self, sheet: Sheet) -> std::cell::Ref<'_, Vec<Part>> {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        sheet.hash(&mut h);
        if let Some(r) = self.book.clips.get(self.index) {
            (r.speed.to_bits(), r.skip, r.enhance).hash(&mut h);
        }
        (&self.name, self.trim, self.pcm.len()).hash(&mut h);
        let print = h.finish();
        if self.parts_kept.borrow().as_ref().is_none_or(|(p, _)| *p != print) {
            let made = self.make_parts(sheet);
            *self.parts_kept.borrow_mut() = Some((print, made));
        }
        std::cell::Ref::map(self.parts_kept.borrow(), |kept| &kept.as_ref().unwrap().1)
    }

    fn make_parts(&self, sheet: Sheet) -> Vec<Part> {
        let key = |word, tone| Part::Key { word, tone };
        match sheet {
            Sheet::Options => {
                let r = &self.book.clips[self.index];
                let switch = |on: bool| Trail::Switch(if on { 1. } else { 0. });
                vec![
                    Part::Bar { share: (r.speed - 0.5) / 1.5, value: format!("{}", r.speed), unit: "×", glyph: "forward" },
                    Part::Rows(vec![
                        Row::new("Skip silence").caption("Jumps over the pauses").trail(switch(r.skip)),
                        Row::new("Enhance").caption("Less rumble, more level").trail(switch(r.enhance)),
                    ]),
                    key("Reset", Tone::Key),
                    key("Done", Tone::Strong),
                ]
            }
            Sheet::Rename => vec![Part::Field { label: "Name", value: self.name.clone() }, key("Save", Tone::Strong), key("Cancel", Tone::Key)],
            Sheet::Trim => {
                let (a, b) = self.trim.unwrap_or((0, self.pcm.len()));
                let at = |n: usize| short(n as f32 / RATE as f32);
                vec![
                    Part::Message { title: "Keep the selection".into(), text: format!("{} to {} of {}. The rest is removed.", at(a), at(b), at(self.pcm.len())) },
                    key("Trim original", Tone::Strong),
                    key("Save as new recording", Tone::Key),
                    key("Cancel", Tone::Key),
                ]
            }
            Sheet::Erase => vec![
                Part::Message { title: "Delete all for good?".into(), text: "These recordings are erased from this device. This cannot be undone.".into() },
                key("Delete all", Tone::Fault),
                key("Keep", Tone::Key),
            ],
            Sheet::None | Sheet::More => vec![],
        }
    }

    /// Where a sheet's stack ends: over the bottom edge, or over the keyboard it rides on.
    fn sheet_foot(&self) -> f32 {
        Self::foot_of(self.sheet)
    }

    fn foot_of(sheet: Sheet) -> f32 {
        let edge = if sheet == Sheet::Rename { violet::keyboard::TOP as f32 / fp::SCALE } else { H };
        edge - layout::MARGIN.max(fp::tokens::device::HANDSET.safe_bottom)
    }

    /// Bring what is drawn of the sheets and the menu to what is asked for (round 27: a sheet
    /// rises from the bottom edge and goes back down on the glide, a menu scales and fades in
    /// and out). True while something of it moves or what is drawn changed.
    fn settle(&mut self, now: Instant) -> bool {
        let is_sheet = |s: Sheet| !matches!(s, Sheet::None | Sheet::More);
        let before = self.drawn;
        let poured = if studio::on() {
            self.s_pours(now)
        } else {
            self.pop.turn(self.sheet == Sheet::More, now);
            false
        };
        self.pop.advance(now);
        if is_sheet(self.sheet) {
            if self.drawn != self.sheet && is_sheet(self.drawn) && self.rise.opening() {
                // one sheet in the place of another: the new one stands where the old one was
                self.drawn = self.sheet;
            } else if self.drawn != self.sheet || !self.rise.opening() {
                self.drawn = self.sheet;
                self.rise.open(now);
            }
        } else if is_sheet(self.drawn) {
            if self.rise.opening() {
                self.rise.close(now);
                if self.drawn == Sheet::Rename && studio::on() {
                    // (the keyboard goes with the box)
                    self.keyboard.hide();
                }
            }
            if self.rise.gone() {
                self.drawn = Sheet::None;
            }
        }
        self.rise.advance(now);
        if !is_sheet(self.drawn) {
        }
        if is_sheet(self.drawn) && self.rise.gone() {
            self.drawn = Sheet::None;
        }
        self.drawn != before || self.rise.moving() || self.pop.moving() || poured
    }

    /// The menu as it stands in its movement: at rest drawn as it is; scaling, drawn at rest
    /// into the scratch screen and put on the screen round the corner nearest its key.
    fn draw_menu(&self, cv: &mut Canvas, k: &Kit, scale: f32, alpha: f32) {
        let pressed = match self.pressed {
            Some(Hit::Item(i)) if self.sheet == Sheet::More => Some(i),
            _ => None,
        };
        let frame = self.menu_frame(k);
        let menu = |cv: &mut Canvas| kit::menu(cv, &k.f, &Self::menu_items(), frame, pressed);
        if scale >= 0.999 && alpha >= 0.999 {
            return menu(cv);
        }
        let mut scratch = self.scratch.borrow_mut();
        let s = scratch.get_or_insert_with(|| Canvas::new(cv.w, cv.h));
        if (s.w, s.h) != (cv.w, cv.h) {
            *s = Canvas::new(cv.w, cv.h);
            self.scratch_holds.set(None);
        }
        let (x, y, w, h) = frame;
        let plate = fp::bounds(x, y, w, h);
        // the menu at rest is drawn into the scratch picture once (and again when a line is
        // pressed), not at every frame it scales (perf-6)
        if self.scratch_holds.get() != Some(pressed) {
            s.fill(plate, if studio::on() { fp::kit::menu::ground(fp::look::exchanged()) } else { fp::b().strong });
            menu(s);
            self.scratch_holds.set(Some(pressed));
        }
        // the corner nearest the key (`openAt`: --_ox, --_oy)
        let (ax, ay, _, ah) = self.more_frame();
        let ox = if (x - ax).abs() < 0.5 { x } else { x + w };
        let oy = if y >= ay + ah { y } else { y + h };
        let corner = if studio::on() { fp::kit::menu::CORNER } else { fp::look().corner.tile };
        motion::scaled(cv, s, plate, corner * fp::SCALE, (ox * fp::SCALE, oy * fp::SCALE), scale, alpha);
    }

    // ------------------------------------------------------------ drawing

    /// The application went behind another, or came back: nothing is held, a bar swiped
    /// away is gone, and a key held as it went is at rest when it is seen again.
    fn let_go(&mut self) {
        self.keyboard.cancel();
        self.field.cancel();
        self.on_keys = false;
        self.down = None;
        if self.back.has() {
            // (a page that was under the finger is in its place)
            self.carry.set(0.);
        }
        self.back.none();
        self.pressed = None;
        self.presses.clear();
        // (the look may change while another application is in front)
        self.scratch_holds.set(None);
        self.bar_words.borrow_mut().clear();
        for i in self.swipe.leaves() {
            self.take_clip(i);
        }
    }

    fn draw(&self, cv: &mut Canvas, k: &Kit, fonts: &Fonts) {
        self.settle_keys();
        self.paint(cv, k, fonts);
    }

    /// The page in view as it stands (the keys as their springs have them).
    fn paint(&self, cv: &mut Canvas, k: &Kit, fonts: &Fonts) {
        let all = |cv: &mut Canvas| {
            self.paint_page(cv, k);
            self.paint_over(cv, k, fonts, true);
        };
        if studio::on() && self.typing && self.sheet != Sheet::Rename { self.field.around(cv, &k.f, &self.search, all) } else { all(cv) }
    }
    /// What one writes in now.
    fn written(&self) -> &str {
        if self.sheet == Sheet::Rename { &self.name } else { &self.search }
    }

    /// The page alone: the ground and what the page in view shows.
    fn paint_page(&self, cv: &mut Canvas, k: &Kit) {
        if studio::on() {
            return self.s_page(cv, k);
        }
        parts::ground(cv);
        match self.page {
            Page::Library => self.draw_library(cv, k),
            Page::Deleted => self.draw_deleted(cv, k),
            Page::Live => self.draw_live(cv, k),
            Page::Detail => self.draw_detail(cv, k),
        }
    }

    /// What lies over the page: the menu, a sheet and its scrim (laid here when `scrim`; not
    /// when the page was put on the screen with it already, `kit::scrim_over`), the keyboard or
    /// the home indicator, a notice.
    fn paint_over(&self, cv: &mut Canvas, k: &Kit, fonts: &Fonts, scrim: bool) {
        // (a name is written in a box that lies over the page)
        if studio::on() && self.sheet == Sheet::Rename && self.drawn == Sheet::Rename {
            self.field.around(cv, &k.f, &self.name, |cv| self.lay_over(cv, k, fonts, scrim))
        } else {
            self.lay_over(cv, k, fonts, scrim)
        }
    }
    fn lay_over(&self, cv: &mut Canvas, k: &Kit, fonts: &Fonts, scrim: bool) {
        // the menu and the sheet where their movement has them (round 27)
        if studio::on() {
            self.s_draw_menu(cv, k);
        } else if let Some((scale, alpha)) = self.pop.frame(self.at) {
            self.draw_menu(cv, k, scale, alpha);
        }
        if let Some(share) = self.sheet_share() {
            // the scrim clears with the sheet's place, not on a timer
            if scrim && studio::on() {
                fp::afar::over(cv, 1. - share);
            } else if scrim {
                kit::scrim(cv, 1. - share);
            }
            let pressed = match self.pressed {
                Some(Hit::Part(i)) if self.drawn == self.sheet => Some(i),
                _ => None,
            };
            if studio::on() {
                self.s_sheet(cv, k, self.drawn, share);
            }
            let (list, foot) = (self.parts_of(self.drawn), Self::foot_of(self.drawn));
            // its way: from its place to under the bottom edge, its grab line included; on
            // whole device pixels, its words moved with it pixel for pixel (no shimmer)
            let top = kit::sheet_tops(&k.f, &list, foot).first().copied().unwrap_or(foot) - 2. * space::S4;
            let way = fp::snap(share * (H - top));
            if !studio::on() {
                cv.shifted(fp::px(way), |cv| kit::sheet(cv, k, &list, foot + way, pressed, self.drawn != Sheet::Erase));
            }
        }
        if studio::on() {
            if self.sheet == Sheet::Rename || self.typing || self.keyboard.moving() {
                self.keyboard.draw_grey(cv, fonts);
            }
        } else if self.sheet == Sheet::Rename || ((self.typing || self.keyboard.moving()) && self.page == Page::Library) {
            self.keyboard.draw(cv, fonts)
        } else {
            fp::home_indicator(cv)
        }
        if let Some(n) = &self.notice {
            kit::notice(cv, &k.f, &n.heading, &n.message, n.undo.map(|_| "Undo"), self.pressed == Some(Hit::Undo));
        }
        if let Some((_, ask)) = &self.ask {
            ask.draw(cv, &k.f);
        }
    }

    /// How far the sheet on the screen stands under its place (0 at rest, 1 gone), if one is.
    fn sheet_share(&self) -> Option<f32> {
        (!matches!(self.drawn, Sheet::None | Sheet::More)).then(|| self.rise.value().clamp(0., 1.))
    }

    fn bar(&self, cv: &mut Canvas, k: &Kit, index: usize, y: f32, pressed: bool) {
        let (f, bx) = (&k.f, fp::b());
        let clip = &self.book.clips[index];
        fp::plate(cv, fp::bounds(layout::MARGIN, y, FULL, bar_height()), if pressed { bx.key_pressed } else { bx.key });
        let (heading, fine) = (fp::t().heading, fp::t().fine);
        let (left, right, top) = (layout::MARGIN + layout::PAD_LG, layout::MARGIN + FULL - layout::PAD_LG, y + layout::PAD);
        // what it says is worked out once for as long as the recording stays (perf-12)
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&clip.title, clip.created, clip.duration().to_bits(), heading.size.to_bits(), fine.size.to_bits()).hash(&mut h);
        let print = h.finish();
        let mut words = self.bar_words.borrow_mut();
        if words.len() <= index {
            words.resize_with(self.book.clips.len().max(index + 1), || (0, String::new(), String::new(), String::new()));
        }
        let kept = &mut words[index];
        if kept.0 != print || print == 0 {
            let date = day(clip.created);
            let room = right - left - space::S12 - f.width(fine, &date);
            *kept = (print, f.fit(heading, &clip.title, room), date, short(clip.duration()));
        }
        let (_, title, date, time) = &*kept;
        f.label(cv, heading, title, left, top, bx.ink_1);
        f.label_end(cv, fine, date, right, k.top_beside(fine, heading, top), bx.ink_2);
        f.label(cv, parts::caption_style(), time, left, top + heading.line + layout::STACK_XS, bx.ink_2);
    }

    fn draw_library(&self, cv: &mut Canvas, k: &Kit) {
        let f = &k.f;
        // the list stands at its offset on whole device pixels, its words moved with it
        // (diag-look: they stepped a logical pixel at a time against their bars)
        let off = fp::snap(self.scroll.offset());
        let (top, bottom) = self.window();
        parts::title(cv, f, "Recordings", false);
        parts::search(cv, f, layout::MARGIN, self.search_top(), FULL, "Search recordings", &self.search, self.typing);
        let clip = cv.clip();
        let (high, low) = self.sight();
        cv.set_clip(clip.intersect(fp::bounds(layout::MARGIN, high, FULL, low - high)));
        let (count, deleted, _) = self.layout(k);
        let origin = top - off;
        self.swipe.between(top, bottom);
        self.swipe.scrolled(off);
        cv.shifted(-fp::px(off), |cv| {
            if count == 0 && self.searching() {
                // a search that found nothing offers to look further: the bar that hands it to the agent
                fp::parts::offer(cv, f, layout::MARGIN, origin, FULL, "Ask the agent", self.search.trim(), self.offer.frame(), false, self.pressed == Some(Hit::Offer));
            } else if count == 0 {
                f.label(cv, fp::t().readout_sm, "No recordings", layout::MARGIN + layout::PAD, origin, fp::g().ink_1);
            }
            // only the bars in the window (and in what is drawn now: the clip)
            let shown = self.shown_ref();
            let seen = cv.clip();
            for (n, &i) in shown.iter().enumerate() {
                let y = origin + self.bar_top(n);
                let r = fp::bounds(layout::MARGIN, y, FULL, bar_height());
                if self.swipe.row(i, r, self.pitch()).0 && y < low && y + bar_height() > high && r.touches(seen) {
                    // (what has come up has its words with it)
                    cv.shifted(-fp::px(self.up(n)), |cv| self.bar(cv, k, i, y, self.pressed == Some(Hit::Bar(i))));
                }
            }
            cv.shift_by(-fp::px(self.up(count)));
            if let Some(at) = deleted {
                parts::list(cv, f, layout::MARGIN, origin + at, FULL, std::slice::from_ref(&*self.deleted_row()), (self.pressed == Some(Hit::Deleted)).then_some(0));
            }
        });
        // (one that is pushed goes to the glass's edge, over the margin)
        cv.set_clip(clip.intersect(fp::bounds(0., high, 360., low - high)));
        self.swipe.draw(cv);
        self.swipe.edge(cv);
        cv.set_clip(clip);
        parts::round_window(cv, layout::MARGIN, top, FULL, bottom - top);
        let ((y, h), held) = (self.record_frame(), self.pressed == Some(Hit::Record));
        // the accent key: lit from its corner and grained (round 25, `parts::key_plate`)
        kit::key_toned(cv, f, layout::MARGIN, y, FULL, h, Size::Key, word("Record"), Some("record"), Tone::Accent, held);
    }

    fn draw_deleted(&self, cv: &mut Canvas, k: &Kit) {
        let f = &k.f;
        let (top, bottom) = self.window();
        let (high, low) = self.sight();
        kit::heading(cv, f, "Recently deleted", "kept until you clear them", page_top());
        let rows = self.deleted_rows();
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(layout::MARGIN, high, FULL, low - high)));
        if rows.is_empty() {
            kit::empty(cv, f, "trash", "Nothing here", "Deleted recordings appear here", layout::MARGIN + layout::PAD, top + layout::STACK_XL);
        } else {
            // on whole device pixels, its words moved with it (as the recordings' list)
            let off = fp::snap(self.scroll.offset());
            cv.shifted(-fp::px(off), |cv| {
                let tops = parts::list(cv, f, layout::MARGIN, top - off, FULL, &rows, None);
                // each row ends in a small key that brings its recording back
                let (w, bx) = (Size::Sm.width(f, "Recover"), fp::b());
                for (n, (&i, row)) in self.list(true).iter().zip(&tops).enumerate() {
                    let h = tops[n + 1] - row;
                    let held = self.pressed == Some(Hit::Recover(i));
                    kit::key_in(cv, f, layout::MARGIN + FULL - layout::PAD_LG - w, row + (h - Size::Sm.height()) / 2., w, Size::Sm.height(), Size::Sm, "Recover", None, Some(if held { bx.recess } else { bx.key_well }), bx.ink_1, held);
                }
            });
        }
        cv.set_clip(clip);
        let y = kit::deck_top(1);
        parts::round_window(cv, layout::MARGIN, top, FULL, bottom - top);
        self.back(cv);
        if rows.is_empty() {
            // nothing to delete: the key lies in the recess and cannot be pressed
            kit::key_in(cv, f, layout::MARGIN, y, FULL, Size::Key.height(), Size::Key, "Delete all", None, Some(fp::b().recess), fp::b().ink_4, false);
        } else {
            kit::key_moving(cv, f, layout::MARGIN, y, FULL, Size::Key, "Delete all", None, Tone::Fault, self.pressed == Some(Hit::Erase), self.travel(Hit::Erase));
        }
    }

    /// The time in minutes, seconds and tenths, in the middle, all of it one size.
    fn clock(&self, cv: &mut Canvas, k: &Kit, samples: usize, y: f32) {
        let tenths = samples * 10 / RATE;
        let (f, text) = (&k.f, format!("{}.{}", short((tenths / 10) as f32), tenths % 10));
        if studio::on() {
            fp::kit::running(cv, f, studio::clock_style(), &text, W / 2., y, fp::g().ink_1);
            return;
        }
        // figures of one width (`tabular-nums`), so the time does not tremble as it runs
        let style = fp::t().readout_lg;
        let cell = kit::tabular(style);
        let width = |c: char| if c.is_ascii_digit() { cell } else { f.width(style, c.encode_utf8(&mut [0; 4])) };
        let mut x = (W - text.chars().map(width).sum::<f32>()) / 2.;
        for c in text.chars() {
            let mut one = [0; 4];
            let one = c.encode_utf8(&mut one);
            f.label(cv, style, one, x + (width(c) - f.width(style, one)) / 2., y, fp::g().ink_1);
            x += width(c);
        }
    }

    fn draw_live(&self, cv: &mut Canvas, k: &Kit) {
        let f = &k.f;
        let secondary = if self.stand_in.is_some() { "today · simulated input" } else { "today" };
        kit::heading(cv, f, &format!("Recording {}", self.book.next), secondary, parts::title_top(false));
        // the wave and the time where the clock locked to the frames has them (perf-5)
        let (stage, t) = (self.stage(), self.wave_t);
        wave(cv, k, &self.levels, t, stage.wave, stage.height);
        self.clock(cv, k, (f64::from(t) * RATE as f64).round() as usize, stage.clock);
        let y = kit::deck_top(1);
        let ((x, w), (x2, w2)) = (kit::columns(0, 3), kit::columns(3, 1));
        let (label, glyph) = if self.paused { ("Resume", "play") } else { ("Pause", "pause") };
        kit::key_moving(cv, f, x, y, w, Size::Key, word(label), Some(glyph), Tone::Key, self.pressed == Some(Hit::Pause), self.travel(Hit::Pause));
        kit::key_moving(cv, f, x2, y, w2, Size::Key, "", Some("check"), Tone::Strong, self.pressed == Some(Hit::Finish), self.travel(Hit::Finish));
    }

    /// The back key of a page.
    fn back(&self, cv: &mut Canvas) {
        parts::back_moving(cv, self.pressed == Some(Hit::Back), self.travel(Hit::Back));
    }

    /// The key that plays.
    fn play_key(&self, cv: &mut Canvas, k: &Kit, x: f32, y: f32, w: f32, word: &str, glyph: &str) {
        kit::key_moving(cv, &k.f, x, y, w, Size::Key, word, Some(glyph), Tone::Key, self.pressed == Some(Hit::Play), self.travel(Hit::Play));
    }

    fn draw_detail(&self, cv: &mut Canvas, k: &Kit) {
        let f = &k.f;
        let r = &self.book.clips[self.index];
        // where it plays: the clock locked to the frames while it plays (perf-5)
        let t = self.wave_t;
        self.back(cv);
        kit::heading(cv, f, &r.title, &format!("{} · {}", day(r.created), short(r.duration())), page_top());
        let stage = self.stage();
        wave(cv, k, &self.levels, t, stage.wave, stage.height);
        self.clock(cv, k, (f64::from(t) * RATE as f64).round() as usize, stage.clock);
        let playing = self.player.is_some();
        let glyph = if playing { "pause" } else { "play" };
        if let (Some(y), Some((a, b))) = (stage.overview, self.trim) {
            let (x, w) = (layout::INSET, W - 2. * layout::INSET);
            let seconds = |n: usize| n as f32 / RATE as f32;
            overview(cv, &self.levels, r.duration(), t, Some((seconds(a), seconds(b))), x, y, w);
            for at in [a, b] {
                let hx = x + w * at as f32 / self.pcm.len().max(1) as f32;
                fp::inner(cv, fp::bounds(hx - space::S12 / 2., y, space::S12, size::CONTROL_MD), fp::g().strong);
            }
            let (data, line) = (fp::t().data, y + size::CONTROL_MD + layout::STACK_SM);
            f.label(cv, data, &short(t), x, line, fp::g().ink_2);
            f.label_end(cv, data, &short(r.duration()), x + w, line, fp::g().ink_2);
            let tags: Vec<String> = [(r.speed != 1.).then(|| format!("{}×", r.speed)), r.skip.then(|| "skip silence".to_string()), r.enhance.then(|| "enhanced".to_string())].into_iter().flatten().collect();
            f.label_mid(cv, data, &tags.join(" · "), x, x + w, line, fp::g().ink_2);
            let (top, low) = (kit::deck_top(2), kit::deck_top(1));
            self.play_key(cv, k, layout::MARGIN, top, FULL, if playing { "Pause" } else { "Play selection" }, glyph);
            let ((x1, w1), (x2, w2)) = (kit::columns(0, 2), kit::columns(2, 2));
            kit::key_moving(cv, f, x1, low, w1, Size::Key, "Cancel", None, Tone::Key, self.pressed == Some(Hit::CancelTrim), self.travel(Hit::CancelTrim));
            kit::key_moving(cv, f, x2, low, w2, Size::Key, "Trim", None, Tone::Strong, self.pressed == Some(Hit::ApplyTrim), self.travel(Hit::ApplyTrim));
        } else {
            // the same two keys as while recording: the wide one runs it, the black one holds everything else
            let y = kit::deck_top(1);
            let ((x, w), (x2, w2)) = (kit::columns(0, 3), kit::columns(3, 1));
            self.play_key(cv, k, x, y, w, word(if playing { "Pause" } else { "Play" }), glyph);
            kit::key_moving(cv, f, x2, y, w2, Size::Key, "", Some("more"), Tone::Strong, self.pressed == Some(Hit::More), self.travel(Hit::More));
        }
    }

    // ------------------------------------------------------------ touch

    fn notice_key(&self, k: &Kit) -> Option<(f32, f32, f32, f32)> {
        let n = self.notice.as_ref()?;
        n.undo?;
        // only its frame, nothing drawn (perf-12: a canvas was made for it at every touch)
        parts::notice_frames(&k.f, &n.heading, &n.message, Some("Undo"), parts::NOTICE_TOP).1
    }

    /// What is under a point.
    fn hit(&self, k: &Kit, x: f32, y: f32) -> Option<Hit> {
        if studio::on() {
            return self.s_hit(k, x, y);
        }
        let within = |(fx, fy, fw, fh): (f32, f32, f32, f32)| x >= fx && x < fx + fw && y >= fy && y < fy + fh;
        if let Some((kx, ky, kw, kh)) = self.notice_key(k) {
            let grow = (size::TARGET - kh) / 2.;
            if within((kx - grow, ky - grow, kw + 2. * grow, size::TARGET)) {
                return Some(Hit::Undo);
            }
        }
        match self.sheet {
            Sheet::None => {}
            Sheet::More => {
                let frame = self.menu_frame(k);
                return Some(if within(frame) { Hit::Item((((y - frame.1) / size::ROW_SM) as usize).min(Self::menu_items().len() - 1)) } else { Hit::Outside });
            }
            _ => {
                let list = self.sheet_parts();
                let tops = kit::sheet_tops(&k.f, &list, self.sheet_foot());
                let part = list.iter().zip(&tops).position(|(p, top)| within((layout::MARGIN, *top, FULL, p.height(&k.f))));
                if let Some((Part::Rows(rows), top)) = part.map(|n| (&list[n], tops[n])) {
                    let mut edge = top;
                    for (n, row) in rows.iter().enumerate() {
                        edge += row.height(&k.f, FULL);
                        if y < edge {
                            return Some(Hit::Row(n));
                        }
                    }
                }
                return Some(part.map_or(Hit::Outside, Hit::Part));
            }
        }
        let deck = kit::deck_top(1);
        let in_deck = y >= deck && y < deck + Size::Key.height() && (layout::MARGIN..layout::MARGIN + FULL).contains(&x);
        let (top, bottom) = self.window();
        match self.page {
            Page::Library => {
                let (ry, rh) = self.record_frame();
                if y >= ry && y < ry + rh && (layout::MARGIN..layout::MARGIN + FULL).contains(&x) {
                    return Some(Hit::Record);
                }
                let field = self.search_top();
                if y >= field && y < field + field_height() && (layout::MARGIN..layout::MARGIN + FULL).contains(&x) {
                    return Some(if !self.search.is_empty() && parts::search_clear_hit(x, layout::MARGIN, FULL) { Hit::Clear } else { Hit::Search });
                }
                if y < self.sight().0 || y >= bottom || !(layout::MARGIN..layout::MARGIN + FULL).contains(&x) {
                    return None;
                }
                let at = y - top + self.scroll.offset();
                let (tops, deleted, _) = self.place(k);
                if self.searching() && self.shown().is_empty() && at >= 0. && at < fp::parts::offer_height() {
                    return Some(Hit::Offer);
                }
                if let Some(row) = tops.iter().position(|t| at >= *t && at < t + bar_height()) {
                    return self.shown().get(row).map(|&i| Hit::Bar(i));
                }
                deleted.filter(|t| at >= *t && at < t + self.deleted_row().height(&k.f, FULL)).map(|_| Hit::Deleted)
            }
            Page::Deleted => {
                if parts::back_hit(x, y) {
                    return Some(Hit::Back);
                }
                let list = self.list(true);
                if in_deck {
                    return (!list.is_empty()).then_some(Hit::Erase);
                }
                if y < self.sight().0 || y >= bottom || list.is_empty() {
                    return None;
                }
                let rows = self.deleted_rows();
                let mut edge = top - self.scroll.offset();
                for (row, &i) in rows.iter().zip(&list) {
                    let h = row.height(&k.f, FULL);
                    if y >= edge && y < edge + h {
                        // the small key, and the minimum target round it
                        return (x >= layout::MARGIN + FULL - layout::PAD_LG - Size::Sm.width(&k.f, "Recover") - space::S12).then_some(Hit::Recover(i));
                    }
                    edge += h;
                }
                None
            }
            Page::Live => in_deck.then(|| if x >= kit::columns(3, 1).0 { Hit::Finish } else { Hit::Pause }),
            Page::Detail => {
                if parts::back_hit(x, y) {
                    return Some(Hit::Back);
                }
                if self.trim.is_some() {
                    let upper = kit::deck_top(2);
                    if y >= upper && y < upper + Size::Key.height() {
                        return Some(Hit::Play);
                    }
                    return in_deck.then(|| if x >= kit::columns(2, 2).0 { Hit::ApplyTrim } else { Hit::CancelTrim });
                }
                in_deck.then(|| if x >= kit::columns(3, 1).0 { Hit::More } else { Hit::Play })
            }
        }
    }

    /// What a finger that comes down here may go on to drag.
    fn drag_at(&self, k: &Kit, x: f32, y: f32) -> Drag {
        if studio::on() && self.s_on_speed(y) {
            return Drag::Speed;
        }
        if self.sheet == Sheet::Options && !studio::on() {
            let list = self.sheet_parts();
            let tops = kit::sheet_tops(&k.f, &list, self.sheet_foot());
            if y >= tops[0] && y < tops[0] + list[0].height(&k.f) {
                return Drag::Speed;
            }
        }
        // a sheet with a grab line follows a finger that pulls it down (sheet.js); "Delete
        // all for good?" must be answered, and Rename stands on the keyboard
        if matches!(self.sheet, Sheet::Options | Sheet::Trim) && self.drawn == self.sheet {
            let (list, foot) = (self.sheet_parts(), self.sheet_foot());
            let top = if studio::on() { self.s_sheet_top(self.sheet) } else { kit::sheet_tops(&k.f, &list, foot).first().copied().unwrap_or(foot) - 2. * space::S4 };
            if y >= top {
                return Drag::Sheet { from: self.rise.value(), travel: H - top };
            }
        }
        if self.sheet != Sheet::None {
            return Drag::None;
        }
        let (top, bottom) = (self.sight().0, self.window().1);
        match self.page {
            Page::Library if y >= top && y < bottom => Drag::Scroll,
            // a page from the right is drawn back from anywhere on it (27 December, the owner:
            // "universally in place"), also where what is pushed sideways reaches its left edge
            Page::Deleted => Drag::Edge(y >= top && y < bottom),
            Page::Detail => {
                let stage = self.stage();
                let handle = match (stage.overview, self.trim) {
                    (Some(oy), Some((a, b))) if y >= oy - space::S8 && y < oy + size::CONTROL_MD + space::S8 => {
                        let (x0, w) = strip();
                        let at = |n: usize| x0 + w * n as f32 / self.pcm.len().max(1) as f32;
                        // a handle is 12 wide and is taken from 16 to either side of it
                        let reach = space::S12 / 2. + space::S16;
                        let (da, db) = ((x - at(a)).abs(), (x - at(b)).abs());
                        Some(if da.min(db) <= reach { Drag::Handle(da <= db) } else { Drag::Overview })
                    }
                    _ => None,
                };
                match handle {
                    // (also where the page is drawn back from: the first handle stands there at first, and could not be moved at all)
                    Some(Drag::Handle(first)) => Drag::Handle(first),
                    _ if x < fp::back::edge() => Drag::Edge(false),
                    Some(strip) => strip,
                    None if y >= stage.wave && y < stage.wave + stage.height => Drag::Wave { from: self.position, playing: self.player.is_some() },
                    None => Drag::Edge(false),
                }
            }
            _ => Drag::None,
        }
    }

    fn overview_at(&self, x: f32) -> usize {
        let (x0, w) = strip();
        (((x - x0) / w).clamp(0., 1.) * self.pcm.len() as f32) as usize
    }

    fn speed_at(&mut self, x: f32) {
        let share = ((x - layout::MARGIN) / FULL).clamp(0., 1.);
        let speed = 0.5 + (share * 6.).round() / 4.;
        let r = &mut self.book.clips[self.index];
        if r.speed != speed {
            r.speed = speed;
            // a step of the slider: a firmer one at either end (slider.js)
            fp::feel::haptic(if speed <= 0.5 || speed >= 2.0 { "commit" } else { "tick" });
            let playing = self.player.take().is_some();
            if playing {
                self.play()
            }
        }
    }

    /// What a key is felt as on touch-down: Record (accent), Finish, More, Trim and the strong
    /// keys of a sheet (strong), Back (square); the others give nothing.
    fn key_feel(&self, hit: Hit) -> Option<&'static str> {
        let strong = match hit {
            Hit::Record | Hit::Finish | Hit::More | Hit::ApplyTrim | Hit::Back => true,
            Hit::Part(n) => matches!(self.sheet_parts().get(n), Some(Part::Key { tone: Tone::Strong | Tone::Accent, .. })),
            _ => false,
        };
        strong.then_some("press")
    }

    fn touch_down(&mut self, k: &Kit, x: f32, y: f32, device: (i32, i32)) {
        let now = Instant::now();
        // (what the edge keeps is over everything on the page)
        if self.page == Page::Library && self.sheet == Sheet::None && self.swipe.grabs(device.0, device.1, fp::scroll::stamp(self.stamp, now)) {
            (self.pressed, self.down) = (None, None);
            return;
        }
        let hit = self.hit(k, x, y);
        self.pressed = hit.filter(|h| !matches!(h, Hit::Outside));
        // the strong, accent and square keys are felt as they go down (fp-button's press)
        if let Some(feel) = self.pressed.and_then(|h| self.key_feel(h)) {
            fp::feel::haptic(feel);
        }
        let drag = if hit == Some(Hit::Undo) { Drag::None } else { self.drag_at(k, x, y) };
        // a bar of the list may be swiped aside: the row under the finger, where it stands now
        let mut target = None;
        if self.page == Page::Library && self.sheet == Sheet::None && drag == Drag::Scroll {
            if let Some(Hit::Bar(i)) = hit {
                let row = self.shown().iter().position(|&c| c == i);
                if let Some((bx, by, bw, bh)) = row.and_then(|row| self.bar_frame(k, row)) {
                    target = Some((i, fp::bounds(bx, by, bw, bh)));
                }
            }
        }
        self.swipe.begin(target, device.0, device.1, fp::scroll::stamp(self.stamp, now));
        // a list still moving is caught where it is: that touch presses nothing
        let mut caught = false;
        if matches!(drag, Drag::Scroll | Drag::Edge(true)) {
            let (top, bottom) = self.window();
            self.scroll.resize(bottom - top, self.most_scroll(k));
            caught = self.scroll.down(y, fp::scroll::stamp(self.stamp, now), now);
        } else if self.scroll.moving() {
            let at = self.scroll.offset();
            self.scroll.set(at);
        }
        if caught {
            self.pressed = None;
            self.swipe.close();
        }
        let mut trail = fp::spring::Tracker::default();
        let t_us = fp::scroll::stamp(self.stamp, now);
        trail.start(t_us, x, y);
        if let Drag::Sheet { from, .. } = drag {
            // a sheet on its way is caught where it is
            self.rise.hold(from);
        }
        self.back.none();
        if matches!(drag, Drag::Edge(_)) {
            // (a page on its way back is caught by its edge where it is)
            let at = self.carry.value;
            self.back = if self.carry.moving() && x >= at && x < at + fp::back::edge() {
                self.carry.set(at);
                Swipe::caught(x, y, t_us, at * fp::SCALE)
            } else {
                Swipe::down(x, y, t_us)
            };
        }
        self.down = Some(Down { x, y, drag, moved: caught, oy: 0., trail });
        match drag {
            Drag::Speed if studio::on() => self.s_speed(x, studio::SpeedTouch::Down),
            Drag::Speed => self.speed_at(x),
            Drag::Overview => self.seek(self.overview_at(x)),
            _ => {}
        }
    }

    fn touch_move(&mut self, _k: &Kit, x: f32, y: f32, device: (i32, i32)) -> bool {
        if self.swipe.follow(device.0, device.1, fp::scroll::stamp(self.stamp, Instant::now())) {
            self.pressed = None;
            if let Some(down) = &mut self.down {
                down.moved = true;
            }
            return true;
        }
        let t_us = fp::scroll::stamp(self.stamp, Instant::now());
        let Some(down) = &mut self.down else { return false };
        down.trail.add(t_us, x, y);
        let (dx, dy) = (x - down.x, y - down.y);
        let mut changed = false;
        if dx.abs().max(dy.abs()) > press::CANCEL_DISTANCE && self.pressed.take().is_some() {
            changed = true;
        }
        match down.drag {
            Drag::Scroll => {
                if !down.moved && dy.abs() > gesture::SLOP && dy.abs() >= dx.abs() {
                    down.moved = true;
                    self.pressed = None;
                    self.swipe.close();
                }
                if down.moved {
                    // one to one with the finger, and it gives past its ends
                    self.scroll.moved(y, t_us);
                    changed = true;
                } else {
                    self.scroll.sample(y, t_us);
                }
            }
            Drag::Wave { from, .. } if dx.abs() >= size::STROKE_MARK || down.moved => {
                down.moved = true;
                self.pressed = None;
                self.player = None;
                let (a, b) = self.trim.unwrap_or((0, self.pcm.len()));
                self.position = ((from as f32 - dx / PIXELS_A_SECOND * RATE as f32).max(0.) as usize).clamp(a, b);
                changed = true;
            }
            Drag::Overview => {
                down.moved = true;
                let at = self.overview_at(x);
                self.seek(at);
                changed = true;
            }
            Drag::Handle(first) => {
                down.moved = true;
                self.player = None;
                let at = self.overview_at(x);
                if let Some((a, b)) = self.trim {
                    let gap = (RATE * 3 / 10).min(self.pcm.len());
                    let now = if first { (at.min(b.saturating_sub(gap)), b) } else { (a, at.max(a + gap).min(self.pcm.len())) };
                    // a handle moved is felt (recorder.js; the gap keeps it under 25 a second)
                    if Some(now) != self.trim {
                        fp::feel::haptic("tick");
                    }
                    self.trim = Some(now);
                    self.position = now.0;
                }
                changed = true;
            }
            Drag::Speed if studio::on() => {
                let begins = !down.moved && dx.abs() > gesture::SLOP;
                let from = down.x + dx.signum() * gesture::SLOP;
                down.moved |= begins;
                if down.moved {
                    if begins {
                        self.s_speed(x, studio::SpeedTouch::Begins(from));
                    }
                    self.s_speed(x, studio::SpeedTouch::Goes);
                }
                changed = true;
            }
            Drag::Speed => {
                down.moved = true;
                self.speed_at(x);
                changed = true;
            }
            Drag::Edge(list) => match self.back.moved(x, y, t_us) {
                // (where the page is, the next picture says)
                Moved::Begins => {
                    // (on its way back to its place, it waits for the finger where it is)
                    let at = self.carry.value;
                    self.back.begins_at(at * fp::SCALE);
                    self.carry.set(at);
                    self.scroll.cancel(Instant::now());
                    down.moved = true;
                    self.pressed = None;
                    changed = true;
                }
                Moved::Goes => changed = true,
                // (a list that was caught is the finger's meanwhile)
                Moved::Not if self.back.may() => match list {
                    true if down.moved => {
                        self.scroll.moved(y, t_us);
                        changed = true;
                    }
                    true => self.scroll.sample(y, t_us),
                    false => {}
                },
                Moved::Not if list => {
                    // it was the list the finger meant
                    down.drag = Drag::Scroll;
                    if down.moved || dy.abs() >= dx.abs() {
                        down.moved = true;
                        self.pressed = None;
                        self.scroll.moved(y, t_us);
                        return true;
                    }
                }
                Moved::Not => down.drag = Drag::None,
            },
            Drag::Sheet { from, travel } => {
                if !down.moved && dy.abs() > gesture::SLOP && dy.abs() > dx.abs() {
                    down.moved = true;
                    self.pressed = None;
                    // the slop is taken out, so the sheet does not jump as it starts
                    down.oy = dy.signum() * gesture::SLOP;
                }
                if down.moved {
                    // one to one with the finger; upward, past its place, it resists
                    let to = from * travel + dy - down.oy;
                    let to = if to < 0. { fp::spring::rubberband(to, travel) } else { to };
                    self.rise.hold(to / travel);
                    changed = true;
                }
            }
            _ => {}
        }
        changed
    }

    fn touch_up(&mut self, k: &Kit, x: f32, y: f32, device: (i32, i32)) {
        let pressed = self.pressed.take();
        if self.swipe.has_finger() {
            self.swipe.release(device.0, device.1, fp::scroll::stamp(self.stamp, Instant::now()));
            return;
        }
        let Some(mut down) = self.down.take() else { return };
        let now = Instant::now();
        down.trail.add(fp::scroll::stamp(self.stamp, now), x, y);
        if let Some(go) = self.back.up(x, y, fp::scroll::stamp(self.stamp, now), violet::frame::time()) {
            // let go: the page goes on iOS's rule (9 Dec, faceplate interactions.swipeBack, fp::back)
            self.carry.set(go.at / fp::SCALE);
            if go.leaves {
                self.thrown = Some(go);
                self.carry.set(0.);
                self.act(Hit::Back);
            } else {
                // (or it comes back; caught on its way there and let go still, it goes on)
                self.carry.release(0., true, go.speed, go.since);
            }
            return;
        }
        if down.drag == Drag::Speed && studio::on() {
            // (it runs on a little; touched, it goes where it was touched)
            let how = if down.moved { studio::SpeedTouch::Up(down.trail.velocity().0) } else { studio::SpeedTouch::Tap };
            self.s_speed(x, how);
            return self.save();
        }
        if let Drag::Sheet { travel, .. } = down.drag {
            let vy = down.trail.velocity().1;
            if down.moved {
                // let go: it goes if where its momentum points is past half its way (sheet.js),
                // at the hand's speed; else back up with it
                let gone = self.rise.value() * travel + fp::spring::project(vy, gesture::DECELERATION_FAST) > travel * gesture::DISMISS_FRACTION;
                if gone && vy.abs() > gesture::FLICK_VELOCITY {
                    fp::feel::haptic("commit");
                }
                self.rise.throw(gone, vy / travel, now);
                if gone {
                    self.sheet = Sheet::None;
                }
                return;
            }
            // caught (or only touched) and let go still: it goes on to its place
            self.rise.throw(false, 0., now);
        }
        if matches!(down.drag, Drag::Scroll | Drag::Edge(true)) && !down.moved {
            self.scroll.cancel(Instant::now());
        }
        if self.swipe.release(device.0, device.1, fp::scroll::stamp(self.stamp, Instant::now())) {
            return;
        }
        match down.drag {
            Drag::Scroll | Drag::Edge(true) if down.moved => {
                // let go, the list runs on by its momentum, or comes back from past an end
                let now = Instant::now();
                self.scroll.up(fp::scroll::stamp(self.stamp, now), now);
                return;
            }
            Drag::Wave { playing, .. } if down.moved => {
                // the waveform let go
                fp::feel::haptic("tick");
                if playing {
                    self.play()
                }
                return;
            }
            Drag::Handle(_) | Drag::Speed | Drag::Overview if down.moved => {
                if down.drag == Drag::Speed {
                    self.save()
                }
                return;
            }
            _ => {}
        }
        if down.moved {
            return;
        }
        let here = self.hit(k, x, y);
        if here == Some(Hit::Outside) && self.hit(k, down.x, down.y) == Some(Hit::Outside) {
            // "Delete all for good?" must be answered: a touch beside it is a warning (sheet.js)
            if self.sheet == Sheet::Erase {
                fp::feel::haptic("warning");
            }
            self.sheet = if self.sheet == Sheet::Erase { Sheet::Erase } else { Sheet::None };
            return;
        }
        match pressed.filter(|p| here == Some(*p)) {
            Some(hit) => self.act(hit),
            None if here.is_none() => self.set_typing(false),
            None => {}
        }
    }

    fn act(&mut self, hit: Hit) {
        let i = self.index;
        // a touch on anything but the field takes the caret from it, and the keyboard goes
        if !matches!(hit, Hit::Search | Hit::Clear) {
            self.set_typing(false);
        }
        match hit {
            Hit::Offer => {
                fp::feel::haptic("press");
                let _ = fp::ask_agent(&format!("Find in my recordings: {}", self.search.trim()));
            }
            Hit::Undo => {
                if let Some(index) = self.notice.take().and_then(|n| n.undo) {
                    if let Some(clip) = self.book.clips.get_mut(index) {
                        clip.deleted = false;
                    }
                    self.save();
                }
            }
            Hit::Search => self.set_typing(true),
            Hit::Clear => {
                self.search.clear();
                self.field.clear();
                self.scroll.set(0.);
                self.set_typing(true)
            }
            Hit::Record => self.rec(),
            Hit::Bar(index) => self.open(index),
            Hit::Deleted => {
                self.page = Page::Deleted;
                self.scroll.set(0.)
            }
            Hit::Back => match self.page {
                Page::Detail => self.close_detail(),
                _ => {
                    self.page = Page::Library;
                    self.scroll.set(0.)
                }
            },
            Hit::Recover(index) => {
                fp::feel::haptic("success");
                self.book.clips[index].deleted = false;
                self.save()
            }
            Hit::Erase => self.sheet = Sheet::Erase,
            Hit::Pause => {
                if !self.finishing {
                    fp::feel::haptic("commit");
                    self.paused ^= true;
                    if let Some(cap) = &self.capture {
                        cap.pause(self.paused)
                    }
                }
            }
            Hit::Finish => self.finish(),
            Hit::Play => self.play(),
            Hit::More => {
                self.player = None;
                self.sheet = Sheet::More
            }
            Hit::CancelTrim => {
                self.player = None;
                self.trim = None
            }
            Hit::ApplyTrim => {
                self.player = None;
                self.sheet = Sheet::Trim
            }
            Hit::Item(n) => {
                // a choice in the menu
                fp::feel::haptic("tick");
                self.sheet = Sheet::None;
                match n {
                    0 => {
                        self.sheet = Sheet::Rename;
                        self.set_typing(false);
                        self.name = self.book.clips[i].title.clone();
                        self.keyboard = Keyboard::with_action("save").leading().travels(violet::keyboard::FOOT_WAY);
                        self.field.clear();
                        self.field.at_end();
                        if studio::on() {
                            // (it rises with the box over it)
                            self.keyboard.show();
                        }
                    }
                    1 => self.trim = Some((0, self.pcm.len())),
                    2 => {
                        self.s_options();
                        self.sheet = Sheet::Options
                    }
                    3 => {
                        let mut copy = self.book.clips[i].clone();
                        copy.title.push_str(" copy");
                        let said = copy.title.clone();
                        self.forget_taken();
                        self.book.clips.insert(i + 1, copy);
                        self.save();
                        self.say("Duplicated", &said)
                    }
                    _ if studio::on() => {
                        // (its row goes into the edge once the recordings are there, which keeps it for a while)
                        self.close_detail();
                        self.binned = Some(i);
                    }
                    _ => {
                        self.close_detail();
                        self.scroll.set(0.);
                        self.delete_clip(i)
                    }
                }
            }
            Hit::Part(n) => self.choose(n),
            Hit::Row(n) => {
                // a switch thrown
                fp::feel::haptic("commit");
                let r = &mut self.book.clips[i];
                if n == 0 { r.skip ^= true } else { r.enhance ^= true }
                let playing = self.player.take().is_some();
                if playing {
                    self.play()
                }
                self.save()
            }
            Hit::Outside => {}
        }
    }

    /// A part of the sheet in view was touched.
    fn choose(&mut self, n: usize) {
        let i = self.index;
        match self.sheet {
            Sheet::Options => {
                let r = &mut self.book.clips[i];
                match n {
                    0 | 1 => return,
                    2 => {
                        r.speed = 1.;
                        r.skip = false;
                        r.enhance = false
                    }
                    _ => self.sheet = Sheet::None,
                }
                let playing = self.player.take().is_some();
                if playing {
                    self.play()
                }
                self.save()
            }
            Sheet::Rename => match n {
                1 => self.rename(),
                2 => self.sheet = Sheet::None,
                _ => {}
            },
            Sheet::Trim => {
                if n == 0 {
                    return;
                }
                self.sheet = Sheet::None;
                if n > 2 {
                    return;
                }
                let Some((a, b)) = self.trim.take() else { return };
                fp::feel::haptic("success");
                let mut r = self.book.clips[i].clone();
                let base = r.start;
                r.start = base + a;
                r.end = base + b;
                if n == 1 {
                    let said = short(r.duration());
                    self.book.clips[i] = r;
                    self.open(i);
                    self.say("Trimmed", &said)
                } else {
                    r.title.push_str(" trim");
                    r.created = violet::time::now_utc();
                    let said = r.title.clone();
                    self.forget_taken();
                    self.book.clips.insert(i + 1, r);
                    self.open(i);
                    self.say("Saved as new recording", &said)
                }
                self.save()
            }
            Sheet::Erase => {
                if n == 0 {
                    return;
                }
                self.sheet = Sheet::None;
                if n != 1 {
                    return;
                }
                let removed: Vec<_> = self.book.clips.iter().filter(|r| r.deleted && r.seed.is_none()).map(|r| r.source).collect();
                let before = self.book.clips.clone();
                self.forget_taken();
                self.book.clips.retain(|r| !r.deleted);
                if self.book.save().is_err() {
                    self.book.clips = before;
                    self.say("Nothing was deleted", "The library could not be written");
                    return;
                }
                for id in removed {
                    if !self.book.clips.iter().any(|r| r.source == id) {
                        let _ = fs::remove_file(library::path(id));
                    }
                }
                self.scroll.set(0.);
            }
            Sheet::None | Sheet::More => {}
        }
    }

    fn rename(&mut self) {
        if !self.name.trim().is_empty() {
            self.book.clips[self.index].title = self.name.trim().to_owned();
            self.save()
        }
        self.sheet = Sheet::None
    }

    fn type_key(&mut self, key: Key) {
        if self.keyboard.emoji_search_input(key) { return; }
        if self.sheet != Sheet::Rename {
            // the search field: the list narrows at once, from its top
            if key == Key::Go {
                self.set_typing(false)
            } else {
                self.field.press(&mut self.keyboard, key, &mut self.search, 64);
                self.scroll.set(0.);
            }
        } else if key == Key::Go {
            self.rename()
        } else {
            self.field.press(&mut self.keyboard, key, &mut self.name, 80);
        }
    }
}

/// What the screen surface holds, so that a frame draws and shows only what moved (perf-4,
/// perf-5, perf-6): the print of the whole frame it holds (none after a slide or a carry), and
/// what moved alone in it.
#[derive(Default)]
struct Held {
    print: Option<u64>,
    /// The list's offset (snapped), whether a row was being swiped aside, the bar's film frame.
    scroll: f32,
    swiping: bool,
    /// The waveform's time.
    t: f32,
    /// The menu's scale and fade, and the rows it took.
    pop: Option<(f32, f32)>,
    menu: Option<Rect>,
    /// What `page` holds under a moving sheet (the print of the page alone), if anything.
    under: Option<u64>,
}

/// The rows of the screen (device px, its whole width: Display copies those on the GPU).
fn rows(y0: i32, y1: i32) -> Rect {
    Rect::new(0, y0.max(0), violet::W as i32, y1.min(violet::H as i32))
}

impl Recorder {
    /// The keys' springs before a page is drawn: a page that comes into view has its keys at
    /// rest; with no finger on a key, every key still down comes back from where it is.
    fn settle_keys(&self) {
        if self.keys_page.replace(Some(self.page)) != Some(self.page) {
            // a key let go as its page went (Back, Finish, Delete all) is only in that page's
            // picture now, and the back key of the next page is the same key
            self.presses.clear();
        } else if self.pressed.is_none() {
            self.presses.let_go();
        }
    }

    /// What the page shows that does not move by itself (all of it but the list's offset, the
    /// bar's film, the waveform's time).
    fn print_fixed(&self, h: &mut std::collections::hash_map::DefaultHasher) {
        (self.page, self.pressed, self.typing, &self.search, self.list_print(), self.book.next).hash(h);
        (self.paused, self.finishing, self.stand_in.is_some(), self.capture.is_some()).hash(h);
        (self.index, self.trim, self.player.is_some()).hash(h);
        if let Some(r) = self.book.clips.get(self.index) {
            (r.speed.to_bits(), r.skip, r.enhance).hash(h);
        }
        // a key on its spring changes its frame wherever the key is
        if self.presses.moving() {
            self.at.hash(h);
        }
    }

    /// A print of everything on the screen but what may move alone (the list's offset and the
    /// bar's film in the list's window, the waveform's time on the stage, the menu's scale and
    /// fade): a frame in which it is unchanged draws and shows only the rows of what moved.
    fn scene_print(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.print_fixed(&mut h);
        (self.sheet, self.drawn, self.rise.value().to_bits(), self.keyboard.up().to_bits(), self.keyboard_gen, self.on_keys, &self.name, self.ask.is_some()).hash(&mut h);
        if self.speed.moving() || self.switches.iter().any(|m| m.moving()) {
            self.at.hash(&mut h);
        }
        if let Some(n) = &self.notice {
            (&n.heading, &n.message, n.undo).hash(&mut h);
        }
        h.finish()
    }

    /// A print of the page alone (`paint_page`), all of it.
    fn page_print(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.print_fixed(&mut h);
        (fp::snap(self.scroll.offset()).to_bits(), self.wave_t.to_bits(), self.levels.len(), self.swipe.engaged()).hash(&mut h);
        if self.offer.changed() || self.swipe.engaged() {
            self.at.hash(&mut h);
        }
        h.finish()
    }

    /// The rows of what moves alone on the page in view: where the list is seen, or the stage (the
    /// wave, the time, and the overview with its figures while trimming).
    fn loose_rows(&self) -> Rect {
        match self.page {
            Page::Library | Page::Deleted => {
                let (top, bottom) = self.sight();
                rows(fp::px(top), fp::px(bottom))
            }
            Page::Live | Page::Detail => {
                let st = self.stage();
                let clock = if studio::on() { studio::clock_style().line } else { fp::t().readout_lg.line };
                let foot = st.overview.map_or(st.clock + clock, |y| y + size::CONTROL_MD + layout::STACK_SM + 20.);
                rows(fp::px(st.wave) - 2, fp::px(foot) + 4)
            }
        }
    }

    /// The rows of the bar's film in the list (perf-8: only it moves, 12 times a second).
    fn film_rows(&self) -> Option<Rect> {
        if !(self.page == Page::Library && self.offer.playing()) {
            return None;
        }
        let film = fp::parts::offer_film(layout::MARGIN, self.window().0 - fp::snap(self.scroll.offset()));
        let (top, bottom) = self.sight();
        Some(rows(film.y0, film.y1).intersect(rows(fp::px(top), fp::px(bottom))))
    }

    /// The rows the menu takes where its movement has it now.
    fn menu_rows(&self, k: &Kit) -> Option<Rect> {
        if studio::on() {
            let p = self.pour.as_ref()?;
            let ([_, a, _, h], [_, top, _, high]) = (p.key.at, p.card.at);
            // (it is a little too large once, and so is the key as it goes back into that)
            return Some(rows(fp::px(a.min(top) - 6.0), fp::px((a + h).max(top + high) + 8.0)));
        }
        let (scale, _) = self.pop.frame(self.at)?;
        let (x, y, w, h) = self.menu_frame(k);
        let plate = fp::bounds(x, y, w, h);
        let (ax, ay, _, ah) = self.more_frame();
        let ox = if (x - ax).abs() < 0.5 { x } else { x + w };
        let oy = if y >= ay + ah { y } else { y + h };
        let area = motion::scaled_area(plate, (ox * fp::SCALE, oy * fp::SCALE), scale.min(1.)).union(plate);
        Some(rows(area.y0 - 1, area.y1 + 1))
    }

    /// Draw the next frame on the screen surface `cv` and say which rows to show: everything,
    /// only the rows of what moved, or nothing (nothing visible changed).
    fn frame(&self, cv: &mut Canvas, page: &mut Canvas, k: &Kit, fonts: &Fonts, held: &mut Held) -> Option<Rect> {
        let whole = Rect::new(0, 0, cv.w as i32, cv.h as i32);
        let print = self.scene_print();
        let pop = if studio::on() { self.pour.as_ref().map(|p| (p.body().at[2] + p.key_size(), p.clear().0)) } else { self.pop.frame(self.at) };
        let menu = self.menu_rows(k);
        let scroll = fp::snap(self.scroll.offset());
        let swiping = self.swipe.engaged();
        let mut show = Rect::new(0, 0, 0, 0);
        if let Some((_, ask)) = &self.ask {
            // (what is asked stands over the page as that was; nothing else of it is seen while the box stands)
            if self.asks || held.print != Some(print) {
                let under = self.page_print();
                if held.under != Some(under) {
                    self.paint_page(page, k);
                    held.under = Some(under);
                }
                cv.px.copy_from_slice(&page.px);
                ask.draw(cv, &k.f);
                show = whole;
            }
        } else if let (Some(share), true, None) = (self.sheet_share(), self.rise.moving(), pop) {
            // a sheet on its way: the page under it is drawn once, then put on the screen with
            // the scrim in the one pass that copies it (perf-6)
            let under = self.page_print();
            self.settle_keys();
            if held.under != Some(under) {
                self.paint_page(page, k);
                held.under = Some(under);
            }
            if studio::on() {
                cv.px.copy_from_slice(&page.px);
                fp::afar::over(cv, 1. - share);
            } else {
                kit::scrim_over(cv, page, 1. - share);
            }
            self.paint_over(cv, k, fonts, false);
            show = whole;
        } else if held.print != Some(print) {
            self.draw(cv, k, fonts);
            show = whole;
        } else {
            if matches!(self.page, Page::Library | Page::Deleted) {
                if scroll != held.scroll || swiping || held.swiping {
                    show = show.union(self.loose_rows());
                } else if let Some(film) = self.film_rows().filter(|_| self.offer.changed()) {
                    if film.is_empty() {
                        // (out of sight: its frame counts as drawn, and nothing is shown)
                        self.offer.frame();
                    } else {
                        show = show.union(film);
                        // (a film's frame at its own 12 a second: not a movement for the meter)
                        violet::frame::paced();
                    }
                }
            } else if self.wave_t != held.t {
                show = show.union(self.loose_rows());
            }
            if let Some(caret) = self.caret {
                show = show.union(caret);
            }
            if pop != held.pop {
                show = show.union(menu.unwrap_or(Rect::new(0, 0, 0, 0))).union(held.menu.unwrap_or(Rect::new(0, 0, 0, 0)));
            }
            if !show.is_empty() {
                // everything that lies in those rows is drawn again (what is outside them is
                // skipped by the clip), and only those rows are shown
                let clip = cv.clip();
                cv.set_clip(show);
                self.draw(cv, k, fonts);
                cv.set_clip(clip);
            }
        }
        *held = Held { print: Some(print), scroll, swiping, t: self.wave_t, pop, menu, under: held.under };
        (!show.is_empty()).then_some(show)
    }

    /// One event from the system. True when something on the screen may have changed.
    fn event(&mut self, k: &Kit, event: &violet::Event) -> bool {
        if self.ask.is_some() && matches!(event.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP) {
            self.s_answer(event.kind, event.x as f32 / fp::SCALE, event.y as f32 / fp::SCALE, event.t_us);
            return true;
        }
        let changed = self.happens(k, event);
        if studio::on() && matches!(self.sheet, Sheet::Trim | Sheet::Erase) {
            self.s_ask(k);
        }
        changed
    }
    fn happens(&mut self, k: &Kit, event: &violet::Event) -> bool {
        if event.kind == device::LIFECYCLE {
            if event.focus_gained() {
                self.active = true;
                // a setting may have changed while another application was in front
                fp::refresh();
            } else if event.value == device::FOCUS_LOST {
                self.active = false;
                self.player = None;
                self.finish();
            }
            self.let_go();
            return true;
        }
        if !self.active {
            return false;
        }
        if self.sheet == Sheet::Rename || (self.typing && self.page == Page::Library) {
            // a touch that begins on the keyboard is the keyboard's until it lifts
            let touch = matches!(event.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP);
            if touch && (self.on_keys || (event.kind == device::TOUCH_DOWN && event.y >= violet::keyboard::TOP)) {
                self.on_keys = event.kind != device::TOUCH_UP;
                let written = self.field.before(self.written()).to_string();
                for key in self.keyboard.touch(event.kind, event.x, event.y, &written) {
                    self.type_key(key);
                }
                self.keyboard_gen += 1;
                return true;
            }
            if let Some(key) = violet::keyboard::from_event(event) {
                self.type_key(key);
                self.keyboard_gen += 1;
                return true;
            }
            // (a finger on what is written, on its menu or on what is taken of it)
            let (x, y) = (event.x as f32 / fp::SCALE, event.y as f32 / fp::SCALE);
            // (the cross at its end is a key of its own)
            let (left, wide) = if self.sheet == Sheet::Rename { studio::NAME_AT } else { (fp::studio::EDGE, fp::kit::W) };
            let cross = event.kind == device::TOUCH_DOWN && !self.written().is_empty() && fp::kit::clears(left, wide, x);
            if cross && studio::on() && self.sheet == Sheet::Rename && fp::snap(self.s_sheet_top(Sheet::Rename)) + studio::NAME_FIELD <= y {
                self.name.clear();
                self.field.clear();
                self.keyboard_gen += 1;
                return true;
            }
            let text = if self.sheet == Sheet::Rename { &mut self.name } else { &mut self.search };
            if touch && studio::on() && !cross && self.field.touch(text, event.kind, x, y).is_some() {
                (self.down, self.pressed) = (None, None);
                self.keyboard_gen += 1;
                return true;
            }
        }
        self.stamp = event.t_us;
        let (x, y) = (event.x as f32 / fp::SCALE, event.y as f32 / fp::SCALE);
        match event.kind {
            device::TOUCH_DOWN => {
                self.touch_down(k, x, y, (event.x, event.y));
                true
            }
            device::TOUCH_MOVE => self.touch_move(k, x, y, (event.x, event.y)),
            device::TOUCH_UP => {
                self.touch_up(k, x, y, (event.x, event.y));
                true
            }
            _ => false,
        }
    }

    /// Handle one `violet::app_api` request. Intentionally exposes read-only state/listing
    /// and non-destructive library search; microphone capture always remains user-initiated.
    fn handle_app_api(&mut self, method: &str, payload: &[u8]) -> (String, bool) {
        let busy = self.down.is_some() || self.on_keys || self.sheet != Sheet::None || self.ask.is_some();
        match method {
            "state" => {
                if busy || !payload.is_empty() {
                    return ("busy_or_invalid".into(), false);
                }
                let page = match self.page {
                    Page::Library => "library",
                    Page::Deleted => "deleted",
                    Page::Live => "live",
                    Page::Detail => "detail",
                };
                let clip_count = self.book.clips.iter().filter(|c| !c.deleted).count();
                let deleted_count = self.deleted_count();
                let shown_count = self.shown_ref().len();
                let detail = (self.page == Page::Detail)
                    .then(|| self.book.clips.get(self.index))
                    .flatten()
                    .map(|c| {
                        serde_json::json!({
                            "id": c.source,
                            "title": c.title,
                            "duration_s": (c.duration() * 10.0).round() / 10.0,
                        })
                    });
                let body = serde_json::json!({
                    "page": page,
                    "recording": self.recording(),
                    "paused": self.paused,
                    "playing": self.player.is_some(),
                    "clip_count": clip_count,
                    "deleted_count": deleted_count,
                    "shown_count": shown_count,
                    "search": self.search,
                    "detail": detail,
                });
                (body.to_string(), false)
            }
            "list" => {
                if busy || !payload.is_empty() {
                    return ("busy_or_invalid".into(), false);
                }
                let indices = self.shown();
                let total = indices.len();
                let mut clips: Vec<serde_json::Value> = Vec::new();
                let mut truncated = false;
                for &idx in &indices {
                    let clip = &self.book.clips[idx];
                    let entry = serde_json::json!({
                        "id": clip.source,
                        "title": clip.title,
                        "duration_s": (clip.duration() * 10.0).round() / 10.0,
                        "created": clip.created,
                    });
                    clips.push(entry);
                    let candidate = serde_json::json!({
                        "total": total,
                        "truncated": clips.len() < total,
                        "clips": clips,
                    })
                    .to_string();
                    if candidate.len() > violet::app_api::MAX_PAYLOAD {
                        clips.pop();
                        truncated = true;
                        break;
                    }
                }
                let body = serde_json::json!({
                    "total": total,
                    "truncated": truncated,
                    "clips": clips,
                });
                (body.to_string(), false)
            }
            "search" => {
                if busy || self.page != Page::Library {
                    return ("busy_or_invalid".into(), false);
                }
                let Ok(raw) = std::str::from_utf8(payload) else {
                    return ("busy_or_invalid".into(), false);
                };
                let query = raw.trim();
                if query.chars().count() > 64 || query.chars().any(char::is_control) {
                    return ("busy_or_invalid".into(), false);
                }
                self.search.clear();
                self.search.push_str(query);
                self.scroll.set(0.);
                let matches = self.shown_ref().len();
                let body = serde_json::json!({
                    "search": self.search,
                    "matches": matches,
                });
                (body.to_string(), true)
            }
            _ => ("unsupported".into(), false),
        }
    }
}

/// A page that arrives or leaves: where it stands (device px), from the right or from below,
/// arriving or leaving, and the page it came from.
struct Arriving {
    pos: Glide,
    from_right: bool,
    opening: bool,
    from: Page,
}

/// The pages that move, as the loop keeps them: one that arrives or leaves, or one from the right
/// that a finger draws back. They move as pictures, which are drawn only when what they show changes.
struct Turns {
    /// The page in view as a picture of its own: what a slide or a carry moves, and what a moving
    /// sheet stands over (otherwise every frame is drawn straight on the screen's surface, perf-4);
    /// and what it shows while it moves.
    page: Canvas,
    print: Option<(u64, u64)>,
    /// The page shown last.
    shown: Page,
    arriving: Option<Arriving>,
    /// The page the one that arrives moves over, or the one that leaves.
    shot: Canvas,
    /// The recordings, under a page from the right: drawn before a finger wants them.
    under: Canvas,
    ready: Ready<u64>,
    held: Held,
}

impl Turns {
    fn new(app: &Recorder) -> Turns {
        let new = || Canvas::new(violet::W, violet::H);
        Turns { page: new(), print: None, shown: app.page, arriving: None, shot: new(), under: new(), ready: Ready::default(), held: Held::default() }
    }

    /// The picture of `now`, on the screen surface `cv`; which rows to show, if anything of it is new.
    fn picture(&mut self, app: &mut Recorder, cv: &mut Canvas, k: &Kit, fonts: &Fonts, now: Instant) -> Option<Rect> {
        let whole = Rect::new(0, 0, cv.w as i32, cv.h as i32);
        if app.page != self.shown {
            // going deeper arrives from the right, a task from the bottom; leaving retraces it
            let from_right = !(app.page == Page::Live || self.shown == Page::Live);
            let opening = self.shown == Page::Library;
            let far = if from_right { cv.w } else { cv.h } as f32;
            match self.arriving.as_mut().filter(|a| a.from == app.page && a.from_right == from_right) {
                // sent back while it still moves: the same movement turns with the speed it
                // has, and the page that was drawn live becomes the picture
                Some(a) => {
                    std::mem::swap(&mut self.shot, &mut self.page);
                    (a.opening, a.from) = (!a.opening, self.shown);
                    match (a.opening, from_right) {
                        (false, true) => a.pos.leave(far, 0., now),
                        (opening, _) => a.pos.to(if opening { 0. } else { far }, opening, 0., now),
                    }
                }
                // one movement for all that opens and closes (spring::Glide), from rest; a
                // page drawn back and let go leaves from where the finger left it, at the
                // hand's speed; and over the glass's side it goes at a pace, and is gone there
                None => {
                    let thrown = app.thrown.take().filter(|_| from_right && !opening);
                    // (the picture of what was shown: the page alone if a finger carried it)
                    if self.print.is_some() { std::mem::swap(&mut self.shot, &mut self.page) } else { self.shot.copy_rows(cv, 0, cv.h as i32) }
                    let at = thrown.map_or(app.carry.value * fp::SCALE, |go| go.at).clamp(0., far);
                    app.carry.set(0.);
                    let mut pos = Glide::at(if opening { far } else { at });
                    match thrown {
                        Some(go) => pos.leave(far, go.speed * fp::SCALE, go.since),
                        None if from_right && !opening => pos.leave(far, 0., now),
                        None => pos.to(if opening { 0. } else { far }, opening, 0., now),
                    }
                    self.arriving = Some(Arriving { pos, from_right, opening, from: self.shown });
                }
            }
            self.shown = app.page;
            self.print = None;
        }
        if let Some(a) = self.arriving.take_if(|a| a.opening && a.from_right && app.back.has()) {
            // (a finger takes a page that is still on its way in: that waits for it where it is)
            app.back.begins_at(a.pos.value);
        }
        if let Some(at) = app.back.picture(now) {
            // (a finger has it: it is where that was at this picture's own moment)
            app.carry.set(at / fp::SCALE);
        }
        let carried = app.carried();
        if self.arriving.is_none() && carried.is_none() {
            self.print = None;
            return app.frame(cv, &mut self.page, k, fonts, &mut self.held);
        }
        self.held = Held::default();
        // the page in view, as a picture: drawn whole, or only what moves alone on it (the wave)
        let print = (app.scene_print(), app.page_print());
        if self.print != Some(print) {
            if self.print.is_some_and(|p| p.0 == print.0) {
                self.page.set_clip(app.loose_rows());
            }
            app.draw(&mut self.page, k, fonts);
            self.page.reset_clip();
            self.print = Some(print);
        }
        match &mut self.arriving {
            Some(a) => {
                a.pos.advance(now);
                let (under, pane) = if a.opening { (&self.shot, &self.page) } else { (&self.page, &self.shot) };
                kit::slide(cv, &under.px, &pane.px, a.pos.value, a.from_right);
                if !a.pos.moving() {
                    self.arriving = None;
                    cv.copy_rows(&self.page, 0, cv.h as i32);
                    app.bin_goes(k);
                }
            }
            None => {
                // the page where the finger has it, over the recordings
                self.ready.whole(&mut self.under, app.under_print(), |cv| app.draw_under(cv, k, fonts));
                kit::slide(cv, &self.under.px, &self.page.px, carried.unwrap_or(0.) * fp::SCALE, true);
            }
        }
        Some(whole)
    }

    /// While nothing moves: a part of the recordings under a page from the right, so that a finger
    /// that draws it back need not wait for them. True: there may be more of it to draw.
    fn ahead(&mut self, app: &mut Recorder, k: &Kit, fonts: &Fonts) -> bool {
        if !matches!(app.page, Page::Deleted | Page::Detail) || app.page != self.shown || app.down.is_some() || self.arriving.is_some() || app.carried().is_some() {
            return false;
        }
        self.ready.more(&mut self.under, app.under_print(), |cv| app.draw_under(cv, k, fonts))
    }

    /// The look may have changed, or the application comes back: everything is drawn anew.
    fn forget(&mut self) {
        (self.held, self.print) = (Held::default(), None);
        self.ready.gone();
    }
}

fn main() {
    // (white in the light, in the tones of the look that is worn; in the dark every grey for the dark's)
    fp::look::dark_by_exchange();
    fp::look::by_day();
    let mut screen = Screen::open().expect("display");
    let mut cv = screen.canvas();
    let input = violet::events().expect("input");
    let k = Kit::load();
    let fonts = Fonts::load();
    let Ok(book) = Library::open() else {
        parts::ground(&mut cv);
        k.f.label(&mut cv, fp::t().body, "Unable to read recordings", layout::INSET, parts::title_top(false), fp::g().ink_1);
        screen.show_all(&cv);
        for _ in input {}
        return;
    };
    let mut app = Recorder::new(book, stand_in_asked(std::env::var("VIOLET_RECORDER_INPUT").ok().as_deref()));
    let mut turns = Turns::new(&app);
    let mut dirty = true;
    let _ = violet::app_api::advertise(&["state", "list", "search"]);
    println!("recorder: ready");
    loop {
        // everything is brought to the instant of the frame to be drawn, on the panel's grid
        // (diag-perf M1), whatever moment the loop woke at
        let now = violet::frame::time();
        dirty |= app.tick(now);
        dirty |= app.step_taken(&k, now);
        // a frame is drawn once per frame of the panel, when it is due, never once per event
        // (perf-4: events that came faster than frames queued up and the list fell behind)
        let mut wait = None;
        if app.active && (dirty || turns.arriving.is_some() || app.back.wants()) {
            let due = violet::frame::due();
            if due.is_zero() {
                if let Some(r) = turns.picture(&mut app, &mut cv, &k, &fonts, now) {
                    screen.show(&cv, r);
                }
                dirty = false;
            } else {
                wait = Some(due);
            }
        }
        let wait = wait.or_else(|| if app.active && turns.arriving.is_some() { Some(Duration::ZERO) } else { app.rest() });
        // (nothing moves: the recordings under a page are drawn ahead, a part a turn)
        let wait = if app.active && wait != Some(Duration::ZERO) && !dirty && turns.ahead(&mut app, &k, &fonts) { Some(Duration::ZERO) } else { wait };
        let first = match wait {
            Some(wait) => match input.recv_timeout(wait) {
                Ok(e) => e,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => return,
            },
            None => {
                let Ok(e) = input.recv() else { return };
                e
            }
        };
        // everything that queued up is handled, in order, before the next frame is drawn
        let mut handle = |evt: &violet::Event| -> bool {
            if evt.kind == device::APP_API {
                if app.active {
                    if let Ok(Some(request)) = violet::app_api::take() {
                        let (response, changed) = app.handle_app_api(&request.method, &request.payload);
                        let _ = request.respond(response.as_bytes());
                        return changed;
                    }
                }
                return false;
            }
            app.event(&k, evt)
        };
        let mut refocused = first.focus_gained();
        dirty |= handle(&first);
        for _ in 0..256 {
            let Ok(e) = input.try_recv() else { break };
            refocused |= e.focus_gained();
            dirty |= handle(&e);
        }
        if refocused || !app.active {
            // (the look may have changed: the next frame is drawn whole)
            turns.forget();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};

    fn app() -> Recorder {
        kit::alone();
        wear(settings_from(&[]));
        Recorder::new(Library::examples(1_796_000_000), None)
    }

    /// handoff/screens/recorder-list.json, recorder-recording.json, recorder-detail.json.
    #[test]
    fn the_screens_measure_as_the_reference_s() {
        let (app, k) = (app(), Kit::load());
        assert_eq!(bar_height(), 66.);
        // the search field stands under the headline, the list a rhythm under it
        assert_eq!((app.search_top(), app.window()), (98., (162., 703.)));
        assert_eq!(app.bar_frame(&k, 1), Some((12., 232., 336., 66.)));
        assert_eq!(app.record_frame(), (707., 81.));
        // a recording being made: the waveform at 187.25, 364.5 high, the time 16 under it
        assert_eq!(stage(false, 1, false), Stage { wave: 187.25, height: 364.5, clock: 567.75, overview: None });
        // one recording, under the bar with the back key
        assert_eq!(stage(true, 1, false), Stage { wave: 211.25, height: 364.5, clock: 591.75, overview: None });
        // trimming takes room: the waveform gives way, but never under two modules
        let trim = stage(true, 2, true);
        assert!(trim.height >= 162. && trim.height < 364.5 && trim.overview.is_some());
    }

    /// A sheet with a grab line follows the finger that pulls it down (the slop taken out),
    /// comes back up with the hand when let go short, and goes when thrown past half its way.
    #[test]
    fn a_sheet_follows_the_finger_down_and_is_thrown_away() {
        kit::alone();
        let (k, mut app) = (Kit::load(), Recorder::new(Library::examples(1_796_000_000), None));
        app.page = Page::Detail;
        app.sheet = Sheet::Options;
        let now = Instant::now();
        app.settle(now);
        app.rise.advance(now + Duration::from_secs(2));
        assert!(app.rise.value() == 0. && !app.rise.moving());
        let top = kit::sheet_tops(&k.f, &app.sheet_parts(), app.sheet_foot())[0] - 2. * space::S4;
        let travel = H - top;
        let y0 = top + 4.;
        let d = |v: f32| (v * fp::SCALE) as i32;
        let at = |app: &mut Recorder, kind: u16, y: f32, ms: u64| {
            app.stamp = 1_000 + ms * 1_000;
            match kind {
                device::TOUCH_DOWN => app.touch_down(&k, 180., y, (d(180.), d(y))),
                device::TOUCH_MOVE => {
                    app.touch_move(&k, 180., y, (d(180.), d(y)));
                }
                _ => app.touch_up(&k, 180., y, (d(180.), d(y))),
            }
        };
        at(&mut app, device::TOUCH_DOWN, y0, 0);
        assert!(matches!(app.down.as_ref().unwrap().drag, Drag::Sheet { .. }));
        at(&mut app, device::TOUCH_MOVE, y0 + 40., 16);
        assert!((app.rise.value() * travel - 30.).abs() < 0.01, "{}", app.rise.value() * travel);
        // held, it is not sent back up by itself
        app.settle(Instant::now());
        assert!(app.rise.value() > 0. && app.drawn == Sheet::Options);
        // let go short and slowly: back up
        at(&mut app, device::TOUCH_UP, y0 + 41., 300);
        assert!(app.rise.moving() && app.rise.opening() && app.sheet == Sheet::Options);
        // thrown down: it goes, and the sheet is let go
        app.rise.hold(0.);
        at(&mut app, device::TOUCH_DOWN, y0, 1000);
        for (n, dy) in [30., 80., 140.].into_iter().enumerate() {
            at(&mut app, device::TOUCH_MOVE, y0 + dy, 1016 + 16 * n as u64);
        }
        at(&mut app, device::TOUCH_UP, y0 + 150., 1064);
        assert_eq!(app.sheet, Sheet::None);
        assert!(app.rise.moving() && !app.rise.opening());
    }

    /// The recently deleted page is drawn back by its left edge one to one (the slop taken
    /// out), glides back when let go short, and drawn far, it is the way back to the list.
    #[test]
    fn a_page_from_the_right_is_drawn_back_by_its_edge() {
        let (k, mut app) = (Kit::load(), Recorder::new(Library::examples(1_796_000_000), None));
        app.page = Page::Deleted;
        let d = |v: f32| (v * fp::SCALE) as i32;
        let at = |app: &mut Recorder, kind: u16, x: f32, ms: u64| {
            app.stamp = 1_000 + ms * 1_000;
            match kind {
                device::TOUCH_DOWN => app.touch_down(&k, x, 400., (d(x), d(400.))),
                device::TOUCH_MOVE => {
                    app.touch_move(&k, x, 400., (d(x), d(400.)));
                }
                _ => app.touch_up(&k, x, 400., (d(x), d(400.))),
            }
        };
        at(&mut app, device::TOUCH_DOWN, 6., 0);
        at(&mut app, device::TOUCH_MOVE, 50., 16);
        assert!(app.carried().is_some());
        // (the finger has been there for long: its picture says where the page is)
        assert!((app.back.picture(Instant::now()).unwrap() / fp::SCALE - fp::back::along(44.)).abs() < 0.01);
        at(&mut app, device::TOUCH_UP, 51., 400);
        assert!(app.carry.moving() && app.carry.target == 0. && app.page == Page::Deleted);
        at(&mut app, device::TOUCH_DOWN, 6., 1000);
        for (n, x) in [60., 150., 240.].into_iter().enumerate() {
            at(&mut app, device::TOUCH_MOVE, x, 1016 + 16 * n as u64);
        }
        at(&mut app, device::TOUCH_UP, 250., 1064);
        assert_eq!(app.page, Page::Library);
        let go = app.thrown.take().unwrap();
        assert!(go.speed > 1000. && go.leaves, "{go:?}");
    }

    /// Recorder with a page open, as its loop runs it (violet::faceplate::swiped).
    struct Runs {
        app: Recorder,
        turns: Turns,
        k: Kit,
        fonts: Fonts,
        cv: Canvas,
        dirty: bool,
    }
    impl Runs {
        fn new(page: Page) -> Runs {
            let (k, fonts) = (Kit::load(), Fonts::load());
            let mut app = Recorder::new(Library::examples(1_796_000_000), None);
            app.book.clips[1].deleted = true;
            if page == Page::Detail { app.open(0) } else { app.page = page }
            app.notice = None;
            let (mut turns, mut cv) = (Turns::new(&app), Canvas::new(violet::W, violet::H));
            turns.picture(&mut app, &mut cv, &k, &fonts, Instant::now());
            while turns.ahead(&mut app, &k, &fonts) {}
            Runs { app, turns, k, fonts, cv, dirty: false }
        }
    }
    impl fp::swiped::Page for Runs {
        fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, _: Instant) {
            self.dirty |= self.app.event(&self.k, &violet::Event { t_us, kind, code: 0, x, y, value: 0 });
        }
        fn picture(&mut self, now: Instant) -> Option<f32> {
            self.dirty |= self.app.tick(now);
            if std::mem::take(&mut self.dirty) || self.turns.arriving.is_some() || self.app.back.wants() {
                self.turns.picture(&mut self.app, &mut self.cv, &self.k, &self.fonts, now);
            }
            self.turns.arriving.as_ref().map(|a| a.pos.value).or(self.app.carried().map(|c| c * fp::SCALE))
        }
        fn wants(&self) -> bool {
            self.dirty || self.turns.arriving.is_some() || self.app.rest() == Some(Duration::ZERO)
        }
        fn glass(&self) -> &Canvas {
            &self.cv
        }
        fn whole(&mut self) -> Canvas {
            let mut c = Canvas::new(violet::W, violet::H);
            self.app.paint(&mut c, &self.k, &self.fonts);
            c
        }
    }

    /// While one looks for something nothing moves but the caret, and only that is drawn: the picture is the one of a whole frame.
    #[test]
    fn the_caret_of_the_search_goes_and_comes() {
        in_both_looks(|_| {
            let mut p = Runs::new(Page::Library);
            p.app.typing = true;
            p.app.keyboard.stand();
            // (what finds nothing has a film of its own)
            p.app.search = p.app.book.clips[0].title.chars().take(3).collect();
            let (mut app, mut turns, mut parts) = (p.app, p.turns, 0);
            let mut cv = p.cv;
            turns.picture(&mut app, &mut cv, &p.k, &p.fonts, violet::frame::time());
            violet::still::only_the_caret_moves(&mut cv, |cv| {
                let now = violet::frame::time();
                let draws = app.tick(now);
                if draws {
                    let shown = turns.picture(&mut app, cv, &p.k, &p.fonts, now);
                    parts += usize::from(shown.is_some_and(|r| r.width() < 20));
                }
                draws
            });
            assert!(parts >= 4, "only it is drawn: {parts}");
            let mut whole = Canvas::new(violet::W, violet::H);
            app.paint(&mut whole, &p.k, &p.fonts);
            assert!(violet::still::differs(&whole, whole.bounds(), &cv, (0, 0)).is_none_or(|(n, _)| n < 6 * 60));
        });
    }

    /// `test` is gone through in the system's look and in the phone's own (it has the look for itself: `kit::alone`).
    fn in_both_looks(test: impl Fn(&str)) {
        kit::alone();
        for (name, look) in [("faceplate", &[][..]), ("phone", fp::look::PHONE_BASE)] {
            wear(settings_from(look));
            test(name);
        }
        wear(settings_from(&[]));
    }

    /// 27 December: a page goes with the finger as even as the pictures come, rests where it rests and is drawn no more meanwhile, goes on as it went when it is let go, is
    /// gone soon, and nothing of it is seen after that. (SWIPES=DIR: as pictures.)
    #[test]
    fn a_page_goes_with_the_finger_as_even_as_the_pictures_come() {
        in_both_looks(|look| {
            for page in [Page::Deleted, Page::Detail] {
                let name = format!("recorder-{look}-{page:?}").to_lowercase();
                fp::swiped::goes_back(|| Runs::new(page), &name, 6., 400.);
                fp::swiped::comes_back(|| Runs::new(page), &format!("{name}-stays"), 6., 400.);
            }
        });
    }

    /// A page goes back from anywhere on it (27 December, the owner: "universally in place"), but not from what is pushed sideways itself: the waveform, and the bar and handles of a trim. And a
    /// finger that goes across a row of the first page opens nothing.
    #[test]
    fn a_page_goes_back_from_anywhere_but_the_waveform() {
        in_both_looks(|_| goes_back_from_anywhere_but_the_waveform());
    }
    fn goes_back_from_anywhere_but_the_waveform() {
        fp::swiped::from_anywhere(|| Runs::new(Page::Deleted), "recorder-deleted", &[(6., 420.), (100., 170.), (150., 330.), (200., 745.)]);
        fp::swiped::from_anywhere(|| Runs::new(Page::Detail), "recorder-detail", &[(6., 420.), (120., 160.), (200., 650.), (100., 745.)]);
        fp::swiped::but_not_from(|| Runs::new(Page::Detail), "recorder-detail", &[(150., 420.)]);
        let trims = || {
            let mut p = Runs::new(Page::Detail);
            p.app.trim = Some((0, p.app.pcm.len()));
            p
        };
        let bar = trims().app.stage().overview.unwrap() + 20.;
        fp::swiped::but_not_from(trims, "recorder-trims", &[(100., 380.), (120., bar), (W - layout::INSET - 100., bar)]);
        let mut p = Runs::new(Page::Library);
        let (top, _) = p.app.window();
        let y = top + p.app.place(&p.k).1.unwrap() + 20.;
        assert_eq!(p.app.hit(&p.k, 160., y), Some(Hit::Deleted));
        for by in [130., -45., 0.] {
            for i in 0..=10u64 {
                let kind = if i == 0 { device::TOUCH_DOWN } else if i == 10 { device::TOUCH_UP } else { device::TOUCH_MOVE };
                p.app.event(&p.k, &violet::Event { t_us: 1_000 + 16_000 * i, kind, code: 0, x: fp::px(160. + by * i as f32 / 10.), y: fp::px(y), value: 0 });
            }
            assert_eq!(p.app.page, if by == 0. { Page::Deleted } else { Page::Library }, "by {by}");
        }
    }

    #[test]
    fn the_sound_lies_between_two_lines() {
        // round 27: the hairline under the sound (the time scale's) and the same one over it
        let (_app, k) = (app(), Kit::load());
        let mut cv = Canvas::new(violet::W, violet::H);
        cv.fill(cv.bounds(), fp::g().chassis);
        let st = stage(false, 1, false);
        wave(&mut cv, &k, &[], 0., st.wave, st.height);
        let line = kit::stack(fp::g().chassis, &[fp::g().line]);
        let top = fp::px((st.wave * fp::SCALE).floor() / fp::SCALE);
        // away from the playhead, at the left
        assert_eq!(cv.get(20, top), line, "the line over the sound");
        assert_ne!(cv.get(20, top + 4), line);
    }

    #[test]
    fn a_sheet_and_the_menu_come_and_go_on_the_glide() {
        // round 27: a sheet rises from the bottom edge and goes back down; it stays on the
        // screen until it is gone. The menu scales and fades in and out.
        let mut a = app();
        let t0 = Instant::now();
        let later = |ms: u64| t0 + Duration::from_millis(ms);
        a.sheet = Sheet::Erase;
        a.settle(t0);
        assert_eq!(a.drawn, Sheet::Erase);
        assert!(a.rise.moving() && a.rise.value() > 0.99, "it starts under the edge");
        let (open, close) = ((fp::spring::GLIDE_OPEN * 1000.).round() as u64, (fp::spring::GLIDE_CLOSE * 1000.).round() as u64);
        a.settle(later(16));
        assert!(a.rise.value() > 0.9, "from rest, under a tenth of the way at the first frame: {}", a.rise.value());
        a.settle(later(open));
        assert!(a.rise.value() <= 0.1, "nine tenths of the way after one response: {}", a.rise.value());
        assert!(!a.settle(later(2000)) && a.rise.value() == 0.0, "at rest at its place");
        a.sheet = Sheet::None;
        assert!(a.settle(later(2000)));
        assert_eq!(a.drawn, Sheet::Erase, "going down it is still drawn");
        a.settle(later(2016));
        assert!(a.rise.value() < 0.1, "closing from rest: {}", a.rise.value());
        a.settle(later(2000 + close));
        assert!(a.rise.value() >= 0.9, "closing, nine tenths after its response: {}", a.rise.value());
        a.settle(later(4000));
        assert_eq!(a.drawn, Sheet::None, "gone");
        // the menu
        a.sheet = Sheet::More;
        a.settle(later(4000));
        let (scale, alpha) = a.pop.frame(later(4000)).unwrap();
        assert!(scale < 0.93 && alpha < 0.01, "it opens small and clear");
        a.settle(later(6000));
        assert_eq!(a.pop.frame(later(6000)), Some((1.0, 1.0)));
        assert_eq!(a.drawn, Sheet::None, "a menu is not a sheet");
        a.sheet = Sheet::None;
        a.settle(later(6000));
        a.settle(later(8000));
        assert_eq!(a.pop.frame(later(8000)), None);
    }

    #[test]
    fn a_recording_can_no_longer_be_marked_a_favourite() {
        let words: Vec<_> = Recorder::menu_items().iter().map(|i| i.word).collect();
        assert_eq!(words, ["Rename", "Trim", "Speed and sound", "Duplicate", "Delete"]);
    }

    #[test]
    fn the_keys_carry_a_word_or_their_icon_alone() {
        kit::alone();
        wear(settings_from(&[]));
        assert_eq!(word("Record"), "Record");
        wear(settings_from(&[("recKeys", "icons")]));
        assert_eq!((word("Record"), word("Pause"), word("Play")), ("", "", ""));
        wear(settings_from(&[]));
    }

    #[test]
    fn a_touch_finds_what_is_under_it() {
        let (mut app, k) = (app(), Kit::load());
        // Round 23: the field at 98, the bars from 162, 66 high and 4 apart
        assert_eq!(app.hit(&k, 180., 196.), Some(Hit::Bar(0)));
        assert_eq!(app.hit(&k, 180., 256.), Some(Hit::Bar(1)));
        assert_eq!(app.hit(&k, 180., 230.), None, "the seam between two bars is no bar");
        assert_eq!(app.hit(&k, 180., 122.), Some(Hit::Search));
        assert_eq!(app.hit(&k, 180., 750.), Some(Hit::Record));
        // deleted, a recording leaves the list, a row to what was deleted appears, and Undo brings it back
        app.delete_clip(0);
        assert_eq!(app.list(false), [1]);
        assert_eq!(app.hit(&k, 180., 196.), Some(Hit::Bar(1)));
        assert_eq!(app.hit(&k, 180., 162. + 66. + 24. + 20.), Some(Hit::Deleted));
        let (x, y, w, h) = app.notice_key(&k).unwrap();
        assert_eq!(app.hit(&k, x + w / 2., y + h / 2.), Some(Hit::Undo));
        app.act(Hit::Undo);
        assert_eq!(app.list(false), [0, 1]);
        // (where the library cannot be written, as in this test, a notice says so)
        assert!(app.notice.as_ref().is_none_or(|n| n.undo.is_none()));
    }

    /// recorder.js: Record (accent) is felt as it goes down; a recording begins with a commit;
    /// a touch beside "Delete all for good?" warns; a switch thrown commits.
    #[test]
    fn record_presses_on_touch_down_and_the_sheet_that_must_be_answered_warns() {
        use violet::faceplate::feel;
        let (mut app, k) = (app(), Kit::load());
        feel::record(true);
        app.touch_down(&k, 180., 750., (fp::px(180.), fp::px(750.)));
        assert_eq!(app.pressed, Some(Hit::Record), "pressed on the frame it goes down");
        assert_eq!(feel::take(), ["press"]);
        assert_eq!(app.key_feel(Hit::Bar(0)), None);
        assert_eq!(app.key_feel(Hit::Back), Some("press"));
        app.down = None;
        app.pressed = None;
        app.sheet = Sheet::Erase;
        assert_eq!(app.key_feel(Hit::Part(1)), None, "Delete all is a fault key, not a strong one");
        app.down = Some(Down { x: 180., y: 20., drag: Drag::None, moved: false, oy: 0., trail: Default::default() });
        app.touch_up(&k, 180., 20., (fp::px(180.), fp::px(20.)));
        assert_eq!(app.sheet, Sheet::Erase);
        assert_eq!(feel::take(), ["warning"]);
        app.sheet = Sheet::None;
        app.act(Hit::Row(0));
        assert_eq!(feel::take(), ["commit"]);
        feel::record(false);
    }

    /// Back held down on a recording and let go: the recordings come, and the back key of
    /// Recently deleted (the same key) is at rest there, not springing up. A key held as the
    /// Recorder goes behind is at rest when it comes back.
    #[test]
    fn a_key_let_go_as_its_page_goes_is_at_rest_on_the_next() {
        let (mut app, k, fonts) = (app(), Kit::load(), Fonts::load());
        let mut cv = Canvas::new(violet::W, violet::H);
        app.page = Page::Detail;
        app.draw(&mut cv, &k, &fonts);
        let (x, y) = (parts::BACK.0 + parts::BACK.2 - 4., parts::BACK.1 + parts::BACK.2 / 2.);
        assert!(x >= fp::back::edge(), "on the key, off the edge");
        app.touch_down(&k, x, y, (fp::px(x), fp::px(y)));
        assert_eq!(app.pressed, Some(Hit::Back));
        app.draw(&mut cv, &k, &fonts);
        assert!(app.presses.moving() && app.rest().is_some(), "frames while it goes down");
        std::thread::sleep(Duration::from_millis(300));
        assert!(!app.presses.moving(), "held all the way down");
        assert!(app.travel(Hit::Back) > 1.9);
        app.touch_up(&k, x, y, (fp::px(x), fp::px(y)));
        assert_eq!(app.page, Page::Library, "back to the recordings");
        app.draw(&mut cv, &k, &fonts);
        assert!(!app.presses.moving(), "no frames for a key no one sees");
        app.page = Page::Deleted;
        app.draw(&mut cv, &k, &fonts);
        assert!(!app.presses.moving() && app.travel(Hit::Back) == 0., "at rest, not springing up");
        // a key let go on its own page comes back there over frames, and frames are asked for
        app.touch_down(&k, x, y, (fp::px(x), fp::px(y)));
        app.draw(&mut cv, &k, &fonts);
        std::thread::sleep(Duration::from_millis(300));
        app.pressed = None;
        app.down = None;
        app.draw(&mut cv, &k, &fonts);
        assert!(app.presses.moving() && app.rest().is_some_and(|w| w <= Duration::from_millis(17)), "frames while it comes back");
        std::thread::sleep(Duration::from_millis(400));
        assert!(!app.presses.moving() && app.travel(Hit::Back) == 0.);
        // held as the Recorder goes behind: at rest when it is seen again
        app.touch_down(&k, x, y, (fp::px(x), fp::px(y)));
        app.draw(&mut cv, &k, &fonts);
        std::thread::sleep(Duration::from_millis(300));
        app.let_go();
        assert!(app.pressed.is_none() && app.down.is_none());
        assert!(!app.presses.moving());
        app.draw(&mut cv, &k, &fonts);
        assert!(!app.presses.moving() && app.travel(Hit::Back) == 0.);
    }

    /// HANDOFF round 17: found by name or by day; "Recently deleted" is not shown while
    /// searching; one line when there is nothing; the key gives way to the keyboard.
    #[test]
    fn a_search_narrows_the_list_by_name_or_by_day() {
        let (mut app, k) = (app(), Kit::load());
        app.book.clips[1].deleted = true;
        assert!(app.place(&k).1.is_some());
        app.search = "ing 2".into();
        assert_eq!(app.shown(), [0]);
        assert_eq!(app.place(&k).1, None);
        app.search = day(app.book.clips[0].created).to_uppercase();
        assert_eq!(app.shown(), [0]);
        app.search = "tape".into();
        assert!(app.shown().is_empty());
        // nothing found: the bar that hands the search to the agent stands in the list
        assert_eq!(app.place(&k), (vec![], None, fp::parts::offer_height() + layout::STACK_LG));
        // the caret in the field brings the keyboard; the key rides on it, a control high
        app.act(Hit::Search);
        app.keyboard.stand();
        assert!(app.typing);
        // (handoff/screens/notes-typing.json, 2 December: the key 48 high, 8 above the keyboard, the
        // window 4 above the key; the keyboard is the iPhone's since 9 December, 229.55 high)
        let key = 800.0 - violet::keyboard::HEIGHT - 12.0 - 48.0;
        assert_eq!((app.deck_row(), app.record_frame()), (key, (key, 48.)));
        assert_eq!(app.window().1, key - 4.0);
        // typing writes into the field, and the action key puts the keyboard away
        app.search.clear();
        app.type_key(Key::Char('2'));
        assert_eq!((app.search.as_str(), app.shown()), ("2", vec![0]));
        app.type_key(Key::Go);
        assert!(!app.typing);
    }

    /// Sixteen recordings: a list longer than its window.
    fn many() -> Recorder {
        kit::alone();
        wear(settings_from(&[]));
        let mut book = Library::examples(1_796_000_000);
        for i in 0..14 {
            let mut c = Clip::new(10 + i as u64, (5 + i) * RATE, 1_796_000_000 - (i as i64 + 6) * 86400);
            c.seed = Some(i as u32 + 11);
            book.clips.push(c);
        }
        Recorder::new(book, None)
    }

    fn touch(kind: u16, y: f32, ms: u64) -> violet::Event {
        violet::Event { t_us: 1_000 + ms * 1_000, kind, code: 0, x: fp::px(180.), y: fp::px(y), value: 0 }
    }

    /// The frame `frame` drew is the frame drawn whole, pixel for pixel.
    #[track_caller]
    fn as_whole(app: &Recorder, cv: &Canvas, k: &Kit, fonts: &Fonts) {
        let mut whole = Canvas::new(cv.w, cv.h);
        app.paint(&mut whole, k, fonts);
        let differ = cv.px.iter().zip(whole.px.iter()).filter(|(a, b)| a != b).count();
        assert_eq!(differ, 0, "the frame is not the frame drawn whole");
    }

    /// perf-4: the moves of a finger that queued up are all handled before one frame is drawn
    /// (events never draw), and a frame of a scroll draws and shows only the list's window, at
    /// the screen's width (Display copies whole rows on the GPU), the same as drawn whole.
    #[test]
    fn a_scroll_draws_and_shows_only_the_list_s_window() {
        let (mut app, k, fonts) = (many(), Kit::load(), Fonts::load());
        let (mut cv, mut page, mut held) = (Canvas::new(violet::W, violet::H), Canvas::new(violet::W, violet::H), Held::default());
        let whole = cv.bounds();
        let mut frame = |app: &mut Recorder, cv: &mut Canvas| {
            app.tick(Instant::now());
            app.frame(cv, &mut page, &k, &fonts, &mut held)
        };
        assert_eq!(frame(&mut app, &mut cv), Some(whole), "the first frame is whole");
        assert_eq!(frame(&mut app, &mut cv), None, "nothing changed: nothing is shown");
        // a finger comes down on the list and moves: the press it took back is drawn whole
        app.event(&k, &touch(device::TOUCH_DOWN, 400., 0));
        for n in 1..=5u64 {
            app.event(&k, &touch(device::TOUCH_MOVE, 400. - 9. * n as f32, 8 * n));
        }
        frame(&mut app, &mut cv);
        // then five moves, one frame: the window's rows only
        for n in 6..=10u64 {
            app.event(&k, &touch(device::TOUCH_MOVE, 400. - 9.3 * n as f32, 8 * n));
        }
        let (top, bottom) = app.window();
        let shown = frame(&mut app, &mut cv).expect("a frame");
        assert_eq!(shown, Rect::new(0, fp::px(top), violet::W as i32, fp::px(bottom)));
        assert!(shown.height() >= 64);
        as_whole(&app, &cv, &k, &fonts);
        // let go: the list coasts, a window a frame
        app.event(&k, &touch(device::TOUCH_UP, 400. - 9.3 * 11., 88));
        assert!(app.scroll.moving());
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(frame(&mut app, &mut cv), Some(shown));
        as_whole(&app, &cv, &k, &fonts);
    }

    /// A bar swiped aside under the finger: each frame draws the list's window again with the
    /// row where the finger has it (the row's offset is set, not moving), the same as drawn whole.
    #[test]
    fn a_bar_swiped_aside_is_drawn_where_the_finger_has_it() {
        let (mut app, k, fonts) = (many(), Kit::load(), Fonts::load());
        let (mut cv, mut page, mut held) = (Canvas::new(violet::W, violet::H), Canvas::new(violet::W, violet::H), Held::default());
        let at = |kind: u16, x: f32, ms: u64| violet::Event { t_us: 1_000 + ms * 1_000, kind, code: 0, x: fp::px(x), y: fp::px(196.), value: 0 };
        app.tick(Instant::now());
        app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
        app.event(&k, &at(device::TOUCH_DOWN, 300., 0));
        app.tick(Instant::now());
        app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
        let mut shown_rows = 0;
        for n in 1..8u64 {
            assert!(app.event(&k, &at(device::TOUCH_MOVE, 300. - 14. * n as f32, 16 * n)));
            app.tick(Instant::now());
            if let Some(r) = app.frame(&mut cv, &mut page, &k, &fonts, &mut held) {
                shown_rows = r.height();
            }
            as_whole(&app, &cv, &k, &fonts);
        }
        assert!(app.swipe.engaged() && shown_rows > 0 && shown_rows < violet::H as i32, "{shown_rows}");
    }

    /// A recording is pushed to the left and goes under the edge of the glass, the others close up, and it lies in Recently deleted; pulled out of there it is in its place again, to the bit. Every frame draws only the rows of the list, the same as drawn whole. RECORDER_SHOTS=DIR: as pictures, as it
    /// looks on the phone (this test alone, since the look is one for all of them).
    #[test]
    fn a_recording_pushed_under_the_edge_can_be_had_back() {
        let (mut app, k, fonts) = (many(), Kit::load(), Fonts::load());
        let dir = std::env::var("RECORDER_SHOTS").ok();
        if dir.is_some() {
            kit::alone();
            wear(settings_from(fp::look::PHONE_BASE));
        }
        let (mut cv, mut page, mut held) = (Canvas::new(violet::W, violet::H), Canvas::new(violet::W, violet::H), Held::default());
        let (mut now, mut n) = (Instant::now(), 0u64);
        let y = app.window().0 + 2.5 * (bar_height() + layout::SEAM);
        let mut frame = |app: &mut Recorder, touch: Option<(u16, f32)>| -> i32 {
            now += Duration::from_micros(16_667);
            n += 1;
            violet::frame::stands_at(Some(now));
            if let Some((kind, x)) = touch {
                app.event(&k, &violet::Event { t_us: fp::back::touch_time(now - Duration::from_millis(2)), kind, code: 0, x: fp::px(x), y: fp::px(y), value: 0 });
            }
            app.tick(now);
            // (where the library cannot be written, as in this test, a notice says so)
            app.notice = None;
            app.step_taken(&k, now);
            let shown = app.frame(&mut cv, &mut page, &k, &fonts, &mut held).map_or(0, |r| r.height());
            as_whole(app, &cv, &k, &fonts);
            violet::frame::stands_at(None);
            if let Some(dir) = &dir {
                let mut out = b"P6 720 1600 255\n".to_vec();
                out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(format!("{dir}/{n:03}.ppm"), out).unwrap();
            }
            shown
        };
        frame(&mut app, None);
        let all = app.list(false);
        let third = all[2];
        frame(&mut app, Some((device::TOUCH_DOWN, 320.)));
        for i in 1..=16 {
            let rows = frame(&mut app, Some((device::TOUCH_MOVE, 320. - 9.5 * i as f32)));
            // (once more all of it: the row under the finger is not pressed any more. On the phone the list is all of the page)
            assert!(i < 3 || dir.is_some() || rows < violet::H as i32, "only the list is drawn again");
        }
        frame(&mut app, Some((device::TOUCH_UP, 168.)));
        for _ in 0..70 {
            frame(&mut app, None);
        }
        assert!(app.book.clips[third].deleted && app.list(false).len() == all.len() - 1 && app.list(true) == [third]);
        assert!(app.swipe.due().is_some() && app.rest().is_some_and(|d| d > Duration::from_secs(4)), "the loop sleeps until it sinks");
        // a tap on another row opens that one, and the edge keeps what it has
        assert!(app.hit(&k, 180., y) == Some(Hit::Bar(all[3])));
        frame(&mut app, Some((device::TOUCH_DOWN, 10.)));
        for i in 1..=16 {
            frame(&mut app, Some((device::TOUCH_MOVE, 10. + 13. * i as f32)));
        }
        frame(&mut app, Some((device::TOUCH_UP, 218.)));
        for _ in 0..70 {
            frame(&mut app, None);
        }
        assert!(app.list(false) == all && app.deleted_count() == 0 && !app.swipe.engaged() && app.swipe.due().is_none());
        // two of them, one after the other into the same place, and both back
        let mut goes = |app: &mut Recorder, from: f32, by: f32| {
            frame(app, Some((device::TOUCH_DOWN, from)));
            for i in 1..=16 {
                frame(app, Some((device::TOUCH_MOVE, from + by * i as f32 / 16.)));
            }
            frame(app, Some((device::TOUCH_UP, from + by)));
            for _ in 0..70 {
                frame(app, None);
            }
        };
        goes(&mut app, 320., -152.);
        goes(&mut app, 320., -152.);
        assert!(app.taken == [third, all[3]] && app.list(false).len() == all.len() - 2);
        goes(&mut app, 10., 208.);
        assert!(app.taken == [third] && app.list(false).len() == all.len() - 1 && app.swipe.due().is_some());
        goes(&mut app, 10., 208.);
        assert!(app.taken.is_empty() && app.list(false) == all && app.swipe.is_empty());
        // the application leaves the glass while a row goes: it is gone, and the edge still has it
        frame(&mut app, Some((device::TOUCH_DOWN, 320.)));
        for i in 1..=8 {
            frame(&mut app, Some((device::TOUCH_MOVE, 320. - 20. * i as f32)));
        }
        frame(&mut app, Some((device::TOUCH_UP, 160.)));
        app.let_go();
        assert!(app.book.clips[third].deleted && app.swipe.due().is_some());
        // a recording is made or taken away for good: what stands where is another matter then
        app.forget_taken();
        assert!(app.swipe.due().is_none() && app.book.clips[third].deleted);
    }

    /// The phone's own look, on its loop's clock: a finger, and the pictures as the loop draws them (rows of what moved, the same as drawn whole).
    struct Hand {
        app: Recorder,
        k: Kit,
        fonts: Fonts,
        turns: Turns,
        cv: Canvas,
        now: Instant,
        n: u64,
        film: Option<Vec<u8>>,
    }
    impl Hand {
        fn new(change: impl FnOnce(&mut Library)) -> Hand {
            kit::alone();
            wear(settings_from(fp::look::PHONE_BASE));
            let mut book = Library::examples(1_796_000_000);
            change(&mut book);
            let app = Recorder::new(book, None);
            let turns = Turns::new(&app);
            Hand { app, k: Kit::load(), fonts: Fonts::load(), turns, cv: Canvas::new(violet::W, violet::H), now: Instant::now(), n: 0, film: None }
        }
        fn frames(&mut self, many: usize) {
            for _ in 0..many {
                self.now += Duration::from_micros(16_667);
                self.n += 1;
                violet::frame::stands_at(Some(self.now));
                self.app.tick(self.now);
                self.app.step_taken(&self.k, self.now);
                self.turns.picture(&mut self.app, &mut self.cv, &self.k, &self.fonts, self.now);
                violet::frame::stands_at(None);
                // (every second pixel of every second row)
                if let Some(film) = &mut self.film {
                    film.extend((0..800).flat_map(|y| (0..360).map(move |x| (x, y))).flat_map(|(x, y)| { let p = self.cv.px[2 * y * violet::W + 2 * x]; [(p >> 16) as u8, (p >> 8) as u8, p as u8] }));
                }
            }
        }
        fn finger(&mut self, kind: u16, x: f32, y: f32) {
            violet::frame::stands_at(Some(self.now));
            self.app.event(&self.k, &violet::Event { t_us: fp::back::touch_time(self.now), kind, code: 0, x: fp::px(x), y: fp::px(y), value: 0 });
            violet::frame::stands_at(None);
            self.frames(1);
        }
        fn tap(&mut self, x: f32, y: f32) {
            self.finger(device::TOUCH_DOWN, x, y);
            self.finger(device::TOUCH_UP, x, y);
            self.frames(80);
        }
        /// Long enough that what is asked can be read.
        fn waits(&mut self) {
            std::thread::sleep(Duration::from_millis(400));
        }
        #[track_caller]
        fn whole(&self) {
            as_whole(&self.app, &self.cv, &self.k, &self.fonts);
        }
        fn row(&self, n: usize) -> f32 {
            self.app.window().0 + (n as f32 + 0.5) * (bar_height() + layout::SEAM) - self.app.scroll.offset()
        }
        const PLAY: (f32, f32) = (180., 756.);
        const MORE: (f32, f32) = (326., 66.);
        fn item(&mut self, n: usize) {
            self.tap(Self::MORE.0, Self::MORE.1);
            assert_eq!(self.app.sheet, Sheet::More);
            let (x, y, _, _) = self.app.menu_frame(&self.k);
            self.tap(x + 40., y + 8. + 52. * (n as f32 + 0.5));
        }
    }

    /// For the eye: RECORDER_FILM=DIR writes a recording's menu as it comes, goes and is turned round, and the page of a new recording from below: 60 a second, red, green, blue, 360 by 800; DARK=1 in the dark.
    #[test]
    fn films_of_the_menu_and_of_a_page_from_below() {
        let Ok(dir) = std::env::var("RECORDER_FILM") else { return };
        let mut h = Hand::new(|_| {});
        let dark = std::env::var_os("DARK").is_some();
        fp::look::exchange(dark);
        h.frames(2);
        let y = h.row(1);
        h.tap(180., y);
        h.waits();
        let mut takes = |h: &mut Hand, name: &str, act: &mut dyn FnMut(&mut Hand)| {
            h.film = Some(Vec::new());
            act(h);
            std::fs::write(format!("{dir}/rec-{name}-{}.raw", if dark { "dark" } else { "light" }), h.film.take().unwrap()).unwrap();
            h.waits();
        };
        let press = |h: &mut Hand, x: f32, y: f32| { h.finger(device::TOUCH_DOWN, x, y); h.finger(device::TOUCH_UP, x, y); };
        takes(&mut h, "comes", &mut |h| { press(h, Hand::MORE.0, Hand::MORE.1); h.frames(40); });
        takes(&mut h, "goes", &mut |h| { press(h, 40., 700.); h.frames(40); });
        takes(&mut h, "turned", &mut |h| { press(h, Hand::MORE.0, Hand::MORE.1); h.frames(5); press(h, 40., 700.); h.frames(34); });
        h.tap(34., 66.);
        // (as if there were a microphone)
        h.app.simulated = Some(None);
        takes(&mut h, "below", &mut |h| { press(h, 180., 756.); h.frames(50); });
        fp::look::exchange(false);
    }

    /// Every key of every page and box in the phone's look does what it says.
    #[test]
    fn in_the_phone_s_look_every_key_does_what_it_says() {
        let mut h = Hand::new(|_| {});
        h.frames(2);
        // the search: the keyboard comes, the list narrows, the cross clears it
        h.tap(120., h.app.search_top() + 28.);
        assert!(h.app.typing && h.app.keyboard.up() > 0.99);
        "ing 1".chars().for_each(|c| h.app.type_key(Key::Typed(c)));
        h.frames(3);
        assert_eq!(h.app.shown().len(), 1);
        h.tap(fp::kit::RIGHT - 28., h.app.search_top() + 28.);
        assert!(h.app.search.is_empty() && h.app.typing);
        h.app.set_typing(false);
        h.frames(60);
        // a recording: its page, and back
        h.tap(100., h.row(0));
        assert_eq!(h.app.page, Page::Detail);
        h.whole();
        h.tap(34., 66.);
        assert_eq!(h.app.page, Page::Library);
        h.tap(100., h.row(0));
        // the menu goes when one touches beside it
        h.tap(Hand::MORE.0, Hand::MORE.1);
        h.tap(60., 500.);
        assert_eq!((h.app.sheet, h.app.page), (Sheet::None, Page::Detail));
        // a new name, typed in the box over the keyboard
        h.item(0);
        assert!(h.app.sheet == Sheet::Rename && h.app.keyboard.up() > 0.99);
        // (28 December) a name has a caret of its own: a held space bar leads it, and what is typed stands there
        let was = h.app.name.clone();
        let (x, y) = (180., violet::keyboard::TOP as f32 / fp::SCALE + 211.);
        h.finger(device::TOUCH_DOWN, x, y);
        for _ in 0..42 { h.frames(1); std::thread::sleep(Duration::from_millis(16)); }
        h.finger(device::TOUCH_MOVE, x - 24., y);
        h.frames(4);
        h.finger(device::TOUCH_UP, x - 24., y);
        h.frames(40);
        let at = h.app.field.at(&h.app.name);
        assert!(at < was.len() && h.app.name == was, "{at} in {was}");
        h.app.type_key(Key::Typed('x'));
        assert_eq!(h.app.name.find('x'), Some(at));
        h.app.name = was;
        h.app.field.at_end();
        h.frames(2);
        h.app.type_key(Key::Typed('!'));
        h.app.type_key(Key::Go);
        h.frames(80);
        assert!(h.app.book.clips[h.app.index].title.ends_with('!') && h.app.sheet == Sheet::None && !h.app.keyboard.in_view());
        h.whole();
        // speed and sound: the slider goes with the finger, the switches turn, Reset puts it back, Done closes
        h.item(2);
        let top = h.app.s_sheet_top(Sheet::Options);
        assert_eq!(h.app.drag_at(&h.k, 200., top + 100.), Drag::Speed);
        h.finger(device::TOUCH_DOWN, 140., top + 100.);
        (1..=12).for_each(|i| h.finger(device::TOUCH_MOVE, 140. + 14. * i as f32, top + 100.));
        h.finger(device::TOUCH_UP, 308., top + 100.);
        h.frames(80);
        assert!(h.app.book.clips[h.app.index].speed > 1.2, "{}", h.app.book.clips[h.app.index].speed);
        h.tap(200., top + 170.);
        assert!(h.app.book.clips[h.app.index].skip && h.app.switches[0].value == 1.0);
        h.tap(80., top + 350.);
        let r = &h.app.book.clips[h.app.index];
        assert!(r.speed == 1.0 && !r.skip && h.app.sheet == Sheet::Options);
        h.tap(260., top + 350.);
        assert_eq!(h.app.sheet, Sheet::None);
        // it is cut: the handles, what is asked, and all three answers
        h.item(1);
        let cut = h.app.trim.expect("it is being cut");
        let strip = h.app.stage().overview.unwrap();
        h.finger(device::TOUCH_DOWN, studio::STRIP[0], strip + 24.);
        (1..=8).for_each(|i| h.finger(device::TOUCH_MOVE, studio::STRIP[0] + 8. * i as f32, strip + 24.));
        h.finger(device::TOUCH_UP, studio::STRIP[0] + 64., strip + 24.);
        assert!(h.app.trim.unwrap().0 > cut.0);
        h.tap(260., 756.);
        assert!(h.app.ask.as_ref().is_some_and(|a| a.0 == Sheet::Trim));
        h.whole();
        h.waits();
        h.tap(100., 756.);
        assert!(h.app.ask.is_none() && h.app.trim.is_some(), "Cancel asks nothing more");
        h.whole();
        h.tap(100., 756.);
        assert!(h.app.trim.is_none(), "and Cancel beside Trim leaves it as it was");
        // thrown away: its page goes, then its row into the edge, which keeps it
        let (all, i) = (h.app.list(false).len(), h.app.index);
        h.item(4);
        h.frames(160);
        assert!(h.app.page == Page::Library && h.app.book.clips[i].deleted && h.app.list(false).len() == all - 1 && h.app.swipe.due().is_some());
        h.whole();
        // what was deleted: one is put back; all of it goes for good only when that is said twice
        let y = h.app.window().0 + h.app.layout(&h.k).1.unwrap() + 30.;
        h.tap(100., y);
        assert_eq!(h.app.page, Page::Deleted);
        h.tap(180., 756.);
        assert!(h.app.ask.as_ref().is_some_and(|a| a.0 == Sheet::Erase));
        h.waits();
        h.tap(100., 756.);
        assert!(h.app.ask.is_none() && h.app.deleted_count() == 1);
        h.tap(300., h.row(0));
        assert!(!h.app.book.clips[i].deleted && h.app.deleted_count() == 0);
        assert_eq!(h.app.hit(&h.k, 180., 756.), None, "nothing to delete, no key");
        h.tap(34., 66.);
        h.whole();
    }

    /// (28 December, the owner: "why is the recorder audio track line in this orange tone and not black?") While it records, while one is heard and while it is cut: everything is black, white or grey, light as dark, and the
    /// line that says where one is stands in ink.
    #[test]
    fn nothing_on_a_recording_is_in_colour() {
        for appearance in ["light", "dark"] {
            for page in ["records", "heard", "cut"] {
                let mut h = Hand::new(|_| {});
                wear(settings_from(&[("form", "studio"), ("theme", "studio"), ("appearance", appearance)]));
                h.frames(3);
                if page == "records" {
                    (h.app.page, h.turns.shown) = (Page::Live, Page::Live);
                    h.app.levels = h.app.book.clips[1].levels(&h.app.book.clips[1].read().unwrap());
                    h.app.readout.reset(12.4);
                } else {
                    h.tap(100., h.row(1));
                    h.app.position = 9 * RATE;
                    if page == "cut" {
                        h.item(1);
                        let n = h.app.pcm.len();
                        (h.app.trim, h.app.position) = (Some((n / 5, n * 4 / 5)), n / 5);
                    }
                }
                h.frames(4);
                let coloured = h.cv.px.iter().filter(|p| { let c = [**p >> 16 & 255, **p >> 8 & 255, **p & 255]; c.iter().max().unwrap() - c.iter().min().unwrap() > 16 }).count();
                assert_eq!(coloured, 0, "{appearance}, {page}");
                // (the line stands in the middle, from the top of the wave: ink from there on)
                let ink = if appearance == "dark" { 200..256 } else { 0..60 };
                let line = (0..h.cv.h).filter(|y| ink.contains(&(h.cv.px[y * h.cv.w + h.cv.w / 2] & 255))).count();
                assert!(line > 200, "{appearance}, {page}: {line}");
            }
        }
        wear(settings_from(&[]));
    }

    /// `SHOTS=DIR cargo test -p recorder pictures`: every page and every box there is, with DARK=1 in the dark.
    #[test]
    fn pictures() {
        use fp::kit::shots;
        if !shots::wanted() {
            return;
        }
        let shoot = |name: &str, change: &dyn Fn(&mut Hand)| {
            let mut h = Hand::new(|book| {
                for i in 0..7 {
                    let mut c = Clip::new(10 + i as u64, (5 + 40 * i) * RATE, 1_796_000_000 - (i as i64 + 6) * 86400);
                    c.seed = Some(i as u32 + 11);
                    c.title = ["Rain on the roof", "Interview with Aleksandra Wisniewska-Kowalczyk", "Ideas", "Band practice", "The long walk home", "Kitchen", "Train"][i].into();
                    book.clips.push(c);
                }
            });
            shots::wear(&[]);
            h.frames(3);
            change(&mut h);
            h.frames(2);
            shots::keep(&format!("recorder-{name}"), &h.cv);
        };
        let open = |h: &mut Hand| h.tap(100., h.row(1));
        shoot("1-list", &|_| {});
        shoot("2-end", &|h| { for c in 3..6 { h.app.book.clips[c].deleted = true } h.app.scroll.set(h.app.most_scroll(&h.k)) });
        shoot("3-search", &|h| { h.tap(120., h.app.search_top() + 28.); "ra".chars().for_each(|c| h.app.type_key(Key::Typed(c))) });
        shoot("4-none", &|h| h.app.book.clips.clear());
        shoot("5-recording", &|h| { h.app.page = Page::Live; h.turns.shown = Page::Live; h.app.levels = h.app.book.clips[1].levels(&h.app.book.clips[1].read().unwrap()); h.app.readout.reset(12.4); });
        shoot("6-one", &|h| { open(h); h.app.position = 9 * RATE });
        shoot("7-menu", &|h| { open(h); h.tap(Hand::MORE.0, Hand::MORE.1); let (x, y, _, _) = h.app.menu_frame(&h.k); h.finger(device::TOUCH_DOWN, x + 40., y + 90.) });
        shoot("8-name", &|h| { open(h); h.item(0) });
        shoot("9-trim", &|h| { open(h); h.item(1); let n = h.app.pcm.len(); h.app.trim = Some((n / 5, n * 4 / 5)); h.app.position = n / 5 });
        shoot("a-trim-asks", &|h| { open(h); h.item(1); h.tap(260., 756.) });
        shoot("b-speed", &|h| { open(h); h.app.book.clips[1].skip = true; h.item(2) });
        shoot("c-deleted", &|h| { for c in 1..4 { h.app.book.clips[c].deleted = true } h.app.page = Page::Deleted; h.frames(80) });
        shoot("d-delete-all", &|h| { for c in 1..4 { h.app.book.clips[c].deleted = true } h.app.page = Page::Deleted; h.frames(80); h.tap(Hand::PLAY.0, Hand::PLAY.1) });
        let pushed = |h: &mut Hand, to: f32| {
            let y = h.row(2);
            h.finger(device::TOUCH_DOWN, 320., y);
            (1..=12).for_each(|i| h.finger(device::TOUCH_MOVE, 320. - (320. - to) * i as f32 / 12., y));
        };
        shoot("f-pushed", &|h| { pushed(h, 176.); h.frames(12) });
        shoot("g-under-the-edge", &|h| { pushed(h, 176.); h.finger(device::TOUCH_UP, 176., h.row(2)); h.frames(50) });
        shoot("e-nothing-deleted", &|h| { h.app.page = Page::Deleted; h.frames(80) });
    }

    /// perf-5: between reports that come every 50 ms the waveform's clock runs at the frames'
    /// own pace, so a bar moves exactly 2 device px every frame, also when the reports come
    /// early or late (by 2 ms either way, by a whole 10 ms when the microphone's driver hands
    /// its samples over in periods of 20 ms, or at random by up to 5 ms); it never goes back
    /// and never shows what was not heard yet.
    #[test]
    fn the_wave_moves_two_device_pixels_a_frame_on_its_clock() {
        let p = violet::frame::PERIOD.as_secs_f64();
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s.max(0.0));
        let bar = |t: f64| fp::px(fp::snap(180. + (40. / 20. - t as f32) * PIXELS_A_SECOND));
        let mut seed = 0x5851_f42d_4c95_7f2du64;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 11) as f64 / 1000.0 - 0.005
        };
        for pattern in 0..4 {
            let mut r = Readout::default();
            r.reset(0.0);
            let (mut reports, mut last, mut frames) = (0u32, -1.0f64, 0);
            let mut x_was = None;
            for f in 0..300u32 {
                let now = 0.01 + f as f64 * p;
                // the microphone's buffers: every 50 ms, early or late
                loop {
                    let due = (reports + 1) as f64 * 0.05;
                    let wobble = match pattern {
                        0 => 0.0,
                        1 => if reports % 2 == 0 { 0.002 } else { -0.002 },
                        // (a buffer of 50 ms completes with the driver's next period of 20)
                        2 => (due * 1000.0 / 20.0).ceil() * 0.02 - due,
                        _ => random(),
                    };
                    if due + wobble > now {
                        break;
                    }
                    reports += 1;
                    r.report(due, at(due + wobble), 1.0, wave_lag(0.05));
                }
                let t = r.frame(at(now));
                assert!(t >= last, "it never goes back: {t} after {last}");
                assert!(t <= r.heard() + 1e-9, "never what was not heard yet");
                last = t;
                let x = bar(t);
                if let Some(was) = x_was.filter(|_| f > 20) {
                    frames += 1;
                    assert_eq!(was - x, 2, "pattern {pattern}, frame {f}");
                }
                x_was = Some(x);
            }
            assert!(frames > 250);
        }
    }

    /// perf-5: while it records, a frame draws and shows only the stage (the wave and the time)
    /// at the screen's width, the same as drawn whole; the loop asks for every frame.
    #[test]
    fn while_it_records_a_frame_is_only_the_stage() {
        let (mut app, k, fonts) = (app(), Kit::load(), Fonts::load());
        let (mut cv, mut page, mut held) = (Canvas::new(violet::W, violet::H), Canvas::new(violet::W, violet::H), Held::default());
        app.simulated = Some(None);
        app.rec();
        app.tick(Instant::now());
        assert_eq!(app.frame(&mut cv, &mut page, &k, &fonts, &mut held), Some(cv.bounds()));
        assert!(app.rest().is_some_and(|w| w <= violet::frame::PERIOD), "every frame while it records");
        // a column heard, a frame later
        app.stand_in.as_mut().unwrap().next = Instant::now() - Duration::from_millis(120);
        std::thread::sleep(Duration::from_millis(20));
        app.tick(violet::frame::time());
        let shown = app.frame(&mut cv, &mut page, &k, &fonts, &mut held).expect("a frame");
        let st = app.stage();
        assert_eq!(shown, Rect::new(0, fp::px(st.wave) - 2, violet::W as i32, fp::px(st.clock + fp::t().readout_lg.line) + 4));
        assert!(shown.height() >= 64 && shown.height() < 900);
        as_whole(&app, &cv, &k, &fonts);
    }

    /// perf-8: a search that found nothing shows the bar that hands it to the agent; its film
    /// steps 12 times a second, and the Recorder waits for the step (not for every frame of the
    /// panel), then draws and shows only the film's rows.
    #[test]
    fn an_empty_search_asks_for_a_frame_only_when_its_film_steps() {
        let (mut app, k, fonts) = (app(), Kit::load(), Fonts::load());
        let (mut cv, mut page, mut held) = (Canvas::new(violet::W, violet::H), Canvas::new(violet::W, violet::H), Held::default());
        app.search = "tape".into();
        app.tick(Instant::now());
        assert!(app.offer.playing());
        app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
        // the wait is the film's next step (at most a twelfth of a second), not the next frame
        let (wait, film) = (app.rest().expect("a wait"), app.offer.next_change().unwrap());
        assert!(wait <= Duration::from_micros(83_600) && wait.abs_diff(film) < Duration::from_millis(2), "{wait:?} {film:?}");
        app.offer.track(None);
        assert_eq!(app.rest(), None, "nothing else asks for frames");
        app.tick(Instant::now());
        app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
        let wait = app.offer.next_change().unwrap();
        std::thread::sleep(wait);
        assert!(app.tick(Instant::now()), "the film stepped");
        let shown = app.frame(&mut cv, &mut page, &k, &fonts, &mut held).expect("a frame");
        let (top, _) = app.window();
        let film = fp::parts::offer_film(layout::MARGIN, top);
        assert_eq!(shown, Rect::new(0, film.y0, violet::W as i32, film.y1));
        assert_eq!(shown.height(), 64);
        as_whole(&app, &cv, &k, &fonts);
    }

    /// perf-6: a menu that scales draws and shows only its rows; a sheet that rises is the page
    /// under it with the scrim laid in one pass; both are the frame drawn whole.
    #[test]
    fn a_menu_draws_only_its_rows_and_a_rising_sheet_is_the_page_under_a_scrim() {
        let (mut app, k, fonts) = (app(), Kit::load(), Fonts::load());
        let (mut cv, mut page, mut held) = (Canvas::new(violet::W, violet::H), Canvas::new(violet::W, violet::H), Held::default());
        app.open(0);
        let t0 = Instant::now();
        app.tick(t0);
        app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
        app.sheet = Sheet::More;
        app.tick(t0 + Duration::from_millis(17));
        let first = app.frame(&mut cv, &mut page, &k, &fonts, &mut held).unwrap();
        app.tick(t0 + Duration::from_millis(34));
        let shown = app.frame(&mut cv, &mut page, &k, &fonts, &mut held).expect("a frame");
        assert!(first.height() == violet::H as i32 && shown.height() < 480, "{shown:?}");
        assert_eq!((shown.x0, shown.x1), (0, violet::W as i32));
        as_whole(&app, &cv, &k, &fonts);
        // the menu gone, the sheet of options rising
        app.sheet = Sheet::None;
        app.tick(t0 + Duration::from_secs(1));
        app.tick(t0 + Duration::from_secs(3));
        assert!(app.pop.frame(t0 + Duration::from_secs(3)).is_none());
        app.sheet = Sheet::Options;
        let t1 = t0 + Duration::from_secs(4);
        app.tick(t1);
        app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
        for n in 1..4 {
            app.tick(t1 + Duration::from_millis(17 * n));
            assert!(app.rise.moving());
            assert_eq!(app.frame(&mut cv, &mut page, &k, &fonts, &mut held), Some(cv.bounds()));
            assert!(held.under.is_some(), "the page under it is kept");
            as_whole(&app, &cv, &k, &fonts);
        }
    }

    #[test]
    fn the_stand_in_for_a_microphone_is_asked_for_by_name() {
        assert_eq!(stand_in_asked(None), None);
        assert_eq!(stand_in_asked(Some("simulated")), Some(None));
        assert_eq!(stand_in_asked(Some("simulated:4.2")), Some(Some(4.2)));
        assert_eq!(stand_in_asked(Some("simulated:x")), None);
        assert_eq!(stand_in_asked(Some("off")), None);
    }

    /// A recording that is being finished is not recording any more, but the loop still waits
    /// for the microphone's last report, so it is kept (and its page leaves) without a touch.
    #[test]
    fn a_recording_being_finished_is_kept_without_a_touch() {
        let mut app = app();
        // (the real microphone: there is none here, its thread stops at once)
        app.rec();
        assert!(app.capture.is_some());
        app.finish();
        assert!(app.finishing && !app.recording());
        assert!(app.rest().is_some(), "the loop waits for the last report, not for a touch");
        // once it has come, the page goes back to the list
        let t0 = Instant::now();
        while app.capture.is_some() && t0.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(app.rest().unwrap_or(Duration::from_millis(5)).min(Duration::from_millis(50)));
            app.tick(Instant::now());
        }
        assert!(app.capture.is_none() && app.page == Page::Library);
    }

    #[test]
    fn home_s_tile_hears_the_microphone_only_while_it_records() {
        let mut app = app();
        assert_eq!(level_now(&app), 0.);
        app.simulated = Some(Some(1.));
        app.rec();
        // the stand-in gives a column every twentieth of a second until its limit, then holds
        app.stand_in.as_mut().unwrap().next = Instant::now() - Duration::from_secs(5);
        app.tick(Instant::now());
        assert_eq!((app.levels.len(), app.samples), (COLUMNS, RATE));
        app.levels.push(0.6);
        assert_eq!(level_now(&app), 0.6);
        app.paused = true;
        assert_eq!(level_now(&app), 0.);
        // finished, a simulated recording joins the library under its number, like a real one
        app.paused = false;
        app.samples = RATE;
        app.finish();
        assert_eq!((app.page, app.book.clips[0].title.as_str(), app.book.next), (Page::Library, "Recording 3", 4));
        assert_eq!(level_now(&app), 0.);
    }

    #[test]
    fn app_api_exposes_state_bounded_list_and_search_without_covert_recording() {
        let mut app = app();

        let (state_raw, dirty) = app.handle_app_api("state", b"");
        assert!(!dirty && state_raw.len() <= violet::app_api::MAX_PAYLOAD);
        let state: serde_json::Value = serde_json::from_str(&state_raw).unwrap();
        assert_eq!(state["page"], "library");
        assert_eq!(state["recording"], false);
        assert_eq!(state["playing"], false);
        assert_eq!(state["clip_count"], 2);
        assert_eq!(state["deleted_count"], 0);
        assert_eq!(state["shown_count"], 2);
        assert_eq!(state["search"], "");

        let (list_raw, dirty) = app.handle_app_api("list", b"");
        assert!(!dirty && list_raw.len() <= violet::app_api::MAX_PAYLOAD);
        let list: serde_json::Value = serde_json::from_str(&list_raw).unwrap();
        assert_eq!(list["total"], 2);
        assert_eq!(list["truncated"], false);
        assert_eq!(list["clips"].as_array().unwrap().len(), 2);

        // Search filters library cleanly and clears on empty payload.
        let (filtered_raw, dirty) = app.handle_app_api("search", b"Recording 2");
        assert!(dirty);
        let filtered: serde_json::Value = serde_json::from_str(&filtered_raw).unwrap();
        assert_eq!(filtered["search"], "Recording 2");
        assert_eq!(filtered["matches"], 1);
        let (list_filtered_raw, _) = app.handle_app_api("list", b"");
        let list_filtered: serde_json::Value = serde_json::from_str(&list_filtered_raw).unwrap();
        assert_eq!(list_filtered["total"], 1);
        assert_eq!(list_filtered["clips"][0]["title"], "Recording 2");

        let (cleared_raw, dirty) = app.handle_app_api("search", b"");
        assert!(dirty);
        let cleared: serde_json::Value = serde_json::from_str(&cleared_raw).unwrap();
        assert_eq!(cleared["matches"], 2);

        // Oversized, control-char, sheet-active, wrong-page, and non-advertised requests fail closed.
        assert_eq!(app.handle_app_api("search", &[b'a'; 65]), ("busy_or_invalid".into(), false));
        assert_eq!(app.handle_app_api("search", b"bad\nquery"), ("busy_or_invalid".into(), false));
        assert_eq!(app.handle_app_api("record", b""), ("unsupported".into(), false));
        app.sheet = Sheet::More;
        assert_eq!(app.handle_app_api("state", b""), ("busy_or_invalid".into(), false));
        app.sheet = Sheet::None;
        app.page = Page::Deleted;
        assert_eq!(app.handle_app_api("search", b"x"), ("busy_or_invalid".into(), false));
        app.page = Page::Library;

        // Many recordings stay strictly within violet::app_api::MAX_PAYLOAD with truncated=true.
        for i in 10..60u64 {
            app.book.clips.push(Clip::new(i, 15 * RATE, 1_796_000_000 - (i as i64) * 60));
        }
        let (big_raw, _) = app.handle_app_api("list", b"");
        assert!(big_raw.len() <= violet::app_api::MAX_PAYLOAD, "list reply must fit MAX_PAYLOAD: {}", big_raw.len());
        let big: serde_json::Value = serde_json::from_str(&big_raw).unwrap();
        assert_eq!(big["total"], 52);
        assert_eq!(big["truncated"], true);
        assert!(!big["clips"].as_array().unwrap().is_empty());
    }
}

#[cfg(test)]
mod bench;
