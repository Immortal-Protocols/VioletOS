import Foundation

@main enum ProjectCoordinatorHost {
    struct TestFailure: Error { let message: String }
    static let fm = FileManager.default
    static func check(_ test: @autoclosure () throws -> Bool, _ message: String) throws {
        if try !test() { throw TestFailure(message: message) }
    }
    static func expect(_ error: ProjectCoordinator.Failure, _ action: () throws -> Void) throws {
        do { try action() }
        catch let found as ProjectCoordinator.Failure { try check(found == error, "expected \(error), found \(found)"); return }
        throw TestFailure(message: "expected \(error)")
    }
    static func main() throws {
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("violet-coordinator-" + UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let workspace = root.appendingPathComponent("authorized")
        try fm.createDirectory(at: workspace, withIntermediateDirectories: true)
        let catalogFile = root.appendingPathComponent("private/catalog.json")
        let catalog = try ProjectCatalog(file: catalogFile, workspaceRoot: workspace)
        let history = try ProjectHistory(root: root.appendingPathComponent("private/history"),
            gitExecutable: URL(fileURLWithPath: "/usr/bin/git"), writableRoots: [workspace])
        let coordinator = try ProjectCoordinator(catalog: catalog, history: history, stagingRoot: workspace.appendingPathComponent("staging"))
        let saves = root.appendingPathComponent("phone-saves.json")
        try Data("player progress remains".utf8).write(to: saves)
        let origin = ProjectCatalog.Origin(attribution: "Original author", repository: "https://example.invalid/repo", release: "v1", sourceRevision: "source-at-v1")
        let trust = ProjectCatalog.TrustedUpdateSource(repository: "https://example.invalid/repo", packageName: "published")
        let aFolder = workspace.appendingPathComponent("project-a")
        try fm.createDirectory(at: aFolder, withIntermediateDirectories: true)
        let pending = aFolder.appendingPathComponent("main.py")
        try Data("unfinished owner edit".utf8).write(to: pending)
        let a = try coordinator.create(title: "Counter", sourceFolder: aFolder, language: .python,
            existingPackageName: "countera", origin: origin, trustedUpdateSource: trust)
        let b = try coordinator.create(title: "Counter", sourceFolder: workspace.appendingPathComponent("project-b"))
        try check(a.id != b.id && a.packageName != b.packageName && b.language == .rust, "same title does not merge identity; new apps default to Rust")
        try check(coordinator.resolve(title: "Counter") == .ambiguous([a.id, b.id]), "title collision requires selection")
        try check(coordinator.resolve(explicitID: a.id, currentID: b.id) == .selected(a), "explicit project selection wins across models")
        try coordinator.rename(projectID: a.id, title: "Renamed Counter")
        let edited = try coordinator.edit(projectID: a.id)
        try check(edited.id == a.id && edited.packageName == "countera" && edited.language == .python && edited.sourceFolder.path == aFolder.path, "rename/edit preserve stable ID, package, source and language")
        let fork = try coordinator.fork(projectID: a.id, title: "My Mod", sourceFolder: workspace.appendingPathComponent("fork"))
        let duplicate = try coordinator.duplicate(projectID: a.id, title: "Copy", sourceFolder: workspace.appendingPathComponent("copy"))
        let withoutGet = try coordinator.fork(title: "Direct Mod", sourceFolder: workspace.appendingPathComponent("direct-mod"), language: .rust, origin: origin)
        try check(fork.origin == origin && fork.trustedUpdateSource == nil && fork.id != a.id && fork.packageName != a.packageName, "fork credits author but cannot receive publisher updates")
        try check(duplicate.id != fork.id && duplicate.currentCheckpoint == nil && duplicate.installedRevisions.isEmpty, "duplicate starts separate history and install state")
        try check(withoutGet.creation == .fork && withoutGet.origin == origin && withoutGet.parentProjectID == nil, "Mod works before Get")
        let metadata = ProjectHistory.Metadata(artifactSHA256: String(repeating: "a", count: 64), toolchain: "runtime-one", dependencies: ["api": "1"])
        let meta2 = ProjectHistory.Metadata(artifactSHA256: String(repeating: "b", count: 64), toolchain: "runtime-one")
        let firstFiles = ["main.py": Data("count += 1".utf8)]
        let secondFiles = ["main.py": Data("count += 3".utf8)]
        let ticketA = try coordinator.beginBuild(projectID: a.id)
        try expect(.busy) { _ = try coordinator.beginBuild(projectID: a.id) }
        try expect(.busy) { _ = try coordinator.edit(projectID: a.id) }
        try expect(.busy) { _ = try coordinator.duplicate(projectID: a.id, title: "Busy", sourceFolder: workspace.appendingPathComponent("busy-copy")) }
        let ticketB = try coordinator.beginBuild(projectID: b.id)
        try coordinator.failBuild(ticket: ticketB)
        try check(try coordinator.revisions(projectID: b.id).isEmpty, "failed build leaves no checkpoint")
        let first = try coordinator.completeBuild(ticket: ticketA, files: firstFiles, metadata: metadata)
        try check(coordinator.project(id: a.id)?.currentCheckpoint == first.commit && coordinator.project(id: a.id)?.installedRevisions.isEmpty == true, "successful source checkpoint is separate from install")
        try expect(.invalidTicket) { _ = try coordinator.completeBuild(ticket: ticketA, files: secondFiles, metadata: meta2) }
        try expect(.packageMismatch) { try coordinator.recordInstalled(projectID: a.id, device: "phone-1", packageName: b.packageName, checkpoint: first.commit, artifactSHA256: metadata.artifactSHA256) }
        try expect(.artifactMismatch) { try coordinator.recordInstalled(projectID: a.id, device: "phone-1", packageName: a.packageName, checkpoint: first.commit, artifactSHA256: meta2.artifactSHA256) }
        try coordinator.recordInstalled(projectID: a.id, device: "phone-1", packageName: a.packageName, checkpoint: first.commit, artifactSHA256: metadata.artifactSHA256)
        let second = try coordinator.recordSuccessfulBuild(projectID: a.id, files: secondFiles, metadata: meta2)
        try check(coordinator.project(id: a.id)?.installedRevisions["phone-1"] == first.commit, "new build does not pretend an existing phone updated")
        try coordinator.recordInstalled(projectID: a.id, device: "phone-2", packageName: a.packageName, checkpoint: second.commit, artifactSHA256: meta2.artifactSHA256)
        try check(coordinator.project(id: a.id)?.installedRevisions["phone-1"] == first.commit && coordinator.project(id: a.id)?.installedRevisions["phone-2"] == second.commit, "devices retain distinct acknowledged revisions")
        let staged = try coordinator.stageRestore(projectID: a.id, checkpoint: first.commit)
        try check(try Data(contentsOf: staged.sourceFolder.appendingPathComponent("main.py")) == firstFiles["main.py"], "rollback stages matching source")
        try check(coordinator.project(id: a.id)?.currentCheckpoint == second.commit && coordinator.project(id: a.id)?.installedRevisions["phone-2"] == second.commit, "staging rollback leaves current build and devices alone")
        let failedRollback = try coordinator.beginBuild(projectID: a.id)
        try coordinator.failBuild(ticket: failedRollback)
        try check(coordinator.project(id: a.id)?.currentCheckpoint == second.commit, "failed rollback rebuild leaves current revision intact")
        let rollback = try coordinator.recordSuccessfulBuild(projectID: a.id, files: firstFiles, metadata: metadata)
        try check(try coordinator.revisions(projectID: a.id).map(\.commit) == [rollback.commit, second.commit, first.commit], "successful rollback appends and retains later history")
        try check(try Data(contentsOf: pending) == Data("unfinished owner edit".utf8), "coordinator does not overwrite unfinished source edits")
        try check(try Data(contentsOf: saves) == Data("player progress remains".utf8), "all operations leave phone saves untouched")

        // Simulate disk failure after Git committed but before catalog JSON saved.
        let savedCatalog = try Data(contentsOf: catalogFile)
        let recoveryTicket = try coordinator.beginBuild(projectID: a.id)
        try fm.removeItem(at: catalogFile)
        try fm.createDirectory(at: catalogFile, withIntermediateDirectories: false)
        var durableCommit: String?
        do { _ = try coordinator.completeBuild(ticket: recoveryTicket, files: secondFiles, metadata: meta2) }
        catch ProjectCoordinator.Failure.catalogWriteFailed(let checkpoint) { durableCommit = checkpoint }
        try check(durableCommit != nil, "catalog failure exposes durable commit for recovery")
        try check(coordinator.project(id: a.id)?.currentCheckpoint == rollback.commit, "failed catalog write does not mutate in-memory current revision")
        try fm.removeItem(at: catalogFile)
        try savedCatalog.write(to: catalogFile)
        let restartedCatalog = try ProjectCatalog(file: catalogFile, workspaceRoot: workspace)
        let restarted = try ProjectCoordinator(catalog: restartedCatalog, history: history, stagingRoot: workspace.appendingPathComponent("staging"))
        let recovered = try restarted.recoverSuccessfulBuild(projectID: a.id)
        try check(recovered.commit == durableCommit && restarted.project(id: a.id)?.currentCheckpoint == durableCommit, "restart recovers latest durable build without making duplicate commits")
        try check(restarted.project(id: a.id)?.installedRevisions["phone-1"] == first.commit, "recovery does not change device installation state")
        let recoveredAgain = try restarted.recoverSuccessfulBuild(projectID: a.id, checkpoint: recovered.commit)
        try check(recoveredAgain == recovered, "recovery is idempotent")
        try check(restarted.projects.count == 5 && restarted.project(id: a.id)?.packageName == "countera", "all stable project identities survive restart")
        try expect(.unknownCheckpoint) { _ = try restarted.stageRestore(projectID: b.id, checkpoint: first.commit) }
        let beforeStale = try history.revisions(projectID: a.id).count
        let staleTicket = try restarted.beginBuild(projectID: a.id)
        // A legacy integration changed selection while the build was running.
        try restartedCatalog.recordSuccessfulBuild(id: a.id, checkpoint: rollback.commit)
        try expect(.staleBuild) { _ = try restarted.completeBuild(ticket: staleTicket, files: secondFiles, metadata: meta2) }
        try check(try history.revisions(projectID: a.id).count == beforeStale, "stale completion never checkpoints source over a changed base")
        try restartedCatalog.recordSuccessfulBuild(id: a.id, checkpoint: recovered.commit)
        let retry = try restarted.beginBuild(projectID: a.id)
        try restarted.failBuild(ticket: retry)
        print("ProjectCoordinatorHost: all tests passed")
    }
}
