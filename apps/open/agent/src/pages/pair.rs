//! The way to the Mac: the two drops that become one, the camera that reads its code, the phone's own code, and the page
//! about the Mac once it is paired.
use super::*;
use crate::NoWay;

use crate::code::BEFORE;
use fp::words::{soft, COMES, EACH};

/// The words under a picture: a name and what is to be known, in the middle. With a page they are there as it is. Where they change on the page one looks at, those before them go first, and
/// then they come as all words do (violet::faceplate::words).
#[derive(Default)]
pub struct Caption {
    is: Option<[String; 2]>,
    /// The ones before them, and how much of those was seen.
    was: Option<([String; 2], f32)>,
    /// Since when it is these, and so many seconds later they begin to come.
    at: Option<Instant>,
    after: f32,
}

impl Caption {
    /// So long after they were said. (None: they stand.)
    fn since(&self, now: Instant) -> Option<f32> {
        // (three lines at the most, one after the other)
        self.at.map(|at| now.saturating_duration_since(at).as_secs_f32()).filter(|t| *t < self.after + COMES + 3. * EACH)
    }
    pub fn moves(&self, now: Instant) -> bool {
        self.since(now).is_some()
    }
    /// These are the words now. `new`: with a page that is turned to; `stands`: nothing moves.
    fn turn(&mut self, words: [&str; 2], after: f32, [new, stands]: [bool; 2], now: Instant) {
        if self.is.as_ref().is_some_and(|is| *is == words) && !new && !stands {
            return;
        }
        let there = self.since(now).map_or(1., |t| soft((t - self.after) / COMES));
        self.was = self.is.replace(words.map(String::from)).filter(|_| !new && !stands && there > 0.).map(|w| (w, there));
        self.after = if self.was.is_some() { after.max(BEFORE) } else { after };
        self.at = (!stands && self.after > 0.).then_some(now);
    }
}

/// The page was turned to with this picture; and nothing on it moves, because nobody has seen it before.
fn turned(p: &Pen) -> [bool; 2] {
    let new = p.whole && p.view.turns.get() == Some(p.now);
    [new, motion::reduced() || p.whole && !new && !p.view.settled.get()]
}

fn says(p: &mut Pen, title: &str, about: &str, top: f32, ink: u32) {
    says_after(p, title, about, top, ink, 0.);
}
/// The same, `after` so many seconds: what is over them comes first.
fn says_after(p: &mut Pen, title: &str, about: &str, top: f32, ink: u32, after: f32) {
    let (how, view) = (turned(p), p.view);
    let mut caption = view.caption.borrow_mut();
    caption.turn([title, about], after, how, p.now);
    let Some(t) = caption.since(p.now) else { return lines(p, title, about, top, ink, f32::INFINITY) };
    if let Some(([title, about], there)) = caption.was.as_ref().filter(|_| t < BEFORE) {
        p.faded(there * (1. - soft(t / BEFORE)), |p| lines(p, title, about, top, ink, f32::INFINITY));
    }
    lines(p, title, about, top, ink, t - caption.after);
    p.lives(24., top - 8., 312., 26. + 60. + 16., 0);
}
/// The name and the lines under it, so long after they began to come (s).
fn lines(p: &mut Pen, title: &str, about: &str, top: f32, ink: u32, t: f32) {
    let small = super::pen::small();
    let rows = about.split('\n').flat_map(|l| even(p.f, small, l, 284.)).map(|l| (small, l, ink));
    for (i, (style, line, ink)) in std::iter::once((name(), title.to_string(), INK)).chain(rows).enumerate() {
        let k = soft((t - EACH * i as f32) / COMES);
        if k > 0. {
            let line = p.f.fit(style, &line, 312.);
            let x = fp::snap(180. - p.width(style, &line) / 2.);
            p.text_soft(style, &line, x, if i == 0 { top } else { top + 6. + 20. * i as f32 }, ink, k);
        }
    }
}

/// The two together, from the phone's left edge to the end of the Mac's foot, stand in the middle of the page from here.
const MIDDLE: f32 = -18.;

fn drops(p: &mut Pen, x: f32, y: f32, k: f32, near: f32, moves: bool) {
    let ink = p.ink(WHITE);
    crate::drops::draw(p.cv, x, y + p.down, k, near, seconds(p.now) as f32 % 3600., ink);
    if moves && !motion::reduced() {
        let r = crate::drops::frame(x, y + p.down, k);
        let s = fp::SCALE;
        // (they float by a pixel in a tenth of a second: thirty pictures a second are as smooth as sixty)
        p.lives(r.x0 as f32 / s, r.y0 as f32 / s - p.down, r.width() as f32 / s, r.height() as f32 / s, 30);
    }
}

/// Words for a moment, over the keys: what went wrong.
fn told(p: &mut Pen, a: &Agent, over: f32) {
    let text = a.notice.as_ref().map(|n| n.heading.as_str()).filter(|t| !t.is_empty()).unwrap_or(&a.composer.message);
    if !text.is_empty() {
        let rows = even(p.f, super::pen::small(), text, 300.);
        for (i, row) in rows.iter().enumerate() {
            p.middle(super::pen::small(), row, 24., 336., over - 16. - 20. * (rows.len() - i) as f32, SOFT);
        }
    }
}

pub fn first(p: &mut Pen, a: &Agent) {
    let t = seconds(p.now) as f32 % 3600.;
    drops(p, MIDDLE, 112., 1., if motion::reduced() { 0. } else { crate::drops::reaching(t) }, true);
    says(p, "Pair your Mac", "Violet thinks and builds on it.\nFrom here you talk to it.", 372., SOFT);
    // (the emulator has no camera, and the Mac it runs on is the one to pair with)
    let one = if a.emulator {
        (Hit::Local, if a.local_pending { "Looking for this Mac" } else { "Pair with this Mac" }.to_string(), "", true)
    } else {
        (Hit::Read, "Scan the code on your Mac".to_string(), "qr", true)
    };
    let keys = [one, (Hit::Show, "Show a code to your Mac".to_string(), "", false)];
    told(p, a, keys_top(2));
    p.foot(&keys);
}

/// What keeps this phone from its Mac, if the last try to reach the internet failed.
pub fn kept(a: &Agent) -> Option<NoWay> {
    a.no_way.filter(|_| !a.relay_shown())
}

pub fn joining(p: &mut Pen, a: &Agent) {
    drops(p, MIDDLE, 112., 1., if motion::reduced() { 0.2 } else { 0.3 + 0.04 * (seconds(p.now) as f32 * 2.4).sin() }, true);
    let mac = a.invitation.as_ref().map(|i| i.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "your Mac".into());
    let silent = kept(a).is_none() && p.view.waits.no_mac(p.now);
    let about = match kept(a) {
        _ if silent => "Its code may be too old.\nShow a new one there and scan it.",
        Some(NoWay::Offline) => "This phone is not online.\nIt goes on as soon as it is.",
        Some(NoWay::Silent) => "The internet does not answer.\nThis phone keeps trying.",
        None if a.relay_shown() => "The two agree on a key that nobody else has.",
        None => "Looking for a way to it.",
    };
    says(p, &format!("Pairing with {mac}"), about, 372., SOFT);
    let not_now = (Hit::Cancel, "Not now".to_string(), "", false);
    if kept(a).is_some() {
        p.foot(&[(Hit::Wifi, "Open Wi-Fi".into(), "wifi", true), not_now]);
    } else if silent && !a.emulator {
        p.foot(&[(Hit::Read, "Scan the new code".into(), "qr", true), not_now]);
    } else {
        p.foot(&[not_now]);
    }
}

pub fn paired(p: &mut Pen, a: &Agent) {
    let t = p.view.paired_at.map_or(9., |at| p.now.saturating_duration_since(at).as_secs_f32());
    let still = motion::reduced() || t > crate::drops::MET;
    drops(p, MIDDLE, 112., 1., if still { 1. } else { crate::drops::meeting(t) }, true);
    if !still {
        let r = p.rect(0., 112. + 20., 360., 180.);
        if p.whole {
            p.view.live.borrow_mut().push(Live { at: r, every: Duration::ZERO, caret: None });
        }
    }
    says(p, &format!("Paired with {}", a.mac_name()), "Away from home it goes through the internet, locked for everyone else.", 372., SOFT);
    p.foot(&[(Hit::Start, "Start".into(), "", true)]);
}

/// The white tile with this phone's code, as far in as the keys at the foot and 20 under the head: its left and top, and how large it is.
pub(super) const GROUND: (f32, f32, f32) = (12., HEAD_TOP + HEAD + 20., 336.);
/// The page comes with the code on it, whole. While there is none yet the tile stands with the ring alone, and that is said only if it takes longer than this. (s)
const NOT_YET: f32 = 0.9;

/// This phone's own code, as large as the page takes, with the ring in its middle. It is good only while this phone waits
/// for the Mac on the other side of the internet: without that there is none to hold up, and the page says what is missing.
pub fn show(p: &mut Pen, a: &Agent) {
    p.disc(Hit::Back, "left", 20., HEADS[0], HEAD_TOP);
    if let Some(why) = kept(a) {
        drops(p, MIDDLE, 112., 1., 0., true);
        let (title, about) = match why {
            NoWay::Offline => ("This phone is not online", "Your Mac finds it over the internet.\nJoin a network, and the code is here."),
            NoWay::Silent => ("The internet does not answer", "Nothing comes back from the network.\nThis phone keeps trying."),
        };
        says(p, title, about, 372., SOFT);
        p.foot(&[(Hit::Wifi, "Open Wi-Fi".into(), "wifi", true)]);
        return;
    }
    let (left, top, side) = GROUND;
    p.soft(left, top, side, side, 37., WHITE);
    let (up, [new, still]) = (a.relay_shown(), turned(p));
    let comes = {
        let mut shown = a.composer.pair.shown.borrow_mut();
        if new {
            *shown = Default::default();
        }
        let code = up.then(|| a.composer.pair.code(&a.pairing_url()));
        shown.turn(code.as_ref().and_then(|c| c.as_ref()), p.now, still);
        let (ink, paper) = (p.ink(BLACK), p.ink(WHITE));
        shown.draw(p.cv, left, top + p.down, side, ink, paper, true, 1.);
        shown.moves()
    };
    if comes {
        p.lives(left, top, side, side, 0);
    }
    // (black on white: it is not drawn by how much of it is there over the page, but it never fades)
    let (cx, cy) = (left + side / 2., top + side / 2.);
    let mut g = p.view.glow.borrow_mut();
    let dt = p.now.saturating_duration_since(g.at).as_secs_f32();
    g.at = p.now;
    g.ring.set(fp::ring::Mode::Idle);
    g.ring.step(dt);
    // (at this size it is twelve clear dots: larger, they run into a line)
    const IN_CODE: f32 = 40.;
    g.ring.draw(p.cv, cx, cy + p.down, IN_CODE, BLACK);
    let moves = g.ring.lively();
    drop(g);
    if moves {
        p.lives(cx - IN_CODE / 2., cy - IN_CODE / 2., IN_CODE, IN_CODE, 33);
    }
    let (title, about) = match (a.relay_shown(), a.came) {
        (false, _) => ("One moment", "The code is here as soon as the internet answers."),
        (_, Some(true)) => ("Your Mac has read it", "The two agree on a key that nobody else has."),
        (_, Some(false)) => ("Your Mac went away", "It read the code, but did not finish.\nHold it there once more."),
        (_, None) => ("Hold it to your Mac", "In Violet Agent, choose Pair your phone,\nthen Use Mac camera."),
    };
    says_after(p, title, about, top + side + 24., SOFT, if new && !up { NOT_YET } else { 0. });
    if a.emulator {
        return;
    }
    p.foot(&[(Hit::Read, "Scan the code on your Mac".into(), "cam", false)]);
}

/// What the camera sees, dark but for the place the code belongs in.
pub fn scan(p: &mut Pen, a: &Agent) {
    if !p.whole {
        return;
    }
    if let Some(frame) = a.preview.as_ref().filter(|_| !a.camera_failed) {
        camera(p.cv, frame);
        p.over_picture = true;
    }
    if !a.camera_failed {
        aim(p.cv, p.over_picture);
    }
    p.disc(Hit::Back, "x", 20., HEADS[0], HEAD_TOP);
    if a.camera_failed {
        says(p, "The camera did not start", "Show a code to your Mac instead.", 372., SOFT);
    } else {
        says(p, "Point it at the code on your Mac", "In Violet Agent, choose Pair your phone.", 556., 0xBDFF_FFFF);
    }
    p.foot(&[(Hit::Show, "Show a code here instead".into(), "", false)]);
    p.over_picture = false;
}

/// What the camera sees, in colour, and a key that keeps it.
pub fn photo(p: &mut Pen, a: &Agent) {
    if !p.whole {
        return;
    }
    if let Some((w, h, px)) = a.photo_view.as_ref().filter(|v| v.2.len() >= v.0 * v.1 && v.0 > 0 && v.1 > 0) {
        let (sw, sh) = (p.cv.w as f32, p.cv.h as f32);
        let scale = (sw / *w as f32).max(sh / *h as f32);
        let (ox, oy) = ((*w as f32 - sw / scale) / 2., (*h as f32 - sh / scale) / 2.);
        let columns: Vec<usize> = (0..p.cv.w).map(|x| ((ox + x as f32 / scale) as usize).min(w - 1)).collect();
        let wide = p.cv.w;
        for (y, row) in p.cv.px.chunks_exact_mut(wide).enumerate() {
            let from = ((oy + y as f32 / scale) as usize).min(h - 1) * w;
            for (out, x) in row.iter_mut().zip(&columns) {
                *out = px[from + x];
            }
        }
        p.over_picture = true;
    }
    p.disc(Hit::Back, "x", 20., HEADS[0], HEAD_TOP);
    // the key: a white disc in a ring, as every camera has it
    p.glass(142., 680., 76., 76., 38., 2., WHITE, 0.3);
    // (it gives in under the finger: its ring is the edge of it)
    let how = p.feels(&Hit::Shoot, (150., 688., 60., 60.));
    let at = how.rect(150., 688., 60., 60.);
    p.blob(at, at.3 / 2., lit(WHITE, how.tone));
    p.hit(Hit::Shoot, 130., 668., 100., 100.);
    p.over_picture = false;
}

/// Half as wide as the place the code belongs in, and where its middle is.
const AIM: (f32, f32) = (118., 330.);
/// How much of the light is left round it (agent.css `.aim .dim`: black at 52 %).
const ROUND: f32 = 0.48;

fn aim_at() -> Rect {
    fp::studio::rect(180. - AIM.0, AIM.1 - AIM.0, 2. * AIM.0, 2. * AIM.0)
}

/// The camera's picture over the whole screen, upright (the sensor lies on its side), as it is where the code belongs and
/// darker round it.
fn camera(cv: &mut Canvas, (w, h, grey): &(usize, usize, Vec<u8>)) {
    if *w == 0 || *h == 0 || grey.len() < w * h {
        return;
    }
    let (sw, sh) = (cv.w as f32, cv.h as f32);
    let scale = (sw / *h as f32).max(sh / *w as f32);
    let (ox, oy) = ((sw - *h as f32 * scale) / 2., (sh - *w as f32 * scale) / 2.);
    let columns: Vec<usize> = (0..cv.w).map(|x| (h - 1 - (((x as f32 - ox) / scale) as usize).min(h - 1)) * w).collect();
    let tone = |k: f32| -> [u32; 256] { std::array::from_fn(|v| 0xff00_0000 | 0x0001_0101 * (v as f32 * k).round() as u32) };
    let (whole, less) = (tone(1.), tone(ROUND));
    let (hole, wide) = (aim_at(), cv.w);
    for (y, row) in cv.px.chunks_exact_mut(wide).enumerate() {
        let at = (((y as f32 - oy) / scale) as usize).min(w - 1);
        let light = if (hole.y0..hole.y1).contains(&(y as i32)) { hole.x0 as usize..hole.x1 as usize } else { 0..0 };
        for (x, (p, from)) in row.iter_mut().zip(&columns).enumerate() {
            let v = grey[from + at] as usize;
            *p = if light.contains(&x) { whole[v] } else { less[v] };
        }
    }
}

/// The white line round the place, and the dark of its corners outside.
fn aim(cv: &mut Canvas, over_picture: bool) {
    let hole = aim_at();
    let corner = AIM.0 * 0.56 / 1.268 * fp::SCALE;
    let curve = violet::corner::CURVE;
    // (3.5 thick in the design at one pixel a point, half of it to each side of the edge)
    let line = 1.75 * fp::SCALE;
    let half = (line / 2.).round() as i32;
    let (outer, inner) = (violet::corner::Cut::new(hole.inset(-half), corner + half as f32, curve), violet::corner::Cut::new(hole.inset(half), corner - half as f32, curve));
    let dark = if over_picture { 1. - ROUND } else { 0. };
    let around = hole.inset(-half);
    for y in around.y0..around.y1 {
        let whole = inner.whole(y);
        for x in (around.x0..around.x1).filter(|x| !(whole.0..whole.1).contains(x)) {
            let (o, i) = (f32::from(outer.at(x, y)) / 255., f32::from(inner.at(x, y)) / 255.);
            // (the picture is dark already beside the box)
            if hole.contains(x, y) {
                cv.blend(x, y, BLACK, dark * (1. - o));
            }
            cv.blend(x, y, WHITE, (o - i).max(0.));
        }
    }
}

/// How the Mac is reached now, in words.
pub fn reached(a: &Agent) -> &'static str {
    match (&a.session, &a.direct_up) {
        (Some(_), Some(at)) if at_home(at) => "Connected, on your Wi-Fi",
        (Some(_), _) => "Connected",
        (None, _) if a.relay_up => "Not connected",
        _ => match a.no_way {
            Some(NoWay::Offline) => "This phone is not online",
            Some(NoWay::Silent) => "The internet does not answer",
            None => "Connecting",
        },
    }
}

/// An address of one's own network.
fn at_home(at: &str) -> bool {
    at.parse::<std::net::SocketAddrV4>().is_ok_and(|a| a.ip().is_private() || a.ip().is_link_local() || a.ip().is_loopback())
}

/// A row with what stands at its end: a word and the sign that it leads on.
fn leads(p: &mut Pen, hit: Hit, y: f32, text: &str, end: &str) {
    p.unless_gone(&hit.clone(), |p| {
        p.row(Some(hit), y, ROW_1);
        p.text(super::pen::small(), text, COLUMN, y + 22., INK);
        if !end.is_empty() {
            // (what one sees of the arrow ends on the column)
            p.sign("right", COLUMN_END - 11., y + 23.5, 17., 1.6, SOFT);
            p.end(super::pen::small(), end, COLUMN_END - 11. - 4., y + 22., SOFT);
        }
    });
}

pub fn mac(p: &mut Pen, a: &Agent) {
    let v = p.view;
    let near = v.slide(&v.joined, a.session.is_some(), p.now);
    let veil = v.slide(&v.veil, v.over(), p.now);
    p.behind(veil, 800., |p| {
        let t = seconds(p.now) as f32 % 3600.;
        let apart = if motion::reduced() { 0. } else { crate::drops::reaching(t) };
        drops(p, 180. - (180. - MIDDLE) * 0.8, 60., 0.8, apart + (1. - apart) * near, true);
        p.disc(Hit::Back, "left", 20., HEADS[0], HEAD_TOP);
        says(p, &a.mac_name_first(), reached(a), 232., SOFT);
        // what can be chosen here, and does something
        let mut y = 306.;
        p.label("Model", y);
        y += LABELED - 28.;
        leads(p, Hit::Who, y, &a.models.name(), if a.models.pending() { "Changing" } else { " " });
        y += ROW_1;
        if let Some((awake, ask)) = a.mac_settings {
            p.label("Builds", y + 28.);
            y += LABELED;
            for (text, on, slide, hit) in [("Stay awake while building", awake, &v.awakes, Hit::Awake(!awake)), ("Ask before installing", ask, &v.asks, Hit::Ask(!ask))] {
                let k = v.slide(slide, on, p.now);
                p.row(Some(hit), y, ROW_1);
                p.text(super::pen::small(), text, COLUMN, y + 22., INK);
                p.switch(row_end(ROW_1, 30.) - 50., y + (ROW_1 - 30.) / 2., k);
                y += ROW_1 + GAP;
            }
            y -= GAP;
        }
        p.label("Mac", y + 28.);
        y += LABELED;
        leads(p, if a.emulator { Hit::Show } else { Hit::Read }, y, "Pair another Mac", "");
        y += ROW_1 + GAP;
        leads(p, Hit::Unpair, y, "Unpair", "");
        let text = a.notice.as_ref().map(|n| n.heading.as_str()).filter(|t| !t.is_empty()).unwrap_or(&a.composer.message);
        if !text.is_empty() && a.mac_settings.is_none() {
            p.balanced(super::pen::small(), text, 32., 328., y + ROW_1 + 20., SOFT);
        }
    });
    talk::float(p, a, None);
}

/// Who answers: the models as the Mac has them, and how hard the chosen one thinks.
pub fn who(p: &mut Pen, a: &Agent) {
    let v = p.view;
    let veil = v.slide(&v.veil, v.over(), p.now);
    p.behind(veil, 800., |p| {
        let there = a.session.is_some();
        let groups = a.models.groups(there);
        let high = |g: &crate::models::Group| LABELED + if g.steps { ROW_1 } else { (ROW_1 + GAP) * g.rows.len() as f32 - GAP };
        let (top, room) = (LISTS, 800. - 12. - LISTS);
        let total: f32 = groups.iter().map(high).sum();
        let off = {
            let mut list = v.list.borrow_mut();
            list.resize(room, total - room);
            list.step(p.now);
            fp::snap(list.offset())
        };
        p.scrolls(off, None, |p| {
            p.title("Model");
            let mut y = top;
            for g in &groups {
                p.label(g.label, y + 28.);
                let mut row = y + LABELED;
                if g.steps {
                    p.row(None, row, ROW_1);
                    let each = 344. / g.rows.len() as f32;
                    for (i, r) in g.rows.iter().enumerate() {
                        let (x, hit) = (8. + each * i as f32, Hit::Choose(r.choice.clone()));
                        let tone = p.tone(&hit, (x, row, each, ROW_1));
                        if r.on || tone > 0. {
                            p.soft(x, row, each, ROW_1, fp::studio::ROW_RADIUS, lit(if r.on { WHITE } else { BOX }, tone));
                        }
                        p.middle(super::pen::small(), &r.name, x + 4., x + each - 4., row + 22., if r.on { BLACK } else if r.can() { INK } else { HINT });
                        if r.can() {
                            p.hit(hit, x, row, each, ROW_1);
                        }
                    }
                } else {
                    for r in &g.rows {
                        let hit = Hit::Choose(r.choice.clone());
                        p.unless_gone(&hit, |p| {
                            p.row(r.can().then(|| hit.clone()), row, ROW_1);
                            let mut end = COLUMN_END;
                            if r.on {
                                let at = row_end(ROW_1, 20.) - 20.;
                                p.sign("check", at, row + 22., 20., 1.8, INK);
                                end = at - 8.;
                            } else if !r.can() && there && !r.name.is_empty() {
                                end -= p.note(&r.why, end, row + 22., end - COLUMN - p.width(super::pen::small(), &r.name));
                            }
                            p.line(super::pen::small(), r.words(), COLUMN, row + 22., end - COLUMN, if r.can() { INK } else { HINT });
                        });
                        row += ROW_1 + GAP;
                    }
                }
                y += high(g);
            }
            if groups.is_empty() {
                p.balanced(super::pen::small(), "Your Mac is not there right now.", 40., 320., 230., SOFT);
            } else if !a.composer.message.is_empty() {
                p.balanced(super::pen::small(), &a.composer.message, 32., 328., y + 20., SOFT);
            }
        });
        p.rolls(Roll::List, 0., HEAD_END, 360., 800. - HEAD_END);
        p.disc(Hit::Back, "left", 20., HEADS[0], HEAD_TOP);
    });
    talk::float(p, a, None);
}

#[cfg(test)]
mod tests {
    use super::super::tests::{picture, read_off, Hand};
    use super::*;

    /// A phone on one of these pages, as it stands there.
    fn phone(name: &str, online: bool) -> Hand {
        let mut a = crate::test_agent();
        assert!(scenes::set(&mut a, name));
        a.relay_up = online;
        let mut h = Hand::new(a);
        h.look();
        h
    }
    /// So many frames as the main loop makes them, each looked at.
    fn film(h: &mut Hand, name: &str, frames: usize, mut look: impl FnMut(&Hand, usize)) {
        for n in 0..frames {
            h.frame(16);
            picture(&h.cv, &format!("film-code-{name}-{n:03}"));
            look(h, n);
        }
    }
    /// How much light is in a box (points), of all there could be; and where its middle is, up and down.
    fn light(cv: &Canvas, (x, y, w, h): Box4) -> (f32, f32) {
        let r = fp::bounds(x, y, w, h);
        let (mut sum, mut down) = (0u64, 0u64);
        for y in r.y0..r.y1 {
            let row: u64 = (r.x0..r.x1).map(|x| u64::from(cv.get(x, y) & 255)).sum();
            (sum, down) = (sum + row, down + row * y as u64);
        }
        (sum as f32 / (r.width() * r.height()) as f32 / 255., down as f32 / sum.max(1) as f32)
    }
    const TILE: Box4 = (16., GROUND.1 + 150., 3., 36.);
    const NEAR: Box4 = (130., GROUND.1 + 118., 100., 24.);
    const MARK: Box4 = (28., GROUND.1 + 16., 40., 40.);
    const UNDER: Box4 = (24., GROUND.1 + GROUND.2 + 20., 312., 80.);
    const TITLE: Box4 = (24., GROUND.1 + GROUND.2 + 20., 312., 28.);

    /// The page comes with the code on it: from its first picture on all of it goes the one way a page comes, evenly, and in the end it is the page as it is always drawn, with a code that can be
    /// read. (27 December, late, the owner of the code that came out of its middle: "the animation is unnecessary".)
    #[test]
    fn the_page_comes_with_the_code_on_it() {
        let _look = studio();
        let mut h = phone("first", true);
        h.down_on(&Hit::Show);
        h.lift();
        let mut end = phone("show", true);
        end.a.secret = h.a.secret;
        end.look();
        let ink = |cv: &Canvas, at: Box4| 1. - light(cv, at).0 / light(cv, TILE).0;
        let (near, mark, words) = (ink(&end.cv, NEAR), ink(&end.cv, MARK), light(&end.cv, UNDER).0);
        let mut there = None;
        film(&mut h, "comes", 40, |h, n| {
            let tile = light(&h.cv, TILE).0;
            if tile > 0.1 {
                // (as much of the code as of the tile it lies on, and as much of the words)
                assert!((ink(&h.cv, NEAR) - near).abs() < 0.03 && (ink(&h.cv, MARK) - mark).abs() < 0.03, "picture {n}, {tile} of the tile");
                assert!((light(&h.cv, UNDER).0 / words - tile).abs() < 0.12, "picture {n}: {} of the words, {tile} of the tile", light(&h.cv, UNDER).0 / words);
            }
            if tile == 1. && there.is_none() {
                there = Some(n);
            }
        });
        assert!(there.is_some_and(|n| n < 24), "{there:?}");
        let ring = (180. - 24., GROUND.1 + 168. - 24., 48., 48.);
        let r = fp::bounds(ring.0, ring.1, ring.2, ring.3);
        assert!(h.cv.px.iter().zip(end.cv.px.iter()).enumerate().all(|(i, (a, b))| a == b || r.contains(i as i32 % 720, i as i32 / 720)), "the page as it is always drawn");
        assert_eq!(h.a.composer.view.stirs.get(), 0, "and nothing but the ring goes on");
        assert_eq!(read_off(&h.cv), [h.a.pairing_url()]);
    }

    /// The internet comes a moment later: until then there is the tile with the ring, and it is only said that there is no code yet if that takes longer. Then the code is there, and the words for
    /// it. When the line breaks it is gone as soon.
    #[test]
    fn a_code_that_comes_later_is_there_at_once_on_a_tile_that_stands() {
        let _look = studio();
        let mut h = phone("first", false);
        h.down_on(&Hit::Show);
        h.lift();
        film(&mut h, "soon", 40, |h, n| {
            assert!(light(&h.cv, UNDER).0 < 0.001 || n < 8, "picture {n}: nothing is said yet");
        });
        film(&mut h, "later", 60, |_, _| {});
        assert!(light(&h.cv, UNDER).0 > 0.01, "now it is");
        h.a.relay_up = true;
        h.a.dirty = true;
        let mut seen = Vec::new();
        film(&mut h, "there", 60, |h, n| {
            assert!(light(&h.cv, TILE).0 > 0.999, "picture {n}: the tile stands");
            seen.push((light(&h.cv, UNDER).0, light(&h.cv, MARK).0));
        });
        assert!(seen.windows(2).all(|w| w[1].1 <= w[0].1 + 1e-4) && seen[7].1 > seen[8].1 - 1e-4 && seen[8].1 == seen[59].1, "all of its light in 120 ms: {seen:?}");
        assert!(seen.iter().position(|s| s.0 < 0.001).is_some_and(|n| (6..12).contains(&n)) && seen[59].0 > 0.01, "the words before went first");
        assert_eq!(read_off(&h.cv), [h.a.pairing_url()]);
        h.a.relay_up = false;
        h.a.dirty = true;
        let mut dark = Vec::new();
        film(&mut h, "goes", 40, |h, n| {
            assert!(light(&h.cv, TILE).0 > 0.999, "picture {n}: the tile stands");
            dark.push(1. - light(&h.cv, MARK).0);
        });
        assert!(dark.windows(2).all(|w| w[1] <= w[0] + 1e-4) && dark[9] < 0.001, "{dark:?}");
        // (no way there at all is another page)
        h.a.no_way = Some(NoWay::Offline);
        h.a.dirty = true;
        film(&mut h, "offline", 30, |_, _| {});
        assert!(light(&h.cv, TILE).0 < 0.01 && h.there(&Hit::Wifi));
    }

    /// What floats over a page lies on a shade: the page gets darker as the box comes and light again as it goes, every line on it stays where it is, and in the end it is the page as it was. The
    /// keys one writes with stay as they are.
    #[test]
    fn a_page_gets_a_shade_behind_what_floats_over_it() {
        let _look = studio();
        let (mut h, ..) = super::super::tests::with_mac();
        h.a.composer.view.go(Page::Mac);
        h.look();
        // (how sharp the names and the rows over the box are, and how light)
        let seen = |cv: &Canvas| {
            let mut edges = 0u64;
            for y in 60..1000 {
                edges += (1..720).map(|x| u64::from((cv.get(x, y) & 255).abs_diff(cv.get(x - 1, y) & 255)).pow(2)).sum::<u64>();
            }
            (edges, light(cv, (0., 30., 360., 470.)).0)
        };
        let (before, was) = (seen(&h.cv), h.cv.px.to_vec());
        h.down_on(&Hit::Unpair);
        h.lift();
        let mut way = vec![before];
        film(&mut h, "floats", 40, |h, _| way.push(seen(&h.cv)));
        assert!(way[4..].windows(2).all(|w| w[1].0 <= w[0].0 + w[0].0 / 50), "it only gets darker: {way:?}");
        let open = *way.last().unwrap();
        assert!((0.2..0.36).contains(&(open.0 as f64 / before.0 as f64)) && (0.5..0.6).contains(&(open.1 / before.1)), "{before:?} {open:?}");
        h.down_on(&Hit::No);
        h.lift();
        film(&mut h, "falls", 40, |_, _| {});
        // (the two drops are never still)
        let drops = fp::bounds(0., 60., 360., 140.);
        let off = (0..was.len()).filter(|i| h.cv.px[*i] != was[*i] && !drops.contains(*i as i32 % 720, *i as i32 / 720)).count();
        assert_eq!(off, 0, "and there is the page as it was");
        // with the keyboard up a menu has the field and the keys before it, as sharp as they were
        let (mut h, ..) = super::super::tests::with_mac();
        h.a.composer.typing = true;
        h.look();
        let keys = |cv: &Canvas| cv.px[720 * (1600 - 412)..].to_vec();
        let was = keys(&h.cv);
        h.down_on(&Hit::Plus);
        h.lift();
        film(&mut h, "menu", 40, |h, n| assert!(n < 12 || keys(&h.cv) == was, "picture {n}: the keys are as they were"));
    }

    /// Another code in its place is there at once, and nothing else on the page changes.
    #[test]
    fn a_new_code_takes_the_place_of_the_old_one() {
        let _look = studio();
        let mut h = phone("show", true);
        h.a.secret = Some([3; 32]);
        h.a.dirty = true;
        let tile = fp::bounds(GROUND.0, GROUND.1, GROUND.2, GROUND.2);
        let ring = fp::bounds(180. - 24., GROUND.1 + 168. - 24., 48., 48.);
        let mut last = h.cv.px.to_vec();
        film(&mut h, "another", 6, |h, n| {
            let off = |i: usize| h.cv.px[i] != last[i] && !ring.contains(i as i32 % 720, i as i32 / 720);
            let changed = (0..720 * 1600).filter(|i| off(*i)).count();
            assert!((0..720 * 1600).all(|i| !off(i) || tile.contains(i as i32 % 720, i as i32 / 720)) && (changed > 0) == (n == 0), "picture {n}: only the code, once: {changed}");
            last = h.cv.px.to_vec();
        });
        assert_eq!(read_off(&h.cv), [h.a.pairing_url()]);
    }

    #[test]
    fn an_address_at_home_is_told_from_one_in_the_internet() {
        for home in ["192.168.1.20:4242", "10.0.0.7:1", "172.20.1.1:9", "169.254.3.3:80"] {
            assert!(at_home(home), "{home}");
        }
        assert!(!at_home("93.184.216.34:4242") && !at_home("somewhere"));
    }
}
