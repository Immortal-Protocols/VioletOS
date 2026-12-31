# RFC: Securing the Violet Agent System — `OPEN_AGENT` Cutout, 6-Subsystem Audit, and 5 First-Principles Structural Invariants

**Status:** Draft RFC (December 31, 2026)  
**Companion to:** [PR #561 — VioletOS Security & Privacy Audit, Target Architecture, and Execution Plan](https://github.com/Immortal-Protocols/VioletOS/pull/561)  
**Scope:** End-to-end security and privacy architecture for the entire **Violet Agent** ecosystem across phone and Mac: on-phone standalone LLM/tools/builder & `caps:llm` (`apps/open/agent/`), on-phone privileged actuators/installs/faceplate/Glass, PhoneLink E2EE transport & Chariot Relay, Mac companion builder/preview/VioletGlass, Mac self-updater/capabilities/Store directory/bundled QEMU emulator, and Mac autonomous voice conductor/life executor/model downloader/Studio.

---

## Executive Summary

Violet Agent is fundamentally different from every other app on VioletOS. It combines the classic **"lethal trifecta"** — untrusted external inputs (webpages, screenshots, GitHub repos, messages, compiler logs, ambient audio), access to private user context (screen, mic, chat history, workspace, paired Mac), and powerful actuators (building/installing code, driving UI, publishing to GitHub/Chariot, controlling a paired Mac).

Because of that threat profile:
- **Agent is too dangerous to share `OPEN_SYS`** with deterministic system control (`Home`, `Settings`, `Store`), where a prompt injection or compromised Mac would immediately reach Wi-Fi/EAP credentials, biometrics, VPN, and system OTA.
- **Agent is too privileged to share `OPEN_APP`** with Ladybird Browser and third-party Store apps, where a compromised browser tab or rogue app could abuse Agent's syscall broker or actuators.

This RFC proposes a dedicated **3rd Open Runtime cutout (`OPEN_AGENT`)**, documents a verified code audit across all **6 Agent subsystems**, and defines **5 non-overlapping First-Principles Structural Invariants** that separate **hard containment assuming compromise** (Invariants 1, 3, 4, 5) from **keeping the Agent's control plane uncompromised** (Invariant 2) — while keeping the Agent autonomous and unblocked in day-to-day use (no UAC tap fatigue, no brittle split-brain, no fragile tool attenuation).

---

## Architecture Diagrams

### Diagram 1: 3-Tier OS Cutout (`OPEN_AGENT`) & All 6 Agent Subsystems

![Violet Agent 3-Tier OS Cutout and 6-Subsystem Threat Map](agent-subsystems-architecture.svg)

### Diagram 2: The 5 First-Principles Structural Invariants & Residual Risk Boundary

![Securing Violet Agent From First Principles — The 5 Structural Invariants](agent-security-invariants.svg)

---

## Part 1: Why Violet Agent Requires Its Own `OPEN_AGENT` Cutout

In [PR #561](https://github.com/Immortal-Protocols/VioletOS/pull/561), Open Runtime is split to eliminate the single-badge 71 KLOC monolith. Extending that split to **three distinct seL4 badges** of the same runtime binary gives each trust zone a mathematically provable boundary:

| Runtime Tier | seL4 Badge | Hosted Apps | Authority & Threat Posture |
| --- | --- | --- | --- |
| **Deterministic System** | `OPEN_SYS` | `Home`, `Settings`, `Store` | Owns Wi-Fi/BT/VPN, TEE/Biometrics, Secure Input / Passwords, `/data/networks`, OTA, and privilege-escalation prompts. **Zero LLM loops, zero browser engine, zero remote command channels.** |
| **Dedicated Agent Cutout** | `OPEN_AGENT` | **Violet Agent only** | Autonomous inside its bounded `agent-apps` sandbox; **zero seL4 endpoints** to `OPEN_SYS`, TEE, Fingerprint, `/bin`/`/lib`, `/data/networks`, or other apps' vaults. Proved isolated by `cap_verify` **Theorem G**. |
| **Untrusted Apps** | `OPEN_APP` *(optional `OPEN_BROWSER` for Ladybird)* | Ladybird, 3rd-party Store apps, Agent-built apps, BitChat, Music | Retains the unified Shield/lifecycle chokepoint. Can reach `OPEN_AGENT` **only** via stateless zero-tool `/dev/violet/agent` (`caps:llm`) and a dedicated Ladybird-only Glass channel. |

**Two-way threat model:** We must protect the **phone from a compromised Mac or hijacked Agent**, AND protect the **Mac from a compromised phone app, malicious GitHub repo, or prompt-injected coding loop**.

---

## Part 2: Complete Verified Audit Across All 6 Agent Subsystems

### Subsystem 1 · On-Phone Standalone LLM, Tools, Builder & `caps:llm` (`apps/open/agent/src/standalone/`, `llm.rs`)

- **CRITICAL · Zero-confirmation destructive wipe (`remove_app`):** `remove_app` deletes up to 12 apps synchronously on the network thread with zero user confirmation (`apps/open/agent/src/standalone/phone_tools.rs:76-89`).
- **CRITICAL · Dead `screen_share_target_allowed` filter:** `phone_task` can drive `/apps/settings` (up to 200 synthetic gestures + screenshots) because `screen_share_target_allowed` is unwired dead code (`runtime/open/snapshot.rs:124-153`).
- **HIGH · `caps:llm` sandbox bypass & thread DoS:** `/dev/violet/agent` attaches live `web_search` even when the caller lacks `caps:net`, enforces zero rate/token quotas, and allows up to 368 concurrent threads before capping (`apps/open/agent/src/standalone/responses.rs:95-146`, `apps/open/agent/src/llm.rs:36-40`).
- **HIGH · Unverified GitHub import & compiler stderr exfil:** `import_store_source` has zero verified Store provenance binding (`standalone/store_source.rs:48-65`); native on-device compilation leaks up to 32 KiB of arbitrary readable files via compiler `stderr` (`standalone/native.rs:481-536`).
- **HIGH · Plaintext secrets, refresh race & broken sign-out:** OAuth session (`/data/agent.openai-session`) and OS owner key sit plaintext outside `StorageVault`; concurrent OAuth refreshes race into forced logout; sign-out leaves stale state (`standalone/auth.rs:23,306-322`, `standalone/os.rs:444-475`).
- **GAP · Prompt-injection tests missing:** `apps/open/agent/src/chat_adversarial.rs` does not test indirect prompt injection across tool/screen/repo boundaries.

### Subsystem 2 · On-Phone Actuators, Installs, Faceplate, Twin & Glass Proxy (`apps/open/agent/src/main.rs`, `control.rs`, `glass.rs`, `publisher.rs`)

- **CRITICAL · Multi-line `Kind::Sys` command injection:** Unsanitized `title` and `arch` strings from the paired Mac inject newline-delimited commands into `/dev/violet/sys` (`apps/open/agent/src/main.rs:1532-1571`, `runtime/open/device.rs:2985-3004`).
- **CRITICAL · Unsigned `VGZ1` poisons `/bin` & `/lib`:** `VGZ1` packages (`python`, `violetfont`) bypass `auto_apps`, lock checks, and install review, overwrite `/bin` and `/lib`, and `Box::leak` 64 MiB (`runtime/open/install_review.rs:95-168`, `apps/open/agent/src/main.rs:2295-2510`).
- **CRITICAL · Locked overlay takeover:** `LocalMac` overlays silently replace `settings`, `wireguard`, and `bitchat` even while locked, enrolled via a misleading `CAP_INSTALL_APPS` prompt (`runtime/open/overlay.rs:297-314`).
- **CRITICAL · Default-ON capture & unguarded gestures/mic:** Screenshots default ON and capture the lock screen and `Settings`; raw Mac gestures skip `screen_access` and mid-gesture lock checks; `Kind::Mic` allows background/locked piggybacking (`apps/open/agent/src/control.rs:39-78`, `runtime/open/device.rs:3270-3286`, `runtime/open/syscall.rs:2006-2013`).
- **HIGH · Silent publisher signing, auto-submit & unauth `:7842`:** `publisher.rs` signs HMAC proofs while locked with zero confirmation (`apps/open/agent/src/publisher.rs:1-33`); `/tmp/.faceplate-send` auto-submits untrusted GitHub issues from `missions` (`apps/open/missions/src/main.rs:174`); `127.0.0.1:7842` (`serve: apps`) exposes Mac `VioletGlass` to any `Cap::Net` phone app (`apps/open/agent/manifest.txt:3`, `apps/open/agent/src/glass.rs:146-336`); `set agent.cmd` lets zero-cap apps trigger Agent actions (`runtime/open/sysui.rs:475-502`).

### Subsystem 3 · PhoneLink Transport, QR Pairing & Chariot Relay (`link.rs`, `direct.rs`, `secure.rs`, `pairsheet.rs`, `Direct.swift`)

- **SOLID CORE:** The E2EE handshake (`Ed25519` + `X25519` + `HKDF` + `ChaCha20-Poly1305`) in `secure.rs` is cryptographically sound.
- **HIGH · Unauthenticated UDP roaming & ~1,000× amplification:** Direct UDP migrates peer address on any matching packet with zero replay/nonce authentication — one sniffed 27-byte packet hijacks the direct path, blocks fallback, and enables ~1,000× amplification (`apps/open/agent/src/direct.rs:205`, `companion/mac/VioletAgent/Direct.swift`).
- **HIGH · Remote OOM DoS:** Unbounded `Content-Length`, WebSocket frames, and UDP fragment reassembly permit remote memory exhaustion (`apps/open/agent/src/link.rs:290-335,378-396`).
- **HIGH · Transport downgrade, QR smuggling & secret leak:** Plaintext `http://` and `ws://` relays are accepted; QR relay URLs allow CRLF smuggling into HTTP Upgrade headers; QR scan auto-pairs with zero confirmation and logs live pairing secrets to stdout (`apps/open/agent/src/pairsheet.rs:208`, `apps/open/agent/src/scan.rs:88-90`, `apps/open/agent/src/link.rs:535-537`).
- **MED-HIGH · Chariot Relay static rooms:** Unauthenticated static room IDs enable room-eviction DoS and permanent phone↔Mac IP/timing correlation.

### Subsystem 4 · Mac App Builder, Preview Runner, VioletGlass & Local Servers (`companion/mac/VioletAgent/`, `VioletGlass/`, `violet_builder/`)

- **CRITICAL · Direct Mac host escape in builds & previews:** Unsandboxed `runpy.run_path` and `cargo build`, plus `/bin/sh <workspace>/build` fallback in `MacAppBuild.swift:69-83`, give any untrusted workspace arbitrary Mac RCE. `MacAppRunner.swift:296-315` runs Seatbelt with `(allow default)`, letting preview apps read `~/.ssh`, `~/.aws`, and plaintext `local-mac-overlay.key` (`0644` write race).
- **CRITICAL · VioletGlass SSRF & DNS-rebinding TOCTOU:** `SSRFGuard.swift` / `WKContentRuleList` allows subresource SSRF to Mac localhost and internal LAN (`nip.io`, `0x7f000001`, RFC1918) plus a 60-second DNS-rebinding window (`companion/mac/VioletGlass/Sources/SSRFGuard.swift`, `VioletGlassProxy.swift:56-79`).
- **HIGH · Unauthenticated local servers & dev key leaks:** `NanoServer.swift` (`:8080`) uses hardcoded `"Bearer local"` and auto-attaches to local port hijackers; `LocalRelayServer.swift` has zero auth/Origin check; `-shieldDevKey` ships in plist alongside unscrubbed Shield logs; `VioletAgent.entitlements:1-10` runs unsandboxed; `CloudMCPServer.swift` relies on string heuristics (`CloudPathSandbox`).

### Subsystem 5 · Mac Self-Updater, Capabilities Runtime, Store Directory & Bundled Emulator (`AppUpdater.swift`, `CapabilityCatalog.swift`, `BundledEmulator.swift`, `AUDIT.md`)

- **CRITICAL · Hidden `target:"phone"` bypass in emulator uninstall:** `emulator_apps_uninstall` accepts an undocumented `target:"phone"` parameter that bypasses the emulator gate and wipes apps on the physical paired handset.
- **CRITICAL · Bundled QEMU guest→host escape (`EmulatorNetRelay`):** Guest apps inside QEMU can send raw host UDP and TCP SSRF directly to Mac loopback (`127.0.0.0/8`, `::1`), RFC1918 corporate LAN, and `agent-pair.violet`.
- **CRITICAL · Fail-open Store & Antigravity checks:** `AppDirectory` skips Ed25519/SHA-256 verification for Python apps and unindexed repos; Antigravity tool dispatch fails open via an open catch-all.
- **HIGH · Unconfirmed backend deploy & `/tmp` QMP hijack:** Chariot `deploy_backend` overwrites backends without Mac UI confirmation; QEMU QMP Unix sockets sit in shared `/tmp`. Sparkle (`AppUpdater.swift`) is solid on Ed25519/Notarization but needs monotonic `pubDate` anti-freeze and off-host redirect pinning. *(Note: `companion/mac/AUDIT.md` is a UI/UX audit and does not cover these security surfaces.)*

### Subsystem 6 · Autonomous Voice Conductor, Life Executor, Model Downloader & Studio (`companion/mac/voice/`, `codex-bridge/`, `studio.rs`)

- **CRITICAL · Unpinned AI & Python supply chain:** 5 of 6 HuggingFace speech models download floating `main` with zero commit pin or SHA-256 (`download_models.py`), and `companion/mac/voice/setup.sh:88` runs unhashed `pip install` (including `cryptography`).
- **CRITICAL · Voice consent spoofing & Vision delete:** `share_app` accepts easily spoofed voice confirmation ("yeah") to push private apps + secrets to public GitHub (`conductor.py:31`, `codex_conductor.py`); Vision `tap_point` trusts LLM-authored target strings, allows `effect="delete"`, and pairs private screen data with live `web_search`.
- **HIGH · Coding-agent sandbox skip & data leaks:** `companion/mac/voice/codex-bridge/antigravity.mjs:143` omits `--sandbox` and fails to normalize `item/started` monitoring events; `diary.sqlite3` and transcripts store unredacted secrets (`0644` SQLite WAL race); local Inkling turns can silently leak to cloud ChatGPT; phone recovery/history paths risk OOM/disk exhaustion. *(Good news: `studio.rs` is UI-only, background life wakes are currently gated off, and `voice_catalog.json` is SHA-256 pinned.)*

---

## Part 3: The 5 First-Principles Structural Invariants

The key architectural principle is a **clean separation of responsibilities**:
- **Invariants 1, 3, 4, and 5** enforce **hard deterministic containment** (*assuming the Agent is completely compromised, prevent bad behavior*).
- **Invariant 2** enforces **compromise resistance** (*do our best across all 15 ingress vectors to keep the Agent's control plane from getting hijacked in the first place*).

### Invariant 1 · Phone seL4 Containment & `OPEN_SYS` Secure Input (`OPEN_AGENT`)

Instead of bolting ad-hoc `if`-checks onto `Display` or burying the user in UAC-style tap fatigue, `OPEN_AGENT` uses seL4 capability absence to divide phone actions into three clean tiers:

1. **Hard seL4 CSpace Wall & `OPEN_SYS` Secure Input (Unreachable, Never Prompted):**
   - `OPEN_AGENT` holds **zero seL4 IPC endpoints** to `OPEN_SYS` (`Settings`, `Home`, `Store`, lock screen), `services/tee` (Keymaster/Gatekeeper/RPMB), `Fingerprint`, `/data/networks`, `/bin`/`/lib`, or other apps' `StorageVault` data — formally proved in `cap_verify` **Theorem G**.
   - **Passwords & secrets are never typed where Agent can see:** Passwords, passkeys, OAuth sign-ins, PINs, and payment/secret fields are rendered exclusively in **`OPEN_SYS` Trusted UI sheets / secure keyboard**, and `Display` applies compositor-level **`FLAG_SECURE` blanking** so `OPEN_AGENT` receives zero screenshots, zero `ui_tree` text, and zero gesture/keystroke handles for `SYS`, lock, or secure views.
2. **Zero-Tap Autonomous Zone (Agent Stays Unblocked):**
   - Inside its bounded playground, `OPEN_AGENT` can **autonomously build, hot-reload, and run 0-capability (offline/ephemeral) apps** inside an isolated `agent-apps` namespace (which can never collide with or shadow `OPEN_SYS` or Store apps), iterate freely in an active user-initiated dev session, and operate inside a single revocable user-granted `OPEN_APP` session lease.
   - **Rug-pull prevention:** Zero-tap hot-reload applies **only** to 0-capability apps or active dev sessions — silently pushing new code into a persistent app that *already* holds `Cap::Net`, `Cap::Mic`, `Cap::Camera`, or cross-app data is blocked from zero-tap updates.
3. **Rare `OPEN_SYS` Escalation Gate (Proposal-Only IPC) & Kernel-Revoked Sensors:**
   - `OPEN_AGENT` holds zero install/overlay/signing write capabilities. To escalate out of the sandbox — granting sensitive caps, updating code in a persistent privileged app, pairing a new Mac, signing publisher HMAC proofs, or applying OS/OTA/non-agent `VGZ1` updates — `OPEN_AGENT` drops an immutable proposal blob and rings one narrow doorbell on `OPEN_SYS`. `OPEN_SYS` renders the exact bytes/diff directly (never Agent prose) and commits only on physical user tap.
   - `OPEN_AGENT` gets a dedicated Shield egress channel (paired Mac + configured model host only), an audio capability revoked by `OPEN_SYS` on lock/idle, newline-free `violet::sys()` parsing, and zero `set agent.cmd` or `:7842` exposure.

### Invariant 2 · Prompt-Injection Resistance (All 15 Ingress Vectors, No Split-Brain, No Tool Attenuation)

#### Full Map of the 15 Untrusted Ingress Vectors in the North Star Setup

| Category | Ingress Vectors | Disposition |
| --- | --- | --- |
| **A. Visual & UI** | 1. Live screenshots/frames (`OPEN_APP`, `VioletGlass`, emulator) · 2. `ui_tree` & `app_api` (invisible `aria-label`s) · 3. Camera/photos/QR | Unavoidable (hygiene + Judge) |
| **B. Audio & Voice** | 4. Ambient / speaker / media audio transcribed by ASR while mic is hot | AEC speaker cancel + foreground mic gate |
| **C. Web & External** | 5. Web search & fetched pages (hidden DOM/CSS/comments) · 6. Messages, emails, calendar invites, notifications · 7. Shared Chariot multi-user backend state | Unavoidable (hygiene + Judge) |
| **D. Code & Store** | 8. Store metadata, GitHub repos, issues/PRs, crate/PyPI docs · 9. Build, compiler & runtime `stdout`/`stderr` | Unavoidable (sanitized + Judge) |
| **E. Local & IPC** | 10. Third-party `caps:llm` (`/dev/violet/agent`) · 11. Untrusted local files & clipboard · 12. App/web auto-submit (`/tmp/.faceplate-send`, deep links) · 13. Nearby Wi-Fi/BT/mDNS/USB strings | **#10, #12, #13 eliminable**; #11 hygiene + Judge |
| **F. 2nd-Order** | 14. Poisoned `diary.sqlite3`, transcripts, `AGENTS.md`, saved automations · 15. Subagent/coding-agent returns (Claude/Antigravity/Codex/Vision) | Provenance-tagged + Judge-gated |

#### Three Concrete Enforcement Layers (Avoiding Unstable Split-Brain & Brittle Tool Attenuation)

1. **2A · Eliminate Forged User-Intent Channels:** Keep `caps:llm` (`/dev/violet/agent`) completely stateless, tool-less (no `web_search` without `Cap::Net`), and isolated from user history with pre-spawn thread and rate/token caps; delete `/tmp/.faceplate-send` and deep-link auto-submit; apply acoustic echo cancellation (AEC) on own speaker playback + foreground mic gating; exclude raw Wi-Fi/BT/mDNS/USB strings from Agent context.
2. **2B · Hard Input Hygiene & Provenance Tagging:** Strictly delimit and spotlight every unavoidable untrusted ingress (#1–9, #11, #15) as untrusted data — never merged into system or user prompt roles; strip hidden DOM/CSS, HTML comments, and invisible accessibility nodes; truncate and scrub external file paths from compiler/test `stderr`; tag subagent returns (Claude, Antigravity, Codex, Vision) as untrusted when crossing back to a parent Agent. Full Agent toolset stays intact.
3. **2C · Un-Injectable Guardrail Judge (Raw-User-Only Context):** A clean verifier running **outside the untrusted context** sees **only the append-only transcript of raw user utterances + tool names/proposed action** — *never* Agent-generated prose, webpages, screenshots, repos, logs, or tool outputs. This solves multi-turn context drift without re-opening indirect injection into the Judge, catching out-of-scope tool calls, anomalous exfil URLs/parameters, silent destructive/publish actions (`remove_app`, `share_app`, `deploy_backend`), and second-order sleeper writes into `diary.sqlite3`, `AGENTS.md`, or automations.

### Invariant 3 · Wire & At-Rest Confidentiality

Only the **phone, paired Mac, and explicitly chosen cloud providers** ever see user data:
- **Authenticated E2EE transport (zero downgrade):** Keep the solid `Ed25519 + X25519 + ChaCha20-Poly1305` core; ban `http://`/`ws://` relays, QR CRLF smuggling, and `VioletRelayOpen-`; add Ed25519 room auth + rotating HKDF epoch rooms on Chariot; require fresh nonce `PROBE`/`PROBE_ACK` before UDP path roaming; cap `Content-Length`, WS frames, and UDP fragment reassembly.
- **Hardware & Keychain secret custody:** Seal phone OAuth tokens, Ed25519 seed, and OS key in `StorageVault`; move Mac `local-mac-overlay.key` into macOS Secure Enclave / Keychain; enforce `umask 077`, atomic `0600` writes, and `O_NOFOLLOW`; stop logging pairing secrets to stdout; drop `-shieldDevKey` from plist; wipe transcripts and session state cleanly on sign-out.
- **Intentional cloud boundary & retention:** Never silently forward local Inkling turns to cloud ChatGPT; deterministically redact secrets (including `violet-agent:1?`, `ghp_`, `AKIA`, JWTs) before writing `diary.sqlite3`, `transcripts.py`, or Shield logs; expose an on-device Shield PII scrubbing switch and opt-in STUN; add retention caps for transcripts, `mic.wav`, and screenshots.

### Invariant 4 · Mac Zero-TCC / Micro-VM Containment

Protect the Mac host from untrusted coding agents, app builds, previews, `VioletGlass` pages, and bundled QEMU guests:
- **Zero-TCC XPC Helper / Apple `Virtualization.framework` Micro-VM:** Delete `/bin/sh <workspace>/build`. Rather than relying solely on deprecated `sandbox-exec` (Seatbelt), whose children can inherit `VioletAgent.app`'s macOS TCC grants (Microphone, Screen Recording, Accessibility), run `agent_build.py` (`runpy.run_path`, `cargo build`), `MacAppRunner`, Claude, and Antigravity inside a **zero-TCC XPC helper or `Virtualization.framework` micro-VM** with stripped parent env secrets.
- **Touch ID / User-Presence on Secure Enclave Signing:** Gate `local-mac-overlay.key` signing in Secure Enclave with Touch ID / user-presence so same-UID Mac malware cannot silently invoke the signing API.
- **Coding-Agent & Network Boxing:** Replace Antigravity's open tool catch-all with an explicit allowlist; fix `antigravity.mjs --sandbox` and `item/started` monitor normalization; route `VioletGlass` through a single-resolution IP-pinning proxy (ports 80/443 only, killing `WKContentRuleList` subresource SSRF and 60s DNS rebinding); block `127.0.0.0/8`, `::1`, RFC1918, and raw host UDP in `EmulatorNetRelay`; delete `emulator_apps_uninstall`'s hidden `target:"phone"` bypass; restrict `.http` control paths.
- **Local Daemon Hygiene:** Random 256-bit Bearer token on `NanoServer` (delete `"Bearer local"` and port-8080 hijacker auto-attach); Bearer auth + `Origin` check + connection cap on `LocalRelayServer`; per-user `0700` QMP/Unix socket dirs (`0600` + `getpeereid`); delete `BroAgent`'s insecure `LoopbackTrust` before any reuse.

### Invariant 5 · Cryptographic Supply-Chain Gate & Vetting Roadmap

- **Immediate cryptographic floor:** Pin exact 40-char git commits + local SHA-256 manifests + `*.safetensors`/JSON file allowlists for all 6 HuggingFace speech models and Inkling checkpoints; enforce `pip install --require-hashes` with a full lockfile (including `cryptography`); make `AppDirectory` fail-closed on Ed25519 + P-256 + SHA-256 for Python apps and unindexed repos; cryptographically sign `VGZ1` archives and block `/bin`/`/lib` overwrites; add monotonic `pubDate` freshness and off-host redirect pinning to Sparkle updates.
- **Expansive supply-chain roadmap:** Pinning is only the baseline (it prevents silent upstream swaps, not pre-existing trojans at pin time). Expand systematically into `cargo-vet` / `cargo-deny`, `build.rs` and proc-macro auditing, SLSA build provenance attestations, reproducible builds, and vetted model/crate registries.

---

## Part 4: Honest Residual Risk Boundary

Even with all 5 invariants fully implemented, three irreducible Agent-level tradeoffs remain and must be treated transparently:

1. **Semantically valid hijacks & user social engineering (Invariant 2 limit):** Because the Guardrail Judge never sees untrusted content, it cannot catch a hijacked payload inside a structurally valid tool call (e.g., an email injection steering the body of `send_email(to="bob", ...)` when the user asked to reply to Bob), nor a no-tool text reply trying to socially engineer the user into tapping "Allow" on an `OPEN_SYS` prompt. Without split-brain, a subtle injection that slips past the Judge also persists in the active session context.
2. **Bystander / room audio:** AEC cancels the phone's own speaker output, but a nearby TV or person in the room can still speak commands whenever the mic is hot unless activation requires push-to-talk or speaker verification.
3. **Explicitly trusted cloud providers & traffic metadata:** Whenever a user uses cloud LLMs (rather than local Inkling / local Mac models), the chosen provider receives plaintext prompts, screenshots, and code; network/Chariot observers still see connection timing and packet-size metadata.

*(Physical-access / unlocked-bootloader risk is tracked separately at the OS hardware layer in [PR #561](https://github.com/Immortal-Protocols/VioletOS/pull/561) WS2 M1.)*

---

## Part 5: Phased Execution Plan

### Phase 0 · Immediate Hole Plugging (Parallel, 1–2 Weeks)
- Kill `Kind::Sys` newline injection, `remove_app` silent wipe, `emulator_apps_uninstall` `target:"phone"`, `/tmp/.faceplate-send` auto-submit, `set agent.cmd`, unauth `:7842` Glass, `MacAppBuild` `/bin/sh <workspace>/build`, `NanoServer` `"Bearer local"` + port-8080 attach, `LocalRelayServer` unauth, and plaintext `http://`/`ws://` relays + QR CRLF.
- Wire `screen_share_target_allowed` across `snapshot`, `gesture`, `ui_tree`, and `app_api`; default screenshots OFF; gate `Kind::Mic` on foreground/lock; sign/restrict `VGZ1` (no `/bin`/`/lib` overwrite); isolate `caps:llm` (zero-tool without `Cap::Net`, thread/rate caps); fix `antigravity.mjs` `--sandbox` + `item/started`.
- Pin all 6 HF speech models (40-char commit + SHA-256 + file allowlist), lock `setup.sh` with `pip --require-hashes`, make `AppDirectory` fail-closed, and add nonce `PROBE`/`PROBE_ACK` + size caps on PhoneLink UDP/HTTP/WS.
- Add real indirect prompt-injection regression tests to `apps/open/agent/src/chat_adversarial.rs`.

### Structural Milestones (A1–A5)
- **A1 · `OPEN_AGENT` Cutout & `OPEN_SYS` Secure Input:** Spawn dedicated `OPEN_AGENT` seL4 badge, prove isolation in `cap_verify` **Theorem G**, move passwords/passkeys/OAuth exclusively into `OPEN_SYS` Trusted UI + `Display` `FLAG_SECURE` blanking, implement `agent-apps` zero-tap namespace + `OPEN_SYS` proposal-only escalation gate (including privileged-app rug-pull protection).
- **A2 · Input Hygiene & Un-Injectable Guardrail Judge:** Ship structured spotlighting + hidden DOM/UI stripping + stderr scrubbing across all unavoidable ingress vectors, plus the raw-user-only Guardrail Judge gating tool calls and `diary.sqlite3`/`AGENTS.md`/automation writes.
- **A3 · Confidentiality & Key Custody:** Move phone Agent secrets into `StorageVault`, move Mac `local-mac-overlay.key` into Secure Enclave with Touch ID user-presence, add Chariot Ed25519 + rotating epoch rooms, deterministic secret redaction, clean sign-out wipes, and retention caps.
- **A4 · Mac Zero-TCC / Micro-VM & Network Boxing:** Move builds, `MacAppRunner`, and coding agents into a zero-TCC XPC helper or `Virtualization.framework` micro-VM; ship single-resolution IP-pinning proxy for `VioletGlass` and loopback/RFC1918/UDP blocks in `EmulatorNetRelay`; move QMP sockets to `0700` dirs.
- **A5 · Expansive Supply-Chain Vetting:** Roll out `cargo-vet`/`cargo-deny`, `build.rs`/proc-macro audits, Sparkle anti-freeze/redirect pinning, SLSA provenance attestations, and reproducible builds.
