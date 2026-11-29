//! Classic (BR/EDR) profiles, host-tested only: L2CAP signalling, AVDTP and
//! A2DP with SBC, RFCOMM and HFP's service level connection. Not built into
//! the Open Runtime: the multiplexer (runtime/open/hcimux.rs) carries no
//! BR/EDR links yet, and the phone's audio path to the controller is not set
//! up (services/bluetooth/README.md says what blocks each on the handset).
pub mod avdtp;
pub mod hfp;
pub mod l2cap;
pub mod rfcomm;
pub mod sbc;
