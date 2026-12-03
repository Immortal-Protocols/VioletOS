//! The genres and their mixtapes (HANDOFF Round 23, "Music begins with the genres").
//!
//! A track's genre is its `station`. Its tape is the tracks of that station made on the same
//! day, named by the day ("2 December", from `created_at`). The three tapes built into Music
//! keep their names and stand in a genre: Field tape in Lo-Fi Hip-Hop, Night drive in
//! Synth-Pop, Workshop in Cool Jazz. The eighteen stations come first and in their order (a
//! place in the feed is learnt); a genre that is not one of them adds a tile at the end.
use crate::library::{Track, STATIONS};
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

/// The genre of a built-in tape.
pub fn built_in_genre(tape: &str) -> &'static str {
    match tape {
        "Night drive" => "Synth-Pop",
        "Workshop" => "Cool Jazz",
        _ => "Lo-Fi Hip-Hop",
    }
}

/// The genre a track stands in.
pub fn genre_of(t: &Track) -> &str {
    match crate::synth::song(&t.id) {
        Some(song) => built_in_genre(song.tape),
        None => t.station.as_str(),
    }
}

/// The name of the tape a track is on. A track with no day (one that came over the relay,
/// which gives none) is on the tape named after its station, as Music named its tapes before.
pub fn tape_of(t: &Track) -> String {
    match crate::synth::song(&t.id) {
        Some(song) => song.tape.to_owned(),
        None => day_name(t.created_at).unwrap_or_else(|| t.station.clone()),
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

/// Every tape, in the order its first track stands in the library.
pub fn tapes(tracks: &[Track]) -> Vec<Tape<'_>> {
    let mut all: Vec<Tape> = Vec::new();
    for t in tracks {
        let (genre, name) = (genre_of(t), tape_of(t));
        match all.iter_mut().find(|k| k.genre == genre && k.name == name) {
            Some(tape) => tape.tracks.push(t),
            None => all.push(Tape { genre, name, tracks: vec![t] }),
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
        assert_eq!(
            names,
            [
                ("House", "2 December", 2),
                ("Techno", "2 December", 1),
                ("House", "3 December", 1),
                ("Polka", "Polka", 1),
                ("Lo-Fi Hip-Hop", "Field tape", 4),
                ("Synth-Pop", "Night drive", 4),
                ("Cool Jazz", "Workshop", 4)
            ]
        );
        // the eighteen in their order, and a genre that is not one of them at the end
        let g = genres(&tracks);
        assert_eq!((g.len(), g[0], g[17], g[18]), (19, "Future French House", "Cinematic Hip-Hop", "Polka"));
        // a tape plays through, then the next tape of its genre
        assert_eq!(genre_queue(&tracks, "House"), ["1", "3", "4"]);
        set_city(0);
    }
}
