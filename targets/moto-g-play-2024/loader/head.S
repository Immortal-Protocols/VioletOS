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
    dsb     sy
    ic      iallu
    dsb     sy
    isb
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
