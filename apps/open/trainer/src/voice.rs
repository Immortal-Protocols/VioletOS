//! The coach's voice: clips companion Violet renders from text (the same
//! voice Violet speaks with), kept on the phone so a workout never waits on
//! the network. Each clip is kept in memory for as long as Trainer runs and,
//! when /data has room to spare, in /data/trainer/voice/, one file per line,
//! named by a hash of its text: 24 kHz µ-law, as `violet::agent::Speak`
//! delivers them. The disk copy is only a saving for the next start: clips
//! never take the room the workout itself is saved in (`RESERVE`), so a small
//! volume keeps the voice for this session and the workout's progress too.
//! `Cache::fetch` renders the missing ones in batches on a thread and reports
//! progress; `Cache::clip` reads one back as 48 kHz s16 ready to play.
//!
//! The Agent takes two requests from an app at once (agent llm.rs `PER_APP`),
//! questions and speech together, so the voice keeps out of planning's way
//! (`Lane`): one fetch sends at a time, a newer fetch cancels the older, and
//! no batch starts while a question is out.
//!
//! A file is `VCL1`, the rate as a u32 LE, then the µ-law bytes. Its name is
//! the 16 hex digits of the text's 64-bit FNV-1a hash.
//! OWNER: audio agent.
use crate::audio::{mulaw, upsample};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use violet::agent::Cancel;

#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// `have` of `want` lines are ready.
    Ready { have: usize, want: usize },
    /// Violet cannot speak now (offline, no voice on the Mac, ...): its words.
    Unavailable(String),
    Done,
}

pub struct Cache {
    pub dir: PathBuf,
    /// Clips rendered while Trainer runs, by `key`: rate and µ-law bytes.
    held: Arc<Mutex<HashMap<String, (u32, Vec<u8>)>>>,
    lane: Arc<Lane>,
}

/// Trainer's share of the Agent's two requests, between the voice and the
/// questions (planning, the debrief).
#[derive(Default)]
pub struct Lane {
    /// Questions out now: no voice batch starts meanwhile.
    asks: AtomicUsize,
    /// Voice batches on the connection now (0 or 1).
    speaking: AtomicUsize,
    /// The newest fetch's cancel: a newer fetch stops it.
    current: Mutex<Option<Cancel>>,
    /// Held by the fetch thread that sends, so one sends at a time.
    turn: Mutex<()>,
}

/// A question out, for as long as it is held.
pub struct Asking(Arc<Lane>);

impl Drop for Asking {
    fn drop(&mut self) {
        self.0.asks.fetch_sub(1, Ordering::SeqCst);
    }
}

/// How often waits look again.
const LOOK: Duration = Duration::from_millis(50);

impl Lane {
    /// A question is going out: no voice batch starts until the returned
    /// guard is dropped. (A batch already out keeps going: with the question
    /// that is two. Planning drops its fetch first, which cancels it.)
    pub fn ask(self: &Arc<Self>) -> Asking {
        self.asks.fetch_add(1, Ordering::SeqCst);
        Asking(self.clone())
    }
    /// Wait up to `max` for the voice to leave the connection (a cancelled
    /// batch goes once the Agent has seen it close).
    pub fn wait_quiet(&self, max: Duration) {
        let until = Instant::now() + max;
        while self.speaking.load(Ordering::SeqCst) > 0 && Instant::now() < until {
            std::thread::sleep(LOOK);
        }
    }
    /// Wait while a question is out; false once `cancel` says stop.
    fn wait_for_asks(&self, cancel: &Cancel) -> bool {
        while self.asks.load(Ordering::SeqCst) > 0 {
            if cancel.is_cancelled() {
                return false;
            }
            std::thread::sleep(LOOK);
        }
        !cancel.is_cancelled()
    }
    /// A new fetch: the one before it stops.
    fn supersede(&self, cancel: &Cancel) {
        if let Some(old) = self.current.lock().unwrap_or_else(|e| e.into_inner()).replace(cancel.clone()) {
            old.cancel();
        }
    }
}

/// A fetch in progress; dropping it cancels the fetch.
pub struct Fetch {
    pub rx: Receiver<Progress>,
    cancel: Cancel,
}

impl Drop for Fetch {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// A question that answered `busy` (Trainer's own requests leaving, say) is
/// asked once more after `wait`; a cancelled one is not.
pub fn ask_retrying<T>(mut send: impl FnMut() -> Result<T, violet::agent::Error>, wait: Duration, cancel: &Cancel) -> Result<T, violet::agent::Error> {
    match send() {
        Err(e) if e.code == "busy" && !cancel.is_cancelled() => {
            std::thread::sleep(wait);
            if cancel.is_cancelled() {
                return Err(e);
            }
            send()
        }
        r => r,
    }
}

const MAGIC: &[u8; 4] = b"VCL1";
/// Lines per `Speak` request: small, so a cancelled fetch has little in flight.
const BATCH: usize = 12;
/// The longest line `Speak` takes.
const MAX_CHARS: usize = 240;
/// A clip not used for this long goes in `tidy`.
const UNUSED: Duration = Duration::from_secs(30 * 24 * 3600);
/// A temporary file this old is left from an interrupted fetch.
const STALE_TEMP: Duration = Duration::from_secs(600);
/// Peak after normalising: about -3 dBFS.
const PEAK: f32 = 23_197.0;
/// The most a quiet clip is raised (24 dB).
const MAX_GAIN: f32 = 16.0;
/// Below this (after normalising, about -40 dBFS) is silence at the ends.
const QUIET: i16 = 328;
/// Silence kept before and after the words: 30 ms at 48 kHz.
const PAD: usize = 1440;
/// What /data must still hold after a clip is written there: the plan, the
/// workout in progress and the history come first.
const RESERVE: u64 = 1 << 20;

/// Bytes the app may still store under `dir` (its quota or the volume,
/// whichever is less), when the system says.
fn room(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut st) } != 0 || st.f_frsize == 0 {
        return None;
    }
    Some(st.f_bavail as u64 * st.f_frsize as u64)
}

/// The file name for a line: its FNV-1a hash in 16 hex digits.
fn key(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn is_key(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// A line `Speak` can render.
fn speakable(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= MAX_CHARS
}

/// Write a clip under a temporary name, then rename it into place. Nothing
/// is left behind when it does not fit (the quota shows at `sync_all`).
fn store(dir: &Path, text: &str, rate: u32, mulaw: &[u8]) -> std::io::Result<()> {
    let name = key(text);
    let temp = dir.join(format!("{name}.tmp"));
    let written = (|| {
        let mut f = fs::File::create(&temp)?;
        f.write_all(MAGIC)?;
        f.write_all(&rate.to_le_bytes())?;
        f.write_all(mulaw)?;
        f.sync_all()
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    fs::rename(&temp, dir.join(name))
}

/// Keep a clip on disk too, if that leaves `RESERVE` free. Without an answer
/// about the room left it is tried, and a failure costs nothing.
fn keep_on_disk(dir: &Path, text: &str, rate: u32, mulaw: &[u8]) {
    let need = mulaw.len() as u64 + 8 + RESERVE;
    if room(dir).is_some_and(|free| free < need) {
        return;
    }
    let _ = store(dir, text, rate, mulaw);
}

/// Mark a clip used now, for `tidy`.
fn touch(path: &Path) {
    if let Ok(f) = fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

impl Cache {
    /// /data/trainer/voice (VIOLET_HOST_DATA on the Mac host).
    pub fn open(lane: Arc<Lane>) -> Cache {
        // On the Mac host the shim maps /data into $VIOLET_HOST_DATA.
        let dir = PathBuf::from("/data/trainer/voice");
        let _ = fs::create_dir_all(&dir);
        Cache::at(dir, lane)
    }
    fn at(dir: PathBuf, lane: Arc<Lane>) -> Cache {
        Cache { dir, held: Arc::default(), lane }
    }
    #[cfg(test)]
    pub fn has(&self, text: &str) -> bool {
        self.dir.join(key(text)).is_file()
    }
    fn held(&self, text: &str) -> Option<(u32, Vec<u8>)> {
        self.held.lock().ok()?.get(&key(text)).cloned()
    }
    /// Render every line not yet cached (in batches of at most 12), on a
    /// thread; progress comes on the receiver. Lines already cached cost
    /// nothing. It stops (with no more progress) when the `Fetch` is dropped
    /// or a newer fetch starts, and waits while a question is out (`Lane::ask`).
    pub fn fetch(&self, lines: Vec<String>) -> Fetch {
        let (tx, rx) = mpsc::channel();
        let cancel = Cancel::new();
        self.lane.supersede(&cancel);
        let mut seen = HashSet::new();
        let lines: Vec<String> = lines.into_iter().filter(|l| speakable(l) && seen.insert(l.clone())).collect();
        let want = lines.len();
        let mut missing = Vec::new();
        for line in lines {
            let path = self.dir.join(key(&line));
            if path.is_file() {
                touch(&path);
            } else if self.held(&line).is_none() {
                missing.push(line);
            }
        }
        let dir = self.dir.clone();
        let held = self.held.clone();
        let lane = self.lane.clone();
        let stop = cancel.clone();
        let progress = tx.clone();
        let spawned = std::thread::Builder::new().name("trainer-voice".into()).spawn(move || {
            let mut have = want - missing.len();
            let _ = tx.send(Progress::Ready { have, want });
            if missing.is_empty() {
                let _ = tx.send(Progress::Done);
                return;
            }
            let _ = fs::create_dir_all(&dir);
            // One fetch sends at a time: the one before goes once its batch is cancelled.
            let _turn = lane.turn.lock().unwrap_or_else(|e| e.into_inner());
            for batch in missing.chunks(BATCH) {
                if !lane.wait_for_asks(&stop) {
                    return;
                }
                lane.speaking.fetch_add(1, Ordering::SeqCst);
                let sent = violet::agent::Speak::new(batch.to_vec()).send_cancellable(
                    |clip| {
                        if stop.is_cancelled() {
                            return;
                        }
                        let Some(text) = batch.get(clip.index) else { return };
                        if clip.mulaw.is_empty() || !(8_000..=48_000).contains(&clip.rate) {
                            return;
                        }
                        keep_on_disk(&dir, text, clip.rate, &clip.mulaw);
                        if let Ok(mut held) = held.lock() {
                            held.insert(key(text), (clip.rate, clip.mulaw));
                        }
                        have += 1;
                        let _ = tx.send(Progress::Ready { have, want });
                    },
                    |_status| {},
                    &stop,
                );
                lane.speaking.fetch_sub(1, Ordering::SeqCst);
                if stop.is_cancelled() {
                    return;
                }
                if let Err(e) = sent {
                    let words = if e.message.is_empty() { e.code } else { e.message };
                    let _ = tx.send(Progress::Unavailable(words));
                    return;
                }
            }
            let _ = tx.send(Progress::Done);
        });
        if let Err(e) = spawned {
            let _ = progress.send(Progress::Unavailable(format!("Cannot render the coach's voice: {e}")));
        }
        Fetch { rx, cancel }
    }
    /// The clip for a line, 48 kHz mono s16, peak-normalised; None if not cached.
    pub fn clip(&self, text: &str) -> Option<Vec<i16>> {
        let (rate, bytes) = match self.held(text) {
            Some(held) => held,
            None => {
                let bytes = fs::read(self.dir.join(key(text))).ok()?;
                if bytes.len() <= 8 || &bytes[..4] != MAGIC {
                    return None;
                }
                (u32::from_le_bytes(bytes[4..8].try_into().ok()?), bytes[8..].to_vec())
            }
        };
        let pcm: Vec<i16> = bytes.iter().map(|&b| mulaw(b)).collect();
        let pcm = match rate {
            48_000 => pcm,
            24_000 => upsample(&pcm),
            8_000..=47_999 => resample(&pcm, rate),
            _ => return None,
        };
        finish(pcm)
    }
    /// Remove clips not used for 30 days, keeping the total under `max_bytes`.
    /// Clips of `keep` (the lines the coming workout needs) always stay.
    pub fn tidy(&self, keep: &[String], max_bytes: u64) {
        let Ok(entries) = fs::read_dir(&self.dir) else { return };
        let keep: HashSet<String> = keep.iter().map(|t| key(t)).collect();
        let now = SystemTime::now();
        let age = |t: SystemTime| now.duration_since(t).unwrap_or(Duration::ZERO);
        let mut total = 0u64;
        let mut spare = Vec::new();
        for entry in entries.flatten() {
            let (Ok(meta), Some(name)) = (entry.metadata(), entry.file_name().to_str().map(str::to_owned)) else { continue };
            if !meta.is_file() {
                continue;
            }
            let used = meta.modified().unwrap_or(now);
            if name.strip_suffix(".tmp").is_some_and(is_key) {
                if age(used) > STALE_TEMP {
                    let _ = fs::remove_file(entry.path());
                }
                continue;
            }
            if !is_key(&name) {
                continue;
            }
            if keep.contains(&name) {
                total += meta.len();
            } else if age(used) > UNUSED {
                let _ = fs::remove_file(entry.path());
            } else {
                total += meta.len();
                spare.push((used, meta.len(), entry.path()));
            }
        }
        spare.sort_by_key(|&(used, _, _)| used);
        let mut left = Vec::new();
        for (used, len, path) in spare {
            if total > max_bytes && fs::remove_file(&path).is_ok() {
                total -= len;
            } else {
                left.push((used, path));
            }
        }
        self.give_back_room(left);
    }

    /// While /data has less than `RESERVE` free, delete clips, oldest first:
    /// those no coming line needs (`spare`), then kept ones this session holds
    /// in memory. Saving the workout matters more than a faster next start.
    fn give_back_room(&self, spare: Vec<(SystemTime, PathBuf)>) {
        let short = || room(&self.dir).is_some_and(|free| free < RESERVE);
        if !short() {
            return;
        }
        let held: Vec<String> = self.held.lock().map(|h| h.keys().cloned().collect()).unwrap_or_default();
        let mut kept: Vec<(SystemTime, PathBuf)> = held
            .iter()
            .map(|k| self.dir.join(k))
            .filter_map(|p| Some((fs::metadata(&p).ok()?.modified().ok()?, p)))
            .collect();
        kept.sort_by_key(|(used, _)| *used);
        for (_, path) in spare.into_iter().chain(kept) {
            if !short() {
                break;
            }
            let _ = fs::remove_file(path);
        }
    }
}

/// Any other rate → 48 kHz, linearly (`Speak` sends 24 kHz; this is a fallback).
fn resample(pcm: &[i16], rate: u32) -> Vec<i16> {
    let n = pcm.len() as u64 * 48_000 / rate as u64;
    (0..n)
        .map(|i| {
            let at = i as f64 * rate as f64 / 48_000.0;
            let (k, f) = (at as usize, at.fract());
            let a = pcm[k] as f64;
            let b = *pcm.get(k + 1).unwrap_or(&pcm[k]) as f64;
            (a + (b - a) * f) as i16
        })
        .collect()
}

/// Bring a clip's peak to about -3 dBFS and trim the silence at its ends,
/// keeping 30 ms. None for a clip with nothing in it.
fn finish(pcm: Vec<i16>) -> Option<Vec<i16>> {
    let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
    if peak < 33 {
        return None;
    }
    let gain = (PEAK / peak as f32).min(MAX_GAIN);
    let loud = |s: &i16| (*s as f32 * gain).abs() >= QUIET as f32;
    let first = pcm.iter().position(loud)?;
    let last = pcm.iter().rposition(loud)?;
    let (from, to) = (first.saturating_sub(PAD), (last + 1 + PAD).min(pcm.len()));
    Some(pcm[from..to].iter().map(|&s| (s as f32 * gain).round().clamp(-32768.0, 32767.0) as i16).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> Cache {
        let dir = std::env::temp_dir().join(format!("trainer-voice-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Cache::at(dir, Arc::default())
    }

    /// The µ-law byte nearest to `v`.
    fn enc(v: i16) -> u8 {
        (0..=255u8).min_by_key(|&b| (mulaw(b) as i32 - v as i32).abs()).unwrap()
    }

    #[test]
    fn names_are_stable_hashes() {
        assert_eq!(key(""), "cbf29ce484222325");
        assert_eq!(key("a"), "af63dc4c8601ec8c");
        assert_eq!(key("Last set. Make it count."), key("Last set. Make it count."));
        assert_ne!(key("Rest."), key("Rest!"));
        assert!(is_key(&key("Go")));
        assert!(!is_key("profile.json") && !is_key("CBF29CE484222325"));
    }

    #[test]
    fn a_clip_comes_back_normalised_and_trimmed() {
        let cache = temp("roundtrip");
        let text = "Ten more seconds.";
        assert!(!cache.has(text) && cache.clip(text).is_none());
        // 100 ms of silence, 200 ms of a quiet 500 Hz tone, 100 ms of silence.
        let mut bytes = vec![0xffu8; 2400];
        bytes.extend((0..4800).map(|i| enc((4000.0 * (std::f64::consts::TAU * 500.0 * i as f64 / 24_000.0).sin()) as i16)));
        bytes.extend([0xffu8; 2400]);
        store(&cache.dir, text, 24_000, &bytes).unwrap();
        assert!(cache.has(text));
        let pcm = cache.clip(text).unwrap();
        let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!((23_000..=23_300).contains(&peak), "{peak}");
        // The tone at 48 kHz plus 30 ms each side, give or take the filter's tail.
        assert!((9600 + 2 * PAD - 40..=9600 + 2 * PAD + 40).contains(&pcm.len()), "{}", pcm.len());
        assert!(pcm[..20].iter().all(|s| s.abs() < QUIET));
        assert!(fs::read_dir(&cache.dir).unwrap().count() == 1, "no temporary file left");
        let _ = fs::remove_dir_all(&cache.dir);
    }

    #[test]
    fn bad_files_read_as_missing() {
        let cache = temp("bad");
        fs::write(cache.dir.join(key("a")), b"RIFF\0\0\0\0abc").unwrap();
        fs::write(cache.dir.join(key("b")), b"VCL1").unwrap();
        store(&cache.dir, "silent", 24_000, &[0xff; 4800]).unwrap();
        store(&cache.dir, "odd rate", 96_000, &[0x80; 100]).unwrap();
        for t in ["a", "b", "silent", "odd rate"] {
            assert!(cache.clip(t).is_none(), "{t}");
        }
        // 16 kHz is resampled to 48 kHz.
        store(&cache.dir, "16k", 16_000, &[0x80; 1600]).unwrap();
        assert_eq!(cache.clip("16k").unwrap().len(), 4800);
        let _ = fs::remove_dir_all(&cache.dir);
    }

    fn file(cache: &Cache, text: &str, bytes: usize, days_ago: u64) {
        store(&cache.dir, text, 24_000, &vec![0x80; bytes - 8]).unwrap();
        let f = fs::OpenOptions::new().write(true).open(cache.dir.join(key(text))).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(days_ago * 86_400)).unwrap();
    }

    #[test]
    fn tidy_drops_old_and_oldest_but_never_kept() {
        let cache = temp("tidy");
        file(&cache, "kept and ancient", 1000, 90);
        file(&cache, "ancient", 1000, 31);
        file(&cache, "oldest", 1000, 20);
        file(&cache, "older", 1000, 10);
        file(&cache, "new", 1000, 1);
        fs::write(cache.dir.join("notes.txt"), b"not a clip").unwrap();
        fs::write(cache.dir.join(format!("{}.tmp", key("x"))), b"VCL1").unwrap();
        let keep = vec!["kept and ancient".to_string()];
        cache.tidy(&keep, 1_000_000);
        assert!(!cache.has("ancient"), "unused for 30 days");
        assert!(cache.has("kept and ancient") && cache.has("oldest") && cache.has("older") && cache.has("new"));
        assert!(cache.dir.join(format!("{}.tmp", key("x"))).exists(), "a fetch may be writing it");
        // Over the limit: oldest first, down to it.
        cache.tidy(&keep, 2500);
        assert!(cache.has("kept and ancient") && !cache.has("oldest") && !cache.has("older") && cache.has("new"));
        cache.tidy(&keep, 0);
        assert!(cache.has("kept and ancient") && !cache.has("new"));
        assert!(cache.dir.join("notes.txt").exists());
        let _ = fs::remove_dir_all(&cache.dir);
    }

    #[test]
    fn fetch_reports_unavailable_when_violet_cannot_speak() {
        let cache = temp("fetch");
        let lines = vec!["Go.".to_string(), "Go.".to_string(), " ".to_string(), "x".repeat(241), "Rest.".to_string()];
        let f = cache.fetch(lines);
        assert_eq!(f.rx.recv().unwrap(), Progress::Ready { have: 0, want: 2 });
        assert!(matches!(f.rx.recv().unwrap(), Progress::Unavailable(words) if !words.is_empty()));
        assert!(f.rx.recv().is_err(), "it stops there");
        // Lines already cached need no Violet at all.
        store(&cache.dir, "Go.", 24_000, &[0x80; 10]).unwrap();
        let f = cache.fetch(vec!["Go.".to_string()]);
        assert_eq!(f.rx.iter().collect::<Vec<_>>(), [Progress::Ready { have: 1, want: 1 }, Progress::Done]);
        let _ = fs::remove_dir_all(&cache.dir);
    }

    #[test]
    fn the_voice_waits_while_a_question_is_out_and_a_newer_fetch_stops_the_older() {
        let cache = temp("lane");
        let asking = cache.lane.ask();
        let old = cache.fetch(vec!["Go.".to_string()]);
        assert_eq!(old.rx.recv().unwrap(), Progress::Ready { have: 0, want: 1 });
        assert!(old.rx.recv_timeout(Duration::from_millis(150)).is_err(), "no batch while planning");
        let new = cache.fetch(vec!["Rest.".to_string()]);
        assert!(old.rx.recv_timeout(Duration::from_secs(2)) == Err(mpsc::RecvTimeoutError::Disconnected), "the older one stops, saying nothing");
        assert_eq!(new.rx.recv().unwrap(), Progress::Ready { have: 0, want: 1 });
        assert!(new.rx.recv_timeout(Duration::from_millis(150)).is_err(), "still waiting for the question");
        drop(asking);
        assert!(matches!(new.rx.recv_timeout(Duration::from_secs(2)).unwrap(), Progress::Unavailable(_)), "then it tries");
        cache.lane.wait_quiet(Duration::from_secs(1));
        assert_eq!(cache.lane.speaking.load(Ordering::SeqCst), 0);
        let _ = fs::remove_dir_all(&cache.dir);
    }

    #[test]
    fn busy_is_asked_once_more_and_only_once() {
        let busy = || violet::agent::Error { code: "busy".into(), message: String::new() };
        let other = || violet::agent::Error { code: "offline".into(), message: String::new() };
        let wait = Duration::from_millis(1);
        let mut n = 0;
        let r = ask_retrying(|| { n += 1; if n == 1 { Err(busy()) } else { Ok(7) } }, wait, &Cancel::new());
        assert_eq!((r.unwrap(), n), (7, 2));
        let mut n = 0;
        let r: Result<(), _> = ask_retrying(|| { n += 1; Err(busy()) }, wait, &Cancel::new());
        assert_eq!((r.unwrap_err().code.as_str(), n), ("busy", 2));
        let mut n = 0;
        let r: Result<(), _> = ask_retrying(|| { n += 1; Err(other()) }, wait, &Cancel::new());
        assert_eq!((r.unwrap_err().code.as_str(), n), ("offline", 1));
        let cancelled = Cancel::new();
        cancelled.cancel();
        let mut n = 0;
        let r: Result<(), _> = ask_retrying(|| { n += 1; Err(busy()) }, wait, &cancelled);
        assert_eq!((r.unwrap_err().code.as_str(), n), ("busy", 1));
    }

    #[test]
    fn a_clip_that_did_not_fit_on_disk_still_plays_this_session() {
        // A file where the folder should be: every write fails, as at the quota.
        let base = std::env::temp_dir().join(format!("trainer-voice-full-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let dir = base.join("voice");
        fs::write(&dir, b"not a folder").unwrap();
        let cache = Cache::at(dir.clone(), Arc::default());
        let tone: Vec<u8> = (0..2400).map(|i| enc(((i as f32 * 0.2).sin() * 12_000.0) as i16)).collect();
        keep_on_disk(&dir, "Go.", 24_000, &tone);
        assert!(!cache.has("Go."));
        cache.held.lock().unwrap().insert(key("Go."), (24_000, tone));
        let clip = cache.clip("Go.").expect("played from memory");
        assert!(clip.len() > 4000);
        let _ = fs::remove_dir_all(&base);
    }

}
