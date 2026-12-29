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
