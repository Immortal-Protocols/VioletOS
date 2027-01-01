# Hardware root of trust

What a hardware root of trust would add to VioletOS's storage and boot, what stands in the way of each part on the Moto G Pure (XT2163DL), what VioletOS does without it, and what a phone that allows it would need. The facts come from the phone itself where it says so (one read, below), and otherwise from the factory package and the stock kernel configuration kept in `build/xt2163dl/S3RHS32.20-42-13-2-3-2` (`stock.config`, `stock/flashfile.xml`, `stock/signing-info.txt`, the bring-up notes `step-4*.txt`). [Verified boot](verified-boot.md) has the boot chain; [encryption at rest](encryption-at-rest.md) has the keys and the software checks.

## Summary

| Piece | What it would add | On the XT2163DL | What VioletOS does now |
|---|---|---|---|
| A locked bootloader that trusts the owner's key | Only images the owner signed boot. Nobody holding the phone can boot an image of their own that reads the disk, takes the root key or guesses the passcode at full speed. | **Not available.** The bootloader is unlocked; nothing in the factory files shows an owner-settable key (no `avb_custom_key` partition in the flash list). Locking would mean Motorola-signed systems only, and whether this phone could be unlocked again after that is unknown. | Unlocked. Every check VioletOS makes holds against software that arrives through the system, not against someone with a USB cable ([verified boot](verified-boot.md#the-handset)). |
| A storage key bound to the hardware (TEE) | The device root key derived inside the secure world from the hardware unique key, given only to a system the boot chain verified. The eMMC alone would then open nothing, with or without a passcode, and passcode guesses could only be made on the phone, at the TEE's rate. | **Not usable.** The secure world is Trustonic's (Kinibi, `CONFIG_TRUSTONIC_TEE_VERSION="500"`), signed with keys we do not have; its trusted applications and their protocol are the vendor's. And with an unlocked bootloader the key would go to any image that asks. | The root key is 32 random bytes in two sectors of `boot_b`'s storage volume ([mount.rs](../services/storage/mount.rs) `disk_root`). With no passcode, whoever has the eMMC has `/data`. |
| A counter the disk cannot roll back (eMMC RPMB) | The integrity record's counter (and the passcode's attempt counter) where rewriting the flash cannot put an older value back: the last gap in [integrity](encryption-at-rest.md#integrity) closes. | **Present, not usable.** The eMMC has an RPMB partition (EXT_CSD, read on the phone: below). Writing it needs its authentication key, which is programmed once and for ever; on this platform the secure world owns it. VioletOS does not have that key and must not program one. | A software record in two sectors of the same eMMC ([violetfs/seal.rs](../services/storage/violetfs/seal.rs)): it stops putting back part of `/data` or the app store, not the whole disk with the record. |
| eFuses, OTP | A fused key hash for the first boot stage (MediaTek's secure boot), one-time areas | Fused by the manufacturer for its own keys (`signing-info.txt`: customer signed, anti-rollback versions for preloader, LK, ATF and TEE). `CONFIG_MTK_EMMC_SUPPORT_OTP=y` in the stock kernel; not examined further. | Not used, and not to be written. |

## What was checked

### On the phone

The eMMC driver ([emmc.rs](../targets/moto-g-pure/emmc.rs)) has always read the card's EXT_CSD once when Storage starts (CMD8, a read). It now keeps the RPMB and boot partition fields of that same read (`card_fields`), and the Open Runtime logs them at boot (`DISK_INFO`, [data.rs](../runtime/open/data.rs) `log_card`). No command was added: nothing else was asked of the card.

The line on the XT2163DL in use (November 28, 2026, image from this branch, `build/moto-package open-log`):

```
[open] storage: eMMC EXT_CSD rev 8, RPMB 4096 KiB (RPMB_SIZE_MULT 32), REL_WR_SEC_C 1, WR_REL_PARAM 0x14, PARTITION_SUPPORT 0x07, PARTITION_CONFIG 0x50, BOOT_SIZE_MULT 32, BOOT_WP 0x00, BOOT_WP_STATUS 0x00, PARTITION_SETTING_COMPLETED 0, USER_WP 0x00, PRE_EOL 1, life 1/1
```

What it says (JEDEC JESD84-B51 field meanings):

- **eMMC 5.1** (EXT_CSD_REV 8), with **a 4 MiB RPMB partition** (RPMB_SIZE_MULT 32 × 128 KiB). WR_REL_PARAM 0x14: EN_RPMB_REL_WR (bit 4) is set, so RPMB takes writes of up to 8 KiB as one reliable write, and the host may choose reliable writes for the user area (HS_CTRL_REL, bit 2), which is not set by default (WR_DATA_REL, bit 0, is 0).
- **Two 4 MiB boot partitions** (BOOT_SIZE_MULT 32), the boot ROM reading boot partition 2 with acknowledge (PARTITION_CONFIG 0x50: BOOT_ACK, BOOT_PARTITION_ENABLE 2, and the user area selected for access). **Neither is write-protected** (BOOT_WP and BOOT_WP_STATUS 0: no power-on or permanent protection). That is where the preloader lives; the boot ROM checks it against the manufacturer's fused key, so writing it would not run new code, but nothing in the card stops the write. VioletOS never writes there.
- No general-purpose or enhanced partitions (PARTITION_SETTING_COMPLETED 0), no user area write protection, the card's wear estimates at 0-10 % (life 1/1) with normal reserve blocks (PRE_EOL 1).
- **Not in EXT_CSD: whether RPMB's key is programmed.** See below.

### In the factory files

- `stock.config` (the stock kernel's configuration, which matches the handset's): `CONFIG_TRUSTONIC_TEE_SUPPORT=y`, `CONFIG_TRUSTONIC_TEE_VERSION="500"`, `CONFIG_MTK_TEE_GP_SUPPORT=y`, `CONFIG_TEE=y` with `# CONFIG_OPTEE is not set`; `CONFIG_RPMB=y` with `# CONFIG_RPMB_INTF_DEV is not set` (Android's kernel drives RPMB itself and gives user space no RPMB device, which fits RPMB serving the secure world rather than apps); `CONFIG_MMC_CRYPTO=y`, `CONFIG_BLK_INLINE_ENCRYPTION=y`, `CONFIG_FS_ENCRYPTION_INLINE_CRYPT=y`, `CONFIG_DM_DEFAULT_KEY=y` (Android's file-based encryption can use the eMMC host's inline encryption engine; whether MSDC0 has one and where its keys come from was not examined), `# CONFIG_MTK_HW_FDE is not set`, `CONFIG_MTK_EMMC_SUPPORT_OTP=y`.
- `stock/flashfile.xml`: the factory flash writes `preloader`, `lk_a`, `tee_a`, `gz_a`, `sspm_a`, `scp_a`, `spmfw_a`, `md1img_a`, `vbmeta_a`, `vbmeta_system_a`, `boot_a`, `dtbo_a`, `logo_a`, `super`, and erases `metadata`, `nvdata` and `userdata`. No `avb_custom_key`, no RPMB step (RPMB is not a partition fastboot writes).
- `stock/signing-info.txt`: "This build is customer signed", `HAB_CID 15` (Tracfone), `enforce_anti_rollback_check_in_ota=true` and version 0x02 for `preloader`, `atf`, `tee`, `lk`, `gz`, `vm` and others: the boot ROM's chain is the manufacturer's, with its own rollback counters.
- `step-4-fastboot.txt`: the installed bootloader is `MBM-2.1-ellis_vzw-4a0a80aa68-231214`, newer than the package's, and it refuses `fastboot boot` ("Command is not support"). VioletOS is only ever written to `boot_b`.

### Not done, and why

- **Reading RPMB's write counter.** A counter read is not one command: the card must first be switched to the RPMB partition (CMD6 to PARTITION_CONFIG, EXT_CSD byte 179; the same byte holds BOOT_PARTITION_ENABLE, which decides which boot partition the boot ROM reads), then sent a request frame with CMD25 (a write command carrying a "read counter" request) and read back with CMD18, then switched back. The access bits are reset by a power cycle, but a mistake in that switch on this phone is not one to make on a phone someone lives on, and neither CMD6 nor CMD25 is a read. It was not sent. What a counter read would have told: the result code (0x0007 "authentication key not yet programmed", or the counter) — that is, whether Trustonic's or MediaTek's code programmed the key. Either way VioletOS cannot use RPMB: if the key is programmed, VioletOS does not have it (it never leaves the secure world); if it is not, programming one is irreversible and would take RPMB from the TEE for good.
- **Asking the TEE for anything.** VioletOS has no Trustonic client, and the kernel makes four fixed secure-monitor calls only (Wi-Fi's window and the random words, [kernel/sel4](../kernel/sel4/README.md)).
- **Locking the bootloader**, or any `fastboot oem` or `flashing` command.

## What VioletOS does without them

[Encryption at rest](encryption-at-rest.md): XTS-AES-256 under a volume key wrapped by the root key and the passcode (Argon2id over 16 MiB at about a second a guess on the phone, which still lets a graphics card try a 6-digit PIN's every value in under an hour once it has the disk). [Integrity](encryption-at-rest.md#integrity): `/data`'s metadata and the installed apps checked against a record kept in two sectors beside `/data`, under a key from the volume key. The record cannot be rolled back apart from what it covers, but it can be rolled back with it:

| Someone who can write the eMMC can | Stopped? |
|---|---|
| change or put back any of `/data`'s metadata blocks (names, sizes, modes, owners, quotas, block maps), with one copy of the record damaged or not | Yes: `DATA INTEGRITY` (with a passcode; without one the volume key, and so the integrity key, comes from the disk) |
| put back the installed apps' directory or a program, or change a program | Yes: refused before it reaches `/apps` |
| put back the app store from before an update, keeping `/data` as it is, with one copy of the record damaged or not | Yes: both copies hold the newest generation |
| erase the record | Yes, once the volume has had one: its state block's mark says so |
| put back a block of a file in `/data` | No: file data is not covered |
| put back the whole disk (or `/data`, the app store and the record together) | No: needs RPMB |
| put back an older record from a saved image of the disk, with the newest journal record over metadata of their choosing | Yes: refused (`DATA NEWER THAN RECORD`) |
| erase the record and put back a state block from before this build first ran | No: needs RPMB |
| put back the key block (an older passcode, the attempt count at zero) | No: needs RPMB |
| read `/data` with no passcode set | No: needs a hardware-bound key |

## What a phone that allows it would need

- **Boot.** A bootloader that verifies `vbmeta` against an owner-set key (Android Verified Boot's `avb_custom_key`, as on Pixel phones), can be locked with it, and tells the secure world the verified boot state and the key's hash. VioletOS would build a `vbmeta` covering the boot image's fixed part ([verified boot](verified-boot.md#how-a-locked-boot-with-the-owners-key-would-work) says how), sign it with the owner's key, and lock.
- **A hardware-bound key.** A trusted application that derives a key from the hardware unique key and that boot state (Android's KeyMint does this; OP-TEE's derived keys too), and a way for VioletOS to reach it: a TEE client in its own component (Trustonic's MCI, or OP-TEE's SMC calling convention), with the secure-monitor calls it needs added to the kernel's fixed list (each one named, as the four today are). Storage would then ask for its root key at boot instead of reading it from `boot_b`, and a different or unverified image would get a different key or none.
- **RPMB.** A TEE that keeps a monotonic counter (or a small secure store) in RPMB under the key it programmed, offered to VioletOS as a service. RPMB's protocol lets the normal world carry the frames without the key: Storage's eMMC driver would relay them (switch to the RPMB partition, CMD23 and CMD25 for a request, CMD18 for its answer, as Android's RPMB daemon or OP-TEE's supplicant do), and the TEE would make and check the MACs. Storage's integrity record would then carry that counter's value, raised at every commit, and a disk put back whole would hold an older value than the TEE's. The passcode's attempt counter would go there too.
- **Without a TEE:** an eMMC whose RPMB key nobody has programmed, and a key only VioletOS's verified boot can reach (a fused or boot-ROM-derived secret), would let Storage program RPMB itself. Programming it is permanent; it is a step for a phone that will run nothing else.

The Moto G Play 2024 is in the same place today: its root key is random and its own, and in the clear on its flash ([how it got one](encryption-at-rest.md#the-moto-g-play-2024-from-a-shared-key-to-its-own)). Its secure world is Qualcomm's, which this page has not examined.

None of these is open to VioletOS on the XT2163DL: the boot chain, the TEE and the RPMB key belong to the manufacturer.
