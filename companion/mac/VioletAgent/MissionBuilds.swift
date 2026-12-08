import Foundation

/// A submission from the built-in Missions app. The typed form also supports
/// already-installed phones that submit a mission over the original handoff.
struct AppMission {
    let number: UInt64
    let title: String
    let brief: String

    init?(brief: String) {
        let lines = brief.split(separator: "\n", omittingEmptySubsequences: false)
        let prefix = "VioletOS Mission #"
        guard lines.count >= 3, lines[0].hasPrefix(prefix),
              lines[1].hasPrefix("Category: Apps | Tier: "),
              lines[2].hasPrefix("Issue: https://"),
              let divider = lines[0].range(of: ": "),
              let number = UInt64(lines[0].dropFirst(prefix.count).prefix(upTo: divider.lowerBound)),
              number > 0 else { return nil }
        let title = lines[0][divider.upperBound...].trimmingCharacters(in: .whitespaces)
        guard !title.isEmpty else { return nil }
        self.number = number
        self.title = title
        self.brief = brief
    }
}

struct MissionBuild: Codable, Identifiable {
    enum Stage: String, Codable {
        case queued, building, ready, installing, installed, failed

        var label: String {
            switch self {
            case .queued: return "Queued"
            case .building: return "Creating app…"
            case .ready: return "Ready · waiting for phone"
            case .installing: return "Installing app…"
            case .installed: return "Installed"
            case .failed: return "Needs attention"
            }
        }
    }

    struct Artifact: Codable {
        let name: String
        let title: String
    }

    let id: UInt64
    let title: String
    let brief: String
    let created: Date
    var stage: Stage = .queued
    var detail = ""
    var artifact: Artifact?

    init(_ mission: AppMission) {
        id = mission.number
        title = mission.title
        brief = mission.brief
        created = Date()
    }

    // Stored dates need to survive a restart, including the order of pending deliveries.
    private enum CodingKeys: String, CodingKey {
        case id, title, brief, created, stage, detail, artifact
    }
}

struct MissionBuildStore {
    let directory: URL

    func load() throws -> [MissionBuild] {
        guard FileManager.default.fileExists(atPath: index.path) else { return [] }
        return try JSONDecoder().decode([MissionBuild].self, from: Data(contentsOf: index))
    }

    func save(_ jobs: [MissionBuild]) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try JSONEncoder().encode(jobs).write(to: index, options: .atomic)
    }

    func saveArtifact(_ data: Data, for job: UInt64) throws {
        try data.write(to: artifact(for: job), options: .atomic)
    }

    func artifact(for job: UInt64) -> URL {
        directory.appendingPathComponent("\(job).app-package")
    }

    private var index: URL { directory.appendingPathComponent("jobs.json") }
}
