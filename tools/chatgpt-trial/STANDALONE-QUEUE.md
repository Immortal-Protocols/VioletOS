# Standalone Violet work queue

Branch: work/phone-git-probe. Only SGL3, direct device tools. Preserve account, apps, data, permissions and both Violet slots. No push/merge. Current authorization permits necessary temporary app-test boots on verified SGL3 with sign-in, work and recovery preserved. No OS slot write, flash or candidate install is cleared until verified fallback, full data recovery, identity and physical owner approval gates pass. Production/platform signing keys, unrelated data, permissions and Shield stay unchanged; ordinary phone-owned owner signing is authorized. Current OS tests are preparation/review/Cancel only. Stage/test changes in host and emulator before a physical app-test image refresh.


## Current state

- Physical SGL3 normal39 RAM build, source346452f4, session6901546710290 at 0x05100000, signed in. Normal test-prompt mode is off. Orbit qaorbit8/history8; C qacnext7/history9; Rust qarustnext8/history5. Only disposable QA projects changed. Both installed Violet slots untouched; active A and both recorded successful/bootable.
- App/chat/history and the narrow OS builder are committed locally through346452f4; other owners’ factory/Store changes remain in their separate branches. No merge/push. Native Tools package contains verified C/Rust assets, initially provisioned by Mac USB; generated app compile/package/install ran on phone.

## Current remaining work and stop boundaries

All primary Python/C/Rust create/edit/approved-install/launch/touch/save/exact-Git-restore/restart cases are physically proven. Current OS code346452f4 includes310 passing Agent host tests; device is normal39 on the same anchored baseline, not a release. The following are individual remaining implementation or qualification gaps, rather than more repeats of those app tests.

| Area | Actual result | Remaining next step / boundary |
| --- | --- | --- |
| First use | User signed in on SGL3; account survives temporary boots. Helper preflight validates locked browser/SDK/initfs artifacts. | Factory provisioning is implemented/isolated-tested on work/standalone-provision (setup.md). Final combined-source and fresh authenticated phone rehearsal remain. Do not log out the user's phone to simulate it. |
| Conversation | Completed ordinary text survives restart, scoped by verified account. New chat clears active scope. | Cross-account/refresh/sign-out races are fake-tested; no live account swap. Completed text retention on sign-out is documented. |
| Search | Actual sourced answer→same app footer; app-request Search, known source and unavailable-page UI checks pass. | Offline cloud turn honestly fails; saved-network rejoin/Retry physically passes. No offline brain. |
| Targeting/input | Exact app approval and ambiguous Open→clarification→correct follow-up pass; Home and Store Ask drafts arrive correctly. | Existing immediate-send/busy-order permutations are host-tested. Store title-only draft is not exact source provenance. |
| Lifecycle/history | Python/C/Rust same-ID repeated edits, saved data, exact executable/source restore, temporary reboot, cancel/double approval and failed compile/retry pass. Offline prepared restore/install/launch also passes. | No Preview stage or build Stop/concurrent-follow-up UI. These need explicit separate ownership/UI work. |
| Failed app | Missing Python module installed, launch failed, reported error→approved exact Git restore preserved count/source. | Error came from QA-only USB diagnostic. No scoped per-owned-launch runtime error reader; proposal is evidence signed-chat/missing-module/RUNTIME-DIAGNOSTICS.md. |
| Native SDK | Existing std/no_std C/Rust tool package qualified physically. Multi-file and Cargo/local-dependency package/launch proved separately. | This phone branch still has the earlier single-source worker. Separate Store-game branch26922fdf implements pinned multi-file/assets builds with worker61e293b3 and SDK687ccd0; awaits combined phone test. Arbitrary build scripts/proc macros remain outside the supported contract. |
| C compatibility | Generic atomic and incbin component proofs pass in isolated emulators, no game rewrites. | Earlier monolithic combined package stays frozen and uninstalled. The separate Store-game SDK/worker component proof is now ready; no claim of its phone rollout until combined qualification. |
| Store/private Mod | Existing independent Store works; helper source-proof demonstrates immutable private workspace from a fake provider. | Store-game owner implemented provenance/import/private identity/multi-file/edit/history in branch26922fdf, with real-game emulator proof (games.md). No combined signed-in phone Store mod proof yet. |
| Tool provisioning | Official Rust downloads and old Git command/library probes pass; current history uses in-process Git objects. | Freshsetup owner implemented normal sealed factory role installation, retry/update and two-boot checks with corrected SDK687 (setup.md). Current SGL3 was host-provisioned with earlier tools; fresh authenticated combined rehearsal remains. |
| Installed-app model | Real Python Ask/Search/isolation/deny/re-ask/allow works; startup and fake cancellation/race fixtures pass. | In-flight live revocation, export/reimport and paired reconciliation unproven. Native samples intentionally capless. Text/search only; images/schema unsupported. |
| Attachments/device controls | Exact app Open works; source contracts audited. | Attachment input/tools and other phone controls absent. Do not simulate absent APIs as broken live tests. |
| Voice | Dictation assessed as a later possible text input. | Live voice/TTS deferred by user; no new live-voice work. |
| OS modification | Signed-in phone note assembly/owner signing/review/Cancel, exact A/B read-only backups, key reboot durability and signing-route audit pass. | Unsigned artifact never applied. Narrow signed-in note assembly/phone-owner signing/review/Cancel and key reboot durability physically pass; full OS source compilation, fresh installed-fallback health/shared-data recovery and pre-write clearance remain required. See current OS gate below. |
| Full rehearsal/performance | Repeated real lifecycle, cold/warm Cargo timings and safe failures measured. | No fresh shipping first-use/full Mac replacement claim; above missing contracts and OS gates remain. No stress test against personal data. |

Historical milestone sections below retain chronology. Their earlier WIP descriptions are superseded by this current table and the final normal39 evidence and separate-owner ledgers.

## Milestone ledger

- 5ecd2238: completed streamed tool calls preserved/deduplicated; metadata-only live diagnosis.
- 1b8ad0ab: /data/agent.projects ownership fixed, pairing file preserved.
- 612250dc: approved real Git history and exact Python restore; physical reboot durability.
- 7269ff65: imported fixed C/Rust build worker.
- c55b9b9f: signed-in phone C create/build/install/launch/touch proof.
- 10dd84b9: signed-in phone Rust create/build/install/launch/touch proof; C/counter/Git preserved.

Update this file after each new milestone with exact device/emulator/host coverage, evidence, blockers and next action. An audit is not proof of a working UI path.

- OS artifact milestone: phone-only image assembly/readback passed with prebuilt kernel/services inputs; signed-in OS orchestration and full source rebuild remain unproven. No updater invocation.

## Completion checks for every path

Use the actual signed-in Violet UI with the Mac companion unavailable. Distinguish USB observation from setup or execution by a host. Record exact build, starting state, expected and observed behavior, evidence, remaining dependency and next action. Use a disposable project or emulator for disruptive cases. Mark each line passed, partial, failed, blocked or deferred with a reason. A successful component test leaves the user flow open.

- [ ] Fresh setup using only shipped tools. Browser available, sign-in handoff, relaunch and normal restart. Simulate expired login, refresh, cancellation, account separation and recovery without signing out the user's phone.
- [ ] Start from Home and inside an app. Try an explicit target, ambiguous name, two similar projects and switching apps mid-request. Confirm correct app identity throughout and no change to the other project.
- [ ] Test follow-ups during a build, cancellation before and after approval, repeat taps, delayed replies, app backgrounding, screen lock and resumable progress. Each request produces at most one intended action.
- [ ] Search, check cited result against source, use it in an app, verify displayed data. Test a known URL, unavailable page and offline retry. Confirm local app launch and history work without internet.
- [ ] Use a disposable picture and text attachment in a project, verify output and restore. Test missing files, unsupported inputs, long names, non-English text and multi-file assets.
- [ ] For Python, C and Rust, create via chat, inspect preview where available, approve, verify installed bytes, open and interact, save data, edit twice, reopen, restore earlier and latest versions, confirm saved data and stable identity after restart. Check stale edits, compile failure, correction and duplicate installs.
- [ ] Real Store game through chat. Download matching source, preserve original, edit private copy, build, install, play, restore. Include nested source, missing source, generated assets, dependencies and offline cached source. Check updates leave the mod intact.
- [ ] In isolated fixtures test low space, full app slots, interrupted download, interrupted install, missing module, denied permission, app crash, failed build and tool update rollback. Check previous good version, clean temporary files and actionable retry. Keep Shield enabled.
- [ ] Test installed app requesting model help, scope and revocation, allowed and declined phone actions and local-only export/reimport. Simulate paired/standalone transitions, project ownership and transcript continuity without altering a live pairing. No external publication.
- [ ] OS change through chat, show diff, build and verify candidate with existing supported signing flow. Verify fallback image, shared-data compatibility, backups and recovery plan first. Report overwrite boundary before writes. When cleared, Try, confirm changed behavior and identity, Go Back, verify old system and data, retry, Keep and normal restart. Simulate failed boot and interrupted update in emulator. No unsigned installs.
- [ ] Measure cold and warm build times, storage growth, memory pressure, repeated edit cycles, cleanup, UI responsiveness. Compare real-device results with emulator. Record which tools still require Mac provisioning.
- [ ] Final full standalone rehearsal from first use through search, creation, edit, history, restart and recovery on one coherent build. Inventory remaining Mac dependencies and explicit deferrals including live voice. Revisit earlier blockers after each fix.

Continue with the next feasible item after each milestone. Update evidence here and report actual user decisions promptly. Do not wait on a blocked stage when other checks remain.

## OS installation/recovery stage — not cleared for writes

Current normal34 clarification: exact A/B identity/backups are complete (os-mod-research/READINESS.md and slot-image-identities.json). A security1 is active, B security19 is distinct, both successful/bootable. Neither installed image includes the current standalone Agent. RAM update-storage refusal is the intended image-stamp gate. Owner key-ID3 carries its own public key and uses physical per-manifest approval; no production key is needed. Fresh installed fallback health and shared-data backup/compatibility remain unqualified. The historical checklist below is a plan, not permission for writes; identity/backup portions have been completed read-only.

The phone-built note artifact is unsigned, has not booted, and is not an installation candidate. The initial kernel/services template was host-built. No owner signature, signed-in OS tool, candidate qualification, exact fallback-image identification or shared-data backup/recovery validation exists for this candidate.

Before any slot write:

1. Identify SGL3 and the *running installed* Violet slot independently of the temporary lab20 boot. Current temporary boot health and successful A/B marks do not prove the exact installed fallback contents. Obtain read-only image identity, board/firmware compatibility, both slot geometry/health, and recovery evidence. No slot-read reboot or backup-image boot has been done for this new research.
2. Preserve the exact current temporary signed-in lab image (build/fogona-direct/boot.img from lab20 evidence), its source revision/tools and verified reload/recovery route. Its session is not itself installed in either slot. Account, app data and Git histories live in shared data; image rollback will not restore their contents.
3. Establish backup and restore of relevant shared data without exporting account secrets into logs or chat. First candidate must be data-neutral, same security version, no schema/key changes. Verify old/new shared-data compatibility.
4. Produce a genuine candidate from audited/pinned source and inputs; reproduce baseline; inspect changed files/diff; run host/emulator boot, app, permissions, recovery and update interruption tests. A release-note image assembler proof is not full source compilation or a successful boot.
5. Prepare and verify the candidate through the existing supported owner-signing route, with private owner key outside model/project access, matching board/version/hash and physical key-code approval. No signing-key change or production key access is authorized. Current artifact has no VOT1 owner signature and must not be installed unsigned.
6. Report exact overwrite boundary: the inactive Violet boot image and its update manifest/bootability metadata would be replaced. The active known-good Violet image must remain untouched. Both share data; any migration/write there affects both. An installed fallback can differ from the current temporary lab image, so neither may be assumed to preserve all trial features.
7. Only after the above is reviewed/cleared: physically approve **Try it first**, verify opposite slot, exact image/source identity and the visible change, touch/Home/network/account/apps/saved data. Do not Keep automatically.
8. **Go Back** / restart: prove old known-good Violet returns with expected image identity and shared data intact. Reconfirm signed-in lab recovery separately if lab features were not installed.
9. Repeat signed Try, physically **Keep**, then normal restart and confirm it stays on the new system. Record slot metadata and recovery route. Failed boot/interrupted update tests first run in emulator; no destructive handset fault injection is currently authorized.

Current action: build-only artifact evidence is complete; all installation gates remain open. Continue native lifecycle and other safe standalone tests.

### Native lifecycle live ledger (lab21, WIP code)

- Host: 265 Agent tests pass, two pre-existing ignored. Added exact C/Rust Git executable/source restoration interoperability and stale binary/history rejection. Existing Python Git tree format remains compatible.
- Physical C qacnext: signed-in chat read and updated the same installed package from Color Squares to C Counter One. Install succeeded; count zero→two via two taps; Home reopening shows two. Current test is second edit to C Counter Two with same count file. Git exact restore and Rust lifecycle still pending.
- Current physical temporary image: lab21; USB session 6436467534738. Account survived the app-test boot. OS Artifact build-only files remain, no updater used. Exact lab20 recovery image preserved under build/recovery-lab20 with verified SHA receipt.

### Native second-edit blocker and runtime fix

- C Counter One remained qacnext and saved count two. The second edit was correctly refused: native verification saw a mismatching executable digest after launch.
- An independent capless public-file audit found expected SHA cb01b541... exactly matches the first 13,694 bytes, while read() returns 16,384 bytes after caching. No executable corruption was found: page padding was exposed beyond logical EOF.
- Fixed runtime/open/memory.rs FileObj to retain logical byte length and clamp cached reads to it. Regression fails before and passes after; full host integration passed 909 active tests (4 KiB) and 1,093 (64 KiB), two pre-existing ignored in each. Separate local commit b72aebe9. Exact hash guards remain unchanged.
- Rebuilding temporary app-test image for physical confirmation, then resume second C edit and exact Git restore, Rust lifecycle and rest of queue. SGL3 remains on lab21; a small Native Audit QA tile was added (30 installed apps total), reading only the two public QA program files/metadata. Sign-in and saved data preserved.

- Physical EOF fix confirmed on lab22 (session6457563588967): after launching qacnext, read returns exactly13,694 bytes and expected/actual hash cb01b541...match. C saved count remains2 after the temporary app-test reboot. Evidence signed-chat/native-lifecycle/eof. Retrying second edit through signed-in chat now; no native guard weakened.

- C primary lifecycle passed physically after EOF fix: same qacnext package, two edits (Counter One +1; Counter Two +2), data2→4, cancel restore keeps3versions, background/other-app switch keeps pending target, exact earlier ELF SHA matches original, earlier restore4→5, latest restore5→7. One Home tile. Orbit Counter control remains7. Double approval tapped on latest restore; checking final count5. Evidence signed-chat/native-lifecycle/c. Rust lifecycle next; broader error cases/restart still open.

- Confirmed final C Git count is five after the double approval tap. Physical C remains Counter Two, saved seven. Python control remains seven. Rust persistent-counter edit failed in old TinyCC linker (normal core panic symbol unresolved); no install occurred. Its failed-build request stayed busy. Temporary diagnostic lab23 boot is healthy, account preserved, using literal-only phase markers to distinguish subprocess drain from follow-up HTTP. Normal Rust rustc/rust-lld/sysroot upgrade and error-pipe recovery are under separate emulator qualification, not yet installed. No OS artifact applied.

- Failed C compile passes real chat recovery on lab23: missing header error, worker/drains/joins complete, error reaches model and reply returns; no install card. Follow-up Open approval launches same qacnext Counter Two with saved seven. Fixed phase diagnostics are removed from source again, pending coherent rebuild. Evidence native-lifecycle/failure.

- C failure→valid recovery fully passed via signed-in chat: read current source, compile unchanged good source, Install same qacnext, Home reopen saved seven. No Mac app build/package/install involved. Native lifecycle saved locally34709966; normal Rust tool upgrade remains separate. Read-only interrupted-install recovery review delegated, no extra phone owner.

- Search→same Python app proof: qaorbit footer Rust1.101.0, count7, exact independent official stable manifest match; contextual follow-up cites real official release announcement and independent fetch confirms. Phone still renders Markdown links as text. Evidence signed-chat/search-into-app.
- Interrupted-install review found native registry/history handoff and killed-writer Git lock gaps. WIP now checkpoints verified previous ELF before replacement and preserves/reconciles a private pending native record only against exact installed source/metadata/program and expected Git head. Host fault fixtures pass through pre-install, post-bundle, post-history and repeat cleanup; changed refs or unresolved writer lock remain refused. No unconditional lock deletion. Physical qualification and exclusive crash-writer lock recovery remain open.

- Lab24 physical coherent image: account retained, C/Python7; signed-in real source/history reads succeed with actual sealed-metadata checks (C6,Python4 versions). New native pending install path restored exact CounterOne, sameqacnext, Home7. Evidence native-lifecycle/recovery24. Physical interrupted-power/write fault is not claimed; host staged-state tests cover handoffs, and stale writer lock remains unresolved.

- Physical std Rust first and second edits pass on lab25: sameqarustnext, std::fs/no no_std independently confirmed, exact362160-byte program/receiptSHA2667d1e9...match afterlaunch; count0→2, pendingInstallbackgroundchange2→3 preserved acrossupdate, CounterTwo3→5. Initialnetworkerror recovered usingRetry beforecompilerexec. Restore/reboot stillpending. Evidence native-lifecycle/rust-std.
- QA-harness incident corrected: navigation overlapped typing, finaltap changed only Orbit QA counter7→8. UnsentQA draftdiscarded; host advisoryinputlock nowcoversgestures andatomic focus/type/send. No productbugclaim. Latestcontrols COne7,Orbit8,RustTwo5.

- Standard Rust signed-in lifecycle passed on SGL3 lab25: same qarustnext using std::fs, two edits with data changed while approval pending, exact One/Two Git executable restores independently hash-verified, double approval yields exactly five versions. Saved Rust8/C7/Python8 survive unchanged-image lab26 temporary reboot. Account/history readback verification follows. Exact lab25 recovery artifact preserved, no account data copied.
- Coherent app-model/recovery/Cargo compatibility sources imported only locally: combined Agent293pass2ignored, existing net integration15 and lifecycle13 pass both page configurations. App-model and startup-recovery functionality remains host-only until next temporary image boot. No pushes/slot writes.

- Physical unchanged lab26 signed-in readback confirms Rust5/C7/Python4 Git versions. Lab27 coherent temporary image now healthy (USBsession6620676821046), account retained. App-model actual signed-in chat creation test in progress. Original lab25 and coherent lab27 artifacts/receipts preserved.

- Coherent full existing host integration suite passes both page sizes: see build/native-chat/coherent-all-integration.log (all active tests, two pre-existing ignored per run). No new CI/QEMU suite.

- Real full-slot test: new Model Help install refused cleanly at30 apps; same-project Orbit update succeeded at full capacity preserving count8/footer. Ask raised trusted llm consent; USB refused protected screen/input as designed. Physical owner approval is required for live installed-app inference, no bypass. Request timed out without approval; other safe work continues.

- Normal-image durable text exchange completed on lab28 (marker copper meadow), no storage warning; source fea3a411 passes301 active Agent tests. Next temporary boot uses documented marked nonrelease USB-prompt bench image, expressly authorized for disposable test-app approvals only, then restores preserved normal lab28 image. No credential/passcode screens or slot writes.

- Physical installed-app route: Orbit Ask returned forty two before Agent UI opened after boot; sourced Rust lookup matches official manifest; marker isolation returns unknown, public-source AST confirms no marker embedded and one model API call. Durable Agent exchange/recall survives temporary reboot. New per-app LLM switch and shared accurate prompt wording pass127 Settings tests / compositor164+176 tests (helper); live revoke/reask pending.
- Physical offline Cargo from read-only preinstalled QA tools: first17.855s, warm7.025s, fresh workspaces; exact359048byte program matches emulator. Phone packaged capless same-nativeaudit candidate; no auto-install or mutable execution. Shipping tool provisioning and model-facing multi-file/Cargo orchestration remain distinct gaps.

- Installed-app permission lifecycle proven on physical marked bench: allowed state shown, Off blocks new request, On reasks, explicit Deny denies, reset/reask/Allow completes real model reply. App Search’s actual web_search_call=true captured via boolean-only trace and sourced current result independently matched. Active in-flight permission cancellation remains open source gap.
- Cargo exact phone candidate export/full hash verified; unchanged same-slot installer transport then phone read-only program execution prints CARGO-LOCAL-DEP-PASS42. Mac did no compilation/repackaging, but final installer transport was host-driven (not signed-in chat orchestration).
- Normal non-test temporary lab31 restored healthy on verified SGL3, USBsession6676019986864, usb_test_image0, no faults. QA trace/Cargo hook removed from source and normal image. Sign-in/app/data checks continuing; no slot writes or credentials handling.

- Normal31 Rust failure/recovery/cancel completed: actual unclosed-delimiter error, subsequent unchanged existing qarustnext builds and offers correct Install, Cancel preservesRust5/C7/Python6 versions; qaerrorrust absent from saved projects. New chat cleared old marker context. Ambiguous target and explicit open checks continue.

## Latest normal32 / OS readiness

- Normal32 (997ab908) temporary boot passed. Exact recovery boot SHA0e80873f...0d1bd preserved. Ordinary signed-in chat retained; no action offer replayed. Fresh `open counter` still produced local canned not-found rather than clarification. Source confirms open_app dispatch leaves the model before UI exact-match validation, so a prompt-only instruction is insufficient. This remains a real targeting gap; no fuzzy selection added.
- Read-only Settings Updates reports system security version1 and unavailable update storage. Board source intentionally rejects OTA from a RAM image whose FGIMAGE1 does not match the installed active slot. This is expected and must not be bypassed.
- Owner key-ID3 manifest carries its own public key, approved physically per manifest. Production signing key access or fixed owner-key enrollment is not a fundamental blocker. Current note artifact is unsigned and on-phone signing/handoff is not implemented.
- Read-only installed-slot audit attempted; host pkg-config/libusb input was missing before the diagnostic boot. Exact normal32 restored healthy (session6726269587270). No slot reads/writes or raw data export. Resolving cached USB_ROOT; actual installed A/B hashes remain unknown. Detailed gates: evidence os-mod-research/READINESS.md.
- Combined atomic/incbin SDK is frozen off-phone:521011200B SHA180fc61890a84f8318f21a7df1179844ddaec44fcbbd08903a905525d4e86d56. Component atomic and incbin guest proofs pass individually. Combined normal emulator install hit Storage write failures before compiler tests, so combined package is not claimed tested. Old proven std SDK remains installed on SGL3.

- OS read-only inventory completed. Dedicated Violet data ownership; UFS bootLUN1; flags unchanged Aactive/bothsuccessful/bothbootable. Both96MiB boot partitions backed up without private-data reads. Valid self-hashed A security1/payload19,017,728B SHA c96e98d5...63e2dd; B security19/payload18,956,288B SHA a419bed3...113568. From installed A, OTA would replace distinct B19. Exact normal32 restored healthy session6731777883815. Public receipt os-mod-research/slot-image-identities.json; full readiness report updated. Fresh installed-fallback boot and signature/build integration remain unproven; no slot writes.

## Completion-case status (updated through normal34)

| Check | Result | Concrete remaining work |
| --- | --- | --- |
|1 First use/auth|Partial physical + host fixtures|Current image was lab-provisioned. Fresh shipping kit/browser provisioning needs a blank isolated rehearsal. Real logout/account swap intentionally avoided; refresh/account races covered with fakes.|
|2 Targeting|Primary physical pass|39b43670 normal33 resolves ambiguous request by asking among actual counters; follow-up offers exact C One and approval opens saved7. Explicit targets and pending-action background switch previously pass. No fuzzy target selection.|
|3 Concurrent/cancel|Partial|Install/Restore cancel, background target and duplicate approval pass. Chat UI has no build Stop/concurrent follow-up path; that requires distinct UI/work ownership work.|
|4 Search/app|Primary physical pass; partial negatives|Official release verified and rendered in same persistent app; installed-app search telemetry confirmed. Unavailable-page UI check and physical offline/reconnect restore/Retry pass; no offline brain is claimed.|
|5 Attachments|Blocked by absent input contract|No attachment project tool/UI exists in this trial; multi-file assets outside current source-string API.|
|6 Python/C/Rust lifecycle|Primary physical pass|Same IDs, saved data, two edits, exact Git restores, reboot and failure/retry proven. No Preview stage in standalone UI.|
|7 Store game/chat|Blocked by absent import/project API|Tool-only real-game proofs are separate. Parent assigned focused generic project/Store design to helper; no per-game rewrite.|
|8 Failure/provisioning|Partial|Full slots clean refusal and same-ID update, compiler errors/retry, permissions and host interrupted-install checkpoints pass. Combined SDK emulator install has real Storage-write blocker; no phone rollout.|
|9 App model/ownership|Physical Ask/Search/scope/deny/reask/allow pass; partial parity|In-flight revocation, export/reimport and paired/standalone reconciliation not proven. Native capless apps cannot request model directly.|
|10 OS lifecycle|Build-only and read-only inventory pass; installation gated|A/B exact images backed up; signing route understood. On-phone signing/chat handoff, fresh fallback health, shared-data compatibility and signed Try/Keep/Back remain gated.|
|11 Performance|Measured actual Cargo builds and repeated lifecycle|Cold17.855s/warm7.025s fixed physical sample; full stress/memory/storage-growth matrix not measured. SDK/browser first provisioning still Mac-driven.|
|12 Full rehearsal|Partial, not shipping claim|Coherent normal image runs preserved app/chat/history/model routes. Fresh first-use, missing capability implementations and OS gates prevent full autonomous Mac replacement claim.|

-39b43670 physical normal33 targeting closed: fresh `open counter` asks among actual Orbit/C/Rust Counter titles. Follow-up C Counter One offers correct Open card; approval launches existing qacnext at7. No fuzzy resolver, install or counter tap.302 Agent host tests pass. Current normal33 bootSHA5faf8587600ad17dce824bd06002f04d1e775672c8624a5c0dea7ad4e947cd95; source/artifacts preserved build/recovery-normal33. Session6736219831313; both installed slots untouched.

- Normal33 negative web UI check: nonexistent example.invalid returned inaccessible/no invented contents; follow-up official Rust search returned the release/date sources. No extra fetch telemetry enabled for the negative turn, so only UI outcome is claimed. Raw link markup remains. Next actual failure test is a deliberate missing-module import in disposable qaorbit followed by approved exact Git restore/data check; no unrelated app changes.

- Normal33 missing-module failure/recovery: disposable qaorbit same-ID update installed via real signed-in chat, opening from Home logged exact ModuleNotFoundError missingqamodule. Follow-up read Git and offered Restore card; approved exact prior-version restore and installer confirmed same qaorbit. Saved-count/source-hash verification now in progress; no unrelated apps changed.

- Missing-module exact recovery verified physically: same qaorbit opens at8, one Home search result. Existing on-phone Native Audit reads3998B source SHA a13cc94c405f7f47c3e7517113fa1c7ef8fb36334e277649e341750ead22fdf5 matching the pre-test baseline. Neither edit nor restore used host build/package/install. Final signed-in Git readback confirms8 versions and no missing import; expected two versions only. Evidence signed-chat/missing-module.

- Final missing-module test readback:8 Python Git versions (6baseline +1bad import +1exact restore), source missing import absent, count8 and pretest3998B hash restored. Phone normal33 atHome, signed-in, no pending action. Concrete remaining runtime-diagnostics gap: failed app silently returnsHome; module error was USB-observed and user-reported to chat, because no scoped runtime-log tool exists in the standalone API.

- Small adjacent entry-point fix d9aa0d08: standalone now consumes the existing built-in .faceplate-ask draft and .faceplate-send immediate-send contract, using Composer’s existing reader. Requests remain queued while signed out/busy/approval pending/unsent draft; send precedence consumes both to avoid replay.303 Agent tests pass. Normal34 hardware build prepared, exact artifact preserved (bootSHA8bba502681f2deecf9bb4a5711d092dd5d909d4925c1316906dfc04940e81381), temporary boot underway for actual Home Ask QA. Store import/build remains absent; this is input routing only.

- Normal34 Home Ask entry passes physically: stable HomeSearch QA question→AskViolet→exact draft in standalone→manual Send→fresh account/tool reply8 saved Git versions. This also verifies the failed-app edit/exact-restore history survived another temporary boot. Prior completed QA text restored, sign-in intact; no slot writes. ActualMissionsautoSend not intentionally invoked; ordering/busy/draftguard coveredhost. Evidence signed-chat/handoff.

- Final normal34 post-handoff control: approved Open Orbit Counter reopened same restored app at8 with original controls/footer, then Home. No pending action, account retained, sourceSDK unchanged and both installed slots untouched. d9aa0d08 source +303 tests +actualHomehandoffclosed. Currentexactrecoverybuild/recovery-normal34. RemainingStore/workspace and runtimeerrorreader gaps documented, no broad contract changes made.

- Actual Store detail Ask handoff also passes: Weather Agent key→TellmeaboutWeather draft, noautoSend. Cleared draft via keyboard, Home. No Store app install/import/build. Source provenance and multi-file Mod contracts still absent; this proves only the common input adapter. d9aa0d08 physicalHomeandStoreUIpathsclosed,303hosttests.

- Offline/reconnect actual path: online-prepared C2 exactRestore retained through SettingsDisconnect, approved/installed locally, Home launchedsameqacnext7/+2whilecloudquestionfailedwithCan’treachOpenAI+Retry. RejoinedsameSavedWifiwithoutpassword/Forget, oneRetryreadC8versions. ExactpretestC1RestorethenapprovedandInstalled. FinalbaselineELF/count7/history9 verification running; networkalreadyoriginalconnectedstate.

- Offline/reconnect CLOSED on normal34: cached exact C2 restore approved offline, local launch retained7; fresh cloud request honestly failed. Same saved Wi-Fi rejoined, one Retry read8 Git versions. Exact C1 restore approved, Home retained7, Native Audit verified baseline ELF13694B SHA cb01b54189d52f6b38850e3d6338aaa8173ea3a9f4b59c7c01460254400bb296 and exact source. Fresh tool readback9 versions, exactly two restores. Rust/Python controls unchanged. Left Home/network connected/signed-in/no pending action/draft empty. No reboot/slots/permissions/Shield/host build or packaging. Evidence signed-chat/offline/README.md.

## Standalone OS milestone —346452f4 / normal39

Actual signed-in Home→Ask request prepared the harmless note Violet OS QA marker, with exact visible diff, phone-owned owner signature and22,925,312-byte boot SHA df8d45ee738b93ee406cd09f99e6211d91a28b8ad5f9dc3f5f0eb4df594dbd35 matching independent host reconstruction. Cancel kept baseline decoded-files SHA ea71de2c1e250b048246acbac781cce3bf3af95d7b793224e230029e09b499fb and note null. Fresh same-baseline temporary reboot repeated exact image/key code929D–E593; canceled again. C/Orbit/Rust saved7/8/8 and Git9/8/5 unchanged. Prepared-device proof, not first-use or full source compilation.

Source commits74aa9231,9caa3f8c,53bd8d56,a5bc9efc,346452f4; no push/merge.310activeAgent tests,7OS cases,3staging+2builder tests andmanualreal-kit fixture pass. Existing shipped-source OTA20×2/Try12×2 host cases pass. Embedded fresh-builder reserved span works without runtime/loader/Shield changes; default image layout is unchanged unless opt-in. Earlier ramdisk prototype did not qualify and is superseded.

O3/O4 remain blocked: no supported complete large-volume data backup/restoration route, fresh installed-fallback/data qualification or cleared pre-write boundary. A/B boot backups alone are insufficient. Read-only report standalone-release/os-recovery-audit.md; physical proof os-mod-research/phone-chat-proof/README.md. New recovery platform work needs its own scope/fixture qualification. No OS slot writes/actual Try/Keep/GoBack. Final combined source must regenerate its kit/anchor; old source346kit cannot be treated as a later Store/provisioning baseline. Current SGL3 Home/healthy/USBtest0/signed-in/no pending action.
