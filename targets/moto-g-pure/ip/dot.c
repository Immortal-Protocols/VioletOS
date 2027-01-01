// DNS over TLS (RFC 7858): one TLS 1.2 session to a pinned resolver, and
// DNS messages framed on it with a two-byte length (RFC 1035 4.2.2). See
// dot.h. The TLS profile is the one Radio's HTTPS client uses
// (services/radio/tls.c): ECDHE with AES-128-GCM, RSA or ECDSA
// certificates, the chain and the host name checked, so the code is already
// in Radio and the session only adds its state.
#include "dot.h"
#include <string.h>

enum { STAGE = 1024, ANSWER = 4096 };
struct dot {
  br_ssl_client_context client;
  br_x509_minimal_context verifier;
  // Records in and out share one buffer (BearSSL's mono mode): a question
  // waits while an answer's record is being read, which costs nothing here.
  unsigned char io[BR_SSL_BUFSIZE_MONO];
  // Framed questions not yet given to TLS.
  unsigned char stage[STAGE];
  size_t staged;
  // The answer being read: its length once both bytes are in (`need`),
  // `have` bytes of it so far; `skip` bytes of one too long to keep.
  unsigned char answer[ANSWER];
  size_t have, need, skip;
  unsigned char len[2];
  unsigned char len_have, up;
};

size_t dot_size(void) { return sizeof(struct dot); }

static void profile(struct dot *d, const br_x509_trust_anchor *tas, size_t tas_num) {
  static const br_hash_class *const hashes[] = {
      &br_sha1_vtable, &br_sha224_vtable, &br_sha256_vtable, &br_sha384_vtable, &br_sha512_vtable};
  static const uint16_t suites[] = {BR_TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
                                    BR_TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256};
  br_ssl_client_context *c = &d->client;
  br_ssl_client_zero(c);
  br_ssl_engine_set_versions(&c->eng, BR_TLS12, BR_TLS12);
  br_x509_minimal_init(&d->verifier, &br_sha256_vtable, tas, tas_num);
  br_ssl_client_set_default_rsapub(c);
  br_ssl_engine_set_default_rsavrfy(&c->eng);
  br_ssl_engine_set_default_ecdsa(&c->eng);
  br_x509_minimal_set_rsa(&d->verifier, br_ssl_engine_get_rsavrfy(&c->eng));
  br_x509_minimal_set_ecdsa(&d->verifier, br_ssl_engine_get_ec(&c->eng), br_ssl_engine_get_ecdsa(&c->eng));
  for (int id = br_sha1_ID; id <= br_sha512_ID; id++) {
    br_ssl_engine_set_hash(&c->eng, id, hashes[id - br_sha1_ID]);
    br_x509_minimal_set_hash(&d->verifier, id, hashes[id - br_sha1_ID]);
  }
  br_ssl_engine_set_x509(&c->eng, &d->verifier.vtable);
  br_ssl_engine_set_prf_sha256(&c->eng, &br_tls12_sha256_prf);
  br_ssl_engine_set_default_aes_gcm(&c->eng);
  br_ssl_engine_set_suites(&c->eng, suites, 2);
}

int dot_open(void *mem, size_t size, const char *host, const br_x509_trust_anchor *tas, size_t tas_num,
             const unsigned char seed[32], uint32_t unix_s) {
  struct dot *d = mem;
  if (!mem || size < sizeof *d || !host || !*host || !unix_s) return 0;
  memset(d, 0, sizeof *d);
  profile(d, tas, tas_num);
  br_x509_minimal_set_time(&d->verifier, 719528 + unix_s / 86400, unix_s % 86400);
  br_ssl_engine_inject_entropy(&d->client.eng, seed, 32);
  br_ssl_engine_set_buffer(&d->client.eng, d->io, sizeof d->io, 0);
  return br_ssl_client_reset(&d->client, host, 0) != 0;
}

static unsigned state(struct dot *d) {
  unsigned st = br_ssl_engine_current_state(&d->client.eng);
  // Application data can flow only once the handshake, and with it the
  // certificate check, is through.
  if (st & (BR_SSL_SENDAPP | BR_SSL_RECVAPP)) d->up = 1;
  return st;
}

// Hand staged questions to TLS and read what it has decrypted into the
// answer, until neither can move.
static void pump(struct dot *d) {
  br_ssl_engine_context *e = &d->client.eng;
  for (;;) {
    unsigned st = state(d);
    if (st == BR_SSL_CLOSED) return;
    int moved = 0;
    if ((st & BR_SSL_RECVAPP) && !(d->need && d->have == d->need)) {
      size_t n;
      unsigned char *b = br_ssl_engine_recvapp_buf(e, &n);
      size_t used = 0;
      while (used < n && !(d->need && d->have == d->need)) {
        if (d->skip) {
          size_t k = n - used < d->skip ? n - used : d->skip;
          d->skip -= k;
          used += k;
        } else if (!d->need) {
          d->len[d->len_have++] = b[used++];
          if (d->len_have == 2) {
            size_t want = (size_t)d->len[0] << 8 | d->len[1];
            d->len_have = 0;
            if (want > ANSWER) d->skip = want;
            else if (want) d->need = want, d->have = 0;
          }
        } else {
          size_t k = n - used < d->need - d->have ? n - used : d->need - d->have;
          memcpy(d->answer + d->have, b + used, k);
          d->have += k;
          used += k;
        }
      }
      br_ssl_engine_recvapp_ack(e, used);
      moved = used != 0;
    }
    if ((st & BR_SSL_SENDAPP) && d->staged) {
      size_t n;
      unsigned char *b = br_ssl_engine_sendapp_buf(e, &n);
      if (n > d->staged) n = d->staged;
      memcpy(b, d->stage, n);
      br_ssl_engine_sendapp_ack(e, n);
      memmove(d->stage, d->stage + n, d->staged - n);
      d->staged -= n;
      br_ssl_engine_flush(e, 0);
      moved = 1;
    }
    if (!moved) return;
  }
}

const unsigned char *dot_records(void *mem, size_t *len) {
  struct dot *d = mem;
  pump(d);
  *len = 0;
  if (!(state(d) & BR_SSL_SENDREC)) return 0;
  return br_ssl_engine_sendrec_buf(&d->client.eng, len);
}

void dot_records_sent(void *mem, size_t n) {
  struct dot *d = mem;
  if (n) br_ssl_engine_sendrec_ack(&d->client.eng, n);
}

size_t dot_input(void *mem, const unsigned char *data, size_t len) {
  struct dot *d = mem;
  size_t took = 0;
  while (took < len) {
    pump(d);
    if (!(state(d) & BR_SSL_RECVREC)) break;
    size_t n;
    unsigned char *b = br_ssl_engine_recvrec_buf(&d->client.eng, &n);
    if (n > len - took) n = len - took;
    memcpy(b, data + took, n);
    br_ssl_engine_recvrec_ack(&d->client.eng, n);
    took += n;
  }
  pump(d);
  return took;
}

int dot_ask(void *mem, const unsigned char *q, size_t n) {
  struct dot *d = mem;
  if (!n || n > DOT_QUESTION_MAX || d->staged + 2 + n > STAGE) return 0;
  d->stage[d->staged] = (unsigned char)(n >> 8);
  d->stage[d->staged + 1] = (unsigned char)n;
  memcpy(d->stage + d->staged + 2, q, n);
  d->staged += 2 + n;
  pump(d);
  return 1;
}

size_t dot_answer(void *mem, unsigned char *out, size_t cap) {
  struct dot *d = mem;
  pump(d);
  if (!d->need || d->have != d->need) return 0;
  size_t n = d->need;
  d->need = d->have = 0;
  if (n > cap) n = 0;
  else memcpy(out, d->answer, n);
  pump(d);
  return n;
}

int dot_state(void *mem) {
  struct dot *d = mem;
  if (state(d) == BR_SSL_CLOSED) return -1;
  return d->up;
}

int dot_error(void *mem) {
  struct dot *d = mem;
  return br_ssl_engine_last_error(&d->client.eng);
}
