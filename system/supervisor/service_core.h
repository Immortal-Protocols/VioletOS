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
// With four cores or more each gets one of the background apps' cores
// (runtime/open/cores.rs: 2 and up), at the same priority as those apps
// (100), round robin with them; the supervisor's load meters cover both
// cores (loadmeter.h), so Power's governor sees the work. With fewer cores
// they stay on core 0, as before.
//
// Pure, so a host test can include it (tests/service_core_test.c, make test-unit).
#pragma once

enum { SERVICE_CORE_STORAGE = 2, SERVICE_CORE_RADIO = 3, SERVICE_CORES_NEEDED = 4 };

// `wanted` (0, or one of the cores above) on a kernel running `cores` cores.
static inline unsigned service_core(unsigned wanted, unsigned cores) {
  return cores >= SERVICE_CORES_NEEDED && wanted < cores ? wanted : 0;
}
