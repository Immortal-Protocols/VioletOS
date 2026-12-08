/* Host unit test of raw L3 cell_iface, native IPv6 + DNS64 + stateless 464XLAT (CLAT),
 * IPv4 CGNAT bearers, and Wi-Fi <-> Cellular failover against real lwIP 2.2.1. */
#include "cell_netif.h"
#include "clat464.h"
#include "lwip/dns.h"
#include "lwip/init.h"
#include "lwip/ip4.h"
#include "lwip/ip6.h"
#include "lwip/ip6_frag.h"
#include "lwip/netif.h"
#include "lwip/pbuf.h"
#include "lwip/priv/tcp_priv.h"
#include "lwip/timeouts.h"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern void open_sockets_poll(void *base, unsigned online);
extern int station_net_begin_join(const unsigned char *mac);
extern void station_net_close(void);
extern int station_net_has_address(void);
extern void station_net_poll(void);

/* ---- Stubs required by client.c / sockets.c / lwip ---- */
static unsigned now_ms = 1000;
static unsigned rand_seed = 0x13579bdfu;
static int wifi_link_frames;

unsigned radio_monotonic_ms(void) { return now_ms; }
void station_wpa_poll(void) {}
int guest_https(unsigned char *out) {
  (void)out;
  return 0;
}
int radio_random(unsigned char *out, size_t n) {
  for (size_t i = 0; i < n; i++) {
    rand_seed = rand_seed * 1664525u + 1013904223u;
    out[i] = (unsigned char)(rand_seed >> 24);
  }
  return 0;
}

static uint8_t wifi_tx_buf[64][1600];
static uint16_t wifi_tx_len[64];
static unsigned wifi_tx_count;

int radio_l2_send(const unsigned char *f, size_t n) {
  if (wifi_tx_count < 64 && n <= sizeof(wifi_tx_buf[0])) {
    memcpy(wifi_tx_buf[wifi_tx_count], f, n);
    wifi_tx_len[wifi_tx_count] = (uint16_t)n;
    wifi_tx_count++;
  }
  wifi_link_frames++;
  return 0;
}
int radio_l2_recv(unsigned char *out, size_t cap) {
  (void)out;
  (void)cap;
  return 0;
}

/* ---- Captured raw L3 cellular QMAP packets ---- */
#define MAX_CELL_TX 64
struct cap_pkt {
  uint8_t mux_id;
  uint16_t len;
  uint8_t data[1600];
};
static struct cap_pkt cell_tx[MAX_CELL_TX];
static unsigned cell_tx_count;
static int mock_ipa_ready = 1;

static int mock_qmap_tx(uint8_t mux_id, const uint8_t *pkt, uint16_t len) {
  assert(pkt != NULL && len >= 20 && len <= 1600);
  if (!mock_ipa_ready) return -1;
  assert(cell_tx_count < MAX_CELL_TX);
  cell_tx[cell_tx_count].mux_id = mux_id;
  cell_tx[cell_tx_count].len = len;
  memcpy(cell_tx[cell_tx_count].data, pkt, len);
  cell_tx_count++;
  return 0;
}

static int mock_ipa_is_ready(void) { return mock_ipa_ready; }

#define MAX_CELL_RX 80
static struct cap_pkt cell_rx_q[MAX_CELL_RX];
static unsigned cell_rx_head, cell_rx_tail;
static int mock_qmap_rx_pop(uint8_t *out_mux, uint8_t *out_pkt, uint16_t cap, uint16_t *out_len) {
  if (cell_rx_head == cell_rx_tail) return 0;
  const struct cap_pkt *q = &cell_rx_q[cell_rx_tail % MAX_CELL_RX];
  if (q->len > cap) return -2;
  *out_mux = q->mux_id;
  *out_len = q->len;
  memcpy(out_pkt, q->data, q->len);
  cell_rx_tail++;
  return 1;
}

static void reset_cell_tx(void) {
  cell_tx_count = 0;
  wifi_tx_count = 0;
  cell_rx_head = 0;
  cell_rx_tail = 0;
}

/* ---- Byte / Checksum helpers for building real wire packets ---- */
static uint16_t rd16(const uint8_t *p) { return (uint16_t)(((uint16_t)p[0] << 8) | p[1]); }
static void wr16(uint8_t *p, uint16_t v) { p[0] = (uint8_t)(v >> 8); p[1] = (uint8_t)v; }
static uint32_t rd32(const uint8_t *p) {
  return ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) | ((uint32_t)p[2] << 8) | p[3];
}
static void wr32(uint8_t *p, uint32_t v) {
  p[0] = (uint8_t)(v >> 24); p[1] = (uint8_t)(v >> 16);
  p[2] = (uint8_t)(v >> 8); p[3] = (uint8_t)v;
}

static uint16_t ones_sum_fold(uint32_t s) {
  while (s >> 16) s = (s & 0xffffu) + (s >> 16);
  return (uint16_t)~s;
}
static uint32_t sum_be(const uint8_t *p, uint16_t len) {
  uint32_t s = 0;
  for (uint16_t i = 0; i + 1 < len; i += 2) s += rd16(p + i);
  if (len & 1) s += (uint32_t)p[len - 1] << 8;
  return s;
}
static uint16_t ip4_hdr_cksum(const uint8_t *ip4) { return ones_sum_fold(sum_be(ip4, 20)); }
static uint16_t ip6_l4_cksum(const uint8_t src[16], const uint8_t dst[16],
                             uint8_t proto, const uint8_t *l4, uint16_t len) {
  uint32_t s = sum_be(src, 16) + sum_be(dst, 16) + len + proto + sum_be(l4, len);
  uint16_t c = ones_sum_fold(s);
  return (proto == 17 && c == 0) ? 0xffffu : c;
}
static uint16_t ip4_l4_cksum(const uint8_t src[4], const uint8_t dst[4],
                             uint8_t proto, const uint8_t *l4, uint16_t len) {
  uint32_t s = sum_be(src, 4) + sum_be(dst, 4) + len + proto + sum_be(l4, len);
  uint16_t c = ones_sum_fold(s);
  return (proto == 17 && c == 0) ? 0xffffu : c;
}

/* Respond to an outgoing IPv6 DNS query with an AAAA answer using DNS64 / native v6. */
static void reply_dns6(const uint8_t *req_v6, uint16_t req_len,
                       const uint8_t answer_v6[16], uint32_t ttl_s) {
  assert(req_len > 48 && req_v6[6] == 17);
  uint16_t sport = rd16(req_v6 + 40);
  uint16_t dport = rd16(req_v6 + 42);
  assert(dport == 53);
  const uint8_t *dns_q = req_v6 + 48;
  uint16_t q_len = (uint16_t)(req_len - 48);

  uint8_t pkt[512];
  memset(pkt, 0, sizeof(pkt));
  uint16_t qname_end = 12;
  while (qname_end < q_len && dns_q[qname_end] != 0)
    qname_end += (uint16_t)(1 + dns_q[qname_end]);
  qname_end++; /* null label */
  uint16_t qsection_end = (uint16_t)(qname_end + 4);
  assert(qsection_end <= q_len);
  uint16_t qtype = rd16(dns_q + qname_end);
  assert(qtype == 28); /* AAAA */

  uint8_t *dns_r = pkt + 48;
  memcpy(dns_r, dns_q, qsection_end);
  dns_r[2] = 0x81; dns_r[3] = 0x80; /* Standard query response, no error */
  wr16(dns_r + 4, 1); /* QDCOUNT */
  wr16(dns_r + 6, 1); /* ANCOUNT */
  wr16(dns_r + 8, 0);
  wr16(dns_r + 10, 0);

  uint16_t pos = qsection_end;
  wr16(dns_r + pos, 0xc00cu); pos += 2; /* PTR to query name */
  wr16(dns_r + pos, 28); pos += 2;      /* TYPE AAAA */
  wr16(dns_r + pos, 1); pos += 2;       /* CLASS IN */
  wr32(dns_r + pos, ttl_s); pos += 4;   /* TTL */
  wr16(dns_r + pos, 16); pos += 2;      /* RDLENGTH */
  memcpy(dns_r + pos, answer_v6, 16); pos += 16;

  uint16_t udp_len = (uint16_t)(8 + pos);
  pkt[0] = 0x60;
  wr16(pkt + 4, udp_len);
  pkt[6] = 17;
  pkt[7] = 64;
  memcpy(pkt + 8, req_v6 + 24, 16);  /* src = DNS server */
  memcpy(pkt + 24, req_v6 + 8, 16);  /* dst = UE */

  wr16(pkt + 40, 53);
  wr16(pkt + 42, sport);
  wr16(pkt + 44, udp_len);
  wr16(pkt + 46, 0);
  wr16(pkt + 46, ip6_l4_cksum(pkt + 8, pkt + 24, 17, pkt + 40, udp_len));

  assert(cell_netif_rx_l3(1, pkt, (uint16_t)(40 + udp_len)) == 0);
}

/* Respond to an outgoing IPv4 DNS query (e.g. CGNAT IPv4 APN). */
static void reply_dns4(const uint8_t *req_v4, uint16_t req_len,
                       const uint8_t answer_v4[4], uint32_t ttl_s) {
  assert(req_len > 28 && req_v4[9] == 17);
  uint16_t sport = rd16(req_v4 + 20);
  assert(rd16(req_v4 + 22) == 53);
  const uint8_t *dns_q = req_v4 + 28;
  uint16_t q_len = (uint16_t)(req_len - 28);
  uint16_t qname_end = 12;
  while (qname_end < q_len && dns_q[qname_end] != 0)
    qname_end += (uint16_t)(1 + dns_q[qname_end]);
  qname_end++;
  uint16_t qsection_end = (uint16_t)(qname_end + 4);
  assert(rd16(dns_q + qname_end) == 1); /* TYPE A */

  uint8_t pkt[512];
  memset(pkt, 0, sizeof(pkt));
  uint8_t *dns_r = pkt + 28;
  memcpy(dns_r, dns_q, qsection_end);
  dns_r[2] = 0x81; dns_r[3] = 0x80;
  wr16(dns_r + 4, 1);
  wr16(dns_r + 6, 1);
  uint16_t pos = qsection_end;
  wr16(dns_r + pos, 0xc00cu); pos += 2;
  wr16(dns_r + pos, 1); pos += 2;
  wr16(dns_r + pos, 1); pos += 2;
  wr32(dns_r + pos, ttl_s); pos += 4;
  wr16(dns_r + pos, 4); pos += 2;
  memcpy(dns_r + pos, answer_v4, 4); pos += 4;

  uint16_t udp_len = (uint16_t)(8 + pos);
  pkt[0] = 0x45;
  wr16(pkt + 2, (uint16_t)(20 + udp_len));
  wr16(pkt + 6, 0x4000);
  pkt[8] = 64;
  pkt[9] = 17;
  memcpy(pkt + 12, req_v4 + 16, 4);
  memcpy(pkt + 16, req_v4 + 12, 4);
  wr16(pkt + 10, ip4_hdr_cksum(pkt));

  wr16(pkt + 20, 53);
  wr16(pkt + 22, sport);
  wr16(pkt + 24, udp_len);
  wr16(pkt + 26, ip4_l4_cksum(pkt + 12, pkt + 16, 17, pkt + 20, udp_len));
  assert(cell_netif_rx_l3(1, pkt, (uint16_t)(20 + udp_len)) == 0);
}

/* ---- Fake NET2 shared memory region matching sockets.c wide layout ---- */
enum {
  W_MAGIC = 0x3254454e,
#ifdef VIOLET_FOGONA_WIDE_SOCKETS
  W_TX = 65536,
#else
  W_TX = 8192,
#endif
#ifdef VIOLET_FOGONA_WIDE_SOCKETS
  W_RX = 262144,
#elif defined(VIOLET_WIDE_SOCKETS)
  W_RX = 65536,
#else
  W_RX = 16384,
#endif
  W_HEADERS = 0x1000,
  W_HEADER = 512,
  W_NAME = 256,
  W_RINGS_A = 0x5000,
#ifdef VIOLET_FOGONA_WIDE_SOCKETS
  W_FIRST = 0,
#elif defined(VIOLET_WIDE_SOCKETS)
  W_FIRST = 3,
#else
  W_FIRST = 9,
#endif
  W_RINGS_B = 0x43000,
#ifdef VIOLET_FOGONA_WIDE_SOCKETS
  W_EXTENT = 0x1000000,
#elif defined(VIOLET_WIDE_SOCKETS)
  W_EXTENT = 0x300000,
#else
  W_EXTENT = 0x100000,
#endif
  W_CMD_CONNECT = 1,
  W_CMD_CLOSE = 2,
  W_CMD_UDP = 3,
  W_IDLE = 0,
  W_CONNECTING = 1,
  W_OPEN = 2,
  W_FAILED = 4,
};

struct host_slot {
  unsigned cmd_seq, cmd, done_seq, state, error, ip, port, tx_head, tx_tail, rx_head, rx_tail, shut;
  unsigned local_port, local_ip, owner, waiting;
  char name[W_NAME];
  unsigned tx_pending;
  unsigned char spare[W_HEADER - 68 - W_NAME];
};
static uint8_t *net_region;
static struct host_slot *slot_hdr(int i) {
  return (struct host_slot *)(net_region + W_HEADERS + i * W_HEADER);
}
static uint8_t *slot_tx_ring(int i) {
  unsigned off = i < W_FIRST ? (unsigned)(W_RINGS_A + i * (W_TX + W_RX))
                             : (unsigned)(W_RINGS_B + (i - W_FIRST) * (W_TX + W_RX));
  return net_region + off;
}
static uint8_t *slot_rx_ring(int i) { return slot_tx_ring(i) + W_TX; }

static void init_net_region(void) {
  if (!net_region) net_region = calloc(1, W_EXTENT);
  memset(net_region, 0, W_EXTENT);
  ((unsigned *)net_region)[5] = W_EXTENT;
  open_sockets_poll(net_region, 0);
}

static void tick(unsigned ms, unsigned online) {
  now_ms += ms;
  station_net_poll();
  open_sockets_poll(net_region, online);
}

/* Peer TCP responder for IPv6 (including NAT64) packets on cell_tx[]. */
static void send_v6_tcp_synack_or_ack(const uint8_t *tx_v6, uint16_t tx_len,
                                       const char *reply_payload) {
  assert(tx_len >= 60 && tx_v6[6] == 6);
  uint16_t dport = rd16(tx_v6 + 40);
  uint16_t sport = rd16(tx_v6 + 42);
  uint32_t seq = rd32(tx_v6 + 44);
  uint8_t flags = tx_v6[53];
  uint16_t tx_doff = (uint16_t)((tx_v6[52] >> 4) * 4u);
  uint16_t tx_pay = (uint16_t)(tx_len - 40 - tx_doff);

  uint8_t pkt[1600];
  memset(pkt, 0, sizeof(pkt));
  uint16_t plen = reply_payload ? (uint16_t)strlen(reply_payload) : 0;
  uint16_t tcp_len = (uint16_t)(20 + plen);

  pkt[0] = 0x60;
  wr16(pkt + 4, tcp_len);
  pkt[6] = 6;
  pkt[7] = 64;
  memcpy(pkt + 8, tx_v6 + 24, 16);
  memcpy(pkt + 24, tx_v6 + 8, 16);

  uint8_t *tcp = pkt + 40;
  wr16(tcp, sport);
  wr16(tcp + 2, dport);
  if (flags & 0x02) {
    wr32(tcp + 4, 0x10002000u);
    wr32(tcp + 8, seq + 1);
    tcp[12] = 0x50;
    tcp[13] = 0x12; /* SYN+ACK */
  } else {
    wr32(tcp + 4, 0x10002001u);
    wr32(tcp + 8, seq + tx_pay);
    tcp[12] = 0x50;
    tcp[13] = plen ? 0x18 : 0x10; /* PSH+ACK or ACK */
    if (plen) memcpy(tcp + 20, reply_payload, plen);
  }
  wr16(tcp + 14, 65535);
  wr16(tcp + 16, ip6_l4_cksum(pkt + 8, pkt + 24, 6, tcp, tcp_len));
  assert(cell_netif_rx_l3(1, pkt, (uint16_t)(40 + tcp_len)) == 0);
}

static void send_v4_tcp_synack_or_ack(const uint8_t *tx_v4, uint16_t tx_len,
                                       const char *reply_payload) {
  assert(tx_len >= 40 && tx_v4[9] == 6);
  uint16_t ihl = (uint16_t)((tx_v4[0] & 0x0fu) * 4u);
  uint16_t sport = rd16(tx_v4 + ihl);
  uint16_t dport = rd16(tx_v4 + ihl + 2);
  uint32_t seq = rd32(tx_v4 + ihl + 4);
  uint8_t flags = tx_v4[ihl + 13];
  uint16_t doff = (uint16_t)((tx_v4[ihl + 12] >> 4) * 4u);
  uint16_t pay = (uint16_t)(tx_len - ihl - doff);

  uint8_t pkt[1600];
  memset(pkt, 0, sizeof(pkt));
  uint16_t plen = reply_payload ? (uint16_t)strlen(reply_payload) : 0;
  uint16_t tcp_len = (uint16_t)(20 + plen);

  pkt[0] = 0x45;
  wr16(pkt + 2, (uint16_t)(20 + tcp_len));
  wr16(pkt + 6, 0x4000);
  pkt[8] = 64;
  pkt[9] = 6;
  memcpy(pkt + 12, tx_v4 + 16, 4);
  memcpy(pkt + 16, tx_v4 + 12, 4);
  wr16(pkt + 10, ip4_hdr_cksum(pkt));

  uint8_t *tcp = pkt + 20;
  wr16(tcp, dport);
  wr16(tcp + 2, sport);
  if (flags & 0x02) {
    wr32(tcp + 4, 0x20003000u);
    wr32(tcp + 8, seq + 1);
    tcp[12] = 0x50;
    tcp[13] = 0x12;
  } else {
    wr32(tcp + 4, 0x20003001u);
    wr32(tcp + 8, seq + pay);
    tcp[12] = 0x50;
    tcp[13] = plen ? 0x18 : 0x10;
    if (plen) memcpy(tcp + 20, reply_payload, plen);
  }
  wr16(tcp + 14, 65535);
  wr16(tcp + 16, ip4_l4_cksum(pkt + 12, pkt + 16, 6, tcp, tcp_len));
  assert(cell_netif_rx_l3(1, pkt, (uint16_t)(20 + tcp_len)) == 0);
}

/* ---- Tests ---- */
static void test_clat464_unit(void) {
  /* 1. RFC 7050 ipv4only.arpa /96 prefix detection */
  uint8_t arpa_v6[16] = {
    0x00, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 0, 170
  };
  uint8_t pfx[16] = {0};
  uint8_t plen = 0;
  assert(clat464_prefix_from_ipv4only_arpa(arpa_v6, &plen, pfx) == 1);
  assert(plen == 96);
  assert(pfx[0] == 0x00 && pfx[1] == 0x64 && pfx[2] == 0xff && pfx[3] == 0x9b);
  for (int i = 4; i < 16; i++) assert(pfx[i] == 0);

  /* Check /64 NAT64 prefix extraction too */
  uint8_t arpa_v6_64[16] = {
    0x20, 0x01, 0x0d, 0xb8, 0x06, 0x40, 0x00, 0x00,
    0x00, 192, 0, 0, 171, 0, 0, 0
  };
  assert(clat464_prefix_from_ipv4only_arpa(arpa_v6_64, &plen, pfx) == 1);
  assert(plen == 64);

  /* 2. Stateless RFC 7915 UDP (with 0 checksum -> computed v6 csum -> adjusted v4 csum) */
  struct clat464_cfg cfg;
  memset(&cfg, 0, sizeof(cfg));
  cfg.active = 1;
  cfg.prefix_len = 96;
  memcpy(cfg.nat64_prefix, arpa_v6, 12);
  uint8_t ue64[8] = {0x26, 0x07, 0xfb, 0x90, 0x12, 0x34, 0x56, 0x78};
  uint8_t v4_local[4] = {192, 0, 0, 4};
  clat464_make_src_v6(ue64, cfg.nat64_prefix, 96, v4_local, cfg.src_v6);
  cfg.src_v4_be = CLAT464_LOCAL_IP4_BE(192, 0, 0, 4);
  cfg.mtu = 1420;

  uint8_t v4_pkt[64];
  memset(v4_pkt, 0, sizeof(v4_pkt));
  v4_pkt[0] = 0x45;
  wr16(v4_pkt + 2, 20 + 13);
  wr16(v4_pkt + 4, 0x1234);
  wr16(v4_pkt + 6, 0x4000);
  v4_pkt[8] = 64;
  v4_pkt[9] = 17;
  memcpy(v4_pkt + 12, v4_local, 4);
  v4_pkt[16] = 1; v4_pkt[17] = 1; v4_pkt[18] = 1; v4_pkt[19] = 1;
  wr16(v4_pkt + 10, ip4_hdr_cksum(v4_pkt));
  wr16(v4_pkt + 20, 50000);
  wr16(v4_pkt + 22, 5353);
  wr16(v4_pkt + 24, 13);
  wr16(v4_pkt + 26, 0); /* IPv4 UDP 0 checksum must become valid non-zero IPv6 UDP csum! */
  memcpy(v4_pkt + 28, "hello", 5);

  uint8_t v6_pkt[128];
  uint16_t v6_len = 0;
  assert(clat464_4to6(&cfg, v4_pkt, 33, v6_pkt, sizeof(v6_pkt), &v6_len) == 0);
  assert(v6_len == 53);
  assert((v6_pkt[0] >> 4) == 6 && v6_pkt[6] == 17 && v6_pkt[7] == 63);
  assert(memcmp(v6_pkt + 8, cfg.src_v6, 16) == 0);
  assert(v6_pkt[36] == 1 && v6_pkt[37] == 1 && v6_pkt[38] == 1 && v6_pkt[39] == 1);
  assert(rd16(v6_pkt + 46) != 0);
  {
    uint16_t got = rd16(v6_pkt + 46);
    wr16(v6_pkt + 46, 0);
    assert(ip6_l4_cksum(v6_pkt + 8, v6_pkt + 24, 17, v6_pkt + 40, 13) == got);
    wr16(v6_pkt + 46, got);
  }

  /* Translate back 6 -> 4 (swap src/dst IPv6) */
  uint8_t reply_v6[128];
  memcpy(reply_v6, v6_pkt, v6_len);
  memcpy(reply_v6 + 8, v6_pkt + 24, 16);
  memcpy(reply_v6 + 24, v6_pkt + 8, 16);
  wr16(reply_v6 + 40, 5353);
  wr16(reply_v6 + 42, 50000);
  wr16(reply_v6 + 46, 0);
  wr16(reply_v6 + 46, ip6_l4_cksum(reply_v6 + 8, reply_v6 + 24, 17, reply_v6 + 40, 13));

  uint8_t back_v4[128];
  uint16_t back_len = 0, ptb = 0;
  assert(clat464_6to4(&cfg, reply_v6, v6_len, back_v4, sizeof(back_v4), &back_len, &ptb) == 1);
  assert(back_len == 33 && ptb == 0);
  assert(back_v4[9] == 17 && back_v4[12] == 1 && back_v4[19] == 4);
  {
    uint16_t got = rd16(back_v4 + 26);
    wr16(back_v4 + 26, 0);
    assert(ip4_l4_cksum(back_v4 + 12, back_v4 + 16, 17, back_v4 + 20, 13) == got);
    wr16(back_v4 + 26, got);
  }
  assert(memcmp(back_v4 + 28, "hello", 5) == 0);

  /* 3. ICMPv4 Echo Request -> ICMPv6 Echo Request & ICMPv6 Packet Too Big -> ICMPv4 Frag Needed */
  uint8_t icmp4[28];
  memset(icmp4, 0, sizeof(icmp4));
  icmp4[0] = 0x45;
  wr16(icmp4 + 2, 28);
  wr16(icmp4 + 6, 0x4000);
  icmp4[8] = 64; icmp4[9] = 1;
  memcpy(icmp4 + 12, v4_local, 4);
  icmp4[16] = 8; icmp4[17] = 8; icmp4[18] = 8; icmp4[19] = 8;
  wr16(icmp4 + 10, ip4_hdr_cksum(icmp4));
  icmp4[20] = 8; /* Echo Req */
  wr16(icmp4 + 24, 0xabcd);
  wr16(icmp4 + 26, 1);
  wr16(icmp4 + 22, ones_sum_fold(sum_be(icmp4 + 20, 8)));

  assert(clat464_4to6(&cfg, icmp4, 28, v6_pkt, sizeof(v6_pkt), &v6_len) == 0);
  assert(v6_len == 48 && v6_pkt[6] == 58 && v6_pkt[40] == 128);
  {
    uint16_t got = rd16(v6_pkt + 42);
    wr16(v6_pkt + 42, 0);
    assert(ip6_l4_cksum(v6_pkt + 8, v6_pkt + 24, 58, v6_pkt + 40, 8) == got);
    wr16(v6_pkt + 42, got);
  }

  uint8_t ptb_v6[48];
  memset(ptb_v6, 0, sizeof(ptb_v6));
  ptb_v6[0] = 0x60; wr16(ptb_v6 + 4, 8); ptb_v6[6] = 58; ptb_v6[7] = 64;
  memcpy(ptb_v6 + 8, v6_pkt + 24, 16);
  memcpy(ptb_v6 + 24, cfg.src_v6, 16);
  ptb_v6[40] = 2; /* Packet Too Big */
  wr32(ptb_v6 + 44, 1340);
  wr16(ptb_v6 + 42, ip6_l4_cksum(ptb_v6 + 8, ptb_v6 + 24, 58, ptb_v6 + 40, 8));
  assert(clat464_6to4(&cfg, ptb_v6, 48, back_v4, sizeof(back_v4), &back_len, &ptb) == 1);
  assert(ptb == 1320 && back_v4[20] == 3 && back_v4[21] == 4 && rd16(back_v4 + 26) == 1320);

  /* 4. IPv4 fragment -> IPv6 Frag Header (44) -> IPv4 fragment roundtrip */
  uint8_t frag4[28];
  memset(frag4, 0, sizeof(frag4));
  frag4[0] = 0x45; wr16(frag4 + 2, 28); wr16(frag4 + 4, 0x4242);
  wr16(frag4 + 6, 0x2000 | 4); /* MF=1, off=32B */
  frag4[8] = 64; frag4[9] = 17;
  memcpy(frag4 + 12, v4_local, 4);
  frag4[16] = 1; frag4[17] = 1; frag4[18] = 1; frag4[19] = 1;
  memcpy(frag4 + 20, "FRAGMENT", 8);
  assert(clat464_4to6(&cfg, frag4, 28, v6_pkt, sizeof(v6_pkt), &v6_len) == 0);
  assert(v6_len == 56 && v6_pkt[6] == 44 && v6_pkt[40] == 17 && (rd16(v6_pkt + 42) == (32u | 1u)));
  memcpy(v6_pkt + 8, cfg.nat64_prefix, 12);
  v6_pkt[20] = 1; v6_pkt[21] = 1; v6_pkt[22] = 1; v6_pkt[23] = 1;
  memcpy(v6_pkt + 24, cfg.src_v6, 16);
  assert(clat464_6to4(&cfg, v6_pkt, v6_len, back_v4, sizeof(back_v4), &back_len, &ptb) == 1);
  assert(back_len == 28 && rd16(back_v4 + 6) == (0x2000u | 4u) && memcmp(back_v4 + 20, "FRAGMENT", 8) == 0);

  printf("ok   clat464 stateless RFC 7915 + RFC 7050 unit checks\n");
}

static void configure_tmo_ipv6_bearer(uint8_t pco_nat64) {
  struct cell_bearer_cfg cfg;
  memset(&cfg, 0, sizeof(cfg));
  cfg.wds_up = CELL_WDS_V6;
  cfg.mux_id = 1;
  cfg.has_v6 = 1;
  cfg.v6_prefix_len = 64;
  cfg.mtu = 1420;
  /* 2607:fb90:abcd:0001::10 */
  uint8_t v6_addr[16] = {0x26, 0x07, 0xfb, 0x90, 0xab, 0xcd, 0x00, 0x01,
                         0, 0, 0, 0, 0, 0, 0, 0x10};
  /* fd00:976a::9 (T-Mobile DNS64) */
  uint8_t v6_dns[16] = {0xfd, 0x00, 0x97, 0x6a, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x09};
  memcpy(cfg.v6_addr, v6_addr, 16);
  memcpy(cfg.v6_dns1, v6_dns, 16);
  if (pco_nat64) {
    cfg.pco_nat64_valid = 1;
    cfg.pco_nat64_prefix_len = 96;
    cfg.pco_nat64_prefix[0] = 0x00;
    cfg.pco_nat64_prefix[1] = 0x64;
    cfg.pco_nat64_prefix[2] = 0xff;
    cfg.pco_nat64_prefix[3] = 0x9b;
  }
  cell_netif_apply_config(&cfg);
}

static void test_cell_ipv6_dns64_clat_and_failover(void) {
  init_net_region();
  cell_netif_set_io(mock_qmap_tx, NULL, mock_ipa_is_ready);
  reset_cell_tx();

  /* Configure T-Mobile fast.t-mobile.com IPv6-only bearer WITHOUT PCO (discover via ipv4only.arpa). */
  configure_tmo_ipv6_bearer(0);
  struct netif *cl = cell_netif_ptr();
  assert(cell_netif_is_attached() == 1);
  assert(cell_netif_is_online() == 1);
  /* Pure L3: NO ETHARP, NO BROADCAST */
  assert((cl->flags & (NETIF_FLAG_ETHARP | NETIF_FLAG_BROADCAST)) == 0);
  assert(cell_netif_sync_route(0, 0) == 1);
  assert(cell_netif_is_default() == 1);
  assert(cell_netif_dns_addrtype() == LWIP_DNS_ADDRTYPE_IPV6_IPV4);

  /* ipv4only.arpa AAAA query must have gone out over QMAP L3 IPv6 (no Ethernet header!) */
  assert(cell_tx_count >= 1);
  const struct cap_pkt *q0 = &cell_tx[0];
  assert(q0->mux_id == 1 && (q0->data[0] >> 4) == 6 && q0->data[6] == 17);
  uint8_t nat64_arpa[16] = {0x00, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 0, 170};
  reply_dns6(q0->data, q0->len, nat64_arpa, 600);
  assert(cell_netif_clat_active() == 1);

  /* 1. IPv4 literal connect (1.1.1.1:443) -> CLAT 4->6 SYN -> NAT64 reply 6->4 -> data roundtrip! */
  reset_cell_tx();
  struct host_slot *s0 = slot_hdr(0);
  s0->owner = 1;
  s0->cmd = W_CMD_CONNECT;
  s0->ip = 0x01010101u;
  s0->port = 443;
  s0->cmd_seq = 1;
  tick(10, 1);
  assert(cell_tx_count == 1);
  assert((cell_tx[0].data[0] >> 4) == 6 && cell_tx[0].data[6] == 6);
  /* Destination must be NAT64 64:ff9b::1.1.1.1 */
  assert(cell_tx[0].data[36] == 1 && cell_tx[0].data[39] == 1);
  send_v6_tcp_synack_or_ack(cell_tx[0].data, cell_tx[0].len, NULL);
  tick(10, 1);
  assert(s0->state == W_OPEN);

  /* Send "GET /" and verify peer receives it and replies "HTTP" into NET2 RX ring. */
  reset_cell_tx();
  memcpy(slot_tx_ring(0), "GET /", 5);
  s0->tx_head = 5;
  tick(10, 1);
  assert(cell_tx_count == 1);
  send_v6_tcp_synack_or_ack(cell_tx[0].data, cell_tx[0].len, "HTTP");
  tick(10, 1);
  assert(s0->rx_head - s0->rx_tail == 4);
  assert(memcmp(slot_rx_ring(0), "HTTP", 4) == 0);

  /* 2. Native IPv6 hostname ("v6.example") via DNS64/AAAA on slot 1 (WITHOUT CLAT!) */
  reset_cell_tx();
  struct host_slot *s1 = slot_hdr(1);
  s1->owner = 1;
  s1->cmd = W_CMD_CONNECT;
  strcpy(s1->name, "v6.example");
  s1->port = 443;
  s1->cmd_seq = 1;
  tick(10, 1);
  assert(cell_tx_count == 1); /* AAAA DNS query */
  uint8_t native_v6[16] = {0x26, 0x06, 0x47, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10, 0x01};
  reply_dns6(cell_tx[0].data, cell_tx[0].len, native_v6, 120);
  reset_cell_tx();
  tick(10, 1);
  assert(cell_tx_count == 1);
  assert((cell_tx[0].data[0] >> 4) == 6 && memcmp(cell_tx[0].data + 24, native_v6, 16) == 0);
  /* Native IPv6 source must be bearer's address (NOT CLAT's synthetic src_v6!) */
  struct clat464_cfg clat_now;
  cell_netif_get_clat_cfg(&clat_now);
  assert(memcmp(cell_tx[0].data + 8, clat_now.src_v6, 16) != 0);
  assert(cell_tx[0].data[23] == 0x10);
  send_v6_tcp_synack_or_ack(cell_tx[0].data, cell_tx[0].len, NULL);
  tick(10, 1);
  assert(s1->state == W_OPEN);

  /* 3. Modem resetting guard (`!ready_fn()` -> TX fails cleanly without enqueueing) */
  mock_ipa_ready = 0;
  reset_cell_tx();
  memcpy(slot_tx_ring(1), "PING", 4);
  s1->tx_head = 4;
  tick(10, 1);
  assert(cell_tx_count == 0);
  mock_ipa_ready = 1;

  /* 4. Failover Cellular -> Wi-Fi drops stale PCBs and restores Wi-Fi route + DNS + flushes cache! */
  unsigned char mac[6] = {0x02, 0x11, 0x22, 0x33, 0x44, 0x55};
  assert(station_net_begin_join(mac) == 1);
  ip4_addr_t w_ip, w_mask, w_gw;
  IP4_ADDR(&w_ip, 192, 168, 1, 50);
  IP4_ADDR(&w_mask, 255, 255, 255, 0);
  IP4_ADDR(&w_gw, 192, 168, 1, 1);
  netif_set_addr(station_wifi_netif(), &w_ip, &w_mask, &w_gw);
  ip_addr_t w_dns;
  IP_ADDR4(&w_dns, 192, 168, 1, 1);
  assert(cell_netif_sync_route(1, 0) == 1);
  dns_setserver(0, &w_dns);
  assert(netif_default == station_wifi_netif());
  assert(cell_netif_dns_addrtype() == LWIP_DNS_ADDRTYPE_IPV4);

  tick(10, 1);
  /* Previously open Cellular native IPv6 and CLAT PCBs must have been dropped on failover! */
  assert(s0->state == W_FAILED);
  assert(s1->state == W_FAILED);

  /* Failover Wi-Fi -> Cellular again: must switch DNS back to fd00:976a::9 AND flush "v6.example"! */
  reset_cell_tx();
  assert(cell_netif_sync_route(0, 0) == 1);
  assert(netif_default == cl);
  const ip_addr_t *d0 = dns_getserver(0);
  assert(IP_IS_V6(d0) && ((const uint8_t *)ip_2_ip6(d0)->addr)[0] == 0xfd);

  /* Re-resolving "v6.example" MUST send a fresh DNS query over Cellular DNS64 (cache flushed!). */
  reset_cell_tx();
  struct host_slot *s2 = slot_hdr(2);
  s2->owner = 1;
  s2->cmd = W_CMD_CONNECT;
  strcpy(s2->name, "v6.example");
  s2->port = 443;
  s2->cmd_seq = 2;
  tick(10, 1);
  assert(cell_tx_count == 1 && (cell_tx[0].data[0] >> 4) == 6 && cell_tx[0].data[6] == 17);

  /* Switch back Wi-Fi up: saved Wi-Fi DNS 192.168.1.1 must be restored! */
  assert(cell_netif_sync_route(1, 0) == 1);
  assert(IP_IS_V4(dns_getserver(0)));
  assert(ip4_addr_get_u32(ip_2_ip4(dns_getserver(0))) == ip4_addr_get_u32(&w_dns.u_addr.ip4));
  station_net_close();
  cell_netif_close();
  printf("ok   cell_iface IPv6+DNS64+CLAT and Wi-Fi<->Cellular failover\n");
}

static void test_cell_ipv4_wholesale_cgnat(void) {
  init_net_region();
  cell_netif_set_io(mock_qmap_tx, NULL, mock_ipa_is_ready);
  reset_cell_tx();

  struct cell_bearer_cfg cfg;
  memset(&cfg, 0, sizeof(cfg));
  cfg.wds_up = CELL_WDS_V4;
  cfg.mux_id = 1;
  cfg.has_v4 = 1;
  cfg.mtu = 1500;
  cfg.v4_addr_host = 0x0a4d0102u; /* 10.77.1.2 (T-Mobile/MVNO wholesale CGNAT) */
  cfg.v4_mask_host = 0xfffffffcu;
  cfg.v4_gw_host = 0x0a4d0101u;
  cfg.v4_dns1_host = 0x0a000001u;
  cell_netif_apply_config(&cfg);
  assert(cell_netif_sync_route(0, 0) == 1);
  assert(cell_netif_clat_active() == 0);
  assert(cell_netif_dns_addrtype() == LWIP_DNS_ADDRTYPE_IPV4);

  struct host_slot *s3 = slot_hdr(3);
  s3->owner = 2;
  s3->cmd = W_CMD_CONNECT;
  strcpy(s3->name, "v4.wholesale");
  s3->port = 80;
  s3->cmd_seq = 1;
  tick(10, 1);
  assert(cell_tx_count == 1 && (cell_tx[0].data[0] >> 4) == 4 && cell_tx[0].data[9] == 17);
  uint8_t ans4[4] = {93, 184, 216, 34};
  reply_dns4(cell_tx[0].data, cell_tx[0].len, ans4, 300);

  reset_cell_tx();
  tick(10, 1);
  assert(cell_tx_count == 1 && (cell_tx[0].data[0] >> 4) == 4 && cell_tx[0].data[9] == 6);
  send_v4_tcp_synack_or_ack(cell_tx[0].data, cell_tx[0].len, NULL);
  tick(10, 1);
  assert(s3->state == W_OPEN);

  cell_netif_close();
  printf("ok   cell_iface IPv4-only wholesale CGNAT bearer\n");
}

static void send_v6_udp_reply(const uint8_t *tx_v6, uint16_t tx_len,
                              const char *reply_payload) {
  assert(tx_len >= 48 && tx_v6[6] == 17);
  uint16_t sport = rd16(tx_v6 + 40);
  uint16_t dport = rd16(tx_v6 + 42);
  uint16_t plen = (uint16_t)strlen(reply_payload);
  uint16_t udp_len = (uint16_t)(8 + plen);
  uint8_t pkt[1600];
  memset(pkt, 0, sizeof(pkt));
  pkt[0] = 0x60;
  wr16(pkt + 4, udp_len);
  pkt[6] = 17;
  pkt[7] = 64;
  memcpy(pkt + 8, tx_v6 + 24, 16);
  memcpy(pkt + 24, tx_v6 + 8, 16);
  wr16(pkt + 40, dport);
  wr16(pkt + 42, sport);
  wr16(pkt + 44, udp_len);
  memcpy(pkt + 48, reply_payload, plen);
  wr16(pkt + 46, ip6_l4_cksum(pkt + 8, pkt + 24, 17, pkt + 40, udp_len));
  assert(cell_rx_head - cell_rx_tail < 8);
  struct cap_pkt *q = &cell_rx_q[cell_rx_head++ % 8];
  q->mux_id = 1;
  q->len = (uint16_t)(40 + udp_len);
  memcpy(q->data, pkt, q->len);
}

static void test_cell_pco_udp_and_shared_128_coexistence(void) {
  init_net_region();
  cell_netif_set_io(mock_qmap_tx, mock_qmap_rx_pop, mock_ipa_is_ready);
  reset_cell_tx();

  /* 1. Bearer with PCO NAT64 prefix activates CLAT immediately (no ipv4only.arpa query). */
  configure_tmo_ipv6_bearer(1);
  assert(cell_netif_sync_route(0, 0) == 1);
  assert(cell_netif_clat_active() == 1);
  assert(cell_tx_count == 0);

  /* Open UDP slot 0 and send "HELO" to 8.8.8.8:5353 through 464XLAT. */
  struct host_slot *u0 = slot_hdr(0);
  u0->owner = 3;
  u0->cmd = W_CMD_UDP;
  u0->port = 40000;
  u0->cmd_seq = 1;
  tick(10, 1);
  assert(u0->state == W_OPEN);

  uint8_t *tx = slot_tx_ring(0);
  uint16_t body = 7 + 4;
  tx[0] = (uint8_t)(body & 0xff);
  tx[1] = (uint8_t)(body >> 8);
  uint32_t dst_host = 0x08080808u;
  tx[2] = (uint8_t)(dst_host & 0xff);
  tx[3] = (uint8_t)((dst_host >> 8) & 0xff);
  tx[4] = (uint8_t)((dst_host >> 16) & 0xff);
  tx[5] = (uint8_t)((dst_host >> 24) & 0xff);
  tx[6] = (uint8_t)(5353 & 0xff);
  tx[7] = (uint8_t)(5353 >> 8);
  tx[8] = 0; /* name_len = 0 */
  memcpy(tx + 9, "HELO", 4);
  u0->tx_head = 2 + body;
  tick(10, 1);
  assert(cell_tx_count == 1 && (cell_tx[0].data[0] >> 4) == 6 && cell_tx[0].data[6] == 17);
  assert(cell_tx[0].data[36] == 8 && cell_tx[0].data[39] == 8);
  assert(rd16(cell_tx[0].data + 46) != 0); /* valid UDPv6 checksum */

  send_v6_udp_reply(cell_tx[0].data, cell_tx[0].len, "PONG");
  tick(10, 1);
  assert(u0->rx_head - u0->rx_tail == 2 + 7 + 4);
  const uint8_t *rx = slot_rx_ring(0);
  uint32_t src_host = (uint32_t)rx[2] | ((uint32_t)rx[3] << 8) |
                      ((uint32_t)rx[4] << 16) | ((uint32_t)rx[5] << 24);
  uint16_t src_port = (uint16_t)(rx[6] | ((uint16_t)rx[7] << 8));
  assert(src_host == dst_host && src_port == 5353 && memcmp(rx + 9, "PONG", 4) == 0);
  assert(cell_netif_rx_frames() > 0);
  assert(cell_netif_rx_frames() == 0); /* cleared on read */
  /* Also verify push-mode int cell_netif_rx_l3() increments rx_frames counter. */
  send_v6_udp_reply(cell_tx[0].data, cell_tx[0].len, "PUSH");
  assert(cell_netif_rx_l3(1, cell_rx_q[cell_rx_tail % 8].data, cell_rx_q[cell_rx_tail % 8].len) == 0);
  cell_rx_tail++;
  assert(cell_netif_rx_frames() == 1);
  assert(cell_netif_rx_frames() == 0);
  cell_netif_close();

  /* 2. Bearer with /128 PCO forces shared_src_v6=1: 4-tuple tracks CLAT alongside native IPv6. */
  init_net_region();
  cell_netif_set_io(mock_qmap_tx, NULL, mock_ipa_is_ready);
  reset_cell_tx();

  struct cell_bearer_cfg cfg;
  memset(&cfg, 0, sizeof(cfg));
  cfg.wds_up = CELL_WDS_V6;
  cfg.mux_id = 1;
  cfg.has_v6 = 1;
  cfg.v6_prefix_len = 128;
  cfg.mtu = 1420;
  uint8_t v6_128[16] = {0x26, 0x07, 0xfb, 0x90, 0xab, 0xcd, 0x00, 0x02,
                        0, 0, 0, 0, 0, 0, 0, 0x22};
  uint8_t v6_dns[16] = {0xfd, 0x00, 0x97, 0x6a, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x09};
  memcpy(cfg.v6_addr, v6_128, 16);
  memcpy(cfg.v6_dns1, v6_dns, 16);
  cfg.pco_nat64_valid = 1;
  cfg.pco_nat64_prefix_len = 96;
  cfg.pco_nat64_prefix[0] = 0x00;
  cfg.pco_nat64_prefix[1] = 0x64;
  cfg.pco_nat64_prefix[2] = 0xff;
  cfg.pco_nat64_prefix[3] = 0x9b;
  cell_netif_apply_config(&cfg);
  assert(cell_netif_sync_route(0, 0) == 1);

  struct clat464_cfg clat_128;
  cell_netif_get_clat_cfg(&clat_128);
  assert(clat_128.active == 1 && clat_128.shared_src_v6 == 1);
  assert(memcmp(clat_128.src_v6, v6_128, 16) == 0);

  struct host_slot *s4 = slot_hdr(1);
  s4->owner = 1;
  s4->cmd = W_CMD_CONNECT;
  s4->ip = 0x09090909u;
  s4->port = 443;
  s4->cmd_seq = 1;
  tick(10, 1);
  assert(cell_tx_count == 1 && memcmp(cell_tx[0].data + 8, v6_128, 16) == 0);
  send_v6_tcp_synack_or_ack(cell_tx[0].data, cell_tx[0].len, NULL);
  tick(10, 1);
  assert(s4->state == W_OPEN);

  reset_cell_tx();
  struct host_slot *s6 = slot_hdr(2);
  s6->owner = 1;
  s6->cmd = W_CMD_CONNECT;
  strcpy(s6->name, "native.test");
  s6->port = 8443;
  s6->cmd_seq = 1;
  tick(10, 1);
  assert(cell_tx_count == 1);
  uint8_t native_dst[16] = {0x26, 0x06, 0x47, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x20, 0x02};
  reply_dns6(cell_tx[0].data, cell_tx[0].len, native_dst, 60);
  reset_cell_tx();
  tick(10, 1);
  assert(cell_tx_count == 1 && memcmp(cell_tx[0].data + 8, v6_128, 16) == 0);
  assert(memcmp(cell_tx[0].data + 24, native_dst, 16) == 0);
  send_v6_tcp_synack_or_ack(cell_tx[0].data, cell_tx[0].len, NULL);
  tick(10, 1);
  assert(s6->state == W_OPEN);

  /* 3. Tick lwIP timers >= 2500 ms (runs ip6_reass_tmr & nd6_tmr) and test IPv6 reassembly
   * with IPV6_FRAG_COPYHEADER=1 on 64-bit pointer hosts (matches AArch64 Fogona). */
  for (int i = 0; i < 25; i++)
    tick(100, 1);

  struct host_slot *u1 = slot_hdr(3);
  u1->owner = 4;
  u1->cmd = W_CMD_UDP;
  u1->port = 40001;
  u1->cmd_seq = 1;
  tick(10, 1);
  assert(u1->state == W_OPEN);

  uint8_t udp_msg[16];
  wr16(udp_msg, 9999);
  wr16(udp_msg + 2, 40001);
  wr16(udp_msg + 4, 16);
  wr16(udp_msg + 6, 0);
  memcpy(udp_msg + 8, "AABBCCDD", 8);
  wr16(udp_msg + 6, ip6_l4_cksum(native_dst, v6_128, 17, udp_msg, 16));

  uint8_t frag1[64], frag2[64];
  memset(frag1, 0, sizeof(frag1));
  memset(frag2, 0, sizeof(frag2));
  frag1[0] = 0x60; wr16(frag1 + 4, 16); frag1[6] = 44; frag1[7] = 64;
  memcpy(frag1 + 8, native_dst, 16); memcpy(frag1 + 24, v6_128, 16);
  frag1[40] = 17; wr16(frag1 + 42, 1); wr32(frag1 + 44, 0x12345678u); /* offset=0, M=1 */
  memcpy(frag1 + 48, udp_msg, 8);
  assert(cell_netif_rx_l3(1, frag1, 56) == 0);

  frag2[0] = 0x60; wr16(frag2 + 4, 16); frag2[6] = 44; frag2[7] = 64;
  memcpy(frag2 + 8, native_dst, 16); memcpy(frag2 + 24, v6_128, 16);
  frag2[40] = 17; wr16(frag2 + 42, 8); wr32(frag2 + 44, 0x12345678u); /* offset=8, M=0 */
  memcpy(frag2 + 48, udp_msg + 8, 8);
  assert(cell_netif_rx_l3(1, frag2, 56) == 0);

  tick(10, 1);
  assert(u1->rx_head - u1->rx_tail == 2 + 7 + 8);
  assert(memcmp(slot_rx_ring(3) + 9, "AABBCCDD", 8) == 0);

  /* Enqueue an orphan fragment and tick 65s so ip6_reass_tmr() expires & frees it cleanly. */
  wr32(frag1 + 44, 0xdeadbeefu);
  assert(cell_netif_rx_l3(1, frag1, 56) == 0);
  for (int i = 0; i < 65; i++)
    tick(1000, 1);

  cell_netif_close();
  printf("ok   cell_iface PCO NAT64 UDP CLAT and /128 shared-v6 coexistence\n");
}

static void test_cell_rx_batch64_and_tx_frames(void) {
  init_net_region();
  reset_cell_tx();
  mock_ipa_ready = 1;
  cell_netif_set_io(mock_qmap_tx, mock_qmap_rx_pop, mock_ipa_is_ready);

  struct cell_bearer_cfg cfg;
  memset(&cfg, 0, sizeof(cfg));
  cfg.wds_up = CELL_WDS_V4;
  cfg.mux_id = 1;
  cfg.has_v4 = 1;
  cfg.mtu = 1420;
  cfg.v4_addr_host = 0x0a140002u;
  cfg.v4_mask_host = 0xffffff00u;
  cfg.v4_gw_host = 0x0a140001u;
  cfg.v4_dns1_host = 0x08080808u;
  assert(cell_netif_apply_config(&cfg) == 1);
  assert(cell_netif_sync_route(0, 0) == 1);
  (void)cell_netif_rx_frames();
  (void)cell_netif_tx_frames();

  volatile struct host_slot *u0 = slot_hdr(0);
  u0->cmd = W_CMD_UDP;
  u0->port = 41000;
  u0->cmd_seq = 1;
  tick(10, 1);
  assert(u0->state == W_OPEN);

  /* Enqueue 72 valid IPv4 UDP packets destined to u0: first poll drains 64, next drains 8. */
  const uint8_t src4[4] = {198, 51, 100, 10};
  const uint8_t dst4[4] = {10, 20, 0, 2};
  for (unsigned i = 0; i < 72u; i++) {
    uint8_t pkt[32];
    memset(pkt, 0, sizeof(pkt));
    pkt[0] = 0x45;
    wr16(pkt + 2, sizeof(pkt));
    pkt[8] = 64;
    pkt[9] = 17;
    memcpy(pkt + 12, src4, 4);
    memcpy(pkt + 16, dst4, 4);
    wr16(pkt + 10, ip4_hdr_cksum(pkt));
    wr16(pkt + 20, (uint16_t)(50000u + i));
    wr16(pkt + 22, 41000);
    wr16(pkt + 24, 12);
    pkt[28] = 'o'; pkt[29] = 'k'; pkt[30] = (uint8_t)i; pkt[31] = '\n';
    wr16(pkt + 26, ip4_l4_cksum(src4, dst4, 17, pkt + 20, 12));
    cell_rx_q[i].mux_id = 1;
    cell_rx_q[i].len = sizeof(pkt);
    memcpy(cell_rx_q[i].data, pkt, sizeof(pkt));
  }
  cell_rx_head = 72;
  cell_rx_tail = 0;

  cell_netif_poll();
  assert(cell_rx_tail == 64u);
  assert(cell_netif_rx_frames() == 64u);
  assert(cell_netif_rx_frames() == 0u);

  cell_netif_poll();
  assert(cell_rx_tail == 72u);
  assert(cell_netif_rx_frames() == 8u);

  /* Queue one outgoing UDP datagram from u0 and check cell_netif_tx_frames() accounting. */
  uint8_t *utx = slot_tx_ring(0);
  uint8_t dg[13];
  dg[0] = 11; dg[1] = 0;
  dg[2] = 10; dg[3] = 0; dg[4] = 51; dg[5] = 198; /* 198.51.0.10 LE */
  dg[6] = 0x90; dg[7] = 0x1f; /* port 8080 */
  dg[8] = 0;
  memcpy(dg + 9, "PING", 4);
  memcpy(utx, dg, sizeof(dg));
  u0->tx_head = sizeof(dg);
  tick(10, 1);
  assert(cell_tx_count >= 1u);
  assert(cell_netif_tx_frames() >= 1u);
  assert(cell_netif_tx_frames() == 0u);

  cell_netif_close();
  /* Default mtu == 0 must clamp to T-Mobile LTE 1420 (IPv6 mtu6=1420, CLAT mtu=1400). */
  memset(&cfg, 0, sizeof(cfg));
  cfg.wds_up = CELL_WDS_V6;
  cfg.mux_id = 1;
  cfg.has_v6 = 1;
  cfg.v6_prefix_len = 64;
  cfg.v6_addr[0] = 0x26; cfg.v6_addr[1] = 0x07; cfg.v6_addr[15] = 0x10;
  cfg.v6_dns1[0] = 0xfd; cfg.v6_dns1[2] = 0x97; cfg.v6_dns1[3] = 0x6a; cfg.v6_dns1[15] = 0x09;
  cfg.pco_nat64_valid = 1;
  cfg.pco_nat64_prefix_len = 96;
  cfg.pco_nat64_prefix[1] = 0x64; cfg.pco_nat64_prefix[2] = 0xff; cfg.pco_nat64_prefix[3] = 0x9b;
  assert(cell_netif_apply_config(&cfg) == 1);
  assert(cell_netif_ptr()->mtu6 == 1420u && cell_netif_ptr()->mtu == 1400u);
  cell_netif_close();
  printf("ok   cell_iface 64-frame RX batch and TX frame counter\n");
}

static void test_cell_ip6_frag_retransmit_preserves_chain(void) {
  init_net_region();
  cell_netif_set_io(mock_qmap_tx, NULL, mock_ipa_is_ready);
  configure_tmo_ipv6_bearer(1);
  assert(cell_netif_sync_route(0, 0) == 1);
  assert(cell_netif_ptr()->mtu6 == 1420u);
  reset_cell_tx();

  /* Simulate an oversized (>1420 B) multi-pbuf IPv6 packet retransmitted twice
   * (40B IPv6 header p0 + 1480B payload p1, total 1520B). Without
   * LWIP_NETIF_TX_SINGLE_PBUF, ip6_frag mutates p->len/payload in-place and
   * NULL-dereferences p->next on retransmit. */
  struct pbuf *p0 = pbuf_alloc(PBUF_RAW, 40u, PBUF_RAM);
  struct pbuf *p1 = pbuf_alloc(PBUF_RAW, 1480u, PBUF_RAM);
  assert(p0 != NULL && p1 != NULL);

  uint8_t *hdr = (uint8_t *)p0->payload;
  memset(hdr, 0, 40u);
  hdr[0] = 0x60u;
  wr16(hdr + 4, 1480u); /* IPv6 payload length */
  hdr[6] = 6u;          /* TCP */
  hdr[7] = 64u;
  memcpy(hdr + 8, netif_ip6_addr(cell_netif_ptr(), 0)->addr, 16u);
  static const uint8_t dst_bytes[16] = {
    0x26, 0x06, 0x47, 0x00, 0x47, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0x11, 0x11
  };
  memcpy(hdr + 24, dst_bytes, 16u);

  uint8_t *pay = (uint8_t *)p1->payload;
  for (unsigned k = 0; k < 1480u; k++) pay[k] = (uint8_t)(k ^ 0xa5u);

  pbuf_cat(p0, p1);
  void *const orig_p0_pay = p0->payload;
  void *const orig_p1_pay = p1->payload;
  const u16_t orig_p0_len = p0->len;
  const u16_t orig_p0_tot = p0->tot_len;
  const u16_t orig_p1_len = p1->len;
  const u16_t orig_p1_tot = p1->tot_len;

  ip6_addr_t dst;
  IP6_ADDR(&dst, 0x26064700u, 0x47000000u, 0u, 0x1111u);

  assert(ip6_frag(p0, cell_netif_ptr(), &dst) == ERR_OK);
  assert(cell_tx_count == 2u);
  assert(p0->payload == orig_p0_pay && p0->len == orig_p0_len && p0->tot_len == orig_p0_tot);
  assert(p0->next == p1);
  assert(p1->payload == orig_p1_pay && p1->len == orig_p1_len && p1->tot_len == orig_p1_tot);

  assert(ip6_frag(p0, cell_netif_ptr(), &dst) == ERR_OK);
  assert(cell_tx_count == 4u);
  assert(p0->payload == orig_p0_pay && p0->len == orig_p0_len && p0->tot_len == orig_p0_tot);
  assert(p0->next == p1);
  assert(p1->payload == orig_p1_pay && p1->len == orig_p1_len && p1->tot_len == orig_p1_tot);
  for (unsigned k = 0; k < 4u; k++) {
    assert((cell_tx[k].data[0] >> 4) == 6u);
    assert(cell_tx[k].data[6] == 44u); /* IP6_NEXTH_FRAGMENT */
    assert(cell_tx[k].len <= 1420u);
  }
  for (unsigned k = 0; k < 1480u; k++) assert(((const uint8_t *)p1->payload)[k] == (uint8_t)(k ^ 0xa5u));

  pbuf_free(p0);
  cell_netif_close();
  printf("ok   ip6_frag single-pbuf retransmit preserves multi-pbuf chain\n");
}

int main(void) {
  test_clat464_unit();
  test_cell_ipv6_dns64_clat_and_failover();
  test_cell_ipv4_wholesale_cgnat();
  test_cell_pco_udp_and_shared_128_coexistence();
  test_cell_rx_batch64_and_tx_frames();
  test_cell_ip6_frag_retransmit_preserves_chain();
  printf("test_cell_netif: all tests passed\n");
  return 0;
}
