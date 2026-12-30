# RFC: VioletOS Security & Privacy Audit, Target Architecture, and Execution Plan

**Status:** Draft RFC (December 30, 2026)  
**Scope:** End-to-end security and privacy posture across all six layers of VioletOS — Moto G Play 2024 (`fogona`, primary AArch64 handset), Moto G Pure (`ellis`, legacy AArch64/AArch32 handset), QEMU, iOS Phone Internet companion, Mac Violet Agent companion, and Chariot Relay.

---

## Executive Summary

VioletOS has strong microkernel-level building blocks: seL4 hardware address spaces, formally verified `frames.rs` and `vma.rs` W^X with 47-bit AArch64 ASLR in `procmgr`, formally verified `scene.rs` band/touch isolation in Display, LE Secure Connections–only Bluetooth SMP, a fail-closed WireGuard kill switch, per-client Adreno SMMU CB0 isolation for signed Vulkan programs, and a clean local-only crash-reporting design ([reporting.md](reporting.md)).

However, an end-to-end code audit reveals **21 violated and 6 partially satisfied high-level security policies out of 28** (only **1/28** fully satisfied today). Four structural decisions — plus a set of severe code-level holes and doc-vs-code contradictions — undermine the microkernel's security promise in practice:

1. **A 71 KLOC monolithic Open Runtime** sits as a single-badge blind-trust broker above sibling services (`files`, `net`, `procmgr`, `sentinel`, `display`, `gpu`), giving fault containment without real privilege separation.
2. **Unlocked bootloaders and zero hardware root of trust** (plaintext `ROOT_SECTOR`, PBKDF2, zero RPMB usage) make physical-access security theater — despite Fogona already running Qualcomm QSEE `keymaster64`, Gatekeeper, and a UFS RPMB listener in the tree.
3. **Convenience defaults quietly defeat our own security controls** (`auto_apps = true`, `ask_internet = false`, default-allow `/dev/violet/sys`, Shield exemptions for built-in browsers, unsigned Store apps, open `VioletRelayOpen-` Wi-Fi AP).
4. **Unisolated peripheral DMA (`S2CR = 1 << 16` SMMU bypass on Fogona WLAN/IPA, unisolated USB/UFS/Camera) and Fogona bypassing `kernel/sel4/delta.py`** allow peripheral firmware or unprivileged open apps (`KernelPrinting=ON` `0x04`/`0x06`) to bypass seL4 isolation directly.

This RFC documents the verified audit findings, aligns both the **Current State** and **Target Architecture** across six layers and 28 explicit policies, and proposes **three parallel execution workstreams** to move from **1/28 → 28/28** (with 8 policies formally proved in CI and 5 silicon-enforced).

---

## Architecture Diagrams

### Diagram 1: Current System, Verified Flaws & Policy Scorecard (1/28 Full · 6 Partial · 21 Violated)

![VioletOS Current Security and Privacy Architecture, Flaws Map, and 6-Layer Policy Scorecard](security-privacy-current.svg)

### Diagram 2: Target Hardened & Privacy-First Architecture (28/28 Met · 8 Formally Proved ★ · 5 Silicon-Enforced ◆)

![VioletOS Target Hardened Security and Privacy Architecture and 6-Layer Policy Matrix](security-privacy-target.svg)

---

## Part 1: The Four Structural Decisions Hurting Us Most

### 1.1 Microkernel Complexity With a 71 KLOC Monolith on Top

Splitting `procmgr`, `sentinel`, `files`, `net`, `bluetooth`, and `gpu` into separate seL4 processes gives **fault containment**, not **privilege separation**, because every sibling service blindly trusts one 70,970-line process ([runtime/open](../runtime/open)) operating under one seL4 badge (`OPEN_APPS`):

- **File Bridge** ([services/files/server.rs:76-88](../services/files/server.rs#L76-L88)) grants unrestricted `/data` R/W when Open Runtime passes `owner == ""`, proxies `VAULT_UNWRAP`/`APPS_SEAL` (`server.rs:580-615`), and allows raw sector overwrites of the installed-apps extent (`server.rs:622-637`).
- **Sentinel** ([system/sentinel/engine.rs:102-177](../system/sentinel/engine.rs#L102-L177)) is a pure advisory oracle: Open Runtime supplies `owner`/`origin`/`manifest`/`path`, can skip asking Sentinel, and can call `OP_RECORD` (`engine.rs:163`) with no Display proof to mint sealed grants.
- **Process Manager** ([system/procmgr/server.rs:451-507](../system/procmgr/server.rs#L451-L507), [procmgr.rs:764-769](../system/procmgr/procmgr.rs#L764-L769)) allows Open Runtime to `READ`/`WRITE`/`ADD_CODE`/`POKE_CODE` into any running app (including `pinned()` trampoline pages) and unchecked `SHM_READ`/`SHM_WRITE`/`SHM_MAP` (`server.rs:849-895`).
- **Display / Compositor** ([system/compositor/server.rs:1218-1315](../system/compositor/server.rs#L1218-L1315)) sets `SnapshotState::Approved` whenever Open Runtime sends `SNAPSHOT_BEGIN_GRANTED`, bypassing Display's own user-consent check.
- **Formal verification gap:** The README's Kani badge covers only the 839-line [runtime/router.rs](../runtime/router.rs), which treats all 71 KLOC of Open Runtime as one opaque badge. Meanwhile all system services load at fixed static VAs (no ASLR) with C glue compiled `-fno-stack-protector -fno-pic`.

**Target direction:** Keep Open Runtime's valuable Shield/lifecycle chokepoint for untrusted apps, but **split it into two kernel-badged instances of the same binary** — `OPEN_SYS` (`Home`, `Settings`, `Agent`, `Store`) and `OPEN_APP` (`Ladybird`, Store apps, Agent-built apps, `BitChat`, `Music`; optional 3rd `OPEN_BROWSER` badge for Ladybird) — enforce caller badges and Display-minted grants in every sibling service, and formally verify Open Runtime's pure-Rust policy and parser cores in CI.

### 1.2 Unlocked Bootloaders & Missing Hardware Root of Trust

- Both handsets boot unlocked ([hardware-root-of-trust.md](hardware-root-of-trust.md), [fogona-bootloader-lock.md](fogona-bootloader-lock.md)), and Fogona's loader lacks even self-checking `VBM1` signature verification ([targets/moto-g-play-2024/loader/loader.c:1553-1883](../targets/moto-g-play-2024/loader/loader.c#L1553-L1883)).
- Even with USB access OFF and the phone LOCKED, USB commands `0x5e` ([usb_access.h:65](../targets/moto-g-play-2024/usb_access.h#L65)) and `0x70` ([gate.rs:18](../services/usb-diagnostics/gate.rs#L18)) reboot straight into unlocked Fastboot.
- Storage's root key sits plaintext in `ROOT_SECTOR` (1112–1113, [mount.rs:165-193](../services/storage/mount.rs#L165-L193)); passcodes use non-memory-hard PBKDF2-HMAC-SHA-256 (~1 s CPU, [kdf.rs:21-35](../services/storage/crypt/kdf.rs#L21-L35)), allowing offline GPU cracking of 4-digit PINs in <1 s, 6 digits in ~1–2 min, and 8 digits in hours. Restoring flash sectors 8–9 resets the software retry counter.

**Target direction (Fogona already has the plumbing!):**
1. **Immediate TEE integration (even before relocking):** Split [targets/moto-g-play-2024/fingerprint.rs](../targets/moto-g-play-2024/fingerprint.rs)'s working Qualcomm QSEE `keymaster64` + Gatekeeper + `LID_RPMB` client into a minimal `services/tee`. Wrap Storage's root key under QSEE's Hardware Unique Key, wire the user's real passcode into Gatekeeper (`uid=9999`, eliminating hardcoded `"violet"` and giving RPMB-persisted hardware retry throttling), upgrade KDF to Argon2id, and use Keymaster `TAG_ROLLBACK_RESISTANCE`.
2. **Locked boot on Fogona:** Verify `frp` "OEM unlocking" recovery on one sacrificial XT2413-2, run the 8-step `avb_custom_key` yellow-lock experiment in [fogona-bootloader-lock.md](fogona-bootloader-lock.md), and confirm ABL passes `(deviceLocked=true, verifiedBootKey)` to `keymaster64`.
3. **Moto G Pure (`ellis`):** Treat transparently as a legacy/dev target without physical-access guarantees (mitigated with Argon2id + disabling locked Fastboot reboot).

### 1.3 Convenience Defaults Quietly Defeating Our Security Model

- `ask_internet` defaults to `false` ([runtime/open/manifest.rs:82,161-167](../runtime/open/manifest.rs#L82)), silently overriding Sentinel's `Cap::Net` `Decision::Ask` to `Allow`. `serve: lan` and `serve: apps` bypass Sentinel entirely ([sockets.rs:145-153](../runtime/open/sockets.rs#L145-L153)).
- `auto_apps` defaults to `true` ([apps/open/agent/src/main.rs:433,1576](../apps/open/agent/src/main.rs#L433)), granting the paired Mac silent native ELF/Python RCE while Mac coding agents run with `approvalPolicy: "never"` and auto-search public GitHub repos ([conductor.py:31](../companion/mac/voice/violet_voice/conductor.py#L31)).
- Both `decide::sys_cap` ([decide.rs:213-227](../system/sentinel/decide.rs#L213-L227)) and `sysui::may` ([sysui.rs:519](../runtime/open/sysui.rs#L519)) are **default-allow**.
- Built-in `Origin::Image` apps (including Ladybird Browser) and foreground apps are exempt from Violet Shield `Mode::Enforce` / rate limits ([shield.rs:386](../runtime/open/shield.rs#L386)).
- Third-party Store apps are unsigned, trusting GitHub accounts + HTTPS alone ([store-releases.md:107-115](store-releases.md#L107-L115)).

### 1.4 Unisolated DMA, Kernel Governance Bypass & Proprietary Blobs

- **DMA bypasses seL4's CPU MMU:** On Fogona, [loader.c:926-933](../targets/moto-g-play-2024/loader/loader.c#L926-L933) sets `S2CR = 1 << 16` (**full SMMU bypass**) for `ipa_smmu_wlan` (`0x141`) and `ipa_smmu_uc` (`0x142`), and USB DWC3, UFS, and Camera DMA are unisolated. On Ellis, only Display has M4U ([supervisor.c:2858-2864](../system/supervisor/supervisor.c#L2858-L2864)).
- **Fogona bypassed `kernel/sel4/delta.py`:** Unlike Ellis/QEMU, Fogona builds with `KernelPrinting=ON`, `KernelIRQReporting=ON`, and `KernelAllowSMCCalls=ON` even in `VIOLET_RELEASE=1` ([targets/moto-g-play-2024/build.py:183-190](../targets/moto-g-play-2024/build.py#L183-L190)), with zero SMC-site disassembly check and `halt()` inside `handleDoubleFault()` ([fogona-reset.patch:23-29](../targets/moto-g-play-2024/fogona-reset.patch#L23-L29)).
- **Unrestricted `FINGERPRINT` SMCs:** 14 badged `seL4_CapSMC` caps ([fogona_supervisor.h:2955-2986](../targets/moto-g-play-2024/fogona_supervisor.h#L2955-L2986)) check only `x0 == badge` and validate zero physical-address arguments in `x1..x7` (`SHMBRIDGE_CREATE` / `QSEOS_APP_SEND` = TrustZone DMA).
- **Advisory firmware pinning:** `allow_any_signed_modem=True` is default and not rejected in `refuse_release_options()` under `VIOLET_RELEASE=1` ([build.py:386-419,1244](../targets/moto-g-play-2024/build.py#L386-L419)), leaving `wlanmdsp.mbn` and UFS `ipa_fws` unhashed while 1,677 LOC freestanding C ([ufs_fw.c](../targets/moto-g-play-2024/loader/ufs_fw.c)) parses GPT/ext4/ELF at EL1 before seL4 starts.

---

## Part 2: Complete Verified Vulnerability & Privacy Audit

### Critical Findings

| # | Area | Finding | Citations |
| --- | --- | --- | --- |
| **C1** | **Fogona Sentinel / Root Key** | Deterministic public key `SHA-256("violetos-fogona-dev-root-key")` baked into **every** Fogona `boot.img` (including `VIOLET_RELEASE=1`) as Sentinel's master sealing key and legacy Storage fallback. Ellis compiles `SEAL_SECRET` plaintext in `sentinel.vpk`. | `targets/moto-g-play-2024/build.py:355-361`, `system/sentinel/process.rs:58-75`, `services/storage/mount.rs:466-481`, `image/packages/build.py:166-205` |
| **C2** | **Fogona Kernel `KernelPrinting=ON`** | Any untrusted open app invokes capability-less `seL4_SysDebugPutChar` (`svc #1`, `-9`): byte `0x04` triggers immediate EL1 `PSCI SYSTEM_RESET`; byte `0x06` runs `dump_gic_timer_state()` which clears `cntp_ctl_el0 = 0`, bypassing `ellis-timer.patch` and killing the supervisor timekeeper. | `targets/moto-g-play-2024/build.py:183`, `targets/moto-g-play-2024/violet-pstore.c:89-118` |
| **C3** | **App → Agent Hijack (`agent.cmd`)** | `sysui::may` allows `("set", _) => FRONT \| SYSTEM \| USB` while only blocking `:unpair`. Any zero-cap foreground app writes `set agent.cmd ...:talk` (silently opening Agent's mic, which stays live across lock via `MIC_KEEP_ASLEEP`), `offer_accept` (silent install), or `revert_custom_os`. | `runtime/open/sysui.rs:483,519`, `apps/open/agent/src/main.rs:1931-2016,2173`, `runtime/open/mic_policy.rs:19-45` |
| **C4** | **Unauth Loopback VioletGlass (`:7842`)** | Agent sets `serve: apps` and binds `127.0.0.1:7842` with zero auth or caller check. Any untrusted app with `Cap::Net` (including compromised Ladybird) pivots through PhoneLink onto the paired Mac's headless browser. | `apps/open/agent/manifest.txt:3`, `apps/open/agent/src/glass.rs:193-242` |
| **C5** | **Phone Internet (`VioletRelayOpen-`)** | **Contradicts `docs/cellular.md` ("WPA2"):** runs an OPEN unencrypted Wi-Fi AP, sends a cleartext 32-bit SOCKS5 password (`"violet-dev"` fallback) on every connection with Bonjour across all interfaces, and accepts 4 unauthenticated bytes from `time.violet` as the system clock (breaking TLS cert expiry). | `companion/ios/App/RelayModel.swift:11,27-28`, `runtime/protocol.rs:473-475`, `targets/moto-g-pure/ip/client.c:398-406,480-494`, `Socks5Server.swift:179,212,361,562` |
| **C6** | **Biometrics Hardcoded `"violet"`** | **Contradicts `docs/biometrics.md` ("not implemented"):** Fogona ships live fingerprint unlock where `authorize_enrol_via_gatekeeper()` authenticates TZ Gatekeeper `uid=9999` with hardcoded `b"violet"`, returns static time `1_764_600_000`, and executes `FP_CMD_PAGE` enroll/delete with zero passcode or lock check (`set fp.unlock 1` also needs no passcode). | `targets/moto-g-play-2024/fingerprint.rs:574-589,1013-1065`, `services/fingerprint/process.rs:429-488`, `runtime/open/device.rs:640-676`, `docs/biometrics.md:3,82` |
| **C7** | **Silent Scanout Capture** | Display's `snapshot_begin` sets `SnapshotState::Approved` whenever Open Runtime sends `SNAPSHOT_BEGIN_GRANTED` with zero Display-side verification that the user ever approved screen capture. | `system/compositor/server.rs:1218,1304-1315` |
| **C8** | **Mac Companion Silent RCE** | `auto_apps = true` by default lets the paired Mac push native ARM/Python apps with zero on-device confirmation, backed by cloud coding agents running `approvalPolicy: "never"`. | `apps/open/agent/src/main.rs:433,1576`, `companion/mac/voice/violet_voice/conductor.py:31` |

### High Severity Findings

- **H1 · Zero hardware entropy in Open Runtime, Storage & Bluetooth:** Permanent disk encryption keys (`volume_key`, `disk_root`), `getrandom`, ASLR, and BT P-256 keys are seeded solely from `cntvct_el0` timer jitter ([entropy.rs:164-184](../runtime/open/entropy.rs#L164-L184), [bluetooth/seed.rs:58-97](../services/bluetooth/seed.rs#L58-L97)), even though MT6765 TRNG SMC, Fogona ABL `/chosen/rng-seed`, and QEMU `virtio-rng` already exist inside Radio.
- **H2 · VioletFS `seal_mount` silent metadata re-anchoring:** `SealEvent::Reanchored` ([violetfs/seal.rs:444-471](../services/storage/violetfs/seal.rs#L444-L471)) silently re-seals tampered metadata when `seq > a.seq` (unless `alone && seq == a.seq + 1`). File data is unauthenticated XTS-AES-256; migration erase only wipes the first 1 MiB ([volume.rs:186-210](../services/storage/volume.rs#L186-L210)); non-volatile `.fill(0)`/`memset` on secrets.
- **H3 · Broken USB prompt isolation (contradicts `docs/developing-on-your-violet.md`):** `usb_private_now()` ([compositor/server.rs:2928-2931](../system/compositor/server.rs#L2928-L2931)) exposes every `Mode::Prompt` except `CAP_USB` and `snapshot_prompt` over USB even in `VIOLET_RELEASE=1`; `FG_USB_TOUCHES` (word 56) is dead code; USB has zero host auth, persists across reboot, permits `0x5d` while locked, and Ellis EP1 OUT skips `gate::may()` ([usb-diagnostics/process.rs:229-256](../services/usb-diagnostics/process.rs#L229-L256)).
- **H4 · Ladybird Browser:** Single-process architecture links full C FFmpeg ([ffshim.c](../apps/open/ladybird/src/ffshim.c)); silent HTTPS→HTTP fallback on any TLS error ([net.rs:235-248](../apps/open/ladybird/src/net.rs#L235-L248)); allows HTTPS→HTTP redirects (`net.rs:475-507`); skips private-IP SSRF checks on HTTPS (`net.rs:1277-1304`).
- **H5 · TLS, Shield & OTA gaps:** `VIOLET_FAKE_HTTP` compiled unconditionally into prod [apps/lib/violet/src/http.rs:337-345](../apps/lib/violet/src/http.rs#L337-L345); close-delimited TLS accepts `UnexpectedEof` (`http.rs:471-475`); Radio runs BearSSL 0.6 with SHA-1 X.509 & CBC-SHA1 802.1X ([tls.c:156](../services/radio/tls.c#L156), [eap_tls_bearssl.c:119-137](../targets/moto-g-pure/eap_tls_bearssl.c#L119-L137)); Shield VSP1 pairing is unwired (build-time dev key + RAM-only `last_seq`, [sentinel/mod.rs:241-265](../services/sentinel/mod.rs#L241-L265)); BT bond store seals under `RootKey` with RAM-only `GENERATION`; OTA Key ID 3 confirmation code is 32-bit ([ota.rs:236-243](../system/package-manager/ota.rs#L236-L243)) and allows `version == floor`; `VFL1` floors are unsigned.
- **H6 · Unbounded `/tmp` & default-allow `/dev/violet/sys` DoS/recon:** Zero `/tmp` quota exhausts Open Runtime's heap and crashes all apps ([fs.rs:397-443](../runtime/open/fs.rs#L397-L443)); zero-cap apps can call `camera flip`, `lock`, `wakelock 1`, `running`, `installed`, `get-prefix`, `memory`, `shield`.

### Privacy Leaks

- **Zero Wi-Fi MAC randomization** (Ellis hashes `androidboot.serialno` into a static MAC; Fogona uses factory permanent Wi-Fi & BT MACs) + **unrestricted `wifi scan`/`wifi list`** for any app ([runtime/open/wifi.rs:990-1039](../runtime/open/wifi.rs#L990-L1039)).
- **Plaintext UDP DNS everywhere** (no DoH/DoT) + iOS relay logging all hosts `privacy: .public` ([Socks5Server.swift:480](../companion/ios/App/Socks5Server.swift#L480)).
- **BitChat** lacks Noise_XX E2EE (plaintext broadcasts), refuses BLE SMP, pings `https://www.google.com/generate_204` on launch ([bitchat/src/main.rs:766](../apps/open/bitchat/src/main.rs#L766)), broadcasts `"VioletOS"` in scan response, and beacons static keys every 12 s.
- **Chariot Relay** uses unauthenticated static rooms (hijack DoS + permanent phone↔Mac IP & speech-burst correlation) and pings Google/Cloudflare STUN by default ([agent/src/main.rs:64](../apps/open/agent/src/main.rs#L64)).
- **Unscrubbed Shield telemetry** (`shield-verdicts.jsonl`: file paths, hosts, CLI args) leaves the phone when linked, with no on-device scrubbing switch ([shield-data.md:10](shield-data.md#L10)).
- **Secrets outside `StorageVault`:** Wi-Fi SAE/PEAP/EAP keys (`/data/networks`), Agent Ed25519 keys (`/data/agent`), and WireGuard keys (`/data/wireguard.conf`).

---

## Part 3: 6-Layer Security Policy Matrix (28 Policies)

| Layer | Policy | Today | Target |
| --- | --- | :---: | :---: |
| **L1 · External & Companions** | Encrypted & mutually authenticated external links | ◐ | ✓ |
| | No silent remote code execution | ✗ | ✓ |
| | Authenticated, prompt-safe USB | ✗ | ★ |
| | Minimized network metadata | ✗ | ✓ |
| | Strict TLS integrity (no test hooks / truncation) | ✗ | ✓ |
| **L2 · Apps** | Untrusted apps isolated from system apps | ✗ | ✓ |
| | Explicit user consent for network & servers | ✗ | ★ |
| | Browser media & transport safety | ✗ | ✓ |
| | Encrypted, private BitChat mesh | ✗ | ✓ |
| | Long-term app secrets in `StorageVault` | ✗ | ✓ |
| **L3 · Open Runtime** | Privilege separation across trust tiers (`OPEN_SYS`/`OPEN_APP`) | ✗ | ★ |
| | Default-deny `/dev/violet/sys` & sensor continuity | ✗ | ★ |
| | Bounded per-app `/tmp` & DoS resistance | ✗ | ✓ |
| | Hardware-seeded CSPRNG | ✗ | ✓ |
| | Formally verified policy & binary parser cores | ◐ | ★ |
| **L4 · System Services** | Services enforce seL4 caller badge & Display grants | ✗ | ★ |
| | Trusted UI & passcode path unspoofable | ◐ | ★ |
| | Per-device tamper-evident encrypted storage | ✗ | ◆ |
| | Passcode-gated biometrics & real TEE auth | ✗ | ◆ |
| | RF privacy & modern radio crypto | ◐ | ✓ |
| **L5 · Kernel & Supervisor** | No unprivileged EL0→EL1 debug/reset syscalls | ✗ | ✓ |
| | Audited kernel delta & PA-bounded SMC cap | ◐ | ✓ |
| | Static capability graph formally verified (`cap_verify`) | ✓ | ★ |
| | Memory-hardened service binaries (`-fstack-protector-strong`) | ✗ | ✓ |
| **L6 · Boot, DMA & Silicon** | Locked verified boot to owner key (`avb_custom_key`) | ✗ | ◆ |
| | Strict firmware hash pinning & safe EL1 loader | ✗ | ✓ |
| | Hardware DMA confined by IOMMU / SMMU | ◐ | ◆ |
| | Hardware-bound root of trust & RPMB anti-rollback | ✗ | ◆ |

*Legend: `✓` Satisfied/Enforced · `◐` Partial · `✗` Violated · `★` Formally Proved (BFS/Kani/CapDL) · `◆` Silicon/TEE Enforced.*

---

## Part 4: Execution Plan — Three Parallel Workstreams

All three workstreams are designed to run **in parallel from Day 1** (~90% independent), coordinated via three explicit sync points below.

### Workstream 1 · Plugging Holes (Immediate Stop-the-Bleeding Tasks)

- [ ] **Fogona release blockers:** Delete hardcoded `SHA-256("violetos-fogona-dev-root-key")` in `targets/moto-g-play-2024/build.py` (migrate legacy disks); set `KernelPrinting=OFF` & remove `0x04`/`0x06` in `violet-pstore.c`; forbid `allow_any_signed_modem` in `refuse_release_options()`.
- [ ] **App-to-Agent & `/dev/violet/sys` fixes:** Flip `sysui::may` & `decide::sys_cap` to default-deny; restrict `set agent.*`/`fp.*`/`ui.*`; remove unauthenticated `127.0.0.1:7842` (`serve: apps`); default `auto_apps=false` and `ask_internet=true`; gate `wifi scan`/`list` on `Cap::Location`; add per-app `/tmp` quotas.
- [ ] **Display, USB & Storage bugs:** Delete `SNAPSHOT_BEGIN_GRANTED` blind trust; restore `Mode::Prompt => true` in `usb_private_now()`; disable locked `0x5e`/`0x70` Fastboot reboot & `0x5d`; gate Ellis EP1 OUT on `gate::may()`; remove silent `SealEvent::Reanchored` in `violetfs/seal.rs`; replace non-volatile `.fill(0)`/`memset` with `crypt::wipe`.
- [ ] **Crypto, TLS & Privacy quick wins:** Route existing HW RNG (ABL `rng-seed`, MTK TRNG, `virtio-rng`) to Open Runtime, Storage & Bluetooth; retire `VioletRelayOpen-` (WPA2/3 + encrypted SOCKS5 + tunnel time + hotspot-only bind); gate `VIOLET_FAKE_HTTP` behind `#[cfg(test)]`; reject truncated close-delimited TLS; block Ladybird silent HTTPS→HTTP fallback, downgrade redirects & HTTPS SSRF (+ enable Shield `Enforce`); remove BitChat's Google `generate_204` ping and `"VioletOS"` beacon.

### Workstream 2 · Layer-by-Layer Architecture Improvements (6 Milestones)

- **M1 (Layer 6 · Silicon, Boot & DMA):** Replace `S2CR` bypass on `ipa_smmu_wlan`/`uc` with Stage-1 banks; confine USB DWC3, UFS & Camera in SMMU; verify `frp` unlock recovery & run sacrificial Fogona `avb_custom_key` yellow-lock test; fuzz or port EL1 `ufs_fw.c` to Rust.
- **M2 (Layer 5 · Kernel & Supervisor):** Bring Fogona under `kernel/sel4/delta.py` + `delta.json` in CI; replace raw `KernelAllowSMCCalls=ON` with PA-validating `fogona_tee_cap` + post-link SMC disassembly audit; remove `halt()` in `handleDoubleFault()`; enable `-fstack-protector-strong` on C glue.
- **M3 (Layer 4 · System Services & TEE):** Split dedicated `services/tee` (`keymaster64` + Gatekeeper + `LID_RPMB`) out of Fingerprint; bind Storage root key to QSEE HUK, wire real user passcode into Gatekeeper (delete `"violet"`), upgrade to Argon2id + `TAG_ROLLBACK_RESISTANCE`; enforce seL4 badges in `files`/`procmgr`/`net`/`display` and Display-only `Sentinel OP_RECORD`; replace BearSSL 0.6 + add per-SSID Wi-Fi MAC randomization, `VolumeKey` BT bond seal & persisted `GENERATION`; enable Adreno register protection & ≥80-bit Key ID 3 OTA verification.
- **M4 (Layer 3 · 2-Tier Open Runtime Split):** Split Open Runtime into `OPEN_SYS` (`Home`, `Settings`, `Agent`, `Store`) and `OPEN_APP` (`Ladybird`, Store apps, Agent-built apps, `BitChat`, `Music`; optional 3rd `OPEN_BROWSER` badge); keep Shield/lifecycle chokepoint in `OPEN_APP`; strip `FP_CMD_PAGE`, system `/data`, and ungranted mic/camera caps from `OPEN_APP`; narrow cross-tier launch/Glass IPC.
- **M5 (Layer 2 · App Hardening & Secret Migration):** Split Ladybird's C FFmpeg into a capability-less decoder process; implement Noise_XX E2EE + rotating BLE RPA in BitChat; migrate Wi-Fi, Agent & WireGuard secrets into `StorageVault`; require Display passcode verification for `fp.unlock`/biometric enroll.
- **M6 (Layer 1 · External, Relay & USB Architecture):** Default DoH/DoT DNS; developer-signed Store packages; Ed25519 challenge-response + rotating epoch rooms on Chariot Relay; Ed25519 host-paired ephemeral USB auth; on-phone Shield PII scrubbing; sandboxed/confirmed Mac coding agents.

### Workstream 3 · OpenRuntime & Boundary Formal Verification

Extends [tests/formal/](../tests/formal/) (`#[path]` over exact shipped Rust — zero model drift) and [tools/cap_verify/](../tools/cap_verify/):

- **V1 · CI Kani Execution:** Run `tests/formal/` `#[cfg(kani)]` proofs inside `.github/workflows/runtime-proofs.yml` (not local type-check only) alongside fast deterministic BFS proofs in `make test-unit`.
- **V2 · `/dev/violet/sys`, Consent & Path Cores:** Prove default-deny `sysui::may`/`decide::sys_cap`, non-escalating `manifest` (`Cap::Net` + `serve:`), and `files::allowed` path canonicalization + `OPEN_APP` badge denial.
- **V3 · Sensor & Trusted-UI State Machines:** Unbounded-depth BFS over `mic_policy`/camera/bio/lock (zero unauthorized capture; bio enroll unreachable without Display passcode verification) + extend `scene.rs` to `trusted.rs` (prove `SnapshotState::Approved` requires physical touch and `usb_private_now()` holds on all `Lock|Entry|Prompt`).
- **V4 · Untrusted-Input Binary Parsers (Kani):** Panic-freedom, integer-overflow freedom, and bounds proofs on `elf.rs`, `bundle.rs`, `inflate.rs`, `shm_ring.rs`, `cmsg.rs`, `sockaddr.rs`; bind callers to typed proof tokens so glue cannot bypass verified gates.
- **V5 · 2-Tier CapDL Confinement (`cap_verify` Theorem F):** Prove directly from `supervisor.c`/`fogona_supervisor.h` that `OPEN_APP` has zero direct or transitive seL4 authority to `OPEN_SYS`, `TEE`, `FP`, `Storage`, or `Sentinel` admin.

### Parallel Execution Sync Points

1. **Freeze the 2-tier badge contract on Day 1 (`OPEN_SYS` / `OPEN_APP`):** Unblocks **M3**, **M4**, and **V5** to develop in parallel against one shared interface.
2. **Coordinate 4 hot files:** `targets/moto-g-play-2024/build.py` (WS1 + M2), `runtime/open/sysui.rs` (WS1 + V2), `system/compositor/server.rs` (WS1 + M3 + V3 + M4), `services/storage/` (WS1 + M3). Landing V2/V3 as red-to-green proofs alongside WS1 PRs avoids rework.
3. **Avoid throwaway interim fixes on `vrk.bin` / `"violet"`:** Either land a 1-day WS1 stopgap while **M3** builds `services/tee`, or let **M3** own both directly.

---

## Open Design Questions for Review

1. **2-Tier vs. 3-Tier Open Runtime:** Should Ladybird run inside `OPEN_APP` (2 instances total) or in its own `OPEN_BROWSER` badge (3 instances, isolating web exploits even from BitChat and Store apps)?
2. **Sacrificial Fogona Lock Test:** Confirm hardware availability and `frp` backup/restore procedure before executing the M1 `avb_custom_key` bootloader lock experiment.
3. **Moto G Pure (`ellis`) Security Posture:** Confirm whether `ellis` should be explicitly documented as a legacy/dev target without physical-access guarantees rather than attempting Trustonic TEE integration.
