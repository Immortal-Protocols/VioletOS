# The Moto G Play's kernel

The [G Play build](../../../targets/moto-g-play-2024/build.py) (`build_kernel`) compiles the same pinned seL4 17.0.0 archive as the other targets, with its own board files and two of the [AArch64 kernel's](../aarch64/README.md) patches. It is **not a verified seL4 configuration**.

[delta.json](delta.json) lists every difference from upstream, and [check.py](check.py) stops the build at any other, with the code the other kernels use ([../delta.py](../delta.py)): the prepared tree file by file, the options, the effective configuration against `AARCH64_imx8mm_verified`, and the functions that contain an SMC instruction. [test_fogona_kernel.py](../../../targets/moto-g-play-2024/test_fogona_kernel.py) builds the kernel and checks it in `make test-unit`, in CI too (a few seconds).

After a deliberate change, review it, then run `python3 kernel/sel4/fogona/check.py --update`.

## Upstream files changed

| File | Changed by | What changes |
| --- | --- | --- |
| `src/arch/arm/64/traps.S` | [linux-svc.patch](../../../kernel/sel4/aarch64/linux-svc.patch) | svc #0 (the Linux AArch64 system call instruction) is dispatched on x8, so a Linux call is always an unknown-syscall fault for the thread's fault handler whatever x7 holds; an x8 outside 0..2^31-1 is reported as 0x10000, so no x8 selects one of seL4's own (negative) numbers either. Native seL4 calls use svc #1. |
| `libsel4/sel4_arch_include/aarch64/sel4/sel4_arch/syscalls.h` | [linux-svc.patch](../../../kernel/sel4/aarch64/linux-svc.patch) | libsel4's seven system call stubs issue svc #1 to match. |
| `libsel4/include/sel4/constants.h` | [ellis-timer.patch](../../../kernel/sel4/aarch64/ellis-timer.patch) | Adds seL4_TCBFlag_ellisTimer (0x2) and, with CONFIG_ELLIS_TIMER_GRANT, puts it in seL4_TCBFlag_MASK so TCB SetFlags accepts it. |
| `src/object/tcb.c` | [ellis-timer.patch](../../../kernel/sel4/aarch64/ellis-timer.patch) | TCB SetFlags refuses (IllegalOperation) to set or clear seL4_TCBFlag_ellisTimer unless the invoking thread has it; on the running thread the change takes effect at once. |
| `src/arch/arm/64/kernel/thread.c` | [ellis-timer.patch](../../../kernel/sel4/aarch64/ellis-timer.patch) | Arch_switchToThread sets CNTKCTL_EL1.EL0PTEN for a thread with seL4_TCBFlag_ellisTimer and clears it for any other. |
| `include/arch/arm/arch/64/mode/fastpath/fastpath.h` | [ellis-timer.patch](../../../kernel/sel4/aarch64/ellis-timer.patch) | The IPC fastpath's thread switch (switchToThread_fp) does the same, so no switch leaves the previous thread's timer access in place. |
| `src/kernel/boot.c` | [ellis-timer.patch](../../../kernel/sel4/aarch64/ellis-timer.patch) | The root task (the supervisor) starts with seL4_TCBFlag_ellisTimer and EL0PTEN set: it is the only thread that may hand the flag on. |
| `src/arch/arm/64/idle.c` | [fogona-reset.patch](../../../targets/moto-g-play-2024/fogona-reset.patch) | Adds fogonaReset: interrupts masked, then PSCI SYSTEM_RESET (0x84000009) asked for until it happens. halt() calls it instead of idling with interrupts masked. |
| `src/kernel/faulthandler.c` | [fogona-reset.patch](../../../targets/moto-g-play-2024/fogona-reset.patch) | A double fault (a thread whose fault nobody can take) calls fogonaReset instead of only stopping that thread, which may be the supervisor's own. |
| `src/drivers/serial/config.cmake` | [fogona-reset.patch](../../../targets/moto-g-play-2024/fogona-reset.patch) | Registers the board's RAM console driver, whose code is compiled only with KernelPrinting. |
| `tools/hardware.yml` | [fogona-reset.patch](../../../targets/moto-g-play-2024/fogona-reset.patch) | Adds the violet,pstore-console device rule: the 64 KiB RAM console, mapped by the kernel only with KernelPrinting. Also widens the GICv2 distributor rule to 64 KiB, which this GICv3 board does not use. |
| `src/arch/arm/machine/gic_v3.c` | [fogona-reset.patch](../../../targets/moto-g-play-2024/fogona-reset.patch) | The distributor is enabled with bit 0 (EnableGrp1 in the non-secure view) as well as bit 1. |
| `include/drivers/timer/arm_generic.h` | [fogona-reset.patch](../../../targets/moto-g-play-2024/fogona-reset.patch), [fogona-idle-tick.patch](../../../targets/moto-g-play-2024/fogona-idle-tick.patch) | In a timed trial build only, the boot core's tick counts down to fogonaReset (compiled out at 0 ticks, as every release is). An idle core's next tick is 64 periods away and the usual period returns before the core runs a thread. |
| `src/kernel/thread.c` | [fogona-idle-tick.patch](../../../targets/moto-g-play-2024/fogona-idle-tick.patch) | switchToThread restores the usual tick period when it leaves the idle thread. |
| `src/object/interrupt.c` | [fogona-idle-tick.patch](../../../targets/moto-g-play-2024/fogona-idle-tick.patch) | handleInterrupt stretches the next tick when the core goes back to the idle thread. |

## Files added

| File | From | What it is |
| --- | --- | --- |
| `src/plat/fogona/config.cmake` | [config.cmake](../../../targets/moto-g-play-2024/config.cmake) | The fogona platform (Qualcomm SM6225): AArch64 on the Cortex-A53 profile with GICv3 and the 19.2 MHz ARM generic timer. Not an upstream platform. |
| `src/plat/fogona/board.dts` | [board.dts](../../../targets/moto-g-play-2024/board.dts) | The board's device tree: the kernel's RAM, the GIC, the timer and the RAM console. |
| `src/drivers/serial/violet-pstore.c` | [violet-pstore.c](../../../targets/moto-g-play-2024/violet-pstore.c) | The RAM console driver for a bench kernel with KernelPrinting; empty in this configuration. It only stores characters. |
| `include/fogona_reset_trace.h` | [reset_trace.h](../../../targets/moto-g-play-2024/reset_trace.h) | The layout of the RAM console and the reset trace after it, shared with the supervisor. |
| `include/fogona_timeout.h` | written by the build | How many ticks a timed trial kernel runs before it resets the phone. |
| `libsel4/sel4_plat_include/fogona/sel4/plat/api/constants.h` | upstream | A copy of upstream's imx8mm-evk constants. |
| `include/arch/arm/arch/object/ellis_timer.h` | [ellis_timer.h](../../../kernel/sel4/aarch64/ellis_timer.h) | ellisTimerAccess: CNTKCTL_EL1.EL0PTEN from the TCB's seL4_TCBFlag_ellisTimer (the EL0 physical timer, PPI 30; the kernel's tick is the virtual timer, PPI 27). |

## Build options

| Option | Value | Why |
| --- | --- | --- |
| `TRIPLE` | aarch64-none-elf | The clang target triple llvm.cmake uses. |
| `KernelPlatform` | fogona | The VioletOS board port; no upstream platform, so no upstream proof configuration. |
| `KernelSel4Arch` | aarch64 | 64-bit ARM kernel. |
| `KernelVerificationBuild` | OFF | Not a verification build. |
| `KernelDebugBuild` | OFF | No debug syscalls. |
| `KernelPrinting` | OFF | No kernel console: seL4_DebugPutChar does not exist, for any thread. |
| `KernelIsMCS` | OFF | As the default 32-bit kernel. |
| `KernelMaxNumNodes` | 8 | All eight cores of the SM6225 (--cores for a bench build with fewer). No multicore configuration is verified. |
| `KernelArmExportVCNTUser` | ON | User level reads the virtual counter. |
| `KernelArmExportPTMRUser` | OFF | Not exported to every user thread: the kernel does not switch the EL0 physical timer between threads, so any app could cancel or move another thread's wake-up. ellis-timer.patch instead enables it (CNTKCTL_EL1.EL0PTEN) only while a thread with seL4_TCBFlag_ellisTimer runs: the supervisor and its timekeeper. |
| `KernelArmHypervisorSupport` | OFF | The kernel runs at EL1. |
| `KernelRootCNodeSizeBits` | 16 | The supervisor's root CNode: its device windows and scanout are 4 KiB frames, beyond the default 4096 slots. |
| `KernelAllowSMCCalls` | ON | Upstream's SMC capability, as in the verified configuration. The supervisor holds the unbadged one; every copy it hands out is badged with one function number. |
| `KernelIRQReporting` | OFF | Reports of spurious interrupts need KernelPrinting. |
| `KernelColourPrinting` | OFF | Needs KernelPrinting. |

## Secure-monitor calls

Two functions contain an SMC instruction: `decodeARMSMCInvocation`, upstream's SMC capability, and `fogonaReset`, which a double fault ends in. The supervisor holds the only unbadged capability. A badged copy makes only the call its badge names, but the kernel does not look at that call's arguments, so a physical address in one is not checked here.
