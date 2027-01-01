# Native Audit Cargo QA evidence

HOST/EMULATOR ONLY. No phone, account, Shield or execution-policy changes.

Identity correction after this evidence was collected: **the physical SGL3 app is `nativeaudit` (no hyphen)**. The tests and hashes recorded below used this worker's private emulator ID `native-audit`. Host preparation now supports an explicit sealed `--app-id nativeaudit` variant; its package/hash must be recorded separately. No claim here describes the parent's physical variant or its subsequent AST-audit additions.

The final capless Native Audit harness was installed through the existing emulator bundle installer under `native-audit`, opened from Home, and retained both original read-only audit panels. Emulator qacnext/qarustnext were explicitly self-authored known fixtures, not phone app material. The first UI had a header overlap; it was corrected and the final UI was reopened and inspected.

`/bin/cargo` retained native-audit private ownership. A fresh private workspace compiled the fixed std binary plus offline local Rust dependency successfully in 69.587 seconds. The final harness repeated it in 56.717 seconds and **packaged the same-slot candidate on-device**, without invoking the installer or executing mutable output.

Both builds produced the same 359,048-byte ELF: SHA-256 `0494e951f992090bd367a31037124e4d7f9d62d987828059448a43fd1a2f3695`, also matching the prior installed-Cargo proof.

The final guest-generated candidate is 917,504 bytes, SHA-256 `e0dd9ae9f4f45baa748c44f39ff4c6e9f68b3079c5b34751cb530c76c8f8bfce`. It retains `main.py` as entry, ID `native-audit`, empty caps, unchanged Audit source/helpers plus exact Rust output and build receipt. Its guest path is `/data/native-audit/cargo-1798504857946039789/native-audit.vbdl`. The final receipt printed `installed:false` and `executed_mutable_output:false`.

The supplied initial harness VBDL is 458,752 bytes, SHA-256 `42a701190a7dc7a941ba348414ce55fe0439c9f00f1820294196ddd77b7cc221`, at `build/native-worker/native-audit-cargo/final-package/native-audit.vbdl`. Its `assets.json` lists all sealed files. It bundles the proven Python subprocess module locally. Seven host checks passed in 0.024 seconds; the limited phone VBDL writer matches the existing canonical packer byte for byte.

Cargo logs still report unsupported optional syscalls 330, 285 and 239, but both builds exit zero. No new compatibility or policy shim was added for these calls.

Scope boundary: this new same-slot candidate has **not** been transferred/installed/executed after its guest packaging. The parent may stop at physical build/receipt proof because phone app slots are full. Prior Cargo-generated exact ELF execution was already proven separately in the emulator. The physical owner controls the next install and account; this worker did not touch either.

Evidence: `build/native-worker/native-audit-cargo/{emulator-runtime.log,emulator-receipts.json,host-tests.log,screen.png}`, `final-package/assets.json`, `initfs-assets.json`. Instructions and fixed files are alongside this document.
