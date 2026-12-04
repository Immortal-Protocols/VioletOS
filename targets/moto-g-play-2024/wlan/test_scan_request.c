#include <assert.h>
#include <string.h>
#include "scan_request.h"

int main(void)
{
    // Original fixed fields. Both policies use this same channel count,
    // notification mask, home-channel rest interval and passive scan flags.
    unsigned expected[] = {
        0x3001, (0x4du << 16) | 100, 0xa00b, 0xa001, 0, 1, 0x17f, 50, 150,
        50, 500, 0, 0, 0, 20000, 5, 0x31, 0, 36, 1, 0, 0, 0, 0, 0, 0, 0,
    };
    for (int associated = 0; associated < 2; ++associated) {
        for (int authorized = 0; authorized < 2; ++authorized) {
            unsigned words[32] = {0};
            expected[8] = associated && authorized ? 120 : 150;
            unsigned dwell = fg_scan_passive_dwell_ms(associated, authorized);
            unsigned count = fg_scan_start_fields(words, 0xa00b, 0xa001, 36, dwell);
            assert(count == sizeof(expected) / sizeof(expected[0]));
            assert(memcmp(words, expected, sizeof(expected)) == 0);
        }
    }
    return 0;
}
