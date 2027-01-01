# Direct ChatGPT on Violet

This developer branch starts from current main and restores the previous direct-login experiment. The phone runs its OAuth client, calls the public Responses endpoint and owns the chat and app source. In emulator development the Mac relays raw network packets. The physical SGL3 tests use the phone’s own network; USB observes and drives the screen. The Mac supplies no ChatGPT credentials or model execution.

| Capability | Current implementation | What remains |
| --- | --- | --- |
| ChatGPT login | Pinned browser and account connection verified on the SGL3 phone | Separate factory provisioning implementation is emulator-tested; final combined fresh authenticated rehearsal and broader accounts remain |
| Text conversation | Physical signed-in streamed replies; bounded account-scoped completed text survives temporary boots, explicit New chat clears it | Full conversation feature parity and broader accounts; real user logout/account switching intentionally not exercised |
| Web search | Phone chat sourced answers, official Rust result used in the existing counter; installed-app live search separately confirmed | Broader accuracy, offline/canceled network cases and working rendered links |
| Create an app | Signed-in phone chat created and installed Orbit Counter | Broader app and dependency coverage |
| Edit an app | Repeated same-package edits and saved count verified on SGL3 | Broader app coverage |
| Install | Approved disk-backed bundle installation verified on SGL3 | Broader failure and recovery qualification |
| Project history | Real Python/C/Rust Git objects, exact source/metadata/native ELF restores after approval; data and identity survive reboot | Broader project sizes; physical interrupted-power qualification (host recovery fixtures pass) |
| Original protection | Only matching phone-owned installed source can be replaced | Store source import and private fork setup |
| Native games | Physical signed-in C and standard-library Rust same-project edit, exact Git restore, data and reboot continuity; emulator multi-file/Cargo components | Model-facing multi-file/dependency orchestration, broader real games and shipping tool provisioning |
| Voice input | Prior Whisper Tiny/Base emulator probes exist | Microphone, model packaging and dictation integration |
| Spoken replies | Existing phone audio output | Local TTS engine and model integration |
| Device actions | Explicit Open card | Other shared phone tools and app APIs |
| Store | Built-in phone Store works independently | Model source retrieval, release verification and mod fork registration |
| App model calls | Physical Python Ask/Search succeed without opening Agent first; separate context, Settings deny/re-ask/allow and trusted approval proven | Images/schema unsupported; native apps remain capless; in-flight revocation and real account transition coverage |
| Device controls | Native phone control functions already exist | Expose them through the same model tools and confirmation semantics |
| OS development | Signed-in phone-owned note image assembly/signing/review/Cancel and key reboot durability; same image SHA as independent host reconstruction; A/B read-only backups/identity | Full OS source compilation, installed fallback qualification, complete shared-data recovery and authorized signed Try/Go Back/Keep |
| GitHub publication | Phone has network access | Separate GitHub authentication and publication tools |
| Memory | Up to7 whole completed ordinary text pairs /64KiB, private issuer+verified-account scope; physical restart and New chat checks | Structured tool/action payloads intentionally not persisted; broader cross-account UI tests remain simulated |
| Mac continuity | Existing pairing path remains selectable | Reconcile direct-phone and Mac history/project ownership |

OpenAI's current direct sign-in flow supports text, image and file inputs. Its transcription API and audio/video inputs are unavailable on this route. Voice therefore needs local speech models or a separately authorized speech provider. No copied Mac credential can establish a phone-owned login.

The existing CPython runtime lets a model produce an executable phone app without a compiler. This establishes one real app-creation path. Reproducing the Mac's Rust/C/game builds requires a native ARM64 compiler plus sysroot, build tools and package dependencies, or a separately designed remote build service. That is still substantial work.

Sources checked on December 28, 2026

- [Registration and sign-in](https://developers.openai.com/siwc/token-sharing-open-source/sign-in)
- [Models and inference](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference)
- [Preview limitations](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations)

## Verification so far

The restored authorization, streaming, project source and bundle tests pass on the host. A separate public-endpoint test successfully fetched OpenAI signing keys and received the expected 401 from an unauthenticated Responses request. The archived browser's full SHA-256 matched its saved checksum before reuse.

The new AArch64 emulator booted, joined its simulated Wi-Fi network and reached the ChatGPT choice through Settings. The Continue button launched the pinned browser and the system's Internet approval. The browser connected to auth.openai.com and downloaded HTML and authentication scripts. It remained blank for roughly three minutes and reported an async-script timeout, then rendered the real ChatGPT sign-in form with email, Google, Apple and Microsoft choices. The slow first load needs attention. No account credentials were entered. Successful consent, direct inference and live web search remain unverified pending the user’s normal sign-in.

An independently prepared Python counter bundle installed and launched in that same emulator. That verifies the runtime can run the kind of app proposed by the new tools. It does not verify a live model generated it or exercised the Agent's Install card. An update was accepted by the installer, but reopening and saved-state verification did not complete cleanly. Those remain open checks.

All 487 active host suites and the 12 direct-client tests passed, and the 32-bit system suite completed successfully. Two suites were skipped by the host runner. The AArch64 power/lock scenario failed during the full local loop, including a run after the extra trial emulator was stopped. This is unresolved. The isolated branch should remain a draft until that check and the live account path are established. Host results and successful app launch alone do not make it ready for integration.

## Native compilation feasibility

Separate manual probes now demonstrate actual source compilation inside Violet's AArch64 emulator. Native TinyCC compiled C, and official native Rust 1.98.0 compiled a `no_std` Rust program. TinyCC linked both guest-generated outputs. Their exact exported ELF bytes were checked against guest SHA-256 values, packaged without recompiling, installed normally and executed with the expected exit status 37. The Rust program also printed `RUST-GUEST-EXECUTION-OK`. Python's compile/execute control passed.

No OS policies were changed: `/data` execution stayed denied. Rust's temporary output had to be placed inside the app's existing data directory. These are feasibility results, not full Mac build parity: Cargo, the full Rust standard library, the Violet SDK, large games and physical handset compilation remain untested. The Mac test harness still packages and installs the exact guest-produced outputs. See [compiler probe results](compiler-probes/README.md).

## Signed-in SGL3 follow-up

The real phone connected to the user's own ChatGPT account and created a disposable Python counter through chat. Installation, Home launch, touches, source readback in a fresh chat and repeated in-place edits worked. Count persisted while the same package changed its button behavior and appearance. Sourced web answers and follow-up context also worked. No Mac companion or desktop app packaging was used for that workflow.

The direct response parser had ignored completed tool calls delivered through output_item.done when terminal output was empty. This was confirmed with metadata-only diagnostics, fixed and retested. Source storage moved to the Agent-owned sibling /data/agent.projects, preserving the pairing file. Diagnostic logging was removed from the test image.

Local Git history uses the existing SHA-1 and compression libraries to write standard bare Git objects. Host tests verify desktop Git fsck/show interoperability, exact source and metadata recovery, parentage, stale/locked references and corruption handling. Restore preparation is separate from installation and requires a Restore tap. It validates the current project digest and history head before replacing the same package. Saved app data is excluded from history. Native build tools and Git network operations remain outside the direct chat tool set.

On SGL3, a confirmed update recorded the existing counter baseline and edited version as real Git commits. Both survived a temporary reboot with sign-in preserved. Canceling Restore recorded no version. Approving Restore reinstated the original exact source and title while keeping count six. A second temporary reboot retained all three commits, with matching original/restored source hashes. Home reopened the same package at six, and its restored Add One button produced seven. All 262 Agent host tests passed, with two existing tests ignored. These results cover the disposable single-file Python counter.

## Signed-in native C follow-up

The native build worker now connects to direct phone chat through `native_c_api` and `prepare_c_app`. A separate capless Native Tools package owns the compiler and its private working files. No model-selected paths or build flags are accepted. The worker only compiles; Agent verifies its ELF/hash receipt and shows an Install card. Approval rechecks that the package is new, uses the existing disk bundle installer, and compares installed program bytes to the prepared ELF.

On SGL3, ChatGPT created Color Squares (`qacnext`), the phone compiled and installed it, Home launched it, and touching swapped its blue/green squares. Orbit Counter still reopened at saved count seven. The first C sample installed but exited at launch; explicit framebuffer field indices were missing from the supplied SDK wording. The wording was corrected and a fresh sample succeeded. The exact first generated-code fault was not independently read back.

Native support is create-only single-file C for this proof. Native source is preserved in its bundle and a separate Agent-owned registry, not yet in Python Git history. Rust, native editing/restore and arbitrary OS development remain outside this tool set. The Mac initially provisioned the separate compiler package, but did not compile or package the generated C app. Agent host tests: 263 passed, two existing ignored.

## Signed-in native Rust follow-up

The same fixed worker now supports direct chat through `native_rust_api` and `prepare_rust_app`. A language enum selects the existing C or Rust worker mode and records the correct source filename/metadata. On SGL3, the signed-in model generated Rust Colors (`qarustnext`), the phone ran Rust and TinyCC successfully, Install was approved, Home launched the exact verified ELF, and touch swapped red/yellow squares. Existing C Color Squares reopened; the Python counter remained at seven and its prior Git history remained present.

This proves new single-file no_std Rust with musl FFI, not Cargo/std, dependencies, native editing, native Git restore, multi-file games or OS builds. The combined C/Rust compiler package was initially provisioned over USB (385,220,608 bytes); generated app compilation, packaging and installation stayed on the phone. No protection was weakened or permanent slot changed. Agent host tests: 263 passed, two existing ignored.

## Native lifecycle follow-up (local 34709966)

C and Rust snapshots now preserve exact source, executable and metadata as ordinary local Git objects. Agent-owned source/installed metadata/executable hashes are checked before an edit, and approval pins both current project content and history head. Python keeps its earlier Git tree format. Native restore uses the saved executable directly and preserves app data.

Host: 265 Agent tests pass, two existing ignored, including desktop-Git verification for C/Rust exact executable restores and stale content/history rejection. Physical SGL3: C Counter One and Two update the same qacnext, data persists, exact earlier/latest Git restores work, cancellation does not restore, double approval performs one action, switching to another app retains the correct pending target. Missing-header compilation returns the real error through signed-in chat; a subsequent valid same-package rebuild/install succeeds and Home opens at saved seven. Python control remains seven. Evidence is signed-chat/native-lifecycle.

The first Rust persistent-counter edit exposed old TinyCC-linking limitations for normal core panic routines. No update was installed; the original Rust Colors remains. Normal rustc/rust-lld/sysroot support is being qualified separately in emulator. Native Rust lifecycle is therefore not yet physically proven. Interrupted installer/history writes, full fresh setup and full parity remain open; this is not a shipping claim.

## Standard Rust and recovery follow-up (local trial)

Normal rustc/LLD with full matching sysroot now compiles standard-library Rust on SGL3. Signed-in chat edited the same qarustnext twice, preserved data changed while Install was pending, and restored both exact Git executables without rebuilding. Independent installed-file hashes matched original receipts. Double Restore approval produced exactly five versions. After unchanged temporary image reboot, Rust retained eight, C seven, Python eight with the searched release footer; signed-in read-only history returned Rust5/C7/Python4 versions.

Tool setup still came from host USB. Current inert native-tools package is521273344bytes; all retained compiler/sysroot files match the qualified package. No source-build shipping/first-use claim. Local installed-app model backend, exclusive listener ownership, startup ref reconciliation and configured background startup have host tests and a new temporary image; live app-model QA is next. No OS candidate applied or slot writes.

## Latest consolidated qualification (normal32 and isolated tooling)

The preceding follow-ups are historical milestones. Current SGL3 state: normal34 RAM image, sourced9aa0d08, existing app controls Orbit8/C7/Rust8 with Git8/7/5. Sign-in is preserved; no slots written. Normal32 exact recovery is retained independently. The original full std tool package remains installed; combined atomic/incbin tooling is held off-phone.

- Actual signed-in bad Rust syntax returns a useful compiler diagnostic with no pending install or saved project; a good existing project rebuild follows successfully and can be canceled. Native/Python data and Git controls stay intact.
- Installed-app model Ask returns42, Search uses live read-only web search, and a context-isolation probe returns unknown for a main-chat marker. Settings permission changes affect subsequent opens; immediate cancellation of an already-open model channel is not claimed. Approved test prompts used the documented nonrelease bench image, followed by a normal image proving Ask still works. No credential/passcode automation occurred.
- Native Audit compiled an offline Cargo local-dependency/std program twice on the physical phone (17.855s cold,7.025s warm), packaged it there and executed the exact normal-installed bytes (42). The Mac transported the unchanged bundle for that last install; this is not model-facing Cargo orchestration. Current normal image does not preinstall Cargo; factory tool provisioning remains a shipping gap.
- Atomic and generic incbin compatibility pass individual actual-emulator compiler/runtime proofs without game-source rewrites. The final combined SDK is preserved but its normal emulator installer failed Storage writes before compiler tests. It is not represented as qualified or installed on SGL3.
- Incomplete `open counter` still failed on normal32 because UI validation happened after the tool loop ended. Local39b43670 returns failed exact-match lookup as a tool result for the model to inspect/clarify;302 Agent host tests pass; physical normal33 asks which of the three actual counters, then opens the requested C Counter One at saved7 after approval. No fuzzy target choice was added.
- Read-only SGL3 audit confirms dedicated Violet shared data, active successful A/security1, successful B/security19, valid image hashes and saved complete boot partitions. The RAM updater intentionally refuses unmatched installed-image stamps. Existing owner manifests embed their own public key and require physical per-manifest consent; production signing-key access is unnecessary. See evidence os-mod-research/READINESS.md.

Explicit remaining product gaps: first-use browser/tools provisioning; multi-file/Cargo/dependency chat inputs; Store source/private Mod orchestration; attachment input; phone controls beyond Open; dictation/live voice/TTS; text follow-ups/cancellation during a build; Mac/phone history ownership reconciliation; signed-in OS build/signing/updater handoff and trial qualification. Existing paired functionality does not imply those direct-account routes exist. No publication or external account actions are authorized or tested.

Normal33 additional actual failure case: missing-module update to disposable qaorbit installed once and failed at Home launch. Signed-in exact Git restore reinstated the pretest3998B SHAa13cc94c...22fdf5; count8 retained and8 total Git versions confirmed (no duplicate commits). Error details came from USB diagnostics; standalone has no scoped runtime-log reader, so autonomous runtime diagnosis remains a specific gap. Phone left on Home with sign-in and both slots intact.

Built-in handoff adapterd9aa0d08 now passes303 Agent host tests and actual normal34 Home Ask→draft→manual Send→fresh Git result8→approved Open Orbit Counter→saved8. Existing completed QA text and exact restore survived reboot. Immediate-send and busy/draft/approval ordering are host fixtures only; Store source fetching/import is still absent. Recovery artifact build/recovery-normal34, boot8bba5026...e81381. No permanent OS writes.

Store detail Ask was physically checked too: its title-only informational request enters the same standalone draft, without auto-submission. It was cleared without sending/installing. This is input-route parity, not trusted source provenance or a functioning Store Mod import.

### Normal34 offline/reconnect physical closure
Prepared exact C Git restore/install/launch passed with Wi-Fi disconnected and saved count7 retained. Fresh cloud request failed honestly; saved-network rejoin plus one Retry succeeded. Original exact C ELF/source restored, count7 retained and fresh history readback9 (two expected restores only). Account, other apps and network settings preserved. This does not supply an offline brain. Evidence signed-chat/offline/README.md.

### Signed-in OS note preparation, owner key and Cancel

Prepared SGL3 normal38/39 physically assembled and owner-signed a pinned embedded image from chat. Exact note diff and22,925,312-byte SHA df8d45ee...94dbd35 matched independent host reconstruction; key code929D–E593 and same artifact survived a fresh temporary reload. Cancel left running baseline/note unchanged. C/Orbit/Rust saved7/8/8 and Git9/8/5 remained. This is image assembly from host/factory-prebuilt immutable inputs, not full OS source compilation. Trusted physical OS approval and installation/Try/GoBack/Keep remain gated on complete large shared-data recovery and installed-fallback qualification. No slot writes. Evidence os-mod-research/phone-chat-proof and standalone-release/os.md.

Separate owner tracks now implement factory provisioning and Store/private multi-file mod flow; see standalone-release/setup.md and games.md. Those changes are not integrated into the current physical OS-track image, and their component/emulator proof does not count as a combined signed-in phone pass.
