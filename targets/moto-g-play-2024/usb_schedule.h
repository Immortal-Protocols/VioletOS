#pragma once

/* A notification-driven USB worker may preempt the services on core 0.
 * Without the timekeeper it polls: seL4_Yield only shares the CPU with
 * threads at the same priority, so retain the supervisor's polling tier. */
static inline unsigned fg_usb_priority(unsigned timekeeper_ready, unsigned polling_priority) {
  return timekeeper_ready ? 160u : polling_priority;
}
