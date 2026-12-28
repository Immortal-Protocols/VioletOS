//! The bends of the system's own questions (ui.rs `round_rect`): the curve every window of the phone has
//! (apps/lib/violet/src/corner.rs, companion/mac/taste/os-store version 8), not a circle set on two straight lines. A row's
//! value is how far from the box's side the bend stands at the row's upper edge, in sixteenths of a device pixel; the last is
//! where it has run out. Display has no `powf`: tests/host.rs works them out again.

/// |x|^N + |y|^N = 1; KEY_CURVE for a key, whose sides are short.
#[cfg(test)]
pub const CURVE: f32 = 2.639;
#[cfg(test)]
pub const KEY_CURVE: f32 = 2.2;

/// As round as a circle of 31 points: the glass's 39 less the 8 the card stands in from it.
pub const CARD: [u16; 80] = [
    1258, 912, 809, 737, 679, 631, 589, 551, 518, 487, 459, 433, 409, 387, 366, 346,
    327, 310, 293, 277, 263, 248, 235, 222, 210, 198, 187, 177, 167, 157, 148, 139,
    131, 123, 115, 108, 101, 95, 88, 82, 77, 71, 66, 61, 57, 52, 48, 44,
    41, 37, 34, 31, 28, 25, 23, 20, 18, 16, 14, 12, 11, 9, 8, 7,
    6, 5, 4, 3, 2, 2, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0,
];

/// As round as a circle of 23: the card's 31 less the 8 round its keys.
pub const KEY: [u16; 51] = [
    798, 606, 536, 485, 443, 407, 376, 348, 323, 300, 278, 259, 240, 223, 207, 192,
    178, 165, 153, 141, 130, 119, 110, 100, 92, 84, 76, 69, 62, 56, 50, 44,
    39, 34, 30, 26, 22, 19, 16, 13, 10, 8, 6, 5, 3, 2, 1, 1,
    0, 0, 0,
];
