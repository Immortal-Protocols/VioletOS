//! Persistent local library index, stations list, and local MP3 track storage in /data/music/.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const DATA_DIR: &str = "/data/music";
pub const TRACKS_DIR: &str = "/data/music/tracks";
pub const INDEX_PATH: &str = "/data/music/library.json";
pub const PREFS_PATH: &str = "/data/music/prefs.json";

pub const STATIONS: [&str; 18] = [
    "Future French House",
    "Latin House",
    "House",
    "Synth-Pop",
    "Indie Pop",
    "Classic Rock",
    "Punk Rock",
    "Boom Bap",
    "Lo-Fi Hip-Hop",
    "Country Pop",
    "Cool Jazz",
    "Jazz Fusion",
    "Techno",
    "Latin Techno",
    "Indie Folk",
    "Thrash Metal",
    "Progressive Metal",
    "Cinematic Hip-Hop",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub station: String,
    pub duration_ms: u64,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub played: bool,
    #[serde(default)]
    pub remake: bool,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Prefs {
    pub dark: bool,
    pub shuffle: bool,
    pub repeat: u8, // 0 = off, 1 = all, 2 = one
}

pub fn ensure_dirs() {
    let _ = fs::create_dir_all(TRACKS_DIR);
}

pub fn track_path(id: &str) -> PathBuf {
    Path::new(TRACKS_DIR).join(format!("{id}.mp3"))
}

pub fn is_local(id: &str) -> bool {
    fs::metadata(track_path(id)).is_ok_and(|m| m.len() > 1024)
}

pub fn scan_local_ids() -> HashSet<String> {
    let mut set = HashSet::new();
    let Ok(entries) = fs::read_dir(TRACKS_DIR) else { return set; };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("mp3")
            && entry.metadata().is_ok_and(|m| m.len() > 1024)
        {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                set.insert(stem.to_lowercase());
            }
        }
    }
    set
}

pub fn save_track_bytes(id: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    ensure_dirs();
    let dest = track_path(id);
    let tmp = Path::new(TRACKS_DIR).join(format!("{id}.tmp"));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, &dest)?;
    Ok(dest)
}

pub fn load_index() -> Vec<Track> {
    let Ok(bytes) = fs::read(INDEX_PATH) else { return Vec::new(); };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_index(tracks: &[Track]) {
    ensure_dirs();
    if let Ok(bytes) = serde_json::to_vec(tracks) {
        let tmp = format!("{INDEX_PATH}.tmp");
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, INDEX_PATH);
        }
    }
}

pub fn load_prefs() -> Prefs {
    let Ok(bytes) = fs::read(PREFS_PATH) else { return Prefs::default(); };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_prefs(prefs: &Prefs) {
    ensure_dirs();
    if let Ok(bytes) = serde_json::to_vec(prefs) {
        let tmp = format!("{PREFS_PATH}.tmp");
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, PREFS_PATH);
        }
    }
}
