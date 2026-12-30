# Standalone game projects and private Store mods

This branch extends the existing standalone Agent. It does not publish Store forks, change permissions or install an OS image. Real-device acceptance remains separate from component proofs.

## User flow

An installed Store app's detail page offers **Private mod with Violet**. The draft carries the installed verified release receipt's author, repository, full source commit and original downloaded artifact hash. Missing pins fail instead of selecting a default branch. The Agent's `import_store_source` reads that exact commit and preserves a private immutable file tree and license. Every downloaded blob is checked against GitHub's immutable tree. Links/submodules, truncated results, path traversal, unknown license and oversized trees fail. The selected installed bundle is independently hashed and rechecked before preparing a new mod. Source availability does not claim a reproducible match to the original released executable.

The model inspects individual files with `read_import_file`, then asks `prepare_store_mod` for a new identity and exact text replacements. Unchanged source/assets and original license files copy directly. Existing app IDs cannot become the new mod. Installation retains the existing confirmation card and normal sealed bundle path.

After installation, `read_native_project_file` and `prepare_native_edit` update the exact owned ID. Each old text must match once. The entire source tree, original attribution, runtime assets and exact executable enter the existing Git history. Restore reuses the historical executable and files without rebuilding. Failed builds/canceled cards leave the installed app intact. Source fingerprints and history HEAD protect installation against intervening changes.

## Build contract

The native worker keeps its existing `{language,source}` protocol. Source may be a `VIOLET-SOURCE-TREE-1` newline followed by JSON `{entry,units,files,origin?}`. Each file is `{path,hex}`. Up to128 regular files/8MiB decoded; existing16MiB serialized-source bound also applies. C compiles entry plus explicit additional units. This supports C programs that include implementation .c files without accidentally compiling tests/examples. Rust supports local modules and embedded assets. Files below `assets/` also install read-only at `/apps/NAME/assets/`, with every byte checked. No upstream scripts, Cargo hooks, custom shell, compiler paths or arbitrary flags run.

Rust can link the fixed sealed `/apps/violet-sdk/lib/` libraries. All SDK files are checked against pins.json before use. It must be target AArch64 musl, Rust1.98.0. No arbitrary external crates or proc macros are accepted. Local crate dependencies needing Cargo remain a documented gap; local modules and shipped Violet dependencies work.

`build-sdk.py` builds the shipped Violet library and transitive dependencies with an exact Rust1.98.0 host compiler and matching target sysroot. Official compiler archive SHA287edbc2e285b9c23ef7b085413b90cb8539909eda9c4b49f2a55ec0b52819d4, host std SHA48c05269ed36fb5f0a8438065156891fe59fcb868d90cfed9b7209540d54b2ce, target std SHA36f82e96e86ec8a02d0a0a66574f4b7be086771cec41bb8e9d40ba5cbd64c93a. Paths are remapped. Two fresh builds produced identical36,765,696B SDK packages, SHAdf819bb8e32bab8064f5b703ffc5e4ec0ccec1ca36c1db04049372f12040fb3c. Package includes pins and inert Python entry, no network/install capabilities.

## Verification so far

- Agent and Store host suites pass, including unique-edit, binary asset, stale metadata and complete tree Git restore/redo checks.
- Native worker real compiler tests pass multi-unit C, Rust module+binary include, existing failure/receipt/cleanup cases, unmodified52-file Arrakis C commit a56b68a1c2152aed5383ead8b9386f2c2b508e1f and unmodified Bastion Rust source with the matching Violet SDK. These are host cross-compiler proofs.
- Shipped HTTPS code fetched Bastion at a561429647b949e42f56973d0bc00fb897e085fe,5 files, verified every blob/license. This is live network source proof on host.
- Isolated emulator component builds, gameplay and signed-in phone flows remain in progress. No SGL3 action is claimed by this branch. The old512MiB app extent cannot hold tools plus SDK. The setup track's factory test image provides a2GiB app extent with1.5GiB RAM.

Run normal host tests with `cargo test --manifest-path apps/Cargo.toml -p agent -p store --offline`. Native worker compiler tests are opt-in through existing ignored test, as documented in native-builder/README.md. The live source test is ignored by default and requires VIOLET_STORE_SOURCE_REPO and VIOLET_STORE_SOURCE_COMMIT. No CI jobs or QEMU test targets were added.

The later component run diagnosed that workspace release LTO leaves the SDK's code as LLVM bitcode. The preferred SDK now disables LTO while retaining library optimization3, supplying AArch64 machine-code archives. SDK687ccd0ca34f813845fa2bf810b5c40e30f5d45cacde719c23cbcb27d3899169 (34,668,544B) supersedes the earlier SDKs. The unchanged full Bastion game then compiled in the guest in162.215s; Arrakis compiled12.883s. Both were packaged on guest, installed by test transport, launched and played. Guest stop/start preserved Arrakis25.4m/3eaten and BastionBestWave1. Native audio remains denied by the existing capless manifest. This does not establish phone ChatGPT acceptance; follow PHONE-HANDOFF.md. No physical device was accessed by this track.
