// One IPv4 station and one HTTPS socket. Every IP packet goes over Moto AXI.
#include "lwip/dhcp.h"
#include "lwip/dns.h"
#include "lwip/etharp.h"
#include "lwip/init.h"
#include "lwip/netif.h"
#include "lwip/tcp.h"
#include "lwip/timeouts.h"
#include "netif/ethernet.h"
#include "cell_netif.h"
#ifdef VIOLET_NATIVE_VPN
#include "vpn_netif.h"
#endif
#include <string.h>
extern int radio_l2_send(const unsigned char *, size_t),
    radio_l2_recv(unsigned char *, size_t);
extern int radio_random(unsigned char *, size_t), guest_https(unsigned char *);
extern unsigned radio_monotonic_ms(void);
static struct netif iface;

static struct tcp_pcb *connection;
static struct pbuf *pending;
static unsigned request_start;
static int established, failed, eof, initialized, attached, dns_state;
static ip_addr_t destination;
static unsigned char frame[1518];
u32_t sys_now(void) { return radio_monotonic_ms(); }
unsigned radio_ip_random(void) {
  unsigned v = 0;
  if (radio_random((unsigned char *)&v, sizeof(v)))
    failed = 1;
  return v;
}
int radio_entropy(unsigned char seed[32]) {
  return radio_random(seed, 32) == 0;
}
static err_t send_frame(struct netif *n, struct pbuf *packet) {
  if (packet->tot_len > sizeof(frame))
    return ERR_BUF;
  u16_t len = pbuf_copy_partial(packet, frame, packet->tot_len, 0);
#ifdef VIOLET_NATIVE_VPN
  if (!vpn_netif_allow_wifi_frame(frame, len, 1)) return ERR_RTE;
#endif
  return len == packet->tot_len && radio_l2_send(frame, len) == 0 ? ERR_OK
                                                                  : ERR_IF;
}
static err_t setup(struct netif *n) {
  n->name[0] = 'w';
  n->name[1] = 'l';
  n->mtu = 1500;
  n->hwaddr_len = 6;
  n->flags = NETIF_FLAG_BROADCAST | NETIF_FLAG_ETHARP;
  n->output = etharp_output;
  n->linkoutput = send_frame;
  return ERR_OK;
}
extern void station_wpa_poll(void);
// Frames the last station_net_poll took: Radio's loop sleeps only when none
// came (radio.rs), so a download is not paced by its 1 ms naps.
static unsigned frames_taken;
static void client_on_failover(void);
void radio_lwip_init(void) {
  if (!initialized) {
    lwip_init();
    initialized = 1;
    cell_netif_register_failover_cb(client_on_failover);
  }
}
struct netif *station_wifi_netif(void) { return &iface; }
int station_net_has_address(void) { return attached && dhcp_supplied_address(&iface); }
// The joined link for Settings (runtime/protocol.rs PROFILE_LINK): the prefix
// length, then the address, the router and the DNS server as on the wire, then
// the address the interface joined with. 0, and all zeros, without a lease.
int station_net_link(unsigned char out[19]) {
  memset(out, 0, 19);
  if (!station_net_has_address()) return 0;
  u32_t mask = lwip_ntohl(ip4_addr_get_u32(netif_ip4_netmask(&iface)));
  for (; mask & 0x80000000u; mask <<= 1) out[0]++;
  memcpy(out + 1, netif_ip4_addr(&iface), 4);
  memcpy(out + 5, netif_ip4_gw(&iface), 4);
  const ip_addr_t *dns = dns_getserver(0);
  if (IP_IS_V4(dns)) memcpy(out + 9, ip_2_ip4(dns), 4);
  memcpy(out + 13, iface.hwaddr, 6);
  return 1;
}
unsigned station_net_frames(void) { return frames_taken; }
void station_net_poll(void) {
  frames_taken = 0;
  if (attached) {
    // Every blocking wait in this file and in sockets.c spins on this call, so the
    // supplicant's timers (group rekeys, retransmits) keep running during them.
    station_wpa_poll();
    // Up to 32 frames a call (the receive rings hold 128, wlan_axi.rs RX_SLOTS).
    for (unsigned i = 0; i < 32; i++) {
      int len = radio_l2_recv(frame, sizeof(frame));
      if (!len)
        break;
      frames_taken++;
      if (len < 0) {
        failed = 1;
        break;
      }
#ifdef VIOLET_NATIVE_VPN
      if (!vpn_netif_allow_wifi_frame(frame, (unsigned)len, 0)) continue;
#endif
      struct pbuf *p = pbuf_alloc(PBUF_RAW, (u16_t)len, PBUF_POOL);
      if (p && (pbuf_take(p, frame, (u16_t)len) != ERR_OK ||
                ethernet_input(p, &iface) != ERR_OK))
        pbuf_free(p);
    }
  }
  cell_netif_poll();
#ifdef VIOLET_NATIVE_VPN
  vpn_netif_pump();
#endif
  if (attached || cell_netif_is_attached())
    sys_check_timeouts();
}
static void abort_connection(void) {
  if (connection) {
    tcp_recv(connection, NULL);
    tcp_err(connection, NULL);
    tcp_abort(connection);
    connection = NULL;
  }
  if (pending) {
    pbuf_free(pending);
    pending = NULL;
  }
  established = 0;
}
static void client_on_failover(void) {
  abort_connection();
  failed = 1;
}
void station_net_close(void) {
  abort_connection();
  if (attached) {
    dhcp_stop(&iface);
    dhcp_cleanup(&iface);
    netif_set_link_down(&iface);
    netif_set_down(&iface);
    netif_remove(&iface);
    attached = 0;
  }
}
int station_net_begin_join(const unsigned char *mac) {
  station_net_close();
  failed = 0;
  radio_lwip_init();
  memset(&iface, 0, sizeof(iface));
  if (!netif_add(&iface, NULL, NULL, NULL, NULL, setup, ethernet_input))
    return 0;
  attached = 1;
  memcpy(iface.hwaddr, mac, 6);
  if (!cell_netif_is_online())
    netif_set_default(&iface);
  netif_set_up(&iface);
  netif_set_link_up(&iface);
  if (dhcp_start(&iface) == ERR_OK) return 1;
  station_net_close();
  return 0;
}

// 1 = bound, 0 = still acquiring, -1 = interface failed.
int station_net_join_step(void) {
  if (!attached || failed) return -1;
  station_net_poll();
  return failed ? -1 : !!dhcp_supplied_address(&iface);
}

int station_net_join(const unsigned char *mac) {
  if (!station_net_begin_join(mac)) return 0;
  unsigned start = sys_now();
  while (sys_now() - start < 30000) {
    int status = station_net_join_step();
    if (status > 0) return 1;
    if (status < 0) break;
  }
  station_net_close();
  return 0;
}
static err_t connected(void *arg, struct tcp_pcb *pcb, err_t err) {
  established = err == ERR_OK;
  failed = !established;
  return ERR_OK;
}
static void error(void *arg, err_t err) {
  failed = 1;
  connection = NULL;
}
static err_t received(void *arg, struct tcp_pcb *pcb, struct pbuf *p,
                      err_t err) {
  if (!p) {
    eof = 1;
    return ERR_OK;
  }
  if (pending)
    pbuf_cat(pending, p);
  else
    pending = p;
  return ERR_OK;
}
static void resolved(const char *name, const ip_addr_t *addr, void *arg) {
  if (arg != (void *)(uintptr_t)dns_state)
    return;
  if (addr)
    destination = *addr;
  else
    failed = 1;
}
int tunnel_read(void *ctx, unsigned char *out, size_t size) {
  unsigned start = sys_now();
  while (!pending && !failed && !eof && sys_now() - request_start < 15000 &&
         sys_now() - start < 5000)
    station_net_poll();
  if (!connection || !pending || failed)
    return -1;
  unsigned n = pending->tot_len;
  if (n > size)
    n = size;
  n = pbuf_copy_partial(pending, out, n, 0);
  pending = pbuf_free_header(pending, n);
  tcp_recved(connection, n);
  return n ? (int)n : -1;
}
int tunnel_write(void *ctx, const unsigned char *buf, size_t len) {
  unsigned start = sys_now();
  while (connection && !failed && sys_now() - request_start < 15000 &&
         sys_now() - start < 5000) {
    unsigned n = tcp_sndbuf(connection);
    if (n > len)
      n = len;
    if (n && tcp_write(connection, buf, n, TCP_WRITE_FLAG_COPY) == ERR_OK) {
      tcp_output(connection);
      return n;
    }
    station_net_poll();
  }
  return -1;
}
static int station_open(const char *host) {
  static unsigned generation;
  dns_state = ++generation;
  ip_addr_set_zero(&destination);
#if LWIP_IPV6
  err_t rc = dns_gethostbyname_addrtype(host, &destination, resolved,
                                        (void *)(uintptr_t)dns_state,
                                        cell_netif_dns_addrtype());
#else
  err_t rc = dns_gethostbyname(host, &destination, resolved,
                               (void *)(uintptr_t)dns_state);
#endif
  if (rc != ERR_OK && rc != ERR_INPROGRESS)
    return 0;
  unsigned start = sys_now();
  while (ip_addr_isany_val(destination) && !failed && sys_now() - start < 5000)
    station_net_poll();
  if (failed || ip_addr_isany_val(destination))
    return 0;
#if LWIP_IPV6
  connection = tcp_new_ip_type(IP_GET_TYPE(&destination));
#else
  connection = tcp_new();
#endif
  if (!connection)
    return 0;
  tcp_err(connection, error);
  tcp_recv(connection, received);
  if (tcp_connect(connection, &destination, 443, connected) == ERR_OK) {
    start = sys_now();
    while (!established && !failed && sys_now() - start < 8000)
      station_net_poll();
  }
  return established && !failed;
}
static int open_https(const char *host) {
  int wifi_ok = attached && dhcp_supplied_address(&iface);
  int cell_ok = cell_netif_is_online();
  if (!wifi_ok && !cell_ok)
    return 0;
  abort_connection();
  failed = 0;
  eof = 0;
  request_start = sys_now();
  return station_open(host);
}
int station_net_uuid(unsigned char *out) {
  int ok = open_https("www.uuidgenerator.net") && guest_https(out);
  abort_connection();
  return ok;
}
