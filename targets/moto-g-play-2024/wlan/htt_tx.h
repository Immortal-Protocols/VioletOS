#pragma once
#include <stdint.h>

enum { FG_HTT_TX_DESC_WORDS = 18 };

// Write the complete, naturally aligned descriptor while Radio owns the slot.
// Its caller publishes the descriptor and payload before ringing the CE.
static inline void fg_htt_tx_fragment(volatile uint32_t *slot, uint32_t addr, uint32_t bytes)
{
    for (unsigned i = 0; i < 6; ++i) slot[i] = 0;
    slot[6] = addr;
    slot[7] = bytes << 16;
    for (unsigned i = 8; i < FG_HTT_TX_DESC_WORDS; ++i) slot[i] = 0;
}
