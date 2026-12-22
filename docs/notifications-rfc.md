# RFC: A first-class Notifications service

**Status:** Proposed. Nothing here is implemented.
**Context:** Prompted by PR #330 (*owner-authorized background messaging sessions through screen lock*). A messaging app that keeps its connection through the lock has one way to tell the owner a message came: `notify TEXT`, which the runtime rewrites to `notify New activity` for that app (`runtime/open/device.rs` `system`). That is the right guarantee, but it is a string rewrite in the command dispatcher, and it is the only notification rule the lock has. The feature #330 adds is the first one whose whole point is a notification, and the thing it posts to is a list of eight lines.

## Today

- **Posting.** Any open app writes `notify TEXT` to `/dev/violet/sys`. The Open Runtime keeps the last eight, for all apps together, as `TITLE<TAB>TEXT` lines in its own heap (`runtime/open/sysui.rs` `Notes`): the title is the runtime's name for the app, at most 24 characters, marked `INSTALLED` when the app is not from the image; the text is at most 80.
- **Reading.** Home alone may read them (`notifications`, `HOME | NOT_LOCKED`) and shows the newest under the date.
- **The lock screen.** The runtime sends Display the count with each `SCREEN_SYNC` (low 16 bits of `arg`; Violet Shield's warnings are the high 16). Display draws `N NOTIFICATIONS`, never who or what.

## What is missing

1. **No identity.** A post has no id, so an app cannot replace or withdraw one. A message read on another device stays in the list until seven others push it out.
2. **No quota.** The eight slots are shared. One app posting in a loop removes everyone else's, and inflates the lock screen's count.
3. **Nothing happens.** No sound, no haptic, no screen. With #330 a message arrives on a locked phone in a pocket and the phone does nothing the owner can notice.
4. **No way back.** A notification cannot be tapped. Home shows a line of text and the owner finds the app.
5. **Not kept.** The list is the runtime's heap: a warm restart of the Open Runtime or a reboot empties it.
6. **No owner control.** No permission, no per-app mute, no quiet hours. Any app may post from the moment it is installed.
7. **One lock rule, in the wrong place.** Count-only is fixed, and #330's "generic only" rule lives beside the system command checks rather than with the notifications it governs. The next feature that posts while locked (an alarm, a call, a finished download) adds another special case there.
8. **Frozen apps cannot post.** A frozen app runs no code (`lifecycle.rs`), so a reminder or timer has to hold a wake lock for its whole wait just to say one line at the end.

## Goals

- One service owns every notification: its content, how long it lives, whether it alerts, and what the lock screen may show of it.
- The lock screen's default stays what it is today: a count, nothing else. Showing more is the owner's choice, per app.
- #330's guarantee becomes a rule of the service with a host test, not a rewrite of a command.
- Apps keep working: `notify TEXT` stays.
- No new capability for apps to learn about each other: an app never reads another app's notifications.

**Not goals:** a push service (there is no vendor relay to wake an app; an app that wants messages while behind keeps its own connection under a wake lock or a #330 session); custom layouts, pictures or inline reply; an app that listens to all notifications (a watch companion) — that needs a privileged capability and its own review.

## Design

```
  app ──write──▶ /dev/violet/notify ─┐                    ┌──▶ Home (the list, unlocked)
  app ──"notify TEXT" (kept) ────────┤                    │
                                     ▼                    │
                          Open Runtime: names the app,    │
                          the lock state, the session     │
                                     │ POST / WITHDRAW    │ LIST / OPEN
                                     ▼                    │
                       ┌───────────────────────────┐      │
                       │  Notifications (comp. 30) │──────┘
                       │  center.rs: the rules     │
                       │  store: sealed, on /data  │── verdict ──▶ Open Runtime: haptic, sound
                       └─────────────┬─────────────┘
                                     │ a page it writes, Display maps read-only
                                     ▼
                          Display: the lock screen's count and rows, the band's dot
```

### The service

A component of its own on AArch64, the next free number (30 today), laid out as the network and file bridges are: `services/notifications/` with `center.rs` (the rules, pure, no seL4), `proto.rs`, `server.rs` and `process.rs`. The 32-bit Open Runtime runs the same `center.rs` in itself, as it runs `data.rs`.

The supervisor gives it:

- the receive side of one endpoint that only the Open Runtime holds, and a window both map;
- one page it writes and Display maps read-only: the lock screen's summary (below). Display never calls the service, so a stuck service cannot hold up the trusted UI;
- the sealing key page Storage fills once `/data` is open, as the Bluetooth service gets for its bond store;
- its thread and a small heap.

No device, no Audio, no Power, no Radio. It decides; the Open Runtime, which already holds the motor and the sound paths, carries out an alert.

A fault restarts it alone, under the same limits as the bridges. It loads its store again, and every answer carries its start count so the runtime knows to resend what was in flight.

### A notification

| Field | Set by | Notes |
| --- | --- | --- |
| owner, installed | Open Runtime | The app's identity as the runtime knows it, never what the app says. An installed app is always marked, as today. |
| id | app | 32 bits. Posting an id again replaces it in place; `withdraw id` removes it. |
| title, body | app | At most 48 and 240 characters, control characters removed. |
| urgency | app | `quiet` (list only), `normal` (may alert), `urgent` (alerts through quiet hours if the owner allows that app to). |
| open | app | Up to 128 bytes handed back to the app when the owner taps it. Opaque to the system. |
| when | service | Its clock, not the app's. |
| restricted | Open Runtime | Posted by an app the runtime is treating as hidden (#330's `background_restricted`). See below. |

Limits, enforced by the service: 16 live notifications per app, 64 in all; when an app is at its limit its own oldest goes, never another app's. An app may alert once every five seconds; faster posts are kept but silent. A removed app's notifications go with it.

### What apps call

- **`/dev/violet/notify`**, a new device with a binary record in `runtime/open/abi.rs`: write a record to post or withdraw. It needs the `notify` capability in the manifest.
- **`notify TEXT`** stays in `/dev/violet/sys`, as a post with id 0, `normal`, no title. The Agent's and Home's calls are unchanged.
- **A tap** opens the app (or brings it to the front) and delivers the `open` bytes as an event on `/dev/violet/events`; a cold start also gets them in its arguments.
- `apps/lib/violet` gets `notify::post` and `notify::withdraw`; Python gets the same two calls.

### Permission

`notify` joins the capabilities the owner is asked about (`policy.rs` `CONSENT`: net, mic, camera, bluetooth, install-apps). Prompts are only ever raised over the app on screen, so an app asks ahead with `consent notify`, as it can for the others. Image apps need no prompt.

Until the owner has answered, an app's posts are kept and listed but never alert and never add a row to the lock screen. That is exactly today's behaviour, so no existing app breaks and no app gains an alert it was not given.

Settings gets a Notifications page: per app, allowed or not; alert or silent; what the lock screen shows (below); and quiet hours for the phone.

### The lock screen

Three levels per app, the owner's choice in Settings, drawn by Display from the service's page:

1. **Count** (the default, today's behaviour): the app adds to `N NOTIFICATIONS`.
2. **Name:** a row with the app's runtime-given name and how many.
3. **Content:** title and body.

The page holds only what the levels allow, so a level the owner did not choose is not in Display's address space to draw by mistake. The band gets a dot while anything is unseen.

**Restricted posts (#330).** When the runtime marks a post `restricted`, the service drops the app's title, body and `open` bytes before storing anything and keeps a fixed public line (`New activity`), whatever the app's lock-screen level. One rule in `center.rs`, with a host test, replaces the rewrite in `device.rs`. `hidden_command` keeps allowing the post itself.

**The session is visible.** While a locked background lease is active the runtime posts a system notification of its own (`APP is connected in the background`), which only the system can withdraw. Tapping it after unlock offers Stop. Today the owner approves the session once and nothing afterwards shows that it is still running.

### Alerts

The service answers each post with a verdict: nothing, haptic, haptic and sound, and whether to light the screen. The runtime plays it through `haptic.rs` (a new `notify` pattern in the design's tokens) and Audio, and asks Display to show the lock screen for a few seconds. The verdict folds in the app's permission, its urgency, the rate limit, quiet hours, and whether the app is the one on screen (then nothing: it can show the message itself).

No new wake source. A post only happens while its app runs, which behind the lock means a wake lock or a #330 session; this design does not extend either.

### Scheduled notifications

A post may carry a time. The service keeps it and asks the runtime to arm Power's alarm for the earliest one, so a timer or reminder fires with its app frozen or closed and no wake lock held for the wait. At most eight pending per app.

### Home and the list

Home keeps drawing the list while unlocked: `notifications` now answers ids and fields rather than tab-separated lines, and Home gets `notification open ID` and `notification dismiss ID` (both `HOME | NOT_LOCKED`). Display draws only the lock screen and the band, so the trusted UI gains one page to read and no list logic.

## Trust

What this changes, and what it does not:

- **Changes.** Notification state leaves the Open Runtime's heap: it survives a warm restart and a reboot, sealed under the passcode with the rest of `/data`. Quotas, the lock-screen levels and the restricted rule are in one small process with no device and no network. Display reads the lock screen's content from a page it maps itself rather than from words in `SCREEN_SYNC`.
- **Does not change.** Who posted is the Open Runtime's word, as it is for the file bridge's paths and the network bridge's slots. A compromised runtime can post as any app, mark nothing restricted, or post nothing. It still cannot draw over the lock screen, and it cannot put more on it than the owner's level for the app it names.
- Violet Shield's warning count stays its own number on the lock screen; it is not a notification and no app can raise or clear it.

## Testing

Per [AGENTS.md](../AGENTS.md): host integration tests, no new QEMU suite, CI time unchanged.

- `tests/integration/scenarios/notifications.rs`, over the shipped `center.rs`, `server.rs`, `proto.rs` and Display: replace and withdraw; an app at its limit loses only its own; the rate limit; unanswered consent never alerts; each lock-screen level puts exactly its fields in the page; a restricted post stores no app text; the store comes back after a fault and after a restart of the World; a removed app's notifications are gone; a scheduled post fires with its app frozen.
- `runtime/open/tests/sysui_host.rs` keeps `notify TEXT`'s cases.
- QEMU: one assertion inside an existing boot of `targets/qemu/test_system.py` that a post from a test app reaches the lock screen's count through the real component.

Nothing is board-specific: the Moto G Pure and the Moto G Play 2024 differ only in what the motor and speaker already do.

## Milestones

1. **The rules, in place.** `center.rs` replaces `Notes` inside the Open Runtime on both architectures: ids, replace, withdraw, per-app limits, tap to open, Home's list. `notify TEXT` unchanged. The restricted rule moves out of `device.rs`. No new component, no new permission. This is the piece worth landing next to #330.
2. **The component.** Component 30 on AArch64, the sealed store, Display's page, the lock-screen levels, the band's dot.
3. **The owner's controls.** The `notify` capability and its prompt, Settings › Notifications, alerts, quiet hours, the background-session notification.
4. **Scheduled notifications.**

Later, each its own proposal: buttons on a notification (reply, mark read), a listener capability for companions, a relay for push.

## Open questions

1. **Does #330 wait for milestone 1?** Proposed: no. Its rewrite is correct and small; milestone 1 moves it. The alternative is to land milestone 1 first so #330 never adds the special case.
2. **May a restricted post keep its text for after unlock?** Proposed: no, as #330 has it. Keeping it would mean message text held by the system while locked, which is what the session's scope excludes; the app can post the real text itself once unlocked and in front.
3. **Should the list be Display's instead of Home's?** A trusted list could not be imitated or misreported by a compromised runtime, at the cost of scrolling, grouping and taps in the trusted UI. Proposed: Home's, and revisit if the list ever carries a decision (an approval, a pairing).
4. **Is count-only still the right default** once messaging works behind the lock, or should image apps default to *Name*?
5. **Does lighting the screen for a notification fit the handsets' power budget?** It needs a measurement on both boards before it is on by default.
6. **Where does the store live:** a sealed record of its own like the bond store (proposed), or a file under `/data` through the file bridge, which the 32-bit system would also get for free?
