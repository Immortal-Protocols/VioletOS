import Combine
import Foundation

/// Only the current directory snapshot, local games and built-ins enter this index. The store
/// owns release verification, network policy and caching. Search never requests a repository.
actor DirectoryIndex {
    enum Scope: String { case apps, games }

    private struct Entry {
        let app: DirectoryApp
        let title: String
        let maker: String
        let description: String

        func rank(_ query: String, terms: [String]) -> Int? {
            if title == query { return 0 }
            if title.hasPrefix(query) { return 1 }
            var rank = 2
            for term in terms {
                if title.range(of: term, options: .literal) != nil { continue }
                if maker.range(of: term, options: .literal) != nil { rank = max(3, rank) }
                else if description.range(of: term, options: .literal) != nil { rank = 4 }
                else { return nil }
            }
            return rank
        }
    }

    private static func normalized(_ text: String) -> String {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive, .widthInsensitive],
                     locale: Locale(identifier: "en_US_POSIX"))
            .split { !$0.isLetter && !$0.isNumber }.joined(separator: " ")
    }

    static func addingBundled(_ games: [DirectoryApp], to shared: [DirectoryApp]) -> [DirectoryApp] {
        shared + games.filter { game in
            !shared.contains { $0.owner == game.owner && $0.package == game.package }
        }
    }

    private let entries: [Entry]

    init(scope: Scope, shared: [DirectoryApp], builtIn: [DirectoryApp], bundled: [DirectoryApp] = []) {
        // Leave featured nil so the first title remains searchable. Neither ranking nor
        // category filtering needs to open a single poster file.
        let apps: [DirectoryApp]
        switch scope {
        case .apps:
            apps = AppDirectory.listing(shared: shared, builtIn: builtIn)
        case .games:
            apps = AppDirectory.games(shared: Self.addingBundled(bundled, to: shared),
                                      builtIn: builtIn, pictured: { _ in false })
        }
        var rows: [Entry] = []
        rows.reserveCapacity(apps.count)
        for app in apps {
            if Task.isCancelled { break }
            rows.append(Entry(app: app, title: Self.normalized(app.title),
                              maker: Self.normalized(app.maker), description: Self.normalized(app.blurb)))
        }
        entries = rows
    }

    /// One pass, preserving the directory's curated order within each relevance tier.
    func results(_ text: String, keeping selectedID: String?) -> (rows: [DirectoryApp], selection: Int) {
        let rows = matches(text)
        let kept = selectedID.flatMap { id in rows.firstIndex { $0.id == id } }
        return (rows, kept ?? 0)
    }

    func matches(_ text: String) -> [DirectoryApp] {
        let query = Self.normalized(text)
        guard !query.isEmpty else { return [] }
        let terms = query.split(separator: " ").map(String.init)
        var tiers = Array(repeating: [DirectoryApp](), count: 5)
        for entry in entries {
            if Task.isCancelled { return [] }
            if let rank = entry.rank(query, terms: terms) { tiers[rank].append(entry.app) }
        }
        return tiers.flatMap { $0 }
    }
}

@MainActor
final class DirectorySearch: ObservableObject {
    @Published private(set) var text = ""
    @Published private(set) var matches: [DirectoryApp]?
    @Published private(set) var selection = 0
    private var index: Task<DirectoryIndex, Never>?
    private var request: Task<Void, Never>?
    // A second catalog can arrive while the first replacement is still indexing.
    private var pendingSelection: String?

    var searching: Bool { !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    var selected: DirectoryApp? {
        guard let matches, matches.indices.contains(selection) else { return nil }
        return matches[selection]
    }

    func move(_ delta: Int) {
        guard let matches, !matches.isEmpty else { return }
        selection = min(matches.count - 1, max(0, selection + delta))
    }

    func replace(scope: DirectoryIndex.Scope, shared: [DirectoryApp], builtIn: [DirectoryApp],
                 bundled: [DirectoryApp] = []) {
        if let selected { pendingSelection = selected.id }
        index?.cancel()
        index = Task.detached(priority: .userInitiated) {
            DirectoryIndex(scope: scope, shared: shared, builtIn: builtIn, bundled: bundled)
        }
        submit()
    }

    func edit(_ newText: String) {
        guard newText != text else { return }
        pendingSelection = nil
        text = newText
        submit()
    }

    private func submit() {
        request?.cancel()
        request = nil
        matches = nil
        selection = 0
        guard searching, let index else { return }
        request = Task { [weak self, text, pendingSelection] in
            let ready = await index.value
            guard !Task.isCancelled else { return }
            let result = await ready.results(text, keeping: pendingSelection)
            // Both a new catalog and a new query cancel this request, including the
            // race where the worker has finished but the UI has not yet consumed it.
            guard !Task.isCancelled else { return }
            self?.pendingSelection = nil
            self?.matches = result.rows
            self?.selection = result.selection
        }
    }

    func waitForResults() async { await request?.value }

    func stop() {
        request?.cancel()
        index?.cancel()
        request = nil
        index = nil
        pendingSelection = nil
        matches = nil
        selection = 0
    }

    /// A negative result only means "not found" after a successful refresh or
    /// when we have a cached list. Never claim an empty network response is a match count.
    func message(scope: DirectoryIndex.Scope, status: AppDirectoryStore.Status, hasCache: Bool) -> String {
        let count = matches.map { $0.count == 1 ? "1 result" : "\($0.count) results" }
        switch status {
        case .loading:
            let progress = hasCache ? "Refreshing the saved catalog…" : "Checking \(scope.rawValue)…"
            if let count, matches?.isEmpty == false { return count + " · " + progress }
            return progress
        case .failed(let reason):
            if let count, matches?.isEmpty == false { return count + " · " + reason }
            return hasCache && matches?.isEmpty == true ? "No matching \(scope.rawValue). " + reason : reason
        case .idle: break
        }
        guard let count else { return "Searching…" }
        if matches?.isEmpty == true { return "No matching \(scope.rawValue). Try another title, creator or description." }
        return count
    }
}
