# Phone and Mac voice

Standard AArch64 builds for Moto G Play 2024 and Moto G Pure include both Phone and Mac in Violet Agent. A Mac pairing adds a route. It does not remove the Phone route or its ChatGPT sign-in and model picker. An existing paired phone keeps Mac selected on its first upgrade. An unpaired phone starts in Phone. Each route keeps its existing conversation and draft. Changing the ChatGPT model keeps the Phone conversation.

The tested controls use a side-key tap to start or end live voice. Holding the side key ends voice and sleeps the screen. The first tap while asleep only wakes. The held microphones in Home, Agent and the Talk island record a single request and send it on release. The Phone chat waveform starts or stops live voice. Mac retains its existing voice session.

Phone live voice runs Silero speech detection, Smart Turn v3 turn detection, TinyASR recognition and Phonon 31M. Settings → Violet → Voice selects Bryony (default), Zoey, Spencer or Easton. The phone uses the selection for its next reply and sends it to a paired Mac running a compatible version of Violet. Phone live voice closes the microphone while transcribing and replying, then reopens it after the speaker queue drains. Speech can start from the first complete sentence and play while subsequent audio is generated. Phone replies also drive the Talk island captions outside Agent. Natural interruption during replies and acoustic echo cancellation for Phone voice remain future work.

Normal handset builds select these features without the historical `VIOLET_CHATGPT_TRIAL`, `VIOLET_PHONE_VOICE` or `VIOLET_PHONE_LIVE` settings. The build sets the old internal names consistently for existing runtime gates and compiler caching. QEMU and 32-bit test images retain their existing selection. Pure uses the same features, but the latest live hardware trial was on Moto G Play 2024.

## Support assets

The factory installer preinstalls the sign-in browser, voice pack, Native Tools and SDK into the sealed persistent app store. Both Violet slots share this one installed copy. The phone never fetches these packages at startup, sign-in or first use.

`image/agent-support.json` is embedded in the signed OS. It pins each role to a package ID, exact length, full hash and sealed metadata hash. The browser trust pin is derived from that same manifest. The Runtime mounts the selected versions under the existing stable role paths, such as `/apps/agent-zoey` and `/apps/violet-auth`.

Immutable versioned IDs let a prior OS select its existing support bytes during rollback. An ordinary OS update with unchanged support reuses the installed packages and carries no model payload. Changed-model delivery through Settings is deferred. The installer can stage different versions locally without deleting the prior ones, but this does not claim a shipped changed-model OTA flow.

The voice pack contains Silero, Smart Turn, TinyASR and Phonon with four voice embeddings. Its read-only model files do not occupy the boot image. The four-voice build needs its matching voice bundle staged on existing phones. Older Zoey-only bundles remain available to earlier OS slots but do not satisfy this manifest. New factory setup installs the complete canonical voice pack. It requires no later model transfer.

Factory preparation uses the local kit's files through the existing sealed USB installer. It checks actual installed metadata, installs missing versions only, and retains earlier IDs. An interrupted transfer can resume without repeating completed packages. No account, pairing, chat or app-save data belongs in the kit.

Moto G Pure requires the normal expanded userdata-backed app store, since its old boot-slot-only app extent cannot hold these assets. Its source enables the same Phone/Mac features, but the latest physical live-voice trial was on Moto G Play 2024.

## Release preparation

No model binaries or machine-specific artifact paths are committed. `image/phone-voice-files.json` records model lengths and hashes. `image/phone-voice-notices.txt` and `image/phone-voice-licenses/` carry the redistribution notices.

`tools/prepare_phone_voice.py` prepares the complete pinned voice bundle from explicit local model inputs. `tools/agent_support.py stage` stages the browser, voice, qualified Native Tools and SDK bundles into local content-addressed files. Their manifest must match the signed OS. `tools/agent_release.py` packages those files with the signed OS for the factory installer. It authenticates against the OS's embedded manifest, without an external asset service.

A release preparer can stage the four local `.vbdl` files with:

```sh
python3 tools/agent_support.py stage --browser browser.vbdl --voice voice.vbdl \
  --tools native-tools.vbdl --sdk violet-sdk.vbdl --out local-support \
  --expected image/agent-support.json
python3 tools/agent_release.py --os signed.vota --kit local-support --out factory.vkit
```

Pass `factory.vkit` as the factory setup release bundle. Both commands operate on
local files; the inner signed OS remains authoritative. `--include` without values
creates an OS-only kit without reading model payloads, for an unchanged installed
support set. The normal signed `.vota` also remains an OS-only update artifact.
The current four support packages total about 950 MiB, stored once rather than in
each boot slot. Factory transfer time still depends on USB throughput.

The Missions trial proves the interaction on a preprovisioned Moto G Play 2024. Host tests additionally cover offline factory provisioning, installed-version reuse, interrupted transfers and selecting retained support across simulated slot changes. A new physical factory rehearsal and Moto G Pure live-voice qualification have not been performed in this task.

## Diagnostics

Normal builds omit the temporary per-turn timing output. `agent/phone-timing` enables content-free timing events for targeted comparisons. It records source surface and stage times without recording speech or response text.
