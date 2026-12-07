//! Formal verification crate importing VioletOS's **actual shipped** pure-Rust
//! enforcement modules directly via `#[path = "..."]` (no copied/toy models).
//!
//! Targets verified:
//! 1. `system/compositor/scene.rs` — Trusted UI band, cover/lock-screen, and
//!    touch-routing confidentiality invariants.
//! 2. `system/procmgr/frames.rs` — Frame-ledger ownership partitioning,
//!    SHARED/SEALED isolation, refcount bounds, and accounting invariants.
//! 3. `runtime/open/vma.rs` — W^X hardware backstop and VMA transition rules
//!    enforced by `system/procmgr/procmgr.rs`.
//!
//! Run:
//! - Deterministic exhaustive proofs & state-space model checks (plain Cargo):
//!   `cargo test --manifest-path tests/formal/Cargo.toml`
//! - Symbolic bounded model checking (when Kani is installed):
//!   `cargo kani --manifest-path tests/formal/Cargo.toml`

#![allow(dead_code)]

extern crate alloc;

/// Actual shipped compositor scene rules (`system/compositor/scene.rs`).
#[path = "../../../system/compositor/scene.rs"]
pub mod scene;

/// Actual shipped process manager frame ledger (`system/procmgr/frames.rs`).
#[path = "../../../system/procmgr/frames.rs"]
pub mod frames;

/// Actual shipped W^X / VMA policy used by `system/procmgr/procmgr.rs` (`runtime/open/vma.rs`).
#[path = "../../../runtime/open/vma.rs"]
pub mod vma;

/// Genuine `#[kani::proof]` symbolic verification harnesses (`cargo kani`).
#[cfg(kani)]
pub mod kani_proofs;
