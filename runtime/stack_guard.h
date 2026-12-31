// The stack protector of a service's C (-fstack-protector-strong, which
// image/packages/violet_arch.py service_c gives every C object linked into an
// AArch64 package): a function that has an array, or gives away a local's
// address, keeps __stack_chk_guard above its locals and compares it before it
// returns. Included by transport.c, which every package links, so each process
// has its own value. The kernel, the loader, the supervisor and Rust code do
// not use it.
#include <stdint.h>
uintptr_t __stack_chk_guard;
// A process's own fault, as a Rust panic's (brk): the supervisor applies its
// policy for that component. Nothing is said first, on a stack that is wrong.
__attribute__((noreturn, used)) void __stack_chk_fail(void) { __builtin_trap(); }
// VioletOS has no random source this early (the runtime's is made later, and
// is another process's). The value comes from the counter at this process's
// start and from how long loops that depend on it take: it differs from boot
// to boot and process to process, but it is not a secret a cryptographer would
// accept, and code that can read this process's memory has it anyway. It stops
// an overrun that does not know it. The lowest byte is 0, so that a string
// copy cannot write the value back and a string read stops before it.
static inline __attribute__((always_inline)) uintptr_t stack_guard_mix(uint64_t h, uint64_t sample) {
  h = (h ^ sample) * 0x9e3779b97f4a7c15ull;
  return (uintptr_t)(h ^ h >> 29);
}
static inline __attribute__((always_inline)) uint64_t stack_guard_counter(void) {
  uint64_t t;
#if defined(__aarch64__)
  __asm__ volatile("isb\n\tmrs %0, cntvct_el0" : "=r"(t));
#elif defined(__arm__)
  __asm__ volatile("isb\n\tmrrc p15, 1, %Q0, %R0, c14" : "=r"(t));
#else
  t = __builtin_ia32_rdtsc(); // image/packages/test_stack_guard.py on a PC
#endif
  return t;
}
// Once in a process's life: other threads may be inside functions that saved
// the value when the supervisor starts the first thread again.
static inline __attribute__((always_inline)) void stack_guard_init(unsigned identity) {
  if (__stack_chk_guard) return;
  uint64_t h = identity + 1;
  for (unsigned i = 0; i < 32; i++) {
    h = stack_guard_mix(h, stack_guard_counter());
    for (unsigned n = h >> 58; n; n--) __asm__ volatile("");
  }
  __stack_chk_guard = (uintptr_t)(h | 0x100) & ~(uintptr_t)0xff;
}
