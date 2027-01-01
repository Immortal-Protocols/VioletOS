# Open Runtime split: OPEN_SYS, OPEN_APP, OPEN_JIT and the Agent

**Status:** Proposed. This is M4 in the security RFC ([#561](https://github.com/Immortal-Protocols/VioletOS/pull/561)), with the service checks of M3 that depend on it. It merges two plans: this one as first written (OPEN_SYS, OPEN_APP, OPEN_JIT, with the Agent in OPEN_SYS) and the Agent security RFC ([#602](https://github.com/Immortal-Protocols/VioletOS/pull/602): an `OPEN_AGENT` of its own). The costs are measured in [#608](https://github.com/Immortal-Protocols/VioletOS/pull/608) (docs/open-runtime-instances.md).
**Freezes:** the badge contract below, which M3 and V5 build against (the RFC's sync point 1).
**Open:** where the Agent runs ([Decision 5](#5-where-the-agent-runs-open)). Everything else in this plan is the same whichever way that goes, and is built first.

Today one Open Runtime process serves every app, so a bug reached from a web page has the authority of Settings. We run the same program several times instead, each with its own memory, kernel objects and badge.

| Runtime | Apps | Started |
| --- | --- | --- |
| `OPEN_SYS` | Home, Settings, Store, Topedge, WireGuard | At boot, first |
| `OPEN_APP` | Every other app without `jit`: BitChat, Music, MyViolet, Agent-built apps | At boot, once OPEN_SYS is ready |
| `OPEN_JIT` | Every app whose manifest lists `jit` (Ladybird) | When the first such app opens |
| The Agent | `OPEN_AGENT` of its own, OPEN_SYS or OPEN_APP: [Decision 5](#5-where-the-agent-runs-open) | |

## What the two plans said, and what this one keeps

| Question | #569 as first written | #602 | This plan |
| --- | --- | --- | --- |
| Runtimes | SYS, APP, JIT | SYS, AGENT, APP (BROWSER optional) | SYS, APP and JIT always, plus the Agent's place |
| What picks the JIT runtime | The `jit` permission | Being the browser | The `jit` permission. JIT always gets its own runtime (Nathan): it is the one place code is written at run time, so a memory bug there is the easiest to use |
| The Agent | OPEN_SYS | OPEN_AGENT, with no endpoint to OPEN_SYS but one doorbell for proposals | Open, below |
| Agent-built apps | OPEN_APP | An `agent-apps` namespace, no tap for apps with no capabilities | OPEN_APP. OPEN_SYS performs the installs, as both plans say |
| Passwords, PINs, sign-ins | Display's trusted UI | OPEN_SYS Trusted UI and `FLAG_SECURE` blanking | Display's trusted UI, which is no runtime's. Display blanks secure views in every snapshot it gives a runtime other than OPEN_SYS |
| Badges | 9, 10, 11 | "three badges" | 9, 10 and 11, with 12 kept for OPEN_AGENT |

## Decisions

Decided on December 30, 2026, and kept:

1. **Ladybird gets `jit`.** Its manifest does not list it today (`caps: net audio-out`), and neither does any other in `apps/`, so OPEN_JIT would be empty. Moving apps adds it. Image apps get `jit` without a question, so this also lets Ladybird map JIT memory, which it cannot do now.
2. **Topedge and WireGuard go in OPEN_SYS.** Both hold `system`, which is then never honoured outside it. MyViolet (`phone-data install-apps`) and BitChat (`hci`) stay in OPEN_APP, and OPEN_SYS performs MyViolet's installs.
3. **The manifest sealed on the phone decides placement for now.** Image manifests are covered by the boot image. An installed app's manifest is sealed after install, which stops later changes but does not prove who wrote it. The signed index takes over once #489 lands. Until then a false manifest can only ask for `jit` and get the runtime with the least authority.
4. **OPEN_JIT starts only when an app needs it**, on both phones. Measured: 0.53 s to start, 0.28 s to stop, every page back ([Cost](#cost)).

Decided on January 1, 2027:

6. **JIT is its own runtime on every 64-bit phone.** It is never folded into OPEN_APP to save memory; if memory gets tight, the heap cut below comes first.
7. **The contract has a column per runtime, not per plan.** Tiers are bits (`runtime/open/services.rs` `Tier`), with one kept for OPEN_AGENT. If the Agent gets no runtime of its own, that column is never minted and nothing else changes.

### 5. Where the Agent runs (open)

The Agent holds `net mic camera audio-out system`. It runs an LLM loop over untrusted input (web pages, screenshots, messages, the Mac's commands over PhoneLink and Chariot) and drives other apps (`phone_task`: gestures, screenshots, `ui-tree`, `app-api`) and installs. Each place costs something different.

| | **A. OPEN_SYS** (#569) | **B. OPEN_AGENT** (#602) | **C. OPEN_APP** |
| --- | --- | --- | --- |
| Memory now | 0 | 75 MiB of pool, 2 MiB of kernel memory | 0 |
| Memory after the heap and surface cuts | 0 | about 10 MiB | 0 |
| Idle cost | 0 | about 135 wakeups and 2.3 M instructions a second. The Agent listens all the time, so starting it on demand saves nothing | 0 |
| App slots (12 on the Pure) | Shared as now | Shared as now. The Agent's own slot is one OPEN_SYS must not evict | Shared as now |
| What a compromised Agent reaches | Everything Settings can: Wi-Fi secrets, the unlock, installs, every app's `/data` (the empty owner) | Its own `/data`, sockets, and one proposal doorbell to OPEN_SYS | Every OPEN_APP app's `/data` and rights |
| What can compromise the Agent | A bug in the 71 KLOC runtime reached from any system app, or an injection into the Agent | An injection into the Agent only | A bug reached from any OPEN_APP app, or an injection |
| What `system` gives it | Kept | Dropped. What it gives today (the background microphone, not being closed by lifecycle, driving Settings) becomes explicit Agent rights that OPEN_SYS grants | Dropped, as in B, but in a runtime every app in OPEN_APP shares |
| New work | None | A fourth column in every table below; a proposal ring to OPEN_SYS; `phone_task` over the ring (OPEN_SYS does the gestures and screenshots in other runtimes, secure views blank); port 7842 as a named OPEN_SYS service; `cap_verify` Theorem G | The same `phone_task` and 7842 work as B, without a fourth runtime |
| Against #561 and #602 | Leaves the largest remote surface with the most authority | Meets #602's Invariant 1 | Puts the Agent beside third-party apps, which #602 rejects |

**Recommendation: B.** It is still a real choice of memory and work against containment, and it is Nathan's to make. A is what ships today and costs nothing. C is the cheapest change that takes `system` from the Agent, and is the first step of B anyway.

What is the same whichever is chosen, and so is built now: the process manager, timekeeper and start order changes; one runtime binary started several times; a badge per runtime; every service checking the badge against the contract, with a column for each tier; and moving the OPEN_APP and OPEN_JIT apps. What waits for the decision: minting badges 12 and 34, the Agent's rows, and its proposal ring.

## Placement

Decided once, at install, and stored in the sealed app directory with the manifest. Built-in apps are placed when the image is built.

1. Lists `jit`: OPEN_JIT. An app that also lists `system`, `wifi-admin`, `biometrics`, `hci`, `phone-data`, `install-apps`, `mic` or `camera` is refused at install.
2. Is in the boot image and marked `runtime: system` there: OPEN_SYS. The mark is an error in any installed app. (With B, `runtime: agent` the same way, for the Agent alone.)
3. Otherwise: OPEN_APP.

An update that changes the placement is a new permission question, and the app restarts in its new runtime.

Process Manager enforces the result. Only OPEN_SYS can assign an app slot, naming the runtime, the app and whether it may use JIT memory. A child process inherits its parent's assignment. Process Manager refuses `PROT_JIT` unless the slot allows it **and** the caller is OPEN_JIT, whatever the runtime says.

## Badge contract

The badge is minted by the supervisor. Nothing in a message may stand in for it.

| Endpoint | OPEN_SYS | OPEN_APP | OPEN_JIT | OPEN_AGENT (with B) |
| --- | ---: | ---: | ---: | ---: |
| Files, Net, Process Manager, Sentinel, Bluetooth, GPU | 9 | 10 | 11 | 12 |
| Display | 24 | 32 | 33 | 34 |
| Runtime | 9 | none | none | none |

9 and 24 are today's values, so the first steps change nothing for the single runtime. On Runtime's endpoint 10 to 14 already mean the older catalog apps, so the new runtimes get no capability there: they ask OPEN_SYS. That leaves its router and Kani proofs as they are. 10 to 12 are free on every other endpoint (Files has 3 for Runtime, GPU 5 for Display), and 32 to 34 on Display are above every component number (Display has 3, 23 and 24).

The contract is written once, as the `tiers` of each row of `runtime/open/services.rs` `TABLE`: the operations each runtime may send. Each service reads that file (by `#[path]`, as `tests/formal` does) and checks the caller's badge against it before it looks at the request, so the runtime's own check and the service's cannot drift apart. The proofs in `tests/formal/src/rules_services.rs` cover every tier.

| Service | OPEN_SYS | OPEN_APP | OPEN_JIT | OPEN_AGENT (with B) |
| --- | --- | --- | --- | --- |
| **Process Manager** | Assign and end any slot; its own slots | Its own slots; no JIT | Its own slots; JIT if assigned | Its own slots; no JIT |
| **Files** | System data, its apps' data, unlock, seal, update, installed-app sectors | Its assigned apps' `/data`, and their program files read-only | Same as OPEN_APP | Same as OPEN_APP |
| **Net** | Sockets, DNS, VPN control, `serve:` | Sockets and DNS | Sockets and DNS | Sockets and DNS |
| **Display** | Its surfaces, the overlay, focus, lock, brightness, prompts, capture | Its surfaces; title and lamps while in front | Same as OPEN_APP | Same as OPEN_APP, and the snapshots OPEN_SYS opens for it, secure views blank |
| **Sentinel** | All, including record, forget, seal | Ask about its own apps | Ask about its own apps | Ask about its own apps |
| **Bluetooth** | Pairing, settings, profiles | HCI for an app allowed `hci` | Refused | Refused |
| **GPU** | Yes | Yes | Yes | Yes |
| **Fingerprint page** | State and commands | Not mapped | Not mapped | Not mapped |
| **Microphone, camera** | By session | By session | Never | By session |
| **Power, radio, update, location** (through Runtime) | Yes | Location and vibration, by asking OPEN_SYS | Vibration, by asking OPEN_SYS | Vibration, by asking OPEN_SYS |

Rules for every service:

- **State belongs to a badge.** Handles, windows, sockets, shared memory and process IDs are keyed by (badge, ID). Using another badge's ID answers the same as an ID that does not exist.
- **Refusals are answered.** Files, Net, the Sentinel and Process Manager today drop a call from an unknown badge, which would leave the caller blocked for good. They answer instead: `DENIED`, or `EACCES` where the service answers with error numbers.
- **Each runtime has its own 64 KiB window** to each service.
- **Files does not trust the owner named in a request.** It checks it against the slot's assignment, which it reads from a page only Process Manager writes. The empty owner, which reaches all of `/data`, is for OPEN_SYS only.
- **Restarts are visible.** The supervisor publishes a generation number for each runtime on a read-only page. When it changes, a service drops that badge's old state before answering.

This bounds a compromised runtime to its own apps. It does not separate apps that share a runtime: a compromised OPEN_APP can still use what any app in it was allowed.

## Between runtimes

Runtimes never call each other's endpoints, because a crashed one would leave its callers blocked. Each other runtime shares one 64 KiB message ring with OPEN_SYS, plus a notification. They share nothing with each other. Every request has a time limit, and OPEN_SYS treats the contents as untrusted input. (With B, the Agent's ring is #602's proposal doorbell: OPEN_SYS shows the exact bytes and commits only on a tap.)

| Today | With several runtimes |
| --- | --- |
| Home opens an app | OPEN_SYS assigns a slot and tells the app's runtime to load it |
| An app opens another (`open-here`, `/tmp/.faceplate-open`) | It asks OPEN_SYS, which applies today's rule and does the opening |
| Shared `/tmp` names (`.faceplate-*`, `.clip`, `.home-tiles`) | OPEN_SYS keeps those listed in manifests (`tmp:`) and copies them, up to 64 KiB each. Reading `.clip` needs the app to be in front |
| Any other `/tmp` file | Private to the runtime |
| Shared `/data` files (`violet-note-titles`, `lastbook-map.vmap`) | Unchanged within OPEN_APP. Across runtimes OPEN_SYS gives a read-only copy |
| Settings, notifications, now playing, app-api, ui-tree | Messages to or from OPEN_SYS, tagged with the app by OPEN_SYS |
| Loopback to the Agent (`127.0.0.1:7842`, `/dev/violet/agent`) | `/dev/violet/agent` becomes a stream over the ring. Plain loopback does not cross runtimes |
| Shared memory, passed file descriptors, fork | Within one app only, as now |

Ladybird uses the Agent's port 7842 for Live, so that must become a named service before Ladybird and the Agent are in different runtimes.

## Screen, sound and lock

**Focus.** Only OPEN_SYS tells Display which app is in front, as (runtime, process). Each runtime has its own screen surfaces, and Display scans out only those of the runtime in front. Touch and keys go only to that runtime: Touch writes to the ring Display selects. On the Pure, the display's memory table (M4U) gains the new surfaces.

**The top edge** is drawn by Topedge over whichever app is in front, and today the runtime combines the two. With separate surfaces it cannot. OPEN_SYS gets one overlay surface that Display blends over the front runtime, and only OPEN_SYS can draw there. This must exist before any app leaves the shared runtime.

**Moving between apps.** Home and an app in another runtime are on different surfaces, so an animation showing both needs Display to combine them. Until it does, crossing runtimes is a cut or a fade. This is the most visible change to users, and #608 did not measure it.

**Sound.** Each runtime mixes its own apps into its own ring, and Audio mixes the rings. OPEN_SYS says which runtime may play in the background, so Music keeps playing behind the lock.

**Microphone and camera.** No runtime has a standing mapping. After consent, OPEN_SYS opens a session for one app. Audio then copies microphone sound to that runtime's ring only, or the supervisor maps the camera frames into it. Losing focus, locking or a crash ends the session, except where today's background-microphone rule allows it. (With B or C the Agent's background microphone is a right OPEN_SYS grants, ended on lock or idle, as #602 asks.)

**Lock.** Display owns the lock. While locked it shows none of the runtimes' surfaces and sends them no touches. The others can read the lock state but cannot change it. Only OPEN_SYS can carry the unlock to Files.

## When one crashes

| What crashes | What happens |
| --- | --- |
| An app | It closes, as now |
| A runtime other than OPEN_SYS, while serving an app | A warm restart closes that app, as now |
| The same, serving no app or past its restart limit | The supervisor ends its slots and starts it clean. Its apps close, and Home comes to the front if one was showing. The others keep running |
| OPEN_SYS | A warm restart first. Past the limit it starts clean, with Display locked if there is a passcode. Apps in the others keep running, but opening apps waits until it is back |
| Files, Net, Bluetooth, GPU | That service restarts, as now. Every runtime gets an error for the call in progress |
| Process Manager | The whole system restarts, as now. It stays shared by every runtime |

Each runtime has its own restart limit: 3 in 10 seconds, 8 per boot.

## Cost

Measured in the emulator with each phone's memory ([#608](https://github.com/Immortal-Protocols/VioletOS/pull/608)): one packaged runtime started 1 to 12 times. **Neither phone was measured running.** The readings to take on a spare phone are in #608 (`tools/measure_rt/phone_readings.py`).

| Each extra runtime | Measured | Estimated from the source |
| --- | ---: | ---: |
| Pool (64 MiB heap, two 4.4 MiB surfaces) | 72.8 MiB | 80 MiB |
| Kernel memory | 2.0 MiB | 3 to 6 MiB |
| Touched at idle | about 4.6 MiB | |
| Idle wakeups and instructions | 135 and 2.3 M a second (1.55 M its own, 0.75 M the timekeeper's) | |
| Start on demand, stop | 0.53 s, 0.28 s; the pool gets every page back | |
| Image | 0: the one package is started again | 0 |
| Runtime 0's speed (system calls, pipes, faults, `/data`, TCP, input to frame) | Unchanged from 1 to 12 runtimes at idle | |

So OPEN_APP and OPEN_JIT cost about 146 MiB of pool and 4 MiB of kernel memory (1.55 GiB stays free on the Pure with Home, 1.44 GiB on the G Play). B's OPEN_AGENT costs 75 MiB more. With a heap mapped as it is used (64 MiB reserved, 0.3 MiB used) and surfaces taken when first shown, each extra runtime holds about 10 MiB.

**App slots are the Pure's real limit.** Each app process needs one of 12 slots there (32 on the G Play), and slots stay one shared set. Today Home's warm cache fills them all: from 6 to 8 runtimes the others' launches were refused. So OPEN_SYS must own eviction across runtimes and give a warmed slot back when another runtime needs one, and warming must yield. The browser alone can use 11 to 15 processes; with about 4 kept for OPEN_SYS (Home, Topedge, the Agent, one more), the Pure's browser gets at most 8. Whether Ladybird works in 8 must be tested before it moves. The alternative is more slots, at 4 MiB of kernel memory each.

**Image space is tight.** Starting the package again costs nothing, but the split's own code has to fit: the G Play's runtime had 8 KiB left in its 768 KiB load window and its package set 47 KB. Each PR below reports the runtime's size, and the load window is widened before the runtime grows past it.

## Before the runtime is started twice

#608's prototype ran into five problems, each a change in a shared service. They come first, each a small PR with host tests, and each changes nothing while there is one runtime:

1. **The process manager loads one program at a time** (`server.rs` `load: Option<Load>`): two runtimes starting apps at once made one launch fail. Loads become per slot.
2. **Its prepared-surface pool is mapped in one runtime's address space**, so a surface prepared for one runtime faulted another. The pool becomes per runtime, as do the view's page tables and the runtime's CSpace, VSpace and fault endpoint.
3. **Slot eviction is per runtime**, so a runtime can starve the others, or close and warm for ever. Each app slot gets an owner; a runtime may use only its own, and only OPEN_SYS may take back another's.
4. **Starting runtimes together on OPEN_SYS's core can stop it**: seven gathering timer jitter at once held it off long enough for the supervisor's stall check. They start one after another, each only once the one before is ready.
5. **The timekeeper has 27 clients**, one kick bit each in a 28-bit badge: too few on the G Play, tight on the Pure. AArch64 badges are 64 bits, so there it gets 59.

The prototype's two leaks on stop (152 KiB of page tables and 452 supervisor slots a start) are fixed before OPEN_JIT starts on demand.

## Order of work

Each step is a PR of its own, linked to #561, with host tests in `tests/integration` or the service's own tests, the runtime's size, and checks for a spare phone. Nathan merges and flashes.

1. The five changes above: the timekeeper (#618) and the process manager's loads, slot owners and surfaces (#619). Start order goes with step 2, the first time there is a second runtime to start.
2. **One binary, several runtimes.** The supervisor keeps a table of runtimes, each the one package started in a process of its own, with its own badge on every endpoint and its tier in a word the runtime reads at start (`services.rs` `TIER` stops being a constant). Only OPEN_SYS is in the table on a normal build, so nothing changes until step 4.
3. **Each service checks the badge against the contract**, one PR each: the contract itself in the service table (#620), then Process Manager (#621, with JIT memory refused to OPEN_APP), Files (#622), Net (#623), the Sentinel (#624) and Display (#625), then Bluetooth and GPU. Each refuses every runtime but the system's until the supervisor gives that runtime its windows (step 2). Each takes every runtime badge, answers a refused one instead of dropping it, and keys its state by badge. OPEN_SYS keeps every right, including JIT memory.
4. **Move apps:** first everything but the OPEN_SYS apps (and the Agent, until Decision 5) to OPEN_APP, then `jit` apps to OPEN_JIT. This needs the overlay surface, the ring and focus by runtime first. Then remove what the contract refuses from OPEN_SYS's own rows (JIT memory).
5. **With B:** mint 12 and 34, the Agent's rows, the proposal ring, Theorem G.

Host tests in `tests/integration` cover each cell above that says no, a crash of each runtime, and restarts. One added check in the existing QEMU boot covers real badges and mappings.

The 32-bit Pure image keeps one runtime. It has a 256 MiB pool, 48 MiB runtime heaps and none of the separate file and network services this contract relies on.

App permissions (`sysui.rs`, `decide.rs`), trusted screens (`compositor/server.rs`) and storage are being changed by other sessions. The badge checks go at those files' entry points, so they do not touch the same lines.
