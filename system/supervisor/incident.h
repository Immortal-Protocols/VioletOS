#pragma once
#include <stdint.h>
#include <stdbool.h>

/* One bounded write to an existing status page. No stack, data address or
 * raw fault message. runtime/open/incident.rs reads a stable even sequence. */
enum {
  VR_SERVICE = 1, VR_STALL, VR_PANIC, VR_TRIAL,
  VR_MAGIC = 0x31524956, VR_WORDS = 13, VR_PM_WORD = 960, VR_USB_WORD = 128,
  VR_LINK = 0x100000, VR_MAX_CODE = 0xd0000
};
struct vr_note {
  uint32_t serial, kind, id, pc;
  uint32_t hash[8];
};
static inline uint32_t vr_site(uint64_t pc, uint32_t bytes) {
  return bytes <= VR_MAX_CODE && pc >= VR_LINK && pc - VR_LINK < bytes ? (uint32_t)pc : 0;
}

/* Only the panic handlers of a signed service emit this reserved UDF #86.
 * A generic exception, VM fault or stall is not evidence of a panic. */
static inline bool vr_panic(const unsigned char *text, unsigned bytes, unsigned pc, bool wide, bool thumb) {
  if (!vr_site(pc, bytes)) return false;
  unsigned offset = pc - VR_LINK;
  if (bytes - offset < (thumb ? 2u : 4u) || (pc & (thumb ? 1u : 3u))) return false;
  const unsigned char *p = text + offset;
  if (thumb) return p[0] == 0x56 && p[1] == 0xde;
  if (wide) return p[0] == 0x56 && !p[1] && !p[2] && !p[3];
  return p[0] == 0xf6 && p[1] == 0x05 && p[2] == 0xf0 && p[3] == 0xe7;
}

static inline void vr_publish(volatile unsigned *page, const struct vr_note *note) {
  if (!page || !note->serial) return;
  page[0] = note->serial | 1u;
  __sync_synchronize();
  page[1] = VR_MAGIC;
  page[2] = note->kind;
  page[3] = note->id;
  page[4] = note->pc;
  for (unsigned i = 0; i < 8; i++) page[5 + i] = note->hash[i];
  __sync_synchronize();
  page[0] = note->serial;
}
