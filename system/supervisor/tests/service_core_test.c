// service_core.h: Storage and Radio leave core 0 only with four cores or more.
#include <assert.h>
#include <stdio.h>
#include "../service_core.h"

int main(void) {
  // One, two or three cores (the 32-bit image's default is one): all on core 0.
  for (unsigned cores = 0; cores < SERVICE_CORES_NEEDED; cores++) {
    assert(service_core(SERVICE_CORE_STORAGE, cores) == 0);
    assert(service_core(SERVICE_CORE_RADIO, cores) == 0);
  }
#ifdef VIOLET_FOGONA
  // The Moto G Play's eight: the Cortex-A53s 5 and 6, leaving the A73s 2-4
  // to the app in front; with too few cores, core 0.
  assert(service_core(SERVICE_CORE_STORAGE, 8) == 5);
  assert(service_core(SERVICE_CORE_RADIO, 8) == 6);
  assert(service_core(SERVICE_CORE_STORAGE, 4) == 0);
  assert(service_core(0, 8) == 0);
  // The Open Runtime and the services that wait on it: the A73 1, with all
  // eight cores; Display and Touch + their SPIs split onto A73 2 and 3; with
  // fewer than eight cores, core 0 as before.
  assert(service_core(SERVICE_CORE_RUNTIME, 8) == 1);
  assert(service_core(SERVICE_CORE_DISPLAY, 8) == 2);
  assert(service_core(SERVICE_CORE_TOUCH, 8) == 3);
  assert(service_core(SERVICE_CORE_RUNTIME, 4) == 0);
  assert(service_core(SERVICE_CORE_DISPLAY, 4) == 0);
  assert(service_core(SERVICE_CORE_TOUCH, 4) == 0);
  assert(service_core(SERVICE_CORE_RUNTIME, 1) == 0);
  assert(service_core(SERVICE_CORE_DISPLAY, 1) == 0);
  assert(service_core(SERVICE_CORE_TOUCH, 1) == 0);
  assert(SERVICE_CORE_DISPLAY > 1 && SERVICE_CORE_TOUCH > 1 &&
         SERVICE_CORE_DISPLAY != SERVICE_CORE_TOUCH &&
         SERVICE_CORE_DISPLAY != SERVICE_CORE_STORAGE &&
         SERVICE_CORE_DISPLAY != SERVICE_CORE_RADIO &&
         SERVICE_CORE_TOUCH != SERVICE_CORE_STORAGE &&
         SERVICE_CORE_TOUCH != SERVICE_CORE_RADIO);
#else
  // Everywhere else the Open Runtime stays on core 0.
  assert(SERVICE_CORE_RUNTIME == 0 && service_core(SERVICE_CORE_RUNTIME, 8) == 0);
  assert(SERVICE_CORE_DISPLAY == 0 && service_core(SERVICE_CORE_DISPLAY, 8) == 0);
  assert(SERVICE_CORE_TOUCH == 0 && service_core(SERVICE_CORE_TOUCH, 8) == 0);
  // QEMU's four and the handset's eight: each on its own core.
  for (unsigned cores = SERVICE_CORES_NEEDED; cores <= 8; cores++) {
    assert(service_core(SERVICE_CORE_STORAGE, cores) == 2);
    assert(service_core(SERVICE_CORE_RADIO, cores) == 3);
    // Every other service stays with the Open Runtime.
    assert(service_core(0, cores) == 0);
  }
#endif
  // Never core 1 (the app in front) and never the same core for both.
  assert(SERVICE_CORE_STORAGE > 1 && SERVICE_CORE_RADIO > 1 && SERVICE_CORE_STORAGE != SERVICE_CORE_RADIO);
  // A core past the ones the kernel runs folds back to core 0.
  assert(service_core(5, 4) == 0);
  puts("service_core: ok");
  return 0;
}
