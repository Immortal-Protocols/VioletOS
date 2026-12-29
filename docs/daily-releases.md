# Daily releases for VioletOS and Violet Agent for Mac

Keep `main` stable. @wonderdawg, @nskpaun and @Leanderlorenzo run development
builds from `main` every day on both products. Everyone else uses a reviewed
release branch or the installed release for everyday use. Develop changes on
topic branches and merge through normal review. One daily branch, `release/YYYY-MM-DD`, supplies both products.
A cut creates a candidate only. Most days can go by without shipping anything.
The proposed cut is **08:17 UTC** every day, including weekends. The workflow uses
the UTC creation date of the original run and its event SHA on `main`. GitHub
may start late. Re-running tomorrow keeps the original date and SHA. An existing
branch always wins, even after fixes. Never reset it to catch up with main.

## Morning dogfood

The [issue workflow](../.github/workflows/daily-dogfood.yml) starts after merge.
At **16:17 UTC** daily (08:17 Pacific standard time or 09:17 Pacific daylight time),
it tags all three testers in one GitHub issue for the run date. It links the
exact main commit, compares with the previous ticket or the last 24 hours,
and suggests checks based on changed files. Compare the SHA you tested with
the ticket. Record failures, device and build details, and links to blocking bugs.
Closed issues and tickets filed by the three testers with the same title count on rerun. Dispatching manually only previews the checklist.
This workflow needs Issues write and Actions and Contents read on the built-in
token. Check the first scheduled run and issue after merge. No PAT or new VM
is required.

**Before cutting a release**, an authorized operator must review the exact main
snapshot, CI results, daily findings and any fixes on the branch. Record that
review and the approved pin in the release ticket. Test changes since the
dogfood SHA separately. Hold the release for unresolved blockers. The daily
snapshot alone gives no approval to build or ship. Everyone, including the
three testers, uses the reviewed release branch for release builds.

## Rollout

This change is staged. The [workflow template](../.github/workflows/daily-release.yml.disabled)
is inert. During migration the existing tools still accept unpinned builds.
Use the reviewed branch policy immediately. Keep traditional release branches
in service until the first daily cut. Do not change existing
release branches, tags, channel pointers or credentials during rollout.

1. After review, rename the template to `daily-release.yml` in a separate PR.
   The existing GitHub Actions runner uses only run metadata and Git refs.
   The scheduled job needs Actions read and Contents write. It has no checkout,
   signing keys or publish steps. Manual dispatch from main only previews the cut.
   If a run fails, retry it. If a day was missed, use the next cut or have a
   maintainer create today's missing branch from a reviewed main SHA. Never
   backdate a snapshot of today's main.
2. Validate the first branch, run the existing tests, and rehearse on both existing
   release builders. Verify branch access, review requirements, contributor approval
   and the exact diff before running branch code with credentials. A matching name
   and SHA alone do not authorize a release. A branch cut does not imply CI passed.
3. After both publishers are ready, set `REQUIRE_DAILY_FOR_PUBLICATION = True` in
   [daily_release.py](../tools/daily_release.py) via review on main. Start with the
   next cut containing that change. This requires the pin for live OS RC/prod
   and non-loopback Mac uploads. Older branches retain their own tooling.
   Keep those out of the active release queue. To pause cuts, disable the schedule
   independently. No device, signing service, repository permission or builder
   changes are part of this proposal.

## Select one candidate

First prepare the version and notes changes through review. Use the existing
[phone notes process](developing-on-your-violet.md#whats-new-release-notes-llm-generated)
and [Mac baseline and notes checks](../companion/mac/UPDATER.md#mac-whats-new).
Resolve the selected date **once**, after any release preparation commits.
Record the entire output in the release ticket and give the same string to both
operators. Do not resolve a moving branch independently for the second build.

```sh
python3 tools/daily_release.py release/2028-02-29
```

On each builder, in a fresh shell, set `VIOLET_RELEASE_SOURCE` to that exact
`release/YYYY-MM-DD@<40 lowercase hex digits>` value. Use a separate empty
worktree per candidate. The following assumes `candidate_dir` names a new
directory outside the current checkout.

```sh
set -eu
export VIOLET_RELEASE_SOURCE
branch=${VIOLET_RELEASE_SOURCE%@*}
sha=${VIOLET_RELEASE_SOURCE#*@}
git fetch --tags origin "refs/heads/$branch"
git worktree add --detach "$candidate_dir" "$sha"
cd "$candidate_dir"
python3 tools/daily_release.py
```

The check requires a clean worktree at the pin, detached or on the matching
branch, and the exact head on the official origin. Missing network, dirty source,
a changed tip or a conflicting source stamp stops the candidate. Keep build outputs
under ignored `build/` or outside the tree. Never override `VIOLET_BASE_COMMIT`.
Use separate shells for ordinary development and unrelated tests.

## Build and verify before publication

* **OS** — Use the current [Fogona](../targets/moto-g-play-2024/README.md)
  or [Moto G Pure](../targets/moto-g-pure/README.md) release build with
  `VIOLET_RELEASE=1`, the approved signing setup, firmware and explicit increasing
  `VIOLET_SYSTEM_VERSION`. Keep board versions, channel checks and Key ID 1.
  The initfs records both `/etc/violet-commit` and `/etc/violet-release`.
  With the builder's existing release environment, run the following preflight.
  It signs a bundle locally. It does not upload or tag.

  ```sh
  python3 tools/publish_ota.py --board "$board" --channel rc \
    --build "$build_dir" --version "$VIOLET_SYSTEM_VERSION"
  ```

* **Mac** — Use the next marketing version and a numeric build above all stable
  and beta releases in `companion/mac/project.yml`. Follow [UPDATER.md](../companion/mac/UPDATER.md).
  Rebuild the bundled Preview image in this worktree. Use `tools/release_pipeline.py`
  or `build_release_app.sh` and `release_macos.sh` with normal Developer ID,
  notarization and Sparkle checks. The app stamps `VioletSourceCommit` and
  `VioletReleaseSource`. Signing checks both and carries the pin into
  `release-metadata.json`. After appcast generation, check the exact DMG and
  metadata with the existing Sparkle account.

  ```sh
  python3 companion/mac/scripts/publish_r2.py --dry-run --dmg "$dmg" \
    --metadata "$metadata" --appcast "$appcast" --sign-update build/sparkle/bin/sign_update
  ```

For a paired shipment, collect the verified OTA and Mac metadata in one pinned
worktree and compare them **before either promotion**. Archive the printed receipt
with the ticket. This checks source stamps and records versions and hashes.
It relies on each publisher's verification of the artifacts and signatures.

```sh
python3 tools/daily_release.py --ota "$vota" --mac "$metadata"
```

Keep the branch frozen during promotion. Run existing acceptance checks on
the exact candidate. Only authorized operators may proceed. Keep OS `--publish`
and production `--confirm-prod`, Mac `--confirm-live-r2`, and the pipeline's
separate notarization and live confirmations. Retain the normal RC and beta
gates. The two feeds update independently. If one fails, stop, inspect the live
state and retry only the missing step with the same verified candidate.
Archive final signed bytes, hashes, feeds, versions, tag results, verified notes,
build inputs and the pin. Verify the published hashes against the final bytes.
OS tags still point to the embedded commit. Resolve any missing tag warning
before the next release. Refresh the verified Mac public baseline on main.

## Fixes and recovery

* Prefer a reviewed fix on main, then cherry-pick just that fix with `git cherry-pick -x`
  on a topic branch based on the affected daily head. Open a PR targeting the
  daily branch. Apply the usual review and CI checks. For an urgent release-only
  fix, also bring it back to main. Never merge newer main wholesale into a cut.
* After **any** tip change, record a new pin and rebuild both products for a
  paired shipment. Never reuse published versions for changed bytes. Ensure the
  actual shipped Mac commit is an ancestor of future builds. If it includes
  backports, merge the reviewed release history back into main without squashing
  before the next Mac cut. A cherry-pick alone loses that ancestry.
* To reproduce an older source, fetch its retained history and check out the
  recorded SHA detached. Restore the archived inputs and compare against stored
  outputs. A historical checkout whose branch advanced cannot pass the live
  pin check. Keep the original signed artifacts for exact-byte recovery.
* For installed clients, ship a reviewed revert or known-good changes on a
  new candidate with higher OS and Mac versions. Devices can refuse downgrades.
  Never move a tag, overwrite a versioned object or lower a version guard to
  recover. A pointer repair for the same release must use the original verified
  bytes and normal publication approval.
