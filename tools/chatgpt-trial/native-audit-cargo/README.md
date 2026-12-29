# Native Audit offline Cargo QA

This is a capless, disposable QA update to the **existing Audit ID**, defaulting to `native-audit` for the private emulator. It preserves the original read-only `/apps/qacnext` and `/apps/qarustnext` program/source hash audit, including the C matching-prefix diagnostic. It adds **Build offline Cargo** and **Run installed proof** buttons. It never installs anything, executes `/data` output, opens a shell, uses the network, or changes the signed-in Agent or another project.

**Physical identity correction:** the actual existing SGL3 app ID is **`nativeaudit`**, without the hyphen. The default `native-audit` spelling and paths below describe this worker's private emulator only. For the physical same-slot replacement, explicitly prepare with `--app-id nativeaudit`; this seals `APP_ID='nativeaudit'`, `/data/nativeaudit`, `/apps/nativeaudit`, candidate filename `nativeaudit.vbdl`, and candidate receipt target `nativeaudit`. It never changes the read-only audit targets qacnext/qarustnext. The option is host-only, accepts at most 12 lowercase letters with single internal hyphens, and supplies no runtime/model path option. Always install under the exact ID in `assets.json`. Preparing another ID into an existing staging directory is refused.

The build is the previously proven self-authored `cargo-local-probe` fixture: a normal std binary depending on a local `probe-math` library. Cargo runs `build --offline --release`, with an empty private Cargo home and fixed linker/sysroot flags. Each attempt writes a new `/data/native-audit/cargo-TIMESTAMP/` tree, file-backed stdout/stderr, and `receipt.json`. After success it also writes a **phone-packaged `native-audit.vbdl` candidate**, retaining the installed Audit entrypoint/modules and adding the exact Rust output as `cargo-proof` and its original receipt. The final receipt records candidate length/hash, same app ID and empty capabilities. Nothing is installed automatically. It preserves failed attempts. No model-facing API is added. Build scripts/proc macros and third-party crates are outside this test.

## Exact tools

Use the existing, unchanged `/apps/native-tools` package. Required files include its `bin/rustc`, fixed `bin/rust-lld` launcher, full Rust std sysroot (including `.rmeta`), `lib/relro-seal.o`, `lib/no-unwind.ld`, `libgcc_s.so.1` and musl library files. `/lib/ld-musl-aarch64.so.1` must already be in the QA image. Cargo uses `LD_LIBRARY_PATH=/apps/native-tools/lib`; do not copy another tool package or consume another app slot.

The verified official Cargo distribution is:

* URL: `https://static.rust-lang.org/dist/2026-08-20/cargo-1.98.0-aarch64-unknown-linux-musl.tar.gz`
* Archive SHA-256: `e3ae80cf22b65ec80e4879f6f1f4e29c15d5658f418882fbc2d4c08c0c140c51`
* Original binary: 46,409,904 bytes; SHA-256 `53d8d04a30a447253d9089ef803cafe84ee9070b5cfd2e349706b9f75291574e`.
* Tested strip-all copy: **32,513,520 bytes**, SHA-256 **`20f417f4cd545542210a46048ac6b7f861cc8bf0bc093f4bcb66976f3f1ce3b4`**.
* Local file: `build/native-worker/multifile/cargo-small` in VioletPhoneNativeWorker.
* Version: `cargo 1.98.0 (797e8a9bc 2026-08-05)`.

The QA image must contain this binary read-only at **`/bin/cargo`**. `audit_config.py` is the sealed, build-time configuration (default `/bin/cargo`); it is not a user/model command-path setting. Cargo needs the SOCK_SEQPACKET fix imported by the parent as `d06d692f`. No Shield or executable-data policy change is needed. `stage_initfs.py` verifies both archive and binary hashes and prepares Cargo plus the official MIT/Apache/third-party notices, without modifying OS sources:

```sh
python3 tools/chatgpt-trial/native-audit-cargo/stage_initfs.py --out build/native-worker/native-audit-cargo/initfs-extra
```

The prepared tree contains `bin/cargo` and `etc/licenses/cargo/*`. Merge those four files into the owner's existing private initfs extras or `files` map, preserving everything else. Use a fresh output directory for another staging attempt.

## Minimal private initfs hook

Do this only in the owner's marked, nonrelease bench image build, before the normal `release_gate(files, ...)` and CPIO serialization in `tools/build_initfs.py`. Do not replace `VIOLET_INITFS_EXTRA`, since it may already supply Python. The equivalent prepared-tree merge is also acceptable if the existing extras are preserved.

```python
# QA-only local hook; do not add this to a release build.
cargo = Path('/absolute/path/to/VioletPhoneNativeWorker/build/native-worker/multifile/cargo-small').read_bytes()
assert hashlib.sha256(cargo).hexdigest() == '20f417f4cd545542210a46048ac6b7f861cc8bf0bc093f4bcb66976f3f1ce3b4'
files['bin/cargo'] = (cargo, 0o100755)
```

Keep the ordinary ELF release checks and initfs mapping budget. The private emulator image measured 86,784,248 bytes with Cargo and tiny read-only audit fixtures, below its existing 96 MiB window. Verify the actual phone image's size; do not assume its budget from this measurement. Cargo adds about 31 MiB to initfs, not a new app. The native-tools bundle is unchanged. The shim supplies no new command dispatcher or capability.

## Harness packaging and physical QA handoff

From this isolated checkout:

```sh
python3 -m unittest discover -s tools/chatgpt-trial/native-audit-cargo -v
python3 tools/chatgpt-trial/native-audit-cargo/prepare.py --out build/native-worker/native-audit-cargo/host-package
```

For **actual SGL3**, use a fresh directory and its existing ID instead:

```sh
python3 tools/chatgpt-trial/native-audit-cargo/prepare.py --app-id nativeaudit --out build/native-worker/native-audit-cargo/sgl3-package
```

The resulting file is `sgl3-package/nativeaudit.vbdl`, same ID `nativeaudit` in `assets.json`, no extra slot. All paths in the sealed config and guest candidate receipt derive from that ID. Pass the same `--app-id nativeaudit` when preparing a host fallback proof package for SGL3.

Use a fresh `--out` directory on subsequent prepares. Staging copies the proven `build/native-worker/std/package/subprocess.py` (SHA-256 `85d29b2bf0249f5436838298c9a60ee93508b1102e9ac43b001f8a7e7ae8f375`) into the app, because Python's normal shipped stdlib excludes it. This is the only extra Python module. The resulting VBDL is made by the existing `tools/vbundle.py`, entry `main.py`, manifest `caps:\n`.

The phone owner uses the **existing installer** to update the exact existing Audit ID (`nativeaudit` on SGL3; `native-audit` only in this emulator), title Native Audit, in its same slot. Do not install under another ID, overwrite qacnext/qarustnext/native-tools, or change signed-in chat. Open Native Audit, verify both audits still display, then press **Build offline Cargo** once. A successful receipt is a useful physical proof even with no final installation. The build runs on the phone; host preparing this initial harness and bench tools is setup, not on-device compiler work.

The runtime must preserve `/bin/cargo` caller ownership as `native-audit`, allowing only its own `/data/native-audit` workspace. A permission failure is evidence to investigate; do not switch workspace ownership or grant broad permissions to hide it.

Optional final execution uses the phone-generated candidate in a normal **same-ID installer update**, retaining the Python Audit entrypoint. The owner transfers the exact candidate bytes through the existing installer and checks the candidate hash recorded in `receipt.json`. This is phone compilation and packaging; host transfer supplies no compiler or packager. Press **Run installed proof** after that update. It verifies the installed hash against the embedded successful receipt, executes only `/apps/native-audit/cargo-proof`, and expects `CARGO-LOCAL-DEP-PASS 42`.

If a host reconstruction is useful for diagnosis, have the owner copy the exact generated output and its receipt to a host directory as `cargo-local-probe` and `receipt.json`, then:

```sh
python3 tools/chatgpt-trial/native-audit-cargo/prepare.py --out build/native-worker/native-audit-cargo/proof-package --proof /path/to/exact-phone-proof
```

`prepare.py` checks the output hash, adds it as read-only `cargo-proof` and its original receipt as `cargo-proof.json`, and otherwise retains the same Audit files. That fallback candidate is **host-packaged** from phone-built bytes; do not describe it as phone packaging. Neither route promotes a mutable build script or proc macro. Both update the same slot. If ordinary private-file transfer or same-ID installation is unavailable, stop at the build/receipt proof rather than adding privileges.

## Evidence boundaries

Host tests cover original audit fields/no writes, fixed fixture, compiler failure then fresh successful recovery, actionable missing tool asset, mismatched Cargo hash refusing execution, same-slot capless bundle preparation, and byte identity of the limited on-phone candidate writer against the existing `tools/vbundle.py`. The original Cargo fixture previously compiled, linked and launched from a normal installed bundle in the private emulator. Physical execution of **this new harness and `/bin/cargo` placement** belongs to the phone owner; do not claim it from a host test.
