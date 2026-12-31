# Missions issue status on GitHub Pages

[Publish Missions and Store](../.github/workflows/missions-index.yml) builds
[missions.json](https://immortal-protocols.github.io/VioletOS/missions.json)
on mission issue changes, daily and on manual dispatch from the default branch.
The build reads the public repository and paginated `mission` issues.
On an issue event it carries forward the verified, unchanged Store pair.
Hourly Store builds outside the daily reconciliation reuse validated public
mission statuses. A separate job publishes the complete site. See the
[publication matrix](../store/README.md#one-pages-deployment-independent-refreshes).
Neither job needs a branch push, a pull request, a PAT or permission to approve PRs.

## Data boundary

The v2 envelope contains `schema_version`, `repo`, `generated_at`, `count` and a
`missions` array. Each public non-PR issue contributes only a positive `number`
and `state` (`open` or `closed`). Issue bodies, titles, attachments, users, reward
amounts and build instructions never enter the artifact. A failed generation
leaves the last deployment in place. A complete empty response clears the board,
including on subsequent offline launches.

Anyone can still [propose a mission](https://github.com/Immortal-Protocols/VioletOS/issues/new?template=mission.yml).
The phone and Mac match status by number against their bundled catalog. A new
proposal stays on GitHub until maintainers include it. The phone retains closed
missions and the Mac lists open ones. Unlabeling or deleting an issue removes
it on the next successful refresh. A reopened issue can show a card again.
If the bundled issue was closed or a saved refresh already removed its points,
neither a reopen nor a replay of an older feed restores those points.

Keep [the existing v1 file](missions.json) frozen for older clients and offline
startup. This standalone change retains the descriptions and point values
shipped in that file for display. It does not implement an approval registry,
verify live approval labels or award points. A fresh install has only the bundled
history until its first successful refresh. Clearing app data loses local removal
history. A new catalog or renewed reward needs a separate reviewed migration.

When integrating a maintainer-approved registry, use it for the local catalog
and rewards at both call sites. Re-evaluate any required approvals independently
of discovery and migrate the saved status at that time. Keep the Pages join
limited to membership and state. Never generate the registry from this feed.

## Rollout and recovery

1. Before enabling deployments, confirm VioletOS has no unrelated Pages content,
   custom domain or publisher. Each deployment replaces the whole project site.
   If shared, add the file to that site's build instead and leave the switch off.
2. After approval, select **Settings → Pages → Build and deployment → Source →
   GitHub Actions**. Restrict the **github-pages** environment to the default
   branch. With the repository variable `MISSIONS_OWNS_PAGES` unset, manual
   dispatch builds an inspectable artifact and skips deployment.
3. Once deployment is approved, set **Settings → Secrets and variables → Actions
   → Variables → MISSIONS_OWNS_PAGES** to `true`. Keep `STORE_INDEX_ENABLED=true` with the shipped pins.
   Run **Publish Missions and Store**
   on `main`, inspect its output, then clear `inspect_only` for an approved deployment.
   Verify the URL returns HTTP 200 and the expected v2 count and
   issue states before releasing clients. Allow for CDN propagation.

Unset the variable to stop future deployments. Rebuild from a reviewed default
branch to correct a bad snapshot. Both clients keep their last valid board
on failed refreshes. Without a saved snapshot, they try the
[legacy raw URL](https://raw.githubusercontent.com/Immortal-Protocols/VioletOS/refs/heads/main/docs/missions.json)
and retain bundled missions if that fails too. Old phones keep the frozen v1
snapshot until upgraded. The Mac ignores the old full-body REST cache.

## Local verification

Run from the repository root. The generator reads GitHub and requires a new
output directory. These commands do not deploy.

```sh
python3 tools/test_missions_index.py
python3 tools/missions_index.py build-missions-site
cargo test --locked --manifest-path apps/Cargo.toml -p missions
swiftc companion/mac/VioletAgent/ChatSendRouter.swift companion/mac/VioletAgent/MissionIndex.swift \
  companion/mac/Tests/MissionIndexHost.swift -o /tmp/mission-index-host
/tmp/mission-index-host
```
