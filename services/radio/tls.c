// TLS, certificate validation and UUID parsing run in Radio on the guest.
#include "../wipe.h"
#include "isrg_x1.h"
#include <bearssl.h>
#include <string.h>
extern int radio_entropy(unsigned char seed[32]);
extern unsigned radio_unix_time(void);
extern int tunnel_read(void *, unsigned char *, size_t);
extern int tunnel_write(void *, const unsigned char *, size_t);
// One TLS session at a time: this HTTPS test's, or, on the handset, an
// 802.1X join's (targets/moto-g-pure/eap_tls_bearssl.c), which borrows this
// memory through radio_tls_memory, or the handsets' DNS over TLS session
// (radio_dot_memory). Radio runs one thing at a time and the
// test needs the link a join makes, so the two never overlap, and Radio's
// private memory need not hold both. Every request starts its state afresh.
static union {
  struct {
    br_ssl_client_context client;
    br_x509_minimal_context verifier;
    unsigned char buffer[BR_SSL_BUFSIZE_MONO];
    unsigned char headers[16384];
  } https;
  unsigned long long align;
} memory;
#define client memory.https.client
#define verifier memory.https.verifier
#define buffer memory.https.buffer
#define headers memory.https.headers
// On the handsets the same memory also holds Radio's DNS over TLS session
// between requests (targets/moto-g-pure/ip/dot_lwip.c, radio_dot_memory).
// Taking it for a join or this test ends that session first; the next
// question starts another once the join or test is done.
__attribute__((weak)) void violet_dot_lost(void) {}
void *radio_dot_memory(size_t *size) {
  memset(&memory, 0, sizeof memory);
  *size = sizeof memory;
  return &memory;
}
void *radio_tls_memory(size_t *size) {
  violet_dot_lost();
  return radio_dot_memory(size);
}
static int hex(unsigned char c) {
  return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') ||
         (c >= 'A' && c <= 'F');
}
static int equal_ascii(const unsigned char *a, size_t n, const char *b) {
  if (n != strlen(b))
    return 0;
  for (size_t i = 0; i < n; i++)
    if ((a[i] >= 'A' && a[i] <= 'Z' ? a[i] + 32 : a[i]) != b[i])
      return 0;
  return 1;
}
static int finish_body(const unsigned char *body, size_t size,
                       unsigned char uuid[36]) {
  if (size && body[size - 1] == '\n')
    size--;
  if (size && body[size - 1] == '\r')
    size--;
  if (size != 36)
    return 0;
  for (unsigned i = 0; i < 36; i++) {
    if (i == 8 || i == 13 || i == 18 || i == 23) {
      if (body[i] != '-')
        return 0;
    } else if (!hex(body[i]))
      return 0;
  }
  if (body[14] != '4' || (body[19] != '8' && body[19] != '9' &&
                          (body[19] | 32) != 'a' && (body[19] | 32) != 'b'))
    return 0;
  memcpy(uuid, body, 36);
  return 1;
}
// Read an HTTP/1.1 body of at most `cap` bytes, framed by Content-Length,
// chunked encoding or connection close.
static int read_body(br_sslio_context *io, size_t n, unsigned char *body,
                     size_t cap, size_t *size) {
  long length = -1;
  int chunked = 0;
  for (size_t pos = 0; pos + 1 < n;) {
    size_t end = pos;
    while (end + 1 < n && !(headers[end] == '\r' && headers[end + 1] == '\n'))
      end++;
    size_t colon = pos;
    while (colon < end && headers[colon] != ':')
      colon++;
    size_t val = colon + 1;
    while (val < end && (headers[val] == ' ' || headers[val] == '\t'))
      val++;
    if (equal_ascii(headers + pos, colon - pos, "content-length")) {
      if (length >= 0 || val == end)
        return 0;
      length = 0;
      for (; val < end; val++) {
        if (headers[val] < '0' || headers[val] > '9')
          return 0;
        length = length * 10 + headers[val] - '0';
        if (length > (long)cap)
          return 0;
      }
    } else if (equal_ascii(headers + pos, colon - pos, "transfer-encoding")) {
      if (chunked || !equal_ascii(headers + val, end - val, "chunked"))
        return 0;
      chunked = 1;
    }
    pos = end + 2;
  }
  if (chunked) {
    if (length >= 0)
      return 0;
    size_t used = 0;
    for (;;) {
      unsigned char c = 0;
      unsigned count = 0, digits = 0;
      while (br_sslio_read_all(io, &c, 1) == 0 && hex(c)) {
        count = count * 16 + (c <= '9' ? c - '0' : (c | 32) - 'a' + 10);
        if (++digits > 4 || count > cap - used)
          return 0;
      }
      if (!digits || c != '\r' || br_sslio_read_all(io, &c, 1) < 0 || c != '\n')
        return 0;
      if (!count) {
        *size = used;
        return 1;
      }
      if (br_sslio_read_all(io, body + used, count) < 0)
        return 0;
      unsigned char crlf[2];
      if (br_sslio_read_all(io, crlf, 2) < 0 || memcmp(crlf, "\r\n", 2))
        return 0;
      used += count;
    }
  }
  if (length >= 0) {
    *size = length;
    return br_sslio_read_all(io, body, length) == 0;
  }
  size_t used = 0;
  unsigned char c;
  while (br_sslio_read(io, &c, 1) > 0) {
    if (used == cap)
      return 0;
    body[used++] = c;
  }
  *size = used;
  return br_ssl_engine_last_error(&client.eng) == 0;
}
// The TLS client, with only what its two cipher suites and TLS 1.2 use. This
// is br_ssl_client_init_full without the algorithms those never reach (3DES,
// CBC and CCM records, ChaCha20-Poly1305, MD5 and the TLS 1.0 and SHA-384
// PRFs). On the handset Radio also links the 802.1X profile
// (targets/moto-g-pure/eap_tls_bearssl.c), which brings in CBC records,
// AES-256-GCM, RSA key exchange and the SHA-384 PRF; this client never uses
// them. Certificate checking is the same: RSA and ECDSA signatures over
// SHA-1 to SHA-512.
static void profile(void) {
  static const br_hash_class *const hashes[] = {
      &br_sha1_vtable, &br_sha224_vtable, &br_sha256_vtable, &br_sha384_vtable,
      &br_sha512_vtable};
  br_ssl_client_zero(&client);
  br_ssl_engine_set_versions(&client.eng, BR_TLS12, BR_TLS12);
  br_x509_minimal_init(&verifier, &br_sha256_vtable, TAs, TAs_NUM);
  br_ssl_client_set_default_rsapub(&client);
  br_ssl_engine_set_default_rsavrfy(&client.eng);
  br_ssl_engine_set_default_ecdsa(&client.eng);
  br_x509_minimal_set_rsa(&verifier, br_ssl_engine_get_rsavrfy(&client.eng));
  br_x509_minimal_set_ecdsa(&verifier, br_ssl_engine_get_ec(&client.eng),
                            br_ssl_engine_get_ecdsa(&client.eng));
  for (int id = br_sha1_ID; id <= br_sha512_ID; id++) {
    br_ssl_engine_set_hash(&client.eng, id, hashes[id - br_sha1_ID]);
    br_x509_minimal_set_hash(&verifier, id, hashes[id - br_sha1_ID]);
  }
  br_ssl_engine_set_x509(&client.eng, &verifier.vtable);
  br_ssl_engine_set_prf_sha256(&client.eng, &br_tls12_sha256_prf);
  br_ssl_engine_set_default_aes_gcm(&client.eng);
}
// HTTPS GET over the radio tunnel. The certificate must chain to ISRG Root X1
// and match `host`; only a 200 response is accepted.
static int https_get(const char *host, const char *path, unsigned char *body,
                     size_t cap, size_t *size) {
  static const uint16_t suites[] = {BR_TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
                                    BR_TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256};
  unsigned char seed[32];
  violet_dot_lost();
  if (!radio_entropy(seed))
    return 0;
  profile();
  static const char *protocols[] = {"http/1.1"};
  br_ssl_engine_set_protocol_names(&client.eng, protocols, 1);
  br_ssl_engine_set_suites(&client.eng, suites, 2);
  unsigned now = radio_unix_time();
  if (!now) return 0;
  br_x509_minimal_set_time(&verifier, 719528 + now / 86400, now % 86400);
  br_ssl_engine_inject_entropy(&client.eng, seed, sizeof(seed));
  violet_wipe(seed, sizeof(seed));
  br_ssl_engine_set_buffer(&client.eng, buffer, sizeof(buffer), 0);
  if (!br_ssl_client_reset(&client, host, 0))
    return 0;
  br_sslio_context io;
  br_sslio_init(&io, &client.eng, tunnel_read, 0, tunnel_write, 0);
  static const char *const parts[] = {
      "GET ", 0, " HTTP/1.1\r\nHost: ", 0,
      "\r\nUser-Agent: VioletOS/1.0\r\nAccept: text/plain\r\nCache-Control: "
      "no-cache\r\nConnection: close\r\n\r\n"};
  for (unsigned i = 0; i < 5; i++) {
    const char *part = i == 1 ? path : i == 3 ? host : parts[i];
    if (br_sslio_write_all(&io, part, strlen(part)) < 0)
      return 0;
  }
  if (br_sslio_flush(&io) < 0)
    return 0;
  size_t n = 0;
  do {
    if (n == sizeof(headers) || br_sslio_read_all(&io, headers + n, 1) < 0)
      return 0;
    n++;
  } while (n < 4 || memcmp(headers + n - 4, "\r\n\r\n", 4));
  if (n < 16 || (memcmp(headers, "HTTP/1.0 200 ", 13) &&
                 memcmp(headers, "HTTP/1.1 200 ", 13)))
    return 0;
  return read_body(&io, n, body, cap, size);
}
int guest_https(unsigned char uuid[36]) {
  unsigned char body[38];
  size_t size;
  return https_get("www.uuidgenerator.net", "/api/version4", body, sizeof(body),
                   &size) &&
         finish_body(body, size, uuid);
}
