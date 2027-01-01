// Host test of ../dot_lwip.c (make test-unit): Radio's encrypted DNS glue,
// the real file and the real plain-text rule (../dot_policy.c), against a
// stand-in for lwIP's TCP (dot/fake_dot.h) and for the TLS session (dot.c,
// whose own test with a real TLS server is tests/integration/scenarios/dot.rs).
// The clock only moves when a test moves it.
//
// What it shows: a question goes to the pinned resolver over TLS and its
// answer back to lwIP as if from the server lwIP asked; no question but the
// time servers' before the clock is set (or any, once the person chose the
// network's resolver) ever goes out in plain text, whatever fails; a failed
// connection or certificate moves to the next resolver and, after all of
// them, waits; lwIP asking again sends nothing twice on one connection.
#include "../dot_lwip.c"
#include "../dot_policy.c"
#include <arpa/inet.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

// ---- lwIP ------------------------------------------------------------------
static unsigned now_ms = 1000, live_pbufs, fail_connect;
static struct tcp_pcb *last_pcb;
static unsigned pcbs_made;
unsigned radio_monotonic_ms(void) { return now_ms; }
int ipaddr_aton(const char *cp, ip_addr_t *addr) {
  struct in_addr in;
  if (!inet_aton(cp, &in)) return 0;
  addr->addr = in.s_addr;
  return 1;
}
static struct pbuf *pbuf_of(const void *data, u16_t n) {
  struct pbuf *p = calloc(1, sizeof *p + n);
  p->payload = p + 1;
  p->tot_len = p->len = n;
  memcpy(p->payload, data, n);
  live_pbufs++;
  return p;
}
unsigned char pbuf_free(struct pbuf *p) {
  while (p) {
    struct pbuf *next = p->next;
    free(p);
    live_pbufs--;
    p = next;
  }
  return 1;
}
void pbuf_cat(struct pbuf *head, struct pbuf *tail) {
  while (head->next) head->tot_len += tail->tot_len, head = head->next;
  head->tot_len += tail->tot_len;
  head->next = tail;
}
struct pbuf *pbuf_free_header(struct pbuf *q, u16_t size) {
  while (q && size >= q->len) {
    struct pbuf *next = q->next;
    size -= q->len;
    free(q);
    live_pbufs--;
    q = next;
  }
  if (q && size) {
    q->payload = (unsigned char *)q->payload + size;
    q->len -= size;
    q->tot_len -= size;
  }
  return q;
}
u16_t pbuf_copy_partial(const struct pbuf *p, void *data, u16_t len, u16_t offset) {
  assert(!p->next && offset == 0 && len <= p->len);
  memcpy(data, p->payload, len);
  return len;
}
struct tcp_pcb *tcp_new(void) {
  last_pcb = calloc(1, sizeof *last_pcb);
  pcbs_made++;
  return last_pcb;
}
void tcp_arg(struct tcp_pcb *pcb, void *arg) { (void)pcb, (void)arg; }
void tcp_recv(struct tcp_pcb *pcb, tcp_recv_fn fn) { pcb->recv = fn; }
void tcp_sent(struct tcp_pcb *pcb, tcp_sent_fn fn) { pcb->sent = fn; }
void tcp_err(struct tcp_pcb *pcb, tcp_err_fn fn) { pcb->err = fn; }
err_t tcp_connect(struct tcp_pcb *pcb, const ip_addr_t *addr, u16_t port, tcp_connected_fn fn) {
  pcb->remote = *addr;
  pcb->port = port;
  pcb->connected = fn;
  return fail_connect ? ERR_RTE : ERR_OK;
}
err_t tcp_write(struct tcp_pcb *pcb, const void *data, u16_t len, u8_t flags) {
  assert(flags & TCP_WRITE_FLAG_COPY);
  assert(pcb->out_len + len <= sizeof pcb->out);
  memcpy(pcb->out + pcb->out_len, data, len);
  pcb->out_len += len;
  return ERR_OK;
}
err_t tcp_output(struct tcp_pcb *pcb) { (void)pcb; return ERR_OK; }
// (the test keeps a closed pcb to look at; lwIP would free it)
err_t tcp_close(struct tcp_pcb *pcb) { pcb->closed = 1; return ERR_OK; }
void tcp_abort(struct tcp_pcb *pcb) { pcb->aborted = 1; }
void tcp_recved(struct tcp_pcb *pcb, u16_t len) { pcb->recved += len; }
unsigned tcp_sndbuf(struct tcp_pcb *pcb) { (void)pcb; return 4096; }

// ---- Radio -----------------------------------------------------------------
static unsigned char lent[256];
static unsigned radio_clock;
void *radio_dot_memory(size_t *size) {
  *size = sizeof lent;
  return lent;
}
int radio_entropy(unsigned char seed[32]) {
  memset(seed, 7, 32);
  return 1;
}
unsigned radio_unix_time(void) { return radio_clock; }
// What lwIP's resolver was handed.
static struct got {
  unsigned id, n;
  ip_addr_t from;
} got[16];
static unsigned got_count;
void violet_dns_answer(const unsigned char *m, unsigned n, const ip_addr_t *from) {
  assert(got_count < 16);
  got[got_count++] = (struct got){(unsigned)m[0] << 8 | m[1], n, *from};
}

// ---- The TLS session -------------------------------------------------------
// It opens with the host and clock it is given, sends a hello, and once the
// server's first bytes come the handshake ends as `verdict` says (1: the
// certificate checked; -1: refused with `error`).
static struct {
  char host[64];
  unsigned unix_s, opened, hello_sent, asked_count;
  int state, verdict, error;
  unsigned asked[16];
  unsigned char answers[4][64];
  unsigned answer_len[4], answers_count;
} fake;
size_t dot_size(void) { return 64; }
int dot_open(void *mem, size_t size, const char *host, const br_x509_trust_anchor *tas, size_t tas_num,
             const unsigned char seed[32], uint32_t unix_s) {
  (void)mem, (void)size, (void)seed;
  assert(tas == DOT_TAS && tas_num == DOT_TAS_NUM);
  snprintf(fake.host, sizeof fake.host, "%s", host);
  fake.unix_s = unix_s;
  fake.opened++;
  fake.hello_sent = 0;
  fake.state = 0;
  return unix_s != 0;
}
const unsigned char *dot_records(void *mem, size_t *len) {
  (void)mem;
  static const unsigned char hello[] = "hello";
  *len = fake.hello_sent ? 0 : 5;
  return hello;
}
void dot_records_sent(void *mem, size_t n) {
  (void)mem;
  if (n) fake.hello_sent = 1;
}
size_t dot_input(void *mem, const unsigned char *data, size_t len) {
  (void)mem, (void)data;
  if (fake.state == 0) fake.state = fake.verdict;
  return len;
}
int dot_ask(void *mem, const unsigned char *q, size_t n) {
  (void)mem, (void)n;
  assert(fake.asked_count < 16);
  fake.asked[fake.asked_count++] = (unsigned)q[0] << 8 | q[1];
  return 1;
}
size_t dot_answer(void *mem, unsigned char *out, size_t cap) {
  (void)mem;
  if (!fake.answers_count || fake.state != 1) return 0;
  size_t n = fake.answer_len[0];
  assert(n <= cap);
  memcpy(out, fake.answers[0], n);
  fake.answers_count--;
  memmove(fake.answers[0], fake.answers[1], sizeof fake.answers - sizeof fake.answers[0]);
  memmove(fake.answer_len, fake.answer_len + 1, sizeof fake.answer_len - sizeof fake.answer_len[0]);
  return n;
}
int dot_state(void *mem) { (void)mem; return fake.state; }
int dot_error(void *mem) { (void)mem; return fake.error; }

// ---- Helpers ---------------------------------------------------------------
static unsigned online = 1, wall, flags;
// A question as lwIP's dns_send builds one.
static unsigned question(unsigned char *q, unsigned id, const char *name) {
  memset(q, 0, 12);
  q[0] = id >> 8, q[1] = id & 255, q[2] = 1, q[5] = 1;
  unsigned at = 12;
  for (const char *p = name; *p;) {
    const char *dot = strchr(p, '.');
    unsigned n = dot ? (unsigned)(dot - p) : (unsigned)strlen(p);
    q[at++] = (unsigned char)n;
    memcpy(q + at, p, n);
    at += n;
    p += n + (dot != NULL);
  }
  q[at++] = 0;
  q[at++] = 0, q[at++] = 1, q[at++] = 0, q[at++] = 1;
  return at;
}
static ip_addr_t network_dns;
// lwIP sends a question: 1 if Radio took it (TLS, or nowhere), 0 if plain UDP.
static int ask(unsigned id, const char *name) {
  unsigned char q[300];
  unsigned n = question(q, id, name);
  struct pbuf p = {0, q, (u16_t)n, (u16_t)n};
  return violet_dot_send(&p, &network_dns);
}
static void tick(void) { violet_dot_poll(online, wall, flags); }
static void connected(void) {
  assert(last_pcb && last_pcb->connected);
  last_pcb->connected(NULL, last_pcb, ERR_OK);
}
static void server_says(void) {
  struct pbuf *p = pbuf_of("records", 7);
  assert(last_pcb->recv(NULL, last_pcb, p, ERR_OK) == ERR_OK);
}
static void answer(unsigned id) {
  unsigned char *a = fake.answers[fake.answers_count];
  unsigned n = question(a, id, "x.example");
  a[2] |= 0x80;
  fake.answer_len[fake.answers_count++] = n;
}
static const char *remote(void) {
  struct in_addr in = {last_pcb->remote.addr};
  return inet_ntoa(in);
}
static void reset(void) {
  violet_dot_poll(0, 0, 0);
  memset(&dot, 0, sizeof dot);
  memset(asks, 0, sizeof asks);
  memset(&fake, 0, sizeof fake);
  fake.verdict = 1;
  got_count = 0;
  last_pcb = NULL;
  pcbs_made = 0;
  fail_connect = 0;
  online = 1;
  wall = 1800000000;
  flags = DOT_FLAG_SYNCED;
  radio_clock = 0;
  now_ms += 100000;
  tick();
}

// ---- Tests -----------------------------------------------------------------
static void over_tls_and_back(void) {
  reset();
  wall = 1800000100;  // seen now; three seconds later it is 1800000103
  tick();
  now_ms += 3000;
  assert(ask(0x1234, "example.com") == 1);
  assert(pcbs_made == 1 && !strcmp(remote(), "9.9.9.9") && last_pcb->port == 853 && last_pcb->nagle_off);
  connected();
  assert(!strcmp(fake.host, "dns.quad9.net") && fake.unix_s == 1800000103);
  assert(last_pcb->out_len == 5 && !memcmp(last_pcb->out, "hello", 5));
  // (the question waits in the session until its handshake is done: dot.c stages it)
  assert(fake.asked_count == 1 && fake.asked[0] == 0x1234);
  server_says();
  assert(last_pcb->recved == 7);
  // An answer nobody asked for is dropped; the one asked for reaches lwIP
  // as from the server lwIP asked.
  answer(0x9999);
  answer(0x1234);
  server_says();
  assert(got_count == 1 && got[0].id == 0x1234 && got[0].from.addr == network_dns.addr);
  // Nothing else asked: after IDLE_MS the connection is closed, not reset.
  now_ms += IDLE_MS + 1;
  struct tcp_pcb *pcb = last_pcb;
  tick();
  assert(pcb->closed && !pcb->aborted && dot.phase == IDLE);
  // The supervisor's clock, when later than the runtime's, is the one used.
  radio_clock = 1900000000;
  assert(ask(0x2222, "example.org") == 1);
  connected();
  assert(fake.unix_s == 1900000000);
  assert(live_pbufs == 0);
}

static void time_servers_before_the_clock(void) {
  reset();
  flags = 0;
  tick();
  assert(ask(1, "time.cloudflare.com") == 0);
  assert(ask(2, "TIME.Google.com") == 0);
  assert(ask(3, "pool.ntp.org") == 0);
  assert(ask(4, "example.com") == 1);
  assert(ask(5, "time.cloudflare.com.evil.example") == 1);
  assert(ask(6, "xtime.google.com") == 1);
  flags = DOT_FLAG_SYNCED;
  tick();
  assert(ask(7, "time.cloudflare.com") == 1);
  // The person chose the network's resolver.
  flags = DOT_FLAG_SYNCED | DOT_FLAG_PLAIN;
  tick();
  assert(ask(8, "example.com") == 0);
  // The runtime cannot claim a tunnel: only Radio's VPN sets that.
  flags = DOT_FLAG_SYNCED | DOT_FLAG_TUNNEL;
  tick();
  assert(ask(9, "example.com") == 1);
  assert(sent_plain >= 4);
}

static void fails_closed_through_every_resolver(void) {
  reset();
  static const char *const order[] = {"9.9.9.9", "149.112.112.112", "1.1.1.1", "1.0.0.1", "9.9.9.9"};
  fail_connect = 1;
  assert(ask(0x77, "example.com") == 1);
  for (int k = 0; k < 4; k++) {
    assert(pcbs_made == (unsigned)k + 1 && !strcmp(remote(), order[k]));
    struct tcp_pcb *pcb = last_pcb;
    tick();
    assert(pcb->aborted);
    // lwIP asks again: still nothing in plain text.
    assert(ask(0x77, "example.com") == 1);
  }
  // A whole round failed: the next try waits RETRY_MS.
  assert(pcbs_made == 4);
  now_ms += RETRY_MS - 1;
  tick();
  assert(pcbs_made == 4);
  now_ms += 1;
  fail_connect = 0;
  tick();
  assert(pcbs_made == 5 && !strcmp(remote(), order[4]));
  assert(got_count == 0);
}

static void a_refused_certificate_moves_on(void) {
  reset();
  fake.verdict = -1;
  fake.error = 56;  // BR_ERR_X509_BAD_SERVER_NAME
  assert(ask(0x55, "example.com") == 1);
  connected();
  server_says();
  struct tcp_pcb *pcb = last_pcb;
  tick();
  assert(pcb->aborted && !strcmp(remote(), "149.112.112.112"));
  unsigned s[8];
  station_dot_stats(s);
  assert(s[6] == 56 && s[7] == 1 && s[5] >= 1);
  // The next one checks: the question goes there, once.
  fake.verdict = 1;
  connected();
  server_says();
  assert(fake.asked_count == 2 && fake.asked[1] == 0x55);
  assert(got_count == 0);
}

static void no_clock_no_session(void) {
  reset();
  wall = 0;
  tick();
  assert(ask(0x66, "example.com") == 1);
  struct tcp_pcb *pcb = last_pcb;
  connected();
  assert(fake.opened == 1 && fake.unix_s == 0);
  tick();
  assert(pcb->aborted && pcbs_made == 2);
}

static void asked_again(void) {
  reset();
  assert(ask(0x42, "example.com") == 1);
  connected();
  server_says();
  assert(ask(0x42, "example.com") == 1);
  assert(fake.asked_count == 1);
  // Another question with the same ID but another name is its own.
  assert(ask(0x42, "example.net") == 1);
  assert(fake.asked_count == 2);
  // The session is lost (a join takes the memory): lwIP's next try goes on a new one.
  violet_dot_lost();
  assert(dot.phase == IDLE);
  tick();
  assert(pcbs_made == 2);
  connected();
  server_says();
  assert(fake.asked_count == 4);
  assert(ask(0x42, "example.com") == 1);
  assert(fake.asked_count == 4);
}

static void connect_timeout(void) {
  reset();
  assert(ask(0x31, "example.com") == 1);
  struct tcp_pcb *pcb = last_pcb;
  now_ms += CONNECT_MS - 1;
  tick();
  assert(!pcb->aborted);
  now_ms += 1;
  tick();
  assert(pcb->aborted && !strcmp(remote(), "149.112.112.112"));
}

static void a_connection_reset(void) {
  reset();
  assert(ask(0x32, "example.com") == 1);
  connected();
  server_says();
  // lwIP frees a connection before it calls tcp_err.
  last_pcb->err(NULL, ERR_RST);
  tick();
  assert(pcbs_made == 2 && !strcmp(remote(), "149.112.112.112"));
  // The peer closing counts the same.
  connected();
  server_says();
  assert(last_pcb->recv(NULL, last_pcb, NULL, ERR_OK) == ERR_OK);
  struct tcp_pcb *pcb = last_pcb;
  tick();
  assert(pcb->aborted && pcbs_made == 3);
}

static void offline_and_old_questions(void) {
  reset();
  online = 0;
  tick();
  assert(ask(0x11, "example.com") == 1);
  assert(pcbs_made == 0);
  online = 1;
  tick();
  assert(pcbs_made == 0);
  // A question nobody answers is given up after ASK_MS, and nothing reconnects for it.
  fail_connect = 1;
  assert(ask(0x12, "example.com") == 1);
  now_ms += ASK_MS + 1;
  tick();
  unsigned made = pcbs_made;
  now_ms += RETRY_MS * 2;
  tick();
  assert(pcbs_made == made);
  // Going offline drops the connection.
  fail_connect = 0;
  assert(ask(0x13, "example.com") == 1);
  connected();
  struct tcp_pcb *pcb = last_pcb;
  online = 0;
  tick();
  assert(pcb->closed || pcb->aborted);
  assert(dot.phase == IDLE);
}

int main(void) {
  ipaddr_aton("192.168.1.1", &network_dns);
  over_tls_and_back();
  time_servers_before_the_clock();
  fails_closed_through_every_resolver();
  a_refused_certificate_moves_on();
  no_clock_no_session();
  asked_again();
  connect_timeout();
  a_connection_reset();
  offline_and_old_questions();
  puts("dot_lwip: ok");
  return 0;
}
