#include "core/dns.c"

/* Flush cached DNS answers and abort in-flight queries when failover switches
 * interfaces/DNS servers so stale IPv4/IPv6 answers cannot linger across routes. */
void violet_dns_flush(void) {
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
