# The Chariot relay

[relay.py](relay.py) pairs a phone and a Mac in a room and forwards their messages ([protocol](../../docs/agent-protocol.md)). It never sees keys or plaintext. Standard library only.

```sh
python3 tools/chariot-relay/relay.py --port 8787          # on a local network
python3 tools/chariot-relay/relay.py --port 8787 --stun 3478   # and the STUN rendezvous
tools/chariot-relay/deploy.sh violet-chariot              # on a Chariot agent
```

The phone and Mac default to `https://relay.chariots.sh` for new pairings. A pairing code carries its relay URL, and both clients keep that URL for reconnects.

## Permanent Chariot service

Deploy the relay from this repository to Chariot's Cloud Run project. The process keeps rooms in memory, so keep one warm instance and send all production traffic to one revision. Clients reconnect after an instance replacement. Continuous CPU allocation lets the relay expire disconnected peers between requests.

From the repository root, with deployment access to the `chariot-500921` project:

```sh
gcloud run deploy violet-relay --project=chariot-500921 --region=us-central1 \
  --source=tools/chariot-relay --port=8080 --min=1 --max=1 \
  --no-cpu-throttling --concurrency=500 --timeout=600 --no-invoker-iam-check
```

Keep the timeout short. Cloud Run has twice stopped routing to a healthy instance, for a reason not yet known. Open WebSockets then hold that instance until they reach the timeout, and `--max=1` appears to block a replacement until then, so every new connection gets 429 "Rate exceeded". With a 60-minute timeout this locked clients out for 43 minutes on December 9, 2026 and again on December 29. Do not raise `--max` instead: rooms are in memory, so a phone and its Mac could land on different instances. To recover sooner, deploy a new revision.

Cloud Run serves `violet-relay` in `us-central1`. Its custom domain mapping is `relay.chariots.sh`. The mapping requires a CNAME named `relay` pointing to `ghs.googlehosted.com.` in the `chariots.sh` zone. To recreate or inspect the mapping:

```sh
gcloud beta run domain-mappings create --project=chariot-500921 --region=us-central1 \
  --service=violet-relay --domain=relay.chariots.sh
gcloud beta run domain-mappings describe --project=chariot-500921 --region=us-central1 \
  --domain=relay.chariots.sh --format='yaml(status.resourceRecords,status.conditions)'
```

Check `curl --fail https://relay.chariots.sh/health` for `"ok": true`. Updated clients move pairings from the legacy `violet-chariot` endpoint to the production relay on startup, preserving the pairing keys. Custom and emulator relay URLs stay with their pairings.

## Agent-hosted relay

**Rendezvous for the direct path.** The relay carries the candidate exchange (inside the encrypted session), and the two ends learn their public UDP addresses from STUN. A Chariot is HTTPS only, so with it they use public STUN servers (Google's and Cloudflare's); a relay on a host that can take UDP answers STUN itself with `--stun PORT` (`@sys set stun HOST:PORT` on the phone, `VIOLET_AGENT_STUN` on the Mac). `make test-agent` uses that.

What a Chariot does that matters here (learned November 2026):

- The app is a `chariot-agent-app/v1` (`.chariot-app/app.json` and `start` in the agent's workspace), served at `https://agent-<id without dashes>.apps.chariots.sh` behind Google's front end, HTTPS only.
- The app starts when the pod starts. After `deploy.sh`, restart it: `chariot hibernate violet-chariot`, then `chariot message violet-chariot ping` wakes it with the new code.
- The proxy answers WebSocket upgrades with 403 and ends a request after about 12 s, so clients poll (8 s holds) through it; `--poll-only` makes a local relay behave the same way for tests.
- Idle agents hibernate; `violet-chariot` is set to 90 days (`chariot hibernate-after set 90:00:00 --agent violet-chariot`). A hibernated agent answers 503 until a message wakes it.
- The zeroclaw image costs $0.20 a day.
