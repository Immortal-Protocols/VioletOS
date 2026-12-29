/* gpu_votes.h against a power processor that answers, refuses or is silent. */
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
typedef uint32_t u32;
#define FG_GPU_VOTE_RELEASE 1
struct RpmLink { int open; };
static struct RpmLink l;
static uint64_t now = 1000;
static uint64_t held[4];
static unsigned sends, answer = 1, fail_at, opens = 1;
static uint64_t read_counter(void) { return now += 10; }
static uint64_t read_cntfrq(void) { return 19200000u; }
static int rpm_open_ms(struct RpmLink *k, unsigned ms) { (void)k; (void)ms; return (int)opens; }
static unsigned rpm_send_wait_status_unlocked(struct RpmLink *k, const u32 *p, unsigned words, unsigned seq, unsigned ms);
#include "gpu_votes.h"
static unsigned rpm_send_wait_status_unlocked(struct RpmLink *k, const u32 *p, unsigned words, unsigned seq, unsigned ms) {
  (void)k; (void)ms; assert(p[4] == seq || p[6] == 1); sends++;
  unsigned status = fail_at && sends == fail_at ? 3u : answer;
  int kind = fg_gv_kind(p, words);
  if (status == 1u && kind >= 0) held[kind] = p[11] | (words > 12 ? (uint64_t)p[12] << 32 : 0);
  return status;
}
static uint64_t page[512];
static volatile uint32_t *request = (volatile uint32_t *)((uint8_t *)page + FG_GV_REQUEST_OFFSET);
static volatile struct FgGvPage *out = (volatile struct FgGvPage *)((uint8_t *)page + FG_GV_OFFSET);
static unsigned long ms;
static void tick(unsigned by) { ms += by; fg_gv_tick(&l, page, ms); }
static int top(void) { return held[0] == 128 && held[1] == 416 && held[2] == 2042969 && held[3] == 4185000000ull; }
static unsigned own(unsigned kind, uint64_t value) {
  unsigned wide = kind == 3; static unsigned seq = 5; seq++;
  const u32 p[] = {wide ? 44u : 40u, 0, 0x00716572u, wide ? 36u : 32u, seq, 0, fg_gv_type[kind], 0, wide ? 16u : 12u,
                   fg_gv_key[kind], wide ? 8u : 4u, (u32)value, (u32)(value >> 32)};
  return fg_gv_send(&l, p, wide ? 13 : 12, seq, 500);
}
int main(void) {
  /* Nothing is sent before it is asked for; Radio's own votes pass as they are. */
  tick(1000); assert(!sends); assert(own(2, 200000) == 1 && held[2] == 200000);
  for (unsigned v = 0; v < 5; v++) if (v != 1) { *request = v; tick(10); assert(sends == 1); }
  *request = 1; tick(10);
  assert(sends == 5 && top() && out->status == 3 && !(out->serial & 1) && out->magic == FG_GV_MAGIC);
  for (int n = 0; n < 4; n++) assert(out->sent[n].status == 1 && out->sent[n].seq == out->sent[0].seq + n && out->sent[n].end > out->sent[n].begin);
  tick(100000); assert(sends == 5);
  /* Held: a lower vote of Radio's goes out as the held one, a higher one as it is. */
  assert(own(2, 0) == 1 && own(3, 100000000) == 1 && top()); assert(own(2, 3000000) == 1 && held[2] == 3000000); assert(own(2, 0) == 1 && top());
  assert(out->status == 3);
  /* A shape it cannot read, for a held resource, is not sent. */
  { const u32 p[12] = {40, 0, 0x00716572u, 32, 6, 0, fg_gv_type[2], 0, 12, fg_gv_key[2], 8, 0}; unsigned was = sends;
    assert(fg_gv_send(&l, p, 12, 6, 500) == 2u && sends == was); }
  /* Another resource, and another rail, are nobody's business here. */
  { const u32 p[12] = {40, 0, 0x00716572u, 32, 7, 0, 0x316b6c63u, 0, 12, 0x007a484bu, 4, 0}; assert(fg_gv_send(&l, p, 12, 7, 500) == 1 && top()); }
  /* A refused own vote leaves the supply unknown: not ready, then sent again. */
  answer = 2; assert(own(2, 5) == 2u); answer = 1; assert(out->status & FG_GV_FAILED && !(out->status & FG_GV_READY));
  tick(6000); assert(out->status == 3 && top());
  /* Let go: not ready first, Radio's own last values, in the reverse order. */
  own(3, 77); *request = 0; tick(6000);
  assert(out->status == 0 && !fg_gv_pinned && held[0] == 0 && held[1] == 0 && held[2] == 5 && held[3] == 77);
  assert(own(2, 9) == 1 && held[2] == 9);
  /* Silence while asking: three tries, then none, and never "ready". */
  *request = 1; answer = 3; unsigned was = sends; tick(6000); assert(sends == was + 1 && !(out->status & FG_GV_READY));
  tick(10); assert(sends == was + 1); for (int n = 0; n < 20; n++) tick(6000); assert(sends == was + 3);
  answer = 1; tick(6000); assert(!(out->status & FG_GV_READY)); /* until Radio starts again */
  /* It starts again: a clean state, asked anew; the third vote is lost once. */
  memset(&fg_gv, 0, sizeof fg_gv); fg_gv_page = 0; fg_gv_pinned = 0; memset(page, 0, sizeof page); *request = 1;
  fail_at = sends + 3; tick(6000); assert(!(out->status & FG_GV_READY)); tick(6000); assert(out->status == 3 && top());
  /* Letting go that fails keeps them pinned, and is tried again. */
  *request = 0; fail_at = sends + 2; tick(6000); assert(fg_gv_pinned && !(out->status & FG_GV_READY)); tick(6000); assert(!fg_gv_pinned);
  /* A processor that went silent holds Radio up three times, for one answer each. */
  *request = 1; tick(6000); assert(out->status == 3); *request = 0; answer = 3; was = sends;
  for (int n = 0; n < 100; n++) tick(6000);
  assert(sends == was + 3 && fg_gv_pinned && !(out->status & FG_GV_READY));
  /* Asked again, it starts over. */
  answer = 1; *request = 1; tick(6000); assert(out->status == 3 && top()); *request = 0; tick(6000); assert(!fg_gv_pinned);
  puts("GPU supply votes checks passed"); return 0;
}
