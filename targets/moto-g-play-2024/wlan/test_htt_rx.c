#include <assert.h>
#include <stdlib.h>
#include <string.h>
#include "htt_rx.h"

int main(void)
{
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
