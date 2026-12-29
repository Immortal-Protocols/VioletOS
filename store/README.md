# Store publication and recovery

This checkout has **no active signing keys**. Empty public key and
signature files keep Store publication off. Files under `tests/` are the
output of the Python publisher with ephemeral keys and fabricated metadata.
No private fixture key is retained. Use OpenSSL 3 or later.

## Release gates

1. Maintainers must agree on who can sign verdicts, how to recover keys,
   and what evidence counts as review. Record that review standard here
   **before the first signature**. Reviewed records an examination of an
   exact repository and binary. It makes no guarantee about the program.
2. Keep the P-256 private key offline. Check `verdicts.json` by hand and
   increment its independent sequence for any change. A reviewed entry
   has a numeric repo_id, a lowercase SHA-256 and a date. A block has a
   reason and either a repo_id or a SHA-256. Blocks accumulate permanently.
   Run `python3 tools/store_index.py verdict-payload PATH` on the reviewed
   revision. Sign those exact bytes with ECDSA P-256 and SHA-256, committing
   the DER signature as hex in `verdicts.sig`. Date and reason are public
   review notes in git. Only decisions are included in the signature.
3. The two image pins are hex, a 32-byte Ed25519 public key in `index.pub`
   and an uncompressed 65-byte P-256 point in `verdict.pub`. The CI key is
   the Ed25519 PEM in the main-only github-pages environment secret
   STORE_INDEX_KEY. Only the signing step receives it. Never put the
   offline key in GitHub. Coordinate pin changes with OS delivery.
4. Rehearse a combined artifact before enabling clients. The single
   Missions workflow runs from main. Keep MISSIONS_OWNS_PAGES=true.
   STORE_INDEX_ENABLED=true adds hourly Store builds to existing daily and
   issue updates. Stage the pins, signed decisions, environment and first
   manual run together. A manual dispatch defaults to inspection only.
   Use bootstrap only on the first run, when the index returns 404. Check
   missions.json, store-index.json and store-index.json.sig before a
   separately authorized deployment. After bootstrap, never reset a lost
   index to sequence 1. Restore the last verified combined artifact first.
   Once pinned, disabling publication fails the build to avoid erasing
   Store data. A failed build leaves the prior site intact.

## Wire format and trust

The detached 64-byte Ed25519 signature covers the exact UTF-8 JSON bytes,
including the trailing newline. Schema 1 uses a positive increasing sequence,
generated_at and expires in Unix seconds (48 hours), apps, names, and an
embedded verdicts object with hex body and signature. The test catalogue is
a complete example. Names are seeded by numeric repository ID and extended
from the previous signed file, including absent repositories. Collisions
receive numeric suffixes. A proposed reservation in names.json must agree
with every prior assignment. Preserve that map during disaster recovery.

The offline body starts with VVT1, u64 sequence, u16 reviewed count, u16
blocked count, all little endian. Each group is sorted by record bytes,
up to 512 records total. Each record is a u64 repository and 32 digest
bytes. Zero denotes the absent field on a block. Runtime uses the existing
BearSSL verifier independently of the ring reader. It commits the highest
accepted decisions with the authenticated app directory. A failed write
retains stricter decisions in memory and must be retried. The last durable
set survives restart. Older, conflicting or incomplete sets cannot lift a
known block. Offline devices cannot know about a new block until refresh.

The builder paginates public topic search and examines the latest eight
release records. It excludes drafts, prereleases, binaries without GitHub
SHA-256 and malformed manifests. It reads only VMF1 or VBDL metadata and
caches by digest. A live test of the Hypernova v0.1.0 ELF returned 206 for
bytes 0–63 after redirects. Missing ranges, network errors, partial search
(including the 1,000-result ceiling), bad signatures or a file above 2 MiB
abort publication. Investigate failed runs and stale Pages before changing
limits. Watch the [Pages bandwidth limit](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits)
and [scheduled workflow inactivity](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule).
The installer still resolves and verifies the downloaded artifact and its
actual manifest. Listing metadata cannot grant an update or a capability.

Run `python3 tools/test_store_index.py`, `python3 tools/test_missions_index.py`,
`cargo test --manifest-path apps/Cargo.toml -p violet --features store-index store_index`
and `make test-integration` without production credentials.
