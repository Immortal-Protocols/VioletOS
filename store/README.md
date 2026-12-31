# Store publication and recovery

The production public keys are pinned in this directory. Files under
`tests/` contain synthetic examples only. Use OpenSSL 3 or later.

## Review and custody

**Reviewed requires the [Violet Docker build](../docs/store-releases.md#store-verification).**
Resolve the release `builder_sha256` with
`python3 tools/store_build.py resolve FINGERPRINT`, check out that allowlisted
VioletOS revision and run `python3 tools/store_build.py verify OWNER/REPO TAG`
yourself. Match its numeric owner and repository, commit and digest to the
source and exact download you reviewed. Inspect the app’s Cargo.lock and
dependency changes, including any build scripts and procedural macros in
registry crates. Include the successful output and trusted VioletOS revision
in the verdict PR. Only after completing the other checks below, copy the
output into `reviewed` with the review date. The payload tool requires the
matching `docker` evidence as documentation. It cannot authenticate that
evidence, so the signer must check it independently. Revocations need no
build.

The accepted builder revisions live in [`builders.json`](builders.json) on
`main`. Each row is a full commit and the fingerprint produced by that
revision’s own builder code. The review workflow never reads this file from
a pull request or from an app repository. Unknown fingerprints are rejected.
A listed commit must be an ancestor of reviewed `main`. To accept another
revision after it is on `main`, check it out, run
`python3 tools/store_build.py fingerprint`, add the commit and fingerprint,
and land that change through a reviewed `main` pull request. The workflow
then rebuilds matching releases with that revision’s tooling and still
requires byte-identical output.

The initial signed set is empty. A maintainer must check the source,
the exact release binary and its SHA-256, its permissions and its observed
behavior before assigning Reviewed. Document the reviewer, date, numeric
repository ID, digest, findings and supporting evidence in the verdict PR.
Each new digest needs its own review. Reviewed is no guarantee of safety.

## Optional automated review grants

This path is **off by default**. The owner's offline VVT1 decisions, blocks
and runtime enforcement stay unchanged. Older clients ignore the new optional
catalogue field. Updated clients check both signatures before displaying or
ranking a delegated review. Ship both clients before activation.

The designated GitHub App can propose one exact pass by commenting on an
open VioletOS pull request. Install it only on VioletOS. GitHub requires Issues write and
metadata read for this configuration. Issues write also allows editing
and closing issues. Do not grant contents, workflow or admin access.
Treat any bot that can use the same app credentials as a trusted reviewer.
Never give a bot any Store signing key.

The comment starts with `/violet-reviewed ` followed by one JSON object.
See the synthetic example in `tools/test_store_review.py`. The reviewer's
decision must be `pass`. Include the numeric repository, owner, release
and asset IDs, repository slug, tag, full commit, builder fingerprint, ELF
digest and public findings on source, dependencies, permissions and observed
behavior. The reviewer is trusted for the qualitative findings. Automation
can check their presence but cannot prove that a smoke test happened.
Keep incomplete, sensitive or failing reviews private. Do not submit them.

Only a new comment from the configured numeric bot identity can start the
review jobs. They read the event as data and never fetch PR code. A fresh
GitHub-hosted ARM64 job independently resolves the release builder
fingerprint through `store/builders.json`, checks out that allowlisted
VioletOS revision and runs its verifier without deployment or signing
credentials. A different job checks release identity again, verifies the
latest signed Pages snapshot, rejects blocks and duplicates, then signs the
existing approvals plus the one new row.
The Pages job verifies the signed set, confirms the new download is still
listed, and publishes through the regular combined site. A failure leaves
the previous site in place. Inspect the job and published digest before
retrying. Submit a fresh comment if the original is older than an hour.

### Owner setup and recovery

1. Keep `STORE_DELEGATION_ENABLED` unset during testing. Validate the
   bot identity and `store/builders.json` allowlist on a trusted branch. Use
   `python3 tools/test_store_review.py` and `python3 tools/test_store_build.py`
   for offline synthetic checks.
2. Provision a distinct Ed25519 key in a main-only `store-review`
   environment as `STORE_REVIEW_KEY` (PEM). Protect main, the environment,
   the workflow and all signing code. The Pages key must remain separate.
3. Generate the certificate bytes on a trusted checkout with
   `python3 tools/store_review.py authority-payload --public-key HEX`.
   Redirect the binary output to a file. Confirm its 68 bytes are ASCII
   VDA1, SHA-256 of the current signed VVT1 body and the 32-byte review
   public key. The owner signs those bytes with the offline P-256 key
   using SHA-256. Commit only `store/review-authority.json` with hex
   fields `key` and `certificate` (DER). Enable the repository variable
   `STORE_DELEGATION_ENABLED=true` only after checking the setup.
4. The optional `delegated` object carries those two fields, `reviews`
   and an Ed25519 `signature`. Sign ASCII VRA1, the same VVT1 hash and
   1–512 unique lexicographically sorted 40-byte rows (little-endian u64
   repo ID plus digest). The outer catalogue also authenticates discovery
   tags. Preserve the last verified combined site for recovery.
5. Disable the variable to suspend additions. To invalidate a delegation,
   publish a higher signed offline sequence. **Every change to the offline
   body ends the entire delegation.** Before a planned change, carry the
   grants worth retaining into the offline review set with their evidence
   or arrange fresh authorization. Emergency blocks always take precedence.
   An offline client learns of a change only on refresh. Never reset a
   sequence or sign away an existing block.

## Discovery order

The phone Store and Mac Apps and Games put listings with a compatible
**Reviewed** primary offer first. Within each group the normal relevance,
popularity and curated order apply. Where recency matters, use the primary
release’s publication date. If a developer publishes unreviewed v3 after
Reviewed v2, Get and the ranking date stay on v2. When v3 earns review,
Get moves to v3. The badge always requires the signed repository and exact
digest. Revocation takes precedence.

The Mac uses the signed GitHub asset ID, filename, URL, size and digest.
A changed upload or expired snapshot requires a refresh. Preview checks the
download hash again before installing it. An update preference affects the
installed copy’s update offers independently of discovery order.

## Release gates

1. The project owner holds the P-256 verdict key in a local Keychain,
   outside CI. Sign verdicts manually. Keep the key non-exportable.
   If lost or compromised, suspend signing and ship a replacement public
   pin through an OS update. Preserve prior blocks and sequence history.
2. Check `verdicts.json` by hand and
   increment its independent sequence for any change. A reviewed entry
   has a numeric repo_id, a lowercase SHA-256 and a date. A block has a
   reason and either a repo_id or a SHA-256. Blocks accumulate permanently.
   Run `python3 tools/store_index.py verdict-payload PATH` on the reviewed
   revision. Sign those exact bytes with ECDSA P-256 and SHA-256, committing
   the DER signature as hex in `verdicts.sig`. Date and reason are public
   review notes in git. Only decisions are included in the signature.
3. The two image pins are hex, a 32-byte Ed25519 public key in `index.pub`
   and an uncompressed 65-byte P-256 point in `verdict.pub`. The CI key is
   the Ed25519 PEM in the main-only github-pages environment secret
   STORE_INDEX_KEY. Only the signing step receives it. Never put the
   offline key in GitHub. Coordinate pin changes with OS delivery.
4. Rehearse a combined artifact before enabling clients. The single
   Missions workflow runs from main. Keep MISSIONS_OWNS_PAGES=true.
   STORE_INDEX_ENABLED=true enables the publication paths below.
   Stage the pins, signed decisions, environment and first
   manual run together. A manual dispatch defaults to inspection only.
   Use bootstrap only on the first run, when the index returns 404. Check
   missions.json, store-index.json and store-index.json.sig before a
   separately authorized deployment. After bootstrap, never reset a lost
   index to sequence 1. Restore the last verified combined artifact first.
   Once pinned, disabling publication fails the build to avoid erasing
   Store data. A failed build leaves the prior site intact.

## One Pages deployment, independent refreshes

Every deployment contains all three files. Full discovery stays hourly.
Between full scans, GitHub Actions checks for recent public releases in
batches. Developers need only publish on GitHub. There is no public
indexing endpoint, shared developer secret or per-app workflow.

| Trigger | Missions | Store |
| --- | --- | --- |
| Qualifying issue event | Refresh all mission statuses | Copy verified JSON and signature byte for byte, without a signing key |
| Five-minute checks between hourly scans | Reuse published statuses only when publishing | Verify changed repositories only and skip empty batches |
| Successful delegated review | Validate and reuse published statuses | Full discovery with the new grant |
| Hourly schedule except 04:23 UTC | Validate and reuse published statuses | Discover releases and sign |
| Daily 04:23 UTC or manual dispatch | Refresh all mission statuses | Discover releases and sign |
| Changes to verdicts.json or verdicts.sig on main | Validate and reuse published statuses | Verify offline decisions, advance the index sequence and sign without renewing the release snapshot |

### Recent release checks

The target is a check every five minutes. Minute 23 is the hourly full scan.
[GitHub schedules](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule)
can be delayed or skipped. The [Pages queue](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#concurrency)
keeps checks from replacing pending verdict or Missions work.

- Each extra check runs one GraphQL search of the 100 most recently
  updated public topic repositories. That adds 11 queries per hour on
  schedule. It checks the first 16 assets of each latest stable release
  published within the last 15 minutes. Empty results cost no Pages reads.
- Candidates prompt a read of the signed pair. Previously listed release
  IDs need no REST calls. Each remaining repository normally needs two
  REST requests for current metadata and releases, plus asset range reads.
  A batch attempts at most six repositories, two per numeric owner and
  one per repository. It permits at most six REST requests and 32 range
  reads per repository and starts no further requests after two minutes
  of repository work. These bounds exclude redirects.
- Numeric IDs are hints. Require current public visibility, topic, a
  matching owner, and an eligible asset from the hinted release. Apply
  the full publisher's policy and compatibility checks. Reuse unchanged
  rows, daily samples, name reservations, verdicts and delegated reviews.
  Advance the sequence and generation time once per changed batch while
  keeping the original expiry. Without a change there is no signing,
  artifact upload or deployment.
- Hourly discovery handles missed checks, transfers, removals, releases
  without the Latest designation, replaced uploads and overflow. Keep
  release tags and assets stable and publish a new release for changes.

For a manual check use **Publish Missions and Store** on main with
**check_releases** and **inspect_only** selected. Inspect the log for
candidate and update counts. An idle run produces no artifact. To return
to hourly discovery alone, set the repository variable
`STORE_RELEASE_CHECKS` to `false`. This leaves the other triggers intact.

### Recovery

Reuse reads the public Pages files without GitHub credentials. A mismatched
signature, expired Store snapshot, stale verdict set on an issue event or
invalid Missions envelope stops publication. A verdict-only update preserves
the original generation and expiry times. If a new review refers to a release
outside the current snapshot, the next discovery includes it. For a failed
refresh, inspect a full manual build before deploying a replacement. Keep the
last verified pair for recovery and do not bootstrap over an existing site.

## Wire format and trust

The detached 64-byte Ed25519 signature covers the exact UTF-8 JSON bytes,
including the trailing newline. Schema 1 uses a positive increasing sequence,
generated_at and expires in Unix seconds (48 hours), apps, names, and an
embedded verdicts object with hex body and signature. The test catalogue is
a complete example. Names are seeded by numeric repository ID and extended
from the previous signed file, including absent repositories. Collisions
receive numeric suffixes. A proposed reservation in names.json must agree
with every prior assignment. Preserve that map during disaster recovery.

The offline body starts with VVT1, u64 sequence, u16 reviewed count, u16
blocked count, all little endian. Each group is sorted by record bytes,
up to 512 records total. Each record is a u64 repository and 32 digest
bytes. Zero denotes the absent field on a block. Runtime uses the existing
BearSSL verifier independently of the ring reader. It commits the highest
accepted decisions with the authenticated app directory. A failed write
retains stricter decisions in memory and must be retried. The last durable
set survives restart. Older, conflicting or incomplete sets cannot lift a
known block. Offline devices cannot know about a new block until refresh.

The builder paginates public topic search and examines the latest eight
release records plus reviewed tags outside that window. It uses the current
release response when available and fetches any other reviewed tag by name.
Only matching reviewed digests can add offers outside the recent window.
Signed rows include GitHub’s UTC publication date and are sorted newest
first. It excludes drafts, prereleases, binaries without GitHub
SHA-256 and malformed manifests. It reads bounded ranges of VMF1 and VBDL metadata,
the entrypoint and its program headers. It caches compatibility by artifact
digest, extension and size, then checks each release’s install policy separately. A live test of the Hypernova v0.1.0 ELF returned 206 for
bytes 0–63 after redirects. Missing ranges, network errors, partial search
(including the 1,000-result ceiling), bad signatures or a file above 2 MiB
abort publication. Investigate failed runs and stale Pages before changing
limits. Watch the [Pages bandwidth limit](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits)
and [scheduled workflow inactivity](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule).
The installer still resolves and verifies the downloaded artifact and its
actual manifest. Listing metadata cannot grant an update or a capability.

### Selecting a phone release

For indexed apps the phone lists versions locally. Selecting a version
looks up the exact signed tag by numeric repository ID, checks the live
asset and policy, then resolves that tag to a commit. This takes two GitHub
API requests for a lightweight tag and one more for each annotated tag
object. It works for retained Reviewed releases outside the latest eight.
A missing or changed release fails the selection. The subsequent install
still rechecks the tag, ownership, release and artifact. Repositories added
by URL without a signed listing keep the live version list.

### Additive schema 1 fields

The signed catalogue includes repository topics, primary language, push
time and fork count. Each release row includes numeric release and asset
IDs, publication time, asset modification time, SHA-256, size and URL.
`has_install_policy` records the presence of `violet-install.json`,
including for retained reviewed tags. It does not authorize an install.
Resolve source commits and check policies and ownership live as before.

`releases` remains the existing phone-compatible input. `mac_releases`
adds standalone `-violet.py` uploads up to 8 MiB and ELF uploads over
8 MiB through 32 MiB, the Mac publisher limit. Both arrays use the same
digest and bounded manifest checks. The Mac client merges them
by publication time before applying package, architecture and review
selection. Runtime checks still apply to the downloaded bytes.

Mac Apps and Games reads only the Pages index for discovery. It requests
the detached signature after a 200 and reuses the verified pair on a
conditional 304. Neither response extends the signed expiry. The previous
`.rank` file provides offline browsing and the sequence and revocation
floor across restarts. Without a verified index, the bundled snapshot is
for browsing only. An empty signed result stays empty. Installed Mod
lookups may use VBDL metadata, but Get never offers those bundles.
When multiple uncurated repositories target the same Mac package, only
the one with that signed package name is eligible. Older clients still
use the separate hosted catalog during rollout.

Agent search uses the same signed project metadata, including repositories
without releases. Search terms stay on the device running the tool. Each
word must match the repository path, package, title, description, language
or topics. Up to ten results appear by star count. Revoked repositories and
projects whose indexed assets are all revoked are excluded. A search match
never authorizes an install.

Mac voice search uses the Apps and Games cache. The standalone phone Agent
uses the Store reader with a separate file in its own sandbox. Each reader
limits refresh attempts to once per minute. If a refresh fails, search may
use an unexpired verified copy. An expired or missing catalog is reported
as unavailable so an outage cannot masquerade as an empty search.

Each inspected asset carries a signed `compatibility` object. Its
`program` is `aarch64`, `aarch32` or `python`. The fields `min_api`,
`requires` and `staged_bytes` describe the minimum system API, mandatory
features and space needed for the packaged app. Permission declarations
stay separate. Where a release includes an install policy, the signed row
also carries `policy_api`, `policy_sha256` and `update_policy`.

Run full discovery and verify the published pair before distributing clients
that require these fields. An older signed row without compatibility facts
stays visible with Get disabled on those clients.

On the first discovery each UTC day, the existing releases request samples
up to 100 records. `statistics` contains `sampled_at` (Unix seconds),
`downloads` (native ELF and VBDL download counts by public, non-draft
tag) and `truncated` (more pages existed). Missing counts are unknown.
This never extends the eight-record selection window. Later discoveries
reuse the sample only for the same numeric repository and owner. Readers
must tolerate older catalogues without these additive fields.

The phone Store and My Violet use the signed daily sample for indexed
apps. The optional `history` array adds release dates and up to 384
characters of notes per tag from that same response. Discovery can drop
optional history to stay within the 2 MiB limit. Only current signed
release choices can enable installs. A newer release can appear before
its first count. A truncated list or missing count leaves the total
unknown. Apps added directly by URL without a signed listing retain
the live lookup.

## Local verification

Run `VIOLET_TEST_DOCKER=1 python3 tools/test_store_build.py` with Docker available
to exercise the real publisher and reviewer with both the SDK fallback and
an app-owned lockfile. The latter downloads crates from crates.io.
The default host tests use fixtures and need no Docker daemon.

Run `python3 tools/test_store_index.py`, `python3 tools/test_missions_index.py`,
`cargo test --manifest-path apps/Cargo.toml -p violet --features store-index store_index`
and `make test-integration` without production credentials.
