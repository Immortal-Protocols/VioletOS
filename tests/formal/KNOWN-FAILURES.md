# Known failures of the Open Runtime proofs

This is the list of what the proofs in this folder found, as of December 31, 2026, less what has been fixed since. The fixes are the third pull request of the three in [docs/open-runtime-provable.md](../../docs/open-runtime-provable.md). Each fix removes a mark from a proof and a row from this file. The limits group (G3) is fixed, and so are the decoders' group (G4, `decode.rs`) and the parsers' group (G4 and G8: `inflate.rs`, `bundle_sealed.rs`, `pagein.rs`, `elf.rs`): see [Fixed](#fixed) at the end.

## How to read it

A proof or test that states what the guarantee needs, and fails on shipped code, is kept and marked. The mark is one line, `// KNOWN FAILURE: CLASS: text`, above a Kani harness that is expected to fail, and above a plain test that is `#[should_panic]`. `run.sh` reads the mark: a marked harness that passes is reported, and so is an unmarked one that fails. The classes are defined in `src/lib.rs`:

| Class | Meaning | Is it a bug an app can reach? |
| --- | --- | --- |
| FAULT | Shipped code does something wrong that an app can reach | Yes |
| GAP | No rule exists today. A decision is needed, not a bug fix | No. The code does what its own comments say |
| GLUE | The rule module permits it and other shipped code refuses it later, so the rule is in two places | No, as long as the second place holds. No proof here reaches the second place |
| LATENT | Wrong in the pure module, and not reachable through its callers today | No |

Only FAULT counts as a bug found. None is left below: the two that were there, both in `inflate.rs`, are fixed. The other marks are kept because each is a place where a guarantee is not yet a theorem.

There was a fifth class, LINUX: differs from Linux, and the shipped file documents it as intended. No mark carries it now. Each such place has a proof that states what the shipped code does and passes: see [Differences from Linux kept on purpose](#differences-from-linux-kept-on-purpose).

Counts, taken from the files: 8 Kani harnesses and 16 plain tests carry a mark. A fault that has both forms has one row.

- **Guarantee** is G1 to G9 of the design document.
- **Shown by** names the harness (`kani_...`, in `src/`) and the plain test (in `tests/`).
- **Counterexample** is concrete. For a Kani harness it was worked out by hand and is pinned by the plain test beside it. Kani's own trace was not used.
- **Where** is the shipped file and line, read on this branch. Paths are from the repository root.

After the four classes comes the list of differences from Linux that are kept, which has no failing proof behind it. Two tables follow it. One lists faults that no proof reaches, known only from reading or from a scan of the source text. The other lists what could not be proved as the code is shipped, by file.

## FAULT

No row is left. `gunzip` now compares the CRC-32 of the trailer, and `Huffman::new` refuses an over-subscribed table: see [Fixed](#fixed).

## GAP

| What is wrong | Guarantee | Shown by | Counterexample | Where |
| --- | --- | --- | --- | --- |
| The service table does not bound the system tier, which is the only tier a phone runs. An operation with no row is allowed | G2 | `kani_services_allows_agrees_with_scan`, `allows_agrees_with_the_scan_for_the_system_tier` (`open_services.rs`) | `allows(Tier::Sys, Op { Display, code 4, key 0 })` is true and the table has no such row. The same for (Gpu, 0xffff, 0). On a host `may` panics for an unlisted operation, but that assert is compiled out of the phone build | `runtime/open/services.rs:374-376` (`allows`), `:385-386` (the host-only assert in `may`) |
| `kill` asks only whether the sender is an ancestor. A core app's `kill` reaches a child that became another owner's app | G1 | `kani_channels_signal_never_crosses_owners`, `kill_never_crosses_owners` (`open_channels.rs`). The owners come from a model of four processes in the proof file, not from `syscall.rs` | Home, pid 22, forks pid 2. Pid 2 runs another app's program and takes that owner. `signal(22, 2, [22])` is a permit across owners. Only Home, Settings and the Agent can do this, and it is how Home ends an app it started | `runtime/open/signal.rs:602-604` (`may_signal`), `runtime/open/channels.rs:112-114` |
| `wait4` hands a core app the exit status of a child that is another owner's app | G1 | `kani_channels_child_status_never_crosses_owners`, `a_wait_status_never_crosses_owners` (`open_channels.rs`). The same model | Home is pid 2. Its child pid 5 became owner `notes` and ended with status 9. `wait4(-1)` by Home returns it | `runtime/open/channels.rs:120-122`, `runtime/open/signal.rs:582` (`wait_pick`) |
| `execve` keeps every descriptor open when it changes the owner. The gate asks nothing | G1 | `kani_channels_exec_inherit_refuses_another_owner` | From owner `home`, pid 5, to owner `notes`, pid 5: a permit, and every descriptor not marked close-on-exec stays open under the new owner. Only a core app's `execve` changes the owner. The harness does not show that an app reaches the crossing | `runtime/open/channels.rs:148-150`, called at `runtime/open/syscall.rs:4564` |
| A `/tmp` name without a leading dot is open to every app, with no check | G1 | `known_failure_a_tmp_name_is_not_shared_unless_a_manifest_says_so` (`open_paths.rs`) | App `alpha` may write `/tmp/notes-draft` and app `gamma`, which has no folder and no manifest entry, may read it | `system/sentinel/decide.rs:289-294` |
| Any app reads any other app's program files | G1 | `known_failure_an_app_does_not_read_another_apps_program_files` (`open_paths.rs`) | Installed app `alpha` gets a read token for `/apps/notes/main.py`, `/apps/notes`, `/apps/beta` and `/apps/settings/libexec/helper` | `system/sentinel/decide.rs:311` (a read outside `/dev`, `/tmp`, `/data` and `/proc` is allowed) |
| Nothing limits what one app takes of the runtime's heap | G3 | `every_row_has_a_limit` (`open_limits.rs`) | Nothing adds up what the heap holds for one app. An app is closed only once the heap is already low, and only if it is the largest holder by pipe bytes | The `Heap` row of `runtime/open/limits.rs` `TABLE` (`Cap::None`), `runtime/open/lifecycle.rs:255` (`heap_victim`) |
| An app's `/tmp` files and their quota charge stay when the app ends | G9 | `everything_an_app_holds_is_given_back_when_it_ends`, pinned by `tmp_charge_outlives_the_process_that_made_it` (`open_limits.rs`) | An app writes 18 MiB less 256 KiB to `/tmp` and ends. The bytes stay in the runtime's heap, and a new process of that app starts with 256 KiB of room. `/data` also stays, by design: removing the app frees it | The `TmpBytes`, `TmpEntries` and `DataBytes` rows of `runtime/open/limits.rs` `TABLE` (`Release::Never`) |
| An AArch64 app has no interval timer. Its `getitimer` and `setitimer` answer `ENOSYS`, so musl's `alarm` does nothing, and `decode.rs` has only the AArch32 record (four 32-bit words). This row was two FAULT rows ("`setitimer` reads an AArch64 app's record as four 32-bit words", and the same for what is written back). The trace shows no AArch64 record reaches the decoder, so nothing is misread: the call is refused first | G4 | `kani_decode_itimerval_aarch64_layout`, `kani_decode_put_itimerval_aarch64_layout`, `itimerval_reads_the_aarch64_record`, `put_itimerval_writes_the_aarch64_record` (`open_decode.rs`): what a decoder for that app must do. Pinned by `itimerval_is_the_aarch32_record_only`, and on the host by `the_interval_timer_is_an_aarch32_record_and_an_aarch64_program_has_none` (`tests/integration/scenarios/abi.rs`) | Given the AArch64 record {interval 1 s, 0 us, value 5 s, 0 us}, `itimerval` answers (1 s, 0), and `put_itimerval(1.5 s, 5 s)` writes the words [1, 500000, 5, 0]. Neither happens to an app: `syscall64(103)` and `syscall64(102)` answer -38 and read and write nothing | `runtime/arch/enter64.rs:293` (`translate`: a `Layout::Words` call with no arm is `ENOSYS`), `runtime/arch/linux.rs:88-89` (both calls are `Layout::Words`), `runtime/open/abi64.rs:35` (every AArch64 call goes through `translate`). The decoder: `runtime/open/decode.rs:93-107`, called at `runtime/open/syscall.rs:3770` and `:3776` from the AArch32 numbers 104 and 105 (`:572`) |

## GLUE

In every row here `sysui.rs` `may` gives a permit, and the command is refused later by the arm that runs it or by the Sentinel. Neither of those is built in this crate, and the review did not read them. So no app is shown to get the command. The rule is in two places and only one is proved.

| What is wrong | Guarantee | Shown by | Counterexample | Where |
| --- | --- | --- | --- | --- |
| `may` alone permits an installed app in front `open PATH` and `launch PATH` | G2 | `public_app_gets_no_permit_for_a_system_command`, pinned by `public_app_system_commands_may_alone_permits_are_exactly_these` (`open_commands.rs`) | A caller with `front` set and nothing else, line `open /apps/x`: `may` is `Ok`. The Sentinel keeps both for `system`; `manifest.rs` `sys_refused` refuses | `runtime/open/sysui.rs:470` (the rule row), second place `runtime/open/manifest.rs:266` |
| `may` alone permits every caller `shield-link` with no word | G2 | The same test | `Caller::default()`, locked and covered included: `Ok`. The Sentinel keeps `shield-link` for `system` | `runtime/open/sysui.rs:665`, second place `system/sentinel/decide.rs:220` |
| `may` alone permits an installed app in front `power off` | G2 | `kani_commands_installed_app_no_permit_for_power_off`, `public_app_gets_no_permit_for_a_command_its_arm_keeps_for_the_phone`, pinned by `public_app_arm_commands_may_alone_permits_are_exactly_these` (`open_commands.rs`) | A caller with `front` set and nothing else: `may(power off)` is `Ok`, under a cover too. The Sentinel asks no capability for `power`; only the arm refuses | `runtime/open/sysui.rs:628`, second place `runtime/open/power.rs:318` (`power_command`) |
| `may` alone permits any unlocked caller `install-app .undo`, and an installed app in front `.remove` and `.clear` | G2 | `kani_commands_installed_app_no_permit_for_install_app_undo` and the same plain test | `Caller::default()` (installed, behind, unlocked): `may(install-app .undo)` is `Ok`. Refused by the Sentinel (the capability `install-apps`, which an installed app can hold by consent) and by the arm | `runtime/open/sysui.rs:651`, second place `runtime/open/device.rs:4298` (`sys_remove_app`) |
| `may` alone permits any plain image app `power reboot`, `vpn`, `storage` and the five `store-*` commands, in front or not, locked or not | G2 | `public_image_app_gets_no_permit_for_a_system_or_arm_command`, pinned by `public_image_app_system_and_arm_commands_may_alone_permits_are_exactly_these` (`open_commands.rs`) | A caller that is an image app with no other flag, locked and covered: `may(power reboot)`, `may(vpn x)`, `may(storage x)` and `may(store-verdicts x)` are all `Ok` | `runtime/open/sysui.rs:456` and `:459` (the `IMAGE` rows), second places `power.rs:318`, the Sentinel, and `device.rs:2483` and `:4425` |

## LATENT

| What is wrong | Guarantee | Shown by | Counterexample | Where |
| --- | --- | --- | --- | --- |
| `Ui` keeps the arming of one prompt for the prompt raised in its place, so the second can be answered with no quiet time of its own | G5 | `ui_alone_a_prompt_raised_in_place_of_another_is_armed_afresh` (`open_states.rs`) | `ask(pid 5, MIC)`, `arm(T0)`, `withdraw(5)`, `ask(pid 6, CAMERA)`, then a touch on Allow down and up after the quiet time of the first: the answer is (6, true). Not reached on the phone as read: Display's `settle` arms afresh when the overlay changes and clears `prompt_armed`, and `system_touch` drops a touch on a prompt that is not armed | `system/compositor/trusted.rs:1031-1055` (`ask` and `withdraw` leave `armed` and `taps`), `:1080`. The callers that hide it: `system/compositor/server.rs:3172-3187` and `:2569` |
| `Ui::touch` under the screen capture sheet answers the app prompt beneath it | G5 | `ui_touch_under_the_capture_sheet_answers_no_app_prompt` (`open_states.rs`) | `ask(pid 5, MIC)`, the capture sheet goes up, `arm(T0)`, a touch on the place of the prompt's Allow after the quiet time: the answer is (5, true). Not reached on the phone as read: `system_touch` judges the sheet itself and returns before `Ui::touch` | `system/compositor/trusted.rs:1066-1091`. The caller that hides it: `system/compositor/server.rs:2576-2591` |
| `Consent` drops its oldest answer at the 33rd, so its own record of a denial can be lost in one boot. Its comment says an answer is kept for the boot | G5 | `consent_answer_is_kept_for_the_boot` (`open_states.rs`) | Owner `first` is denied the microphone. 32 more prompts are answered. `decided("first", MIC)` is `None` and a new request answers `Prompt`. Classed by reading for this file: the prompt does not come back on the phone, because the same answer is also recorded in the grants book (`runtime/open/trusted_ui.rs:1205-1208`, `runtime/open/manifest.rs:277-283`), and `Consent` is asked only when that book has no answer (`system/sentinel/decide.rs:184-188`, `manifest.rs:190` and `:291`). Every capability that can reach the prompt this way is one the book keeps (`system/sentinel/common.rs:161-174`). The book has its own bound of 64 owners and drops the oldest (`decide.rs:155-157`); that was read, not tested | `runtime/open/sysui.rs:113-120` |
| The Sentinel asks no capability for a command line with no word | G2 | `sys_cap_of_needs_system_for_an_empty_verb` (`open_commands.rs`) | `policy::sys_cap_of("", None)` is `None`. `Command::parse` never yields an empty verb, so no line from an app reaches it | `system/sentinel/decide.rs:217-219` (`w.next()?`), through `runtime/open/policy.rs:275` |

The test file marks the `Consent` row FAULT, from the report that wrote the test. The reading above puts it here. The mark in `tests/open_states.rs` should say LATENT.

## Differences from Linux kept on purpose

`decode.rs` says at its top that sums and products wrap and that "a time an app made absurd stays the app's own trouble", and its `timespec` says 12 bytes are enough. Each row is a place where Linux would refuse or clamp and the Open Runtime does not. None is a fault in the file's own terms, and the shipped behaviour is unchanged. No proof here fails: each harness and test states what the shipped code answers, exactly, and passes. These were the rows of class LINUX, whose proofs stated Linux's answer and failed.

| What differs | Guarantee | Stated by | What the shipped code answers | Where |
| --- | --- | --- | --- | --- |
| A `timespec` with a second or more of nanoseconds is accepted. Linux answers `EINVAL` | G4 | `kani_decode_timespec32_takes_nanoseconds_of_a_second_or_more_as_written`, `timespec32_takes_a_whole_second_of_nanoseconds_as_written` (`open_decode.rs`) | The seconds plus the nanoseconds as written. Seconds 0, nanoseconds 1,000,000,000 is 1,000,000,000 ns | `runtime/open/decode.rs:40-47` |
| A `timeval` with a second or more of microseconds is accepted. Linux answers `EDOM` for a socket timeout | G4 | `kani_decode_timeval32_takes_microseconds_of_a_second_or_more_as_written`, `timeval32_takes_a_whole_second_of_microseconds_as_written` | The seconds plus the microseconds as written. Seconds 0, microseconds 1,000,000 is 1,000,000,000 ns | `runtime/open/decode.rs:69-76`, called from `runtime/open/sockets.rs:235` |
| A 64-bit `timespec` is read from 12 bytes of its 16, so an unmapped last word is not a fault | G4 | `kani_decode_timespec64_twelve_bytes_are_enough`, `timespec64_twelve_bytes_are_enough` | A record of 12 to 15 bytes is the same time as the whole 16. 12 zero bytes are 0 | `runtime/open/decode.rs:42`, and `runtime/open/syscall.rs:382` reads 12 bytes on purpose |
| The high word of a 64-bit `timespec`'s nanoseconds is never read. Linux answers `EINVAL` for a 64-bit app and ignores the word for a 32-bit app that uses the 64-bit calls, so doing as Linux does needs the app's ABI | G4 | `kani_decode_timespec64_ignores_the_high_word_of_nanoseconds`, `timespec64_ignores_the_high_word_of_nanoseconds` | Two records that differ only in bytes 12 to 16 are the same time. Seconds 0, nanoseconds 2^32 is 0 | `runtime/open/decode.rs:42` |
| A 64-bit `timespec` wraps on large seconds. Linux clamps | G4 | `kani_decode_timespec64_is_the_wrapping_sum`, `timespec64_is_the_wrapping_sum` | The wrapping sum: seconds times 10^9 plus the nanoseconds word, modulo 2^64. It is the app's own time whenever that fits. Seconds 18,446,744,074 is 290,448,384 ns: a wait of 584 years becomes 0.29 s | `runtime/open/decode.rs:46` |
| A 64-bit `timeval` wraps on large fields. Linux clamps | G4 | `kani_decode_timeval64_is_the_wrapping_sum`, `timeval64_is_the_wrapping_sum` | The wrapping sum: seconds times 10^9 plus microseconds times 1,000, modulo 2^64. Seconds 18,446,744,074 is 290,448,384 ns: a huge socket timeout becomes a short one | `runtime/open/decode.rs:75` |

Two more differences from Linux are pinned by harnesses that pass, in the same way. `sockaddr::parse` accepts an `AF_INET` address of 8 to 15 bytes, where Linux wants 16. It also maps `::ffff:127.0.0.1` and `::1` to one address, so the bytes an app reads back can differ from the bytes it wrote (`kani_sockaddr_accepted_input_round_trips`).

## Faults in code no proof reaches

These are in files this crate cannot build (`syscall.rs`, `sockets.rs`, `shm.rs`), or they are facts about visibility that no run can show. One row is a place that was traced and is not a fault, kept so it is not found again. The first also has a row above. Where a test scans the source text, the scan checks the text it anchors on and says "fix this scan" if the code moved. It is not a run of the code.

| What is wrong | Guarantee | How it is known | Where |
| --- | --- | --- | --- |
| No limit for one app on the runtime's heap | G3 | Read, and the table row. No test can show the absence | The `Heap` row of `runtime/open/limits.rs`, `runtime/open/lifecycle.rs:255` |
| An ended child's record stays with its parent until the parent waits. At most 64 for each parent, and a full list makes `fork` answer `EAGAIN` | G9 | Read only. The table cannot express it, so there is no failing test. `how_each_row_is_released_today` pins the row | `runtime/open/syscall.rs` (`fork`), the `Child` row of `runtime/open/limits.rs` |
| A descriptor of any kind is passed over SCM_RIGHTS to any owner. The gate is given one app and asks nothing, and the queue does not record the sender | G1 | Read only. The harness for it was removed: a gate that sees one app cannot state a crossing | `runtime/open/channels.rs:141-143`, called at `runtime/open/sockets.rs:1195` and `:1261` |
| A shared `/data` mapping takes any holder's writes with nothing asked beyond the open. AArch64 only | G1 | Read only, for the same reason | `runtime/open/channels.rs:155-157`, called at `runtime/open/syscall.rs:2507` |
| The gate for program files has no caller. The read is decided in the Sentinel (the GAP row above) | G1 | Read only | `runtime/open/channels.rs:161-163` |
| `open` with `O_CREAT` and no write mode can reach `create_as` with a path that was asked about for reading only. It needs the runtime to see a file that the app's own look does not, and that state is not shown to be reachable | G1 | Read only. A test ran a copy of the three lines and was removed, since a copy is not the shipped code | `runtime/open/syscall.rs:1518` and `:1742`, `runtime/open/paths.rs:109` (`Seen::to_make`) |
| Any file of `runtime/open` can make a `Seen` or a `Writ` with no check: the constructors are `pub(super)`. The compiler stops code outside `runtime/open` only | G1 | Read, and confirmed by the compiler from outside (`Writ::checked` from a test is error E0624). A test that made the token itself was removed, since it could not pass | `runtime/open/paths.rs:89-131` |
| A core process that forks and then itself runs another app's program becomes a public app that is the parent of a core process, and may then signal it and take its status | G1 | Read only. The model in `rules_channels.rs` assumes it away and says so | `runtime/open/manifest.rs:396` (`exec_identity`), `runtime/open/signal.rs:602` |
| The emulator's install command stores `(offset + len) as u32`. Traced, and not a fault: no chunk that is accepted ends at or past 2^32, so the cast cuts nothing. A bundle chunk is refused unless it starts where the last ended and ends within the bundle's length, which is 512 MiB at most. A raw chunk is refused unless the staged file, which lives in the runtime's heap, already holds every byte before it. The cast is still unchecked text, and the shipped code is left as it is | G4 | Read only. The module builds only for the AArch64 emulator board | `runtime/open/shm.rs:727`. The refusals: `runtime/open/appstore.rs:1622-1623` (`bundle chunk past end`), `runtime/open/bundle.rs:147` (`MAX_BUNDLE`), `runtime/open/mod.rs:2301` (`file.len() < offset`) |

## What could not be proved as shipped

Each line is a property a proof was wanted for, and the shape of the shipped code that stopped it. They are the input to the next refactor. Kani ran with a 4 GiB limit on the solver, and "too large" below means it passed that limit or the time limit.

**`runtime/open/syscall.rs`, `sockets.rs`, `device.rs`, `trusted_ui.rs`, `mod.rs` (the dispatch).** None builds on a host, so none is in a proof.

- The descriptor number is now a pure function, `limits::fd_number`, which is proved. That `install_ref` is the only place a descriptor is added, and that `epoll_ctl` adds an entry only for an open descriptor, rest on scans of the text of `syscall.rs` and `sockets.rs`. The heap limit does not exist. Every row but `Fd` is still compared where it is taken, by its named constant, and not through `limits::take`.
- The order of calls in `rename` (`tmp_take`, the file system call, `tmp.renamed`) is stated again in the test's model. A small function next to `tmpquota.rs` would remove that model.
- The choice of token in `open` (`syscall.rs:1518-1742`) is not a function, so no test calls it.
- Who is in front and whether the phone is blocked are worked out from globals (`trusted_ui.rs:633-642`, `:272-282`, read at 61 places). The `Consent` walk proves the machine given those arguments. That the arguments are true is not proved.
- The only caller of `Consent::answer` is a `Runtime` method (`trusted_ui.rs:1199-1210`). "An answer comes only from Display" is proved for `Consent` and for `Ui`, and not for the code between them.
- The microphone's real state lives in `Runtime`, a static and Display's word (`trusted_ui.rs:1368`, `device.rs` `mic::open`, `syscall.rs` open of `/dev/violet/mic`). Only the pure rules of `mic_policy.rs` are proved. The camera and location are the same.
- `trusted_ui.rs:1448` `caller()` derives the `Caller` that `may` judges. The tests use a copy of it. It should be a pure function in `sysui.rs`.

**`runtime/open/sysui.rs`.**

- `may` looks a verb up in long strings with `lines()` and `split`. Any path into the tables with two or more free bytes did not finish in 200 to 400 s. So the unlisted-verb and no-panic properties are walked in plain tests, and the Kani harnesses fix the command words and leave the caller free. A table of slices or a verb enum would make `may` provable whole.
- `ANYONE`, `RULES` and `KEYS` (`:447`, `:454`, `:511`) are private, so the tests read them from the source text.
- `Caller` does not carry what the arms ask (which installer, which store, My Violet, holds `system`). Until it does, the conditions in `device.rs` and `power.rs` cannot move into `may`, and the GLUE rows stay.
- `Consent` keys its answers on owner strings, is not `Clone`, and its list is private. The walk replays paths. Owners as small numbers would allow a Kani harness.

**`runtime/open/manifest.rs`.**

- It is `impl Runtime`, and `state.rs` does not build on a host. So `Runtime`, `App`, `Store`, `trusted_ui` and `data` are stand-ins in `rules_paths.rs`. A free function `path_allowed(owner, profile, path, write)` would need none.
- `see` and `change` take `&str`, not a resolved path, so the type does not force a path through the resolver. The rule refuses a path that is not normal (tested).
- `exec_identity` (`:396`) needs the `Runtime`. So "exec and fork do not widen" is proved only as: a caller with no identity is never permitted more than the image app it was. And the fork and exec rule that the `kill` and `wait4` proofs assume is read, not proved.

**`runtime/open/paths.rs`.** "A token comes only from the check" is not provable while the constructors are `pub(super)`. Minting has to move into `manifest.rs` or a private module.

**`system/sentinel/decide.rs` `path_rule` and `runtime/open/fs.rs` `normalize`.** Both use the string searchers of `core::str`. Kani was too large on a 2-byte path. They are covered by exhaustive plain tests on short ASCII paths only.

**`runtime/open/channels.rs`.**

- `signal` and `child_status` take process numbers, so a statement about owners needs a model of the process table. To prove it on shipped code, the ancestry walk and the owner of each entry must be a pure function over a plain table.
- `agent_model` is not given the caller's `llm` capability. Its caller checks it. The gate cannot state "the model only with `llm`".
- `Permit` has no size and carries neither the channel nor the two apps, and the `_unchecked` callers drop it. A proof that a crossing used its own permit needs a permit the operation consumes.
- `command` has no caller. `of_path` exists only under test and Kani and has no harness.

**`runtime/open/services.rs`.**

- `may` differs between the host and the phone by a build condition (`:385`), and the phone build cannot be built here. "A permit only for a row" is proved for the host build.
- `listed` (`:360`) and `Op::same` are private, so the proofs compare against a scan written in the proof file.
- The five rows under `fogona_vulkan` are outside the Kani runs. The plain tests passed once with that condition set; it is not part of the standing command.
- `call` and `send` reach the kernel call, so they are covered by a plain test with a recording stand-in.
- That every call site goes through `services::call` rests on a text scan that can be fooled in eight listed ways (a slot in a name without "slot", a call split over lines, and others). Making `Message::call` private to `services.rs` would make it structural.

**`runtime/open/tmpquota.rs`.** `Quota::owners` (`:23`) is private, so the walk checks the quota against a reference list and cannot read its own. Kani is not used: strings and a map. "Never underflows" holds because the file has no subtraction and no stored total. That is shown for the walks, not for every sequence. On AArch64 a file moved in from `/data` is read from Storage (`vfs.rs` `rename_as`), and the quota counts its length: that the buffer `data::read` returns is no longer than the file was read, not tested. A folder cannot be renamed (`fs.rs` `rename` answers `ENOENT` for one), so no folder of files comes into `/tmp` in one call; that was read, and the walks have no such case.

**`runtime/open/snapshot.rs`.** Every rule is a `Runtime` method that reads the file system, Display and the clock (`:75`). Nothing of it builds alone. "A snapshot never shows another owner's content" is not proved.

**`runtime/open/bluetooth.rs`.** The pairing prompt machine (`:191-230`) needs the Bluetooth crate and was not included.

**`system/compositor/server.rs`.** Three behaviours that the `Ui` walk assumes live here and do not build alone: `settle` after every request, touches dropped until the prompt is painted and armed, and the capture sheet judged before `Ui::touch`. Moving them into `Ui` would drop the assumptions and the two LATENT rows. `biometric_unlock` does not check the finger itself; `server.rs` does before it calls.

**`runtime/open/vma.rs`.** `insert`, `carve` and `merge` build and move a `Vec`. Kani was too large for one region plus one insert. So the step "a change keeps W^X and no mixed window" for a table that holds regions rests on the plain state walks in `tests/vma_wx_proofs.rs`, not on Kani.

**`system/procmgr/frames.rs`.** `claim` and `share_as` grow the ledger with `Vec::resize` after the checks. Any free value that decides whether the resize runs was too large. The harnesses grow the ledger first and do not cover a first claim past its length.

**`runtime/open/elf.rs`.**

- `check` (`:316`): no Kani harness finishes, even with one segment. Covered by a plain test on a grid.
- `plan32_in` and `plan64_in` (`:77`, `:166`) push onto a `Vec` in a loop the image counts. No harness has two free `PT_LOAD` headers. A fixed array of 16 and a count would lift both.
- Only the host's 64-bit `usize` was run. The 32-bit runtime is not modelled.

**`runtime/open/inflate.rs`.**

- `Out` (`:7`) has private fields and no constructor, so every harness goes through `gunzip` and carries the gzip header.
- Huffman blocks are out of Kani's reach in 3 minutes: the fixed table is a loop of 288 steps and one unwind bound covers every loop. They rest on the plain tests (every body of 0 to 3 bytes against a second decoder, every byte change of two real streams).
- `gunzip` hands `inflate` the body up to the end of the file, so the decoder can read the 8 trailer bytes as data. "The body lies before the trailer" is not provable as written. Since the CRC-32 is compared, a file is accepted only if the bytes decoded that way have the CRC-32 the same trailer records.
- An accepted file with an optional header field, or with two stored blocks and a byte, is longer than 24 bytes, and 29 free bytes passed 4 GiB. So the harness over free bytes (`kani_inflate_gunzip_stored_chain_safe`) shows those safe, and they are shown accepted only with a fixed layout (`kani_inflate_gunzip_header_fields_round_trip`, `kani_inflate_gunzip_stored_pair_round_trip`).
- A table of code lengths that leaves code words unused, and a block with more than 286 literal or 30 distance codes, are still accepted where zlib refuses. Only an over-subscribed table is refused. The differential tests count the rest as "loose" and hold them to the safety properties.

**`runtime/open/bundle.rs` and `bundle_sealed.rs`.**

- `parse_metadata` (`bundle.rs:201`): Kani was too large on the string code it calls for each path, even with one record. Tested, not proved.
- `bundle_sealed.rs` keeps its lists in thread-local values on a host, which Kani 0.68.0 does not compile (as an earlier comment says; not reproduced). All of `sealed` is tested only.
- `check_chunk` on a whole chunk needs SHA-256 replaced by a stub, and the wrapper does not allow stubs. So "a chunk is checked before it is used" is proved for the guard only.
- `check_chunk` (`bundle.rs:287`) works out the table place in `usize`, which can overflow on the 32-bit runtime for a header that was not parsed. No harness or test here runs with a 32-bit `usize`.

**`runtime/open/shm.rs`.** The code that turns a cursor into a slot address is written in place with raw reads, in a module built only for the AArch64 emulator board. None of it is proved. `shm_ring.rs`, which it calls, is.

**`runtime/open/cmsg.rs`.** `decode_rights(8, ..)` on a 32-bit host, where a 64-bit length would be cut, is covered by nothing. An earlier comment says the 32-bit runtime runs only 32-bit apps; that was not verified.

## Fixed

Rows that left the tables above, with what changed and what an app can now see. The tests named state the property and pass.

| What was wrong | Fix | What an app sees | Tests |
| --- | --- | --- | --- |
| A file renamed into `/tmp` was charged to nobody | `Quota::moved_in` charges it to the app that moves it, and `Quota::renamed` no longer drops that charge (`runtime/open/tmpquota.rs`, `syscall.rs` `tmp_take`) | `rename` into `/tmp` counts against the 18 MiB and 256 entries, and a later write can answer `EDQUOT` where it was granted | `tmp_a_file_moved_into_tmp_is_charged`, `tmp_files_moved_into_tmp_are_counted`, and the moves in both `/tmp` walks (`open_limits.rs`). Host: `a_file_moved_into_tmp_is_charged_to_the_app_that_moved_it` |
| A file renamed out of `/tmp` stayed charged | `Quota::renamed` drops the charge when the new name is not in `/tmp` | The room is free again. No new error | `tmp_a_file_moved_out_of_tmp_is_charged_to_nobody`. Host: `a_file_moved_out_of_tmp_is_charged_to_nobody` |
| The `/tmp` byte limit was passed by up to 1 MiB | The quota's side was made true. It counts the buffer the call will leave (`vma::grown`, the one function `resize_file` now sizes its step by), and a moved file at its buffer | A write or `ftruncate` that takes a `/tmp` file past 64 KiB, or past its buffer, answers `EDQUOT` unless the 1 MiB step fits, where the new end alone fitted before | `tmp_walk_no_app_passes_its_byte_limit` (no slack, 3 calls deep), `tmp_a_growth_step_is_counted`. Host: `the_tmp_limit_counts_the_step_a_large_file_grows_by` |
| `dup`, `F_DUPFD` and SCM_RIGHTS added descriptors past 1,024, and `F_DUPFD` padded the table to a number the app chose | Every added descriptor goes through `install_ref`, which asks `limits::fd_number`, which asks `limits::take` | `dup` and a full table answer `EMFILE`. `fcntl(F_DUPFD)` with a lowest number of 1,024 or more answers `EINVAL`. `recvmsg` with a full table installs what fits and sets `MSG_CTRUNC`, as it did for a short control buffer | `kani_limits_fd_number_is_lowest_free`, `fd_number_is_the_lowest_free_number`, `fd_number_never_gives_a_number_past_the_limit`, and the scan `the_descriptor_table_grows_only_where_the_limit_is_asked`. Host: `an_app_opens_dups_and_fcntls_up_to_the_descriptor_limit`, on the stand-in dispatch |
| Epoll interest had no limit | None needed once descriptors are capped: an entry is added only for an open descriptor, one for each number. The row is `Cap::Fixed(FDS)` for each instance | Nothing | `epoll_interest_is_bounded_by_the_descriptor_limit` (the row, and a scan of `epoll_ctl`) |
| `limits::take` had no caller | It is asked for descriptors, through `fd_number`. The other rows are still compared where they are taken | Nothing | `take_is_asked_for_descriptors` |
| `put_stat` reported 0 blocks for a size within 511 of the largest (LATENT: no store holds such a file) | The count is `size / 512`, plus one if a part block is left, so it cannot wrap (`runtime/open/decode.rs:189`) | Nothing. Every size a file can have gets the count it got before | `kani_decode_put_stat_blocks_cover_the_size` and `kani_decode_put_stat_layout` (every size, no bound), `put_stat_blocks_cover_the_largest_size` (`open_decode.rs`), and the unit test `put_stat_lays_out_stat64` in `decode.rs` |
| `gunzip` never read the CRC-32 of the gzip trailer (FAULT). Traced first: at boot a stored package is compared with the SHA-256 or the CRC-32 of its directory entry before it is unpacked (`runtime/open/appstore.rs:839-849`), but a package handed to `install` is unpacked with nothing checked before (`appstore.rs:1311`, `verified_hash` is `None` from `install` and `install_bytes`), and the digest of the unpacked boot image is compared with nothing for a `VGZ1` image (`runtime/open/mod.rs:439-458`: only `VLZ1` has an expected digest) | `gunzip` compares the CRC-32 of the decoded bytes with the trailer, in one pass after decoding (`runtime/open/inflate.rs:258-263`). The CRC goes four bits at a time through a table of 64 bytes (`inflate.rs:215`). Measured on a Mac: 3.5 ms for each MiB decoded, which is about as long as decoding source text takes, so unpacking takes about twice as long. It runs when the boot image or a package is unpacked, never while an app runs. Built alone for the phone at `opt-level=s`, `inflate.rs` grew by 345 bytes on AArch64 and 321 on AArch32, with the table and the check below | Nothing, for a file that is whole. A package or a boot image whose bytes do not have the recorded CRC-32 is refused with "gzip CRC mismatch" where it was unpacked as it was | `inflate_gzip_wrong_crc_is_refused`, `inflate_every_small_change_to_real_streams_agrees_with_the_reference` (of 35,700 one-byte changes to a real stream, 15,970 that were accepted are refused for the CRC-32, and none that changes the bytes is accepted), the CRC-32 in every accepted run of `open_inflate.rs`, and `kani_inflate_gunzip_stored_round_trip`, `kani_inflate_gunzip_stored_pair_round_trip` and `kani_inflate_gunzip_header_fields_round_trip` (accepted exactly when the CRC field is the CRC-32, which a bitwise form in the harness states). Host: the unit tests of `inflate.rs` run in `make test-integration` (`a_file_whose_bytes_do_not_have_the_recorded_crc_is_refused`) |
| `Huffman::new` accepted a table of code lengths that is not a prefix code (FAULT) | It counts the code words left at each length as it builds the table, and refuses a table that asks for more than there are, as zlib does (`runtime/open/inflate.rs:62-72`). Once for each table, nothing for each symbol | Nothing, for a stream a compressor made. A stream with an over-subscribed table is refused with "bad Huffman code" where it decoded to something | `inflate_dynamic_over_subscribed_table_is_refused`, `inflate_every_small_over_subscribed_table_is_refused`, and the differential tests, which now hold the shipped decoder to a refusal wherever the reference finds such a table (1,954,800 of the three-byte bodies). Host: `a_code_length_table_that_is_no_prefix_code_is_refused` in `inflate.rs` |
| `sealed::widen` added a place and a length, and a chunk to the start, with no check (LATENT), and `span` in `pagein.rs` added a file's place and an offset before it called `widen` | `widen` takes a place in the last chunk of the 64-bit space as the place one chunk lower, and the sum with the length saturates. Both are past every bundle, so the answer is one chunk that is not in the bundle, which `check` refuses (`runtime/open/bundle_sealed.rs:162-172`). It does not answer `None`, which would mean "not chunked, read with no check". `span` answers `None` when its sum does not fit, and its callers read nothing (`runtime/open/pagein.rs:269-279`). One compare on a page-in, no loop | Nothing. No offset an app can ask for is that large | `sealed_widen_does_not_overflow` (`open_bundle.rs`, now in debug and release builds alike). Host: `a_place_far_past_a_chunked_bundle_is_refused_and_no_sum_wraps` (`tests/integration/scenarios/integrity.rs`) |
| `sealed::check` cut the chunk number to 32 bits (LATENT) | A chunk number that does not fit 32 bits is refused, and so is a run of chunks whose numbers pass them (`runtime/open/bundle_sealed.rs:185-188`) | Nothing. Callers pass places below 2^33 | `sealed_check_refuses_a_place_past_the_table` (`open_bundle.rs`). Host: the same integration test |
| `Plan::mixed_pages` missed code and data on the last 4 KiB page of the 64-bit space (LATENT: no shipped code calls it) | The end of a segment is rounded up in pages, not in bytes, so it does not saturate (`runtime/open/elf.rs:255-258`) | Nothing | `kani_elf_mixed_pages_finds_a_shared_last_page` (every segment whose end does not wrap), `mixed_pages_finds_a_shared_last_page` (`open_elf.rs`). Host: `runtime/open/tests/abi_host.rs`, beside its other `mixed_pages` case |
