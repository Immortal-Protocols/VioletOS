#include <config.h>
#include <stdint.h>
#include <util.h>
#include <machine/io.h>
#include <plat/machine/devices_gen.h>

#include <fogona_reset_trace.h>

/* The board's console device, for a kernel someone builds with KernelPrinting
 * at the bench. No VioletOS image has one (build.py): any thread can call
 * seL4_DebugPutChar there, so a character only ever goes into the ring and
 * none of them is a command. */
#ifdef CONFIG_PRINTING
void uart_drv_putchar(unsigned char c)
{
    fg_ring_putc((volatile uint32_t *)UART_PPTR, c);
    __asm__ volatile("dsb sy" ::: "memory");
}
#endif

#ifdef CONFIG_DEBUG_BUILD
unsigned char uart_drv_getchar(void)
{
    return 0;
}
#endif
