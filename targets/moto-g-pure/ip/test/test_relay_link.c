// Host test of ../relay_link.c: the encrypted link with Violet Relay on the
// iPhone, against the published vector of its Noise pattern (Cacophony's; the
// iPhone's side runs the same one in companion/ios/Tests/RelayLinkTests.swift).
#include "../relay_link.c"
#include <assert.h>
#include <stdio.h>

static unsigned char next_random = 1;
static int no_random;
int radio_random(unsigned char *p, size_t n) {
  while (n--) *p++ = next_random++;
  return no_random;
}

static unsigned hex(const char *s, unsigned char *out) {
  unsigned n = 0, v;
  for (; *s; s += 2, n++) {
    assert(sscanf(s, "%2x", &v) == 1);
    out[n] = v;
  }
  return n;
}
static int is(const unsigned char *got, const char *want) {
  unsigned char b[128];
  unsigned n = hex(want, b);
  return !memcmp(got, b, n);
}

static void published_vector(void) {
  unsigned char psk[32], secret[32], out[64], in[63], record[RELAY_SEALED];
  struct relay_link l;
  hex("54686973206973206d7920417573747269616e20706572737065637469766521", psk);
  hex("893e28b9dc6ca8d611ab664754b8ceb7bac5117349a4439a6b0569da977c464a", secret);
  write_first(&l, psk, "John Galt", 9, secret, "Ludwig von Mises", 16, out);
  assert(is(out, "ca35def5ae56cec33dc2036731ab14896bc4c75dbb07a61f879f8e3afa4c7944"
                 "79b962b8aff8485742ac32f905ba45369e2465fb59e138a93d67a0d1266b6a54"));
  unsigned n = hex("95ebc60d2b1fa672c1f46a8aa265ef51bfe38e7ccb39ec5be34069f144808843"
                   "d6062704d5a9c422a8e834423f8c1feada7e8d0d910a1a2cd030fb584221e3", in);
  assert(read_second(&l, in, n) && !memcmp(in + 32, "Murray Rothbard", 15));
  memcpy(record + RELAY_HEAD, "F. A. Hayek", 11);
  assert(relay_link_seal(&l, record, 11) == RELAY_HEAD + 27 && record[0] == 0 && record[1] == 27);
  assert(is(record + RELAY_HEAD, "e632c3763d7669067383433197a3baddf146e9e70ad4b4e9e59e0f"));
  // Not sent: the same place again. Sent: the next, which is another ciphertext.
  memcpy(record + RELAY_HEAD, "F. A. Hayek", 11);
  relay_link_seal(&l, record, 11);
  assert(is(record + RELAY_HEAD, "e632c3763d7669067383433197a3baddf146e9e70ad4b4e9e59e0f"));
  relay_link_sent(&l);
  memcpy(record + RELAY_HEAD, "F. A. Hayek", 11);
  relay_link_seal(&l, record, 11);
  assert(!is(record + RELAY_HEAD, "e632c3763d7669067383433197a3baddf146e9e70ad4b4e9e59e0f"));
  // A changed record, a repeated one, a short one: none opens.
  n = hex("64c6bee32ea91c8474bb4c21d7a700109ad45af77b29764ba5eb1e", record);
  record[3] ^= 1;
  assert(relay_link_open(&l, record, n) < 0);
  hex("64c6bee32ea91c8474bb4c21d7a700109ad45af77b29764ba5eb1e", record);
  assert(relay_link_open(&l, record, n) == 11 && !memcmp(record, "Carl Menger", 11));
  hex("64c6bee32ea91c8474bb4c21d7a700109ad45af77b29764ba5eb1e", record);
  assert(relay_link_open(&l, record, n) < 0 && relay_link_open(&l, record, 15) < 0);
}

// What another version, another code or another program answers.
static void answers_that_are_no_link(void) {
  unsigned char key[32] = {1}, hello[RELAY_HELLO], answer[RELAY_ANSWER] = "VRLK\2";
  struct relay_link l;
  size_t used = 0;
  assert(relay_link_hello(&l, key, hello) && !memcmp(hello, "VRLK\2", 5));
  assert(relay_link_answer(&l, answer, 3, &used) == RELAY_MORE);
  assert(relay_link_answer(&l, answer, 5, &used) == RELAY_MORE);
  assert(relay_link_answer(&l, answer, RELAY_ANSWER - 1, &used) == RELAY_MORE);
  assert(relay_link_answer(&l, (const unsigned char *)"\5\2", 2, &used) == RELAY_BAD);
  assert(relay_link_answer(&l, (const unsigned char *)"VRLK\2\1", 6, &used) == RELAY_WRONG_CODE);
  assert(relay_link_answer(&l, (const unsigned char *)"VRLK\3\2", 6, &used) == RELAY_UPDATE_PHONE);
  assert(relay_link_answer(&l, (const unsigned char *)"VRLK\1\2", 6, &used) == RELAY_UPDATE_IPHONE);
  // An answer from somebody without the key.
  assert(relay_link_answer(&l, answer, RELAY_ANSWER, &used) == RELAY_BAD);
  no_random = -1;
  assert(!relay_link_hello(&l, key, hello));
  no_random = 0;
}

int main(void) {
  published_vector();
  answers_that_are_no_link();
  puts("relay_link: 2 tests passed");
}
