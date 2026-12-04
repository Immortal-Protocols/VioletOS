import Foundation

enum ChariotApps {
    /// Deploy workspace/servers/NAME. Returns the tool result text for the builder.
    @MainActor static func deploy(_ name: String, workspace: URL, publisher: Publisher) async -> (ok: Bool, text: String) {
        guard name.range(of: #"^[a-zA-Z0-9_-]{1,80}$"#, options: .regularExpression) != nil else {
            return (false, "Invalid backend app key.")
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
                let release = try await publisher.publish(key: name, source: source)
                return (true, "Published backend revision \(release.revision) at " + release.url)
            } catch { return (false, error.localizedDescription) }
        }
        return (false, "Write servers/\(name)/worker.mjs to publish with the connected phone.")
    }
}
