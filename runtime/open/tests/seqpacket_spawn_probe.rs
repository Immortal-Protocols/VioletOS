//! Fixed emulator reproduction of Cargo's compilation subprocess setup.
use std::{os::unix::process::CommandExt, process::Command};
fn command() -> Command {
    let mut c = Command::new("/apps/native-tools/bin/rustc");
    c.args(["--version"])
        .env_clear()
        .env("LD_LIBRARY_PATH", "/apps/native-tools/lib");
    c
}
fn main() {
    let plain = command().output().expect("ordinary compiler spawn");
    assert!(plain.status.success());
    println!("CARGO-SPAWN-PLAIN-PASS");
    let mut before_exec = command();
    unsafe {
        before_exec.pre_exec(|| Ok(()));
    }
    let pre_exec_result = before_exec
        .output()
        .expect("empty pre_exec must spawn normally");
    assert!(pre_exec_result.status.success());
    println!("CARGO-SPAWN-PREEXEC-PASS");
    extern "C" {
        fn socketpair(domain: i32, kind: i32, protocol: i32, fds: *mut i32) -> i32;
        fn close(fd: i32) -> i32;
    }
    for kind in [1, 5] {
        let mut fds = [-1i32; 2];
        let rc = unsafe { socketpair(1, kind, 0, fds.as_mut_ptr()) };
        assert_eq!(rc, 0, "supported socketpair kind {kind}");
        if rc == 0 {
            unsafe {
                close(fds[0]);
                close(fds[1]);
            }
            println!("CARGO-SOCKETPAIR {kind} OK");
        } else {
            println!(
                "CARGO-SOCKETPAIR {kind} ERROR {:?}",
                std::io::Error::last_os_error().raw_os_error()
            );
        }
    }
}
