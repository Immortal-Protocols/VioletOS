//! Which pictures the store has to have, and when. There are two of what comes with the phone: as small as a list shows it (ships.rs `TWO`, `THREE`), of which all are there soon after the store was opened, and as large as its page does (`LARGE`), each
//! as much to read and to hold as five of the others. A page comes in with its pictures on it, so the large ones of all that is in sight are read before anybody asks for them.
//!
//! On the first page they wait until nothing has moved for a moment, and what was read stays meanwhile. (Every letter in the search brought other phones into sight, sixteen large pictures with the first one where three are beside each other, and
//! let go of those of the letter before, all of it while the phones went to their places. The owner's phone, 28 December: 12 of 37 pictures of that movement took longer than 20 ms, up to 47.)
use crate::app::{App, El, Hit, Scr};
use std::time::{Duration, Instant};
use violet::faceplate::Typography;

/// So many pictures are asked for before anybody sees them, each only as large as a list shows it (ships.rs `TWO`, `THREE`): all the store comes with, so a finger that throws the first page finds none empty.
/// (What is not among them is let go of as soon as there are too many: it was 30 while there were 28 looks, and with 33 three went whenever somebody typed a letter. A test asks that it is enough.)
pub const AHEAD: usize = 50;
/// So many of the large ones are read before the rest of the small ones: those of the first phones. The others come after them. (Each picture takes the phone some 64 ms, so there are 46 in the three seconds in which all of the first page is to be there.
/// Three across, the small ones of all 33 looks and the large ones of twelve phones and what they had before are more than that, and whoever threw the page to its end found it empty there.) A finger that comes down on a phone has its large one at once all the same.
const FIRST: usize = 4;
/// Nothing on the first page has moved for so long: whoever looks at it may touch one of its phones now. While one types that is longer than from a letter to the next.
const RESTS: Duration = Duration::from_millis(300);
const TYPED: Duration = Duration::from_millis(700);

/// All that says which pictures the first page wants: how far down it is, what is on it, as of when, whether the large ones are wanted, and the one a finger is on.
type Looked = (i32, (usize, bool, bool, usize, String), u32, bool, Option<Hit>);

#[derive(Default)]
pub struct Wants {
    /// For what they were worked out last.
    looked: Option<Looked>,
    /// The large ones, and what else a page would show that may be opened.
    large: Vec<String>,
    /// When the first page moved last.
    moved: Option<Instant>,
}
impl Wants {
    /// Those that have to be there, first what one looks at, and those that may be seen soon. None: the same as the last time.
    pub fn now(&mut self, app: &App, f: &Typography, asof: u32, now: Instant) -> Option<[Vec<String>; 2]> {
        let first = app.scr() == Scr::Main;
        if !first {
            let (mut near, seen) = near(app, f);
            self.large = app.wanted(&seen);
            self.looked = None;
            near.extend(self.large.iter().cloned());
            return Some([near, Vec::new()]);
        }
        if app.front.moving() || app.list_ref().moving() || app.list_ref().tracking() {
            self.moved = Some(now);
        }
        let long = if app.front.typing() { TYPED } else { RESTS };
        let rests = self.moved.is_none_or(|at| now.saturating_duration_since(at) >= long);
        // (a finger that comes down on a phone opens its page: that one is wanted now)
        let on = app.pressed.filter(|h| matches!(h, Hit::Item(_)));
        let looked = Some(((app.list_ref().shown() / 60.0) as i32, app.looks_at(), asof, rests, on));
        if self.looked == looked {
            return None;
        }
        self.looked = looked;
        let (mut near, seen) = near(app, f);
        if let Some(Hit::Item(n)) = on {
            let more = app.wanted(&[n]).into_iter().filter(|p| !self.large.contains(p)).collect::<Vec<_>>();
            self.large.splice(0..0, more);
        } else if rests {
            self.large = app.wanted(&seen);
        }
        near.extend(self.large.iter().take(FIRST).cloned());
        // (what a finger, the bar or a letter may bring in stands there with its picture on it)
        let soon: Vec<String> = app.soon().into_iter().filter(|p| !near.contains(p)).take(AHEAD).collect();
        let soon = soon.into_iter().chain(self.large.iter().skip(FIRST).filter(|p| !near.contains(p)).cloned()).collect();
        Some([near, soon])
    }
}

/// The pictures of the phones on the page and of the ones a finger brings next, and of the moments behind them; and what is in sight, as a name or as a phone.
fn near(app: &App, f: &Typography) -> (Vec<String>, Vec<u16>) {
    let page = app.page(f, app.scr());
    let off = app.list_ref().shown();
    let mut near: Vec<String> = page
        .put
        .iter()
        .filter(|p| p.y < off + 1100.0 && p.y + p.h > off - 200.0)
        .filter_map(|p| if let El::Phone { pic, .. } = &p.el { Some(pic.clone()) } else { None })
        .collect();
    let seen = page.put.iter().filter(|p| p.y < off + 800.0 && p.y + p.h > off).filter_map(|p| if let (El::Row { .. } | El::Phone { .. }, Some(Hit::Item(n))) = (&p.el, p.hit) { Some(n) } else { None }).collect();
    if app.scr() == Scr::Time {
        // (those that can be seen, and as many more as a flick brings: a phone may have been sixty things)
        near.extend(app.time.moments().iter().skip(app.time.chosen().saturating_sub(4)).take(14).flat_map(|m| [app.picture_of(m), app.home_of(m)]));
    }
    if app.scr() == Scr::Main {
        // (those Time Machine opens on)
        near.extend(app.time.moments().iter().take(6).map(|m| app.picture_of(m)));
    }
    near.push("home".into());
    (near, seen)
}
