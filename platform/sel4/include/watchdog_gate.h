#pragma once
// Whether Touch may kick the SoC watchdog (platform/sel4/board/watchdog.c).
//
// Touch kicks TOPRGU when it serves a request, and its requests come from
// the Open Runtime's loop through Display (runtime/open/mod.rs, every 500 ms
// while the open apps are in front). That chain says nothing about the
// supervisor: with the supervisor's loop stopped (blocked in a call,
// parked in stop(), or kept off core 0 by threads above it), every
// request USB Diagnostics hands it waits for good and the phone answers
// nothing, yet the watchdog stays fed and never resets it. So the
// supervisor's health tick (every 100 ms; while frozen, every 500 ms)
// counts a heartbeat into a word Touch reads (supervisor.c
// TOUCH_HEARTBEAT, in Touch's ring page), and Touch stops kicking once
// it has not moved for WATCHDOG_GATE_MS: the watchdog then resets the
// phone instead of leaving it hung. A heartbeat of 0 is a supervisor that
// has not started one (its boot, an older image): kicks go on as before.
//
// Pure, so tests/integration links it into its model of core 0
// (scenarios/corewait.rs).
#include <stdint.h>

// Longer than anything the supervisor's loop legitimately spends away from
// its tick (an update's digest, a catalog commit, a flush before a reset),
// shorter than the hour a phone could otherwise stay hung.
enum { WATCHDOG_GATE_MS = 30000 };

struct watchdog_gate {
  uint32_t seen;   // the heartbeat when it last moved
  uint32_t since;  // ticks() then
};

// `beat` read now, at `now` (ticks); `limit` in ticks. 1: kick.
static inline int watchdog_gate_open(struct watchdog_gate *g, uint32_t beat, uint32_t now, uint32_t limit) {
  if (!beat || beat != g->seen) {
    g->seen = beat;
    g->since = now;
    return 1;
  }
  return now - g->since < limit;
}
