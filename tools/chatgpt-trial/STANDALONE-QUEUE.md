# Standalone Violet work queue

Branch: work/phone-git-probe. Only SGL3, direct device tools. Preserve account, apps, data, permissions and both Violet slots. No push/merge. Current authorization permits necessary temporary app-test boots on verified SGL3 with sign-in, work and recovery preserved. It forbids flashing, slot changes, applying candidate OS mods, signing-key changes, destructive actions, Shield disabling and credentials handling. OS-mod experiments stay build-only. Stage/test changes in host and emulator before a physical app-test image refresh.


## Current state

- Physical SGL3 temporary lab20, USB session 6405009176771 at 0x05100000, Home, signed in. Python counter qaorbit at seven, three durable Git commits. C qacnext and Rust qarustnext launched and responded to touch.
- Parser, source ownership, Python Git, C and Rust integration committed locally through 10dd84b9. No merge/push. Native Tools package contains verified C/Rust assets, initially provisioned by Mac USB; generated app compile/package/install ran on phone.

## Active order

| Item | Status and evidence | Next action / blocker |
| --- | --- | --- |
| 1. OS artifact build | Existing A/B owner-signed Try/Keep researched; no OS mod through chat. os-mod-research/README.md | PASSED phone assembly/readback: 39,186,432-byte boot-v4 with Home note, hash matches host reference; no sign/apply/boot. Evidence os-mod-research/artifact-proof. Full source compilation blocked on complete toolchain; proceed native lifecycle. |
| 2. Native lifecycle | C/Rust create→compile→approve→install→launch/touch physically passed. signed-chat/native-c and native-rust | Extend same-project editing, program/source verification, Git history and exact restore. Host/emulator first; temporary physical app-test boot permitted after host/emulator verification. |
| 3. Real native projects | Night Gates full Rust and Arrakis/Pluck C previously tool-tested on phone. native-worker and real-apps reports | Reconcile prior evidence, test Cargo/std/multi-file/dependency feasibility and Store source/mod orchestration. Do not count tool-only as chat. |
| 4. Provisioning/Git | Official Rust download and real command/library Git probes passed; supported ownership fixes documented. Git history now in-process standard objects | Audit clean preinstalled/offline startup, tool updates, capacity/failed downloads and production image gaps. Do not disable Shield. |
| 5. Chat parity | Python lifecycle, context, sourced searches, Open approval passed; C/Rust creation passed | Audit attachments, controls, cancellation, retries/network behavior, persistence and mic dictation. Work on unblocked items and identify explicit gaps. |

## Fifteen-capability audit carried forward

| Capability | Coverage | Remaining gap |
| --- | --- | --- |
| ChatGPT login | Physical user's own sign-in, survives temp image boots | Browser first-use provisioning, broader accounts; no credential handling |
| Text conversation | Physical greeting/followup/recent context | Durable transcript/account boundaries |
| Web search | Physical sourced answers, earlier live route probes | Independent search invocation telemetry/accuracy and search→phone app integration |
| Create/edit Python apps | Physical counter repeated updates and persisted count | Broader apps/dependencies/error cases |
| Approved installation | Physical Python/C/Rust, exact native output verification | Broader interrupted install/recovery coverage |
| Project history | Physical Python three real Git commits, cancel/restore/reboot passed; desktop interoperability host tests | Native lifecycle/history integration |
| Original protection | Python current source checks; native create-only refuses existing names | Store private fork/source provenance |
| Native games | C and no_std Rust chat sample passed; full game tool probes exist | Cargo/std/multi-file/assets and real chat game build |
| Voice input | Prior local Whisper emulator probes | Dictation assessment only; live voice deferred |
| Spoken replies | Phone audio works separately | Direct-chat TTS integration, deferred |
| Device actions/controls | Open card works; Calculator absent, Settings cancel and counter Open tested | Shared control tools/app APIs/capability approvals |
| Store/modding | Independent Store works | Model source acquisition, private fork and original isolation, native history |
| Installed-app model calls | Existing paired protocol exists | Direct-account per-app routing/scope |
| OS development | Existing updater supports owner Try/Keep/Go Back on dedicated Play A/B | Phone build pipeline, provenance, signing/UI integration; no apply tests authorized |
| Publication/memory/continuity | Network available, source/Git durable, Mac pairing retained | Separate GitHub auth (no publication authorized), durable chat, Mac/phone ownership reconciliation |

## Milestone ledger

- 5ecd2238: completed streamed tool calls preserved/deduplicated; metadata-only live diagnosis.
- 1b8ad0ab: /data/agent.projects ownership fixed, pairing file preserved.
- 612250dc: approved real Git history and exact Python restore; physical reboot durability.
- 7269ff65: imported fixed C/Rust build worker.
- c55b9b9f: signed-in phone C create/build/install/launch/touch proof.
- 10dd84b9: signed-in phone Rust create/build/install/launch/touch proof; C/counter/Git preserved.

Update this file after each new milestone with exact device/emulator/host coverage, evidence, blockers and next action. An audit is not proof of a working UI path.

- OS artifact milestone: phone-only image assembly/readback passed with prebuilt kernel/services inputs; signed-in OS orchestration and full source rebuild remain unproven. No updater invocation.
