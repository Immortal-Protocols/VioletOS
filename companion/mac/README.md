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

On the Agent tab, pair your phone while Violet downloads the local voice and conversation models automatically. **Details** shows download progress. Chat becomes available once the models are running. The bundled Codex harness sends inference to the on-device model for conversation, tool calls, and app builds by default. To use a ChatGPT model, click **Sign in with ChatGPT…** on the slow-build suggestion or **Sign in with ChatGPT…** in **Advanced Options**. The companion starts sign-in using Codex CLI and opens the browser so you can complete it. Click **Restart sign-in…** to start over. Violet Agent starts Rose and the builder when sign-in completes. The companion keeps its Codex configuration and sign-in in `~/Library/Application Support/Violet Agent/Codex` and shares them across its phone profiles. Rose requires GPT 6.1 Terra Fast on the signed-in account.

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

Violet Shield is off until it is turned on in the phone's Settings › Phone Link. The phone says so in its hello (`"shield"`) and in a `shield` message when it changes; until then the Mac loads no model, runs no Shield timer, ignores `0x31` records, and writes neither `shield-status.json` nor `shield-verdicts.jsonl`. The emulator's Sentinel reaching `sentinel.violet` through the relay turns it on too (the emulator connects only when its own Settings has it on). The **Violet Shield** tab shows the Sentinel link and model verdicts. Signed warnings appear in the Shield badge on VioletOS Home. The Mac serves the emulator's Sentinel and TCP relay. Build with the Shield model assets in `build/shield` to enable AI scoring. Built-in checks can still warn when the model is unavailable. Use the same checkout and `VIOLET_SHIELD_KEY` (if set) for the VioletOS image and Mac companion so they share the pinned public key. A Moto paired with this Mac sends Shield telemetry over its encrypted Agent connection, including when Violet Relay on an iPhone provides Phone Internet. The Shield window builder and its tier-0 rule (`ShieldWindows.swift`) have host tests in `Tests/ShieldRelayEvidence.swift` and `Tests/ShieldTier0.swift`; `make test-unit` runs them on macOS (`Tests/shield_host.sh`).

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

**Local chat.** Rose answers turns that are only conversation (greetings, small talk, jokes, explanations) with a local model on this Mac, about 0.3 s to her first sound instead of about 3 s: [local_chat.py](violet_rose/local_chat.py) runs `mlx-community/Qwen3.5-35B-A3B-4bit` (`VIOLET_ROSE_LOCAL_BRAIN` names another) on Rose's own GPU runtime. Before it speaks, the model picks a route; anything that needs a tool, a build or task, the phone, current facts, her memory, or her name and voice goes to her Codex conversation (Terra Fast) as before, with a note of what was said locally. When the model is not on the Mac, Rose downloads it herself on first start (about 19 GB into the Hugging Face cache, resuming a partial download; not when the disk has under 30 GB free); `setup.sh` fetches it too (`setup.sh --no-local-chat` skips it). Until it has downloaded and loaded (about 10 s once here), and with `VIOLET_ROSE_LOCAL_CHAT=0` in the app's environment, every turn goes to Codex.

**Logs and timings** are in `~/Library/Application Support/Violet Agent`: `agent.log`, `status.json` and `timings.jsonl` (request, install and first open, in seconds).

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
