//! The error numbers the shipped modules name: runtime/open/errno.rs, built
//! unchanged, and five the phone defines beside their one use. The rest of
//! runtime/open/syscall.rs is not host-buildable: see mod.rs here.
pub use super::errno::*;
pub const EROFS: i32 = -30;
pub const EADDRINUSE: i32 = -98;
pub const ENETUNREACH: i32 = -101;
pub const ECONNREFUSED: i32 = -111;
pub const EHOSTUNREACH: i32 = -113;

pub const O_RDONLY: u32 = 0;
pub const O_WRONLY: u32 = 1;
pub const O_RDWR: u32 = 2;
pub const O_CREAT: u32 = 0o100;
pub const O_TRUNC: u32 = 0o1000;
pub const O_NONBLOCK: u32 = 0o4000;
pub const AT_FDCWD: i32 = -100;
