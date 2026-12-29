//! The two image apps share a title list and a one-use request, never a book.
//! Home selects a slot in the published revision. Only Notes resolves it.
use std::fs;
use std::io::{self, Read};
use std::path::Path;

pub const TITLES_FILE: &str = "violet-note-titles";
pub const REQUEST: &str = "/tmp/.notes-open";
pub const MAX_TITLES: usize = 1024;
pub const MAX_TITLE_BYTES: usize = 256;
pub type Index = (u64, Vec<(usize, String)>);
pub type Request = (u64, usize);

pub fn read_limit(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path).ok()?.take(limit as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

pub fn read_index(path: &Path) -> Option<Index> {
    // A quote or backslash may double in JSON. Allow room for the slot and delimiters.
    let bytes = read_limit(path, 32 + MAX_TITLES * (2 * MAX_TITLE_BYTES + 32))?;
    let index: Index = serde_json::from_slice(&bytes).ok()?;
    if index.1.len() > MAX_TITLES || index.1.iter().any(|(_, title)| {
        title.len() > MAX_TITLE_BYTES || title.trim().is_empty() || title.chars().any(char::is_control)
    }) {
        return None;
    }
    Some(index)
}

pub fn replace(path: &Path, stage: &Path, bytes: &[u8]) -> io::Result<()> {
    let result = fs::write(stage, bytes).and_then(|()| fs::rename(stage, path));
    if result.is_err() {
        let _ = fs::remove_file(stage);
    }
    result
}
