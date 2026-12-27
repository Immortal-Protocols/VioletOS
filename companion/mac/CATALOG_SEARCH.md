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

The view observes the current `AppDirectoryStore` snapshot. It uses the same eligible releases, local games and built-ins as browsing, with no featured title removed. Typing never starts a catalog request or a release lookup. An existing list stays searchable while a refresh is in flight or fails. The status line shows the match count alongside the saved-catalog notice. Hosted catalogs retry automatically while visible and enforce a minute between requests. The direct GitHub store offers manual retry. Replacements cancel old work and run the current query again. Even if a second list arrives before the first finishes indexing, the selection follows its app ID when that app still matches. Return has no target until the new list is ready.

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
| 100 | 1.07 ms | 0.14 ms | 54.2 ms | 73.3 ms | 73.8 ms | 135.3 MiB |
| 1,000 | 6.60 ms | 0.66 ms | 56.0 ms | 70.0 ms | 71.7 ms | 140.5 MiB |
| 10,000 | 57.96 ms | 6.58 ms | 56.5 ms | 61.0 ms | 65.8 ms | 217.8 MiB |

The UI measurement used the actual Apps page in an isolated, unoptimized AppKit test host. The 820 × 760 point window was offscreen. The cache contained synthetic, compatible release records and the same titles and descriptions as the model test. The hosted response size limit stayed intact. A simulated network failure kept the saved catalog visible.

Each of 30 edits started at the native field editor. The measurement ended after layout, an AppKit display flush and a pixel comparison of the first visible row with its settled reference for that query. Consecutive edits had different top results. This includes the overhead of reading back the row and excludes physical panel latency. Peak resident memory covers the process, fixtures and reference images. The test host used a stand-in for the unrelated Shield tokenizer. These are local measurements, outside the CI loop.

The UI checks exercised Apps and Games at 480 and 920 points, including a featured title, selection with the arrow keys, Return, closing details with Escape, no matches and clearing. The installed Violet Agent separately installed and opened Converter in Preview. The test host used the resulting package name and receipt for the Open state. The installed app did not run the proposed search code. VoiceOver and the complete search-to-install flow in a signed build remain unverified.
