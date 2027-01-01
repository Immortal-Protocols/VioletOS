# Store versions and provenance

## Store verification

**To earn the Store’s Reviewed badge, build the release with the Violet Docker
builder from an allowlisted VioletOS revision.** A maintainer must independently
reproduce the exact download and complete a documented review of source,
permissions and behavior. Each new digest needs its own review. You can still
develop, use Preview, share source and publish an unreviewed release without
Docker. Violet Agent’s **Build and publish** makes a standard release.

### Publish a review candidate

Version 1 supports standalone Rust 2021 app repositories with a root
`Cargo.toml` and a single `src/main.rs` binary. Use a lowercase package name
and a numeric x.y.z version. Keep `violet.workspace = true` under dependencies.
You may enable Violet features and use versioned crates.io dependencies,
including `features`, `default-features` and `package` aliases. For example

```toml
[dependencies]
violet = { workspace = true, features = ["net"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

Put source and embedded assets under `src/`. Include `manifest.txt` at the root
when requesting capabilities or setting the minimum API level. If you specify
`min-api: N`, use the same number in the [release descriptor](#apps-that-need-a-newer-system).
The builder rejects app build scripts, custom Cargo configuration, Git and
path dependencies, private registries, patches and injected backend URLs.
Python, VBDL and other project layouts remain eligible for ordinary publication.

Use a clean VioletOS checkout whose builder fingerprint is listed in
[`store/builders.json`](../store/builders.json), Git, Python 3.11+ and Docker
with Linux ARM64 support (native or emulated). Allow at least three CPUs and
3 GiB for the build. Run these commands from that VioletOS checkout with the
app in its own Git repository, here `../demo`.

**Commit the app’s root Cargo.lock whenever you add crates or enable SDK
features.** Apps depending only on `violet.workspace = true` may still use
the built-in SDK lock by omitting Cargo.lock. Generate the app lock using
the pinned Docker toolchain and the same workspace the reviewer will use

```sh
python3 tools/store_build.py lock ../demo
git -C ../demo add Cargo.toml Cargo.lock
git -C ../demo diff --cached
git -C ../demo commit -m "Pin dependencies for the Store build"
```

The lock command resolves compatible versions from crates.io and refuses to
overwrite an existing file. To regenerate, move the old file aside first and
review the diff, including transitive dependencies. App dependencies require
no VioletOS changes. The publisher and reviewer use the committed lockfile
unchanged. If the manifest or SDK no longer matches it, the build fails.

Commit all app changes, then build into an empty directory outside the app

```sh
git rev-parse HEAD  # record this VioletOS revision for reviewers
python3 tools/store_build.py fingerprint
python3 tools/store_build.py build ../demo --out ../demo-release
```

Test the resulting `demo-violet-aarch64.elf` in Preview, including its permission
prompts. Push the app commit and tag the exact `source_commit` printed by the
command. Publish a stable GitHub release for that tag with **both** the
unchanged ELF and `violet-build.json`. Record the VioletOS revision in the
release notes and use the `violetos` repository topic for discovery. For
example, after pushing the tag and checking the release destination, run

```sh
gh release create v1.0.0 --verify-tag --repo OWNER/REPO \
  ../demo-release/demo-violet-aarch64.elf ../demo-release/violet-build.json \
  --notes "Built with VioletOS $(git rev-parse HEAD)"
```

### Sign your releases

**Sign each release file with your own key, so only you can publish updates
of your app.** Without a signature, whoever controls your GitHub account or
repository can push an update. With one, a phone that installed a signed
release refuses any later release that is unsigned or signed by another key.

Make one key per app and keep it off GitHub, for example in your password
manager. Losing it means users must remove and reinstall the app (and lose
its data) to take releases signed with a new key.

```sh
python3 tools/store_sign.py keygen ~/.violet/demo-release.pem
python3 tools/store_sign.py sign ~/.violet/demo-release.pem \
  ../demo-release/demo-violet-aarch64.elf --repo OWNER/REPO
```

`sign` writes `demo-violet-aarch64.elf.vsig` beside the file. Upload it in
the same release, with the same name plus `.vsig`, for every release file
(ELF or VBDL) you publish. Signing leaves the release file unchanged, so a
Docker-reproduced release still matches byte for byte. Check a download with
`python3 tools/store_sign.py verify FILE --repo OWNER/REPO`.

The key is ECDSA P-256. The signature covers
SHA-256(`VDEVSIG1` ‖ GitHub's numeric repository ID, 8 bytes little-endian ‖
SHA-256 of the file), so it cannot be moved to another repository or file.
`FILE.vsig` is one line: `VDEVSIG1`, the 65-byte uncompressed public key and
the DER signature, in lowercase hex, separated by spaces.

### Independently reproduce a release

Read the release `violet-build.json` fingerprint, then check out the matching
allowlisted VioletOS revision and run

```sh
python3 tools/store_build.py resolve BUILDER_SHA256
git checkout COMMIT_FROM_RESOLVE
python3 tools/store_build.py verify OWNER/REPO v1.0.0
```

The verifier resolves the Git tag, checks GitHub’s asset hashes, fetches the
source by commit, rebuilds and compares every byte including the capability
trailer. It checks the tag, release and numeric identities again before
printing evidence for the [maintainer review](../store/README.md). A missing
asset, different recipe, unknown builder fingerprint, moved tag or byte
mismatch stops verification. For an old standard release, publish a new
Docker-built version under a new tag.

The builder fingerprint covers the Dockerfile, pinned Rust base, SDK sources,
SDK lockfile and build helpers. The app commit pins its own lockfile.
`violet-build.json` keeps schema 1 and names that fingerprint. The Store maps
the fingerprint through `store/builders.json` to one reviewed `main` commit
and rebuilds with that revision’s tooling. For a locked app, a networked
container receives only Cargo.toml and Cargo.lock and runs
`cargo fetch --locked` against crates.io. It downloads
checksummed packages into a fresh Docker volume. The unprivileged build
container mounts that volume read-only and runs `cargo build --frozen` with
no network or host mounts. The builder removes the volume after the build.
Registry crates can run build scripts and procedural macros during offline
compilation. Review those dependencies as part of the source review.
Never run a publisher-supplied builder or give the build signing keys.
Unknown fingerprints stay rejected. Only commits that are ancestors of
reviewed `main` may appear on the allowlist. A match demonstrates that the
trusted Docker environment reproduces the release. A manifest alone cannot
prove which machine the author used or whether the program is safe.

### Allowlisted builder revisions

Maintainers keep the accepted builder revisions in `store/builders.json` on
`main`. Each row is one full commit and the SHA-256 printed by that
revision’s own `python3 tools/store_build.py fingerprint`. The review
workflow reads the allowlist from `main`, never from the pull request or the
app repository, resolves the release fingerprint to that commit, checks that
the commit is an ancestor of `main`, recomputes the fingerprint with that
revision’s code, and rebuilds with that revision’s `tools/store_build.py`.
The rebuild must still match the published ELF byte for byte.

To add a revision after it is on `main`:

1. Check out the candidate commit.
2. Run `python3 tools/store_build.py fingerprint` and confirm
   `builder_sha256`.
3. Add `{"commit": "<40 hex>", "builder_sha256": "<64 hex>"}` to
   `store/builders.json`.
4. Open a reviewed pull request to `main`. After it lands, later reviews of
   releases built with that fingerprint rebuild with that commit’s tooling.

Do not add a commit that is not already an ancestor of `main`. Do not treat a
publisher-declared VioletOS commit as trusted unless its fingerprint is on
this list. Existing `violet-build.json` files stay schema 1; they already
carry `builder_sha256`. Adding a required `sdk_commit` field would reject
published candidates and would still need the same allowlist check.

## Getting an app into the Store

Use the `violetos` topic on a public, non-fork GitHub repository. Upload
the complete release, including any install policy, before publishing it
as a stable release marked Latest. Use a new tag for each update and
keep published files unchanged. No separate submission is required.

The [publisher](../store/README.md#recent-release-checks) checks for
recent releases about every five minutes. GitHub scheduling, search
indexing and Pages caching can delay visibility. Hourly discovery picks
up missed releases. Refresh the Store to see the published catalog.
Listing a release does not grant a Reviewed badge.

## Catalogue rollout

A provisioned image uses the [signed Pages catalogue](../store/README.md)
for discovery. Search works locally by title, install name, publisher,
repository and description. The Store rereads and verifies its saved copy
before a conditional GET. A failed refresh keeps the previous copy. The
expiry warning permits browsing but stops indexed installs until refresh.
The Runtime verdict floor survives a missing Store cache. Resetting or
corrupting the entire catalogue loses its separate discovery sequence.

An app page shows the compatible file's declared capabilities, its publisher's
reason, the change from the installed manifest and the offline review status.
Reviewed is specific to that repository and SHA-256. Revoked installations
are flagged even when no longer listed. URL adds outside the index have no
trusted permission preview or review mark. Opening their details never
downloads an application. The page and version picker are previews. The
installer owns enforcement.

Keep the existing discovery path only while both image pins are empty.
Provisioning either pin disables live search, the legacy unsigned cache and
the starter listings, even on errors. Verify the combined site and the new
client on the rollout image before deleting the old code and retiring the
empty-pin build. Do not switch to an unsigned fallback on outages.

## Choosing releases and updates

Get offers the newest compatible Reviewed release first. If a newer
developer release has different bytes and has not been reviewed, choose it
on the app page to see its status before pressing Get. If no Reviewed build
is available, Get offers the developer release with its own status.

The Store saves the update preference after a successful install. Reviewed
installs default to Reviewed releases only. Choosing an unreviewed release
follows developer releases, including ones which later earn review. Changing
Updates on the app page changes future suggestions without replacing the
installed version. If the newest Reviewed release is older, the Store waits.
An identical download gaining review changes its badge without a reinstall.

Update is a manual action. Suggestions require a different digest and an
increasing numeric tag (one to three components, optional leading v).
When publication dates are available they must advance too. For ambiguous
versions, use explicit version selection on the phone. The phone uses
Runtime’s download digest to match Store receipts. The Mac keeps separate
Preview receipts. Losing the signed catalog never authorizes a fallback
update for an installation with a saved Store preference.

## Installation

The Store's application page can browse up to eight recent GitHub releases from the
app's repository. A selectable release needs a compatible asset with its published
GitHub SHA-256 digest. The Store resolves the release's actual Git tag to a full
commit, including annotated tags, and checks the ref again before installing. It
checks asset length and SHA-256 before committing installation. Get and Update require a published digest for binary releases. Source-only
Python fallback uses an exact commit. The boot-image Store resolves numeric
owner and repository IDs directly from GitHub, checks the release asset and
policy against the numeric repository endpoint and rechecks ownership.
It is a trusted HTTPS resolver. Its UI, receipts and any catalogue do not
decide whether a replacement may commit.

## Installer decisions

The Open Runtime verifies the staged bundle and, for a wrapped download,
reconstructs the original program digest including its VMF1 trailer. Only
the image Store can attest to GitHub metadata. USB, Agent and other
installers use a local origin. Only a matching pair of numeric IDs or a
local-to-local update can replace an app. To change origin, remove it first.

The authenticated VAPPS1 directory reserves one bit per local slot in the
unused word at offset 28. GitHub apps share the existing protected-release
metadata slot, so the first one needs a free slot. Older protected records
supply their original IDs. An old Runtime that cannot decode VGITHUB1 refuses
writes. Other old installs need a one-time binding on the VIOLET SYSTEM band.
Declining keeps the previous bytes, data and binding. The same question
lists newly effective capabilities from the staged manifest, including
changes on credential migrations. First-use prompts remain independent.

The Store waits for the answer. For a local push that returns
`install approval pending`, approve on the phone and retry the identical
push within two minutes. A different digest, target, title, origin or
directory generation cannot consume the answer. An unanswered request
expires. Restarting drops all pending approvals.

Last Store install records the repository, release tag (or source fallback), source
commit when available, artifact length and digest. Before asking Runtime to commit,
the Store saves the previous receipt inside a pending record. The Store writes and
reopens the new receipt on success. It restores the previous receipt when Runtime
reports a denied or canceled migration, or rejects a release that does not advance
the installed version. If the outcome is uncertain or the new receipt cannot be
committed, source details remain unavailable. The receipt is local and belongs
to the Store; if something else installs the same package, the record is still only
the last installation performed by Store. The Store makes a GitHub release and
source association visible. This is integrity and provenance metadata from the
publisher, rather than a proof that a compiled binary was reproducibly built from
its tagged source or independently reviewed.

### Developer signatures

The Store passes a release's `FILE.vsig` to the Open Runtime, which checks
the signature against the repository ID and the file's published SHA-256.
The first signed install records the key's fingerprint with the app's
GitHub origin. After that, every update, including protected credential
releases, must be signed by the same key. An unsigned update or one signed
by another key is refused with the installed copy and its data kept. To
change keys, remove the app first. An unsigned app can become signed by
any update; from then on it stays signed. Unsigned apps install and update
as before. A `.vsig` that is present but unusable stops the install rather
than falling back to unsigned.

The fingerprints are stored in the protected release records as a `VPR3`
section, written only once an app is signed. An older Runtime that meets it
refuses app writes instead of silently forgetting a key, as it does for
other records it cannot read. USB, Agent and Preview installs have a local
origin and no developer signature.

## Apps that require a fresh install

An optional GitHub release asset called `violet-install.json` can restrict updates
of an app whose installed executable or format is bound to credentials. For example:

```json
{
  "schema": 1,
  "package": "example",
  "update_policy": "fresh-install-only",
  "artifact_sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
}
```

Publish the descriptor in the same release as the selected ELF or VBDL asset and
replace the example digest with that artifact's actual SHA-256. Both the descriptor
and artifact must have the GitHub-provided published digests. The policy names the
derived package ID, and currently applies to one artifact digest. A mismatching,
missing, or invalid policy referenced by a release fails the installation.

The Store blocks a replacement when the selected policy requires fresh installation.
It also records a package update guard before the install commits and keeps it
until the package has been removed through Store or a new unprotected installation
takes an empty slot. The UI suppresses protected update actions. The existing
consent, VBDL chunk transaction and installation service remain responsible for
installation. Updates made by another installer require the same safeguards there;
this descriptor does not implement executable-bound key migration. Removing an
app through Store removes its app data.

## Apps that need a newer system

The same `violet-install.json` descriptor may name the lowest API level the
release runs on ([SDK and runtime policies](../README.md#sdk-and-runtime-policies)):

```json
{
  "schema": 1,
  "package": "example",
  "update_policy": "replace",
  "min_api": 2,
  "artifact_sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
}
```

Use the same minimum API in the descriptor and the app manifest. Store
checks both, including a manifest with no descriptor. It skips builds that
cannot run on the target and applies the chosen review preference to the
remaining releases. It never suggests a downgrade.

Declare mandatory features on a separate manifest line, for example
`requires: camera, gpu`. Use only features without which the app cannot
work. The other supported names are `bluetooth`, `phone`, `preview`, `python`
and `musl`. A camera permission in `caps` alone allows an optional feature.
The requirement grants no permission. Python scripts and native programs
using the musl loader also carry an implicit dependency on their interpreter.

The phone and Mac gallery check the actual target before enabling Get.
Preview and a connected handset can have different capabilities. Opening
Preview, reconnecting the phone, refreshing the catalog or freeing space
may change the result. The installer checks the staged program before
replacing the installed copy.

## Credential-bound updates

With the corresponding credential migration runtime and Storage service,
publish a protected native VBDL release with an install policy such as

```json
{
  "schema": 1,
  "package": "example",
  "update_policy": "credential-migration",
  "artifact_sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "credential_slots": ["account", "messages"]
}
```

A first protected installation records the verified publisher, repository,
release, version, source commit and executable identity in the system installer.
Later releases must retain the publisher, repository and declared credential
slots, use a strictly increasing numeric version, and obtain genuine on-device
approval before replacing the installed executable. The updated app migrates each
declared key wrapper through the SDK and acknowledges the migration only after
durable storage. A protected release cannot overwrite an existing installation
that lacks verified original publisher provenance. Users of an older installation
must retain that version or use a separately authenticated recovery or relinking
flow before adopting a protected first installation.
