//! Talk without her page (edge/talk.rs): with somebody who answers for her, as she does it (apps/open/agent/src/edge.rs).
use super::*;

/// Where the four stand at the thumb, and the word at the camera.
const TALK: (f32, f32) = (64.5, 681.5);
const BUILD: (f32, f32) = (139.5, 652.0);
const WORD: (f32, f32) = (110.0, 22.0);

/// A phone with a Mac, and she who hears of what the edge tells her: a tenth of a second later, as she asks for it that often.
struct Talks {
    p: Phone,
    /// What she does with "talk" and "end": when, and what she says then. (Not there: she says nothing.)
    there: bool,
    mac: bool,
    home: bool,
    hears: Vec<(f64, bool)>,
    did: Vec<String>,
}
impl Talks {
    fn new(front: &str) -> Talks {
        let mut p = Phone::new();
        p.e.at_thumb = true;
        p.e.facts.mac = Some(("Mac".into(), true));
        p.news(&format!("front {front}"));
        p.news(if front == "/apps/home" { "foot 1" } else { "foot 0" });
        p.run(3.0);
        p.did();
        Talks { p, there: true, mac: true, home: front == "/apps/home", hears: Vec::new(), did: Vec::new() }
    }
    fn says(&mut self, word: &str, with: With) {
        self.p.say("agent", Say::word(word, with).opens("/apps/agent").talks(true));
    }
    /// She says it, and has said so many words of it by now.
    fn speaks(&mut self, text: &str, said: usize) {
        self.p.say("agent", Say::word("Speaking", With::Voice).opens("/apps/agent").talks(true).says(text, said));
    }
    /// She says all of it from the word `from` on, `each` seconds a word; then she hears again.
    fn says_all(&mut self, text: &str, from: usize, each: f64, mut then: impl FnMut(&mut Talks)) {
        for n in from + 1..=text.split_whitespace().count() {
            self.speaks(text, n);
            for _ in 0..(each * 60.0).round() as usize {
                self.frame();
                then(self);
            }
        }
        self.says("Listening", With::Voice);
    }
    fn frame(&mut self) {
        self.p.frame();
        for line in std::mem::take(&mut self.p.did) {
            if self.there && line.starts_with("set agent.cmd edge") {
                self.hears.push((self.p.t + 0.11, line.ends_with(":talk")));
            }
            if self.there && line == "top tell agent end" {
                self.hears.push((self.p.t + 0.03, false));
            }
            self.did.push(line);
        }
        while let Some((_, on)) = self.hears.first().copied().filter(|h| h.0 <= self.p.t) {
            self.hears.remove(0);
            match on {
                true if self.mac => self.says("Listening", With::Voice),
                true => self.says("Connecting", With::Dots),
                false => self.p.news("say agent "),
            }
        }
    }
    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0).round() as usize {
            self.frame();
        }
    }
    fn touch(&mut self, (x, y): (f32, f32)) {
        self.p.event(TOUCH_DOWN, x, y, 0);
        self.run(0.06);
        self.p.event(TOUCH_UP, x, y, 0);
    }
    /// Her button is touched, and one of the four.
    fn chooses(&mut self, at: (f32, f32)) {
        if self.home { self.touch((180.0, 762.0)) } else { self.p.news("thumb") }
        self.run(0.7);
        self.touch(at);
    }
    /// The word at the camera, if one stands there.
    fn word(&self) -> String {
        match self.p.e.card.as_ref().map(|c| &c.stands) {
            Some(Stands::Small(Say { what: What::Word { word, .. }, .. })) => word.clone(),
            _ => String::new(),
        }
    }
    fn did(&mut self) -> String {
        std::mem::take(&mut self.did).join("; ")
    }
    fn nothing_at(&self, x: f32, y: f32) -> bool {
        self.p.out[(y * 2.0) as usize * 720 + (x * 2.0) as usize] >> 24 == 0
    }
}

/// Talk is touched, on Home and over an application: no page is opened, three tenths of a second later "Listening" can be read at the camera, the four have gone back into her button and nothing lies over the page any more; every touch on it is its own.
#[test]
fn talk_opens_nothing_and_says_that_she_hears() {
    let _look = worn();
    for front in ["/apps/home", "/apps/notes"] {
        let mut t = Talks::new(front);
        t.chooses(TALK);
        let mut frames = 0;
        while !(t.word() == "Listening" && t.p.e.card.as_ref().unwrap().here.value > 0.5) {
            t.frame();
            frames += 1;
            assert!(frames < 60, "{front}: it never says so");
        }
        assert!(frames <= 18, "{front}: {frames} pictures after the touch");
        t.run(0.8);
        let did = t.did();
        assert!(did.contains("set agent.cmd edge") && did.contains(":talk") && !did.contains("open ") && !did.contains("ui.agent"), "{did}");
        assert!(!t.p.e.thumb.on() && t.p.e.talks(), "{front}: she is her button again");
        assert_eq!(t.p.said.split(' ').nth(3), Some("256"), "{front}: the page has all of its light");
        // (what is hers is the word at the top, and on Home her button)
        let at: Vec<i32> = t.p.said.split(' ').skip(2).map(|w| w.parse().unwrap()).collect();
        assert!(at[7] == 0 && at[6] <= 120 && at[3] > 0 && at[5] < 720, "{front}: {at:?}");
        for (x, y) in [(180.0, 400.0), (60.0, 660.0), (300.0, 660.0), (180.0, 640.0), (180.0, 100.0)] {
            assert!(t.nothing_at(x, y), "{front}: {x}, {y}");
        }
        // it goes on whatever is opened meanwhile
        for app in ["/apps/maps", "/apps/pixels", "/apps/home"] {
            t.p.news(&format!("front {app}"));
            t.run(1.0);
            assert_eq!(t.word(), "Listening", "over {app}");
        }
        assert_eq!(t.did(), "");
    }
}

/// Build, Mod and Other open her page as before, and so does Talk as long as there is no Mac.
#[test]
fn the_others_open_her_page() {
    let _look = worn();
    let mut t = Talks::new("/apps/home");
    t.chooses(BUILD);
    t.run(0.1);
    assert!(t.did().contains("set ui.agent build; open /apps/agent"));
    let mut t = Talks::new("/apps/home");
    t.p.e.facts.mac = None;
    t.chooses(TALK);
    t.run(0.1);
    assert!(t.did().contains("set ui.agent pair; open /apps/agent"));
}

/// Touched, the word ends the talk: it says so for a moment, and goes back into the black. So do Talk once more, and the word pushed away.
#[test]
fn a_touch_on_the_word_ends_it() {
    let _look = worn();
    for how in ["touched", "talk again", "pushed away"] {
        let mut t = Talks::new("/apps/home");
        t.chooses(TALK);
        t.run(1.2);
        t.did();
        match how {
            "touched" => t.touch(WORD),
            "talk again" => t.chooses(TALK),
            _ => {
                t.p.drag((WORD.0, 24.0), (WORD.0, -30.0), 0.12, false);
                t.p.lift(WORD.0, -30.0);
            }
        }
        t.run(0.45);
        assert_eq!(t.word(), "Ended", "{how}");
        let did = t.did();
        assert!(did.contains("top tell agent end") && !did.contains("open "), "{how}: {did}");
        t.run(1.8);
        assert!(t.word().is_empty() && !t.p.e.talks() && t.p.e.liquid.h.value < liquid::REST.h + 2.0, "{how}: {}", t.word());
        // and it can begin anew
        t.chooses(TALK);
        t.run(0.6);
        assert_eq!(t.word(), "Listening", "{how}");
    }
}

/// Pulled down it is her page, with this very talk: she is asked for nothing, only opened.
#[test]
fn pulled_down_it_is_her_page() {
    let _look = worn();
    let mut t = Talks::new("/apps/notes");
    t.chooses(TALK);
    t.run(1.2);
    t.did();
    t.p.drag((WORD.0, 20.0), (WORD.0, 90.0), 0.2, false);
    t.p.lift(WORD.0, 90.0);
    t.run(0.2);
    let did = t.did();
    assert!(did.contains("top tell agent tap") && did.contains("open /apps/agent") && !did.contains("ui.agent") && !did.contains("agent.cmd") && !did.contains(" end"), "{did}");
    t.p.news("front /apps/agent");
    t.run(2.0);
    assert!(t.word().is_empty(), "her page says it itself");
    // and left, the talk goes on, and it says so again
    t.p.news("front /apps/notes");
    t.run(1.0);
    assert_eq!(t.word(), "Listening");
    assert_eq!(t.did(), "");
}

/// She does not hear on without a sign: where the end is not heard of, the word is there again.
#[test]
fn as_long_as_she_hears_it_is_there() {
    let _look = worn();
    let mut t = Talks::new("/apps/notes");
    t.chooses(TALK);
    t.run(1.0);
    t.there = false;
    t.touch(WORD);
    t.run(0.5);
    assert_eq!(t.word(), "Ended");
    t.run(2.2);
    assert_eq!(t.word(), "Listening", "nobody said that she does not");
    // the screen goes off and on: it is there as it comes on, if she hears then
    t.p.news("screen off");
    t.p.news("screen on");
    t.run(0.1);
    assert_eq!(t.word(), "Listening");
}

/// Where the Mac is not there yet it says that it is being looked for. Where she herself is not there she is started, behind what is in front: it says the same, from a moment after the touch on, until she says something herself, or until she
/// cannot be had, and then that. No page opens for any of it.
#[test]
fn what_it_says_where_nobody_is_there() {
    let _look = worn();
    let mut t = Talks::new("/apps/home");
    t.mac = false;
    t.chooses(TALK);
    t.run(0.5);
    assert_eq!(t.word(), "Connecting");
    t.says("Listening", With::Voice);
    t.run(0.6);
    assert_eq!(t.word(), "Listening");
    // she comes late
    let mut t = Talks::new("/apps/home");
    t.there = false;
    t.chooses(TALK);
    let mut frames = 0;
    while t.word().is_empty() {
        t.frame();
        frames += 1;
        assert!(frames < 18, "{frames} pictures after the touch nothing is said");
    }
    t.run(3.0);
    assert_eq!(t.word(), "Connecting");
    let did = t.did();
    assert!(did.contains(":talk; top calls") && !did.contains("open "), "{did}");
    t.says("Connecting", With::Dots);
    t.run(1.0);
    t.says("Listening", With::Voice);
    t.there = true;
    t.run(14.0);
    assert!(t.word() == "Listening" && t.did().is_empty(), "she has come: nobody gives her up any more");
    // she never comes
    let mut t = Talks::new("/apps/notes");
    t.there = false;
    t.chooses(TALK);
    t.run(14.5);
    assert_eq!(t.word(), "Connecting");
    t.run(1.0);
    let said = |t: &Talks| match t.p.e.card.as_ref().map(|c| &c.stands) {
        Some(Stands::Said(Say { what: What::Note { title, .. }, .. })) => title.clone(),
        _ => String::new(),
    };
    assert_eq!(said(&t), "Violet does not answer");
    let did = t.did();
    assert!(did.ends_with(":end") && !did.contains("open "), "{did}");
    t.run(8.0);
    assert!(t.p.e.card.is_none() && !t.p.e.talks(), "and it goes by itself");
    // or somebody does not want to wait for her
    t.chooses(TALK);
    t.run(1.0);
    t.touch(WORD);
    t.run(0.5);
    assert!(t.word() == "Ended" && t.did().contains(":end"));
    t.run(3.0);
    assert!(t.word().is_empty() && !t.p.e.talks());
}

/// The control center's Talk does the same: all of it goes up, and the word stands at the camera.
#[test]
fn the_control_centers_talk() {
    let _look = worn();
    let mut t = Talks::new("/apps/notes");
    let n = controls::ALL.iter().position(|c| c.title == "Talk").unwrap();
    for word in ["Listening", "Ended"] {
        t.p.drag((180.0, 8.0), (180.0, 260.0), 0.3, true);
        t.p.lift(180.0, 260.0);
        t.run(1.2);
        assert!(t.p.e.open && panel::switched(&t.p.e)[n] == (word == "Ended"), "its key is white as long as she hears");
        t.p.e.switches(n);
        t.run(0.75);
        assert!(!t.p.e.open && !t.did().contains("open "));
        assert_eq!(t.word(), word);
        t.run(1.6);
    }
    assert!(!t.p.e.talks());
}

const SAYS: &str = "High water is at ten past four. The wind comes from the west, so the beach will be narrow by then. Shall I wake you an hour before? I can also tell your sister, who wanted to come.";

/// What she says stands in the island as she says it: that opens for it by itself, is a card as every other and no deeper than a fifth of the glass, the page under it stays as light as it is and every touch beside it is the page's; three lines at the
/// most, then the next; and when she is done it is her word again. Whatever is opened meanwhile.
#[test]
fn what_she_says_stands_in_the_island() {
    let _look = worn();
    let mut t = Talks::new("/apps/home");
    t.chooses(TALK);
    t.run(1.2);
    t.says("Thinking", With::Dots);
    t.run(1.0);
    assert!(!t.p.e.liquid.isle.is());
    let (mut deepest, mut n) = (0.0f32, 0);
    t.says_all(SAYS, 0, 0.3, |t| {
        n += 1;
        let at: Vec<i32> = t.p.said.split(' ').skip(2).map(|w| w.parse().unwrap()).collect();
        deepest = deepest.max(t.p.e.liquid.shape().h);
        assert!(at[1] == 256 && at[7] == 0, "picture {n}: the page is as light as it was, and its touches are its own: {at:?}");
        assert!(at[6] <= 320 && at[3] >= 56 && at[5] <= 664, "picture {n}: {at:?}");
        if n == 200 {
            t.p.news("front /apps/maps");
        }
        if n > 40 {
            assert!(t.p.e.liquid.isle.open() && t.word() == "Speaking", "picture {n}: {}", t.word());
        }
    });
    assert!((120.0..=160.0).contains(&deepest), "{deepest}");
    t.run(0.5);
    assert!(t.word() == "Listening" && t.p.e.liquid.isle.open(), "the last of it can be read");
    t.run(1.4);
    assert!(!t.p.e.liquid.isle.is() && t.word() == "Listening" && t.p.e.liquid.shape().h < 46.0);
    assert!(t.nothing_at(180.0, 100.0));
    // a short answer needs a short card
    t.speaks("Yes.", 1);
    t.run(1.0);
    let short = t.p.e.liquid.shape().h;
    assert!((85.0..100.0).contains(&short), "{short}");
    t.says("Listening", With::Voice);
    t.run(2.0);
    // on her own page it stands there
    t.p.news("front /apps/agent");
    t.run(0.5);
    t.says_all(SAYS, 0, 0.1, |t| assert!(!t.p.e.liquid.isle.is()));
}

/// The word goes out of focus where it stands. (After she had said something it did that beside itself for two pictures: that picture was from when the island was open, where a word stands farther out.)
#[test]
fn a_word_goes_where_it_stands() {
    let _look = worn();
    let mut t = Talks::new("/apps/home");
    t.chooses(TALK);
    t.run(1.0);
    t.says_all(SAYS, 0, 0.28, |_| {});
    t.run(2.4);
    assert!(!t.p.e.liquid.isle.is() && t.word() == "Listening");
    let left = |t: &Talks| (24..64).filter_map(|y| (0..360).find(|x| t.p.out[y * 720 + x] >> 24 == 255 && t.p.out[y * 720 + x] & 255 > 24)).min().unwrap_or(720);
    let at = left(&t);
    assert!((100..300).contains(&at), "{at}");
    t.p.event(TOUCH_DOWN, WORD.0, WORD.1, 0);
    t.run(0.1);
    t.p.event(TOUCH_UP, WORD.0, WORD.1, 0);
    for n in 0..12 {
        t.frame();
        assert!(left(&t) + 12 >= at, "picture {n}: something stands at {}, and the word at {at}", left(&t));
    }
}

/// Touched, what she says is over, and the talk; pushed up it is her word until she says something else; pulled down it is her page.
#[test]
fn a_finger_on_what_she_says() {
    let _look = worn();
    let begins = || {
        let mut t = Talks::new("/apps/notes");
        t.chooses(TALK);
        t.run(1.0);
        t.speaks(SAYS, 1);
        t.run(0.3);
        t.speaks(SAYS, 8);
        t.run(1.0);
        assert!(t.p.e.liquid.isle.open());
        t.did();
        t
    };
    let mut t = begins();
    t.touch((180.0, 80.0));
    t.run(0.3);
    assert_eq!(t.word(), "Ended");
    assert!(t.did().contains("top tell agent end"));
    t.run(1.6);
    assert!(!t.p.e.liquid.isle.is() && t.word().is_empty());
    let mut t = begins();
    t.p.drag((180.0, 100.0), (180.0, 20.0), 0.2, false);
    t.p.lift(180.0, 20.0);
    t.run(0.8);
    assert!(!t.p.e.liquid.isle.is() && t.p.e.talks() && t.did().find("end").is_none(), "it is only put away");
    t.speaks(SAYS, 14);
    t.run(0.5);
    assert!(!t.p.e.liquid.isle.is() && t.word() == "Speaking");
    t.says("Listening", With::Voice);
    t.run(0.5);
    t.speaks("Something else.", 1);
    t.run(0.5);
    assert!(t.p.e.liquid.isle.open(), "what she says next is there again");
    let mut t = begins();
    t.p.drag((180.0, 60.0), (180.0, 150.0), 0.2, false);
    t.p.lift(180.0, 150.0);
    t.run(0.1);
    let did = t.did();
    assert!(did.contains("top tell agent tap") && did.contains("open /apps/agent") && !did.contains("ui.agent") && !did.contains("agent end"), "{did}");
    t.run(1.2);
    t.p.news("front /apps/agent");
    t.run(2.0);
    assert!(!t.p.e.liquid.isle.is() && t.p.e.resting(), "and her page is there");
}

/// The phone is put away, or locked, in the middle of what she says: nothing of it is on the glass, no word and no letter, and nothing takes a finger. Taken up again her word stands there, and what she says by then under it.
#[test]
fn put_away_nobody_reads_along() {
    let _look = worn();
    let mut t = Talks::new("/apps/notes");
    t.chooses(TALK);
    t.run(1.0);
    for n in 1..=9 {
        t.speaks(SAYS, n);
        t.run(0.2);
    }
    assert!(t.p.e.liquid.isle.open());
    t.p.news("screen off");
    for n in 10..=16 {
        t.speaks(SAYS, n);
        t.run(0.2);
        assert!(!t.p.e.liquid.isle.is() && t.word().is_empty() && t.nothing_at(180.0, 60.0), "word {n}");
    }
    t.p.news("screen on");
    t.speaks(SAYS, 17);
    t.run(1.0);
    assert!(t.word() == "Speaking" && t.p.e.liquid.isle.open() && t.p.e.talks());
    t.says("Listening", With::Voice);
    t.run(3.0);
    assert!(t.word() == "Listening" && !t.p.e.liquid.isle.is());
}

/// Every word of a long answer comes to the edge, in pieces that fit into a line of the system's, however late each of them is.
#[test]
fn every_word_of_it_comes() {
    let f = Typography::load();
    let text = (0..400).map(|n| if n % 9 == 8 { format!("w{n}.") } else { format!("w{n}") }).collect::<Vec<_>>().join(" ").replace("w40 ", "w40\n\n");
    for step in [1, 3, 7, 16] {
        let mut speech = isle::speech::Speech::default();
        let now = std::time::Instant::now();
        for said in (1..=400).step_by(step) {
            let wire = Say::word("Speaking", With::Voice).opens("/apps/agent").talks(true).says(&text, said).wire();
            assert!(wire.len() <= 560 && !wire.contains('\n'), "{}", wire.len());
            let s = Say::read(&wire).unwrap();
            let says = s.says.unwrap();
            assert!(usize::from(says.from) < said && usize::from(says.from) + says.words.split_whitespace().count() >= said);
            speech.says(&says, &f, now);
        }
        assert_eq!(speech.text(), text, "in steps of {step}");
    }
    assert_eq!(Say::word("Speaking", With::Voice).says("", 0).says, None);
}

/// She has said nothing since the phone was started, because she does not run: whether she has a Mac the phone knows itself. (It was taken for a phone without one, and Talk opened her page.)
#[test]
fn before_she_has_said_anything_the_phone_knows_her_mac() {
    assert_eq!(phone::paired("Studio~Mac|1", true), Some(("Studio Mac".into(), true)));
    assert_eq!(phone::paired("", true), Some(("Your Mac".into(), false)));
    assert_eq!((phone::paired("", false), phone::paired("-", false)), (None, None));
}

/// `TALK_FILM=DIR`: every picture of it, the upper 200 points or all of the glass (`TALK_ALL=1`), over a light page and a dark one (`page_of`): Talk is touched, she hears, thinks, says something, the word is touched; and (`touch`) what she says is
/// touched, pushed up, pulled up half way and let go of, and pulled down to her page.
#[test]
fn a_film_of_talk() {
    let Ok(dir) = std::env::var("TALK_FILM") else { return };
    let _look = worn();
    let r = if std::env::var_os("TALK_ALL").is_some() { Rect::new(0, 0, 720, 1600) } else { Rect::new(0, 0, 720, 400) };
    let only = std::env::var("TALK_FILMS").unwrap_or_default();
    let mut n = 0;
    for (name, front, night) in [("home", "/apps/home", false), ("light", "/apps/notes", false), ("dark", "/apps/music", true)].into_iter().filter(|f| f.0.starts_with(&only)) {
        let page = page_of(front, night);
        let mut t = Talks::new(front);
        t.p.e.liquid.night = night;
        n = 0;
        let mut go = |t: &mut Talks, seconds: f64| {
            for _ in 0..(seconds * 60.0).round() as usize {
                t.frame();
                t.p.part(&dir, &format!("{name}-{n:04}"), &page, r);
                n += 1;
            }
        };
        let touch = |t: &mut Talks, go: &mut dyn FnMut(&mut Talks, f64), (x, y): (f32, f32)| {
            t.p.event(TOUCH_DOWN, x, y, 0);
            go(t, 0.1);
            t.p.event(TOUCH_UP, x, y, 0);
        };
        go(&mut t, 0.3);
        if front == "/apps/home" { touch(&mut t, &mut go, (180.0, 762.0)) } else { t.p.news("thumb") }
        go(&mut t, 0.7);
        touch(&mut t, &mut go, TALK);
        go(&mut t, 1.5);
        t.says("Thinking", With::Dots);
        go(&mut t, 0.7);
        for n in 1..=SAYS.split(' ').count() {
            t.speaks(SAYS, n);
            go(&mut t, 0.28);
        }
        t.says("Listening", With::Voice);
        go(&mut t, 2.4);
        touch(&mut t, &mut go, WORD);
        go(&mut t, 2.2);
    }
    for (what, night) in [("ends", false), ("up", true), ("half", false), ("hers", false)].into_iter().filter(|_| "touch".starts_with(&only)) {
        let front = if night { "/apps/music" } else { "/apps/notes" };
        let page = page_of(front, night);
        let mut t = Talks::new(front);
        t.p.e.liquid.night = night;
        t.chooses(TALK);
        t.run(1.0);
        for n in 1..=20 {
            t.speaks(SAYS, n);
            t.run(0.2);
        }
        t.run(0.5);
        let mut go = |t: &mut Talks| {
            t.frame();
            t.p.part(&dir, &format!("touch-{what}-{n:04}"), &page, r);
            n += 1;
        };
        let (from, to, frames) = match what {
            "ends" => (90.0, 90.0, 4),
            "up" => (110.0, 20.0, 9),
            "half" => (110.0, 80.0, 24),
            _ => (60.0, 160.0, 12),
        };
        t.p.event(TOUCH_DOWN, 180.0, from, 0);
        for k in 1..=frames {
            go(&mut t);
            t.p.event(TOUCH_MOVE, 180.0, from + (to - from) * k as f32 / frames as f32, 0);
        }
        t.p.event(TOUCH_UP, 180.0, to, 0);
        for _ in 0..if what == "ends" { 130 } else { 60 } {
            go(&mut t);
        }
    }
}
/// The page behind, as far as it matters: Home's tiles, or a page of an application.
fn page_of(front: &str, night: bool) -> Vec<Color> {
    let (ground, tile) = if night { (0xff00_0000, 0xff15_1515) } else { (0xffff_ffff, 0xfff0_f0f0) };
    let mut cv = Canvas::new(720, 1600);
    cv.fill(cv.bounds(), ground);
    if front == "/apps/home" {
        for i in 0..8 {
            let (x, y) = (24.0 + 338.0 * (i % 2) as f32, 104.0 + 338.0 * (i / 2) as f32);
            cv.round_rect(Rect::new(x as i32, y as i32, x as i32 + 332, y as i32 + 332), 60.0, tile);
        }
    } else {
        for i in 0..12 {
            cv.round_rect(Rect::new(24, 140 + 120 * i, 696, 240 + 120 * i), 40.0, tile);
        }
    }
    cv.px.to_vec()
}
