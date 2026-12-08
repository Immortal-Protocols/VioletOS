#pragma once

#include "clat464.h"
#include "lwip/ip_addr.h"
#include "lwip/netif.h"
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* QMI WDS IP family flags in cell_bearer_cfg.wds_up. */
#define CELL_WDS_V4 1u
#define CELL_WDS_V6 2u

struct cell_bearer_cfg {
  uint8_t wds_up;               /* bit0 = IPv4 up, bit1 = IPv6 up */
  uint8_t mux_id;               /* QMAP mux ID (default 1) */
  uint8_t has_v4;
  uint8_t has_v6;
  uint8_t v6_prefix_len;        /* e.g. 64 or 128 */
  uint8_t pco_nat64_valid;
  uint8_t pco_nat64_prefix_len; /* e.g. 96 */
  uint8_t pad0;
  uint16_t mtu;                 /* bearer MTU, 0 -> 1500 */
  uint16_t pad1;
  uint32_t v4_addr_host;        /* host byte order */
  uint32_t v4_mask_host;        /* host byte order (0 -> /24 default) */
  uint32_t v4_gw_host;          /* host byte order */
  uint32_t v4_dns1_host;        /* host byte order */
  uint32_t v4_dns2_host;        /* host byte order */
  uint8_t v6_addr[16];          /* network byte order */
  uint8_t v6_gw[16];            /* network byte order */
  uint8_t v6_dns1[16];          /* network byte order */
  uint8_t v6_dns2[16];          /* network byte order */
  uint8_t pco_nat64_prefix[16]; /* network byte order */
};

typedef int (*cell_l3_tx_fn)(uint8_t mux_id, const uint8_t *pkt, uint16_t len);
typedef int (*cell_l3_rx_pop_fn)(uint8_t *out_mux, uint8_t *out_pkt, uint16_t cap, uint16_t *out_len);
typedef int (*cell_l3_ready_fn)(void);
typedef void (*cell_failover_cb)(void);

/* Register raw L3 QMAP TX/RX/ready hooks and failover observers. */
void cell_netif_set_io(cell_l3_tx_fn tx_fn, cell_l3_rx_pop_fn rx_pop_fn, cell_l3_ready_fn ready_fn);
void cell_netif_register_failover_cb(cell_failover_cb cb);

/* Configure or tear down raw L3 cell_iface from QMI WDS bearer state.
 * Returns 1 if bearer config/state changed, 0 otherwise. */
int cell_netif_apply_config(const struct cell_bearer_cfg *cfg);
void cell_netif_close(void);

/* Inject an incoming raw IPv4/IPv6 QMAP L3 packet into cell_iface (handles CLAT 6->4).
 * Returns 0 if accepted, -1 if invalid/dropped (matches ipa_gsi.h). */
int cell_netif_rx_l3(uint8_t mux_id, const uint8_t *pkt, uint16_t len);

/* Drain RX queue if rx_pop_fn registered and drive ipv4only.arpa discovery / lwIP timers. */
void cell_netif_poll(void);

/* Arbitrate default route & DNS servers between Wi-Fi and Cellular:
 * Wi-Fi station (`wifi_online`) is always preferred over Cellular.
 * Updates netif_set_default(), dns_setserver(), flushes DNS cache and drops stale PCBs
 * whenever the active egress interface or cellular DNS configuration changes.
 * Returns 1 if a route/DNS failover occurred, 0 otherwise. */
int cell_netif_sync_route(int wifi_online, int wifi_hosting);

/* Route/bearer queries for sockets.c, client.c, and Radio status. */
int cell_netif_is_attached(void);
int cell_netif_is_online(void);
int cell_netif_is_default(void);
int cell_netif_clat_active(void);
int cell_netif_clat_pending(void);
u8_t cell_netif_dns_addrtype(void);
unsigned cell_netif_route_generation(void);
unsigned cell_netif_rx_frames(void);
unsigned cell_netif_tx_frames(void);
uint32_t cell_netif_active_ipv4_host(void);
void cell_netif_get_clat_cfg(struct clat464_cfg *out);
struct netif *cell_netif_ptr(void);

/* Defined by dns_ext.c: clear cached DNS answers and abort pending queries on failover. */
void violet_dns_flush(void);

/* Defined by client.c: idempotent lwIP core initialization and Wi-Fi netif access. */
void radio_lwip_init(void);
struct netif *station_wifi_netif(void);

#ifdef __cplusplus
}
#endif
