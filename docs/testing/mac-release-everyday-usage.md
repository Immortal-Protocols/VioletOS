# Mac Release Everyday Usage Acceptance Suite

Repeatable everyday-usage regression and acceptance verification for an exact signed `Violet Agent.app` macOS release candidate.

Tooling:
- Runner & verifier: [`tools/ui_eval/run_mac_release_usage_acceptance.py`](../../tools/ui_eval/run_mac_release_usage_acceptance.py)
- Offline self-tests: [`tools/ui_eval/test_mac_release_usage_acceptance.py`](../../tools/ui_eval/test_mac_release_usage_acceptance.py)
- Shared harness: [`tools/ui_eval/ui_eval_harness.py`](../../tools/ui_eval/ui_eval_harness.py)

## Rules & Guardrails

- **Exact signed candidate only:** Point `--app` at the staged signed candidate bundle (for example `build/release-mac/Violet Agent.app`). The runner refuses `/Applications/Violet Agent.app` and refuses `~/Library/Application Support/Violet Agent`.
- **1.4.13 chat storage & exact APIs:** Reads unified chats from `chats/state.json` → `chats/<current>.json` (not legacy `chats.json`) and uses verified `CapabilityCatalog.swift` control endpoints (`/v1/status`, `/v1/start`, `/v1/screenshot`, `/v1/os/reset`, `/v1/ui/mac/send-chat`, `/v1/apps*`).
- **Evidence validated, not self-declared:** `record-live` rejects bare `--status PASS` flags. It validates actual artifacts: non-blank screenshots, visible before/after diffs (catching stale/old frames), OS-edit change + restoration diffs, 4-stage screen-share non-blank & distinct transitions, log/chat leakage & model-honesty audits, and functional behavior proof that generated apps perform what was requested (not just launch — e.g. score progression/persistence for games, audible playback for music apps).
- **Strict evidence classes:** Mock, host-unit, or isolated Preview runs **never** satisfy `live_hardware` cases. Missing or unexecuted cases stay explicitly `UNRUN` (overall verdict `INCOMPLETE`, exit code `2`).
- **Provenance & staleness:** Every report captures `CFBundleShortVersionString`, `CFBundleVersion`, `VioletSourceCommit`, `Contents/MacOS/Violet Agent` SHA-256, signing metadata, and physical phone OS (`--phone-os`). Rebuilding the binary or changing phone OS marks prior `PASS` entries `STALE`.
- **No recursive full suites:** `MacChatHost` (`mac-chat`) is explicitly excluded.
- **Zero credential copying:** Isolated Preview runs use a disposable `--support-dir` under `--out-dir` and pass `VIOLET_AGENT_CODEX_HOME` directly when needed.

## 1. Safe Offline Self-Tests

Verify the acceptance tooling, API catalog parity, and harness without touching any installed app, user profile, or handset:

```sh
/usr/bin/python3 -m unittest tools/ui_eval/test_mac_release_usage_acceptance.py -v
/usr/bin/python3 tools/ui_eval/test_ui_eval.py
```

## 2. Run Automated Candidate & Isolated Preview Checks

Run bundle integrity (`codesign --verify --deep --strict`, `companion/mac/scripts/scan_macos_bundle.py`, `companion/mac/scripts/check_app_starts.py`) and safe targeted offline regressions (`test_local_inkling.py`, `test_phone.py`, `ModelSelectionHost`, `CodexBuilderPermissionsHost` — never `MacChatHost`):

```sh
/usr/bin/python3 tools/ui_eval/run_mac_release_usage_acceptance.py run \
  --app /path/to/staged/Violet\ Agent.app \
  --out-dir build/mac-usage-acceptance \
  --phone-os "<phone-os-version>"
```

Add `--include-preview` (and optional `--codex-home` / `--capacity-script`) to execute isolated Preview automation in a fresh `--support-dir`:

```sh
/usr/bin/python3 tools/ui_eval/run_mac_release_usage_acceptance.py run \
  --app /path/to/staged/Violet\ Agent.app \
  --out-dir build/mac-usage-acceptance \
  --phone-os "<phone-os-version>" \
  --include-preview \
  --codex-home "$HOME/Library/Application Support/Violet Agent/Codex" \
  --capacity-script /path/to/isolated_capacity_check.py
```

Outputs:
- `build/mac-usage-acceptance/acceptance-report.json` (provenance, audits, and per-case results)
- `build/mac-usage-acceptance/acceptance-summary.md` (concise Markdown table showing `PASS`, `FAIL`, `UNRUN`, `STALE`, `BLOCKED`)

## 3. Everyday-Usage Acceptance Matrix

| Case ID | Required Class | What It Proves |
| --- | --- | --- |
| `candidate_bundle_integrity` | `static_bundle` | Exact candidate version/build/commit/Mach-O SHA-256, strict `codesign`, `scan_macos_bundle.py`, `check_app_starts.py`. |
| `targeted_host_regressions` | `host_unit` | Offline unit checks for no `web.run` 400, no silent wrong model, no `Route: codex` leakage, composed `look_at_screen` & denial/revocation (excludes `MacChatHost`). |
| `preview_connection_chat_and_layout` | `isolated_preview` | Isolated candidate connection/chat smoke, model honesty, zero `Route: codex` leakage in `chats/state.json` → `chats/<current>.json`, and non-overlapping chat text boxes. |
| `preview_local_inkling_capacity_and_update` | `isolated_preview` | Real local Inkling Mac Python build into Preview: (a) at capacity → actionable failure preserving existing apps & saved data; (b) valid same-app update at capacity preserving saved data; (c) clean install when free; (d) generated app performs its requested behavior (not launch-only). |
| `preview_reversible_os_edit` | `isolated_preview` | Reversible isolated Home visual edit in Preview only (never promoted to physical phone): baseline PNG → edited PNG (visible delta) → `/v1/os/reset` → restored PNG matching baseline. |
| `preview_game_addition` | `isolated_preview` | Game addition in isolated Preview: (a) **Games / Store / Arcade** (`Get Dead West` at 31/31 full capacity → actionable app-slot-limit error instead of Shared-RAM VBDL1 timeout, then installs & opens after freeing slots); (b) **Mac-chat game build** (`Moon Pop` workflow) builds in the normal managed app workspace (`phones/<emu>/workspace` or `mac-builds/<id>`) via `emulator_apps_build` with zero `workspacePath must reside inside a managed workspace` error or fallback to `os-workspace/apps/open/<name>`, and requested gameplay works. |
| `live_game_addition` | `live_hardware` | Adding a game to the paired physical Violet (Mac **Games** with *Also on handset* / *Review & Send*, or phone **Store** → **Arcade**): verifies handset delivery (not Preview-only), non-blank launch, and gameplay (`--before-after`, `--behavior-proof`, `--log`). |
| `live_python_to_native_send_to_phone` | `live_hardware` | Updating an installed Python app replaced by a native Preview build through **Send to Phone**: verifies zero `emu-fast` refusal, zero stale Python re-install, correct new native version running on phone (`--promotion-proof`, `--before-after`, `--log`), and requested behavior works (`--behavior-proof`). |
| `live_python_app_launch_stability` | `live_hardware` | Installed Python app launch stability (Christmas Radio SHS5 v22 regression): verifies actual launch after install succeeds, non-blank drawing distinct from Home, continued foreground (`--launch-proof`), catches immediate return to Home, rejects stale logs, and surfaces any Python `Traceback` / `ModuleNotFoundError` / non-zero `exit status` from `fogona-host all`. |
| `live_paired_preview_inventory` | `live_hardware` | Cold start and reconnect against the same physical handset. Capture actual online app inventories from phone and Preview, with stale Preview-only apps present before each sync. Verify exact app-name equality after sync. A matching cached generation never satisfies this case. |
| `live_connection_and_chat` | `live_hardware` | Physical Violet paired with the exact signed candidate: connection + ordinary chat turn, no silent wrong model, no `Route: codex` leakage, no overlapping chat text. |
| `live_chatgpt_app_lifecycle` | `live_hardware` | Physical Violet under ChatGPT: request actually starts, builds (no `web.run` 400), installs, performs requested behavior (e.g. score increments on tap / audible playback for music), modifies & updates same app, and preserves saved state. |
| `live_violet_hybrid_app_lifecycle` | `live_hardware` | Physical Violet under Violet hybrid (Inkling 2 Mini → Codex builder): request starts, builds (no `web.run` 400), installs, and performs requested behavior with zero `Route: codex` leakage and no silent wrong model. |
| `live_screen_share_gpu_current` | `live_hardware` | Physical Violet on-demand `look_at_screen` (composed display capture) across Settings, Home, app switch, and Arrakis live GPU — all 4 frames non-blank and current (distinct across transitions). |
| `live_screen_share_denial_revocation` | `live_hardware` | Physical Violet screen sharing denial and revocation (Settings revoke or unpair): explicit denied/revoked error, zero frames captured after denial/revocation, `screen_share_status` reports `sharing: false`. |

## 4. Recording & Validating Live Hardware Evidence

Record live handset checks against the exact signed candidate; `record-live` validates the underlying logs, screenshots, and functional behavior proof JSON:

```sh
# Example: record physical Violet ChatGPT lifecycle (requires log, before/after PNGs, and behavior proof)
/usr/bin/python3 tools/ui_eval/run_mac_release_usage_acceptance.py record-live \
  --report build/mac-usage-acceptance/acceptance-report.json \
  --case live_chatgpt_app_lifecycle \
  --status PASS \
  --evidence-class live_hardware \
  --phone-os "<phone-os-version>" \
  --phone-board fogona \
  --log build/mac-usage-acceptance/evidence/chatgpt_agent.log \
  --before-after v1_play=build/mac-usage-acceptance/evidence/v1_open.png:build/mac-usage-acceptance/evidence/v1_played.png \
  --before-after v2_play=build/mac-usage-acceptance/evidence/v2_open.png:build/mac-usage-acceptance/evidence/v2_played.png \
  --behavior-proof build/mac-usage-acceptance/evidence/chatgpt_behavior.json \
  --notes "Installed, played 0->3, updated +5/tap, preserved saved score 3->18."

# Example: record on-demand screen sharing across all 4 required stages (non-blank & distinct check)
/usr/bin/python3 tools/ui_eval/run_mac_release_usage_acceptance.py record-live \
  --report build/mac-usage-acceptance/acceptance-report.json \
  --case live_screen_share_gpu_current \
  --status PASS \
  --evidence-class live_hardware \
  --phone-os "<phone-os-version>" \
  --phone-board fogona \
  --screen-share-frame settings=build/mac-usage-acceptance/evidence/ss_settings.png \
  --screen-share-frame home=build/mac-usage-acceptance/evidence/ss_home.png \
  --screen-share-frame app_switch=build/mac-usage-acceptance/evidence/ss_app_switch.png \
  --screen-share-frame arrakis_gpu=build/mac-usage-acceptance/evidence/ss_arrakis_gpu.png \
  --notes "All 4 composed display captures non-blank and current."
```

Behavior proof JSON schema (`--behavior-proof`):

```json
{
  "requested_behavior": "tap game increments score (+1 v1, +5 v2) and preserves saved score",
  "observed_outcome": "v1 progressed 0->3; v2 updated in place and progressed 3->18",
  "verified": true,
  "launch_only": false
}
```

Python → native Send to Phone proof JSON schema (`--promotion-proof`, required for `live_python_to_native_send_to_phone`):

```json
{
  "app_name": "littl_xmas",
  "before_format": "python",
  "after_format": "native",
  "before_sha256": "<sha256-of-old-python-app>",
  "after_sha256": "<sha256-of-new-native-elf>",
  "after_artifact_path": "<managed-workspace-native-elf-not-emu-fast>",
  "verified_on_phone": true
}
```

Installed Python app launch & continued foreground proof JSON schema (`--launch-proof`, required for `live_python_app_launch_stability`):

```json
{
  "app_name": "christmasrad",
  "phone_key": "SHS5",
  "phone_os": "v22",
  "install_succeeded": true,
  "launched_at": "2026-12-25T16:15:00Z",
  "log_captured_at": "2026-12-25T16:15:04Z",
  "sustained_after_ms": 2500,
  "foreground_after_launch": "christmasrad",
  "foreground_sustained": "christmasrad",
  "home_screenshot": "home.png",
  "launch_screenshot": "christmasrad_launch.png",
  "sustained_screenshot": "christmasrad_sustained.png",
  "log_path": "fogona_host_all.log"
}
```

## 5. Final Verification Against the Exact Candidate

Re-verify the report before sign-off so any rebuilt binary or changed phone OS immediately flags stale evidence:

```sh
/usr/bin/python3 tools/ui_eval/run_mac_release_usage_acceptance.py verify \
  --report build/mac-usage-acceptance/acceptance-report.json \
  --app /path/to/staged/Violet\ Agent.app \
  --phone-os "<phone-os-version>" \
  --write
```

Exit codes:
- `0`: All 13 cases `PASS` with matching candidate hash and phone OS.
- `1`: One or more cases `FAIL` (including evidence/audit failures or evidence-class violations).
- `2`: `INCOMPLETE` (one or more cases `UNRUN`, `STALE`, or `BLOCKED`).
- `3`: Safety or policy guardrail violation (for example passing `/Applications/Violet Agent.app` or attempting to record Preview evidence as `live_hardware`).

## Paired Preview inventory regression

Run this case on every signed release candidate through normal pairing. Before both a cold Preview start and a disconnect/reconnect, seed the disposable Preview with an app absent from the physical phone. Capture the inventories before and after sync, including built-in apps in both inventories. Keep local drafts in their separate draft workspace when testing mirrored phone contents.

Record the case with `record-live --case live_paired_preview_inventory --status PASS --evidence-class live_hardware --phone-os v22 --inventory-proof /path/to/inventory-proof.json` and the usual `--report` argument. The proof references captured JSON files relative to its own directory.

```json
{
  "phone_key": "actual-paired-handset-key",
  "stages": [
    {"stage": "cold_start", "preview_before_inventory": "cold-before.json", "phone_inventory": "cold-phone.json", "preview_inventory": "cold-after.json"},
    {"stage": "reconnect", "preview_before_inventory": "reconnect-before.json", "phone_inventory": "reconnect-phone.json", "preview_inventory": "reconnect-after.json"}
  ]
}
```

Each inventory capture contains `source` (`physical_phone` or `mac_preview`), the actual `phone_key`, `captured_at`, `online: true`, and the captured `apps` array with each app's `name`. Save inventories from live device and Preview responses. The verifier rejects absent stages, a different handset, extra or missing apps, and a run whose before capture never contained stale apps. Offline self-tests exercise these failures permanently. A release with this case unrun remains incomplete.

## Physical side-button voice: natural foreground-app edits

Run `live_physical_side_button_this_app` on each candidate. This is a **live hardware** check, not automated phone interaction. Open an owned app on the actual Violet, make and save meaningful progress, then physically press its side button and make a natural spoken request, such as “Can you make the numbers bigger?” The request can imply the foreground app; the literal words “this app” are not required. Capture the actual handset microphone audio, recognition, foreground-app context, runtime project routing and task/build IDs. Verify the installed change by playing it, with the original project/package and saved progress retained. If the chosen route creates a separate fork, verify distinct identities and that the original source, behavior and progress remain unchanged.

The first attempt must be uncoached: ask as an ordinary person would, without package IDs, app names, source paths, or instructions to build, install, use a tool, or choose a route. Record that first request and outcome even when it fails. Keep any retries or coached diagnostics in separate attempts with their own button event, turn IDs, audio and evidence; a successful retry does not replace the first-attempt result.

A Preview run, typed request, injected side-button event, Mac-microphone-only run, or launch-only check does not pass this case. Record an injected-button diagnostic separately; never relabel it physical. A human must observe the real button press; the auditor validates the observation record and correlated runtime evidence, but cannot independently prove physical actuation from software logs alone.

Use `record-live --case live_physical_side_button_this_app --evidence-class live_hardware --this-app-proof proof.json` with the ordinary candidate/phone-OS arguments, `--before-after` phone screenshots and `--behavior-proof` functional evidence. Without these, PASS is rejected. Leave it UNRUN when the actual hardware/voice flow was not exercised.

The proof bundle stays together in one directory. `proof.json` contains `candidate_binary_sha256`, `phone_key`, `phone_os`, and relative artifact paths named `physical_observation`, `handset_audio`, `before`, `trigger`, `recognition`, `routing`, `install`, `after`. Audio must be a nonempty real WAV recording from the handset. Observation is JSON `{ "observer": "tester", "verified": true, "actuation": "physical_side_button" }` recorded by the person who witnessed the press.

Each of the six event artifacts is captured JSON with `source: "physical_phone"`, the same `phone_key` and `candidate_binary_sha256`, and strictly increasing UTC `captured_at` timestamps. Preserve the raw logs/captures alongside these extracted records; do not fill missing observations from expected behavior.

| Artifact | Additional captured fields |
| --- | --- |
| before | `foreground: true`, `project_id`, `package`, nonzero `saved_progress`, measured `function_value` |
| trigger | `input_origin: "physical_side_button"`, `event_id` |
| recognition | `input_origin: "handset_microphone"`, matching `trigger_event_id`, `turn_id`, nonempty spoken `transcript` (natural implicit references are accepted) |
| routing | matching `turn_id`, `source_project_id`, `owner_id`, `ownership: "owned"`, actual `provider`/`model`, `task_id`, `target` equal to handset key, `mode: "owned_update"` or `"separate_fork"` |
| install | matching `task_id`, `build_id`, `acknowledged: true`, handset `target`, installed `project_id` and `package` |
| after | `foreground: true`, installed identities, unchanged `saved_progress`, changed measured `function_value` |

For a fork, also supply `original_after`: a later physical capture matching the original `project_id`, `package`, `source_sha256`, progress and function value. Include `source_sha256` in `before` too. The new fork must have a different project ID and package. Existing screenshot and behavior auditors remain mandatory: metadata alone is insufficient proof that the installed app works.
