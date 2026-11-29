# Compositor

The compositor decides what reaches the screen and who gets a touch, and it is the trusted system UI: the band, the lock screen, the passcode pad and keyboard, and the permission prompts. Its rules are plain Rust with no hardware in them, so the same source runs in the Display process and in host tests:

| File | What it holds |
| --- | --- |
| [scene.rs](scene.rs) | Who owns which rows (the band, the cover while system UI is up, the client in front), what a client's submission may change, damage rectangles, where a touch goes, and the frame budget record. |
| [blit.rs](blit.rs) | The software blits: copy, fill and the 3x widening of a built-in app's row. NEON on 32-bit Arm, plain loops elsewhere. |
| [display.rs](display.rs) | Composition: a present becomes damage, damage becomes blits into scanout, the rows written are cleaned to memory, and the cost is measured. Hardware sits behind the `Hardware` trait. |
| [server.rs](server.rs) | The Display process's requests: built-in apps' presents and the blank before sleep from Runtime's workers, and the Open Runtime's calls (`SCREEN_SYNC`, `SCREEN_SHOW`, `SCREEN_TOUCH`, `SCREEN_PASSCODE`, `SCREEN_PROMPT`, `SCREEN_LOCK` in [protocol.rs](../../runtime/protocol.rs)). Touch routing, the passcode check against Storage's key block, the lock's events. The board is behind the `Board` trait. |
| [trusted.rs](trusted.rs) | The trusted UI's rules: the keypad and keyboard, the anti-tapjacking taps, the passcode (PBKDF2, the back-off, set, change, off), the prompt, the lock screen's modes. |
| [ui.rs](ui.rs) | What Display draws itself: the band, the lock screen, the pad, the prompts, clipped to the system's rows. |
| [gate.rs](gate.rs) | What Runtime refuses while the phone is locked. |
| [tests/host.rs](tests/host.rs), [tests/server.rs](tests/server.rs) | Host tests, part of `make test-unit` (under a second). tests/integration runs server.rs against the shipped Storage too. |
| [tests/neon/](tests/neon/) | The NEON loops and the built-in-app path on an emulated Arm core, bare metal. Run `tests/neon/run.sh` after changing blit.rs; it is not part of any make target. |

The [Display process](../../services/display/process.rs) is this code over the real framebuffer.

## What is enforced today

- **Display alone writes scanout.** The supervisor maps scanout into Display and no one else, cached (Display cleans the rows it writes: `dc cvac` on AArch64, where the kernel lets user mode clean by address, and the VSpace clean on AArch32; QEMU models no cache and skips it). Two kinds of client present to it: built-in apps, whose private 240 x 400 surfaces Display reads and widens (Runtime forwards a present only from the app in front), and the Open Runtime, which draws into a 720 x 1600 surface of its own and names the rows that changed (`SCREEN_SHOW`). That surface is 8 MiB of device memory no one else maps (QEMU 0x58000000; the handset 0xc6000000, inside the window the loader checks is free of reservations), mapped read-write into the Open Runtime at 0x08000000, where scanout used to be, and read-only into Display at 0x0a200000 (2 MiB frames on AArch64, 1 MiB sections on AArch32). The surface's address in Display is not a multiple of 32 MiB from scanout's: at 0x0a000000 the two shared QEMU's TLB sets and every composition took four times as long. Nothing of the surface is shown on the band's rows or while system UI covers the screen (`Scene::submit`, `client_region`), whatever rows the Open Runtime names; a client that is not in front is not shown at all.
- **The trusted UI is Display's.** The top 32 rows are the band while the Open Runtime is in front: the app's name the Open Runtime gives with each `SCREEN_SYNC` (with `INSTALLED` for an Agent-installed app), `MIC` and `CAM`, and `VIOLET SYSTEM` on the accent colour while system UI is up. The lock screen, the passcode pad and keyboard (the alphanumeric passcode included) and the permission prompts are drawn by Display and cover the screen (`set_cover`): the Open Runtime's presents are refused (`BUSY`) and its rows come back from its surface only when the cover goes. The passcode is derived with PBKDF2 in Display (a slice per `SCREEN_SYNC`, kdf.rs) and checked against Storage's key block through a page only Display and Storage share (Storage 0x0d320000, Display 0x09810000). Storage refuses the passcode's requests (UNLOCK with a secret, SETPIN) from anyone else and serves Display nothing else ([mount.rs](../../services/storage/mount.rs) `may`). The Open Runtime keeps the consent rules and answers ([sysui.rs](../../runtime/open/sysui.rs) `Consent`): it asks Display for a prompt for the app in front, and Display hands back only the user's answer. The screen going off locks in Display (Runtime's worker sends EXECUTE POWER 1 before sleep; the Open Runtime's `SYNC_ASLEEP` too), and so does five minutes without a touch.
- **Touches are routed first by Display.** Display reads the controller itself: on the handset Touch's interrupt ring (mapped read-only into Display alone; Touch still signals the Open Runtime, which then asks for its touches), and Touch's samples when the Open Runtime asks (`TOUCH_SAMPLE`: in QEMU always, on the handset if the ring is not running, a release seems lost, or every 500 ms for the watchdog). Each report goes through `Scene::route`: a gesture that starts on the band, or while system UI is up, is the system's to its end; the Open Runtime gets only the rest, and Runtime's touch stream gives it none ([runtime/process.rs](../../runtime/process.rs) `contact`). A press held on the band for a second is reported (`EV_HOME`) and the Open Runtime goes to the app list. Synthetic touches (`bench`, the agent's `gesture`) are made inside the Open Runtime and never reach Display.
- **Damage.** Changes are kept as up to eight rectangles that neither overlap nor touch; more than eight separate changes fall back to their bounding rectangle. Only damaged rows are drawn and reported to the QEMU viewer.
- **A measured frame budget.** Every composition is timed with the board's counter against a budget of 8 ms (`FRAME_BUDGET_MS`). The record is published in the words after the visible frame, at word 16 of the tail (`STATS_AT`; the viewer's dirty record is at word 0): magic `CMPS`, counter ticks per millisecond, compositions, compositions over budget, the last, the worst and the total time in ticks, and pixels written in units of 1024. In QEMU it is at guest physical address `0x79450000 + 720*1600*4 + 64`; `make test-system` reads it. Each `SCREEN_SHOW` answer carries the composition's time, which the Open Runtime keeps as `compose` in its `frames` report (see below).
- **Built-in screens are behind the lock.** The Open Runtime reports with each focus poll whether the lock screen is up (Display's state), and Runtime counts the phone as locked from the moment it sleeps (EXECUTE POWER 1, when the Open Runtime is installed), not from the next poll. The Open Runtime's first poll after a sleep is answered 0 even if the phone is awake again, so it locks (if there is a passcode) however quickly the wake came; its next poll then says what it decided. At the wake itself (the launcher's POWER 0 or a touch on the screen that was in front) a locked Runtime puts the open apps in front and stops the microphone, so the built-in screen from before the sleep gets no touch, present or sound in between. The Open Runtime is told it is in front only once no built-in app's present is still with Display, so an earlier present cannot be drawn over the lock screen. While locked, Runtime refuses from every client anything that moves the focus (`OPEN`, `QUIT`), and from everyone but the Open Runtime presents, volume, playback, the microphone, installs, removals and Phone Internet ([gate.rs](gate.rs)). The launcher's radio switch is let through: its boot restore of the saved choice and the Mac's USB Wi-Fi job are sent once and not retried, and show nothing. Host tests in runtime/process.rs (run through runtime/open/tests/broker_host.rs) drive the real `dispatch` and `contact` through every order of five sleeps, wakes, polls, opens, quits and touches and check that, locked and awake, only the open apps are in front.

## What it costs

Every open-app frame is copied twice: from the app's buffer into the Open Runtime's surface, and by Display into scanout (mapping the apps' buffers into Display would save the second copy and needs the supervisor to own surface memory). Measured in QEMU on the AArch64 image (November 28, 2026, Apple Silicon Mac): a viewer script under `tools/run.py` waits for one of the Open Runtime's 30 s stats windows to end, opens Settings, walks into Date & Time and Agent Apps and back five times, and reads the next `frames:` line.

| | Before (the Open Runtime wrote scanout) | After (Display composes) |
| --- | --- | --- |
| A present (`present_avg_us`, about 1 Mpixel each) | 1.35-1.38 ms | 1.95-2.04 ms, of which Display's composition (`compose_avg_us`) 0.86-0.95 ms |
| Worst present | 2.8-3.0 ms | 4.4-6.6 ms |
| Compositions over the 8 ms budget | (not measured) | 0 of 56 |
| Touch to the app's next frame (`input_avg_us`) | 57.6-58.6 ms | 44-47 ms |
| Focus to a full redraw (`redraw`) | 35-39 ms | 25-27 ms |

Two runs each, 46 presents a run.

The touch numbers improved because Display samples the controller when asked, where Runtime's touch stream answered with the sample its worker had read a poll earlier. QEMU's timings are TCG's, not the handset's. On the handset, measure with `build/moto-package "open-run=@sys bench tap 140 860 20"`, then `build/moto-package "open-run=@sys frames"` and `build/moto-package open-log`: the `frames:` line has `present_avg_us` and `compose_avg_us`. No handset number has been taken yet.

## What is not enforced yet

- The band's title, the lock screen's counts, which prompt to raise and the passcode's salts are the Open Runtime's word: a compromised Open Runtime can mislabel the band or never raise a prompt, and the consent answers are enforced in it. It cannot draw over the band, the lock screen or a prompt, read their pixels or touches, or try a passcode.
- Runtime still learns whether the phone is locked from the Open Runtime's focus poll (gate.rs): a compromised Open Runtime could say it is unlocked and let a built-in screen come to the front. Display's lock screen would still cover the open apps.
- Display is one process with the compositor and the trusted UI: a bug in its request handling is a bug in the trusted UI. Its package grew from 4 KiB to 33 KiB (AArch64) with the PBKDF2, the font and the drawing.
- Built-in apps get no band (the band is drawn only while the Open Runtime is in front); they are behind the lock as above.

## Graphics hardware: what there is, and what a driver would need

Everything on this page is software. Nothing here uses, or claims to use, the GPU or the video decoder.

**GPU.** The Moto G Pure's MT6765 has an Imagination PowerVR GE8320 (Rogue, Series8XE). There is no open driver for it: Android uses Imagination's kernel module with closed user-space libraries (the GLES and Vulkan drivers and the shader compiler), built for Android's C library. Mesa's open `powervr` Vulkan driver and the Linux `drm/imagination` kernel driver cover a few other Rogue cores, not this one. A driver on VioletOS would need all of:

- power and clocks: the MFG power domains, the GPU clock mux and gates, and the PMIC rail, sequenced as the vendor kernel does (none of these are mapped to any process today);
- the GPU's register block and interrupt given to one driver process, plus physically contiguous memory it can hand to the GPU's own MMU;
- the firmware the GPU's embedded processor runs, which is a signed binary we have no licence to ship;
- the kernel half ported to seL4: device MMU page tables, the firmware command queues, power-down and recovery after a hang;
- an open user-space driver for GE8320 (shader compiler included), which does not exist. Without it the kernel half has nothing to talk to;
- a way to test it: QEMU has no model of this GPU, so every step is on the handset, where a mistake blanks the only console.

The realistic route to hardware help on this phone is not the GPU but MediaTek's display engine (DISP_OVL hardware layers; phase 4 of [the frame pipeline RFC](../../docs/8ms-frame-pipeline-rfc.md)): the app's buffer and the system band as two hardware layers, so a present is a register write instead of a copy and the band is out of every client's reach. Only DISP_RDMA0's line counter is used today, read-only.

**Video decode.** The MT6765's decoder is driven by MediaTek's proprietary firmware and user-space daemon; there is no open driver. A software decoder is the only option, and none is included:

- it cannot be a system component: the handset's 1 MiB catalog bank has about 20 KiB left for all packages together;
- it would be an open app's library, as Music's MP3 decoder is. Permissively licensed candidates are dav1d or its Rust port rav1d (AV1, BSD-2-Clause, with ARMv7 NEON code), libvpx (VP8/VP9, BSD-3-Clause), OpenH264 (H.264, BSD-2-Clause) and pl_mpeg (MPEG-1, MIT, one C file). Each needs its source vendored and, for the C ones, a C cross-build added to the open apps' build; none of that could be built or run while this change was written, and no speed on four Cortex-A53 cores has been measured;
- the display side would also need a YUV-to-BGRA conversion and scaling blit, which is not written (an app can already present a 720 x 1600 BGRA buffer it filled itself).
