# Phone and Mac voice

Standard AArch64 builds for Moto G Play 2024 and Moto G Pure include both Phone and Mac in Violet Agent. A Mac pairing adds a route. It does not remove the Phone route or its ChatGPT sign-in and model picker. An existing paired phone keeps Mac selected on its first upgrade. An unpaired phone starts in Phone. Each route keeps its existing conversation and draft. Changing the ChatGPT model keeps the Phone conversation.

The tested controls use a side-key tap to start or end live voice. Holding the side key ends voice and sleeps the screen. The first tap while asleep only wakes. The held microphones in Home, Agent and the Talk island record a single request and send it on release. The Phone chat waveform starts or stops live voice. Mac retains its existing voice session.

Phone live voice runs Silero speech detection, Smart Turn v3 turn detection, TinyASR recognition and Phonon 31M with Zoey. It closes the microphone while transcribing and replying, then reopens it after the speaker queue drains. Speech can start from the first complete sentence and play while subsequent audio is generated. Phone replies also drive the Talk island captions outside Agent. Natural interruption during replies and acoustic echo cancellation for Phone voice remain future work.

Normal handset builds select these features without the historical `VIOLET_CHATGPT_TRIAL`, `VIOLET_PHONE_VOICE` or `VIOLET_PHONE_LIVE` settings. The build sets the old internal names consistently for existing runtime gates and compiler caching. QEMU and 32-bit test images retain their existing selection. Pure uses the same features, but the latest live hardware trial was on Moto G Play 2024.

## Support assets

`image/agent-support.json` is embedded in the signed initfs. It pins each support bundle's URL, length, full SHA-256 and sealed metadata SHA-256. The sign-in browser's existing runtime trust pin is derived from that same manifest. A normal build must include the manifest.

Agent prepares missing or outdated support in the background after startup. Sign-in, speech and native builds also ensure their required package before using it. Exact installed sealed identities, including explicitly reviewed compatibility pins, skip downloads. Installation uses the existing bounded bundle installer, retaining the prior version if a transfer fails. Chunks are at most 64 KiB, and all identities are verified before commit. Support download does not carry account, chat or Mac credentials. Wi-Fi failures can be retried from the affected action.

Browser, voice, Native Tools and SDK are separate installed bundles because they exceed the boot image's expanded filesystem window. The voice bundle contains all recognition, VAD, turn and speech assets. It is mounted read-only at `/apps/agent-zoey`. Existing developer phones can still load legacy recognition/turn files from `/data` when no new pack is present.

The same startup path applies to fresh phones and existing phones after an OS update. Fresh phones require network access to retrieve the support objects. Moto G Pure requires the normal expanded userdata-backed app store, since its old boot-slot-only app extent cannot hold these bundles. An existing Mac pairing remains intact.

## Release preparation

No model binaries or machine-specific artifact paths are committed. The model inputs and their exact sizes/hashes are recorded in `image/phone-voice-files.json`. `image/phone-voice-notices.txt` and `image/phone-voice-licenses/` supply the redistribution notices.

Prepare the voice bundle from explicit local inputs with `tools/prepare_phone_voice.py`. It accepts the pinned Phonon/voice files, the legacy TinyASR parts, and the pinned Smart Turn directory. It rejects a model mismatch. Use `tools/agent_support.py stage` to stage the browser, voice, qualified Native Tools and SDK bundles into immutable content-addressed objects. The resulting manifest must exactly match `image/agent-support.json` when preparing the reviewed release.

The OS publisher reads its support manifest from the actual signed image. With `--support-dir`, the atomic S3 backend publishes the matching immutable support objects before the OS feed. Without that option the objects must already be publicly downloadable. The publisher verifies the full objects before updating the feed. Publishing an OS without its exact available support assets fails.

At this integration stage the support objects are staged locally. Publication and a fresh-device rehearsal remain required before a release. The Missions trial proves the interaction on a preprovisioned Moto G Play 2024, not a fresh online asset download or Moto G Pure hardware qualification.

## Diagnostics

Normal builds omit the temporary per-turn timing output. `agent/phone-timing` enables the content-free timing events for targeted comparisons. It records source surface and stage times without recording speech or response text.
