//! Phone ChatGPT backend. Agent owns the composer, keyboard, rendering and input loop.
#[cfg(feature="phone-voice")]
mod speech;
#[cfg(feature="phone-live")]
mod live;
pub(crate) mod timing;
mod support;
#[cfg(feature="phone-voice")]
mod playback;
#[cfg(all(feature="phone-voice",target_arch="aarch64",target_os="linux"))]
mod pool_alloc;
mod auth;
mod conversation;
mod app_model;
mod recovery;
pub(crate) fn recover_startup(token: &crate::llm::StartupRecovery) {
    recovery::run(token, std::path::Path::new("/data/agent.projects"));
}
mod history;
mod native;
mod os;
mod store_source;
mod projects;
mod responses;
mod phone_tools;

// Only pre-load existing caches. No capture, playback or network request.
// Loaders run off Home’s core on Fogona. A failed spawn or
// missing package falls back to the same on-demand loaders on first use.
#[cfg(feature="phone-live")]
fn warm_worker(name:&'static str,core:usize,_started:std::time::Instant,load:impl FnOnce()->Result<()>+Send+'static) {
    let _=std::thread::Builder::new().name(format!("warm-{name}")).spawn(move||{
        live::pin(core);
        let _result=load();
        #[cfg(feature="phone-timing")]
        println!("agent: warm {} ok={} elapsed_ms={}",name,_result.is_ok(),_started.elapsed().as_millis());
    });
}
mod chat_models;
use chat_models::ChatModels;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};
use violet::{
    device,
    keyboard,
    Canvas, Fonts, Rect,
};
type Result<T> = std::result::Result<T, &'static str>;
const LOGIN: Rect = Rect::new(48, 920, 672, 1020);
const MAC: Rect = Rect::new(48, 1044, 672, 1144);
const DISCONNECT: Rect = Rect::new(48, 1168, 672, 1268);
pub(crate) const TRAY_TOP: i32 = 1296;
const ACTION: Rect = Rect::new(244, 1440, 666, 1534);
const CANCEL: Rect = Rect::new(54, 1440, 224, 1534);
const RETRY: Rect = ACTION;
const WHITE: u32 = 0xfffafafa;
const SOFT: u32 = 0xffb0b0b4;
const DARK: u32 = 0xff050505;
const WELL: u32 = 0xff1c1c1e;
enum Update {
    Login(Result<()>),
    Delta(conversation::Ticket, String),
    Tool(conversation::Ticket),
    Reply(conversation::Ticket, Result<responses::Reply>, bool),
    ModelsReady,
    Logout(Result<()>),
    OsTried(std::result::Result<String, String>),
    Installed(std::result::Result<(), String>, String, String),
}
#[derive(PartialEq, Clone, Copy)]
enum Busy {
    Idle,
    Login,
    Logout,
    Reply,
    Install,
}

enum Action {
    Install(AppPlan),
    Os(os::Plan),
}
enum AppPlan {
    Python(projects::InstallPlan),
    Native(native::Plan),
}
impl AppPlan {
    fn details(&self) -> (&str, bool) {
        match self {
            Self::Python(p) => (&p.project.title, p.restored.is_some()),
            Self::Native(p) => (&p.source.title, p.restored.is_some()),
        }
    }

    fn install(self) -> Update {
        match self {
            Self::Python(p) => Update::Installed(projects::install(&p), p.project.name, p.project.title),
            Self::Native(p) => Update::Installed(native::install(&p), p.source.name, p.source.title),
        }
    }
}
struct Page {
    account: Option<String>,
    settings: bool,
    paired: bool,
    busy: Busy,
    notice: &'static str,
    draft: String,
    lines: Vec<(bool, String)>,
    conversation: conversation::Session,
    partial: String,
    models: ChatModels,
    loading_models: bool,
    retry: bool,
    action: Option<Action>,

}
fn app(catalog: &str, wanted: &str) -> Option<(String, String)> {
    let mut matches = catalog
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(name, title)| {
            crate::secure_name(name)
                && !matches!(*name, "violet-auth" | "home")
                && (name.eq_ignore_ascii_case(wanted.trim())
                    || title.eq_ignore_ascii_case(wanted.trim()))
        });
    let (name, title) = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    Some((name.into(), title.into()))
}

// Resolve against the current Home catalog again when the reply arrives.
// Like a Mac launch, this is an explicit open, never a post-install auto-open.
fn open_requested(catalog: &str, wanted: &str, sys: impl FnOnce(&str) -> String) -> String {
    let Some((name, title)) = app(catalog, wanted) else {
        return "I couldn’t find a unique match on Home.".into();
    };
    let label = if title.is_empty() { &name } else { &title };
    if sys(&format!("open /apps/{name} explicit")) == "ok" {
        format!("Opened {label}.")
    } else {
        format!("Couldn’t open {label}.")
    }
}

fn show_notes(mut sys: impl FnMut(&str) -> String) -> String {
    if sys("set ui.whatsnew open") == "ok" && sys("home") == "ok" {
        "Showing release notes.".into()
    } else {
        "Couldn’t show release notes.".into()
    }
}

fn button(c: &mut Canvas, f: &Fonts, r: Rect, label: &str, prominent: bool) {
    c.round_rect(
        r,
        r.height() as f32 / 2.,
        if prominent { WHITE } else { 0xff303032 },
    );
    let face = f.medium(29.);
    face.centered(
        c,
        &face.fit(label, r.width() - 26),
        r.x0,
        r.x1,
        (r.y0 + r.y1) / 2 + 10,
        if prominent { DARK } else { WHITE },
    );
}

impl Page {
    fn new(account: Option<String>, paired: bool) -> Self {

        let conversation = conversation::Session::open(std::path::PathBuf::from("/data/agent.conversations"), account.as_ref().and_then(|_| auth::conversation_scope()));
        let lines = conversation.lines();
        let notice = conversation.notice();
        Self {
            settings: account.is_none(),
            account,
            paired,
            busy: Busy::Idle,
            notice,
            draft: String::new(),
            lines,
            models: ChatModels::open(conversation.scope(), std::path::Path::new("/data")),
            loading_models: false,
            conversation,
            partial: String::new(),
            retry: false,
            action: None,

        }
    }
    fn draw(&mut self, c: &mut Canvas, f: &Fonts) {
        let small = f.regular(28.);
        if self.settings {
            use violet::faceplate::ring;
            c.fill(c.bounds(), DARK);
            f.medium(28.).draw(c, "‹ Home", 48, 124, SOFT);
            let connected = self.account.is_some();
            let waiting = self.busy == Busy::Login;
            ring::draw(c, 180., 194., 112., ring::Mode::Idle, ring::clock(), WHITE);
            let (title, detail) = if waiting {
                ("Finish signing in", "Continue in the browser. You’ll return to this chat automatically.")
            } else if let Some(account) = &self.account {
                ("ChatGPT on this phone", account.as_str())
            } else {
                ("Chat on this phone", "Sign in with ChatGPT in your browser. Messages go directly to OpenAI. Your chat stays on this phone.")
            };
            f.medium(51.).draw(c, title, 48, 624, WHITE);
            for (i, line) in crate::wrap(&small, detail, 618).iter().take(4).enumerate() {
                small.draw(c, line, 48, 694 + i as i32 * 40, SOFT);
            }
            if waiting {
                button(c, f, LOGIN, "Cancel sign-in", false);
            } else if self.busy == Busy::Logout {
                small.draw(c, "Signing out…", 48, 984, WHITE);
            } else {
                button(c, f, LOGIN, if connected { "Back to chat" } else { "Continue with ChatGPT" }, true);
                button(c, f, MAC, if self.paired { "Use paired Mac" } else { "Pair a Mac" }, false);
                if connected { button(c, f, DISCONNECT, "Sign out of ChatGPT", false); }
            }
            for (i, line) in crate::wrap(&small, self.notice, 620).iter().take(5).enumerate() {
                small.draw(c, line, 48, 1322 + i as i32 * 38, SOFT);
            }
            return;
        }
        c.fill(Rect::new(0, TRAY_TOP, 720, 1600), DARK);
        c.round_rect(Rect::new(16, TRAY_TOP+10, 704, 1576), 52., WELL);
        let (title, label) = match &self.action {
            Some(Action::Os(_)) => ("System update", "Try OS change"),
            Some(Action::Install(p)) => {
                let (title, restore) = p.details();
                (title, if restore { "Restore" } else { "Install" })
            }
            None => (if self.notice.is_empty() { "Request failed" } else { self.notice }, "Retry"),
        };
        let face = f.medium(32.);
        face.draw(c, &face.fit(title, 608), 54, 1387, WHITE);
        button(c, f, CANCEL, "Cancel", false);
        button(c, f, ACTION, label, true);
    }
    /// Reuse the built-in draft/send contract without replacing an unfinished
    /// draft or an action awaiting approval. The files stay queued while busy.
    fn receive_handoff_from(&mut self, ask: &str, send: &str) -> Option<bool> {
        if self.account.is_none() || self.busy != Busy::Idle || self.action.is_some()
            || !self.draft.trim().is_empty() {
            return None;
        }
        let draft = crate::faceplate::Composer::take_send_from(ask);
        let immediate = crate::faceplate::Composer::take_send_from(send);
        // Like paired chat, an explicit send takes precedence over a draft;
        // consume both so the older draft cannot replay at the next focus.
        if let Some((request, auto_send)) = immediate.map(|s| (s, true))
            .or_else(|| draft.map(|s| (s, false))) {
            self.settings = false;
            self.draft = request;
            self.retry = false;
            self.notice = "";
            Some(auto_send)
        } else {
            Some(false)
        }
    }
    fn send(&mut self, tx: mpsc::SyncSender<Update>, retry: bool) {
        if self.busy != Busy::Idle || self.settings || self.action.is_some() {
            return;
        }
        if !retry {
            if self.draft.trim().is_empty() {
                return;
            }
            if self.retry {
                self.lines.pop();
            }
            self.lines.push((true, std::mem::take(&mut self.draft)));
            if self.lines.len() > 15 {
                self.lines.drain(..2);
            }
        }
        self.busy = Busy::Reply;
        self.retry = false;
        self.notice = "";
        self.partial.clear();
        let lines = self.lines.clone();
        let ticket = self.conversation.begin(lines.last().map(|(_,s)|s.as_str()).unwrap_or(""));
        if matches!(self.models.snapshot(), Some(Err(_))) { self.models.invalidate(); }
        let models = self.models.clone();
        std::thread::spawn(move || {
            let tracing = timing::active();
            if tracing { timing::mark("request",0); }
            let (mut last,mut count)=(0,0);
            let mut invalidate = false;
            let r = responses::ask(&lines, &models, &mut invalidate, |s| {
                if tracing && !s.is_empty() {
                    last = device::monotonic_us();
                    count += 1;
                    if count==1 {timing::at("first_delta",last,s.len());}
                }
                let _ = tx.send(Update::Delta(ticket, s.into()));
            }, || { let _ = tx.send(Update::Tool(ticket)); });
            if tracing {
                if count>0 { timing::at("last_delta",last,count); }
                timing::mark("reply_ready",count);
            }
            let _ = tx.send(Update::Reply(ticket, r, invalidate));
        });
    }
    fn start_install(&mut self, plan: AppPlan, tx: mpsc::SyncSender<Update>) {
        self.busy = Busy::Install;
        self.notice = "Installing…";
        std::thread::spawn(move || {
            let _ = tx.send(plan.install());
        });
    }

    // Read the same live preference as paired delivery when the build is ready.
    // Restores always ask, even when ordinary app updates install automatically.
    fn offer(&mut self, plan: Result<AppPlan>, auto_apps: impl FnOnce() -> bool) -> Option<AppPlan> {
        let plan = match plan {
            Ok(plan) => plan,
            Err(e) => {
                self.notice = e;
                self.retry = true;
                return None;
            }
        };
        let (title, restore) = plan.details();
        let text = if restore {
            format!("Restore {title}? Its saved data will stay on this phone.")
        } else if auto_apps() {
            return Some(plan);
        } else {
            format!("{title} is ready. Tap Install to put it on this phone.")
        };
        self.lines.push((false, text));
        self.action = Some(Action::Install(plan));
        None
    }

    fn finish_text(&mut self, ticket: conversation::Ticket, scope: Option<&str>, text: String) {
        let saved = match scope {
            Some(key) => auth::with_conversation_scope(key, || self.conversation.finish(ticket, Some(&text), Some(key))),
            None => self.conversation.finish(ticket, Some(&text), None),
        };
        if let Err(e) = saved { self.notice = e; }
        self.lines.push((false, text));
    }
    fn update(&mut self, event: Update, tx: &mpsc::SyncSender<Update>) {
        let mut ready = None;
        match event {
            Update::Tool(_) => return,
            Update::Delta(ticket, s) => {
                if !self.conversation.accepts(ticket) { return; }
                self.partial.push_str(&s);
                return;
            }
            Update::ModelsReady => {
                self.loading_models = false;
                return;
            }
            Update::Reply(ticket, reply, invalidate) => {
                if !self.conversation.accepts(ticket) { return; }
                let current_scope = auth::conversation_scope();
                if current_scope.as_deref() != self.conversation.scope() {
                    self.conversation.discard_memory();
                    self.lines.clear();
                    self.partial.clear();
                    self.busy = Busy::Idle;
                    self.notice = "ChatGPT account changed. Reopen Agent.";
                    return;
                }
                if invalidate { self.models.invalidate(); }
                self.partial.clear();
                match reply {
                    Ok(responses::Reply::Text(t)) => self.finish_text(ticket, current_scope.as_deref(), t),
                    Ok(responses::Reply::Open(wanted)) => {
                        let text = open_requested(
                            &std::fs::read_to_string("/apps/.home").unwrap_or_default(),
                            &wanted, violet::sys,
                        );
                        self.finish_text(ticket, current_scope.as_deref(), text);
                    }
                    Ok(responses::Reply::OsNotes) => {
                        self.finish_text(ticket, current_scope.as_deref(), show_notes(violet::sys));
                    }
                    Ok(responses::Reply::Os(p)) => {
                        self.lines.push((false, p.summary.clone()));
                        self.action = Some(Action::Os(p));
                    }
                    Ok(responses::Reply::Native(p)) => ready = self.offer(Ok(AppPlan::Native(p)), crate::auto_apps_on),
                    Ok(responses::Reply::Project(p)) => ready = self.offer(projects::prepare(p).map(AppPlan::Python), crate::auto_apps_on),
                    Ok(responses::Reply::Restore(name, revision)) => {
                        if native::has_project(&name) {
                            ready = self.offer(native::prepare_restore(&name, &revision).map(AppPlan::Native), || false);
                        } else {
                            ready = self.offer(projects::prepare_restore(&name, &revision).map(AppPlan::Python), || false);
                        }
                    }
                    Ok(responses::Reply::Read { .. } | responses::Reply::Device { .. }) => {
                        self.notice = "Tool request did not complete.";
                        self.retry = true;
                    }
                    Err(e) => {
                        self.notice = e;
                        self.retry = true
                    }
                }
                if self.conversation.accepts(ticket) {
                    let _ = self.conversation.finish(ticket, None, current_scope.as_deref());
                }
            }
            Update::Login(r) => {
                self.account = auth::account();
                self.conversation = conversation::Session::open(std::path::PathBuf::from("/data/agent.conversations"), self.account.as_ref().and_then(|_| auth::conversation_scope()));
                self.lines = self.conversation.lines();
                self.partial.clear();
                self.action = None;
                self.models = ChatModels::open(self.conversation.scope(), std::path::Path::new("/data"));
                if r.is_ok() && self.account.is_some() {
                    self.settings = false;
                }
                self.notice = r.err().unwrap_or_else(|| {
                    if self.conversation.notice().is_empty() { "Connected. ChatGPT plan usage is enabled." }
                    else { self.conversation.notice() }
                });
            }
            Update::OsTried(r) => {
                self.lines.push((false, match r {
                    Ok(message) => message,
                    Err(e) => format!("Couldn’t stage the OS trial: {e}"),
                }));
                self.notice = "";
            }
            Update::Installed(r, _, title) => {
                self.notice = "";
                let message = match r {
                    Ok(()) => format!("Installed {title} on this phone."),
                    Err(e) if e.starts_with("App installed;") => e,
                    Err(e) => format!("Couldn’t install {title}: {e}"),
                };
                self.lines.push((false, message));
            }
            Update::Logout(r) => {
                *self = Self::new(auth::account(), self.paired);
                self.conversation.discard_memory();
                self.lines.clear();
                self.notice = r.err().unwrap_or("Signed out of Violet Agent.");
            }
        }
        if let Some(plan) = ready {
            self.start_install(plan, tx.clone());
        } else {
            self.busy = Busy::Idle;
        }
    }
}

mod agent_ui;
pub(crate) use agent_ui::{Phone,Service};

#[test]
fn explicit_opens_use_the_home_package_and_report_the_actual_result() {
    let catalog = "calc\tCalculator\nnotes\tNotes\nother\tNotes\n";
    assert_eq!(open_requested(catalog, "Calculator", |command| {
        assert_eq!(command, "open /apps/calc explicit");
        "ok".into()
    }), "Opened Calculator.");
    assert_eq!(open_requested(catalog, "calc", |_| "error busy".into()), "Couldn’t open Calculator.");
    for name in ["Notes", "missing", "../calc"] {
        open_requested(catalog, name, |_| panic!("unexpected open"));
    }
    let mut calls = Vec::new();
    assert_eq!(show_notes(|cmd| { calls.push(cmd.to_owned()); "ok".into() }), "Showing release notes.");
    assert_eq!(calls, ["set ui.whatsnew open", "home"]);
}

#[test]
fn only_resolve_a_unique_home_entry() {
    let catalog = "calculator\tCalculator\nsettings\tSettings\nother\tSettings\nagent\tAgent\nviolet-auth\tViolet Sign In\n../bad\tBad\n";
    assert_eq!(
        app(catalog, " calculator "),
        Some(("calculator".into(), "Calculator".into()))
    );
    for name in [
        "settings",
        "Missing",
        "Agent",
        "Violet Sign In",
        "Bad",
        "calculator\nopen /apps/settings",
    ] {
        assert_eq!(app(catalog, name), None);
    }
}

#[test]
fn builtin_handoffs_preserve_drafts_actions_and_submit_at_most_once() {
    let root = std::env::temp_dir().join(format!("standalone-handoff-{}", crate::secure::hex(&crate::secure::random::<8>())));
    std::fs::create_dir(&root).unwrap();
    let ask = root.join("ask");
    let send = root.join("send");
    let a = ask.to_str().unwrap();
    let b = send.to_str().unwrap();
    let mut page = Page::new(None, false);
    std::fs::write(&ask, "open counter").unwrap();
    assert_eq!(page.receive_handoff_from(a, b), None);
    assert!(ask.exists());
    page.account = Some("QA account".into());
    page.busy = Busy::Reply;
    assert_eq!(page.receive_handoff_from(a, b), None);
    page.busy = Busy::Idle;
    page.action = Some(Action::Install(AppPlan::Python(projects::test_install())));
    assert_eq!(page.receive_handoff_from(a, b), None);
    page.action = None;
    page.draft = "my unfinished words".into();
    assert_eq!(page.receive_handoff_from(a, b), None);
    assert_eq!(page.draft, "my unfinished words");
    assert!(ask.exists());
    page.draft.clear();
    assert_eq!(page.receive_handoff_from(a, b), Some(false));
    assert_eq!(page.draft, "open counter");
    assert!(!page.settings);
    assert!(!ask.exists());
    page.draft.clear();
    std::fs::write(&ask, "older draft").unwrap();
    std::fs::write(&send, " submit this once ").unwrap();
    assert_eq!(page.receive_handoff_from(a, b), Some(true));
    assert_eq!(page.draft, "submit this once");
    assert!(!ask.exists() && !send.exists());
    page.draft.clear();
    assert_eq!(page.receive_handoff_from(a, b), Some(false));
    assert!(page.draft.is_empty());
    std::fs::write(&send, "x".repeat(4097)).unwrap();
    std::fs::write(&ask, "valid draft").unwrap();
    assert_eq!(page.receive_handoff_from(a, b), Some(false));
    assert_eq!(page.draft, "valid draft");
    assert!(!send.exists());
    std::fs::remove_dir_all(root).unwrap();
}
