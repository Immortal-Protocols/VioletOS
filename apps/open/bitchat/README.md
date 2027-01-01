# bitchat

Public chat with nearby phones running [bitchat](https://github.com/permissionlesstech/bitchat), over Bluetooth LE, with no internet in between. It talks to the iOS and Android apps in their public `#mesh` channel.

Open **bitchat** from Home. The status line shows:

- your nickname (`violet` and four hex digits, kept in `/data/bitchat` with your keys)
- how many people are in range

Tap the message box to type, then **Send**. Messages from others arrive with their nicknames. "joined" and "left" follow their announces.

**Private messages.** Type `/m @nickname your message` (or `/msg nickname …`, the bitchat apps' command) to send it to that peer alone, end-to-end encrypted. It shows as `to nickname: …`, with `(delivered)` once their app says it arrived. Theirs show as `nickname (private)`. The peer must be in range and have announced.

## How it works

The app is a small Bluetooth LE host of its own, over `/dev/violet/hci` (one H4 packet per `read` or `write`; see [runtime/open/hci.rs](../../../runtime/open/hci.rs)). Raw HCI is a privileged capability (`hci`): only the boot image's apps get it. Other apps use the system's [Bluetooth host](../../../services/bluetooth/README.md) through `/dev/violet/bluetooth`.

**[ble.rs](src/ble.rs): the Bluetooth side.**
- Resets the controller, reads its buffer sizes and takes 16 random bytes (LE Rand). Those bytes, mixed with `/dev/urandom` and the time, seed the key its addresses are made with and, on first start, the keys.
- **Its address changes every 15 minutes**: a resolvable private address (3 random bytes from LE Rand and a 24-bit hash of them under an identity key, computed by the controller's LE Encrypt), as the Core specification has a private connectable device use. The identity key is new at every start and never given out (pairing is refused), so no one can resolve the address or tell two of them apart as the same phone's. Advertising and scanning stop for the change and start again; connections keep the address they were made on. A controller without LE Encrypt gets a non-resolvable private address instead.
- Advertises the bitchat service, `F47B5E2D-4A9E-4C5A-9B3F-8E1D2C3A4B5C` (the apps' release UUID), and nothing else: like the bitchat apps it sends no name, and the GATT Device Name is empty.
- Accepts connections.
- Serves a GATT database with the single bitchat characteristic `A1B2C3D4-E5F6-4A5B-8C9D-0E1F2A3B4C5D`: read, write, write without response, notify.
- Packets arrive as writes (long writes too) and leave as notifications. An L2CAP PDU larger than the controller's buffers is split, and sending follows the controller's buffer credits.
- Refuses pairing and L2CAP signalling requests.
- Also scans passively and logs bitchat devices it hears.

**[proto.rs](src/proto.rs): bitchat's packets** (see [docs/bitchat-protocol.md](../../../docs/bitchat-protocol.md)).
- Version 1 binary packets, big-endian, timestamps in milliseconds.
- Ed25519 signatures over the packet with TTL 0, padded to its block size.
- Announces carry the nickname, the X25519 "Noise" public key (the peer ID is the first 8 bytes of its SHA-256) and the Ed25519 signing key.
- Public messages are plain UTF-8.
- Fragments are reassembled, and deflated payloads inflated.

**[noise.rs](src/noise.rs): private messages**, as the bitchat apps do them (iOS `NoiseProtocol.swift`, Android `NoiseSession.kt`).
- `Noise_XX_25519_ChaChaPoly_SHA256`, an empty prologue and empty payloads, the three handshake messages in type 0x10 packets to the peer. The static key is the X25519 key of the announce: a handshake that proves another key than the one the peer's ID is the hash of is refused.
- Transport messages in type 0x11 packets: a 4-byte nonce, then ChaCha20-Poly1305. Packets may come out of order; a nonce seen before, or more than 1024 behind, is refused.
- The plaintext is a type and its data: a private message (TLVs of an ID and the text, at most 255 bytes), or delivered and read receipts. The app sends a delivered receipt for each message, no read receipts, and ignores files, groups and voice.
- Handshakes that cross: the lower peer ID keeps its own. A handshake not done in 10 s is given up, and what waited for it is reported as not sent. Sessions live in memory only, one per peer, and go when the peer leaves or is not heard for 90 s.
- Noise packets are unsigned and padded to the block sizes, as the apps send them.

**[main.rs](src/main.rs): announcing, the screen and the clock.**
- Announces when a peer subscribes, when a new peer appears, and every 12 s.
- Checks every announce (its ID against its key, and its signature) and every message (against the sender's announced key). It drops its own and repeated packets.
- **The clock.** bitchat drops packets more than 2 minutes off its own clock. The phone has no real-time clock, so the app uses the system's, which the runtime sets from network time ([timesync.rs](../../../runtime/open/timesync.rs)). Until that is set (over Phone Internet it never is), it takes the first peer's. The app itself contacts no server and has no `net` capability.

## Limits

- **Bluetooth runs only while Wi-Fi is joined**, or while Phone Internet is hosted. Radio turns the controller on with the connectivity chip ([bring-up notes](../../../targets/moto-g-pure/bluetooth-bringup.md)). Without it the app says so and waits.
- **Peripheral role only.** Peers connect to the phone; it doesn't connect to them, and it doesn't relay. It is a leaf of the mesh. Phones in range connect on their own, so chat works, but packets don't hop through VioletOS.
- **Public channel and private messages only.** There are no favourites, files, groups or location channels, and private messages reach only peers in direct range (the phone does not relay, and nothing is kept for a peer who is away).
- **What the encryption does not hide.** A private message's text is readable by its two ends alone, but who sends to whom, when and how much is on the air (the type 0x10 and 0x11 packets name sender and recipient). The announce, every 12 s and to every peer that connects, carries the nickname, the Noise and signing keys and the peer ID (their hash) in the clear, and the bitchat apps relay it over the mesh. So the rotating address stops only a listener that scans without connecting from following the phone by its address: anyone who connects, or any bitchat phone in the mesh, sees the same peer ID every time, as with every bitchat app. bitchat's own peer ID rotation (upstream `docs/PEER-ID-ROTATION.md`) is a draft that neither app ships; doing it alone would break talking to them.
- **Whose key is whose** is trust on first use: a peer's key is the one in its first announce. The app shows no fingerprint to compare, so it cannot tell a phone in range that took a nickname from the person who uses it elsewhere.
- **Messages are at most 99 bytes.** iOS re-encodes a packet before checking its signature, and compresses payloads of 100 bytes or more. A longer message would have to match Apple's DEFLATE output byte for byte, so the app doesn't send one. Received messages of any length are fine.
- Other apps and the system's Bluetooth host may use Bluetooth at the same time (the runtime shares the controller), but only one of them at a time can advertise: a second bitchat (or bitchat while an app advertises through `/dev/violet/bluetooth`) reports `command 2005 failed with 0c`.
- A Bluetooth keyboard types into the message box (characters, Backspace; Enter sends).

## Testing

- `make test-unit` runs the host tests for the packet format, the signatures, padding, fragments and the GATT server; Noise against bitchat iOS's own handshake and transport messages byte for byte (made by [tools/bitchat-noise-vectors](../../../tools/bitchat-noise-vectors/make_vectors.sh) from iOS's `NoiseProtocol.swift`) and bitchat's wire vectors for the payloads; tampering, small-order keys, the replay window, crossed handshakes, timeouts and a key that is not the peer's; two apps exchanging a private message and its receipt, with the words in no frame; the address made with the controller's AES (the specification's `ah` sample) and changed every 15 minutes with the links kept.
- Over the air, with the phone running bitchat:
  - `make bitchat-peer` builds a Mac peer (CoreBluetooth and CryptoKit, as the iOS app uses).
  - `build/BitchatPeer.app` connects to "VioletOS", checks its announce, and posts. With `--expect TEXT` it also waits for a message.
  - Its output goes to the file given to `open --stdout`. See [tools/bitchat-peer](../../../tools/bitchat-peer/main.swift).
  - macOS asks once for Bluetooth access. The build signs it with your Apple Development identity, so the grant survives rebuilds.
