A local CPU prototype for hands-free Phone voice. It reuses TinyASR's existing native ARM Silero VAD and the installed Smart Turn v3 weights. The Smart Turn encoder runs through xn, which the current phone TTS already uses. The Agent trial feature shares the existing selected-model chat and speech path. It does not change installed phones until a trial image is explicitly booted.

The listener consumes 512 samples of mono 16 kHz PCM every 32 ms. Two speech frames start capture, with 320 ms of pre-roll. A 224 ms pause asks Smart Turn whether the turn is finished. That inference runs on a separate worker with a bounded queue. Speech resuming invalidates the earlier answer. Uncertain or unavailable inference falls back after 1.216 seconds of quiet. Holds are bounded to twenty seconds. These starting thresholds need natural-speech tests on hardware.

A session must be explicitly enabled. While Violet's speaker is audible, the prototype suspends detection and capture, then waits 160 ms before resuming. This establishes a working conversational turn loop with automatic listening after replies. Interruption during Violet's speech is deferred to integration with the existing `agent/src/echo.rs` speaker-reference canceller. The prototype does not claim echo or barge-in qualification.

Run the seven host tests with the existing Rust environment.

```sh
cargo test --offline --manifest-path tools/chatgpt-trial/live-turns/Cargo.toml
```

The read-only `turn-probe` measures Smart Turn parity, preprocessing, inference and Silero on a saved float32 recording. `stream-probe` feeds the same recording at microphone cadence through the asynchronous listener and optionally decodes committed turns with the existing TinyASR model. Both binaries cross-build as static AArch64 Linux-musl executables. Neither opens a microphone or accesses a connected device.

```sh
cargo build --offline --release --manifest-path tools/chatgpt-trial/live-turns/Cargo.toml
turn-probe SMART_TURN_DIRECTORY SILERO_ONNX INPUT.f32 OUTPUT.json
stream-probe SMART_TURN_DIRECTORY SILERO_ONNX INPUT.f32 OUTPUT.json TINYASR.tzf
```

`reference.py OUTPUT_DIRECTORY` uses the installed Mac voice environment, existing cached weights and three locally synthesized speech clips. `validate.py OUTPUT_DIRECTORY PROBE_BINARY SILERO_ONNX` checks the Rust results against the Mac. All model access is local. Numerical parity checks are distinct from judging natural conversational pauses.

The initial Mac check matched Smart Turn probabilities within 0.00000024 on all three clips. Warm inference took about 21–24 ms. Silero took about 24 microseconds per frame. These are Mac measurements. An asynchronous replay committed one turn and TinyASR transcribed “Open the app store.” The largest capture callback in that replay took 0.23 ms, while Smart Turn ran separately.

The Smart Turn checkpoint is 32,010,016 bytes. Default xn packed-weight caching raised the host probe to about 179 MB peak resident memory. Disabling that cache reduced it to about 79 MB with the same probabilities and about 21 ms warm inference. The standalone probes default to that low-memory configuration. The Agent shares xn with Phonon, so its combined cache, peak memory and scheduling need a phone benchmark before production integration.

The integration point is the existing Phone capture worker. A committed turn feeds the current TinyASR request path, preserving the selected ChatGPT model and Phonon playback. Suspend capture while transcription, a reply or speech is pending, then resume automatically while the user’s live session remains enabled. One side-key tap starts or ends that session. Keep the existing explicit push-to-talk controls available. Sign-out, route changes, lock, microphone revocation and session stop must invalidate pending probes and audio.

## Agent trial integration

Build the existing standalone image with `VIOLET_PHONE_LIVE=1` in addition to `VIOLET_CHATGPT_TRIAL=1` and `VIOLET_PHONE_VOICE=1`. This enables `agent/phone-live` only on the existing AArch64 Play speaker-AEC build; the default build remains unchanged. The Agent's workers retain the scheduling fix from `3be93a1d`: capture on core 2, turn inference on core 3, existing xn workers on cores 4–7.

Stage the existing checkpoint locally with:

```sh
python3 tools/chatgpt-trial/live-turns/package.py SMART_TURN_DIRECTORY/model.safetensors build/live-models
```

The helper writes a manifest and five pieces, each smaller than the existing 8 MiB delivery limit. Install those exact manifest files as `/data/agent.turn-v3-a` through `/data/agent.turn-v3-e` using the existing data delivery tooling. The Agent assembles them in memory and pins their total length and SHA256. It also reuses the already-installed `/data/agent.ptt-c2e03f26-vad` Silero checkpoint. Existing TinyASR and Zoey assets are unchanged. No new model download occurs at runtime. Missing or corrupt assets leave held-microphone speech available and report an error; there is no silent fallback to automatic listening.

In this trial, an unlocked side-key tap starts or ends Phone live voice, matching Mac mode. Holding the key ends the session and sleeps; waking does not start listening. Existing held Home/Agent/island microphones remain the manual fallback. Agent owns the backend hint; ordinary app microphone APIs and permissions are unchanged.

Committed audio feeds existing TinyASR, the selected ChatGPT model, and Phonon. The capture descriptor is closed throughout transcription, the ChatGPT request, and playback. Listening resumes after playback completes and a 500 ms queue/room-tail interval. This avoids self-feedback without claiming acoustic echo cancellation or voice interruption during replies. A manual microphone hold or explicit stop remains available. Route changes, sign-out, Account/Settings navigation, lock, sleep, cancellation, and microphone revocation stop or suspend listening. No automatic session starts at boot.

Focused host Agent tests cover background listening intent, end discarding queued audio, held-mic/reply pauses, the drain interval, sign-out, Settings and route cancellation. An ignored explicit-asset test loads the staged real models when `VIOLET_LIVE_MODEL_TEST_ROOT` names that directory. The Smart Turn layers use raw tensor products rather than a global cache override, leaving Phonon's own xn cache policy unchanged. Numerical parity is unchanged.

Real microphone timing, turn quality, CPU/memory/power, control gestures, and lock behavior still need the parent task's physical Missions trial. No device action or push is part of this isolated implementation. Echo cancellation and voice interruption remain later work.

The 400-point FFT is adapted from the vendored TinyASR implementation under Apache-2.0. The original source and license remain in `../vendor/tinyasr`.
