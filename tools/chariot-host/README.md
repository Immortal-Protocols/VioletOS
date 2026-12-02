# Shared Chariot trial

One dedicated Chariot serves the account’s apps under `/<agent-uuid>/<app-id>`. The UUID identifies this account’s trial host across paired phones. Chariot terminates HTTPS. The router listens on loopback. A private Unix socket accepts releases through the companion’s authenticated SSH connection.

## Provision a test host

Use a new, empty test agent. Run `python3 tools/chariot-host/deploy.py init AGENT_UUID` from the trusted Mac. This installs the startup manifest, restarts that agent and waits for its public health route. Existing app manifests are protected. Configure the companion trial as described in [the companion guide](../../companion/mac/README.md).

The normal launcher needs Linux bubblewrap with permission to create namespaces. It mounts one static server binary and the shared data directory and passes a listening socket on fd 0. The Debian zeroclaw trial pod ran as UID 65534 and refused user namespaces. For this pod, provision with repeated `--reviewed APP=PATH_TO_BINARY` arguments. This alternate launcher executes only exact operator-reviewed SHA-256 digests bound to the named app. It is suitable for the two known trial apps. Open-ended builder releases need a host that supports the isolated launcher.

## Build and release

Generate the two local example repositories with `python3 tools/chariot-host/examples/create.py DIRECTORY`. Each has a Python client, capability manifest, Rust server and build instructions. The template embeds SQLite in the Rust executable. Both apps use the shared `DATABASE_PATH` and `DATA_DIR`.

Build for the CPU reported by the agent. The test Chariot reported x86-64. Install the matching Rust musl target. A fresh companion trial workspace fetches the locked dependencies and installs the matching musl headers for SQLite during setup. The builder runs `./build-server NAME ARCH` offline, then `./release BINARY --channel CHANNEL`. Its release channel accepts only the bytes of a binary. The companion chooses the account, repository and app when it starts the session. Changing accounts or ending the session revokes its grant.

The router starts each candidate on a separate socket and requires a successful health check. It atomically saves the active and previous digests. In-flight requests finish on the release they started with. Repeating a deploy of the same bytes returns the same digest and route. A trusted operator can switch back with the following command, substituting the test agent, app ID and repository.

```sh
chariot ssh AGENT_UUID -- '/usr/bin/python3 /agent-data/workspace/.chariot-app/host.py rollback APP --repository OWNER/REPO'
```

A binary rollback retains database and file changes. Use additive schema changes when old binaries may run. Back up SQLite through its backup API and copy shared files at a coordinated write boundary before moving an app. Existing per-app endpoints continue serving their installed clients.

## Trial results

The live test account’s dedicated x86-64 Chariot served two independently built binaries. Both HTTPS routes read the profile and file written by the other. Scorekeeper answered continuously during the Sketch Feed upgrade. Retrying the same release returned the same digest. An unapproved binary and an unhealthy approved candidate both left the selected route serving. The host rejected a truncated upload before activation and acknowledged the intact retry. The trial’s SQLite backup and file also opened through both apps on a separate local host.

After explicit hibernation, an HTTPS GET returned 503 and the CLI still reported the host hibernating. An authenticated Chariot message woke the host. Both routes, the profile and the file returned. A production phone-only wake path remains an upstream or companion integration requirement.

`make test-unit` exercises the router, release persistence, repository binding and failure recovery using local sockets. The same trial runs against real native Rust binaries by setting `VIOLET_SKETCH_BINARY`, `VIOLET_SCORE_BINARY` and `VIOLET_UPGRADE_BINARY` when invoking `python3 tools/chariot-host/test_host.py`. The isolated launcher also ran in a disposable AArch64 Linux VM.

The Moto G Pure received the HTTPS-capable Python runtime and trial apps over its existing encrypted pairing. Refusing or timing out on the network prompt returned a recoverable permission error. After consent, it posted a record over HTTPS (201) and retrieved it (200). An independent Mac client retrieved the same record. Both AArch64 and ARMv7 runtime packages passed their ELF and size checks. The second supported handset still needs a physical cross-phone trial.

A typed request to Rose built a Python Scorekeeper client and cross-compiled its Rust server in the app’s scoped workspace. The restricted pod refused the newly generated binary’s digest. The paired install succeeded against the previously verified Scorekeeper route, and Rose reported both outcomes. A follow-up request changed the client’s refresh label and reinstalled the same app against the same route in six seconds. The server stayed on its active release. Python-first remains opt-in pending a host for arbitrary isolated releases and verification on both phones.
