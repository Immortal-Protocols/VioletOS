# In-App Updater for Violet Agent (macOS, Sparkle 2)

Violet Agent for macOS uses a pinned **Sparkle 2.10.1** (`Sparkle.framework`) integration with a custom SwiftUI `SPUUserDriver` (`AppUpdater.swift`, `UpdaterPolicy.swift`, `UpdateView.swift`).

## Product behavior

- **Automatic checks default to ON** (`UserDefaults` key `automaticUpdateChecks`, default `true`), running once at app launch, daily (every 24 hours) while open in the background, and whenever you switch back to Violet Agent (with a 5-second debounce).
- **No startup pop-up.** Background checks use Sparkle's silent `checkForUpdateInformation()` probe and never display dialogs or permission prompts.
- **Persistent Settings toggle.** Users can turn automatic checks off or on in **Settings → Updates** (and macOS Settings), or click **Check now**.
- **Small sidebar indicator.** When a newer compatible signed build is available, a compact **Update available** item appears at the foot of the left sidebar.
- **One-click install & automatic relaunch.** Clicking **Update available** opens a small Violet-styled update sheet showing download/verification progress and a retryable error state. As soon as Sparkle verifies the signed feed and archive signature, Violet Agent installs the update and automatically restarts and reopens with the new version.

## Security & fail-closed invariants

Both `UpdaterPolicy.validateConfiguration` (at runtime) and `companion/mac/scripts/sparkle_framework.py verify` (at build/release time) enforce:

- `Sparkle.framework` is staged from the official `Sparkle-2.10.1.tar.xz` pinned by SHA-256 in `companion/mac/scripts/sparkle.lock.json`, thinned to `arm64`, with `XPCServices` stripped (Violet Agent is not sandboxed) and `LICENSE-Sparkle.txt` shipped in `Contents/Resources/`.
- `Info.plist` must specify:
  - `SUFeedURL = https://downloads.tellviolet.com/mac/appcast.xml`
  - `SUPublicEDKey` = 32-byte base64 Ed25519 public key (Violet-specific key, separate from Lastbook)
  - `SURequireSignedFeed = true`
  - `SUVerifyUpdateBeforeExtraction = true`
  - `SUSignedFeedFailureExpirationInterval = 0` (never fall back to unsigned feeds)
  - `SUEnableAutomaticChecks = false`, `SUAllowsAutomaticUpdates = false`, `SUAutomaticallyUpdate = false`, `SUEnableSystemProfiling = false`, `SUShowReleaseNotes = false` (Sparkle's own scheduler/prompts stay off; `AppUpdater` owns silent launch + periodic probes)
  - No `SUEnableInstallerLauncherService`, `SUEnableDownloaderService`, `SUScheduledCheckInterval`, or `VioletAllowStagingFeed` in release builds.
- `SPUUpdaterDelegate` rejects `.pkg` installers, informational-only items, remote release notes, system profile parameters, background pop-up checks, and any enclosure URL outside `https://downloads.tellviolet.com/mac/...`.

## Release setup & publishing workflow

1. **Generate the Violet-specific Sparkle EdDSA key (once on the release Mac):**
   ```sh
   /usr/bin/python3 companion/mac/scripts/sparkle_framework.py stage build/sparkle --fetch --tools
   build/sparkle/bin/generate_keys --account violet-agent-release
   ```
   The private key stays in the release Mac's login Keychain (`violet-agent-release`). Record only the printed base64 public key for `SUPublicEDKey`.

2. **Embed Sparkle & configure release `Info.plist` before Developer ID signing/notarization:**
   ```sh
   /usr/bin/python3 companion/mac/scripts/sparkle_framework.py embed \
     "build/release-mac/Violet Agent.app" \
     --public-ed-key "<BASE64_PUBLIC_ED_KEY>" \
     --sign-identity "6E1739CEBD219E54CDA4421ABE2496ADBBA3A4FF" \
     --entitlements companion/mac/VioletAgent/VioletAgent.entitlements
   ```
   Inside-out Developer ID signing order (already built into `sign_and_notarize_macos.py` and `sparkle_framework.py`):
   `Sparkle.framework/Versions/Current/Autoupdate` → `Updater.app` → `Sparkle.framework` → `Violet Agent.app` last (all with `--options runtime --timestamp`, never `--deep`).

3. **Verify the signed bundle:**
   ```sh
   /usr/bin/python3 companion/mac/scripts/sparkle_framework.py verify "build/release-mac/Violet Agent.app"
   ```

4. **Generate and sign `appcast.xml` from the notarized UDZO `.dmg` + `release-metadata.json`:**
   ```sh
   /usr/bin/python3 companion/mac/scripts/generate_appcast.py \
     --artifact "Violet-Agent-<version>-macos-arm64.dmg" \
     --metadata release-metadata.json \
     --output appcast.xml \
     --sign-update build/sparkle/bin/sign_update \
     --account violet-agent-release
   ```
   Upload `appcast.xml` to Cloudflare R2 bucket `violet-downloads` at key `mac/appcast.xml` (`Content-Type: application/xml; charset=utf-8`, short `Cache-Control`, served at `https://downloads.tellviolet.com/mac/appcast.xml`) alongside `mac/Violet-Agent-<version>-macos-arm64.dmg`.

## Verification & tests

```sh
# 1. Swift policy/config unit tests
swiftc -parse-as-library companion/mac/VioletAgent/UpdaterPolicy.swift companion/mac/Tests/AppUpdaterHost.swift -o /tmp/AppUpdaterHost && /tmp/AppUpdaterHost

# 2. Python packaging & appcast signing tests
/usr/bin/python3 companion/mac/scripts/test_sparkle_scripts.py -v

# 3. End-to-end signed staging update test (up-to-date, checks disabled, bad feed & archive signatures, failed download, successful signed DMG install & relaunch)
/usr/bin/python3 companion/mac/scripts/test_staging_update.py
```
