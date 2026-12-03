//! Haptic feedback: the design's six signals (`tokens::haptic`, interactions.haptics in
//! os/interactions.js): `tick` a step that is one of many, `press` a key that does something
//! at once, `commit` a state that is now different, `success`, `warning`, `error`. An
//! application names the signal at the moment it happens; the runtime plays its pattern on the
//! phone's motor (runtime/open/haptic.rs). Nothing waits on it, and nothing happens where there
//! is no motor (the Mac, the emulator) or when the owner has turned touch signals off.

/// The signals by name, as the design writes them.
pub const KINDS: [&str; 6] = ["tick", "press", "commit", "success", "warning", "error"];

/// Feel `kind` now (one of `KINDS`); anything else is ignored.
pub fn haptic(kind: &str) {
    if !KINDS.contains(&kind) {
        return;
    }
    if cfg!(target_os = "macos") {
        return;
    }
    let _ = crate::sys(&format!("haptic {kind}"));
}
