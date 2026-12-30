use super::super::tests::{ready_status, MockBio, MockState, MockSys};
use super::*;
use crate::faceplate::rooms::tests::{calm, shot};
use std::{cell::RefCell, rc::Rc};
use violet::faceplate::look;

type Phone = FingerprintApp<MockBio, MockSys>;

fn phone(ids: &[u32], labels: &str, unlock: bool) -> (Rc<RefCell<MockState>>, Phone) {
    let shared = Rc::new(RefCell::new(MockState { status: ready_status(ids), unlock, labels: labels.into(), ..MockState::default() }));
    let app = FingerprintApp::with_backends(MockBio(shared.clone()), MockSys(shared.clone()));
    (shared, app)
}
fn drawn(app: &Phone) -> Canvas {
    let mut c = Canvas::new(violet::W, violet::H);
    app.draw(&mut c, &Fonts::faceplate());
    c
}
/// Until nothing moves any more.
fn rest(app: &mut Phone) -> Canvas {
    let mut c = drawn(app);
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(12));
        app.tick();
        c = drawn(app);
        if !app.moving() {
            break;
        }
    }
    c
}
fn touch(app: &mut Phone, want: Act) {
    let sheet = app.sheet();
    let (n, i) = (0..sheet.put.len()).flat_map(|n| (0..8).map(move |i| (n, i))).find(|(n, i)| sheet.act(*n, *i) == Some(&want)).unwrap_or_else(|| panic!("{want:?} stands there"));
    let [x, y, w, h] = sheet.put[n].piece.spots(sheet.put[n].h)[i].at;
    let at = (((x + w / 2.0) * fp::SCALE) as i32, ((sheet.put[n].y + y + h / 2.0 - app.pages.off()) * fp::SCALE) as i32);
    app.touch(TOUCH_DOWN, at.0, at.1, 0);
    app.touch(TOUCH_UP, at.0, at.1, 0);
    app.tick();
}
/// The fingers that are listed, each with whether it is the one that was just recognised.
fn fingers(app: &Phone) -> Vec<(String, bool)> {
    app.sheet().put.into_iter().filter_map(|q| if let Piece::Row(r) = q.piece { r.key.starts_with("finger").then_some((r.name, r.lit)) } else { None }).collect()
}

#[test]
fn a_finger_is_added_named_and_removed() {
    let _held = look::hold_worn();
    for dark in [false, true] {
        calm(dark);
        let name = |n: &str| format!("lock-{n}{}", if dark { "-dark" } else { "" });
        // without a passcode it says what is missing, and leads there
        let (_, mut app) = phone(&[], "", false);
        app.enter(false);
        shot(&drawn(&app), &name("no-passcode"));
        touch(&mut app, Act::Passcode("set"));
        assert_eq!(app.pending_passcode, Some("set"));
        let (_, mut gone) = phone(&[], "", false);
        gone.status.ready = false;
        shot(&drawn(&gone), &name("no-sensor"));

        let (shared, mut app) = phone(&[1, 2], "1\tRight thumb\n2\tLeft thumb\n", true);
        app.enter(true);
        app.sees = Sees { usb_here: true, usb_on: false, usb_unsaved: false };
        shot(&drawn(&app), &name("full"));
        assert_eq!(fingers(&app), [("Right thumb".into(), false), ("Left thumb".into(), false)]);
        // one is recognised while the page is open: its row is dark for a moment
        shared.borrow_mut().status = BioStatus { op_status: "match".into(), last_id: 2, event_seq: 5, ..ready_status(&[1, 2]) };
        app.last_poll = Instant::now() - Duration::from_secs(1);
        shot(&rest(&mut app), &name("recognised"));
        assert!(fingers(&app)[1].1 && !fingers(&app)[0].1);
        // the switches
        touch(&mut app, Act::Unlock);
        assert!(!app.unlock_enabled && !shared.borrow().unlock);
        touch(&mut app, Act::Unlock);
        assert!(app.unlock_enabled);
        touch(&mut app, Act::Usb(true));
        assert_eq!(app.wants.take(), Some(Action::Usb(true)), "the cable is the menu's to open");

        // a new one: the finger fills
        touch(&mut app, Act::Add);
        assert_eq!((app.screen.clone(), app.pages.take_slide()), (Screen::Enroll, Some(true)));
        shot(&drawn(&app), &name("add"));
        shared.borrow_mut().status = BioStatus { svc_state: "enrolling".into(), enrol_steps: 4, enrol_rem: 4, op_status: "progress".into(), event_seq: 6, ..ready_status(&[1, 2]) };
        app.last_poll = Instant::now() - Duration::from_secs(1);
        shot(&rest(&mut app), &name("add-half"));
        assert!(matches!(&app.enroll_pieces()[0], Piece::Scene { picture: Picture::Finger(share), name, .. } if name == "Again" && *share == 0.5));
        shared.borrow_mut().status = BioStatus { op_status: "done".into(), last_id: 3, event_seq: 7, ..ready_status(&[1, 2, 3]) };
        app.last_poll = Instant::now() - Duration::from_secs(1);
        shot(&rest(&mut app), &name("added"));
        assert_eq!((app.enroll_done, app.finger_name(3).as_str()), (Some(3), "Finger 1"));
        // which one it is is one touch, and it stands there with that name
        touch(&mut app, Act::Called("Right index"));
        assert_eq!((app.screen.clone(), app.pages.take_slide(), app.finger_name(3).as_str()), (Screen::Main, Some(false), "Right index"));
        assert!(shared.borrow().labels.contains("3\tRight index"), "it is kept");

        // it has a page, and over that the one on which it gets another name
        touch(&mut app, Act::Open(1));
        assert_eq!((app.screen.clone(), app.pages.take_slide(), app.sheet().name.as_str()), (Screen::Detail(1), Some(true), "Right thumb"));
        shot(&rest(&mut app), &name("finger"));
        touch(&mut app, Act::Rename);
        assert_eq!((app.screen.clone(), app.depth()), (Screen::Rename(1), 2));
        shot(&rest(&mut app), &name("rename"));
        touch_clear(&mut app);
        assert!(app.rename_text.is_empty());
        app.hardware_key(Key::Go);
        assert_eq!(app.screen, Screen::Rename(1), "no name is none");
        for c in "Left index".chars() {
            app.hardware_key(Key::Typed(c));
        }
        app.hardware_key(Key::Go);
        app.tick();
        assert_eq!((app.screen.clone(), app.sheet().name.as_str(), app.pages.over()), (Screen::Detail(1), "Left index", true));
        // drawn away from the left edge it is the page under it, and no slide is left over
        touch(&mut app, Act::Rename);
        app.left();
        assert_eq!((app.screen.clone(), app.pages.take_slide()), (Screen::Detail(1), None));

        // removing asks first
        rest(&mut app);
        touch(&mut app, Act::AskRemove);
        assert!(app.pages.asks() && app.status.ids.len() == 3);
        shot(&rest(&mut app), &name("remove"));
        app.follow(Did::Yes);
        assert!(shared.borrow().cmds.contains(&"delete 1".to_string()) && app.opened.is_none() && app.screen == Screen::Main);
    }
    look::wear(look::Settings::default());
}

/// "Clear" stands at the right of the field.
fn touch_clear(app: &mut Phone) {
    let q = app.sheet().put.iter().map(|q| (q.y, q.h)).last().unwrap();
    let at = (640, ((q.0 + q.1 / 2.0) * fp::SCALE) as i32);
    app.touch(TOUCH_DOWN, at.0, at.1, 0);
    app.touch(TOUCH_UP, at.0, at.1, 0);
    app.tick();
}

/// The keyboard of this page has its own time (28 December: nobody gave it that, and a menu of it stood still as it opened): its menu comes and goes, and a held space bar leads the caret and writes nothing.
#[test]
fn the_keyboard_of_a_name_moves_by_itself() {
    let _look = look::hold_worn();
    look::wear(look::settings_from(look::PHONE_BASE));
    let (_, mut app) = phone(&[1], "1:Thumb", true);
    app.names(1, "Left thumb".into());
    rest(&mut app);
    let goes = |app: &mut Phone, ms: u64| { let end = Instant::now() + Duration::from_millis(ms); while Instant::now() < end { app.tick(); std::thread::sleep(Duration::from_millis(8)); } };
    let px = |v: f32| (v * fp::SCALE) as i32;
    app.touch(TOUCH_DOWN, px(322.0), px(764.0), 0);
    app.touch(TOUCH_UP, px(322.0), px(764.0), 0);
    goes(&mut app, 700);
    assert!(app.keyboard.reaches_over());
    app.touch(TOUCH_DOWN, px(60.0), px(200.0 + violet::keyboard::BELOW), 0);
    app.touch(TOUCH_UP, px(60.0), px(200.0 + violet::keyboard::BELOW), 0);
    goes(&mut app, 700);
    drawn(&app);
    assert!(!app.keyboard.reaches_over() && app.rename_text == "Left thumb");
    let (x, y) = (180.0, violet::keyboard::TOP as f32 / fp::SCALE + 211.0);
    app.touch(TOUCH_DOWN, px(x), px(y), 0);
    goes(&mut app, 650);
    app.touch(TOUCH_MOVE, px(x - 60.0), px(y), 0);
    goes(&mut app, 60);
    app.touch(TOUCH_UP, px(x - 60.0), px(y), 0);
    goes(&mut app, 300);
    assert!(app.field.at(&app.rename_text) < 7 && app.rename_text == "Left thumb", "{} {:?}", app.field.at(&app.rename_text), app.rename_text);
    look::wear(look::Settings::default());
}
