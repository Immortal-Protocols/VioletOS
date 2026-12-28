//! The chats: what goes on or waits for an answer first, then the talks, the newest at the top. A search over them at the foot.
use super::*;

/// So far over the search the last row ends.
pub const OVER: f32 = 20.;
const TOP: f32 = LISTS;
/// The white key in a row that waits for an answer.
const ANSWER: f32 = 36.;

/// What stands in a row beside its words.
enum With {
    Nothing,
    /// She does something for it, and nothing of it is made yet: her ring, which turns.
    Ring,
    /// It is being made, by its number, and what it is: her ring, which closes as far as that is. Whether it waits for the Mac.
    Made(u64, fp::made::What, f32, bool),
    Answer,
}
struct Row {
    hit: Hit,
    title: String,
    line: String,
    with: With,
    /// It goes on or waits for an answer.
    now: bool,
}

fn rows(a: &Agent) -> Vec<Row> {
    let sought = a.composer.view.search.trim();
    let mut out = Vec::new();
    let mut put = |row: Row, lines: &[(bool, String)]| {
        if crate::chats::found(sought, &format!("{} {}", row.title, row.line), lines) {
            out.push(row);
        }
    };
    let at = Instant::now();
    let away = a.builds.waiting(at);
    for job in a.builds.live() {
        let (hit, title) = (Hit::Build(job.id), job.title.clone());
        if job.waits {
            put(Row { hit, title, line: "Ready to install".into(), with: With::Answer, now: true }, &[]);
            continue;
        }
        let line = if away { "Waiting for your Mac".into() } else if job.made { format!("Building, {}\u{a0}%", job.percent(at)) } else { job.doing().into() };
        put(Row { hit, title, line, with: if job.made { With::Made(job.id, talk::makes(job.change.is_empty()), job.grown(at), away) } else { With::Ring }, now: true }, &[]);
    }
    if let Some(o) = &a.staged_offer {
        let with = |o| talk::offer_far(o).map_or(With::Ring, |far| With::Made(0, talk::makes(o.kind == "app"), far, o.state == "approving"));
        let (line, with) = match o.state.as_str() {
            "building" => (if o.pct > 0 { format!("Building, {}\u{a0}%", o.pct) } else { "Your Mac is building it".into() }, with(o)),
            "installing" | "verifying" => ("Installing".into(), with(o)),
            "approving" => ("Allow it on this phone".into(), with(o)),
            "failed" => ("It did not work".into(), With::Answer),
            "restart_ready" => ("Waits for a restart".into(), With::Answer),
            "trying" => ("Here until you restart".into(), With::Answer),
            "rolled_back" | "went_back" => ("The system from before is back".into(), With::Answer),
            "unreachable" => ("It cannot reach your Mac".into(), With::Answer),
            _ => ("Ready to install".into(), With::Answer),
        };
        put(Row { hit: Hit::Offer, title: o.title.clone(), line, with, now: true }, &[]);
    }
    let (now, city) = (violet::time::now_utc(), a.city);
    if a.lines.iter().any(|l| l.0) {
        let busy = talk::busy(a);
        let line = if busy { "Going on now".into() } else { crate::chats::when(a.chat.at, now, city) };
        put(Row { hit: Hit::Chat(a.chat.conversation.clone()), title: a.chat.title(&a.lines), line, with: With::Nothing, now: busy }, &a.lines);
    }
    for c in &a.chats.list {
        put(Row { hit: Hit::Chat(c.id.clone()), title: c.title.clone(), line: crate::chats::when(c.at, now, city), with: With::Nothing, now: false }, &c.lines);
    }
    out
}

/// What stands in the list, by which it is known when it stands somewhere else.
#[derive(Clone, PartialEq, Debug)]
pub enum Of {
    Label(&'static str),
    Row(Hit),
}
type Groups = Vec<(&'static str, Vec<Row>)>;
fn groups(a: &Agent) -> Groups {
    let (now, before): (Vec<Row>, Vec<Row>) = rows(a).into_iter().partition(|r| r.now);
    [("Now", now), ("Earlier", before)].into_iter().filter(|g| !g.1.is_empty()).collect()
}
/// Where each of them belongs, a label by the upper edge of its group, and how high all of it is.
fn placed(groups: &Groups) -> (Vec<(Of, f32)>, f32) {
    let (mut out, mut y) = (Vec::new(), TOP);
    for (label, rows) in groups {
        out.push((Of::Label(label), y));
        y += LABELED;
        for row in rows {
            out.push((Of::Row(row.hit.clone()), y));
            y += ROW_2 + GAP;
        }
        y -= GAP;
    }
    (out, y - TOP)
}
pub fn places(a: &Agent) -> (Vec<(Of, f32)>, f32) {
    placed(&groups(a))
}

pub fn chats(p: &mut Pen, a: &Agent) {
    let v = p.view;
    let up = v.slide_at(&v.seeks, violet::keyboard::pace(v.seeking), v.seeking, p.now);
    let floor = compose::floor(up);
    let bar = floor - compose::LOW;
    let groups = groups(a);
    let (places, high) = placed(&groups);
    // (what goes under the edge, or comes out of it: the others are on their way, and so is the end of the list)
    let taken = v.taken.borrow();
    let total = high - taken.ups().map(|u| u.1).sum::<f32>();
    let room = bar - OVER - TOP;
    let mut list = v.list.borrow_mut();
    list.resize(room, total - room);
    list.step(p.now);
    let off = fp::snap(list.offset());
    drop(list);
    taken.between(HEAD_END, bar);
    taken.scrolled(off);
    let mut all = places.into_iter();
    p.scrolls(off, Some(Foot { bar, left: total - room - off, keys: up }), |p| {
        p.title("Chats");
        let mut up = 0.;
        for (label, rows) in &groups {
            let alone = if let [one] = &rows[..] { taken.clears(slip::id_of(&one.hit)) } else { 0. };
            // (it goes with the last of its rows)
            if let Some((_, y)) = all.next() {
                p.faded(1. - alone, |p| p.label(label, y - up + 28.));
            }
            for (row, (_, y)) in rows.iter().zip(&mut all) {
                let y = y - up;
                let (there, more) = taken.row(slip::id_of(&row.hit), p.rect(fp::studio::EDGE, y, 360. - 2. * fp::studio::EDGE, ROW_2), if rows.len() == 1 { LABELED + ROW_2 } else { ROW_2 + GAP });
                if there && !p.away(0., y, 360., ROW_2) {
                    line(p, row, y);
                }
                up += more;
            }
        }
        taken.draw(p.cv);
        // (while only they move, only their own strips of the page are drawn)
        if taken.animating() {
            taken.strips().for_each(|r| p.lives(0., r.y0 as f32 / fp::SCALE - p.down, 360., r.height() as f32 / fp::SCALE, 0));
        }
    });
    taken.edge(p.cv);
    p.rolls(Roll::List, 0., HEAD_END, 360., 800. - HEAD_END);
    // (the words that say so come as the last one goes)
    let there = match &groups[..] { [] => 1., [(_, rows)] if rows.len() == 1 => taken.clears(slip::id_of(&rows[0].hit)), _ => 0. };
    if there > 0. {
        let words = if v.search.trim().is_empty() { "What you talk about with Violet stands here." } else { "Nothing found" };
        p.faded(there, |p| {
            p.balanced(super::pen::small(), words, 60., 300., 230., SOFT);
        });
    }
    p.disc(Hit::Back, "left", 20., HEADS[0], HEAD_TOP);
    p.disc(Hit::New, "new", 20., HEADS[1], HEAD_TOP);
    compose::keyboard(p, a, &v.search_keys, up);
    compose::search(p, a, floor);
    compose::preview(p, a, &v.search_keys, up);
}

/// One row: its name over what is to be known of it.
fn line(p: &mut Pen, row: &Row, y: f32) {
    p.row(Some(row.hit.clone()), y, ROW_2);
    let tone = p.tone(&row.hit, (EDGE, y, 360. - 2. * EDGE, ROW_2));
    let (mut x, mut right) = (COLUMN, COLUMN_END);
    match row.with {
        With::Nothing => {}
        With::Ring => {
            turning(p, COLUMN, y + (ROW_2 - ROW_SIGN) / 2., ROW_SIGN, INK);
            x = AFTER_SIGN;
        }
        With::Made(id, what, share, waits) => {
            p.on(lit(BOX, tone), |p| grows::small(p, id, what, (COLUMN + (ROW_SIGN - 30.) / 2., y + (ROW_2 - 30.) / 2.), 30., share, waits));
            x = AFTER_SIGN;
        }
        With::Answer => {
            let w = fp::snap(p.width(super::pen::small(), "Answer")) + ANSWER;
            let (x, y) = (row_end(ROW_2, ANSWER) - w, y + (ROW_2 - ANSWER) / 2.);
            p.round(x, y, w, ANSWER, ANSWER / 2., lit(WHITE, tone));
            p.text(super::pen::small(), "Answer", x + ANSWER / 2., y + 8., BLACK);
            right = x - 12.;
        }
    }
    p.line(super::pen::small(), &row.title, x, y + 20., right - x, INK);
    p.line(super::pen::small(), &row.line, x, y + 40., right - x, SOFT);
}
