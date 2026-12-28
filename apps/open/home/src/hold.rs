//! A tile that is held. The owner, 28 December, of the black body with Edit, Open source and Delete that came out of it (770): "I don't want to have this hold on the home widget. When on the home, widget shaking with the bottom
//! remove and open source button" (773). So nothing is asked: after `HOLDS` the tile lifts under the finger, is felt, and is in the hand; the others can be moved too from then on (board.rs; they do not wiggle, the owner found that "super weird"), and at the foot stand Remove and Open source (bins.rs).
//!
//! It lifts with the next picture. What that wants is made while the finger rests, from `ASKS` on: the pictures of all tiles in sight, one or two for every picture of the panel, and what the phone says of its apps (`Knows`), asked
//! beside all that. (Made all at once as it lifted they took 30 to 48 ms on the phone, and Home stood still for that.)
use std::time::{Duration, Instant};

use crate::app_remove::Way;
use violet::faceplate::{self as fp, spring::Motion};

/// A tile is held after so long. (It was half a second: so long that one begins to wonder.)
pub const HOLDS: Duration = Duration::from_millis(350);
/// After so long on it all is made ready for that.
pub const ASKS: Duration = Duration::from_millis(110);

// ---------------------------------------------------------------- what can be done with an app

/// What can be done with an app, beside that its tile can be moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Can {
    /// It can go: with all it keeps, or only its tile.
    pub go: Option<Way>,
    /// It is one's own: its source can be open.
    pub open: bool,
}

/// What the phone says about its apps, asked once for all of them.
#[derive(Clone, Default)]
pub struct Knows {
    pub mine: Vec<String>,
    pub installed: String,
    pub manifests: String,
}
impl Knows {
    /// Asked beside everything else, as soon as a finger stays on a tile (`ASKS`): the phone takes some milliseconds for each of these.
    pub fn asks() -> std::sync::mpsc::Receiver<Knows> {
        let (tell, hears) = std::sync::mpsc::channel();
        std::thread::spawn(move || tell.send(Knows::ask()));
        hears
    }
    pub fn ask() -> Knows {
        Knows { mine: own(&violet::sys("get fp.mineApps"), &violet::top::all("get-prefix fp.mine.")), installed: violet::sys("installed"), manifests: std::fs::read_to_string("/apps/.manifests").unwrap_or_default() }
    }
    pub fn can(&self, name: &str) -> Can {
        let stays = crate::edit::protected(name) || name.starts_with(crate::edit::SUGGEST);
        let deleted = crate::app_remove::can_delete(name, &self.installed, &self.manifests);
        Can { go: (!stays).then_some(if deleted { Way::Deleted } else { Way::Off }), open: self.mine.iter().any(|n| n == name) }
    }
}
/// One's own applications: those made here (`fp.mineApps`), and those the App Store knows as one's own (`fp.mine.ID`, one each; what has another point in its name says something of one: store/src/front.rs `tells_whose`).
fn own(made: &str, known: &str) -> Vec<String> {
    let made = Some(made.trim()).filter(|v| !v.starts_with("error")).unwrap_or_default();
    let known = known.lines().filter_map(|l| l.trim().strip_prefix("fp.mine.")?.split_once('=')).filter(|(id, is)| !id.contains('.') && !matches!(is.trim(), "" | "-")).map(|k| k.0);
    let mut all: Vec<String> = made.split(',').filter(|s| !matches!(*s, "" | "-")).chain(known).map(String::from).collect();
    all.sort();
    all.dedup();
    all
}

/// To the page of one's own application `name` in the App Store: its code, its versions and what others made of it are there, or how it is put there (store/src/own.rs `facts`).
pub fn to_the_store(name: &str) {
    let went = violet::sys(&format!("set ui.store {name}")).trim() == "ok" && violet::sys("open /apps/store").trim() == "ok";
    println!("home: {name} in the App Store: {}", if went { "there" } else { "no" });
    if !went {
        let _ = violet::sys("set ui.store -");
    }
}

// ---------------------------------------------------------------- what moves

pub fn still() -> bool {
    fp::look().settings.is("reduce", "on")
}
/// It goes there, from the moment `now` on; at once for somebody who wants nothing to move.
pub fn aims(m: &mut Motion, to: f32, now: Instant) {
    if still() { m.set(to) } else { m.aim_at(to, now) }
}

/// Whether the finger that is about to be taken for a hold has let go already, and nobody has heard it yet: a turn of the loop that takes half a second (the pictures of
/// an application just installed; a slow machine in an emulator) reads the end of a tap only after it, and a tap that is heard late is still a tap. It opened the menu
/// instead of the application. What waits is taken over in its order, for the turns to come.
pub fn let_go(waits: &mut std::collections::VecDeque<violet::Event>, next: impl FnMut() -> Option<violet::Event>) -> bool {
    waits.extend(std::iter::from_fn(next));
    waits.iter().any(|e| e.kind == violet::device::TOUCH_UP)
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::device::{TOUCH_MOVE, TOUCH_UP};

    /// A tap whose end waits unread is no hold, and nothing of what waits is lost or changes places.
    #[test]
    fn a_tap_that_is_heard_late_is_no_hold() {
        use violet::device::LIFECYCLE;
        let e = |kind, x| violet::Event { t_us: 0, kind, code: 0, x, y: 0, value: 0 };
        for (waiting, up) in [(vec![], false), (vec![e(TOUCH_MOVE, 1), e(TOUCH_MOVE, 2)], false), (vec![e(LIFECYCLE, 3)], false), (vec![e(TOUCH_MOVE, 1), e(TOUCH_UP, 2), e(LIFECYCLE, 3)], true)] {
            let mut waits = std::collections::VecDeque::from([e(LIFECYCLE, 0)]);
            let mut more = waiting.iter().copied();
            assert_eq!(let_go(&mut waits, || more.next()), up);
            assert_eq!(waits.iter().map(|e| (e.kind, e.x)).collect::<Vec<_>>(), std::iter::once((LIFECYCLE, 0)).chain(waiting.iter().map(|e| (e.kind, e.x))).collect::<Vec<_>>());
        }
    }

    /// An app one installed goes from the phone, one of the phone's own only from Home, and one that has to stay stays; only one's own can be open.
    #[test]
    fn what_can_be_done_with_an_app() {
        let knows = Knows { mine: own("tide,rounds\n", "fp.mine.drive=clock\nfp.mine.drive.out=3|0|0\nfp.mine.gone=-\nfp.mine.tide=wind\n"), installed: "tide\t12\tTide Table\npond\t40\tPond\n".into(), manifests: "@compass\n".into() };
        assert_eq!(knows.mine, ["drive", "rounds", "tide"], "made here, or known to the App Store as one's own");
        let can = |go, open| Can { go, open };
        assert_eq!([knows.can("tide"), knows.can("pond"), knows.can("compass"), knows.can("settings"), knows.can("store")], [can(Some(Way::Deleted), true), can(Some(Way::Deleted), false), can(Some(Way::Off), false), can(None, false), can(None, false)]);
        assert_eq!(own("error unset\n", "error\n"), Vec::<String>::new());
    }
}
