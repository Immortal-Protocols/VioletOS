//! A layer can carry this small crossfade with a feature across snapshot changes.
//! None means that the feature is entering. Identical updates never restart it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blend<T> {
    pub from: Option<T>,
    pub to: T,
    pub weight: f32,
}

const BLEND_MS: f32 = 160.;
// Long frames should stretch a transition rather than skip most of its ramp.
const MAX_STEP_MS: f64 = 20.;

impl<T: Copy + Eq> Blend<T> {
    pub fn new(to: T, enter: bool) -> Self {
        Self { from: None, to, weight: if enter { 0. } else { 1. } }
    }

    pub fn advance(&mut self, to: T, dt_ms: f64) -> bool {
        if self.to != to {
            // Keep the dominant label if another update interrupts the blend.
            let old = if self.weight >= 0.5 { Some(self.to) } else { self.from };
            self.from = old;
            self.to = to;
            self.weight = if old == Some(to) { 1. } else { 0. };
            return self.weight < 1.;
        }
        self.weight = (self.weight + dt_ms.clamp(0., MAX_STEP_MS) as f32 / BLEND_MS).min(1.);
        if self.weight == 1. {
            self.from = None;
        }
        self.weight < 1.
    }

    pub fn opacity(self) -> f32 {
        if self.from.is_some() { 1. } else { self.weight }
    }
}

#[test]
fn refresh_keeps_progress_and_count_changes_keep_the_surface_visible() {
    let mut b = Blend::new(4, true);
    for _ in 0..2 {
        assert!(b.advance(4, 20.));
    }
    assert_eq!(b.opacity(), 0.25);
    for _ in 0..6 {
        b.advance(4, 20.);
    }
    assert!(b.advance(5, 250.));
    assert_eq!((b.from, b.opacity(), b.weight), (Some(4), 1., 0.));
    for _ in 0..7 {
        assert!(b.advance(5, 100.));
    }
    assert!(!b.advance(5, 20.));
    assert_eq!(b.from, None);
}
