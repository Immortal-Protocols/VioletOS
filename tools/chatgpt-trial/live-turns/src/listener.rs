//! The capture thread never waits for Smart Turn. One pending pause is queued,
//! and late decisions are rejected by the sample-clock controller.
use crate::turns::{Event, Turns, FRAME};
use std::sync::{
    mpsc::{self, Receiver, SyncSender},
    Arc,
};
struct Probe {
    generation: u64,
    audio: Vec<f32>,
}
struct Decision {
    generation: u64,
    p: Option<f32>,
}
pub struct Listener {
    vad: Arc<tinyasr::Vad>,
    state: tinyasr::VadState,
    turns: Turns,
    tx: SyncSender<Probe>,
    rx: Receiver<Decision>,
    pub failures: u64,
    audible: bool,
}
impl Listener {
    pub fn new(
        vad: impl Into<Arc<tinyasr::Vad>>,
        model: impl FnMut(&[f32]) -> Result<f32, String> + Send + 'static,
    ) -> std::io::Result<Self> {
        Self::with_worker(vad, model, || {})
    }
    pub fn with_worker(
        vad: impl Into<Arc<tinyasr::Vad>>,
        mut model: impl FnMut(&[f32]) -> Result<f32, String> + Send + 'static,
        initialize: impl FnOnce() + Send + 'static,
    ) -> std::io::Result<Self> {
        let (tx, jobs) = mpsc::sync_channel::<Probe>(1);
        let (results, rx) = mpsc::sync_channel(2);
        std::thread::Builder::new()
            .name("phone-turn".into())
            .spawn(move || {
                initialize();
                while let Ok(probe) = jobs.recv() {
                    let p = model(&probe.audio).ok().filter(|p| p.is_finite());
                    if results
                        .send(Decision {
                            generation: probe.generation,
                            p,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            vad: vad.into(),
            state: Default::default(),
            turns: Default::default(),
            tx,
            rx,
            failures: 0,
            audible: false,
        })
    }
    pub fn enable(&mut self, on: bool) {
        self.turns.enable(on);
        self.state = Default::default();
    }
    pub fn audible(&mut self, on: bool) {
        if on != self.audible {
            self.audible = on;
            self.turns.audible(on);
            self.state = Default::default();
        }
    }
    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        while let Ok(result) = self.rx.try_recv() {
            if result.p.is_none() {
                self.failures += 1;
            }
            if let Some(event) = self
                .turns
                .decision(result.generation, result.p.unwrap_or(0.))
            {
                events.push(event);
            }
        }
        events
    }
    /// Consecutive quiet frames since the last detected speech frame.
    pub fn quiet_frames(&self) -> usize {
        self.turns.quiet_frames()
    }
    pub fn ingest(&mut self, frame: &[f32; FRAME]) -> Vec<Event> {
        let mut events = self.poll();
        let p = if self.turns.accepts_audio() && frame.iter().all(|x| x.is_finite()) {
            self.vad.chunk(&mut self.state, frame)
        } else {
            0.
        };
        for event in self.turns.ingest(frame, p) {
            match event {
                Event::Probe { generation, audio } => {
                    let _ = self.tx.try_send(Probe { generation, audio });
                }
                Event::Discarded => {
                    self.state = Default::default();
                    events.push(Event::Discarded);
                }
                event => events.push(event),
            }
        }
        events
    }
}
