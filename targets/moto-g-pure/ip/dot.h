// DNS over TLS (RFC 7858) for Radio's resolver: the TLS session and the
// DNS-over-TCP framing (dot.c), and which questions may still go out as
// plain UDP (dot_plain, dot_policy.c). No lwIP here: dot_lwip.c carries the bytes, and
// the host tests (tests/integration/scenarios/dot.rs) run this file against
// a BearSSL server in the same process.
#pragma once
#include <stddef.h>
#include <stdint.h>
#include <bearssl.h>

// The Open Runtime's hint (page 0 word 7 of the sockets region, sockets.c).
enum {
  // The user chose the network's own resolver in Settings (net.dns network).
  DOT_FLAG_PLAIN = 1,
  // The Open Runtime's wall clock has been set by the network (SNTP).
  DOT_FLAG_SYNCED = 2,
  // Every question goes through a VPN tunnel to the VPN's resolver
  // (dot_lwip.c sets this itself; the runtime never does).
  DOT_FLAG_TUNNEL = 4,
};
// The longest question framed: lwIP's (12-byte header, a name of at most
// 255 bytes on the wire, type and class).
enum { DOT_QUESTION_MAX = 271 };

// Bytes a session needs (Radio lends it radio_dot_memory).
size_t dot_size(void);
// Start a session in `mem` for the resolver whose certificate must carry
// `host` and chain to one of `tas`, judged at `unix_s` (Unix seconds; 0:
// no clock, and no session). 1 when started.
int dot_open(void *mem, size_t size, const char *host, const br_x509_trust_anchor *tas, size_t tas_num,
             const unsigned char seed[32], uint32_t unix_s);
// Records to put on the wire: a pointer and length (0: none now). Say how
// many were taken with dot_records_sent.
const unsigned char *dot_records(void *mem, size_t *len);
void dot_records_sent(void *mem, size_t n);
// Bytes from the wire: how many the session took (it takes none while an
// answer it holds is not yet read with dot_answer).
size_t dot_input(void *mem, const unsigned char *data, size_t len);
// Queue a question (a whole DNS message, at most DOT_QUESTION_MAX bytes):
// 1 queued, 0 no room now.
int dot_ask(void *mem, const unsigned char *q, size_t n);
// The next whole answer, copied to `out`: its length, 0 when none is whole.
// An answer longer than `cap` is skipped.
size_t dot_answer(void *mem, unsigned char *out, size_t cap);
// 1 the handshake is done and the certificate checked, 0 not yet, -1 the
// session ended (dot_error says why: BearSSL's error, 0 for a close).
int dot_state(void *mem);
int dot_error(void *mem);

// Whether question `q` (`n` bytes) goes out as plain UDP to the network's
// resolver: the user chose that (DOT_FLAG_PLAIN), it goes through a VPN
// (DOT_FLAG_TUNNEL), or the clock is not set yet (no DOT_FLAG_SYNCED) and
// it asks for one of the time servers the Open Runtime's SNTP client uses
// (runtime/open/sntp.rs SERVERS), which must answer before any certificate
// date can be trusted. Everything else goes over TLS or not at all.
int dot_plain(const unsigned char *q, size_t n, unsigned flags);
