// Zeroing memory that held a key or a passcode, for C. A plain memset just
// before the memory goes away is a dead store, and the compiler may drop it.
// The Rust form is services/storage/crypt/wipe.rs; tools/test_secret_wipes.py
// checks both. (Code built with hostap has its forced_memzero.)
#ifndef VIOLET_WIPE_H
#define VIOLET_WIPE_H
#include <stddef.h>
static inline void violet_wipe(void *p, size_t n) {
  volatile unsigned char *b = p;
  while (n--)
    *b++ = 0;
  __asm__ volatile("" ::: "memory");
}
#endif
