//! A per-connection hint for the existing relay. The runtime rechecks the
//! installed owner, active voice indicator and normal host/port permissions.
//! Radio can refuse or revoke the hint without altering any global route.
use crate::handoff::Paths;
use std::{io, net::TcpStream};

pub fn paths() -> Paths {
    Paths::from_status(&violet::sys("wifi"), &violet::sys("cellular state"))
}

#[cfg(target_os = "linux")]
pub fn mobile(host: &str, port: u16) -> io::Result<TcpStream> {
    use std::net::{SocketAddr, ToSocketAddrs};
    use std::os::fd::FromRawFd;
    // On Violet this is the application's usual policy-checked DNS stand-in.
    let peer = (host, port)
        .to_socket_addrs()?
        .find_map(|a| match a {
            SocketAddr::V4(v4) => Some(v4),
            _ => None,
        })
        .ok_or_else(|| io::Error::other("no relay address"))?;
    let address = libc::sockaddr_in {
        sin_family: libc::AF_INET as _,
        sin_port: peer.port().to_be(),
        sin_addr: libc::in_addr { s_addr: u32::from_ne_bytes(peer.ip().octets()) },
        sin_zero: [0; 8],
    };
    let name = b"cell\0";
    // SAFETY: fd is owned by stream from its creation. Both input slices
    // remain live across their calls and poll receives one valid pollfd.
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, 0);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let stream = TcpStream::from_raw_fd(fd);
        if libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_BINDTODEVICE, name.as_ptr().cast(), name.len() as _) < 0 {
            return Err(io::Error::last_os_error());
        }
        if libc::connect(fd, (&address as *const libc::sockaddr_in).cast(), std::mem::size_of_val(&address) as _) < 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(libc::EINPROGRESS) {
                return Err(e);
            }
            let mut poll = libc::pollfd { fd, events: libc::POLLOUT, revents: 0 };
            match libc::poll(&mut poll, 1, 2000) {
                0 => return Err(io::Error::new(io::ErrorKind::TimedOut, "mobile path unavailable")),
                -1 => return Err(io::Error::last_os_error()),
                _ => {
                    if let Some(error) = stream.take_error()? {
                        return Err(error);
                    }
                }
            }
        }
        stream.set_nonblocking(false)?;
        Ok(stream)
    }
}

#[cfg(not(target_os = "linux"))]
pub fn mobile(_: &str, _: u16) -> io::Result<TcpStream> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "no mobile bearer"))
}
