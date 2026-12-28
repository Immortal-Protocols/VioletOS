//! The bound private model listener also owns the Agent's project writer lifetime.
use std::{
    io,
    net::TcpListener,
    sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex, Weak},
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
        register(&WRITER, TcpListener::bind(("127.0.0.1", super::PORT))?)
    }
    pub(super) fn worker(&self) -> WriterGuard { WriterGuard { lease: self.lease.clone() } }
}
/// Keep the listener bound throughout the whole operation, including registry promotion.
pub(crate) fn writer_guard() -> Result<WriterGuard, &'static str> { guard(&WRITER) }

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
