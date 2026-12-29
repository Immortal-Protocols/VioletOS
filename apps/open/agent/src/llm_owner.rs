//! The bound private model listener also owns the Agent's project writer lifetime.
use std::{
    io,
    net::TcpListener,
    sync::{atomic::AtomicBool, Arc, Mutex, Weak},
};

type Registry = Mutex<Option<Weak<Lease>>>;
#[cfg(test)]
use std::sync::OnceLock;

static WRITER: Registry = Mutex::new(None);
pub(super) struct Lease {
    pub(super) listener: TcpListener,
    pub(super) serving: AtomicBool,
}
pub(crate) struct Owner {
    pub(super) lease: Arc<Lease>,
}
#[derive(Clone)]
pub(crate) struct WriterGuard {
    pub(super) lease: Arc<Lease>,
}
/// Created only while this process exclusively holds the private listener and
/// before a normal writer is published. Not constructible by project code.
pub(crate) struct StartupRecovery { _private: () }
fn start(
    registry: &Registry,
    listener: TcpListener,
    recover: impl FnOnce(&StartupRecovery),
) -> io::Result<Owner> {
    // Check before recovery even for host fixtures with separate ephemeral ports.
    if registry.lock().map_err(|_| io::Error::other("Agent ownership unavailable."))?
        .as_ref().and_then(Weak::upgrade).is_some() {
        return Err(io::Error::new(io::ErrorKind::AddrInUse, "Another Agent owns the writer lifetime."));
    }
    recover(&StartupRecovery { _private: () });
    register(registry, listener)
}
fn register(registry: &Registry, listener: TcpListener) -> io::Result<Owner> {
    let mut current = registry.lock().map_err(|_| io::Error::other("Agent ownership is unavailable."))?;
    if current.as_ref().and_then(Weak::upgrade).is_some() {
        return Err(io::Error::new(io::ErrorKind::AddrInUse, "Another Agent owns this writer lifetime."));
    }
    let lease = Arc::new(Lease { listener, serving: AtomicBool::new(false) });
    *current = Some(Arc::downgrade(&lease));
    Ok(Owner { lease })
}
fn guard(registry: &Registry) -> Result<WriterGuard, &'static str> {
    registry.lock().ok().and_then(|r| r.as_ref().and_then(Weak::upgrade))
        .map(|lease| WriterGuard { lease })
        .ok_or("The Agent has not acquired its project writer lifetime.")
}
impl Owner {
    /// Failure is fatal to startup: no UI or history writer may run without this bind.
    pub fn acquire() -> io::Result<Self> {
        start(&WRITER, TcpListener::bind(("127.0.0.1", super::PORT))?, crate::standalone::recover_startup)
    }
    pub(crate) fn worker(&self) -> WriterGuard { WriterGuard { lease: self.lease.clone() } }
}
/// Keep the listener bound throughout the whole operation, including registry promotion.
pub(crate) fn writer_guard() -> Result<WriterGuard, &'static str> { guard(&WRITER) }

#[cfg(test)]
pub(crate) fn startup_fixture(run: impl FnOnce(&StartupRecovery)) {
    let registry = Mutex::new(None);
    let owner = start(&registry, TcpListener::bind(("127.0.0.1", 0)).unwrap(), |token| {
        assert!(guard(&registry).is_err(), "startup must not publish a writer");
        run(token);
    }).unwrap();
    drop(owner);
}
#[cfg(test)]
pub(crate) fn test_owner() -> &'static Owner {
    static TEST: OnceLock<Owner> = OnceLock::new();
    TEST.get_or_init(|| register(&WRITER, TcpListener::bind(("127.0.0.1", 0)).unwrap()).unwrap())
}

#[cfg(test)]
pub(super) fn local_test_owner() -> Owner {
    register(&Mutex::new(None), TcpListener::bind(("127.0.0.1", 0)).unwrap()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_process_exit_releases_the_bound_startup_owner() {
        const CHILD: &str = "VIOLET_TEST_OWNER_READY";
        if let Some(path) = std::env::var_os(CHILD) {
            let registry = Mutex::new(None);
            let owner = start(&registry, TcpListener::bind(("127.0.0.1", 0)).unwrap(), |_| {}).unwrap();
            std::fs::write(path, owner.lease.listener.local_addr().unwrap().to_string()).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(10));
            return;
        }
        let path = std::env::temp_dir().join(format!("violet-owner-process-{}", crate::secure::hex(&crate::secure::random::<8>())));
        struct Child(std::process::Child);
        impl Drop for Child { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
        let mut child = Child(std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "llm::owner::tests::a_process_exit_releases_the_bound_startup_owner", "--test-threads=1"])
            .env(CHILD, &path).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !path.exists() && std::time::Instant::now() < until { std::thread::sleep(std::time::Duration::from_millis(10)); }
        let address = std::fs::read_to_string(&path).unwrap();
        assert!(TcpListener::bind(&address).is_err(), "active process cannot be reclaimed");
        child.0.kill().unwrap(); child.0.wait().unwrap();
        let registry = Mutex::new(None);
        let owner = start(&registry, TcpListener::bind(&address).unwrap(), |_| assert!(guard(&registry).is_err())).unwrap();
        assert!(guard(&registry).is_ok());
        drop(owner);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn recovery_runs_only_before_publication_and_never_for_a_live_owner() {
        let registry = Mutex::new(None);
        let owner = start(&registry, TcpListener::bind(("127.0.0.1", 0)).unwrap(), |_| {
            assert!(guard(&registry).is_err());
        }).unwrap();
        let worker = guard(&registry).unwrap();
        drop(owner);
        assert!(start(&registry, TcpListener::bind(("127.0.0.1", 0)).unwrap(), |_| panic!("active worker cannot be recovered")).is_err());
        drop(worker);
        let owner = start(&registry, TcpListener::bind(("127.0.0.1", 0)).unwrap(), |_| assert!(guard(&registry).is_err())).unwrap();
        assert!(guard(&registry).is_ok());
        drop(owner);
    }
    #[test]
    fn a_duplicate_owner_cannot_replace_the_live_writer() {
        let registry = Mutex::new(None);
        let first = register(&registry, TcpListener::bind(("127.0.0.1", 0)).unwrap()).unwrap();
        assert!(register(&registry, TcpListener::bind(("127.0.0.1", 0)).unwrap()).is_err());
        assert!(guard(&registry).is_ok());
        drop(first);
        assert!(guard(&registry).is_err());
    }
    #[test]
    fn the_listener_stays_bound_until_its_last_worker_ends() {
        let registry = Mutex::new(None);
        let owner = register(&registry, TcpListener::bind(("127.0.0.1", 0)).unwrap()).unwrap();
        let address = owner.lease.listener.local_addr().unwrap();
        let worker = guard(&registry).unwrap();
        drop(owner);
        assert!(TcpListener::bind(address).is_err());
        drop(worker);
        assert!(guard(&registry).is_err());
        let replacement = register(&registry, TcpListener::bind(address).unwrap()).unwrap();
        assert!(guard(&registry).is_ok());
        drop(replacement);
    }
}
