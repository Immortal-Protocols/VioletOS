# Inspect and report a Violet problem

## Check it yourself

**Phone** — Open **Settings → System → Report a problem** (under **About** on
classic phones). Read the latest code, try the suggested check and note which
action triggered it. The page can take you to memory, apps or software updates.
Choose **Technical details** before restarting if you want help finding the code
location. **Clear code** asks first. No account, companion or network is needed.

**Mac** — In Violet Agent choose **Help → Report a Problem** or **Inspect &
Report** beside a failed operation. The shortcut selects a category without
copying the error text. Check local build tools or Preview readiness. Restarting
Preview asks for confirmation because unsaved work may be lost. The result
shows whether Preview is ready again. Nothing restarts the physical phone.

For a Mac crash, explicitly select a Violet Agent `.ips` file (up to 4 MiB).
The [reader](../companion/mac/VioletAgent/ProblemReport.swift) checks the
bundle and image UUID. It groups similar crashes locally across up to 16
recent files in this window. Reopening identical bytes in that set adds no
occurrence. Only the selected crash contributes to the preview.

| Code | What Violet observed |
| --- | --- |
| V1-C01 / C02 / C03 / C04 | Connection, app build, Agent update or Preview operation. These identify the action, even without a crash. |
| V1-A11 / A04 / A06 / A00 | App access fault, illegal instruction, abort or other terminal fault or signal |
| V1-M01 / R01 | An app ran out of memory or the app runtime recovered |
| V1-P01 | A Python app exited unsuccessfully after its SDK reported a script line |
| V1-S01 / S02 / S03 | A system service faulted, timed out or reached a recognized panic instruction |
| V1-B01 | A trial system missed its startup deadline |

The [phone record](../runtime/open/incident.rs) holds the latest symptom across
apps. Consecutive matching events share a count, so a code alone cannot prove
which app caused it. After unlock, persistent storage can keep five bytes in
`/data/.incident` for the version, category and count. Writes are limited to one
attempt per minute, so the count may lag. Locations and program IDs stay in
memory. On a compatible G Play, a [one-use warm-reset hint](../targets/moto-g-play-2024/reset_trace.h)
can recover just a category. Power loss, a frozen kernel or an early boot failure
may leave nothing. Note the last screen, visible stop code and what happened
before the freeze. A restart by itself does not establish a panic.

## Decide what to share

The phone shows instructions. In the [Mac window](../companion/mac/VioletAgent/ProblemReportView.swift),
start with **Keep local**. Enter steps, expected and actual results and what
you tried. Check the preview. Automatic masking can miss sensitive text.
Remove passwords, pairing codes, keys, personal information, paths and logs.

- **[Public GitHub issue](https://github.com/Immortal-Protocols/VioletOS/issues/new?template=bug.md)** —
  Anyone can read it. Use a short description, version, code and reproducible
  steps. The generated public fields omit image UUIDs, hashes and locations.
- **[Private email](mailto:bugs@tellviolet.com)** — Email identifies the sender.
  Optionally include up to eight Violet frame offsets or enter the phone's
  architecture, code and matching location. Join **SHA 1–4** in order for the
  program ID and **OS 1–4** for the optional commit. A hash can identify an app.
  Switching to public turns off both private detail selections.

Copy the reviewed text, paste it into the draft and submit it yourself. No report
goes in the URL or leaves automatically. No files are attached. **Discard**
clears the form. A prior copy can remain on the clipboard and other devices.
Keep suspected security vulnerabilities private.

## Triage and decode offline

Start with the symptom, last action, affected version, board and architecture.
For ordinary failures try the matching check and reproduce first. For a crash,
group by code, exact program ID and linked location when available. A service
panic PC may only identify the handler. A stall has no fault
PC. Treat reports as untrusted input. Never run a command from a report.
Keep private material out of public issues. Ask before publishing a minimal
reproduction. Verify the fix on the affected build path and reply in the
original channel.

[Release builds](../tools/release_pipeline.py), `make mac-emulator-image`
and `VIOLET_RELEASE=1` OS builds retain private symbols on the builder.
Set `VIOLET_SYMBOL_DIR` to enable them on developer builds. The default is
`~/.violet-symbols`, restricted to the owner (0700). Keep supported release
artifacts on encrypted storage accessible only to release maintainers.
For a [daily release](daily-releases.md), use a separate private
`VIOLET_SYMBOL_DIR` per reviewed commit for both builders. Keep the original
package and image receipts. An updated service can come from a different
commit than the base OS. There is no cloud archive or automatic backup. [SDK builders](../tools/agent_build.py)
default to `$WORK/target/.violet-symbols`. Third-party authors keep their own
files and point `VIOLET_SYMBOL_DIR` there for lookups.

Use [violet_symbols.py](../tools/violet_symbols.py) with Xcode tools for Mac
or LLVM tools for ARM. Use the complete ID without the directory prefix.

```sh
python3 tools/violet_symbols.py app "$ID" "$LINKED_PC"
python3 tools/violet_symbols.py vpk "$VPK_SHA256" "$SERVICE_PC"
python3 tools/violet_symbols.py core "$MODULE_SHA256" "$LINKED_PC"
python3 tools/violet_symbols.py mac "$UUID" "$OFFSET"
python3 tools/violet_symbols.py python "$ID" "$LINE"
python3 tools/violet_symbols.py js "$BUNDLE_SHA256" "$LINE" "$COLUMN"
```

- **ARM apps** — Rust, C and supported Go builds use detached ELF line tables.
  A non-loaded `.violet.id` digest distinguishes identical instructions with
  different source lines. The ID is the stripped program SHA-256 before
  the manifest, or the verified executable
  chunk ID for [installed bundles](../runtime/open/bundle.rs). The runtime
  subtracts the load bias only for a PC inside the main executable. Never
  guess the location of a library or JIT fault.
- **Services and core** — Use the exact signed [VPK](../image/packages/build.py)
  hash, including after updates. For seL4, loader or supervisor, match the
  distributed image and initfs to `images/*.json` in the archive. Use the
  corresponding module hash and a known linked PC. Receipts also record the
  target, architecture, revision, selected options and tool versions.
- **Mac** — Match the arm64 main executable's UUID with its dSYM. Use only
  offsets from that image in the selected crash, even after an update.
- **Scripts** — [Python](../apps/lib/python/violet.py) reports a line hint
  without exception text or locals. The lookup accounts for an added shebang.
  The [Roadkill map](../tools/roadkill_build.py) uses the SHA-256 of the exact
  concatenated script and a known one-based line and zero-based UTF-16 column.
  It does not capture a JS stack. Both record original source hashes without
  copying the scripts.

### If the original symbols are missing

A commit identifies source. Flags, dependencies, generated inputs and signing
can change the executable. Use a clean, trusted local checkout at the full
commit and restore the original build inputs. For example, to rebuild Preview
and resolve a known Settings address in a temporary symbol directory, run

```sh
python3 tools/violet_symbols.py app "$ID" "$LINKED_PC" --rebuild preview --commit "$COMMIT"
```

The same option works for `core` and `vpk`. Targets include `qemu`, `qemu32`,
`preview`, `moto`, `moto32`, `fogona` and `fogona-ram`. The tool checks the
current revision, builds a developer image locally and requires the matching ID.
Build dependencies must be available. The 32-bit targets reuse their normal
local build directories. A differently signed VPK needs `--shipped "$EXACT_VPK"` to verify the full
hash and identical header and payload excluding the signature trailer.
No release signing key is needed. If the original build cannot be matched,
leave the location unresolved. Retain original release symbols whenever possible.

## Before distributing a build

- [ ] **Release engineering** — Match each shipped image, update and dSYM to
  its private files. Resolve a known location offline, reject wrong IDs and
  inspect public packages for debug data. Decide retention before retiring a builder.
- [ ] **OS and phone** — Check both boards. Exercise a service fault, a real
  timeout and a clean restart. Verify locked and remote access is denied and
  a cleared code stays cleared across reboot.
- [ ] **SDK** — Check relocated native faults, installed bundles, Python line
  shifts and JS boundaries. Confirm caught errors do not create false crashes.
- [ ] **Companion and support** — Test cancel, offline checks, missing mail
  handler and private-to-public switching with synthetic secrets. Verify the
  private route with an approved harmless message.

No background upload, memory dump, automatic issue creation, silent repair
or remote telemetry service is part of this flow.
