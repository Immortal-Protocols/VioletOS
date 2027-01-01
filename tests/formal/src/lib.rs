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
//!
//! What the mark `// KNOWN FAILURE: CLASS: text` means. It stands on one
//! line above a Kani harness that is expected to fail (run.sh reads it),
//! and above a plain test that is `#[should_panic]`. CLASS is one of:
//! - FAULT: shipped code does something wrong that an app can reach.
//! - GAP: no rule exists today. A decision is needed, not a bug fix.
//! - LATENT: wrong in the pure module, and not reachable through its
//!   callers today.
//! - GLUE: the rule module permits it and other shipped code refuses it
//!   later, so the rule is in two places.
//! Only FAULT counts as a bug an app can reach.
//! A place where shipped code differs from Linux on purpose, and says so,
//! has no mark: its proof states what the code does and passes
//! (KNOWN-FAILURES.md, "Differences from Linux kept on purpose").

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

/// Shipped parsers of bytes an app supplies (`runtime/open`): G4 of
/// docs/open-runtime-provable.md, no panic, overflow or read out of bounds.
#[path = "../../../runtime/open/elf.rs"]
pub mod elf;
#[path = "../../../runtime/open/inflate.rs"]
pub mod inflate;
#[path = "../../../runtime/open/shm_ring.rs"]
pub mod shm_ring;
#[path = "../../../runtime/open/cmsg.rs"]
pub mod cmsg;
#[path = "../../../runtime/open/sockaddr.rs"]
pub mod sockaddr;

/// The shipped wire message and request keys (`runtime/protocol.rs`), which
/// shipped files name as `crate::protocol`.
#[path = "../../../runtime/protocol.rs"]
pub mod protocol;

/// Genuine `#[kani::proof]` symbolic verification harnesses (`cargo kani`).
#[cfg(kani)]
pub mod kani_proofs;

/// One file of harnesses per parser. A file that needs a shipped module not
/// listed above names it itself by `#[path]`.
#[cfg(kani)]
pub mod kani_elf;
#[cfg(kani)]
pub mod kani_inflate;
#[cfg(kani)]
pub mod kani_shm_ring;
#[cfg(kani)]
pub mod kani_cmsg;
#[cfg(kani)]
pub mod kani_sockaddr;
#[cfg(kani)]
pub mod kani_bundle;
#[cfg(kani)]
pub mod kani_decode;

/// Rule modules of the Open Runtime with their proofs, one file per area.
/// Each file names the shipped modules it needs by `#[path]` and holds its
/// harnesses in a `#[cfg(kani)]` module.
pub mod rules_commands;
pub mod rules_services;
pub mod rules_paths;
pub mod rules_channels;
pub mod rules_limits;
pub mod rules_states;
