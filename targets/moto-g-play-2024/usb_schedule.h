#pragma once

/* A notification-driven USB worker may preempt the services on core 0.
 * Without the timekeeper it polls: seL4_Yield only shares the CPU with
 * threads at the same priority, so retain the supervisor's polling tier. */
static inline unsigned fg_usb_priority(unsigned timekeeper_ready, unsigned polling_priority) {
  return timekeeper_ready ? 160u : polling_priority;
}

/* No interrupt reaches the USB worker: the timekeeper wakes it. While a
 * computer talks to the phone (an event in the last second) that is on every
 * pass of the timekeeper; otherwise every 5 ms, and every 40 ms while the
 * phone rests, which is soon enough for a cable's first reset. */
enum { FG_USB_IDLE_MS = 5, FG_USB_REST_MS = 40 };

static inline unsigned fg_usb_wait(unsigned rest) { return rest ? FG_USB_REST_MS : FG_USB_IDLE_MS; }

static inline int fg_usb_due(unsigned long long now, unsigned long long woken, unsigned long long event,
                             unsigned long long hz, unsigned rest) {
  if (event && now - event < hz) return 1;
  /* Half a millisecond early counts: the timer is programmed for that moment. */
  return now - woken + hz / 2000u >= hz / 1000u * fg_usb_wait(rest);
}
