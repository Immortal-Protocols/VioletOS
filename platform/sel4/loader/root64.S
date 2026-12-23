// The supervisor's entry on an AArch64 kernel (root.S is the AArch32 one).
// The kernel starts the root thread with the BootInfo pointer in x0, which
// root_main takes as its argument. The stack is 16-byte aligned, as AArch64
// requires. A build that passes ROOT_BYTES (the handsets, whose loaders fix
// the window) puts it at the top of that window, as on AArch32, so it is
// whatever the image leaves. Otherwise the linker script reserves a stack of
// a fixed size after the image and names its top (targets/qemu64/stack.py).
.section .entry,"ax"
.global _start
_start:
#ifdef ROOT_BYTES
    ldr x9, =0x100000 + ROOT_BYTES
#else
    ldr x9, =root_stack_top
#endif
    mov sp, x9
    b root_main
