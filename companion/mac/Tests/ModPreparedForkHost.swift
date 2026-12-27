import Foundation

struct BuilderSummary {
    var id = "inventory"
    var rawID: String?
    var build: (name: String, appName: String?)
    var sourceWorkspace: URL?
}

@main enum ModPreparedForkHost {
    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("mod-prepared-" + UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let source = root.appendingPathComponent("release")
        try fm.createDirectory(at: source, withIntermediateDirectories: true)
        let code = "#!/bin/python3\nprint('release')\n"
        try Data(code.utf8).write(to: source.appendingPathComponent("main.py"))
        let app = DirectoryApp(repo: "owner/app", owner: "owner", package: "app", title: "Original", blurb: "", kind: .tools, updated: nil)
        var request = ModRequest(app)
        request.verifiedSource = .init(folder: source, repository: app.repo, release: "v1", revision: String(repeating: "a", count: 40), artifactDigest: ModSourceIdentity.hash(Data(code.utf8)))
        let project = root.appendingPathComponent(request.id)
        var registrations = 0
        request.prepare(support: root, checkout: root, privateWorkspace: project, fetched: source) { leaf, _ in
            let marker = try JSONDecoder().decode([String: String].self, from: Data(contentsOf: leaf.appendingPathComponent(".violet-mod.json")))
            precondition(marker["originalPackage"] == "app" && marker["release"] == "v1")
            precondition(marker["sourceRevision"] == String(repeating: "a", count: 40))
            precondition(marker["originalArtifactSHA256"] == ModSourceIdentity.hash(Data(code.utf8)))
            registrations += 1
        }
        precondition(request.privateSource != nil && registrations == 1)
        request.prepare(support: root, checkout: root, privateWorkspace: project, fetched: source) { _, _ in registrations += 1 }
        precondition(registrations == 1, "same operation registered duplicate fork")
        precondition(try! String(contentsOf: source.appendingPathComponent("main.py"), encoding: .utf8) == code)
        var refused = ModRequest(app)
        let refusedProject = root.appendingPathComponent(refused.id)
        refused.prepare(support: root, checkout: root, privateWorkspace: refusedProject, fetched: source) { _, _ in throw CocoaError(.fileWriteUnknown) }
        precondition(refused.privateSource == nil)
        precondition(!fm.fileExists(atPath: refusedProject.appendingPathComponent("python/" + refused.id).path))
        print("ModPreparedForkHost: provenance, one shared fork operation, original preserved and registration rollback passed")
    }
}
