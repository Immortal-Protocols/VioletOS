//! The page of a conversation: empty it asks what should be made, then what was said and what goes on; talking, the ring in
//! the middle and the words under it. The page of a build and of something the Mac offers are the same page, with what is
//! known of it in place of a talk.
use super::compose::GoKey;
use super::grows::Grows;
use super::items::{counted, draw as draw_item, placed, Item, RING, RING_X};
use super::*;
use crate::{wish::About, work::Steps};
use fp::{made::What as Made, ring::Mode};

/// What is new comes in this long.
pub const COMES: f32 = 0.3;
/// Something new in the talk moves its end by more than this at once (points). What grows there by itself does not.
const AT_ONCE: f32 = 6.;
/// A thing in the talk as it stood in the last whole picture: what it is known by (`Item::key`), how far down it began, and whether one said it oneself.
pub struct Stood {
    key: u64,
    y: f32,
    yours: bool,
}
/// What is another thing in the talk than in the picture before.
#[derive(Clone, Copy, Default)]
struct News {
    /// Something is.
    any: bool,
    /// So much went at the top (points): all the others stand so much higher in the talk now, and not on the glass.
    gone: f32,
    /// One said something oneself.
    yours: bool,
}
impl News {
    fn of(was: &[Stood], is: &[Stood]) -> News {
        if was.is_empty() || was.iter().map(|s| s.key).eq(is.iter().map(|s| s.key)) {
            return News::default();
        }
        // (it begins with what it began with, or with one that stood further down: the one from which on most is as it was)
        let same = |k: usize| was[k..].iter().zip(is).take_while(|(a, b)| a.key == b.key).count();
        let first = (0..was.len()).max_by_key(|&k| (same(k), std::cmp::Reverse(k))).filter(|&k| same(k) > 0).unwrap_or(0);
        let own = |all: &[Stood]| all.iter().filter(|s| s.yours).count();
        News { any: true, gone: was[first].y, yours: own(is) > own(&was[first..]) }
    }
}
/// Where the words begin, and how far over the field they end. (They run to the glass at both ends, and go softly out of sight under what stands there.)
pub(super) const TOP: f32 = HEAD_END + 24.;
const OVER: f32 = 20.;
/// The ring of the first page, the same with the keyboard up, and while one talks: its left top and its side; and where the question stands without and with the keyboard. (With it, the two
/// stand in the middle of what is free between the head and the field, and the ring gets smaller nearly where it is.)
const HOME: (f32, f32, f32) = (90., 164., 180.);
const TYPING: (f32, f32, f32) = (122., 146., 116.);
const TALKING: (f32, f32, f32) = (98., 188., 164.);
const ASKED: (f32, f32) = (368., 288.);
/// The first of the lines one can begin with.
const TIPS_TOP: f32 = 536.;
/// What is said while one talks: up to three lines in the middle of the page, about a middle of their own, and then the next three (words/block.rs; 28 December, the owner: "center aligned ... 3 lines or something"). Three of them begin 60 under
/// the ring's line (464 of the canvas, the owner, 26 December: "needs slightly more space around the ring"), and the ring has as much room over it as they have under them.
const SAID_LINES: usize = 3;
const SAID_MIDDLE: f32 = 429.;
/// Or, for whoever has it from the OS Store (`fp.talk` = column, the phone's own until version 27), every line from the column on that her words have everywhere, so that nothing one reads ever moves. Of more lines than there is room for the
/// first ones go up, softly out of sight before they come to the ring.
const SAID: (f32, f32, f32) = (24., 384., 312.);
const SAID_ROWS: usize = 9;
/// A word that comes is out of focus so far beside its line.
const SAID_SOFT: f32 = 14.;
/// The yes to what was proposed, over the bar at the foot, and how many lines of what is said make room for it.
const YES_TOP: f32 = 606.;
const YES_ROWS: usize = 2;

pub const QUESTION: &str = "What should we make?";
/// What one can begin with: its sign and its words. (The first two ask for what is missing: wish.rs.)
pub const TIPS: [(&str, &str); 3] = [("fork", "Mod an app"), ("app", "Make a new app"), ("star", "Take on a mission")];
/// Whose words stand on the talking page.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Who {
    #[default]
    Nobody,
    You,
    Violet,
    /// The phone itself: its Mac is not there yet.
    Phone,
}

/// What is said on the talking page: one word after the other, hers with her voice, yours as they are understood. What was said
/// before the talk began does not stand there.
#[derive(Default)]
pub struct Speaks {
    words: Option<fp::words::Words>,
    who: Who,
    /// The text that stands, whether somebody still says it, and since when it has not changed.
    text: String,
    hears: bool,
    changed: Option<Instant>,
    /// So many lines there is room for.
    room: usize,
    /// The lines there were when the talk began. None: nobody talks.
    from: Option<usize>,
}
/// The words understood last can still turn out to be others: so many of them, for so long.
const UNSURE: usize = 2;
const SURE_AFTER: Duration = Duration::from_millis(700);

/// Where the last `n` words of a text begin.
pub(super) fn last_words(text: &str, n: usize) -> usize {
    let mut at: Vec<usize> = text.split_whitespace().map(|w| w.as_ptr() as usize - text.as_ptr() as usize).collect();
    at.reverse();
    if n == 0 { text.len() } else { at.get(n - 1).or(at.last()).copied().unwrap_or(text.len()) }
}

/// It is the text that stood there, and more of it: it begins with the same word. The first word of somebody who still speaks (`hears`) can
/// have been heard wrong, too; then the one after it is the same.
fn goes_on(was: &str, is: &str, hears: bool) -> bool {
    let (mut was, mut is) = (was.split_whitespace(), is.split_whitespace());
    let mut alike = || was.next().is_none_or(|w| is.next().is_some_and(|i| fp::words::alike(w, i)));
    alike() || hears && alike()
}

impl Speaks {
    /// A talk that began before these lines.
    pub fn since(line: usize) -> Speaks {
        Speaks { from: Some(line), ..Speaks::default() }
    }
    /// How many words have come.
    #[cfg(test)]
    pub fn came(&self) -> usize {
        self.words.as_ref().map_or(0, |w| w.count().1)
    }
    /// How many lines have begun, and how far the first one has gone up.
    #[cfg(test)]
    pub fn rows(&self) -> usize {
        self.words.as_ref().map_or(0, |w| w.rows())
    }
    #[cfg(test)]
    pub fn up(&self) -> f32 {
        self.words.as_ref().map_or(0., |w| w.up())
    }
    /// Whether what is said stands in the middle.
    fn centred() -> bool {
        fp::look().is("talk", "middle")
    }
    /// The first and the last line of those there is room for in which something moves, as one number: with another one the page is drawn whole, for the box is another one, too.
    pub fn place(&self) -> u32 {
        self.words.as_ref().and_then(|w| w.stirs()).map_or(0, |(from, to)| from.min(15) as u32 | (to.min(14) as u32 + 1) << 4)
    }
    /// The box round those.
    fn stirs(&self) -> Option<Box4> {
        let (from, to) = self.words.as_ref()?.stirs()?;
        let line = spoken().line;
        if Speaks::centred() {
            // (from half a line over the three, where those that are full go, to half a line under them, where a third one begins)
            let half = line * (SAID_LINES + 1) as f32 / 2. + SAID_SOFT;
            return Some((0., SAID_MIDDLE - half, 360., 2. * half));
        }
        Some((0., SAID.1 + line * from as f32 - SAID_SOFT, 360., line * (to - from + 1) as f32 + 2. * SAID_SOFT))
    }
    /// Who said something, what, and how many of the words have come so far.
    fn now(a: &Agent, from: usize) -> (Who, String, usize) {
        if !a.hearing.trim().is_empty() {
            return (Who::You, a.hearing.clone(), usize::MAX);
        }
        let (told, said) = a.said.told();
        if said > 0 {
            return (Who::Violet, told, said);
        }
        match a.lines.get(from..).and_then(|l| l.last()) {
            _ if a.session.is_none() => (Who::Phone, "Looking for your Mac".into(), usize::MAX),
            Some((_, words)) if MissionCard::from_brief(words).is_some() => (Who::Nobody, String::new(), 0),
            // (of a plan its first words: the steps are for reading)
            Some((you, words)) => (if *you { Who::You } else { Who::Violet }, words.split("\n1. ").next().unwrap_or(words).replace("**", ""), usize::MAX),
            None => (Who::Nobody, String::new(), 0),
        }
    }

    /// One frame further. True while a word comes or goes.
    pub fn step(&mut self, a: &Agent, f: &Typography, now: Instant) -> bool {
        if !a.home_session {
            // (what stands there goes with the page)
            self.from = None;
            return self.words.as_mut().is_some_and(|w| w.step(now));
        }
        if self.from.is_none() {
            *self = Speaks { from: Some(a.lines.len()), ..Speaks::default() };
        }
        let words = self.words.get_or_insert_with(|| fp::words::Words::new(spoken(), SAID.2));
        self.room = if plan(a).is_some() { SAID_ROWS - YES_ROWS } else { SAID_ROWS };
        words.set_window(self.room);
        words.set_centred(if Speaks::centred() { SAID_LINES } else { 0 });
        let (who, text, until) = Speaks::now(a, self.from.unwrap_or(0));
        let hears = who == Who::You && !a.hearing.trim().is_empty();
        // somebody else speaks, or says something else: what stood there goes first. (So does what was understood to its end, once one says more)
        if !(who == self.who && (self.hears || !hears) && goes_on(&self.text, &text, hears && self.hears)) && !words.is_empty() {
            words.leave(now);
            return words.step(now);
        }
        if text != self.text {
            self.changed = Some(now);
        }
        let new = hears && self.changed.is_some_and(|at| now.saturating_duration_since(at) < SURE_AFTER);
        let sure = last_words(&text, if new { UNSURE } else { 0 });
        words.hear(f, &text[..sure], &text[sure..], now);
        words.until(until);
        (self.who, self.text, self.hears) = (who, text, hears);
        let moves = words.step(now);
        if motion::reduced() {
            words.still();
        }
        moves
    }
}

/// What stands on a page of this kind. The field is always there, whatever is asked over it.
pub(super) struct What<'a> {
    title: String,
    pub(super) items: Vec<Item<'a>>,
    field: compose::Field<'a>,
}

/// Something goes on in this conversation.
pub(crate) fn busy(a: &Agent) -> bool {
    a.answering() || a.works || a.speaking || a.partial.is_some() || a.activity == Activity::Speaking || works(a) || building(a).is_some()
}

/// The mission a line of the talk took on.
fn mission(line: &(bool, String)) -> Option<u64> {
    line.0.then(|| MissionCard::from_brief(&line.1)).flatten().map(|c| c.number)
}

/// The build that was asked for in this conversation and goes on.
pub(crate) fn building(a: &Agent) -> Option<u64> {
    a.builds.live().iter().filter(|j| j.goes()).map(|j| j.id).find(|&id| a.asked_here(id))
}

/// The build of this conversation that is finished and waits for a yes.
fn waiting_build(a: &Agent) -> Option<u64> {
    a.builds.live().iter().filter(|j| j.waits).map(|j| j.id).find(|&id| a.asked_here(id))
}

/// What a person says to a plan.
pub const YES: &str = "Build it";

/// A plan is answered as well by typing it.
pub(crate) fn is_yes(text: &str) -> bool {
    let words: Vec<String> = text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !matches!(*w, "ok" | "okay" | "please" | "violet")).map(String::from).collect();
    matches!(words.join(" ").as_str(), "build it" | "yes" | "yes build it" | "yes do it" | "do it" | "just do it" | "go ahead" | "yes go ahead" | "go")
}

/// The plan that stands last in the talk and that nobody said yes or no to.
pub(crate) fn plan(a: &Agent) -> Option<&crate::chat::Plan> {
    a.chat.plan.as_ref().filter(|p| !p.built && a.lines.last().is_some_and(|(you, text)| !you && *text == p.text) && !a.answering() && a.partial.is_none())
}

/// Something is built that was asked for while talking. (The Mac says `building` of every build: one that is in its list
/// stands at its own place.)
fn works(a: &Agent) -> bool {
    a.activity == Activity::Building && !a.builds.live().iter().any(|j| j.goes()) && !(a.composer.view.elsewhere && a.lines.is_empty())
}

/// What the field's key stops.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Stops {
    /// The answer that is written or spoken.
    Answer,
    Build(u64),
    /// What was asked for while talking and is being built.
    Work,
}

pub(crate) fn stops(a: &Agent) -> Option<Stops> {
    stops_on(a, a.composer.view.page)
}
fn stops_on(a: &Agent, page: Page) -> Option<Stops> {
    let build = |id: u64| a.builds.job(id).filter(|j| a.mac_tells && a.session.is_some() && j.goes() && !j.stopping && j.stage != crate::builds::Stage::Installing).map(|j| Stops::Build(j.id));
    if let Page::Build(id) = page {
        return build(id);
    }
    // (an answer that is only read out again has a key of its own)
    let speaks = (a.speaking || a.activity == Activity::Speaking) && a.saying.is_none();
    if a.answering() || a.works || speaks || a.partial.is_some() || (a.session.is_some() && !a.chat.pending.is_empty()) {
        return Some(Stops::Answer);
    }
    building(a).and_then(build).or(works(a).then_some(Stops::Work))
}

/// The build that what is written belongs to: words for it go to its builder, not into the talk.
pub(crate) fn adds_to(a: &Agent) -> Option<u64> {
    match (a.composer.view.page, stops(a)) {
        (Page::Build(id), _) if a.mac_tells && a.session.is_some() && a.builds.job(id).is_some_and(|j| j.goes()) => Some(id),
        (_, Some(Stops::Build(id))) => Some(id),
        _ => None,
    }
}

/// What her ring becomes with it: an application, or the phone, whose system it changes.
pub(super) fn makes(app: bool) -> Made {
    if app { Made::App } else { Made::Phone }
}

/// The build `id`: what is done for it, what it asks, or how it ended and what one can answer. `alone`: it has the page for itself.
fn build<'a>(a: &'a Agent, id: u64, items: &mut Vec<Item<'a>>, now: Instant, alone: bool) {
    use crate::builds::Stage;
    let Some(job) = a.builds.job(id) else { return };
    let did = Did::Build(id);
    let key = |hit, text: &str, sign, main| (hit, text.to_string(), sign, main);
    let seen = show::there(a, job);
    let (how, keys) = match job.stage {
        _ if job.goes() && a.builds.waiting(now) => (Grows::Waits("Waiting for your Mac".into()), vec![]),
        _ if job.goes() => (Grows::Goes(job.doing().into()), vec![]),
        _ if job.waits => {
            let words = match (job.change.is_empty(), seen) {
                (true, true) => "It works on the test phone. Install it on yours?",
                (true, false) => "It is ready. Install it on your phone?",
                (false, _) => "It works on the test phone. Install it on yours? The phone restarts once.",
            };
            let second = if seen { key(Hit::See(id), "See it first", "", false) } else { key(Hit::Leave, "Not now", "", false) };
            let mut keys = vec![key(Hit::Allow(id), "Install", "get", true), second];
            // (on its own page, opened from the chats, one can also be rid of it)
            if alone && a.mac_tells {
                keys.push(key(Hit::Discard(id), "Delete it", "", false));
            }
            (Grows::Asks(words.into()), keys)
        }
        Stage::Installed if !job.change.is_empty() => {
            let words = "It is in your OS Store. Install it there, or publish it for everyone.";
            (Grows::There(None, words.into()), vec![key(Hit::ToStore(id), "Open the OS Store", "", true), key(Hit::ChangeIt(id), "Change something", "", false)])
        }
        Stage::Installed => {
            let name = a.app_of(job).unwrap_or_default();
            let sign = violet::shop::parts::of_app(&name, &job.title);
            // (the last of it comes in first, if one watches it)
            if a.composer.view.opens_yet(id, now) {
                (Grows::Comes(sign, Stage::Installing.doing().into()), vec![])
            } else {
                let open = (!name.is_empty()).then(|| key(Hit::Open(name), "Open", "", true));
                let look = (seen && !job.before.is_empty()).then(|| key(Hit::See(id), "See what changed", "", false));
                (Grows::There(Some(sign), is_there(a, &job.title)), open.into_iter().chain(look).chain([key(Hit::Different, "Change something", "", false)]).collect())
            }
        }
        Stage::Stopped => (Grows::Ends("Stopped. Nothing on your phone has changed.".into()), vec![key(Hit::Retry, "Build it after all", "", true), key(Hit::Leave, "Leave it", "", false)]),
        _ => (Grows::Ends(format!("That did not work. {} Your phone is as it was.", why(&job.why))), vec![key(Hit::Retry, "Try again", "", true), key(Hit::Leave, "Leave it", "", false)]),
    };
    let (what, share, worked) = (makes(job.change.is_empty()), job.grown(now), job.steps.total(now));
    let goes = job.goes();
    // (563: nothing is seen of it before the app is really being made. Until then she does something, as before every answer; and one that ended before that is only words)
    if !job.made && !goes && worked.as_secs() > 2 {
        items.push(Item::Worked(worked, did.clone()));
    }
    items.push(match alone {
        true if job.made || goes => {
            let steps = if goes { counted(&job.steps, (!a.mac_tells).then_some(3)) } else if worked.as_secs() > 2 { items::worked(worked) } else { String::new() };
            Item::Made { id, what, share: job.made.then_some(share), how, steps, did }
        }
        // (the last of it, on its way onto the phone, one sees: the flower gets whole, and is the app)
        false if goes && !(job.made && job.stage == Stage::Installing) => super::steps::line(a, id, how.words().to_string()),
        false if job.made => Item::Grows { id, what, share, how, hit: if goes { Hit::Build(id) } else { Hit::Steps(did) } },
        _ => {
            let ring = if matches!(how, Grows::Ends(_)) { Mode::Stopped } else if job.waits { Mode::Ask } else { Mode::Idle };
            Item::Its(how.words().to_string().into(), Some(ring))
        }
    });
    if !keys.is_empty() {
        items.push(Item::Keys(keys));
    }
}

/// What one hears of an app that was made and is there.
fn is_there(a: &Agent, title: &str) -> String {
    let changed = a.lines.iter().any(|l| l.0 && l.1.strip_prefix("Change ").is_some_and(|rest| rest.get(..title.len()).is_some_and(|t| t.eq_ignore_ascii_case(title))));
    if changed { format!("{title} is new") } else { format!("{title} is on Home") }
}
/// Why there is no app, for somebody who only wanted one. What the Mac says of its own insides says nothing to anybody.
fn why(said: &str) -> String {
    // (one that ended without handing an app over: what it said last stands behind that, and it may have asked for something)
    if let Some((_, last)) = said.split_once("save an app for delivery.") {
        return plain(last).unwrap_or("It ended without an app.".into());
    }
    let low = said.to_lowercase().replace('’', "'");
    match () {
        _ if low.contains("didn't return an app") => "It ended without an app.".into(),
        _ if low.contains("time limit") => "It took too long.".into(),
        _ => plain(said).unwrap_or("Your Mac can say why.".into()),
    }
}
/// These words as a sentence, if they are few and anybody understands them.
fn plain(said: &str) -> Option<String> {
    const OF_THE_MAC: [&str; 14] = ["{", "http", "error", "function", "reserved", "null", "exit code", "/", "`", "_", "workspace", "artifact", "builder", "compile"];
    let (said, low) = (said.trim(), said.to_lowercase());
    (!said.is_empty() && said.chars().count() <= 140 && !OF_THE_MAC.iter().any(|w| low.contains(w))).then(|| sentence(said))
}

/// Words that end as a sentence does.
fn sentence(text: &str) -> String {
    let text = text.trim();
    if text.ends_with(['.', '!', '?', '…']) { text.into() } else { format!("{text}.") }
}

/// How far an offer is that is being built or put on this phone. None: nobody has said yet that anything of it is there.
pub(crate) fn offer_far(o: &crate::StagedOffer) -> Option<f32> {
    (o.state != "building" || o.pct > 0).then_some(0.04 + f32::from(o.pct) / 100. * 0.86)
}

/// What is done for an offer now, while something is.
pub(crate) fn offer_doing(a: &Agent, o: &crate::StagedOffer) -> Option<String> {
    let live = matches!(o.state.as_str(), "building" | "installing" | "verifying" | "approving");
    live.then(|| match o.state.as_str() {
        "building" if a.session.is_none() => "Waiting for your Mac".into(),
        // (how far it is stands elsewhere: a step is not a new one with each per cent)
        _ if !o.summary.is_empty() => o.summary.split_whitespace().filter(|w| !w.ends_with('%')).collect::<Vec<_>>().join(" ").trim_end_matches(['.', '…', '·']).trim_end().into(),
        "building" => "Your Mac is building it".into(),
        "approving" => "Waiting for you to allow it".into(),
        "verifying" => "Checking it".into(),
        _ => "Installing it on your phone".into(),
    })
}

/// Something the Mac made and offers: what it is, and the question that nothing happens without.
fn offer<'a>(a: &'a Agent, o: &'a crate::StagedOffer, items: &mut Vec<Item<'a>>, now: Instant) {
    let key = |hit, text: &str, sign, main| (hit, text.to_string(), sign, main);
    let install = |word: &str| {
        let mut keys = vec![key(Hit::Install, word, "get", true)];
        if show::has(a, &o.picture) {
            keys.push(key(Hit::SeeOffer, "See it first", "", false));
        }
        if o.can_try {
            keys.push(key(Hit::TryIt, "Try it first", "", false));
        }
        keys.push(key(Hit::NotNow, "Not now", "", false));
        keys
    };
    let about = if o.summary.is_empty() { String::new() } else { format!("{} ", sentence(&o.summary)) };
    let (what, worked) = (makes(o.kind == "app"), a.offer_steps.total(now));
    let (words, keys) = match o.state.as_str() {
        "building" | "installing" | "verifying" | "approving" => {
            let doing = offer_doing(a, o).unwrap_or_default();
            let how = if o.state == "approving" || a.session.is_none() && o.state == "building" { Grows::Waits(doing) } else { Grows::Goes(doing) };
            items.push(Item::Made { id: 0, what, share: offer_far(o), how, steps: counted(&a.offer_steps, None), did: Did::Offer });
            // (nobody asked for it yet: it is on its way here all the same)
            let wanted = o.accepted || o.kind == "app" && o.state != "building";
            items.push(Item::Keys(if wanted { vec![key(Hit::NotNow, "Stop it", "stop", false)] } else { install("Install when it is ready") }));
            return;
        }
        "failed" => (format!("That did not work. {about}Your phone is as it was."), vec![key(Hit::Install, "Try again", "", true), key(Hit::NotNow, "Leave it", "", false)]),
        "restart_ready" => ("It is in its place. The next start of your phone runs it.".into(), vec![key(Hit::Restart, "Restart now", "turn", true), key(Hit::Back, "Later", "", false)]),
        // (only Home and Settings may keep it for good: the runtime's `update keep`)
        "trying" => (format!("It is here until you restart. {about}The card on your home screen keeps it."), vec![key(Hit::Restart, "Go back now", "turn", false)]),
        "rolled_back" | "went_back" => (about.trim().to_string(), vec![key(Hit::NotNow, "All right", "", true)]),
        "unreachable" => ("This system cannot reach your Mac. Settings can bring back the one from before. Your files stay.".into(), vec![key(Hit::Settings, "Open Settings", "", true), key(Hit::NotNow, "Keep it", "", false)]),
        _ if o.raw_kind == "os_full" => (format!("{about}{} builds it and sends it here. Then you allow it on this phone. Your files stay.", a.mac_name_first()), install("Install")),
        _ if o.kind == "os" => (format!("{about}It changes how your phone works. Install it? Settings takes it off again."), install("Install")),
        _ => (format!("{about}It is ready on {}. Install it on your phone?", a.mac_name()), install("Install")),
    };
    // (what was put together there stands as it ended: in its place, or as far as it had come)
    let ended = match o.state.as_str() {
        "restart_ready" => Some((1., Grows::There(None, words.clone()))),
        "failed" if !a.offer_steps.is_empty() || a.composer.view.saw(0) => Some((offer_far(o).unwrap_or(0.), Grows::Ends(words.clone()))),
        _ => None,
    };
    let worked = (worked.as_secs() > 2).then_some(worked);
    match ended {
        Some((share, how)) => items.push(Item::Made { id: 0, what, share: Some(share), how, steps: worked.map_or(String::new(), items::worked), did: Did::Offer }),
        None => {
            items.extend(worked.map(|worked| Item::Worked(worked, Did::Offer)));
            let ring = match o.state.as_str() {
                "ready" => Mode::Ask,
                "failed" | "rolled_back" | "unreachable" => Mode::Stopped,
                _ => Mode::Idle,
            };
            items.push(Item::Its(words.into(), Some(ring)));
        }
    }
    items.push(Item::Keys(keys));
}

/// A line of the talk: your words, a mission, or its own.
fn said_line<'a>(a: &'a Agent, you: bool, text: &'a str, now_building: Option<u64>) -> Item<'a> {
    if !you {
        return Item::Its(text.into(), None);
    }
    match MissionCard::from_brief(text) {
        Some(card) => {
            let status = if now_building == Some(card.number) { format!("Mission {}", card.number) } else { card.status(a, false, false).to_string() };
            Item::Mission(card.title, status)
        }
        None => {
            let of = crate::wish::stands(text).and_then(|(title, wish)| Some((a.composer.view.apps.iter().find(|app| app.title.eq_ignore_ascii_case(title))?, title, wish)));
            of.map_or(Item::You(text), |(app, title, wish)| Item::Wish { name: &app.name, sign: &app.sign, title, wish })
        }
    }
}

/// What stands in place of an answer: why there is none yet. The first word stands under what one wrote, while that waits.
pub(super) fn notice(a: &Agent, now: Instant) -> Option<(&'static str, std::borrow::Cow<'static, str>)> {
    let waiting = !a.chat.pending.is_empty();
    if waiting && a.session.is_none() {
        let why = if a.relay_shown() { "Your Mac is asleep or off. What you write here goes to it as soon as it wakes." } else { "Your phone is not online. What you write here goes to your Mac as soon as it is." };
        return Some(("Waits for your Mac", why.into()));
    }
    if waiting && !a.typed_status_supported && a.mac_said_hello {
        return Some(("Not sent yet", "Violet Agent on your Mac is too old to take this. Update it, and it goes there by itself.".into()));
    }
    if waiting && a.composer.view.waits.stuck(now) {
        return Some(("Not sent yet", "Your Mac does not answer. It goes there as soon as it does.".into()));
    }
    (a.partial.is_none() && !a.chat.error.is_empty()).then(|| ("", sentence(&a.chat.error).into()))
}

pub(super) fn what<'a>(a: &'a Agent, scene: &Scene, now: Instant) -> What<'a> {
    let v = &a.composer.view;
    let mut items: Vec<Item> = Vec::new();
    let field = |hint, go, choice| compose::Field { hint, go, choice, about: None };
    // what one writes while something goes on is for that, at once or after it
    let stop = stops_on(a, if let Scene::Build(id) = scene { Page::Build(*id) } else { Page::Talk });
    let going_on = |stop: Option<Stops>| field("Add something", if stop.is_some() { GoKey::Stop } else { GoKey::Talk }, a.mac_tells && matches!(stop, Some(Stops::Answer | Stops::Build(_))));
    match scene {
        Scene::Wish => {
            let about = v.about.as_ref();
            return What { title: String::new(), items, field: compose::Field { about, ..field(about.map_or("", About::hint), GoKey::Talk, false) } };
        }
        Scene::Build(id) => {
            build(a, *id, &mut items, now, true);
            let goes = a.builds.job(*id).is_some_and(|j| j.goes());
            let title = a.builds.job(*id).filter(|_| !goes).map_or(String::new(), |j| j.title.clone());
            return What { title, items, field: if goes { going_on(stop) } else { field("Ask Violet", GoKey::Talk, false) } };
        }
        Scene::Offer => {
            let Some(o) = a.staged_offer.as_ref() else { return What { title: String::new(), items, field: field("Ask Violet", GoKey::Talk, false) } };
            offer(a, o, &mut items, now);
            let title = if offer_doing(a, o).is_some() { String::new() } else { o.title.clone() };
            return What { title, items, field: field("Ask Violet", GoKey::Talk, false) };
        }
        Scene::Old(id) => {
            if let Some(kept) = a.chats.find(id) {
                for (n, (you, text)) in kept.lines.iter().enumerate() {
                    items.push(said_line(a, *you, text, None));
                    if !you && n + 1 == kept.lines.len() {
                        items.push(Item::Acts(text, false, aloud(a)));
                    }
                }
                items.push(Item::Note("Write here, and it goes on as a new chat."));
                let title = kept.title.clone();
                crown(&mut items, Mode::Idle);
                return What { title, items, field: field("Go on from here", GoKey::Talk, false) };
            }
        }
        _ => {}
    }
    let going = building(a);
    let waits = waiting_build(a);
    let ended = match &v.outcome {
        Some(Outcome::Build(id)) if a.builds.job(*id).is_some_and(|j| !j.live()) => Some(*id),
        _ => None,
    };
    // (what is said after an answer that is still coming waits for it)
    let there = a.lines.len() - v.unread.get().min(a.lines.len());
    let comes = v.coming.borrow().is_some();
    // (asked for twice, it is the second one that is being built; one from a plan stands under the yes to it)
    let asked = going.and_then(|id| a.lines.iter().rposition(|l| mission(l) == Some(id)).or(a.lines.iter().rposition(|l| l.0 && l.1 == YES)));
    for (n, (you, text)) in a.lines.iter().enumerate().take(there + 1) {
        if !you {
            if let Some((_, steps)) = a.worked.iter().rev().find(|w| w.0 == *text) {
                items.push(Item::Worked(steps.total(now), Did::For(text.clone())));
            }
        }
        items.push(said_line(a, *you, text, going.or(ended)));
        // (every answer can be copied and read out: the newest one has its signs below, when it is all there, and one further up where it is touched)
        if let Some(id) = going.filter(|_| asked == Some(n)) {
            build(a, id, &mut items, now, false);
        }
    }
    let speaking = a.speaking || a.activity == Activity::Speaking;
    if comes && there < a.lines.len() {
        crown(&mut items, Mode::Speak);
    } else if let Some((under, why)) = notice(a, now) {
        if !under.is_empty() {
            items.push(Item::Waits(under));
        }
        // (what waits for the Mac is not lost: only what went wrong falls apart)
        items.push(Item::Its(why, Some(if comes { Mode::Speak } else if under.is_empty() { Mode::Stopped } else { Mode::Idle })));
        if under.is_empty() {
            items.push(Item::Acts(&a.chat.error, a.lines.iter().any(|l| l.0), false));
            // (it asks for another model: the list of them is one touch away)
            if crate::models::refused(&a.chat.error).is_some() && a.models.stuck() {
                items.push(Item::Keys(vec![(Hit::Pick, "Choose another model".into(), "", true)]));
            }
        }
    } else if let Some(words) = a.partial.as_deref() {
        items.push(Item::Its(words.into(), Some(Mode::Speak)));
    } else if a.answering() || a.works {
        items.push(Item::Thinks(a.work.doing().map(Into::into), Hit::Steps(Did::Now)));
    } else if let Some(id) = waits.filter(|id| !v.left.contains(id)).or(ended) {
        build(a, id, &mut items, now, false);
    } else if let Some(plan) = a.chat.plan.as_ref().filter(|p| p.built && a.builds.job(p.id).is_none() && a.session.is_some() && a.lines.last().is_some_and(|l| l.1 == YES)) {
        // (said yes to, and the Mac's list has not come yet)
        items.push(super::steps::line(a, plan.id, "Starting".into()));
    } else if plan(a).is_some() {
        crown(&mut items, Mode::Ask);
        items.push(Item::Keys(vec![(Hit::BuildIt, YES.into(), "", true), (Hit::Differently, "Change something".into(), "", false)]));
    } else if works(a) {
        // (while she answers something else meanwhile, it goes on)
        let comes = a.install.is_some();
        let doing = if comes { crate::builds::Stage::Installing.doing() } else { a.making.doing().unwrap_or(crate::builds::Stage::Building.doing()) };
        // (nobody has said yet what it will be called)
        items.push(if comes { Item::Grows { id: u64::MAX, what: Made::App, share: 0.88, how: Grows::Goes(doing.into()), hit: Hit::Steps(Did::Now) } } else { super::steps::line(a, u64::MAX, doing.into()) });
    } else {
        crown(&mut items, if speaking { Mode::Speak } else if a.reads_along() && !a.muted { Mode::Listen } else { Mode::Idle });
        if going.is_none() {
            if let Some((_, text)) = a.lines.last().filter(|l| !l.0 && !(speaking && a.saying.is_none())) {
                items.push(Item::Acts(text, a.lines.iter().any(|l| l.0), aloud(a)));
            }
        }
        if let Some(Outcome::App(name, title)) = &v.outcome {
            let sign = violet::shop::parts::of_app(name, title);
            let opens = v.opens_yet(u64::MAX, now);
            let how = if opens { Grows::Comes(sign, crate::builds::Stage::Installing.doing().into()) } else { Grows::There(Some(sign), is_there(a, title)) };
            items.push(Item::Grows { id: u64::MAX, what: Made::App, share: 1., how, hit: Hit::Open(name.clone()) });
            if opens {
                one_ring(&mut items);
                return What { title: a.chat.title(&a.lines), items, field: field("Ask Violet", GoKey::Talk, false) };
            }
            items.push(Item::Keys(vec![(Hit::Open(name.clone()), "Open".into(), "", true), (Hit::Different, "Change something".into(), "", false)]));
        }
    }
    one_ring(&mut items);
    let field = match () {
        _ if stop.is_some() || going.is_some() => going_on(stop),
        _ if a.stopped => field("What instead?", GoKey::Talk, false),
        _ if plan(a).is_some() => field("What should be different?", GoKey::Talk, false),
        _ => field("Ask Violet", GoKey::Talk, false),
    };
    let title = if a.lines.iter().any(|l| l.0) { a.chat.title(&a.lines) } else { String::new() };
    What { title, items, field }
}

/// Nothing was said and nothing goes on: the first page.
pub(super) fn bare(a: &Agent, now: Instant) -> bool {
    a.lines.is_empty() && what(a, &Scene::Talk, now).items.is_empty()
}

/// An answer can be read out. (A Mac from before it cannot: there is no key that only looks like it.)
fn aloud(a: &Agent) -> bool {
    a.mac_tells || a.session.is_none()
}

/// There is one ring, over the newest thing of its own.
fn one_ring(items: &mut [Item]) {
    let mut there = false;
    for item in items.iter_mut().rev() {
        match item {
            Item::Thinks(..) | Item::Works { .. } => there = true,
            Item::Its(_, ring) if ring.is_some() => {
                if std::mem::replace(&mut there, true) {
                    *ring = None;
                }
            }
            // (what grows there needs no ring)
            Item::Grows { .. } => there = true,
            _ => {}
        }
    }
}

/// The ring stands over the newest of its words.
fn crown(items: &mut [Item], mode: Mode) {
    if let Some(Item::Its(_, ring)) = items.iter_mut().rev().find(|i| matches!(i, Item::Its(..))) {
        *ring = Some(mode);
    }
}

pub fn page(p: &mut Pen, a: &Agent, scene: &Scene) {
    let (edit, v) = (&a.composer, &a.composer.view);
    let up = edit.keyboard_at(p.now);
    let here = *scene == Scene::Talk;
    // (one that was begun with the power key is read along here instead)
    let voice = v.slide(&v.voice, here && a.home_session && !edit.typing && !v.reads && !v.behind_talk.get(), p.now);
    // (the page gets darker and lighter with the list that comes out of the field's key: they are on one spring)
    let lists = menus::lists(v.menu) || v.menu == Menu::None && menus::lists(v.menu_was.get()) && v.float.is_none();
    let veil = if lists {
        let far = v.list_goes(v.menu != Menu::None, p.now);
        v.veil.set(motion::Slide::at(far));
        far
    } else {
        v.slide(&v.veil, v.over(), p.now)
    };
    let What { title, items, mut field } = what(a, scene, p.now);
    let comes = v.coming.borrow().as_ref().filter(|_| here).and_then(|_| items.iter().rposition(|i| matches!(i, Item::Its(..))));
    // (a step that asks for something is the first page with another question)
    let step = v.about.as_ref().filter(|_| *scene == Scene::Wish);
    let empty = (here || step.is_some()) && items.is_empty();
    let floor = compose::floor(up);
    let left = v.left_step.borrow();
    if let Some(about) = left.as_ref().filter(|_| v.past_chat.get()) {
        (field.about, field.hint) = (Some(about), about.hint());
    }
    let high = compose::height(p, a, field.choice, field.about.is_some());
    // (the bar one talks with reaches a little higher)
    v.field_top.set((floor - high).min(if voice > 0. { bar::TOP } else { 800. }));
    let (mode, level) = state(a);
    // (opened out of the black: the ring first, softly where it stands)
    let rest = v.opens.get().far(p.now).map_or(1., |o| o.1);
    // (the one is gone before the other comes)
    let (chat, talks) = bar::shares(voice);
    if !v.voice.get().opens() || !v.voice.get().moving() {
        v.past_chat.set(false);
    }
    let chat = if v.past_chat.get() { 0. } else { chat };
    // (the chat comes back after one talked: it is there as it stands by now, with what was said, and only gets its light. The large ring has gone by then)
    let settled = v.settled.get();
    if p.whole && chat > 0. && !v.chat_there.get() {
        v.settled.set(false);
        v.glow.borrow_mut().was.take_if(|w| w.0 == Spot::Talk);
    }
    // (what is written goes first: the key sends it)
    if compose::has_words(a) || v.picture.is_some() {
        field.go = GoKey::Send;
    }
    let bar_at_foot = |p: &mut Pen| p.faded(rest, |p| bar::foot(p, a, floor, &field, voice));
    // under a menu the field stands out: one goes on writing in it. (Not under the list that lies over it, or what floats over all of it)
    let covered = lists || v.float.is_some() || v.float_in.get().value() > 0.004;
    // (the first keys begin 12 under the field)
    p.behind(veil, if up > 0. { floor + 6. } else { 800. }, |p| {
        p.faded(chat, |p| {
            if empty {
                hello(p, up, step, floor - high, a.reads_along());
            } else {
                talk(p, a, &title, items, floor - high, up, level, comes, here);
            }
            bar(p, a, scene, empty);
        });
        v.settled.set(settled);
        if p.whole {
            v.chat_there.set(chat > 0.);
        }
        if empty {
            let at = mixed(mixed(HOME, TYPING, up), TALKING, voice);
            ring(p, Spot::First, at.0, at.1, at.2, mode, level);
            // (her ring is touched, and she listens)
            if voice < 0.5 && here {
                p.hit(Hit::Orb, at.0, at.1, at.2, at.2);
            }
        } else if talks > 0. {
            // (464: "I rather have the larger agent ring appear smoothly, instead of moving". The one over her words has gone with them by now)
            let side = TALKING.2 * (OPENS_FROM + (1. - OPENS_FROM) * talks);
            let by = (TALKING.2 - side) / 2.;
            p.faded(talks, |p| ring(p, Spot::Talk, TALKING.0 + by, TALKING.1 + by, side, mode, level));
        }
        p.faded(talks * rest, |p| talking(p, a));
        // (the keyboard's black ground reaches a little over its keys: what one writes stands on it)
        compose::keyboard(p, a, &edit.keys, up);
        if covered {
            bar_at_foot(p);
        }
    });
    // (a menu comes up from behind the field: nothing that is written there is ever covered)
    p.faded(chat, |p| menus::draw(p, a, floor));
    if !covered {
        bar_at_foot(p);
    }
    p.faded(chat, |p| {
        if v.menu != Menu::None {
            p.hit(Hit::Beside, 0., floor - high, 360., high);
        }
        menus::listed(p, a, floor);
        noted(p, a, floor - high);
    });
    compose::preview(p, a, &edit.keys, up);
    float(p, a, Some(floor));
}

/// Words for a moment over the field, whose upper edge is `bar`: they go by themselves after a while. They stand in a box of their own, over what is said there: as wide as they are, 20 beside
/// and 10 over and under them, all of the sentence, in two lines where one is not enough.
const NOTED: f32 = 6.;
const NOTE_IN: (f32, f32) = (20., 10.);
fn noted(p: &mut Pen, a: &Agent, bar: f32) {
    let text = &a.composer.message;
    let mut was = p.view.noted.borrow_mut();
    if text.is_empty() {
        *was = None;
        return;
    }
    if was.as_ref().is_none_or(|w| w.0 != *text) {
        *was = Some((text.clone(), p.now));
    }
    let age = was.as_ref().map_or(0., |w| p.now.saturating_duration_since(w.1).as_secs_f32());
    drop(was);
    if age < NOTED + 0.3 {
        let style = super::pen::small();
        let rows = super::pen::even(p.f, style, text, 360. - 2. * EDGE - 2. * NOTE_IN.0);
        let wide = rows.iter().map(|r| p.width(style, r)).fold(0., f32::max);
        let (w, h) = ((wide + 2. * NOTE_IN.0).ceil(), style.line * rows.len() as f32 + 2. * NOTE_IN.1);
        let (x, y) = (fp::snap((360. - w) / 2.), bar - 2. * GAP - h);
        // (it is there softly, and goes softly)
        p.faded((age / 0.2).min(1.) * (1. - (age - NOTED).max(0.) / 0.3), |p| {
            p.round(x, y, w, h, NOTE_IN.0, KEY);
            p.on(KEY, |p| {
                for (i, row) in rows.iter().enumerate() {
                    p.middle(style, row, x, x + w, y + NOTE_IN.1 + style.line * i as f32, INK);
                }
            });
        });
        p.lives(x, y, w, h, if (0.2..NOTED).contains(&age) { 100 } else { 16 });
    }
}

fn mixed(a: (f32, f32, f32), b: (f32, f32, f32), k: f32) -> (f32, f32, f32) {
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k)
}

/// The keys of the head: the chats, or the way back; and the way to the Mac with a point that says whether it is there, or a new
/// chat where one has begun. What scrolls runs free under them.
fn bar(p: &mut Pen, a: &Agent, scene: &Scene, empty: bool) {
    if *scene == Scene::Talk {
        p.disc(Hit::Chats, "chats", 20., HEADS[0], HEAD_TOP);
    } else {
        p.disc(Hit::Back, "left", 20., HEADS[0], HEAD_TOP);
    }
    if *scene == Scene::Wish {
        return;
    }
    if !empty {
        return p.disc(Hit::New, "new", 20., HEADS[1], HEAD_TOP);
    }
    p.disc(Hit::Mac, "qr", 20., HEADS[1], HEAD_TOP);
    p.circle(341.5, HEAD_TOP + 6.5, 4.5, if a.session.is_some() { WHITE } else { HINT });
}

/// The first page: the question, and what one could begin with. A step asks its own question, and nothing else stands there: the field, which begins at `top`, says how an answer can
/// begin. (27 December, the owner: "remove these tea timer etc. prompts".)
fn hello(p: &mut Pen, up: f32, step: Option<&About>, top: f32, talks: bool) {
    let v = p.view;
    // (one who talks already is not asked what to make)
    let asks = v.slide(&v.greets, !talks, p.now);
    // (a long text in the field takes their place)
    let long = v.field.borrow().lines.value - 2.;
    let there = if step.is_some() { ((top - ASKED.1 - 38.) / 16.).clamp(0., 1.) } else { 1. };
    p.faded(there * asks, |p| p.moved((ASKED.1 - ASKED.0) * up, |p| p.middle(thin(), step.map_or(QUESTION, About::asks), 12., 348., ASKED.0, INK)));
    if step.is_some() {
        return;
    }
    p.faded((1. - (up * 2.).max(long).clamp(0., 1.)) * asks, |p| {
        for (i, (sign, text)) in TIPS.iter().enumerate() {
            let y = TIPS_TOP + 44. * i as f32;
            let tone = p.tone(&Hit::Tip(i), (0., y, 360., 44.));
            let c = violet::mix(SOFT, WHITE, tone) | 0xff00_0000;
            p.sign(sign, 24., y + 12., 20., 1.6, c);
            p.text(super::pen::small(), text, 58., y + 12., c);
            p.hit(Hit::Tip(i), 0., y, 360., 44.);
        }
    });
}

/// What was said and what goes on, its name over it. The field begins at `bar`.
#[allow(clippy::too_many_arguments)]
fn talk<'a>(p: &mut Pen, a: &'a Agent, title: &str, items: Vec<Item<'a>>, bar: f32, up: f32, level: f32, coming: Option<usize>, here: bool) {
    let (edit, v) = (&a.composer, &a.composer.view);
    let small = v.slide(&v.small, edit.typing, p.now);
    let room = (bar - OVER - TOP).max(1.);
    // (what one can do with an answer comes after its last word; as one begins, nothing stands there)
    if coming.is_some() {
        v.after.set(motion::Slide::at(0.));
    }
    let after = v.slide(&v.after, coming.is_none(), p.now);
    let (all, total) = placed(p, items, room, up, small, coming, after);
    let is: Vec<Stood> = all.iter().enumerate().map(|(n, i)| Stood { key: i.item.key(coming == Some(n)), y: i.y, yours: i.item.yours() }).collect();
    let news = if p.whole { News::of(&v.talked.borrow(), &is) } else { News::default() };
    let most = (total - room).max(0.);
    v.fills.set(most > 0.);
    // (where it will rest: without the room that a ring has left behind, which goes by itself)
    let rest = (total - all.iter().find_map(|i| i.closes()).unwrap_or(0.) - room).max(0.);
    let mut log = edit.log.borrow_mut();
    if news.yours {
        // (on a page one comes to it stands there with the rest)
        let own = is.iter().rev().find(|s| s.yours).filter(|_| v.settled.get());
        v.came.set(own.map(|s| (s.key, p.now)));
        log.at_end = true;
    }
    let on_it = v.finger.as_ref().filter(|f| f.rolls == Some(Roll::Talk));
    let held = on_it.is_some_and(|f| f.rolling);
    // (what went at the top moves nothing of what one sees, wherever one reads)
    if news.gone > 0. {
        log.scroll.shifts(-news.gone);
    }
    let stands = log.scroll.offset();
    log.scroll.resize(room, most);
    let mut lift = v.lift.get();
    if log.scroll.moving() {
        lift.set(0.);
        log.scroll.step(p.now);
    } else if held || !log.at_end {
        lift.set(0.);
    } else {
        // (a page that is full does not jump by what is new in it: from where it stands it goes to where it will rest, in one movement and not past that. What grows by itself lifts it as it
        // grows, from the first of it on. A finger on it holds it where it is)
        if news.any && (rest - stands - lift.value).abs() > AT_ONCE && v.settled.get() && !motion::reduced() {
            let (far, speed) = (rest - stands, lift.velocity);
            let fastest = std::f32::consts::TAU / super::items::LIFT.response * far.abs();
            lift.set(far);
            lift.aim_at(0., p.now);
            lift.velocity = speed.clamp(-fastest, fastest);
        }
        if on_it.is_none() {
            lift.advance_evenly(p.now, &super::items::LIFT, motion::EVENLY);
        }
        log.scroll.set(rest - lift.value);
    }
    v.lift.set(lift);
    if p.whole {
        *v.talked.borrow_mut() = is;
        if !held && !log.scroll.moving() {
            log.at_end = log.scroll.offset() >= rest - lift.value - 0.5;
        }
    }
    let off = fp::snap(log.scroll.offset());
    drop(log);
    let came = v.came.get().and_then(|(key, at)| Some((all.iter().rposition(|i| i.item.yours() && i.item.key(false) == key)?, at)));
    // the ring stands over the newest words
    let mut from = None;
    p.scrolls(off, Some(Foot { bar, left: most - off, keys: up }), |p| {
        if !title.is_empty() {
            p.title(title);
        }
        for (n, it) in all.iter().enumerate() {
            let mut y = TOP + it.y;
            if p.away(0., y - 40., 360., it.h + 80.) {
                continue;
            }
            let mut seen = 1.;
            if let Some((_, at)) = came.filter(|c| c.0 == n) {
                let t = p.now.saturating_duration_since(at).as_secs_f32();
                (y, seen) = (y + motion::left(t, &COMES_UP, 18.), comes(t));
            }
            if matches!(it.item, Item::Its(_, Some(_)) | Item::Thinks(..) | Item::Works { .. }) {
                from = Some(y - off);
            }
            // (the ring that goes out over these words stays over them, wherever they go meanwhile: they never slide into it)
            if it.closes().is_some() {
                if let Some((place, _)) = v.glow.borrow_mut().out.as_mut().filter(|o| o.0.2 > 0.) {
                    place.1 = fp::snap(y + it.words() - super::items::UNDER - RING / 2.) + p.down;
                }
            }
            // (her ring is her: touched it listens, over her words as on the first page. While she thinks a touch on it says what she does)
            if here && matches!(it.item, Item::Its(_, Some(_))) {
                p.hit(Hit::Orb, RING_X + RING / 2. - 22., y + RING / 2. - 22., 44., 44.);
            }
            p.faded(seen, |p| draw_item(p, it, y, level, small, true, a.saying.as_deref()));
        }
        // the signs of one further up, over all of that: it was touched, or it is being read out
        let of = v.signs_of.borrow().clone();
        let out = v.slide(&v.signs_in, v.signs_out && !edit.typing, p.now);
        for (n, it) in all.iter().enumerate() {
            let Item::Its(text, _) = &it.item else { continue };
            let own = all.get(n + 1).is_some_and(|next| matches!(next.item, Item::Acts(..)));
            let k = if a.saying.as_deref() == Some(&**text) { 1. } else if of.as_deref() == Some(&**text) { out } else { 0. };
            if k > 0. && !own {
                super::items::signs_over(p, text, aloud(a), TOP + it.y + it.h, k, a.saying.as_deref());
            }
        }
    });
    if from.is_none() {
        ring_goes(p);
    }
    p.rolls(Roll::Talk, 0., HEAD_END, 360., 800. - HEAD_END);
    if p.whole {
        v.stood.set(from);
    }
}

/// A line that comes gets its light and goes up to its place as one.
const COMES_UP: fp::tokens::Spring = fp::spring::spring(0.34, 1.);

/// How far something new has come after `t` seconds.
pub(super) fn comes(t: f32) -> f32 {
    if motion::reduced() { 1. } else { motion::cubic_bezier(0.2, 0.9, 0.25, 1., t / COMES) }
}

/// Talking: what is said under the ring, and the yes to what was proposed. (The bar at the foot is the field, turned into it: `bar::foot`.)
fn talking(p: &mut Pen, a: &Agent) {
    let v = p.view;
    {
        let speaks = v.speaks.borrow();
        if let Some(words) = &speaks.words {
            let ink = if speaks.who == Who::Phone { SOFT } else { WHITE };
            if Speaks::centred() {
                words.draw(p.cv, p.f, SAID.0, SAID_MIDDLE + p.down, ink, p.seen);
            } else {
                let up = words.up();
                let soft = fp::edges::Page::new().head_ends(SAID.1, up).on(BLACK).under(p.cv);
                let top = SAID.1 - if up > 0. { 0. } else { SAID_SOFT };
                p.within((0., top, 360., 800. - top), |p| words.draw(p.cv, p.f, SAID.0, SAID.1 + p.down, ink, p.seen));
                soft.lay(p.cv);
            }
        }
        if let Some((x, y, w, h)) = speaks.stirs().filter(|_| v.stirs.get() & WORDS != 0) {
            p.lives(x, y, w, h, 0);
        }
    }
    // ---- what it proposed is said yes to by voice as well as here
    let asks = v.slide(&v.yes, plan(a).is_some(), p.now);
    p.faded(asks, |p| {
        let w = p.width(word(), YES) + 64.;
        let x = (360. - w) / 2.;
        let how = p.feels(&Hit::BuildIt, (x, YES_TOP, w, ANSWER_H));
        let at = how.rect(x, YES_TOP, w, ANSWER_H);
        p.blob(at, at.3 / 2., lit(WHITE, how.tone));
        p.middle(word(), YES, x, x + w, YES_TOP + 18., BLACK);
        p.hit(Hit::BuildIt, x, YES_TOP, w, ANSWER_H);
    });
}

/// The steps that were asked for.
pub(super) fn steps_of<'a>(a: &'a Agent, did: &Did) -> Option<&'a Steps> {
    match did {
        Did::Now if works(a) => Some(&a.making),
        Did::Now => Some(&a.work),
        Did::Build(id) => a.builds.job(*id).map(|j| &j.steps),
        Did::Offer => Some(&a.offer_steps),
        Did::For(text) => a.worked.iter().rev().find(|w| w.0 == *text).map(|w| &w.1),
    }
}

/// What floats over the page: it comes out of what was touched and goes back into it, 8 from the sides and below. `floor`:
/// where the field ends, on a page that has one.
pub fn float(p: &mut Pen, a: &Agent, floor: Option<f32>) {
    let v = p.view;
    // (who answers from now on is chosen: that box goes back as fast as the list it came from would)
    let chosen = v.float.is_none() && matches!(*v.float_was.borrow(), Some(Float::Use(_)));
    let open = v.slide_at(&v.float_in, if chosen { menus::GOES } else { 1. }, v.float.is_some(), p.now);
    if v.float.is_some() {
        v.float_was.replace(v.float.clone());
        p.hit(Hit::Beside, 0., 0., 360., 800.);
    }
    if open <= 0.002 {
        return;
    }
    let Some(what) = v.float_was.borrow().clone() else { return };
    // (one that goes takes no touch)
    let whole = p.whole;
    p.whole &= v.float.is_some();
    match what {
        Float::Steps(did) => steps(p, a, &did, open),
        Float::Unpair => {
            asks(p, open, "Unpair this Mac?", &format!("Your phone forgets {}. You can pair it again.", a.mac_name()), ("Unpair", "Cancel"));
        }
        Float::Use(choice) => {
            // (it came out of the list, which is gone: it goes back into the key the list came from, as wide as that is with its new name)
            if let Some(floor) = floor.filter(|_| open > 0.99 || v.float.is_none() && v.touched.get().is_some_and(|t| t.said)) {
                v.touched.set(Some(compose::pill(p, floor)));
            }
            let who = crate::models::label(&choice.who);
            // (what it says stays as it is while it goes, too)
            asks(p, open, &format!("Switch to {who}?"), crate::models::about(&choice.who).unwrap_or(""), ("Switch", "Not now"));
        }
    }
    p.whole = whole;
}

/// The box of a pop-up `h` high, as far open as it is, and what stands in it.
fn pops(p: &mut Pen, open: f32, h: f32, inside: impl FnOnce(&mut Pen, f32)) {
    use fp::studio::{POP_CORNER, POP_IN};
    let to = (POP_IN, 800. - POP_IN - h, 344., h);
    let from = p.view.touched.get().unwrap_or(menus::Out { at: (POP_IN, 800., 344., h), corner: POP_CORNER, fill: BOX, said: false });
    menus::grown(p, open, from, to, POP_CORNER, BOX, |p| {
        p.hit(Hit::Nothing, to.0, to.1, to.2, to.3);
        inside(p, to.1)
    });
}

/// A question with two keys, floating.
fn asks(p: &mut Pen, open: f32, title: &str, about: &str, (yes, no): (&str, &str)) {
    use fp::studio::{POP_IN, POP_KEY_CORNER};
    let lines = even(p.f, super::pen::small(), about, 280.);
    let h = 28. + 22. + 4. + 20. * lines.len() as f32 + 24. + 2. * KEY_H + GAP + POP_IN;
    pops(p, open, h, |p, top| {
        p.middle(name(), title, 32., 328., top + 28., INK);
        for (i, line) in lines.iter().enumerate() {
            p.middle(super::pen::small(), line, 32., 328., top + 54. + 20. * i as f32, SOFT);
        }
        let y = top + h - POP_IN - 2. * KEY_H - GAP;
        p.key(Hit::Yes, yes, "", true, 2. * POP_IN, y, 328., POP_KEY_CORNER);
        p.key(Hit::No, no, "", false, 2. * POP_IN, y + KEY_H + GAP, 328., POP_KEY_CORNER);
    });
}

/// The words of a step begin 16 after its sign, which is 18 across.
const STEP: f32 = COLUMN + 18. + 16.;
/// What it did, step by step, with the time each took.
fn steps(p: &mut Pen, a: &Agent, did: &Did, open: f32) {
    let Some(steps) = steps_of(a, did) else { return };
    let all: Vec<(String, Duration, bool)> = steps.rows(p.now).map(|(t, d, done)| (t.to_string(), d, done)).collect();
    // the lines of the newest step that changed some: a box under it, for one step only
    let changed = (0..all.len()).rev().find(|&i| !steps.lines(i).is_empty());
    let lines = changed.map_or(&[][..], |i| steps.lines(i));
    let boxed = if lines.is_empty() { 0. } else { 28. + 18. * lines.len() as f32 + 12. };
    // (as many of them as fit; of more, the last ones are what one wants to know)
    let most = ((44. * 10. - boxed) / 44.) as usize;
    let skip = all.len().saturating_sub(most).min(changed.unwrap_or(usize::MAX));
    let rows = &all[skip..];
    let going = rows.last().is_some_and(|r| !r.2);
    let next = match did {
        Did::Build(id) if going => a.builds.job(*id).filter(|j| j.stage != crate::builds::Stage::Installing).map(|_| "Install it on your phone"),
        _ => None,
    };
    let count = rows.len() + usize::from(next.is_some());
    // (24 over the head and under the last step, by what one sees of the words)
    let h = 20. + 22. + 10. + 44. * count.max(1) as f32 + boxed + 6.;
    pops(p, open, h, |p, top| {
        p.text(name(), "What it did", COLUMN, top + 20., INK);
        let first = top + 52.;
        if rows.is_empty() {
            p.text(super::pen::small(), "Nothing yet.", COLUMN, first + 12., SOFT);
        }
        let under = |i: usize| if changed.is_some_and(|c| c < i + skip) { boxed } else { 0. };
        for (i, (text, took, done)) in rows.iter().enumerate() {
            let y = first + 44. * i as f32 + under(i);
            if changed == Some(i + skip) {
                p.soft(STEP, y + 46., COLUMN_END - STEP, boxed - 12., 12., BLACK);
                let mono = fp::Style { mono: true, size: 11., line: 18., weight: 400, tracking_em: 0., uppercase: false };
                p.within((STEP, y + 46., COLUMN_END - STEP, boxed - 12.), |p| {
                    for (n, line) in lines.iter().enumerate() {
                        p.text(mono, line, STEP + 16., y + 60. + 18. * n as f32, SOFT);
                    }
                });
            }
            if *done {
                p.sign("check", COLUMN - 1., y + 13., 18., 1.8, INK);
            } else {
                turning(p, COLUMN - 1., y + 13., 18., INK);
                p.lives(250., y + 12., 84., 20., 1000);
            }
            let w = p.end(super::pen::small(), &crate::work::took(*took, !done), COLUMN_END, y + 12., SOFT);
            p.line(super::pen::small(), text, STEP, y + 12., COLUMN_END - w - 12. - STEP, INK);
        }
        if let Some(next) = next {
            let y = first + 44. * rows.len() as f32 + under(rows.len());
            p.circle(COLUMN + 8., y + 22., 3., HINT);
            p.text(super::pen::small(), next, STEP, y + 12., HINT);
        }
    });
}

/// What the ring does, and how loud the voice in it is.
pub(super) fn state(a: &Agent) -> (Mode, f32) {
    if a.speaking || a.activity == Activity::Speaking {
        (Mode::Speak, a.out_level)
    } else if a.answering() {
        (Mode::Think, 0.)
    } else if a.home_session && !a.muted || a.composer.dictation.as_ref().is_some_and(|d| d.ready) {
        (Mode::Listen, a.level)
    } else {
        (Mode::Idle, 0.)
    }
}
