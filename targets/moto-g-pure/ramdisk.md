# AArch64 Pure ramdisk

The Android v2 header, compressed kernel, ramdisk, device tree and alignment
padding must end before the storage marker at 16 MiB. The boot history,
catalog banks and installed apps keep their existing offsets. The uncompressed
file system must fit the 96 MiB window. These are independent limits.

The AArch64 Pure build packs the release-checked newc archive as VLZ1.
The larger history lets identical code and data in separate executables
share space. The loader still stages the ramdisk verbatim. The matching
Open Runtime expands it into the pages reserved by the process manager.
Build and deploy the runtime and ramdisk together. Older runtimes cannot
read VLZ1. Existing VGZ1 images remain readable. Other board images, the
32-bit build and downloadable Python packages keep their existing formats.

## Layout

| Offset | Bytes | Contents |
| --- | --- | --- |
| 0 | 4 | ASCII VLZ1 |
| 4 | 4 | Compressed length, little endian, excluding the header |
| 8 | 4 | Original archive size, little endian |
| 12 | 32 | SHA-256 of the original archive |
| 44 | Variable | One raw LZMA1 stream with an end marker |

The fixed format uses lc=3, lp=0, pb=2 and a 64 MiB dictionary. See the
[LZMA specification](https://github.com/jljusten/LZMA-SDK/blob/master/DOC/lzma-specification.txt).
Output pages serve as the dictionary. A stream must finish at its declared
input and output lengths. Android page padding follows the stream. The
runtime checks the newc prefix and reuses the base OS digest calculation
to verify the restored bytes before exposing files. The embedded checksum
detects corruption. Release authentication still covers the packed ramdisk
through the boot manifest. Catalog limits and the signed package checks
remain independent of this compression change.

## Host checks

From the repository root run

```sh
python3 -B tools/test_pure_initfs.py
python3 -B tools/test_publish_ota.py
rustc --edition=2021 --test runtime/open/pure_initfs.rs -o /tmp/pure-initfs-test
/tmp/pure-initfs-test
```

The Python tests check board selection, a synthetic v2 layout, the storage
boundary, archive integrity and commit extraction. The Rust tests decode
a fixed Python vector and check padding, short inputs, invalid copies and
exact output limits.

## Handset acceptance

With the [stock inputs](../../README.md#handset) available, run both builds
from a clean configuration with Bluetooth enabled and Python bundled.
Record each build’s payload and catalog sizes before starting the next build.

```sh
make moto
make moto VIOLET_OPEN_SKIP=bitchat
```

For each build, inspect `build/sel4/moto-aarch64/boot.img` using
`phone_image.v2_payload_length`. Check the catalog size separately against
both the factory limit and the smaller installed bank limit. Verify the
archive includes Settings, Hypernova, Python and the remaining base apps.
Only the first build should include Bitchat. On a test handset check the
unpack time and boot status, then open Settings and inspect the Bluetooth
page with Wi-Fi on and off. The Bluetooth service and Settings UI are
separate from the ramdisk codec.
