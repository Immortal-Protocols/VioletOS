# Password providers

A foreground app can ask the user's chosen password manager to fill one login or save a new or changed password. The manager owns the vault, account matching, authentication and consent screens. The OS identifies both apps and routes the request. Only system Settings can change the default manager or trust a browser.

This API is experimental. Test with fictional data on the matching developer image. [Test results and reproduction steps](password-provider-tests.md)

## Choose the right role

| Your app | What to do |
| --- | --- |
| Native app | Pass `None` for the origin. The manager receives your app ID and executable digest. You need no role. |
| Browser | Call `advertise(Role::Browser)` on foreground entry. The user must enable your build under **Trusted browsers** before you can pass an HTTPS origin. |
| Password manager | Call `advertise(Role::Provider)` on foreground entry. Ask to become the default during setup or let the user choose your app under **Password manager**. |
| System Settings | Show the requesting app ID and ask the user to decide. Settings can replace or disable the manager and revoke browser grants independently. |

Open each app once to register its role. In Studio, go to **Settings → Apps** or search Settings for **Password manager** or **Trusted browsers**. In Classic, go to **Settings → Privacy**. Each group appears only after an app registers for that role. A browser can request its own native login without permission to name a website.

### Ask to become the default

Use the [Rust SDK](../apps/lib/violet/src/credentials.rs) after your first foreground frame. If the display is still switching apps, retry registration briefly. Offer the choice once during setup and provide a button for later.

```rust
use violet::credentials::{advertise, is_default, request_default, Role};

fn offer_during_setup() -> std::io::Result<()> {
    advertise(Role::Provider)?;
    if !is_default()? {
        request_default()?;
    }
    Ok(())
}
```

`request_default()` takes no app ID. Settings shows the caller's identity, explains which passwords it can receive and offers **Set as default** or **Cancel**. Approval replaces the previous manager. Cancel keeps the previous choice. Neither choice grants browser access. Calling it when already selected does nothing.

Success means the OS handled the request. Check `is_default()` when focus returns to find out whether the user selected your build. Keep the vault usable after cancellation or on firmware without the API.

## Fill or save a login

```mermaid
sequenceDiagram
    actor User
    participant App as App or trusted browser
    participant OS as VioletOS runtime
    participant Manager as Default manager
    User->>App: Tap Fill or Save
    App->>OS: request_fill or request_save
    OS-->>App: Ticket
    OS->>Manager: Give focus
    Manager->>OS: pending()
    OS-->>Manager: Caller identity, optional origin and proposed login
    Manager->>User: Show target and ask for approval
    User-->>Manager: Choose account, approve save or cancel
    Manager->>OS: finish(ticket, reply)
    OS->>App: Return focus
    App->>OS: take(ticket)
    OS-->>App: Filled, Saved or Declined
```

Keep the ticket in memory alongside the screen or form that started the request. Wait for focus and the display to return before collecting the answer. Leave manual entry available on cancellation, timeout or error.

| App call | What it does |
| --- | --- |
| `request_fill(origin)` | Opens the manager and returns a ticket. The manager chooses what to show. The caller cannot list accounts. |
| `request_save(origin, username, password)` | Sends one proposed login to the selected manager. Ask the user before sending it. Use the same call for updates. |
| `take(ticket)` | Consumes the answer once. Use `Filled(login)` only on the original form. `Saved` acknowledges durable acceptance, which can include an encrypted pending change. `Declined` leaves the form alone. |
| `cancel(ticket)` | Discards the caller's live exchange when the caller has foreground access. It cannot undo a save the manager already committed. |

For a native form, start with `let ticket = violet::credentials::request_fill(None)?;`. A trusted browser can use `Some("https://example.org")`. A successful fill should leave submission to the user. Never replay a sign-in when the app regains focus.

### Browser checks

Derive the origin from the committed top-level document after verifying TLS. Check the form destination. Bind the ticket to the tab, document, origin and fields, then verify all four again on return. Discard the answer if any changed. Never infer a site from page text, a script, an iframe or user input. Never retry a rejected website request as a native app request.

Use lowercase ASCII HTTPS origins with DNS labels or IPv4 and an optional non-default port. Omit the path, trailing slash, credentials, query, fragment and `:443`. Match the complete origin, including subdomains and ports. The runtime checks syntax and browser permission. It cannot verify the document a trusted browser claims to show.

## Handle requests in a manager

1. Call `pending()` on foreground entry. `None` means there is nothing to handle. A request includes a ticket, the OS-supplied caller, an optional origin and an optional proposed login in `save`.
2. Show the complete origin or native app identity. Match native records by app ID and executable digest. Keep native and website records separate.
3. For a fill, authenticate the user and let them choose an account. Use `finish(ticket, Reply::Fill(username, password))` for that account only.
4. For a save, identify the account, distinguish an update from a new login and ask permission. Recheck the pending ticket before writing. Use `finish(ticket, Reply::Saved)` only after durable storage. If the reply fails, the write may still have succeeded. Check for duplicates before retrying.
5. Use `finish(ticket, Reply::Decline)` for either cancellation. Blank sensitive views on focus loss. Drop request data and wipe your own copies.

`session_clock()` returns a lock generation and monotonic milliseconds. A manager can use them to limit an in-memory unlock session. Require authentication again if the generation changes, the deadline passes or the check fails. Each manager decides its own timeout and save policy. The clock alone cannot authenticate anyone.

## How the platform enforces the choice

- [Settings](../apps/open/settings/src/main.rs) uses `pending_default()` and `decide_default(ticket, approve)` for onboarding. It uses `candidates()` and `set_enabled(candidate, enabled)` for manual changes. The runtime restricts these calls to the system Settings image.
- The [runtime](../runtime/open/credential_provider.rs) checks the active process, canonical entrypoint, executable digest and trusted display. Registration alone grants nothing. Sentinel seals enabled roles in `/data/.credential-roles`. A different executable needs a fresh grant. Unselected apps register again after boot.
- The [broker](../runtime/open/credential_exchange.rs) permits one exchange at a time. Both endpoints are bound to process slot, PID and executable identity. Requests expire after 120 seconds. Answers expire after 10 seconds. App exit, unrelated focus loss, lock, display cover or a change of grants can end the exchange.
- The [wire format](../apps/lib/violet/src/credentials/wire.rs) uses version 1 of ioctl `0x56b4` on `/dev/violet/sys`. Usernames allow up to 768 UTF-8 bytes without control characters. Passwords require 1–1,024 UTF-8 bytes. Neither accepts embedded NULs. Handoff stays in memory. The broker wipes its payload and the SDK wipes frames and login strings. Keep passwords out of logs, clipboard, arguments and screenshots.

This prototype has no passkeys, unattended autofill, authenticated publisher migration or independent security audit.
