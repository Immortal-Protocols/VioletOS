# Live sessions for apps

An installed app can hold a live voice conversation through the phone's Agent: the same engine
as Violet's own conversation (always-on microphone, recognition and turn detection on the Mac,
replies spoken clause by clause, barge-in, ducking), configured with the app's own prompt, tools
and history. The Agent keeps the microphone and speaker; the app supplies the persona and runs
the tools. On Codex or Claude Code the prompt, context and everything said go to that vendor; on
Inkling nothing leaves the Mac. There is no server of ours; the existing relay carries the link.

Trainer (github.com/nskpaun/violet-trainer) is the first user.

API level 2 (`AGENT_SESSION_VERSION` in [runtime/open/abi.rs](../runtime/open/abi.rs)).

## 1. App ↔ Agent (`/dev/violet/agent`)

Same connection as `Ask` and `Speak`: u32 LE length + JSON body, both ways. The first frame from
the app decides the kind: `{"session": {...}}` opens a live session and the connection then stays
open, with frames both ways until either side closes. Closing the connection ends the session.
Every later frame is a JSON object with `"t"` naming it.

An app needs `caps: llm mic` in its manifest, both granted. A session is started only while the
app is in front and the phone is unlocked. One session per phone: a `session` from another app
ends the first (its app gets `ended {reason:"replaced"}`); from the same app it replaces it.
Sessions do not count against the two `Ask`/`Speak` requests per app.

### Up (app → Agent)

| Frame | Fields | Meaning |
|---|---|---|
| `session` | `system` (string), `context` (array of strings, in order), `history` (array of `{who:"user"\|"coach", text}`), `tools` (array of `{name, description, parameters}`: JSON Schema object), `kickoff` (string: the instruction for the coach's first turn; the coach always speaks first), `voice` (optional: one of the four voice names), `turn` (optional `{holds:[words], backchannels:[words], merge:true}`), `persona` (string, a label), `resume` (optional bool: a rejoin after a drop) | Start. May be split: `session` with `"more":true` inside its object, then `{"t":"session_part", system?, context?, history?, tools?}` frames whose strings and arrays are appended, the last with `"more":false`. Each frame at most 60 KiB; the whole session at most 256 KiB. |
| `tool_result` | `id`, `output` (string), `reply` (bool, default true) | Answer to a `tool` frame. `reply:true`: the coach speaks next. `reply:false`: silent. Several results of one model turn produce one reply. |
| `nudge` | `text`, `reply` (default true), `key` (optional), `expires_ms` (default 60000), `urgent` (default false) | An app-started coach turn (timer finished, a touch action). Queued on the Mac: held while the user speaks, while a turn is being answered and while the coach is audible; a newer nudge with the same key replaces the older; dropped at expiry; never interrupts speech unless `urgent`. Never stored or shown as the user's words. |
| `cancel_nudge` | `key` | Drop a queued nudge. |
| `context` | `text` | A silent note, added before the next turn (muted, audio route, a stepper edit). |
| `instructions` | `system`, `tools`, `kickoff` (optional), `persona` | Handoff to another persona: swaps prompt and tools, keeps the conversation. With `kickoff` the new persona speaks first. |
| `mute` | `on` (bool) | Privacy mute of the microphone. |
| `interrupt` | — | Stop the coach now (a tap). |
| `end` | — | End the session. Nothing more goes to the model. |
| `heartbeat` | — | At least every 5 s. Nothing for 15 s ends the session (`ended {reason:"frozen"}`). |

### Down (Agent → app)

| Frame | Fields | Meaning |
|---|---|---|
| `ready` | `backend` (`codex`, `claude`, `inkling`, `scripted`), `voice` | The session is up; the coach's first turn follows. |
| `state` | `phase`: `connecting`, `listening`, `user`, `thinking`, `speaking`, `muted`, `lost`; `barge_in` (bool) | |
| `user` | `text`, `final` | The user's words (partial, then final). |
| `coach` | `text`, `final`, `heard` (bool) | What the coach says; with `final:true` the text as actually heard (cut where barged in). |
| `tool` | `id`, `name`, `arguments` (object) | A tool call for the app. Answer within 5 s (`handoff_agent` is exempt), else the Mac answers `The tool did not answer in time.` |
| `error` | `code`, `message` | `mic_denied`, `denied`, `unpaired`, `unreachable`, `no_live` (old companion, or Agent in On-phone mode), `busy`, `timeout`, `failed`, `too_large`, `invalid`, `not_front`, `in_call`. `failed` for one turn keeps the session up. |
| `ended` | `reason`: `end`, `replaced`, `lost`, `denied`, `error`, `frozen`, `user` | Last frame; the Agent then closes. |

A link loss reports `state {phase:"lost"}` and keeps the app connection; when the Mac returns
the Agent reopens the session itself (`resume:true`, the latest `session` and `instructions`,
history extended with the turns so far) and reports `ready` again.

What the Agent does ([app_session.rs](../apps/open/agent/src/app_session.rs)):

- A refused start gets `error {code}` and then `ended`: reason `denied` for `mic_denied` and
  `denied`, else `error`. The checks, in order: the grants (`consents NAME`: `mic` and `llm`
  must both be `allow`; a built-in app, which has no consent answers, passes), the app in front
  of an open phone (`not_front`), a phone call (`in_call`), a paired Mac (`unpaired`), its
  session up (`unreachable`), its `hello` with `live: true` (`no_live`). A system command the
  runtime does not know lets that check pass.
- A later frame over 60 KiB is skipped with `error too_large`; an unknown frame, or one with
  bad fields, gets `error invalid`. Neither ends the session.
- `frozen`: nothing from the app for 15 s, or two tool calls in a row it did not answer within
  6 s (`handoff_agent` does not count). A frozen app cannot answer, so the session ends.
- The app closing its connection ends the session (`live_end` to the Mac).
- Mute is the phone's: the Agent stops the microphone's uplink itself and sends `live_mute`
  (no `mic` record). A mute on the phone (the power key, the tile) reaches the app as
  `state {phase:"muted"}`, an unmute as `state {phase:"listening"}`.
- A phone call mutes the microphone, stops the coach and adds the note "The user is on a phone
  call; the microphone is off until it ends." After it the microphone opens again and the coach
  gets the nudge "The phone call is over. The user was away for N minutes." (key `phone_call`).
  During the call the app's nudges wait (a newer one with the same key replaces one; a
  `cancel_nudge` drops one) and go after that nudge with the time they have left, and the
  phone plays none of the coach's speech. A mute the user set is left as it is.
- Each start on the Mac has a new `id`, a rejoin too; records with an older `id` are dropped.
  A rejoin's `session` also carries the `context` notes sent since; its history drops its
  oldest turns and notes (whichever takes more room) if it would pass 256 KiB; the Agent keeps
  only as many of them as 256 KiB holds. `live_mute` follows when muted. Until the rejoin's
  `Resume` the microphone stays closed, also across a new secure session with the Mac.

### One conversation at a time

While an app's session has the call, Violet's own conversation and the Agent's voice verbs act
on that session and never start Violet's call:

| What | During an app session |
|---|---|
| Home's microphone, the top edge's call, a long press (`talk`) | Opens the session's app and unmutes. |
| A tap while the coach speaks (`barge`) | Stops the coach (`live_interrupt`) and unmutes. |
| The power key's short press, the tile's Mute (`mute`) | Toggles the mute. |
| The tile's End (`end`) | Ends the session: `ended {reason:"user"}`. |
| The Agent's own screen | Says the app is using the microphone; the orb opens the app. Typing to Violet still works; her answers wait on the Mac. |
| Holding the key to talk to Violet | Nothing. |
| Violet's own speech, transcripts and state | Held on the Mac; the phone shows none of them meanwhile. |

At the end Violet's state comes back: her call goes on, muted or not as it was, if it was up
before the session; otherwise the call ends. In On-phone mode, and when the Mac's voice is not
ready, the session ends with `no_live`; when the microphone is taken away, with `mic_denied`.

In Rust: `violet::agent::Session` (`start`, `poll`, `wait` (None on its timeout too), `recv`
(None only once the session is over), `tool_result`, `nudge`,
`cancel_nudge`, `context`, `instructions`, `mute`, `interrupt`, `end`; `Event`, `Phase`; a
heartbeat every 4 s), in [session.rs](../apps/lib/violet/src/session.rs).

## 2. Agent ↔ Mac (JSON records on the paired session)

Phone → Mac: `live_start {id, app, session}` (assembled; bulk queue), `live_tool_result {id,
call, output, reply}`, `live_nudge {id, text, reply, key, expires_ms, urgent}`,
`live_cancel_nudge {id, key}`, `live_context {id, text}`, `live_instructions {id, system, tools,
kickoff, persona}`, `live_mute {id, on}`, `live_interrupt {id}`, `live_end {id}`.

Mac → phone: `live_ready {id, backend, voice}`, `live_state {id, phase, barge_in}`,
`live_user {id, text, final}`, `live_coach {id, text, final, heard}`, `live_tool {id, call,
name, arguments}`, `live_error {id, code, message}`, `live_ended {id, reason}`. The Mac's `hello`
gains `live: true`; `live_available {enabled}` when that changes.

Audio is the Agent's ordinary voice call (microphone `0x22`/`0x23` up, speech `0x21`/`0x24` down,
`audio`/`audio_report`, `mic`/`voice_status` readiness). While an app session is live the voice
server routes the listener to the app session's conductor, not Violet's conversation.

## 3. Mac

- [AppSession.swift](../companion/mac/VioletAgent/AppSession.swift): one session per phone;
  sizes; tool-call ids and 5 s timers; `live` in `hello`; teardown on phone offline, voice-server
  restart, backend change and Mac sleep; a sleep assertion while live; the per-phone "Phone apps
  may ask this model" switch gates sessions too. Forwards to the voice server.
- Voice server commands (stdin JSON): `app_session_start {id, app, session}`,
  `app_session_tool_result`, `app_session_nudge`, `app_session_cancel_nudge`,
  `app_session_context`, `app_session_instructions`, `app_session_mute`,
  `app_session_interrupt`, `app_session_end` (fields as the `live_*` records). Events back:
  `app_session_ready`, `app_session_state`, `app_session_user`, `app_session_coach`,
  `app_session_tool`, `app_session_error`, `app_session_ended`.
  A command is `{"cmd": NAME, "id": N, ...}` and an event `{"ev": NAME, "id": N, ...}`, with the
  fields of the matching `live_*` record; `id` is the phone's integer for the session and `call`
  the voice server's string for a tool call. The Mac checks `live_start` (error `denied` when the
  switch is off, `no_live` when the voice server is not ready or the backend is Bro, Antigravity or
  `--no-speech`, `invalid` or `too_large`) and fills in defaults (`context`, `history`, `tools`
  empty, `resume` false, nudge `reply` true, `urgent` false, `expires_ms` 60000, at most 600000).
  Every session the Mac took or refused ends with exactly one `live_ended`, after a `live_error`
  when there is a cause. An `app_session_start` that gets no `app_session_ready` within 60 s ends
  with `timeout`. When the app misses the 5 s, the Mac sends the voice server
  `app_session_tool_result` with that sentence and `reply:true`, and drops the app's late answer.
  Teardown reasons: phone offline ends it silently (the phone resumes it); voice server stopped or
  backend changed: `error` (code `failed`); the switch turned off: `denied`; Mac sleep or quit:
  `lost` (code `unreachable`).
- [app_session.py](../companion/mac/voice/violet_voice/app_session.py): `AppSessionConductor`
  beside `VioletConductor`. While a session is live it owns `on_listen`; Violet's conversation
  resets, announcements and idle journal work are held. It writes to none of Violet's stores
  (journal, transcripts database, chat stores). It reuses `Listener`, `Speaker`, self-echo and
  the bridge client.
  - The session's own hold and backchannel lists (empty by default: every word reaches the
    coach); turn merging: speech committed before any reply audio was heard joins the previous
    text and the turn is resubmitted.
  - One reply per model turn; the nudge queue; after `reply:true` results the model is told
    "Reply to the user now based on the tool's output and the previous user message."
  - Backends: Codex (a `live-N` session, dynamic tools; handoff opens a new thread with the
    history replayed; `reply:false` drops what the model says after the tool), Claude Code (same
    rules, tools through the loopback MCP server), Inkling (action lines). When the bridge stops,
    or the provider's process behind `live-N` stops (`failure` with `stopped`), the running turn
    fails and a new `live-N` session takes the conversation so far.
  - A mute lets a coach that a barge-in ducked or paused go on: nothing stays paused while muted.
  - Speak what is buffered before a tool call; a thinking sound from 1 s into a tool call.
  - Session voice without changing Violet's saved voice.
  - A per-turn latency record (end of speech, commit, first text, first audio sent, and the names
    of the tools called, never their arguments or any words), in `PROFILE/app-sessions/latency.jsonl`.
  - The model tells the app's messages from the user's words: a nudge arrives as `[App event]
    TEXT`, the kickoff as `[Session start] TEXT`, a `context` note as `[Context] TEXT` before the
    next message. A `nudge` with `reply:false` is a silent note. A late tool answer goes with the
    next message. Calls get a second timeout of 10 s on the voice server, behind the Mac's 5 s.
  - While a session is live the listener's and speaker's own bus events (`partial`, `turn_end`,
    `assistant_say`, ...) stay in the voice server; a chat switch (`cmd: conversation`) waits
    for the end of the session.
  - Listening is stricter on the loudspeaker (start threshold 0.7, 300 ms kept before speech,
    800 ms of silence) when the phone reports its output through `audio_report` as
    `{"type":"route","output":"speaker"|"headphones"}` (the voice server's `cmd: client`).
  - `VIOLET_APP_SESSION_BACKEND=scripted` runs a scripted coach (`ready {backend:"scripted"}`;
    `VIOLET_APP_SESSION_SCRIPT` may name its steps), for tests and the emulator.
  - [tools/live_inject.py](../companion/mac/voice/tools/live_inject.py) feeds WAV files to a
    voice server as the phone's microphone in real time and prints each turn's latency, or runs
    typed conversations against a backend (local only).
- **Inkling action lines.** The coach speaks, then ends its turn with lines
  `>> TOOL {json arguments}`. The Mac cuts them from the speech, checks them against the tool's
  schema and forwards them as tool calls; a read tool's result starts a second model step.

## 4. Phone

- The Agent serves sessions off its main loop (the runtime ends a call whose Agent is silent for
  5 s).
- Power key during an app session ([runtime/open/lock.rs](../runtime/open/lock.rs)): short press
  toggles mute, double press turns the screen off and keeps the session, long press unchanged.
- An Agent wake lock held for a live session is exempt from the 30-minute screen-off bound
  ([services/power/policy.rs](../services/power/policy.rs)).
- The session's app keeps running with the screen off or behind another app, as if it held a
  sound open, even with only `llm mic` (runtime/open/lifecycle.rs `carries_session`).
- The top edge shows a session tile naming the app, with Mute and End.
- In On-phone mode a session is refused with `no_live`.
- A phone call mutes the microphone and holds the coach; the session stays up.

### Inside the phone: Agent ↔ runtime

- The Agent sets the ephemeral setting `agent.voice` to `app` while it carries an app session's
  call (a new route value beside `ptt | phone-live | live | text`), and `agent.session` to the
  app's name (`-` when none). Only `/apps/agent` may write either.
- The runtime answers the Agent's `front session` with `ok NAME locked|unlocked` (the app in
  front and whether the lock or a prompt covers it), so the Agent can refuse a session from an
  app that is not in front (`not_front`), and `front phone_call` with `ok yes|no`.
  `front phone_call` is always `ok no` for now: the phone makes no cellular voice calls yet.
  Both are answered while locked; bare `front` still answers only on an open phone.
- With `agent.voice` = `app` and the call on, the power key's short press writes
  `agent.cmd …:mute`, which the Agent takes as a toggle (the runtime's header shows the toggled
  state at once; the Agent's report, acknowledging the token, settles it). A double press blanks
  the screen and keeps the call, also under the lock and with the key's Violet shortcut off; a
  press with the screen off only wakes it, and a second press within the double-press window
  (280 ms after it comes up) blanks the screen again, never mutes; a long press asks Violet aside (`agent.cmd …:talk`, section 5) wherever the key calls Violet, and does nothing under the lock, on the press that woke the screen, or with the key's Violet shortcut off (where it blanks the screen). Lock or sleep never writes
  `…:end` for this route (only `ptt` and `phone-live` end with the screen).
- The runtime says the session tile itself, under the top-edge key `session`, while
  `agent.session` names an app and the call is on: `{"c":TITLE,"l":"Live"|"Muted","mu":bool,
  "s":"app:NAME","open":"/apps/NAME"}` (`violet::top::What::Call`). Its Mute (Unmute when muted)
  writes `…:mute` as the power key does, End writes `…:end`, and a touch opens the app. No app
  may say anything under `session`, and an app's own `top::live` item cannot be a call; the
  app's own timer stands beside the tile under its own name. Like any item that opens an app,
  the tile is not drawn while that app is in front.
- Setting `agent.session` to a name tells Power (`EXECUTE POWER POWER_LOCK|3<<4`, the Agent's
  pid in `arg`; `-` sends `4<<4`) that the Agent's wake lock carries a live session: it has no
  30-minute screen-off bound and may be taken again with the screen off (a rejoin). The
  ten-minute lapse still holds. The exemption ends with `-`, or when the Agent exits.
- While `agent.session` names an app, that app has a reason to run behind (lifecycle.rs
  `carries_session`): it is never frozen with the screen off, so its heartbeats and timers go on.
  The reason ends with `-`; when the Agent exits the runtime sets `agent.session` to `-` itself.

## 5. The Agent surface (purple)

A session can ask to be shown on the Agent's own screen instead of the app's:
`"surface": "agent"` in the `session` frame (SDK: `SessionConfig::surface = Surface::Agent`).
Same API level (2). The app still starts it from the front, unlocked; then:

- **The Agent comes to the front in purple** (Violet's own screen stays black: the colour
  says who is listening). The system draws everything on it and the app cannot draw there,
  so an app can never pass for Violet:
  - the app's title and icon (from `/apps/.home` and its sign), and "Open TITLE" to go to the app;
  - the orb, tinted for the phase (listening, user, thinking, speaking, muted, lost);
  - captions: the user's words (partial, then final) and the coach's, as heard;
  - what the app puts there with `show` (below);
  - Mute and End. End ends the session with `user`.
- **The app keeps running behind** (it carries the session, runtime/open/lifecycle.rs) and
  answers the tools as before; it may come to the front at any time (the user taps "Open
  TITLE" or opens it from Home) and show its own screen. The top-edge session tile, Home's mic
  button and the power key's talk bring back the purple screen, not the app.
- The Agent keeps the purple screen for the session's whole life, a rejoin included; at the
  end it goes back to where the user was (the app if it was in front, else stays on Home).

### `show` (app → Agent)

`{"t":"show","title","line","timer":{"label","end_ms","paused_ms"?},"keys":[{"id","label"}],"cards":[{"title","line"}]}`,
at most 4 KiB. Each replaces the last; an empty one clears it. The Agent cuts text to 80
characters (key labels to 16), keeps at most two keys (ids: letters, digits, `_`, `-`, at most
32) and three cards (newest first), and ignores `show` in an `app`-surface session. The timer
counts down to `end_ms` (UTC ms), or stands with `paused_ms` left; at zero it shows 0:00 until
the next `show` (the app's own timer decides what happens). SDK: `Session::show(&Show)`.

Down: `{"t":"key","id"}` when a key is tapped (SDK `Event::Key`). Keys go to the app even
while it is behind.

### Aside: ask Violet mid-session

The power key's long press (where it asks Violet; the runtime writes `agent.cmd …:aside`) or
holding the orb on the Agent's screen for half a second, during a session, puts the session on
hold, like call waiting. (`talk`, from Home's microphone or the top edge's call, only brings the
session's screen back: the Agent's for an agent-surface session, else the app.) The aside ends
when Violet's reply has been heard, on "Back to TITLE", or after 20 s with nothing from her:

- phone → Mac `{"t":"live_aside","id","on":true}`; the app gets `{"t":"aside","on":true}`
  (SDK `Event::Aside`). The coach's speech stops (what was heard is kept), the session's
  microphone path goes to Violet, the session's nudges wait, and the screen shows Violet's black
  orb inside the purple frame with "Violet" over it.
- Violet hears and answers as in her own push-to-talk call (her voice, her chat).
- At its end the phone sends `live_aside {on:false}`; the app gets `aside {on:false}`; the Mac
  gives the coach the context note "The user talked to Violet for N s." (the phone keeps the same
  note only for a rejoin) and the session goes on. A mute set before stays. During the aside the
  Mac reports the session as `muted`; the phone shows neither that nor passes it on. The call's
  microphone keeps streaming (no `mic` records for an aside).
- Mac: `app_session_aside {on}` to the voice server: while on, the app session's listening and
  speaking are held (its turn cut as for a barge, nudges held) and Violet's conductor takes the
  listener for one push-to-talk exchange; off gives the listener back to the session.

### Inside the phone

- The Agent sets `agent.surface agent|app` (ephemeral, only `/apps/agent` writes it) with
  `agent.session`, and `app` at the end. While it is `agent`, the runtime's session tile opens
  `/apps/agent` (not the app) and shows the app's title over a purple sign.
