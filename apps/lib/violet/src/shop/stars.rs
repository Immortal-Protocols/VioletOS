//! The stars this phone gave, as on GitHub: one for a thing, and it can be taken back. GitHub keeps them in the name of who
//! is signed in on the paired Mac, so the phone's Agent carries the wish there (apps/open/agent/src/store.rs, `star`) and
//! brings back how it stands. The figure on the page changes at once; the list that comes later says what GitHub counted.
use crate::agent::Json;
use std::collections::HashMap;
use std::time::Instant;

#[cfg(not(test))]
const ASK: &str = "/tmp/.osstore.ask";
/// What the Agent puts there of what the Mac said (its `receive_store_mine`).
const SAID: &str = "/tmp/.osstore.mine";

#[derive(Default)]
pub struct Stars {
    file: String,
    /// By repository, in small letters: how many others there were when this phone gave its own.
    given: HashMap<String, u32>,
    /// Taken back since the last list: how many are left.
    back: HashMap<String, u32>,
    /// The wish that is on its way, by the name it went with.
    asked: String,
    /// GitHub did not take the one for this.
    pub refused: String,
    /// When the last one was given, or taken back.
    turned: Option<(Instant, bool)>,
}

/// The star fills from its middle, or empties into it, on a spring that does not swing; given, it comes out of the tap a little small
/// and swings once over its size (the spring of every key: touch.rs). After `RESTS` seconds all of it stands.
const FILLS: f32 = 0.18;
const SWINGS: (f32, f32) = (0.32, 0.40);
const SMALL: f32 = 0.80;
const RESTS: f32 = 0.80;

impl Stars {
    /// Those kept in `file` (this application's own in /data).
    pub fn load(file: &str) -> Stars {
        let kept = std::fs::read_to_string(file).unwrap_or_default();
        let given = kept.lines().filter_map(|l| l.split_once(' ')).filter_map(|(repo, n)| Some((repo.to_string(), n.parse().ok()?))).collect();
        Stars { file: file.into(), given, ..Stars::default() }
    }

    fn save(&self) {
        if self.file.is_empty() {
            return;
        }
        let mut lines: Vec<String> = self.given.iter().map(|(repo, n)| format!("{repo} {n}\n")).collect();
        lines.sort();
        let part = format!("{}.new", self.file);
        if std::fs::write(&part, lines.concat()).is_ok() {
            let _ = std::fs::rename(part, &self.file);
        }
    }

    pub fn given(&self, repo: &str) -> bool {
        self.given.contains_key(&repo.to_lowercase())
    }

    /// How many there are, this phone's own among them; `listed` is what the list said, which may be older than the tap.
    pub fn count(&self, repo: &str, listed: u32) -> u32 {
        let repo = repo.to_lowercase();
        match (self.given.get(&repo), self.back.get(&repo)) {
            (Some(others), _) => listed.max(others + 1),
            (None, Some(left)) => listed.min(*left),
            _ => listed,
        }
    }

    /// Give it, or take it back, and say so to the Mac. Whether it is given now.
    pub fn turn(&mut self, repo: &str, listed: u32) -> bool {
        let on = !self.given(repo);
        self.set(repo, listed, on);
        self.refused.clear();
        self.turned = Some((crate::frame::time(), on));
        // (stars that are kept nowhere are nobody's: a test's)
        self.asked = if self.file.is_empty() { String::new() } else { tell(repo, on) };
        on
    }

    fn set(&mut self, repo: &str, listed: u32, on: bool) {
        let shown = self.count(repo, listed);
        let repo = repo.to_lowercase();
        if on {
            let others = self.back.remove(&repo).unwrap_or(listed);
            self.given.insert(repo, others);
        } else if self.given.remove(&repo).is_some() {
            self.back.insert(repo, shown.saturating_sub(1));
        }
        self.save();
    }

    /// A wish has no answer yet.
    pub fn waiting(&self) -> bool {
        !self.asked.is_empty()
    }

    /// A new list came: it knows what was taken back.
    pub fn listed(&mut self) {
        self.back.clear();
    }

    /// What the Mac said of the last one: GitHub took it, or it stands as before. True when a page looks different now.
    pub fn hear(&mut self) -> bool {
        std::fs::read_to_string(SAID).is_ok_and(|raw| self.heard(&raw))
    }
    fn heard(&mut self, raw: &str) -> bool {
        let Some(said) = Json::parse(raw).and_then(|j| j.get("star").cloned()) else { return false };
        let text = |k: &str| said.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let on = said.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
        let taken = said.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
        let repo = text("repo");
        // (an answer to an older wish says nothing about this one)
        if self.asked.is_empty() || text("as") != self.asked || repo.is_empty() {
            return false;
        }
        self.asked.clear();
        if taken || self.given(&repo) == on {
            return false;
        }
        // (`on` is how it stands on GitHub)
        let others = self.given.get(&repo.to_lowercase()).copied();
        self.set(&repo, others.unwrap_or(0), on);
        if let Some(n) = others {
            self.back.insert(repo.to_lowercase(), n);
        }
        self.refused = repo;
        true
    }

    /// How full the star is that was tapped just now, 0 to 1, and how large. None: it rests, and is full or not.
    pub fn look(&self) -> Option<(f32, f32)> {
        let (at, on) = self.turned?;
        let t = crate::frame::time().saturating_duration_since(at).as_secs_f32();
        (t < RESTS).then(|| turning(t, on))
    }
    pub fn moving(&self) -> bool {
        self.look().is_some()
    }
}

/// The star `t` seconds after it was given (`on`) or taken back: how full it is and how large.
pub fn turning(t: f32, on: bool) -> (f32, f32) {
    let w = std::f32::consts::TAU / FILLS;
    let left = (1.0 + w * t) * (-w * t).exp();
    if !on {
        return (left, 1.0);
    }
    let (w, z) = (std::f32::consts::TAU / SWINGS.0, SWINGS.1);
    let wd = w * (1.0 - z * z).sqrt();
    let off = (-z * w * t).exp() * ((wd * t).cos() + z * w / wd * (wd * t).sin());
    (1.0 - left, 1.0 - (1.0 - SMALL) * off)
}

/// The wish, handed to the Agent: the name it goes with.
#[cfg(not(test))]
fn tell(repo: &str, on: bool) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let name = format!("{}-s{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed));
    let part = format!("{ASK}.{}", std::process::id());
    let wish = format!("{{\"ask\":\"star\",\"repo\":{},\"on\":{on},\"as\":{}}}", crate::agent::quote(repo), crate::agent::quote(&name));
    if std::fs::write(&part, wish).and_then(|_| std::fs::rename(&part, ASK)).is_ok() {
        crate::sys(&format!("set agent.cmd {name}:store"));
    }
    name
}
#[cfg(test)]
fn tell(_: &str, on: bool) -> String {
    format!("wish-{on}")
}

/// Whether the Mac is there: `agent.ui` is "PAIRED|PHASE|LEVEL".
pub fn paired() -> bool {
    crate::sys("get agent.ui").starts_with("1|")
}

/// The number the Agent counts up when it has something new from the Mac; None while it does not run.
pub fn news() -> Option<u64> {
    crate::sys("get agent.store").trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_star_is_given_once_and_can_be_taken_back() {
        let mut s = Stars::default();
        assert_eq!((s.given("Ann/Snow"), s.count("Ann/Snow", 12)), (false, 12));
        assert!(s.turn("Ann/Snow", 12));
        assert_eq!((s.given("ann/snow"), s.count("ann/snow", 12)), (true, 13), "at once, before GitHub's list knows");
        // the list has it now, and two more
        s.listed();
        assert_eq!(s.count("ann/snow", 15), 15, "its own is counted once");
        assert!(!s.turn("ann/snow", 15));
        assert_eq!((s.given("ann/snow"), s.count("ann/snow", 15)), (false, 14));
        assert!(s.turn("ann/snow", 15));
        assert_eq!(s.count("ann/snow", 15), 15, "and given again");
        s.turn("ann/snow", 15);
        s.listed();
        assert_eq!(s.count("ann/snow", 14), 14);
        assert_eq!(s.count("bo/rain", 0), 0);
    }

    #[test]
    fn a_star_fills_from_nothing_swings_once_and_rests() {
        let way = |on: bool| (0..=800).step_by(8).map(|ms| turning(ms as f32 / 1000.0, on)).collect::<Vec<_>>();
        let given = way(true);
        assert_eq!(given[0], (0.0, SMALL));
        assert!(given.windows(2).all(|w| w[1].0 >= w[0].0 && w[1].0 <= 1.0), "it only fills");
        assert!(given[23].0 > 0.97, "within 180 ms: {}", given[23].0);
        let most = given.iter().map(|s| s.1).fold(0.0, f32::max);
        assert!((1.03..1.07).contains(&most), "once over its size: {most}");
        assert!(given[60..].iter().all(|s| (s.1 - 1.0).abs() < 0.02) && (given[100].1 - 1.0).abs() < 0.002, "{:?}", given[100]);
        let back = way(false);
        assert!(back[0] == (1.0, 1.0) && back[100].0 < 0.001 && back.iter().all(|s| s.1 == 1.0), "taken back it empties, and does not jump");
        // and what is drawn afterwards is what stood there last
        let mut s = Stars::default();
        assert_eq!(s.look(), None);
        s.turn("ann/snow", 1);
        assert!(s.moving() && s.look().is_some_and(|l| l.0 < 0.9));
    }

    #[test]
    fn what_github_did_not_take_is_not_shown_as_given() {
        let file = std::env::temp_dir().join(format!("violet-stars-refused-{}", std::process::id())).display().to_string();
        let mut s = Stars::load(&file);
        s.turn("ann/snow", 4);
        assert!(!s.heard(r#"{"made":[],"star":{"repo":"ann/snow","on":false,"ok":false,"as":"another"}}"#), "an older wish");
        assert!(!s.heard(r#"{"made":[],"star":{"repo":"ann/snow","on":true,"ok":true,"as":"wish-true"}}"#), "it did");
        assert!(s.given("ann/snow"));
        s.turn("ann/snow", 5);
        s.turn("ann/snow", 5);
        assert!(s.heard(r#"{"made":[],"star":{"repo":"ann/snow","on":false,"ok":false,"as":"wish-true"}}"#));
        assert_eq!((s.given("ann/snow"), s.count("ann/snow", 4), s.refused.as_str()), (false, 4, "ann/snow"));
        assert!(!s.heard(r#"{"made":[]}"#) && !s.heard("nothing"));
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn they_are_kept() {
        let file = std::env::temp_dir().join(format!("violet-stars-{}", std::process::id())).display().to_string();
        let mut s = Stars::load(&file);
        s.turn("Ann/Snow", 3);
        s.turn("bo/rain", 0);
        s.turn("bo/rain", 0);
        let s = Stars::load(&file);
        assert_eq!((s.given("ann/snow"), s.given("bo/rain"), s.count("ann/snow", 0)), (true, false, 4));
        let _ = std::fs::remove_file(file);
    }
}
