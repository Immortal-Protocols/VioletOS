//! Explicit Phone live sessions. Capture runs behind apps; completed turns
//! return through the existing ASR/chat/TTS path. Capture closes during a
//! reply, so the speaker cannot start another user turn in this first trial.
use super::Result;
use std::{
    fs::File,
    io::{ErrorKind, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use violet_live_turns::{
    listener::Listener,
    smart_turn::SmartTurn,
    turns::{Event, FRAME},
};
const MISSING: &str = "Live voice models are missing. Hold the microphone to talk.";
const FAILED: &str = "Live voice stopped. Hold the microphone to try again.";
const CHUNK: usize = 7 << 20;
const TURN_BYTES: usize = 32_010_016;
const CONFIG: &[u8] = br#"{"model_type":"smart_turn","sample_rate":16000,"max_audio_seconds":8}"#;
// MODEL_HASH is pinned alongside the local packaging helper.
const MODEL_HASH: &str = "12d072e170f17145340ffcc4318530249faca9704748d16130a325ddb7ac2cd6";
struct Models {
    vad: Arc<tinyasr::Vad>,
    turn: Arc<SmartTurn>,
}
fn model_files(root: &Path) -> Result<Models> {
    use ring::digest::{digest, SHA256};
    let hash = |v: &[u8]| {
        digest(&SHA256, v)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let load_vad = || {
        let mut vad = Vec::new();
        File::open(root.join("agent.ptt-c2e03f26-vad"))
            .map_err(|_| MISSING)?
            .take(2_204_104)
            .read_to_end(&mut vad)
            .map_err(|_| MISSING)?;
        if vad.len() != 2_204_103
            || hash(&vad) != "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31"
        {
            return Err(MISSING);
        }
        tinyasr::Vad::from_onnx(&vad)
            .map(Arc::new)
            .map_err(|_| MISSING)
    };
    let load_turn = || {
        let mut weights = Vec::with_capacity(TURN_BYTES);
        for (i, c) in ('a'..='e').enumerate() {
            let n = (TURN_BYTES - i * CHUNK).min(CHUNK);
            let before = weights.len();
            File::open(root.join(format!("agent.turn-v3-{c}")))
                .map_err(|_| MISSING)?
                .take(n as u64 + 1)
                .read_to_end(&mut weights)
                .map_err(|_| MISSING)?;
            if weights.len() - before != n {
                return Err(MISSING);
            }
        }
        if hash(&weights) != MODEL_HASH {
            return Err(MISSING);
        }
        SmartTurn::from_bytes(CONFIG, &weights)
            .map(Arc::new)
            .map_err(|_| MISSING)
    };
    std::thread::scope(|scope| {
        #[cfg(feature="phone-timing")]
        let start = Instant::now();
        let worker = std::thread::Builder::new()
            .name("warm-vad".into())
            .spawn_scoped(scope, move || {
                pin(5);
                let v = load_vad();
                #[cfg(feature="phone-timing")]
                println!(
                    "agent: warm silero ok={} elapsed_ms={}",
                    v.is_ok(),
                    start.elapsed().as_millis()
                );
                v
            });
        let turn = load_turn()?;
        let vad = match worker {
            Ok(w) => w.join().map_err(|_| MISSING)??,
            Err(_) => load_vad()?,
        };
        Ok(Models { vad, turn })
    })
}
fn models() -> Result<&'static Models> {
    static MODELS: OnceLock<Models> = OnceLock::new();
    static LOAD: Mutex<()> = Mutex::new(());
    if let Some(m) = MODELS.get() {
        return Ok(m);
    }
    let _lock = LOAD.lock().map_err(|_| FAILED)?;
    if MODELS.get().is_none() {
        let t = Instant::now();
        super::support::ensure("agent-zoey")
            .map_err(|_| "Couldn’t prepare voice. Check Wi-Fi and retry.")?;
        let root = if Path::new("/apps/agent-zoey/agent.turn-v3-a").exists() {
            "/apps/agent-zoey"
        } else {
            "/data"
        };
        let m = model_files(Path::new(root))?;
        let _ = MODELS.set(m);
        #[cfg(feature = "phone-timing")]
        println!(
            "agent: live voice models loaded in {} ms",
            t.elapsed().as_millis()
        );
    }
    MODELS.get().ok_or(FAILED)
}
pub(super) fn warm() -> Result<()> {
    models().map(|_| ())
}
pub(super) fn pin(core: usize) {
    #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
    {
        let mask = 1u64 << core;
        let rc =
            unsafe { libc::syscall(libc::SYS_sched_setaffinity, 0u64, 8u64, &mask as *const u64) };
        #[cfg(feature = "phone-timing")]
        println!("agent: live bind core={core} rc={rc}");
    }
    #[cfg(not(all(target_arch = "aarch64", target_os = "linux")))]
    let _ = core;
}
pub(super) enum Signal {
    Ready,
    Audio(Vec<f32>),
}
pub(super) struct Capture {
    stop: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<Signal>>,
    pub ready: bool,
}
impl Capture {
    #[cfg(test)]
    pub fn queued_for_test(signal: Signal) -> Self {
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(signal)).unwrap();
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            rx,
            ready: true,
        }
    }
    pub fn start() -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("phone-live".into())
            .spawn(move || {
                pin(2);
                #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
                super::playback::start_workers();
                if let Err(e) = record(&cancel, &tx) {
                    if !cancel.load(Ordering::Acquire) {
                        let _ = tx.send(Err(e));
                    }
                }
            })
            .map_err(|_| FAILED)?;
        Ok(Self {
            stop,
            rx,
            ready: false,
        })
    }
    pub fn poll(&mut self) -> Option<Result<Signal>> {
        match self.rx.try_recv() {
            Ok(Ok(Signal::Ready)) => {
                self.ready = true;
                Some(Ok(Signal::Ready))
            }
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err(FAILED)),
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
fn record(stop: &AtomicBool, tx: &mpsc::Sender<Result<Signal>>) -> Result<()> {
    let m = models()?;
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let turn = m.turn.clone();
    let mut listener = Listener::with_worker(
        m.vad.clone(),
        move |audio| {
            let t = Instant::now();
            let result = turn.probability(audio).map_err(|e| e.to_string());
            #[cfg(feature = "phone-timing")]
            println!(
                "agent: live turn {} ms probability {:?}",
                t.elapsed().as_millis(),
                result.as_ref().ok()
            );
            result
        },
        || pin(3),
    )
    .map_err(|_| FAILED)?;
    let mut mic = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(0x800)
        .open("/dev/violet/mic")
        .map_err(|e| {
            if crate::voice::is_permission_denied(&e) {
                "Allow microphone access in Settings."
            } else {
                FAILED
            }
        })?;
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    listener.enable(true);
    let _ = tx.send(Ok(Signal::Ready));
    let stride = if cfg!(feature = "speaker-aec") { 4 } else { 2 };
    let mut bytes = [0u8; 4096];
    let mut frame = [0.; FRAME];
    let mut used = 0;
    let mut last_voice = None;
    while !stop.load(Ordering::Acquire) {
        let n = match mic.read(&mut bytes) {
            Ok(0) => return Err(FAILED),
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err(FAILED),
        };
        for sample in bytes[..n].chunks_exact(stride) {
            frame[used] = i16::from_le_bytes([sample[0], sample[1]]) as f32 / 32768.;
            used += 1;
            if used == FRAME {
                used = 0;
                let events = listener.ingest(&frame);
                if cfg!(feature = "phone-timing")
                    && events.is_empty()
                    && listener.quiet_frames() == 0
                {
                    last_voice = None;
                }
                if cfg!(feature = "phone-timing") && listener.quiet_frames() == 1 {
                    last_voice = Some(violet::device::monotonic_us().saturating_sub(32_000));
                }
                for event in events {
                    if let Event::Committed(audio) = event {
                        // The descriptor closes before another request can be spoken.
                        drop(mic);
                        if !stop.load(Ordering::Acquire) {
                            if let Some(us) = last_voice {
                                super::timing::at("vad_end_est", us, 0);
                            }
                            super::timing::mark("turn_commit", audio.len());
                            let _ = tx.send(Ok(Signal::Audio(audio)));
                        }
                        return Ok(());
                    }
                }
            }
        }
    }
    Ok(())
}
#[derive(Default)]
pub(super) struct Session {
    pub enabled: bool,
    pub capture: Option<Capture>,
    pub resume_after: Option<Instant>,
}
impl Session {
    pub fn stop(&mut self) {
        self.enabled = false;
        self.resume_after = None;
        self.capture.take();
    }
    pub fn pause(&mut self) {
        self.capture.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the explicitly staged local voice checkpoint"]
    fn staged_phone_models_load() {
        let root =
            std::env::var("VIOLET_LIVE_MODEL_TEST_ROOT").expect("set the staged model directory");
        let m = model_files(Path::new(&root)).unwrap();
        let p = m.turn.probability(&[0.; 16000]).unwrap();
        assert!(p.is_finite() && (0. ..=1.).contains(&p));
    }
    #[test]
    fn session_stop_always_removes_listening_intent() {
        let mut s = Session::default();
        s.enabled = true;
        s.resume_after = Some(Instant::now());
        s.capture = Some(Capture::queued_for_test(Signal::Ready));
        let cancel = s.capture.as_ref().unwrap().stop.clone();
        s.stop();
        assert!(!s.enabled && s.capture.is_none() && s.resume_after.is_none());
        assert!(cancel.load(Ordering::Acquire));
    }
}
