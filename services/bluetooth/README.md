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
- the host's boundary is already the one a process would have: H4 packets, lines and a store. Moving it means mapping the HCI pages into slot 23 instead of the Open Runtime and carrying the lines over IPC.

The host holds the multiplexer's place only while something needs it: an open `/dev/violet/bluetooth`, a link, or a bonded keyboard or mouse to wait for. The controller itself runs only while Radio runs the connectivity chip, so Bluetooth still needs Wi-Fi joined (or Phone Internet hosted).

## Pairing and bonds

- **LE Secure Connections only.** A peer that offers only legacy pairing (whose keys a passive listener can recover) is refused with Authentication Requirements (0x03), and so are keys shorter than 128 bits, a peer in the specification's debug mode, a public key that is not on P-256 (BearSSL refuses it: the invalid-curve attack) and our own public key sent back.
- The phone is DisplayYesNo with MITM: **numeric comparison** with phones and computers, **passkey entry** with keyboards (the phone shows six digits, the keyboard types them), **Just Works** with devices that have no display or keys.
- **Every pairing is confirmed on the trusted UI.** Display draws the prompt (PAIR WITH, the device's name, the six digits, CANCEL and PAIR) over the app in front, owns its touches and hands back only the answer ([system/compositor](../../system/compositor/README.md), `CAP_PAIR`). No app sees the digits or can answer. Just Works is confirmed too, so an app cannot pair a device silently. A pairing while the phone is locked, asleep, with the passcode pad up, with no app on screen, or while another prompt is up is refused at once; if the app in front leaves while the prompt is up, the prompt goes and the pairing fails.
- **Bonds** (the identity address, the LTK, the peer's IRK, whether a MITM was excluded, whether it is a HID device, the name) are kept in `/data/.bluetooth`, a runtime dot file: no app can open, list or rename it, and Storage keeps `/data` encrypted at rest. The phone's own IRK is there too. Nothing is read or written until `/data` is open, so a store is never written over unread.
- **This side's address** is the controller's public address (on this handset the unprogrammed `00:00:46:76:63:01`, the same on every unit), and it is the identity the phone hands out when it bonds. Bitchat's random address is its own.

## HID over GATT

A device paired from Settings that serves the HID service (0x1812) becomes the system's: the host reads its report map and Report References, subscribes to its input reports and, after a restart or when it comes back into range, connects to it by itself (it scans while a bonded HID device is away, and resolves a resolvable private address with the bond's IRK).

- **Reports count only over an encrypted link.** An unencrypted peer cannot type.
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
| `connect ADDR`, `cancel` | `connected LINK ADDR central`, or `error connect ADDR`; a connection the controller fails to establish (0x3e, common on this handset) is tried twice more |
| `disconnect LINK` | `disconnected LINK REASON` |
| `discover LINK` | `service LINK START END UUID`, `char LINK VALUE PROPS UUID`, `desc LINK HANDLE UUID`, `discovered LINK` |
| `read LINK HANDLE` | `value LINK HANDLE HEX` (long values with Read Blob, up to 512 bytes) |
| `write LINK HANDLE HEX`, `send LINK HANDLE HEX` | with response (`written LINK HANDLE`) or without |
| `subscribe LINK HANDLE notify|indicate|off` | after `discover`; then `notified LINK HANDLE HEX`, `indicated ...` |
| `secure LINK` | encrypt with the bond's key, or pair (the trusted UI asks): `encrypted LINK 1`, `paired ADDR` or `pair-failed ADDR REASON` |
| `service UUID`, `char UUID [r][w][n][N][i] [encrypted]`, `set HANDLE HEX` | the app's GATT service on the phone (removed when the app closes the device); peers' writes come as `write LINK HANDLE HEX`, subscriptions as `subscribed LINK HANDLE BITS` |
| `notify LINK HANDLE HEX`, `indicate ...` | to a peer that subscribed |
| `advertise [NAME] [UUID]`, `advertise off` | connectable advertising; a central's link is the app's |

Only for an app with the system capability (Settings): `bonds` (`bond ADDR hid|device authenticated|unauthenticated NAMEHEX` lines, then `bonds N`), `pair ADDR`, `forget ADDR`, `features` (the controller's LMP features and whether it does BR/EDR), `inquiry` (a BR/EDR inquiry: `inquiry ADDR CLASS`, `inquiry done N`), `trace on|off` (every L2CAP PDU and HCI event in the log).

An app sees only its own links. Another app's link, a HID device's and Settings' pairing links are not visible to it.

Over USB (the developer's cable only): `build/moto-package "open-run=@sys bt LINE"` gives the host a line from a system client of its own; what it hears is logged as `bt-usb: ...` (`build/moto-package open-log`), advertisers once each. `then LINE` and `after LINE` queue a line for the next link that holds (its MTU exchange answered) or finishes discovery, with `$` for its number: the cable is slower than a peer that drops an idle link. `close` ends that client.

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

- [scenarios/bluetooth.rs](../../tests/integration/scenarios/bluetooth.rs): AES-CMAC against RFC 4493; P-256 keys and the DHKey, f4, f5, f6, g2, h6 and ah against the Core specification's sample data (v5.4 Vol 3 Part H Appendix D, Vol 2 Part G 7.1.2); a pairing traced against that data (the LTK the phone encrypts with is the specification's); legacy, short keys, debug keys and off-curve keys refused; then the shipped host and multiplexer over a fake controller with remote hosts on its air ([tests/integration/bluetooth](../../tests/integration/bluetooth/mod.rs)): scanning, connecting, discovery, reads (long ones too, over 27-byte ACL fragments), writes, notifications, another app shut out of a link; the phone as a GATT server with an encrypted characteristic and a central pairing for it; Settings pairing by numeric comparison, the bond surviving a restart (the reconnection encrypts with the stored key, no prompt) and forgetting; a refused pairing keeps no bond; a keyboard paired by passkey typing "hi!", reconnecting by itself after going out of range and after a restart; connections that fail to be established tried again; HID report maps (a keyboard, consumer keys and a mouse in one map); the BR/EDR probe; raw HCI only for the image's apps and the `bluetooth` capability asked of an installed app; the bond store hidden from apps; the pairing prompt through the shipped Display (shown over the app in front, answered by Display's button, refused while locked, withdrawn when the app leaves); no Bluetooth keyboard input under the lock screen, the pad or a prompt.
- [scenarios/classic.rs](../../tests/integration/scenarios/classic.rs): the classic profiles above (two instances against each other, with the specifications' bytes and text where they give them).

## What was checked on the handset

On the XT2163DL, AArch64 image, November 28, 2026, with this Mac as the peer (`make bitchat-peer`, `build/BitchatPeer.app --gatt` and `--central`):

- the host starts: `bluetooth: host ready 00:00:46:76:63:01/p acl=251 br/edr=supported bonds=0`;
- scanning hears the room's advertisers;
- as central: connected to the Mac's GATT server (the first attempt often ends 0x3e; the retry holds), MTU 247, discovered its six services, read "hello violet", wrote (the Mac printed it), subscribed and got its notification; a read of its encrypted characteristic gave Insufficient Authentication;
- as peripheral: the Mac connected to a service an app (the USB client) served, read its encrypted characteristic, macOS started LE Secure Connections pairing, the trusted UI showed the pairing prompt, the user confirmed on both screens, the link encrypted and the keys were exchanged (`paired`), and the Mac read the value, subscribed and wrote;
- the bond survived a restart: `host ready ... bonds=1`, the Mac reconnected and the link encrypted with the stored LTK with no prompt;
- bitchat (raw HCI) still chats with the Mac peer (`PASS: verified announce from the phone, posted`);
- a BR/EDR inquiry ran and found a device.

Not checked on the handset: a BLE keyboard or mouse (none here we own; HID is host-tested), the phone pairing *as central* with the Mac (macOS answers a central's Pairing Request with Pairing Failed 0x08, unspecified), Settings › Bluetooth driven by touch (it is drawn and host-tested; the USB bench taps did not open it), A2DP and HFP (above).

## Limits

- No LE privacy for this side (no resolvable private address of its own), no LE Data Length or PHY updates asked for, no LE credit-based channels (refused), no Signed Write, no GATT caching or Service Changed indications when apps add or remove services.
- One connection attempt at a time, legacy advertising and scanning only (the multiplexer's rules: one advertiser).
- The trusted UI's prompt carries only what the Open Runtime gives Display: a compromised Open Runtime could still pair without asking (the same limit as consent prompts).
