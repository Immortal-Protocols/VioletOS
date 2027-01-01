//! Only microphone-originated replies are read aloud. A private output descriptor
//! keeps these turns out of the paired speaker's queue and playback receipts.
use super::{conversation::Ticket, Result};
use ptts::{checkpoint::read_config, preprocess::Lang, synth::{SpeechOptions, Synth}};
use std::{
    io::Write,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc, Arc, OnceLock,
    },
    time::Instant,
};
const FAILED: &str = "Couldn’t play the reply. It’s in the chat.";
const ROOT: &str = "/apps/agent-zoey";
// Keep the original byte boundary for matching later deltas and slicing the
// confirmed suffix. Only strip presentation markers at the voice model boundary.
fn spoken(text: &str) -> String {
    let plain = text.replace("**", "").replace("__", "").replace('`', "").trim().to_owned();
    if !plain.contains("://") && !plain.to_ascii_lowercase().contains("www.") {
        return plain;
    }
    // Keep a Markdown label, omit the destination. Leave pronunciation to Phonon.
    static LINKS: OnceLock<regex::Regex> = OnceLock::new();
    static SPACE: OnceLock<regex::Regex> = OnceLock::new();
    let links = LINKS.get_or_init(|| regex::Regex::new(
        r"(?i)\[([^\]]*)\]\(https?://(?:[^()\s]|\([^()]*\))*\)|<?\b(?:https?://|www\.)[^\s)>\]]*[^\s)>\].,!?;:]>?"
    ).unwrap());
    let space = SPACE.get_or_init(|| regex::Regex::new(r"\s+([.,!?;:])|\s{2,}").unwrap());
    let clean = links.replace_all(&plain, "$1");
    space.replace_all(clean.trim(), |m: &regex::Captures<'_>| {
        m.get(1).map_or_else(|| " ".to_owned(), |v| v.as_str().to_owned())
    }).into_owned()
}

fn sentence(text: &str) -> Option<&str> {
    for (end, mark) in text.match_indices(['.', '?', '!']) {
        if end > 180 {
            return None;
        }
        let body = &text[..end];
        let tail = &text[end + 1..];
        // A dot in a host or a question mark in a query is not a sentence.
        let token = body.split_whitespace().next_back().unwrap_or("");
        if token.contains("://") || token.eq_ignore_ascii_case("www")
            || token.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("www."))
        {
            if tail.is_empty() { return None; }
            if !tail.starts_with(char::is_whitespace) { continue; }
        }
        if mark == "." && body.ends_with(|c: char| c.is_ascii_digit()) {
            // A delta ending in "59." might be the start of "59.5".
            if tail.is_empty() {
                return None;
            }
            if tail.starts_with(|c: char| c.is_ascii_digit()) {
                continue;
            }
        }
        if end < 8 {
            return None;
        }
        let word = body.split_whitespace().last()?.trim_matches(['*', '_']);
        if mark == "." && word.len() < 4 && word.starts_with(char::is_uppercase) && word.chars().all(char::is_alphabetic) {
            return None;
        }
        // Keep the same prefix even when closing markup arrives in a later delta.
        let rest = tail.trim_start_matches(['*', '_', '`']);
        return (rest.is_empty() || rest.starts_with(char::is_whitespace))
            .then_some(&text[..end + 1]);
    }
    None
}

// Opening the first output and withdrawing permission race on different threads.
// Exactly one wins. Once any words may have played, never replay a revised answer.
const READY: u8 = 0;
const EARLY: u8 = 1;
const CONFIRMED: u8 = 2;
const WITHDRAWN: u8 = 3;
struct Pending {
    candidate: String,
    confirm: mpsc::Sender<String>,
    gate: Arc<AtomicU8>,
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<()>>,
}

impl Pending {
    fn withdraw(self) -> bool {
        let audible = self.gate.swap(WITHDRAWN, Ordering::AcqRel) == EARLY;
        self.cancel.store(true, Ordering::Release);
        audible
    }
}

// One clock per spoken turn. The decoder can be seconds ahead of the
// speaker. Only successful output writes advance the shared caption timeline.
#[derive(Default)]
struct Captions {
    words: crate::said::Said,
    timeline: crate::voice::Timeline,
    first: usize,
    written: usize,
    until: Option<Instant>,
    shown: usize,
}
type Track = Arc<std::sync::Mutex<Captions>>;

impl Captions {
    fn generated(&mut self, segment: u32, samples: usize) {
        self.words.sound(segment, samples);
        if segment == 1 { self.first += samples; }
    }

    fn output(&mut self, mut samples: usize, now: Instant) {
        let mut at = self.until.unwrap_or(now).max(now);
        while samples > 0 {
            let (id, offset, n) = if self.written < self.first {
                (1, self.written, samples.min(self.first - self.written))
            } else {
                (2, self.written - self.first, samples)
            };
            let end = at + std::time::Duration::from_secs_f64(n as f64 / 24_000.);
            self.timeline.push(id, offset, n, at, end);
            self.written += n;
            samples -= n;
            at = end;
        }
        self.until = Some(at);
    }

    fn caption(&mut self, now: Instant) -> (String, usize) {
        self.words.step(&self.timeline, now);
        let (text, count) = self.words.told();
        self.shown = self.shown.max(count);
        (text, self.shown)
    }
}

struct CaptionOutput<W>(W, Track);
impl<W: Write> Write for CaptionOutput<W> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.write_all(data)?;
        // upsample emits two 16-bit output samples per 24 kHz input sample.
        self.1.lock().unwrap().output(data.len() / 4, Instant::now());
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> { self.0.flush() }
}

fn voice_options(value: &str) -> SpeechOptions {
    let voices = violet::faceplate::look::PHONE_VOICES;
    let name = value.trim();
    SpeechOptions::default().voice(if voices.contains(&name) { name } else { voices[0] })
}

fn phone_voice() -> SpeechOptions {
    voice_options(&violet::sys("get fp.agentVoice"))
}

fn speculate<W: Write>(
    synth: &Synth,
    candidate: String,
    track: Track,
    confirmation: mpsc::Receiver<String>,
    gate: &AtomicU8,
    stopped: &AtomicBool,
    open: impl FnOnce() -> Option<W>,
) -> Result<()> {
    if stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    super::timing::mark("spec_start", candidate.len());
    super::timing::mark("synth_start", candidate.len());
    // Keep the streamed opening and its confirmed suffix in the same voice.
    let voice = phone_voice();
    let mut stream = synth.stream_with(&spoken(&candidate), &voice).map_err(|_| FAILED)?;
    if stream.sample_rate() != 24_000 {
        return Err(FAILED);
    }
    let progress = track.clone();
    progress.lock().unwrap().words.piece(1, 1, &spoken(&candidate), &[]);
    let mut waiting = true;
    let blocks = std::iter::from_fn(move || {
        let segment = if waiting { 1 } else { 2 };
        if let Some(block) = stream.next() {
            return Some(block.map_err(|_| FAILED).inspect(|v| {
                progress.lock().unwrap().generated(segment, v.len());
            }));
        }
        progress.lock().unwrap().words.end(segment);
        if !std::mem::take(&mut waiting) {
            return None;
        }
        // Only the producer waits for the suffix. On output failure the consumer
        // signals stopped before joining us, even if the network is silent.
        let tail = loop {
            if stopped.load(Ordering::Acquire) {
                return None;
            }
            match confirmation.recv_timeout(std::time::Duration::from_millis(20)) {
                Ok(t) => break t,
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
            }
        };
        if !tail.contains(char::is_alphanumeric) || stopped.load(Ordering::Acquire) {
            return None;
        }
        progress.lock().unwrap().words.piece(1, 2, &tail, &[]);
        match synth.stream_with(&tail, &voice) {
            Ok(next) if next.sample_rate() == 24_000 => stream = next,
            _ => return Some(Err(FAILED)),
        }
        Some(stream.next().and_then(|p| p.ok()).ok_or(FAILED).inspect(|v| {
            progress.lock().unwrap().generated(2, v.len());
        }))
    });
    pump(blocks, stopped, || {
        match gate.compare_exchange(READY, EARLY, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => super::timing::mark("early_playback", candidate.len()),
            Err(CONFIRMED) => (),
            _ => return None,
        }
        open().map(|out| CaptionOutput(out, track))
    })
}
#[derive(Default)]
pub(super) struct Playback {
    captions: Track,
    pub(super) waiting: Option<Ticket>,
    cache: Arc<OnceLock<Result<Synth>>>,
    pending: Option<Pending>,
    final_only: bool,
    suppress: bool,
    active: Option<(Arc<AtomicBool>, mpsc::Receiver<Result<()>>)>,
}
impl Playback {
    pub(super) fn caption(&self) -> (String, usize) {
        if !self.active() { return (String::new(), 0); }
        self.captions.lock().unwrap().caption(Instant::now())
    }

    // Overlap the cold load with recording. The worker and the UI share only
    // the cache handle, so focus loss never waits for a disk read or inference.
    pub(super) fn warm(&mut self) {
        match self.cache.get() {
            Some(Ok(_)) => return,
            Some(Err(_)) => self.cache = Arc::default(),
            None => {}
        }
        let cache = self.cache.clone();
        let _ = std::thread::Builder::new()
            .name("zoey-load".into())
            .spawn(move || {
                cached(&cache).ok();
            });
    }
    #[cfg(feature="phone-live")]
    pub(super) fn warm_on_home(&self, started:Instant) {
        let cache=self.cache.clone();
        super::warm_worker("zoey",7,started,move||cached(&cache).map(|_|()));
    }
    pub(super) fn close(&mut self) {
        self.stop();
        // Route switches stop playback but keep the same local voice ready.
        #[cfg(not(feature="phone-live"))]
        { self.cache = Arc::default(); }
    }
    pub(super) fn active(&self) -> bool {
        self.active.is_some() || self.pending.as_ref().is_some_and(|p| matches!(p.gate.load(Ordering::Acquire), EARLY | CONFIRMED))
    }
    pub(super) fn stop(&mut self) {
        self.waiting = None;
        self.final_only = false;
        self.suppress = false;
        if let Some(p) = self.pending.take() {
            p.withdraw();
        }
        if let Some((cancel, _)) = self.active.take() {
            cancel.store(true, Ordering::Release);
        }
    }
    pub(super) fn take(&mut self, ticket: Ticket) -> bool {
        if self.waiting != Some(ticket) {
            return false;
        }
        self.waiting = None;
        true
    }
    pub(super) fn invalidate(&mut self, ticket: Ticket) {
        if self.waiting != Some(ticket) {
            return;
        }
        self.final_only = true;
        if let Some(p) = self.pending.take() {
            self.suppress = p.withdraw();
            super::timing::mark("spec_withdraw", self.suppress as usize);
        }
    }
    pub(super) fn prepare(&mut self, ticket: Ticket, partial: &str) {
        if self.waiting != Some(ticket) || self.final_only {
            return;
        }
        if let Some(p) = &self.pending {
            // A delta may stop immediately after punctuation or a single space.
            if sentence(partial) != Some(&p.candidate) && partial.trim_end() != p.candidate {
                self.invalidate(ticket);
            }
            return;
        }
        if partial.len() > 512 {
            return;
        }
        let Some(line) = sentence(partial) else {
            return;
        };
        if !spoken(line).contains(char::is_alphanumeric) { return; }
        let candidate = line.to_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        self.captions = Track::default();
        let track = self.captions.clone();
        let cache = self.cache.clone();
        let gate = Arc::new(AtomicU8::new(READY));
        let permit = gate.clone();
        let line = candidate.clone();
        let (confirm, confirmation) = mpsc::channel();
        let (tx, result) = mpsc::channel();
        if std::thread::Builder::new()
            .name("zoey-draft".into())
            .spawn(move || {
                let _ = tx.send(cached(&cache).and_then(|synth| {
                    speculate(
                        synth,
                        line,
                        track,
                        confirmation,
                        &permit,
                        &stopped,
                        crate::voice::open_audio,
                    )
                }));
            })
            .is_ok()
        {
            self.pending = Some(Pending {
                candidate,
                gate,
                confirm,
                cancel,
                result,
            });
        }
    }
    pub(super) fn play(&mut self, text: String, is_text: bool) -> Result<()> {
        if self.suppress {
            self.stop();
            return Ok(());
        }
        if let Some(p) = self.pending.take() {
            if is_text && sentence(&text) == Some(&p.candidate) {
                super::timing::mark("spec_confirm", p.candidate.len());
                p.gate.store(CONFIRMED, Ordering::Release);
                let tail = spoken(&text[p.candidate.len()..]).trim_start().to_owned();
                let _ = p.confirm.send(tail);
                self.active = Some((p.cancel, p.result));
                return Ok(());
            }
            if p.withdraw() {
                self.stop();
                return Ok(());
            }
        }
        self.stop();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let cache = self.cache.clone();
        self.captions = Track::default();
        let track = self.captions.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("phonon".into())
            .spawn(move || {
                let _ = tx.send(
                    cached(&cache)
                        .and_then(|synth| speak(synth, &text, track, &stopped, crate::voice::open_audio)),
                );
            })
            .map_err(|_| FAILED)?;
        self.active = Some((cancel, rx));
        Ok(())
    }
    pub(super) fn poll(&mut self) -> Option<Result<()>> {
        let (_, rx) = self.active.as_ref()?;
        let result = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err(FAILED),
        };
        self.active = None;
        Some(result)
    }
}
impl Drop for Playback {
    fn drop(&mut self) {
        self.stop();
    }
}
#[cfg(all(target_arch = "aarch64", target_os = "linux"))]
pub(super) fn start_workers() {
    fn pin(core: usize) {
        let mask = 1u64 << core;
        let rc =
            unsafe { libc::syscall(libc::SYS_sched_setaffinity, 0u64, 8u64, &mask as *const u64) };
        #[cfg(feature="phone-timing")]
        println!("agent: phonon bind core={core} rc={rc}");
    }
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        let _ = ptts::synth::VOICE_WORKER.set(pin);
        let counter = std::sync::atomic::AtomicUsize::new(0);
        let size = xn::threadpool::start_pool_with(
            xn::threadpool::PoolConfig {
                workers: 4,
                spin_budget: Some(5000),
            },
            |job| {
                let core = 4 + counter.fetch_add(1, Ordering::Relaxed);
                std::thread::spawn(move || {
                    pin(core);
                    job();
                });
            },
        );
        #[cfg(feature="phone-timing")]
        println!("agent: phonon pool participants {size}");
    });
}

fn load(root: &Path) -> Result<Synth> {
    load_with_decoder(root, false)
}
fn load_with_decoder(root: &Path, inline: bool) -> Result<Synth> {
    #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
    start_workers();
    let cfg = read_config(root.join("config.json")).map_err(|_| FAILED)?;
    let voices = violet::faceplate::look::PHONE_VOICES;
    let mut builder = Synth::builder(cfg, root.join("model.safetensors"), Lang::En)
        .tokenizer_file(root.join("tokenizer.json"));
    // The sealed factory pack already contains Zoey and the shared models.
    #[cfg(not(test))]
    let extras = Path::new("/etc/voice-extras");
    #[cfg(test)]
    let extras = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../image/voice-extras");
    for &name in voices {
        let dir: &Path = if name == "zoey" { root } else { &extras };
        builder = builder.add_voice(name, dir.join(format!("{name}.safetensors")));
    }
    builder.voice(voices[0])
        .quant(ptts::synth::Quant::Q80)
        .quantize_mimi(true)
        .inline_decode(inline)
        .build()
        .map_err(|_| FAILED)
}
fn prime(synth: &Synth) -> Result<()> {
    // Prime the voice prompt before the reply arrives. Synth caches the
    // conditioning, but each later stream still gets its full text budget.
    // Do not retain the scratch session.
    drop(
        synth
            .session_default(&phone_voice())
            .map_err(|_| FAILED)?,
    );
    Ok(())
}
fn cached(cache: &OnceLock<Result<Synth>>) -> Result<&Synth> {
    cache
        .get_or_init(|| {
            let start = Instant::now();
            super::support::ensure("agent-zoey").map_err(|_| "Couldn’t prepare voice. Check Wi-Fi and retry.")?;
            let synth = load(Path::new(ROOT))?;
            prime(&synth)?;
            #[cfg(feature="phone-timing")]
            println!("agent: phonon loaded in {} ms", start.elapsed().as_millis());
            Ok(synth)
        })
        .as_ref()
        .map_err(|e| *e)
}

// One decoder batch can span four 80 ms frames. Start two batches ahead,
// then let generation build up to another two seconds of reserve. Keep the
// same five-minute limit even though PCM is no longer held for the whole turn.
const FRAME: usize = 480;
const RESERVE: usize = 32;
const MAX_SAMPLES: usize = 24_000 * 300;

fn produce(
    blocks: impl Iterator<Item = Result<Vec<f32>>>,
    stopped: &AtomicBool,
    tx: &mpsc::SyncSender<Result<Vec<i16>>>,
) -> Result<()> {
    let start = Instant::now();
    let mut frame = Vec::with_capacity(FRAME);
    let mut count = 0;
    let mut loud = false;
    for block in blocks {
        if stopped.load(Ordering::Acquire) {
            return Ok(());
        }
        let samples = block?;
        if samples.len() > MAX_SAMPLES - count {
            return Err(FAILED);
        }
        if count == 0 && !samples.is_empty() {
            super::timing::mark("first_pcm", samples.len());
        }
        for v in samples {
            frame.push((v * 32767.) as i16);
            count += 1;
            if !loud && frame.len() % 240 == 0 {
                let window = &frame[frame.len() - 240..];
                if window.iter().map(|s| i64::from(*s).pow(2)).sum::<i64>() * 10000
                    >= 240 * 32768i64.pow(2)
                {
                    super::timing::mark("lead_ms", count / 24 - 10);
                    loud = true;
                }
            }
            if frame.len() == FRAME {
                if tx.send(Ok(frame)).is_err() {
                    return Ok(());
                }
                frame = Vec::with_capacity(FRAME);
            }
        }
    }
    if count == 0 {
        return Err(FAILED);
    }
    if !frame.is_empty() && tx.send(Ok(frame)).is_err() {
        return Ok(());
    }
    if !loud {
        super::timing::mark("lead_ms", usize::MAX);
    }
    super::timing::mark("synth_end", count);
    #[cfg(feature="phone-timing")]
    println!(
        "agent: phonon generated {} ms in {} ms",
        count / 24,
        start.elapsed().as_millis()
    );
    Ok(())
}

fn pump<W: Write>(
    blocks: impl Iterator<Item = Result<Vec<f32>>> + Send,
    stopped: &AtomicBool,
    open: impl FnOnce() -> Option<W>,
) -> Result<()> {
    let (tx, rx) = mpsc::sync_channel(100);
    std::thread::scope(|scope| {
        let producer = std::thread::Builder::new()
            .name("zoey-pcm".into())
            .spawn_scoped(scope, move || {
                if let Err(e) = produce(blocks, stopped, &tx) {
                    let _ = tx.send(Err(e));
                }
            })
            .map_err(|_| FAILED)?;
        // Drop rx before joining on any exit, including output errors. This
        // also wakes a blocked send and releases Phonon's own bounded queues.
        let result = consume(rx, stopped, open);
        if result.is_err() {
            stopped.store(true, Ordering::Release);
        }
        producer.join().map_err(|_| FAILED)?;
        result
    })
}

fn consume<W: Write>(
    rx: mpsc::Receiver<Result<Vec<i16>>>,
    stopped: &AtomicBool,
    open: impl FnOnce() -> Option<W>,
) -> Result<()> {
    let mut frames = rx.into_iter();
    let head: Vec<_> = frames.by_ref().take(RESERVE).collect::<Result<_>>()?;
    if head.is_empty() || stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    super::timing::mark("reserve_frames", head.len());
    let mut out = open().ok_or(FAILED)?;
    let playing = Instant::now();
    let mut last = 0;
    let mut previous = playing;
    let mut max_gap = 0;
    for (i, chunk) in head.into_iter().map(Ok).chain(frames).enumerate() {
        if stopped.load(Ordering::Acquire) {
            return Ok(());
        }
        let data = crate::voice::upsample(&chunk?, &mut last);
        if i == 0 {
            super::timing::mark("write_begin", data.len());
        } else {
            max_gap = max_gap.max(previous.elapsed().as_millis());
        }
        out.write_all(&data).map_err(|_| FAILED)?;
        previous = Instant::now();
        if i == 0 {
            super::timing::mark("write_done", data.len());
        }
    }
    super::timing::mark("max_feed_wait_ms", max_gap as usize);
    #[cfg(feature="phone-timing")]
    println!(
        "agent: phonon output written in {} ms",
        playing.elapsed().as_millis()
    );
    Ok(())
}

fn speak<W: Write>(
    synth: &Synth,
    text: &str,
    track: Track,
    stopped: &AtomicBool,
    open: impl FnOnce() -> Option<W>,
) -> Result<()> {
    if stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    super::timing::mark("synth_start", text.len());
    let clean = spoken(text);
    if !clean.contains(char::is_alphanumeric) { return Ok(()); }
    let stream = synth.stream_with(&clean, &phone_voice()).map_err(|_| FAILED)?;
    if stream.sample_rate() != 24_000 {
        return Err(FAILED);
    }
    track.lock().unwrap().words.piece(1, 1, &clean, &[]);
    let progress = track.clone();
    let mut stream = stream;
    let blocks = std::iter::from_fn(move || {
        let block = stream.next();
        let mut state = progress.lock().unwrap();
        match &block {
            Some(Ok(v)) => state.generated(1, v.len()),
            None => state.words.end(1),
            _ => (),
        }
        block.map(|part| part.map_err(|_| FAILED))
    });
    pump(blocks, stopped, || open().map(|out| CaptionOutput(out, track)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_keep_labels_in_speech_and_captions() {
        assert_eq!(spoken("Read [the forecast](https://weather.example/a?q=1) today."), "Read the forecast today.");
        assert_eq!(spoken("Shared https://example.com. Next."), "Shared. Next.");
        assert_eq!(spoken("See <https://example.com> and http://example.org now."), "See and now.");
        assert_eq!(spoken("https://example.org/a"), "");
        assert_eq!(spoken("A **bold** hello."), "A bold hello.");
        assert_eq!(spoken("See [Venice](https://example.org/Venice_(CA))."), "See Venice.");
        assert_eq!(spoken("Try www.example.com now."), "Try now.");
        for first in ["Read [the forecast](https://weather.example/a?q=1) today.",
                      "More at https://example.org.", "Try www.example.com now."] {
            assert_eq!(sentence(&format!("{first} Another sentence.")), Some(first));
        }
        assert_eq!(sentence("More at https://weather."), None);
        let clean = spoken("“Hello” (again) at **59°F**. See [the forecast](https://weather.example).");
        let input = ptts::preprocess::normalize_text(&clean, Lang::En, ptts::preprocess::Rules::DEFAULT);
        assert!(input.contains("again") && input.contains("forecast"));
        assert!(!input.contains(['(', ')']) && !input.contains("https"));
    }
    #[test]
    fn phone_voice_uses_saved_choice_or_bryony() {
        for name in ["bryony", "zoey", "spencer", "easton"] {
            assert_eq!(voice_options(&format!("{name}\n")).voice.as_deref(), Some(name));
        }
        for invalid in ["", "unknown", "error"] {
            assert_eq!(voice_options(invalid).voice.as_deref(), Some("bryony"));
        }
    }

    #[test]
    #[ignore = "requires local phone voice pack"]
    fn render_all_phone_voices() {
        let dir = std::env::var("VIOLET_ZOEY").unwrap();
        let synth = load_with_decoder(Path::new(&dir), true).unwrap();
        let mut renders = Vec::new();
        for &name in violet::faceplate::look::PHONE_VOICES {
            let pcm = synth.say_with("Hello from Violet.", &voice_options(name)).unwrap();
            assert!(pcm.iter().all(|v| v.is_finite()) && pcm.iter().any(|v| v.abs() > 0.01));
            assert!(!renders.contains(&pcm));
            renders.push(pcm);
        }
    }

    #[test]
    fn captions_follow_written_audio_across_the_streamed_sentence_boundary() {
        let mut c = Captions::default();
        let now = Instant::now();
        c.words.piece(1, 1, "Hello there.", &[]);
        c.generated(1, 24000);
        c.words.end(1);
        c.words.piece(1, 2, "More words.", &[]);
        c.generated(2, 24000);
        c.words.end(2);
        assert_eq!(c.caption(now).1, 0);
        c.output(12000, now);
        assert_eq!(c.caption(now).1, 1);
        let later = now + std::time::Duration::from_secs(2);
        assert!(c.caption(later).1 <= 2);
        c.output(36000, later);
        assert_eq!(c.caption(later).1, 2);
        assert_eq!(c.caption(later + std::time::Duration::from_secs(2)),
                   ("Hello there. More words.".to_owned(), 4));
    }
    #[test]
    fn reserve_precedes_output_and_preserves_signal_across_blocks() {
        let stop = AtomicBool::new(false);
        let mut audio = Vec::new();
        let samples = [0., 1., -1.]
            .into_iter()
            .cycle()
            .take(RESERVE * FRAME + 17)
            .collect::<Vec<_>>();
        let expected = samples
            .iter()
            .map(|v| (v * 32767.) as i16)
            .collect::<Vec<_>>();
        pump(samples.chunks(791).map(|s| Ok(s.to_vec())), &stop, || {
            Some(&mut audio)
        })
        .unwrap();
        assert_eq!(audio, crate::voice::upsample(&expected, &mut 0));
        assert!(pump(std::iter::empty(), &stop, || Some(Vec::new())).is_err());
    }
    #[test]
    fn short_reply_drains_but_decoder_failure_before_reserve_stays_silent() {
        let stop = AtomicBool::new(false);
        let mut audio = Vec::new();
        let sample = || Ok(vec![0., 1., -1.]);
        pump([sample()].into_iter(), &stop, || Some(&mut audio)).unwrap();
        assert_eq!(audio, crate::voice::upsample(&[0, 32767, -32767], &mut 0));
        assert!(pump(
            [Ok(vec![0.; FRAME]), Err(FAILED)].into_iter(),
            &stop,
            || panic_open()
        )
        .is_err());
        fn panic_open() -> Option<Vec<u8>> {
            panic!("unexpected audio")
        }
    }
    #[test]
    fn starts_before_eof_and_cancels_a_full_queue() {
        let stop = AtomicBool::new(false);
        let (tx, rx) = mpsc::channel();
        let blocks = (0..500).map(move |i| {
            if i == RESERVE {
                rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
            }
            Ok(vec![0.; FRAME])
        });
        pump(blocks, &stop, || {
            tx.send(()).unwrap();
            stop.store(true, Ordering::Release);
            Some(Vec::new())
        })
        .unwrap();
        assert!(pump(
            std::iter::repeat_with(|| Ok(vec![0.; FRAME])).take(500),
            &AtomicBool::new(false),
            || None::<Vec<u8>>
        )
        .is_err());
    }
    #[test]
    fn candidate_requires_an_exact_boundary() {
        let line = "Hello from Violet.";
        assert_eq!(sentence(line), Some(line));
        assert_eq!(sentence("Hello from Violet. Second sentence."), Some(line));
        for s in [
            "Hello from Violet",
            "Hello from Violet.com",
            "Hello from Violet...",
            "Hello from Dr. Smith.",
            "Temperature is 59.",
        ] {
            assert_eq!(sentence(s), None);
        }
    }
    #[test]
    fn weather_can_start_before_the_rest_of_the_reply() {
        for line in [
            "It’s **59°F (15°C) and mostly cloudy** in Venice, California.",
            "It’s **56°F (13°C) and raining** in San Francisco.",
            "It’s **59.5°F** outside.",
            "Hello from `Violet`.",
        ] {
            for (end, _) in line.char_indices() {
                assert_eq!(sentence(&line[..end]), None);
            }
            assert_eq!(sentence(line), Some(line));
            assert_eq!(sentence(&format!("{line} More rain tomorrow.")), Some(line));
        }
        let prefix = "The temperature is **59.5 degrees.";
        for suffix in ["", "*", "**", "** More rain.", " More rain.**"] {
            assert_eq!(sentence(&format!("{prefix}{suffix}")), Some(prefix));
        }
        assert_eq!(sentence("Check 3.14. More."), Some("Check 3.14."));
        assert_eq!(spoken("It’s **59°F**."), "It’s 59°F.");
    }

    #[test]
    fn formatted_confirmation_keeps_original_byte_offsets() {
        let (mut p, rx, _) = pending(EARLY);
        p.pending.as_mut().unwrap().candidate = "It’s **59°F** outside.".into();
        p.play("It’s **59°F** outside. More rain.".into(), true).unwrap();
        assert_eq!(rx.recv().unwrap(), "More rain.");
    }

    fn pending(gate: u8) -> (Playback, mpsc::Receiver<String>, Arc<AtomicBool>) {
        let (confirm, rx) = mpsc::channel();
        let (_, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut p = Playback::default();
        p.pending = Some(Pending {
            candidate: "Hello from Violet.".into(),
            confirm,
            gate: Arc::new(AtomicU8::new(gate)),
            cancel: cancel.clone(),
            result,
        });
        (p, rx, cancel)
    }
    #[test]
    fn confirm_only_sends_remainder_or_withdraws_previously_started_audio() {
        let (mut p, rx, _) = pending(EARLY);
        p.play("Hello from Violet. That is all.".into(), true)
            .unwrap();
        assert_eq!(rx.recv().unwrap(), "That is all.");
        assert!(rx.recv().is_err());
        for (text, is_text) in [("Hello from Violet.", false), ("Revised answer.", true)] {
            let (mut p, rx, cancel) = pending(EARLY);
            p.play(text.into(), is_text).unwrap();
            assert!(cancel.load(Ordering::Acquire) && !p.active() && rx.recv().is_err());
        }
    }
    #[test]
    fn tool_or_changed_boundary_cancels_and_latches_until_next_turn() {
        let mut session =
            crate::standalone::conversation::Session::open("/nonexistent".into(), None);
        let ticket = session.begin("voice");
        for tool in [true, false] {
            let (mut p, rx, cancel) = pending(EARLY);
            p.waiting = Some(ticket);
            p.prepare(ticket, "Hello from Violet. ");
            assert!(!cancel.load(Ordering::Acquire));
            if tool {
                p.invalidate(ticket);
            } else {
                p.prepare(ticket, "Hello from Violet.com");
            }
            assert!(cancel.load(Ordering::Acquire) && rx.recv().is_err());
            p.prepare(ticket, "Hello from Violet. That is all.");
            assert!(p.pending.is_none());
            assert!(p.take(ticket));
            p.play("Hello from Violet. That is all.".into(), true)
                .unwrap();
            assert!(!p.active() && !p.final_only && !p.suppress);
        }
    }
    #[test]
    #[ignore = "requires local Zoey voice pack"]
    fn writes_before_confirmation_then_appends_only_the_suffix() {
        let dir = std::env::var("VIOLET_ZOEY").unwrap();
        let synth = load_with_decoder(Path::new(&dir), true).unwrap();
        let draft = "Hello from Violet.";
        let next = "That is all.";
        struct ConfirmOnWrite(Vec<u8>, Option<mpsc::Sender<String>>);
        impl Write for ConfirmOnWrite {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.extend_from_slice(bytes);
                if let Some(tx) = self.1.take() {
                    tx.send("That is all.".into()).unwrap();
                }
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (tx, rx) = mpsc::channel();
        let gate = AtomicU8::new(READY);
        let stop = AtomicBool::new(false);
        let mut audio = ConfirmOnWrite(Vec::new(), Some(tx));
        speculate(&synth, draft.into(), Track::default(), rx, &gate, &stop, || Some(&mut audio)).unwrap();
        assert_eq!(gate.load(Ordering::Acquire), EARLY);
        let expected = [draft, next]
            .iter()
            .flat_map(|s| synth.say(s).unwrap())
            .map(|v| (v * 32767.) as i16)
            .collect::<Vec<_>>();
        assert!(audio.0 == crate::voice::upsample(&expected, &mut 0));

        // Leave sender live while opening the output fails: joining the producer
        // must not depend on the eventual arrival of a network response.
        let (_live, rx) = mpsc::channel();
        assert!(speculate(
            &synth,
            draft.into(),
            Track::default(),
            rx,
            &AtomicU8::new(READY),
            &stop,
            || None::<Vec<u8>>
        )
        .is_err());
    }
    #[test]
    fn only_the_exact_voice_turn_can_play_once() {
        let mut state = Playback::default();
        let mut session =
            crate::standalone::conversation::Session::open("/nonexistent".into(), None);
        let typed = session.begin("typed");
        let voice = session.begin("spoken");
        state.prepare(typed, "Hello from Violet.");
        assert!(state.pending.is_none());
        assert!(!state.take(typed));
        state.waiting = Some(voice);
        assert!(!state.take(typed));
        assert!(state.take(voice));
        assert!(!state.take(voice));
        state.waiting = Some(voice);
        state.stop();
        assert!(!state.take(voice));
    }
    #[test]
    #[ignore = "requires local Zoey voice pack"]
    fn zoey() {
        let dir = std::env::var("VIOLET_ZOEY").unwrap();
        let root = Path::new(&dir);
        let line = "Hello from Violet.";
        // Hold batching fixed to isolate any change caused by priming.
        let expected = load_with_decoder(root, true).unwrap().say(line).unwrap();
        let render = |synth: Synth| {
            prime(&synth).unwrap();
            let stream = synth.stream(line).unwrap();
            assert_eq!(stream.sample_rate(), 24000);
            let mut pcm = Vec::new();
            let mut audio = Vec::new();
            pump(
                stream.map(|part| {
                    let samples = part.unwrap();
                    pcm.extend_from_slice(&samples);
                    Ok(samples)
                }),
                &AtomicBool::new(false),
                || Some(&mut audio),
            )
            .unwrap();
            let expected = pcm.iter().map(|v| (v * 32767.) as i16).collect::<Vec<_>>();
            assert_eq!(audio, crate::voice::upsample(&expected, &mut 0));
            pcm
        };
        let fixed = render(load_with_decoder(root, true).unwrap());
        assert_eq!(expected.len(), fixed.len());
        assert!(fixed
            .iter()
            .zip(&expected)
            .all(|(got, want)| (got - want).abs() < 0.0001));

        // The real parallel decoder drains 1–4 frames according to arrival
        // time. Compare the complete signal against the fixed reference.
        let pcm = render(load(root).unwrap());
        assert_eq!(expected.len(), pcm.len());
        let peak = pcm
            .iter()
            .zip(&expected)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        let signal = expected.iter().map(|a| a * a).sum::<f32>();
        let noise = pcm
            .iter()
            .zip(&expected)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f32>();
        let snr = 10.0 * (signal / noise).log10();
        eprintln!("peak {peak}, snr {snr}");
        assert!(snr > 40.0 && peak < 0.01);
        assert!(
            pcm.len() > 12000
                && pcm.iter().all(|v| v.is_finite())
                && pcm.iter().any(|v| v.abs() > 0.05)
        );
    }
}
