# Violet Agent protocol

The phone's agent ([apps/open/agent](../apps/open/agent)) and the Mac companion ([companion/mac](../companion/mac)) meet through a relay, the **Chariot** ([tools/chariot-relay](../tools/chariot-relay)). Both make outbound connections; neither needs to reach the other's network. The relay pairs two connections and forwards their messages. It never sees keys or plaintext. Once a session is up the two try to open a **direct path** over UDP (below) and move their records to it, keeping the relay connection as the fallback.

## Relay

`GET /v1/pipe/ROOM?role=phone|mac` with a WebSocket upgrade (RFC 6455), over HTTPS on a Chariot or plain HTTP on a local network. `ROOM` is 32 hex digits. A room holds one connection per role; a newer connection for a role replaces the older one.

- Binary messages are forwarded to the other role as they are, or dropped if it is not connected.
- The relay sends a text message `{"peer":"up"}` to both sides when the second one connects, and `{"peer":"down"}` to the one left when the other goes.
- Both sides ping every 20 s; the relay closes a connection silent for 60 s.
- `GET /health` answers `ok` and counts rooms, connections and forwarded messages.

**Plain HTTP.** A Chariot's proxy refuses WebSocket upgrades (403) and ends any request after about 12 s, so both ends fall back to polling when the upgrade is refused: `POST /v1/send/ROOM?role=R&id=ID` carries messages up and `GET /v1/recv/ROOM?role=R&id=ID` brings them down, held by the relay for up to 8 s. Each message in a body is a kind byte (1 text, 2 binary), a 4-byte big-endian length and the bytes. `ID` is random per connection: a new one is a new connection (and a `peer up`), and one that stops polling for 45 s is gone. One upload is out at a time on each end, carrying what queued meanwhile (the phone waits 20 ms more for company); both ends simply ask again after a 5xx from the proxy.

## Identities and pairing

Each side has a long-term Ed25519 key. The phone keeps its seed and the paired Mac's public key in `/data/agent`; the Mac keeps its seed and the paired phones in the Keychain.

An unpaired phone shows a QR code holding

```
violet-agent:1?r=RELAY_URL&k=PHONE_KEY&s=SECRET&n=NAME
```

with base64url keys (no padding): `k` is the phone's Ed25519 public key and `s` a fresh 32-byte secret, used once. Both sides join the pairing room `hex(SHA-256("violet-agent pair" || s))[0..32]`. After a handshake in which the Mac proves it knows `s` and the phone's key matches `k`, the phone stores the Mac's key, forgets `s` and shows no code, and both move to the session room `hex(SHA-256("violet-agent room" || phone_key || mac_key))[0..32]`. From then on they meet there whenever both are online, from any network.

A code is worth something only while the phone waits in its room. So the phone shows one only once it has reached the relay; until then its page says what is missing ("This phone is not online", or that the internet does not answer) with a key to the Wi-Fi settings, and tries the relay every 3 s. The code (and its secret) stays the same until a Mac has answered it. `{"peer":"up"}` tells the phone that a Mac has read it. A Mac that read a code and is alone in the room for 8 s says that the phone does not answer, and gives up after 90 s.

**The other way round.** The Mac can show the code instead (**Pair your phone** › *Show QR code*) and the phone read it with its rear camera (**Read the code on your Mac**: `/dev/violet/camera`, each frame in grey and decoded by `rqrr`). Same format, roles reversed, plus `o=m`:

```
violet-agent:1?r=RELAY_URL&k=MAC_KEY&s=SECRET&n=NAME&o=m
```

Values are percent-encoded. Both join the pairing room of `s` on the code's relay. The phone's HELLO carries the proof (the side that read the code proves it knows `s`); the Mac accepts any phone key with a valid proof, and the phone accepts only a Mac HELLO signed by `k`. The phone keeps the code's relay with the Mac's key and meets it there afterwards (the shared setting `relay` still overrides).

Unpairing on either side deletes the other's key and sends `{"t":"unpair"}` if connected. A Mac whose key the phone no longer holds cannot complete a handshake.

## Handshake

The phone leads. On `{"peer":"up"}`, and every 4 s while it has no session, it makes a new X25519 key and sends a HELLO. The Mac answers every phone HELLO with its own, naming the key it answers, and takes that session; the phone completes only with the answer to its latest offer, so crossed reconnects cannot leave the two with different keys. HELLO (binary):

| Bytes | |
| --- | --- |
| 1 | `0x01` |
| 1 | role: `p` (phone) or `m` (Mac) |
| 1 | mode: 0 session, 1 pairing |
| 32 | Ed25519 public key |
| 32 | X25519 ephemeral public key |
| 64 | Ed25519 signature of `"violet-agent hello v1" || role || mode || room (16 bytes) || ed || x || answer` |
| 32 | answer: the phone's X25519 key this Mac HELLO answers (zeros in the phone's) |
| 32 | pairing only, from the side that read the code (the Mac for the phone's code, the phone for the Mac's): HMAC-SHA256(s, `"violet-agent pair" || ed || x`) |

Keys: `HKDF-SHA256(salt = room, ikm = X25519(shared), info = "violet-agent v1" || phone_ed || mac_ed || phone_x || mac_x)`, 64 bytes: the phone-to-Mac key, then the Mac-to-phone key.

## Records

After the handshake every message is `0x02 || counter (8 bytes, big-endian) || ChaCha20-Poly1305(key, nonce = 0x00000000 || counter, plaintext)`. Counters start at 1 for each direction and key. Each counter is accepted once: one higher than any seen, or one of the 64 below the highest not seen yet (records cross when the path changes between the relay and the direct path); anything else is dropped.

A plaintext is a kind byte and a body:

| Kind | Direction | Body |
| --- | --- | --- |
| `0x10` | both | a JSON object (below) |
| `0x20` | phone → Mac | microphone: 16 kHz s16le mono |
| `0x22` | phone → Mac | microphone: 16 kHz G.711 µ-law (what the phone sends) |
| `0x23` | phone → Mac | silence: a sample count (u32 LE) the phone did not send |
| `0x21` | Mac → phone | speech: segment id (u32 LE), then 24 kHz s16le mono (one piece) |
| `0x24` | Mac → phone | speech as `0x21`, but G.711 µ-law samples (half the bytes); only to a phone whose hello has `"speech_mulaw": true` |
| `0x30` | Mac → phone | app install data: offset (u32 LE), then bytes |
| `0x33` | Mac → device | Locomo MP3 data: offset (u32 LE), then bytes |
| `0x34` | Mac → phone | a piece of a whole system: offset (u32 LE), then bytes |
| `0x40` | phone → Mac | an image for an app's `llm` request: request id (u32 LE), image index (u8), offset (u32 LE), then up to 12 KB |
| `0x35` | Mac → phone | a picture of something made on the Mac: the length of its name (u8), the name, offset and size (u32 LE), then bytes |
| `0x42` | phone → Mac | a picture for a typed message: its number, size and offset (u32 LE), then up to 12 KB |
| `0x41` | phone → Mac | Phone Twin `twin_fetch` binary chunk: request id (u32 LE), offset (u32 LE), then up to 12 KB |

**Microphone.** The phone's uplink through a relay cannot carry 32 KB/s, and silence needs none: a noise gate sends µ-law around speech (320 ms before it, 600 ms after) and a count of silent samples every 200 ms otherwise, so the Mac's endpointing, which counts samples, still sees time pass. While a reply plays on the loudspeaker, and for up to about a second after, a chunk no louder than twice the learned echo of that playback goes as a silence count, never as audio, and a louder chunk is sent once a second one confirms it. The echo level is learned per volume step; with headphones there is no echo and no such check.

**Speech.** The phone plays streamed 24 kHz TTS segments and obeys player controls. Mac → phone `{"t":"audio","ctl":{"type":"duck","gain":0.25}}` (and `unduck`, `pause`, `resume`, `stop`); phone → Mac `{"t":"audio_report","msg":{"type":"played","seg":N,"samples":S,"done":B}}` every 100 ms for the piece playing (samples within that piece, 24 kHz) and when it ends, and `{"type":"stopped","seg":N,"samples":S}` after a stop. What still leaks from the loudspeaker into the microphone the Mac sorts out itself, with no message for it. A transcript that began while her reply was audible on the phone is dropped when it is a run of what Violet said then (a word or two garbled), and one that began within 0.8 s after it only when it is three or more of the reply's last words, so a short answer to her question always counts. Speech that begins in either span ducks and pauses the reply once it holds words that are not hers, or after 1 s with no transcript.

**Dictation.** What is said into the field where one writes goes to the Mac as it is, apart from the microphone of a talk: records of kind `0x25`, the `id` of the dictation (u32 LE) and 16 kHz s16le. The phone begins with `{"t":"dictation","action":"start","id":N}`; the Mac says `ready: true` with the `id`, and what was said before that (half a minute at the most) comes then, in records of a second each. While somebody speaks the Mac sends `{"t":"dictation","id":N,"text":"…"}`, each time all that it has understood so far; the last words can still change. `action: finish` ends it, never before the Mac was ready and had that sound: the Mac answers with `final: true` and all of it, within two seconds, and with `error` when there is nothing and it knows why. A Mac that has not answered after a second is told once more. `action: cancel` ends it without an answer: the phone has thrown it away, or kept what it had. Nothing of it goes into a chat before it is sent as `typed`. What somebody dictates in one go may be several of these, one after the other ([dictate.rs](../apps/open/agent/src/dictate.rs)): the phone ends one that has gone on for a minute at the next silence, and begins the next when the Mac ended one by itself, when the line was broken, or when somebody goes on while the last words are on their way; a text that begins anew after a silence goes on from the one before. On macOS 26 and later the system's own dictation writes it ([VoiceBackend.swift](../companion/mac/VioletAgent/VoiceBackend.swift) `LiveDictation`: a word a quarter of a second after it was said, the last one at once), else the older recogniser, both on the Mac itself; nothing longer than five minutes.

JSON messages carry `"t"`:

- phone → Mac (and `llm`, `llm_cancel`: Apps and the model): `hello` (name, version, `listening`, `python`: whether `/bin/python3` is there), `stop` (Stop, or only to be quiet: [Stop](#stop)), `build_stop`, `build_retry` and `build_add` (below), `audio_report`, `installed` (`name`, `ok`, `error`, `ms`), `apps` (`apps`: `name`, `title`, `bytes` stored; `free` bytes; `python`), `uninstalled` (`name`, `ok`, `error`), `phone_result` (`id`, `result`), `opened` (`name`), `unpair`, `direct` (below).
- Mac → phone: `direct` (below), `hello` (`name`: the Mac's, `agent_name`: what the user calls the agent, "Violet" by default, `work`: below, `forgets`: [a chat that is thrown away](#handset-typed-conversations)), `state` (`thinking`, `speaking`, `listening`, `building`; `detail`: what is being done; `works`: a task goes on on the phone, whatever the state; `turn`: [Stop](#stop)), `voice` and `stopped` (there, too), `transcript` (`who`: `user` or `agent`, `text`, `final`), `audio`, `say_stop`, `install` (`name`, `title`, `size` on the wire, `bytes` and `sha256` of the program, `encoding`: `deflate` or `none`), `install_end`, `apps` (list them), `uninstall` (`name`), `phone` (`id`, `action`: `screenshot_display` (the older `screenshot` is the same), `gesture` with `points` in display pixels and, for a tap, `what` stands there, `open_app`, `home` or `list_apps`, `args`: phone vision control, apps/open/agent/src/control.rs), `open` (`name`), `unpair`.

**What she does on the screen is seen.** Whoever asks for it, the phone's top edge shows an eye for as long as Violet looks (`screenshot_display`, `ui_tree`, `open_app`; at least 1.2 s, and while `works` is true), and for a tap a drop that falls to the place: "Tapping Send", from `what`, which a Mac may leave out. The tap itself waits until the drop is there, 0.6 s at most ([hands.rs](../apps/open/agent/src/hands.rs)). `works: true` stands in every `state` while a phone task goes on that somebody asked for, also when the spoken answer is over: that is what can still be stopped then. An `uninstall` can be taken back on the phone for six seconds; the Mac sees that in the next list.

### Stop

One touch ends an answer, all of it: what is said, what is written, what is thought about and what is done on the phone for it. Speech is up to four seconds ahead of what is heard, a relay holds more, and the Mac goes on for a moment after it was told, so nothing that still arrives may bring the answer back.

A Mac whose `hello` says `turns: 1` gives every answer a number, `turn`, that only grows ([AnswerTurns.swift](../companion/mac/VioletAgent/AnswerTurns.swift)): one thing that was said or written, and everything done because of it, has one number. It is in `state` (`thinking` and `speaking` only), in `transcript` (not in the live words of somebody who still speaks) and in `phone`. Before the sound of a piece of speech comes `{"t": "voice", "turn": 7, "seg": 41, "text": "Maps was open for two hours.", "long": [5, 4, 5, 4, 4, 6]}`: whose it is, its words, and how long each of them is when it is said, in no unit. The phone shows the words as the sound is played, and after a stop only those that were heard stay. A piece whose words nobody knows has no `text`.

- `{"t": "stop", "at": MS, "answer": true, "turn": 7}`: everything ends, also a typed message that is being answered and those that wait behind it (with the error `Stopped.`). `turn` is the newest answer the phone knows of. From this moment the phone takes nothing that is of an answer. What the agent does on the phone right then, and what it asks for until it has heard of the stop, is answered with `phone_result` and `{"status": "stopped_by_owner"}`.
- `{"t": "stopped", "turn": 8}` from the Mac: nothing up to that answer goes on, and nothing of it is sent any more. It can be higher than what the phone knew: the Mac had begun another one. What has a higher number is new. Without this answer the phone says `stop` again after a second, with `again: true`, which ends nothing that began since.
- `{"t": "stop", "at": MS, "voice": true}`: only what is said aloud ends, as when reading aloud is turned off. An answer that is being written goes on. The Mac answers `{"t": "stopped", "voice": 8}`.

A Mac without `turns` says of nothing whose it is. There the phone takes no speech until the Mac's own `stop` for the player has come (what it sent before that is older), no words until the owner has said or sent something, and neither before nothing of it came for three seconds. A phone without this sends `stop` without `turn`, and with `answer` only from its page.

In the Mac, the voice server stops where its commands come in ([codex_conductor.py](../companion/mac/voice/violet_voice/codex_conductor.py) `stop_answer`), not behind the lock an answer is begun under, and tells in its own order that it did: whatever it said before that is of before the stop. A running phone task ends with the answer; an app that is being built does not (`build_stop`).

(An application comes as a bundle: [below](#capability-gated-streamed-app-bundles-isolated-prototype). What follows is only for support packages, `python` and `violetfont`.) An install arrives (raw DEFLATE when `encoding` says so), is inflated and checked against its length and SHA-256, written to `/apps/NAME` (a deflated program as `VZ1`, its length and the DEFLATE, which the Open Runtime keeps compressed and runs inflated), and then the agent asks the Open Runtime (`install NAME TITLE` in `/dev/violet/sys`) to keep it on disk. Only an authenticated session can deliver one, so the phone accepts installs only from its paired Mac.

The program may end with its manifest (`caps: ...` lines, their length as u16 LE, then `VMF1`, so a Python app still starts with `#!`; [tools/agent_build.py](../tools/agent_build.py) writes it from the app's `manifest.txt`). The Open Runtime keeps it with the program and runs the program without it ([runtime/open/policy.rs](../runtime/open/policy.rs)): an installed app may hold `net`, `audio-out`, `mic`, `camera` and `hci`, and the user is asked before its first use of `net`, `mic` or `camera`. Without one the app gets only its own `/data`, the screen and touch. The agent writes the program to `/apps/.agent-install`, which only a built-in app with `system` may write.

A Python app is a `#!/bin/python3` script installed the same way. The handset image has no Python, so before the first one the Mac installs the package `python` ([tools/build_python_package.py](../tools/build_python_package.py)): data starting with `VGZ1` that the Open Runtime unpacks into `/bin` and `/lib` at every start rather than keeping as `/apps/python`. The phone's next `hello` says `python: true`.

The Agent also checks installed scripts on connection and after a catalog change. If Python is missing, it sends `ensure_python`. The Mac uses the phone's `hello.arch` (`aarch32` or `aarch64`) to select the package and answers with `store_python_result` carrying `ok` and `restart`. Install messages can carry a `request` ID, which the phone echoes in `installed` so a delayed reply belongs to the right transfer.

**Locomo Music.** The Mac advertises the enabled plugin as `locomo: true` in `hello` and sends `locomo_available` with an `enabled` boolean when availability changes. The device sends `locomo_make` with a request UUID in `id` and generation options `station`, `length` (seconds, 0 for Auto, null for the Mac setting), `count`, and `overnight`. A request with a library track UUID in `track` fetches that song for playback. On reconnect, `resume: true` asks for the status or completed audio of the same request. The Mac responds with `locomo_status` (`id`, `message`, `done`), or `locomo_track` (`id`, `title`, `station`, `durationMs`, `size`, `sha256`), MP3 records, then `locomo_end` with the request ID. The device publishes the file to Music after checking its SHA-256.

The device sends `locomo_browse` with `request` (u32 correlation ID), `query`, `page` (zero-based), and `favorites`. The Mac answers with `locomo_library` containing the same `request`, up to eight `tracks` (`id`, `title`, `station`, `duration_ms`, `favorite`), and `more` for pagination. An optional `error` describes a failed browse request.

The device can send `locomo_control` with `control` set to `stop` for continuous generation or `disarm` for the overnight batch. The Mac reports the outcome in `locomo_control_status` with a `message`.

## Apps and the model

Phone apps can ask the model the Mac builds apps with: Codex when ChatGPT sign-in is set up there, otherwise the local Inkling server ([AppModel.swift](../companion/mac/VioletAgent/AppModel.swift)). Uses: filling in a meal's macronutrients from a description, saying what is in a photo, any short question.

**On the phone.** An app whose manifest has `caps: llm` (asked of the user once, like `net`) opens `/dev/violet/agent`. The Open Runtime connects it to the Agent's listener on loopback port 1000 (`loopback::AGENT_PORT`: below 1024, so only the Agent from the boot image may bind it, and not `serve: apps`, so no app can connect to it directly) and writes `violet-agent 1 APP\n` first, APP being the caller's name, so an app cannot ask as another ([sockets.rs](../runtime/open/sockets.rs) `agent_channel`). Frames both ways are a u32 LE length and bytes. The app sends a JSON request, `prompt`, optional `system`, `schema` (a JSON Schema object), `max_tokens` and `images` (`type`: `jpeg`, `png` or `rgb`; `width`, `height` for `rgb`; `bytes`), then a frame for each image. It reads JSON answers: `status` (`message`), then `done` (`text`, `json` when there was a schema, `model`) or `error` (`code`: `unavailable`, `offline`, `busy`, `denied`, `too_large`, `invalid`, `timeout` or `failed`; `message`). Closing the connection cancels. The SDKs wrap this: `violet.llm(prompt, images=..., schema=...)` in Python, `violet::agent::Ask` in Rust.

**The Agent** ([llm.rs](../apps/open/agent/src/llm.rs)) checks the request (at most 4 images, 4 MB each as sent, 1.5 MB in all after raw frames are scaled to 768 pixels on the longer side), allows each app two requests at once, and answers `offline` without a session and `unavailable` when the Mac's hello did not say `llm: true`. It gives up after 180 s.

**Between them:** phone → Mac `llm` (`id`, `app`, `prompt`, `system`, `schema`, `max_tokens`, `images` with their sizes), the images as `0x40` records, and `llm_cancel` (`id`); Mac → phone `llm_status` (`id`, `message`), `llm_result` (`id`, `ok`, `text`, `json`, `model`, or `code` and `error`), and `llm_available` (`enabled`) when the model comes or goes; the Mac's `hello` carries `llm`.

**The Mac** admits up to four requests per paired phone and twelve across the host, including the running request. It answers the oldest request with all its images ready and gives each attempt 150 s. Request IDs belong to the encrypted phone session. Disconnecting one phone cancels only its requests. Codex receives each question on an ephemeral thread with filesystem and network access denied to tools. The answer uses only the app's submitted text and images. With a schema the reply must parse and match it (type, properties, required, additionalProperties, items, enum, minimum, maximum); the model is asked once more, told what was wrong, and otherwise the app gets `invalid`. Codex is also given the schema as the turn's `outputSchema` when it is one strict structured output takes. The user can turn apps' access off in the Mac window (Codex, *Phone apps may ask this model*).

## Direct path

The relay is slow (the phone's uplink through a Chariot carries a few KB/s, each request goes through a proxy) and adds a round trip through the internet even when the phone and the Mac share a network. So after every handshake the two look for a direct UDP path ([direct.rs](../apps/open/agent/src/direct.rs), [Direct.swift](../companion/mac/VioletAgent/Direct.swift)); the Open Runtime gives apps UDP sockets for it ([runtime/open/sockets.rs](../runtime/open/sockets.rs), Radio's [sockets.c](../targets/moto-g-pure/ip/sockets.c)).

1. **Candidates.** Each side opens one UDP socket and asks STUN servers (RFC 5389 binding requests) for its public address and port: public ones by default (`stun.l.google.com:19302`, `stun.cloudflare.com:3478`), since a Chariot carries HTTPS only; the relay answers STUN itself when it runs with `--stun PORT` on a host that takes UDP. Candidates are those addresses plus each side's address on its own network.
2. **Exchange, inside the session.** The phone sends `{"t":"direct","key":HEX32,"cands":["ip:port",…]}` with a fresh random key; the Mac answers `{"t":"direct","cands":[…]}`. A failure on either side is `{"t":"direct","down":"why"}`.
3. **Punching.** Both send a PROBE to every candidate of the other's every 200 ms, the phone for 12 s and the Mac for 20 s (the phone starts only once the Mac's candidates reach it over the relay). A PROBE is answered with a PROBE_ACK to wherever it came from; a side's path is open when an answer to one of its probes arrives (or data does), at the address it came from. Sending outward first opens each side's NAT to the other; the same network or one full-cone NAT is enough, two symmetric NATs are not.
4. **Records.** With the path open, all records go over it instead of the relay, cut into fragments of up to 1200 bytes, delivered in order: each datagram carries a fragment number and a cumulative acknowledgement, up to 12 fragments are in flight, and the oldest unacknowledged are sent again after three round trips (150 ms to 1 s). The receiver keeps only the next fragment in order, so the Mac sends everything unacknowledged again at once (go back N), on the timer or on a bare acknowledgement that does not advance. The Mac holds bulk records (an app's `install`, its `0x30` pieces and `install_end`; a song's `locomo_track`, `0x33` pieces and `locomo_end`; a system's `0x34` pieces) unsealed and seals the next only when fewer than 12 fragments wait to go out, each piece about 14 KB, so speech, stops and replies pass a transfer instead of waiting behind it. A side pings every 1.5 s when idle and gives the path up after 8 s without a datagram; records not yet acknowledged then go through the relay (the replay window drops any that did arrive), and the phone tries again after 30 s, doubling to 10 minutes. The relay connection stays up all along: the handshake, the exchange and the fallback use it.

Datagram, every one tagged with the session's direct key:

| Bytes | |
| --- | --- |
| 1 | `V` |
| 1 | kind: 1 PROBE, 2 PROBE_ACK, 3 DATA, 4 ACK, 5 PING |
| 4 | DATA: fragment number from 1; PROBE and PROBE_ACK: the probe's random number |
| 4 | the next fragment number expected from the other side |
| 1 | DATA: 1 on a record's last fragment |
| n | DATA: the fragment of a sealed record (`0x02 …` or a HELLO) |
| 16 | HMAC-SHA256(key, everything before), first 16 bytes |

Records stay sealed with the session's keys; the tag only keeps others from injecting, acknowledging or probing on the path. STUN replies arrive on the same socket and are told apart by their first byte (0 or 1).

**Turning it off.** `@sys set stun off` on the phone (or `@sys set stun HOST:PORT` for another STUN server), `--no-direct` or `VIOLET_AGENT_STUN=off` on the Mac. In QEMU `VIOLET_NET_UDP=0` makes the host relay refuse UDP, as a network that blocks it would; `make test-agent` checks both: an install over the direct path, then a boot on which only the relay works.

## A system from the Mac

The Mac can build a whole system from its checkout, sign it as the phone's owner and install it over the link. The phone's `hello` says whether it can: `owner_os` 1 when its system asks the owner before it takes one, `system_version` (the version a build has to have) and `slot_sectors` (the room for it, in 512-byte sectors). `owner_try` 1 is there when it can also run a system for one start only, to be tried first.

| Message | Direction | Meaning |
| --- | --- | --- |
| `staged_offer` `{offer_id, kind: "os_full", title, mac_name, can_try}` | Mac → phone | The card on Home. `can_try` 1 offers *Try it first* beside *Install*; the Mac sends it only to a phone with `owner_try`, for a checkout whose `tools/owner_os.py source` says `"tries": true`. The key on its sheet (*Continue*, or with `can_try` *Install* or *Try it first*) answers with `accept_offer`, and only then does the Mac build. While the Mac has not sent the system, the phone repeats `accept_offer` at each session with `again: true`, which counts only for an offer the Mac has not heard an answer to. `try: 1` in `accept_offer` says that the owner chose to try it |
| `offer_status` `{offer_id, state: "building", pct, message}` | Mac → phone | The build's stages |
| `os_install` `{offer_id, title, mac_name, size, manifest}` | Mac → phone | The system is built: bytes 0 to 224 of its signed manifest as hex, and its size in bytes |
| `os_need` `{offer_id, offset, len}` | phone → Mac | Asks for a range, which comes as `0x34` records: at most 256 KiB at once on the direct path, 64 KiB through the relay |
| `os_cancel` `{offer_id}` | both | Called off |
| `offer_status` `{offer_id, state, pct, message}` | phone → Mac | `approving`, `installing`, `verifying`, `restart_ready`, `trying`, `installed`, `rolled_back`, `went_back` or `failed`. A failure's words are in `message` and in `error` |
| `os_ack` `{offer_id}` | Mac → phone | The Mac knows the result |

The phone takes `os_install` only for the offer its owner tapped. One that was not approved needs another tap. It writes the manifest, has the supervisor check it, and asks for no data before the owner has allowed it on Display's own prompt, which names the Mac and its key's code. A locked phone keeps the question until it is unlocked, for up to 10 minutes; once it is up, the owner has two minutes. The phone then writes the pieces in order into the boot slot that does not run, has Storage read them back, and makes that slot the next start.

Data that was not asked for is ignored. After 30 s without any, the phone asks for the same range again, three times, then fails. When the link is lost it keeps its place for 10 minutes: the same manifest in a new `os_install`, or just a new session, goes on from the last piece written without asking the owner again.

While a system is on its way, or waits for the restart, another `staged_offer` is answered with `failed` and is not kept. A system is also refused while an official update is downloading or waits for the restart.

**Trying it first.** The new system then has one start (`update ask try` on the phone), and any restart goes back to the one before unless the owner keeps it, on Home or in Settings > Software update. The phone says `trying` at each `hello` until then, which the Mac does not acknowledge, and answers every other `staged_offer` and `os_install` with `failed`; the Mac holds such offers back until the try ends. An ordinary `install` of an app is taken as always, and the app stays. Kept is `installed`. `went_back` is the planned end and no failure; a try that stopped before the phone found it healthy is `rolled_back`. A phone that cannot try a system fails such an accept and never installs it for good instead. Messages without these fields mean what they always did.

`installed`, `rolled_back` and `went_back` are sent only after the restart. Before it the Agent writes `/data/agent.os_install.json`; afterwards it compares the slot that runs, and says `installed` once that slot is no longer on trial. The record of a try also has `try`, and `tried` once it was healthy. It repeats the result at each `hello` until `os_ack`. A system that ran but was left for another before the Mac heard of it is reported as `rolled_back` as well. The file keeps a record for each boot slot, so a build that runs is still known as the Mac's after a newer one did not start.

## Chariot publishing over the paired link

The authenticated handset hello includes a public `publisher_workspace` when the signed Agent can read its station-provisioned `/data/.publish-key`. A missing key disables publishing. Provision a new phone-only entitlement through the station's handset adapter, before the phone is set up or with [USB access](../targets/moto-g-play-2024/README.md#usb-access) on. Existing paper and account-linked entitlements require a separate provisioning decision.

For each `publish` (including retirement) or `usage` operation, the companion hashes the exact UTF-8 JSON payload with SHA-256 and requests a 30-second gateway challenge. It sends `publisher_proof_request` with `id`, `workspace`, `operation`, `hash` and `challenge` over the encrypted link. The handset checks the workspace and returns `publisher_proof` with the same ID and a one-use HMAC. The gateway binds the proof to that one payload. Disconnecting invalidates pending requests. A request already submitted can finish. The companion stores app revision numbers by workspace and app key.

## Handset typed conversations

Peers advertise `typed_status: true` in `hello` for acknowledged handset typing. The phone also sends its persisted `conversation_id`, `reset_pending` and up to 64 unresolved `message_ids`. Each handset conversation uses a random 32-character hexadecimal identifier. Each typed request carries `t: typed`, `text`, `message_id` and `conversation_id`. The phone immediately displays and saves the user line. It retains up to 32 unsent requests and 12 displayed lines, and retries the first unacknowledged request every five seconds after an authenticated handshake with a capable Mac.

The Mac saves each request in that phone's private support directory before returning `typed_status` with matching identifiers and `status: accepted`. Acceptance means durably queued. The selected assistant receives queued requests in order when its runtime is ready. `status: error` includes an explanation and ends that request. A duplicate identifier with the same text replays its receipt and any completed reply. Reusing an identifier with different text is refused. Terminal replies and errors can be replayed for the identifiers the phone supplies after reconnect. A request interrupted after dispatch by a Mac restart returns an explicit error, so recovery does not execute an uncertain request again. Requests still durably queued can proceed after restart.

User and assistant `transcript` packets carry the conversation identifier and typed message identifier. `state` packets carry the current conversation identifier. The phone ignores other scopes and deduplicates each final user or assistant message by its identifier. Legacy phones keep the original typed route and receive a visible setup notice when the assistant is unavailable. A capable phone keeps the sent text in its outbox and displays an update notice when connected to a Mac without acknowledgement support.

`new_conversation` carries the new conversation identifier. The Mac persists the reset, invalidates the old worker and its callbacks, and returns `conversation_status` with the identifier and `status: accepted` or `status: error`. Repeated requests for the current identifier are idempotent. Retired identifiers cannot reopen an old conversation. The phone waits for the reset receipt before sending pending words in the new scope. The phone keeps its last twenty conversations for itself. Writing in one of them starts a new conversation here, whose first message begins with what was said before, within the 4096 bytes a message may have; the phone shows only the new words. A new chat from the Mac sends the same reset toward the phone. The next `hello` reconciles a lost Mac reset, while `reset_pending` preserves a new chat the phone started offline. Assistant and account choices remain those selected for that phone.

**A chat that is thrown away.** The list of chats is the phone's own, so a chat that somebody deletes there is out of it at once, and out of the phone's files as soon as nobody can take the deletion back any more (after seven seconds, or when another one is deleted or the page is left). What was said in it is also among the Mac's chats, as part of whatever was said there at the time, and the Mac keeps with each line in which of the phone's conversations it was said. A Mac that says `forgets: 1` in its `hello` takes `forget_chats` with `ids`, the identifiers of the chats that are gone (a chat that was taken up again has had several). It removes the lines said in them from its current chat and from every saved one, drops a saved chat that held nothing else, and answers `chats_forgotten` with the `ids` it has let go of. It never touches the conversation that goes on, nor lines from before it kept whose they are. The phone tells it once a connection and not before the owner can no longer take the deletion back; until the answer comes the identifiers stay in `/data/agent.gone`, also across restarts and for a Mac that cannot do this yet. Unpairing removes the file.

The Mac tags typed handset turns as `phone_text`. Violet and ChatGPT restore completed turns from that phone’s current conversation. Typed handset turns and their replies do not feed the voice journal. They cannot retrieve other conversations through automatic journal context or a journal tool call. Voice turns retain their existing journal behavior.

## The Mac's chats on the phone

A Mac and a phone that both say `"chats": 1` in their `hello` share the Mac's chats: the phone's Agent shows one of them, and what is typed there is a line of that chat. The Mac keeps every chat (`chats/<id>.json` in its support folder); the phone keeps a copy of what it last saw. Every message below is a JSON record that can be applied twice, and nothing is sent on a timer: the phone asks again when a list shows it lacks something, and at each `hello`.

A Mac that also says `turns: 1` numbers its answers, sends plans and takes pictures ([Stop](#stop), [Handset typed conversations](#handset-typed-conversations)). With such a Mac the phone keeps conversations of its own and does not say `chats`: they go as `typed`, and `forget_chats` throws them away on both sides. To a Mac with `chats` and without `turns` it says `hello` a second time, with `"chats": 1`, and what follows holds. (The one place: `"hello"` in [main.rs](../apps/open/agent/src/main.rs).)

The phone's `hello` also carries `auto_apps` and `auto_system` (Settings > Agent > Installing), and it sends `{"t": "install_prefs", "apps": true, "system": false}` when either changes. A phone without them reads as `auto_apps: true`, `auto_system: false`. The Mac sends chat messages only to a phone whose `hello` had `chats == 1`; the phone sends them only after a Mac `hello` with `chats == 1` in the same session. A phone without `chats` (system 20) keeps `typed` and `typed_status` ([Handset typed conversations](#handset-typed-conversations)); a Mac without it gets them from a new phone too.

From the Mac:

- `{"t": "chat_list", "v": 1, "current": "<id>", "chats": [{"id": "…", "title": "Focus timer", "n": 14, "c": 3, "at": 1734400300, "model": "ChatGPT"}]}` after each `hello` and after every change to a chat (made, renamed, deleted, made current, a line added, a card changed). Newest first, at most 24. `title` at most 60 characters, `model` at most 24 (`ChatGPT` or `Inkling`). `n` counts the lines, `c` counts changes to the cards, `at` is in seconds.
- `{"t": "chat_part", "v": 1, "id": "…", "from": 10, "n": 14, "c": 3, "lines": [{"u": true, "text": "…", "at": 1734400000, "via": "phone", "mid": "<32 hex>"}], "cards": [{"id": "…", "title": "Focus Timer", "stage": "installed", "words": "On your handset."}]}` answers `chat_need`. The lines follow on from `from`. The record is at most 12,000 bytes and holds at least one line; a line's `text` is cut to 6,000 bytes and ends with "…". `cards` is the whole list each time, the newest 8, with `words` of at most 160 characters. Only a line typed on a phone carries a `mid`.
- `{"t": "chat_live", "id": "…", "state": "thinking" | "writing" | "idle", "text": "…"}`: the reply being written in the current chat, at most every 300 ms, with the last 6,000 bytes. `idle` once when it ends. It is never kept.
- `{"t": "chat_said", "id": "…", "mid": "…", "status": "ok"}`, or `"status": "error"` with `error`, the sentence the phone shows.

From the phone:

- `{"t": "chat_need", "id": "…", "from": 10}`: the lines from `from`. An id the Mac does not hold is answered with a new `chat_list`.
- `{"t": "chat_say", "id": "…", "mid": "<32 lowercase hex>", "text": "…", "new": true}`. `text` is 1 to 4,096 bytes. `new` only for a chat the phone made, with an id it made (a lowercase UUID): every line of that chat carries it until the Mac lists the chat.
- `{"t": "chat_stop", "id": "…"}`: stop the reply in that chat if it is the one being written.

The Mac checks a `chat_say` in this order: text empty or too long ("Message is too long."); a `mid` already among that chat's last 64 typed lines (`ok` again, nothing else); an unknown id without `new` ("This chat is no longer on your Mac."); the chat's model cannot answer now (the Mac's own sentence); another chat is being answered or has messages waiting ("Your Mac is answering in another chat. Try again in a moment."). Otherwise that chat becomes the current one (made, on the model picked last, when `new`), the line is sent as a line typed on that phone, and the answer is `ok`. An app asked for in a line typed on a phone goes on that phone. Spoken lines come back as lines of the current chat. A line the Mac said `ok` to while it waited behind a reply, and that it then does not send because the Mac moved to another chat, is answered again with `"status": "error"` ("Not sent: your Mac moved to another chat."), so the phone marks it and it can be sent again.

## Choosing the chat model on the phone

After a successful ChatGPT login, the companion asks each running device in the same Mac profile with stale sign-in state to check the account. An active build delays that check until it finishes. The update does not switch assistants or grant permission to send messages.

The Mac keeps the list of app builds for each phone and is the only one that changes it. A phone with `build_snapshot: 1` in its `hello` receives all of it as `{"t": "builds", "sequence": 12, "builds": [{"id": 178, "title": "Focus Timer", "stage": "building"}]}` after that `hello` and after every change. The list holds every build still going on (`queued`, `building`, `ready`, `installing`), however old, and the latest twelve outcomes (`installed`, `failed`, or `failed` with `stopped: true`). An empty list means that there are none. What the phone was last told of an ended build that has left a list stays on that build's card in the chat, until an empty list. The phone replaces its copy and answers `{"t": "builds_applied", "sequence": 12}` with the number of the list it now holds, also for one that came twice or late. Without that answer the Mac sends the list again after five seconds, then every thirty while the connection lasts. The numbers count up for as long as Violet Agent runs, and the phone starts over with each connection. While the Mac cannot read its saved builds it sends no list. It then tells single builds as `mission_build` with `partial: true`, which says nothing about the others.

The Mac tells and installs nothing before the phone's `hello`. If none comes within five seconds of connecting it sends `{"t": "hello_again"}`, and again every ten seconds. The phone answers with its `hello` and what goes with one ([A system from the Mac](#a-system-from-the-mac)). The Mac sends waiting offers after the first `hello` of a connection only.

A Mac whose `hello` says `work: 1` tells more, and does what the phone's page of a build asks for. A row of a build that goes on, and of the one that ended last, has `steps`: up to twelve of `{"text": "Reading the code", "s": 9}`, what was done in plain words and the seconds it took, the last one so far (seconds and no times of day, since the two clocks need not agree). New steps come at most every two seconds, as a new list. By the words of its steps the phone knows from when on an app is really being made: only then does one see it being put together, in the talk and on Home ([work.rs](../apps/open/agent/src/work.rs) `makes_from`: "Reading the code" is not it, "Writing main.rs" is, and so is a step with a `diff`). A `failed` row has `detail`, the reason, and an `installed` one `app`, the name it is opened by. The phone can send `{"t": "build_stop", "id": 178}` (without `id`, the build asked for while talking), `{"t": "build_retry", "id": 178}` for one that failed or was stopped, and `{"t": "build_add", "id": 178, "text": "slower, please", "now": true}`: words for a build that goes on, given to the builder at once, or with `now: false` built once this one is on the phone. Each is answered by the next list. `state` carries what is being done as `detail` while it is `thinking` or `building`, and `transcript` with `who: user` and `final: false` the words understood so far while the person speaks. A step can have `diff`, at most eight lines out of what it changed, never one that looks like a key. Older phones ignore all of it, and a phone offers none of it to an older Mac: such a build has its stages for steps, timed on the phone.

**A plan first.** Before something is built that would make an app or change one or the phone, and nobody said to just do it, the Mac's agent proposes it: the final `transcript` of its answer has `plan` (`id`, `title`, `steps`, about how many `minutes`). ChatGPT writes it at the end of an answer as `PLAN:`, `TIME:` and `BUILD:` lines, which are shown on no screen; the voice agent calls `propose_build`. `{"t": "build_plan", "id": N}` from the phone builds exactly that as the mission with the number `id`, without the model again; `plan_gone` with the `id` answers one the Mac does not have any more.

**Asked before it is installed.** A phone whose `hello` says `asks: 1` gets nothing installed that was built for it before its owner said yes: the row stays `ready` with `waits: true` until `{"t": "build_install", "id": N}`. A row with `change` is no app but a change to the phone's own system, by its name among the things made on the Mac; the phone's OS Store puts it on, and `build_install` only ends the row. The Mac keeps for each phone whether it asks (`ask`) and whether it stays awake while something is built for it (`awake`), tells both as `settings` after `hello` and after a change, and changes one with `{"t": "setting", "key": "ask", "on": false}`. A whole system is always asked about, by the phone itself. `pictures` in a row (`after`, and `before` where there was something) are names of pictures that came as records of kind `0x35`: what the Mac's test phone showed when it was finished, and before. A `staged_offer` has the same as `picture` when the Preview took one.

**Pictures and reading aloud.** `typed` can carry `picture`, a number: the picture (JPEG or PNG, at most 3 MB) comes first in records of kind `0x42`. While it is not whole the Mac accepts nothing, and says `picture_again` with the number once no piece came for six seconds. ChatGPT and Antigravity look at it; for any other choice the message ends with a line that says it cannot. `{"t": "say", "text": "…"}` has the Mac's voice read an answer out that stands on the phone, without a turn of its own; `stop` with `voice` ends it, and `say_failed` says why it could not. Violet's own voice reads it when it is running, else the one macOS has ([PhoneReader.swift](../companion/mac/VioletAgent/PhoneReader.swift)).

**Written or spoken.** Who speaks is answered aloud and in writing; who types, on the phone or on the Mac, in writing only. The Mac speaks for turns of the origin `phone`, and the phone plays what it is sent only in a conversation that is spoken there, or while it has something read out, whatever a Mac sends. (`speak_mac_replies` in `hello` and as a message of its own is no longer sent, and ignored.)

The phone shows a build on Home only while it goes on. Twenty seconds after the connection is lost it says "Waiting for your Mac", until the next list. Builds are told apart by `id`, never by title. An `install` carries a `request` that the phone's `installed` repeats, so an answer that comes after the Mac stopped waiting still counts for that attempt and no other. Phones without `build_snapshot` receive one `mission_build` (`number`, `title`, `stage`) per build, the one that Home should show last. Pairing a phone again ends what an earlier pairing left unfinished. It can be retried on the Mac.

The paired Mac sends `chat_models` on connection, on a change, and in response to a refresh. It includes `selected` and options with an ID, label, availability and setup reason. The IDs are `local` for Violet, `bro` for Bro, `codex` for ChatGPT and `antigravity` for Google Antigravity. A revision identifies the available choices and selection. A sequence number orders snapshots within the authenticated session when relay and direct paths overlap.

The phone asks for confirmation before switching. It sends `select_chat_model` with the ID, current revision and a random 32-character hexadecimal `request_id`. The Mac checks the paired identity, configuration, revision and ongoing work on the affected devices. It saves a valid choice through the same profile picker as the Mac app. The reply is a fresh `chat_models` snapshot with the request ID and an error explanation if the change failed. A duplicate request returns the current selection without repeating the switch. After a timeout it requests a fresh snapshot. Reconnect discards the previous session’s options.

**A service's own models.** An available option can carry `models`, the list the Mac has for its account (for ChatGPT, Codex's own model list): up to 12 of `{"id", "name", "levels", "usable"}`, `levels` being the ways it can think, lightest first (`low`, `medium`, `high`, …; empty when it has none), and `usable: false` for one the service refused or no longer lists. `model` and `level` say which one answers now and how hard it thinks. `select_chat_model` can carry `model` and `level` in the same way. Another model or level of the service that answers already is taken at once, also while a reply is written (it answers the next message) and whatever the revision; another service is taken only between replies and with the current revision, as before. The Mac keeps the choice for that account, where its own app shows it. A phone that knows nothing of models ignores them and changes services only; a Mac from before it sends none, and the phone then shows one short list of services. The phone shows a choice as made from the touch on, and sends messages after it without waiting: they arrive in that order.

The phone cannot initiate sign-in, install a provider, or grant cloud consent. Bro has its own history. Selecting ChatGPT can share the current conversation context with that service. A Mac without this protocol continues to handle chat but cannot change models from the phone.

### Capability-gated streamed app bundles (isolated prototype)

A phone advertising `app_bundle_stream: 1` accepts a raw VBDL1 archive with the
existing authenticated app-install exchange. This does not change ordinary ELF,
Python, VGZ1, overlay or full-system install behavior or limits.

- Begin: `install` with `encoding: "vbdl1"`, `name`, `title`, nonempty `request`,
  `size` and `bytes` both equal to the complete raw archive length, and lowercase
  `sha256` of that exact archive. Existing app auto-install preference or a matching
  accepted ordinary app offer is required. There is no automatic format conversion.
- Ready/progress: `install_progress` with the same `name` and `request`,
  `stream: true`, and the next expected `offset`. Ready is offset zero. The Mac
  sends exactly one existing `0x30` frame per progress acknowledgement; its
  four-byte offset precedes at most 64 KiB of raw bundle data (the Mac uses
  14,336-byte pieces). Nonfinal pieces must be 512-byte aligned. Progress is sent
  only after the runtime accepts the staged chunk.
- Finish: `install_end` with `encoding: "vbdl1"` and exact `name`/`request` after
  the final progress acknowledgement. Only successful runtime whole-archive
  verification and commit produce `installed: { ok: true }`. Receipt `sha256`
  remains the complete VBDL1 archive digest, not the executable's digest.
- Cancel: `install_cancel` with the same encoding and exact name/request. Stale
  finish/cancel messages do not affect a different transfer or a legacy install.
  Disconnect, new session, replacement transfer, cancellation and 60 seconds
  without a chunk abort staged data. No resume is implied.

The receiver reuses the runtime bundle parser, 512 MiB bundle bound, 4 MiB metadata
bound, 64 KiB Storage window, `.bundle-chunk`, `.bundle-end` verified finish and
`.bundle-abort`. It retains no whole-payload buffer. Existing protected-release
checks remain authoritative: this ordinary install route cannot downgrade a
protected release. Prior installed bytes and saves remain untouched until commit.

This work is isolated from release integration. The Mac must still satisfy its
existing artifact proof and simulator/physical-target rules; the phone capability
alone does not provide or relax those proofs.
