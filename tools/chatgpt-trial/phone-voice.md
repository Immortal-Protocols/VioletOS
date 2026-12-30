# Phone voice implementation

Current standard setup is documented in [Phone and Mac voice](../../docs/phone-voice.md). The prototype notes below retain the model provenance and early performance measurements. Normal handset builds now enable live voice and push-to-talk automatically and provision the image-pinned support packages.


Build only the Fogona developer image with the normal direct ChatGPT trial environment plus `VIOLET_PHONE_VOICE=1`. The feature needs `VIOLET_CHATGPT_TRIAL=1` and the existing Agent microphone and audio permissions. Builds without it retain the standard composer.

In the signed-in Phone chat, hold the microphone with an empty composer. Release to send the transcript through the same ChatGPT account and conversation as a typed message. Audio remains in process memory. Only a completed microphone request can trigger local speech. A new recording, leaving Agent or switching routes cancels speech. The capture limit is 20 seconds. Typed messages stay silent.

## Model inputs

The source under `vendor/tinyasr` contains the library source, Cargo manifest, license and README from [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84) at c2e03f26442ab2e4b9e14c3919a85eede2f86d84. The TinyPar tests use a relative fixture path in place of the upstream developer’s absolute path. The trial uses the English decoder with beam width four, silence padding and contextual hints, adapted from the local Voice Lab comparison. The vendored source and recognition weights are Apache 2.0 at this revision. The upstream README identifies Silero VAD as MIT. Do not substitute the differently licensed crates.io release.

Use that same revision's decompressed `models/en-ru-uk.tzf` split into 7 MiB pieces, named `agent.ptt-c2e03f26-tinyaa` through `agent.ptt-c2e03f26-tinyaf`, and decompressed `models/silero_vad.onnx` named `agent.ptt-c2e03f26-vad` in the Agent's /data namespace. The loader checks exact lengths and SHA-256 digests before parsing. These weights start loading in a background thread on the first successful microphone open. The recording worker waits for the same load only if it is still running at release. No model files are tracked in Git.

The local voice pack must be mounted as a chunked read-only bundle at `/apps/agent-zoey`. Its files are `config.json`, `tokenizer.json`, and `model.safetensors` from gradium/phonon-31m-en at a924866d9e6e2ad91fc3c797d3ef28587f021026, plus `voices/NbpkqMVS3CJeq2j8.safetensors` from gradium/phonon-voices at 0ee17205f254b5abc43b266c8a0f215565c352f7 renamed `zoey.safetensors`. A single weight file exceeds the 16 MiB writable-file limit. The prototype uses the existing bundle mount and Phonon's memory-mapped reader. Keep the trial private. Before release, provision and authenticate the pack at the OS level, test resource usage on the handset, and review licensing and required notices.

For host tests use the Agent manifest with `--features phone-voice --profile host-test`. The optional ignored `standalone::speech::tests::lab` test reads the seven recognition files and Voice Lab’s ten synthetic 16 kHz mono signed little-endian 16-bit clips (0–9) from `VIOLET_ASR_LAB`. The ignored `standalone::playback::tests::zoey` test reads the pack from `VIOLET_ZOEY`. Neither test opens the host microphone or speaker.

## Playback timing

The Fogona CPU runs Zoey slower than real time. An 80 ms stream block took about 280 ms in the original Voice Check trial, causing audible gaps between blocks. The Agent starts loading the same model when recording starts, uses Q80 weights with a separate decoder thread, and primes Zoey’s voice prompt while the request is in progress. It retains the voice until losing focus or closing Phone chat. A short, plain first sentence can start playing while the response streams. If the final text confirms that sentence, Zoey reads only the remainder. A changed sentence or tool call can interrupt playback. The speaker opens after 32 frames of 480 samples at 24 kHz (640 ms of audio), or at the end of a shorter clip. Speech longer than five minutes falls back to the visible text. A new recording or typed request cancels both pending generation and playback.

For hardware qualification, compare the generated duration logged by Agent with the change in the Fogona USB status counter `audio_frames` divided by 48,000. Sample every 70 ms or faster to detect stalls. The nominal 24 kHz rate applies to the mono synthesis buffer before conversion for the speaker. Check cold and warm turns separately, including the wait after releasing the microphone. Frame counts alone cannot establish acoustic quality.
