/* gpu_ceiling.h: every limit, every missing reading, and when votes are held. */
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "gpu_ceiling.h"
#define HZ 19200000u
static struct fg_gc g;
static volatile unsigned p[16];
static struct fg_gc_in i;
static void tick(unsigned ms) { i.now += (unsigned long long)HZ / 1000 * ms; i.battery_seq++; fg_gc_step(&g, p, &i); }
static void run(unsigned ms) { for (; ms >= 500; ms -= 500) tick(500); }
static void reset(void) {
  memset(&g, 0, sizeof g); memset((void *)p, 0, sizeof p);
  i = (struct fg_gc_in){.now = HZ, .hz = HZ, .healthy = 1, .valid = 1, .raw = 1, .mc = 45000, .cpu_valid = 1, .cpu_mc = 50000,
                        .battery_mc = 33000, .supply = 1, .grade_top = 2, .period_us = 16667};
}
/* To the top: ten good seconds, then fifteen more. */
static void top(void) { reset(); tick(500); run(26000); assert(p[2] == 2 && !p[3]); }
static void falls(unsigned why) { tick(500); assert(p[2] == 0 && (p[3] & why)); }

static void limits(void) {
  reset(); tick(500); assert(p[2] == 0 && p[3] == FG_GC_COOLING);
  run(9500); assert(p[2] == 0); tick(500); assert(p[2] == 1);
  tick(500); run(14500); assert(p[2] == 1); tick(500); assert(p[2] == 2);
  /* Half an hour at the soak's own temperatures changes nothing, nor do two. */
  i.mc = 58400; i.battery_mc = 37000; i.cpu_mc = 70000; run(7200000); assert(p[2] == 2 && !g.trips);
  /* Warm: one step, after a second. A single reading is not warm. */
  top(); i.mc = 62000; tick(500); i.mc = 61900; tick(500); i.mc = 62000; tick(500); tick(500); assert(p[2] == 2);
  tick(500); assert(p[2] == 1 && p[3] & FG_GC_WARM);
  i.mc = 58100; run(60000); assert(p[2] == 1); i.mc = 58000; run(15500); assert(p[2] == 2);
  top(); i.cpu_mc = 80000; run(1500); assert(p[2] == 1);
  top(); i.battery_mc = 41000; run(1500); assert(p[2] == 1); i.battery_mc = 40001; run(60000); assert(p[2] == 1);
  /* Hot: at once. */
  top(); i.mc = 64999; tick(500); assert(p[2] == 2); i.mc = 65000; falls(FG_GC_HOT_GPU);
  i.mc = 60001; run(60000); assert(p[2] == 0); i.mc = 60000; run(10500); assert(p[2] == 1);
  top(); i.cpu_mc = 85000; falls(FG_GC_HOT_CPU);
  top(); i.battery_mc = 43000; falls(FG_GC_HOT_BATTERY); i.battery_mc = 42001; run(120000); assert(p[2] == 0);
  i.battery_mc = 42000; run(10500); assert(p[2] == 1);
}
static void readings(void) {
  top(); i.valid = 0; falls(FG_GC_INVALID); i.valid = 1; run(10000); assert(p[2] == 0); run(1000); assert(p[2] == 1);
  top(); i.healthy = 0; falls(FG_GC_INVALID);
  top(); i.cpu_valid = 0; falls(FG_GC_CPU_MISSING);
  top(); i.cpu_mc = -204800; falls(FG_GC_CPU_MISSING); /* impossible */
  top(); i.cpu_mc = 0; falls(FG_GC_CPU_MISSING);
  top(); i.cpu_mc = 125001; falls(FG_GC_CPU_MISSING);
  top(); i.battery_mc = 0; falls(FG_GC_BATTERY_MISSING);
  top(); i.battery_mc = (int)0x80000000u; falls(FG_GC_BATTERY_MISSING); /* gauge.rs: none */
  /* Power stopped: its last word stays, its count does not move. */
  top(); for (unsigned n = 0; n < 20; n++) { i.battery_seq--; tick(500); assert(p[2] == 2); }
  i.battery_seq--; falls(FG_GC_BATTERY_MISSING); run(10500); assert(p[2] == 1);
  /* Nobody looked for a while. */
  top(); tick(1501); assert(p[2] == 0 && p[3] & FG_GC_STALE);
  /* A counter that goes back, or another rate, is final. */
  top(); i.now -= HZ; fg_gc_step(&g, p, &i); assert(!p[2] && p[3] & FG_GC_CLOCK); run(600000); assert(!p[2]);
  top(); i.hz = HZ / 2; falls(FG_GC_CLOCK); i.hz = HZ; run(600000); assert(!p[2]);
  top(); i.hz = 0; fg_gc_step(&g, p, &i); assert(!p[2] && p[3] & FG_GC_CLOCK);
}
static void words(void) {
  /* The page as the GPU service reads it: gpu_ceiling.rs checks the same words. */
  static const unsigned page[16] = {106, 0x47434c31, 2, 0, 45000, 0x2001c2, 1, 518400000, 0, 19200000, 16667, 50000, 1500, 33000, 0, 1};
  reset(); i.now = 0; i.raw = 0x2001c2; i.hz = HZ; i.now = HZ / 2; run(26500);
  for (unsigned n = 0; n < 16; n++) assert(p[n] == page[n]);
}
static void trips(void) {
  /* Every trip within ten minutes of the last doubles the wait, to 160 s. */
  static const unsigned wait[] = {10, 20, 40, 80, 160, 160};
  top();
  for (unsigned n = 0; n < 6; n++) {
    i.mc = 66000; run(5000); assert(p[2] == 0 && g.trips == n + 1);
    i.mc = 50000; tick(500); run(wait[n] * 1000 - 500); assert(p[2] == 0); tick(500); assert(p[2] == 1);
  }
  run(600000); i.mc = 66000; tick(500); i.mc = 50000; tick(500); run(10000); assert(p[2] == 1);
  /* After ten cool minutes a missing reading waits ten seconds, not 160. */
  top(); for (unsigned n = 0; n < 5; n++) { i.mc = 66000; tick(500); i.mc = 50000; run(170000); }
  assert(g.wait_ms == 160000); run(600000); i.valid = 0; tick(500); i.valid = 1; tick(500); run(10000); assert(p[2] == 1);
  /* A phone that is warm at the top and cool below it: each return waits longer. */
  { static const unsigned back[] = {15, 30, 60, 120, 240, 240};
    top();
    for (unsigned n = 0; n < 6; n++) {
      i.mc = 62500; run(1500); assert(p[2] == 1);
      i.mc = 57000; tick(500); run(back[n] * 1000 - 500); assert(p[2] == 1); tick(500); assert(p[2] == 2);
    }
    i.mc = 57000; run(660000); i.mc = 62500; run(1500); i.mc = 57000; tick(500); run(15000); assert(p[2] == 2 && !g.trips);
    /* Nor does an old wait lengthen the way back from a trip much later. */
    for (unsigned n = 0; n < 5; n++) { i.mc = 62500; run(1500); i.mc = 57000; run(260000); }
    assert(g.warm_ms == 240000 && p[2] == 2); run(600000);
    i.mc = 66000; tick(500); i.mc = 50000; tick(500); run(26000); assert(p[2] == 2); }
  /* Bouncing around the limit is one trip, and never opens. */
  top(); for (unsigned n = 0; n < 500; n++) { i.mc = n & 1 ? 66000 : 60000; tick(500); assert(p[2] == 0 || !n); }
  assert(g.trips == 1);
}
static void supply_and_grade(void) {
  top(); i.supply = 0; falls(FG_GC_NO_SUPPLY); i.supply = 1; tick(500); assert(p[2] == 2); /* heat is judged apart */
  top(); i.grade_top = 1; tick(500); assert(p[2] == 1 && p[3] & FG_GC_GRADE); i.grade_top = 0; tick(500); assert(p[2] == 0);
  assert(fg_gc_grade(0xeb) == 2 && fg_gc_grade(0xd8) == 1 && fg_gc_grade(0x9d) == 1 && fg_gc_grade(0x7f) == 1);
  for (unsigned b = 0; b < 256; b++) if (b != 0xeb && b != 0xd8 && b != 0x9d && b != 0x7f) assert(!fg_gc_grade(b));
  top(); i.rehearse_mc = 20000; falls(FG_GC_HOT_GPU); assert(p[4] == 45000 && !(p[0] & 1));
}
static void votes(void) {
  struct fg_gv v = {0};
  struct fg_gv_in q = {.now = HZ, .hz = HZ, .release = 1, .acked = 1};
#define V(ms) (q.now += (unsigned long long)HZ / 1000 * (ms), fg_gv_step(&v, &q))
  assert(!V(5) && !v.request);                         /* never asked for by itself */
  q.interest = 1; q.acked = 0; assert(!V(5) && v.request); q.acked = 1; assert(V(5));
  q.interest = 0; assert(V(5)); assert(V(29990));       /* 30 s of quiet */
  assert(!V(20) && v.request);                          /* closed first */
  assert(!V(490) && v.request); assert(!V(20) && !v.request); /* then let go */
  q.interest = 1; assert(V(5) && v.request);
  /* A clock that is still up, or moving, keeps them, whenever that is seen. */
  q.interest = 0; assert(V(5)); V(30001); assert(v.closing); q.state = 0x10; assert(V(400) && v.request); assert(V(60000));
  q.state = 0; assert(V(5)); V(30001); q.interest = 1; assert(V(5) && v.request);
  /* Without the option they stay. */
  q.interest = 0; q.release = 0; for (unsigned n = 0; n < 1000; n++) assert(V(1000) && v.request);
  q.acked = 0; assert(!V(5));
}
static void wakes(void) {
  assert(!fg_gc_wake(0, 0) && !fg_gc_wake(0, 0x300));  /* idle at the base: left alone */
  assert(fg_gc_wake(1, 0) && fg_gc_wake(0x10, 0) && fg_gc_wake(0, 0x10) && fg_gc_wake(0, 0x20) && fg_gc_wake(0, 1));
}
int main(void) { limits(); readings(); words(); wakes(); trips(); supply_and_grade(); votes(); puts("GPU ceiling checks passed"); return 0; }
