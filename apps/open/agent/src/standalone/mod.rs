//! Developer trial, entered before any Mac relay, microphone or speaker starts.
//! Existing built-in request handoffs enter this chat; Mac pairing stays unchanged.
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
mod projects;
mod responses;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use violet::{
    colors::*,
    device,
    keyboard::{self, Key, Keyboard},
    Canvas, Fonts, Rect, Screen,
};
type Result<T> = std::result::Result<T, &'static str>;
const LOGIN: Rect = Rect::new(54, 1060, 666, 1162);
const MAC: Rect = Rect::new(54, 1186, 666, 1288);
const DISCONNECT: Rect = Rect::new(54, 1312, 666, 1408);
const ACCOUNT: Rect = Rect::new(428, 74, 698, 158);
const NEW: Rect = Rect::new(230, 74, 426, 158);
const INPUT: Rect = Rect::new(36, keyboard::TOP - 114, 684, keyboard::TOP - 12);
const SEND: Rect = Rect::new(544, INPUT.y0 + 10, 674, INPUT.y1 - 10);
const ACTION: Rect = Rect::new(42, INPUT.y0 - 125, 512, INPUT.y0 - 34);
const CANCEL: Rect = Rect::new(526, ACTION.y0, 678, ACTION.y1);
const RETRY: Rect = Rect::new(510, ACTION.y0, 684, ACTION.y1);
enum Update {
    Login(Result<()>),
    Delta(conversation::Ticket, String),
    Reply(conversation::Ticket, Result<responses::Reply>, Option<String>),
    Logout(Result<()>),
    OsTried(std::result::Result<(), String>),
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
    Open(String, String),
    Install(projects::InstallPlan),
    Native(native::Plan),
    Os(os::Plan),
    OsNotes,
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
    model: Option<String>,
    retry: bool,
    action: Option<Action>,
    offset: i32,
    max_offset: i32,
    keyboard: Keyboard,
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

fn button(c: &mut Canvas, f: &Fonts, r: Rect, label: &str, prominent: bool) {
    c.round_rect(
        r,
        r.height() as f32 / 2.,
        if prominent { INK } else { PANEL },
    );
    let face = f.medium(29.);
    face.centered(
        c,
        &face.fit(label, r.width() - 26),
        r.x0,
        r.x1,
        (r.y0 + r.y1) / 2 + 10,
        if prominent { BACKGROUND } else { INK },
    );
}

impl Page {
    fn new(account: Option<String>, paired: bool) -> Self {
        let mut keyboard = Keyboard::with_action("Send");
        keyboard.stand();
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
            conversation,
            partial: String::new(),
            model: None,
            retry: false,
            action: None,
            offset: 0,
            max_offset: 0,
            keyboard,
        }
    }
    fn draw(&mut self, c: &mut Canvas, f: &Fonts) {
        c.fill(c.bounds(), BACKGROUND);
        let small = f.regular(25.);
        let body = f.regular(32.);
        button(c, f, violet::HOME_BOX, "‹ Home", false);
        if self.settings {
            let connected = self.account.is_some();
            let mut center = |s: &str, y, size, color| {
                let face = f.regular(size);
                face.centered(c, &face.fit(s, 630), 20, 700, y, color);
            };
            center("VIOLET  /  AGENT", 312, 25., MUTED);
            center(
                if connected {
                    "Your account"
                } else {
                    "How would you like to chat?"
                },
                438,
                44.,
                INK,
            );
            center(
                self.account
                    .as_deref()
                    .unwrap_or("Use ChatGPT directly on this phone"),
                530,
                32.,
                INK,
            );
            center(
                if connected {
                    "Usage limits and access are managed"
                } else {
                    "Sign in with OpenAI in the system browser."
                },
                630,
                28.,
                MUTED,
            );
            center(
                if connected {
                    "in ChatGPT settings."
                } else {
                    "Allow Violet Agent to use your ChatGPT plan."
                },
                675,
                28.,
                MUTED,
            );
            center("Messages go directly to OpenAI.", 770, 28., INK);
            center("Login and saved chat stay on this phone.", 815, 28., MUTED);
            center("New chat clears the conversation.", 858, 28., MUTED);
            if self.busy == Busy::Login {
                center("Waiting for the browser…", 988, 28., INK);
                button(c, f, LOGIN, "Cancel sign-in", false);
            } else if self.busy == Busy::Logout {
                center("Signing out…", 988, 28., INK);
            } else {
                button(
                    c,
                    f,
                    LOGIN,
                    if connected {
                        "Continue chat"
                    } else {
                        "Continue with ChatGPT"
                    },
                    true,
                );
                button(
                    c,
                    f,
                    MAC,
                    if self.paired {
                        "Use paired Mac"
                    } else {
                        "Pair with Mac"
                    },
                    false,
                );
                if connected {
                    button(c, f, DISCONNECT, "Sign out of ChatGPT", false);
                }
            }
            for (i, line) in crate::wrap(&small, self.notice, 640).iter().enumerate() {
                small.centered(c, line, 20, 700, 1460 + i as i32 * 34, INK);
            }
            return;
        }
        button(c, f, NEW, "New chat", false);
        button(c, f, ACCOUNT, "Account", false);
        small.centered(
            c,
            &small.fit(
                &format!(
                    "ChatGPT  ·  {}",
                    self.model.as_deref().unwrap_or("On your plan")
                ),
                620,
            ),
            0,
            720,
            218,
            MUTED,
        );
        let bottom = ACTION.y0 - 20;
        let mut rows = Vec::new();
        let mut y = 0;
        for (user, text) in self
            .lines
            .iter()
            .map(|(u, t)| (*u, t.as_str()))
            .chain((!self.partial.is_empty()).then_some((false, self.partial.as_str())))
        {
            for paragraph in text.lines() {
                for line in crate::wrap(&body, paragraph, 575) {
                    if body.width(&line) <= 598 {
                        rows.push((y, user, line));
                        y += 44;
                        continue;
                    }
                    // Also break long URLs and unspaced text.
                    let mut part = String::new();
                    for ch in line.chars() {
                        part.push(ch);
                        if body.width(&part) > 598 {
                            part.pop();
                            rows.push((y, user, std::mem::take(&mut part)));
                            y += 44;
                            part.push(ch);
                        }
                    }
                    rows.push((y, user, part));
                    y += 44;
                }
            }
            y += 32;
        }
        self.max_offset = (y - (bottom - 258)).max(0);
        self.offset = self.offset.clamp(0, self.max_offset);
        for (pos, user, text) in rows {
            let base = 290 + pos - self.max_offset + self.offset;
            if base >= 278 && base < bottom {
                body.draw(
                    c,
                    &text,
                    if user { 670 - body.width(&text) } else { 44 },
                    base,
                    if user { MUTED } else { INK },
                );
            }
        }
        if self.lines.is_empty() {
            f.medium(46.)
                .centered(c, "What’s on your mind?", 0, 720, 492, INK);
            small.centered(c, "Text chat · No Mac needed", 0, 720, 558, MUTED);
        }
        if let Some(action) = &self.action {
            let label = match action {
                Action::Open(_, title) => format!("Open {title}"),
                Action::Os(_) => "Try OS change".into(),
                Action::OsNotes => "Show OS note".into(),
                Action::Native(p) => format!(
                    "{} {}",
                    if p.restored.is_some() {
                        "Restore"
                    } else {
                        "Install"
                    },
                    p.source.title
                ),
                Action::Install(p) => format!(
                    "{} {}",
                    if p.restored.is_some() {
                        "Restore"
                    } else {
                        "Install"
                    },
                    p.project.title
                ),
            };
            button(c, f, ACTION, &label, true);
            button(c, f, CANCEL, "Cancel", false);
        } else {
            let msg = if self.busy == Busy::Reply {
                "Thinking…"
            } else {
                self.notice
            };
            let width = if self.retry { 440 } else { 620 };
            for (i, line) in crate::wrap(&small, msg, width).iter().take(3).enumerate() {
                small.draw(c, line, 46, ACTION.y0 + 25 + i as i32 * 32, MUTED);
            }
            if self.retry {
                button(c, f, RETRY, "Retry", false);
            }
        }
        c.round_rect(INPUT, 46., PANEL);
        let mut suffix = self.draft.chars().rev().take(42).collect::<Vec<_>>();
        suffix.reverse();
        let mut shown = suffix.into_iter().collect::<String>();
        while body.width(&shown) > 452 {
            shown.remove(0);
        }
        body.draw(
            c,
            if shown.is_empty() {
                "Message Violet"
            } else {
                &shown
            },
            64,
            INPUT.y0 + 63,
            if shown.is_empty() { MUTED } else { INK },
        );
        button(
            c,
            f,
            SEND,
            "Send",
            !self.draft.trim().is_empty() && self.busy == Busy::Idle,
        );
        self.keyboard.draw_dark(c, f);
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
            self.offset = 0;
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
        self.offset = 0;
        self.partial.clear();
        let lines = self.lines.clone();
        let ticket = self.conversation.begin(lines.last().map(|(_,s)|s.as_str()).unwrap_or(""));
        let mut model = self.model.clone();
        std::thread::spawn(move || {
            let r = responses::ask(&lines, &mut model, |s| {
                let _ = tx.send(Update::Delta(ticket, s.into()));
            });
            let _ = tx.send(Update::Reply(ticket, r, model));
        });
    }
    fn offer(&mut self, plan: Result<projects::InstallPlan>) {
        match plan {
            Ok(p) => {
                let text = if p.restored.is_some() {
                    format!(
                        "Restore {}? Its saved data will stay on this phone.",
                        p.project.title
                    )
                } else {
                    format!(
                        "{} is ready. Tap Install to put it on this phone.",
                        p.project.title
                    )
                };
                self.lines.push((false, text));
                self.action = Some(Action::Install(p));
            }
            Err(e) => {
                self.notice = e;
                self.retry = true;
            }
        }
    }
    fn offer_native(&mut self, plan: Result<native::Plan>) {
        match plan {
            Ok(p) => {
                let text = if p.restored.is_some() {
                    format!(
                        "Restore {} exactly? Its saved data will stay on this phone.",
                        p.source.title
                    )
                } else {
                    format!("{} compiled on this phone. Tap Install.", p.source.title)
                };
                self.lines.push((false, text));
                self.action = Some(Action::Native(p));
            }
            Err(e) => {
                self.notice = e;
                self.retry = true;
            }
        }
    }
    fn update(&mut self, event: Update) {
        match event {
            Update::Delta(ticket, s) => {
                if !self.conversation.accepts(ticket) { return; }
                self.partial.push_str(&s);
                return;
            }
            Update::Reply(ticket, reply, model) => {
                if !self.conversation.accepts(ticket) { return; }
                let current_scope = auth::conversation_scope();
                if current_scope.as_deref() != self.conversation.scope() {
                    self.conversation.discard_memory();
                    self.lines.clear();
                    self.partial.clear();
                    self.busy = Busy::Idle;
                    self.notice = "ChatGPT account changed; start a new chat.";
                    return;
                }
                self.model = model;
                self.partial.clear();
                match reply {
                    Ok(responses::Reply::Text(t)) => {
                        let saved = match current_scope.as_deref() {
                            Some(key) => auth::with_conversation_scope(key, || self.conversation.finish(ticket, Some(&t), Some(key))),
                            None => self.conversation.finish(ticket, Some(&t), None),
                        };
                        if let Err(e) = saved { self.notice = e; }
                        self.lines.push((false, t));
                    },
                    Ok(responses::Reply::Open(wanted)) => {
                        self.action = app(
                            &std::fs::read_to_string("/apps/.home").unwrap_or_default(),
                            &wanted,
                        )
                        .map(|(n, t)| Action::Open(n, t));
                        self.lines.push((
                            false,
                            if self.action.is_some() {
                                "Open this app?"
                            } else {
                                "I couldn’t find that app on Home."
                            }
                            .into(),
                        ));
                    }
                    Ok(responses::Reply::OsNotes) => { self.lines.push((false,"Show this system’s Home release note?".into())); self.action=Some(Action::OsNotes); }
                    Ok(responses::Reply::Os(p)) => {
                        self.lines.push((false, p.summary.clone()));
                        self.action = Some(Action::Os(p));
                    }
                    Ok(responses::Reply::Native(p)) => self.offer_native(Ok(p)),
                    Ok(responses::Reply::Project(p)) => self.offer(projects::prepare(p)),
                    Ok(responses::Reply::Restore(name, revision)) => {
                        if native::has_project(&name) {
                            self.offer_native(native::prepare_restore(&name, &revision));
                        } else {
                            self.offer(projects::prepare_restore(&name, &revision));
                        }
                    }
                    Ok(responses::Reply::Read { .. }) => {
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
                self.model = None;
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
                    Ok(()) => "OS change is staged as a trial. Restart from Settings to try it. Keep or Go Back uses the existing system controls.".into(),
                    Err(e) => format!("Couldn’t stage the OS trial: {e}"),
                }));
                self.notice = "";
            }
            Update::Installed(r, name, title) => {
                self.notice = "";
                let message = match r {
                    Ok(()) => format!("Installed {title} ({name}) on this phone."),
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
        self.busy = Busy::Idle;
    }
}

/// Continue into the Mac client only when explicitly selected.
pub fn run(screen: &mut Screen, ui: &device::Events, f: &Fonts, paired: bool, owner: &crate::llm::Owner) -> std::io::Result<()> {
    let (tx, rx) = mpsc::sync_channel(32);
    let mut page = Page::new(auth::account(), paired);
    let app_models = app_model::Session::start(owner, page.account.is_some())?;
    let mut cancel = Arc::new(AtomicBool::new(false));
    let mut canvas = screen.canvas();
    let mut dirty = true;
    let mut down = None;
    let mut handoff_pending = true;
    let mut focused = violet::fields(&violet::sys("status"))
        .get("focused")
        .is_none_or(|v| v == "1");
    loop {
        for msg in rx.try_iter() {
            page.update(msg);
            app_models.available(page.account.is_some() && page.busy != Busy::Logout);
            dirty = true;
        }
        if focused && handoff_pending {
            if let Some(auto_send) = page.receive_handoff_from("/tmp/.faceplate-ask", violet::faceplate::AGENT_SEND) {
                handoff_pending = false;
                if auto_send { page.send(tx.clone(), false); }
                dirty = true;
            }
        }
        let mut wait = Duration::from_millis(if page.busy == Busy::Idle { 250 } else { 36 });
        if focused && !page.settings {
            let (keys, redraw) = page.keyboard.tick();
            dirty |= redraw;
            for key in keys {
                dirty |= page.keyboard.press(key, &mut page.draft, 4096);
            }
            if let Some(next) = page.keyboard.next_tick() {
                wait = wait.min(next.saturating_duration_since(Instant::now()));
            }
        }
        if focused && dirty {
            page.draw(&mut canvas, f);
            screen.show_all(&canvas);
            dirty = false;
        }
        let e = match ui.recv_timeout(wait) {
            Ok(e) => e,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "Agent events ended.")),
            Err(_) => continue,
        };
        if e.focus_gained() {
            focused = true;
            handoff_pending = true;
            dirty = true;
            continue;
        }
        if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
            focused = false;
            down = None;
            page.keyboard.cancel();
            continue;
        }
        if !focused {
            continue;
        }
        let (x, y) = (e.x, e.y);
        if !page.settings {
            let keys = if let Some(k) = keyboard::from_event(&e) {
                vec![k]
            } else if y >= keyboard::TOP && down.is_none() {
                page.keyboard.touch(e.kind, x, y, &page.draft)
            } else {
                vec![]
            };
            if !keys.is_empty() || (y >= keyboard::TOP && down.is_none()) {
                for k in keys {
                    if k == Key::Go {
                        page.send(tx.clone(), false)
                    } else {
                        page.keyboard.press(k, &mut page.draft, 4096);
                    }
                }
                dirty = true;
                continue;
            }
        }
        if e.kind == device::TOUCH_DOWN {
            down = Some((x, y, page.offset));
            continue;
        }
        let Some((sx, sy, offset)) = down else {
            continue;
        };
        if e.kind == device::TOUCH_MOVE && !page.settings && sy > 220 && sy < ACTION.y0 {
            page.offset = (offset + y - sy).clamp(0, page.max_offset);
            dirty = true;
        }
        if e.kind != device::TOUCH_UP {
            continue;
        }
        down = None;
        if (x - sx).abs().max((y - sy).abs()) > 24 {
            continue;
        }
        let hit = |r: Rect| r.contains(sx, sy) && r.contains(x, y);
        dirty = true;
        if hit(violet::HOME_BOX) {
            violet::sys("home");
            continue;
        }
        if page.busy == Busy::Login && hit(LOGIN) {
            cancel.store(true, Ordering::Release);
            continue;
        }
        if page.busy != Busy::Idle {
            continue;
        }
        if page.settings {
            if hit(MAC) {
                return Ok(());
            }
            if hit(LOGIN) {
                if page.account.is_some() {
                    page.settings = false;
                    page.notice = "";
                    continue;
                }
                cancel = Arc::new(AtomicBool::new(false));
                let stop = cancel.clone();
                page.notice = "";
                page.busy = Busy::Login;
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Update::Login(auth::login(&stop)));
                });
            } else if hit(DISCONNECT) && page.account.is_some() {
                app_models.available(false);
                page.conversation.discard_memory();
                page.lines.clear();
                page.partial.clear();
                page.action = None;
                page.model = None;
                page.busy = Busy::Logout;
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Update::Logout(auth::disconnect()));
                });
            }
        } else if hit(ACCOUNT) {
            page.keyboard.cancel();
            page.settings = true;
        } else if hit(NEW) {
            page.notice = page.conversation.clear().err().unwrap_or("");
            page.lines.clear();
            page.partial.clear();
            page.action = None;
            page.model = None;
            page.retry = false;
            page.offset = 0;
        } else if hit(SEND) {
            page.send(tx.clone(), false);
        } else if page.action.is_some() {
            if hit(ACTION) {
                match page.action.take().unwrap() {
                    Action::Open(name, _) => {
                        let ok = violet::sys(&format!("open /apps/{name}")).starts_with("ok");
                        page.lines.push((
                            false,
                            if ok {
                                format!("Opened {name}.")
                            } else {
                                format!("Couldn’t open {name}.")
                            },
                        ));
                    }
                    Action::OsNotes => {
                        let _ = violet::sys("set ui.whatsnew open");
                        let _ = violet::sys("home");
                    }
                    Action::Os(mut p) => {
                        page.busy = Busy::Install;
                        page.notice = "Waiting for trusted OS approval…";
                        let updates = tx.clone();
                        std::thread::spawn(move || {
                            let _ = updates.send(Update::OsTried(os::try_image(&mut p)));
                        });
                    }
                    Action::Native(p) => {
                        page.busy = Busy::Install;
                        page.notice = "Installing…";
                        let updates = tx.clone();
                        std::thread::spawn(move || {
                            let result = native::install(&p);
                            let _ = updates.send(Update::Installed(
                                result,
                                p.source.name,
                                p.source.title,
                            ));
                        });
                    }
                    Action::Install(p) => {
                        page.busy = Busy::Install;
                        page.notice = "Installing…";
                        let updates = tx.clone();
                        std::thread::spawn(move || {
                            let r = projects::install(&p);
                            let _ =
                                updates.send(Update::Installed(r, p.project.name, p.project.title));
                        });
                    }
                }
            } else if hit(CANCEL) {
                page.action = None;
            }
        } else if page.retry && hit(RETRY) {
            page.send(tx.clone(), true);
        }
    }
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
    page.action = Some(Action::Open("qaorbit".into(), "Orbit Counter".into()));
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
