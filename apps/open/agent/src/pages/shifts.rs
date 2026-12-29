//! Words do not tremble. (27 December, the owner: "lots of things still have pixel shift, for example in the agent when clicking new app the 'An app that' preview text in the box pixel-shifts,
//! rasterizes around, not good".) Every movement on her pages is walked frame by frame, and in each of them a block of words is what it is at rest: moved by whole pixels of the glass, all of
//! it together, or paler. Never set anew at another place between two pixels.
use super::tests::{picture, with_mac, Hand};
use super::*;

/// A block of words as it stands in the end.
struct Block {
    name: &'static str,
    /// Its dots, and how light each of them is (device pixels).
    dots: Vec<(i32, i32, f32)>,
    /// Some of them, to look for it by.
    few: Vec<(i32, i32, f32)>,
    /// It goes to the side, too.
    aside: bool,
}
/// How it is found in a picture: how far from its place, how much of it is there, and how unlike it is what is there (0: the same; 1: something else).
#[derive(Clone, Copy, Debug)]
struct Found {
    by: (i32, i32),
    there: f32,
    unlike: f32,
}
fn light(cv: &Canvas, x: i32, y: i32) -> Option<f32> {
    cv.bounds().contains(x, y).then(|| (cv.get(x, y) & 0xff) as f32)
}
fn like(cv: &Canvas, dots: &[(i32, i32, f32)], by: (i32, i32)) -> Option<Found> {
    let mut sums = [0f64; 5];
    for &(x, y, own) in dots {
        let (own, is) = (f64::from(own), f64::from(light(cv, x + by.0, y + by.1)?));
        for (s, v) in sums.iter_mut().zip([own, is, own * own, own * is, is * is]) {
            *s += v;
        }
    }
    // (what is there as a ground and so much of these words on it, and what that leaves)
    let n = dots.len() as f64;
    let [a, b, aa, ab, bb] = sums;
    let (own, both, all) = (aa - a * a / n, ab - a * b / n, bb - b * b / n);
    let there = both / own.max(1e-9);
    // (a dot is a whole number: one step of light is no difference)
    let left = (all - there * both - 0.6 * n).max(0.);
    Some(Found { by, there: there as f32, unlike: (left / (there * there * own).max(1e-9)) as f32 })
}

impl Block {
    fn of(cv: &Canvas, name: &'static str, (x, y, w, h): Box4, aside: bool) -> Block {
        let r = fp::bounds(x, y, w, h);
        let dots: Vec<(i32, i32, f32)> = (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| (x, y, light(cv, x, y).unwrap())).collect();
        let (least, most) = dots.iter().fold((255f32, 0f32), |a, d| (a.0.min(d.2), a.1.max(d.2)));
        assert!(most - least > 30., "{name}: nothing is written at {x}, {y} ({w} by {h})");
        // (where it is lightest and darkest beside each other, all over it)
        let edges: Vec<(i32, i32, f32)> = dots.windows(2).filter(|d| (d[0].2 - d[1].2).abs() > (most - least) * 0.5).flat_map(|d| [d[0], d[1]]).collect();
        let few = edges.iter().step_by((edges.len() / 60).max(1)).copied().collect();
        Block { name, dots, few, aside }
    }
    /// `from`: where it was in the picture after this one. In one picture nothing goes further than some thirty points.
    fn found(&self, cv: &Canvas, from: (i32, i32)) -> Option<Found> {
        let wide = if self.aside { 40 } else { 2 };
        let places = (from.0 - wide..=from.0 + wide).flat_map(|x| (from.1 - 70..=from.1 + 70).map(move |y| (x, y)));
        let mut near: Vec<Found> = places.filter_map(|by| like(cv, &self.few, by)).filter(|f| f.there > 0.1).collect();
        near.sort_by(|a, b| a.unlike.total_cmp(&b.unlike));
        near.iter().take(8).filter_map(|f| like(cv, &self.dots, f.by)).filter(|f| f.there > 0.12).min_by(|a, b| a.unlike.total_cmp(&b.unlike))
    }
}

/// Walk what was begun to its end, and look for the words that stand there then in every picture before, from the last one back to where they come from. A block's box, and whether it goes
/// to the side, too.
fn walks(h: &mut Hand, name: &str, blocks: impl Fn(&Hand) -> Vec<(&'static str, Box4, bool)>) {
    let mut pictures: Vec<(Canvas, bool, (f32, f32))> = Vec::new();
    for n in 0..90 {
        h.now += Duration::from_millis(16);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        h.a.step_slip();
        let mut c = Canvas::new(720, 1600);
        c.copy_rows(&h.cv, 0, 1600);
        if n % super::feel::every(3) == 0 {
            picture(&h.cv, &format!("film-{}-{n:03}", name.replace([' ', ','], "-")));
        }
        // (what appears out of focus where it stands is no block of words yet, nor is a line the field has no room for; and under the soft edges nothing is to be read)
        let v = &h.a.composer.view;
        pictures.push((c, v.tagged.get().is_some() || v.field.borrow().lines.moving(), v.clear.get()));
        if !moves(&h.a) {
            break;
        }
        assert!(n < 89, "{name} never comes to rest");
    }
    let rest = &pictures[pictures.len() - 1].0;
    for (what, at, aside) in blocks(h) {
        let block = Block::of(rest, what, at, aside);
        let (mut seen, mut last) = (0, Found { by: (0, 0), there: 1., unlike: 0. });
        for (n, (cv, appears, clear)) in pictures.iter().enumerate().rev() {
            let Some(is) = block.found(cv, last.by).filter(|_| !(*appears && what.starts_with("soft"))) else { break };
            let (top, foot) = (at.1 + is.by.1 as f32 / 2., at.1 + at.3 + is.by.1 as f32 / 2.);
            if at.1 < h.a.composer.view.field_top.get() && (top < clear.0 || foot > clear.1) {
                break;
            }
            if is.unlike > 0.05 {
                // (before it is there at all something else stands in its place: other words that go as these come are seen for a picture or two)
                let before = pictures[..n].iter().rev().take(3).filter_map(|p| block.found(&p.0, last.by)).any(|f| f.unlike <= 0.05);
                if !before && last.there < 0.6 || !before && seen > 2 && n < 3 {
                    break;
                }
                picture(cv, "shifts-is");
                picture(rest, "shifts-rest");
                panic!("{name}, picture {n} of {}: \"{}\" is not what it is at rest: {is:?}, and in the next one {last:?}", pictures.len(), block.name);
            }
            (seen, last) = (seen + 1, is);
        }
        println!("{name}: \"{what}\" seen in {seen} of {} pictures, from {:?}", pictures.len(), last.by);
        assert!(seen > if what.starts_with("soft") { 0 } else { 2 }, "{name}: \"{what}\" was seen in {seen} of {} pictures", pictures.len());
    }
}

/// The last line that is written in the field, its keys and what they say, as one: none of it moves in the others.
fn field(h: &Hand) -> Vec<(&'static str, Box4, bool)> {
    field_to(h, 340.)
}
/// The same as far as the white key, where the lines of that turn into another sign meanwhile: lines.rs looks at those.
fn field_to(h: &Hand, right: f32) -> Vec<(&'static str, Box4, bool)> {
    let foot = compose::floor(h.a.composer.kb.get().value());
    vec![("the field", (24., foot - 92., right - 24., 82.), false)]
}

/// Only its keys, and the hint: that turns into another one meanwhile.
fn keys(h: &Hand) -> Vec<(&'static str, Box4, bool)> {
    let foot = compose::floor(h.a.composer.kb.get().value());
    vec![("the field's keys", (24., foot - 58., 316., 48.), false), ("soft hint", (28., foot - 92., 120., 24.), false)]
}

fn hand(talks: &[(bool, &str)]) -> Hand {
    let (mut h, ..) = with_mac();
    h.a.on_json(super::tests::says_models(1, "codex", ("gpt-6.2-sol", "medium"), None));
    h.a.sys_hook = Box::new(|l| if l == "installed" { "tides\t9000\tTide Table\nsunslip\t100\tSunslip\n".into() } else { "ok".into() });
    h.a.lines = talks.iter().map(|(you, t)| (*you, t.to_string())).collect();
    h.look();
    h
}

#[test]
fn words_that_move_are_never_set_anew() {
    let _look = studio();
    // a new app is asked for: the field grows out of what it was, with its hint, its keys and the keyboard
    let mut h = hand(&[]);
    h.a.chosen(Hit::Tip(1));
    walks(&mut h, "a new app", |h| {
        let name = compose::floor(1.) - 92. - 32.;
        [keys(h), vec![("the question", (70., 288., 220., 34.), false), ("soft name", (56., name, 70., 20.), false)]].concat()
    });
    // and back again
    h.a.chosen(Hit::Back);
    walks(&mut h, "back from it", |h| [keys(h), vec![("the question", (40., 368., 280., 34.), false), ("a line to begin with", (56., 548., 120., 20.), false)]].concat());
    // an app is to be changed: another page, and then the step
    h.a.chosen(Hit::Tip(0));
    walks(&mut h, "the apps", |h| {
        let row = h.a.composer.view.target(&Hit::App("tides".into())).unwrap();
        vec![("title", (120., NAME_TOP, 120., 22.), false), ("a row", (64., row.1 + 20., 120., 24.), false), ("the search", (50., 748., 60., 20.), false)]
    });
    h.a.chosen(Hit::App("sunslip".into()));
    walks(&mut h, "the step", |h| [keys(h), vec![("the question", (50., 288., 260., 34.), false)]].concat());
}

const TALK: [(bool, &str); 2] = [(true, "Why is my battery low?"), (false, "Maps was open for two hours with the screen on. That took 38 of the 60 per cent you used today.")];

#[test]
fn words_in_the_field_go_with_the_keyboard_and_with_what_is_written() {
    let _look = studio();
    let mut h = hand(&TALK);
    let said = |h: &Hand| {
        let _ = h;
        vec![("her words", (24., TOP + 44. + 20. + 40., 300., 72.), false)]
    };
    h.a.chosen(Hit::Field);
    walks(&mut h, "the keyboard comes", |h| [field(h), said(h)].concat());
    // a second line, a third, and none again
    for words in ["Make a tea timer that rings twice and runs down", "Make a tea timer that rings twice and runs down in the top edge until I touch it, and then once more", "Tea"] {
        h.a.composer.draft = words.into();
        walks(&mut h, words, |h| {
            let mut all = field(h);
            all[0].0 = "soft field";
            if words.len() > 40 {
                let first = compose::floor(1.) - 68. - 24. * h.a.composer.view.field.borrow().lines.value;
                all.push(("the first line", (30., first, 270., 24.), false));
            }
            all
        });
    }
    h.a.composer.typing = false;
    walks(&mut h, "the keyboard goes", |h| field(h));
    // and what the menus say, as they come and go
    h.a.chosen(Hit::Plus);
    walks(&mut h, "the menu of the plus", |h| {
        let (x, y, ..) = h.a.composer.view.target(&Hit::Change).unwrap();
        vec![("a word of the menu", (x + 46., y + 14., 100., 20.), false)]
    });
}

#[test]
fn a_talk_is_lifted_all_in_one() {
    let _look = studio();
    let long: Vec<(bool, &str)> = scenes::LONG_TALK.to_vec();
    let mut h = hand(&long);
    // what is said comes under it, in a page that is full
    h.a.composer.draft = "Yes, and make it a quiet one".into();
    h.look();
    h.a.chosen(Hit::Go);
    walks(&mut h, "said into a full page", |h| {
        let bar = h.a.composer.view.field_top.get();
        // (her ring stands under it, and under that nothing yet: 20 over the field)
        let words = bar - 20. - 30. - 20. - 10. - 24.;
        [field_to(h, 294.), vec![("one's own words in their box", (110., words - 10., 238., 44.), false)]].concat()
    });
    // and in one that is not
    let mut h = hand(&TALK);
    h.a.composer.draft = "Dim it, then".into();
    h.look();
    h.a.chosen(Hit::Go);
    walks(&mut h, "said into a short talk", |_| vec![("her words", (24., TOP + 44. + 20., 300., 72.), false), ("one's own words in their box", (220., TOP + 44. + 20. + 72. + 24., 128., 44.), false)]);
}
const TOP: f32 = talk::TOP;

/// Something is said under her words: her ring goes on to what is new, and her words take its room. As long as anything of the ring is seen it stands over them as it did, and never in
/// them, also in a page that is lifted meanwhile.
#[test]
fn her_ring_goes_out_over_her_words_and_not_in_them() {
    let _look = studio();
    for talks in [&TALK[..], &scenes::LONG_TALK[..]] {
        let mut h = hand(talks);
        h.a.composer.draft = "Dim it, then".into();
        h.look();
        h.a.chosen(Hit::Go);
        let mut seen = 0;
        for _ in 0..40 {
            h.now += Duration::from_millis(16);
            draw(&h.a, &mut h.cv, &h.f, h.now);
            let Some((place, _)) = h.a.composer.view.glow.borrow().out.filter(|o| o.0.2 > 0.) else { continue };
            // (from its lower edge down to the first of the letters)
            let foot = fp::px(place.1 + place.2 / 2. + 2.);
            let words = (foot..foot + 80).find(|y| (fp::px(24.)..fp::px(120.)).any(|x| h.cv.get(x, *y) & 0xff > 0xa0));
            let far = words.map(|y| (y - foot) as f32 / 2. + 2.);
            assert!(far.is_some_and(|far| (items::UNDER..items::UNDER + 9.).contains(&far)), "picture {seen}: {far:?} under it");
            seen += 1;
        }
        assert!(seen > 6, "{seen}");
    }
}

/// One hint goes, and then the other one comes in its place: never are the two seen in each other.
#[test]
fn a_hint_turns_into_another_one_softly() {
    let _look = studio();
    let mut h = hand(&[]);
    let row = |h: &Hand| -> Vec<u32> {
        let y = fp::px(compose::floor(0.) - 68. - 12.);
        (fp::px(30.)..fp::px(200.)).map(|x| (y - 14..y + 12).map(|y| h.cv.get(x, y) & 0xff).max().unwrap()).collect()
    };
    let was = row(&h);
    // (a build begins, and one can add something to it)
    h.a.lines = vec![(true, "Make a tea timer".into())];
    h.a.on_json(serde_json::json!({"t": "state", "conversation_id": h.a.chat.conversation.clone(), "state": "thinking"}));
    let (mut most, mut least) = (0, 255);
    let mut last = was.clone();
    for _ in 0..40 {
        h.now += Duration::from_millis(16);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        let is = row(&h);
        most = most.max(is.iter().zip(&last).map(|(a, b)| a.abs_diff(*b)).max().unwrap());
        least = least.min(*is.iter().max().unwrap());
        last = is;
    }
    assert!(last != was && least < 0x24 && most < 0x38, "in between nothing is there ({least:x}), and no picture jumps ({most:x})");
}

/// A chat has gone, or is there again: the rows under it come up, or go down, each with all that is written on it, pixel for pixel.
#[test]
fn a_list_closes_up_with_its_words() {
    let _look = studio();
    let (a, ..) = super::tests::shown("chats-down", &Typography::load());
    let mut h = Hand::new(a);
    h.a.sys_hook = Box::new(|_| "ok".into());
    h.look();
    let id = |n: usize| format!("{n:032x}");
    let rows = |h: &Hand| {
        [(5, "the next row"), (4, "the one after it")].map(|(n, name)| {
            let at = h.a.composer.view.target(&Hit::Chat(id(n))).unwrap();
            // (beside what the edge keeps of the one that goes)
            (name, (at.0 + 40., at.1 + GAP / 2., at.2 - 40., ROW_2), false)
        })
    };
    let at = h.a.composer.view.target(&Hit::Chat(id(6))).unwrap();
    let place = fp::bounds(at.0, at.1 + GAP / 2., at.2, ROW_2);
    violet::frame::stands_at(Some(h.now));
    h.a.composer.view.taken.get_mut().sends(slip::id_of(&Hit::Chat(id(6))), place);
    walks(&mut h, "the list closes up", |h| rows(h).to_vec());
    violet::frame::stands_at(Some(h.now));
    let (x, y) = (30, (place.y0 + place.y1) / 2);
    assert!(h.a.slip_grabs(x, y, 1) && h.a.composer.view.taken.get_mut().release(x, y, 2));
    walks(&mut h, "and makes room again", |h| rows(h).to_vec());
    violet::frame::stands_at(None);
}

/// Where every line that is written on the page stands in this picture (points), by its words.
fn lines_of(h: &Hand) -> Vec<(String, f32)> {
    h.a.composer.view.ruler.borrow().iter().filter_map(|d| if let Noted::Words(w, at) = &d.what { Some((w.clone(), at.1)) } else { None }).collect()
}
/// Follow all the lines of the page through what was begun, until it rests. Each goes to its place in one movement: never far in one picture, and not past it and back. How far they went.
fn goes_once(h: &mut Hand, name: &str) -> f32 {
    let mut film = vec![lines_of(h)];
    for n in 0..150 {
        h.now += Duration::from_micros(16_667);
        h.a.watch(h.now);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        if n % super::feel::every(4) == 0 {
            picture(&h.cv, &format!("film-once-{}-{n:03}", name.replace(' ', "-")));
        }
        film.push(lines_of(h));
        if !moves(&h.a) && n > 8 {
            break;
        }
        assert!(n < 149, "{name} never comes to rest");
    }
    let (field, mut most, mut seen) = (h.a.composer.view.field_top.get(), 0f32, 0);
    let (last, before) = film.split_last().unwrap();
    for (words, end) in last.iter().filter(|l| (HEAD_END..field).contains(&l.1) && l.0.len() > 5) {
        let mut way: Vec<f32> = before.iter().rev().map_while(|f| f.iter().find(|l| l.0 == *words).map(|l| l.1)).collect();
        way.reverse();
        way.push(*end);
        let from = way[0];
        let far = way.windows(2).fold(0f32, |a, w| a.max((w[1] - w[0]).abs()));
        // (one that has further to go is faster, by as much: a spring of 0.42 s takes a tenth of the way in its fastest picture)
        assert!(far < 4. + 0.12 * (end - from).abs(), "{name}: \"{words}\" jumps by {far}: {way:?}");
        assert!(way.iter().all(|y| (from.min(*end) - 1.01..=from.max(*end) + 1.01).contains(y)), "{name}: \"{words}\" goes past its place and back: {way:?}");
        (most, seen) = (most.max((end - from).abs()), seen + 1);
    }
    assert!(seen > 3, "{name}: only {seen} lines are seen");
    most
}

/// A full talk, whatever comes into it: what one says, what she does and writes, a plan one says yes to, something that begins to be made, also under the keyboard. All that stands there goes
/// to its place in one movement. (27 December: as something began to be made her first line pushed the page up by 88 points in one picture, and then back by 40. And the phone kept only the last
/// twelve lines of a talk: from the thirteenth on, each new one took the oldest away, and the whole page jumped by its height.)
#[test]
fn a_full_talk_goes_to_its_place_in_one_movement() {
    let _look = studio();
    let long = || -> Vec<(bool, String)> { (0..6).flat_map(|n| [(true, format!("Question number {n}")), (false, format!("Answer {n} takes a few lines, {n} of them, so that all of page {n} is full of what {n} people said."))]).collect() };
    let full = || {
        let mut h = hand(&[]);
        h.a.lines = long();
        h.look();
        h
    };
    let makes = |all: &[&str]| serde_json::json!({"steps": all.iter().map(|t| serde_json::json!({"text": t, "s": 4})).collect::<Vec<_>>()});
    let brief = "Mod github.com/Leanderlorenzo/violet-droplet-volume for me and change this: bigger drops, on the left";
    // (what a mission is handed over with: its build is known by it, and stands under it)
    let mission = super::tests::BRIEF;
    let says = |h: &Hand, words: &str| lines_of(h).iter().any(|l| l.0 == words);
    // one says it, she thinks, it waits in line, it begins, it is made
    let mut h = full();
    h.a.composer.draft = brief.into();
    h.look();
    h.a.chosen(Hit::Go);
    assert!(goes_once(&mut h, "said") > 30.);
    let id = h.a.chat.conversation.clone();
    let state = |s: &str| serde_json::json!({"t": "state", "conversation_id": id, "state": s});
    h.a.on_json(state("thinking"));
    goes_once(&mut h, "she thinks");
    h.a.on_json(super::tests::builds(1, "queued", makes(&[])));
    goes_once(&mut h, "it waits in line");
    h.a.on_json(super::tests::builds(2, "building", makes(&["Starting"])));
    goes_once(&mut h, "it begins");
    h.a.on_json(state("listening"));
    goes_once(&mut h, "she is done");
    h.a.on_json(super::tests::builds(3, "building", makes(&["Starting", "Writing main.rs"])));
    goes_once(&mut h, "it is made");
    // it begins under what was asked for, at once, and with the keyboard up
    for typing in [false, true] {
        let mut h = hand(&[]);
        h.a.lines = long();
        h.a.say_line(true, mission.into());
        h.a.composer.typing = typing;
        h.look();
        assert!(!says(&h, "Starting"));
        h.a.on_json(super::tests::builds(1, "building", makes(&["Starting"])));
        let far = goes_once(&mut h, if typing { "it begins under the keyboard" } else { "it begins at once" });
        assert!(far > 30. && says(&h, "Starting"), "{far}: her first line is there, and the page made room for it");
        h.a.on_json(super::tests::builds(2, "building", makes(&["Starting", "Writing main.rs"])));
        goes_once(&mut h, if typing { "it is made under the keyboard" } else { "it is made after that" });
    }
    // yes to a plan
    let mut h = hand(&[]);
    let text = "I would do this:\n1. Make each drop twice as large\n2. Bring them in from the left";
    h.a.lines = [long(), vec![(true, "Bigger drops, please".into()), (false, text.into())]].concat();
    h.a.chat.plan = Some(crate::chat::Plan { id: 7, title: "Bigger drops".into(), text: text.into(), built: false });
    h.look();
    assert!(h.there(&Hit::BuildIt));
    h.a.chosen(Hit::BuildIt);
    goes_once(&mut h, "yes to a plan");
    assert!(says(&h, "Starting"));
    h.a.on_json(super::tests::builds(1, "building", makes(&["Starting"])));
    goes_once(&mut h, "it begins after that");
    // she writes an answer, and one says the next thing while the page still goes
    let mut h = full();
    let id = h.a.chat.conversation.clone();
    let writes = |text: &str, done: bool| serde_json::json!({"t": "transcript", "who": "agent", "text": text, "final": done, "conversation_id": id});
    h.a.composer.draft = "Dim it, then".into();
    h.look();
    h.a.chosen(Hit::Go);
    goes_once(&mut h, "asked");
    h.a.on_json(writes("It is dimmer now", false));
    goes_once(&mut h, "she writes");
    h.a.on_json(writes("It is dimmer now, and it stays so until the evening.", true));
    goes_once(&mut h, "she has written");
    for words in ["And now louder", "And a little warmer, please"] {
        h.a.composer.draft = words.into();
        h.a.chosen(Hit::Go);
        for _ in 0..5 {
            h.now += Duration::from_micros(16_667);
            draw(&h.a, &mut h.cv, &h.f, h.now);
        }
    }
    goes_once(&mut h, "two things at once");
}

/// One reads what was said before, and something new comes at the end: nothing of what one reads moves, and nothing of it is taken away. Once the end is seen again the talk has its last lines.
#[test]
fn what_one_reads_further_up_stays_where_it_is() {
    let _look = studio();
    let mut h = hand(&[]);
    h.a.lines = (0..6).flat_map(|n| [(true, format!("Question number {n}")), (false, format!("Answer {n} takes a few lines, {n} of them, so that all of page {n} is full of what {n} people said."))]).collect();
    h.look();
    for up in [0., 200.] {
        h.a.composer.log.borrow_mut().scroll.set(up);
        h.a.composer.log.borrow_mut().at_end = false;
        h.look();
        let before = lines_of(&h);
        for n in 0..3 {
            h.a.say_line(false, format!("Something new {up} {n} is said, {up} {n} times over, by {up} {n} people."));
            h.look();
        }
        let seen: Vec<_> = before.iter().filter(|l| (NAME_TOP..600.).contains(&l.1)).collect();
        let now = lines_of(&h);
        assert!(seen.len() > 8 && seen.iter().all(|l| now.contains(l)), "{up}: {seen:?} {now:?}");
    }
    (0..40).for_each(|n| h.a.say_line(n % 2 == 0, format!("Something more {n}")));
    assert_eq!(h.a.lines.len(), 58, "nothing goes from under who reads");
    h.a.composer.log.borrow_mut().at_end = true;
    h.look();
    h.a.say_line(true, "And now?".into());
    assert_eq!(h.a.lines.len(), 48);
    goes_once(&mut h, "at the end again");
}
