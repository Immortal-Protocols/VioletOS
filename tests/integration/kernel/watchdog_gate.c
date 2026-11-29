// The shipped watchdog gate (platform/sel4/include/watchdog_gate.h), for
// the model of core 0 in scenarios/corewait.rs.
#include "watchdog_gate.h"
int violet_watchdog_gate_open(struct watchdog_gate *g, uint32_t beat, uint32_t now, uint32_t limit) {
  return watchdog_gate_open(g, beat, now, limit);
}
unsigned violet_watchdog_gate_ms(void) { return WATCHDOG_GATE_MS; }
