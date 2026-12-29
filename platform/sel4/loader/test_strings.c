// Host test of strings.c's memcpy, memmove and memset against the C library's:
// every length to 40 at every alignment, the moves overlapping both ways too.
#include <stdio.h>
#include <string.h>
// The macOS SDK can define fortified string operations as macros.
#undef memcpy
#undef memset
#undef memmove
#define memcpy own_memcpy
#define memset own_memset
#define memcmp own_memcmp
#define memchr own_memchr
#define memmove own_memmove
#define strlen own_strlen
#define strnlen own_strnlen
#define strcmp own_strcmp
#define strrchr own_strrchr
#include "strings.c"
#undef memcmp
#undef memcpy
#undef memmove
#undef memset

int main(void) {
  _Alignas(16) unsigned char want[128], got[128];
  for (unsigned to = 0; to < 80; to++)
    for (unsigned from = 0; from < 80; from++)
      for (unsigned n = 0; n <= 40; n++) {
        for (unsigned i = 0; i < sizeof(want); i++)
          want[i] = got[i] = (unsigned char)(i * 37 + 11);
        memmove(want + to, want + from, n);
        if (own_memmove(got + to, got + from, n) != got + to || memcmp(want, got, sizeof(want))) {
          printf("memmove(%u, %u, %u) is wrong\n", to, from, n);
          return 1;
        }
        if (to < from + n && from < to + n)
          continue;
        memset(want + to, (int)(from + 0x1a5), n);
        if (own_memset(got + to, (int)(from + 0x1a5), n) != got + to || memcmp(want, got, sizeof(want))) {
          printf("memset(%u, %u) is wrong\n", to, n);
          return 1;
        }
        memcpy(want + to, want + from, n);
        if (own_memcpy(got + to, got + from, n) != got + to || memcmp(want, got, sizeof(want))) {
          printf("memcpy(%u, %u, %u) is wrong\n", to, from, n);
          return 1;
        }
      }
  puts("memcpy, memmove and memset passed");
  return 0;
}
