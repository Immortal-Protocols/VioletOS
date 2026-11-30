# Where boot components and board assets should live

Design sketch for review. The first proposed move is the Moto G Pure's two DJN touchscreen firmware images. The driver needs one image before the user can unlock the phone. It also needs that image again if Touch restarts. Today both images are compiled into every signed Touch package. In one local AArch64 build they contributed 232 KiB to a 244 KiB package.

## Proposed placement

| Piece | Home | Reason |
| --- | --- | --- |
| Loader, kernel, supervisor and factory recovery path | Boot image | The phone must start and recover even when installed packages or user storage are unreadable. |
| Storage driver and the machinery to verify and activate system packages | Early boot and factory catalog, following their existing split | Depending on a mounted filesystem to start its own driver creates a boot cycle. |
| Touch driver, panel selection, SPI upload, controller CRC setup, expected firmware digests and partition tables | Signed Touch package | These small pieces describe exactly what this driver can send to its hardware. |
| Bytes for both supported Moto G Pure panel revisions | Read-only board assets belonging to the boot slot | A single factory image must boot either panel. A Touch-only update can reuse the firmware already present in the slot. |
| Open Runtime syscall handling and timing probes inside that path | Open Runtime | Capture events where they happen. A desktop tool can format detailed timing reports. |
| Settings screens and other user features | Open apps under `/apps` | The existing app loader handles them. Only operations that require hardware ownership or privilege belong in the owning service. |

## One concrete path from build to boot

1. Extend [the firmware generator](../../../services/touch/firmware.py) to emit two outputs for the Pure. Put the two stock byte sequences in a board-asset payload. Generate the two digest, length and partition records into the Touch package. Reuse the existing stock hashes and partition validation.
2. Have the board image builders place that payload in the slot's boot image, outside the catalog banks. The AArch64 builder already embeds a separate Wi-Fi firmware payload. Specify a bounded asset index and validate every offset and length before mapping it. Measure final boot-image size against the 16 MiB boundary and budget the read-only RAM mapping. Moving bytes out of the catalog still requires room for those bytes in the boot image.
3. The supervisor exposes the Touch assets read-only to Touch before it starts, including on a restart. This path must work with user storage locked or offline. [The Rust sketch](touch_firmware.rs) shows panel selection, asset lookup and a digest check against the signed driver's expectation. The hardware-specific SPI and reset code stays in [the driver](../../../services/touch/touch.rs).
4. Keep both revisions in each bootable slot. A package-only trial must check that the running slot has its required digests before activation. A new firmware digest ships in a matching full-system update. Keep the previous slot's matching driver and assets for rollback. A missing or corrupt required asset fails the trial through the supervisor's recovery path. Implement that failure signal and exercise it before enabling the split.

## Scope and evidence for a follow-up

Start with the Pure. Its 32-bit and 64-bit builders share Touch sources and need compatible asset delivery or an explicit legacy build path during rollout. The Play 2024 uses a different Chipone driver. Keep QEMU's generated fixture available to its controller model.

For review, compare the signed Touch size, total catalog size, final boot payload size and time to first usable touch. Exercise both panel markers, the existing default selection, a Touch restart, an unavailable asset and rollback. A phone with a legacy image must still boot when returning to that slot. Verify both real panel revisions before switching the factory default.

The skeleton leaves the board image format, seL4 mappings and update integration open. Moving whole services to later startup would require a separate dependency and recovery review. This first move can be evaluated on its own.
