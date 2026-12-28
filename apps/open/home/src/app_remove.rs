//! What is thrown away on Home, into the trash at the foot of the glass (bins.rs): an app somebody installed is deleted with all it keeps, one of the phone's own only leaves Home. (The owner, 27 December: "a trash … that
//! you can drag it in"; and of what was thrown away: it stays at the edge, "to undo that you can click on that and pull it back".)
//!
//! **No box asks.** The trash keeps it for `KEEPS`, and until then nothing has been done to it: it only has no tile. It is back at once, whatever it is. Then, or as soon as Home is left or something else is thrown in, it is
//! owed. An app can be deleted only while Home is in front; so what is owed waits for that, and is written down with Home's layout (`Layout::thrown`): Home that ends meanwhile, or a phone that starts anew, does it then. It is
//! never half done: until the phone says that an app is gone, all of it is there.
use crate::edit::{self, Layout};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// So long the trash keeps something.
pub const KEEPS: Duration = Duration::from_secs(7);
/// The phone did not want to delete it just now: asked again after so long.
const AGAIN: Duration = Duration::from_secs(3);

/// Exact installed name only. Packages and built-in apps stay protected.
pub fn can_delete(id: &str, installed: &str, manifests: &str) -> bool {
    if !(1..=23).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        || edit::protected(id) || edit::image_apps(manifests).contains(id) {
        return false;
    }
    installed.lines().any(|line| {
        let fields: Vec<_> = line.split('\t').collect();
        fields.len() >= 3 && fields[0] == id && fields.get(3) != Some(&"package")
    })
}

/// How a tile goes: it is not on Home any more, and the app and what it holds stay; or all of it is deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    Off,
    Deleted,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thrown {
    pub id: String,
    pub title: String,
    pub way: Way,
}

/// What the trash keeps: how the tiles stood with it, and how they stand without it.
struct Kept {
    id: String,
    before: Vec<String>,
    after: Vec<String>,
    until: Instant,
}
#[derive(Default)]
pub struct Throws {
    kept: Option<Kept>,
    /// The app that is being deleted, and what the phone says to it.
    doing: Option<(Thrown, Receiver<String>)>,
    again: Option<Instant>,
}
/// What came of it, for main.rs.
#[derive(Debug, PartialEq, Eq)]
pub enum Came {
    /// It cannot be had back any more.
    Over,
    /// It is gone; `deleted`: from the phone, too.
    Gone { id: String, deleted: bool },
    /// It could not be deleted: it is on Home again.
    Stays { id: String, title: String, why: String },
}

impl Throws {
    /// It lies in the trash. What lay there before cannot be had back any more.
    pub fn throw(&mut self, layout: &mut Layout, it: Thrown, before: Vec<String>, after: Vec<String>, now: Instant) {
        self.kept = Some(Kept { id: it.id.clone(), before, after, until: now + KEEPS });
        layout.thrown.retain(|t| t.id != it.id);
        layout.thrown.push(it);
        saves(layout);
    }
    pub fn keeps(&self) -> bool {
        self.kept.is_some()
    }
    /// It is wanted back: it has its place again.
    pub fn back(&mut self, layout: &mut Layout) -> Option<String> {
        let k = self.kept.take()?;
        layout.thrown.retain(|t| t.id != k.id);
        layout.put_back(&k.id, &k.before, &k.after);
        saves(layout);
        Some(k.id)
    }
    /// Home is left: nothing can be had back any more.
    pub fn left(&mut self) {
        self.kept = None;
    }

    /// When there is something to do: now, or after so long.
    pub fn due(&self, layout: &Layout, front: bool, now: Instant) -> Option<Duration> {
        let after = |at: Instant| at.saturating_duration_since(now);
        if self.doing.is_some() {
            return Some(Duration::from_millis(33));
        }
        let owed = self.owed(layout, front).map(|_| self.again.map_or(Duration::ZERO, after));
        self.kept.as_ref().map(|k| after(k.until)).into_iter().chain(owed).min()
    }
    fn owed<'a>(&self, layout: &'a Layout, front: bool) -> Option<&'a Thrown> {
        layout.thrown.iter().find(|t| self.kept.as_ref().is_none_or(|k| k.id != t.id) && (front || t.way == Way::Off))
    }
    /// What is owed is done, one after the other. `front`: Home is in front; `delete` begins to delete an app, and gives what the phone says to it.
    pub fn turn(&mut self, layout: &mut Layout, front: bool, now: Instant, delete: impl FnOnce(&str) -> Receiver<String>) -> Option<Came> {
        if self.kept.take_if(|k| now >= k.until).is_some() {
            return Some(Came::Over);
        }
        if let Some((it, hears)) = self.doing.take() {
            return match hears.try_recv() {
                Err(TryRecvError::Empty) => {
                    self.doing = Some((it, hears));
                    None
                }
                Ok(answer) => self.answered(layout, it, answer.trim(), now),
                Err(TryRecvError::Disconnected) => self.answered(layout, it, "", now),
            };
        }
        if self.again.is_some_and(|at| now < at) {
            return None;
        }
        self.again = None;
        let it = self.owed(layout, front)?.clone();
        if it.way == Way::Off {
            layout.take_off(&it.id);
            return Some(self.gone(layout, it));
        }
        let hears = delete(&it.id);
        self.doing = Some((it, hears));
        None
    }
    fn answered(&mut self, layout: &mut Layout, it: Thrown, answer: &str, now: Instant) -> Option<Came> {
        if answer.starts_with("ok") {
            return Some(self.gone(layout, it));
        }
        if answer.starts_with("error not allowed") {
            self.again = Some(now + AGAIN);
            return None;
        }
        self.gone(layout, it.clone());
        let why = answer.strip_prefix("error ").unwrap_or(answer).trim_end_matches('.');
        let why = if why.is_empty() { "The phone did not answer".into() } else { format!("The phone said: {}", why.chars().take(90).collect::<String>()) };
        Some(Came::Stays { id: it.id, title: it.title, why })
    }
    fn gone(&self, layout: &mut Layout, it: Thrown) -> Came {
        layout.thrown.retain(|t| t.id != it.id);
        saves(layout);
        Came::Gone { deleted: it.way == Way::Deleted, id: it.id }
    }
}
fn saves(layout: &Layout) {
    if let Err(err) = layout.save() {
        println!("home: layout save: {err}");
    }
}

/// The app `id` is deleted, beside everything else that goes on. One that is not there any more is gone, too.
pub fn delete(id: &str) -> Receiver<String> {
    let (tell, hears) = std::sync::mpsc::channel();
    let id = id.to_string();
    std::thread::spawn(move || {
        let answer = violet::sys(&format!("uninstall {id}"));
        println!("home: uninstall {id} -> {}", answer.trim());
        let gone = answer.starts_with("error") && !answer.starts_with("error not allowed") && {
            let all = violet::sys("installed");
            !all.starts_with("error") && !all.lines().any(|l| l.split('\t').next() == Some(id.as_str()))
        };
        let _ = tell.send(if gone { "ok".into() } else { answer });
    });
    hears
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::App;
    use std::collections::HashSet;

    #[test]
    fn eligibility_requires_exact_nonpackage_install_and_protects_image() {
        let list = "test\t12\tTest\npython\t42\tPython\tpackage\nsettings\t4\tSettings\n";
        assert!(can_delete("test", list, "@notes\n"));
        for id in ["tes", "test extra", "python", "settings", "../test"] {
            assert!(!can_delete(id, list, ""));
        }
        assert!(!can_delete("test", list, "@test\n"));
    }

    const ALL: [&str; 4] = ["notes", "tide", "music", "pond"];
    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }
    fn on_home(layout: &Layout) -> Vec<String> {
        let apps: Vec<App> = ALL.iter().map(|n| App { name: n.to_string(), title: n.to_string() }).collect();
        layout.visible_on(&apps, 0, &HashSet::from(["notes".to_string(), "music".to_string()]), false).into_iter().map(|a| a.name).filter(|n| !n.starts_with(edit::SUGGEST)).collect()
    }
    /// Home with four apps, and one of them thrown away at `now`.
    fn thrown(id: &str, way: Way, now: Instant) -> (Throws, Layout) {
        let mut layout = Layout::default();
        layout.order = names(&ALL);
        let mut t = Throws::default();
        throw(&mut t, &mut layout, id, way, now);
        (t, layout)
    }
    fn throw(t: &mut Throws, layout: &mut Layout, id: &str, way: Way, now: Instant) {
        let before = on_home(layout);
        let after: Vec<String> = before.iter().filter(|n| *n != id).cloned().collect();
        t.throw(layout, Thrown { id: id.into(), title: id.into(), way }, before, after.clone(), now);
        layout.order = after;
    }
    fn says(answer: &str) -> Receiver<String> {
        let (tell, hears) = std::sync::mpsc::channel();
        tell.send(answer.to_string()).unwrap();
        hears
    }
    fn nobody(id: &str) -> Receiver<String> {
        panic!("{id} is not deleted yet")
    }

    /// For seven seconds it only has no tile: nothing was deleted, and it is back where it stood. After that it is gone for good.
    #[test]
    fn the_trash_keeps_it_for_seven_seconds() {
        let _look = violet::faceplate::look::hold_worn();
        let now = Instant::now();
        for way in [Way::Deleted, Way::Off] {
            let (mut t, mut layout) = thrown("tide", way, now);
            assert_eq!((on_home(&layout), t.due(&layout, true, now)), (names(&["notes", "music", "pond"]), Some(KEEPS)));
            assert_eq!(t.turn(&mut layout, true, now + Duration::from_millis(6900), nobody), None);
            assert_eq!(t.back(&mut layout).as_deref(), Some("tide"));
            assert!(on_home(&layout) == names(&ALL) && layout.hidden.is_empty() && layout.thrown.is_empty());
            assert!(t.back(&mut layout).is_none() && t.due(&layout, true, now).is_none());
        }
        let (mut t, mut layout) = thrown("tide", Way::Deleted, now);
        let late = now + KEEPS;
        assert_eq!(t.turn(&mut layout, true, late, nobody), Some(Came::Over));
        assert!(t.back(&mut layout).is_none());
        assert_eq!(t.turn(&mut layout, true, late, |_| says("ok\n")), None);
        assert_eq!(t.turn(&mut layout, true, late, nobody), Some(Came::Gone { id: "tide".into(), deleted: true }));
        assert!(layout.thrown.is_empty() && !layout.hidden.contains("tide"));
        // one of the phone's own is only not on Home any more, and nobody is asked
        let (mut t, mut layout) = thrown("music", Way::Off, now);
        assert_eq!((t.turn(&mut layout, false, late, nobody), t.turn(&mut layout, false, late, nobody)), (Some(Came::Over), Some(Came::Gone { id: "music".into(), deleted: false })));
        assert!(layout.hidden.contains("music") && on_home(&layout) == names(&["notes", "tide", "pond"]));
    }

    /// Something else is thrown in, or Home is left: the first is deleted, and only while Home is in front. A phone that starts meanwhile knows what it owes.
    #[test]
    fn what_is_owed_is_done_when_it_can_be() {
        let _look = violet::faceplate::look::hold_worn();
        let now = Instant::now();
        let (mut t, mut layout) = thrown("tide", Way::Deleted, now);
        throw(&mut t, &mut layout, "pond", Way::Deleted, now);
        assert_eq!(on_home(&layout), names(&["notes", "music"]));
        assert_eq!(t.turn(&mut layout, true, now, |id| { assert_eq!(id, "tide"); says("ok") }), None);
        assert_eq!(t.turn(&mut layout, true, now, nobody), Some(Came::Gone { id: "tide".into(), deleted: true }));
        // Home is left: pond waits until it is in front again, and has no tile meanwhile
        t.left();
        assert_eq!((t.turn(&mut layout, false, now, nobody), t.due(&layout, false, now)), (None, None));
        let kept = serde_json::to_vec(&layout).unwrap();
        let mut again: Layout = serde_json::from_slice(&kept).unwrap();
        assert!(!on_home(&again).contains(&"pond".to_string()));
        let mut t = Throws::default();
        assert_eq!((t.due(&again, true, now), t.turn(&mut again, true, now, |_| says("error not allowed"))), (Some(Duration::ZERO), None));
        // (not just now: asked again a little later)
        assert_eq!(t.turn(&mut again, true, now, nobody), None);
        assert_eq!((t.due(&again, true, now), t.turn(&mut again, true, now, nobody)), (Some(AGAIN), None));
        assert_eq!(t.turn(&mut again, true, now + AGAIN, |_| says("ok")), None);
        assert_eq!(t.turn(&mut again, true, now + AGAIN, nobody), Some(Came::Gone { id: "pond".into(), deleted: true }));
        assert!(t.due(&again, true, now).is_none());
    }

    /// The phone could not delete it: it has its tile again, and one is told why.
    #[test]
    fn what_could_not_be_deleted_is_there_again() {
        let _look = violet::faceplate::look::hold_worn();
        let now = Instant::now();
        for (answer, why) in [("error write failed.", "The phone said: write failed"), ("", "The phone did not answer")] {
            let (mut t, mut layout) = thrown("tide", Way::Deleted, now);
            t.left();
            assert_eq!(t.turn(&mut layout, true, now, |_| says(answer)), None);
            assert_eq!(t.turn(&mut layout, true, now, nobody), Some(Came::Stays { id: "tide".into(), title: "tide".into(), why: why.into() }));
            assert!(on_home(&layout).contains(&"tide".to_string()));
        }
    }
}
