# One Violet conversation across Mac and VioletOS

Design brief for the next development cycle. This document records product decisions and proposes an implementation. It does not change the current release.

## What people should experience

Start a game by voice on the phone, continue by typing on the Mac, switch from Inkling to ChatGPT and ask an unrelated question while the game builds. Later, “change yesterday’s game” should reopen the right project. If two projects fit, ask which one. Show the actual answering model on both devices and the builder on its task. A change of model keeps the same conversation.

One conversation has three kinds of records. **History** keeps the original typed messages and voice transcripts until deleted. **Memory** holds useful preferences, corrections and decisions. **Tasks** hold detailed progress, files, results and errors. Show brief task updates in conversation and let people open the details. Keep build logs out of everyday model context.

## Responsibility by platform

| Area | Violet Mac | VioletOS |
|---|---|---|
| Conversation | Store the owner's history, assign message order and reconcile phone sends with Mac sends. | Show the same timeline and pending sends. Fetch recent pages first, then older messages on demand. |
| Models | Resolve the actual provider for text and voice, check availability and report changes. | Display the selected and actual provider. Reflect switches from either device and explain unavailable routes. |
| Memory | Generate, index and retrieve memories locally. Apply corrections and deletions to derived data. | Show the same memories and propagate deletions if the proposed Settings view ships. |
| Tasks | Run builds and research separately, record the initiating device, project, revision and result. | Show progress and allow reopening details. Distinguish Preview, ready to install, installed and failed. |
| Installation | Retain the app auto-install setting. Preview OS edits and identify the exact image and target for confirmation. | Check the target and revision, enforce confirmation for OS edits, report installed revision and refresh the app list. |

## First build — Mac and paired Violet

One conversation supports Inkling, ChatGPT, Claude and Antigravity. Exclude Bro for now. Keep its configuration for a possible separate chat later.

The Mac owns history, memory, project references and message order. A phone keeps a recent cache and pending sends for its pairing. Direct ChatGPT, independent phone history and merging offline changes from two stores are a separate project. The text trial at 57546bd7 is a reference for that project.

Start with an empty timeline. Do not import or archive old chats. Keep existing project files, saves, attachments used by projects and install settings. Avoid deleting directories by chat ID because tasks can still reference them. Keep the tested release available for rollback.

Use stable message, project and task IDs independent of provider, connection and device. The Mac records each send before acknowledging it. Reuse the ID on retry and reconcile a partial voice transcript with its final message. Deduplicate before dispatching a build or install. Keep pending work bound to its original owner, provider, project, revision and target phone. A model switch affects future requests.

Use the paired Agent protocol. Agree on fixtures for sends, acknowledgments, ordering, provider changes, deletions and task updates. After reconnect, replay changes since the last acknowledged revision. Apply deletions before displaying stale content. Keep the cache scoped to the pairing. Unpairing clears the paired copy and leaves Mac history intact. Never transfer pending requests to another owner.

## General, projects and tasks

- General holds loose files, including copies shared by the owner. No separate Shared folder or General chat. Ordinary questions do not create tasks.
- A project is a lasting collection of files and revisions for one app, game or VioletOS. Resolve references by stable project ID across providers. Copy a selected General asset into its destination project. Ask when the destination is ambiguous.
- A task is one job, such as a build or install. Reference the project and revision, show status in the timeline using the existing cards. Keep Missions separate. Keep the initiating provider and target fixed while the user continues chatting. Distinguish ready in Preview from installed on a named phone.
- Test using a shared photo in Christmas Radio, switching models during the build and installing the intended revision. Verify the original photo and unrelated project are unchanged. Repeat with two possible targets and verify Violet asks.
- These routing choices do not grant additional file or network permissions.

## Work split

After the fixtures agree, work in parallel on Mac storage and search, phone rendering and retries, voice and task routing, and automated tests. Join changes on a separate branch. Verify with the signed Mac app alone and then with a paired phone.

## Context and memory

Start with local search on the Mac. Keep recent turns, relevant facts and active tasks within the selected model’s budget. Fetch original messages for exact details. Keep build logs in task details. Show the actual answering provider. Preserve existing sharing and permission boundaries. Never silently switch from local to cloud.

For a later memory pass, after five idle minutes, let Inkling process a small batch of new text. Save progress after each batch. Stop starting batches when activity resumes. The reviewed Inkling adapter handles one request at a time. A user may wait for the current batch. Measure delays and busy errors on voice and typed chat. Defer preemption. A failed batch must leave the original conversation intact.

A correction supersedes a stale fact. Deleting a memory must prevent it from immediately reappearing from the same source. Deleting history invalidates affected summaries, indexes and cached context. Explain what deleting a memory does to the original chat. Start with viewing and deleting generated memories in Settings if feasible. Manual editing can wait.

## Separate proposals retained for later review

- Review broader workspace permissions, recoverable trash and snapshots before substantial changes separately.
- Web access and search for local and cloud assistants. Keep generated scripts isolated from unrelated files and credentials. Review dependency downloads and outbound requests separately. Keep web search separate from builder tools.
- Preview and confirmation tied to an exact OS image and phone. Retiring automatic system installs would change policy and is outside this chat change.
- Consider semantic search only if local text search misses useful results. Defer browser automation, plugins, general Mac control and a global offline switch.

## Verification

| Scenario | Evidence of success |
|---|---|
| Switch devices, voice, text and providers during a build | One ordered timeline, correct provider labels, a responsive conversation, one task and the correct phone. |
| Reconnect, retry and restart during a pending send or install | No duplicate work, missing turns or false success. Preview inventory matches the phone after sync. |
| Recall an old decision, correct it, then delete it | Exact original available before deletion, correction wins, deleted data stays absent after restart and reconnect. |
| Later, return during memory processing | Record actual reply delay, busy failures and whether queued text or speech survives. |
| Build, play, modify, install, update and restore a game | Correct revision and saved state on the phone. Verify app auto-install both on and off. |
| Modify the OS in Preview | Verify the requested change and preserve existing installation rules. |
| Try synthetic unrelated files and credentials from a build | Project builds and approved downloads work. Other workspaces and credentials remain inaccessible to generated code. |

## Where to start in the source

Integrated baseline f47afc7c. The phone uses chat.rs and currently caches 12 recent lines. Verify actual paired messages before relying on any newer Mac-only protocol.

- Mac conversation and routing under companion/mac/VioletAgent — UnifiedChatStore.swift, MacChat.swift, MacLocalChat.swift, PhoneChats.swift, ModelSelection.swift and VoiceChat.swift.
- Mac execution and access — ChatLock.swift, Codex.swift, LocalInklingBuilder.swift, AgentModel.swift and Emulator.swift.
- VioletOS under apps/open/agent/src — chat.rs, chat_adversarial.rs, models.rs, voice.rs, main.rs, and builds.rs. Settings lives in apps/open/settings/src/faceplate.rs.
- Reusable checks — companion/mac/Tests, tests/integration and tools/ui_eval/run_mac_release_usage_acceptance.py on the Mac candidate.
