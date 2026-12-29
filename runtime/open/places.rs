//! Where what is in front came from, and so where it goes. One rule for every application and every way out of it (the swipe up from the
//! bottom, `home` without a finger, a key of its own that leaves it):
//!
//! **What came from a place goes back to that place.**
//!
//! | It came out of | It goes |
//! | --- | --- |
//! | a sign on Home, or Home's own key for Violet | into that sign or key |
//! | the phone's top edge: pulled on until all of it is Violet's, a touch or a pull on her word, a message or a tile of the control center | up, into the top edge |
//! | the right side: the swipe in from the right edge, the power key | to the right side |
//! | a place on the page of another application (`open-here`): the phone an app stands in on My Violet's page, the key of an application that leads to Violet | into that place, and that page is in front again |
//! | another application, or nothing one has seen | into its sign, if Home shows one, else the middle of the glass; Violet up into the top edge, where her word is (to the right side for whoever has "At the side" from the OS Store: `Side`) |
//! | a place that is not there any more | the same |
//!
//! (25 December, the owner: "access the agent from the top and then go back, then it should also go back to that when you exit. … But when I
//! access the agent via the right side and open it to that, then it should also close to that. So it should have universal, good, specific
//! architecture rules for that.")
//!
//! It is remembered per visit: from when an application comes in front until Home is there again. One that steps aside for a moment and comes
//! back by itself (Violet, who looks at the application one came from) is still on the same visit. How it goes is app_motion.rs's (into a sign,
//! or up: curtain.rs) and Display's (to the right side); moving.rs asks here which.
//!
//! No screen and no process is here: tests/integration/scenarios/places.rs runs it as the phone does.
use super::app_motion::Tile;
use alloc::string::String;
use alloc::vec::Vec;

/// Where an application came from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Place {
    /// A sign on Home, or Home's key for Violet, as it stood there.
    Sign(Tile),
    /// The phone's top edge (topedge.rs).
    Top,
    /// The right side, where Display has Violet's liquid.
    Side,
    /// A place on the page of another application (its process), which had it come out of there. (26 December, the owner, of My Violet: "to open you
    /// just click on the phone … and when you exit the app again you don't go to Home but back to that screen.")
    Page { of: u32, at: Spot },
    /// Another application, or the phone itself.
    #[default]
    Other,
}

/// Where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Sign(Tile),
    Up,
    Side,
    /// Into its place on the page of that application, which is in front again then.
    Page { of: u32, at: Spot },
    /// The middle of the glass: there is nothing to see it go into.
    Middle,
}

/// Who asks for an application to be opened.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asks {
    /// The process, and whether it is the one in front.
    pub pid: u32,
    pub front: bool,
    /// It is the phone's top edge.
    pub edge: bool,
    /// It is Home, in front, and this is the sign that was touched there.
    pub sign: Option<Tile>,
    /// It is any other application, in front, and this is the place on its page that was touched.
    pub here: Option<Spot>,
}

/// A place on the page of an application that another one comes out of: its screen there, how round that is, and how wide what stands round it is
/// and goes along with it, a phone's body (0: nothing does). All of it leaves its place with the window, and is there again when that is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub tile: Tile,
    pub corner: i32,
    pub edge: i32,
}
impl Spot {
    /// X Y W H CORNER EDGE (device px).
    pub fn read(words: &mut core::str::SplitWhitespace<'_>) -> Option<Spot> {
        let tile = Tile::read(words)?;
        let mut next = || words.next()?.parse::<i32>().ok();
        let (corner, edge) = (next()?, next()?);
        ((0..=tile.w.min(tile.h) / 2).contains(&corner) && (0..=WIDEST).contains(&edge)).then_some(Spot { tile, corner, edge })
    }
}
/// Nothing that stands round a phone on a page is wider than this.
const WIDEST: i32 = 40;

/// Violet's application: the only one that the right side has.
pub const VIOLET: &str = "/apps/agent";

/// She begins to come out of the right side: Display says so as the finger lets go, and she comes for certain from then on. What the phone's top
/// edge is told at once, before she is started and before she is in front: it has nothing of hers to say while she comes over the glass. (The
/// words it hears of every application that comes in front.)
pub fn she_comes() -> String {
    String::from("front ") + VIOLET
}

/// What one is told at the top edge leads somewhere at once: whoever said it opens that within this (ns), and it comes from there.
const LEADS: u64 = 2_000_000_000;

/// Violet's black at the right side of the glass: the drop at the power key that stands there while she listens (Display draws it, system/compositor/droplet.rs).
///
/// It comes where somebody calls her there: the key is held. A finger pulls her out of that edge at any time. Called from the top edge, the thumb, Home or an application she comes from there, and while she goes on listening behind an
/// application the word at the top says so. (27 December, the owner: "when you activate the agent via the top or something, the right side agent button doesn't liquid enter screens unless you pull on it or activate it via the power
/// button".)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Side {
    /// Her owner wants it there whenever she listens (`fp.side` = `stays`), as it was until then.
    pub stays: bool,
    called: bool,
}
impl Side {
    /// The power key was held.
    pub fn calls(&mut self) {
        self.called = true;
    }
    /// Once a pass: whether it stands there. Once her page was in front, or she has stopped, she has to be called there again.
    pub fn stands(&mut self, listens: bool, front: bool) -> bool {
        self.called &= listens && !front;
        listens && (self.called || self.stays)
    }
}

#[derive(Default)]
pub struct Places {
    pub side: Side,
    /// The applications one came to since Home was last there (their processes), and where from.
    came: Vec<(u32, Place)>,
    /// The process whose message at the top edge a person has just answered, and when.
    answered: Option<(u32, u64)>,
}

impl Places {
    /// `asks` opens the application `owner`: where that comes from now.
    pub fn opens(&mut self, owner: u32, asks: Asks, now: u64) -> Place {
        // (the key of a message is answered to who said it, and opens nothing by itself)
        let led = !asks.front && self.answered.is_some_and(|(pid, at)| pid == asks.pid && now.saturating_sub(at) < LEADS);
        let from = match (asks.sign, asks.here) {
            (Some(tile), _) => Place::Sign(tile),
            (None, Some(at)) if asks.front && asks.pid != owner => Place::Page { of: asks.pid, at },
            _ if asks.edge || led => Place::Top,
            _ if asks.pid == owner => self.from(owner),
            _ => Place::Other,
        };
        if led {
            self.answered = None;
        }
        self.comes(owner, from);
        from
    }

    /// The application `owner` comes in front, out of `from`.
    pub fn comes(&mut self, owner: u32, from: Place) {
        self.came.retain(|c| c.0 != owner);
        // (what cannot be remembered goes as one that came from nowhere: never a failed allocation that takes the runtime down)
        if from != Place::Other && self.came.try_reserve(1).is_ok() {
            self.came.push((owner, from));
        }
    }

    /// The visit of the application `owner` is over: it is back on the page it came out of; or that page is not there any more, or it is not to go
    /// there, and it goes as one that came from nowhere.
    pub fn over(&mut self, owner: u32) {
        self.came.retain(|c| c.0 != owner);
    }

    /// Home is in front: every visit is over.
    pub fn home(&mut self) {
        self.came.clear();
    }

    /// A person answered what `pid` said at the top edge.
    pub fn answered(&mut self, pid: u32, what: &str, now: u64) {
        if matches!(what, "tap" | "key" | "yes") {
            self.answered = Some((pid, now));
        }
    }

    pub fn from(&self, owner: u32) -> Place {
        self.came.iter().find(|c| c.0 == owner).map_or(Place::Other, |c| c.1)
    }

    /// Where the application `owner` goes now. `listed`: the sign that Home shows for it, if that is on the glass.
    pub fn way(&self, owner: u32, violet: bool, listed: Option<Tile>) -> Way {
        let sign = match self.from(owner) {
            Place::Top => return Way::Up,
            Place::Page { of, at } => return Way::Page { of, at },
            // (Home's own list is newer than what was touched; its key for Violet is not in it)
            Place::Sign(tile) => listed.or(Some(tile).filter(|t| t.on_glass())),
            Place::Side | Place::Other => listed.filter(|_| !violet),
        };
        match sign {
            Some(tile) => Way::Sign(tile),
            None if violet && (self.side.stays || self.from(owner) == Place::Side) => Way::Side,
            None if violet => Way::Up,
            None => Way::Middle,
        }
    }
}

/// Violet has the front, but her page is not put on the glass yet: what was there stays on it.
///
/// - She is called out of the top edge: its black runs down over what was in front, and her page is under it. That is put on the glass once the
///   black lies over all of it. (Put there as she was called, all of the page was gone at once, her keys stood at the foot of the glass, and
///   the black ran down over them.)
/// - She is asked for something (`ui.agent`, or words that were left for her): what she drew last is another page than the one that is meant.
///   She draws that first, as it will stand, and then she comes. (27 December, the owner, of a key in Settings that leads to her: "it opens the
///   agent glitchy … the agent ring travels weirdly". One saw Home, then the talk of before, and that turn into the page that was asked for.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Under {
    /// What was in front (its process).
    pub over: u32,
    since: u64,
    /// A frame of the edge came since, with all of it down.
    pours: bool,
    /// She was asked for something, and out of here she comes once she has drawn it.
    out_of: Option<Place>,
}

/// What becomes of it with a frame of the edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Comes {
    /// It goes on running down.
    Waits,
    /// Her page is put there now.
    Now,
    /// It does not run down, it goes up (the control center, of which a tile led to her): she comes out of the edge as any other does.
    Falls,
    /// She has drawn what she was asked for, or it was waited for long enough: she comes out of the place she was opened from.
    Opens(Place),
}

impl Under {
    /// No frame of the edge is waited for longer than the first of these, nor its black longer than the second (ns).
    const FIRST: u64 = 120_000_000;
    const LATEST: u64 = 1_200_000_000;
    /// She draws a page in some hundredths of a second. One that has to be started takes longer: her window comes without it then, and it comes in
    /// there (ns).
    const DRAWS: u64 = 300_000_000;

    pub fn new(over: u32, now: u64) -> Under {
        Under { over, since: now, pours: false, out_of: None }
    }

    /// She is asked for something and opened out of `from`.
    pub fn asked(over: u32, from: Place, now: u64) -> Under {
        Under { out_of: Some(from), ..Under::new(over, now) }
    }

    /// She handed over a frame. `waits`: what she is asked for still lies there, so it is a frame from before.
    pub fn drew(&self, waits: bool) -> Comes {
        self.out_of.filter(|_| !waits).map_or(Comes::Waits, Comes::Opens)
    }

    /// A frame of the edge: `down`: all of it is down still (every finger is its own); `covers`: there is nothing else to see.
    pub fn frame(&mut self, down: bool, covers: bool) -> Comes {
        // (the edge has nothing to do with it)
        if self.out_of.is_some() {
            return Comes::Waits;
        }
        match (down, self.pours) {
            (true, _) if covers => Comes::Now,
            (true, _) => {
                self.pours = true;
                Comes::Waits
            }
            (false, true) => Comes::Now,
            (false, false) => Comes::Falls,
        }
    }

    /// When it is over without one, and what then.
    pub fn due(&self) -> (u64, Comes) {
        if let Some(from) = self.out_of {
            return (self.since + Self::DRAWS, Comes::Opens(from));
        }
        if self.pours { (self.since + Self::LATEST, Comes::Now) } else { (self.since + Self::FIRST, Comes::Falls) }
    }
}
