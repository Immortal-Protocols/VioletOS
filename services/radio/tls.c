// TLS, certificate validation and UUID parsing run in Radio on the guest, on
// Mbed TLS 4.1 (services/radio/build_mbedtls.py, its configuration in
// services/radio/mbedtls).
#include "../wipe.h"
#include "isrg_x1.h"
#include "mbedtls/ssl.h"
#include "mbedtls/x509_crt.h"
#include "psa/crypto.h"
#include <string.h>
extern unsigned radio_unix_time(void);
extern int tunnel_read(void *, unsigned char *, size_t);
extern int tunnel_write(void *, const unsigned char *, size_t);

extern int radio_tls_init(void);

// One TLS session at a time: this HTTPS test's, or, on the handset, an
// 802.1X join's (targets/moto-g-pure/eap_tls_mbedtls.c), which borrows this
// memory through radio_tls_memory. Radio runs one thing at a time and the
// test needs the link a join makes, so the two never overlap, and Radio's
// private memory need not hold both. Every request starts its state afresh;
// what Mbed TLS allocates comes from its own arena (services/radio/mbedtls/
// platform.c), and every request frees it again.
enum { RADIO_TLS_MEMORY = 48 * 1024, HEADERS = 16384 };
static union {
  struct {
    mbedtls_ssl_context ssl;
    mbedtls_ssl_config conf;
    mbedtls_x509_crt ca;
    unsigned char headers[HEADERS];
  } https;
  unsigned char bytes[RADIO_TLS_MEMORY];
  unsigned long long align;
} memory;
#define ssl memory.https.ssl
#define conf memory.https.conf
#define ca memory.https.ca
#define headers memory.https.headers
void *radio_tls_memory(size_t *size) {
  memset(&memory, 0, sizeof memory);
  *size = sizeof memory;
  return &memory;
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

// The transport under the session: the radio tunnel, blocking.
static int send_tunnel(void *ctx, const unsigned char *buf, size_t len) {
  int n = tunnel_write(ctx, buf, len);
  return n > 0 ? n : MBEDTLS_ERR_SSL_INTERNAL_ERROR;
}
static int recv_tunnel(void *ctx, unsigned char *buf, size_t len) {
  int n = tunnel_read(ctx, buf, len);
  return n > 0 ? n : MBEDTLS_ERR_SSL_INTERNAL_ERROR;
}

// Exactly `n` bytes of the response: 0, or -1.
static int read_all(unsigned char *p, size_t n) {
  while (n) {
    int got = mbedtls_ssl_read(&ssl, p, n);
    if (got <= 0)
      return -1;
    p += got;
    n -= (size_t)got;
  }
  return 0;
}
static int write_all(const char *p, size_t n) {
  while (n) {
    int put = mbedtls_ssl_write(&ssl, (const unsigned char *)p, n);
    if (put <= 0)
      return -1;
    p += put;
    n -= (size_t)put;
  }
  return 0;
}

// Read an HTTP/1.1 body of at most `cap` bytes, framed by Content-Length,
// chunked encoding or connection close (which must be the server's
// close_notify: a connection that merely ends may have been cut short).
static int read_body(size_t n, unsigned char *body, size_t cap, size_t *size) {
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
      while (read_all(&c, 1) == 0 && hex(c)) {
        count = count * 16 + (c <= '9' ? c - '0' : (c | 32) - 'a' + 10);
        if (++digits > 4 || count > cap - used)
          return 0;
      }
      if (!digits || c != '\r' || read_all(&c, 1) < 0 || c != '\n')
        return 0;
      if (!count) {
        *size = used;
        return 1;
      }
      if (read_all(body + used, count) < 0)
        return 0;
      unsigned char crlf[2];
      if (read_all(crlf, 2) < 0 || memcmp(crlf, "\r\n", 2))
        return 0;
      used += count;
    }
  }
  if (length >= 0) {
    *size = (size_t)length;
    return read_all(body, (size_t)length) == 0;
  }
  size_t used = 0;
  for (;;) {
    unsigned char c;
    int got = mbedtls_ssl_read(&ssl, &c, 1);
    if (got == MBEDTLS_ERR_SSL_PEER_CLOSE_NOTIFY) {
      *size = used;
      return 1;
    }
    if (got <= 0 || used == cap)
      return 0;
    body[used++] = c;
  }
}

// The client: TLS 1.2, ECDHE with ECDSA or RSA certificates and AES-128-GCM,
// certificates signed with SHA-256 or stronger (no SHA-1) by keys of at
// least 2048 bits or on P-256 or P-384 (mbedtls_x509_crt_profile_next).
static const int suites[] = {MBEDTLS_TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
                             MBEDTLS_TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256, 0};

// HTTPS GET over the radio tunnel. The certificate must chain to ISRG Root X1
// and match `host`; only a 200 response is accepted.
static int https_get(const char *host, const char *path, unsigned char *body,
                     size_t cap, size_t *size) {
  static const char *protocols[] = {"http/1.1", 0};
  if (!radio_tls_init() || !radio_unix_time())
    return 0;
  memset(&memory, 0, sizeof memory);
  mbedtls_ssl_init(&ssl);
  mbedtls_ssl_config_init(&conf);
  mbedtls_x509_crt_init(&ca);
  int ok = mbedtls_x509_crt_parse_der(&ca, ISRG_X1, sizeof ISRG_X1) == 0 &&
           mbedtls_ssl_config_defaults(&conf, MBEDTLS_SSL_IS_CLIENT, MBEDTLS_SSL_TRANSPORT_STREAM,
                                       MBEDTLS_SSL_PRESET_DEFAULT) == 0;
  if (ok) {
    mbedtls_ssl_conf_min_tls_version(&conf, MBEDTLS_SSL_VERSION_TLS1_2);
    mbedtls_ssl_conf_max_tls_version(&conf, MBEDTLS_SSL_VERSION_TLS1_2);
    mbedtls_ssl_conf_ciphersuites(&conf, suites);
    mbedtls_ssl_conf_cert_profile(&conf, &mbedtls_x509_crt_profile_next);
    mbedtls_ssl_conf_authmode(&conf, MBEDTLS_SSL_VERIFY_REQUIRED);
    mbedtls_ssl_conf_ca_chain(&conf, &ca, 0);
    ok = mbedtls_ssl_conf_alpn_protocols(&conf, protocols) == 0 && mbedtls_ssl_setup(&ssl, &conf) == 0 &&
         mbedtls_ssl_set_hostname(&ssl, host) == 0;
  }
  if (ok) {
    mbedtls_ssl_set_bio(&ssl, 0, send_tunnel, recv_tunnel, 0);
    ok = mbedtls_ssl_handshake(&ssl) == 0;
  }
  static const char *const parts[] = {
      "GET ", 0, " HTTP/1.1\r\nHost: ", 0,
      "\r\nUser-Agent: VioletOS/1.0\r\nAccept: text/plain\r\nCache-Control: "
      "no-cache\r\nConnection: close\r\n\r\n"};
  for (unsigned i = 0; ok && i < 5; i++) {
    const char *part = i == 1 ? path : i == 3 ? host : parts[i];
    ok = write_all(part, strlen(part)) == 0;
  }
  size_t n = 0;
  while (ok && (n < 4 || memcmp(headers + n - 4, "\r\n\r\n", 4))) {
    ok = n < sizeof(headers) && read_all(headers + n, 1) == 0;
    n++;
  }
  ok = ok && n >= 16 && (!memcmp(headers, "HTTP/1.0 200 ", 13) || !memcmp(headers, "HTTP/1.1 200 ", 13)) &&
       read_body(n, body, cap, size);
  mbedtls_ssl_free(&ssl);
  mbedtls_ssl_config_free(&conf);
  mbedtls_x509_crt_free(&ca);
  violet_wipe(&memory, sizeof memory);
  return ok;
}
int guest_https(unsigned char uuid[36]) {
  unsigned char body[38];
  size_t size;
  return https_get("www.uuidgenerator.net", "/api/version4", body, sizeof(body),
                   &size) &&
         finish_body(body, size, uuid);
}
