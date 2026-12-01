# Where boot components and board assets should live

The first move is the Moto G Pure's two DJN touchscreen firmware images. The driver needs one image before the user can unlock the phone. It also needs that image again if Touch restarts. Previously both images were compiled into every signed Touch package. In one local AArch64 build they contributed 232 KiB to a 244 KiB package.

## Proposed placement

| Piece | Home | Reason |
| --- | --- | --- |
| Loader, kernel, supervisor and factory recovery path | Boot image | The phone must start and recover even when installed packages or user storage are unreadable. |
| Storage driver and the machinery to verify and activate system packages | Early boot and factory catalog, following their existing split | Depending on a mounted filesystem to start its own driver creates a boot cycle. |
| Touch driver, panel selection, SPI upload, controller CRC setup, expected firmware digests and partition tables | Signed Touch package | These small pieces describe exactly what this driver can send to its hardware. |
| Bytes for both supported Moto G Pure panel revisions | Read-only board assets belonging to the boot slot | A single factory image must boot either panel. A Touch-only update can reuse the firmware already present in the slot. |
| Open Runtime syscall handling and timing probes inside that path | Open Runtime | Capture events where they happen. A desktop tool can format detailed timing reports. |
| Settings screens and other user features | Open apps under `/apps` | The existing app loader handles them. Only operations that require hardware ownership or privilege belong in the owning service. |

## Moto G Pure implementation

Both Pure builders embed the two pinned panel images consecutively in the supervisor's read-only data, outside the catalog. The factory slot is available before storage starts and on every process restart. The boot payload still has to fit its original limit.

The signed Touch VPK (ABI 6) ends in a SHA-256 digest over the two images, in order. It also carries their lengths and controller partition tables. When validating a factory catalog, installed catalog or package trial, the supervisor compares the signed expectation with the digest of the running slot's immutable bytes. A mismatch rejects the package through the existing catalog validation and recovery paths. An older supervisor refuses ABI 6. A new supervisor still accepts legacy Touch packages with embedded firmware.

Each time it starts Touch, the supervisor gives that service private read-only, execute-never pages at 0x180000 containing the two images. The existing loader panel marker selects the slice to upload. A package-only change can reuse the same assets. Changing their contents requires a matching full-slot image so a rollback boots the old matching set. The Moto G Play 2024 uses its own Chipone driver, and QEMU uses its generated fixture.

[Generator](../../../services/touch/firmware.py) · [Panel selection](../../../services/touch/touch.rs) · [Package validation and mapping](../../../system/supervisor/supervisor.c)
