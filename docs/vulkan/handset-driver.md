# Vulkan hardware path assessment

**Update** — [Three Vulkan 1.3 clients now run on the G Play](phone-games.md) through a restricted submission interface. The notes below record earlier milestones.

## Initial assessment

Assessed against released `os-v21`, commit `33d6780a`. This work implements private three-level page-table preparation, safe resource retirement and an offline Mesa A610 shader compiler experiment. It does not implement or activate a Vulkan driver on a phone.

The current structured API accepts three built-in shader pipelines. Its security model validates draw commands, buffers and ownership in the GPU service. It never accepts application shaders. The loader sets up one SMMU context bank, CB0, and a shared identity mapping. Client buffers occupy the 20 MiB range `0xf2c00000..0xf4000000`. This is not hardware isolation between apps. That distinction must remain visible in product claims.

The loader excludes its own translation tables from GPU access, keeps its built-in shader pages read-only and executable, and makes client pool pages non-executable. These are concrete protections, but no exploit against the earlier implementation was demonstrated in this investigation.

## Implemented foundation

`targets/moto-g-play-2024/gpu_address_space.rs` prepares owner-specific L3 descriptors for the existing pool. The trusted ledger rejects zero owners, overlaps, unaligned or zero lengths, wraparound and all allocations outside the pool. An owner receives descriptors only for its own allocations. Writable data is non-executable, executable pages are read-only, and holes fault. A failed preparation clears the destination so stale descriptors cannot survive a failed setup. The board backend uses this helper to prepare private mapping snapshots from its live allocation ledger. Activation remains disconnected and requires the steps below.

Six host tests exercise these rules, including every page of the pool under all three access modes. They validate descriptor construction only. They do not establish actual SMMU enforcement on a device.

## Required hardware and Mesa work

1. Reserve trusted physical memory for per-client translation tables. Keep table pages inaccessible to GPU writes and application mappings. The current fixed allocation layout has no per-client table reservation.
2. Give the compositor and driver command processor resources their own context arrangement. The existing CB0 also maps scanout, Open Runtime surfaces, command buffers and service scratch. Copying that mapping into an app context would defeat isolation.
3. Implement fenced context switching, ASID allocation, TLB invalidation and fault recovery. Do not change a running queue's page tables. Handle DMA already in flight and client exit before recycling pages.
4. Establish the A610 mechanism for privileged command submission versus application shader memory accesses on this hardware. Context-bank switching alone must not expose GPU control registers or permit an app command stream to switch itself back to privileged mappings.
5. Implement Mesa Turnip's kernel interface for memory allocation, GPU virtual address binding, queue submission, waits and sync objects. Mesa's Turnip kernel abstraction is the useful boundary. The old Linux DRM compatibility layer was incomplete and restoring it alone does not provide Vulkan or isolation.
6. Integrate a Vulkan ICD loader and display surface/presentation path with Violet's display service. Keep the trusted header and system prompts protected. Verify real GPU device identity and reject software-renderer results when qualifying handset Vulkan.
7. Implement shader upload through trusted compilation and validation with explicit resource limits. Vulkan validation layers help development but do not replace the privilege boundary or hardware memory protection.
8. Run two concurrent hostile clients with distinct canary buffers and an active compositor. Exercise out-of-range reads/writes, leaked handles, stale addresses, queue hangs, cancellation, exit, pressure and reset. Verify an app fault does not expose another app's data or silently corrupt scanout. Then repeat through normal game launch and restart.

The board resource destruction path now retains ownership when fence retirement times out. A scheduler must additionally enforce translation invalidation before activation or address-space reuse. No raw submission capability is enabled by this patch.

## Sources and fit

[Turnip architecture](https://docs.mesa3d.org/drivers/freedreno.html) describes its shared shader/compiler and layout core. [Mesa's kernel interface](https://github.com/chaotic-cx/mesa-mirror/blob/main/src/freedreno/vulkan/tu_knl.h) defines the binding boundary. The owning Violet sources are `targets/moto-g-play-2024/loader/gpu.c`, `targets/moto-g-play-2024/gpu.rs`, `services/gpu/process.rs` and `runtime/open/gpu.rs`.

No Mesa source tree was initially present in the searched scratch checkouts; the later offline experiment downloaded a pinned copy inside this worktree. The old v20 test's embedded machine-code shaders and raw commands are evidence of earlier low-level access, not a complete Vulkan implementation. This change makes no claim of Vulkan conformance, speed or game compatibility.

## Resource lifecycle integration

The board backend now offers `prepare_client_page_map` from its actual live resource slots. It waits for all work in the shared hardware queue, checks the client exists, copies allocations from the trusted ownership ledger and generates data-only descriptors for that owner. The output remains zero on a failed precondition or timeout. The caller must keep submissions blocked until consuming the snapshot. No call site activates it yet.

This review found that both existing resource destruction methods ignored a failed fence wait and reclaimed GPU allocations anyway. They now return `BUSY` on timeout and retain the resources and ownership. A later successful retry can reclaim them. This is a direct fix to the running backend, separate from future page-table activation.

Five host tests passed using the new module, including retirement checks. The complete board backend compiled successfully to AArch64 Linux Rust metadata using the original protocol definitions and narrow timer declarations matching `runtime/protocol.rs` (32-bit ticks). This type-checks the new board methods and inline assembly without linking or executing hardware. Full image linking and handset testing of this lifecycle change remain pending. It should be included in the next isolated candidate only after those checks.

## Complete table image milestone

`Ledger::tables` now emits the actual three-level Stage-1 descriptor format used by the Fogona loader, with the same 32-bit IOVA layout and 4 KiB pages. The protected root is planned at `0xf1004000`, its L2 at `0xf1005000`, and its ten pool L3 pages occupy `0xf1006000..0xf100ffff`. These fit the 48 KiB left in the loader's existing GPU-inaccessible 64 KiB table range. No MMIO or physical table writes are performed.

The actual board's `prepare_client_tables` populates this image from the live allocator after retiring the whole queue. The added test walks all 5,120 pool pages at offsets 0, 1, 2048 and 4095, checks the first and last allocation and another owner, and verifies that scanout, Open surfaces, firmware, page tables, scratch and out-of-pool addresses fault. Six host tests pass and the complete board backend still passes AArch64 metadata compilation.

## Privileged submission prerequisite

The current Vulkan prototype cannot safely activate these private tables yet. A context with only app pages has no mappings for the command processor ring, fences, SQE or service scratch. Retaining all of CB0's current mappings would re-expose service resources to custom shaders.

Linux's A6xx driver contains a concrete upstream reference. `a6xx_set_pagetable` issues `CP_SMMU_TABLE_UPDATE`, supplies TTBR0 and ASID, updates its memstore and flushes UCHE. Its protected-mode sequence and `a6xx_set_cp_protect` also guard privileged registers. Those are separate from the SMMU page table builder. The current Violet loader and runtime have no `CP_PROTECT` / `CP_SET_PROTECTED_MODE` configuration or `CP_SMMU_TABLE_UPDATE` implementation in their checked-in source. The stock firmware may leave state behind, but this is unverified and cannot establish a boundary.

Before the first activation, establish the A610's privileged command processor memory path and protected-register setup, then encode the context-switch sequence from the matching hardware generation. First hardware test should use a trusted fixed shader and two private canaries with the compositor kept in its own verified mapping, followed by controlled fault and restore tests. Keep application shader and command submission disabled until that works. Adding a TTBR register write behind a flag would not resolve these missing prerequisites.

Upstream reference [Linux A6xx driver](https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/msm/adreno/a6xx_gpu.c), functions `a6xx_set_pagetable`, `a6xx_submit` and `a6xx_set_cp_protect`. This investigation checked source behavior only and did not execute the sequence on hardware.

## Mesa A610 offline compiler result

Mesa 24.3.4 was built locally on this Mac with a small SPIR-V-only CLI adapter, retaining Mesa's NIR optimizers, IR3 compiler, assembler, register allocator, disassembler and assertions. The executable is `build/turnip-tools/mbuild/src/freedreno/ir3/violet_spirv`. Total downloaded and built dependencies occupy about 570 MiB, within the 3 GiB task budget. The executable itself is about 8.9 MiB. No package manager or system configuration was changed.

The corrected offline adapter compiled 37 inputs including duplicate builds and 9 unique SPIR-V binaries. All binary hashes matched a second independent compilation. The table shows the eight stages used by the six previews. Compile times include process startup and exclude application compilation, linking, installation and rendering. Local measurements are in `build/turnip-tools/verified` and `verified-repeat`.

| Example | Stage | A610 bytes | Compiler ms |
| --- | --- | ---: | ---: |
| caustic-water | fragment | 2840 | 26.8 |
| crystal-study | fragment | 2816 | 25.9 |
| moon-lander-vk | fragment | 8960 | 61.0 |
| neon-run | fragment | 4864 | 35.3 |
| orbit-mesh | fragment | 2048 | 15.9 |
| orbit-mesh | vertex | 1152 | 14.8 |
| prism-bounce | fragment | 2560 | 23.5 |
| fullscreen | vertex | 128 | 10.6 |

The adapter and preparation instructions live in `tools/vulkan`. The first build exposed Apple's outdated Bison, resolved by compiling Bison 3.8.2 inside the worktree. IR3's ELF-only disk-cache initialization was disabled for this offline Mac tool. Mesa optimizer assertions remain enabled. The upstream standalone CLI needed pipeline setup that Turnip normally provides: GLSL type cache initialization, function inlining, IO locations and temporaries in the right order, preserving fragment coordinate system values for A6xx and lowering this lab's pipeline-local push constants. Before those corrections, actual runs aborted; the failed logs are retained alongside successful ones.

The synthetic vertex and actual fullscreen vertex initially hit the same Mesa assertion. The adapter invoked variant lowering before compilation even though Mesa already does it in ir3_context_init. Removing the extra pass fixed both with assertions enabled. The synthetic input is retained in tools/vulkan. This experiment covers the vertex and fragment stages used here. Vulkan conformance and arbitrary SPIR-V are untested.

## What binary compilation does not provide

None of these A610 binaries was executed on a phone. Their bytes cannot be passed to the current v21 three-pipeline API. Before actual execution, the driver must upload each shader into its owner's executable mapping, emit A610 shader-stage register state and constant lengths, bind fragment-coordinate and vertex-input registers, link vertex varying outputs to fragment interpolation inputs and export registers, upload the correct push constants and bind buffers, textures, descriptors, targets and depth state. The mesh vertex stage needs its actual vertex layout as well as those bindings. The disassembly lists physical input/output registers, instruction counts, constants and stage outputs, but this adapter does not emit a complete validated pipeline object.

A production Vulkan implementation should obtain that pipeline and descriptor programming from Turnip, including its driver parameters and synchronization. Manually wiring one binary into a fixed trusted test is an intermediate hardware experiment only. Arbitrary application code must remain disabled until protected command submission, private GPU mappings, fault containment and the display boundary are verified.

## Complete Fogona link verification

The full Fogona build completed privately from hardware-branch source `9de145ef`, with `VIOLET_SYSTEM_VERSION=21`, release-root trust, eight cores, normal Wi-Fi/audio/IPA/fingerprint services and `--require-gpu`. It built seL4 from the pinned source and compiled and linked the board/services including the retirement fix. Result `build/sel4/fogona-vulkan-link/boot.img` is 19,566,592 bytes, SHA-256 `790ff2095ccbf3d391d504653278708624d8a3183532570918bbb2e7a8cf509a`. The root binary is 2,051,060 bytes, leaving 46,092 bytes of root stack headroom. This confirms the real board image links, beyond the earlier metadata-only check.

To keep disk use within the assigned 3 GiB budget, `--skip-initfs` reused a private copy of the previously tested v21 app initfs. `cmp` verified that copied payload is identical to the released build. App sources were unchanged by this hardware work. Consequently the payload embeds the original v21 app commit identity, not this hardware branch. This artifact is only a link check and must never be published as a new release or used as evidence of hardware Vulkan support.

All prerequisites were read from existing source/firmware/toolchain caches or cloned into this worktree. Source clones of the supplicant and lwIP, a local Python venv and existing extraction dependencies resolved missing checkout prerequisites. No shared build outputs were changed. Total worktree build storage was 1,081,532 KiB (about 1.03 GiB), including the offline Mesa compiler. The successful log is `build/vulkan-review/full-build7.log`; exact local build command is in `build/vulkan-review/link-image.sh`. No phone was accessed or image deployed.

## Final fence regression and relink

Review found that six queue paths could wrap the submitted counter to 1 while retirement still compared unsigned numbers. The new common allocator declines a submission with OFFLINE when the 32-bit sequence is exhausted. A stale high completion can no longer retire a newly wrapped identifier. This is a conservative prototype boundary. Resuming after exhaustion requires a fresh GPU lifetime. Production recovery should add an explicit drain, generation transition, stale-handle invalidation and restart test.

The host integration suite passed 716 cases and skipped two optional visual/timing cases in each page-size configuration. The seven page-map and retirement checks include the last valid submission, a still-pending final fence and repeated attempts after exhaustion.

The final relink supersedes the artifact hash above. The build reused the release app payload and the same Fogona options. The extractor used the existing cellular checkout's Python site-packages for dissect.extfs. The final log is in build/vulkan-review/full-build9.log. Size 19,566,592 bytes, SHA-256 8d5f1d7faf4d596c319386572b3149adc38da89501261e68dbce2e9114561f2c. This was a private link check only. It was never booted or distributed.

## Private table readback diagnostic

A qualification build with `VIOLET_GPU_CHECK_STAGING=1` now exercises the real GPU allocator after a 3D allocation. It waits for queue retirement and ring idle, checks the SMMU fault state, and requires the exact original root, all 2,048 loader descriptors and disabled second root. The GPU service writes only to the 48 KiB reserved inactive area. It reads back every entry before linking the root in memory, then immediately unlinks it. Failure rolls the allocation back. This never selects the inactive root in hardware, changes a translation register, or exposes raw commands.

The host matrix passed 719 tests per page size with two optional tests skipped in each. This includes ten GPU mapping and retirement tests. One independently perturbs each loader entry in turn. Another injects dropped writes, and a third compares multiple owners against the existing descriptor generator. The private Fogona board image linked with the staging check present in gpu.elf. SHA-256 was `5c8668e2188f77ce1a18282198fd40248f46fbaf94e804df1e3c3d3e610429c2`. This link check still reuses the release app payload and is unsuitable for deployment. No hardware staging or isolation result is implied.

## Vulkan 1.3 hardware milestone

The [fixed workload test](../../tools/vulkan/record/README.md) advances the earlier compiler-only experiment. Mesa 26.3.3 supplies software multiview on this A610 and reports Vulkan 1.3.363 for the offline target. The Mac created graphics and compute pipelines for six examples in three rounds. All 18 runs exited cleanly. The static AArch64 probe links the driver against musl and passes Violet ELF checks. That backend has no hardware submission path.

In a separate test, a developer boot image replayed the two pinned command images on the actual G Play GPU. The tested image SHA-256 was 4163a22537a4851b0be5ed7a0d65ec355e54200056824a19128a4845ae834dab. Three temporary boots passed the compute readback, five exact dynamic-rendering samples, GPU error and device health checks. A follow-up build with additional build-time guards differed in Python ZIP timestamps. All 254 Python files were identical. The recorded results refer to the first hash. The prior Bro test image was restored and reached healthy status. No slot was flashed.

No application had access to the test commands. No runtime Vulkan presentation, game performance, GPU context switching, app memory isolation or production release is qualified by this experiment.
