// The XT2163DL loader's AArch64 entry (loader.S is the AArch32 one; the C,
// loader.c, is shared). MediaTek LK starts the kernel of a boot image whose
// command line says bootopt=...,64N2 in AArch64, at EL2, with the MMU off,
// x0 the device tree, and the Image (decompressed from Image.gz) at the
// boot header's kernel_addr, 0x40080000 (targets/moto-g-pure/README.md,
// "AArch64 boot path"). This file:
//
// - carries the arm64 Image header LK's 64-bit path expects;
// - moves the image to its link address if LK put it anywhere else;
// - drops from EL2 to EL1 (the kernel is built for EL1: kernel/sel4/aarch64),
//   giving EL1 the timer, the GIC system registers and FP/SIMD, as loader.S
//   does from HYP to SVC;
// - routes every exception to a TOPRGU reset, so a fault ends the try in
//   seconds instead of the watchdog's half minute;
// - runs loader.c's prepare(x0) at EL1, MMU and data cache off, I-cache on;
// - and holds the trampoline prepare() copies to 0x43000000 and jumps to: it
//   moves the kernel into place, invalidates the caches, turns the MMU on
//   with the boot page tables (targets/qemu64/image.py boot_tables, the
//   same as qemu64's entry.S) and enters seL4 at its virtual entry with the
//   arguments seL4's elfloader would pass;
// - with VIOLET_CORES above 1 (the handset's eight), starts the other cores
//   (both MT6762 clusters) with PSCI CPU_ON from the trampoline, each
//   dropping to EL1 with its MMU already on and entering the kernel there;
// - with VIOLET_PROBE_SMP (a probe image), starts them into a probe entry
//   instead, which records how far each variant of the drop gets.
.section .head,"ax"
.global _start
_start:
    b       start                   // code0
    .long   0                       // code1
    .quad   0                       // text_offset
    .quad   image_size              // image_size
    .quad   0xa                     // flags: little endian, 4 KiB pages, placement independent
    .quad   0, 0, 0
    .ascii  "ARM\x64"               // magic, at 0x38
    .long   0
start:
    msr     daifset, #0xf
    mov     x19, x0                 // the device tree
    mrs     x20, CurrentEL
    adr     x1, _start
    ldr     x2, =_start
    cmp     x1, x2
    b.eq    placed
    // Somewhere else: move the image to its link address (either direction)
    // and continue there. Position independent until the jump.
    ldr     x3, =image_size
    cmp     x2, x1
    b.hi    backward
1:  ldr     x4, [x1], #8
    str     x4, [x2], #8
    subs    x3, x3, #8
    b.gt    1b
    b       moved
backward:
    add     x1, x1, x3
    add     x2, x2, x3
1:  ldr     x4, [x1, #-8]!
    str     x4, [x2, #-8]!
    subs    x3, x3, #8
    b.gt    1b
moved:
    dsb     sy
    ic      iallu
    dsb     sy
    isb
    ldr     x9, =placed
    br      x9
placed:
    lsr     x9, x20, #2
    cmp     x9, #1
    b.eq    el1
    cmp     x9, #2
    b.ne    halt
    adr     x1, vectors
    msr     vbar_el2, x1
    mov     x1, #(1 << 31)          // HCR_EL2: EL1 is AArch64; no traps, no stage 2
    msr     hcr_el2, x1
    msr     vttbr_el2, xzr
    mov     x1, #3                  // CNTHCTL_EL2: EL1 physical counter and timer
    msr     cnthctl_el2, x1
    msr     cntvoff_el2, xzr        // the virtual counter (the kernel's timer) is the physical one
    mov     x1, #0x33ff             // CPTR_EL2: no FP/SIMD trap
    msr     cptr_el2, x1
    mrs     x1, pmcr_el0            // MDCR_EL2: every counter to EL1, no debug traps
    ubfx    x1, x1, #11, #5
    msr     mdcr_el2, x1
    mrs     x1, midr_el1            // EL1 reads the real identity
    msr     vpidr_el2, x1
    mrs     x1, mpidr_el1
    msr     vmpidr_el2, x1
    mrs     x1, id_aa64pfr0_el1     // GICv3 system registers for EL1 (loader.S: ICC_HSRE |= 9)
    ubfx    x1, x1, #24, #4
    cbz     x1, 1f
    mrs     x1, S3_4_C12_C9_5       // ICC_SRE_EL2
    orr     x1, x1, #1              // SRE
    orr     x1, x1, #8              // Enable (lower levels may use the system registers)
    msr     S3_4_C12_C9_5, x1
    isb
    msr     S3_4_C12_C11_0, xzr     // ICH_HCR_EL2: no virtual interface
1:  ldr     x1, =0x30d00800         // SCTLR_EL1: MMU, caches off
    msr     sctlr_el1, x1
    mov     x1, #0x3c5              // EL1h, DAIF masked
    msr     spsr_el2, x1
    adr     x1, el1
    msr     elr_el2, x1
    isb
    eret
el1:
    adr     x1, vectors
    msr     vbar_el1, x1
    ic      iallu
    dsb     sy
    isb
    ldr     x1, =0x30d01800         // SCTLR_EL1: MMU and data cache off, instruction cache on
    msr     sctlr_el1, x1
    mov     x1, #(3 << 20)          // CPACR_EL1: FP/SIMD (the loader's Rust uses it)
    msr     cpacr_el1, x1
    isb
    ldr     x1, =stack_end
    mov     sp, x1
    adr     x1, entry_el
    str     w20, [x1]
    mov     x0, x19
    bl      prepare
halt:
    wfe
    b       halt

// Any exception: a TOPRGU software reset (the try ends now).
fault:
    ldr     x1, =0x10007000
    mov     w2, #0x1209
    str     w2, [x1, #0x14]
    dsb     sy
    b       fault
.ltorg
.balign 4
.global entry_el
entry_el: .long 0

.balign 2048
vectors:
    .rept   16
    b       fault
    .balign 128
    .endr

// Executed from 0x43000000, MMU off: everything it uses travels with it.
.balign 16
.global trampoline64, trampoline64_end
trampoline64:
    ldr     x0, =KERNEL_STAGE
    ldr     x1, =KERNEL_PA
    ldr     x2, =KERNEL_FILE
1:  ldr     x3, [x0], #8
    str     x3, [x1], #8
    subs    x2, x2, #8
    b.gt    1b
    ldr     x2, =(KERNEL_SPAN - KERNEL_FILE)
2:  cbz     x2, 3f
    str     xzr, [x1], #8
    sub     x2, x2, #8
    b       2b
3:  dsb     sy
    // Invalidate (not clean) the data and unified caches by set and way:
    // everything since LK handed over was written with the cache off, so
    // a line still held from before must not come back over it.
    mrs     x0, clidr_el1
    and     x3, x0, #0x07000000
    lsr     x3, x3, #23             // level of coherence * 2
    cbz     x3, 9f
    mov     x10, #0                 // level * 2
4:  add     x2, x10, x10, lsr #1
    lsr     x1, x0, x2
    and     x1, x1, #7              // this level's cache type
    cmp     x1, #2
    b.lt    8f                      // no data cache here
    msr     csselr_el1, x10
    isb
    mrs     x1, ccsidr_el1
    and     x2, x1, #7
    add     x2, x2, #4              // log2(line bytes)
    mov     x4, #0x3ff
    and     x4, x4, x1, lsr #3      // ways - 1
    clz     w5, w4                  // way shift
    mov     x7, #0x7fff
    and     x7, x7, x1, lsr #13     // sets - 1
5:  mov     x9, x4
6:  lsl     x6, x9, x5
    orr     x11, x10, x6
    lsl     x6, x7, x2
    orr     x11, x11, x6
    dc      isw, x11
    subs    x9, x9, #1
    b.ge    6b
    subs    x7, x7, #1
    b.ge    5b
8:  add     x10, x10, #2
    cmp     x3, x10
    b.gt    4b
9:  msr     csselr_el1, xzr
    dsb     sy
    ic      iallu
    tlbi    vmalle1
    dsb     sy
    isb
// SMP notes (USB requests 0x5b and 0x5c, through supervisor.c): sixteen
// blocks of eight words at 0x43fffc00, word n of each block core n's. The
// boot core writes the first cache line (the CPU_ON answers; a probe's
// N_SEEN) and word 0 of N_TIME, with its data cache off; the secondaries
// write the rest. A secondary at EL2 (MMU off) writes straight to memory;
// one at EL1 (MMU on) writes through its cache and cleans each line at
// once. Those lines are shared: a secondary's non-cacheable step written in
// the few instructions between another core's cached store to the same
// line and its clean is rolled back by that clean. The cached marks (step 7,
// UP) are coherent and cannot be lost; an EL2 step can, so a core that
// stops at EL2 may show an earlier step than the one it reached.
#define SMP_NOTES 0x43fffc00
#define N_CPU_ON  0x000             // the PSCI CPU_ON answer (0 is success)
#define N_SEEN    0x020             // probe: its step as the boot core saw it (word 0: ticks waited)
#define N_UP      0x040             // "UP" once at EL1, "MM" once a probe's MMU is on
#define N_STEP    0x060             // how far its entry got
#define N_EXC     0x080             // probe: its first exception, packed
#define N_ESR     0x0a0             // probe: the exception's syndrome
#define N_ELR     0x0c0             // probe: its return address
#define N_FAR     0x0e0             // probe: its fault address
#define N_HPFAR   0x100             // probe: an EL2 exception's IPA (HPFAR_EL2)
#define N_SPSR    0x120             // probe: the exception's saved PSTATE
#define N_SCTLR2  0x140             // probe: SCTLR_EL2 as the monitor left it
#define N_HCR2    0x160             // probe: HCR_EL2 as the monitor left it
#define N_STATE   0x180             // probe: entries, EL, SPSel and DAIF at entry, EL after the eret
#define N_ACTLR2  0x1a0             // probe: ACTLR_EL2 as the monitor left it
#define N_TIME    0x1c0             // probe: the counter at entry (word 0: at the first CPU_ON)
#define N_GICR    0x1e0             // probe: GICR_TYPER[63:32] of redistributor frame n, read at EL1
#if defined(VIOLET_PROBE_SMP)
#define START_CORES VIOLET_PROBE_SMP
#define SECONDARY_ENTRY probe64
#else
#define START_CORES VIOLET_CORES
#define SECONDARY_ENTRY secondary64
#endif
#if START_CORES > 1
    // SMP: the other cores, with PSCI CPU_ON through the secure monitor LK
    // leaves (MediaTek's ATF powers a core and its cluster on: Linux starts
    // the MT6762's cores the same way). Logical cores 1-3 are cluster 0's
    // MPIDR 0x1-0x3, 4-7 cluster 1's 0x100-0x103 (the factory device tree's
    // /cpus). Each enters `secondary64` below with its logical number, which
    // is the kernel's core ID; the kernel holds it until this core has
    // initialised. Before this core's MMU is on, so the notes go straight
    // to memory.
    ldr     x20, =SMP_NOTES
    // Every note cleared before any secondary runs.
    mov     x9, x20
    mov     x10, #0x200
19: str     xzr, [x9], #8
    subs    x10, x10, #8
    b.gt    19b
    mrs     x9, cntpct_el0
    str     w9, [x20, #N_TIME]
    dsb     sy
    mov     x19, #1
20: cmp     x19, #4
    b.lt    21f
    sub     x1, x19, #4
    orr     x1, x1, #0x100
    b       22f
21: mov     x1, x19
22: ldr     x0, =0xc4000003         // CPU_ON (SMC64)
    adr     x2, SECONDARY_ENTRY
    mov     x3, x19
    smc     #0
    // A monitor that knows no cluster 1 (QEMU's virt numbers eight cores
    // 0x0-0x7: targets/moto-g-pure/test_boot.py) refuses 0x100-0x103 with
    // INVALID_PARAMETERS: then the core's linear MPIDR.
    cmn     w0, #2
    b.ne    18f
    cmp     x19, #4
    b.lo    18f
    ldr     x0, =0xc4000003
    mov     x1, x19
    adr     x2, SECONDARY_ENTRY
    mov     x3, x19
    smc     #0
18: add     x9, x20, x19, lsl #2
    str     w0, [x9, #N_CPU_ON]
    add     x19, x19, #1
    cmp     x19, #START_CORES
    b.lt    20b
    dsb     sy
#ifndef VIOLET_PROBE_SMP
    // The kernel's boot core waits, with no limit, for every core it is
    // built for. Each marks "UP" (cleaned to memory) before it enters the
    // kernel; one that has not within a second (refused by the monitor,
    // stopped at EL2) ends the try now with a TOPRGU reset, as `fault`
    // does, instead of a kernel that waits until the watchdog. The counter
    // frequency is CNTFRQ_EL0, or the handset's 13 MHz if that is unset.
    mrs     x21, cntpct_el0
    mrs     x22, cntfrq_el0
    ldr     x9, =1000000
    cmp     x22, x9
    b.hs    28f
    ldr     x22, =13000000
28: mov     x19, #1
    ldr     w12, =0x5055            // "UP"
29: add     x10, x20, x19, lsl #2
    ldr     w11, [x10, #N_UP]
    cmp     w11, w12
    b.eq    17f
    mrs     x9, cntpct_el0
    sub     x9, x9, x21
    cmp     x9, x22
    b.lo    29b
    ldr     x1, =0x10007000
    mov     w2, #0x1209
16: str     w2, [x1, #0x14]
    dsb     sy
    b       16b
17: add     x19, x19, #1
    cmp     x19, #START_CORES
    b.lt    29b
#endif
#endif
#ifdef VIOLET_PROBE_SMP
    // Probe image: wait (at most half a second, the data cache still off,
    // so nothing here can be a stale line) for every core to reach a final
    // step, then record what this core saw.
    mrs     x21, cntpct_el0
    ldr     x22, =6500000
23: mrs     x9, cntpct_el0
    sub     x9, x9, x21
    cmp     x9, x22
    b.hs    25f
    mov     x19, #1
24: add     x10, x20, x19, lsl #2
    ldr     w11, [x10, #N_STEP]
    cmp     w11, #0x10
    b.lo    23b
    add     x19, x19, #1
    cmp     x19, #VIOLET_PROBE_SMP
    b.lt    24b
25: str     w9, [x20, #N_SEEN]
    mov     x19, #1
26: add     x10, x20, x19, lsl #2
    ldr     w11, [x10, #N_STEP]
    str     w11, [x10, #N_SEEN]
    add     x19, x19, #1
    cmp     x19, #VIOLET_PROBE_SMP
    b.lt    26b
    dsb     sy
#endif
    msr     tpidr_el1, xzr          // this core is the kernel's core 0
    // As targets/qemu64/entry.S: memory attributes, 48-bit halves with
    // 4 KiB granules, the boot page tables, then MMU and caches on.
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
    mrs     x9, sctlr_el1
    orr     x9, x9, #(1 << 0)
    orr     x9, x9, #(1 << 2)
    orr     x9, x9, #(1 << 12)
    msr     sctlr_el1, x9
    isb
    ldr     x0, =ROOT_PA_START
    ldr     x1, =ROOT_PA_END
    ldr     x2, =ROOT_PV_OFFSET
    ldr     x3, =ROOT_ENTRY
    mov     x4, #0
    mov     x5, #0
    ldr     x9, =KERNEL_ENTRY
    br      x9

.ltorg

// The boot page tables with the MMU and caches on, as the boot core does
// above (x9, x10 scratch).
.macro mmu_on
    ic      iallu
    tlbi    vmalle1
    dsb     sy
    isb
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
    mrs     x9, sctlr_el1
    orr     x9, x9, #(1 << 0)
    orr     x9, x9, #(1 << 2)
    orr     x9, x9, #(1 << 12)
    msr     sctlr_el1, x9
    isb
.endm

#if VIOLET_CORES > 1
// A secondary core as the firmware starts it: EL2 (or EL1), MMU and caches
// off, x0 its logical number. At EL2 it sets up EL1 as the boot core did
// (loader64.S `placed`) and also EL1's MMU, with the same boot page tables
// and the caches on, and only then drops to EL1: on the MT6762 a secondary
// whose eret enters EL1 with the MMU off never fetches its first
// instruction there, while one entered with the MMU on runs, and can even
// turn it off again (targets/moto-g-pure/README.md "SMP"). At EL1 it marks
// itself up ("UP", cleaned to memory) and enters the kernel with the boot
// core's arguments. Everything it uses is in the trampoline's copy.
secondary64:
    msr     daifset, #0xf
    mov     x19, x0
    ldr     x20, =SMP_NOTES
    and     x19, x19, #7
    add     x21, x20, x19, lsl #2
    mov     w12, #1
    str     w12, [x21, #N_STEP]
    dsb     sy
    mrs     x9, CurrentEL
    lsr     x9, x9, #2
    cmp     x9, #2
    b.ne    5f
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
    mrs     x9, id_aa64pfr0_el1     // GICv3 system registers for EL1
    ubfx    x9, x9, #24, #4
    cbz     x9, 6f
    mrs     x9, S3_4_C12_C9_5       // ICC_SRE_EL2
    orr     x9, x9, #1              // SRE
    orr     x9, x9, #8              // Enable (lower levels may use the system registers)
    msr     S3_4_C12_C9_5, x9
    isb
    msr     S3_4_C12_C11_0, xzr     // ICH_HCR_EL2
6:  mov     w12, #2
    str     w12, [x21, #N_STEP]
    dsb     sy
    // EL1's MMU, written from EL2: the boot tables, caches on.
    tlbi    alle1
    ic      iallu
    dsb     sy
    isb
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
    ldr     x9, =0x30d01805         // SCTLR_EL1: MMU, data and instruction caches on
    msr     sctlr_el1, x9
    mov     x9, #0x3c5              // EL1h, DAIF masked
    msr     spsr_el2, x9
    adr     x9, 4f                  // identity-mapped by the lower boot table
    msr     elr_el2, x9
    mov     w12, #6
    str     w12, [x21, #N_STEP]
    dsb     sy
    isb
    eret
5:  mmu_on                          // entered at EL1: as the boot core
4:  add     x9, x21, #N_STEP        // EL1, MMU on: each mark cleaned to memory
    mov     w12, #7
    str     w12, [x9]
    dc      civac, x9
    add     x9, x21, #N_UP
    ldr     w12, =0x5055            // "UP"
    str     w12, [x9]
    dc      civac, x9
    dsb     sy
    msr     tpidr_el1, x19
    ldr     x0, =ROOT_PA_START
    ldr     x1, =ROOT_PA_END
    ldr     x2, =ROOT_PV_OFFSET
    ldr     x3, =ROOT_ENTRY
    mov     x4, #0
    mov     x5, #0
    ldr     x9, =KERNEL_ENTRY
    br      x9
.ltorg
#endif

#ifdef VIOLET_PROBE_SMP
// Probe image (VIOLET_PROBE_SMP=n with a one-core kernel): cores 1 to n-1
// enter here instead, each record the state the monitor left, try one
// variant of the drop (by logical number, below), and are held. The boot
// core waits for them with its data cache off (above). Every variant sets
// up EL2 as `secondary64` does, then:
//   1 and 4: EL1 entered with its MMU and caches on (the boot tables, set
//      from EL2); at EL1 it reads its redistributor's GICR_TYPER (device
//      memory) and marks "MM".
//   2 and 6: EL1 entered with its MMU off; its first instruction is an HVC
//      (class 0x16 at EL2 if EL1 fetched it; no data access before).
//   3: the same with SCTLR_EL1.I set (a cacheable fetch).
//   5 and 7: as 1, then EL1 turns its MMU off, stores step 0x0b to device
//      memory and makes an HVC.
// Steps: 1 entry, 3 EL2 set up, 6 eret, 7 at EL1, 0x0b MMU off again,
// 0x0c after the HVC, 0x18 MMU on (held), 0x19 an exception (held),
// 0x1e entered at EL1 (held).
probe64:
    msr     daifset, #0xf
    mov     x19, x0
    ldr     x20, =SMP_NOTES
    and     x19, x19, #7
    add     x21, x20, x19, lsl #2
    mrs     x9, cntpct_el0
    str     w9, [x21, #N_TIME]
    adr     x9, probe_vectors
    mrs     x10, CurrentEL
    cmp     x10, #8
    b.ne    30f
    msr     vbar_el2, x9
    mrs     x11, sctlr_el2
    str     w11, [x21, #N_SCTLR2]
    mrs     x11, hcr_el2
    str     w11, [x21, #N_HCR2]
    mrs     x11, actlr_el2
    str     w11, [x21, #N_ACTLR2]
30: msr     vbar_el1, x9
    isb
    ldr     w12, [x21, #N_STATE]    // entries (low byte), then EL, SPSel, DAIF
    add     w12, w12, #1
    and     w12, w12, #0xff
    orr     x12, x12, x10, lsl #6   // CurrentEL.EL at bits 8-9
    mrs     x11, spsel
    orr     x12, x12, x11, lsl #12
    mrs     x11, daif
    orr     x12, x12, x11, lsl #10  // DAIF at bits 16-19
    str     w12, [x21, #N_STATE]
    mov     w12, #1
    str     w12, [x21, #N_STEP]
    dsb     sy
    cmp     x10, #8
    b.eq    31f
    mov     w12, #0x1e
    str     w12, [x21, #N_STEP]
    dsb     sy
    b       39f
31: mov     x9, #3
    msr     cnthctl_el2, x9
    msr     cntvoff_el2, xzr
    mov     x9, #0x33ff
    msr     cptr_el2, x9
    mrs     x9, pmcr_el0
    ubfx    x9, x9, #11, #5
    msr     mdcr_el2, x9
    mrs     x9, midr_el1
    msr     vpidr_el2, x9
    mrs     x9, mpidr_el1
    msr     vmpidr_el2, x9
    mrs     x9, id_aa64pfr0_el1
    ubfx    x9, x9, #24, #4
    cbz     x9, 32f
    mrs     x9, S3_4_C12_C9_5
    orr     x9, x9, #1
    orr     x9, x9, #8
    msr     S3_4_C12_C9_5, x9
    isb
    msr     S3_4_C12_C11_0, xzr
32: msr     vttbr_el2, xzr
    ldr     x9, =0x30d00800         // SCTLR_EL1: MMU, caches off
    cmp     x19, #3
    b.ne    33f
    orr     x9, x9, #(1 << 12)
33: msr     sctlr_el1, x9
    mov     x11, #(1 << 31)         // HCR_EL2: EL1 is AArch64
    mov     x13, #0x3c5             // to EL1h, DAIF masked
    adr     x14, 46f
    cmp     x19, #2
    b.eq    40f
    cmp     x19, #3
    b.eq    40f
    cmp     x19, #6
    b.eq    40f
    // 1, 4, 5, 7: EL1's MMU on before the eret (written from EL2).
    adr     x14, 41f
    tlbi    alle1
    ic      iallu
    dsb     sy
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
    ldr     x9, =0x30d01805         // SCTLR_EL1: MMU, data and instruction caches on
    msr     sctlr_el1, x9
40: msr     hcr_el2, x11
    msr     spsr_el2, x13
    msr     elr_el2, x14
    isb
    mov     w12, #3
    str     w12, [x21, #N_STEP]
    mov     w12, #6
    str     w12, [x21, #N_STEP]
    dsb     sy
    isb
    eret
46: hvc     #0x77                   // EL1, MMU off: nothing before this but its fetch
    mov     w12, #0x0c
    str     w12, [x21, #N_STEP]
    dsb     sy
    b       39f
41: mov     w12, #7                 // EL1
    add     x9, x21, #N_STEP
    str     w12, [x9]
    dc      civac, x9
    add     x9, x21, #N_UP
    ldr     w12, =0x5055            // "UP"
    str     w12, [x9]
    dc      civac, x9
    mrs     x10, CurrentEL
    add     x9, x21, #N_STATE
    ldr     w12, [x9]
    orr     x12, x12, x10, lsl #22  // EL after the eret at bits 24-25
    str     w12, [x9]
    dc      civac, x9
    dsb     sy
    // The MMU is on already: this core's redistributor's affinity (device memory).
    ldr     x10, =0x0c100008        // GICR_TYPER of frame 0
    add     x10, x10, x19, lsl #17  // frame n, 128 KiB each
    ldr     x12, [x10]
    lsr     x12, x12, #32
    add     x9, x21, #N_GICR
    str     w12, [x9]
    dc      civac, x9
    add     x9, x21, #N_UP
    mov     w12, #0x4d4d            // "MM"
    str     w12, [x9]
    dc      civac, x9
    dsb     sy
    cmp     x19, #5
    b.eq    47f
    cmp     x19, #7
    b.eq    47f
    add     x9, x21, #N_STEP
    mov     w12, #0x18
    str     w12, [x9]
    dc      civac, x9
    dsb     sy
    b       39f
47: mrs     x9, sctlr_el1           // 5, 7: the MMU and data cache off again at EL1
    bic     x9, x9, #(1 << 0)
    bic     x9, x9, #(1 << 2)
    msr     sctlr_el1, x9
    isb
    mov     w12, #0x0b
    str     w12, [x21, #N_STEP]     // device memory now
    dsb     sy
    hvc     #0x55
39: wfe
    b       39b
.ltorg

// Any exception a probing core takes: the first is recorded (EL in bits
// 0-1, the vector in 2-5, bit 7, the class in 8-13; its syndrome, return,
// fault and intermediate addresses and saved PSTATE in their own words),
// step 0x19, and the core is held.
probe_exc:
    ldr     w12, [x21, #N_EXC]
    cbnz    w12, 39b
    mrs     x10, CurrentEL
    cmp     x10, #8
    b.ne    42f
    mrs     x12, esr_el2
    mrs     x14, elr_el2
    mrs     x15, far_el2
    mrs     x16, hpfar_el2
    mrs     x17, spsr_el2
    b       43f
42: mrs     x12, esr_el1
    mrs     x14, elr_el1
    mrs     x15, far_el1
    mov     x16, #0
    mrs     x17, spsr_el1
43: str     w12, [x21, #N_ESR]
    str     w14, [x21, #N_ELR]
    str     w15, [x21, #N_FAR]
    str     w16, [x21, #N_HPFAR]
    str     w17, [x21, #N_SPSR]
    lsr     x12, x12, #26
    lsl     x12, x12, #8
    orr     x12, x12, x10, lsr #2
    orr     x12, x12, x13, lsl #2
    orr     x12, x12, #0x80
    str     w12, [x21, #N_EXC]
    mov     w12, #0x19
    str     w12, [x21, #N_STEP]
    dsb     sy
    b       39b
.ltorg
.balign 2048
probe_vectors:
    .irp    v, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15
    .balign 128
    mov     x13, #\v
    b       probe_exc
    .endr
#endif
trampoline64_end:
