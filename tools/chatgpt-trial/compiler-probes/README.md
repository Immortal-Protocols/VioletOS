# Compilation inside VioletOS

These are manual feasibility probes for the isolated direct-phone branch. They add no CI jobs or emulator test targets.

The native compiler executables are prepared on the Mac, then installed in VioletOS bundles. The source programs under test are created and compiled **inside the guest**. The Mac does not compile those programs. Generated ELF bytes are exported through the test log, checked against their guest SHA-256, packaged as VBDL and installed through the normal verified installer. `/data` remains non-executable.

- `python_control.py` compiles new Python source, executes its code object, checks the result and verifies syntax-error handling.
- `c_compile.py` runs a native AArch64 TinyCC compiler, compiles C source against the existing musl library and exports its resulting ELF.
- `rust_compile.py` runs the official native AArch64 Linux-musl Rust compiler, compiles a `no_std` program, and links it with the native TinyCC linker. It exports an ELF only after both steps succeed.

The programs use the explicit paths in their probe bundles. The C package is `ctest`, TinyCC is in `cprobe`, and the Rust compiler package is `rprobe`, while its small launcher is `rnext2`. Source and build outputs use each app's `/data` prefix. `ctest` needs musl's `libc.a` under its `lib` directory. `rprobe` needs the matching Rust `core` and `compiler_builtins` libraries and metadata under `lib/rustlib/aarch64-unknown-linux-musl/lib`.

TinyCC is pinned to `ec246b34fea6d0ff5851f954194a9cfa392067ce` from [its development mirror](https://github.com/TinyCC/tinycc). It was cross-built for AArch64 Linux-musl with JIT/backtrace support unused. Its build helper `c2str.exe` must be compiled for the Mac, while `tcc` must be compiled for the guest. LLVM's `llvm-ar` is used for target archives.

The official [Rust 1.98.0 manifest](https://static.rust-lang.org/dist/channel-rust-1.98.0.toml) supplied these native packages, whose complete archives were checked before extraction.

| Package | SHA-256 |
| --- | --- |
| `rustc-1.98.0-aarch64-unknown-linux-musl.tar.xz` | `97ecfb023dd7dd5ce1cfa0d2d3c32b725f48bc1301c1be5b1dde80f6d8c5d00c` |
| `rust-std-1.98.0-aarch64-unknown-linux-musl.tar.xz` | `36f82e96e86ec8a02d0a0a66574f4b7be086771cec41bb8e9d40ba5cbd64c93a` |

The Rust probe copies its compiler driver and strips only debug information. It includes the existing guest musl loader as `libc.so` and the `libgcc_s.so.1` file from the verified sign-in browser bundle. The compiler and library code are otherwise unchanged.

## Current results

Python source compilation and execution passed on Violet CPython 3.12.16, returning 55 and rejecting invalid syntax.

TinyCC 0.9.28rc ran as an AArch64 Linux executable. It compiled C source into a 1,167-byte AArch64 ELF with SHA-256 `3645c2e92121240bb43fa5e66bedd0eb0176b46757a44f8043e029f8c76a71c7`. After normal bundle installation, Violet launched that exact ELF and recorded exit status 37, matching the program's computed result.

The first TinyCC input used an inline `svc` mnemonic that its ARM64 assembler does not implement. The successful input uses musl's ordinary `_exit` routine. Direct execution from `/data` was denied as expected. No runtime policy was changed.

Native `rustc --version` succeeded. The first compile correctly failed because rustc attempted to create `/data/rmeta...`, outside the app-owned data namespace. The retry places source and outputs inside `/data/rnext2/`, so temporary compiler files remain under the existing boundary without changing permissions. The retry compiled and linked a `no_std` Rust program into an AArch64 ELF. The final 1,211-byte artifact has SHA-256 `91ee49b4a98fdc60d215df5e8cab5146ffe0ea214e5d7d97d90fc0db61e7c2e1`. After ordinary VBDL installation, Violet launched the exact guest-produced artifact, printed `RUST-GUEST-EXECUTION-OK`, and exited with the expected status 37. The initial bare-thread-exit test returned status 0 because Violet currently discards its status; the final probe uses ordinary process exit (`exit_group`). No runtime code was changed. These small probes do not establish Cargo builds, use of the full Rust standard library, large game builds, platform SDK parity or physical handset performance. They also do not implement a phone-native build service; bundle assembly and installation of the guest-produced artifacts are still driven by the Mac test harness.

## Evidence

`results.json` records the checked artifacts. `evidence.log` contains the relevant guest log lines, including the failed initial attempts. The complete private emulator log and generated result bundles remain in `build/compiler-probes/`; no compiler binaries, user credentials or generated apps are committed.

The private emulator used the current branch's AArch64 image with 1.5 GiB of memory and a separate fresh disk. The native compiler tools were installed as ordinary bundles. The source under test was written by the Python launchers inside Violet. ELF output was exported via base64 log records, reassembled without compilation, and checked against its guest-computed SHA-256 before packaging. Final app launch used the existing developer VSHM transport; C was also launched from its Home tile.

## Checking a C game against the phone toolchain

Run `./check-game.sh /path/to/arm64-tcc /path/to/tcc/include /path/to/musl-sysroot /path/to/game/phone.c /tmp/game.elf` for a reference build. Supply the same TinyCC revision and musl files used on the handset. The input must be a single translation unit. The output is a static AArch64 executable.

Arrakis v1.0.0 (a56b68a1c2152aed5383ead8b9386f2c2b508e1f) calls two compiler intrinsics. Without prototypes, TinyCC assumes the wrong return type and then fails at link time. Pass `-include /path/to/tcc-math.h` to the phone compiler with the musl headers on its include path. The header maps those two operations to musl's single-precision functions with their proper declarations. It has no effect on non-TinyCC builds. This probe does not change game source or require the game to include a Violet header.

On the physical Moto G Play 2024, TinyCC built the unchanged release twice across a temporary reboot. The 781,147-byte executables matched the host cross-compiler output byte for byte. Only the separate gameplay build redirected the save path to QA storage. It also matched its reference and launched from Home into gameplay.
