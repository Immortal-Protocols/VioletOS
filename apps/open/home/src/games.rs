//! The games (Round 25, os/apps/arcade.js and `homeGames` in os/shell.js): they live in the
//! Arcade, and a game has a tile on Home only if its owner put one there. Home and the Arcade
//! both read this file (the Arcade takes it in with `#[path]`), so it uses nothing of either.
//!
//! Which applications are games: the reference marks a game in its own description
//! (`game: true`); the handset's manifests cannot say so yet, so the names are listed here.
//!
//! Which games have a tile on Home (`homeGames`): the Arcade sets it and Home takes it, so it
//! is a shared setting (the way the Store tells Home `home.restore`). A shared value is one
//! word of at most 64 bytes: the list is the ids joined by commas, cut into `PARTS` settings
//! (`home.games`, `home.games.2`, ...), "-" where a part is empty.

/// The games the handset knows, in the Arcade's order when none has been played yet (the
/// reference's: Chess, Meld, then the Store's games as its catalogue lists them), and their names.
pub const GAMES: [(&str, &str); 9] = [
    ("chess", "Chess"),
    ("meld", "Meld"),
    ("moonlander", "Moon Lander"),
    ("hypernova", "Hypernova"),
    ("orbit", "Orbit"),
    ("stack", "Stack"),
    ("bastion", "Bastion"),
    ("skybreak", "Skybreak"),
    ("violetcity", "Violet City"),
];

/// Is the application `id` a game.
pub fn is_game(id: &str) -> bool {
    GAMES.iter().any(|(g, _)| *g == id)
}

/// A game's name, as the reference writes it.
pub fn name(id: &str) -> Option<&'static str> {
    GAMES.iter().find(|(g, _)| *g == id).map(|(_, n)| *n)
}

/// Where a game stands among the games when none has been played (the Arcade's order; Home
/// keeps its own).
#[allow(dead_code)]
pub fn rank(id: &str) -> usize {
    GAMES.iter().position(|(g, _)| *g == id).unwrap_or(GAMES.len())
}

/// The shared settings that hold `homeGames`.
pub const KEY: &str = "home.games";
pub const PARTS: usize = 4;
/// The most a shared value may hold (runtime/open/device.rs).
const VALUE: usize = 64;

/// The name of the shared setting that holds part `k` (from 0).
pub fn key(k: usize) -> String {
    if k == 0 { KEY.to_string() } else { format!("{KEY}.{}", k + 1) }
}

/// `homeGames` from the parts as they are stored (a part that is empty, "-", or an answer
/// that is not a list, holds none).
pub fn parse<S: AsRef<str>>(parts: &[S]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in parts {
        let part = part.as_ref().trim();
        if part.is_empty() || part == "-" || part.starts_with("error") {
            continue;
        }
        for id in part.split(',').map(str::trim) {
            if !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') && !out.iter().any(|o| o == id) {
                out.push(id.to_string());
            }
        }
    }
    out
}

/// `homeGames` cut into the `PARTS` values to store: each at most 64 bytes, "-" for none.
/// None when the list does not fit.
pub fn split(list: &[String]) -> Option<Vec<String>> {
    let mut parts: Vec<String> = vec![String::new()];
    for id in list {
        if id.len() > VALUE {
            return None;
        }
        let last = parts.last_mut().unwrap();
        if last.is_empty() {
            last.push_str(id);
        } else if last.len() + 1 + id.len() <= VALUE {
            last.push(',');
            last.push_str(id);
        } else {
            parts.push(id.clone());
        }
    }
    if parts.len() > PARTS {
        return None;
    }
    parts.resize(PARTS, String::new());
    Some(parts.into_iter().map(|p| if p.is_empty() { "-".into() } else { p }).collect())
}

/// `list` with `id` put on Home (at its end) or taken off it.
pub fn with(list: &[String], id: &str, on: bool) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter(|g| *g != id).cloned().collect();
    if on {
        out.push(id.to_string());
    }
    out
}

/// The games on Home until the owner changes it: none, as in the reference (`homeGames: []`
/// in os/shell.js; a game lives in the Arcade, whose key puts it on Home). The owner, 3
/// December: "Keep Wonderdawg's other apps off the home screen" (Meld and Moon Lander had been
/// kept on Home by default earlier that day).
pub const FIRST: [&str; 0] = [];

/// The games that have a tile on Home, as stored now (never stored: `FIRST`; stored as none:
/// "-" in every part).
pub fn read() -> Vec<String> {
    read_with(&mut violet::sys)
}

pub fn read_with(sys: &mut impl FnMut(&str) -> String) -> Vec<String> {
    let parts: Vec<String> = (0..PARTS).map(|k| sys(&format!("get {}", key(k)))).collect();
    stored_or_first(&parts)
}

/// `parse`, or `FIRST` when nothing was ever stored (every part empty or an error).
pub fn stored_or_first<S: AsRef<str>>(parts: &[S]) -> Vec<String> {
    let never = parts.iter().all(|p| {
        let p = p.as_ref().trim();
        p.is_empty() || p.starts_with("error")
    });
    // (on the phone only: the Mac draws the reference's Home, which has no game on it)
    if never && cfg!(target_env = "musl") {
        return FIRST.iter().map(|s| s.to_string()).collect();
    }
    parse(parts)
}

/// Keep `list` as the games that have a tile on Home. False when it could not be kept.
pub fn write(list: &[String]) -> bool {
    let Some(parts) = split(list) else { return false };
    let mut kept = true;
    for (k, value) in parts.iter().enumerate() {
        kept &= violet::sys(&format!("set {} {value}", key(k))).trim() == "ok";
    }
    kept
}

#[cfg(test)]
mod games_tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn chess_and_the_stores_games_are_games_and_the_rest_are_not() {
        let _look = violet::faceplate::look::hold_worn();
        for id in ["chess", "meld", "moonlander", "hypernova", "orbit", "stack", "bastion", "skybreak", "violetcity"] {
            assert!(is_game(id), "{id}");
        }
        for id in ["arcade", "community", "music", "store", "scorekeeper", "dice", "settings"] {
            assert!(!is_game(id), "{id}");
        }
        assert_eq!(name("moonlander"), Some("Moon Lander"));
        assert_eq!(name("violetcity"), Some("Violet City"));
        assert!(rank("chess") < rank("meld") && rank("meld") < rank("moonlander"));
    }

    #[test]
    fn the_games_on_home_are_kept_in_parts_of_at_most_sixty_four_and_read_back() {
        let _look = violet::faceplate::look::hold_worn();
        assert_eq!(split(&[]).unwrap(), ["-", "-", "-", "-"]);
        assert!(parse(&["-", "-", "", "error"]).is_empty());
        let every: Vec<String> = GAMES.iter().map(|(g, _)| g.to_string()).collect();
        let parts = split(&every).unwrap();
        assert_eq!(parts.len(), PARTS);
        assert!(parts.iter().all(|p| p.len() <= 64 && !p.contains(' ')), "{parts:?}");
        assert!(parts[1] != "-", "nine games do not fit in one value");
        assert_eq!(parse(&parts), every);
        // more than four values hold is refused rather than cut
        let many: Vec<String> = (0..40).map(|i| format!("game{i:02}")).collect();
        assert!(split(&many).is_none());
    }

    #[test]
    fn a_game_is_put_on_home_once_and_taken_off_again() {
        let _look = violet::faceplate::look::hold_worn();
        let on = with(&ids(&["meld"]), "chess", true);
        assert_eq!(on, ids(&["meld", "chess"]));
        assert_eq!(with(&on, "chess", true), ids(&["meld", "chess"]), "not twice");
        assert_eq!(with(&on, "meld", false), ids(&["chess"]));
        assert_eq!(parse(&["meld,chess,meld"]), ids(&["meld", "chess"]));
    }
}

#[cfg(test)]
mod first_tests {
    use super::*;

    #[test]
    fn never_stored_puts_no_game_on_home_and_stored_none_is_none() {
        let _look = violet::faceplate::look::hold_worn();
        // never stored: no game on Home, on the phone as on the Mac (the reference's Home)
        let never = stored_or_first(&["", "error unknown", "", ""]);
        assert!(never.is_empty(), "{never:?}");
        assert!(stored_or_first(&["-", "-", "-", "-"]).is_empty());
        assert_eq!(stored_or_first(&["chess", "-", "-", "-"]), ["chess"]);
    }
}
