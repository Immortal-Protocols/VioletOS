# RFC: A first-class Notifications service

**Status:** Proposed. Nothing here is implemented. Revised December 29, 2026 against `main` with the phone's top edge merged ([what changed](#what-the-revision-changed)).
**Context:** Prompted by PR #330 (*owner-authorized background messaging sessions through screen lock*). A messaging app that keeps its connection through the lock has one way to tell the owner a message came: `notify TEXT`, which that PR rewrites to `notify New activity` for the hidden app (`runtime/open/device.rs` `system`). That is the right guarantee, but it is a string rewrite in the command dispatcher, and it is the only notification rule the lock has.

## Today

The [top edge](../apps/open/topedge/README.md) gave notifications a face: a message runs out of the edge for 4.8 s with a tick, a message that leads somewhere is kept in what is pulled down until it is touched or thrown out, and touching it opens its app. What is underneath has not changed, and is now in three places:

- **`Notes`** (`runtime/open/sysui.rs`): the last eight `TITLE<TAB>TEXT` lines for all apps together, in the Open Runtime's heap. Its length is the lock screen's `N NOTIFICATIONS` (sent to Display in `SCREEN_SYNC`), and Home reads its newest line. Nothing ever removes a line, so the count only goes up, to eight, until a restart.
- **`News`** (`runtime/open/toplayer.rs`): a queue of 48 lines the runtime holds until the edge asks (`top take`); a notification is one line, `note PATH front|behind[,installed] TITLE<TAB>TEXT`.
- **The edge's tiles** (`apps/open/topedge/src/edge.rs`): the twelve newest, in the edge's own process, gone when it is started again.

And there are two kinds of sender:

- **The phone's own applications** say something under a key (`top say KEY …`, `violet::top`): a word, a message, a question with answers, a timer, music. They can change it and take it back (`hush`).
- **Every other application** has `notify TEXT`: no key, no way to change or take back, no answer.

## What is missing

1. **The three copies disagree.** Throwing a message out at the edge does not lower the lock screen's count. The edge restarting empties the list while the count stays. Home's line and the edge's newest tile can be different notifications.
2. **No identity for other apps.** A message read on another device stays until it is thrown out by hand. First-party apps already have keys; the mechanism exists and stops at the image's boundary.
3. **No quota.** Eight slots, 48 lines and twelve tiles are each shared by all apps. One app posting in a loop takes all of them.
4. **Not kept.** All three are heaps: a restart of the edge, a warm restart of the Open Runtime or a reboot loses them.
5. **No owner control.** No per-app switch, no quiet hours. Any app's `notify` produces a message and a tick from the moment it is installed.
6. **Structure by guessing.** The edge splits an image app's text at `": "` to find who wrote, and refuses names containing "violet". Rules about who may claim what are in the drawing code of an app.
7. **One lock rule, in the wrong place.** Count-only is fixed, and #330's "generic only" rule sits beside the system command checks. The edge is away while the phone is locked, so nothing else governs what the lock may show.
8. **A tap carries nothing.** Touching a message opens the app, not the conversation.
9. **A reminder needs its app running.** A frozen app runs no code (`lifecycle.rs`); the edge's timer is for the phone's own applications.

## Goals

- One store for every notification, which the edge, Home and the lock screen all read. Throwing one out anywhere removes it everywhere.
- The edge stays the surface. This proposal changes nothing of how it looks or moves.
- Other apps get the part of the first-party vocabulary that is safe to give: a key, change, take back, and where a touch leads.
- The lock screen's default stays a count. Showing more is the owner's choice, per app.
- #330's guarantee becomes a rule of the store with a host test.
- `notify TEXT` keeps working, at exactly what it does today.

**Not goals:** a push service (an app that wants messages while behind keeps its own connection under a wake lock or a #330 session); questions, timers and music for other apps (they stay the phone's own); an app that listens to all notifications.

## Design

```
  app ── /dev/violet/notify (API level 2) ─┐
  app ── "notify TEXT" (kept) ─────────────┤
  the phone's own apps ── top say KEY … ───┤
                                           ▼
                          Open Runtime: names the app, front or behind,
                          the lock state, a hidden session
                                           │ POST / WITHDRAW / DISMISS
                                           ▼
                       ┌─────────────────────────────┐
                       │  Notifications (comp. 30)   │
                       │  center.rs: the rules       │── records + alert ──▶ the top edge: message,
                       │  store: a system file       │                       tick, sound, the kept list
                       └──────────────┬──────────────┘── newest line ──────▶ Home
                                      │ a page it writes, Display maps read-only
                                      ▼
                           Display: the lock screen's count and rows
```

### The store and its rules

`center.rs`: pure Rust, no seL4, so the host tests run it as shipped. It replaces `Notes` and the `note` lines in `News`, and holds what the edge now keeps as tiles for apps' messages.

| Field | Set by | Notes |
| --- | --- | --- |
| owner, installed | Open Runtime | The app as the runtime knows it. An installed app is always marked, as today. |
| id | app | 32 bits. Posting an id again changes it in place; `withdraw id` removes it. `notify TEXT` is always a new one. |
| title, body | app | At most 48 and 240 characters, control characters removed. |
| from | app | Who wrote, for a message. A field, so the edge stops guessing it from the text. Shown for image apps only, as today. |
| urgency | app | `quiet` (kept, no message), `normal`, `urgent` (through quiet hours if the owner allows that app to). |
| open | app | Up to 128 bytes handed back to the app when its message is touched. Opaque to the system. |
| when | store | Its clock, not the app's. |
| restricted | Open Runtime | Posted by an app the runtime is treating as hidden (#330's `background_restricted`). |

Limits: 16 live per app, 64 in all; an app at its limit loses its own oldest, never another app's. One message may come out of the edge per app every five seconds; faster posts are kept and silent. A removed app's notifications go with it. A dismiss from the edge (thrown out for good, or touched) is told to the store, so the lock screen's count and Home's line follow.

Each post is answered with what to do about it: keep only, a message, a message with the tick, with sound. The edge carries it out; it already has the motor and `audio-out`. The answer folds in the owner's switch for the app, urgency, the rate limit, quiet hours and whether the app is in front.

### What apps call

- **`/dev/violet/notify`**, a new device with a binary record in `runtime/open/abi.rs`: post, withdraw. It raises `API_LEVEL` to 2 and is recorded in `abi.levels`; an app that needs it says `min-api: 2`, and one that can do without checks `api` and falls back to `notify TEXT`.
- **`notify TEXT`** is unchanged: a new notification, `normal`, no title.
- **A touch** opens the app and delivers the `open` bytes as an event on `/dev/violet/events`; a cold start gets them in its arguments.
- **`violet::top`** is unchanged for the phone's own applications. Its messages (`Say::note`) go through the store like everyone's; words, questions, timers and music stay the edge's alone.
- The `violet` crate gets `notify::post` and `notify::withdraw` in a minor release that names API level 2; the Python module gets the same two.

### The owner's controls

No prompt. Declared internet access became automatic with one switch in Settings; notifications follow that: an app's `notify` capability, or its use of `notify TEXT`, gives it a row in Settings › Notifications with a switch (on), sound (off for installed apps until turned on), and what the lock screen shows of it. Quiet hours are one setting for the phone.

### The lock screen

Three levels per app, the owner's choice, drawn by Display from a page the store writes:

1. **Count** (the default, today's behaviour).
2. **Name:** a row with the app's runtime-given name and how many.
3. **Content:** title and body.

The page holds only what the levels allow. Display never calls the store, so a stuck store cannot hold up the trusted UI. The edge stays away while locked.

**Restricted posts (#330).** When the runtime marks a post `restricted`, the store drops the app's title, body, `from` and `open` bytes before keeping anything and keeps a fixed line (`New activity`), whatever the app's level. One rule in `center.rs`, with a host test, replaces the rewrite in `device.rs`, and covers the line to the edge as well as the count.

**The session is visible.** While a locked background lease is active the runtime says so at the edge under a key of its own (`APP is connected in the background`, with Stop). Today the owner approves the session once and nothing afterwards shows that it is still running.

### The component

On AArch64 the store moves into a component of its own, the next free number (30 today), laid out as the network and file bridges are (`services/notifications/`: `center.rs`, `proto.rs`, `server.rs`, `process.rs`). The supervisor gives it one endpoint only the Open Runtime holds, a window both map, the page Display maps read-only, its thread and a small heap. No device, no Audio, no Power, no Radio. A fault restarts it alone and it loads its file again. The 32-bit Open Runtime keeps running `center.rs` in itself.

It keeps its notifications in one system file under `/data`, written through the runtime's file path. Since apps' files stay on the volume and Storage commits at the call, that is durable without a second mechanism, and it is sealed under the passcode with the rest of `/data`.

### Scheduled notifications

A post may carry a time. The store keeps it and asks the runtime to arm Power's alarm for the earliest, so a reminder fires with its app frozen or closed and no wake lock held for the wait. At most eight pending per app.

## Trust

- **Changes.** One copy instead of three, outside the Open Runtime's heap and the edge's, surviving a restart of either and a reboot. Quotas, the lock-screen levels and the restricted rule are in one small process with no device and no network. Display reads the lock screen's content from a page it maps itself rather than from words in `SCREEN_SYNC`. Who may show a sender's name is a rule of the store, not of the edge's drawing code.
- **Does not change.** Who posted is the Open Runtime's word, as it is for the file bridge's paths and the network bridge's slots. A compromised runtime can post as any app, mark nothing restricted, or post nothing. It cannot draw over the lock screen, and cannot put more on it than the owner's level for the app it names. The kept list is drawn by an application of the image, not by Display.
- Violet Shield's warning count stays its own number on the lock screen.

## Testing

Per [AGENTS.md](../AGENTS.md): host integration tests, no new QEMU suite, CI time unchanged.

- `tests/integration/scenarios/notifications.rs`, over the shipped `center.rs`, `server.rs`, `proto.rs` and Display: change and withdraw; an app at its limit loses only its own; the rate limit; a dismiss lowers the lock screen's count; each lock-screen level puts exactly its fields in the page; a restricted post keeps no app text; the store comes back after a fault and after a restart of the World; a removed app's notifications are gone; a scheduled post fires with its app frozen.
- The edge's own tests (`edge.rs`, run on the Mac) take records instead of `note` lines: the same messages come out, a tile's touch carries its `open` bytes.
- `tools/abi_snapshot.py` records level 2.
- QEMU: one assertion inside an existing boot of `targets/qemu/test_system.py`.

Nothing is board-specific.

## Milestones

1. **One store.** `center.rs` in the Open Runtime on both architectures replaces `Notes` and the `note` lines; the edge and Home read it; a dismiss reaches the lock screen's count; per-app limits; the restricted rule. No new call for apps, nothing the owner sees changes except that the count becomes true. This is the piece worth landing next to #330.
2. **API level 2.** `/dev/violet/notify`, the `open` bytes, `from`, the crate and the Python module.
3. **The component and the file.** Component 30 on AArch64, the store kept across restarts, Display's page and the lock-screen levels.
4. **The owner's controls.** Settings › Notifications, sound, quiet hours, the background-session word at the edge.
5. **Scheduled notifications.**

Later, each its own proposal: answers on other apps' notifications (reply, mark read), a listener capability for companions, a relay for push.

## What the revision changed

The first version was written before the top edge. Reconsidered against it:

- **The surface is settled.** The list is the edge's, not Home's and not Display's; the first version's question about that, its band dot and its lighting of the screen are gone. Alerts are carried out by the edge, not by the runtime.
- **The problem moved.** Nothing happening, and no way back from a notification, are solved by the edge. Three disagreeing copies and two classes of sender are new, and are now the first milestone.
- **No permission prompt.** Dropped for a switch in Settings, after declared internet access went the same way.
- **The ABI is versioned now.** The new device is an API level, with a fallback for apps that run on level 1.
- **The store is a file.** With `/data` on the volume and committed at the call, a sealed record of its own is no longer worth its extra capability.
- **#330** has not moved since December 22 and now conflicts with `main`; when it is rebased its rewrite will feed the edge's line as well as the count, which the restricted rule covers in one place.

## Open questions

1. **Does #330 wait for milestone 1?** Proposed: no. It has to be rebased over the edge either way; milestone 1 then moves its rule.
2. **May a restricted post keep its text for after unlock?** Proposed: no, as #330 has it.
3. **Is count-only still the right lock-screen default** once messaging works behind the lock, or should image apps default to *Name*?
4. **Should `notify TEXT` from an installed app make a sound by default?** Proposed: no; the tick only, as today.
5. **Do the phone's own words at the edge** (Listening, Copied, the volume) ever belong in the store? Proposed: no. They are states, not notifications, and nothing of them is kept today.
6. **Does the kept list need to outlive a reboot,** or only a restart of the edge and the runtime? The file costs little, but a reboot is also when stale messages are least wanted.
