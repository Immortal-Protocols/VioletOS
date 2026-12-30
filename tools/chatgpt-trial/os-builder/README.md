# Narrow standalone OS trial builder

The first signed-in phone operation changes Home's `etc/whats-new.json` note in a pinned Fogona image. Agent performs archive decoding, exact-file preservation, compression, FGINITFS/FGIMAGE1 hashes, boot-v4 packing, split-file readback and P256 VOT1 owner signing **on the phone**. This is **image assembly**, not kernel/service source compilation. The input kit was built/provisioned by the development host or factory. It contains no account, app data or signing key.

`os_build_api` explains the boundary; `prepare_os_note(message)` produces a diff/hash/key-fingerprint review with a **Try OS change** card. Preparation never invokes the updater. Cancel drops only that prepared private artifact. A Try tap passes local chunks through the existing `OsInstall` state machine: the normal trusted owner-key/try prompt must be answered on the phone before the inactive slot is written. Signature/version/readback/boot gates are unchanged. The adapter never chooses a slot, reboots, Keeps or Goes Back automatically. Existing Settings controls own those steps. `read_os_build` reads public running source/decoded-files digest/note/state; `show_os_note` requests approval to open Home's existing release-note screen without changing a setting in shared data or bumping security version. Notes at the same security version may not appear automatically.

## Immutable input interface

- Sealed capless package ID `os-inputs`, inert `main.py` entry; files `template.bin`, `initfs.vgz`, `pins.json`.
- Read-only OS file `/etc/violet-os-inputs.sha256` contains SHA256 of the exact pins.json bytes. A changed/missing anchor or mismatched input is rejected before creating a key/artifact. The model cannot choose paths, flags, keys, templates or slots.
- Pins schema1: target `fogona`, clean source commit, kernel and initfs SHA256, base boot hash and security version. The staging helper verifies the recorded archive commit matches the supplied source.
- Base is built before inserting the immutable anchor. The qualified path uses the existing embedded-initfs reader and a factory-reserved zero-filled span; the external-ramdisk prototype failed temporary handset boot qualification and remains experimental. This breaks a circular image-hash dependency. The phone result carries that same built-in anchor forward and changes only the note relative to that anchored baseline. Base archive entries remain byte-identical; kernel/services/trust keys/security version stay fixed. The tool package persists separately in shared appstore, rather than recursively embedding itself.
- Bounds: kernel32MiB, VGZ1 compressed/reserved initfs32MiB, decoded archive64MiB,4096 archive entries, final image below the existing Fogona96MiB-minus4KiB bound. Split output files are8MiB. Existing older real kit measured4,036,724-byte kernel,16,048,090-byte compressed initfs and35,138,764-byte expanded base; a new current-source kit must be measured independently.
- The private owner key is created with Ring's standard P256 implementation, saved mode0600 in Agent's existing protected namespace, reused thereafter and never exposed to model tools, packages or receipts. An invalid existing key is refused, never replaced. These are owner key-ID3 manifests with per-manifest physical approval, not production signatures or fixed key enrollment.

Stage a **new output directory**, from a clean, recorded base revision:

```
python3 tools/chatgpt-trial/os-builder/stage_inputs.py \
  --boot /absolute/base/boot.img --initfs /absolute/base/initfs.cpio \
  --source FULL_COMMIT --out build/os-builder/new-inputs
```

The helper writes `os-inputs.vbdl`, a manifest/hash receipt and `initfs-extra/etc/violet-os-inputs.sha256`. Merge that one anchor into existing initfs extras, preserving Python and other current files, for the final normal baseline build. Provision the sealed input package with the existing installer. Do not build the kit from a base already containing the anchor. Do not substitute an older Agent base merely to make a test pass.

## Physical gate

SGL3 currently runs a temporary RAM image, not either installed image. The updater correctly refuses staging because the running image stamp differs from the installed active slot. Do not relax that gate. Read-only A/B backups/identities exist, but fresh installed-fallback health and recoverable shared-data compatibility remain unqualified. Neither installed old Violet slot currently contains standalone. A verified signed standalone bootstrap may therefore be required before an on-phone trial. No slot write or unsigned install is authorized merely by preparing a review card. See the acceptance ledger and `os-mod-research/READINESS.md`.

## Tests and coverage

Focused Agent tests cover note preservation/hashes, owner signature/key reuse/private permissions, anchored-input/key/tamper failures, canceled review cleanup, trusted denial with zero writes, exact allowed local transfer, RAM/no-slot refusal before manifest staging, and no reboot/Keep commands. The host OTA/try suites run the actual shipped updater/Storage/supervisor sources, with hardware fakes: both page configurations cover owner approval, interruptions, bad/foreign/old images, failed boot fallback, Try, Go Back, Keep and shared data. These are host proofs, not a claim that this new phone builder has completed a physical trial. Independent `tools/ota_bundle.py` verifies the public Rust-produced fixture and its signature.

### Embedded base qualification

The kernel template can contain one exact aligned immutable VGZ1 span. Its offset and digest are pinned by the trusted manifest. The phone checks the whole span, parses only the declared gzip bytes and requires any reserved tail to be zero. It replaces that span without moving loader code or changing its compiled capacity, then recomputes FGIMAGE1. Oversized notes fail before signing. No loader/runtime/Shield change is involved. The hardware USB-test marker and security version are checked outside the archived app data, avoiding a false positive from this validator’s own literal string.

For a fresh base build, set `VIOLET_INITFS_HEADROOM_MIB=2` and choose `--initfs-layout image`. The normal initfs builder keeps fresh apps and appends bounded zero headroom; default0 is byte-identical. No cached-initfs or Vulkan qualification guard is bypassed. `stage_inputs.py` verifies the exact embedded span, packages the inputs, and also writes an unsigned anchored baseline image with only the immutable anchor added. This public baseline is for normal factory/temporary test setup, never an unsigned OTA install. Phone-produced modifications still require owner signing and trusted Try approval.

Host real-kit execution (old ramdisk base, not a boot qualification) assembled/signed20,828,160B in6.086s and caught the marker-check false positive before physical use. A corrected embedded kit must be rebuilt from the corrected Agent and qualified separately. Temporary embedded normal37 boot verified healthy and preserved source/app catalog; external-ramdisk normal35 did not match candidate loader metadata and exact normal34 was restored before any UI operation.

Identity convention: Runtime's `overlay status base` is SHA256 of the decoded initfs archive, not the FGIMAGE1 kernel stamp or whole boot-image hash. `read_os_build` names it `base_files_sha256`. Candidate receipts separately record that files digest, the kernel stamp, and the boot-image SHA256. Future trial checks must compare the corresponding values, not mix them.

Local transfer uses the existing CPU wake-lock command with renewal and releases it and its staging file on exit. Successful transfer saves the same per-slot OS Record schema used by paired Agent, preserves the other slot's record, and publishes existing Settings ready/restart state. Malformed prior records are left intact; if attribution saving fails after the system already accepted the trial, the UI says it is staged with that record warning rather than falsely saying installation failed. Durable activation/rollback authority stays in Storage, not this attribution file.
