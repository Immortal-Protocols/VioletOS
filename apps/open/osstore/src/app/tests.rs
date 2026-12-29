use super::*;

#[test]
fn what_is_only_on_the_mac_stands_in_the_store_for_its_maker_until_it_is_there() {
    let mut app = App::new(Index::default(), Installed::default());
    app.me = "Ann".into();
    let m = |id: &str, here: &str, repo: &str| Mine { id: id.into(), name: id.into(), line: "x".into(), category: "Fun".into(), here: here.into(), repo: repo.into(), ..Mine::default() };
    let commit = "c".repeat(40);
    app.made(vec![m("snow", &commit, ""), m("rain", "", ""), m("night", &commit, "Ann/violet-night")]);
    let shown = |a: &App| a.index.items.iter().map(|i| i.repo.clone()).collect::<Vec<_>>();
    assert_eq!(shown(&app), ["made/snow", "made/night"], "what was never built is not there; what is in the store and not in its list yet is");
    assert!(app.loading, "the list itself is still on its way");
    // its page stays open while the store's list comes in, and the store's own takes the place of the Mac's
    app.stack.push(Over { scr: Scr::Item(0), scroll: Scroller::new(800.0, 0.0), leaf: None });
    let there = Item { repo: "Ann/violet-night".into(), commit, name: "night".into(), checked: true, ..Item::default() };
    app.learn(Index { items: vec![there], github: true });
    assert_eq!(shown(&app), ["Ann/violet-night", "made/snow"]);
    assert_eq!((app.scr(), app.loading), (Scr::Item(1), false));
}

/// Your page as the Mac sent it, open.
fn yours() -> App {
    let mut app = App::new(Index::default(), Installed::default());
    app.paired = true;
    app.still = true;
    let shot = |n: &str| crate::job::Shot { name: n.into(), at: format!("/tmp/{n}") };
    let page = Mine { id: "snow".into(), name: "Snow".into(), line: "It snows".into(), text: "Slowly.".into(), category: "Fun".into(), shots: vec![shot("phone.png")], ..Mine::default() };
    app.heard(Job { state: State::Page, how: "publish".into(), about: "snow".into(), page: Some(page), ..Job::default() });
    app.stack.push(Over { scr: Scr::Page, scroll: Scroller::new(800.0, 0.0), leaf: None });
    app
}

#[test]
fn edit_keeps_what_was_changed_with_done_and_nothing_with_the_cross() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = yours();
    let before = app.sheet.clone();
    assert!(matches!(app.act(&f, Hit::Edit), Some(Ask::Open(Scr::Edit))));
    app.open(&f, Scr::Edit);
    app.act(&f, Hit::Field(crate::edit::NAME));
    app.edit.key(violet::keyboard::Key::Char('y'));
    app.act(&f, Hit::Field(crate::edit::KIND));
    app.act(&f, Hit::Kind(0));
    assert_eq!((app.edit.sheet.name.as_str(), app.edit.sheet.category.as_str()), ("Snowy", "Looks"));
    assert!(matches!(app.act(&f, Hit::Back), Some(Ask::Close)));
    app.stack.pop();
    assert_eq!(app.sheet, before, "the cross leaves it as it was");
    // again, and kept: the category goes to the Mac with the rest
    app.act(&f, Hit::Edit);
    app.open(&f, Scr::Edit);
    assert_eq!(app.edit.sheet, before, "it begins with what is there");
    app.act(&f, Hit::Kind(0));
    assert!(matches!(app.act(&f, Hit::Done), Some(Ask::Keep)));
    let told = app.keep().unwrap();
    assert!(told.contains("\"category\":\"Looks\"") && told.contains("\"pictures\":[\"phone.png\"]"), "{told}");
    assert_eq!(app.sheet.category, "Looks");
    assert!(app.keep().is_none(), "nothing changed since");
    // a page without a name cannot be kept
    app.edit.sheet.name = " ".into();
    assert!(app.hit(&f, 320.0, 58.0).is_none());
}

#[test]
fn the_agent_leads_to_what_it_has_just_made() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mine = |id: &str, repo: &str| Mine { id: id.into(), name: id.into(), here: "c".into(), repo: repo.into(), ..Default::default() };
    let mut app = App::new(Index::default(), Installed::default());
    // the Mac has not said yet what was made there: it opens as soon as it has
    app.led(&f, "made/bigger-drops");
    assert_eq!(app.scr(), Scr::Main);
    app.made(vec![mine("night", ""), mine("bigger-drops", "")]);
    app.follow(&f);
    let Scr::Item(n) = app.scr() else { panic!("{:?}", app.scr()) };
    assert_eq!(app.item(n).unwrap().repo, "made/bigger-drops");
    app.follow(&f);
    assert_eq!(app.stack.len(), 1, "led there once");
    // on its way into the store: the page that says so, then the page itself
    app.led(&f, "publish/bigger-drops\tBigger drops");
    assert_eq!((app.scr(), app.job.about.as_str(), app.job.title.as_str()), (Scr::Working, "bigger-drops", "Bigger drops"));
    app.led(&f, "installed\n");
    assert_eq!(app.scr(), Scr::Had);
    // a finger was faster
    app.led(&f, "made/snowfall");
    app.touch(&f, TOUCH_DOWN, 200.0, 300.0, 1_000);
    app.made(vec![mine("snowfall", "")]);
    app.follow(&f);
    assert_eq!(app.scr(), Scr::Main);
}

#[test]
fn what_was_changed_is_on_the_mac_before_it_goes_into_the_store() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = yours();
    let page = app.job.page.clone().unwrap();
    app.keeping = Some(Instant::now());
    assert!(app.act(&f, Hit::Do).is_none() && app.goes, "it waits");
    let shot = |n: &str| crate::job::Shot { name: n.into(), at: format!("/tmp/{n}") };
    let kept = Mine { category: "Looks".into(), shots: vec![shot("phone.png"), shot("phone-2.png")], ..page.clone() };
    assert!(app.heard(Job { page: Some(kept), ..app.job.clone() }), "now it goes");
    assert_eq!((app.sheet.category.as_str(), app.sheet.shots.len(), app.goes, app.keeping.is_none()), ("Looks", 2, false, true));
    // another picture, asked for and come
    app.act(&f, Hit::Edit);
    app.open(&f, Scr::Edit);
    app.edit.taking = Some("Music".into());
    app.heard(Job { state: State::Working, ..app.job.clone() });
    assert!(app.edit.taking.is_some(), "on its way");
    app.heard(Job { state: State::Page, shot: Some(shot("shot-1.png")), ..app.job.clone() });
    assert_eq!((app.edit.sheet.shots.len(), app.sheet.shots.len(), app.edit.taking.is_none()), (3, 2, true), "on the page that is being changed, not yet on the other");
    // or not
    app.edit.taking = Some("Notes".into());
    app.heard(Job { state: State::Failed, message: "Home has no notes.".into(), ..app.job.clone() });
    assert_eq!((app.edit.taking.is_none(), app.edit.why.as_str(), app.edit.sheet.shots.len()), (true, "Home has no notes.", 3));
}

/// A phone whose picture was there in time shows it at once. One that stood empty before somebody's eyes takes it in softly, and the
/// page is drawn until all of it is there, only where the phone is.
#[test]
fn a_picture_that_comes_late_fades_in() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut app = App::new(Index::default(), Installed::default());
    app.index.items = vec![Item { repo: "ann/snow".into(), name: "Snow".into(), picture: "p".into(), ..Item::default() }];
    let red = || Picture::of(vec![0xFFFF_0000; pics::W * pics::H]);
    let seen = |app: &App| {
        let mut cv = Canvas::new(violet::W, violet::H);
        app.draw(&mut cv, &f, &fonts);
        cv.get(360, 600) & 0xFF_FFFF
    };
    // (it came while another page was in front: on the first one its phone would have stood there empty)
    app.open(&f, Scr::Board);
    app.came(&f, "p".into(), red());
    app.stack.clear();
    app.open(&f, Scr::Item(0));
    assert_eq!(seen(&app), 0xFF_0000, "it was there before its page");
    app.pics.clear();
    let empty = seen(&app);
    app.came(&f, "p".into(), red());
    std::thread::sleep(std::time::Duration::from_millis(90));
    let half = seen(&app);
    assert!(half != empty && half != 0xFF_0000 && app.flow(violet::frame::time()), "on its way: {half:x}");
    let rooms = app.rooms(&f).unwrap();
    assert!(rooms.len() == 1 && rooms[0].contains(360, 600) && !rooms[0].contains(360, 60), "{rooms:?}");
    std::thread::sleep(std::time::Duration::from_millis(260));
    assert!(!app.flow(violet::frame::time()) && app.rooms(&f).unwrap().is_empty());
    assert_eq!(seen(&app), 0xFF_0000);
    // whoever wants nothing to move has it at once
    app.pics.clear();
    app.still = true;
    app.came(&f, "p".into(), red());
    assert_eq!(seen(&app), 0xFF_0000);
}

/// A store with two changes in it and a picture for each, a page of it open and drawn, and a clock of its own.
struct Stage<'a> {
    app: App,
    cv: Canvas,
    rooms: Vec<Rect>,
    t: Instant,
    f: &'a Typography,
    fonts: &'a Fonts,
}
impl<'a> Stage<'a> {
    fn new(f: &'a Typography, fonts: &'a Fonts, open: impl FnOnce(&mut App)) -> Stage<'a> {
        let mut app = App::new(Index::default(), Installed::default());
        for (n, name) in ["Snow", "Night"].into_iter().enumerate() {
            app.index.items.push(Item { repo: format!("ann/{name}"), commit: "c".repeat(40), name: name.into(), picture: name.into(), checked: true, ..Item::default() });
            let px = (0..pics::W * pics::H).map(|i| if (i % pics::W / 8 + i / pics::W / 8) % 2 == n { 0xFFF0_C040 } else { 0xFF10_2060 }).collect();
            app.pics.insert(name.into(), Picture::of(px));
        }
        (app.paired, app.now) = (true, 90_000_000);
        open(&mut app);
        // (its signs have drawn themselves)
        app.since = Instant::now() - std::time::Duration::from_secs(5);
        // (from here on it is the time of these frames for everything that begins to move, however busy the computer is)
        let t = violet::frame::time();
        violet::frame::stands_at(Some(t));
        let mut stage = Stage { app, cv: Canvas::new(violet::W, violet::H), rooms: Vec::new(), t, f, fonts };
        stage.go(1);
        stage.cv = stage.whole();
        stage
    }
    fn whole(&self) -> Canvas {
        let mut cv = Canvas::new(violet::W, violet::H);
        self.app.draw(&mut cv, self.f, self.fonts);
        cv
    }
    /// So many frames, each drawn as the loop draws it: only where something is another than before. What that was in the last one.
    fn go(&mut self, frames: usize) -> Vec<Rect> {
        let mut drawn = Vec::new();
        for _ in 0..frames {
            self.t += std::time::Duration::from_micros(16_667);
            violet::frame::stands_at(Some(self.t));
            self.app.flow(self.t);
            let now = self.app.rooms(self.f).unwrap_or_else(|| vec![self.cv.bounds()]);
            drawn = now.iter().chain(&self.rooms).copied().collect();
            for part in &drawn {
                self.cv.set_clip(*part);
                self.app.draw(&mut self.cv, self.f, self.fonts);
            }
            self.cv.reset_clip();
            self.rooms = now;
        }
        drawn
    }
    fn job(&mut self, state: State, how: &str, about: &str, pct: u8) {
        self.app.job = Job { state, how: how.into(), about: about.into(), pct, ..Job::default() };
        self.cv = self.whole();
    }
    /// How far out of focus the picture on the page's phone is.
    fn blur(&self) -> f32 {
        self.app.page(self.f, self.app.scr()).put.iter().find_map(|q| if let El::Phone { focus, .. } = &q.el { Some(focus.blur) } else { None }).unwrap()
    }
}

impl Drop for Stage<'_> {
    fn drop(&mut self) {
        violet::frame::stands_at(None);
    }
}

/// (The owner, 25 December, of a key that filled: "all this wave going is ugly"; of another animation: "really soft blur".) The picture
/// of a change comes into focus with what the Mac says, the key keeps its place and its ground, and only where something is another
/// than in the frame before is anything drawn; so it always is what the page drawn anew would be.
#[test]
fn a_change_comes_into_focus_while_the_mac_builds_it() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut s = Stage::new(&f, &fonts, |a| a.open(&f, Scr::Item(0)));
    let sharp = s.whole();
    assert!(s.go(30).is_empty() && s.blur() == 0.0, "nothing moves");
    s.job(State::Asked, "install", "ann/Snow", 0);
    s.go(28);
    assert!(s.blur() > 14.0 && s.cv.px[..] == s.whole().px[..], "{}", s.blur());
    let mut last = s.blur();
    for pct in [10, 35, 60, 85, 100] {
        s.job(State::Working, "install", "ann/Snow", pct);
        s.go(60);
        assert!(s.blur() < last && s.cv.px[..] == s.whole().px[..], "{pct}: {last} -> {}", s.blur());
        last = s.blur();
    }
    // it waits for a yes: no figure any more, and still something is missing in the picture
    s.job(State::Allow, "install", "ann/Snow", 100);
    s.go(60);
    assert!(s.blur() < last && s.blur() > 0.4 && s.cv.px[..] == s.whole().px[..], "{}", s.blur());
    s.job(State::Restart, "install", "ann/Snow", 100);
    s.go(90);
    assert!(s.blur() == 0.0 && s.go(20).is_empty() && s.cv.px[..] == s.whole().px[..], "it rests");
    let phone = |cv: &Canvas| (220..1000).step_by(3).flat_map(|y| (184..536).step_by(3).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).collect::<Vec<_>>();
    assert!(phone(&s.cv) == phone(&sharp), "dot for dot the picture");
    // the other one is none of that, and a page that comes up in the middle of it shows what is so
    s.job(State::Working, "install", "ann/Snow", 40);
    s.app.open(&f, Scr::Item(1));
    assert_eq!(s.blur(), 0.0);
    s.app.stack.pop();
    s.app.stands(Scr::Item(0));
    assert!((3.0..8.0).contains(&s.blur()), "{}", s.blur());
    // it did not work: the picture is back, and the key says Install again and nothing of a hundred
    s.job(State::Failed, "install", "ann/Snow", 40);
    assert!(matches!(s.app.goals(Scr::Item(0)).pop(), Some((_, Goal::Back(says))) if says.word == "Install"));
    s.go(60);
    assert!(s.blur() == 0.0 && s.go(1).is_empty());
}

/// (27 December, the owner, of the flower that grew here: "no character".) While the Mac prepares a change for the store Violet's dots put a phone together: a change is one of the
/// phone's system. All that moves is where the page says so; when it does not work they let go, get pale and stay so; tried again it begins anew.
#[test]
fn what_is_prepared_is_put_together() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut s = Stage::new(&f, &fonts, |a| {
        a.job = Job { state: State::Asked, how: "publish".into(), about: "bigger-drops".into(), title: "Bigger drops".into(), ..Job::default() };
        a.open(&f, Scr::Working);
    });
    let far = |a: &App| a.making.borrow().as_ref().map(|m| (m.is.borrow().far(), m.is.borrow().moves())).unwrap();
    let ink = |cv: &Canvas| (208..448).flat_map(|y| (240..480).map(move |x| (x, y))).map(|(x, y)| 0xFF - (cv.get(x, y) & 0xFF)).sum::<u32>();
    assert!(s.app.flies(), "her ring comes");
    // (as the loop draws it: that part alone)
    let goes = |s: &mut Stage, frames: usize| {
        for _ in 0..frames {
            s.t += std::time::Duration::from_micros(16_667);
            violet::frame::stands_at(Some(s.t));
            s.app.flow(s.t);
            s.app.breathe(&mut s.cv, &f, &fonts);
        }
        let whole = s.whole();
        // (the arc of the step that goes on turns by the computer's own clock)
        let steps = 550 * violet::W;
        let off = s.cv.px[..steps].iter().zip(whole.px[..steps].iter()).filter(|(a, b)| (**a & 0xFF).abs_diff(**b & 0xFF) > 2).count();
        assert_eq!(off, 0, "what moved there is not drawn again");
    };
    goes(&mut s, 60);
    let ring = ink(&s.cv);
    s.app.job = Job { state: State::Working, pct: 70, ..s.app.job.clone() };
    s.cv = s.whole();
    goes(&mut s, 700);
    assert!((far(&s.app).0 - 0.7).abs() < 0.02 && ink(&s.cv) > ring / 2 && ring > 20_000, "{:?} {ring} {}", far(&s.app), ink(&s.cv));
    let had = ink(&s.cv);
    s.app.job.state = State::Failed;
    s.app.job.message = "It took too long.".into();
    s.cv = s.whole();
    goes(&mut s, 120);
    assert!(far(&s.app).1 == Moves::Still && !s.app.flies() && ink(&s.cv) < had / 2 && ink(&s.cv) > had / 6, "pale: {had} {}", ink(&s.cv));
    s.app.job = Job { state: State::Asked, pct: 0, ..s.app.job.clone() };
    s.cv = s.whole();
    goes(&mut s, 30);
    assert!(far(&s.app).0 < 0.05 && s.app.flies());
}

#[test]
fn in_a_list_a_light_runs_through_how_much_of_it_is_there() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut s = Stage::new(&f, &fonts, |_| {});
    s.job(State::Working, "install", "ann/Snow", 47);
    let shares = |a: &App| a.page(&f, a.scr()).put.iter().filter_map(|q| if let El::Row { trail: Trail::Share(share), second, .. } = &q.el { Some((second.clone(), *share)) } else { None }).collect::<Vec<_>>();
    assert_eq!(shares(&s.app), [("Installing".to_string(), 0.47)]);
    let (mut lit, mut rest) = (0, 0);
    for _ in 0..240 {
        match &s.go(1)[..] {
            [] => rest += 1,
            all => {
                lit += 1;
                assert!(all.iter().all(|r| r.height() == 80 && r.width() < 160), "that small key and nothing else: {all:?}");
            }
        }
        assert!(s.cv.px[..] == s.whole().px[..]);
    }
    assert!(lit > 190 && rest > 20, "it runs through it and rests: {lit} {rest}");
    // (while it is taken off, too.) Whoever wants nothing to move only reads it
    s.app.still = true;
    s.go(1);
    assert!((0..60).all(|_| s.go(1).is_empty()));
}

/// The key at the foot of what one made has a light in it as well, and is drawn again for it. Its pictures stay as people will see them.
#[test]
fn what_goes_into_the_store_says_so_at_the_foot_of_its_page() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut s = Stage::new(&f, &fonts, |a| *a = yours());
    (s.app.still, s.app.job.state, s.app.job.pct) = (false, State::Working, 30);
    s.cv = s.whole();
    let mut drawn = 0;
    for _ in 0..120 {
        let parts = s.go(1);
        // (and as it begins Edit in the corner, which goes with it)
        let corner = |r: &Rect| r.x0 > 500 && r.y1 <= 210;
        assert!(parts.iter().all(|r| r.y0 >= (page::FOOT_KEY * 2.0) as i32 - 24 || corner(r)), "{parts:?}");
        drawn += usize::from(!parts.is_empty());
        assert!(s.cv.px[..] == s.whole().px[..]);
    }
    assert!(drawn > 60 && s.blur() == 0.0, "{drawn}");
}

/// Time Machine: the phone one goes back to comes into focus, wherever the wheel has it, and none of the others.
#[test]
fn the_day_one_goes_back_to_comes_into_focus() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut s = Stage::new(&f, &fonts, |a| {
        a.time.fill((0..3).map(|n| Moment { at: 90_000_000 - 3600 * n as i64, list: vec![(Ref { repo: if n == 1 { "ann/Snow" } else { "ann/Night" }.into(), commit: "c".into() }, format!("{n}"), "dots".into())] }).collect());
        a.time.start(1);
        a.deepen(true);
        a.open(&f, Scr::Time);
    });
    let screen = |cv: &Canvas| (400..900).step_by(7).flat_map(|y| (220..500).step_by(7).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).collect::<Vec<_>>();
    let sharp = screen(&s.cv);
    s.job(State::Working, "back", &(90_000_000i64 - 3600).to_string(), 20);
    s.go(60);
    assert!(screen(&s.cv) != sharp && s.cv.px[..] == s.whole().px[..], "out of focus");
    // turned on to another day that one is as it is, and back there it still is not
    let there = screen(&s.cv);
    s.app.time.start(2);
    let other = screen(&s.whole());
    s.app.job = Job::default();
    assert!(other == screen(&s.whole()));
    s.app.time.start(1);
    s.job(State::Working, "back", &(90_000_000i64 - 3600).to_string(), 20);
    assert!(screen(&s.cv) == there);
    s.job(State::Restart, "back", &(90_000_000i64 - 3600).to_string(), 100);
    s.go(90);
    assert!(screen(&s.cv) == sharp && s.go(20).is_empty() && s.cv.px[..] == s.whole().px[..], "and then it is that day");
}

#[test]
fn a_finger_turns_the_pictures_of_a_page_and_a_tap_goes_on_when_one_fills_the_screen() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = App::new(Index::default(), Installed::default());
    app.still = true;
    app.index.items = vec![Item { repo: "ann/snow".into(), name: "Snow".into(), picture: "https://x/phone.png".into(), more: 2, checked: true, ..Item::default() }];
    app.open(&f, Scr::Item(0));
    assert_eq!(app.all_pictures().len(), 3);
    let drag = |app: &mut App, dx: f32, ms: u64| {
        app.touch(&f, TOUCH_DOWN, 200.0, 300.0, 1_000);
        for k in 1..=8 {
            app.touch(&f, TOUCH_MOVE, 200.0 + dx * k as f32 / 8.0, 302.0, 1_000 + ms * 125 * k);
        }
        let ask = app.touch(&f, TOUCH_UP, 200.0 + dx, 302.0, 1_000 + ms * 1000 + 100);
        assert!(ask.is_none());
    };
    drag(&mut app, -60.0, 900);
    assert_eq!(app.turn.target, 0.0, "a little and slow: it comes back");
    app.turn.set(0.0);
    drag(&mut app, -60.0, 60);
    assert_eq!(app.turn.target, 1.0, "a flick");
    app.turn.set(1.0);
    drag(&mut app, -200.0, 900);
    assert_eq!((app.turn.target, app.full_picture().as_deref()), (2.0, Some("https://x/phone-3.png")));
    app.turn.set(2.0);
    drag(&mut app, -100.0, 60);
    assert_eq!(app.turn.target, 2.0, "there is no fourth");
    app.turn.set(0.0);
    // a tap fills the screen with it; there a tap goes on, and after the last back
    app.touch(&f, TOUCH_DOWN, 200.0, 300.0, 1_000);
    assert!(matches!(app.touch(&f, TOUCH_UP, 200.0, 300.0, 50_000), Some(Ask::Open(Scr::Full))));
    app.open(&f, Scr::Full);
    let tap = |app: &mut App| app.hit(&f, 200.0, 400.0).map(|h| h.0).and_then(|h| app.act(&f, h));
    assert!(tap(&mut app).is_none() && tap(&mut app).is_none());
    assert_eq!(app.full_picture().as_deref(), Some("https://x/phone-3.png"));
    assert!(matches!(tap(&mut app), Some(Ask::Close)));
    app.turn.set(0.0);
    assert!(matches!(app.hit(&f, 34.0, 58.0), Some((Hit::Back, _))), "the cross, always");
}

#[test]
fn a_star_changes_the_figure_at_once() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = App::new(Index { github: true, ..Index::default() }, Installed::default());
    app.index.items = vec![Item { repo: "ann/snow".into(), name: "Snow".into(), stars: 41.0, checked: true, ..Item::default() }];
    app.open(&f, Scr::Item(0));
    assert!(matches!(app.act(&f, Hit::Star), Some(Ask::Violet)), "GitHub is on the Mac");
    app.paired = true;
    let figure = |a: &App| a.page(&f, a.scr()).put.into_iter().find_map(|q| if let El::Figures(v) = q.el { Some(v[0].0.clone()) } else { None }).unwrap();
    assert!(app.act(&f, Hit::Star).is_none());
    assert_eq!((figure(&app).as_str(), app.stars.given("ann/snow")), ("42", true));
    app.act(&f, Hit::Star);
    assert_eq!((figure(&app).as_str(), app.stars.given("ann/snow")), ("41", false));
    // it stands beside the key that installs
    let row: Vec<f32> = app.page(&f, app.scr()).put.iter().filter(|q| matches!(q.el, El::Star(_)) || matches!(q.hit, Some(Hit::Do))).map(|q| q.y).collect();
    assert!(row.len() == 2 && row[0] == row[1], "{row:?}");
    // from a service nobody counts them
    app.index.github = false;
    assert_eq!(figure(&app), "\u{2013}");
}

#[test]
fn the_phone_in_front_and_the_line_in_the_middle_are_the_same_change() {
    let _look = violet::faceplate::look::hold_worn();
    violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
    let f = Typography::load();
    let mut app = App::new(Index::default(), Installed::default());
    app.still = true;
    let colours = [0xFFC03020u32, 0xFF20A040, 0xFF3050D0, 0xFFD0B020];
    let names = ["Night", "Snowfall", "Warm paper", "Springy apps"];
    for (n, (name, c)) in names.iter().zip(colours).enumerate() {
        app.index.items.push(Item { repo: format!("a/{n}"), name: name.to_string(), picture: format!("p{n}"), ..Item::default() });
        app.pics.insert(format!("p{n}"), Picture::of(vec![c; pics::W * pics::H]));
    }
    app.now = 90_000_000;
    app.time.fill((0..4).map(|n| Moment { at: 90_000_000 - 3600 * n as i64, list: vec![(Ref { repo: format!("a/{n}"), commit: "c".into() }, names[n].into(), "dots".into())] }).collect());
    app.deepen(true);
    app.stack.push(Over { scr: Scr::Time, scroll: Scroller::new(800.0, 0.0), leaf: None });
    let shot = |app: &App| {
        let mut cv = Canvas::new(violet::W, violet::H);
        app.draw(&mut cv, &f, &Fonts::load());
        cv
    };
    // the wheel's middle line at each stop, as it stands there at rest
    let line = |cv: &Canvas| (612 * 2..668 * 2).flat_map(|y| (72..440).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).collect::<Vec<_>>();
    let mut lines = Vec::new();
    for n in 0..4 {
        app.time.start(n);
        let cv = shot(&app);
        assert_eq!(cv.get(360, 620) & 0xFF_FFFF, colours[n] & 0xFF_FFFF, "stop {n}: its phone");
        lines.push(line(&cv));
    }
    assert!((0..4).all(|a| (0..a).all(|b| lines[a] != lines[b])), "each says its own name");
    // pulled by a finger over one stop and let go, both have gone on by one
    app.time.start(1);
    app.time.touch(TOUCH_DOWN, 180.0, 640.0, 1_000);
    app.time.touch(TOUCH_MOVE, 180.0, 640.0 - 40.0, 500_000);
    app.time.touch(TOUCH_UP, 180.0, 640.0 - 40.0, 900_000);
    let mut t = violet::frame::time();
    for _ in 0..200 {
        t += std::time::Duration::from_millis(16);
        app.time.advance(t);
    }
    let cv = shot(&app);
    assert_eq!((app.time.chosen(), cv.get(360, 620) & 0xFF_FFFF), (2, colours[2] & 0xFF_FFFF));
    assert!(line(&cv) == lines[2]);
    // what is drawn again while it turns is all that changed
    app.time.start(1);
    let mut part = shot(&app);
    app.time.touch(TOUCH_DOWN, 180.0, 640.0, 1_000);
    app.time.touch(TOUCH_MOVE, 180.0, 618.0, 500_000);
    let r = app.time.part().expect("the key says the same");
    part.set_clip(r);
    app.draw(&mut part, &f, &Fonts::load());
    assert!(part.px[..] == shot(&app).px[..]);
    app.time.start(0);
    assert!(app.time.part().is_none(), "its key says something else: all of it");
}

/// The owner, 25 December: icon sets in the OS Store, "so I can test the OS store with some things and also see how the time machine
/// works". No Mac is paired in all of this, and nothing restarts.
#[test]
fn what_comes_with_the_phone_is_put_on_at_once_and_time_machine_brings_an_earlier_day_back() {
    use violet::faceplate::{look, sets};
    let _look = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", "rough")]));
    let f = Typography::load();
    let mut app = App::new(Index::default(), Installed::default());
    app.bring(ships::items());
    app.still = true;
    app.now = 90_000_000;
    app.time.learn(&Installed::default(), 100, 100);
    // they are in the store while its list is still on its way, and the list does not take them out
    let firsts = |a: &App, scr| a.page(&f, scr).put.into_iter().filter_map(|q| if let El::Row { first, .. } = q.el { Some(first) } else { None }).collect::<Vec<_>>();
    let phones: Vec<_> = app.page(&f, Scr::Main).put.into_iter().filter_map(|q| if let El::Phone { first, .. } = q.el { Some(first) } else { None }).collect();
    assert_eq!(phones, ships::items().into_iter().map(|i| i.name).collect::<Vec<_>>());
    let snow = Item { repo: "ann/snow".into(), commit: "c".repeat(40), name: "Snow".into(), checked: true, ..Item::default() };
    app.learn(Index { items: vec![snow.clone()], github: true });
    assert!(app.index.items.len() == ships::items().len() + 1 && app.knows(&Index { items: vec![snow], github: true }), "the same list again is nothing new");
    // the page of one: a key, no figures nobody has counted, no star
    let words = |a: &mut App| {
        a.flow(violet::frame::time());
        a.page(&f, a.scr()).put.into_iter().find_map(|q| if let El::Arrival(k, _) = q.el { Some((k.says().word.clone(), q.hit.is_some())) } else { None }).unwrap()
    };
    let put = |app: &mut App, name: &str| {
        app.open(&f, Scr::Item(app.index.items.iter().position(|i| i.name == name).unwrap() as u16));
        let page = app.page(&f, app.scr());
        assert!(!page.put.iter().any(|q| matches!(q.el, El::Figures(_) | El::Star(_) | El::Tree(_))));
        assert_eq!(words(app), ("Install".to_string(), true));
        let Some(Ask::Wear(form, false)) = app.act(&f, Hit::Do) else { panic!("at once, without the Mac") };
        app.wear(&f, &[form], false, false);
        assert_eq!(words(app), ("On your phone".to_string(), false));
        app.stack.pop();
    };
    put(&mut app, "Loop");
    put(&mut app, "Crayon");
    assert_eq!((sets::on(), app.installed.own().map(|c| c.name.as_str()).collect::<Vec<_>>()), (Some("crayon"), vec!["Crayon"]), "one takes the place of the other");
    put(&mut app, "Slim");
    assert_eq!((look::look().settings.get("control"), app.installed.own().map(|c| c.name.as_str()).collect::<Vec<_>>()), ("slim", vec!["Crayon", "Slim"]), "another part of the phone: both");
    put(&mut app, "Hill");
    assert_eq!((look::look().settings.get("control"), app.installed.own().map(|c| c.name.as_str()).collect::<Vec<_>>()), ("hill", vec!["Crayon"]), "the phone's own is no change");
    assert_eq!(app.installed.with(&Item { repo: "a/b".into(), ..Item::default() }).len(), 1, "the Mac builds the change alone");
    // each is a step of Time Machine, with Home as it was then
    let steps = |a: &App| a.time.moments().iter().enumerate().map(|(n, m)| (a.time.called(n)[0].clone(), a.picture_of(m))).collect::<Vec<_>>();
    let step = |n: &str, p: &str| (n.to_string(), p.to_string());
    assert_eq!(steps(&app), [step("Without Slim", "icons/crayon.png"), step("Slim", "own.control/slim.png"), step("Crayon", "icons/crayon.png"), step("Loop", "icons/loop.png"), step("Violet as it came", "home")]);
    // three steps back: the question, its key, and the old set is on again, with a new step in front
    app.open(&f, Scr::Time);
    app.time.start(3);
    assert!(app.act(&f, Hit::Go).is_none() && app.time.asking(), "it asks, and needs no Mac for it");
    std::thread::sleep(std::time::Duration::from_millis(500));
    let mut t = violet::frame::time();
    for _ in 0..90 {
        t += std::time::Duration::from_millis(16);
        app.time.advance(t);
    }
    assert!(app.touch(&f, TOUCH_DOWN, 264.0, 750.0, 0).is_none());
    let Some(Ask::WearAgain(forms)) = app.touch(&f, TOUCH_UP, 264.0, 750.0, 0) else { panic!("not the key that goes back") };
    app.wear(&f, &forms, false, false);
    assert_eq!(sets::on(), Some("loop"));
    assert_eq!(steps(&app).iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["Loop", "Without Slim", "Slim", "Crayon", "Loop", "Violet as it came"]);
    for _ in 0..200 {
        t += std::time::Duration::from_millis(16);
        app.time.advance(t);
    }
    assert_eq!((app.time.chosen(), app.time.asking()), (0, false), "the phones rode on to what is there now");
    // where something only went it is Home one sees, and not what came before that
    put(&mut app, "Slim");
    app.wear(&f, &[ships::without("icons/loop").unwrap()], true, false);
    assert_eq!(steps(&app)[..2], [step("Without Loop", "home"), step("Slim", "own.control/slim.png")]);
    assert_eq!(app.time.moments().iter().take(3).map(|m| app.home_of(m)).collect::<Vec<_>>(), ["home", "icons/loop.png", "icons/loop.png"]);
    put(&mut app, "Loop");
    app.wear(&f, &[ships::without("own.control/slim").unwrap()], true, false);
    // taken off in the list behind it, Violet's own icons are back
    app.open(&f, Scr::Had);
    assert_eq!(firsts(&app, Scr::Had), ["Loop"]);
    let Some(Ask::Wear(form, true)) = app.act(&f, Hit::Remove(0)) else { panic!("off at once") };
    app.still = false;
    let before = app.page(&f, Scr::Had).height;
    app.wear(&f, &[form], true, false);
    let mut t = violet::frame::time();
    assert_eq!((sets::on(), look::look().settings.get("iconTheme")), (None, "rough"));
    // its row closes, and nothing jumps on the way
    let (mut last, mut far) = (app.page(&f, Scr::Had).height, 0.0f32);
    assert!((last - before).abs() < 0.5 && firsts(&app, Scr::Had) == ["Loop"], "at first it stands there as it stood: {before} {last}");
    for _ in 0..90 {
        t += std::time::Duration::from_millis(16);
        app.flow(t);
        let now = app.page(&f, Scr::Had).height;
        (far, last) = (far.max((now - last).abs()), now);
    }
    assert!(!app.closes() && firsts(&app, Scr::Had).is_empty() && far < 16.0, "{far}");
    look::wear(look::Settings::default());
}

/// The store with what comes with the phone in it, on a phone nobody chose anything on.
fn shop(open: &str, f: &Typography) -> App {
    use violet::faceplate::look;
    look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", "rough")]));
    let mut app = App::new(Index { github: true, ..Index::default() }, Installed::default());
    app.bring(ships::items());
    (app.now, app.loading) = (90_000_000, false);
    app.time.learn(&Installed::default(), 100, 100);
    if !open.is_empty() {
        app.open(f, Scr::Item(app.index.items.iter().position(|i| i.name == open).unwrap() as u16));
    }
    let all: Vec<u16> = (0..app.index.items.len() as u16).collect();
    for name in app.wanted(&all).into_iter().chain(app.index.items.iter().map(|i| i.picture.clone()).collect::<Vec<_>>()) {
        app.pics.insert(name.clone(), ships::picture(&name).unwrap());
    }
    app
}
/// The keys on the page in front, each by its word, where it is and what presses it.
fn keys(app: &App, f: &Typography) -> Vec<(String, [f32; 2], Option<Hit>)> {
    let word = |q: &page::Put<Hit, Own>| match &q.el {
        El::Key { says, .. } if !says.ring => Some(says.word.clone()),
        El::Arrival(a, _) => Some(a.says().word.clone()),
        El::Own(Own::Turns(..)) => Some("turns".into()),
        _ => None,
    };
    app.page(f, app.scr()).put.iter().filter_map(|q| Some((word(q)?, [q.x, q.w], q.hit))).collect()
}
fn says(app: &App, f: &Typography) -> Vec<String> {
    app.page(f, app.scr()).put.into_iter().filter_map(|q| if let El::Centre(s, _) = q.el { Some(s) } else { None }).collect()
}

/// (The owner, 26 December: "so the OS Store is not as empty".) The first page has whole phones under New, two in a row, what came last first (27 December: "put 630 Smoke … in the OS Store"); what is on the
/// phone says so.
#[test]
fn the_first_page_is_full_of_phones() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = shop("", &f);
    let page = app.page(&f, Scr::Main);
    let phones: Vec<_> = page.put.iter().filter_map(|q| if let El::Phone { first, second, .. } = &q.el { Some((first.as_str(), second.as_str(), q.x, q.y)) } else { None }).collect();
    // (28 December: "in the New section add not just the four but let's add all that we have there")
    assert_eq!(phones.iter().map(|p| p.0).collect::<Vec<_>>(), ships::items().iter().map(|i| i.name.as_str()).collect::<Vec<_>>());
    assert_eq!(phones.iter().map(|p| p.0).skip_while(|n| *n != "Smoke").take(3).collect::<Vec<_>>(), ["Smoke", "Hill", "Slim"]);
    assert!(phones.iter().all(|p| p.1 == if p.0 == "Hill" { "On your phone" } else { "@Leanderlorenzo" }), "{phones:?}");
    assert!(phones[0].3 == phones[1].3 && phones[2].3 == phones[3].3 && phones[2].3 > phones[0].3 && phones[0].2 < phones[1].2, "two in a row: {phones:?}");
    assert!(!page.put.iter().any(|q| matches!(q.el, El::Row { .. })), "and nothing has to be said before them");
    // Time Machine is a key at the foot of the glass, wherever the page is
    for off in [0.0, 300.0, page.max()] {
        app.front.list().set(off);
        assert_eq!(app.touch(&f, TOUCH_DOWN, 180.0, 756.0, 1_000), None);
        assert_eq!((app.pressed, app.touch(&f, TOUCH_UP, 180.0, 756.0, 60_000)), (Some(Hit::Time), Some(Ask::Open(Scr::Time))), "{off}");
    }
    assert_eq!(app.act(&f, Hit::Time), Some(Ask::Open(Scr::Time)));
    app.front.list().set(0.0);
    assert_eq!((app.hit(&f, 34.0, 66.0), app.act(&f, Hit::Board)), (Some((Hit::Board, true)), Some(Ask::Open(Scr::Board))));
    // and its head at the page's: both keys go with it, and one can push the page from them
    for off in [0.0f32, 30.0] {
        app.front.list().set(off);
        assert_eq!([(34.0, 66.0), (326.0, 66.0)].map(|(x, y)| app.hit(&f, x, y - off)), [Hit::Board, Hit::Plus].map(|h| Some((h, true))), "{off}");
    }
    for off in [300.0, page.max()] {
        app.front.list().set(off);
        assert!([(34.0, 66.0), (326.0, 66.0)].iter().all(|(x, y)| !matches!(app.hit(&f, *x, *y), Some((Hit::Board | Hit::Plus, _)))), "{off}: nothing of it stays");
    }
    app.front.list().set(0.0);
    // no word over them (the owner, 28 December), and no page of names; the kinds that have something in them stand in the bar (`the_kinds_stand_in_a_bar_that_folds`)
    assert!(!page.put.iter().any(|q| matches!(q.el, El::Part(..) | El::Sub(_) | El::Tile(..) | El::Search(_))));
}

/// (The owner, 27 December: "I want that to be in our Tell-Violet scribble, rough sketched marker".) The clock in Time Machine's key draws itself as the store comes, moves a little and rests; it and the word are
/// in the middle of the key, and once it rests nothing of the store is drawn again.
#[test]
fn the_clock_in_time_machines_key_draws_itself_once_and_rests() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut app = shop("", &f);
    let mut at = |t: f32| {
        app.since = Instant::now() - std::time::Duration::from_secs_f32(t);
        let mut cv = Canvas::new(violet::W, violet::H);
        app.draw(&mut cv, &f, &fonts);
        app.since = Instant::now() - std::time::Duration::from_secs_f32(t);
        (cv, app.breathe(&mut Canvas::new(violet::W, violet::H), &f, &fonts))
    };
    let [left, top] = App::machine_sign(&f, [X, bar::TOP, violet::shop::foot::OTHER]);
    let sign = st::rect(left, top, PAST, PAST);
    let ink = |cv: &Canvas| (sign.y0..sign.y1).flat_map(|y| (sign.x0..sign.x1).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y) & 255).sum::<u32>();
    let drawn: Vec<u32> = [0.05, 0.25, 0.45, 0.8].map(|t| ink(&at(t).0)).into();
    assert!(drawn[0] > 0 && drawn.windows(2).all(|w| w[1] > w[0] + 4_000), "{drawn:?}");
    assert!(at(0.3).1.contains(sign.x0 + 20, sign.y0 + 20) && at(6.0).1.is_empty(), "drawn again while it moves, and not after that");
    let rests = at(6.0).0;
    assert!(rests.px[..] == at(9.0).0.px[..]);
    let lit: Vec<i32> = (40..544).filter(|x| (sign.y0 - 4..sign.y1 + 4).any(|y| rests.get(*x, y) & 255 > 100)).collect();
    let (a, b) = (lit[0] - 24, 560 - lit[lit.len() - 1]);
    assert!((a - b).abs() <= 3, "in the middle: {a} and {b} from its ends");
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

/// In a list of three across nothing is cut under a phone: a long name takes both lines, a maker's stands there whole or not at all. (26 December, seen in the
/// emulator: "Violet as it ca…".)
#[test]
fn no_name_is_cut_under_a_small_phone() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = shop("", &f);
    let long = "Droplets on every page"; // (22 letters; 24 is the most a name has)
    let item = |name: &str, by: &str| Item { repo: format!("{by}/{name}"), commit: "c".repeat(40), name: name.into(), by: by.into(), category: "Looks".into(), checked: true, ..Item::default() };
    app.index.items.extend([item(long, "ann"), item("Snow", "ann"), item("Night", "somebody-with-a-long-name")]);
    app.mine = app.index.items.iter().map(|i| Mine { id: i.name.clone(), name: i.name.clone(), ..Mine::default() }).collect();
    let looks: Vec<[String; 2]> = app.page(&f, Scr::Add).put.into_iter().filter_map(|q| if let El::Phone { first, second, .. } = q.el { Some([first, second]) } else { None }).collect();
    for line in looks.iter().flatten().flat_map(|l| l.split('\n')) {
        assert_eq!(f.fit(p::body(), line, page::under(page::THREE)), *line, "cut");
    }
    assert!(looks.iter().any(|l| l[0].contains('\n') && l[0].replace('\n', " ") == long), "{looks:?}");
    // and of the store's own, two across, a name has one line, as wide as the phone
    for q in app.page(&f, Scr::Main).put {
        if let El::Phone { first, .. } = q.el {
            assert!(!first.contains('\n') && f.width(p::body(), &first) <= page::under(page::TWO), "{first}");
        }
    }
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

/// What has to be said stands before everything else in the store, and only then: what a new Violet came without, what the Mac works on and how far, that one restart is missing, and
/// what there is a newer one of. All of that was on Installed, which is no place any more.
#[test]
fn what_has_to_be_said_stands_first_in_the_store() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = shop("", &f);
    let said = |a: &App| -> Vec<String> {
        let page = a.page(&f, Scr::Main);
        // (where the first phone's edge begins)
        let new = page.put.iter().find(|q| matches!(q.el, El::Phone { .. })).unwrap().y - 4.0;
        assert!((new - st::BELOW).abs() < 0.51 || page.put.iter().filter(|q| q.y + q.h <= new && q.y > 88.0).all(|q| q.y >= 108.0 && new >= q.y + q.h + 31.5), "with room over and under it: {new}");
        page.put.into_iter().filter(|q| q.y > 88.0 && q.y < new).filter_map(|q| match q.el {
            El::Row { first, second, trail, .. } => Some(format!("{first} | {second} | {}", match trail { Trail::Pill(w, _) => w.to_string(), Trail::Share(s) => format!("{:.0}%", s * 100.0), _ => String::new() })),
            El::Text(lines, _) => Some(lines.join(" ")),
            El::Key { says, .. } => Some(format!("[{}]", says.word)),
            El::Arrival(a, _) => Some(format!("[{}]", a.says().word)),
            _ => None,
        }).collect()
    };
    assert!(said(&app).is_empty(), "nothing");
    // the Mac works on one: how far it is, and it leads to its page
    let snow = Item { repo: "ann/snow".into(), commit: "b".repeat(40), name: "Snow".into(), sign: "flake".into(), checked: true, ..Item::default() };
    app.learn(Index { items: vec![snow], github: true });
    app.job = Job { state: State::Working, how: "install".into(), about: "ann/snow".into(), title: "Snow".into(), pct: 40, ..Job::default() };
    assert_eq!(said(&app), ["Snow | Installing | 40%"]);
    assert!(matches!(app.hit(&f, 100.0, 150.0), Some((Hit::Item(n), true)) if app.item(n).unwrap().name == "Snow"));
    app.job.state = State::Restart;
    assert_eq!(said(&app), ["Snow | There after the restart | ", "[Restart]"]);
    assert_eq!(app.act(&f, Hit::Done), Some(Ask::Restart));
    // it is there, and its maker has a newer one
    app.job = Job::default();
    app.paired = true;
    app.installed.changes.push(data::Kept { at: Ref { repo: "ann/snow".into(), commit: "a".repeat(40) }, name: "Snow".into(), ..Default::default() });
    app.time.learn(&app.installed, 200, 200);
    assert_eq!(said(&app), ["Snow | There is a new one | Update"]);
    // a new Violet came, without it
    app.installed = Installed::default();
    app.time.learn(&app.installed, 300, 300);
    app.stands(Scr::Main);
    assert_eq!(said(&app), ["Violet is new on this phone. Snow is not on it yet.", "[Put it back]"]);
    assert!(matches!(app.act(&f, Hit::Again), Some(Ask::Build { how: AGAIN, .. })));
    app.led(&f, "installed");
    assert_eq!(app.scr(), Scr::Main, "Home leads there with that");
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

/// The page of a change says that it is on the phone and takes it off, whoever made it; and never where a finger has just installed it.
#[test]
fn what_is_on_the_phone_is_taken_off_on_its_own_page() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = shop("", &f);
    app.paired = true;
    let snow = Item { repo: "ann/snow".into(), commit: "a".repeat(40), name: "Snow".into(), checked: true, ..Item::default() };
    app.learn(Index { items: vec![snow], github: true });
    let open = |a: &mut App, name: &str| {
        a.stack.clear();
        a.open(&f, Scr::Item(a.index.items.iter().position(|i| i.name == name).unwrap() as u16));
    };
    open(&mut app, "Snow");
    assert_eq!(keys(&app, &f), [("Install".to_string(), [84.0, 268.0], Some(Hit::Do))]);
    let key = app.page(&f, app.scr()).put.iter().find(|q| matches!(q.el, El::Arrival(..))).unwrap().y;
    app.installed.changes.push(data::Kept { at: Ref { repo: "ann/snow".into(), commit: "a".repeat(40) }, name: "Snow".into(), ..Default::default() });
    app.stands(app.scr());
    assert_eq!(keys(&app, &f), [("On your phone".to_string(), [84.0, 268.0], None), ("Remove".into(), [8.0, 344.0], Some(Hit::Remove(0)))]);
    assert!(app.hit(&f, 200.0, key + 30.0).is_none(), "where it was installed a second tap does nothing");
    let Some(Ask::Build { how: "remove", about, list, .. }) = app.act(&f, Hit::Remove(0)) else { panic!() };
    assert_eq!((about.as_str(), list.len()), ("ann/snow", 0));
    app.job = Job { state: State::Working, how: "remove".into(), about: "ann/snow".into(), ..Job::default() };
    app.stands(app.scr());
    assert_eq!(keys(&app, &f).iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["Removing"]);
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

/// (The owner, 28 December: "the try and install button in the OS store should be below each other".) Install on the page of something that comes with the phone: it is on, the line goes out at the left and what was theirs is yours; the key
/// says so, and the one under it, 4 from it and as wide, takes it off, both where they were. Taken back at the phone's top edge all of it is as it was. Each frame is drawn only where something is another.
#[test]
fn put_on_the_line_goes_out_and_the_keys_stay_where_they_are() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut s = Stage::new(&f, &fonts, |a| *a = shop("Slim", &f));
    assert!(matches!(s.app.seam(), Some((seam, _)) if seam.there() && seam.yours == "own.control/hill.png+"));
    let pair = vec![("Install".to_string(), [8.0, 344.0], Some(Hit::Do)), ("Try".to_string(), [8.0, 344.0], Some(Hit::Try))];
    let tops = |a: &App| a.page(&f, a.scr()).put.iter().filter(|q| matches!(q.el, El::Arrival(..))).map(|q| q.y).collect::<Vec<_>>();
    let stand = tops(&s.app);
    assert_eq!(stand[1] - stand[0], st::KEY_H + st::GAP, "Install first, Try under it");
    assert_eq!((keys(&s.app, &f), says(&s.app, &f)), (pair.clone(), vec!["A narrow control center".to_string(), "No restart needed".into()]));
    assert!(s.go(40).is_empty(), "nothing moves by itself");
    let Some(Ask::Wear(form, false)) = s.app.act(&f, Hit::Do) else { panic!() };
    s.app.wear(&f, &[form], false, false);
    s.cv = s.whole();
    let mut seen = Vec::new();
    for _ in 0..60 {
        s.go(1);
        assert!(s.cv.px[..] == s.whole().px[..], "what is drawn is all that changed");
        seen.push((s.app.seam().unwrap().0.there(), keys(&s.app, &f)));
    }
    assert_eq!(seen[59], (false, vec![("On your phone".to_string(), [8.0, 344.0], None), ("Remove".to_string(), [8.0, 344.0], Some(Hit::Remove(0)))]));
    assert_eq!(tops(&s.app), stand);
    assert!(matches!(s.app.act(&f, Hit::Remove(0)), Some(Ask::Wear(form, true)) if form.value == "hill"));
    assert!(says(&s.app, &f)[1].starts_with("Since "));
    assert!(s.go(20).is_empty());
    // the phone is the picture of theirs alone, in the place it had
    let phone = s.app.page(&f, s.app.scr()).put.into_iter().find_map(|q| if let El::Phone { pic, .. } = q.el { Some((pic, [q.x, q.y, q.w])) } else { None }).unwrap();
    assert_eq!(phone, ("own.control/slim.png+".to_string(), [78.0, 16.0 + p::BELOW, 204.0]));
    // Home took it back: the look is another one, and the store looks again
    violet::faceplate::look::put_on("control", "hill");
    s.app.worn(&f, 90_000_100);
    s.cv = s.whole();
    for _ in 0..70 {
        s.go(1);
        assert!(s.cv.px[..] == s.whole().px[..]);
    }
    assert_eq!(keys(&s.app, &f), pair);
    assert!(s.app.seam().unwrap().0.there() && s.go(20).is_empty());
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

/// Back on what the phone came with, its page has one key: the other goes where it stands, with the line under it, and what is under both closes up; nothing jumps, and nothing goes back.
#[test]
fn where_there_is_nothing_to_take_off_the_room_of_the_second_key_closes() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut s = Stage::new(&f, &fonts, |a| {
        *a = shop("", &f);
        a.wear(&f, &[ships::form("own.control/slim").unwrap()], false, false);
        a.open(&f, Scr::Item(a.index.items.iter().position(|i| i.name == "Hill").unwrap() as u16));
    });
    let text = |a: &App| a.page(&f, a.scr()).put.iter().find(|q| matches!(q.el, El::Text(..))).unwrap().y;
    assert_eq!((keys(&s.app, &f).len(), text(&s.app).floor()), (2, 811.0), "under two keys and their line the text begins below the glass");
    let Some(Ask::Wear(form, false)) = s.app.act(&f, Hit::Do) else { panic!() };
    s.app.wear(&f, &[form], false, false);
    assert_eq!(says(&s.app, &f)[1], "No restart needed", "nothing is said before its key is gone");
    s.cv = s.whole();
    let mut at = vec![text(&s.app)];
    for n in 0..50 {
        s.go(1);
        assert!(s.cv.px[..] == s.whole().px[..], "what is drawn is all that changed");
        at.push(text(&s.app));
        if let Some(dir) = std::env::var_os("OSSTORE_SHOTS") {
            crate::shot(&s.cv, std::path::Path::new(&dir), &format!("second-{n:02}"));
        }
    }
    assert!(at.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 18.0), "{at:?}");
    let page = s.app.page(&f, s.app.scr());
    assert_eq!((keys(&s.app, &f).len(), says(&s.app, &f)[1].as_str(), at[0] - at.last().unwrap()), (1, CAME, 67.0 + 16.0));
    assert!(page.put.iter().all(|q| q.y >= 780.0 || q.y + q.h <= 800.0), "no line of it is cut");
    assert!(s.go(20).is_empty());
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

/// (The owner, 28 December, of a head that came back over the page as soon as one scrolled up: "it comes down but not the way I wanted and also I dont really like that either we make it smoothly or we don't have it come down
/// at all".) A finger on the store's first page, and on a maker's, down, up again a little, and thrown back to the top, as the loop runs it: in every picture all of the glass under the soft edge is the page as it lies at
/// rest, moved up by as far as it is. So nothing comes over it, and at the top the head is there again.
#[test]
fn the_head_goes_with_the_page_and_never_comes_down_over_it() {
    let _look = violet::faceplate::look::hold_worn();
    fp::look::exchange(std::env::var_os("DARK").is_some());
    let (f, fonts) = (Typography::load(), Fonts::load());
    for (name, scr) in [("store", Scr::Main), ("a maker", Scr::Person(0))] {
        let mut s = Stage::new(&f, &fonts, |a| {
            *a = shop("", &f);
            a.people = vec![board::Person { name: "Leanderlorenzo".into(), points: 9 }];
            if scr != Scr::Main {
                a.open(&f, scr);
            }
            for pic in a.index.items.iter().map(|i| i.picture.clone()).collect::<Vec<_>>() {
                a.pics.insert(pic.clone(), ships::picture(&pic).unwrap());
            }
            a.since -= std::time::Duration::from_secs(20);
        });
        s.app.fit(&f);
        let shots = std::env::var_os("OSSTORE_SHOTS");
        let shot = std::cell::Cell::new(0);
        let first = s.whole();
        let low = fp::px(fp::edges::TIME_LOW) as usize;
        // (what stands at the foot is not the page's)
        let foot = fp::px(bar::TOP - fp::edges::BEFORE) as usize;
        let mut frame = |s: &mut Stage, touch: Option<(u16, f32)>| -> f32 {
            s.t += std::time::Duration::from_micros(16_667);
            violet::frame::stands_at(Some(s.t));
            if let Some((kind, y)) = touch {
                s.app.touch(&f, kind, 180.0, y, violet::faceplate::scroll::stamp(0, s.t));
            }
            if s.app.list_ref().moving() || s.app.list_ref().tracking() {
                s.app.list().step(s.t);
            }
            s.app.flow(s.t);
            s.app.pressed = None;
            s.app.fading.clear();
            s.cv = s.whole();
            if let Some(dir) = &shots {
                crate::shot(&s.cv, std::path::Path::new(dir), &format!("head-{name}-{:03}", shot.replace(shot.get() + 1)));
            }
            let off = s.app.list_ref().shown();
            let up = fp::px(off);
            for y in (low..foot.min(foot.saturating_add_signed(-up as isize))).step_by(3) {
                let of = y as i32 + up;
                if (0..violet::H as i32).contains(&of) {
                    assert!(s.cv.px[y * violet::W..(y + 1) * violet::W] == first.px[of as usize * violet::W..(of as usize + 1) * violet::W], "{name}: {off} down, row {y}: the page as it is");
                }
            }
            off
        };
        let mut push = |s: &mut Stage, y: f32, dy: f32, frames: usize| {
            frame(s, Some((TOUCH_DOWN, y)));
            (1..=frames).for_each(|k| drop(frame(s, Some((TOUCH_MOVE, y + dy * k as f32 / frames as f32)))));
        };
        // (from its head too, which is a part of the page)
        push(&mut s, if scr == Scr::Main { 66.0 } else { 400.0 }, -90.0, 10);
        assert!(s.app.pressed.is_none() && s.app.list_ref().shown() > 70.0);
        push(&mut s, 700.0, -500.0, 20);
        let down = s.app.list_ref().shown();
        // up again, and nothing of the head is there: what is touched is the page
        push(&mut s, 300.0, 90.0, 12);
        assert!(down - s.app.list_ref().shown() > 70.0 && s.app.list_ref().shown() > 300.0);
        assert!(!s.app.hit(&f, 34.0, 66.0).is_some_and(|h| matches!(h.0, Hit::Board | Hit::Back)), "{name}");
        // all the way up
        push(&mut s, 100.0, 600.0, 14);
        s.app.touch(&f, TOUCH_UP, 180.0, 700.0, violet::faceplate::scroll::stamp(0, s.t));
        for _ in 0..120 {
            s.t += std::time::Duration::from_micros(16_667);
            violet::frame::stands_at(Some(s.t));
            s.app.list().step(s.t);
        }
        assert_eq!(s.app.list_ref().shown(), 0.0);
        assert_eq!(s.app.hit(&f, 34.0, 66.0).map(|h| h.0), Some(if scr == Scr::Main { Hit::Board } else { Hit::Back }), "{name}: there again");
        assert!(s.whole().px[..] == first.px[..]);
    }
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

/// The same while a finger pushes the line, slowly and as fast as one can: only where it was and where it is anything is drawn, and that is what the
/// page drawn anew would be. Let go, it runs to its end and nothing is drawn any more.
#[test]
fn pushed_by_a_finger_the_line_leaves_nothing_behind() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    for (step, end) in [(5.0f32, 208.0f32), (-5.0, -4.0), (70.0, 208.0), (-70.0, -4.0)] {
        let mut s = Stage::new(&f, &fonts, |a| *a = shop("Slim", &f));
        s.app.touch(&f, TOUCH_DOWN, 180.0, 300.0, 1_000);
        assert!(s.go(1).is_empty(), "a hand on it moves nothing");
        let (mut x, mut t) = (180.0f32, 1_000);
        while (40.0..320.0).contains(&(x + step)) {
            (x, t) = (x + step, t + 16_667);
            s.app.touch(&f, TOUCH_MOVE, x, 300.0, t);
            let wide = s.go(1).iter().map(|r| r.width()).max().unwrap_or(0);
            assert!(step.abs() > 60.0 || wide <= 408, "{wide}");
            assert!(s.cv.px[..] == s.whole().px[..], "{step} {x}");
        }
        s.app.touch(&f, TOUCH_UP, x, 300.0, t + 16_667);
        for _ in 0..70 {
            s.go(1);
            assert!(s.cv.px[..] == s.whole().px[..]);
        }
        assert!(s.go(20).is_empty());
        assert!(s.app.on_seam(&f, 78.0 + end.clamp(0.0, 204.0), 300.0) && !s.app.on_seam(&f, 180.0, 300.0), "{step}");
    }
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

/// What is only tried is not installed, and its page says until when it is there: it can stay, or go. Home does either.
#[test]
fn what_is_tried_is_not_installed_until_it_stays() {
    use violet::faceplate::look;
    let _look = look::hold_worn();
    let f = Typography::load();
    let mut app = shop("Slim", &f);
    app.still = true;
    assert_eq!(app.act(&f, Hit::Try), Some(Ask::Try("own.control/slim".into())), "no Mac is asked for");
    // Home put it on, and says so (violet::shop::worn)
    look::put_on("control", "slim");
    let form = |v: &str| Form::of("control", v).unwrap();
    app.tried = Some(Tried { form: form("slim"), before: form("hill"), name: "Slim".into(), sign: "pill".into() });
    assert!(!app.worn(&f, 200) && app.time.moments().len() == 1, "nothing for Time Machine");
    app.flow(violet::frame::time());
    assert_eq!(keys(&app, &f).iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["Install", "Go back"]);
    assert_eq!(says(&app, &f)[1], "Until you lock the phone");
    assert!(app.seam().is_some_and(|(s, _)| s.there() && s.yours == "own.control/hill.png+"), "yours is what was there before");
    assert_eq!((app.act(&f, Hit::Do), app.act(&f, Hit::Try)), (Some(Ask::Ends(true)), Some(Ask::Ends(false))));
    // the other one of the same part: it is what the phone has, whatever is tried
    let hill = app.index.find("own.control/hill").unwrap().clone();
    assert!(app.on(&hill) && !app.trying(&hill));
    // something else for that part is put on: the try is over
    app.wear(&f, &[form("hill")], false, false);
    assert!(app.tried.is_none());
    // it stays
    look::put_on("control", "slim");
    assert!(app.worn(&f, 300));
    assert_eq!((app.installed.own().map(|c| c.name.clone()).collect::<Vec<_>>(), app.time.moments()[0].at), (vec!["Slim".to_string()], 300));
    look::wear(look::Settings::default());
}

/// Yours stands beside theirs where that says something: the same part of the phone, or Home as it is on this phone.
#[test]
fn yours_is_the_phone_as_it_is_now() {
    use violet::faceplate::look;
    let _look = look::hold_worn();
    let f = Typography::load();
    let mut app = shop("", &f);
    let made = |repo: &str, part: &str, more: u8| Item { repo: repo.into(), commit: "c".repeat(40), name: repo.into(), part: part.into(), picture: format!("https://x/{repo}/phone.png"), more, checked: true, ..Item::default() };
    app.index.items.extend([made("ann/paper", "look", 0), made("bo/keys", "keyboard", 0), made("cy/three", "look", 2)]);
    let beside = |a: &App, repo: &str| a.beside(a.index.find(repo).unwrap());
    assert_eq!((beside(&app, "icons/loop").as_deref(), beside(&app, "ann/paper").as_deref(), beside(&app, "own.violet/thumb").as_deref()), (Some("home"), Some("home"), Some("own.violet/side.png")));
    assert_eq!((beside(&app, "bo/keys"), beside(&app, "cy/three"), beside(&app, "own.control/hill")), (None, None, None), "its picture is not Home; a finger turns three pictures; it is on the phone");
    // with other icons on, Home as it is now has those; so it has for a look of somebody's
    app.wear(&f, &[ships::form("icons/crayon").unwrap()], false, false);
    app.wear(&f, &[ships::form("own.control/slim").unwrap()], false, false);
    assert_eq!((beside(&app, "icons/loop").as_deref(), beside(&app, "ann/paper").as_deref(), beside(&app, "icons/crayon")), (Some("icons/crayon.png"), Some("icons/crayon.png"), None));
    assert_eq!(beside(&app, "own.control/hill").as_deref(), Some("own.control/slim.png"));
    // a page of somebody's change has the phone every page has, its figures under it, and no Try
    app.open(&f, Scr::Item(app.index.items.iter().position(|i| i.repo == "ann/paper").unwrap() as u16));
    let page = app.page(&f, app.scr());
    let phone = page.put.iter().find(|q| matches!(q.el, El::Own(Own::Both(_)))).unwrap();
    assert_eq!([phone.x, phone.y, phone.w], [90.0, 4.0 + p::BELOW, 180.0]);
    let figures = page.put.iter().find(|q| matches!(q.el, El::Figures(_))).unwrap();
    assert!((figures.y - phone.y - phone.h - 28.0).abs() < 0.1 && !keys(&app, &f).iter().any(|k| k.2 == Some(Hit::Try)));
    look::wear(look::Settings::default());
}

/// The message that says that it is on now hangs 106 deep from the glass, as black as the phone's frame: there is white between the two. And at rest nothing is cut at the glass's foot.
#[test]
fn a_page_of_what_comes_with_the_phone_has_room_at_its_head_and_foot() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    for name in ["Hill", "Slim", "At your thumb", "Loop"] {
        let app = shop(name, &f);
        let page = app.page(&f, app.scr());
        let phone = page.put.iter().find(|q| matches!(q.el, El::Own(Own::Both(_)) | El::Phone { .. })).unwrap();
        assert!(phone.y - pics::body(phone.w) >= 106.0 + 8.0, "{name}: the phone begins at {}", phone.y);
        assert!(page.put.iter().all(|q| q.y >= 800.0 || q.y + q.h <= 800.0), "{name}: {:?}", page.put.iter().map(|q| (q.y, q.h)).collect::<Vec<_>>());
    }
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

/// The line never stands on what matters. Violet at the thumb sits in the middle of the glass, and the line stood there too: "I don't see the agent there" (the owner, 27 December). It waits at the
/// left end, and all of her is seen.
#[test]
fn the_line_hides_nothing_of_what_matters() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    for (name, at) in [("Slim", 102.0), ("At your thumb", -4.0), ("Loop", 102.0)] {
        let mut app = shop(name, &f);
        app.still = true;
        // (as far as a finger can be to the right of it and have it)
        assert!(app.on_seam(&f, 78.0 + at + 27.9, 300.0) && !app.on_seam(&f, 78.0 + at + 28.1, 300.0), "{name}: not at {at}");
        assert!(keys(&app, &f).iter().any(|k| k.2 == Some(Hit::Try)), "{name}");
        assert_eq!(says(&app, &f)[1], "No restart needed", "{name}");
    }
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

/// Whoever swipes back once more than there are pages opens nothing: a finger that goes clearly across what stands on the first page presses nothing.
#[test]
fn a_finger_across_the_first_page_opens_nothing() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = shop("", &f);
    app.still = true;
    let wide: Vec<f32> = app.page(&f, Scr::Main).put.iter().filter(|q| q.hit.is_some() && q.w > 100.0 && q.y + q.h / 2.0 < 700.0).map(|q| q.y + q.h / 2.0).collect();
    assert!(!wide.is_empty());
    for y in wide {
        app.touch(&f, TOUCH_DOWN, 90.0, y, 1_000);
        for k in 1..=10 {
            app.touch(&f, TOUCH_MOVE, 90.0 + 14.0 * k as f32, y + 0.4 * k as f32, 1_000 + 12_000 * k);
        }
        assert_eq!((app.touch(&f, TOUCH_UP, 230.0, y + 4.0, 140_000), app.scr(), app.front.kind()), (None, Scr::Main, crate::front::Kind::All), "at {y}");
        app.list().set(0.0);
        app.touch(&f, TOUCH_DOWN, 90.0, y, 900_000);
        assert!(app.pressed.is_some(), "a finger on it at {y} presses it");
        app.cancel_touch();
    }
    violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
}

#[test]
fn a_finger_pushes_the_line_only_where_it_is_and_the_page_from_everywhere() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = shop("Slim", &f);
    app.still = true;
    let drag = |app: &mut App, from: [f32; 2], by: [f32; 2]| {
        app.touch(&f, TOUCH_DOWN, from[0], from[1], 1_000);
        for k in 1..=10 {
            app.touch(&f, TOUCH_MOVE, from[0] + by[0] * k as f32 / 10.0, from[1] + by[1] * k as f32 / 10.0, 1_000 + 60_000 * k);
        }
        app.touch(&f, TOUCH_UP, from[0] + by[0], from[1] + by[1], 900_000)
    };
    let at = |a: &App| (0..=204i32).find(|x| a.on_seam(&f, 78.0 + *x as f32 + 27.5, 300.0) && !a.on_seam(&f, 78.0 + *x as f32 + 28.5, 300.0)).unwrap_or(-1);
    assert_eq!(at(&app), 102);
    // sideways it goes along, from where it was clear that the finger goes sideways, so without a jump; from beside it nothing does (there a finger
    // to the right is the way back: turns.rs)
    assert!(drag(&mut app, [170.0, 400.0], [-60.0, 6.0]).is_none());
    assert_eq!(at(&app), 52);
    drag(&mut app, [260.0, 400.0], [-60.0, 0.0]);
    assert_eq!(at(&app), 52);
    // up and down the page goes, from the line as from anywhere
    assert!(app.list_ref().offset() == 0.0);
    drag(&mut app, [128.0, 500.0], [3.0, -120.0]);
    assert!(app.list_ref().offset() > 90.0 && at(&app) == 52, "{}", app.list_ref().offset());
    app.list().set(0.0);
    // a touch on the phone fills the screen with what was touched, and one on the line does nothing
    for (x, pic) in [(90.0, Some("own.control/hill.png+")), (250.0, Some("own.control/slim.png+")), (130.0, None)] {
        app.touch(&f, TOUCH_DOWN, x, 300.0, 1_000);
        let ask = app.touch(&f, TOUCH_UP, x, 300.0, 40_000);
        assert_eq!(ask, pic.map(|_| Ask::Open(Scr::Full)), "{x}");
        if let Some(pic) = pic {
            app.open(&f, Scr::Full);
            assert_eq!(app.full_picture().as_deref(), Some(pic));
            app.stack.pop();
        }
    }
    // near the line the phone does not give in as a key does: that is a hand on the line
    app.touch(&f, TOUCH_DOWN, 130.0, 300.0, 1_000);
    assert!(app.pressed.is_none());
    app.touch(&f, TOUCH_UP, 130.0, 300.0, 40_000);
    // at its left end it can be taken from beside the phone as well; the key back over it stays that key
    app.line_at(-4.0);
    assert!(app.on_seam(&f, 55.0, 300.0) && !app.on_seam(&f, 55.0, 58.0));
}

#[test]
fn another_application_leads_to_a_page_of_the_store() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = App::new(Index::default(), Installed::default());
    app.time = crate::time::tests::some();
    // (Snow and Night are on it: nothing is missing)
    app.installed.id = "x".into();
    for (to, scr, chosen) in [("time\n", Scr::Time, 0), ("time/2", Scr::Time, 2), ("time/99", Scr::Time, 3), ("installed", Scr::Had, 0)] {
        app.led(&f, to);
        assert_eq!((app.scr(), app.time.chosen()), (scr, chosen), "{to}");
    }
}

#[test]
fn a_newer_one_is_offered_where_it_is_installed_and_put_in_its_place() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let (old, new) = ("a".repeat(40), "b".repeat(40));
    let has = Installed::parse(&format!(r#"{{"violet":1,"id":"x","changes":[{{"repo":"ann/violet-snow","commit":"{old}","name":"Snowfall","line":"It snows","part":"home"}}]}}"#));
    let mut app = App::new(Index::default(), has);
    app.paired = true;
    app.time.learn(&app.installed, 100, 100);
    app.open(&f, Scr::Had);
    let item = |commit: &str| Item { repo: "Ann/violet-snow".into(), commit: commit.into(), name: "Snowfall".into(), part: "home".into(), checked: true, ..Item::default() };
    let row = |a: &App| {
        a.page(&f, Scr::Had).put.into_iter().find_map(|p| match p.el {
            El::Row { second, trail: Trail::Pill(word, hit), .. } => Some((word, second, hit)),
            _ => None,
        })
    };
    app.learn(Index { items: vec![item(&old)], ..Index::default() });
    assert_eq!(row(&app).map(|r| (r.0, r.2)), Some(("Remove", Hit::Remove(0))));
    app.learn(Index { items: vec![item(&new)], ..Index::default() });
    let (word, second, hit) = row(&app).unwrap();
    assert_eq!((word, second.as_str()), ("Update", "There is a new one"));
    match app.act(&f, hit) {
        Some(Ask::Build { how: "update", list, .. }) => assert_eq!(list.iter().map(|r| r.commit.clone()).collect::<Vec<_>>(), [new], "the new one, in the place of the old"),
        _ => panic!("not an update"),
    }
    // taken off, it is there until the restart, and between its tap and the restart nothing else can be asked for
    app.job = Job { state: State::Restart, how: "remove".into(), about: "ann/violet-snow".into(), ..Job::default() };
    let words = |a: &App| {
        let of = |el: El| match el {
            El::Row { second, trail: Trail::None, .. } => Some(second),
            El::Key { says, .. } => Some(says.word),
            El::Arrival(arrival, _) => Some(arrival.says().word.clone()),
            _ => None,
        };
        a.page(&f, Scr::Had).put.into_iter().filter_map(|p| of(p.el)).collect::<Vec<_>>()
    };
    assert_eq!(words(&app), ["Gone after the restart", "Restart"]);
    assert!(matches!(app.act(&f, Hit::Done), Some(Ask::Restart)));
    app.job.state = State::Leaving;
    assert_eq!(words(&app), ["Gone after the restart", "Restarting"]);
    assert!(app.act(&f, Hit::Done).is_none() && app.act(&f, Hit::Remove(0)).is_none());
    // (GitHub knows a name in any case; the system writes it small)
    app.job = Job { state: State::Working, how: "update".into(), about: "Ann/Violet-Snow".into(), ..Job::default() };
    assert!(row(&app).is_none(), "on its way: no key in its row");
    app.job.state = State::Restart;
    assert_eq!(words(&app), ["Updated after the restart", "Restart"]);
}

/// Its frames for so long; SELECT_SHOTS=DIR writes the last one as `name`.
fn goes(app: &mut App, f: &Typography, fonts: &Fonts, ms: u64, name: &str) {
    let (end, mut cv) = (Instant::now() + std::time::Duration::from_millis(ms), Canvas::new(violet::W, violet::H));
    while Instant::now() < end {
        app.edit.advance(violet::frame::time());
        if let Some((field, text, keys)) = app.written() {
            field.step(text, keys);
        }
        app.draw(&mut cv, f, fonts);
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
    if let Ok(dir) = std::env::var("SELECT_SHOTS") {
        let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
        out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
    }
}
fn touched(app: &mut App, f: &Typography, x: f32, y: f32) -> Option<Ask> {
    assert!(app.touch(f, TOUCH_DOWN, x, y, 1_000).is_none());
    app.touch(f, TOUCH_UP, x, y, 2_000)
}

/// The owner, 28 December: "for closing the keyboard the animation is feeling rigid and not smooth" (canvas 907). The page makes room for the keyboard and has its place again with it,
/// on its movement: in every picture it has done as much of its way as that.
#[test]
fn the_page_one_writes_on_goes_with_the_keyboard() {
    let _look = violet::faceplate::look::hold_worn();
    let f = Typography::load();
    let mut app = yours();
    app.act(&f, Hit::Edit);
    app.open(&f, Scr::Edit);
    app.fit(&f);
    let most = app.page(&f, Scr::Edit).max();
    app.list().set(most);
    let mut now = violet::frame::time();
    violet::frame::stands_at(Some(now));
    // (as main.rs has it)
    let mut goes = |app: &mut App, pictures: usize, each: &mut dyn FnMut(&App, f32, f32)| {
        for _ in 0..pictures {
            now += std::time::Duration::from_micros(16_667);
            violet::frame::stands_at(Some(now));
            app.edit.advance(now);
            if let Some(off) = app.edit.went.take() {
                app.list().set(off);
                app.fit(&f);
            }
            each(app, app.edit.keyboard.as_ref().map_or(0.0, violet::keyboard::Keyboard::up), app.list_ref().offset());
        }
    };
    let Some(Ask::Glide(to)) = app.act(&f, Hit::Field(crate::edit::TEXT)) else { panic!("it goes somewhere") };
    app.fit(&f);
    assert!(app.edit.rides(most, to) && to > most + 20.0, "{most} {to}");
    let mut with = |app: &App, up: f32, off: f32| assert!((off - (most + (to - most) * up)).abs() < 0.1, "{off} of {most} to {to} at {up}, {}", app.edit.typing());
    goes(&mut app, 50, &mut with);
    assert_eq!(app.list_ref().offset(), to);
    app.edit.open(None);
    app.fit(&f);
    goes(&mut app, 60, &mut with);
    assert!(app.edit.keyboard.is_none() && (app.list_ref().offset() - most).abs() < 0.01);
    violet::frame::stands_at(None);
}

/// What one writes about something one made is taken as any other text, over its lines, and never gets longer than it may be.
#[test]
fn a_description_can_be_taken_and_typed_over() {
    use violet::{keyboard::Key, select::Word};
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::faceplate());
    violet::clip::own(&"softly ".repeat(80));
    let mut app = yours();
    app.act(&f, Hit::Edit);
    app.open(&f, Scr::Edit);
    app.edit.sheet.text = "Snow falls behind your tiles, slowly. It rests when the phone does, and goes on in the evening.".into();
    app.act(&f, Hit::Field(crate::edit::TEXT));
    app.fit(&f);
    let to = app.edit.reach(&f, 0.0);
    app.list().set(to);
    let runs = |app: &mut App, ms: u64| goes(app, &f, &fonts, ms, "osstore-edit");
    runs(&mut app, 700);
    // where a word of it stands on the glass
    let at = |app: &App, word: &str| {
        let page = app.page(&f, Scr::Edit);
        let (put, lines) = page.put.iter().find_map(|q| if let El::Box(_, lines, true) = &q.el { Some((q, lines)) } else { None }).unwrap();
        let n = lines.iter().position(|l| l.contains(word)).unwrap();
        (put.x + 20.0 + f.width(p::body(), &lines[n][..lines[n].find(word).unwrap()]) + 6.0, put.y - app.list_ref().shown() + 46.0 + 20.0 * n as f32)
    };
    let twice = |app: &mut App, word: &str| {
        let (x, y) = at(app, word);
        for _ in 0..2 {
            assert!(touched(app, &f, x, y).is_none());
            runs(app, 40);
        }
        runs(app, 400);
    };
    twice(&mut app, "evening");
    assert_eq!(app.edit.field.taken(app.edit.context()), "evening");
    "morning".chars().for_each(|c| app.edit.key(Key::Typed(c)));
    assert!(app.edit.sheet.text.ends_with("goes on in the morning."));
    runs(&mut app, 20);
    twice(&mut app, "tiles");
    app.edit.key(Key::Back);
    assert!(app.edit.sheet.text.starts_with("Snow falls behind your, slowly."), "{}", app.edit.sheet.text);
    // more than there is room for is put in as far as it goes; then no key adds a letter
    runs(&mut app, 20);
    twice(&mut app, "slowly");
    let (x, y) = app.edit.field.word_at(Word::Paste).unwrap();
    touched(&mut app, &f, x, y);
    assert_eq!((app.edit.sheet.text.chars().count(), app.edit.on), (400, Some(crate::edit::TEXT)));
    app.edit.key(Key::Typed('x'));
    assert_eq!(app.edit.sheet.text.chars().count(), 400);
    app.edit.key(Key::Back);
    assert_eq!(app.edit.sheet.text.chars().count(), 399);
    // from one field to the next nothing stays taken
    app.act(&f, Hit::Field(crate::edit::NAME));
    assert!(!app.edit.field.any());
}

/// The words one looks for are taken as any others. (SELECT_SHOTS=DIR writes what it looks like.)
#[test]
fn what_one_looks_for_can_be_taken_and_typed_over() {
    use violet::{keyboard::Key, select::Word};
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::faceplate());
    violet::clip::own("bright");
    let mut app = App::new(Index::default(), Installed::default());
    app.fit(&f);
    app.act(&f, Hit::Search);
    app.front.find.keyboard.stand();
    app.front.settle();
    "dark nights".chars().for_each(|c| app.typed_key(&f, Key::Typed(c)));
    let runs = |app: &mut App, ms: u64| goes(app, &f, &fonts, ms, "osstore-taken");
    let tap = |app: &mut App, x: f32, y: f32| touched(app, &f, x, y);
    runs(&mut app, 20);
    // (the field stands on the keyboard)
    let line = bar::TOP - violet::keyboard::FOOT_WAY + bar::HIGH / 2.0;
    for _ in 0..2 {
        tap(&mut app, 68.0 + 14.0, line);
        runs(&mut app, 40);
    }
    runs(&mut app, 400);
    let find = |app: &App| (app.front.find.field.taken(&app.front.find.typed).to_string(), app.front.find.typed.clone());
    assert_eq!(find(&app).0, "dark");
    let paste = app.front.find.field.word_at(Word::Paste).expect("it can be put in");
    tap(&mut app, paste.0, paste.1);
    assert_eq!((find(&app).1.as_str(), app.scr()), ("bright nights", Scr::Main));
    app.typed_key(&f, Key::Typed('!'));
    assert_eq!(find(&app).1, "bright! nights", "one writes where the caret is");
    // the cross ends it
    runs(&mut app, 20);
    tap(&mut app, 316.0, line);
    assert_eq!((find(&app).1.as_str(), app.front.find.open, app.front.whole), ("", false, false), "and there are the two keys again");
}

/// A keyboard that is on this phone while another one is in use (chosen in the keyboard's own menu) is not installed a second time: its key says "Use" and puts it on at once, with nothing said at the top edge that would take it back; and "Remove"
/// stands where it always stands, without putting it on first. The same for the words over the keys.
#[test]
fn a_keyboard_that_is_here_is_used_and_removed() {
    use violet::{faceplate::look, keyboard::boards};
    let _look = look::hold_worn();
    look::wear(look::settings_from(look::PHONE_BASE));
    let kept: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>> = Default::default();
    let of = kept.clone();
    violet::device::answers(Some(Box::new(move |line: &str| match line.split(' ').collect::<Vec<_>>()[..] {
        ["set", key, value] => { of.lock().unwrap().insert(key.into(), value.into()); "ok".into() }
        ["get", key] => of.lock().unwrap().get(key).cloned().unwrap_or_else(|| "error".into()),
        _ => "error".into(),
    })));
    let f = Typography::load();
    for (name, repo, key, value, own) in [("Round keys", "own.keys/round", "keyboard", "round", "own"), ("Liquid words", "own.words/liquid", "words", "liquid", "plain")] {
        let mut app = shop(name, &f);
        app.still = true;
        let words = |app: &mut App| { app.flow(violet::frame::time()); keys(app, &f).iter().map(|k| k.0.clone()).collect::<Vec<_>>() };
        assert_eq!(words(&mut app), ["Install", "Try"], "{name}");
        // got here, and then another one is chosen where one types
        app.wear(&f, &[ships::form(repo).unwrap()], false, false);
        assert_eq!(words(&mut app), ["On your phone", "Remove"], "{name}");
        look::put_on(key, own);
        app.worn(&f, 100);
        assert_eq!((words(&mut app), says(&app, &f)[1].as_str()), (vec!["Use".to_string(), "Remove".into()], "On your phone, not in use"), "{name}");
        // it is used
        let _ = violet::shop::worn::told();
        let Some(Ask::Wear(form, false)) = app.act(&f, Hit::Do) else { panic!("{name}: no trial, and no Mac") };
        app.wear(&f, &[form], false, true);
        assert!(look::look().is(key, value) && violet::shop::worn::told().is_none() && words(&mut app) == ["On your phone", "Remove"], "{name}");
        // and removed while it rests
        look::put_on(key, own);
        app.worn(&f, 200);
        assert_eq!(app.act(&f, Hit::Lose), None);
        assert_eq!(words(&mut app), ["Install", "Try"], "{name}");
        assert!(look::look().is(key, own) && !boards::rests(key, value));
    }
    // of nothing else two are on the phone at once
    let mut app = shop("Slim", &f);
    app.wear(&f, &[ships::form("own.control/slim").unwrap()], false, false);
    look::put_on("control", "hill");
    app.worn(&f, 300);
    app.flow(violet::frame::time());
    assert_eq!(keys(&app, &f).iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["Install", "Try"]);
    violet::device::answers(None);
    look::wear(look::Settings::default());
}

/// (The audit of 28 December: "Your Mac builds it" was "Asking your Mac" in the next picture, under a key whose word went out of focus and came back.) The line under the key goes and comes with the key's word, and nothing else of the page
/// is drawn for it.
#[test]
fn the_line_under_the_key_changes_as_its_word_does() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let film = std::env::var("LINE_FILM").ok();
    let mut s = Stage::new(&f, &fonts, |a| a.open(&f, Scr::Item(0)));
    let mut n = 0;
    let line = |s: &Stage| s.app.lines["ann/Snow"].seen().1.seen;
    let words = |s: &Stage| s.app.lines["ann/Snow"].seen().0.to_string();
    for (state, message, says) in [(State::Asked, "", "Asking your Mac"), (State::Working, "Building the apps", "Building the apps"), (State::Working, "Putting it together", "Putting it together"), (State::Restart, "", "One restart, and it is there")] {
        s.job(state, "install", "ann/Snow", 30);
        s.app.job.message = message.into();
        let (mut was, mut last, mut empty) = (words(&s), 1.0, 0);
        for _ in 0..30 {
            s.go(1);
            let (now, there) = (words(&s), line(&s));
            assert!((there - last).abs() < 0.42, "{says}: {last} to {there}");
            assert!(now == was || last < 0.3 && there < 0.5, "{was} to {now}: {last} to {there}");
            empty += usize::from(there < 0.08);
            (was, last) = (now, there);
            if let Some(dir) = &film {
                crate::shot(&s.cv, std::path::Path::new(dir), &format!("line-{n:03}"));
                n += 1;
            }
        }
        assert_eq!((was.as_str(), last), (says, 1.0));
        assert!(empty <= 2, "{says}: {empty}");
        assert!(s.cv.px[..] == s.whole().px[..], "{says}: what was drawn again is what the page is");
    }
    // a page that comes up says what is so, at once
    s.app.stack.pop();
    s.app.open(&f, Scr::Item(0));
    s.app.stands(Scr::Item(0));
    assert_eq!((words(&s).as_str(), line(&s)), ("One restart, and it is there", 1.0));
}

/// And so does the word in the corner of what is yours: it goes as it is added, and is no key any more from then on.
#[test]
fn edit_goes_with_the_key() {
    let _look = violet::faceplate::look::hold_worn();
    let (f, fonts) = (Typography::load(), Fonts::load());
    let mut s = Stage::new(&f, &fonts, |a| {
        a.job.page = Some(Default::default());
        a.sheet.name = "Snow".into();
        a.open(&f, Scr::Page);
    });
    let word = |s: &Stage| s.app.page(&f, Scr::Page).word.map(|w| (w.there, w.off));
    assert_eq!(word(&s), Some((1.0, false)));
    s.app.goes = true;
    let mut last = 1.0;
    for _ in 0..40 {
        s.go(1);
        let now = word(&s);
        assert!(now.is_none_or(|w| w.1), "nobody can edit what goes");
        let there = now.map_or(0.0, |w| w.0);
        assert!(there <= last && last - there < 0.42, "{last} {there}");
        last = there;
    }
    assert!(word(&s).is_none() && s.cv.px[..] == s.whole().px[..]);
}
