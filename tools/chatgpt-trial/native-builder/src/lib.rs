//! Single-source native build worker. Source is compiled, never run here.
pub mod tree;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

// Match the runtime's existing 16 MiB per-file bound, allowing JSON escaping.
pub const MAX_ELF: usize = 16 << 20;
pub const MAX_REQUEST: usize = 6 * MAX_ELF + 256;
const MAX_DIAGNOSTIC: usize = 32 << 10;
const BUILD_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    C,
    Rust,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub language: Language,
    pub source: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub length: usize,
    pub sha256: String,
}

/// Trusted packaging inputs. Neither this configuration nor command flags come from chat.
#[derive(Debug)]
pub struct Tools {
    pub cc: PathBuf,
    pub rustc: PathBuf,
    pub rust_lld: PathBuf,
    pub relro_seal: PathBuf,
    pub no_unwind: PathBuf,
    pub c_include: PathBuf,
    pub tcc_include: PathBuf,
    pub rust_sysroot: PathBuf,
    pub lib: PathBuf,
    pub compatibility_header: PathBuf,
    pub violet_sdk: Option<PathBuf>,
    pub work: PathBuf,
}
impl Tools {
    /// The worker and both compilers must live in this same installed package.
    /// Core Agent launches the worker as native-tools; its compiler children keep that owner.
    pub fn installed() -> Self {
        let root = Path::new("/apps/native-tools");
        Self {
            cc: root.join("bin/tcc"),
            rustc: root.join("bin/rustc"),
            rust_lld: root.join("bin/rust-lld"),
            relro_seal: root.join("lib/relro-seal.o"),
            no_unwind: root.join("lib/no-unwind.ld"),
            c_include: root.join("include"),
            tcc_include: root.join("tcc-include"),
            rust_sysroot: root.to_owned(),
            lib: root.join("lib"),
            compatibility_header: root.join("include/violet-tcc-math.h"),
            violet_sdk: Some(PathBuf::from("/apps/violet-sdk")),
            work: PathBuf::from("/data/native-tools/build"),
        }
    }
}

pub fn read_request(mut input: impl Read) -> Result<Request, String> {
    let mut bytes = Vec::new();
    input
        .by_ref()
        .take((MAX_REQUEST + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_REQUEST {
        return Err("build request too large".into());
    }
    let request: Request =
        serde_json::from_slice(&bytes).map_err(|_| "invalid native build request")?;
    if request.source.trim().is_empty()
        || request.source.len() > MAX_ELF
        || request.source.as_bytes().contains(&0)
    {
        return Err("invalid native source".into());
    }
    Ok(request)
}

struct Workspace(PathBuf);
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn workspace(root: &Path) -> Result<Workspace, String> {
    fs::create_dir_all(root).map_err(|e| format!("create build root: {e}"))?;
    for _ in 0..4 {
        let mut entropy = [0u8; 12];
        fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut entropy))
            .map_err(|e| e.to_string())?;
        let name: String = entropy.iter().map(|b| format!("{b:02x}")).collect();
        let path = root.join(name);
        match fs::create_dir(&path) {
            Ok(()) => return Ok(Workspace(path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(format!("create workspace: {e}")),
        }
    }
    Err("could not allocate a build directory".into())
}

fn collect(mut stream: impl Read) -> Vec<u8> {
    let mut result = Vec::new();
    let mut chunk = [0u8; 4096];
    while let Ok(n) = stream.read(&mut chunk) {
        if n == 0 {
            break;
        }
        let keep = n.min(MAX_DIAGNOSTIC.saturating_sub(result.len()));
        result.extend_from_slice(&chunk[..keep]);
    }
    result
}
fn run(command: &mut Command, label: &str) -> Result<(), String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{label}: {e}"))?;
    let out = child.stdout.take().ok_or("missing compiler output")?;
    let err = child.stderr.take().ok_or("missing compiler errors")?;
    let stdout = thread::spawn(move || collect(out));
    let stderr = thread::spawn(move || collect(err));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Ok(s),
            Ok(None) => (),
            Err(e) => break Err(e.to_string()),
        }
        if started.elapsed() >= BUILD_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            break Err("build timed out".into());
        }
        thread::sleep(Duration::from_millis(50));
    };
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let _ = stdout.join();
    let errors = stderr.join().unwrap_or_default();
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!(
            "{label}: {s}\n{}",
            String::from_utf8_lossy(&errors)
        )),
        Err(e) => Err(format!("{label}: {e}")),
    }
}
fn command(program: &Path, tools: &Tools, cwd: &Path) -> Command {
    let mut c = Command::new(program);
    c.env_clear()
        .env(
            "PATH",
            tools
                .cc
                .parent()
                .unwrap_or(Path::new("/apps/native-tools/bin")),
        )
        .env("LD_LIBRARY_PATH", &tools.lib)
        .env("TMPDIR", cwd)
        .env("RUST_BACKTRACE", "0")
        .current_dir(cwd);
    c
}

fn sdk_library(root: &Path) -> Result<PathBuf, String> {
    let raw = fs::read(root.join("pins.json")).map_err(|_| "Missing Violet SDK pins.")?;
    let pins: serde_json::Value =
        serde_json::from_slice(&raw).map_err(|_| "Invalid Violet SDK pins.")?;
    if pins["schema"] != 1
        || pins["rustc"] != "1.98.0"
        || pins["target"] != "aarch64-unknown-linux-musl"
    {
        return Err("Violet SDK version differs.".into());
    }
    let mut found = None;
    for (path, digest) in pins["files"].as_object().ok_or("Missing SDK files.")? {
        if !tree::path_ok(path) || !path.starts_with("lib/") || !path.ends_with(".rlib") {
            return Err("Invalid SDK library path.".into());
        }
        let bytes = fs::read(root.join(path)).map_err(|_| "Missing SDK library.")?;
        let hash: String = ring::digest::digest(&ring::digest::SHA256, &bytes)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if digest.as_str() != Some(&hash) {
            return Err("Violet SDK library changed.".into());
        }
        if path.starts_with("lib/libviolet-") {
            if found.is_some() {
                return Err("Ambiguous Violet SDK library.".into());
            }
            found = Some(root.join(path));
        }
    }
    found.ok_or("Violet SDK library unavailable.".into())
}

pub fn compile(request: &Request, tools: &Tools) -> Result<(Receipt, Vec<u8>), String> {
    if request.source.trim().is_empty()
        || request.source.len() > MAX_ELF
        || request.source.as_bytes().contains(&0)
    {
        return Err("invalid native source".into());
    }
    let work = workspace(&tools.work)?;
    let output = work.0.join("program");
    let tree = tree::Tree::parse(&request.source, request.language)?;
    let source_root = work.0.join("source");
    fs::create_dir(&source_root).map_err(|e| e.to_string())?;
    let input = if let Some(tree) = &tree {
        tree.write(&source_root)?;
        source_root.join(&tree.entry)
    } else {
        let input = source_root.join(match request.language {
            Language::C => "main.c",
            Language::Rust => "main.rs",
        });
        fs::write(&input, &request.source).map_err(|e| format!("write source: {e}"))?;
        input
    };
    match request.language {
        Language::Rust => {
            let crt = tools
                .rust_sysroot
                .join("lib/rustlib/aarch64-unknown-linux-musl/lib/self-contained");
            let mut rust = command(&tools.rustc, tools, &work.0);
            rust.arg("--sysroot")
                .arg(&tools.rust_sysroot)
                .args([
                    "--edition=2021",
                    "--target=aarch64-unknown-linux-musl",
                    "-Cpanic=abort",
                    "-Copt-level=1",
                    "-Coverflow-checks=no",
                    "-Ccodegen-units=1",
                    "-Crelocation-model=pic",
                    "-Clink-self-contained=no",
                    "-Clinker-flavor=ld.lld",
                    "-Cstrip=symbols",
                    "-Clink-arg=--threads=1",
                ])
                .arg(format!("-Clinker={}", tools.rust_lld.display()));
            if let Some(sdk) = tools.violet_sdk.as_ref().filter(|p| p.exists()) {
                let library = sdk_library(sdk)?;
                rust.arg("--extern")
                    .arg(format!("violet={}", library.display()))
                    .arg(format!("-Ldependency={}", sdk.join("lib").display()));
            }
            // Match Violet's normal Rust static-PIE startup and RELRO sealing recipe.
            for flag in [
                "-pie",
                "--no-dynamic-linker",
                "-static",
                "-z",
                "text",
                "-z",
                "relro",
            ] {
                rust.arg(format!("-Clink-arg={flag}"));
            }
            for object in ["rcrt1.o", "crti.o", "crtbeginS.o"] {
                rust.arg(format!("-Clink-arg={}", crt.join(object).display()));
            }
            rust.arg(format!("-Clink-arg=-L{}", crt.display()))
                .arg(format!("-Clink-arg={}", tools.relro_seal.display()));
            for object in ["crtendS.o", "crtn.o"] {
                rust.arg(format!("-Clink-arg={}", crt.join(object).display()));
            }
            rust.arg(format!("-Clink-arg=-T{}", tools.no_unwind.display()))
                .arg("-Clink-arg=-lc")
                .arg("-o")
                .arg(&output)
                .arg(&input);
            run(&mut rust, "Rust build")?;
        }
        Language::C => {
            let mut cc = command(&tools.cc, tools, &work.0);
            cc.args(["-nostdinc", "-nostdlib", "-static", "-Wl,-e,_start"])
                .arg(format!("-L{}", tools.lib.display()))
                .arg(tools.lib.join("crt1.o"))
                .arg(tools.lib.join("crti.o"))
                .arg(format!("-I{}", tools.tcc_include.display()))
                .arg(format!("-I{}", tools.c_include.display()))
                .arg("-include")
                .arg(&tools.compatibility_header)
                .arg(format!("-I{}", source_root.display()))
                .arg(&input);
            if let Some(tree) = &tree {
                for p in &tree.units {
                    cc.arg(source_root.join(p));
                }
            }
            run(
                cc.arg("-lc")
                    .arg(tools.lib.join("crtn.o"))
                    .arg("-o")
                    .arg(&output),
                "native link",
            )?;
        }
    }
    let size = fs::metadata(&output).map_err(|e| e.to_string())?.len();
    if size > MAX_ELF as u64 {
        return Err("compiled program too large".into());
    }
    let program = fs::read(&output).map_err(|e| e.to_string())?;
    if program.len() < 64
        || &program[..4] != b"\x7fELF"
        || program[4] != 2
        || program[5] != 1
        || u16::from_le_bytes([program[18], program[19]]) != 183
    {
        return Err("compiler did not produce an AArch64 ELF".into());
    }
    let sha256 = ring::digest::digest(&ring::digest::SHA256, &program)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((
        Receipt {
            length: program.len(),
            sha256,
        },
        program,
    ))
}

/// Validate the worker's bounded header and exact ELF bytes before Agent stages an install.
/// The caller still owns process timeout/cancellation and user approval.
pub fn read_result(mut input: impl Read) -> Result<(Receipt, Vec<u8>), String> {
    let mut header = Vec::new();
    loop {
        let mut b = [0];
        input
            .read_exact(&mut b)
            .map_err(|_| "missing build receipt")?;
        if b[0] == b'\n' {
            break;
        }
        header.push(b[0]);
        if header.len() > 1024 {
            return Err("build receipt too large".into());
        }
    }
    let receipt: Receipt = serde_json::from_slice(&header).map_err(|_| "invalid build receipt")?;
    if receipt.length < 64 || receipt.length > MAX_ELF {
        return Err("invalid compiled program length".into());
    }
    let mut elf = vec![0; receipt.length];
    input
        .read_exact(&mut elf)
        .map_err(|_| "short compiled program")?;
    let mut extra = [0];
    if input.read(&mut extra).map_err(|e| e.to_string())? != 0 {
        return Err("unexpected build output".into());
    }
    let digest: String = ring::digest::digest(&ring::digest::SHA256, &elf)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if receipt.sha256 != digest {
        return Err("compiled program digest mismatch".into());
    }
    if &elf[..4] != b"\x7fELF"
        || elf[4] != 2
        || elf[5] != 1
        || u16::from_le_bytes([elf[18], elf[19]]) != 183
    {
        return Err("expected an AArch64 ELF".into());
    }
    Ok((receipt, elf))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_language_and_source() {
        for input in [
            br#"{"language":"shell","source":"true"}"#.as_slice(),
            br#"{"language":"c","source":"int main(void){return 0;}","flags":["-run"]}"#,
            br#"{"language":"rust","source":""}"#,
        ] {
            assert!(read_request(input).is_err());
        }
        let r =
            read_request(br#"{"language":"c","source":"int main(void){return 0;}"}"#.as_slice())
                .unwrap();
        assert!(matches!(r.language, Language::C));
        let too_big = vec![b' '; MAX_REQUEST + 1];
        assert!(read_request(too_big.as_slice()).is_err());
    }
    #[test]
    fn result_checks_receipt_and_exact_bytes() {
        let mut elf = vec![0u8; 64];
        elf[..6].copy_from_slice(b"\x7fELF\x02\x01");
        elf[18..20].copy_from_slice(&183u16.to_le_bytes());
        let digest: String = ring::digest::digest(&ring::digest::SHA256, &elf)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let mut data = serde_json::to_vec(&Receipt {
            length: elf.len(),
            sha256: digest,
        })
        .unwrap();
        data.push(b'\n');
        data.extend_from_slice(&elf);
        assert_eq!(read_result(data.as_slice()).unwrap().1, elf);
        let end = data.len();
        data[end - 1] ^= 1;
        assert!(read_result(data.as_slice()).is_err());
        data[end - 1] ^= 1;
        assert!(read_result(&data[..end - 1]).is_err());
        data.push(0);
        assert!(read_result(data.as_slice()).is_err());
    }
    /// Manual host proof with the real cross compiler fixtures. It runs no target executable.
    #[test]
    #[ignore]
    fn compiles_real_c_and_rust_and_cleans_failed_builds() {
        let fixture = PathBuf::from(
            std::env::var_os("VIOLET_NATIVE_FIXTURE")
                .expect("set VIOLET_NATIVE_FIXTURE to VioletPhoneGitProbe/build/lab"),
        );
        let rust = PathBuf::from(
            std::env::var_os("VIOLET_HOST_RUST_SYSROOT").expect("set VIOLET_HOST_RUST_SYSROOT"),
        );
        let sysroot = fixture
            .join("../open-toolchain/aarch64/sysroot")
            .canonicalize()
            .unwrap();
        let work = std::env::temp_dir().join(format!("violet-native-host-{}", std::process::id()));
        let _ = fs::remove_dir_all(&work);
        let tools = Tools {
            cc: fixture.join("hostcc/arm64-tcc"),
            rustc: rust.join("bin/rustc"),
            rust_lld: std::env::var_os("VIOLET_HOST_RUST_LLD")
                .map(PathBuf::from)
                .unwrap_or_else(|| rust.join("lib/rustlib/aarch64-apple-darwin/bin/rust-lld")),
            relro_seal: fixture.join("../open-toolchain/aarch64/relro-seal.o"),
            no_unwind: Path::new(env!("CARGO_MANIFEST_DIR")).join("abort-link.ld"),
            tcc_include: fixture.join("hostcc/include"),
            c_include: sysroot.join("include"),
            rust_sysroot: rust,
            lib: sysroot.join("lib"),
            compatibility_header: Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../compiler-probes/tcc-math.h"),
            violet_sdk: std::env::var_os("VIOLET_HOST_VIOLET_SDK").map(PathBuf::from),
            work: work.clone(),
        };
        let file = |path: &str, bytes: &[u8]| tree::File {
            path: path.into(),
            hex: bytes.iter().map(|b| format!("{b:02x}")).collect(),
        };
        let ctree = tree::Tree {
            units: vec!["src/value.c".into()],
            origin: None,
            entry: "src/main.c".into(),
            files: vec![
                file(
                    "src/main.c",
                    b"#include \"value.h\"\nint main(void){return value()!=42;}",
                ),
                file("src/value.h", b"int value(void);"),
                file("src/value.c", b"int value(void){return 42;}"),
            ],
        };
        let rtree = tree::Tree {units:vec![],origin:None,entry:"src/main.rs".into(),files:vec![
            file("src/main.rs", b"mod game; fn main(){assert_eq!(game::value(),42);assert_eq!(include_bytes!(\"../assets/pixel.bin\"), &[0,128,255]);}"),
            file("src/game.rs", b"pub fn value()->u32{42}"),file("assets/pixel.bin", &[0,128,255])
        ]};
        let mut samples = vec![
            Request {
                language: Language::C,
                source: ctree.encode(Language::C).unwrap(),
            },
            Request {
                language: Language::Rust,
                source: rtree.encode(Language::Rust).unwrap(),
            },
            Request {
                language: Language::C,
                source: "int main(void){return __builtin_sqrtf(1369.0f);}".into(),
            },
            Request {
                language: Language::Rust,
                source: fs::read_to_string(fixture.join("gates.rs")).unwrap(),
            },
            Request {
                language: Language::Rust,
                source: include_str!("../manual/bounds.rs").into(),
            },
            Request {
                language: Language::Rust,
                source: include_str!("../manual/std_io_thread.rs").into(),
            },
        ];
        if let Some(path) = std::env::var_os("VIOLET_GAME_FIXTURE") {
            let source = fs::read_to_string(path).unwrap();
            samples.push(Request {
                language: Language::Rust,
                source,
            });
        }
        if let Some(path) = std::env::var_os("VIOLET_C_GAME_TREE") {
            samples.push(Request {
                language: Language::C,
                source: fs::read_to_string(path).unwrap(),
            });
        }
        for (index, request) in samples.into_iter().enumerate() {
            let (receipt, elf) = compile(&request, &tools).unwrap();
            assert_eq!(receipt.length, elf.len());
            if let Some(root) = std::env::var_os("VIOLET_NATIVE_ARTIFACTS") {
                let p = Path::new(&root);
                fs::create_dir_all(p).unwrap();
                fs::write(p.join(format!("sample-{index}.elf")), &elf).unwrap();
                fs::write(
                    p.join(format!("sample-{index}.json")),
                    serde_json::to_vec(&request).unwrap(),
                )
                .unwrap();
            }

            println!(
                "{:?}: {} bytes {}",
                request.language, receipt.length, receipt.sha256
            );
            let mut wire = serde_json::to_vec(&receipt).unwrap();
            wire.push(b'\n');
            wire.extend_from_slice(&elf);
            assert_eq!(read_result(wire.as_slice()).unwrap().1, elf);
            assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
        }
        let broken = Request {
            language: Language::C,
            source: "this is not a C program".into(),
        };
        let err = compile(&broken, &tools).unwrap_err();
        assert!(err.contains("native link"));
        assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
        let broken_rust = Request {
            language: Language::Rust,
            source: "fn main( {}".into(),
        };
        assert!(compile(&broken_rust, &tools)
            .unwrap_err()
            .contains("Rust build"));
        assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
        let failed_link = Request {
            language: Language::Rust,
            source:
                "extern \"C\" {fn missing_link_symbol();} fn main(){unsafe{missing_link_symbol();}}"
                    .into(),
        };
        assert!(compile(&failed_link, &tools)
            .unwrap_err()
            .contains("undefined symbol: missing_link_symbol"));
        assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
        let mut missing_sysroot = Tools {
            rust_sysroot: work.join("missing-sysroot"),
            ..tools
        };
        let minimal_std = Request {
            language: Language::Rust,
            source: "fn main() {}".into(),
        };
        let missing = compile(&minimal_std, &missing_sysroot).unwrap_err();
        assert!(missing.contains("can't find crate for `std`"), "{missing}");
        assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
        missing_sysroot.rust_sysroot =
            PathBuf::from(std::env::var("VIOLET_HOST_RUST_SYSROOT").unwrap());
        compile(&minimal_std, &missing_sysroot).unwrap();
        assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
        fs::remove_dir(&work).unwrap();
    }
}
