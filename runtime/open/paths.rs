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
use super::syscall::{EFAULT, ENOENT, ENOTDIR, ENXIO, EPERM, O_ACCMODE, O_DIRECTORY, O_TRUNC};
use super::vma::Va;
use super::{links, shield, trusted_ui, Runtime};
use alloc::format;
use alloc::string::String;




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
