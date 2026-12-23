# VioletOS merges and releases

`main` is the shared development branch. Keep it buildable and fix or revert regressions promptly. Hardware regressions are possible between releases. Customers receive validated builds through the production OTA feed. A merge never authorizes publication.

## Reviewing a change

Merge ordinary PRs into `main` after maintainer review and green **seL4 build and unit tests** and **QEMU tests** checks. Ask for a regression test for new behavior and a screenshot or recording for visible changes. An emulator is sufficient for UI review. Contributors can run `make test-local` for extra coverage. They need no handset.

When a failure could prevent boot, lose data or break hardware, the reviewer can request a focused device check before merge. For example, for a power driver change, name the affected board and ask a maintainer with that phone to verify suspend and wake. Record the risk, steps and result in the PR. Save the full device pass for the combined candidate.

## Preparing a release

Aim for a candidate every week or two. The release maintainer records the source commit, CI run, version, artifact hashes and test results in a release issue or checklist.

1. Pick a green commit on `main`. If fixes may be needed while development continues, cut a temporary branch such as `release/v21` there. Otherwise use that commit directly. The branch name identifies the stabilization effort even if a later candidate needs a higher version.
2. Accept only reviewed release blockers on that branch. Normally land the fix on `main` first and cherry-pick it through a PR. If fixed on the branch first, bring the fix back to `main`. Check CI on the exact candidate commit. Upstream branch pushes outside `main` skip the two jobs, so dispatch **Build and test** on the branch if necessary.
3. Run `make test-local` on the candidate. Build each board from the same clean commit with release signing and a system version higher than previous releases and candidates for that board. Keep the signed images and SHA-256 hashes. Follow the [signing and OTA guide](developing-on-your-violet.md) and use [the publisher](../tools/publish_ota.py) for the RC channel. Verify the RC tags and retain the published bundles.
4. Complete the checks below. If a fix or rebuild changes an image, assign a fresh version, publish a new RC and repeat validation. Never move a published tag.

## Before production

Record a pass for **each** supported handset, Moto G Pure (`ellis`) and Moto G Play 2024 (`fogona`). Use test phones with the previous stable build and representative saved data.

- [ ] Install the signed candidate over the previous stable version by OTA. Verify the expected version and slot, successful trial and normal reboot.
- [ ] Check saved files, settings, Wi-Fi reconnect and lock/unlock after reboot.
- [ ] Exercise Home, touch, display, audio, networking, sleep and wake. Repeat the checks identified in hardware-sensitive PRs and test fixes for reported regressions.
- [ ] Record results by board and resolve release blockers. For dedicated G Play handoffs, also complete [dual-slot acceptance](fogona-acceptance.md).

## Publishing and hotfixes

With release approval, use the retained RC images and keys for the production dry run. The publisher repackages the image on each run. Compare the board, version and SHA-256 of the slot payload (everything after the 512-byte manifest sector) with the tested RC. Stop on a mismatch. Channel URLs and fresh signatures can differ. Publish with the same inputs using `--channel prod --publish --confirm-prod`. Verify each live bundle against its production feed, recheck the payload hash against the RC and confirm both tags point to the tested commit. Tagging can fail after upload, so follow the publisher's repair instructions if a tag is missing.

| Board | Candidate tag | Stable tag |
| --- | --- | --- |
| Moto G Play 2024 | `os-rc-v<N>` | `os-v<N>` |
| Moto G Pure | `os-moto-rc-v<N>` | `os-moto-v<N>` |

Retire the temporary branch once its fixes are on `main` and the stable tags are verified. For an urgent hotfix, branch from the affected board's stable tag, apply only the needed fix, use a higher version and follow the same release checks. Bring the fix back to `main`.
