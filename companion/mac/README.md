# Violet Agent for macOS

The Mac half of the VioletOS voice agent. **The agent is Rose**, RoseOS's voice agent, brought over whole: her listener and speaker, her Codex conversation with its barge-in, holds and heard-text record, her tasks and their announcements, her name and voices, her transcripts, and her life and journal. Choose **Pair my phone**: either this Mac shows a one-time code and the phone reads it (**Scan the Mac's code** in Agent on the phone), or you show the phone's code to this Mac's camera. Then talk: the phone streams its microphone here, Rose hears it, answers and speaks on the phone. Ask for an app and she first searches GitHub for public repositories with the `violetos` topic, the main place apps come from; when one fits, the builder fetches it (the `get_github_app` tool, [GitHubApps.swift](VioletAgent/GitHubApps.swift)), builds it and installs it on the phone. When nothing fits ("Make me a simple scorekeeper") she starts a build task: Codex writes it, builds it in the app workspace and installs it on the phone, where it stays after a restart, and she tells you when it is ready.

```sh
cd companion/mac
xcodegen generate
open VioletAgent.xcodeproj          # build and run in Xcode, or:
xcodebuild -scheme VioletAgent -configuration Release -derivedDataPath ../../build/mac-agent -allowProvisioningUpdates build
cp -R "../../build/mac-agent/Build/Products/Release/Violet Agent.app" ~/Applications/   # launch it from Finder
```

Choose **Set up GitHub** to publish and share your app’s source code. While GitHub is signed out, a gold-outlined card appears above the conversation when you scroll past the setup carousel. GitHub is also available in **Advanced Options** and **Violet Agent → Settings**. Finish GitHub sign-in in Terminal. Violet Agent bundles GitHub CLI 2.106.0 and shares the publishing account with Rose.

Chariot account controls appear in Settings for shared-host trials. Sign-in opens Chariot’s browser approval page. The build bundles Chariot 0.1.22 for each selected Mac architecture and checks the release archive’s pinned SHA-256. The companion installs it in Application Support. Updates check the official GitHub release digest and run the candidate’s version command before activating it.

For a shared-host trial, launch the companion with the test agent UUID in `VIOLET_TRIAL_AGENT`, the source repository (`owner/repo`) in `VIOLET_TRIAL_REPOSITORY`, the app ID in `VIOLET_TRIAL_APP` and the agent’s Linux architecture (`aarch64` or `x86_64`) in `VIOLET_TRIAL_ARCH`. The companion checks that the signed-in account owns the selected agent and prepares a dedicated workspace for this app. Changing Chariot accounts ends the grant. Reopen the companion with the new account’s test target to start another trial. See the [shared Chariot trial](../../tools/chariot-host/README.md) for provisioning, build prerequisites, isolation and wake behavior.

On the Agent tab, pair your phone while Violet downloads the local voice and conversation models automatically. **Details** shows download progress. Chat becomes available once the models are running. The bundled Codex harness sends inference to the on-device model for conversation, tool calls, and app builds by default. To use a ChatGPT model, open **Advanced Options**, install the system Codex CLI 0.167.1 or later and Node (`brew install node`), then choose **Sign in with ChatGPT…** in the companion and finish `codex login` in Terminal. Click **Restart sign-in…** to start over. Violet Agent starts Rose and the builder when sign-in completes. The companion keeps its Codex configuration and sign-in in `~/Library/Application Support/Violet Agent/Codex` and shares them across its phone profiles. Rose requires GPT 6.1 Terra Fast on the signed-in account.

Set up Rose's Python environment and voice models with `companion/mac/violet_rose/setup.sh`. It creates `build/rose-env`. Set `ROSE_ENV` to use a different environment. The app builder uses the build tools of this checkout, which `make moto` uses to build the handset image. macOS asks for camera access if you scan a pairing code with the Mac.

## Rose

[roseos](roseos) is Rose from RoseOS, unchanged, in RoseOS's own folder layout; [ROSE_VERSION](roseos/ROSE_VERSION) names the commit. `python3 tools/sync_rose.py` brings a newer Rose (`--rev`, `--rose` for another checkout). Violet's parts live beside her in [violet_rose](violet_rose) and never edit her files:

| | |
| --- | --- |
| [host.py](violet_rose/host.py) | runs Rose's own server (`rose.app.Server`: listener, speaker, the Codex conductor, tasks, identity, transcripts, life) for the phone, and serves her dashboard and HTTP API on 127.0.0.1 |
| [transport.py](violet_rose/transport.py) | Rose's audio transport with the phone at the far end: its microphone in, her speech to its player, the player's reports back |
| [share.py](violet_rose/share.py) | `share_app`: publishes Python or Rust client sources and the app’s backend as a public GitHub repository with the `violetos` topic, through the Mac's `gh` sign-in |
| [conductor.py](violet_rose/conductor.py) | her Codex conductor plus VioletOS's app tools (`build_app` as one of her tasks, `open_app`, `list_apps`, `remove_app`, `share_app`); it withholds the tools whose far end is Rose Agent on Android, and keeps her to one app task at a time |
| [phone.py](violet_rose/phone.py) | the VioletOS phone as Rose's phone: her vision sessions (`phone_task`, her life's app work) see it by screenshots and work it by touch, and `look_at_screen` sees it; on the screen you see, since VioletOS has no hidden workspace |
| [RoseAgent.swift](VioletAgent/RoseAgent.swift) | starts the host and carries its frames: audio, her bus events, her calls and builds |

On startup, the Agent tab restores up to 200 recent transcript entries from the same profile. The local Codex harness uses up to 12 recent entries as context for the next conversation.

She keeps her state in the profile's `rose` folder: `identity.json` (her name and voice), `rosie-life/` (her life and journal), `transcripts/`. Her name starts as the one this app already used (Violet until you rename her: **Rename…** in the window, `--name`, or just ask). Interrupting works as in RoseOS: tap the circle on the phone, say "wait", or talk over her. `rose.log` in the support folder is her log.

## Connect the emulator on this Mac

Build the companion and run `make emulator` from the same checkout. In the emulator, open **Violet Agent** and click **Connect to this Mac**. The companion and emulator use the existing encrypted Agent pairing over a relay bound to Mac loopback. Each companion profile keeps one pairing. Use `VIOLET_AGENT_PROFILE=emulator` to keep your handset pairing in a separate profile.

Violet Shield is off until it is turned on in the phone's Settings › Phone Link. The phone says so in its hello (`"shield"`) and in a `shield` message when it changes; until then the Mac loads no model, runs no Shield timer, ignores `0x31` records, and writes neither `shield-status.json` nor `shield-verdicts.jsonl`. The emulator's Sentinel reaching `sentinel.violet` through the relay turns it on too (the emulator connects only when its own Settings has it on). The **Violet Shield** tab shows the Sentinel link and model verdicts. Signed warnings appear in the Shield badge on VioletOS Home. The Mac serves the emulator's Sentinel and TCP relay. Build with the Shield model assets in `build/shield` to enable AI scoring. Built-in checks can still warn when the model is unavailable. Use the same checkout and `VIOLET_SHIELD_KEY` (if set) for the VioletOS image and Mac companion so they share the pinned public key. A Moto paired with this Mac sends Shield telemetry over its encrypted Agent connection, including when Violet Relay on an iPhone provides Phone Internet. The Shield window builder and its tier-0 rule (`ShieldWindows.swift`) have host tests in `Tests/ShieldRelayEvidence.swift` and `Tests/ShieldTier0.swift`; `make test-unit` runs them on macOS (`Tests/shield_host.sh`). The same script runs `Tests/BuildOutputTest.swift`: only files in the workspace's `target` directory, links resolved, are installed.

For paired Agent telemetry, Sentinel polls the active TCP proxy over an authenticated SOCKS connection to `shield-flows.violet:7001`. The Mac and iPhone relays return the connecting peer’s targets, byte counts and flow ages. Sentinel forwards each snapshot with its boot-relative sampling time over the encrypted Agent session. The Mac matches it against kernel timestamps and writes the observer name to `shield-status.json` as `flow_observer`. Direct Wi-Fi, older relays and expired observations leave the cross-check unknown. A partial snapshot can corroborate a listed connection. Only a complete snapshot can establish a missing one.

## How it fits together

| Piece | Where |
| --- | --- |
| Pairing, keys and the encrypted link | [Secure.swift](VioletAgent/Secure.swift), [PhoneLink.swift](VioletAgent/PhoneLink.swift), [docs/agent-protocol.md](../../docs/agent-protocol.md) |
| The relay connection (the Chariot service or a local relay) | [Relay.swift](VioletAgent/Relay.swift), [tools/chariot-relay](../../tools/chariot-relay) |
| Identity and paired phones, in the login Keychain | [Store.swift](VioletAgent/Store.swift) |
| The agent: Rose | [RoseAgent.swift](VioletAgent/RoseAgent.swift), [violet_rose](violet_rose), [roseos](roseos) |
| The builder (`codex app-server`, sandboxed to the workspace) | [Codex.swift](VioletAgent/Codex.swift) |
| Rose's calls and builds, installs and timings | [AgentModel.swift](VioletAgent/AgentModel.swift) |
| The camera scanner, and the code this Mac shows | [Scanner.swift](VioletAgent/Scanner.swift), `PairSheet` in [VioletAgentApp.swift](VioletAgent/VioletAgentApp.swift) |
| The direct UDP path (STUN, hole punching, ordered delivery) | [Direct.swift](VioletAgent/Direct.swift) |

**Builds are Rose's tasks.** When you ask for an app she calls `build_app`, which starts one of her tasks and returns at once, so she keeps talking with you. This app's builder (a Codex thread in the workspace) carries it out and reports each step into the task; `list_tasks`, `update_task` and `cancel_task` work on it as on any of her tasks, and she announces the result when nobody is talking. `list_apps` and `remove_app` let you free the phone's app space by voice; she removes only apps you agreed to remove.

**Sharing apps.** Ask Rose to publish a named app to GitHub. She uses the publishing account in Settings and tags the public repository `violetos`. The repository has the Python or Rust client at its root. A full-stack app also includes `server/` and build instructions. To install it for another user, the companion fetches the source and the builder deploys the server to that user's Chariot before building the client with `VIOLET_APP_BASE_URL`. Sharing again updates the published source files.

**Rose’s instructions.** Open Settings to edit speaking style, follow-up behavior, and app search and building guidance, including before sign-in. The local voice and Codex conversation share the style and follow-up preferences. When Rose is running, the conductor also supplies the full effective Codex instructions, read-only permission rules, and active tools. Save applies the edit to the next conversation. Restore defaults clears the profile override.

The builder works in `build/agent-workspace` ([tools/agent_build.py](../../tools/agent_build.py)): the recipe in [AGENTS.md](../../tools/agent-workspace/AGENTS.md), a working Rust example (`apps/example`), a working Python example (`python/tally`) and `./build NAME`. Rust builds run offline from a warm cache. Python apps use the [violet module](../../apps/lib/python/violet.py) (screen, touch, the Go fonts, sound, saved state and verified HTTPS); `./build` runs them once against a fake screen with taps across it, so errors show up before the install. The builder runs with the `workspace-write` sandbox and no approvals, and installs only through the `install_app` tool this app provides. Native apps build for AArch64, the phone's default; set `VIOLET_ARCH=aarch32` in the app's environment for the 32-bit system. The companion installs Python with the first Python app on phones that lack it, and upgrades older runtimes when installing an app that requests network access (`build/python-package-https-v1-aarch64.vgz`, or `build/python-package-https-v1-aarch32.vgz` on 32-bit, about 6 MB, made by [tools/build_python_package.py](../../tools/build_python_package.py) when missing).

**Direct path.** Once the phone is online the two look for a direct UDP path and use it when they find one; the window says *Direct path to the phone* or *Through the relay*. On a network that blocks UDP, or behind two strict NATs, everything keeps going through the relay. macOS must allow Violet Agent on the local network (System Settings → Privacy & Security → Local Network): without it the Mac reaches the phone only by its public address, which most home routers don't loop back, and every session stays on the relay. Details in [docs/agent-protocol.md](../../docs/agent-protocol.md#direct-path).

**Local chat.** A fresh companion downloads Inkling 2 Mini, its DFlash2 drafter (`incoai/Inkling-2-Mini-DFlash2`, about 1 GB, a pinned revision) and the voice models. Set `VIOLET_USE_QWEN=1` to select the previous Qwen/Codex stack. An explicit `VIOLET_ROSE_LOCAL_BRAIN` also selects that stack.

**Inkling lanes.** One nanoattention server answers one request at a time, so the app runs two: a voice lane for Rose (`VIOLET_NANO_PORT`, 8080) and a build lane for the local app builder (`VIOLET_NANO_BUILD_PORT`, 8081), and the conversation never waits on a build (the lanes still share the GPU, so replies are slower while an app is being written). Each server's worker holds about 22 GB, so a Mac with less than 64 GB of memory runs one shared lane and the conversation waits while an app is built; `VIOLET_INKLING_LANES=1` or `2` overrides. A port held by something else is replaced by a free one; our own server already answering on a port is reused. A server the app started stops with the app, even after a crash or force quit (`--exit-with-parent`). If a lane or the builder exits later, its builds end with the reason and it is restarted: the build side alone while the conversation goes on, the whole stack when the voice lane is gone; a second exit within two minutes is not restarted (the window shows the reason; the conversation goes on without the builder, or **Retry startup** brings the voice lane back). `violet_rose/inkling_launch.py` is the one place with the launch flags: three loop passes (two give degenerate output) and the drafter (90-180 tokens a second, about 17 without it). The app starts each lane with it, and so can you: `build/rose-env/bin/python companion/mac/violet_rose/inkling_launch.py --port 8080` (`--print` shows the command). It refuses to start without the checkpoint and drafter receipts that model setup writes (`.violet-inkling-snapshot`, `.violet-dflash-snapshot` in `build/rose-env`; `VIOLET_INKLING_SNAPSHOT` and `VIOLET_DFLASH_SNAPSHOT` override), and an environment set up before the drafter was added downloads it at the next launch. Requests may set `reasoning_effort` (`none` to `high`) and `prefill_text` (`violet_builder/nano_server.py`). A reply's `content` never carries thinking, control tokens or a tool call the server did not accept (one for a tool that was not offered, or cut by the token limit): that turn has empty `content` and no `tool_calls`.

After the lanes start, the app sends each a short test request and writes tokens a second and the drafter's acceptance to `agent.log` (`inkling canary …`) and to `status.json` (`inkling`). Rose starts as soon as the voice lane has answered its first request (or after 30 s); the measurements run beside her. A lane that does not answer, answers with nothing, runs without its drafter, or is below 40 tokens a second with under 30% of the drafter's tokens kept shows a warning in the window and in `inkling_warning`. Below 40 tokens a second with a working drafter is a busy Mac: it is recorded (`slow`) without a warning.

Rose's build tasks go to `violet_builder/server.py` on the build lane: progress (phase, attempt and a sentence) reaches Rose and the phone's state, **update** and **cancel** reach the running build, and the build ends only after the phone has answered the install. A second build waits for the first.

**How the local builder builds.** A vague ask ("build a solitaire app") goes through stages in one conversation with the model ([harness.py](violet_builder/harness.py)): a brief of what the app must do, a design for games, the code, the app's own tests, then checks and repairs. [probe.py](violet_builder/probe.py) runs each version on a fake screen with no network, taps what it drew, and reports a crash, a screen that never changes, and anything drawn off the screen or over the header; a final review turn asks which of the brief's behaviours are missing, and an app missing most of them is rewritten once, then reported as failed. An ask that spells the app out, and every Rust app, is written in one turn as before. A build or change that fails leaves the previous app in place. A change asked for while the phone installs is made and installed again; a change asked for after the build finished ("make the cards bigger") edits that app as a new task. Each build's whole exchange is saved in the workspace at `target/tmp/build-NAME.json`. The workspace needs `pylib/violet_font.bin` for exact screen comparison; without it the probe compares the drawn text.

**Logs and timings** are in `~/Library/Application Support/Violet Agent`: `agent.log`, `status.json` and `timings.jsonl` (request, install and first open, in seconds). The Inkling servers write `nano-voice.log` and `nano-build.log` there (a server that exits while starting is reported at once, with the end of its log), and the local builder writes `builder.log`.

**Shield training data.** The Mac companion appends each new verdict to `shield-verdicts.jsonl` in its Application Support profile directory. The file includes the canonical telemetry window and, for AI verdicts, the model input, side features, and class probabilities. Verdicts are predictions. Human labels remain in `shield-feedback.jsonl` and reference the verdict ID. Both files are local to the Mac.

## Testing without a person

| Flag | |
| --- | --- |
| `--pair CODE` | pair with the code a phone printed (`agent: pairing code …` in its log) instead of the camera |
| `--show-code` | show this Mac's code at once; it is also written to `pairing-code.txt` and `pairing-code.png` in the support folder until a phone pairs |
| `--relay URL` | the relay this Mac's own code names (else `VIOLET_AGENT_RELAY`, else `https://relay.chariots.sh`) |
| `--no-direct` | keep to the relay (`VIOLET_AGENT_STUN=off` does too; `VIOLET_AGENT_STUN=HOST:PORT` names another STUN server) |
| `--wait-direct` | with `--install`, install once the direct path is open (or after 20 s) |
| `--say TEXT` | send a typed request once the phone is online; repeat it for more, `--say-gap SECONDS` apart (10 by default), e.g. to ask questions during a build |
| `--say-after-install TEXT` | a typed turn once an app (not Python) is installed (tests) |
| `--install NAME=PATH` | install a built program once online (repeatable; a Python script installs Python first if the phone lacks it) |
| `--record-mic` | keep the phone's microphone stream as `mic.wav` |
| `--no-speech` | no agent at all (Rose is not started) |
| `--name NAME` | the agent's name, for a new Rose profile |
| `--unpair`, `--unpair-remote` | forget the phone here, or tell the phone too |

`VIOLET_AGENT_PROFILE=test` keeps a separate identity; `make test-agent` uses it to pair with the phone in QEMU through a local relay, install a program, restart the phone, check the program is still there and runs, and unpair. `make test-rose` runs Rose too: a typed request for a Python app becomes her build task, the app is installed on the phone in QEMU, she answers a question during the build and announces the result, each reply heard in full. `violet_rose/test_transport.py` checks the transport and `violet_rose/test_phone.py` Rose's vision session on a fake VioletOS phone, without Rose's server or a device (run them with `build/rose-env/bin/python`).

## Locomo Music

1. Build and open Violet Agent on an Apple-silicon Mac with macOS 15 or later. Click **+** next to the tabs, then **Set Up Locomo Music**. The companion downloads and verifies the [signed Locomo Music 0.1.14 release](https://github.com/wonderdawg/locomo-music-releases/releases/tag/v0.1.14), installs it in your Applications folder, and opens it to prepare its local models. Setup uses Homebrew to install ffmpeg if needed. The model download is about 10.9 GB and Locomo requires 16 GB free.
2. When setup finishes, the **Locomo Music** tab appears and stays enabled for that companion profile. Click **Enable One-Tap Generation…** and grant Violet Agent Accessibility access in System Settings if you want the companion to press Locomo’s controls automatically.
3. On a Moto running the updated VioletOS Agent and Music apps, connect the phone to Wi-Fi and pair **Violet Agent** with the Mac using the QR flow above. For QEMU, run `make emulator` from the same checkout, then open **Violet Agent → Connect to this Mac**. Launch the Mac companion with `VIOLET_AGENT_PROFILE=emulator` if you want to keep a separate handset pairing.
4. Return to Home and open **Locomo Music**. In **Generate**, choose a station and song length, then make one song or start an automatic run. **Overnight** arms Locomo's own batch when the Mac is on power and idle. The first finished track plays on arrival. The rest of an automatic run appears in the Mac library as Locomo finishes it.
5. In **Library**, search song titles or stations, browse **Favorites** or **Mac Library**, or choose **Cloud Songs** for the streamed Glass Orchard album. Tap a track to play it. **Refresh** fetches the latest page from the Mac.

Phone selections for song length and automatic song count update the corresponding Locomo preferences on the Mac. If the companion asks for a Mac-side click, apply those selections in Locomo Settings and start the chosen station. For a single song, click **Stop** once generation starts. The adapter reads the 0.1.14 library in read-only mode and sends audio over Agent's existing encrypted connection. **Remove Plugin** removes the tab and disables requests from the paired device. The Mac app, downloaded models, and songs stay on disk.

The smoke test uses a separate pairing and disposable QEMU disk. Build the Mac companion in Debug under `build/mac-agent` and run these commands from the repo root with Locomo ready.

```sh
make test-locomo LOCOMO_APP="/Applications/Locomo Music.app"
```
