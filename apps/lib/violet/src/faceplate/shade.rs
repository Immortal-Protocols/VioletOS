//! How dark a page is behind what somebody opened over it, or behind a question that has to be answered first: one tone for the whole phone, and
//! this is where it is said. The applications lay it with `afar.rs`; the control center, the island and Violet at the thumb say it to the system
//! (apps/open/topedge); and Display lays it under its own questions, which reads this file, too (system/compositor/ui.rs: so nothing else belongs here).

/// What a page loses of its light: a light one, and a dark one.
pub const UNDER: (f32, f32) = (0.20, 0.45);
/// And black over a black page is seen: each of its pixels goes this much of its way to white, of 256 (runtime/open/toplayer.rs `lighten`).
pub const LIGHTER: f32 = 7.0;
