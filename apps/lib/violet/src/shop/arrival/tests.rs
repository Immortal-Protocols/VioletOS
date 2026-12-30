use super::*;
use crate::{faceplate::SCALE, Rect};

const MS: u64 = 1000 / 125;

/// One moment on the way: when, how far out of focus the picture is, what the key says, its figure (where it has one), and whether
/// anything still moves.
#[derive(Debug)]
struct At {
    ms: u64,
    blur: f32,
    says: String,
    figure: Option<u32>,
    moves: bool,
    lands: bool,
}
fn at(a: &Arrival, ms: u64, moves: bool) -> At {
    At { ms, blur: a.focus().blur, says: a.says().word.clone(), figure: a.word.counts().then(|| a.figure()), moves, lands: a.arrived() }
}
/// From Install over what comes to Open, every 8 ms; `share` says how much has come.
fn way(ends: u64, share: impl Fn(u64) -> f32) -> Vec<At> {
    let begin = crate::frame::time();
    let mut a = Arrival::new(&Goal::Key(Says::icon("Install", "get")));
    (0..ends + 3000).step_by(MS as usize).map(|ms| {
        let goal = if ms < ends { Goal::Comes(Says::word("Downloading"), share(ms)) } else { Goal::Key(Says::word("Open")) };
        let moves = a.go(&goal, begin + Duration::from_millis(ms), false);
        at(&a, ms, moves)
    }).collect()
}
fn run(a: &mut Arrival, begin: Instant, goal: &Goal, from: u64, to: u64) {
    for ms in (from..to).step_by(MS as usize) {
        a.go(goal, begin + Duration::from_millis(ms), false);
    }
}

#[test]
fn the_picture_goes_out_of_focus_once_and_comes_back_with_what_comes_and_never_goes_back() {
    // two seconds of a line that stops and goes, told in steps of two hundredths
    let way = way(2400, |ms| ((ms.saturating_sub(500) as f32 / 1800.0 * 50.0).floor() / 50.0).clamp(0.0, 1.0));
    let turned = (0..way.len()).max_by(|a, b| way[*a].blur.total_cmp(&way[*b].blur)).unwrap();
    assert!(way.iter().find(|w| w.ms >= 450).unwrap().blur > 15.0 && way[turned].ms < 500, "all the way, and at once: {:?}", way[turned]);
    assert!(way[..turned].windows(2).all(|w| w[1].blur >= w[0].blur), "it only gets softer");
    assert!(way[3].blur < 0.6 && way[12].blur > 1.0, "softly from the first frame on: {} {}", way[3].blur, way[12].blur);
    let end = way.iter().position(|w| w.says == "Open").unwrap();
    for w in way[turned..].windows(2) {
        assert!(w[1].blur <= w[0].blur + 0.002, "never back: {:?} -> {:?}", w[0], w[1]);
    }
    // no step in it: how far it goes from one frame to the next changes only a little from that frame to the one after
    let far: Vec<f32> = way.windows(2).map(|w| w[1].blur - w[0].blur).collect();
    for (n, w) in far.windows(2).enumerate() {
        assert!((w[1] - w[0]).abs() < 0.12, "{} then {} at {} ms", w[0], w[1], way[n].ms);
    }
    assert!(way[end].blur < 0.13 && way[end - 1].blur > way[end].blur && way[end].lands && way.iter().filter(|w| w.lands).count() == 1, "it says Open when the picture is clear to the eye, once: {:?}", way[end]);
    assert!(way[..end].iter().all(|w| w.says == "Downloading"));
    // and then it is the picture itself, and rests: within a second after the last of it came
    assert!(way.iter().rev().take(200).all(|w| w.blur == 0.0 && !w.moves) && !way.iter().find(|w| w.ms >= 3400).unwrap().moves);
}

/// "Clear how far it is": every part of the way changes as much of what one sees. The eye counts how often a blur is halved.
#[test]
fn each_quarter_of_the_way_takes_half_of_the_blur_away() {
    let come = |share: f32| blur(COMES * share);
    for q in [0.0, 0.25, 0.5, 0.75] {
        let left = come(q + 0.25) / come(q);
        assert!((0.38..0.6).contains(&left), "from {q}: {left}");
    }
    assert_eq!((blur(0.0), blur(1.0)), (BLUR, 0.0));
    // when all of it has come one still sees that something is missing, also after it went on by itself for as long as it can
    assert!((0.8..1.2).contains(&come(1.0)) && blur(MOST) > 0.45 && blur(THERE) < 0.13, "{} {} {}", come(1.0), blur(MOST), blur(THERE));
}

/// (The owner, 25 December: "the animation while it loads is not looking super smooth yet". Filmed on the phone, what filled the key then
/// stood for a second at a time while nothing new was known.)
#[test]
fn while_nothing_new_is_known_the_picture_goes_on_and_the_figure_does_not() {
    // nothing for two seconds, then a third of it at once, nothing for three, all but the last part, and that takes four
    let share = |ms: u64| match ms { 0..2000 => 0.0, 2000..5000 => 0.33, 5000..8000 => 0.9, _ => 1.0 };
    let way = way(12_000, share);
    let begins = (0..125).max_by(|a, b| way[*a].blur.total_cmp(&way[*b].blur)).unwrap();
    let end = way.iter().position(|w| w.ms >= 12_000).unwrap();
    for w in way[begins..end].windows(26).filter(|w| w[25].blur > blur(MOST) + 0.01) {
        assert!(w[0].blur - w[25].blur > 0.0015, "it stood from {} to {} ms at {}", w[0].ms, w[25].ms, w[0].blur);
    }
    let at = |ms: u64| way.iter().find(|w| w.ms >= ms).unwrap();
    assert!(at(1900).blur > blur(BEFORE) && at(4900).blur > blur(toward(COMES * 0.33)) && at(11_900).blur >= blur(MOST), "never as far as what would be too far");
    assert!(at(3000).blur <= blur(COMES * 0.33) + 0.1 && at(6000).blur <= blur(COMES * 0.9) + 0.05, "and what has come is there");
    let back = way[begins..end].windows(2).map(|w| w[1].blur - w[0].blur).fold(0.0, f32::max);
    assert!(back < 0.002, "never back: {back}");
    // the figure says what is there: it goes there quickly, one after the other, and not one further
    for w in &way[..end] {
        assert!(w.figure.unwrap() <= (share(w.ms) * 100.0).round() as u32, "{w:?}");
    }
    assert!(way[..end].windows(2).all(|w| (0..=5).contains(&(w[1].figure.unwrap() as i32 - w[0].figure.unwrap() as i32))));
    assert_eq!([1900, 3000, 4900, 6200, 11_900].map(|ms| at(ms).figure), [Some(0), Some(33), Some(33), Some(90), Some(100)]);
}

#[test]
fn what_comes_at_once_is_one_movement() {
    let way = way(80, |_| 1.0);
    let most = way.iter().map(|w| w.blur).fold(0.0, f32::max);
    assert!(most > 2.0, "it still goes far enough out of focus to be seen: {most}");
    let turns = way.windows(3).filter(|w| (w[1].blur - w[0].blur) * (w[2].blur - w[1].blur) < 0.0).count();
    assert_eq!((turns, way.last().unwrap().says.as_str(), way.last().unwrap().blur), (1, "Open", 0.0), "out and back");
}

#[test]
fn what_goes_into_its_place_has_no_figure_and_the_picture_goes_on() {
    let begin = crate::frame::time();
    let mut a = Arrival::new(&Goal::Key(Says::word("Install")));
    run(&mut a, begin, &Goal::Comes(Says::word("Downloading"), 1.0), 0, 1600);
    assert_eq!((a.figure(), a.word.counts()), (100, true));
    let was = a.focus().blur;
    run(&mut a, begin, &Goal::Lands(Says::word("Installing")), 1600, 4000);
    assert!(!a.word.counts() && a.says().word == "Installing" && a.focus().blur < was - 0.02 && a.focus().blur > blur(MOST), "{was} {}", a.focus().blur);
    run(&mut a, begin, &Goal::Key(Says::word("Open")), 4000, 5400);
    assert_eq!((a.says().word.as_str(), a.focus().blur, a.moving()), ("Open", 0.0, false));
}

#[test]
fn what_went_wrong_brings_the_picture_back_and_stands_on_the_grey_key() {
    let begin = crate::frame::time();
    let mut a = Arrival::new(&Goal::Key(Says::word("Install")));
    run(&mut a, begin, &Goal::Comes(Says::word("Downloading"), 0.4), 0, 2000);
    assert!((2.0..blur(COMES * 0.4) + 0.01).contains(&a.focus().blur) && a.ground() == Look::DARK.rest, "{}", a.focus().blur);
    run(&mut a, begin, &Goal::Off(Says::word("No connection")), 2000, 2008);
    assert_eq!((a.says().word.as_str(), a.arrived()), ("No connection", false), "it says so at once");
    run(&mut a, begin, &Goal::Off(Says::word("No connection")), 2008, 2900);
    assert_eq!((a.focus().blur, a.ground(), a.moving()), (0.0, Look::OFF.rest, false));
    run(&mut a, begin, &Goal::Key(Says::word("Install")), 2900, 2908);
    assert_eq!((a.says().word.as_str(), a.arrived()), ("Install", false), "nothing came: nothing is felt");
    run(&mut a, begin, &Goal::Key(Says::word("Install")), 2908, 3900);
    assert_eq!((a.focus().blur, a.ground(), a.says().word.as_str(), a.moving()), (0.0, Look::DARK.rest, "Install", false));
    // and touched again while it is still on its way back it turns round where it is, without a jump
    run(&mut a, begin, &Goal::Comes(Says::word("Downloading"), 0.4), 3900, 5000);
    run(&mut a, begin, &Goal::Off(Says::word("No connection")), 5000, 5120);
    let mut last = a.focus().blur;
    for ms in (5120..6500).step_by(MS as usize) {
        a.go(&Goal::Comes(Says::word("Downloading"), 0.4), begin + Duration::from_millis(ms), false);
        assert!((a.focus().blur - last).abs() < 0.7, "{ms}: {last} -> {}", a.focus().blur);
        last = a.focus().blur;
    }
    assert!(a.word.counts() && a.figure() == 40 && a.ground() == Look::DARK.rest);
}

/// The Mac could not build it: the key is again what it was, and nothing says or feels as if anything had come.
#[test]
fn what_did_not_come_is_no_arrival() {
    let begin = crate::frame::time();
    let mut a = Arrival::new(&Goal::Key(Says::word("Install")));
    run(&mut a, begin, &Goal::Comes(Says::word("Installing"), 0.4), 0, 2000);
    let mut most = 0;
    for ms in (2000..3200).step_by(MS as usize) {
        a.go(&Goal::Back(Says::word("Install")), begin + Duration::from_millis(ms), false);
        assert!(!a.arrived() && a.says().word == "Install", "at once");
        most = most.max(a.figure());
    }
    assert_eq!((most, a.focus().blur, a.ground(), a.moving()), (40, 0.0, Look::DARK.rest, false));
}

#[test]
fn with_no_movement_it_stands_where_it_is() {
    let now = crate::frame::time();
    let mut a = Arrival::new(&Goal::Key(Says::word("Install")));
    assert!(!a.go(&Goal::Comes(Says::word("Downloading"), 0.5), now, true));
    assert_eq!((a.focus().blur, a.says().word.as_str(), a.figure(), a.changed()), (blur(COMES * 0.5), "Downloading", 50, true));
    assert!(!a.go(&Goal::Comes(Says::word("Downloading"), 0.5), now + Duration::from_millis(900), true) && !a.changed() && !a.focus().moves);
    assert!(!a.go(&Goal::Key(Says::word("Open")), now + Duration::from_millis(1000), true));
    assert_eq!((a.focus(), a.says().word.as_str(), a.arrived()), (Focus { blur: 0.0, moves: true }, "Open", false));
    a.go(&Goal::Off(Says::word("Deleting")), now + Duration::from_millis(1100), true);
    assert_eq!((a.ground(), a.moving()), (Look::OFF.rest, false));
}

/// Its page was away and comes back, or is opened while it is on its way: it stands there as things are, and goes on from there.
#[test]
fn a_page_that_comes_back_shows_what_is_so() {
    let begin = crate::frame::time();
    let comes = |share: f32| Goal::Comes(Says::word("Downloading"), share);
    let mut a = Arrival::new(&Goal::Key(Says::word("Install")));
    run(&mut a, begin, &comes(0.2), 0, 6000);
    let was = a.focus().blur;
    assert!(was < blur(COMES * 0.2) - 1.0, "it went on by itself");
    a.again(&comes(0.21));
    assert!((was - 0.15..=was).contains(&a.focus().blur) && a.figure() == 21, "never back: {was} {}", a.focus().blur);
    a.again(&comes(0.9));
    assert_eq!((a.focus().blur, a.figure()), (blur(COMES * 0.9), 90), "more has come");
    // half a second later, when it has flown to its place, it goes on from there: nothing of it jumps, and no light is in its word yet
    let stood = a.focus().blur;
    a.go(&comes(0.92), a.frame + Duration::from_millis(500), false);
    assert!((a.focus().blur - stood).abs() < 0.01 && a.light() <= 0.05, "{stood} {}", a.focus().blur);
    // the same for one that a finger held at the edge in the middle of a movement
    let mut held = Arrival::new(&Goal::Key(Says::word("Install")));
    run(&mut held, begin, &comes(0.0), 0, 160);
    let stood = held.focus().blur;
    held.go(&comes(0.0), held.frame + Duration::from_secs(3), false);
    assert!((2.0..9.0).contains(&stood) && (held.focus().blur - stood).abs() < 4.0, "one frame further, not three seconds: {stood} {}", held.focus().blur);
    // left as soon as it was touched, and opened again: it is out of focus, and comes back as it would have
    held.again(&comes(0.1));
    assert!(held.focus().blur > 12.0);
    run(&mut held, begin, &comes(0.5), 5000, 7000);
    assert!((3.0..blur(COMES * 0.5) + 0.01).contains(&held.focus().blur), "{}", held.focus().blur);
    for (goal, blur_, says) in [(Goal::Key(Says::word("Open")), 0.0, "Open"), (Goal::Off(Says::word("No connection")), 0.0, "No connection")] {
        let mut b = a.clone();
        b.again(&goal);
        assert_eq!((b.focus().blur, b.says().word.as_str(), b.arrived(), b.was.is_none()), (blur_, says, false, true));
    }
    let new = Arrival::new(&comes(0.5));
    assert_eq!((new.focus().blur, new.figure()), (blur(COMES * 0.5), 50));
}

const KEY: [f32; 3] = [88.0, 400.0, 264.0];
fn page(draw: &dyn Fn(&mut Canvas)) -> Canvas {
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), 0xFFFF_FFFF);
    draw(&mut cv);
    cv
}
/// Where the two differ: the box round all of it, in points.
fn differ(a: &Canvas, b: &Canvas) -> Option<[f32; 4]> {
    let mut r = Rect::new(i32::MAX, i32::MAX, 0, 0);
    for (n, _) in a.px.iter().zip(b.px.iter()).enumerate().filter(|(_, (a, b))| a != b) {
        let (x, y) = ((n % crate::W) as i32, (n / crate::W) as i32);
        r = Rect::new(r.x0.min(x), r.y0.min(y), r.x1.max(x + 1), r.y1.max(y + 1));
    }
    (r.x1 > 0).then(|| [r.x0, r.y0, r.x1, r.y1].map(|v| v as f32 / SCALE))
}

/// At rest it is dot for dot the key it says it is. While something comes it is that black key still: only its word is quiet, and at its
/// right end stands the figure; nothing fills it.
#[test]
fn the_key_stays_as_it_is_and_nothing_fills_it() {
    let _look = crate::faceplate::look::hold_worn();
    let f = Typography::load();
    let rest = Pressed::default();
    let of = |goal: Goal| page(&|cv| Arrival::new(&goal).draw(cv, &f, KEY, rest, 0.0));
    let key = |says: Says, look: Look| page(&|cv| p::key(cv, &f, KEY, st::FOOT_CORNER, &says, look, rest, 0.0));
    let install = || Says::icon("Install", "get");
    assert!(differ(&of(Goal::Key(install())), &key(install(), Look::DARK)).is_none());
    assert!(differ(&of(Goal::Quiet(install())), &key(install(), Look::LIGHT)).is_none());
    assert!(differ(&of(Goal::Off(install())), &key(install(), Look::OFF)).is_none());
    let bare = page(&|cv| p::key_ground(cv, KEY, st::FOOT_CORNER, Look::DARK, rest));
    let word = differ(&of(Goal::Lands(Says::word("Downloading"))), &bare).unwrap();
    assert!(((word[0] + word[2]) / 2.0 - (KEY[0] + KEY[2] / 2.0)).abs() <= 1.0, "in its middle: {word:?}");
    for share in [0.0, 0.07, 0.37, 1.0] {
        let cv = of(Goal::Comes(Says::word("Downloading"), share));
        let all = differ(&cv, &bare).unwrap();
        assert!((all[2] - (KEY[0] + KEY[2] - FIGURE_IN)).abs() <= 1.5 && all[0] == word[0], "{share}: its figure ends 20 in: {all:?}");
        let figure = differ(&cv, &of(Goal::Lands(Says::word("Downloading")))).unwrap();
        assert!(figure[0] > word[2] + 12.0 && figure[1] >= word[1] - 0.5 && figure[3] <= word[3] + 0.5, "beside the word, on its line: {figure:?} {word:?}");
    }
    // what counts does not shake: from 37 to 38 only the last figure is another one
    let (a, b) = (of(Goal::Comes(Says::word("Downloading"), 0.37)), of(Goal::Comes(Says::word("Downloading"), 0.38)));
    let one = differ(&a, &b).unwrap();
    assert!(one[2] - one[0] <= 9.5, "{one:?}");
    // on the Time Machine's black page the key is white, and its word black
    let night = page(&|cv| Arrival::new(&Goal::Lands(Says::word("Going back"))).night().draw(cv, &f, KEY, rest, 0.0));
    assert_eq!((night.get(230, 806) & 0xFF, night.get(230, 860) & 0xFF), (0xFF, 0xFF));
    assert!((0..crate::W as i32).any(|x| night.get(x, 866) & 0xFF == 0x70), "quiet: black at 56 %");
}

/// Frame by frame: whatever it says has not changed looks as it did, so a page may leave it alone; and in no frame does the ground
/// under the words change while something comes.
/// (The owner, 27 December: "before settling, icons and text shift position by a few pixels".) Open, Update, Updating with its figure, Open: each word gets clear where it stays. From the first picture in which it can be
/// read its middle is where it is at rest, and the last one of the way is the one at rest.
#[test]
fn a_word_gets_clear_where_it_stays() {
    let f = Typography::load();
    let says = [Goal::Key(Says::word("Open")), Goal::Key(Says::icon("Update", "get")), Goal::Comes(Says::word("Updating"), 0.43), Goal::Key(Says::word("Open"))];
    for w in [344.0, 268.0] {
        let at = [180.0 - w / 2.0, 100.0, w];
        let shot = |a: &Arrival| page(&|cv| a.draw(cv, &f, at, Pressed::default(), 0.0));
        // (where the words are, without the figure at the end)
        let words = crate::faceplate::studio::rect(at[0] + 40.0, 112.0, w - 110.0, 40.0);
        let middle = |cv: &Canvas| {
            let (mut all, mut x, mut y) = (0.0, 0.0, 0.0);
            for (px, py) in (words.y0..words.y1).flat_map(|y| (words.x0..words.x1).map(move |x| (x, y))) {
                let l = f64::from(cv.get(px, py) & 255);
                (all, x, y) = (all + l, x + l * f64::from(px), y + l * f64::from(py));
            }
            [x / all, y / all]
        };
        let (mut a, mut now) = (Arrival::new(&says[0]), crate::frame::time());
        for (from, goal) in says.iter().zip(&says[1..]) {
            let mut way = Vec::new();
            for n in 0..120 {
                now += Duration::from_micros(16_667);
                a.go(goal, now, false);
                let comes = a.says() == goal.says() && a.was.as_ref().is_some_and(|(_, since)| a.since(*since) > LEAVES + 0.07);
                if comes {
                    way.push(shot(&a));
                }
                if n > 6 && a.was.is_none() && a.says() == goal.says() {
                    break;
                }
            }
            let rest = shot(&a);
            assert!(way.len() > 8, "from {:?} it came in {} pictures", from.says().word, way.len());
            for (n, cv) in way.iter().enumerate() {
                let (now, then) = (middle(cv), middle(&rest));
                assert!((0..2).all(|k| (now[k] - then[k]).abs() < 0.2), "{:?}, picture {n}: {now:?} for {then:?}", goal.says().word);
            }
        }
        // at rest nothing of the way is left
        while a.go(&says[3], now, false) {
            now += Duration::from_micros(16_667);
        }
        assert_eq!(differ(&shot(&a), &shot(&Arrival::new(&says[3]))), None);
    }
}

#[test]
fn it_says_what_is_another_than_a_frame_ago() {
    let _look = crate::faceplate::look::hold_worn();
    let f = Typography::load();
    let begin = crate::frame::time();
    let mut a = Arrival::new(&Goal::Key(Says::icon("Install", "get")));
    let mut last = page(&|cv| a.draw(cv, &f, KEY, Pressed::default(), 0.0));
    let (mut stood, mut same, mut seen) = (0, 0, pics::step(0.0));
    for n in 0..500u64 {
        let ms = n * 16;
        let goal = match ms { 0..3000 => Goal::Comes(Says::word("Downloading"), (ms / 600) as f32 * 0.2), 3000..5000 => Goal::Lands(Says::word("Installing")), 5000..6000 => Goal::Key(Says::word("Open")), _ => Goal::Off(Says::word("Deleting")) };
        a.go(&goal, begin + Duration::from_millis(ms), false);
        let now = page(&|cv| a.draw(cv, &f, KEY, Pressed::default(), 0.0));
        assert!(a.changed() || differ(&now, &last).is_none(), "{ms}: {:?}", differ(&now, &last));
        assert!(a.focus().moves == (pics::step(a.focus().blur) != seen), "{ms}");
        assert!(ms > 6000 || [now.get(240, 806), now.get(684, 862)].iter().all(|p| p & 0xFF_FFFF == 0), "{ms}: it stays black");
        (stood, same) = (stood + usize::from(!a.changed()), same + usize::from(!a.focus().moves));
        (last, seen) = (now, pics::step(a.focus().blur));
    }
    assert!(stood > 120 && same > 200, "it leaves the page alone where it can: {stood} {same} of 500");
}

/// One word goes out of focus where it stands, the next comes into focus there, the figure with the first that has one; and from
/// "Downloading" to another word that counts the figure stands still.
#[test]
fn words_turn_into_each_other_and_the_figure_comes_and_goes_with_them() {
    let _look = crate::faceplate::look::hold_worn();
    let f = Typography::load();
    let begin = crate::frame::time();
    let mut a = Arrival::new(&Goal::Key(Says::word("Install")));
    let right = |a: &Arrival| {
        let cv = page(&|cv| a.draw(cv, &f, KEY, Pressed::default(), 0.0));
        (600..664).flat_map(|x| (830..880).map(move |y| (x, y))).map(|(x, y)| cv.get(x, y) & 0xFF).max().unwrap()
    };
    let comes = |w: &str| Goal::Comes(Says::word(w), 0.37);
    let mut there = Vec::new();
    for ms in (0..800).step_by(16) {
        a.go(&comes("Downloading"), begin + Duration::from_millis(ms), false);
        there.push(right(&a));
    }
    assert!(there[..7].iter().all(|v| *v == 0) && there[12] > 20 && there[12] < 0x8F && there[30..].iter().all(|v| *v == 0x8F), "{there:?}");
    for ms in (800..1300).step_by(16) {
        a.go(&comes("Installing"), begin + Duration::from_millis(ms), false);
        assert_eq!(right(&a), 0x8F, "{ms}: it stands");
    }
    let mut goes = Vec::new();
    for ms in (1300..1600).step_by(16) {
        a.go(&Goal::Lands(Says::word("Installing it")), begin + Duration::from_millis(ms), false);
        goes.push(right(&a));
    }
    assert!(goes[4] < 0x8F && goes[4] > 0 && goes[9..].iter().all(|v| *v == 0), "{goes:?}");
}
