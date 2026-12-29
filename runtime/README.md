# Runtime

The launcher calls the Runtime through [sdk.rs](sdk.rs). This interface is private to the system: apps from outside are open apps ([SDK and runtime policies](../README.md#sdk-and-runtime-policies)). The [Runtime process](process.rs) uses the endpoint badge assigned by seL4 to identify each caller. Its [router](router.rs) controls focus, routes requests to the appropriate service, and lets only the foreground client present pixels or receive touches. Who may ask for what is pinned both by host tests at the end of [process.rs](process.rs) (run by `make test-unit` through [open/tests/broker_host.rs](open/tests/broker_host.rs)) and by Kani inductive proofs in [verify/](verify/README.md) (whose concrete regression scenarios also run in `make test-unit`, with full Kani runs on `main` and via `workflow_dispatch` in `.github/workflows/runtime-proofs.yml`).

| App operation | Completion |
| --- | --- |
| Subscribe to contact, radio, power, volume or playback | Poll a persistent ticket until canceled. Contact reports new presses. The others report their initial state and the latest observed change. |
| Get a surface, checkpoint or device state | Poll a single-use ticket for the value or error. Each app can hold one outstanding request per service plus one local request. |
| Execute an operation | Acceptance returns a ticket. Await completion or discard the result. Independent workers wait for service replies. A pending radio request leaves display, touch, storage and app switching available. |

The version-one [wire format](protocol.rs) uses 14 ARM words. An app can write its own mapped surface between calls. Present requests name the changed rows.

Volume and playback go to the [Audio service](../services/audio/README.md). Runtime calls it directly, because Audio answers between hardware polls and never waits on a device. Any app may read them; only the app on screen may change the volume or play a sound.
