//! The genres and their mixtapes (HANDOFF Round 23, "Music begins with the genres").
//!
//! A track's genre is its `station`. Its tape is the tracks of that station made on the same
//! day, named by the day ("2 December", from `created_at`). The library Music carries
//! (synth.rs, the reference's own: os/synth.js `library`) names its tapes and genres itself:
//! the three built in keep their names and stand in a genre (Field tape in Lo-Fi Hip-Hop,
//! Night drive in Synth-Pop, Workshop in Cool Jazz), and every genre has the stand-in tapes for
//! what Locomo makes, named by a day. The eighteen stations come first and in their order (a
//! place in the feed is learnt); a genre that is not one of them adds a tile at the end.
use crate::library::{self, Track, STATIONS};
use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// One mixtape: the genre it stands in, its name, its tracks in the library's order.
#[derive(Debug)]
pub struct Tape<'a> {
    pub genre: &'a str,
    pub name: String,
    pub tracks: Vec<&'a Track>,
}

impl Tape<'_> {
    pub fn length_ms(&self) -> u64 {
        self.tracks.iter().map(|t| t.duration_ms).sum()
    }
    pub fn holds(&self, t: &Track) -> bool {
        self.tracks.iter().any(|k| k.id == t.id)
    }
    /// True if this tape contains at least one real Mac-synced Locomo track.
    #[allow(dead_code)]
    pub fn has_mac_tracks(&self) -> bool {
        self.tracks.iter().any(|t| library::is_mac_track(t))
    }
    /// Number of real Mac-synced Locomo tracks on this tape.
    #[allow(dead_code)]
    pub fn mac_count(&self) -> usize {
        self.tracks.iter().filter(|t| library::is_mac_track(t)).count()
    }
    /// Number of tracks on this tape that are playable offline (cached MP3 or built-in synth).
    #[allow(dead_code)]
    pub fn cached_count(&self, local_ids: &HashSet<String>) -> usize {
        self.tracks
            .iter()
            .filter(|t| library::is_cached(&t.id, local_ids))
            .count()
    }
}

/// Summary of the Favorites collection, ordered with real Mac Locomo tracks
/// ahead of built-in placeholder synth tracks.
#[derive(Debug)]
pub struct Favorites<'a> {
    pub tracks: Vec<&'a Track>,
    pub cached_count: usize,
    #[allow(dead_code)]
    pub duration_ms: u64,
    pub uncached_ids: Vec<String>,
}

impl Favorites<'_> {
    pub fn total(&self) -> usize {
        self.tracks.len()
    }
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }
    pub fn uncached_count(&self) -> usize {
        self.uncached_ids.len()
    }
    pub fn all_cached(&self) -> bool {
        self.uncached_ids.is_empty()
    }
    #[allow(dead_code)]
    pub fn queue(&self) -> Vec<String> {
        self.tracks.iter().map(|t| t.id.clone()).collect()
    }
}

/// The city whose clock names the days (the shared setting time.city), read once at start.
static CITY: AtomicUsize = AtomicUsize::new(0);

pub fn set_city(city: usize) {
    CITY.store(city, Relaxed)
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// The day a track was made, as a tape is named by it: "2 December". `created_at` may be in
/// seconds or in milliseconds since 1970; none (0) is no day.
pub fn day_name(created_at: i64) -> Option<String> {
    if created_at <= 0 {
        return None;
    }
    let secs = if created_at > 100_000_000_000 { created_at / 1000 } else { created_at };
    let city = CITY.load(Relaxed);
    let (month, day) = match violet::time::local(violet::time::zone(city), secs) {
        Some(l) => (l.month, l.day),
        None => {
            let (_, m, d) = violet::time::civil(secs.div_euclid(86_400));
            (m, d)
        }
    };
    Some(format!("{day} {}", MONTHS[month as usize - 1]))
}

/// The genre a track stands in.
pub fn genre_of(t: &Track) -> &str {
    match crate::synth::song(&t.id) {
        Some(song) => song.genre,
        None => t.station.as_str(),
    }
}

/// The name of the tape a track is on. A track with no day (one that came over the relay,
/// which gives none) is on the tape named after its station, as Music named its tapes before.
/// (Borrowed where it can be: the lists ask it for every track, every frame they are drawn.)
pub fn tape_of(t: &Track) -> Cow<'_, str> {
    match crate::synth::song(&t.id) {
        Some(song) => Cow::Borrowed(song.tape),
        None => day_name(t.created_at).map_or(Cow::Borrowed(t.station.as_str()), Cow::Owned),
    }
}

/// The genres in the feed: the eighteen stations, then any other a track stands in.
pub fn genres(tracks: &[Track]) -> Vec<&str> {
    let mut all: Vec<&str> = STATIONS.to_vec();
    for t in tracks {
        let g = genre_of(t);
        if !g.is_empty() && !all.contains(&g) {
            all.push(g);
        }
    }
    all
}

/// Every tape, in the order its first track stands in the library, with real Mac Locomo
/// tracks surfaced ahead of built-in placeholder synth tapes.
pub fn tapes(tracks: &[Track]) -> Vec<Tape<'_>> {
    let mut all: Vec<Tape> = Vec::new();
    for t in tracks
        .iter()
        .filter(|t| library::is_mac_track(t))
        .chain(tracks.iter().filter(|t| !library::is_mac_track(t)))
    {
        let (genre, name) = (genre_of(t), tape_of(t));
        match all.iter_mut().find(|k| k.genre == genre && k.name == name) {
            Some(tape) => tape.tracks.push(t),
            None => all.push(Tape { genre, name: name.into_owned(), tracks: vec![t] }),
        }
    }
    all
}

/// The tapes of one genre.
pub fn of_genre<'a>(tracks: &'a [Track], genre: &str) -> Vec<Tape<'a>> {
    tapes(tracks).into_iter().filter(|k| k.genre == genre).collect()
}

/// What plays through: the tracks of a genre, tape after tape.
pub fn genre_queue(tracks: &[Track], genre: &str) -> Vec<String> {
    of_genre(tracks, genre).iter().flat_map(|k| k.tracks.iter().map(|t| t.id.clone())).collect()
}

/// Indices into `tracks` of all favorited tracks, with real Mac Locomo tracks ordered ahead of
/// built-in placeholder synth tracks.
pub fn favorite_indices(tracks: &[Track]) -> Vec<usize> {
    tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.favorite && library::is_mac_track(t))
        .chain(
            tracks
                .iter()
                .enumerate()
                .filter(|(_, t)| t.favorite && !library::is_mac_track(t)),
        )
        .map(|(i, _)| i)
        .collect()
}

/// Build the Favorites collection summary (favorite tracks ordered Mac-first, cached/offline
/// count, total duration, and uncached Mac favorite IDs ready for `SyncCmd::SyncFavorites`).
pub fn favorites<'a>(tracks: &'a [Track], local_ids: &HashSet<String>) -> Favorites<'a> {
    let list: Vec<&'a Track> = favorite_indices(tracks).into_iter().map(|i| &tracks[i]).collect();
    let mut cached_count = 0usize;
    let mut duration_ms = 0u64;
    let mut uncached_ids = Vec::new();
    for &t in &list {
        duration_ms = duration_ms.saturating_add(t.duration_ms);
        if library::is_cached(&t.id, local_ids) {
            cached_count += 1;
        } else if library::is_mac_track(t) {
            uncached_ids.push(t.id.clone());
        }
    }
    Favorites { tracks: list, cached_count, duration_ms, uncached_ids }
}

/// IDs of favorited Mac Locomo tracks not yet cached locally on the phone.
pub fn uncached_favorite_ids(tracks: &[Track], local_ids: &HashSet<String>) -> Vec<String> {
    favorites(tracks, local_ids).uncached_ids
}

/// Number of real Mac-synced Locomo tracks in `tracks`.
#[allow(dead_code)]
pub fn mac_track_count(tracks: &[Track]) -> usize {
    tracks.iter().filter(|t| library::is_mac_track(t)).count()
}

/// Number of real Mac-synced Locomo tracks in `genre`.
#[allow(dead_code)]
pub fn genre_mac_count(tracks: &[Track], genre: &str) -> usize {
    tracks
        .iter()
        .filter(|t| library::is_mac_track(t) && genre_of(t) == genre)
        .count()
}

/// True if `tracks` contains at least one real Mac-synced Locomo track.
#[allow(dead_code)]
pub fn has_mac_tracks(tracks: &[Track]) -> bool {
    tracks.iter().any(library::is_mac_track)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, station: &str, created_at: i64) -> Track {
        Track { id: id.into(), title: id.into(), station: station.into(), duration_ms: 60_000, favorite: false, played: false, remake: false, created_at }
    }

    #[test]
    fn a_tape_is_a_genre_on_one_day() {
        set_city(15); // Berlin
        // 2 December 2026, 10:00 and 23:30 in Berlin; 3 December 00:30 in Berlin
        let (a, b, c) = (1_796_202_000, 1_796_250_600, 1_796_254_200);
        let mut tracks = vec![track("1", "House", a), track("2", "Techno", a), track("3", "House", b * 1000), track("4", "House", c), track("5", "Polka", 0)];
        crate::synth::include(&mut tracks, &mut Default::default());
        let all = tapes(&tracks);
        let names: Vec<_> = all.iter().map(|k| (k.genre, k.name.as_str(), k.tracks.len())).collect();
        // the library's tapes of a genre are named by a day as Locomo's are: a track made that
        // day in that genre is on the same tape (House has one stand-in tape of six, Techno's
        // first is 2 December)
        let stand = |g: &str, n: &str| crate::synth::all().iter().filter(|s| s.genre == g && s.tape == n).count();
        assert_eq!((stand("House", "2 December"), stand("Techno", "2 December")), (6, 6));
        assert_eq!(
            names[..5],
            [("House", "2 December", 2 + 6), ("Techno", "2 December", 1 + 6), ("House", "3 December", 1), ("Polka", "Polka", 1), ("Future French House", "2 December", 5)]
        );
        // every other tape of the library, once, in the reference's order: 31 less the two above
        assert_eq!(all.len(), 4 + 31 - 2);
        let field = all.iter().position(|k| k.name == "Field tape").unwrap();
        assert_eq!((all[field].genre, all[field + 1].genre, all[field + 1].name.as_str()), ("Lo-Fi Hip-Hop", "Lo-Fi Hip-Hop", "2 December"));
        // the eighteen in their order, and a genre that is not one of them at the end
        let g = genres(&tracks);
        assert_eq!((g.len(), g[0], g[17], g[18]), (19, "Future French House", "Cinematic Hip-Hop", "Polka"));
        // a tape plays through, then the next tape of its genre
        let queue = genre_queue(&tracks, "House");
        assert_eq!((queue.len(), &queue[..3], queue.last().unwrap().as_str()), (9, &["1".to_string(), "3".into(), "locomo-house-2-december-1".into()][..], "4"));
        set_city(0);
    }

    #[test]
    fn favorites_summary_orders_mac_ahead_of_synth_and_tracks_cache() {
        let mut tracks = vec![
            Track {
                id: "faceplate-tape-0".into(),
                title: "Side A".into(),
                station: "Field tape".into(),
                duration_ms: 90_000,
                favorite: true,
                played: false,
                remake: false,
                created_at: 0,
            },
            Track {
                id: "mac-cached".into(),
                title: "Cached Sunset".into(),
                station: "Cool Jazz".into(),
                duration_ms: 120_000,
                favorite: true,
                played: true,
                remake: false,
                created_at: 1_796_202_000,
            },
            Track {
                id: "mac-unfav".into(),
                title: "Skipped".into(),
                station: "Cool Jazz".into(),
                duration_ms: 60_000,
                favorite: false,
                played: false,
                remake: false,
                created_at: 1_796_202_000,
            },
            Track {
                id: "mac-remote".into(),
                title: "Cloud Neon".into(),
                station: "Synth-Pop".into(),
                duration_ms: 150_000,
                favorite: true,
                played: false,
                remake: false,
                created_at: 1_796_250_600,
            },
        ];
        let mut local = HashSet::from(["mac-cached".to_string()]);
        let favs = favorites(&tracks, &local);
        assert_eq!(favs.total(), 3);
        assert!(!favs.is_empty());
        assert_eq!(favs.queue(), vec!["mac-cached", "mac-remote", "faceplate-tape-0"]);
        assert_eq!(favorite_indices(&tracks), vec![1, 3, 0]);
        assert_eq!(favs.cached_count, 2); // mac-cached + built-in faceplate-tape-0
        assert_eq!(favs.duration_ms, 360_000);
        assert_eq!(favs.uncached_count(), 1);
        assert!(!favs.all_cached());
        assert_eq!(favs.uncached_ids, vec!["mac-remote"]);
        assert_eq!(uncached_favorite_ids(&tracks, &local), vec!["mac-remote"]);

        // Once mac-remote is cached, all favorites are playable offline.
        local.insert("mac-remote".into());
        let favs2 = favorites(&tracks, &local);
        assert_eq!(favs2.cached_count, 3);
        assert!(favs2.all_cached());
        assert!(favs2.uncached_ids.is_empty());

        // Clear all favorites -> empty summary.
        for t in &mut tracks {
            t.favorite = false;
        }
        let empty = favorites(&tracks, &local);
        assert!(empty.is_empty());
        assert_eq!((empty.total(), empty.cached_count, empty.duration_ms), (0, 0, 0));
        assert!(empty.all_cached());
    }

    #[test]
    fn tapes_surface_mac_tracks_ahead_of_synth_even_when_unsorted() {
        // Put built-in synth tracks BEFORE real Mac tracks in the slice.
        // Use noon timestamps on dates that are distinct from built-in tapes in every timezone
        // (and do not mutate global `CITY` so parallel tests never race).
        let mut tracks = Vec::new();
        let mut local = HashSet::new();
        crate::synth::include(&mut tracks, &mut local);
        let nov_15_noon = 1_794_744_000; // 2026-11-15 12:00 UTC -> "15 November" in every zone
        let dec_02_noon = 1_796_212_800; // 2026-12-02 12:00 UTC -> "2 December" in every zone
        tracks.push(track("mac-1", "Cool Jazz", nov_15_noon));
        tracks.push(track("mac-2", "House", dec_02_noon));
        local.insert("mac-1".into());

        assert!(has_mac_tracks(&tracks));
        assert_eq!(mac_track_count(&tracks), 2);
        assert_eq!(genre_mac_count(&tracks, "Cool Jazz"), 1);
        assert_eq!(genre_mac_count(&tracks, "Techno"), 0);

        let jazz_tapes = of_genre(&tracks, "Cool Jazz");
        assert!(jazz_tapes[0].has_mac_tracks());
        assert_eq!(jazz_tapes[0].mac_count(), 1);
        assert_eq!(jazz_tapes[0].tracks[0].id, "mac-1");
        assert_eq!(jazz_tapes[0].cached_count(&local), 1);
        assert!(!jazz_tapes[1].has_mac_tracks());

        let house_tapes = of_genre(&tracks, "House");
        assert!(house_tapes[0].has_mac_tracks());
        assert_eq!(house_tapes[0].tracks[0].id, "mac-2");
        assert_eq!(house_tapes[0].cached_count(&local), 6); // 6 built-in synth tracks, mac-2 uncached
    }
}
