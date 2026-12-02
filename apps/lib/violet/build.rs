use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(violet_mac_host)");
    println!("cargo:rerun-if-env-changed=VIOLET_MAC_HOST");
    println!("cargo:rerun-if-changed=src/mac_shim.c");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let mac_host = env::var("VIOLET_MAC_HOST").ok().as_deref() == Some("1");
    if target_os != "macos" || !mac_host {
        return;
    }

    println!("cargo:rustc-cfg=violet_mac_host");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let dylib_out = out_dir.join("libviolet_host_shim.dylib");
    let cc = env::var("CC").unwrap_or_else(|_| "clang".to_string());

    let status = Command::new(&cc)
        .args([
            "-shared",
            "-fPIC",
            "-O2",
            "-Wall",
            "-Wextra",
            "-framework",
            "AudioToolbox",
            "-framework",
            "CoreFoundation",
            "-install_name",
            "@rpath/libviolet_host_shim.dylib",
            "src/mac_shim.c",
            "-o",
        ])
        .arg(&dylib_out)
        .status()
        .expect("failed to run clang for mac_shim.c");
    assert!(status.success(), "mac_shim.c build failed");

    // Copy beside target profile directory (target/<profile>/libviolet_host_shim.dylib)
    // so `@executable_path` resolves automatically for binaries built in this target dir.
    for anc in out_dir.ancestors() {
        if anc.file_name().and_then(|n| n.to_str()) == Some("build") {
            if let Some(profile_dir) = anc.parent() {
                let _ = std::fs::copy(&dylib_out, profile_dir.join("libviolet_host_shim.dylib"));
            }
            break;
        }
    }

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=dylib=violet_host_shim");
}
