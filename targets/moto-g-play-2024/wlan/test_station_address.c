/* The station interface's WMI commands (station_address.h). */
#include <assert.h>
#include <string.h>
#include "station_address.h"

int main(void)
{
    /* VDEV_CREATE: the layout the first scan sent before it was shared,
     * VDEV 0, a station, the address in words 5 and 6. */
    const uint8_t mac[6] = {0x2a, 0x11, 0x22, 0x33, 0x44, 0x55};
    unsigned words[FG_VDEV_CREATE_WORDS];
    assert(fg_vdev_create(words, mac) == 7);
    const unsigned create[7] = {0x5001, (0x56u << 16) | 20, 0, 2, 0, 0x3322112a, 0x5544};
    assert(memcmp(words, create, sizeof create) == 0);
    /* VDEV_DELETE: VDEV 0. */
    unsigned del[FG_VDEV_DELETE_WORDS];
    assert(fg_vdev_delete(del) == 3);
    const unsigned expect[3] = {0x5002, (0x57u << 16) | 4, 0};
    assert(memcmp(del, expect, sizeof expect) == 0);
    /* Made again only when there is one and its address differs. */
    const uint8_t other[6] = {0x2a, 0x11, 0x22, 0x33, 0x44, 0x56};
    assert(!fg_vdev_readdress(0, mac, other));
    assert(!fg_vdev_readdress(1, mac, mac));
    assert(fg_vdev_readdress(1, mac, other));
    return 0;
}
