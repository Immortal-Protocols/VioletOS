/* An app that does what most apps do most of the time: nothing, waiting
 * (tools/measure_rt, docs/open-runtime-instances.md). It says when main()
 * began, so the harness can time a launch, then waits in poll() for ever. */
#include <poll.h>
#include <stdio.h>
#include <time.h>
int main(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  printf("rtidle: main mono_ns=%lld\n", (long long)t.tv_sec * 1000000000LL + t.tv_nsec);
  fflush(stdout);
  for (;;) poll(0, 0, -1);
}
