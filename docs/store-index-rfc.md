# RFC: A signed Store index, with publisher identity and approval in the installer

**Status:** Proposed. Nothing here is implemented. Three assumptions are untested; see [Open questions](#open-questions).  
**Replaces the enforcement half of:** #460 and #461. **Compatible with:** #455 and #459, which can merge first as stopgaps.  
**Targets:** both supported boards and QEMU. No board-specific code.

## Motivation

The Store's catalogue is a live, unauthenticated GitHub search
(`topic:violetos`, first 100 by stars, [github.rs](../apps/open/store/src/github.rs)),
merged with a hard-coded `KNOWN` table in
[catalogue.rs](../apps/open/store/src/catalogue.rs). Four open pull requests
each patch a symptom of that design:

| PR | Symptom | Cause |
|---|---|---|
| #455 | A listing said "uses nothing" for an app that declares the microphone | The manifest lives inside the artifact, so the Store knows permissions only after downloading it |
| #459 | Search missed an app already in the Store | Search covers only what one GitHub query returned, capped at 100 |
| #460 | Two publishers both became `pixelstudio` | The package ID is a 12-character slug of the repository name, and it is also `/apps/NAME`, the `/data` namespace and the consent key |
| #461 | Permissions can grow between releases unnoticed | Nothing compares a new release's manifest with the installed one before install |

Two further gaps sit under all four:

- **Identity and approval live in the Store app.** Receipts are in the Store's
  own `/data` and the approval sheet is drawn by the Store. The Agent and USB
  `bundle-push` install paths bypass both.
- **There is no revocation.** Trust is TLS plus GitHub's published SHA-256
  asset digest. A release found to be harmful cannot be withdrawn from phones.

## Design goals

- Permissions, publisher and review status are known **before** any download.
- One install name per repository, the same on every phone, never shared.
- The installer, not the Store app, decides whether a replacement is the same
  publisher and whether the user must approve grown permissions.
- Discovery stays open: any repository with the topic is listed. Each release
  is marked **Reviewed** or **Not reviewed**.
- A harmful release can be refused on every phone.
- No cost and no server: GitHub Actions and GitHub Pages on this public repository.
- Apps keep downloading from each publisher's own GitHub release.

## Architecture

```text
 publisher repos            this repository                     phone
 (unchanged)                                                    
 ┌──────────────┐  list   ┌──────────────────────┐  deploy   ┌─────────────────────┐
 │ topic:violetos│◄────────│ Publish Pages site   │──────────►│ Pages: store-index  │
 │ GitHub release│  ranged │  (scheduled workflow)│           │  + signature        │
 └──────┬───────┘  read   │  tools/store_index.py│           └──────────┬──────────┘
        │                  └──────────▲───────────┘                      │ fetch, verify
        │                             │ reads                            ▼
        │                  ┌──────────┴───────────┐           ┌─────────────────────┐
        │                  │ store/names.json      │           │ Store app            │
        │                  │ store/verdicts.json   │           │  search, show marks  │
        │                  │  + offline signature  │           └──────────┬──────────┘
        │                  └──────────────────────┘                      │ install request
        │        app bytes, straight from the publisher                  ▼
        └────────────────────────────────────────────────────►┌─────────────────────┐
                                                               │ Open Runtime installer│
                                                               │  identity, diff, ask  │
                                                               └─────────────────────┘
```

The index describes apps; it never carries them.

### 1. Installer: identity and approval (independent of the index)

This part ships first and stands alone. It lives in the Open Runtime
([device.rs](../runtime/open/device.rs) `sys_install_app`,
[appstore.rs](../runtime/open/appstore.rs)).

- **Record the publisher for every install.** `Provenance`
  ([credential_release.rs](../runtime/open/credential_release.rs)) already holds
  GitHub's numeric publisher and repository IDs, but only protected releases
  from the image Store set it. Store it for every install path, next to
  `Entry::manifest`. Installs with no GitHub origin (USB `bundle-push`, Agent
  directory installs) record an explicit local origin.
- **Refuse a replacement from a different origin.** An install over an existing
  `/apps/NAME` succeeds only if the recorded owner and repository IDs match.
  Logins are not compared: they can be renamed and re-registered. A local
  developer install may replace a local install; replacing a Store install with
  a local one, or the reverse, requires removing the app first.
- **Ask when permissions grow.** Compare the new artifact's real manifest with
  the stored `Entry::manifest`. If `caps:` gains an entry, prompt on the
  `VIOLET SYSTEM` band, naming what is new. The Store's own sheet becomes a
  preview; the installer's prompt is the one that counts.
- **Existing installs** have no recorded origin. The first update binds the
  origin it arrives from, after a one-time prompt.

Sentinel's first-use consent is unchanged.

### 2. The index file

One JSON file plus a detached Ed25519 signature, served from Pages:

```json
{ "schema_version": 1, "sequence": 412, "generated_at": "…", "expires": "…",
  "apps": [{ "repo_id": 1234567, "owner_id": 7654, "owner": "alice", "repo": "notes",
             "name": "notes", "title": "Notes", "description": "…",
             "releases": [{ "tag": "v1.2.0", "asset": "notes.bundle", "url": "…",
                            "size": 482133, "sha256": "…", "caps": ["net"], "why": "…" }] }],
  "verdicts": { "…": "embedded copy of store/verdicts.json and its signature" } }
```

The values above are illustrative. The exact format is part of step 2.

- `sequence` only increases; the phone refuses an older file than the one it holds.
- `expires` bounds how long a withheld update goes unnoticed. Past it, the
  Store still browses its copy and says the catalogue is out of date.
- `name` is the install name, assigned once per `repo_id`.
- The index lists only the latest few releases per app.

### 3. Names

`store/names.json` maps `repo_id` to install name. The indexer proposes a name
for a new repository (today's `derive_pkg_id` rule, then a numeric suffix on
collision) and never reassigns one. Names already in `KNOWN` are seeded for
their current repositories. Disputes are settled by pull request. The file is
read by the indexer only; the phone trusts the name in the signed index.

How an assigned name is persisted is open: see [Open questions](#open-questions).

### 4. Verdicts: Reviewed and revoked

`store/verdicts.json` is maintained by hand and signed offline:

```json
{ "sequence": 9,
  "reviewed": [{ "repo_id": 1234567, "sha256": "…", "date": "…" }],
  "revoked":  [{ "sha256": "…", "reason": "…" }, { "repo_id": 999, "reason": "…" }] }
```

- A verdict names one release file by SHA-256. A new release starts as
  **Not reviewed**. A release with no verdict is **Not reviewed**.
- The label is **Reviewed**, not "safe": it records that a maintainer looked,
  not a guarantee.
- The mark informs and never blocks. Only `revoked` blocks: the installer
  refuses a revoked hash or repository, and the Store flags an installed app
  that has since been revoked.
- What a review consists of is a maintainer decision, recorded in this file's
  companion README before the first verdict is signed.

### 5. Two keys

| | Index key | Verdict key |
|---|---|---|
| Signs | the index, on every run | `verdicts.json`, by hand |
| Lives | a GitHub Actions environment secret | offline, on a maintainer's machine |
| If stolen | a fake app can be listed, only as Not reviewed | apps can be blocked, or a listed release marked Reviewed |
| Cannot | replace an installed app (installer checks origin), undo a revocation | list anything |

Both public keys are compiled into the OS image. Replacing either means an OS
update. Verification uses `ring`, already a dependency of
[apps/lib/violet](../apps/lib/violet/Cargo.toml); the installer needs the
verdict key too, to check `revoked` itself.

### 6. The indexer

`tools/store_index.py`, with `tools/test_store_index.py` in `make test-unit`,
following [tools/missions_index.py](../tools/missions_index.py).

1. Fetch the previous index from Pages and verify it. It is the cache.
2. List repositories with the topic, paginated.
3. For each release asset not already indexed with the same digest, read only
   the manifest: the VMF1 trailer of a single program, or the VBDL1 metadata
   prefix of a bundle. Ranged requests; never the whole artifact.
4. Take the SHA-256 from GitHub's published asset digest. Skip assets without one.
5. Look up or assign the name. Validate `caps:` against the runtime's known set.
6. Embed the signed verdicts, bump `sequence`, sign.

A failed run leaves the last deployment in place.

### 7. Hosting: this repository's Pages site

The Missions index already publishes to
`immortal-protocols.github.io/VioletOS/` ([missions-pages.md](missions-pages.md)).
**A Pages deployment replaces the whole site**, so the Store index cannot be a
second, independent deployer. One workflow must build one artifact holding
`missions.json`, `store-index.json` and its signature. `missions-index.yml`
becomes that workflow (or is renamed), keeping its `concurrency: github-pages`
group and its explicit opt-in variable. A failed Store build must not drop
`missions.json` from the artifact, and the reverse.

**Tradeoff of using this repository instead of a separate one:** everyone who
can merge to `main` here can change the workflow that signs. Mitigations:

- The index key is a secret of an environment restricted to the default
  branch, as `github-pages` already is. A pull request, including one from a
  fork, cannot read it.
- The signing job checks out only the indexer and its inputs and runs no
  third-party action after the secret is exposed.
- The verdict key is never in CI, so a compromise here cannot mark anything
  Reviewed or lift a revocation.

A separate index repository would give a shorter write list at the cost of a
second repository and a second Pages site. This RFC chooses the same repository.

### 8. Store app

- Fetch the index with a conditional request; verify signature, `sequence` and
  `expires`; keep the last good copy. A bad file never replaces a good one.
- Search locally over name, title, publisher, repository and description. No
  100-repository cap and no GitHub search rate limit on phones.
- Show permissions and Reviewed / Not reviewed on every listing, and what a
  release adds over the installed one.
- Pass the index's `repo_id`, `owner_id`, `name` and `sha256` to the installer
  with the download.
- **Add by repository URL** remains for apps not in the index. Those listings
  say permission details are unavailable (the wording from #455) and are
  Not reviewed. The installer rules in section 1 apply to them identically.
- Retire the live search and the `KNOWN` table once the index is deployed.

## How this resolves the four pull requests

| PR | Resolved by | Disposition |
|---|---|---|
| #455 | Index carries each release's permissions; "unavailable" remains for URL-added apps | Merge now |
| #459 | Local search over the whole index | Merge now as a stopgap; superseded by step 3 |
| #460 | Names assigned per `repo_id` (listing); installer origin check (overwrite) | Rework onto step 1: numeric IDs, enforced in the installer |
| #461 | Per-release `caps` (preview); installer manifest diff and system prompt (enforcement) | Rework onto step 1; the UI becomes the preview |

These dispositions come from the pull request descriptions and one file of
#461, not a line-by-line review. #460 and #461 are from a contributor's fork.

## Failure behaviour

| What breaks | What a phone does | Fix |
|---|---|---|
| GitHub unreachable | Browses and searches its last copy; downloads wait | None needed |
| Indexer stops | Keeps listing, warns after `expires` | Fix the job |
| A harmful release is listed | Refuses it after the next fetch of verdicts | One signed entry |
| Two repositories want one name | First keeps it; second gets another | Pull request |
| Index key stolen | Could be shown fake Not-reviewed listings; installed apps stay protected | OS update with a new key |
| Verdict key stolen | Could see false Reviewed marks or false blocks | OS update with a new key |

## Rollout

0. **Confirm** the three open questions below. About a day.
1. **Installer** (section 1). Independent of everything else. Host integration tests.
2. **Indexer** (sections 2 to 7): format, tool, tests, combined Pages workflow,
   both keys, seeded names. Deploy behind the existing opt-in variable and
   inspect the artifact before any client reads it.
3. **Store** (section 8), then retire the live search.

Each step is its own pull request.

## Testing

Per [AGENTS.md](../AGENTS.md): no new QEMU suites, no new CI jobs.

- Installer rules: host integration tests in [tests/integration](../tests/integration/README.md):
  same origin replaces; different origin refused; grown `caps:` prompts;
  unchanged `caps:` does not; revoked hash refused; local and Store origins
  do not replace each other.
- Index parsing and verification: unit tests in the `violet` crate with fixed
  test vectors: bad signature, older `sequence`, expired, unknown schema.
- Indexer: `tools/test_store_index.py` against recorded fixtures, no network.
- On a handset: one install, one update with grown permissions, one refused
  cross-publisher replacement, on each board.

## Open questions

1. **Ranged reads of release assets.** Does GitHub's release download host
   honour `Range` after its redirect? Untested: the session that wrote this
   RFC had no access to a repository with releases. If not, the indexer
   downloads whole assets (up to 512 MiB for bundles) and needs a size cap.
2. **Indexer state without commits.** Pages deployment commits nothing, so a
   newly assigned name must persist some other way: the indexer opens a pull
   request, or commits `store/names.json` directly (which the Missions
   workflow deliberately avoids), or names are derived deterministically and
   only disputes are recorded. Needs a decision.
3. **Scheduled workflows pause after 60 days without repository activity.**
   Not a concern while this repository is active; recorded for completeness.
4. **What "Reviewed" requires**, and who holds the verdict key.
5. **Schedule.** Hourly is proposed; Missions runs daily plus on events.
6. **Pages limits.** The soft bandwidth limit is quoted from memory as
   100 GB a month and should be checked against current GitHub documentation.

## What needs a maintainer's hands

An agent can write the code and tests. These need a person, or an agent
running on a maintainer's machine with their GitHub and a handset:

- Generating both key pairs and keeping the verdict key offline.
- Adding the index key as an environment secret and confirming the
  environment's branch restriction.
- Confirming nothing else publishes to this repository's Pages site.
- Handset checks on both boards.
- Telling the author of #460 and #461 how their work lands.

## Background

The alternatives considered (hardening the live search in place, and a hosted
registry service) and the tradeoffs between them were reviewed with the
maintainer before this RFC. The current release format is in
[store-releases.md](store-releases.md).
