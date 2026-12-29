import Foundation

@main
enum MissionIndexHost {
    static func main() async throws {
        let catalog = #"""
        [{"number":178,"title":"Timer","state":"open","labels":["mission","mission:app"],"body":"## Points\n250\n## Goal\nShow time."},
         {"number":179,"title":"Maps","state":"open","labels":["mission","mission:app"]}]
        """#
        let bundled = try JSONDecoder().decode([MissionIssue].self, from: Data(catalog.utf8))
        let feed = #"""
        {"repo":"Immortal-Protocols/VioletOS","schema_version":"2.0.0","count":3,"missions":[
         {"number":178,"state":"open","body":"## Points\n999999","title":"Untrusted"},
         {"number":179,"state":"closed"},
         {"number":999,"state":"open","labels":["mission","mission:os"]}]}
        """#
        var calls: [URL] = []
        let result = try await MissionIndex.fetch(bundled: bundled, previous: nil) { url in
            calls.append(url)
            return Data(feed.utf8)
        }
        precondition(calls == [MissionIndex.pages])
        func restart(_ snapshot: MissionIndex.Snapshot) throws -> MissionIndex.Snapshot {
            try JSONDecoder().decode(MissionIndex.Snapshot.self, from: JSONEncoder().encode(snapshot))
        }
        let saved = try restart(result)
        for snapshot in [result, saved] {
            let list = snapshot.resolve(bundled: bundled)
            precondition(list.count == 1 && list[0].number == 178 && list[0].category == .apps)
            precondition(list[0].title == "Timer" && list[0].points == 250 && list[0].section("Goal") == "Show time.")
        }

        // The same cached issue is still open, but its local reward was revoked.
        let withoutReward = catalog.replacingOccurrences(of: #"## Points\n250\n"#, with: "")
        let revoked = try JSONDecoder().decode([MissionIssue].self, from: Data(withoutReward.utf8))
        let current = saved.resolve(bundled: revoked)
        precondition(current.first?.points == 0 && current.first?.section("Goal") == "Show time.")

        calls = []
        let fallback = try await MissionIndex.fetch(bundled: bundled, previous: nil) { url in
            calls.append(url)
            if url == MissionIndex.pages { throw URLError(.badServerResponse) }
            return Data(feed.replacingOccurrences(of: "2.0.0", with: "1.0.0").utf8)
        }
        precondition(calls == [MissionIndex.pages, MissionIndex.legacy])
        precondition(fallback.resolve(bundled: bundled).first?.points == 250)

        let empty = #"{"repo":"Immortal-Protocols/VioletOS","schema_version":"2.0.0","count":0,"missions":[]}"#
        let removed = try await MissionIndex.fetch(bundled: bundled, previous: result) { _ in Data(empty.utf8) }
        let restored = try restart(removed)
        precondition(removed.open.isEmpty && restored.resolve(bundled: bundled).isEmpty)
        let closed = try await MissionIndex.fetch(bundled: bundled, previous: result) { _ in
            Data(feed.replacingOccurrences(of: "open", with: "closed").utf8)
        }
        for previous in [restored, closed] {
            let replay = try await MissionIndex.fetch(bundled: bundled, previous: previous) { _ in Data(feed.utf8) }
            let card = try restart(replay).resolve(bundled: bundled).first
            precondition(card?.title == "Timer" && card?.points == 0)
        }
        let retired = catalog.replacingOccurrences(of: "open", with: "closed")
        let closedBundle = try JSONDecoder().decode([MissionIssue].self, from: Data(retired.utf8))
        precondition(saved.resolve(bundled: closedBundle).first?.points == 0)
        do {
            _ = try await MissionIndex.fetch(bundled: bundled, previous: restored) { url in
                precondition(url == MissionIndex.pages)
                throw URLError(.notConnectedToInternet)
            }
            preconditionFailure("Outage restored a removed mission")
        } catch {}

        for bad in ["<html>", feed + "junk", feed.replacingOccurrences(of: "VioletOS", with: "fork"),
                    feed.replacingOccurrences(of: "178", with: "179"),
                    feed.replacingOccurrences(of: "2.0.0", with: "1.0.0"),
                    feed.replacingOccurrences(of: "open", with: "invalid"),
                    feed.replacingOccurrences(of: #""count":3"#, with: #""count":0"#)] {
            do {
                _ = try await MissionIndex.fetch(bundled: bundled, previous: result) { url in
                    precondition(url == MissionIndex.pages)
                    return Data(bad.utf8)
                }
                preconditionFailure("Invalid response replaced a saved board")
            } catch {}
        }
        print("MissionIndexHost: all tests passed")
    }
}
