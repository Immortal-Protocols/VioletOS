// arm64 Image entry for the Fogona WLAN probe. Sets up a stack inside the
// image, catches any exception at the current EL, and calls probe_main.
    .section .text.head, "ax"
    .globl _start
_start:
    b       entry
    .long   0
    .quad   0                       // text_offset
    .quad   _image_end - _start     // image_size, includes .bss and stack
    .quad   0xa                     // LE, 4K pages, place anywhere
    .quad   0, 0, 0
    .ascii  "ARM\x64"
    .long   0

entry:
    msr     daifset, #0xf
    mov     x19, x0                 // FDT
    mrs     x20, cntpct_el0         // entry time, for report delays
    adr     x1, vectors
    mrs     x2, CurrentEL
    cmp     x2, #(2 << 2)
    b.ne    1f
    msr     vbar_el2, x1
    b       2f
1:  msr     vbar_el1, x1
    mrs     x3, cpacr_el1
    orr     x3, x3, #(3 << 20)
    msr     cpacr_el1, x3
2:  isb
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
    mov     x0, x19
    mov     x1, x20
    adrp    x2, _start
    add     x2, x2, :lo12:_start
    adrp    x3, _image_end
    add     x3, x3, :lo12:_image_end
    bl      probe_main
3:  wfe
    b       3b

// Any exception: the probe's fault_report(entry) picks the reset delay.
fault:
    mov     x0, x20
    adrp    x2, _stack_top
    add     x2, x2, :lo12:_stack_top
    mov     sp, x2
    bl      fault_report
4:  wfe
    b       4b

    .balign 2048
vectors:
    .rept   16
    b       fault
    .balign 128
    .endr

    .globl  psci_reset
psci_reset:
    movz    w0, #0x0009
    movk    w0, #0x8400, lsl #16
    smc     #0
    ret

// Secondary cores brought up with PSCI CPU_ON park here (MMU off).
    .globl  secondary_park
secondary_park:
    msr     daifset, #0xf
1:  wfe
    b       1b

// Secondary entry that powers itself straight back off (PSCI CPU_OFF).
    .globl  secondary_off
secondary_off:
    msr     daifset, #0xf
    movz    w0, #0x0002
    movk    w0, #0x8400, lsl #16
    smc     #0
2:  wfe
    b       2b

    .globl  read_counter
read_counter:
    isb
    mrs     x0, cntpct_el0
    ret

    .globl  read_cntfrq
read_cntfrq:
    mrs     x0, cntfrq_el0
    ret

    .section .bss, "aw", %nobits
    .balign 16
    .space  65536
_stack_top:
