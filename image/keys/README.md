# Package signing keys

Every VioletOS package (VPK2) carries an ECDSA P-256 signature over its header, image, security version and target ([sign.py](../packages/sign.py)). The supervisor runs a package only if a key pinned in its boot image signed it ([verify.rs](../../system/package-manager/verify.rs)). Two kinds of key exist for packages, with different IDs so one can never stand in for the other.

| Key | ID | Where the private half lives | Pinned in |
| --- | --- | --- | --- |
| Developer | 2 | `build/sel4/<target>/developer-signing.pem`, generated on the first build of that target on this machine, mode 0600, never checked in | Developer images (the default build) only |
| Release root | 1 | Outside this repository (an offline machine or an HSM) | Release images; also developer images, when the public key file exists |

Key ID 3 is neither: it marks a full-system update that the phone's owner built, whose manifest carries its own public key. It is never pinned in an image and never valid for a package, and such an update installs only after the person approves it on the phone's screen ([the package manager's notes](../../system/package-manager/README.md#full-system-updates-ota)).

## Vulkan games

Both local and release phone images with Vulkan support pin the distribution key in [vulkan-games.pub.pem](vulkan-games.pub.pem). The GPU service checks this key first. The key for GPU programs is separate from the keys for OS packages.

A phone owner can also approve one developer key in **Settings → Your Mac → Mac developer games**. The compiler creates the key on the Mac user’s first game build. [Set up local games](../../docs/vulkan/phone-games.md#approve-games-from-your-mac) explains how to check its fingerprint. Pairing alone grants no GPU access.

The Mac sends the public point over the authenticated phone link. Only the built-in Agent can offer it. Only foreground Settings on an unlocked phone can approve it after a local tap. Approval binds the public point to the peer identity and the random identifier for this pairing. Open Runtime checks the saved record for each load and passes the additional public key to the GPU service for that one client and target. It never accepts a key from the game. Turning off the switch, changing keys or unpairing ends developer game sessions. Pairing again requires new approval. Production games remain available.

A release's games are signed with `VIOLET_RELEASE=1` and one of two settings, like the release root's below: `VIOLET_GAMES_SIGNING_KEY`, a PEM private key, or `VIOLET_GAMES_SIGN_COMMAND`, a command that reads the bytes on standard input and writes a DER ECDSA-SHA256 signature to standard output. The signer stops with neither, with both, or if the signature does not verify under the key a release image pins. Setting either one in a developer build is an error.

```sh
# a full-screen game: its shader is compiled again and compared, then signed
VIOLET_RELEASE=1 VIOLET_GAMES_SIGN_COMMAND='...' python3 tools/vulkan/app-trust/sign.py CAPTURE NEW.vks
# a recorded mesh program that the key in OLD.pub.pem already signed
VIOLET_RELEASE=1 VIOLET_GAMES_SIGN_COMMAND='...' python3 tools/vulkan/app-trust/sign.py --resign OLD.vkm --from OLD.pub.pem NEW.vkm
```

The build writes the key it pinned into `package-keys.json` (`vulkan_games`: the point, its SHA-256, where it came from and whether it is a known development key) and stops if the finished image names another. The release root signs a Moto G Play image only if its games key is the committed one. An image built with `VIOLET_TURNIP_PLAY=0` has no games key: set that when signing it too. `tools/publish_ota.py` also refuses an image and a `package-keys.json` that disagree. `VIOLET_GAMES_PUBLIC_KEY` names another public key for a rehearsal; nothing is published to RC or production while it is set.

The release key is the project's production games key, public fingerprint (SHA-256 of its point) `2f504731a29359d5…`. Its private half never enters a repository. If the key is lost, every game and the image must be signed again with a new one. A program's signature names no app, no version and no expiry, and one program cannot be revoked.

Changing the pinned distribution key requires signing older distribution games again. [resign_bundle.py](../../tools/vulkan/app-trust/resign_bundle.py) signs packaged games again, and [games_handoff.py](../../tools/signing-rehearsal/games_handoff.py) also checks them.

The key before it was one Mac's development key (`a1015bb9…`). It stays in `DEVELOPMENT_GAMES_KEYS` ([sign.py](../packages/sign.py)) so that no later image can go back to it: the build and the publisher say so, and `--channel prod` refuses the image.

The GPU's own register protection is not set up either, so this signature is what keeps a game from sending commands of its own ([handset driver](../../docs/vulkan/handset-driver.md)).

## Developer builds

`make qemu-image` and `make moto` sign every package with the developer key and pin its public half. Nothing needs to be configured. A package built on another machine, or after the key file was deleted, is refused by an older image: rebuild and flash the image, or keep the key file. CI generates a new developer key on every run.

A developer image is not a production image: anyone with that build directory can sign packages for it.

## Release builds

```sh
VIOLET_RELEASE=1 VIOLET_SIGNING_KEY=/secure/release-root.pem make moto
```

A release build pins only the release root's public key, read from `image/keys/release-root.pub.pem` (or the file named by `VIOLET_RELEASE_PUBLIC_KEY`), and signs with `VIOLET_SIGNING_KEY`, a PEM private key, or with `VIOLET_SIGN_COMMAND`, a command that reads the bytes to sign on standard input and writes a DER ECDSA-SHA256 signature to standard output (for a key that stays in an HSM). The build stops if the public key is missing, if there is no way to sign, or if a signature it gets does not verify under the pinned key. A release image contains no developer key, so it refuses developer-signed packages, and it has no USB activation without confirmation on the handset. USB Diagnostics, which is only ever replaced through that USB path, therefore cannot be updated in a release image except by a new boot image.

`VIOLET_RELEASE` must be exactly `1` for a release. Any other value except unset, empty or `0` stops the build (`VIOLET_RELEASE=true` is an error, not a developer build), and so does `VIOLET_SIGNING_KEY` or `VIOLET_SIGN_COMMAND` without `VIOLET_RELEASE=1`. The image build ends with a line that says which it made, for example `Package signing: DEVELOPER image, not for release. Trusts: developer (ID 2); ...`, and `package-keys.json` beside the image records the same.

The Release Root public key is committed at `image/keys/release-root.pub.pem`; its private half is held outside this repository. To rotate or generate a fresh key pair:

```sh
openssl ecparam -name prime256v1 -genkey -noout -out release-root.pem   # keep offline
openssl ec -in release-root.pem -pubout -out image/keys/release-root.pub.pem
```

Who holds the private key, how releases are signed with it and how it would be replaced are decisions this repository cannot make. There is one root key and no revocation list: retiring a key means shipping a boot image that pins a different one.

## What the signature does not cover

The boot image itself (loader, kernel, supervisor, the pinned keys and the factory catalog) is not verified by anything while the handset's bootloader is unlocked. Whoever can flash the boot partition can replace the keys. Package signatures stop a compromised service, the USB host or a tampered catalog bank from running unsigned code; they do not stop someone who can flash the phone.
