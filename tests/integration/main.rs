//! VioletOS host integration tests: the shipped component sources, built for
//! this machine and joined by in-memory fakes of the kernel and hardware
//! edges (kernel/). See README.md beside this file.
//!
//!     tests/integration/run.sh           build and run (make test-integration)
#![allow(dead_code, unused_imports, unused_macros, static_mut_refs)]
extern crate alloc;

/// The Open Runtime's `log!` (runtime/open/mod.rs writes its log page): the
/// same lines, kept per machine for the tests to read.
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {{
        $crate::kernel::serial::write(format!($($arg)*));
    }};
}

#[path = "../../runtime/protocol.rs"]
pub mod protocol;
#[path = "../../services/storage/tests/testdisk.rs"]
pub mod testdisk;
#[path = "../../services/storage/blockdev.rs"]
pub mod blockdev;
/// Storage's crate-level modules, as storage.rs's crate has them: the
/// checksum, where the data volume lies, and its own stand-in disk driver.
#[path = "../../services/storage/journal.rs"]
pub mod journal;
#[path = "../../services/storage/extent.rs"]
pub mod extent;
#[path = "../../services/storage/tests/block.rs"]
pub mod block;

pub mod storage;
/// Power's policy: wake locks and the thermal and frequency governors.
#[path = "../../services/power/policy.rs"]
pub mod power;
/// Power's suspend to RAM decisions (the handset's sleeps).
#[path = "../../services/power/suspend.rs"]
pub mod suspend;
/// The supervisor's check of full-system update manifests.
#[path = "../../system/package-manager/ota.rs"]
pub mod ota;
/// system/package-manager/verify.rs built as the image builds it (not as a
/// test), so its C entry `ota_verify` is linked here (run.sh builds it with
/// VIOLET_SYSTEM_VERSION=4).
extern crate violet_verify;

/// The air around the phone's Bluetooth controller: a fake controller and remote hosts.
pub mod bluetooth;
/// Classic Bluetooth profiles (host-tested only; not in the image).
#[path = "../../services/bluetooth/classic/mod.rs"]
pub mod classic;
pub mod display;
/// The supervisor's M4U table for the display engine (scenarios/swap.rs).
#[path = "../../system/supervisor/m4u.rs"]
pub mod m4u;
pub mod kernel;
pub mod open;
/// Radio's handset Wi-Fi station (targets/moto-g-pure) and a software access point.
pub mod radio;
pub mod world;

mod scenarios;
