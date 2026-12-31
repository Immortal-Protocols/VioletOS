# Live voice handoff on Fogona

An established, paired Talk session can reconnect over an existing cellular bearer.
The phone keeps the same conversation and relay room, tears down the old direct path
and authenticates the paired Mac again. An interruption can lose words. Audio from
the outage is intentionally discarded. This change applies to the paired Mac
route. Phone mode records and recognizes speech locally and sends separate
requests. It does not use this relay or replay requests on a second network.

## What to expect

- Once the relay admits the connection to the room, live Talk sends a
  WebSocket ping every second. Three seconds without a matching pong, or a
  socket failure, starts recovery. Weak signal bars alone never trigger a move.
  The relay may accept a replacement socket while waiting for Redis. During
  that wait the phone keeps its original recovery deadline. A relay restart
  or busy response (WebSocket 1012/1013, HTTP 429 or temporary 5xx) retries
  on the same working route with backoff.
- The HTTP fallback checks uploads with a three-second timeout and sends
  empty posts while silent. A live download can wait ten seconds for an
  eight-second long poll.
- Only the installed Agent (image or authenticated layer) with an active voice
  indicator can request a mobile socket. The usual host and port policy applies.
  Radio binds only the requested relay sockets to an already usable cellular
  interface. It never turns on data or changes the system's default route.
  This path requires TLS and is unavailable for hotspot, phone proxy or protected
  VPN routing. Other sockets continue to follow the system route. The paired
  link also carries Agent controls and messages. A mobile hello defers
  automatic OS, Python, app delivery and Twin sync until an ordinary hello.
- To avoid waiting on a stalled Wi-Fi resolver, Radio can reuse a TCP destination
  that received data within 20 seconds, for the same owner, hostname and port.
  The address stays in Radio memory. TLS verifies the hostname again. A miss
  still uses the ordinary resolver. A working IPv4 path or active CLAT is
  required for a pinned connection. On IPv6-only carriers, a translator that
  is first discovered after mobile becomes the default cannot help a stalled
  Wi-Fi connection that is still the default.
- While pinned, the phone checks the default Wi-Fi path against the same TLS
  endpoint at five-second intervals. These checks send no room ID or audio.
  Returning requires successful checks of the same Wi-Fi network spanning at
  least ten seconds. A failed check or network change resets that interval.
  If mobile becomes unavailable, the phone tries the normal route again.

## Reconnecting during Talk

- A brief relay cut on the same route uses [session resume](agent-protocol.md).
  A working direct path can keep carrying speech. If neither path works, the
  header shows Connecting and the phone drops new live samples. The phone
  waits up to 25 seconds for the peer and the Mac waits up to 30 seconds.
  Expiry ends the call.
- Switching routes requires a fresh handshake so the Mac learns whether to
  defer transfers. The phone also starts a fresh handshake if resuming would
  replay a missing live mic packet. This discards the old session's backlog,
  including any unconfirmed controls. Both ends clear unfinished speech.
  The phone waits up to 18 seconds for handoff, including retries. On a
  replacement connection the Mac allows 20 seconds to restore Talk.
- The mic stays off during handoff until the Mac acknowledges the new request.
  The usual 15-second mic request timeout still applies. Muted calls reconnect
  muted. End, unpairing and revoked mic permission stop capture immediately.
- When the relay carries live audio, WebSockets buffer up to
  12 packets for at most 500 ms. The HTTP fallback allows up to 37 packets for
  1.5 seconds to cover one serial upload. Mute and handoff clear either queue
  immediately. An interrupted hold-to-talk recording is discarded. Releasing
  a completed hold stops capture and gives a pinned connection up to three
  seconds to send the recording and its final mute command in order.
- A handoff preserves paused playback. If a reply was playing over headphones,
  the phone checks the output before continuing it after reconnection. A lost
  private route leaves the reply paused.
- The pinned relay gets one bounded attempt to send the final control. If the
  connection has failed, the Mac can take until its timeout to stop.

## Repeatable host checks

From the repository root with the usual build dependencies installed, run

```sh
bash tests/integration/run.sh voice_handoff scenarios::netbridge scenarios::hotswap scenarios::voice_header
cargo test --manifest-path apps/Cargo.toml --locked -p agent
cc -std=gnu11 -I targets/moto-g-pure/ip/test -DVIOLET_WIDE_SOCKETS -DVIOLET_FOGONA_WIDE_SOCKETS targets/moto-g-pure/ip/test/test_sockets.c -o build/voice-sockets
./build/voice-sockets
swiftc companion/mac/VioletAgent/{AgentIsolation,LocalModelsStatus,ModelSelection,VoiceBackend,BroAgent}.swift companion/mac/Tests/BroGatingHost.swift -o build/voice-gating
./build/voice-gating
swiftc companion/mac/VioletAgent/{AgentIsolation,Secure,Store,PhoneLink,Direct,Relay}.swift companion/mac/Tests/PairingRecoveryHost.swift -o build/voice-pairing
./build/voice-pairing
```

The integration harness uses a simulated clock and radio with the shipped
selection policy and bridge. The Agent tests exercise resume and fresh
handshakes in memory. The C harness substitutes lwIP and bearer state. The Swift
checks cover backend gating, replacement and timeout. These checks do not establish real radio
latency, carrier behavior or audio quality.

With Redis 7 available, the [relay suite](../tools/chariot-relay/README.md)
also checks room replacement and recovery across two relay instances.
It runs the relay with test clients, independently of the phone Agent.

```sh
RELAY_TESTS_NEED_REDIS=1 cargo test --locked --manifest-path tools/chariot-relay/Cargo.toml --target-dir build/tests/relay
```

## Fogona walk test

Use a test phone and paired Mac running the matching builds, a controlled
access point, a TLS relay and a test SIM with data already authorized. Keep the
Mac on a separate working connection. Record elapsed times, transport changes
and pass or fail only. Do not collect speech, room IDs, addresses or credentials.

1. Establish Talk on usable Wi-Fi. Confirm two-way speech and one live
   conversation. Keep a separate, ordinary Wi-Fi transfer open. Say a short
   marker and ask the assistant to remember it.
2. Walk slowly toward weak coverage. While the relay still responds, confirm
   the phone stays on Wi-Fi despite changing bars. Briefly interrupt and restore
   the test AP's upstream link for under a second without breaking association.
   Check that there is no repeated switching.
3. Keep Wi-Fi associated and block only that AP's upstream access, including
   DNS. Observe the first missed response, connecting indicator, first cellular
   traffic and first successful reply. Confirm reconnection without a toggle,
   app restart or second session. Check that the original marker is retained.
   Say a different marker during the outage and check that it is never replayed.
   Verify the ordinary transfer did not move to mobile. Repeat with full
   Wi-Fi loss by walking out of range. On a separate trial, interrupt a
   power-key recording. Check that it does not resume as hands-free Talk.
4. Walk back. Restore the AP briefly, interrupt it again, then keep it working.
   Check that return waits for sustained successful probes and the same
   conversation continues on Wi-Fi. Verify no carrier, VPN or Wi-Fi preference
   changed.
5. Repeat with disabled data and separately with an unavailable SIM. Restore
   Wi-Fi within the recovery window, then repeat with a longer outage. Check
   that the short outage recovers and the long one ends voice, releases the
   mic and voice wake lock, and requires an explicit Talk. Confirm that a
   protected VPN never sends voice outside the tunnel.
6. In separate trials during recovery, mute, mute then End, and revoke mic
   permission. Verify mute stays muted, End and revocation stop capture and
   release the voice wake lock, and reconnection never revives the mic.
7. Play a long reply over headphones. Disconnect them before a handoff, then
   repeat with disconnection during the network gap. Verify the reply stays
   off the loudspeaker after reconnection. Repeat with the headphones still
   attached and check that new speech plays there. Restore the test fixtures
   to their initial state.

The stall interval is a detection target. Registration, TLS, carrier and paired
Mac response times all contribute to the audible gap.
