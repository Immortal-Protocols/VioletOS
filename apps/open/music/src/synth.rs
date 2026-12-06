//! Every mixtape of the reference's library (os/synth.js `library`: the three built in, then
//! the stand-ins for what Locomo makes, genre by genre; tapes_data.rs, written by
//! tools/locomo_tapes.py), rendered into VioletOS's PCM output on demand by the reference's own
//! voices (os/synth.js `_schedule`).
use crate::library::Track;
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::OnceLock;
pub const MINOR: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];
pub const DORIAN: [i32; 7] = [0, 2, 3, 5, 7, 9, 10];
pub const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
/// One track of a mixtape: a seed, a tempo and a scale; the same seed always plays the same piece.
#[derive(Debug)]
pub struct Song {
    /// Stable: the twelve built in keep faceplate-tape-0 to 11, a stand-in is
    /// locomo-GENRE-TAPE-N (tools/locomo_tapes.py).
    pub id: &'static str,
    pub tape: &'static str,
    pub genre: &'static str,
    pub title: &'static str,
    pub bpm: u32,
    pub root: i32,
    pub scale: &'static [i32; 7],
    pub bars: u32,
    pub density: f64,
    pub seed: u32,
}
/// The whole library, in the reference's order.
pub fn all() -> &'static [Song] {
    &crate::tapes_data::SONGS
}
/// The song of a track of the library, or None for a track from elsewhere (Locomo's own,
/// which come with ids of their own). Called for every track a list shows, so it is a lookup.
pub fn song(id: &str) -> Option<&'static Song> {
    static BY_ID: OnceLock<HashMap<&'static str, &'static Song>> = OnceLock::new();
    if !id.starts_with("faceplate-tape-") && !id.starts_with("locomo-") {
        return None;
    }
    BY_ID.get_or_init(|| all().iter().map(|s| (s.id, s)).collect()).get(id).copied()
}
/// The library's tracks into `tracks` (real Mac Locomo tracks first, then Music's own
/// mixtapes in the library's order); one already there (from library.json) keeps its
/// favourite and its plays and takes the library's title, tape and length.
pub fn include(tracks: &mut Vec<Track>, local: &mut std::collections::HashSet<String>) {
    let mut mac = Vec::new();
    let mut own = Vec::new();
    let mut have = std::collections::HashSet::new();
    for mut t in tracks.drain(..) {
        if let Some(s) = song(&t.id) {
            if have.insert(s.id) {
                (t.title, t.station, t.duration_ms) = (s.title.into(), s.tape.into(), s.length() / 48);
                own.push(t);
            }
        } else {
            mac.push(t);
        }
    }
    tracks.extend(mac);
    tracks.extend(own);
    for s in all() {
        local.insert(s.id.into());
        if !have.contains(s.id) {
            tracks.push(Track {
                id: s.id.into(),
                title: s.title.into(),
                station: s.tape.into(),
                duration_ms: s.length() / 48,
                played: false,
                favorite: false,
                remake: false,
                created_at: 0,
            })
        }
    }
}
/// The Mac's library arrives: it replaces Locomo's tracks while preserving any cached metadata
/// (`created_at`, `played`, `remake`, non-empty `station`, non-zero `duration_ms`) omitted by
/// a relay page; Music's own mixtapes stay, with their favourites and plays (after the Mac's,
/// as `include` leaves them). `local` is the tracks on the phone, scanned again by the caller.
pub fn take_in(tracks: &mut Vec<Track>, from_mac: Vec<Track>, local: &mut std::collections::HashSet<String>) {
    let mut prev_mac: HashMap<String, Track> = HashMap::new();
    let mut own: Vec<Track> = Vec::new();
    for t in tracks.drain(..) {
        if song(&t.id).is_some() {
            own.push(t);
        } else {
            prev_mac.entry(t.id.to_lowercase()).or_insert(t);
        }
    }
    let mut seen_mac = std::collections::HashSet::new();
    for mut t in from_mac {
        if song(&t.id).is_some() || t.id.is_empty() {
            continue;
        }
        let key = t.id.to_lowercase();
        if !seen_mac.insert(key.clone()) {
            continue;
        }
        t.id = key.clone();
        if let Some(prev) = prev_mac.get(&key) {
            if t.created_at <= 0 && prev.created_at > 0 {
                t.created_at = prev.created_at;
            }
            if t.station.is_empty() && !prev.station.is_empty() {
                t.station = prev.station.clone();
            }
            if t.duration_ms == 0 && prev.duration_ms > 0 {
                t.duration_ms = prev.duration_ms;
            }
            if t.title.is_empty() && !prev.title.is_empty() {
                t.title = prev.title.clone();
            }
            t.played |= prev.played;
            t.remake |= prev.remake;
        }
        tracks.push(t);
    }
    tracks.extend(own);
    include(tracks, local);
}
fn random(seed: u32, a: u32, b: u32) -> f64 {
    let t = seed
        .wrapping_mul(374761393)
        .wrapping_add(a.wrapping_mul(668265263))
        .wrapping_add(b.wrapping_mul(2147483647));
    let t = (t ^ (t >> 15)).wrapping_mul(t | 1);
    let t = t ^ t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
    (t ^ (t >> 14)) as f64 / 4294967296.
}
impl Song {
    pub fn length(&self) -> u64 {
        self.bars as u64 * 240 * 48000 / self.bpm as u64
    }
    pub fn render(&self, start: u64, mix: &mut [f32]) {
        mix.fill(0.);
        let step = 15. * 48000. / self.bpm as f64;
        let first = ((start as f64 / step).floor() as u32).saturating_sub(16);
        let last = ((start + mix.len() as u64) as f64 / step).ceil() as u32;
        for i in first..last.min(self.bars * 16) {
            let bar = i / 16;
            let beat = i % 16;
            let chord = [0, 5, 3, 4, 0, 3, 5, 4]
                [(bar as usize + (random(self.seed, 1, 0) * 8.) as usize) % 8];
            let origin = (i as f64 * step).round() as u64;
            let mut note = |deg: i32, oct: i32, steps: f64, peak: f64, triangle: bool| {
                let midi = self.root
                    + 12 * oct
                    + self.scale[deg.rem_euclid(7) as usize]
                    + 12 * deg.div_euclid(7);
                let hz = 440. * 2f64.powf((midi - 69) as f64 / 12.);
                let duration = (steps * step) as u64;
                let lo = start.max(origin);
                let hi = (start + mix.len() as u64).min(origin + duration);
                if hi <= lo {
                    return;
                }
                let decay = (0.0001 / peak).ln() / (duration as f64 - 384.).max(1.);
                let mut gain = peak * (decay * ((lo - origin) as f64 - 384.).max(0.)).exp();
                let drop = decay.exp();
                for frame in lo..hi {
                    let k = (frame - origin) as f64;
                    let phase = k * hz / 48000.;
                    let wave = if triangle {
                        1. - 4. * ((phase + 0.25).fract() - 0.5).abs()
                    } else {
                        (TAU * phase).sin()
                    };
                    let envelope = if k < 384. {
                        0.0001 + (peak - 0.0001) * k / 384.
                    } else {
                        let g = gain;
                        gain *= drop;
                        g
                    };
                    mix[(frame - start) as usize] += (wave * envelope * 0.5) as f32;
                }
            };
            if beat % 8 == 0 || beat == 6 && random(self.seed, bar, 2) > 0.5 {
                note(chord, -2, 5., 0.5, false)
            }
            if beat == 0 {
                for d in [0, 2, 4] {
                    note(chord + d, 0, 15., 0.07, false)
                }
            }
            if random(self.seed, i, 3) < self.density {
                let d = [0, 2, 4, 6, 7, 9][(random(self.seed, i, 4) * 6.) as usize];
                note(
                    chord + d,
                    1,
                    if random(self.seed, i, 5) > 0.7 {
                        3.
                    } else {
                        1.4
                    },
                    0.16,
                    true,
                );
            }
            if beat % 4 == 2 && random(self.seed, i, 6) < 0.85 {
                for frame in start.max(origin)..(start + mix.len() as u64).min(origin + 2880) {
                    let k = (frame - origin) as u32;
                    let noise = random(self.seed, k, 11) - random(self.seed, k.wrapping_sub(1), 11);
                    mix[(frame - start) as usize] +=
                        (noise * 0.04 * (0.0001f64 / 0.08).powf(k as f64 / 2400.)) as f32;
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn side_a() -> &'static Song {
        song("faceplate-tape-0").unwrap()
    }

    #[test]
    fn seek_matches_streaming() {
        let s = side_a();
        let mut full = vec![0.; 8192];
        s.render(0, &mut full);
        let mut tail = [0.; 1024];
        s.render(7168, &mut tail);
        assert!(tail.iter().any(|x| x.abs() > 0.01));
        for (a, b) in full[7168..].iter().zip(tail) {
            assert!((a - b).abs() < 0.00001)
        }
    }

    /// The reference's library (os/synth.js `library` at Faceplate 6c4c3f4, evaluated by
    /// tools/locomo_tapes.py): tapes and tracks of every genre, in the phone's order.
    #[test]
    fn the_library_is_the_references() {
        let counts: Vec<(&str, usize, usize)> = crate::library::STATIONS
            .iter()
            .map(|&g| {
                let of: Vec<&Song> = all().iter().filter(|s| s.genre == g).collect();
                let tapes: HashSet<&str> = of.iter().map(|s| s.tape).collect();
                (g, tapes.len(), of.len())
            })
            .collect();
        assert_eq!(
            counts,
            [
                ("Future French House", 2, 9),
                ("Latin House", 2, 9),
                ("House", 1, 6),
                ("Synth-Pop", 3, 15),
                ("Indie Pop", 1, 6),
                ("Classic Rock", 1, 4),
                ("Punk Rock", 1, 5),
                ("Boom Bap", 1, 4),
                ("Lo-Fi Hip-Hop", 2, 8),
                ("Country Pop", 3, 15),
                ("Cool Jazz", 2, 10),
                ("Jazz Fusion", 3, 17),
                ("Techno", 2, 11),
                ("Latin Techno", 1, 6),
                ("Indie Folk", 1, 4),
                ("Thrash Metal", 2, 11),
                ("Progressive Metal", 1, 4),
                ("Cinematic Hip-Hop", 2, 9),
            ]
        );
        assert_eq!(all().len(), 153);
        // genre by genre, a genre's tapes together (the reference's order)
        let mut seen: Vec<&str> = Vec::new();
        for s in all() {
            if seen.last() != Some(&s.genre) {
                assert!(!seen.contains(&s.genre), "{} twice", s.genre);
                seen.push(s.genre);
            }
        }
        assert_eq!(seen, crate::library::STATIONS);
        // a few tracks as the reference has them: the first of all, Lo-Fi Hip-Hop's day tape
        // (music-shelf.png: 4 tracks, 9:49), the built-in tapes with the reference's seeds
        let s = &all()[0];
        assert_eq!((s.genre, s.tape, s.title, s.bpm, s.root, s.bars, s.density, s.seed), ("Future French House", "2 December", "Tin roof", 119, 48, 45, 0.51, 12736));
        let day: Vec<&Song> = all().iter().filter(|s| s.genre == "Lo-Fi Hip-Hop" && s.tape == "2 December").collect();
        assert_eq!(day.iter().map(|s| s.title).collect::<Vec<_>>(), ["Signal box", "Crossing", "Junction", "Reservoir"]);
        assert_eq!((day.iter().map(|s| s.length()).sum::<u64>() / 48 + 500) / 1000, 9 * 60 + 49);
        let field: Vec<(&str, &str, u32)> = all().iter().filter(|s| s.tape == "Field tape").map(|s| (s.genre, s.title, s.seed)).collect();
        assert_eq!(field, [("Lo-Fi Hip-Hop", "Side A", 9023), ("Lo-Fi Hip-Hop", "Grey room", 9042), ("Lo-Fi Hip-Hop", "Line out", 9097), ("Lo-Fi Hip-Hop", "Rotary", 9140)]);
        assert_eq!(song("faceplate-tape-8").map(|s| (s.genre, s.tape, s.title)), Some(("Cool Jazz", "Workshop", "Bench")));
        // the built-in tape first in its genre, then the days
        let synth: Vec<&str> = all().iter().filter(|s| s.genre == "Synth-Pop").map(|s| s.tape).collect();
        assert_eq!((synth[0], synth[3], synth[4]), ("Night drive", "Night drive", "2 December"));
    }

    /// Every track is a piece the synthesiser plays: sound at its start, in its middle and up
    /// to its last frame, never past full scale.
    #[test]
    fn every_track_renders() {
        let mut chunk = vec![0f32; 4096];
        for s in all() {
            assert!(s.bars >= 8 && s.bpm > 0 && s.density > 0. && s.density < 1., "{}", s.id);
            let length = s.length();
            assert!(length > 60 * 48_000 && length < 6 * 60 * 48_000, "{} {length}", s.id);
            for at in [0, length / 2, length - 1024] {
                let n = (length - at).min(chunk.len() as u64) as usize;
                s.render(at, &mut chunk[..n]);
                assert!(chunk[..n].iter().all(|x| x.is_finite() && x.abs() < 1.5), "{} at {at}", s.id);
                if at < length - 1024 {
                    assert!(chunk[..n].iter().any(|x| x.abs() > 0.005), "{} silent at {at}", s.id);
                }
            }
        }
    }

    /// Ids never move: the twelve built in keep theirs (library.json's favourites and plays
    /// find them), a stand-in's is its genre, its tape and its place on it.
    #[test]
    fn ids_are_stable() {
        let old = ["Side A", "Grey room", "Line out", "Rotary", "Signal", "Sodium", "Overpass", "Idle", "Bench", "Solder", "Elfenbein", "Last cut"];
        for (i, title) in old.iter().enumerate() {
            assert_eq!(song(&format!("faceplate-tape-{i}")).map(|s| s.title), Some(*title));
        }
        let ids: HashSet<&str> = all().iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), all().len(), "two tracks with one id");
        assert_eq!(song("locomo-lo-fi-hip-hop-2-december-1").map(|s| s.title), Some("Signal box"));
        assert_eq!(song("locomo-future-french-house-30-november-1").map(|s| s.title), Some("Zinc"));
        for s in all().iter().filter(|s| !s.id.starts_with("faceplate-tape-")) {
            let tape = s.tape.to_lowercase().replace(' ', "-");
            assert!(s.id.starts_with(&format!("locomo-{}-{tape}-", s.genre.to_lowercase().replace(' ', "-"))), "{}", s.id);
            assert_eq!(song(s.id).map(|k| k.id), Some(s.id));
        }
        assert!(song("0b6a1f9e-locomo").is_none() && song("faceplate-tape-12").is_none() && song("locomo-nothing").is_none());
    }

    /// The library joins what library.json holds: a track kept there keeps its favourite and
    /// its plays and takes the library's names; nothing is there twice, however often.
    #[test]
    fn include_keeps_the_index() {
        let kept = Track { id: "locomo-house-2-december-1".into(), title: "old".into(), station: "House".into(), duration_ms: 1, favorite: true, played: true, remake: false, created_at: 0 };
        let theirs = Track { id: "uuid-1".into(), title: "Made on the Mac".into(), station: "House".into(), duration_ms: 90_000, favorite: false, played: false, remake: false, created_at: 0 };
        let mut tracks = vec![theirs, kept];
        let mut local = HashSet::new();
        include(&mut tracks, &mut local);
        include(&mut tracks, &mut local);
        assert_eq!(tracks.len(), 2 + 152);
        assert_eq!(local.len(), 153);
        let k = &tracks[1];
        assert!(k.favorite && k.played);
        assert_eq!((k.title.as_str(), k.station.as_str(), k.duration_ms), (all()[18].title, "2 December", all()[18].length() / 48));
        assert_eq!(all()[18].id, "locomo-house-2-december-1");
        assert_eq!(tracks[0].title, "Made on the Mac");
        let ids: HashSet<&str> = tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.len(), tracks.len());
    }

    /// The Mac's library arriving replaces Locomo's tracks and keeps Music's own, with their
    /// favourites and plays; the whole library is there once, whatever the Mac sends.
    #[test]
    fn the_macs_library_keeps_musics_own() {
        let mac = |id: &str| Track { id: id.into(), title: id.into(), station: "House".into(), duration_ms: 90_000, favorite: false, played: false, remake: false, created_at: 0 };
        let mut tracks = vec![mac("old-uuid")];
        let mut local = HashSet::new();
        include(&mut tracks, &mut local);
        let fav = tracks.iter_mut().find(|t| t.id == "locomo-techno-2-december-2").unwrap();
        (fav.favorite, fav.played) = (true, true);
        // (a Mac that somehow lists one of Music's ids does not double it or take its flags)
        take_in(&mut tracks, vec![mac("new-uuid"), mac("locomo-techno-2-december-2")], &mut local);
        assert_eq!(tracks.len(), 1 + 153);
        assert_eq!(tracks[0].id, "new-uuid");
        assert!(!tracks.iter().any(|t| t.id == "old-uuid"));
        let fav = tracks.iter().find(|t| t.id == "locomo-techno-2-december-2").unwrap();
        assert!(fav.favorite && fav.played && fav.station == "2 December");
        assert_eq!(tracks.iter().filter(|t| t.id == "locomo-techno-2-december-2").count(), 1);
    }

    #[test]
    fn include_orders_mac_tracks_ahead_of_synth() {
        let synth_first = Track {
            id: "faceplate-tape-0".into(),
            title: "old".into(),
            station: "Field tape".into(),
            duration_ms: 1,
            favorite: true,
            played: false,
            remake: false,
            created_at: 0,
        };
        let mac_second = Track {
            id: "mac-uuid-1".into(),
            title: "Velvet Espresso".into(),
            station: "Cool Jazz".into(),
            duration_ms: 154_000,
            favorite: true,
            played: false,
            remake: false,
            created_at: 1_796_202_000,
        };
        let mut tracks = vec![synth_first, mac_second];
        let mut local = HashSet::new();
        include(&mut tracks, &mut local);
        assert_eq!(tracks[0].id, "mac-uuid-1");
        assert_eq!(tracks[0].station, "Cool Jazz");
        assert_eq!(tracks[0].duration_ms, 154_000);
        assert_eq!(tracks[0].created_at, 1_796_202_000);
        assert!(tracks[0].favorite);
        assert_eq!(tracks[1].id, "faceplate-tape-0");
        assert!(tracks[1].favorite);
        assert_eq!(tracks.len(), 1 + 153);
    }

    #[test]
    fn take_in_preserves_lan_metadata_across_relay_sync() {
        let lan_track = Track {
            id: "A1B2C3D4-0000-0000-0000-000000000001".into(),
            title: "Late Night Train".into(),
            station: "Lo-Fi Hip-Hop".into(),
            duration_ms: 182_340,
            favorite: false,
            played: true,
            remake: true,
            created_at: 1_796_250_600_000,
        };
        let mut tracks = Vec::new();
        let mut local = HashSet::new();
        take_in(&mut tracks, vec![lan_track], &mut local);
        assert_eq!(tracks[0].id, "a1b2c3d4-0000-0000-0000-000000000001");
        assert_eq!(tracks[0].created_at, 1_796_250_600_000);

        // Now simulate a Relay browse sync where created_at/played/remake are omitted (0/false)
        // and favorite was toggled on the Mac, plus a duplicate entry from page shift.
        let relay_track = Track {
            id: "a1b2c3d4-0000-0000-0000-000000000001".into(),
            title: "Late Night Train".into(),
            station: "Lo-Fi Hip-Hop".into(),
            duration_ms: 182_340,
            favorite: true,
            played: false,
            remake: false,
            created_at: 0,
        };
        take_in(&mut tracks, vec![relay_track.clone(), relay_track], &mut local);
        assert_eq!(tracks.len(), 1 + 153);
        let t = &tracks[0];
        assert_eq!(t.id, "a1b2c3d4-0000-0000-0000-000000000001");
        assert_eq!(t.station, "Lo-Fi Hip-Hop");
        assert_eq!(t.duration_ms, 182_340);
        assert_eq!(t.created_at, 1_796_250_600_000);
        assert!(t.favorite);
        assert!(t.played);
        assert!(t.remake);
    }
}
