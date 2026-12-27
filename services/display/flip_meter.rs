//! Private Fogona diagnostics. Only count hardware-confirmed VIG0 retirements.
//! This is display-controller timing, not the time photons reach the glass.
#[derive(Default)]
pub struct FlipMeter {
    previous: Option<u32>,
    last_ticks: Option<u32>,
    // wrapping cumulative counters, suitable for deltas between USB reads
    pub words: [u32; 14],
}

impl FlipMeter {
    pub fn observe(
        &mut self,
        frame: u32,
        now: u32,
        waited_ticks: u32,
        ticks_per_ms: u32,
        irq: bool,
    ) {
        let previous = self.previous.replace(frame);
        let w = &mut self.words;
        w[0] = frame;
        w[1] = w[1].wrapping_add(1);
        w[2] = w[2].wrapping_add(irq as u32);
        if let Some(prev) = previous {
            let gap = frame.wrapping_sub(prev);
            // Zero means the hardware count did not advance. Idle stretches
            // and counter resets must not turn into thousands of missed frames.
            let bin = match gap {
                1 => 3,
                2 => 4,
                3..=8 => 5,
                _ => 6,
            };
            w[bin] = w[bin].wrapping_add(1);
            if (1..=8).contains(&gap) {
                w[7] = w[7].wrapping_add(gap - 1);
            }
        }
        // Retirement IRQ and the panel frame-counter rollover need not
        // coincide. Measure host-observed cadence independently of that count.
        if let Some(last) = self.last_ticks.replace(now) {
            if ticks_per_ms != 0 {
                let elapsed = now.wrapping_sub(last);
                let bin = match elapsed / ticks_per_ms {
                    0..=7 => 10, // less than half a refresh
                    8..=24 => 11,
                    25..=41 => 12,
                    _ => 13,
                };
                w[bin] = w[bin].wrapping_add(1);
            }
        }
        if ticks_per_ms != 0 && waited_ticks / ticks_per_ms < 100 {
            let us = u64::from(waited_ticks) * 1000 / u64::from(ticks_per_ms);
            w[8] = w[8].wrapping_add(us as u32);
            w[9] = w[9].wrapping_add(1);
        }
    }
}
