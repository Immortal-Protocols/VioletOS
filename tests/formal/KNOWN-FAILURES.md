# Known failures of the Open Runtime proofs

This is the list of what the proofs in this folder found, as of December 31, 2026. Nothing here is fixed yet. The fixes are the next pull request, the third of the three in [docs/open-runtime-provable.md](../../docs/open-runtime-provable.md). Each fix removes a mark from a proof and a row from this file.

## How to read it

A proof or test that states what the guarantee needs, and fails on shipped code, is kept and marked. The mark is one line, `// KNOWN FAILURE: CLASS: text`, above a Kani harness that is expected to fail, and above a plain test that is `#[should_panic]`. `run.sh` reads the mark: a marked harness that passes is reported, and so is an unmarked one that fails. The classes are defined in `src/lib.rs`:

| Class | Meaning | Is it a bug an app can reach? |
| --- | --- | --- |
| FAULT | Shipped code does something wrong that an app can reach | Yes |
| GAP | No rule exists today. A decision is needed, not a bug fix | No. The code does what its own comments say |
| GLUE | The rule module permits it and other shipped code refuses it later, so the rule is in two places | No, as long as the second place holds. No proof here reaches the second place |
| LATENT | Wrong in the pure module, and not reachable through its callers today | No |
| LINUX | Differs from Linux, and the shipped file documents it as intended | No |

Only FAULT counts as a bug found. There are 9 of them below, shown by 10 plain tests and 2 Kani harnesses. The other marks are kept because each is a place where a guarantee is not yet a theorem.

Counts, taken from the files: 16 Kani harnesses and 36 plain tests carry a mark. A fault that has both forms has one row.

- **Guarantee** is G1 to G9 of the design document.
- **Shown by** names the harness (`kani_...`, in `src/`) and the plain test (in `tests/`).
- **Counterexample** is concrete. For a Kani harness it was worked out by hand and is pinned by the plain test beside it. Kani's own trace was not used.
- **Where** is the shipped file and line, read on this branch. Paths are from the repository root.

Two tables follow the five classes. One lists faults that no proof reaches, known only from reading or from a scan of the source text. The other lists what could not be proved as the code is shipped, by file.

## FAULT

| What is wrong | Guarantee | Shown by | Counterexample | Where |
| --- | --- | --- | --- | --- |
| A file renamed into `/tmp` is charged to nobody, so the `/tmp` quota has no effect. This is the most serious finding | G3 | `tmp_a_file_moved_into_tmp_is_charged`, `tmp_files_moved_into_tmp_are_counted` (`open_limits.rs`) | An app writes 16 MiB to `/data/m` and renames it to `/tmp/m0`, then does the same to `/tmp/m1`. Both are granted. It holds 33,554,432 bytes in `/tmp`; the limit is 18,874,368. With empty files, 257 are moved in; the limit is 256 | `runtime/open/tmpquota.rs:61-67` (`renamed` drops the entry for `to` and finds none for `from`), called at `runtime/open/syscall.rs:1106` after `tmp_grow` at `:1094-1097` |
| `fcntl` `F_DUPFD` and a descriptor received over SCM_RIGHTS are installed with no limit, and `F_DUPFD` pads the table up to a number the app chose | G3 | `f_dupfd_and_scm_rights_ask_the_fd_limit` (`open_limits.rs`). A scan of the source text, not a run | `fcntl(fd, F_DUPFD, 0x7fffffff)`: the loop pushes empty slots until the table is 2^31 long, in the heap every app is served from. `recvmsg` installs each passed descriptor from slot 0 with no compare | `runtime/open/syscall.rs:2086-2097` (`install_ref`), called from `syscall.rs:2044` and `runtime/open/sockets.rs:1265` |
| `dup` adds a descriptor past the limit of 1,024 | G3 | `dup_asks_the_fd_limit` (`open_limits.rs`). A scan of the source text, not a run | With 1,024 descriptors open, `dup(0)` pushes slot 1,024 and returns it. `dup2` on the next lines does compare | `runtime/open/syscall.rs:948-955` |
| `setitimer` reads an AArch64 app's record as four 32-bit words. The record has four 64-bit fields | G4 | `kani_decode_itimerval_aarch64_layout`, `itimerval_reads_the_aarch64_record` (`open_decode.rs`) | The record {interval 1 s, 0 us, value 5 s, 0 us} decodes as (1 s, 0). A value of 0 disarms the timer, so it never fires. The review found no conversion of this record before the decoder (`runtime/arch/linux.rs:88-89` lists both calls as plain words) and did not read all of `enter64.rs` | `runtime/open/decode.rs:91-94`, called at `runtime/open/syscall.rs:3775` with 16 bytes |
| `getitimer` and `setitimer` write the old value back as four 32-bit words for an AArch64 app | G4 | `kani_decode_put_itimerval_aarch64_layout`, `put_itimerval_writes_the_aarch64_record` (`open_decode.rs`) | `put_itimerval(1.5 s, 5 s)` writes the words [1, 500000, 5, 0]. An AArch64 app reads interval seconds as 1 + 500000 * 2^32 and interval microseconds as 5. Its value field is never written | `runtime/open/decode.rs:98-103`, called at `runtime/open/syscall.rs:3781` |
| `gunzip` never reads the CRC-32 of the gzip trailer. Only the decoded length is compared | G4 | `inflate_gzip_wrong_crc_is_refused` (`open_inflate.rs`) | The file `1f 8b 08 00 00 00 00 00 00 03 01 06 00 f9 ff 77 69 6f 6c 65 74 95 a5 f1 95 06 00 00 00` holds "wiolet" with the CRC of "violet". It is accepted. Of 35,700 one-byte changes to a real stream, 16,026 are accepted. Whether a signature or hash covers the file before it is unpacked was not traced | `runtime/open/inflate.rs:207-234`, called from `runtime/open/appstore.rs:2239` and `runtime/open/mod.rs:439` |
| `Huffman::new` accepts a table of code lengths that is not a prefix code, and never refuses | G4 | `inflate_dynamic_over_subscribed_table_is_refused` (`open_inflate.rs`) | The DEFLATE body `0d c0 81 00 00 00 00 00 10 ff d5 20` gives a one-bit code to three symbols. `gunzip` answers `Ok(2)` and writes [0, 0]; zlib refuses it. A wrong answer only: the exhaustive tests found no panic or read out of bounds on such tables | `runtime/open/inflate.rs:57-74` |
| The `/tmp` byte limit is passed by up to 1 MiB. The quota counts the new end of the file, and the file reserves a 1 MiB step | G3 | `tmp_walk_no_app_passes_its_byte_limit`, pinned by `tmp_bytes_counterexample_growth_step` (`open_limits.rs`) | An app holds 18 MiB less 256 KiB. One write of 65,537 bytes to a new file is counted as 65,537 and granted, and 1 MiB is reserved. It holds 19,660,800 bytes, 786,432 past the limit. It does not add up: the next grow counts the real buffers | `runtime/open/tmpquota.rs:45` against `runtime/open/vma.rs:228` |
| A file renamed out of `/tmp` stays charged under its new name, so the app is refused room it does not use. No limit is passed. 32-bit system only, where `fs.rs` holds `/data` too | G3 | `tmp_a_file_moved_out_of_tmp_is_charged_to_nobody` (`open_limits.rs`) | An app writes `/tmp/x` (16 MiB) and `/tmp/y` (2 MiB) and renames both into `/data`. A 1-byte write to `/tmp/z` then answers `EDQUOT`, until the `/data` files are deleted. The review did not check the 32-bit condition | `runtime/open/tmpquota.rs:61-67`, and `:43-44` where the purge keeps any path that still exists |

## GAP

| What is wrong | Guarantee | Shown by | Counterexample | Where |
| --- | --- | --- | --- | --- |
| The service table does not bound the system tier, which is the only tier a phone runs. An operation with no row is allowed | G2 | `kani_services_allows_agrees_with_scan`, `allows_agrees_with_the_scan_for_the_system_tier` (`open_services.rs`) | `allows(Tier::Sys, Op { Display, code 4, key 0 })` is true and the table has no such row. The same for (Gpu, 0xffff, 0). On a host `may` panics for an unlisted operation, but that assert is compiled out of the phone build | `runtime/open/services.rs:374-376` (`allows`), `:385-386` (the host-only assert in `may`) |
| `kill` asks only whether the sender is an ancestor. A core app's `kill` reaches a child that became another owner's app | G1 | `kani_channels_signal_never_crosses_owners`, `kill_never_crosses_owners` (`open_channels.rs`). The owners come from a model of four processes in the proof file, not from `syscall.rs` | Home, pid 22, forks pid 2. Pid 2 runs another app's program and takes that owner. `signal(22, 2, [22])` is a permit across owners. Only Home, Settings and the Agent can do this, and it is how Home ends an app it started | `runtime/open/signal.rs:602-604` (`may_signal`), `runtime/open/channels.rs:112-114` |
| `wait4` hands a core app the exit status of a child that is another owner's app | G1 | `kani_channels_child_status_never_crosses_owners`, `a_wait_status_never_crosses_owners` (`open_channels.rs`). The same model | Home is pid 2. Its child pid 5 became owner `notes` and ended with status 9. `wait4(-1)` by Home returns it | `runtime/open/channels.rs:120-122`, `runtime/open/signal.rs:582` (`wait_pick`) |
| `execve` keeps every descriptor open when it changes the owner. The gate asks nothing | G1 | `kani_channels_exec_inherit_refuses_another_owner` | From owner `home`, pid 5, to owner `notes`, pid 5: a permit, and every descriptor not marked close-on-exec stays open under the new owner. Only a core app's `execve` changes the owner. The harness does not show that an app reaches the crossing | `runtime/open/channels.rs:148-150`, called at `runtime/open/syscall.rs:4564` |
| A `/tmp` name without a leading dot is open to every app, with no check | G1 | `known_failure_a_tmp_name_is_not_shared_unless_a_manifest_says_so` (`open_paths.rs`) | App `alpha` may write `/tmp/notes-draft` and app `gamma`, which has no folder and no manifest entry, may read it | `system/sentinel/decide.rs:289-294` |
| Any app reads any other app's program files | G1 | `known_failure_an_app_does_not_read_another_apps_program_files` (`open_paths.rs`) | Installed app `alpha` gets a read token for `/apps/notes/main.py`, `/apps/notes`, `/apps/beta` and `/apps/settings/libexec/helper` | `system/sentinel/decide.rs:311` (a read outside `/dev`, `/tmp`, `/data` and `/proc` is allowed) |
| An epoll instance watches as many descriptors as it is given | G3 | `epoll_add_asks_a_limit` (a scan of the source text) and `every_row_has_a_limit` (`open_limits.rs`) | One entry for each descriptor number, and descriptor numbers have no limit by the FAULT rows above. With descriptors capped it would be at most 1,024 for each instance | `runtime/open/syscall.rs:2698`, and the row at `runtime/open/limits.rs:208` (`Cap::None`) |
| Nothing limits what one app takes of the runtime's heap | G3 | `every_row_has_a_limit` (`open_limits.rs`) | Nothing adds up what the heap holds for one app. An app is closed only once the heap is already low, and only if it is the largest holder by pipe bytes | `runtime/open/limits.rs:218` (`Cap::None`), `runtime/open/lifecycle.rs:255` (`heap_victim`) |
| An app's `/tmp` files and their quota charge stay when the app ends | G9 | `everything_an_app_holds_is_given_back_when_it_ends`, pinned by `tmp_charge_outlives_the_process_that_made_it` (`open_limits.rs`) | An app writes 18 MiB less 256 KiB to `/tmp` and ends. The bytes stay in the runtime's heap, and a new process of that app starts with 256 KiB of room. `/data` also stays, by design: removing the app frees it | `runtime/open/limits.rs:210-211` and `:215` (`Release::Never`) |

## GLUE

In every row here `sysui.rs` `may` gives a permit, and the command is refused later by the arm that runs it or by the Sentinel. Neither of those is built in this crate, and the review did not read them. So no app is shown to get the command. The rule is in two places and only one is proved.

| What is wrong | Guarantee | Shown by | Counterexample | Where |
| --- | --- | --- | --- | --- |
| `may` alone permits an installed app in front `open PATH` and `launch PATH` | G2 | `public_app_gets_no_permit_for_a_system_command`, pinned by `public_app_system_commands_may_alone_permits_are_exactly_these` (`open_commands.rs`) | A caller with `front` set and nothing else, line `open /apps/x`: `may` is `Ok`. The Sentinel keeps both for `system`; `manifest.rs` `sys_refused` refuses | `runtime/open/sysui.rs:470` (the rule row), second place `runtime/open/manifest.rs:266` |
| `may` alone permits every caller `shield-link` with no word | G2 | The same test | `Caller::default()`, locked and covered included: `Ok`. The Sentinel keeps `shield-link` for `system` | `runtime/open/sysui.rs:665`, second place `system/sentinel/decide.rs:220` |
| `may` alone permits an installed app in front `power off` | G2 | `kani_commands_installed_app_no_permit_for_power_off`, `public_app_gets_no_permit_for_a_command_its_arm_keeps_for_the_phone`, pinned by `public_app_arm_commands_may_alone_permits_are_exactly_these` (`open_commands.rs`) | A caller with `front` set and nothing else: `may(power off)` is `Ok`, under a cover too. The Sentinel asks no capability for `power`; only the arm refuses | `runtime/open/sysui.rs:628`, second place `runtime/open/power.rs:318` (`power_command`) |
| `may` alone permits any unlocked caller `install-app .undo`, and an installed app in front `.remove` and `.clear` | G2 | `kani_commands_installed_app_no_permit_for_install_app_undo` and the same plain test | `Caller::default()` (installed, behind, unlocked): `may(install-app .undo)` is `Ok`. Refused by the Sentinel (the capability `install-apps`, which an installed app can hold by consent) and by the arm | `runtime/open/sysui.rs:651`, second place `runtime/open/device.rs:4298` (`sys_remove_app`) |
| `may` alone permits any plain image app `power reboot`, `vpn`, `storage` and the five `store-*` commands, in front or not, locked or not | G2 | `public_image_app_gets_no_permit_for_a_system_or_arm_command`, pinned by `public_image_app_system_and_arm_commands_may_alone_permits_are_exactly_these` (`open_commands.rs`) | A caller that is an image app with no other flag, locked and covered: `may(power reboot)`, `may(vpn x)`, `may(storage x)` and `may(store-verdicts x)` are all `Ok` | `runtime/open/sysui.rs:456` and `:459` (the `IMAGE` rows), second places `power.rs:318`, the Sentinel, and `device.rs:2483` and `:4425` |
| `limits::take` has no caller. Each place that takes still compares for itself, so the proof of `take` says nothing about the phone | G3 | `take_is_asked_by_the_runtime` (`open_limits.rs`). A scan of the source text | No file of `runtime/open` but `limits.rs` names `limits::take`. The compares are at `syscall.rs:368` and `:958` and `sockets.rs:295` | `runtime/open/limits.rs:278` |

## LATENT

| What is wrong | Guarantee | Shown by | Counterexample | Where |
| --- | --- | --- | --- | --- |
| `Ui` keeps the arming of one prompt for the prompt raised in its place, so the second can be answered with no quiet time of its own | G5 | `ui_alone_a_prompt_raised_in_place_of_another_is_armed_afresh` (`open_states.rs`) | `ask(pid 5, MIC)`, `arm(T0)`, `withdraw(5)`, `ask(pid 6, CAMERA)`, then a touch on Allow down and up after the quiet time of the first: the answer is (6, true). Not reached on the phone as read: Display's `settle` arms afresh when the overlay changes and clears `prompt_armed`, and `system_touch` drops a touch on a prompt that is not armed | `system/compositor/trusted.rs:1031-1055` (`ask` and `withdraw` leave `armed` and `taps`), `:1080`. The callers that hide it: `system/compositor/server.rs:3172-3187` and `:2569` |
| `Ui::touch` under the screen capture sheet answers the app prompt beneath it | G5 | `ui_touch_under_the_capture_sheet_answers_no_app_prompt` (`open_states.rs`) | `ask(pid 5, MIC)`, the capture sheet goes up, `arm(T0)`, a touch on the place of the prompt's Allow after the quiet time: the answer is (5, true). Not reached on the phone as read: `system_touch` judges the sheet itself and returns before `Ui::touch` | `system/compositor/trusted.rs:1066-1091`. The caller that hides it: `system/compositor/server.rs:2576-2591` |
| `Consent` drops its oldest answer at the 33rd, so its own record of a denial can be lost in one boot. Its comment says an answer is kept for the boot | G5 | `consent_answer_is_kept_for_the_boot` (`open_states.rs`) | Owner `first` is denied the microphone. 32 more prompts are answered. `decided("first", MIC)` is `None` and a new request answers `Prompt`. Classed by reading for this file: the prompt does not come back on the phone, because the same answer is also recorded in the grants book (`runtime/open/trusted_ui.rs:1205-1208`, `runtime/open/manifest.rs:277-283`), and `Consent` is asked only when that book has no answer (`system/sentinel/decide.rs:184-188`, `manifest.rs:190` and `:291`). Every capability that can reach the prompt this way is one the book keeps (`system/sentinel/common.rs:161-174`). The book has its own bound of 64 owners and drops the oldest (`decide.rs:155-157`); that was read, not tested | `runtime/open/sysui.rs:113-120` |
| `sealed::widen` adds an offset and a length with no check | G4 | `sealed_widen_does_not_overflow` (`open_bundle.rs`) | `sealed::widen(first, u64::MAX, 1)` on a mounted chunked bundle panics with "attempt to add with overflow" in a build with overflow checks and wraps in one without. Both callers pass a 32-bit file offset plus an offset. `appstore.rs` bounds that offset. Whether `pagein.rs` does was not traced | `runtime/open/bundle_sealed.rs:165`, called from `runtime/open/pagein.rs:274` and `runtime/open/appstore.rs:2145` |
| `sealed::check` cuts the chunk number to 32 bits, so a place far past the bundle is checked as a chunk inside it | G8 | `sealed_check_refuses_a_place_past_the_table` (`open_bundle.rs`) | The bytes of chunk 0, offered at the start of the payload plus 2^48: `check` answers true. Callers pass offsets below 2^33 today | `runtime/open/bundle_sealed.rs:179`, and the unchecked `k0 + i as u32` at `:182` |
| `Plan::mixed_pages` misses code and data that share the last 4 KiB page of the 64-bit space | G4 | `kani_elf_mixed_pages_finds_a_shared_last_page`, `mixed_pages_finds_a_shared_last_page` (`open_elf.rs`) | Segments at `0xffff_ffff_ffff_f000` (flags 5) and `0xffff_ffff_ffff_f800` (flags 6), each 1 byte long. The rounded end saturates, each page range is empty, and the answer is false. No shipped code calls `mixed_pages`; only `runtime/open/tests/abi_host.rs` does. The loader refuses such a segment as too high | `runtime/open/elf.rs:253` |
| `put_stat` reports 0 blocks for a size within 511 of the largest | G4 | `kani_decode_put_stat_blocks_cover_the_size`, `put_stat_blocks_cover_the_largest_size` (`open_decode.rs`) | A size of `u64::MAX` gives `st_blocks` 0. No store holds such a file: the largest is 16 MiB | `runtime/open/decode.rs:185` |
| The Sentinel asks no capability for a command line with no word | G2 | `sys_cap_of_needs_system_for_an_empty_verb` (`open_commands.rs`) | `policy::sys_cap_of("", None)` is `None`. `Command::parse` never yields an empty verb, so no line from an app reaches it | `system/sentinel/decide.rs:217-219` (`w.next()?`), through `runtime/open/policy.rs:275` |

The test file marks the `Consent` row FAULT, from the report that wrote the test. The reading above puts it here. The mark in `tests/open_states.rs` should say LATENT.

## LINUX

`decode.rs` says at its top that sums and products wrap and that "a time an app made absurd stays the app's own trouble". Each row is a place where Linux would refuse or clamp. None is a fault in the file's own terms. They are kept so that the choice is visible.

| What is wrong | Guarantee | Shown by | Counterexample | Where |
| --- | --- | --- | --- | --- |
| A `timespec` with a second or more of nanoseconds is accepted. Linux answers `EINVAL` | G4 | `kani_decode_timespec32_refuses_nanoseconds_of_a_second_or_more`, `timespec32_refuses_a_whole_second_of_nanoseconds` (`open_decode.rs`) | Seconds 0, nanoseconds 1,000,000,000 decodes as 1,000,000,000 ns | `runtime/open/decode.rs:40-47` |
| A `timeval` with a second or more of microseconds is accepted. Linux answers `EDOM` for a socket timeout | G4 | `kani_decode_timeval32_refuses_microseconds_of_a_second_or_more`, `timeval32_refuses_a_whole_second_of_microseconds` | Seconds 0, microseconds 1,000,000 decodes as 1,000,000,000 ns | `runtime/open/decode.rs:69-76`, called from `runtime/open/sockets.rs:235` |
| A 64-bit `timespec` is read from 12 bytes of its 16, so an unmapped last word is not a fault | G4 | `kani_decode_timespec64_wants_all_sixteen_bytes`, `timespec64_refuses_twelve_bytes` | 12 zero bytes decode as 0 | `runtime/open/decode.rs:42`, and `runtime/open/syscall.rs:397` reads 12 bytes on purpose |
| The high word of a 64-bit `timespec`'s nanoseconds is never read | G4 | `kani_decode_timespec64_reads_the_high_word_of_nanoseconds`, `timespec64_refuses_nanoseconds_of_two_to_the_32` | Seconds 0, nanoseconds 2^32 decodes as 0. Linux answers `EINVAL` for a 64-bit app and ignores the word for a 32-bit app that uses the 64-bit calls, so a fix needs the app's ABI | `runtime/open/decode.rs:42` |
| A 64-bit `timespec` wraps on large seconds | G4 | `kani_decode_timespec64_does_not_wrap`, `timespec64_refuses_seconds_that_wrap` | Seconds 18,446,744,074 decodes as 290,448,384 ns: a wait of 584 years becomes 0.29 s | `runtime/open/decode.rs:46` |
| A 64-bit `timeval` wraps on large fields | G4 | `kani_decode_timeval64_does_not_wrap`, `timeval64_refuses_seconds_that_wrap` | Seconds 18,446,744,074 decodes as 290,448,384 ns: a huge socket timeout becomes a short one | `runtime/open/decode.rs:75` |

Two more differences from Linux are pinned by harnesses that pass, so they carry no mark. `sockaddr::parse` accepts an `AF_INET` address of 8 to 15 bytes, where Linux wants 16. It also maps `::ffff:127.0.0.1` and `::1` to one address, so the bytes an app reads back can differ from the bytes it wrote (`kani_sockaddr_accepted_input_round_trips`).

## Faults in code no proof reaches

These are in files this crate cannot build (`syscall.rs`, `sockets.rs`, `shm.rs`, `pagein.rs`), or they are facts about visibility that no run can show. The first four also have rows above, because a test scans the source text for them. A scan checks the text it anchors on and says "fix this scan" if the code moved. It is not a run of the code.

| What is wrong | Guarantee | How it is known | Where |
| --- | --- | --- | --- |
| `dup` past the descriptor limit | G3 | Read, and a source scan (`dup_asks_the_fd_limit`) | `runtime/open/syscall.rs:948-955` |
| `F_DUPFD` and SCM_RIGHTS receive past the descriptor limit, and the padding loop | G3 | Read, and a source scan (`f_dupfd_and_scm_rights_ask_the_fd_limit`) | `runtime/open/syscall.rs:2086-2097`, `:2044`, `runtime/open/sockets.rs:1265` |
| Epoll interest has no limit | G3 | Read, a source scan and the table row | `runtime/open/syscall.rs:2698` |
| No limit for one app on the runtime's heap | G3 | Read, and the table row. No test can show the absence | `runtime/open/limits.rs:218`, `runtime/open/lifecycle.rs:255` |
| An ended child's record stays with its parent until the parent waits. At most 64 for each parent, and a full list makes `fork` answer `EAGAIN` | G9 | Read only. The table cannot express it, so there is no failing test. `how_each_row_is_released_today` pins the row | `runtime/open/syscall.rs:4209-4217`, row at `runtime/open/limits.rs:193` |
| A descriptor of any kind is passed over SCM_RIGHTS to any owner. The gate is given one app and asks nothing, and the queue does not record the sender | G1 | Read only. The harness for it was removed: a gate that sees one app cannot state a crossing | `runtime/open/channels.rs:141-143`, called at `runtime/open/sockets.rs:1195` and `:1261` |
| A shared `/data` mapping takes any holder's writes with nothing asked beyond the open. AArch64 only | G1 | Read only, for the same reason | `runtime/open/channels.rs:155-157`, called at `runtime/open/syscall.rs:2507` |
| The gate for program files has no caller. The read is decided in the Sentinel (the GAP row above) | G1 | Read only | `runtime/open/channels.rs:161-163` |
| `open` with `O_CREAT` and no write mode can reach `create_as` with a path that was asked about for reading only. It needs the runtime to see a file that the app's own look does not, and that state is not shown to be reachable | G1 | Read only. A test ran a copy of the three lines and was removed, since a copy is not the shipped code | `runtime/open/syscall.rs:1518` and `:1742`, `runtime/open/paths.rs:109` (`Seen::to_make`) |
| Any file of `runtime/open` can make a `Seen` or a `Writ` with no check: the constructors are `pub(super)`. The compiler stops code outside `runtime/open` only | G1 | Read, and confirmed by the compiler from outside (`Writ::checked` from a test is error E0624). A test that made the token itself was removed, since it could not pass | `runtime/open/paths.rs:89-131` |
| A core process that forks and then itself runs another app's program becomes a public app that is the parent of a core process, and may then signal it and take its status | G1 | Read only. The model in `rules_channels.rs` assumes it away and says so | `runtime/open/manifest.rs:396` (`exec_identity`), `runtime/open/signal.rs:602` |
| The emulator's install command stores `(offset + len) as u32`, so a chunk at an offset near 2^32 can set the count of bytes written back to a small number. Not confirmed as harm | G4 | Read only. The module builds only for the AArch64 emulator board | `runtime/open/shm.rs:727` |
| `span` adds a file offset and an offset before it calls `sealed::widen`. If the second can be large, that add overflows first | G4 | Read only, and not verified | `runtime/open/pagein.rs:269-274` |

## What could not be proved as shipped

Each line is a property a proof was wanted for, and the shape of the shipped code that stopped it. They are the input to the next refactor. Kani ran with a 4 GiB limit on the solver, and "too large" below means it passed that limit or the time limit.

**`runtime/open/syscall.rs`, `sockets.rs`, `device.rs`, `trusted_ui.rs`, `mod.rs` (the dispatch).** None builds on a host, so none is in a proof.

- The descriptor, epoll and heap limits are in this glue. A proof needs the places routed through `limits::take`, or `install`, `install_ref` and `dup` moved into a pure function over the descriptor table.
- The order of calls in `rename` (`tmp_grow`, the file system call, `tmp.renamed`) is stated again in the test's model. A small function next to `tmpquota.rs` would remove that model.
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

**`runtime/open/tmpquota.rs`.** `Quota::owners` (`:23`) is private, so the walk checks the quota against a reference list and cannot read its own. Kani is not used: strings and a map. "Never underflows" holds because the file has no subtraction and no stored total. That is shown for the walks, not for every sequence.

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
- `gunzip` hands `inflate` the body up to the end of the file, so the decoder can read the 8 trailer bytes as data. "The body lies before the trailer" is not provable as written.

**`runtime/open/bundle.rs` and `bundle_sealed.rs`.**

- `parse_metadata` (`bundle.rs:201`): Kani was too large on the string code it calls for each path, even with one record. Tested, not proved.
- `bundle_sealed.rs` keeps its lists in thread-local values on a host, which Kani 0.68.0 does not compile (as an earlier comment says; not reproduced). All of `sealed` is tested only.
- `check_chunk` on a whole chunk needs SHA-256 replaced by a stub, and the wrapper does not allow stubs. So "a chunk is checked before it is used" is proved for the guard only.
- `check_chunk` (`bundle.rs:287`) works out the table place in `usize`, which can overflow on the 32-bit runtime for a header that was not parsed. No harness or test here runs with a 32-bit `usize`.

**`runtime/open/shm.rs`.** The code that turns a cursor into a slot address is written in place with raw reads, in a module built only for the AArch64 emulator board. None of it is proved. `shm_ring.rs`, which it calls, is.

**`runtime/open/cmsg.rs`.** `decode_rights(8, ..)` on a 32-bit host, where a 64-bit length would be cut, is covered by nothing. An earlier comment says the 32-bit runtime runs only 32-bit apps; that was not verified.
