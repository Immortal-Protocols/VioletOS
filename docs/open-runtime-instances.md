# What several Open Runtimes cost: measured in the emulator

For [#569](https://github.com/Immortal-Protocols/VioletOS/pull/569) (docs/open-runtime-split.md), which plans three runtimes (OPEN_SYS, OPEN_APP, OPEN_JIT) and estimates 83 MiB (Moto G Pure) and 86 MiB (Moto G Play) for each extra one from the source. This measures it running: a prototype starts the one packaged Open Runtime N times, for N = 1, 2, 3, 4, 6, 8 and 12, in the 64-bit emulator with each phone's memory, in three states, and on demand. It is for reading, not for merging.

## The answer

Each extra Open Runtime costs a fixed amount that grows in a straight line from 1 to 12 runtimes: **72.8 MiB of pool** (its 64 MiB heap and two 4.4 MiB screen surfaces, of which only 4.6 MiB is ever touched), **2.0 MiB of kernel memory**, and at idle about **135 wakeups and 2.3 million instructions a second** (1.55 M in the runtime, 0.75 M in the supervisor's timekeeper serving it). That is about 75 MiB per runtime against #569's estimate of 83 MiB (Pure) and 86 MiB (G Play): the surfaces are 8.8 MiB, not 16. Idle runtimes do not slow runtime 0: its system calls, pipe round trips, page faults, /data and TCP throughput and input-to-frame time are the same at 12 runtimes as at 1. Starting one more on demand takes **0.53 s** and stopping it **0.28 s**, and the pool gets back every page. Memory is not where the phones run out. On the **Moto G Pure the 12 app slots run out first**: runtime 0's Home keeps most of them filled with the apps it warms, so from 6 to 8 runtimes the others' apps are refused. The Moto G Play's 32 slots last to 12 runtimes. For #569's three runtimes this means about 146 MiB of pool and 4 MiB of kernel memory for OPEN_APP and OPEN_JIT (1.55 GiB stays free on the Pure), but four changes in the shared services first, and slots that OPEN_SYS's cache gives way on.

## What each runtime costs

Moto G Pure profile, Apple's hypervisor (wall times), idle state, median of 3 boots (min-max):

| N | Pool held by runtimes 1..N-1, MiB | Pool free for apps, MiB | Of the held, touched, MiB | Kernel memory, MiB | Boot to all ready, s | Idle wakeups/s, all runtimes | Idle instructions/s, all runtimes (icount) | Runtime 0 syscall, µs | Pipe round trip, µs | Page fault, µs | /data write, MiB/s | Input to frame, ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0 | 1697 | 0 | 0 | 0.48 | 414 | 21.0 M | 8.96 | 24.1 | 3.39 | 8.19 | 5.9 |
| 2 | 72.8 | 1625 | 4.6 | 2.0 | 1.08 | 529 | 22.8 M | 9.21 | 24.8 | 3.41 | 8.36 | 6.5 |
| 3 | 145.6 | 1552 | 9.1 | 4.1 | 1.68 | 655 | 23.1 M | 8.79 | 25.8 | 3.62 | 8.47 | 12.1 |
| 4 | 218.4 | 1479 | 13.7 | 6.1 | 2.31 | 782 | 25.1 M | 8.59 | 26.3 | 3.56 | 8.71 | 11.3 |
| 6 | 364.0 | 1333 | 22.8 | 10.2 | 3.68 | 1031 | 27.8 M | 8.63 | 26.4 | 3.68 | 8.80 | 11.1 |
| 8 | 509.6 | 1188 | 32.0 | 14.2 | 4.99 | 1306 | 30.4 M | 8.70 | 25.8 | 3.50 | 8.43 | 6.3 |
| 12 | 800.8 | 897 | 50.2 | 22.3 | 7.48 | 1786 | 37.4 M | 8.62 | 25.8 | 3.49 | 8.42 | 6.3 |
| **each extra** | **72.8** | **−72.8** | **4.6** | **2.03** | **0.64** | **125** | **1.5 M** (+0.8 M supervisor) | flat | flat | flat | flat | no trend |
| straight line? | yes | yes | yes | yes | yes | yes | yes | | | | | |

Whole tables for every profile, mode, state and reading are in the appendix; the main differences from this one:

- **One app in each runtime** and **the mix** (Home; Ladybird, Music and Calculator, a small app of the kind Violet Agent builds, placed as #569 would; rtidle in the rest) cost the same per runtime: an app's pages are the app's, not its runtime's. The mix's extra runtimes touch 0.1 MiB more heap (Ladybird's and Music's file descriptors, sockets and program records).
- **Moto G Play profile:** the same 72.8 MiB and 2.03 MiB per runtime; 110 MiB less pool to start with (its file bridge's 64 MiB heap and its process manager's larger CSpace); 787 MiB free at 12 runtimes.
- **Deterministic counts (TCG with icount, insn_plugin.c):** every extra idle runtime adds 1.55 M instructions a second in itself, 0.79 M in the supervisor, 128 interrupts, 1,016 exceptions (system calls and faults), 602 address-space switches and 116 WFI (a core going idle and waking again) a second, all straight lines with a spread under 1% between repeats. Files, Net, Display and the process manager do not change at idle.

**Where the 75 MiB goes** (from the supervisor's count of every object it made for runtime k, the process manager's count of what it mapped, and each runtime's scan of its own pages):

| Item | Reserved | Touched at idle | With one app |
| --- | ---: | ---: | ---: |
| Heap (pool) | 64 MiB | 132-140 KiB | 136-270 KiB |
| Two screen surfaces (pool) | 8.8 MiB | 4.4 MiB (the one the runtime clears at start) | same |
| Process manager's page tables for its view | 152 KiB | | |
| Its own kernel memory (endpoints, Reply objects) | 1 MiB | | |
| CSpace (2^14 slots) | 512 KiB | | |
| Stack | 128 KiB | 36 KiB | 36 KiB |
| Windows to the process manager, Files, Net, Sentinel | 212 KiB | | |
| Its own page tables | 24 KiB | | |
| Data, bss, IPC buffer, TCB, VSpace, timer and seed pages | 30 KiB | | |
| Code (760 KiB) and /apps image (72 MiB) | 0: shared read-only with runtime 0 | | |
| **Total** | **74.8 MiB** | **about 4.6 MiB** | |

**Image size:** starting the one package N times adds nothing to the image or the package set at any N. The prototype itself adds 3.7 KB to the runtime package, 3.4 KB to the process manager's and 21.7 KB to the supervisor (much of the supervisor's is measurement code); #569 says the G Play's runtime has 8 KiB left in its load window and its package set 47 KB.

## Starting one on demand, and stopping it

| | Moto G Pure, hypervisor | Moto G Play, hypervisor | Pure, icount (guest time) |
| --- | ---: | ---: | ---: |
| Start to ready | 0.53 s (0.50-0.56) | 0.53 s | 7.7 s |
| of which the process manager zeroing and mapping 72.8 MiB | 0.28 s | | 3.3 s |
| of which gathering timer jitter for its random generator | 0.24 s | | 4.4 s (icount's timer has almost no jitter) |
| of which the supervisor building it | 1-12 ms | | 2 ms |
| Stop | 0.28-0.32 s (20 ms of it the prototype's own wait for the timekeeper) | 0.28 s | 9.2 s |
| Pool returned | all 72.8 MiB, within 4 KiB | same | same |
| Kept after stop | 38 page tables (152 KiB) in the process manager, 452 of the supervisor's 65,536 capability slots | | |
| Start again | 0.50 s | | 7.6 s |

None of these depend on how many runtimes already run. **Always running** costs the 75 MiB and the 135 wakeups a second all the time; **on demand** costs 0.53 s before the first app of that runtime can start (Ladybird's own start comes after) and nothing while it is stopped, but in the prototype each start and stop leaks 152 KiB of page tables and 452 supervisor slots, so a phone would run out of slots after about 130 starts in one boot. Both leaks are bookkeeping a real implementation fixes; the 0.53 s halves with the two cuts below (a smaller heap, a seed from OPEN_SYS).

## Speed and contention in the shared services

With the other runtimes idle or each running one waiting app, runtime 0's speed does not change with N (table above; syscall 8.6-9.2 µs, pipe round trip 24-26 µs, page fault 3.4-3.7 µs, /data write 8.2-8.8 MiB/s, TCP 5.3-6.3 MiB/s down, launch to `main()` 1-5 ms, input to frame 6-12 ms with no trend). An extra runtime's own speed is the same as runtime 0's (`bench_last_*` in the appendix: syscall 8.3-8.7 µs).

**Under load** (`pure32`, so every fork has a slot): rtbench started in every runtime at once, median of 3 boots; "median" is the median runtime's result, "worst" the slowest runtime's.

| N busy runtimes | 1 | 2 | 4 | 8 | 12 |
| --- | ---: | ---: | ---: | ---: | ---: |
| syscall, µs: median / worst | 9.9 / 9.9 | 9.0 / 9.6 | 12.5 / 15.8 | 12.0 / 15.7 | 14.4 / 17.4 |
| pipe round trip, µs: median / worst | 23 / 23 | 26 / 27 | 27 / 193 | 33 / 964 | 62 / 1,437 |
| page fault (process manager), µs: median / worst | 3.8 / 3.8 | 3.9 / 4.1 | 8.4 / 20.2 | 6.7 / 21.0 | 20.7 / 23.0 |
| fork + exit + wait, ms: median / worst | 0.60 / 0.60 | 0.53 / 0.57 | 0.55 / 0.92 | 0.56 / 1.02 | 0.63 / 6.2 |
| TCP down (Net), MiB/s: each / all together | 5.13 / 5.13 | 5.03 / 10.1 | 4.95 / 19.8 | 4.82 / 38.6 | 4.76 / 57.1 |

- **Net scales:** each runtime keeps 93% of its throughput at 12; together they move 11 times as much (the Mac's relay, not the phone's radio, is the far end).
- **The process manager is the shared service that shows:** a page fault's median cost rises from 3.8 to 20.7 µs at 12, its worst to 23 µs. It is one thread serving every runtime's faults in turn.
- **Pipe round trips' worst case is the runtimes sharing one core** (the prototype puts every runtime on core 0, as the supervisor places the runtime today): a runtime waits for the others' passes. The median stays near 30 µs to 8 runtimes.
- **Files (/data) under contention is not measured:** in these runs an app's /data could hold only the one name it had used before (`rtbench.bin`; any other name was ENOENT, a cause not found), and with one name the runtimes' copies overwrite and read each other's file. With the others idle, /data write is unchanged (8.2-8.8 MiB/s at every N).

**Display** was not measured as a shared service: it answers runtime 0 alone in the prototype, so no other runtime's frames reach it. The frame numbers above are runtime 0's frames while the others run.

## Where each phone runs out

| Limit | Moto G Pure | Moto G Play | Seen |
| --- | --- | --- | --- |
| **App slots** (one set for every runtime) | **12.** Runtime 0's Home fills them with warmed apps; other runtimes' launches are refused from N = 6-8 (wall clock; 4-5 refused at 8, 11 at 12) and from N = 2 under icount, where Home finishes warming first | 32: one refusal at N = 12 | yes |
| **Pool** (2 GiB) | 1,697 MiB free with Home; 72.8 MiB per runtime; empty at about 24 runtimes with nothing else running | 1,587 MiB; about 22 | extrapolated |
| **Kernel memory** | 2 MiB per runtime (plus a 4 MiB arena in the prototype) from the 128 MiB shared untyped; not reached at 12 | the same 2 MiB from its 64 MiB shared untyped; not reached at 12 | not reached |
| **Timekeeper clients** (27 bits of a notification) | **7 extra runtimes** on the emulator's process set; the 8th and later polled at 98,000 loop passes a second each and took a whole core | fewer: its GPU and fingerprint reader already borrow two client numbers | yes; raised to 59 with 64-bit badges |
| **Process manager's view tables** (1 MiB, 256 tables) | 38 per extra runtime: about 5 extra runtimes after runtime 0's own | same | computed; raised to 4 MiB first |
| **Supervisor capability slots** | 452 per start, not returned: about 130 on-demand starts per boot | same | computed |
| ASIDs, badges, load window, image | not limiting at 12 (the load window does not grow with N) | | |

Raising the Pure to 32 slots (`pure32`) removes the refusals at 8 and 12 runtimes; the 20 extra app slices take 72 MiB of kernel memory that would have to come out of the pool's 2 GiB.

## Problems the prototype ran into, each a change #569 needs

1. **The process manager loads one program at a time.** It keeps one load in progress (`server.rs` `load: Option<Load>`), so two runtimes starting apps at once made one launch fail ("the process manager refused the program"). Loads have to be per runtime or per slot.
2. **Its prepared-surface pool is mapped in one runtime's address space.** A surface prepared for one runtime and reused by another faulted it. The pool has to be per runtime.
3. **Slot eviction is per runtime.** A runtime closes its own cached apps only when its own table is full, which with shared slots never happens, and it can never close another's. With Home warming apps behind it, either slots starve the other runtimes or, when a runtime may evict its own to warm another, it closes and warms for ever (it did: 29 times in one run, 40-50% of a host core). OPEN_SYS has to own eviction across runtimes, and warming has to yield to the others.
4. **Starting runtimes together on OPEN_SYS's core can stop it.** Seven runtimes gathering timer jitter at once on runtime 0's core held it off long enough for the supervisor's stall check to stop it. They have to start one after another (as #569 orders them) or at a lower priority.
5. **The timekeeper's 27 clients** are too few on the G Play and tight on the Pure (above).

## The cheapest ways to cut the cost

1. **The heap: 64 MiB reserved, about 0.3 MiB used.** Map it as it is used, or give OPEN_APP and OPEN_JIT 8 MiB: about 56-63 MiB less per runtime, and 0.25 s off an on-demand start (most of the process manager's 0.28 s is zeroing those pages).
2. **The surfaces: 8.8 MiB, one of them touched.** Take them when the runtime first has something to show: 4.4-8.8 MiB.
3. **The idle loop: 135 wakeups a second.** A runtime with nothing in front could sleep until an event: most of its 1.55 M instructions, the timekeeper's 0.79 M and 116 WFI wakeups a second each, which matters more for battery than for CPU.
4. **The random seed:** seeding from OPEN_SYS or the hardware seed alone instead of timer jitter takes 0.24 s off every start.
5. **Kernel memory: 1 MiB of own kernel memory and a 512 KiB CSpace** could be about 0.2 MiB for a runtime that holds few app threads: about 1.3 MiB each.

With 1 and 2, an extra runtime would hold about 10 MiB instead of 75.

## What this means for #569's three runtimes

- **Memory fits easily,** better than estimated: OPEN_APP and OPEN_JIT take 146 MiB of pool and 4 MiB of kernel memory; 1,552 MiB stays free on the Pure with Home, 1,442 MiB on the G Play. With the heap cut, 20 MiB.
- **App slots are the Pure's real limit,** as #569 suspected, and worse than its "reserve about 4 for OPEN_SYS": today's warm cache takes them all. On the Pure, OPEN_SYS's cache must give slots back when another runtime needs one, or the Pure needs more slots at 4 MiB of kernel memory each.
- **Idle cost is small but not nothing:** two extra runtimes add about 270 wakeups and 4.7 M instructions a second, and a fifth of that again in the supervisor. Worth the idle-sleep change before OPEN_JIT runs always.
- **OPEN_JIT on demand is the right call:** 0.53 s to start (0.25 s with the heap and seed cuts), everything back at stop. Fix the two leaks first.
- **Step 2 must first change the process manager** (per-runtime loads, surface pools and view-table accounting, slot assignment), **the timekeeper** (more clients, at least on the G Play), and **start order** (one at a time).
- **Display composition across runtimes,** the part users would notice, is untested here.

## What the emulator cannot show

- **The phones' speed.** Under Apple's hypervisor a system call costs 8-9 µs and a page fault 3.5 µs, set by the Mac and HVF's trap costs, not by a Cortex-A53 or the G Play's cores. Compare counts with each other, never with the handset. The instruction counts convert to time only with the phone's clock and instructions per cycle: 2.3 M instructions a second is roughly 0.1-0.2% of one A53 core at 1.5-2 GHz.
- **Caches and memory bandwidth.** QEMU models neither: a runtime's code is shared, but its heap, surfaces and loop evict other data from the caches on a phone, which nothing here sees.
- **The GPU,** which only the G Play uses and the emulator has none of.
- **Battery and heat.** Wakeups and WFI counts are the proxy; a phone has to be measured.
- **Eight cores** (the emulator has four), the phones' own boot (the emulator's kernel memory is the phones' in size, not in layout), their storage and radios (the emulator's file and network numbers are its virtio disk and the Mac's network relay).
- **Timer jitter:** under icount the random generator's seeding takes 4.4 s instead of 0.24 s, because icount's timer is deterministic; the icount start times are dominated by that.

`tools/measure_rt/phone_readings.py` takes the readings that matter most on a spare phone: it pushes the same benchmark app over USB (gone at the next restart; nothing is flashed), runs it, reads the runtime's own memory and loop lines, starts several idle apps, and with `--minutes` samples the battery. It runs one runtime (the phones' images have one), so it calibrates the per-runtime figures above rather than repeating them.

## Repeating it

```sh
tools/measure_rt/build.sh pure     # and play, pure32: build/sel4/measure-*
tools/measure_rt/campaign.sh       # every run, resumable, each boot under the shared heavy-job lock
python3 tools/measure_rt/analyze.py data/open-runtime-instances/pure --report
```

The raw results are in [data/open-runtime-instances](../data/open-runtime-instances): one JSON file per boot (the plan, each runtime's counters, the supervisor's and process manager's records, the scans, the idle windows, the benchmarks, the Mac's load before and after, and each log's last 2,000 characters). 63 boots per profile under the hypervisor (7 counts × 3 states × 3 repeats), 42 under icount (2 repeats: counts are deterministic to within 1%), 12 with 32 slots, 15 for contention. Each hypervisor boot waited for the Mac's 1-minute load to fall below 6 (at most 5 minutes) and then took the shared lock, so no other heavy job ran during a reading; a run's load is in its file.


## How it was measured

### The prototype

A measurement build (`tools/measure_rt/build.sh`, `VIOLET_MEASURE_RT=1`; no normal build has any of it) starts runtime 0 as today and, once it is ready, runtimes 1 to N-1 ([system/supervisor/measure_rt.h](../system/supervisor/measure_rt.h)). Each extra runtime is the same package in a process of its own:

- **Its own:** VSpace, CSpace (2^14 slots), TCB, 128 KiB stack, data and bss pages, IPC buffer, 1 MiB of kernel memory for its endpoints and Reply objects, fault endpoint, timekeeper client and badge (0x100 + k) on every service it calls.
- **Shared, read-only:** its code (copies of runtime 0's frame capabilities, never new frames) and the /apps image (QEMU's read-only window).
- **From the pool,** through the process manager: its 64 MiB heap and two screen surfaces (4.4 MiB each), mapped where runtime 0 has them.

Everything the supervisor makes for runtime k comes from one 4 MiB arena untyped, counted by kind as it is made ([memory.h](../platform/sel4/board/memory.h) `mrt_count`) and given back by one revoke when it stops.

The process manager serves every runtime as a client ([process.rs](../system/procmgr/process.rs) `clients`): its own window, status page and capability slots per runtime, one shared set of app slots that a runtime claims (`CLAIM`) and uses by number, so no request is translated. Files, Net and the Sentinel give each runtime a window of its own, chosen by badge. Display answers runtime 0 only.

The emulator gets a phone's memory ([tools/measure_rt](../tools/measure_rt)): 4 GiB of guest RAM, the phone's 2 GiB pool in one piece at 0x80000000, its process manager CSpace (2^20 slots), file-bridge heap and app slots, and a kernel with the phone's kernel memory (`pure-memory.dts`: 274 MiB, as the Pure; `play-memory.dts`: 282 MiB in the G Play's pieces, the phone has 256 MiB). `pure32` is the Pure with 32 app slots and the 72 MiB of kernel memory their slices need.

### Shortcuts that could change a number

1. **Display shows only runtime 0.** The others' calls to Display are answered DENIED, so their frames are drawn into their own surfaces and never composed. Display's contention is therefore only runtime 0's frame path measured while the others run; their own presents cost Display nothing.
2. **No touch, audio, camera, fingerprint, Bluetooth, USB or emulator ring in runtimes 1 and up.** They never ask Runtime (component 3) for focus or the lock. Music runs there without sound.
3. **Runtime (component 3) sees every runtime with runtime 0's badge,** for the few calls they make at start.
4. **None of the split's rules is enforced:** placement, rights, the empty owner, who may assign slots, JIT memory.
5. **/data is runtime 0's.** Extra runtimes use the same /data through the file bridge (their LOAD reads nothing again); they never unlock it.
6. **Surfaces come from the pool.** On the phones runtime 0's two come from fixed memory outside it (the emulator's do too); an extra runtime's are taken from the pool, as #569 says they would be.
7. **The heap is mapped whole at start,** as runtime 0's is: 64 MiB of pool pages zeroed and mapped before the runtime runs.
8. **Limits raised or worked round to carry on** (each is a result above): the timekeeper's 27 clients (59 in measurement builds), the process manager's view tables (1 MiB, 4 MiB here), its one load at a time and its prepared-surface pool (both per runtime here); a launch that finds every shared slot taken closes one of its own runtime's cached apps first, except Home's warming, which never does; the extra runtimes start one at a time.
9. **The emulator's Radio polls on core 1** (it serves the Mac's network relay). It is the same at every N, so differences between counts are unaffected; absolute CPU and instruction numbers include it.
10. **Four cores, not eight.** Runtime 0 and every extra runtime run on core 0, as the supervisor places the runtime today; the apps on cores 1 to 3.
11. **rtbench's /data file** had one name (rtbench.bin) in the single-runtime speed tests; see the contention section for why /data under contention is left out.

## Appendix: every reading by N

Median of the repeats, with the range in brackets. Made by `python3 tools/measure_rt/analyze.py data/open-runtime-instances/pure data/open-runtime-instances/play data/open-runtime-instances/pure32 --report`; without `--report` it lists every reading with its slope per runtime and whether it is a straight line, the icount counts among them (`data/open-runtime-instances/pure-icount`) and the contention runs (`pure32-contend`).

### play, hvf, idle

| N | pool held by extra runtimes, MiB | pool free for apps, MiB | of it touched, MiB | kernel memory for extra runtimes, MiB | boot to all runtimes ready, s | idle: QEMU CPU, % of a core | idle: runtime loop passes/s, all | runtime 0: syscall, us | pipe round trip, us | page fault, us | /data write, MiB/s | TCP down, MiB/s | launch to main(), ms | input to frame, ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.0 | 1587 (1587-1587) | 0.00 | 0.00 | 0.47 (0.45-0.48) | 11.7 (11.5-21.1) | 398 (389-466) | 9.73 (9.53-9.93) | 23.2 (21.8-24.9) | 3.72 (3.69-3.78) | 8.75 (8.61-8.76) | 5.21 (5.08-5.83) | 1.92 (1.34-3.31) | 11.4 (10.9-14.7) |
| 2 | 72.8 | 1515 (1515-1515) | 4.61 | 2.03 | 1.08 (1.04-1.12) | 12.1 (11.4-13.9) | 520 (515-599) | 9.00 (8.95-10.13) | 26.2 (24.5-26.3) | 3.63 (3.62-3.78) | 8.67 (8.59-8.72) | 5.10 (5.02-5.14) | 4.56 (2.03-4.89) | 12.4 (11.9-12.8) |
| 3 | 145.6 | 1442 (1442-1442) | 9.23 | 4.06 | 1.62 (1.61-3.80) | 12.1 (4.6-17.3) | 677 (642-721) | 10.16 (9.47-12.08) | 26.2 (23.0-26.4) | 3.83 (3.72-3.91) | 8.68 (8.00-8.76) | 5.08 (5.04-5.13) | 1.77 (1.51-5.35) | 8.3 (5.0-9.9) |
| 4 | 218.4 | 1369 (1369-1369) | 13.84 | 6.09 | 2.42 (2.35-2.53) | 5.5 (5.4-12.9) | 781 (767-787) | 11.71 (9.94-11.73) | 29.6 (22.7-30.1) | 3.75 (3.74-3.88) | 7.49 (7.44-8.59) | 5.49 (5.19-5.51) | 1.21 (1.13-1.38) | 7.0 (6.3-12.7) |
| 6 | 364.0 | 1223 (1223-1223) | 23.07 | 10.15 | 3.89 (3.76-4.07) | 6.2 (6.0-13.5) | 1041 (1030-1072) | 10.93 (8.71-12.32) | 29.5 (26.3-29.5) | 4.09 (3.77-4.40) | 7.56 (7.38-8.59) | 5.47 (5.08-6.29) | 5.46 (1.24-5.99) | 5.9 (3.3-13.4) |
| 8 | 509.6 | 1078 (1078-1078) | 32.29 | 14.21 | 5.45 (4.92-5.64) | 6.3 (6.0-14.7) | 1286 (1272-1319) | 10.28 (9.19-10.73) | 28.6 (26.3-31.8) | 3.94 (3.75-4.11) | 7.35 (7.28-8.68) | 5.46 (5.10-6.36) | 4.70 (2.53-5.74) | 11.0 (6.6-12.1) |
| 12 | 800.8 | 787 (787-787) | 50.75 | 22.32 | 7.56 (7.16-8.09) | 13.0 (4.0-16.5) | 1774 (1748-1798) | 9.68 (9.52-10.70) | 26.7 (26.0-26.8) | 3.84 (3.79-3.91) | 8.11 (7.83-8.71) | 5.33 (5.08-6.25) | 1.97 (1.07-5.85) | 12.6 (11.9-14.3) |

### play, hvf, mix

| N | pool held by extra runtimes, MiB | pool free for apps, MiB | of it touched, MiB | kernel memory for extra runtimes, MiB | boot to all runtimes ready, s | idle: QEMU CPU, % of a core | idle: runtime loop passes/s, all | runtime 0: syscall, us | pipe round trip, us | page fault, us | /data write, MiB/s | TCP down, MiB/s | launch to main(), ms | input to frame, ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.0 | 1775 (1775-1775) | 0.00 | 0.00 | 0.47 (0.45-0.49) | 7.8 (7.8-8.3) | 224 (222-230) | 10.27 (10.20-10.41) | 24.0 (21.3-25.1) | 3.57 (3.48-3.58) | 8.62 (7.85-8.71) | 5.25 (5.17-6.05) | 1.84 (1.40-5.73) | 11.4 (9.7-14.7) |
| 2 | 72.8 | 1466 (1466-1466) | 4.74 (4.74-4.75) | 2.03 | 1.06 (1.05-1.11) | 12.0 (11.5-12.6) | 565 (556-572) | 9.33 (9.21-9.38) | 26.0 (24.7-26.2) | 3.76 (3.47-3.81) | 8.67 (8.39-8.67) | 5.23 (5.04-5.89) | 1.23 (1.15-4.44) | 13.8 (12.0-15.2) |
| 3 | 145.6 | 1393 (1393-1393) | 9.36 | 4.06 | 1.61 (1.60-1.70) | 13.1 (12.4-14.2) | 688 (683-690) | 9.52 (8.78-10.67) | 26.2 (25.9-26.3) | 3.83 (3.70-3.87) | 8.78 (8.26-8.80) | 5.26 (5.21-5.68) | 2.08 (1.79-5.07) | 11.3 (10.9-11.8) |
| 4 | 218.4 | 1320 (1320-1320) | 13.98 (13.97-13.98) | 6.09 | 2.33 (2.33-2.47) | 13.6 (12.8-15.6) | 818 (817-829) | 9.67 (8.80-9.96) | 26.4 (26.3-26.5) | 3.77 (3.70-3.78) | 8.72 (8.71-8.80) | 5.18 (5.08-5.79) | 5.04 (2.66-6.00) | 12.7 (12.0-14.9) |
| 6 | 364.0 | 1174 (1174-1175) | 23.21 (23.21-23.21) | 10.15 | 3.57 (3.57-3.82) | 15.9 (14.2-27.6) | 1093 (1066-1119) | 9.38 (8.96-9.62) | 26.1 (26.1-26.9) | 3.79 (3.78-3.86) | 8.72 (8.71-8.79) | 5.21 (5.20-5.82) | 1.23 (1.20-2.23) | 14.0 (11.7-14.4) |
| 8 | 509.6 | 1029 (1029-1029) | 32.44 (32.44-32.45) | 14.21 | 4.99 (4.97-5.08) | 16.7 (15.9-26.9) | 1336 (1308-1344) | 9.75 (8.81-9.77) | 26.4 (25.7-26.7) | 3.69 (3.62-3.83) | 8.69 (8.66-8.73) | 5.16 (5.06-5.65) | 2.34 (1.70-7.92) | 13.3 (12.3-15.1) |
| 12 | 800.8 | 805 (802-809) | 50.88 (50.82-50.89) | 22.32 | 7.65 (7.57-7.79) | 17.7 (17.7-18.1) | 1796 (1796-1852) | 8.86 (8.72-9.55) | 26.4 (26.4-26.6) | 3.73 (3.62-3.77) | 8.69 (8.66-8.83) | 5.18 (5.17-5.92) | 1.62 (1.51-6.10) | 15.6 (15.6-15.7) |

### play, hvf, one

| N | pool held by extra runtimes, MiB | pool free for apps, MiB | of it touched, MiB | kernel memory for extra runtimes, MiB | boot to all runtimes ready, s | idle: QEMU CPU, % of a core | idle: runtime loop passes/s, all | runtime 0: syscall, us | pipe round trip, us | page fault, us | /data write, MiB/s | TCP down, MiB/s | launch to main(), ms | input to frame, ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.0 | 1824 (1824-1824) | 0.00 | 0.00 | 0.49 (0.46-0.65) | 6.4 (2.5-6.6) | 178 (176-184) | 9.35 (9.33-9.37) | 26.4 (25.7-26.9) | 3.51 (3.46-3.59) | 8.13 (7.86-8.69) | 5.22 (5.10-5.36) | 4.10 (1.05-4.33) | 12.0 (5.3-42.3) |
| 2 | 72.8 | 1751 (1751-1751) | 4.62 | 2.03 | 1.06 (1.05-1.09) | 2.7 (2.2-7.3) | 308 (304-310) | 8.69 (8.68-9.06) | 25.2 (24.7-25.4) | 3.19 (3.16-3.44) | 8.46 (8.43-8.76) | 5.21 (5.14-5.25) | 3.20 (0.90-4.00) | 11.7 (6.4-19.4) |
| 3 | 145.6 | 1673 (1637-1673) | 9.23 | 4.06 | 1.65 (1.59-2.19) | 7.8 (2.8-8.2) | 429 (428-452) | 8.60 (8.50-9.51) | 26.1 (25.5-26.4) | 3.42 (3.41-3.52) | 8.67 (8.18-8.75) | 5.18 (4.90-5.34) | 3.07 (1.66-4.86) | 12.2 (7.1-14.8) |
| 4 | 218.4 | 1577 (1577-1577) | 13.85 | 6.09 | 2.33 (2.31-2.38) | 8.7 (2.9-9.0) | 568 (567-576) | 8.58 (8.35-10.50) | 26.6 (26.3-30.0) | 3.55 (3.45-3.71) | 8.66 (7.97-8.77) | 5.22 (5.13-6.27) | 4.76 (1.06-5.10) | 13.5 (8.3-14.2) |
| 6 | 364.0 | 1373 (1373-1373) | 23.09 | 10.15 | 3.77 (3.63-3.78) | 10.1 (9.9-10.6) | 832 (831-852) | 9.36 (8.87-9.51) | 26.2 (24.3-26.2) | 3.57 (3.15-3.61) | 8.67 (8.21-8.86) | 5.21 (5.10-5.94) | 1.20 (1.14-5.95) | 12.7 (10.1-15.4) |
| 8 | 509.6 | 1199 (1187-1210) | 32.32 | 14.21 | 4.94 (4.89-4.97) | 11.5 (11.3-12.2) | 1082 (1075-1100) | 10.50 (10.38-10.51) | 23.5 (22.8-26.4) | 3.58 (3.58-3.64) | 8.69 (8.65-8.80) | 5.19 (5.18-5.93) | 2.54 (1.34-5.12) | 14.4 (11.2-15.4) |
| 12 | 800.8 | 848 (833-860) | 50.79 (50.78-50.79) | 22.32 | 7.53 (7.50-7.71) | 13.7 (13.2-14.2) | 1578 (1576-1615) | 9.29 (9.29-9.79) | 26.8 (25.6-26.8) | 3.65 (3.34-3.65) | 8.67 (7.53-8.70) | 5.10 (4.98-5.69) | 1.87 (1.69-4.48) | 13.5 (12.0-16.5) |

### pure, hvf, idle

| N | pool held by extra runtimes, MiB | pool free for apps, MiB | of it touched, MiB | kernel memory for extra runtimes, MiB | boot to all runtimes ready, s | idle: QEMU CPU, % of a core | idle: runtime loop passes/s, all | runtime 0: syscall, us | pipe round trip, us | page fault, us | /data write, MiB/s | TCP down, MiB/s | launch to main(), ms | input to frame, ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.0 | 1697 (1697-1697) | 0.00 | 0.00 | 0.48 (0.48-0.49) | 3.8 (3.2-4.0) | 414 (402-508) | 8.96 (8.84-13.32) | 24.1 (24.1-33.4) | 3.39 (3.29-4.09) | 8.19 (7.18-8.45) | 6.25 (5.48-6.29) | 3.23 (2.27-3.54) | 5.9 (5.9-6.1) |
| 2 | 72.8 | 1625 (1624-1625) | 4.57 | 2.03 | 1.08 (1.04-1.09) | 9.9 (3.8-11.4) | 529 (519-548) | 9.21 (8.99-10.67) | 24.8 (24.5-29.5) | 3.41 (3.35-3.41) | 8.36 (8.20-8.38) | 6.31 (5.41-6.31) | 1.22 (1.18-3.81) | 6.5 (5.2-8.0) |
| 3 | 145.6 | 1552 (1552-1552) | 9.13 | 4.06 | 1.68 (1.59-1.70) | 12.4 (4.7-12.9) | 655 (651-656) | 8.79 (8.48-9.48) | 25.8 (24.7-26.9) | 3.62 (3.45-3.68) | 8.47 (8.11-8.71) | 5.69 (5.30-6.30) | 3.68 (2.08-5.16) | 12.1 (10.3-12.7) |
| 4 | 218.4 | 1479 (1479-1479) | 13.70 | 6.09 | 2.31 (2.28-2.36) | 11.5 (4.0-13.5) | 782 (766-789) | 8.59 (8.53-9.18) | 26.3 (26.0-27.0) | 3.56 (3.54-3.59) | 8.71 (8.62-8.72) | 5.44 (5.30-6.01) | 1.12 (0.97-4.62) | 11.3 (9.6-11.4) |
| 6 | 364.0 | 1333 (1333-1333) | 22.83 | 10.15 | 3.68 (3.65-3.70) | 13.8 (12.2-14.2) | 1031 (1026-1054) | 8.63 (8.41-8.66) | 26.4 (23.5-26.7) | 3.68 (3.37-3.69) | 8.80 (7.98-8.86) | 5.38 (5.36-6.03) | 1.45 (1.08-3.80) | 11.1 (5.8-12.3) |
| 8 | 509.6 | 1188 (1188-1188) | 31.96 | 14.21 | 4.99 (4.95-5.11) | 4.6 (3.8-14.1) | 1306 (1288-1393) | 8.70 (8.60-8.75) | 25.8 (24.3-26.4) | 3.50 (3.35-3.74) | 8.43 (8.27-8.44) | 5.36 (5.34-6.22) | 1.90 (1.79-2.11) | 6.3 (5.5-9.0) |
| 12 | 800.8 | 897 (896-897) | 50.23 | 22.32 | 7.48 (7.42-7.50) | 11.1 (9.3-24.7) | 1786 (1778-1852) | 8.62 (8.50-9.12) | 25.8 (25.4-26.3) | 3.49 (3.46-3.81) | 8.42 (8.28-8.71) | 5.35 (5.30-5.38) | 4.30 (1.09-5.63) | 6.3 (5.6-8.9) |

### pure, hvf, mix

| N | pool held by extra runtimes, MiB | pool free for apps, MiB | of it touched, MiB | kernel memory for extra runtimes, MiB | boot to all runtimes ready, s | idle: QEMU CPU, % of a core | idle: runtime loop passes/s, all | runtime 0: syscall, us | pipe round trip, us | page fault, us | /data write, MiB/s | TCP down, MiB/s | launch to main(), ms | input to frame, ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.0 | 1807 (1807-1807) | 0.00 | 0.00 | 0.47 (0.47-0.48) | 8.3 (7.7-9.0) | 222 (221-226) | 9.88 (9.30-9.99) | 24.4 (24.3-27.5) | 3.54 (3.52-3.61) | 8.64 (8.58-8.74) | 5.12 (5.02-5.18) | 1.85 (1.75-2.20) | 12.6 (11.0-14.8) |
| 2 | 72.8 | 1598 (1598-1598) | 4.70 (4.69-4.70) | 2.03 | 1.07 (1.06-1.12) | 11.3 (8.3-11.8) | 559 (558-565) | 8.96 (8.64-10.77) | 26.1 (24.9-26.1) | 3.62 (3.60-3.72) | 8.62 (7.28-8.77) | 5.08 (4.91-5.43) | 5.03 (4.72-6.41) | 5.3 (4.3-11.6) |
| 3 | 145.6 | 1526 (1526-1526) | 9.27 (9.26-9.27) | 4.06 | 1.64 (1.63-1.70) | 8.7 (4.5-33.3) | 688 (668-703) | 9.56 (8.85-10.25) | 26.8 (24.7-26.9) | 3.55 (3.43-3.58) | 8.16 (8.05-8.32) | 5.26 (5.13-5.42) | 2.74 (1.93-3.32) | 7.7 (4.9-10.5) |
| 4 | 218.4 | 1465 (1465-1465) | 13.84 (13.84-13.84) | 6.09 | 2.37 (2.32-2.43) | 13.0 (6.0-13.0) | 815 (812-830) | 8.68 (8.65-9.99) | 25.5 (25.1-26.6) | 3.66 (3.49-3.67) | 8.62 (8.25-8.70) | 5.19 (5.07-5.42) | 1.77 (1.76-1.98) | 6.9 (6.1-11.8) |
| 6 | 364.0 | 1347 (1347-1348) | 22.98 (22.98-22.98) | 10.15 | 3.73 (3.68-3.77) | 7.0 (6.2-13.6) | 1082 (1063-1083) | 8.75 (8.55-9.80) | 25.8 (25.8-26.8) | 3.66 (3.40-3.70) | 8.39 (8.15-8.70) | 5.29 (5.13-5.32) | 2.26 (1.73-2.73) | 7.8 (6.8-11.1) |
| 8 | 509.6 | 1210 (1210-1222) | 31.98 (31.98-31.98) | 14.21 | 4.97 (4.95-5.17) | 13.9 (4.1-14.4) | 1260 (1256-1286) | 8.81 (8.78-9.52) | 26.5 (24.7-26.7) | 3.56 (3.50-3.62) | 8.58 (8.31-8.62) | 5.09 (4.85-5.31) | 3.26 (2.30-5.37) | 14.7 (7.1-15.7) |
| 12 | 800.8 | 896 (896-897) | 50.23 | 22.32 | 7.65 (7.48-7.79) | 15.6 (5.7-15.9) | 1770 (1752-1794) | 8.69 (8.60-8.81) | 26.2 (25.1-26.7) | 3.60 (3.39-3.62) | 8.45 (8.04-8.87) | 5.42 (4.83-5.49) | 6.10 (2.49-7.24) | 7.8 (4.7-10.1) |

### pure, hvf, one

| N | pool held by extra runtimes, MiB | pool free for apps, MiB | of it touched, MiB | kernel memory for extra runtimes, MiB | boot to all runtimes ready, s | idle: QEMU CPU, % of a core | idle: runtime loop passes/s, all | runtime 0: syscall, us | pipe round trip, us | page fault, us | /data write, MiB/s | TCP down, MiB/s | launch to main(), ms | input to frame, ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.0 | 1856 (1856-1856) | 0.00 | 0.00 | 0.47 (0.47-0.48) | 6.9 (2.2-7.2) | 180 (179-186) | 8.64 (8.55-8.74) | 26.3 (24.8-26.5) | 3.49 (3.31-3.51) | 8.59 (8.38-8.72) | 5.27 (5.25-5.30) | 2.82 (1.59-3.93) | 11.7 (4.6-13.1) |
| 2 | 72.8 | 1783 (1783-1783) | 4.57 | 2.03 | 1.06 (1.06-1.07) | 7.1 (6.6-7.5) | 305 (303-306) | 8.71 (8.27-9.00) | 26.9 (25.4-27.2) | 3.42 (3.29-3.52) | 8.68 (8.47-8.71) | 5.25 (5.23-5.30) | 1.25 (1.24-3.76) | 11.0 (8.8-16.0) |
| 3 | 145.6 | 1705 (1705-1705) | 9.14 | 4.06 | 1.62 (1.61-1.62) | 6.4 (3.2-8.0) | 430 (428-436) | 8.85 (8.76-9.11) | 27.5 (26.0-27.8) | 3.57 (3.52-3.58) | 8.31 (8.29-8.79) | 5.23 (5.19-6.24) | 5.04 (1.09-5.85) | 10.4 (4.7-11.4) |
| 4 | 218.4 | 1596 (1596-1596) | 13.71 | 6.09 | 2.44 (2.37-2.54) | 3.7 (3.0-8.6) | 574 (570-591) | 8.74 (8.50-9.23) | 26.2 (26.0-27.2) | 3.57 (3.45-3.57) | 8.73 (2.29-8.74) | 5.26 (5.19-6.04) | 2.55 (1.27-4.08) | 12.3 (5.5-13.4) |
| 6 | 364.0 | 1405 (1388-1405) | 22.85 (22.85-22.85) | 10.15 | 3.73 (3.65-3.87) | 6.2 (4.9-10.5) | 841 (837-859) | 8.55 (8.35-8.90) | 26.8 (25.7-26.9) | 3.55 (3.39-3.62) | 8.42 (8.27-8.68) | 5.29 (5.07-6.30) | 2.23 (1.71-6.25) | 10.9 (5.9-11.4) |
| 8 | 509.6 | 1219 (1219-1231) | 31.97 (31.97-31.98) | 14.21 | 4.99 (4.79-5.09) | 11.3 (4.7-12.7) | 1093 (1086-1113) | 8.86 (8.47-12.96) | 26.6 (26.5-28.5) | 3.59 (3.57-3.89) | 8.70 (7.68-8.71) | 5.46 (5.13-6.00) | 1.97 (1.61-3.41) | 11.4 (6.7-12.2) |
| 12 | 800.8 | 897 (896-897) | 50.23 | 22.32 | 7.52 (7.49-7.79) | 5.3 (4.8-8.6) | 1597 (1593-1654) | 8.95 (8.49-9.32) | 26.6 (24.9-26.8) | 3.58 (3.33-3.66) | 8.31 (8.03-8.82) | 5.37 (5.32-6.29) | 5.02 (1.80-7.63) | 7.2 (6.6-7.2) |

### pure32, hvf, mix

| N | pool held by extra runtimes, MiB | pool free for apps, MiB | of it touched, MiB | kernel memory for extra runtimes, MiB | boot to all runtimes ready, s | idle: QEMU CPU, % of a core | idle: runtime loop passes/s, all | runtime 0: syscall, us | pipe round trip, us | page fault, us | /data write, MiB/s | TCP down, MiB/s | launch to main(), ms | input to frame, ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | 509.6 | 1061 (1061-1061) | 32.45 (32.45-32.45) | 14.21 | 4.86 (4.85-4.91) | 16.9 (15.2-26.4) | 1335 (1303-1339) | 9.71 (9.03-10.26) | 25.8 (22.6-26.6) | 3.85 (3.78-3.87) | 8.63 (8.63-8.71) | 5.09 (5.07-5.75) | 3.65 (2.31-3.81) | 13.7 (11.3-14.2) |
| 12 | 800.8 | 769 (769-769) | 50.91 (50.91-50.91) | 22.32 | 7.56 (7.37-7.68) | 19.5 (17.8-30.2) | 1845 (1804-1854) | 9.48 (9.28-9.82) | 26.6 (26.4-26.6) | 3.87 (3.84-3.90) | 8.69 (8.63-8.72) | 5.16 (5.04-5.82) | 1.01 (0.98-5.30) | 15.4 (13.8-17.4) |

### pure32, hvf, one

| N | pool held by extra runtimes, MiB | pool free for apps, MiB | of it touched, MiB | kernel memory for extra runtimes, MiB | boot to all runtimes ready, s | idle: QEMU CPU, % of a core | idle: runtime loop passes/s, all | runtime 0: syscall, us | pipe round trip, us | page fault, us | /data write, MiB/s | TCP down, MiB/s | launch to main(), ms | input to frame, ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | 509.6 | 1242 (1231-1242) | 32.32 | 14.21 | 4.90 (4.88-5.00) | 10.9 (10.7-10.9) | 1082 (1082-1083) | 9.23 (8.73-9.24) | 26.2 (26.2-26.5) | 3.54 (3.51-3.58) | 8.73 (8.71-8.74) | 5.22 (5.18-5.23) | 1.08 (0.96-6.97) | 12.8 (12.0-14.1) |
| 12 | 800.8 | 880 (880-892) | 50.79 | 22.32 | 7.61 (7.39-7.64) | 13.2 (13.0-15.4) | 1585 (1581-1622) | 9.60 (9.50-10.09) | 26.6 (25.9-26.9) | 3.73 (3.67-3.79) | 8.64 (8.63-8.74) | 5.16 (5.10-5.92) | 1.29 (1.21-1.32) | 13.7 (12.6-15.5) |
