# Password provider checks

The [provider API](password-providers.md) passed the host policy checks and an ARM64 emulator handoff with two separately installed test apps. One upstream ARM64 storage timing assertion still fails. The full `make test-local` run is **not green**.

## Reproduce the platform run

Use a prepared Linux build environment. This run used Debian under Docker on Windows, Rust 1.91.1, QEMU 11.1.4 with TCG and the developer image built from `7b9f03e`. Both QEMU binaries must be on the build environment's PATH.

```sh
qemu-system-arm --version
qemu-system-aarch64 --version
make test-local
```

The aggregate target stops at the first failure. Run the remaining targets separately if it stops at `test-system`.

| Target | Result |
| --- | --- |
| `make test-unit` | 262 suites passed, zero failed. Three Mac companion suites ran no tests. Includes the [exchange policy cases](../runtime/open/credential_exchange.rs). |
| `make test-system` | ARM64 failed the concurrent storage check below. |
| `make test-ci` | Passed. Touch, watchdog, Home, Settings, a setting across restart and Music ran on ARM64. |
| `make test-system32` | Passed. Both boots completed, six ABI probes ran, the staged update booted in slot B and the passcode lock survived restart. The optional Go probe lacked a toolchain. |

**32-bit boot.** QEMU 7.2.22 timed out before the runtime announced readiness. Switching the test environment to QEMU 11.1.4 allowed the image to boot. Both the earlier and current branch builds passed the suite with that version. No guest boot code or timeout changed.

**ARM64 storage.** [`sync_beside`](../targets/qemu64/test-apps/abi64/main.rs) requires a successful `fsync` lasting at least 20 ms. The slowest round of `try_wait` and metadata lookup in the other process must take less than half that time. The parent measures the child's entire lifetime, including preparation and exit. The child measures only the sync. The log alone cannot tell whether the slowest round overlapped the sync.

| Build under QEMU 11.1.4 | Child sync | Slowest parent round |
| --- | ---: | ---: |
| Unmodified upstream `f463ad0` | 22 ms | 44 ms |
| Provider branch `7b9f03e` | 2 ms | 43 ms |

These are individual samples, not a performance comparison. To reproduce, run `make test-system` in each checkout and look for `answered beside it`. The same assertion fails without the provider code. That leaves the concurrency question open. Keep the threshold intact and compare overlapping calls on a host with hardware acceleration before drawing conclusions about the handset.

## Exercise the handoff

Use synthetic accounts on a disposable developer profile. Install a manager and a requesting app separately. No third-party app is required in the OS image.

1. After registration, ask for the default role. Cancel in Settings and verify `is_default()` stays false. Retry from the manager and approve. Confirm that only the new manager is selected.
2. Ask to save a fictional native login. Verify the requester and account, approve and return. Ask to fill it, choose the login and check that the app waits for a separate submit action. The Windows ARM64 run covered these first two steps.
3. Repeat with another manager already selected. Cancel, change focus or wait 120 seconds. A stale approval must leave the original choice intact. Revoke the grant under **Settings → Privacy** and try again.
4. For a browser, try an HTTPS origin before and after enabling browser trust. Check a different subdomain, port and document. Never show the native test login as a site login.
5. Try a declined update, a duplicate ticket, a device lock and an app exit. Inspect the stored record after each case. A canceled fill must leave the form unchanged.

The emulator checks do not establish handset performance or replace a security review.
