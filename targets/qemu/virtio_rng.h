// QEMU's virtio-rng (the host's random source): 32 bytes of it, by polling.
// Radio's TLS (tls_platform.c) and the supervisor's seeds for the services
// that make keys (system/supervisor/hwseed.h) both read it, one after the
// other: every read starts the device afresh, and stops it after.
#ifndef VIOLET_VIRTIO_RNG_H
#define VIOLET_VIRTIO_RNG_H
#include "../../services/wipe.h"
enum { VIRTIO_RNG_PA = 0x0a002000, VIRTIO_RNG_DMA_PA = 0x49202000 };
// `rng`: its registers; `dma`: the page at VIRTIO_RNG_DMA_PA; `limit`: ticks
// of `now` to wait at most. 1, or 0 with nothing usable in `seed`.
static int virtio_rng_read(volatile unsigned *rng, volatile unsigned *dma, unsigned char seed[32],
                           unsigned (*now)(void), unsigned limit) {
#define REG(o) rng[(o) / 4]
  if (REG(0) != 0x74726976 || REG(4) != 2 || REG(8) != 4)
    return 0;
  REG(0x70) = 0;
  if (REG(0x70))
    return 0;
  REG(0x70) = 1;
  REG(0x70) = 3;
  REG(0x14) = 1;
  if (!(REG(0x10) & 1))
    return 0;
  REG(0x24) = 1;
  REG(0x20) = 1;
  REG(0x24) = 0;
  REG(0x20) = 0;
  REG(0x70) = 11;
  if (!(REG(0x70) & 8))
    return 0;
  REG(0x30) = 0;
  if (REG(0x34) < 2 || REG(0x44))
    return 0;
  memset((void *)dma, 0, 512);
  const unsigned phys = VIRTIO_RNG_DMA_PA;
  dma[0] = phys + 256;
  dma[2] = 32;
  dma[3] = 2;
  dma[8] = 1 << 16;
  REG(0x38) = 2;
  REG(0x80) = phys;
  REG(0x84) = 0;
  REG(0x90) = phys + 32;
  REG(0x94) = 0;
  REG(0xa0) = phys + 48;
  REG(0xa4) = 0;
  __asm__ volatile("dmb sy" ::: "memory");
  REG(0x44) = 1;
  REG(0x70) = 15;
  REG(0x50) = 0;
  unsigned start = now();
  while (!(dma[12] >> 16)) {
    if (now() - start > limit)
      return 0;
  }
  __asm__ volatile("dmb sy" ::: "memory");
  int whole = dma[14] == 32;
  if (whole)
    memcpy(seed, (const void *)(dma + 64), 32);
  REG(0x70) = 0;
  violet_wipe((void *)(dma + 64), 32);
  return whole;
#undef REG
}
#endif
