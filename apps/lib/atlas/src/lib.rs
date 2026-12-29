//! Maps and Compass share Lastbook's spatial database and one permission-controlled GPS source.
#[macro_use]
mod perf;
mod archive;
mod camera;
mod compass;
mod destination;
mod draw;
mod flight;
mod gather;
mod ground;
mod interface;
mod maps;
mod online;
mod saved;
mod sheets;
mod street_fade;
mod transition;
mod tiles;
mod vector;
mod world;
pub use interface::run;

/// The look is one for the whole process: tests that put one in place take turns.
#[cfg(test)]
pub(crate) fn worn() -> std::sync::MutexGuard<'static, ()> {
    static LOOK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOOK.lock().unwrap_or_else(|e| e.into_inner())
}

const FADE_TIME: std::time::Duration = std::time::Duration::from_millis(120);
