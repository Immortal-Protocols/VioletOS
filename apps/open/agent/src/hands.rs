//! What Violet does on this phone's screen for somebody, as the phone's top edge shows it (violet::top): she looks at it, she touches
//! a place, she opens an application. One always sees it, whoever asked for it.
//!
//! The Mac asks for each thing by itself (docs/agent-protocol.md, `phone`); that the picture after a touch and the next touch belong
//! together it does not say. So a look stands for as long as a task goes on (`works`), and for a moment after the last one where
//! nobody says so. A touch waits for the drop that falls to its place, 0.6 s at most.
use serde_json::Value;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use violet::top::{Say, With};

const HERE: &str = "/apps/agent";
/// A look is seen at least so long.
const SEEN: Duration = Duration::from_millis(1_200);
/// The drop falls in 0.46 s; nobody waits longer for it than this.
const FALLS: Duration = Duration::from_millis(600);
/// "Tapping Send": a longer word for the place is left out.
const PLACE: usize = 8;

/// The drop has landed: whoever is to touch the place waits for this in a thread of its own.
#[derive(Default)]
pub struct Landing(Mutex<u64>, Condvar);
impl Landing {
    fn count(&self) -> u64 {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn landed(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.1.notify_all();
    }
    /// Until one more has landed than `before`, or it takes too long.
    pub fn wait(&self, before: u64) {
        let n = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let _ = self.1.wait_timeout_while(n, FALLS, |n| *n <= before);
    }
}

#[derive(Default)]
pub struct Hands {
    /// The action that goes on (its number), and what is said of it.
    now: Option<(u64, Say)>,
    /// Since when she looks, and until when she does at least.
    looks: Option<Instant>,
    until: Option<Instant>,
    landing: Arc<Landing>,
}

/// The word for a touch, by what stands there.
fn tapping(what: &str) -> String {
    let what: String = what.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let short = |s: &str| (1..=PLACE).contains(&s.chars().count());
    let first = what.split_whitespace().next().unwrap_or("");
    let place = if short(what.trim()) { what.trim() } else if short(first) { first } else { "" };
    let mut chars = place.chars();
    match chars.next() {
        Some(c) => format!("Tapping {}{}", c.to_uppercase(), chars.as_str()),
        None => "Tapping".into(),
    }
}

/// What the edge says of an action. None: nothing is seen of it.
fn says(action: &str, args: &Value) -> Option<Say> {
    let say = match action {
        "screenshot" | "screenshot_display" | "ui_tree" => Say::looks("Looking"),
        "gesture" => {
            let p: Vec<i64> = args["points"].as_array()?.iter().filter_map(Value::as_i64).collect();
            let point = |v: i64, most: i64| (v / 2).clamp(0, most) as u16;
            match p[..] {
                [x, y] => Say::taps(&tapping(args["what"].as_str().unwrap_or("")), point(x, 360), point(y, 800)),
                [..] => Say::word("Scrolling", With::Nothing),
            }
        }
        "open_app" => Say::word("Opening", With::Dots),
        _ => return None,
    };
    Some(say.opens(HERE))
}

impl Hands {
    /// The Mac asked for something. Some: how to wait before it is done, if the edge says it (`taken`).
    pub fn begins(&mut self, id: u64, action: &str, args: &Value, now: Instant) -> Option<Say> {
        let say = says(action, args)?;
        if action != "gesture" {
            // (opening ends with a look, too)
            self.looks.get_or_insert(now);
        }
        self.now = Some((id, say.clone()));
        Some(say)
    }
    /// For the thread that is to touch the place: how many drops have landed, and where one hears of the next.
    pub fn landing(&self) -> (Arc<Landing>, u64) {
        (self.landing.clone(), self.landing.count())
    }
    pub fn landed(&self) {
        self.landing.landed();
    }
    /// It is done. What stands there is a look again: after a touch she sees what came of it.
    pub fn ends(&mut self, id: u64, now: Instant) {
        if self.now.as_ref().is_some_and(|n| n.0 == id) {
            self.now = None;
            let begun = *self.looks.get_or_insert(now);
            self.until = Some((begun + SEEN).max(now + SEEN));
        }
    }
    /// All of it is over: she was stopped.
    pub fn stops(&mut self) {
        (self.now, self.looks, self.until) = (None, None, None);
        self.landing.landed();
    }
    /// What the edge says of it now; `works`: a task of hers goes on.
    pub fn say(&mut self, works: bool, now: Instant) -> Option<Say> {
        if let Some((_, say)) = &self.now {
            return Some(say.clone());
        }
        if self.looks.is_some() && (works || self.until.is_some_and(|at| now < at)) {
            return Some(Say::looks("Looking").opens(HERE));
        }
        (self.looks, self.until) = (None, None);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use violet::top::What;

    fn word(say: Option<Say>) -> String {
        match say.map(|s| s.what) {
            Some(What::Word { word, .. }) => word,
            _ => String::new(),
        }
    }

    #[test]
    fn a_touch_says_where_it_goes_in_a_word_that_fits() {
        assert_eq!((tapping("send").as_str(), tapping("Continue with Google").as_str()), ("Tapping Send", "Tapping Continue"));
        assert_eq!((tapping("Datenschutzeinstellungen").as_str(), tapping("").as_str(), tapping("\u{7}\n").as_str()), ("Tapping", "Tapping", "Tapping"));
        let say = says("gesture", &json!({"points": [600, 1280], "what": "Send"})).unwrap();
        assert_eq!(say.taps, Some((300, 640)));
        assert_eq!(say.wire(), r#"{"w":"Tapping Send","open":"/apps/agent","x":300,"y":640}"#);
        // a place outside the glass is at its edge; a finger that is drawn over it is no drop
        assert_eq!(says("gesture", &json!({"points": [-5, 99_999]})).unwrap().taps, Some((0, 800)));
        let swipe = says("gesture", &json!({"points": [100, 900, 100, 300]})).unwrap();
        assert!(swipe.taps.is_none() && word(Some(swipe)) == "Scrolling");
        assert!(says("list_apps", &json!({})).is_none() && says("front", &json!({})).is_none());
    }

    #[test]
    fn a_look_stands_as_long_as_the_work_and_never_too_short_to_be_seen() {
        let (mut h, t) = (Hands::default(), Instant::now());
        let at = |ms| t + Duration::from_millis(ms);
        h.begins(1, "screenshot", &json!({}), t);
        h.ends(1, at(40));
        assert_eq!(word(h.say(false, at(1_100))), "Looking");
        assert_eq!(word(h.say(false, at(1_300))), "", "one short look");
        // a task: she looks, touches, looks at what came of it, thinks, and goes on
        h.begins(2, "screenshot", &json!({}), at(2_000));
        h.ends(2, at(2_100));
        assert_eq!(word(h.say(true, at(9_000))), "Looking");
        h.begins(3, "gesture", &json!({"points": [10, 10], "what": "Add"}), at(9_100));
        assert_eq!(word(h.say(true, at(9_200))), "Tapping Add");
        h.ends(3, at(9_900));
        assert_eq!(word(h.say(true, at(10_000))), "Looking");
        h.stops();
        assert_eq!(word(h.say(true, at(10_010))), "", "stopped is over");
    }

    #[test]
    fn a_touch_waits_for_its_drop_but_not_for_ever() {
        let h = Hands::default();
        let (landing, before) = h.landing();
        let waits = std::thread::spawn(move || {
            let t = Instant::now();
            landing.wait(before);
            t.elapsed()
        });
        std::thread::sleep(Duration::from_millis(60));
        h.landed();
        assert!(waits.join().unwrap() < Duration::from_millis(400));
        let (landing, before) = h.landing();
        let t = Instant::now();
        landing.wait(before);
        assert!((Duration::from_millis(590)..Duration::from_millis(900)).contains(&t.elapsed()));
    }
}
