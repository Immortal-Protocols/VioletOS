//! What the path of a system call names, for the app that makes it: the links
//! on the way are followed (links.rs), and the caller's own descriptors have
//! names: /dev/fd/N, /proc/self/fd/N, and /dev/stdin, stdout and stderr.
//!
//! A name of a descriptor is its open file. One of a file or a folder is where
//! that is, and goes on as that path: opened again, it asks the policy and the
//! Shield as any open does. The others are opened again themselves, as on
//! Linux: a pipe or a terminal gives another open file on the same one, a
//! socket and what has no name of its own ENXIO.
use super::device::{Kind, OpenFile};
use super::fs::{Stat, S_IFLNK, S_IFMT};
use super::pipe;
use super::pty::End;
use super::syscall::{AT_FDCWD, AT_SYMLINK_NOFOLLOW, EBADF, EFAULT, EINVAL, ENOENT, ENOTDIR, ENXIO, EPERM, O_ACCMODE, O_DIRECTORY, O_TRUNC};
use super::vma::Va;
use super::{links, shield, trusted_ui, Runtime};
use alloc::format;
use alloc::string::String;




/// utimensat's nanoseconds that are none.
const UTIME_NOW: u32 = 0x3fff_ffff;
const UTIME_OMIT: u32 = 0x3fff_fffe;

impl Runtime {
    /// The absolute path that `path_ptr` names from `dirfd` (or the working
    /// directory). `whole`: also of a link that is its last part (links.rs `walk`).
    pub(super) fn named(&mut self, i: usize, dirfd: i32, path_ptr: Va, whole: bool) -> Result<String, i32> {
        let path = self.rstr(i, path_ptr).ok_or(EFAULT)?;
        let path = links::join(&path, || self.folder(i, dirfd))?;
        let path = links::walk(&path, whole, |at| self.leads(i, at))?;
        // The passcode record is the runtime's alone (trusted_ui.rs).
        if trusted_ui::private_path(&path) { Err(ENOENT) } else { Ok(path) }
    }

    /// Where the link `path` leads. None: it is none, or the open file itself is what it names.
    fn leads(&self, i: usize, path: &str) -> Option<String> {
        if let Some(to) = links::fixed(path) {
            return Some(String::from(to));
        }
        // (/proc/self keeps its name: proc.rs knows it.)
        if !path.starts_with("/proc/") || path == "/proc/self" {
            return None;
        }
        match self.descriptor(i, path) {
            Some(fd) => match &self.file(i, fd)?.borrow().kind {
                Kind::File { path } | Kind::Dir { path, .. } | Kind::Text { path, .. } => Some(path.clone()),
                _ => None,
            },
            None => self.proc_link(i, path),
        }
    }

    /// The caller's descriptor a path names, there or not.
    pub(super) fn descriptor(&self, i: usize, path: &str) -> Option<i32> {
        links::descriptor(path, self.apps[i].as_ref()?.pid)
    }

    /// What readlink says of the link `path`. None: it is none.
    pub(super) fn link_text(&self, i: usize, path: &str) -> Option<String> {
        if let Some(to) = links::fixed(path) {
            return Some(String::from(to));
        }
        let Some(fd) = self.descriptor(i, path) else { return self.proc_link(i, path) };
        Some(match &self.file(i, fd)?.borrow().kind {
            // How programs ask for the path of a file they opened (realpath, Zig's Dir.realPath).
            Kind::File { path } | Kind::Dir { path, .. } | Kind::Text { path, .. } => path.clone(),
            Kind::Pipe(end) => format!("pipe:[{}]", end.pipe.borrow().number),
            // (ttyname.)
            Kind::Tty { pair, end } => super::tty::link(pair, *end),
            Kind::Tcp { .. } | Kind::Udp { .. } => format!("socket:[{fd}]"),
            _ => String::from("anon_inode:[violet]"),
        })
    }

    /// stat of a path; `whole` as `named` was asked: without it, of a link itself.
    pub(super) fn stat_named(&mut self, i: usize, path: &str, whole: bool) -> Result<Stat, i32> {
        let link = if whole { None } else { self.link_text(i, path) };
        let Some(to) = link else { return self.stat_of_path(i, path) };
        // A descriptor's says for what it is open.
        let rights = match self.descriptor(i, path).and_then(|fd| self.file(i, fd)) {
            Some(f) => shield::fd_reads(f.borrow().flags) as u32 * 0o500 | shield::fd_writes(f.borrow().flags) as u32 * 0o300,
            None => 0o777,
        };
        let size = if path.starts_with("/proc") { 0 } else { to.len() as u64 };
        Ok(Stat { size, ..super::proc::node_stat(path, S_IFLNK | rights & !S_IFMT) })
    }

    /// The permission bits of a file the caller makes with `mode`.
    pub(super) fn masked(&self, i: usize, mode: u32) -> u32 {
        mode & !self.apps[i].as_ref().map_or(0, |a| a.sig.kin.umask.0)
    }

    /// chmod, chown and utimensat with their kin, by AArch32's numbers. The
    /// mode of a file and the time of its last change are kept. An owner is
    /// not, for all is root's: only whether the file is there is looked at.
    pub(super) fn set_attr(&mut self, i: usize, n: u32, a: &[u32; 7], v: &[Va; 7]) -> Result<(), i32> {
        // Which argument is the path (None: a descriptor alone), and the flags.
        let (at, flags) = match n {
            15 | 212 | 269 => (Some(0), 0),
            16 | 198 => (Some(0), AT_SYMLINK_NOFOLLOW),
            94 | 95 | 207 => (None, 0),
            333 => (Some(1), 0),
            325 => (Some(1), a[4]),
            _ => (Some(1).filter(|_| v[1] != 0), a[3]),
        };
        let path = match at {
            Some(k) if k == 0 || !self.on_fd(i, flags, v[k]) => {
                let whole = flags & AT_SYMLINK_NOFOLLOW == 0;
                let path = self.named(i, if k == 0 { AT_FDCWD } else { a[0] as i32 }, v[k], whole)?;
                self.stat_named(i, &path, whole)?;
                if self.descriptor(i, &path).is_some() || !whole && self.link_text(i, &path).is_some() { None } else { Some(path) }
            }
            _ => match &self.file(i, a[0] as i32).ok_or(EBADF)?.borrow().kind {
                Kind::File { path } | Kind::Dir { path, .. } => Some(path.clone()),
                _ => None,
            },
        };
        let (mode, mtime) = match n {
            15 | 94 => (Some(a[1]), None),
            333 => (Some(a[2]), None),
            269 => (None, self.new_time(i, v[1], n)?),
            348 | 412 => (None, self.new_time(i, v[2], n)?),
            _ => (None, None),
        };
        // (A device keeps what it has, and so does what has no name.)
        let Some(path) = path.filter(|p| (mode.is_some() || mtime.is_some()) && !p.starts_with("/dev/")) else { return Ok(()) };
        self.path_allowed(i, &path, true)?; // policy (manifest.rs)
        let who = self.who(i, &path);
        self.fs.set_attr_as(&who, &path, mode, mtime)
    }
    /// The time of the last change that utimes (269) or utimensat asks for, in
    /// seconds: the second of two times. None: it is to stay as it is.
    fn new_time(&mut self, i: usize, times: Va, n: u32) -> Result<Option<u32>, i32> {
        let now = (self.clock(0) / 1_000_000_000) as u32;
        if times == 0 {
            return Ok(Some(now));
        }
        let (sec, part) = if n == 412 {
            let b = self.rd(i, times + 16, 16).ok_or(EFAULT)?;
            (i64::from_le_bytes(b[..8].try_into().unwrap()), u32::from_le_bytes(b[8..12].try_into().unwrap()))
        } else {
            let mut word = |at| self.rd32(i, times + at).ok_or(EFAULT);
            (i64::from(word(8)? as i32), word(12)?)
        };
        match part {
            UTIME_NOW if n != 269 => Ok(Some(now)),
            UTIME_OMIT if n != 269 => Ok(None),
            0..1_000_000_000 => Ok(Some(sec.clamp(0, u32::MAX.into()) as u32)),
            _ => Err(EINVAL),
        }
    }

    /// Open by its name what descriptor `fd` has open (no file or folder: `leads`).
    pub(super) fn open_again(&mut self, i: usize, fd: i32, flags: u32) -> i32 {
        let Some(f) = self.file(i, fd) else { return ENOENT };
        if flags & O_DIRECTORY != 0 {
            return ENOTDIR;
        }
        let mode = flags & O_ACCMODE;
        let terminal = match &f.borrow().kind {
            Kind::Tty { pair, end } => Some((pair.clone(), *end)),
            _ => None,
        };
        let kind = match (terminal, &f.borrow().kind) {
            (Some((pair, End::Slave)), _) => {
                let me = self.tty_caller(i, self.swapped_slot(i));
                match self.ptys.open(&pair, &me, flags) {
                    Ok(()) => Kind::Tty { pair, end: End::Slave },
                    Err(e) => return e,
                }
            }
            // /dev/ptmx makes a new pair at every open, and /dev/tty is the
            // terminal the caller has now.
            (Some((pair, end)), _) => match self.tty_open(i, &super::tty::name(&pair, end), flags) {
                Some(Ok(kind)) => kind,
                Some(Err(e)) => return e,
                None => return ENXIO,
            },
            (_, Kind::Pipe(end)) => Kind::Pipe(pipe::End::open(&end.pipe, mode)),
            // A file that lost its name while it was open (syscall.rs `detach`), or memfd_create's.
            (_, Kind::MemFd { shm, seals }) => {
                if flags & O_TRUNC != 0 && mode != 0 {
                    if *seals.borrow() & 2 != 0 {
                        return EPERM;
                    }
                    if let Err(e) = shm.resize(0) {
                        return e;
                    }
                }
                Kind::MemFd { shm: shm.clone(), seals: seals.clone() }
            }
            (_, Kind::Log) => Kind::Log,
            (_, Kind::Null) => Kind::Null,
            (_, Kind::Random) => Kind::Random,
            _ => return ENXIO,
        };
        self.install(i, OpenFile::new(kind, flags), 0)
    }
}
