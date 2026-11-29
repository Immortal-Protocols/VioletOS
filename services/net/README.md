# Network bridge

Component 28, AArch64 only: open apps' TCP and UDP sockets and the phone's resolver, in an address space of their own. The Open Runtime forwards each socket call here; it maps none of the pages Radio serves sockets through and keeps no resolver table.

## What it holds

The supervisor ([supervisor.c](../../system/supervisor/supervisor.c) `NET`) gives this process:

- the socket pages ("NET2", the layout in [net.rs](../../runtime/open/net.rs)) at 0x09400000: on the handset the pages Radio maps at 0x0b000000 ([sockets.c](../../targets/moto-g-pure/ip/sockets.c)), in QEMU the guest memory the emulator's host relay serves ([net_relay.py](../../tools/net_relay.py)). The Bluetooth HCI pages between the two runs of slots stay the Open Runtime's ([hci.rs](../../runtime/open/hci.rs));
- the receive side of one endpoint, which only the Open Runtime holds (its slot 17, badge 9), and a 64 KiB window both map (0x09300000 here, 0x09190000 in the Open Runtime);
- 128 KiB of private heap at 0x02800000.

Nothing else: no device, no other endpoint. It runs at the Open Runtime's priority, since the Open Runtime waits for each answer.

It runs the same [net.rs](../../runtime/open/net.rs) the 32-bit Open Runtime runs in itself, with the slot table ([slots.rs](../../runtime/open/slots.rs): who holds each slot, each app's floor and share) and the resolver ([names.rs](../../runtime/open/names.rs): per-owner stand-in addresses in 198.18.0.0/15, a connect to one hands Radio the name).

## Requests

[proto.rs](proto.rs) lists them; [server.rs](server.rs) answers. One `Message` each, `key` the owner (an app's pid, or 0 for the Open Runtime's own sockets: the Sentinel's link, its flow observer, network time), bytes through the window.

| Request | Does |
| --- | --- |
| `ONLINE` | How the server is online (0 offline, 1 joined network, 2 phone relay, 3 the emulator's host). |
| `OPEN` | A connect, UDP socket, listen or accept for the owner: the slot. An accept only from a listener the same owner holds. |
| `STATUS` | A slot's state, error, room to send, bytes to read, connections waiting and local address. |
| `SEND`, `RECV`, `SEND_DATAGRAM`, `RECV_DATAGRAM`, `SHUTDOWN` | Bytes in and out of a slot's rings. |
| `CLOSE`, `TICK` | A close, which lingers while sent bytes are still going out; `TICK` finishes lingering closes. |
| `DNS` | A program's DNS question, with the stand-in addresses the Open Runtime's sockets still hold (`names::Live`: the resolver never gives one to another name). |
| `RESOLVE`, `HOST_OF`, `FORGET` | The Open Runtime's own address for a name; the host an owner means by an address; an ended app's names forgotten. |
| `RELEASE` | Every slot an owner holds closed. |
| `SLOT` | Whether a slot is in use, and by whom. |

Every request about a slot is refused with `EBADF` unless its owner holds the slot. So whatever the Open Runtime asks, a request made for one app reaches only the sockets opened for that app, and a slot closed (or since taken by another owner) is not served under its old owner again.

The Open Runtime's side is [netlink.rs](../../runtime/open/netlink.rs), with net.rs's names and signatures, so sockets.rs, device.rs, guard.rs, timesync.rs and the Sentinel's link call it unchanged. It keeps which owner each slot it opened is for, and each slot's state for one pass of its loop (poll, epoll and the waiters ask once a pass), and asks `TICK` only while a close lingers. The loopback sockets between apps on the phone ([loopback.rs](../../runtime/open/loopback.rs)) stay in the Open Runtime: they never reach Radio.

## AArch32

The 32-bit Open Runtime still maps the socket pages and runs net.rs itself (`mod.rs` selects netlink.rs on AArch64 only), and the 32-bit catalog has no network bridge: its handset window had under 1 KiB free. The supervisor refuses an AArch64 catalog with an Open Runtime and no bridge, and maps the socket pages to the bridge whenever it runs.

## Tests

[tests/integration/scenarios/netbridge.rs](../../tests/integration/scenarios/netbridge.rs) joins the shipped server.rs and netlink.rs through an in-memory link, over net.rs's pages with a stand-in Radio: a name resolved, connected and echoed; a request about another owner's slot (status, send, receive, close, accept on its listener) refused; a closed or reused slot not served under its old owner; a live address never given to another name; a close lingering until its bytes are sent. `make test-system` boots it: the Open Runtime's log says the bridge answers, and `abi64` resolves a name and echoes over TCP through it and the emulator's host relay.
