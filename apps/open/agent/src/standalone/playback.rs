//! Only microphone-originated replies are read aloud. A private output descriptor
//! keeps these turns out of the paired speaker's queue and playback receipts.
use super::{conversation::Ticket, Result};
use ptts::{checkpoint::read_config, preprocess::Lang, synth::Synth};
use std::{
    io::Write,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Instant,
};
const FAILED: &str = "Couldn’t play the reply. It’s in the chat.";
const ROOT: &str = "/apps/agent-zoey";
#[derive(Default)]
pub(super) struct Playback {
    pub(super) waiting: Option<Ticket>,
    active: Option<(Arc<AtomicBool>, mpsc::Receiver<Result<()>>)>,
}
impl Playback {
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
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("phonon".into())
            .spawn(move || {
                let _ = tx.send(speak(&text, &stopped));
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
fn load(root: &Path) -> Result<Synth> {
    let cfg = read_config(root.join("config.json")).map_err(|_| FAILED)?;
    Synth::builder(cfg, root.join("model.safetensors"), Lang::En)
        .tokenizer_file(root.join("tokenizer.json"))
        .add_voice("zoey", root.join("zoey.safetensors"))
        .voice("zoey")
        .inline_decode(true)
        .build()
        .map_err(|_| FAILED)
}
fn speak(text: &str, stopped: &AtomicBool) -> Result<()> {
    let start = Instant::now();
    let synth = load(Path::new(ROOT))?;
    if stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    let stream = synth.stream(text).map_err(|_| FAILED)?;
    if stream.sample_rate() != 24_000 {
        return Err(FAILED);
    }
    let mut out = None;
    let mut last = 0;
    for block in stream {
        if stopped.load(Ordering::Acquire) {
            break;
        }
        let samples = block.map_err(|_| FAILED)?;
        if out.is_none() {
            out = Some(crate::voice::open_audio().ok_or(FAILED)?);
            println!(
                "agent: phonon first audio {} ms",
                start.elapsed().as_millis()
            );
        }
        for chunk in samples.chunks(480) {
            if stopped.load(Ordering::Acquire) {
                return Ok(());
            }
            let pcm: Vec<_> = chunk.iter().map(|v| (v * 32767.) as i16).collect();
            let data = crate::voice::upsample(&pcm, &mut last);
            out.as_mut().unwrap().write_all(&data).map_err(|_| FAILED)?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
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
        let synth = load(Path::new(&dir)).unwrap();
        let stream = synth.stream("Hello from Violet.").unwrap();
        assert_eq!(stream.sample_rate(), 24000);
        let pcm = stream
            .map(|part| part.unwrap())
            .flatten()
            .collect::<Vec<_>>();
        assert!(
            pcm.len() > 12000
                && pcm.iter().all(|v| v.is_finite())
                && pcm.iter().any(|v| v.abs() > 0.05)
        );
    }
}
