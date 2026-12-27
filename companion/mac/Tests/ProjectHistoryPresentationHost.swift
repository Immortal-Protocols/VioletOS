import Foundation

@main enum ProjectHistoryPresentationHost {
    enum Failure: LocalizedError {
        case stale
        var errorDescription: String? { "The source changed." }
    }
    final class Calls {
        let lock = NSLock()
        var loads = 0
        var restores: [(UUID, String, String)] = []
        var allOffMain = true
        func loaded() { lock.lock(); defer { lock.unlock() }; loads += 1; allOffMain = allOffMain && !Thread.isMainThread }
        func restored(_ id: UUID, _ checkpoint: String, _ expected: String) {
            lock.lock(); defer { lock.unlock() }
            restores.append((id, checkpoint, expected)); allOffMain = allOffMain && !Thread.isMainThread
        }
    }
    static func check(_ value: @autoclosure () -> Bool, _ message: String) {
        precondition(value(), message)
    }
    @MainActor static func main() async {
        let id = UUID(), calls = Calls()
        let before = ProjectSourceRestore.Versions(projectID: id, package: "counter", title: "Counter",
            currentCheckpoint: "second", versions: [
                .init(checkpoint: "second", createdAt: Date(timeIntervalSince1970: 20)),
                .init(checkpoint: "first", createdAt: Date(timeIntervalSince1970: 10))])
        let after = ProjectSourceRestore.Versions(projectID: id, package: "counter", title: "Counter",
            currentCheckpoint: "restored", versions: [
                .init(checkpoint: "restored", createdAt: Date(timeIntervalSince1970: 30), restoredFrom: "first")] + before.versions)
        let model = ProjectHistoryPresentation(buildID: "card", load: { card in
            precondition(card == "card"); calls.loaded(); return before
        }, restore: { project, checkpoint, current in
            calls.restored(project, checkpoint, current); return after
        })
        check(!model.canRestore, "empty history cannot restore")
        await model.reload()
        model.select("second"); check(!model.canRestore, "current is not restorable")
        model.select("missing"); check(!model.canRestore, "foreign checkpoint rejected")
        await model.restoreSelected(); check(calls.restores.isEmpty, "invalid selection never reaches backend")
        model.select("first")
        check(model.canRestore && calls.restores.isEmpty, "selection alone never changes source")
        await model.restoreSelected()
        check(calls.restores.count == 1, "exactly one restore")
        let restore = calls.restores[0]
        check(restore.0 == id && restore.1 == "first" && restore.2 == "second", "restore preserves identity and stale guard")
        check(model.versions == after && model.selectedCheckpoint == nil && !model.canRestore, "new source revision becomes current")
        check(model.message == "Source restored. Build to update the app.", "does not claim app installed")
        check(calls.allOffMain, "disk work off main thread")

        let failed = Calls()
        let conflict = ProjectHistoryPresentation(buildID: "card", load: { _ in failed.loaded(); return before }, restore: {
            failed.restored($0, $1, $2); throw Failure.stale
        })
        await conflict.reload(); conflict.select("first"); await conflict.restoreSelected()
        check(failed.restores.count == 1 && failed.loads == 2, "failure refreshes once and never retries restore")
        check(conflict.error == "The source changed." && conflict.selectedCheckpoint == nil && !conflict.busy,
              "failure surfaces and invalidates selection")
        check(ProjectHistoryPresentation.confirmation == "This changes the project on your Mac. Your installed app and saved progress stay as they are.", "explicit source-only confirmation")
        print("PASS History selection, explicit restore, current revision, conflict handling and background disk work")
    }
}
