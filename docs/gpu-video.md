# GPU, video and the display engine

What graphics, video and compute hardware the Moto G Pure (XT2163DL) has, which of it VioletOS uses, what an open driver for the rest would need, and a plan. Everything VioletOS draws is drawn by the CPU; the graphics hardware it drives beyond scanout is one layer of the display engine, for the Open Runtime's surfaces, and the IOMMU that confines what the display engine reads.

## The hardware

Motorola sells the XT2163DL with a MediaTek Helio G25 (MT6762G). The kernel and device tree it ships are MT6765's (`compatible = "mediatek,MT6765"` in the one device tree in the stock `boot.img`; its ramdisk carries both an MT6762 and an MT6765 fstab). The addresses below are from that device tree and, where it says so, read back on the phone.

| Block | Where | What it is | Used by VioletOS |
|---|---|---|---|
| CPU | 8 x Cortex-A53 in two clusters | ARMv8-A with NEON (Advanced SIMD) | All eight on the AArch64 image ([SMP](../targets/moto-g-pure/README.md#smp)); the 32-bit image runs one (`VIOLET_CORES`) |
| GPU | `mfg_doma@13000000` (512 KiB, interrupt `RGX`, 570 MHz), `mfg_cfg@13ffe000`, `gpufreq` | Imagination PowerVR GE8320 (Rogue, Series8XE), with its power domains (MFG, MFG_ASYNC, MFG_CORE0) and clock mux | No |
| Display engine | MMSYS `0x14000000`-`0x14015000`: DISP_MUTEX `0x14001000`, DISP_OVL0 `0x1400b000`, DISP_OVL0_2L `0x1400c000`, DISP_RDMA0 `0x1400d000`, DISP_WDMA0, colour, CCORR, AAL, gamma, dither, DSI0 `0x14014000`, DISP_RSZ0 | Layers blended in hardware (OVL0: four layers; OVL0_2L: two), read from memory through SMI larb0 | RDMA0's line counter (read-only, the Open Runtime's beam); one OVL0 layer for the Open Runtime's surfaces and OVL0's end-of-frame interrupt (Display, the AArch64 handset's default; below) |
| IOMMU | M4U `0x10205000` (interrupt SPI 158), between the SMI larbs and memory | Translates the multimedia ports' addresses with an ARM short-descriptor table | A table of the display's memory only, for larb0's display ports (the supervisor, below) |
| MDP | `mdp_rdma0@14004000`, `mdp_rsz0/1`, `mdp_wdma0`, `mdp_wrot0`, `mdp_tdshp0`, `mdp_ccorr0` | MediaTek's 2D engine: read, scale, rotate, convert colour (YUV to RGB), write back | No |
| Video codec | `vcodecsys@17000000`, `venc@17020000`, `venc_jpg@17030000`, `vdec@17040000`, SMI larb1 | Hardware video decoder and encoder, JPEG encoder | No |
| Camera ISP | `imgsys@15020000`, `dip1`, `dpe`, `fdvt` (face detection), `camsys@1a000000` | Image processing after the sensor | Camera uses only CAMSV1 (raw frames to memory) |
| AI accelerator | None | The MT6765 has no APU, VPU (MediaTek's vision DSP) or MDLA: the device tree has none | - |

### The display engine as the bootloader leaves it

Read on the phone on November 28, 2026 with `build/moto-package display-status` (the status page Display publishes, [services/display](../services/display/README.md)):

- DISP_OVL0 is on (`EN` 1) with a 720 x 1600 region (`ROI_SIZE` `0x064002d0`).
- Layer 0 shows scanout: `ADDR` `0x79450000`, 720 x 1600, pitch 2880 bytes, `CON` `0x000021ff` (32-bit pixels, constant alpha 0xff, blending on).
- Layer 1 is also on, over layer 0, showing the bootloader's second buffer at `0x798ce000` (inside its framebuffer reservation, which nothing in VioletOS maps). Its pixels are transparent, so the panel shows layer 0.
- Layers 2 and 3 are off.
- SMI larb0's port settings (`0x380`-`0x38c`) are 0 for the display's ports (OVL0, OVL0_2L, RDMA0, WDMA0): **the IOMMU (M4U) is off for them**, so the addresses in OVL0's layers are physical addresses, and a layer can read any physical memory. The MDP ports (`0x390`-`0x39c`, ports 4-7) have it on.
- The M4U is as it comes out of reset: no table (`PT_BASE` 0), `CTRL` (`0x110`) `0x00000400`, `IVRP` (`0x114`) `0xffffff83`, `0x048`-`0x054` `3 3 0000ffff 00000d4a`, no fault recorded. Its registers read back without a hang.
- DISP_OVL0's interrupt enable (`0x004`) is `0x0000201e` and its status (`0x008`) `0x00004003`: the frame-done bit (1) is set and never cleared. The interrupt polarity controller (sysirq, MCUCFG `0xa80`-`0xacf`) inverts nothing in SPIs 192-223, so OVL0's level-low interrupt (SPI 217, GIC 249) reaches the GIC inverted.

The register layout matches MT8183's in Linux's drm/mediatek driver (`mtk_disp_ovl.c`: layer registers every 0x20 bytes from 0x30, addresses from 0xf40, 10-bit read thresholds `0x03ff03ff`), and the M4U's MT8183's in Linux's `mtk_iommu.c` (the same generation).

## The display engine: the Open Runtime's surfaces on a hardware layer

On the AArch64 handset the Open Runtime's surfaces are shown by the display engine itself instead of being copied into scanout ([system/compositor/planes.rs](../system/compositor/planes.rs), [the compositor](../system/compositor/README.md#the-hardware-layer)): OVL0's highest free layer (3 on this phone) reads the front surface from the band's last row down, over scanout. Display still owns the band (the layer starts below it), turns off at start a layer an earlier Display left on over the surfaces (the supervisor's restart of every process leaves the engine as it was), and turns the layer off before it draws the lock screen, the passcode pad or a prompt (copying the app's last frame into scanout first, so a prompt shows the app around its box), when a built-in app comes to the front, when the Open Runtime is not in front and when the screen goes off. The layer copies layer 0's pixel format and reader settings and is opaque. `VIOLET_DISPLAY_OVERLAY=0 make moto` builds the copy instead (DISP_OVL0 read-only, the M4U as the bootloader leaves it).

- **No tearing by design.** The Open Runtime has two surfaces (8 MiB each: `0xc6000000` and `0xc6800000`) and draws every frame into the one Display does not show ([runtime/open/flip.rs](../runtime/open/flip.rs)), carrying over first the rows that surface lacks (none for a full-screen frame). It hands the frame over with `SCREEN_SHOW`; Display points the layer at it only in OVL0's end-of-frame interrupt, when the engine has finished reading the frame, and only then gives the old front back (`SCREEN_BACK`, and a wake-up). A surface that waits 34 ms without the interrupt goes on the layer anyway (`late` flips). The panel never reads a surface the runtime is writing; the beam wait before a present is not needed with the layer.
- **Confined by the M4U.** Before Display starts, the supervisor builds an M4U table in 64 KiB of its own memory that maps, each page to itself, only the bootloader's framebuffer reservation (scanout and its second buffer, `0x79450000`, 15.7 MiB) and the two surfaces, sets a zeroed page for faulting reads, and switches larb0's display ports (OVL0, OVL0_2L, RDMA0, WDMA0) to it ([system/supervisor/m4u.rs](../system/supervisor/m4u.rs)). Only the supervisor maps the M4U and larb0 writable; Display reads them. DISP_OVL0 is mapped writable into Display only after the display ports switched; otherwise it is read-only and Display copies (`planes::confined`). Any other address in a layer is a translation fault. Display checks this at start: a transparent one-pixel layer reads `0x40000000` (the kernel's first page) for two frames. The supervisor counts the M4U's faults on its health checks and clears them, on a page Display cannot write. Before a restart of every process the supervisor turns Display's layers off and puts the display ports back on physical addresses, then frees the table with the rest of the build's memory; the next build sets the M4U up again.

Measured on the handset (November 28, 2026, images built from commit b536f45 with and without `VIOLET_DISPLAY_OVERLAY=0`, one after the other on the same phone), twenty presses on Home's Music tile, each a full redraw of Home (`build/moto-package "open-run=@sys bench tap 140 860 20"`, then, 14 s later, `"open-run=@sys frames"` and `open-log`):

| | Display copies (`VIOLET_DISPLAY_OVERLAY=0`) | Hardware layer (default) |
|---|---|---|
| Display's composition (`compose_avg_us`, about 1.1 Mpixel each) | 2576 us (max 3207) | 183 us (max 201): only the clean of the surface's rows |
| A present (`present_avg_us`: the Open Runtime's copy into its back surface and Display's composition) | 5478 us (max 7092) | 2959 us (max 3343) |
| Waiting before Display was asked (`wait_avg_us`: the beam, or the back surface) | 11857 us (max 34627) | 2745 us (max 3117) |
| A press to its frame shown (`input_avg_us`) | 15315 us (max 28857) | 4287 us (max 5172) |
| Compositions over the 8 ms budget | 0 of 45 | 0 of 45 |

The `frames:` lines as logged: copy `present=40 present_avg_us=5478 ... present_max_us=7092 ... compose=40 compose_avg_us=2576 ... compose_max_us=3207 wait=40 wait_avg_us=11857 ... input=20 input_avg_us=15315`; layer `present=40 present_avg_us=2959 ... present_max_us=3343 ... compose=40 compose_avg_us=183 ... compose_max_us=201 wait=40 wait_avg_us=2745 ... input=20 input_avg_us=4287`. `display-status` after the layer run: `compositions 45 (44 by the layer, no copy), over 8 ms budget 0`, `last 180 us, worst 201 us, average 176 us`, `front surface 1, waiting none; flips 43 (late 0), end-of-frame interrupts 44 (stray 0)`, `M4U faults since boot 1, the last: ST1 00000005 VA 40000c00 ID 00000003 (larb 0 port 0)` (the probe at start, and nothing else), and `M4U set up by the supervisor: table 40ce0000, protect page 40cf0000, display ports translated f`. The probe's fault: `confinement probe of 40000000: faults before ST1 00000000 ..., after ST1 00000005 VA 40000c00 PA 00000000 ID 00000003`: a translation fault on larb 0, port 0 (OVL0), at the probe's page. The single-surface experiment before this (images from commit f9a3ba4, the same bench) gave a present of 2901 us and a composition of 240 us with the layer, 5076 us and 2576 us with the copy.

What was not seen: no one looked at the panel during these runs (USB's screenshot reads the Open Runtime's surface, not the panel), so the absence of tearing and the lock screen, prompts and power-off over the layer rest on the host tests and the registers. The turn-off at start after a restart of every process was not exercised on the phone.

## The GPU

**There is no open driver for the GE8320.** Android drives it with Imagination's kernel module and closed user-space libraries (the GLES and Vulkan drivers and the shader compiler), built for Android's C library and kept in the vendor partition, as is the GPU's firmware. Mesa's open PowerVR Vulkan driver and Linux's `drm/imagination` kernel driver cover a few other Rogue cores (as far as this project knows; it was not checked again for this page). A GPU on VioletOS would need, in order:

1. **Power and clocks.** The MFG power domains through the SPM, the GPU clock mux and gates in topckgen and `mfg_cfg`, the PMIC's VCORE level for the GPU's operating point (`gpufreq`), sequenced as the vendor kernel does. None of these are mapped to any process today, and reading the GPU's registers with its power domain off can hang the bus.
2. **A driver process** with the GPU's register block, its interrupt, and physically contiguous memory for the GPU's own MMU page tables and the firmware's heap.
3. **The firmware** the GPU's embedded microcontroller runs: Imagination's binary, under its licence, not in this repository.
4. **The kernel half**, ported to seL4 as a component: the device MMU, the firmware's command queues (kicks, fences, contexts), power-down, and recovery after a hang.
5. **An open user-space driver** with a shader compiler for this core. This does not exist, and without it the kernel half has nothing to run.
6. **Testing on the phone only.** QEMU has no model of the GPU; a wrong power sequence can hang the SoC, which on this phone means the watchdog and a fallback to slot A.

**GPU compute for AI.** Nothing the Agent does on the phone is a neural network: speech recognition and the model run on the Mac ([the agent](../apps/open/agent/README.md)); the phone encodes the microphone as µ-law with a noise gate and decodes QR codes from camera frames, neither of which is heavy enough to need NEON code of its own. The MT6765 has no AI accelerator, and GPU compute here would need the whole stack above plus an OpenCL or Vulkan compute driver, which Imagination ships only closed. A model run on the phone would run on the CPU, with NEON, on up to eight A53 cores (the AArch64 image runs all eight).

## Video

**The decoder has no open driver for this chip.** On MT6765 Android decodes through MediaTek's closed user-space codec library, which drives `vdec` and its firmware; Linux's open `mtk-vcodec` covers other MediaTek chips (MT8173, MT8183 and later, with their own firmware interfaces). Bringing up `vdec` here would mean reproducing an undocumented register and firmware protocol.

What is realistic, in order:

1. **Software decoding in an open app**, as Music decodes MP3: dav1d or its Rust port rav1d (AV1, BSD-2-Clause, with Arm NEON code), libvpx (VP8/VP9, BSD-3-Clause), OpenH264 (H.264, BSD-2-Clause) or pl_mpeg (MPEG-1, MIT). Each needs its source vendored and, for the C ones, a C cross-build in the open apps' build. None is included, and no decoding speed on these cores has been measured. It cannot be a system component: the handset's catalog bank has little room left for packages.
2. **YUV to RGB and scaling.** An app presents a 720 x 1600 buffer of 32-bit pixels it filled itself; a decoder's YUV frames need converting and scaling first, on the CPU (NEON) or on MDP (RDMA, RSZ, WROT read, scale and write back, documented for MT8183 in Linux's `mtk-mdp3`; MDP's ports go through the IOMMU, so MDP would need M4U set up first).
3. **A second hardware layer** for video: OVL layer 2 is free, and OVL reads packed YUV (UYVY, YUYV) itself. Its buffers would need to be in the M4U's table.

## Plan

1. Done: the Open Runtime's two surfaces on a hardware layer, swapped at the end of the panel's frame, and the display's port confined by the M4U. Left: someone looking at the panel through a lock, a prompt, a power-off and a scroll in Ladybird.
2. Software video in an open app (dav1d or libvpx), measured on the phone, with a NEON YUV-to-RGB blit.
3. More cores on the 32-bit image (`VIOLET_CORES=4` there needs the Wi-Fi rail start fixed without MCS, [the RFC](8ms-frame-pipeline-rfc.md#not-done-yet)); the AArch64 image runs all eight.
4. The GPU only if an open user-space driver for GE8320 appears; until then, nothing here depends on it.
