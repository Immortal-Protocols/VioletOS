//! Haptic feedback: the design's six signals (`tokens::haptic`, interactions.haptics in
//! os/interactions.js): `tick` a step that is one of many, `press` a key that does something
//! at once, `commit` a state that is now different, `success`, `warning`, `error`. An
//! application names the signal at the moment it happens; the runtime plays its pattern on the
//! phone's motor (runtime/open/haptic.rs). Nothing waits on it, and nothing happens where there
//! is no motor (the Mac, the emulator) or when the owner has turned touch signals off
//! (Settings › Sound and touch, `fp.haptics`).

/// The signals by name, as the design writes them.
pub const KINDS: [&str; 6] = ["tick", "press", "commit", "success", "warning", "error"];

/// Are touch signals on in the look in use (Settings › Sound and touch › Touch signals). The
/// look is already read by every application that draws, and is read again only when a
/// setting has changed, so this costs nothing per signal.
pub fn allowed() -> bool {
    !crate::faceplate::look::look().is("haptics", "off")
}

/// Feel `kind` now (one of `KINDS`); anything else is ignored.
pub fn haptic(kind: &str) {
    if !KINDS.contains(&kind) {
        return;
    }
    if cfg!(target_os = "macos") {
        return;
    }
    if !allowed() {
        return;
    }
    let _ = crate::sys(&format!("haptic {kind}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::look;

    /// Settings › Sound and touch › Touch signals: on unless the owner turned it off.
    #[test]
    fn touch_signals_are_on_unless_turned_off() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[]));
        assert!(allowed(), "on by default (os/shell.js haptics: true)");
        look::wear(look::settings_from(&[("haptics", "off")]));
        assert!(!allowed());
        look::wear(look::settings_from(&[("haptics", "on")]));
        assert!(allowed());
        look::wear(look::settings_from(&[]));
    }
}
