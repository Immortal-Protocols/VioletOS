//! What came from a place goes back to that place (runtime/open/places.rs), as the phone's applications ask for each other: Home by a sign
//! that was touched, the phone's top edge by a pull, a word or a message, Display by the right side, one application by another.
//!
//! The owner, 25 December: "when you pull down the agent from the top and exit the agent from there … then it should also go back to that
//! when you exit. I don't want it to close to the right side edge. But when I access the agent via the right side and open it to that, then
//! it should also close to that."
use crate::open::app_motion::Tile;
use crate::open::places::{Comes, Place, Spot, Under, Way};
use crate::world::*;

const SETTINGS: Tile = Tile { x: 24, y: 776, w: 332, h: 332 };
/// Home's key for Violet, at its foot: not among the signs in its list.
const KEY: Tile = Tile { x: 24, y: 1452, w: 560, h: 104 };

struct Phone {
    w: World,
    home: usize,
    edge: usize,
}

/// A phone as it is a moment after its start: Home in front, the top edge running behind it, and Home's list of its signs written.
fn phone() -> Phone {
    let edge = include_str!("../../../apps/open/topedge/manifest.txt");
    let mut w = World::boot(Image::new().app("topedge", edge).app("bitchat", "").app("tides", ""));
    let home = w.rt.home.unwrap();
    let edge = w.start("/apps/topedge", None).unwrap();
    let mut p = Phone { w, home, edge };
    p.signs("/apps/settings 24 776 332 332\n/apps/bitchat 364 -500 332 332\n");
    p
}

impl Phone {
    /// Home writes where its signs stand (as something comes in front of it).
    fn signs(&mut self, list: &str) {
        let file = self.w.rt.fs.writable("/tmp/.home-tiles", true, true, 0).unwrap();
        file.extend_from_slice(format!("ground 0xffffffff\ncorner 46\n{list}").as_bytes());
    }
    /// `by` opens something. Which application is in front then.
    fn opens(&mut self, by: usize, what: &str) -> usize {
        assert_eq!(self.w.app(by).sys(&format!("open {what}")), "ok", "{what}");
        self.w.settle();
        self.w.rt.foreground.unwrap()
    }
    fn way(&self, i: usize) -> Way {
        self.w.rt.way_of(i)
    }
    /// The way it goes, and then it is left: Home is there again.
    fn leaves(&mut self, i: usize) -> Way {
        let way = self.way(i);
        assert_eq!(self.w.app(i).sys("home"), "ok");
        self.w.settle();
        assert_eq!(self.w.rt.foreground, self.w.rt.home);
        way
    }
}

#[test]
fn violet_goes_back_to_where_she_came_from() {
    let mut p = phone();
    // pulled down out of the top edge, or a touch on her word there
    let (home, edge) = (p.home, p.edge);
    let violet = p.opens(edge, "/apps/agent");
    assert_eq!(p.leaves(violet), Way::Up, "from the top, up");
    // out of the right side: a swipe in from there, or the power key
    assert_eq!(p.w.rt.agent_from_the_side(), violet);
    assert_eq!(p.leaves(violet), Way::Side, "from the side, to the side");
    // out of Home's own key for her, and into it
    assert_eq!(p.opens(home, "/apps/agent 24 1452 560 104"), violet);
    assert_eq!(p.leaves(violet), Way::Sign(KEY), "from the key, into the key");
    // and one after the other in any order: each visit is its own
    p.opens(edge, "/apps/agent");
    assert_eq!(p.leaves(violet), Way::Up);
    p.opens(home, "/apps/agent");
    assert_eq!(p.leaves(violet), Way::Up, "Home did not say where: up, where her word is");
    p.w.rt.agent_from_the_side();
    assert_eq!(p.leaves(violet), Way::Side);
    // whoever has "At the side" from the OS Store: as it was until version 22 (27 December)
    p.w.rt.places.side.stays = true;
    p.opens(home, "/apps/agent");
    assert_eq!(p.leaves(violet), Way::Side);
    p.opens(edge, "/apps/agent");
    assert_eq!(p.leaves(violet), Way::Up);
}

/// Her drop at the power key: only where she was called there, until her page was in front or she has stopped; or, for whoever wants it so, whenever she listens. (27 December: "the right side agent button doesn't liquid enter screens
/// unless you pull on it or activate it via the power button".)
#[test]
fn her_drop_stands_at_the_power_key_only_where_she_was_called_there() {
    let mut s = crate::open::places::Side::default();
    // called from the top, the thumb, Home, an application
    assert!((0..100).all(|_| !s.stands(true, false)));
    // the key is held: it stands there as long as she listens
    s.calls();
    assert!((0..100).all(|_| s.stands(true, false)));
    // she has stopped, and is called from somewhere else again
    assert!(!s.stands(false, false) && !s.stands(true, false));
    // her page was in front: going on behind another application she has her word at the top
    s.calls();
    assert!(s.stands(true, false) && !s.stands(true, true) && !s.stands(true, false));
    s.stays = true;
    assert!(s.stands(true, false) && s.stands(true, true) && s.stands(true, false) && !s.stands(false, false));
}

/// Held by a finger from below and let go short of leaving, over Home: she goes back over the glass, and the runtime puts her page there when the
/// black covers all of it again (device.rs `lip_tick`). It reckons that by itself, Display draws it: her page is never there before the black is,
/// nor long after.
#[test]
fn her_page_is_put_there_when_the_black_covers_the_glass_again() {
    use crate::display::ui::Droplet;
    use crate::open::app_motion::Lip;
    const REFRESH: f32 = 1.0 / 60.0;
    for p in [0.1f32, 0.3, 0.5, 0.7, 0.8, 0.86] {
        for v in [-1.5f32, 0.0, 0.7, 2.0, 5.0] {
            let mut d = Droplet::new();
            d.track(p - 1.0, true);
            d.track_back(v, false);
            let at = Lip::back_after(p, v, 0.865).unwrap() + REFRESH;
            let (mut t, mut whole) = (0.0, None);
            while t <= at + 0.1 {
                // (since when it is, and stays: let go downward it opens once more)
                whole = if d.whole() { whole.or(Some(t)) } else { None };
                d.step(REFRESH);
                t += REFRESH;
            }
            let whole = whole.expect("it covers the glass");
            assert!(whole <= at + 1e-3 && at - whole < 0.07, "let go at {p}, {v} a second: black after {whole} s, her page after {at} s");
        }
    }
}

/// Out of the right side the edge hears of her as she begins to come, in the words it knows, and what it has not read by the time she is in front is
/// said once. (That she falls silent there on hearing it is apps/open/topedge's own test.)
#[test]
fn the_edge_hears_of_her_as_she_begins_to_come() {
    let mut news = crate::open::toplayer::News::default();
    news.add("front /apps/home".into());
    news.add(crate::open::places::she_comes());
    assert_eq!(news.take(), "front /apps/agent\n", "before she is started");
    news.add(crate::open::places::she_comes());
    // topedge.rs `top_front`, once she is in front
    news.add(String::from("front ") + crate::open::places::VIOLET);
    assert_eq!(news.take(), "front /apps/agent\n");
}

#[test]
fn what_a_message_at_the_top_leads_to_goes_up_again() {
    let mut p = phone();
    let (home, edge) = (p.home, p.edge);
    // a message of an application, and a tile of what is pulled down: the edge opens it itself
    let chat = p.opens(edge, "/apps/bitchat");
    assert_eq!(p.leaves(chat), Way::Up);
    let settings = p.opens(edge, "/apps/settings");
    assert_eq!(p.leaves(settings), Way::Up, "though Home has a sign for it");
    // the key of a message is answered to who said it, and that opens something: it comes from there all the same
    let violet = p.w.start("/apps/agent", None).unwrap();
    assert_eq!(p.w.app(violet).sys("top say built {\"t\":\"Tide Table is ready\"}"), "ok");
    assert_eq!(p.w.app(edge).sys("top tell built key"), "ok");
    let tides = p.opens(violet, "/apps/tides");
    assert_eq!(p.leaves(tides), Way::Up);
    // once: what she opens after that is her own doing
    p.opens(violet, "/apps/tides");
    assert_eq!(p.leaves(tides), Way::Middle, "opened by another application, and Home has no sign for it");
    // pushed away it leads nowhere, and long after it was answered neither
    p.w.app(violet).sys("top say built {\"t\":\"Tide Table is ready\"}");
    p.w.app(edge).sys("top tell built away");
    p.opens(violet, "/apps/tides");
    assert_eq!(p.leaves(tides), Way::Middle);
    p.w.app(edge).sys("top tell built key");
    p.w.advance_secs(3);
    p.opens(violet, "/apps/tides");
    assert_eq!(p.leaves(tides), Way::Middle);
    // from its sign on Home it goes into that, whatever it did before
    p.opens(home, "/apps/settings 24 776 332 332");
    assert_eq!(p.leaves(settings), Way::Sign(SETTINGS));
}

#[test]
fn a_place_is_remembered_for_a_visit_and_forgotten_at_home() {
    let mut p = phone();
    // (with "At the side": else she goes up from anywhere but there, and one would not see where she came from)
    p.w.rt.places.side.stays = true;
    let edge = p.edge;
    let violet = p.opens(edge, "/apps/agent");
    // she leads on to Settings
    let settings = p.opens(violet, "/apps/settings");
    assert_eq!(p.way(settings), Way::Sign(SETTINGS), "opened by another application: as it always was");
    assert_eq!(p.way(violet), Way::Up, "she still came from there");
    // she steps aside to look at it and comes back by herself: still the same visit
    p.opens(violet, "/apps/agent");
    assert_eq!((p.w.rt.foreground, p.way(violet)), (Some(violet), Way::Up));
    // another application brings her: to the right side, as it always was
    p.opens(violet, "/apps/settings");
    p.opens(settings, "/apps/agent");
    assert_eq!(p.way(violet), Way::Side);
    // opened from the top while she is in front changes nothing
    p.opens(edge, "/apps/agent");
    assert_eq!(p.way(violet), Way::Side);
    // Home is there: every visit is over, also of what was left behind another
    let chat = p.opens(edge, "/apps/bitchat");
    p.opens(edge, "/apps/settings");
    assert_eq!((p.way(chat), p.leaves(settings)), (Way::Up, Way::Up));
    assert_eq!((p.way(chat), p.way(violet), p.way(settings)), (Way::Middle, Way::Side, Way::Sign(SETTINGS)));
    let pid = p.w.app(chat).pid();
    assert_eq!(p.w.rt.places.from(pid), Place::Other);
}

#[test]
fn a_place_that_is_not_there_any_more_is_as_if_there_was_none() {
    let mut p = phone();
    let home = p.home;
    // its sign moved meanwhile (another size, another order): into where it is now
    let settings = p.opens(home, "/apps/settings 24 776 332 332");
    p.signs("/apps/settings 364 96 332 332\n");
    assert_eq!(p.leaves(settings), Way::Sign(Tile { x: 364, y: 96, ..SETTINGS }));
    // Home's list has none, but it stood there when it was touched
    p.opens(home, "/apps/settings 24 776 332 332");
    p.signs("");
    assert_eq!(p.leaves(settings), Way::Sign(SETTINGS));
    // scrolled away: the middle, and for Violet up into the top edge (to the right side with "At the side")
    let chat = p.opens(home, "/apps/bitchat 364 -300 332 332");
    assert_eq!(p.leaves(chat), Way::Middle);
    for (stays, way) in [(false, Way::Up), (true, Way::Side)] {
        p.w.rt.places.side.stays = stays;
        let violet = p.opens(home, "/apps/agent 24 1590 560 104");
        assert_eq!(p.leaves(violet), way);
    }
}

/// The phone an app stands in on My Violet's page, and a row lower down on it.
const PHONE: Spot = Spot { tile: Tile { x: 188, y: 212, w: 344, h: 764 }, corner: 37, edge: 9 };
const ROW: Spot = Spot { tile: Tile { x: 16, y: 1100, w: 688, h: 120 }, corner: 46, edge: 0 };

/// My Violet in front, as Home opened it, with the manifest it has.
fn my_violet() -> (Phone, usize) {
    // Exercise the optional picture permission without adding it to the shipping app.
    let mine = "tmp: .faceplate-mine .faceplate-open .app-picture\n";
    let edge = include_str!("../../../apps/open/topedge/manifest.txt");
    let mut w = World::boot(Image::new().app("topedge", edge).app("myviolet", mine).app("tides", "").app("music", "tmp: .faceplate-open\n").app("plain", "").file("/apps/.home", b"tides\tTides\nmusic\tMusic\nplain\tPlain\nmyviolet\tMy Violet\n"));
    let home = w.rt.home.unwrap();
    let edge = w.start("/apps/topedge", None).unwrap();
    let mut p = Phone { w, home, edge };
    p.signs("/apps/tides 24 776 332 332\n/apps/myviolet 364 776 332 332\n");
    let mine = p.opens(home, "/apps/myviolet 364 776 332 332");
    (p, mine)
}

/// The owner, 26 December: "to open you just click on the phone basically, and when you exit the app again you don't go to Home but back to that
/// screen."
#[test]
fn an_app_opened_out_of_a_page_goes_back_onto_that_page() {
    let (mut p, mine) = my_violet();
    let of = p.w.app(mine).pid();
    let from = |p: &mut Phone, by: usize, what: &str| {
        let said = p.w.app(by).sys(&format!("open-here {what}"));
        p.w.settle();
        (said, p.w.rt.foreground.unwrap())
    };
    let leaves = |p: &mut Phone, i: usize| {
        assert_eq!(p.w.app(i).sys("home"), "ok");
        p.w.settle();
        p.w.rt.foreground.unwrap()
    };
    let (said, tides) = from(&mut p, mine, "tides 188 212 344 764 37 9");
    assert_eq!((said.as_str(), p.way(tides)), ("ok", Way::Page { of, at: PHONE }), "though Home has a sign for it");
    assert_eq!((leaves(&mut p, tides), p.w.rt.foreground != p.w.rt.home), (mine, true));
    // as often as one likes, out of any place; each time it is that place
    assert_eq!(from(&mut p, mine, "tides 16 1100 688 120 46 0").1, tides);
    assert_eq!((p.way(tides), leaves(&mut p, tides)), (Way::Page { of, at: ROW }, mine));
    // My Violet itself goes where it came from
    assert_eq!(p.leaves(mine), Way::Sign(Tile { x: 364, y: 776, w: 332, h: 332 }));
    // and from its own sign on Home the app goes back into that
    let home = p.home;
    p.opens(home, "/apps/tides 24 776 332 332");
    assert_eq!(p.leaves(tides), Way::Sign(SETTINGS));
}

/// A key of an application leads to Violet, whom Home's list does not have: she comes out of that key and goes back into it, and that page is in front again. (27 December, the owner, of
/// a key in Settings: "it opens the agent glitchy". It went Home first, and she was opened from there.)
#[test]
fn violet_goes_back_into_the_key_that_led_to_her() {
    let settings = include_str!("../../../apps/open/settings/manifest.txt");
    let store = include_str!("../../../apps/open/store/manifest.txt");
    let edge = include_str!("../../../apps/open/topedge/manifest.txt");
    let mut w = World::boot(Image::new().app("topedge", edge).app("settings", settings).app("store", store).file("/apps/.home", b"settings\tSettings\nstore\tApp Store\n"));
    let home = w.rt.home.unwrap();
    let edge = w.start("/apps/topedge", None).unwrap();
    let mut p = Phone { w, home, edge };
    p.signs("/apps/settings 24 776 332 332\n/apps/store 364 776 332 332\n");
    const ADD: Spot = Spot { tile: Tile { x: 152, y: 1452, w: 544, h: 112 }, corner: 56, edge: 0 };
    for from in ["settings", "store"] {
        let by = p.opens(home, &format!("/apps/{from}"));
        let of = p.w.app(by).pid();
        assert_eq!(p.w.app(by).sys("open-here agent 152 1452 544 112 56 0"), "ok", "{from}");
        p.w.settle();
        let violet = p.w.rt.foreground.unwrap();
        assert_eq!(p.way(violet), Way::Page { of, at: ADD }, "{from}");
        assert_eq!(p.w.app(violet).sys("home"), "ok");
        p.w.settle();
        assert_eq!(p.w.rt.foreground, Some(by), "{from} is there again, and not Home");
        // (and from anywhere else she goes where she always did)
        p.opens(p.edge, "/apps/agent");
        assert_eq!(p.leaves(violet), Way::Up);
    }
}

/// She is asked for something: what she drew last is another page. Nothing of her is seen before she has taken what she was asked for and drawn a frame since, wherever she is opened
/// from; and nobody waits for that longer than a moment.
#[test]
fn she_comes_when_she_has_drawn_what_she_is_asked_for() {
    const MS: u64 = 1_000_000;
    for from in [Place::Page { of: 7, at: ROW }, Place::Sign(KEY), Place::Other] {
        let mut u = Under::asked(7, from, 100 * MS);
        assert_eq!(u.over, 7, "what was in front stays on the glass");
        assert_eq!(u.drew(true), Comes::Waits, "a frame from before she heard of it");
        assert_eq!((u.frame(false, false), u.frame(true, true)), (Comes::Waits, Comes::Waits), "the edge has nothing to do with it");
        assert_eq!(u.drew(false), Comes::Opens(from));
        let (due, what) = u.due();
        assert_eq!(what, Comes::Opens(from));
        assert!((200 * MS..=400 * MS).contains(&(due - 100 * MS)), "{due}");
    }
    // out of the top edge she comes as its black says, whatever she draws
    let mut u = Under::new(7, 0);
    assert_eq!((u.drew(false), u.frame(true, false), u.drew(false), u.frame(true, true)), (Comes::Waits, Comes::Waits, Comes::Waits, Comes::Now));
}

#[test]
fn a_page_that_is_gone_is_none_to_go_back_onto() {
    let (mut p, mine) = my_violet();
    assert_eq!(p.w.app(mine).sys("open-here tides 188 212 344 764 37 9"), "ok");
    p.w.settle();
    let tides = p.w.rt.foreground.unwrap();
    p.w.rt.end(mine, 0);
    p.w.settle();
    assert_eq!(p.leaves(tides), Way::Sign(SETTINGS), "its sign on Home, as any other");
    // Home was there in between, however it came: that visit is over
    let (mut p, mine) = my_violet();
    p.w.app(mine).sys("open-here tides 188 212 344 764 37 9");
    p.w.settle();
    let tides = p.w.rt.foreground.unwrap();
    p.w.front(None);
    p.opens(p.home, "/apps/tides");
    assert_eq!(p.leaves(tides), Way::Sign(SETTINGS));
}

/// One that came out of a page and wants Home to open something for it: that is said by going home, and Home has to be there to hear it.
#[test]
fn what_an_app_wants_of_home_reaches_home() {
    let (mut p, mine) = my_violet();
    p.w.app(mine).sys("open-here music 16 1100 688 120 46 0");
    p.w.settle();
    let music = p.w.rt.foreground.unwrap();
    assert_eq!(p.w.app(music).write_file("/tmp/.faceplate-open", b"tides"), Ok(()));
    p.w.app(music).sys("home");
    p.w.settle();
    assert_eq!(p.w.rt.foreground, p.w.rt.home);
}

/// It gives nobody more than it had: who may leave word for Home may ask for this, for what Home lists, while a person looks at it.
#[test]
fn only_who_may_have_home_open_something_opens_out_of_its_page() {
    let (mut p, mine) = my_violet();
    let ask = |p: &mut Phone, i: usize, what: &str| p.w.app(i).sys(&format!("open-here {what}"));
    // (a manifest without that name, and one it installed itself, whatever it says)
    let plain = p.opens(p.home, "/apps/plain");
    assert_eq!(ask(&mut p, plain, "tides 0 0 100 100 10 0"), "error not allowed");
    p.w.install("made", "tmp: .faceplate-open\n");
    let made = p.opens(p.home, "/apps/made");
    assert_eq!(ask(&mut p, made, "tides 0 0 100 100 10 0"), "error not allowed");
    // behind another one, and on a place that is none
    assert_eq!(ask(&mut p, mine, "tides 0 0 100 100 10 0"), "error not allowed", "it is not in front");
    p.opens(p.home, "/apps/myviolet");
    for what in ["tides", "tides 0 0 100", "tides 0 0 100 100", "tides 0 0 0 100 10 0", "tides 700 0 100 100 10 0", "tides 0 0 100 100 51 0", "tides 0 0 100 100 -1 0", "tides 0 0 100 100 10 41", "tides 0 0 100 100 10 0 5"] {
        assert!(ask(&mut p, mine, what).starts_with("error usage"), "{what}");
    }
    for what in ["nothing", "../bin/sh", "topedge", ".home", "home"] {
        assert_eq!(ask(&mut p, mine, &format!("{what} 0 0 100 100 10 0")), "error not allowed", "{what}");
    }
    assert_eq!(p.w.rt.foreground, Some(mine));
    // (and it cannot open anything by itself, as before)
    assert_eq!(p.w.app(mine).sys("open /apps/tides"), "error not allowed (needs system)");
}

/// My Violet shows an app as it looked last. It is no way to look at what somebody does: only My Violet may ask, only for an app a person put on this
/// phone, and never for one of the image.
#[test]
fn my_violet_sees_what_somebodys_own_apps_look_like_and_nothing_else() {
    let (mut p, mine) = my_violet();
    const FILE: &str = "/tmp/.app-picture";
    let ask = |p: &mut Phone, i: usize, what: &str| p.w.app(i).sys(&format!("picture {what}"));
    p.w.install("made", "tmp: .app-picture .faceplate-open\n");
    assert_eq!(ask(&mut p, mine, "made"), "error it does not run");
    let made = p.opens(p.home, "/apps/made");
    p.opens(p.home, "/apps/myviolet");
    assert_eq!(ask(&mut p, mine, "made"), "error it has drawn nothing");
    p.opens(p.home, "/apps/made");
    p.w.present(made, 0xff33_6699);
    // (it may not ask itself, nor for others, whatever its manifest says)
    for what in ["made", "tides", "myviolet"] {
        assert_eq!(ask(&mut p, made, what), "error not allowed", "{what}");
    }
    assert_eq!(ask(&mut p, mine, "made"), "error not allowed", "My Violet is not in front");
    p.opens(p.home, "/apps/myviolet");
    assert_eq!(ask(&mut p, mine, "made"), "ok 360 800");
    let mut reads = p.w.app(mine);
    let (file, mut picture) = (reads.open(FILE, 0).unwrap(), Vec::new());
    while let Some(part) = reads.read(file, 32_768).ok().filter(|part| !part.is_empty()) {
        picture.extend(part);
    }
    reads.close(file).unwrap();
    assert!(picture.len() == 360 * 800 * 4 && picture.chunks(4).all(|c| c == 0xff33_6699u32.to_le_bytes()), "{}", picture.len());
    assert!(p.w.app(made).read_file(FILE).is_err() && p.w.app(p.home).read_file(FILE).is_err(), "it is nobody else's to read");
    assert_eq!(p.w.app(mine).unlink(FILE).map(|_| ()), Ok(()));
    // the image's own, which run and have drawn: never, and no file is left
    let tides = p.opens(p.home, "/apps/tides");
    p.w.present(tides, 0xff11_2233);
    p.opens(p.home, "/apps/myviolet");
    for what in ["tides", "home", "topedge", "myviolet"] {
        assert_eq!(ask(&mut p, mine, what), "error not allowed", "{what}");
    }
    assert!(p.w.app(mine).read_file(FILE).is_err());
    for what in ["", "made x", "../tides"] {
        assert!(ask(&mut p, mine, what).starts_with("error"), "{what}");
    }
    // one of the image without that name in its manifest
    let plain = p.opens(p.home, "/apps/plain");
    assert_eq!(ask(&mut p, plain, "made"), "error not allowed");
}

/// My Violet shows every version of what somebody made, and has no network: the App Store leaves it what it knows of them. The two of them reach that and
/// nobody else does, whatever its manifest says; and My Violet's own copy of it is nobody else's either.
#[test]
fn what_the_store_knows_of_ones_own_apps_reaches_my_violet_alone() {
    const LEFT: &str = "/tmp/.faceplate-mine.known";
    const KEPT: &str = "/data/myviolet/known";
    let manifest = |of: &str| match of {
        "store" => include_str!("../../../apps/open/store/manifest.txt"),
        _ => include_str!("../../../apps/open/myviolet/manifest.txt"),
    };
    let mut w = World::boot(Image::new().app("store", manifest("store")).app("myviolet", manifest("myviolet")).app("tides", ""));
    let home = w.rt.home.unwrap();
    w.install("made", "tmp: .faceplate-mine\n");
    let mut p = Phone { edge: home, w, home };
    let [store, mine, tides, made] = ["store", "myviolet", "tides", "made"].map(|n| p.opens(home, &format!("/apps/{n}")));
    let known = b"app\tdead-west\t2026-12-22\nrelease\t0.5\t1798203720\t803\t1\tRedder sand.\n";
    // (as it is written: beside it, and then it takes its place)
    p.w.app(store).write_file(&format!("{LEFT}.new"), known).unwrap();
    p.w.app(store).rename(&format!("{LEFT}.new"), LEFT).unwrap();
    assert_eq!(p.w.app(mine).read_file(LEFT).as_deref(), Ok(&known[..]));
    p.w.app(mine).mkdir("/data/myviolet").unwrap();
    p.w.app(mine).write_file(KEPT, known).unwrap();
    assert_eq!(p.w.app(mine).read_file(KEPT).as_deref(), Ok(&known[..]));
    for other in [tides, made] {
        assert!(p.w.app(other).read_file(LEFT).is_err() && p.w.app(other).write_file(LEFT, b"x").is_err());
        assert!(p.w.app(other).read_file(KEPT).is_err());
    }
    assert!(p.w.app(store).read_file(KEPT).is_err(), "what My Violet keeps does not go out again");
}

/// Violet, called out of the top edge, is put on the glass when its black lies over all of it: what was there stays until then.
#[test]
fn violet_is_under_the_edges_black_until_nobody_sees_her_come() {
    // it runs down over the glass, frame by frame, and covers it
    let mut u = Under::new(100, 0);
    for _ in 0..20 {
        assert_eq!(u.frame(true, false), Comes::Waits);
    }
    assert_eq!(u.frame(true, true), Comes::Now);
    // taken away before that (it never quite came down): she is there at once, not Home once more
    let mut u = Under::new(100, 0);
    u.frame(true, false);
    assert_eq!(u.frame(false, false), Comes::Now);
    // the control center, of which a tile led to her, goes up: there is no black to wait for, and she comes out of the edge as any other
    assert_eq!(Under::new(100, 0).frame(false, false), Comes::Falls);
    // and nothing is waited for for ever: neither a first frame nor the last
    let mut u = Under::new(100, 5_000_000_000);
    let (at, what) = u.due();
    assert!((5_050_000_000..5_200_000_000).contains(&at) && what == Comes::Falls);
    u.frame(true, false);
    let (at, what) = u.due();
    assert!((5_800_000_000..6_500_000_000).contains(&at) && what == Comes::Now);
}
