// VioletOS AArch64 loader for Moto G Play 2024 (fogona).
// Entered from Qualcomm UEFI ABL at EL1, MMU/D-cache off, x0 = live FDT.
    .section .text.head, "ax"
    .globl _start
_start:
    b       entry
    .long   0
    .quad   0                       // text_offset
    .quad   _image_end - _start     // image_size
    .quad   0xa                     // LE, 4K pages, place anywhere
    .quad   0, 0, 0
    .ascii  "ARM\x64"
    .long   0

    .global fogona_image_stamp
fogona_image_stamp:
    .ascii "FGIMAGE1"
    .space 32

entry:
    msr     daifset, #0xf
    mov     x19, x0                 // FDT
    mrs     x20, cntpct_el0
    adrp    x1, _bss_start
    add     x1, x1, :lo12:_bss_start
    adrp    x2, _bss_end
    add     x2, x2, :lo12:_bss_end
0:  cmp     x1, x2
    b.hs    0f
    str     xzr, [x1], #8
    b       0b
0:
    adrp    x1, _stack_top
    add     x1, x1, :lo12:_stack_top
    mov     sp, x1
    adr     x1, vectors
    mrs     x2, CurrentEL
    cmp     x2, #(2 << 2)
    b.ne    1f
    msr     vbar_el2, x1
    b       2f
1:  msr     vbar_el1, x1
2:  isb
    mov     x0, x19
    mov     x1, x20
    adrp    x2, _start
    add     x2, x2, :lo12:_start
    adrp    x3, _image_end
    add     x3, x3, :lo12:_image_end
    bl      loader_main

fault:
    mrs     x1, CurrentEL
    lsr     x1, x1, #2
    cmp     x1, #2
    b.ne    3f
    mrs     x2, esr_el2
    mrs     x3, elr_el2
    mrs     x4, far_el2
    b       4f
3:  mrs     x2, esr_el1
    mrs     x3, elr_el1
    mrs     x4, far_el1
4:  adrp    x5, _stack_top
    add     x5, x5, :lo12:_stack_top
    mov     sp, x5
    bl      loader_fault
5:  wfe
    b       5b

    .balign 2048
vectors:
    .rept   16
    b       fault
    .balign 128
    .endr

    .globl drop_to_el1
drop_to_el1:
    mrs     x2, CurrentEL
    cmp     x2, #(2 << 2)
    b.ne    6f
    mov     x2, #(1 << 31)
    msr     hcr_el2, x2
    mov     x2, #3
    msr     cnthctl_el2, x2
    msr     cntvoff_el2, xzr
    mov     x2, #0x33ff
    msr     cptr_el2, x2
    msr     hstr_el2, xzr
    msr     vttbr_el2, xzr
    mrs     x2, S3_4_C12_C9_5
    orr     x2, x2, #0xf
    msr     S3_4_C12_C9_5, x2
    isb
    ldr     x2, =0x30d00800
    msr     sctlr_el1, x2
    mov     x2, sp
    msr     sp_el1, x2
    adr     x2, vectors
    msr     vbar_el1, x2
    mov     x2, #0x3c5
    msr     spsr_el2, x2
    msr     elr_el2, x0
    mov     x0, x1
    isb
    eret
6:  mov     x2, x0
    mov     x0, x1
    br      x2

    .globl enter_kernel
enter_kernel:
    msr     cntp_ctl_el0, xzr
    msr     tpidr_el1, xzr
    dsb     sy
    ic      iallu
    dsb     sy
    isb
    br      x6

    .globl psci_cpu_on
psci_cpu_on:
    // x0 = target_mpidr, x1 = entry_pa, x2 = context_id -> PSCI_CPU_ON (SMC64)
    mov     x3, x2
    mov     x2, x1
    mov     x1, x0
    ldr     x0, =0xc4000003
    dsb     sy
    smc     #0
    ret

    .globl secondary_entry
secondary_entry:
    // Entered via PSCI CPU_ON at EL1 (or defensively EL2) with MMU/caches off,
    // x0 = linear logical core ID (1..VIOLET_CORES-1). No stack used.
    msr     daifset, #0xf
    and     x19, x0, #7
    adrp    x20, fg_smp_boot
    add     x20, x20, :lo12:fg_smp_boot
    add     x21, x20, #0x80         // &fg_smp_boot.cpus[0]
    add     x21, x21, x19, lsl #6   // &fg_smp_boot.cpus[id] (64B stride)

    // Record hardware identity before enabling MMU (direct write to RAM).
    mrs     x9, CurrentEL
    lsr     x9, x9, #2
    str     x9, [x21, #0x08]        // cpus[id].el
    mrs     x10, mpidr_el1
    str     x10, [x21, #0x10]       // cpus[id].mpidr
    mrs     x11, midr_el1
    str     x11, [x21, #0x18]       // cpus[id].midr
    dsb     sy

    // Load shared MMU parameters prepared by core 0.
    ldr     x12, [x20, #0x00]       // mair
    ldr     x13, [x20, #0x08]       // tcr
    ldr     x14, [x20, #0x10]       // ttbr0 (lo_l0)
    ldr     x15, [x20, #0x18]       // ttbr1 (hi_l0)

    cmp     x9, #2
    b.ne    sec_el1

    // Defensive EL2->EL1 drop with EL1 MMU enabled prior to eret.
    mov     x9, #(1 << 31)          // HCR_EL2: EL1 is AArch64
    msr     hcr_el2, x9
    msr     vttbr_el2, xzr
    mov     x9, #3                  // CNTHCTL_EL2: EL1 physical counter/timer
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
    mrs     x9, id_aa64pfr0_el1
    ubfx    x9, x9, #24, #4
    cbz     x9, 7f
    mrs     x9, S3_4_C12_C9_5       // ICC_SRE_EL2
    orr     x9, x9, #0xf
    msr     S3_4_C12_C9_5, x9
    isb
    msr     S3_4_C12_C11_0, xzr     // ICH_HCR_EL2
7:
    tlbi    alle1
    ic      iallu
    dsb     sy
    isb
    msr     mair_el1, x12
    msr     tcr_el1, x13
    msr     ttbr0_el1, x14
    msr     ttbr1_el1, x15
    ldr     x9, =0x30d01805         // SCTLR_EL1: M | C | I | RES1
    msr     sctlr_el1, x9
    mov     x9, #0x3c5              // EL1h, DAIF masked
    msr     spsr_el2, x9
    adr     x9, sec_mmu_on
    msr     elr_el2, x9
    isb
    eret

sec_el1:
    msr     mair_el1, x12
    msr     tcr_el1, x13
    msr     ttbr0_el1, x14
    msr     ttbr1_el1, x15
    isb
    tlbi    vmalle1
    dsb     sy
    ic      iallu
    dsb     sy
    isb
    mrs     x9, sctlr_el1
    bic     x9, x9, #(1 << 19)      // clear WXN
    bic     x9, x9, #(1 << 25)      // clear EE
    orr     x9, x9, #(1 << 0)       // M: MMU on
    orr     x9, x9, #(1 << 2)       // C: D-cache on
    orr     x9, x9, #(1 << 12)      // I: I-cache on
    msr     sctlr_el1, x9
    isb

sec_mmu_on:
    // MMU + caches are ON. Publish ready=1 and clean+invalidate to PoC for core 0.
    mov     x9, #1
    str     x9, [x21, #0x00]        // cpus[id].ready = 1
    dc      civac, x21
    dsb     sy

    // seL4 AArch64 SMP contract: tpidr_el1 holds linear logical core ID (0..N-1).
    msr     cntp_ctl_el0, xzr
    msr     tpidr_el1, x19
    isb

    ldr     x0, [x20, #0x28]        // ui_p
    ldr     x1, [x20, #0x30]        // ui_end
    ldr     x2, [x20, #0x38]        // pv_off
    ldr     x3, [x20, #0x40]        // ui_entry
    mov     x4, #0
    mov     x5, #0
    ldr     x6, [x20, #0x20]        // k_entry
    br      x6

    .globl read_counter
read_counter:
    isb
    mrs     x0, cntpct_el0
    ret

    .globl read_cntfrq
read_cntfrq:
    mrs     x0, cntfrq_el0
    ret

    .globl current_el
current_el:
    mrs     x0, CurrentEL
    lsr     x0, x0, #2
    ret

    .globl psci_reset
psci_reset:
    dsb     sy
    ldr     x0, =0x84000009
    smc     #0
    ret
