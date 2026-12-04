#pragma once
#include <stdint.h>

struct WlanCeSlot { uint64_t address; uint16_t bytes, flags; uint32_t hash; };
_Static_assert(sizeof(struct WlanCeSlot) == 16, "CE descriptor size");
static const unsigned receive_pipes[] = {1, 2, 9, 10};

// The same completion word that the receiver consumes. This idle hint never
// releases a descriptor or follows its address; ownership stays with the poller.
static inline int fg_ce_rx_ready(const volatile uint8_t *dma, unsigned enabled,
                                 const unsigned *next)
{
    for (unsigned i = 0; i < sizeof(receive_pipes)/sizeof(receive_pipes[0]); ++i) {
        unsigned pipe = receive_pipes[i];
        if (!(enabled & (1u << pipe))) continue;
        volatile const struct WlanCeSlot *ring = (volatile const void *)(dma + pipe * 4096);
        if (ring[next[pipe]].bytes) return 1;
    }
    return 0;
}
