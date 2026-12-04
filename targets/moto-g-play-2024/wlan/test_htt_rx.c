#include <assert.h>
#include <stdlib.h>
#include <string.h>
#include "htt_rx.h"
#include "htt_rx_observation.h"

// Only decoded numeric status fields are used here.
static void test_rx_observation(void)
{
    uint32_t cc = FG_RX_ORIGINAL_PROTECTED | FG_RX_CCMP;
    uint32_t whole = FG_RX_FIRST_MSDU | FG_RX_LAST_MSDU;
    assert(fg_rx_normal_indication(0, 0));
    assert(!fg_rx_normal_indication(0, 1));
    assert(!fg_rx_normal_indication(1u << 5, 0));
    assert(!fg_rx_normal_indication(1u << 6, 0));
    assert(fg_rx_ccmp_confirmed(FG_RX_MSDU_DONE, cc, FG_RX_NATIVE_WIFI, whole));
    assert(!fg_rx_ccmp_confirmed(0, cc, FG_RX_NATIVE_WIFI, whole));
    assert(!fg_rx_ccmp_confirmed(FG_RX_MSDU_DONE, FG_RX_CCMP, FG_RX_NATIVE_WIFI, whole));
    assert(!fg_rx_ccmp_confirmed(FG_RX_MSDU_DONE, FG_RX_ORIGINAL_PROTECTED | (7u << 28), FG_RX_NATIVE_WIFI, whole));
    assert(!fg_rx_ccmp_confirmed(FG_RX_MSDU_DONE, cc, 0, whole));
    assert(!fg_rx_ccmp_confirmed(FG_RX_MSDU_DONE, cc, FG_RX_NATIVE_WIFI, FG_RX_FIRST_MSDU));
    assert(!fg_rx_ccmp_confirmed(FG_RX_MSDU_DONE, cc, FG_RX_NATIVE_WIFI, FG_RX_LAST_MSDU));
    assert(!fg_rx_ccmp_confirmed(FG_RX_MSDU_DONE, cc, FG_RX_NATIVE_WIFI, whole | (1u << 18)));
    const unsigned unclassified[] = {3, 4, 13, 16, 17, 24, 26, 27, 28, 29, 30};
    for (unsigned i = 0; i < sizeof(unclassified) / sizeof(*unclassified); ++i)
        assert(!fg_rx_ccmp_confirmed(FG_RX_MSDU_DONE | (1u << unclassified[i]), cc, FG_RX_NATIVE_WIFI, whole));
}

int main(void)
{
    test_rx_observation();
    enum { max_len = 1518, guard = 4 };
    uint8_t dst[max_len + 2 * guard + 3];
    for (unsigned len = 0; len <= max_len; ++len) {
        for (unsigned prefix = 0; prefix < 4; ++prefix) {
            /* The requested range ends at the allocation boundary so the
               sanitizer also detects reads past the end of short packets. */
            uint8_t *base = malloc(guard + prefix + len);
            assert(base);
            uint8_t *src = base + guard + prefix;
            for (unsigned i = 0; i < len; ++i) src[i] = (uint8_t)(i * 31 + len);
            for (unsigned offset = 0; offset < 4; ++offset) {
                unsigned start = guard + offset;
                memset(dst, 0xa5, sizeof(dst));
                fg_htt_copy_rx(dst + start, src, len);
                assert(memcmp(dst + start, src, len) == 0);
                for (unsigned i = 0; i < start; ++i) assert(dst[i] == 0xa5);
                for (unsigned i = 0; i < guard; ++i) assert(dst[start + len + i] == 0xa5);
            }
            free(base);
        }
    }
    return 0;
}
