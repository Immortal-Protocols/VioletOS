# Apps and Games search

The **All apps** and **Games** pages each search their own catalog. **Your apps** stays a separate view of personal builds. Type a title, creator, or part of a description. Use the up and down arrows in the field to select a result and Return to open its details. Escape or the native clear button restores browsing. The action alongside each result uses the page’s existing Get, Update, Open, Play or Play on Mac flow.

## Matching

The index folds case, accents and character width. Punctuation and whitespace separate words. Every query word must occur as a substring in the title, creator or description, in any order. A whitespace-only field returns to browsing. Punctuation alone gives no results.

1. An exact title ranks first.
2. A title starting with the normalized query ranks next.
3. Other titles containing every term follow.
4. Then come matches that need the creator’s name.
5. Results that also need the description come last.

Ties keep catalog order. For example, `focus timer` lists **Focus Timer** before **Focus Timer Pro**, then **Tea Focus Timer**, then a matching creator and finally a clock that mentions “focus timer” in its description.

## Refresh and scaling

The view observes the current `AppDirectoryStore` snapshot. It uses the same eligible releases, local games and built-ins as browsing, with no featured title removed. Typing never starts a catalog request or a release lookup. An existing list stays searchable while a refresh is in flight or fails. The status line identifies saved results and offers the existing retry action. A replacement list cancels old work and re-runs the current query, keeping the selected item if it still matches.

A background task normalizes the catalog once per snapshot. An actor scans it once per query, checking for cancellation between entries. Five buckets avoid sorting. For a fixed query, time and index storage grow linearly with the text in the catalog. A lazy stack exposes 40 results at a time, extending as the user presses Down or chooses **Show more results**. Only visible rows need icons and install-state checks.

## Local checks

Run from `companion/mac` on a Mac. The ordinary host test uses local fixtures. The optional benchmark below measures the search model independently of drawing.

```sh
swiftc -O VioletAgent/AppDirectory.swift VioletAgent/DirectorySearch.swift \
    Tests/DirectorySearchHost.swift -o /tmp/violet-directory-search
/tmp/violet-directory-search
for count in 100 1000 10000
do
    /tmp/violet-directory-search --benchmark "$count"
done
```

Measured on an Apple M5 Max MacBook Pro with 18 CPU cores and 128 GB of memory, macOS 27.2.1, Swift 6.4.4. Each run used a fresh process and 30 edits across partial titles, full titles, creators and descriptions. The model benchmark includes the initial index separately. The UI timings start with a warm index.

| App entries | Index + first search | Model p95 | UI median | UI p95 | UI max | UI process peak RSS |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 0.95 ms | 0.08 ms | 11.6 ms | 14.4 ms | 24.7 ms | 60.9 MiB |
| 1,000 | 6.04 ms | 0.64 ms | 12.3 ms | 13.3 ms | 14.4 ms | 67.7 MiB |
| 10,000 | 57.21 ms | 6.36 ms | 20.3 ms | 22.4 ms | 22.8 ms | 157.3 MiB |

For the UI measurement, an isolated, unoptimized AppKit host rendered the actual Apps page in an 820 × 760 point offscreen window. It used the same sample titles and descriptions as the benchmark, with synthetic release records loaded from a cache. The hosted service’s existing response limit stayed intact. Timings ran from updating the native search field through the first matching SwiftUI row and an AppKit display flush. Peak resident memory includes the entire process and fixture generation. These measurements exclude display hardware latency.

Host checks covered light Apps and dark Games at widths of 480 and 920 points. Clearing restored the original browsing image at both sizes. The harness suppressed background network and inventory work, used SwiftUI’s property-wrapper form of State and substituted a placeholder for the unrelated Shield tokenizer. It checked Get and Open/Play routing with callbacks. A signed application run with a live install and launch remains to be verified.
