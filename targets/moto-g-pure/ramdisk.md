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

Only the compressed Pure build uses the following size tradeoffs.

- The Rust apps share the same compiled library code across executables.
  Per-app link-time optimization gave smaller individual binaries but a
  larger compressed archive. The speed-tuned UI crates use `-Os` and the
  speech kernels keep their speed settings.
- Ladybird and the statically linked Python interpreter use `-Oz`. The Pure
  interpreter has its own build directory and cache. Python's ZIP uses
  stored entries so the outer compressor can match across modules. The
  module list and import paths stay the same.

## Upgrading a Pure

Install a complete matching image. The 64-bit Pure supervisor requires
Open Runtime component 24 with signed ABI `0x64000007`. An older supervisor
cannot install that service on its own. No other component or board changes
ABI, and the security versions and trusted keys stay the same.

Updating only `boot_a` on a slot-A-only XT2163DL leaves the service banks in
`boot_b` intact. A bank containing the old ABI 1 runtime could otherwise
replace the built-in VLZ1 reader. The supervisor rejects that catalog as a
unit, including its install-floor record. If no compatible bank remains,
the built-in catalog and its security versions apply. See the
[package manager's floor rules](../../system/package-manager/README.md).

Release tooling reads the source stamps and offline Agent support manifest
from the v2 ramdisk. This does not add an OTA installation path or change
how the release tools find version notes in the kernel.

## Layout

| Offset | Bytes | Contents |
| --- | --- | --- |
| 0 | 4 | ASCII VLZ1 |
| 4 | 4 | Compressed length, little endian, excluding the header |
| 8 | 4 | Original archive size, little endian |
| 12 | 32 | SHA-256 of the original archive |
| 44 | Variable | One raw LZMA1 stream with an end marker |

The fixed format uses lc=3, lp=0, pb=2 and a 64 MiB dictionary. See the
LZMA specification in the [LZMA SDK](https://www.7-zip.org/sdk.html).
Output pages serve as the dictionary. A stream must finish at its declared
input and output lengths. Android page padding follows the stream. The
runtime checks the newc prefix and reuses the base OS digest calculation
to verify the restored bytes before exposing files. The embedded checksum
detects corruption. Release authentication still covers the packed ramdisk
through the boot manifest. Catalog limits and the signed package checks
remain independent of this compression change.

## Host checks

One XT2163DL developer build with Rust 1.91.1 and Ladybird's Rust 1.98
included 24 base executables and the bundled Python runtime. The 71 MiB
newc archive compressed to 13.6 MiB. The complete v2 payload had about
282 KiB spare. Check the current output since code, keys and compiler
versions can change the compressed size.

| Independent limit | Measured bytes | Available bytes |
| --- | ---: | ---: |
| Open Runtime, mapped | 753,664 | 786,432 |
| Factory catalog, all 16 services | 1,645,144 | 2,097,152 |
| Same catalog in an installed service bank | 1,645,144 | 1,507,328 |

The factory image fits. Installing a single service still requires the
whole catalog to fit in one bank, which it does not with all 16 services.

From the repository root run

```sh
python3 -B tools/test_pure_initfs.py
python3 -B tools/test_build_python_package.py
python3 -B tools/test_publish_ota.py
python3 -B image/packages/test_package_format.py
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
page with Wi-Fi on and off. An off controller should offer to turn Wi-Fi
on. If the service is waiting for its bond store or has no free client
slots, Settings should offer Retry. It should never report absent hardware
for either of these conditions.
