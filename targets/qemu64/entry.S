// The qemu64 entry stub. QEMU starts the CPU here at EL1 with the MMU off;
// the AArch64 kernel expects to be entered at its virtual address with the
// MMU on and its image mapped (upstream boots through seL4's elfloader, which
// VioletOS does not use). The boot page tables follow this code in the image
// (image.py builds them): an identity map of the first 4 GiB for this stub,
// and the kernel's window. The kernel replaces both with its own tables.
//
// In the system image (stack.py) the stub then runs the verified-boot check
// (verify.c, VERIFY_ENTRY) and stops if it refuses.
//
// On entry to the kernel: x0, x1 the bootstrap task image's physical range,
// x2 its physical minus virtual offset, x3 its entry point, x4 and x5 the
// device tree (none is passed).
// The boot page tables, memory attributes by index as the kernel's page
// tables use them (0 device nGnRnE, 1 device nGnRE, 2 device GRE, 3 normal
// uncached, 4 normal, 5 normal write-through), 48-bit addresses in both
// halves, 4 KiB granule, cached inner-shareable table walks, 16-bit ASIDs,
// the physical address size the CPU reports; then MMU and caches on. Every
// core runs it (the secondaries below too).
.macro boot_mmu
    ldr     x9, =0x0000aaff440c0400
    msr     mair_el1, x9
    ldr     x9, =((16) | (1 << 8) | (1 << 10) | (3 << 12) | (16 << 16) | (1 << 24) | (1 << 26) | (3 << 28) | (2 << 30) | (1 << 36))
    mrs     x10, id_aa64mmfr0_el1
    bfi     x9, x10, #32, #3
    msr     tcr_el1, x9
    ldr     x9, =TABLE_LOWER
    msr     ttbr0_el1, x9
    ldr     x9, =TABLE_UPPER
    msr     ttbr1_el1, x9
    isb
    tlbi    vmalle1
    dsb     sy
    isb
    mrs     x9, sctlr_el1
    orr     x9, x9, #(1 << 0)       // MMU
    orr     x9, x9, #(1 << 2)       // data cache
    orr     x9, x9, #(1 << 12)      // instruction cache
    msr     sctlr_el1, x9
    isb
.endm

.section .text
.global _start
_start:
    msr     daifset, #0xf
    mrs     x9, CurrentEL
    cmp     x9, #(1 << 2)
    b.ne    stop                    // only EL1: the kernel is not built as a hypervisor
    // As the handset's firmware does: every private interrupt of this core
    // is non-secure Group 1, so the kernel's timer interrupt is delivered.
    ldr     x9, =GICR_IGROUPR0
    mov     w10, #0xffffffff
    str     w10, [x9]
    // And every SPI (INTID 32..32*(ITLinesNumber+1)-1) is non-secure Group 1
    // (seL4 skips GICD_IGROUPRn on CONFIG_PLAT_ELLIS because handset TZ does
    // it; QEMU resets SPIs to Group 0 unless the stub sets them here).
    ldr     x9, =GICD_BASE
    ldr     w10, [x9, #0x0004]      // GICD_TYPER
    and     w10, w10, #0x1f         // ITLinesNumber (max GICD_IGROUPR index)
    add     x9, x9, #0x0080         // GICD_IGROUPR0
    mov     w11, #0xffffffff
    mov     w12, #1
2:  cmp     w12, w10
    b.gt    3f
    str     w11, [x9, x12, lsl #2]
    add     w12, w12, #1
    b       2b
3:  dsb     sy
    boot_mmu
#ifdef VERIFY_ENTRY
    // Verified boot (verify.c, the system image only): the kernel and the
    // root task, where stage.S put them, against the signed boot manifest.
    // Refused, nothing starts. The check's Rust may use FP/SIMD registers.
    mov     x9, #(3 << 20)          // CPACR_EL1.FPEN: no FP/SIMD trap at EL1
    msr     cpacr_el1, x9
    isb
    ldr     x9, =VERIFY_STACK
    mov     sp, x9
    ldr     x9, =VERIFY_ENTRY
    blr     x9
    msr     cpacr_el1, xzr          // as it was: the kernel sets its own
    isb
    cbz     x0, stop
#endif
#if CORES > 1
    // SMP: cores 1 to CORES-1 with PSCI CPU_ON, QEMU's own (by HVC: this
    // machine has no EL2 or EL3). QEMU virt numbers its cores in MPIDR's
    // Aff0. Each starts at `secondary` with its number, which is the
    // kernel's logical core ID; the kernel holds it until this core is ready.
    mov     x19, #1
1:  ldr     x0, =0xc4000003         // CPU_ON (SMC64)
    mov     x1, x19
    adr     x2, secondary
    mov     x3, x19
    hvc     #0
    add     x19, x19, #1
    cmp     x19, #CORES
    b.lt    1b
#endif
    msr     tpidr_el1, xzr          // this core is the kernel's core 0
    b       enter

#if CORES > 1
// A secondary core: EL1, MMU off, x0 its number. Its private interrupts in
// nonsecure Group 1 (its redistributor's SGI frame, 128 KiB apart), the boot
// page tables, then the kernel entry with the boot core's arguments.
secondary:
    msr     daifset, #0xf
    mov     x19, x0
    ldr     x9, =GICR_IGROUPR0
    add     x9, x9, x19, lsl #17
    mov     w10, #0xffffffff
    str     w10, [x9]
    boot_mmu
    msr     tpidr_el1, x19
#endif
enter:
    ldr     x0, =ROOT_PA_START
    ldr     x1, =ROOT_PA_END
    ldr     x2, =ROOT_PV_OFFSET
    ldr     x3, =ROOT_ENTRY
    mov     x4, #0
    mov     x5, #0
    ldr     x9, =KERNEL_ENTRY
    br      x9
stop:
    wfi
    b       stop
.ltorg
