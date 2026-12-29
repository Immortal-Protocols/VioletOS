//! What comes with the phone in more than one form: the icon sets, the control center, the way Violet comes, the menu over a word, the volume, the keyboard, the light pages, the sliders, the battery, the soft edges, what the page does as she looks, her word at the top, what one sees while an app is made, what stands over a finger in a text, where the words of a talk stand, the black she sits in on Home, and the word over the keys that a space writes. Each is one setting of the look (`fp.KEY`, `PARTS`), one form of it is on at a time, and the OS Store puts one on at once, with
//! no Mac and no restart (apps/open/osstore/src/ships.rs). One can also try it, until the phone is locked.
//!
//! The store may not speak at the phone's top edge, and it may be closed when somebody answers there. Home speaks for it, and does what is
//! answered (apps/open/home/src/changed.rs). Here is what the two say to each other. It is in /tmp, so a restart forgets it:
//!
//! - **What the store left word of** (`tell`, `told`): something was put on or taken off, something is to be tried, what is tried stays or
//!   goes. Home hears of it at once, as of any other look.
//! - **What is being tried** (`trying`, `tried`): the setting says that it is on, and yet it is only there until the phone is locked. The
//!   store does not count it among what is installed.
//! - **When Home changed something last** (`turned`, `turned_at`): the store may be opened days later, and Time Machine has a step for it.
use crate::faceplate::look::{self, look};
use crate::top::Say;

/// Each part by its setting, and the form of it that is the phone's own.
pub const PARTS: [(&str, &str); 19] = [("iconTheme", "rough"), ("control", "hill"), ("violet", "side"), ("side", "called"), ("textmenu", "black"), ("volume", "side"), ("keyboard", "own"), ("pages", "white"), ("sliders", "weight"), ("battery", "figure"), ("behind", "shade"), ("herword", "word"), ("work", "ring"), ("lens", "glass"), ("talk", "middle"), ("osfront", "all"), ("button", "plain"), ("words", "plain"), ("storebar", "grey")];

/// What stands in the control center (`fp.controls`) is worn as those are, and Time Machine puts it back as it does those; but it is no one of several forms: whoever has the phone makes it. So it is none of the parts, and has no page in the store.
pub const CONTROLS: &str = "controls";

/// All of them that the look has a setting for.
pub fn parts() -> impl Iterator<Item = (&'static str, &'static str)> {
    PARTS.into_iter().filter(|p| look::OPTIONS.iter().any(|o| o.0 == p.0))
}

const WORD: &str = "/tmp/.osstore.worn";
const TRIED: &str = "/tmp/.osstore.tried";
const TURNED: &str = "/tmp/.osstore.turned";

/// One form of a part: the setting, and what it is set to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Form {
    pub key: &'static str,
    pub value: &'static str,
}
impl Form {
    /// None: the phone has no such part, or no such form of it.
    pub fn of(key: &str, value: &str) -> Option<Form> {
        if key == CONTROLS {
            return look::is_controls(value).then(|| Form { key: CONTROLS, value: for_good(value) });
        }
        let key = parts().find(|p| p.0 == key)?.0;
        let value = look::OPTIONS.iter().find(|o| o.0 == key)?.1.iter().copied().find(|v| *v == value)?;
        Some(Form { key, value })
    }
    /// The one that is on.
    pub fn on(key: &str) -> Option<Form> {
        if key == CONTROLS {
            return Form::of(CONTROLS, &look::controls());
        }
        parts().find(|p| p.0 == key).map(|p| Form { key: p.0, value: look().settings.get(p.0) })
    }
    pub fn put_on(&self) {
        look::put_on(self.key, self.value);
    }
    fn line(&self) -> String {
        format!("{} {}", self.key, self.value)
    }
    fn read(line: &str) -> Option<Form> {
        line.split_once(' ').and_then(|(key, value)| Form::of(key, value))
    }
}

/// The same word for as long as this runs, each only once: there are as many as somebody has made arrangements.
fn for_good(word: &str) -> &'static str {
    static ALL: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(one) = all.iter().find(|w| **w == word) {
        return one;
    }
    let one: &'static str = Box::leak(word.to_string().into_boxed_str());
    all.push(one);
    one
}

/// What the store left word of.
#[derive(Clone, Debug, PartialEq)]
pub enum Word {
    /// Something is on now, or off: what was there before, what the top edge says of it, and what it says once its key has brought that back.
    Put { before: Form, said: Say, back: Say },
    /// Something is to be tried: its name and its sign.
    Try { form: Form, name: String, sign: String },
    /// What is tried stays on the phone; or it goes, and what was there before is there again.
    Stays,
    Goes,
}
impl Word {
    pub fn write(&self) -> String {
        match self {
            Word::Put { before, said, back } => format!("put\n{}\n{}\n{}\n", before.line(), said.wire(), back.wire()),
            Word::Try { form, name, sign } => format!("try\n{}\n{name}\n{sign}\n", form.line()),
            Word::Stays => "stays\n".into(),
            Word::Goes => "goes\n".into(),
        }
    }
    pub fn read(raw: &str) -> Option<Word> {
        let mut lines = raw.lines();
        let what = lines.next()?;
        let mut line = || lines.next().filter(|l| !l.is_empty());
        Some(match what {
            "put" => Word::Put { before: Form::read(line()?)?, said: Say::read(line()?)?, back: Say::read(line()?)? },
            "try" => Word::Try { form: Form::read(line()?)?, name: line()?.into(), sign: line()?.into() },
            "stays" => Word::Stays,
            "goes" => Word::Goes,
            _ => return None,
        })
    }
}

/// What is being tried.
#[derive(Clone, Debug, PartialEq)]
pub struct Tried {
    pub form: Form,
    /// What was there before it, and is there again when it goes.
    pub before: Form,
    pub name: String,
    pub sign: String,
}
impl Tried {
    pub fn write(&self) -> String {
        format!("{}\n{}\n{}\n{}\n", self.form.line(), self.before.line(), self.name, self.sign)
    }
    pub fn read(raw: &str) -> Option<Tried> {
        let mut lines = raw.lines();
        let (form, before) = (Form::read(lines.next()?)?, Form::read(lines.next()?)?);
        let (name, sign) = (lines.next()?.to_string(), lines.next()?.to_string());
        (form.key == before.key && !name.is_empty()).then_some(Tried { form, before, name, sign })
    }
}

/// Written whole or not at all: the other side may be reading it.
fn write(path: &str, text: &str) {
    let part = format!("{path}.{}", std::process::id());
    if let Err(e) = std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, path)) {
        println!("{path}: {e}");
    }
}

/// The store leaves word for Home. It hears of it when the look is another one; where that stays the same, `look::again` has to follow.
pub fn tell(word: &Word) {
    write(WORD, &word.write());
}
/// What was left for Home, once.
pub fn told() -> Option<Word> {
    let raw = std::fs::read_to_string(WORD).ok()?;
    let _ = std::fs::remove_file(WORD);
    Word::read(&raw)
}

/// Home says what is being tried; None: nothing any more.
pub fn trying(what: Option<&Tried>) {
    match what {
        Some(t) => write(TRIED, &t.write()),
        None => drop(std::fs::remove_file(TRIED)),
    }
}
/// What is being tried now, if it is still what is on.
pub fn tried() -> Option<Tried> {
    let t = Tried::read(&std::fs::read_to_string(TRIED).ok()?)?;
    (Form::on(t.form.key).as_ref() == Some(&t.form)).then_some(t)
}

/// Home changed something for good, `now` (seconds since 1970).
pub fn turned(now: i64) {
    write(TURNED, &now.to_string());
}
/// When it did so last, once.
pub fn turned_at() -> Option<i64> {
    let at = std::fs::read_to_string(TURNED).ok()?.trim().parse().ok();
    let _ = std::fs::remove_file(TURNED);
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_part_has_a_form_of_the_phones_own_and_others() {
        for (key, own) in parts() {
            let all = look::OPTIONS.iter().find(|o| o.0 == key).expect(key).1;
            assert!(all.contains(&own) && all.len() > 1, "{key}");
            assert_eq!(Form::of(key, own), Some(Form { key, value: own }));
        }
        assert_eq!((Form::of("control", "cloud"), Form::of("theme", "studio"), Form::of("", "")), (None, None, None), "nothing else of the look is had here");
        // on a phone nobody chose anything on, the phone's own is on (its icons are what the look says: the marker's on a phone)
        let _look = look::hold_worn();
        look::wear(look::Settings::default());
        for (key, own) in &PARTS[1..] {
            assert_eq!(Form::on(key).map(|f| f.value), Some(*own));
        }
    }

    #[test]
    fn what_the_store_leaves_word_of_is_read_as_it_was_written() {
        let form = |k, v| Form::of(k, v).unwrap();
        let (said, back) = (Say::note("Slim", "On your phone").sign("pill").undo("Go back", 8), Say::note("Hill is back", "").sign("pill"));
        let all = [
            Word::Put { before: form("control", "hill"), said: said.clone(), back },
            Word::Try { form: form("violet", "thumb"), name: "At your thumb".into(), sign: "thumb".into() },
            Word::Stays,
            Word::Goes,
        ];
        for word in &all {
            assert_eq!(Word::read(&word.write()).as_ref(), Some(word));
        }
        for bad in ["", "put", "put\ncontrol hill\n", &format!("put\ncontrol cloud\n{0}\n{0}\n", said.wire()), "try\ncontrol slim\n\npill\n", "try\nunlock 1\nUnlock\nkey\n", "put\ncontrol hill\nx\ny\n", "burn\n"] {
            assert_eq!(Word::read(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn what_is_tried_knows_what_was_there_before() {
        let form = |k, v| Form::of(k, v).unwrap();
        let t = Tried { form: form("iconTheme", "loop"), before: form("iconTheme", "crayon"), name: "Loop".into(), sign: "loop/home".into() };
        assert_eq!(Tried::read(&t.write()), Some(t.clone()));
        for bad in ["", "iconTheme loop\n", "iconTheme loop\ncontrol hill\nLoop\nloop/home\n", "iconTheme loop\niconTheme rough\n\nx\n"] {
            assert_eq!(Tried::read(bad), None, "{bad:?}");
        }
    }
}
