ENTRY(_start)
SECTIONS {
    . = DEFINED(fogona_loader_base) ? fogona_loader_base : 0;
    .text : {
        KEEP(*(.text.head))
        *(.text*)
    }
    .rodata : { *(.rodata*) }
    .payload : ALIGN(4096) { KEEP(*(.payload)) }
    .data : ALIGN(16) { *(.data*) }
    .bss (NOLOAD) : ALIGN(4096) {
        _bss_start = .;
        *(.bss*) *(COMMON)
        . = ALIGN(16);
        _stack_bottom = .;
        . += 0x8000;
        _stack_top = .;
        . = ALIGN(4096);
        _bss_end = .;
    }
    _image_end = .;
    /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) }
}
