# bitchat over Bluetooth LE: the parts VioletOS speaks

This summary is what [apps/open/bitchat](../apps/open/bitchat/README.md) implements. It was read from the apps' source on November 25, 2026:

- `permissionlesstech/bitchat`, commit 04995f6. The main files are `BinaryProtocol.swift`, `BitchatPacket.swift`, `MessagePadding.swift`, `Packets.swift`, `BLEService*.swift` and `BLEAnnounceHandler.swift`.
- `permissionlesstech/bitchat-android`, commit f6bfcea.

## Link

- **Service** `F47B5E2D-4A9E-4C5A-9B3F-8E1D2C3A4B5C`. Debug iOS builds use `…4B5A` and won't see release nodes.
- **One characteristic**, `A1B2C3D4-E5F6-4A5B-8C9D-0E1F2A3B4C5D`: notify, write, write without response, read.
- **Advertising** carries only the service UUID; there is no local name.
- **Roles.** Every node is both central and peripheral. There is no rule for who connects to whom, so two links between a pair are normal.
- **Data.** Centrals send with write without response; peripherals answer with notifications. Each write or notification carries exactly one bitchat frame.
- **MTU.** Centrals ask for a large ATT MTU (iOS 517). A frame that doesn't fit is split into fragments.

## Packet (version 1)

| Bytes | Field |
| --- | --- |
| 1 | version (1; 2 has a 4-byte length and source routes) |
| 1 | type |
| 1 | TTL (7 at the source) |
| 8 | timestamp, milliseconds since 1970 |
| 1 | flags: 0x01 recipient, 0x02 signature, 0x04 compressed, 0x08 route (v2), 0x10 sync response |
| 2 | payload length |
| 8 | sender ID: SHA-256 of the sender's X25519 Noise static key, first 8 bytes |
| 8 | recipient ID, if flagged (`FF×8` is broadcast) |
| n | payload. If compressed: a 2-byte original size, then raw DEFLATE |
| 64 | Ed25519 signature, if flagged |

- **Types used here:** 0x01 announce, 0x02 public message, 0x03 leave, 0x10 Noise handshake, 0x11 Noise encrypted, 0x20 fragment. The app ignores 0x21 (sync) and the rest.
- **Signature.** Ed25519 over the packet encoded with TTL 0, no signature and the sync-response flag cleared, then padded.
- **Padding.** PKCS#7-style up to the smallest of 256, 512, 1024 or 2048 bytes that holds `length + 16`, but only when the padding fits in one byte. On the wire only Noise packets are padded.
- **Announce payload.** TLVs of type, one-byte length and value:
  - 0x01 nickname
  - 0x02 Noise key (32)
  - 0x03 Ed25519 key (32)
  - 0x04 neighbours
  - 0x05 capabilities: a little-endian bitfield, `05 01 00` for none
- **Receivers check:**
  - the sender ID matches the Noise key
  - the signature, against the key in the announce
  - the timestamp is within ±120 s of their clock
  - the keys stay the same for a known peer
- **An announce at TTL 7 means a direct neighbour.** Announce at least every 15–30 s.
- **Public message payload:** plain UTF-8, signed. Receivers need the sender's announce first.
- **Leave:** an empty payload, signed.
- **Fragment payload:** 8-byte ID, 2-byte index, 2-byte count, the original type, then a piece of the whole original frame. The fragment packets themselves aren't signed. The reassembled packet gets TTL 0.
- **Compression.** iOS compresses payloads of 100 bytes or more with under 90% distinct bytes, using Apple's raw DEFLATE. It verifies a signature by re-encoding the packet, so a signed payload that it would compress has to be compressed exactly as Apple's encoder does it. VioletOS sends messages under 100 bytes instead.
- **Relaying** (not done by VioletOS): TTL − 1, jittered, never for your own packets, sync requests or TTL ≤ 1.

## Private messages

Read again on January 1, 2027, from iOS `0de3a36` (`Noise/NoiseProtocol.swift`, `NoiseSession.swift`, `NoiseSessionManager.swift`, `Services/BLE/BLENoisePacketHandler.swift`, `Protocols/Packets.swift`, `docs/wire-format-test-vectors.json`) and Android `2d29e45` (`noise/NoiseSession.kt`). [noise.rs](../apps/open/bitchat/src/noise.rs) implements it.

- **Handshake:** `Noise_XX_25519_ChaChaPoly_SHA256`, an empty prologue, empty payloads (32, 96 and 64 bytes). Each message is the whole payload of a type 0x10 packet to the peer (recipient set, TTL 7, no signature, padded). The static key must hash to the sender's peer ID.
- **Crossed handshakes:** the lower peer ID keeps its initiator role and ignores the other's first message; the higher gives its own up and answers. A first message (32 bytes) on an established session starts a new one.
- **Transport:** type 0x11 packets to the peer, unsigned and padded. The payload is the sender's nonce as 4 big-endian bytes, then ChaCha20-Poly1305 with the Noise nonce (4 zero bytes, the counter as 8 little-endian bytes) and no associated data. Receivers use the nonce carried and keep a 1024-message replay window.
- **Plaintext:** a 1-byte type, then data. 0x01 private message: TLVs `00` message ID, `01` text (one-byte lengths; at most 255 bytes of text over Bluetooth). 0x02 read receipt and 0x03 delivered: the message ID. 0x06 to 0x23 are groups, voice, files, peer state and other features VioletOS ignores.
- **Peer ID rotation** is specified upstream (`docs/PEER-ID-ROTATION.md`) but is a draft neither app ships: announces still carry the stable peer ID, nickname and keys in the clear.
