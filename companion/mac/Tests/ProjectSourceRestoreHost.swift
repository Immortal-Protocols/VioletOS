import Foundation
import CryptoKit

@main enum ProjectSourceRestoreHost {
    struct Unexpected: Error { let detail: String }
    static func check(_ ok: Bool, _ detail: String) throws {
        if !ok { throw Unexpected(detail: detail) }
    }
    static func refused(_ action: () throws -> Void) throws {
        do { try action() } catch { return }
        throw Unexpected(detail: "Unexpectedly allowed mutation")
    }

    static func main() throws {
        guard CommandLine.arguments.count == 2 else { throw Unexpected(detail: "Pass the bundled Git helper path") }
        let git = URL(fileURLWithPath: CommandLine.arguments[1])
        let fm = FileManager.default
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
        let workspace = root.appendingPathComponent("workspace")
        let edits = root.appendingPathComponent("edits")
        for path in [workspace, edits] { try fm.createDirectory(at: path, withIntermediateDirectories: true) }
        defer { try? fm.removeItem(at: root) }
        func reopen() -> BuildCardHistory { BuildCardHistory(support: root, workspace: workspace, gitExecutable: git) }
        let cards = reopen()
        let backend = ProjectSourceRestore(history: cards)
        let a = UUID(), b = UUID(), waiting = UUID()
        let project = try cards.prepare(buildID: a, title: "Counter", proposedPackage: "counter", language: .python)
        let id = project.id
        let source = BuildCardSource(language: .python, package: project.packageName)
        let entry = project.sourceFolder.appendingPathComponent(source.entry)
        func build(_ job: UUID, _ n: Int) throws -> String {
            let folder = workspace.appendingPathComponent(job.uuidString)
            try source.write("count = \(n)", title: "Counter", caps: n == 3 ? ["audio"] : [], in: folder)
            let file = folder.appendingPathComponent("artifact")
            try Data("test artifact \(n)".utf8).write(to: file)
            return try cards.record(buildID: job, title: "Counter", snapshot: BuildCardHistory.capture(source, in: folder),
                                    artifact: file, toolchain: "fixture").checkpoint
        }
        let first = try build(a, 1)
        for job in [b, waiting] {
            _ = try cards.prepare(buildID: job, title: "Counter", proposedPackage: "counter", language: .python, previousBuildID: a)
        }
        let second = try build(b, 3)
        try cards.recordInstalled(buildID: b, device: "mock-preview")
        let before = try backend.versions(projectID: id)
        let raw = try ProjectHistory(root: root.appendingPathComponent("project-history/git"), gitExecutable: git, writableRoots: [workspace])
        let catalogURL = root.appendingPathComponent("project-history/catalog.json")
        let catalogBytes = try Data(contentsOf: catalogURL)
        let bytes = try Data(contentsOf: entry)
        let staleCatalog = try ProjectCatalog(file: catalogURL, workspaceRoot: workspace)
        let oldWriter = try ProjectCoordinator(catalog: staleCatalog, history: raw, stagingRoot: workspace.appendingPathComponent("stage"))
        let oldTicket = try oldWriter.beginBuild(projectID: id)
        let originalFolders = try fm.contentsOfDirectory(atPath: project.sourceFolder.deletingLastPathComponent().path).sorted()
        func restore() throws -> ProjectSourceRestore.Versions {
            try backend.restore(projectID: id, checkpoint: first, expectedCurrent: second)
        }
        try refused { _ = try backend.restore(projectID: id, checkpoint: second, expectedCurrent: second) }
        try refused { _ = try backend.restore(projectID: id, checkpoint: String(repeating: "a", count: 40), expectedCurrent: second) }
        try refused { _ = try backend.restore(projectID: UUID(), checkpoint: first, expectedCurrent: second) }
        let draft = Data("pending changes".utf8)
        try draft.write(to: entry)
        try refused { _ = try restore() }
        try check(try Data(contentsOf: entry) == draft, "canonical edit overwritten")
        try bytes.write(to: entry)
        let edit = try cards.nativeSource(identity: id.uuidString, editableRoot: edits)!
        let busy = try cards.beginToolBuild(workspace: edit.workspace, package: project.packageName)!
        try refused { _ = try restore() }
        cards.cancelToolBuild(busy)
        try refused {
            _ = try raw.appendRestore(projectID: id, from: first, expectedCurrent: second) { _ in
                throw CocoaError(.fileWriteOutOfSpace)
            }
        }
        try check(try raw.revisions(projectID: id).map(\.commit) == [second, first], "failed publish advanced Git")
        try check(try backend.versions(projectID: id) == before, "failed restore changed visible history")
        try check(try Data(contentsOf: catalogURL) == catalogBytes, "failed restore changed catalog")
        try check(try Data(contentsOf: entry) == bytes, "failed restore changed source")
        try check(try fm.contentsOfDirectory(atPath: project.sourceFolder.deletingLastPathComponent().path).sorted() == originalFolders,
                  "rejected restoration published an extra source folder")
        print("PASS invalid selection, pending edits, active build and publication failure")

        let previousEdit = edit.workspace.appendingPathComponent(source.entry)
        try draft.write(to: previousEdit)
        let after = try restore()
        let restored = after.currentCheckpoint
        try check(after.versions.map(\.checkpoint) == [restored, second, first] && after.versions.first?.restoredFrom == first,
                  "restore must append, retaining later history")
        try check(Set(after.versions.map(\.checkpoint)).count == 3, "no new revision")
        let revisions = try raw.revisions(projectID: id)
        try check(revisions[0].metadata.artifactSHA256.isEmpty && revisions[0].metadata.toolchain.isEmpty,
                  "restore claimed artifact or toolchain")
        let catalog = try ProjectCatalog(file: catalogURL, workspaceRoot: workspace)
        let current = try catalog.edit(id: id)
        try check(current.successfulCheckpoints == [first, second] && current.installedRevisions == ["mock-preview": second],
                  "restore invented build or install")
        let coordinator = try ProjectCoordinator(catalog: catalog, history: raw, stagingRoot: workspace.appendingPathComponent("stage"))
        try refused { try catalog.recordSuccessfulBuild(id: id, checkpoint: restored) }
        try refused { _ = try coordinator.recoverSuccessfulBuild(projectID: id, checkpoint: restored) }
        try refused { try coordinator.recordInstalled(projectID: id, device: "mock-preview", packageName: project.packageName,
                                                      checkpoint: restored, artifactSHA256: "") }
        try refused { _ = try restore() }
        try refused { _ = try build(waiting, 9) }
        try refused { try staleCatalog.rename(id: id, title: "Stale project name") }
        try refused {
            _ = try oldWriter.completeBuild(ticket: oldTicket, files: [source.entry: bytes], metadata: revisions[1].metadata)
        }
        try check(try raw.revisions(projectID: id) == revisions, "stale completion changed Git")
        try refused { _ = try cards.beginToolBuild(workspace: edit.workspace, package: project.packageName) }
        try check(try Data(contentsOf: previousEdit) == draft, "pending edit in old workspace lost")
        try check(try Data(contentsOf: entry) == bytes, "old canonical folder changed")
        print("PASS distinct source-only revision, no install, stale builds rejected, previous workspaces preserved")

        let fresh = reopen()
        let restarted = ProjectSourceRestore(history: fresh)
        try check(try restarted.versions(projectID: id) == after, "restart lost history")
        let fromCard = try fresh.projectForBuild(buildID: b)
        try check(fromCard.id == id && fromCard.sourceFolder == current.sourceFolder, "card lost canonical generation")
        try check(try Data(contentsOf: fromCard.sourceFolder.appendingPathComponent(source.entry)) == Data("count = 1".utf8),
                  "canonical restore did not match selected revision")
        let canonicalTicket = try fresh.beginToolBuild(workspace: fromCard.sourceFolder, package: project.packageName)!
        try check(canonicalTicket.basedOnCheckpoint == restored && canonicalTicket.inputs.files[source.entry] == Data("count = 1".utf8),
                  "direct canonical build used stale files")
        fresh.cancelToolBuild(canonicalTicket)
        let next = try fresh.nativeSource(identity: project.packageName, editableRoot: edits)!
        try check(next.checkpoint == restored && next.project.id == id && next.workspace != edit.workspace,
                  "next edit uses the wrong identity or folder")
        try check(next.files == next.checkpointFiles && next.files[source.entry] == Data("count = 1".utf8)
                  && next.files[source.directory + "/manifest.txt"] == nil, "wrong base or leftover file")
        let nextTicket = try fresh.beginToolBuild(workspace: next.workspace, package: project.packageName)!
        try check(nextTicket.basedOnCheckpoint == restored && nextTicket.inputs.files == next.files, "stale next build")
        fresh.cancelToolBuild(nextTicket)
        let digest = SHA256.hash(data: Data("test artifact 3".utf8)).map { String(format: "%02x", $0) }.joined()
        func installed(_ device: String, _ hash: String) throws -> ProjectCatalog.Project? {
            try fresh.installedVoiceProject(package: project.packageName, phone: device,
                                            digest: hash, confirmedPromotion: false)
        }
        // The first restore is a different version than the installed artifact.
        try refused { _ = try installed("mock-preview", digest) }
        let again = try restarted.restore(projectID: id, checkpoint: second, expectedCurrent: restored)
        try check(again.versions.count == 4 && again.versions.first?.restoredFrom == second, "later version unavailable")
        let matched = try installed("mock-preview", digest)
        try check(matched?.id == id && matched?.currentCheckpoint == again.currentCheckpoint &&
                  matched?.installedRevisions["mock-preview"] == second, "restore lost installed identity")
        try refused { _ = try installed("other", digest) }
        try refused { _ = try installed("mock-preview", String(repeating: "0", count: 64)) }
        let latest = try fresh.nativeSource(identity: id.uuidString, editableRoot: edits)!
        try check(latest.files[source.entry] == bytes && latest.files[source.directory + "/manifest.txt"] != nil,
                  "restoring later version lost its files")
        let edited = Data("count = 4".utf8)
        try edited.write(to: latest.workspace.appendingPathComponent(source.entry))
        let ticket = try fresh.beginToolBuild(workspace: latest.workspace, package: project.packageName)!
        let artifact = latest.workspace.appendingPathComponent("fixture-output")
        try Data("fixture artifact 4".utf8).write(to: artifact)
        let receipt = try fresh.completeToolBuild(ticket, artifact: artifact, toolchain: "fixture")
        let final = try reopen().nativeSource(identity: id.uuidString, editableRoot: edits)!
        try check(receipt.projectID == id && !receipt.preservedPendingSource && final.files[source.entry] == edited,
                  "post-restore build failed to advance registered source")
        try check(try Data(contentsOf: final.project.sourceFolder.appendingPathComponent(source.entry)) == edited,
                  "canonical source did not follow managed edit")
        try check(final.project.installedRevisions == ["mock-preview": second], "build changed installed version")
        print("PASS reopen, canonical and managed edits use restored source, later revision and next build preserved")
    }
}
