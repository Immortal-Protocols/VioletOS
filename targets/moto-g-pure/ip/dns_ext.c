// lwIP's resolver (core/dns.c), built here so Radio can reach its tables
// and its transport. Every question dns.c sends goes to violet_dns_sendto:
// on the handsets dot_lwip.c takes it over TLS (or, where dot_plain allows,
// lets it go as plain UDP); an answer it reads comes back through
// violet_dns_answer as if the server had sent it by UDP. A build without
// dot_lwip.c (the host tests of lwIP itself) keeps plain UDP.
#include "lwip/udp.h"
struct pbuf;
err_t violet_dns_sendto(struct udp_pcb *pcb, struct pbuf *p, const ip_addr_t *dst, u16_t port);
#define udp_sendto violet_dns_sendto
#include "core/dns.c"
#undef udp_sendto

__attribute__((weak)) int violet_dot_send(struct pbuf *p, const ip_addr_t *to) {
  (void)p, (void)to;
  return 0;
}
__attribute__((weak)) void violet_dot_lost(void) {}

err_t violet_dns_sendto(struct udp_pcb *pcb, struct pbuf *p, const ip_addr_t *dst, u16_t port) {
  if (port == DNS_SERVER_PORT && violet_dot_send(p, dst)) return ERR_OK;
  return udp_sendto(pcb, p, dst, port);
}

void violet_dns_answer(const unsigned char *m, unsigned n, const ip_addr_t *from) {
  if (!n || n > 0xffff) return;
  struct pbuf *p = pbuf_alloc(PBUF_RAW, (u16_t)n, PBUF_RAM);
  if (!p) return;
  if (pbuf_take(p, m, (u16_t)n) != ERR_OK) {
    pbuf_free(p);
    return;
  }
  // dns_recv frees it, whatever it makes of it.
  dns_recv(NULL, NULL, p, from, DNS_SERVER_PORT);
}

/* Flush cached DNS answers and abort in-flight queries when failover switches
 * interfaces/DNS servers so stale IPv4/IPv6 answers cannot linger across routes.
 * The TLS connection to the resolver goes too: the next question opens one
 * on the new route. */
void violet_dns_flush(void) {
  violet_dot_lost();
  for (u8_t i = 0; i < DNS_TABLE_SIZE; i++) {
    if (dns_table[i].state == DNS_STATE_DONE) {
      dns_table[i].state = DNS_STATE_UNUSED;
      dns_table[i].ttl = 0;
    } else if (dns_table[i].state == DNS_STATE_ASKING ||
               dns_table[i].state == DNS_STATE_NEW) {
      dns_call_found(i, NULL);
      dns_table[i].state = DNS_STATE_UNUSED;
      dns_table[i].ttl = 0;
    }
  }
}
