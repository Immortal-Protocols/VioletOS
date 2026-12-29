//! One text that was copied, for another place to paste: a very small clipboard. It lies in memory (/tmp) and is gone after
//! a restart. An application that wants it names `.clip` in the `tmp:` list of its manifest; one that does not can neither
//! read nor write it.
const PATH: &str = "/tmp/.clip";
/// More than anybody writes or reads on a phone (it lies in memory). A longer text is not copied at all: half of one would be
/// a surprise where it is pasted.
pub const MOST: usize = 1 << 20;

/// Why a text was not copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Not {
    Empty,
    TooLong,
    /// It could not be written: the application may not (its manifest does not name `.clip`), or there is no room.
    Kept,
}

fn put(path: &str, text: &str) -> Result<(), Not> {
    if text.is_empty() {
        return Err(Not::Empty);
    }
    if text.len() > MOST {
        return Err(Not::TooLong);
    }
    let next = format!("{path}.next");
    std::fs::write(&next, text).and_then(|_| std::fs::rename(&next, path)).map_err(|e| {
        println!("clip: {path} was not written: {e}");
        Not::Kept
    })
}

fn take(path: &str) -> Option<String> {
    let size = std::fs::metadata(path).ok()?.len();
    std::fs::read_to_string(path).ok().filter(|t| size <= MOST as u64 && !t.is_empty())
}

/// Copy `text`, all of it or nothing; the top edge says that it was. For a key that copies something nobody sees, a link or an answer.
pub fn copy(text: &str) -> Result<(), Not> {
    keep(text)?;
    if OWN.with_borrow(Option::is_none) {
        crate::top::copied();
    }
    Ok(())
}
/// The same without a word: what was taken of a text (violet::select) says itself that it was copied, and one thing answers.
pub fn keep(text: &str) -> Result<(), Not> {
    if OWN.with_borrow(Option::is_some) {
        return if text.is_empty() { Err(Not::Empty) } else { OWN.with_borrow_mut(|o| *o = Some(text.into())); Ok(()) };
    }
    put(PATH, text)
}

/// What was copied last.
pub fn paste() -> Option<String> {
    OWN.with_borrow(Clone::clone).map_or_else(|| take(PATH), |t| Some(t).filter(|t| !t.is_empty()))
}

thread_local!(static OWN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) });
/// This thread has a clipboard of its own from here on, with `text` in it: a test that copies and pastes shares it with no other.
pub fn own(text: &str) {
    OWN.set(Some(text.into()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_has_one_of_its_own() {
        own("");
        assert_eq!((paste(), copy("tide"), copy("")), (None, Ok(()), Err(Not::Empty)));
        assert_eq!(paste().as_deref(), Some("tide"));
        std::thread::spawn(|| OWN.with_borrow(|o| assert!(o.is_none(), "and nobody else has it"))).join().unwrap();
    }

    #[test]
    fn one_text_is_kept_whole_or_not_at_all() {
        let path = std::env::temp_dir().join(format!("violet-clip-{}", std::process::id())).display().to_string();
        assert_eq!(take(&path), None);
        assert_eq!(put(&path, "Maps was open for two hours – ä"), Ok(()));
        assert_eq!(take(&path).as_deref(), Some("Maps was open for two hours – ä"));
        assert_eq!((put(&path, ""), put(&path, &"x".repeat(MOST + 1))), (Err(Not::Empty), Err(Not::TooLong)));
        assert_eq!(take(&path).as_deref(), Some("Maps was open for two hours – ä"), "what was there stays");
        // (an answer can have many pages)
        assert_eq!(put(&path, &"y".repeat(MOST)), Ok(()));
        assert_eq!(put("/nowhere/clip", "a"), Err(Not::Kept), "that it may not be written is not that it is too long");
        std::fs::write(&path, "z".repeat(MOST + 1)).unwrap();
        assert_eq!(take(&path), None);
        let _ = std::fs::remove_file(path);
    }
}
