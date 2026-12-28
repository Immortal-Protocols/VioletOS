//! The Mac's app builds for this phone, as the Mac last told them. The Mac keeps the list and sends the whole of it
//! (`builds`) after every change and on every connection; this copy is replaced, never worked out. Home's tile and
//! the chat's cards both read it, so they cannot disagree. Nothing is stored: after a restart the Mac tells it again.
use std::time::{Duration, Instant};

use serde_json::Value;
use violet::faceplate::building::{self, Build};

use crate::work::{far, Steps};

/// A lost connection is usually back within seconds. Only after this do its builds read "Waiting for your Mac".
const GRACE: Duration = Duration::from_secs(20);
/// What the owner asked the Mac for is shown at once. A Mac that says nothing to it for this long did not take it.
const PATIENCE: Duration = Duration::from_secs(12);
/// How many ended builds are remembered beyond the Mac's list; the chat keeps fewer cards than this.
const OLDER: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Queued,
    Building,
    Ready,
    Installing,
    Installed,
    Failed,
    Stopped,
}

impl Stage {
    fn from_wire(stage: &str) -> Option<Self> {
        Some(match stage {
            "queued" => Self::Queued,
            "building" => Self::Building,
            "ready" => Self::Ready,
            "installing" => Self::Installing,
            "installed" => Self::Installed,
            "failed" => Self::Failed,
            _ => return None,
        })
    }

    /// The stage of Home's tile; None once it ended.
    fn home(self) -> Option<building::Stage> {
        Some(match self {
            Self::Queued => building::Stage::Queued,
            Self::Building => building::Stage::Building,
            Self::Ready => building::Stage::Ready,
            Self::Installing => building::Stage::Installing,
            Self::Installed | Self::Failed | Self::Stopped => return None,
        })
    }

    /// The live build Home names when there are several: the one furthest along (the Mac's `foremost`).
    fn rank(self) -> u8 {
        match self {
            Self::Installing => 3,
            Self::Building => 2,
            Self::Ready => 1,
            _ => 0,
        }
    }

    /// What goes on, for the page that shows the build: the step of a Mac that tells only stages.
    pub(crate) fn doing(self) -> &'static str {
        match self {
            Self::Queued => "Waiting its turn",
            Self::Building => "Making it",
            Self::Ready | Self::Installing => "Putting it on your phone",
            Self::Installed | Self::Failed | Self::Stopped => "",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Queued => "Waiting its turn",
            Self::Building => "Making it",
            Self::Ready => "Ready on your Mac",
            Self::Installing => "Putting it on your phone",
            Self::Installed => "On your phone",
            Self::Failed => "It did not work. Try again on your Mac",
            Self::Stopped => "Stopped",
        }
    }
}

/// What the owner can ask the Mac to do with a build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    Install,
    Stop,
    Again,
}

#[derive(Clone)]
pub(crate) struct Job {
    pub id: u64,
    pub title: String,
    pub stage: Stage,
    /// What was done for it, and how long each step took.
    pub steps: Steps,
    /// So many steps of its plan are finished, if the Mac says so.
    pub done: Option<usize>,
    /// And how many it has.
    of: usize,
    /// The Mac tells the steps itself; else they are the stages, as they came.
    told: bool,
    /// Why it ended as it did, in the Mac's words.
    pub why: String,
    /// The name its app is opened by.
    pub app: String,
    /// It is built and waits for a yes before it goes on this phone.
    pub waits: bool,
    /// Not an app but a change to this phone's own system: its name among the things made on the Mac.
    pub change: String,
    /// How the finished thing looked on the test phone, and how it was before: names of pictures (store.rs).
    pub after: String,
    pub before: String,
    /// It is being stopped: the Mac was asked, and its next list says how it stands.
    pub stopping: bool,
    /// Its app is really being made, or was: what grows with it is there from then on, on Home and at the top edge, too. Until then she does something, as before every answer.
    pub made: bool,
    /// It has been so far already: what grows with it never goes back.
    least: f32,
}

impl Job {
    /// A row of `builds` (`id`) or an older Mac's `mission_build` (`number`).
    fn read(v: &Value, id: &str, now: Instant) -> Option<Self> {
        let id = v[id].as_u64().filter(|&n| n > 0)?;
        let title = v["title"].as_str().filter(|s| !s.trim().is_empty() && !s.contains(['\r', '\n']))?;
        let mut stage = Stage::from_wire(v["stage"].as_str()?)?;
        if stage == Stage::Failed && v["stopped"] == true {
            stage = Stage::Stopped;
        }
        let steps = Steps::read(&v["steps"], stage.home().is_some() && v["waits"] != true, now);
        // (names that are part of a path here: nothing but plain letters)
        let plain = |v: &Value| v.as_str().filter(|n| n.len() <= 60 && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).unwrap_or("").to_string();
        let words = |k: &str| v[k].as_str().unwrap_or("").trim().chars().take(400).collect::<String>();
        Some(Self { id, title: title.into(), stage, told: steps.is_some(), steps: steps.unwrap_or_default(), done: v["done"].as_u64().map(|n| n.min(7) as usize), of: v["of"].as_u64().map_or(0, |n| n.min(7) as usize), why: words("detail"), app: words("app"), waits: v["waits"] == true, change: plain(&v["change"]), after: plain(&v["pictures"]["after"]), before: plain(&v["pictures"]["before"]), stopping: false, made: false, least: 0. })
    }

    pub(crate) fn live(&self) -> bool {
        self.stage.home().is_some()
    }
    /// Somebody works on it now.
    pub(crate) fn goes(&self) -> bool {
        self.live() && !self.waits
    }

    /// What was known of it goes on: a Mac that tells no steps has its stages for them.
    fn after(mut self, was: Option<&Job>, now: Instant) -> Self {
        // (one that was tried again begins again, and so does one that waits its turn once more)
        let was = was.filter(|w| (w.live() || !self.live()) && self.stage != Stage::Queued);
        if let Some(was) = was {
            (self.made, self.least) = (was.made, was.grown(now));
        }
        if self.told {
            if let Some(was) = was.filter(|w| w.told) {
                self.steps.follow(&was.steps);
            }
            return self;
        }
        if let Some(was) = was {
            self.steps = was.steps.clone();
        }
        if self.goes() { self.steps.now(self.stage.doing(), now) } else { self.steps.end(now) }
        self
    }

    /// Its app is being made by now, as far as anybody can tell. True once: the first time that is so.
    fn begins(&mut self, now: Instant) -> bool {
        let is = match self.stage {
            Stage::Queued => false,
            Stage::Ready | Stage::Installing | Stage::Installed => true,
            Stage::Building | Stage::Failed | Stage::Stopped => self.steps.makes_from(now).is_some(),
        };
        is && !std::mem::replace(&mut self.made, true)
    }

    /// What it does now, in the Mac's words or by its stage.
    pub(crate) fn doing(&self) -> &str {
        match self.stage {
            _ if self.stopping => "Stopping",
            // (these the phone sees itself)
            Stage::Queued | Stage::Installing => self.stage.doing(),
            _ => self.steps.doing().unwrap_or(self.stage.doing()),
        }
    }

    /// How far it is, for what is seen of it: as far as anybody knows. Nothing, before its app is being made.
    pub(crate) fn grown(&self, now: Instant) -> f32 {
        if !self.made {
            return 0.;
        }
        match self.stage {
            Stage::Queued => 0.04,
            Stage::Ready => 0.8,
            Stage::Installing => 0.88,
            Stage::Installed => 1.,
            // (what is finished counts for more than how long it took)
            Stage::Building | Stage::Failed | Stage::Stopped => far(&self.steps, now).max(self.done.filter(|_| self.of > 0).map_or(0., |n| 0.06 + 0.72 * n as f32 / self.of as f32)),
        }
        .max(self.least)
    }
    /// The same in per cent, as it is written.
    pub(crate) fn percent(&self, now: Instant) -> u8 {
        (self.grown(now) * 100.).round() as u8
    }
}

#[derive(Default)]
pub(crate) struct Builds {
    jobs: Vec<Job>,
    /// Builds that ended and have left the Mac's list, which has room for the latest outcomes only: what was last
    /// said of them stays true, and their cards may still stand in the chat.
    older: Vec<Job>,
    /// Those going on when the connection was lost, until the Mac has spoken of them again.
    was: Vec<Job>,
    /// The last list taken over this connection (the Mac's numbers grow); 0 before the first.
    sequence: u64,
    /// Whether the Mac has told its builds over this connection.
    told: bool,
    /// When the connection that last told them was lost.
    lost: Option<Instant>,
    /// The build that was going on and is now installed: Home's key says so once.
    installed: Option<String>,
    /// Builds that were going on and failed: the chat has to say so (`failed`).
    failed: Vec<(u64, String)>,
    /// Builds that were going on and ended, however they did, for the page and the top edge (`ended`).
    ended: Vec<Job>,
    /// Builds that wait for a yes since this was last asked (`asking`).
    asking: Vec<Job>,
    /// What Home showed when this agent started, until the Mac speaks.
    before: Option<String>,
    /// The build something was asked for, as it was before, and since when the Mac could have answered.
    asked: Option<(Job, Instant)>,
}

impl Builds {
    /// The agent starts. Home may still show a build from before it ended: it goes on until the Mac says otherwise.
    pub(crate) fn resume(home: &str) -> Self {
        let before = Build::parse(home).filter(|b| b.stage != building::Stage::Installed).map(|b| b.title);
        Self { before, ..Default::default() }
    }

    /// The owner asked the Mac to do something with build `id`: it is shown as if it had begun, until the Mac says how it
    /// stands. False when there is no such build.
    pub(crate) fn ask(&mut self, id: u64, ask: Ask, now: Instant) -> bool {
        if let Some(i) = self.older.iter().position(|j| j.id == id) {
            let job = self.older.remove(i);
            self.jobs.push(job);
        }
        let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) else { return false };
        self.asked = Some((job.clone(), now));
        match ask {
            Ask::Install => {
                (job.stage, job.waits, job.made) = (Stage::Installing, false, true);
                job.steps.now(Stage::Installing.doing(), now);
            }
            Ask::Stop => job.stopping = true,
            Ask::Again => {
                (job.stage, job.waits, job.made, job.least) = (Stage::Queued, false, false, 0.);
                (job.steps, job.told) = (Steps::default(), false);
                job.steps.now(Stage::Queued.doing(), now);
                job.why.clear();
            }
        }
        true
    }
    /// The Mac has said nothing to what was asked: it is as it was before. (`connected`: one that is away is waited for.)
    pub(crate) fn unanswered(&mut self, connected: bool, now: Instant) -> bool {
        let Some((_, since)) = self.asked.as_mut() else { return false };
        if !connected {
            *since = now;
            return false;
        }
        if now.saturating_duration_since(*since) < PATIENCE {
            return false;
        }
        let Some((was, _)) = self.asked.take() else { return false };
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == was.id) {
            *job = was;
        }
        true
    }

    /// Once a pass of the loop: a build whose app is really being made by now is one that grows. True when that is news.
    pub(crate) fn begins(&mut self, now: Instant) -> bool {
        self.jobs.iter_mut().filter(|j| j.live()).fold(false, |any, j| j.begins(now) || any)
    }

    /// Builds that failed since this was last asked, with their names.
    pub(crate) fn failed(&mut self) -> Vec<(u64, String)> {
        std::mem::take(&mut self.failed)
    }

    /// Builds that ended since this was last asked.
    pub(crate) fn ended(&mut self) -> Vec<Job> {
        std::mem::take(&mut self.ended)
    }

    /// Builds that began to wait for a yes.
    pub(crate) fn asking(&mut self) -> Vec<Job> {
        std::mem::take(&mut self.asking)
    }

    /// The apps that were made, as far as the Mac's list says: what each is opened by (an older Mac does not say it) and its title.
    pub(crate) fn made(&self) -> Vec<(String, String)> {
        self.jobs.iter().chain(&self.older).filter(|j| j.stage == Stage::Installed && j.change.is_empty()).map(|j| (j.app.clone(), j.title.clone())).collect()
    }

    pub(crate) fn job(&self, id: u64) -> Option<&Job> {
        self.jobs.iter().chain(&self.older).find(|j| j.id == id)
    }

    /// Those that go on, the one furthest along first.
    pub(crate) fn live(&self) -> Vec<&Job> {
        let mut live: Vec<&Job> = self.jobs.iter().filter(|j| j.live()).collect();
        live.sort_by_key(|j| std::cmp::Reverse(j.stage.rank()));
        live
    }

    /// The connection ended, or another took its place: what is known is from before.
    pub(crate) fn lost(&mut self, now: Instant) {
        if self.told {
            self.lost = Some(now);
            // Those it had not come to before it was lost again are still waited for.
            let live = self.jobs.iter().filter(|j| j.live() && self.was.iter().all(|w| w.id != j.id)).cloned();
            self.was = self.was.iter().cloned().chain(live).collect();
        }
        self.told = false;
        self.sequence = 0;
    }

    /// `builds`: all of them. Returns what to answer, the number of the list this phone now holds; None for one that
    /// cannot be read, which the Mac then sends again.
    pub(crate) fn take(&mut self, v: &Value) -> Option<u64> {
        let sequence = v["sequence"].as_u64().filter(|&n| n > 0)?;
        let rows = v["builds"].as_array()?;
        // One that came again (its answer was lost) or too late changes nothing, and is answered all the same.
        if sequence > self.sequence {
            self.sequence = sequence;
            // A stage this phone does not know says nothing about the other builds.
            let now = Instant::now();
            let rows = rows.iter().filter_map(|row| Job::read(row, "id", now)).map(|j| self.known(j, now)).collect();
            self.replace(rows);
            self.was.clear();
        }
        Some(self.sequence)
    }

    /// `mission_build`: one build, from a Mac that does not send lists. It tells all it knows when connecting, so
    /// the first one ends what was known before. Not so one marked `partial`: that Mac cannot read its own list for
    /// now, and this is all it knows. Returns false when it cannot be read.
    pub(crate) fn take_one(&mut self, v: &Value) -> bool {
        let now = Instant::now();
        let Some(job) = Job::read(v, "number", now).map(|j| self.known(j, now)) else { return false };
        let partial = v["partial"] == true;
        let mut jobs = if self.told || partial { self.jobs.clone() } else { Vec::new() };
        match jobs.iter_mut().find(|j| j.id == job.id) {
            Some(old) => *old = job,
            None => jobs.push(job),
        }
        if partial {
            self.compare(&jobs);
            self.jobs = jobs;
        } else {
            self.replace(jobs);
        }
        true
    }

    fn known(&self, job: Job, now: Instant) -> Job {
        let was = self.jobs.iter().chain(&self.was).chain(&self.older).find(|j| j.id == job.id);
        let mut job = job.after(was, now);
        job.begins(now);
        job
    }

    /// Notes which of the builds that were going on have ended.
    fn compare(&mut self, next: &[Job]) {
        let (jobs, was) = (&self.jobs, &self.was);
        let went_on = |id: u64| jobs.iter().chain(was).any(|j| j.id == id && j.live());
        let landed = next.iter().find(|j| j.stage == Stage::Installed && went_on(j.id));
        if let Some(job) = landed {
            self.installed = Some(job.title.clone());
        }
        // Said while nothing else goes on, or not at all: never later, when another build ends.
        if next.iter().any(Job::live) {
            self.installed = None;
        }
        let ended = next.iter().filter(|j| j.stage == Stage::Failed && went_on(j.id));
        self.failed.extend(ended.map(|j| (j.id, j.title.clone())));
        let waited = |id: u64| self.jobs.iter().chain(&self.was).any(|j| j.id == id && j.waits);
        self.asking.extend(next.iter().filter(|j| j.waits && !waited(j.id)).cloned());
        self.ended.extend(next.iter().filter(|j| !j.live() && went_on(j.id)).cloned());
        self.was.retain(|j| next.iter().all(|n| n.id != j.id));
    }

    fn replace(&mut self, next: Vec<Job>) {
        self.compare(&next);
        self.before = None;
        if next.is_empty() {
            // The Mac knows of none at all (another Mac, or a new pairing): it does not stand behind these either.
            self.older.clear();
        } else {
            let left = std::mem::take(&mut self.jobs).into_iter().filter(|j| !j.live());
            self.older.extend(left);
            self.older.retain(|j| next.iter().all(|n| n.id != j.id));
            let over = self.older.len().saturating_sub(OLDER);
            self.older.drain(..over);
        }
        self.jobs = next;
        self.told = true;
        self.lost = None;
        self.asked = None;
    }

    /// After a restart nothing is known of any build until the Mac speaks.
    pub(crate) fn unknown(&self) -> bool {
        !self.told && self.jobs.is_empty()
    }

    /// Its Mac has been away for longer than a short drop.
    pub(crate) fn waiting(&self, now: Instant) -> bool {
        !self.told && self.lost.is_none_or(|at| now.saturating_duration_since(at) >= GRACE)
    }

    /// What the chat's card of this build says; None when the Mac has not spoken of it.
    pub(crate) fn label(&self, id: u64, now: Instant) -> Option<&'static str> {
        let job = self.jobs.iter().chain(&self.older).find(|j| j.id == id)?;
        Some(if job.live() && self.waiting(now) { building::WAITING } else { job.stage.label() })
    }

    /// What Home is told (the setting `agent.build`): the one live build furthest along, or that one was installed. One whose app is not being made yet has no tile: there is
    /// nothing that could grow in it.
    pub(crate) fn home(&self, now: Instant) -> String {
        // The first of those equally far along: they go in this order.
        let first = self.jobs.iter().rev().filter(|j| j.live() && j.made).max_by_key(|j| j.stage.rank());
        if let Some((job, stage)) = first.and_then(|j| Some((j, j.stage.home()?))) {
            let stage = if self.waiting(now) { building::Stage::Waiting } else { stage };
            return Build { title: job.title.clone(), stage, share: Some(job.percent(now)) }.wire();
        }
        if let Some(title) = &self.before {
            return Build { title: title.clone(), stage: building::Stage::Waiting, share: None }.wire();
        }
        match &self.installed {
            Some(title) => Build { title: title.clone(), stage: building::Stage::Installed, share: None }.wire(),
            None => building::NONE.into(),
        }
    }
}

#[cfg(test)]
impl Builds {
    /// What Home is told, without how far it is.
    pub(crate) fn told(&self, now: Instant) -> String {
        let told = self.home(now);
        match told.rsplit_once('|') {
            Some((rest, far)) if rest.contains('|') && far.parse::<u8>().is_ok() => rest.into(),
            _ => told,
        }
    }
}

/// The value Home was told last. One that could not be set is tried again, not taken as told.
pub(crate) fn publish(last: &mut Option<String>, key: &str, value: &str, sys: impl FnOnce(&str) -> String) {
    if last.as_deref() != Some(value) && sys(&format!("set {key} {value}")).starts_with("ok") {
        *last = Some(value.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// (one that is built is being made: its step says so)
    fn list(sequence: u64, rows: &[(u64, &str, &str)]) -> Value {
        let steps = |stage: &str| if stage == "building" { json!([{"text": "Writing main.rs", "s": 9}]) } else { Value::Null };
        let rows: Vec<Value> = rows.iter().map(|(id, title, stage)| json!({"id": id, "title": title, "stage": stage, "steps": steps(stage)})).collect();
        json!({"t": "builds", "sequence": sequence, "builds": rows})
    }

    fn one(number: u64, title: &str, stage: &str) -> Value {
        json!({"t": "mission_build", "number": number, "title": title, "stage": stage})
    }

    #[test]
    fn home_shows_a_build_only_while_it_goes_on() {
        let t = Instant::now();
        let mut b = Builds::default();
        assert_eq!(b.told(t), "-");
        for (n, (stage, home)) in [
            ("queued", "-"),
            ("building", "building|Focus~Timer"),
            ("failed", "-"),
            ("queued", "-"),
            ("ready", "ready|Focus~Timer"),
            ("installing", "installing|Focus~Timer"),
            ("installed", "installed|Focus~Timer"),
        ].into_iter().enumerate() {
            let n = n as u64 + 1;
            assert_eq!(b.take(&list(n, &[(178, "Focus Timer", stage)])), Some(n));
            assert_eq!(b.told(t), home, "{stage}");
            // (how far it is, for its tile: further with every stage, only while it goes on)
            let far = Build::parse(&b.home(t)).and_then(|b| b.share);
            assert_eq!(far, match stage { "building" => far.filter(|f| (4..80).contains(f)), "ready" => Some(80), "installing" => Some(88), _ => None }, "{stage}");
        }
        assert_eq!(b.label(178, t), Some("On your phone"));
    }

    #[test]
    fn an_old_outcome_never_hides_or_revives_a_build() {
        let t = Instant::now();
        let mut b = Builds::default();
        // what the Mac says on connecting: a live build among others that ended before
        b.take(&list(1, &[(1, "Rounds", "failed"), (2, "Focus Timer", "building"), (3, "Pomodoro", "installed"), (4, "Notes", "failed")]));
        assert_eq!(b.told(t), "building|Focus~Timer");
        // none that ended before is announced or shown
        b.take(&list(2, &[(1, "Rounds", "failed"), (3, "Pomodoro", "installed"), (4, "Notes", "failed")]));
        assert_eq!(b.told(t), "-");
        assert_eq!(b.take(&list(3, &[])), Some(3));
        assert_eq!(b.label(1, t), None, "an empty list is an answer too");
    }

    #[test]
    fn an_outcome_that_left_the_list_is_still_what_its_card_says() {
        let t = Instant::now();
        let mut b = Builds::default();
        b.take(&list(1, &[(1, "Rounds", "failed"), (2, "Focus Timer", "installed"), (3, "Notes", "building")]));
        // later builds pushed the first two out; the third is gone without an outcome
        b.take(&list(2, &[(4, "Pomodoro", "installed")]));
        assert_eq!((b.label(1, t), b.label(2, t)), (Some(Stage::Failed.label()), Some(Stage::Installed.label())));
        assert_eq!(b.label(3, t), None, "nothing is known of how it ended");
        assert_eq!(b.told(t), "-", "and Home says nothing of any");
        assert!(b.failed().is_empty());
        // tried again: what the Mac says now counts
        b.take(&list(3, &[(1, "Rounds", "building"), (4, "Pomodoro", "installed")]));
        assert_eq!(b.label(1, t), Some(Stage::Building.label()));
        b.take(&list(4, &[(4, "Pomodoro", "installed")]));
        assert_eq!(b.label(1, t), None, "the outcome before the new try does not come back");
        // a Mac that knows of none
        b.take(&list(5, &[]));
        assert_eq!((b.label(2, t), b.label(4, t)), (None, None));
        for n in 0..100 {
            b.take(&list(6 + n, &[(100 + n, "Many", "installed")]));
        }
        assert_eq!(b.older.len(), OLDER);
        assert_eq!(b.label(198, t), Some(Stage::Installed.label()));
    }

    #[test]
    fn two_builds_with_one_title_are_two_builds() {
        let t = Instant::now();
        let mut b = Builds::default();
        b.take(&list(1, &[(1, "Timer", "building"), (2, "Timer", "queued")]));
        b.take(&list(2, &[(1, "Timer", "failed"), (2, "Timer", "queued")]));
        assert_eq!((b.told(t), b.label(1, t), b.label(2, t)),
            ("-".into(), Some("It did not work. Try again on your Mac"), Some("Waiting its turn")));
        b.take(&list(3, &[(1, "Timer", "failed"), (2, "Timer", "building")]));
        assert_eq!(b.told(t), "building|Timer");
    }

    #[test]
    fn the_one_furthest_along_is_named_first() {
        let t = Instant::now();
        let mut b = Builds::default();
        b.take(&list(1, &[(1, "A", "queued"), (2, "B", "ready"), (3, "C", "building"), (4, "D", "queued")]));
        assert_eq!(b.told(t), "building|C");
        b.take(&list(2, &[(1, "A", "building"), (4, "D", "building")]));
        assert_eq!(b.told(t), "building|A");
        b.take(&list(3, &[(4, "D", "queued"), (5, "E", "queued")]));
        assert_eq!(b.told(t), "-", "nothing of them is made yet");
    }

    #[test]
    fn an_install_is_announced_once_and_never_late() {
        let t = Instant::now();
        let mut b = Builds::default();
        b.take(&list(1, &[(1, "A", "installing"), (2, "B", "queued")]));
        b.take(&list(2, &[(1, "A", "installed"), (2, "B", "building")]));
        assert_eq!(b.told(t), "building|B");
        b.take(&list(3, &[(1, "A", "installed"), (2, "B", "failed")]));
        assert_eq!(b.told(t), "-", "B failed: that is not the moment to say A was installed");
    }

    #[test]
    fn a_list_that_comes_again_or_late_is_answered_and_changes_nothing() {
        let t = Instant::now();
        let mut b = Builds::default();
        assert_eq!(b.take(&list(7, &[(1, "A", "installed")])), Some(7));
        assert_eq!(b.take(&list(7, &[(1, "A", "building")])), Some(7), "its answer was lost");
        assert_eq!(b.take(&list(6, &[(1, "A", "building")])), Some(7), "it was overtaken");
        assert_eq!(b.told(t), "-");
        for bad in [json!({"builds": []}), json!({"sequence": 8}), json!({"sequence": 0, "builds": []}), json!({"sequence": 8, "builds": {}})] {
            assert_eq!(b.take(&bad), None, "{bad}");
        }
        // a row it cannot read does not cost the others
        b.take(&json!({"sequence": 8, "builds": [{"id": 1, "title": "A", "stage": "shipped"}, {"id": 2}, {"id": 3, "title": "C", "stage": "building", "steps": [{"text": "Writing main.rs", "s": 1}]}]}));
        assert_eq!(b.told(t), "building|C");
        // a restarted Mac app counts from one again, over a new connection
        b.lost(t);
        assert_eq!(b.take(&list(1, &[])), Some(1));
        assert_eq!(b.told(t), "-");
    }

    #[test]
    fn a_lost_mac_is_waited_for_and_a_short_drop_is_not_shown() {
        let t = Instant::now();
        let after = |s| t + Duration::from_secs(s);
        let mut b = Builds::default();
        b.take(&list(5, &[(1, "Rounds", "building"), (2, "Notes", "failed")]));
        b.lost(t);
        b.lost(after(5)); // the link and the peer both say so, or it was lost again before the Mac spoke
        assert_eq!(b.told(after(19)), "building|Rounds");
        assert_eq!((b.told(after(20)), b.label(1, after(20))), ("waiting|Rounds".into(), Some("Waiting for your Mac")));
        assert_eq!(b.label(2, after(20)), Some("It did not work. Try again on your Mac"), "what ended stays so");
        assert_eq!(b.told(after(9000)), "waiting|Rounds", "a long build is never given up on");
        b.take(&list(6, &[(1, "Rounds", "installed")]));
        assert_eq!(b.told(after(9001)), "installed|Rounds");
    }

    #[test]
    fn an_older_mac_tells_its_builds_one_at_a_time() {
        let t = Instant::now();
        let mut b = Builds::default();
        for (n, title, stage) in [(1, "A", "building"), (2, "B", "failed"), (3, "C", "installed")] {
            assert!(b.take_one(&one(n, title, stage)));
        }
        // (it says no more than that it builds: that is taken for making it after a while, and said once)
        assert_eq!((b.told(t), b.begins(t + Duration::from_secs(15))), ("-".into(), false));
        assert!(b.begins(t + Duration::from_secs(21)) && !b.begins(t + Duration::from_secs(22)));
        assert_eq!(b.told(t), "building|A", "the last message is not the only one");
        assert!(!b.take_one(&one(0, "A", "building")) && !b.take_one(&one(1, "A", "shipped")) && !b.take_one(&one(1, "", "failed")));
        // it reconnects and no longer speaks of A
        b.lost(t);
        b.take_one(&one(2, "B", "failed"));
        assert_eq!((b.told(t), b.label(1, t)), ("-".into(), None));
        b.take_one(&one(4, "D", "installing"));
        b.take_one(&one(4, "D", "installed"));
        assert_eq!(b.told(t), "installed|D");
    }

    #[test]
    fn an_older_mac_still_says_what_ended_while_it_was_away() {
        let t = Instant::now();
        let mut b = Builds::default();
        b.take_one(&one(1, "A", "failed"));
        b.take_one(&one(2, "B", "building"));
        b.take_one(&one(3, "C", "installing"));
        b.failed();
        b.lost(t);
        b.lost(t); // lost again before it spoke
        // it goes through its history, oldest first
        b.take_one(&one(1, "A", "failed"));
        assert!(b.failed().is_empty(), "history is not news");
        b.take_one(&one(2, "B", "failed"));
        assert_eq!(b.failed(), [(2, "B".to_string())]);
        b.take_one(&one(3, "C", "installed"));
        assert_eq!(b.told(t), "installed|C");
        b.take_one(&one(2, "B", "failed"));
        assert!(b.failed().is_empty(), "said once");
        // lost again before it came to D
        b.take_one(&one(4, "D", "building"));
        b.lost(t);
        b.take_one(&one(1, "A", "failed"));
        b.lost(t);
        b.take_one(&one(1, "A", "failed"));
        b.take_one(&one(4, "D", "failed"));
        assert_eq!(b.failed(), [(4, "D".to_string())]);
    }

    #[test]
    fn a_mac_that_cannot_read_its_list_ends_nothing_else() {
        let t = Instant::now();
        let late = t + Duration::from_secs(60);
        let mut b = Builds::default();
        b.take(&list(1, &[(1, "A", "building")]));
        b.lost(t);
        assert!(b.take_one(&json!({"number": 2, "title": "B", "stage": "failed", "partial": true})));
        assert_eq!((b.told(late), b.label(1, late)), ("waiting|A".into(), Some("Waiting for your Mac")));
        assert_eq!(b.label(2, late), Some("It did not work. Try again on your Mac"));
        b.take(&list(1, &[(1, "A", "failed"), (2, "B", "failed")]));
        assert_eq!((b.told(late), b.failed()), ("-".into(), vec![(1, "A".to_string())]));
    }

    #[test]
    fn a_restarted_agent_does_not_say_that_the_build_is_over() {
        let t = Instant::now();
        let mut b = Builds::resume("building|Focus~Timer\n");
        assert!(b.unknown());
        assert_eq!(b.told(t), "waiting|Focus~Timer");
        b.take(&list(1, &[(9, "Other", "failed")]));
        assert_eq!((b.told(t), b.failed().len()), ("-".into(), 0), "the Mac settles it, and nothing is told of old builds");
        for over in ["-", "", "error", "installed|Rounds"] {
            assert_eq!(Builds::resume(over).told(t), "-");
        }
    }

    /// (The owner, 26 December: only when "the app is basically being built".) As long as it reads and thinks there is nothing on Home; from the first step that makes
    /// something on there is, also when that step has left the Mac's list, and until it ends; and what grows never goes back.
    #[test]
    fn nothing_grows_before_the_app_is_being_made() {
        let steps = |all: &[(&str, u64)]| json!(all.iter().map(|(text, s)| json!({"text": text, "s": s})).collect::<Vec<_>>());
        let row = |n: u64, stage: &str, all: &[(&str, u64)]| json!({"sequence": n, "builds": [{"id": 1, "title": "Tides", "stage": stage, "steps": steps(all)}]});
        let t = Instant::now();
        let mut b = Builds::default();
        b.take(&row(1, "building", &[("Starting", 8), ("Reading the code", 70)]));
        assert_eq!((b.told(t), b.job(1).unwrap().made, b.job(1).unwrap().doing()), ("-".into(), false, "Reading the code"));
        b.take(&row(2, "building", &[("Starting", 8), ("Reading the code", 80), ("Writing main.rs", 1)]));
        let first = b.job(1).unwrap().grown(Instant::now());
        assert!(b.told(t) == "building|Tides" && b.job(1).unwrap().made && first < 0.12, "it begins small: {first}");
        // (it looks something up again, and all of its making has left the list)
        b.take(&row(3, "building", &[("Reading the code", 80), ("Writing main.rs", 60), ("Building it", 30), ("Testing it", 9)]));
        let far = b.job(1).unwrap().grown(Instant::now());
        b.take(&row(4, "building", &[("Looking something up", 5), ("Reading the code", 4)]));
        assert!(b.job(1).unwrap().made && b.job(1).unwrap().grown(Instant::now()) >= far && far > first + 0.1);
        b.take(&row(5, "failed", &[("Looking something up", 5), ("Reading the code", 4)]));
        assert!(b.job(1).unwrap().made && b.job(1).unwrap().grown(Instant::now()) >= far, "it stands as far as it had come");
        // tried again it begins again
        assert!(b.ask(1, Ask::Again, Instant::now()) && !b.job(1).unwrap().made);
        b.take(&row(6, "building", &[("Starting", 1)]));
        assert!(!b.job(1).unwrap().made && b.job(1).unwrap().grown(Instant::now()) < 0.1 && b.told(t) == "-");
        // it ended before anything was made: there was nothing that grew
        b.take(&row(7, "failed", &[("Starting", 1), ("Reading the code", 4)]));
        assert!(!b.job(1).unwrap().made);
        // and one that is finished was made, whatever was said of it
        b.take(&json!({"sequence": 8, "builds": [{"id": 1, "title": "Tides", "stage": "ready", "waits": true}]}));
        assert!(b.job(1).unwrap().made && b.told(t) == "ready|Tides");
    }

    #[test]
    fn a_failure_is_handed_over_once_also_when_it_happened_meanwhile() {
        let t = Instant::now();
        let mut b = Builds::default();
        b.take(&list(1, &[(1, "Rounds", "failed"), (2, "Notes", "building"), (3, "Maps", "queued")]));
        assert!(b.failed().is_empty(), "history is not news");
        b.lost(t);
        b.take(&json!({"sequence": 1, "builds": [{"id": 1, "title": "Rounds", "stage": "failed"},
            {"id": 2, "title": "Notes", "stage": "failed"}, {"id": 3, "title": "Maps", "stage": "failed", "stopped": true}]}));
        assert_eq!(b.failed(), [(2, "Notes".to_string())]);
        assert!(b.failed().is_empty());
    }

    #[test]
    fn a_stopped_build_is_not_called_failed() {
        let mut b = Builds::default();
        b.take(&json!({"sequence": 1, "builds": [{"id": 1, "title": "A", "stage": "failed", "stopped": true}]}));
        assert_eq!(b.label(1, Instant::now()), Some("Stopped"));
    }

    #[test]
    fn a_build_tells_its_steps_and_why_it_failed() {
        let mut b = Builds::default();
        let steps = json!([{"text": "Reading the code", "s": 9}, {"text": "Writing main.rs", "s": 41}]);
        b.take(&json!({"sequence": 1, "builds": [{"id": 1, "title": "Tides", "stage": "building", "steps": steps}, {"id": 2, "title": "Notes", "stage": "queued"}]}));
        let one = b.job(1).unwrap();
        assert_eq!((one.doing(), one.steps.len(), b.live().iter().map(|j| j.id).collect::<Vec<_>>()), ("Writing the code", 2, vec![1, 2]));
        let was = one.grown(Instant::now());
        assert!(was > 0.15 && was < 0.6 && one.percent(Instant::now()) == (was * 100.).round() as u8, "{was}");
        // a Mac that tells no steps: its stages are the steps, and they are not told twice
        for (n, stage) in ["queued", "building", "building", "installing"].into_iter().enumerate() {
            b.take(&json!({"sequence": n + 2, "builds": [{"id": 2, "title": "Notes", "stage": stage}]}));
        }
        let two = b.job(2).unwrap();
        assert_eq!(two.steps.rows(Instant::now()).map(|r| r.0.to_string()).collect::<Vec<_>>(), ["Waiting its turn", "Making it", "Putting it on your phone"]);
        assert!(two.grown(Instant::now()) > was && b.ended().is_empty());
        b.take(&json!({"sequence": 9, "builds": [{"id": 2, "title": "Notes", "stage": "failed", "detail": "The app is larger than the phone’s limit."}, {"id": 3, "title": "Tides", "stage": "installed", "app": "tides"}]}));
        let ended = b.ended();
        assert_eq!(ended.len(), 1, "what ended before is no news");
        assert_eq!((ended[0].why.as_str(), ended[0].steps.len(), ended[0].steps.doing()), ("The app is larger than the phone’s limit.", 3, None));
        assert_eq!((b.job(3).unwrap().app.as_str(), b.job(3).unwrap().grown(Instant::now())), ("tides", 1.));
        // tried again, it begins again
        b.take(&json!({"sequence": 10, "builds": [{"id": 2, "title": "Notes", "stage": "queued"}]}));
        assert_eq!(b.job(2).unwrap().steps.len(), 1);
    }

    #[test]
    fn what_could_not_be_set_is_set_again() {
        let mut last = None;
        publish(&mut last, "agent.build", "building|A", |_| "error\n".into());
        assert_eq!(last, None);
        publish(&mut last, "agent.build", "building|A", |c| { assert_eq!(c, "set agent.build building|A"); "ok\n".into() });
        publish(&mut last, "agent.build", "building|A", |_| panic!("told already"));
        assert_eq!(last.as_deref(), Some("building|A"));
    }
}
