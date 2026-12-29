use super::*;
use crate::app::{Ask, Scr};
use crate::data::{self, Index, Installed};
use crate::ships;
use crate::turns::{Touched, Turns};
use violet::{faceplate::look, Color, Fonts};

const NOW: i64 = 1_798_380_120;
/// What was put on, the oldest first, and how many minutes ago; "": taken off again.
const PAST: [(&str, i64); 6] = [("icons/loop", 60 * 41), ("own.control/slim", 60 * 29), ("icons/crayon", 60 * 23), ("icons/pebble", 60 * 22 + 20), ("own.violet/thumb", 60 * 3), ("icons/thread", 44)];

/// The store on a phone that has been seven things, gone through as the loop does: every frame is drawn as that draws it.
struct Phone {
    app: App,
    turns: Turns,
    f: Typography,
    fonts: Fonts,
    glass: Canvas,
    now: Instant,
    t: u64,
    /// Each frame's own time (ms), and as pictures (TIME_FILM=DIR).
    took: Vec<f64>,
    shots: Option<(String, usize)>,
}
impl Phone {
    fn new() -> Phone {
        look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", "rough")]));
        data::all_24();
        let (f, fonts) = (Typography::load(), Fonts::load());
        let mut app = App::new(Index { github: true, ..Index::default() }, Installed::default());
        app.bring(ships::items());
        (app.now, app.loading) = (NOW, false);
        app.time.learn(&Installed::default(), NOW - 60 * 60 * 66, NOW - 60 * 60 * 66);
        for (repo, ago) in PAST {
            ships::form(repo).unwrap().put_on();
            app.worn(&f, NOW - 60 * ago);
        }
        app.time.start(0);
        let pictures: Vec<String> = app.time.moments().iter().flat_map(|m| [app.picture_of(m), app.home_of(m)]).chain(app.wanted(&(0..app.index.items.len() as u16).collect::<Vec<_>>())).chain(app.index.items.iter().map(|i| i.picture.clone()).collect::<Vec<_>>()).collect();
        for name in pictures {
            let pic = ships::picture(&name).unwrap();
            app.pics.insert(name, pic);
        }
        app.since = Instant::now() - Duration::from_secs(5);
        app.deepen(true);
        // (CLOCK=1 says for the first of them what each part of what is made ahead takes, the first time ever)
        static FIRST: std::sync::Once = std::sync::Once::new();
        let mut ahead = Vec::new();
        let mut clock = |does: &mut dyn FnMut() -> bool| {
            let t = Instant::now();
            let more = does();
            ahead.push(format!("{:.1}", t.elapsed().as_secs_f64() * 1000.0));
            more
        };
        while clock(&mut || app.time.write(&f, &app)) {}
        app.fit(&f);
        let now = violet::frame::time();
        violet::frame::stands_at(Some(now));
        let mut turns = Turns::begin();
        turns.pages.have();
        for _ in 0..Time::PARTS {
            clock(&mut || {
                app.rehearse(&mut turns.pages.top, &f);
                true
            });
        }
        FIRST.call_once(|| {
            if std::env::var_os("CLOCK").is_some() {
                println!("made ahead, ms: {}", ahead.join(" "));
            }
        });
        let mut p = Phone { app, turns, f, fonts, glass: Canvas::new(violet::W, violet::H), now, t: 1_000_000, took: Vec::new(), shots: None };
        p.app.flow(now);
        p.glass = p.whole();
        p
    }
    fn whole(&self) -> Canvas {
        let mut cv = Canvas::new(violet::W, violet::H);
        self.app.draw(&mut cv, &self.f, &self.fonts);
        cv
    }
    /// What the loop does with what a touch asks for, as far as it is Time Machine's.
    fn does(&mut self, ask: Option<Ask>) {
        match ask {
            Some(Ask::Open(Scr::Time)) => {
                self.turns.enters(&self.glass);
                self.app.open(&self.f, Scr::Time);
                self.app.time.enters(false);
            }
            Some(Ask::Close) => {
                self.turns.under(&mut self.app, &self.f, &self.fonts);
                self.app.time.leaves(false);
                self.app.stack.pop();
                self.app.stands(self.app.scr());
                self.app.fit(&self.f);
            }
            Some(Ask::WearAgain(forms)) => self.app.time.becomes_the_glass(forms, false),
            Some(Ask::Wear(form, off)) => self.app.wear(&self.f, &[form], off, false),
            None => {}
            other => panic!("{other:?}"),
        }
    }
    fn touch(&mut self, kind: u16, x: f32, y: f32) {
        let touched = Touched { kind, x, y, t_us: self.t };
        if !self.turns.touched(&mut self.app, &self.f, &self.fonts, &self.glass, touched, self.now) {
            let ask = self.app.touch(&self.f, kind, x, y, self.t);
            self.does(ask);
        }
    }
    fn frame(&mut self) {
        self.now += Duration::from_micros(16_667);
        self.t += 16_667;
        violet::frame::stands_at(Some(self.now));
        let begin = Instant::now();
        if !self.turns.pages.on_its_way() {
            self.app.flow(self.now);
        }
        if crate::goes_through_time(&self.app) {
            self.app.time.advance(self.now);
            if self.app.time.left() {
                self.app.time.start(0);
            }
        }
        if self.app.scr() == Scr::Time {
            crate::is_now(&mut self.app, &self.f);
        }
        if self.turns.pages.on_its_way() {
            self.turns.frame(&self.app, &self.f, &self.fonts, &mut self.glass, self.now);
        } else if self.app.time.through() {
            self.app.draw_through(&mut self.glass, &self.f, &self.turns.pages.under);
        } else {
            self.glass.set_clip(self.app.time.part().filter(|_| self.app.scr() == Scr::Time && self.app.rooms(&self.f).is_some_and(|r| r.is_empty())).unwrap_or(self.glass.bounds()));
            self.app.draw(&mut self.glass, &self.f, &self.fonts);
            self.glass.reset_clip();
        }
        self.took.push(begin.elapsed().as_secs_f64() * 1000.0);
        if let Some((dir, n)) = &mut self.shots {
            let mut out = format!("P6 {} {} 255\n", violet::W, violet::H).into_bytes();
            out.extend(self.glass.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
            std::fs::write(format!("{dir}-{n:03}.ppm"), out).unwrap();
            *n += 1;
        }
    }
    fn go(&mut self, frames: usize) {
        (0..frames).for_each(|_| self.frame());
    }
    fn rests(&mut self) {
        for _ in 0..240 {
            self.frame();
            if !crate::goes_through_time(&self.app) && !self.turns.pages.on_its_way() {
                return;
            }
        }
        panic!("it does not come to rest");
    }
    /// A finger goes from one place to another in so many frames, and lifts there (or is `held`).
    fn draws(&mut self, from: (f32, f32), to: (f32, f32), frames: usize, held: bool) {
        self.touch(TOUCH_DOWN, from.0, from.1);
        for n in 1..=frames {
            self.frame();
            let s = n as f32 / frames as f32;
            self.touch(TOUCH_MOVE, from.0 + (to.0 - from.0) * s, from.1 + (to.1 - from.1) * s);
        }
        if held {
            (0..8).for_each(|_| {
                self.frame();
                self.touch(TOUCH_MOVE, to.0, to.1);
            });
        } else {
            self.touch(TOUCH_UP, to.0, to.1);
        }
    }
    fn tap(&mut self, x: f32, y: f32) {
        self.touch(TOUCH_DOWN, x, y);
        self.go(4);
        self.touch(TOUCH_UP, x, y);
    }
    fn enter(&mut self) {
        self.tap(180.0, 756.0);
        assert_eq!(self.app.scr(), Scr::Time);
        self.rests();
        while self.turns.ahead(&mut self.app, &self.f, &self.fonts) {}
    }
    fn at(&self) -> f32 {
        self.app.time.view.at.value
    }
    /// The key at the foot is touched, the question is read, and it is answered with yes.
    fn says_go_back(&mut self) {
        self.tap(180.0, 756.0);
        assert!(self.app.time.asking());
        self.app.time.view.phones.finish();
        self.go(44);
        // (whoever taps twice has not said yes: that goes by the real clock)
        std::thread::sleep(Duration::from_millis(420));
        assert_eq!(self.app.touch(&self.f, TOUCH_DOWN, 264.0, 750.0, 0), None);
        self.go(4);
        let ask = self.app.touch(&self.f, TOUCH_UP, 264.0, 750.0, 0);
        assert!(matches!(ask, Some(Ask::WearAgain(_))));
        self.does(ask);
    }
}
/// How far two pictures of the glass are from each other, of 255 a pixel. (What lies in its round corners nobody sees.)
fn apart(a: &Canvas, b: &Canvas) -> f32 {
    let far = |p: &Color, q: &Color| (0..3).map(|n| (p >> (8 * n) & 255).abs_diff(q >> (8 * n) & 255)).sum::<u32>();
    let corner = |i: usize| (i % a.w < 80 || i % a.w >= a.w - 80) && (i / a.w < 80 || i / a.w >= a.h - 80);
    a.px.iter().zip(&b.px[..]).enumerate().filter(|(i, _)| !corner(*i)).map(|(_, (p, q))| far(p, q) as f32).sum::<f32>() / a.px.len() as f32 / 3.0
}
fn copy(c: &Canvas) -> Canvas {
    let mut to = Canvas::new(violet::W, violet::H);
    to.copy_rows(c, 0, violet::H as i32);
    to
}

const SLOP: f32 = gesture::SLOP;

/// As far as the finger goes the phone in front goes, and so does the line in the middle of the wheel; from where it was clear that it is meant, so nothing jumps as it begins.
#[test]
fn a_finger_has_it_one_to_one_and_lets_go_on_a_state() {
    for (y, way) in [(300.0, PULL), (MID, -STOP)] {
        let mut t = super::super::tests::some();
        let slop = SLOP * way.signum();
        assert!(t.touch(TOUCH_DOWN, 180.0, y, 1_000));
        t.touch(TOUCH_MOVE, 180.0, y + slop * 0.9, 100_000);
        assert_eq!(t.view.at.value, 0.0, "it may still be a tap");
        t.touch(TOUCH_MOVE, 180.0, y + slop * 1.01, 200_000);
        assert!(t.view.at.value.abs() < 0.003, "{}", t.view.at.value);
        t.touch(TOUCH_MOVE, 180.0, y + slop + way / 2.0, 300_000);
        assert!((t.view.at.value - 0.5).abs() < 1e-3, "one to one: {}", t.view.at.value);
        let (phone, line) = (t.stand(-t.view.at.value).top - TOP, lies(-t.view.at.value).0);
        assert!(way < 0.0 || (phone - way / 2.0).abs() < 0.1, "the phone in front: {phone}");
        assert!(way > 0.0 || (line - way / 2.0).abs() < 0.3, "the line: {line}");
        t.touch(TOUCH_MOVE, 180.0, y + slop + way * 0.8, 600_000);
        t.touch(TOUCH_UP, 180.0, y + slop + way * 0.8, 900_000);
        assert_eq!(t.view.at.target, 1.0, "the nearest state");
        // past the oldest it gives less and less, never more than a line of the wheel, and comes back; so it does before the newest
        for (n, sign) in [(3, 1.0), (0, -1.0)] {
            t.start(n);
            t.touch(TOUCH_DOWN, 180.0, y, 1_000);
            let mut was = 0.0;
            for far in [30.0, 60.0, 120.0, 240.0] {
                t.touch(TOUCH_MOVE, 180.0, y + sign * way.signum() * (SLOP + far), 300_000);
                let past = sign * t.place().1;
                assert!(past > was && past < far * 0.55 && past < GIVES, "{far}: {past}");
                was = past;
            }
            // (caught there and let go of again it does not jump)
            assert!((t.raw(y == MID) - (n as f32 + sign * 240.0 / way.abs())).abs() < 0.01);
            t.touch(TOUCH_UP, 180.0, y, 900_000);
            assert_eq!(t.view.at.target, n as f32);
        }
    }
}

/// Thrown it runs on over several states, each is felt once as it goes by, it gets slower all the way and never goes past the one it comes to rest on.
#[test]
fn thrown_it_runs_on_is_felt_at_each_state_and_rests_on_one() {
    let _look = look::hold_worn();
    let mut p = Phone::new();
    p.enter();
    fp::feel::record(true);
    p.draws((180.0, MID + 20.0), (182.0, MID - 34.0), 6, false);
    let to = p.app.time.view.at.target;
    assert!(to >= 3.0, "a throw goes on over more than one: {to}");
    let (mut was, mut state, mut speed) = (p.at(), p.app.time.chosen(), f32::MAX);
    while crate::goes_through_time(&p.app) && p.app.time.view.at.moving() {
        p.frame();
        assert!(p.at() >= was - 1e-3 && p.at() <= to + 1e-3 && p.at() - was < speed + 0.02, "{was} {}", p.at());
        (speed, was) = (p.at() - was, p.at());
        if std::mem::replace(&mut state, p.app.time.chosen()) != p.app.time.chosen() {
            // (how close two of them may be felt goes by the real clock)
            std::thread::sleep(Duration::from_millis(60));
        }
    }
    assert_eq!((p.at(), p.app.time.chosen() as f32), (to, to));
    let felt = fp::feel::take().into_iter().filter(|k| *k == "tick").count();
    assert!(felt >= to as usize - 1 && felt <= to as usize, "{felt} ticks for {to} states");
    fp::feel::record(false);
    look::wear(look::Settings::default());
}

/// One soft spring and no swing over the end by more than three points, however and wherever it is let go of; and a flick goes on by one at least.
#[test]
fn it_never_swings_past_its_place() {
    let mut most = 0.0f32;
    for at in (0..100).map(|n| n as f32 / 100.0) {
        for speed in (-160..=160).map(|n| n as f32 * 0.25) {
            let to = rests_on(at, speed, 0.77);
            assert!((-0.77..=0.77).contains(&speed) || (to - at) * speed > 0.0, "{at} {speed}: {to}");
            let way = to - at;
            let mut m = Motion::at(at);
            (m.target, m.velocity) = (to, speed);
            let runs = ride(way.abs(), speed * way.signum());
            for _ in 0..240 {
                m.step(1.0 / 120.0, &runs, 0.0);
                most = most.max((m.value - to) * way.signum() * PULL);
            }
            assert!((m.value - to).abs() < 0.001 && (0.12..=1.0).contains(&runs.response), "{at} {speed}: {} of {to}", m.value);
        }
    }
    assert!(most < 3.0, "{most} points");
}

#[test]
fn a_tap_goes_to_the_line_under_it_or_to_the_phone_behind() {
    let mut t = super::super::tests::some();
    let tap = |t: &mut Time, y: f32| {
        t.touch(TOUCH_DOWN, 180.0, y, 1_000);
        t.touch(TOUCH_MOVE, 183.0, y + 3.0, 20_000);
        t.touch(TOUCH_UP, 183.0, y + 3.0, 40_000);
        t.view.at.target
    };
    assert_eq!(tap(&mut t, MID + STOP), 1.0, "the next line down");
    t.start(1);
    assert_eq!((tap(&mut t, MID - STOP), tap(&mut t, MID)), (0.0, 1.0), "one up; the middle is where it is");
    t.start(1);
    assert_eq!(tap(&mut t, 130.0), 2.0, "over the phone in front: the one behind it");
    t.start(1);
    assert_eq!(tap(&mut t, 300.0), 1.0, "the phone in front itself");
    t.start(3);
    assert_eq!((tap(&mut t, MID + STOP), tap(&mut t, 130.0)), (3.0, 3.0), "there is nothing older");
    assert!(!t.touch(TOUCH_DOWN, 180.0, 750.0, 1_000), "the key is the page's");
}

/// A finger that goes across is the way back, from anywhere on it, as on every other page: the page goes with it, one to one, as it stands, and may be put back.
#[test]
fn a_finger_that_goes_across_swipes_it_back() {
    let _look = look::hold_worn();
    let mut p = Phone::new();
    p.enter();
    let rest = copy(&p.glass);
    p.draws((150.0, 330.0), (230.0, 336.0), 12, true);
    p.frame();
    assert!(p.turns.pages.held() && p.at() == 0.0 && (p.turns.pages.at() / SCALE - fp::back::along(80.0)).abs() < 1.0, "{}", p.turns.pages.at());
    p.touch(TOUCH_UP, 230.0, 336.0);
    p.rests();
    assert!(p.app.scr() == Scr::Time && p.glass.px[..] == rest.px[..], "put back it is as it was");
    for (from, to) in [((120.0, 330.0), (330.0, 336.0)), ((6.0, 330.0), (250.0, 334.0)), ((100.0, MID), (330.0, MID + 3.0))] {
        p.draws(from, to, 12, false);
        assert_eq!(p.app.scr(), Scr::Main, "from {from:?}");
        p.rests();
        assert!(p.glass.px[..] == p.whole().px[..] && !p.app.time.through(), "it is the page");
        p.enter();
    }
    // up and down from there it turns, also at the glass's edge
    p.draws((8.0, MID), (12.0, MID - 60.0), 12, true);
    assert!(p.at() > 0.9 && !p.turns.pages.on_its_way(), "{}", p.at());
    look::wear(look::Settings::default());
}

/// No step on the way is much larger than those beside it, and it sets off and lands softly.
fn even(steps: &[f32], what: &str) {
    for (n, w) in steps.windows(3).enumerate() {
        // (one part in 256 of all the light is a step of its own, on a light page nearly 1)
        assert!(w[1] < 1.7 * w[0].max(w[2]) + 0.95, "{what}, step {n}: {w:?} of {steps:?}");
    }
    let most = steps.iter().fold(0.0f32, |a, b| a.max(*b));
    assert!(steps.last().unwrap() < &0.4 && steps[0] < most / 2.0, "{what}: {steps:?}");
}

/// The page one is on goes into the black, and Time Machine comes out of it; leaving it that is the same backwards. At both ends each is dot for dot what stands there, never is anything of both seen, and the page
/// can be touched before all of its light is back.
#[test]
fn one_comes_in_through_the_black_and_goes_back_the_same_way() {
    let _look = look::hold_worn();
    let mut p = Phone::new();
    let page = copy(&p.glass);
    p.touch(TOUCH_DOWN, 180.0, 756.0);
    p.go(6);
    let pressed = copy(&p.glass);
    p.touch(TOUCH_UP, 180.0, 756.0);
    let steps = |p: &mut Phone| {
        let (mut steps, mut was) = (Vec::new(), copy(&p.glass));
        for _ in 0..120 {
            p.frame();
            let [page, time] = p.app.time.seen_of();
            assert!((page == 0.0) != (time == 0.0) && page + time >= 0.119, "never both of them, and never nothing: {page} {time}");
            // (seen on the glass, not only counted: something in it is light)
            assert!(p.glass.px.iter().any(|c| c & 255 > 0x14), "a picture that is only black");
            steps.push(apart(&p.glass, &was));
            was = copy(&p.glass);
            if !p.app.time.through() && !crate::goes_through_time(&p.app) {
                break;
            }
        }
        steps
    };
    assert!(p.app.time.through() && apart(&p.glass, &pressed) == 0.0);
    even(&steps(&mut p), "in");
    assert!(p.glass.px[..] == p.whole().px[..] && p.app.scr() == Scr::Time);
    // back, from another state than the newest
    p.draws((180.0, MID), (180.0, MID - 2.0 * STOP - SLOP), 20, true);
    p.touch(TOUCH_UP, 180.0, MID - 2.0 * STOP - SLOP);
    p.rests();
    assert_eq!(p.app.time.chosen(), 2);
    while p.turns.ahead(&mut p.app, &p.f, &p.fonts) {}
    p.tap(34.0, 66.0);
    assert!(p.app.scr() == Scr::Main && p.app.time.early());
    even(&steps(&mut p), "out");
    assert!(p.glass.px[..] == page.px[..], "the page as it was");
    assert_eq!((p.app.time.chosen(), p.app.time.through()), (0, false));
    look::wear(look::Settings::default());
}

/// (The owner, 27 December: "before settling, icons and text shift position by a few pixels".) From one state to the next nothing jumps, however slowly a finger goes; the last picture before it rests is the one at
/// rest; and of what is turned only that is drawn again, and it is what the whole page would be.
#[test]
fn nothing_jumps_on_the_way_from_one_state_to_the_next_nor_as_it_comes_to_rest() {
    let _look = look::hold_worn();
    let mut p = Phone::new();
    p.enter();
    let mut at = |a: f32| {
        p.app.time.view.at.set(a);
        p.whole()
    };
    let shots: Vec<Canvas> = (0..=60).map(|n| at(1.0 + n as f32 / 30.0)).collect();
    let steps: Vec<f32> = shots.windows(2).map(|w| apart(&w[0], &w[1])).collect();
    for (n, w) in steps.windows(3).enumerate() {
        assert!(w[1] < 1.6 * w[0].max(w[2]) + 0.25, "at {}: {w:?}", 1.0 + (n + 1) as f32 / 30.0);
    }
    // it comes to rest: every picture is nearer to the last one than the one before it, and the one before the last is all but that
    for (from, to) in [(1.0f32, 2.0f32), (3.0, 2.0)] {
        p.app.time.view.at.set(from);
        p.glass = p.whole();
        p.app.time.go(to, 0.0, p.now);
        let mut all = Vec::new();
        while crate::goes_through_time(&p.app) {
            p.frame();
            all.push(copy(&p.glass));
        }
        let end = p.whole();
        let left: Vec<f32> = all.iter().map(|c| apart(c, &end)).collect();
        assert!(left.last() == Some(&0.0) && left[left.len() - 2] < 0.04, "{:?}", &left[left.len() - 4..]);
        assert!(left[left.len() / 2..].windows(2).all(|w| w[1] <= w[0] + 0.005), "{left:?}");
    }
    p.app.time.start(1);
    p.glass = p.whole();
    p.draws((180.0, 300.0), (183.0, 390.0), 24, true);
    assert!(p.at() > 0.2 && p.glass.px[..] == p.whole().px[..]);
    look::wear(look::Settings::default());
}

/// Where the light of a line of the wheel lies: its middle, across and down.
fn middle(cv: &Canvas, [x0, x1, y0, y1]: [i32; 4], ground: u32) -> Option<[f64; 2]> {
    let all = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| (x, y, f64::from((cv.get(x, y) & 255).saturating_sub(ground))));
    let (sum, x, y) = all.fold((0.0, 0.0, 0.0), |s, (x, y, v)| (s.0 + v, s.1 + v * f64::from(x), s.2 + v * f64::from(y)));
    (sum > 500.0).then(|| [x / sum, y / sum])
}

/// A word of the wheel is one picture that is carried: from one line to the next it goes on in every picture by as much as the finger, also by less than a pixel, and never a pixel at once.
#[test]
fn the_words_of_the_wheel_are_carried_whole() {
    let _look = look::hold_worn();
    let f = Typography::load();
    let line = Line::write(&f, ["At your thumb".into(), String::new()], "Yesterday 21:40".into());
    let mut was: Option<([f64; 2], [f64; 2])> = None;
    let mut own = None;
    for n in (0..=80).rev() {
        let d = n as f32 / 160.0;
        let (y, k, _) = lies(d);
        let mut cv = Canvas::new(violet::W, violet::H);
        cv.fill(cv.bounds(), 0xFF00_0000);
        line.lay(&mut cv, y, k, 1.0);
        let row = [40, 400, ((MID - 20.0) * SCALE) as i32, ((MID + 50.0) * SCALE) as i32];
        let at = middle(&cv, row, 0).unwrap();
        // (it gets larger about the middle of the glass)
        let mid = 360.0 + (*own.get_or_insert((at[0] - 360.0) / f64::from(k))) * f64::from(k);
        let is = [mid, f64::from(y * SCALE)];
        if let Some((w, had)) = was {
            for n in 0..2 {
                assert!(((w[n] - at[n]) - (had[n] - is[n])).abs() < 0.06, "at {d}: it goes by {:?} and not by {:?}", [w[0] - at[0], w[1] - at[1]], [had[0] - is[0], had[1] - is[1]]);
            }
        }
        was = Some((at, is));
    }
    // in the middle it is what is drawn there
    let mut drawn = Canvas::new(violet::W, violet::H);
    drawn.fill(drawn.bounds(), 0xFF00_0000);
    let mut laid = copy(&drawn);
    f.label(&mut drawn, p::title(), "At your thumb", p::X + IN, MID - p::title().line / 2.0, WORDS);
    line.words[0].lay(&mut laid, [0.0; 2], 1.0, WORDS);
    assert!(apart(&drawn, &laid) < 0.0001, "{}", apart(&drawn, &laid));
}

/// "Go back to this": the phone in front fills the glass as Home was then, and that is the phone now. Also where its picture is of something else: of the control center that came that day nothing stands on the glass
/// when Home comes. (Here no Home comes, so Time Machine stands there again, on what is the newest state now.)
#[test]
fn the_phone_one_goes_back_to_fills_the_glass_and_is_the_phone_now() {
    let _look = look::hold_worn();
    // (the second is the day Slim came, with Loop on; Slim is on still, so it is Loop that comes back)
    for (n, name, icons) in [(2, "Pebble", "pebble"), (4, "Loop", "loop")] {
        let mut p = Phone::new();
        p.enter();
        p.app.time.start(n);
        p.go(2);
        p.says_go_back();
        assert_eq!(look::look().settings.get("iconTheme"), "thread", "nothing is another before it has filled the glass");
        let (mut was, mut steps) = (copy(&p.glass), Vec::new());
        p.frame();
        assert!(p.app.time.asking() && apart(&p.glass, &was) < 6.0, "the question falls while the phone grows");
        while p.app.time.view.puts.is_some() {
            p.frame();
            steps.push(apart(&p.glass, &was));
            was = copy(&p.glass);
        }
        even(&steps, &format!("{name} fills the glass"));
        let mut home = Canvas::new(violet::W, violet::H);
        pics::whole(&mut home, &p.app.pics[&format!("icons/{icons}.png")]);
        assert!(apart(&p.glass, &home) < 0.6, "edge to edge: {}", apart(&p.glass, &home));
        assert_eq!((look::look().settings.get("iconTheme"), p.app.time.chosen(), p.app.time.called(0)[0].as_str()), (icons, 0, name));
        p.rests();
        assert!(!p.app.time.through() && p.glass.px[..] == p.whole().px[..]);
    }
    look::wear(look::Settings::default());
}

/// The longest name there may be, with "Without" before it and with the longest day, is said whole; where several have no room they are counted. The day gives way first.
#[test]
fn a_name_on_the_wheel_is_never_cut() {
    let _look = look::hold_worn();
    let f = Typography::load();
    let said = |called: [&str; 2], when: &str| Line::fits(&f, &called.map(String::from), when);
    let name = "Wallpapers of my mountain"; // (one letter more than a name may have: edit.rs)
    for when in ["Now", "Yesterday 11:48 pm", "31 Dec", "12:48 pm"] {
        for called in [name.to_string(), format!("Without {name}")] {
            let (style, shown, day) = said([&called, ""], when);
            assert!(shown == called && f.width(style, &shown) + f.width(p::body(), &day) + 8.0 < Line::ROOM, "{called}, {when}: {shown} {day}");
        }
    }
    assert_eq!((said(["Slim", ""], "Yesterday 21:40").2, said([name, ""], "Yesterday 11:48 pm").2), ("Yesterday 21:40".to_string(), "Yesterday".into()));
    assert_eq!(said(["Springy apps, Snowfall, Droplet volume and Night", "Four changes"], "Yesterday 11:48 pm").1, "Four changes");
    look::wear(look::Settings::default());
}

/// TIME_FILM=DIR: Time Machine's movements as pictures, every frame, and CLOCK=1: what each of them takes (cargo test -p osstore --release the_way_through_time -- --nocapture). ONLY=b,c: these alone.
#[test]
fn the_way_through_time() {
    let (dir, clock) = (std::env::var("TIME_FILM").ok(), std::env::var_os("CLOCK").is_some());
    if dir.is_none() && !clock {
        return;
    }
    let _look = look::hold_worn();
    look::exchange(std::env::var_os("DARK").is_some());
    let only = std::env::var("ONLY").unwrap_or_default();
    let scene = |name: &str, set: &dyn Fn(&mut Phone), does: &dyn Fn(&mut Phone)| {
        if !only.is_empty() && !only.split(',').any(|o| name.starts_with(o)) {
            return;
        }
        // (each frame as fast as it was in one of several times: the machine has other work, too)
        let mut fastest: Vec<f64> = Vec::new();
        for _ in 0..if clock { 7 } else { 1 } {
            let mut p = Phone::new();
            set(&mut p);
            p.took.clear();
            p.shots = dir.as_ref().map(|d| (format!("{d}/{name}"), 0));
            does(&mut p);
            fastest = p.took.iter().enumerate().map(|(n, ms)| fastest.get(n).map_or(*ms, |f| f.min(*ms))).collect();
        }
        let mut took: Vec<(f64, usize)> = fastest.into_iter().enumerate().map(|(n, ms)| (ms, n)).collect();
        took.sort_by(|a, b| b.0.total_cmp(&a.0));
        if clock {
            println!("{name}: middle {:.2} ms, slowest {}", took[took.len() / 2].0, took.iter().take(5).map(|(ms, n)| format!("{ms:.2} (frame {n})")).collect::<Vec<_>>().join(", "));
        }
    };
    let to = |n: usize| move |p: &mut Phone| {
        p.enter();
        p.app.time.start(n);
        p.go(30);
    };
    scene("a-enter", &|_| {}, &|p| {
        p.tap(180.0, 756.0);
        p.go(40);
    });
    scene("b-pull", &Phone::enter, &|p| {
        p.draws((180.0, 300.0), (184.0, 500.0), 36, false);
        p.go(50);
    });
    scene("c-back-up", &to(2), &|p| {
        p.draws((180.0, 440.0), (184.0, 300.0), 14, false);
        p.go(50);
    });
    scene("d-throw", &Phone::enter, &|p| {
        p.draws((180.0, MID + 40.0), (182.0, MID - 34.0), 5, false);
        p.go(75);
    });
    scene("e-end", &to(6), &|p| {
        p.draws((180.0, 300.0), (182.0, 460.0), 16, true);
        p.touch(TOUCH_UP, 182.0, 460.0);
        p.go(40);
    });
    scene("f-back", &to(2), &|p| {
        p.says_go_back();
        p.go(90);
    });
    scene("i-back-to-slim", &to(4), &|p| {
        p.says_go_back();
        p.go(60);
    });
    scene("g-leave", &to(1), &|p| {
        p.tap(34.0, 66.0);
        p.go(40);
    });
    scene("h-swipe", &Phone::enter, &|p| {
        p.draws((60.0, 330.0), (270.0, 334.0), 14, false);
        p.go(26);
    });
    look::exchange(false);
    look::wear(look::Settings::default());
}

/// CLOCK=1 cargo test -p osstore --release what_a_frame_is_made_of -- --nocapture
#[test]
fn what_a_frame_is_made_of() {
    if std::env::var_os("CLOCK").is_none() {
        return;
    }
    let _look = look::hold_worn();
    let mut p = Phone::new();
    p.enter();
    let mut cv = Canvas::new(violet::W, violet::H);
    let regions = [("all", (0.0, 800.0)), ("the head", (40.0, 56.0)), ("the phones", (FIELD[0], FIELD[1] - FIELD[0])), ("the wheel", (MID - REACH, 2.0 * REACH)), ("the key", (720.0, 80.0))];
    for (at, enter) in [(2.0, 1.0), (2.1, 1.0), (2.3, 1.0), (2.6, 1.0), (2.9, 1.0), (0.0, 0.7), (0.0, 0.2)] {
        p.app.time.view.at.set(at);
        p.app.time.view.enter.set(enter);
        let took = regions.map(|(name, (top, high))| {
            cv.set_clip(st::rect(0.0, top, 360.0, high));
            let mut all: Vec<f64> = (0..60).map(|_| {
                let t = Instant::now();
                p.app.draw_through(&mut cv, &p.f, &p.turns.pages.under);
                t.elapsed().as_secs_f64() * 1000.0
            }).collect();
            all.sort_by(f64::total_cmp);
            format!("{name} {:.3}", all[6])
        });
        println!("at {at}, in {enter} ms: {}", took.join(", "));
    }
    look::wear(look::Settings::default());
}

/// (The audit of 28 December: the other phones, the words and the wheel were gone in one picture as the box began to fall.) After a yes all but the phone that is put on goes with the box, a part in each picture.
#[test]
fn what_goes_after_a_yes_goes_with_the_box() {
    let _look = look::hold_worn();
    let mut p = Phone::new();
    p.enter();
    p.app.time.start(2);
    p.go(2);
    p.says_go_back();
    let mut left = vec![1.0f32];
    while p.app.time.view.fills.value == 0.0 {
        p.frame();
        left.push(p.app.time.stays());
    }
    assert!(left.windows(2).all(|w| w[1] <= w[0] + 1e-4 && w[0] - w[1] < 0.24), "{left:?}");
    assert!(*left.last().unwrap() < 0.08, "{left:?}");
    look::wear(look::Settings::default());
}

/// For the eye, every picture: TIME_FILM=DIR. In from the store, back to it, and a yes to an older phone.
#[test]
fn film_of_the_black() {
    let Ok(dir) = std::env::var("TIME_FILM") else { return };
    let _look = look::hold_worn();
    let film = |p: &mut Phone, name: &str, n: usize| (0..n).for_each(|k| {
        p.frame();
        crate::shot(&p.glass, std::path::Path::new(&dir), &format!("{name}-{k:03}"));
    });
    let mut p = Phone::new();
    p.tap(180.0, 756.0);
    film(&mut p, "enters", 30);
    p.rests();
    while p.turns.ahead(&mut p.app, &p.f, &p.fonts) {}
    p.tap(34.0, 66.0);
    film(&mut p, "leaves", 30);
    p.enter();
    p.app.time.start(2);
    p.go(2);
    p.says_go_back();
    film(&mut p, "yes", 70);
    look::wear(look::Settings::default());
}
