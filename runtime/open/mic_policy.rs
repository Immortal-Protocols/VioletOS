//! Microphone continuity rules across focus loss, screen-off, and trusted
//! system UI overlays. Pure `core` logic with no kernel or device access, so
//! host unit tests and `tests/integration` run the exact shipped rules.

/// Protocol flag (`runtime/protocol.rs` `MIC_KEEP_ASLEEP`): passed in
/// `EXECUTE MICROPHONE MIC_LISTEN` `arg` by `OPEN_APPS` when an authorized
/// background listener holds `/dev/violet/mic`, so Runtime keeps hardware
/// capture running across `EXECUTE POWER 1` (screen-off).
pub const MIC_KEEP_ASLEEP: u32 = 1 << 0;

/// Trusted UI overlay mode (`system/compositor/trusted.rs` `Mode` values).
pub const MODE_APP: u32 = 0;
pub const MODE_LOCK: u32 = 1;
pub const MODE_ENTRY: u32 = 2;
pub const MODE_PROMPT: u32 = 3;

/// Whether an app may keep hardware microphone capture running across focus
/// loss, screen-off, and lock screen: requires both `system` and `mic`.
pub const fn allow_background_mic(has_system: bool, has_mic: bool) -> bool {
    has_system && has_mic
}

/// The `arg` word for `EXECUTE MICROPHONE MIC_LISTEN`: sets `MIC_KEEP_ASLEEP`
/// only while an authorized background listener holds the microphone.
pub const fn mic_listen_arg(has_background_listener: bool) -> u32 {
    if has_background_listener { MIC_KEEP_ASLEEP } else { 0 }
}

/// Whether transitioning from `Mode::App` to trusted UI overlay `to_mode` may
/// keep an already-active microphone running.
///
/// Only `Mode::Lock` with an active authorized background listener keeps the
/// microphone running (e.g. a live Agent voice call across screen-off or idle
/// auto-lock; Display's trusted band still displays `MIC`). `Mode::Entry`
/// (passcode change), `Mode::Prompt` (permission/pairing prompts), and any
/// ordinary foreground app always stop capture.
pub const fn keep_mic_on_ui_switch(to_mode: u32, has_background_listener: bool) -> bool {
    to_mode == MODE_LOCK && has_background_listener
}

/// Whether hardware capture may be started or resumed right now for `readers`
/// open `/dev/violet/mic` handles under overlay `mode`.
pub const fn may_resume_mic(readers: u32, mode: u32, has_background_listener: bool) -> bool {
    readers > 0 && (mode == MODE_APP || keep_mic_on_ui_switch(mode, has_background_listener))
}

/// Whether a `Kind::Mic` descriptor has lost authorization and must fail reads
/// with `EACCES` (and wake `poll`/`epoll` with error/hangup).
pub const fn mic_fd_revoked(revoked: bool, still_holds_mic_cap: bool) -> bool {
    revoked || !still_holds_mic_cap
}

/// Whether the band's microphone lamp stays dark although somebody listens: only when every one of the `readers` open
/// `/dev/violet/mic` handles is the agent's, whose listening stands in the phone's top edge as a word. One that cannot be
/// told to be the agent's is somebody else's, and the lamp is on.
pub const fn only_violet(readers: u32, violets: u32) -> bool {
    readers > 0 && readers == violets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lamp_is_dark_only_while_nobody_but_violet_listens() {
        assert!(only_violet(1, 1) && only_violet(2, 2));
        assert!(!only_violet(2, 1), "a recorder beside her");
        assert!(!only_violet(1, 0), "a recorder alone");
        assert!(!only_violet(1, 2) && !only_violet(0, 0), "what does not add up is not hers");
    }

    #[test]
    fn background_mic_requires_system_and_mic() {
        assert!(!allow_background_mic(false, false));
        assert!(!allow_background_mic(true, false));
        assert!(!allow_background_mic(false, true));
        assert!(allow_background_mic(true, true));
    }

    #[test]
    fn listen_arg_sets_keep_asleep_only_for_background_listener() {
        assert_eq!(mic_listen_arg(false), 0);
        assert_eq!(mic_listen_arg(true), MIC_KEEP_ASLEEP);
    }

    #[test]
    fn ui_switch_keeps_mic_only_for_lock_with_background_listener() {
        assert!(keep_mic_on_ui_switch(MODE_LOCK, true));
        assert!(!keep_mic_on_ui_switch(MODE_LOCK, false));
        assert!(!keep_mic_on_ui_switch(MODE_ENTRY, true));
        assert!(!keep_mic_on_ui_switch(MODE_ENTRY, false));
        assert!(!keep_mic_on_ui_switch(MODE_PROMPT, true));
        assert!(!keep_mic_on_ui_switch(MODE_PROMPT, false));
        assert!(!keep_mic_on_ui_switch(MODE_APP, true));
    }

    #[test]
    fn resume_gate_respects_readers_and_overlay() {
        assert!(!may_resume_mic(0, MODE_APP, true));
        assert!(!may_resume_mic(0, MODE_LOCK, true));
        assert!(may_resume_mic(1, MODE_APP, false));
        assert!(may_resume_mic(1, MODE_APP, true));
        assert!(may_resume_mic(1, MODE_LOCK, true));
        assert!(!may_resume_mic(1, MODE_LOCK, false));
        assert!(!may_resume_mic(1, MODE_ENTRY, true));
        assert!(!may_resume_mic(1, MODE_PROMPT, true));
    }

    #[test]
    fn revoked_fd_fails_immediately() {
        assert!(!mic_fd_revoked(false, true));
        assert!(mic_fd_revoked(true, true));
        assert!(mic_fd_revoked(false, false));
        assert!(mic_fd_revoked(true, false));
    }
}
