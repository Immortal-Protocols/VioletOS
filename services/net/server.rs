//! The network bridge's answers (proto.rs): the Open Runtime's requests
//! for its apps' sockets, applied to the pages Radio serves (net.rs) and
//! the resolver's table (names.rs).
//!
//! Every request about a slot names its owner, and is refused (EBADF)
//! unless that owner holds the slot: whatever the Open Runtime asks, one
//! app's calls reach only the sockets opened for it, and a slot closed or
//! taken by another owner since is never touched again under the old one.
//! An accept takes a connection only from a listener of the same owner.
use super::names::Live;
use super::net::{self, Net};
use super::proto::*;
use super::Message;
use alloc::vec::Vec;

pub struct Server {
    pub net: Net,
    /// Requests answered and refused since start.
    pub served: u32,
    pub refused: u32,
}

/// The slot a request names, if its owner holds it.
fn held(m: &Message) -> Result<usize, i32> {
    let slot = m.value as usize;
    if slot < net::SLOTS && net::owner(slot) == Some(m.key) { Ok(slot) } else { Err(EBADF) }
}
fn put(window: &mut [u8], bytes: &[u8]) -> u32 {
    let n = bytes.len().min(window.len());
    window[..n].copy_from_slice(&bytes[..n]);
    n as u32
}

impl Server {
    pub fn new() -> Server {
        Server { net: Net::new(true), served: 0, refused: 0 }
    }

    pub fn handle(&mut self, m: &Message, window: &mut [u8]) -> Message {
        let r = self.answer(m, window);
        if r.op == 0 {
            self.served = self.served.wrapping_add(1);
        } else {
            self.refused = self.refused.wrapping_add(1);
        }
        r
    }

    fn answer(&mut self, m: &Message, window: &mut [u8]) -> Message {
        let owner = m.key;
        let len = (m.arg as usize).min(WINDOW).min(window.len());
        match m.op {
            ONLINE => answer(Ok(self.net.online())),
            OPEN => {
                let (apps, ip, port) = (m.arg as usize, word(m, 0), word(m, 2) as u16);
                let slot = match m.value {
                    net::CMD_CONNECT => self.net.connect_for(owner, apps, ip, port),
                    net::CMD_UDP => self.net.udp_bind_for(owner, apps, port),
                    net::CMD_LISTEN => self.net.listen_for(owner, apps, port, word(m, 1)),
                    net::CMD_ACCEPT => {
                        let listener = word(m, 1) as usize;
                        if listener >= net::SLOTS || net::owner(listener) != Some(owner) {
                            Err(EBADF)
                        } else {
                            self.net.accept_for(owner, apps, listener)
                        }
                    }
                    _ => Err(EINVAL),
                };
                answer(slot.map(|s| s as u32))
            }
            STATUS => match held(m) {
                Ok(slot) => {
                    let (state, error) = self.net.state(slot);
                    let local = self.net.local(slot);
                    let w = [state, error as u32, self.net.tx_space(slot), self.net.rx_ready(slot), self.net.waiting(slot), local.0, u32::from(local.1)];
                    with_words(answer(Ok(0)), &w)
                }
                Err(e) => answer(Err(e)),
            },
            SEND => answer(held(m).map(|slot| self.net.send(slot, &window[..len]) as u32)),
            RECV => answer(held(m).map(|slot| {
                let got = self.net.recv(slot, len);
                put(window, &got)
            })),
            SEND_DATAGRAM => match held(m) {
                Ok(slot) => {
                    let data: Vec<u8> = window[..len].to_vec();
                    answer(self.net.send_datagram(slot, word(m, 2), word(m, 0), word(m, 1) as u16, &data).map(u32::from))
                }
                Err(e) => answer(Err(e)),
            },
            RECV_DATAGRAM => match held(m).and_then(|slot| self.net.recv_datagram(slot).ok_or(EAGAIN)) {
                Ok(((ip, port), data)) => with_words(answer(Ok(put(window, &data))), &[ip, u32::from(port)]),
                Err(e) => answer(Err(e)),
            },
            SHUTDOWN => answer(held(m).map(|slot| {
                self.net.shutdown_send(slot);
                0
            })),
            CLOSE => answer(held(m).map(|slot| {
                net::close(slot);
                net::lingers() as u32
            })),
            TICK => {
                net::linger_tick(super::sys::now_ns());
                answer(Ok(net::lingers() as u32))
            }
            SLOT => {
                let slot = m.value as usize;
                match net::owner(slot) {
                    Some(o) => with_words(answer(Ok(1)), &[o]),
                    None => answer(Ok(0)),
                }
            }
            DNS => {
                let query: Vec<u8> = window[..len.min(QUERY_MAX)].to_vec();
                let count = (m.value as usize).min(LIVE_MAX);
                let addresses = window[QUERY_MAX..QUERY_MAX + 4 * count]
                    .chunks_exact(4)
                    .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                let live = Live { addresses, all: word(m, 0) != 0 };
                match self.net.answer_dns(owner, &query, &live) {
                    Some(a) => answer(Ok(put(window, &a))),
                    None => answer(Ok(0)),
                }
            }
            RESOLVE => match core::str::from_utf8(&window[..len.min(super::names::MAX_NAME)]) {
                Ok(name) => {
                    let name = alloc::string::String::from(name);
                    answer(Ok(self.net.address_for(&name)))
                }
                Err(_) => answer(Ok(0)),
            },
            HOST_OF => match self.net.host_of(owner, word(m, 0)) {
                Some(h) => answer(Ok(1)).with_arg(put(window, h.as_bytes())),
                None => answer(Ok(0)),
            },
            FORGET => {
                self.net.forget(owner);
                answer(Ok(0))
            }
            RELEASE => {
                net::release(owner);
                answer(Ok(0))
            }
            _ => answer(Err(EINVAL)),
        }
    }
}
