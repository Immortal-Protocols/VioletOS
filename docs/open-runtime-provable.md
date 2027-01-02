# Open Runtime: a shape that can be proved

**Status:** Proposed. Nothing here is built.
**Measured on:** main at 438ff032 (December 30, 2026).
**Belongs to:** Workstream 3 of the security RFC ([#561](https://github.com/Immortal-Protocols/VioletOS/pull/561)), and it changes the order of work for the runtime split ([#569](https://github.com/Immortal-Protocols/VioletOS/pull/569)).
**Proofs run:** the second pull request ran them, on December 31, 2026, with Kani 0.68.0 on a Mac, each proof on its own with the solver stopped at 4 GiB of memory. The 15 harnesses that `tests/formal` already had ran for the first time, and each area of steps 4 to 10 has a file of Kani harnesses, a file of plain tests, or both. What they hold and how to run them is in [rust-formal-proofs.md](rust-formal-proofs.md). What failed is kept, marked, in [tests/formal/KNOWN-FAILURES.md](../tests/formal/KNOWN-FAILURES.md), with what could not be proved as the code is shipped. The design below was written before any of that, so where it says "Kani can check this" it is still a judgement from reading the code. [After the second pull request](#after-the-second-pull-request) says what the runs bore out. The measures under "What is in the way" are as taken on the commit above, before the first pull request.

## The answer

We should not try to prove the Open Runtime as it stands, and we should not rewrite it. About three quarters of it is already in small modules that build and test on a Mac. The remaining quarter is one object, `Runtime`, whose methods read app memory, decide, and act in the same function. No tool will prove that part, and its tests run against hand-written copies.

The refactor has one aim: **make the part that must be proved small, and make the rest unable to go around it.** It does that in three ways.

1. **Decide, then do.** Each rule becomes a function from plain values to a decision. It reads no clock, no global, no app memory and calls no service.
2. **One parse.** Bytes and text from an app become a typed value once. The check and the action both take that value.
3. **Permission is a value.** Only the check can make it, and the function that acts cannot be called without it. A forgotten check is then a compile error, so proving the check covers every caller.

Nine guarantees say what the proofs are for. Eleven steps in six phases follow, ordered by what the guarantees need. The mechanical split of `mod.rs` (step 3) should land before the runtime split's step 2. The split itself is done in the first pull request. Building the dispatch in the host tests follows it, one file at a time.

## Guarantees

Decided on December 31, 2026. These are what the Open Runtime promises about apps, and every proof below serves one of them.

| | Guarantee | Proved through | Steps |
| --- | --- | --- | --- |
| G1 | **Data stays with its app.** One app gets another's data only through a listed channel, and each channel is either consented by a system prompt or declared in the manifest. No app changes another's data, memory or execution | P2, P5, and the list of channels | 7, 8, 6, 11 |
| G2 | **Authority is fixed.** What an app may do is set by its sealed manifest and the user's answers. Nothing the app says raises it: not a command, a path, a name, exec or fork. A public app reaches no privileged call | P3, P5 | 5, 6 |
| G3 | **Limits hold.** An app gets no more memory, app slots, descriptors or storage than it was given, and cannot use up the runtime's own heap | P7 | 10 |
| G4 | **No input from an app crashes or stalls the runtime.** Every call gets one answer or one block, in bounded time | P1 | 4 |
| G5 | **The prompt cannot be faked.** No app draws over a prompt or the top band or answers one, and a grant is recorded only from Display's answer | P4, with Display's own proofs (RFC V3) |9 |
| G6 | **Sensors follow consent and focus.** Microphone, camera, location and biometrics only after consent and under the foreground rule, and cut off at lock, loss of focus or revocation, open descriptors included | P4 |9 |
| G7 | **Locked means locked.** While locked, no app gets touches, the screen or unlocked storage, and nothing an app does unlocks | P4 |9 |
| G8 | **An app runs only the code that was sealed.** No page is writable and executable, JIT only where assigned, bundle chunks are checked before they run, and an app cannot write its own program files | P6, P1, P2 | 4, 7 |
| G9 | **Nothing survives an app.** When it ends or is removed, its grants, sensor sessions, sockets and shared memory end, and memory is cleared before reuse | P8 | 10 |

Three terms, as decided:

- **A public app** is any app without system privileges. Apps the Agent builds are public.
- **The Agent is trusted like Home.** It reads other apps' screens and UI trees by design, so it is outside G1 and inside what must be right for G1 to hold. It therefore needs verification of its own, which this document does not plan.
- **Limits are hard limits, and only where one makes sense.** Memory, app slots, descriptors and storage have them. Processor time and fairness under load do not, and are not claimed.

### The channels of G1

Read from the code on December 31, 2026. An app is its owner (`App::owner`): a process it forks and a program it starts are the same app. The list is the type `Channel` in `channels.rs`, and each entry has a gate there. A gate asks the rule that exists and adds none. Where nothing is asked today the gate allows and its name ends in `_unchecked`.

**A. File names.** The Sentinel decides all of them (`decide.rs` `path_rule`), so their proof names that file and not the runtime.

- `/tmp` names without a leading dot: every app, with no check.
- `/tmp` dot names: the image apps whose manifest names them under `tmp:` (22 names today). The clipboard is one of them, `/tmp/.clip`, named by five apps. The runtime has no clipboard code.
- `/data` names an image manifest shares under `data:` (6 names). `/data/.publish-*` is read by the Agent only.
- Program files under `/apps`, `/bin` and `/lib`: any app reads any app's. The Shield scores it and nothing refuses it.
- A `/data` file mapped shared by two apps: a write is copied into every mapping. Nothing is asked beyond the open.

**B. Loopback.**

- TCP: the same app, or a receiver whose manifest says `serve: apps`, or Ladybird to one that says `serve: ladybird` (`loopback.rs` `may_reach_tcp`).
- UDP: the same app, or `serve: apps` (`may_reach`).
- The Agent's model: `/dev/violet/agent`, with the capability `llm`, to the listener the Agent of the boot image holds on port 1000. No `connect()` reaches that port. Port 7842 is the Agent's page service, which Ladybird reaches through `serve: ladybird`.

**C. Descriptors.**

- `socketpair` is the only local socket. A descriptor of any kind can be sent over one (SCM_RIGHTS) and no owner is checked. The queue does not record who sent it.
- Pipes, memfd, eventfd and socketpairs cross to another app only by being kept across an `execve` that changes the owner. Only Home, Settings and the Agent can cause that: for every other caller the new program stays the caller's app.
- A launch starts with no descriptors.

**D. Processes.**

- `kill`: the caller and its descendants (`signal.rs` `may_signal`). A descendant can be another app, after a start by Home, Settings or the Agent.
- `wait4` and SIGCHLD: the caller's own children.
- `/proc`: the caller only.

**E. `/dev/violet/sys` commands that carry something between apps.** Each is gated by the command table (step 5).

- The settings store: `get` and `get-prefix` by any app, `set` by those the table names.
- `notify` by any app, read by Home and by the top edge.
- What an app tells the top edge (`top say`, `playing`, `live`, `copied`, `answers`, `tell`).
- app-api: an app with a manifest exposes calls, and the Agent calls the app in front.
- The UI tree an app wrote, read by the Agent.
- The screen: `front`, `screenshot`, `picture`, `gesture`, `screen-share`.
- `open`, `launch`, `open-here`, `home`.
- Facts about other apps: `running` by any app, and `memory`, `storage`, `consents`, `diary`, `incident`, `log`.

**F. Execution.** No data passes, but one app changes whether another runs.

- The app in front closes one behind it for a slot.
- Loopback traffic keeps the receiver running.
- The Shield ends a family of processes.
- `install`, `uninstall`, `update`, `overlay`.

Checked and found not to be channels: futex (per app), file locks (always granted), SysV shared memory, message queues, ptrace, `process_vm` and pidfd (no such calls), `shm.rs` (host to guest, emulator only).

**Open: not yet ruled out.** Each must be read and either listed or shown closed before G1 is a theorem.

- The bundle page cache shared between apps (`vfs.rs`).
- Bluetooth clients in `hcimux.rs` and `btlink.rs`.
- The VPN socket kind: WireGuard sees other apps' packets.
- GPU contexts, the audio mix, the microphone, and the DNS cache in `names.rs`.
- `usb_serial.rs` and `credential_runtime.rs`.
- `app_motion` drawing another app's last frame.
- `ephemeral_settings` in `device.rs`.
- The Preview caller of app-api over shared memory.
- `/tmp` quota charges moving between owners (`tmpquota.rs`).
- Whether shared mappings and the working directory survive an in-place `execve` that changes the owner.
- The `/dev/violet/sys` arms not yet read for this list.
- Who sent a passed descriptor: the queue would have to record it before the gate can take both apps.

Left out on purpose: timing and other side channels, what the services and the kernel must uphold (assumed here, proved elsewhere), and two apps the user gave the same permission.

## What we want to prove

| | Property | Where the rule is today | What stops a proof |
| --- | --- | --- | --- |
| P1 | Bytes from an app never make the runtime panic, overflow or read out of bounds | `elf.rs`, `bundle.rs`, `inflate.rs`, `shm_ring.rs`, `cmsg.rs`, `sockaddr.rs`, and decoding written inline in `syscall.rs` and `sockets.rs` | `bundle.rs` mixes its parser with 9 global tables and SHA-256 assembly. The inline decoders are not functions |
| P2 | Every path an app names is normalised and checked before a file is touched | `fs::normalize`, `manifest.rs` `path_allowed`, Sentinel's `decide.rs` | `syscall.rs` calls the check by hand in 13 places. Nothing forces a 14th |
| P3 | A `/dev/violet/sys` command runs only for a caller the table allows, and an unknown command is refused | `sysui.rs` `may`, `policy.rs` `sys_cap`, then a 700-line `match` in `device.rs` | The line is split into words three times: by each check and again by the `match`, which adds its own conditions per arm. (`may` already refuses a verb it does not list, since #579) |
| P4 | No microphone, camera or biometric use without the consent the state machine records; the lock cannot be skipped | `mic_policy.rs`, `sysui.rs` `Consent`, `lock.rs`, `snapshot.rs`, `lifecycle.rs` | They key state on owner strings, and read the clock and Display's page through globals (61 calls to `trusted_ui::covers()`) |
| P5 | A runtime of one tier sends a service only what the split's badge contract allows that tier | Nowhere. 160 calls to other services across 12 files | No single place the calls pass through |
| P6 | No page is writable and executable | `vma.rs` | Nothing. Already proved by walking every state ([rust-formal-proofs.md](rust-formal-proofs.md)) |
| P7 | Each count an app can raise has a limit, checked before the runtime allocates | In the files that keep each count, listed in one table (`limits.rs`): the frame ledger in `procmgr`, `Runtime::app_limit` for app slots, the 1,024 descriptors of `syscall.rs` and `sockets.rs`, the `/tmp` quota in `tmpquota.rs` (18 MiB and 256 entries an app), Storage's `/data` quota, `loopback.rs` `APP_PIPES` and `MAX_PIPES`, the sockets of `slots.rs`, and the counts in `signal.rs`. (`QUOTA_APPS` is not a limit: it is how many apps the socket and name quotas are worked out for) | One count has no limit. Nothing bounds what one app takes of the runtime's heap: the runtime only closes the largest holder when the heap runs low. (Fixed in the third pull request: every descriptor that is added, by `dup`, `F_DUPFD` and SCM_RIGHTS too, is counted against the 1,024, and an epoll instance therefore watches at most 1,024) |
| P8 | Ending an app releases everything keyed to it | `mod.rs` `reap`, which takes the steps of `limits.rs` `END` in order, with `release_objects` and `contain.rs`. (`manifest.rs` `forget_app` runs when an app is removed and `device.rs` `revoke_mic` when consent is withdrawn: neither is part of ending an app) | The steps are a list, but nothing yet shows that each row of the table is empty after them. Three things stay by design or by omission: the app's `/tmp` files and their quota charge, an ended child's record until its parent waits, and a pipe another process still holds an end of |

P5 is a second line. The services enforce the contract (M3) and `cap_verify` proves the kernel side (V5). The runtime's own table catches a mistake before it becomes a `DENIED` on a phone.

## What is in the way

| Measure | Value |
| --- | ---: |
| Rust in `runtime/open`, without tests | 66,108 lines in 112 files |
| Lines in methods on `Runtime` | 17,272 (26%), in 17 files |
| Largest of those | `syscall.rs` 4,458, `device.rs` 3,500, `mod.rs` 3,266, `sockets.rs` 1,546 |
| Fields in `Runtime` / `App` | about 60 / 23 |
| Files the host tests cannot build | 6: `mod.rs`, `syscall.rs`, `device.rs`, `sockets.rs`, `trusted_ui.rs`, `guard.rs`. (`net.rs` and `data.rs` are built already, for the bridges that run them) |
| Hand-written stand-ins for them in `tests/integration/open` | 2,886 lines |
| Clock reads (`sys::now_ns`) | 256, of which 124 are in `syscall.rs`, `device.rs` and `mod.rs` |
| `unsafe` / `static mut` | 410 / 109 lines, mostly in `scanout.rs`, `sys.rs`, `mod.rs`, `pixels.rs`, `data.rs` |
| Build conditions on architecture | 198 for AArch64, 32 for ARM |
| Kani proofs written for Open Runtime code | 4, all on `vma.rs` |
| Kani proofs in `tests/formal` that have ever been run | 0 of 15. They were only type-checked ([rust-formal-proofs.md](rust-formal-proofs.md)), and `runtime-proofs.yml` runs only `runtime/verify` |

Three things follow from this.

**The stand-ins are the gap.** [tests/integration/open/mod.rs](../tests/integration/open/mod.rs) says so itself: `front.rs` copies the system call dispatch, and "it is the part a host test cannot vouch for". A proof attached to a copy proves the copy.

**`mod.rs` is why the others cannot be built.** I added the unbuilt files to the host test crate as an experiment. It stopped at 530 unresolved names before type checking. Nearly all were the types `mod.rs` defines (`Runtime`, `App`, `Wait`, `Outcome`, `FileRef`, `Gate`) and the kernel calls in `sys.rs`. `mod.rs` held those types in the same file as the boot code, the serve loop and fixed addresses. They are now in `state.rs`, and the open-file types of `device.rs` in `file.rs`.

**The split is needed but is not enough.** `Runtime`, `App`, `Thread` and `Wait` have fields whose types the host's build of the Open Runtime does not have (`device.rs` `Shell` and `Surface`, `net::Net`, `guard.rs` `ScoreLink`, and about ten more). `guard.rs` looked like the cheapest case, since 13 of its 15 uses of `sys` are the clock, but it also needs the shipped `App` and `Runtime` on the host. So the files join the host build in an order, given under step 3.

**Whole-dispatch proofs are out of reach.** `Runtime` holds strings, vectors and shared cells. Kani is bounded and pays heavily for each. So the proofs go on the cores, and the types carry them to the callers.

## Rules for code that is to be proved

- **A core takes values and returns a decision.** The time is an argument. Whether the screen is covered is an argument.
- **No allocation in a core where a slice or a fixed array will do.** Where a list is needed, give it a stated bound.
- **No `unsafe`, no `static`, and no build condition except `vma::WIDE`.** Each core is then proved twice, for 32-bit and 64-bit apps, and not once per board.
- **Checked arithmetic on anything an app supplied.** No `as` that can shorten a number.
- **Hardware and other services sit behind one module chosen at build time**, the way the host tests already replace `sys` and `pool`. Not a trait object: the runtime has 8 KiB left in its load window on the G Play and 33 KiB on the G Pure (#569), so each step must be checked for size.
- **Nothing added on a hot path.** A permit is a type with no size. A decision is a small value on the stack, never a list on the heap. A typed command borrows its words from the line. Proof-only code is under `cfg(kani)`. The hot paths are read, write, futex, poll, page faults, touch and presenting a frame.
- **A proof names the shipped file by `#[path]`** and lists what it assumes, as `runtime/verify/README.md` does.

## Steps

Six phases, in the order the guarantees need them. Each step is one pull request or a short series, and each has a check that says it is done. "Others in it" counts open pull requests that touch the file today: `device.rs` 21, `mod.rs` 12, `syscall.rs` 8, `trusted_ui.rs` 7, `sysui.rs` 4.

It lands as three stacked pull requests:

1. **Refactors.** Every step's change of shape, with no change in behaviour. Checked by the host tests, the emulator test, and the runtime's size and speed. The typed command table keeps today's rule for a verb it does not list, which is refusal, and gives it a name (`UNLISTED` in `sysui.rs`).
2. **Proofs, with what they find.** A proof that fails is kept, marked as a known failure with its counterexample. Done, for what builds on a host as shipped: see [After the second pull request](#after-the-second-pull-request). It changes no shipped source.
3. **Fixes.** Each turns a known failure into a pass. (Refusing unlisted commands is not among them: #579 did it already.)

### Phase 1: ground

No guarantee lands here. These make every later proof a proof of the code the phone runs.

| | Step | Done when | Files | Others in it |
| --- | --- | --- | --- | --- |
| 1 | **Run what is written.** The 15 `tests/formal` Kani proofs run in `runtime-proofs.yml`, started by changes to the files they cover (RFC V1) | All 15 pass in CI. They have never run, so expect to fix some | Workflow, `tests/formal` | None |
| 2 | **Pass the time in.** A rule module takes the time as an argument. The glue (methods on `Runtime`) and the hardware edge read the clock at the point they do today and hand it over, one hop | No rule module reads the clock. Code that measures keeps its own read | `hotswap.rs`, `wifi.rs`, `overlay.rs`, `appstore.rs`, and one line at each caller | Few |
| 3 | **Split `mod.rs`.** Its types go to `state.rs`, a file with no hardware in it, the open-file types of `device.rs` go to `file.rs`, and the error numbers to `errno.rs`, which the host tests build. Boot, the serve loop and fixed addresses stay. The host tests then take the shipped files one at a time, in the order below | The split: done in the first pull request, as pure moves. The host build: `front.rs` is deleted and the host tests pass on the shipped dispatch | `mod.rs`, `device.rs`, `syscall.rs`, `tests/integration/open` | 12 |

The order in which the shipped files can join the host build, with what each replaces and needs:

1. `file.rs` replaces the stand-in `File`. It needs `front.rs` ported to `Kind`, a host `usb_serial::Port`, and `data::hclose` in the host's `data`.
2. `state.rs` replaces the stand-in `App` and `Runtime`. It needs the types its fields name.
3. `guard.rs`. The fake `sys` gains `tcb_suspend` and `tcb_resume`.
4. `sockets.rs`, with the Open Runtime's `net` pointed at the net bridge's.
5. `syscall.rs`, which deletes `front.rs`. The fake `sys` gains about 25 names.
6. `trusted_ui.rs`.
7. `device.rs`, last, after its camera, fingerprint, microphone, PCM and drawing parts are cut out.

### Phase 2: hostile input (G4, and the bundle half of G8)

Runs beside phase 1. It touches nothing the security work is changing.

| | Step | Done when | Files | Others in it |
| --- | --- | --- | --- | --- |
| 4 | **Parsers and decoders.** `bundle.rs`'s tables and SHA-256 move to their own files. The decoding written inline in `syscall.rs` and `sockets.rs` (time values, signal actions, poll and epoll records, I/O vectors) becomes functions over `&[u8]` (RFC V4) | Kani shows no panic, overflow or out-of-bounds read in `elf`, `bundle`, `inflate`, `shm_ring`, `cmsg`, `sockaddr` and the decoders, for both app widths, and that a chunk is checked before it is used | `bundle.rs`, a new decode module, small cuts in `syscall.rs` | Few |

### Phase 3: authority (G2)

First of the guarantees about what an app may do, because the checks on a command are spread over three places today (an unlisted command is already refused, since #579) and the runtime split needs its table.

| | Step | Done when | Files | Others in it |
| --- | --- | --- | --- | --- |
| 5 | **Commands.** `sysui.rs` parses a `/dev/violet/sys` line into a `Command` once. `may` takes the `Command` and returns a permit. The `match` in `device.rs` takes both. The conditions some arms still check themselves stay there in the refactor and move into `may` with the fixes. A line with no first word is answered `error unknown command`, as before, and an unlisted command is refused (RFC V2, and the default-deny of Workstream 1) | Proved: a public app gets a permit for no privileged command, whatever it writes, and exec and fork never widen what a process holds | `sysui.rs`, `device.rs`, `trusted_ui.rs`, `manifest.rs` | Most. The default-deny change is in already (#579) |
| 6 | **Service calls.** One module for calls to other services, with the operation as a type and a table of which tier may send it | Proved: a runtime sends only what the split's badge contract allows its tier. No call to a service is made outside the module | 12 files, mostly `memory.rs`, `datalink.rs`, `netlink.rs`, `btremote.rs` | Few |

### Phase 4: separation (G1, and the rest of G8)

Step 7 collides with little and can start as soon as step 3 lands.

| | Step | Done when | Files | Others in it |
| --- | --- | --- | --- | --- |
| 7 | **Paths.** `at()` returns a checked path, and the file operations in `vfs.rs` and `fileops.rs` accept only that | Proved: no path reaches another app's files or an app's own program files for writing. No file operation compiles without a checked path | `syscall.rs`, `vfs.rs`, `fileops.rs` | Few |
| 8 | **Channels.** Write the closed list of ways data passes between apps (the list under Guarantees, the type `Channel` in `channels.rs`). Each gets one gate that takes both apps and returns a permit | The list is in the code as one type. Proved: each gate allows a crossing only with consent or a manifest entry on both sides, or within one app | `loopback.rs`, `shm.rs`, `sockets.rs`, `syscall.rs`, `manifest.rs` | Some |

### Phase 5: state (G5, G6, G7, then G3 and G9)

| | Step | Done when | Files | Others in it |
| --- | --- | --- | --- | --- |
| 9 | **State machines.** Owners become small numbers, and the lock and cover state become arguments (RFC V3) | Every state walked, as `scene_proofs.rs` does: no sensor without consent and focus, a grant only from Display's answer, nothing an app sends leaves the locked state | `mic_policy.rs`, `sysui.rs`, `lock.rs`, `snapshot.rs` | Some |
| 10 | **Limits and cleanup.** One table of what an app can hold (`limits.rs`), with its limit and what releases it. Taking goes through a function that checks the limit, and ending an app walks the list of releases. The first pull request has the table, the list, and `reap` walking it. The places that take still compare for themselves, with the table's numbers | Proved: no count passes its limit, the three without one today included (descriptors by `dup`, `F_DUPFD` and SCM_RIGHTS, epoll interest, the runtime's heap), and after an app ends every row for it is empty or the table says why it is not | `limits.rs`, `mod.rs`, `syscall.rs`, `sockets.rs`, `signal.rs` | Many |

### Phase 6: only if needed

| | Step | Done when | Files | Others in it |
| --- | --- | --- | --- | --- |
| 11 | **Break up `Runtime`** into processes, files, screen and policy, so a handler's signature says what it can change | A call from one app cannot borrow another app's state. Do it only if steps 7 and 8 leave the second half of G1 (no app changes another) unproved | The four large files | All |

### What lands when

| After | Guarantees with a proof |
| --- | --- |
| Phase 2 | G4. G8's bundle check, with the page rule already proved |
| Phase 3 | G2 |
| Phase 4 | G1 for data, G8 whole |
| Phase 5 | G5, G6, G7, G3, G9 |
| Phase 6 | The rest of G1, if it was left |

### After the second pull request

The second pull request is proofs only. This is what it delivered against each step's "Done when", and what it did not. The counts, the bounds and the commands are in [rust-formal-proofs.md](rust-formal-proofs.md). Every failure named here has a row in [KNOWN-FAILURES.md](../tests/formal/KNOWN-FAILURES.md).

| Step | Delivered | Not delivered |
| --- | --- | --- |
| 1 Run what is written | The 15 harnesses ran for the first time. 8 passed as written. 7 sent the solver past 4 GiB and were made smaller until they passed. None failed on shipped code | `runtime-proofs.yml` does not run them yet. They were run by hand, one at a time. `tests/formal/run.sh` runs them all and checks the marks |
| 3 Host build | Nothing. It is not part of this pull request | The shipped dispatch is still not built on a host. `syscall.rs`, `sockets.rs`, `device.rs`, `trusted_ui.rs`, `mod.rs` and `guard.rs` are in no proof, and `front.rs` still stands |
| 4 Parsers and decoders | Kani: `sockaddr`, `cmsg`, `shm_ring`, the decoders of `decode.rs`, the header half of `bundle.rs`, short ELF images, and gzip files of stored blocks. Plain tests over the shipped functions for the rest | Not by Kani, only by enumeration and comparison tests: Huffman blocks in `inflate.rs`, `parse_metadata` and all of `bundle_sealed.rs`, `elf::check`. "A chunk is checked before it is used" is proved for the guard of `check_chunk` only: no harness reaches the hash. Only a 64-bit `usize` was run. Two decoder harnesses (an AArch64 app has no interval timer, a gap) are known failures. One ELF harness and four plain tests of `inflate.rs` and `bundle_sealed.rs` were, and the third pull request fixed them: `gunzip_checked` compares the CRC-32 of the trailer for a package handed to an install with no verified hash (`gunzip` still reads none: a stored package is compared with its directory entry, and the `VGZ1` boot image is a gap left to decide), `Huffman::new` refuses an over-subscribed table, `sealed::widen` and `check` take any 64-bit place, and `mixed_pages` sees the last page. Where `decode.rs` differs from Linux on purpose, the harnesses state what it does and pass |
| 5 Commands | `sysui.rs` `may` walked for every listed verb against the installed callers and the plain image app, with Kani for a free caller on fixed commands. An unlisted verb is refused | "A public app gets a permit for no privileged command" failed for `may` alone: the arms in `device.rs` and `power.rs` and the Sentinel refused those commands. Fixed in the third pull request: `may` asks their conditions itself, from facts `Caller` now carries, and every caller reads the line it read before. How `trusted_ui.rs` fills those facts in is read, not proved. Exec and fork are proved only as: a caller with no identity is never permitted more than the image app it was |
| 6 Service calls | `services.rs` table: the App and Jit tiers are allowed nothing, since every row is for the system tier, and the slot numbers match `supervisor.c` | The system tier, the only one a phone runs, may send an operation with no row. That every call goes through the module rests on a text scan |
| 7 Paths | `manifest.rs`, `paths.rs`, `policy.rs` and the Sentinel's `decide.rs` are the shipped files. No owner gets a token over another owner's `/data` name in anything tested | `Runtime`, `App` and `Store` are stand-ins written in the proof file, so the results are about the rule given an owner and a path, not about how the phone sets them. Kani could not take `normalize` or `path_rule` at any bound, so these are exhaustive plain tests on short paths. A token can still be made without the check from inside `runtime/open`. Program files and plain `/tmp` names are shared, as the channel list says |
| 8 Channels | The two loopback gates allow a crossing only with the receiver's manifest entry. `kill` and `wait4` stay inside one app for a public sender | That last result holds on a four-process model written in the proof file, with an assumed fork and exec rule. The gates whose names end in `_unchecked` ask nothing. A core app's `kill` and `wait4` cross owners |
| 9 State machines | Limited to what builds as shipped: the pure rules of `mic_policy.rs`, `Consent` in `sysui.rs`, the power key in `lock.rs`, and `Pass` and `Ui` of Display's `trusted.rs`, walked state by state (`Ui` to a depth) | Owners are still strings and the lock and cover are still globals, so nothing is proved about the callers. Not proved: a snapshot never shows another owner's content, a sensor is off without consent and focus end to end, nothing is reachable while locked from the runtime's side |
| 10 Limits and cleanup | `limits::take` proved against the table. The `/tmp` quota walked over the shipped `Quota` and `Fs` | The heap is still without a limit. Fixed in the third pull request: descriptors go through `limits::fd_number`, which asks `take` and is proved, epoll interest is bounded by it, and the three `/tmp` quota failures are gone. That `syscall.rs` adds a descriptor nowhere else is a scan of its text, because it cannot be built here. Every row but descriptors is still compared where it is taken |

So no guarantee is a theorem yet. G4 is the closest: what Kani reaches passes, apart from the known failures. For the others the proofs cover the rule modules, and the glue that calls them is still read, not proved.

Steps 1, 4 and the first half of 2 can start now. Step 3 is a move of code with no change in behaviour, in the file a dozen branches touch: one fast pull request, announced first, on a quiet day.

## Decisions on the gaps

The proofs left places where the runtime has no rule (the GAP rows of [tests/formal/KNOWN-FAILURES.md](../tests/formal/KNOWN-FAILURES.md)). These were decided on January 1, 2027. None is built yet. Each names what to check first, because what relies on today's behaviour has not been looked at.

The principle behind them: the Open Runtime keeps apps apart. Where Linux would let two apps reach each other and VioletOS has not asked the user, VioletOS refuses. A core app (Home, Settings, the Agent) that runs another app's program itself is the one party with exceptions, and each exception is explicit. Stage 0 found one such place: the Agent running its native build tool. Home, Settings and the Agent open an app by a command to the runtime, which makes the process itself with three fresh descriptors, so nothing is inherited there.

| # | Gap | Decision | Check before building |
| --- | --- | --- | --- |
| 1 | `kill` and `wait4` ask only about descent, so a core app reaches the app its child became | A signal or an exit status stays inside one app, except from the core app that launched the process. No behaviour changes. The gates take the two owners and that fact, so the proof is about shipped code and not a model | Nothing |
| 2 | `execve` into another app keeps every descriptor that is not marked close-on-exec | On an `execve` that changes the owner, the runtime closes everything except standard input, output and error and what the launcher marked to keep. The mark is VioletOS's own (Linux has none), set by the launcher for each descriptor, and cleared in the launched app. An `execve` inside one app is as on Linux | Done: the Agent hands its build tool three pipes as 0, 1 and 2 and nothing else. Nothing needs the mark today |
| 3 | Any app's manifest may say `serve: apps`, so two public apps can open a socket between them with nobody asked | Only an image app may serve other apps. A public app's `serve: apps` is ignored. It may still serve its own processes and, with `serve: lan`, the network | Done: no app in the tree says it. Store apps' manifests are in their own repositories and were not read |
| 3 | A descriptor of any kind is passed over a socket pair | No new rule. A descriptor passes only over a socket pair, and a pair reaches another app only by decision 2's keep mark. The queue records the sender's app, for the proof and for logs | Nothing |
| 4 | The service table does not bound what the phone sends | The table binds at build time. A request is a constant of a type only `services.rs` can make, and the entry that takes raw numbers is removed, so an unlisted request does not compile. No lookup at run time. A request whose operation is computed gets an explicit conversion over its few cases where it is made | Done: three, each a choice among two or three constants |
| 5a | Any app reads any app's program files | An app reads its own program files, the system's shared parts (`/bin`, `/lib`), and the packages of a shared list. The image and the store say what is on that list; an app's manifest cannot. An app the Agent built is never on it. Listing `/apps` shows an app itself and the shared packages | Done: Python is in `/bin` and `/lib`. See below for what else must stay readable |
| 5b | A `/tmp` name without a leading dot is every app's | Each app has its own `/tmp`: the same name in two apps is two files, and a listing shows an app its own. The reserved dot names stay, as the one way image apps share on purpose | Done: no shipped app. The runtime's own `/tmp/get-SHA256` install staging does |
| 6a | An app's `/tmp` files and their charge stay when it ends | They are deleted, and the charge released, when the app's last process ends. Reserved dot names are left alone | Done: none found. One test program does |
| 6b | Nothing adds up one app's share of the runtime heap | Not decided. The large holders are each limited for an app already (pipe bytes 1 MiB, `/tmp` 18 MiB, and fixed counts). The open choice is a count for each app kept by the allocator, with an app over its share closed, or the sum of the limits that exist | The heap's size on each phone, and what the heaviest apps hold |
| 7 | The unpacked boot image is compared with nothing on the Moto G Play | Not the Open Runtime's to fix. See below | |

### The boot image (decision 7)

Traced by reading `main` on January 1, 2027; nothing was built or run.

- **Moto G Play.** No signature is checked at boot. With the image inside the loader there is no digest at all; with it as the ramdisk the loader compares a SHA-256 that nothing signs.
- **Moto G Pure, AArch64.** A release build's signed boot manifest holds the image's SHA-256 and a changed image is refused before the kernel starts. A developer build does not bind the image unless `VIOLET_BOOT_BIND_APPS=1`.
- **Emulator.** The default build does not bind the image, and `test_system.py` changes a kernel byte and a root task byte but has no case for a changed image.
- **Updates.** An update's signature covers the whole slot, image included, before the slot may boot. Nothing checks it again at each boot.

An app from the image is a system app, and its manifest is read from the same image. So a changed image gives itself what is kept for Home, Settings and the Agent. A digest inside the image does not help: whoever changes the image changes the digest. The runtime already takes a SHA-256 of the image at every boot (`mod.rs` `base_os_digest`), so a compare costs nothing once a signed value exists to compare with.

This belongs to the boot chain and to the security RFC (#561), in three steps of rising cost: the signed boot manifest on the Moto G Play as the Pure has it; a changed-image case in the emulator test and the image bound in the builds people carry; and a locked bootloader ([docs/fogona-bootloader-lock.md](fogona-bootloader-lock.md)), which alone stops someone who can write the whole boot image.

## The glue, and the order of what comes next

Locked in on January 1, 2027, with the decisions above.

The proofs cover the rules and the parsers, about 9,000 of the runtime's 74,000 lines. The glue is what every app request passes through: `mod.rs`, `syscall.rs`, `sockets.rs`, `device.rs`, `trusted_ui.rs`, `guard.rs` and the two files of their types, about 18,000 lines. It runs on every phone on every request. No proof builds it, and the host tests run a stand-in of it (`tests/integration/open/front.rs`), so only the emulator test runs the shipped lines. Nothing shows that the glue always asks a rule, or asks it about the right thing.

Three things are done to it, all three:

1. **Fence it.** A function that does a thing takes a permit that only the rule can make. Each rule and the functions that act on its permit live in one module, so the constructor is private and the compiler refuses glue that acts without asking. Today the constructors are `pub(super)`, which any file of the runtime can call. No cost at run time.
2. **Build it on the host.** The kernel, app memory and the fixed addresses go behind one narrow edge. The six files join `shipped!` in the order `tests/integration/open/mod.rs` gives (`file.rs`, `state.rs`, `guard.rs`, `sockets.rs`, `syscall.rs`, `trusted_ui.rs`, `device.rs`) and each stand-in is deleted as its file joins.
3. **Thin it.** What decides moves into rule modules that are proved. For the calls where the security decisions are (open, execve, kill, the setting up of a socket, the `/dev/violet` commands) the handler is split in two: a pure function from the request and the state it needs to a description of what to do, and the code that does it. Not for `read`, `write` and the other hot calls: a description built and then carried out costs time there. The state machines of step 9 are part of this.

The end is not a proved glue. It is rules that are proved, glue that cannot skip a rule, and glue that is tested as the shipped code.

### The order

| Stage | What | Why here |
| --- | --- | --- |
| 0 | **Look and measure.** The check named for each decision above. A speed baseline on a phone (`tools/loop_bench.py`, frame times), which none of this work has had | Each decision changes something an app may rely on, and what relies on it is not known. Every later stage is held to the baseline |
| 1 | **Fences that change no behaviour.** The service table at build time (decision 4). Private permit constructors for paths, commands and channels. The signal and status gates take the owners, with today's rule written down (decision 1) | Cheap, at compile time, and the later stages are built on these modules. Decision 4 also finds every request the table missed |
| 2 | **Decisions that live in rule modules already built on the host.** Who may serve other apps (decision 3, `loopback.rs`). Program files (decision 5a, the Sentinel's `decide.rs`) | The rule is proved and host-tested as shipped code today, so these need not wait for stage 3. They close the two ways a public app reaches another's data now |
| 3 | **The glue on the host.** The whole runtime as one host library, no behaviour change (built this way, not file by file: see below) | The decisions left are in `syscall.rs` and `mod.rs`. Built before this, each would be written twice, in the phone's code and in the stand-in, and tested only in the copy |
| 4 | **Decisions that live in the glue.** Descriptors at a launch (decision 2). An app's own `/tmp` and its end (decisions 5b and 6a, together) | Now tested as the shipped code. 5b first makes 6a simple |
| 5 | **Thin the glue.** The decide and do split for the security calls, and the state machines | Last because it rewrites handlers, which is where behaviour is most likely to change. By now the host tests run the real handlers and would catch it |
| later | The runtime heap (decision 6b, not decided). The runtime split (#569), which needs stage 1's table. The Agent's own verification | |

Each stage lands as the three pull requests did: refactor, then proofs with what fails kept, then fixes. A known failure whose decision is built loses its mark in that stage.

### How stage 3 was built

Not file by file. The seven files share one `Runtime` and cannot join the test crate's stand-in one at a time without a second copy of each type they share. So the whole shipped runtime is built for the host as a library of its own (`tests/integration/glue/runtime.rs`, crate `open_runtime`, `--cfg runtime_host`), and the test binary links it.

- **The edge.** The library leaves the kernel's calls, the clock, the log and the two signature checks undefined; the test binary supplies them (`tests/integration/glue/mod.rs`). The services are the shipped servers the tests already build, joined through each module's host link. The Sentinel is the library's own.
- **Fixed addresses.** `sys::fixed(addr, len)` is the identity on the phone, inlined. On a host it asks the test kernel for memory that stands at that address. The boot path, the pool, the log page, the image and the screen surfaces go through it. Not yet: the camera, microphone, fingerprint and PCM pages, `shm.rs`, hot swap, USB and resume. A test that reaches one of those stops with the address.
- **One architecture.** The library is always the AArch64 form. An x86 host builds it with `--cfg 'target_arch="aarch64"'`, which rustc 1.91.1 allows with a lint turned off. That is a shortcut: a later rustc may refuse it, and the fix then is a cfg of the runtime's own in place of `target_arch`.
- **One phone per process.** The runtime keeps statics, so each test runs in a process of its own (`own_process!`).
- **What runs.** `start()` and `pass()` in `mod.rs` are `run()` cut in two, both inlined back into it on the phone. A test boots the runtime on an image, lets Home start, and sends an app's system call as the fault the kernel would send. The shipped dispatch answers.
- **What is tested this way so far.** The boot, decision 5a (`openat`), decision 1's gate (`kill`) and decision 3 (`bind`, `listen`, `connect` on loopback).
- **What is left.** The stand-in (`tests/integration/open/front.rs` and its `World`) and the tests on it stay. They move to the shipped dispatch as stages 4 and 5 touch what they cover, and the stand-in is deleted when none is left. No app code runs: a test plays the app.

### What stage 5 did, and what it left

Done, with no change in what any app can do:

- **A permit is used once.** `channels::Permit` cannot be copied, and the function that does the crossing takes it. A loopback connection waits on a listener only through `channels::offer`. A loopback datagram is queued by `deliver` in `sockets.rs`. `raise` takes a `Cause`: the runtime's own (a timer, a child that ended) or an app's, with the permit `channels::signal` gave for that one target. `wait_result` takes the child together with the permit `channels::child_status` chose it with. Before this the glue asked each gate and dropped the answer, so nothing tied the act to the asking.
- **An app's standing is a rule.** `loopback::standing` says whose program an app is (the image's, or a package the image pins) in one tested line. `serves` in `sockets.rs` only reads the facts.

Left, and why:

- **The decide and do split of `kill`, `execve` and `open`.** Which processes a `kill` names is read from the runtime's own tables (threads, vfork children, a process that swapped identity). A pure function needs those tables as plain values first, which is the state machine work below. `execve` and `open` are the same: their decisions that are rules are asked already (`exec_inherit`, the path rule), and the rest is reading the tables.
- **The state machines** (step 9): owners as small numbers, the lock and the cover as arguments in place of the 61 calls of `trusted_ui::covers()`. Not started.
- **Path tokens.** `Seen::held` and `Writ::held` (a path an open descriptor already holds) and `own` (the runtime's own files) are still made by the glue without asking, at 17 places. Each is right by its reason today; no type says so.
- **Two crossings with no rule**: a descriptor passed over a socket and a shared mapping (`passed_descriptor_unchecked`, `shared_mapping_unchecked`). Decision 2 closes what a passed descriptor could carry across a launch; the passing itself is still allowed between any two apps that share a socket, and sockets between apps are closed by decision 3.
- **The stand-in** (`tests/integration/open/front.rs`) and its tests are still there.

### What stage 0 found

Read on `main` at 9829d072 on January 1, 2027, by three surveys. Nothing was built or run for them, and the file and line claims were spot-checked, not all re-read. Store apps' own repositories were not read.

**Decisions 1 and 2.** Only one `execve` in the tree changes the owner: the Agent running `/apps/native-tools/bin/native-build` (`apps/open/agent/src/standalone/native.rs`). It also ends that tool and waits for it, so it is decision 1's one real user too. A core app that runs a program outside `/apps` changes owner as well (to `~hash`), and the rule must cover it. The proof's comments and the known-failures list say Home forks and runs apps; that is wrong and stage 1 corrects it. Build close-by-default; leave the keep mark out until something needs it.

- Built in stage 4: `channels::exec_inherit` answers for each descriptor, and `execve` closes what it refuses at both of its ends (in place, and a vfork child's). The keep mark is not built; nothing needs it. The working directory stays: it is a path, checked as the new owner at each use. A host test runs the shipped `execve` both ways (`glue/phone.rs`).

**Decision 3.** The single caller is `serves()` in `sockets.rs`; the mask goes there, not where the manifest is parsed. An image app updated from the Store becomes an installed app, and so do the pinned support packages, so "image app" must be said in a way that keeps those. Open: whether an installed app's `serve: ladybird` is ignored too. Separately, ChatGPT sign-in on trial builds connects to the Agent on a loopback port and looks refused since #579 changed the Agent's manifest word. Read only, not confirmed, and not this work's to fix.

- Built in stage 2: what an app serves is a `Serves` value (`loopback.rs`), made only from the manifest's words and the app's standing, and the gates take nothing else. "Image app" is said as: the image's own file, or a support package the image pins by hash (`violet-auth` is one, and says `serve: apps`). Any other app keeps `serve: lan` alone; its `serve: apps` and `serve: ladybird` are ignored. `sockets.rs` `serves` finds the standing; that function is glue and is read, not proved. Since stage 3 a host test runs it (`glue/phone.rs`).

**Decision 4.** 194 rows; about 270 places build a request; no operation or selector reaches a service as a number from an app. Three places choose at run time, each among two or three constants (`memory.rs` page write, `wifi.rs` radio power, `wifi.rs` poll hint). What the survey adds:

- For Procmgr, GPU, Files, Net and Bluetooth the `key` word is payload, not a selector, so a constant fixes service, operation and the selector only where there is one.
- One request has no row today: `OP_VK_PAIR_KEY` (`gpu.rs`, Vulkan builds). It works because the table does not bind on the phone. The typed table finds it at build time, as intended.
- `Message::call`, `Service::slot` and the fields of `Op` are public, so a private `services.rs` is not enough; today a source scan is what stops a direct call.
- Built in stage 1: `call` takes only a `Call`, made only from a named `Req`. `Message::call` stays public (every process of the system uses it), so the source scan stays for that.
- Requests are stored in queues (`wifi.rs`), so the typed request must be `Copy`.
- Inner operations that travel as payload (a file handle's read or write, power sub-commands) are not bounded by this. That is a further decision if wanted.

**The other fences (stage 1).** The command, channel and service permits already have private constructors. Only the path tokens are open: 11 constructions in the glue to remove. For channels the missing half is that no function takes the permit, and two gates are asked after the act (`sockets.rs`, descriptor passing). Beside the path fence are doors it does not close: the `Files` functions that take a bare string as the runtime, and `data::open`, the main AArch64 open, which takes a string after the check and not a token.

- Built in stage 1: a checked path token has no constructor. Only `paths::see` and `paths::change` make one, after the Sentinel's yes, and only `manifest.rs` calls them; a source scan and a plain test (`a_checked_token_is_the_rules_yes_about_that_path`) hold that. Decision 1 is in the signal and exit-status gates (`channels::signal`, `child_status`).
- Left for stages 3 to 5, where the glue builds on the host and each can be tested: the 17 places in the glue that make a token without asking (`held` for an open file's own path, `own` for the runtime's files, `to_make`), the bare-string `Files` functions and `data::open`, and making each channel's doing function take its permit (the two gates in `sockets.rs` asked after the act among them).

**Decision 5a.** The wording above is too narrow. Readable by every app must also be `/etc` (fonts, certificates, looks), `/proc`, `/`, and the two catalogue files `/apps/.home` and `/apps/.manifests`, which many public apps and the keyboard read. The shared list starts with `violet-sdk` (the native build tool links against it). `native-tools`, `agent-zoey` and `os-inputs` are read only by the Agent, which as a core app needs an explicit exemption; Settings needs one stat for an app's size. Nothing marks a shared package today; take the list from the image's pinned support rows by matched hash, never by name. Cost: the Sentinel is not given the real profile for `/apps` paths today (`manifest.rs` `path_allowed`), so that condition widens. Three test programs run or open `/apps/abichild` across apps and need a test-only entry or to run themselves.

- Built in stage 2: `path_rule_in` in the Sentinel's `decide.rs`. Under `/apps` an app reads its own folder, the two catalogues, and a package the runtime says is shared; the image's Home, Settings and Agent read every folder. The shared fact crosses to the Sentinel as one bit of the path question, set by `appstore.rs` `shared_package`: the name is on a fixed list (`violet-sdk`) and the image pins the installed version by hash. `/etc`, `/bin`, `/lib`, `/proc` and `/` are as before. A listing of `/apps` and `execve` follow, since both already ask the rule.
- What it changed for tests: three emulator test programs ran a helper that was another app's program. Each now runs itself as the child and checks that the helper is not there. The isolation probe checks that Home's program, Settings' and the victim's are not there and that `/apps` lists only itself.
- Not built: nothing yet stops an app that is not a core app from being started as the image's `home`, `settings` or `agent` other than what already does (the origin is the image's only for the image's own unchanged file in its own folder).

**Decisions 5b and 6a.** No shipped app hands a plain `/tmp` name to another app; all such exchange is by the reserved dot names. What breaks: the runtime's `/tmp/get-SHA256` install staging (read the caller's own `/tmp` instead), and the `wxprobe` test program, which keeps a counter in `/tmp` across launches (move it to `/data`). Cost: files, open descriptors, the working directory and the quota are all keyed by the path string, so a private `/tmp` needs the owner in the internal key, translated back wherever a path is shown. To settle when built: what "last process" means across hot swap and overlay, files still open through a passed descriptor, `~hash` owners, and who is charged for a reserved name after its writer ends.

- Built in stage 4: what an app calls `/tmp` is the folder `/tmp/.own/OWNER`. `paths::resolve_for` turns the app's words into the kept path at the one place paths come in (`syscall.rs` `at`, and `execve` for a "#!" line), and `paths::shown` turns it back where a path is told (`getcwd`, `/proc/self/exe`). So files, open descriptors, the working directory and the quota keep one key, the kept path, and nothing else was changed for them. The Sentinel's rule gives the folder to its owner alone and no plain `/tmp` name to anyone. The install staging reads the caller's own `/tmp`.
- What was settled: the last process is the last app slot with that owner, so an app replaced by hot swap or closed in the background starts with an empty `/tmp`. An `execve` that changes the owner counts as the old owner's process ending. `~hash` owners follow the same rule. A reserved dot name stays when its writer ends and stays charged to it. A descriptor passed to another app cannot outlive the folder, because stage 4 also closes descriptors at the only crossing (decision 2).
- What an app can notice: a listing of `/tmp` no longer shows the reserved dot names, and where the Shield names a program run from `/tmp` it may name the kept path (not checked).

### The speed baseline

Emulator only, `main` at 9829d072, `python3 tools/loop_bench.py --build --runs 3`, four cores, on a Mac that other sessions were also using. Kept in `build/bench/loop-main-0101.json` (not in git).

| Measure | Value |
| --- | --- |
| Round trips a second under load | 20,000 |
| Round trip, median and 99th percentile | 324 µs, 480 µs |
| Probe, median and 99th percentile | 65 µs, 110 µs |
| Events a second | 170,618 |
| Serving one event | 3 µs, and 2 µs of other work |
| Slowest pass | 1,594 µs |
| `fork` under load | 33 to 36 ms (1,950 ms the first time) |

**On a phone (taken in stage 1).** A Moto G Play, started in RAM with `fastboot boot` (nothing written), a lightweight developer image with the load app and the loop meter, `python3 tools/loop_bench.py --gplay LOCATION --runs 6`. The phone had its owner's apps installed and Wi-Fi joining. Each figure is the median of six runs over two starts of `main` (ca686e83). Kept in `build/bench/loop-gplay-*.json` (not in git).

| Measure | `main` | Stage 1 |
| --- | --- | --- |
| Round trips a second under load | 5,930 (5,782 to 5,999) | 5,887 (5,816 to 5,952) |
| Round trip, median and 99th percentile | 1,140 µs, 1,571 µs | 1,145 µs, 1,565 µs |
| Probe, median and 99th percentile | 204 µs, 343 µs | 205 µs, 344 µs |
| Events a second | 55,800 | 55,516 |
| Serving one event | 8 µs, and 9 µs of other work | the same |
| Requests to the process manager | 2.4 an event, 2 µs each | the same |
| `fork` under load | 2 ms | 2 ms |

One run differs from the next by 2 to 3 percent, so stage 1 and `main` are not told apart by this. The emulator is not a stand-in for the phone here: it is three times faster and did not show what follows.

**What the phone found in stage 1.** The first form of the typed request read 3 to 4 percent lower (5,716 round trips a second), on every run. The runtime is built for size (`opt-level=z`), where a struct copy is a call to `memcpy` and a small function is not inlined unless told. A request to the process manager, 2.4 of them an event, had gained a rebuild of its message, a call of its own for the link, a slot lookup and two compares that were calls. Now a `Call` holds its message whole, a service's number is its slot, the link is inlined and the copy loop compares one word. Rule for the later stages: on the serve loop's path a new type must cost no copy and no call, and the disassembly of `open.elf` says whether it does; measure each stage on the phone before its PR.

**Stage 2 on the phone.** Six runs read 5,776 round trips a second, then stage 1 booted again read 5,814, then stage 2 again 5,803. The phone had drifted about 1 percent since the stage 1 figures above, so compare a stage with the one before it in the same sitting. Nothing stage 2 changed runs for each message: two sockets of one app never ask what the app serves.

**Stage 3 on the phone.** Six runs read 5,768 round trips a second (median of 30 windows, 5,708 to 5,800), then stage 2 booted again read 5,764 (5,629 to 5,887). `open.elf` is 296 bytes larger than stage 2. On the phone `start` and `pass` are inlined back into `run`, and `fixed` is the address it is given.

**Stage 4 on the phone.** Six runs read 5,870 round trips a second (median of 30 windows, 5,808 to 5,929), then stage 3 booted again read 5,848 (5,498 to 5,926). `open.elf` is 7,520 bytes larger than stage 3. Nothing stage 4 added runs for a message; a call that takes a path pays two prefix tests more.

**Stage 5 on the phone.** Six runs read 5,783 round trips a second (5,458 to 5,943), then stage 4 booted again read 5,808 (5,686 to 5,915): 0.4% apart, inside what the phone drifts between boots. `open.elf` is 464 bytes smaller than stage 4. A permit has no size, so passing it costs nothing; `kill` makes one more small list.

## How this fits the runtime split

- **Step 3 before the split's step 2.** The split adds badge checks and three placements to the same glue. Its step 4 wants host tests for "each cell that says no". Those tests should run the shipped dispatch, not a wider `front.rs`.
- **Step 6 before the split's step 3.** "Remove what the contract refuses" then means filling in one table, and the test for each refused cell is a proof over that table.
- **The 32-bit Pure image keeps one runtime**, so its tier is always the system one. The cores are still proved for both app widths.

## What this does not give

- A proof of the whole runtime. The glue stays trusted. It is held in by types, and by tests that run the real thing once step 3's host build is done.
- Anything about the `unsafe` at the edge, `sel4.c`, timing, or two cores racing.
- Anything about the services. Each proof assumes they answer as their contract says.
- Unbounded proofs. Kani checks up to a stated size. Where a bound is chosen, the proof's notes must say why it is enough.

## Cost and risk

- **Speed.** No step may make the phone slower, and none was measured for this document. Most steps remove work: one parse of a command where there are three, numbers compared where there are strings, one clock read where a call makes several. Three places can cost time and are the ones to watch:
  - *Step 2.* A caller must read the clock where the rule read it before, so no deadline moves.
  - *Steps 4, 5 and 7.* A decoder or a check that returns a new `String` or `Vec` where today's code works in place.
  - *Step 3.* Moving types between files can change what the compiler inlines.

  Each step is measured before and after on both phones with the runtime's own meters: `tools/loop_bench.py` (time per system call and per pass of the serve loop, in a `VIOLET_LOOP_METER=1` image) and the frame figures from `frames.rs`. A step that is slower beyond the noise of two runs does not land.
- **Image size.** The G Play's 8 KiB is the limit. Compare the runtime package before and after every step.
- **CI time.** Proofs stay in `runtime-proofs.yml`, on pushes to main, not in `ci.yml`. Each new group gets its own shard with the existing 10 minute limit.
- **Merge conflicts.** Steps 3 and 5 are the two that can cost other sessions work. Both are named above.
- **Behaviour.** Step 5 changes no answer. An unlisted command is refused before it and after it (#579), so every command Home, Settings, the Agent and Topedge send is in the table already, and `sysui_host.rs` checks that each command `device.rs` answers has a rule.

## Questions

1. Should the runtime check its own tier before calling a service (step 6), given the services will check the badge anyway?
2. Is Kani with exhaustive state walks enough, or do we want a tool that proves without bounds for P2 and P3?
3. (Answered: the default-deny change to `sysui.rs` landed as #579, before step 5.)
