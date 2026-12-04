# Violet Agent for macOS

The Mac companion for VioletOS. Choose **Pair my phone**: either this Mac shows a one-time code and the phone reads it (**Scan the Mac's code** in Agent on the phone), or you show the phone's code to this Mac's camera. Then talk: the phone streams its microphone here, Violet hears it, answers, and speaks on the phone. Ask for an app and Violet first searches GitHub for public repositories with the `violetos` topic (`get_github_app`, [GitHubApps.swift](VioletAgent/GitHubApps.swift)), builds it and installs it on the phone. When nothing fits ("Make me a simple scorekeeper"), Violet starts a build task, compiles it in the app workspace, installs it on the phone, and announces when it is ready.

```sh
cd companion/mac
xcodegen generate
open VioletAgent.xcodeproj          # build and run in Xcode, or:
xcodebuild -scheme VioletAgent -configuration Release -derivedDataPath ../../build/mac-agent -allowProvisioningUpdates build
cp -R "../../build/mac-agent/Build/Products/Release/Violet Agent.app" ~/Applications/   # launch it from Finder
```

Choose **Set up GitHub** to publish and share your app’s source code. While GitHub is signed out, a gold-outlined card appears above the conversation when you scroll past the setup carousel. GitHub is also available in **Advanced Options** and **Violet Agent → Settings**. Finish GitHub sign-in in Terminal. Violet Agent bundles GitHub CLI 2.106.0 and shares the publishing account with the voice server.

Pair a handset provisioned for Chariot publishing to publish a backend or see its usage in Settings. The handset authorizes each request over the encrypted pairing link. The builder writes `servers/NAME/worker.mjs` and receives the published revision and HTTPS URL. Reuse the same app key and record IDs on updates. See the [phone publishing protocol](../../docs/agent-protocol.md#chariot-publishing-over-the-paired-link).

## Voice & Inference Modes

Violet Agent supports three modes (configured in **Advanced Options**):

1. **Local Inkling (default):** Runs the local MLX voice server ([voice](voice)) with Inkling 2 Mini ([NanoServer.swift](VioletAgent/NanoServer.swift)) for all conversation, tools, screen inspection, and local app builds ([violet_builder](violet_builder)). No Codex CLI or ChatGPT account needed. Pass `--local-inkling` to force this mode even when signed into Codex.
2. **Local Inkling + Codex CLI:** Install Codex CLI 0.167.1 or later and Node (`brew install node`), then choose **Sign in with ChatGPT…** in **Advanced Options**. Inkling 2 Mini handles fast local conversation while Codex CLI (GPT 6.1 Terra Fast) handles complex turns, phone vision tasks, background journal, and app builds. Codex sign-in lives in `~/Library/Application Support/Violet Agent/Codex` and is shared across phone profiles.
3. **Bro (`pixel-voice`):** Switch **Voice Backend** to **Bro (Pixel Voice)** in **Advanced Options** to stream audio directly to `wss://127.0.0.1:9443/violet/voice` via [BroAgent.swift](VioletAgent/BroAgent.swift), bypassing the local Python voice server completely.

Set up the local voice environment (Silero VAD, Smart-Turn, Nemotron/Parakeet ASR, Phonon TTS) with `companion/mac/voice/setup.sh`. It creates `build/voice-env`. Set `VOICE_ENV` to use a different environment. macOS asks for camera access if you scan a pairing code with the Mac.

## Voice Server (`companion/mac/voice`)

| Piece | Role |
| --- | --- |
| [host.py](voice/violet_voice/host.py) | Direct voice server entrypoint: wires MLX runtime, VAD/ASR listener, Phonon TTS speaker, phone proxy, journal, and conductor over stdin/stdout frames |
| [transport.py](voice/violet_voice/transport.py) | Audio transport between Violet Agent's framed link and the local speech pipeline |
| [conductor.py](voice/violet_voice/conductor.py) | Conversation conductor with VioletOS tools (`find_apps`, `build_app`, `open_app`, `list_apps`, `remove_app`, `share_app`), local Inkling routing, and single-app task guard |
| [local_inkling.py](voice/violet_voice/local_inkling.py) | Inkling 2 Mini chat, tool execution, and multimodal screen inspection client over NanoServer |
| [phone.py](voice/violet_voice/phone.py) | VioletOS phone proxy and screenshot/touch `VisionSession` |
| [codex-bridge](voice/codex-bridge) | Minimal Node.js stdio bridge to `codex app-server` for Codex CLI mode and journal research |
| [scripts](scripts) | Standalone non-voice helpers: `companion_accounts.py`, `publishing_account.py`, `github_source.py`, and `share.py` |

On startup, the Agent tab restores up to 200 recent transcript entries from the profile. Voice server state lives in the profile's `voice` folder: `identity.json` (name and voice), `journal/` (diary and memory), `transcripts/`, and `violet-instructions.json`. The default assistant name is **Violet** (rename anytime via **Rename…**, `--name`, or by asking). Interrupting works by tapping the circle on the phone, saying "wait", or talking over Violet. `voice.log` in the support folder is the voice server log.

## Connect the emulator on this Mac

Build the companion and run `make emulator` from the same checkout. In the emulator, open **Violet Agent** and click **Connect to this Mac**. The companion and emulator use the existing encrypted Agent pairing over a relay bound to Mac loopback. Each companion profile keeps one pairing. Use `VIOLET_AGENT_PROFILE=emulator` to keep your handset pairing in a separate profile.

Violet Shield is off until it is turned on in the phone's Settings › Phone Link. The phone says so in its hello (`"shield"`) and in a `shield` message when it changes; until then the Mac loads no model, runs no Shield timer, ignores `0x31` records, and writes neither `shield-status.json` nor `shield-verdicts.jsonl`. The emulator's Sentinel reaching `sentinel.violet` through the relay turns it on too (the emulator connects only when its own Settings has it on). The **Violet Shield** tab shows the Sentinel link and model verdicts. Signed warnings appear in the Shield badge on VioletOS Home. The Mac serves the emulator's Sentinel and TCP relay. Build with the Shield model assets in `build/shield` to enable AI scoring. Built-in checks can still warn when the model is unavailable. Use the same checkout and `VIOLET_SHIELD_KEY` (if set) for the VioletOS image and Mac companion so they share the pinned public key. A Moto paired with this Mac sends Shield telemetry over its encrypted Agent connection, including when Violet Relay on an iPhone provides Phone Internet. The Shield window builder and its tier-0 rule (`ShieldWindows.swift`) have host tests in `Tests/ShieldRelayEvidence.swift` and `Tests/ShieldTier0.swift`; `make test-unit` runs them on macOS (`Tests/shield_host.sh`).

For paired Agent telemetry, Sentinel polls the active TCP proxy over an authenticated SOCKS connection to `shield-flows.violet:7001`. The Mac and iPhone relays return the connecting peer’s targets, byte counts and flow ages. Sentinel forwards each snapshot with its boot-relative sampling time over the encrypted Agent session. The Mac matches it against kernel timestamps and writes the observer name to `shield-status.json` as `flow_observer`. Direct Wi-Fi, older relays and expired observations leave the cross-check unknown. A partial snapshot can corroborate a listed connection. Only a complete snapshot can establish a missing one.

## How it fits together

| Piece | Where |
| --- | --- |
| Pairing, keys and the encrypted link | [Secure.swift](VioletAgent/Secure.swift), [PhoneLink.swift](VioletAgent/PhoneLink.swift), [docs/agent-protocol.md](../../docs/agent-protocol.md) |
| The relay connection (the Chariot service or a local relay) | [Relay.swift](VioletAgent/Relay.swift), [tools/chariot-relay](../../tools/chariot-relay) |
| Identity and paired phones, in the login Keychain | [Store.swift](VioletAgent/Store.swift) |
| Voice backends (Local Inkling / Codex / Bro) | [VoiceAgent.swift](VioletAgent/VoiceAgent.swift), [BroAgent.swift](VioletAgent/BroAgent.swift), [NanoServer.swift](VioletAgent/NanoServer.swift), [voice](voice) |
| App builders (Local Inkling or Codex) | [LocalInklingBuilder.swift](VioletAgent/LocalInklingBuilder.swift), [violet_builder](violet_builder), [Codex.swift](VioletAgent/Codex.swift) |
| Orchestration, installs and timings | [AgentModel.swift](VioletAgent/AgentModel.swift) |
| The camera scanner, and the code this Mac shows | [Scanner.swift](VioletAgent/Scanner.swift), `PairSheet` in [VioletAgentApp.swift](VioletAgent/VioletAgentApp.swift) |
| The direct UDP path (STUN, hole punching, ordered delivery) | [Direct.swift](VioletAgent/Direct.swift) |

**Sharing apps.** Ask Violet to publish a named app to GitHub. It uses the publishing account in Settings and tags the public repository `violetos`. The repository has the Python or Rust client at its root. A full-stack app also includes `server/` and build instructions. To install it for another user, the companion fetches the source and the builder deploys the server to that user's Chariot before building the client with `VIOLET_APP_BASE_URL`. Sharing again updates the published source files.

**Violet’s instructions.** Open Settings to edit speaking style, follow-up behavior, and app search and building guidance, including before sign-in. Save applies the edit to the next conversation. Restore defaults clears the profile override.

The builder works in `build/agent-workspace` ([tools/agent_build.py](../../tools/agent_build.py)): the recipe in [AGENTS.md](../../tools/agent-workspace/AGENTS.md), a working Rust example (`apps/example`), a working Python example (`python/tally`) and `./build NAME`. Rust builds run offline from a warm cache. Python apps use the [violet module](../../apps/lib/python/violet.py) (screen, touch, the Go fonts, sound, saved state and verified HTTPS); `./build` runs them once against a fake screen with taps across it, so errors show up before the install. The builder runs with a workspace-write profile that denies the Chariot CLI directory and network access to shell tools, and installs only through the `install_app` tool this app provides. Native apps build for AArch64, the phone's default; set `VIOLET_ARCH=aarch32` in the app's environment for the 32-bit system. The companion installs Python with the first Python app on phones that lack it, and upgrades older runtimes when installing an app that requests network access (`build/python-package-https-v1-aarch64.vgz`, or `build/python-package-https-v1-aarch32.vgz` on 32-bit, about 6 MB, made by [tools/build_python_package.py](../../tools/build_python_package.py) when missing).

**Direct path.** Once the phone is online the two look for a direct UDP path and use it when they find one; the window says *Direct path to the phone* or *Through the relay*. Details in [docs/agent-protocol.md](../../docs/agent-protocol.md#direct-path).

**Logs and timings** are in `~/Library/Application Support/Violet Agent`: `agent.log`, `voice.log`, `status.json` and `timings.jsonl`.

## Testing without a person

| Flag | |
| --- | --- |
| `--pair CODE` | pair with the code a phone printed (`agent: pairing code …` in its log) instead of the camera |
| `--show-code` | show this Mac's code at once; it is also written to `pairing-code.txt` and `pairing-code.png` in the support folder until a phone pairs |
| `--relay URL` | the relay this Mac's own code names (else `VIOLET_AGENT_RELAY`, else `https://relay.chariots.sh`) |
| `--no-direct` | keep to the relay (`VIOLET_AGENT_STUN=off` does too; `VIOLET_AGENT_STUN=HOST:PORT` names another STUN server) |
| `--wait-direct` | with `--install`, install once the direct path is open (or after 20 s) |
| `--backend local\|bro` | choose the voice backend (`local` or `bro`) |
| `--local-inkling` | force 100%-local Inkling 2 Mini mode even if Codex CLI is signed in |
| `--say TEXT` | send a typed request once the phone is online; repeat it for more, `--say-gap SECONDS` apart (10 by default) |
| `--say-after-install TEXT` | a typed turn once an app (not Python) is installed (tests) |
| `--install NAME=PATH` | install a built program once online (repeatable; a Python script installs Python first if the phone lacks it) |
| `--record-mic` | keep the phone's microphone stream as `mic.wav` |
| `--no-speech` | no voice server at all |
| `--name NAME` | the agent's name, for a new profile |
| `--unpair`, `--unpair-remote` | forget the phone here, or tell the phone too |

`VIOLET_AGENT_PROFILE=test` keeps a separate identity; `make test-agent` pairs with the phone in QEMU through a local relay, installs a program, restarts the phone, checks the program is still there and runs, and unpairs. `make test-voice` runs the voice server end to end in QEMU. Host unit tests live in `companion/mac/scripts/test_*.py` and `companion/mac/voice/violet_voice/tests/test_*.py`.

## Original music for companion-built apps

On an Apple Silicon Mac, install [ACE-Step 1.5](https://github.com/ACE-Music/ACE-Step-1.5) with its macOS Python environment and Homebrew ffmpeg. Both builders use the same local model server. From the VioletOS checkout run:

```sh
companion/mac/scripts/start_builder_music.sh
```

The launcher uses `~/ACE-Step-1.5/.venv/bin/acestep-api`; set `ACESTEP_HOME` for another installation. It binds to `127.0.0.1:8001` and selects XL Turbo and the 1.7B 5 Hz language model with MLX. The first request loads the weights and may download missing checkpoints. Keep the service running while building apps that request music.

For example, ask either builder to “make a stargazing app with a Play button for an original celesta waltz.” Generation runs at build time with `thinking=true`. Codex can request a 10–20 second instrumental cue and Inkling generates a 10-second cue. Clips use stereo 48 kHz signed 16-bit PCM. Rust apps embed the clip with `include_bytes!`; the Python build replaces `@VIOLET_MUSIC_PCM@` inside `bytes.fromhex(...)` with the contents of the app's `music.pcm`. Both declare `audio-out` and can play the installed soundtrack offline.

## Locomo Music

1. Build and open Violet Agent on an Apple-silicon Mac with macOS 15 or later. Click **+** next to the tabs, then **Set Up Locomo Music**. The companion downloads and verifies the [signed Locomo Music 0.1.14 release](https://github.com/wonderdawg/locomo-music-releases/releases/tag/v0.1.14), installs it in your Applications folder, and opens it to prepare its local models. Setup uses Homebrew to install ffmpeg if needed. The model download is about 10.9 GB and Locomo requires 16 GB free.
2. When setup finishes, the **Locomo Music** tab appears and stays enabled for that companion profile. Click **Enable One-Tap Generation…** and grant Violet Agent Accessibility access in System Settings if you want the companion to press Locomo’s controls automatically.
3. On a Moto running the updated VioletOS Agent and Music apps, connect the phone to Wi-Fi and pair **Violet Agent** with the Mac using the QR flow above. For QEMU, run `make emulator` from the same checkout, then open **Violet Agent → Connect to this Mac**. Launch the Mac companion with `VIOLET_AGENT_PROFILE=emulator` if you want to keep a separate handset pairing.
4. Return to Home and open **Locomo Music**. In **Generate**, choose a station and song length, then make one song or start an automatic run. **Overnight** arms Locomo's own batch when the Mac is on power and idle. The first finished track plays on arrival. The rest of an automatic run appears in the Mac library as Locomo finishes it.
5. In **Library**, search song titles or stations, browse **Favorites** or **Mac Library**, or choose **Cloud Songs** for the streamed Glass Orchard album. Tap a track to play it. **Refresh** fetches the latest page from the Mac.

The smoke test uses a separate pairing and disposable QEMU disk. Build the Mac companion in Debug under `build/mac-agent` and run:

```sh
make test-locomo LOCOMO_APP="/Applications/Locomo Music.app"
```

## Metered Chariot publishing

The fulfillment station can use `services/usb-diagnostics/host/provision-publisher` as its handset adapter with the private Chariot station tool. Build the matching handset image and host USB tool first. Moto G Pure uses `build/moto-package` and supports `VIOLET_USB_PORT`. For Moto G Play 2024 set `VIOLET_PUBLISHER_BOARD=fogona` and build `build/sel4/fogona/fogona-host` per the board guide. Select a handset with `FOGONA_LOCATION` when several are connected. The adapter accepts the station JSON on stdin. The handset verifies the stored code and waits for the storage commit before acknowledging the write. Flash each phone with the common image before provisioning its individual code.

In **Settings → Chariot**, sign in with the managed CLI. First pairing with a provisioned phone can claim an unused workspace for the signed-in publisher. Under **App publishing**, link again using the paired phone, or scan/type the paper recovery code. Relinking replaces the previous companion grant. Both codes remain reusable. A failed exchange can be retried with the same code. The companion keeps the publishing grant and pending request identity in the login Keychain under the signed-in publisher's identity.

To publish an existing ES module, enter its stable backend app key and choose **Publish JavaScript module**. The result is the app's HTTPS URL. The companion remembers the returned app revision. On a replacement Mac or after an edit elsewhere, supply the known current revision explicitly. A conflict leaves the deployment untouched. The existing deploy tool also accepts a prepared `servers/NAME/worker.mjs`. Python server projects retain their existing deployment flow.

Chariot forwards visitors to the published handler. Each app decides which routes are public and how to authenticate visitors on protected routes. A VioletOS app can call a public route with its existing HTTPS client:

```python
import violet
origin = "https://<published-label>.apps.chariots.sh"
status, data = violet.https_request("GET", origin + "/items")
```

Rust apps use `violet::http::get` or `violet::http::request`. Keep publisher credentials in the companion. For a read-only production smoke test, send an ordinary GET to the [public Chariot checkpoint](https://af5e6395ec133947d0faa3e4dcbe1b6418725f119.apps.chariots.sh/checkpoint) and check for HTTP 200 and a checkpoint status of `Verified`.
