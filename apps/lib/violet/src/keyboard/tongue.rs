//! The languages the keyboard writes: where the letters stand, what a held letter offers, and what is guessed. The globe under the keys chooses one of those that are switched on (menu.rs), Settings switches them on and off.
//!
//! The phone has the words of German and English (lexicon.rs), so in these it completes, mends and proposes, in one of them or in both at once. Of the others it knows the letters and their marks and no words: it writes what is typed.
use super::lexicon::typed_as;
use crate::faceplate::look;

pub struct Tongue {
    /// What the setting `lang` says.
    pub id: &'static str,
    /// As it calls itself.
    pub name: &'static str,
    /// Its three rows of letters.
    rows: [&'static str; 3],
    /// Letters with marks that are its own: they come first where a held letter offers others.
    own: &'static str,
    /// How much German there is in what is guessed: all, nothing, or whatever is being written (None). Outside: nothing is guessed.
    pub words: Option<Option<bool>>,
}
const QWERTY: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
/// The first one is what the phone comes with: German and English at once, on the keys it always had.
pub const ALL: [Tongue; 11] = [
    Tongue { id: "both", name: "English and Deutsch", rows: QWERTY, own: "äöüß", words: Some(None) },
    Tongue { id: "en", name: "English", rows: QWERTY, own: "", words: Some(Some(false)) },
    Tongue { id: "de", name: "Deutsch", rows: ["qwertzuiopü", "asdfghjklöä", "yxcvbnm"], own: "äöüß", words: Some(Some(true)) },
    Tongue { id: "fr", name: "Français", rows: ["azertyuiop", "qsdfghjklm", "wxcvbn'"], own: "éèêëàâçîïôœùûü", words: None },
    Tongue { id: "es", name: "Español", rows: ["qwertyuiop", "asdfghjklñ", "zxcvbnm"], own: "áéíóúüñ", words: None },
    Tongue { id: "it", name: "Italiano", rows: QWERTY, own: "àèéìòù", words: None },
    Tongue { id: "pt", name: "Português", rows: QWERTY, own: "ãáâàçéêíõóôú", words: None },
    Tongue { id: "nl", name: "Nederlands", rows: QWERTY, own: "ëéïóöü", words: None },
    Tongue { id: "sv", name: "Svenska", rows: ["qwertyuiopå", "asdfghjklöä", "zxcvbnm"], own: "åäöé", words: None },
    Tongue { id: "da", name: "Dansk", rows: ["qwertyuiopå", "asdfghjklæø", "zxcvbnm"], own: "åæøé", words: None },
    Tongue { id: "nb", name: "Norsk", rows: ["qwertyuiopå", "asdfghjkløæ", "zxcvbnm"], own: "åøæéò", words: None },
];
/// What a letter or a sign that is held offers beside itself, the ones of the language first (`offers`). (All that the phone's font has: it is cut to the letters of Western Europe. So there is no Polish, Czech or Turkish here.)
const MARKS: [(char, &str); 19] = [
    ('a', "àáâäæãå"), ('c', "ç"), ('e', "èéêë"), ('i', "ìíîï"), ('n', "ñ"), ('o', "òóôöœøõ"), ('s', "ß"), ('u', "ùúûü"), ('y', "ý"),
    ('$', "€£¥"), ('-', "–—•"), ('?', "¿"), ('!', "¡"), ('\'', "’‘"), ('"', "„“”«»"), ('.', "…"), ('&', "§"), ('0', "°"), ('+', "±"),
];
/// So many stand over a held letter at the most, with the letter itself.
pub const MOST: usize = 8;

fn one(id: &str) -> Option<&'static Tongue> {
    ALL.iter().find(|t| t.id == id)
}
/// The one that is written now.
pub fn now() -> &'static Tongue {
    #[cfg(test)]
    return TRIED.get();
    #[cfg(not(test))]
    of(&look::look().settings)
}
#[cfg_attr(test, allow(dead_code))]
fn of(settings: &look::Settings) -> &'static Tongue {
    one(settings.get("lang")).unwrap_or(&ALL[0])
}
// In a test, each for itself: many type at once there, and one that tries another language would change the keys under all of them.
#[cfg(test)]
thread_local!(static TRIED: std::cell::Cell<&'static Tongue> = const { std::cell::Cell::new(&ALL[0]) });
#[cfg(test)]
pub(in crate::keyboard) fn tries(id: &str) {
    TRIED.set(one(id).expect(id));
}

/// The setting that says which are switched on, one word: "en_de_fr". (Not a part of the look: only the menu and Settings ask for it.)
const ON: &str = "langs";
/// Those that are switched on, in the order of `ALL`. As the phone comes: English and German.
pub fn on() -> Vec<&'static Tongue> {
    let said = look::kept(ON);
    let some: Vec<_> = ALL[1..].iter().filter(|t| said.split('_').any(|id| id == t.id)).collect();
    if some.is_empty() { ALL[1..3].iter().collect() } else { some }
}
/// What can be chosen: with English and German switched on also both at once, before all others.
pub fn choices() -> Vec<&'static Tongue> {
    let on = on();
    let both = ["en", "de"].iter().all(|id| on.iter().any(|t| t.id == *id));
    ALL[..1].iter().filter(|_| both).chain(on).collect()
}
/// It is written from now on, everywhere.
pub fn choose(id: &str) {
    if let Some(t) = one(id) {
        look::put_on("lang", t.id);
        #[cfg(test)]
        TRIED.set(t);
    }
}
/// Switched on or off. The last one stays, and where the one that is written goes, the first that is left is written.
pub fn switch(id: &str, to: bool) {
    let mut all: Vec<&str> = on().iter().map(|t| t.id).collect();
    match (to, all.iter().position(|t| *t == id)) {
        (true, None) if one(id).is_some() => all.push(id),
        (false, Some(n)) if all.len() > 1 => drop(all.remove(n)),
        _ => return,
    }
    look::keep(ON, &all.join("_"));
    let left = choices();
    if !left.iter().any(|t| t.id == now().id) {
        choose(left[0].id);
    }
}

impl Tongue {
    /// Its rows of letters. `plain`: for a code, a password or an address, which have no letters with marks: those have no key there.
    pub fn rows(&self, plain: bool) -> [String; 3] {
        self.rows.map(|r| r.chars().filter(|c| !plain || c.is_ascii_lowercase()).collect())
    }
    /// What holding `c` offers: itself, those with marks that are the language's own, and the others. Nothing: it offers nothing.
    pub fn offers(&self, c: char) -> Vec<char> {
        let Some(all) = MARKS.iter().find(|m| m.0 == c).map(|m| m.1) else { return Vec::new() };
        // (its own ones in its own order: é comes before è in French)
        let own = self.own.chars().filter(|o| all.contains(*o));
        let others = all.chars().filter(|o| !self.own.contains(*o));
        std::iter::once(c).chain(own).chain(others).take(MOST).collect()
    }
}
/// The letter from a to z that a letter with a mark is made of.
pub fn base(c: char) -> Option<char> {
    typed_as(c)?[0].map(|l| (b'a' + l) as char)
}
/// It as a capital. (One that has none, as ß, stays.)
pub fn capital(c: char) -> char {
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

#[cfg(test)]
pub(super) mod tests;
