# On-device test plan for VioletOS releases

Run this plan once per candidate on each supported phone. For an ordinary PR that needs a focused check, run just the relevant steps and report their scope. A focused check does not qualify a release.

## Prepare the phones

Use dedicated A/B test phones with VioletOS on both slots. Keep customer phones, Android dual-boot units and single-slot setups out of this test. Have a backup, recovery images and a known working fallback before starting. Keep serial numbers and diagnostic logs in the private test record.

| Phone | Board | Fastboot slot names for success checks |
| --- | --- | --- |
| Moto G Pure XT2163DL | `ellis` | `_a`, `_b` |
| Moto G Play 2024 XT2413-2 RETUS | `fogona` | `a`, `b` |

1. Start on the previous stable release. Confirm the phone can receive the RC feed and the signed update matches its board, expected version and recorded candidate hash. If the feed or starting build is wrong, stop. Keep the production feed unchanged.
2. Record the starting version and slot state using the commands below. Confirm the active slot is successful. Boot normally and check that Home and Settings work.
3. Save a distinctive test item, select a clock city, set a test passcode and join a saved Wi-Fi network. Record the expected values except the passcode. Verify a fresh network request and local audio playback. On G Play, confirm LTE works with a test SIM and Wi-Fi off, then reconnect Wi-Fi.

### Read the slot state

In bootloader Fastboot, set `serial` to the exact test phone serial from `fastboot devices`. Run the common command and the pair for that model. Record the output before the update and after the candidate has booted and finished its health checks.

```sh
fastboot -s "$serial" getvar current-slot

# Moto G Pure
fastboot -s "$serial" getvar slot-successful:_a
fastboot -s "$serial" getvar slot-successful:_b

# Moto G Play 2024
fastboot -s "$serial" getvar slot-successful:a
fastboot -s "$serial" getvar slot-successful:b
```

Stop if the identity or slot is unclear. Do not change the active slot, flash an image or erase data to make the test pass.

## Run the candidate

| ID | Action | Pass condition |
| --- | --- | --- |
| 1 | Open **Settings → Updates**. Check the offered version, install the signed RC and tap **Restart**. | The phone reaches the lock screen without manual intervention. Unlock and verify the running version matches the RC. |
| 2 | Before any USB input, swipe Home by hand, tap Settings, type and delete text, then return Home. | Each gesture registers once, releases cleanly and leaves the display responsive. |
| 3 | Open the saved item and check the city and Wi-Fi. Load a fresh page over Wi-Fi. | Contents and city match the baseline. Wi-Fi reconnects without retyping credentials and the request succeeds. |
| 4 | Play a local track through the speaker, lower the volume, pause and resume. On G Pure, insert and remove wired headphones. | Playback and volume respond. On G Pure, audio moves to the headphones and back to the speaker. |
| 5 | Press Power to sleep, wake the phone and unlock with the original passcode. Repeat while an app is open. | The display turns off and wakes. The lock screen protects the app until unlock. Touch still works. |
| 6 | On G Play, turn off Wi-Fi and make a fresh request over LTE. Turn Wi-Fi back on. | The request succeeds on cellular and saved Wi-Fi reconnects. |
| 7 | After the health checks settle, read the slot state again. Reboot normally and repeat checks 2–5. | The opposite slot is active and marked successful. The fallback remains successful. The RC version, saved data and connectivity survive another boot. |
| 8 | Repeat the specific hardware checks requested in merged PRs and reproduce the original steps for each regression fix. | Record the PR, steps and observed result. The reported failures no longer occur. |

## Record the decision

Copy this table into the release issue. Use **Pass**, **Fail** or **Blocked** for each applicable check. Record any missing equipment or unverified result as **Blocked**. Use a device alias in public reports and redact personal data.

| Evidence | G Pure | G Play 2024 |
| --- | --- | --- |
| Tester, date and device alias | | |
| Commit, RC tag and payload SHA-256 | | |
| Stable → RC version and active slot | | |
| Both successful marks before and after | | |
| 1–3 · OTA, touch, data and Wi-Fi | | |
| 4–5 · Audio, sleep and lock | | |
| 6 · LTE and Wi-Fi return | N/A | |
| 7 · Slot confirmation and reboot | | |
| 8 · PR checks and issue links | | |
| Final result and reviewer | | |

**Hold production** if any required check fails or is blocked. Preserve the fallback and record the failing step, expected and actual behavior, and a link to redacted evidence. Stop immediately on unexpected rollback, lost data or a boot loop. After a fix, follow the [new candidate procedure](os-releases.md#preparing-a-release) and rerun the plan. Restore the agreed update channel after testing.

Dedicated G Play handoffs also require [dual-slot acceptance](fogona-acceptance.md), including the second signed update in the reverse direction.
