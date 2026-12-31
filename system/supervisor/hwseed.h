// Random bytes from the phone's hardware source, for the services that make
// keys: the Open Runtime, Storage and the Bluetooth service (and, on the Moto
// G Play, Radio, whose source is the same one). The supervisor reads the
// source into a pool only it holds, and gives each service a seed of its own
// out of it, in a page only that service maps (services/hwseed.rs reads and
// wipes it there). A seed is SHA-256 over the pool, who it is for and a
// count, and the pool moves on after each: no seed says anything about
// another service's, an earlier one or a later one, and no service sees what
// the hardware gave.
//
// With no hardware source, or one that fails, the page stays zero and the
// service has its timer jitter alone, as before (runtime/open/entropy.rs).
//
// Pure but for package_sha256, and memcpy and memset, which the file that
// includes this declares; tests/test_hwseed.py runs it on the host.
#ifndef VIOLET_HWSEED_H
#define VIOLET_HWSEED_H
#include <stdbool.h>
#include <stddef.h>
#include "../../services/wipe.h"
extern void package_sha256(const unsigned char *, size_t, unsigned char *);

// "HWS1", then the seed (services/hwseed.rs has the same).
enum { HWSEED_MAGIC = 0x31535748, HWSEED_BYTES = 32, HWSEED_PAGE = 4 + HWSEED_BYTES, HWSEED_RAW = 64 };
struct hwseed {
  unsigned char pool[32];
  unsigned count;
  bool ready;
};

// SHA-256(tag | who | count | pool | raw).
static void hwseed_hash(const struct hwseed *h, unsigned char tag, unsigned who, const unsigned char *raw, size_t n,
                        unsigned char out[32]) {
  unsigned char b[16 + 1 + 8 + 32 + HWSEED_RAW] = "violet hwseed v1";
  b[16] = tag;
  for (unsigned i = 0; i < 4; i++) {
    b[17 + i] = (unsigned char)(who >> 8 * i);
    b[21 + i] = (unsigned char)(h->count >> 8 * i);
  }
  memcpy(b + 25, h->pool, 32);
  if (n) memcpy(b + 57, raw, n);
  package_sha256(b, 57 + n, out);
  violet_wipe(b, sizeof b);
}
// Bytes the hardware gave (at most HWSEED_RAW). False, and nothing taken in,
// for ones no working source gives: fewer than 16, or all the same.
static bool hwseed_add(struct hwseed *h, const unsigned char *raw, size_t n) {
  unsigned char next[32], differ = 0;
  for (size_t i = 0; i < n; i++) differ |= raw[i] ^ raw[0];
  if (n < 16 || n > HWSEED_RAW || !differ) return false;
  hwseed_hash(h, 'A', 0, raw, n, next);
  memcpy(h->pool, next, sizeof next);
  violet_wipe(next, sizeof next);
  return h->ready = true;
}
// The next seed, for process `who`. False, and `out` zero, with no hardware.
static bool hwseed_take(struct hwseed *h, unsigned who, unsigned char out[HWSEED_BYTES]) {
  memset(out, 0, HWSEED_BYTES);
  if (!h->ready) return false;
  unsigned char next[32];
  h->count++;
  hwseed_hash(h, 'S', who, 0, 0, out);
  hwseed_hash(h, 'N', 0, 0, 0, next);
  memcpy(h->pool, next, sizeof next);
  violet_wipe(next, sizeof next);
  return true;
}
// Raw bytes that were left where process `who` reads its own seed (the Moto G
// Play's loader leaves the bootloader's for Radio). The first time they go into
// the pool; every time `who` gets a seed of its own in their place, since with
// the raw bytes it could work the others' out. Without hardware: left alone.
static void hwseed_handoff(struct hwseed *h, unsigned who, volatile unsigned char at[HWSEED_RAW]) {
  unsigned char b[HWSEED_RAW];
  for (unsigned i = 0; i < sizeof b; i++) b[i] = at[i];
  if (h->ready || hwseed_add(h, b, sizeof b)) {
    for (unsigned i = 0; i < HWSEED_RAW; i += HWSEED_BYTES) hwseed_take(h, who, b + i);
    for (unsigned i = 0; i < sizeof b; i++) at[i] = b[i];
  }
  violet_wipe(b, sizeof b);
}
// What goes into `who`'s page; the bytes of it (0: nothing, a zero page).
static unsigned hwseed_page(struct hwseed *h, unsigned who, unsigned char page[HWSEED_PAGE]) {
  if (!hwseed_take(h, who, page + 4)) return 0;
  for (unsigned i = 0; i < 4; i++) page[i] = (unsigned char)((unsigned)HWSEED_MAGIC >> 8 * i);
  return HWSEED_PAGE;
}
#endif
