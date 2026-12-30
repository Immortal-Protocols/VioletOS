// See relay_link_client.h. The link itself is the phone's own relay_link.c.
#include "relay_link_client.h"
#include <arpa/inet.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

int radio_random(unsigned char *p, size_t n) {
  arc4random_buf(p, n);
  return 0;
}

struct relay_client *relay_client_open(int port) {
  struct relay_client *c = calloc(1, sizeof *c);
  struct sockaddr_in to = {.sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
  struct timeval patience = {5, 0};
  int one = 1;
  c->fd = socket(AF_INET, SOCK_STREAM, 0);
  setsockopt(c->fd, SOL_SOCKET, SO_RCVTIMEO, &patience, sizeof patience);
  setsockopt(c->fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
  if (connect(c->fd, (struct sockaddr *)&to, sizeof to)) {
    relay_client_close(c);
    return NULL;
  }
  return c;
}
void relay_client_close(struct relay_client *c) {
  close(c->fd);
  free(c->sent);
  free(c);
}
int relay_client_write(struct relay_client *c, const void *p, size_t n) {
  c->sent = realloc(c->sent, c->sent_len + n);
  memcpy(c->sent + c->sent_len, p, n);
  c->sent_len += n;
  for (size_t at = 0; at < n;) {
    ssize_t put = write(c->fd, (const char *)p + at, n - at);
    if (put <= 0) return 0;
    at += put;
  }
  return 1;
}
int relay_client_read(struct relay_client *c, void *p, size_t n) {
  ssize_t got = read(c->fd, p, n);
  if (got >= 0) return (int)got;
  struct sockaddr_in peer;
  socklen_t len = sizeof peer;
  return getpeername(c->fd, (struct sockaddr *)&peer, &len) ? 0 : -1;
}
static int exact(struct relay_client *c, unsigned char *p, size_t n) {
  while (n) {
    int got = relay_client_read(c, p, n);
    if (got <= 0) return 0;
    p += got;
    n -= got;
  }
  return 1;
}

enum relay_result relay_client_link(struct relay_client *c, const unsigned char *key) {
  unsigned char hello[RELAY_HELLO], answer[RELAY_ANSWER];
  size_t have = 0, used = 0;
  if (!relay_link_hello(&c->link, key, hello) || !relay_client_write(c, hello, sizeof hello)) return RELAY_BAD;
  for (;;) {
    int got = relay_client_read(c, answer + have, sizeof answer - have);
    if (got <= 0) return have ? RELAY_BAD : RELAY_SILENT;
    have += got;
    enum relay_result r = relay_link_answer(&c->link, answer, have, &used);
    if (r != RELAY_MORE) return r;
  }
}
int relay_client_send(struct relay_client *c, const void *p, unsigned n) {
  unsigned char record[RELAY_SEALED];
  if (n) memcpy(record + RELAY_HEAD, p, n);
  unsigned size = relay_link_seal(&c->link, record, n);
  relay_link_sent(&c->link);
  return relay_client_write(c, record, size);
}
int relay_client_receive(struct relay_client *c, unsigned char *out) {
  unsigned char head[RELAY_HEAD], sealed[RELAY_RECORD + RELAY_TAG];
  if (!exact(c, head, sizeof head)) return -1;
  unsigned n = head[0] << 8 | head[1];
  if (n > sizeof sealed || !exact(c, sealed, n)) return -1;
  int plain = relay_link_open(&c->link, sealed, n);
  if (plain > 0) memcpy(out, sealed, plain);
  return plain;
}
