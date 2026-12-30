// The phone's side of Phone Internet's link over this computer's sockets, for
// tests of Violet Relay's server (companion/mac/Tests/PhoneInternetLinkHost.swift).
#pragma once
#include "../relay_link.h"

struct relay_client {
  int fd;
  struct relay_link link;
  // All that was sent, as a listener on the network has it.
  unsigned char *sent;
  size_t sent_len;
};
struct relay_client *relay_client_open(int port);
void relay_client_close(struct relay_client *c);
int relay_client_write(struct relay_client *c, const void *p, size_t n);
// Up to n bytes as they come: 0 at the end or a reset, -1 after 5 seconds.
int relay_client_read(struct relay_client *c, void *p, size_t n);
enum relay_result relay_client_link(struct relay_client *c, const unsigned char *key);
// Inside the link: send (n 0: the end), and receive one record (0: the end, -1: none).
int relay_client_send(struct relay_client *c, const void *p, unsigned n);
int relay_client_receive(struct relay_client *c, unsigned char *out);
