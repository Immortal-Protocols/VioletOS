//! A chat is thrown away as everything is on this phone that one slides away (violet::faceplate::taken; 821 of the canvas): its row goes under the edge of the glass, which keeps it for seven
//! seconds; touched, or pulled out of there, it is back. Her pages are black, so the edge is a step lighter on them.
//!
//! (27 December, late, the owner of what was here: a white key that grew in the room beside the row, and a word at the top edge with Undo. "753, a chat is thrown away: I didn't like that.
//! We worked on an interaction design where, when you throw something away, it gets saved on the liquid edge … that's what I want to use here too.")
//!
//! What cannot go gives a little and comes back: a build that goes on, what waits for an answer, the chat in which she is at work. To the right a finger is the page's, which it swipes back.
//!
//! **A chat is not lost before it is thrown away for good.** As long as the edge keeps it, it is in the phone's file as well (`Chats::thrown`): whoever closes her in the middle of it finds it in
//! the list again. For good is when the seven seconds are over (another one that is thrown away meanwhile lies over it, and both have those anew), and when one leaves the page. Then it is written down for the Mac, by every identifier it had
//! (`chats::Gone`); then the file loses it; and then the Mac is told (`tell_gone`), which lets go of what was said in it.
use super::*;
use fp::taken::Did;

/// What a row is known by while it is on its way.
pub fn id_of(hit: &Hit) -> usize {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match hit {
        Hit::Chat(id) => id.hash(&mut h),
        Hit::Build(n) => n.hash(&mut h),
        _ => "offer".hash(&mut h),
    }
    h.finish() as usize
}

impl View {
    /// One picture on for the rows that are pushed. (What became of them is done by the next pass of the loop, `step_slip`.)
    pub(super) fn slips(&self, now: Instant) {
        match self.taken.borrow_mut().advance_at(now) {
            Did::Nothing => {}
            did => self.became.borrow_mut().push(did),
        }
    }
}

impl Agent {
    /// A finger comes down on what the edge keeps: it is that one's until it lifts.
    pub(super) fn slip_grabs(&mut self, x: i32, y: i32, t_us: u64) -> bool {
        let v = &mut self.composer.view;
        v.page == Page::Chats && !v.pulled() && v.taken.get_mut().grabs(x, y, t_us)
    }
    /// It comes down on something in the list, or beside it.
    pub(super) fn slip_down(&mut self, on: Option<&Target>, x: i32, y: i32, t_us: u64) {
        let row = on.filter(|t| self.composer.view.page == Page::Chats && matches!(t.hit, Hit::Chat(_) | Hit::Build(_) | Hit::Offer));
        let goes = row.is_some_and(|t| matches!(&t.hit, Hit::Chat(id) if *id != self.chat.conversation || !talk::busy(self)));
        let row = row.map(|t| (id_of(&t.hit), fp::bounds(t.at.0, t.at.1 + GAP / 2., t.at.2, ROW_2)));
        let taken = self.composer.view.taken.get_mut();
        taken.begin(row, x, y, t_us);
        if !goes {
            taken.stays();
        }
    }
    /// It goes on. True: a row goes with it, and nobody else has it.
    pub(super) fn slip_move(&mut self, finger: &super::Finger, x: i32, y: i32, t_us: u64) -> bool {
        let v = &mut self.composer.view;
        if v.page != Page::Chats || finger.keys || finger.rolling {
            return false;
        }
        let taken = v.taken.get_mut();
        let rested = !taken.animating();
        let has = taken.follow(x, y, t_us);
        if has {
            v.no_pull();
        }
        // (while it rested nothing was drawn)
        self.dirty |= has && rested;
        has
    }
    /// It lifts. True: it had a row.
    pub(super) fn slip_up(&mut self, t_us: u64) -> bool {
        let v = &mut self.composer.view;
        let Some(at) = v.finger.as_ref().map(|f| f.last) else { return false };
        let had = v.taken.get_mut().release(fp::px(at.0), fp::px(at.1), t_us);
        self.dirty |= had;
        had
    }

    /// Once a pass of the loop: what became of a row in the last pictures is done.
    pub(super) fn step_slip(&mut self) {
        let v = &mut self.composer.view;
        let moves = v.taken.get_mut().animating();
        // (one that has come to rest is not drawn again and again)
        self.dirty |= v.slipped.replace(moves) && !moves;
        let here = v.page == Page::Chats && self.focused;
        for did in std::mem::take(v.became.get_mut()) {
            self.dirty = true;
            match did {
                Did::Takes(id) => self.throws(id),
                Did::Brings => self.chats.bring(),
                Did::Gone => self.oldest_is_gone(),
                Did::Nothing => {}
            }
        }
        if !here && !(self.composer.view.taken.get_mut().is_empty() && self.chats.thrown.is_empty()) {
            // (the page is left, or she is: what is on its way out is gone, and all of it is decided)
            let gone = self.composer.view.taken.get_mut().leaves();
            gone.into_iter().for_each(|id| self.throws(id));
            self.composer.view.taken.get_mut().clear();
            while !self.chats.thrown.is_empty() {
                self.oldest_is_gone();
            }
        }
    }
    fn throws(&mut self, id: usize) {
        let had = self.chats.thrown.len();
        let mut all = std::iter::once(&self.chat.conversation).chain(self.chats.list.iter().map(|c| &c.id));
        if let Some(chat) = all.find(|chat| id_of(&Hit::Chat((*chat).clone())) == id).cloned() {
            self.throw_away(&chat);
        }
        // (a new chat could not be written down, and this one goes on: it is there)
        if self.chats.thrown.len() == had {
            self.composer.view.taken.get_mut().drops(id);
        }
    }
    /// The chat is out of the list, and can be had back.
    pub(crate) fn throw_away(&mut self, id: &str) {
        // (the one that goes on ends first, and is one of the others then. The oldest of them does not make room for one that goes)
        let mut oldest = None;
        if self.chat.conversation == id {
            oldest = self.chats.list.get(crate::chats::MOST - 1).cloned();
            self.new_conversation();
        }
        if let Some(at) = self.chats.list.iter().position(|c| c.id == id) {
            self.chats.throw(at);
            if let Some(oldest) = oldest {
                self.chats.list.push(oldest);
                self.save_chats();
            }
        }
        self.dirty = true;
    }
    /// Nobody can have the oldest of them back any more. (First it is written down for the Mac, then it goes out of the file: whatever happens between the two, it is not gone here and kept there.)
    fn oldest_is_gone(&mut self) {
        if self.chats.thrown.is_empty() {
            return;
        }
        let (_, kept) = self.chats.thrown.remove(0);
        self.gone.add(&kept);
        self.told_gone = None;
        self.save_chats();
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::{
        draw as page,
        tests::{picture, sent, shown, with_mac, Hand},
    };
    use super::*;
    use fp::back::touch_time;

    const PICTURE: Duration = Duration::from_micros(16_667);

    fn chats(scene: &str) -> Hand {
        let mut h = Hand::new(shown(scene, &Typography::load()).0);
        h.look();
        h
    }
    fn id(n: usize) -> Hit {
        Hit::Chat(format!("{n:032x}"))
    }
    /// How long a picture takes while a finger has a row, as the main loop draws it.
    pub fn costs() -> Duration {
        let mut h = chats("chats-down");
        let (x, y) = h.middle_of(&id(6));
        h.lands(x + 80., y);
        let mut took = Vec::new();
        for n in 0..40 {
            h.a.touch_move(fp::px(x + 70. - n as f32), fp::px(y), touch_time(h.now) + 12_000);
            h.now += PICTURE;
            violet::frame::stands_at(Some(h.now));
            h.a.step_pages_at(h.now);
            let at = Instant::now();
            if std::mem::take(&mut h.a.dirty) || parts(&h.a, &mut h.cv, &h.f, h.now).is_none() {
                page(&h.a, &mut h.cv, &h.f, h.now);
            }
            took.push(at.elapsed());
        }
        violet::frame::stands_at(None);
        took[4..].iter().sum::<Duration>() / (took.len() - 4) as u32
    }
    impl Hand {
        /// So many pictures, as the loop makes them.
        fn runs(&mut self, frames: usize, mut look: impl FnMut(&Hand)) {
            for _ in 0..frames {
                self.now += PICTURE;
                violet::frame::stands_at(Some(self.now));
                self.a.step_pages_at(self.now);
                page(&self.a, &mut self.cv, &self.f, self.now);
                look(self);
            }
        }
        fn lands(&mut self, x: f32, y: f32) {
            self.runs(1, |_| {});
            self.a.touch_down(fp::px(x), fp::px(y), touch_time(self.now), &self.f);
        }
        /// A finger comes down there, goes through these places beside it, a picture for each, and lifts.
        fn slides(&mut self, x: f32, y: f32, by: &[f32], mut look: impl FnMut(&Hand)) {
            self.lands(x, y);
            for dx in by {
                self.a.touch_move(fp::px(x + dx), fp::px(y + 1.), touch_time(self.now) + 12_000);
                self.runs(1, &mut look);
            }
            assert!(self.a.touch_up(touch_time(self.now) + 3_000), "a push presses nothing");
        }
        fn pushes(&mut self, hit: &Hit, by: &[f32]) {
            let (x, y, _, high) = self.a.composer.view.target(hit).unwrap_or_else(|| panic!("{hit:?} is not there"));
            self.slides(x + 290., y + high / 2., by, |_| {});
        }
        /// Its row is pushed far enough and let go of, and the others have closed up.
        fn throws(&mut self, hit: &Hit) {
            self.pushes(hit, &FAR);
            self.runs(60, |_| {});
        }
        fn y(&self, hit: &Hit) -> Option<f32> {
            self.a.composer.view.target(hit).map(|t| t.1)
        }
        fn has(&self, hit: &Hit) -> bool {
            matches!(hit, Hit::Chat(id) if self.a.chats.find(id).is_some())
        }
        /// It keeps its chats, and what the Mac is to forget, in files of its own.
        fn keeps(&mut self, name: &str) -> [String; 2] {
            let files = ["chats", "gone"].map(|what| std::env::temp_dir().join(format!("agent-slip-{}-{name}-{what}", std::process::id())).display().to_string());
            files.iter().for_each(|f| drop(std::fs::remove_file(f)));
            self.a.saved.pairing = Some([5; 16]);
            self.a.chats.path = Some(files[0].clone());
            self.a.gone = crate::chats::Gone::load(&files[1]);
            self.a.save_chats();
            files
        }
        /// What a phone that is switched on now would read out of the first of them.
        fn file(&self) -> Vec<crate::chats::Kept> {
            crate::chats::Chats::load(self.a.chats.path.as_ref().unwrap(), &self.a.saved.screenshot_pairing().unwrap()).list
        }
    }
    /// (the clock is everybody's again)
    struct Stands;
    impl Drop for Stands {
        fn drop(&mut self) {
            violet::frame::stands_at(None);
        }
    }
    const FAR: [f32; 12] = [-6., -14., -30., -50., -70., -90., -108., -120., -130., -136., -140., -142.];

    /// Its row goes under the edge, the ones under it come up as one, those over it stand still, and it is out of the list; touched, or pulled out of there, it is where it was, to the bit.
    #[test]
    fn a_chat_goes_under_the_edge_and_comes_back_out_of_it() {
        let (_look, _stands) = (studio(), Stands);
        for pull in [false, true] {
            let mut h = chats("chats-down");
            h.runs(2, |_| {});
            let (chat, over, under) = (id(6), id(7), [id(5), id(4), id(3)]);
            let (was, before) = (h.cv.px.to_vec(), h.a.chats.list.clone());
            let (to, stood, stands) = (h.y(&chat).unwrap(), h.y(&over), under.clone().map(|u| h.y(&u).unwrap()));
            h.pushes(&chat, &FAR);
            let (mut n, mut ways) = (0, Vec::new());
            h.runs(66, |h| {
                if n % 3 == 0 && !pull {
                    picture(&h.cv, &format!("film-slip-{:02}", n / 3));
                }
                n += 1;
                assert_eq!(h.y(&over), stood, "what stands over it stays");
                let now = under.clone().map(|u| h.y(&u).unwrap());
                assert!(now.iter().zip(&stands).all(|(a, b)| ((a - b) - (now[0] - stands[0])).abs() < 0.01), "they are one block: {now:?}");
                ways.push(now[0]);
            });
            assert!(ways.windows(2).all(|w| (0.0..9.0).contains(&(w[0] - w[1]))) && (ways[65] - to).abs() < 0.01, "one way, calmly: {ways:?}");
            assert!(!h.has(&chat) && h.a.chats.list.len() == before.len() - 1 && h.y(&chat).is_none());
            let y = to + GAP / 2. + ROW_2 / 2.;
            assert_eq!(h.cv.get(4, fp::px(y + 14.)) & 0xff_ffff, 0, "the edge has it, as black as everywhere");
            if pull {
                h.slides(16., y, &[8., 20., 40., 70., 100., 130., 160., 180., 190.], |_| {});
            } else {
                h.slides(16., y, &[1.], |_| {});
            }
            let mut n = 0;
            h.runs(80, |h| {
                if n % 3 == 0 && pull {
                    picture(&h.cv, &format!("film-slip-back-{:02}", n / 3));
                }
                n += 1;
            });
            assert!(h.a.chats.list == before && h.a.chats.thrown.is_empty() && h.a.composer.view.taken.borrow().is_empty());
            assert!(h.cv.px[..] == was[..], "it is where it was ({pull})");
            assert_eq!(scene(&h.a), Scene::Chats, "and nothing was opened");
        }
    }

    /// Let go early it comes back; to the right the page goes, not the row; a tap still opens it.
    #[test]
    fn a_push_that_ends_early_is_nothing() {
        let (_look, _stands) = (studio(), Stands);
        let mut h = chats("chats-down");
        h.runs(2, |_| {});
        let was = h.cv.px.to_vec();
        h.pushes(&id(6), &[-14., -40., -60., -70., -72., -72., -72., -72., -72.]);
        h.runs(50, |_| {});
        assert!(h.cv.px[..] == was[..] && h.has(&id(6)) && scene(&h.a) == Scene::Chats);
        let (x, y) = h.middle_of(&id(6));
        h.slides(x - 100., y, &[4., 14., 40., 90., 140., 200.], |_| {});
        h.runs(60, |_| {});
        assert_eq!(scene(&h.a), Scene::Talk);
        violet::frame::stands_at(None);
        let mut h = chats("chats-down");
        h.tap(id(6));
        assert_eq!(scene(&h.a), Scene::Old(format!("{:032x}", 6)));
    }

    /// What goes on cannot be thrown away: its row gives a little and comes back. The chat one is in can, and a new one begins; the last one that goes leaves the list empty, with words that say so
    /// and come as it goes.
    #[test]
    fn a_build_that_goes_on_gives_and_stays_and_ones_own_chat_can_go() {
        let (_look, _stands) = (studio(), Stands);
        let mut h = chats("chats");
        h.runs(2, |_| {});
        for hit in [Hit::Build(7), Hit::Offer] {
            let at = h.y(&hit);
            h.pushes(&hit, &FAR);
            let there = h.cv.get(1, fp::px(at.unwrap() + 40.)) & 0xff;
            assert!((BOX & 0xff..KEY & 0xff).contains(&there), "{hit:?}: its row is at the glass, and the edge does not come to meet it: {there:x}");
            h.runs(60, |_| {});
            assert!(h.y(&hit) == at && scene(&h.a) == Scene::Chats && h.a.composer.view.taken.borrow().is_empty(), "{hit:?}");
        }
        violet::frame::stands_at(None);
        let (mut h, ..) = with_mac();
        h.a.say_line(true, "Why is my battery low?".into());
        h.a.say_line(false, "Maps was open.".into());
        let own = h.a.chat.conversation.clone();
        h.a.composer.view.go(Page::Chats);
        h.look();
        h.throws(&Hit::Chat(own.clone()));
        assert!(h.a.lines.is_empty() && h.a.chat.conversation != own && h.a.chats.list.is_empty());
        picture(&h.cv, "slip-last");
        // and it comes back as a chat from before
        let row = LISTS + LABELED + ROW_2 / 2.;
        h.slides(16., row, &[1.], |_| {});
        h.runs(80, |_| {});
        assert!(h.a.chats.find(&own).is_some_and(|c| c.lines.len() == 2) && h.y(&Hit::Chat(own)).is_some());
        // with as many before it as are kept, none of them is lost over it
        violet::frame::stands_at(None);
        let (mut h, ..) = with_mac();
        let files = h.keeps("twenty");
        (1..=20).for_each(|n| h.a.chats.keep(&format!("{n:032x}"), "A chat", n, &[(true, "Hello".into())]));
        h.a.say_line(true, "Why is my battery low?".into());
        let (own, others) = (h.a.chat.conversation.clone(), h.a.chats.list.clone());
        h.a.composer.view.go(Page::Chats);
        h.look();
        h.throws(&Hit::Chat(own.clone()));
        assert!(h.a.chats.list == others && h.file().len() == 21 && h.file()[0].id == own);
        files.iter().for_each(|f| drop(std::fs::remove_file(f)));
    }

    /// As long as it can be had back it is in the phone's file. It is gone for good, there and for the Mac, after seven seconds, and when one leaves the page or
    /// her; one that was taken back is no news for anybody.
    #[test]
    fn a_chat_is_not_lost_before_it_is_thrown_away_for_good() {
        let (_look, _stands) = (studio(), Stands);
        type Ends = fn(&mut Hand);
        let ends: [(&str, Ends); 3] = [
            ("seven seconds", |h| h.runs(400, |_| {})),
            ("the page is left", |h| {
                h.a.chosen(Hit::Back);
                h.runs(2, |_| {});
            }),
            ("she is left", |h| {
                h.a.focused = false;
                h.runs(1, |_| {});
            }),
        ];
        for (n, (how, ends)) in ends.into_iter().enumerate() {
            violet::frame::stands_at(None);
            let mut h = chats("chats-down");
            let files = h.keeps(&n.to_string());
            let (all, gone) = (h.a.chats.list.clone(), format!("{:032x}", 6));
            h.throws(&id(6));
            assert!(!h.has(&id(6)) && h.file() == all && h.a.gone.ids.is_empty(), "{how}: until then it is there for whoever comes back");
            ends(&mut h);
            assert!(h.file().iter().all(|c| c.id != gone), "{how}: then it is not");
            assert_eq!(crate::chats::Gone::load(&files[1]).ids, [gone], "{how}: and the Mac is to know");
            files.iter().for_each(|f| drop(std::fs::remove_file(f)));
        }
        // another one is thrown away: both can be had back, the last one first, and until then both are in the file, each in its place; seven seconds after the last of them both are gone
        for back in [2, 1, 0] {
            violet::frame::stands_at(None);
            let mut h = chats("chats-down");
            let files = h.keeps(&format!("two-{back}"));
            h.runs(2, |_| {});
            let all = h.a.chats.list.clone();
            h.throws(&id(6));
            h.throws(&id(5));
            assert!(!h.has(&id(6)) && !h.has(&id(5)) && h.file() == all && h.a.gone.ids.is_empty());
            // (where the first one was the second one was, too)
            for n in 0..back {
                let y = h.y(&id(4)).unwrap() + GAP / 2. + ROW_2 / 2.;
                h.slides(16., y - if n == 0 { 0. } else { ROW_2 + GAP }, &[1.], |_| {});
                h.runs(80, |_| {});
                assert!(h.has(&id(5)) && h.has(&id(6)) == (n == 1) && h.file() == all, "touch {n}");
            }
            assert!(back < 2 || h.a.chats.list == all, "all of them stand where they stood");
            h.runs(480, |_| {});
            let gone: Vec<String> = [6, 5].iter().take(2 - back).map(|n| format!("{n:032x}")).collect();
            assert_eq!(h.a.gone.ids, gone);
            assert!(h.file().len() == all.len() - gone.len() && h.a.composer.view.taken.borrow().is_empty());
            files.iter().for_each(|f| drop(std::fs::remove_file(f)));
        }
        // one that is still on its way out when one leaves is thrown away as well
        violet::frame::stands_at(None);
        let mut h = chats("chats-down");
        let files = h.keeps("on-its-way");
        h.pushes(&id(6), &FAR);
        h.runs(4, |_| {});
        h.a.focused = false;
        h.runs(1, |_| {});
        assert!(!h.has(&id(6)) && h.a.gone.ids.len() == 1 && h.a.composer.view.taken.borrow().is_empty());
        files.iter().for_each(|f| drop(std::fs::remove_file(f)));
    }

    /// The Mac has what was said in a chat among its own: one that can is told as soon as nobody can have it back any more, and what it says it has done is forgotten here. One that cannot is told
    /// nothing, and it is kept in a file for the next one that can.
    #[test]
    fn a_mac_that_can_is_told_which_chats_are_gone() {
        let (_look, _stands) = (studio(), Stands);
        let (mut h, rx, mut mac) = with_mac();
        let files = h.keeps("mac");
        let ids: Vec<String> = (0..3).map(|n| format!("{n:032x}")).collect();
        for id in &ids {
            h.a.chats.keep(id, "A chat", 1, &[(true, "Hello".into())]);
        }
        h.a.composer.view.go(Page::Chats);
        h.look();
        let mut told = |h: &mut Hand, seconds: usize| {
            h.runs(1 + 60 * seconds, |_| {});
            sent(&rx, &mut mac, "forget_chats")
        };
        h.throws(&id(0));
        assert!(told(&mut h, 8).is_empty(), "this one never said that it can");
        assert_eq!(crate::chats::Gone::load(&files[1]).ids, [ids[0].clone()]);
        h.a.on_json(serde_json::json!({"t": "hello", "forgets": 1}));
        h.a.told_gone = Some(h.now);
        h.throws(&id(1));
        assert!(told(&mut h, 4).is_empty(), "it can still be had back");
        let said = told(&mut h, 4);
        assert_eq!((said.len(), &said[0]["ids"]), (1, &serde_json::json!([ids[0], ids[1]])));
        assert!(told(&mut h, 8).is_empty(), "once is enough");
        h.a.on_json(serde_json::json!({"t": "chats_forgotten", "ids": [ids[0], ids[1]]}));
        assert!(h.a.gone.ids.is_empty() && !std::path::Path::new(&files[1]).exists());
        // one that is taken back is no news for it
        let y = h.y(&id(2)).unwrap() + GAP / 2. + ROW_2 / 2.;
        h.throws(&id(2));
        h.slides(16., y, &[1.], |_| {});
        assert!(told(&mut h, 9).is_empty() && h.has(&id(2)));
        // one that was taken up again has had another name before, and the Mac knows it by both
        h.a.chosen(id(2));
        h.look();
        h.a.write("And in the morning?");
        h.a.chosen(Hit::Go);
        let own = h.a.chat.conversation.clone();
        assert!(own != ids[2] && h.a.chat.was == [ids[2].clone()]);
        h.a.throw_away(&own);
        assert_eq!(told(&mut h, 1)[0]["ids"], serde_json::json!([ids[2], own]));
        files.iter().for_each(|f| drop(std::fs::remove_file(f)));
    }

    /// While a row is on its way, under a finger or by itself, only its own strip of the page is drawn, and that is what the whole page would be. Once it rests, under the finger too, nothing is.
    #[test]
    fn a_row_on_its_way_is_drawn_by_itself() {
        use super::super::feel::Drew;
        let (_look, _stands) = (studio(), Stands);
        let mut h = chats("chats-down");
        let (x, y) = h.middle_of(&id(6));
        h.lands(x + 80., y);
        let pictures = |h: &mut Hand, n: usize, to: &dyn Fn(usize) -> Option<f32>| -> Vec<Drew> {
            (0..n)
                .map(|i| {
                    if let Some(dx) = to(i) {
                        h.a.touch_move(fp::px(x + 80. + dx), fp::px(y), touch_time(h.now) + 12_000);
                    }
                    violet::frame::stands_at(Some(h.now + Duration::from_millis(16)));
                    h.a.step_pages_at(h.now + Duration::from_millis(16));
                    h.frame(16)
                })
                .collect()
        };
        let count = |drawn: &[Drew], what: Drew| drawn.iter().filter(|d| **d == what).count();
        let pushed = pictures(&mut h, 24, &|i| Some(-6. * (i + 1) as f32));
        assert!(count(&pushed, Drew::Parts) >= 20, "under the finger: {pushed:?}");
        let rests = pictures(&mut h, 40, &|_| None);
        assert!(count(&rests[20..], Drew::Nothing) == 20, "it rests there: {rests:?}");
        assert!(h.a.touch_up(touch_time(h.now) + 3_000));
        let goes = pictures(&mut h, 60, &|_| None);
        assert!(count(&goes[..6], Drew::Parts) >= 3 && count(&goes[50..], Drew::Nothing) == 10, "the others close up, and then it is quiet: {goes:?}");
    }
}
