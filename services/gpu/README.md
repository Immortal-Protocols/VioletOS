# GPU service

The one process that has the GPU's registers. Apps reach it only through the Open Runtime ([proto.rs](proto.rs)); [process.rs](process.rs) serves, [lifetime.rs](lifetime.rs) and [ownership.rs](ownership.rs) keep one client's memory and calls from another's.

## The clock governor

Only in a Moto G Play 2024 image with Vulkan. A release has both by default; a developer build asks for them with `VIOLET_TURNIP_PLAY=1` and `VIOLET_GPU_GOVERNOR=auto`. Without the second nothing here is compiled and the GPU stays at the 320 MHz the loader sets.

**A game gets the clock its frames need, without asking. No app can ask.** There is no call, flag, package field or list of titles for it.

There are three steps: 320, 600 and 1,114.8 MHz. Who decides what:

- **The policy** ([governor.rs](governor.rs), no hardware) says which step is wanted. It sees two things, both from the service itself: how long the GPU worked for a client, and when that client's frame went to the display (by the copying present, or by `OP_VK_SHOWN` when the game drew into the screen surface itself). Only the app in front can present, so only its frames count.
- **The supervisor** ([gpu_ceiling.h](../../targets/moto-g-play-2024/gpu_ceiling.h)) says which step is allowed: heat, battery, whether the supplies are voted for, and the chip's speed grade. It knows nothing about games. Its word always wins.
- **The mechanism** ([gpu_clock.rs](../../targets/moto-g-play-2024/gpu_clock.rs)) moves the clock, only between jobs, and reads where it is from the registers every time.
- **Radio** ([gpu_votes.h](../../targets/moto-g-play-2024/wlan/gpu_votes.h)) sends the four supply votes when the supervisor asks, because it owns the channel to the power processor. The request is one bit; the values are constants there.

### How the policy works

- **Up:** frames are late, and the GPU is the reason (its work fills at least half of the frame, or half of a refresh if the frame is longer). It goes straight to the lowest step expected to fit.
- **Down, on time:** a window of 60 frames (or of two seconds, in a slow scene) would still fit at the next lower step, by a cautious estimate.
- **Down, late or at a rate of its own:** no estimate can say whether the clock matters to a 30 FPS game, so the lower step is tried and kept if the frames got no longer.
- **Every step is checked.** GPU time does not shrink in proportion to the clock, because memory does not get faster. So 24 frames after a step (or two seconds) are compared with those before. A step that did not help, or cost frames, is taken back, and that direction then waits 4 s, doubling to 64 s, unless the load changes: half as much work, a frame rate cap that ends, or a step up that was refused while the processor set the pace and the GPU does now (two thirds of each frame; tried after 2 s, then doubling to 32 s). One hitch among those frames counts as at most half a frame more. A game that is late but often on time is not tried lower when even the best case there misses the refresh.
- **Not raised:** a game with less than half a refresh of GPU work, however long its own code takes; one held back by a 30 FPS cap or by the display. A single long frame without GPU work.
- **A pause of 250 ms** is 320 MHz. A game back within 2 s gets its step back at once, if it had been working: a pause screen that redraws now and then does not hold a step. A game that keeps stopping and starting is given a second instead, so that it does not switch all the time.
- **Bounded:** raises are paid from a purse of ten that refills by one every two seconds.

### What the supervisor allows

- **One step lower:** GPU 62 °C or processor 80 °C for a second, or battery 41 °C.
- **320 MHz at once:** GPU 65 °C, processor 85 °C, battery 43 °C, or any reading that is missing, late or impossible (all four big cores must answer). The battery's reading must be renewed: Power counts its samples, and ten seconds without a new one is no reading. A battery at 0 °C or below counts as missing too, so a freezing phone stays at 320 MHz.
- **Back up:** one step at a time after 10 and 15 cool seconds. Each wait doubles, to 160 and 240 s, when the same limit is met again within ten minutes.
- **The page expires:** the GPU service treats one older than 1.5 s as 320 MHz.
- An unknown speed grade gets no step above 320 MHz, and the known lower grades stop at 600.

### Failures

- The service restarts: it reads the registers and goes to 320 MHz before anything else.
- The GPU faults, hangs, is reset or goes offline: 320 MHz. A game that carries on earns its step again.
- A vote is refused or not answered: the ceiling is 320 MHz and Radio tries again, three times at most. Giving votes back is tried three times too, and then they stay.
- A raise to the top that does not finish ends at 600 MHz if that is still allowed, and is tried again a second later. This happened twice on a phone, in several hundred changes. The second time the top had been reached: the check asked for two right readings of its rate in a row, and now takes any two of eight. `gov_miss` now keeps it, times ten million: a rate check (1: of 320 MHz, 2: of 600, 3: of the top; plus the kHz it read), 4 the PLL, 5 the mux, 6 the ceiling or the registers.
- Three raises in a row that end wrong, however far apart, once a register was written or from 600 MHz: 320 MHz, and no more until the service restarts. Going down is never given up.

### Limits

- **The supervisor's timekeeper wakes an idle GPU service.** If the timekeeper itself stopped, an idle GPU would keep its last clock until the next call to the service, which then finds the page expired.
- **The supply votes stay once asked for.** Giving them back after 30 quiet seconds is built with `VIOLET_GPU_VOTE_RELEASE=1`; it worked the first time it ran on a phone, and reset the phone the second, when it gave back within a minute of starting. The votes cost nothing measurable at rest ([power](../power/README.md)), so leave it off.
- **The core's clock is closed whenever the service waits** with nothing in flight at 320 MHz (`rest`, `wake` in gpu_governor.rs), and opened before anything else it does, also when it starts again. The supplies, the PLL and what the GPU holds stay.
- **A game that is slow mostly because of its own code** (less than half a refresh of GPU work) stays at 320 MHz, though a faster GPU would shorten its frames a little. One with more GPU work than that is raised even if its own code takes most of the frame, and stays there while its frames are more than 3% shorter for it: 40 ms of code and 9 ms of GPU work run at the top for about a tenth more frames.
- **A draw answered at the kick is timed until the service sees its end,** so waiting for a processor counts as GPU work. Simulated, 6 ms of that changes nothing; with 10 ms, a light game that keeps a processor busy can keep the step of the heavy scene before it. On a phone, light draws beside a thread that made calls all the time were seen within tens of microseconds (one load, 320 MHz).
- 465, 785 and 1,025 MHz exist in the stock table and have not run on a phone, so they are not steps.

### Building and testing

`VIOLET_GPU_GOVERNOR` is `auto`, or a control to compare with: `0`, `1`, `2` (that step whenever a game plays), `0v` (320 MHz with the votes held) or `cycle` (the next step every 600 frames). All obey the ceiling. `VIOLET_GPU_TRIP_REHEARSAL=N` adds N thousandths of a degree (1000 to 60000) to the GPU's reading, to see the ceiling act on a cool phone.

`fogona-host status` shows it: `gov_step` (16 and above: between steps), `gov_ms320`, `gov_ms600` and `gov_mstop` (time in each), `gov_ups`, `gov_downs`, `gov_reverts`, `gc_top` and `gc_why` (the ceiling and its reasons, bits as in gpu_ceiling.h), `gc_votes`.

`make test-unit` runs the policy against a simulated display with timings measured on the phone, the mechanism on a model of the clock controller (killed at every register write), the ceiling and the votes. The whole service with a game: `INTEGRATION_CFG="fogona_vulkan fogona_gpu_governor fogona_gpu_rate_diag gpu_async_meter" tests/integration/run.sh gpu`.

## A game's picture behind the status icons

A Vulkan game draws into a screen surface itself, in one of two sizes, 720 pixels wide, B8G8R8A8, 3,072 bytes a row in its own view:

- **1,600 rows:** the whole screen. The game leaves the first 72 rows free of anything that must be read or touched (`VG_SAFE_TOP`).
- **1,528 rows:** below the status bar, as before.

Nothing the system draws is in that memory. The status icons, questions and the voice glow are a second layer that Display owns, and no game's GPU address space has a page of it. A surface starts 1,536 bytes into its first page, so row 72 starts a page: a 1,528-row game has no page with rows 0 to 71, and what is left of the first and last page of either size is zeroed before the game gets it ([gpu_direct.rs](../../targets/moto-g-play-2024/gpu_direct.rs)). Feature bit 0x20 says that 1,600 rows go straight to the screen; without it the same game is copied there.

## After a draw fails

The supervisor stops the GPU, proves that it stopped, gives it an empty address space, resets it at 320 MHz, proves that it runs again, and only then frees the failed game's memory ([gpu_recover.rs](../../targets/moto-g-play-2024/gpu_recover.rs)). The game is told that its device is lost, and any other game open at the time opens its device afresh. If any proof is missing the GPU stays off until the phone restarts, and the memory is not used again. So does the ninth failure in a row: 600 good draws between two start the count again, and every 30 seconds give one back.

One app cannot use those up. The runtime counts the failed draws of each app ([ownership.rs](ownership.rs)). After two it gets no GPU until it starts again. After three, over all its starts, only that app gets none (`EBUSY`) until one is regained, one a minute. An app that merely crashes, a failed copy of the system's and a fault of this service itself count against no app. The commands that make draws fail exist only with `VIOLET_TEST_USB_PROMPTS=1`.
