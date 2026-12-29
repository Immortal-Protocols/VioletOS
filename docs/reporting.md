# Inspect and report a Violet problem

**On a phone** open Settings → About → Report a problem. Check the last code
and try the suggested step. The code describes the latest recorded event in the
current app runtime. It can be from a different app. A fresh runtime clears it.
No report leaves the device. A freeze or failed boot can leave no evidence.
Write down any stop code visible on the phone before restarting it.

| Code | Meaning |
| --- | --- |
| V1-A11 | Unhandled memory access fault or terminating SIGSEGV |
| V1-A04 | Illegal instruction or terminating SIGILL |
| V1-A06 | App aborted |
| V1-A00 | Other terminal fault or core-generating signal |
| V1-M01 | App closed on its own out-of-memory path |
| V1-R01 | Open Runtime recovered after a fault |

**On Mac** open Violet Agent → Help → Report a Problem. Choose the area.
For a phone, select the code by hand. For Preview, you can restart after saving
your work. For a Mac crash, choose the Violet Agent .ips file. This reads up to
4 MiB plus one byte locally. Only a matching Violet Agent bundle and image
UUID are accepted. The report omits paths, device and account identifiers,
logs, registers, unrelated images and exception messages.

Review what you typed and remove anything private. Keep the report local or choose public GitHub or
private email to bugs@tellviolet.com. Private email can include up to eight
Violet frame offsets if you opt in. Email identifies the sender. A report
copied to the system clipboard may be available to other apps and devices.
Paste it into the draft and submit it yourself. Discard clears the form.
It does not clear a previously copied report from your clipboard.

For security vulnerabilities, use private GitHub Security Advisories.
Keep private reports out of public issues unless the reporter agrees.

## Maintainers

Group reports by area, failure, build and first matching location. Record the
reproduction, attempted fixes and verified fixed version. A phone code alone
is a category. Never infer the binary or a call stack from it.

Both Mac release commands archive the main app dSYM after compilation.
VIOLET_RELEASE=1 builds keep debug-only service ELFs with line tables outside
the distributed VPK. Set VIOLET_SYMBOL_DIR on a developer build to opt in.
The directory defaults to ~/.violet-symbols on the builder and must be owned
by the builder with mode 0700. Keep it on an encrypted volume outside public
release directories, back it up privately and restrict access to maintainers.
No archive is uploaded by these scripts. Losing the builder's only copy loses
the ability to decode that build.

Use the Image UUID and optional Offsets from a reviewed private Mac report.
For a service, obtain the exact signed package from the affected catalog
and a linked program counter from a trusted diagnostic source. Use the
package SHA-256, never the shorter USB checksum. An updated package can
differ from the one in the factory image. Examples with shell variables follow.

```sh
python3 tools/violet_symbols.py mac "$UUID" "$OFFSET"
python3 tools/violet_symbols.py vpk "$VPK_SHA256" "$PC"
```

This first version supports the arm64 Mac main executable and fixed-address
Violet service packages. It needs Xcode tools for Mac or llvm-symbolizer for
ARM. For raw supervisor records first distinguish VM fault PCs from stalls,
data addresses and packed process-manager panic candidates. Never feed a
runtime address from a relocated open app to the fixed-address decoder.

## Remaining work and acceptance checks

The critical path is a build identity that survives installation, matching
symbols that survive the build machine, then a way to collect just enough
evidence to look up a location. Keep self-inspection available without an
account, a network or a working companion.

- [ ] **Release engineering** — Record a manifest for each shipped image and
  update. Map the board, architecture, source revision, toolchain, boot slot,
  service hashes and app IDs to exact artifacts. Cover the loader, seL4 and
  supervisor as separate linked images. Extend [the release pipeline](../tools/release_pipeline.py)
  and [the package builder](../image/packages/build.py). Decide who can
  restore encrypted backups and how long to keep old builds. Before release,
  resolve a known fault on a second offline machine, refuse the wrong build,
  and scan public downloads for private symbols.
- [ ] **OS and phone** — Distinguish a service restart, a watchdog stall and
  a panic using [the supervisor](../system/supervisor/supervisor.c) and
  [existing USB diagnostics](../services/usb-diagnostics/host/moto_debug.c).
  Keep the existing unlock and consent checks. Decode the AArch64 fault
  label before interpreting its words. Test both Moto boards with a recovered
  service, an unresponsive device and an interrupted boot. Decide whether a
  single clearable next-boot record is worth a storage write. Power loss or
  a dead kernel may leave only a witness account.
- [ ] **SDK and runtime** — Extend [agent builds](../tools/agent_build.py)
  and [system app packaging](../tools/build_initfs.py) before stripping.
  For native Rust, C and other ELF apps keep matching DWARF, module hashes
  and linked addresses. Record the load bias from [the loader](../runtime/open/elf.rs)
  so relocated PCs resolve on both ARM widths. For Python keep the exact
  source revision and sanitized traceback locations, never locals. Only
  transformed scripts need a source map paired with the generated bundle
  hash and line/column. Keep third-party symbols with the app author.
  Test a caught error, a fatal fault and two versions with the same app name.
- [ ] **Companion and support** — Give ordinary build, connection and
  Preview errors a short code and one safe next step at the failure site.
  Reuse [Preview diagnostics](../companion/mac/VioletAgent/Emulator.swift)
  and the same report window. Test offline inspection, cancel, unavailable
  mail, and private-to-public switching with synthetic secrets. Confirm the
  forwarded mailbox receives a harmless test before announcing it.

No background uploads, raw log bundles, memory dumps, automated issue filing,
silent repairs or new telemetry service. A suggested fix must say what it
changes, ask before interrupting work, and let the user check the result.
