//! Defines the interned tag and attribute names that Ladybird's tree builder
//! reads as `ladybird_*_tag_name_*` and `ladybird_html_attribute_name_*`.
//! In Ladybird these come from C++ (LibWeb's TagNames and AttributeNames);
//! here they are statics that `names::register` fills from the same headers
//! when the browser starts. Names short enough to fit in a pointer are
//! stored inline by AK and need no static, exactly as Ladybird's own build
//! script decides.
//!
//! When building for AArch64 Linux with pre-built static FFmpeg libraries in
//! `build/ffmpeg-aarch64/out/lib`, also compiles `src/ffshim.c` (NEON YUV->BGRA
//! + H.264/AAC/swresample shim) and enables `cfg(ladybird_video)`.
use std::env;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn names(source: &str, macro_name: &str) -> Vec<(String, String)> {
    let needle = format!("{macro_name}(");
    source
        .lines()
        .filter_map(|line| {
            let rest = &line[line.find(&needle)? + needle.len()..];
            let comma = rest.find(',')?;
            let identifier = rest[..comma].trim().to_string();
            let rest = &rest[comma + 1..];
            let rest = &rest[rest.find('"')? + 1..];
            Some((identifier, rest[..rest.find('"')?].to_string()))
        })
        .collect()
}

fn configure_ffmpeg_video(manifest: &Path, out_dir: &Path) {
    println!("cargo:rustc-check-cfg=cfg(ladybird_video)");
    println!("cargo:rerun-if-changed=src/ffshim.c");

    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if arch != "aarch64" || os != "linux" {
        return;
    }

    let ff_root = manifest.join("../../../build/ffmpeg-aarch64");
    let ff_lib = ff_root.join("out/lib");
    let ff_inc = ff_root.join("out/include");
    let sysroot = ff_root.join("sysroot");
    if !ff_lib.join("libavcodec.a").exists() {
        if env::var("VIOLET_LADYBIRD_REQUIRE_VIDEO").as_deref() == Ok("1") {
            panic!(
                "VIOLET_LADYBIRD_REQUIRE_VIDEO=1 but {} is missing (populate build/ffmpeg-aarch64)",
                ff_lib.join("libavcodec.a").display()
            );
        }
        return;
    }

    let ndk_bin = env::var("ANDROID_NDK_HOME")
        .ok()
        .map(PathBuf::from)
        .and_then(|ndk| {
            let prebuilt = ndk.join("toolchains/llvm/prebuilt");
            ["darwin-arm64", "darwin-x86_64", "linux-x86_64"]
                .iter()
                .map(|host| prebuilt.join(host).join("bin"))
                .find(|d| d.join("clang").is_file())
        });
    let cc = env::var("CC_aarch64_unknown_linux_musl").unwrap_or_else(|_| {
        ndk_bin
            .as_ref()
            .map(|d| d.join("clang").display().to_string())
            .unwrap_or_else(|| "clang".to_string())
    });
    let ar = env::var("AR_aarch64_unknown_linux_musl").unwrap_or_else(|_| {
        ndk_bin
            .as_ref()
            .map(|d| d.join("llvm-ar").display().to_string())
            .unwrap_or_else(|| "llvm-ar".to_string())
    });

    let obj = out_dir.join("ffshim.o");
    let lib = out_dir.join("libffshim.a");

    let status = Command::new(&cc)
        .args([
            "--target=aarch64-linux-musl",
            "-mcpu=cortex-a53",
            "-mno-outline-atomics",
            "-fPIC",
            "-O3",
            "-funroll-loops",
            "-D_GNU_SOURCE",
        ])
        .arg(format!("--sysroot={}", sysroot.display()))
        .arg(format!("-I{}", ff_inc.display()))
        .arg("-c")
        .arg(manifest.join("src/ffshim.c"))
        .arg("-o")
        .arg(&obj)
        .status()
        .expect("failed to invoke clang for src/ffshim.c");
    assert!(status.success(), "src/ffshim.c compilation failed");

    let status = Command::new(&ar)
        .args(["rcs"])
        .arg(&lib)
        .arg(&obj)
        .status()
        .expect("failed to invoke llvm-ar for libffshim.a");
    assert!(status.success(), "llvm-ar failed for libffshim.a");

    println!("cargo:rustc-cfg=ladybird_video");
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-search=native={}", ff_lib.display());
    println!("cargo:rustc-link-lib=static=ffshim");
    println!("cargo:rustc-link-lib=static=avformat");
    println!("cargo:rustc-link-lib=static=avcodec");
    println!("cargo:rustc-link-lib=static=swresample");
    println!("cargo:rustc-link-lib=static=avutil");
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let web = manifest.join("../../../build/ladybird/Libraries/LibWeb");
    let pointer = env::var("CARGO_CFG_TARGET_POINTER_WIDTH").unwrap().parse::<usize>().unwrap() / 8;
    let lists = [
        ("HTML/TagNames.h", "__ENUMERATE_HTML_TAG", "html_tag"),
        ("HTML/AttributeNames.h", "__ENUMERATE_HTML_ATTRIBUTE", "html_attribute"),
        ("SVG/TagNames.h", "__ENUMERATE_SVG_TAG", "svg_tag"),
        ("MathML/TagNames.h", "__ENUMERATE_MATHML_TAG", "mathml_tag"),
    ];
    let mut statics = String::new();
    let mut register = String::from("pub fn register(intern: &mut dyn FnMut(&str) -> usize) {\n    unsafe {\n");
    for (header, macro_name, prefix) in lists {
        let path = web.join(header);
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e} (run tools/fetch_ladybird.py)", path.display()));
        for (identifier, name) in names(&text, macro_name) {
            if name.len() < pointer && name.is_ascii() {
                continue;
            }
            let symbol = format!("ladybird_{prefix}_name_{identifier}");
            writeln!(statics, "#[unsafe(no_mangle)]\npub static mut {symbol}: usize = 0;").unwrap();
            writeln!(register, "        {symbol} = intern({name:?});").unwrap();
        }
    }
    register.push_str("    }\n}\n");
    let out = out_dir.join("names.rs");
    fs::write(out, format!("// Generated by build.rs.\n{statics}\n{register}")).unwrap();
    let head = manifest.join("../../../build/ladybird/.git/HEAD");
    println!("cargo:rerun-if-changed={}", head.display());
    let commit = fs::read_to_string(&head).unwrap_or_default();
    println!("cargo:rustc-env=LADYBIRD_COMMIT={}", commit.trim().get(..12).unwrap_or("unknown"));
    println!("cargo:rerun-if-changed=build.rs");

    configure_ffmpeg_video(&manifest, &out_dir);
}
