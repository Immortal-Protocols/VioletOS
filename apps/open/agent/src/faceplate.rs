use super::{Activity, Agent};
use violet::{
    faceplate::{
        self as fp,
        tokens,
        Typography,
    },
    keyboard::{Key, Keyboard},
    Canvas, Fonts,
};
const TIPS: [(&str, &str); 4] = [
    ("Build a weather", "application"),
    ("Make a mixtape", "for the evening"),
    ("Where is the", "nearest water?"),
    ("Go dark when the", "sun sets"),
];
pub struct Dictation {
    pub token: u32,
    pub ready: bool,
    pub finishing: bool,
    pub heard: String,
    pub began: std::time::Instant,
}
const ATTACHMENTS: [(&str, &str, &str); 4] = [
    ("A photo", "Photo", "image"),
    ("Take a picture", "Picture", "camera"),
    ("A file", "File", "file"),
    ("What is on screen", "This screen", "copy"),
];
/// The agent as a figure: the chosen form, fed with its voice, and when it was last drawn.
pub struct Figure {
    orb: fp::orb::Orb,
    voice: fp::voice::Voice,
    drawn: std::time::Instant,
}
/// A grille (round 20) and when it was last moved on.
pub struct Grille {
    pub tape: fp::tape::Tape,
    stepped: std::time::Instant,
}
impl Grille {
    pub fn new(w: f32, h: f32) -> Self {
        Grille { tape: fp::tape::Tape::new(w, h), stepped: std::time::Instant::now() }
    }
}
pub struct Composer {
    pub figure: std::cell::RefCell<Figure>,
    /// The agent's screen with the edge or voices chosen: the grille, large over an empty
    /// conversation, small between the two keys at the top once there is one.
    pub grille: std::cell::RefCell<Grille>,
    pub strip: std::cell::RefCell<Grille>,
    pub attachment_menu: bool,
    pub attachments: Vec<usize>,
    pub dictation: Option<Dictation>,
    pub draft: String,
    pub typing: bool,
    pub menu: bool,
    pub keys: Keyboard,
    pub message: String,
}
impl Composer {
    pub fn new() -> Self {
        Self {
            // 420 points on the first screen (HANDOFF, the agent's forms)
            figure: std::cell::RefCell::new(Figure {
                orb: fp::orb::Orb::new(420, fp::orb::Form::Orb),
                voice: fp::voice::Voice::default(),
                drawn: std::time::Instant::now(),
            }),
            grille: std::cell::RefCell::new(Grille::new(336., 88.)),
            strip: std::cell::RefCell::new(Grille::new(224., 48.)),
            attachment_menu: false,
            attachments: Vec::new(),
            dictation: None,
            draft: String::new(),
            typing: false,
            menu: false,
            keys: Keyboard::with_action("send"),
            message: String::new(),
        }
    }
    pub fn receive(&mut self) {
        let path = "/tmp/.faceplate-ask";
        if let Ok(request) = std::fs::read_to_string(path) {
            if !request.is_empty() && request.len() <= 4096 {
                self.draft = request;
                self.typing = true
            }
            let _ = std::fs::remove_file(path);
        }
    }
}
/// Where the first screen stands: the figure, the heading, the four suggestions. All of it
/// rides on the text box, which rides on the keyboard.
struct First {
    figure: f32,
    heading: f32,
    lines: Vec<String>,
    tips: f32,
}
const FIGURE: f32 = 96.;
impl Composer {
    fn first(&self, f: &Typography) -> First {
        let rows = self.field_rows(f).len();
        let module = tokens::module(tokens::device::HANDSET.width, tokens::layout::COLS_COMPACT);
        let tips = self.plate_y(rows) - tokens::layout::STACK_XL - tokens::layout::SEAM - 2. * module - tokens::layout::SEAM;
        let style = fp::t().readout_md;
        let lines = fp::parts::wrap(f, style, "or say what to build", tokens::device::HANDSET.width - 2. * tokens::layout::INSET);
        let heading = tips - tokens::layout::STACK_MD - 0.5 - style.line * (1 + lines.len()) as f32;
        First { figure: (heading - tokens::space::S20 - FIGURE).ceil(), heading, lines, tips }
    }
    /// Is the figure moving: the screen is then drawn again without waiting for news.
    pub fn lively(&self) -> bool {
        let figure = self.figure.borrow();
        figure.orb.lively() || figure.voice.lively() || self.grille.borrow().tape.lively() || self.strip.borrow().tape.lively()
    }
    fn tool_y(&self) -> f32 {
        if self.typing {
            520.
        } else {
            748.
        }
    }
    fn field_rows(&self, f: &Typography) -> Vec<String> {
        if self.draft.is_empty() || self.dictation.is_some() {
            return vec![String::new()];
        }
        let mut rows = Vec::new();
        let mut row = String::new();
        for ch in self.draft.chars() {
            if ch == '\n' {
                rows.push(std::mem::take(&mut row));
                continue;
            }
            row.push(ch);
            if f.width(fp::t().body, &row) > 312. && row.len() > ch.len_utf8() {
                row.pop();
                if let Some(space) = row.rfind(' ') {
                    let tail = row.split_off(space + 1);
                    row.pop();
                    rows.push(std::mem::replace(&mut row, tail));
                } else {
                    rows.push(std::mem::take(&mut row));
                }
                row.push(ch);
            }
        }
        rows.push(row);
        if rows.len() > 4 {
            rows.drain(..rows.len() - 4);
        }
        rows
    }
    fn field_y(&self, rows: usize) -> f32 {
        self.tool_y() - 8. - 24. * rows.max(1) as f32
    }
    fn plate_y(&self, rows: usize) -> f32 {
        self.field_y(rows) - 12. - if self.attachments.is_empty() { 0. } else { 32. }
    }
    fn chips(&self, f: &Typography) -> Vec<(usize, f32, f32)> {
        let mut x = 24.;
        self.attachments
            .iter()
            .map(|&i| {
                let w = f.width(fp::t().caption, ATTACHMENTS[i].1) + 26.;
                let pos = (i, x, w);
                x += w + 4.;
                pos
            })
            .collect()
    }
}
fn square(cv: &mut Canvas, x: f32, y: f32, side: f32, icon: &str, color: u32, ink: u32) {
    fp::plate(cv, fp::bounds(x, y, side, side), color);
    let size = if side < 36. { 16. } else { 20. };
    fp::icon(
        cv,
        icon,
        x + (side - size) / 2.,
        y + (side - size) / 2.,
        size,
        ink,
    )
}
fn lines(f: &Typography, t: &str, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for p in t.split('\n') {
        let mut line = String::new();
        for word in p.split_whitespace() {
            let next = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && f.width(fp::t().body, &next) > width {
                out.push(std::mem::take(&mut line));
                line = word.into()
            } else {
                line = next
            }
        }
        out.push(line)
    }
    out
}
pub fn pairing(a: &Agent, cv: &mut Canvas, f: &Typography) {
    cv.fill(cv.bounds(), fp::look().opposite.chassis);
    f.label(
        cv,
        fp::t().readout_md,
        "Pair with your Mac",
        24.,
        52.,
        fp::look().opposite.ink_1,
    );
    let relay = if a.relay_up {
        "Relay connected"
    } else {
        "Connecting to the relay"
    };
    if a.scanning.is_some() {
        super::draw_preview(cv, a.preview.as_ref(), super::PREVIEW);
    } else if let Some(inv) = &a.invitation {
        f.label(
            cv,
            fp::t().heading,
            &format!("Pairing with {}", inv.name),
            24.,
            300.,
            fp::look().opposite.ink_1,
        );
    } else {
        super::draw_qr(cv, &a.pairing_url(), fp::bounds(40., 150., 280., 280.));
        f.label(
            cv,
            fp::t().heading,
            "Open Violet Agent on your Mac",
            24.,
            470.,
            fp::look().opposite.ink_1,
        );
        f.label(
            cv,
            fp::t().body,
            "Show it this code to pair.",
            24.,
            505.,
            fp::look().opposite.ink_2,
        );
    }
    f.label(cv, fp::t().caption, relay, 24., 550., fp::look().opposite.ink_2);
    let button = |cv: &mut Canvas, r: violet::Rect, label: &str, fill, ink| {
        fp::plate(cv, r, fill);
        let x = (r.x0 + r.x1) as f32 / (2. * fp::SCALE) - f.width(fp::t().label, label) / 2.;
        f.label(
            cv,
            fp::t().label,
            label,
            x,
            (r.y0 + r.y1) as f32 / (2. * fp::SCALE) - fp::t().label.line / 2.,
            ink,
        );
    };
    let scan = a.scanning.is_some() || a.invitation.is_some();
    button(
        cv,
        super::SCAN_BOX,
        if scan {
            "Show my code instead"
        } else {
            "Scan the Mac’s code"
        },
        fp::look().opposite.key,
        fp::look().opposite.ink_1,
    );
    if a.emulator && !scan {
        button(
            cv,
            super::LOCAL_BOX,
            if a.local_pending {
                "Looking for this Mac…"
            } else {
                "Connect to this Mac"
            },
            fp::look().opposite.strong,
            fp::look().opposite.on_strong,
        );
    }
    if !a.status.is_empty() {
        cv.set_clip(fp::bounds(24., 103., 312., 30.));
        f.label(cv, fp::t().caption, &a.status, 24., 105., fp::look().opposite.ink_2);
        cv.reset_clip();
    }
}
pub fn draw(a: &Agent, cv: &mut Canvas, f: &Typography, fonts: &Fonts) {
    cv.fill(cv.bounds(), fp::look().opposite.chassis);
    let edit = &a.composer;
    let rows = edit.field_rows(f);
    let top = edit.plate_y(rows.len());
    let tools_y = edit.tool_y();
    let field_y = edit.field_y(rows.len());
    square(cv, 12., 40., 48., "chevron-up", fp::look().opposite.key, fp::look().opposite.ink_1);
    square(cv, 300., 40., 48., "plus", fp::look().opposite.key, fp::look().opposite.ink_1);
    if taped() && !(a.lines.iter().all(|(user, _)| !*user) && a.partial.is_none()) {
        // the grille, small, between the key that closes and the key for a new conversation
        draw_tape(a, cv, &edit.strip, 68., 40., true);
    }
    if a.lines.iter().all(|(user, _)| !*user) && a.partial.is_none() {
        // the first screen: the agent's figure at rest, the heading, four suggestions
        let first = edit.first(f);
        let style = fp::t().readout_md;
        let room = fp::parts::TOP + tokens::size::CONTROL_MD + tokens::space::S8;
        if taped() {
            // the grille, large over the empty conversation; the small one runs unseen, so it
            // is there, in step, when the first words come
            if first.figure >= room {
                draw_tape(a, cv, &edit.grille, tokens::layout::MARGIN, first.figure, true);
            }
            draw_tape(a, cv, &edit.strip, 68., 40., false);
        } else if first.figure >= room {
            draw_figure(a, cv, tokens::layout::MARGIN, first.figure, FIGURE);
        }
        if first.heading >= room {
            f.label(cv, style, "Ask,", tokens::layout::INSET, first.heading, fp::look().opposite.ink_1);
            for (i, line) in first.lines.iter().enumerate() {
                f.label(cv, style, line, tokens::layout::INSET, first.heading + style.line * (i + 1) as f32, fp::look().opposite.ink_3);
            }
        }
        let module = tokens::module(tokens::device::HANDSET.width, tokens::layout::COLS_COMPACT);
        for (i, (one, two)) in TIPS.iter().enumerate() {
            let x = tokens::layout::MARGIN + (2. * module + 2. * tokens::layout::SEAM) * (i % 2) as f32;
            let sy = first.tips + (module + tokens::layout::SEAM) * (i / 2) as f32;
            if sy < room {
                continue;
            }
            fp::tile(cv, fp::bounds(x, sy, 2. * module + tokens::layout::SEAM, module), fp::look().opposite.key);
            let words = format!("{one} {two}");
            for (n, line) in fp::parts::wrap(f, fp::t().label, &words, 2. * module + tokens::layout::SEAM - 2. * tokens::layout::PAD_LG).iter().enumerate() {
                f.label(cv, fp::t().label, line, x + tokens::layout::PAD_LG, sy + tokens::layout::PAD + fp::t().label.line * n as f32, fp::look().opposite.ink_1);
            }
        }
    } else {
        let mut bottom = top - 20.;
        cv.set_clip(fp::bounds(12., 100., 336., bottom - 100.));
        for (who, s) in a
            .lines
            .iter()
            .map(|(b, v)| (*b, v.as_str()))
            .chain(a.partial.as_deref().map(|s| (false, s)))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            let wrapped = lines(f, s, if who { 250. } else { 308. });
            let h = 24. * wrapped.len() as f32 + 24.;
            bottom -= h;
            let left = if who { 68. } else { 24. };
            if who {
                fp::plate(cv, fp::bounds(52., bottom, 296., h), fp::look().opposite.key)
            }
            for (i, row) in wrapped.iter().enumerate() {
                f.label(
                    cv,
                    fp::t().body,
                    row,
                    left,
                    bottom + 12. + i as f32 * 24.,
                    fp::look().opposite.ink_1,
                )
            }
            bottom -= 8.;
            if bottom < 100. {
                break;
            }
        }
        cv.reset_clip();
    }
    fp::plate(cv, fp::bounds(12., top, 336., tools_y + 40. - top), fp::look().opposite.key);
    for (index, x, w) in edit.chips(f) {
        fp::plate(cv, fp::bounds(x, top + 8., w, 24.), fp::look().opposite.key_well);
        f.label(
            cv,
            fp::t().caption,
            ATTACHMENTS[index].1,
            x + 6.,
            top + 11.,
            fp::look().opposite.ink_1,
        );
        fp::icon(cv, "close", x + w - 15., top + 14., 10., fp::look().opposite.ink_2);
    }
    cv.set_clip(fp::bounds(24., field_y, 312., 24. * rows.len() as f32));
    let entry = edit
        .dictation
        .as_ref()
        .map(|d| {
            if !d.heard.is_empty() {
                d.heard.as_str()
            } else if d.ready {
                "Listening…"
            } else if d.finishing {
                "Transcribing…"
            } else {
                "Starting dictation…"
            }
        })
        .unwrap_or_else(|| {
            if edit.draft.is_empty() {
                "Ask the agent"
            } else {
                &edit.draft
            }
        });
    if edit.dictation.is_some() {
        for i in 0..12 {
            let amplitude = edit
                .dictation
                .as_ref()
                .filter(|d| d.ready)
                .map_or(0., |_| a.level);
            let h = (20. * amplitude * (0.25 + 0.75 * ((i as f32 * 2.3).sin()).abs())).max(2.);
            cv.round_rect(
                fp::bounds(24. + 5. * i as f32, field_y + 12. - h / 2., 3., h),
                3.,
                fp::look().opposite.ink_1,
            );
        }
        f.label(cv, fp::t().caption, entry, 90., field_y + 3., fp::look().opposite.ink_1);
    } else if edit.draft.is_empty() {
        f.label(cv, fp::t().body, entry, 24., field_y, fp::look().opposite.ink_3)
    } else {
        for (i, row) in rows.iter().enumerate() {
            f.label(cv, fp::t().body, row, 24., field_y + 24. * i as f32, fp::look().opposite.ink_1);
        }
    }
    cv.reset_clip();
    square(cv, 20., tools_y, 32., "plus", fp::look().opposite.key_well, fp::look().opposite.ink_1);
    square(
        cv,
        272.,
        tools_y,
        32.,
        if edit.dictation.is_some() {
            "check"
        } else {
            "mic"
        },
        if edit.dictation.is_some() {
            fp::look().opposite.strong
        } else {
            fp::look().opposite.key_well
        },
        if edit.dictation.is_some() {
            fp::look().opposite.on_strong
        } else {
            fp::look().opposite.ink_1
        },
    );
    square(
        cv,
        308.,
        tools_y,
        32.,
        if !edit.draft.trim().is_empty() || !edit.attachments.is_empty() {
            "arrow-up"
        } else if taped() && a.home_session && !a.muted {
            // talking with it: the key stops (the grille is where the voice shows)
            "stop"
        } else {
            "wave"
        },
        fp::look().opposite.accent,
        fp::look().opposite.on_accent,
    );
    // with the edge or voices, your voice shows in the grille: no figure over the text box
    let over_box = if taped() { a.speaking || a.activity == Activity::Speaking || a.activity == Activity::Thinking } else { a.home_session || a.speaking || a.activity == Activity::Thinking };
    if over_box {
        // the agent's voice where its words will be: the chosen form, orange while it
        // thinks and speaks, ink while it listens
        let has_talk = !(a.lines.iter().all(|(user, _)| !*user) && a.partial.is_none());
        if has_talk {
            draw_figure(a, cv, tokens::layout::INSET, top - tokens::space::S16 - fp::voice::HEIGHT - tokens::space::S24, tokens::space::S24 + fp::voice::HEIGHT);
        }
    }
    if !edit.message.is_empty() {
        f.label(cv, fp::t().caption, &edit.message, 24., top - 22., fp::look().opposite.ink_2)
    }
    if edit.typing {
        edit.keys.draw_dark(cv, fonts)
    } else {
        fp::home_indicator(cv)
    }
    if edit.attachment_menu {
        let start = tools_y - 180.;
        fp::plate(cv, fp::bounds(20., start, 190., 176.), fp::b().key_pressed);
        for (i, (name, _, icon)) in ATTACHMENTS.iter().enumerate() {
            let y = start + i as f32 * 44.;
            fp::icon(cv, icon, 36., y + 12., 20., fp::g().ink_1);
            f.label(cv, fp::t().label, name, 68., y + 12., fp::g().ink_1);
        }
    }
    if edit.menu {
        let labels = menu(a);
        for (i, label) in labels.iter().enumerate() {
            let y = 97. + 52. * i as f32;
            fp::plate(cv, fp::bounds(92., y, 256., 48.), fp::look().opposite.key);
            f.label(cv, fp::t().body, label, 108., y + 12., fp::look().opposite.ink_1)
        }
    }
}
/// The edge or voices chosen: the agent's own screen shows its voice and yours in the grille
/// (`taped` in os/agent.js).
fn taped() -> bool {
    let look = fp::look();
    look.is("agentForm", "edge") || look.is("agentForm", "voices")
}

/// What the agent is doing, as the grille shows it.
fn phase(a: &Agent) -> fp::edge::Phase {
    if a.activity == Activity::Thinking {
        fp::edge::Phase::Thinking
    } else if a.speaking || a.activity == Activity::Speaking {
        fp::edge::Phase::Speaking
    } else if a.home_session && !a.muted {
        fp::edge::Phase::Listening
    } else {
        fp::edge::Phase::Idle
    }
}

/// Move a grille on with the two voices and, if `visible`, draw it at `x`, `y`.
fn draw_tape(a: &Agent, cv: &mut Canvas, grille: &std::cell::RefCell<Grille>, x: f32, y: f32, visible: bool) {
    let phase = phase(a);
    let agent = if phase == fp::edge::Phase::Speaking { a.out_level } else { 0. };
    let you = if phase == fp::edge::Phase::Listening && a.composer.dictation.is_none() { a.level } else { 0. };
    let mut g = grille.borrow_mut();
    let now = std::time::Instant::now();
    let dt = now.duration_since(g.stepped).as_secs_f32().min(0.05);
    g.stepped = now;
    g.tape.phase = phase;
    g.tape.reduced = fp::look().is("reduce", "on");
    g.tape.push(agent, you);
    g.tape.step(dt);
    if visible {
        let look = fp::look();
        g.tape.draw(cv, x, y, look.opposite.ink_1, look.opposite.accent);
    }
}

/// The agent in its chosen form (`agentForm`): two voices and the line are drawn as a voice,
/// the three figures as a figure of fine points. One colour: ink while it listens, accent
/// while it thinks and speaks.
fn draw_figure(a: &Agent, cv: &mut Canvas, x: f32, y: f32, side: f32) {
    let look = fp::look();
    let mut figure = a.composer.figure.borrow_mut();
    let now = std::time::Instant::now();
    let dt = now.duration_since(figure.drawn).as_secs_f32();
    figure.drawn = now;
    let (thinking, speaking) = (a.activity == Activity::Thinking, a.speaking || a.activity == Activity::Speaking);
    let listening = a.home_session && !a.muted && !speaking && !thinking;
    let color = if thinking || speaking { look.opposite.accent } else { look.opposite.ink_1 };
    let level = if thinking { 0. } else { a.level };
    match fp::orb::Form::chosen() {
        // the first screen always shows a figure: with voices or the line chosen, the sphere
        Some(_) | None if side >= FIGURE => {
            let form = fp::orb::Form::chosen().unwrap_or(fp::orb::Form::Orb);
            figure.orb.form = form;
            figure.orb.mode = if thinking { fp::orb::Mode::Think } else if speaking { fp::orb::Mode::Speak } else if listening { fp::orb::Mode::Listen } else { fp::orb::Mode::Idle };
            figure.orb.push(level);
            figure.orb.advance(dt);
            figure.orb.draw(cv, x, y, side, side, color);
        }
        Some(form) => {
            figure.orb.form = form;
            figure.orb.mode = if thinking { fp::orb::Mode::Think } else if speaking { fp::orb::Mode::Speak } else { fp::orb::Mode::Listen };
            figure.orb.push(level);
            figure.orb.advance(dt);
            figure.orb.draw(cv, x, y, side, side, color);
        }
        None => {
            figure.voice.mode = if thinking { fp::voice::Mode::Think } else { fp::voice::Mode::Wave };
            figure.voice.push(level);
            figure.voice.advance(dt);
            let top = y + (side - fp::voice::HEIGHT) / 2.;
            if look.is("agentForm", "line") {
                figure.voice.wave(cv, x, top, fp::voice::WAVE_W, color, false);
            } else {
                figure.voice.draw(cv, x, top, color, false, &look.opposite);
            }
        }
    }
}
fn menu(a: &Agent) -> Vec<String> {
    let mut rows = vec!["New conversation".into()];
    if let Some((_, title)) = &a.built {
        rows.push(format!("Open {title}"))
    }
    rows.push("Unpair Mac".into());
    rows.push("Cancel".into());
    rows
}
impl Agent {
    pub fn cancel_dictation(&mut self) {
        if let Some(d) = self.composer.dictation.take() {
            self.send_json(serde_json::json!({"t":"dictation","action":"cancel","id":d.token}));
            self.update_mic();
        }
    }
    fn dictate(&mut self) {
        if let Some(d) = self.composer.dictation.as_mut() {
            if !d.finishing {
                d.ready = false;
                d.finishing = true;
                let token = d.token;
                self.update_mic();
                self.send_json(serde_json::json!({"t":"dictation","action":"finish","id":token}));
            }
            return;
        }
        if self.session.is_none() {
            self.composer.message = "Waiting for the paired Mac".into();
            return;
        }
        let token = u32::from_le_bytes(super::secure::random());
        self.muted = true;
        self.home_session = false;
        self.pending_mic_wake = false;
        self.update_mic();
        self.send_json(serde_json::json!({"t":"mic","listening":false,"end":true}));
        self.composer.typing = false;
        self.composer.message.clear();
        self.composer.dictation = Some(Dictation {
            token,
            ready: false,
            finishing: false,
            heard: String::new(),
            began: std::time::Instant::now(),
        });
        self.send_json(serde_json::json!({"t":"dictation","action":"start","id":token}));
    }
    pub fn dictation_reply(&mut self, packet: &serde_json::Value) {
        let Some(d) = self.composer.dictation.as_mut() else {
            return;
        };
        if packet["id"].as_u64() != Some(u64::from(d.token)) {
            return;
        }
        if let Some(text) = packet["text"].as_str() {
            d.heard = text.chars().take(1024).collect();
        }
        if packet["ready"] == true && !d.finishing {
            d.ready = true;
        }
        if packet["final"] == true {
            let text = std::mem::take(&mut d.heard);
            self.composer.dictation = None;
            self.composer.typing = true;
            if !text.trim().is_empty() {
                let draft = &mut self.composer.draft;
                if !draft.is_empty() && draft.len() < 1024 {
                    draft.push(' ')
                }
                for ch in text.trim().chars() {
                    if draft.len() + ch.len_utf8() > 1024 {
                        break;
                    }
                    draft.push(ch)
                }
            }
            if let Some(error) = packet["error"].as_str() {
                self.composer.message = error.chars().take(100).collect();
            }
        }
        self.update_mic();
        self.dirty = true;
    }
    pub fn typed_key(&mut self, key: Key) {
        if self.composer.dictation.is_some() {
            return;
        }
        if key == Key::Go {
            self.send_draft()
        } else {
            self.composer
                .keys
                .press(key, &mut self.composer.draft, 1024);
        }
        self.dirty = true
    }
    fn send_draft(&mut self) {
        if self.composer.dictation.is_some() {
            return;
        }
        let mut message = self.composer.draft.trim().to_string();
        if !self.composer.attachments.is_empty() {
            if message.is_empty() {
                message.push_str("Look at this");
            }
            let tags = self
                .composer
                .attachments
                .iter()
                .map(|&i| ATTACHMENTS[i].1)
                .collect::<Vec<_>>()
                .join(", ");
            message.push_str(&format!(" [{tags}]"));
        }
        if message.is_empty() {
            return;
        }
        if self.session.is_none() {
            self.composer.message = "Waiting for the paired Mac".into();
            return;
        }
        self.send_json(serde_json::json!({"t":"typed","text":message}));
        self.composer.typing = false;
        self.composer.draft.clear();
        self.composer.attachments.clear();
        self.composer.message.clear();
    }
    pub fn compose_tap(&mut self, x: i32, y: i32, f: &Typography) {
        let edit = &mut self.composer;
        let (lx, ly) = (x as f32 / 2., y as f32 / 2.);
        if edit.attachment_menu {
            edit.attachment_menu = false;
            let start = edit.tool_y() - 180.;
            if (20. ..210.).contains(&lx) && (start..start + 176.).contains(&ly) {
                let i = ((ly - start) / 44.) as usize;
                if !edit.attachments.contains(&i) {
                    edit.attachments.push(i);
                }
            }
            self.dirty = true;
            return;
        }
        if edit.menu {
            edit.menu = false;
            let n = ((ly - 97.) / 52.).floor() as i32;
            if lx >= 92. && ly >= 97. {
                if n == 0 {
                    // a new conversation: a new grille (the reference draws the log anew)
                    *edit.grille.borrow_mut() = Grille::new(336., 88.);
                    edit.draft.clear();
                    edit.attachments.clear();
                    edit.message.clear();
                    edit.typing = false;
                    self.cancel_dictation();
                    self.lines.clear();
                    self.partial = None
                } else if n == 1 && self.built.is_some() {
                    let name = self.built.as_ref().unwrap().0.clone();
                    self.open_app(&name)
                } else if n == 1 + i32::from(self.built.is_some()) {
                    self.unpair(true)
                }
            }
            self.dirty = true;
            return;
        }
        let tools_y = edit.tool_y();
        let top = edit.plate_y(edit.field_rows(f).len());
        if edit.typing && y >= violet::keyboard::TOP {
            if let Some(k) = edit.keys.key_for_text(x, y, &edit.draft) {
                self.typed_key(k)
            }
        } else if ly >= 40. && ly <= 88. {
            if lx < 62. {
                violet::home()
            } else if lx >= 300. {
                edit.menu = true
            }
        } else if ly >= top && ly < tools_y + 40. {
            if !edit.attachments.is_empty() && ly < top + 32. {
                if let Some((index, _, _)) = edit
                    .chips(f)
                    .iter()
                    .find(|(_, x, w)| lx >= *x && lx < *x + *w)
                {
                    edit.attachments.retain(|i| i != index);
                }
            } else if ly >= tools_y
                && lx >= 306.
                && (!edit.draft.trim().is_empty() || !edit.attachments.is_empty())
            {
                self.send_draft()
            } else if ly >= tools_y && lx >= 306. && edit.dictation.is_none() {
                self.toggle_voice();
                if self.home_session {
                    violet::home();
                }
            } else if ly >= tools_y && lx >= 268. {
                self.dictate()
            } else if ly >= tools_y && lx <= 55. {
                edit.attachment_menu = true
            } else {
                edit.typing = true;
                edit.message.clear()
            }
        } else {
            let first = edit.first(f).tips;
            if self.lines.iter().all(|(user, _)| !*user)
                && ly >= first
                && ly < first + 166.
                && lx >= 12.
                && lx <= 348.
            {
                let i = (((ly - first) / 85.) as usize).min(1) * 2 + usize::from(lx >= 182.);
                let tip = TIPS[i];
                edit.draft = format!("{} {}", tip.0, tip.1);
                self.send_draft()
            }
        }
        self.dirty = true;
    }
}
