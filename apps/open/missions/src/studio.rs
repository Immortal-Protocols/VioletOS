//! Missions in Studio (faceplate os/apps/missions.js, `missionsLook: studio`; the owner-missions,
//! owner-missions-board, owner-missions-built and owner-mission-page pictures): what is open to
//! build in Violet, who has built the most, and what is built already.
//!
//! Every page is made of the parts all applications have (violet::faceplate::kit): its name, one big thin figure and what
//! it counts, then rows. The three places are one grey capsule at the foot with a white one in it
//! that slides to the chosen place on a spring (a tap, or the finger carries
//! it along). What scrolls goes softly out of sight at both ends. A page over the places comes from the right (the one
//! movement, as Settings' pages) and goes back with the round key at its head or a finger from anywhere on it; Build with
//! Violet takes the mission on and hands it to the agent. (Until 27 December each had a key with words of its own for that at
//! its foot, "Not now", "Back to Missions": no other page of the phone goes back that way.)
//!
//! (9 Dec, the owner: "how it looks when you tap on a person in the leaderboard ... I want that
//! screen we designed in the OS there"; faceplate missions.js `personPage`, owner-missions-person
//! and owner-missions-person-you) A person on the leaderboard opens their page the same way: their
//! picture 96 across, their name, their place, their points as the figure, and what they shipped
//! (the leaderboard's own record of each, `made`), each a row with the black tick; on your own page
//! Change your GitHub name at the foot (who.rs).
//!
//! Drawn once per change: a frame is drawn only while something moves (a scroll, the thumb, a
//! page on its way, the agent's ring in a key, in its own box only).
//!
//! What it shows is the live Missions app's (main.rs): the GitHub issues, the contributors'
//! leaderboard and the missions taken on; Build with Violet hands the mission's brief to the
//! agent as the Mission Board does (model::compose_agent_prompt, which for an Apps mission
//! asks for the build and install flow).
use crate::data::{self, Mission, BUILT, FIRST, KINDS};
use crate::faceplate::Action;
use crate::{pic, MissionsApp};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use violet::{
    device::{self, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{
        self as fp, kit,
        ring::{self, Mode},
        scroll::{self, Scroller},
        spring::Motion,
        studio::{self, INK, PRESSED, TILE},
        tokens::{gesture, spring},
        touch::Pressed,
        Style, Typography, SCALE,
    },
    shop::{
        pages::{Pages, Swipe},
        parts::{self as p, body, Look, Says, SOFT_TILE},
    },
    Canvas, Color, Rect, Screen,
};

const NAMES: [&str; 3] = ["Missions", "Leaderboard", "Built"];
/// What stands at the foot, 12 from the glass on every side: the places (56 high), or a page's one key (63).
const SIDE: f32 = studio::FOOT_SIDE;
const FOOT: f32 = 800.0 - studio::FOOT_BOTTOM - studio::PLACES_H;
const KEY_H: f32 = studio::KEY_H;
const KEY_TOP: f32 = 800.0 - studio::FOOT_BOTTOM - KEY_H;
/// How far over its foot what scrolls fades (`--studio-foot-mask`, faceplate e5e53c9).
const FADE: f32 = fp::studio::FOOT_EDGE;
/// The name, the figure and what it counts, then the rows: as on every page with a figure (kit.rs).
const ROWS_TOP: f32 = studio::FIGURE_END;
/// The scroll's padding at its foot.
const PAD_FOOT: f32 = 40.0;
/// What ends a row: a picture of 34, whose lines end where words end (its field has 5 round them), and a round one of 44.
const PIC: f32 = 34.0;
const PIC_X: f32 = kit::LINE_END + 5.0 - PIC;
const ROUND: f32 = 44.0;
const ROUND_X: f32 = kit::RIGHT - studio::END - ROUND;
/// A person's page: their picture as high as the head begins, their name 12 under it, their place on the board right under that; the figure `APART` further.
const PERSON_PIC: f32 = 96.0;
const PERSON_PIC_TOP: f32 = studio::HEAD_TOP;
const PERSON_NAME_TOP: f32 = PERSON_PIC_TOP + PERSON_PIC + 12.0;
const PERSON_LINE_TOP: f32 = PERSON_NAME_TOP + 22.0;
const PERSON_DROP: f32 = PERSON_LINE_TOP + 20.0 + studio::APART - studio::BELOW;
/// Where a place on the board has its name: beside the figure of the place, which may have two digits.
const NAMES_AT: f32 = studio::COLUMN + 60.0;

/// The thin figures of a row: a place (34) and points (24), at the row's tracking.
fn thin(size: f32, line: f32) -> Style {
    Style { size, line, weight: 300, tracking_em: -0.112 / size, ..body() }
}

/// The room of a row's words that begin at `left`, before a picture whose left is at `right`.
fn room(left: f32, right: f32) -> f32 {
    right - studio::BESIDE - left
}
/// The lines of a paragraph in a box, 24 in at both sides.
fn told(f: &Typography, text: &str) -> Vec<String> {
    p::pretty(f, text, kit::LINE_END - studio::COLUMN)
}

/// What a touch can press (a mission by its issue's number).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Mission(u64),
    SeeAll(usize),
    Join,
    Take(u64),
    Back,
    /// (9 Dec) A person on the leaderboard (their place in it): their page.
    Person(usize),
    /// On your own page: Change your GitHub name.
    ChangeName,
    /// (9 Dec) The leaderboard could not be fetched: fetch it again.
    RefreshBoard,
    RefreshMissions,
}

enum Body {
    Refresh,
    /// A mission: its name, its points and size, its picture.
    Mission(u64),
    /// A person on the board (their place in the leaderboard), you or not.
    Person(usize, bool),
    /// You, with a GitHub name the board does not know yet.
    Off(String),
    /// You, before your GitHub name is known: the field (its words wrapped).
    Join(Vec<String>),
    /// What is built: its name (one line) and kind.
    Done(String, &'static str),
    /// (9 Dec) What a person shipped, on their page: its name (one line), "Completed", both in ink.
    Made(String),
    /// A mission taken on, in progress: the agent's ring.
    Going(u64),
    /// A mission's box: its label in its colour, its words, and the mission's picture.
    Text(&'static str, Color, Vec<String>, Option<&'static str>),
}

struct Row {
    top: f32,
    h: f32,
    body: Body,
    hit: Option<Hit>,
    fill: Color,
}

struct Group {
    /// The line its name stands in.
    top: f32,
    text: &'static str,
    see_all: Option<usize>,
}

struct Key {
    y: f32,
    says: Says,
    look: Look,
    hit: Hit,
}

/// One page laid out, in points from the top of what scrolls.
struct Page {
    /// (9 Dec) A person's page: whose picture stands over the name, and their place under it.
    person: Option<(String, String)>,
    name: String,
    figure: (String, &'static str),
    /// What the figure counts, in lines no wider than the page (344).
    say: Vec<String>,
    groups: Vec<Group>,
    rows: Vec<Row>,
    height: f32,
    /// How much of the screen scrolls (down to the foot or the keys).
    view: f32,
    keys: Vec<Key>,
    /// A group's name was the last thing laid out: the next row begins right under it.
    fresh: bool,
    /// It lies over the places: a round key at its head leads back to them.
    back: bool,
    /// There is nothing on it yet: that, in one line.
    none: Option<String>,
}

impl Page {
    fn new(f: &Typography, name: String, figure: (String, &'static str), say: String, view: f32) -> Self {
        let say = p::balanced(f, &say, kit::LINE_END - studio::COLUMN);
        let height = ROWS_TOP + 20.0 * (say.len().max(1) - 1) as f32;
        Page { person: None, name, figure, say, groups: Vec::new(), rows: Vec::new(), height, view, keys: Vec::new(), fresh: true, back: view != FOOT, none: None }
    }
    /// A person's page: `who`'s picture over the name and `place` under it, and all else lower.
    fn of_person(f: &Typography, who: &str, place: String, name: String, figure: (String, &'static str), say: String, view: f32) -> Self {
        let mut p = Page::new(f, name, figure, say, view);
        p.person = Some((who.to_string(), place));
        p.height += PERSON_DROP;
        p
    }
    /// How much lower than on a first page the figure and all under it stand.
    fn drop(&self) -> f32 {
        if self.person.is_some() { PERSON_DROP } else { 0.0 }
    }
    /// A group's name (and See all) after the last row; the rows that follow begin under it.
    fn group(&mut self, text: &'static str, see_all: Option<usize>) -> f32 {
        let top = if self.rows.is_empty() && self.groups.is_empty() { self.height } else { self.height + studio::APART };
        self.groups.push(Group { top, text, see_all });
        self.height = top + kit::UNDER_NAME;
        self.fresh = true;
        self.height
    }
    fn row(&mut self, h: f32, body: Body, hit: Option<Hit>, fill: Color) {
        let top = if self.fresh { self.height } else { self.height + studio::gap() };
        self.fresh = false;
        self.rows.push(Row { top, h, body, hit, fill });
        self.height = top + h;
    }
    fn end(mut self) -> Self {
        self.height += PAD_FOOT;
        self
    }
    fn max(&self) -> f32 {
        (self.height - self.view).max(0.0)
    }
    /// Where what scrolls goes softly out of sight: under the time, or under the round key that leads back; and over what stands at the foot.
    fn edges(&self, off: f32) -> fp::edges::Page {
        let page = fp::edges::Page::new().head(if self.back { studio::HEAD_END } else { fp::edges::TIME }, off);
        if self.view < 800.0 { page.foot(self.view, self.max() - off) } else { page }
    }
}

/// What is in front: the places, or a page over them.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Scr {
    Main,
    Mission(u64),
    Kind(usize),
    /// (9 Dec) A person's page (their place on the leaderboard).
    Person(usize),
    /// Your GitHub name, to be typed.
    Name,
}

struct Over {
    scr: Scr,
    scroll: Scroller,
}

/// A finger that came down on something.
#[derive(Default)]
struct Down {
    at: (f32, f32),
    /// It came down in what scrolls (else on a key, or the places), and what of it that pressed.
    in_list: bool,
    key: Option<Hit>,
    /// It carries the places' white tile.
    on_places: bool,
    moved: bool,
}

pub struct App {
    place: usize,
    /// Where the white tile stands, in places (a fraction while it slides).
    thumb: Motion,
    lists: [Scroller; 3],
    stack: Vec<Over>,
    pressed: Option<Hit>,
    /// (9 Dec, item 38) the key let go, fading back from its pressed tone (interactions.press)
    fading: fp::parts::Fading<Hit>,
    down: Option<Down>,
    github: String,
    /// The live missions, the leaderboard (name, points), the missions taken on, and what the
    /// fetches say while there is nothing to show (main.rs's AppState).
    missions: Vec<Mission>,
    people: Vec<(String, u32)>,
    /// What each of them shipped (the leaderboard's `made`), in the order of `people`.
    made: Vec<Vec<String>>,
    started: BTreeSet<u64>,
    loading: bool,
    refresh_label: &'static str,
    refresh_failed: bool,
    board_loading: bool,
    board_error: Option<String>,
    faces: pic::Faces,
    who: crate::who::Who,
    began: Instant,
}

fn reduced() -> bool {
    fp::look().settings.is("reduce", "on")
}

/// A setting of Missions' own (not one of Appearance's).
fn own(key: &str) -> Option<String> {
    let v = violet::sys(&format!("get fp.{key}"));
    let v = v.trim();
    (!v.is_empty() && !v.starts_with("error")).then(|| v.to_string())
}

impl App {
    pub fn new(state: &crate::faceplate::AppState) -> Self {
        let mut app = App {
            place: 0,
            thumb: Motion::at(0.0),
            lists: [Scroller::new(FOOT, 0.0), Scroller::new(FOOT, 0.0), Scroller::new(FOOT, 0.0)],
            stack: Vec::new(),
            pressed: None,
            fading: Default::default(),
            down: None,
            github: String::new(),
            missions: Vec::new(),
            people: Vec::new(),
            made: Vec::new(),
            started: BTreeSet::new(),
            loading: false,
            refresh_label: state.refresh_label(),
            refresh_failed: false,
            board_loading: false,
            board_error: None,
            faces: pic::Faces::new(std::iter::empty::<&str>()),
            who: crate::who::Who::new(),
            began: Instant::now(),
        };
        app.read();
        app.sync(state);
        app
    }

    /// Your GitHub name (the owner's own until another is given; none before it is known).
    fn read(&mut self) {
        self.github = if own("missionsGithubOn").as_deref() == Some("not yet") {
            String::new()
        } else {
            own("missionsGithub").unwrap_or_else(|| "Leanderlorenzo".into()).trim_start_matches('@').to_string()
        };
    }

    /// What the live app knows now: the missions, the leaderboard, what was taken on. A page of
    /// a mission that is no longer there closes.
    pub fn sync(&mut self, state: &crate::faceplate::AppState) {
        self.missions = state.missions.iter().map(Mission::from_model).collect();
        let people = data::people(&state.contributors);
        if people != self.people {
            self.faces = pic::Faces::new(people.iter().map(|(n, _)| n.as_str()));
            // a person's page open stays on that person, wherever the board now has them (gone
            // from it, their page closes)
            let (old, new) = (&self.people, &people);
            self.stack.retain_mut(|o| match o.scr {
                Scr::Person(i) => match old.get(i).and_then(|(n, _)| new.iter().position(|(m, _)| m == n)) {
                    Some(at) => {
                        o.scr = Scr::Person(at);
                        true
                    }
                    None => false,
                },
                _ => true,
            });
            self.people = people;
        }
        self.made = self.people.iter().map(|(n, _)| state.contributors.iter().find(|c| &c.handle == n).map(|c| c.made.clone()).unwrap_or_default()).collect();
        self.started = state.started.clone();
        self.loading = state.loading;
        self.refresh_label = state.refresh_label();
        self.refresh_failed = state.error.is_some();
        self.board_loading = state.board_loading;
        self.board_error = state.board_error.clone();
        if matches!(self.scr(), Scr::Mission(n) if state.open_mission(n).is_none())
            || matches!(self.pressed, Some(Hit::Mission(n) | Hit::Take(n)) if state.open_mission(n).is_none())
        {
            self.cancel_touch();
        }
        self.stack.retain(|o| match o.scr {
            Scr::Mission(n) => state.open_mission(n).is_some(),
            _ => true,
        });
    }

    fn get(&self, number: u64) -> Option<&Mission> {
        self.missions.iter().find(|m| m.number == number)
    }

    fn is_taken(&self, m: &Mission) -> bool {
        self.started.contains(&m.number)
    }

    /// The missions still open, of a kind.
    fn open_of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Mission> + 'a {
        self.missions.iter().filter(move |m| !m.closed && m.kind == kind)
    }

    fn scr(&self) -> Scr {
        self.stack.last().map_or(Scr::Main, |o| o.scr)
    }

    fn list(&mut self) -> &mut Scroller {
        match self.stack.last_mut() {
            Some(o) => &mut o.scroll,
            None => &mut self.lists[self.place],
        }
    }

    fn list_ref(&self) -> &Scroller {
        match self.stack.last() {
            Some(o) => &o.scroll,
            None => &self.lists[self.place],
        }
    }

    // ------------------------------------------------------------ the pages

    fn page(&self, f: &Typography, scr: Scr) -> Page {
        match scr {
            Scr::Main => match self.place {
                0 => self.missions(f),
                1 => self.board(f),
                _ => self.built(f),
            },
            Scr::Mission(i) => self.mission(f, i),
            Scr::Kind(k) => self.kind(f, k),
            Scr::Person(i) => self.person(f, i),
            Scr::Name => Page { back: true, ..Page::new(f, "Your GitHub name".into(), (String::new(), ""), String::new(), 800.0) },
        }
    }

    /// Your points, and what it takes to pass the one ahead; the open missions by kind (the
    /// first two of each, the featured first: See all has every one).
    fn missions(&self, f: &Typography) -> Page {
        let st = data::standing(&self.people, &self.github);
        let say = if self.github.is_empty() {
            "your points, once the Leaderboard knows your GitHub name".to_string()
        } else if let Some((n, _)) = &st.ahead {
            format!("your points, {} more to pass @{n}", data::pts(st.to_pass))
        } else if self.people.is_empty() {
            "your points".to_string()
        } else {
            "your points: you lead".to_string()
        };
        let mut p = Page::new(f, "Missions".into(), (data::pts(st.mine), "pt"), say, FOOT);
        let refresh = (!self.loading).then_some(Hit::RefreshMissions);
        if self.refresh_failed {
            p.row(KEY_H, Body::Refresh, refresh, TILE);
        }
        for (k, kind) in KINDS.iter().enumerate() {
            let list: Vec<u64> = self.open_of(kind).take(FIRST).map(|m| m.number).collect();
            if list.is_empty() {
                continue;
            }
            p.group(kind, Some(k));
            for n in list {
                p.row(studio::ROW_H, Body::Mission(n), Some(Hit::Mission(n)), TILE);
            }
        }
        if !self.refresh_failed {
            p.row(KEY_H, Body::Refresh, refresh, TILE);
        }
        p.end()
    }

    /// The place first, then the person and their points; you in the chosen tone.
    fn board(&self, f: &Typography) -> Page {
        let people = &self.people;
        let st = data::standing(people, &self.github);
        let h = studio::ROW_H;
        if people.is_empty() {
            // nothing fetched yet (or no network): what the fetch says
            let say = match (&self.board_error, self.board_loading) {
                (_, true) => "the leaderboard is on its way".to_string(),
                (Some(e), false) => e.clone(),
                (None, false) => "no one is on the leaderboard yet".to_string(),
            };
            let failed = self.board_error.is_some() && !self.board_loading;
            let mut p = Page::new(f, "Leaderboard".into(), ("\u{2013}".into(), ""), say, FOOT);
            if failed {
                // (9 Dec, the owner's phone: the words said "tap Retry" and there was nothing to
                // tap) the key the words ask for, under them, a white one as Not now
                p.keys.push(Key { y: p.height, says: Says::word("Try again"), look: Look::LIGHT, hit: Hit::RefreshBoard });
            }
            return p.end();
        }
        if self.github.is_empty() {
            // (8 Dec) without your GitHub name: the leader at the top, and the fourth row a field
            let say = format!("@{} leads · {} people have built Violet", people[0].0, people.len());
            let mut p = Page::new(f, "Leaderboard".into(), (data::pts(people[0].1), "pt"), say, FOOT);
            for i in 0..people.len().min(3) {
                p.row(h, Body::Person(i, false), Some(Hit::Person(i)), TILE);
            }
            let lines = p::pretty(f, "To see your place. It stays on this phone.", room(NAMES_AT, PIC_X));
            p.row(40.0 + 20.0 * (lines.len() + 1) as f32, Body::Join(lines), Some(Hit::Join), TILE);
            for i in 3..people.len() {
                p.row(h, Body::Person(i, false), Some(Hit::Person(i)), TILE);
            }
            return p.end();
        }
        let (figure, say) = match &st.ahead {
            Some((n, _)) => (data::pts(st.to_pass), format!("points to pass @{n}")),
            None => ("0".into(), "you lead".into()),
        };
        let mut p = Page::new(f, "Leaderboard".into(), (figure, "pt"), say, FOOT);
        let you = |p: &mut Page, i: usize| p.row(h, Body::Person(i, Some(i) == st.at), Some(Hit::Person(i)), if Some(i) == st.at { studio::CHOSEN } else { TILE });
        match st.at {
            Some(at) if at <= 2 => (0..people.len()).for_each(|i| you(&mut p, i)),
            // (8 Dec, the owner: "1, 2, 3, and then the 4th position is you with your place
            // standing there, and then below it comes place 4")
            _ => {
                (0..people.len().min(3)).for_each(|i| you(&mut p, i));
                match st.at {
                    Some(at) => you(&mut p, at),
                    None => p.row(h, Body::Off(self.github.clone()), None, studio::CHOSEN),
                }
                (3..people.len()).filter(|&i| Some(i) != st.at).for_each(|i| you(&mut p, i));
            }
        }
        p.end()
    }

    /// What is done, each with the black tick (the missions closed on GitHub, then what the
    /// design lists as built); what was taken on, in progress, with the ring.
    fn built(&self, f: &Typography) -> Page {
        let going: Vec<&Mission> = self.missions.iter().filter(|m| !m.closed && self.is_taken(m)).collect();
        let done: Vec<&Mission> = self.missions.iter().filter(|m| m.closed).collect();
        let still: u32 = going.iter().filter_map(|m| m.points).sum();
        let open = self.missions.iter().filter(|m| !m.closed).count();
        let mut p = if going.is_empty() {
            Page::new(f, "Built".into(), ((BUILT.len() + done.len()).to_string(), ""), format!("missions completed, {open} still open"), FOOT)
        } else {
            let n = going.len();
            Page::new(f, "Built".into(), (data::pts(still), "pt"), format!("still to come from {n} {} in progress", if n == 1 { "mission" } else { "missions" }), FOOT)
        };
        if !going.is_empty() {
            p.group("In progress", None);
            for m in &going {
                p.row(studio::ROW_H, Body::Going(m.number), Some(Hit::Mission(m.number)), TILE);
            }
        }
        p.group("Completed", None);
        // (9 Dec) a name too long for its row is cut with …: the row never grows
        let mut row = |name: &str, kind: &'static str| p.row(studio::ROW_H, Body::Done(name.to_string(), kind), None, TILE);
        for m in &done {
            row(&m.name, m.kind);
        }
        for (name, kind) in BUILT {
            row(name, kind);
        }
        p.end()
    }

    /// A mission's page: what it is worth, the problem and the goal, and the two keys.
    fn mission(&self, f: &Typography, number: u64) -> Page {
        let Some(m) = self.get(number) else {
            return Page::new(f, String::new(), (String::new(), ""), String::new(), KEY_TOP).end();
        };
        let worth = m.points.map_or("\u{2013}".to_string(), |p| format!("+{}", data::pts(p)));
        // (9 Dec, faceplate e5e53c9, the owner: "on Built, when you click Build with Violet it
        // should say Open Violet and take you to that chat where you are building it") a mission
        // already taken on opens the agent. Missions knows only that it was taken on: whether it
        // is being built, failed or never reached the Mac is the agent's to say, so no "Building"
        let going = self.is_taken(m);
        let about = format!("{}, {}{}", m.kind, m.size.to_lowercase(), if going { ", taken on" } else { "" });
        let mut page = Page::new(f, m.name.clone(), (worth, "pt"), about, KEY_TOP);
        let boxed = |label, ink, text: &str, icon: Option<&'static str>| {
            let lines = told(f, text);
            // (20 over its name and under its last line, 8 between the two)
            (20.0 + 20.0 + 8.0 + 20.0 * lines.len() as f32 + 20.0, Body::Text(label, ink, lines, icon))
        };
        let (h, b) = boxed("The problem", studio::PROBLEM, &m.today, Some(m.icon));
        page.row(h, b, None, TILE);
        let (h, b) = boxed("Goal", studio::GOAL, &m.builds, None);
        page.row(h, b, None, TILE);
        page.keys.push(Key { y: KEY_TOP, says: Says::violet(if going { "Open Violet" } else { "Build with Violet" }), look: Look::DARK, hit: Hit::Take(number) });
        page.end()
    }

    /// See all: every open mission of a kind, most points first.
    fn kind(&self, f: &Typography, k: usize) -> Page {
        let mut list: Vec<&Mission> = self.open_of(KINDS[k]).collect();
        list.sort_by_key(|m| std::cmp::Reverse(m.points.unwrap_or(0)));
        let total: u32 = list.iter().filter_map(|m| m.points).sum();
        let many = if list.len() == 1 { "1 mission".to_string() } else { format!("{} missions", list.len()) };
        let mut p = Page::new(f, KINDS[k].into(), (data::pts(total), "pt"), format!("open in {many}"), 800.0);
        for m in list {
            p.row(studio::ROW_H, Body::Mission(m.number), Some(Hit::Mission(m.number)), TILE);
        }
        p.end()
    }

    /// (9 Dec, missions.js `personPage`) A person's page: their picture, their name (and "· you"
    /// on yours), their place on the board; their points as the figure and how many missions they
    /// completed; then what they shipped, each a row with the black tick. On your own page Change your GitHub name stands at the foot.
    fn person(&self, f: &Typography, i: usize) -> Page {
        let Some((name, points)) = self.people.get(i) else {
            return Page::new(f, String::new(), (String::new(), ""), String::new(), KEY_TOP).end();
        };
        let me = data::standing(&self.people, &self.github).at == Some(i);
        let done = self.made.get(i).map_or(&[][..], |m| &m[..]);
        let view = if me { KEY_TOP } else { 800.0 };
        let title = if me { format!("@{name}, you") } else { format!("@{name}") };
        let say = format!("{} {} completed", done.len(), if done.len() == 1 { "mission" } else { "missions" });
        let mut p = Page::of_person(f, name, format!("{} on the leaderboard", place(i)), title, (data::pts(*points), "pt"), say, view);
        for what in done {
            p.row(studio::ROW_H, Body::Made(what.clone()), None, TILE);
        }
        if me {
            p.keys.push(Key { y: KEY_TOP, says: Says::word("Change your GitHub name"), look: Look::LIGHT, hit: Hit::ChangeName });
        }
        p.end()
    }

    // ------------------------------------------------------------ drawing

    fn ring_t(&self) -> f64 {
        if reduced() {
            0.0
        } else {
            self.began.elapsed().as_secs_f64()
        }
    }

    /// The screen in front.
    fn draw(&self, cv: &mut Canvas, f: &Typography) {
        // (the key under the finger shows its press at once; let go, it fades back: Fading)
        self.fading.see(self.pressed);
        self.draw_scr(cv, f, self.scr(), self.list_ref().shown(), Some(&self.fading));
    }

    /// The page under the one in front, as it stands (for a page drawn back by the edge).
    fn draw_under(&self, cv: &mut Canvas, f: &Typography) {
        let n = self.stack.len();
        let (scr, off) = if n >= 2 { (self.stack[n - 2].scr, self.stack[n - 2].scroll.shown()) } else { (Scr::Main, self.lists[self.place].shown()) };
        self.draw_scr(cv, f, scr, off, None);
    }

    fn draw_scr(&self, cv: &mut Canvas, f: &Typography, scr: Scr, off: f32, pressed: Option<&fp::parts::Fading<Hit>>) {
        // how key `h` stands under the finger (the page under the one in front has none on it)
        let stands = |h: Hit| pressed.map_or(Pressed::default(), |p| p.of(h));
        let page = self.page(f, scr);
        cv.in_the_dark(fp::look::exchanged());
        let soft = page.edges(off).under(cv);
        studio::page(cv);
        // what scrolls runs on under the foot to the glass; the places and the keys float over it
        let dy = -fp::px(off);
        cv.shifted(dy, |cv| self.content(cv, f, &page, dy as f32 / SCALE, &|h| stands(h).tone));
        if scr == Scr::Name {
            self.who.draw(cv, f);
        }
        soft.lay(cv);
        for k in &page.keys {
            p::key(cv, f, [SIDE, k.y, 360.0 - 2.0 * SIDE], studio::FOOT_CORNER, &k.says, k.look, stands(k.hit), self.ring_t());
        }
        if page.back {
            kit::head_key(cv, kit::KEY_LEFT, "left", stands(Hit::Back));
        } else {
            p::places(cv, f, FOOT, &NAMES, studio::at(self.thumb.value * 360.0) / 360.0);
        }
    }

    /// What scrolls, moved by `o` (whole device pixels, in points), down to the glass (under the foot).
    fn content(&self, cv: &mut Canvas, f: &Typography, p: &Page, o: f32, tone: &dyn Fn(Hit) -> f32) {
        let (name_top, drop) = (if p.person.is_some() { PERSON_NAME_TOP } else { studio::NAME_TOP }, p.drop());
        if let Some((who, place)) = &p.person {
            // (a person's page) their picture, and their place under their name
            self.faces.draw_big(cv, who, (360.0 - PERSON_PIC) / 2.0, PERSON_PIC_TOP + o);
            p::mid(cv, f, body(), place, 180.0, PERSON_LINE_TOP + o, p::SOFT);
        }
        kit::name(cv, f, &p.name, 0.0, name_top + o);
        kit::figure(cv, f, [&p.figure.0, p.figure.1], p.say.first().map_or("", String::as_str), 0.0, studio::BELOW + drop + o);
        for (n, line) in p.say.iter().enumerate().skip(1) {
            p::mid(cv, f, body(), line, 180.0, studio::BELOW + drop + 68.0 + 20.0 * n as f32 + o, p::SOFT);
        }
        for g in &p.groups {
            let y = g.top + o;
            if y > 800.0 || y + kit::UNDER_NAME < 0.0 {
                continue;
            }
            kit::group(cv, f, g.text, 0.0, y);
            if let Some(k) = g.see_all {
                // (under the finger a capsule comes up behind the words, as far beside them as it is high)
                let (t, w) = (tone(Hit::SeeAll(k)), f.width(body(), ALL));
                if t > 0.0 {
                    p::capsule_between(cv, kit::LINE_END - w - 18.0, kit::LINE_END + 18.0, y - 8.0, 36.0, TILE, t);
                }
                kit::ends(cv, f, ALL, 0.0, y, INK);
            }
        }
        for r in &p.rows {
            let y = r.top + o;
            if y <= 800.0 && y + r.h >= 0.0 {
                self.row(cv, f, r, y, r.hit.map_or(0.0, tone));
            }
        }
        if let Some(none) = &p.none {
            kit::empty(cv, f, none, 0.0, ROWS_TOP + drop + o);
        }
    }

    fn row(&self, cv: &mut Canvas, f: &Typography, r: &Row, y: f32, pressed: f32) {
        let h = r.h;
        kit::tile(cv, [studio::EDGE, y, kit::W, h], studio::pressed_fill(r.fill, PRESSED, pressed));
        let left = studio::COLUMN;
        let says = |cv: &mut Canvas, list: &[(&str, Color)], left: f32, right: f32| kit::lines(cv, f, [y, h], left, room(left, right), list);
        let mid = |side: f32| y + ((h - side) / 2.0).round();
        match &r.body {
            Body::Refresh => p::mid(cv, f, body(), self.refresh_label, 180.0, mid(20.0), INK),
            Body::Mission(n) => {
                let Some(m) = self.get(*n) else { return };
                let worth = m.points.map_or(String::new(), |p| format!("+{} pt, ", data::pts(p)));
                let second = format!("{worth}{}{}", if worth.is_empty() { m.size.to_string() } else { m.size.to_lowercase() }, if self.is_taken(m) { ", taken on" } else { "" });
                says(cv, &[(&m.name, INK), (&second, SOFT_TILE)], left, PIC_X);
                pic::icon(cv, m.icon, PIC_X, mid(PIC), PIC, INK);
            }
            Body::Person(i, you) => {
                let (name, points) = &self.people[*i];
                self.place_figure(cv, f, &(i + 1).to_string(), [y, h], INK);
                let who = if *you { format!("@{name}, you") } else { format!("@{name}") };
                let top = y + ((h - 48.0) / 2.0).round();
                fp::parts::one_line(cv, f, body(), &who, NAMES_AT, top, room(NAMES_AT, ROUND_X), INK);
                f.label(cv, thin(24.0, 28.0), &format!("{} pt", data::pts(*points)), NAMES_AT, top + 20.0, INK);
                self.faces.draw(cv, name, ROUND_X, mid(ROUND));
            }
            Body::Off(name) => {
                self.place_figure(cv, f, "\u{2013}", [y, h], INK);
                says(cv, &[(&format!("@{name}"), INK), ("Your first merge puts you here", SOFT_TILE)], NAMES_AT, PIC_X);
                pic::icon(cv, "user", PIC_X, mid(PIC), PIC, INK);
            }
            Body::Join(words) => {
                self.place_figure(cv, f, "\u{2013}", [y, h], p::FAINT);
                let mut list = vec![("Your GitHub name", INK)];
                list.extend(words.iter().map(|w| (w.as_str(), SOFT_TILE)));
                says(cv, &list, NAMES_AT, PIC_X);
                pic::icon(cv, "user", PIC_X, mid(PIC), PIC, INK);
            }
            Body::Made(name) => {
                says(cv, &[(name.as_str(), INK), ("Completed", SOFT_TILE)], left, ROUND_X);
                pic::done(cv, ROUND_X, mid(ROUND));
            }
            Body::Done(name, kind) => {
                says(cv, &[(name.as_str(), INK), (kind, SOFT_TILE)], left, ROUND_X);
                pic::done(cv, ROUND_X, mid(ROUND));
            }
            Body::Going(n) => {
                let Some(m) = self.get(*n) else { return };
                let second = m.points.map_or("Taken on".to_string(), |p| format!("+{} pt, taken on", data::pts(p)));
                says(cv, &[(&m.name, INK), (&second, SOFT_TILE)], left, ROUND_X);
                ring::draw(cv, ROUND_X + ROUND / 2.0, y + h / 2.0, ROUND, Mode::Hand, self.ring_t(), INK);
            }
            Body::Text(label, ink, lines_, icon) => {
                f.label(cv, body(), label, left, y + 20.0, *ink);
                for (n, w) in lines_.iter().enumerate() {
                    f.label(cv, body(), w, left, y + 48.0 + 20.0 * n as f32, INK);
                }
                // (beside its name, over the words)
                if let Some(icon) = icon {
                    pic::icon(cv, icon, PIC_X, y + 13.0, PIC, INK);
                }
            }
        }
    }

    /// A place on the board, large and thin, where the words of a row begin.
    fn place_figure(&self, cv: &mut Canvas, f: &Typography, text: &str, [y, h]: [f32; 2], ink: Color) {
        f.label(cv, thin(34.0, 34.0), text, studio::COLUMN, y + ((h - 34.0) / 2.0).round(), ink);
    }

    /// Where the agent's ring is drawn now, if it is (device pixels): only those are drawn again
    /// while it turns.
    fn ring_box(&self, f: &Typography) -> Option<Rect> {
        if reduced() {
            return None;
        }
        let p = self.page(f, self.scr());
        let mut out: Option<Rect> = None;
        let mut add = |r: Rect| out = Some(out.map_or(r, |o: Rect| o.union(r)));
        for k in p.keys.iter().filter(|k| k.says.ring) {
            add(studio::rect(SIDE, k.y, 360.0 - 2.0 * SIDE, KEY_H));
        }
        let off = self.list_ref().shown();
        for r in p.rows.iter().filter(|r| matches!(r.body, Body::Going(_))) {
            let y = r.top - off;
            if y < p.view && y + r.h > 0.0 {
                add(studio::rect(ROUND_X - 4.0, y + r.h / 2.0 - 26.0, 52.0, 52.0).intersect(studio::rect(0.0, 0.0, 360.0, p.view - FADE)));
            }
        }
        out.filter(|r| !r.is_empty())
    }

    // ------------------------------------------------------------ touch

    fn hit(&self, f: &Typography, x: f32, y: f32) -> Option<(Hit, bool)> {
        let p = self.page(f, self.scr());
        if p.back && kit::head_hit(kit::KEY_LEFT, x, y) {
            return Some((Hit::Back, false));
        }
        for k in &p.keys {
            if (SIDE..360.0 - SIDE).contains(&x) && (k.y..k.y + KEY_H).contains(&y) {
                return Some((k.hit, false));
            }
        }
        if y >= p.view {
            return None;
        }
        let cy = y + self.list_ref().shown();
        for g in &p.groups {
            if let Some(k) = g.see_all {
                if kit::ends_hit(f, ALL, g.top, x, cy) {
                    return Some((Hit::SeeAll(k), true));
                }
            }
        }
        for r in &p.rows {
            if (studio::EDGE..360.0 - studio::EDGE).contains(&x) && (r.top..r.top + r.h).contains(&cy) {
                return r.hit.map(|h| (h, true));
            }
        }
        None
    }

    /// The white tile under a finger at `x` (in places, 0 … 2).
    fn thumb_at(x: f32) -> f32 {
        let cell = (360.0 - 2.0 * SIDE - 8.0) / 3.0;
        (x - SIDE - 4.0 - cell / 2.0).clamp(0.0, 2.0 * cell) / cell
    }

    fn go_place(&mut self, place: usize) {
        if place != self.place {
            fp::feel::haptic("tick");
            self.place = place;
            // (each place opens at its top, as the design draws it anew)
            self.lists[place].set(0.0);
        }
        self.thumb.to(place as f32, self.thumb.velocity);
    }

    /// A touch on the page in front. What it asks for: a page to open or to close.
    fn touch(&mut self, f: &Typography, kind: u16, x: f32, y: f32, t_us: u64) -> Option<Ask> {
        let now = Instant::now();
        match kind {
            TOUCH_DOWN => {
                self.pressed = None;
                if self.scr() == Scr::Main && (FOOT..FOOT + studio::PLACES_H).contains(&y) && (SIDE..360.0 - SIDE).contains(&x) {
                    self.down = Some(Down { at: (x, y), on_places: true, ..Down::default() });
                    return None;
                }
                let hit = self.hit(f, x, y);
                let view = self.page(f, self.scr()).view;
                let in_list = y < view && !matches!(hit, Some((_, false)));
                let caught = in_list && self.list().down(y, t_us, now);
                if !caught {
                    self.pressed = hit.map(|h| h.0);
                }
                self.down = Some(Down { at: (x, y), in_list, key: self.pressed, ..Down::default() });
                None
            }
            TOUCH_MOVE => {
                let d = self.down.as_mut()?;
                let (dx, dy) = (x - d.at.0, y - d.at.1);
                if d.on_places {
                    if d.moved || dx.abs() >= 6.0 {
                        d.moved = true;
                        self.thumb.set(Self::thumb_at(x));
                    }
                    return None;
                }
                let (in_list, key) = (d.in_list, d.key);
                if in_list {
                    if self.list_ref().tracking() || dy.abs() > gesture::SLOP {
                        self.pressed = None;
                        self.list().moved(y, t_us);
                    } else {
                        self.list().sample(y, t_us);
                        // (clearly across it is a swipe, also where no page lies under this one: what
                        // the finger was on is let go of, and pressed again if it comes back)
                        self.pressed = key.filter(|_| !fp::back::across(dx, dy));
                    }
                } else if let Some(h) = self.pressed {
                    // a key let go of when the finger leaves it
                    if self.hit(f, x, y).map(|h| h.0) != Some(h) {
                        self.pressed = None;
                    }
                }
                None
            }
            TOUCH_UP => {
                let d = self.down.take()?;
                let pressed = self.pressed.take();
                if d.on_places {
                    let to = if d.moved { Self::thumb_at(x).round() as usize } else { studio::place_at(x, 3) };
                    self.go_place(to);
                    self.fit(f);
                    return None;
                }
                if d.in_list {
                    self.list().up(t_us, now);
                }
                self.act(pressed?)
            }
            _ => None,
        }
    }

    /// Something on the page in front moves by itself.
    fn moves(&self) -> bool {
        self.thumb.moving() || self.list_ref().moving() || self.fading.moving() || self.scr() == Scr::Name && self.who.moving()
    }
    /// It moves on, to the picture of `now`.
    fn step(&mut self, now: Instant) {
        if self.thumb.moving() {
            self.thumb.advance(now, &spring::MOVE, 0.002);
        }
        if self.list_ref().moving() {
            self.list().step(now);
        }
        if self.scr() == Scr::Name {
            self.who.step(now);
        }
    }
    /// The page one went to is there.
    fn arrived(&mut self) {
        if self.scr() == Scr::Name {
            self.who.arrived();
        }
    }
    /// Your GitHub name is this one from now on.
    fn is_called(&mut self, name: &str) {
        for set in [format!("set fp.missionsGithub {name}"), "set fp.missionsGithubOn yes".into()] {
            violet::sys(&set);
        }
        self.github = name.into();
    }

    /// A finger came down that draws the page back: nothing it touched is pressed.
    fn cancel_touch(&mut self) {
        self.pressed = None;
        self.down = None;
        self.list().cancel(Instant::now());
    }

    fn act(&mut self, hit: Hit) -> Option<Ask> {
        match hit {
            Hit::Mission(n) | Hit::Take(n) if self.get(n).is_none_or(|m| m.closed) => None,
            Hit::Mission(i) => Some(Ask::Open(Scr::Mission(i))),
            Hit::Person(i) => Some(Ask::Open(Scr::Person(i))),
            Hit::SeeAll(k) => Some(Ask::Open(Scr::Kind(k))),
            Hit::Back => Some(Ask::Close),
            // already taken on: back to the agent, which knows how its build stands; nothing asked
            // anew (os/apps/missions.js `take`: `os.agent.write()`)
            Hit::Take(n) if self.get(n).is_some_and(|m| self.is_taken(m)) => {
                fp::feel::haptic("tick");
                Some(Ask::OpenAgent)
            }
            Hit::Take(n) => {
                // taken on: it is in progress on Built, and the agent is asked to build it (the
                // Mission Board's own hand-over: main.rs keeps it as started)
                fp::feel::haptic("success");
                Some(Ask::Agent(n))
            }
            Hit::RefreshBoard => {
                fp::feel::haptic("tick");
                Some(Ask::Refresh(Action::RefreshBoard))
            }
            Hit::RefreshMissions => {
                fp::feel::haptic("tick");
                Some(Ask::Refresh(Action::Refresh))
            }
            Hit::Join | Hit::ChangeName => {
                fp::feel::haptic("tick");
                Some(Ask::Open(Scr::Name))
            }
        }
    }

    fn open(&mut self, f: &Typography, scr: Scr) {
        if scr == Scr::Name {
            self.who.begin(&self.github);
        }
        let p = self.page(f, scr);
        let mut list = Scroller::new(p.view, 0.0);
        list.resize(p.view, p.max());
        self.stack.push(Over { scr, scroll: list });
    }

    /// The lists know how far they scroll (after a place or a setting changed).
    fn fit(&mut self, f: &Typography) {
        let p = self.page(f, self.scr());
        let (view, max) = (p.view, p.max());
        self.list().resize(view, max);
    }
}

/// What a touch asks of the loop.
enum Ask {
    Open(Scr),
    Close,
    /// Build with Violet: the mission's number.
    Agent(u64),
    /// Open Violet: the agent, as it is (a mission already taken on).
    OpenAgent,
    Refresh(Action),
}

/// A place on the board as words (missions.js `place2`): first, second, third, then 4th, 5th …
fn place(i: usize) -> String {
    match i {
        0 => "first".into(),
        1 => "second".into(),
        2 => "third".into(),
        _ => format!("{}th", i + 1),
    }
}

const ALL: &str = "See all";

// ---------------------------------------------------------------- a page from the right

/// All that says how the page under the one in front looks: which it is, how far down, on which place, and as of when.
type Under = (usize, i32, usize, u32);

/// How one page of Missions follows another: from the right, and back there by its key or with a finger from the left edge (violet's shop/pages.rs, the same in every
/// application of Violet's: both are pictures while one is on its way, and the one under it was drawn before, while nothing moved).
struct Turns {
    pages: Pages<Under>,
    /// How often something on the pages became another: a picture of one is as of then.
    asof: u32,
    /// How far down the page that will be there in the end is on its picture.
    off: f32,
    /// The finger that has a page rested in the last picture of it.
    rests: bool,
}

/// A touch, in points.
#[derive(Clone, Copy)]
struct Touched {
    kind: u16,
    x: f32,
    y: f32,
    t_us: u64,
}

impl Turns {
    fn new() -> Turns {
        Turns { pages: Pages::begin(), asof: 0, off: 0.0, rests: false }
    }
    fn sync(&mut self, app: &mut App, f: &Typography, state: &crate::faceplate::AppState) {
        let depth = app.stack.len();
        app.sync(state);
        if app.stack.len() < depth {
            // The refresh already closed the page. Finishing its swipe would pop the next one.
            self.pages.stop();
        }
        app.fit(f);
        self.asof += 1;
    }
    fn what(&self, app: &App) -> Option<Under> {
        let n = app.stack.len().checked_sub(1)?;
        let list = if n > 0 { &app.stack[n - 1].scroll } else { &app.lists[app.place] };
        Some((n, fp::px(list.shown()), app.place, self.asof))
    }
    /// The next picture is another: a page goes by itself, or with a finger that has not come to rest in the last one.
    fn wants(&self) -> bool {
        self.pages.moving() || self.pages.held() && !self.rests
    }
    /// While nothing moves: a part of the page under the one in front. True: there may be more of it.
    fn ahead(&mut self, app: &App, f: &Typography) -> bool {
        self.what(app).is_some_and(|what| self.pages.ahead(what, |c| app.draw_under(c, f)))
    }

    /// Another page opens over what is on the `glass`.
    fn opens(&mut self, app: &mut App, f: &Typography, to: Scr, glass: &Canvas, now: Instant) {
        app.open(f, to);
        self.pages.opens(glass, now, |c| app.draw(c, f));
        self.off = app.list_ref().shown();
    }
    /// The page in front is about to go off the one under it.
    fn takes(&mut self, app: &mut App, f: &Typography, glass: &Canvas, now: Instant) {
        let held = app.pressed.is_some() || app.fading.moving();
        app.cancel_touch();
        app.fading.clear();
        let Some(what) = self.what(app) else { return };
        let app = &*app;
        // (what a finger was on is drawn again, at rest)
        let rest = |c: &mut Canvas| if held { app.draw(c, f) };
        self.pages.takes(Some(glass), rest, what, |c| app.draw_under(c, f), now);
        self.off = app.list_ref().shown();
    }
    /// It goes, and is none any more; `speed`: the finger's.
    fn leaves(&mut self, app: &mut App, f: &Typography, speed: f32, now: Instant) {
        app.stack.pop();
        app.fit(f);
        self.pages.leaves(speed, now);
        self.off = app.list_ref().shown();
    }

    /// True: it was a swipe, or nobody's, and the page has nothing to do with it. (`glass`: what is seen now.)
    fn touched(&mut self, app: &mut App, f: &Typography, glass: &Canvas, Touched { kind, x, y, t_us }: Touched, now: Instant) -> bool {
        match kind {
            TOUCH_DOWN => {
                self.rests = false;
                // (from anywhere on a page that lies on another: nothing on one is pushed sideways)
                self.pages.down(x, y, t_us, !app.stack.is_empty())
            }
            TOUCH_MOVE => match self.pages.moved(x, y, t_us) {
                Swipe::Not => false,
                Swipe::Begins(at) => {
                    self.takes(app, f, glass, now);
                    self.pages.hold(at);
                    true
                }
                Swipe::Goes => {
                    self.rests = false;
                    true
                }
            },
            _ => {
                let Some((leaves, speed)) = self.pages.up(x, y, t_us) else { return false };
                if leaves {
                    self.leaves(app, f, speed, now);
                } else {
                    self.pages.stays(speed, now);
                }
                true
            }
        }
    }

    /// The picture of `now` while a page is on its way, on `c`. None: none is; true: it is where it went.
    fn picture(&mut self, app: &App, f: &Typography, c: &mut Canvas, now: Instant) -> Option<bool> {
        self.pages.comes()?;
        let came = self.pages.step(now);
        self.rests = self.pages.held() && !self.pages.wants(now);
        // (a finger scrolls the page already that will be there in the end)
        let off = app.list_ref().shown();
        if fp::px(off) != fp::px(std::mem::replace(&mut self.off, off)) {
            app.draw(self.pages.last(), f);
        }
        self.pages.draw(c);
        Some(came.is_some())
    }
}

/// Missions in Studio until the events end (false) or Studio is no longer the form when the
/// app is seen again (true: main.rs draws the Mission Board instead). `live` is the app the
/// missions, the leaderboard and the hand-over to the agent come from; `fetch` says whether it
/// may fetch (not for a host scene).
pub fn run(scr: &mut Screen, events: &violet::Events, f: &Typography, live: &mut MissionsApp, fetch: bool) -> bool {
    let mut c = scr.canvas();
    let mut app = App::new(&live.state);
    app.fit(f);
    let mut turns = Turns::new();
    let mut dirty = true;
    let mut active = true;
    // the agent's ring turning in its key: its own box, a few times a second less than the panel
    let mut ring_due = Instant::now();
    // a picture was said to be due as the loop went to sleep (`due` says "now" once for each)
    let mut said = false;
    loop {
        // what the live app fetched since (the missions, the leaderboard)
        if live.poll_worker() {
            turns.sync(&mut app, f, &live.state);
            dirty = true;
        }
        // a picture is drawn when one is due, on the panel's grid, however many touches came since the last
        let (wants, said_so) = (active && (dirty || turns.wants() || app.moves()), std::mem::take(&mut said));
        let early = if wants && !said_so { violet::frame::due() } else { Duration::ZERO };
        let mut more = false;
        if wants && early.is_zero() {
            let now = violet::frame::time();
            app.step(now);
            match turns.picture(&app, f, &mut c, now) {
                Some(there) => {
                    dirty = there;
                    if there {
                        app.arrived();
                    }
                }
                None => {
                    app.draw(&mut c, f);
                    dirty = false;
                    ring_due = Instant::now() + Duration::from_millis(33);
                }
            }
            scr.show_all(&c);
        } else if active && !wants && !turns.pages.on_its_way() {
            if let Some(r) = app.ring_box(f).filter(|_| Instant::now() >= ring_due) {
                c.set_clip(r);
                app.draw(&mut c, f);
                c.reset_clip();
                violet::frame::paced();
                scr.show(&c, r);
                ring_due = Instant::now() + Duration::from_millis(33);
            }
            // (the caret goes and comes)
            if let Some(r) = app.who.lives().filter(|_| app.scr() == Scr::Name) {
                c.set_clip(r);
                app.draw(&mut c, f);
                c.reset_clip();
                scr.show(&c, r);
            }
            // (the page under this one is drawn ahead, a part a turn, while nothing moves)
            more = turns.ahead(&app, f);
        }
        let timeout = if !active {
            None
        } else if !early.is_zero() {
            Some(early)
        } else if dirty || turns.wants() || app.moves() {
            let due = violet::frame::due();
            said = due.is_zero();
            Some(due)
        } else if more {
            Some(Duration::ZERO)
        } else if !turns.pages.on_its_way() && app.ring_box(f).is_some() {
            Some(ring_due.saturating_duration_since(Instant::now()))
        } else if app.scr() == Scr::Name {
            app.who.wait()
        } else {
            None
        };
        // (while a fetch runs, its answer is looked for a few times a second)
        let timeout = match (timeout, live.worker_wait()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let mut next = match timeout {
            Some(wait) => match events.recv_timeout(wait) {
                Ok(e) => Some(e),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return false,
            },
            None => match events.recv() {
                Ok(e) => Some(e),
                Err(_) => return false,
            },
        };
        while let Some(e) = next {
            next = events.try_recv().ok();
            if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
                active = false;
                app.pressed = None;
                app.down = None;
                turns.pages.cancel();
                turns.pages.stop();
                dirty = true;
            } else if e.focus_gained() {
                active = true;
                live.seen(fetch);
                if !crate::studio_on() {
                    return true;
                }
                app.read();
                turns.sync(&mut app, f, &live.state);
                dirty = true;
            } else if active && matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) {
                let now = Instant::now();
                let t_us = scroll::stamp(e.t_us, now);
                let (lx, ly) = (e.x as f32 / SCALE, e.y as f32 / SCALE);
                if app.scr() == Scr::Name && !turns.pages.on_its_way() {
                    // (the keyboard's, or the field's: then it draws no page back)
                    let (its, name) = app.who.touch(e.kind, e.x, e.y);
                    if let Some(name) = name {
                        app.is_called(&name);
                        app.fit(f);
                        turns.asof += 1;
                        let now = violet::frame::time();
                        turns.takes(&mut app, f, &c, now);
                        turns.leaves(&mut app, f, 0.0, now);
                    }
                    if its {
                        dirty = true;
                        continue;
                    }
                }
                if turns.touched(&mut app, f, &c, Touched { kind: e.kind, x: lx, y: ly, t_us }, now) {
                    continue;
                }
                let ask = app.touch(f, e.kind, lx, ly, t_us);
                dirty = true;
                match ask {
                    Some(Ask::Open(to)) => turns.opens(&mut app, f, to, &c, violet::frame::time()),
                    Some(Ask::Agent(n)) => {
                        if let Some(m) = live.state.open_mission(n) {
                            let prompt = crate::model::compose_agent_prompt(m, "");
                            live.handle_action(Action::SendToAgent { number: n, prompt });
                            turns.sync(&mut app, f, &live.state);
                        }
                    }
                    Some(Ask::Refresh(action)) => {
                        live.handle_action(action);
                        turns.sync(&mut app, f, &live.state);
                    }
                    Some(Ask::OpenAgent) => {
                        // (through Home, as Build with Violet does: `open` itself is for system
                        // apps, and Missions is not one)
                        if let Err(err) = violet::faceplate::request_open("agent") {
                            println!("missions: open agent: {err}");
                        }
                    }
                    Some(Ask::Close) if !app.stack.is_empty() => {
                        let now = violet::frame::time();
                        turns.takes(&mut app, f, &c, now);
                        turns.leaves(&mut app, f, 0.0, now);
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{hold_worn, settings_from, wear};

    /// Keep the ranked rows and line lengths stable for the layout and touch tests.
    /// github::tests::parses_repo_docs_leaderboard_json checks the published data separately.
    fn state() -> crate::faceplate::AppState {
        let missions = crate::github::parse_issues_json(include_bytes!("../../../../docs/missions.json")).unwrap();
        let contributors = crate::github::parse_leaderboard_json(br#"{"contributors":[
            {"handle":"nskpaun","points":26176,"made":["Handset SMP, display layer with M4U, network stack",
                "Close production security gaps & Sentinel hardening","Run the VioletOS component stack on QEMU and Moto",
                "Cut VioletOS over to AArch64 on QEMU and handset"]},
            {"handle":"wonderdawg","points":8836,"made":["Fingerprint service","Camera bring-up"]},
            {"handle":"Leanderlorenzo","points":630,"made":["Moto G: top-edge pull, springs & haptics",
                "Faceplate Round 5: swipe home, layered blur & Meld"]}
        ]}"#).unwrap();
        crate::faceplate::AppState { missions, started: BTreeSet::new(), loading: false, error: None, contributors, board_loading: false, board_error: None, notice: None }
    }

    fn studio() -> (App, Typography) {
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("seam", "4")]));
        let mut app = App::new(&state());
        app.github = "Leanderlorenzo".into();
        (app, Typography::load())
    }

    fn tap(app: &mut App, f: &Typography, x: f32, y: f32) -> Option<Ask> {
        app.touch(f, TOUCH_DOWN, x, y, 1_000);
        app.touch(f, TOUCH_UP, x, y, 60_000)
    }

    #[test]
    fn closing_a_mission_cancels_a_held_row_or_build_key() {
        let _look = hold_worn();
        for build in [false, true] {
            let (mut app, f) = studio();
            let page = app.missions(&f);
            let (n, row_y) = page.rows.iter().find_map(|row| match row.hit {
                Some(Hit::Mission(n)) => Some((n, row.top + row.h / 2.0)),
                _ => None,
            }).unwrap();
            let (hit, y) = if build {
                app.open(&f, Scr::Mission(n));
                (Hit::Take(n), KEY_TOP + KEY_H / 2.0)
            } else {
                (Hit::Mission(n), row_y)
            };
            app.touch(&f, TOUCH_DOWN, 180.0, y, 1_000);
            assert_eq!(app.pressed, Some(hit));
            let mut updated = state();
            updated.missions.iter_mut().find(|m| m.number == n).unwrap().closed = true;
            app.sync(&updated);
            assert_eq!(app.scr(), Scr::Main);
            assert!(app.pressed.is_none());
            assert!(app.touch(&f, TOUCH_UP, 180.0, y, 60_000).is_none());
            assert!(app.act(hit).is_none());
        }
    }

    #[test]
    fn retiring_a_mission_during_a_back_swipe_keeps_the_category_open() {
        let _look = hold_worn();
        use fp::swiped::Page as _;
        let (app, _) = studio();
        let (kind, n) = KINDS.iter().enumerate().find_map(|(k, kind)| {
            app.open_of(kind).next().map(|m| (k, m.number))
        }).expect("an open mission");
        let mut ui = Runs::new(0, &[Scr::Kind(kind), Scr::Mission(n)]);
        let now = Instant::now();
        ui.touch(TOUCH_DOWN, 12, 240, 1_000, now);
        ui.touch(TOUCH_MOVE, 480, 240, 80_000, now);
        let mut updated = state();
        ui.turns.sync(&mut ui.app, &ui.f, &updated);
        assert!(ui.turns.pages.held());
        updated.missions.retain(|m| m.number != n);
        ui.turns.sync(&mut ui.app, &ui.f, &updated);
        assert!(!ui.turns.pages.on_its_way());
        ui.touch(TOUCH_UP, 480, 240, 100_000, now);
        assert_eq!(ui.app.scr(), Scr::Kind(kind));
    }

    #[test]
    fn stale_missions_offer_retry_without_hiding_saved_rows() {
        let _look = hold_worn();
        let (mut app, f) = studio();
        let mut saved = state();
        saved.error = Some("Offline".into());
        app.sync(&saved);
        let page = app.missions(&f);
        assert!(page.rows.iter().any(|r| matches!(r.body, Body::Mission(_))));
        let y = page.rows[0].top + KEY_H / 2.0;
        assert!(matches!(tap(&mut app, &f, 180.0, y), Some(Ask::Refresh(Action::Refresh))));
        saved.loading = true;
        app.sync(&saved);
        assert!(app.hit(&f, 180.0, y).is_none());
    }

    #[test]
    fn leaderboard_retry_is_independent_of_a_missions_refresh() {
        let _look = hold_worn();
        let (mut app, f) = studio();
        let mut saved = state();
        saved.loading = true;
        saved.contributors.clear();
        saved.board_error = Some("Offline".into());
        app.sync(&saved);
        app.go_place(1);
        let y = app.board(&f).keys[0].y + KEY_H / 2.0;
        assert!(matches!(tap(&mut app, &f, 180.0, y), Some(Ask::Refresh(Action::RefreshBoard))));
    }

    /// (9 Dec, the owner: "if you tap on a profile I want that screen we designed in the OS
    /// there") Every person's row on the leaderboard opens their page, you among them; Back to the
    /// leaderboard closes it.
    #[test]
    fn a_person_on_the_leaderboard_opens_their_page() {
        let _look = hold_worn();
        let (mut app, f) = studio();
        app.go_place(1);
        app.fit(&f);
        // the board's rows: nskpaun, wonderdawg, you
        let row = |n: usize| ROWS_TOP + 40.0 + n as f32 * (studio::ROW_H + studio::GAP);
        assert_eq!(app.hit(&f, 180.0, row(0)), Some((Hit::Person(0), true)));
        assert_eq!(app.hit(&f, 180.0, row(2)), Some((Hit::Person(2), true)));
        assert!(matches!(tap(&mut app, &f, 180.0, row(0)), Some(Ask::Open(Scr::Person(0)))));
        app.open(&f, Scr::Person(0));
        assert_eq!(app.scr(), Scr::Person(0));
        // back: the round key at its head
        assert_eq!(app.hit(&f, 34.0, 66.0), Some((Hit::Back, false)));
        assert!(matches!(tap(&mut app, &f, 34.0, 66.0), Some(Ask::Close)));
    }

    /// Missions with a page open, as its loop runs it (violet::faceplate::swiped).
    struct Runs {
        app: App,
        f: Typography,
        turns: Turns,
        c: Canvas,
        dirty: bool,
    }
    impl Runs {
        fn new(place: usize, open: &[Scr]) -> Runs {
            let (mut app, f) = studio();
            app.go_place(place);
            app.thumb.set(place as f32);
            open.iter().for_each(|scr| app.open(&f, *scr));
            app.fit(&f);
            let (mut turns, mut c) = (Turns::new(), Canvas::new(violet::W, violet::H));
            app.draw(&mut c, &f);
            while turns.ahead(&app, &f) {}
            Runs { app, f, turns, c, dirty: false }
        }
    }
    impl fp::swiped::Page for Runs {
        fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, now: Instant) {
            let (x, y) = (x as f32 / SCALE, y as f32 / SCALE);
            if !self.turns.touched(&mut self.app, &self.f, &self.c, Touched { kind, x, y, t_us }, now) {
                assert!(self.app.touch(&self.f, kind, x, y, t_us).is_none());
                self.dirty = true;
            }
        }
        fn picture(&mut self, now: Instant) -> Option<f32> {
            self.app.step(now);
            let there = self.turns.picture(&self.app, &self.f, &mut self.c, now);
            self.dirty = there == Some(true);
            if there.is_none() {
                self.app.draw(&mut self.c, &self.f);
            }
            there.filter(|there| !there).map(|_| self.turns.pages.at())
        }
        fn wants(&self) -> bool {
            self.dirty || self.turns.wants() || self.app.moves()
        }
        fn glass(&self) -> &Canvas {
            &self.c
        }
        fn whole(&mut self) -> Canvas {
            let mut c = Canvas::new(violet::W, violet::H);
            self.app.draw(&mut c, &self.f);
            c
        }
        /// (a ring turns in a key)
        fn lives(&self) -> usize {
            4_000
        }
    }

    /// 27 December: a page goes with the finger as even as the pictures come, rests where it rests and is drawn no more meanwhile, goes on as it went when it is let go, is
    /// gone soon, and nothing of it is seen after that. (SWIPES=DIR: as pictures.)
    #[test]
    fn a_page_goes_with_the_finger_as_even_as_the_pictures_come() {
        let _look = hold_worn();
        let mission = studio().0.missions.iter().find(|m| !m.closed).unwrap().number;
        for (name, place, open) in [("mission", 0, vec![Scr::Mission(mission)]), ("kind", 0, vec![Scr::Kind(0), Scr::Mission(mission)]), ("person", 1, vec![Scr::Person(0)])] {
            fp::swiped::goes_back(|| Runs::new(place, &open), &format!("missions-{name}"), 6.0, 420.0);
            fp::swiped::comes_back(|| Runs::new(place, &open), &format!("missions-{name}-stays"), 6.0, 420.0);
        }
    }

    /// A page goes back from anywhere on it (27 December, the owner: "universally in place"), from a row as from between two; and once more, on the first page, opens nothing: a finger that
    /// goes clearly across a row presses nothing, unless it comes back.
    #[test]
    fn a_page_goes_back_from_anywhere_and_a_finger_across_a_row_opens_nothing() {
        let _look = hold_worn();
        let mission = studio().0.missions.iter().find(|m| !m.closed).unwrap().number;
        for (name, place, open) in [("mission", 0, vec![Scr::Mission(mission)]), ("kind", 0, vec![Scr::Kind(0)]), ("person", 1, vec![Scr::Person(0)])] {
            fp::swiped::from_anywhere(|| Runs::new(place, &open), &format!("missions-{name}"), &[(6.0, 420.0), (100.0, 150.0), (120.0, 440.0), (200.0, 700.0)]);
        }
        for by in [130.0, -45.0] {
            let mut p = Runs::new(1, &[]);
            let (x, y) = (180.0, ROWS_TOP + 40.0);
            assert!(matches!(p.app.hit(&p.f, x, y), Some((Hit::Person(_), true))));
            let mut touch = |kind, dx: f32, ms: u64| p.app.touch(&p.f, kind, x + dx, y + 2.0, 1_000 + ms * 1_000);
            assert!(touch(TOUCH_DOWN, 0.0, 0).is_none());
            (1..=10).for_each(|i| assert!(touch(TOUCH_MOVE, by * i as f32 / 10.0, 16 * i).is_none()));
            assert!(touch(TOUCH_UP, by, 170).is_none(), "by {by}");
            // (it comes back onto the row: that is pressed again)
            assert!(touch(TOUCH_DOWN, 0.0, 1_000).is_none() && touch(TOUCH_MOVE, by, 1_050).is_none() && touch(TOUCH_MOVE, 4.0, 1_100).is_none());
            assert!(matches!(touch(TOUCH_UP, 4.0, 1_120), Some(Ask::Open(Scr::Person(_)))));
        }
    }

    /// The page under the one in front is drawn before anybody touches it, a part a turn, and again when what it shows is another.
    #[test]
    fn the_page_under_it_is_there_before_a_finger_wants_it() {
        let _look = hold_worn();
        let mut p = Runs::new(1, &[Scr::Person(0)]);
        assert!(!p.turns.ahead(&p.app, &p.f), "it is there");
        let mut under = Canvas::new(violet::W, violet::H);
        p.app.draw_under(&mut under, &p.f);
        assert!(p.turns.pages.under.px[..] == under.px[..]);
        p.turns.asof += 1;
        assert_eq!((0..20).take_while(|_| p.turns.ahead(&p.app, &p.f)).count(), 8);
    }

    /// What the two pages of a swipe cost to draw: `cargo test --release -p missions -- --ignored what_a_page_costs --nocapture`
    #[test]
    #[ignore]
    fn what_a_page_costs() {
        let _look = hold_worn();
        let mission = studio().0.missions.iter().find(|m| !m.closed).unwrap().number;
        for (name, place, scr) in [("mission", 0, Scr::Mission(mission)), ("person", 1, Scr::Person(0))] {
            let p = Runs::new(place, &[scr]);
            let mut c = Canvas::new(violet::W, violet::H);
            let mut ms = |draw: &dyn Fn(&mut Canvas)| {
                (0..3).for_each(|_| draw(&mut c));
                let t = Instant::now();
                (0..20).for_each(|_| draw(&mut c));
                t.elapsed().as_secs_f64() * 1000.0 / 20.0
            };
            println!("{name}: the page {:.2} ms, the one under it {:.2} ms", ms(&|c| p.app.draw(c, &p.f)), ms(&|c| p.app.draw_under(c, &p.f)));
        }
    }

    /// A mission taken on may have failed or never been built: its page must not say it is building.
    #[test]
    fn a_mission_taken_on_does_not_claim_to_be_building() {
        let _look = hold_worn();
        let (mut app, f) = studio();
        let m = app.missions.iter().find(|m| !m.closed).unwrap();
        let (n, name) = (m.number, m.name.clone());
        assert_eq!(app.mission(&f, n).keys[0].says.word, "Build with Violet");
        app.started.insert(n);
        let p = app.mission(&f, n);
        assert_eq!(p.name, name);
        assert!(p.say.concat().ends_with("taken on"), "{:?}", p.say);
        assert_eq!(p.keys[0].says.word, "Open Violet");
        // the runtime refuses `open` from an app without the system capability
        assert!(!include_str!("../manifest.txt").contains("system") && !include_str!("studio.rs").contains(concat!("sys(\"", "open ")));
    }

    /// A person's page: their picture as high as the head begins, their name and their place under it, then what every page with a figure has; on your own a key at the foot.
    #[test]
    fn a_persons_page_says_who_where_and_what() {
        let _look = hold_worn();
        let (app, f) = studio();
        assert_eq!((PERSON_PIC_TOP, PERSON_NAME_TOP, PERSON_LINE_TOP), (44.0, 152.0, 174.0));
        let p = app.person(&f, 0);
        assert_eq!(p.person, Some(("nskpaun".to_string(), "first on the leaderboard".to_string())));
        assert_eq!((p.name.as_str(), p.figure.0.as_str(), p.figure.1), ("@nskpaun", "26,176", "pt"));
        assert_eq!(p.say, ["4 missions completed"]);
        assert_eq!(p.rows.len(), 4);
        assert_eq!((p.rows[0].top, p.rows[0].h, p.rows[1].top), (ROWS_TOP + PERSON_DROP, studio::ROW_H, ROWS_TOP + PERSON_DROP + studio::ROW_H + studio::GAP));
        assert!(matches!(&p.rows[0].body, Body::Made(n) if n.starts_with("Handset SMP")));
        assert!(p.back && p.keys.is_empty() && p.view == 800.0);
        let me = app.person(&f, 2);
        assert_eq!((me.name.as_str(), me.person.as_ref().unwrap().1.as_str()), ("@Leanderlorenzo, you", "third on the leaderboard"));
        assert_eq!(me.say, ["2 missions completed"]);
        assert_eq!(me.keys.iter().map(|k| (k.y, k.says.word.as_str())).collect::<Vec<_>>(), [(725.0, "Change your GitHub name")]);
        assert_eq!(place(3), "4th");
    }

    /// (Until 27 December the row and the key for it did nothing.)
    #[test]
    fn a_github_name_can_be_typed_and_is_kept() {
        let _look = hold_worn();
        let (mut app, f) = studio();
        app.open(&f, Scr::Person(2));
        assert!(matches!(tap(&mut app, &f, 180.0, 756.0), Some(Ask::Open(Scr::Name))));
        app.open(&f, Scr::Name);
        assert_eq!(app.who.typed, "Leanderlorenzo", "it begins with the one that is known");
        app.arrived();
        app.is_called("octocat");
        assert_eq!(app.github, "octocat");
        assert_eq!(app.hit(&f, 34.0, 66.0), Some((Hit::Back, false)));
    }

    /// `SHOTS=DIR cargo test -p missions pictures`: every page there is, with DARK=1 in the dark.
    #[test]
    fn pictures() {
        if !kit::shots::wanted() {
            return;
        }
        let _look = hold_worn();
        let shoot = |name: &str, change: &dyn Fn(&mut App, &Typography)| {
            let (mut app, f) = studio();
            kit::shots::wear(&[]);
            change(&mut app, &f);
            app.fit(&f);
            let mut cv = Canvas::new(violet::W, violet::H);
            app.draw(&mut cv, &f);
            kit::shots::keep(&format!("missions-{name}"), &cv);
        };
        let first = |app: &App| app.missions.iter().filter(|m| !m.closed).max_by_key(|m| m.name.len()).unwrap().number;
        shoot("1-missions", &|_, _| {});
        shoot("2-scrolled", &|a, f| { a.fit(f); a.lists[0].set(150.0) });
        shoot("3-end", &|a, f| { a.fit(f); a.lists[0].set(9999.0) });
        shoot("4-kind", &|a, f| a.open(f, Scr::Kind(1)));
        shoot("5-mission", &|a, f| { let n = first(a); a.open(f, Scr::Mission(n)) });
        shoot("6-board", &|a, _| { a.go_place(1); a.thumb.set(1.0) });
        shoot("7-person", &|a, f| a.open(f, Scr::Person(0)));
        shoot("8-you", &|a, f| a.open(f, Scr::Person(2)));
        shoot("9-name", &|a, f| {
            a.open(f, Scr::Name);
            a.arrived();
            for _ in 0..80 { std::thread::sleep(Duration::from_millis(8)); a.who.step(violet::frame::time()); }
        });
        shoot("a-built", &|a, _| { let n = first(a); a.started.insert(n); a.go_place(2); a.thumb.set(2.0) });
        shoot("b-no-name", &|a, _| { a.github = String::new(); a.go_place(1); a.thumb.set(1.0) });
        shoot("c-no-network", &|a, _| { a.people.clear(); a.board_error = Some("No network. Connect to Wi-Fi and try again.".into()); a.go_place(1); a.thumb.set(1.0) });
        shoot("d-pressed", &|a, f| { let n = first(a); a.open(f, Scr::Mission(n)); a.pressed = Some(Hit::Take(n)) });
    }

    /// Drawn: the person's own picture in its circle (the white page round it), the black tick of
    /// each row, the round key that leads back.
    #[test]
    fn a_persons_page_is_drawn_with_their_picture() {
        let _look = hold_worn();
        let (mut app, f) = studio();
        app.go_place(1);
        app.open(&f, Scr::Person(0));
        let mut cv = Canvas::new(violet::W, violet::H);
        app.draw(&mut cv, &f);
        let at = |x: f32, y: f32| cv.px[fp::px(y) as usize * violet::W + fp::px(x) as usize] & 0xffffff;
        assert_ne!(at(180.0, PERSON_PIC_TOP + 48.0), 0xffffff, "the picture");
        assert_eq!((at(134.0, PERSON_PIC_TOP + 2.0), at(226.0, PERSON_PIC_TOP + 94.0)), (0xffffff, 0xffffff), "round: its corners are the page");
        assert_eq!(at(ROUND_X + 6.0, ROWS_TOP + PERSON_DROP + 40.0), 0x000000, "the tick's disc");
        assert_eq!(at(16.0, 66.0), 0xf0f0f0, "the round key that leads back");
    }

    /// The board fetched again (a new order): the page open stays on its person; gone from the
    /// board, it closes.
    #[test]
    fn a_persons_page_follows_them_when_the_board_changes() {
        let _look = hold_worn();
        let (mut app, f) = studio();
        app.go_place(1);
        app.open(&f, Scr::Person(2));
        let mut s = state();
        s.contributors.iter_mut().find(|c| c.handle == "Leanderlorenzo").unwrap().points = 99_999;
        app.sync(&s);
        assert_eq!(app.people[0].0, "Leanderlorenzo");
        assert_eq!(app.scr(), Scr::Person(0));
        s.contributors.retain(|c| c.handle != "Leanderlorenzo");
        app.sync(&s);
        assert_eq!(app.scr(), Scr::Main);
    }
}
