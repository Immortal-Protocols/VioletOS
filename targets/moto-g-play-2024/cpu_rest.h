#pragma once

/* The CPU clusters' operating point (the OSM's table index), decided here so
 * the host tests it (tests/integration/scenarios/usb_access.rs).
 *
 * Awake, both clusters run at their top point unless they are hot. Nothing on
 * this board powers an idle core down (the kernel's idle thread is a WFI),
 * so with the screen off the clusters would sit at the top point's voltage
 * all night. Power says when the phone rests (the screen off and no wake
 * lock held: telemetry word FG_POWER_REST, targets/moto-g-play-2024/power.rs
 * `publish`); the clusters then take the lowest point, and the top again the
 * moment it does not. Measured on the phone without the radio: 168 mA there,
 * 184 at the middle point (services/power/README.md). */
enum { FG_POWER_REST = 18 };

static inline unsigned fg_osm_target(unsigned lut_len, unsigned level, unsigned rest) {
  if (lut_len <= 1u || level >= 2u || rest) return 0u;
  if (level == 1u) return lut_len / 2u;
  return lut_len - 1u;
}

/* Whether the guard looks now: twice a second for the temperature, and at
 * once when the rest changed, so the screen never comes on at the slow point. */
static inline int fg_cpu_guard_due(unsigned long long last, unsigned long long now, unsigned long long hz,
                                   unsigned rest_was, unsigned rest) {
  return !last || now - last >= hz / 2u || rest_was != rest;
}
