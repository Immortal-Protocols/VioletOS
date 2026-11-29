# Bluetooth host

VioletOS's Bluetooth LE host: HCI, L2CAP, the Security Manager (LE Secure Connections pairing and bonding), ATT and GATT (client and server), HID over GATT, and the app interface `/dev/violet/bluetooth`. The code here is plain Rust with no hardware in it: H4 packets in and out, time and random bytes handed in, text lines to and from its clients, the bond store as bytes.

| File | What it holds |
| --- | --- |
| [host.rs](host.rs) | The host: links, the commands it gives the controller, L2CAP reassembly and fragmentation, the LE signalling channel, the app interface's lines, pairing, bonds, HID devices, the store's format. |
| [smp.rs](smp.rs) | The Security Manager on one link, both roles. |
| [crypto.rs](crypto.rs), [crypto.c](crypto.c) | AES-CMAC, f4, f5, f6, g2, h6, ah; P-256 key pairs and Diffie-Hellman from BearSSL (constant-time `aes_ct` and `ec_prime_i31`, already in the Open Runtime for Violet Shield's signatures). |
| [gatt.rs](gatt.rs) | The phone's attribute server (GAP, GATT and the apps' services) and the client procedures. |
| [hid.rs](hid.rs) | Report maps, reports, keyboards' keys and text (US layout), mice. |
| [text.rs](text.rs) | Hex, decimal and addresses for the lines. |
| [classic/](classic/mod.rs) | BR/EDR profiles, host-tested only (below). |

## Where it runs

In the Open Runtime (component 24), as one client of the HCI multiplexer that already lives there ([runtime/open/hcimux.rs](../../runtime/open/hcimux.rs)). [runtime/open/bluetooth.rs](../../runtime/open/bluetooth.rs) feeds it behind a narrow `Edge` trait (the multiplexer, the random generator, `/data/.bluetooth`, the log), so the integration tests build that file unchanged; [runtime/open/btlink.rs](../../runtime/open/btlink.rs) is the Open Runtime's side of the edge and the device node.

Slot 23 stays reserved for a Bluetooth service of its own. It is not used yet because:

- the controller is reached through two pages Radio shares with the Open Runtime ([targets/moto-g-pure/bt.rs](../../targets/moto-g-pure/bt.rs)), and the multiplexer is in the Open Runtime; Radio has no room (about 1.8 KiB of RAM spare);
- a separate process costs a package, its own allocator and an IPC protocol, and the handset's catalog had 60 KB free. Even in the Open Runtime the host is about 66 KB of code, so this change raised the handset's catalog bank from 1.25 MiB to 1.4375 MiB ([system/package-manager/README.md](../../system/package-manager/README.md));
- the host's boundary is already the one a process would have: H4 packets, lines and a store. Moving it means mapping the HCI pages into slot 23 instead of the Open Runtime and carrying the lines over IPC. The network bridge (component 28, [services/net](../net/README.md)) moved the socket pages the same way on AArch64; what slot 23 still needs is listed in the [Open Runtime's README](../../runtime/open/README.md#not-done-yet).

The host holds the multiplexer's place only while something needs it: an open `/dev/violet/bluetooth`, a link, or a bonded keyboard or mouse to wait for. The controller itself runs only while Radio runs the connectivity chip, so Bluetooth still needs Wi-Fi joined (or Phone Internet hosted).

## Pairing and bonds

- **LE Secure Connections only.** A peer that offers only legacy pairing (whose keys a passive listener can recover) is refused with Authentication Requirements (0x03), and so are keys shorter than 128 bits, a peer in the specification's debug mode, a public key that is not on P-256 (BearSSL refuses it: the invalid-curve attack) and our own public key sent back.
- The phone is DisplayYesNo with MITM: **numeric comparison** with phones and computers, **passkey entry** with keyboards (the phone shows six digits, the keyboard types them), **Just Works** with devices that have no display or keys.
- **Every pairing is confirmed on the trusted UI.** Display draws the prompt (PAIR WITH, the device's name, the six digits, CANCEL and PAIR) over the app in front, owns its touches and hands back only the answer ([system/compositor](../../system/compositor/README.md), `CAP_PAIR`). No app sees the digits or can answer. Just Works is confirmed too, so an app cannot pair a device silently. A pairing while the phone is locked, asleep, with the passcode pad up or with no app on screen is refused at once; while a consent prompt is up it waits (at most until SMP's 30 s timeout) and is shown after that prompt is answered; if the app in front leaves while the prompt is up, the prompt goes and the pairing fails. A pairing that times out, or whose connection never holds, ends with `pair-failed` to whoever asked.
- **A pairing never takes over another bond.** A device that is bonded already (by its address, an address its IRK resolves, or the identity address it sends during key distribution) is paired again only from Settings, and never more weakly (Just Works over numeric comparison or a passkey). Anything else is refused with Key Rejected (0x0e) before the user is asked, or, when only the identity it sends gives it away, after: then no bond is written and the link is dropped. A new key never inherits the old bond's HID mark; Settings' discovery sets it again. So a device that lost its keys for the phone is forgotten in Settings first, then paired again.
- **Bonds** (the identity address, the LTK, the peer's IRK, whether a MITM was excluded, whether it is a HID device, the name) are kept in `/data/.bluetooth`, a runtime dot file: no app can open, list or rename it, and Storage keeps `/data` encrypted at rest. The phone's own IRK is there too. Nothing is read or written until `/data` is open, so a store is never written over unread.
- **This side's address** is the controller's public address (on this handset the unprogrammed `00:00:46:76:63:01`, the same on every unit), and it is the identity the phone hands out when it bonds. Bitchat's random address is its own.

## HID over GATT

A device paired from Settings that serves the HID service (0x1812) becomes the system's (an app's own `secure` never makes one): the host reads its report map and Report References, subscribes to its input reports and, after a restart or when it comes back into range, connects to it by itself (it scans while a bonded HID device is away, and resolves a resolvable private address with the bond's IRK).

- **Reports count only over an encrypted link.** An unencrypted peer cannot type.
- **No app reaches a keyboard or mouse.** An app's `connect` to a bonded HID device is refused (`error not allowed`), and a connection of an app's that reaches one anyway (a resolvable address) is handed to HID. When a bonded HID device that is away advertises again while an app's connection attempt is pending, the app's attempt is cancelled (`error connect busy ADDR`) and for 2 s apps' new attempts wait (`error busy`), so the keyboard reconnects first. On any link, an app's discovery never lists the HID service, its characteristics or descriptors, and the app may not read, write or subscribe to them; an ordinary app's `read`, `write`, `send` and `subscribe` take only handles inside a service its own `discover` found (so a report cannot be reached by guessing its handle), and it hears notifications only from those.
- **Keys go to the app in front**, as `/dev/violet/events`: KEY_DOWN and KEY_UP with code `0x100 | usage` (keyboard page) or `0x1000 | usage` (consumer page), EVENT_TEXT (8) with the character typed, EVENT_POINTER (9) for mice.
- **A Bluetooth keyboard never types on the lock screen, the passcode pad or a prompt.** While system UI covers the screen (or the open apps are not in front) its keys go to no one and are not queued. The passcode is typed on the glass only. This is deliberate: a keyboard that paired once could otherwise try passcodes at the rate it types, and a spoofed keyboard (after a bond leaked) could unlock the phone. Display's own keyboard and pad remain the only way to unlock.
- The shared on-screen keyboard's text fields take a Bluetooth keyboard too (`violet::keyboard::from_event`: characters, Backspace, Enter): Settings' Wi-Fi password and bitchat's message box.

## `/dev/violet/bluetooth`

Each write is one or more lines; each read returns one line. An app needs the `bluetooth` capability: the boot image's apps by their manifest, an app Violet Agent installed after the user says yes on the trusted UI's prompt (USE BLUETOOTH). Raw HCI (`/dev/violet/hci`, capability `hci`) is now for the image's apps only: bitchat keeps it.

Commands:

| Line | Does |
| --- | --- |
| `status` | `status ready|starting|down ADDR links=N bonds=N` |
| `scan on`, `scan off` | `adv ADDR RSSI KIND HEX` for every advertising report (KIND 0 connectable, 4 scan response; HEX the AD structures) |
| `connect ADDR`, `cancel` | `connected LINK ADDR central`, or `error connect ADDR` (`error connect timeout ADDR` after 15 s, `error connect busy ADDR` when a bonded keyboard comes back first); a connection the controller fails to establish (0x3e, common on this handset) is tried twice more; a bonded keyboard or mouse: `error not allowed` |
| `disconnect LINK` | `disconnected LINK REASON` |
| `discover LINK` | `service LINK START END UUID`, `char LINK VALUE PROPS UUID`, `desc LINK HANDLE UUID`, `discovered LINK` |
| `read LINK HANDLE` | `value LINK HANDLE HEX` (long values with Read Blob, up to 512 bytes); for an ordinary app, after `discover` and inside a service it found (else `error not allowed: ...`) |
| `write LINK HANDLE HEX`, `send LINK HANDLE HEX` | with response (`written LINK HANDLE`) or without |
| `subscribe LINK HANDLE notify|indicate|off` | after `discover`; then `notified LINK HANDLE HEX`, `indicated ...` |
| `secure LINK` | encrypt with the bond's key, or pair (the trusted UI asks): `encrypted LINK 1`, `paired ADDR` or `pair-failed ADDR REASON`. Bonds are the phone's, not one app's: an app's link to any bonded device that is not HID is encrypted with the bond's key (on a central link, at once), as on Android. |
| `service UUID`, `char UUID [r][w][n][N][i] [encrypted]`, `set HANDLE HEX` | the app's GATT service on the phone (removed when the app closes the device); peers' writes come as `write LINK HANDLE HEX`, subscriptions as `subscribed LINK HANDLE BITS` |
| `notify LINK HANDLE HEX`, `indicate ...` | to a peer that subscribed |
| `advertise [NAME] [UUID]`, `advertise off` | connectable advertising; a central's link is the app's |

Only for an app with the system capability (Settings): `bonds` (`bond ADDR hid|device authenticated|unauthenticated NAMEHEX` lines, then `bonds N`), `pair ADDR`, `forget ADDR`, `features` (the controller's LMP features and whether it does BR/EDR), `inquiry` (a BR/EDR inquiry: `inquiry ADDR CLASS`, `inquiry done N`), `trace on|off` (every L2CAP PDU and HCI event in the log; SMP's key distribution PDUs only by code and length, never the keys).

Places: 8 clients at once, at most 2 per app, and ordinary apps leave the last 2 for the system's clients (Settings, the USB client), so one app cannot keep Settings out. A place that closes keeps nothing for whoever opens it next: a pairing it asked for goes on without it (a keyboard paired from Settings still becomes the system's), a connection attempt it had pending is cancelled.

An app sees only its own links. Another app's link, a HID device's and Settings' pairing links are not visible to it.

Over USB (the developer's cable only, and never while the phone is locked: sysui.rs refuses `bt` then): `build/moto-package "open-run=@sys bt LINE"` gives the host a line from a system client of its own; what it hears is logged as `bt-usb: ...` (`build/moto-package open-log`), advertisers once each. `then LINE` and `after LINE` queue a line for the next link that holds (its MTU exchange answered) or finishes discovery, with `$` for its number: the cable is slower than a peer that drops an idle link. `close` ends that client.

## Classic (BR/EDR): A2DP and HFP

On the handset the controller is dual-mode and BR/EDR works at the HCI level: its LMP features say BR/EDR is supported, and an inquiry from VioletOS found a BR/EDR device in the house (November 28, 2026). What is not there:

- **No BR/EDR links through the multiplexer.** hcimux.rs tracks LE links only (BR/EDR Connection Complete goes to system clients, and ACL to an untracked handle is refused), and the host has no BR/EDR connection set-up or Secure Simple Pairing (IO Capability Request, User Confirmation Request).
- **No audio path.** A2DP needs SBC frames fed from Audio's PCM; HFP needs SCO, which on the MT6765 runs over the connectivity chip's PCM interface to the audio front end, not set up by Audio or Radio.
- **No A2DP or HFP device of ours to test against** on the desk.

So [classic/](classic/mod.rs) has the profiles as state machines, tested on the host only and not built into the image:

- [l2cap.rs](classic/l2cap.rs): BR/EDR L2CAP signalling (connect, configure with the MTU, disconnect, information requests) in basic mode.
- [avdtp.rs](classic/avdtp.rs): AVDTP signalling (discover, capabilities, configuration, open, start, suspend, close, abort), stream endpoints and their states, the initiator's set-up with the best common SBC configuration, A2DP media packets (RTP and the SBC payload header).
- [sbc.rs](classic/sbc.rs): an SBC encoder and decoder. Frame format, CRC-8, bit allocation and quantization are A2DP Appendix B's; the filter bank has the specification's structure with a computed (Kaiser-windowed sinc) window, because the specification's tabulated window is not in this repository. ffmpeg's SBC decoder, an independent implementation, decodes its output: a 1 kHz tone at 44.1 kHz, 8 subbands, 16 blocks, bitpool 53 comes back at 57.5 dB SNR (stereo and joint stereo), a 700 Hz tone at 32 kHz with 4 subbands and bitpool 31 at 40.3 dB ([check_sbc.sh](classic/check_sbc.sh); not in any make target: it needs ffmpeg).
- [rfcomm.rs](classic/rfcomm.rs): RFCOMM frames with TS 07.10's FCS, the multiplexer on DLCI 0, PN and MSC, one data channel, without credit-based flow control.
- [hfp.rs](classic/hfp.rs): HFP 1.8's service level connection in both roles (BRSF, BAC, CIND, CMER, CHLD) and the gateway's +CIEV. No calls (VioletOS has no cellular modem) and no SCO.

## Tests

`make test-unit` runs them, in [tests/integration](../../tests/integration/README.md):

- [scenarios/bluetooth.rs](../../tests/integration/scenarios/bluetooth.rs): AES-CMAC against RFC 4493; P-256 keys and the DHKey, f4, f5, f6, g2, h6 and ah against the Core specification's sample data (v5.4 Vol 3 Part H Appendix D, Vol 2 Part G 7.1.2); a pairing traced against that data (the LTK the phone encrypts with is the specification's); legacy (either role), short keys, debug keys, off-curve keys, our own key sent back, a confirm that does not match, a wrong DHKey check and a no refused; then the shipped host and multiplexer over a fake controller with remote hosts on its air ([tests/integration/bluetooth](../../tests/integration/bluetooth/mod.rs)): scanning, connecting, discovery, reads (long ones too, over 27-byte ACL fragments), writes, notifications, another app shut out of a link; the phone as a GATT server with an encrypted characteristic and a central pairing for it; Settings pairing by numeric comparison (both sides show the same digits), the bond surviving a restart (the reconnection encrypts with the stored key, no prompt) and forgetting; a refused pairing keeps no bond; a keyboard paired by passkey typing "hi!", reconnecting by itself after going out of range and after a restart; connections that fail to be established tried again; HID report maps (a keyboard, consumer keys and a mouse in one map); the BR/EDR probe; raw HCI only for the image's apps and the `bluetooth` capability asked of an installed app; the bond store hidden from apps; the pairing prompt through the shipped Display and trusted_ui.rs's gate (`prompt_gate`, from Display's state word: shown over the app in front, answered by Display's button, waiting behind a consent prompt, refused with the screen off, the passcode pad up or the phone locked, withdrawn when the app leaves); no Bluetooth keyboard input under the lock screen, the pad or a prompt; an app refused a bonded keyboard's link, its connection giving way to the keyboard's return, the HID service hidden from an app's discovery and its handles refused, an app's own pairing of a keyboard not making it the system's; a pairing that would replace a bond from outside Settings, or more weakly, refused before the prompt; SMP's timeout and a pairing whose connection never holds reported to Settings; a closed client's place inheriting nothing, places per app; the trace logging no keys.
- [scenarios/classic.rs](../../tests/integration/scenarios/classic.rs): the classic profiles above (two instances against each other, with the specifications' bytes and text where they give them).

## What was checked on the handset

On the XT2163DL, AArch64 image, November 28, 2026, with this Mac as the peer (`make bitchat-peer`, `build/BitchatPeer.app --gatt` and `--central`). The first session's logs are build/olog.txt, paired-log.txt, central.log, peer.log and bitchat.log; the session after the review's fixes (the image from those fixes, 19:55 to 20:01) kept build/review-ready-olog.txt, review-central-olog.txt, review-gatt.log and review-bitchat-peer.log (build/ is not committed: the logs hold the room's advertisers).

- The host starts and reads its bond back from `/data/.bluetooth` after a new flash: `bluetooth: host ready 00:00:46:76:63:01/p acl=251 br/edr=supported bonds=1`, `bt-usb: bond d0:11:e5:29:c5:17/p device authenticated` (review-ready-olog.txt).
- Scanning hears the room's advertisers (olog.txt).
- As central, with the Mac's GATT server (review-central-olog.txt, review-gatt.log): the first attempt ended with a supervision timeout (0x08), the next held; the link encrypted with the stored bond's key with no prompt (`bt-usb: encrypted 512 1`), MTU 247, discovery found the Mac's services, the host read "hello violet" (`value 512 27 68656c6c6f2076696f6c6574`), subscribed, got "notify from mac" (`notified 512 27 ...`), wrote (the Mac printed `write 6869`) and read the Mac's encrypted characteristic (`value 512 31 736563726574206f6b`, "secret ok").
- As peripheral (paired-log.txt): the Mac connected to a service the USB client served, read its encrypted characteristic, macOS started LE Secure Connections pairing, the trusted UI showed the prompt (`trusted ui: pairing prompt`), the user confirmed on both screens (`trusted ui: pairing confirmed`), the link encrypted, the keys were exchanged (`bluetooth: paired d0:11:e5:29:c5:17/p`) and the Mac read, subscribed and wrote. After a restart the Mac reconnected and read the encrypted value with no prompt (central.log: `value 6261636b error nil`).
- Bitchat (raw HCI) still chats with the Mac peer, after the fixes too (review-bitchat-peer.log: `PASS: verified announce from the phone, posted`; the phone logged `bitchat: <macpeer> hello from the Mac`).
- The controller says it does BR/EDR (`bt-usb: features bf3e8dfedbff5b87 br/edr=supported`). A BR/EDR inquiry runs; the one after the fixes found no device (`BR/EDR inquiry done, 0 devices`). The first session's inquiry that found one device, and its `host ready ... bonds=0`, were seen in the terminal only.

Not checked on the handset: a BLE keyboard or mouse (none here we own; HID and the rules that keep apps from one are host-tested), the phone pairing *as central* with the Mac (macOS answers a central's Pairing Request with Pairing Failed 0x08, unspecified: paired-log.txt ends `pair-failed d0:11:e5:29:c5:17/p 08`), the USB `bt` command refused while locked (the phone was not locked; sysui.rs's rule is host-tested), Settings › Bluetooth driven by touch (it is drawn and host-tested; the USB bench taps did not open it), A2DP and HFP (above).

## Limits

- No LE privacy for this side (no resolvable private address of its own), no LE Data Length or PHY updates asked for, no LE credit-based channels (refused), no Signed Write, no GATT caching or Service Changed indications when apps add or remove services.
- One connection attempt at a time, legacy advertising and scanning only (the multiplexer's rules: one advertiser).
- The trusted UI's prompt carries only what the Open Runtime gives Display: a compromised Open Runtime could still pair without asking (the same limit as consent prompts).
