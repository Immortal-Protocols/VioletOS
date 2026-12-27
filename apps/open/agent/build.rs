use std::{env, path::PathBuf, process::Command};

fn main() {
    if env::var_os("CARGO_FEATURE_SPEAKER_AEC").is_none() {
        return;
    }
    assert_eq!(
        env::var("TARGET").unwrap(),
        "aarch64-unknown-linux-musl",
        "speaker-aec is supported only by the AArch64 Fogona agent"
    );
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let tool = root.join("tools/build_speexdsp.py");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", tool.display());
    println!("cargo:rerun-if-changed={}", root.join("tools/violet_toolchain.py").display());
    println!("cargo:rerun-if-changed={}", root.join("apps/open/agent/vendor/speexdsp").display());
    for key in ["VIOLET_HOST_PYTHON", "VIOLET_TOOLCHAIN_DIR", "ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    let python = env::var_os("VIOLET_HOST_PYTHON").unwrap_or_else(|| "python3".into());
    let result = Command::new(python)
        .arg(&tool)
        .arg("--out-dir")
        .arg(&out)
        .output()
        .expect("speaker-aec needs Python 3 to run tools/build_speexdsp.py");
    assert!(result.status.success(), "SpeexDSP build failed:\n{}\n{}",
        String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
    eprint!("{}", String::from_utf8_lossy(&result.stderr));
    println!("cargo:rustc-link-search=native={}", out.display());
}
