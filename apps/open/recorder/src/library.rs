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
    pub favourite: bool,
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
            favourite: false,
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
            return Ok(voice(self.end, seed)[self.start..].to_vec());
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
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let now = violet::time::now_utc();
                let mut clips = vec![
                    Clip::new(2, 34 * RATE, now - 2 * 86400),
                    Clip::new(1, 12 * RATE, now - 5 * 86400),
                ];
                clips[0].seed = Some(3);
                clips[1].seed = Some(7);
                Ok(Self { clips, next: 3 })
            }
            Err(e) => Err(e),
        }
    }
    pub fn save(&self) -> io::Result<()> {
        let temp = Path::new("/data/recorder.library.tmp");
        fs::write(temp, serde_json::to_vec(self)?)?;
        fs::rename(temp, LIBRARY)
    }
}
/// The two example recordings use the handoff's syllable generator.
fn voice(count: usize, seed: u32) -> Vec<i16> {
    let mut r = seed * 9301 + 49297;
    let mut rnd = || {
        r = ((r as u64 * 9301 + 49297) % 233280) as u32;
        r as f64 / 233280.
    };
    let mut pcm = vec![0; count];
    let sr = RATE as f64;
    let mut t = 0.15;
    while t < count as f64 / sr - 0.1 {
        let len = 0.09 + rnd() * 0.22;
        let f0 = 110. + rnd() * 90.;
        let f1 = 500. + rnd() * 900.;
        let gain = 0.25 + rnd() * 0.5;
        for i in ((t * sr) as usize)..(((t + len) * sr) as usize).min(count) {
            let x = (i as f64 / sr - t) / len;
            let envelope = (std::f64::consts::PI * x).sin().max(0.).powf(1.5);
            let phase = std::f64::consts::TAU * i as f64 / sr;
            pcm[i] = (32767.
                * envelope
                * gain
                * (0.6 * (f0 * phase).sin() + 0.3 * (f1 * phase).sin() + 0.1 * (rnd() * 2. - 1.)))
                as i16;
        }
        t += len
            + if rnd() < 0.18 {
                0.5 + rnd() * 0.9
            } else {
                0.03 + rnd() * 0.08
            };
    }
    pcm
}
pub fn peaks(pcm: &[i16]) -> Vec<f32> {
    pcm.chunks(RATE / 20)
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
pub fn stamp(time: f32) -> String {
    let s = time.max(0.) as u32;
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
