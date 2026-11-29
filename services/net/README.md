# Network bridge

Component 28, AArch64 only: open apps' TCP and UDP sockets and the phone's resolver, in an address space of their own. The Open Runtime forwards each socket call here; it maps none of the pages Radio serves sockets through and keeps no resolver table.

## What it holds

The supervisor ([supervisor.c](../../system/supervisor/supervisor.c) `NET`) gives this process:

- the socket pages ("NET2", the layout in [net.rs](../../runtime/open/net.rs)) at 0x09400000: on the handset the pages Radio maps at 0x0b000000 ([sockets.c](../../targets/moto-g-pure/ip/sockets.c)), in QEMU the guest memory the emulator's host relay serves ([net_relay.py](../../tools/net_relay.py)). The Bluetooth HCI pages between the two runs of slots are the [Bluetooth service](../bluetooth/README.md)'s (component 23);
- the receive side of one endpoint, which only the Open Runtime holds (its slot 17, badge 9), and a 64 KiB window both map (0x09300000 here, 0x09190000 in the Open Runtime);
- 1 MiB of private heap at 0x02800000: the resolver's whole table (612 KiB, taken at start) and one request at a time (at most 64 KiB, a DNS question's live addresses). [process.rs](process.rs) checks the sum at compile time; a host test measures 692,968 bytes at the worst. On the handset the pages come from a spare 1 MiB untyped (supervisor.c `net_heap_pages`), not from the 8 MiB untyped every component's private pages share: taken from that one, the image stopped at boot stage 4.

Nothing else: no device, no other endpoint. It runs at the Open Runtime's priority, since the Open Runtime waits for each answer.

It runs the same [net.rs](../../runtime/open/net.rs) the 32-bit Open Runtime runs in itself, with the slot table ([slots.rs](../../runtime/open/slots.rs): who holds each slot, each app's floor and share) and the resolver ([names.rs](../../runtime/open/names.rs): per-owner stand-in addresses in 198.18.0.0/15, a connect to one hands Radio the name).

## Memory

What an app can make the bridge hold is fixed. The resolver's table keeps each name inline in its entry and takes room for all `CAP` (2,304) entries when the bridge starts ([names.rs](../../runtime/open/names.rs) `reserve_all`, `BYTES`), so no DNS question allocates for keeps; past `CAP` the least recently used name no socket holds goes, and a table full of names in use answers SERVFAIL. Reads and writes move bytes between the rings and the window directly (net.rs `recv_into`, `recv_datagram_into`); a request's other allocations are a few hundred bytes, except a DNS question's list of live addresses, which is reserved fallibly (no room: every address counts as held, and the resolver fails closed). The 32-bit Open Runtime runs the same names.rs on its own heap, growing the table as names come, never past `CAP` entries' room.

## Faults

A fault in the bridge (a panic is `udf`) restarts it alone: the supervisor starts its thread again at its entry on a fresh stack (`net_warm_restart`, under the Open Runtime's limits in [open_recover.h](../../system/supervisor/open_recover.h): three in a row, eight per boot). The bridge sees it has run before, answers the request it was serving with `EIO` (the Open Runtime is waiting in that call), starts its heap and resolver afresh and keeps net.rs's slot table, which is static: open sockets go on, and the new resolver checks every address against the live ones before handing it out, so no address a socket still holds gets another name. The Open Runtime logs `net: the network bridge faulted and was started again (N since boot)`; an app whose request was lost gets an error for that call, and a stand-in address resolved before the fault names nothing until the app asks again. Past the limits a bridge fault is handled as any component's: the system is wired again.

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

[tests/integration/scenarios/netbridge.rs](../../tests/integration/scenarios/netbridge.rs) joins the shipped server.rs and netlink.rs through an in-memory link, over net.rs's pages with a stand-in Radio: a name resolved, connected and echoed; a request about another owner's slot (status, send, receive, close, accept on its listener) refused; a closed or reused slot not served under its old owner; a live address never given to another name; a close lingering until its bytes are sent. The bridge's heap: every owner the table can hold fills its share with 253-byte names, each question carrying the most live addresses a request can, then the largest reads and writes, counted as heap.rs counts them (`tests/integration/main.rs` `heapcount`), within the heap the supervisor maps and with nothing left behind. A fault: the request it hit answered `EIO`, the socket kept and working, the resolver empty and never reusing a live address. `make test-system` boots it: the Open Runtime's log says the bridge answers; the emulator's image (cfg `net_fault_probe`, never the handset nor a release) makes the bridge panic once at boot, and the request gets `EIO` and the next one is answered; and `abi64` then resolves a name and echoes over TCP through it and the emulator's host relay. The check that the Open Runtime maps no socket page reads the sources (mod.rs, netlink.rs, supervisor.c); nothing probes the runtime's page tables for it.
