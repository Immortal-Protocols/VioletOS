#include <assert.h>
#include <stdint.h>
#include "htt_tx.h"

int main(void)
{
    uint32_t ring[3][FG_HTT_TX_DESC_WORDS];
    const uint32_t sizes[] = {32, 1518, 32 + 1518};
    for (unsigned trial = 0; trial < sizeof(sizes) / sizeof(sizes[0]); ++trial) {
        for (unsigned slot = 0; slot < 3; ++slot)
            for (unsigned i = 0; i < FG_HTT_TX_DESC_WORDS; ++i)
                ring[slot][i] = UINT32_MAX;
        uint32_t addr = 0xa01c0000 + 2048 * trial;
        fg_htt_tx_fragment(ring[1], addr, sizes[trial]);
        for (unsigned i = 0; i < FG_HTT_TX_DESC_WORDS; ++i) {
            uint32_t expected = i == 6 ? addr : i == 7 ? sizes[trial] << 16 : 0;
            assert(ring[1][i] == expected);
            assert(ring[0][i] == UINT32_MAX && ring[2][i] == UINT32_MAX);
        }
    }
    return 0;
}
