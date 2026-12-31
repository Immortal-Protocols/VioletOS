# Cellular

VioletOS has no cellular radio support. It cannot place or receive calls, send or receive SMS, or reach emergency services. This page says what exists, what a standalone cellular phone would need, and why this project cannot build or test most of it.

**VioletOS on the Moto G Pure must not be described as a phone replacement.** It has no way to call an emergency number.

## What exists

- **Phone Internet.** The handset hosts a WPA2 Wi-Fi network. An iPhone running [Violet Relay](../companion/ios/README.md) joins it and relays the handset's TCP connections over its own cellular data, through an encrypted link that both sides authenticate. TLS runs end to end from VioletOS inside that; for a TLS connection the iPhone sees the host's name and encrypted bytes. See [how it is protected](#how-phone-internet-is-protected) and the [relay plan](cellular-relay-plan.md).
- **Wi-Fi** as a station: WPA2-Personal on the phone; WPA3-Personal and WPA2/WPA3-Enterprise are host-tested only.

That is all. Data depends on a second phone with its own SIM and plan.

## What does not exist

| Capability | State |
|---|---|
| Baseband driver | None. No code in this repository talks to the MT6765's modem (CCCI). |
| Modem firmware loading | None. `md1img`, `nvdata`, `nvcfg`, `protect1` and `protect2` are never read or written. |
| SIM | None. No card reader, no PIN handling, no carrier profiles. |
| Mobile data | Only through the iPhone relay. |
| Voice | None. |
| SMS | None. |
| Emergency calls (E911) | None. |
| Emergency alerts | None. |

## What the modem is on this phone

All of this is read from the stock firmware for this build (S3RHS32.20-42-13-2-3-2: its `boot.img` device tree, kernel configuration and ramdisk, and the partition list in its `flashfile.xml`); none of it has been touched on the phone.

- **The modem is inside the SoC.** MediaTek's MD1, an LTE modem with its own processor and DSP (`mediatek,md_generation = <0x1895>`, the 6293 generation; `CONFIG_MTK_MD1_SUPPORT=9`, `CONFIG_MTK_ECCCI_C2K=y` for CDMA2000 interworking). Its power comes from the PMIC's `vmodem` buck. The SIM interface is the modem's, not the application processor's.
- **The interface to it is CCCI.** The vendor kernel's ECCCI driver (`CONFIG_MTK_ECCCI_DRIVER`, `CONFIG_MTK_ECCCI_CLDMA`) talks to the modem through CLDMA queues (`mddriver@10014000` and `0x1021b000`, interrupt 0xa5) and the CCIF mailboxes (`ccifdriver@10209000` and `0x1020a000`, interrupts 0x94 and 0x95), with a shared memory region the bootloader reserves for it. Above that are CCCI's ports (AT commands, the radio interface layer's channels, `CONFIG_MTK_NET_CCMNI` network devices for data) and MediaTek's radio interface protocol, which Android reaches through closed vendor libraries (`mtkrild` and its RIL). Call audio runs between the modem's DSP and the audio front end (`mt_soc_pcm_voice_md1`), not through the PCM path Audio drives today.
- **The modem's firmware** is its own partition (`md1img`, flashed from the factory package), loaded by the vendor kernel into the reserved region; on production phones MediaTek's secure boot checks its signature on the way in. Its calibration lives in `nvdata`, `nvcfg`, `protect1` and `protect2` (the factory radio calibration and the IMEI), served to the modem on request by a vendor daemon. VioletOS replaces only `boot_b`: none of these partitions is read, and they must stay untouched (a damaged `nvdata` or `protect` partition can leave the phone without a valid IMEI or calibration).

## What blocks native baseband use

**1. The interface.** VioletOS has no CCCI driver. One would be an seL4 component that owns the CLDMA and CCIF registers and their interrupts, powers the modem's domain, loads `md1img` into the reserved region the way the vendor kernel does (through the same signature check), and answers the modem's requests for its calibration. The transport is in the vendor kernel's source (GPL), so it can be read; the protocol above it (the RIL's messages, the NVRAM requests, the modem's boot handshake) is MediaTek's and is not documented publicly. Every step can only be tried on the phone, where a mistake in the modem's power sequence or its NVRAM is the user's radio calibration and IMEI.

**2. Voice.** US carriers have shut down their 2G and 3G voice networks, so a call is VoLTE: an IMS stack (SIP signalling, IPsec to the carrier's P-CSCF, AKA authentication with the SIM), RTP with AMR-WB or EVS, and carrier-specific settings. On this phone Android's IMS stack is MediaTek's and runs partly in the modem and partly in closed vendor services. An open IMS stack that a US carrier accepts on a device does not exist.

**3. SMS.** Over LTE, SMS is carried over IMS or over the LTE core's NAS signalling (SGs), both from the modem; there is no SMS without the modem interface above.

**4. Emergency calls (E911).** A device that offers calls in the US must place 911 calls, even without a SIM or with no service plan, deliver the caller's location to the standard the FCC sets for carriers (47 CFR Part 9: horizontal and vertical accuracy, dispatchable location), and support text to 911 and real-time text where the carrier does. Handsets must also receive Wireless Emergency Alerts (47 CFR Part 10) and meet hearing aid compatibility rules. Location for E911 uses the modem's network positioning and the GNSS receiver, which VioletOS does not drive either.

**5. Certification.** Transmitting on licensed bands needs the device authorised with the software that controls the radio (FCC equipment authorisation under Part 2, with Parts 22, 24 and 27 for the cellular bands and RF exposure limits), PTCRB certification for North American networks, and each carrier's own acceptance; a carrier will not activate voice on a device it has not accepted. The Moto G Pure's approvals cover Motorola's Android with MediaTek's modem stack. Software that drives the modem differently is outside them. The modem firmware itself would be unchanged, but its configuration, the IMS stack and the emergency calling behaviour are part of what is certified.

**6. Testing.** QEMU has no model of the modem. Anything beyond the CCCI handshake needs a SIM and a live network, and testing calls, emergency calls and RF behaviour properly needs a network test set or a shielded room. Placing a test call to 911 from uncertified software is not something to try.

## What the iPhone relay covers

[Phone Internet](cellular-relay-plan.md) gives the phone data, and only data:

| | Through the iPhone relay | Native on the Moto |
|---|---|---|
| TCP to the Internet | Yes: CONNECT requests to Violet Relay on the iPhone, inside an encrypted link on the phone's own WPA2 network; names are looked up on the iPhone; TLS runs end to end from VioletOS | No |
| UDP (DNS from apps, QUIC, the Agent's direct path) | No: the relay is CONNECT only | No |
| Calls, SMS, MMS | No | No |
| Emergency calls and alerts | No | No |
| A phone number, SIM identity | No: the iPhone's, which VioletOS never sees | No |

The relay works only while the iPhone is near, on, running Violet Relay and has cellular data; the iPhone's carrier sees an iPhone's traffic.

## How Phone Internet is protected

Everything comes from one pairing code, made by the handset's random number generator and typed once into Violet Relay: 20 characters, of which the first four name the network and the other 16 are 80 secret bits. The code itself is never sent. [relay_link.c](../targets/moto-g-pure/ip/relay_link.c) and [RelayPairing.swift](../companion/ios/App/RelayPairing.swift) derive the same keys from it.

- **Wi-Fi.** The network, `VioletRelay-XXXX`, is WPA2-Personal (CCMP) with a password derived from the code. The handset hosts no open network, and Violet Relay does not use one that iOS says has no password. It is not WPA3: the handset's access point does not offer it, and iOS lets an app give a password but not choose the security.
- **Link.** Inside the Wi-Fi, each connection starts with a Noise handshake (`Noise_NNpsk0_25519_ChaChaPoly_SHA256`) keyed by the code, with fresh keys for each connection. There is no proxy password. Someone who gets onto the Wi-Fi without the code can neither use the relay nor read or change what passes.
- **Reach.** Violet Relay listens and advertises only while the iPhone holds the handset's lease, `192.168.77.2`, and only at that address on its Wi-Fi interface.
- **Clock.** Radio takes the time from the iPhone over the link only. It refuses one from before VioletOS's own clock at the time Phone Internet was turned on, which is never earlier than the image's build. The time is for Radio's own certificate checks; apps' clock does not come from the iPhone.
- **Logs.** Violet Relay keeps visited hosts out of its public log and its status file.

**Versions.** VioletOS and Violet Relay must both be new enough for the link (Violet Relay 2.0). With an older one on either side nothing is relayed: Settings on the handset, or Violet Relay on the iPhone, says which to update. Neither falls back to the open network or the password that earlier versions used. A code from an earlier version (12 characters) has to be replaced: Settings shows a new one, and Phone Internet stays off until the iPhone has it.

What remains: a person who learns the code can join and use the relay until a new code is made. The iPhone sees the names of the hosts the handset connects to, and the contents of any connection that does not use TLS.

This has been tested on computers, not yet between a handset and an iPhone.

## What software can still do

All of it stays inside the relay design:

- Reconnect and status for the relay link.
- Showing the pairing code as a QR code, so that nobody types it ([VSP1](shield-pairing.md) is specified for the Shield's key; the relay's own pairing code is separate).
- A data-only modem over USB would still need a USB host stack VioletOS does not have, and would carry the same certification questions as soon as it is built into a product.

## What must stay true in the product

- No dialler, call screen or SMS app.
- Settings and any description of the device say "data through a paired phone", not "cellular".
- Nothing suggests the device can reach emergency services.
