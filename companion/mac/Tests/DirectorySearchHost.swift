import Foundation

@main enum DirectorySearchHost {
    static func app(_ id: String, _ title: String, _ maker: String = "River", _ blurb: String = "",
                    kind: DirectoryApp.Kind = .tools, builtIn: Bool = false) -> DirectoryApp {
        DirectoryApp(repo: "\(maker)/\(id)", owner: maker, package: id, title: title, blurb: blurb,
                     kind: kind, updated: nil, builtIn: builtIn)
    }

    @MainActor static func main() async throws {
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--benchmark",
           let count = Int(CommandLine.arguments[2]), (100...10_000).contains(count) {
            await benchmark(count)
            return
        }
        let focus = app("focus", "Fócus Timer")
        let chess = app("chess", "Chess", kind: .games, builtIn: true)
        let tools = [app("notes", "Notes", builtIn: true), chess]
        let shared = [
            app("clock", "Clock", "River", "A focus timer for reading."),
            app("camera", "Camera", "focus-timer", kind: .media),
            app("tea", "Tea Focus Timer"),
            app("pro", "Focus Timer Pro"),
            focus, app("pocket", "Focus Timer Pocket"),
            app("notes", "Duplicate notes"), app("racer", "Focus Timer", kind: .games)
        ]
        precondition(AppDirectory.featured(shared: shared, builtIn: tools, pictured: { $0.id == focus.id }) == focus)
        let index = DirectoryIndex(scope: .apps, shared: shared, builtIn: tools)
        let ordered = ["focus", "pro", "pocket", "tea", "camera", "clock"]
        for text in ["focus timer", "  FÓCUS--timer. ", "ＦＯＣＵＳ　timer"] {
            let result = await index.matches(text)
            precondition(result.map(\.package) == ordered, text)
        }
        for (text, expected) in [("Focus\t TiM", ["pro", "focus", "pocket", "tea", "camera", "clock"]),
                                 ("tim tea", ["tea"]), ("riv read", ["clock"]), ("note", ["notes"]),
                                 ("duplicate", []), ("chess", []), ("", []), ("   ", []), ("..", []), ("zebra", [])] {
            let result = await index.matches(text)
            precondition(result.map(\.package) == expected, text)
        }
        let games = DirectoryIndex(scope: .games, shared: shared, builtIn: tools,
                                   bundled: [shared.last!, app("rally", "Road Rally", kind: .games)])
        let timed = await games.matches("focus")
        let board = await games.matches("chess")
        let local = await games.matches("rall")
        precondition(timed.map(\.package) == ["racer"] && board == [chess] && local.map(\.package) == ["rally"])

        let search = DirectorySearch()
        search.replace(scope: .apps, shared: shared, builtIn: tools)
        search.edit("focus timer")
        await search.waitForResults()
        precondition(search.selected == focus)
        search.move(-1)
        precondition(search.selected == focus)
        search.move(1)
        precondition(search.selected?.package == "pro")
        // Replace again before the first reindex can finish. Until results arrive,
        // Return must not open a stale row from the previous list.
        search.replace(scope: .apps, shared: [focus], builtIn: tools)
        precondition(search.selected == nil)
        search.replace(scope: .apps, shared: [app("mini", "Focus Timer Mini")] + shared, builtIn: tools)
        await search.waitForResults()
        precondition(search.selected?.package == "pro" && search.selection == 2)
        precondition(search.message(scope: .apps, status: .loading, hasCache: true).hasPrefix("7 results"))
        search.move(100)
        precondition(search.selected?.package == "clock")
        search.replace(scope: .apps, shared: [focus], builtIn: tools)
        await search.waitForResults()
        precondition(search.selection == 0 && search.selected == focus)
        search.stop()
        search.edit("focus")
        await search.waitForResults()
        precondition(search.matches == nil && search.selected == nil)
        search.replace(scope: .apps, shared: shared, builtIn: tools)
        await search.waitForResults()
        precondition(search.selected?.package == "pro") // Prefix tie in catalog order.
        search.edit("  ")
        precondition(!search.searching && search.selected == nil)
        search.edit("missing")
        await search.waitForResults()
        precondition(search.matches == [])
        precondition(search.message(scope: .apps, status: .idle, hasCache: true).contains("No matching apps"))
        precondition(search.message(scope: .games, status: .loading, hasCache: false).contains("Checking games"))
        precondition(search.message(scope: .games, status: .failed("Offline"), hasCache: false) == "Offline")

        // Queued updates must not publish either the old query or an earlier catalog.
        search.replace(scope: .games, shared: shared, builtIn: tools)
        search.edit("chess")
        search.replace(scope: .apps, shared: shared, builtIn: tools)
        search.edit("tea")
        search.edit("pocket")
        await search.waitForResults()
        precondition(search.matches?.map(\.package) == ["pocket"])
        search.edit("focus")
        search.edit("")
        await search.waitForResults()
        precondition(!search.searching && search.matches == nil)

        try await storeRefresh(search)
        print("Directory search matching, scope, selection, refresh races, eligibility and offline cache passed")
    }

    @MainActor static func storeRefresh(_ search: DirectorySearch) async throws {
        let now = Date()
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let cache = root.appendingPathComponent("catalog.json")
        let item: [String: Any] = [
            "full_name": "sam/timer", "name": "timer", "owner": ["login": "sam"],
            "private": false, "topics": ["violetos"], "description": "Your reading clock",
            "releases": [["draft": false, "prerelease": false, "published_at": "2026-12-20T00:00:00Z",
                          "assets": [["name": "timer-aarch64.elf", "size": 1100,
                                      "browser_download_url": "https://github.com/sam/timer/releases/download/v1/timer-aarch64.elf"]]]]
        ]
        var missing = item
        missing["name"] = "missing"
        missing["full_name"] = "sam/missing"
        missing["releases"] = []
        let catalog = try JSONSerialization.data(withJSONObject: [
            "version": 1, "generatedAt": ISO8601DateFormatter().string(from: now), "items": [missing, item]
        ])
        var calls = 0
        var pending: CheckedContinuation<Data, Never>?
        let store = AppDirectoryStore(cache: cache, fetch: { preconditionFailure("unexpected GitHub search") },
                                      fetchReleases: { _ in preconditionFailure("unexpected release lookup") },
                                      hosted: {
                                          calls += 1
                                          return await withCheckedContinuation { pending = $0 }
                                      }, bundled: nil)
        let refresh = Task { await store.refresh(now: now) }
        while pending == nil { await Task.yield() }
        precondition(store.status == .loading)
        search.replace(scope: .apps, shared: store.apps, builtIn: [])
        for text in ["f", "fo", "focus", "rea", "read"] { search.edit(text) }
        pending?.resume(returning: catalog)
        await refresh.value
        search.replace(scope: .apps, shared: store.apps, builtIn: [])
        await search.waitForResults()
        precondition(calls == 1 && search.matches?.map(\.package) == ["timer"])
        precondition(store.apps.count == 1 && search.selected?.release != nil)

        let restored = AppDirectoryStore(cache: cache, hosted: { throw AppDirectory.Malformed() }, bundled: nil)
        await restored.refresh(now: now.addingTimeInterval(61))
        search.replace(scope: .apps, shared: restored.apps, builtIn: [])
        await search.waitForResults()
        precondition(search.matches == store.apps)
        let saved = search.message(scope: .apps, status: restored.status, hasCache: true)
        precondition(saved.hasPrefix("1 result") && saved.contains("saved catalog"))
        precondition(!restored.offersManualRetry && AppDirectoryStore(cache: nil).offersManualRetry)
        search.edit("not here")
        await search.waitForResults()
        precondition(search.message(scope: .apps, status: restored.status, hasCache: true).hasPrefix("No matching apps"))
    }

    /// An optional, local measurement of the model. The ordinary host test skips this loop.
    @MainActor static func benchmark(_ count: Int) async {
        let samples = [
            ("Focus Timer", "Northstar", "Protect time for a single task with gentle breaks and daily goals."),
            ("Focus Notes", "Maya", "Capture ideas on the go with an uncluttered notebook."),
            ("Tea Clock", "June", "A focus timer for steeping your favourite blend."),
            ("Band Room", "Lyric", "A private space for rehearsal and quick audio recordings."),
            ("Summit Journal", "Alpine", "Record your hikes and share trails with friends."),
            ("Word Sprint", "Mint", "Match the letters in this fast-paced puzzle game.")
        ]
        let apps = (0..<count).map { i in
            let (name, maker, blurb) = samples[i % samples.count]
            return app("sample\(i)", i < samples.count ? name : "\(name) \(i)", maker, blurb)
        }
        let search = DirectorySearch()
        let clock = ContinuousClock()
        let setup = await clock.measure {
            search.replace(scope: .apps, shared: apps, builtIn: [])
            search.edit("focus timer")
            await search.waitForResults()
        }
        var times = [Duration]()
        for _ in 0..<3 {
            for q in ["f", "fo", "focus", "focus t", "focus timer", "north", "rehearsal", "share trails", "tea", "band"] {
                times.append(await clock.measure {
                    search.edit(q)
                    await search.waitForResults()
                })
                precondition(search.selected != nil)
            }
        }
        times.sort()
        var usage = rusage()
        getrusage(RUSAGE_SELF, &usage)
        print(count, "rows, index + first search", setup, "p50", times[14], "p95", times[28],
              "max", times[29], "peak resident bytes", usage.ru_maxrss)
    }
}
