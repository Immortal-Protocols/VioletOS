//! The Bluetooth LE host (README.md). runtime/open/bluetooth.rs builds it
//! into the Open Runtime; tests/integration builds it for the Mac.
pub mod crypto;
pub mod gatt;
pub mod hid;
pub mod host;
pub mod smp;
pub mod text;
