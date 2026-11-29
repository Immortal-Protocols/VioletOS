# Encryption at rest

What is on the disk when the phone is off, who can read it, and what is still missing. The cipher and key handling are [services/storage/crypt](../services/storage/crypt/mod.rs) (pure Rust, no hardware or IPC); Storage uses them in [mount.rs](../services/storage/mount.rs) and [volume.rs](../services/storage/volume.rs); the trusted UI's side is Display's ([trusted.rs](../system/compositor/trusted.rs) and [server.rs](../system/compositor/server.rs)), with the Open Runtime's half in [sysui.rs](../runtime/open/sysui.rs) and [trusted_ui.rs](../runtime/open/trusted_ui.rs).

## Status

| Piece | State |
|---|---|
| Sector cipher (XTS-AES-256, constant time) | Done, tested on the host against published vectors. |
| `/data` on the encrypted device | Done. Storage mounts VioletFS on `crypt::open(dev, &volume_key)`; the volume header names the cipher (2). Runs in QEMU on AArch64 and AArch32 (`make test-system`, `make test-system32`). Built for the handset, **not run on the handset yet**. |
| Agent-built app store on the encrypted volume | Done: Storage's `APPSTORE` path goes through `crypt::open_extent(extent, &volume_key, crypt::APPS)` ([mount.rs](../services/storage/mount.rs) `apps`). Nothing is read or written there until the volume is open. |
| Key hierarchy, key block, passcode rewrap, attempt counter | Done, in use. |
| Passcode key derivation | PBKDF2-HMAC-SHA-256, the count calibrated on the device to about 1 s per guess ([kdf.rs](../services/storage/crypt/kdf.rs)), at least 100,000. |
| Trusted UI passcode feeding the key block | Done. The trusted UI keeps no record of its own; the key block is the only one. PIN on the pad or a passcode of up to 32 characters on the trusted UI's keyboard. |
| Unlock at boot before `/data` is used | Done: with a passcode set, `/data`, the installed apps and every app (Home included) wait for it. |
| QEMU root key (provisioning blob) | Done and run: [tools/run.py](../tools/run.py) makes and loads it for every disk. A stand-in, see below. |
| Handset root key | A random secret made once and kept in two sectors of Storage's first megabyte. **Not hardware-bound**: see "The handset". |
| First boot over an earlier plaintext `/data` | Done: the plaintext volume is erased (as far as below) and a new encrypted one made, empty. It is never mounted. |
| App store and `/data` integrity and anti-rollback | **Not done.** XTS does not authenticate: someone who can write the raw medium can put back an older ciphertext of the app store (an installed app downgraded to a version with a known bug, run under its current name and grants) or of `/data` (an older sealed `.grants`, older pairing secrets), or an older key block (an older attempt count, an older passcode). A MAC over the app store directory bound to a counter the disk cannot roll back (RPMB on the handset) is what it takes; none of it is here. |

## The cipher

Each 512-byte sector is encrypted with XTS-AES-256 (IEEE 1619-2007, NIST SP 800-38E). The tweak is the sector's number as the filesystem sees it (for the app store, its number in the extent).

- **Constant time.** AES is bitsliced ([aes.rs](../services/storage/crypt/aes.rs), a port of BearSSL's `aes_ct`): the S-box is a Boolean circuit, there is no table indexed by key or data and no branch on either. The tweak's multiplication uses a mask. Tag and seal comparisons do not exit early.
- **Tested against** FIPS-197 C.3 (AES-256), all 256 S-box values against the field arithmetic, IEEE 1619 vectors 10 to 14 (the 512-byte XTS-AES-256 ones), NIST SHA-256 examples, RFC 4231 HMAC cases and RFC 7914's PBKDF2-HMAC-SHA-256 vector ([kat.rs](../services/storage/crypt/kat.rs), [tests/host.rs](../services/storage/crypt/tests/host.rs)).
- **What XTS does not do.** It does not authenticate. Someone who can write the raw disk can turn any 16-byte block into noise, or put back an older ciphertext of the same sector, and the cipher will not notice. VioletFS's metadata checksums catch the first for metadata; file data has no checksum. Someone who reads the disk twice learns which 16-byte blocks changed. An authenticated mode needs a tag per sector kept consistent with the data across power cuts, and a counter the attacker cannot roll back; neither is here.
- **Speed.** About 80 MiB/s on the build Mac. Not measured on the handset; a rough guess for the Cortex-A53 is 5 to 10 MiB/s, far above the eMMC driver's 100 KiB/s.
- **Size.** Storage's AArch64 package is 0x271d0 bytes with the cipher, the key block and the volume code (it fits its 0x80000 window); about 5 KiB of RAM per open device. It is in Storage, never in the Open Runtime; Display carries only SHA-256 and PBKDF2.

## Where things are on the disk

The data extent (the 2 MiB after the installed apps on QEMU's 16 MiB disk; the second gibibyte of a claimed userdata, or the 464 KiB at the end of the first megabyte, on the handset; [extent.rs](../services/storage/extent.rs)):

```
sectors 0-1      volume header, plaintext: "VioletOS data volume v1", cipher 2, size (CRC-32)
sectors 8-15     key block: two copies of one sector (crypt/keys.rs), the rest zero
sectors 16-      VioletFS, every sector XTS-AES-256 under the volume key's DATA key
```

The installed apps' extent: every sector under the volume key's APPS key, no header. The handset's root key: sectors 1112 and 1113 of Storage's first megabyte, between the flat files and the small volume ([mount.rs](../services/storage/mount.rs) `ROOT_SECTOR`). The place record (sectors 1122, 1123) and the flat files of built-in apps are not encrypted.

## Keys

```
device root key (32 bytes: QEMU's blob, or the handset's two sectors)
  |-- seal key  = HMAC(root, "violet keyblock seal v1")
  `-- key-encryption key = HMAC(root, "violet kek v1" | flags | salt | passcode secret)
        `-- wraps the volume key (encrypt, then HMAC)
volume key (32 random bytes, made once when the volume is formatted)
  |-- /data filesystem:  XTS key = HMAC(volume key, "violet volume v1" | 1 | 0..1)
  `-- installed apps:    XTS key = HMAC(volume key, "violet volume v1" | 2 | 0..1)
passcode secret = PBKDF2-HMAC-SHA-256(passcode, salt, iterations), computed by the trusted UI in Display
```

The volume key exists on disk only wrapped, in the key block. The block also holds the passcode's PBKDF2 salt and iteration count, whether the passcode is digits only, and the count of wrong attempts. Every change goes over the older copy and is flushed, so a power cut leaves the old block or the new one ([keys.rs](../services/storage/crypt/keys.rs) has the layout; [tools/root_key.py](../tools/root_key.py) `key_block` builds the same bytes in Python, and both sides' tests check the same vectors).

Random bytes: Storage has no generator. The boot's request from the Open Runtime carries 96 bytes from the runtime's HMAC_DRBG ([entropy.rs](../runtime/open/entropy.rs), seeded from timer jitter): the new volume key and its salt, and the handset's root key the first time. Display has no generator either: a passcode change gets its salt and the key block's fresh wrapping salt from the Open Runtime's generator with Settings' request (`SCREEN_PASSCODE`), and Display's checks of a passcode carry none (they make nothing). Bytes that are all one value (an unseeded generator sends zeros) make no volume: `DATA NO ENTROPY`.

## The passcode

- **Where it goes.** Settings › Passcode asks the runtime (`passcode set`, `passcode off`), which asks Display; Display's keypad takes the passcode (Display reads the touches first), so neither the Open Runtime nor any app sees it. Display stretches it with PBKDF2 a slice per call (and per pass of its own timer) and sends only the 32-byte result to Storage (`UNLOCK` and `SETPIN`, [vfsproto.rs](../services/storage/vfsproto.rs)), through a page only the two share; Storage zeroes it after reading it, and refuses these requests from the Open Runtime (mount.rs `may`, judged on the one decode of the request it serves, since the Open Runtime can rewrite its window while Storage reads it). Setting, changing and removing it rewrap the same volume key ([keys.rs](../services/storage/crypt/keys.rs) `set_pin`); **no sector of the volume is rewritten** (host tests compare the disk before and after). With no passcode the key block is wrapped under the device root key alone: then the volume opens for anyone who has the root key.
- **Right means "the key block opened".** The trusted UI keeps no hash or record; `/data/.lock` is no longer written (one moved in from an older build's flat files is still hidden from apps). At boot the Open Runtime asks Storage to open the volume with the root key before anything else, and Display then reads the key block's state. With a passcode set the answer is `LOCKED` with the salt and count: the lock screen comes up, and `/data`, the installed apps, Home and every other app wait until the passcode opens the volume. After a screen lock, the passcode is checked the same way (Storage unwraps the key again and compares it with the one it holds).
- **Attempts.** Storage counts an attempt in the key block, sealed and flushed, *before* it checks it; if that write fails there is no attempt. After 5 wrong ones the next is refused for 30 s, doubling to an hour; Storage refuses on its own (a request that skips the lock screen's wait gets `WAIT`), and a reboot starts the stored count's delay again in full, counted from the boot's first key request (the moment the lock screen counts from too), so it is waited once. This throttles guesses on the phone only: someone who has the disk and the root key guesses offline at the speed of their hardware.
- **Kinds.** 4 to 32 characters: digits on the pad, or on the trusted UI's keyboard (**ABC** above the pad) digits, letters (lower case, upper case after SHIFT) and `- . / :`, which is what the system font draws. A passcode that is not digits only is flagged in the key block, so the lock screen opens on the keyboard.
- **The derivation's cost.** When a passcode is set, Display times 8,192 iterations and picks the count for a second's worth (`kdf::iterations_for`; at least 100,000, at most 10,000,000), logged as `trusted ui: passcode KDF N iterations`. Measured: about 2.96 million iterations a second on the build Mac (Apple Silicon, `crypt/tests/host.rs`). Estimated, not measured: the handset's Cortex-A53 at up to 2.3 GHz, with SHA-256 in software (the ARMv8 SHA instructions are not used), does roughly 400,000 to 500,000 a second, so a passcode set there gets that many, one guess costing about 1 s. Each iteration is two SHA-256 compressions, as in an attacker's own code. What that buys offline: a graphics card computing on the order of 10^10 SHA-256 compressions a second tries about 10,000 such guesses a second, so a 6-digit PIN falls in minutes and an 8-digit one in hours, while 10 random characters from the keyboard's 66 take longer than anyone will spend. Use a long passcode if the disk itself is the threat. PBKDF2 is not memory-hard; scrypt or Argon2 was not used because the trusted UI's room for code and memory was tight and PBKDF2 was already there.
- **Constant time.** PBKDF2 has no branch or index on the passcode; the comparison of the unwrapped key and every tag check do not exit early; secrets are wiped from buffers after use (best effort, as below).
- **Passcode change cut short.** If the write of the new key block fails part way, Storage answers `UNSURE`: either passcode may be the one in effect, and the trusted UI says so ("CHANGE NOT SURE - TRY BOTH").
- **Fail closed.** A key block that does not verify (damage, or another device's disk), a volume header of ours with no key block, no root key, a key block that cannot be read: `CLOSED`. Nothing is served, nothing is formatted, the disk is not written, the phone stays locked with `STORAGE UNREADABLE - RESTART`, and Storage's diagnostic says why (`DATA KEY`, `DATA KEY READ`, `DATA NO ROOT KEY`, `DATA ROOT DAMAGED`). `/data` is never mounted in the clear.
- **Zeroing and logs.** Keys sit in a type that zeroes itself when dropped, has no `Debug`, and is never formatted; working buffers are zeroed after use. Errors carry counters only. This is best effort: the compiler may still leave copies on the stack, and the volume key stays in Storage's memory while the volume is open (it must, to serve it).

## Formatting, and an earlier plaintext `/data`

Storage formats only in these cases, and never because something fails to open:

1. **Nothing made yet** (no header, a blank or half-written key block, and the place record not done): the first boot. The old flat-file slots are moved in as before; they stay on the disk in the clear ([Storage](../services/storage/README.md)).
2. **An earlier build's volume** (its header says cipher 1, a plaintext VioletFS after it). It is never mounted, neither as it is nor through the cipher. Storage overwrites its header and the first megabyte of the extent (all of the small volume) with zeros, flushes, overwrites the 32 open-app flat-file slots too (the older plaintext copies of `/data`'s first files), and makes a new encrypted volume with no passcode. **Nothing is moved over**: `/data` starts empty (saved Wi-Fi networks, settings, grants, pairing). On a 1 GiB volume the old file data beyond its first megabyte stays on the flash in the clear until those blocks are reused; overwriting it all would take hours at the driver's speed, and the eMMC may keep old pages anyway (there is no secure trim).
3. **The handset's root key was made just now** (its two sectors were blank) while a volume or key block exists: nothing under the old key can ever be read again, so that volume is erased in the same way and made again empty.

Cases 2 and 3 are safe to cut short. Before anything is erased Storage sets the place record back to "not done"; then, each step flushed, it zeroes the slots, the old volume's header and first megabyte, writes the new root key (case 3), makes the new volume and marks the record done. A power cut or reset anywhere in that leaves the old volume (the next boot erases it again) or nothing (the next boot is a first boot); host tests cut it at every step boundary and every seventh write in between and boot again (`mount_tests.rs`). The erase leaves sectors 2 to 7 of the extent, which the volume never uses and which hold the record when `/data` is in the first megabyte, so the record survives and `/data` stays where it was on the next boot.

The installed apps' extent is not erased: under a new volume key an old app store reads as noise, so no installed apps are shown and the old programs' bytes stay until overwritten.

## QEMU: the provisioning blob (a stand-in)

On QEMU the root key comes from a 64-byte blob that [tools/root_key.py](../tools/root_key.py) makes (`<disk>.rootkey`, mode 0600, beside the disk image and never inside it; `VIOLET_ROOT_KEY` names another). [tools/run.py](../tools/run.py) makes it for every disk and loads it into guest memory at `0x49003000`; the supervisor maps that page into Storage only and read-only (and into the Sentinel, which derives its sealing key from it), and `crypt::provision::from_page` reads it when Storage starts. On QEMU the page is also in the emulator's guest RAM on the Mac. Deleting the blob makes the volume unreadable for good (`DATA KEY`).

This models where a hardware key would come from, not a security boundary: anyone with the Mac's files has both the disk and the key.

## The handset

**The root key on the Moto G Pure (XT2163DL) is not bound to hardware.** On the first boot Storage takes 32 random bytes from the runtime and writes them, with a tag and a checksum, to sectors 1112 and 1113 of its own storage volume in `boot_b` (the first megabyte, which `/data` never uses), built with `--cfg disk_root_key` ([mount.rs](../services/storage/mount.rs) `disk_root`). Whoever reads the eMMC (or the phone's `boot_b` over fastboot or USB Diagnostics' developer path) has the root key. **The passcode is then the only protection against someone who has the disk**, and only as strong as the derivation above makes it: with no passcode, `/data` and the installed apps open for anyone with the disk. What the encryption does give without a hardware key: `/data`'s bytes are not readable from the userdata partition alone, and erasing the two root key sectors is a crypto-erase of everything under them.

A root key copy that is damaged is not replaced (`DATA ROOT DAMAGED`, the phone stays locked); both copies blank means "never made", and a new key and volume are made (case 3 above). `moto-flash --wipe-storage` rewrites the storage volume, root key included, so the next boot makes a new, empty `/data`.

What a hardware-bound key would take (from the factory package and the stock kernel configuration only, `build/xt2163dl/S3RHS32.20-42-13-2-3-2`; none of it was tried):

- The secure world is Trustonic's TEE (`CONFIG_TRUSTONIC_TEE_SUPPORT=y`, `CONFIG_TRUSTONIC_TEE_VERSION="500"`, `CONFIG_MTK_TEE_GP_SUPPORT=y`), flashed as `tee.img` beside MediaTek's hypervisor, the preloader and `lk`; VioletOS replaces only `boot_b`, so these still run before it. `CONFIG_RPMB=y`; stock Android encrypts in software (`CONFIG_DM_CRYPT=y`, no inline crypto) with keys its TEE keymaster protects. The firmware is customer signed with anti-rollback versions; the TEE and its trusted applications are signed by keys we do not have.
- The hardware unique key is reachable only inside the TEE, so a device-bound key means asking a trusted application for a key derived from it, over the Trustonic normal-world protocol. That needs a Trustonic client in a VioletOS component (with the vendor's signed trusted application), a bounded allow-list of secure-monitor calls from user space (the kernel allows two fixed ones today, for Wi-Fi), and the TEE's normal-world services (its file storage and RPMB relay). RPMB, for an attempt counter and anti-rollback the disk cannot undo, is reachable only through the TEE too.
- None of it means much while the bootloader is unlocked: anyone holding the phone can flash an image of their own that asks the TEE for the same key. A hardware-bound key protects data only together with a boot chain that lets the key out to the installed system alone.

## Wiping `/data` on the handset for this image

No special step: flash the image as usual (`services/usb-diagnostics/host/moto-flash build/sel4/moto-aarch64/boot.img`, which keeps the storage volume and the app store). On the first boot Storage finds the earlier builds' plaintext `/data` (header cipher 1), erases it as in case 2 and makes a new encrypted, empty `/data` with no passcode, and makes the handset root key. Expected in the open log (`build/moto-package open-log`): `/data: volume made`; the storage diagnostic stays empty. The saved Wi-Fi networks in `/data` are gone with it; the Wi-Fi profile `moto-flash` provisions over USB after boot (`moto-wifi-profile --saved`) goes to Radio for that boot and does not touch `/data`, so it works as before. `--wipe-storage` is not needed; it would also do (it rewrites the storage volume, so the place record and the root key are new and the volume is made again).

That first boot erases and formats before the runtime starts Home: about 10 s for the erase and 3 s for the slots at the driver's 100 KiB/s, then the format (about 11 s for a 1 GiB volume on userdata). Let it finish (`runtime_ready` in `build/moto-debug`). If it is cut short anyway, the next boot does it again (above); it does not leave `/data` lost.

An older VioletOS in `boot_a` cannot read the new volume: its Storage refuses a header of cipher 2 (`DATA CIPHER`) and its lock screen stays on `STORAGE UNREADABLE`. It writes nothing, so after a fallback to slot A the phone is locked but the new volume is intact; flash `boot_b` again.

## Tests

`make test-unit` runs:

- [crypt/tests/host.rs](../services/storage/crypt/tests/host.rs) (30 tests, a tenth of a second) and [tools/test_root_key.py](../tools/test_root_key.py): the published vectors; PBKDF2 against RFC 7914 and Python, in slices, and the calibration bounds; a blank disk is formatted once; another root key, a damaged block (magic included), a plaintext VioletFS or a wrong passcode never formats and never unlocks; the passcode counted before it is checked, delayed after 5, not skipped by a reboot; a passcode change cut at every write; the alphanumeric flag against the Python reference; VioletFS on top through power cuts.
- Storage's host tests ([tests/mount_tests.rs](../services/storage/tests/mount_tests.rs), [tests/vfs_tests.rs](../services/storage/tests/vfs_tests.rs)): every existing volume test now runs over the cipher; a file's data and name and an installed app's sector are not on the raw disk; nothing is served and no app sector is readable before `UNLOCK`; another root key is `CLOSED` with the disk untouched; a passcode set over the protocol is needed, counted, checked once open, and changed without rewriting a data sector; a header of cipher 1 is never mounted (`DATA PLAINTEXT`); an earlier plaintext volume (QEMU's place, the handset's userdata with no root key yet, and the first megabyte's volume on a handset that claimed userdata since) and a volume under a lost root key are made again from a cut at every step boundary and every seventh write of that boot, and the volume, its files and its record stay at the same place over the next reboots.
- [tests/integration](../tests/integration/README.md) `scenarios/encryption.rs`: the shipped trusted UI rules typing into the shipped Storage across reboots: the first boot makes the volume; the next is locked with `/data` closed and no app running, a wrong passcode counted on the disk, the right one opens `/data` and starts Home; the back-off survives a reboot and Storage enforces it by itself; a change to a long keyboard passcode rewraps the key block only, the old passcode then fails; a damaged key block, another phone's root key or none keeps the phone locked with the disk untouched; an earlier plaintext volume is erased (its plaintext gone from the disk, slots included) and made again; after a reboot with 5 failures the right passcode opens once the 30 s from boot are up; the handset's root key is made once, kept, refused when damaged, and a lost one makes a new volume.
- [runtime/open/tests/sysui_host.rs](../runtime/open/tests/sysui_host.rs): the trusted UI's rules against a model of the key block, and the keyboard's layout.

In QEMU: `make test-system` (AArch64) has an app write a marker to `/data` and read it back, then checks the raw disk image holds neither the marker nor the file's name, that the volume header names cipher 2 and that a key block follows it. `make test-system32` sets a passcode in its first boot and checks the second starts locked with `/data` closed, counts a wrong passcode and opens `/data` with the right one before Home starts.

Not run on the handset: the root key sectors, the erase of the earlier plaintext volume over the real eMMC (its time on a 1 GiB volume), the calibrated count and its cost, the keyboard on the real panel.
