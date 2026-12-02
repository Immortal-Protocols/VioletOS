//! The three Faceplate mixtapes, rendered into VioletOS's PCM output on demand.
use crate::library::Track;
use std::f64::consts::TAU;
const MINOR: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];
const DORIAN: [i32; 7] = [0, 2, 3, 5, 7, 9, 10];
const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
pub struct Song {
    pub tape: &'static str,
    pub title: &'static str,
    pub bpm: u32,
    root: i32,
    scale: &'static [i32; 7],
    bars: u32,
    density: f64,
    pub seed: u32,
}
pub const LIBRARY: [Song; 12] = [
    Song {
        tape: "Field tape",
        title: "Side A",
        bpm: 84,
        root: 57,
        scale: &MINOR,
        bars: 30,
        density: 0.5,
        seed: 1054,
    },
    Song {
        tape: "Field tape",
        title: "Grey room",
        bpm: 72,
        root: 52,
        scale: &DORIAN,
        bars: 26,
        density: 0.38,
        seed: 1073,
    },
    Song {
        tape: "Field tape",
        title: "Line out",
        bpm: 96,
        root: 60,
        scale: &MAJOR,
        bars: 36,
        density: 0.55,
        seed: 1128,
    },
    Song {
        tape: "Field tape",
        title: "Rotary",
        bpm: 108,
        root: 55,
        scale: &MINOR,
        bars: 40,
        density: 0.62,
        seed: 1171,
    },
    Song {
        tape: "Night drive",
        title: "Signal",
        bpm: 118,
        root: 50,
        scale: &MINOR,
        bars: 44,
        density: 0.6,
        seed: 1185,
    },
    Song {
        tape: "Night drive",
        title: "Sodium",
        bpm: 92,
        root: 53,
        scale: &DORIAN,
        bars: 34,
        density: 0.45,
        seed: 1190,
    },
    Song {
        tape: "Night drive",
        title: "Overpass",
        bpm: 124,
        root: 57,
        scale: &MINOR,
        bars: 48,
        density: 0.66,
        seed: 1253,
    },
    Song {
        tape: "Night drive",
        title: "Idle",
        bpm: 66,
        root: 48,
        scale: &MAJOR,
        bars: 22,
        density: 0.3,
        seed: 1226,
    },
    Song {
        tape: "Workshop",
        title: "Bench",
        bpm: 100,
        root: 62,
        scale: &MAJOR,
        bars: 38,
        density: 0.52,
        seed: 876,
    },
    Song {
        tape: "Workshop",
        title: "Solder",
        bpm: 88,
        root: 59,
        scale: &DORIAN,
        bars: 32,
        density: 0.48,
        seed: 895,
    },
    Song {
        tape: "Workshop",
        title: "Elfenbein",
        bpm: 76,
        root: 64,
        scale: &MAJOR,
        bars: 28,
        density: 0.36,
        seed: 914,
    },
    Song {
        tape: "Workshop",
        title: "Last cut",
        bpm: 112,
        root: 52,
        scale: &MINOR,
        bars: 42,
        density: 0.58,
        seed: 981,
    },
];
fn id(index: usize) -> String {
    format!("faceplate-tape-{index}")
}
pub fn song(id: &str) -> Option<&'static Song> {
    let index = id.strip_prefix("faceplate-tape-")?.parse::<usize>().ok()?;
    LIBRARY.get(index)
}
pub fn include(tracks: &mut Vec<Track>, local: &mut std::collections::HashSet<String>) {
    for (i, s) in LIBRARY.iter().enumerate() {
        let id = id(i);
        local.insert(id.clone());
        if !tracks.iter().any(|t| t.id == id) {
            tracks.push(Track {
                id,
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
    #[test]
    fn seek_matches_streaming() {
        let s = &LIBRARY[0];
        let mut full = vec![0.; 8192];
        s.render(0, &mut full);
        let mut tail = [0.; 1024];
        s.render(7168, &mut tail);
        assert!(tail.iter().any(|x| x.abs() > 0.01));
        for (a, b) in full[7168..].iter().zip(tail) {
            assert!((a - b).abs() < 0.00001)
        }
    }
}
