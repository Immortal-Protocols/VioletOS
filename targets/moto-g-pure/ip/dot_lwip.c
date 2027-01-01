// Radio's encrypted DNS: lwIP's resolver (dns.c, through dns_ext.c) builds
// and parses the questions and keeps the answers for their TTL; this file
// carries them over one TLS connection to a pinned resolver (dot.c) instead
// of plain UDP to whatever server the network named.
//
// - Every question lwIP sends is handed to violet_dot_send. dot_plain says
//   which may still go as plain UDP (Settings' choice, a VPN tunnel, the
//   time servers before the clock is set); every other one waits here for
//   the TLS connection and goes nowhere else. Fail closed: no connection,
//   no answer, and lwIP gives the name up as it would for a server that
//   never answers.
// - The resolvers, in order: Quad9 (9.9.9.9, 149.112.112.112, then over
//   IPv6 where lwIP has it), then Cloudflare. A connection that fails, or
//   whose certificate does not check, moves to the next; after a whole
//   round, the next try waits RETRY_MS.
// - The certificate must chain to dot_anchors.h and carry the resolver's
//   name, at the best wall clock Radio has: the Open Runtime's (page 0 of
//   the sockets region, with every socket it opens; sockets.c) or the
//   supervisor's (radio_unix_time), whichever is later.
// - The session lives in the memory Radio's HTTPS client and 802.1X joins
//   use (services/radio/tls.c). Both run to completion inside one request,
//   and take the memory with radio_tls_memory, which ends the session first
//   (violet_dot_lost); the next question starts a new one.
// - A connection with nothing asked for IDLE_MS is closed.
#include "lwip/tcp.h"
#include "lwip/pbuf.h"
#include "lwip/ip_addr.h"
#include "dot.h"
#include "dot_anchors.h"
#include "../../../services/wipe.h"
#ifdef VIOLET_NATIVE_VPN
#include "vpn_netif.h"
#endif
#include <string.h>

extern void *radio_dot_memory(size_t *size);
extern int radio_entropy(unsigned char seed[32]);
extern unsigned radio_unix_time(void);
extern unsigned radio_monotonic_ms(void);
// dns_ext.c: an answer for lwIP's resolver, as if from `from`.
extern void violet_dns_answer(const unsigned char *m, unsigned n, const ip_addr_t *from);

enum { PORT = 853, ASKS = 8, ASK_MS = 15000, CONNECT_MS = 8000, RETRY_MS = 5000, IDLE_MS = 20000 };

struct resolver {
  const char *ip, *host;
};
static const struct resolver RESOLVERS[] = {
    {"9.9.9.9", "dns.quad9.net"},
    {"149.112.112.112", "dns.quad9.net"},
#if LWIP_IPV6
    {"2620:fe::fe", "dns.quad9.net"},
#endif
    {"1.1.1.1", "cloudflare-dns.com"},
    {"1.0.0.1", "cloudflare-dns.com"},
#if LWIP_IPV6
    {"2606:4700:4700::1111", "cloudflare-dns.com"},
#endif
};
enum { RESOLVER_COUNT = sizeof RESOLVERS / sizeof *RESOLVERS };

// Questions waiting for an answer. `session` is the connection a question
// went out on (0: not sent yet); lwIP asks again with the same ID, which
// resends only a question an earlier connection took with it.
static struct ask {
  unsigned char used;
  unsigned short len, id;
  unsigned since, session;
  ip_addr_t from;
  unsigned char q[DOT_QUESTION_MAX];
} asks[ASKS];

enum { IDLE, CONNECTING, TLS };
static struct {
  struct tcp_pcb *pcb;
  void *mem;
  size_t size;
  struct pbuf *in;
  unsigned char phase, broken, online;
  unsigned which, failures, retry_at, deadline, used_at, session;
  // The Open Runtime's hint and when Radio saw it change.
  unsigned wall, flags, wall_at;
} dot;

// Counters for the diagnostics (station_dot_stats).
static unsigned sent_tls, sent_plain, answered, refused, sessions, failed_sessions, last_error;

static unsigned best_time(unsigned now) {
  unsigned t = dot.wall ? dot.wall + (now - dot.wall_at) / 1000 : 0, s = radio_unix_time();
  return s > t ? s : t;
}

static void detach(struct tcp_pcb *pcb) {
  tcp_arg(pcb, NULL);
  tcp_recv(pcb, NULL);
  tcp_err(pcb, NULL);
  tcp_sent(pcb, NULL);
}

// End the connection. `failed`: count it against this resolver and move on.
static void teardown(int failed, unsigned now) {
  if (dot.pcb) {
    detach(dot.pcb);
    if (failed || tcp_close(dot.pcb) != ERR_OK) tcp_abort(dot.pcb);
    dot.pcb = NULL;
  }
  if (dot.in) pbuf_free(dot.in);
  dot.in = NULL;
  dot.mem = NULL;
  dot.phase = IDLE;
  dot.broken = 0;
  // What went out on it goes again on the next one.
  for (int k = 0; k < ASKS; k++) asks[k].session = 0;
  if (failed) {
    failed_sessions++;
    dot.which = (dot.which + 1) % RESOLVER_COUNT;
    if (++dot.failures % RESOLVER_COUNT == 0) dot.retry_at = now + RETRY_MS;
  }
}

static void deliver(const unsigned char *m, size_t n) {
  if (n < 12) return;
  unsigned id = (unsigned)m[0] << 8 | m[1];
  for (int k = 0; k < ASKS; k++)
    if (asks[k].used && asks[k].session && asks[k].id == id) {
      asks[k].used = 0;
      answered++;
      violet_dns_answer(m, (unsigned)n, &asks[k].from);
      return;
    }
}

// Move what can move: answers to lwIP, received records to TLS, questions
// to TLS, TLS records to the wire.
static void pump(unsigned now) {
  if (dot.phase != TLS || !dot.mem || dot.broken) return;
  static unsigned char m[1500];
  for (int moved = 1; moved;) {
    moved = 0;
    size_t n;
    while ((n = dot_answer(dot.mem, m, sizeof m))) deliver(m, n), moved = 1;
    while (dot.in) {
      size_t took = dot_input(dot.mem, dot.in->payload, dot.in->len);
      if (!took) break;
      tcp_recved(dot.pcb, (u16_t)took);
      dot.in = pbuf_free_header(dot.in, (u16_t)took);
      moved = 1;
    }
    for (int k = 0; k < ASKS; k++)
      if (asks[k].used && !asks[k].session && dot_ask(dot.mem, asks[k].q, asks[k].len)) {
        asks[k].session = dot.session;
        sent_tls++;
        dot.used_at = now;
        moved = 1;
      }
    const unsigned char *r = dot_records(dot.mem, &n);
    if (n) {
      if (n > tcp_sndbuf(dot.pcb)) n = tcp_sndbuf(dot.pcb);
      if (n > 0xffff) n = 0xffff;
      if (n && tcp_write(dot.pcb, r, (u16_t)n, TCP_WRITE_FLAG_COPY) == ERR_OK) {
        dot_records_sent(dot.mem, n);
        moved = 1;
      }
    }
  }
  tcp_output(dot.pcb);
  int st = dot_state(dot.mem);
  if (st < 0) {
    last_error = (unsigned)dot_error(dot.mem);
    dot.broken = 1;
  } else if (st > 0 && dot.failures) {
    dot.failures = 0;
  }
}

static err_t on_recv(void *arg, struct tcp_pcb *pcb, struct pbuf *p, err_t err) {
  (void)arg, (void)err;
  if (pcb != dot.pcb) {
    if (p) pbuf_free(p);
    return ERR_OK;
  }
  if (!p) {
    dot.broken = 1;
    return ERR_OK;
  }
  if (dot.in) pbuf_cat(dot.in, p);
  else dot.in = p;
  pump(radio_monotonic_ms());
  return ERR_OK;
}

static err_t on_sent(void *arg, struct tcp_pcb *pcb, u16_t len) {
  (void)arg, (void)len;
  if (pcb == dot.pcb) pump(radio_monotonic_ms());
  return ERR_OK;
}

static void on_error(void *arg, err_t err) {
  (void)arg, (void)err;
  // lwIP has freed the connection.
  dot.pcb = NULL;
  dot.broken = 1;
}

static err_t on_connected(void *arg, struct tcp_pcb *pcb, err_t err) {
  (void)arg;
  if (pcb != dot.pcb) return ERR_OK;
  unsigned now = radio_monotonic_ms();
  unsigned char seed[32];
  unsigned unix_s = best_time(now);
  if (err != ERR_OK || !radio_entropy(seed) ||
      !dot_open(dot.mem, dot.size, RESOLVERS[dot.which].host, DOT_TAS, DOT_TAS_NUM, seed, unix_s)) {
    violet_wipe(seed, sizeof seed);
    dot.broken = 1;
    return ERR_OK;
  }
  violet_wipe(seed, sizeof seed);
  dot.phase = TLS;
  dot.session = ++sessions;
  dot.used_at = now;
  pump(now);
  return ERR_OK;
}

static void dial(unsigned now) {
  if (dot.phase != IDLE || (int)(now - dot.retry_at) < 0) return;
  ip_addr_t addr;
  if (!ipaddr_aton(RESOLVERS[dot.which].ip, &addr)) return;
  dot.mem = radio_dot_memory(&dot.size);
  if (!dot.mem || dot.size < dot_size()) {
    dot.mem = NULL;
    dot.retry_at = now + RETRY_MS;
    return;
  }
#if LWIP_IPV6
  dot.pcb = tcp_new_ip_type(IP_GET_TYPE(&addr));
#else
  dot.pcb = tcp_new();
#endif
  if (!dot.pcb) {
    dot.mem = NULL;
    dot.retry_at = now + 1000;
    return;
  }
  tcp_nagle_disable(dot.pcb);
  tcp_recv(dot.pcb, on_recv);
  tcp_sent(dot.pcb, on_sent);
  tcp_err(dot.pcb, on_error);
  dot.phase = CONNECTING;
  dot.deadline = now + CONNECT_MS;
  if (tcp_connect(dot.pcb, &addr, PORT, on_connected) != ERR_OK) dot.broken = 1;
}

static void forget_asks(void) {
  for (int k = 0; k < ASKS; k++) asks[k].used = 0;
}

int violet_dot_send(struct pbuf *p, const ip_addr_t *to) {
  unsigned flags = dot.flags;
#ifdef VIOLET_NATIVE_VPN
  if (vpn_netif_protected()) flags |= DOT_FLAG_TUNNEL;
#endif
  unsigned char q[DOT_QUESTION_MAX];
  if (p->tot_len > sizeof q || pbuf_copy_partial(p, q, p->tot_len, 0) != p->tot_len) {
    refused++;
    return 1;
  }
  if (dot_plain(q, p->tot_len, flags)) {
    sent_plain++;
    return 0;
  }
  unsigned now = radio_monotonic_ms(), id = (unsigned)q[0] << 8 | q[1];
  int room = -1;
  for (int k = 0; k < ASKS; k++) {
    if (asks[k].used && asks[k].id == id && asks[k].len == p->tot_len && !memcmp(asks[k].q, q, p->tot_len)) {
      // lwIP asking again: resend only what an earlier connection took. It
      // may have moved to its other server: the answer must say it came from
      // the one it asks now, or lwIP drops it.
      ip_addr_copy(asks[k].from, *to);
      if (asks[k].session != dot.session || dot.phase != TLS) asks[k].session = 0;
      dial(now);
      return 1;
    }
    if (!asks[k].used && room < 0) room = k;
  }
  if (room < 0 || !dot.online) {
    refused++;
    return 1;
  }
  struct ask *a = &asks[room];
  a->used = 1;
  a->len = p->tot_len;
  a->id = (unsigned short)id;
  a->since = now;
  a->session = 0;
  ip_addr_copy(a->from, *to);
  memcpy(a->q, q, p->tot_len);
  dial(now);
  pump(now);
  return 1;
}

void violet_dot_lost(void) { teardown(0, radio_monotonic_ms()); }

void violet_dot_poll(unsigned online, unsigned wall, unsigned flags) {
  unsigned now = radio_monotonic_ms();
  if (wall != dot.wall) dot.wall = wall, dot.wall_at = now;
  dot.flags = flags & (DOT_FLAG_PLAIN | DOT_FLAG_SYNCED);
  if (!online) {
    if (dot.online || dot.phase != IDLE) violet_dot_lost();
    dot.online = 0;
    dot.failures = 0;
    dot.retry_at = now;
    forget_asks();
    return;
  }
  dot.online = 1;
  int waiting = 0;
  for (int k = 0; k < ASKS; k++) {
    if (asks[k].used && now - asks[k].since > ASK_MS) asks[k].used = 0;
    waiting |= asks[k].used;
  }
  if (dot.phase == CONNECTING && (int)(now - dot.deadline) >= 0) dot.broken = 1;
  if (dot.broken) teardown(1, now);
  if (dot.phase == TLS && !waiting && now - dot.used_at > IDLE_MS) teardown(0, now);
  if (waiting && dot.phase == IDLE) dial(now);
  pump(now);
}

// Diagnostics: questions sent over TLS and as plain UDP, answers, questions
// dropped, connections made and failed, BearSSL's last error, the resolver.
void station_dot_stats(unsigned out[8]) {
  unsigned v[8] = {sent_tls, sent_plain, answered, refused, sessions, failed_sessions, last_error, dot.which};
  memcpy(out, v, sizeof v);
}
