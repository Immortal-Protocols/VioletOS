#include <string.h>
#include "virtio_rng.h"
extern unsigned ticks(void), ticks_per_ms;
int radio_entropy(unsigned char seed[32]) {
  return virtio_rng_read((void *)0x09003000, (void *)0x09005000, seed, ticks, ticks_per_ms * 1000);
}

unsigned radio_unix_time(void) { return *(volatile unsigned *)0x09004000; }
