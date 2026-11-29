// The Ellis kernel extension's secure-monitor stubs for the AArch64 handset
// kernel: platform/sel4/board/wifi/monitor.S in A64 (the same four MediaTek
// SiP calls with the same fixed arguments, as a 64-bit kernel makes them: the
// SMC64 function IDs (bit 30 set, MediaTek's MTK_SIP_SMC_AARCH_BIT; measured
// on the XT2163DL: the SMC32 IDs from an AArch64 caller return all ones), the
// arguments zero-extended in x1-x4; invoke.h and table.h decide which may be
// made), and moto_power_smc and moto_power_suspend for the power operations
// (wifi/power.h, power_invoke.h), with moto_power_resume, the core's way
// back from a suspend. Only the handset kernel
// assembles this (src/plat/ellis/config.cmake); QEMU's has C stubs that fail.
// The monitor preserves x19-x30 and sp (SMC Calling Convention); x0-x18 are
// the caller's to lose, as for any call.
.text

// MediaTek SiP EMIMPU_CONTROL call.
.global moto_emi_call
moto_emi_call:
    mov     w4, w3
    mov     w3, w2
    mov     w2, w1
    mov     w1, w0
    ldr     w0, =0xc200050b
    mov     w5, #0
    mov     w6, #0
    mov     w7, #0
    smc     #0
    ret

// mt-plat/mtk_secure_api.h: emi_mpu_smc_read(offset).
.global moto_emi_read_offset
moto_emi_read_offset:
    mov     w1, w0
    ldr     w0, =0xc2000261
    mov     w2, #0
    mov     w3, #0
    mov     w4, #0
    mov     w5, #0
    mov     w6, #0
    mov     w7, #0
    smc     #0
    ret

// Factory EMI MPU set-region interface, paired with the offset reader.
.global moto_emi_set_window
moto_emi_set_window:
    mov     w3, w2
    mov     w2, w1
    mov     w1, w0
    ldr     w0, =0xc2000262
    mov     w4, #0
    mov     w5, #0
    mov     w6, #0
    mov     w7, #0
    smc     #0
    ret

// MT6765 secure RNG returns four words. Only the fixed RNG command is issued.
.global moto_random_words
moto_random_words:
    stp     x19, x30, [sp, #-16]!
    mov     x19, x0
    ldr     w0, =0xc200026a
    ldr     w1, =0x74726e67
    mov     w2, #0
    mov     w3, #0
    mov     w4, #0
    mov     w5, #0
    mov     w6, #0
    mov     w7, #0
    smc     #0
    stp     w0, w1, [x19]
    stp     w2, w3, [x19, #8]
    ldp     x19, x30, [sp], #16
    ret
// The power operations (power_invoke.h): one call with the function ID and
// four arguments that wifi/power.h fixes, x0-x3 of the reply to out[4]
// (when out is not null). Only power_invoke.h calls it, with that table's
// values.
.global moto_power_smc
moto_power_smc:
    stp     x19, x30, [sp, #-16]!
    mov     x19, x5
    mov     w0, w0
    mov     w1, w1
    mov     w2, w2
    mov     w3, w3
    mov     w4, w4
    mov     w5, #0
    mov     w6, #0
    mov     w7, #0
    smc     #0
    cbz     x19, 1f
    stp     w0, w1, [x19]
    stp     w2, w3, [x19, #8]
1:  ldp     x19, x30, [sp], #16
    ret
// Suspend to RAM (power_invoke.h): moto_power_suspend(w0 PSCI function,
// w1 CPU_SUSPEND's power state, x2 the context (kernel virtual), x3 its
// physical address, x4 moto_power_resume's physical address). The context
// (words; power_invoke.h ELLIS_CTX_*): 0-11 x19-x30, 12 sp, 13-34 the system
// registers below, 35 resumed, 36 moto_power_resume_el1's virtual address,
// 37 the context's own, 40-103 q0-q31, 104 ICC_AP1R0_EL1. It is cleaned to
// memory, since the resume entry reads it with the MMU off. If the monitor
// returns, x0 is its answer (no power-down happened); after a resume this
// returns 0. With PSCI CPU_OFF (a core parked for a sleep, power_invoke.h)
// the core comes back through CPU_ON at moto_power_resume_core.
.arch armv8-a+fp+simd  // the kernel builds with -mgeneral-regs-only; these save and restore the FP/SIMD registers
.global moto_power_suspend
moto_power_suspend:
    stp     x19, x20, [x2, #0]
    stp     x21, x22, [x2, #16]
    stp     x23, x24, [x2, #32]
    stp     x25, x26, [x2, #48]
    stp     x27, x28, [x2, #64]
    stp     x29, x30, [x2, #80]
    mov     x9, sp
    str     x9, [x2, #96]
    mrs     x9, sctlr_el1
    str     x9, [x2, #104]
    mrs     x9, ttbr0_el1
    str     x9, [x2, #112]
    mrs     x9, ttbr1_el1
    str     x9, [x2, #120]
    mrs     x9, tcr_el1
    str     x9, [x2, #128]
    mrs     x9, mair_el1
    str     x9, [x2, #136]
    mrs     x9, amair_el1
    str     x9, [x2, #144]
    mrs     x9, vbar_el1
    str     x9, [x2, #152]
    mrs     x9, contextidr_el1
    str     x9, [x2, #160]
    mrs     x9, tpidr_el1
    str     x9, [x2, #168]
    mrs     x9, tpidr_el0
    str     x9, [x2, #176]
    mrs     x9, tpidrro_el0
    str     x9, [x2, #184]
    mrs     x9, sp_el0
    str     x9, [x2, #192]
    mrs     x9, cpacr_el1
    str     x9, [x2, #200]
    mrs     x9, cntkctl_el1
    str     x9, [x2, #208]
    mrs     x9, mdscr_el1
    str     x9, [x2, #216]
    mrs     x9, S3_0_C12_C12_5      // ICC_SRE_EL1
    str     x9, [x2, #224]
    mrs     x9, S3_0_C4_C6_0        // ICC_PMR_EL1
    str     x9, [x2, #232]
    mrs     x9, S3_0_C12_C12_3      // ICC_BPR1_EL1
    str     x9, [x2, #240]
    mrs     x9, S3_0_C12_C12_4      // ICC_CTLR_EL1
    str     x9, [x2, #248]
    mrs     x9, S3_0_C12_C12_7      // ICC_IGRPEN1_EL1
    str     x9, [x2, #256]
    mrs     x9, S3_0_C12_C9_0       // ICC_AP1R0_EL1: a parked core is mid-interrupt (word 104)
    str     x9, [x2, #832]
    // The FP/SIMD registers, with EL1's access to them on for the copy.
    mrs     x10, cpacr_el1
    orr     x11, x10, #(3 << 20)
    msr     cpacr_el1, x11
    isb
    mrs     x9, fpcr
    str     x9, [x2, #264]
    mrs     x9, fpsr
    str     x9, [x2, #272]
    add     x9, x2, #320
    stp     q0, q1, [x9, #0]
    stp     q2, q3, [x9, #32]
    stp     q4, q5, [x9, #64]
    stp     q6, q7, [x9, #96]
    stp     q8, q9, [x9, #128]
    stp     q10, q11, [x9, #160]
    stp     q12, q13, [x9, #192]
    stp     q14, q15, [x9, #224]
    stp     q16, q17, [x9, #256]
    stp     q18, q19, [x9, #288]
    stp     q20, q21, [x9, #320]
    stp     q22, q23, [x9, #352]
    stp     q24, q25, [x9, #384]
    stp     q26, q27, [x9, #416]
    stp     q28, q29, [x9, #448]
    stp     q30, q31, [x9, #480]
    msr     cpacr_el1, x10
    isb
    // To memory: the resume entry reads it with the MMU and caches off.
    mov     x9, x2
    add     x10, x2, #896
1:  dc      civac, x9
    add     x9, x9, #64
    cmp     x9, x10
    b.lo    1b
    dsb     sy
    // CPU_OFF, CPU_SUSPEND(state, entry, context) or SYSTEM_SUSPEND(entry, context).
    mov     w0, w0
    ldr     w9, =0x84000002         // PSCI CPU_OFF: quiet the GIC CPU interface first
    cmp     w0, w9
    b.ne    4f
    mov     x19, x2                 // preserved by SMC; [x19, #0] holds original x19
    msr     S3_0_C12_C12_7, xzr     // ICC_IGRPEN1_EL1 = 0
    msr     S3_0_C12_C9_0, xzr      // ICC_AP1R0_EL1 = 0
    isb
    mov     w1, #0x00010000         // PSCI_POWER_STATE_TYPE_POWER_DOWN << 16 (as Linux cpu_psci_cpu_die)
    mov     x2, #0
    mov     x3, #0
    mov     x4, #0
    mov     x5, #0
    mov     x6, #0
    mov     x7, #0
    smc     #0
    // Only reached if CPU_OFF was refused: restore the GIC CPU interface and x19.
    ldr     x9, [x19, #832]
    msr     S3_0_C12_C9_0, x9
    ldr     x9, [x19, #256]
    msr     S3_0_C12_C12_7, x9
    isb
    ldr     x19, [x19, #0]
    ret
4:  ldr     w9, =0xc400000e
    cmp     w0, w9
    b.eq    2f
    mov     w1, w1
    mov     x2, x4
    // x3: the context's physical address, already there
    b       3f
2:  mov     x1, x4
    mov     x2, x3
    mov     x3, #0
3:  mov     x4, #0
    mov     x5, #0
    mov     x6, #0
    mov     x7, #0
    smc     #0
    ret

// The monitor's resume entry for the core: physical, MMU off, x0 the
// context's physical address, at EL2 (the XT2163DL's monitor enters a core
// at EL2, as for CPU_ON). EL2 as the loader leaves it for EL1, then EL1's
// MMU with the kernel's own registers, from EL2, and an eret to EL1 at the
// kernel's virtual address. Entered at EL1 it cannot turn its MMU on here
// and waits for the watchdog.
// A parked core's way back (PSCI CPU_ON with its context as the context
// ID): the same, without the breadcrumbs, which are the sleeping core's.
.global moto_power_resume_core
moto_power_resume_core:
    msr     daifset, #0xf
    mov     x20, x0
    mov     x21, #0
    b       7f
.global moto_power_resume
moto_power_resume:
    msr     daifset, #0xf
    mov     x20, x0
    mov     x21, #1
    // Breadcrumbs (bring-up): 0x43fffa00, the loader's last page, which
    // survives a watchdog reset and Power reads (`power spm 14`): word 1 the
    // step, word 2 the level entered at, word 3 x0.
    ldr     x10, =0x43fffa00
    mov     w11, #2
    str     w11, [x10, #4]
    mrs     x11, CurrentEL
    str     w11, [x10, #8]
    str     w20, [x10, #12]
    dc      civac, x10
    dsb     sy
    ldr     w9, [x10, #16]          // bring-up: reset here (0x43fffa10 = 2)
    cmp     w9, #2
    b.eq    8f
7:  mrs     x9, CurrentEL
    lsr     x9, x9, #2
    cmp     x9, #2
    b.ne    9f
    mov     x9, #(1 << 31)          // HCR_EL2: EL1 is AArch64; no traps, no stage 2
    msr     hcr_el2, x9
    msr     vttbr_el2, xzr
    mov     x9, #3                  // CNTHCTL_EL2: EL1 physical counter and timer
    msr     cnthctl_el2, x9
    msr     cntvoff_el2, xzr
    mov     x9, #0x33ff             // CPTR_EL2: no FP/SIMD trap
    msr     cptr_el2, x9
    msr     hstr_el2, xzr
    mrs     x9, pmcr_el0
    ubfx    x9, x9, #11, #5
    msr     mdcr_el2, x9
    mrs     x9, midr_el1
    msr     vpidr_el2, x9
    mrs     x9, mpidr_el1
    msr     vmpidr_el2, x9
    mrs     x9, S3_4_C12_C9_5       // ICC_SRE_EL2: SRE, and EL1 may use the system registers
    orr     x9, x9, #1
    orr     x9, x9, #8
    msr     S3_4_C12_C9_5, x9
    isb
    msr     S3_4_C12_C11_0, xzr     // ICH_HCR_EL2
    tlbi    alle1
    ic      iallu
    dsb     sy
    isb
    ldr     x9, [x20, #136]
    msr     mair_el1, x9
    ldr     x9, [x20, #128]
    msr     tcr_el1, x9
    ldr     x9, [x20, #112]
    msr     ttbr0_el1, x9
    ldr     x9, [x20, #120]
    msr     ttbr1_el1, x9
    ldr     x9, [x20, #152]
    msr     vbar_el1, x9
    ldr     x9, [x20, #104]
    msr     sctlr_el1, x9
    mov     x9, #0x3c5              // EL1h, DAIF masked
    msr     spsr_el2, x9
    ldr     x9, [x20, #288]         // moto_power_resume_el1 (word 36)
    msr     elr_el2, x9
    ldr     x0, [x20, #296]         // the context, virtual (word 37)
    cbz     x21, 6f
    ldr     x10, =0x43fffa00
    mov     w11, #3
    str     w11, [x10, #4]
    dc      civac, x10
    dsb     sy
    ldr     w9, [x10, #16]          // bring-up: reset here (0x43fffa10 = 3)
    cmp     w9, #3
    b.eq    8f
6:  isb
    eret
8:  ldr     x10, =0x10007014        // TOPRGU SWRST
    mov     w11, #0x1209
    str     w11, [x10]
    dsb     sy
9:  wfe
    b       9b

// EL1, MMU on, x0 the context (virtual): the rest, then back into
// moto_power_suspend's caller.
.global moto_power_resume_el1
moto_power_resume_el1:
    ldr     x9, [x0, #160]
    msr     contextidr_el1, x9
    ldr     x9, [x0, #168]
    msr     tpidr_el1, x9
    ldr     x9, [x0, #176]
    msr     tpidr_el0, x9
    ldr     x9, [x0, #184]
    msr     tpidrro_el0, x9
    ldr     x9, [x0, #192]
    msr     sp_el0, x9
    ldr     x9, [x0, #208]
    msr     cntkctl_el1, x9
    ldr     x9, [x0, #216]
    msr     mdscr_el1, x9
    ldr     x9, [x0, #144]
    msr     amair_el1, x9
    ldr     x9, [x0, #224]
    msr     S3_0_C12_C12_5, x9      // ICC_SRE_EL1
    isb
    ldr     x9, [x0, #232]
    msr     S3_0_C4_C6_0, x9        // ICC_PMR_EL1
    ldr     x9, [x0, #240]
    msr     S3_0_C12_C12_3, x9      // ICC_BPR1_EL1
    ldr     x9, [x0, #248]
    msr     S3_0_C12_C12_4, x9      // ICC_CTLR_EL1
    ldr     x9, [x0, #832]
    msr     S3_0_C12_C9_0, x9       // ICC_AP1R0_EL1
    ldr     x9, [x0, #256]
    msr     S3_0_C12_C12_7, x9      // ICC_IGRPEN1_EL1
    isb
    mrs     x10, cpacr_el1
    orr     x10, x10, #(3 << 20)
    msr     cpacr_el1, x10
    isb
    ldr     x9, [x0, #264]
    msr     fpcr, x9
    ldr     x9, [x0, #272]
    msr     fpsr, x9
    add     x9, x0, #320
    ldp     q0, q1, [x9, #0]
    ldp     q2, q3, [x9, #32]
    ldp     q4, q5, [x9, #64]
    ldp     q6, q7, [x9, #96]
    ldp     q8, q9, [x9, #128]
    ldp     q10, q11, [x9, #160]
    ldp     q12, q13, [x9, #192]
    ldp     q14, q15, [x9, #224]
    ldp     q16, q17, [x9, #256]
    ldp     q18, q19, [x9, #288]
    ldp     q20, q21, [x9, #320]
    ldp     q22, q23, [x9, #352]
    ldp     q24, q25, [x9, #384]
    ldp     q26, q27, [x9, #416]
    ldp     q28, q29, [x9, #448]
    ldp     q30, q31, [x9, #480]
    ldr     x9, [x0, #200]
    msr     cpacr_el1, x9
    isb
    mov     x9, #1
    str     x9, [x0, #280]          // resumed (word 35)
    ldr     x9, [x0, #304]          // the breadcrumbs' kernel address (word 38)
    mov     w10, #4
    str     w10, [x9, #4]
    ldp     x19, x20, [x0, #0]
    ldp     x21, x22, [x0, #16]
    ldp     x23, x24, [x0, #32]
    ldp     x25, x26, [x0, #48]
    ldp     x27, x28, [x0, #64]
    ldp     x29, x30, [x0, #80]
    ldr     x9, [x0, #96]
    mov     sp, x9
    mov     x0, #0
    ret
.ltorg
