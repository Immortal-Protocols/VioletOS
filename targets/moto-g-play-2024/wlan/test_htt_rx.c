#include <assert.h>
#include <stdlib.h>
#include <string.h>
#include "htt_rx.h"
#include "htt_rx_observation.h"

// Abstract descriptor status only. The three outcomes distinguish positive
// integrity evidence, positive policy failure, and insufficient evidence.
static void test_rx_policy(void)
{
    const uint32_t done = FG_RX_MSDU_DONE;
    const uint32_t whole = FG_RX_FIRST_MSDU | FG_RX_LAST_MSDU;
    const uint32_t native = FG_RX_NATIVE_WIFI;
    const uint32_t cc = FG_RX_ORIGINAL_PROTECTED | FG_RX_CCMP;
    const uint32_t none = (uint32_t)FG_RX_CIPHER_NONE << 28;
    const uint32_t other = FG_RX_ORIGINAL_PROTECTED | (4u << 28);
    const uint32_t required = 1u << 24;
    assert(fg_rx_normal_indication(0, 0));
    assert(!fg_rx_normal_indication(0, 1));
    assert(!fg_rx_normal_indication(1u << 5, 0));
    assert(!fg_rx_normal_indication(1u << 6, 0));
    assert(!fg_rx_normal_indication(1u << 7, 0));
    assert(fg_rx_protection(1, done, cc, native, whole) == FG_RX_CONFIRMED);
    assert(fg_rx_protection(1, done, none, native, whole) == FG_RX_REJECTED);
    assert(fg_rx_protection(1, done | required, FG_RX_CCMP, native, whole) == FG_RX_REJECTED);
    assert(fg_rx_protection(1, done, other, native, whole) == FG_RX_REJECTED);
    assert(fg_rx_protection(1, done | (1u << 29), cc, native, whole) == FG_RX_REJECTED);

    // Never act on a partial MSDU, another descriptor layout or an invalid peer.
    assert(fg_rx_protection(0, done, none, native, whole) == FG_RX_UNCLASSIFIED);
    assert(fg_rx_protection(1, 0, none, native, whole) == FG_RX_UNCLASSIFIED);
    assert(fg_rx_protection(1, done, none, 0, whole) == FG_RX_UNCLASSIFIED);
    assert(fg_rx_protection(1, done, none, native, FG_RX_FIRST_MSDU) == FG_RX_UNCLASSIFIED);
    assert(fg_rx_protection(1, done, none, native, FG_RX_LAST_MSDU) == FG_RX_UNCLASSIFIED);
    assert(fg_rx_protection(1, done, none, native, whole | (1u << 18)) == FG_RX_UNCLASSIFIED);
    const unsigned unreliable[] = {3, 4, 7, 8, 9, 13, 16, 17, 26, 27, 30};
    for (unsigned i = 0; i < sizeof(unreliable) / sizeof(*unreliable); ++i)
        assert(fg_rx_protection(1, done | (1u << unreliable[i]), other, native, whole) == FG_RX_UNCLASSIFIED);

    // Reserved and inconsistent crypto metadata also preserve delivery.
    assert(fg_rx_protection(1, done, FG_RX_CCMP, native, whole) == FG_RX_UNCLASSIFIED);
    assert(fg_rx_protection(1, done, FG_RX_ORIGINAL_PROTECTED | none, native, whole) == FG_RX_UNCLASSIFIED);
    assert(fg_rx_protection(1, done | required, cc, native, whole) == FG_RX_UNCLASSIFIED);
    assert(fg_rx_protection(1, done | (1u << 28), cc, native, whole) == FG_RX_UNCLASSIFIED);
    assert(fg_rx_protection(1, done, FG_RX_ORIGINAL_PROTECTED | (15u << 28), native, whole) == FG_RX_UNCLASSIFIED);
}

int main(void)
{
    test_rx_policy();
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
