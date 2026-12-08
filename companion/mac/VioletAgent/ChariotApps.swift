import Foundation

struct BackendDeployment: Codable, Equatable, Identifiable {
    var id: String { name }
    let name: String
    let url: String
    let revision: Int?
    let source: String // "deployed" or "shared"
}

enum ChariotApps {
    private struct StoredDeployment: Codable {
        let url: String
        let revision: Int
    }

    static func deploymentFile(for name: String, workspace: URL) -> URL {
        workspace.appendingPathComponent("servers/\(name)/deployment.json")
    }

    static func loadDeployment(for name: String, workspace: URL) -> BackendDeployment? {
        let file = deploymentFile(for: name, workspace: workspace)
        guard let data = try? Data(contentsOf: file),
              let saved = try? JSONDecoder().decode(StoredDeployment.self, from: data),
              saved.url.hasPrefix("https://") else { return nil }
        return BackendDeployment(name: name, url: saved.url.trimmingCharacters(in: .whitespacesAndNewlines),
                                 revision: saved.revision, source: "deployed")
    }

    static func saveDeployment(name: String, url: String, revision: Int, workspace: URL) {
        let clean = url.trimmingCharacters(in: .whitespacesAndNewlines)
        let serverDir = workspace.appendingPathComponent("servers/\(name)")
        let fm = FileManager.default
        if fm.fileExists(atPath: serverDir.path) || (try? fm.createDirectory(at: serverDir, withIntermediateDirectories: true)) != nil {
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
            if let data = try? encoder.encode(StoredDeployment(url: clean, revision: revision)) {
                try? data.write(to: deploymentFile(for: name, workspace: workspace), options: .atomic)
            }
        }
        for folder in ["python", "apps"] {
            let appDir = workspace.appendingPathComponent("\(folder)/\(name)")
            if fm.fileExists(atPath: appDir.path) {
                try? (clean + "\n").write(to: appDir.appendingPathComponent("backend_url.txt"),
                                          atomically: true, encoding: .utf8)
            }
        }
    }

    static func backendURL(for name: String, workspace: URL) -> String? {
        for folder in ["python", "apps"] {
            let file = workspace.appendingPathComponent("\(folder)/\(name)/backend_url.txt")
            if let raw = try? String(contentsOf: file, encoding: .utf8) {
                let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines)
                if clean.hasPrefix("https://") { return clean }
            }
        }
        return loadDeployment(for: name, workspace: workspace)?.url
    }

    static func allBackends(workspace: URL) -> [String: BackendDeployment] {
        let fm = FileManager.default
        var found: [String: BackendDeployment] = [:]
        for folder in ["python", "apps"] {
            let root = workspace.appendingPathComponent(folder)
            guard let dirs = try? fm.contentsOfDirectory(at: root, includingPropertiesForKeys: nil) else { continue }
            for dir in dirs {
                let name = dir.lastPathComponent
                let file = dir.appendingPathComponent("backend_url.txt")
                if let raw = try? String(contentsOf: file, encoding: .utf8) {
                    let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines)
                    if clean.hasPrefix("https://") {
                        found[name] = BackendDeployment(name: name, url: clean, revision: nil, source: "shared")
                    }
                }
            }
        }
        let serversRoot = workspace.appendingPathComponent("servers")
        if let dirs = try? fm.contentsOfDirectory(at: serversRoot, includingPropertiesForKeys: nil) {
            for dir in dirs {
                let name = dir.lastPathComponent
                if let deployed = loadDeployment(for: name, workspace: workspace) {
                    found[name] = deployed
                }
            }
        }
        return found
    }

    /// Deploy workspace/servers/NAME. Returns the tool result text and release metadata for the builder.
    @MainActor static func deploy(_ name: String, workspace: URL, publisher: Publisher, revision: Int? = nil) async -> (ok: Bool, text: String, url: String?, revision: Int?) {
        guard name.range(of: #"^[a-zA-Z0-9_-]{1,80}$"#, options: .regularExpression) != nil else {
            return (false, "Invalid backend app key.", nil, nil)
        }
        let dir = workspace.appendingPathComponent("servers/\(name)")
        let module = dir.appendingPathComponent("worker.mjs")
        if FileManager.default.fileExists(atPath: module.path) {
            do {
                let expected = workspace.resolvingSymlinksInPath().appendingPathComponent("servers").appendingPathComponent(name).appendingPathComponent("worker.mjs")
                guard module.resolvingSymlinksInPath().standardizedFileURL == expected.standardizedFileURL else {
                    throw PublisherFailure("The module must be a file in this backend directory.")
                }
                let source = try String(contentsOf: module, encoding: .utf8)
                let cached = loadDeployment(for: name, workspace: workspace)?.revision
                let release = try await publisher.publish(key: name, source: source, revision: revision, cachedRevision: cached)
                saveDeployment(name: name, url: release.url, revision: release.revision, workspace: workspace)
                return (true, "Published backend revision \(release.revision) at " + release.url, release.url, release.revision)
            } catch { return (false, error.localizedDescription, nil, nil) }
        }
        return (false, "Write servers/\(name)/worker.mjs to publish with the connected phone.", nil, nil)
    }
}
