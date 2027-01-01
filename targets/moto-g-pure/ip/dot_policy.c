// Which of Radio's DNS questions may go out as plain UDP (dot.h dot_plain).
// Apart from dot.c so the host test of dot_lwip.c (test/test_dot.c) runs the
// real rule without BearSSL.
#include "dot.h"
#include <string.h>

// The time servers of runtime/open/sntp.rs SERVERS (tests/integration
// scenarios/dot.rs checks the two lists agree).
static const char *const TIME_SERVERS[] = {"time.cloudflare.com", "time.google.com", "pool.ntp.org"};

// The question's name, dotted and lower case, into `name` (at least 254
// bytes): its length, or -1 if `q` is not one question with a plain name.
static int question_name(const unsigned char *q, size_t n, char *name) {
  if (n < 17 || q[4] != 0 || q[5] != 1) return -1;
  size_t at = 12, out = 0;
  while (at < n && q[at]) {
    size_t label = q[at++];
    if (label > 63 || at + label > n || out + label + 1 > 254) return -1;
    if (out) name[out++] = '.';
    for (size_t k = 0; k < label; k++) {
      unsigned char c = q[at + k];
      name[out++] = (char)(c >= 'A' && c <= 'Z' ? c + 32 : c);
    }
    at += label;
  }
  if (at >= n) return -1;
  name[out] = 0;
  return (int)out;
}

int dot_plain(const unsigned char *q, size_t n, unsigned flags) {
  if (flags & (DOT_FLAG_PLAIN | DOT_FLAG_TUNNEL)) return 1;
  if (flags & DOT_FLAG_SYNCED) return 0;
  char name[254];
  if (question_name(q, n, name) < 0) return 0;
  for (size_t i = 0; i < sizeof TIME_SERVERS / sizeof *TIME_SERVERS; i++)
    if (!strcmp(name, TIME_SERVERS[i])) return 1;
  return 0;
}
