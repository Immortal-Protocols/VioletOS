import Foundation

// Standalone host. Only the unused local builder card needs a UI substitute.
struct BuilderSummary {
    var id = "inventory"
    var rawID: String?
    var build: (name: String, appName: String?)
    var sourceWorkspace: URL?
}

@main enum GetAndModHost {
    static func main() async throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let source = root.appendingPathComponent("mod-sources/metro")
        for dir in ["src", "saves"] {
            try fm.createDirectory(at: source.appendingPathComponent(dir), withIntermediateDirectories: true)
        }
        let files = ["src/main.rs": #"fn main() { let _ = "/data/metro.s"; }"#,
                     "Cargo.toml": "[package]\nname = \"metro\"\n",
                     "saves/score": "123", ".violet-source.json": "{}"]
        for (name, content) in files {
            try Data(content.utf8).write(to: source.appendingPathComponent(name))
        }
        let repo = "wonderdawg/violetos-metro"
        var app = DirectoryApp(repo: repo, owner: "wonderdawg", package: "metro", title: "Metro",
                               blurb: "", kind: .games, updated: nil)
        var bytes = Data(repeating: 0, count: 64)
        bytes.replaceSubrange(0..<6, with: [127, 69, 76, 70, 2, 1])
        bytes[18] = 183
        func release(_ version: Int) throws -> DirectoryRelease? {
            let name = "metro-aarch64.elf"
            let asset: [String: Any] = ["name": name, "id": version, "size": bytes.count,
                "browser_download_url": "https://github.com/\(repo)/releases/download/v\(version)/\(name)"]
            let json = try JSONSerialization.data(withJSONObject: [["draft": false, "prerelease": false,
                "published_at": "2026-01-0\(version)T00:00:00Z", "assets": [asset]]])
            return try AppDirectory.releaseAsset(json, for: app)
        }
        app.release = try release(1)
        guard let first = app.release else { fatalError("missing compatible release") }
        try ReleasedAppDownload.validate(bytes, expectedSize: first.size)
        var receipts = CatalogReceipts(directory: root)
        try receipts.record(app) // Simulate Preview's successful install callback.
        precondition(!receipts.offersUpdate(app))
        let receipt = root.appendingPathComponent("catalog-installs.json")
        let initial = try Data(contentsOf: receipt)

        // The exact bundled pair resolves locally, without a remote request.
        var fetched: URL?
        let result = await GitHubApps.fetch(repo, workspace: root,
            sourceHelper: root.appendingPathComponent("scripts/github_source.py"),
            modPackage: app.package) { fetched = $0 }
        precondition(result.ok && fetched?.path == source.path)
        var mod = ModRequest(app)
        let workspace = ChatFolders(chat: root, work: nil).projectWorkspace(mod.id)!
        mod.prepare(support: root, checkout: root, privateWorkspace: workspace, fetched: fetched)
        guard let copy = mod.privateSource else { fatalError(mod.sourceNotice) }
        precondition(copy.lastPathComponent == mod.id && mod.id != app.package)
        for excluded in ["saves", ".violet-source.json"] {
            precondition(!fm.fileExists(atPath: copy.appendingPathComponent(excluded).path))
        }
        let main = copy.appendingPathComponent("src/main.rs")
        let code = try String(contentsOf: main, encoding: .utf8)
        precondition(code.contains("/data/\(mod.id).s") && !code.contains("/data/metro"))
        let manifest = try String(contentsOf: copy.appendingPathComponent("Cargo.toml"), encoding: .utf8)
        precondition(manifest.contains("name = \"\(mod.id)\""))
        let catalogFile = root.appendingPathComponent("projects.json")
        let catalog = try ProjectCatalog(file: catalogFile, workspaceRoot: root)
        let original = try catalog.create(title: app.title, sourceFolder: source, existingPackageName: app.package,
            origin: .init(attribution: app.owner, repository: repo, release: "v1", sourceRevision: nil),
            trustedUpdateSource: .init(repository: repo, packageName: app.package))
        let fork = try catalog.fork(from: original.id, title: mod.displayTitle!, sourceFolder: copy)
        precondition(fork.trustedUpdateSource == nil && fork.parentProjectID == original.id)
        precondition(fork.packageName == mod.id && fork.sourceFolder.lastPathComponent == mod.id)
        let marker = copy.appendingPathComponent(".violet-mod.json")
        let provenance = try JSONDecoder().decode([String: String].self, from: Data(contentsOf: marker))
        precondition(provenance["package"] == fork.packageName && provenance["originalRepository"] == repo)
        precondition(provenance["originalAuthor"] == app.owner && mod.prompt.contains(fork.packageName))
        let reopened = try ProjectCatalog(file: catalogFile, workspaceRoot: root)
        precondition(try! reopened.edit(id: original.id) == original)
        let edit = try reopened.edit(id: fork.id)
        precondition(edit == fork && reopened.projects.count == 2)
        let edited = Data((code + "\n// private edit").utf8)
        try edited.write(to: edit.sourceFolder.appendingPathComponent("src/main.rs"))
        precondition(try! Data(contentsOf: receipt) == initial)
        let previous = app
        app.release = try release(2)
        precondition(receipts.offersUpdate(app))
        do {
            try ReleasedAppDownload.validate(Data(bytes.dropLast()), expectedSize: app.release!.size)
            fatalError("accepted truncated update")
        } catch is ReleasedAppDownload.Failure {}
        precondition(try! Data(contentsOf: receipt) == initial)
        try ReleasedAppDownload.validate(bytes, expectedSize: app.release!.size)
        try receipts.record(app)
        receipts = CatalogReceipts(directory: root)
        precondition(!receipts.offersUpdate(previous) && !receipts.offersUpdate(app))
        precondition(try! Data(contentsOf: main) == edited)
        for (name, content) in files {
            precondition(try! Data(contentsOf: source.appendingPathComponent(name)) == Data(content.utf8))
        }
        try checkRegistration(root: root, app: app, source: source, origin: original.origin!)
        print("PASS: Get, Mod, fork/edit, update receipts, original source and save bytes, package equality and rollback")
    }

    static func checkRegistration(root: URL, app: DirectoryApp, source: URL, origin: ProjectCatalog.Origin) throws {
        let fm = FileManager.default
        let file = root.appendingPathComponent("direct.json")
        var reserved = ModRequest(app)
        let catalog = try ProjectCatalog(file: file, workspaceRoot: root, reservedPackageNames: [reserved.id])
        func register(_ folder: URL, _ title: String) throws {
            try catalog.fork(title: title, sourceFolder: folder, language: .rust, origin: origin)
        }
        func checkRollback(_ request: ModRequest) {
            precondition(request.privateSource == nil && catalog.projects.isEmpty)
            for path in ["apps/" + request.id, "mod-requests/" + request.id + ".txt", "direct.json"] {
                precondition(!fm.fileExists(atPath: root.appendingPathComponent(path).path))
            }
        }
        reserved.prepare(support: root, checkout: root, privateWorkspace: root, fetched: source, registerFork: register)
        precondition(reserved.sourceNotice.contains("register"))
        checkRollback(reserved)

        // Unsafe source still fails before its private copy is registered.
        let bad = root.appendingPathComponent("bad-source")
        try fm.createDirectory(at: bad, withIntermediateDirectories: true)
        try Data(#"name = "wrong""#.utf8).write(to: bad.appendingPathComponent("Cargo.toml"))
        try fm.createSymbolicLink(at: bad.appendingPathComponent("escape"), withDestinationURL: source)
        var direct = ModRequest(app)
        direct.prepare(support: root, checkout: root, privateWorkspace: root, fetched: bad) { _, _ in
            fatalError("failed copy reached catalog")
        }
        checkRollback(direct)
        let incomplete = root.appendingPathComponent("apps/" + direct.id)
        do { try register(incomplete, "Incomplete"); fatalError("accepted absent Mod") }
        catch ProjectCatalog.Failure.invalidPackageName {}
        direct.prepare(support: root, checkout: root, privateWorkspace: root, fetched: source, registerFork: register)
        precondition(direct.privateSource != nil && catalog.projects.count == 1, direct.sourceNotice)
        let saved = try ProjectCatalog(file: file, workspaceRoot: root)
        let project = saved.projects[0]
        precondition(project.packageName == direct.id && project.parentProjectID == nil && project.trustedUpdateSource == nil)
        precondition(project.title == app.title + " Mod 2")
        let duplicate = root.appendingPathComponent("other/" + direct.id)
        try fm.createDirectory(at: duplicate.deletingLastPathComponent(), withIntermediateDirectories: true)
        try fm.copyItem(at: direct.privateSource!, to: duplicate)
        do { try register(duplicate, "Collision"); fatalError("reused package") }
        catch ProjectCatalog.Failure.packageAlreadyUsed {}
        let mismatch = root.appendingPathComponent("other/" + ModRequest(app).id)
        try fm.moveItem(at: duplicate, to: mismatch)
        do { try register(mismatch, "Mismatch"); fatalError("accepted mismatched marker") }
        catch ProjectCatalog.Failure.invalidPackageName {}
        precondition(catalog.projects == saved.projects)
    }
}
