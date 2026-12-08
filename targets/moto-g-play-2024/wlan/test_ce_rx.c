#include <assert.h>
#include <string.h>
#include "ce_rx.h"

int main(void)
{
    static struct WlanCeSlot rings[11][4096 / sizeof(struct WlanCeSlot)];
    unsigned next[11] = {0};
    const volatile uint8_t *dma = (const volatile uint8_t *)rings;
    for (unsigned i = 0; i < sizeof(receive_pipes)/sizeof(receive_pipes[0]); ++i) {
        unsigned pipe = receive_pipes[i], enabled = 1u << pipe;
        memset(rings, 0, sizeof(rings));
        next[pipe] = 15;
        assert(!fg_ce_rx_ready(dma, enabled, next));
        rings[pipe][0].bytes = 64;
        assert(!fg_ce_rx_ready(dma, enabled, next)); // wait for the current head
        rings[pipe][15].bytes = 16;
        assert(!fg_ce_rx_ready(dma, 0, next));
        assert(fg_ce_rx_ready(dma, enabled, next));
        assert(rings[pipe][15].bytes == 16 && next[pipe] == 15);
        rings[pipe][15].bytes = 0;
        next[pipe] = 0;
        assert(fg_ce_rx_ready(dma, enabled, next)); // work already queued at wrap
    }
    return 0;
}
