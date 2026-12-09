//! Persistent local library index, stations list, and local MP3 track storage in /data/music/.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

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
        || {
            let lower = id.to_lowercase();
            lower != id && fs::metadata(track_path(&lower)).is_ok_and(|m| m.len() > 1024)
        }
}

/// True if `id` is a built-in synthesized tape track (always playable offline, never synced to Mac).
pub fn is_builtin(id: &str) -> bool {
    crate::synth::song(id).is_some()
}

/// True if `track` is a real Mac-synced Locomo track (not a built-in placeholder synth track).
pub fn is_mac_track(track: &Track) -> bool {
    !is_builtin(&track.id)
}

/// True if a track can be played immediately offline (either built-in synth or cached in `local_ids`).
pub fn is_cached(id: &str, local_ids: &HashSet<String>) -> bool {
    is_builtin(id) || local_ids.contains(id) || local_ids.contains(&id.to_lowercase())
}

/// Toggle `favorite` on the track matching `id` in `tracks`, returning the new state if found.
pub fn toggle_favorite(tracks: &mut [Track], id: &str) -> Option<bool> {
    let tr = tracks
        .iter_mut()
        .find(|t| t.id == id || t.id.eq_ignore_ascii_case(id))?;
    tr.favorite = !tr.favorite;
    Some(tr.favorite)
}

/// (9 Dec, faceplate 8157a77) Favourites are kept as each title's `favorite`, in the library's
/// index; this file says the owner has changed them (a heart touched in the player or on a row).
pub const FAVOURITES_KEPT: &str = "/data/music/favourites.kept";

/// Until the owner has touched a heart, Favourites holds what the design's first start holds
/// (music.js `favs`: every thirteenth title of the library from its fifth, twelve titles).
pub fn seed_favourites(tracks: &mut [Track]) {
    if fs::metadata(FAVOURITES_KEPT).is_ok() {
        return;
    }
    seed_favourites_into(tracks);
}

pub fn seed_favourites_into(tracks: &mut [Track]) {
    for (n, song) in crate::synth::all().iter().enumerate() {
        if n % 13 == 4 {
            if let Some(t) = tracks.iter_mut().find(|t| t.id == song.id) {
                t.favorite = true;
            }
        }
    }
}

/// A heart was touched: from now on Favourites is the owner's own.
pub fn keep_favourites() {
    ensure_dirs();
    let _ = fs::write(FAVOURITES_KEPT, b"kept\n");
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(id: &str, favorite: bool) -> Track {
        Track {
            id: id.into(),
            title: "Midnight Groove".into(),
            station: "Cool Jazz".into(),
            duration_ms: 142_500,
            favorite,
            played: false,
            remake: false,
            created_at: 1_796_202_000_000,
        }
    }

    #[test]
    fn builtin_vs_mac_and_cached() {
        let mac = sample_track("a1b2c3d4-0000-0000-0000-000000000001", true);
        let builtin = sample_track("faceplate-tape-0", false);
        let standin = sample_track("locomo-house-2-december-1", false);

        assert!(is_mac_track(&mac));
        assert!(!is_builtin(&mac.id));
        assert!(!is_mac_track(&builtin));
        assert!(is_builtin(&builtin.id));
        assert!(!is_mac_track(&standin));
        assert!(is_builtin(&standin.id));

        let mut local_ids = HashSet::new();
        assert!(is_cached(&builtin.id, &local_ids));
        assert!(is_cached(&standin.id, &local_ids));
        assert!(!is_cached(&mac.id, &local_ids));

        local_ids.insert(mac.id.clone());
        assert!(is_cached(&mac.id, &local_ids));
        assert!(is_cached("A1B2C3D4-0000-0000-0000-000000000001", &local_ids));
    }

    #[test]
    fn toggle_favorite_updates_matching_track() {
        let mut tracks = vec![
            sample_track("uuid-1", false),
            sample_track("faceplate-tape-0", true),
        ];
        assert_eq!(toggle_favorite(&mut tracks, "uuid-1"), Some(true));
        assert!(tracks[0].favorite);
        assert_eq!(toggle_favorite(&mut tracks, "UUID-1"), Some(false));
        assert!(!tracks[0].favorite);
        assert_eq!(toggle_favorite(&mut tracks, "faceplate-tape-0"), Some(false));
        assert!(!tracks[1].favorite);
        assert_eq!(toggle_favorite(&mut tracks, "missing"), None);
    }

    #[test]
    fn track_json_roundtrip_preserves_locomo_fields() {
        let orig = Track {
            id: "01234567-89ab-cdef-0123-456789abcdef".into(),
            title: "Solar Drift".into(),
            station: "Future French House".into(),
            duration_ms: 198_400,
            favorite: true,
            played: true,
            remake: true,
            created_at: 1_796_250_600_000,
        };
        let bytes = serde_json::to_vec(&orig).unwrap();
        let decoded: Track = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(decoded.id, orig.id);
        assert_eq!(decoded.title, orig.title);
        assert_eq!(decoded.station, orig.station);
        assert_eq!(decoded.duration_ms, orig.duration_ms);
        assert_eq!(decoded.favorite, orig.favorite);
        assert_eq!(decoded.played, orig.played);
        assert_eq!(decoded.remake, orig.remake);
        assert_eq!(decoded.created_at, orig.created_at);
    }
}
