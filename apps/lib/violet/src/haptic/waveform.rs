//! One signal table for the app library and Open Runtime. No std or device dependencies.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waveform {
    /// Canonical name sent to /dev/violet/sys, including on older images.
    pub kind: &'static str,
    /// Milliseconds on, off, on, starting and ending on. Power adjusts for the motor.
    pub steps: &'static [u16],
    pub rank: u8,
}

/// Snap and confirm use the existing press and commit commands. Error has two
/// strong pulses with enough time for the handset's motor to coast between them.
pub fn waveform(kind: &str) -> Option<Waveform> {
    let (kind, steps, rank): (_, &'static [u16], _) = match kind {
        "tick" => ("tick", &[4], 1),
        "press" | "snap" => ("press", &[8], 2),
        "commit" | "confirm" => ("commit", &[12], 3),
        "success" => ("success", &[10, 40, 10], 4),
        "warning" => ("warning", &[20, 60, 20], 4),
        "error" => ("error", &[30, 40, 30], 5),
        _ => return None,
    };
    Some(Waveform { kind, steps, rank })
}
