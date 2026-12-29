//! **Which sign an application has**, and it is the same one everywhere: on Home, in both stores, in My Violet, in Violet's rows, at the top edge. (27 December, the owner, of signs made of dots:
//! "we won't have these dotted icons, so never use them".) It is
//!
//! 1. the picture its owner drew for it, as one shape (`cells`),
//! 2. else ours, where the marker has drawn one for it,
//! 3. else its first letter, written with the marker (sets.rs `LETTER`): of the name it is called by, and only without one of what it is opened by.
//!
//! There is no fourth: what kind of an app it is Home does not know, and every game would have the same sign. Whoever draws an application's sign asks [`of_app`] what it is called and gives that to
//! `shop::parts::sign`, `fp::picture` or [`draws_itself`].
use super::{look, marks, picture_name, sets, Hold, SCALE};
use crate::{Canvas, Color};
use std::cell::RefCell;

thread_local! {
    static CALLED: RefCell<Vec<(String, char)>> = const { RefCell::new(Vec::new()) };
}
/// Application `id` is called `label` here: from now on its letter is that name's, also where only `id` is at hand (Home asks for a picture in many places, and in few of them for its name).
/// Whoever asked for its sign by both (`of_app`) has said so.
pub fn called(id: &str, label: &str) {
    if label.is_empty() || id.is_empty() {
        return;
    }
    let is = letter(label, id);
    CALLED.with_borrow_mut(|all| match all.iter_mut().find(|c| c.0 == id) {
        Some(c) => c.1 = is,
        None => all.push((id.into(), is)),
    });
}

/// The letter of an app called `label`, or `name` where that has none. (One with a sign over it is that letter without it: "Übersicht" has a U.) A star, if there is no letter in either.
pub fn letter(label: &str, name: &str) -> char {
    if let Some(is) = CALLED.with_borrow(|all| all.iter().find(|c| label.is_empty() && c.0 == name).map(|c| c.1)) {
        return is;
    }
    let plain = |c: char| match c {
        'À'..='Å' | 'à'..='å' => 'A',
        'Ç' | 'ç' => 'C',
        'È'..='Ë' | 'è'..='ë' => 'E',
        'Ì'..='Ï' | 'ì'..='ï' => 'I',
        'Ñ' | 'ñ' => 'N',
        'Ò'..='Ö' | 'Ø' | 'ò'..='ö' | 'ø' => 'O',
        'Ù'..='Ü' | 'ù'..='ü' => 'U',
        'Ý' | 'ý' | 'ÿ' => 'Y',
        c => c.to_ascii_uppercase(),
    };
    label.chars().chain(name.chars()).map(plain).find(char::is_ascii_alphanumeric).unwrap_or('*')
}
/// What the sign with that letter is called among the signs.
pub fn written(label: &str, name: &str) -> String {
    format!("{}/{}", sets::LETTER, letter(label, name))
}

/// What the sign of application `id`, which is called `label`, is called wherever a sign has a name.
pub fn of_app(id: &str, label: &str) -> String {
    called(id, label);
    format!("app:{id}:{}", written(label, id))
}

/// What there is to draw under the name of a sign.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Is {
    /// The picture its owner drew for this application.
    Own(String),
    /// A sign marks.rs has.
    Drawn(String),
}
impl Is {
    /// `name`: a sign, or that of an application (`of_app`).
    pub fn of(name: &str) -> Is {
        let Some((id, letter)) = name.strip_prefix("app:").and_then(|n| n.split_once(':')) else { return Is::Drawn(name.into()) };
        if look().own_icon(id).is_some() { Is::Own(id.into()) } else { Is::Drawn(marker(id).unwrap_or_else(|| letter.into())) }
    }
}
/// The marker's drawing of an application, if it has made one.
pub fn marker(id: &str) -> Option<String> {
    let of = picture_name(id);
    if marks::film(&of).is_some() {
        return Some(of);
    }
    // (it has drawn one picture of Notes, which has five to choose from)
    of.strip_prefix("notes-").and_then(|_| marks::film("notes")).map(|_| "notes".into())
}

/// (s) In so long a sign draws itself.
pub const DRAWS: f32 = 0.7;
/// The sign called `name`, `side` across at (x, y), `t` seconds after it began to draw itself; `f32::INFINITY`: it stands there. The last picture of that is the sign at rest.
#[allow(clippy::too_many_arguments)]
pub fn draws_itself(cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, t: f32, ink: Color) {
    if t < 0. {
        return;
    }
    let of = |frames: usize| if t >= DRAWS { 0 } else { 1 + (t / DRAWS * frames as f32) as usize };
    match Is::of(name) {
        Is::Own(id) => super::picture(cv, &id, of(super::OWN_STEPS), x, y, side, (Hold::Centre, Hold::Centre), ink, None),
        Is::Drawn(sign) => {
            let frames = marks::film(&sign).map_or(0, |f| f.2.saturating_sub(1));
            let (px, py) = ((x * SCALE).round(), (y * SCALE).round());
            let _drawn = marks::draw(cv, &sign, if frames == 0 { 0 } else { of(frames) }, px, py, side * SCALE, ink);
            // (a sign of the stores, which is there at their sizes; who is built without them has none of theirs)
            #[cfg(feature = "net")]
            if !_drawn {
                crate::shop::parts::sign(cv, &sign, x, y, side, f64::from(t), t >= DRAWS, ink);
            }
        }
    }
}

/// A picture somebody drew on squares, as one shape: what touches is one line, straight or from corner to corner, and where it ends it is round. (As dots it stood beside signs drawn by hand.)
pub fn cells(cv: &mut Canvas, rows: &[u16; 16], x: f32, y: f32, side: f32, ink: Color) {
    const FINE: usize = 3;
    let (x0, y0, n) = ((x * SCALE).round() as i32, (y * SCALE).round() as i32, (side * SCALE).round().max(1.) as usize);
    let lit = |i: i32, j: i32| (0..16).contains(&i) && (0..16).contains(&j) && rows[j as usize] >> i & 1 == 1;
    let inside = |u: f32, v: f32| {
        let (i, j) = (u.floor() as i32, v.floor() as i32);
        // (from the nearest corner of its square)
        let (a, b) = (u - i as f32 - 0.5, v - j as f32 - 0.5);
        let (si, sj) = (if a < 0. { -1 } else { 1 }, if b < 0. { -1 } else { 1 });
        let (beside, over, across) = (lit(i + si, j), lit(i, j + sj), lit(i + si, j + sj));
        let far = a.hypot(b);
        if lit(i, j) {
            beside || over || across || far <= 0.5
        } else {
            // (a bend is filled up as a pen would)
            beside && over && far > 0.5
        }
    };
    let k = 16. / n as f32;
    let mut row = vec![0u8; n];
    for py in 0..n {
        for (px, c) in row.iter_mut().enumerate() {
            let hits = (0..FINE * FINE).filter(|s| inside((px as f32 + ((s % FINE) as f32 + 0.5) / FINE as f32) * k, (py as f32 + ((s / FINE) as f32 + 0.5) / FINE as f32) * k)).count();
            *c = (hits * 255 / (FINE * FINE)) as u8;
        }
        cv.blend_row(x0, y0 + py as i32, &row, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::{self as fp, look};

    fn studio() -> look::Settings {
        look::settings_from(&[("form", "studio"), ("theme", "studio"), ("iconTheme", "rough")])
    }
    fn shot(draw: impl FnOnce(&mut Canvas)) -> Vec<u32> {
        let mut cv = Canvas::new(120, 120);
        cv.px.fill(0xFFFF_FFFF);
        draw(&mut cv);
        cv.px.to_vec()
    }

    #[test]
    fn the_letter_of_a_name_is_its_first_one() {
        assert_eq!([letter("tea timer", ""), letter("", "tide-table"), letter("“Äpfel”", ""), letter("übersicht", ""), letter("99 days", ""), letter("音", "sound"), letter("", "")], ['T', 'T', 'A', 'U', '9', 'S', '*']);
        // each of them is there, and stands in its box as a sign of Home does: about as high, in the middle, and as heavy
        let _look = look::hold_worn();
        look::wear(studio());
        let ink = |name: &str| {
            let m = shot(|cv| assert!(marks::draw(cv, name, 0, 12., 12., 96., 0xFF00_0000), "{name}"));
            let dark = |x: usize, y: usize| m[y * 120 + x] & 0xff < 128;
            let all: Vec<(usize, usize)> = (0..120 * 120).map(|i| (i % 120, i / 120)).filter(|&(x, y)| dark(x, y)).collect();
            let of = |f: fn(&(usize, usize)) -> usize| (all.iter().map(f).min().unwrap(), all.iter().map(f).max().unwrap());
            // (how thick its lines are: twice what it covers by how long its edge is)
            let edge = all.iter().filter(|&&(x, y)| !(dark(x - 1, y) && dark(x + 1, y) && dark(x, y - 1) && dark(x, y + 1))).count();
            (of(|p| p.0), of(|p| p.1), 2. * all.len() as f32 / edge as f32)
        };
        let signs = ["music", "calculator", "store", "messages", "camera", "clock", "chess", "missions", "maps", "calendar"].map(|n| ink(n).2);
        let weight = signs.iter().sum::<f32>() / signs.len() as f32;
        for c in ('A'..='Z').chain('0'..='9').chain(['*']) {
            let ((x0, x1), (y0, y1), w) = ink(&format!("letter/{c}"));
            assert!((60..=86).contains(&(y1 - y0)) && x1 - x0 <= 92 && ((x0 + x1) as f32 / 2. - 60.).abs() < 5.5 && ((y0 + y1) as f32 / 2. - 60.).abs() < 4., "{c}: {x0} to {x1}, {y0} to {y1}");
            // (a line that goes aslant has a shorter edge, counted in dots: an X is no heavier than an H)
            assert!((w / weight - 1.).abs() < 0.2, "{c} is {w} thick, Home's signs {weight}");
        }
    }

    /// Its owner's picture, else ours, else its letter; whichever of the ways there are to draw it, it is the same one. No dots in any.
    #[test]
    fn an_application_has_one_sign() {
        let _look = look::hold_worn();
        look::wear(studio());
        let by_name = |id: &str, label: &str| shot(|cv| draws_itself(cv, &of_app(id, label), 10., 10., 48., f32::INFINITY, 0xFF00_0000));
        let picture = |name: &str| shot(|cv| fp::picture(cv, name, 0, 10., 10., 48., (Hold::Centre, Hold::Centre), 0xFF00_0000, None));
        #[cfg(feature = "net")]
        let store = |id: &str, label: &str| shot(|cv| crate::shop::parts::sign(cv, &of_app(id, label), 10., 10., 48., 99., true, 0xFF00_0000));
        // (built without the stores: they have no picture of their own to compare)
        #[cfg(not(feature = "net"))]
        let store = by_name;
        assert_eq!([Is::of("camera"), Is::of(&of_app("ladybird", "Browser"))], ["camera", "browser"].map(|n| Is::Drawn(n.into())));
        // (without a name it is what it is opened by; once somebody knew its name that counts, also for whoever has only the other)
        let letters = [of_app("kettle", ""), of_app("kettle", "Brew"), of_app("kettle", "")].map(|n| Is::of(&n));
        assert_eq!(letters, ["letter/K", "letter/B", "letter/B"].map(|n| Is::Drawn(n.into())));
        for (id, label, sign) in [("chess", "Chess", "chess"), ("bastion", "Bastion", "bastion"), ("tea-timer", "Tea timer", "letter/T"), ("notes", "Notes", "notes"), ("bitchat", "Messages", "messages")] {
            assert!(by_name(id, label) == picture(sign) && by_name(id, label) == picture(id), "{id}");
            assert!(store(id, label).iter().filter(|p| **p & 0xff < 128).count() > 300, "{id}");
        }
        assert!(store("tea-timer", "Tea timer") == by_name("tea-timer", "Tea timer"));
        // one that was drawn for it goes before both
        let own = [0x0180u16; 16];
        look::wear(look::with_own_icon(look::with_own_icon(studio(), "tea-timer", own), "chess", own));
        assert_eq!(Is::of(&of_app("chess", "Chess")), Is::Own("chess".into()));
        assert!(by_name("chess", "Chess") == by_name("tea-timer", "Tea timer") && by_name("chess", "Chess") == store("chess", "Chess") && by_name("chess", "Chess") == picture("chess"));
    }

    /// A drawing on squares is lines, not dots: a line is one shape from end to end, whichever way it runs.
    #[test]
    fn what_one_drew_on_squares_is_one_shape() {
        let across = { let mut r = [0u16; 16]; r[7] = 0x3FFC; r };
        let slant: [u16; 16] = std::array::from_fn(|j| if (2..14).contains(&j) { 1 << j } else { 0 });
        for (name, rows) in [("across", across), ("slant", slant)] {
            let px = shot(|cv| cells(cv, &rows, 6., 6., 48., 0xFF00_0000));
            // (from one dark dot to all that touch it)
            let dark = |i: usize| px[i] & 0xff < 128;
            let all: Vec<usize> = (0..px.len()).filter(|&i| dark(i)).collect();
            let (mut seen, mut next) = (std::collections::HashSet::from([all[0]]), vec![all[0]]);
            while let Some(i) = next.pop() {
                for j in [i - 1, i + 1, i - 120, i + 120] {
                    if dark(j) && seen.insert(j) {
                        next.push(j);
                    }
                }
            }
            assert_eq!(seen.len(), all.len(), "{name} is one shape");
            assert!(all.len() > 300, "{name}: {}", all.len());
        }
    }
}
