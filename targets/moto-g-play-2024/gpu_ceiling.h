#ifndef FG_GPU_CEILING_H
#define FG_GPU_CEILING_H
/* The highest GPU step the supervisor allows, and why. It knows nothing of
 * games: heat, the battery, the supply votes and the chip's speed grade only.
 * The supervisor writes the page, the GPU service can only read it, and a page
 * that stops changing counts as 320 MHz there after 1.5 s (gpu_governor.rs).
 *
 *   step 2 -> 1   GPU 62 C or CPU 80 C for a second, battery 41 C
 *   any -> 0      GPU 65 C, CPU 85 C, battery 43 C, or a reading that is
 *                 missing, late or impossible (a battery at 0 C or below
 *                 too: nobody has tried a cold one): at once
 *   0 -> 1        10 s of good, cool readings; after a second trip within ten
 *                 minutes 20 s, then 40, 80 and 160 s
 *   1 -> 2        15 s at GPU 58 C, CPU 75 C, battery 40 C or below; after a
 *                 second warm step down within ten minutes 30 s, then 60, 120
 *                 and 240 s
 *
 * The die cools within seconds and the phone takes a quarter of an hour, so a
 * temperature alone would let a hot phone cycle: hence the growing waits. */
#define FG_GC_MAGIC 0x47434c31u
#define FG_GC_AGE_MS 1500u
#define FG_GC_BATTERY_MS 10000u
#define FG_GC_AGAIN_MS 600000u
enum { FG_GC_INVALID = 1, FG_GC_STALE = 2, FG_GC_CPU_MISSING = 4, FG_GC_HOT_GPU = 8, FG_GC_HOT_CPU = 16,
       FG_GC_HOT_BATTERY = 32, FG_GC_BATTERY_MISSING = 64, FG_GC_CLOCK = 128, FG_GC_WARM = 256,
       FG_GC_NO_SUPPLY = 512, FG_GC_GRADE = 1024, FG_GC_COOLING = 2048 };
struct fg_gc {
  unsigned long long last, cool, warm, tripped, battery_at;
  unsigned long long warmed;
  unsigned hz, cap, wait_ms, warm_ms, trips, hot, bad_clock, battery_seq;
};
struct fg_gc_in {
  unsigned long long now;
  unsigned hz, healthy, valid, raw, cpu_valid, battery_seq, supply, grade_top, period_us;
  int mc, cpu_mc, battery_mc;
  int rehearse_mc; /* development: act as if the GPU were this much hotter */
};
/* The top step a speed grade was sold for. The three steps are the same on
 * every grade that has them; an unknown grade gets none. */
static unsigned fg_gc_grade(unsigned bin) {
  if (bin == 0xebu) return 2u;                                        /* 1,114.8 MHz */
  if (bin == 0xd8u || bin == 0x9du || bin == 0x7fu) return 1u;        /* tops below it, 600 MHz listed */
  return 0u;
}
static int fg_gc_for(unsigned long long *since, unsigned long long now, unsigned long long span, int yes) {
  if (!yes) { *since = 0; return 0; }
  if (!*since) *since = now;
  return now - *since >= span;
}
static void fg_gc_step(struct fg_gc *g, volatile unsigned *p, const struct fg_gc_in *i) {
  unsigned long long now = i->now, ms = i->hz / 1000u;
  unsigned why = 0, seq = p[0];
  int gpu = i->mc + i->rehearse_mc;
  if (!i->hz || (g->hz && g->hz != i->hz) || now < g->last) g->bad_clock = 1;
  if (g->bad_clock) why |= FG_GC_CLOCK;
  if (!i->valid || !i->healthy) why |= FG_GC_INVALID;
  if (g->last && now > g->last && now - g->last > ms * FG_GC_AGE_MS) why |= FG_GC_STALE;
  if (!i->cpu_valid || i->cpu_mc <= 0 || i->cpu_mc > 125000) why |= FG_GC_CPU_MISSING;
  /* Power counts its readings; the same count for ten seconds is no reading. */
  if (i->battery_seq != g->battery_seq) { g->battery_seq = i->battery_seq; g->battery_at = now; }
  if (!g->battery_at || now - g->battery_at > ms * FG_GC_BATTERY_MS || i->battery_mc <= 0) why |= FG_GC_BATTERY_MISSING;
  unsigned bad = why, hot = 0;
  if (i->valid && gpu >= 65000) hot |= FG_GC_HOT_GPU;
  if (i->cpu_valid && i->cpu_mc >= 85000) hot |= FG_GC_HOT_CPU;
  if (i->battery_mc >= 43000) hot |= FG_GC_HOT_BATTERY;
  why |= hot;
  /* Ten minutes without heat: a missing reading waits the shortest time again. */
  if (!g->wait_ms || !g->tripped || now - g->tripped >= ms * FG_GC_AGAIN_MS) g->wait_ms = 10000u;
  if (!g->warm_ms || !g->warmed || now - g->warmed >= ms * FG_GC_AGAIN_MS) g->warm_ms = 15000u;
  if (hot && !g->hot) {
    int again = g->tripped && now - g->tripped < ms * FG_GC_AGAIN_MS;
    g->wait_ms = !again ? 10000u : g->wait_ms < 80000u ? g->wait_ms * 2u : 160000u;
    g->trips++;
    g->hot = 1;
  }
  if (hot) g->tripped = now;
  if (bad || hot) {
    g->cap = 0; g->cool = g->warm = 0;
  } else if (g->cap == 0) {
    int cool = gpu <= 60000 && i->cpu_mc <= 80000 && i->battery_mc <= 42000;
    if (fg_gc_for(&g->cool, now, ms * g->wait_ms, cool)) { g->cap = 1; g->cool = g->warm = 0; g->hot = 0; }
    else why |= FG_GC_COOLING;
  } else if (g->cap == 1) {
    int cool = gpu <= 58000 && i->cpu_mc <= 75000 && i->battery_mc <= 40000;
    if (fg_gc_for(&g->cool, now, ms * g->warm_ms, cool)) { g->cap = 2; g->cool = 0; }
    else why |= FG_GC_WARM;
  } else {
    int warm = gpu >= 62000 || i->cpu_mc >= 80000 || i->battery_mc >= 41000;
    if (fg_gc_for(&g->warm, now, ms * 1000u, warm)) {
      int again = g->warmed && now - g->warmed < ms * FG_GC_AGAIN_MS;
      g->warm_ms = !again ? 15000u : g->warm_ms < 120000u ? g->warm_ms * 2u : 240000u;
      g->warmed = now;
      g->cap = 1; g->cool = g->warm = 0; why |= FG_GC_WARM;
    }
  }
  g->last = now; g->hz = i->hz;
  unsigned level = g->cap;
  if (level > i->grade_top) { level = i->grade_top; why |= FG_GC_GRADE; }
  if (!i->supply) { level = 0; why |= FG_GC_NO_SUPPLY; }
  __atomic_store_n(p, seq | 1u, __ATOMIC_RELAXED);
  __atomic_thread_fence(__ATOMIC_SEQ_CST);
  p[1] = FG_GC_MAGIC; p[2] = level; p[3] = why; p[4] = (unsigned)i->mc; p[5] = i->raw; p[6] = i->valid;
  p[7] = (unsigned)now; p[8] = (unsigned)(now >> 32); p[9] = i->hz; p[10] = i->period_us;
  p[11] = (unsigned)i->cpu_mc; p[12] = FG_GC_AGE_MS; p[13] = (unsigned)i->battery_mc; p[14] = g->trips; p[15] = i->supply;
  __atomic_store_n(p, (seq + 2u) & ~1u, __ATOMIC_RELEASE);
}

/* The GPU service's two words say whether it must look again without being
 * called: the clock is up or moving, a step is wished for, or it holds the
 * supply for a game that may have stopped. */
static int fg_gc_wake(unsigned state, unsigned said) { return state || (said & 0x31u); }

/* When to hold the supply votes. They are asked for when the GPU service first
 * has a use for them, and given back 30 s after the last use if `release`.
 * Giving back: close the ceiling, wait half a second, and only if the GPU still
 * says 320 MHz let the votes go. The service says "moving" before it reads the
 * ceiling, so it cannot start up in between. */
struct fg_gv { unsigned long long quiet, closing; unsigned request; };
struct fg_gv_in { unsigned long long now; unsigned hz, interest, state, release, acked; };
/* Returns whether the ceiling may count on the supply. */
static unsigned fg_gv_step(struct fg_gv *g, const struct fg_gv_in *i) {
  unsigned long long ms = i->hz / 1000u;
  if (i->interest) { g->request = 1; g->quiet = g->closing = 0; }
  else if (g->request && i->state) g->quiet = g->closing = 0;
  else if (g->request && i->release) {
    if (fg_gc_for(&g->quiet, i->now, ms * 30000u, 1)) {
      if (!g->closing) g->closing = i->now;
      else if (i->now - g->closing >= ms * 500u) { g->request = 0; g->quiet = g->closing = 0; }
    }
  }
  return g->request && !g->closing && i->acked;
}
#endif
