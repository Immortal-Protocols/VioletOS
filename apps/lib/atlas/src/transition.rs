//! A layer can carry this small crossfade with a feature across snapshot changes.
//! None means that the feature is entering. Identical updates never restart it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blend<T> {
    pub from: Option<T>,
    pub to: T,
    pub weight: f32,
}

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
        }
        self.weight = (self.weight + dt_ms.clamp(0., 64.) as f32 / 160.).min(1.);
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
    assert!(b.advance(4, 40.));
    assert_eq!(b.opacity(), 0.25);
    b.advance(4, 60.);
    b.advance(4, 60.);
    assert!(b.advance(5, 40.));
    assert_eq!((b.from, b.opacity(), b.weight), (Some(4), 1., 0.25));
    assert!(b.advance(5, 40.));
    assert!(b.advance(5, 64.));
    assert!(!b.advance(5, 16.));
    assert_eq!(b.from, None);
}
