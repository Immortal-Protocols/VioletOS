/* power.inc against the message RAM: a Radio that was started again must not
 * touch the power processor's link, whoever asks (memory.h, FG_WLAN_LEFT). */
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "memory.h"
typedef uint32_t u32;
typedef uint64_t u64;
static uint64_t page[512];
#undef FG_WLAN_HANDOFF
#define FG_WLAN_HANDOFF ((uintptr_t)page)
static u32 ram[0x7000 / 4];
static unsigned reads, writes, bells;
static u64 now;
static u32 *at(u64 a) { assert(a >= 0x045f0000u && a < 0x045f7000u && !(a & 3)); return &ram[(a - 0x045f0000u) / 4]; }
static u32 rd32(u64 a) { reads++; return *at(a); }
static void wr32(u64 a, u32 v) { if (a == 0x0f111008u) { bells++; return; } writes++; *at(a) = v; }
static u64 read_counter(void) { return now += 1000; }
static u64 read_cntfrq(void) { return 19200000u; }
static void live_usb_poll(void) {}
static void live_modem_log(const char *s, unsigned long v) { (void)s; (void)v; }
#include "power.inc"
static void fresh(uint32_t ready) {
  memset(page, 0, sizeof page); memset(ram, 0, sizeof ram); reads = writes = bells = 0;
  const u32 toc[] = {0x67727430u, 2, 0x61703272u, 0, 1024, 0x72326170u, 2048, 1024};
  memcpy(at(RPM_TOC), toc, sizeof toc);
  ((volatile struct FgWlanHandoff *)page)->ready = ready;
}
int main(void) {
  volatile u32 *request = (volatile u32 *)((uint8_t *)page + FG_GV_REQUEST_OFFSET);
  fresh(FG_WLAN_LEFT); *request = 1;
  for (unsigned ms = 1; ms < 60000; ms += 500) fg_gpu_votes_tick(ms);
  assert(!fg_ipa_clock_vote(1) && !fg_ipa_clock_vote(0) && !wlan_power_rails());
  assert(!reads && !writes && !bells && !link.peer);
  assert(!(fg_gv.status & FG_GV_READY) && !fg_gv_pinned);
  /* The same calls do reach it on a first start, and where there is no modem. */
  const uint32_t first[] = {FG_WLAN_READY, 0};
  for (unsigned i = 0; i < 2; i++) { fresh(first[i]); assert(!fg_ipa_clock_vote(1) && writes && bells); }
  puts("power_left: ok"); return 0;
}
