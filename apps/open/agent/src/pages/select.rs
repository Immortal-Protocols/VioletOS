//! Which app is to be changed (562 of the canvas; the owner, 26 December: "472 rows, as on Home, is better"): all of them in rows, those one made oneself first, with the day they
//! were changed last where the phone knows it. A touch on one leads to the step that asks what should change (pages/talk.rs, `Scene::Wish`); there its sign and its name appear in
//! the field (compose.rs `tag`). Nothing goes from here to there. A search at the foot, and what runs down goes softly out of sight under it, down to the glass (`Pen::scrolls`).
use super::*;
use crate::wish::{App, Whose};

const TOP: f32 = LISTS;

/// An app's sign, `side` across: the one it has on Home and everywhere (`violet::shop::parts::of_app`), or another one that was handed over with it. It stands free.
pub fn sign(p: &mut Pen, name: &str, sign: &str, x: f32, y: f32, side: f32) {
    let ink = p.ink(INK);
    sign_on(p.cv, name, sign, (x, y + p.down), side, ink);
}
/// The same on any canvas.
pub fn sign_on(cv: &mut Canvas, name: &str, sign: &str, (x, y): (f32, f32), side: f32, ink: u32) {
    let of = if sign.is_empty() { violet::shop::parts::of_app(name, "") } else { sign.into() };
    fp::initial::draws_itself(cv, &of, x, y, side, f32::INFINITY, ink);
}
/// The same of which only `k` is there, `blur` points out of focus: one that appears where it stands.
#[allow(clippy::too_many_arguments)]
pub fn sign_soft(p: &mut Pen, name: &str, sign: &str, x: f32, y: f32, side: f32, blur: f32, k: f32, ink: u32) {
    // (what a hand drew can stand out of its box a little)
    let (room, y) = (p.rect(x - 4., y - 4., side + 8., side + 8.), y + p.down);
    fp::focus::soft(p.cv, room, blur, k * p.seen, ink, |own, dx, dy| sign_on(own, name, sign, (x + dx as f32 / fp::SCALE, y + dy as f32 / fp::SCALE), side, WHITE));
}

/// An app in a line of its own, 20 high, from `at` on and no wider than `w`: what one sees of its sign begins there, on the column of the words under it, and its name `NAMED` after that.
/// `k` of it is there: it comes into focus where it stands. (Nothing of a sign is ever cut: 27 December, the owner, of this line in the field and over one's own words.)
#[allow(clippy::too_many_arguments)]
pub fn named(p: &mut Pen, name: &str, of: &str, title: &str, (x, y): (f32, f32), w: f32, ink: u32, k: f32) {
    let title = p.f.fit(super::pen::small(), title, w - NAMED);
    p.text_soft(super::pen::small(), &title, x + NAMED, y, ink, k);
    // (what stands for one that is not there yet is a sign of lines: it has more room round it in its box than one a hand drew)
    if of.is_empty() && name.is_empty() {
        p.sign_soft("app", (x - 2.5, y, 20., 20.), 20., 1.6, INK, k, 1.);
    } else if k >= 0.999 {
        sign(p, name, of, x - 1., y, 20.);
    } else {
        sign_soft(p, name, of, x - 1., y, 20., 4. * (1. - k), k, INK);
    }
}
pub const NAMED: f32 = 26.;

pub fn apps(p: &mut Pen, a: &Agent) {
    let v = p.view;
    let up = v.slide_at(&v.seeks, violet::keyboard::pace(v.seeking), v.seeking, p.now);
    let floor = compose::floor(up);
    let bar = floor - compose::LOW;
    let found: Vec<&App> = v.apps.iter().filter(|app| app.is_called(&v.search)).collect();
    let groups: Vec<(&str, Vec<&App>)> = [("Made by me", true), ("On this phone", false)].map(|(label, mine)| (label, found.iter().copied().filter(|app| (app.whose == Whose::Mine) == mine).collect::<Vec<_>>())).into_iter().filter(|g| !g.1.is_empty()).collect();
    let total: f32 = groups.iter().map(|g| LABELED + (ROW_1 + GAP) * g.1.len() as f32 - GAP).sum();
    let room = bar - lists::OVER - TOP;
    let off = {
        let mut list = v.list.borrow_mut();
        list.resize(room, total - room);
        list.step(p.now);
        fp::snap(list.offset())
    };
    let now = violet::time::now_utc();
    p.scrolls(off, Some(Foot { bar, left: total - room - off, keys: up }), |p| {
        p.title("Mod an app");
        let mut y = TOP;
        for (label, apps) in &groups {
            p.label(label, y + 28.);
            y += LABELED;
            for app in apps {
                if !p.away(0., y, 360., ROW_1) {
                    row(p, app, &crate::chats::day(app.at, now, a.city), y);
                }
                y += ROW_1 + GAP;
            }
            y -= GAP;
        }
    });
    p.rolls(Roll::List, 0., HEAD_END, 360., 800. - HEAD_END);
    if groups.is_empty() {
        p.balanced(super::pen::small(), if v.search.trim().is_empty() { "No app is on this phone yet." } else { "Nothing found" }, 60., 300., 230., SOFT);
    }
    p.disc(Hit::Back, "left", 20., HEADS[0], HEAD_TOP);
    compose::keyboard(p, a, &v.search_keys, up);
    compose::search(p, a, floor);
    compose::preview(p, a, &v.search_keys, up);
}

/// An app: its sign, its name, and when it was changed last.
fn row(p: &mut Pen, app: &App, day: &str, y: f32) {
    let hit = Hit::App(app.name.clone());
    let tone = p.tone(&hit, (EDGE, y, 360. - 2. * EDGE, ROW_1));
    p.row(Some(hit), y, ROW_1);
    p.on(lit(BOX, tone), |p| {
        sign(p, &app.name, &app.sign, COLUMN, y + (ROW_1 - ROW_SIGN) / 2., ROW_SIGN);
        let right = COLUMN_END - p.width(super::pen::small(), day);
        p.text(super::pen::small(), day, right, y + 22., SOFT);
        p.line(word(), &app.title, AFTER_SIGN, y + 22., if day.is_empty() { COLUMN_END } else { right - 12. } - AFTER_SIGN, INK);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sign an app of this phone can have: of the apps that came with it, and those the App Store and My Violet give to one that was made.
    const OWN: [&str; 21] = ["music", "notes", "recorder", "calculator", "compass", "maps", "chess", "meld", "health", "bitchat", "arcade", "store", "settings", "myviolet", "pixels", "missions", "ladybird", "community", "moonlander", "hypernova", "camera"];
    const GIVEN: [&str; 44] = [
        "home", "lock", "keyboard", "volume", "bell", "drops", "round", "bigclock", "spring", "moon", "words", "split", "lens", "torch", "repo", "fork", "time", "photo", "star", "look", "motion", "gesture", "smile", "letters", "sheet", "plan", "book", "music",
        "recorder", "calculator", "compass", "notes", "arcade", "health", "browser", "weather", "messages", "clock", "orbit", "calendar", "chess", "dice", "scorekeeper", "sprout",
    ];

    fn drawn(name: &str, sign: &str, side: f32) -> Canvas {
        let mut cv = Canvas::new(120, 120);
        sign_on(&mut cv, name, sign, (15., 15.), side, WHITE);
        cv
    }

    /// (With AGENT_SCREEN_OUT: all of them on one sheet, 20 and 30 across, twice as large as on the glass.)
    #[test]
    fn a_sign_beside_a_name_is_never_cut() {
        let all: Vec<(&str, &str)> = OWN.map(|n| (n, "")).into_iter().chain(GIVEN.map(|s| ("", s))).collect();
        let mut sheet = Canvas::new(720, 1600);
        for (n, (name, sign)) in all.iter().enumerate() {
            for (row, side) in [20., 30.].into_iter().enumerate() {
                let cv = drawn(name, sign, side);
                let lit: Vec<(f32, f32)> = (0..120).flat_map(|y| (0..120).map(move |x| (x, y))).filter(|(x, y)| cv.get(*x, *y) & 0xff > 0x30).map(|(x, y)| (x as f32 / 2. - 15., y as f32 / 2. - 15.)).collect();
                let (l, r) = lit.iter().fold((99f32, -99f32), |a, p| (a.0.min(p.0), a.1.max(p.0 + 0.5)));
                let (t, b) = lit.iter().fold((99f32, -99f32), |a, p| (a.0.min(p.1), a.1.max(p.1 + 0.5)));
                assert!(lit.len() > 60, "{name}{sign} at {side}: nothing of it is seen");
                assert!(l >= -1. && t >= -1. && r <= side + 1. && b <= side + 1., "{name}{sign} at {side}: from {l}, {t} to {r}, {b}");
                let (x0, y0) = ((n % 10) as i32 * 72 + 6, (n / 10) as i32 * 150 + row as i32 * 70 + 10);
                for y in 0..70 {
                    for x in 0..70 {
                        sheet.blend(x0 + x, y0 + y, 0xffff_ffff, (cv.get(x + 28, y + 28) & 0xff) as f32 / 255.);
                    }
                }
            }
        }
        super::super::tests::picture(&sheet, "signs");
    }
}
