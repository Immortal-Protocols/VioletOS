# Migrating the Fogona bring-up volume

The bring-up image wrote plaintext VioletFS to the 500 MiB `violetdata` logical partition. The current image keeps a recognized plaintext volume closed with `DATA NEEDS MIGRATION`. Conversion runs on the host against a private backup, so a restart or failed conversion leaves the source available for another attempt. Keep the backup and both images until the installed system boots and rejoins the saved network.

## Back up the logical partition

From the repository root, with the Android NDK and project Rust toolchain available:

```sh
umask 077
mkdir -m 700 -p build/fogona-migration-private
python3 targets/moto-g-play-2024/build_backup.py build/sel4/fogona-migration-backup
cc -O2 targets/moto-g-play-2024/backup_host.c $(pkg-config --cflags --libs libusb-1.0) -o build/sel4/fogona-migration-backup/backup-host
```

From **bootloader** Fastboot on the identified Fogona, temporarily boot the backup image with `fastboot -s SERIAL boot build/sel4/fogona-migration-backup/boot.img`. The splash stays still while it serves reads. Its USB product name is `VioletOS Fogona Backup`. The image checks the GPT and Android logical partition metadata using the same code as Storage. Its read command only accepts 4 KiB blocks within `violetdata`. It accepts no write commands. Retail fastbootd on the test Moto refused partition fetches.

Use a new backup path for each run. The input contains plaintext files and credentials.

```sh
set -C
build/sel4/fogona-migration-backup/backup-host > build/fogona-migration-private/original.raw
```

A successful read yields exactly 524,288,000 bytes. For an independent check, stream a second read through SHA-256 and compare it to the saved file before rebooting the backup image. Enable pipe failure reporting in the shell. The host command `backup-host reboot` exits the temporary image.

## Convert and verify

```sh
rustc --edition=2021 -O --cfg fogona_migration targets/moto-g-play-2024/migrate_data.rs -o build/sel4/fogona-migration-backup/migrate-data
build/sel4/fogona-migration-backup/migrate-data build/fogona-migration-private/original.raw build/fogona-migration-private/encrypted.raw
```

The converter requires both completed location records and both valid plaintext volume headers. It replays the journal in a private memory copy and checks the block map, inode references, and quotas. The encrypted key block takes one 4 KiB block. If the last block was allocated, its single verified reference is moved to a free block. The converter reads back all live blocks, reopens the encrypted filesystem and compares the saved network file byte for byte when present. It encrypts and verifies the installed-app extent separately. Other services' private files retain their original layout. Obsolete duplicate flat-file slots are cleared in the output.

The converter needs one free filesystem block. A legacy passcode must first be removed on the old image. A new per-device storage root is generated on the host and stored in the handset root-key slots. As on the G Pure, this root is on disk. A new lock-screen passcode can protect the volume key after the migration.

## Install and recover

Use stock slot A to enter **userspace** Fastboot. Verify product, serial, `is-userspace: yes`, logical partition name and the exact size before flashing `encrypted.raw` to `violetdata`. Return to bootloader Fastboot and temporarily boot the matching new WLAN-enabled image. Verify Home, Settings, the saved network, and a real connection before writing the tested build to `boot_b`. If the transfer is interrupted, repeat it from the verified host image. To return to the plaintext system, restore the original raw backup through stock fastbootd and boot the previous system image.

## Handset verification on November 29, 2026

Two independent reads of the 500 MiB volume matched by SHA-256. The converted volume reopened with five files in two directories. All live blocks and the installed-app extent passed readback. The saved Wi-Fi file matched the original byte for byte.

After installing the converted volume, two temporary boots opened Wi-Fi in Settings, loaded the saved profile, scanned nearby networks and obtained a DHCP lease. The final daily image found five networks and reported zero runtime fault and check counters during the observation window. Its SHA-256 was `6155aea0172941775f0ea5bc9613c53cdddf43996829ec3684b90ee261eab3a3`.

Fastboot wrote that exact image to `boot_b`, selected B and rebooted normally. The operator saw VioletOS on the display. The installed boot did not enumerate on the Mac during the subsequent USB check, so its DHCP state and slot-success mark remain unverified.
