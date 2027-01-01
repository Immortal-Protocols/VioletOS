//! Phone push-to-talk. The capture descriptor belongs exclusively to this
//! worker. Neither PCM nor recognition events ever enter the paired Mac queue.
use super::Result;
use std::{
    fs::{File, OpenOptions},
    io::{ErrorKind, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::{
        atomic::{AtomicU8, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
const HELD: u8 = 0;
const RELEASED: u8 = 1;
const CANCEL: u8 = 2;
const RATE: usize = 16_000;
const MAX: usize = RATE * 20;
const NO_AUDIO: &str = "Hold the microphone while speaking.";
const MODEL: &str = "Voice model missing or damaged. Use the keyboard.";

pub(super) struct Turn {
    state: Arc<AtomicU8>,
    rx: mpsc::Receiver<Result<String>>,
}
impl Drop for Turn {
    fn drop(&mut self) {
        self.state.store(CANCEL, Ordering::Release);
    }
}
impl Turn {
    #[cfg(test)]
    pub(super) fn held_for_test() -> Self {
        let (_,rx)=mpsc::channel();
        Self {state: Arc::new(AtomicU8::new(HELD)), rx}
    }
    pub(super) fn start() -> Result<Self> {
        let state = Arc::new(AtomicU8::new(HELD));
        let capture = state.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("ptt".into())
            .spawn(move || {
                let result = record(&capture).and_then(|pcm| {
                    let models = models()?;
                    if capture.load(Ordering::Acquire) != RELEASED {
                        return Err("Cancelled");
                    }
                    recognize(models, &pcm)
                });
                let _ = tx.send(result);
            })
            .map_err(|_| "Could not start voice input.")?;
        Ok(Self { state, rx })
    }
    #[cfg(feature="phone-live")]
    pub(super) fn transcribe(pcm:Vec<f32>)->Result<Self>{
        let state=Arc::new(AtomicU8::new(RELEASED));let cancel=state.clone();let(tx,rx)=mpsc::channel();
        std::thread::Builder::new().name("phone-asr".into()).spawn(move||{
            let result=models().and_then(|m|{
                if cancel.load(Ordering::Acquire)!=RELEASED {return Err("Cancelled");}
                recognize(m,&pcm)
            });
            let _=tx.send(result);
        }).map_err(|_|"Could not start transcription.")?;
        Ok(Self{state,rx})
    }
    pub(super) fn recording(&self) -> bool { self.state.load(Ordering::Acquire) == HELD }
    pub(super) fn release(&self) -> bool {
        self.state
            .compare_exchange(HELD, RELEASED, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
    }
    pub(super) fn poll(&self) -> Option<Result<String>> {
        match self.rx.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("Voice input stopped.")),
        }
    }
}
// Load once on the first successful mic open. Only workers can wait on
// this lock. A cancelled turn and the next turn share any load in progress,
// and a missing or damaged model can be replaced without restarting Agent.
static MODELS: OnceLock<tinyasr::Models> = OnceLock::new();
#[cfg(feature="phone-live")]
pub(super) fn warm() -> Result<()> { models().map(|_| ()) }
fn models() -> Result<&'static tinyasr::Models> {
    static LOAD: Mutex<()> = Mutex::new(());
    if let Some(models) = MODELS.get() {
        return Ok(models);
    }
    let _guard = LOAD.lock().map_err(|_| MODEL)?;
    if MODELS.get().is_none() {
        let t = Instant::now();
        super::support::ensure("agent-zoey").map_err(|_| "Couldn’t prepare voice. Check Wi-Fi and retry.")?;
        let root = if Path::new("/apps/agent-zoey/agent.ptt-c2e03f26-vad").exists() { "/apps/agent-zoey" } else { "/data" };
        let models = load(Path::new(root))?;
        let _ = MODELS.set(models);
        #[cfg(feature="phone-timing")]
        println!(
            "agent: speech models loaded in {} ms",
            t.elapsed().as_millis()
        );
    }
    MODELS.get().ok_or(MODEL)
}
fn mic_error(e: std::io::Error) -> &'static str {
    if crate::voice::is_permission_denied(&e) {
        "Allow microphone access in Settings."
    } else {
        "Microphone unavailable. Try again."
    }
}
fn record(state: &AtomicU8) -> Result<Vec<f32>> {
    let mut mic = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open("/dev/violet/mic")
        .map_err(mic_error)?;
    if MODELS.get().is_none() {
        // A failed spawn falls back to loading on the recording worker at release.
        let _ = std::thread::Builder::new()
            .name("asr-load".into())
            .spawn(|| {
                let _ = models();
            });
    }
    let mut pcm = Vec::with_capacity(MAX);
    let mut bytes = [0u8; 4096];
    let start = Instant::now();
    // Fogona returns a stereo pair only to the system Agent. Channel two is
    // the speaker reference, which must never be transcribed as user speech.
    let stride = if cfg!(feature = "speaker-aec") { 4 } else { 2 };
    while state.load(Ordering::Acquire) == HELD {
        if pcm.len() >= MAX || start.elapsed() >= Duration::from_secs(22) {
            return Err("Recording cancelled. Hold for up to 20 seconds.");
        }
        match mic.read(&mut bytes) {
            Ok(0) => return Err("Microphone stopped."),
            Ok(n) => pcm.extend(
                bytes[..n]
                    .chunks_exact(stride)
                    .map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.),
            ),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(mic_error(e)),
        }
    }
    if state.load(Ordering::Acquire) != RELEASED || pcm.len() < 3200 {
        return Err(NO_AUDIO);
    }
    Ok(pcm)
}

fn load(root: &Path) -> Result<tinyasr::Models> {
    use ring::digest::{digest, SHA256};
    let read = |part: &str, size: usize, buf: &mut Vec<u8>| -> Result<()> {
        let f = File::open(root.join(format!("agent.ptt-c2e03f26-{part}"))).map_err(|_| MODEL)?;
        if f.take(size as u64 + 1)
            .read_to_end(buf)
            .map_err(|_| MODEL)?
            != size
        {
            return Err(MODEL);
        }
        Ok(())
    };
    let mut asr = Vec::with_capacity(38_257_706);
    for c in 'a'..='f' {
        read(
            &format!("tinya{c}"),
            if c == 'f' {
                38_257_705 - 5 * (7 << 20)
            } else {
                7 << 20
            },
            &mut asr,
        )?;
    }
    let mut vad = Vec::with_capacity(2_204_104);
    read("vad", 2_204_103, &mut vad)?;
    let hash = |x: &[u8]| {
        digest(&SHA256, x)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    if hash(&asr) != "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69"
        || hash(&vad) != "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31"
    {
        return Err(MODEL);
    }
    tinyasr::Models::load(tinyasr::Files {
        asr: &asr,
        vad: &vad,
    })
    .map_err(|_| MODEL)
}
fn recognize(models: &tinyasr::Models, pcm: &[f32]) -> Result<String> {
    let start = Instant::now();
    let mut r = tinyasr::Transcription::new(models, "en", 4).map_err(|_| MODEL)?;
    r.set_context_phrases(
        &[
            "Violet",
            "Settings",
            "App Store",
            "Missions",
            "Touch Bloom",
            "Violet SDK",
        ],
        0.,
    );
    r.push(&[0.; 3200]);
    r.push(pcm);
    r.push(&[0.; 8000]);
    r.finish();
    let mut line = String::new();
    for w in r.flatten() {
        if !w.join && !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&w.text);
    }
    #[cfg(feature="phone-timing")]
    println!(
        "agent: {} ms speech decoded in {} ms",
        pcm.len() / 16,
        start.elapsed().as_millis()
    );
    if !line.chars().any(char::is_alphanumeric) {
        return Err("No speech detected. Try again.");
    }
    Ok(line)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_weights_recover() {
        assert!(matches!(load(Path::new("/nonexistent")), Err(MODEL)));
    }
    #[test]
    fn release_once_and_cancel_on_drop() {
        let state = Arc::new(AtomicU8::new(HELD));
        let (_tx, rx) = mpsc::channel();
        let turn = Turn {
            state: state.clone(),
            rx,
        };
        assert!(turn.release());
        assert!(!turn.release());
        drop(turn);
        assert_eq!(state.load(Ordering::Acquire), CANCEL);
    }
    #[test]
    #[ignore = "needs Voice Lab model parts and synthetic clips"]
    fn lab() {
        let p = std::path::PathBuf::from(std::env::var_os("VIOLET_ASR_LAB").unwrap());
        let models = load(&p).unwrap();
        assert!(recognize(&models, &vec![0.; RATE]).is_err());
        let mut passed = 0;
        for (i, word) in [
            "store", "store", "weather", "lantern", "purple", "tap", "brick", "venice", "firefox",
            "settings",
        ]
        .iter()
        .enumerate()
        {
            let data = std::fs::read(p.join(i.to_string())).unwrap();
            let pcm: Vec<_> = data
                .chunks_exact(2)
                .map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.)
                .collect();
            let line = recognize(&models, &pcm).unwrap();
            println!("{i} {line}");
            passed += usize::from(line.to_lowercase().contains(word));
        }
        assert!(passed >= 8);
    }
}
