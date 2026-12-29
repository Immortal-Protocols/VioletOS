// Hints only affect the local comparison cache. Full uploads on first bind,
// and after errors, remain mandatory. Commands and bounds stay server-owned.
#ifndef AR_DAMAGE_H
#define AR_DAMAGE_H
#include <stdint.h>
typedef struct {
    uint32_t vertices[3];
    uint32_t first[2], end[2];
} ArDamageBytes;

static inline int ar_may_change(const ArDamageBytes *d, unsigned slot,
                                uint32_t offset, uint32_t length) {
    if (slot < 3) return offset < d->vertices[slot];
    if (slot != 6) return 1;
    for (unsigned i = 0; i < 2; i++)
        if (d->end[i] > offset && d->first[i] < offset + length)
            return 1;
    return 0;
}
#endif
