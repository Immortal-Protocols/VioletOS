# The Chariot relay

Pairs a phone and a Mac in a room and forwards their messages ([protocol](../../docs/agent-protocol.md)). It never sees keys or plaintext. There are two programs with the same protocol:

- **The service** ([src](src), Rust) behind `https://relay.chariots.sh`. Its rooms are in Redis, so any number of instances can serve them and any one may go at any time.
- **[relay.py](relay.py)** (Python, standard library only) for one Mac, the tests and a Chariot agent. Its rooms are in memory, so it runs as one process.

```sh
python3 tools/chariot-relay/relay.py --port 8787          # on a local network
python3 tools/chariot-relay/relay.py --port 8787 --stun 3478   # and the STUN rendezvous
tools/chariot-relay/deploy.sh violet-chariot              # on a Chariot agent
```

The phone and Mac default to `https://relay.chariots.sh` for new pairings. A pairing code carries its relay URL, and both clients keep that URL for reconnects.

Rooms under `/v1` are fixed names; rooms under `/v2` are [signed](../../docs/agent-protocol.md#signed-rooms): named after an Ed25519 key, joined only by answering the relay's challenge with it ([signed.rs](src/signed.rs), and `proof_ok` in relay.py). Keep `/v1`: pairing uses it, and so does every phone and Mac from before signed rooms. `/health` counts `legacy` and `signed` joins, so it shows when the old clients have gone.

## How the service works

An instance holds only its own sockets. Everything about a room is in Redis and changes only in the Lua scripts in [src](src) ([rooms.lua](src/rooms.lua) lists the keys), each of which runs as one step whichever instance calls it.

- **Who is in a room.** A key per role names the connection that has it, refreshed every 10 s and gone after 45 s without. A newer connection takes the role from the older one, on any instance.
- **Messages to a WebSocket** go through pub/sub, one channel per instance, and are not stored. If nobody listens there, that instance has died and the sender's client is told its peer is down.
- **Messages to a polling client** wait in its inbox in Redis, since each of its requests may reach another instance.
- **Backpressure.** Pub/sub has none, so Redis counts the bytes each connection has yet to take. Above 1 MiB the relay stops reading the sender's socket; an upload over 16 MiB is answered 503, and the client sends it again.
- **Losing Redis.** An instance hears its own beat on its channel every 2 s. When it stops, messages may have been lost, so it closes its connections, answers `/health` with 503 and lets the clients come back. A WebSocket upgrade is still accepted and held for up to 10 s until Redis is back, because older clients take an HTTP error there for a proxy that refuses WebSockets, and poll from then on. A socket closed right after its upgrade would not do: Google's front end answers the client 502 instead. A forced Memorystore failover on staging (December 30, 2026) took the relay away for about 15 s, after which both instances came back by themselves.
- **Stopping.** On SIGTERM it leaves the rooms and closes its sockets; the clients reconnect to another instance.

## Test

`make test-unit` runs the tests, except in the short CI selection; [test_relay.py](test_relay.py) covers relay.py's signed rooms and its Ed25519 code (RFC 8032 vector, and the room names every client derives). [tests/instances.rs](tests/instances.rs) starts two relays on one Redis and puts the phone and the Mac on different ones; it needs a `redis-server` 7 on `PATH`, in `REDIS_SERVER` or built in `build/redis/src`, and is skipped without. Run alone:

```sh
RELAY_TESTS_NEED_REDIS=1 cargo test --manifest-path tools/chariot-relay/Cargo.toml --target-dir build/tests/relay
```

To run the service locally: `REDIS_URL=redis://127.0.0.1:6379 PORT=8787 chariot-relay`.

## Deploy the service

It runs on Cloud Run as `violet-relay` in `us-central1`, project `chariot-500921`, with Memorystore for Redis on the `default` network. Once, to set up Redis (Standard tier: a standby takes over when the primary fails), its address in Secret Manager, and an identity that can read only that:

```sh
gcloud services enable redis.googleapis.com --project=chariot-500921
gcloud redis instances create violet-relay --project=chariot-500921 --region=us-central1 \
  --tier=standard --size=1 --redis-version=redis_7_2 --network=default --enable-auth
gcloud iam service-accounts create violet-relay --project=chariot-500921
(host=$(gcloud redis instances describe violet-relay --project=chariot-500921 --region=us-central1 --format='value(host)')
 auth=$(gcloud redis instances get-auth-string violet-relay --project=chariot-500921 --region=us-central1 --format='value(authString)')
 printf 'redis://:%s@%s:6379' "$auth" "$host" | gcloud secrets create violet-relay-redis-url --project=chariot-500921 --data-file=-)
gcloud secrets add-iam-policy-binding violet-relay-redis-url --project=chariot-500921 \
  --member=serviceAccount:violet-relay@chariot-500921.iam.gserviceaccount.com --role=roles/secretmanager.secretAccessor
```

Then, from the repository root, first as `violet-relay-staging` and, once a phone and a Mac have been tried on it, as `violet-relay`:

```sh
gcloud run deploy violet-relay-staging --project=chariot-500921 --region=us-central1 \
  --source=tools/chariot-relay --port=8080 --min=2 --max=10 \
  --no-cpu-throttling --concurrency=500 --timeout=3600 --no-invoker-iam-check \
  --service-account=violet-relay@chariot-500921.iam.gserviceaccount.com \
  --set-secrets=REDIS_URL=violet-relay-redis-url:latest \
  --network=default --subnet=default --vpc-egress=private-ranges-only
```

Staging and production must not share a room, or a client on one would replace its other self on the other; a phone and a Mac paired on the staging URL have a room of their own.

During a deploy, sockets stay on the old revision until they reach the timeout. Between two revisions of this service that does not matter. When moving from or back to `relay.py`, whose rooms are its own, a pair can be apart until both ends have reconnected, up to the old revision's timeout.

**Keep the timeout at 60 minutes and more than one instance.** Cloud Run cuts every WebSocket at the timeout, 60 minutes at most, and apps from before [resuming](../../docs/agent-protocol.md#records) then end their voice conversation and their direct path; newer ones go on after a second or two. A 10-minute timeout did that to everyone on December 29 and 30, 2026. It was there because on December 9 and 29 Cloud Run stopped sending connections to a healthy instance until its last WebSocket ended: with `--max=1` every new connection got 429 "Rate exceeded", for 43 minutes the first time. With more instances the others should take new connections. The cause is not known; [others have seen it](https://discuss.google.dev/t/cloud-run-stops-routing-requests-to-a-healthy-instance-after-an-abruptly-rejected-websocket-upgrade/402422) after a WebSocket upgrade that was dropped without an HTTP answer, so the service always gives one.

**Alerts.** Cloud Monitoring checks `/health` every minute from several regions (uptime check "Violet relay health"). The alert policy "Violet relay is down" sends mail when more than one region has failed for 2 minutes; add people under its notification channels.

The custom domain mapping is `relay.chariots.sh`. It requires a CNAME named `relay` pointing to `ghs.googlehosted.com.` in the `chariots.sh` zone. To recreate or inspect the mapping:

```sh
gcloud beta run domain-mappings create --project=chariot-500921 --region=us-central1 \
  --service=violet-relay --domain=relay.chariots.sh
gcloud beta run domain-mappings describe --project=chariot-500921 --region=us-central1 \
  --domain=relay.chariots.sh --format='yaml(status.resourceRecords,status.conditions)'
```

Check `curl --fail https://relay.chariots.sh/health` for `"ok": true`; the counts are those of the instance that answers. Updated clients move pairings from the legacy `violet-chariot` endpoint to the production relay on startup, preserving the pairing keys. Custom and emulator relay URLs stay with their pairings.

## Agent-hosted relay

**Rendezvous for the direct path.** The relay carries the candidate exchange (inside the encrypted session), and the two ends learn their public UDP addresses from STUN. A Chariot is HTTPS only, so with it they use public STUN servers (Google's and Cloudflare's); a relay on a host that can take UDP answers STUN itself with `--stun PORT` (`@sys set stun HOST:PORT` on the phone, `VIOLET_AGENT_STUN` on the Mac). `make test-agent` uses that.

What a Chariot does that matters here (learned November 2026):

- The app is a `chariot-agent-app/v1` (`.chariot-app/app.json` and `start` in the agent's workspace), served at `https://agent-<id without dashes>.apps.chariots.sh` behind Google's front end, HTTPS only.
- The app starts when the pod starts. After `deploy.sh`, restart it: `chariot hibernate violet-chariot`, then `chariot message violet-chariot ping` wakes it with the new code.
- The proxy answers WebSocket upgrades with 403 and ends a request after about 12 s, so clients poll (8 s holds) through it; `--poll-only` makes a local relay behave the same way for tests.
- Idle agents hibernate; `violet-chariot` is set to 90 days (`chariot hibernate-after set 90:00:00 --agent violet-chariot`). A hibernated agent answers 503 until a message wakes it.
- The zeroclaw image costs $0.20 a day.
