//! Room at Home's foot for Violet at the thumb, one of the things one can have from the OS Store (`fp.violet` = `thumb`; 594 of the canvas). The phone's top edge draws her there, over
//! Home, as a drop with her ring in it, and has the finger that comes down on her (apps/open/topedge/src/thumb.rs). (With `below` nothing sits there, and Home needs no room for it: a finger from the glass's lower edge pulls her up. When that may be
//! is said in the same way.) What is at the foot of Home only Home knows: a search, the trash while tiles are
//! moved, the first run's key. So it says when there is room, and she goes into the glass when there is none.
use violet::faceplate as fp;

/// Whether somebody has her there.
pub fn there() -> bool {
    fp::look().settings.is("violet", "thumb")
}
/// So much more room is under the last tiles then: at the end they stand over her (the drop is 48 high and 14 over the foot; 28 are there anyway, and 8 between them).
pub fn room() -> f32 {
    if there() { 42.0 } else { 0.0 }
}

/// What the edge has been told.
#[derive(Default)]
pub struct Sits(Option<bool>);
impl Sits {
    /// Once for every change. (Also as long as nobody has her: whoever installs her sees her as soon as they are Home.)
    pub fn says(&mut self, free: bool) {
        if self.0.replace(free) != Some(free) {
            crate::beside::says(move || _ = violet::sys(if free { "top foot 1" } else { "top foot 0" }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_said_once_for_every_change() {
        let mut s = Sits::default();
        let mut said = 0;
        for free in [true, true, false, false, false, true] {
            said += usize::from(s.0 != Some(free));
            s.says(free);
            assert_eq!(s.0, Some(free));
        }
        assert_eq!(said, 3);
    }
}
