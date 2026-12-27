import Foundation

@main
enum ProjectCatalogHost {
    static var checks = 0
    static func check(_ value: Bool, _ message: String) {
        precondition(value, message)
        checks += 1
    }
    static func fails(_ expected: ProjectCatalog.Failure, _ body: () throws -> Void) {
        do { try body(); preconditionFailure("expected \(expected)") }
        catch let error as ProjectCatalog.Failure { check(error == expected, "expected \(expected), got \(error)") }
        catch { preconditionFailure("unexpected \(error)") }
    }

    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("project-catalog-" + UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let work = root.appendingPathComponent("work")
        try fm.createDirectory(at: work, withIntermediateDirectories: true)
        let file = root.appendingPathComponent("state/catalog.json")
        let catalog = try ProjectCatalog(file: file, workspaceRoot: work, reservedPackageNames: ["oldgame", "settings"])
        let original = try catalog.create(title: "Counter", sourceFolder: work.appendingPathComponent("counter"), existingPackageName: "oldgame")
        check(original.language == .rust, "new apps default to Rust")
        check(original.packageName == "oldgame", "existing phone package stays unchanged")
        check(original.currentCheckpoint == nil && original.installedRevisions.isEmpty, "creation does not invent build or install success")
        let second = try catalog.create(title: "Counter", sourceFolder: work.appendingPathComponent("second"), language: .python)
        check(second.id != original.id && second.packageName != original.packageName, "matching titles create separate identities")
        check(second.packageName.count <= 12 && second.packageName != "settings", "new mapping fits handset names and avoids reservations")
        check(try catalog.edit(id: second.id) == second, "editing returns exact existing project and language")
        check(catalog.resolve(title: "counter") == .ambiguous([original.id, second.id]), "same title asks which project")
        check(catalog.resolve(currentID: original.id, title: "Counter") == .ambiguous([original.id, second.id]), "current selection cannot silently settle title collision")
        check(catalog.resolve(explicitID: second.id, currentID: original.id, title: "Counter") == .selected(second), "explicit UUID wins")
        check(catalog.resolve(currentID: second.id) == .selected(second), "unambiguous follow-up uses current project")
        check(catalog.resolve(explicitID: UUID(), currentID: original.id) == .notFound, "stale explicit identity never falls back")
        check(catalog.resolve(title: "missing") == .notFound, "unknown title never overwrites current project")
        try catalog.rename(id: second.id, title: "  My Counter  ")
        let renamed = try catalog.edit(id: second.id)
        check(renamed.title == "My Counter" && renamed.id == second.id && renamed.packageName == second.packageName, "rename changes title only")
        check(catalog.resolve(title: "Counter") == .selected(original), "renamed project no longer collides")
        fails(.packageAlreadyUsed) { _ = try catalog.create(title: "Other", sourceFolder: work.appendingPathComponent("other"), existingPackageName: "oldgame") }
        fails(.invalidPackageName) { _ = try catalog.create(title: "Bad", sourceFolder: work.appendingPathComponent("bad"), existingPackageName: "too-long-package") }
        fails(.sourceAlreadyUsed) { _ = try catalog.create(title: "Overwrite", sourceFolder: original.sourceFolder) }
        fails(.sourceOutsideWorkspace) { _ = try catalog.create(title: "Outside", sourceFolder: root.appendingPathComponent("outside")) }
        fails(.invalidTitle) { try catalog.rename(id: second.id, title: " \n ") }
        let outside = root.appendingPathComponent("outside")
        try fm.createDirectory(at: outside, withIntermediateDirectories: true)
        let link = work.appendingPathComponent("linked")
        try fm.createSymbolicLink(at: link, withDestinationURL: outside)
        fails(.sourceOutsideWorkspace) { _ = try catalog.create(title: "Linked", sourceFolder: link.appendingPathComponent("app")) }

        try catalog.recordSuccessfulBuild(id: original.id, checkpoint: "build-one")
        var built = try catalog.edit(id: original.id)
        check(built.currentCheckpoint == "build-one" && built.installedRevisions.isEmpty, "successful build is not a device install")
        try catalog.recordInstalled(id: original.id, device: "phone-a", checkpoint: "build-one")
        try catalog.recordSuccessfulBuild(id: original.id, checkpoint: "build-two")
        built = try catalog.edit(id: original.id)
        check(built.currentCheckpoint == "build-two" && built.installedRevisions["phone-a"] == "build-one", "later build leaves installed revision alone")
        try catalog.recordInstalled(id: original.id, device: "phone-b", checkpoint: "build-two")
        try catalog.recordInstalled(id: original.id, device: "phone-a", checkpoint: "build-one")
        built = try catalog.edit(id: original.id)
        check(built.installedRevisions == ["phone-a": "build-one", "phone-b": "build-two"], "two devices track different installed revisions")
        fails(.unknownCheckpoint) { try catalog.recordInstalled(id: original.id, device: "phone-a", checkpoint: "failed-build") }
        fails(.invalidDevice) { try catalog.recordInstalled(id: original.id, device: " ", checkpoint: "build-one") }
        fails(.invalidCheckpoint) { try catalog.recordSuccessfulBuild(id: original.id, checkpoint: " ") }
        check(try catalog.edit(id: original.id) == built, "failed events leave latest successful state intact")

        let origin = ProjectCatalog.Origin(attribution: "Original Author", repository: "owner/game", release: "v2", sourceRevision: "exact-source")
        let trusted = ProjectCatalog.TrustedUpdateSource(repository: "owner/game", packageName: "publisher")
        let publisher = try catalog.create(title: "Publisher", sourceFolder: work.appendingPathComponent("publisher"), language: .c,
                                           existingPackageName: "publisher", origin: origin, trustedUpdateSource: trusted)
        let fork = try catalog.fork(from: publisher.id, title: "Publisher", sourceFolder: work.appendingPathComponent("fork"))
        check(fork.id != publisher.id && fork.packageName != publisher.packageName && fork.language == .c, "mod creates separate package with original language")
        check(fork.origin == origin && fork.parentProjectID == publisher.id && fork.creation == .fork, "mod credits exact origin")
        check(fork.trustedUpdateSource == nil && publisher.trustedUpdateSource == trusted, "publisher update authority does not follow private fork")
        let noGet = try catalog.fork(title: "Direct Mod", sourceFolder: work.appendingPathComponent("no-get"), language: .python, origin: origin)
        check(noGet.origin == origin && noGet.creation == .fork && noGet.parentProjectID == nil, "Mod works without Get")
        let duplicate = try catalog.duplicate(id: original.id, title: "Counter copy", sourceFolder: work.appendingPathComponent("copy"))
        check(duplicate.id != original.id && duplicate.packageName != original.packageName && duplicate.creation == .duplicate, "duplicate is separate identity")
        check(duplicate.currentCheckpoint == nil && duplicate.installedRevisions.isEmpty && duplicate.successfulCheckpoints.isEmpty, "duplicate cannot inherit build or device success")
        check(try catalog.edit(id: original.id) == built, "fork and duplicate leave original state alone")

        let reopened = try ProjectCatalog(file: file, workspaceRoot: work)
        check(reopened.projects == catalog.projects, "restart keeps identities, mappings, attribution, builds and per-device installs")
        check(try reopened.edit(id: publisher.id).trustedUpdateSource == trusted, "trusted update source survives separately from UUID")
        let count = catalog.projects.count
        fails(.unknownProject) { _ = try catalog.duplicate(id: UUID(), title: "Unknown", sourceFolder: work.appendingPathComponent("unknown")) }
        check(catalog.projects.count == count, "invalid operation adds no project")

        let blocked = root.appendingPathComponent("blocked")
        let unwritable = try ProjectCatalog(file: blocked.appendingPathComponent("catalog.json"), workspaceRoot: work)
        try Data("not a directory".utf8).write(to: blocked)
        do { _ = try unwritable.create(title: "Failed write", sourceFolder: work.appendingPathComponent("failed")); preconditionFailure("write must fail") }
        catch { check(unwritable.projects.isEmpty, "persistence failure does not report or retain an uncommitted project") }
        print("ProjectCatalogHost: \(checks) checks passed")
    }
}
