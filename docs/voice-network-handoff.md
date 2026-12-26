# Live voice handoff on Fogona

An established, paired Talk session can reconnect over an existing cellular bearer.
The phone keeps the same conversation and relay room, tears down the old direct path
and authenticates the paired Mac again. An interruption can lose words. Audio from
the outage is intentionally discarded.

## What to expect

- A live WebSocket sends a ping every second. Three seconds without a matching
  pong, or a socket failure, starts recovery. The HTTP fallback checks uploads
  with a three-second timeout and sends empty posts while silent. Weak signal
  bars alone never trigger a move.
- Only the installed Agent (image or authenticated layer) with an active voice
  indicator can request a mobile socket. The usual host and port policy applies.
  Radio binds only the requested TCP socket to an already usable cellular
  interface. It never turns on data or changes the system's default route.
  This path requires TLS and is unavailable for hotspot, phone proxy or protected
  VPN routing. Ordinary traffic continues to follow the existing route.
- To avoid waiting on a stalled Wi-Fi resolver, Radio can reuse a TCP destination
  that received data within 20 seconds, for the same owner, hostname and port.
  The address stays in Radio memory. TLS verifies the hostname again. A miss
  still uses the ordinary resolver. A working IPv4 path or active CLAT is
  required for a pinned connection.
- While pinned, the phone checks the default Wi-Fi path against the same TLS
  endpoint at five-second intervals. These checks send no room ID or audio.
  Returning requires successful checks spanning at least ten seconds. A failed
  check or lost association resets that interval. If mobile becomes unavailable,
  the phone immediately tries the normal route again.
- The header indicates reconnection. Capture stays subject to mute and microphone
  permission. Disconnected samples are dropped, as are old speaker buffers and
  queued mic packets. The outbound queue holds at most 12 mic packets and
  expires them after 500 ms. The phone ends voice and drops its voice wake lock
  18 seconds after the first interruption if authentication has not recovered.
  Further retries cannot extend that deadline. Tap Talk to start again.
- Use the matching Mac build for backend continuity. It mutes an active backend
  for up to 20 seconds after disconnect. A hello alone cannot restart input.
  End, permission revocation, unpairing or an explicit peer departure terminates
  voice. Older phones retain their existing disconnect behavior.

## Repeatable host checks

From the repository root with the usual build dependencies installed, run

```sh
bash tests/integration/run.sh voice_handoff scenarios::netbridge scenarios::hotswap scenarios::voice_header
cargo test --manifest-path apps/Cargo.toml --locked -p agent -- voice_handoff transport_failure_ends mic_permission_revocation opening_agent_preserves focus_lost_and_wake link::tests::
cc -std=gnu11 -I targets/moto-g-pure/ip/test -DVIOLET_WIDE_SOCKETS -DVIOLET_FOGONA_WIDE_SOCKETS targets/moto-g-pure/ip/test/test_sockets.c -o build/voice-sockets
./build/voice-sockets
swiftc companion/mac/VioletAgent/{AgentIsolation,LocalModelsStatus,ModelSelection,VoiceBackend,BroAgent}.swift companion/mac/Tests/BroGatingHost.swift -o build/voice-gating
./build/voice-gating
```

The integration harness uses a simulated clock and radio with the shipped
selection policy and bridge. The Agent test exercises a fresh authenticated
handshake in memory. The C harness substitutes lwIP and bearer state. The Swift
host check exercises backend gating. These checks do not establish real radio
latency, carrier behavior or audio quality.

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
   Wi-Fi loss by walking out of range.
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
   release the voice wake lock, and reconnection never revives the mic. Restore
   the test fixtures to their initial state.

The stall interval is a detection target. Registration, TLS, carrier and paired
Mac response times all contribute to the audible gap.
