# Biometrics

The passcode is what opens a VioletOS phone. On the Moto G Play 2024 a finger on the side key can stand in for it once it has been typed after a start; the first section says who may change that. The Moto G Pure has no fingerprint unlock, and no phone has face unlock: the rest of this page says what that would need on the Pure, and why this project cannot build or test it.

## The Moto G Play 2024

The Fingerprint service ([services/fingerprint](../services/fingerprint/process.rs), a process of its own) alone has the sensor, an FPC1520 in the side key. Images are taken and compared inside TrustZone by the supplier's signed program; the templates, at most five, are kept as a file only that program can read, which Storage serves to this service alone. What the others see is a page of counters and finger numbers.

**Changing whose finger opens the phone takes the passcode**, typed on Display's own pad:

| Change | With a passcode set | With none |
|---|---|---|
| Adding a finger | the passcode | refused: set one first |
| Removing one, or all | the passcode | done at once |
| Letting a finger open the phone | the passcode | refused |
| Not letting it any more | done at once | done at once |

- **Display decides.** The Open Runtime (Settings, or an app with the `biometrics` permission, and only the one in front) can ask (`SCREEN_FP`, [protocol.rs](../runtime/protocol.rs)). Display puts up its pad, whose title says what it is for ("ADD A FINGERPRINT"), checks the passcode with Storage as for the lock screen, with the same wait after wrong ones, and allows that one change ([server.rs](../system/compositor/server.rs) `finger`). CANCEL, a lock, or the screen going off is a no.
- **The service takes these orders from Display alone.** They are on a page that Display writes, the service reads and no other process has. On the page the Open Runtime and the cable write, the service ignores them ([orders.rs](../services/fingerprint/orders.rs)); the rest (listening for a finger, ending an enrolment) is still theirs. `tools/cap_verify` checks from the supervisor's source that the page reaches nobody else.
- **An enrolment ends with the phone locked.** Locking or switching the screen off stops it, so that whoever picks the phone up next cannot finish it with their own finger.
- **The switch is in the sealed key block**, beside USB access ([keys.rs](../services/storage/crypt/keys.rs) `ACCESS_FINGER`), not in a settings file. It is known once `/data` is open. A finger that was added turns it on, by the passcode it was added with. Removing the passcode turns it off. Phones that had it on before it was kept there start with it off; the enrolled fingers stay.
- **The cable has no part in it.** With USB access on, a computer can neither see the pad nor type on it, and requests to enrol or delete are refused, also by a test image.

At the lock screen a finger counts only after the passcode has been typed once since the start, and not after five that did not match, until it is typed again.

What this does not cover: the key service in TrustZone that signs an enrolment does so for the Fingerprint service without a passcode of its own, so a compromised Fingerprint service could still enrol. Tying the two together is M3 of the security RFC.

## What exists on the Moto G Pure

- **The passcode.** Set in Settings and entered on the trusted system keypad, which no app can draw over or read. It is stretched with PBKDF2-HMAC-SHA-256 (about a second per guess on the device) and a random salt into the secret that opens the encrypted volume's key block ([encryption at rest](encryption-at-rest.md)). Storage saves the attempt counter before an attempt is checked, and after five failures the wait doubles from 30 seconds up to an hour. See [Open Runtime](../runtime/open/README.md), Trusted system UI.
- **The rear camera** (Hi-1336, 1280 × 720) through the Camera service. No app ships for it.

## What does not exist on the Moto G Pure

| Capability | State |
|---|---|
| Fingerprint sensor driver | None. The sensor (FPC or Goodix, over SPI; not identified) is never powered or addressed. |
| Fingerprint matcher | None. |
| Front camera | Not brought up. Only the rear sensor works. |
| Face matcher | None. |
| Protected template storage | None. |
| Liveness or spoof detection | None. |
| A second credential type in the lock | None. The Pure's lock takes a passcode only. |

## The fingerprint sensor on the Moto G Pure

The XT2163DL has a fingerprint sensor on its back. Which part it is cannot be told from the files this repository has, only narrowed down. Read from the stock firmware for this build (its `boot.img` device tree, kernel configuration and ramdisk); nothing was read from the phone's sensor:

- The device tree in `boot.img` is MediaTek's MT6765 base. Its fingerprint node is a placeholder with no bus, pins or supply: `goodix_fp: fingerprint { compatible = "mediatek,goodix-fp"; }`. The board's own nodes (which SPI bus, the interrupt, the reset pin, the power rail) are in the `dtbo` partition's overlay, which is not among the factory files here.
- The kernel has MediaTek's fingerprint support on (`CONFIG_MTK_FINGERPRINT_SUPPORT=y`; `CONFIG_MTK_FINGERPRINT_SELECT="GF318M"` is the reference default, not evidence of the part).
- The ramdisk's SELinux policy names two suppliers, as Motorola's policy for phones that ship with either: **FPC** (`fpc_ident`, `/sys/devices/virtual/fingerprint/fpc_spi`, `android.hardware.biometrics.fingerprint@2.1-service-fpc`, `/data/vendor/fpc`) and **Goodix** (`/dev/goodix_fp`, the module `gf_spi_tee`, `fingerprint@2.1-goodixservice`, `/mnt/vendor/persist/goodix`), with Motorola's `init.oem.fingerprint.sh` and `init.oem.fingerprint2.sh` choosing at boot (`features/fingerprint/vendor/multiple`). XT2163DL units carry an FPC or a Goodix sensor; this one's is not known.
- Both connect over SPI. The MT6765 has six SPI controllers in the stock device tree (`spi0`-`spi5`: `spi@1100a000`, `11010000`, `11012000`, `11013000`, `11014000`, `11015000`); `0x11013000` is the touch controller's, which Touch drives. Which of the other five the sensor is on is in the overlay.
- The secure world is Trustonic's Kinibi (`CONFIG_TRUSTONIC_TEE_SUPPORT=y`, version 500, the `tee_a` partition), with MediaTek's GenieZone hypervisor (`gz_a`). The `_tee` in `gf_spi_tee` is the vendor's name for a driver whose sensor reads happen in the TEE: the Android kernel only powers the sensor and passes its interrupt on, and the matcher, a trusted application in Kinibi, reads the sensor itself over SPI.

**How to identify it** (not done): read the `dtbo_a` partition from the phone's eMMC, read-only (Storage's eMMC driver already reads another partition, `misc`, for the boot slot; a developer request over USB would carry the bytes to the Mac), and find the fingerprint node: its `compatible`, its SPI controller, its interrupt, reset GPIO and supply. With those, the part's ID register can be read over SPI. Powering a rail or driving a GPIO the overlay has not named is not safe on the phone people use, so nothing was tried.

## What fingerprint unlock would need

**1. The sensor driver.** A Biometric component (an seL4 process) that alone maps the sensor's SPI controller, receives its interrupt (an EINT, as Touch's is), drives its reset GPIO and asks Power for its supply. The command set is the supplier's. FPC's and Goodix's protocols for these sensors are not published; under Android they live in the trusted application and a closed HAL.

**2. The matcher.** Under Android it is the supplier's binary inside Kinibi. Open matchers exist (NIST's NBIS `bozorth3`, public domain; SourceAFIS, Apache-2.0, in Java and .NET) but are built and measured for full fingerprints at 500 dpi, not the small area these sensors capture; their false accept rate on such images is unknown and would have to be measured on many people's fingers before shipping.

**3. Protected templates.** Templates must not be readable or replaceable by anything but the matcher.

**4. Liveness.** A matcher without spoof detection accepts a printed or moulded fingerprint.

## A design with the matcher in a trusted component

Without the TEE, the trusted component is an seL4 process, as Display is for the passcode:

- **The Biometric process** owns the sensor (above), captures, extracts features and matches. It gives Display one answer, match or no match, through an endpoint only Display has, and never gives anyone an image or a template.
- **Display decides**, under the rules below: enrolment on the trusted UI, the passcode first after every restart, the passcode again after five failed matches, after a time without the passcode, and for any change to the passcode or the enrolled fingers. It counts the failed matches itself.
- **Templates live in `/data`**, under the volume key, in files Storage serves to the Biometric process alone (Storage already serves Display nothing but the key block, [mount.rs](../services/storage/mount.rs) `may`). They can only be read after the first passcode of a boot has opened the volume. The volume stays open while the screen is locked (Storage holds its key; the lock screen checks the passcode by unwrapping the key again, [encryption at rest](encryption-at-rest.md)), so a fingerprint releases no key: a match only lets Display take the lock screen away. A fingerprint can never open `/data` on a phone that has just started.
- **What it protects against:** apps and the Open Runtime (they never see the sensor, a capture or a template), and someone with the eMMC who does not know the passcode (the templates are under the volume key).
- **What it does not:** a compromised Display or Biometric process; someone with the eMMC and the passcode (they have `/data` anyway; the handset's root key is not bound to hardware); a lifted or moulded fingerprint (no liveness).

## Is it feasible without the TEE

**Not today.** In order:

1. **The sensor may not be reachable at all.** If its SPI controller is the secure world's (what a `_tee` driver means: MediaTek's access control can make a controller answer the secure world only), VioletOS cannot read the sensor. The only reader is then the vendor's trusted application, and using it means a Kinibi client in a VioletOS component (Trustonic's normal-world driver is GPL in the vendor kernel; the trusted application's commands are not public), the application from the phone's vendor partition, signed by keys we do not have, and a way for its answer to reach Display that a compromised Open Runtime cannot forge. That is the TEE route; nothing of it exists.
2. **If the controller is the normal world's,** the design above can be built, but the sensor protocol must be worked out from a closed driver, the part is not even known yet (FPC or Goodix), and no open matcher has been shown to be accurate enough for these sensors.
3. **It cannot be tested here.** QEMU has no fingerprint sensor; every test needs this phone, its sensor answering, and many people's fingers to measure false accepts.

The first step costs no risk to the phone: read `dtbo_a` and identify the part and its bus. The second is a read-only check, with the controller's clock known to be on, of whether its registers answer from the normal world.

## What face unlock would need

- The front camera brought up (its sensor, power sequence and tables are different from the rear one).
- A face matcher running on the device, and somewhere protected to keep its templates.
- A single ordinary camera has no depth. Face unlock from one is a convenience that a photograph can defeat, and would weaken the passcode it sits beside.

## A weak biometric is worse than none

An unlock that a photograph or a lifted print defeats lowers the phone's security below the passcode alone. Whatever is built must keep to the rules below.

## If the hardware becomes available

The rules a future biometric would have to follow, so it can be added behind the existing lock without weakening it:

- The passcode stays the root credential. A biometric is only a faster way back in.
- After every restart the first unlock is the passcode. No biometric before it.
- The passcode is required again after a set number of failed biometric attempts, after a set time without it, and for changing the passcode or any biometric.
- Biometric attempts go through the same attempt limiter as the passcode.
- Templates never leave protected storage, and no app sees a raw capture.
- Enrolment happens on the trusted system UI.

None of this is implemented on the Moto G Pure. Its lock takes only a passcode today.

## What must stay true in the product on the Moto G Pure

- Settings offers no fingerprint or face option.
- Nothing describes the device as having biometric unlock.
