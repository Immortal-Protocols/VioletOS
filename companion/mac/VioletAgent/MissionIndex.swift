import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// The network and cache only supply issue membership and state. Briefs, labels
/// and points must come from the bundled catalog, including after an upgrade.
struct MissionIndex: Decodable {
    static let pages = URL(string: "https://immortal-protocols.github.io/VioletOS/missions.json")!
    static let legacy = URL(string: "https://raw.githubusercontent.com/Immortal-Protocols/VioletOS/refs/heads/main/docs/missions.json")!

    private struct Status: Decodable {
        let number: Int
        let state: String
        let pull_request: MissionIssue.PullRequest?
    }
    private let schema_version: String
    private let repo: String
    private let count: Int
    private let missions: [Status]

    // A snapshot can only narrow what the local catalog offers. Persist the
    // narrowed set alongside the open IDs, never issue text or point amounts.
    struct Snapshot: Codable {
        let open: Set<Int>
        let rewarded: Set<Int>

        func resolve(bundled: [MissionIssue]) -> [MissionIssue] {
            bundled.compactMap { issue in
                guard open.contains(issue.number) else { return nil }
                var card = issue
                card.suppressPoints = issue.state != "open" || !rewarded.contains(issue.number)
                card.state = "open"
                return card
            }
        }
    }

    private static func parse(_ data: Data, bundled: [MissionIssue], version: String,
                              previous: Snapshot?) throws -> Snapshot {
        let index = try JSONDecoder().decode(Self.self, from: data)
        guard index.repo == "Immortal-Protocols/VioletOS", index.schema_version == version,
              index.count == index.missions.count else { throw URLError(.cannotParseResponse) }
        var states = [Int: String]()
        for row in index.missions {
            guard row.number > 0, row.pull_request == nil, ["open", "closed"].contains(row.state),
                  states[row.number] == nil else { throw URLError(.cannotParseResponse) }
            states[row.number] = row.state
        }
        let known = bundled.filter { states[$0.number] != nil }
        // A complete Pages snapshot may remove even the last known mission.
        guard version == "2.0.0" || !known.isEmpty else { throw URLError(.cannotParseResponse) }
        let open = Set(known.filter { states[$0.number] == "open" }.map(\.number))
        let rewarded = Set(known.filter {
            $0.state == "open" && $0.points > 0 && open.contains($0.number)
                && (previous?.rewarded.contains($0.number) ?? true)
        }.map(\.number))
        return Snapshot(open: open, rewarded: rewarded)
    }

    private static func download(_ url: URL) async throws -> Data {
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 12)
        request.setValue("Violet-Agent", forHTTPHeaderField: "User-Agent")
        let (data, response) = try await URLSession.shared.data(for: request)
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.badServerResponse) }
        return data
    }

    static func fetch(bundled: [MissionIssue], previous: Snapshot?,
                      get: (URL) async throws -> Data = download) async throws -> Snapshot {
        do {
            let data = try await get(pages)
            guard data.count < 1_000_000 else { throw URLError(.dataLengthExceedsMaximum) }
            return try parse(data, bundled: bundled, version: "2.0.0", previous: previous)
        } catch {
            // Never replace a saved Pages snapshot with the frozen raw export.
            guard previous == nil, !Task.isCancelled else { throw error }
            let data = try await get(legacy)
            return try parse(data, bundled: bundled, version: "1.0.0", previous: nil)
        }
    }
}
