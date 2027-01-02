//! The whole Open Runtime as the phone builds it, as a library for the host.
//!
//! This is the crate the image builds (runtime/open/mod.rs with
//! runtime/protocol.rs), in its AArch64 form, not a test build: its own
//! dispatch (syscall.rs), its own `Runtime`, its own log. What is not the
//! phone's is below it: the kernel's calls (sel4.c's `open_*`), the
//! endpoints (transport.c's `ipc_*`) and the memory at fixed addresses are
//! symbols the test binary supplies (glue/mod.rs), and the services it asks
//! are the shipped ones behind the links each module has for a host.
//!
//! run.sh builds it once with `--cfg runtime_host`; an x86 host also says
//! `--cfg target_arch="aarch64"`, so every host builds the same form.
#![allow(dead_code, unused_imports, unused_variables, static_mut_refs)]
extern crate alloc;
#[path = "../../../runtime/protocol.rs"]
pub mod protocol;
#[path = "../../../runtime/open/mod.rs"]
pub mod process;
pub mod companion_key {
    pub const COMPANION_KEY: [u8; 65] = [4; 65];
}
