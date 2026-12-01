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
  // QEMU's four and the handset's eight: each on its own core.
  for (unsigned cores = SERVICE_CORES_NEEDED; cores <= 8; cores++) {
    assert(service_core(SERVICE_CORE_STORAGE, cores) == 2);
    assert(service_core(SERVICE_CORE_RADIO, cores) == 3);
    // Every other service stays with the Open Runtime.
    assert(service_core(0, cores) == 0);
  }
  // Never core 1 (the app in front) and never the same core for both.
  assert(SERVICE_CORE_STORAGE > 1 && SERVICE_CORE_RADIO > 1 && SERVICE_CORE_STORAGE != SERVICE_CORE_RADIO);
  // A core past the ones the kernel runs folds back to core 0.
  assert(service_core(5, 4) == 0);
  puts("service_core: ok");
  return 0;
}
