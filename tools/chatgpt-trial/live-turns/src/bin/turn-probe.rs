//! Read-only host/ARM probe. Inputs are existing local model files and mono
//! 16 kHz float32 PCM, never a microphone or connected device.
use std::{path::Path, time::Instant};
use violet_live_turns::{
    smart_turn::SmartTurn,
    turns::{Event, Turns, FRAME},
};
fn read_pcm(path: &Path) -> Result<Vec<f32>, Box<dyn std::error::Error>> {
    let bytes = std::fs::read(path)?;
    if bytes.len() % 4 != 0 {
        return Err("PCM length is not a multiple of four".into());
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() < 4 {
        return Err(
            "usage: turn-probe SMART_TURN_DIRECTORY SILERO_ONNX INPUT.f32 [OUTPUT.json]".into(),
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
    let audio = read_pcm(Path::new(&args[3]))?;
    let load = Instant::now();
    let turn = SmartTurn::load(Path::new(&args[1]))?;
    let model_load_ms = load.elapsed().as_secs_f64() * 1000.;
    let t = Instant::now();
    let features = turn.features(&audio)?;
    let features_ms = t.elapsed().as_secs_f64() * 1000.;
    std::fs::write(
        format!("{}.features.f32", args[3]),
        features
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>(),
    )?;
    let t = Instant::now();
    let p = turn.from_features(features)?;
    let cold_ms = t.elapsed().as_secs_f64() * 1000.;
    let t = Instant::now();
    let warm_p = turn.probability(&audio)?;
    let warm_ms = t.elapsed().as_secs_f64() * 1000.;
    let vad = tinyasr::Vad::from_onnx(&std::fs::read(&args[2])?)?;
    let mut state = tinyasr::VadState::new();
    let mut probabilities = Vec::new();
    let mut control = Turns::default();
    control.enable(true);
    let mut decisions = Vec::new();
    let mut committed = Vec::new();
    let t = Instant::now();
    let mut vad_ns = 0u128;
    for (i, samples) in audio.chunks(FRAME).enumerate() {
        let mut frame = [0.; FRAME];
        frame[..samples.len()].copy_from_slice(samples);
        let start = Instant::now();
        let p = vad.chunk(&mut state, &frame);
        vad_ns += start.elapsed().as_nanos();
        probabilities.push(p);
        for event in control.ingest(&frame, p) {
            match event {
                Event::Probe { generation, audio } => {
                    let t = Instant::now();
                    let p = turn.probability(&audio)?;
                    decisions.push(
                        serde_json::json!({"frame":i,"p":p,"ms":t.elapsed().as_secs_f64()*1000.}),
                    );
                    if let Some(Event::Committed(a)) = control.decision(generation, p) {
                        committed.push(a.len());
                    }
                }
                Event::Committed(a) => committed.push(a.len()),
                _ => (),
            }
        }
    }
    let report = serde_json::json!({"sample_rate":16000,"audio_seconds":audio.len() as f64/16000.,"model_load_ms":model_load_ms,"features_ms":features_ms,"smart_turn_probability":p,"warm_probability":warm_p,"smart_turn_cold_ms":cold_ms,"smart_turn_warm_ms":warm_ms,"vad_ms":vad_ns as f64/1e6,"vad_frames":probabilities.len(),"vad_probabilities":probabilities,"pause_decisions":decisions,"committed_samples":committed,"loop_ms":t.elapsed().as_secs_f64()*1000.});
    let json = serde_json::to_string_pretty(&report)?;
    if let Some(path) = args.get(4) {
        std::fs::write(path, &json)?;
    } else {
        println!("{json}");
    }
    Ok(())
}
