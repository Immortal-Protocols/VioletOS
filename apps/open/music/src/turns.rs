//! The screens of Music that move: one that arrives or leaves (from the right, or the player from the bottom), or one that a finger has: a page drawn back
//! by its left edge, the player pulled down by its top. Both screens are pictures then, and each is drawn again only when what it shows is another; so a picture
//! of a movement is mostly put together from two that are there. The one under the screen in view is drawn before a finger wants it, while nothing moves.
use crate::{
    faceplate::{Music, Scene},
    kit,
    ui::{PlaylistKind, View},
};
use std::time::Instant;
use violet::{
    faceplate::{spring::Glide, SCALE},
    shop::ready::Ready,
    Canvas,
};

/// Where the moving one stands (device px from its place), from the right or from below, arriving or leaving, and the screen it came from.
struct Slide {
    pos: Glide,
    from_right: bool,
    opening: bool,
    from: View,
}

pub struct Turns {
    /// The screen in view as a picture, and what it shows, as long as it moves.
    pane: Canvas,
    print: Option<u64>,
    /// The one that is under it, as a picture.
    under: Canvas,
    ready: Ready<u64>,
    /// The one that the arriving one moves over, or that leaves.
    shot: Canvas,
    sliding: Option<Slide>,
    /// The screen shown last.
    shown: Option<View>,
}

/// How deep a screen lies: going deeper arrives from the right, the player from the bottom; leaving retraces it.
fn depth(v: &View) -> u8 {
    match v {
        View::Stations => 0,
        View::Playlist(PlaylistKind::Genre(_)) => 1,
        View::Playlist(_) => 2,
        View::Generate => 3,
        View::NowPlaying => 4,
    }
}

impl Turns {
    pub fn new() -> Turns {
        let new = || Canvas::new(violet::W, violet::H);
        Turns { pane: new(), print: None, under: new(), ready: Ready::default(), shot: new(), sliding: None, shown: None }
    }
    /// One arrives or leaves by itself.
    pub fn sliding(&self) -> bool {
        self.sliding.is_some()
    }
    /// How far the one that arrives or leaves stands from its place (device px).
    #[cfg(test)]
    pub fn at(&self) -> Option<f32> {
        self.sliding.as_ref().map(|s| s.pos.value)
    }
    /// The look may be another, or an older one of Music's was seen: nothing that was drawn counts.
    pub fn forget(&mut self) {
        self.print = None;
        self.ready.gone();
    }
    /// The screens are not these any more (the look Music had before): none is on its way.
    pub fn leave(&mut self) {
        (self.sliding, self.shown) = (None, None);
        self.forget();
    }

    /// The picture of `now` on `frame`, the glass: of `s`, the screen in view, over `below`, the one under it. False: none moves, and the screen is drawn as it stands.
    pub fn picture(&mut self, face: &mut Music, s: &Scene, below: &Scene, frame: &mut Canvas, now: Instant) -> bool {
        if let Some(before) = self.shown.replace(s.view.clone()).filter(|before| before != s.view) {
            self.turns(face, s.view, before, frame, now);
        }
        // (a finger takes a screen that is still on its way in: that waits for it where it is)
        if let Some(sl) = self.sliding.take_if(|sl| sl.opening && face.takes(sl.from_right)) {
            face.takes_at(sl.pos.value);
        }
        // (what a finger has is where that was at this picture's own moment)
        face.led(now);
        let carried = face.carried().filter(|_| self.sliding.is_none());
        if self.sliding.is_none() && carried.is_none() {
            self.print = None;
            return false;
        }
        let print = face.looks(s);
        if self.print != Some(print) {
            face.draw(&mut self.pane, s);
            self.print = Some(print);
        }
        match &mut self.sliding {
            Some(sl) => {
                sl.pos.advance(now);
                let (under, pane) = if sl.opening { (&self.shot, &self.pane) } else { (&self.pane, &self.shot) };
                kit::slide(frame, &under.px, &pane.px, sl.pos.value, sl.from_right);
                if !sl.pos.moving() {
                    frame.copy_rows(&self.pane, 0, violet::H as i32);
                    self.sliding = None;
                }
            }
            None => {
                let (off, from_right) = carried.unwrap_or_default();
                self.ready.whole(&mut self.under, face.looks_under(below, from_right), |cv| face.draw_under(cv, below, from_right));
                kit::slide(frame, &self.under.px, &self.pane.px, off * SCALE, from_right);
            }
        }
        true
    }

    /// Another screen is in view than the one shown last.
    fn turns(&mut self, face: &mut Music, view: &View, before: View, frame: &Canvas, now: Instant) {
        let from_right = !(*view == View::NowPlaying || before == View::NowPlaying);
        let opening = depth(view) > depth(&before);
        let far = if from_right { frame.w } else { frame.h } as f32;
        let thrown = face.take_thrown().filter(|_| !opening);
        match self.sliding.as_mut().filter(|sl| sl.from == *view && sl.from_right == from_right) {
            // sent back while it still moves: the same movement turns, with the speed it has; the
            // screen that was drawn live becomes the picture
            Some(sl) => {
                std::mem::swap(&mut self.shot, &mut self.pane);
                (sl.opening, sl.from) = (!sl.opening, before);
                if sl.opening { sl.pos.to(0., true, 0., now) } else { sl.pos.leave(far, 0., now) }
            }
            None => {
                // the picture of what was shown: the screen alone if a finger carried it
                if self.print.is_some() && self.sliding.is_none() { std::mem::swap(&mut self.shot, &mut self.pane) } else { self.shot.copy_rows(frame, 0, frame.h as i32) }
                let mut pos = Glide::at(if opening { far } else { thrown.map_or(0., |go| go.at.clamp(0., far)) });
                // the player thrown shut, or a page drawn back and let go, leaves from where it was
                // seen last, at the hand's speed; it goes over the glass's edge at a pace, and is gone there
                match thrown {
                    _ if opening => pos.to(0., true, 0., now),
                    Some(go) => pos.leave(far, go.speed * SCALE, go.since),
                    None => pos.leave(far, 0., now),
                }
                self.sliding = Some(Slide { pos, from_right, opening, from: before });
            }
        }
        self.print = None;
    }

    /// While nothing moves: a part of the screen under the one in view, so that a finger that draws that back, or down, need not wait for it. True: there may be
    /// more of it to draw.
    pub fn ahead(&mut self, face: &mut Music, s: &Scene, below: &Scene) -> bool {
        if matches!(s.view, View::Stations) || self.shown.as_ref() != Some(s.view) || self.sliding.is_some() || face.touched() || face.carried().is_some() {
            return false;
        }
        let deeper = *s.view != View::NowPlaying;
        self.ready.more(&mut self.under, face.looks_under(below, deeper), |cv| face.draw_under(cv, below, deeper))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{faceplate::Action, library::Track, player::BANDS, sync::LinkMode};
    use std::collections::HashSet;
    use violet::{
        device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
        faceplate::{
            look::{settings_from, wear, PHONE_BASE},
            swiped::{but_not_from, comes_back, from_anywhere, goes_back, Page},
        },
    };

    fn library() -> Vec<Track> {
        let (mut tracks, mut local) = (Vec::new(), Default::default());
        crate::synth::include(&mut tracks, &mut local);
        tracks
    }
    fn scene<'a>(view: &'a View, tracks: &'a [Track], filtered: &'a [usize], playing: bool) -> Scene<'a> {
        static OFFLINE: LinkMode = LinkMode::Offline;
        static EMPTY: std::sync::OnceLock<HashSet<String>> = std::sync::OnceLock::new();
        Scene {
            view,
            tracks,
            filtered,
            local_ids: EMPTY.get_or_init(Default::default),
            current: (playing || *view == View::NowPlaying).then(|| &tracks[1]),
            downloading_id: None,
            playing,
            pos_ms: 0,
            bands: [0.2; BANDS],
            level: 0.3,
            volume: 12,
            output: None,
            link: &OFFLINE,
            sync_msg: "",
            mac_status: "",
            gen_mode: 0,
            gen_station: 10,
            gen_length: 0,
            gen_count: 5,
            gen_picker: None,
        }
    }

    /// Music with a screen open over another, as its loop runs it (violet::faceplate::swiped). `down`: it is the player, which is pulled down: for it what is across for the
    /// finger of these tests is down.
    struct Runs {
        face: Music,
        turns: Turns,
        tracks: Vec<Track>,
        views: Vec<View>,
        filtered: Vec<usize>,
        cv: Canvas,
        dirty: bool,
        down: bool,
        playing: bool,
    }
    impl Runs {
        fn new(views: &[View], playing: bool) -> Runs {
            let down = views.last() == Some(&View::NowPlaying);
            let mut face = Music::new();
            (1..views.len() - usize::from(down)).for_each(|_| face.deeper());
            let mut p = Runs { face, turns: Turns::new(), tracks: library(), views: views.to_vec(), filtered: vec![0, 1, 2, 3], cv: Canvas::new(violet::W, violet::H), dirty: true, down, playing };
            p.look(Instant::now());
            p.with(|p, s, below| while p.turns.ahead(&mut p.face, s, below) {});
            p
        }
        fn with<R>(&mut self, f: impl FnOnce(&mut Runs, &Scene, &Scene) -> R) -> R {
            let (tracks, filtered, views) = (self.tracks.clone(), self.filtered.clone(), self.views.clone());
            let front = views.last().unwrap();
            let under = views.iter().nth_back(1).unwrap_or(&View::Stations);
            f(self, &scene(front, &tracks, &filtered, self.playing), &scene(under, &tracks, &filtered, self.playing))
        }
        fn look(&mut self, now: Instant) {
            self.with(|p, s, below| {
                if !p.turns.picture(&mut p.face, s, below, &mut p.cv, now) {
                    p.face.draw(&mut p.cv, s);
                }
            });
            self.dirty = false;
        }
        fn does(&mut self, asked: Vec<Action>) {
            for a in asked {
                self.views.pop();
                match a {
                    Action::Back => self.face.back(),
                    Action::ClosePlayer => self.face.rest(),
                    a => panic!("{a:?}"),
                }
            }
        }
    }
    impl Page for Runs {
        fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, _: Instant) {
            let (x, y) = if self.down { (y, x) } else { (x, y) };
            self.face.stamp = t_us;
            let asked = self.with(|p, s, _| p.face.touch(kind, x, y, s));
            self.does(asked);
            self.dirty = true;
        }
        fn picture(&mut self, now: Instant) -> Option<f32> {
            self.face.tick();
            if self.wants() {
                self.look(now);
            }
            self.turns.at().or(self.face.carried().map(|c| c.0 * SCALE))
        }
        fn wants(&self) -> bool {
            self.dirty || self.turns.sliding() || self.face.animating()
        }
        fn glass(&self) -> &Canvas {
            &self.cv
        }
        fn whole(&mut self) -> Canvas {
            let mut c = Canvas::new(violet::W, violet::H);
            self.with(|p, s, _| p.face.draw(&mut c, s));
            c
        }
        /// (the drawings boil, and a ring turns)
        fn lives(&self) -> usize {
            9_000
        }
    }

    fn tape() -> View {
        View::Playlist(PlaylistKind::Tape("Lo-Fi Hip-Hop".into(), "Field tape".into()))
    }
    fn genre() -> View {
        View::Playlist(PlaylistKind::Genre("Lo-Fi Hip-Hop".into()))
    }

    /// 27 December: a page goes with the finger as even as the pictures come, rests where it rests and is drawn no more meanwhile, goes on as it went when it is let go, is
    /// gone soon, and nothing of it is seen after that; and so does the player, down. (SWIPES=DIR: as pictures.)
    #[test]
    fn a_page_goes_with_the_finger_as_even_as_the_pictures_come() {
        let _look = crate::kit::tests::wearing();
        for (look, more) in [("phone", PHONE_BASE), ("faceplate", &[])] {
            wear(settings_from(more));
            for (name, views) in [("genre", vec![View::Stations, genre()]), ("tape", vec![View::Stations, genre(), tape()]), ("generate", vec![View::Stations, View::Generate])] {
                let name = format!("music-{look}-{name}");
                goes_back(|| Runs::new(&views, false), &name, 6.0, 420.0);
                comes_back(|| Runs::new(&views, false), &format!("{name}-stays"), 6.0, 420.0);
            }
            let player = || Runs::new(&[View::Stations, genre(), View::NowPlaying], false);
            comes_back(player, &format!("music-{look}-player-stays"), 60.0, 200.0);
        }
        wear(settings_from(&[]));
    }

    /// A page goes back from anywhere on it, from a row or a key as from between two (27 December, the owner: "universally in place"); not from the player, where the tape, the volume and
    /// what plays are pushed sideways. And a finger that goes across a row of the list opens nothing.
    #[test]
    fn a_page_goes_back_from_anywhere() {
        let _look = crate::kit::tests::wearing();
        for (look, more) in [("phone", PHONE_BASE), ("faceplate", &[])] {
            wear(settings_from(more));
            for (name, views) in [("genre", vec![View::Stations, genre()]), ("tape", vec![View::Stations, genre(), tape()]), ("generate", vec![View::Stations, View::Generate])] {
                from_anywhere(|| Runs::new(&views, true), &format!("music-{look}-{name}"), &[(6.0, 420.0), (100.0, 170.0), (150.0, 350.0), (200.0, 740.0)]);
            }
            // (a row of the tape: let go of when the finger is across, played when it is not)
            for by in [-45.0, 0.0] {
                let mut p = Runs::new(&[View::Stations, genre(), tape()], false);
                let y = if look == "phone" { 440.0 } else { 260.0 };
                for i in 0..=10u64 {
                    let kind = if i == 0 { TOUCH_DOWN } else if i == 10 { TOUCH_UP } else { TOUCH_MOVE };
                    p.face.stamp = 1_000 + 16_000 * i;
                    let x = 120.0 + by * i as f32 / 10.0;
                    let asked = p.with(|p, s, _| p.face.touch(kind, (x * SCALE) as i32, (y * SCALE) as i32, s));
                    assert_eq!(asked.len(), usize::from(by == 0.0 && i == 10), "{look}, by {by}: {asked:?}");
                }
            }
        }
        wear(settings_from(PHONE_BASE));
        let player = || Player(Runs::new(&[View::Stations, genre(), View::NowPlaying], false));
        but_not_from(player, "music-player", &[(120.0, 380.0), (120.0, 655.0), (120.0, 760.0)]);
        wear(settings_from(&[]));
    }

    /// The player, whose finger goes across.
    struct Player(Runs);
    impl Page for Player {
        fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, _: Instant) {
            self.0.face.stamp = t_us;
            self.0.with(|p, s, _| p.face.touch(kind, x, y, s));
            self.0.dirty = true;
        }
        fn picture(&mut self, now: Instant) -> Option<f32> {
            self.0.picture(now)
        }
        fn wants(&self) -> bool {
            self.0.wants()
        }
        fn glass(&self) -> &Canvas {
            self.0.glass()
        }
        fn whole(&mut self) -> Canvas {
            self.0.whole()
        }
    }

    /// Pulled past half its way the player goes, from where it is seen, and is over the glass's foot soon.
    #[test]
    fn the_player_pulled_down_is_gone_soon() {
        let _look = crate::kit::tests::wearing();
        wear(settings_from(PHONE_BASE));
        let mut p = Runs::new(&[View::Stations, View::NowPlaying], true);
        let (t0, us) = (Instant::now(), violet::faceplate::back::touch_time(Instant::now()));
        let at = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        p.touch(TOUCH_DOWN, 120, 400, us, at(0));
        // (it sets off, and then goes on at a thousand points a second)
        let y = |i: u64| 120 + (1..=i as i32).map(|k| (2 * k).min(16)).sum::<i32>();
        let mut was = 0.0;
        for i in 1..=60u64 {
            p.touch(TOUCH_MOVE, y(i), 400, us + 8_000 * i, at(8 * i));
            if i % 2 == 0 {
                violet::frame::stands_at(Some(at(8 * i)));
                let x = p.picture(at(8 * i)).unwrap_or(0.0);
                // (at this pace it takes up more at once of what it is behind as it begins)
                assert!(x >= was && x - was < 32.0 + 14.0, "{was} to {x}");
                was = x;
            }
        }
        assert!(was > 800.0, "{was}");
        p.touch(TOUCH_UP, y(61), 400, us + 8_000 * 61, at(488));
        assert_eq!(p.views.len(), 1);
        let mut n = 0;
        while let Some(x) = { violet::frame::stands_at(Some(at(496 + 16 * n))); p.picture(at(496 + 16 * n)) } {
            assert!(x > was && n < 18, "picture {n}: {was} to {x}");
            (was, n) = (x, n + 1);
        }
        violet::frame::stands_at(None);
        let whole = p.whole();
        assert!(p.cv.px[..violet::W * 400] == whole.px[..violet::W * 400], "and nothing of it is seen");
        wear(settings_from(&[]));
    }

    /// The screen under the one in view is drawn before anybody touches it, a part a turn, and is the one that going back finds; the one in view lives on as it did.
    #[test]
    fn the_screen_under_it_is_there_before_a_finger_wants_it() {
        let _look = crate::kit::tests::wearing();
        wear(settings_from(PHONE_BASE));
        let mut p = Runs::new(&[View::Stations, genre()], false);
        p.turns.forget();
        let lived = p.face.wait();
        let n = p.with(|p, s, below| (0..40).take_while(|_| p.turns.ahead(&mut p.face, s, below)).count());
        assert_eq!((n, p.face.wait().is_some()), (8, lived.is_some()));
        let there = p.turns.under.px.to_vec();
        p.does(vec![Action::Back]);
        let other = p.whole().px.iter().zip(&there).filter(|(a, b)| a != b).count();
        assert!(other < 9_000, "{other}");
    }

    /// What a page drawn back by a finger costs: `cargo test --release -p music -- --ignored what_a_swipe_costs --nocapture`
    #[test]
    #[ignore]
    fn what_a_swipe_costs() {
        let _look = crate::kit::tests::wearing();
        wear(settings_from(PHONE_BASE));
        for (name, views, playing) in [("genre", vec![View::Stations, genre()], false), ("tape", vec![View::Stations, genre(), tape()], true), ("player", vec![View::Stations, View::NowPlaying], true)] {
            let mut p = Runs::new(&views, playing);
            let mut c = Canvas::new(violet::W, violet::H);
            let mut ms = |p: &mut Runs, what: &dyn Fn(&mut Runs, &mut Canvas, &Scene, &Scene)| {
                p.with(|p, s, below| {
                    (0..3).for_each(|_| what(p, &mut c, s, below));
                    let t = Instant::now();
                    (0..20).for_each(|_| what(p, &mut c, s, below));
                    t.elapsed().as_secs_f64() * 1000.0 / 20.0
                })
            };
            let page = ms(&mut p, &|p, c, s, _| p.face.draw(c, s));
            let under = ms(&mut p, &|p, c, _, below| p.face.draw_under(c, below, name != "player"));
            for i in 0..5 {
                let (kind, far) = if i == 0 { (TOUCH_DOWN, 0) } else { (TOUCH_MOVE, 40 * i) };
                let from = if p.down { 120 } else { 12 };
                p.touch(kind, from + far, 840, 1 + 16_000 * i as u64, Instant::now());
            }
            let both = ms(&mut p, &|p, c, s, below| assert!(p.turns.picture(&mut p.face, s, below, c, Instant::now())));
            println!("{name:>7}: the page {page:.2} ms, the one under it {under:.2} ms, a picture under the finger {both:.2} ms");
        }
    }
}
