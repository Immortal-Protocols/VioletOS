//! Maps and Compass share Lastbook's spatial database and one permission-controlled GPS source.
mod archive;
mod camera;
mod compass;
mod consent;
mod destination;
mod draw;
mod gather;
mod ground;
mod interface;
mod maps;
mod online;
mod vector;
mod sheets;
mod tiles;
mod world;
pub use interface::run;

/// The look is one for the whole process: tests that put one in place take turns.
#[cfg(test)]
pub(crate) fn worn() -> std::sync::MutexGuard<'static, ()> {
    static LOOK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOOK.lock().unwrap_or_else(|e| e.into_inner())
}
