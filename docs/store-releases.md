# Store versions and provenance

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

Use the number of the app manifest's `min-api:` line. On a phone whose API
level is lower, the Store refuses the release before downloading it and says
that it needs a newer VioletOS. A descriptor without `min_api` is offered to
every phone. The Store does not then look for an older release that would
run: the owner picks one on the application page. The Open Runtime applies
the manifest's line itself when the app is started, so a release that leaves
`min_api` out of its descriptor is still not run on a system below it.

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
