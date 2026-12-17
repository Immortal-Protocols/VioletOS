# RFC: Multi-Phone, Multi-User Support in the macOS Companion App

**Status:** Draft RFC  
**Scope:** `companion/mac/` (`Violet Agent.app`, `violet_rose/`) — no phone-side or relay protocol changes required.  
**Target scenario:** Multiple people in a trusted group (household, family, or small team) connecting their VioletOS phones to one physical Mac through the existing `Violet Agent.app`, with privacy and discretion by default.

## Motivation

Today, `Violet Agent.app` assumes a 1:1 relationship between one Mac and one paired phone. Supporting multiple users on a single Mac currently requires launching separate app instances with `VIOLET_AGENT_PROFILE=...`, which breaks down in practice:

- **Duplicate GPU memory:** Each instance loads its own copy of the ~21–22 GB local model stack (Qwen3.5-35B-A3B ~19 GB, Parakeet 0.6B, Nemotron 0.6B, Smart-Turn, Phonon 31M, plus CoreML EmbeddingGemma 2 for Violet Shield). Even two instances exhaust unified memory on typical Apple Silicon Macs.
- **Shared resource collisions:** Multiple instances fight over `build/local-companion/listener.lock`, `build/agent-workspace`, `Locomo Music.app` Accessibility automation, and `Publisher`'s Chariot workspace state.
- **No discretion on the Mac screen:** The app opens directly onto a live conversation transcript, heard-text partials, and phone screen mirroring—inappropriate when other people's phones are paired to the same machine.

### What already works without protocol changes

The wire protocol ([agent-protocol.md](agent-protocol.md)) and storage layer were designed cleanly enough that **no phone-side or relay changes are needed**:

- **Isolated relay rooms:** Every session room is `hex(SHA-256("violet-agent room" || phone_key || mac_key))[0..32]`. One Mac Ed25519 identity naturally gets a distinct, authenticated room per paired phone.
- **Independent direct UDP paths:** Each `PhoneLink` allocates an ephemeral UDP socket and fresh random `direct` HMAC key in `DirectPath`, so multiple links punch NATs and exchange records concurrently without colliding.
- **Multi-phone storage scaffolding:** `Store.swift` already models `Saved.phones: [PairedPhone]` and `phonesWithFirstApp: Set<String>?`, `AgentModel.swift` already keys `apps-cache-<key>.json` and `python-sent.json` by phone public key, and `AppModelService` (`AppModel.swift`) already tags queued requests with `Pending.phone`.

### Audit of current single-phone assumptions

| Area | Current limitation | Where |
| --- | --- | --- |
| **Pairing & store** | `.paired` overwrites `saved.phones = [p]`; `unpair()` wipes `saved.phones = []`; init loads only `saved.phones.first`. Calling `pair()` or `invite()` calls `stop()` on the active `PhoneLink`. | `Store.swift`, `PhoneLink.swift`, `AgentModel.swift` |
| **Connection & RPC state** | One `link: PhoneLink!`, one `online`/`directPath`/`phoneArch`/`phonePython`/`phoneMulaw`, and single global `installs`, `appLists`, `removals`, `opens`, `phoneCalls`, `phoneApps`, and mirror state. | `AgentModel.swift` |
| **Local emulator** | `inviteEmulator()` rejects connections whenever `phone != nil`, preventing QEMU from connecting alongside a real handset. | `AgentModel.swift`, `LocalCompanion.swift` |
| **Voice agent (Rose)** | One `RoseAgent` process (`violet_rose/host.py`) with process-global `ROSE_CONFIG_DIR` / `ROSE_TRANSCRIPT_DIR`, one `PhoneTransport`, one `VioletPhone`, one conversation DB, and one `rosie-life/` journal. | `RoseAgent.swift`, `violet_rose/host.py`, `violet_rose/transport.py` |
| **App builder** | One `Codex` builder thread, one `building: Build?`, and one shared `build/agent-workspace` (no per-user isolation, no target `phone_key` binding, no cross-arch `aarch64`/`aarch32` separation). | `AgentModel.swift`, `Codex.swift` |
| **Violet Shield** | `Shield.shared` holds a single `SentinelLink`, `agentSession`, `tracks`, `AppNoveltyIndex`, `proxySnapshot`, `enabled` flag, and `ShieldSnapshot`; an Agent session drops the emulator's SOCKS Sentinel. | `Shield/ShieldChecker.swift`, `Shield/ShieldModel.swift` |
| **App Model API** | `AppModelService` shares one `send` closure, matches incoming `0x40` image chunks only by `id` (collides if two phones pick the same request ID), and `pump()` checks only `queue.first` (incomplete upload on Phone A blocks Phone B). | `AppModel.swift` |
| **Locomo Music** | Single `locomoJob` rejects concurrent generation requests (`"Locomo is already making a song."`) instead of queueing, and routes replies through a single `link`. | `AgentModel.swift`, `LocomoPlugin.swift` |
| **Chariot publishing** | `Publisher.shared` tracks a single `busy` lock and un-namespaced app revision map; two users building an app with the same slug (e.g. `scorekeeper`) would overwrite each other's deployment. | `Publisher.swift`, `ChariotApps.swift` |
| **Mac UI** | Opens straight onto a single-phone transcript feed, live Apps mirror, and Shield view. | `VioletAgentApp.swift`, `PhoneAppsView.swift` |

### Note on `companion/mac/roseos`

`companion/mac/roseos` is still the active default voice and local-MLX engine inside `Violet Agent.app`. Every module in `companion/mac/violet_rose/` imports directly from `roseos/prototypes/voice-phone-demo/rose/`:

- **Audio pipeline:** `rose.listener` (Silero VAD, Nemotron streaming ASR, Parakeet final ASR, Smart-Turn endpointing) and `rose.speaker` (Phonon 31M TTS, streaming chunking, barge-in and played-word tracking).
- **MLX GPU scheduler & LLM engine:** `rose.runtime.Runtime` (priority-scheduled single MLX thread) and `rose.brain.Brain` (Qwen3.5/3.6-35B-A3B with rewindable KV-cache `Sequence`s, used by both `local_chat.py` and `local_harness.py`).
- **Agent loop & persistence:** `rose.app.Server`, `rose.codex_conductor.CodexConductor`, `rose.tasks`, `rose.transcripts`, `rose.voice_identity`, `rose.life`, and `rose.vision_phone`.

Even the `--local-inkling` (`NanoServer`) path runs inside `violet_rose/host.py` on top of `rose.app.Server`, `rose.listener`, and `rose.speaker`; only `BroAgent` (`pixel-voice`) bypasses `roseos`. Because `tools/sync_rose.py` syncs `companion/mac/roseos/` from upstream unchanged, this RFC keeps all multi-phone and shared-model orchestration in Swift and `companion/mac/violet_rose/`, preserving a clean `VoiceBackend` boundary if `roseos` is later slimmed down or replaced.

## Design Goals & Non-Goals

### Goals

1. **Zero phone or relay protocol changes:** Existing Moto G Pure, Moto G Play 2024, and QEMU builds connect unchanged.
2. **One resident copy of heavy models:** Load Qwen, ASR, TTS, and Shield's EmbeddingGemma 2 once in unified memory and share them cooperatively across all connected phones.
3. **Per-user state isolation:** Separate Rose identity/name/voice, conversation history, `rosie-life/` journal, app workspace, Shield novelty baseline, and logs per paired phone.
4. **Discreet by default on the Mac:** Trusted group ergonomics—respectful of privacy without turning the Mac into a hostile multi-tenant kiosk. Other users' transcripts and live phone mirrors never appear unprompted.
5. **Graceful fairness and idle hygiene:** Idle connected phones consume negligible RAM/GPU; active voice turns preempt background builds and prefills; builders and KV caches hibernate when idle.
6. **Mixed-device coexistence:** Real `aarch64` and `aarch32` handsets plus local QEMU emulators can stay connected simultaneously.

### Non-Goals

- **Adversarial multi-tenancy:** Defending against malicious local macOS users with shell access to the Mac host account, or full per-user macOS sandboxed UNIX accounts.
- **Headless cloud/Linux server mode:** The deliverable lives inside the existing macOS `Violet Agent.app` (though separating the shared MLX daemon keeps a future headless Mac mini LaunchAgent straightforward).

## Architecture

```text
  Phone A (Moto G Play)      Phone B (Moto G Pure)      Phone C (QEMU)
      │ room H(A‖M)              │ room H(B‖M)             │ local relay
      │ + direct UDP             │ + direct UDP            │
      ▼                          ▼                         ▼
┌────────────────────────────────────────────────────────────────────────────┐
│  Violet Agent.app — HostModel (macOS SwiftUI, Discreet Host Overview UI)   │
│                                                                            │
│  ┌──────────────────┐  ┌──────────────────┐  ┌──────────────────┐          │
│  │ PhoneTenant (A)  │  │ PhoneTenant (B)  │  │ PhoneTenant (C)  │  + Ephem.│
│  │ • PhoneLink      │  │ • PhoneLink      │  │ • PhoneLink      │  Pairing │
│  │ • arch/py/RPCs   │  │ • arch/py/RPCs   │  │ • arch/py/RPCs   │  Link    │
│  │ • ShieldDevice   │  │ • ShieldDevice   │  │ • ShieldDevice   │          │
│  │ • APFS workspace │  │ • APFS workspace │  │ • APFS workspace │          │
│  │ • Codex builder* │  │ • Codex builder* │  │ • Codex builder* │          │
│  │ • RoseWorker (A) │  │ • RoseWorker (B) │  │ • RoseWorker (C) │          │
│  │   (CPU VAD +     │  │   (CPU VAD +     │  │   (CPU VAD +     │          │
│  │    conductor +   │  │    conductor +   │  │    conductor +   │          │
│  │    phones/A/rose)│  │    phones/B/rose)│  │    phones/C/rose)│          │
│  └────────┬─────────┘  └────────┬─────────┘  └────────┬─────────┘          │
│           │  local IPC          │  local IPC          │  (*on-demand,      │
│           └─────────────────────┼─────────────────────┘   idle-reaped)     │
│                                 ▼                                          │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │  Shared Host Services (loaded / owned once per Mac)                  │  │
│  │  • Shared MLX Model Daemon (violet_rose/model_daemon.py)             │  │
│  │      └─ rose.runtime.Runtime: LISTEN > SPEAK > TALK > BACKGROUND     │  │
│  │         - Brain (Qwen3.5-35B) + LRU per-tenant KV Sequences          │  │
│  │         - Local Responses API (local_harness.py) for Codex/AppModel  │  │
│  │         - Parakeet + Nemotron + Smart-Turn (ASR / endpointing)       │  │
│  │         - Phonon 31M (TTS, per-utterance voice prompt)               │  │
│  │  • Shared Shield Engine (CoreML EmbeddingGemma 2 + ShieldSigner)     │  │
│  │  • Shared AppModelService (per-(phone,id) queue, fair pump)          │  │
│  │  • Shared LocomoServer + FIFO Generation Queue                       │  │
│  │  • Shared Warmed Workspace Template (build/agent-workspace)          │  │
│  │  • Shared Host Accounts (Codex / GitHub / Chariot, per-phone gates)  │  │
│  └──────────────────────────────────────────────────────────────────────┘  │
└────────────────────────────────────────────────────────────────────────────┘
```

## Detailed Design

### 1. Swift State & Storage (`Store.swift`, `HostModel`, `PhoneTenant`)

Refactor `AgentModel` into a host coordinator (`HostModel`, or keeping the `AgentModel` class name as the host coordinator to minimize view churn) plus an observable dictionary `tenants: [String: PhoneTenant]` keyed by `PairedPhone.key`.

**Keychain schema (`Store.swift`):**
Extend `PairedPhone` with backwards-compatible optional fields (existing single-phone entries decode cleanly):

```swift
struct PairedPhone: Codable, Equatable, Identifiable {
    var id: String { key }
    var key: String              // Ed25519 public key, hex
    var name: String             // device-reported name
    var label: String?           // user-chosen Mac display label (e.g. "Alex's Moto")
    var relay: String
    var agentName: String?       // this user's Rose name ("Violet" when unset)
    var voice: String?           // this user's Phonon voice
    var backend: String?         // optional per-phone override ("rose" | "bro")
    var isPrimary: Bool?         // optional: Mac owner's own phone
    var discreetOnMac: Bool?     // default true for non-primary phones
    var allowPublishing: Bool?   // optional guardrail for GitHub/Chariot sharing
    var addedAt: Date?
}
```

**On-disk directory layout (`~/Library/Application Support/Violet Agent/`):**

```text
~/Library/Application Support/Violet Agent/
├── Codex/                         # shared host ChatGPT/Codex login (unchanged)
├── locomo-plugin                  # host Locomo registration
├── phones/
│   └── <phone_key_prefix_16>/
│       ├── rose/                  # ROSE_CONFIG_DIR: identity.json, rosie-life/,
│       │                          #   instructions.json, transcripts/conversations.sqlite3
│       ├── workspace/             # APFS clone of build/agent-workspace (created on first build)
│       ├── shield/                # shield-status.json, shield-verdicts.jsonl, shield-feedback.jsonl
│       ├── apps-cache.json        # cached PhoneApp catalog
│       ├── python-sent.json       # last installed Python package hash
│       ├── agent.log              # per-phone companion log
│       ├── rose.log               # per-phone worker log
│       └── timings.jsonl          # per-phone request/install timings
└── host.log                       # shared daemon, pairing, and host-level events
```

Existing single-phone installations migrate cleanly on first launch by moving legacy `rose/`, `shield-*.jsonl`, and `apps-cache-*.json` into `phones/<existing_phone_key>/` (or keeping the primary phone's path mapped when `phones.count == 1`).

**Non-disruptive pairing & emulator coexistence:**
- `HostModel` owns a separate, ephemeral `pairingLink: PhoneLink?` used exclusively while `PairSheet` is open (`showCode()` / `pair(_:)`) or when `LocalCompanion` accepts an emulator invite.
- Completing a pairing appends (or updates by `key`) the phone in `saved.phones`, instantiates its `PhoneTenant`, and starts its dedicated `PhoneLink`—never disturbing other connected phones.
- `LocalCompanion.inviteEmulator()` drops the `phone == nil` guard so a local QEMU emulator can pair and stay connected right alongside physical handsets.

### 2. Shared MLX Model Daemon + Per-User Rose Workers (`violet_rose/`)

Loading MLX models once in a single process is critical both for RAM (~21–22 GB baseline) and because Metal queues contend poorly across competing Python processes.

**Shared Model Daemon (`violet_rose/model_daemon.py`):**
- Launched once by `HostModel` using `build/rose-env/bin/python`.
- Owns the single `rose.runtime.Runtime` MLX thread and loads:
  1. `rose.brain.Brain` (Qwen3.5-35B-A3B-4bit), serving:
     - **Local chat/routing RPC** over a local Unix domain socket (mode `0600` in the support directory) with an **LRU pool of per-tenant KV `Sequence`s** (e.g., up to $K$ hot sequences in RAM, evicting any sequence idle for >5–10 minutes and rebuilding from recent turns on next utterance).
     - **Loopback Responses API** (`violet_rose/local_harness.py`, bearer-token authenticated on `127.0.0.1`) shared by all per-tenant Codex conductors, builders, and `AppModelService`.
  2. **ASR + Turn Detection** (`parakeet-tdt-0.6b-v3`, `nemotron-3.5-asr-streaming-0.6b`, `smart-turn-v3`) submitted at `LISTEN` priority. Streaming Nemotron cache states are allocated only while a tenant is actively speaking and freed on turn commit.
  3. **TTS** (`gradium/phonon-31m-en`) submitted at `SPEAK` priority. Because Phonon resets its flow-LM KV cache to the voice prompt before each chunk (`rose/speaker.py`), the daemon caches voice prompt prefixes by voice name and streams synthesized 80–160 ms PCM pieces back to the requesting tenant.
- Because every GPU operation yields per token / 80 ms frame on the single `Runtime` thread, `LISTEN > SPEAK > TALK > BACKGROUND` priority interleaving automatically protects User A's live speech and barge-in even while User B runs a heavy LLM prefill or app build.

**Per-User Rose Worker (`violet_rose/worker.py` or `host.py --model-daemon SOCK`):**
- One lightweight Python worker per online (or recently active) `PhoneTenant`, with `ROSE_CONFIG_DIR` and `ROSE_TRANSCRIPT_DIR` pointing at `phones/<key>/rose/`.
- Runs CPU-only Silero VAD (`0.15 ms` per 32 ms frame), `PhoneTransport`, `VioletPhone`, `VioletConductor` / `LocalHarnessConductor`, and Rose's identity/life/transcript storage in-process.
- While a phone is quiet, the worker sends **zero GPU requests** to the Model Daemon.
- **Fault isolation:** If one user's conductor crashes, restarts, or renames Rose, no other user's connection or active speech is affected.
- **Other backends:** `NanoServer` (`--local-inkling`) already runs as a shared loopback HTTP server and plugs into the same model cleanly; `BroAgent` can be instantiated per `PhoneTenant` without touching the MLX daemon.

### 3. App Builder & APFS Copy-on-Write Workspaces (`Codex.swift`)

- `HostModel` prepares and warms the single template workspace (`build/agent-workspace`, via `tools/agent_build.py setup`) at startup, just as today.
- When a `PhoneTenant` triggers its first `build_app` task, the companion creates `phones/<key>/workspace/` via an **APFS clone** (`clonefile` / `FileManager.copyItem` on APFS). Cloning the warmed Cargo cache takes milliseconds and consumes effectively zero extra disk space until files are modified.
- Each tenant's `Codex` builder:
  - Runs with `workspace-write` sandboxed strictly to `phones/<key>/workspace/`, so User A's build cannot read or overwrite User B's app sources.
  - Passes that phone's `phoneArch` (`aarch64` or `aarch32`) into the build environment and routes `install_app` strictly to that tenant's `PhoneLink`.
  - Is **spawned on demand** on the first build request and **idle-reaped** after ~10 minutes without active turns, so idle paired phones do not keep `codex app-server` processes resident.
- **Host build queue:** `HostModel` caps concurrent builds (default `1` on 16–32 GB Macs, configurable to `2` on 64 GB+ Macs). A second phone requesting a build receives a clear progress update (`"Queued behind another build on this Mac…"`) via `buildProgress`.

### 4. Violet Shield (`ShieldChecker.swift`, `ShieldModel.swift`)

Split `Shield.shared` into a **shared scoring engine** and **per-device state**:

- **Shared (`ShieldEngine`):**
  - Loads CoreML `ShieldModel` (EmbeddingGemma 2 + hybrid head) lazily when *any* connected phone (or the emulator's SOCKS Sentinel) has Shield enabled, and unloads it if all devices turn Shield off.
  - Serializes inference on `modelQueue` and signs `VSH1` warnings with `ShieldSigner`.
- **Per-device (`ShieldDeviceState`, keyed by `phone.key`, plus an `"emulator-socks"` slot):**
  - Owns its own `SentinelLink`, `tracks: [UInt32: AppTrack]`, `scoring` set, `pending` warnings, `proxySnapshot`, `AppNoveltyIndex`, `enabled` flag, `ShieldSnapshot`, and per-phone `phones/<key>/shield/{shield-status.json,shield-verdicts.jsonl,shield-feedback.jsonl}`.
  - Isolating `AppNoveltyIndex` ensures User A's benign app usage never suppresses novelty alerts for User B's phone.
  - Connecting a handset over Agent no longer tears down the local emulator's SOCKS Sentinel link.

### 5. Phone App Model API (`AppModel.swift`)

`AppModelService` is already very close to multi-phone support (`Pending` already carries `phone: String`, and `drop(phone:)` / `cancel(id:phone:)` already exist). Three small changes complete it:

1. **Key image uploads by `(phone, id)`:** Change `part(_ body: Data)` to `part(_ body: Data, phone: String)` and match `queue.firstIndex(where: { $0.phone == phone && $0.id == id })` so two phones using request ID `1` cannot corrupt each other's `0x40` image buffers.
2. **Route replies per phone:** Replace the single `send: ([String: Any]) -> Void` callback with `send: (String, [String: Any]) -> Void` so `llm_status` and `llm_result` go to `tenants[phone]?.link`.
3. **Avoid head-of-line blocking:** In `pump()`, pick the first queued request whose images have all arrived (`allSatisfy { $0.bytes == 0 }`) rather than only checking `queue.first`, and enforce a per-phone queue cap (e.g., 4 pending per phone, 12 host-wide) so one chatty app can't starve other phones.

### 6. Locomo Music & Chariot Publishing (`LocomoPlugin.swift`, `Publisher.swift`)

- **Locomo Music:**
  - `LocomoServer.shared` (read-only LAN HTTP server) and `locomo_browse` / library track fetches already work concurrently—simply route responses back to the requesting `PhoneTenant`.
  - Because `LocomoPlugin.run` drives the single macOS `Locomo Music.app` via Accessibility UI automation, replace the single `locomoJob` with a FIFO `locomoQueue: [LocomoJob]` tagged with `phoneKey`. When a second phone requests generation, enqueue it and send `locomo_status` (`"Queued behind 1 other song…"`), delivering progress and the resulting MP3 strictly to `job.phoneKey`.
- **Chariot Publishing (`Publisher.swift`) & GitHub Sharing:**
  - In a trusted group, the Mac's ChatGPT/Codex login, GitHub CLI, and Chariot account can stay host-shared by default.
  - To prevent slug collisions when two users both ask Rose for `"scorekeeper"` with a backend, namespace Chariot deployments per phone (e.g. `<app>-<short_phone_hash>` or per-phone revision tables) and serialize `Publisher` operations through a queue instead of immediately failing on `busy`.
  - Provide an optional per-phone toggle (`allowPublishing`, default on or configurable per phone in the phone's settings sheet) for basic guardrails.

### 7. Discreet-by-Default UX (`VioletAgentApp.swift`)

To be respectful of privacy in a trusted household/team without heavy login walls:

- **Default landing view — Connected Phones (Host Overview):**
  - Displays a clean list of all paired phones with **non-sensitive telemetry only**:
    - Friendly name (`Alex's Moto`), architecture badge (`aarch64`), connection state (`Online · Direct`, `Online · Relay`, `Offline`).
    - Coarse activity pill (`Idle`, `Voice active`, `Building an app`, `Generating song`) — **no transcript text, no app prompt, no screen preview**.
    - Violet Shield pill (`Protected`, `Off`, or warning count).
    - Quick actions: **+ Pair Phone…**, **Rename…**, **Unpair**.
  - Host status strip at the bottom: shared local model readiness, active build/music queue depth, and workspace template status.
- **Discretion defaults for transcripts, apps, and mirroring:**
  - Every newly paired phone defaults to `discreetOnMac = true`: selecting its row shows connection diagnostics, Shield summary, and management controls, while hiding its conversation transcript, live heard-text, Apps browser, and phone screen mirror.
  - **Primary phone option:** The Mac's own owner can mark one phone as **"My phone on this Mac"** (`isPrimary = true`, `discreetOnMac = false`), restoring the familiar Agent chat / Apps / Mirror tabs for their own phone while keeping everyone else's phones discreet in the background.
  - **Explicit inspection:** Viewing a discreet phone's conversation, Apps, or mirror requires an explicit action (e.g., **"Inspect Phone…"** with an optional Touch ID / macOS login prompt via `LAContext`, auto-relocking when switching away or after inactivity).
- **Single-phone backwards compatibility:** If only one phone is paired and marked primary (including migrated single-phone installs), the UI can feel virtually identical to today, with a compact **+ Pair Another Phone** control in the header/sidebar.

## Memory, Concurrency & Fairness Budget

Estimated unified memory footprint on Apple Silicon (default local Rose + Shield stack):

| Component | Footprint | Scaling |
| --- | --- | --- |
| Local LLM weights (`Qwen3.5-35B-A3B-4bit`) | ~19 GB | **1× shared** |
| Voice models (Parakeet + Nemotron + Smart-Turn + Phonon) | ~1.5–2 GB | **1× shared** |
| Shield CoreML (`EmbeddingGemma 2` + head) | ~0.3 GB | **1× shared** (loaded only if any phone enables Shield) |
| Idle connected `PhoneTenant` (Swift `PhoneLink` + Python VAD worker) | ~40–80 MB | per phone (near-zero GPU) |
| Active voice turn (Qwen hybrid 10-attn/30-DeltaNet KV `Sequence` + Nemotron stream) | ~150–400 MB | per *active* speaker (LRU-evicted after 5–10 min idle) |
| Active `Codex` builder + Cargo build | ~0.5–1.5 GB | capped at 1–2 concurrent, idle-reaped after 10 min |

With LRU KV-cache eviction and on-demand builders, a **32–36 GB Mac** comfortably hosts **5–10 paired phones** (1–2 simultaneous active speakers), and a **64 GB+ Mac** handles **3–4 simultaneous active speakers** alongside background builds with `Runtime` keeping `LISTEN`/`SPEAK` responsive.

## Testing Strategy

Following `AGENTS.md` (fast host tests, no new QEMU suites):

- **Swift host tests (`companion/mac/Tests/`):**
  - `MultiPhoneStoreHost.swift`: decoding legacy single-phone Keychain payloads, adding/renaming/removing one phone without affecting others, per-phone metadata persistence.
  - `MultiPhoneRoutingHost.swift`: two mock `PhoneLink`s concurrently handling installs, `apps` lists, `AppModelService` requests with colliding request IDs (`id = 1` on both phones) and out-of-order `0x40` image chunks, and Locomo FIFO queueing.
  - `ShieldMultiDeviceHost.swift`: two concurrent `SentinelLink` sessions + emulator SOCKS Sentinel verifying isolated `AppTrack`s, isolated `AppNoveltyIndex` baselines, and isolated warning routing.
- **Python host tests (`companion/mac/violet_rose/`):**
  - `test_model_daemon.py`: two mock workers sharing one `Runtime`/fake `Brain`/fake TTS, verifying interleaved `LISTEN`/`SPEAK`/`TALK` scheduling, per-tenant KV `Sequence` isolation, and LRU eviction + rebuild.
  - Workspace isolation test verifying APFS clone creation and distinct `aarch64`/`aarch32` build routing.

## Phased Milestones

1. **Phase 1 — Multi-phone connectivity, per-phone isolation, and discreet Host UI:**
   - Refactor `Store.swift` and `AgentModel.swift` into `HostModel` + `[String: PhoneTenant]`.
   - Separate ephemeral pairing `PhoneLink`; lift `LocalCompanion`'s `phone == nil` guard.
   - Per-phone `phones/<key>/` directories and APFS-cloned workspaces; target-phone binding on installs and builds.
   - Multi-device `Shield`, per-`(phone, id)` `AppModelService`, and FIFO `Locomo` generation queue.
   - Discreet Host Overview UI with optional primary phone and explicit inspection.
   - *(Immediately usable end-to-end with multiple handsets + QEMU for Apps, Shield, AppModel, Locomo, and per-phone `BroAgent`, plus active-phone fallback on existing Rose.)*

2. **Phase 2 — Shared MLX Model Daemon & concurrent per-user Rose workers:**
   - Implement `violet_rose/model_daemon.py` hosting the shared `rose.runtime.Runtime`, `Brain` (with LRU `Sequence` pool + `local_harness.py`), ASR, and Phonon TTS.
   - Wire lightweight per-tenant Rose workers (`phones/<key>/rose/`) to the daemon with local CPU Silero VAD.
   - Verify concurrent two-phone speech, independent Rose names/voices/transcripts/journals, and barge-in isolation under load.

3. **Phase 3 — Operational polish & guardrails:**
   - On-demand `Codex` builder spawning, idle reaping, and host-wide build concurrency queue with spoken/UI queue updates.
   - Chariot `Publisher` queue + per-phone app slug namespacing and optional per-phone publishing toggles.
   - Optional Touch ID (`LAContext`) gate when inspecting a discreet phone on the Mac.

## Open Questions

1. **Primary phone vs. all-discreet:** Should the Mac owner be able to designate one phone as **"My phone on this Mac"** (showing the normal tabs directly on launch while other paired phones stay discreet), or should the app always open on the discreet Host Overview?
2. **Locomo Music library privacy:** `Locomo Music.app` keeps one shared SQLite library on the Mac. Is a shared household song library desirable (everyone can browse and play songs anyone generated), or should Violet tag/filter generated tracks per phone?
3. **GitHub & Chariot publishing:** For a trusted group, is host-shared publishing with automatic per-phone Chariot slug namespacing sufficient, or should non-primary phones have `share_app` / `deploy_backend` disabled by default?
4. **Voice backend priority:** Should Phase 2 target the default local Rose MLX stack (`Qwen3.5` + Parakeet/Nemotron/Phonon) first, or prioritize `--local-inkling` (`NanoServer`) / `BroAgent`?
5. **Migration of existing single-phone installs:** When upgrading an existing single-phone Mac, should the already-paired phone automatically become `isPrimary = true` (`discreetOnMac = false`) so existing users see zero behavior change until they pair a second phone?
