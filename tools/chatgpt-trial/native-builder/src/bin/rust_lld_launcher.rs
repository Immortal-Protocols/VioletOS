//! Start the fixed packaged linker through Violet's existing musl loader.
//! The official linker is ET_EXEC and large; this keeps its pages demand-loaded.
use std::os::unix::process::CommandExt;
fn main() {
    let error = std::process::Command::new("/apps/native-tools/bin/native-ld-musl")
        .args(["--argv0", "rust-lld", "/apps/native-tools/libexec/rust-lld"])
        .args(std::env::args_os().skip(1))
        .exec();
    eprintln!("could not start packaged Rust linker: {error}");
    std::process::exit(1);
}
