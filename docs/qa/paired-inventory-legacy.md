# Paired inventory and retained app formats

The phone keeps an older executable's storage record so it can be removed or replaced. It does not mount that executable, publish a Home tile for it, or export it to Preview. The previous installed-app response omitted that distinction, so the Mac presented every retained record as usable.

The candidate carries the actual format classification through the existing inventory response. `installed` app rows now end in `reinstall` for a retained non-bundle app. The Agent includes `needs_reinstall` in its app response. Mac app cards retain the entry, say “Needs reinstall”, and disable Open. A direct open request returns the same explanation. Existing Settings removal and same-package replacement remain available. No executable or saved data is rewritten by classification. A new phone status is required to classify old records; the Mac does not infer it from size or missing Home tiles.

Read-only evidence from the running review profile shows Mint Tally, Converter Mod, Skyrail Rush and Tic-Tac-Toe in the storage inventory and absent from the phone Home/Twin export. That is consistent with retained old formats. The old protocol contains no per-record format flag, so these four have not yet been individually confirmed as legacy. No device changes were made for this investigation.

## Verification

- Host storage regression creates a real old-format directory, loads it, checks the explicit status and Home/Twin exclusion, removes and restores the record, then replaces it through the ordinary same-package bundle installer. The app becomes runnable, its reinstall status clears and the saved-state fixture remains byte-identical.
- Agent test checks that the wire response preserves the marker and free-space value while retaining normal apps and runtime packages.
- Swift catalog tests retain the entry, persist its status through cache encoding, read old caches, and keep normal small apps usable. Device reconciliation disables Open only for explicitly flagged entries.
- Settings parser test retains a `reinstall` row for removal.

Executed locally with `fogona_vulkan` enabled, the complete host integration run passed 1,170 checks with 4 KiB pages and 1,224 with 64 KiB pages. One pre-existing ignored test remained in each configuration. The new Agent and Settings tests passed, as did `YourAppsCatalogHost` and `DeviceCoexistenceHost`. Full Mac source typecheck also passed using the already-built dependency modules.

## Live confirmation on the paired setup

1. Build the updated runtime, phone Agent and Mac app together. Use the existing temporary trial and review profile.
2. Refresh Apps. Inspect the current phone's `apps-cache.json` and the four named entries for `needsReinstall: true`. Capture the new packet if none are flagged. An unchanged cache without the new field does not establish the format.
3. Confirm the flagged records remain in Mac Apps with “Needs reinstall” and disabled Open, remain removable from phone Settings, and remain absent from Home and Preview. Confirm an ordinary runnable app still opens.
4. On a disposable legacy fixture, use a normal bundle install under the exact same package. Refresh again. Confirm the status clears, Home and Preview show it, launch works and any existing saved state is preserved. Reinstall and uninstall are separate actions.
5. Reboot normally and repeat the inventory and launch check. No existing user app should be deleted or rebuilt solely to prove the classification.

This candidate does not restore the four old executables automatically. Their individual format and supported replacement must be verified on the updated phone before the inventory check can pass.
