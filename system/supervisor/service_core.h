// The core a service's thread runs on (supervisor.c prepare_process).
//
// Core 0 holds the Open Runtime's loop (150), the services that run only
// while that loop waits for their answer (the network bridge, Bluetooth,
// Display, Files, Touch), Power and this supervisor (a sleep parks every
// other core and makes its steps on core 0, suspend.h). Storage and Radio
// work on their own: Storage's write-back, with XTS-AES and the integrity
// tags, and Radio's lwIP and Wi-Fi. At 100 on core 0 they ran only when the
// loop let them, so while an app kept the loop busy (a browser's 3,000 calls
// a second) the requests the loop was waiting for queued behind it.
//
// USB Diagnostics and Camera also work on their own, polling their
// hardware. With them on core 0, each time the Open Runtime stepped aside
// for the services there (runtime/open/cores.rs RELIEF_NS, about 150 times a
// second under a browser-shaped load) it lost 1.3 ms instead of 80 us, a
// sixth of its time; on the Moto G Pure, moving them to Storage's core took
// the load's round trips at the 99th percentile from 24 ms to 6 ms and a
// cheap call from another app from 10 ms to 1 ms (tools/loop_bench.py --moto,
// November 30, 2026). Audio stays on core 0: it shares nothing with
// background apps there, and moving it changed the relief by 65 us.
//
// With four cores or more each gets one of the background apps' cores
// (runtime/open/cores.rs: 2 and up), at the same priority as those apps
// (100), round robin with them; the supervisor's load meters cover both
// cores (loadmeter.h), so Power's governor sees the work. With fewer cores
// they stay on core 0, as before.
//
// Pure, so a host test can include it (tests/service_core_test.c, make test-unit).
#pragma once

#ifdef VIOLET_FOGONA
// The Moto G Play's SM6225 starts its Cortex-A73s first (loader head.S:
// logical cores 1-4; 0 and 5-7 are Cortex-A53s). Storage and Radio go to the
// A53s 5 and 6, so the app in front's processes get the A73s 2-4
// (runtime/open/cores.rs `BIG_FIRST`). With fewer than seven cores they fold
// to core 0 like any service.
//
// The Open Runtime's loop answers every call and page fault of every app, so
// there it runs on the A73 1, and with it every service that works only
// while the loop waits for it (Touch, Display, Files, the process manager,
// the network bridge, Bluetooth, the Sentinel): on the A53 0 the loop was
// the browser's bottleneck. Core 0 keeps this supervisor, Power and Audio.
// The app in front then runs on the A73 4 (runtime/open/sys.rs).
enum { SERVICE_CORE_STORAGE = 5, SERVICE_CORE_RADIO = 6, SERVICE_CORE_RUNTIME = 1,
       SERVICE_CORE_DISPLAY = 2, SERVICE_CORE_TOUCH = 3,
       SERVICE_CORES_NEEDED = 4, SERVICE_RUNTIME_CORES_NEEDED = 8 };
#else
enum { SERVICE_CORE_STORAGE = 2, SERVICE_CORE_RADIO = 3, SERVICE_CORE_RUNTIME = 0,
       SERVICE_CORE_DISPLAY = 0, SERVICE_CORE_TOUCH = 0,
       SERVICE_CORES_NEEDED = 4, SERVICE_RUNTIME_CORES_NEEDED = 4 };
#endif

// `wanted` (0, or one of the cores above) on a kernel running `cores` cores.
static inline unsigned service_core(unsigned wanted, unsigned cores) {
  if (wanted &&
      (wanted == SERVICE_CORE_RUNTIME || wanted == SERVICE_CORE_DISPLAY ||
       wanted == SERVICE_CORE_TOUCH) &&
      cores < SERVICE_RUNTIME_CORES_NEEDED) return 0;
  return cores >= SERVICE_CORES_NEEDED && wanted < cores ? wanted : 0;
}
