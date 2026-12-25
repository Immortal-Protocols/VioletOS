# Password providers

This experimental API lets the foreground app ask the user's chosen password manager to fill one login or save a new or changed password. The manager owns its vault, matching rules, authentication and confirmation screens. The operating system routes requests and enforces app identities. No browser or manager is built into the protocol.

## Connect two apps

Open the manager and browser once. Each calls `violet::credentials::advertise` after presenting its first foreground frame. In **Settings → Privacy**, choose one **Password manager**. Turn on **Trusted browsers** only for browsers you trust to report the real site. Turn a switch off to revoke access. A native app needs no browser grant to request its own logins.

The runtime verifies the installed entrypoint, active process and trusted display through the existing credential binding. It takes the app name and executable digest from the runtime. Only the system Settings image may grant a role. Selection is sealed by Sentinel and stored in `/data/.credential-roles`. Installing a different executable requires granting it access again. Unselected candidates advertise again after boot.

## Request a password

```rust
use violet::credentials as passwords;

// In response to a tap in a native app, keep the ticket in memory.
let ticket = passwords::request_fill(None)?;

// When focus returns and the display is ready, take the answer once.
match passwords::take(ticket)? {
    passwords::Outcome::Filled(login) => {
        // Check that the same screen and account form are still active.
        form.fill(&login.username, &login.password);
    }
    _ => {}
}
```

Use `request_save(None, username, password)` after the user chooses Save. Only `Outcome::Saved` confirms durable acceptance. A manager may encrypt a pending change and merge it when the user next unlocks. Never retry a submission on focus return. Handle denial, timeout and old firmware by leaving manual entry available.

A trusted browser passes `Some("https://example.org")` instead of `None`. Derive it from the committed top-level URL, verify TLS and the form destination and bind the ticket to the tab, document and controls. Recheck all of them before filling. Never take the site from a page title, a script, an iframe or user input. Only ASCII HTTPS origins with DNS labels or IPv4 and an optional non-default port are accepted. The runtime cannot independently inspect browser documents. A malicious trusted browser can misrepresent the origin.

## Implement a manager

1. Call `advertise(Role::Provider)` on foreground entry. Retry briefly while the display becomes ready. Call `pending()` to receive the request.
2. Display the OS-supplied caller and the complete origin, or the app identity for native requests. Match native credentials by app and executable digest. Match websites by exact origin. Authenticate and ask the user to choose an account before returning any password.
3. A request with `save` contains a proposed login. Show the account and ask before saving or updating. Check the ticket again before committing. Reply with `finish(ticket, Reply::Saved)` after durable storage. For fill use `Reply::Fill(username, password)`. For either use `Reply::Decline` on cancellation. Drop request data and blank the screen on focus loss.
4. Optional `session_clock()` returns a device lock generation and monotonic milliseconds. A manager may use it to expire a short-lived in-memory session. An unavailable check should require fresh authentication. This is a hint for application policy. It cannot authenticate a user.

## Boundaries and tests

[SDK](../apps/lib/violet/src/credentials.rs) · [Wire format](../apps/lib/violet/src/credentials/wire.rs) · [Policy and tests](../runtime/open/credential_exchange.rs) · [System calls](../runtime/open/credential_provider.rs)

The versioned ioctl on `/dev/violet/sys` allows one exchange at a time. It expires after 120 seconds and a result expires after 10 seconds. Unrelated focus changes, app exit, a locked or unavailable display and grant changes discard the exchange. Both endpoints are bound to a process slot, PID and executable identity. The broker wipes its payload on drop. The SDK wipes request frames and login strings. Apps remain responsible for their own copies. The API does not use a clipboard, command-line arguments, a network service or a disk mailbox for handoff.

Run `make test-unit` for policy and integration tests and `make test-local` for the platform suites. On an isolated ARM64 developer image test save, update, mismatched origin, cancellation, one-shot fill and revocation using fictional data. This prototype has no passkeys, unattended autofill, authenticated publisher migration or security audit.
