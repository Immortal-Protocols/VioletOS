//! Optional, bounded process-wide diagnostics. No coordinates or tile IDs.
//! Instrumentation disappears at compile time in normal builds.
macro_rules! measure {
    ($stage:ident, $body:expr) => {{
        #[cfg(feature = "atlas-perf")]
        let _timer = crate::perf::Timer::new(&crate::perf::$stage);
        $body
    }};
}
macro_rules! count {
    ($event:ident, $n:expr) => {{
        #[cfg(feature = "atlas-perf")]
        crate::perf::$event.add($n);
    }};
}

#[cfg(feature = "atlas-perf")]
pub(crate) use enabled::*;
#[cfg(feature = "atlas-perf")]
mod enabled {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    use std::time::Instant;

    pub struct Metric {
        count: AtomicU64,
        micros: AtomicU64,
        peak: AtomicU64,
    }
    impl Metric {
        const fn new() -> Self {
            Self {
                count: AtomicU64::new(0),
                micros: AtomicU64::new(0),
                peak: AtomicU64::new(0),
            }
        }
        pub fn add(&self, n: u64) {
            self.count.fetch_add(n, Relaxed);
        }
    }

    pub struct Timer(&'static Metric, Instant);
    impl Timer {
        pub fn new(metric: &'static Metric) -> Self {
            Self(metric, Instant::now())
        }
    }
    impl Drop for Timer {
        fn drop(&mut self) {
            let us = self.1.elapsed().as_micros() as u64;
            self.0.add(1);
            self.0.micros.fetch_add(us, Relaxed);
            self.0.peak.fetch_max(us, Relaxed);
        }
    }

    macro_rules! metrics {
        ($($name:ident),*) => {
            $(pub static $name: Metric = Metric::new();)*
            const ALL: &[(&str, &Metric)] = &[$((stringify!($name), &$name)),*];
        };
    }
    metrics!(
        ADVANCE,
        CAMERA,
        READ_FIX,
        GROUPS,
        PLAN,
        WAIT_DOWNLOAD,
        DISK,
        DECODE,
        GEOMETRY,
        RASTER,
        RASTER_YIELD,
        SPLIT,
        SKIP_COVERED,
        BACKDROP,
        INTERRUPTED,
        BASEMAP,
        LABELS,
        POINTS,
        LOCATION,
        DRAW,
        PRESENT,
        INTERVAL,
        MEMORY_HIT,
        DISK_HIT,
        CANCEL,
        ALLOCATE,
        REUSE,
        WIDE_ALLOCATE,
        WIDE_REUSE,
        DEFER,
        TRIM
    );

    // Independent atomic reads: a worker may cross the reporting boundary.
    // Report outside drawing, never allocate or log per sample.
    pub fn report() {
        for &(name, m) in ALL {
            let count = m.count.swap(0, Relaxed);
            let us = m.micros.swap(0, Relaxed);
            let peak = m.peak.swap(0, Relaxed);
            if count > 0 {
                println!("atlas {name} count={count} total_us={us} max_us={peak}");
            }
        }
    }
}
