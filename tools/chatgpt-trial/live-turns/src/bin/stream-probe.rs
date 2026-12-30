//! Feed a saved recording at microphone cadence through the asynchronous
//! listener, optionally transcribing committed turns with the current ASR.
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use violet_live_turns::{
    listener::Listener,
    smart_turn::SmartTurn,
    turns::{Event, FRAME},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() < 5 {
        return Err(
            "usage: stream-probe SMART_TURN_DIR SILERO_ONNX INPUT.f32 OUTPUT.json [TINYASR.tzf]"
                .into(),
        );
    }
    // This standalone probe shares no TTS process/cache. Packed copies of the
    // small model cost much more RAM here without improving measured speed.
    if std::env::var_os("GEMM_PACKED_LHS_CACHE_MB").is_none() {
        std::env::set_var("GEMM_PACKED_LHS_CACHE_MB", "0");
    }
    xn::threadpool::start_pool_with(
        xn::threadpool::PoolConfig {
            workers: 4,
            spin_budget: Some(5000),
        },
        |job| {
            std::thread::spawn(job);
        },
    );
    let turn = SmartTurn::load(Path::new(&a[1]))?;
    let vad = tinyasr::Vad::from_onnx(&std::fs::read(&a[2])?)?;
    let jobs = Arc::new(Mutex::new(Vec::new()));
    let timings = jobs.clone();
    let mut listener = Listener::new(vad, move |audio| {
        let t = Instant::now();
        let result = turn.probability(audio).map_err(|e| e.to_string());
        timings
            .lock()
            .unwrap()
            .push(t.elapsed().as_secs_f64() * 1000.);
        result
    })?;
    let bytes = std::fs::read(&a[3])?;
    if bytes.len() % 4 != 0 {
        return Err("incomplete PCM sample".into());
    }
    let mut audio: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    audio.extend(std::iter::repeat_n(0., 16000));
    listener.enable(true);
    let mut records = Vec::new();
    let mut captured = Vec::new();
    let mut max = 0f64;
    let start = Instant::now();
    for (i, part) in audio.chunks(FRAME).enumerate() {
        let mut frame = [0.; FRAME];
        frame[..part.len()].copy_from_slice(part);
        let t = Instant::now();
        let events = listener.ingest(&frame);
        max = max.max(t.elapsed().as_secs_f64() * 1000.);
        for event in events {
            match event{
   Event::Started=>records.push(serde_json::json!({"event":"started","audio_ms":i*32,"wall_ms":start.elapsed().as_secs_f64()*1000.})),
   Event::Committed(pcm)=>{records.push(serde_json::json!({"event":"committed","audio_ms":i*32,"wall_ms":start.elapsed().as_secs_f64()*1000.,"samples":pcm.len()}));captured.push(pcm);},
   Event::Discarded=>records.push(serde_json::json!({"event":"discarded","audio_ms":i*32})),_=>(),
  }
        }
        let deadline = start + Duration::from_millis((i as u64 + 1) * 32);
        std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
    }
    let mut transcripts = Vec::new();
    if let Some(asr) = a.get(5) {
        let models = tinyasr::Models::load_file(asr, &a[2])?;
        for pcm in &captured {
            let t = Instant::now();
            let mut r = tinyasr::Transcription::new(&models, "en", 4)?;
            r.set_context_phrases(
                &["Violet", "Settings", "App Store", "Missions", "Touch Bloom"],
                0.,
            );
            r.push(&[0.; 3200]);
            r.push(pcm);
            r.push(&[0.; 8000]);
            r.finish();
            let mut text = String::new();
            for w in r.flatten() {
                if !w.join && !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&w.text);
            }
            transcripts
                .push(serde_json::json!({"text":text,"asr_ms":t.elapsed().as_secs_f64()*1000.}));
        }
    }
    let report = serde_json::json!({"sample_rate":16000,"frame_samples":FRAME,"events":records,"transcripts":transcripts,"max_capture_call_ms":max,"model_ms":jobs.lock().unwrap().clone(),"model_failures":listener.failures});
    std::fs::write(&a[4], serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}
