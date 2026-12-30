//! Fixed real-kernel socketpair regression; no shell, network or private app data.
use std::io;
#[repr(C)]
struct Iov {
    base: *mut u8,
    len: usize,
}
#[repr(C)]
struct Msg {
    name: *mut u8,
    namelen: u32,
    iov: *mut Iov,
    count: usize,
    control: *mut u8,
    control_len: usize,
    flags: i32,
}
#[repr(C)]
struct Poll {
    fd: i32,
    events: i16,
    revents: i16,
}
extern "C" {
    fn socketpair(domain: i32, kind: i32, protocol: i32, fds: *mut i32) -> i32;
    fn getsockopt(fd: i32, level: i32, name: i32, value: *mut i32, length: *mut u32) -> i32;
    fn write(fd: i32, p: *const u8, n: usize) -> isize;
    fn read(fd: i32, p: *mut u8, n: usize) -> isize;
    fn recv(fd: i32, p: *mut u8, n: usize, flags: i32) -> isize;
    fn writev(fd: i32, v: *const Iov, n: i32) -> isize;
    fn readv(fd: i32, v: *const Iov, n: i32) -> isize;
    fn sendmsg(fd: i32, m: *const Msg, flags: i32) -> isize;
    fn recvmsg(fd: i32, m: *mut Msg, flags: i32) -> isize;
    fn poll(f: *mut Poll, n: usize, timeout: i32) -> i32;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn dup(fd: i32) -> i32;
    fn close(fd: i32) -> i32;
    fn shutdown(fd: i32, how: i32) -> i32;
}
fn errno() -> i32 {
    io::Error::last_os_error().raw_os_error().unwrap_or(0)
}
unsafe fn pair() -> [i32; 2] {
    let mut f = [-1; 2];
    assert_eq!(socketpair(1, 5 | 0x80000 | 0x800, 0, f.as_mut_ptr()), 0);
    f
}
unsafe fn ready(fd: i32, events: i16) -> i16 {
    let mut p = Poll {
        fd,
        events,
        revents: 0,
    };
    assert!(poll(&mut p, 1, 0) >= 0);
    p.revents
}
fn main() {
    unsafe {
        let mut invalid = [-1; 2];
        assert_eq!(socketpair(1, 5, 1, invalid.as_mut_ptr()), -1);
        assert_eq!(errno(), 93);
        assert_eq!(socketpair(1, 5 | 0x10000, 0, invalid.as_mut_ptr()), -1);
        assert_eq!(errno(), 22);
        let f = pair();
        for (name, expected) in [(3, 5), (39, 1)] {
            let mut value = 0;
            let mut length = 4;
            assert_eq!(getsockopt(f[0], 1, name, &mut value, &mut length), 0);
            assert_eq!(value, expected);
            assert_eq!(length, 4);
        }
        assert_eq!(fcntl(f[0], 1), 1);
        assert_eq!(fcntl(f[1], 1), 1);
        assert_ne!(fcntl(f[0], 3) & 0x800, 0);
        assert_eq!(write(f[0], b"first".as_ptr(), 5), 5);
        assert_eq!(write(f[0], b"next".as_ptr(), 4), 4);
        let mut b = [0u8; 16];
        assert_eq!(recv(f[1], b.as_mut_ptr(), 2, 2), 2);
        assert_eq!(&b[..2], b"fi");
        assert_eq!(recv(f[1], b.as_mut_ptr(), 2, 0x20), 5);
        assert_eq!(&b[..2], b"fi");
        assert_eq!(read(f[1], b.as_mut_ptr(), 16), 4);
        assert_eq!(&b[..4], b"next");
        assert_eq!(write(f[0], core::ptr::null(), 0), 0);
        assert_ne!(ready(f[1], 1) & 1, 0);
        let mut empty = Msg {
            name: core::ptr::null_mut(),
            namelen: 0,
            iov: core::ptr::null_mut(),
            count: 0,
            control: core::ptr::null_mut(),
            control_len: 0,
            flags: 0,
        };
        assert_eq!(recvmsg(f[1], &mut empty, 0), 0);
        assert_ne!(empty.flags & 0x80, 0);
        assert_eq!(ready(f[1], 1) & 1, 0);
        let mut src = *b"abcDEF";
        let parts = [
            Iov {
                base: src.as_mut_ptr(),
                len: 3,
            },
            Iov {
                base: src.as_mut_ptr().add(3),
                len: 3,
            },
        ];
        assert_eq!(writev(f[0], parts.as_ptr(), 2), 6);
        let mut a = [0u8; 2];
        let mut c = [0u8; 1];
        let mut out = [
            Iov {
                base: a.as_mut_ptr(),
                len: 2,
            },
            Iov {
                base: c.as_mut_ptr(),
                len: 1,
            },
        ];
        let mut msg = Msg {
            name: core::ptr::null_mut(),
            namelen: 0,
            iov: out.as_mut_ptr(),
            count: 2,
            control: core::ptr::null_mut(),
            control_len: 0,
            flags: 0,
        };
        assert_eq!(recvmsg(f[1], &mut msg, 0x20 | 2), 6);
        assert_eq!(&a, b"ab");
        assert_eq!(&c, b"c");
        assert_ne!(msg.flags & 0x20, 0);
        assert_eq!(readv(f[1], out.as_ptr(), 2), 3);
        assert_eq!(recv(f[1], b.as_mut_ptr(), 16, 0), -1);
        assert_eq!(errno(), 11);
        // Ancillary sends fail explicitly, without queuing payload or descriptors.
        let mut ctrl = [0u8; 24];
        msg.control = ctrl.as_mut_ptr();
        msg.control_len = 24;
        assert_eq!(sendmsg(f[0], &msg, 0), -1);
        assert_eq!(errno(), 95);
        assert_eq!(ready(f[1], 1) & 1, 0);
        let full = vec![7u8; 32768];
        assert_eq!(write(f[0], full.as_ptr(), full.len()), 32768);
        assert_eq!(ready(f[0], 4) & 4, 0);
        assert_eq!(write(f[0], b"x".as_ptr(), 1), -1);
        assert_eq!(errno(), 11);
        assert_eq!(read(f[1], b.as_mut_ptr(), 1), 1);
        assert_ne!(ready(f[0], 4) & 4, 0);
        assert_eq!(write(f[0], b"z".as_ptr(), 1), 1);
        assert_eq!(read(f[1], b.as_mut_ptr(), 16), 1);
        assert_eq!(b[0], b'z');
        assert_eq!(shutdown(f[0], 1), 0);
        assert_eq!(read(f[1], b.as_mut_ptr(), 16), 0);
        assert_eq!(write(f[1], b"r".as_ptr(), 1), 1);
        assert_eq!(read(f[0], b.as_mut_ptr(), 16), 1);
        close(f[0]);
        close(f[1]);
        let f = pair();
        let inherited = dup(f[0]);
        assert!(inherited >= 0);
        close(f[0]);
        assert_eq!(recv(f[1], b.as_mut_ptr(), 16, 0), -1);
        assert_eq!(errno(), 11);
        close(inherited);
        assert_eq!(read(f[1], b.as_mut_ptr(), 16), 0);
        assert_ne!(ready(f[1], 1) & 0x10, 0);
        close(f[1]);
        // Blocking recvmsg retries preserve all vectors and PEEK/TRUNC flags.
        let mut f = [-1; 2];
        assert_eq!(socketpair(1, 5, 0, f.as_mut_ptr()), 0);
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d = done.clone();
        let receiver = f[1];
        let t = std::thread::spawn(move || {
            let mut bytes = [0u8; 2];
            let mut iov = Iov {
                base: bytes.as_mut_ptr(),
                len: 2,
            };
            let mut msg = Msg {
                name: core::ptr::null_mut(),
                namelen: 0,
                iov: &mut iov,
                count: 1,
                control: core::ptr::null_mut(),
                control_len: 0,
                flags: 0,
            };
            assert_eq!(recvmsg(receiver, &mut msg, 2 | 0x20), 4);
            assert_eq!(&bytes, b"pe");
            assert_ne!(msg.flags & 0x20, 0);
            d.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(!done.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(write(f[0], b"peek".as_ptr(), 4), 4);
        t.join().unwrap();
        assert_eq!(read(f[1], b.as_mut_ptr(), 16), 4);
        close(f[0]);
        close(f[1]);
        // A blocked record operation cannot be redirected by closing/reusing its fd.
        let mut f = [-1; 2];
        assert_eq!(socketpair(1, 5, 0, f.as_mut_ptr()), 0);
        let receiver = f[1];
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d = done.clone();
        let t = std::thread::spawn(move || {
            let mut bytes = [0u8; 2];
            let v = Iov {
                base: bytes.as_mut_ptr(),
                len: 2,
            };
            assert_eq!(readv(receiver, &v, 1), -1);
            assert_eq!(errno(), 9);
            d.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(!done.load(std::sync::atomic::Ordering::SeqCst));
        close(receiver);
        let replacement = pair();
        assert_eq!(replacement[0], receiver);
        let started = std::time::Instant::now();
        while !done.load(std::sync::atomic::Ordering::SeqCst) {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(2),
                "closed descriptor waiter did not complete"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        t.join().unwrap();
        close(f[0]);
        close(replacement[0]);
        close(replacement[1]);
        println!("SEQPACKET-KERNEL-PASS records peek truncation empty vectors ancillary-denied quota CLOEXEC dup EOF poll");
    }
}
