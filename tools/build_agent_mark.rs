//! Render the non-interactive 22 pt status mark with Studio's ring engine.
//! From apps/, run "cargo build -p violet" for the host, then from the root
//! compile with rustc --edition 2021 -L dependency=apps/target/debug/deps
//! --extern violet=apps/target/debug/libviolet.rlib tools/build_agent_mark.rs
//! and run ./build_agent_mark. The protected band needs only this one pose.
use violet::{faceplate::ring, Canvas};

fn main() {
    let mut cv = Canvas::new(44, 44);
    let ring = ring::Ring::settled(ring::POINTS, ring::Mode::Listen, 0.);
    ring.draw(&mut cv, 11., 11., 22., 0xffff_ffff);
    let mut alpha = [0u8; 44 * 44];
    for (i, a) in alpha.iter_mut().enumerate() {
        *a = cv.get((i % 44) as i32, (i / 44) as i32) as u8;
    }
    std::fs::write("system/compositor/agent-ring.alpha", alpha).unwrap();
}
