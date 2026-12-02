//! Each clip points to immutable audio and an editable sample range. Trimming
//! and duplicating never rewrite a recording being read by the speaker.
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};
pub const RATE: usize = 16_000;
const LIBRARY: &str = "/data/recorder.library";
#[derive(Clone, Serialize, Deserialize)]
pub struct Clip {
    pub title: String,
    pub created: i64,
    pub source: u64,
    pub seed: Option<u32>,
    pub start: usize,
    pub end: usize,
    pub deleted: bool,
    pub speed: f32,
    pub skip: bool,
    pub enhance: bool,
}
impl Clip {
    pub fn new(id: u64, length: usize, when: i64) -> Self {
        Self {
            title: format!("Recording {id}"),
            created: when,
            source: id,
            seed: None,
            start: 0,
            end: length,
            deleted: false,
            speed: 1.,
            skip: false,
            enhance: false,
        }
    }
    pub fn duration(&self) -> f32 {
        (self.end - self.start) as f32 / RATE as f32
    }
    pub fn read(&self) -> io::Result<Vec<i16>> {
        if let Some(seed) = self.seed {
            let voice = voice(self.end as f64 / RATE as f64, seed);
            return Ok(resample(&voice, self.end)[self.start.min(self.end)..].to_vec());
        }
        use std::io::{Read, Seek, SeekFrom};
        let mut f = fs::File::open(path(self.source))?;
        f.seek(SeekFrom::Start((self.start * 2) as u64))?;
        let mut bytes = vec![0; (self.end - self.start) * 2];
        f.read_exact(&mut bytes)?;
        Ok(bytes
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect())
    }
}
impl Clip {
    /// What its waveform shows: for an example recording that is whole, the reference's own
    /// columns; for everything else those of the sound as it is kept.
    pub fn levels(&self, pcm: &[i16]) -> Vec<f32> {
        match self.seed {
            Some(seed) if self.start == 0 => voice_peaks(&voice(self.end as f64 / RATE as f64, seed)),
            _ => peaks(pcm),
        }
    }
}
pub fn path(id: u64) -> String {
    format!("/data/recorder.{id}.pcm")
}
#[derive(Serialize, Deserialize)]
pub struct Library {
    pub next: u64,
    pub clips: Vec<Clip>,
}
impl Library {
    pub fn open() -> io::Result<Self> {
        match fs::read(LIBRARY) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::examples(violet::time::now_utc())),
            Err(e) => Err(e),
        }
    }
    /// What the reference shows before anything is recorded: two recordings, two and five days old.
    pub fn examples(now: i64) -> Self {
        let mut clips = vec![
            Clip::new(2, 34 * RATE, now - 2 * 86400),
            Clip::new(1, 12 * RATE, now - 5 * 86400),
        ];
        clips[0].seed = Some(3);
        clips[1].seed = Some(7);
        Self { clips, next: 3 }
    }
    pub fn save(&self) -> io::Result<()> {
        let temp = Path::new("/data/recorder.library.tmp");
        fs::write(temp, serde_json::to_vec(self)?)?;
        fs::rename(temp, LIBRARY)
    }
}
/// The rate at which the reference makes its stand-in for a voice (os/apps/recorder.js).
const VOICE_RATE: f64 = 22_050.;
/// Columns of a waveform in a second.
pub const COLUMNS: usize = 20;

/// `voice(duration, seed)` of the reference, as written: syllables of filtered tone with
/// pauses. The same seed always says the same thing, so the example recordings and a
/// simulated input show the waveforms of the reference's pictures.
pub fn voice(duration: f64, seed: u32) -> Vec<f32> {
    let sr = VOICE_RATE;
    let mut d = vec![0f32; ((duration * sr).floor() as usize).max(1)];
    let mut r = seed as u64 * 9301 + 49297;
    let mut rnd = || {
        r = (r * 9301 + 49297) % 233280;
        r as f64 / 233280.
    };
    let mut t = 0.15;
    while t < duration - 0.1 {
        let len = 0.09 + rnd() * 0.22;
        let f0 = 110. + rnd() * 90.;
        let f1 = 500. + rnd() * 900.;
        let gain = 0.25 + rnd() * 0.5;
        let end = d.len().min(((t + len) * sr).floor() as usize);
        for i in (t * sr).floor() as usize..end {
            let x = ((i as f64 / sr - t) / len).clamp(0., 1.);
            let envelope = (std::f64::consts::PI * x).sin().powf(1.5);
            let phase = std::f64::consts::TAU * i as f64 / sr;
            d[i] += (envelope * gain * (0.6 * (f0 * phase).sin() + 0.3 * (f1 * phase).sin() + 0.1 * (rnd() * 2. - 1.))) as f32;
        }
        t += len + if rnd() < 0.18 { 0.5 + rnd() * 0.9 } else { 0.03 + rnd() * 0.08 };
    }
    d
}

/// `peaksOf` of the reference: the loudest of every fourth sample in each twentieth of a second.
pub fn voice_peaks(voice: &[f32]) -> Vec<f32> {
    let win = VOICE_RATE / COLUMNS as f64;
    let n = (voice.len() as f64 / VOICE_RATE * COLUMNS as f64).ceil() as usize;
    (0..n)
        .map(|i| {
            let (a, b) = ((i as f64 * win).floor() as usize, voice.len().min(((i + 1) as f64 * win).floor() as usize));
            let m = (a..b).step_by(4).map(|j| voice[j].abs()).fold(0f32, f32::max);
            (m * 1.4).min(1.)
        })
        .collect()
}

/// The stand-in voice at the recorder's own rate, `count` samples long.
fn resample(voice: &[f32], count: usize) -> Vec<i16> {
    let step = VOICE_RATE / RATE as f64;
    (0..count)
        .map(|n| {
            let at = n as f64 * step;
            let i = at as usize;
            let a = voice.get(i).copied().unwrap_or(0.);
            let b = voice.get(i + 1).copied().unwrap_or(a);
            ((a + (b - a) * at.fract() as f32).clamp(-1., 1.) * 32767.) as i16
        })
        .collect()
}
pub fn peaks(pcm: &[i16]) -> Vec<f32> {
    pcm.chunks(RATE / COLUMNS)
        .map(|w| {
            (w.iter()
                .step_by(4)
                .map(|s| s.unsigned_abs())
                .max()
                .unwrap_or(0) as f32
                * 1.4
                / 32768.)
                .min(1.)
        })
        .collect()
}
/// Minutes and seconds, to the nearest second (`short` of the reference).
pub fn short(time: f32) -> String {
    let s = time.max(0.).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}
pub fn day(at: i64) -> String {
    let days = at.div_euclid(86400);
    match violet::time::now_utc().div_euclid(86400) - days {
        0 => "today".into(),
        1 => "yesterday".into(),
        _ => {
            let (_, m, d) = violet::time::civil(days);
            format!(
                "{d} {}",
                [
                    "January",
                    "February",
                    "March",
                    "April",
                    "May",
                    "June",
                    "July",
                    "August",
                    "September",
                    "October",
                    "November",
                    "December"
                ][(m - 1) as usize]
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_examples_are_the_recordings_of_the_reference() {
        let now = 1_796_000_000;
        let book = Library::examples(now);
        let shown: Vec<_> = book.clips.iter().map(|c| (c.title.as_str(), short(c.duration()), (now - c.created) / 86400)).collect();
        assert_eq!(shown, [("Recording 2", "0:34".to_string(), 2), ("Recording 1", "0:12".to_string(), 5)]);
        assert_eq!(book.next, 3);
    }

    #[test]
    fn a_library_written_when_recordings_had_favourites_still_opens() {
        let old = r#"{"next":2,"clips":[{"title":"Recording 1","created":5,"source":1,"seed":null,"start":0,"end":16000,"favourite":true,"deleted":false,"speed":1.0,"skip":false,"enhance":false}]}"#;
        let book: Library = serde_json::from_str(old).unwrap();
        assert_eq!(book.clips[0].title, "Recording 1");
        assert!(!serde_json::to_string(&book).unwrap().contains("favourite"));
    }

    #[test]
    fn the_stand_in_voice_is_the_reference_s() {
        // the first syllable of voice(34, 3) as the reference's generator gives it
        let v = voice(34., 3);
        assert_eq!(v.len(), 34 * 22_050);
        assert!(v[..3307].iter().all(|s| *s == 0.), "nothing is said in the first 0.15 s");
        let p = voice_peaks(&v);
        assert_eq!(p.len(), 34 * COLUMNS);
        assert!(p[0] == 0. && p.iter().any(|x| *x > 0.5) && p.iter().all(|x| (0. ..=1.).contains(x)));
        // a shorter recording of the same seed says the same thing as far as it goes
        let short = voice_peaks(&voice(4., 3));
        assert_eq!(&p[..60], &short[..60]);
        // and the sound that is kept is as long as the clip
        assert_eq!(resample(&v, 34 * RATE).len(), 34 * RATE);
    }
}
