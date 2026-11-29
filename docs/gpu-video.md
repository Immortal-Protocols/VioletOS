# GPU, video and the display engine

What graphics, video and compute hardware the Moto G Pure (XT2163DL) has, which of it VioletOS uses, what an open driver for the rest would need, and a plan. Everything VioletOS draws is drawn by the CPU; the one piece of graphics hardware it drives beyond scanout is a layer of the display engine, and only in an experimental build.

## The hardware

Motorola sells the XT2163DL with a MediaTek Helio G25 (MT6762G). The kernel and device tree it ships are MT6765's (`compatible = "mediatek,MT6765"` in the one device tree in the stock `boot.img`; its ramdisk carries both an MT6762 and an MT6765 fstab). The addresses below are from that device tree and, where it says so, read back on the phone.

| Block | Where | What it is | Used by VioletOS |
|---|---|---|---|
| CPU | 8 x Cortex-A53 in two clusters | ARMv8-A with NEON (Advanced SIMD) | All eight on the AArch64 image ([SMP](../targets/moto-g-pure/README.md#smp)); the 32-bit image runs one (`VIOLET_CORES`) |
| GPU | `mfg_doma@13000000` (512 KiB, interrupt `RGX`, 570 MHz), `mfg_cfg@13ffe000`, `gpufreq` | Imagination PowerVR GE8320 (Rogue, Series8XE), with its power domains (MFG, MFG_ASYNC, MFG_CORE0) and clock mux | No |
| Display engine | MMSYS `0x14000000`-`0x14015000`: DISP_MUTEX `0x14001000`, DISP_OVL0 `0x1400b000`, DISP_OVL0_2L `0x1400c000`, DISP_RDMA0 `0x1400d000`, DISP_WDMA0, colour, CCORR, AAL, gamma, dither, DSI0 `0x14014000`, DISP_RSZ0 | Layers blended in hardware (OVL0: four layers; OVL0_2L: two), read from memory through SMI larb0 | RDMA0's line counter (read-only, the Open Runtime's beam); OVL0's registers (read-only, Display's status page); one OVL0 layer in the `VIOLET_DISPLAY_OVERLAY=1` experiment (below) |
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
- SMI larb0's port settings (`0x380`-`0x38c`) are 0 for the display's ports (OVL0, OVL0_2L, RDMA0, WDMA0): **the IOMMU (M4U) is off for them**, so the addresses in OVL0's layers are physical addresses, and a layer can read any physical memory. The MDP ports (`0x390` on) have it on.

The register layout matches MT8183's in Linux's drm/mediatek driver (`mtk_disp_ovl.c`: layer registers every 0x20 bytes from 0x30, addresses from 0xf40, 10-bit read thresholds `0x03ff03ff`).

## The display engine: one hardware layer, measured

The realistic hardware help on this phone is the display engine, not the GPU. [system/compositor/planes.rs](../system/compositor/planes.rs) gives the Open Runtime's surface a layer of its own: OVL0's highest free layer (3 on this phone) reads the surface (physical `0xc6000000`) from the band's last row down, over scanout, and Display stops copying the client's rows into scanout. Display still owns the band (the layer starts below it), turns off at start a layer an earlier Display left on over the surface (the supervisor's restart of every process leaves the engine as it was), and turns the layer off before it draws the lock screen, the passcode pad or a prompt (copying the app's rows back into scanout first, so a prompt shows the app around its box), when a built-in app comes to the front, when the Open Runtime is not in front and when the screen goes off ([the compositor](../system/compositor/README.md#the-hardware-layer-experimental)). The layer copies layer 0's pixel format and reader settings and is opaque.

Measured on the phone (November 28, 2026, images built from commit f9a3ba4), twenty presses on Home's Music tile, each a full redraw of Home (`build/moto-package "open-run=@sys bench tap 140 860 20"`, then, 14 s later, `"open-run=@sys frames"` and `open-log`):

| | Display copies (default build) | Hardware layer (`VIOLET_DISPLAY_OVERLAY=1`) |
|---|---|---|
| Display's composition (`compose_avg_us`, about 1.1 Mpixel each) | 2576 us (max 2608) | 240 us (max 247): only the clean of the surface's rows |
| A present (`present_avg_us`: the Open Runtime's copy into its surface and Display's composition) | 5076 us (max 5145) | 2901 us (max 2971) |
| Compositions over the 8 ms budget | 0 of 20 | 0 of 20 |

The `frames:` lines as logged: default build `present=20 present_avg_us=5076 ... present_max_us=5145 ... compose=20 compose_avg_us=2576 ... compose_max_us=2608`; layer build `present=20 present_avg_us=2901 ... present_max_us=2971 ... compose=20 compose_avg_us=240 ... compose_max_us=247`. Display's own record after each run (`display-status`): `compositions 26 (0 by the layer, no copy), over 8 ms budget 0`, `last 2594 us, worst 2612 us, average 2481 us` (default, counting the start's smaller compositions); `compositions 65 (64 by the layer, no copy), over 8 ms budget 0`, `last 238 us, worst 248 us, average 237 us` (layer). The raw output is kept in `build/hw-phone/` of the worktree it was measured from, not in the repository.

`display-status` on the layer build: `layer on (OVL0 layer 3, rows 32-1600)`, layer 3 `ADDR c6016800 SIZE 062002d0 OFFSET 00200000 PITCH 00000b40 CON 000020ff`, and its reader's status bits change between reads as those of layers 0 and 1 do. What the panel showed was not seen: no one looked at the phone during the run, and USB's screenshot reads the Open Runtime's surface, not the panel. Why it is not the default:

- **Tearing.** The Open Runtime has one surface and copies an app's present into it at once; only its request to Display waits for the beam ([scanout.rs](../runtime/open/scanout.rs)). With the layer the panel reads the surface while that copy runs. A tear-free layer needs two surfaces in the Open Runtime (8 MiB holds one frame), swapped by Display at its request, with the rows the app did not redraw carried over: a change to the Open Runtime and the supervisor's surface mapping.
- **DMA.** With the IOMMU off for the display's port, a writable DISP_OVL0 lets Display point a layer at any physical memory and show it. Display is already trusted with every pixel, but a bug in it could now put the encryption keys' page on the screen. The default build maps DISP_OVL0 read-only. Before the layer is a default, M4U should translate the display port with a table that holds scanout and the surface only.
- The lock screen, prompts and power-off paths are tested on the host only (`make test-unit`); on the phone they were not exercised with the layer on.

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
3. **A second hardware layer** for video, once the layer above is tear-free: OVL layer 2 is free, and OVL reads packed YUV (UYVY, YUYV) itself.

## Plan

1. Make the Open Runtime's layer tear-free: two surfaces, swapped by Display at the Open Runtime's request (a change to the Open Runtime and the supervisor's surface mapping), then turn the layer on by default once someone has looked at the panel through a lock, a prompt, a power-off and a scroll in Ladybird.
2. Confine the display port with M4U: a page table that maps scanout and the surfaces only, so a writable DISP_OVL0 cannot show other memory.
3. Software video in an open app (dav1d or libvpx), measured on the phone, with a NEON YUV-to-RGB blit.
4. More cores on the 32-bit image (`VIOLET_CORES=4` there needs the Wi-Fi rail start fixed without MCS, [the RFC](8ms-frame-pipeline-rfc.md#not-done-yet)); the AArch64 image runs all eight.
5. The GPU only if an open user-space driver for GE8320 appears; until then, nothing here depends on it.
