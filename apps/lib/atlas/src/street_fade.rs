//! Only labels that survive placement participate. Adjacent tiles often
//! name the same street, so a change of source tile must not restart it.
use std::collections::HashMap;
use std::time::Instant;

#[derive(Default)]
pub struct Streets {
    visible: HashMap<String, (Instant, bool)>,
    pub animating: bool,
}

impl Streets {
    pub fn begin(&mut self) {
        self.animating = false;
        for (_, seen) in self.visible.values_mut() {
            *seen = false;
        }
    }

    pub fn opacity(&mut self, name: &str, now: Instant, still: bool) -> f32 {
        let start = if let Some((start, seen)) = self.visible.get_mut(name) {
            *seen = true;
            *start
        } else {
            // Let the camera settle before introducing new labels.
            if !still {
                return 0.;
            }
            self.visible.insert(name.into(), (now, true));
            now
        };
        let age = now.saturating_duration_since(start);
        self.animating |= age < super::FADE_TIME;
        (age.as_secs_f32() / super::FADE_TIME.as_secs_f32()).min(1.)
    }

    pub fn finish(&mut self) {
        self.visible.retain(|_, (_, seen)| *seen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_new_visible_streets_fade_after_moving() {
        let mut streets = Streets::default();
        let now = Instant::now();
        let end = now + crate::FADE_TIME;
        assert_eq!(streets.opacity("Damrak", now, false), 0.);
        assert!(!streets.animating);
        assert_eq!(streets.opacity("Damrak", end, true), 0.);
        streets.begin();
        assert_eq!(
            streets.opacity("Damrak", end + crate::FADE_TIME / 2, true),
            0.5
        );
        assert!(streets.animating);
        streets.finish();
        streets.begin();
        assert_eq!(streets.opacity("Damrak", end + crate::FADE_TIME, true), 1.);
        assert!(!streets.animating);
        assert_eq!(streets.opacity("Rokin", end + crate::FADE_TIME, true), 0.);
        streets.finish();
        streets.begin();
        streets.finish();
        assert!(streets.visible.is_empty());
    }
}
