# Moto G Play 2024 bring-up

VioletOS reached Home and accepted finger input on an unlocked XT2413-2
(`fogona`, RETUS) during a temporary fastboot boot. The loader uses the
bootloader's 720 × 1600 scanout, uploads firmware to the Chipone ICNL9916C
over QUP SPI, and starts AArch64 seL4. The Touch service reads the panel and
the supervisor exposes bring-up logs over USB. Storage, radio, power, audio
and camera still use RAM-backed fixtures. The image uses developer keys.

## Reproduce the image

From the repository root, follow the AArch64 prerequisites and run
`make qemu-image` once for the shared build dependencies. The test panel needs
`chipone_firmware.bin` from the vendor partition. The following commands
recover it from a local Motorola XT2413-2 RETUS factory ZIP, build
`U1TFS34.100-35-14-1-21`, and check it against the bytes used on the handset.

```sh
build/sel4/venv/bin/python -m pip install lz4
build/sel4/venv/bin/python targets/moto-g-play-2024/extract_touch.py /path/to/factory.zip
python3 targets/moto-g-play-2024/build.py --timeout-sec 60
```

An already extracted copy can go in
`build/moto-fogona/touch-ref/fw/chipone_firmware.bin`. The tested file is
81,076 bytes with SHA-256
`ef7e85b58e73bad39121bb346ea268274a4ebbe9550d30c2cb8fe7dc802e8c2f`.

For a temporary trial on a handset with a known bootable fallback, check for
`product: fogona` with `fastboot getvar product`, then run
`fastboot boot build/sel4/fogona/boot.img`. The timed build requests a reset
after the trial. Build the host reader with libusb installed.

```sh
cc -O2 targets/moto-g-play-2024/fogona_host.c $(pkg-config --cflags --libs libusb-1.0) -o build/sel4/fogona/fogona-host
build/sel4/fogona/fogona-host log
build/sel4/fogona/fogona-host status
```

## On-device checkpoints

| Revision | What was observed |
| --- | --- |
| `ebbb740`, 30-second boot | USB returned the loader and kernel logs. The loader read chip ID `0x99c162`, firmware ID `0x9959`, version `0x0107` and coordinate maxima 719 × 1599. The runtime started Home. |
| `1d79499`, 60-second boot | The operator confirmed live finger input. An idle status sample also recorded failed reads. The saved logs do not pair a physical press and release with an app transition. |
| `905d648`, latest driver | Reads coordinates while the interrupt line is low and uses the status command when polling. The image built and was written to `boot_b`. This driver revision still needs its own physical tap test. |

## Next handset session

1. **Establish the recovery path first.** On November 28, 2026, fastboot
   reported slot A active, seven retries, and the successful flag clear.
   Slot B was marked unbootable with zero retries. The prior session wrote
   `vendor_boot_b`, `dtbo_b`, `vbmeta_b` and `boot_b`. Motorola rejected
   activation of B even after accepting a factory bootloader bundle. The
   original Android build ended in `-14`, while the factory bundle ended in
   `-21`. Verify that stock Android boots on A and marks it successful.
   A persistent B trial depends on identifying which signed boot-chain
   components B actually contains and resolving Motorola's validation failure.
2. **Verify the saved driver from RAM.** Temporarily boot the timed image,
   capture USB status while a finger presses and releases the Settings icon,
   and check that Settings opens. Record `touch_ok`, `touch_err`,
   `touch_irq_lo`, `touch_xy`, `touch_down` and the Open Runtime launch log.
   The host's `touch` command injects input and would mask the panel for the
   rest of that boot.
3. **Bring up persistent storage.** The stock device reports UFS at
   `4804000.ufshc`. Begin with a read-only probe and compare its partition
   map to the stock layout. Home currently starts from the embedded apps
   archive and reports that it has no app extent for saved data.
