// The part of lwIP's raw API that ../../dot_lwip.c uses, for its host test
// (../test_dot.c implements it and drives it by hand).
#pragma once
#include <stddef.h>
#include <stdint.h>

typedef int8_t err_t;
typedef uint8_t u8_t;
typedef uint16_t u16_t;
enum { ERR_OK = 0, ERR_MEM = -1, ERR_RTE = -4, ERR_ABRT = -13, ERR_RST = -14 };

typedef struct { uint32_t addr; } ip_addr_t;
#define ip_addr_copy(dst, src) ((dst) = (src))
int ipaddr_aton(const char *cp, ip_addr_t *addr);

struct pbuf {
  struct pbuf *next;
  void *payload;
  u16_t tot_len, len;
};
unsigned char pbuf_free(struct pbuf *p);
void pbuf_cat(struct pbuf *head, struct pbuf *tail);
struct pbuf *pbuf_free_header(struct pbuf *q, u16_t size);
u16_t pbuf_copy_partial(const struct pbuf *p, void *data, u16_t len, u16_t offset);

struct tcp_pcb;
typedef err_t (*tcp_connected_fn)(void *arg, struct tcp_pcb *pcb, err_t err);
typedef err_t (*tcp_recv_fn)(void *arg, struct tcp_pcb *pcb, struct pbuf *p, err_t err);
typedef err_t (*tcp_sent_fn)(void *arg, struct tcp_pcb *pcb, u16_t len);
typedef void (*tcp_err_fn)(void *arg, err_t err);
struct tcp_pcb {
  tcp_recv_fn recv;
  tcp_sent_fn sent;
  tcp_err_fn err;
  tcp_connected_fn connected;
  ip_addr_t remote;
  unsigned port, nagle_off, closed, aborted, recved, out_len;
  unsigned char out[65536];
};
#define TCP_WRITE_FLAG_COPY 1
#define tcp_nagle_disable(pcb) ((pcb)->nagle_off = 1)
struct tcp_pcb *tcp_new(void);
void tcp_arg(struct tcp_pcb *pcb, void *arg);
void tcp_recv(struct tcp_pcb *pcb, tcp_recv_fn fn);
void tcp_sent(struct tcp_pcb *pcb, tcp_sent_fn fn);
void tcp_err(struct tcp_pcb *pcb, tcp_err_fn fn);
err_t tcp_connect(struct tcp_pcb *pcb, const ip_addr_t *addr, u16_t port, tcp_connected_fn fn);
err_t tcp_write(struct tcp_pcb *pcb, const void *data, u16_t len, u8_t flags);
err_t tcp_output(struct tcp_pcb *pcb);
err_t tcp_close(struct tcp_pcb *pcb);
void tcp_abort(struct tcp_pcb *pcb);
void tcp_recved(struct tcp_pcb *pcb, u16_t len);
unsigned tcp_sndbuf(struct tcp_pcb *pcb);
