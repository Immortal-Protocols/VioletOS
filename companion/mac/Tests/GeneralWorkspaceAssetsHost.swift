// Compile with ChatLock.swift and ProjectCatalog.swift. All files and projects are synthetic.
import Foundation

@main
enum GeneralWorkspaceAssetsHost {
    private struct Failure: Error { let reason: String }
    private static func check(_ condition: @autoclosure () throws -> Bool, _ reason: String) throws {
        if try !condition() { throw Failure(reason: reason) }
    }

    static func main() {
        do { try run() }
        catch { fputs("GeneralWorkspaceAssetsHost failed: \(error)\n", stderr); exit(1) }
    }

    private static func run() throws {
        let fm = FileManager.default
        let root = URL(fileURLWithPath: ChatLock.real(fm.temporaryDirectory)).appendingPathComponent(UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let owner = ChatFolders(chat: root.appendingPathComponent("owner"), work: nil)
        try owner.prepare()
        let general = owner.generalFiles
        let staged = ChatFiles(folder: owner.attachments)
        try check(!fm.fileExists(atPath: owner.general.path), "ordinary setup created General")
        let original = root.appendingPathComponent("photo.jpg")
        let bytes = Data([0xff, 0xd8, 0x00, 0x7f, 0xff, 0xd9])
        try bytes.write(to: original)
        let copies = try general.share([original], staging: nil).get()
        try check(copies.count == 1 && copies.first?.deletingLastPathComponent().path == owner.general.path,
                  "owner share escaped General: \(copies) vs \(owner.general)")
        let photo = copies[0]
        try check(fm.contentsOfDirectory(atPath: owner.attachments.path).isEmpty, "share silently attached a file")
        let attachment = try general.share([photo], staging: staged).get()
        try check(attachment.count == 1 && attachment[0].deletingLastPathComponent().path == owner.attachments.path,
                  "explicit attachment did not stage a separate copy")
        try check(Data(contentsOf: attachment[0]) == bytes, "staged file changed")
        staged.remove(attachment)
        try check(Data(contentsOf: photo) == bytes, "withdrawing a draft deleted General's copy")
        _ = try general.perform(["action": "save", "name": "notes.txt", "text": "first"]) { _, _ in
            throw Failure(reason: "loose save tried to resolve a project")
        }
        let duplicate = try general.save(text: "second", named: "notes.txt")
        try check(duplicate.lastPathComponent != "notes.txt" && Data(contentsOf: duplicate) == Data("second".utf8),
                  "same-name save silently replaced the old file")
        try check(Data(contentsOf: owner.general.appendingPathComponent("notes.txt")) == Data("first".utf8),
                  "first loose file was changed")
        try check(fm.contentsOfDirectory(atPath: owner.attachments.path).isEmpty,
                  "a loose save silently attached new files")

        let work = root.appendingPathComponent("work")
        let catalogURL = root.appendingPathComponent("projects.json")
        try fm.createDirectory(at: work, withIntermediateDirectories: true)
        let catalog = try ProjectCatalog(file: catalogURL, workspaceRoot: work)
        for name in ["first", "second"] {
            try fm.createDirectory(at: work.appendingPathComponent(name), withIntermediateDirectories: true)
        }
        let first = try catalog.create(title: "Christmas Radio", sourceFolder: work.appendingPathComponent("first"))
        let second = try catalog.create(title: "Christmas Radio", sourceFolder: work.appendingPathComponent("second"))
        let targets = [first.sourceFolder, second.sourceFolder]
        let untouched = first.sourceFolder.appendingPathComponent("keep.txt")
        try Data("unrelated".utf8).write(to: untouched)
        let before = try Data(contentsOf: catalogURL)
        let reopened = try ProjectCatalog(file: catalogURL, workspaceRoot: work)
        let candidates = reopened.projects.map { ($0.id, $0.title, $0.packageName) }
        let title = "  christmas radio  "
        for request in ["Use holiday.jpg", "Put it in Christmas Radio",
                        "Use \(first.packageName) or \(second.packageName)",
                        "Use \(first.id) or \(second.id)",
                        "Use this.\nFiles added to this chat:\n- /ignored/\(first.packageName)/photo.jpg"] {
            for id in [first.id, second.id] {
                try check(!ChatFiles.selectedProject(id, in: request, candidates: candidates),
                          "provider-supplied ID resolved an ambiguous request: \(request)")
            }
        }
        for reference in [second.id.uuidString.lowercased(), second.packageName] {
            let request = "Put photo.jpg into \(reference)."
            try check(ChatFiles.selectedProject(second.id, in: request, candidates: candidates) &&
                      !ChatFiles.selectedProject(first.id, in: request, candidates: candidates),
                      "provider could substitute a different destination")
        }
        for current in [nil, first.id, second.id] {
            try check(reopened.resolve(currentID: current, title: title) == .ambiguous([first.id, second.id]),
                      "ambiguous destination silently selected a project")
        }
        try check(reopened.resolve(explicitID: UUID(), currentID: first.id, title: title) == .notFound,
                  "stale selection fell back to current project")
        for choices in [[], targets] {
            do {
                _ = try general.copyAsset(named: photo.lastPathComponent, to: choices, within: work)
                throw Failure(reason: "zero or multiple destinations accepted")
            } catch ChatFiles.GeneralError.chooseProject {}
        }
        var args = ["action": "copy", "name": photo.lastPathComponent]
        do {
            _ = try general.perform(args) { _, _ in throw Failure(reason: "destination guessed") }
            throw Failure(reason: "missing project ID accepted")
        } catch ChatFiles.GeneralError.chooseProject {}
        try check(targets.allSatisfy { !fm.fileExists(atPath: $0.appendingPathComponent("assets").path) },
                  "ambiguous request mutated projects")

        args["projectID"] = second.id.uuidString
        let destination = second.sourceFolder.appendingPathComponent("assets/photo.jpg")
        _ = try general.perform(args) { name, id in
            guard case .selected(let project) = reopened.resolve(explicitID: id, currentID: first.id, title: title)
            else { throw Failure(reason: "explicit selection lost to title") }
            return try general.copyAsset(named: name, to: [project.sourceFolder], within: work)
        }
        try check(Data(contentsOf: destination) == bytes, "wrong bytes in selected project")
        try Data("edited".utf8).write(to: destination)
        let duplicateAsset = try general.copyAsset(named: photo.lastPathComponent, to: [second.sourceFolder], within: work)
        try check(Data(contentsOf: duplicateAsset) == bytes && Data(contentsOf: destination) == Data("edited".utf8),
                  "second copy replaced a project edit")
        try check(Data(contentsOf: original) == bytes && Data(contentsOf: photo) == bytes, "copy changed original")
        try check(fm.contentsOfDirectory(atPath: first.sourceFolder.path) == ["keep.txt"] &&
                  Data(contentsOf: untouched) == Data("unrelated".utf8), "unrelated project changed")
        try check(Data(contentsOf: catalogURL) == before, "asset copy changed build or install history")
        try checkIsolation(root: root, owner: owner, project: first.sourceFolder, work: work, photo: photo)
        print("GeneralWorkspaceAssetsHost: ok")
    }

    private static func checkIsolation(root: URL, owner: ChatFolders, project: URL, work: URL, photo: URL) throws {
        let fm = FileManager.default
        let outside = root.appendingPathComponent("work-neighbor")
        try fm.createDirectory(at: outside, withIntermediateDirectories: true)
        let secret = outside.appendingPathComponent("synthetic.txt")
        try Data("never shared".utf8).write(to: secret)
        let other = ChatFolders(chat: root.appendingPathComponent("other"), work: nil)
        do {
            _ = try other.generalFiles.copyAsset(named: photo.lastPathComponent, to: [project], within: work)
            throw Failure(reason: "second owner copied the first owner's file")
        } catch ChatFiles.GeneralError.selectFile {}
        let linked = owner.general.appendingPathComponent("linked.jpg")
        try fm.createSymbolicLink(at: linked, withDestinationURL: secret)
        let hard = owner.general.appendingPathComponent("hard.jpg")
        try fm.linkItem(at: secret, to: hard)
        for name in ["../work-neighbor/synthetic.txt", secret.path, linked.lastPathComponent, hard.lastPathComponent] {
            do {
                _ = try owner.generalFiles.copyAsset(named: name, to: [project], within: work)
                throw Failure(reason: "read beyond General via \(name)")
            } catch ChatFiles.GeneralError.selectFile {}
        }
        let assets = project.appendingPathComponent("assets")
        try fm.createSymbolicLink(at: assets, withDestinationURL: outside)
        for target in [outside, project] {
            do {
                _ = try owner.generalFiles.copyAsset(named: photo.lastPathComponent, to: [target], within: work)
                throw Failure(reason: "wrote outside project")
            } catch ChatFiles.GeneralError.unsafe {}
        }
        try check(fm.contentsOfDirectory(atPath: outside.path) == ["synthetic.txt"], "wrote outside allowed folder")
        try check(fm.destinationOfSymbolicLink(atPath: assets.path) == outside.path, "replaced existing link")
        for action in ["save", "copy"] {
            do {
                _ = try owner.generalFiles.perform(["action": action, "name": "receipt.txt",
                                                    "path": secret.path, "text": "extra field"]) { _, _ in
                    throw Failure(reason: "caller path reached project resolution")
                }
                throw Failure(reason: "tool accepted a host path")
            } catch is ChatFiles.GeneralError {}
        }
        let schema = ChatFiles.generalTool["inputSchema"] as? [String: Any]
        let properties = schema?["properties"] as? [String: Any] ?? [:]
        try check(schema?["additionalProperties"] as? Bool == false &&
                  Set(properties.keys) == ["action", "name", "projectID", "text", "dataBase64"],
                  "General tool exposed additional file access")
    }
}
