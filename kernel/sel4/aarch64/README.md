# seL4 as an AArch64 kernel (QEMU and the handset)

[build.py](build.py) builds the same pinned seL4 17.0.0 archive as the 32-bit kernels, as an AArch64 kernel for QEMU's `virt` machine, for the [qemu64 target](../../../targets/qemu64/README.md), and with `--target moto` for the XT2163DL handset ([targets/moto-g-pure](../../../targets/moto-g-pure/README.md#aarch64-boot-path), `make moto64`). The 32-bit build ([../build.py](../build.py)) is the default and is not changed by anything here: its platform file, patch, options and [delta.json](../delta.json) are untouched, and its script only forwards the `qemu64` target name.

Like the 32-bit kernels, this is seL4's code and **not a verified seL4 configuration**: the `ellis` platform is a VioletOS board port, the compiler is the NDK's clang, and the source is changed as listed below. Its handset variant differs from the QEMU one in its base device tree (decompiled from the factory boot image, pinned by that image's SHA-256, as the 32-bit handset kernel's), its 13 MHz timer and the Wi-Fi secure-monitor extension's stubs: both kernels carry the 32-bit handset kernel's extension ([ellis-wifi.patch](ellis-wifi.patch), the same `table.h` and `invoke.h`: four secure-monitor calls with fixed arguments behind one root capability in the `seL4_CapSMC` slot), but only the handset's assembles the A64 stubs ([monitor.S](monitor.S)); QEMU's gets C stubs that fail, as the 32-bit QEMU kernel does. The same capability also carries the power operations ([power.h](../../../platform/sel4/board/wifi/power.h), [power_invoke.h](power_invoke.h), the AArch64 kernels only): nine read-only questions to the secure monitor (PSCI's version and features, SMCCC's version, the SPM's firmware status and wake sources), the choice of SPM firmware image, and a sleep to RAM: the factory kernel's SPM calls and PSCI `CPU_SUSPEND` with MediaTek's suspend state, which powers the cluster down, the core resuming at the kernel's resume entry (`moto_power_resume`). A caller chooses the sleep's length in seconds and `how`: 0 that sleep, 1 PSCI `SYSTEM_SUSPEND` instead, 2 the core alone powered down and woken by the kernel's tick, 3 and 4 as 0 with the resume path resetting the SoC on purpose at its entry or before its return to EL1 (bring-up). For a sleep every interrupt but the SPM's is disabled at the GIC and both generic timers are masked; the GIC's configuration, the timers and the CPU's state are saved and put back after the resume. The same capability starts the SPM's resident firmware as the factory kernel does at boot (MediaTek's 0x226 calls, `ELLIS_POWER_SPM_START`) and parks the other cores for a sleep (`ELLIS_POWER_PARK`, `ELLIS_POWER_UNPARK`): [ellis-park.patch](ellis-park.patch) adds a remote call that makes each other core, unless it is waiting for the kernel lock, save its redistributor, timers and CPU state and make PSCI `CPU_OFF`; an unpark is `CPU_ON` into `moto_power_resume_core` with that state. A sleep on a kernel built for more than one core is refused unless every other core is parked. A core an unpark does not get back, or that never answered a park, is lost: the rest of the kernel still counts it online, so from then on no park asks any core (the remote call would wait for it) and every sleep is refused; [test_ellis_park.c](../../../targets/moto-g-pure/test_ellis_park.c) runs this code for eight cores on host threads against a model of the monitor. On the phone a one-core image's sleeps come back; on the eight-core image the cores park but stay ON_PENDING after `CPU_ON`, so no eight-core sleep comes back yet ([services/power/README.md](../../../services/power/README.md#suspend-to-ram-the-handset)). They go through two more stubs, `moto_power_smc` and `moto_power_suspend`, which only `power_invoke.h` calls, with power.h's fixed values. The build checks that the only SMC instructions are those six stubs on the handset and that there are none on QEMU.

## Every difference from upstream, checked by the build

[delta.json](delta.json) lists them and `build.py` enforces the list on every build with the same code as the 32-bit kernels ([../delta.py](../delta.py)): the prepared tree is compared file by file with the pinned archive, each changed file must be exactly upstream plus its patch or script, and each added file must be its source here. After CMake runs, the build's `CMakeCache.txt` (defaults included, not only the `-D` options) is compared with the nearest verified configuration, `AARCH64_imx8mm_verified`: it must differ in exactly the options `nearest_verified` lists (platform, verification build, EL1 instead of EL2, no SMC forwarding, the boot untyped array, one domain) and have the `beyond` values (virtual counter exported, physical timer not exported to every thread, no MCS, no debug build, a 2^16-slot root CNode). `make test-unit` ([test_delta64.py](test_delta64.py)) checks the manifest against the repository without building. The board device trees enter both kernels; their reviewed hashes are recorded once, in the 32-bit manifest.

### Upstream files changed

| File | Changed by | What changes |
| --- | --- | --- |
| `src/arch/arm/64/traps.S` | [linux-svc.patch](linux-svc.patch) | Seven instructions at the system call entry: `svc #0` is dispatched on x8 instead of x7, and an x8 outside 0..2^31-1 is reported as 0x10000. |
| `libsel4/sel4_arch_include/aarch64/sel4/sel4_arch/syscalls.h` | [linux-svc.patch](linux-svc.patch) | libsel4's seven system call stubs issue `svc #1`. |
| `src/arch/arm/machine/gic_v3.c` | [gic-v3-mmio.py](gic-v3-mmio.py) | As the 32-bit kernels (one redistributor frame per booted core via `gic-single-core.py`), plus non-writeback MMIO writes so HVF MMIO traps preserve `ISV=1`. |
| `tools/hardware.yml` | [gic-single-core.py](../../../platform/sel4/board/gic-single-core.py) | As the 32-bit kernels: the `violet,ellis-boot-gic` device rule. |
| `include/arch/arm/arch/64/mode/object/structures.bf` | [ellis-wifi.patch](ellis-wifi.patch) | Adds `ellis_wifi_cap` (arch cap tag 29) on ellis. |
| `include/arch/arm/arch/64/mode/object/structures.h` | [ellis-wifi.patch](ellis-wifi.patch) | The cap has no size, object or region, like the ASID control cap. |
| `src/arch/arm/kernel/boot.c` | [ellis-wifi.patch](ellis-wifi.patch) | Puts it in the root task's `seL4_CapSMC` slot (`KernelAllowSMCCalls` stays OFF). |
| `src/arch/arm/64/object/objecttype.c` | [ellis-wifi.patch](ellis-wifi.patch) | Deriving it gives a null cap; invoking it runs `ellisWifiInvocation`, or `ellisPowerInvocation` for the power labels. |
| `libsel4/include/sel4/constants.h` | [ellis-timer.patch](ellis-timer.patch) | Adds `seL4_TCBFlag_ellisTimer` (0x2), in `seL4_TCBFlag_MASK` with `CONFIG_ELLIS_TIMER_GRANT`. |
| `src/object/tcb.c` | [ellis-timer.patch](ellis-timer.patch) | TCB SetFlags refuses (IllegalOperation) to set or clear that flag unless the calling thread has it; on the running thread it takes effect at once. |
| `src/arch/arm/64/kernel/thread.c` | [ellis-timer.patch](ellis-timer.patch) | `Arch_switchToThread` sets `CNTKCTL_EL1.EL0PTEN` for a flagged thread and clears it for any other. |
| `include/arch/arm/arch/64/mode/fastpath/fastpath.h` | [ellis-timer.patch](ellis-timer.patch) | The same in the IPC fastpath's switch (`switchToThread_fp`). |
| `src/kernel/boot.c` | [ellis-timer.patch](ellis-timer.patch) | The root task (the supervisor) starts with the flag. |
| `include/arch/arm/arch/smp/ipi.h` | [ellis-park.patch](ellis-park.patch) | Adds the remote call `IpiRemoteCall_EllisPark` (ellis only) and its handler's prototype. |
| `src/arch/arm/smp/ipi.c` | [ellis-park.patch](ellis-park.patch) | `handleRemoteCall` runs `ellisParkLocal` (power_invoke.h) for it and returns: the core meets the caller's barrier itself, then powers off. |
| `include/arch/arm/arch/64/mode/types.h` | [aarch64-8bit-asid.patch](aarch64-8bit-asid.patch) | Enables 8-bit `hw_asid_t` for QEMU (`CONFIG_ARM_8BIT_ASID`, off on the handset). |
| `include/arch/arm/arch/64/mode/machine.h` | [aarch64-8bit-asid.patch](aarch64-8bit-asid.patch) | `check16BitASID` passes under `CONFIG_ARM_8BIT_ASID` without requiring `ID_AA64MMFR0_EL1.ASIDBits == 16` or `TCR_EL1.AS == 1`. |
| `include/arch/arm/arch/64/mode/model/statedata.h` | [aarch64-8bit-asid.patch](aarch64-8bit-asid.patch) | Declares `armKSHWASIDTable` and `armKSNextASID` for `CONFIG_ARM_8BIT_ASID`. |
| `src/arch/arm/64/model/statedata.c` | [aarch64-8bit-asid.patch](aarch64-8bit-asid.patch) | Defines `armKSHWASIDTable` and `armKSNextASID` for `CONFIG_ARM_8BIT_ASID` (keeping hypervisor VCPU state under `CONFIG_ARM_HYPERVISOR_SUPPORT`). |
| `include/arch/arm/armv/armv8-a/64/armv/context_switch.h` | [aarch64-8bit-asid.patch](aarch64-8bit-asid.patch) | Maps virtual ASID through `getHWASID` in `armv_contextSwitch`. |
| `include/arch/arm/arch/64/mode/kernel/vspace.h` | [aarch64-8bit-asid.patch](aarch64-8bit-asid.patch) | Declares `getHWASID` and accesses `stored_hw_vmid`/`stored_vmid_valid` in `asid_map_vspace` padding[11:1]. |
| `src/arch/arm/64/kernel/vspace.c` | [aarch64-8bit-asid.patch](aarch64-8bit-asid.patch) | SMP-safe 8-bit HW-ASID allocation/eviction, `deleteASID`/`deleteASIDPool`, and TLB invalidation under `CONFIG_ARM_8BIT_ASID`. |
| `src/fastpath/fastpath.c` | [aarch64-8bit-asid.patch](aarch64-8bit-asid.patch) | All three IPC/fault fastpaths use `stored_vmid_valid` and `stored_hw_vmid` under `CONFIG_ARM_8BIT_ASID`. |
| `include/drivers/timer/arm_generic.h` | [ellis-dynamic-timer.patch](ellis-dynamic-timer.patch) | Reloads `CNT_TVAL` from `ellis_timer_reload` under `CONFIG_ELLIS_DYNAMIC_TIMER` (QEMU only). |
| `src/drivers/timer/generic_timer.c` | [ellis-dynamic-timer.patch](ellis-dynamic-timer.patch) | Core 0 initializes `ellis_timer_reload` from `CNTFRQ_EL0` so QEMU boots under both HVF (24 MHz) and TCG (62.5 MHz). |

### Files added

| File | From | What it is |
| --- | --- | --- |
| `src/plat/ellis/config.cmake` | [config.cmake](config.cmake) | The ellis platform as an AArch64 kernel: QEMU's 62.5 MHz timer, or the handset's 13 MHz with `VioletHandsetBoard`. |
| `src/plat/ellis/kernel-overlay.dts` | [kernel-overlay.dts](../../../platform/sel4/board/kernel-overlay.dts) | The same overlay as the 32-bit kernels. |
| `src/plat/ellis/moto-radio-memory.dts` | [moto-radio-memory.dts](../../../platform/sel4/board/moto-radio-memory.dts) | The same memory reservations, so one memory map serves both. |
| `src/plat/ellis/moto64-memory.dts` | [moto64-memory.dts](../../../platform/sel4/board/moto64-memory.dts) | The handset only (`VioletHandsetBoard`): its three ranges and 224 MiB more at 0x80000000, between LK's reservations and the modem's. It holds the process manager's 2^20-slot CSpace for the 2 GiB app pool ([moto_pool.h](../../../platform/sel4/board/moto_pool.h)) and the apps' kernel memory; the loader refuses a boot whose reservations touch it. |
| `src/plat/ellis/qemu64-memory.dts` | [qemu64-memory.dts](../../../platform/sel4/board/qemu64-memory.dts) | QEMU only (not `VioletHandsetBoard`): the same three ranges and 128 MiB more at 0x70000000, between the apps' pool and the camera's frames. It holds the apps' kernel memory: 2 MiB slices rather than 512 KiB ([system/procmgr](../../../system/procmgr/process.rs) `APP_KERNEL_BITS`). |
| `src/plat/ellis/factory-base.dts` | [qemu.dts](../../../platform/sel4/board/qemu.dts) | The base device tree for QEMU virt; for the handset, the factory boot image's, decompiled at build time and pinned by that image's SHA-256. |
| `src/plat/ellis/wifi/monitor.S` | [monitor.S](monitor.S) | The four MediaTek SiP call stubs in A64, `moto_power_smc`, and `moto_power_suspend` with its resume path (`moto_power_resume`, `moto_power_resume_core` for a parked core, `moto_power_resume_el1`), assembled for the handset only. |
| `include/arch/arm/arch/object/ellis_wifi/invoke.h` | [invoke.h](../../../platform/sel4/board/wifi/invoke.h) | The 32-bit kernel's `ellisWifiInvocation`. |
| `include/arch/arm/arch/object/ellis_wifi/table.h` | [table.h](../../../platform/sel4/board/wifi/table.h) | The four permitted operations and their fixed monitor arguments. |
| `include/arch/arm/arch/object/ellis_wifi/power.h` | [power.h](../../../platform/sel4/board/wifi/power.h) | The power operations and their fixed monitor calls. |
| `include/arch/arm/arch/object/ellis_wifi/power_invoke.h` | [power_invoke.h](power_invoke.h) | `ellisPowerInvocation`: makes them; around a sleep, the GIC, the generic timers and the CPU's state; the park of the other cores (`ellisParkLocal`). |
| `libsel4/sel4_plat_include/ellis/sel4/plat/api/constants.h` | upstream | A copy of upstream's imx8mm-evk constants. |
| `include/arch/arm/arch/object/ellis_timer.h` | [ellis_timer.h](ellis_timer.h) | `ellisTimerAccess`: `CNTKCTL_EL1.EL0PTEN` from the thread's flag (two system register accesses). |

### Build options

| Option | Value | Why |
| --- | --- | --- |
| `CMAKE_TOOLCHAIN_FILE` | upstream's llvm.cmake, in the prepared tree | The toolchain file seL4 ships for clang. |
| `TRIPLE` | aarch64-none-elf | The clang target triple. |
| `PYTHON3` | the build's own Python (build/sel4/venv) | The interpreter for the kernel's code generators. |
| `KernelPlatform` | ellis | The VioletOS board port. |
| `KernelSel4Arch` | aarch64 | 64-bit kernel. |
| `KernelVerificationBuild` | OFF | Not a verification build. |
| `KernelDebugBuild` | OFF | No debug syscalls. |
| `KernelPrinting` | OFF | No kernel console. |
| `KernelIsMCS` | OFF | As the default 32-bit kernel. |
| `KernelMaxNumNodes` | the board's cores: 4 (QEMU), 8 (handset) | SMP. On the handset both MT6762 clusters: the loader starts cores 1-3 and 0x100-0x103 with PSCI `CPU_ON` ([loader64.S](../../../boot/loader/loader64.S)); in QEMU the entry stub starts cores 1-3 ([entry.S](../../../targets/qemu64/entry.S)). The kernel maps one GICv3 redistributor frame per core (eight: `VIOLET_GIC_FRAMES`). Not a verified configuration (`build_variants`). |
| `KernelArmExportVCNTUser` | ON | User level reads the virtual counter. |
| `KernelArmExportPTMRUser` | OFF | The EL0 physical timer is not exported to every thread (it is not switched between threads); [ellis-timer.patch](ellis-timer.patch) gives it to flagged threads only. |
| `KernelArmHypervisorSupport` | OFF | The kernel runs at EL1 (on the handset the 64-bit loader drops from EL2 to EL1 first). |
| `VioletHandsetBoard` | ON for the handset, OFF for QEMU | Selects the handset's 13 MHz timer. |
| `KernelRootCNodeSizeBits` | 16 | The supervisor's root CNode: 65536 slots, for its device windows in 4 KiB frames (AArch64 has no 64 KiB or 1 MiB pages). |

## Why the system call entry is patched

Open apps are Linux programs and make system calls with `svc #0`. On AArch32 the Linux number is in r7 and seL4's own numbers are negative, so every Linux call reaches the app's fault handler (the Open Runtime) as an unknown-syscall fault with no kernel change. On AArch64 Linux puts the number in x8 and leaves x7 as an ordinary scratch register, while seL4 dispatches on x7. Whenever x7 happened to hold one of seL4's numbers (-1 to -8), an unpatched kernel would run its own call instead of delivering the Linux one; three of them (Yield, Reply, NBSend) return without any error, so the Linux call would be lost silently.

The patch separates the two by the instruction's immediate, which the kernel already has in ESR_EL1: `svc #0` is dispatched on x8, so any Linux number (0 to 2^31-1) is an unknown-syscall fault whose message carries x8 as the number; native seL4 calls use `svc #1` and are dispatched on x7 as before. The kernel's C entry takes the number as an `int`, and its own numbers are negative, so an x8 that is negative or has a negative low half (0x1_ffff_ffff, say) would otherwise run a native call: the patch passes every x8 of 2^31 or more as 0x10000, which is neither a Linux nor a kernel number, so `svc #0` never runs a native call whatever x7 and x8 hold. The bootstrap task answers that number (and any other it does not know) with ENOSYS, as Linux does.

It is unverified code in the kernel's trap path: seven instructions. The qemu64 test program makes a Linux call with each of the eight native numbers in x7 on the built kernel and they all return correctly; it has not been run against an unpatched kernel to show the failure.

## Why the physical timer is given per thread

The supervisor's timekeeper ([system/supervisor/timekeeper_thread.h](../../../system/supervisor/timekeeper_thread.h)) sleeps every service and the Open Runtime on one hardware timer, the EL1 physical timer (`CNTP_*`, PPI 30). The AArch32 kernels export it to all of user level (`KernelArmExportPTMRUser=ON`), so any open app can stop or move it, and the supervisor runs a guard thread to recover. Upstream's option is all or nothing, so the AArch64 kernels keep it OFF and [ellis-timer.patch](ellis-timer.patch) adds a narrower grant instead (`KernelEllisTimerGrant`, set by [config.cmake](config.cmake)):

- A TCB flag, `seL4_TCBFlag_ellisTimer`, beside upstream's `seL4_TCBFlag_fpuDisabled`, changed with upstream's `seL4_TCB_SetFlags`.
- On every switch of the running thread (`Arch_switchToThread` and the IPC fastpath's `switchToThread_fp`), [ellis_timer.h](ellis_timer.h) sets `CNTKCTL_EL1.EL0PTEN` if the new thread has the flag and clears it otherwise. With it clear, an EL0 read or write of `CNTP_CTL_EL0`, `CNTP_TVAL_EL0` or `CNTP_CVAL_EL0` traps (EC 0x18) and reaches the thread's fault handler as a user exception; the Open Runtime turns that into SIGILL for an app. The counter (`CNTVCT_EL0`, `KernelArmExportVCNTUser`) stays readable by everyone.
- The root task starts with the flag. SetFlags refuses to set or clear it unless the calling thread has it, so a holder of a TCB capability (the Open Runtime holds its app threads') cannot hand it out, and nothing below the supervisor can take it from the timekeeper.
- The kernel's own tick is the virtual timer (`CNTV_*`, PPI 27, `KERNEL_TIMER_IRQ` on these EL1 configurations), which `EL0PTEN` does not touch: no flagged thread can disturb the kernel's preemption either. The timer's interrupt still reaches user level only through an IRQ handler capability, which the supervisor keeps for the timekeeper.

So on AArch64 only the supervisor's own threads (the root thread and the timekeeper) can program the timer, and the timekeeper runs without the AArch32 guard. `make test-unit` ([test_delta64.py](test_delta64.py)) checks the patch's shape (the two switch sites, the boot grant, the refusal, nothing else written to a system register) and that the kernel's tick is `CNTV`; `test_system.py --arch aarch64` checks on the built kernel that an AArch64 app's `CNTP_CTL_EL0` read and `CNTP_TVAL_EL0` write both trap while the timekeeper runs. It is unverified kernel code: about forty lines.
