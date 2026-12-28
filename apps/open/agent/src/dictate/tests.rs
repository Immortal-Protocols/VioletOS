use super::*;

#[test]
fn what_is_said_goes_on_where_the_writing_ended() {
    let j = |a, b| joined(a, b, 4096);
    assert_eq!(j("", "Make a tea timer"), "Make a tea timer");
    assert_eq!(j("Make a tea timer", "That rings twice"), "Make a tea timer that rings twice");
    assert_eq!(j("Make a tea timer ", "Mara likes tea"), "Make a tea timer Mara likes tea", "a name stays one");
    assert_eq!(j("Call me.", "And then Mara"), "Call me. And then Mara");
    assert_eq!(j("One\n", "Two"), "One\nTwo");
    assert_eq!(j("As before", "   "), "As before", "nothing was said: nothing changes, not even a space");
    assert_eq!(joined("ab", "cdefg", 6), "ab cde");
    assert_eq!(joined("a", "ééé", 6), "a éé", "never half a letter");
    assert_eq!([between("tea", "please"), between("tea", " please"), between("tea ", "please"), between("tea", "."), between("tea", "")], [" ", "", "", "", ""]);
}

/// A Mac with a recogniser, and a phone somebody speaks into: a word every 400 ms, each of them as 40 ms of sound with its number in it.
struct Desk {
    d: Dictation,
    now: Instant,
    /// What the Mac has: which part, since when it hears it, and the words it has in it.
    part: Option<(u32, Instant, Vec<u8>)>,
    /// It is ready after so long (ms) and answers after so long; it ends a part after so long; it begins its text anew after a silence.
    starts: u64,
    slow: u64,
    most: Duration,
    forgets: bool,
    due: Vec<(Instant, Answer)>,
    next: u32,
    here: bool,
    said: Vec<Tell>,
    over: Option<Now>,
    silent: Instant,
    from: usize,
}
#[derive(Clone, Debug)]
enum Answer {
    Ready(u32),
    Text(u32, String),
    Final(u32, String),
}
/// The word a sound with this number is: each number another one.
fn word(n: u8) -> String {
    const PARTS: [&str; 16] = ["ba", "de", "fi", "go", "hu", "ja", "ke", "li", "mo", "nu", "pa", "re", "si", "to", "vu", "wa"];
    format!("{}{}", PARTS[n as usize / 16], PARTS[n as usize % 16])
}
impl Desk {
    fn new() -> Desk {
        let now = Instant::now();
        Desk { d: Dictation::new(1, now), now, part: None, starts: 250, slow: 120, most: Duration::from_secs(90), forgets: false, due: Vec::new(), next: 1, here: true, said: Vec::new(), over: None, silent: now, from: 0 }
    }
    fn text(&self) -> String {
        self.part.as_ref().map_or(String::new(), |p| p.2[self.from.min(p.2.len())..].iter().map(|n| word(*n)).collect::<Vec<_>>().join(" "))
    }
    fn told(&mut self, all: Vec<Tell>) {
        for t in all {
            if self.here {
                let at = self.now + Duration::from_millis(self.slow);
                match &t {
                    Tell::Start(id) => {
                        let at = self.now + Duration::from_millis(self.starts);
                        self.part = Some((*id, at, Vec::new()));
                        self.from = 0;
                        self.due.push((at, Answer::Ready(*id)));
                    }
                    Tell::Sound(id, pcm) => {
                        let now = self.now;
                        if let Some(p) = self.part.as_mut().filter(|p| p.0 == *id && now >= p.1) {
                            for n in pcm.iter().copied().filter(|n| *n != 0) {
                                if self.forgets && now.saturating_duration_since(self.silent) > Duration::from_millis(900) {
                                    self.from = p.2.len();
                                }
                                self.silent = now;
                                p.2.push(n);
                            }
                            let text = self.text();
                            self.due.push((at, Answer::Text(*id, text)));
                        }
                    }
                    // (Violet Agent 1.4.12: told before it was ready it never begins, and says so with nothing)
                    Tell::Finish(id, _) if self.part.as_ref().is_some_and(|p| p.0 == *id) => {
                        let text = self.text();
                        self.part = None;
                        self.due.push((at, Answer::Final(*id, text)));
                    }
                    Tell::Finish(..) => {}
                    Tell::Cancel(_) => self.part = None,
                }
            }
            self.said.push(t);
        }
    }
    /// So long passes, with `says` spoken in it, a word every 400 ms.
    fn go(&mut self, ms: u64, says: &[u8]) {
        for i in 0..ms / 40 {
            self.now += Duration::from_millis(40);
            let n = if i % 10 == 2 { says.get(i as usize / 10).copied().unwrap_or(0) } else { 0 };
            let mut pcm = vec![0; 1280];
            pcm[0] = n;
            let loud = if says.get(i as usize / 10).is_some() { 9000 } else { 60 };
            let sound = self.d.sound(pcm, loud, self.now);
            self.told(sound.into_iter().collect());
            if let Some(p) = &self.part {
                if self.now.saturating_duration_since(p.1) > self.most {
                    let (id, text) = (p.0, self.text());
                    self.part = None;
                    self.due.push((self.now, Answer::Final(id, text)));
                }
            }
            let due: Vec<Answer> = self.due.iter().filter(|d| d.0 <= self.now).map(|d| d.1.clone()).collect();
            self.due.retain(|d| d.0 > self.now);
            for answer in due {
                match answer {
                    Answer::Ready(id) if id == self.d.token => {
                        let all = self.d.opens(self.now);
                        self.told(all);
                    }
                    Answer::Text(id, text) if id == self.d.token => self.d.hears(&text, false, self.now),
                    Answer::Final(id, text) if id == self.d.token && self.over.is_none() => {
                        if self.d.ends(&text, self.now) {
                            self.over = Some(Now::Take);
                        }
                    }
                    _ => {}
                }
            }
            let next = &mut self.next;
            let (all, now) = self.d.step(self.here, self.now, || {
                *next += 1;
                *next
            });
            self.told(all);
            if now != Now::GoesOn {
                self.over.get_or_insert(now);
            }
            if self.over.is_some() {
                return;
            }
        }
    }
    fn heard(&self) -> Vec<u8> {
        self.d.heard.split_whitespace().map(|w| (1..=255).find(|n| word(*n) == w).unwrap()).collect()
    }
}
fn all(n: u8) -> Vec<u8> {
    (1..=n).collect()
}

fn heard(text: &str) -> Dictation {
    Dictation::under_way(1, text, Instant::now())
}

/// Stopped before the Mac was ready: it hears all of it, and is told only then that there is no more.
#[test]
fn a_short_word_is_heard_though_it_was_over_before_the_mac_was_ready() {
    for starts in [60, 400, 1_500, 4_000] {
        let mut k = Desk { starts, ..Desk::new() };
        k.go(1_200, &all(3));
        k.d.finish(k.now);
        k.go(9_000, &[]);
        assert_eq!((k.heard(), k.over), (all(3), Some(Now::Take)), "{starts} ms: {:?}", k.said.iter().filter(|t| !matches!(t, Tell::Sound(..))).collect::<Vec<_>>());
        let finish = k.said.iter().position(|t| matches!(t, Tell::Finish(..))).unwrap();
        assert!(k.said[..finish].iter().any(|t| matches!(t, Tell::Sound(..))), "it had the sound first");
    }
    // half a minute is kept, and no more than that
    let mut d = Dictation::new(1, Instant::now());
    for _ in 0..1_000 {
        assert_eq!(d.sound(vec![1; 1280], 9_000, Instant::now()), None);
    }
    assert_eq!(d.waits.len(), EARLY);
}

/// The finger comes down while the last word is still being said: that is heard, too.
#[test]
fn the_last_word_is_heard_though_the_finger_was_quicker() {
    let mut k = Desk::new();
    k.go(2_000, &all(5));
    k.d.finish(k.now);
    k.go(200, &[6]);
    k.go(4_000, &[]);
    assert_eq!((k.heard(), k.over), (all(6), Some(Now::Take)));
    // but nobody listens on
    let mut k = Desk::new();
    k.go(2_000, &all(5));
    k.d.finish(k.now);
    k.go(400, &[]);
    assert!(!k.d.listens(k.now) && k.d.sound(vec![7; 4], 9_000, k.now).is_none());
}

/// A silence in the middle, after which the recogniser begins its text anew.
#[test]
fn what_was_said_before_a_silence_stays() {
    let mut k = Desk { forgets: true, ..Desk::new() };
    k.go(2_000, &all(5));
    k.go(3_000, &[]);
    k.go(2_800, &[6, 7, 8, 9, 10, 11, 12]);
    k.go(2_000, &[]);
    k.go(400, &[13]);
    k.d.finish(k.now);
    k.go(4_000, &[]);
    assert_eq!((k.heard(), k.over), (all(13), Some(Now::Take)), "{}", k.d.heard);
    // it is a dictation in one part all the same
    assert_eq!(k.said.iter().filter(|t| matches!(t, Tell::Start(_))).count(), 1);
}

/// Whoever speaks for four minutes, with hardly a breath in it, has all of it: the Mac ends its parts after 90 s, and before that the phone does, in a silence.
#[test]
fn a_long_dictation_goes_on_in_parts() {
    let mut k = Desk::new();
    let (mut said, mut n) = (Vec::new(), 0u8);
    for _ in 0..12 {
        let part: Vec<u8> = (0..20).map(|_| { n = n % 240 + 1; n }).collect();
        k.go(20 * 400, &part);
        said.extend(part);
        k.go(800, &[]);
    }
    k.d.finish(k.now);
    k.go(4_000, &[]);
    assert_eq!((k.heard(), k.over), (said, Some(Now::Take)));
    assert!(k.said.iter().filter(|t| matches!(t, Tell::Start(_))).count() >= 2);
    // and a Mac that ends it much sooner, while somebody speaks, loses nothing either
    let mut k = Desk { most: Duration::from_secs(4), ..Desk::new() };
    k.go(24 * 400, &all(24));
    k.d.finish(k.now);
    k.go(4_000, &[]);
    assert_eq!((k.heard(), k.over), (all(24), Some(Now::Take)), "{}", k.d.heard);
}

/// The line breaks while somebody speaks, and is back after a while: what was said meanwhile is heard then.
#[test]
fn a_mac_that_comes_back_hears_what_was_said_meanwhile() {
    let mut k = Desk::new();
    k.go(2_000, &all(5));
    k.here = false;
    k.part = None;
    k.due.clear();
    k.go(1_600, &[6, 7, 8, 9]);
    k.here = true;
    k.go(1_200, &[10, 11, 12]);
    k.d.finish(k.now);
    k.go(4_000, &[]);
    assert_eq!((k.heard(), k.over), (all(12), Some(Now::Take)), "{}", k.d.heard);
    // one that does not come back: what was understood stays
    let mut k = Desk::new();
    k.go(2_000, &all(5));
    k.go(400, &[]);
    k.here = false;
    k.go(20_000, &[]);
    assert_eq!((k.heard(), k.over), (all(5), Some(Now::Broke(GONE))));
}

/// Touched again while the last words are on their way: they come first, and then what was said meanwhile.
#[test]
fn a_second_start_takes_nothing_away() {
    for wait in [80, 400, 700] {
        let mut k = Desk { slow: 500, ..Desk::new() };
        k.go(2_000, &all(5));
        k.d.finish(k.now);
        k.go(wait, &[]);
        assert!(k.over.is_none());
        k.d.goes_on();
        k.go(2_800, &[6, 7, 8, 9, 10, 11, 12]);
        k.d.finish(k.now);
        k.go(6_000, &[]);
        assert_eq!((k.heard(), k.over), (all(12), Some(Now::Take)), "after {wait} ms: {}", k.d.heard);
    }
}

/// Nobody says anything for a while, and the Mac's recogniser gives up: the next one listens. One that never works is not tried for ever.
#[test]
fn a_silence_at_the_beginning_ends_nothing() {
    let mut k = Desk { most: Duration::from_secs(3), ..Desk::new() };
    k.go(7_000, &[]);
    k.go(1_200, &all(3));
    k.d.finish(k.now);
    k.go(4_000, &[]);
    assert_eq!((k.heard(), k.over), (all(3), Some(Now::Take)));
    let mut k = Desk { most: Duration::from_millis(200), ..Desk::new() };
    k.go(10_000, &[]);
    assert_eq!(k.over, Some(Now::Broke(SILENT)));
    assert_eq!(k.said.iter().filter(|t| matches!(t, Tell::Start(_))).count(), IN_VAIN as usize);
    // nor is a Mac waited for that says nothing at all
    let mut k = Desk { starts: 60_000, ..Desk::new() };
    k.go(20_000, &all(3));
    assert_eq!(k.over, Some(Now::Broke(SILENT)));
}

/// All of it together, as it comes: slow and quick Macs, recognisers that begin anew, silences, a finger that stops and starts, a line that breaks. Not one word
/// is lost, twice there or in another place.
#[test]
fn whatever_comes_between_no_word_is_lost() {
    for seed in 0..600u64 {
        let mut dice = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut roll = |n: u64| {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            (dice >> 20) % n
        };
        let mut k = Desk { starts: 80 + roll(1_800), slow: 40 + roll(240), most: Duration::from_millis(if roll(3) == 0 { 2_500 + roll(9_000) } else { 90_000 }), forgets: roll(2) == 0, ..Desk::new() };
        let (mut said, mut story) = (0u8, format!("ready after {} ms, answers after {}, ends after {:?}, forgets {}", k.starts, k.slow, k.most, k.forgets));
        for _ in 0..3 + roll(6) {
            let n = 1 + roll(6) as u8;
            k.go(400 * u64::from(n), &(said + 1..=said + n).collect::<Vec<_>>());
            said += n;
            let quiet = [0, 0, 400, 1_200, 3_000][roll(5) as usize];
            match roll(5) {
                0 => {
                    k.d.finish(k.now);
                    k.go(roll(900), &[]);
                    // (over already: that is a dictation of its own)
                    if k.over.is_some() {
                        break;
                    }
                    k.d.goes_on();
                    story += &format!(", {said} stops and starts");
                }
                1 => {
                    k.go(400, &[]);
                    (k.here, k.part) = (false, None);
                    k.due.clear();
                    k.go(200 + roll(4_000), &[]);
                    k.here = true;
                    story += &format!(", {said} the line breaks");
                }
                _ => story += &format!(", {said} silent for {quiet}"),
            }
            k.go(quiet, &[]);
        }
        k.d.finish(k.now);
        k.go(12_000, &[]);
        assert_eq!((k.heard(), k.over), (all(said), Some(Now::Take)), "{seed}: {story}: {}", k.d.heard);
    }
}

/// The Mac's last word may never come: it is asked once more, and then what is there is all of it.
#[test]
fn a_mac_that_does_not_end_it_keeps_nobody_waiting() {
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let mut d = Dictation::new(1, now);
    assert_eq!(d.step(true, now, || 2), (vec![Tell::Start(1)], Now::GoesOn));
    d.opens(now);
    d.hears("Dim the light", false, at(900));
    d.finish(at(1_000));
    assert_eq!(d.step(true, at(1_100), || 2).0, []);
    assert_eq!(d.step(true, at(1_300), || 2).0, [Tell::Finish(1, false)]);
    assert_eq!(d.step(true, at(2_000), || 2).0, []);
    assert_eq!(d.step(true, at(2_400), || 2).0, [Tell::Finish(1, true)]);
    assert_eq!(d.step(true, at(4_000), || 2), (vec![], Now::GoesOn));
    assert_eq!((d.step(true, at(4_200), || 2), d.heard.as_str()), ((vec![], Now::Take), "Dim the light"));
}

#[test]
fn a_text_is_the_same_better_or_a_new_beginning() {
    let is = |settled: &str, old: &str, new: &str, pause: bool, last: bool| becomes(settled, old, new, pause, last);
    // understood better, with or without a pause
    for (old, new) in [("make a tea", "Make a tea timer"), ("make a tee timer that", "Make a tea timer that rings"), ("may", "Make a"), ("to eggs", "Two eggs, please"), ("make a tea timer that rings twice", "Make a tea timer that rings twice.")] {
        assert_eq!(is("", old, new, false, false), Is::Other, "{old} / {new}");
    }
    assert_eq!(is("", "make a tea timer that rings", "Make a tea timer that rings twice.", true, false), Is::Other);
    // begun anew after a silence, also with the word it had begun with before
    for (old, new) in [("make a tea timer", "it"), ("make a tea timer", "Make"), ("yes", "Make a timer"), ("make a tea timer that rings twice", "And it")] {
        assert_eq!(is("", old, new, true, false), Is::More, "{old} / {new}");
    }
    assert_eq!(is("", "make a tea timer that rings twice", "And it", false, false), Is::More, "most of a sentence is not forgotten");
    // all of it after all
    assert_eq!(is("make a tea timer", "it rings", "Make a tea timer. It rings twice.", false, true), Is::All);
    assert_eq!(is("make a tea timer", "it rings", "it rings twice", false, false), Is::Other);
    // the last word on it has less than was there
    assert_eq!(is("", "make a tea timer that rings twice", "Make a", false, true), Is::Less);
    // the sound two parts share holds a word or two
    for (stood, says, new) in [("until somebody comes", "comes home", "home"), ("Until somebody.", "Until somebody comes", "comes"), ("until", "somebody comes", "somebody comes"), ("until", "Until, ", ""), ("", "comes", "comes"), ("a b", "a b a", "a")] {
        assert_eq!(goes_over(stood, says, true), new, "{stood} / {says}");
    }
    assert_eq!([goes_over("make a tea timer", "make a", false), goes_over("make a tea timer", "make a tea timer that", false), goes_over("make a tea timer", "make a cup", false)], ["", "that", "make a cup"]);
    let mut d = heard("Dim the light");
    d.hears("  ", true, Instant::now());
    assert_eq!(d.heard, "Dim the light");
}

/// Words that come while somebody types already go to their place, if it is still there.
#[test]
fn late_words_come_in_where_they_belong() {
    let now = Instant::now();
    let late = |with: &str, heard: &str| {
        let mut it = self::heard(heard);
        it.finish(now);
        Late { it, before: "Tea".into(), with: with.into() }
    };
    let l = late("Tea for", "for two");
    assert_eq!(l.put("Tea for", 100).as_deref(), Some("Tea for two"));
    assert_eq!(l.put("Tea for, please", 100).as_deref(), Some("Tea for two, please"));
    assert_eq!(l.put("Tea forx", 100).as_deref(), Some("Tea for two x"));
    assert_eq!(l.put("Tea fo", 100), None, "somebody took something away: that is how it is wanted");
    assert_eq!(late("Tea for two", "for two").put("Tea for two s", 100), None, "nothing new");
    assert_eq!(late("Tea for two cups", "for").put("Tea for two cups", 100), None, "never less");
}
