# Open Runtime split: OPEN_SYS, OPEN_APP and OPEN_JIT

**Status:** Proposed. This is step 1 of M4 in the security RFC ([#561](https://github.com/Immortal-Protocols/VioletOS/pull/561)). Nothing here is built yet.
**Freezes:** the badge contract below, which M3 and V5 build against (the RFC's sync point 1).
**Replaces in the RFC:** the two-runtime split with an optional `OPEN_BROWSER`. The third runtime is chosen by the `jit` permission, not by being the browser.

Today one Open Runtime process serves every app, so a bug reached from a web page has the authority of Settings. We run the same program three times instead, each with its own memory, kernel objects and badge.

| Runtime | Apps |
| --- | --- |
| `OPEN_SYS` | Home, Settings, Agent, Store |
| `OPEN_APP` | Every other app without `jit`: BitChat, Music, Agent-built apps |
| `OPEN_JIT` | Every app whose manifest lists `jit` |

## Decisions needed

1. **Ladybird does not list `jit` today** (`caps: net audio-out`), and neither does any other manifest in `apps/`. By the rule as written OPEN_JIT would be empty and Ladybird would land in OPEN_APP. *Proposed:* add `jit` to Ladybird's manifest in step 3. Image apps get `jit` without a question, so this also lets Ladybird map JIT memory, which it cannot do now.
2. **Two other built-in apps hold `system`:** Topedge and WireGuard. *Proposed:* put both in OPEN_SYS, so that `system` is never honoured outside it. MyViolet (`phone-data install-apps`) and BitChat (`hci`) stay in OPEN_APP, and OPEN_SYS performs MyViolet's installs.
3. **"Signed manifest" is not true of every installed app yet.** Image manifests are covered by the boot image. An installed app's manifest is sealed on the phone after install, which stops later changes but does not prove who wrote it. *Proposed:* place by the sealed manifest now, and by the signed index once #489 lands. A false manifest can then only ask for `jit` and get the runtime with the least authority.
4. **Start OPEN_JIT only when needed, on both phones** (see [Cost](#cost)).

## Placement

Decided once, at install, and stored in the sealed app directory with the manifest. Built-in apps are placed when the image is built.

1. Lists `jit`: OPEN_JIT. An app that also lists `system`, `wifi-admin`, `biometrics`, `hci`, `phone-data`, `install-apps`, `mic` or `camera` is refused at install.
2. Is in the boot image and marked `runtime: system` there: OPEN_SYS. The mark is an error in any installed app.
3. Otherwise: OPEN_APP.

An update that changes the placement is a new permission question, and the app restarts in its new runtime.

Process Manager enforces the result. Only OPEN_SYS can assign an app slot, naming the runtime, the app and whether it may use JIT memory. A child process inherits its parent's assignment. Process Manager refuses `PROT_JIT` unless the slot allows it **and** the caller is OPEN_JIT, whatever the runtime says.

## Badge contract

The badge is minted by the supervisor. Nothing in a message may stand in for it.

| Endpoint | OPEN_SYS | OPEN_APP | OPEN_JIT |
| --- | ---: | ---: | ---: |
| Files, Net, Process Manager, Sentinel, Bluetooth, GPU | 9 | 10 | 11 |
| Display | 24 | 32 | 33 |
| Runtime | 9 | none | none |

9 and 24 are today's values, so step 2 changes nothing for the single runtime. On Runtime's endpoint 10 to 14 already mean the older catalog apps, so the two new runtimes get no capability there. That leaves its router and Kani proofs as they are.

| Service | OPEN_SYS | OPEN_APP | OPEN_JIT |
| --- | --- | --- | --- |
| **Process Manager** | Assign and end any slot; its own slots | Its own slots; no JIT | Its own slots; JIT if assigned |
| **Files** | System data, its apps' data, unlock, seal, update, installed-app sectors | Its assigned apps' `/data`, and their program files read-only | Same as OPEN_APP |
| **Net** | Sockets, DNS, VPN control, `serve:` | Sockets and DNS | Sockets and DNS |
| **Display** | Its surfaces, the overlay, focus, lock, brightness, prompts, capture | Its surfaces; title and lamps while in front | Same as OPEN_APP |
| **Sentinel** | All, including record, forget, seal | Ask about its own apps | Ask about its own apps |
| **Bluetooth** | Pairing, settings, profiles | HCI for an app allowed `hci` | Refused |
| **GPU** | Yes | Yes | Yes |
| **Fingerprint page** | State and commands | Not mapped | Not mapped |
| **Microphone, camera** | By session | By session | Never |
| **Power, radio, update, location** (through Runtime) | Yes | Location and vibration, by asking OPEN_SYS | Vibration, by asking OPEN_SYS |

Rules for every service:

- **State belongs to a badge.** Handles, windows, sockets, shared memory and process IDs are keyed by (badge, ID). Using another badge's ID answers the same as an ID that does not exist.
- **Refusals are answered.** Several services now drop a call from an unknown badge, which leaves the caller blocked for good. They reply `DENIED` instead.
- **Each runtime has its own 64 KiB window** to each service.
- **Files does not trust the owner named in a request.** It checks it against the slot's assignment, which it reads from a page only Process Manager writes. The empty owner, which reaches all of `/data`, is for OPEN_SYS only.
- **Restarts are visible.** The supervisor publishes a generation number for each runtime on a read-only page. When it changes, a service drops that badge's old state before answering.

This bounds a compromised runtime to its own apps. It does not separate apps that share a runtime: a compromised OPEN_APP can still use what any app in it was allowed.

## Between runtimes

Runtimes never call each other's endpoints, because a crashed one would leave its callers blocked. OPEN_APP and OPEN_JIT each share one 64 KiB message ring with OPEN_SYS, plus a notification. They share nothing with each other. Every request has a time limit, and OPEN_SYS treats the contents as untrusted input.

| Today | With three runtimes |
| --- | --- |
| Home opens an app | OPEN_SYS assigns a slot and tells the app's runtime to load it |
| An app opens another (`open-here`, `/tmp/.faceplate-open`) | It asks OPEN_SYS, which applies today's rule and does the opening |
| Shared `/tmp` names (`.faceplate-*`, `.clip`, `.home-tiles`) | OPEN_SYS keeps those listed in manifests (`tmp:`) and copies them, up to 64 KiB each. Reading `.clip` needs the app to be in front |
| Any other `/tmp` file | Private to the runtime |
| Shared `/data` files (`violet-note-titles`, `lastbook-map.vmap`) | Unchanged within OPEN_APP. Across runtimes OPEN_SYS gives a read-only copy |
| Settings, notifications, now playing, app-api, ui-tree | Messages to or from OPEN_SYS, tagged with the app by OPEN_SYS |
| Loopback to the Agent (`127.0.0.1:7842`, `/dev/violet/agent`) | `/dev/violet/agent` becomes a stream over the ring. Plain loopback does not cross runtimes |
| Shared memory, passed file descriptors, fork | Within one app only, as now |

Ladybird uses the Agent's port 7842 for Live, so it must move to a named OPEN_SYS service before it leaves the shared runtime.

## Screen, sound and lock

**Focus.** Only OPEN_SYS tells Display which app is in front, as (runtime, process). Each runtime has its own screen surfaces, and Display scans out only those of the runtime in front. Touch and keys go only to that runtime: Touch writes to the ring Display selects. On the Pure, the display's memory table (M4U) gains the new surfaces.

**The top edge** is drawn by Topedge over whichever app is in front, and today the runtime combines the two. With separate surfaces it cannot. OPEN_SYS gets one overlay surface that Display blends over the front runtime, and only OPEN_SYS can draw there. This must exist before any app leaves the shared runtime.

**Moving between apps.** Home and an app in another runtime are on different surfaces, so an animation showing both needs Display to combine them. Until it does, crossing runtimes is a cut or a fade. This is the most visible change to users.

**Sound.** Each runtime mixes its own apps into its own ring, and Audio mixes the three. OPEN_SYS says which runtime may play in the background, so Music keeps playing behind the lock.

**Microphone and camera.** No runtime has a standing mapping. After consent, OPEN_SYS opens a session for one app. Audio then copies microphone sound to that runtime's ring only, or the supervisor maps the camera frames into it. Losing focus, locking or a crash ends the session, except where today's background-microphone rule allows it.

**Lock.** Display owns the lock. While locked it shows none of the runtimes' surfaces and sends them no touches. The other two can read the lock state but cannot change it. Only OPEN_SYS can carry the unlock to Files.

## When one crashes

| What crashes | What happens |
| --- | --- |
| An app | It closes, as now |
| OPEN_APP or OPEN_JIT, while serving an app | A warm restart closes that app, as now |
| The same, serving no app or past its restart limit | The supervisor ends its slots and starts it clean. Its apps close, and Home comes to the front if one was showing. The other two keep running |
| OPEN_SYS | A warm restart first. Past the limit it starts clean, with Display locked if there is a passcode. Apps in the other two keep running, but opening apps waits until it is back |
| Files, Net, Bluetooth, GPU | That service restarts, as now. All three get an error for the call in progress |
| Process Manager | The whole system restarts, as now. It stays shared by all three |

Each runtime has its own restart limit: 3 in 10 seconds, 8 per boot.

## Cost

Built from main at 15803a08. Image sizes are read from the built packages. Memory is what the source reserves, plus a heap reading from the emulator. **Neither phone was measured running.** No G Pure was connected, and the connected G Plays were left alone.

**Image: one packaged copy started three times fits. Separate copies fit on neither phone.**

| | Moto G Pure | Moto G Play |
| --- | ---: | ---: |
| Runtime package | 748,113 bytes | 772,177 bytes |
| Built-in package set, of a 2,097,152 byte limit | 1,663,004 | 2,049,948 |
| Room left | 434,148 | **47,204** |
| Added by starting the same package again | 0 | 0 |
| Runtime's room to grow in its 768 KiB load window | 33 KiB | **8 KiB** |

So the supervisor must learn to start one package several times, rather than list three. Code pages are read-only and can be shared. The split's own new code also has to fit: step 2 should first widen the load window, and #554 frees about 44 KB of the G Play's services.

**Memory: by these figures three fit on both 64-bit phones.**

| Each extra runtime | Moto G Pure | Moto G Play |
| --- | ---: | ---: |
| Heap, at today's size | 64 MiB | 64 MiB |
| Screen surfaces | 16 MiB | 16 MiB |
| Kernel objects, page tables, stack, windows, sound ring | 3 MiB | 6 MiB |
| **Total** | **83 MiB** | **86 MiB** |
| Two extra | 166 MiB | 172 MiB |
| Pool left for apps today | 1,843 MiB | 1,663 MiB |
| Share of it that two extra take | 9% | 10% |

The heap is mostly headroom. In the emulator, just after Home opened and with nothing installed, the runtime used 138 KiB of its 64 MiB. Installed programs and `/tmp` files add to that, so OPEN_APP and OPEN_JIT should get smaller heaps only after a reading on a phone with real apps in use.

The unpacked apps image (72 MiB on the Pure, 58 MiB on the G Play, in builds from this week) must be shared read-only and not unpacked per runtime. OPEN_SYS unpacks it before the others start.

**App slots are the Pure's real limit.** Each app process needs one of 12 slots there (32 on the G Play), and the browser alone can use 11 to 15. Slots stay one shared set, so three runtimes need no more of them. But a busy browser must not keep the system apps from opening, so OPEN_SYS needs about 4 reserved: Home, Topedge, the Agent and one more. That leaves the Pure's browser at most 8. Whether Ladybird works in 8 must be tested before step 3. The alternative is more slots, at 4 MiB of kernel memory each.

**Starting OPEN_JIT on demand** saves up to 83 MiB on the Pure and 86 MiB on the G Play whenever no `jit` app is open. The supervisor starts it at the first launch and stops it 30 seconds after its last app closes, clearing its memory before returning it to the pool. The extra wait on first launch is not measured. That includes the surfaces only if they are taken from the pool.

## Next steps

2. Add the badges and checks with today's runtime as OPEN_SYS. It keeps every right until step 3, including JIT memory.
3. Move apps: first everything except the four system apps to OPEN_APP, then `jit` apps to OPEN_JIT. Then remove what the contract refuses.
4. Host tests in `tests/integration`: each cell above that says no, a crash of each runtime, and restarts. One added check in the existing QEMU boot covers real badges and mappings.

The 32-bit Pure image keeps one runtime. It has a 256 MiB pool, 48 MiB runtime heaps and none of the separate file and network services this contract relies on.

App permissions (`sysui.rs`, `decide.rs`), trusted screens (`compositor/server.rs`) and storage are being changed by other sessions. Steps 2 and 3 add badge checks at those files' entry points after that work lands.
