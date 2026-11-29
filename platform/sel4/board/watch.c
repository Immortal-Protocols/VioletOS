// The watch words (platform/sel4/include/watch.h) for the AArch64 handset's
// processes: linked into every package there (targets/moto-g-pure/build64.py),
// in place of transport.c's weak notes, which do nothing.
#include <stdint.h>
#include "watch.h"
// transport.c: this thread's identity, and WATCH_MAGIC once the supervisor
// said the page is mapped (process_entry's third argument).
extern unsigned watch_identity, watch_on;

static unsigned watch_ms(void) {
#if defined(__aarch64__)
    uint64_t count, freq;
    __asm__ volatile("isb; mrs %0, cntvct_el0" : "=r"(count));
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(freq));
    freq /= 1000;
    return freq ? (unsigned)(count / freq) : 0;
#else
    return 0;
#endif
}

void watch_slot(unsigned slot, unsigned kind, unsigned arg, unsigned detail) {
    if (watch_on != WATCH_MAGIC) return;
    volatile uint32_t *w = (volatile uint32_t *)WATCH_VA + 4 * (slot % WATCH_SLOTS);
    w[0] = w[0] + 1;
    w[1] = kind << 24 | (arg & 0xffffffu);
    w[2] = watch_ms();
    w[3] = detail;
}

void watch_note(unsigned kind, unsigned arg, unsigned detail) {
    watch_slot(watch_identity, kind, arg, detail);
}
