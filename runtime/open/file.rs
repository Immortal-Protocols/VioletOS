//! An open file: what kind it is and the place in it a descriptor shares.
//!
//! Only the types. What closing one does to the hardware (`Drop for
//! OpenFile`) and everything that reads or writes one stay in device.rs,
//! which re-exports these, so the names are where they were.
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

pub enum Kind {
    /// AF_UNIX SOCK_SEQPACKET socketpair; bounded records, no ancillary rights.
    Seqpacket(super::seqpacket::End),
    File { path: String },
    /// An open regular file after its last name was removed. Descriptions
    /// share the same contents but retain their access modes and positions.
    Detached { shm: Rc<super::memory::Shm>, stat: super::fs::Stat },
    Dir { path: String, entries: Vec<(String, bool)>, pos: usize },
    Screen,
    /// 48 kHz s16 PCM to the Audio service; `pending` holds a partial frame,
    /// `at` the stream's place in the ring, where its next frame is mixed in
    /// (pcmmix.rs; None until it first writes). `stream` names it among the
    /// streams that duck (AUDIO_IOC_DUCK); its duck ends with the description.
    Audio {
        channels: u32,
        pending: Vec<u8>,
        at: Option<u32>,
        stream: super::device::AudioStream,
        #[cfg(target_arch = "aarch64")]
        media: bool,
        #[cfg(target_arch = "aarch64")]
        interrupted: u32,
    },
    /// Frames from the Camera service; `seen` is the last frame returned.
    Camera { seen: u32 },
    /// The microphone stream (16 kHz s16 mono); `seen` counts samples read.
    /// `revoked`: mic capability was revoked while open (capture already stopped).
    Mic { seen: u32, revoked: bool },
    /// The Bluetooth controller's HCI (hci.rs): one H4 packet per read or
    /// write; `client` is this app's place in the multiplexer (hcimux.rs).
    Hci { client: u8 },
    /// The system's Bluetooth host (btlink.rs): command lines in, event lines out.
    Bluetooth { client: u8 },
    /// One framed packet descriptor owned by the image WireGuard service.
    Vpn { owner: u32, claim: u32 },
    UsbSerial(super::usb_serial::Port),
    Events,
    Sys { pending: Vec<u8> },
    /// Biometrics control & status (/dev/violet/bio; Sentinel `biometrics` cap).
    Bio { pending: Vec<u8> },
    Log,
    Null,
    Random,
    /// Interest: (fd, events, data). `reported` holds, for edge-triggered
    /// entries (EPOLLET), the readiness last reported, so only changes wake.
    Epoll { interest: Vec<(i32, u32, u64)>, reported: Vec<(i32, u32)> },
    EventFd { count: u64 },
    /// Anonymous memory-backed file (`memfd_create`) with Linux seal flags:
    /// a shared memory object of the process manager's (memory.rs `Shm`),
    /// which MAP_SHARED maps into every process that holds it.
    MemFd { shm: Rc<super::memory::Shm>, seals: Rc<RefCell<u32>> },
    /// Linux `drm/msm` GPU render node (`/dev/dri/renderD128`, `/dev/violet/gpu`).
    Gpu(Rc<RefCell<super::gpu::GpuClient>>),
    Pipe { buffer: Rc<RefCell<VecDeque<u8>>>, write: bool, peer_open: Rc<RefCell<u32>> },
    /// A TCP socket: its slot once connect (or a network listen) was called,
    /// the peer, the address it is bound to, whether it is AF_INET6, and, for
    /// a listener or a loopback connection, its loopback.rs side (sockets.rs).
    Tcp { slot: Option<usize>, peer: (u32, u16), local: (u32, u16), v6: bool, lo: Option<super::loopback::Lo> },
    /// A UDP socket: DNS questions to the runtime's resolver are answered here;
    /// anything else goes through a Radio slot, opened on first use. `replies`
    /// holds datagrams (source, payload) ready to read; `allowed` the
    /// destinations the Shield has passed; `local` the address it is bound to
    /// (loopback datagrams to that port come here).
    Udp { peer: Option<(u32, u16)>, replies: VecDeque<((u32, u16), Vec<u8>)>, slot: Option<usize>, allowed: Vec<(u32, u16)>, local: (u32, u16), v6: bool },
}

/// Ancillary FD queue for AF_UNIX `SCM_RIGHTS` passing (`tx`, `rx`).
pub type FdQueue = Rc<RefCell<VecDeque<Vec<Rc<RefCell<OpenFile>>>>>>;

impl Kind {
    /// The path of a file descriptor's file, for the log.
    pub fn clone_path(&self) -> Option<alloc::string::String> {
        match self {
            Kind::File { path } => Some(path.clone()),
            _ => None,
        }
    }
}

pub struct OpenFile {
    pub kind: Kind,
    pub offset: u64,
    pub flags: u32,
    /// SO_RCVTIMEO in nanoseconds; 0 waits forever.
    pub recv_timeout: u64,
    /// `(tx, rx)` ancillary FD queues for AF_UNIX stream socketpairs.
    pub unix_fds: Option<(FdQueue, FdQueue)>,
    /// A `Kind::File` under /data that Storage holds open for this
    /// description (AArch64: the file bridge's OPEN): reads, writes and
    /// sizes go by the handle, so the description is the file itself, not
    /// whatever its path names now. The path is kept for the policy.
    pub stored: Option<Stored>,
}
/// Storage's handle of an open file; closed when the description goes.
pub struct Stored(pub u64);
impl Drop for Stored {
    fn drop(&mut self) {
        #[cfg(target_arch = "aarch64")]
        super::data::hclose(self.0);
    }
}
impl OpenFile {
    pub fn new(kind: Kind, flags: u32) -> Self {
        Self { kind, offset: 0, flags, recv_timeout: 0, unix_fds: None, stored: None }
    }
    /// Storage's handle, if the file is one it holds open.
    pub fn handle(&self) -> Option<u64> {
        self.stored.as_ref().map(|s| s.0)
    }
}
