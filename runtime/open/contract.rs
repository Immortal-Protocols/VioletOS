//! The badge contract for a service to check its callers by: services.rs,
//! with the files it reads the operation numbers from, as a service includes
//! it (`#[path = "../../runtime/open/contract.rs"] mod contract;`). It names
//! its neighbours through `super::`, so this module stands where
//! runtime/open/mod.rs stands on the phone, as tests/formal's does.
//! Nothing here keeps state or calls the kernel.
#![allow(dead_code, unused_imports)]

#[path = "errno.rs"]
pub mod errno;
#[path = "vma.rs"]
pub mod vma;

#[path = "."]
pub mod policy {
    #[path = "../../system/sentinel/common.rs"]
    pub mod wire;
}

#[path = "."]
pub mod gpu {
    #[path = "../../services/gpu/proto.rs"]
    pub mod proto;
}

#[path = "."]
pub mod memory {
    pub use super::vma::{self, Layout, Vma};
    pub use crate::protocol::Message;
    #[path = "../../system/procmgr/proto.rs"]
    pub mod proto;
}

#[path = "services.rs"]
pub mod services;

pub use services::{gate, Service, Tier};
