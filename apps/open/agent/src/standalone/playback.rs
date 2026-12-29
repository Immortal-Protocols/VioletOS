//! Only microphone-originated replies are read aloud. A private output descriptor
//! keeps these turns out of the paired speaker's queue and playback receipts.
use super::{conversation::Ticket, Result};
use ptts::{checkpoint::read_config, preprocess::Lang, synth::Synth};
use std::{
    io::Write,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, OnceLock,
    },
    time::Instant,
};
const FAILED: &str = "Couldn’t play the reply. It’s in the chat.";
const ROOT: &str = "/apps/agent-zoey";
// Deltas can be replaced by the final response or followed by a tool call.
// Only speculate on a short, plain sentence. The exact same boundary must
// survive confirmation; numerals, abbreviations and markup fall back.
fn sentence(text: &str) -> Option<&str> {
    let end = text.find(['.', '?', '!'])?;
    let body = &text[..end];
    if !(8..=180).contains(&end)
        || !body
            .chars()
            .all(|c| c.is_alphabetic() || " ,’'-".contains(c))
        || body.split_whitespace().last()?.len() < 4
    {
        return None;
    }
    let (line, tail) = text.split_at(end + 1);
    if tail.is_empty()
        || (tail.starts_with(' ') && tail.trim_start().starts_with(char::is_uppercase))
    {
        Some(line)
    } else {
        None
    }
}

struct Pending {
    confirm: mpsc::Sender<(String, bool)>,
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<()>>,
}

fn speculate<W: Write>(
    synth: &Synth,
    candidate: String,
    confirmation: mpsc::Receiver<(String, bool)>,
    stopped: &AtomicBool,
    open: impl FnOnce() -> Option<W>,
) -> Result<()> {
    if stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    super::timing::mark("spec_start", candidate.len());
    super::timing::mark("synth_start", candidate.len());
    // The existing bounded decoder queue absorbs early audio without opening
    // an output. Drop and join it here, off the UI thread, on any mismatch.
    let draft = synth
        .stream(&candidate)
        .ok()
        .filter(|s| s.sample_rate() == 24_000);
    let Ok((text, is_text)) = confirmation.recv() else {
        return Ok(());
    };
    if stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    if is_text && sentence(&text) == Some(candidate.as_str()) {
        if let Some(mut stream) = draft {
            super::timing::mark("spec_confirm", candidate.len());
            let mut rest = Some(text[candidate.len()..].trim_start()).filter(|s| !s.is_empty());
            let blocks = std::iter::from_fn(move || {
                if let Some(block) = stream.next() {
                    return Some(block.map_err(|_| FAILED));
                }
                let tail = rest.take()?;
                if stopped.load(Ordering::Acquire) {
                    return None;
                }
                match synth.stream(tail) {
                    Ok(next) if next.sample_rate() == 24_000 => stream = next,
                    _ => return Some(Err(FAILED)),
                }
                Some(stream.next().and_then(|p| p.ok()).ok_or(FAILED))
            });
            return pump(blocks, stopped, open);
        }
    } else {
        drop(draft);
    }
    speak(synth, &text, stopped, open)
}

#[derive(Default)]
pub(super) struct Playback {
    pub(super) waiting: Option<Ticket>,
    cache: Arc<OnceLock<Result<Synth>>>,
    pending: Option<Pending>,
    active: Option<(Arc<AtomicBool>, mpsc::Receiver<Result<()>>)>,
}
impl Playback {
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
    pub(super) fn close(&mut self) {
        self.stop();
        self.cache = Arc::default();
    }
    pub(super) fn active(&self) -> bool {
        self.active.is_some()
    }
    pub(super) fn stop(&mut self) {
        self.waiting = None;
        if let Some(p) = self.pending.take() {
            p.cancel.store(true, Ordering::Release);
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
    pub(super) fn prepare(&mut self, ticket: Ticket, partial: &str) {
        if self.waiting != Some(ticket) || self.pending.is_some() || partial.len() > 512 {
            return;
        }
        let Some(line) = sentence(partial) else {
            return;
        };
        let candidate = line.to_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let cache = self.cache.clone();
        let (confirm, confirmation) = mpsc::channel();
        let (tx, result) = mpsc::channel();
        if std::thread::Builder::new()
            .name("zoey-draft".into())
            .spawn(move || {
                let _ = tx.send(cached(&cache).and_then(|synth| {
                    speculate(
                        synth,
                        candidate,
                        confirmation,
                        &stopped,
                        crate::voice::open_audio,
                    )
                }));
            })
            .is_ok()
        {
            self.pending = Some(Pending {
                confirm,
                cancel,
                result,
            });
        }
    }
    pub(super) fn play(&mut self, text: String, is_text: bool) -> Result<()> {
        if let Some(p) = self.pending.take() {
            if p.confirm.send((text.clone(), is_text)).is_ok() {
                self.active = Some((p.cancel, p.result));
                return Ok(());
            }
        }

        self.stop();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let cache = self.cache.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("phonon".into())
            .spawn(move || {
                let _ = tx.send(
                    cached(&cache)
                        .and_then(|synth| speak(synth, &text, &stopped, crate::voice::open_audio)),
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
fn start_workers() {
    fn pin(core: usize) {
        let mask = 1u64 << core;
        let rc =
            unsafe { libc::syscall(libc::SYS_sched_setaffinity, 0u64, 8u64, &mask as *const u64) };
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
    Synth::builder(cfg, root.join("model.safetensors"), Lang::En)
        .tokenizer_file(root.join("tokenizer.json"))
        .add_voice("zoey", root.join("zoey.safetensors"))
        .voice("zoey")
        .quant(ptts::synth::Quant::Q80)
        .quantize_mimi(true)
        .inline_decode(inline)
        .build()
        .map_err(|_| FAILED)
}
fn prime(synth: &Synth) -> Result<()> {
    // Prime the voice prompt before the reply arrives. Synth caches the
    // conditioning, but each later stream still gets its full text budget.
    // Do not speak partial, unconfirmed text or retain the scratch session.
    drop(
        synth
            .session_default(&Default::default())
            .map_err(|_| FAILED)?,
    );
    Ok(())
}
fn cached(cache: &OnceLock<Result<Synth>>) -> Result<&Synth> {
    cache
        .get_or_init(|| {
            let start = Instant::now();
            let synth = load(Path::new(ROOT))?;
            prime(&synth)?;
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
            super::timing::end();
        }
    }
    super::timing::mark("max_feed_wait_ms", max_gap as usize);
    println!(
        "agent: phonon output written in {} ms",
        playing.elapsed().as_millis()
    );
    Ok(())
}

fn speak<W: Write>(
    synth: &Synth,
    text: &str,
    stopped: &AtomicBool,
    open: impl FnOnce() -> Option<W>,
) -> Result<()> {
    if stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    super::timing::mark("synth_start", text.len());
    let stream = synth.stream(text).map_err(|_| FAILED)?;
    if stream.sample_rate() != 24_000 {
        return Err(FAILED);
    }
    pump(stream.map(|part| part.map_err(|_| FAILED)), stopped, open)
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn candidate_requires_a_plain_sentence_and_exact_boundary() {
        let line = "Hello from Violet.";
        assert_eq!(sentence(line), Some(line));
        assert_eq!(sentence("Hello from Violet. Second sentence."), Some(line));
        for s in [
            "Hello from Violet",
            "Hello from Violet.com",
            "Hello from Violet...",
            "Hello from Dr. Smith.",
            "Check 3.14.",
            "Hello from `Violet`.",
        ] {
            assert_eq!(sentence(s), None);
        }
    }
    #[test]
    #[ignore = "requires local Zoey voice pack"]
    fn only_confirmed_speech_reaches_output() {
        let dir = std::env::var("VIOLET_ZOEY").unwrap();
        let synth = load_with_decoder(Path::new(&dir), true).unwrap();
        let draft = "Hello from Violet.";
        let next = "That is all.";
        let both = format!("{draft} {next}");
        let stop = AtomicBool::new(false);
        let (tx, rx) = mpsc::channel();
        drop(tx);
        speculate(
            &synth,
            draft.to_owned(),
            rx,
            &stop,
            || -> Option<Vec<u8>> { panic!("unconfirmed") },
        )
        .unwrap();
        let render = |text: &str, is_text| {
            let (tx, rx) = mpsc::channel();
            let mut audio = Vec::new();
            tx.send((text.to_owned(), is_text)).unwrap();
            speculate(&synth, draft.to_owned(), rx, &stop, || Some(&mut audio)).unwrap();
            audio
        };
        let expected = |lines: &[&str]| {
            let pcm = lines
                .iter()
                .flat_map(|s| synth.say(s).unwrap())
                .map(|v| (v * 32767.) as i16)
                .collect::<Vec<_>>();
            crate::voice::upsample(&pcm, &mut 0)
        };
        for (actual, want) in [
            (render(&both, true), expected(&[draft, next])),
            (render(next, true), expected(&[next])),
            (render(&both, false), expected(&[&both])),
        ] {
            assert_eq!(actual.len(), want.len());
            assert!(actual == want);
        }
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
