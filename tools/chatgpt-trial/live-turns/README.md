A local CPU prototype for hands-free Phone voice. It reuses TinyASR's existing native ARM Silero VAD and the installed Smart Turn v3 weights. The Smart Turn encoder runs through xn, which the current phone TTS already uses. The existing push-to-talk, Mac controls and installed phones are unchanged.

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

No new dependencies or APIs are needed for ordinary app microphones. Agent integration, real microphone timing, power use, lock behavior, echo and interruption are still pending. This is a host-tested model and turn-controller prototype.

The 400-point FFT is adapted from the vendored TinyASR implementation under Apache-2.0. The original source and license remain in `../vendor/tinyasr`.
