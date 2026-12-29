//! The Mac owns model selection. The phone displays authenticated snapshots.
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use violet::faceplate as fp;

pub const IDS: [&str; 4] = ["local", "codex", "claude", "antigravity"];
pub const REQUIRED_IDS: [&str; 2] = ["local", "codex"];
pub fn label(id: &str) -> &'static str {
    match id {
        "local" => "Inkling",
        "bro" => "Unavailable",
        "codex" => "ChatGPT",
        "claude" => "Claude",
        "antigravity" => "Antigravity",
        _ => "Model",
    }
}
/// What one has to know before the chat goes to somebody.
pub fn about(id: &str) -> Option<&'static str> {
    match id {
        "codex" => Some("This chat goes to ChatGPT, through your Mac."),
        "claude" => Some("This chat goes to Claude, through your Mac."),
        "antigravity" => Some("This chat goes to Google, through your Mac."),
        _ => None,
    }
}
/// How hard a model thinks, as one says it.
pub fn level(id: &str) -> String {
    match id {
        "low" => "Low".into(),
        "medium" => "Medium".into(),
        "high" => "High".into(),
        "xhigh" => "Higher".into(),
        "max" => "Max".into(),
        _ => id.chars().take(1).flat_map(char::to_uppercase).chain(id.chars().skip(1)).collect(),
    }
}

/// One of a service's own models, and the levels of thinking it offers, lightest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub levels: Vec<String>,
    /// The service still has it.
    pub usable: bool,
}

/// Who answers, with which of its models, and how hard that one thinks. (An older Mac knows only who.)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub who: String,
    pub model: Option<String>,
    pub level: Option<String>,
}
impl Choice {
    /// Its name in one word, for the phone's own settings: "local", "codex", "codex/gpt-6.2-sol", "codex/gpt-6.2-sol/high".
    pub fn key(&self) -> String {
        [Some(&self.who), self.model.as_ref(), self.level.as_ref()].into_iter().flatten().map(String::as_str).collect::<Vec<_>>().join("/")
    }
    /// It is what answers when `now` does: as much of it as was said.
    pub fn is(&self, now: &Choice) -> bool {
        self.who == now.who && (self.model.is_none() || self.model == now.model) && (self.level.is_none() || self.level == now.level)
    }
    pub fn from_key(key: &str) -> Option<Choice> {
        let mut parts = key.splitn(3, '/').map(str::to_string);
        let who = parts.next().filter(|w| IDS.contains(&w.as_str()))?;
        Some(Choice { who, model: parts.next(), level: parts.next() })
    }
}

/// Why one cannot be had, as short as a row has room for. (The Mac says it in a sentence, an older one in a longer one.)
fn why_not(id: &str, reason: &str) -> &'static str {
    match id {
        "codex" | "claude" | "antigravity" => "Not signed in",
        _ if reason.starts_with("Off") || reason.starts_with("Enable") => "Off on your Mac",
        _ => "Not set up",
    }
}

/// A row of the list: what a touch on it chooses, its words, why it cannot be had, and whether it answers now.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub choice: Choice,
    pub name: String,
    pub why: String,
    pub on: bool,
}
impl Row {
    pub fn can(&self) -> bool {
        self.why.is_empty()
    }
    /// What it says: its name, or only why there is none (the label over it says whose it would be).
    pub fn words(&self) -> &str {
        if self.name.is_empty() { &self.why } else { &self.name }
    }
}
/// Rows that belong together, with the label over them. One list, on the agent's pages and in Settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub label: &'static str,
    pub rows: Vec<Row>,
    /// They are the steps of one thing: how hard the model thinks.
    pub steps: bool,
}

/// A row of the list that comes out of the field's first key (560 of the canvas): who answers, and under it whose it is or why it cannot be had.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub choice: Choice,
    pub name: String,
    pub under: String,
    pub can: bool,
}
/// Where somebody answers who has no name of a model: a Mac that only says who.
fn place(id: &str) -> &'static str {
    match id {
        "local" => "On your Mac",
        _ => "Online",
    }
}

#[derive(Clone)]
pub struct ModelOption {
    pub id: String,
    pub available: bool,
    pub reason: String,
    /// What it has to choose from, the one that answers, and how hard it thinks. Empty: it is one model, or the Mac is an older one.
    pub models: Vec<Model>,
    pub model: Option<String>,
    pub level: Option<String>,
    /// The one that was chosen is not in its list any more: the account does not have it.
    pub gone: Option<String>,
}
/// A model by its name, where only what it is called among machines is known: "gpt-6.3-astra" is GPT-6.3 Astra.
fn named(id: &str) -> String {
    let mut out = String::new();
    for (n, part) in id.split('-').enumerate() {
        if n > 0 {
            out.push(if out.ends_with("GPT") && part.starts_with(|c: char| c.is_ascii_digit()) { '-' } else { ' ' });
        }
        if part.eq_ignore_ascii_case("gpt") {
            out.push_str("GPT");
        } else {
            out.extend(part.chars().take(1).flat_map(char::to_uppercase).chain(part.chars().skip(1)));
        }
    }
    out
}
/// The sentence in the chat says that a model cannot be had: which one that is.
pub fn refused(sentence: &str) -> Option<&str> {
    let at = ["isn’t available", "isn't available", "is not available"].iter().find_map(|w| sentence.find(w))?;
    Some(sentence[..at].trim()).filter(|name| !name.is_empty() && sentence.contains("model"))
}
/// The label over the one short list of a Mac that names no models.
const ONE: &str = "Model";
/// What stands under the chosen model that cannot be had, and under the one that would answer in its place.
const GONE: &str = "Not on your account";
const INSTEAD: &str = "Touch to use this one";
/// So long the Mac may take from its yes to a list that has it.
const AGREED: Duration = Duration::from_secs(6);

pub struct ModelPicker {
    pub selected: Option<String>,
    pub options: Vec<ModelOption>,
    pub revision: String,
    sequence: u64,
    pub ready: bool,
    pub open: bool,
    pub error: String,
    pub pending: Option<(String, Instant)>,
    /// Who was asked for last.
    pub wanted: Option<String>,
    /// The same with its model: it stands there as chosen from the touch on, until the Mac's list has it, or an error says that it cannot be.
    asked: Option<Choice>,
    /// Since when the Mac has said yes to it and its list has it not.
    agreed: Option<Instant>,
    /// The list (its revision) it was asked for with. None: it was asked for a second time, and is not a third time.
    with: Option<String>,
    again: bool,
    /// Chosen while the Mac was still busy with the one before, or had not said its list: asked for as soon as it can be.
    next: Option<Choice>,
    /// What the Mac said last, also while it is away: who answered, and what there was to choose from.
    seen: Option<(String, Vec<ModelOption>)>,
    /// How hard each model thought when it answered last, by what it is ("codex/gpt-6.2-sol"): chosen again, it does so again, and the key says so at once.
    own: Vec<(String, String)>,
    /// Where the list lies for the phone's settings, and what the Mac said last (told.rs).
    pub files: (String, String),
    pub uncertain: bool,
    /// The model an answer was refused with, by its name: the Mac's list need not say which one was chosen.
    pub refused: String,
}
/// What there is to choose from, as the Mac tells it. None when it is not to be understood.
fn read_options(options: &[Value]) -> Option<Vec<ModelOption>> {
    let mut parsed = Vec::new();
    for id in IDS {
        let Some(option) = options.iter().find(|o| o["id"] == id) else {
            if REQUIRED_IDS.contains(&id) {
                return None;
            }
            continue;
        };
        let Some(available) = option["available"].as_bool() else {
            return None;
        };
        // (names go into a setting and a file: nothing but plain letters)
        let plain = |v: &Value, most: usize| v.as_str().filter(|s| !s.is_empty() && s.len() <= most && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-:".contains(&b))).map(String::from);
        let models: Vec<Model> = option["models"].as_array().map_or(Vec::new(), |all| {
            all.iter()
                .filter_map(|m| {
                    let id = plain(&m["id"], 64)?;
                    let name: String = m["name"].as_str().unwrap_or(&id).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
                    let levels = m["levels"].as_array().map_or(Vec::new(), |l| l.iter().filter_map(|v| plain(v, 16)).take(5).collect());
                    Some(Model { id, name, levels, usable: m["usable"] != false })
                })
                .take(12)
                .collect()
        });
        parsed.push(ModelOption {
            id: id.into(),
            available,
            reason: option["reason"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(100)
                .collect(),
            model: plain(&option["model"], 64).filter(|id| models.iter().any(|m| m.id == *id)),
            gone: plain(&option["model"], 64).filter(|id| !models.is_empty() && !models.iter().any(|m| m.id == *id)),
            level: plain(&option["level"], 16),
            models,
        });
    }
    Some(parsed)
}

impl ModelPicker {
    pub fn new() -> Self {
        Self {
            selected: None,
            options: Vec::new(),
            revision: String::new(),
            sequence: 0,
            ready: false,
            open: false,
            error: String::new(),
            pending: None,
            wanted: None,
            asked: None,
            agreed: None,
            with: None,
            again: false,
            next: None,
            seen: None,
            own: Vec::new(),
            files: (super::told::LIST.into(), super::told::KEPT.into()),
            uncertain: false,
            refused: String::new(),
        }
    }
    pub fn disconnected(&mut self) {
        self.uncertain = self.pending.is_some() || self.uncertain;
        self.selected = None;
        self.options.clear();
        self.revision.clear();
        self.sequence = 0;
        self.ready = false;
        self.open = false;
        self.pending = None;
        (self.asked, self.agreed, self.with, self.again) = (None, None, None, false);
        self.next = None;
        self.error.clear();
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn blocks_send(&self) -> bool {
        self.pending() || self.uncertain || self.selected.as_deref() == Some("bro")
    }
    pub fn receive(&mut self, value: &Value) -> bool {
        if let Some(request) = value["request_id"].as_str() {
            if self.pending.as_ref().map(|(id, _)| id.as_str()) != Some(request) {
                return false;
            }
        }
        let Some(selected) = value["selected"].as_str().filter(|id| IDS.contains(id) || *id == "bro") else {
            return false;
        };
        let Some(revision) = value["revision"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256)
        else {
            return false;
        };
        let Some(options) = value["options"].as_array() else {
            return false;
        };
        let Some(parsed) = read_options(options) else {
            return false;
        };
        if selected != "bro" && !parsed.iter().any(|o| o.id == selected) {
            return false;
        }
        // Authenticated records can cross when the direct and relay paths
        // overlap. A late receipt may settle our request but cannot roll
        // selection back to an older snapshot.
        let sequence = value["sequence"].as_u64().unwrap_or(0);
        if self.sequence > 0 && sequence <= self.sequence {
            if value["request_id"].is_string() {
                self.pending = None;
                if value["error"].as_str().is_some_and(|e| !e.is_empty()) {
                    self.asked = None;
                }
                self.stands();
                return true;
            }
            return false;
        }
        self.sequence = sequence;
        self.selected = Some(selected.into());
        self.revision = revision.into();
        self.options = parsed;
        self.seen = Some((selected.into(), self.options.clone()));
        for (who, model, level) in self.options.iter().filter_map(|o| Some((o.id.clone(), o.model.clone()?, o.level.clone()?))).collect::<Vec<_>>() {
            self.thinks(&who, &model, &level);
        }
        self.ready = true;
        self.uncertain = false;
        if value["request_id"].is_string() {
            self.pending = None;
        }
        self.error = value["error"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(140)
            .collect();
        if selected == "bro" { self.error = "This model is unavailable. Choose another model.".into(); }
        // (refused because the list had changed meanwhile: here is the new one, and nobody has to choose again)
        if !self.error.is_empty() && value["request_id"].is_string() && self.next.is_none() && self.with.take().is_some_and(|with| with != revision) {
            (self.next, self.again) = (self.asked.clone(), true);
            self.error.clear();
        }
        self.stands();
        if !self.error.is_empty() {
            self.open = true;
        }
        true
    }
    pub fn choose(&mut self, id: &str, now: Instant) -> Result<Value, String> {
        if !self.ready {
            return Err("Connect your Mac to choose a model.".into());
        }
        if self.pending() {
            return Err("Waiting for your Mac to change models…".into());
        }
        let Some(option) = self.options.iter().find(|option| option.id == id) else {
            return Err("Unknown model.".into());
        };
        if !option.available {
            return Err(if option.reason.is_empty() {
                "This model is unavailable on your Mac.".into()
            } else {
                option.reason.clone()
            });
        }
        if self.selected.as_deref() == Some(id) {
            self.open = false;
            return Err(String::new());
        }
        let request = super::secure::hex(&super::secure::random::<16>());
        self.pending = Some((request.clone(), now));
        self.wanted = Some(id.into());
        self.error.clear();
        self.open = false;
        Ok(json!({"t":"select_chat_model","id":id,"revision":self.revision,"request_id":request}))
    }
    /// The Mac said how it is. What was chosen here goes on standing there until its list has it: a list it sent before it heard of the choice,
    /// or while it still goes over to it, does not bring the old name back. An error does.
    fn stands(&mut self) {
        if self.pending.is_some() || self.next.is_some() {
            return;
        }
        let has = self.asked.as_ref().is_none_or(|c| self.said().is_some_and(|s| c.is(&s)));
        if has || !self.error.is_empty() {
            (self.asked, self.agreed) = (None, None);
        }
    }
    pub fn timed_out(&mut self, now: Instant) -> bool {
        // (it said yes, and nothing came of it)
        if self.pending.is_none() && self.next.is_none() && self.asked.is_some() {
            if now.saturating_duration_since(*self.agreed.get_or_insert(now)) < AGREED {
                return false;
            }
            (self.asked, self.agreed) = (None, None);
            self.error = "The model did not change. Try again.".into();
            return true;
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_duration_since(*at) >= Duration::from_secs(15))
        {
            self.pending = None;
            (self.asked, self.agreed) = (None, None);
            self.next = None;
            self.ready = false;
            self.uncertain = true;
            self.error = "The model did not change. Try again.".into();
            return true;
        }
        false
    }
    /// This model thinks so hard from now on.
    fn thinks(&mut self, who: &str, model: &str, level: &str) {
        let key = format!("{who}/{model}");
        self.own.retain(|o| o.0 != key);
        self.own.push((key, level.into()));
        // (as many as a Mac can name)
        let over = self.own.len().saturating_sub(60);
        self.own.drain(..over);
    }

    // ------------------------------------------------------------ as the pages have it

    /// What answers now, as it is to be seen: what was just asked for, else what the Mac said last. None: it never said.
    pub fn now(&self) -> Option<Choice> {
        self.asked.clone().or_else(|| self.said())
    }
    /// Who answers as the Mac said it last.
    fn said(&self) -> Option<Choice> {
        let (who, options) = self.seen.as_ref()?;
        let o = options.iter().find(|o| o.id == *who)?;
        Some(Choice { who: who.clone(), model: o.model.clone(), level: o.model.as_ref().and(o.level.clone()) })
    }
    fn model(&self, who: &str, id: &str) -> Option<&Model> {
        self.seen.as_ref()?.1.iter().find(|o| o.id == who)?.models.iter().find(|m| m.id == id)
    }
    /// What the Mac said last, to be kept; and taken up again after a restart, until the Mac says how it is now.
    pub fn kept(&self) -> Option<Value> {
        let (who, options) = self.seen.as_ref()?;
        let options: Vec<Value> = options
            .iter()
            .map(|o| {
                let models: Vec<Value> = o.models.iter().map(|m| json!({"id": m.id, "name": m.name, "levels": m.levels, "usable": m.usable})).collect();
                json!({"id": o.id, "available": o.available, "reason": o.reason, "models": models, "model": o.model.as_ref().or(o.gone.as_ref()), "level": o.level})
            })
            .collect();
        Some(json!({"selected": who, "options": options}))
    }
    pub fn recall(&mut self, text: &str) {
        let Ok(v) = serde_json::from_str::<Value>(text) else { return };
        let (Some(who), Some(options)) = (v["selected"].as_str(), v["options"].as_array().and_then(|o| read_options(o))) else { return };
        if self.seen.is_none() && options.iter().any(|o| o.id == who) {
            self.seen = Some((who.into(), options));
        }
    }
    /// The Mac is not this phone's any more.
    pub fn forget(&mut self) {
        let files = std::mem::take(&mut self.files);
        *self = Self { files, ..Self::new() };
    }

    /// The ways in which the one that answers can think: what it is ("codex/gpt-6.2-sol"), the names of all its levels, lightest first, and which of them it is, if anybody has said that yet. None: it has none to
    /// choose from. (A Mac with an older Violet Agent, 1.4.12, names no models and no levels, and takes no notice of a level that is asked for: it says yes, and nothing changes. So there is nothing to set here.)
    ///
    /// (28 December, the owner's phone: "GPT-6.3 Astra isn’t available on your ChatGPT account right now. Choose another model." And there was nothing to choose with: where the chosen model cannot be had, or is in no list, there was
    /// no slider at all, and nobody said why.) Then these are the levels of the one that would answer in its place (`instead`).
    pub fn levels(&self) -> Option<(String, Vec<String>, Option<usize>)> {
        let now = self.sets()?;
        let model = now.model.as_ref().and_then(|id| self.model(&now.who, id)).filter(|m| m.levels.len() > 1)?;
        let at = model.levels.iter().position(|l| now.level.as_ref() == Some(l));
        let names = model.levels.iter().map(|l| level(l)).collect();
        Some((Choice { level: None, ..now }.key(), names, at))
    }
    /// The one whose level is set: that which answers, or the one in its place.
    fn sets(&self) -> Option<Choice> {
        self.instead().or_else(|| self.now())
    }
    /// The service that answers, if it can be had.
    fn serves(&self, who: &str) -> Option<&ModelOption> {
        self.seen.as_ref()?.1.iter().find(|o| o.id == who && o.available)
    }
    /// The chosen model cannot be had, or nobody knows it: this one of the same service would answer in its place, as hard as it did when it answered last, else in the middle. It is only offered: a touch on it or on its slider
    /// chooses it. None: what is chosen answers, or there is none that can be set. (One of another service is never offered so: the chat would go to somebody else.)
    pub fn instead(&self) -> Option<Choice> {
        let now = self.now()?;
        let own = self.serves(&now.who)?;
        if now.model.as_ref().is_some_and(|id| own.models.iter().any(|m| m.id == *id && m.usable)) {
            return None;
        }
        let last = |m: &Model| self.own.iter().rposition(|o| o.0 == format!("{}/{}", now.who, m.id));
        let can = || own.models.iter().filter(|m| m.usable && m.levels.len() > 1);
        let model = can().filter(|m| last(m).is_some()).max_by_key(|m| last(m)).or_else(|| can().next())?;
        let level = last(model).map(|n| self.own[n].1.clone()).filter(|l| model.levels.contains(l));
        Some(Choice { who: now.who, model: Some(model.id.clone()), level: level.or_else(|| model.levels.get((model.levels.len() - 1) / 2).cloned()) })
    }
    /// The name of the chosen model that cannot be had. None: it can.
    fn gone(&self) -> Option<String> {
        let now = self.now()?;
        let own = self.serves(&now.who).filter(|o| !o.models.is_empty())?;
        match &now.model {
            Some(id) => own.models.iter().find(|m| m.id == *id && !m.usable).map(|m| m.name.clone()),
            None => own.gone.as_deref().map(named).or_else(|| Some(self.refused.clone()).filter(|n| !n.is_empty())),
        }
    }
    /// Another one has to be chosen before anybody answers, as far as one knows here: a Mac that names no models does not say.
    pub fn stuck(&self) -> bool {
        self.gone().is_some() || self.now().and_then(|n| self.serves(&n.who).map(|o| o.models.is_empty())).unwrap_or(false)
    }
    /// Why there is nothing in the list to say how hard anybody thinks. None: there is, or nobody has said yet what there is at all.
    pub fn no_levels(&self) -> Option<&'static str> {
        let (_, options) = self.seen.as_ref()?;
        if options.iter().all(|o| o.models.is_empty()) {
            return Some("Violet Agent on your Mac is an older one. Which model answers, and how hard it thinks, is set there.");
        }
        let some = options.iter().any(|o| o.available && o.models.iter().any(|m| m.usable && m.levels.len() > 1));
        (!some).then_some("How hard they think cannot be set for any of these.")
    }
    /// How hard the one that answers thinks: the names of its levels, and which of them it is. None: it has none to choose from, or nobody has said yet how hard.
    pub fn hard(&self) -> Option<(Vec<String>, usize)> {
        let (_, names, at) = self.levels().filter(|_| self.instead().is_none())?;
        Some((names, at?))
    }
    /// The Mac names a model whose level can be set.
    pub fn sets_levels(&self) -> bool {
        self.seen.as_ref().is_some_and(|s| s.1.iter().any(|o| o.models.iter().any(|m| m.levels.len() > 1)))
    }
    /// The one that answers, thinking as hard as its level `n` says.
    pub fn with_level(&self, n: usize) -> Option<Choice> {
        let now = self.sets()?;
        let level = self.model(&now.who, now.model.as_ref()?)?.levels.get(n)?.clone();
        Some(Choice { level: Some(level), ..now })
    }

    /// Its name, for the key in the field: the model's own, or who it is.
    pub fn name(&self) -> String {
        let Some(now) = self.now() else { return "Model".into() };
        now.model.as_ref().and_then(|id| self.model(&now.who, id)).map(|m| m.name.clone()).or_else(|| self.gone()).unwrap_or_else(|| label(&now.who).into())
    }

    /// Everything there is to choose from, as the list shows it. Empty until the Mac said it once. `there`: it is there now.
    pub fn groups(&self, there: bool) -> Vec<Group> {
        let Some((_, options)) = &self.seen else { return Vec::new() };
        let (now, sets) = (self.now().unwrap_or_default(), self.sets().unwrap_or_default());
        let named = options.iter().any(|o| !o.models.is_empty());
        let mut out: Vec<Group> = Vec::new();
        for (id, group) in [("local", "On your Mac"), ("codex", "ChatGPT"), ("claude", "Claude"), ("antigravity", "Google")] {
            let Some(o) = options.iter().find(|o| o.id == id) else { continue };
            // (a service nobody has set up is not worth a row, but for the ones everybody knows)
            if matches!(id, "claude" | "antigravity") && !o.available {
                continue;
            }
            let row = |model: Option<&Model>, name: &str, why: &str| {
                let choice = Choice { who: id.into(), model: model.map(|m| m.id.clone()), level: None };
                let on = now.who == id && (model.is_none() || now.model == choice.model);
                Row { choice, name: name.into(), why: if why.is_empty() && !there { "Not connected".into() } else { why.into() }, on }
            };
            let rows: Vec<Row> = if !o.available {
                vec![row(None, if named { "" } else { label(id) }, why_not(id, &o.reason))]
            } else if o.models.is_empty() {
                vec![row(None, label(id), "")]
            } else {
                o.models.iter().map(|m| row(Some(m), &m.name, if m.usable { "" } else { "Not available" })).collect()
            };
            // (a Mac that names no models has one short list: a label for each would say everything twice)
            if named {
                out.push(Group { label: group, rows, steps: false });
            } else if let Some(all) = out.first_mut() {
                all.rows.extend(rows);
            } else {
                out.push(Group { label: ONE, rows, steps: false });
            }
            // how hard the one that answers thinks, where it can be chosen
            let levels = sets.model.as_ref().filter(|_| now.who == id).and_then(|m| o.models.iter().find(|x| x.id == *m)).filter(|m| m.levels.len() > 1);
            if let Some(m) = levels {
                let rows = m.levels.iter().map(|l| Row { choice: Choice { who: id.into(), model: Some(m.id.clone()), level: Some(l.clone()) }, name: level(l), why: if there { String::new() } else { "Not connected".into() }, on: sets == now && now.level.as_ref() == Some(l) }).collect();
                out.push(Group { label: "Thinking", rows, steps: true });
            }
        }
        out
    }

    /// The same as one list with nothing over it. Whatever the Mac is, there is no name in it that the Mac did not say.
    pub fn lines(&self, there: bool) -> Vec<Line> {
        let groups = self.groups(there);
        let named = groups.first().is_some_and(|g| g.label != ONE);
        let (now, instead) = (self.now().unwrap_or_default(), self.instead().map(|c| Choice { level: None, ..c }));
        // (a chosen one that is in no list stands first among those of its service, as one that cannot be had)
        let mut gone = self.gone().filter(|_| now.model.is_none());
        let mut lines = Vec::new();
        for g in groups.iter().filter(|g| !g.steps) {
            for r in &g.rows {
                let own = label(&r.choice.who);
                let name = if r.name.is_empty() { own.to_string() } else { r.name.clone() };
                let whose = if named && name != own { g.label } else { place(&r.choice.who) };
                if let Some(name) = gone.take_if(|_| r.choice.who == now.who) {
                    lines.push(Line { choice: Choice { level: None, ..now.clone() }, name, under: if there { GONE } else { whose }.into(), can: false });
                }
                // (that none of them can be had without the Mac is not said four times)
                let why = match &r.choice {
                    _ if !there => "",
                    c if r.on && !r.can() && c.model.is_some() => GONE,
                    c if instead.as_ref() == Some(c) => INSTEAD,
                    _ => r.why.as_str(),
                };
                lines.push(Line { choice: r.choice.clone(), name, under: if why.is_empty() { whose.into() } else { why.into() }, can: r.can() });
            }
        }
        lines
    }

    /// What one says to somebody else having the chat from now on. None: nothing changes hands, and nothing is asked.
    pub fn asks(&self, choice: &Choice) -> Option<&'static str> {
        about(&choice.who).filter(|_| self.now().is_none_or(|n| n.who != choice.who))
    }

    /// What was chosen meanwhile, now that the Mac can be asked.
    pub fn waiting(&mut self) -> Option<Choice> {
        let next = self.next.take_if(|_| self.pending.is_none() && self.ready)?;
        self.asked = None;
        Some(next)
    }

    /// Choose: what goes to the Mac, or None when it answers already or cannot be asked yet. The choice stands from now on.
    pub fn pick(&mut self, choice: &Choice, now: Instant) -> Option<Value> {
        let was = self.now();
        let mut choice = choice.clone();
        // another model thinks as hard as it did when it answered last; one that never did, as hard as the one before it, if it can; else in its own way
        if choice.level.is_none() {
            let can = |l: &String| choice.model.as_ref().and_then(|m| self.model(&choice.who, m)).is_some_and(|m| m.levels.contains(l));
            let key = choice.key();
            let own = self.own.iter().find(|o| o.0 == key).map(|o| o.1.clone()).filter(can);
            // (the one that is offered in the place of another as its slider says)
            let offered = self.instead().filter(|i| i.who == choice.who && i.model == choice.model).and_then(|i| i.level);
            choice.level = own.or(offered).or_else(|| was.as_ref().and_then(|w| w.level.clone()).filter(can));
        }
        if let (Some(model), Some(level)) = (&choice.model, &choice.level) {
            self.thinks(&choice.who, model, level);
        }
        if was.as_ref() == Some(&choice) && self.next.is_none() {
            return None;
        }
        if self.pending.is_some() || !self.ready {
            self.next = Some(choice.clone());
            self.asked = Some(choice);
            return None;
        }
        let request = super::secure::hex(&super::secure::random::<16>());
        let mut v = json!({"t": "select_chat_model", "id": choice.who, "revision": self.revision, "request_id": request});
        if let Some(model) = &choice.model {
            v["model"] = model.as_str().into();
            if let Some(level) = &choice.level {
                v["level"] = level.as_str().into();
            }
        }
        self.pending = Some((request, now));
        self.wanted = Some(choice.who.clone());
        self.with = (!std::mem::take(&mut self.again)).then(|| self.revision.clone());
        (self.asked, self.agreed) = (Some(choice), None);
        self.error.clear();
        Some(v)
    }

    // Keep the right edge clear of the mic, with room for every full provider name.
    pub(super) fn button() -> (f32, f32) {
        (260. - 132., 132.)
    }
    fn visible_ids(&self) -> Vec<&'static str> {
        if self.options.is_empty() {
            return IDS.to_vec();
        }
        IDS.iter()
            .copied()
            .filter(|id| self.options.iter().any(|o| o.id == *id))
            .collect()
    }
    fn popup_layout(&self, tools_y: f32) -> (f32, f32, f32, Vec<&'static str>) {
        let visible = self.visible_ids();
        let row_h = 42.;
        let height = if visible.len() <= 4 {
            236.
        } else {
            44. + visible.len() as f32 * row_h + 24.
        };
        let top = tools_y - height - 10.;
        (top, height, row_h, visible)
    }

    pub fn draw(&self, cv: &mut violet::Canvas, f: &fp::Typography, tools_y: f32) {
        let d = fp::look().opposite;
        let (ink, dim, key) = (d.ink_1, d.ink_2, d.key_well);
        let (x, width) = ModelPicker::button();
        fp::plate(cv, fp::bounds(x, tools_y + 3., width, 32.), key);
        let text = if self.pending() {
            "Changing"
        } else {
            self.selected.as_deref().map(label).unwrap_or("Model")
        };
        f.label_mid(
            cv,
            fp::t().caption,
            text,
            x + 4.,
            x + width - 20.,
            tools_y + 10.,
            if self.ready { ink } else { dim },
        );
        fp::icon(cv, "chevron-down", x + width - 18., tools_y + 14., 10., dim);
        if !self.open {
            return;
        }
        let (top, height, row_h, visible) = self.popup_layout(tools_y);
        fp::plate(cv, fp::bounds(20., top, 320., height), key);
        f.label(cv, fp::t().label, "Choose model", 32., top + 12., ink);
        for (i, id) in visible.iter().enumerate() {
            let y = top + 44. + i as f32 * row_h;
            let option = self.options.iter().find(|option| option.id == *id);
            let available = self.ready && option.is_some_and(|option| option.available);
            let title = label(id);
            if self.selected.as_deref() == Some(*id) {
                fp::icon(cv, "check", 312., y + 4., 12., ink);
            }
            f.label(
                cv,
                fp::t().body,
                title,
                32.,
                y,
                if available { ink } else { dim },
            );
            let reason = if !self.ready {
                ""
            } else {
                option
                    .filter(|o| !o.available)
                    .map(|o| {
                        if o.reason.is_empty() {
                            "Unavailable on your Mac"
                        } else {
                            o.reason.as_str()
                        }
                    })
                    .unwrap_or("")
            };
            if !reason.is_empty() {
                f.label(
                    cv,
                    fp::t().caption,
                    &f.fit(fp::t().caption, reason, 292.),
                    32.,
                    y + 21.,
                    dim,
                );
            }
        }
        let status = if self.pending() {
            "Waiting for your Mac…"
        } else if !self.ready && self.error.is_empty() {
            "Connect your Mac to choose a model."
        } else if self
            .options
            .iter()
            .any(|o| !o.available && o.reason == self.error)
        {
            ""
        } else {
            &self.error
        };
        if !status.is_empty() {
            f.label(
                cv,
                fp::t().caption,
                &f.fit(fp::t().caption, status, 292.),
                32.,
                top + height - 24.,
                dim,
            );
        }
    }
}
impl super::Agent {
    pub(crate) fn receive_chat_models(&mut self, value: &Value) {
        if self.session.is_some() && self.models.receive(value) {
            // Picker failures belong to the open picker. Copying them into
            // the composer would hide a send error and survive dismissal.
            self.clear_model_wait_notice();
            self.dirty = true;
            if crate::faceplate::pages::on() {
                // (what the Mac could not do is said over the field, unless something else is)
                if !self.models.error.is_empty() && self.composer.message.is_empty() {
                    self.composer.message = self.models.error.clone();
                }
                if let Some(next) = self.models.waiting() {
                    self.choose(&next);
                }
            }
        }
    }
    fn clear_model_wait_notice(&mut self) {
        if matches!(
            self.composer.message.as_str(),
            "The model did not change. Try again." | "Wait for the model change to finish."
        ) {
            self.composer.message.clear();
        }
    }
    pub(crate) fn invalidate_chat_models(&mut self) {
        self.clear_model_wait_notice();
        self.models.disconnected();
    }
    fn show_picker_error(&mut self, message: &str) {
        self.models.open = true;
        self.models.error = message.into();
    }
    pub(crate) fn poll_chat_models(&mut self, now: Instant) {
        if self.models.timed_out(now) {
            self.composer.message = self.models.error.clone();
            if self.session.is_some() {
                self.send_json_sure(json!({"t":"chat_models"}));
            }
            self.dirty = true;
        }
    }
    pub(crate) fn submit_model_choice(&mut self, id: &str) {
        if !self.chat.pending.is_empty() {
            self.show_picker_error("Wait for your messages to send.");
            return;
        }
        if self.session.is_none() {
            self.show_picker_error("Connect your Mac to choose a model.");
            return;
        }
        match self.models.choose(id, Instant::now()) {
            Ok(request) => {
                self.send_json_sure(request);
            }
            Err(error) => {
                if !error.is_empty() {
                    self.show_picker_error(&error);
                }
            }
        }
    }
    pub(crate) fn model_tap(&mut self, x: f32, y: f32, tools_y: f32) -> bool {
        if self.models.open {
            let (top, _, row_h, visible) = self.models.popup_layout(tools_y);
            self.models.open = false;
            self.models.error.clear();
            let rows_end = top + 44. + visible.len() as f32 * row_h;
            if (20. ..340.).contains(&x) && (top + 44. ..rows_end).contains(&y) {
                let index = ((y - top - 44.) / row_h) as usize;
                if let Some(id) = visible.get(index) {
                    if !self.chat.pending.is_empty() {
                        self.show_picker_error("Wait for your messages to send.");
                    } else if self.session.is_none() || !self.models.ready {
                        self.show_picker_error("Connect your Mac to choose a model.");
                    } else if self.models.pending() {
                        self.models.open = true;
                    } else if let Some(option) =
                        self.models.options.iter().find(|option| option.id == *id)
                    {
                        if !option.available {
                            self.models.error.clear();
                            self.models.open = true;
                        } else if self.models.selected.as_deref() != Some(*id) {
                            self.submit_model_choice(id);
                        }
                    }
                }
            }
            self.dirty = true;
            return true;
        }
        let (left, width) = ModelPicker::button();
        if (left..left + width).contains(&x) && (tools_y..tools_y + 38.).contains(&y) {
            self.models.open = true;
            self.composer.attachment_menu = false;
            self.dirty = true;
            fp::feel::haptic("press");
            return true;
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> Value {
        json!({"t":"chat_models","selected":"local","revision":"r1","options":[{"id":"local","available":true},{"id":"bro","available":false,"reason":"Sign in on Mac"},{"id":"codex","available":true},{"id":"claude","available":true},{"id":"antigravity","available":true}]})
    }
    #[test]
    fn claude_can_be_chosen_and_acknowledged() {
        let mut picker = ModelPicker::new();
        assert!(picker.receive(&state()));
        let request = picker.choose("claude", Instant::now()).unwrap();
        assert_eq!(request["id"], "claude");
        let mut ack = state();
        ack["selected"] = json!("claude");
        ack["request_id"] = request["request_id"].clone();
        ack["revision"] = json!("r2");
        assert!(picker.receive(&ack));
        assert_eq!(picker.selected.as_deref(), Some("claude"));
        assert!(!picker.pending());
    }
    #[test]
    fn antigravity_can_be_chosen_and_acknowledged() {
        let mut picker = ModelPicker::new();
        assert!(picker.receive(&state()));
        let request = picker.choose("antigravity", Instant::now()).unwrap();
        assert_eq!(request["id"], "antigravity");
        let mut ack = state();
        ack["selected"] = json!("antigravity");
        ack["request_id"] = request["request_id"].clone();
        ack["revision"] = json!("r2");
        assert!(picker.receive(&ack));
        assert_eq!(picker.selected.as_deref(), Some("antigravity"));
        assert!(!picker.pending());
    }
    #[test]
    fn mac_ack_owns_selection_and_unavailable_choice_explains_why() {
        let mut picker = ModelPicker::new();
        assert!(picker.receive(&state()));
        assert_eq!(
            picker.choose("bro", Instant::now()).unwrap_err(),
            "Unknown model."
        );
        let request = picker.choose("codex", Instant::now()).unwrap();
        assert_eq!(picker.selected.as_deref(), Some("local"));
        assert!(picker.pending());
        let mut ack = state();
        ack["selected"] = json!("codex");
        ack["request_id"] = request["request_id"].clone();
        ack["revision"] = json!("r2");
        assert!(picker.receive(&ack));
        assert_eq!(picker.selected.as_deref(), Some("codex"));
        assert!(!picker.pending());
    }
    #[test]
    fn late_ack_does_not_overwrite_a_newer_mac_choice() {
        let mut p = ModelPicker::new();
        let mut v = state();
        v["sequence"] = json!(1);
        assert!(p.receive(&v));
        let request = p.choose("codex", Instant::now()).unwrap();
        v["revision"] = json!("new");
        v["sequence"] = json!(3);
        assert!(p.receive(&v));
        v["revision"] = json!("old");
        v["sequence"] = json!(2);
        v["selected"] = json!("codex");
        assert!(!p.receive(&v));
        v["request_id"] = request["request_id"].clone();
        assert!(p.receive(&v));
        assert!(!p.pending());
        assert_eq!(p.selected.as_deref(), Some("local"));
        assert_eq!(p.revision, "new");
        p.disconnected();
        v.as_object_mut().unwrap().remove("request_id");
        assert!(p.receive(&v));
        assert_eq!(p.selected.as_deref(), Some("codex"));
    }
    #[test]
    fn reconnect_and_timeout_reject_old_ack_and_prevent_offline_change() {
        let mut picker = ModelPicker::new();
        picker.receive(&state());
        let now = Instant::now();
        let request = picker.choose("codex", now).unwrap();
        assert!(picker.timed_out(now + Duration::from_secs(16)));
        assert!(!picker.ready);
        let mut ack = state();
        ack["request_id"] = request["request_id"].clone();
        assert!(!picker.receive(&ack));
        picker.disconnected();
        assert!(picker.selected.is_none());
        assert!(picker.choose("local", now).is_err());
        assert!(!picker.receive(&ack));
    }

    /// The list out of the field's key has two lines in every row, says nothing twice, and names nothing the Mac did not name.
    #[test]
    fn every_mac_has_its_list_as_it_is_drawn() {
        let said = |v: Value, there: bool| {
            let mut p = ModelPicker::new();
            assert!(p.receive(&v));
            let words = |l: Vec<Line>| l.into_iter().map(|l| format!("{} / {}{}", l.name, l.under, if l.can { "" } else { " (no)" })).collect::<Vec<_>>();
            (words(p.lines(there)), p.hard())
        };
        // Violet Agent 31, that only says who answers
        let old = json!({"t": "chat_models", "selected": "local", "revision": "r1", "options": [{"id": "local", "label": "Violet", "available": true, "reason": ""}, {"id": "bro", "label": "Bro", "available": false, "reason": "Set up Bro on your Mac first."},
            {"id": "codex", "label": "ChatGPT", "available": true, "reason": ""}, {"id": "claude", "label": "Claude", "available": true, "reason": ""}, {"id": "antigravity", "label": "Antigravity", "available": false, "reason": "Sign in to Google Antigravity on your Mac first."}]});
        assert_eq!(said(old.clone(), true), (vec!["Inkling / On your Mac".to_string(), "ChatGPT / Online".into(), "Claude / Online".into()], None));
        assert_eq!(said(old, false).0, ["Inkling / On your Mac (no)", "ChatGPT / Online (no)", "Claude / Online (no)"]);
        // ours, with the models of each
        let model = |id: &str, name: &str, levels: &[&str]| json!({"id": id, "name": name, "levels": levels});
        let new = json!({"t": "chat_models", "selected": "codex", "revision": "r1", "options": [{"id": "local", "available": true}, {"id": "bro", "available": true}, {"id": "claude", "available": true, "models": [model("opus", "Opus 5.6", &[])], "model": "opus"},
            {"id": "codex", "available": true, "models": [model("sol", "GPT-6.2 Sol", &["low", "medium", "high"]), model("astra", "GPT-6 Astra", &[])], "model": "sol", "level": "medium"}]});
        let hard = Some((["Low", "Medium", "High"].map(String::from).to_vec(), 1));
        assert_eq!(said(new.clone(), true), (vec!["Inkling / On your Mac".to_string(), "GPT-6.2 Sol / ChatGPT".into(), "GPT-6 Astra / ChatGPT".into(), "Opus 5.6 / Claude".into()], hard.clone()));
        // (the Mac is away: the key says how it was)
        assert_eq!(said(new.clone(), false).1, hard);
        // a level is asked for by its place among them
        let mut p = ModelPicker::new();
        assert!(p.receive(&new));
        assert_eq!(p.with_level(2).map(|c| c.key()).as_deref(), Some("codex/sol/high"));
        assert_eq!(p.with_level(3), None);
        // one that has a single level, or none, or whose level nobody said, has no second key
        for (models, level) in [(json!([model("sol", "Sol", &["low"])]), json!("low")), (json!([model("sol", "Sol", &[])]), json!(null)), (json!([model("sol", "Sol", &["low", "high"])]), json!(null))] {
            let mut v = new.clone();
            (v["options"][3]["models"], v["options"][3]["level"]) = (models, level);
            assert_eq!(said(v, true).1, None);
        }
        // a level this phone does not know is there by its own name
        let mut v = new;
        v["options"][3]["models"] = json!([model("sol", "Sol", &["low", "ultra"])]);
        v["options"][3]["level"] = json!("ultra");
        assert_eq!(said(v, true).1, Some((vec!["Low".into(), "Ultra".into()], 1)));
        // nobody has said anything yet
        assert_eq!((ModelPicker::new().lines(true), ModelPicker::new().hard(), ModelPicker::new().with_level(0)), (vec![], None, None));
    }

    /// ChatGPT with two models, one of which answers; what the Mac says of itself, or to the request `id`.
    fn list(n: u64, revision: &str, model: &str, id: Option<&str>, error: Option<&str>) -> Value {
        let models: Vec<Value> = ["sol", "terra"].iter().map(|m| json!({"id": m, "name": m, "levels": ["low", "high"]})).collect();
        let mut v = json!({"t": "chat_models", "sequence": n, "selected": "codex", "revision": revision, "options": [
            {"id": "local", "available": true}, {"id": "bro", "available": false}, {"id": "codex", "available": true, "models": models, "model": model, "level": "low"}]});
        for (key, word) in [("request_id", id), ("error", error)] {
            if let Some(word) = word {
                v[key] = word.into();
            }
        }
        v
    }
    fn terra() -> Choice {
        Choice { who: "codex".into(), model: Some("terra".into()), level: None }
    }

    /// From the touch on it is the new one, whatever lists the Mac sends until its own has it: the name changes once.
    #[test]
    fn what_was_chosen_does_not_go_back_and_forth() {
        let mut p = ModelPicker::new();
        let begin = Instant::now();
        assert!(p.receive(&list(1, "r1", "sol", None, None)));
        assert_eq!(p.name(), "sol");
        let id = p.pick(&terra(), begin).unwrap()["request_id"].as_str().unwrap().to_string();
        for v in [list(2, "r1", "sol", None, None), list(3, "r1", "sol", Some(&id), None), list(4, "r1", "sol", None, None), list(5, "r2", "terra", None, None), list(6, "r2", "terra", None, None)] {
            assert_eq!(p.name(), "terra");
            assert!(p.receive(&v) && !p.timed_out(begin));
        }
        assert_eq!((p.name().as_str(), p.asked.is_none(), p.pending()), ("terra", true, false));
        // chosen on the Mac meanwhile, it is that one
        assert!(p.receive(&list(7, "r3", "sol", None, None)) && p.name() == "sol");
        // a yes that nothing comes of is told, and is no choice any more
        let id = p.pick(&terra(), begin).unwrap()["request_id"].as_str().unwrap().to_string();
        assert!(p.receive(&list(8, "r3", "sol", Some(&id), None)) && !p.timed_out(begin) && p.name() == "terra");
        assert!(!p.timed_out(begin + Duration::from_secs(5)) && p.timed_out(begin + Duration::from_secs(7)));
        assert_eq!((p.name().as_str(), p.error.is_empty()), ("sol", false));
    }

    /// Every model has how hard it thinks for itself: chosen again it is that, from the touch on. One that never answered takes over how hard the one before it thought.
    #[test]
    fn a_model_thinks_as_hard_as_it_did_before() {
        let mut p = ModelPicker::new();
        let now = Instant::now();
        let models = json!([{"id": "sol", "name": "Sol", "levels": ["low", "medium", "high"]}, {"id": "terra", "name": "Terra", "levels": ["low", "medium"]}, {"id": "astra", "name": "Astra", "levels": []}]);
        let mut n = 0;
        let mut says = |p: &mut ModelPicker, model: &str, level: Option<&str>, id: Option<&str>| {
            n += 1;
            let mut v = json!({"t": "chat_models", "sequence": n, "selected": "codex", "revision": format!("r{n}"), "options": [{"id": "local", "available": true}, {"id": "bro", "available": false}, {"id": "codex", "available": true, "models": models, "model": model, "level": level}]});
            if let Some(id) = id {
                v["request_id"] = id.into();
            }
            assert!(p.receive(&v));
        };
        let one = |m: &str, l: Option<&str>| Choice { who: "codex".into(), model: Some(m.into()), level: l.map(String::from) };
        let mut choose = |p: &mut ModelPicker, c: Choice| {
            let ask = p.pick(&c, now).unwrap();
            let (model, level) = (ask["model"].as_str().unwrap().to_string(), ask["level"].as_str().map(String::from));
            // (the key has it before the Mac has said anything)
            assert_eq!(p.hard().map(|h| h.0[h.1].to_lowercase()), level);
            says(p, &model, level.as_deref(), ask["request_id"].as_str());
            level
        };
        let first = json!({"t": "chat_models", "sequence": 0, "selected": "codex", "revision": "r0", "options": [{"id": "local", "available": true}, {"id": "bro", "available": false}, {"id": "codex", "available": true, "models": models, "model": "sol", "level": "medium"}]});
        assert!(p.receive(&first));
        assert_eq!(choose(&mut p, one("terra", None)).as_deref(), Some("medium"), "as hard as the one before it");
        assert_eq!(choose(&mut p, one("terra", Some("low"))).as_deref(), Some("low"));
        assert_eq!(choose(&mut p, one("sol", Some("high"))).as_deref(), Some("high"));
        assert_eq!(choose(&mut p, one("terra", None)).as_deref(), Some("low"), "its own, not that of the one before");
        assert_eq!(choose(&mut p, one("astra", None)), None);
        assert_eq!(choose(&mut p, one("sol", None)).as_deref(), Some("high"), "also after one that has none");
    }

    /// Refused because the list had changed since it was opened: it is asked for once more, by itself. Refused for another reason, or twice, it
    /// is not.
    #[test]
    fn a_choice_from_an_old_list_is_made_from_the_new_one() {
        let mut p = ModelPicker::new();
        let now = Instant::now();
        p.receive(&list(1, "r1", "sol", None, None));
        let id = p.pick(&terra(), now).unwrap()["request_id"].as_str().unwrap().to_string();
        assert!(p.receive(&list(2, "r2", "sol", Some(&id), Some("Models changed. Pick again."))));
        assert_eq!((p.name().as_str(), p.error.as_str()), ("terra", ""));
        let next = p.waiting().unwrap();
        let ask = p.pick(&next, now).unwrap();
        assert_eq!((ask["revision"].as_str(), ask["model"].as_str(), p.name().as_str()), (Some("r2"), Some("terra"), "terra"));
        let id = ask["request_id"].as_str().unwrap().to_string();
        assert!(p.receive(&list(3, "r3", "sol", Some(&id), Some("Models changed. Pick again."))) && p.waiting().is_none());
        assert_eq!((p.name().as_str(), p.error.as_str()), ("sol", "Models changed. Pick again."));
        let id = p.pick(&terra(), now).unwrap()["request_id"].as_str().unwrap().to_string();
        assert!(p.receive(&list(4, "r3", "sol", Some(&id), Some("Try again when the reply or task ends."))) && p.waiting().is_none());
        assert_eq!((p.name().as_str(), p.error.is_empty()), ("sol", false));
    }
}
