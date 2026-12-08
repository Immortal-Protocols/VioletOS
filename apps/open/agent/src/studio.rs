//! (8 Dec) The agent's own screen in Studio (faceplate os/agent.js with the Studio rules of
//! os/looks.css, `[data-form="studio"] .os-agentwin`; round 41, the owner: "the agent screen
//! should still be black, not white; redesign it to look like the companion but made for the
//! phone; the ring above the text"): a black page set as ChatGPT sets a conversation. Empty, the
//! ring over "What should we make?" in the middle, suggestions in tiles that scroll sideways,
//! the composer at the foot ("Ask Violet", +, the microphone, the white round key). Talking, your
//! words in a tile at the right, its words as the page's text with the ring above the newest and
//! three small keys under it (copy, hear, again); while it thinks, "Thinking" beside the ring.
//!
//! Measured on handoff/screens/owner-agent.json, owner-agent-typing.json, studio-agent-talk,
//! studio-agent-thinking and studio-agent-talking. Lengths are logical points (360 × 800). The
//! keyboard is the system's own, in its Studio dress, and the composer rides right above it.
use super::*;
use violet::faceplate::ring as fring;

/// The page, the tiles (your words, a suggestion, the composer), the composer's round keys.
pub(super) const BLACK: u32 = 0xFF00_0000;
pub(super) const TILE: u32 = 0xFF1C_1C1C;
pub(super) const KEY: u32 = 0xFF2C_2C2C;
pub(super) const KEY_PRESSED: u32 = 0xFF40_4040;
/// the print (#ececec), the ring's white, the white key pressed
pub(super) const INK: u32 = 0xFFEC_ECEC;
pub(super) const WHITE: u32 = 0xFFFF_FFFF;
pub(super) const WHITE_PRESSED: u32 = 0xFFD9_D9D9;
/// a suggestion's second line: white at 56 % on its tile
const SOFT: u32 = 0xFF9B_9B9B;
/// the composer's placeholder: white at 42 % on its tile
const HINT: u32 = 0xFF7B_7B7B;
/// "Thinking", the three keys under an answer: white at 60 % on the page
const DIM: u32 = 0xFF99_9999;

/// The composer's round keys: 44 across, 8 above its foot; +, the microphone and the white key.
pub(super) const KEY_SIDE: f32 = 44.;
pub(super) const PLUS_X: f32 = 16.;
pub(super) const MIC_X: f32 = 252.;
pub(super) const SEND_X: f32 = 300.;
/// The composer: 8 in from the screen's sides (`.ag-deck` padding 0 8), corner 28, 12 over the
/// bottom edge or over the keyboard; its words 14 under its top, 12 + 8 in.
const PLATE_X: f32 = 8.;
const PLATE_W: f32 = 344.;
const PLATE_R: f32 = 28.;
pub(super) const FIELD_X: f32 = 28.;
pub(super) const FIELD_W: f32 = 304.;
/// Where what scrolls begins (the band's 36 and the log's window under it).
const LOG_TOP: f32 = 48.;
/// The ring over the first words (`.ag-first`: min(168, 46vw), 165.6 on 360), 4 over the
/// question; the question's line (28/34), the 24 under it, the log's 24 gap, the tiles' 90.
const FIRST_SIDE: f32 = 165.6;
const TIP_W: f32 = 176.;
const TIP_H: f32 = 90.;
const TIP_GAP: f32 = 8.;
const TIPS_X: f32 = 12.;
const TIP_R: f32 = 23.;
/// The row of suggestions is cut at 4 and 348 (owner-agent: the second ends at 348).
const TIPS_CUT: (f32, f32) = (4., 348.);
/// The empty conversation's window ends 60 over the composer; a conversation's words end 47
/// over it (the log's 20 under them).
const HELLO_FOOT: f32 = 60.;
const TALK_FOOT: f32 = 27.;
const TALK_PAD: f32 = 20.;
/// The ring with an answer: 32 across, 28 in (the words' 34 less 6), the words 10 under it;
/// "Thinking" in the second column, 10 after the ring's.
const RING: f32 = 32.;
const RING_X: f32 = 28.;
const WORDS_X: f32 = 34.;
const WORDS_W: f32 = 292.;
/// Your words: at most 82 % of the log's 336, padded 12 and 18, corner 22, their right edge 20
/// in from the screen's.
const YOU_RIGHT: f32 = 340.;
const YOU_MAX: f32 = 0.82 * 336.;
const YOU_PAD: (f32, f32) = (12., 18.);
const YOU_R: f32 = 22.;
/// The three keys under the newest answer: 36 across, 2 apart, from 24; their pictures 20.
const ACT: f32 = 36.;
const ACTS: [&str; 3] = ["copy", "volume", "refresh"];
const ACTS_X: f32 = 24.;
const GAP: f32 = 24.;

/// The suggestions as Studio sets them (agent.js TIP2): what to do, then a soft second line.
const TIP2: [(&str, &str); 4] = [
    ("Build a weather app", "for where you are"),
    ("Make a mixtape", "for the evening"),
    ("Find water", "the nearest, on the map"),
    ("Go dark", "when the sun sets"),
];

pub(super) fn on() -> bool {
    fp::studio::on()
}

fn style(size: f32, line: f32, weight: u16, tracking_em: f32) -> fp::Style {
    fp::Style { mono: false, size, line, weight, tracking_em, uppercase: false }
}
/// What is said, both ways, and the composer's words: 16/24.
pub(super) fn body() -> fp::Style {
    style(16., 24., 400, 0.)
}
/// A suggestion: 14/20.
fn tip_style() -> fp::Style {
    style(14., 20., 400, -0.008)
}
/// The question: thin 28/34.
fn greet_style() -> fp::Style {
    style(28., 34., 300, -0.01)
}

fn wrap(f: &Typography, style: fp::Style, text: &str, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for p in text.split('\n') {
        let mut line = String::new();
        for word in p.split_whitespace() {
            let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && f.width(style, &next) > width {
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

/// The composer's row of keys stands 12 + 8 over `floor` (the bottom edge, or the keyboard's
/// top while it is up).
pub(super) fn tool_y(floor: f32) -> f32 {
    floor - tokens::layout::MARGIN - tokens::space::S8 - KEY_SIDE
}
pub(super) fn field_y(tool_y: f32, rows: usize) -> f32 {
    tool_y - tokens::space::S8 - 24. * rows.max(1) as f32
}
pub(super) fn plate_y(field_y: f32, chips: bool) -> f32 {
    field_y - 14. - if chips { 32. } else { 0. }
}

/// The empty conversation: the ring's top, the question's, the suggestions', and where the window
/// ends. The ring and the question stand in the middle of what the window leaves; when the
/// window is too short (the keyboard is up) everything starts at its top and its foot is cut.
pub(super) struct Hello {
    pub ring: f32,
    pub greet: f32,
    pub tips: f32,
    pub foot: f32,
}
pub(super) fn hello(plate: f32) -> Hello {
    let foot = plate - HELLO_FOOT;
    let content = 16. + FIRST_SIDE + 4. + 34. + 24. + GAP + TIP_H + 20.;
    let free = (foot - LOG_TOP - content).max(0.);
    let ring = LOG_TOP + 16. + free / 2.;
    let greet = ring + FIRST_SIDE + 4.;
    let tips = greet + 34. + 24. + GAP + free / 2.;
    // (a window that would cut the suggestions' foot reaches down to it, while it stays 8 over
    // the composer: with a taller keyboard than the design's nothing is cut)
    let foot = foot.max((tips + TIP_H).min(plate - tokens::space::S8));
    Hello { ring, greet, tips, foot }
}

/// How far the suggestions are scrolled sideways now, and how far they can be.
pub(super) fn tips_most() -> f32 {
    (2. * TIPS_X + 4. * TIP_W + 3. * TIP_GAP - tokens::device::HANDSET.width).max(0.)
}
/// Where a sideways scroll comes to rest: a suggestion's start (scroll-snap-align: start), or
/// the end; past the third of the way to the next one in the way it was moved, it goes on.
pub(super) fn tips_rest(offset: f32, moved: f32) -> f32 {
    let most = tips_most();
    let mut stops: Vec<f32> = (0..4).map(|i| i as f32 * (TIP_W + TIP_GAP)).filter(|&s| s < most).collect();
    stops.push(most);
    if offset <= 0. {
        return 0.;
    }
    if offset >= most {
        return most;
    }
    let next = stops.iter().position(|&s| s >= offset).unwrap_or(stops.len() - 1);
    let (lo, hi) = (stops[next.saturating_sub(1)], stops[next]);
    let u = if hi > lo { (offset - lo) / (hi - lo) } else { 0. };
    let on = if moved > 0. { u > 1. / 3. } else if moved < 0. { u > 2. / 3. } else { u > 0.5 };
    if on { hi } else { lo }
}
/// The suggestion under (x, y), if any.
pub(super) fn tip_at(edit: &Composer, plate: f32, x: f32, y: f32) -> Option<usize> {
    let h = hello(plate);
    if !(h.tips..h.tips + TIP_H).contains(&y) || y >= h.foot {
        return None;
    }
    let along = x - TIPS_X + edit.tips.get().value;
    let i = (along / (TIP_W + TIP_GAP)).floor();
    let into = along - i * (TIP_W + TIP_GAP);
    (i >= 0. && i < 4. && into < TIP_W).then_some(i as usize)
}

/// Which key of the composer is under (x, y) at its row (`tool_y`).
pub(super) fn tool_at(x: f32) -> Option<Press> {
    let within = |kx: f32| (kx - 4. ..kx + KEY_SIDE + 4.).contains(&x);
    if within(SEND_X) {
        Some(Press::Send)
    } else if within(MIC_X) {
        Some(Press::Mic)
    } else if within(PLUS_X) {
        Some(Press::Plus)
    } else {
        None
    }
}

/// A round key of the composer, its picture 16 in the middle; pressed it is a little smaller.
fn round_key(cv: &mut Canvas, x: f32, y: f32, fill: u32, icon: &str, ink: u32, pressed: bool, scale: f32) {
    let k = scale * if pressed { 0.94 } else { 1. };
    let (cx, cy) = (x + KEY_SIDE / 2., y + KEY_SIDE / 2.);
    cv.circle(cx * fp::SCALE, cy * fp::SCALE, KEY_SIDE / 2. * k * fp::SCALE, fill);
    let side = 16. * k;
    fp::icon(cv, icon, cx - side / 2., cy - side / 2., side, ink);
}

/// The agent's screen in Studio (see the module's head).
pub(super) fn draw(a: &Agent, cv: &mut Canvas, f: &Typography, fonts: &Fonts, now: Instant) {
    cv.fill(cv.bounds(), BLACK);
    let edit = &a.composer;
    edit.pending_drawn.set(None);
    edit.first_drawn.set(None);
    let up = edit.keyboard_at(now);
    let rows = edit.field_rows(f);
    let top = edit.plate_y(rows.len());
    let tools_y = edit.tool_y();
    let field_y = edit.field_y(rows.len());
    if !has_talk(a) {
        let h = hello(top);
        let window = (0., LOG_TOP, tokens::device::HANDSET.width, (h.foot - LOG_TOP).max(0.));
        cv.set_clip(fp::bounds(window.0, window.1, window.2, window.3));
        // the ring over the question: it listens while the screen is open, thinks and speaks
        // with the agent, and stays while you talk here (its words then say Listening)
        let mut ring = edit.first_ring.borrow_mut();
        let (mode, level) = first_state(a);
        ring.step(mode, level, now);
        let x = (tokens::device::HANDSET.width - FIRST_SIDE) / 2.;
        ring.paint(cv, x, h.ring, FIRST_SIDE, WHITE);
        edit.first_drawn.set(Some(RingDrawn { x, y: h.ring, side: FIRST_SIDE, window, corners: false, word: false }));
        drop(ring);
        edit.pending_ring.borrow_mut().hide();
        let words = if talking(a) { "Listening" } else { "What should we make?" };
        f.label_mid(cv, greet_style(), words, 0., tokens::device::HANDSET.width, h.greet, INK);
        let along = edit.tips_at(now);
        for (i, (one, two)) in TIP2.iter().enumerate() {
            let x = TIPS_X + i as f32 * (TIP_W + TIP_GAP) - along;
            if x + TIP_W <= 0. || x >= tokens::device::HANDSET.width {
                continue;
            }
            // (the row scrolls in a box from 4 to 348: what passes it is cut there)
            let row = fp::bounds(TIPS_CUT.0, window.1, TIPS_CUT.1 - TIPS_CUT.0, window.3);
            cv.set_clip(row);
            cv.round_rect(fp::studio::rect(x, h.tips, TIP_W, TIP_H), TIP_R * fp::SCALE, TILE);
            cv.set_clip(fp::bounds(x, h.tips, TIP_W, TIP_H).intersect(row));
            f.label(cv, tip_style(), one, x + 18., h.tips + 14., INK);
            f.label(cv, tip_style(), two, x + 18., h.tips + 36., SOFT);
            cv.set_clip(fp::bounds(window.0, window.1, window.2, window.3));
        }
        cv.reset_clip();
    } else {
        edit.first_ring.borrow_mut().hide();
        draw_log(a, cv, f, top, now);
    }
    // the composer
    cv.round_rect(fp::studio::rect(PLATE_X, top, PLATE_W, tools_y + KEY_SIDE + tokens::space::S8 - top), PLATE_R * fp::SCALE, TILE);
    for (index, x, w) in edit.chips(f) {
        cv.round_rect(fp::studio::rect(x, top + 10., w, 24.), 12. * fp::SCALE, KEY);
        f.label(cv, fp::t().caption, ATTACHMENTS[index].1, x + 8., top + 13., INK);
        fp::icon(cv, "close", x + w - 15., top + 17., 10., DIM);
    }
    cv.set_clip(fp::bounds(FIELD_X, field_y, FIELD_W, 24. * rows.len() as f32));
    if let Some(d) = edit.dictation.as_ref() {
        // dictating: the ring listens where the words will be, and what was heard after it
        let t = d.began.elapsed().as_secs_f64();
        fring::draw(cv, FIELD_X + 14., field_y + 12., 28., fring::Mode::Listen, t, INK);
        let heard = if !d.heard.is_empty() {
            d.heard.as_str()
        } else if d.ready {
            "Listening"
        } else if d.finishing {
            "Transcribing…"
        } else {
            "Starting dictation…"
        };
        f.label(cv, body(), heard, FIELD_X + 38., field_y, if d.heard.is_empty() { DIM } else { INK });
    } else if edit.draft.is_empty() {
        f.label(cv, body(), "Ask Violet", FIELD_X, field_y, HINT);
    } else {
        for (i, row) in rows.iter().enumerate() {
            f.label(cv, body(), row, FIELD_X, field_y + 24. * i as f32, INK);
        }
    }
    cv.reset_clip();
    let (plus, mic, send) = (edit.press == Some(Press::Plus), edit.press == Some(Press::Mic), edit.press == Some(Press::Send));
    let grey = |on: bool| if on { KEY_PRESSED } else { KEY };
    round_key(cv, PLUS_X, tools_y, grey(plus), "plus", WHITE, plus, 1.);
    if edit.dictation.is_some() {
        round_key(cv, MIC_X, tools_y, if mic { WHITE_PRESSED } else { WHITE }, "check", BLACK, mic, 1.);
    } else {
        round_key(cv, MIC_X, tools_y, grey(mic), "mic", WHITE, mic, 1.);
    }
    // the white key: sends what is written, or speaks; while you talk here it stops
    let glyph = if !edit.draft.trim().is_empty() || !edit.attachments.is_empty() {
        "arrow-up"
    } else if talking(a) {
        "stop"
    } else {
        "wave"
    };
    let (was, _) = edit.key_pop.get();
    if was != glyph {
        edit.key_pop.set((glyph, if was.is_empty() { None } else { Some(now) }));
    }
    let pop = edit.key_pop.get().1.map_or(1., |at| motion::key_pop(now.saturating_duration_since(at).as_secs_f32()));
    round_key(cv, SEND_X, tools_y, if send { WHITE_PRESSED } else { WHITE }, glyph, BLACK, send, pop);
    edit.grain_drawn.set(fp::parts::grain_step());
    if !edit.message.is_empty() {
        f.label(cv, fp::t().caption, &edit.message, 24., top - 22., DIM)
    }
    // the system's keyboard in its own (Studio) dress; under the agent's screen nothing of the
    // agent's edge goes round it (the owner, 8 Dec)
    if up >= 1. {
        edit.keys.draw_dark(cv, fonts)
    } else if up > 0. {
        let down = fp::px((1. - up) * violet::keyboard::HEIGHT);
        let mut s = edit.scratch(cv.w, cv.h);
        motion::raised(&mut s, cv, violet::keyboard::TOP, down, violet::keyboard::TRAY_CORNER);
        edit.keys.draw_dark(&mut s, fonts);
        motion::lowered(cv, &s, violet::keyboard::TOP, down);
    }
    // the plus key's menu opens above it
    let mut pop = edit.attach_pop.get();
    if edit.attachment_menu { pop.show(now) } else { pop.hide(now) }
    if let Some((scale, alpha)) = pop.frame(now) {
        let start = tools_y - ATTACH_MENU_ABOVE;
        let frame = fp::bounds(20., start, attach_menu_w(f), ATTACH_MENU_H);
        let dress = &fp::look().opposite;
        popped(edit, cv, &[(frame, fp::look().corner.key, dress.strong)], (20., start + ATTACH_MENU_H), scale, alpha, |cv| draw_attach_menu(cv, f, start));
    }
    edit.attach_pop.set(pop);
    edit.menu_pop.set(motion::Pop::default());
    let dress = fp::look().opposite;
    draw_sides(a, cv, &dress);
    draw_notice(a, cv, f, &dress, !fp::look().dark);
}

/// The conversation in Studio: your words in a tile at the right, its words as the page's text;
/// the ring above the newest answer (alone where the answer will be while it thinks, with
/// "Thinking" beside it), and the three keys under that answer once it is said. Short, it rests
/// at its foot over the composer; long, it scrolls and stays at its end while words come.
fn draw_log(a: &Agent, cv: &mut Canvas, f: &Typography, top: f32, now: Instant) {
    let body = body();
    let foot = top - TALK_FOOT;
    let view = (foot - LOG_TOP).max(0.);
    // (a mission handed over from Missions, still waiting for the Mac, stands at the end)
    let queued = queued_mission(a);
    let said: Vec<(bool, &str)> = a.lines.iter().map(|(b, v)| (*b, v.as_str())).chain(a.partial.as_deref().map(|s| (false, s))).chain(queued.map(|t| (true, t))).collect();
    let thinking = a.activity == Activity::Thinking;
    let speaking = a.speaking || a.activity == Activity::Speaking;
    // the ring: alone at the end while it thinks (or speaks before its words come); else over the
    // newest answer
    let newest = said.iter().rposition(|(you, _)| !*you);
    let ringed = match pending_index(thinking, speaking, &said) {
        Some(i) => Some(i),
        None => newest,
    };
    let acts = if thinking || speaking { None } else { newest };
    struct Item<'a> {
        you: bool,
        ring: bool,
        acts: bool,
        rows: Vec<String>,
        /// A mission's brief, shown as its card (faceplate.rs `MissionCard`).
        card: Option<MissionCard<'a>>,
    }
    let items: Vec<Item> = said
        .iter()
        .enumerate()
        .map(|(i, &(you, text))| {
            let card = if you { MissionCard::from_brief(text) } else { None };
            let rows = if card.is_some() { Vec::new() } else { wrap(f, body, text, if you { YOU_MAX - 2. * YOU_PAD.1 } else { WORDS_W }) };
            Item { you, ring: ringed == Some(i), acts: acts == Some(i), rows, card }
        })
        .chain(std::iter::once(Item { you: false, ring: true, acts: false, rows: Vec::new(), card: None }).filter(|_| ringed == Some(said.len())))
        .collect();
    let high = |it: &Item| {
        if it.card.is_some() {
            return MISSION_CARD_HEIGHT;
        }
        let words = body.line * it.rows.len() as f32;
        if it.you {
            words + 2. * YOU_PAD.0
        } else {
            let mut h = words;
            if it.ring {
                h += RING + if it.rows.is_empty() { 0. } else { 10. };
            }
            if it.acts {
                h += 10. + ACT;
            }
            h
        }
    };
    let total = 16. + items.iter().map(high).sum::<f32>() + GAP * items.len().saturating_sub(1) as f32 + TALK_PAD;
    let most = (total - view).max(0.);
    let mut log = a.composer.log.borrow_mut();
    if let Some(seen) = a.composer.lines_seen.replace(Some(a.lines.len())) {
        if a.lines.len() > seen && a.lines.last().is_some_and(|l| l.0) {
            a.composer.you_in.set(Some((a.lines.len() - 1, now)));
        }
    }
    let entering = a.composer.you_in.get().map(|(i, at)| (i, motion::you_in(now.saturating_duration_since(at).as_secs_f32())));
    let held = a.composer.touch.is_some_and(|t| t.scrolling);
    log.scroll.resize(view.max(1.), most);
    if log.scroll.moving() {
        log.scroll.step(now);
    } else if !held && log.at_end {
        log.scroll.set(most);
    }
    if !held && !log.scroll.moving() {
        log.at_end = log.scroll.offset() >= most - 0.5;
    }
    log.height = total;
    log.view = view;
    let mut y = LOG_TOP + (view - total).max(0.) - log.scroll.offset() + 16.;
    drop(log);
    let width = tokens::device::HANDSET.width;
    let window = (0., LOG_TOP, width, view);
    cv.set_clip(fp::bounds(0., LOG_TOP, width, view));
    let mut ring_at = None;
    for (n, it) in items.iter().enumerate() {
        let h = high(it);
        if it.ring {
            ring_at = Some((y, it.rows.is_empty() && thinking));
        }
        if y + h > LOG_TOP && y < foot {
            if let Some(card) = &it.card {
                // the card as your words are drawn, as wide as they may be: its name, and under it
                // where the build stands in the soft ink
                let latest = n + 1 == said.len();
                let status = card.status(a, latest && queued.is_some(), latest);
                let room = YOU_MAX - 2. * YOU_PAD.1;
                cv.round_rect(fp::studio::rect(YOU_RIGHT - YOU_MAX, y, YOU_MAX, h), YOU_R * fp::SCALE, TILE);
                let top = y + ((h - 2. * body.line) / 2.).round();
                f.label(cv, body, &f.fit(body, card.title, room), YOU_RIGHT - YOU_MAX + YOU_PAD.1, top, INK);
                f.label(cv, body, &f.fit(body, status, room), YOU_RIGHT - YOU_MAX + YOU_PAD.1, top + body.line, SOFT);
            } else if it.you {
                let text_w = it.rows.iter().map(|r| f.width(body, r)).fold(0., f32::max);
                let bw = (text_w + 2. * YOU_PAD.1).ceil().min(YOU_MAX);
                let words = |cv: &mut Canvas, y: f32| {
                    cv.round_rect(fp::studio::rect(YOU_RIGHT - bw, y, bw, h), YOU_R * fp::SCALE, TILE);
                    for (i, row) in it.rows.iter().enumerate() {
                        f.label(cv, body, row, YOU_RIGHT - bw + YOU_PAD.1, y + YOU_PAD.0 + body.line * i as f32, INK);
                    }
                };
                match entering {
                    // just sent: they rise 36 from 0.92 of their size round their bottom right
                    // corner and fade in (agent.js:200)
                    Some((i, e)) if i == n && e < 1. => {
                        let y = y + 36. * (1. - e);
                        let frame = fp::bounds(YOU_RIGHT - bw, y, bw, h);
                        popped(&a.composer, cv, &[(frame, YOU_R, TILE)], (YOU_RIGHT, y + h), 0.92 + 0.08 * e, e, |s| words(s, y));
                    }
                    _ => words(cv, y),
                }
            } else {
                let words = if it.ring { y + RING + 10. } else { y };
                for (i, row) in it.rows.iter().enumerate() {
                    f.label(cv, body, row, WORDS_X, words + body.line * i as f32, INK);
                }
                if it.acts {
                    let ay = words + body.line * it.rows.len() as f32 + 10.;
                    for (k, icon) in ACTS.iter().enumerate() {
                        fp::icon(cv, icon, ACTS_X + k as f32 * (ACT + 2.) + 8., ay + 8., 20., DIM);
                    }
                }
            }
        }
        y += h + GAP;
    }
    // the ring with the newest answer, white; it comes in 12 below its place and clear
    let mut ring = a.composer.pending_ring.borrow_mut();
    match ring_at {
        Some((ry, word)) => {
            let (mode, level) = studio_pending_state(a);
            ring.step(mode, level, now);
            let came = match a.composer.ring_in.get() {
                Some(at) => at,
                None => {
                    a.composer.ring_in.set(Some(now));
                    now
                }
            };
            let e = motion::ring_in(now.saturating_duration_since(came).as_secs_f32());
            let ry = ry + 12. * (1. - e);
            if e > 0. && ry + RING > LOG_TOP && ry < foot {
                ring.paint(cv, RING_X, ry, RING, violet::mix(BLACK, WHITE, e));
                if word {
                    thinking_word(cv, f, ry, now);
                }
                if e >= 1. {
                    a.composer.pending_drawn.set(Some(RingDrawn { x: RING_X, y: ry, side: RING, window, corners: false, word }));
                }
            }
        }
        None => {
            a.composer.ring_in.set(None);
            ring.hide()
        }
    }
    drop(ring);
    cv.reset_clip();
}

/// "Thinking" beside the ring, in the second ink, fading to 45 % and back every 1.6 s
/// (`.ag-state`, ag-think; still under reduced motion).
pub(super) fn thinking_word(cv: &mut Canvas, f: &Typography, ry: f32, now: Instant) {
    let style = fp::t().body;
    let o = if motion::reduced() {
        1.
    } else {
        let _ = now;
        let t = THINK_EPOCH.with(|e| e.elapsed().as_secs_f32());
        // ease-in-out between 1 and 0.45 over half the period each way
        let u = (t / 0.8).rem_euclid(2.);
        let u = if u > 1. { 2. - u } else { u };
        let s = u * u * (3. - 2. * u);
        1. - 0.55 * s
    };
    f.label(cv, style, "Thinking", RING_X + 6. + RING + 10., ry + (RING - style.line) / 2., violet::mix(BLACK, DIM, o));
}
/// The width the word "Thinking" can take beside the ring (what a frame that draws only the
/// ring draws again).
pub(super) const THINKING_W: f32 = 90.;

thread_local! {
    static THINK_EPOCH: Instant = Instant::now();
}

/// The ring over the question: thinking and speaking with the agent, listening while you talk
/// here (its words then say Listening), else at rest (round 42: "talking: the ring listening").
pub(super) fn first_state(a: &Agent) -> (dust::Mode, f32) {
    if a.activity == Activity::Thinking {
        (dust::Mode::Think, 0.)
    } else if a.speaking || a.activity == Activity::Speaking {
        (dust::Mode::Speak, a.out_level)
    } else if talking(a) {
        (dust::Mode::Listen, a.level)
    } else {
        (dust::Mode::Idle, 0.)
    }
}

/// The ring with the newest answer: thinking, speaking with the agent's voice, else at rest.
fn studio_pending_state(a: &Agent) -> (dust::Mode, f32) {
    if a.activity == Activity::Thinking {
        (dust::Mode::Think, 0.)
    } else if a.speaking || a.activity == Activity::Speaking {
        (dust::Mode::Speak, a.out_level)
    } else {
        (dust::Mode::Idle, 0.)
    }
}
pub(super) fn pending_state(a: &Agent) -> (dust::Mode, f32) {
    studio_pending_state(a)
}

/// The ring's mode on the phone's engine, from the agent's own.
pub(super) fn mode(m: dust::Mode) -> fring::Mode {
    match m {
        dust::Mode::Idle => fring::Mode::Idle,
        dust::Mode::Listen => fring::Mode::Listen,
        dust::Mode::Think => fring::Mode::Think,
        dust::Mode::Speak => fring::Mode::Speak,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(port: f32, design: f32, what: &str) {
        assert!((port - design).abs() < 0.6, "{what}: {port} against the design's {design}");
    }

    #[test]
    fn the_composer_stands_where_owner_agent_has_it() {
        // owner-agent.json: the composer 344 × 98 at (8, 690), its keys 44 at 736, its words at 704
        let keys = tool_y(800.);
        near(keys, 736., "keys");
        near(field_y(keys, 1), 704., "words");
        near(plate_y(field_y(keys, 1), false), 690., "composer");
        // owner-agent-typing.json: over a keyboard of 224 the composer is at 466, its keys at 512
        let keys = tool_y(800. - 224.);
        near(keys, 512., "keys over the keyboard");
        near(plate_y(field_y(keys, 1), false), 466., "composer over the keyboard");
    }

    #[test]
    fn the_first_words_stand_where_owner_agent_has_them() {
        // the ring 165.6 at 166.2, the question at 335.8, the suggestions at 520
        let h = hello(690.);
        near(h.ring, 166.2, "ring");
        near(h.greet, 335.8, "question");
        near(h.tips, 520., "suggestions");
        // the keyboard up: everything from the window's top (the ring at 64), cut at its foot
        let h = hello(466.);
        near(h.ring, 64., "ring, typing");
        near(h.greet, 233.6, "question, typing");
        near(h.tips, 315.6, "suggestions, typing");
        assert!(h.tips + TIP_H <= h.foot, "the suggestions are not cut over a keyboard of 224");
        // over a taller keyboard (232) they are not cut either
        let h = hello(458.);
        assert!(h.tips + TIP_H <= h.foot && h.foot <= 450.);
    }

    #[test]
    fn the_suggestions_come_to_rest_on_a_suggestions_start_or_the_end() {
        assert_eq!(tips_most(), 392.);
        assert_eq!(tips_rest(0., 0.), 0.);
        // a little way: back; a third of the way on in the way it moved: on to the next
        assert_eq!(tips_rest(40., 40.), 0.);
        assert_eq!(tips_rest(70., 70.), 184.);
        assert_eq!(tips_rest(184. - 70., -70.), 0.);
        assert_eq!(tips_rest(380., 10.), 392.);
        assert_eq!(tips_rest(500., 100.), 392.);
        assert_eq!(tips_rest(-30., -30.), 0.);
    }
}
