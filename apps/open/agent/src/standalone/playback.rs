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
#[derive(Default)]
pub(super) struct Playback {
    pub(super) waiting: Option<Ticket>,
    cache: Arc<OnceLock<Result<Synth>>>,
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
    pub(super) fn play(&mut self, text: String) -> Result<()> {
        self.stop();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let cache = self.cache.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("phonon".into())
            .spawn(move || {
                let _ = tx.send(cached(&cache).and_then(|synth| speak(synth, &text, &stopped)));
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

// Decoder batches can arrive late even when faster than real time. Keep the
// speaker closed until every sample is ready. Bound the extra PCM to 14 MiB.
fn buffer(
    blocks: impl Iterator<Item = Result<Vec<f32>>>,
    stopped: &AtomicBool,
) -> Result<Vec<i16>> {
    let mut pcm = Vec::new();
    for block in blocks {
        if stopped.load(Ordering::Acquire) {
            return Ok(Vec::new());
        }
        let samples = block?;
        if samples.len() > 24_000 * 300 - pcm.len() {
            return Err(FAILED);
        }
        pcm.extend(samples.iter().map(|v| (v * 32767.) as i16));
    }
    if pcm.is_empty() {
        return Err(FAILED);
    }
    Ok(pcm)
}
fn speak(synth: &Synth, text: &str, stopped: &AtomicBool) -> Result<()> {
    let start = Instant::now();
    if stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    super::timing::mark("synth_start",text.len());
    let stream = synth.stream(text).map_err(|_| FAILED)?;
    if stream.sample_rate() != 24_000 {
        return Err(FAILED);
    }
    let pcm = buffer(stream.map(|part| part.map_err(|_| FAILED)), stopped)?;
    if stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    println!(
        "agent: phonon generated {} ms in {} ms",
        pcm.len() / 24,
        start.elapsed().as_millis()
    );
    super::timing::mark("synth_end",pcm.len());
    let lead=pcm.chunks_exact(240).position(|samples|samples.iter().map(|s|i64::from(*s).pow(2)).sum::<i64>()*10000 >= 240*32768i64.pow(2));
    super::timing::mark("lead_ms",lead.map(|i|i*10).unwrap_or(usize::MAX));
    let mut first=true;
    let mut out = crate::voice::open_audio().ok_or(FAILED)?;
    let playing = Instant::now();
    let mut last = 0;
    for chunk in pcm.chunks(480) {
        if stopped.load(Ordering::Acquire) {
            return Ok(());
        }
        let data = crate::voice::upsample(chunk, &mut last);
        if first {super::timing::mark("write_begin",data.len());}
        out.write_all(&data).map_err(|_| FAILED)?;
        if first {super::timing::mark("write_done",data.len());first=false;super::timing::end();}
    }
    println!(
        "agent: phonon output written in {} ms",
        playing.elapsed().as_millis()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output_requires_a_complete_uncancelled_buffer() {
        let stop = AtomicBool::new(false);
        let sample = || Ok(vec![0., 1., -1.]);
        let pcm = buffer([sample(), sample()].into_iter(), &stop).unwrap();
        assert_eq!(pcm, [0, 32767, -32767, 0, 32767, -32767]);
        assert!(buffer([sample(), Err(FAILED)].into_iter(), &stop).is_err());
        let cancelled = [sample(), sample()]
            .into_iter()
            .enumerate()
            .map(|(index, part)| {
                if index == 1 {
                    stop.store(true, Ordering::Release);
                }
                part
            });
        assert!(buffer(cancelled, &stop).unwrap().is_empty());
    }

    #[test]
    fn only_the_exact_voice_turn_can_play_once() {
        let mut state = Playback::default();
        let mut session =
            crate::standalone::conversation::Session::open("/nonexistent".into(), None);
        let typed = session.begin("typed");
        let voice = session.begin("spoken");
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
            stream.flat_map(|part| part.unwrap()).collect::<Vec<_>>()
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
