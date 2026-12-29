//! An app by its link, on the page behind the plus ("Add an app", 946 of the canvas). The owner, 28 December: "tapping at the top on the link, instead of it saying link, make it more accessible and intuitive, and let
//! people when they click already type it in there". So its first row is the field itself: the first touch has the caret in it and brings the keyboard, on the same page. (Until then it was a row that said "Link" and
//! "github.com", and led to a page of its own.) A link that was copied is put in by the key at its end, with no keyboard at all.
//!
//! What stands there is read with every letter (`read`): as soon as it leads to an app, its name and its maker come out from under the field with the key that gets it; as long as it does not, one line says what is missing.
//! Whether there is such an app only GitHub knows, and says once it is asked for: then the row says that. What is under all of it makes room, and never jumps (`room`).
use super::*;

/// What can be written there.
pub const HINT: &str = "Paste a GitHub link";
const NO_MAKER: &str = "The maker and the app are missing.";
const NO_NAME: &str = "The name of the app is missing.";
const NOT_THERE: &str = "This link does not lead to GitHub.";
const NO_LINK: &str = "No link on GitHub looks like this.";

/// What a text leads to.
#[derive(Clone, PartialEq, Debug)]
pub enum Leads {
    Nothing,
    /// "maker/app".
    To(String),
    /// Nowhere yet, and why.
    Not(&'static str),
}

/// `text`, as it was typed or copied: a whole link, from wherever on the app's page it was taken, or only "maker/app".
pub fn read(text: &str) -> Leads {
    let text = text.trim();
    let low = text.to_ascii_lowercase();
    if text.is_empty() || ["https://", "http://", "www."].iter().any(|begin| begin.starts_with(&low)) {
        return Leads::Nothing;
    }
    let mut from = 0;
    for begin in ["https://", "http://", "www."] {
        from += if low[from..].starts_with(begin) { begin.len() } else { 0 };
    }
    let whole = text[from..].split(['?', '#']).next().unwrap_or("");
    let mut parts = whole.split('/').filter(|p| !p.is_empty()).peekable();
    let host = parts.next_if(|p| p.eq_ignore_ascii_case("github.com")).is_some();
    // (a maker's name has no dot: it is another place, or this one is still being typed)
    if let Some(other) = parts.peek().filter(|p| !host && (p.contains('.') || from > 0)) {
        return Leads::Not(if "github.com".starts_with(&other.to_ascii_lowercase()) { NO_MAKER } else { NOT_THERE });
    }
    match (parts.next(), parts.next(), parts.next()) {
        (None, ..) => Leads::Not(NO_MAKER),
        (Some(maker), None, _) => Leads::Not(if crate::repository(&format!("{maker}/a")).is_some() { NO_NAME } else { NO_LINK }),
        // (further into its pages there is only what belongs to it; without the place in front of it that is no link)
        (Some(_), Some(_), Some(_)) if !host => Leads::Not(NO_LINK),
        (Some(maker), Some(name), _) => crate::repository(&format!("{maker}/{name}")).map_or(Leads::Not(NO_LINK), Leads::To),
    }
}

/// The app a link leads to, in its row.
pub struct Found {
    pub sign: String,
    pub name: String,
    pub second: String,
    /// The room what stands at its end takes.
    pub end: f32,
}

/// So far under the field stands the line that says what is missing.
const SAID: f32 = 14.0;

impl Front<'_> {
    pub(super) fn adding(&self, f: &Typography) -> Page {
        let mut page = Page::new(800.0, true);
        page.at(X, p::NAME_Y, W, 22.0, El::Title("Add an app".into()), None);
        page.height = TOP;
        // (it stands first: what one made may be a long list)
        Self::label(&mut page, "From GitHub");
        self.link_row(&mut page, f);
        let own: Vec<&App> = shelf::made(&self.apps, &self.me).into_iter().filter(|a| a.own).collect();
        if !own.is_empty() {
            Self::label(&mut page, "On this phone");
            // (each by the sign it has on Home and in My apps. The owner, 26 December: "on 'On this phone' I want the icons of the apps, not the screens
            // of the phone"; 575 of the canvas)
            let end = p::pill_width(f, "Add") + 8.0;
            for (i, app) in own.iter().enumerate() {
                let n = self.no(app);
                Self::row(&mut page, i == 0, LINE_H, El::Own(Own::Signed { sign: self.marked(app), name: app.name.clone(), end }), Some(Hit::App(n)));
                // (black as the one for a link over them: one word, one look on a page)
                Self::key_in(&mut page, LINE_H, Own::Black("Add"), Hit::Add(n));
            }
        }
        // (the key for a new one stands at the foot of the glass, however long the list is: what scrolls goes behind it. The owner, 26 December:
        // "should be sticky to the bottom and also be black and more present"; 488 of the canvas)
        page.foot = Some((El::Key { says: Says::violet(MAKE), look: p::Look::DARK }, Some(Hit::Make)));
        page.height += 800.0 - page::FOOT_KEY + 28.0;
        page
    }

    /// The field, what stands at its end, and what comes out from under it: so far as `link_room` says.
    fn link_row(&self, page: &mut Page, f: &Typography) {
        let busy = self.store.sheet_busy;
        let paste = self.link.is_empty() && self.pasted.is_some();
        let end = if paste { p::pill_width(f, "Paste") + p::end_of(LINE_H) + 8.0 } else { LINE_H - 8.0 };
        Self::row(page, true, LINE_H, El::Own(Own::Write { end }), (!busy).then_some(Hit::Address));
        if paste {
            Self::pill(page, LINE_H, "Paste", Hit::Paste);
        } else if !self.link.is_empty() && !busy {
            page.at(TX + TW - LINE_H, page.height - LINE_H, LINE_H, LINE_H, El::Own(Own::Empties), Some(Hit::Empty));
        }
        let (foot, room) = (page.height, self.link_room.value);
        let left = self.link.is_empty() && self.link_room.moving();
        for (y, h, x, w, what, hit) in self.under_link(f, if left { &self.link_left } else { &self.link }) {
            let hit = hit.filter(|_| !left);
            // (all of it is there at first behind the field, and comes to stand from the lowest on)
            let up = (y + h - room).max(0.0);
            let y = foot + y - up;
            page.at(x, y, w, h, El::Own(Own::Under(foot - y, Box::new(what))), hit);
        }
        page.height = foot + room;
    }
    /// What stands under the field: how far under it, how high, from where and how wide.
    #[allow(clippy::type_complexity)]
    fn under_link(&self, f: &Typography, link: &str) -> Vec<(f32, f32, f32, f32, Own, Option<Hit>)> {
        let repo = match read(link) {
            Leads::Nothing => return Vec::new(),
            Leads::Not(why) => return vec![(SAID, 20.0, TX, TW, Own::Says(why), None)],
            Leads::To(repo) => repo,
        };
        let (maker, name) = repo.split_once('/').unwrap_or(("", &repo));
        // (one of the store's own list is called what it is called there, and has its page)
        let known = self.apps.iter().find(|a| !a.own && a.repo.eq_ignore_ascii_case(&repo));
        let no = known.map(|a| self.no(a));
        let here = known.is_some_and(|a| a.here);
        let comes = self.comes(crate::SHEET_KEY);
        let (word, does) = match (&self.store.sheet_no_release, no) {
            (Some(_), _) => ("Build", Hit::Go),
            (_, Some(n)) if here => ("Open", Hit::Start(n)),
            _ => ("Add", Hit::Go),
        };
        let end = p::end_of(p::ROW_H) + p::pill_width(f, if comes.is_some() { "100%" } else { word });
        let second = match &comes {
            Some(goal) => goal.says().word.clone(),
            None if self.store.sheet_no_release.is_some() => "No build yet".into(),
            None if !self.store.message.is_empty() => in_short(&self.store.message).to_string(),
            None => known.map_or_else(|| format!("@{maker}"), |a| format!("@{}", a.by)),
        };
        let name = known.map_or_else(|| crate::github::derive_title(name, ""), |a| a.name.clone());
        let sign = known.map_or_else(|| p::of_app("", &name), |a| self.marked(a));
        let row = Own::Found(Found { sign, name, second, end });
        let (key, hit) = comes.map_or((if does == Hit::Go { Own::Black(word) } else { Own::Pill(word) }, Some(does)), |goal| (Own::Share(goal.share().unwrap_or_default()), None));
        vec![(p::GAP, p::ROW_H, TX, TW, row, no.map(Hit::App)), (p::GAP, p::ROW_H, TX + TW - 116.0, 116.0, key, hit)]
    }

    /// What stands in the field is another, or what is known of it: what comes out from under it has another room.
    pub(super) fn link_fits(&mut self, f: &Typography) {
        let to = self.under_link(f, &self.link).iter().map(|u| u.0 + u.1).fold(0.0, f32::max);
        if self.still {
            self.link_room.set(to);
        } else if self.link_room.target != to {
            self.link_room.aim(to);
        }
    }
    /// The page comes up: the field is empty, and nobody writes in it.
    pub(super) fn link_begins(&mut self) {
        self.pasted = self.copied();
        self.link.clear();
        self.link_field.clear();
        self.link_forgets();
        self.links = false;
        self.link_keys.hide();
        self.link_keys.advance(Instant::now() + Duration::from_secs(9));
        self.link_room.set(0.0);
    }
    /// The link that was copied last, if one was.
    pub(super) fn copied(&self) -> Option<String> {
        violet::clip::paste().filter(|t| matches!(read(t), Leads::To(_))).map(|t| t.trim().to_string())
    }
    /// What was said of what stood there does not hold for what stands there now.
    pub(super) fn link_forgets(&mut self) {
        self.store.message.clear();
        self.store.sheet_no_release = None;
    }
    /// One writes there, or not any more: its keyboard comes, or goes.
    pub(super) fn writes_link(&mut self, on: bool) {
        if self.links == on {
            return;
        }
        self.links = on;
        let keys = &mut self.link_keys;
        if on {
            (keys.page, keys.shift) = (keyboard::Page::Letters, keyboard::Shift::Off);
            keys.show();
            self.link_field.at_end();
        } else {
            keys.hide();
            self.link_field.cancel();
        }
    }
    /// The app it leads to is got (or Violet is asked to build it: `Store::hand_over`).
    pub(super) fn gets_link(&mut self) {
        let Leads::To(repo) = read(&self.link) else { return };
        self.writes_link(false);
        self.store.address = repo;
        self.store.hand_over();
    }
    /// One picture further: its keyboard, and the room under the field.
    pub fn link_goes_on(&mut self, f: &Typography, now: Instant) {
        if self.link_keys.moving() {
            self.link_keys.advance(now);
        }
        if self.link_room.moving() {
            self.link_room.advance(now, &crate::show::ROW, 0.1);
            self.fit(f);
        }
    }
    pub fn link_moves(&self) -> bool {
        self.link_keys.moving() || self.link_room.moving()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_read_from_wherever_it_was_taken() {
        let to = |t: &str| Leads::To(t.into());
        for text in ["ann/tide-table", "github.com/ann/tide-table", "https://github.com/ann/tide-table", " https://www.github.com/ann/tide-table/ ", "http://github.com/ann/tide-table.git", "HTTPS://GitHub.com/ann/tide-table?tab=readme-ov-file#how",
            "https://github.com/ann/tide-table/releases/tag/v1.2", "github.com/ann/tide-table/tree/main/src"] {
            assert_eq!(read(text), to("ann/tide-table"), "{text}");
        }
        for (text, why) in [("ann", NO_NAME), ("ann/", NO_NAME), ("github.com/ann", NO_NAME), ("github.com", NO_MAKER), ("https://github.com/", NO_MAKER), ("github.c", NO_MAKER), ("https://gith", NO_MAKER), ("https://gitlab.com/ann/tide", NOT_THERE),
            ("example.com", NOT_THERE), ("ann/tide/x", NO_LINK), ("ann/ti de", NO_LINK), ("a n n", NO_LINK), ("ann/tide!", NO_LINK)] {
            assert_eq!(read(text), Leads::Not(why), "{text}");
        }
        for text in ["", "  ", "h", "http", "https://", "www."] {
            assert_eq!(read(text), Leads::Nothing, "{text}: it has only begun");
        }
    }

    /// With every letter of a link there is one line at the most, and never a wrong one: it says what is missing until it leads to an app, and from there on it does.
    #[test]
    fn it_leads_there_as_soon_as_it_can() {
        let link = "https://github.com/ann/tide";
        let all: Vec<Leads> = (1..=link.len()).map(|n| read(&link[..n])).collect();
        let first = all.iter().position(|l| matches!(l, Leads::To(_))).unwrap();
        assert_eq!(&link[..=first], "https://github.com/ann/t");
        assert!(all[first..].iter().all(|l| matches!(l, Leads::To(_))) && !all.iter().any(|l| matches!(l, Leads::Not(NOT_THERE | NO_LINK))), "{all:?}");
    }
}
