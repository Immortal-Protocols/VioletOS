//! What this phone asks of its Mac, and how far it is. The Agent carries it over its encrypted link
//! (../agent/src/store.rs): the store writes what it wants to /tmp/.osstore.ask and rings `agent.cmd`; the
//! Agent answers in /tmp/.osstore.job and .osstore.mine, and counts `agent.store` up each time one changed.
use crate::data::Ref;
use violet::{
    agent::{quote, Json},
    shop::{arrival::Goal, parts::Says},
};

const ASK: &str = "/tmp/.osstore.ask";
const JOB: &str = "/tmp/.osstore.job";
const MINE: &str = "/tmp/.osstore.mine";

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum State {
    #[default]
    None,
    /// Asked for; the Mac has not answered yet.
    Asked,
    Working,
    /// The phone's own question is up (the system from the Mac, the passcode).
    Allow,
    /// It is there: one restart and it runs.
    Restart,
    /// The restart was tapped. The Agent does not say this one: it goes too.
    Leaving,
    /// What was made is ready to be looked over, before it goes into the store.
    Page,
    /// It is in the store.
    Published,
    Failed,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Job {
    pub id: String,
    pub state: State,
    /// "install", "update", "remove", "back", "again", "publish".
    pub how: String,
    /// The change it is about, or what was made (its folder on the Mac).
    pub about: String,
    pub title: String,
    pub pct: u8,
    /// Which of the steps on the page it is at.
    pub step: usize,
    /// In words: what it does now, or why it ended.
    pub message: String,
    pub conflict: Vec<String>,
    /// What the phone will be without, said before it restarts into it.
    pub note: String,
    /// The page of what was made: name, line, text, category.
    pub page: Option<Mine>,
    /// A picture the Mac took just now, beside those on the page.
    pub shot: Option<Shot>,
}

/// A picture of something made here: its file on the Mac (tools/os_store.py), and where this phone has it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Shot {
    pub name: String,
    pub at: String,
}

/// Something made with Violet on the Mac.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Mine {
    pub id: String,
    pub name: String,
    pub line: String,
    pub text: String,
    pub category: String,
    pub sign: String,
    pub when: i64,
    pub size: u64,
    /// The commit this Mac can already build a phone with ("" before it was tried once).
    pub here: String,
    pub part: String,
    /// Its repository, once it is in the store.
    pub repo: String,
    pub picture: String,
    /// All of them, the one above the first.
    pub shots: Vec<Shot>,
    pub system: bool,
}

fn text(j: &Json, k: &str) -> String {
    j.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

impl Mine {
    /// What it goes by in a list, as long as it is only on this Mac (tools/os_store.py `prepare`).
    pub fn at(&self) -> String {
        format!("made/{}", self.id)
    }

    /// As the store shows it to its maker.
    pub fn item(&self, me: &str) -> crate::data::Item {
        crate::data::Item {
            repo: self.at(),
            commit: self.here.clone(),
            system: self.system,
            name: self.name.clone(),
            line: self.line.clone(),
            text: self.text.clone(),
            category: self.category.clone(),
            part: self.part.clone(),
            sign: self.sign.clone(),
            by: me.to_string(),
            date: self.when,
            size: self.size,
            picture: self.picture.clone(),
            checked: true,
            ..Default::default()
        }
    }

    fn read(j: &Json) -> Mine {
        let n = |k: &str| j.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let mut shots: Vec<Shot> = j.get("pictures").and_then(|v| v.as_array()).unwrap_or(&[]).iter().filter_map(Shot::read).collect();
        if shots.is_empty() {
            shots.extend(Shot::read(&Json::Object(vec![("name".into(), Json::String("phone.png".into())), ("at".into(), Json::String(text(j, "picture")))])));
        }
        Mine {
            id: text(j, "id"),
            name: text(j, "name"),
            line: text(j, "line"),
            text: text(j, "text"),
            category: text(j, "category"),
            sign: text(j, "sign"),
            when: n("when") as i64,
            size: n("size") as u64,
            here: text(j, "here"),
            part: text(j, "part"),
            repo: text(j, "repo"),
            picture: text(j, "picture"),
            shots,
            system: text(j, "kind") == "system",
        }
    }
}

impl Shot {
    fn read(j: &Json) -> Option<Shot> {
        let s = Shot { name: text(j, "name"), at: text(j, "at") };
        (!s.name.is_empty() && !s.at.is_empty()).then_some(s)
    }
}

impl Job {
    pub fn parse(raw: &str) -> Job {
        let Some(j) = Json::parse(raw) else { return Job::default() };
        let state = match text(&j, "state").as_str() {
            "asked" => State::Asked,
            "working" => State::Working,
            "allow" => State::Allow,
            "restart" => State::Restart,
            "page" => State::Page,
            "published" => State::Published,
            "failed" => State::Failed,
            _ => State::None,
        };
        let n = |k: &str| j.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        Job {
            id: text(&j, "id"),
            state,
            how: text(&j, "how"),
            about: text(&j, "about"),
            title: text(&j, "title"),
            pct: n("pct").clamp(0.0, 100.0) as u8,
            step: n("step") as usize,
            message: text(&j, "message"),
            conflict: j.get("conflict").and_then(|v| v.as_array()).unwrap_or(&[]).iter().filter_map(|v| v.as_str().map(String::from)).collect(),
            note: text(&j, "note"),
            page: j.get("page").filter(|p| p.get("name").is_some()).map(Mine::read),
            shot: j.get("page").and_then(|p| p.get("shot")).and_then(Shot::read),
        }
    }

    pub fn read() -> Job {
        std::fs::read_to_string(JOB).map(|t| Job::parse(&t)).unwrap_or_default()
    }

    /// Whether it is about the change in `repo`.
    pub fn of(&self, repo: &str) -> bool {
        self.about.eq_ignore_ascii_case(repo)
    }

    pub fn going(&self) -> bool {
        matches!(self.state, State::Asked | State::Working | State::Allow)
    }
    /// The black key that says this where the job is not under way; `ours`: it is the job's own. If that failed, nothing has come through it.
    pub fn key(&self, ours: bool, says: Says) -> Goal {
        if ours && self.state == State::Failed { Goal::Back(says) } else { Goal::Key(says) }
    }
    /// How much of it is done, 0 to 1, as the Mac says.
    pub fn share(&self) -> f32 {
        self.pct as f32 / 100.0
    }
}

pub fn mine() -> Vec<Mine> {
    let raw = std::fs::read_to_string(MINE).unwrap_or_default();
    Json::parse(&raw).and_then(|j| j.get("made").and_then(|v| v.as_array()).map(|a| a.iter().map(Mine::read).filter(|m| !m.id.is_empty()).collect())).unwrap_or_default()
}

/// What the Agent says, looked up on a thread of its own: each of these questions is one to the runtime, and the pages do not wait for
/// it. What it found comes when it is something else than before.
pub struct Watch {
    pub got: std::sync::mpsc::Receiver<Said>,
    every: std::sync::Arc<std::sync::atomic::AtomicU32>,
}
pub struct Said {
    pub paired: bool,
    pub count: Option<u64>,
    pub job: Job,
    pub mine: Vec<Mine>,
}
impl Said {
    pub fn now() -> Said {
        // (the count first: what is written while the files are read is read again)
        let count = count();
        Said { paired: paired(), count, job: Job::read(), mine: mine() }
    }
}
impl Watch {
    pub fn start(first: &Said) -> Watch {
        use std::sync::atomic::Ordering::Relaxed;
        let (tell, got) = std::sync::mpsc::channel();
        let every = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(1200));
        let (pause, mut had) = (every.clone(), (first.paired, first.count));
        std::thread::spawn(move || loop {
            // (in small steps: what it waits for may have begun meanwhile)
            let mut slept = 0;
            while slept < pause.load(Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(100));
                slept += 100;
            }
            let now = (paired(), count());
            if now != had {
                had = now;
                if tell.send(Said::now()).is_err() {
                    return;
                }
            }
        });
        Watch { got, every }
    }
    /// It looks so often (milliseconds).
    pub fn every(&self, ms: u32) {
        self.every.store(ms, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The number the Agent counts up when one of its files changed; None while it does not run.
pub fn count() -> Option<u64> {
    violet::sys("get agent.store").trim().parse().ok()
}

/// Whether the Mac is there: `agent.ui` is "PAIRED|PHASE|LEVEL".
pub fn paired() -> bool {
    violet::sys("get agent.ui").starts_with("1|")
}

pub fn list(changes: &[Ref]) -> String {
    let one = |r: &Ref| format!("{{\"repo\":{},\"commit\":{}}}", quote(&r.repo), quote(&r.commit));
    format!("[{}]", changes.iter().map(one).collect::<Vec<_>>().join(","))
}

/// What is yours on the page of `id`, as the Mac reads it (../../../../companion/mac/VioletAgent/OSStoreHost.swift).
pub fn sheet(id: &str, s: &crate::edit::Sheet) -> String {
    let shots: Vec<String> = s.shots.iter().map(|s| quote(&s.name)).collect();
    // (a system is in no category)
    let kind = if s.category.is_empty() { String::new() } else { format!(",\"category\":{}", quote(&s.category)) };
    format!("\"id\":{},\"name\":{},\"line\":{},\"text\":{}{kind},\"pictures\":[{}]", quote(id), quote(&s.name), quote(&s.line), quote(&s.text), shots.join(","))
}

/// Hand `fields` (JSON, without its braces) to the Agent as `ask`.
pub fn ask(ask: &str, fields: &str) -> bool {
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let raw = format!("{{\"ask\":{}{}{}}}", quote(ask), if fields.is_empty() { "" } else { "," }, fields);
    let part = format!("{ASK}.{}", std::process::id());
    std::fs::write(&part, raw).and_then(|_| std::fs::rename(&part, ASK)).is_ok()
        && violet::sys(&format!("set agent.cmd {}-{n}:store", std::process::id())).trim() == "ok"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_is_read_as_the_agent_writes_it() {
        let j = Job::parse(r#"{"id":"a1","state":"working","how":"install","about":"ann/snow","title":"Snowfall","pct":42,"step":1,"message":"Building the apps"}"#);
        assert_eq!((j.state, j.pct, j.step, j.about.as_str()), (State::Working, 42, 1, "ann/snow"));
        assert!(j.going());
        let f = Job::parse(r#"{"state":"failed","message":"No.","conflict":["Snow","Rain"]}"#);
        assert_eq!((f.state, f.conflict.len(), f.going()), (State::Failed, 2, false));
        assert_eq!(Job::parse("").state, State::None);
        let p = Job::parse(r#"{"state":"page","page":{"id":"loupe","name":"Text loupe","line":"L","size":5000}}"#);
        assert_eq!(p.page.unwrap().name, "Text loupe");
        assert!(p.shot.is_none());
        let p = Job::parse(r#"{"state":"page","page":{"id":"a","name":"A","picture":"/tmp/1","pictures":[{"name":"phone.png","at":"/tmp/1"},{"name":"phone-2.png","at":"/tmp/2"}],"shot":{"name":"shot-3.png","at":"/tmp/3"}}}"#);
        assert_eq!((p.page.unwrap().shots.len(), p.shot.unwrap().at.as_str()), (2, "/tmp/3"));
        let old = Job::parse(r#"{"state":"page","page":{"id":"a","name":"A","picture":"/tmp/1"}}"#).page.unwrap().shots;
        assert_eq!(old, [Shot { name: "phone.png".into(), at: "/tmp/1".into() }], "a Mac that knows one picture");
    }

    #[test]
    fn what_is_yours_goes_out_with_its_category_and_its_pictures_in_order() {
        let shot = |n: &str| Shot { name: n.into(), at: "/tmp/x".into() };
        let s = crate::edit::Sheet { name: "Snow \"fall\"".into(), line: "It snows".into(), category: "Looks".into(), text: String::new(), shots: vec![shot("shot-3.png"), shot("phone.png")] };
        let raw = sheet("snow", &s);
        let j = Json::parse(&format!("{{{raw}}}")).expect(&raw);
        let get = |k: &str| j.get(k).and_then(|v| v.as_str()).unwrap_or("?").to_string();
        assert_eq!((get("id"), get("name"), get("category"), get("text")), ("snow".into(), "Snow \"fall\"".into(), "Looks".into(), String::new()));
        assert_eq!(j.get("pictures").unwrap().as_array().unwrap().iter().filter_map(|v| v.as_str()).collect::<Vec<_>>(), ["shot-3.png", "phone.png"]);
        assert!(!sheet("x", &crate::edit::Sheet::default()).contains("category"));
    }

    #[test]
    fn a_list_goes_out_as_the_builder_reads_it() {
        let l = list(&[Ref { repo: "a/b".into(), commit: "c".repeat(40) }]);
        assert_eq!(l, format!("[{{\"repo\":\"a/b\",\"commit\":\"{}\"}}]", "c".repeat(40)));
        assert_eq!(list(&[]), "[]");
    }
}
